//! The movements of the insertion point, and the commands of the keyboard.

use std::ops::Range;

use gpui_kit::{Context, Pixels, Window, point, px};
use stet_core::{
    document::{Motion, Replacement, Selection},
    editing::{self, Side},
    markdown::{BlockKind, Markdown},
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::{Editor, scroll::Follow};
use crate::{
    actions::{
        BackTab, Command, Delete, Kill, LineBreak, Move, Movement, PlainLineBreak, SelectAll,
        ShowCharacterPalette, Tab, Transpose, Yank,
    },
    block::Caret,
    flow::Source,
};

/// The lines that stay visible after a page.
const PAGE_OVERLAP: f32 = 2.;

/// Returns the movement in the text. The other movements depend on the layout.
fn motion(movement: Movement) -> Option<Motion> {
    Some(match movement {
        Movement::Left => Motion::Left,
        Movement::Right => Motion::Right,
        Movement::WordLeft => Motion::WordLeft,
        Movement::WordRight => Motion::WordRight,
        Movement::LineEnd => Motion::LineEnd,
        Movement::ParagraphStart => Motion::ParagraphStart,
        Movement::ParagraphEnd => Motion::ParagraphEnd,
        Movement::DocumentStart => Motion::DocumentStart,
        Movement::DocumentEnd => Motion::DocumentEnd,
        Movement::Up
        | Movement::Down
        | Movement::RowStart
        | Movement::RowEnd
        | Movement::PageUp
        | Movement::PageDown => return None,
    })
}

impl Editor {
    pub(super) fn on_move(&mut self, action: &Move, window: &mut Window, cx: &mut Context<Self>) {
        let Move { movement, extends } = *action;
        if let Some(motion) = motion(movement) {
            self.document.go(motion, extends);
            self.is_row_end = false;
            self.goal = None;
            return self.selection_changed(Follow::Caret, window, cx);
        }
        let selection = self.document.selection();
        let start = match movement {
            _ if extends || selection.is_empty() => self.caret(),
            Movement::Up | Movement::PageUp | Movement::RowStart => {
                Caret::at(selection.range().start)
            }
            _ => Caret::at(selection.range().end),
        };
        let is_page = matches!(movement, Movement::PageUp | Movement::PageDown);
        let goal = (movement != Movement::RowStart && movement != Movement::RowEnd)
            .then(|| self.goal.or_else(|| self.column_of(start, window, cx)))
            .flatten();
        let caret = match (movement, goal) {
            (Movement::Up, Some(goal)) => self.row_beside(start, goal, false, extends, window, cx),
            (Movement::Down, Some(goal)) => self.row_beside(start, goal, true, extends, window, cx),
            (Movement::PageUp, Some(goal)) => self.page(start, goal, false, window, cx),
            (Movement::PageDown, Some(goal)) => self.page(start, goal, true, window, cx),
            _ => self.row_end(start, movement == Movement::RowEnd, window, cx),
        };
        self.document.move_to(caret.index, extends);
        self.is_row_end = caret.is_row_end;
        self.goal = goal;
        self.selection_changed(Follow::Caret, window, cx);
        if is_page {
            self.pinned = None;
        }
    }

    /// Returns the horizontal position of the insertion point in the column.
    fn column_of(
        &mut self,
        caret: Caret,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Pixels> {
        let index = self.markdown.block_at(caret.index);
        let caret = caret.minus(self.markdown.range(index).start);
        let (flow, source) = self.parts();
        let scroll = flow.scroll_of(index);
        let layout = flow.layout(index, &source, window, cx);
        layout.caret(caret, scroll).map(|area| area.left())
    }

    /// Returns the start or the end of the visible row. At the start of the text, the
    /// function returns the start of the line in the source.
    fn row_end(
        &mut self,
        caret: Caret,
        is_end: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Caret {
        let index = self.markdown.block_at(caret.index);
        let start = self.markdown.range(index).start;
        let (flow, source) = self.parts();
        let layout = flow.layout(index, &source, window, cx);
        let Some((row_start, row_end)) = layout.row_ends(caret.minus(start)) else {
            return caret;
        };
        if is_end {
            row_end.plus(start)
        } else if row_start.index + start < caret.index {
            row_start.plus(start)
        } else {
            Caret::at(self.document.line_range(caret.index).start)
        }
    }

    /// Returns the position in the row above or below, at the distance `goal` from the
    /// left side of the column.
    fn row_beside(
        &mut self,
        from: Caret,
        goal: Pixels,
        is_down: bool,
        extends: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Caret {
        let anchor = self.document.selection().anchor;
        let length = self.document.text().len();
        let mut index = self.markdown.block_at(from.index);
        let mut start = self.markdown.range(index).start;
        let mut lines = self.markdown.blocks()[index].lines();
        let caret = from.minus(start);
        let mut line = lines
            .iter()
            .rposition(|line| line.start <= caret.index)
            .unwrap_or(0);
        let (flow, source) = self.parts();
        let layout = flow.layout(index, &source, window, cx);
        let rows = layout.rows(&lines[line]);
        let top = layout.caret(caret, px(0.)).map(|area| area.top());
        let row = rows.iter().position(|row| Some(row.start) == top);
        let next = match row {
            Some(row) if is_down => rows.get(row + 1),
            Some(row) => row.checked_sub(1).and_then(|row| rows.get(row)),
            None => None,
        };
        if let Some(row) = next {
            let position = point(goal, (row.start + row.end) / 2.);
            return layout.nearest(position, flow.scroll_of(index)).plus(start);
        }
        loop {
            // A line without a place in the window, such as a line of a closed front
            // matter, has no rows.
            if is_down && line + 1 < lines.len() {
                line += 1;
            } else if !is_down && line > 0 {
                line -= 1;
            } else {
                let next = if is_down {
                    Some(index + 1).filter(|index| *index < source.markdown.blocks().len())
                } else {
                    index.checked_sub(1)
                };
                let Some(next) = next else {
                    return Caret::at(if is_down { length } else { 0 });
                };
                index = next;
                start = source.markdown.range(index).start;
                lines = source.markdown.blocks()[index].lines();
                line = if is_down { 0 } else { lines.len() - 1 };
            }
            let target = start + lines[line].start;
            let revealed = if extends {
                anchor.min(target)..anchor.max(target)
            } else {
                target..target
            };
            let source = Source {
                revealed: Some(revealed),
                ..source.clone()
            };
            let layout = flow.layout(index, &source, window, cx);
            let rows = layout.rows(&lines[line]);
            let row = if is_down { rows.first() } else { rows.last() };
            if let Some(row) = row {
                let position = point(goal, (row.start + row.end) / 2.);
                return layout.nearest(position, flow.scroll_of(index)).plus(start);
            }
        }
    }

    /// Scrolls by the height of the window, and returns the position at the same place.
    fn page(
        &mut self,
        from: Caret,
        goal: Pixels,
        is_down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Caret {
        let line = self.style.text_size * self.style.line_height;
        let viewport = self.frame.viewport;
        let distance = (viewport.height - line * PAGE_OVERLAP).max(line);
        let distance = if is_down { distance } else { -distance };
        let y = self
            .area_of(from, window, cx)
            .map_or(viewport.height / 2., |area| area.center().y);
        let (flow, source) = self.parts();
        let (index, top) = flow.block_near(y + distance, &source, window, cx);
        let layout = flow.layout(index, &source, window, cx);
        let position = point(goal, y + distance - top);
        let caret = layout
            .nearest(position, flow.scroll_of(index))
            .plus(source.markdown.range(index).start);
        flow.scroll_by(distance);
        if caret == from {
            // The first or the last row is visible already.
            Caret::at(if is_down {
                self.document.text().len()
            } else {
                0
            })
        } else {
            caret
        }
    }

    pub(super) fn on_select_all(
        &mut self,
        _: &SelectAll,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.document.select_all();
        self.selection_changed(Follow::Caret, window, cx);
        // The part of the document in the window stays in place.
        self.follow = None;
    }

    pub(super) fn on_delete(
        &mut self,
        Delete(movement): &Delete,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let motion = motion(*movement);
        if self.document.selection().is_empty() {
            let head = self.document.selection().head;
            let target = match movement {
                Movement::Left => mark_before(&self.markdown, head),
                Movement::RowStart | Movement::RowEnd => {
                    let is_end = *movement == Movement::RowEnd;
                    Some(self.row_end(self.caret(), is_end, window, cx).index)
                }
                _ => None,
            };
            if let Some(target) = target {
                self.document.move_to(target, true);
            }
        }
        self.change(
            |document| document.delete(motion.unwrap_or(Motion::Left)),
            window,
            cx,
        );
    }

    pub(super) fn on_kill(&mut self, _: &Kill, window: &mut Window, cx: &mut Context<Self>) {
        if self.document.selection().is_empty() {
            self.document.go(Motion::LineEnd, true);
            if self.document.selection().is_empty() {
                // At the end of a line, the command joins the next line.
                self.document.go(Motion::Right, true);
            }
        }
        self.clipboard.killed = self.document.selected_text().to_owned();
        self.change(|document| document.delete(Motion::Right), window, cx);
    }

    pub(super) fn on_yank(&mut self, _: &Yank, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.clipboard.killed.clone();
        if !text.is_empty() {
            self.change(|document| document.insert(&text), window, cx);
        }
    }

    pub(super) fn on_transpose(
        &mut self,
        _: &Transpose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = self.document.selection();
        let line = self.document.line_range(selection.head);
        let text = &self.document.text()[line.clone()];
        let head = selection.head - line.start;
        let characters = text
            .grapheme_indices(true)
            .map(|(start, character)| start..start + character.len())
            .collect::<Vec<Range<usize>>>();
        // At the end of a line, the command exchanges the last two characters.
        let after = characters
            .iter()
            .position(|character| character.start >= head)
            .unwrap_or(characters.len().saturating_sub(1));
        if !selection.is_empty() || after == 0 {
            return;
        }
        let (first, second) = (&characters[after - 1], &characters[after]);
        let new_text = [&text[second.clone()], &text[first.clone()]].concat();
        let range = line.start + first.start..line.start + second.end;
        let edit = stet_core::document::Edit {
            selection: Selection::caret(range.end),
            replacements: vec![Replacement::new(range, new_text)],
        };
        self.edit(Command::Apply(edit), window, cx);
    }

    pub(super) fn on_line_break(
        &mut self,
        _: &LineBreak,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selection = self.document.selection();
        let is_in_row = matches!(
            next_cell(&self.markdown, selection.head, true),
            NextCell::Text(_) | NextCell::NewRow
        ) && selection.head < self.document.line_range(selection.head).end;
        if is_in_row {
            // A line break inside a row would end the table.
            self.edit(Command::Row(Side::After), window, cx);
        } else {
            let edit = editing::insert_line_break(&self.document, &self.markdown);
            self.edit(Command::Apply(edit), window, cx);
        }
    }

    pub(super) fn on_plain_line_break(
        &mut self,
        _: &PlainLineBreak,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(|document| document.insert("\n"), window, cx);
    }

    pub(super) fn on_tab(&mut self, _: &Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab(true, window, cx);
    }

    pub(super) fn on_back_tab(&mut self, _: &BackTab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab(false, window, cx);
    }

    fn tab(&mut self, is_forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let head = self.document.selection().head;
        match next_cell(&self.markdown, head, is_forward) {
            NextCell::Text(cell) => {
                self.document.select(Selection::over(cell));
                self.is_row_end = false;
                self.goal = None;
                self.selection_changed(Follow::Caret, window, cx);
            }
            NextCell::NewRow => self.edit(Command::Row(Side::After), window, cx),
            NextCell::None => {}
            NextCell::NoTable if is_forward => self.edit(Command::Indent, window, cx),
            NextCell::NoTable => self.edit(Command::Outdent, window, cx),
        }
    }

    #[expect(clippy::unused_self, reason = "`Context::listener` needs a method")]
    pub(super) fn on_show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }
}

/// Returns the start of the mark that ends at a position, such as `- ` or `## `. The
/// Delete key removes the mark in one step, because the user sees it as one sign.
fn mark_before(markdown: &Markdown, position: usize) -> Option<usize> {
    let index = markdown.block_at(position);
    let block = &markdown.blocks()[index];
    let start = markdown.range(index).start;
    let has_signs = matches!(block.kind, BlockKind::Paragraph | BlockKind::Heading(_));
    let mark = block
        .marks
        .iter()
        .find(|mark| mark.end == position - start)?;
    let source = &block.source[mark.clone()];
    let is_first = block.lines().iter().any(|line| line.start == mark.start);
    (has_signs && is_first && !source.contains('\n') && source.ends_with(' '))
        .then_some(start + mark.start)
}

/// The place that the Tab key selects in a table.
enum NextCell {
    Text(Range<usize>),
    NewRow,
    None,
    NoTable,
}

fn next_cell(markdown: &Markdown, position: usize, is_forward: bool) -> NextCell {
    let index = markdown.block_at(position);
    let BlockKind::Table(table) = &markdown.blocks()[index].kind else {
        return NextCell::NoTable;
    };
    let start = markdown.range(index).start;
    let position = position - start;
    let cells = table.rows.concat();
    // The insertion point can be in the white space beside the text of a cell.
    let next = cells.iter().position(|cell| cell.start > position);
    let current = next.unwrap_or(cells.len()).saturating_sub(1);
    let absolute = |cell: &Range<usize>| start + cell.start..start + cell.end;
    if is_forward {
        next.map_or(NextCell::NewRow, |next| {
            NextCell::Text(absolute(&cells[next]))
        })
    } else {
        current.checked_sub(1).map_or(NextCell::None, |cell| {
            NextCell::Text(absolute(&cells[cell]))
        })
    }
}
