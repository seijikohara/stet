//! The operations on the tabs of the open documents.

use gpui_kit::{
    Bounds, EntityInputHandler as _, MouseButton, Pixels, Role,
    test::{ClickOptions, ElementSnapshot},
};

use super::{
    lists::{has_focus, reach_group},
    *,
};

/// The group of the tabs. The tabs themselves have their positions as ids.
const TABS: &str = "documents";

/// Opens three documents. The last one is active.
fn three(cx: &mut TestAppContext) -> Scene<'_> {
    let files = [("a.md", "One.\n"), ("b.md", "Two.\n"), ("c.md", "Three.\n")];
    let mut scene = Scene::new(cx, &files);
    for (name, text) in [("a.md", "One"), ("b.md", "Two"), ("c.md", "Three")] {
        scene.open(name, text);
    }
    assert_eq!(scene.names(), ["a.md", "b.md", "c.md"]);
    scene
}

fn tab(scene: &mut Scene<'_>, index: usize) -> ElementSnapshot {
    scene.act(|window, _| window.within(TABS).find(index))
}

fn click(scene: &mut Scene<'_>, index: usize, button: MouseButton) {
    let options = ClickOptions::new().with_button(button);
    scene.act(|window, cx| {
        window.within(TABS).click_with_options(index, options, cx);
    });
}

fn active(scene: &mut Scene<'_>) -> String {
    scene.tab(|tab, _| tab.name().to_string())
}

/// Moves a tab to one half of another tab.
fn drag(scene: &mut Scene<'_>, from: usize, to: usize, is_after: bool) {
    let start = tab(scene, from).bounds().center();
    let target = tab(scene, to).bounds();
    let mut end = target.center();
    end.x += target.size.width * if is_after { 0.25 } else { -0.25 };
    scene.act(|window, cx| window.drag(start, end, cx));
}

/// Gives the editor a text that the input method still converts.
fn compose(scene: &mut Scene<'_>, text: &str) {
    let editor = scene.tab(|tab, _| tab.editor().clone());
    scene.act(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, text, None, window, cx);
        });
    });
}

fn is_composing(scene: &mut Scene<'_>) -> bool {
    let editor = scene.tab(|tab, _| tab.editor().clone());
    scene.act(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.marked_text_range(window, cx).is_some()
        })
    })
}

#[gpui_kit::test]
fn a_click_on_a_tab_shows_its_document_and_keeps_the_keyboard(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    // The first tab shows another document. The second click has no effect.
    for name in ["a.md", "a.md"] {
        click(&mut scene, 0, MouseButton::Left);
        assert_eq!(active(&mut scene), name);
        assert_eq!(tab(&mut scene, 0).selected(), Some(true));
        assert_eq!(tab(&mut scene, 2).selected(), Some(false));
        scene.input("Now ");
    }
    assert_eq!(scene.text(), "Now Now One.\n");
}

#[gpui_kit::test]
fn a_press_on_a_tab_keeps_the_keyboard_in_the_document(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    // The document moves the keyboard to its text after a click. A press alone shows
    // whether the tab takes the keyboard.
    let start = tab(&mut scene, 2).bounds().center();
    let below = scene.act(|window, _| window.viewport_size());
    scene.act(|window, cx| {
        window.drag(start, gpui_kit::point(start.x, below.height / 2.), cx);
    });
    scene.input("Now ");
    assert_eq!(scene.text(), "Now Three.\n");
}

#[gpui_kit::test]
fn the_keyboard_reaches_the_tabs(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    scene.press("cmd-1");
    let names = ["a.md", "b.md", "c.md"];
    reach_group(&mut scene, "tab", Role::Tab, &names);
    // The Tab key stops at the active document.
    assert!(has_focus(&mut scene, Role::Tab, "c.md"));
    for (key, name) in [("left", "b.md"), ("home", "a.md"), ("left", "c.md")] {
        scene.press(key);
        assert!(has_focus(&mut scene, Role::Tab, name), "{key}");
        assert_eq!(active(&mut scene), "c.md");
    }
    scene.press("home enter");
    assert_eq!(active(&mut scene), "a.md");
    scene.input("Now ");
    assert_eq!(scene.text(), "Now One.\n");
}

#[gpui_kit::test]
fn the_tabs_are_one_stop_of_the_tab_key(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    let names = ["a.md", "b.md", "c.md"];
    scene.press("cmd-1");
    reach_group(&mut scene, "tab", Role::Tab, &names);
    scene.press("shift-tab");
    // The close buttons are inside the tabs, and are no stops.
    assert!(
        !names
            .iter()
            .any(|name| has_focus(&mut scene, Role::Tab, name))
    );
    scene.press("tab");
    assert!(has_focus(&mut scene, Role::Tab, "c.md"));
}

#[gpui_kit::test]
fn the_delete_keys_change_no_document_and_close_no_tab(cx: &mut TestAppContext) {
    for key in ["backspace", "delete"] {
        for is_held in [false, true] {
            let mut scene = three(cx);
            scene.press("cmd-1");
            reach_group(&mut scene, "tab", Role::Tab, &["c.md"]);
            scene.press("home");
            if is_held {
                scene.hold(key);
            } else {
                scene.press(key);
                scene.press(key);
            }
            assert_eq!(scene.names(), ["a.md", "b.md", "c.md"], "{key}");
            assert!(has_focus(&mut scene, Role::Tab, "a.md"), "{key}");
            assert_eq!(scene.text(), "Three.\n", "{key}");
            assert_eq!(scene.read("c.md"), "Three.\n", "{key}");
        }
    }
}

#[gpui_kit::test]
fn voiceover_finds_the_close_button_of_each_tab(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    let names = ["Close a.md", "Close b.md", "Close c.md"];
    let found = scene.act(|window, _| {
        let buttons = window.find_all_by_role(Role::Button);
        let labels = buttons.iter().filter_map(|button| button.label());
        labels
            .filter(|label| names.contains(label))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    });
    assert_eq!(found, names);
    scene.click_name("Close a.md");
    assert_eq!(scene.names(), ["b.md", "c.md"]);
}

#[gpui_kit::test]
fn the_close_button_and_the_middle_button_close_a_document(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    scene.click(("close-tab", 0usize));
    assert_eq!(scene.names(), ["b.md", "c.md"]);
    assert_eq!(active(&mut scene), "c.md");
    scene.input("Now ");
    assert_eq!(scene.text(), "Now Three.\n");
    click(&mut scene, 1, MouseButton::Middle);
    assert_eq!(scene.names(), ["b.md"]);
    // One document has no tabs.
    assert!(scene.act(|window, _| window.try_find(TABS).is_none()));
}

#[gpui_kit::test]
fn the_menu_of_a_tab_closes_documents(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    click(&mut scene, 0, MouseButton::Right);
    assert_eq!(active(&mut scene), "c.md");
    scene.click_name("Close");
    assert_eq!(scene.names(), ["b.md", "c.md"]);
    click(&mut scene, 0, MouseButton::Right);
    scene.click_name("Close Others");
    assert_eq!(scene.names(), ["b.md"]);
}

#[gpui_kit::test]
fn a_tab_moves_with_the_pointer(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    click(&mut scene, 1, MouseButton::Left);
    for (from, to, is_after, expected) in [
        (0, 2, true, ["b.md", "c.md", "a.md"]),
        (2, 0, false, ["a.md", "b.md", "c.md"]),
        (1, 0, false, ["b.md", "a.md", "c.md"]),
        (0, 1, true, ["a.md", "b.md", "c.md"]),
        // The place of the tab stays the same.
        (1, 1, true, ["a.md", "b.md", "c.md"]),
    ] {
        drag(&mut scene, from, to, is_after);
        assert_eq!(scene.names(), expected, "{from} to {to}");
        assert_eq!(active(&mut scene), "b.md");
    }
    scene.input("Now ");
    assert_eq!(scene.text(), "Now Two.\n");
}

#[gpui_kit::test]
fn the_order_of_the_tabs_stays_after_a_restart(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    drag(&mut scene, 2, 0, false);
    let (window, shell) = open_window(scene.cx);
    scene.window = window;
    scene.shell = shell;
    scene.act(|_, _| {});
    assert_eq!(scene.names(), ["c.md", "a.md", "b.md"]);
    assert_eq!(active(&mut scene), "c.md");
}

#[gpui_kit::test]
fn a_tab_tells_about_unsaved_changes(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    scene.change(|values| values.saves_automatically = false);
    assert_eq!(tab(&mut scene, 2).label(), Some("c.md"));
    scene.input("Not ");
    assert_eq!(tab(&mut scene, 2).label(), Some("c.md, not saved"));
    assert_eq!(tab(&mut scene, 1).label(), Some("b.md"));
    scene.press("cmd-s");
    assert_eq!(tab(&mut scene, 2).label(), Some("c.md"));
}

/// Returns whether the whole tab is visible in the row.
fn is_visible(row: Bounds<Pixels>, tab: Bounds<Pixels>) -> bool {
    tab.left() >= row.left() && tab.right() <= row.right()
}

#[gpui_kit::test]
fn a_long_name_and_many_tabs_keep_the_active_tab_visible(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..12)
        .map(|index| format!("a-very-long-name-of-a-document-{index}.md"))
        .collect();
    let files: Vec<_> = names.iter().map(|name| (name.as_str(), "One.\n")).collect();
    let mut scene = Scene::new(cx, &files);
    for name in &names {
        scene.open(name, "One");
    }
    // The next tab after the last one is the first one.
    for index in [11, 0, 11] {
        let row = scene.act(|window, _| window.find(TABS).bounds());
        let bounds = tab(&mut scene, index).bounds();
        assert!(bounds.size.width <= gpui_kit::px(200.), "{bounds:?}");
        assert!(is_visible(row, bounds), "{index}: {bounds:?} in {row:?}");
        let close = scene.act(|window, _| window.find(("close-tab", index)).bounds());
        assert!(is_visible(bounds, close), "{close:?} in {bounds:?}");
        scene.press(if index == 11 {
            "ctrl-tab"
        } else {
            "ctrl-shift-tab"
        });
    }
}

#[gpui_kit::test]
fn a_text_in_conversion_stays_during_other_operations(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    compose(&mut scene, "かん");
    assert!(is_composing(&mut scene));
    // The pages, and the tab of the same document.
    for name in ["Findings", "Outline"] {
        scene.click_name(name);
        assert!(is_composing(&mut scene), "{name}");
    }
    click(&mut scene, 2, MouseButton::Left);
    assert!(is_composing(&mut scene));
    drag(&mut scene, 2, 0, false);
    assert!(is_composing(&mut scene));
    // The menu and the dialog take the keyboard, and give it back.
    click(&mut scene, 1, MouseButton::Right);
    scene.press("escape");
    assert_eq!(scene.text(), "かんThree.\n");
    scene.press("cmd-, escape");
    assert_eq!(scene.text(), "かんThree.\n");
    // Another document.
    click(&mut scene, 1, MouseButton::Left);
    assert_eq!(active(&mut scene), "a.md");
    click(&mut scene, 0, MouseButton::Left);
    assert_eq!(scene.text(), "かんThree.\n");
    assert_eq!(scene.read("c.md"), "かんThree.\n");
}

#[gpui_kit::test]
fn a_text_in_conversion_stays_after_a_tab_closes(cx: &mut TestAppContext) {
    let mut scene = three(cx);
    compose(&mut scene, "かん");
    // The tabs of the other documents.
    click(&mut scene, 0, MouseButton::Middle);
    assert_eq!(scene.names(), ["b.md", "c.md"]);
    assert!(is_composing(&mut scene));
    // The tab of the document itself. Stet saves the text.
    scene.click(("close-tab", 1usize));
    assert_eq!(scene.names(), ["b.md"]);
    assert_eq!(scene.read("c.md"), "かんThree.\n");
}
