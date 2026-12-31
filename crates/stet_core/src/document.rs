//! The text that the user edits: selection, undo, input methods, and files.

mod body;
mod conflict;
mod contents;
mod edit;
mod encoding;
mod flush;
mod history;
mod known;
mod merge;
#[cfg(test)]
mod random;

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation as _;

pub use self::{
    body::LineEnding,
    conflict::Conflict,
    contents::{Contents, Format, TEMPORARY_PREFIX},
    edit::{Edit, Replacement, Selection},
    encoding::Encoding,
    known::{Fingerprint, KnownEncoding},
};
use self::{
    conflict::Tracked,
    history::{History, Origin},
    merge::{conversion, merge},
};
pub(crate) use self::{contents::read_bytes, encoding::Hint};
use crate::text;

/// A movement of the insertion point that does not depend on the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// To the character before.
    Left,
    /// To the character after.
    Right,
    /// To the start of the word, or of the word before.
    WordLeft,
    /// To the end of the word, or of the word after.
    WordRight,
    /// To the start of the line of the text.
    LineStart,
    /// To the end of the line of the text.
    LineEnd,
    /// To the start of the paragraph, or of the paragraph before.
    ParagraphStart,
    /// To the end of the paragraph, or of the paragraph after.
    ParagraphEnd,
    /// To the start of the document.
    DocumentStart,
    /// To the end of the document.
    DocumentEnd,
}

/// A text with an insertion point and a history.
///
/// Positions are bytes of [`Document::text`]. The methods for input methods take
/// UTF-16 units, because macOS counts in them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    contents: Contents,
    /// The contents of the file when the application last read or wrote it.
    saved: Contents,
    selection: Selection,
    /// Text that an input method has not confirmed yet.
    marked: Option<Range<usize>>,
    history: History,
    conflicts: Vec<Conflict>,
    /// The number of all conflicts until now. The next conflict gets it as its `id`.
    conflict_count: usize,
}

impl Document {
    /// Starts to edit a file, with the insertion point at the start.
    pub fn new(contents: Contents) -> Self {
        Self {
            saved: contents.clone(),
            contents,
            ..Self::default()
        }
    }

    /// Returns the text. Every line ends with `\n`, also when the file has other line
    /// breaks.
    pub fn text(&self) -> &str {
        self.contents.text()
    }

    /// Returns a copy for [`Contents::write`]. A background thread can write the
    /// copy while the user continues to type.
    pub fn contents(&self) -> Contents {
        self.contents.clone()
    }

    /// Returns the contents that the file had when the application last read or
    /// wrote it. [`Contents::write`] compares the file with them.
    pub fn saved_contents(&self) -> Contents {
        self.saved.clone()
    }

    /// Returns the encoding and the line break for the next save.
    pub fn format(&self) -> Format {
        self.contents.format
    }

    /// Returns the format of [`Document::saved_contents`].
    pub fn saved_format(&self) -> Format {
        self.saved.format
    }

    /// Selects UTF-8 for the next save. The user cannot undo the selection.
    pub fn convert_to_utf8(&mut self) {
        // Many programs do not expect a byte order mark in UTF-8.
        self.contents.format.encoding = Encoding::Utf8;
    }

    fn is_converted(&self) -> bool {
        self.contents.format.encoding != self.saved.format.encoding
    }

    /// Returns whether the text, a line break, or the encoding differs from the file.
    pub fn is_modified(&self) -> bool {
        self.is_converted() || self.contents.body != self.saved.body
    }

    /// Records that the file now has these contents.
    pub fn mark_saved(&mut self, contents: Contents) {
        self.saved = contents;
        self.history.seal();
    }

    /// Adds the changes that another application made to the file.
    ///
    /// `disk` is the current file. The user can undo the merge in one step. When
    /// both sides changed the same lines, the document keeps the text of the
    /// user, and [`Document::conflicts`] has the other version.
    ///
    /// When the other application converted the line breaks of the whole file, the
    /// document and its history also get the new line breaks. An undo does not bring
    /// back the old ones.
    pub fn merge(&mut self, disk: Contents) {
        if let Some(ending) = conversion(&self.saved.body, &disk.body) {
            self.saved.body.set_endings(ending);
            self.contents.body.set_endings(ending);
            self.history.set_endings(ending);
            for conflict in &mut self.conflicts {
                conflict.set_endings(ending);
            }
        }
        let merge = merge(
            &self.saved.body,
            &self.contents.body,
            &disk.body,
            &self.conflicts,
        );
        let mut index = 0;
        self.conflicts.retain(|_| {
            index += 1;
            !merge.outdated.contains(&(index - 1))
        });
        if !merge.replacements.is_empty() {
            let selection = self.selection.after(&merge.replacements);
            self.apply(&Edit {
                replacements: merge.replacements,
                selection,
            });
        }
        for conflict in merge.conflicts {
            self.conflicts.push(Conflict {
                id: self.conflict_count,
                ..conflict
            });
            self.conflict_count += 1;
        }
        let format = self.contents.format;
        self.contents.format = if self.is_converted() {
            // The user selected the encoding.
            Format {
                line_ending: disk.format.line_ending,
                ..format
            }
        } else {
            disk.format
        };
        self.mark_saved(disk);
    }

    /// Returns the places where the user has to select a version. Their ranges do not
    /// overlap.
    pub fn conflicts(&self) -> &[Conflict] {
        &self.conflicts
    }

    /// Selects the version of the other application in one step. The text outside the
    /// range of the conflict does not change.
    pub fn use_their_version(&mut self, conflict: usize) {
        if conflict < self.conflicts.len() {
            let conflict = self.conflicts.remove(conflict);
            let replacement = conflict.replacement(self.text());
            let (start, end) = (replacement.range.start, replacement.range.end);
            let new_end = start + replacement.text.len();
            // Two conflicts can touch. The new text is not a part of the other one.
            let moved = |index: usize| index - end + new_end;
            let ranges = self.conflicts.iter().map(|other| match &other.range {
                range if range.end <= start => range.clone(),
                range => moved(range.start)..moved(range.end),
            });
            let ranges = ranges.collect::<Vec<_>>();
            self.apply(&Edit {
                selection: Selection::caret(new_end),
                replacements: vec![replacement],
            });
            for (other, range) in self.conflicts.iter_mut().zip(ranges) {
                other.range = range;
            }
        }
    }

    /// Selects the version of the user, which the text already contains.
    pub fn use_own_version(&mut self, conflict: usize) {
        if conflict < self.conflicts.len() {
            self.conflicts.remove(conflict);
        }
    }

    /// Selects the version of the user for all conflicts.
    pub fn use_own_versions(&mut self) {
        self.conflicts.clear();
    }

    /// Returns the insertion point and the selection.
    pub const fn selection(&self) -> Selection {
        self.selection
    }

    /// Returns the selected text.
    pub fn selected_text(&self) -> &str {
        &self.text()[self.selection.range()]
    }

    /// Changes the selection.
    pub fn select(&mut self, selection: Selection) {
        self.selection = self.valid(selection);
        self.history.seal();
    }

    /// Moves the insertion point to `index`. With `extends`, the other end of
    /// the selection stays in place.
    pub fn move_to(&mut self, index: usize, extends: bool) {
        self.select(Selection {
            anchor: if extends {
                self.selection.anchor
            } else {
                index
            },
            head: index,
        });
    }

    /// Selects the whole text.
    pub fn select_all(&mut self) {
        self.select(Selection::over(0..self.text().len()));
    }

    /// Moves the insertion point.
    pub fn go(&mut self, motion: Motion, extends: bool) {
        let selection = self.selection.range();
        let index = match motion {
            // Without the Shift key, an arrow key first removes the selection.
            Motion::Left if !extends && !selection.is_empty() => selection.start,
            Motion::Right if !extends && !selection.is_empty() => selection.end,
            _ => self.destination(motion),
        };
        self.move_to(index, extends);
    }

    fn destination(&self, motion: Motion) -> usize {
        let head = self.selection.head;
        let (before, after) = self.text().split_at(head);
        match motion {
            Motion::Left => before
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(index, _)| index),
            Motion::Right => head + after.graphemes(true).next().map_or(0, str::len),
            Motion::WordLeft => before
                .unicode_word_indices()
                .next_back()
                .map_or(0, |(index, _)| index),
            Motion::WordRight => after
                .unicode_word_indices()
                .next()
                .map_or(self.text().len(), |(index, word)| head + index + word.len()),
            Motion::LineStart => text::line_start(self.text(), head),
            Motion::LineEnd => text::line_end(self.text(), head),
            Motion::ParagraphStart => self.paragraph_start(before.trim_ascii_end().len()),
            Motion::ParagraphEnd => {
                self.paragraph_end(self.text().len() - after.trim_ascii_start().len())
            }
            Motion::DocumentStart => 0,
            Motion::DocumentEnd => self.text().len(),
        }
    }

    /// Returns the start of the lines with text around `index`.
    fn paragraph_start(&self, index: usize) -> usize {
        let mut start = text::line_start(self.text(), index);
        while start > 0 {
            let previous = text::line_start(self.text(), start - 1);
            if text::is_blank(&self.text()[previous..start]) {
                break;
            }
            start = previous;
        }
        start
    }

    /// Returns the end of the lines with text around `index`.
    fn paragraph_end(&self, index: usize) -> usize {
        let mut end = text::line_end(self.text(), index);
        while end < self.text().len() {
            let next = text::after_break(self.text(), end);
            let next_end = text::line_end(self.text(), next);
            if text::is_blank(&self.text()[next..next_end]) {
                break;
            }
            end = next_end;
        }
        end
    }

    /// Returns the word, the white space, or the punctuation at `index`. A double
    /// click selects it.
    pub fn word_range(&self, index: usize) -> Range<usize> {
        let line = self.line_range(index);
        self.text()[line.clone()]
            .split_word_bound_indices()
            .map(|(start, word)| line.start + start..line.start + start + word.len())
            .find(|word| index < word.end || word.end == line.end)
            .unwrap_or(line)
    }

    /// Returns the line at `index` without its line break. A triple click selects
    /// it.
    pub fn line_range(&self, index: usize) -> Range<usize> {
        let index = self.text().floor_char_boundary(index);
        text::line_start(self.text(), index)..text::line_end(self.text(), index)
    }

    /// Replaces the selection as a step of its own. Use the method for text from
    /// the clipboard.
    pub fn insert(&mut self, new_text: &str) {
        let range = self.selection.range();
        self.replace_bytes(range, new_text, Origin::Command);
    }

    /// Removes the selection. Without a selection, removes the text between the
    /// insertion point and the destination of `motion`.
    pub fn delete(&mut self, motion: Motion) {
        let head = self.selection.head;
        let range = if self.selection.is_empty() {
            let destination = self.destination(motion);
            head.min(destination)..head.max(destination)
        } else {
            self.selection.range()
        };
        self.replace_bytes(range, "", Origin::Deleting);
    }

    /// Applies a change in one step.
    pub fn apply(&mut self, edit: &Edit) {
        self.record(edit, Origin::Command);
    }

    fn replace_bytes(&mut self, range: Range<usize>, new_text: &str, origin: Origin) {
        let new_text = new_text.replace("\r\n", "\n").replace('\r', "\n");
        let selection = Selection::caret(range.start + new_text.len());
        self.record(
            &Edit {
                replacements: vec![Replacement::new(range, new_text)],
                selection,
            },
            origin,
        );
    }

    fn record(&mut self, edit: &Edit, origin: Origin) {
        let edit = &*edit.adapted(self.contents.format.encoding);
        let first = self.contents.format.line_ending;
        let text = Tracked {
            body: &mut self.contents.body,
            conflicts: &mut self.conflicts,
        };
        self.history
            .apply(text, edit, origin, self.selection, first);
        self.selection = self.valid(edit.selection);
        self.marked = None;
    }

    fn valid(&self, selection: Selection) -> Selection {
        Selection {
            anchor: self.text().floor_char_boundary(selection.anchor),
            head: self.text().floor_char_boundary(selection.head),
        }
    }

    /// Returns whether [`Document::undo`] has an effect.
    pub const fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Returns whether [`Document::redo`] has an effect.
    pub const fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Reverts the last step. Text that the user typed without a pause in place
    /// is one step.
    pub fn undo(&mut self) {
        let text = Tracked {
            body: &mut self.contents.body,
            conflicts: &mut self.conflicts,
        };
        if let Some(selection) = self.history.undo(text) {
            self.selection = selection;
            self.marked = None;
        }
    }

    /// Applies the last reverted step again.
    pub fn redo(&mut self) {
        let text = Tracked {
            body: &mut self.contents.body,
            conflicts: &mut self.conflicts,
        };
        if let Some(selection) = self.history.redo(text) {
            self.selection = selection;
            self.marked = None;
        }
    }

    /// Returns the text that an input method has not confirmed yet.
    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// Accepts the text of an input method.
    pub fn unmark(&mut self) {
        self.marked = None;
    }

    /// Types text. Replaces the range in UTF-16 units, the marked text, or the
    /// selection.
    pub fn replace(&mut self, range: Option<Range<usize>>, new_text: &str) {
        let range = self.replaced_range(range);
        self.replace_bytes(range, new_text, Origin::Typing);
    }

    /// Replaces text with the text that an input method has not confirmed yet.
    /// `selection` is the selected part of the new text in UTF-16 units.
    pub fn replace_and_mark(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        selection: Option<Range<usize>>,
    ) {
        let range = self.replaced_range(range);
        let start = range.start;
        self.replace_bytes(range, new_text, Origin::Typing);
        // The document can have other line breaks than `new_text`.
        let end = self.selection.head;
        self.marked = (start < end).then_some(start..end);
        if let Some(selection) = selection {
            let index = |units| start + text::byte_index(&self.text()[start..end], units);
            self.selection = Selection {
                anchor: index(selection.start),
                head: index(selection.end),
            };
        }
    }

    fn replaced_range(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|range| self.from_utf16(&range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.range())
    }

    /// Converts a range of UTF-16 units to a range of bytes.
    pub fn from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let start = text::byte_index(self.text(), range.start);
        let length = range.end.saturating_sub(range.start);
        start..start + text::byte_index(&self.text()[start..], length)
    }

    /// Converts a range of bytes to a range of UTF-16 units.
    pub fn to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        let start = text::utf16_len(&self.text()[..range.start]);
        start..start + text::utf16_len(&self.text()[range.clone()])
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn document(text: &str) -> Document {
        Document::new(contents(text))
    }

    fn contents(text: &str) -> Contents {
        Contents::new(text, Format::default())
    }

    fn type_each(document: &mut Document, text: &str) {
        for character in text.chars() {
            document.replace(None, &character.to_string());
        }
    }

    /// Returns the positions that repeated movements reach.
    fn stops(document: &mut Document, motion: Motion) -> Vec<usize> {
        let mut stops = Vec::new();
        loop {
            let before = document.selection().head;
            document.go(motion, false);
            if document.selection().head == before {
                return stops;
            }
            stops.push(document.selection().head);
        }
    }

    #[test]
    fn typed_text_is_one_step() {
        let mut document = document("");
        type_each(&mut document, "hello");
        document.undo();
        assert_eq!(document.text(), "");
        document.redo();
        assert_eq!(document.text(), "hello");
        assert_eq!(document.selection(), Selection::caret(5));

        type_each(&mut document, "!\nnext");
        document.undo();
        assert_eq!(document.text(), "hello!\n");
        document.undo();
        assert_eq!(document.text(), "hello!");
        document.undo();
        assert_eq!(document.text(), "hello");
    }

    /// The signs of an input method, and the signs of Shift_JIS and EUC-JP.
    const SIGNS: (&str, &str) = ("〜—‖−¢£¬", "～―∥－￠￡￢");

    fn japanese(text: &str, encoding: Encoding) -> Document {
        let format = Format {
            encoding,
            ..Format::default()
        };
        Document::new(Contents::new(text, format))
    }

    #[test]
    fn typed_signs_get_the_form_of_the_encoding() {
        // The bytes of the text decide the encoding.
        let old = "これは入力";
        for encoding in [Encoding::ShiftJis, Encoding::EucJp] {
            let mut document = japanese(old, encoding);
            type_each(&mut document, SIGNS.0);
            type_each(&mut document, "a");
            let text = format!("{}a{old}", SIGNS.1);
            assert_eq!(document.text(), text);
            assert_eq!(document.selection().head, text.len() - old.len());
            // A file with the bytes has the same text as the document.
            let bytes = document.contents().to_bytes().unwrap();
            assert_eq!(Contents::from_bytes(bytes).unwrap().text(), text);
            document.undo();
            assert_eq!(document.text(), old);
            document.redo();
            assert_eq!(document.text(), text);
        }
        let mut document = document("");
        document.insert(SIGNS.0);
        assert_eq!(document.text(), SIGNS.0);
    }

    #[test]
    fn a_sign_with_more_bytes_moves_the_selection() {
        let mut document = japanese("one two", Encoding::ShiftJis);
        document.apply(&Edit {
            replacements: vec![Replacement::new(0..3, "¢1¢"), Replacement::new(4..7, "£2")],
            selection: Selection {
                anchor: "¢1¢ £".len(),
                head: "¢1".len(),
            },
        });
        assert_eq!(document.text(), "￠1￠ ￡2");
        assert_eq!(document.selected_text(), "￠ ￡");
        assert!(document.selection().is_reversed());
        document.undo();
        assert_eq!(document.text(), "one two");

        // The input method selects a part of its text.
        document.go(Motion::DocumentEnd, false);
        document.replace_and_mark(None, "¢〜b", Some(1..2));
        assert_eq!(document.selected_text(), "～");
        assert_eq!(document.marked(), Some(7.."one two￠～b".len()));
        document.replace(None, "¢〜");
        assert_eq!(document.text(), "one two￠～");
        assert_eq!(document.marked(), None);
    }

    #[test]
    fn a_movement_starts_a_new_step() {
        let mut document = document("");
        type_each(&mut document, "ab");
        document.go(Motion::Left, false);
        document.go(Motion::Right, false);
        type_each(&mut document, "cd");
        document.undo();
        assert_eq!(document.text(), "ab");
        assert!(document.can_undo() && document.can_redo());
        type_each(&mut document, "x");
        assert!(!document.can_redo());
    }

    #[test]
    fn deletions_in_a_row_are_one_step() {
        let mut document = document("abcdef");
        document.move_to(4, false);
        document.delete(Motion::Left);
        document.delete(Motion::Left);
        document.delete(Motion::Right);
        assert_eq!(document.text(), "abf");
        document.undo();
        assert_eq!(document.text(), "abcdef");
        assert_eq!(document.selection(), Selection::caret(4));
        assert!(!document.can_undo());
    }

    #[test]
    fn pasted_text_is_a_step_of_its_own() {
        let mut document = document("");
        type_each(&mut document, "ab");
        document.insert("1\r\n2\r3");
        type_each(&mut document, "c");
        assert_eq!(document.text(), "ab1\n2\n3c");
        document.undo();
        document.undo();
        assert_eq!(document.text(), "ab");
    }

    #[test]
    fn an_edit_with_several_replacements_is_one_step() {
        let mut document = document("one two three");
        document.apply(&Edit {
            replacements: vec![
                Replacement::new(0..3, "1"),
                Replacement::new(4..4, "x"),
                Replacement::new(8..13, "threeee"),
            ],
            selection: Selection::caret(1),
        });
        assert_eq!(document.text(), "1 xtwo threeee");
        document.undo();
        assert_eq!(document.text(), "one two three");
        document.redo();
        assert_eq!(document.text(), "1 xtwo threeee");
    }

    #[test]
    fn one_key_removes_a_whole_emoji() {
        let mut document = document("a👨‍👩‍👧b");
        document.go(Motion::DocumentEnd, false);
        document.go(Motion::Left, false);
        document.delete(Motion::Left);
        assert_eq!(document.text(), "ab");
        document.delete(Motion::Right);
        document.delete(Motion::Right);
        assert_eq!(document.text(), "a");
    }

    #[test]
    fn moves_between_words() {
        let mut document = document("one, two  カタカナと\n漢字 x");
        let right = stops(&mut document, Motion::WordRight);
        assert_eq!(right[..3], [3, 8, 22]);
        assert_eq!(right.last(), Some(&document.text().len()));
        let left = stops(&mut document, Motion::WordLeft);
        assert_eq!(left[left.len() - 3..], [10, 5, 0]);
        assert_eq!(document.word_range(1), 0..3);
        assert_eq!(document.word_range(3), 3..4);
        assert_eq!(document.word_range(13), 10..22);
        // A click behind the last character selects the last word.
        assert_eq!(document.word_range(25), 22..25);
    }

    #[test]
    fn moves_between_lines_and_paragraphs() {
        let mut document = document("a\nbc\n\n\nde\nf\n");
        assert_eq!(stops(&mut document, Motion::ParagraphEnd), [4, 11, 12]);
        assert_eq!(stops(&mut document, Motion::ParagraphStart), [7, 0]);
        document.move_to(3, false);
        document.go(Motion::LineEnd, true);
        assert_eq!(document.selected_text(), "c");
        document.go(Motion::LineStart, true);
        assert_eq!(document.selected_text(), "b");
        assert!(document.selection().is_reversed());
        document.go(Motion::Right, false);
        assert_eq!(document.selection(), Selection::caret(3));
    }

    #[test]
    fn a_movement_in_an_empty_document_stays() {
        let mut document = document("");
        for motion in [
            Motion::Left,
            Motion::Right,
            Motion::WordLeft,
            Motion::WordRight,
            Motion::LineStart,
            Motion::LineEnd,
            Motion::ParagraphStart,
            Motion::ParagraphEnd,
            Motion::DocumentEnd,
        ] {
            assert_eq!(stops(&mut document, motion), []);
            document.delete(motion);
        }
        assert_eq!(document.word_range(0), 0..0);
        assert!(!document.can_undo());
    }

    #[test]
    fn an_input_method_replaces_its_own_text() {
        let mut document = document("東");
        document.go(Motion::DocumentEnd, false);
        document.replace_and_mark(None, "にほ", Some(2..2));
        assert_eq!(document.text(), "東にほ");
        assert_eq!(document.marked(), Some(3..9));
        document.replace_and_mark(None, "日本", Some(0..1));
        assert_eq!(document.text(), "東日本");
        assert_eq!(document.selected_text(), "日");
        document.replace(None, "日本");
        assert_eq!(document.text(), "東日本");
        assert_eq!(document.marked(), None);
        assert_eq!(document.selection(), Selection::caret(9));
        // The candidates of the input method are not steps.
        document.undo();
        assert_eq!(document.text(), "東");
        assert!(!document.can_undo());
    }

    #[test]
    fn a_canceled_input_method_leaves_no_step() {
        let mut document = document("a");
        document.replace_and_mark(None, "か", None);
        document.replace_and_mark(None, "", None);
        assert_eq!(document.text(), "a");
        assert_eq!(document.marked(), None);
        assert!(!document.can_undo());
    }

    #[test]
    fn an_input_method_can_replace_other_text() {
        let mut document = document("a😀語b");
        document.replace_and_mark(Some(1..4), "xyz", Some(1..2));
        assert_eq!(document.text(), "axyzb");
        assert_eq!(document.marked(), Some(1..4));
        assert_eq!(document.selected_text(), "y");
        document.undo();
        assert_eq!(document.text(), "a😀語b");
    }

    #[test]
    fn converts_positions_for_macos() {
        let document = document("a😀語");
        assert_eq!(document.to_utf16(&(1..5)), 1..3);
        assert_eq!(document.from_utf16(&(1..3)), 1..5);
        assert_eq!(document.from_utf16(&(0..99)), 0..8);
        assert_eq!(document.from_utf16(&(3..3)), 5..5);
    }

    #[test]
    fn an_index_inside_a_character_becomes_valid() {
        let mut document = document("語a");
        document.move_to(2, false);
        assert_eq!(document.selection(), Selection::caret(0));
        document.move_to(99, true);
        assert_eq!(document.selection().range(), 0..4);
    }

    #[test]
    fn saves_a_file_while_the_user_types() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        fs::write(&path, "\u{FEFF}one\r\ntwo\r\n").unwrap();
        let mut document = Document::new(Contents::read(&path).unwrap());
        assert!(!document.is_modified());
        document.move_to(3, false);
        document.replace(None, "\n");
        assert!(document.is_modified());

        let (contents, expected) = (document.contents(), document.saved_contents());
        document.replace(None, "x");
        contents.write(&path, Some(&expected)).unwrap();
        document.mark_saved(contents);

        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "\u{FEFF}one\r\n\r\ntwo\r\n"
        );
        assert!(document.is_modified());
        document.undo();
        assert!(!document.is_modified());
    }

    /// Returns the bytes that the application writes.
    fn written(document: &Document) -> String {
        String::from_utf8(document.contents().to_bytes().unwrap()).unwrap()
    }

    fn read(source: &str) -> Contents {
        Contents::from_bytes(source.into()).unwrap()
    }

    #[test]
    fn an_undo_keeps_the_line_breaks_after_another_application_added_a_line() {
        let mut document = Document::new(read("one\r\ntwo\r\n"));
        document.merge(read("one\r\ntwo\r\nlog\n"));
        assert_eq!(document.conflicts(), []);
        assert_eq!(written(&document), "one\r\ntwo\r\nlog\n");
        document.undo();
        assert_eq!(written(&document), "one\r\ntwo\r\n");
        document.redo();
        assert_eq!(written(&document), "one\r\ntwo\r\nlog\n");
    }

    #[test]
    fn a_save_that_unifies_the_line_breaks_is_not_a_change_of_the_file() {
        let mut document = Document::new(read("one\r\ntwo\nthree\r\n"));
        let start = document.text().find("three").unwrap();
        document.move_to(start, false);
        document.delete(Motion::Left);
        assert_eq!(written(&document), "one\r\ntwothree\r\n");
        document.mark_saved(document.contents());
        assert_eq!(
            document.saved_contents(),
            read("one\r\ntwothree\r\n"),
            "the file did not change"
        );
        document.undo();
        assert_eq!(written(&document), "one\r\ntwo\nthree\r\n");
    }

    #[test]
    fn a_selected_encoding_stays_until_the_next_save() {
        let format = Format {
            encoding: Encoding::Utf16Le,
            line_ending: LineEnding::CrLf,
        };
        let file = |text: &str| Contents::new(text, format);
        let mut document = Document::new(file("one\ntwo\n"));
        let old = document.contents();
        document.convert_to_utf8();
        assert!(document.is_modified());
        // The app finished a write that started before the selection.
        document.mark_saved(old);
        assert!(document.is_modified());
        document.merge(file("one\ntwo\nthree\n"));
        assert!(document.is_modified());
        assert_eq!(written(&document), "one\r\ntwo\r\nthree\r\n");
        document.mark_saved(document.contents());
        assert!(!document.is_modified());
    }

    #[test]
    fn a_document_gets_the_encoding_and_the_signs_of_the_new_file() {
        for encoding in [Encoding::ShiftJis, Encoding::EucJp] {
            let mut document = japanese("一\n二\n", encoding);
            document.merge(contents("一\n二〜三\n"));
            assert_eq!(document.text(), "一\n二〜三\n");
            assert_eq!(document.format().encoding, Encoding::Utf8);
            assert!(!document.is_modified());
            // UTF-8 has all signs, so the text of the user also stays.
            document.go(Motion::DocumentStart, false);
            type_each(&mut document, "—");
            assert_eq!(written(&document), "—一\n二〜三\n");
        }
        // The other direction: the next save writes Shift_JIS.
        let mut document = document("一\n二\n");
        document.merge(japanese("一\n二\n三\n", Encoding::ShiftJis).contents());
        assert_eq!(document.format().encoding, Encoding::ShiftJis);
        assert!(!document.is_modified());
    }

    #[test]
    fn a_conversion_of_the_line_breaks_stays_after_an_undo() {
        let mut document = Document::new(read("one\r\ntwo\nthree\r\n"));
        document.move_to(4, false);
        document.replace(None, "\n");
        document.mark_saved(document.contents());
        document.replace(None, "X");
        document.merge(read("one\n\ntwo\nthree\n"));
        assert_eq!(document.conflicts(), []);
        assert_eq!(written(&document), "one\n\nXtwo\nthree\n");
        document.undo();
        document.undo();
        assert_eq!(written(&document), "one\ntwo\nthree\n");
        document.redo();
        assert_eq!(written(&document), "one\n\ntwo\nthree\n");
    }

    #[test]
    fn an_edit_in_a_file_with_mixed_line_breaks_keeps_the_other_lines() {
        let mut document = Document::new(read("one\r\n\ntwo\n"));
        // The Delete key removes the empty line. The first line does not change.
        document.move_to(4, false);
        document.delete(Motion::Left);
        assert_eq!(written(&document), "one\r\ntwo\n");
        document.replace(None, "\n");
        assert_eq!(written(&document), "one\r\n\r\ntwo\n");
        document.undo();
        document.undo();
        assert_eq!(written(&document), "one\r\n\ntwo\n");
    }

    #[test]
    fn the_other_version_of_a_conflict_has_its_line_breaks() {
        let mut document = Document::new(read("one\r\ntwo\nthree\r\n"));
        document.move_to(4, false);
        document.replace(None, "2");
        document.merge(read("one\r\nTWO\nthree\r\n"));
        document.use_their_version(0);
        assert_eq!(written(&document), "one\r\nTWO\nthree\r\n");
        assert!(!document.is_modified());
    }

    #[test]
    fn a_conflict_follows_a_conversion_of_the_line_breaks() {
        let mut document = Document::new(read("one\r\ntwo\r\n"));
        document.replace(None, "1");
        document.merge(read("ONE\r\ntwo\r\n"));
        document.merge(read("ONE\ntwo\n"));
        document.use_their_version(0);
        assert_eq!(written(&document), "ONE\ntwo\n");
        assert!(!document.is_modified());
    }

    #[test]
    fn a_conflict_has_the_latest_version_of_the_file() {
        let mut document = document("a\nb\nc\nd\n");
        document.merge(contents("a\nb\nc\nd\n"));
        document.replace(None, "1");
        document.merge(contents("A\nb\nc\nd\n"));
        assert_eq!(document.conflicts()[0].theirs, "A\n");
        document.merge(contents("AA\nb\nc\nD\n"));
        assert_eq!(document.text(), "1a\nb\nc\nD\n");
        let [conflict] = document.conflicts() else {
            panic!("the versions of one place need one decision");
        };
        assert_eq!((conflict.range.clone(), &*conflict.theirs), (0..3, "AA\n"));
        // The other application writes the text of the user.
        document.merge(contents("1a\nb\nc\nD\n"));
        assert_eq!(document.conflicts(), []);
    }

    #[test]
    fn a_line_after_a_conflict_does_not_become_a_part_of_it() {
        // The other application writes no line break at the end.
        let mut document = document("a\nb");
        document.go(Motion::DocumentEnd, false);
        document.insert("!");
        document.merge(contents("a\nB"));
        document.insert("\nnew");
        document.use_their_version(0);
        assert_eq!(document.text(), "a\nB\nnew");
    }

    #[test]
    fn the_same_text_again_leaves_the_conflict() {
        let mut document = document("a\nb\n");
        document.move_to(3, false);
        document.insert("!");
        document.merge(contents("a\nB\n"));
        // The conflict now starts in the middle of a line.
        document.move_to(2, false);
        document.delete(Motion::Left);
        assert_eq!(document.conflicts()[0].range, 1..4);
        document.select(Selection::over(0..2));
        type_each(&mut document, "ab");
        assert_eq!(document.text(), "ab!\n");
        assert_eq!(document.conflicts()[0].range, 1..4);
    }

    #[test]
    fn a_line_with_another_line_break_conflicts_with_no_edit() {
        let mut document = Document::new(read("one\r\ntwo\r\n"));
        document.replace(None, "X");
        document.merge(read("one\r\ntwo\r\nlog\n"));
        assert_eq!(document.conflicts(), []);
        assert_eq!(written(&document), "Xone\r\ntwo\r\nlog\n");
    }

    #[test]
    fn merges_the_changes_of_another_application() {
        let mut document = document("one\ntwo\nthree\n");
        document.move_to(13, false);
        document.replace(None, "!");
        document.merge(contents("zero\none\ntwo\nthree\n"));
        assert_eq!(document.conflicts(), []);
        assert_eq!(document.text(), "zero\none\ntwo\nthree!\n");
        assert_eq!(document.selection(), Selection::caret(19));
        assert!(document.is_modified());
        document.undo();
        assert_eq!(document.text(), "one\ntwo\nthree!\n");
    }

    #[test]
    fn a_reload_keeps_the_place_of_the_user() {
        let mut document = document("one\ntwo\n");
        document.move_to(5, false);
        document.merge(contents("1\none\ntwo\n"));
        assert_eq!(document.conflicts(), []);
        assert_eq!(document.text(), "1\none\ntwo\n");
        assert_eq!(document.selection(), Selection::caret(7));
        assert!(!document.is_modified());
    }

    #[test]
    fn a_conflict_keeps_the_text_of_the_user() {
        let mut document = document("a\n");
        document.insert("ours ");
        document.merge(contents("theirs\n"));
        assert_eq!(document.text(), "ours a\n");
        assert_eq!(document.conflicts().len(), 1);
        let mut other = document.clone();
        document.use_their_version(0);
        assert_eq!(document.text(), "theirs\n");
        assert!(!document.is_modified());
        assert_eq!(document.conflicts(), []);
        other.use_own_version(0);
        assert_eq!(other.text(), "ours a\n");
        assert_eq!(other.conflicts(), []);
    }
}
