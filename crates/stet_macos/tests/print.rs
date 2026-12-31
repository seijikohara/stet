//! Checks that `print_html` writes a PDF file without a script and without a request.
//!
//! AppKit needs the main thread, which the test harness of Rust does not offer.
//! The test therefore has its own `main`. It shows no window and no icon.

use std::{
    cell::RefCell,
    fs,
    io::ErrorKind,
    mem,
    net::TcpListener,
    path::Path,
    process,
    ptr::NonNull,
    rc::Rc,
    sync::OnceLock,
    time::{Duration, Instant},
};

use objc2::{
    ClassType as _, MainThreadMarker, MainThreadOnly as _, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize, NSString};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};
use raw_window_handle::{
    AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use stet_core::{
    export::{HtmlOptions, html_document},
    library::Page,
    markdown::Markdown,
};
use stet_macos::{PrintTarget, print_html};

/// WebKit starts its processes in this time, also on a busy Mac.
const LIMIT: Duration = Duration::from_secs(60);
/// The interval between two checks of a condition, in seconds.
const STEP: f64 = 0.05;
/// The title of a page after its script ran.
const CHANGED_TITLE: &str = "changed";

struct TestWindow(Retained<NSWindow>);

impl HasWindowHandle for TestWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let view = self.0.contentView().ok_or(HandleError::Unavailable)?;
        let handle = AppKitWindowHandle::new(NonNull::from(&*view).cast());
        // SAFETY: The window owns the view, and it lives as long as the handle.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
    }
}

fn main() {
    let main_thread = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(main_thread);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    // SAFETY: The window does not close, so AppKit does not release it.
    let window = TestWindow(unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main_thread),
            NSRect::new(NSPoint::ZERO, NSSize::new(200., 200.)),
            NSWindowStyleMask::Titled,
            NSBackingStoreType::Buffered,
            false,
        )
    });
    the_page_makes_no_request(&window);
    the_view_runs_no_script(&window);
    the_policy_prevents_scripts(main_thread);
    the_job_stays_until_the_print_system_ends(&window);
    process::exit(0);
}

fn the_page_makes_no_request(window: &TestWindow) {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let address = server.local_addr().unwrap();
    let paragraphs = "One paragraph of the document.\n\n".repeat(200);
    let html = exported(
        &format!("![a](http://{address}/a.png)\n\n{paragraphs}"),
        true,
    );
    assert!(html.contains(&format!("src=\"http://{address}/a.png\"")));
    assert!(pages(&html, window) > 2);
    let request = server.accept().map(|_| ());
    assert_eq!(request.unwrap_err().kind(), ErrorKind::WouldBlock);
}

/// The page has no policy, so only the setting of the view prevents the script.
fn the_view_runs_no_script(window: &TestWindow) {
    let paragraphs = "<p>One paragraph of the document.</p>".repeat(200);
    let html = format!(
        "<!DOCTYPE html><html><body>{paragraphs}\
         <script>document.body.textContent = ''</script></body></html>"
    );
    // The script would remove the paragraphs, and the document would have one page.
    assert!(pages(&html, window) > 2);
}

/// The view allows scripts, so only the policy of the page prevents the script.
fn the_policy_prevents_scripts(main_thread: MainThreadMarker) {
    let text = format!("# Title\n\n<script>document.title = '{CHANGED_TITLE}'</script>\n");
    assert_eq!(
        title_after_load(&exported(&text, false), main_thread),
        CHANGED_TITLE
    );
    assert_ne!(
        title_after_load(&exported(&text, true), main_thread),
        CHANGED_TITLE
    );
}

/// WebKit can stop while the print system still uses the job.
fn the_job_stays_until_the_print_system_ends(window: &TestWindow) {
    record_delegates();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("document.pdf");
    let result = start("<p>Text</p>", window, &file);
    let job = DELEGATE.take().unwrap();
    let delegate = job.load().unwrap();
    let nothing: Option<&AnyObject> = None;
    // SAFETY: The methods of `WKNavigationDelegate` have the signatures. The job does not
    // read the arguments.
    unsafe {
        let _: () = msg_send![&*delegate, webView: nothing, didFinishNavigation: nothing];
        let _: () = msg_send![&*delegate, webViewWebContentProcessDidTerminate: nothing];
    }
    drop(delegate);
    assert!(matches!(result.take(), Some(Err(_))));
    assert!(job.load().is_some(), "AppKit would call a deleted object");
    wait_until(|| job.load().is_none());
    assert_eq!(result.take(), None, "the caller gets one result");
}

/// Returns a document as a web page, also with the HTML in the document.
fn exported(text: &str, is_offline: bool) -> String {
    let markdown = Markdown::parse(text);
    let page = Page::new(Path::new("a.md"), text, &markdown);
    let options = HtmlOptions {
        allows_html: true,
        is_offline,
        ..HtmlOptions::default()
    };
    html_document(&page, &markdown, &options).html
}

type Answer = Rc<RefCell<Option<Result<bool, String>>>>;

/// Starts to write a PDF file. The result appears in the returned value.
fn start(html: &str, window: &TestWindow, file: &Path) -> Answer {
    let result = Answer::default();
    let answer = result.clone();
    let target = PrintTarget::Pdf(file.to_owned());
    print_html(html, "Document", window, target, move |result| {
        // A wrong thread must not touch the reference counter of the answer.
        if MainThreadMarker::new().is_none() {
            eprintln!("the result arrives on another thread");
            process::abort();
        }
        answer.replace(Some(result));
    });
    result
}

/// Writes a PDF file, and returns the number of its pages.
fn pages(html: &str, window: &TestWindow) -> usize {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("document.pdf");
    let result = start(html, window, &file);
    wait_until(|| result.borrow().is_some());
    assert_eq!(result.take(), Some(Ok(true)));
    let pdf = fs::read(&file).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    pdf.windows(12)
        .filter(|part| part == b"/Type /Page ")
        .count()
}

/// Loads a page in a view that allows scripts, and returns the title of the page.
fn title_after_load(html: &str, main_thread: MainThreadMarker) -> String {
    // SAFETY: The main thread owns all objects. The data store stays in memory.
    unsafe {
        let configuration = WKWebViewConfiguration::new(main_thread);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main_thread));
        let web = WKWebView::initWithFrame_configuration(
            WKWebView::alloc(main_thread),
            NSRect::new(NSPoint::ZERO, NSSize::new(200., 200.)),
            &configuration,
        );
        web.loadHTMLString_baseURL(&NSString::from_str(html), None);
        let title = || web.title().map(|title| title.to_string());
        wait_until(|| !web.isLoading() && title().is_some_and(|title| !title.is_empty()));
        title().unwrap()
    }
}

fn wait_until(mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < LIMIT, "WebKit does not answer");
        let next = NSDate::dateWithTimeIntervalSinceNow(STEP);
        NSRunLoop::currentRunLoop().runUntilDate(&next);
    }
}

type SetDelegate = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);

/// The method of WebKit that [`record_delegates`] replaces.
static SET_DELEGATE: OnceLock<SetDelegate> = OnceLock::new();

thread_local! {
    /// The last delegate of a web view.
    static DELEGATE: RefCell<Option<Weak<AnyObject>>> = const { RefCell::new(None) };
}

/// Remembers each delegate of a web view. The job is private, and no public function lets
/// the process of a web view stop.
fn record_delegates() {
    extern "C-unwind" fn set_delegate(web: *mut AnyObject, name: Sel, delegate: *mut AnyObject) {
        // SAFETY: The caller passes an object or a null pointer.
        if let Some(delegate) = unsafe { delegate.as_ref() } {
            DELEGATE.set(Some(Weak::new(delegate)));
        }
        SET_DELEGATE.get().unwrap()(web, name, delegate);
    }
    let method = WKWebView::class().instance_method(sel!(setNavigationDelegate:));
    let method = method.unwrap();
    // SAFETY: The types are pointers to functions with the signature of the method.
    unsafe {
        let original = mem::transmute::<Imp, SetDelegate>(method.implementation());
        SET_DELEGATE.set(original).unwrap();
        method.set_implementation(mem::transmute::<SetDelegate, Imp>(set_delegate));
    }
}
