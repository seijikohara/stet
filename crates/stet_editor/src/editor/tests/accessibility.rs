//! Tests of the text for assistive technology.

use gpui_kit::{
    EntityInputHandler as _, TestAppContext,
    accesskit::{ActionData, TextSelection},
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::{random::testing::Random, *};

const DOCUMENTS: usize = 100;

impl Fixture<'_> {
    /// Asks for a selection like a screen reader. The positions are bytes of the text.
    fn select_accessible(&mut self, anchor: usize, focus: usize) {
        self.update(|editor, window, cx| {
            let selection = {
                let runs = editor.text_runs.borrow();
                let position = |index| runs.position(index).unwrap();
                TextSelection {
                    anchor: position(anchor),
                    focus: position(focus),
                }
            };
            let data = ActionData::SetTextSelection(selection);
            editor.on_select_accessible(Some(&data), window, cx);
        });
    }
}

#[gpui_kit::test]
fn a_screen_reader_reads_the_rows(cx: &mut TestAppContext) {
    let words = "abcdefghi ".repeat(8);
    let mut fixture = Fixture::new(&format!("# Title\n\n{words}\n¦"), cx);
    assert!(fixture.read(|editor| editor.text_runs.borrow().texts().is_empty()));
    fixture.cx.simulate_accessibility_activation();
    let texts = fixture.read(|editor| editor.text_runs.borrow().texts());
    let (first, second) = words.split_at(50);
    assert_eq!(
        texts,
        ["# Title\n", "\n", first, &format!("{second}\n"), ""]
    );
    let tree = fixture.update(|_, window, _| window.debug_a11y_tree_json());
    let tree = tree.unwrap();
    assert!(tree.contains("MultilineTextInput") && tree.contains("# Title"));
    fixture.select_accessible(2, 7);
    assert!(fixture.text().starts_with("# ¦Title¦\n"));
    // An input method controls the insertion point during a conversion.
    fixture.update(|editor, window, cx| {
        editor.replace_and_mark_text_in_range(None, "か", None, window, cx);
    });
    let head = fixture.head();
    fixture.select_accessible(0, 0);
    assert_eq!(fixture.head(), head);
}

#[gpui_kit::test]
fn the_runs_have_every_position_of_the_text(cx: &mut TestAppContext) {
    let mut random = Random::new();
    let mut fixture = Fixture::new("", cx);
    fixture.cx.simulate_accessibility_activation();
    // A character with more bytes than AccessKit can count.
    let long = format!("e{} a", "\u{301}".repeat(200));
    let documents = (0..DOCUMENTS).map(|_| random.text());
    for text in documents.chain([long]) {
        fixture.open(&text);
        fixture.read(|editor| {
            let text = editor.document.text();
            let runs = editor.text_runs.borrow();
            assert_eq!(runs.texts().concat(), text);
            for (index, _) in text.grapheme_indices(true) {
                let position = runs.position(index).unwrap();
                assert_eq!(runs.index(position), Some(index), "{index} in {text:?}");
            }
        });
    }
}

#[gpui_kit::test]
fn a_large_document_has_the_text_around_the_insertion_point(cx: &mut TestAppContext) {
    let text = "A line of the text.\n\n".repeat(20_000);
    let mut fixture = Fixture::new(&text, cx);
    fixture.cx.simulate_accessibility_activation();
    for keys in ["cmd-down", "pageup", "cmd-up"] {
        fixture.press(keys);
        let head = fixture.head();
        fixture.read(|editor| {
            let runs = editor.text_runs.borrow();
            let length = runs.texts().concat().len();
            assert!((60_000..140_000).contains(&length), "{length}");
            let position = runs.position(head).unwrap();
            assert_eq!(runs.index(position), Some(head));
        });
    }
}
