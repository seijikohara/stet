//! The places that wait for a decision between two versions.

use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};

use super::{
    body::{Body, LineEnding},
    edit::Replacement,
};

/// Lines that both the user and another application changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    /// The text of the user in the document. The document moves the range with each
    /// change of the text.
    pub range: Range<usize>,
    /// The text before both changes.
    pub base: String,
    /// The text of the other application.
    pub theirs: String,
    /// The line breaks of `theirs`.
    pub(super) endings: Vec<LineEnding>,
    /// Identifies the conflict in the history.
    pub(super) id: usize,
}

impl Conflict {
    /// Returns the replacement that selects the version of the other application, with
    /// its line breaks.
    pub(super) fn replacement(&self, text: &str) -> Replacement {
        let mut theirs = self.theirs.clone();
        // The last line of a file can have no line break. A line that the user added after
        // the conflict must not become a part of it.
        let is_open = !theirs.is_empty() && !theirs.ends_with('\n');
        if is_open && self.range.end < text.len() && starts_line(text, self.range.end) {
            theirs.push('\n');
        }
        Replacement::with(self.range.clone(), theirs, self.endings.clone())
    }

    /// Changes the line break of all lines.
    pub(super) fn set_endings(&mut self, ending: LineEnding) {
        self.endings.fill(ending);
    }
}

/// The place of a conflict at one point of the history.
pub(super) type Place = (usize, Range<usize>);

/// The text of a document with its open conflicts.
///
/// Every change of the text goes through [`Tracked::splice`]. An edit, a merge, an undo,
/// and a redo can change several places, and each place moves the conflicts on its own.
#[derive(Debug)]
pub(super) struct Tracked<'a> {
    pub(super) body: &'a mut Body,
    pub(super) conflicts: &'a mut [Conflict],
}

impl Tracked<'_> {
    /// Replaces a range, moves the conflicts, and returns the part that was there.
    pub(super) fn splice(&mut self, range: Range<usize>, new: &Body) -> Body {
        if !self.conflicts.is_empty() {
            let text = self.body.text();
            let pieces = pieces(text, &range, new.text());
            for conflict in self.conflicts.iter_mut() {
                conflict.range = follow(text, &conflict.range, &pieces);
            }
        }
        self.body.splice(range, new)
    }

    pub(super) fn places(&self) -> Vec<Place> {
        let places = self.conflicts.iter();
        places
            .map(|conflict| (conflict.id, conflict.range.clone()))
            .collect()
    }

    /// Puts the conflicts back to their places at a point of the history. A conflict that
    /// is newer than the point keeps its range.
    ///
    /// An undo needs the places. After the deletion of a part of a conflict and of the
    /// text before it, the text alone does not tell where the conflict started.
    pub(super) fn restore(&mut self, places: &[Place]) {
        for conflict in self.conflicts.iter_mut() {
            let place = places.iter().find(|(id, _)| *id == conflict.id);
            if let Some((_, range)) = place {
                conflict.range = range.clone();
            }
        }
    }
}

/// A part of a splice between lines that the splice does not change.
#[derive(Debug, PartialEq, Eq)]
struct Piece {
    /// The replaced bytes of the text before the splice.
    old: Range<usize>,
    new: String,
}

/// Divides a splice into its smallest changes of lines.
///
/// A new text for the whole document can differ from the old one in only one line. The
/// other lines must stay outside the conflicts.
fn pieces(text: &str, range: &Range<usize>, new: &str) -> Vec<Piece> {
    let (mut range, mut new) = (range.clone(), new.to_owned());
    // The removal of "\nb" from "a\nb\n" is also the removal of the complete line "b\n".
    let has_lines = text[range.clone()].contains('\n') || new.contains('\n');
    if has_lines && text[range.end..].starts_with('\n') {
        range.end += 1;
        new.push('\n');
    }
    let old = &text[range.clone()];
    if !old.contains('\n') || !new.contains('\n') {
        return vec![Piece { old: range, new }];
    }
    let mut input = InternedInput::<&str>::default();
    input.update_before(old.split_inclusive('\n'));
    input.update_after(new.split_inclusive('\n'));
    let (old_lines, new_lines) = (line_offsets(old), line_offsets(&new));
    Diff::compute(Algorithm::Histogram, &input)
        .hunks()
        .map(|hunk| {
            let old = |line: u32| range.start + old_lines[line as usize];
            let new_line = |line: u32| new_lines[line as usize];
            Piece {
                old: old(hunk.before.start)..old(hunk.before.end),
                new: new[new_line(hunk.after.start)..new_line(hunk.after.end)].to_owned(),
            }
        })
        .collect()
}

/// Returns the offsets of the lines. The last offset is the end of the text.
pub(super) fn line_offsets(text: &str) -> Vec<usize> {
    let ends = text.split_inclusive('\n').scan(0, |end, line| {
        *end += line.len();
        Some(*end)
    });
    std::iter::once(0).chain(ends).collect()
}

fn starts_line(text: &str, index: usize) -> bool {
    index == 0 || text[..index].ends_with('\n')
}

/// Returns the range of a conflict after a splice of `text`.
///
/// New text belongs to the conflict only if the replaced text was a part of it. The
/// selection of the other version therefore never removes text from other lines.
fn follow(text: &str, range: &Range<usize>, pieces: &[Piece]) -> Range<usize> {
    let starts_line = starts_line(text, range.start);
    let ends_line = self::starts_line(text, range.end);
    let mut range = range.clone();
    // A piece does not move the text before it, so the last piece comes first.
    for Piece { old, new } in pieces.iter().rev() {
        let moved = |index: usize| index - old.len() + new.len();
        if old.is_empty() && !range.is_empty() && old.start == range.start && starts_line {
            // Only the last new line can continue in the first line of the conflict.
            let lines = new.rfind('\n').map_or(0, |index| index + 1);
            range = range.start + lines..moved(range.end);
        } else if old.is_empty() && old.start == range.end && !ends_line {
            // The line before the insertion continues up to the first line break.
            let rest = new.find('\n').map_or(new.len(), |index| index + 1);
            let start = if range.is_empty() { rest } else { 0 };
            range = range.start + start..range.end + rest;
        } else if range.end <= old.start {
            // The change is after the conflict.
        } else if old.end <= range.start {
            range = moved(range.start)..moved(range.end);
        } else if range.start <= old.start && old.end <= range.end {
            range.end = moved(range.end);
        } else if range.start <= old.start {
            range.end = old.start;
        } else if old.end < range.end {
            range = moved(old.end)..moved(range.end);
        } else {
            // The conflict has no text any more. Its lines were before the new text.
            range = old.start..old.start;
        }
    }
    range
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moves the conflict between the first two bars. The splice replaces the text between
    /// the angle brackets.
    fn after(text: &str, new: &str) -> String {
        let position = |sign: char, from: usize| {
            let signs = ['|', '<', '>'];
            let index = from + text[from..].find(sign).unwrap();
            let before = text[..index].chars().filter(|c| signs.contains(c)).count();
            (index, index - before)
        };
        let (first, start) = position('|', 0);
        let conflict = start..position('|', first + 1).1;
        let splice = position('<', 0).1..position('>', 0).1;
        let mut body = Body::parse(text.replace(['|', '<', '>'], ""));
        let mut conflicts = [Conflict {
            range: conflict,
            base: String::new(),
            theirs: String::new(),
            endings: Vec::new(),
            id: 0,
        }];
        let mut tracked = Tracked {
            body: &mut body,
            conflicts: &mut conflicts,
        };
        tracked.splice(splice, &Body::parse(new.to_owned()));
        let range = conflicts[0].range.clone();
        let text = body.text();
        [
            &text[..range.start],
            "|",
            &text[range.clone()],
            "|",
            &text[range.end..],
        ]
        .concat()
    }

    #[test]
    fn a_conflict_contains_the_changes_inside_it() {
        assert_eq!(after("a\n|on<e>\n|b\n", "ly\nx"), "a\n|only\nx\n|b\n");
        assert_eq!(after("a\n|one<>\n|b\n", "!"), "a\n|one!\n|b\n");
        assert_eq!(after("a\n|<>one\n|b\n", "- "), "a\n|- one\n|b\n");
        assert_eq!(after("a\n|<one\n>|b\n", "two\n"), "a\n|two\n|b\n");
        assert_eq!(after("a\n|<one\n>|b\n", ""), "a\n||b\n");
        // The last line of the document continues.
        assert_eq!(after("a\n|one<>|", "!"), "a\n|one!|");
    }

    #[test]
    fn a_conflict_does_not_contain_the_changes_around_it() {
        assert_eq!(after("<a>\n|one\n|b\n", "x\ny"), "x\ny\n|one\n|b\n");
        assert_eq!(after("a\n|one\n|<b>\n", "x"), "a\n|one\n|x\n");
        assert_eq!(after("a\n|one\n|<>b\n", "x"), "a\n|one\n|xb\n");
        assert_eq!(after("a\n||<>b\n", "x"), "a\n||xb\n");
        assert_eq!(after("a<\n>|one\n|b\n", ""), "a|one\n|b\n");
        assert_eq!(after("a|<>one\n|b\n", "x"), "ax|one\n|b\n");
    }

    #[test]
    fn a_new_line_next_to_a_conflict_stays_outside() {
        assert_eq!(after("a\n|<>one\n|b\n", "x\n"), "a\nx\n|one\n|b\n");
        assert_eq!(after("a\n|<>one\n|b\n", "x\ny"), "a\nx\n|yone\n|b\n");
        assert_eq!(after("a\n|one<>\n|b\n", "\n"), "a\n|one\n|\nb\n");
        assert_eq!(after("a\n|one<>\n|b\n", "\nx"), "a\n|one\n|x\nb\n");
        assert_eq!(after("a\n|one<>|", "\nx"), "a\n|one\n|x");
        assert_eq!(after("a||<>", "\nx"), "a\n||x");
        assert_eq!(after("a||<>", "x"), "ax||");
        assert_eq!(after("a\n|one<\nb>\n|c\n", ""), "a\n|one\n|c\n");
        assert_eq!(after("a\n|one<\n|b>\nc\n", ""), "a\n|one\n|c\n");
        assert_eq!(after("a<\n|one>\n|b\n", ""), "a\n||b\n");
    }

    #[test]
    fn a_change_across_an_end_of_a_conflict_stays_outside() {
        assert_eq!(after("a<b\n|on>e\n|b\n", "x"), "ax|e\n|b\n");
        assert_eq!(after("a\n|o<ne\n|b>c\n", "x"), "a\n|o|xc\n");
        assert_eq!(after("a<b\n|one\n|b>c\n", "x"), "a||xc\n");
        assert_eq!(after("a\n|<one\n|b>c\n", "x"), "a\n||xc\n");
    }

    #[test]
    fn a_new_text_for_all_lines_keeps_the_place_of_a_conflict() {
        assert_eq!(
            after("<a\n|one\n|b\nc\n>", "A\none\nb\nC\n"),
            "A\n|one\n|b\nC\n"
        );
        assert_eq!(after("<a\n|one\n|b\n>", "a\ntwo\nb\n"), "a\n|two\n|b\n");
    }
}
