//! The mouse and the trackpad.

use std::{ops::Range, time::Duration};

use gpui_kit::{
    Context, CursorStyle, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    ScrollEvent, Task, Window, point, px,
};
use stet_core::{
    document::Selection,
    editing,
    markdown::{BlockKind, Link, LinkKind, Style},
};

use super::{Editor, EditorEvent, scroll::Follow};
use crate::{
    block::{Caret, Target},
    flow::Placed,
};

/// The time between two steps of the scrolling while the user drags outside the window.
const DRAG_STEP: Duration = Duration::from_millis(16);
/// The part of the distance between the pointer and the window that one step scrolls.
const DRAG_SPEED: f32 = 0.12;
/// The largest distance of one step.
const DRAG_LIMIT: Pixels = px(40.);

/// The unit of a selection with the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Character,
    Word,
    Line,
}

/// A selection with the mouse that has not ended yet.
pub(super) struct Drag {
    /// The part with visible marks when the user pressed the button.
    pub revealed: Option<Range<usize>>,
    unit: Unit,
    /// The part of the text that stays in the selection.
    origin: Range<usize>,
    position: Point<Pixels>,
    /// The task that scrolls while the pointer is outside the window.
    scroll: Option<Task<()>>,
}

/// The thing below the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Pointer {
    is_button: bool,
    /// The block below the pointer when the user can scroll it to the side.
    wide: Option<usize>,
}

impl Editor {
    /// Returns the visible block below a position of the window, and the position
    /// relative to the block.
    fn block_below(&self, position: Point<Pixels>) -> Option<(&Placed, Point<Pixels>)> {
        let frame = &self.frame;
        let y = position.y - frame.bounds.top();
        let block = frame
            .blocks
            .iter()
            .find(|block| block.top <= y && y < block.bottom())?;
        Some((block, position - frame.origin(block)))
    }

    /// Returns the position in the document that is nearest to a position of the window.
    pub(super) fn position_at(&self, position: Point<Pixels>) -> Caret {
        let frame = &self.frame;
        let y = position.y - frame.bounds.top();
        let below = frame.blocks.iter().find(|block| y < block.bottom());
        match (below, frame.blocks.last()) {
            (Some(block), _) => block
                .layout
                .nearest(position - frame.origin(block), block.scroll)
                .plus(block.start),
            (None, Some(_)) => Caret::at(self.document.text().len()),
            (None, None) => Caret::default(),
        }
    }

    /// Returns the byte of the character below a position of the window.
    fn character_at(&self, position: Point<Pixels>) -> Option<usize> {
        let (block, relative) = self.block_below(position)?;
        let index = block.layout.character_at(relative, block.scroll)?;
        Some(block.start + index)
    }

    fn target_at(&self, position: Point<Pixels>) -> Option<(usize, Target)> {
        let (block, relative) = self.block_below(position)?;
        let mut targets = block.layout.targets.iter();
        let (_, target) = targets.find(|(bounds, _)| bounds.contains(&relative))?;
        Some((block.index, *target))
    }

    fn link_at(&self, position: Point<Pixels>) -> Option<Link> {
        let index = self.character_at(position)?;
        let block_index = self.markdown.block_at(index);
        let block = &self.markdown.blocks()[block_index];
        let index = index - self.markdown.range(block_index).start;
        if let BlockKind::Definition(definition) = &block.kind {
            return definition.destination.contains(&index).then(|| Link {
                kind: LinkKind::Reference,
                target: definition.target.clone(),
                title: None,
                destination: Some(definition.destination.clone()),
            });
        }
        let is_link = |style: &Style| matches!(style, Style::Link(_));
        let span = block.span_around(&(index..index + 1), is_link)?;
        match &span.style {
            Style::Link(link) => Some(link.clone()),
            _ => None,
        }
    }

    pub(crate) fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        if event.button != MouseButton::Left {
            return;
        }
        // The confirmed text of the input method stays in the document.
        self.document.unmark();
        if let Some((index, target)) = self.target_at(event.position) {
            return self.press(index, target, window, cx);
        }
        if event.modifiers.platform
            && let Some(link) = self.link_at(event.position)
        {
            cx.emit(EditorEvent::OpenLink(link));
            return;
        }
        let (_, source) = self.parts();
        let revealed = source.revealed;
        let caret = self.position_at(event.position);
        let character = self.character_at(event.position).unwrap_or(caret.index);
        let (unit, origin) = match event.click_count {
            _ if event.modifiers.shift => {
                let anchor = self.document.selection().anchor;
                (Unit::Character, anchor..anchor)
            }
            0 | 1 => (Unit::Character, caret.index..caret.index),
            2 => (Unit::Word, self.document.word_range(character)),
            _ => (Unit::Line, self.document.line_range(character)),
        };
        self.drag = Some(Drag {
            revealed,
            unit,
            origin,
            position: event.position,
            scroll: None,
        });
        self.goal = None;
        self.select_to(event.position, window, cx);
    }

    /// Runs the command of a checkbox or of the front matter.
    fn press(&mut self, index: usize, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        match target {
            Target::Checkbox => {
                let start = self.markdown.range(index).start;
                let edit = editing::toggle_task(&self.document, &self.markdown, start);
                if let Some(edit) = edit {
                    self.change(|document| document.apply(&edit), window, cx);
                    // The insertion point can be far from the checkbox.
                    self.follow = None;
                }
            }
            Target::FrontMatter => {
                self.flow.toggle(index);
                self.follow = None;
                cx.notify();
            }
        }
    }

    pub(crate) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag.is_some() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.drag_to(event.position, window, cx);
            } else {
                // The user released the button outside the window.
                self.on_mouse_up(cx);
            }
        }
        self.update_pointer(event.position, event.modifiers, cx);
    }

    pub(crate) fn on_mouse_up(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        // The marks of the new selection become visible now.
        self.pin(self.document.selection().head);
        cx.notify();
        let selection = self.document.selection();
        if !selection.is_empty() {
            self.show_toolbar_soon(cx);
        } else if drag.unit == Unit::Character {
            let character = self.character_at(drag.position);
            let mark = character.and_then(|index| {
                let mut marks = self.marks.within(index..index + 1);
                marks.find(|(_, mark)| mark.kind.has_reason())
            });
            if let Some((index, _)) = mark {
                cx.emit(EditorEvent::ShowMark(*index));
            }
        }
    }

    fn drag_to(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let distance = self.distance_outside(position);
        if let Some(drag) = &mut self.drag {
            drag.position = position;
            if distance == px(0.) {
                drag.scroll = None;
            } else if drag.scroll.is_none() {
                drag.scroll = Some(cx.spawn_in(window, async move |editor, cx| {
                    loop {
                        cx.background_executor().timer(DRAG_STEP).await;
                        let step = editor.update_in(cx, Self::scroll_drag);
                        if step.is_err() {
                            break;
                        }
                    }
                }));
            }
        }
        self.select_to(position, window, cx);
    }

    /// Returns the distance between a position and the editor. The distance is negative
    /// above the editor.
    fn distance_outside(&self, position: Point<Pixels>) -> Pixels {
        let bounds = self.frame.bounds;
        (position.y - bounds.top()).min(px(0.)) + (position.y - bounds.bottom()).max(px(0.))
    }

    fn scroll_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(position) = self.drag.as_ref().map(|drag| drag.position) else {
            return;
        };
        let distance = self.distance_outside(position) * DRAG_SPEED;
        self.flow.scroll_by(distance.clamp(-DRAG_LIMIT, DRAG_LIMIT));
        self.select_to(position, window, cx);
    }

    /// Extends the selection of the drag to a position of the window.
    fn select_to(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = self.frame.bounds;
        // Outside the window, the text at the side of the window is the nearest one.
        let inside = point(
            position.x,
            position.y.clamp(bounds.top(), bounds.bottom() - px(1.)),
        );
        let caret = self.position_at(inside);
        let Some(drag) = &self.drag else {
            return;
        };
        let range = match drag.unit {
            Unit::Character => caret.index..caret.index,
            Unit::Word => self.document.word_range(caret.index),
            Unit::Line => self.document.line_range(caret.index),
        };
        let origin = &drag.origin;
        let selection = if range.start < origin.start {
            Selection {
                anchor: origin.end,
                head: range.start,
            }
        } else {
            Selection {
                anchor: origin.start,
                head: range.end.max(origin.end),
            }
        };
        let is_row_end = drag.unit == Unit::Character && caret.is_row_end;
        if selection != self.document.selection() || is_row_end != self.is_row_end {
            self.document.select(selection);
            self.is_row_end = is_row_end;
            self.selection_changed(Follow::Caret, window, cx);
        }
        // The text below the pointer stays in place.
        self.follow = None;
        self.pinned = None;
        cx.notify();
    }

    pub(crate) fn on_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let line = self.style.text_size * self.style.line_height;
        let delta = event.delta.pixel_delta(line);
        let wide = self.pointer.wide.filter(|_| delta.x.abs() > delta.y.abs());
        if let Some(index) = wide {
            let scroll = self.flow.scroll_of(index) - delta.x;
            if self.flow.scroll_block(index, scroll) {
                cx.notify();
            }
        } else if delta.y != px(0.) {
            self.flow.scroll_by(-delta.y);
            cx.notify();
        }
    }

    /// Remembers the thing below the pointer, which selects the form of the pointer.
    pub(crate) fn update_pointer(
        &mut self,
        position: Point<Pixels>,
        modifiers: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let is_inside = self.frame.bounds.contains(&position);
        let wide = self.block_below(position).filter(|(block, relative)| {
            block
                .layout
                .wide
                .is_some_and(|wide| wide.limit() > px(0.) && wide.bounds.contains(relative))
        });
        let pointer = Pointer {
            is_button: is_inside
                && (self.target_at(position).is_some()
                    || modifiers.platform && self.link_at(position).is_some()),
            wide: wide.filter(|_| is_inside).map(|(block, _)| block.index),
        };
        if pointer != self.pointer {
            self.pointer = pointer;
            cx.notify();
        }
    }

    pub(crate) fn cursor_style(&self) -> CursorStyle {
        if self.pointer.is_button && self.drag.is_none() {
            CursorStyle::PointingHand
        } else {
            CursorStyle::IBeam
        }
    }

    /// Returns the block that shows its horizontal scroll bar.
    pub(crate) fn wide_block(&self) -> Option<usize> {
        self.pointer.wide
    }
}
