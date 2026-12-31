//! Checks that `print_html` writes a PDF file without a script and without a request.
//!
//! AppKit needs the main thread, which the test harness of Rust does not offer.
//! The test therefore has its own `main`. It shows no window and no icon.

use std::{
    cell::RefCell, fs, io::ErrorKind, net::TcpListener, process, ptr::NonNull, rc::Rc,
    time::Instant,
};

use objc2::{MainThreadMarker, MainThreadOnly as _, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize};
use raw_window_handle::{
    AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use stet_macos::{PrintTarget, print_html};

/// WebKit starts its processes in this time, also on a busy Mac.
const LIMIT: f64 = 60.;
const STEP: f64 = 0.05;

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

    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let address = server.local_addr().unwrap();
    let paragraphs = "<p>One paragraph of the document.</p>".repeat(200);
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" \
         content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\"></head>\
         <body><img src=\"http://{address}/a.png\">\
         <script>document.body.textContent = ''</script>{paragraphs}</body></html>"
    );

    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("document.pdf");
    let result = Rc::new(RefCell::new(None));
    let answer = result.clone();
    let target = PrintTarget::Pdf(file.clone());
    print_html(&html, "Document", &window, target, move |result| {
        answer.replace(Some(result));
    });
    let start = Instant::now();
    while result.borrow().is_none() {
        assert!(
            start.elapsed().as_secs_f64() < LIMIT,
            "WebKit does not answer"
        );
        let next = NSDate::dateWithTimeIntervalSinceNow(STEP);
        NSRunLoop::currentRunLoop().runUntilDate(&next);
    }
    assert_eq!(result.take(), Some(Ok(true)));
    let pdf = fs::read(&file).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    // A script would remove the paragraphs, and the document would have one page.
    let pages = pdf
        .windows(12)
        .filter(|part| part == b"/Type /Page ")
        .count();
    assert!(pages > 2, "{pages} pages");
    let request = server.accept().map(|_| ());
    assert_eq!(request.unwrap_err().kind(), ErrorKind::WouldBlock);
    process::exit(0);
}
