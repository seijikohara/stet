//! The scroll position, and the places of the visible blocks.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{Bounds, Context, Pixels, Point, Size, Window, point, px, size};

use super::{Editor, EditorEvent, Frame, PADDING, ScrollPosition};
use crate::{flow::Viewport, marks::MarkPosition};

/// The smallest distance between the insertion point and the sides of the window, in
/// lines.
const CARET_DISTANCE: f32 = 1.5;
/// The place of a text far away after a jump, in relation to the height of the window.
const JUMP: f32 = 0.33;
/// The place of the insertion point in the focus mode.
const CENTER: f32 = 0.5;
/// The space between the insertion point and the sides of a block that scrolls to the
/// side.
const SIDE_DISTANCE: Pixels = px(24.);

/// The reason to scroll in the next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Follow {
    /// The user moved the insertion point. The editor scrolls as little as possible.
    Caret,
    /// The app shows a part of the document. The text around it is visible too.
    Jump,
}

/// The state that the scroll bar shares with the editor.
#[derive(Clone, Default)]
pub(crate) struct Bar(Rc<RefCell<BarState>>);

#[derive(Default)]
struct BarState {
    bounds: Bounds<Pixels>,
    distance: Pixels,
    height: Pixels,
    /// The distance that the user selected with the bar.
    request: Option<Pixels>,
    is_dragging: bool,
}

impl gpui_kit::component::scroll::ScrollbarHandle for Bar {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().bounds
    }

    fn offset(&self) -> Point<Pixels> {
        point(px(0.), -self.0.borrow().distance)
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let mut state = self.0.borrow_mut();
        state.distance = -offset.y;
        state.request = Some(-offset.y);
    }

    fn content_size(&self) -> Size<Pixels> {
        let state = self.0.borrow();
        size(state.bounds.size.width, state.height)
    }

    fn start_drag(&self) {
        self.0.borrow_mut().is_dragging = true;
    }

    fn end_drag(&self) {
        self.0.borrow_mut().is_dragging = false;
    }
}

impl Editor {
    /// Returns the first visible block.
    pub fn scroll_position(&self) -> ScrollPosition {
        let (block, offset) = self.flow.position();
        ScrollPosition { block, offset }
    }

    /// Returns the places of the visible marks, from the top to the bottom.
    ///
    /// The values belong to the last frame. A view that draws notes beside the text has
    /// to read them after the prepaint of the editor.
    pub fn mark_positions(&self) -> &[MarkPosition] {
        &self.mark_positions
    }

    /// Calculates the places of the blocks for a frame.
    pub(crate) fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.resize(bounds, window);
        if let Some((block, top)) = self.pinned.take() {
            self.flow.scroll_to(block, px(0.), top);
        }
        if let Some(distance) = self.bar.0.borrow_mut().request.take() {
            self.flow.scroll_to_distance(distance, self.frame.viewport);
        }
        if let Some(follow) = self.follow.take() {
            self.scroll_to_caret(follow, window, cx);
        }
        let viewport = self.frame.viewport;
        let (flow, source) = self.parts();
        let blocks = flow.place(viewport, &source, window, cx);
        self.frame.blocks = blocks;
        self.mark_positions = self.find_mark_positions();
        self.report_scroll(cx);
        self.update_text_runs(window);
    }

    fn resize(&mut self, bounds: Bounds<Pixels>, window: &Window) {
        let widest = self.letter_width(window) * self.style.measure;
        let available = bounds.size.width - super::SMALLEST_MARGIN * 2.;
        let width = widest.min(available).max(px(1.)).floor();
        let viewport = Viewport {
            height: bounds.size.height,
            padding: if self.is_focus_mode {
                bounds.size.height * CENTER
            } else {
                PADDING
            },
        };
        let has_new_width = width != self.frame.width;
        self.frame = Frame {
            bounds,
            left: ((bounds.size.width - width) / 2.).floor().max(px(0.)),
            width,
            viewport,
            blocks: std::mem::take(&mut self.frame.blocks),
        };
        if has_new_width {
            self.invalidate();
        }
    }

    /// Scrolls until the insertion point is visible.
    fn scroll_to_caret(&mut self, follow: Follow, window: &mut Window, cx: &mut Context<Self>) {
        let caret = self.caret();
        let index = self.markdown.block_at(caret.index);
        let start = self.markdown.range(index).start;
        let viewport = self.frame.viewport;
        let line = self.style.text_size * self.style.line_height;
        let relative = caret.minus(start);
        let (flow, source) = self.parts();
        let layout = flow.layout(index, &source, window, cx);
        let Some(area) = layout.caret(relative, px(0.)) else {
            return;
        };
        let center = |place: f32| (viewport.height * place - area.size.height / 2.).max(px(0.));
        if self.is_focus_mode {
            self.flow.scroll_to(index, area.top(), center(CENTER));
        } else {
            let distance = (line * CARET_DISTANCE).min(center(CENTER));
            let (flow, source) = self.parts();
            let top = flow.top_of(index, viewport, &source, window, cx);
            let place = top.map(|top| area + point(px(0.), top));
            let is_visible = place
                .is_some_and(|place| place.top() >= px(0.) && place.bottom() <= viewport.height);
            match place {
                Some(place) if is_visible || follow == Follow::Caret => {
                    if place.top() < distance {
                        flow.scroll_by(place.top() - distance);
                    } else if place.bottom() > viewport.height - distance {
                        flow.scroll_by(place.bottom() + distance - viewport.height);
                    }
                }
                _ => flow.scroll_to(index, area.top(), center(JUMP)),
            }
        }
        if let Some(wide) = layout.wide.filter(|_| layout.is_wide_at(relative.index)) {
            let scroll = self.flow.scroll_of(index);
            let left = area.left() - wide.bounds.left() - SIDE_DISTANCE;
            let right = area.left() - wide.bounds.right() + SIDE_DISTANCE;
            self.flow.scroll_block(index, scroll.min(left).max(right));
        }
    }

    /// Tells the app and the scroll bar about the visible part.
    fn report_scroll(&mut self, cx: &mut Context<Self>) {
        let mut bar = self.bar.0.borrow_mut();
        let (distance, height) = self.flow.extent(self.frame.viewport);
        bar.bounds = self.frame.bounds;
        // The estimated heights change while the user drags the bar. The bar must stay
        // below the pointer.
        if !bar.is_dragging {
            bar.distance = distance;
            bar.height = height;
        }
        drop(bar);
        let position = self.scroll_position();
        if position != self.reported_scroll {
            self.reported_scroll = position;
            cx.emit(EditorEvent::Scrolled);
        }
    }

    fn find_mark_positions(&self) -> Vec<MarkPosition> {
        if self.marks.is_empty() {
            return Vec::new();
        }
        let frame = &self.frame;
        let mut positions = Vec::<MarkPosition>::new();
        for block in &frame.blocks {
            let range = self.markdown.range(block.index);
            for (index, mark) in self.marks.within(range.clone()) {
                let start = mark.range.start.max(range.start) - range.start;
                let end = mark.range.end.min(range.end) - range.start;
                let areas = block.layout.areas(&(start..end), px(0.));
                let Some(area) = areas.first() else {
                    continue;
                };
                if positions.iter().any(|position| position.index == *index) {
                    continue;
                }
                positions.push(MarkPosition {
                    index: *index,
                    top: block.top + area.bounds.top(),
                    height: area.bounds.size.height,
                    column_end: frame.left + frame.width,
                });
            }
        }
        positions.sort_by_key(|position| position.top);
        positions
    }
}
