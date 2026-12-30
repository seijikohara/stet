//! A text that knows the line break of each line in the file.

use std::{borrow::Cow, ops::Range};

use memchr::memchr_iter;

/// The line break of a file, or of one line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineEnding {
    /// `\n`.
    #[default]
    Lf,
    /// `\r\n`.
    CrLf,
}

impl LineEnding {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// A text where every line ends with `\n`, and the line breaks of the file.
///
/// The positions in the text do not depend on the line breaks. A `\r` without a `\n`
/// after it stays in the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Body {
    text: String,
    /// The line break for each `\n` of the text.
    endings: Vec<LineEnding>,
}

impl Body {
    /// Returns a text with the line breaks `endings`. The lines after them have the
    /// line break `other`.
    pub(super) fn new(text: String, mut endings: Vec<LineEnding>, other: LineEnding) -> Self {
        endings.resize(line_breaks(&text), other);
        Self { text, endings }
    }

    /// Reads the text of a file.
    pub(super) fn parse(source: String) -> Self {
        let bytes = source.as_bytes();
        let endings = memchr_iter(b'\n', bytes)
            .map(|end| match end.checked_sub(1).map(|index| bytes[index]) {
                Some(b'\r') => LineEnding::CrLf,
                _ => LineEnding::Lf,
            })
            .collect::<Vec<_>>();
        let text = if endings.contains(&LineEnding::CrLf) {
            source.replace("\r\n", "\n")
        } else {
            source
        };
        Self { text, endings }
    }

    /// Returns the text for a file.
    pub(super) fn to_source(&self) -> Cow<'_, str> {
        if !self.endings.contains(&LineEnding::CrLf) {
            return Cow::Borrowed(&self.text);
        }
        let mut source = String::with_capacity(self.text.len() + self.endings.len());
        let mut endings = self.endings.iter();
        for line in self.text.split_inclusive('\n') {
            let content = line.strip_suffix('\n').unwrap_or(line);
            source.push_str(content);
            if content.len() < line.len() {
                source.push_str(endings.next().copied().unwrap_or_default().as_str());
            }
        }
        Cow::Owned(source)
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn endings(&self) -> &[LineEnding] {
        &self.endings
    }

    /// Returns the line break of most lines.
    pub(super) fn main_ending(&self) -> Option<LineEnding> {
        let pairs = self.endings.iter().filter(|end| **end == LineEnding::CrLf);
        let is_most = pairs.count() * 2 > self.endings.len();
        let ending = if is_most {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        };
        (!self.endings.is_empty()).then_some(ending)
    }

    /// Returns the line break of all lines, unless the file mixes them.
    pub(super) fn uniform_ending(&self) -> Option<LineEnding> {
        let first = *self.endings.first()?;
        self.endings
            .iter()
            .all(|ending| *ending == first)
            .then_some(first)
    }

    /// Changes the line break of all lines.
    pub(super) fn set_endings(&mut self, ending: LineEnding) {
        self.endings.fill(ending);
    }

    /// Returns the line break for a new line at `index`. A line that the user splits
    /// keeps its line break in both parts. The last line can have no line break, and
    /// then the line before it decides.
    pub(super) fn ending_at(&self, index: usize) -> Option<LineEnding> {
        let line = line_breaks(&self.text[..index]);
        self.endings.get(line).or(self.endings.last()).copied()
    }

    /// Returns the line break that a line must keep after the removal of `range`.
    ///
    /// The range can start at the end of a line, and end at the end of a later one.
    /// The user then removes the later lines, and the first line does not change.
    /// Without this rule, the first line gets the line break of the last one.
    pub(super) fn kept_ending(&self, range: &Range<usize>) -> Option<LineEnding> {
        let (before, after) = (&self.text[..range.start], &self.text[range.end..]);
        let removes_end = !before.is_empty()
            && !before.ends_with('\n')
            && after.starts_with('\n')
            && self.text[range.clone()].contains('\n');
        if !removes_end {
            return None;
        }
        let kept = self.ending_at(range.start);
        kept.filter(|_| kept != self.ending_at(range.end))
    }

    /// Replaces a range, and returns the part that was there.
    pub(super) fn splice(&mut self, range: Range<usize>, new: &Self) -> Self {
        let count = line_breaks(&self.text[range.clone()]);
        let endings = if count == 0 && new.endings.is_empty() {
            Vec::new()
        } else {
            let first = line_breaks(&self.text[..range.start]);
            self.endings
                .splice(first..first + count, new.endings.iter().copied())
                .collect()
        };
        let text = self.text[range.clone()].to_owned();
        self.text.replace_range(range, &new.text);
        Self { text, endings }
    }
}

fn line_breaks(text: &str) -> usize {
    memchr_iter(b'\n', text.as_bytes()).count()
}

#[cfg(test)]
mod tests {
    use super::{
        LineEnding::{CrLf, Lf},
        *,
    };

    fn body(source: &str) -> Body {
        Body::parse(source.to_owned())
    }

    #[test]
    fn the_text_does_not_depend_on_the_line_breaks() {
        let mixed = body("a\r\n\r\nb\nc");
        assert_eq!(mixed.text(), "a\n\nb\nc");
        assert_eq!(mixed.endings(), [CrLf, CrLf, Lf]);
        assert_eq!(mixed.to_source(), "a\r\n\r\nb\nc");
        assert_eq!(mixed.main_ending(), Some(CrLf));
        assert_eq!(mixed.uniform_ending(), None);
        assert_eq!(body("a\r\nb\n").main_ending(), Some(Lf));
        assert_eq!(body("a").main_ending(), None);
    }

    #[test]
    fn a_replacement_changes_only_the_line_breaks_in_its_range() {
        let mut text = body("a\r\nb\nc\r\nd\n");
        let old = text.splice(2..5, &body("x\ny\nz"));
        assert_eq!(old, body("b\nc"));
        assert_eq!(text, body("a\r\nx\ny\nz\r\nd\n"));
        text.splice(2..7, &old);
        assert_eq!(text, body("a\r\nb\nc\r\nd\n"));
    }

    #[test]
    fn a_line_keeps_its_line_break_when_the_later_lines_go() {
        let text = body("a\r\nb\nc\nd");
        assert_eq!(text.kept_ending(&(1..3)), Some(CrLf));
        // The line break of the first line is the same as the one of the last line.
        assert_eq!(text.kept_ending(&(3..5)), None);
        // The text after the range stays, and so does its line break.
        assert_eq!(text.kept_ending(&(1..2)), None);
        assert_eq!(text.kept_ending(&(0..3)), None);
        assert_eq!(text.kept_ending(&(1..7)), None);
        assert_eq!(text.kept_ending(&(1..1)), None);
    }

    #[test]
    fn a_new_line_break_is_the_same_as_the_one_of_its_line() {
        let text = body("a\r\nb\nc");
        let found = [0, 1, 2, 3, 4, 5].map(|index| text.ending_at(index));
        assert_eq!(found, [CrLf, CrLf, Lf, Lf, Lf, Lf].map(Some));
        assert_eq!(body("a").ending_at(1), None);
    }
}
