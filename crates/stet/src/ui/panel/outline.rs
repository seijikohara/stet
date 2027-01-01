//! The headings of the document.

use gpui_kit::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window,
    component::{StyledExt as _, h_flex, v_flex},
    div,
    prelude::FluentBuilder as _,
    px,
};
use stet_core::library::{Heading, Page};

use crate::{
    assets::IconName,
    model::{Workspace, workspace::Target},
    theme::BODY,
    ui::{
        elements::empty,
        list::{self, ListState, Rows},
    },
};

const INDENT: f32 = 12.;

pub struct Outline {
    workspace: Entity<Workspace>,
    list: ListState,
    /// The heading above the insertion point.
    current: Option<usize>,
    _subscription: Subscription,
}

impl Outline {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        Self {
            list: ListState::new(cx),
            current: None,
            _subscription: cx.subscribe(&workspace, |this, _, event, cx| {
                if Workspace::is_about_document(event) {
                    this.update(cx);
                }
            }),
            workspace,
        }
    }

    fn page<'a>(&self, cx: &'a App) -> Option<&'a Page> {
        let tab = self.workspace.read(cx).active()?;
        Some(tab.read(cx).page())
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        let current = self.workspace.read(cx).active().and_then(|tab| {
            let tab = tab.read(cx);
            let caret = tab.editor().read(cx).document().selection().head;
            let headings = &tab.page().headings;
            headings
                .iter()
                .rposition(|heading| heading.range.start <= caret)
        });
        if current != self.current {
            self.current = current;
            if let Some(current) = current {
                self.list.show(current);
            }
        }
        cx.notify();
    }
}

/// Returns the text of a heading for a list. A heading can have no text.
pub fn heading_title(heading: &Heading) -> SharedString {
    if heading.text.is_empty() {
        "Empty heading".into()
    } else {
        heading.text.clone().into()
    }
}

impl Rows for Outline {
    const LABEL: &'static str = "Outline";

    fn list(&self) -> &ListState {
        &self.list
    }

    fn list_mut(&mut self) -> &mut ListState {
        &mut self.list
    }

    fn len(&self, cx: &App) -> usize {
        self.page(cx).map_or(0, |page| page.headings.len())
    }

    fn is_current(&self, index: usize, _: &App) -> bool {
        self.current == Some(index)
    }

    fn label(&self, index: usize, cx: &App) -> SharedString {
        self.page(cx)
            .and_then(|page| page.headings.get(index))
            .map(heading_title)
            .unwrap_or_default()
    }

    fn render_row(&self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(page) = self.page(cx) else {
            return div().into_any_element();
        };
        let Some(heading) = page.headings.get(index) else {
            return div().into_any_element();
        };
        let top = page.headings.iter().map(|heading| heading.level).min();
        let depth = heading.level - top.unwrap_or(1);
        h_flex()
            .size_full()
            .min_w_0()
            .pl(px(6. + INDENT * f32::from(depth)))
            .pr_1p5()
            .text_size(BODY)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(depth == 0, |this| this.font_medium())
                    .child(heading_title(heading)),
            )
            .into_any_element()
    }

    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let heading = self.page(cx).and_then(|page| page.headings.get(index));
        if let Some(position) = heading.map(|heading| heading.range.start) {
            self.workspace.update(cx, |workspace, cx| {
                workspace.show_target(Target::Range(position..position), window, cx);
            });
        }
    }
}

impl Render for Outline {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.len(cx) == 0 {
            return empty(
                IconName::Heading,
                "No headings",
                "Start a line with # to add a heading.",
            )
            .into_any_element();
        }
        v_flex()
            .size_full()
            .child(list::render(self, "outline", window, cx))
            .into_any_element()
    }
}
