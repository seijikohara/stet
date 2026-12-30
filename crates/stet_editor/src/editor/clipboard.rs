//! Copy, cut, and paste.

use std::rc::Rc;

use gpui_kit::{App, ClipboardItem, Context, Window};
use stet_core::{document::Motion, editing, export};

use super::Editor;
use crate::actions::{Command, Copy, Cut, Paste};

/// The selection in two forms for the clipboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copied {
    /// The Markdown text.
    pub text: String,
    /// The finished form for apps that accept text with formats.
    pub html: String,
}

/// A function that writes to the clipboard.
type Write = Rc<dyn Fn(Copied, &mut App)>;

#[derive(Default)]
pub(super) struct Clipboard {
    write: Option<Write>,
    /// The text that the Control-K key removed. macOS keeps it outside the clipboard.
    pub killed: String,
}

impl Editor {
    /// Replaces the function that writes to the clipboard.
    ///
    /// GPUI can write only the text. An app that has access to the clipboard of macOS
    /// can write the HTML too.
    pub fn set_clipboard(&mut self, write: impl Fn(Copied, &mut App) + 'static) {
        self.clipboard.write = Some(Rc::new(write));
    }

    fn copied(&self) -> Copied {
        let selection = self.document.selection().range();
        Copied {
            text: self.document.selected_text().to_owned(),
            html: export::html_fragment(&self.markdown, &selection),
        }
    }

    pub(super) fn on_copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        // Without a selection, the clipboard keeps its contents.
        if self.document.selection().is_empty() {
            return;
        }
        let copied = self.copied();
        match self.clipboard.write.clone() {
            Some(write) => write(copied, cx),
            None => cx.write_to_clipboard(ClipboardItem::new_string(copied.text)),
        }
    }

    pub(super) fn on_cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.document.selection().is_empty() {
            self.on_copy(&Copy, window, cx);
            self.change(|document| document.delete(Motion::Left), window, cx);
        }
    }

    pub(super) fn on_paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.insert_from_clipboard(&text, window, cx);
        }
    }

    /// Inserts a text, or changes the selection to a link when the text is a URL.
    pub(super) fn insert_from_clipboard(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match editing::link_to(&self.document, &self.markdown, text) {
            Some(edit) => self.edit(Command::Apply(edit), window, cx),
            None => self.change(|document| document.insert(text), window, cx),
        }
    }
}
