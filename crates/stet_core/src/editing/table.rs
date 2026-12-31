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

/// A row with one cell and no text.
const EMPTY_ROW: &str = "| |";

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

/// The table at a position.
#[derive(Debug)]
struct TablePlace<'a> {
    placed: Placed<'a>,
    table: &'a Table,
    lines: Vec<Line>,
    /// The line and the column of the position.
    line: usize,
    column: usize,
    /// Whether the cell at the position has no column, because the header has fewer cells.
    is_extra: bool,
}

impl<'a> TablePlace<'a> {
    /// Returns the table at the insertion point.
    fn new(document: &Document, markdown: &'a Markdown) -> Option<Self> {
        Self::at(document.selection().head, markdown)
    }

    fn at(position: usize, markdown: &'a Markdown) -> Option<Self> {
        let placed = placed(markdown, markdown.block_at(position));
        let BlockKind::Table(table) = &placed.block.kind else {
            return None;
        };
        let source = &placed.block.source;
        let position = position - placed.start;
        let ranges = placed.block.lines();
        let line = ranges.iter().rposition(|line| line.start <= position)?;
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
        let mut cells = lines[line].cells.iter();
        let cell = cells.rposition(|cell| cell.start <= position).unwrap_or(0);
        let column = cell.min(table.alignments.len().saturating_sub(1));
        Some(Self {
            placed,
            table,
            lines,
            line,
            column,
            is_extra: cell > column,
        })
    }

    fn source(&self) -> &'a str {
        &self.placed.block.source
    }

    /// Returns the offset in the document of the text in a cell. A row can have fewer
    /// cells than the header, so the last cell replaces a missing one.
    fn caret_in(&self, line: &Line, column: usize) -> usize {
        let cell = line.cells.get(column).or(line.cells.last());
        let offset = cell.map_or(line.range.start, |cell| {
            text::trimmed(self.source(), cell.clone()).start
        });
        self.placed.start + offset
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

/// Deletes the rows that the selection touches, or the row at the insertion point. The
/// insertion point moves to the next row.
///
/// The header stays, because a table needs it.
pub fn delete_row(document: &Document, markdown: &Markdown) -> Option<Edit> {
    let selection = document.selection().range();
    // A selection of a complete line ends at the start of the next one, which it does not
    // touch.
    let last = if selection.is_empty() {
        selection.end
    } else {
        document.text().floor_char_boundary(selection.end - 1)
    };
    // The selection can start or end outside the table.
    let place = [document.selection().head.min(last), selection.start, last]
        .into_iter()
        .find_map(|position| TablePlace::at(position, markdown))?;
    let line_at = |position: usize| {
        let lines = place.placed.block.lines();
        let position = position.saturating_sub(place.placed.start);
        lines.iter().rposition(|line| line.start <= position)
    };
    let first = line_at(selection.start)?.max(DELIMITER_LINE + 1);
    let last = line_at(last)?;
    if last < first {
        return None;
    }
    let source = place.source();
    let start = text::line_start(source, place.lines[first].range.start);
    let end = text::line_end(source, place.lines[last].range.start);
    // The last line of a document can have no line break after it.
    let range = if end < source.len() {
        start..end + 1
    } else {
        start - 1..end
    };
    let above = match first - 1 {
        DELIMITER_LINE => 0,
        line => line,
    };
    let line = place.lines.get(last + 1);
    let caret = place.caret_in(line.unwrap_or(&place.lines[above]), place.column);
    let replacements = vec![Replacement::new(place.placed.absolute(&range), "")];
    Some(Edit {
        selection: Selection::caret(caret).after(&replacements),
        replacements,
    })
}

/// Deletes the column at the insertion point, and moves the insertion point to the next
/// column. The user cannot delete the only column.
///
/// The function returns `None` in a cell without a column. The other rows have no such cell.
pub fn delete_column(document: &Document, markdown: &Markdown) -> Option<Edit> {
    let place = TablePlace::new(document, markdown)?;
    let columns = place.table.alignments.len();
    if columns < 2 || place.is_extra {
        return None;
    }
    let replacements = place.lines.iter().filter_map(|line| {
        // A row can have fewer cells than the header.
        let cell = line.cells.get(place.column)?;
        let (range, text) = if line.cells.len() == 1 {
            // A blank line ends the table.
            (line.range.clone(), EMPTY_ROW)
        } else if cell.start == line.range.start || cell.end == line.range.end {
            // The bar stays, because a row without bars can be a heading or a list.
            (cell.clone(), "")
        } else {
            (cell.start..cell.end + 1, "")
        };
        Some(Replacement::new(place.placed.absolute(&range), text))
    });
    let replacements = replacements.collect::<Vec<_>>();
    let next = if place.column + 1 < columns {
        place.column + 1
    } else {
        place.column - 1
    };
    let caret = place.caret_in(&place.lines[place.line], next);
    Some(Edit {
        selection: Selection::caret(caret).after(&replacements),
        replacements,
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

    fn without_row(text: &str) -> String {
        apply(text, delete_row).unwrap_or_else(|| "none".to_owned())
    }

    /// Deletes a column, and checks that the result is a table with the same rows.
    fn without_column(text: &str) -> String {
        let Some(result) = apply(text, delete_column) else {
            return "none".to_owned();
        };
        let size = |text: &str| {
            let markdown = Markdown::parse(&text.replace('¦', ""));
            let BlockKind::Table(table) = &markdown.blocks()[0].kind else {
                panic!("the result is not a table: {text}");
            };
            (table.alignments.len(), table.rows.len())
        };
        let (columns, rows) = size(text);
        assert_eq!(size(&result), (columns - 1, rows), "{result}");
        result
    }

    #[test]
    fn deletes_a_row() {
        assert_eq!(
            without_row("| a | b |\n|---|---|\n| c | d¦ |\n| e | f |\n"),
            "| a | b |\n|---|---|\n| e | ¦f |\n"
        );
        assert_eq!(
            without_row("| a | b |\n|---|---|\n| c | d |\n| e¦ | f |"),
            "| a | b |\n|---|---|\n| ¦c | d |"
        );
        assert_eq!(without_row(TABLE), "| ¦a | b |\n|---|:-:|\n");
        assert_eq!(
            without_row("> - a | b\n>   --|--\n>   c¦ | d\n>\n> Text."),
            "> - ¦a | b\n>   --|--\n>\n> Text."
        );
        // A table needs its header.
        assert_eq!(without_row("| a¦ |\n|---|\n| b |"), "none");
        assert_eq!(without_row("| a |\n|-¦--|\n| b |"), "none");
        assert_eq!(without_row("a¦"), "none");
    }

    #[test]
    fn deletes_the_selected_rows() {
        let table = |rows: &str| format!("| a | b |\n|---|---|\n{rows}");
        for (rows, expected) in [
            (
                "| c¦ | d |\n| e | f |\n| g ¦| h |\n| i | j |\n",
                "| ¦i | j |\n",
            ),
            ("| c | d |\n| e¦ | f |\n| g ¦| h |", "| ¦c | d |"),
            // The selection contains no character of the last row.
            ("¦| c | d |\n¦| e | f |\n", "| e | ¦f |\n"),
        ] {
            assert_eq!(without_row(&table(rows)), table(expected), "{rows}");
        }
        // The header stays.
        assert_eq!(
            without_row("| ¦a | b |\n|---|---|\n| c | d¦ |\n| e | f |\n"),
            "| a | b |\n|---|---|\n| e | ¦f |\n"
        );
        assert_eq!(without_row("| ¦a |\n|--¦-|\n| b |"), "none");
        assert_eq!(
            without_row("| a |\n|---|\n¦| b |\n¦\nText."),
            "| ¦a |\n|---|\n\nText."
        );
        assert_eq!(
            without_row("Te¦xt.\n\n| a |\n|---|\n| b¦ |"),
            "Text.\n\n| ¦a |\n|---|"
        );
    }

    #[test]
    fn keeps_the_columns_beside_a_cell_without_a_header() {
        assert_eq!(without_column("|a|b|\n|-|-|\n|1|2|3¦|"), "none");
        assert_eq!(without_column("|a|b|\n|-|-|\n|1|2¦|3|"), "|a|\n|-|\n|¦1|3|");
    }

    #[test]
    fn deletes_a_column() {
        assert_eq!(without_column(TABLE), "| b |\n|:-:|\n| ¦d |\n");
        assert_eq!(
            without_column("| a | b |\n|---|---|\n| c | d¦ |\n"),
            "| a |\n|---|\n| ¦c |\n"
        );
        // Without a bar, the first line would be a heading, and the third one a list.
        assert_eq!(
            without_column("a¦ | b\n---|---\nc | - d"),
            "| ¦b\n|---\n| - d"
        );
        assert_eq!(without_column("a | b¦\n---|---\nc | d"), "¦a |\n---|\nc |");
        assert_eq!(
            without_column("> |a¦|b|c|\n> |-|:-|-|\n> |d|\n> |x\\|y|z|"),
            "> |¦b|c|\n> |:-|-|\n> | |\n> |z|"
        );
        assert_eq!(without_column("a|b¦\n-|-\nc\n"), "¦a|\n-|\nc\n");
        // A table needs one column.
        assert_eq!(without_column("| a¦ |\n|---|"), "none");
        assert_eq!(without_column("a¦"), "none");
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
