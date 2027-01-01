//! The broken links of the folder, and the number of findings in the open document.

use std::{path::Path, sync::Arc};

use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window,
    component::{
        StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};
use stet_core::library::{BrokenLink, BrokenReason};

use crate::{
    actions::{ShowFindings, dispatch},
    assets::IconName,
    format,
    model::{NoteKind, Workspace, WorkspaceEvent, workspace::Target},
    theme::BODY,
    ui::{
        elements::{button_caption, caption, empty, quiet_icon},
        list::{self, ListState, Rows},
        margin,
    },
};

/// A problem with a file of the folder.
struct Row {
    path: Arc<Path>,
    title: SharedString,
    place: String,
    reason: String,
    target: Target,
}

pub struct Problems {
    workspace: Entity<Workspace>,
    list: ListState,
    rows: Vec<Row>,
    _subscription: Subscription,
}

impl Problems {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        Self {
            list: ListState::new(cx),
            rows: Vec::new(),
            _subscription: cx.subscribe(&workspace, |this, _, event, cx| {
                if *event == WorkspaceEvent::Indexed {
                    this.update(cx);
                }
                cx.notify();
            }),
            workspace,
        }
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        let workspace = self.workspace.read(cx);
        let Some(index) = workspace.index() else {
            return;
        };
        let unreadable = index.problems().iter().map(|problem| Row {
            path: problem.path.clone(),
            title: format::name(&problem.path).into(),
            place: index.relative(&problem.path),
            reason: problem.message.clone(),
            target: Target::Unchanged,
        });
        let links = workspace.broken_links().iter().map(|broken| {
            let page = index.file(&broken.path).and_then(|file| file.page.as_ref());
            let line = page.map_or(1, |page| line(&page.text, broken.link.range.start));
            Row {
                path: broken.path.clone(),
                title: title(broken),
                place: format!("{}, line {line}", index.relative(&broken.path)),
                reason: reason(broken),
                target: Target::Range(broken.link.range.clone()),
            }
        });
        self.rows = unreadable.chain(links).collect();
        self.list.cursor = None;
    }

    /// Shows the number of findings in the open document.
    fn render_findings(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let tab = self.workspace.read(cx).active()?.read(cx);
        let count = tab.notes().iter().filter(|note| !note.is_kept).count();
        if count == 0 {
            return None;
        }
        let text = format!("{} in {}", format::count(count, "finding"), tab.name());
        Some(
            div().flex_none().px_2().child(
                Button::new("findings-of-document")
                    .ghost()
                    .w_full()
                    .px_1p5()
                    .accessibility_label(text.clone())
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .gap_1p5()
                            .text_size(BODY)
                            .child(margin::mark(NoteKind::Replace, margin::color(false, cx)))
                            .child(div().flex_1().min_w_0().truncate().child(text)),
                    )
                    .on_click(dispatch(ShowFindings)),
            ),
        )
    }
}

fn title(broken: &BrokenLink) -> SharedString {
    if broken.link.target.is_empty() {
        "Link without a target".into()
    } else {
        broken.link.target.clone().into()
    }
}

fn reason(broken: &BrokenLink) -> String {
    let reason = match broken.reason {
        BrokenReason::NoTarget => "Add a target",
        BrokenReason::NoFile => "No file has this path",
        BrokenReason::NoHeading => "No heading has this name",
        BrokenReason::OtherCase => "The case of the letters differs",
    };
    match broken.suggestions.first() {
        Some(suggestion) => format!("{reason}. Did you mean {suggestion}?"),
        None => reason.to_owned(),
    }
}

/// Returns the number of the line with a position.
fn line(text: &str, position: usize) -> usize {
    let before = text.as_bytes().get(..position).unwrap_or_default();
    before.iter().filter(|byte| **byte == b'\n').count() + 1
}

impl Focusable for Problems {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.focus.clone()
    }
}

impl Rows for Problems {
    const LABEL: &'static str = "Problems";
    const HEIGHT: f32 = 66.;

    fn list(&self) -> &ListState {
        &self.list
    }

    fn list_mut(&mut self) -> &mut ListState {
        &mut self.list
    }

    fn len(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn label(&self, index: usize, _: &App) -> SharedString {
        let row = &self.rows[index];
        format!("{}, {}, {}", row.title, row.place, row.reason).into()
    }

    fn render_row(&self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[index];
        let explanation = format!("{} in {}. {}", row.title, row.place, row.reason);
        h_flex()
            .id(("problem", index))
            .size_full()
            .min_w_0()
            .gap_1p5()
            .px_1p5()
            .child(quiet_icon(IconName::Link2Off, cx).flex_none())
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(BODY)
                            .font_medium()
                            .truncate()
                            .child(row.title.clone()),
                    )
                    .child(button_caption(row.place.clone(), cx).truncate())
                    .child(button_caption(row.reason.clone(), cx).truncate()),
            )
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(explanation.clone()).build(window, cx)
            })
            .into_any_element()
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let row = &self.rows[index];
        let (path, target) = (row.path.to_path_buf(), row.target.clone());
        self.workspace.update(cx, |workspace, cx| {
            workspace.open_file(path, target, window, cx);
        });
    }
}

impl Render for Problems {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = if self.rows.is_empty() {
            empty(
                IconName::Check,
                "No broken links",
                "Every link in this folder has a target.",
            )
            .into_any_element()
        } else {
            list::render(self, "problems", window, cx).into_any_element()
        };
        let count = self.rows.len();
        v_flex()
            .size_full()
            .children(self.render_findings(cx))
            .children((count > 0).then(|| {
                caption(format::count(count, "problem"), cx)
                    .flex_none()
                    .px_4()
                    .py_1p5()
            }))
            .child(content)
    }
}
