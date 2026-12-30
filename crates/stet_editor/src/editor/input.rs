//! Typed text and input methods.

use std::ops::Range;

use gpui_kit::{
    Bounds, ClipboardItem, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window,
};
use stet_core::document::Selection;

use super::{Editor, scroll::Follow};
use crate::block::Caret;

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.document.from_utf16(&range);
        adjusted.replace(self.document.to_utf16(&range));
        Some(self.document.text()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let selection = self.document.selection();
        Some(UTF16Selection {
            range: self.document.to_utf16(&selection.range()),
            reversed: selection.is_reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.document
            .marked()
            .map(|range| self.document.to_utf16(&range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.document.unmark();
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            self.insert_from_clipboard(&text, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(|document| document.replace(range, text), window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(
            |document| document.replace_and_mark(range, text, selection),
            window,
            cx,
        );
    }

    /// Returns the area of the first row of a range. macOS puts the candidates of the
    /// input method below the area.
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.document.from_utf16(&range);
        let start = self.area_of(Caret::at(range.start), window, cx)?;
        let end = Caret {
            index: range.end,
            is_row_end: true,
        };
        let end = self.area_of(end, window, cx)?;
        let mut area = start;
        if end.top() == start.top() && end.left() > start.left() {
            area.size.width = end.left() - start.left();
        }
        Some(area + bounds.origin)
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let index = self.position_at(position).index;
        Some(self.document.to_utf16(&(index..index)).start)
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.document.from_utf16(&range);
        self.document.select(Selection::over(range));
        self.is_row_end = false;
        self.selection_changed(Follow::Caret, window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let length = self.document.text().len();
        Some(self.document.to_utf16(&(length..length)).start)
    }
}
