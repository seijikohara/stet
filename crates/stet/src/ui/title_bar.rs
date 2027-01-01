//! The title bar with the name of the document and the switches of the view.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    component::{
        Selectable as _, Sizable as _, StyledExt as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, text,
};

use super::{
    Shell,
    elements::{caption, icon_button},
    shell::SIDEBAR_WIDTH,
};
use crate::{
    actions::{
        ToggleFocusMode, TogglePanel, ToggleReview, ToggleSidebar, WINDOW_CONTEXT, dispatch,
    },
    assets::IconName,
    format,
    model::tab::Location,
    settings::Settings,
    theme::{BODY, TITLE_BAR_HEIGHT},
};

/// The space for the window buttons, which [`TitleBar`] keeps free.
const WINDOW_BUTTONS_WIDTH: f32 = 80.;

impl Shell {
    pub(super) fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let values = Settings::get(cx);
        let (shows_sidebar, shows_review) = (self.shows_sidebar(cx), values.shows_review);
        let shows_panel = self.shows_panel(cx);
        let has_document = self.workspace().read(cx).active().is_some();
        let sidebar_label = if shows_sidebar {
            "Hide the sidebar"
        } else {
            "Show the sidebar"
        };
        let sidebar_button = icon_button("sidebar", IconName::PanelLeft, sidebar_label)
            .tooltip_with_action(sidebar_label, &ToggleSidebar, Some(WINDOW_CONTEXT))
            .on_click(dispatch(ToggleSidebar));
        TitleBar::new()
            .h(TITLE_BAR_HEIGHT)
            // The sidebar continues below the bar.
            .bg(gpui_kit::transparent_black())
            .border_color(gpui_kit::transparent_black())
            .child(
                h_flex()
                    .id("title-bar")
                    .size_full()
                    .min_w_0()
                    .child(
                        h_flex()
                            .flex_none()
                            .h_full()
                            .when(shows_sidebar, |this| {
                                this.w(px(SIDEBAR_WIDTH - WINDOW_BUTTONS_WIDTH))
                                    .justify_end()
                                    .pr_2()
                            })
                            .children(self.has_folder(cx).then_some(sidebar_button)),
                    )
                    .child(self.render_name(cx))
                    .when(has_document, |this| {
                        let panel_label = if shows_panel {
                            "Hide the panel"
                        } else {
                            "Show the panel"
                        };
                        this.child(
                            h_flex()
                                .flex_none()
                                .gap_1()
                                .pr_3()
                                .child(
                                    Button::new("review")
                                        .ghost()
                                        .small()
                                        .icon(IconName::SpellCheck)
                                        .label("Review")
                                        .selected(shows_review)
                                        .tooltip_with_action(
                                            if shows_review {
                                                "Hide the marks of the review"
                                            } else {
                                                "Show the marks of the review"
                                            },
                                            &ToggleReview,
                                            Some(WINDOW_CONTEXT),
                                        )
                                        .on_click(dispatch(ToggleReview)),
                                )
                                .child(
                                    icon_button("focus", IconName::Focus, "Focus mode")
                                        .selected(self.is_focus_mode())
                                        .tooltip_with_action(
                                            "Focus mode",
                                            &ToggleFocusMode,
                                            Some(WINDOW_CONTEXT),
                                        )
                                        .on_click(dispatch(ToggleFocusMode)),
                                )
                                .child(
                                    icon_button("panel", IconName::PanelRight, panel_label)
                                        .tooltip_with_action(
                                            panel_label,
                                            &TogglePanel,
                                            Some(WINDOW_CONTEXT),
                                        )
                                        .on_click(dispatch(TogglePanel)),
                                ),
                        )
                    }),
            )
    }

    /// Shows the name of the document, and whether its file has the same text.
    fn render_name(&self, cx: &mut Context<Self>) -> AnyElement {
        let area = h_flex().flex_1().min_w_0().px_4().gap_2();
        let Some(tab) = self.workspace().read(cx).active() else {
            return area.into_any_element();
        };
        let tab = tab.read(cx);
        let place = match tab.location() {
            Location::File(path) => match self.workspace().read(cx).index() {
                Some(index) if path.starts_with(index.root()) => {
                    let folder = path.parent().map(|folder| index.relative(folder));
                    folder.unwrap_or_default()
                }
                _ => format::location(path),
            },
            Location::Draft { .. } => "Draft".to_owned(),
        };
        area.child(
            div()
                .text_size(BODY)
                .font_semibold()
                .flex_none()
                .max_w_3_5()
                .truncate()
                .child(text!(tab.name())),
        )
        .when(tab.is_modified(cx) && !tab.is_draft(), |this| {
            this.child(caption("Edited", cx).flex_none())
        })
        .children((!place.is_empty()).then(|| caption(place, cx).min_w_0().truncate()))
        .into_any_element()
    }
}
