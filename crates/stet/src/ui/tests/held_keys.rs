//! A key that stays down after an operation moved the keyboard to the text.
//!
//! macOS repeats a key until the user releases it. The repeats must not change the text.

use gpui_kit::{MouseButton, Role, test::ClickOptions};

use super::{
    lists::{has_focus, reach, reach_group},
    *,
};

const FIRST: &str = "# Title\n\nRead [the page](b.md).\n\nSee [no page](missing.md).\n\n## End\n";
const SECOND: &str = "- One\n- Two pages\n";
const RETURN_AND_SPACE: [&str; 2] = ["enter", "space"];

/// Opens two documents. The first one is active.
fn two(cx: &mut TestAppContext) -> Scene<'_> {
    let mut scene = Scene::new(cx, &[("a.md", FIRST), ("b.md", SECOND)]);
    scene.open("b.md", "Two");
    scene.open("a.md", "Read");
    scene
}

/// Holds a key, and compares the names of the documents and the text of the active one.
#[track_caller]
fn check(scene: &mut Scene<'_>, key: &'static str, names: &[&str], text: &str) {
    scene.hold(key);
    assert_eq!(scene.names(), names, "{key}");
    assert_eq!(scene.text(), text, "{key}");
    assert!(edits(scene), "{key} does not move the keyboard to the text");
}

/// Returns whether the keyboard is in the text of the active document.
fn edits(scene: &mut Scene<'_>) -> bool {
    let editor = scene.tab(|tab, _| tab.editor().clone());
    scene.act(|window, cx| editor.focus_handle(cx).is_focused(window))
}

/// Opens the menu of an element with the right mouse button.
pub(super) fn open_menu(
    scene: &mut Scene<'_>,
    group: impl Into<gpui_kit::ElementId>,
    id: gpui_kit::ElementId,
) {
    let options = ClickOptions::new().with_button(MouseButton::Right);
    let group = group.into();
    scene.act(|window, cx| window.within(group).click_with_options(id, options, cx));
}

#[gpui_kit::test]
fn a_held_key_in_a_list_of_the_sidebar_opens_the_row_only(cx: &mut TestAppContext) {
    let both = ["b.md", "a.md"];
    for key in RETURN_AND_SPACE {
        let mut scene = two(cx);
        scene.press("cmd-1 down down");
        check(&mut scene, key, &both, SECOND);
        scene.press("cmd-3 down down");
        check(&mut scene, key, &both, FIRST);
    }
    // The same key selects the first result in the field, and opens the result in the list.
    let mut scene = two(cx);
    scene.press("cmd-2");
    scene.input("pages");
    check(&mut scene, "enter", &both, SECOND);
}

#[gpui_kit::test]
fn a_held_key_in_a_list_of_the_panel_shows_the_place_only(cx: &mut TestAppContext) {
    let text = format!("{FIRST}\n{REVIEWED}");
    for (page, list) in [
        ("cmd-4", "outline"),
        ("cmd-5", "links"),
        ("cmd-6", "findings"),
    ] {
        for key in RETURN_AND_SPACE {
            let mut scene = Scene::new(cx, &[("a.md", &text), ("b.md", SECOND)]);
            scene.open("a.md", "Read");
            scene.press(page);
            scene.press("cmd-1");
            reach(&mut scene, "shift-tab", list);
            scene.press("down down");
            scene.hold(key);
            assert_eq!(scene.text(), text, "{list} {key}");
        }
    }
}

#[gpui_kit::test]
fn a_held_key_on_a_tab_or_in_its_menu_changes_no_text(cx: &mut TestAppContext) {
    for key in RETURN_AND_SPACE {
        let mut scene = two(cx);
        scene.press("cmd-1");
        reach_group(&mut scene, "tab", Role::Tab, &["a.md"]);
        scene.press("left");
        check(&mut scene, key, &["b.md", "a.md"], SECOND);
        open_menu(&mut scene, "documents", 1_usize.into());
        scene.press("down");
        check(&mut scene, key, &["b.md"], SECOND);
    }
    for key in RETURN_AND_SPACE {
        let mut scene = two(cx);
        open_menu(&mut scene, ("files", 0_usize), ("row", 0_usize).into());
        scene.press("down");
        check(&mut scene, key, &["b.md", "a.md", "Untitled"], "");
    }
}

#[gpui_kit::test]
fn a_held_key_in_a_dialog_changes_no_text(cx: &mut TestAppContext) {
    for (keys, key, names) in [
        ("", "enter", ["b.md", "c.md"]),
        ("tab tab", "enter", ["b.md", "c.md"]),
        ("tab tab", "space", ["b.md", "c.md"]),
        ("tab", "enter", ["b.md", "a.md"]),
        ("tab", "space", ["b.md", "a.md"]),
    ] {
        let mut scene = two(cx);
        scene.dispatch(actions::Rename);
        scene.input("c");
        scene.press(keys);
        check(&mut scene, key, &names, FIRST);
    }
    // The question before the end of a document: Save, Cancel, and Don’t save.
    for (keys, names) in [
        ("cmd-w", &["b.md"][..]),
        ("cmd-w shift-tab", &["b.md", "a.md"]),
        ("cmd-w shift-tab shift-tab", &["b.md"]),
    ] {
        for key in RETURN_AND_SPACE {
            let mut scene = two(cx);
            scene.change(|values| values.saves_automatically = false);
            scene.input("Now ");
            scene.press(keys);
            let text = if names.len() == 1 {
                SECOND.to_owned()
            } else {
                FIRST.replace("Read", "Now Read")
            };
            check(&mut scene, key, names, &text);
        }
    }
}

#[gpui_kit::test]
fn a_held_return_key_in_the_commands_changes_no_text(cx: &mut TestAppContext) {
    let both = ["b.md", "a.md"];
    for (palette, search, names, text) in [
        ("cmd-k", "larger text", &both[..], FIRST),
        ("cmd-k", "new document", &["b.md", "a.md", "Untitled"], ""),
        ("cmd-p", "b", &both, SECOND),
        ("shift-cmd-o", "End", &both, FIRST),
    ] {
        let mut scene = two(cx);
        scene.press(palette);
        scene.input(search);
        check(&mut scene, "enter", names, text);
    }
}

#[gpui_kit::test]
fn a_held_key_on_a_button_changes_no_text(cx: &mut TestAppContext) {
    for key in RETURN_AND_SPACE {
        let mut scene = two(cx);
        scene.press("cmd-f");
        scene.input("page");
        reach_group(&mut scene, "tab", Role::Button, &["Close the search"]);
        check(&mut scene, key, &["b.md", "a.md"], FIRST);
        scene.press("cmd-1");
        reach_group(&mut scene, "shift-tab", Role::Button, &["New document"]);
        check(&mut scene, key, &["b.md", "a.md", "Untitled"], "");
    }
}

#[gpui_kit::test]
fn a_held_key_keeps_the_keyboard_on_a_page(cx: &mut TestAppContext) {
    for key in RETURN_AND_SPACE {
        let mut scene = two(cx);
        scene.press("cmd-1");
        reach_group(
            &mut scene,
            "shift-tab",
            Role::Tab,
            &["Outline", "Links", "Findings"],
        );
        scene.press("home right");
        scene.hold(key);
        assert!(has_focus(&mut scene, Role::Tab, "Links"), "{key}");
        assert_eq!(scene.text(), FIRST, "{key}");
    }
}

#[gpui_kit::test]
fn a_held_tab_key_stops_at_the_text(cx: &mut TestAppContext) {
    let mut scene = two(cx);
    scene.open("b.md", "Two");
    scene.press("cmd-1");
    reach_group(&mut scene, "tab", Role::Tab, &["b.md"]);
    check(&mut scene, "tab", &["b.md", "a.md"], SECOND);
    // The next press of the key changes the text.
    scene.press("tab");
    assert_eq!(scene.text(), "- One\n  - Two pages\n");
}

#[gpui_kit::test]
fn a_key_that_starts_in_the_text_repeats(cx: &mut TestAppContext) {
    let mut scene = two(cx);
    scene.press("cmd-1 down enter");
    scene.hold("enter");
    let lines = "\n".repeat(1 + REPEATS);
    assert!(scene.text().contains(&lines), "{:?}", scene.text());
    scene.open("a.md", "Read");
    scene.hold("space");
    let spaces = " ".repeat(1 + REPEATS);
    assert!(
        scene.text().contains(&format!("{spaces}Read")),
        "{:?}",
        scene.text()
    );
}

#[gpui_kit::test]
fn the_trash_command_deletes_one_file_and_no_text(cx: &mut TestAppContext) {
    for is_held in [true, false] {
        let mut scene = two(cx);
        scene.press("cmd-1 down");
        if is_held {
            scene.hold("cmd-backspace");
        } else {
            scene.press("cmd-backspace cmd-backspace");
        }
        assert!(!scene.path("a.md").exists());
        assert_eq!(scene.names(), ["b.md"]);
        assert_eq!(scene.text(), SECOND);
        assert_eq!(scene.read("b.md"), SECOND);
        // The keyboard stays in the list.
        scene.press("down enter");
        assert!(edits(&mut scene));
    }
}
