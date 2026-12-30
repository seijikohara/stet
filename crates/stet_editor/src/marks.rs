//! The marks that the app puts on the text, such as the findings of the review.

use std::{ops::Range, sync::Arc};

use gpui_kit::Pixels;
use stet_core::markdown::Block;

/// A range with an underline or with a color behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The bytes of the document.
    pub range: Range<usize>,
    /// The meaning.
    pub kind: MarkKind,
}

/// The meaning of a mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// The text can be better.
    Suggestion,
    /// The text has a problem.
    Warning,
    /// The user decided to keep the text.
    Kept,
    /// The text matches a search.
    SearchResult,
    /// The user selected this match of the search.
    CurrentSearchResult,
}

impl MarkKind {
    /// Returns whether a click on the text shows the reason of the mark.
    pub(crate) fn has_reason(self) -> bool {
        matches!(self, Self::Suggestion | Self::Warning | Self::Kept)
    }
}

/// The place of a visible mark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkPosition {
    /// The position in the list that the app passed to
    /// [`Editor::set_marks`](crate::Editor::set_marks).
    pub index: usize,
    /// The top of the first row of the mark, relative to the editor.
    pub top: Pixels,
    /// The height of the row.
    pub height: Pixels,
    /// The right side of the column of text, relative to the editor.
    pub column_end: Pixels,
}

/// The marks, with their positions in the list of the app.
#[derive(Debug, Default)]
pub(crate) struct Marks(Vec<(usize, Mark)>);

impl Marks {
    pub(crate) fn new(marks: Vec<Mark>) -> Self {
        Self(marks.into_iter().enumerate().collect())
    }

    /// Returns the marks that touch a range.
    pub(crate) fn within(&self, range: Range<usize>) -> impl Iterator<Item = &(usize, Mark)> {
        self.0
            .iter()
            .filter(move |(_, mark)| mark.range.start < range.end && range.start < mark.range.end)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Moves the marks after an edit. The app replaces them when the next review ends.
    /// Until then, a mark follows its text, and a mark whose text is gone disappears.
    pub(crate) fn follow(&mut self, edit: &TextChange) {
        self.0.retain_mut(|(_, mark)| {
            if edit.removes(&mark.range) {
                return false;
            }
            let Range { start, end } = &mut mark.range;
            *start = edit.moved(*start, true);
            *end = edit.moved(*end, false);
            start < end
        });
    }
}

/// The part of the text that an edit replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextChange {
    old: Range<usize>,
    new_length: usize,
    /// The bytes that the removed range can move to the left with the same result. The
    /// removal of `ab` in `cabab` has the same result at two places.
    slide: usize,
}

impl TextChange {
    /// Compares the changed blocks. `start` is their position in the document.
    pub(crate) fn between(start: usize, old: &[Arc<Block>], new: &[Arc<Block>]) -> Self {
        let text = |blocks: &[Arc<Block>]| {
            let sources = blocks.iter().map(|block| block.source.as_str());
            sources.collect::<String>()
        };
        let (old, new) = (text(old), text(new));
        let pairs = old.bytes().zip(new.bytes());
        let same_start = pairs.take_while(|(old, new)| old == new).count();
        let rest = old.len().min(new.len()) - same_start;
        let pairs = old.bytes().rev().zip(new.bytes().rev()).take(rest);
        let same_end = pairs.take_while(|(old, new)| old == new).count();
        let removed = same_start..old.len() - same_end;
        let before = old.as_bytes()[..removed.start].iter().rev();
        let last = old.as_bytes()[..removed.end].iter().rev();
        let slide = before.zip(last).take_while(|(before, last)| before == last);
        Self {
            slide: slide.count(),
            old: start + removed.start..start + removed.end,
            new_length: new.len() - same_end - same_start,
        }
    }

    /// Returns whether the change can be the removal of a text that contains the range.
    fn removes(&self, range: &Range<usize>) -> bool {
        self.new_length == 0
            && range.len() <= self.old.len()
            && self.old.start - self.slide <= range.start
            && range.end <= self.old.end
    }

    /// Returns the position of the same text after the change. A position inside the
    /// replaced text moves to the end or to the start of the new text.
    fn moved(&self, position: usize, moves_to_end: bool) -> usize {
        if position <= self.old.start && !(moves_to_end && position == self.old.start) {
            position
        } else if position >= self.old.end {
            position - self.old.len() + self.new_length
        } else if moves_to_end {
            self.old.start + self.new_length
        } else {
            self.old.start
        }
    }
}

#[cfg(test)]
mod tests {
    use stet_core::markdown::Markdown;

    use super::*;

    fn followed(before: &str, after: &str, marked: &str) -> Option<String> {
        let start = before.find(marked).unwrap();
        let mut marks = Marks::new(vec![Mark {
            range: start..start + marked.len(),
            kind: MarkKind::Warning,
        }]);
        let (old, new) = (Markdown::parse(before), Markdown::parse(after));
        marks.follow(&TextChange::between(0, old.blocks(), new.blocks()));
        let (_, mark) = marks.0.first()?;
        Some(after[mark.range.clone()].to_owned())
    }

    #[test]
    fn a_mark_follows_its_text() {
        let text = "one two three";
        for (after, marked) in [
            ("one two three!", Some("two")),
            ("one, two three", Some("two")),
            ("two three", Some("two")),
            ("one xtwo three", Some("two")),
            ("one twox three", Some("two")),
            ("one t-wo three", Some("t-wo")),
            ("one to three", Some("to")),
            ("one three", None),
            ("", None),
        ] {
            assert_eq!(followed(text, after, "two").as_deref(), marked, "{after:?}");
        }
    }
}
