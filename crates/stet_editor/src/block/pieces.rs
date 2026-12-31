//! The lines of formatted text.

use std::ops::Range;

use gpui_kit::{
    Bounds, Font, FontStyle, FontWeight, Hsla, Pixels, Point, SharedString, Size, font, point, px,
    size,
};
use stet_core::markdown::{
    BlockKind, CalloutTitle, Container, Item, Presentation, Style as Format,
};

use super::{
    BLANK_LINE, BULLET, Builder, CHECKBOX, HEADING_LINE, HEADING_SIZES, HEADING_SPACE,
    HEADING_UNDERLINE, INLINE_CODE, MARKER_GAP, SMALL, Shape, Target, TextBox,
};
use crate::{
    icon::Icon,
    paragraph::{Lines, Look, Paragraph, Piece, baseline},
};

/// The spaces of a tab character.
const TAB: &str = "    ";
/// The smallest side of the area that reacts to a click.
const CLICK_AREA: Pixels = px(24.);
/// The distance that lifts the number of a footnote, in relation to the text.
const FOOTNOTE_RISE: f32 = 0.35;
/// The heights of the capital letters and of the small letters in relation to the text.
pub(super) const CAPITAL: f32 = 0.7;
pub(super) const SMALL_LETTER: f32 = 0.52;
/// The opacity of the line below a link in relation to its text.
const LINK_LINE: f32 = 0.35;

/// The look of the text without a format.
#[derive(Clone, Debug)]
pub(super) struct Base {
    pub size: Pixels,
    pub color: Hsla,
    pub weight: FontWeight,
    pub is_code: bool,
}

impl Builder<'_> {
    pub(super) fn base(&self) -> Base {
        Base {
            size: self.setting.style.text_size,
            color: self.setting.style.text,
            weight: FontWeight::NORMAL,
            is_code: false,
        }
    }

    pub(super) fn font_of(&self, base: &Base) -> Font {
        let style = self.setting.style;
        let family = if base.is_code {
            &style.code_font
        } else {
            &style.font
        };
        Font {
            weight: base.weight,
            ..font(family.clone())
        }
    }

    pub(super) fn look(&self, base: &Base) -> Look {
        Look {
            font: self.font_of(base),
            size: base.size,
            color: base.color,
            rise: px(0.),
            underline: None,
            is_struck: false,
            background: None,
            has_dots: false,
        }
    }

    pub(super) fn lines(&self, base: &Base, height: Pixels, width: Option<Pixels>) -> Lines {
        Lines {
            font: self.font_of(base),
            size: base.size,
            height,
            width,
            align: 0.,
        }
    }

    /// Returns the pieces of a part of the block.
    pub(super) fn pieces(&self, presentation: &Presentation, base: &Base) -> Vec<Piece> {
        let style = self.setting.style;
        let mut pieces = Vec::new();
        for run in &presentation.runs {
            let mut look = self.look(base);
            let format = run.style;
            if format.is_strong {
                look.font.weight = FontWeight::BOLD;
            }
            if format.is_emphasized {
                look.font.style = FontStyle::Italic;
                look.has_dots = !format.is_mark;
            }
            if format.is_code || format.is_html {
                look.font.family = style.code_font.clone();
                look.size = base.size * INLINE_CODE;
            }
            look.is_struck = format.is_struck && !format.is_mark;
            look.background = format.is_code.then_some(style.code_background);
            let link = format.link.map(|index| &self.block.spans[index].style);
            match link {
                _ if format.is_mark || format.is_html => {}
                Some(Format::Link(_)) => {
                    look.color = style.link;
                    look.underline = Some(style.link.opacity(LINK_LINE));
                }
                Some(Format::FootnoteReference) => {
                    look.color = style.link;
                    look.size = base.size * SMALL;
                    look.rise = base.size * FOOTNOTE_RISE;
                }
                _ => {}
            }
            if format.is_mark || format.is_html {
                look.color = style.muted;
            }
            let text = &presentation.text[run.range.clone()];
            push_text(text, run.range.start, &look, &mut pieces);
        }
        pieces
    }

    /// Returns the position after the marks at the start of a line.
    pub(super) fn content_start(&self, line: &Range<usize>) -> usize {
        // The mark `[!NOTE]` is the content of its line, also with a title after it.
        let title = match &self.block.kind {
            BlockKind::CalloutTitle(title) => Some(title.text.start),
            _ => None,
        };
        let marks = self.block.marks.iter();
        let marks = marks.filter(|mark| title.is_none_or(|title| mark.end != title));
        marks.fold(line.start, |start, mark| {
            if line.start <= mark.start && mark.start <= start && start < mark.end {
                mark.end.min(line.end)
            } else {
                start
            }
        })
    }

    /// Adds a line, and returns its height. A line with visible marks has the marks at its
    /// start in the margin, so the text stays at its place.
    ///
    /// `notes` has the texts that the finished form shows after the images without a
    /// picture, with their positions in the block.
    pub(super) fn add_line(
        &mut self,
        index: usize,
        line: &Range<usize>,
        top: Pixels,
        base: &Base,
        line_height: Pixels,
        notes: &[(usize, String)],
    ) -> Pixels {
        let is_visible = self.reveal.is_line_visible(index);
        let mut left = self.left;
        let mut source = line.clone();
        if is_visible {
            source.start = self.content_start(line);
            left = self.add_marks(line.start..source.start, top, base, line_height);
        }
        let presentation = self.block.present(source.clone(), is_visible);
        let mut pieces = self.pieces(&presentation, base);
        if !is_visible {
            for (position, note) in notes.iter().rev() {
                let look = self.look(&Base {
                    size: base.size * SMALL,
                    color: self.setting.style.muted,
                    ..base.clone()
                });
                insert_note(note, presentation.to_visible(*position), look, &mut pieces);
            }
        }
        let width = (self.setting.width - left).max(px(1.));
        let lines = self.lines(base, line_height, Some(width));
        let paragraph = Paragraph::new(pieces, &lines, self.window);
        let height = paragraph.height();
        self.layout.boxes.push(TextBox {
            origin: point(left, top),
            paragraph,
            source,
            presentation,
            area: None,
            is_wide: false,
        });
        height
    }

    /// Adds the marks before a line at the left side of its text. Returns the left side
    /// of the text, which moves only when the margin is too narrow.
    pub(super) fn add_marks(
        &mut self,
        marks: Range<usize>,
        top: Pixels,
        base: &Base,
        line_height: Pixels,
    ) -> Pixels {
        if marks.is_empty() {
            return self.left;
        }
        let presentation = self.block.present(marks.clone(), true);
        let base = Base {
            color: self.setting.style.muted,
            ..base.clone()
        };
        let mut pieces = Vec::new();
        push_text(&presentation.text, 0, &self.look(&base), &mut pieces);
        let lines = self.lines(&base, line_height, None);
        let paragraph = Paragraph::new(pieces, &lines, self.window);
        let advance = paragraph.advance();
        let left = (self.left - advance).max(-self.setting.margin);
        self.layout.boxes.push(TextBox {
            origin: point(left, top),
            paragraph,
            source: marks,
            presentation,
            area: None,
            is_wide: false,
        });
        left + advance
    }

    /// Adds text that is not a part of the document, and returns its width.
    pub(super) fn add_label(
        &mut self,
        text: impl Into<SharedString>,
        base: &Base,
        line_height: Pixels,
        place: impl FnOnce(Pixels) -> Point<Pixels>,
    ) -> Pixels {
        let piece = Piece {
            text: text.into(),
            visible: 0..0,
            is_atomic: false,
            look: self.look(base),
        };
        let lines = self.lines(base, line_height, None);
        let paragraph = Paragraph::new(vec![piece], &lines, self.window);
        let width = paragraph.advance();
        self.layout.labels.push((place(width), paragraph));
        width
    }

    pub(super) fn paragraph(&mut self) {
        let base = self.text_base();
        let line_height = self.line_height();
        let mut top = px(0.);
        for (index, line) in self.block.lines().iter().enumerate() {
            if !self.reveal.is_line_visible(index) {
                self.add_markers(line, top);
            }
            top += self.add_line_with_images(index, line, top, &base, line_height);
        }
        self.layout.height = top;
    }

    /// Returns the look of a paragraph. A quote has a lighter color.
    fn text_base(&self) -> Base {
        let is_quote = self
            .block
            .containers
            .iter()
            .any(|container| matches!(container, Container::Quote { callout: None }));
        let is_definition = matches!(self.block.kind, BlockKind::Definition(_));
        let mut base = self.base();
        if is_quote || is_definition {
            base.color = self.setting.style.muted;
        }
        base
    }

    pub(super) fn heading(&mut self, level: usize) {
        let factor = HEADING_SIZES[level.clamp(1, 6) - 1];
        let base = Base {
            size: self.em(factor),
            weight: FontWeight::BOLD,
            color: if level == 6 {
                self.setting.style.muted
            } else {
                self.setting.style.text
            },
            ..self.base()
        };
        let line_height = self.em(factor * HEADING_LINE);
        let mut top = self.em(HEADING_SPACE[level.clamp(1, 6) - 1]);
        for (index, line) in self.block.lines().iter().enumerate() {
            if !self.reveal.is_line_visible(index) {
                self.add_markers(line, top);
            }
            if self.block.is_mark_line(line) {
                let height = self.em(HEADING_UNDERLINE);
                if self.reveal.is_inside() {
                    self.add_source_line(line, top, &self.small_base(), height, false);
                }
                top += height;
            } else {
                top += self.add_line(index, line, top, &base, line_height, &[]);
            }
        }
        self.layout.height = top;
    }

    /// Returns the look of a caption.
    pub(super) fn small_base(&self) -> Base {
        Base {
            size: self.em(SMALL),
            color: self.setting.style.muted,
            ..self.base()
        }
    }

    /// Adds the notation of a line in the color of the marks. Returns the size of the
    /// text. A wide line does not wrap, and the user can scroll it to the side.
    pub(super) fn add_source_line(
        &mut self,
        line: &Range<usize>,
        top: Pixels,
        base: &Base,
        line_height: Pixels,
        is_wide: bool,
    ) -> Size<Pixels> {
        let start = self.content_start(line);
        // The whole line can be a mark. Only the marks of the containers are in the margin.
        let start = if start == line.end { line.start } else { start };
        let left = self.add_marks(line.start..start, top, base, line_height);
        let presentation = self.block.present(start..line.end, true);
        let mut pieces = Vec::new();
        push_text(&presentation.text, 0, &self.look(base), &mut pieces);
        let width = (self.setting.width - left).max(px(1.));
        let lines = self.lines(base, line_height, (!is_wide).then_some(width));
        let paragraph = Paragraph::new(pieces, &lines, self.window);
        let size = size(paragraph.advance(), paragraph.height());
        self.layout.boxes.push(TextBox {
            origin: point(left, top),
            paragraph,
            source: start..line.end,
            presentation,
            area: None,
            is_wide,
        });
        size
    }

    pub(super) fn blank(&mut self) {
        let base = self.base();
        let height = self.em(self.setting.style.line_height * BLANK_LINE);
        for (index, line) in self.block.lines().iter().enumerate() {
            self.add_line(index, line, px(0.), &base, height, &[]);
        }
        self.layout.height = height;
    }

    pub(super) fn rule(&mut self) {
        let height = self.line_height();
        let base = Base {
            color: self.setting.style.muted,
            ..self.base()
        };
        let lines = self.block.lines();
        for line in &lines {
            if self.reveal.is_inside() {
                self.add_source_line(line, px(0.), &base, height, false);
                continue;
            }
            self.add_markers(line, px(0.));
            let y = (height / 2.).floor();
            let bounds = Bounds::new(point(self.left, y), size(self.width(), px(1.)));
            let color = self.setting.style.border;
            self.layout.fill(bounds, color, px(0.));
            // The box gives the hidden notation a place for the insertion point.
            self.add_empty_box(line, px(0.), &base, height);
        }
        self.layout.height = height;
    }

    /// Adds a box without text for a line that has another form.
    pub(super) fn add_empty_box(
        &mut self,
        line: &Range<usize>,
        top: Pixels,
        base: &Base,
        line_height: Pixels,
    ) {
        let lines = self.lines(base, line_height, None);
        self.layout.boxes.push(TextBox {
            origin: point(self.left, top),
            paragraph: Paragraph::new(Vec::new(), &lines, self.window),
            source: line.clone(),
            presentation: self.block.present(line.start..line.start, false),
            area: None,
            is_wide: false,
        });
    }

    pub(super) fn callout_title(&mut self, title: &CalloutTitle) {
        let height = self.line_height();
        let lines = self.block.lines();
        let line = &lines[0];
        let base = Base {
            weight: FontWeight::SEMIBOLD,
            color: self.setting.style.callout(title.callout),
            ..self.base()
        };
        self.layout.height = height;
        if self.reveal.is_inside() && !title.text.is_empty() {
            self.layout.height = self.add_line(0, line, px(0.), &base, height, &[]);
            return;
        }
        if self.reveal.is_inside() {
            let base = Base {
                color: self.setting.style.muted,
                ..self.base()
            };
            self.add_source_line(line, px(0.), &base, height, false);
            return;
        }
        self.add_markers(line, px(0.));
        let side = self.em(1.125);
        let center = self.center(&base, height, CAPITAL);
        let bounds = Bounds::new(
            point(self.left, (center - side / 2.).round()),
            size(side, side),
        );
        self.layout.shapes.push(Shape::Icon {
            bounds,
            icon: Icon::from(title.callout),
            color: base.color,
        });
        let left = self.left + side + self.em(0.375);
        if title.text.is_empty() {
            self.add_label(title.name.clone(), &base, height, |_| point(left, px(0.)));
            self.add_empty_box(line, px(0.), &base, height);
        } else {
            let before = std::mem::replace(&mut self.left, left);
            self.layout.height = self.add_line(0, line, px(0.), &base, height, &[]);
            self.left = before;
        }
    }

    pub(super) fn html(&mut self) {
        let base = Base {
            size: self.code_size(),
            color: self.setting.style.muted,
            is_code: true,
            ..self.base()
        };
        let line_height = self.code_line_height();
        let mut top = px(0.);
        for (index, line) in self.block.lines().iter().enumerate() {
            if !self.reveal.is_line_visible(index) {
                self.add_markers(line, top);
            }
            top += self.add_line(index, line, top, &base, line_height, &[]);
        }
        self.layout.height = top;
    }

    /// Adds the bullets, the numbers, the checkboxes, and the labels that start in a line.
    pub(super) fn add_markers(&mut self, line: &Range<usize>, top: Pixels) {
        let mut right = px(0.);
        let mut depth = 0;
        for container in &self.block.containers {
            right += self.indent_of(container);
            let end = right - self.em(MARKER_GAP);
            let starts_here = |marker: &Option<Range<usize>>| {
                marker
                    .as_ref()
                    .is_some_and(|marker| line.start <= marker.start && marker.start <= line.end)
            };
            match container {
                Container::Item(item) => {
                    depth += usize::from(item.number.is_none());
                    if starts_here(&item.marker) {
                        self.add_item_marker(item, depth, end, top);
                    }
                }
                Container::Footnote { label, marker } if starts_here(marker) => {
                    let base = self.small_base();
                    let height = self.line_height();
                    self.add_label(label.clone(), &base, height, |width| {
                        point(end - width, top)
                    });
                }
                _ => {}
            }
        }
    }

    /// Returns the distance from the top of a line of text to the center of its letters.
    /// `letters` is the height of the letters in relation to the text.
    pub(super) fn center(&self, base: &Base, line_height: Pixels, letters: f32) -> Pixels {
        let baseline = baseline(&self.font_of(base), base.size, line_height, self.window);
        baseline - base.size * letters / 2.
    }

    fn add_item_marker(&mut self, item: &Item, depth: usize, end: Pixels, top: Pixels) {
        let style = self.setting.style;
        let height = self.line_height();
        let base = self.base();
        let centers = [CAPITAL, SMALL_LETTER].map(|letters| self.center(&base, height, letters));
        let centered = |side: Pixels, right: Pixels, center: Pixels| {
            let y = top + (center - side / 2.).round();
            Bounds::new(point(right - side, y), size(side, side))
        };
        if let Some(is_done) = item.task {
            let side = self.em(CHECKBOX);
            let bounds = centered(side, end + self.em(0.0625), centers[0]);
            let radius = (side / 4.).round();
            if is_done {
                self.layout.fill(bounds, style.link, radius);
                self.layout.shapes.push(Shape::Icon {
                    bounds: bounds.dilate(-px(2.)),
                    icon: Icon::Check,
                    color: style.background,
                });
            } else {
                self.layout.shapes.push(Shape::Outline {
                    bounds,
                    color: style.muted,
                    radius,
                });
            }
            let area = bounds.dilate((CLICK_AREA - side) / 2.);
            self.layout.targets.push((area, Target::Checkbox));
        } else if let Some(number) = item.number {
            let base = Base {
                color: style.muted,
                ..self.base()
            };
            let right = end + self.em(0.125);
            self.add_label(format!("{number}."), &base, height, |width| {
                point(right - width, top)
            });
        } else {
            let side = self.em(BULLET);
            // The center of a bullet is at the same distance from the text at each depth.
            let bounds = centered(side, end - self.em(0.0625), centers[1]);
            match depth {
                1 => self.layout.fill(bounds, style.muted, side / 2.),
                2 => self.layout.shapes.push(Shape::Outline {
                    bounds,
                    color: style.muted,
                    radius: side / 2.,
                }),
                _ => self
                    .layout
                    .fill(bounds.dilate(-px(0.5)), style.muted, px(0.)),
            }
        }
    }
}

/// Adds text. A tab becomes one unit with a constant width.
pub(super) fn push_text(text: &str, start: usize, look: &Look, pieces: &mut Vec<Piece>) {
    let mut position = 0;
    for (index, _) in text.match_indices('\t').chain([(text.len(), "")]) {
        if position < index {
            pieces.push(Piece {
                text: text[position..index].to_owned().into(),
                visible: start + position..start + index,
                is_atomic: false,
                look: look.clone(),
            });
        }
        if index < text.len() {
            pieces.push(Piece {
                text: TAB.into(),
                visible: start + index..start + index + 1,
                is_atomic: true,
                look: look.clone(),
            });
        }
        position = index + 1;
    }
}

/// Adds a text that is not a part of the document at a position of the visible text.
pub(super) fn insert_note(text: &str, position: usize, look: Look, pieces: &mut Vec<Piece>) {
    let index = pieces.partition_point(|piece| piece.visible.end <= position);
    let note = Piece {
        text: text.to_owned().into(),
        visible: position..position,
        is_atomic: false,
        look,
    };
    if let Some(piece) = pieces.get_mut(index)
        && piece.visible.start < position
    {
        let middle = position - piece.visible.start;
        let rest = Piece {
            text: piece.text[middle..].to_owned().into(),
            visible: position..piece.visible.end,
            ..piece.clone()
        };
        piece.text = piece.text[..middle].to_owned().into();
        piece.visible.end = position;
        pieces.insert(index + 1, rest);
        pieces.insert(index + 1, note);
    } else {
        pieces.insert(index, note);
    }
}
