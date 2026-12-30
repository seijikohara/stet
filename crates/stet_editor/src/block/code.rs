//! Code blocks and front matter.

use std::ops::Range;

use gpui_kit::{Bounds, Hsla, Pixels, Point, point, px, size};
use stet_core::{
    highlight::{Token, highlight},
    markdown::Code,
};

use super::{
    Builder, Shape, Target, TextBox, Wide,
    pieces::{Base, SMALL_LETTER},
};
use crate::{
    icon::Icon,
    paragraph::{Look, Paragraph, Piece},
};

/// The size of code in relation to the text.
const CODE: f32 = 0.875;
/// The height of a line of code in relation to its size.
const CODE_LINE: f32 = 1.55;
/// The height of a caption in relation to the text.
const SMALL_LINE: f32 = 1.375;
/// The space at the sides of the code in relation to the text.
const SIDE: f32 = 1.;
/// The height of the space above the code in relation to the text. The language or the
/// opening fence is in the space.
const TOP: f32 = 1.875;
/// The height of the space below the code in relation to the text. The closing fence is
/// in the space.
const BOTTOM: f32 = 1.25;
/// The height of the space above code without a language in relation to the text.
const PLAIN_TOP: f32 = 1.375;
/// The space above and below code without fences in relation to the text.
const PLAIN_EDGE: f32 = 0.75;
/// The radius of the corners.
const RADIUS: Pixels = px(6.);
/// The columns between two tab stops.
const TAB_WIDTH: usize = 4;

/// The part of the block that a line shows.
enum Part {
    /// The first or the last line of a block with fences.
    Fence,
    /// The bytes without the indentation of the block.
    Code(Range<usize>),
}

impl Builder<'_> {
    pub(super) fn code_size(&self) -> Pixels {
        self.em(CODE)
    }

    pub(super) fn code_line_height(&self) -> Pixels {
        self.em(CODE * CODE_LINE)
    }

    pub(super) fn small_line_height(&self) -> Pixels {
        self.em(SMALL_LINE)
    }

    pub(super) fn code_base(&self) -> Base {
        Base {
            size: self.code_size(),
            is_code: true,
            ..self.base()
        }
    }

    pub(super) fn code(&mut self, code: &Code) {
        let mut code_lines = code.lines.iter().peekable();
        let parts = self
            .block
            .lines()
            .into_iter()
            .map(|line| {
                let is_inside =
                    |part: &&Range<usize>| line.start <= part.start && part.end <= line.end;
                let part = code_lines.next_if(is_inside);
                let part = part.map_or(Part::Fence, |part| Part::Code(part.clone()));
                (line, part)
            })
            .collect::<Vec<_>>();
        let (top, bottom) = match (code.is_fenced, &code.language) {
            (true, Some(_)) => (TOP, BOTTOM),
            (true, None) => (PLAIN_TOP, BOTTOM),
            (false, _) => (PLAIN_EDGE, PLAIN_EDGE),
        };
        self.code_lines(&parts, self.em(top), self.em(bottom));
        if !self.reveal.is_inside()
            && let Some(language) = &code.language
        {
            let (base, height) = (self.small_base(), self.em(TOP));
            let left = self.left + self.em(SIDE);
            self.add_label(language.clone(), &base, height, |_| point(left, px(0.)));
        }
    }

    pub(super) fn front_matter(&mut self) {
        let is_inside = self.reveal.is_inside();
        if is_inside || self.reveal.is_open {
            let parts = self
                .block
                .lines()
                .into_iter()
                .map(|line| {
                    let part = if self.block.is_mark_line(&line) {
                        Part::Fence
                    } else {
                        Part::Code(line.clone())
                    };
                    (line, part)
                })
                .collect::<Vec<_>>();
            self.code_lines(&parts, self.em(TOP), self.em(BOTTOM));
            if !is_inside {
                let left = self.left + self.em(SIDE);
                self.front_matter_title(point(left, px(0.)), self.em(TOP), Icon::ChevronDown);
            }
            return;
        }
        let height = self.line_height();
        let origin = point(self.left, px(0.));
        let end = self.front_matter_title(origin, height, Icon::ChevronRight);
        let base = Base {
            color: self.setting.style.muted.opacity(0.8),
            ..self.small_base()
        };
        self.add_label(self.front_matter_keys(), &base, height, |_| {
            point(end, px(0.))
        });
        let whole = 0..self.block.source.trim_end().len();
        self.add_empty_box(&whole, px(0.), &base, height);
        self.layout.height = height;
    }

    /// Adds the row that opens and closes the front matter. Returns its right side.
    fn front_matter_title(&mut self, origin: Point<Pixels>, height: Pixels, icon: Icon) -> Pixels {
        let base = self.small_base();
        let side = self.em(0.875);
        let top = (self.center(&base, height, SMALL_LETTER) - side / 2.).round();
        self.layout.shapes.push(Shape::Icon {
            bounds: Bounds::new(origin + point(px(0.), top), size(side, side)),
            icon,
            color: base.color,
        });
        let left = origin.x + side + self.em(0.25);
        let width = self.add_label("Front matter", &base, height, |_| point(left, origin.y));
        let area = Bounds::new(origin, size(self.width(), height));
        self.layout.targets.push((area, Target::FrontMatter));
        left + width + self.em(0.75)
    }

    /// Returns the names of the settings in the front matter.
    fn front_matter_keys(&self) -> String {
        let keys = self.block.source.lines().filter_map(|line| {
            let (key, _) = line.split_once(':')?;
            (!key.is_empty() && !key.starts_with([' ', '\t', '#', '-'])).then_some(key)
        });
        keys.collect::<Vec<_>>().join(", ")
    }

    /// Adds the background and the lines.
    fn code_lines(&mut self, parts: &[(Range<usize>, Part)], top: Pixels, bottom: Pixels) {
        let outer = self.left;
        let width = self.width();
        self.left += self.em(SIDE);
        let base = self.code_base();
        let line_height = self.code_line_height();
        let tokens = highlight(self.block);
        let muted = Base {
            color: self.setting.style.muted,
            ..self.code_base()
        };
        let mut y = top;
        let mut widest = px(0.);
        for (index, (line, part)) in parts.iter().enumerate() {
            match part {
                Part::Fence if self.reveal.is_inside() => {
                    let (y, height) = if index == 0 {
                        (px(0.), top)
                    } else {
                        (y, bottom)
                    };
                    let size = self.add_source_line(line, y, &muted, height, true);
                    widest = widest.max(size.width);
                }
                // A click on the language puts the insertion point into the first line.
                Part::Fence if index == 0 => self.add_empty_box(line, px(0.), &muted, top),
                Part::Fence => {}
                Part::Code(code) => {
                    let advance = self.add_code_line(index, line, code, y, &base, &tokens);
                    widest = widest.max(advance);
                    y += line_height;
                }
            }
        }
        self.layout.height = y + bottom;
        let bounds = Bounds::new(point(outer, px(0.)), size(width, self.layout.height));
        let shape = Shape::Fill {
            bounds,
            color: self.setting.style.code_background,
            radius: RADIUS,
        };
        self.layout.shapes.insert(0, shape);
        self.layout.wide = Some(Wide {
            bounds,
            content: widest + self.em(SIDE) * 2.,
        });
        self.left = outer;
    }

    /// Adds a line that does not wrap, and returns its width.
    fn add_code_line(
        &mut self,
        index: usize,
        line: &Range<usize>,
        code: &Range<usize>,
        top: Pixels,
        base: &Base,
        tokens: &[Token],
    ) -> Pixels {
        let line_height = self.code_line_height();
        if self.reveal.is_line_visible(index) {
            self.add_marks(line.start..code.start, top, base, line_height);
        }
        let style = self.setting.style;
        let look = self.look(base);
        let colored = |color: Hsla| Look {
            color,
            ..look.clone()
        };
        let mut code_line = CodeLine {
            text: &self.block.source[code.clone()],
            start: code.start,
            position: code.start,
            column: 0,
            pieces: Vec::new(),
        };
        let first = tokens.partition_point(|token| token.range.end <= code.start);
        for token in &tokens[first..] {
            if token.range.start >= code.end {
                break;
            }
            code_line.push(token.range.start.max(code.start), &look);
            code_line.push(
                token.range.end.min(code.end),
                &colored(style.token(token.kind)),
            );
        }
        code_line.push(code.end, &look);
        let lines = self.lines(base, line_height, None);
        let paragraph = Paragraph::new(code_line.pieces, &lines, self.window);
        let advance = paragraph.advance();
        self.layout.boxes.push(TextBox {
            origin: point(self.left, top),
            paragraph,
            source: code.clone(),
            presentation: self.block.present(code.clone(), true),
            area: None,
            is_wide: true,
        });
        advance
    }
}

/// A line of code that becomes pieces.
struct CodeLine<'a> {
    text: &'a str,
    /// The start of the line in the block.
    start: usize,
    /// The end of the last piece in the block.
    position: usize,
    /// The characters before the position. Tabs end at a multiple of [`TAB_WIDTH`].
    column: usize,
    pieces: Vec<Piece>,
}

impl CodeLine<'_> {
    /// Adds the text up to `end`, a position in the block.
    fn push(&mut self, end: usize, look: &Look) {
        while self.position < end {
            let start = self.position - self.start;
            let text = &self.text[start..end - self.start];
            let (text, length, is_tab) = match text.find('\t') {
                Some(0) => {
                    let spaces = TAB_WIDTH - self.column % TAB_WIDTH;
                    (" ".repeat(spaces), 1, true)
                }
                tab => {
                    let text = &text[..tab.unwrap_or(text.len())];
                    (text.to_owned(), text.len(), false)
                }
            };
            self.column += text.chars().count();
            self.pieces.push(Piece {
                text: text.into(),
                visible: start..start + length,
                is_atomic: is_tab,
                look: look.clone(),
            });
            self.position += length;
        }
    }
}
