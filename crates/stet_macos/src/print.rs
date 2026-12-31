//! The print command, and PDF files.
//!
//! WebKit draws the page in a view that the window does not show. The print system of
//! macOS then divides the page into sheets of paper.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    path::{Path, PathBuf},
    ptr,
};

use objc2::{
    ClassType as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSPrintInfo,
    NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob, NSWindow,
};
use objc2_foundation::{NSCopying as _, NSError, NSObject, NSPoint, NSRect, NSString};
use objc2_web_kit::{
    WKNavigation, WKNavigationDelegate, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use raw_window_handle::HasWindowHandle;

use crate::{files::file_url, window_frame::app_kit_window};

/// The result of [`print_html`]. The error is ready for the user.
type Finish = Box<dyn FnOnce(Result<bool, String>)>;

/// The place of the printed pages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintTarget {
    /// The user selects a printer, the paper, and the pages in the dialog of macOS.
    Printer,
    /// A PDF file with the default paper of macOS. The function replaces the file.
    Pdf(PathBuf),
}

/// Prints an HTML page, or writes it to a PDF file.
///
/// The page cannot run scripts. The caller must also prevent requests of the page, for
/// example with a content security policy. The colors are those of a light screen.
///
/// `finish` receives `false` if the user cancels the dialog. AppKit calls it from the
/// event loop on the main thread. Call the function on the main thread.
pub fn print_html(
    html: &str,
    title: &str,
    window: &impl HasWindowHandle,
    target: PrintTarget,
    finish: impl FnOnce(Result<bool, String>) + 'static,
) {
    let window = MainThreadMarker::new().zip(app_kit_window(window));
    let Some((main_thread, window)) = window else {
        finish(Err("The window cannot show the print dialog".to_owned()));
        return;
    };
    let info = NSPrintInfo::sharedPrintInfo().copy();
    if let PrintTarget::Pdf(file) = &target {
        save_to(&info, file);
    }
    // SAFETY: The main thread owns all objects. The data store stays in memory.
    let web = unsafe {
        let configuration = WKWebViewConfiguration::new(main_thread);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main_thread));
        configuration
            .defaultWebpagePreferences()
            .setAllowsContentJavaScript(false);
        let frame = NSRect::new(NSPoint::ZERO, info.paperSize());
        WKWebView::initWithFrame_configuration(WKWebView::alloc(main_thread), frame, &configuration)
    };
    // Dark colors would fill the paper with ink.
    // SAFETY: AppKit defines the constant.
    web.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }).as_deref());
    let job = PrintJob::new(
        Job {
            web: web.clone(),
            window,
            info,
            title: NSString::from_str(title),
            target,
            finish: Cell::new(Some(Box::new(finish))),
            this: RefCell::new(None),
        },
        main_thread,
    );
    // The view and AppKit have only weak references to the job.
    job.ivars().this.replace(Some(job.clone()));
    // SAFETY: The job lives until it calls `finish`, and it then removes the delegate.
    unsafe {
        web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*job)));
        web.loadHTMLString_baseURL(&NSString::from_str(html), None);
    }
}

/// Selects a file instead of a printer.
fn save_to(info: &NSPrintInfo, file: &Path) {
    // SAFETY: AppKit defines the constants. The value of the key is an `NSURL`.
    unsafe {
        info.setJobDisposition(NSPrintSaveJob);
        info.dictionary().setObject_forKey(
            file_url(file).as_super(),
            ProtocolObject::from_ref(NSPrintJobSavingURL),
        );
    }
}

struct Job {
    web: Retained<WKWebView>,
    window: Retained<NSWindow>,
    info: Retained<NSPrintInfo>,
    title: Retained<NSString>,
    target: PrintTarget,
    finish: Cell<Option<Finish>>,
    /// Keeps the job until its end.
    this: RefCell<Option<Retained<PrintJob>>>,
}

define_class!(
    // SAFETY: `NSObject` has no rules for its subclasses, and the class has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Job]
    struct PrintJob;

    unsafe impl NSObjectProtocol for PrintJob {}

    unsafe impl WKNavigationDelegate for PrintJob {
        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish_navigation(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            self.run();
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_to_start(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            self.finish(Err(error.localizedDescription().to_string()));
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            self.finish(Err(error.localizedDescription().to_string()));
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn did_terminate(&self, _: &WKWebView) {
            self.finish(Err("WebKit stopped while it drew the page".to_owned()));
        }
    }

    impl PrintJob {
        #[unsafe(method(printOperationDidRun:success:contextInfo:))]
        fn did_run(&self, _: &NSPrintOperation, is_done: bool, _: *mut c_void) {
            self.finish(match &self.ivars().target {
                // AppKit reports a canceled dialog in the same way as an error, and it
                // explains an error itself.
                PrintTarget::Printer => Ok(is_done),
                PrintTarget::Pdf(_) if is_done => Ok(true),
                PrintTarget::Pdf(file) => Err(format!(
                    "macOS cannot write {}. Check the permissions of the folder",
                    file.display()
                )),
            });
        }
    }
);

impl PrintJob {
    fn new(job: Job, main_thread: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(main_thread).set_ivars(job);
        // SAFETY: `init` of `NSObject` has this signature.
        unsafe { msg_send![super(this), init] }
    }

    /// Prints the page after WebKit loaded it.
    fn run(&self) {
        let job = self.ivars();
        // SAFETY: The main thread owns all objects. `did_run` has the signature that AppKit
        // expects for the selector, and the job lives until its call.
        unsafe {
            let operation = job.web.printOperationWithPrintInfo(&job.info);
            operation.setJobTitle(Some(&job.title));
            let has_panel = job.target == PrintTarget::Printer;
            operation.setShowsPrintPanel(has_panel);
            operation.setShowsProgressPanel(has_panel);
            // The view of WebKit starts without a size, and it would draw empty pages.
            if let Some(view) = operation.view() {
                view.setFrame(job.web.frame());
            }
            operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                &job.window,
                Some(self.as_ref()),
                Some(sel!(printOperationDidRun:success:contextInfo:)),
                ptr::null_mut(),
            );
        }
    }

    fn finish(&self, result: Result<bool, String>) {
        let job = self.ivars();
        // The reference of the caller ends after the function.
        let this = job.this.take();
        if let Some(finish) = job.finish.take() {
            // SAFETY: The view accepts an empty delegate.
            unsafe { job.web.setNavigationDelegate(None) };
            finish(result);
        }
        drop(this);
    }
}
