//! The layout of one block.
//!
//! The layout does not depend on the position of the block in the document, so the
//! editor keeps it as long as the block stays equal.

mod code;
mod image;
mod pieces;
mod table;

use std::{ops::Range, path::Path, rc::Rc, sync::Arc};

use gpui_kit::{App, Bounds, Hsla, Pixels, Point, Window, point, px, size};
use stet_core::markdown::{Block, BlockKind, Container, Presentation};

pub(crate) use self::image::Picture;
use crate::{
    icon::Icon,
    paragraph::{Paragraph, Place},
    style::Style,
};

/// The height of an empty line in relation to a line of text. An empty line separates
/// two paragraphs.
const BLANK_LINE: f32 = 0.7;
/// The sizes of the six headings in relation to the text.
const HEADING_SIZES: [f32; 6] = [1.75, 1.375, 1.1875, 1.0625, 1., 0.9375];
/// The height of a line of a heading in relation to its size.
const HEADING_LINE: f32 = 1.3;
/// The space above the headings in relation to the text. The empty line before the
/// heading adds to it, so a heading is nearer to the text that follows.
const HEADING_SPACE: [f32; 6] = [1., 0.875, 0.5, 0.25, 0.25, 0.25];
/// The height of the line of `=` or `-` below a heading, in relation to the text. The
/// space is always present, so that the text does not move when the line appears.
const HEADING_UNDERLINE: f32 = 0.75;
/// The width of the bar beside a quote.
const QUOTE_BAR: Pixels = px(3.);
/// The indentation of a quote in relation to the text.
const QUOTE_INDENT: f32 = 1.25;
/// The indentation of a list item and of a footnote in relation to the text.
const ITEM_INDENT: f32 = 1.625;
/// The space between the mark of a list item and its text, in relation to the text.
const MARKER_GAP: f32 = 0.5;
/// The sizes of the bullets in the outer, the second, and the inner lists, in relation
/// to the text.
const BULLET: f32 = 0.3125;
/// The side of a checkbox in relation to the text.
const CHECKBOX: f32 = 0.9375;
/// The size of captions and labels in relation to the text.
const SMALL: f32 = 0.8125;
/// The size of the characters of code in relation to the text around them. The
/// characters of a font for code look larger than the characters of the text.
const INLINE_CODE: f32 = 0.875;

/// The width of a selected line without text, in relation to its height.
const EMPTY_LINE: f32 = 0.25;

/// The distance from the baseline to the top of the insertion point, and the height of
/// the insertion point, in relation to the letters.
const CARET_TOP: f32 = 1.;
const CARET_HEIGHT: f32 = 1.3;

/// The values that the layout of every block needs.
#[derive(Clone, Copy)]
pub(crate) struct Setting<'a> {
    pub style: &'a Style,
    /// The width of the column.
    pub width: Pixels,
    /// The space at the left of the column for the marks before a line.
    pub margin: Pixels,
    /// The folder of the document.
    pub folder: Option<&'a Path>,
}

/// The parts of a block that show the notation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reveal {
    /// The first and the last line with visible marks.
    lines: Option<(usize, usize)>,
    /// Whether the user opened the front matter.
    pub is_open: bool,
}

impl Reveal {
    /// Returns the lines that `selection` touches. `selection` has bytes of the block.
    pub(crate) fn new(block: &Block, selection: Option<&Range<usize>>, is_open: bool) -> Self {
        let lines = selection.and_then(|selection| {
            let lines = block.lines();
            let touches =
                |line: &Range<usize>| line.start <= selection.end && selection.start <= line.end;
            let first = lines.iter().position(touches)?;
            let last = lines.iter().rposition(touches)?;
            Some((first, last))
        });
        Self { lines, is_open }
    }

    fn is_line_visible(&self, line: usize) -> bool {
        self.lines
            .is_some_and(|(first, last)| (first..=last).contains(&line))
    }

    /// Returns whether the insertion point is in the block.
    fn is_inside(&self) -> bool {
        self.lines.is_some()
    }
}

/// A part of the text at its place in the block.
#[derive(Debug)]
pub(crate) struct TextBox {
    origin: Point<Pixels>,
    pub paragraph: Paragraph,
    /// The bytes of the block that the box represents.
    pub source: Range<usize>,
    presentation: Presentation,
    /// The area that belongs to the box, when it is larger than the text.
    area: Option<Bounds<Pixels>>,
    /// Whether the box moves when the user scrolls the block to the side.
    pub is_wide: bool,
}

impl TextBox {
    /// Returns the top left corner after the user scrolled by `scroll`.
    pub(crate) fn origin(&self, scroll: Pixels) -> Point<Pixels> {
        let shift = if self.is_wide { scroll } else { px(0.) };
        self.origin - point(shift, px(0.))
    }

    /// Returns the area that reacts to the pointer.
    fn bounds(&self, scroll: Pixels) -> Bounds<Pixels> {
        let origin = self.origin(scroll);
        let paragraph = &self.paragraph;
        self.area.map_or_else(
            || Bounds::new(origin, size(paragraph.advance(), paragraph.height())),
            |area| area + (origin - self.origin),
        )
    }

    /// Returns the visible range for a range of the block.
    pub(crate) fn visible(&self, source: &Range<usize>) -> Option<Range<usize>> {
        let start = source.start.max(self.source.start);
        let end = source.end.min(self.source.end);
        let visible = (start < end)
            .then(|| self.presentation.to_visible(start)..self.presentation.to_visible(end))?;
        (!visible.is_empty()).then_some(visible)
    }
}

/// A shape that is not text.
#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Fill {
        bounds: Bounds<Pixels>,
        color: Hsla,
        radius: Pixels,
    },
    Outline {
        bounds: Bounds<Pixels>,
        color: Hsla,
        radius: Pixels,
    },
    Icon {
        bounds: Bounds<Pixels>,
        icon: Icon,
        color: Hsla,
    },
    Picture {
        bounds: Bounds<Pixels>,
        picture: Picture,
    },
}

/// A part of the block that reacts to a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Checkbox,
    FrontMatter,
}

/// The part of a block that the user can scroll to the side.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wide {
    /// The visible area.
    pub bounds: Bounds<Pixels>,
    /// The width of the content.
    pub content: Pixels,
}

impl Wide {
    /// Returns the largest offset of the content.
    pub(crate) fn limit(&self) -> Pixels {
        (self.content - self.bounds.size.width).max(px(0.))
    }
}

/// A position of the insertion point in the document or in a block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Caret {
    /// The byte.
    pub index: usize,
    /// Whether the insertion point is at the end of a wrapped row, and not at the start
    /// of the next one.
    pub is_row_end: bool,
}

impl Caret {
    /// Returns a position before the character at a byte.
    pub(crate) fn at(index: usize) -> Self {
        Self {
            index,
            is_row_end: false,
        }
    }

    /// Converts a position in a block that starts at `start` to one in the document.
    pub(crate) fn plus(self, start: usize) -> Self {
        Self {
            index: self.index + start,
            ..self
        }
    }

    /// Converts a position in the document to one in a block that starts at `start`.
    pub(crate) fn minus(self, start: usize) -> Self {
        Self {
            index: self.index - start,
            ..self
        }
    }
}

/// The area of a part of the text in one row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Area {
    pub bounds: Bounds<Pixels>,
    /// The width without the white space at the end of the row.
    pub text_width: Pixels,
    /// The distance from the top of the area to the baseline.
    pub baseline: Pixels,
    /// The size of the letters.
    pub letter: Pixels,
    /// Whether the area moves when the user scrolls the block to the side.
    pub is_wide: bool,
}

impl Area {
    /// Returns the area without the space between the rows.
    pub(crate) fn around_letters(&self) -> Bounds<Pixels> {
        let top = self.baseline - self.letter * CARET_TOP;
        Bounds::new(
            self.bounds.origin + point(px(0.), top.round()),
            size(self.text_width, (self.letter * CARET_HEIGHT).round()),
        )
    }
}

/// A block that is ready to paint.
#[derive(Debug, Default)]
pub(crate) struct BlockLayout {
    pub height: Pixels,
    /// The boxes in the order of the text.
    pub boxes: Vec<TextBox>,
    /// The texts that are not a part of the document, such as the number of an item.
    pub labels: Vec<(Point<Pixels>, Paragraph)>,
    /// The shapes behind the text.
    pub shapes: Vec<Shape>,
    /// The lines between the columns of a table, which move with the text.
    pub lines: Vec<(Bounds<Pixels>, Hsla)>,
    pub targets: Vec<(Bounds<Pixels>, Target)>,
    pub wide: Option<Wide>,
    /// The images that were still loading.
    pub waiting: Vec<Arc<Path>>,
}

impl BlockLayout {
    pub(crate) fn new(
        block: &Block,
        reveal: Reveal,
        setting: Setting<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<Self> {
        let mut builder = Builder {
            block,
            reveal,
            setting,
            left: px(0.),
            layout: Self::default(),
            window,
            cx,
        };
        builder.build();
        Rc::new(builder.layout)
    }

    /// Returns the area of the insertion point. `scroll` is the distance that the user
    /// scrolled the block to the side.
    pub(crate) fn caret(&self, caret: Caret, scroll: Pixels) -> Option<Bounds<Pixels>> {
        let text = self.box_at(caret.index)?;
        let place = Place {
            index: text.presentation.to_visible(caret.index),
            is_row_end: caret.is_row_end,
        };
        let (row, x) = text.paragraph.caret(place);
        let height = text.paragraph.line_height();
        let origin = text.origin(scroll) + point(x, height * row);
        Some(Bounds::new(origin, size(px(0.), height)))
    }

    /// Returns the part of the area of the insertion point that the editor paints. Its
    /// height follows the letters, and not the row.
    pub(crate) fn caret_line(&self, caret: Caret, scroll: Pixels) -> Option<Bounds<Pixels>> {
        let row = self.caret(caret, scroll)?;
        let paragraph = &self.box_at(caret.index)?.paragraph;
        let letter = paragraph.letter_size();
        let top = row.top() + paragraph.baseline() - letter * CARET_TOP;
        let height = (letter * CARET_HEIGHT).round();
        Some(Bounds::new(
            point(row.left(), top.round()),
            size(px(0.), height),
        ))
    }

    /// Returns whether a byte is in the part that the user can scroll to the side.
    pub(crate) fn is_wide_at(&self, index: usize) -> bool {
        self.box_at(index).is_some_and(|text| text.is_wide)
    }

    /// Returns the box that contains a byte. The boxes of the marks before a line end
    /// where the text starts, and the text has the priority.
    fn box_at(&self, index: usize) -> Option<&TextBox> {
        let contains = |text: &&TextBox| text.source.start <= index && index <= text.source.end;
        self.boxes.iter().rev().find(contains).or_else(|| {
            // The position is in a hidden line, or between two cells.
            self.boxes
                .iter()
                .filter(|text| text.source.start <= index)
                .max_by_key(|text| text.source.end)
                .or(self.boxes.first())
        })
    }

    /// Returns the position that is nearest to a point.
    pub(crate) fn nearest(&self, position: Point<Pixels>, scroll: Pixels) -> Caret {
        let distance = |text: &TextBox| {
            let bounds = text.bounds(scroll);
            let vertical = outside(position.y, bounds.top(), bounds.bottom());
            let horizontal = outside(position.x, bounds.left(), bounds.right());
            (vertical, horizontal)
        };
        let nearest = self.boxes.iter().min_by_key(|text| distance(text));
        nearest.map_or_else(Caret::default, |text| {
            let place = text.paragraph.nearest(position - text.origin(scroll));
            Caret {
                index: text.presentation.to_source(place.index),
                is_row_end: place.is_row_end,
            }
        })
    }

    /// Returns the byte of the character below a point.
    pub(crate) fn character_at(&self, position: Point<Pixels>, scroll: Pixels) -> Option<usize> {
        self.boxes.iter().find_map(|text| {
            let index = text
                .paragraph
                .character_at(position - text.origin(scroll))?;
            // The position after the character is inside the format of the character.
            let end = text.presentation.to_source(index + 1);
            Some(end.saturating_sub(1).max(text.source.start))
        })
    }

    /// Returns the top and the bottom of the rows of a line, from the top to the bottom.
    pub(crate) fn rows(&self, line: &Range<usize>) -> Vec<Range<Pixels>> {
        let mut rows = Vec::<Range<Pixels>>::new();
        for text in &self.boxes {
            if text.source.start < line.start || text.source.end > line.end {
                continue;
            }
            let height = text.paragraph.line_height();
            for row in 0..text.paragraph.row_count() {
                let top = text.origin.y + height * row;
                if rows.iter().all(|row| row.start != top) {
                    rows.push(top..top + height);
                }
            }
        }
        rows.sort_by_key(|row| row.start);
        rows
    }

    /// Returns the first and the last position of the visible row.
    pub(crate) fn row_ends(&self, caret: Caret) -> Option<(Caret, Caret)> {
        let text = self.box_at(caret.index)?;
        let place = Place {
            index: text.presentation.to_visible(caret.index),
            is_row_end: caret.is_row_end,
        };
        let (row, _) = text.paragraph.caret(place);
        let (start, end) = text.paragraph.row_ends(row);
        let position = |place: Place| Caret {
            index: text.presentation.to_source(place.index),
            is_row_end: place.is_row_end,
        };
        Some((position(start), position(end)))
    }

    /// Returns the areas of a range, one for each row and each box. An empty line in the
    /// range has a narrow area.
    pub(crate) fn areas(&self, source: &Range<usize>, scroll: Pixels) -> Vec<Area> {
        let mut areas = Vec::new();
        for text in &self.boxes {
            let origin = text.origin(scroll);
            let line_height = text.paragraph.line_height();
            let area = |(bounds, text_width): (Bounds<Pixels>, Pixels)| Area {
                bounds: bounds + origin,
                text_width,
                baseline: text.paragraph.baseline(),
                letter: text.paragraph.letter_size(),
                is_wide: text.is_wide,
            };
            if let Some(visible) = text.visible(source) {
                areas.extend(text.paragraph.areas(&visible).into_iter().map(area));
            } else if text.source.is_empty() && source.contains(&text.source.start) {
                let width = (line_height * EMPTY_LINE).round();
                let bounds = Bounds::new(Point::default(), size(width, line_height));
                areas.push(area((bounds, px(0.))));
            }
        }
        areas
    }

    fn fill(&mut self, bounds: Bounds<Pixels>, color: Hsla, radius: Pixels) {
        self.shapes.push(Shape::Fill {
            bounds,
            color,
            radius,
        });
    }
}

/// Returns the distance from a value to a range.
fn outside(value: Pixels, start: Pixels, end: Pixels) -> Pixels {
    (start - value).max(value - end).max(px(0.))
}

/// The state while a block gets its layout.
struct Builder<'a> {
    block: &'a Block,
    reveal: Reveal,
    setting: Setting<'a>,
    /// The left side of the text, after the indentation of the containers.
    left: Pixels,
    layout: BlockLayout,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Builder<'_> {
    /// Returns a length in relation to the size of the text, in whole pixels. Whole
    /// pixels keep the rows sharp and at equal distances.
    fn em(&self, factor: f32) -> Pixels {
        (self.setting.style.text_size * factor).round()
    }

    fn line_height(&self) -> Pixels {
        self.em(self.setting.style.line_height)
    }

    /// Returns the width of the text.
    fn width(&self) -> Pixels {
        (self.setting.width - self.left).max(px(1.))
    }

    fn build(&mut self) {
        self.left = self.indentation();
        match &self.block.kind {
            BlockKind::Paragraph | BlockKind::Definition(_) => self.paragraph(),
            BlockKind::Heading(level) => self.heading(usize::from(*level)),
            BlockKind::Blank => self.blank(),
            BlockKind::Rule => self.rule(),
            BlockKind::CalloutTitle(callout) => self.callout_title(*callout),
            BlockKind::Html => self.html(),
            BlockKind::Code(code) => self.code(code),
            BlockKind::FrontMatter => self.front_matter(),
            BlockKind::Table(table) if self.reveal.is_inside() => self.table_source(table),
            BlockKind::Table(table) => self.table(table),
        }
        self.quote_bars();
    }

    fn indentation(&self) -> Pixels {
        self.block
            .containers
            .iter()
            .map(|container| self.indent_of(container))
            .sum()
    }

    fn indent_of(&self, container: &Container) -> Pixels {
        match container {
            Container::Quote { .. } => self.em(QUOTE_INDENT),
            Container::Item(_) | Container::Footnote { .. } => self.em(ITEM_INDENT),
        }
    }

    /// Adds the bars of the quotes. Each block has its own part of a bar.
    fn quote_bars(&mut self) {
        let style = self.setting.style;
        let mut x = px(0.);
        let mut bars = Vec::new();
        for container in &self.block.containers {
            if let Container::Quote { callout } = container {
                let color = callout.map_or(style.border, |callout| style.callout(callout));
                let bounds = Bounds::new(point(x, px(0.)), size(QUOTE_BAR, self.layout.height));
                bars.push((bounds, color));
            }
            x += self.indent_of(container);
        }
        for (bounds, color) in bars {
            self.layout.fill(bounds, color, px(0.));
        }
    }
}
