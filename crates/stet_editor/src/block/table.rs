//! Tables. A table is a grid, or its source with straight columns.

use std::ops::Range;

use gpui_kit::{Bounds, FontWeight, Pixels, point, px, size};
use stet_core::markdown::{Alignment, Presentation, Table};

use super::{
    Builder, Shape, TextBox, Wide,
    pieces::{Base, insert_note},
};
use crate::paragraph::{Lines, Paragraph, Piece};

/// The space at the left and the right of a cell in relation to the text.
const CELL_SIDE: f32 = 0.75;
/// The space above and below a cell in relation to the text.
const CELL_EDGE: f32 = 0.3125;
/// The height of a line in a cell in relation to the text.
const CELL_LINE: f32 = 1.5;
/// The distance that lifts the text, so that its small letters are in the middle of the
/// cell, in relation to the text.
const CELL_LIFT: f32 = 0.0625;
/// The smallest width of the text in a cell in relation to the text.
const NARROWEST: f32 = 4.;
/// The radius of the corners.
const RADIUS: Pixels = px(6.);

/// A cell before the columns have a width.
struct Cell {
    source: Range<usize>,
    presentation: Presentation,
    pieces: Vec<Piece>,
    /// The width of the text without wrapping.
    natural: Pixels,
}

impl Builder<'_> {
    /// Adds the grid.
    pub(super) fn table(&mut self, table: &Table) {
        let rows = self.cells(table);
        let widths = self.column_widths(&rows, table.alignments.len());
        let (side, edge) = (self.em(CELL_SIDE), self.em(CELL_EDGE));
        let line_height = self.em(CELL_LINE);
        let content = widths
            .iter()
            .map(|width| *width + side * 2.)
            .sum::<Pixels>();
        let mut top = px(0.);
        let mut tops = Vec::new();
        for (index, row) in rows.into_iter().enumerate() {
            let base = self.cell_base(index);
            let mut height = line_height;
            let mut left = self.left;
            let first = self.layout.boxes.len();
            for (column, cell) in row.into_iter().enumerate() {
                let width = widths[column];
                let lines = Lines {
                    align: match table.alignments[column] {
                        Alignment::None | Alignment::Left => 0.,
                        Alignment::Center => 0.5,
                        Alignment::Right => 1.,
                    },
                    ..self.lines(&base, line_height, Some(width))
                };
                let paragraph = Paragraph::new(cell.pieces, &lines, self.window);
                height = height.max(paragraph.height());
                let outer = size(width + side * 2., px(0.));
                self.layout.boxes.push(TextBox {
                    origin: point(left + side, top + edge - self.em(CELL_LIFT)),
                    paragraph,
                    source: cell.source,
                    presentation: cell.presentation,
                    area: Some(Bounds::new(point(left, top), outer)),
                    is_wide: true,
                });
                left += outer.width;
            }
            let height = height + edge * 2.;
            for text in &mut self.layout.boxes[first..] {
                if let Some(area) = &mut text.area {
                    area.size.height = height;
                }
            }
            top += height;
            tops.push(top);
        }
        self.layout.height = top;
        self.add_grid(&widths, &tops, content);
    }

    fn cell_base(&self, row: usize) -> Base {
        let weight = if row == 0 {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        };
        Base {
            size: self.em(0.9375),
            weight,
            ..self.base()
        }
    }

    fn cells(&self, table: &Table) -> Vec<Vec<Cell>> {
        let cell = |row: usize, source: &Range<usize>| {
            let base = self.cell_base(row);
            let presentation = self.block.present(source.clone(), false);
            let pieces = self.pieces(&presentation, &base);
            let natural = self.width_of(&pieces, &base, self.em(CELL_LINE));
            Cell {
                source: source.clone(),
                presentation,
                pieces,
                natural: natural.ceil(),
            }
        };
        let rows = table.rows.iter().enumerate();
        rows.map(|(row, cells)| cells.iter().map(|source| cell(row, source)).collect())
            .collect()
    }

    /// Returns the widths of the text in the columns. When the table is too wide, the
    /// narrow columns keep their width and the wide ones share the rest.
    fn column_widths(&self, rows: &[Vec<Cell>], count: usize) -> Vec<Pixels> {
        let natural = (0..count)
            .map(|column| {
                let widths = rows.iter().map(|row| row[column].natural);
                widths.fold(self.em(1.), Pixels::max)
            })
            .collect::<Vec<_>>();
        let available = self.width() - self.em(CELL_SIDE) * 2. * count;
        if natural.iter().copied().sum::<Pixels>() <= available {
            return natural;
        }
        let mut order = (0..count).collect::<Vec<_>>();
        order.sort_by_key(|column| natural[*column]);
        let mut widths = natural.clone();
        let mut rest = available;
        for (position, column) in order.into_iter().enumerate() {
            let share = (rest / (count - position) as f32).floor();
            let width = natural[column].min(share.max(self.em(NARROWEST)));
            widths[column] = width;
            rest -= width;
        }
        widths
    }

    /// Adds the lines of the grid. `tops` has the bottom side of each row.
    fn add_grid(&mut self, widths: &[Pixels], tops: &[Pixels], content: Pixels) {
        let style = self.setting.style;
        let side = self.em(CELL_SIDE);
        let width = content.min(self.width());
        let bounds = Bounds::new(point(self.left, px(0.)), size(width, self.layout.height));
        let header = tops.first().copied().unwrap_or_default();
        self.layout.shapes.push(Shape::Fill {
            bounds: Bounds::new(bounds.origin, size(width, header)),
            color: style.code_background,
            radius: RADIUS,
        });
        // The lower corners of the header are not round.
        self.layout.fill(
            Bounds::new(point(self.left, header - RADIUS), size(width, RADIUS)),
            style.code_background,
            px(0.),
        );
        for top in &tops[..tops.len().saturating_sub(1)] {
            let line = Bounds::new(point(self.left, *top), size(width, px(1.)));
            self.layout.fill(line, style.border, px(0.));
        }
        let mut left = self.left;
        for column in &widths[..widths.len().saturating_sub(1)] {
            left += *column + side * 2.;
            let line = Bounds::new(point(left, px(0.)), size(px(1.), self.layout.height));
            self.layout.lines.push((line, style.border));
        }
        self.layout.shapes.push(Shape::Outline {
            bounds,
            color: style.border,
            radius: RADIUS,
        });
        self.layout.wide = Some(Wide { bounds, content });
    }

    /// Adds the source with straight columns. The source keeps its white space, and the
    /// block has the same height as the grid when the text fits.
    pub(super) fn table_source(&mut self, table: &Table) {
        self.table(table);
        let height = self.layout.height;
        self.layout = super::BlockLayout::default();

        let lines = self.block.lines();
        let base = self.code_base();
        let muted = Base {
            color: self.setting.style.muted,
            ..base.clone()
        };
        let line_height = self
            .code_line_height()
            .max((height / lines.len() as f32).floor());
        let mut rows = Vec::new();
        for (index, line) in lines.iter().enumerate() {
            let start = self.content_start(line);
            let start = if start == line.end { line.start } else { start };
            let top = line_height * index;
            self.add_marks(line.start..start, top, &base, line_height);
            let base = if self.block.is_mark_line(line) {
                &muted
            } else {
                &base
            };
            let segments = segments(&self.block.source, start..line.end);
            let segments = segments.into_iter().map(|source| {
                let presentation = self.block.present(source.clone(), true);
                let pieces = self.pieces(&presentation, base);
                let pieces = pieces
                    .into_iter()
                    .map(|piece| self.in_code_font(piece, base));
                let pieces = pieces.collect::<Vec<_>>();
                let natural = self.width_of(&pieces, base, line_height);
                Cell {
                    source,
                    presentation,
                    pieces,
                    natural,
                }
            });
            rows.push((top, segments.collect::<Vec<_>>()));
        }
        let columns = rows.iter().map(|(_, row)| row.len()).max().unwrap_or(0);
        let mut lefts = vec![self.left];
        for column in 0..columns {
            let widths = rows.iter().filter_map(|(_, row)| row.get(column));
            let width = widths.map(|cell| cell.natural).fold(px(0.), Pixels::max);
            for (_, row) in &mut rows {
                let alignment = table.alignments.get(column).copied().unwrap_or_default();
                if let Some(cell) = row.get_mut(column) {
                    self.pad(cell, width, alignment, &base);
                }
            }
            lefts.push(lefts[column] + width);
        }
        for (top, row) in rows {
            for (column, cell) in row.into_iter().enumerate() {
                let lines = self.lines(&base, line_height, None);
                self.layout.boxes.push(TextBox {
                    origin: point(lefts[column], top),
                    paragraph: Paragraph::new(cell.pieces, &lines, self.window),
                    source: cell.source,
                    presentation: cell.presentation,
                    area: None,
                    is_wide: true,
                });
            }
        }
        self.layout.height = height.max(line_height * lines.len());
        self.layout.wide = Some(Wide {
            bounds: Bounds::new(
                point(self.left, px(0.)),
                size(self.width(), self.layout.height),
            ),
            content: lefts[columns] - self.left,
        });
    }

    fn width_of(&self, pieces: &[Piece], base: &Base, line_height: Pixels) -> Pixels {
        let lines = self.lines(base, line_height, None);
        Paragraph::new(pieces.to_vec(), &lines, self.window).advance()
    }

    /// Adds white space after the bar of a cell whose text is not at the left side. The
    /// white space is not a part of the document.
    fn pad(&self, cell: &mut Cell, width: Pixels, alignment: Alignment, base: &Base) {
        let part = match alignment {
            Alignment::None | Alignment::Left => return,
            Alignment::Center => 0.5,
            Alignment::Right => 1.,
        };
        let space = Piece {
            text: " ".into(),
            visible: 0..0,
            is_atomic: false,
            look: self.look(base),
        };
        let space = self.width_of(&[space], base, base.size);
        let count = ((width - cell.natural) * part / space).round() as usize;
        if count > 0 {
            let start = usize::from(cell.presentation.text.starts_with('|'));
            insert_note(&" ".repeat(count), start, self.look(base), &mut cell.pieces);
        }
    }

    /// Gives all characters of a row the same width.
    fn in_code_font(&self, piece: Piece, base: &Base) -> Piece {
        let mut look = piece.look;
        look.font.family = self.setting.style.code_font.clone();
        look.size = base.size;
        look.rise = px(0.);
        look.background = None;
        Piece { look, ..piece }
    }
}

/// Splits a row before each bar that separates two cells.
fn segments(source: &str, line: Range<usize>) -> Vec<Range<usize>> {
    let mut segments = Vec::new();
    let mut start = line.start;
    let mut is_escaped = false;
    for (offset, byte) in source[line.clone()].bytes().enumerate() {
        let position = line.start + offset;
        if byte == b'|' && !is_escaped && position > start {
            segments.push(start..position);
            start = position;
        }
        is_escaped = byte == b'\\' && !is_escaped;
    }
    segments.push(start..line.end);
    segments
}
