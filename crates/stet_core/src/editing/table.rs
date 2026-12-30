//! Rows, columns, and the alignment of tables.

use std::ops::Range;

use unicode_width::UnicodeWidthStr as _;

use super::{Placed, content_start, edit_with_caret, mark_line_start, placed};
use crate::{
    document::{Document, Edit, Replacement, Selection},
    markdown::{Alignment, BlockKind, Markdown, Table},
    text,
};

/// The width of the text in a new column.
const NEW_CELL: &str = "     ";

/// The second line of a new column. It has the width of [`NEW_CELL`].
const NEW_DELIMITER: &str = " --- ";

/// The smallest width of a column. The second line needs the space for `:-:`.
const MINIMUM_WIDTH: usize = 3;

/// The index of the line below the header.
const DELIMITER_LINE: usize = 1;

/// The place of a new row or column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Above the row, or on the left of the column.
    Before,
    /// Below the row, or on the right of the column.
    After,
}

/// A line of a table.
#[derive(Clone, Debug)]
struct Line {
    /// The bytes after the marks of the containers.
    range: Range<usize>,
    /// The bytes between the bars, with the white space.
    cells: Vec<Range<usize>>,
}

/// The table at the insertion point.
#[derive(Debug)]
struct TablePlace<'a> {
    placed: Placed<'a>,
    table: &'a Table,
    lines: Vec<Line>,
    /// The line and the column of the insertion point.
    line: usize,
    column: usize,
}

impl<'a> TablePlace<'a> {
    fn new(document: &Document, markdown: &'a Markdown) -> Option<Self> {
        let head = document.selection().head;
        let placed = placed(markdown, markdown.block_at(head));
        let BlockKind::Table(table) = &placed.block.kind else {
            return None;
        };
        let source = &placed.block.source;
        let caret = head - placed.start;
        let ranges = placed.block.lines();
        let line = ranges.iter().rposition(|line| line.start <= caret)?;
        let lines = ranges
            .into_iter()
            .enumerate()
            .map(|(index, line)| {
                let start = if index == DELIMITER_LINE {
                    mark_line_start(placed.block, &line)
                } else {
                    content_start(placed.block, line.start)
                };
                let range = start..text::trimmed(source, start..line.end).end;
                Line {
                    cells: cells(source, &range),
                    range,
                }
            })
            .collect::<Vec<_>>();
        let column = lines[line]
            .cells
            .iter()
            .rposition(|cell| cell.start <= caret)
            .unwrap_or(0)
            .min(table.alignments.len().saturating_sub(1));
        Some(Self {
            placed,
            table,
            lines,
            line,
            column,
        })
    }

    fn source(&self) -> &'a str {
        &self.placed.block.source
    }
}

/// Returns the parts of a line between the bars.
fn cells(source: &str, line: &Range<usize>) -> Vec<Range<usize>> {
    let row = &source[line.clone()];
    let mut start = usize::from(row.starts_with('|'));
    let mut cells = Vec::new();
    let mut is_escaped = false;
    for (index, byte) in row.bytes().enumerate().skip(start) {
        if byte == b'|' && !is_escaped {
            cells.push(line.start + start..line.start + index);
            start = index + 1;
        }
        is_escaped = byte == b'\\' && !is_escaped;
    }
    if start < row.len() {
        cells.push(line.start + start..line.end);
    }
    cells
}

/// Adds an empty row next to the row at the insertion point, and moves the
/// insertion point to its first cell. The header has no row above it.
pub fn insert_row(document: &Document, markdown: &Markdown, side: Side) -> Option<Edit> {
    let place = TablePlace::new(document, markdown)?;
    let is_header = place.line <= DELIMITER_LINE;
    if is_header && side == Side::Before {
        return None;
    }
    let source = place.source();
    let delimiter = &place.lines[DELIMITER_LINE];
    let bars = source[delimiter.range.clone()]
        .chars()
        .map(|sign| if sign == '|' { '|' } else { ' ' })
        .collect::<String>();
    // A line that starts with white space could become a code block.
    let row = format!("|{}|", bars.trim_matches('|'));
    let line = &place.lines[place.line.max(DELIMITER_LINE)];
    let line_start = text::line_start(source, line.range.start);
    // The first line can have the mark of a list item, so the second one supplies
    // the marks.
    let marks_line = &place.lines[DELIMITER_LINE].range;
    let marks = &source[text::line_start(source, marks_line.start)..marks_line.start];
    let caret = marks.len() + "| ".len();
    let (position, text, caret) = match side {
        Side::Before => (line_start, format!("{marks}{row}\n"), caret),
        Side::After => (
            text::line_end(source, line.range.start),
            format!("\n{marks}{row}"),
            caret + 1,
        ),
    };
    let position = place.placed.start + position;
    Some(edit_with_caret(position..position, text, caret))
}

/// Adds an empty column next to the column at the insertion point, and moves the
/// insertion point to the new cell.
pub fn insert_column(document: &Document, markdown: &Markdown, side: Side) -> Option<Edit> {
    let place = TablePlace::new(document, markdown)?;
    let source = place.source();
    let mut replacements = Vec::new();
    let mut caret = None;
    for (index, line) in place.lines.iter().enumerate() {
        // A row can have fewer cells than the header.
        let Some(cell) = line.cells.get(place.column) else {
            continue;
        };
        let content = if index == DELIMITER_LINE {
            NEW_DELIMITER
        } else {
            NEW_CELL
        };
        let (position, text) = match side {
            Side::Before if cell.start == line.range.start => (cell.start, format!("|{content}|")),
            Side::Before => (cell.start, format!("{content}|")),
            Side::After if source[cell.end..line.range.end].is_empty() => {
                (cell.end, format!("|{content}|"))
            }
            Side::After => (cell.end, format!("|{content}")),
        };
        if index == place.line {
            let added = replacements
                .iter()
                .map(|replacement: &Replacement| replacement.text.len())
                .sum::<usize>();
            let offset = text.len() - text.trim_start_matches('|').len() + 1;
            caret = Some(place.placed.start + position + added + offset);
        }
        let position = place.placed.start + position;
        replacements.push(Replacement::new(position..position, text));
    }
    let selection = caret.map_or_else(
        || document.selection().after(&replacements),
        Selection::caret,
    );
    Some(Edit {
        replacements,
        selection,
    })
}

/// Adds white space so that the bars of the table form straight lines.
///
/// Call the function only when the user asks for it. A Japanese character has the
/// width of two Latin letters.
pub fn align_table(document: &Document, markdown: &Markdown) -> Option<Edit> {
    let place = TablePlace::new(document, markdown)?;
    let source = place.source();
    let columns = place.table.alignments.len();
    let trimmed = |cell: &Range<usize>| text::trimmed(source, cell.clone());
    let text_of = |line: &Line, column: usize| {
        line.cells
            .get(column)
            .map_or("", |cell| &source[trimmed(cell)])
    };
    let widths = (0..columns)
        .map(|column| {
            let lines = place.lines.iter().enumerate();
            lines
                .filter(|(index, _)| *index != DELIMITER_LINE)
                .map(|(_, line)| text_of(line, column).width())
                .fold(MINIMUM_WIDTH, usize::max)
        })
        .collect::<Vec<_>>();

    let head = document.selection().head - place.placed.start;
    let mut caret = None;
    let mut replacements = Vec::new();
    // The new text can be shorter, so the sums are separate.
    let (mut added, mut removed) = (0, 0);
    for (index, line) in place.lines.iter().enumerate() {
        let mut new_line = "|".to_owned();
        for (column, (alignment, width)) in place.table.alignments.iter().zip(&widths).enumerate() {
            let text = text_of(line, column);
            new_line.push(' ');
            if index == DELIMITER_LINE {
                new_line.push_str(&delimiter(*alignment, *width));
            } else {
                let space = width - text.width();
                let before = match alignment {
                    Alignment::Right => space,
                    Alignment::Center => space / 2,
                    Alignment::None | Alignment::Left => 0,
                };
                new_line.push_str(&" ".repeat(before));
                if index == place.line && column == place.column {
                    let start = line
                        .cells
                        .get(column)
                        .map_or(head, |cell| trimmed(cell).start);
                    let offset = head.saturating_sub(start).min(text.len());
                    caret = Some(line.range.start + added - removed + new_line.len() + offset);
                }
                new_line.push_str(text);
                new_line.push_str(&" ".repeat(space - before));
            }
            new_line.push_str(" |");
        }
        // The reader does not see the cells after the last column, but the text
        // must not disappear.
        for cell in line.cells.iter().skip(columns) {
            new_line.push_str(&format!(" {} |", &source[trimmed(cell)]));
        }
        if source[line.range.clone()] != new_line {
            added += new_line.len();
            removed += line.range.len();
            let range = place.placed.absolute(&line.range);
            replacements.push(Replacement::new(range, new_line));
        }
    }
    let selection = caret.map_or_else(
        || document.selection().after(&replacements),
        |caret| Selection::caret(place.placed.start + caret),
    );
    (!replacements.is_empty()).then_some(Edit {
        replacements,
        selection,
    })
}

/// Returns the text of the second line for a column.
fn delimiter(alignment: Alignment, width: usize) -> String {
    let (start, end) = match alignment {
        Alignment::None => ("", ""),
        Alignment::Left => (":", ""),
        Alignment::Center => (":", ":"),
        Alignment::Right => ("", ":"),
    };
    let dashes = "-".repeat(width - start.len() - end.len());
    format!("{start}{dashes}{end}")
}

#[cfg(test)]
mod tests {
    use super::{super::testing::apply, *};

    const TABLE: &str = "| a | b |\n|---|:-:|\n| c¦ | d |\n";

    fn row(text: &str, side: Side) -> String {
        apply(text, |document, markdown| {
            insert_row(document, markdown, side)
        })
        .unwrap_or_else(|| "none".to_owned())
    }

    fn column(text: &str, side: Side) -> String {
        let result = apply(text, |document, markdown| {
            insert_column(document, markdown, side)
        });
        let result = result.unwrap_or_else(|| "none".to_owned());
        if result != "none" {
            let markdown = Markdown::parse(&result.replace('¦', ""));
            let BlockKind::Table(table) = &markdown.blocks()[0].kind else {
                panic!("the result is not a table: {result}");
            };
            assert_eq!(table.alignments.len(), 3, "{result}");
        }
        result
    }

    fn aligned(text: &str) -> String {
        apply(text, align_table).unwrap_or_else(|| "none".to_owned())
    }

    #[test]
    fn inserts_a_row() {
        assert_eq!(
            row(TABLE, Side::After),
            "| a | b |\n|---|:-:|\n| c | d |\n| ¦  |   |\n"
        );
        assert_eq!(
            row(TABLE, Side::Before),
            "| a | b |\n|---|:-:|\n| ¦  |   |\n| c | d |\n"
        );
        // The new row of the header is below the second line.
        let header = "| a¦ | b |\n|---|---|";
        assert_eq!(row(header, Side::After), "| a | b |\n|---|---|\n| ¦  |   |");
        assert_eq!(row(header, Side::Before), "none");
        assert_eq!(
            row("- a | b¦\n  ---|---\n", Side::After),
            "- a | b\n  ---|---\n  | ¦  |   |\n"
        );
        assert_eq!(row("a¦", Side::After), "none");
    }

    #[test]
    fn inserts_a_column() {
        assert_eq!(
            column(TABLE, Side::After),
            "| a |     | b |\n|---| --- |:-:|\n| c | ¦    | d |\n"
        );
        assert_eq!(
            column(TABLE, Side::Before),
            "|     | a | b |\n| --- |---|:-:|\n| ¦    | c | d |\n"
        );
        assert_eq!(
            column("a | b¦\n---|---\nc", Side::After),
            "a | b| ¦    |\n---|---| --- |\nc"
        );
        assert_eq!(
            column("¦a | b\n---|---\nc | d", Side::Before),
            "| ¦    |a | b\n| --- |---|---\n|     |c | d"
        );
        assert_eq!(
            column("> | a | b¦ |\n> |---|---|\n", Side::After),
            "> | a | b | ¦    |\n> |---|---| --- |\n"
        );
    }

    #[test]
    fn aligns_the_columns() {
        assert_eq!(
            aligned("|a|b|c|\n|-|:-:|-:|\n|long¦ text|日本語|1|\n|x\\|y|\n"),
            "| a         |   b    |   c |\n\
             | --------- | :----: | --: |\n\
             | long¦ text | 日本語 |   1 |\n\
             | x\\|y      |        |     |\n"
        );
        assert_eq!(aligned("| a¦ |\n| --- |"), "| a¦   |\n| --- |");
        assert_eq!(aligned("| a¦   |\n| --- |"), "none");
        assert_eq!(
            aligned("- a¦|b\n  -|-\n  1|2|3"),
            "- | a¦   | b   |\n  | --- | --- |\n  | 1   | 2   | 3 |"
        );
    }

    #[test]
    fn keeps_the_place_of_the_insertion_point() {
        assert_eq!(
            aligned("|aaaa|b|\n|-|-|\n|c|d¦d|"),
            "| aaaa | b   |\n| ---- | --- |\n| c    | d¦d  |"
        );
    }
}
