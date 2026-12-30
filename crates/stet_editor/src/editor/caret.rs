//! The insertion point: its place, and its blinking.

use std::time::Duration;

use gpui_kit::{Bounds, Context, Pixels, Task, Window, point};

use super::Editor;
use crate::block::Caret;

/// The time that the insertion point stays visible or hidden.
const BLINK: Duration = Duration::from_millis(530);
/// The number of changes before the insertion point stays visible. An idle window then
/// needs no new frames.
const BLINKS: usize = 20;

/// The state of the blinking.
#[derive(Default)]
pub(super) struct Blink {
    is_hidden: bool,
    task: Option<Task<()>>,
}

impl Editor {
    /// Returns the insertion point as a position in the document.
    pub(super) fn caret(&self) -> Caret {
        Caret {
            index: self.document.selection().head,
            is_row_end: self.is_row_end,
        }
    }

    /// Returns whether the insertion point is visible in this frame.
    pub(crate) fn shows_caret(&self) -> bool {
        self.is_focused
            && self.is_active
            && !self.blink.is_hidden
            && self.document.selection().is_empty()
    }

    /// Shows the insertion point, and starts the blinking again.
    pub(super) fn restart_blink(&mut self, cx: &mut Context<Self>) {
        self.blink.is_hidden = false;
        self.blink.task = (self.is_focused && self.is_active).then(|| {
            cx.spawn(async move |editor, cx| {
                for _ in 0..BLINKS {
                    cx.background_executor().timer(BLINK).await;
                    let update = editor.update(cx, |editor, cx| {
                        editor.blink.is_hidden = !editor.blink.is_hidden;
                        if editor.document.selection().is_empty() {
                            cx.notify();
                        }
                    });
                    if update.is_err() {
                        break;
                    }
                }
            })
        });
    }

    /// Returns the area of a position in the document, relative to the editor.
    ///
    /// The function lays out the blocks up to the position. It returns `None` when the
    /// position is far outside the window.
    pub(super) fn area_of(
        &mut self,
        caret: Caret,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let index = self.markdown.block_at(caret.index);
        let start = self.markdown.range(index).start;
        let viewport = self.frame.viewport;
        let left = self.frame.left;
        let (flow, source) = self.parts();
        let top = flow.top_of(index, viewport, &source, window, cx)?;
        let scroll = flow.scroll_of(index);
        let layout = flow.layout(index, &source, window, cx);
        let area = layout.caret(caret.minus(start), scroll)?;
        Some(area + point(left, top))
    }
}
