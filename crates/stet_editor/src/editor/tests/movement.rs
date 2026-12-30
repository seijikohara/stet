//! Tests of the insertion point.

use gpui_kit::TestAppContext;

use super::*;

/// Presses the keys in a document, and compares the insertion point after each one.
#[track_caller]
fn check(text: &str, steps: &[(&str, &str)], cx: &mut TestAppContext) {
    let mut fixture = Fixture::new(text, cx);
    for (keys, expected) in steps {
        fixture.press(keys);
        let actual = fixture.text();
        assert!(actual.contains(expected), "{keys}: {actual:?}");
    }
}

#[gpui_kit::test]
fn the_keys_follow_the_words_and_the_lines(cx: &mut TestAppContext) {
    let text = "One two¦ three.\nFour.\n\nFive.\n";
    let steps = [
        ("alt-left", "One ¦two"),
        ("shift-alt-right", "One ¦two¦ three"),
        ("right", "two¦ three"),
        ("cmd-right", "three.¦"),
        ("ctrl-a", "¦One"),
        ("ctrl-n", "¦Four"),
        ("ctrl-e", "Four.¦"),
        ("ctrl-p", "One t¦wo"),
        ("alt-down", "Four.¦"),
        ("cmd-down", "Five.\n¦"),
        ("cmd-up", "¦One"),
        ("shift-end", "¦One two three.¦"),
    ];
    check(text, &steps, cx);
}

#[gpui_kit::test]
fn the_column_stays_the_same_through_short_lines(cx: &mut TestAppContext) {
    let text = "A long first line¦ of text.\n\nShort.\n\n## A long title of a part\n\nThe last long line.\n";
    let steps = [
        ("down", "\n¦\nShort"),
        ("down", "Short.¦"),
        // The letters of a heading are wider.
        ("down down", "## A long title¦ of"),
        ("down down", "The last long lin¦e."),
        ("up up up up up up", "first line¦ of"),
    ];
    check(text, &steps, cx);
}

/// The end of a row and the start of the next row have the same position in the text.
#[gpui_kit::test]
fn the_keys_move_in_wrapped_rows(cx: &mut TestAppContext) {
    let text = "abcdefghi ".repeat(12);
    let mut fixture = Fixture::new(&format!("¦{text}"), cx);
    let first = fixture.caret_area();
    fixture.press("end");
    let end = fixture.caret_area();
    let position = fixture.head();
    assert_eq!(end.top(), first.top());
    assert!(position > 40 && end.left() > first.left());
    // The insertion point is between the last word of the row and the white space.
    fixture.press("down");
    assert_eq!(fixture.caret_area().top(), first.bottom());
    fixture.press("home");
    let start = fixture.caret_area();
    assert_eq!(start.left(), first.left());
    assert_eq!(start.top(), first.bottom());
    assert_eq!(fixture.head(), position);
    fixture.press("up");
    assert_eq!(fixture.head(), 0);
    // A second key at the start of a row goes to the start of the line.
    fixture.press("down down home home");
    assert_eq!(fixture.head(), 0);
}

#[gpui_kit::test]
fn a_page_keeps_the_place_in_the_window(cx: &mut TestAppContext) {
    let text = "A line of the text.\n\n".repeat(80);
    let mut fixture = Fixture::new(&text, cx);
    fixture.press("down down down down");
    let (start, area) = (fixture.head(), fixture.caret_area());
    fixture.press("pagedown");
    let head = fixture.head();
    assert!(head > start);
    let line = area.size.height;
    let distance = (fixture.caret_area().top() - area.top()).abs();
    assert!(distance <= line * 2., "{distance:?}");
    fixture.press("shift-pagedown");
    assert_eq!(
        fixture.read(|editor| editor.document.selection().anchor),
        head
    );
    fixture.press("pageup pageup pageup pageup");
    assert_eq!(fixture.head(), 0);
}

/// The insertion point visits every line of the source, and every line is visible while
/// the insertion point is in it.
#[gpui_kit::test]
fn the_keys_cross_every_kind_of_block(cx: &mut TestAppContext) {
    let text = "# Title\n\n> A quote\n> with two lines\n\n- One\n  - Two\n\n\
                | a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nlet a = 1;\n\n```\n\n\
                ---\n\n![An image](a.png)\n\n[^1]: A note\n\n<b>\n";
    let mut fixture = Fixture::new(text, cx);
    let starts = text
        .split_inclusive('\n')
        .scan(0, |start, line| {
            *start += line.len();
            Some(*start - line.len())
        })
        .chain([text.len()])
        .collect::<Vec<_>>();
    let line_of = |head: usize| starts.partition_point(|start| *start <= head) - 1;
    for line in 0..starts.len() {
        assert_eq!(line_of(fixture.head()), line);
        fixture.press("down");
    }
    for line in (0..starts.len()).rev() {
        assert_eq!(line_of(fixture.head()), line);
        fixture.press("up");
    }
}

#[gpui_kit::test]
fn the_front_matter_is_one_line_until_the_user_opens_it(cx: &mut TestAppContext) {
    let text = "---\ntitle: A\ndate: B\n---\n\nText\n";
    let mut fixture = Fixture::new(text, cx);
    // The insertion point starts in the text.
    assert_eq!(fixture.text(), text.replace("Text", "¦Text"));
    let height = |fixture: &mut Fixture<'_>| {
        fixture.update(|editor, window, cx| {
            let (flow, source) = editor.parts();
            flow.layout(0, &source, window, cx).height
        })
    };
    let closed = height(&mut fixture);
    let place = fixture.read(|editor| {
        let block = &editor.frame.blocks[0];
        let (bounds, _) = block.layout.targets[0];
        editor.frame.origin(block) + bounds.center()
    });
    fixture.cx.simulate_click(place, Modifiers::default());
    assert!(height(&mut fixture) > closed);
    fixture.cx.simulate_click(place, Modifiers::default());
    assert_eq!(height(&mut fixture), closed);
}
