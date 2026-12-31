//! Changes of a text.

use std::{borrow::Cow, ops::Range};

use super::{
    Encoding,
    body::{Body, LineEnding},
};

/// The insertion point and the selection, in bytes of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The end of the selection that does not move.
    pub anchor: usize,
    /// The insertion point.
    pub head: usize,
}

impl Selection {
    /// Returns an insertion point without a selection.
    pub const fn caret(index: usize) -> Self {
        Self {
            anchor: index,
            head: index,
        }
    }

    /// Returns a selection with the insertion point at the end.
    pub const fn over(range: Range<usize>) -> Self {
        Self {
            anchor: range.start,
            head: range.end,
        }
    }

    /// Returns the selected bytes.
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    /// Returns whether the selection has no text.
    pub const fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Returns whether the insertion point is at the start of the selection.
    pub const fn is_reversed(&self) -> bool {
        self.head < self.anchor
    }

    /// Returns the selection after the replacements. An insertion point moves
    /// behind text that an edit inserts at its position.
    pub(crate) fn after(&self, replacements: &[Replacement]) -> Self {
        Self {
            anchor: moved(self.anchor, replacements, true),
            head: moved(self.head, replacements, true),
        }
    }

    /// Returns the selection of the same text after the replacements. Text that
    /// an edit inserts at an end stays outside.
    pub(crate) fn around_same_text(&self, replacements: &[Replacement]) -> Self {
        let range = self.range();
        let start = moved(range.start, replacements, !self.is_empty());
        let end = moved(range.end, replacements, false);
        if self.is_reversed() {
            Self {
                anchor: end,
                head: start,
            }
        } else {
            Self {
                anchor: start,
                head: end,
            }
        }
    }
}

/// New text for a range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replacement {
    /// The replaced bytes of the text before the edit.
    pub range: Range<usize>,
    /// The new text. Every line ends with `\n`.
    pub text: String,
    /// The line breaks of the first lines of the new text. The document decides the
    /// line breaks of the other lines, and of all lines without this value.
    endings: Option<Vec<LineEnding>>,
}

impl Replacement {
    /// Returns the replacement of `range` with `text`. A new line gets the line break
    /// of the line at the start of the range.
    pub fn new(range: Range<usize>, text: impl Into<String>) -> Self {
        Self {
            range,
            text: text.into(),
            endings: None,
        }
    }

    /// Returns a replacement with the text and the line breaks of a file.
    pub(super) const fn with(range: Range<usize>, text: String, endings: Vec<LineEnding>) -> Self {
        Self {
            range,
            text,
            endings: Some(endings),
        }
    }

    /// Returns whether the new text comes from a file. No other line then gets another
    /// line break.
    pub(super) const fn is_from_file(&self) -> bool {
        self.endings.is_some()
    }

    /// Returns the new text for the position `start` of `body`. `first` is the line
    /// break for a body that has none.
    pub(super) fn inserted(&self, body: &Body, start: usize, first: LineEnding) -> Body {
        let has_new_lines = self.text.contains('\n');
        let ending = has_new_lines.then(|| body.ending_at(start)).flatten();
        Body::new(
            self.text.clone(),
            self.endings.clone().unwrap_or_default(),
            ending.unwrap_or(first),
        )
    }
}

/// A change that the user can undo in one step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    /// The replacements, in the order of the text. The ranges do not overlap, and
    /// they refer to the text before the edit.
    pub replacements: Vec<Replacement>,
    /// The selection after the edit.
    pub selection: Selection,
}

impl Edit {
    /// Returns the edit with the signs that `encoding` has for the same characters of JIS.
    /// The document then has the same text as its file. The text of a file stays as it is.
    pub(crate) fn adapted(&self, encoding: Encoding) -> Cow<'_, Self> {
        let is_adapted = |new: &Replacement| {
            new.is_from_file() || matches!(encoding.adapt(&new.text), Cow::Borrowed(_))
        };
        if self.replacements.iter().all(is_adapted) {
            return Cow::Borrowed(self);
        }
        let mut edit = self.clone();
        let (mut added, mut removed) = (0, 0);
        for new in &mut edit.replacements {
            let start = new.range.start + added - removed;
            added += new.text.len();
            removed += new.range.len();
            if new.is_from_file() {
                continue;
            }
            // Some of the new signs have more bytes, so the text after them moves.
            let growth = |index: usize| {
                let before = &new.text[..new.text.floor_char_boundary(index.saturating_sub(start))];
                encoding.adapt(before).len() - before.len()
            };
            edit.selection.anchor += growth(self.selection.anchor);
            edit.selection.head += growth(self.selection.head);
            new.text = encoding.adapt(&new.text).into_owned();
        }
        Cow::Owned(edit)
    }
}

/// Returns the position of `index` after the replacements. `passes_insertion`
/// moves a position at an insertion behind the new text.
fn moved(index: usize, replacements: &[Replacement], passes_insertion: bool) -> usize {
    // The new text can be shorter, so the difference has a separate sum for each
    // direction.
    let (mut added, mut removed) = (0, 0);
    for Replacement { range, text, .. } in replacements {
        let is_at_insertion = range.is_empty() && range.start == index;
        if range.start > index || (is_at_insertion && !passes_insertion) {
            break;
        }
        if index < range.end {
            let inside = text.floor_char_boundary((index - range.start).min(text.len()));
            return range.start + added - removed + inside;
        }
        added += text.len();
        removed += range.len();
    }
    index + added - removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_text_of_the_user_gets_the_signs_of_the_encoding() {
        let edit = Edit {
            replacements: vec![
                Replacement::with(0..1, "¢〜".to_owned(), Vec::new()),
                Replacement::new(1..2, "¢〜"),
            ],
            selection: Selection {
                anchor: "¢".len(),
                head: "¢〜¢".len(),
            },
        };
        let adapted = edit.adapted(Encoding::ShiftJis);
        let texts = adapted.replacements.iter().map(|new| new.text.as_str());
        assert_eq!(texts.collect::<Vec<_>>(), ["¢〜", "￠～"]);
        // Only the second `¢` has more bytes.
        assert_eq!(adapted.selection.anchor, "¢".len());
        assert_eq!(adapted.selection.head, "¢〜￠".len());
    }

    #[test]
    fn a_position_follows_its_text() {
        let replacements = [
            Replacement::new(2..4, "abcdef"),
            Replacement::new(6..6, "x"),
            Replacement::new(8..12, "語"),
        ];
        let after = |index| Selection::caret(index).after(&replacements).head;
        assert_eq!(after(1), 1);
        assert_eq!(after(3), 3);
        assert_eq!(after(4), 8);
        assert_eq!(after(5), 9);
        assert_eq!(after(6), 11);
        // The position must not be inside the character.
        assert_eq!(after(10), 13);
        assert_eq!(after(12), 16);
    }
}
