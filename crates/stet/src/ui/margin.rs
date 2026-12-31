//! The marks of an editor in the margin of the document.
//!
//! Each kind of finding has the shape that a proofreader draws on paper. A list and a
//! card show the same shapes. The icons of GPUI Kit contain no signs of a proofreader, so
//! the app draws the shapes.

use std::ops::Range;

use gpui_kit::{
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled as _, Window, canvas, point,
    px,
};
use stet_editor::MarkPosition;

use crate::model::NoteKind;

/// The side of the square around a mark. The square is also the area for a click.
pub const MARK_SIZE: f32 = 24.;
const STROKE: f32 = 1.75;
/// The space between the text and the first mark.
const GAP: f32 = 12.;
/// The space for the scroll bar on the right side.
const SCROLL_BAR: f32 = 12.;

/// A mark at its place in the margin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// The position in the list of findings.
    pub index: usize,
    pub left: f32,
    pub top: f32,
}

/// Draws the shape of a kind.
pub fn mark(kind: NoteKind, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint(kind, bounds, color, window),
    )
    .flex_none()
    .size(px(MARK_SIZE))
}

fn paint(kind: NoteKind, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
    let mut path = PathBuilder::stroke(px(STROKE));
    match kind {
        NoteKind::Delete => loop_line(&mut path, at),
        NoteKind::Replace => {
            path.move_to(at(5., 5.));
            path.line_to(at(5., 19.));
            path.move_to(at(9., 13.5));
            path.cubic_bezier_to(at(14.5, 12.), at(10.5, 8.5), at(13., 8.5));
            path.cubic_bezier_to(at(20., 10.5), at(16., 15.5), at(18.5, 15.5));
        }
        NoteKind::Split => {
            path.move_to(at(18.5, 5.));
            path.line_to(at(12., 5.));
            path.line_to(at(12., 19.));
            path.line_to(at(5.5, 19.));
        }
        NoteKind::Check => question(&mut path, at),
    }
    match path.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => log::warn!("The app cannot draw a mark: {error}"),
    }
    if kind == NoteKind::Check {
        let center = at(12., 16.4);
        let radius = px(1.2);
        let dot = Bounds::from_corners(
            center - point(radius, radius),
            center + point(radius, radius),
        );
        window.paint_quad(gpui_kit::fill(dot, color).corner_radii(radius));
    }
}

/// The line with a loop that removes text.
fn loop_line(path: &mut PathBuilder, at: impl Fn(f32, f32) -> Point<Pixels>) {
    path.move_to(at(3., 14.5));
    path.cubic_bezier_to(at(16., 8.), at(9., 14.5), at(16., 13.));
    path.cubic_bezier_to(at(10., 8.), at(16., 3.5), at(10., 3.5));
    path.cubic_bezier_to(at(20.5, 19.5), at(10., 13.), at(15., 17.));
}

/// The question mark in a circle.
fn question(path: &mut PathBuilder, at: impl Fn(f32, f32) -> Point<Pixels>) {
    const RADIUS: f32 = 9.5;
    let radius = point(px(RADIUS), px(RADIUS));
    path.move_to(at(12. - RADIUS, 12.));
    path.arc_to(radius, px(0.), false, true, at(12. + RADIUS, 12.));
    path.arc_to(radius, px(0.), false, true, at(12. - RADIUS, 12.));
    path.move_to(at(9.2, 9.6));
    path.cubic_bezier_to(at(12., 7.), at(9.2, 8.), at(10.4, 7.));
    path.cubic_bezier_to(at(14.8, 9.6), at(13.6, 7.), at(14.8, 8.));
    path.cubic_bezier_to(at(12., 13.6), at(14.8, 11.6), at(12., 11.6));
}

/// Finds a place for every mark. A line can have several findings, so the marks fill the
/// margin to the right, and then down.
pub fn place(positions: &[MarkPosition], notes: Range<usize>, width: Pixels) -> Vec<Placement> {
    let end = f32::from(width) - SCROLL_BAR;
    // The end of the last mark in each column.
    let mut ends: Vec<f32> = Vec::new();
    positions
        .iter()
        .filter(|position| notes.contains(&position.index))
        .map(|position| {
            let start = f32::from(position.column_end) + GAP;
            let space = end - start;
            // The value is small and positive.
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let columns = (space / MARK_SIZE).floor().max(1.) as usize;
            let top = f32::from(position.top) + (f32::from(position.height) - MARK_SIZE) / 2.;
            ends.resize(columns.max(ends.len()), f32::NEG_INFINITY);
            let column = ends[..columns]
                .iter()
                .position(|end| *end <= top)
                .unwrap_or_else(|| lowest(&ends[..columns]));
            let top = top.max(ends[column]);
            ends[column] = top + MARK_SIZE;
            #[expect(clippy::cast_precision_loss, reason = "the number is small")]
            let left = (start + column as f32 * MARK_SIZE).min(end - MARK_SIZE);
            Placement {
                index: position.index,
                left,
                top,
            }
        })
        .collect()
}

/// Returns the column with the first free place.
fn lowest(ends: &[f32]) -> usize {
    (0..ends.len())
        .min_by(|first, second| ends[*first].total_cmp(&ends[*second]))
        .unwrap_or_default()
}

/// Returns the color of a mark. A mark without work is pale.
pub fn color(is_kept: bool, cx: &App) -> Hsla {
    const KEPT_OPACITY: f32 = 0.45;
    let color = crate::theme::mark(cx);
    if is_kept {
        color.opacity(KEPT_OPACITY)
    } else {
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(index: usize, top: f32) -> MarkPosition {
        MarkPosition {
            index,
            top: px(top),
            height: px(24.),
            column_end: px(600.),
        }
    }

    fn places(positions: &[MarkPosition], width: f32) -> Vec<(usize, f32, f32)> {
        place(positions, 0..10, px(width))
            .into_iter()
            .map(|place| (place.index, place.left, place.top))
            .collect()
    }

    #[test]
    fn the_marks_of_one_line_do_not_overlap() {
        let line = [position(0, 100.), position(1, 100.), position(2, 100.)];
        assert_eq!(
            places(&line, 712.),
            [(0, 612., 100.), (1, 636., 100.), (2, 660., 100.)]
        );
        // The margin has space for one mark.
        assert_eq!(
            places(&line, 652.),
            [(0, 612., 100.), (1, 612., 124.), (2, 612., 148.)]
        );
    }

    #[test]
    fn a_narrow_margin_keeps_the_mark_visible() {
        assert_eq!(places(&[position(0, 10.)], 622.), [(0, 586., 10.)]);
    }

    #[test]
    fn the_results_of_a_search_have_no_mark() {
        assert_eq!(places(&[position(10, 10.)], 700.), []);
    }
}
