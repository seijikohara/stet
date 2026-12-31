//! The keyboard in the pages and in the lists of the sidebar and of the panel.

use super::*;

/// The window has fewer controls.
const STOP_LIMIT: usize = 40;

fn has_focus(scene: &mut Scene<'_>, id: &'static str) -> bool {
    scene.act(|window, _| {
        let element = window.try_find(id);
        element.is_some_and(|element| element.focused() == Some(true))
    })
}

/// Presses a key until a group of choices has the focus.
fn reach_group(scene: &mut Scene<'_>, key: &str, group: &'static str) {
    let is_reached = (0..STOP_LIMIT).any(|_| {
        scene.press(key);
        has_focus(scene, group)
    });
    assert!(is_reached, "the key {key} does not reach {group}");
}

/// Returns the selected choice.
fn selected(scene: &mut Scene<'_>, choices: &[&'static str]) -> Vec<&'static str> {
    scene.act(|window, _| {
        let is_selected = |id: &&'static str| {
            let choice = window.try_find(*id);
            choice.is_some_and(|choice| choice.selected() == Some(true))
        };
        choices.iter().copied().filter(is_selected).collect()
    })
}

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

#[gpui_kit::test]
fn the_arrow_keys_select_a_page(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "# Title\n\nSimply read.\n")]);
    scene.open("a.md", "Title");
    for (group, pages, start) in [
        ("Pages of the sidebar", ["Files", "Search", "Problems"], 0),
        ("Pages of the panel", ["Outline", "Links", "Findings"], 2),
    ] {
        scene.press("cmd-1");
        reach_group(&mut scene, "shift-tab", group);
        assert_eq!(selected(&mut scene, &pages), [pages[start]]);
        // The selection stops at the first and at the last page.
        for (keys, index) in [
            ("left left left", 0),
            ("right", 1),
            ("right", 2),
            ("right", 2),
            ("up", 1),
            ("down", 2),
        ] {
            scene.press(keys);
            assert_eq!(selected(&mut scene, &pages), [pages[index]], "{keys}");
            assert!(has_focus(&mut scene, group), "{group}");
        }
        // The group is one stop.
        scene.press("shift-tab");
        assert!(!has_focus(&mut scene, group));
        scene.press("tab");
        assert!(has_focus(&mut scene, group));
    }
    assert_eq!(scene.text(), "# Title\n\nSimply read.\n");
}

#[gpui_kit::test]
fn the_arrow_keys_select_a_filter(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", super::REVIEWED)]);
    scene.open("a.md", "In order");
    scene.press("cmd-1");
    reach_group(&mut scene, "shift-tab", "filters");
    let filters = ["All", "Delete", "Replace", "Split", "Check", "Kept"];
    assert_eq!(selected(&mut scene, &filters), ["All"]);
    scene.press("right");
    assert_eq!(selected(&mut scene, &filters), ["Delete"]);
    assert!(has_focus(&mut scene, "filters"));
    scene.press("left left");
    assert_eq!(selected(&mut scene, &filters), ["All"]);
    scene.press("tab");
    assert!(!has_focus(&mut scene, "filters"));
}

#[gpui_kit::test]
fn a_click_on_a_page_keeps_the_keyboard_in_the_document(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", super::REVIEWED)]);
    scene.open("a.md", "In order");
    scene.click("Delete");
    scene.click("Outline");
    assert_eq!(selected(&mut scene, &["Outline", "Findings"]), ["Outline"]);
    scene.input("Now. ");
    assert!(scene.text().starts_with("Now. In order"));
}
