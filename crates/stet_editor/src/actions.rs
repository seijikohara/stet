//! The actions and the keys of the editor.

use gpui_kit::{Action, App, KeyBinding, NoAction, actions};
use stet_core::{
    document::Edit,
    editing::{InlineFormat, Side},
};

/// The key context of the editor.
pub const EDITOR_CONTEXT: &str = "StetEditor";
/// The key context of an editor that waits for the first press of a key.
pub(crate) const WAITING_CONTEXT: &str = "StetEditor waiting";
/// The keys that change the text, and that also operate the controls outside the editor. A
/// waiting editor has no actions for the keys, because an action does not tell whether the
/// key repeats.
const SHARED_KEYS: [&str; 4] = ["enter", "shift-enter", "tab", "shift-tab"];

/// A command that changes the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Adds or removes a format of the selected text.
    Format(InlineFormat),
    /// Adds or removes a link.
    Link,
    /// Changes the lines to a heading with a level from 1 to 6, or to a paragraph.
    Heading(Option<u8>),
    /// Checks or unchecks the task at the insertion point.
    Task,
    /// Moves the list items into the item before them.
    Indent,
    /// Moves the list items out of their outer item.
    Outdent,
    /// Adds a row to the table.
    Row(Side),
    /// Adds a column to the table.
    Column(Side),
    /// Deletes the row of the table at the insertion point.
    DeleteRow,
    /// Deletes the column of the table at the insertion point.
    DeleteColumn,
    /// Adds white space to the source of the table, so that its bars form straight lines.
    AlignTable,
    /// Reverts the last change.
    Undo,
    /// Applies the last reverted change again.
    Redo,
    /// Applies a change in one step, such as the correction of a finding.
    Apply(Edit),
}

/// Runs a [`Command`]. Menus and key bindings use this action.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = stet_editor, no_json)]
pub struct Run(pub Command);

/// A movement of the insertion point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names describe the destinations")]
pub enum Movement {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    /// The start of the text in the visible row, and then the start of the line.
    RowStart,
    /// The end of the visible row.
    RowEnd,
    /// The end of the line in the source.
    LineEnd,
    ParagraphStart,
    ParagraphEnd,
    PageUp,
    PageDown,
    DocumentStart,
    DocumentEnd,
}

/// Moves the insertion point.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = stet_editor, no_json)]
pub struct Move {
    /// The destination.
    pub movement: Movement,
    /// Whether the other end of the selection stays in place.
    pub extends: bool,
}

/// Removes the selection, or the text up to the destination of a movement.
#[derive(Clone, Debug, PartialEq, Eq, Action)]
#[action(namespace = stet_editor, no_json)]
pub struct Delete(pub Movement);

actions!(
    stet_editor,
    [
        /// Copies the selection as text and as HTML.
        Copy,
        /// Copies the selection, and removes it.
        Cut,
        /// Inserts the text of the clipboard. A URL changes the selection to a link.
        Paste,
        /// Selects the whole document.
        SelectAll,
        /// Continues the list, the quote, or the code in a new line.
        LineBreak,
        /// Starts a new line without a mark.
        PlainLineBreak,
        /// Indents the list item or the code, or moves to the next cell.
        Tab,
        /// Reverses the effect of the Tab key.
        BackTab,
        /// Removes the text up to the end of the line, and keeps it for `Yank`.
        Kill,
        /// Inserts the text that `Kill` removed.
        Yank,
        /// Exchanges the characters around the insertion point.
        Transpose,
        /// Opens the emoji and the symbols of macOS.
        ShowCharacterPalette,
    ]
);

/// Registers the keys of the editor. Call the function once at the start of the app.
pub fn init(cx: &mut App) {
    let context = Some(EDITOR_CONTEXT);
    let mut bindings = vec![
        KeyBinding::new("cmd-c", Copy, context),
        KeyBinding::new("cmd-x", Cut, context),
        KeyBinding::new("cmd-v", Paste, context),
        KeyBinding::new("cmd-a", SelectAll, context),
        KeyBinding::new("enter", LineBreak, context),
        KeyBinding::new("shift-enter", PlainLineBreak, context),
        KeyBinding::new("tab", Tab, context),
        KeyBinding::new("shift-tab", BackTab, context),
        KeyBinding::new("ctrl-k", Kill, context),
        KeyBinding::new("ctrl-y", Yank, context),
        KeyBinding::new("ctrl-t", Transpose, context),
        KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, context),
    ];
    let commands = [
        ("cmd-b", Command::Format(InlineFormat::Strong)),
        ("cmd-i", Command::Format(InlineFormat::Emphasis)),
        ("cmd-e", Command::Format(InlineFormat::Code)),
        ("shift-cmd-x", Command::Format(InlineFormat::Strikethrough)),
        ("shift-cmd-k", Command::Link),
        ("ctrl-0", Command::Heading(None)),
        ("ctrl-1", Command::Heading(Some(1))),
        ("ctrl-2", Command::Heading(Some(2))),
        ("ctrl-3", Command::Heading(Some(3))),
        ("ctrl-4", Command::Heading(Some(4))),
        ("ctrl-5", Command::Heading(Some(5))),
        ("ctrl-6", Command::Heading(Some(6))),
        ("cmd-l", Command::Task),
        ("cmd-]", Command::Indent),
        ("cmd-[", Command::Outdent),
        ("ctrl-cmd-up", Command::Row(Side::Before)),
        ("ctrl-cmd-down", Command::Row(Side::After)),
        ("ctrl-cmd-left", Command::Column(Side::Before)),
        ("ctrl-cmd-right", Command::Column(Side::After)),
        ("ctrl-cmd-backspace", Command::DeleteRow),
        ("ctrl-shift-cmd-backspace", Command::DeleteColumn),
        ("cmd-z", Command::Undo),
        ("shift-cmd-z", Command::Redo),
    ];
    bindings.extend(commands.map(|(keys, command)| KeyBinding::new(keys, Run(command), context)));
    // The last value is the same key with the Shift key, which extends the selection.
    let movements = [
        (Movement::Left, "left", "shift-left"),
        (Movement::Right, "right", "shift-right"),
        (Movement::Up, "up", "shift-up"),
        (Movement::Down, "down", "shift-down"),
        (Movement::WordLeft, "alt-left", "shift-alt-left"),
        (Movement::WordRight, "alt-right", "shift-alt-right"),
        (Movement::ParagraphStart, "alt-up", "shift-alt-up"),
        (Movement::ParagraphEnd, "alt-down", "shift-alt-down"),
        (Movement::RowStart, "cmd-left", "shift-cmd-left"),
        (Movement::RowEnd, "cmd-right", "shift-cmd-right"),
        (Movement::DocumentStart, "cmd-up", "shift-cmd-up"),
        (Movement::DocumentEnd, "cmd-down", "shift-cmd-down"),
        (Movement::RowStart, "home", "shift-home"),
        (Movement::RowEnd, "end", "shift-end"),
        (Movement::DocumentStart, "cmd-home", "shift-cmd-home"),
        (Movement::DocumentEnd, "cmd-end", "shift-cmd-end"),
        (Movement::PageUp, "pageup", "shift-pageup"),
        (Movement::PageDown, "pagedown", "shift-pagedown"),
        (Movement::Left, "ctrl-b", "shift-ctrl-b"),
        (Movement::Right, "ctrl-f", "shift-ctrl-f"),
        (Movement::Up, "ctrl-p", "shift-ctrl-p"),
        (Movement::Down, "ctrl-n", "shift-ctrl-n"),
        (Movement::RowStart, "ctrl-a", "shift-ctrl-a"),
        (Movement::RowEnd, "ctrl-e", "shift-ctrl-e"),
    ];
    for (movement, keys, extending_keys) in movements {
        let action = |extends| Move { movement, extends };
        bindings.push(KeyBinding::new(keys, action(false), context));
        bindings.push(KeyBinding::new(extending_keys, action(true), context));
    }
    let deletions = [
        ("backspace", Movement::Left),
        ("shift-backspace", Movement::Left),
        ("delete", Movement::Right),
        ("alt-backspace", Movement::WordLeft),
        ("alt-delete", Movement::WordRight),
        ("cmd-backspace", Movement::RowStart),
        ("cmd-delete", Movement::RowEnd),
        ("ctrl-h", Movement::Left),
        ("ctrl-d", Movement::Right),
    ];
    bindings
        .extend(deletions.map(|(keys, movement)| KeyBinding::new(keys, Delete(movement), context)));
    // The last binding of a key wins.
    let waiting = Some("StetEditor && waiting");
    bindings.extend(SHARED_KEYS.map(|keys| KeyBinding::new(keys, NoAction, waiting)));
    cx.bind_keys(bindings);
}
