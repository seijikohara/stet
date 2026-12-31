//! The tree with the documents and the images of the folder.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _, h_flex,
        menu::{ContextMenuExt as _, PopupMenuItem},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    actions::{CollapseRow, ExpandRow, NewDocument, Remove, WINDOW_CONTEXT, dispatch},
    assets::IconName,
    format,
    model::{
        Workspace,
        tree::{Row, RowKind, rows},
        workspace::Target,
    },
    theme::BODY,
    ui::{
        dialogs,
        elements::{caption, empty, icon_button, quiet_icon},
        list::{self, ListState, Rows, call},
    },
};

const INDENT: f32 = 14.;

pub struct Files {
    workspace: Entity<Workspace>,
    list: ListState,
    rows: Vec<Row>,
    closed: HashSet<Arc<Path>>,
    _subscription: Subscription,
}

impl Files {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        Self {
            list: ListState::new(cx),
            rows: Vec::new(),
            closed: HashSet::new(),
            _subscription: cx.subscribe(&workspace, |this, _, _, cx| this.update(cx)),
            workspace,
        }
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected().map(|row| row.path.clone());
        let index = self.workspace.read(cx).index().cloned();
        self.rows = index.map_or_else(Vec::new, |index| rows(&index, &self.closed));
        // The files before the selected one can be new.
        self.list.cursor =
            selected.and_then(|path| self.rows.iter().position(|row| row.path == path));
        cx.notify();
    }

    fn selected(&self) -> Option<&Row> {
        self.rows.get(self.list.cursor?)
    }

    fn toggle(&mut self, folder: &Arc<Path>, cx: &mut Context<Self>) {
        if !self.closed.remove(folder) {
            self.closed.insert(folder.clone());
        }
        self.update(cx);
    }

    /// Opens the selected folder, or selects its first file.
    fn expand(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.selected().cloned() else {
            return;
        };
        match row.kind {
            RowKind::Folder { is_open: false } => self.toggle(&row.path, cx),
            RowKind::Folder { is_open: true } => {
                let next = self.list.cursor.map_or(0, |cursor| cursor + 1);
                self.list.select(next.min(self.rows.len() - 1));
                cx.notify();
            }
            RowKind::Document | RowKind::Image => {}
        }
    }

    /// Closes the selected folder, or selects the folder of the selected file.
    fn collapse(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.selected().cloned() else {
            return;
        };
        if row.kind == (RowKind::Folder { is_open: true }) {
            self.toggle(&row.path, cx);
        } else if let Some(parent) = row.path.parent()
            && let Some(index) = self.rows.iter().position(|row| *row.path == *parent)
        {
            self.list.select(index);
            cx.notify();
        }
    }

    fn trash(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |workspace, cx| workspace.trash(path, window, cx));
    }

    fn new_document(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.update(cx, |workspace, cx| {
            workspace.new_document(Some(folder), window, cx);
        });
    }

    fn is_modified(&self, path: &Path, cx: &App) -> bool {
        let workspace = self.workspace.read(cx);
        workspace
            .tab_of(path, cx)
            .and_then(|index| workspace.tabs().nth(index))
            .is_some_and(|tab| tab.read(cx).is_modified(cx))
    }
}

impl Focusable for Files {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.focus.clone()
    }
}

impl Rows for Files {
    const LABEL: &'static str = "Files";

    fn list(&self) -> &ListState {
        &self.list
    }

    fn list_mut(&mut self) -> &mut ListState {
        &mut self.list
    }

    fn len(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn is_current(&self, index: usize, cx: &App) -> bool {
        let active = self.workspace.read(cx).active();
        active.is_some_and(|tab| *tab.read(cx).path() == *self.rows[index].path)
    }

    fn is_expanded(&self, index: usize) -> Option<bool> {
        match self.rows[index].kind {
            RowKind::Folder { is_open } => Some(is_open),
            RowKind::Document | RowKind::Image => None,
        }
    }

    fn label(&self, index: usize, cx: &App) -> SharedString {
        let row = &self.rows[index];
        let name = format::name(&row.path);
        match row.kind {
            RowKind::Folder { is_open: true } => format!("{name}, open folder"),
            RowKind::Folder { is_open: false } => format!("{name}, closed folder"),
            _ if self.is_modified(&row.path, cx) => format!("{name}, not saved"),
            _ => name,
        }
        .into()
    }

    fn render_row(&self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let row = self.rows[index].clone();
        let icon = match row.kind {
            RowKind::Folder { is_open: true } => IconName::ChevronDown,
            RowKind::Folder { is_open: false } => IconName::ChevronRight,
            RowKind::Document => IconName::FileText,
            RowKind::Image => IconName::Image,
        };
        let is_folder = matches!(row.kind, RowKind::Folder { .. });
        let is_modified = !is_folder && self.is_modified(&row.path, cx);
        let is_current = self.is_current(index, cx);
        #[expect(clippy::cast_precision_loss, reason = "the number is small")]
        let indent = 6. + INDENT * row.depth as f32;
        let view = cx.entity();
        let name = format::name(&row.path);
        h_flex()
            .id(("file", index))
            .size_full()
            .min_w_0()
            .gap_1p5()
            .pl(px(indent))
            .pr_2()
            .text_size(BODY)
            .child(quiet_icon(icon, cx).xsmall().flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(is_current, |this| this.font_medium())
                    .child(name),
            )
            .when(is_modified, |this| {
                this.child(
                    div()
                        .flex_none()
                        .size_1p5()
                        .rounded_full()
                        .bg(cx.theme().muted_foreground),
                )
            })
            .context_menu(move |menu, _, _| {
                let path = row.path.to_path_buf();
                let folder = if is_folder {
                    path.clone()
                } else {
                    path.parent().map(Path::to_owned).unwrap_or_default()
                };
                let menu = menu.item(PopupMenuItem::new("New Document Here").on_click(call(
                    &view,
                    move |this: &mut Self, window, cx| {
                        this.new_document(folder.clone(), window, cx);
                    },
                )));
                let (rename, reveal, trash) = (path.clone(), path.clone(), path);
                let menu = menu.item(PopupMenuItem::new("Rename…").on_click(call(
                    &view,
                    move |this: &mut Self, window, cx| {
                        dialogs::rename::open(&this.workspace, rename.clone(), window, cx);
                    },
                )));
                menu.item(
                    PopupMenuItem::new("Show in Finder")
                        .on_click(move |_, _, _| stet_macos::reveal_in_finder(&reveal)),
                )
                .separator()
                .item(PopupMenuItem::new("Move to Trash").danger().on_click(call(
                    &view,
                    move |this: &mut Self, window, cx| {
                        this.trash(&trash, window, cx);
                    },
                )))
            })
            .into_any_element()
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.rows[index].clone();
        match row.kind {
            RowKind::Folder { .. } => self.toggle(&row.path, cx),
            RowKind::Document => self.workspace.update(cx, |workspace, cx| {
                workspace.open_file(row.path.to_path_buf(), Target::Unchanged, window, cx);
            }),
            RowKind::Image => stet_macos::reveal_in_finder(&row.path),
        }
    }
}

impl Render for Files {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let documents = self.workspace.read(cx).index().map_or(0, |index| {
            index
                .files()
                .iter()
                .filter(|file| file.page.is_some())
                .count()
        });
        let header = h_flex()
            .flex_none()
            .h_7()
            .pl_4()
            .pr_2()
            .justify_between()
            .child(caption(format::count(documents, "document"), cx))
            .child(
                icon_button("new-document", IconName::FilePlus, "New document")
                    .xsmall()
                    .tooltip_with_action("New document", &NewDocument, Some(WINDOW_CONTEXT))
                    .on_click(dispatch(NewDocument)),
            );
        let content = if self.rows.is_empty() {
            empty(
                IconName::FileText,
                "No documents",
                "The folder has no Markdown file and no image.",
            )
            .into_any_element()
        } else {
            list::render(self, "files", window, cx).into_any_element()
        };
        v_flex()
            .size_full()
            .on_action(cx.listener(|this, _: &ExpandRow, _, cx| this.expand(cx)))
            .on_action(cx.listener(|this, _: &CollapseRow, _, cx| this.collapse(cx)))
            .on_action(cx.listener(|this, _: &Remove, window, cx| {
                if let Some(row) = this.selected().cloned() {
                    this.trash(&row.path, window, cx);
                }
            }))
            .child(header)
            .child(content)
    }
}
