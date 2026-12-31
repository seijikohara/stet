//! Tests with a window. Every character has the same width in relation to its size.

mod accessibility;
mod input;
mod movement;
mod pointer;
mod random;

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, size};

use super::*;
use crate::block::Caret;

const WIDTH: Pixels = px(600.);
const HEIGHT: Pixels = px(400.);

/// A window with an editor.
struct Fixture<'a> {
    editor: Entity<Editor>,
    cx: &'a mut VisualTestContext,
    events: Rc<RefCell<Vec<EditorEvent>>>,
}

impl<'a> Fixture<'a> {
    /// Opens a document. `¦` is the insertion point, and two of them are the selection.
    fn new(text: &str, cx: &'a mut TestAppContext) -> Self {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(cx);
        });
        let (editor, cx) = cx.add_window_view(|window, cx| Editor::new(Style::light(), window, cx));
        cx.simulate_resize(size(WIDTH, HEIGHT));
        cx.update(|window, cx| {
            window.activate_window();
            window.focus(&editor.focus_handle(cx), cx);
        });
        let events = Rc::<RefCell<Vec<EditorEvent>>>::default();
        let log = Rc::clone(&events);
        cx.update(|_, cx| {
            cx.subscribe(&editor, move |_, event: &EditorEvent, _| {
                log.borrow_mut().push(event.clone());
            })
            .detach();
        });
        let mut fixture = Self { editor, cx, events };
        fixture.open(text);
        fixture
    }

    fn open(&mut self, text: &str) {
        let mut parts = text.split('¦').map(str::len);
        let before = parts.next().unwrap_or(0);
        let selected = parts.next().filter(|_| parts.next().is_some());
        let has_caret = text.contains('¦');
        let contents = Contents::from_bytes(text.replace('¦', "").into_bytes()).unwrap();
        self.update(|editor, window, cx| {
            editor.open(contents, None, cx);
            if has_caret {
                let end = before + selected.unwrap_or(0);
                editor.document.select(Selection::over(before..end));
                editor.selection_changed(Follow::Caret, window, cx);
            }
        });
        self.events.borrow_mut().clear();
    }

    fn update<R>(
        &mut self,
        update: impl FnOnce(&mut Editor, &mut Window, &mut Context<Editor>) -> R,
    ) -> R {
        let result = self.editor.update_in(self.cx, update);
        self.cx.run_until_parked();
        result
    }

    fn read<R>(&self, read: impl FnOnce(&Editor) -> R) -> R {
        self.editor.read_with(self.cx, |editor, _| read(editor))
    }

    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    /// Returns the text with `¦` at the insertion point, or around the selection.
    fn text(&self) -> String {
        self.read(|editor| {
            let selection = editor.document.selection().range();
            let mut text = editor.document.text().to_owned();
            text.insert(selection.end, '¦');
            if !selection.is_empty() {
                text.insert(selection.start, '¦');
            }
            text
        })
    }

    /// Returns the place of the first `text` in the window.
    fn place_of(&mut self, text: &str) -> Point<Pixels> {
        self.update(|editor, window, cx| {
            let index = editor.document.text().find(text).unwrap();
            let area = editor.area_of(Caret::at(index), window, cx).unwrap();
            // The first character is at the right side of the position.
            area.center() + editor.frame.bounds.origin + point(px(2.), px(0.))
        })
    }

    fn caret_area(&mut self) -> Bounds<Pixels> {
        self.update(|editor, window, cx| {
            let caret = editor.caret();
            editor.area_of(caret, window, cx).unwrap()
        })
    }

    fn head(&self) -> usize {
        self.read(|editor| editor.document.selection().head)
    }
}

#[gpui_kit::test]
fn the_window_follows_the_insertion_point(cx: &mut TestAppContext) {
    let text = "A line of the text.\n\n".repeat(100);
    let mut fixture = Fixture::new(&text, cx);
    for (keys, position) in [("cmd-down", text.len()), ("cmd-up", 0)] {
        fixture.press(keys);
        assert_eq!(fixture.head(), position);
        let area = fixture.caret_area();
        assert!(
            area.top() >= px(0.) && area.bottom() <= HEIGHT,
            "{keys} {area:?}"
        );
    }
}

#[gpui_kit::test]
fn the_marks_do_not_move_the_lines(cx: &mut TestAppContext) {
    let text = "# Title\n\nSome *text*.\n\n> A quote\n\n- [ ] Item\n  1. Two\n\n\
                ```rust\nlet a = 1;\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n---\n\n\
                Title\n===\n\n> [!NOTE]\n> Text\n\n> [!info]- A *title*\n> Text\n\n\
                > [!info]\n\n[a]: https://a.example\n\n<b>\n";
    let mut fixture = Fixture::new(text, cx);
    let heights = |fixture: &mut Fixture<'_>| {
        fixture.update(|editor, window, cx| {
            let (flow, source) = editor.parts();
            let count = source.markdown.blocks().len();
            let layouts = (0..count).map(|index| flow.layout(index, &source, window, cx).height);
            layouts.collect::<Vec<_>>()
        })
    };
    let expected = heights(&mut fixture);
    for index in 0..text.len() {
        fixture.update(|editor, _, _| editor.document.move_to(index, false));
        assert_eq!(heights(&mut fixture), expected, "{index}");
    }
}

#[gpui_kit::test]
fn the_letters_are_in_the_middle_of_their_row(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("# Title\n\nSome text.\n\n```\nlet a = 1;\n```\n", cx);
    fixture.update(|editor, window, cx| {
        let style = editor.style.clone();
        let (flow, source) = editor.parts();
        for (index, name) in [(0, &style.font), (2, &style.font), (4, &style.code_font)] {
            let layout = flow.layout(index, &source, window, cx);
            let paragraph = &layout.boxes.last().unwrap().paragraph;
            let system = window.text_system();
            let font = system.resolve_font(&font(name.clone()));
            let letter = paragraph.letter_size();
            let above = paragraph.baseline() - system.ascent(font, letter);
            let bottom = paragraph.baseline() + system.descent(font, letter).abs();
            let below = paragraph.line_height() - bottom;
            assert!((above - below).abs() < px(0.01), "{above:?} {below:?}");
        }
    });
}

#[gpui_kit::test]
fn the_first_visible_line_stays_in_place(cx: &mut TestAppContext) {
    let mut text = "Some text of a paragraph.\n\n".repeat(60);
    text.push_str("The first visible line.\n\n");
    text.push_str(&"More text of a paragraph.\n\n".repeat(60));
    let mut fixture = Fixture::new(&text, cx);
    let start = text.find("The first").unwrap();
    fixture.update(|editor, window, cx| editor.reveal(start..start, window, cx));
    let top = fixture.caret_area().top();
    // A longer paragraph above the window gets another height.
    let edit = stet_core::document::Edit {
        replacements: vec![stet_core::document::Replacement::new(
            0..0,
            "Many words before the text. ".repeat(20),
        )],
        selection: Selection::caret(start + 28 * 20),
    };
    fixture.update(|editor, window, cx| editor.edit(Command::Apply(edit), window, cx));
    assert_eq!(fixture.caret_area().top(), top);
    let position = fixture.read(Editor::scroll_position);
    assert!(position.block > 80, "{position:?}");
}

#[gpui_kit::test]
fn the_focus_mode_keeps_the_line_in_the_middle(cx: &mut TestAppContext) {
    let text = "A line of the text.\n\n".repeat(40);
    let mut fixture = Fixture::new(&text, cx);
    fixture.update(|editor, _, cx| editor.set_focus_mode(true, cx));
    for keys in ["cmd-up", "down down down", "cmd-down", "up"] {
        fixture.press(keys);
        let center = fixture.caret_area().center().y;
        assert!((center - HEIGHT / 2.).abs() < px(1.), "{keys} {center:?}");
    }
    assert_eq!(fixture.read(Editor::current_block), Some(79));
}

#[gpui_kit::test]
fn the_editor_reports_the_places_of_the_marks(cx: &mut TestAppContext) {
    let mut fixture = Fixture::new("One word.\n\nTwo words.\n¦", cx);
    let mark = |range, kind| Mark { range, kind };
    fixture.update(|editor, _, cx| {
        let marks = vec![
            mark(15..20, MarkKind::Warning),
            mark(4..8, MarkKind::Suggestion),
        ];
        editor.set_marks(marks, cx);
    });
    let places = |fixture: &Fixture<'_>| {
        fixture.read(|editor| {
            let positions = editor.mark_positions().iter();
            positions
                .map(|position| (position.index, position.top))
                .collect::<Vec<_>>()
        })
    };
    let before = places(&fixture);
    assert_eq!([before[0].0, before[1].0], [1, 0]);
    assert!(before[0].1 < before[1].1);
    // The marks follow the text until the next review.
    fixture.press("cmd-up");
    fixture.cx.simulate_input("New ");
    let marks = fixture.read(Editor::visible_marks);
    assert_eq!(
        marks,
        [(19..24, MarkKind::Warning), (8..12, MarkKind::Suggestion)]
    );
    assert_eq!(places(&fixture), before);
}
