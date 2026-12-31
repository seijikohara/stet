//! The right side of the window: the outline, the links, and the review.

mod links;
mod outline;
mod review;

use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window,
    component::{h_flex, v_flex},
    div,
};

use self::{links::Links, outline::Outline, review::Review};
use super::elements::{choice_focus, tab_strip};
use crate::model::Workspace;

/// A page of the panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelPage {
    Outline,
    Links,
    /// The review is the reason to use the app, so it comes first.
    #[default]
    Review,
}

pub struct Panel {
    page: PanelPage,
    pages_focus: FocusHandle,
    outline: Entity<Outline>,
    links: Entity<Links>,
    review: Entity<Review>,
}

impl Panel {
    pub fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        Self {
            page: PanelPage::default(),
            pages_focus: choice_focus(cx),
            outline: cx.new(|cx| Outline::new(workspace.clone(), cx)),
            links: cx.new(|cx| Links::new(workspace.clone(), cx)),
            review: cx.new(|cx| Review::new(workspace, cx)),
        }
    }

    pub fn show(&mut self, page: PanelPage, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let strip = tab_strip(
            "Pages of the panel",
            &[
                (PanelPage::Outline, "Outline"),
                (PanelPage::Links, "Links"),
                (PanelPage::Review, "Findings"),
            ],
            self.page,
            &self.pages_focus,
            move |page, _, cx| view.update(cx, |this, cx| this.show(page, cx)),
            window,
            cx,
        );
        v_flex()
            .id("panel")
            .size_full()
            .child(h_flex().flex_none().px_2().pb_2().child(strip))
            .child(div().flex_1().min_h_0().child(match self.page {
                PanelPage::Outline => self.outline.clone().into_any_element(),
                PanelPage::Links => self.links.clone().into_any_element(),
                PanelPage::Review => self.review.clone().into_any_element(),
            }))
    }
}
