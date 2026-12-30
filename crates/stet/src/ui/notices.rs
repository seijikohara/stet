//! Messages about finished commands.

use gpui_kit::{
    App, SharedString, Window,
    component::{
        Sizable as _, WindowExt as _,
        button::Button,
        notification::{Notification, NotificationType},
    },
};

/// The identity of the messages. A new message replaces the previous one.
struct Notice;

/// The identity of the message about the last session. It stays next to other messages.
struct SkippedSession;

/// Confirms a command that has no visible result.
pub fn confirm(message: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    window.push_notification(
        Notification::new()
            .id::<Notice>()
            .with_type(NotificationType::Success)
            .message(message),
        cx,
    );
}

/// Explains why a command did nothing.
pub fn inform(message: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    window.push_notification(
        Notification::new()
            .id::<Notice>()
            .with_type(NotificationType::Info)
            .message(message),
        cx,
    );
}

/// Shows a problem until the user closes the message.
pub fn show_error(
    title: impl Into<SharedString>,
    error: impl std::fmt::Display,
    window: &mut Window,
    cx: &mut App,
) {
    window.push_notification(
        Notification::new()
            .id::<Notice>()
            .with_type(NotificationType::Error)
            .title(title)
            .message(error.to_string())
            .autohide(false),
        cx,
    );
}

/// Explains why the app did not open the documents of the last session, and offers to open
/// them.
pub fn offer_documents(
    window: &mut Window,
    cx: &mut App,
    open: impl Fn(&mut Window, &mut App) + Clone + 'static,
) {
    window.push_notification(
        Notification::new()
            .id::<SkippedSession>()
            .with_type(NotificationType::Warning)
            .title("Stet did not open your documents")
            .message(
                "The last start ended while Stet opened them. Your files and your drafts are \
                 still on this Mac. Press ⌘O to open one document, or try all of them again.",
            )
            .action(move |_, _, cx| {
                let open = open.clone();
                Button::new("open-again")
                    .outline()
                    .small()
                    .label("Open again")
                    .on_click(cx.listener(move |notice, _, window, cx| {
                        notice.dismiss(window, cx);
                        open(window, cx);
                    }))
            }),
        cx,
    );
}
