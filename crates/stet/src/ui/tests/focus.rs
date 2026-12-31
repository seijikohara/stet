//! The keyboard after the element with the focus disappeared.

use gpui_kit::Role;

use super::{lists::reach_group, *};

/// Returns whether the commands of the window react to their keys.
fn reacts(scene: &mut Scene<'_>) -> bool {
    let count = scene.names().len();
    scene.press("cmd-n");
    let has_document = scene.names().len() == count + 1;
    scene.press("cmd-,");
    let has_settings = is_dialog_open(scene);
    scene.press("escape cmd-w");
    has_document && has_settings && scene.names().len() == count
}

fn is_dialog_open(scene: &mut Scene<'_>) -> bool {
    scene.act(|window, cx| window.has_active_dialog(cx))
}

/// Selects the only finding of a kind with the arrow keys. The filter then has the keyboard.
fn select_filter(scene: &mut Scene<'_>) {
    scene.press("cmd-1");
    reach_group(scene, "shift-tab", Role::RadioButton, &["All, 3"]);
    scene.press("right");
    let radios = scene.act(|window, _| window.find_all_by_role(Role::RadioButton));
    assert!(radios.iter().any(|radio| radio.focused() == Some(true)));
}

#[gpui_kit::test]
fn the_keys_work_after_the_return_key_opened_a_recent_folder(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.change(|values| values.has_folder = false);
    let (window, shell) = open_window(scene.cx);
    scene.window = window;
    scene.shell = shell;
    scene.act(|_, _| {});
    reach_group(&mut scene, "tab", Role::Button, &["Open docs"]);
    scene.hold("enter");
    assert!(scene.workspace(|workspace, _, _| workspace.folder().is_some()));
    assert!(reacts(&mut scene));
}

#[gpui_kit::test]
fn the_keys_work_after_the_selected_filter_disappeared(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", REVIEWED)]);
    scene.open("a.md", "In order");
    select_filter(&mut scene);
    scene.act(|window, cx| {
        window
            .within(("findings", 0_usize))
            .hover(("row", 0_usize), cx);
    });
    scene.click(("apply-row", 0_usize));
    assert!(reacts(&mut scene));
}

#[gpui_kit::test]
fn a_button_that_disappears_gives_the_keyboard_to_the_text(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "The text.\n")]);
    scene.change(|values| values.saves_automatically = false);
    scene.open("a.md", "text");
    scene.input("own ");
    write(&scene.path("a.md"), "The new text.\n");
    scene.press("cmd-r cmd-1");
    let labels = scene.act(|window, _| {
        let element = window.find("ours");
        element.label().map(str::to_owned)
    });
    let label = labels.unwrap();
    reach_group(&mut scene, "tab", Role::Button, &[&label]);
    scene.press("enter");
    let text = scene.text();
    // The key can still be down.
    scene.key_down("enter", true);
    scene.key_down("space", true);
    assert_eq!(scene.text(), text);
    scene.input("Now ");
    assert_ne!(scene.text(), text);
}

#[gpui_kit::test]
fn the_keys_work_after_a_dialog_when_its_origin_disappeared(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", REVIEWED)]);
    scene.open("a.md", "In order");
    select_filter(&mut scene);
    scene.press("cmd-,");
    // Another part of the app removes the findings while the dialog is open.
    scene.change(|values| values.shows_review = false);
    assert!(is_dialog_open(&mut scene));
    scene.press("escape");
    assert!(!is_dialog_open(&mut scene));
    assert!(reacts(&mut scene));
}

#[gpui_kit::test]
fn a_dialog_keeps_the_keyboard_after_a_button_in_it_disappeared(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    scene.change(|values| {
        values.review.glossary = vec![stet_review::Term {
            avoid: "app".into(),
            prefer: "scheduler".into(),
        }];
    });
    scene.press("cmd-,");
    scene.input("glossary");
    reach_group(&mut scene, "tab", Role::Button, &["Remove app"]);
    scene.hold("enter");
    let terms = scene.act(|_, cx| Settings::get(cx).review.glossary.len());
    assert_eq!(terms, 0);
    assert!(is_dialog_open(&mut scene));
    scene.press("x escape escape");
    assert!(!is_dialog_open(&mut scene));
    assert_eq!(scene.text(), "One.\n");
    assert!(reacts(&mut scene));
}
