//! The keyboard in the lists of the sidebar and of the panel.

use super::*;

/// The window has fewer controls.
const STOP_LIMIT: usize = 40;

/// Presses a key until a list has the focus.
fn reach(scene: &mut Scene<'_>, key: &str, list: &'static str) {
    for _ in 0..STOP_LIMIT {
        scene.press(key);
        let (is_list, is_button) = scene.act(|window, _| {
            let has_focus = |id: (&'static str, usize)| {
                let element = window.try_find(id);
                element.is_some_and(|element| element.focused() == Some(true))
            };
            let is_button = has_focus(("apply-row", 0)) || has_focus(("keep-row", 0));
            (has_focus((list, 0)), is_button)
        });
        assert!(!is_button, "a row is not a stop of its own");
        if is_list {
            return;
        }
    }
    panic!("the key {key} does not reach the list {list}");
}

#[gpui_kit::test]
fn the_tab_key_reaches_the_lists_of_the_sidebar(cx: &mut TestAppContext) {
    let files = [
        ("a.md", "One job.\n"),
        ("b.md", "Two [jobs](missing.md).\n"),
    ];
    for (page, list, keys, opened) in [
        ("cmd-1", "files", "down down enter", "b.md"),
        ("cmd-2", "results", "down down enter", "a.md"),
        ("cmd-3", "problems", "down enter", "b.md"),
    ] {
        let mut scene = Scene::new(cx, &files);
        scene.press(page);
        if page == "cmd-2" {
            scene.input("job");
        } else {
            scene.press("shift-tab");
        }
        reach(&mut scene, "tab", list);
        scene.press(keys);
        assert_eq!(scene.names(), [opened], "{list}");
    }
}

#[gpui_kit::test]
fn the_tab_key_reaches_the_lists_of_the_panel(cx: &mut TestAppContext) {
    let text = "# Title\n\nSimply read [the page](b.md).\n\n## Second\n";
    for (page, list, keys, start) in [
        ("cmd-4", "outline", "down down enter", "## Second"),
        ("cmd-5", "links", "down down enter", "[the page](b.md)"),
        ("cmd-6", "findings", "down enter", "Simply"),
    ] {
        let mut scene = Scene::new(cx, &[("a.md", text), ("b.md", "Two.\n")]);
        scene.open("a.md", "Title");
        // The key Tab changes the text in the document, so the sidebar is the start.
        scene.press(page);
        scene.press("cmd-1");
        reach(&mut scene, "shift-tab", list);
        scene.press(keys);
        let caret = scene.tab(|tab, cx| {
            let document = tab.editor().read(cx).document();
            document.selection().range().start
        });
        assert!(text[caret..].starts_with(start), "{list}");
        assert_eq!(scene.text(), text);
    }
}
