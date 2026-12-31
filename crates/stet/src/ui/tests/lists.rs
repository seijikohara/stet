//! The keyboard in the pages and in the lists of the sidebar and of the panel.

use gpui_kit::{Role, test::ElementSnapshot};

use super::*;

/// The window has fewer controls.
const STOP_LIMIT: usize = 40;

/// Returns the element with a role and a name for VoiceOver.
fn find(scene: &mut Scene<'_>, role: Role, name: &str) -> Option<ElementSnapshot> {
    let mut elements = scene.act(|window, _| window.find_all_by_role(role));
    elements.retain(|element| element.label() == Some(name));
    assert!(elements.len() <= 1, "{name}");
    elements.pop()
}

pub(super) fn has_focus(scene: &mut Scene<'_>, role: Role, name: &str) -> bool {
    find(scene, role, name).is_some_and(|element| element.focused() == Some(true))
}

/// Presses a key until one of the elements has the focus.
pub(super) fn reach_group(scene: &mut Scene<'_>, key: &str, role: Role, names: &[&str]) {
    let is_reached = (0..STOP_LIMIT).any(|_| {
        scene.press(key);
        names.iter().any(|name| has_focus(scene, role, name))
    });
    assert!(is_reached, "the key {key} does not reach {names:?}");
}

/// Returns the names of the selected tabs, or of the checked radio buttons.
fn selected<'n>(scene: &mut Scene<'_>, role: Role, names: &[&'n str]) -> Vec<&'n str> {
    let is_selected = |name: &&'n str| {
        let element = find(scene, role, name);
        element.is_some_and(|element| {
            element.selected() == Some(true) || element.checked() == Some(true)
        })
    };
    names.iter().copied().filter(is_selected).collect()
}

/// Presses a key until a list has the focus.
pub(super) fn reach(scene: &mut Scene<'_>, key: &str, list: &'static str) {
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
fn the_arrow_and_return_keys_select_a_page(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "# Title\n\nSimply read.\n")]);
    scene.open("a.md", "Title");
    for (pages, start) in [
        (["Files", "Search", "Problems"], 0),
        (["Outline", "Links", "Findings"], 2),
    ] {
        scene.press("cmd-1");
        reach_group(&mut scene, "shift-tab", Role::Tab, &pages);
        assert!(has_focus(&mut scene, Role::Tab, pages[start]));
        // An arrow key moves only the keyboard, and continues at the other end.
        for (key, index) in [("home", 0), ("left", 2), ("right", 0), ("right", 1)] {
            scene.press(key);
            assert!(has_focus(&mut scene, Role::Tab, pages[index]), "{key}");
            assert_eq!(selected(&mut scene, Role::Tab, &pages), [pages[start]]);
        }
        scene.press("enter");
        assert_eq!(selected(&mut scene, Role::Tab, &pages), [pages[1]]);
    }
    assert_eq!(scene.text(), "# Title\n\nSimply read.\n");
}

#[gpui_kit::test]
fn the_pages_are_one_stop_of_the_tab_key(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "# Title\n")]);
    let pages = ["Files", "Search", "Problems"];
    scene.press("cmd-1");
    reach_group(&mut scene, "shift-tab", Role::Tab, &pages);
    scene.press("shift-tab");
    assert!(
        !pages
            .iter()
            .any(|page| has_focus(&mut scene, Role::Tab, page))
    );
    scene.press("tab");
    assert!(has_focus(&mut scene, Role::Tab, "Files"));
}

#[gpui_kit::test]
fn the_arrow_keys_select_a_filter(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", super::REVIEWED)]);
    scene.open("a.md", "In order");
    scene.press("cmd-1");
    let radios = scene.act(|window, _| window.find_all_by_role(Role::RadioButton));
    let names: Vec<String> = radios
        .iter()
        .filter_map(|radio| radio.label().map(str::to_owned))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let role = Role::RadioButton;
    assert!(names.len() > 2, "{names:?}");
    reach_group(&mut scene, "shift-tab", role, &names);
    assert_eq!(selected(&mut scene, role, &names), [names[0]]);
    scene.press("right");
    assert_eq!(selected(&mut scene, role, &names), [names[1]]);
    assert!(has_focus(&mut scene, role, names[1]));
    scene.press("left");
    assert_eq!(selected(&mut scene, role, &names), [names[0]]);
    // The group is one stop.
    scene.press("tab");
    assert!(!names.iter().any(|name| has_focus(&mut scene, role, name)));
}

#[gpui_kit::test]
fn a_click_on_the_selected_filter_starts_the_list_again(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", super::REVIEWED)]);
    scene.open("a.md", "In order");
    let caret = |scene: &mut Scene<'_>| {
        scene.tab(|tab, cx| tab.editor().read(cx).document().selection().range().start)
    };
    for is_clicked in [false, true] {
        scene.press("cmd-1");
        reach(&mut scene, "shift-tab", "findings");
        scene.press("down down");
        if is_clicked {
            scene.click("All");
        }
        // The first press selects the first row after the click, and the third row without it.
        scene.press("down enter");
        let expected = if is_clicked { "In order" } else { "is read" };
        let start = caret(&mut scene);
        assert!(super::REVIEWED[start..].starts_with(expected), "{start}");
        scene.press("escape");
    }
}

#[gpui_kit::test]
fn a_click_on_a_page_keeps_the_keyboard_in_the_document(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", super::REVIEWED)]);
    scene.open("a.md", "In order");
    scene.click("Delete");
    // The second click has no effect on the filter, and keeps the keyboard, too.
    scene.click("Delete");
    scene.click_name("Outline");
    let pages = ["Outline", "Findings"];
    assert_eq!(selected(&mut scene, Role::Tab, &pages), ["Outline"]);
    scene.input("Now. ");
    assert!(scene.text().starts_with("Now. In order"));
}

#[gpui_kit::test]
fn a_folder_tells_whether_it_is_open(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("sub/a.md", "One.\n"), ("b.md", "Two.\n")]);
    let states = |scene: &mut Scene<'_>| {
        let rows = scene.act(|window, _| window.find_all_by_role(Role::ListItem));
        rows.iter()
            .map(ElementSnapshot::expanded)
            .collect::<Vec<_>>()
    };
    assert_eq!(states(&mut scene), [Some(true), None, None]);
    scene.press("cmd-1 down left");
    assert_eq!(states(&mut scene), [Some(false), None]);
}
