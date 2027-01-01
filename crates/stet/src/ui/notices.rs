//! Messages about finished commands.

use gpui_kit::{
    App, IntoElement as _, ParentElement as _, Rems, SharedString, Styled as _, Window,
    component::{
        Sizable as _, StyledExt as _, WindowExt as _,
        button::Button,
        notification::{Notification, NotificationType},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    rems, text,
};

/// The height of a line, as in the notifications of GPUI Kit.
const LINE_HEIGHT: Rems = rems(1.25);

/// The identity of the messages. A new message replaces the previous one.
struct Notice;

/// The identity of the message about the last session. It stays next to other messages.
struct SkippedSession;

/// Creates a message whose texts VoiceOver reads.
///
/// The title and the message of the `Notification` are strings without a node.
fn notification(title: Option<SharedString>, message: Option<SharedString>) -> Notification {
    Notification::new().content(move |_, _, _| {
        let line = || div().text_sm().line_height(LINE_HEIGHT);
        v_flex()
            .when_some(title.clone(), |this, title| {
                this.child(line().font_semibold().child(text!(title)))
            })
            .when_some(message.clone(), |this, message| {
                this.child(line().child(text!(message)))
            })
            .into_any_element()
    })
}

/// Confirms a command that has no visible result.
pub fn confirm(message: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    window.push_notification(
        notification(None, Some(message.into()))
            .id::<Notice>()
            .with_type(NotificationType::Success),
        cx,
    );
}

/// Explains why a command did nothing.
pub fn inform(message: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    window.push_notification(
        notification(None, Some(message.into()))
            .id::<Notice>()
            .with_type(NotificationType::Info),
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
        notification(Some(title.into()), Some(error.to_string().into()))
            .id::<Notice>()
            .with_type(NotificationType::Error)
            .autohide(false),
        cx,
    );
}

/// Reports the files that a command changed, and offers to restore them. The message stays
/// until the user closes it if the app skipped a file, or if it can restore the files.
pub fn report_changes(
    title: impl Into<SharedString>,
    explanation: Option<SharedString>,
    can_undo: bool,
    window: &mut Window,
    cx: &mut App,
    undo: impl Fn(&mut Window, &mut App) + Clone + 'static,
) {
    let kind = if explanation.is_some() {
        NotificationType::Warning
    } else {
        NotificationType::Success
    };
    let is_short = explanation.is_none() && !can_undo;
    let notice = notification(Some(title.into()), explanation)
        .id::<Notice>()
        .with_type(kind)
        .autohide(is_short);
    let notice = if can_undo {
        notice.action(move |_, _, cx| {
            let undo = undo.clone();
            Button::new("undo-changes")
                .outline()
                .small()
                .label("Undo")
                .on_click(cx.listener(move |notice, _, window, cx| {
                    notice.dismiss(window, cx);
                    undo(window, cx);
                }))
        })
    } else {
        notice
    };
    window.push_notification(notice, cx);
}

/// Explains why the app did not open the documents of the last session, and offers to open
/// them.
pub fn offer_documents(
    window: &mut Window,
    cx: &mut App,
    open: impl Fn(&mut Window, &mut App) + Clone + 'static,
) {
    let title = "Stet did not open your documents".into();
    let message = "The last start ended while Stet opened them. Your files and your drafts are \
                   still on this Mac. Press ⌘O to open one document, or try all of them again."
        .into();
    window.push_notification(
        notification(Some(title), Some(message))
            .id::<SkippedSession>()
            .with_type(NotificationType::Warning)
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
