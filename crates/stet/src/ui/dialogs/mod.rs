//! Dialogs that ask for a decision or for options.

pub mod close;
pub mod encoding;
pub mod rename;
pub mod replace;
pub mod settings;

use std::rc::Rc;

use gpui_kit::{
    App, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
    },
    div,
};

/// The width of a dialog with a question.
const WIDTH: f32 = 480.;

/// The main operation of a dialog. The result tells whether the dialog closes.
type Perform = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

/// Returns the buttons of a dialog: `other` on the left, Cancel, and `action`, which
/// calls `perform`.
///
/// Every button has its own handler. The wrappers of the library ignore the keyboard, so
/// the Return key on Cancel would perform the operation.
fn footer(other: Option<Button>, action: Button, perform: Perform) -> DialogFooter {
    // The library stretches the buttons to the width of their parents.
    let fixed = |button: Button| div().flex_none().child(button.into_any_element());
    let action = action
        .primary()
        // The key that opened the dialog can still be down. It must not click the button.
        .capture_key_down(|event, window, _| {
            if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                window.prevent_default();
            }
        })
        .on_click(move |_, window, cx| {
            if perform(window, cx) {
                window.close_dialog(cx);
            }
        });
    DialogFooter::new()
        .children(other.map(fixed))
        .child(fixed(cancel()))
        .child(fixed(action))
}

/// Returns the button that closes a dialog without an effect.
fn cancel() -> Button {
    Button::new("cancel")
        .outline()
        .label("Cancel")
        .on_click(|_, window, cx| window.close_dialog(cx))
}
