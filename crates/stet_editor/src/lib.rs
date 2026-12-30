//! The view that shows the finished form of a Markdown document while the user edits it.
//!
//! Call [`init`] once at the start of the app, and create an [`Editor`] for each
//! document. The view reports changes as [`EditorEvent`]s.

mod actions;
mod block;
mod editor;
mod element;
mod flow;
mod icon;
mod marks;
mod paragraph;
mod style;

pub use stet_core::editing::{InlineFormat, Side};

pub use self::{
    actions::{
        BackTab, Command, Copy, Cut, Delete, EDITOR_CONTEXT, Kill, LineBreak, Move, Movement,
        Paste, PlainLineBreak, Run, SelectAll, ShowCharacterPalette, Tab, Transpose, Yank, init,
    },
    editor::{Copied, Editor, EditorEvent, ScrollPosition},
    marks::{Mark, MarkKind, MarkPosition},
    style::{CalloutColors, Style, TokenColors},
};
