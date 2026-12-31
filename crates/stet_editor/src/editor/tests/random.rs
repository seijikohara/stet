//! Tests with documents that contain every combination of the notation.

use gpui_kit::TestAppContext;
use stet_core::document::Selection;

use super::{Fixture, HEIGHT, px};
use crate::{
    block::{BlockLayout, Caret},
    editor::scroll::Follow,
    flow::Source,
};

#[path = "../../../../stet_core/src/testing.rs"]
pub(super) mod testing;

const DOCUMENTS: usize = 300;

/// A click on the insertion point must not move it. Every position of the insertion point
/// has an area in the window.
#[gpui_kit::test]
fn the_places_and_the_text_agree(cx: &mut TestAppContext) {
    let mut random = testing::Random::new();
    let mut fixture = Fixture::new("", cx);
    for _ in 0..DOCUMENTS {
        let text = random.text();
        fixture.open(&text);
        let head = random.below(text.len() + 1);
        fixture.update(|editor, window, cx| {
            editor.document.move_to(head, false);
            let text = editor.document.text().to_owned();
            let (flow, source) = editor.parts();
            for index in 0..source.markdown.blocks().len() {
                let layout = flow.layout(index, &source, window, cx);
                let range = source.markdown.range(index);
                let positions = (0..=range.len())
                    .filter(|position| text.is_char_boundary(range.start + position));
                for position in positions {
                    check(&layout, position, &text);
                }
            }
        });
    }
}

fn check(layout: &BlockLayout, position: usize, text: &str) {
    let area = layout.caret(Caret::at(position), px(0.));
    let area = area.unwrap_or_else(|| panic!("no place for {position} in {text:?}"));
    // Several positions can have the same place, such as the ends of a hidden mark. The
    // second click must select the same one as the first.
    let first = layout.nearest(area.center(), px(0.));
    let place = layout.caret(first, px(0.));
    assert_eq!(place, Some(area), "{position} {first:?} in {text:?}");
    assert_eq!(layout.nearest(area.center(), px(0.)), first);
}

/// The keys accept every document, and the insertion point stays visible.
#[gpui_kit::test]
fn the_keys_accept_unusual_documents(cx: &mut TestAppContext) {
    const KEYS: [&str; 36] = [
        "left",
        "right",
        "up",
        "down",
        "shift-up",
        "shift-down",
        "alt-left",
        "alt-right",
        "shift-alt-down",
        "cmd-left",
        "cmd-right",
        "cmd-down",
        "pageup",
        "pagedown",
        "enter",
        "shift-enter",
        "tab",
        "shift-tab",
        "backspace",
        "delete",
        "cmd-backspace",
        "ctrl-k",
        "ctrl-y",
        "ctrl-t",
        "cmd-b",
        "cmd-i",
        "shift-cmd-k",
        "ctrl-2",
        "cmd-l",
        "cmd-]",
        "ctrl-cmd-down",
        "ctrl-cmd-right",
        "ctrl-cmd-backspace",
        "ctrl-shift-cmd-backspace",
        "cmd-z",
        "shift-cmd-z",
    ];
    const STEPS: usize = 12;
    let mut random = testing::Random::new();
    let mut fixture = Fixture::new("", cx);
    for _ in 0..DOCUMENTS {
        let text = [random.text(), random.text()].concat();
        fixture.open(&text);
        let selection = Selection {
            anchor: random.below(text.len() + 1),
            head: random.below(text.len() + 1),
        };
        fixture.update(|editor, window, cx| {
            editor.document.select(selection);
            editor.selection_changed(Follow::Caret, window, cx);
        });
        let mut pressed = Vec::new();
        for _ in 0..STEPS {
            let keys = KEYS[random.below(KEYS.len())];
            pressed.push(keys);
            fixture.press(keys);
            let markdown = fixture.read(|editor| {
                let expected = stet_core::markdown::Markdown::parse(editor.document.text());
                assert_eq!(editor.markdown, expected);
                editor.markdown.blocks().len()
            });
            assert!(markdown > 0);
            let area = fixture.caret_area();
            assert!(
                area.top() >= px(0.) && area.bottom() <= HEIGHT,
                "{area:?} after {pressed:?} in {text:?}"
            );
        }
    }
}

/// The Down key visits every line with a place in the window, and the Up key returns.
#[gpui_kit::test]
fn the_vertical_movement_visits_every_line(cx: &mut TestAppContext) {
    let mut random = testing::Random::new();
    let mut fixture = Fixture::new("", cx);
    for _ in 0..DOCUMENTS {
        let text = random.text();
        fixture.open(&text);
        fixture.press("cmd-up");
        let mut visited = vec![0];
        let count = fixture.read(|editor| editor.document.text().len()) + 2;
        for _ in 0..count {
            let head = fixture.head();
            fixture.press("down");
            if fixture.head() == head {
                break;
            }
            assert!(fixture.head() > head, "{text:?}");
            visited.push(fixture.head());
        }
        let length = fixture.read(|editor| editor.document.text().len());
        assert_eq!(fixture.head(), length, "{text:?}");
        let lines = fixture.update(visible_lines);
        for line in lines {
            let is_visited = visited
                .iter()
                .any(|position| line.start <= *position && *position <= line.end);
            assert!(is_visited, "{line:?} {visited:?} in {text:?}");
        }
    }
}

/// Returns the lines that have a place in the window when they contain the insertion
/// point.
fn visible_lines(
    editor: &mut super::Editor,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<super::Editor>,
) -> Vec<std::ops::Range<usize>> {
    let (flow, source) = editor.parts();
    let mut visible = Vec::new();
    for (index, block) in source.markdown.blocks().iter().enumerate() {
        let start = source.markdown.range(index).start;
        for line in block.lines() {
            let position = start + line.start;
            let source = Source {
                revealed: Some(position..position),
                ..source.clone()
            };
            let layout = flow.layout(index, &source, window, cx);
            if !layout.rows(&line).is_empty() {
                visible.push(position..start + line.end);
            }
        }
    }
    visible
}

/// Every step of the insertion point is visible, so it never stops in hidden text.
#[gpui_kit::test]
fn the_horizontal_movement_is_visible(cx: &mut TestAppContext) {
    let mut random = testing::Random::new();
    let mut fixture = Fixture::new("", cx);
    // The place in the block does not depend on the scroll position.
    let place = |fixture: &mut Fixture<'_>| {
        fixture.update(|editor, window, cx| {
            let head = editor.document.selection().head;
            let index = editor.markdown.block_at(head);
            let caret = Caret::at(head - editor.markdown.range(index).start);
            let (flow, source) = editor.parts();
            let layout = flow.layout(index, &source, window, cx);
            (index, layout.caret(caret, px(0.)))
        })
    };
    // The test draws a frame for every character.
    for _ in 0..DOCUMENTS / 10 {
        let text = random.text();
        fixture.open(&text);
        fixture.press("cmd-up");
        let length = fixture.read(|editor| editor.document.text().len());
        let mut before = place(&mut fixture);
        while fixture.head() < length {
            let head = fixture.head();
            fixture.press("right");
            let after = place(&mut fixture);
            // White space at the end of a wrapped row stays beside the column.
            let is_space = fixture.read(|editor| {
                let text = &editor.document.text()[head..fixture.head()];
                text.chars().all(char::is_whitespace)
            });
            assert!(before != after || is_space, "{head} in {text:?}");
            before = after;
        }
    }
}
