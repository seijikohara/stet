//! Text with several formats, broken into rows.
//!
//! The text system of GPUI gives one size to a whole text. A [`Paragraph`] shapes each
//! piece on its own, so that code and footnotes can have another size, and then breaks
//! the pieces together.

use std::{ops::Range, sync::Arc};

use gpui_kit::{
    Bounds, Font, FontId, GlyphId, Hsla, LineLayout, Pixels, Point, SharedString, TextRun,
    UnderlineStyle, Window, WindowTextSystem, fill, point, px, size,
};
use icu_segmenter::LineSegmenter;
use unicode_segmentation::UnicodeSegmentation as _;

/// The size of the dots above emphasized Japanese text in relation to the text.
const EMPHASIS_DOT: f32 = 0.16;
/// The distance from the baseline to the top of the dots in relation to the text.
const EMPHASIS_DOT_HEIGHT: f32 = 1.16;
/// The distance from the baseline to the line below a link in relation to the text.
const UNDERLINE_DEPTH: f32 = 0.16;
/// The distance from the baseline to the line through struck text in relation to the
/// text. The line crosses the middle of the small letters.
const STRIKE_HEIGHT: f32 = 0.27;
/// The distance from the baseline to the top of the area behind code, and the height of
/// the area, in relation to the text.
const BACKGROUND_TOP: f32 = 1.02;
const BACKGROUND_HEIGHT: f32 = 1.38;

/// The font, the size, and the decorations of a piece.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub font: Font,
    pub size: Pixels,
    pub color: Hsla,
    /// The distance that lifts a footnote number above the baseline.
    pub rise: Pixels,
    /// The color of a line below the text.
    pub underline: Option<Hsla>,
    /// Whether a line crosses the text.
    pub is_struck: bool,
    /// The color of the area behind the text.
    pub background: Option<Hsla>,
    /// Whether Japanese characters get dots above them. Their fonts have no italic form.
    pub has_dots: bool,
}

/// Text with one look.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    /// The text without line breaks.
    pub text: SharedString,
    /// The bytes that the piece represents. The range of an added text is empty.
    pub visible: Range<usize>,
    /// Whether the piece is one unit for the insertion point, such as a tab.
    pub is_atomic: bool,
    pub look: Look,
}

/// A piece after the shaping.
#[derive(Debug)]
struct Shaped {
    layout: Arc<LineLayout>,
    /// The bytes of the layout that belong to the piece. The other bytes are the
    /// characters beside the piece.
    shown: Range<usize>,
    /// The start in the joined text of all pieces.
    start: usize,
    /// The left side of the layout in the line before the wrapping.
    x: Pixels,
    look: Look,
}

/// A character as the reader sees it.
#[derive(Clone, Debug)]
struct Cluster {
    /// The start in the joined text of all pieces.
    text: usize,
    visible: Range<usize>,
    /// The left side in the line before the wrapping.
    x: Pixels,
    width: Pixels,
    is_space: bool,
    /// Whether the character is Chinese or Japanese.
    is_ideograph: bool,
}

/// A line of the wrapped text.
#[derive(Clone, Debug)]
struct Row {
    clusters: Range<usize>,
    /// The start in the joined text of all pieces.
    text: Range<usize>,
    visible: Range<usize>,
    /// The position in the line before the wrapping that is at the left side of the
    /// paragraph.
    x: Pixels,
    /// The width without the white space at the end.
    width: Pixels,
}

/// A position in a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    /// The byte of the visible text.
    pub index: usize,
    /// Whether the position is at the end of a row, and not at the start of the next
    /// one. Both have the same index.
    pub is_row_end: bool,
}

/// Text that is ready to paint.
#[derive(Debug)]
pub(crate) struct Paragraph {
    pieces: Vec<Shaped>,
    clusters: Vec<Cluster>,
    rows: Vec<Row>,
    size: Pixels,
    line_height: Pixels,
    /// The distance from the top of a row to the baseline.
    baseline: Pixels,
    /// The width that the rows have to keep.
    limit: Option<Pixels>,
}

/// The metrics that all rows of a paragraph share.
#[derive(Clone, Debug)]
pub(crate) struct Lines {
    /// The font that positions the baseline.
    pub font: Font,
    pub size: Pixels,
    pub height: Pixels,
    /// The width for the wrapping. Without a width, the text has one row.
    pub width: Option<Pixels>,
    /// The part of the free space that is at the left side of a row.
    pub align: f32,
}

/// Returns the distance from the top of a row to the baseline of its text. The spaces
/// above and below the letters are equal.
///
/// `WindowTextSystem::baseline_offset` needs a positive descent. The metrics of a font on
/// macOS have a negative one, so its result is too low by the descent.
pub(crate) fn baseline(font: &Font, size: Pixels, height: Pixels, window: &Window) -> Pixels {
    let system = window.text_system();
    let font = system.resolve_font(font);
    let ascent = system.ascent(font, size);
    let descent = system.descent(font, size).abs();
    (height - ascent - descent) / 2. + ascent
}

impl Paragraph {
    pub(crate) fn new(pieces: Vec<Piece>, lines: &Lines, window: &Window) -> Self {
        let system = window.text_system();
        let mut text = String::new();
        let mut x = px(0.);
        let mut clusters = Vec::new();
        let mut shaped = Vec::with_capacity(pieces.len());
        let mut end = 0;
        let mut previous = None;
        let mut pieces = pieces.into_iter().peekable();
        while let Some(piece) = pieces.next() {
            let next = pieces.peek().and_then(|next| next.text.chars().next());
            let (layout, shown, sides) = shape(&piece, previous, next, system);
            previous = piece.text.chars().next_back();
            let new = Shaped {
                start: text.len(),
                x: x - sides.start,
                look: piece.look.clone(),
                layout,
                shown,
            };
            x += sides.end - sides.start;
            push_clusters(&piece, &new, x, &mut clusters);
            end = piece.visible.end;
            shaped.push(new);
            text.push_str(&piece.text);
        }
        let mut rows = rows(&text, &clusters, lines.width, end);
        if let Some(width) = lines.width.filter(|_| lines.align > 0.) {
            for row in &mut rows {
                row.x -= ((width - row.width) * lines.align).max(px(0.)).floor();
            }
        }
        let baseline = baseline(&lines.font, lines.size, lines.height, window);
        Self {
            pieces: shaped,
            clusters,
            rows,
            size: lines.size,
            line_height: lines.height,
            baseline,
            limit: lines.width,
        }
    }

    pub(crate) fn height(&self) -> Pixels {
        self.line_height * self.rows.len()
    }

    pub(crate) fn line_height(&self) -> Pixels {
        self.line_height
    }

    /// Returns the size of the letters without a format.
    pub(crate) fn letter_size(&self) -> Pixels {
        self.size
    }

    /// Returns the distance from the top of a row to the baseline.
    pub(crate) fn baseline(&self) -> Pixels {
        self.baseline
    }

    /// Returns the width of the widest row, with the white space at its end.
    pub(crate) fn advance(&self) -> Pixels {
        let right = |row: &Row| {
            let last = self.clusters[row.clusters.clone()].last();
            last.map_or(px(0.), |last| last.x + last.width - row.x)
        };
        self.rows.iter().map(right).fold(px(0.), Pixels::max)
    }

    pub(crate) fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Returns the position of the insertion point: its row, and its distance from the
    /// left side.
    pub(crate) fn caret(&self, place: Place) -> (usize, Pixels) {
        let row = self.row_at(place);
        let Row { clusters, x, .. } = &self.rows[row];
        let clusters = &self.clusters[clusters.clone()];
        let next = clusters
            .iter()
            .find(|cluster| cluster.visible.start >= place.index);
        let position = match (next, clusters.last()) {
            (Some(next), _) => next.x,
            (None, Some(last)) => last.x + last.width,
            (None, None) => *x,
        };
        (row, position - *x)
    }

    fn row_at(&self, place: Place) -> usize {
        let after = self
            .rows
            .partition_point(|row| row.visible.start <= place.index);
        let row = after.saturating_sub(1);
        if place.is_row_end && row > 0 && self.rows[row].visible.start == place.index {
            row - 1
        } else {
            row
        }
    }

    /// Returns the start and the end of a row.
    pub(crate) fn row_ends(&self, row: usize) -> (Place, Place) {
        let visible = &self.rows[row].visible;
        let start = Place {
            index: visible.start,
            is_row_end: false,
        };
        let end = Place {
            index: visible.end,
            is_row_end: row + 1 < self.rows.len(),
        };
        (start, end)
    }

    /// Returns the position between two characters that is nearest to a point.
    pub(crate) fn nearest(&self, position: Point<Pixels>) -> Place {
        let row = (position.y / self.line_height).floor().max(0.) as usize;
        self.nearest_in_row(row.min(self.rows.len() - 1), position.x)
    }

    /// Returns the position in a row that is nearest to a distance from its left side.
    pub(crate) fn nearest_in_row(&self, row: usize, x: Pixels) -> Place {
        let (_, end) = self.row_ends(row);
        let Row {
            clusters, x: left, ..
        } = &self.rows[row];
        let x = x + *left;
        let hit = self.clusters[clusters.clone()]
            .iter()
            .find(|cluster| x < cluster.x + cluster.width / 2.);
        hit.map_or(end, |cluster| Place {
            index: cluster.visible.start,
            is_row_end: false,
        })
    }

    /// Returns the visible byte of the character below a point.
    pub(crate) fn character_at(&self, position: Point<Pixels>) -> Option<usize> {
        if position.y < px(0.) || position.x < px(0.) {
            return None;
        }
        let row = self.rows.get((position.y / self.line_height) as usize)?;
        let x = position.x + row.x;
        self.clusters[row.clusters.clone()]
            .iter()
            .find(|cluster| cluster.x <= x && x < cluster.x + cluster.width)
            .map(|cluster| cluster.visible.start)
    }

    /// Returns the areas of a range, one for each row, and the width of each area without
    /// the white space at the end of the row.
    pub(crate) fn areas(&self, range: &Range<usize>) -> Vec<(Bounds<Pixels>, Pixels)> {
        let mut areas = Vec::new();
        for (index, row) in self.rows.iter().enumerate() {
            if row.visible.start >= range.end || row.visible.end <= range.start {
                continue;
            }
            let clusters = self.clusters[row.clusters.clone()]
                .iter()
                .filter(|cluster| {
                    cluster.visible.start < range.end && range.start < cluster.visible.end
                });
            let (left, right) = clusters.fold((Pixels::MAX, px(0.)), |(left, right), cluster| {
                let start = cluster.x - row.x;
                (left.min(start), right.max(start + cluster.width))
            });
            // White space at the end of a row can be outside the column.
            let right = self.limit.map_or(right, |limit| right.min(limit));
            if left < right {
                let origin = point(left, self.line_height * index);
                let bounds = Bounds::new(origin, size(right - left, self.line_height));
                areas.push((bounds, right.min(row.width) - left));
            }
        }
        areas
    }

    /// Returns the areas behind the pieces with a background.
    pub(crate) fn backgrounds(&self) -> Vec<(Bounds<Pixels>, Hsla)> {
        let mut backgrounds = Vec::new();
        for (index, piece) in self.pieces.iter().enumerate() {
            if let Some(color) = piece.look.background {
                let areas = self.areas_of_text(piece.start..self.text_end(index));
                let top = self.baseline - self.size * BACKGROUND_TOP;
                let height = self.size * BACKGROUND_HEIGHT;
                backgrounds.extend(areas.into_iter().map(|area| {
                    let origin = area.origin + point(px(0.), top);
                    (Bounds::new(origin, size(area.size.width, height)), color)
                }));
            }
        }
        backgrounds
    }

    /// Returns the areas of a part of the joined text. White space at the end of a row
    /// has no area.
    fn areas_of_text(&self, text: Range<usize>) -> Vec<Bounds<Pixels>> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let clusters = &self.clusters[row.clusters.clone()];
                let mut parts = clusters
                    .iter()
                    .filter(|cluster| text.contains(&cluster.text));
                let first = parts.next()?;
                let last = parts.next_back().unwrap_or(first);
                let origin = point(first.x - row.x, self.line_height * index);
                let right = (last.x + last.width).min(row.x + row.width);
                let width = right - first.x;
                (width > px(0.)).then(|| Bounds::new(origin, size(width, self.line_height)))
            })
            .collect()
    }
}

/// The font of a glyph with its place in the window.
struct Ink {
    font: FontId,
    size: Pixels,
    color: Hsla,
}

impl Paragraph {
    /// Paints the text. `opacity` is below 1 for the text that the focus mode dims.
    pub(crate) fn paint(&self, origin: Point<Pixels>, opacity: f32, window: &mut Window) {
        let mask = window.content_mask().bounds;
        for piece in &self.pieces {
            for run in &piece.layout.runs {
                let ink = Ink {
                    font: run.font_id,
                    size: piece.look.size,
                    color: piece.look.color.opacity(opacity),
                };
                let glyphs = run.glyphs.iter();
                for glyph in glyphs.filter(|glyph| piece.shown.contains(&glyph.index)) {
                    let text = piece.start + glyph.index - piece.shown.start;
                    let index = self.rows.partition_point(|row| row.text.start <= text);
                    let Some(row) = self.rows.get(index.saturating_sub(1)) else {
                        continue;
                    };
                    let top = origin.y + self.line_height * index.saturating_sub(1);
                    if top > mask.bottom() || top + self.line_height < mask.top() {
                        continue;
                    }
                    let x = origin.x + piece.x + glyph.position.x - row.x;
                    let y = top + self.baseline + glyph.position.y - piece.look.rise;
                    ink.paint(point(x, y), glyph.id, glyph.is_emoji, window);
                }
            }
        }
        self.paint_lines(origin, opacity, window);
        self.paint_dots(origin, opacity, window);
    }

    /// Paints the dots above emphasized Japanese text.
    fn paint_dots(&self, origin: Point<Pixels>, opacity: f32, window: &mut Window) {
        for (index, piece) in self.pieces.iter().enumerate() {
            if !piece.look.has_dots {
                continue;
            }
            let text = piece.start..self.text_end(index);
            let side = (piece.look.size * EMPHASIS_DOT).max(px(1.));
            let color = piece.look.color.opacity(opacity);
            for (index, row) in self.rows.iter().enumerate() {
                let top = self.line_height * index + self.baseline
                    - piece.look.size * EMPHASIS_DOT_HEIGHT;
                let clusters = self.clusters[row.clusters.clone()].iter();
                for cluster in
                    clusters.filter(|cluster| cluster.is_ideograph && text.contains(&cluster.text))
                {
                    let left = cluster.x - row.x + (cluster.width - side) / 2.;
                    let bounds = Bounds::new(origin + point(left, top), size(side, side));
                    window.paint_quad(fill(bounds, color).corner_radii(side / 2.));
                }
            }
        }
    }

    /// Returns the end of a piece in the joined text.
    fn text_end(&self, index: usize) -> usize {
        self.pieces
            .get(index + 1)
            .map_or(usize::MAX, |next| next.start)
    }

    /// Paints the underlines of the links and the lines through struck text.
    fn paint_lines(&self, origin: Point<Pixels>, opacity: f32, window: &mut Window) {
        for (index, piece) in self.pieces.iter().enumerate() {
            let end = self.text_end(index);
            let look = &piece.look;
            let below = look
                .underline
                .map(|color| (look.size * UNDERLINE_DEPTH, color));
            let through = look
                .is_struck
                .then_some((look.size * -STRIKE_HEIGHT, look.color));
            for (offset, color) in below.into_iter().chain(through) {
                for area in self.areas_of_text(piece.start..end) {
                    let y = area.top() + self.baseline + offset;
                    window.paint_underline(
                        origin + point(area.left(), y),
                        area.size.width,
                        &UnderlineStyle {
                            thickness: px(1.),
                            color: Some(color.opacity(opacity)),
                            wavy: false,
                        },
                    );
                }
            }
        }
    }
}

impl Ink {
    fn paint(&self, origin: Point<Pixels>, glyph: GlyphId, is_emoji: bool, window: &mut Window) {
        let result = if is_emoji {
            window.paint_emoji(origin, self.font, glyph, self.size)
        } else {
            window.paint_glyph(origin, self.font, glyph, self.size, self.color)
        };
        if let Err(error) = result {
            log::error!("Failed to paint a character: {error}");
        }
    }
}

/// Returns whether a character is kana or a Chinese character.
fn is_ideograph(character: char) -> bool {
    matches!(character, '\u{3041}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
}

/// Returns whether the width of a character depends on the characters beside it. The
/// font of macOS removes the empty half of these characters at the ends of a line.
fn is_flexible(character: char) -> bool {
    matches!(character, '\u{3001}'..='\u{3002}' | '\u{3008}'..='\u{3011}' | '\u{3014}'..='\u{301B}')
        || matches!(
            character,
            '！' | '（' | '）' | '，' | '．' | '：' | '；' | '？' | '［' | '］' | '｛' | '｝'
        )
}

/// Shapes a piece together with the characters beside it, when they have an effect on its
/// width. Returns the layout, the bytes that belong to the piece, and its left and right
/// side in the layout.
fn shape(
    piece: &Piece,
    previous: Option<char>,
    next: Option<char>,
    system: &WindowTextSystem,
) -> (Arc<LineLayout>, Range<usize>, Range<Pixels>) {
    let text = &piece.text;
    let previous = previous.filter(|_| text.starts_with(is_flexible));
    let next = next.filter(|_| text.ends_with(is_flexible));
    let shape = |text: SharedString| {
        let run = TextRun {
            len: text.len(),
            font: piece.look.font.clone(),
            color: piece.look.color,
            ..TextRun::default()
        };
        system.layout_line(text, piece.look.size, &[run], None)
    };
    if previous.is_none() && next.is_none() {
        let layout = shape(text.clone());
        let width = layout.width;
        return (layout, 0..text.len(), px(0.)..width);
    }
    let start = previous.map_or(0, char::len_utf8);
    let context = previous
        .into_iter()
        .chain(text.chars())
        .chain(next)
        .collect::<String>();
    let layout = shape(context.into());
    let shown = start..start + text.len();
    let glyph_at = |index| {
        let mut glyphs = layout.runs.iter().flat_map(|run| run.glyphs.iter());
        glyphs
            .find(|glyph| glyph.index >= index)
            .map_or(layout.width, |glyph| glyph.position.x)
    };
    let left = match previous {
        None => px(0.),
        // The piece before this one ends where this one starts.
        Some(previous) if is_flexible(previous) => glyph_at(shown.start),
        Some(previous) => shape(previous.to_string().into()).width,
    };
    let right = next.map_or(layout.width, |_| glyph_at(shown.end));
    (layout, shown, left..right)
}

/// Adds the characters of a piece. `right` is the right side of the piece.
fn push_clusters(piece: &Piece, shaped: &Shaped, right: Pixels, clusters: &mut Vec<Cluster>) {
    let Shaped {
        layout,
        shown,
        start,
        x,
        ..
    } = shaped;
    let (start, x) = (*start, *x);
    if piece.is_atomic {
        clusters.push(Cluster {
            text: start,
            visible: piece.visible.clone(),
            x,
            width: right - x,
            is_space: true,
            is_ideograph: false,
        });
        return;
    }
    let mut glyphs = glyph_widths(layout);
    glyphs.retain(|(index, ..)| shown.contains(index));
    let mut next = 0;
    for (offset, grapheme) in piece.text.grapheme_indices(true) {
        let end = offset + grapheme.len();
        let glyph_end = shown.start + end;
        // A character can have several glyphs, such as a letter and its accent. A glyph can
        // have several characters, such as a ligature. The second one then has no glyph.
        let mut left = None::<Pixels>;
        let mut width = px(0.);
        while let Some((index, glyph_x, glyph_width)) = glyphs.get(next)
            && *index < glyph_end
        {
            left = Some(left.map_or(*glyph_x, |left| left.min(*glyph_x)));
            width += *glyph_width;
            next += 1;
        }
        let visible = if piece.visible.is_empty() {
            piece.visible.clone()
        } else {
            piece.visible.start + offset..piece.visible.start + end
        };
        let previous_end = clusters
            .last()
            .filter(|cluster| cluster.text >= start)
            .map_or(x, |cluster| cluster.x + cluster.width);
        clusters.push(Cluster {
            text: start + offset,
            visible,
            x: left.map_or(previous_end, |left| x + left),
            width,
            is_space: grapheme.trim().is_empty(),
            is_ideograph: grapheme.chars().next().is_some_and(is_ideograph),
        });
    }
}

/// Returns the byte, the left side, and the width of each glyph in the order of the
/// text.
fn glyph_widths(layout: &LineLayout) -> Vec<(usize, Pixels, Pixels)> {
    let mut glyphs = layout
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, glyph.position.x, px(0.)))
        .collect::<Vec<_>>();
    let count = glyphs.len();
    for index in 0..count {
        let right = glyphs.get(index + 1).map_or(layout.width, |glyph| glyph.1);
        glyphs[index].2 = (right - glyphs[index].1).max(px(0.));
    }
    // The glyphs of a language that runs from right to left have the reverse order.
    if !glyphs.is_sorted_by_key(|glyph| glyph.0) {
        glyphs.sort_by_key(|glyph| glyph.0);
    }
    glyphs
}

/// Breaks the characters into rows. White space at the end of a row can be outside the
/// width.
fn rows(text: &str, clusters: &[Cluster], width: Option<Pixels>, end: usize) -> Vec<Row> {
    let total = clusters.iter().map(|cluster| cluster.width).sum::<Pixels>();
    let limit = width.filter(|width| total > *width);
    let mut starts = vec![0];
    if let Some(limit) = limit {
        let breaks = LineSegmenter::new_for_non_complex_scripts(Default::default())
            .segment_str(text)
            .collect::<Vec<_>>();
        let mut next_break = breaks.iter().copied().peekable();
        let mut start = 0;
        let mut allowed = None;
        let mut used = px(0.);
        for (index, cluster) in clusters.iter().enumerate() {
            while next_break.peek().is_some_and(|at| *at < cluster.text) {
                next_break.next();
            }
            if index > start && next_break.peek() == Some(&cluster.text) {
                allowed = Some(index);
            }
            if used + cluster.width > limit && index > start && !cluster.is_space {
                start = allowed.take().unwrap_or(index);
                used = clusters[start..index]
                    .iter()
                    .map(|cluster| cluster.width)
                    .sum();
                starts.push(start);
            }
            used += cluster.width;
        }
    }
    let row = |(index, start): (usize, &usize)| {
        let last = starts.get(index + 1).copied().unwrap_or(clusters.len());
        let content = &clusters[*start..last];
        let after = clusters.get(last);
        let trimmed = content
            .iter()
            .rposition(|cluster| !cluster.is_space)
            .map_or(&content[..0], |last| &content[..=last]);
        Row {
            clusters: *start..last,
            text: content.first().map_or(0, |first| first.text)
                ..after.map_or(text.len(), |after| after.text),
            visible: content.first().map_or(0, |first| first.visible.start)
                ..after.map_or(end, |after| after.visible.start),
            x: content
                .iter()
                .map(|cluster| cluster.x)
                .fold(None, |left: Option<Pixels>, x| {
                    Some(left.map_or(x, |left| left.min(x)))
                })
                .unwrap_or_default(),
            width: trimmed.iter().map(|cluster| cluster.width).sum(),
        }
    };
    starts.iter().enumerate().map(row).collect()
}
