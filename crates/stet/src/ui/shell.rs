//! The window with the title bar, the sidebar, the document, and the panel.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use futures_channel::oneshot;
use gpui_kit::{
    App, AppContext as _, AsyncWindowContext, Context, Entity, ExternalPaths, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render,
    Styled as _, Subscription, Task, Window,
    component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use stet_core::{document::Encoding, export, library::Page};
use stet_macos::PrintTarget;

use super::{
    dialogs,
    document::{self, CloseTabRequest, DocumentPane},
    notices,
    panel::{Panel, PanelPage},
    sidebar::{Sidebar, SidebarPage},
};
use crate::{
    actions::{
        About, CloseTab, CloseWindow, ConvertToUtf8, CopyHtml, CopyPlainText, ExportHtml,
        ExportPdf, GoToFile, GoToHeading, LargerText, Minimize, NewDocument, NextTab, OpenFile,
        OpenFolder, PreviousTab, Print, Quit, Refresh, Rename, ResetTextSize, Save, SaveAs,
        ShowCommands, ShowFiles, ShowFindings, ShowInFinder, ShowLinks, ShowOutline, ShowProblems,
        ShowSearch, ShowSettings, SmallerText, SwitchFolder, ToggleFocusMode, TogglePanel,
        ToggleReview, ToggleSidebar, UndoFileChanges, WINDOW_CONTEXT, Zoom,
    },
    environment::Environment,
    model::{
        Pending, Tab, Workspace, WorkspaceEvent, after_save, tab::Location, workspace::Target,
    },
    settings::{Settings, Values},
    theme,
};

pub const SIDEBAR_WIDTH: f32 = 240.;
const PANEL_WIDTH: f32 = 280.;
/// The document needs this width beside the sidebar and the panel.
const DOCUMENT_WIDTH: f32 = 480.;
/// The longest time in which macOS waits for the writes at the end of the app. The window
/// does not react during this time, and a network folder can need much longer.
const LAST_SAVE_LIMIT: Duration = Duration::from_secs(2);
/// The time after which a closed dialog has returned the keyboard. GPUI Kit needs 250
/// milliseconds.
const DIALOG_EXIT: Duration = Duration::from_millis(300);
/// The name that GPUI uses to show the area for dropped files.
const DROP_GROUP: &str = "window";

/// The kind of a file that the user exports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Html,
    Pdf,
}

impl ExportFormat {
    const fn extension(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Pdf => "pdf",
        }
    }
}

/// The content of the window.
pub struct Shell {
    focus: FocusHandle,
    workspace: Entity<Workspace>,
    sidebar: Entity<Sidebar>,
    document: Entity<DocumentPane>,
    panel: Entity<Panel>,
    is_focus_mode: bool,
    /// Whether the window has space for the panel.
    has_panel_space: bool,
    /// Whether the window closes by itself after the last save.
    is_closing: bool,
    /// Whether a print command did not end yet. A second dialog would only wait behind the
    /// first one.
    is_printing: bool,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Shell {
    /// Creates the content of the window, and opens the documents of the last session.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let workspace = cx.new(Workspace::new);
        let document = cx.new(|cx| DocumentPane::new(workspace.clone(), window, cx));
        let subscriptions = vec![
            cx.observe_window_appearance(window, |_, window, cx| {
                theme::apply(window.appearance(), cx);
                // The editor has its own copy of the colors.
                cx.refresh_windows();
                Settings::touch(cx);
            }),
            // macOS reports no change on some network volumes.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.workspace
                        .update(cx, |workspace, cx| workspace.refresh(cx));
                }
            }),
            cx.observe_global::<Settings>(|_, cx| cx.notify()),
            cx.on_focus_lost(window, Self::keep_focus),
            cx.subscribe_in(&workspace, window, Self::handle),
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.subscribe_in(&document, window, |this, _, request, window, cx| {
                let CloseTabRequest(index) = request;
                this.close_tab(*index, window, cx);
            }),
        ];
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |shell, cx| shell.can_close(window, cx))
                .unwrap_or(true)
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        workspace.update(cx, |workspace, cx| workspace.restore_session(window, cx));
        Self {
            focus,
            sidebar: cx.new(|cx| Sidebar::new(workspace.clone(), window, cx)),
            document,
            panel: cx.new(|cx| Panel::new(workspace.clone(), cx)),
            workspace,
            is_focus_mode: false,
            has_panel_space: true,
            is_closing: false,
            is_printing: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn workspace(&self) -> &Entity<Workspace> {
        &self.workspace
    }

    pub fn is_focus_mode(&self) -> bool {
        self.is_focus_mode
    }

    /// Returns whether the sidebar has a content.
    pub(super) fn has_folder(&self, cx: &App) -> bool {
        let workspace = self.workspace.read(cx);
        workspace.folder().is_some() || workspace.is_reading()
    }

    pub(super) fn shows_sidebar(&self, cx: &App) -> bool {
        self.has_folder(cx) && !self.is_focus_mode && !Settings::get(cx).hides_sidebar
    }

    pub(super) fn shows_panel(&self, cx: &App) -> bool {
        !self.is_focus_mode
            && self.has_panel_space
            && !Settings::get(cx).hides_panel
            && self.workspace.read(cx).active().is_some()
    }

    fn active(&self, cx: &App) -> Option<Entity<Tab>> {
        self.workspace.read(cx).active().cloned()
    }

    fn handle(
        &mut self,
        _: &Entity<Workspace>,
        event: &WorkspaceEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            WorkspaceEvent::Changed => self.update_window(window, cx),
            WorkspaceEvent::Activated => {
                self.apply_focus_mode(cx);
                self.focus_document(window, cx);
            }
            WorkspaceEvent::Trashed => {
                self.apply_focus_mode(cx);
                // The next press of the command must not delete text in another document.
                if !self.sidebar.read(cx).is_in_files(window, cx) {
                    self.focus_document(window, cx);
                }
            }
            WorkspaceEvent::Indexed => {}
            // The view of the document shows it.
            WorkspaceEvent::Document(_) => return,
            WorkspaceEvent::RestoreSkipped => {
                let workspace = self.workspace.downgrade();
                notices::offer_documents(window, cx, move |window, cx| {
                    // The window can be closed.
                    let _ = workspace.update(cx, |workspace, cx| {
                        workspace.open_skipped_session(window, cx);
                    });
                });
            }
            WorkspaceEvent::FilesChanged {
                title,
                explanation,
                can_undo,
            } => {
                let (title, explanation) = (title.clone(), explanation.clone());
                let shell = cx.weak_entity();
                let undo = move |window: &mut Window, cx: &mut App| {
                    // The window can be closed.
                    let _ = shell.update(cx, |shell, cx| shell.undo_file_changes(window, cx));
                };
                notices::report_changes(title, explanation, *can_undo, window, cx, undo);
            }
            WorkspaceEvent::EncodingNeeded {
                path,
                target,
                previews,
            } => dialogs::encoding::ask(&self.workspace, path, target, previews, window, cx),
            WorkspaceEvent::Failed { title, message } => {
                notices::show_error(title.clone(), message, window, cx);
            }
        }
        cx.notify();
    }

    /// Moves the keyboard to the text, or to the window without a document.
    fn focus_document(&self, window: &mut Window, cx: &mut App) {
        match self.active(cx) {
            Some(tab) => tab.read(cx).editor().focus_handle(cx).focus(window, cx),
            None => self.focus.focus(window, cx),
        }
    }

    /// Moves the keyboard to the document after the element with the keyboard disappeared.
    /// The shortcuts work only while an element of the window has the keyboard.
    fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // An open dialog keeps the keyboard itself.
        if window.has_active_dialog(cx) {
            return;
        }
        if window.focused(cx).is_some() {
            self.focus_document(window, cx);
            // GPUI draws no frame for the new focus.
            window.defer(cx, |window, _| window.refresh());
            return;
        }
        // A dialog that closes returns the keyboard itself. The element that had the keyboard
        // before the dialog can be gone.
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(DIALOG_EXIT).await;
            // The window can be closed.
            let _ = this.update_in(cx, |this, window, cx| {
                let focused = window.focused(cx);
                let is_visible = focused.is_some_and(|focused| focused.is_rendered(window));
                if !is_visible && !window.has_active_dialog(cx) {
                    this.focus_document(window, cx);
                }
            });
        })
        .detach();
    }

    /// Shows the state of the document in the title of the window and in the Dock.
    fn update_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active(cx);
        let tab = tab.as_ref().map(|tab| tab.read(cx));
        let title = tab.map_or("Stet".into(), Tab::name);
        window.set_window_title(&title);
        window.set_window_edited(tab.is_some_and(|tab| tab.is_modified(cx)));
        let path = tab.filter(|tab| !tab.is_draft()).map(Tab::path);
        window.set_document_path(path);
    }

    /// Opens files and folders. A window has one folder, so only the first one opens.
    pub fn open(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let (folders, files): (Vec<_>, Vec<_>) = paths.into_iter().partition(|path| path.is_dir());
        self.workspace.update(cx, |workspace, cx| {
            if let Some(folder) = folders.into_iter().next() {
                workspace.open_folder(folder, cx);
            }
            for file in files {
                workspace.open_file(file, Target::Unchanged, window, cx);
            }
        });
    }

    fn select_paths(&mut self, folders: bool, window: &mut Window, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: !folders,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = selection.await {
                // The window can be closed.
                let _ = this.update_in(cx, |this, window, cx| this.open(paths, window, cx));
            }
        })
        .detach();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.active(cx) else {
            return;
        };
        if tab.read(cx).is_draft() {
            self.save_as(cx);
        } else {
            tab.update(cx, |tab, cx| tab.save(cx));
        }
    }

    /// Asks for a file, and writes the document to it.
    pub(super) fn save_as(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active(cx) {
            self.save_tab_as(tab, cx).detach();
        }
    }

    /// Asks for a file. The task ends after the save, or when the user cancels.
    fn save_tab_as(&self, tab: Entity<Tab>, cx: &mut Context<Self>) -> Task<()> {
        let (folder, name) = suggested_file(tab.read(cx), "md");
        let selection = cx.prompt_for_new_path(&folder, Some(&name));
        let workspace = self.workspace.clone();
        cx.spawn(async move |_, cx| {
            if let Ok(Ok(Some(path))) = selection.await {
                workspace
                    .update(cx, |workspace, cx| workspace.save_as(&tab, path, cx))
                    .await;
            }
        })
    }

    fn export(&mut self, format: ExportFormat, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active(cx) else {
            return;
        };
        let (folder, name) = suggested_file(tab.read(cx), format.extension());
        let selection = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = selection.await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.export_to(&tab, path, format, window, cx);
                });
            }
        })
        .detach();
    }

    /// Writes a document as a web page or as a PDF file.
    pub fn export_to(
        &mut self,
        tab: &Entity<Tab>,
        path: PathBuf,
        format: ExportFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = Self::create_page(tab, format == ExportFormat::Pdf, cx);
        let title = tab.read(cx).name();
        cx.spawn_in(window, async move |_, cx| {
            let page = page.await;
            let result = match format {
                ExportFormat::Html => {
                    let writing = cx.background_spawn({
                        let path = path.clone();
                        async move { std::fs::write(&path, page.html) }
                    });
                    writing.await.map_err(|error| error.to_string())
                }
                ExportFormat::Pdf => print(&page.html, &title, PrintTarget::Pdf(path.clone()), cx)
                    .await
                    .map(|_| ()),
            };
            let _ = cx.update(|window, cx| {
                let name = crate::format::name(&path);
                let images = crate::format::count(page.linked_images.len(), "image");
                match (result, format) {
                    (Ok(()), _) if page.linked_images.is_empty() => {
                        notices::confirm(format!("Exported {name}"), window, cx);
                    }
                    (Ok(()), ExportFormat::Html) => notices::inform(
                        format!(
                            "Exported {name}. The page links to {images} that it does not contain"
                        ),
                        window,
                        cx,
                    ),
                    (Ok(()), ExportFormat::Pdf) => notices::inform(
                        format!("Exported {name}. The file does not contain {images}"),
                        window,
                        cx,
                    ),
                    (Err(error), _) => {
                        notices::show_error(
                            format!("Stet cannot export {name}"),
                            error,
                            window,
                            cx,
                        );
                    }
                }
            });
        })
        .detach();
    }

    /// Shows the print dialog of macOS for the active document.
    fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active(cx).filter(|_| !self.is_printing) else {
            return;
        };
        self.is_printing = true;
        let page = Self::create_page(&tab, true, cx);
        let title = tab.read(cx).name();
        cx.spawn_in(window, async move |this, cx| {
            let page = page.await;
            let result = print(&page.html, &title, PrintTarget::Printer, cx).await;
            // The window can be closed.
            let _ = this.update_in(cx, |this, window, cx| {
                this.is_printing = false;
                match result {
                    Err(error) => {
                        let title = format!("Stet cannot print {title}");
                        notices::show_error(title, error, window, cx);
                    }
                    Ok(true) if !page.linked_images.is_empty() => {
                        let images = crate::format::count(page.linked_images.len(), "image");
                        notices::inform(format!("The pages do not contain {images}"), window, cx);
                    }
                    Ok(_) => {}
                }
            });
        })
        .detach();
    }

    /// Returns a document as a web page with its images. An offline page makes no requests.
    fn create_page(tab: &Entity<Tab>, is_offline: bool, cx: &App) -> Task<export::HtmlExport> {
        let tab = tab.read(cx);
        let editor = tab.editor().read(cx);
        let (text, markdown) = (
            editor.document().text().to_owned(),
            editor.markdown().clone(),
        );
        let path = tab.path().to_owned();
        cx.background_spawn(async move {
            // The outline of the document can be older than its text.
            let page = Page::new(&path, &text, &markdown);
            let folder = path.parent().map(Path::to_owned).unwrap_or_default();
            let options = export::HtmlOptions {
                images: export::Images::Embedded { folder },
                allows_html: false,
                is_offline,
            };
            export::html_document(&page, &markdown, &options)
        })
    }

    /// Copies the selection, or the complete document without a selection.
    fn copy(&mut self, has_formats: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active(cx) else {
            return;
        };
        let editor = tab.read(cx).editor().read(cx);
        let selection = editor.document().selection().range();
        let range = if selection.is_empty() {
            0..editor.document().text().len()
        } else {
            selection
        };
        let text = export::plain_text(editor.markdown(), &range);
        if has_formats {
            let html = export::html_fragment(editor.markdown(), &range);
            (Environment::get(cx).copy_html)(&html, &text);
            notices::confirm("Copied as HTML", window, cx);
        } else {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            notices::confirm("Copied as plain text", window, cx);
        }
    }

    /// Closes a document of a tab. The app asks about text that no file contains.
    pub(super) fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.workspace.read(cx).tabs().nth(index).cloned() else {
            return;
        };
        let state = tab.read(cx);
        // To close a draft deletes its file.
        let must_ask = if state.is_draft() {
            state.is_modified(cx)
        } else {
            state.pending(cx) == Pending::Decision
        };
        if must_ask {
            dialogs::close::ask(&cx.entity(), tab, window, cx);
        } else if state.is_draft() || state.pending(cx) == Pending::Nothing {
            self.discard_tab(&tab, cx);
        } else {
            Self::close_after_save(tab, window, cx);
        }
    }

    /// Saves a document as the answer to a question, and then closes it. The document
    /// stays open after an error, and when the user selects no file for a draft.
    pub(super) fn save_and_close_tab(
        &mut self,
        tab: Entity<Tab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !tab.read(cx).is_draft() {
            tab.update(cx, Tab::save_own_version);
            Self::close_after_save(tab, window, cx);
            return;
        }
        let naming = self.save_tab_as(tab.clone(), cx);
        cx.spawn_in(window, async move |this, cx| {
            naming.await;
            // The window can be closed.
            let _ = this.update_in(cx, |_, window, cx| {
                if !tab.read(cx).is_draft() {
                    Self::close_after_save(tab, window, cx);
                }
            });
        })
        .detach();
    }

    fn close_after_save(tab: Entity<Tab>, window: &Window, cx: &Context<Self>) {
        after_save(
            vec![tab.clone()],
            window,
            cx,
            move |this, is_saved, _, cx| {
                if is_saved {
                    this.discard_tab(&tab, cx);
                }
            },
        );
    }

    /// Closes a document without a save.
    pub(super) fn discard_tab(&mut self, tab: &Entity<Tab>, cx: &mut Context<Self>) {
        self.workspace.update(cx, |workspace, cx| {
            let index = workspace.tabs().position(|open| open == tab);
            if let Some(index) = index {
                workspace.close(index, cx);
            }
        });
    }

    fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (count, index) = {
            let workspace = self.workspace.read(cx);
            (workspace.tabs().len(), workspace.active_index())
        };
        if count == 0 {
            self.close(window, cx);
        } else {
            self.close_tab(index, window, cx);
        }
    }

    fn step_tab(&mut self, distance: isize, cx: &mut Context<Self>) {
        self.workspace.update(cx, |workspace, cx| {
            let count = workspace.tabs().len();
            if count > 0 {
                let index = workspace.active_index().cast_signed() + distance;
                workspace.activate(index.rem_euclid(count.cast_signed()).cast_unsigned(), cx);
            }
        });
    }

    fn toggle_focus_mode(&mut self, cx: &mut Context<Self>) {
        self.is_focus_mode = !self.is_focus_mode;
        self.apply_focus_mode(cx);
        cx.notify();
    }

    fn apply_focus_mode(&self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active(cx) {
            let editor = tab.read(cx).editor().clone();
            editor.update(cx, |editor, cx| {
                editor.set_focus_mode(self.is_focus_mode, cx)
            });
        }
    }

    fn show_sidebar(&mut self, page: SidebarPage, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.read(cx).folder().is_none() {
            self.select_paths(true, window, cx);
            return;
        }
        self.is_focus_mode = false;
        self.apply_focus_mode(cx);
        Settings::update(cx, |values| values.hides_sidebar = false);
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.show(page, window, cx));
        cx.notify();
    }

    fn show_panel(&mut self, page: PanelPage, cx: &mut Context<Self>) {
        self.is_focus_mode = false;
        self.apply_focus_mode(cx);
        Settings::update(cx, |values| values.hides_panel = false);
        self.panel.update(cx, |panel, cx| panel.show(page, cx));
        cx.notify();
    }

    /// Returns whether macOS can end the app now. The app writes the documents before the
    /// function returns, so a logout does not stop because of a save. Only a save that
    /// needs more than two seconds stops the logout. A replacement in the folder stops
    /// after its current file, and a rename continues to its end. A failed rename also stops
    /// the logout.
    ///
    /// If the function returns `false`, the window shows a question or a problem, or it
    /// closes after the last save.
    pub fn can_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // All files share the limit. A document cannot save its text while a command changes
        // its file.
        let deadline = cx.background_executor().now() + LAST_SAVE_LIMIT;
        let is_complete = self.workspace.update(cx, |workspace, cx| {
            workspace.stop_changes_before(deadline, cx)
        });
        for tab in self.tabs(cx) {
            tab.update(cx, |tab, cx| tab.save_now(deadline, cx));
        }
        let can_quit = is_complete && self.can_close(window, cx);
        if !can_quit {
            // The user can be in another app.
            cx.activate(true);
            window.activate_window();
        }
        can_quit
    }

    fn tabs(&self, cx: &App) -> Vec<Entity<Tab>> {
        self.workspace.read(cx).tabs().cloned().collect()
    }

    /// Returns whether the window can close now. The app first writes all documents.
    fn can_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let has_unsaved = self.tabs(cx).iter().any(|tab| tab.read(cx).is_unsaved(cx));
        if self.is_closing && (has_unsaved || self.workspace.read(cx).is_changing_files()) {
            return false;
        }
        self.can_close_without(Vec::new(), window, cx)
    }

    /// Returns whether the window can close now without the text of the `discarded`
    /// documents. The app asks about the other documents, or it writes them first.
    fn can_close_without(
        &mut self,
        discarded: Vec<Entity<Tab>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.workspace
            .update(cx, |workspace, cx| workspace.save_session(cx));
        let mut questions = self.tabs(cx);
        questions.retain(|tab| {
            !discarded.contains(tab) && tab.read(cx).pending(cx) == Pending::Decision
        });
        if questions.is_empty() {
            return self.save_all_and_close(discarded, window, cx);
        }
        dialogs::close::ask_before_quit(&cx.entity(), questions, discarded, window, cx);
        false
    }

    /// Stops the changes of files, writes all documents without the `discarded` ones, and
    /// then closes the window. Returns whether the window can close now. The window stays
    /// open after a failed rename, and shows the error.
    fn save_all_and_close(
        &mut self,
        discarded: Vec<Entity<Tab>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let changes = self
            .workspace
            .update(cx, |workspace, _| workspace.stop_changes());
        if !changes.is_empty() {
            self.is_closing = true;
            cx.spawn_in(window, async move |this, cx| {
                let mut is_complete = true;
                for change in changes {
                    // The window can be closed.
                    is_complete &= change.await.unwrap_or(true);
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    this.is_closing = false;
                    if is_complete && this.save_all_and_close(discarded, window, cx) {
                        window.remove_window();
                    }
                });
            })
            .detach();
            return false;
        }
        let mut tabs = self.tabs(cx);
        tabs.retain(|tab| !discarded.contains(tab));
        if !tabs.iter().any(|tab| tab.read(cx).is_unsaved(cx)) {
            self.end_session(cx);
            return true;
        }
        self.is_closing = true;
        after_save(tabs, window, cx, move |this, is_saved, window, cx| {
            this.is_closing = false;
            if !is_saved {
                this.show_problem(cx);
                return;
            }
            // The user can open or change a document during the save.
            if this.can_close_without(discarded, window, cx) {
                window.remove_window();
            }
        });
        false
    }

    fn end_session(&self, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |workspace, cx| workspace.end_session(cx));
    }

    /// Shows a document that needs a decision. The band above its text explains why.
    fn show_problem(&self, cx: &mut Context<Self>) {
        self.workspace.update(cx, |workspace, cx| {
            let index = workspace
                .tabs()
                .position(|tab| tab.read(cx).pending(cx) == Pending::Decision);
            if let Some(index) = index {
                workspace.activate(index, cx);
            }
        });
    }

    /// Closes the window after the question about `tabs`. An earlier answer gave the
    /// `discarded` documents.
    pub(super) fn close_with_answer(
        &mut self,
        tabs: &[Entity<Tab>],
        saves: bool,
        mut discarded: Vec<Entity<Tab>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if saves {
            for tab in tabs {
                tab.update(cx, Tab::save_own_version);
            }
        } else {
            discarded.extend_from_slice(tabs);
        }
        if self.save_all_and_close(discarded, window, cx) {
            window.remove_window();
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_close(window, cx) {
            window.remove_window();
        }
    }

    fn undo_file_changes(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.read(cx).can_undo_changes() {
            self.workspace
                .update(cx, |workspace, cx| workspace.undo_changes(window, cx));
        } else {
            notices::inform("No changes of files to undo", window, cx);
        }
    }

    fn convert_to_utf8(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active(cx) else {
            return;
        };
        let encoding = tab.read(cx).format(cx).encoding;
        if matches!(encoding, Encoding::Utf8 | Encoding::Utf8WithMark) {
            notices::inform("The document already uses UTF-8", window, cx);
        } else {
            tab.update(cx, Tab::convert_to_utf8);
        }
    }

    /// Adds the commands that work without a document.
    fn add_app_commands<E: gpui_kit::InteractiveElement>(element: E, cx: &mut Context<Self>) -> E {
        element
            .on_action(cx.listener(|this, _: &Quit, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                this.close_active_tab(window, cx);
            }))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .on_action(|_: &About, window, cx| dialogs::settings::about(window, cx))
            .on_action(cx.listener(|this, _: &ShowSettings, window, cx| {
                dialogs::settings::open(this.workspace.read(cx).kept().clone(), window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewDocument, window, cx| {
                this.workspace
                    .update(cx, |workspace, cx| workspace.new_document(None, window, cx));
            }))
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| {
                this.select_paths(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| {
                this.select_paths(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchFolder, window, cx| {
                this.show_folders(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| {
                this.workspace
                    .update(cx, |workspace, cx| workspace.refresh(cx));
            }))
            .on_action(cx.listener(|this, _: &UndoFileChanges, window, cx| {
                this.undo_file_changes(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowFiles, window, cx| {
                this.show_sidebar(SidebarPage::Files, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowSearch, window, cx| {
                this.show_sidebar(SidebarPage::Search, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowProblems, window, cx| {
                this.show_sidebar(SidebarPage::Problems, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.is_focus_mode = false;
                this.apply_focus_mode(cx);
                Settings::update(cx, |values| values.hides_sidebar = !values.hides_sidebar);
            }))
            .on_action(|_: &LargerText, _, cx| {
                Settings::update(cx, |values| values.change_text_size(true));
            })
            .on_action(|_: &SmallerText, _, cx| {
                Settings::update(cx, |values| values.change_text_size(false));
            })
            .on_action(|_: &ResetTextSize, _, cx| {
                Settings::update(cx, Values::reset_text_size);
            })
            .on_action(cx.listener(|this, _: &ShowCommands, window, cx| {
                this.show_commands(window, cx);
            }))
            .on_action(cx.listener(|this, _: &GoToFile, window, cx| this.show_files(window, cx)))
    }

    /// Adds the commands that need a document. macOS disables their menu items in a
    /// window without a document.
    fn add_document_commands<E: gpui_kit::InteractiveElement>(
        &self,
        element: E,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> E {
        document::add_commands(&self.document, element, window)
            .on_action(cx.listener(|this, _: &Save, _, cx| this.save(cx)))
            .on_action(cx.listener(|this, _: &SaveAs, _, cx| this.save_as(cx)))
            .on_action(cx.listener(|this, _: &Rename, window, cx| {
                if let Some(tab) = this.active(cx).filter(|tab| !tab.read(cx).is_draft()) {
                    let path = tab.read(cx).path().to_owned();
                    dialogs::rename::open(&this.workspace, path, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ConvertToUtf8, window, cx| {
                this.convert_to_utf8(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowInFinder, _, cx| {
                if let Some(tab) = this.active(cx) {
                    stet_macos::reveal_in_finder(tab.read(cx).path());
                }
            }))
            .on_action(cx.listener(|this, _: &ExportHtml, window, cx| {
                this.export(ExportFormat::Html, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ExportPdf, window, cx| {
                this.export(ExportFormat::Pdf, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Print, window, cx| this.print(window, cx)))
            .on_action(cx.listener(|this, _: &CopyHtml, window, cx| this.copy(true, window, cx)))
            .on_action(cx.listener(|this, _: &CopyPlainText, window, cx| {
                this.copy(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| this.step_tab(1, cx)))
            .on_action(cx.listener(|this, _: &PreviousTab, _, cx| this.step_tab(-1, cx)))
            .on_action(cx.listener(|this, _: &ShowOutline, _, cx| {
                this.show_panel(PanelPage::Outline, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowLinks, _, cx| {
                this.show_panel(PanelPage::Links, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowFindings, _, cx| {
                this.show_panel(PanelPage::Review, cx);
            }))
            .on_action(cx.listener(|this, _: &TogglePanel, _, cx| {
                this.is_focus_mode = false;
                this.apply_focus_mode(cx);
                Settings::update(cx, |values| values.hides_panel = !values.hides_panel);
            }))
            .on_action(|_: &ToggleReview, _, cx| {
                Settings::update(cx, |values| values.shows_review = !values.shows_review);
            })
            .on_action(cx.listener(|this, _: &ToggleFocusMode, _, cx| {
                this.toggle_focus_mode(cx);
            }))
            .on_action(cx.listener(|this, _: &GoToHeading, window, cx| {
                this.show_headings(window, cx);
            }))
    }
}

/// Prints a page, and returns whether the user did not cancel.
async fn print(
    html: &str,
    title: &str,
    target: PrintTarget,
    cx: &mut AsyncWindowContext,
) -> Result<bool, String> {
    let (sender, answer) = oneshot::channel();
    let finish = Box::new(move |result| {
        // The window can be closed.
        let _ = sender.send(result);
    });
    let started = cx.update(|window, cx| {
        (Environment::get(cx).print_html)(html, title, window, target, finish);
    });
    // Without its window, the command ends as if the user canceled it.
    match started {
        Ok(()) => answer.await.unwrap_or(Ok(false)),
        Err(_) => Ok(false),
    }
}

/// Returns the folder and the name for the dialog that creates a file.
fn suggested_file(tab: &Tab, extension: &str) -> (PathBuf, String) {
    let folder = match tab.location() {
        Location::File(path) => path.parent().map(Path::to_owned),
        Location::Draft { folder, .. } => folder.clone(),
    };
    let folder = folder
        .or_else(std::env::home_dir)
        .unwrap_or_else(|| PathBuf::from("/"));
    let stem = match tab.location() {
        Location::File(path) => crate::format::stem(path),
        // The first heading is the most probable name.
        Location::Draft { name, .. } => {
            let heading = tab.page().headings.first();
            let words = heading.map(|heading| heading.anchor.clone());
            words
                .filter(|words| !words.is_empty())
                .unwrap_or_else(|| name.to_string())
        }
    };
    (folder, format!("{stem}.{extension}"))
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shows_sidebar = self.shows_sidebar(cx);
        let sidebar_width = if shows_sidebar { SIDEBAR_WIDTH } else { 0. };
        self.has_panel_space =
            window.viewport_size().width >= px(sidebar_width + DOCUMENT_WIDTH + PANEL_WIDTH);
        let shows_panel = self.shows_panel(cx);
        let has_document = self.workspace.read(cx).active().is_some();
        let theme = cx.theme();
        let (background, foreground, accent) = (theme.background, theme.foreground, theme.primary);
        let (side, border) = (theme.sidebar, theme.sidebar_border);
        let content = div()
            .id("window")
            .group(DROP_GROUP)
            .key_context(WINDOW_CONTEXT)
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.open(paths.paths().to_vec(), window, cx);
            }));
        let content = Self::add_app_commands(content, cx);
        let content = if has_document {
            self.add_document_commands(content, window, cx)
        } else {
            content
        };
        content
            // The sidebar continues below the title bar up to the top of the window.
            .when(shows_sidebar, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(SIDEBAR_WIDTH))
                        .bg(side)
                        .border_r_1()
                        .border_color(border),
                )
            })
            .child(
                v_flex().size_full().child(self.render_title_bar(cx)).child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .items_stretch()
                        .when(shows_sidebar, |this| {
                            this.child(
                                div()
                                    .flex_none()
                                    .w(px(SIDEBAR_WIDTH))
                                    .child(self.sidebar.clone()),
                            )
                        })
                        .child(div().flex_1().min_w_0().child(self.document.clone()))
                        .when(shows_panel, |this| {
                            this.child(
                                div()
                                    .flex_none()
                                    .w(px(PANEL_WIDTH))
                                    .border_l_1()
                                    .border_color(border)
                                    .child(self.panel.clone()),
                            )
                        }),
                ),
            )
            .child(
                div()
                    .absolute()
                    .inset_2()
                    .invisible()
                    .rounded_lg()
                    .border_2()
                    .border_color(accent)
                    .bg(accent.opacity(0.08))
                    .group_drag_over::<ExternalPaths>(DROP_GROUP, |style| style.visible()),
            )
    }
}
