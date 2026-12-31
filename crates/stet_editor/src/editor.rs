//! The view: the document, its layout, and the state of the user interface.

mod accessibility;
mod caret;
mod clipboard;
mod input;
mod navigation;
mod pointer;
mod scroll;
#[cfg(test)]
mod tests;
mod toolbar;

use std::{fmt, ops::Range, path::PathBuf};

use gpui_kit::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Render, StatefulInteractiveElement as _,
    Styled as _, Subscription, TextRun, Window,
    accesskit::{Action, Role},
    component::scroll::Scrollbar,
    div, font, point, px,
};
use stet_core::{
    document::{Contents, Document, Selection},
    editing,
    markdown::{BlockKind, Link, Markdown},
};

pub use self::clipboard::Copied;
pub(crate) use self::scroll::Bar;
use self::{
    accessibility::SharedRuns, caret::Blink, clipboard::Clipboard, pointer::Drag, scroll::Follow,
    toolbar::Toolbar,
};
use crate::{
    actions::{Command, EDITOR_CONTEXT, Run, WAITING_CONTEXT},
    block::Setting,
    element::EditorElement,
    flow::{Flow, Placed, Source, Viewport},
    marks::{Mark, MarkKind, MarkPosition, Marks, TextChange},
    style::Style,
};

/// The smallest space beside the column of text.
const SMALLEST_MARGIN: Pixels = px(40.);
/// The space above the first line and below the last one.
const PADDING: Pixels = px(48.);
/// The widest space beside the column that the marks before a line use.
const MARK_MARGIN: Pixels = px(72.);
/// The distance between the marks before a line and the side of the window.
const MARK_INSET: Pixels = px(8.);
/// A text with the usual frequency of the letters. Its average width gives the width of
/// the column.
const SAMPLE: &str = "The reader sees the finished text while the author writes, so the \
                      author finds a problem at the moment when it appears on the page.";

/// The first visible block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollPosition {
    /// The index of the block in [`Markdown::blocks`].
    pub block: usize,
    /// The hidden part of the block.
    pub offset: Pixels,
}

/// A change that the app has to know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorEvent {
    /// The text changed.
    Changed,
    /// The selection or the insertion point changed.
    SelectionChanged,
    /// Another part of the document became visible.
    Scrolled,
    /// The user clicked a link while the Command key was down.
    OpenLink(Link),
    /// The user clicked the text of a mark. The value is the position in the list of
    /// [`Editor::set_marks`].
    ShowMark(usize),
}

/// The places of the text in the last frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct Frame {
    /// The area of the editor in the window.
    pub bounds: Bounds<Pixels>,
    /// The left side of the column, relative to the editor.
    pub left: Pixels,
    /// The width of the column.
    pub width: Pixels,
    pub viewport: Viewport,
    /// The visible blocks.
    pub blocks: Vec<Placed>,
}

impl Frame {
    /// Returns the top left corner of a block in the window.
    pub(crate) fn origin(&self, block: &Placed) -> Point<Pixels> {
        self.bounds.origin + point(self.left, block.top)
    }
}

/// A view that edits a Markdown document.
pub struct Editor {
    document: Document,
    markdown: Markdown,
    folder: Option<PathBuf>,
    style: Style,
    /// The average width of a letter in the current style.
    letter: Option<Pixels>,
    flow: Flow,
    frame: Frame,
    focus: FocusHandle,
    /// Whether the keys go to the editor when the window is active.
    is_focused: bool,
    is_active: bool,
    /// Whether the editor waits for the first press of a key after it got the keyboard. The
    /// key that moved the keyboard to the editor can still be down, and its repeats must not
    /// change the text. A key with an action, such as an arrow key, does not end the wait.
    is_waiting: bool,
    is_focus_mode: bool,
    marks: Marks,
    mark_positions: Vec<MarkPosition>,
    /// Whether the insertion point is at the end of a wrapped row.
    is_row_end: bool,
    /// The horizontal position that the Up and Down keys keep.
    goal: Option<Pixels>,
    follow: Option<Follow>,
    /// The block that keeps its place in the window, and its distance from the top.
    pinned: Option<(usize, Pixels)>,
    reported_scroll: ScrollPosition,
    bar: Bar,
    blink: Blink,
    drag: Option<Drag>,
    pointer: pointer::Pointer,
    clipboard: Clipboard,
    toolbar: Toolbar,
    text_runs: SharedRuns,
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for Editor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Editor")
            .field("folder", &self.folder)
            .field("length", &self.document.text().len())
            .field("selection", &self.document.selection())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Editor {
    /// Creates an empty document.
    pub fn new(style: Style, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let subscriptions = vec![
            cx.on_focus(&focus, window, Self::update_focus),
            cx.on_blur(&focus, window, Self::update_focus),
            cx.observe_window_activation(window, Self::update_focus),
        ];
        let mut editor = Self {
            document: Document::default(),
            markdown: Markdown::parse(""),
            folder: None,
            style,
            letter: None,
            flow: Flow::default(),
            frame: Frame::default(),
            is_focused: focus.is_focused(window),
            is_active: window.is_window_active(),
            is_waiting: true,
            focus,
            is_focus_mode: false,
            marks: Marks::default(),
            mark_positions: Vec::new(),
            is_row_end: false,
            goal: None,
            follow: None,
            pinned: None,
            reported_scroll: ScrollPosition::default(),
            bar: Bar::default(),
            blink: Blink::default(),
            drag: None,
            pointer: pointer::Pointer::default(),
            clipboard: Clipboard::default(),
            toolbar: Toolbar::default(),
            text_runs: SharedRuns::default(),
            _subscriptions: subscriptions,
        };
        editor.show(Document::default());
        editor
    }

    /// Shows another document from its start. `folder` is the folder of the file, and it
    /// resolves the paths of images.
    ///
    /// The function removes the marks. The insertion point is after the front matter.
    pub fn open(&mut self, contents: Contents, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        self.folder = folder;
        self.show(Document::new(contents));
        cx.emit(EditorEvent::SelectionChanged);
        cx.notify();
    }

    fn show(&mut self, mut document: Document) {
        self.markdown = Markdown::parse(document.text());
        let blocks = self.markdown.blocks();
        if blocks
            .first()
            .is_some_and(|block| block.kind == BlockKind::FrontMatter)
        {
            let is_text = |block: &std::sync::Arc<_>| {
                let block: &stet_core::markdown::Block = block;
                !matches!(block.kind, BlockKind::FrontMatter | BlockKind::Blank)
            };
            let index = blocks.iter().position(is_text).unwrap_or(blocks.len() - 1);
            document.move_to(self.markdown.range(index).start, false);
        }
        self.document = document;
        self.marks = Marks::default();
        self.mark_positions.clear();
        self.is_row_end = false;
        self.goal = None;
        self.follow = None;
        self.pinned = None;
        self.drag = None;
        self.hide_toolbar();
        let setting = setting(&self.style, &self.frame, self.folder.as_deref());
        self.flow.open(&self.markdown, setting);
        self.frame.blocks.clear();
    }

    /// Returns the text and the selection.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Returns the blocks of the text.
    pub fn markdown(&self) -> &Markdown {
        &self.markdown
    }

    /// Runs a command at the insertion point. A command without a meaning at this place
    /// has no effect.
    pub fn edit(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let (document, markdown) = (&self.document, &self.markdown);
        let edit = match command {
            Command::Format(format) => editing::toggle_format(document, markdown, format),
            Command::Link => editing::toggle_link(document, markdown),
            Command::Heading(level) => editing::set_heading(document, markdown, level),
            Command::Task => editing::toggle_task(document, markdown, document.selection().head),
            Command::Indent => editing::indent(document, markdown),
            Command::Outdent => editing::outdent(document, markdown),
            Command::Row(side) => editing::insert_row(document, markdown, side),
            Command::Column(side) => editing::insert_column(document, markdown, side),
            Command::DeleteRow => editing::delete_row(document, markdown),
            Command::DeleteColumn => editing::delete_column(document, markdown),
            Command::AlignTable => editing::align_table(document, markdown),
            Command::Apply(edit) => Some(edit),
            Command::Undo => return self.change(Document::undo, window, cx),
            Command::Redo => return self.change(Document::redo, window, cx),
        };
        if let Some(edit) = edit {
            self.change(|document| document.apply(&edit), window, cx);
        }
    }

    /// Records that the file now has these contents.
    pub fn mark_saved(&mut self, contents: Contents, cx: &mut Context<Self>) {
        self.document.mark_saved(contents);
        cx.notify();
    }

    /// Selects UTF-8 for the next save.
    pub fn convert_to_utf8(&mut self, cx: &mut Context<Self>) {
        self.document.convert_to_utf8();
        cx.notify();
    }

    /// Adds the changes that another program made in the file. [`Document::conflicts`] has
    /// the places that both sides changed.
    pub fn merge(&mut self, disk: Contents, cx: &mut Context<Self>) {
        self.document.merge(disk);
        self.update(cx);
    }

    /// Selects one of the two versions of a conflict.
    pub fn resolve_conflict(
        &mut self,
        conflict: usize,
        uses_theirs: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if uses_theirs {
            self.change(|document| document.use_their_version(conflict), window, cx);
        } else {
            self.document.use_own_version(conflict);
            cx.notify();
        }
    }

    /// Selects the version of the user for all conflicts.
    pub fn use_own_versions(&mut self, cx: &mut Context<Self>) {
        self.document.use_own_versions();
        cx.notify();
    }

    /// Selects a range, and scrolls until the range and the text around it are visible.
    pub fn reveal(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.document.select(Selection::over(range));
        self.is_row_end = false;
        self.selection_changed(Follow::Jump, window, cx);
    }

    /// Replaces the marks of the app, such as the findings of the review and the results
    /// of a search.
    pub fn set_marks(&mut self, marks: Vec<Mark>, cx: &mut Context<Self>) {
        self.marks = Marks::new(marks);
        cx.notify();
    }

    /// Changes the colors, the fonts, and the sizes.
    pub fn set_style(&mut self, style: Style, cx: &mut Context<Self>) {
        self.style = style;
        self.letter = None;
        self.invalidate();
        cx.notify();
    }

    /// Dims the text outside the current paragraph, and keeps the current line in the
    /// middle of the window.
    pub fn set_focus_mode(&mut self, is_on: bool, cx: &mut Context<Self>) {
        if self.is_focus_mode != is_on {
            self.is_focus_mode = is_on;
            self.follow = Some(Follow::Caret);
            cx.notify();
        }
    }

    /// Follows the focus. The marks of the current line stay visible while another window
    /// is active, so the text does not move when the user comes back.
    fn update_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = (self.focus.is_focused(window), window.is_window_active());
        if state != (self.is_focused, self.is_active) {
            (self.is_focused, self.is_active) = state;
            if !self.is_focused {
                self.is_waiting = true;
                self.hide_toolbar();
            }
            self.pin(self.document.selection().head);
            self.restart_blink(cx);
            cx.notify();
        }
    }

    /// Changes the document, and updates the view.
    fn change(
        &mut self,
        change: impl FnOnce(&mut Document),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        change(&mut self.document);
        self.update(cx);
        window.invalidate_character_coordinates();
    }

    /// Updates the blocks after a change of the text.
    fn update(&mut self, cx: &mut Context<Self>) {
        let change = self.markdown.update(self.document.text());
        let setting = setting(&self.style, &self.frame, self.folder.as_deref());
        let old = self.flow.update(&change, &self.markdown, setting);
        let new = &self.markdown.blocks()[change.new.clone()];
        let has_changed = !old.is_empty() || !new.is_empty();
        if !self.marks.is_empty() && has_changed {
            let start = if change.new.start < self.markdown.blocks().len() {
                self.markdown.range(change.new.start).start
            } else {
                self.document.text().len()
            };
            self.marks.follow(&TextChange::between(start, &old, new));
        }
        self.is_row_end = false;
        self.goal = None;
        self.follow = Some(Follow::Caret);
        // The positions of the last frame have no meaning in the new text.
        self.text_runs.take();
        self.hide_toolbar();
        self.restart_blink(cx);
        if has_changed {
            cx.emit(EditorEvent::Changed);
        }
        cx.emit(EditorEvent::SelectionChanged);
        cx.notify();
    }

    /// Updates the view after a change of the selection.
    fn selection_changed(&mut self, follow: Follow, window: &mut Window, cx: &mut Context<Self>) {
        self.pin(self.document.selection().head);
        self.follow = Some(follow);
        self.hide_toolbar();
        self.restart_blink(cx);
        window.invalidate_character_coordinates();
        cx.emit(EditorEvent::SelectionChanged);
        cx.notify();
    }

    /// Keeps the block at a position in its place, although the blocks above it can get
    /// another height when their marks become visible or hidden.
    fn pin(&mut self, position: usize) {
        let index = self.markdown.block_at(position);
        let block = self.frame.blocks.iter().find(|block| block.index == index);
        self.pinned = block.map(|block| (index, block.top));
    }

    fn invalidate(&mut self) {
        let setting = setting(&self.style, &self.frame, self.folder.as_deref());
        self.flow.invalidate(setting);
    }

    /// Returns the blocks and the values for their layout.
    fn parts(&mut self) -> (&mut Flow, Source<'_>) {
        // During a drag, the text must not move below the pointer. The editor shows the
        // marks of the new selection when the user releases the button.
        let revealed = match &self.drag {
            Some(drag) => drag.revealed.clone(),
            None => self.is_focused.then(|| self.document.selection().range()),
        };
        let source = Source {
            markdown: &self.markdown,
            setting: setting(&self.style, &self.frame, self.folder.as_deref()),
            revealed,
        };
        (&mut self.flow, source)
    }

    fn letter_width(&mut self, window: &Window) -> Pixels {
        let style = &self.style;
        *self.letter.get_or_insert_with(|| {
            let run = TextRun {
                len: SAMPLE.len(),
                font: font(style.font.clone()),
                ..TextRun::default()
            };
            let system = window.text_system();
            let line = system.layout_line(SAMPLE, style.text_size, &[run], None);
            line.width / SAMPLE.chars().count() as f32
        })
    }

    pub(crate) fn style(&self) -> &Style {
        &self.style
    }

    pub(crate) fn frame(&self) -> &Frame {
        &self.frame
    }
}

fn setting<'a>(
    style: &'a Style,
    frame: &Frame,
    folder: Option<&'a std::path::Path>,
) -> Setting<'a> {
    Setting {
        style,
        width: frame.width,
        margin: (frame.left - MARK_INSET).clamp(px(0.), MARK_MARGIN),
        folder,
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text_runs = SharedRuns::clone(&self.text_runs);
        let editor = cx.weak_entity();
        div()
            .id("editor")
            .role(Role::MultilineTextInput)
            .aria_label("Document")
            .a11y_synthetic_children(move |builder| text_runs.borrow_mut().push(builder))
            .on_a11y_action(Action::SetTextSelection, move |data, window, cx| {
                // The editor can be closed now.
                let _: Result<(), _> = editor.update(cx, |editor, cx| {
                    editor.on_select_accessible(data, window, cx);
                });
            })
            .relative()
            .size_full()
            .key_context(if self.is_waiting {
                WAITING_CONTEXT
            } else {
                EDITOR_CONTEXT
            })
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_first_key))
            .on_action(cx.listener(|editor, Run(command): &Run, window, cx| {
                editor.edit(command.clone(), window, cx);
            }))
            .on_action(cx.listener(Self::on_move))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_kill))
            .on_action(cx.listener(Self::on_yank))
            .on_action(cx.listener(Self::on_transpose))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::on_line_break))
            .on_action(cx.listener(Self::on_plain_line_break))
            .on_action(cx.listener(Self::on_tab))
            .on_action(cx.listener(Self::on_back_tab))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(Self::on_cut))
            .on_action(cx.listener(Self::on_paste))
            .on_action(cx.listener(Self::on_show_character_palette))
            .child(EditorElement::new(cx.entity(), self.toolbar(cx)))
            .child(Scrollbar::vertical(&self.bar))
    }
}

/// The values that the element paints.
impl Editor {
    /// Returns the marks in the window, with their ranges in the document.
    pub(crate) fn visible_marks(&self) -> Vec<(Range<usize>, MarkKind)> {
        let blocks = &self.frame.blocks;
        let (Some(first), Some(last)) = (blocks.first(), blocks.last()) else {
            return Vec::new();
        };
        let range = first.start..self.markdown.range(last.index).end;
        let marks = self.marks.within(range);
        marks
            .map(|(_, mark)| (mark.range.clone(), mark.kind))
            .collect()
    }

    /// Returns the area of the insertion point, relative to the editor.
    pub(crate) fn visible_caret(&self) -> Option<Bounds<Pixels>> {
        let caret = self.caret();
        let index = self.markdown.block_at(caret.index);
        let block = self
            .frame
            .blocks
            .iter()
            .find(|block| block.index == index)?;
        let area = block
            .layout
            .caret_line(caret.minus(block.start), block.scroll)?;
        let is_hidden = block.layout.wide.is_some_and(|wide| {
            block.layout.is_wide_at(caret.index - block.start)
                && (area.left() < wide.bounds.left() || area.left() > wide.bounds.right())
        });
        (self.shows_caret() && !is_hidden).then(|| area + point(self.frame.left, block.top))
    }

    /// Returns the only paragraph with the usual opacity in the focus mode.
    pub(crate) fn current_block(&self) -> Option<usize> {
        self.is_focus_mode
            .then(|| self.markdown.block_at(self.document.selection().head))
    }
}
