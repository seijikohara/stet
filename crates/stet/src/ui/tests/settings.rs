//! The dialog with the settings.

use super::*;

/// Returns whether the element with a name for VoiceOver has the keyboard.
fn has_keyboard(scene: &mut Scene<'_>, name: &str) -> bool {
    scene.act(|window, _| {
        let element = window.try_find_by_label(name);
        element.is_some_and(|element| element.focused() == Some(true))
    })
}

fn is_open(scene: &mut Scene<'_>) -> bool {
    scene.act(|window, cx| window.has_active_dialog(cx))
}

fn is_checked(scene: &mut Scene<'_>, name: &str) -> bool {
    scene.act(|window, _| window.find_by_label(name).checked()) == Some(true)
}

#[gpui_kit::test]
fn the_settings_change_the_review_at_once(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", REVIEWED)]);
    scene.open("a.md", "The file");
    let count = |scene: &mut Scene<'_>| scene.tab(|tab, _| tab.notes().len());
    let all = count(&mut scene);
    scene.press("cmd-,");
    scene.click_name("Review");
    scene.click_name("English");
    assert_eq!(count(&mut scene), 0);
    scene.click_name("English");
    assert_eq!(count(&mut scene), all);
    scene.change(|values| {
        values.review.glossary = vec![stet_review::Term {
            avoid: "app".into(),
            prefer: "scheduler".into(),
        }];
    });
    assert_eq!(count(&mut scene), all + 1);
}

#[gpui_kit::test]
fn the_keyboard_opens_searches_and_closes_the_settings(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One line.\n")]);
    scene.open("a.md", "line");
    scene.press("cmd-,");
    // The search has the keyboard at the start.
    scene.input("line breaks");
    assert!(scene.act(|window, _| window.try_find_by_label("CRLF").is_some()));
    assert!(scene.act(|window, _| window.try_find_by_label("English").is_none()));
    // The first press clears the search.
    scene.press("escape");
    assert!(is_open(&mut scene));
    scene.press("escape");
    assert!(!is_open(&mut scene));
    scene.input("short ");
    assert_eq!(scene.text(), "One short line.\n");
}

#[gpui_kit::test]
fn the_tab_key_goes_through_the_pages_and_the_settings(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One line.\n")]);
    scene.press("cmd-,");
    let names = ["Smaller text", "Larger text", "Save automatically"];
    let mut reached = Vec::new();
    for _ in 0..12 {
        scene.press("tab");
        for name in names {
            if has_keyboard(&mut scene, name) && !reached.contains(&name) {
                reached.push(name);
            }
        }
    }
    assert_eq!(reached, names);
    // The arrow keys select a page in the list after the search.
    scene.press("escape cmd-, tab down enter");
    assert!(scene.act(|window, _| window.try_find_by_label("Japanese").is_some()));
}

#[gpui_kit::test]
fn the_dialog_shows_a_change_from_another_place(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One line.\n")]);
    scene.press("cmd-,");
    assert!(is_checked(&mut scene, "Medium"));
    scene.change(|values| values.text_width = crate::settings::TextWidth::Wide);
    assert!(is_checked(&mut scene, "Wide"));
    scene.click_name("Narrow");
    let width = scene.act(|_, cx| Settings::get(cx).text_width);
    assert_eq!(width, crate::settings::TextWidth::Narrow);
}

#[gpui_kit::test]
fn the_return_key_adds_a_term_and_keeps_the_dialog(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One line.\n")]);
    scene.press("cmd-,");
    scene.input("glossary");
    scene.click_name("Word to avoid");
    scene.input("whitelist");
    scene.press("tab");
    scene.input("allowlist");
    scene.press("enter");
    let terms = |scene: &mut Scene<'_>| {
        scene.act(|_, cx| {
            let terms = &Settings::get(cx).review.glossary;
            terms
                .iter()
                .map(|term| term.avoid.clone())
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(terms(&mut scene), ["whitelist"]);
    assert!(is_open(&mut scene));
    // The next term starts in the first field.
    scene.input("master");
    scene.press("enter");
    assert_eq!(terms(&mut scene), ["whitelist", "master"]);
    scene.click_name("Remove whitelist");
    assert_eq!(terms(&mut scene), ["master"]);
}

#[gpui_kit::test]
fn the_close_shortcut_keeps_the_settings_and_the_documents(cx: &mut TestAppContext) {
    let files = [("a.md", "One.\n"), ("b.md", "Two.\n")];
    for documents in 0..=files.len() {
        let mut scene = Scene::new(cx, &files);
        let names: Vec<_> = files[..documents].iter().map(|(name, _)| *name).collect();
        for (name, text) in &files[..documents] {
            scene.open(name, text);
        }
        scene.press("cmd-,");
        // The search, a page in the list, and the controls of the page.
        for keys in ["", "tab", "tab tab tab", "shift-tab"] {
            scene.press(keys);
            scene.press("cmd-w");
            assert!(is_open(&mut scene), "{keys:?}");
            assert_eq!(scene.names(), names, "{keys:?}");
        }
        scene.click_name("Review");
        scene.press("cmd-w");
        assert!(is_open(&mut scene));
        assert_eq!(scene.names(), names);
        // The shortcut closes the document again after the dialog.
        scene.press("escape");
        assert!(!is_open(&mut scene));
        if documents > 0 {
            scene.press("cmd-w");
            assert_eq!(scene.names().len(), documents - 1);
        }
    }
}
