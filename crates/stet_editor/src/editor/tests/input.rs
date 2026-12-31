//! Tests of the text input and of the commands that change the document.

use gpui_kit::{
    ClipboardItem, EntityInputHandler as _, KeyDownEvent, Keystroke, PlatformInput, TestAppContext,
};

use super::*;

/// Presses the keys in each document, and compares the results.
#[track_caller]
fn check(cases: &[(&str, &str, &str)], cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("", cx);
    for (before, keys, expected) in cases {
        fixture.open(before);
        fixture.press(keys);
        assert_eq!(fixture.text(), *expected, "{before:?} {keys}");
    }
}

/// Sends a repeat of a key, and returns whether the input method gets the key after it.
fn repeat(fixture: &mut Fixture<'_>, key: &'static str) -> bool {
    let event = KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held: true,
        prefer_character_input: false,
    };
    let result = fixture
        .cx
        .update(|window, cx| window.dispatch_event(PlatformInput::KeyDown(event), cx));
    fixture.cx.run_until_parked();
    result.propagate
}

/// Moves the keyboard to another element and back.
fn leave_and_return(fixture: &mut Fixture<'_>) {
    fixture.cx.update(|window, cx| {
        window.blur(cx);
        window.draw(cx).clear(cx);
    });
    let editor = fixture.editor.clone();
    fixture.cx.update(|window, cx| {
        window.focus(&editor.focus_handle(cx), cx);
        window.draw(cx).clear(cx);
    });
}

#[gpui_kit::test]
fn a_key_from_outside_does_not_repeat_in_the_text(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("- One\n- ¦Two", cx);
    for _ in 0..2 {
        for key in ["enter", "shift-enter", "space", "tab", "shift-tab"] {
            assert!(!repeat(&mut fixture, key), "{key}");
            assert_eq!(fixture.text(), "- One\n- ¦Two", "{key}");
        }
        // The input method gets no key before the editor.
        assert!(!fixture.update(|editor, window, cx| editor.accepts_text_input(window, cx)));
        // The keyboard starts in the text.
        fixture.press("x backspace");
        assert!(fixture.update(|editor, window, cx| editor.accepts_text_input(window, cx)));
        assert!(repeat(&mut fixture, "space"));
        leave_and_return(&mut fixture);
    }
}

#[gpui_kit::test]
fn the_first_press_in_the_text_changes_it(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("", cx);
    for (key, expected, repeated) in [
        ("enter", "- One\n- \n- ¦Two", "- One\n- \n- \n- ¦Two"),
        ("shift-enter", "- One\n- \n¦Two", "- One\n- \n\n¦Two"),
        ("tab", "- One\n  - ¦Two", "- One\n  - ¦Two"),
    ] {
        fixture.open("- One\n- ¦Two");
        leave_and_return(&mut fixture);
        fixture.press(key);
        assert_eq!(fixture.text(), expected, "{key}");
        // The key started in the text, so it repeats.
        repeat(&mut fixture, key);
        assert_eq!(fixture.text(), repeated, "{key}");
    }
    leave_and_return(&mut fixture);
    fixture.press("shift-tab");
    assert_eq!(fixture.text(), "- One\n- ¦Two");
}

#[gpui_kit::test]
fn typed_text_replaces_the_selection(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("One ¦two¦ three", cx);
    fixture.cx.simulate_input("2");
    assert_eq!(fixture.text(), "One 2¦ three");
    let events = fixture.events.borrow().clone();
    assert_eq!(
        events,
        [EditorEvent::Changed, EditorEvent::SelectionChanged]
    );
    fixture.press("cmd-z");
    assert_eq!(fixture.text(), "One ¦two¦ three");
    fixture.press("shift-cmd-z");
    assert_eq!(fixture.text(), "One 2¦ three");
}

#[gpui_kit::test]
fn an_input_method_converts_the_text(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("和文😀¦です", cx);
    // The input method counts UTF-16 units: the emoji has two of them.
    for (text, marked) in [("k", 4..5), ("かん", 4..6), ("漢字", 4..6)] {
        let range = fixture.update(|editor, window, cx| {
            let end = text.encode_utf16().count();
            editor.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
            editor.marked_text_range(window, cx)
        });
        assert_eq!(range, Some(marked));
        assert_eq!(fixture.text(), format!("和文😀{text}¦です"));
    }
    fixture.update(|editor, window, cx| {
        editor.replace_text_in_range(None, "漢字", window, cx);
        assert_eq!(editor.marked_text_range(window, cx), None);
    });
    assert_eq!(fixture.text(), "和文😀漢字¦です");
    // The conversion is one step.
    fixture.press("cmd-z");
    assert_eq!(fixture.text(), "和文😀¦です");
}

#[gpui_kit::test]
fn an_input_method_cancels_and_converts_again(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("**漢字**¦", cx);
    fixture.update(|editor, window, cx| {
        editor.replace_and_mark_text_in_range(None, "か", Some(1..1), window, cx);
        editor.replace_and_mark_text_in_range(None, "", Some(0..0), window, cx);
        editor.unmark_text(window, cx);
        assert_eq!(editor.marked_text_range(window, cx), None);
    });
    assert_eq!(fixture.text(), "**漢字**¦");
    fixture.update(|editor, window, cx| {
        let mut adjusted = None;
        let text = editor.text_for_range(2..4, &mut adjusted, window, cx);
        assert_eq!((text.as_deref(), adjusted), (Some("漢字"), Some(2..4)));
        editor.replace_and_mark_text_in_range(Some(2..4), "感じ", Some(0..2), window, cx);
        assert_eq!(editor.marked_text_range(window, cx), Some(2..4));
        editor.replace_text_in_range(None, "感じ", window, cx);
    });
    assert_eq!(fixture.text(), "**感じ¦**");
}

#[gpui_kit::test]
fn the_candidates_appear_below_the_marked_text(cx: &mut TestAppContext) {
    let start = "あいうえお、".repeat(12);
    let mut fixture = Fixture::new(&format!("{start}¦"), cx);
    let area = fixture.update(|editor, window, cx| {
        editor.replace_and_mark_text_in_range(None, "かんじ", Some(3..3), window, cx);
        let range = editor.marked_text_range(window, cx).unwrap();
        // GPUI asks for the area in the same frame as the change.
        let bounds = editor.frame.bounds;
        editor.bounds_for_range(range, bounds, window, cx).unwrap()
    });
    let caret = fixture.caret_area();
    let origin = fixture.read(|editor| editor.frame.bounds.origin);
    assert_eq!(area.top(), caret.top() + origin.y);
    assert_eq!(area.right(), caret.left() + origin.x);
    assert!(area.size.width > px(0.));
    let index = fixture
        .update(|editor, window, cx| editor.character_index_for_point(area.center(), window, cx));
    assert!(matches!(index, Some(73 | 74)), "{index:?}");
}

#[gpui_kit::test]
fn the_return_key_continues_the_structure(cx: &mut TestAppContext) {
    let cases = [
        ("- One¦", "enter", "- One\n- ¦"),
        ("- One\n- ¦", "enter", "- One\n¦"),
        ("1. One¦\n2. Two\n", "enter", "1. One\n2. ¦\n3. Two\n"),
        ("- [x] One¦", "enter", "- [x] One\n- [ ] ¦"),
        ("> One¦", "enter", "> One\n> ¦"),
        ("- One¦", "shift-enter", "- One\n¦"),
        ("```\n    a¦\n```\n", "enter", "```\n    a\n    ¦\n```\n"),
        ("One¦", "enter", "One\n¦"),
    ];
    check(&cases, cx);
}

#[gpui_kit::test]
fn the_keys_change_the_lines(cx: &mut TestAppContext) {
    let cases = [
        ("- One\n- Two¦\n", "tab", "- One\n  - Two¦\n"),
        ("- One\n  - Two¦\n", "shift-tab", "- One\n- Two¦\n"),
        ("- [ ] One¦\n", "cmd-l", "- [x] One¦\n"),
        ("Title¦\n", "ctrl-2", "## Title¦\n"),
        ("## Title¦\n", "ctrl-0", "Title¦\n"),
        // The mark before the text is one sign for the user.
        ("## ¦Title\n", "backspace", "¦Title\n"),
        ("- ¦One\n", "backspace", "¦One\n"),
        ("One two¦", "alt-backspace", "One ¦"),
        ("One two¦", "cmd-backspace", "¦"),
        ("One¦ two\nThree", "ctrl-k", "One¦\nThree"),
        ("One¦\nThree", "ctrl-k", "One¦Three"),
        ("One¦ two\n", "ctrl-k ctrl-a ctrl-y", " two¦One\n"),
        ("ab¦c", "ctrl-t", "acb¦"),
        ("abc¦", "ctrl-t", "acb¦"),
    ];
    check(&cases, cx);
}

#[gpui_kit::test]
fn the_keys_delete_a_row_and_a_column(cx: &mut TestAppContext) {
    let cases = [
        (
            "| a | b |\n|---|---|\n| 1¦ | 2 |\n",
            "ctrl-cmd-backspace",
            "| ¦a | b |\n|---|---|\n",
        ),
        (
            "| a | b |\n|---|---|\n| 1¦ | 2 |\n",
            "ctrl-shift-cmd-backspace",
            "| b |\n|---|\n| ¦2 |\n",
        ),
        ("| a¦ |\n|---|\n", "ctrl-cmd-backspace", "| a¦ |\n|---|\n"),
    ];
    check(&cases, cx);
}

#[gpui_kit::test]
fn the_keys_add_and_remove_formats(cx: &mut TestAppContext) {
    let cases = [
        ("One ¦two¦", "cmd-b", "One **¦two¦**"),
        ("One **¦two¦**", "cmd-b", "One ¦two¦"),
        ("One ¦two¦", "cmd-i", "One *¦two¦*"),
        ("One ¦two¦", "cmd-e", "One `¦two¦`"),
        ("One ¦two¦", "shift-cmd-x", "One ~~¦two¦~~"),
        ("One ¦two¦", "shift-cmd-k", "One [two](¦)"),
    ];
    check(&cases, cx);
}

#[gpui_kit::test]
fn the_keys_edit_a_table(cx: &mut TestAppContext) {
    const TABLE: &str = "| a | b |\n|---|---|\n| 1 | 2 |\n";
    let mut fixture = Fixture::new(&TABLE.replace("a |", "a¦ |"), cx);
    let selected =
        |fixture: &Fixture<'_>| fixture.read(|editor| editor.document.selected_text().to_owned());
    for expected in ["b", "1", "2"] {
        fixture.press("tab");
        assert_eq!(selected(&fixture), expected);
    }
    fixture.press("shift-tab");
    assert_eq!(selected(&fixture), "1");
    // After the last cell, the Tab key adds a row.
    fixture.press("tab tab");
    fixture.cx.simulate_input("3");
    fixture.press("tab");
    fixture.cx.simulate_input("4");
    let rows = |fixture: &Fixture<'_>| {
        fixture.read(|editor| {
            let BlockKind::Table(table) = &editor.markdown.blocks()[0].kind else {
                panic!("no table in {:?}", editor.document.text());
            };
            let source = &editor.markdown.blocks()[0].source;
            let text = |cells: &Vec<Range<usize>>| {
                let cells = cells.iter().map(|cell| source[cell.clone()].to_owned());
                cells.collect::<Vec<_>>()
            };
            table.rows.iter().map(text).collect::<Vec<_>>()
        })
    };
    assert_eq!(rows(&fixture), [["a", "b"], ["1", "2"], ["3", "4"]]);
    // The Return key inside a row does not break the table.
    fixture.open(&TABLE.replace("| 1", "| ¦1"));
    fixture.press("enter");
    assert_eq!(rows(&fixture).len(), 3);
    fixture.press("ctrl-cmd-right");
    assert_eq!(rows(&fixture)[0].len(), 3);
}

#[gpui_kit::test]
fn a_url_changes_the_selection_to_a_link(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("One ¦two¦", cx);
    let copy = |fixture: &mut Fixture<'_>, text: &str| {
        let item = ClipboardItem::new_string(text.to_owned());
        fixture.cx.write_to_clipboard(item);
    };
    copy(&mut fixture, "https://a.example/b");
    fixture.press("cmd-v");
    assert_eq!(
        fixture.read(|editor| editor.document.text().to_owned()),
        "One [two](https://a.example/b)"
    );
    fixture.open("One ¦two¦");
    copy(&mut fixture, "2\r\n3");
    fixture.press("cmd-v");
    assert_eq!(fixture.text(), "One 2\n3¦");
}

#[gpui_kit::test]
fn a_copy_has_the_text_and_the_html(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("One ¦**two**¦ three", cx);
    fixture.press("cmd-c");
    let item = fixture.cx.read_from_clipboard().unwrap();
    assert_eq!(item.text().as_deref(), Some("**two**"));
    let copies = Rc::<RefCell<Vec<Copied>>>::default();
    let log = Rc::clone(&copies);
    fixture.update(|editor, _, _| {
        editor.set_clipboard(move |copied, _| log.borrow_mut().push(copied));
    });
    fixture.press("cmd-c cmd-x");
    let copies = copies.borrow();
    assert_eq!(copies.len(), 2);
    assert_eq!(copies[0], copies[1]);
    assert_eq!(copies[0].text, "**two**");
    assert!(copies[0].html.contains("<strong>two</strong>"));
    assert_eq!(fixture.text(), "One ¦ three");
}
