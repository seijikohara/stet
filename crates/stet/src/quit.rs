//! The end of the app.
//!
//! The command Quit of the Dock, a logout, and `App::quit` of GPUI all lead to
//! `terminate:` of AppKit. AppKit then asks [`QuitQuestion`]. The window has the
//! answer, because it knows the documents. The app quits on its own after its window
//! closed.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{AnyWindowHandle, App, AsyncApp, Entity};

use crate::ui::Shell;

/// The question whether the app can quit now.
#[derive(Clone, Default)]
pub struct QuitQuestion {
    /// `None` means that the app has no window, so no text is open.
    window: Rc<RefCell<Option<Window>>>,
}

#[derive(Clone)]
struct Window {
    handle: AnyWindowHandle,
    shell: Entity<Shell>,
    app: AsyncApp,
}

impl QuitQuestion {
    /// Makes AppKit ask. The app must not run yet.
    pub fn install(&self) {
        let question = self.clone();
        if !stet_macos::ask_before_quit(move || question.can_quit()) {
            log::error!("the app cannot save the documents when macOS ends it");
        }
    }

    /// Asks the window from now on, and quits the app after the window closed.
    pub fn follow(&self, handle: AnyWindowHandle, shell: &Entity<Shell>, cx: &mut App) {
        *self.window.borrow_mut() = Some(Window {
            handle,
            shell: shell.clone(),
            app: cx.to_async(),
        });
        let window = self.window.clone();
        cx.on_window_closed(move |cx, _| {
            *window.borrow_mut() = None;
            // No command opens the window again. AppKit asks a second time.
            cx.quit();
        })
        .detach();
    }

    /// Returns whether the disk has all documents. If it returns `false`, the window
    /// shows the reason, or the app quits on its own after the last save.
    pub fn can_quit(&self) -> bool {
        let Some(mut window) = self.window.borrow().clone() else {
            return true;
        };
        let answer = window.handle.update(&mut window.app, |_, handle, cx| {
            window
                .shell
                .update(cx, |shell, cx| shell.can_quit(handle, cx))
        });
        // AppKit can ask while GPUI updates the app. The app cannot save then.
        answer.unwrap_or_else(|error| {
            log::warn!("the app does not quit, because the window is busy: {error}");
            false
        })
    }
}
