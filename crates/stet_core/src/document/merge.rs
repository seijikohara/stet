//! The three-way merge of a document and its file.

use std::{collections::HashMap, ops::Range};

use imara_diff::{Algorithm, Diff, InternedInput};

use super::{
    body::{Body, LineEnding},
    conflict::{Conflict, line_offsets},
    edit::Replacement,
};

/// The changes that add the version of another application to a document.
#[derive(Debug, Default)]
pub(super) struct Merge {
    pub(super) replacements: Vec<Replacement>,
    /// The new conflicts. Their ranges are positions after the replacements.
    pub(super) conflicts: Vec<Conflict>,
    /// The indexes of the open conflicts that the other application changed again. The new
    /// conflicts contain their lines.
    pub(super) outdated: Vec<usize>,
}

/// The two sides of a merge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Ours,
    Theirs,
}

/// Lines of the base that one side replaced.
#[derive(Clone, Debug)]
struct Change {
    side: Side,
    base: Range<usize>,
    new_length: usize,
    /// Whether the new lines end without a line break. Another line after them would
    /// become a part of the last one.
    is_open: bool,
    /// The indexes of the open conflicts in the new lines.
    conflicts: Vec<usize>,
}

/// A line of a file.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Line<'a> {
    content: &'a str,
    /// The last line can have no line break.
    ending: Option<LineEnding>,
}

impl<'a> Line<'a> {
    /// Returns the line without the kind of its line break.
    const fn text(self) -> (&'a str, bool) {
        (self.content, self.ending.is_some())
    }
}

/// The lines of a text.
struct Lines<'a> {
    body: &'a Body,
    /// The offsets of the lines. The last offset is the end.
    offsets: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(body: &'a Body) -> Self {
        Self {
            body,
            offsets: line_offsets(body.text()),
        }
    }

    fn len(&self) -> usize {
        self.offsets.len() - 1
    }

    fn bytes(&self, lines: Range<usize>) -> Range<usize> {
        self.offsets[lines.start]..self.offsets[lines.end]
    }

    fn slice(&self, lines: Range<usize>) -> Body {
        let endings = self.body.endings();
        let end = lines.end.min(endings.len());
        let endings = endings[lines.start.min(end)..end].to_vec();
        let text = self.body.text()[self.bytes(lines)].to_owned();
        Body::new(text, endings, LineEnding::default())
    }

    fn line(&self, index: usize) -> Line<'a> {
        let text = &self.body.text()[self.bytes(index..index + 1)];
        let content = text.strip_suffix('\n').unwrap_or(text);
        let ending = self.body.endings().get(index).copied();
        // An edit can move a `\r` in front of a line break. In the file, the two
        // characters are one line break.
        match (content.strip_suffix('\r'), ending) {
            (Some(content), Some(LineEnding::Lf)) => Line {
                content,
                ending: Some(LineEnding::CrLf),
            },
            _ => Line { content, ending },
        }
    }

    fn iter(&self) -> impl Iterator<Item = Line<'a>> {
        (0..self.len()).map(|index| self.line(index))
    }

    /// Returns the lines that contain a range. An empty range at the start of a line
    /// contains no line.
    fn around(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.offsets.partition_point(|line| *line <= range.start) - 1;
        start..self.offsets.partition_point(|line| *line < range.end)
    }

    /// Returns whether the lines end without a line break.
    fn is_open(&self, lines: &Range<usize>) -> bool {
        lines.end == self.len() && !lines.is_empty() && !self.body.text().ends_with('\n')
    }
}

/// Returns the new line break when another application converted the file.
///
/// A file can also get the same line break on all lines when the application deletes
/// the lines with the other one. An undo must then restore the old line breaks, so the
/// function returns `None`.
pub(super) fn conversion(base: &Body, theirs: &Body) -> Option<LineEnding> {
    let new = theirs.uniform_ending()?;
    if !base.endings().contains(&new) {
        return Some(new);
    }
    if base.uniform_ending().is_some() {
        return None;
    }
    let (base, theirs) = (Lines::new(base), Lines::new(theirs));
    // The lines with the new line break that the base does not have. Equal lines are
    // frequent, because every empty line has the same content.
    let mut added = HashMap::<&str, isize>::new();
    for line in theirs.iter().filter(|line| line.ending.is_some()) {
        *added.entry(line.content).or_default() += 1;
    }
    for line in base.iter().filter(|line| line.ending == Some(new)) {
        *added.entry(line.content).or_default() -= 1;
    }
    let is_converted = base.iter().any(|line| {
        line.ending.is_some_and(|old| old != new)
            && added.get(line.content).is_some_and(|count| *count > 0)
    });
    is_converted.then_some(new)
}

/// Returns the changes that add `theirs` to `ours`. The new conflicts keep the text of
/// `ours`.
///
/// A change of a line break does not conflict with a change of the text of the same
/// line. A line that the user changed keeps its line break.
///
/// `open` are the conflicts of `ours` without a decision. If the other application changes
/// the same lines again, a new conflict with the latest version replaces them. Two
/// conflicts therefore never have the same text.
pub(super) fn merge(base: &Body, ours: &Body, theirs: &Body, open: &[Conflict]) -> Merge {
    let (base, ours, theirs) = (Lines::new(base), Lines::new(ours), Lines::new(theirs));
    let mut changes = join(changes(&base, &ours, Side::Ours), &ours, open);
    changes.extend(self::changes(&base, &theirs, Side::Theirs));
    changes.sort_by_key(|change| (change.base.start, change.base.end));

    let mut result = Merge::default();
    // The lines and the bytes that the changes before the group added and
    // removed.
    let (mut our_lines, mut their_lines) = (Shift::default(), Shift::default());
    let mut bytes = Shift::default();
    let mut rest = changes.as_slice();
    while let Some(first) = rest.first() {
        let mut region = first.base.clone();
        let mut is_open = first.is_open;
        let mut length = 1;
        while let Some(next) = rest.get(length)
            && (overlaps(&region, &next.base) || (is_open && next.base.start == region.end))
        {
            region.end = region.end.max(next.base.end);
            is_open |= next.is_open;
            length += 1;
        }
        let (group, following) = rest.split_at(length);
        rest = following;

        let our_start = our_lines.apply(region.start);
        let their_start = their_lines.apply(region.start);
        for change in group {
            let lines = match change.side {
                Side::Ours => &mut our_lines,
                Side::Theirs => &mut their_lines,
            };
            lines.record(change.base.len(), change.new_length);
        }
        let our_region = our_start..our_lines.apply(region.end);
        let our_range = ours.bytes(our_region.clone());
        let our_body = ours.slice(our_region);
        let their_body = theirs.slice(their_start..their_lines.apply(region.end));
        let base_body = base.slice(region);
        let has = |side| group.iter().any(|change| change.side == side);
        if !has(Side::Theirs) {
            continue;
        }
        let outdated = group.iter().flat_map(|change| &change.conflicts);
        let first_outdated = result.outdated.len();
        result.outdated.extend(outdated);
        if our_body.to_source() == their_body.to_source() {
            continue;
        }
        let theirs = their_body.text().to_owned();
        let endings = their_body.endings().to_vec();
        if has(Side::Ours) && our_body.text() != theirs {
            let has_decision = result.outdated.len() == first_outdated;
            // A side that changed only line breaks accepts the text of the other side.
            if has_decision && theirs == base_body.text() {
                continue;
            }
            if !has_decision || our_body.text() != base_body.text() {
                result.conflicts.push(Conflict {
                    range: bytes.apply(our_range.start)..bytes.apply(our_range.end),
                    base: base_body.text().to_owned(),
                    theirs,
                    endings,
                    id: 0,
                });
                continue;
            }
        }
        bytes.record(our_range.len(), theirs.len());
        result
            .replacements
            .push(Replacement::with(our_range, theirs, endings));
    }
    result
}

/// Makes one change of the user from each open conflict and the changes in its lines. The
/// lines of a conflict can also be equal to the base, for example after a save.
fn join(mut changes: Vec<Change>, ours: &Lines<'_>, conflicts: &[Conflict]) -> Vec<Change> {
    /// Lines of `ours` with a change or with a conflict.
    struct Part {
        lines: Range<usize>,
        shift: Shift,
        conflict: Option<usize>,
    }
    if conflicts.is_empty() {
        return changes;
    }
    changes.sort_by_key(|change| (change.base.start, change.base.end));
    let mut position = Shift::default();
    let changed = changes.into_iter().map(|change| {
        let start = position.apply(change.base.start);
        let mut shift = Shift::default();
        shift.record(change.base.len(), change.new_length);
        position.record(change.base.len(), change.new_length);
        Part {
            lines: start..start + change.new_length,
            shift,
            conflict: None,
        }
    });
    let mut parts = changed.collect::<Vec<_>>();
    parts.extend(conflicts.iter().enumerate().map(|(index, conflict)| Part {
        lines: ours.around(&conflict.range),
        shift: Shift::default(),
        conflict: Some(index),
    }));
    parts.sort_by_key(|part| (part.lines.start, part.lines.end));

    let mut joined = Vec::new();
    let mut shift = Shift::default();
    let mut rest = parts.as_slice();
    while let Some(first) = rest.first() {
        let mut lines = first.lines.clone();
        let mut has_conflict = first.conflict.is_some();
        let mut length = 1;
        while let Some(next) = rest.get(length)
            && (has_conflict || next.conflict.is_some())
            && touches(&lines, &next.lines)
        {
            lines.end = lines.end.max(next.lines.end);
            has_conflict = true;
            length += 1;
        }
        let (group, following) = rest.split_at(length);
        rest = following;
        let start = shift.revert(lines.start);
        for part in group {
            shift.record(part.shift.removed, part.shift.added);
        }
        joined.push(Change {
            side: Side::Ours,
            base: start..shift.revert(lines.end),
            new_length: lines.len(),
            is_open: ours.is_open(&lines),
            conflicts: group.iter().filter_map(|part| part.conflict).collect(),
        });
    }
    joined
}

/// Returns whether the second lines start inside the first ones. Lines that one side
/// deleted have no length, so they belong to the lines next to them.
const fn touches(first: &Range<usize>, second: &Range<usize>) -> bool {
    let is_empty = first.start == first.end || second.start == second.end;
    second.start < first.end || (second.start == first.end && is_empty)
}

/// The distance between a position in the base and in a new text.
#[derive(Clone, Copy, Debug, Default)]
struct Shift {
    added: usize,
    removed: usize,
}

impl Shift {
    const fn record(&mut self, removed: usize, added: usize) {
        self.removed += removed;
        self.added += added;
    }

    const fn apply(self, position: usize) -> usize {
        position + self.added - self.removed
    }

    const fn revert(self, position: usize) -> usize {
        position + self.removed - self.added
    }
}

/// Returns whether two changes affect the same lines. Two insertions at the same
/// position have no natural order, so they also overlap.
fn overlaps(first: &Range<usize>, second: &Range<usize>) -> bool {
    first == second || (first.start < second.end && second.start < first.end)
}

/// Returns the changes of the text, and one change for each line where only the line
/// break is different.
fn changes(base: &Lines<'_>, new: &Lines<'_>, side: Side) -> Vec<Change> {
    let mut input = InternedInput::<(&str, bool)>::default();
    input.update_before(base.iter().map(Line::text));
    input.update_after(new.iter().map(Line::text));
    let diff = Diff::compute(Algorithm::Histogram, &input);
    let texts = diff.hunks().map(|hunk| Change {
        side,
        base: hunk.before.start as usize..hunk.before.end as usize,
        new_length: hunk.after.len(),
        is_open: new.is_open(&(hunk.after.start as usize..hunk.after.end as usize)),
        conflicts: Vec::new(),
    });
    let same = (0..)
        .zip(base.iter())
        .filter(|(line, _)| !diff.is_removed(*line));
    let others = (0..)
        .zip(new.iter())
        .filter(|(line, _)| !diff.is_added(*line));
    let line_breaks = same.zip(others).filter(|((_, old), (_, new))| old != new);
    let line_breaks = line_breaks.map(|((line, _), _)| Change {
        side,
        base: line as usize..line as usize + 1,
        new_length: 1,
        is_open: false,
        conflicts: Vec::new(),
    });
    texts.chain(line_breaks).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merged(base: &str, ours: &str, theirs: &str) -> (String, Vec<Conflict>) {
        let [base, ours, theirs] = [base, ours, theirs].map(|text| Body::parse(text.to_owned()));
        let merge = merge(&base, &ours, &theirs, &[]);
        let mut result = ours;
        for replacement in merge.replacements.iter().rev() {
            let range = replacement.range.clone();
            let new = replacement.inserted(&result, range.start, LineEnding::Lf);
            result.splice(range, &new);
        }
        (result.to_source().into_owned(), merge.conflicts)
    }

    #[test]
    fn combines_changes_at_different_places() {
        let (text, conflicts) = merged(
            "one\ntwo\nthree\nfour\n",
            "zero\none\ntwo\nthree!\nfour\n",
            "one\n2\nthree\nfour\nfive",
        );
        assert_eq!(text, "zero\none\n2\nthree!\nfour\nfive");
        assert_eq!(conflicts, []);
    }

    #[test]
    fn combines_changes_of_neighboring_lines() {
        let (text, conflicts) = merged("a\nb\n", "A\nb\n", "a\nB\n");
        assert_eq!((text.as_str(), conflicts.len()), ("A\nB\n", 0));
    }

    #[test]
    fn returns_both_versions_of_a_conflict() {
        let (text, conflicts) = merged("x\na\nb\n", "x\nours\nb\n", "new\nx\ntheirs\nb\n");
        assert_eq!(text, "new\nx\nours\nb\n");
        assert_eq!(
            conflicts,
            [Conflict {
                range: 6..11,
                base: "a\n".to_owned(),
                theirs: "theirs\n".to_owned(),
                endings: vec![LineEnding::Lf],
                id: 0,
            }]
        );
        assert_eq!(&text[6..11], "ours\n");
    }

    #[test]
    fn a_deletion_can_conflict_with_a_change() {
        let (text, conflicts) = merged("a\nb\nc\n", "a\nc\n", "a\nB\nc\n");
        assert_eq!(text, "a\nc\n");
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].range, 2..2);
        assert_eq!(conflicts[0].theirs, "B\n");
    }

    #[test]
    fn two_insertions_at_one_place_conflict() {
        let (_, conflicts) = merged("a\n", "a\nours\n", "a\ntheirs\n");
        assert_eq!(conflicts.len(), 1);
    }

    #[test]
    fn the_same_change_on_both_sides_is_not_a_conflict() {
        let (text, conflicts) = merged("a\nb\n", "a\nB\n", "a\nB\n");
        assert_eq!((text.as_str(), conflicts.len()), ("a\nB\n", 0));
    }

    #[test]
    fn a_long_change_can_overlap_several_short_ones() {
        let (text, conflicts) = merged("a\nb\nc\nd\ne\n", "A\nb\nC\nd\ne\n", "1\n2\n3\nd\nE\n");
        assert_eq!(text, "A\nb\nC\nd\nE\n");
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].theirs, "1\n2\n3\n");
        assert_eq!(&text[conflicts[0].range.clone()], "A\nb\nC\n");
    }

    #[test]
    fn a_line_after_an_open_last_line_conflicts() {
        // Without the conflict, the two lines would become one.
        let (text, conflicts) = merged("a\nb\n", "a\nb\nc\n", "a\nb");
        assert_eq!(text, "a\nb\nc\n");
        assert_eq!(conflicts.len(), 1);
        assert_eq!(&text[conflicts[0].range.clone()], "b\nc\n");
        assert_eq!(conflicts[0].theirs, "b");

        let (text, conflicts) = merged("a\nb\n", "a\nb", "a\nb\nc\n");
        assert_eq!(text, "a\nb");
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].theirs, "b\nc\n");

        // The other side removes the last lines and the line break before them.
        let (text, conflicts) = merged("a\nb\n", "a\nB\n", "a");
        assert_eq!((text.as_str(), conflicts.len()), ("a\nB\n", 1));
        let (text, conflicts) = merged("a\nb\n", "A\nb\n", "a\nb");
        assert_eq!((text.as_str(), conflicts.len()), ("A\nb", 0));
        let (text, conflicts) = merged("a\nb", "top\na\nb", "a\nb\nx\n");
        assert_eq!((text.as_str(), conflicts.len()), ("top\na\nb\nx\n", 0));
    }

    #[test]
    fn a_change_of_a_line_break_is_not_a_conflict() {
        let (text, conflicts) = merged("a\r\nb\nc\n", "A\r\nb\nc\n", "a\nb\r\nc\n");
        // The line of the user keeps its line break.
        assert_eq!((text.as_str(), conflicts.len()), ("A\r\nb\r\nc\n", 0));
        let (text, conflicts) = merged("a\r\nb\n", "a\nb\n", "x\r\nb\n");
        assert_eq!((text.as_str(), conflicts.len()), ("x\r\nb\n", 0));
    }

    #[test]
    fn a_deletion_is_not_a_conversion() {
        let conversion = |base: &str, theirs: &str| {
            super::conversion(
                &Body::parse(base.to_owned()),
                &Body::parse(theirs.to_owned()),
            )
        };
        let mixed = "a\r\n\r\nb\n\nc\r\n";
        assert_eq!(conversion(mixed, "a\r\n\r\nc\r\n"), None);
        assert_eq!(conversion(mixed, "a\r\n\r\nB\r\nc\r\n"), None);
        assert_eq!(
            conversion(mixed, "a\r\n\r\nb\r\n\r\nc\r\n"),
            Some(LineEnding::CrLf)
        );
        assert_eq!(conversion(mixed, "a\n\nb\n\nc\n"), Some(LineEnding::Lf));
        assert_eq!(conversion(mixed, "a\n\r\nb\n\nc\n"), None);
        assert_eq!(conversion("a\r\n", "new\n"), Some(LineEnding::Lf));
        assert_eq!(conversion("a\r\n", "a\r\nb\r\n"), None);
        assert_eq!(conversion("a", "a\r\nb\r\n"), Some(LineEnding::CrLf));
    }
}
