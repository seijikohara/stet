//! The question about text that no file contains.

use std::rc::Rc;

use gpui_kit::{
    App, Context, Entity, ParentElement as _, Styled as _, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogEntrance,
    },
    div, px, relative, text,
};

use super::{Perform, WIDTH, footer};
use crate::{format, model::Tab, theme::BODY, ui::Shell};

/// Asks before a document closes.
pub fn ask(shell: &Entity<Shell>, tab: Entity<Tab>, window: &mut Window, cx: &mut Context<Shell>) {
    let title = format!("Save {}?", tab.read(cx).name());
    let explanation = explanation(std::slice::from_ref(&tab), cx);
    let (save, discard) = (tab.clone(), tab);
    open(
        shell,
        title,
        explanation,
        move |shell, window, cx| shell.save_and_close_tab(save.clone(), window, cx),
        move |shell, _, cx| shell.discard_tab(&discard, cx),
        window,
        cx,
    );
}

/// Asks before the window closes. The answer has an effect only on `tabs`. An earlier
/// answer gave the `discarded` documents.
pub fn ask_before_quit(
    shell: &Entity<Shell>,
    tabs: Vec<Entity<Tab>>,
    discarded: Vec<Entity<Tab>>,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let title = match tabs.as_slice() {
        [tab] => format!("Save {}?", tab.read(cx).name()),
        _ => format!("Save {}?", format::count(tabs.len(), "document")),
    };
    let explanation = explanation(&tabs, cx);
    let (save, discard) = (tabs.clone(), tabs);
    let (discarded_before_save, discarded) = (discarded.clone(), discarded);
    // The user can repeat the command while a dialog is open.
    window.close_all_dialogs(cx);
    open(
        shell,
        title,
        explanation,
        move |shell, window, cx| {
            shell.close_with_answer(&save, true, discarded_before_save.clone(), window, cx);
        },
        move |shell, window, cx| {
            shell.close_with_answer(&discard, false, discarded.clone(), window, cx);
        },
        window,
        cx,
    );
}

fn explanation(tabs: &[Entity<Tab>], cx: &App) -> String {
    let changes = "Your changes are not in a file. They are lost if you do not save them.";
    let conflict = tabs
        .iter()
        .map(|tab| tab.read(cx))
        .find(|tab| !tab.conflicts(cx).is_empty());
    conflict.map_or(changes.to_owned(), |tab| {
        format!(
            "{changes} Another application changed the same text in {}. If you save, your \
             version replaces the other one.",
            tab.name()
        )
    })
}

fn open(
    shell: &Entity<Shell>,
    title: String,
    explanation: String,
    save: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    discard: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (saving, shell) = (shell.downgrade(), shell.downgrade());
    let save: Perform = Rc::new(move |window, cx| {
        // The window can be closed.
        let _ = saving.update(cx, |shell, cx| save(shell, window, cx));
        true
    });
    let save_focus = cx.focus_handle();
    let first_focus = save_focus.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        let (discarding, discard) = (shell.clone(), discard.clone());
        let on_key = save.clone();
        dialog
            .title(title.clone())
            .w(px(WIDTH))
            .entrance(DialogEntrance::FadeSlide)
            .child(
                div()
                    .text_size(BODY)
                    .line_height(relative(1.5))
                    .child(text!(explanation.clone())),
            )
            .on_ok(move |_, window, cx| on_key(window, cx))
            .footer(footer(
                Some(
                    Button::new("discard")
                        .danger()
                        .label("Don’t save")
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            let _ = discarding.update(cx, |shell, cx| discard(shell, window, cx));
                        }),
                ),
                Button::new("save").label("Save").track_focus(&save_focus),
                save.clone(),
            ))
    });
    // The library would focus the first button, which discards the changes.
    first_focus.focus(window, cx);
}
