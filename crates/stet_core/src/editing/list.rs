//! Line breaks, indentation, numbers, and checkboxes of lists.

use std::ops::Range;

use super::{Placed, content_start, edit_around, edit_with_caret, placed};
use crate::{
    document::{Document, Edit, Replacement, Selection},
    markdown::{Block, BlockKind, Code, Container, Item, Markdown},
    text,
};

/// The indentation of code when the block has no indented line.
const DEFAULT_CODE_INDENTATION: usize = 4;

/// The indentation that CommonMark requires in a footnote.
const FOOTNOTE_INDENTATION: usize = 4;

/// A list item, and the position of its container in the blocks.
#[derive(Clone, Copy, Debug)]
struct ListItem<'a> {
    /// The block with the mark of the item.
    first: Placed<'a>,
    depth: usize,
    item: &'a Item,
}

impl<'a> ListItem<'a> {
    /// Returns the item at `depth` that starts in a block.
    fn starting_in(first: Placed<'a>, depth: usize) -> Option<Self> {
        match first.block.containers.get(depth)? {
            Container::Item(item) if item.marker.is_some() => Some(Self { first, depth, item }),
            _ => None,
        }
    }

    /// Returns the innermost item around a block.
    fn around(markdown: &'a Markdown, index: usize) -> Option<Self> {
        let containers = &markdown.blocks()[index].containers;
        let depth = containers
            .iter()
            .rposition(|container| matches!(container, Container::Item(_)))?;
        (0..=index)
            .rev()
            .find_map(|index| Self::starting_in(placed(markdown, index), depth))
    }

    /// Returns the mark without the checkbox, relative to the block.
    fn marker(&self) -> Range<usize> {
        let marker = self.item.marker.clone().unwrap_or_default();
        let checkbox = checkbox(self.first.block, self.item);
        marker.start..checkbox.map_or(marker.end, |checkbox| checkbox.start)
    }

    /// Returns the column of the mark after the marks of the quotes.
    fn column(&self) -> usize {
        let marker = self.marker();
        let line = text::line_start(&self.first.block.source, marker.start);
        marker.start - line - quote_marks(&self.first.block.source[line..], self.quotes())
    }

    /// Returns the number of the quotes around the item.
    fn quotes(&self) -> usize {
        quotes(&self.first.block.containers[..self.depth])
    }

    /// Returns the number in the text, which can differ from the visible number.
    fn written_number(&self) -> Option<u64> {
        let marker = &self.first.block.source[self.marker()];
        marker[..digits(marker)].parse().ok()
    }

    /// Returns the index of the block after the item.
    fn end(&self, markdown: &Markdown) -> usize {
        let blocks = markdown.blocks();
        let mut end = self.first.index + 1;
        for (index, block) in blocks.iter().enumerate().skip(end) {
            let is_inside = match block.containers.get(self.depth) {
                Some(Container::Item(item)) => item.marker.is_none(),
                _ => false,
            };
            if is_inside {
                end = index + 1;
            } else if block.kind != BlockKind::Blank {
                break;
            }
        }
        end
    }

    /// Returns the next item of the same list.
    fn next(&self, markdown: &'a Markdown) -> Option<Self> {
        let index = (self.end(markdown)..markdown.blocks().len())
            .find(|index| markdown.blocks()[*index].kind != BlockKind::Blank)?;
        let next = placed(markdown, index);
        // The next block can start a new outer item, or an item of another list.
        let is_sibling = next.block.containers[..self.depth.min(next.block.containers.len())]
            .iter()
            .all(|container| !starts(container));
        Self::starting_in(next, self.depth).filter(|item| is_sibling && !item.item.is_first)
    }

    /// Returns the item before this one in the same list.
    fn previous(&self, markdown: &'a Markdown) -> Option<Self> {
        if self.item.is_first {
            return None;
        }
        (0..self.first.index)
            .rev()
            .find_map(|index| Self::starting_in(placed(markdown, index), self.depth))
    }

    /// Returns the item that contains this one.
    fn parent(&self, markdown: &'a Markdown) -> Option<Self> {
        let outer = &self.first.block.containers[..self.depth];
        let depth = outer
            .iter()
            .rposition(|container| matches!(container, Container::Item(_)))?;
        (0..=self.first.index)
            .rev()
            .find_map(|index| Self::starting_in(placed(markdown, index), depth))
    }

    /// Returns the items after this one while their numbers increase by one.
    fn numbered_followers(&self, markdown: &'a Markdown) -> Vec<Self> {
        let mut followers = Vec::new();
        let mut item = *self;
        while let Some(next) = item.next(markdown) {
            let expected = item.written_number().map(|number| number + 1);
            if expected.is_none() || next.written_number() != expected {
                break;
            }
            followers.push(next);
            item = next;
        }
        followers
    }

    /// Returns the last item of the list directly inside this item.
    fn last_child(&self, markdown: &'a Markdown) -> Option<Self> {
        (self.first.index..self.end(markdown))
            .rev()
            .find_map(|index| {
                let first = placed(markdown, index);
                let inner = first.block.containers.get(self.depth + 1..)?;
                let offset = inner
                    .iter()
                    .position(|container| matches!(container, Container::Item(_)))?;
                Self::starting_in(first, self.depth + 1 + offset)
            })
    }

    /// Returns the replacements that change the number.
    ///
    /// A longer number moves the text of the item to the right. The other lines
    /// follow, because CommonMark would otherwise end the item before them.
    fn renumber(&self, markdown: &Markdown, number: u64) -> Vec<Replacement> {
        let marker = self.marker();
        let old = digits(&self.first.block.source[marker.clone()]);
        let new = number.to_string();
        let growth = new.len().saturating_sub(old);
        let range = self.first.absolute(&(marker.start..marker.start + old));
        let mut replacements = vec![Replacement::new(range, new)];
        if growth > 0 {
            replacements.extend(
                self.following_lines(markdown)
                    .into_iter()
                    .map(|line| Replacement::new(line..line, " ".repeat(growth))),
            );
        }
        replacements
    }

    /// Returns the positions after the marks of the quotes in the lines below the
    /// first one. The positions exclude the empty lines, and the lines that
    /// continue a paragraph without an indentation.
    fn following_lines(&self, markdown: &Markdown) -> Vec<usize> {
        let quotes = self.quotes();
        let first_line = text::line_start(&self.first.block.source, self.marker().start);
        let start = self.first.start;
        (self.first.index..self.end(markdown))
            .map(|index| placed(markdown, index))
            .flat_map(move |placed| {
                let lines = placed.block.lines().into_iter();
                lines.filter_map(move |line| {
                    let is_first = placed.start == start && line.start <= first_line;
                    let source = &placed.block.source[line.clone()];
                    let marks = quote_marks(source, quotes);
                    let rest = &source[marks..];
                    let has_indentation = text::indentation(rest) > 0 && !text::is_blank(rest);
                    (!is_first && has_indentation).then_some(placed.start + line.start + marks)
                })
            })
            .collect()
    }
}

/// Returns whether a container starts in the block.
fn starts(container: &Container) -> bool {
    match container {
        Container::Item(item) => item.marker.is_some(),
        Container::Footnote { marker, .. } => marker.is_some(),
        Container::Quote { .. } => false,
    }
}

fn quotes(containers: &[Container]) -> usize {
    containers
        .iter()
        .filter(|container| matches!(container, Container::Quote { .. }))
        .count()
}

fn digits(marker: &str) -> usize {
    marker.bytes().take_while(u8::is_ascii_digit).count()
}

/// Returns the length of the marks of several quotes at the start of a line.
fn quote_marks(line: &str, quotes: usize) -> usize {
    (0..quotes).fold(0, |position, _| {
        let rest = &line[position..];
        match rest.trim_start_matches([' ', '\t']).strip_prefix('>') {
            Some(after) => {
                let after = after.strip_prefix(' ').unwrap_or(after);
                line.len() - after.len()
            }
            None => position,
        }
    })
}

/// Returns the bytes of `[ ]` in the block where the item starts.
fn checkbox(block: &Block, item: &Item) -> Option<Range<usize>> {
    item.task?;
    let marker = item.marker.clone()?;
    let start = marker.start + block.source[marker].find('[')?;
    Some(start..start + "[ ]".len())
}

/// Returns the marks that continue the first `depth` containers in the line below
/// `line`.
fn continuation(placed: &Placed<'_>, line: &Range<usize>, depth: usize) -> String {
    let block = placed.block;
    let mut result = String::new();
    let mut position = line.start;
    for container in &block.containers[..depth] {
        let Some(marker) = started_marker(container, line) else {
            continue;
        };
        // The marks between two items belong to quotes.
        result.push_str(&block.source[position..marker.start]);
        let width = match container {
            Container::Item(item) => {
                let checkbox = checkbox(block, item);
                checkbox.map_or(marker.end, |checkbox| checkbox.start) - marker.start
            }
            _ => FOOTNOTE_INDENTATION,
        };
        result.push_str(&" ".repeat(width));
        position = marker.end;
    }
    let next = block
        .containers
        .get(depth)
        .and_then(|container| started_marker(container, line));
    let end = next.map_or_else(|| content_start(block, line.start), |marker| marker.start);
    result.push_str(&block.source[position..end.max(position)]);
    result
}

/// Returns the mark of a list item or of a footnote that starts in a line.
fn started_marker(container: &Container, line: &Range<usize>) -> Option<Range<usize>> {
    match container {
        Container::Item(Item { marker, .. }) | Container::Footnote { marker, .. } => marker
            .clone()
            .filter(|marker| line.start <= marker.start && marker.end <= line.end),
        Container::Quote { .. } => None,
    }
}

/// Inserts a line break for the Return key.
///
/// The new line continues the list item, the quote, or the indentation of the
/// code. The Return key in an empty item ends the item. The function numbers the
/// new item, and the items after it when their numbers were consecutive.
pub fn insert_line_break(document: &Document, markdown: &Markdown) -> Edit {
    let selection = document.selection().range();
    let index = markdown.block_at(selection.start);
    let placed = placed(markdown, index);
    let block = placed.block;
    let caret = selection.start - placed.start;
    let line = text::line_start(&block.source, caret)..text::line_end(&block.source, caret);
    let content = content_start(block, line.start);
    let plain = |text: String| {
        let caret = text.len();
        edit_with_caret(selection.clone(), text, caret)
    };
    if caret < content {
        return plain("\n".to_owned());
    }
    let is_empty = selection.is_empty() && text::is_blank(&block.source[content..line.end]);
    match (&block.kind, block.containers.last()) {
        (BlockKind::Code(code), _) => plain(code_line_break(&placed, code, &line, caret)),
        (_, None) => plain("\n".to_owned()),
        (BlockKind::Paragraph | BlockKind::Heading(_), Some(Container::Item(item)))
            if item.marker.is_some() =>
        {
            let Some(item) = ListItem::starting_in(placed, block.containers.len() - 1) else {
                return plain("\n".to_owned());
            };
            if is_empty {
                outdent(document, markdown)
                    .unwrap_or_else(|| end_container(&placed, &line, content))
            } else {
                new_item(document, markdown, &item)
            }
        }
        (BlockKind::Blank, Some(Container::Quote { .. })) => end_container(&placed, &line, content),
        _ => plain(format!(
            "\n{}",
            continuation(&placed, &line, block.containers.len())
        )),
    }
}

/// Removes the mark of the innermost container from an empty line.
fn end_container(placed: &Placed<'_>, line: &Range<usize>, content: usize) -> Edit {
    let source = &placed.block.source;
    let start = match placed.block.containers.split_last() {
        // An outer mark in the same line stays.
        Some((Container::Item(item), outer)) if outer.iter().any(starts) => item
            .marker
            .as_ref()
            .map_or(line.start, |marker| marker.start),
        Some((Container::Quote { .. }, _)) => source[..content].rfind('>').unwrap_or(line.start),
        _ => line.start + quote_marks(&source[line.clone()], quotes(&placed.block.containers)),
    };
    edit_with_caret(placed.absolute(&(start..content)), String::new(), 0)
}

fn code_line_break(placed: &Placed<'_>, code: &Code, line: &Range<usize>, caret: usize) -> String {
    let code_line = code
        .lines
        .iter()
        .find(|code_line| line.start <= code_line.start && code_line.end <= line.end)
        .filter(|code_line| code_line.start <= caret);
    let marks = continuation(placed, line, placed.block.containers.len());
    let Some(code_line) = code_line else {
        // The marks of a line with a fence include the fence.
        let end = marks.find(['`', '~']).unwrap_or(marks.len());
        return format!("\n{}", &marks[..end]);
    };
    let before_caret = &placed.block.source[code_line.start..caret];
    let indentation = &before_caret[..text::indentation(before_caret)];
    format!("\n{marks}{indentation}")
}

/// Splits the item at the insertion point.
fn new_item(document: &Document, markdown: &Markdown, item: &ListItem<'_>) -> Edit {
    let selection = document.selection().range();
    let block = item.first.block;
    let marker = item.marker();
    let line =
        text::line_start(&block.source, marker.start)..text::line_end(&block.source, marker.start);
    let mut new_line = format!("\n{}", continuation(&item.first, &line, item.depth));
    let sign = &block.source[marker.clone()];
    let mut replacements = Vec::new();
    if let Some(number) = item.written_number() {
        // Some authors give every item the same number.
        let repeats = |other: Option<ListItem<'_>>| {
            other.is_some_and(|other| other.written_number() == Some(number))
        };
        let is_constant = repeats(item.previous(markdown)) || repeats(item.next(markdown));
        let new_number = if is_constant { number } else { number + 1 };
        new_line.push_str(&new_number.to_string());
        for follower in item.numbered_followers(markdown) {
            let number = follower.written_number().unwrap_or_default() + 1;
            replacements.extend(follower.renumber(markdown, number));
        }
    }
    let sign = &sign[digits(sign)..];
    new_line.push_str(sign);
    if !sign.ends_with([' ', '\t']) {
        new_line.push(' ');
    }
    if item.item.task.is_some() {
        new_line.push_str("[ ] ");
    }
    // The white space at the insertion point does not belong to the new item.
    let rest = &document.text()[selection.end..];
    let end = selection.end + text::indentation(rest);
    let caret = selection.start + new_line.len();
    replacements.insert(0, Replacement::new(selection.start..end, new_line));
    Edit {
        replacements,
        selection: Selection::caret(caret),
    }
}

/// Returns the items that the selection touches. The items have the same list.
fn selected_items<'a>(document: &Document, markdown: &'a Markdown) -> Option<Vec<ListItem<'a>>> {
    let selection = document.selection().range();
    let first = ListItem::around(markdown, markdown.block_at(selection.start))?;
    let last_block = markdown.block_at(selection.end);
    let mut items = vec![first];
    while let Some(next) = items[items.len() - 1].next(markdown) {
        if next.first.index > last_block {
            break;
        }
        items.push(next);
    }
    Some(items)
}

/// Moves the selected list items into the item before them, or indents the
/// selected code.
///
/// The Tab key calls the function. The function returns `None` when no item is
/// before the first selected one.
pub fn indent(document: &Document, markdown: &Markdown) -> Option<Edit> {
    if let Some(edit) = indent_code(document, markdown, true) {
        return edit;
    }
    let items = selected_items(document, markdown)?;
    let (first, last) = (items.first()?, items.last()?);
    let parent = first.previous(markdown)?;
    let width = (parent.column() + parent.marker().len()).checked_sub(first.column())?;
    let indentation = " ".repeat(width);
    let mut replacements = Vec::new();
    let next_number = parent
        .last_child(markdown)
        .and_then(|child| child.written_number())
        .map_or(1, |number| number + 1);
    for (item, number) in items.iter().zip(next_number..) {
        let start = item.first.start + item.marker().start;
        replacements.push(Replacement::new(start..start, indentation.clone()));
        if item.written_number().is_some() {
            let marker = item.marker();
            let end = marker.start + digits(&item.first.block.source[marker.clone()]);
            replacements.push(Replacement::new(
                item.first.absolute(&(marker.start..end)),
                number.to_string(),
            ));
        }
        replacements.extend(
            item.following_lines(markdown)
                .into_iter()
                .map(|line| Replacement::new(line..line, indentation.clone())),
        );
    }
    if let Some(start) = first.written_number() {
        for (follower, number) in last.numbered_followers(markdown).iter().zip(start..) {
            replacements.extend(follower.renumber(markdown, number));
        }
    }
    list_edit(document, replacements)
}

/// Moves the selected list items out of their outer item, or removes one level of
/// indentation from the selected code.
///
/// The Tab key with the Shift key calls the function. The function returns `None`
/// for an item without an outer item.
pub fn outdent(document: &Document, markdown: &Markdown) -> Option<Edit> {
    if let Some(edit) = indent_code(document, markdown, false) {
        return edit;
    }
    let items = selected_items(document, markdown)?;
    let (first, last) = (items.first()?, items.last()?);
    let parent = first.parent(markdown)?;
    if parent.first.index == first.first.index {
        // The two marks are in the same line.
        return None;
    }
    let width = first.column().checked_sub(parent.column())?;
    let mut replacements = Vec::new();
    let mut number = parent.written_number().map_or(1, |number| number + 1);
    for item in &items {
        let marker = item.marker();
        let start = item.first.start + marker.start;
        replacements.push(Replacement::new(start - width.min(marker.start)..start, ""));
        if item.written_number().is_some() {
            let end = marker.start + digits(&item.first.block.source[marker.clone()]);
            replacements.push(Replacement::new(
                item.first.absolute(&(marker.start..end)),
                number.to_string(),
            ));
            number += 1;
        }
        for line in item.following_lines(markdown) {
            let spaces = text::indentation(&document.text()[line..]).min(width);
            replacements.push(Replacement::new(line..line + spaces, ""));
        }
    }
    // The items after the selection become the first children of the last one.
    for (follower, number) in last.numbered_followers(markdown).iter().zip(1..) {
        replacements.extend(follower.renumber(markdown, number));
    }
    let is_same_list = parent.written_number().is_some() == first.written_number().is_some();
    if is_same_list {
        for (follower, number) in parent.numbered_followers(markdown).iter().zip(number..) {
            replacements.extend(follower.renumber(markdown, number));
        }
    }
    list_edit(document, replacements)
}

/// Returns an edit without the replacements that change nothing.
fn list_edit(document: &Document, mut replacements: Vec<Replacement>) -> Option<Edit> {
    replacements
        .retain(|replacement| document.text()[replacement.range.clone()] != replacement.text);
    let mut edit = edit_around(document, replacements)?;
    if document.selection().is_empty() {
        // The insertion point follows the mark.
        edit.selection = document.selection().after(&edit.replacements);
    }
    Some(edit)
}

/// Changes the indentation of the selected code. Returns `None` outside a code
/// block, and `Some(None)` when the code has no indentation to remove.
fn indent_code(document: &Document, markdown: &Markdown, adds: bool) -> Option<Option<Edit>> {
    let selection = document.selection().range();
    let placed = placed(markdown, markdown.block_at(selection.start));
    let BlockKind::Code(code) = &placed.block.kind else {
        return None;
    };
    let unit = code_indentation(placed.block, code);
    if adds && selection.is_empty() {
        let caret = unit.len();
        return Some(Some(edit_with_caret(selection, unit, caret)));
    }
    let lines = code.lines.iter().map(|line| placed.absolute(line));
    let selected = lines.filter(|line| {
        let ends_before = !selection.is_empty() && selection.end == line.start;
        line.start <= selection.end && selection.start <= line.end && !ends_before
    });
    let replacements = selected
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            if adds {
                return Some(Replacement::new(line.start..line.start, unit.clone()));
            }
            let source = &document.text()[line.clone()];
            let length = if source.starts_with('\t') {
                1
            } else {
                text::indentation(source).min(unit.len())
            };
            (length > 0).then(|| Replacement::new(line.start..line.start + length, ""))
        })
        .collect();
    Some(edit_around(document, replacements))
}

/// Returns one level of the indentation that the code already uses.
fn code_indentation(block: &Block, code: &Code) -> String {
    let lines = code.lines.iter().map(|line| &block.source[line.clone()]);
    if lines.clone().any(|line| line.starts_with('\t')) {
        return "\t".to_owned();
    }
    let width = lines
        .filter(|line| !text::is_blank(line))
        .map(text::indentation)
        .filter(|width| *width > 0)
        .min()
        .unwrap_or(DEFAULT_CODE_INDENTATION);
    " ".repeat(width)
}

/// Changes the state of the checkbox of the list item at a position. An item
/// without a checkbox gets an empty one.
///
/// Pass the start of the block when the user clicks a checkbox.
pub fn toggle_task(document: &Document, markdown: &Markdown, position: usize) -> Option<Edit> {
    let item = ListItem::around(markdown, markdown.block_at(position))?;
    let replacement = match (item.item.task, checkbox(item.first.block, item.item)) {
        (Some(is_done), Some(checkbox)) => {
            let state = checkbox.start + 1..checkbox.end - 1;
            let sign = if is_done { " " } else { "x" };
            Replacement::new(item.first.absolute(&state), sign)
        }
        _ => {
            let marker = item.marker();
            let end = item.first.start + marker.end;
            let has_space = item.first.block.source[marker].ends_with([' ', '\t']);
            Replacement::new(end..end, if has_space { "[ ] " } else { " [ ] " })
        }
    };
    let replacements = vec![replacement];
    Some(Edit {
        selection: document.selection().after(&replacements),
        replacements,
    })
}

#[cfg(test)]
mod tests {
    use super::{super::testing::apply, *};

    fn returned(text: &str) -> String {
        apply(text, |document, markdown| {
            Some(insert_line_break(document, markdown))
        })
        .unwrap()
    }

    fn indented(text: &str) -> String {
        apply(text, indent).unwrap_or_else(|| "none".to_owned())
    }

    fn outdented(text: &str) -> String {
        apply(text, outdent).unwrap_or_else(|| "none".to_owned())
    }

    #[test]
    fn the_return_key_continues_a_list() {
        for (before, after) in [
            ("- a|", "- a\n- |"),
            ("  * a|\n", "  * a\n  * |\n"),
            ("- a| b", "- a\n- |b"),
            ("- [x] a|", "- [x] a\n- [ ] |"),
            ("- a\n  - b|\n- c", "- a\n  - b\n  - |\n- c"),
            ("- a\n  b|", "- a\n  b\n- |"),
            ("- - a|", "- - a\n  - |"),
            ("> - a|", "> - a\n> - |"),
            ("- a |b c| d", "- a \n- |d"),
            ("- # a|", "- # a\n- |"),
            // A second paragraph does not start a new item.
            ("- a\n\n  b|", "- a\n\n  b\n  |"),
        ] {
            assert_eq!(returned(before), after, "{before}");
        }
    }

    #[test]
    fn the_return_key_numbers_the_items() {
        for (before, after) in [
            (
                "1. a|\n2. b\n3. c\n\n1. d",
                "1. a\n2. |\n3. b\n4. c\n\n1. d",
            ),
            ("3) a|", "3) a\n4) |"),
            ("1. a\n1. b|\n1. c", "1. a\n1. b\n1. |\n1. c"),
            // Only consecutive numbers change.
            ("1. a|\n2. b\n7. c", "1. a\n2. |\n3. b\n7. c"),
            ("1. a|\n   1. x\n2. b", "1. a\n2. |\n   1. x\n3. b"),
        ] {
            assert_eq!(returned(before), after, "{before}");
        }
    }

    #[test]
    fn a_longer_number_moves_the_lines_of_its_item() {
        assert_eq!(
            returned("8. a|\n9. b\n   - c\n\n     d\nlazy"),
            "8. a\n9. |\n10. b\n    - c\n\n      d\nlazy"
        );
    }

    #[test]
    fn the_return_key_ends_an_empty_item() {
        for (before, after) in [
            ("- a\n- |", "- a\n|"),
            ("- a\n  - |", "- a\n- |"),
            ("1. a\n2. |\n", "1. a\n|\n"),
            ("> - |", "> |"),
            ("- [ ] |", "|"),
            ("- - |", "- |"),
        ] {
            assert_eq!(returned(before), after, "{before}");
        }
    }

    #[test]
    fn the_return_key_continues_quotes_and_code() {
        for (before, after) in [
            ("> a|", "> a\n> |"),
            ("> a\n> |", "> a\n|"),
            ("> > a\n> > |", "> > a\n> |"),
            ("a|", "a\n|"),
            ("  a|", "  a\n|"),
            ("|", "\n|"),
            ("```\n  a|\n```", "```\n  a\n  |\n```"),
            ("- ```\n    a|\n  ```", "- ```\n    a\n    |\n  ```"),
            ("- ```|\n  ```", "- ```\n  |\n  ```"),
            ("> ```|", "> ```\n> |"),
            ("    a|", "    a\n    |"),
            ("[^1]: a|", "[^1]: a\n    |"),
            ("|- a", "\n|- a"),
            ("# a|", "# a\n|"),
        ] {
            assert_eq!(returned(before), after, "{before}");
        }
    }

    #[test]
    fn the_tab_key_moves_an_item_into_the_item_before_it() {
        for (before, after) in [
            ("- a\n- b|", "- a\n  - b|"),
            ("- a\n- |", "- a\n  - |"),
            ("1. a\n2. b|\n3. c", "1. a\n   1. b|\n2. c"),
            ("1. a\n   1. x\n2. b|", "1. a\n   1. x\n   2. b|"),
            (
                "- a\n- b|\n  c\n\n  - d\n- e",
                "- a\n  - b|\n    c\n\n    - d\n- e",
            ),
            ("- a\n- |b\n- c|\n- d", "- a\n  - |b\n  - c|\n- d"),
            ("> - a\n> - b|\n>   c", "> - a\n>   - b|\n>     c"),
            ("- a\n- [ ] b|", "- a\n  - [ ] b|"),
        ] {
            assert_eq!(indented(before), after, "{before}");
        }
        for text in ["- a|\n- b", "a|", "# a|", "- a\n\nb|"] {
            assert_eq!(indented(text), "none", "{text}");
        }
    }

    #[test]
    fn the_tab_key_with_shift_moves_an_item_out() {
        for (before, after) in [
            ("- a\n  - b|", "- a\n- b|"),
            (
                "1. a\n   1. b|\n   2. c\n2. d",
                "1. a\n2. b|\n   1. c\n3. d",
            ),
            ("- a\n  - b|\n    c\n    - d", "- a\n- b|\n  c\n  - d"),
            ("> - a\n>   - b|", "> - a\n> - b|"),
            ("- a\n  - |b\n  - c|", "- a\n- |b\n- c|"),
        ] {
            assert_eq!(outdented(before), after, "{before}");
        }
        for text in ["- a|", "- - a|", "a|"] {
            assert_eq!(outdented(text), "none", "{text}");
        }
    }

    #[test]
    fn changes_the_indentation_of_code() {
        assert_eq!(indented("```\na|\n```"), "```\na    |\n```");
        assert_eq!(
            indented("```\n|a\n  b\n\nc|\n```"),
            "```\n  |a\n    b\n\n  c|\n```"
        );
        assert_eq!(indented("```\n\ta|b\n```"), "```\n\ta\t|b\n```");
        assert_eq!(outdented("```\n    a|\n  b\n```"), "```\n  a|\n  b\n```");
        assert_eq!(outdented("```\na|\n```"), "none");
    }

    #[test]
    fn changes_a_checkbox() {
        let toggled = |text: &str| {
            apply(text, |document, markdown| {
                toggle_task(document, markdown, document.selection().head)
            })
            .unwrap_or_else(|| "none".to_owned())
        };
        assert_eq!(toggled("- [ ] a|"), "- [x] a|");
        assert_eq!(toggled("- [X] a|"), "- [ ] a|");
        assert_eq!(toggled("- [x] a\n\n  b|"), "- [ ] a\n\n  b|");
        assert_eq!(toggled("1. a|"), "1. [ ] a|");
        assert_eq!(toggled("-|"), "- [ ] |");
        assert_eq!(toggled("a|"), "none");
    }
}
