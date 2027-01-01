//! The links to the document, and the links in it.

use std::{path::Path, sync::Arc};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, HighlightStyle, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window,
    component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex},
    div,
};
use stet_core::{
    Control,
    library::{Backlink, Destination, Index, PageLink},
};

use crate::{
    assets::IconName,
    format,
    model::{
        Workspace, WorkspaceEvent,
        workspace::{Target, address},
    },
    theme::{BODY, CAPTION},
    ui::{
        elements::{button_caption, emphasized, empty, quiet_icon},
        list::{self, ListState, Rows, TALL_ROW_HEIGHT},
    },
};

enum Row {
    Title(String),
    /// A link in another document.
    From {
        backlink: Backlink,
        title: SharedString,
    },
    /// A link in this document.
    To {
        link: PageLink,
        icon: IconName,
        title: SharedString,
        explanation: SharedString,
    },
}

pub struct Links {
    workspace: Entity<Workspace>,
    list: ListState,
    rows: Vec<Row>,
    /// Cancels the search for the links of the document before.
    control: Control,
    task: Task<()>,
    _subscription: Subscription,
}

impl Links {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        Self {
            list: ListState::new(cx),
            rows: Vec::new(),
            control: Control::default(),
            task: Task::ready(()),
            _subscription: cx.subscribe(&workspace, |this, _, event, cx| {
                use crate::model::TabEvent::Analyzed;
                if matches!(
                    event,
                    WorkspaceEvent::Activated
                        | WorkspaceEvent::Trashed
                        | WorkspaceEvent::Indexed
                        | WorkspaceEvent::Document(Analyzed)
                ) {
                    this.update(cx);
                }
            }),
            workspace,
        }
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        self.control.cancel();
        self.control = Control::default();
        let workspace = self.workspace.read(cx);
        let (Some(tab), Some(index)) = (workspace.active(), workspace.index()) else {
            self.rows.clear();
            cx.notify();
            return;
        };
        let (index, control) = (index.clone(), self.control.clone());
        let (path, page) = (tab.read(cx).path().to_owned(), tab.read(cx).page().clone());
        let reading = cx.background_spawn(async move {
            let backlinks = index.backlinks(&path, &control).ok()?;
            Some(rows(&index, &path, &page.links, backlinks))
        });
        self.task = cx.spawn(async move |this, cx| {
            if let Some(rows) = reading.await {
                // The window can be closed.
                let _ = this.update(cx, |this, cx| {
                    this.rows = rows;
                    cx.notify();
                });
            }
        });
    }
}

fn rows(index: &Index, path: &Path, links: &[PageLink], backlinks: Vec<Backlink>) -> Vec<Row> {
    let mut rows = Vec::new();
    if !backlinks.is_empty() {
        rows.push(Row::Title(format!(
            "{} to this document",
            format::count(backlinks.len(), "link")
        )));
        rows.extend(backlinks.into_iter().map(|backlink| Row::From {
            title: document_title(index, &backlink.path),
            backlink,
        }));
    }
    let links: Vec<&PageLink> = links.iter().filter(|link| !link.is_image).collect();
    if !links.is_empty() {
        rows.push(Row::Title(format!(
            "{} in this document",
            format::count(links.len(), "link")
        )));
        rows.extend(links.into_iter().map(|link| outgoing(index, path, link)));
    }
    rows
}

fn document_title(index: &Index, path: &Path) -> SharedString {
    index
        .file(path)
        .map_or_else(|| format::name(path), stet_core::library::File::title)
        .into()
}

fn outgoing(index: &Index, path: &Path, link: &PageLink) -> Row {
    let (icon, title, explanation) = match index.resolve(path, link.kind, &link.target) {
        Destination::External(url) => (
            IconName::ExternalLink,
            url.clone().into(),
            if address(&url).is_some() {
                "Opens in the browser".into()
            } else {
                "Stet does not open this address".into()
            },
        ),
        Destination::File { path: file, .. } if *file == *path => (
            IconName::Heading,
            link.target.clone().into(),
            "A heading of this document".into(),
        ),
        Destination::File { path, .. } => (
            IconName::FileText,
            document_title(index, &path),
            index.relative(&path).into(),
        ),
        Destination::Folder(folder) => (
            IconName::Folder,
            format::name(&folder).into(),
            index.relative(&folder).into(),
        ),
        Destination::Missing => (
            IconName::Link2Off,
            link.target.clone().into(),
            "The target does not exist".into(),
        ),
    };
    Row::To {
        link: link.clone(),
        icon,
        title,
        explanation,
    }
}

impl Rows for Links {
    const LABEL: &'static str = "Links";
    const HEIGHT: f32 = TALL_ROW_HEIGHT;

    fn list(&self) -> &ListState {
        &self.list
    }

    fn list_mut(&mut self) -> &mut ListState {
        &mut self.list
    }

    fn len(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn is_enabled(&self, index: usize) -> bool {
        !matches!(self.rows[index], Row::Title(_))
    }

    fn label(&self, index: usize, _: &App) -> SharedString {
        match &self.rows[index] {
            Row::Title(title) => title.clone().into(),
            Row::From { title, backlink } => format!("{title}, {}", backlink.excerpt.text).into(),
            Row::To {
                title, explanation, ..
            } => format!("{title}, {explanation}").into(),
        }
    }

    fn render_row(&self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let line = |icon, title: &SharedString, second: AnyElement| {
            h_flex()
                .size_full()
                .min_w_0()
                .gap_2()
                .px_1p5()
                .child(quiet_icon(icon, cx).flex_none())
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(BODY)
                                .font_medium()
                                .truncate()
                                .child(title.clone()),
                        )
                        .child(second),
                )
                .into_any_element()
        };
        match &self.rows[index] {
            Row::Title(title) => h_flex()
                .size_full()
                .items_end()
                .px_1p5()
                .pb_1()
                .child(button_caption(title.clone(), cx))
                .into_any_element(),
            Row::From { backlink, title } => {
                let style = HighlightStyle {
                    color: Some(cx.theme().foreground),
                    font_weight: Some(gpui_kit::FontWeight::MEDIUM),
                    ..HighlightStyle::default()
                };
                let text = emphasized(&backlink.excerpt, style);
                let second = div()
                    .text_size(CAPTION)
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .child(text);
                line(IconName::ArrowDownLeft, title, second.into_any_element())
            }
            Row::To {
                icon,
                title,
                explanation,
                ..
            } => {
                let second = button_caption(explanation.clone(), cx).truncate();
                line(*icon, title, second.into_any_element())
            }
        }
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (path, target) = match &self.rows[index] {
            Row::Title(_) => return,
            Row::From { backlink, .. } => (
                backlink.path.clone(),
                Target::Range(backlink.link.range.clone()),
            ),
            // The user reads the text around the link before the target opens.
            Row::To { link, .. } => {
                let Some(tab) = self.workspace.read(cx).active() else {
                    return;
                };
                (
                    Arc::from(tab.read(cx).path()),
                    Target::Range(link.range.clone()),
                )
            }
        };
        self.workspace.update(cx, |workspace, cx| {
            workspace.open_file(path.to_path_buf(), target, window, cx);
        });
    }
}

impl Render for Links {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.rows.is_empty() {
            return empty(
                IconName::Link,
                "No links",
                "No document links to this one, and it has no link.",
            )
            .into_any_element();
        }
        v_flex()
            .size_full()
            .child(list::render(self, "links", window, cx))
            .into_any_element()
    }
}
