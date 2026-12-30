//! Small elements that several parts of the window share.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, Div, ElementId, Entity, HighlightStyle, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledText, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::InputState,
        spinner::Spinner,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative,
};

use stet_core::library::Excerpt;

use crate::{
    assets::IconName,
    theme::{BODY, CAPTION, TITLE},
};

/// The widest line of an explanation.
const EXPLANATION_WIDTH: f32 = 440.;

/// Shows secondary information.
pub fn caption(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(CAPTION)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Shows an icon in the color of secondary information.
pub fn quiet_icon(icon: IconName, cx: &App) -> Icon {
    Icon::new(icon)
        .small()
        .text_color(cx.theme().muted_foreground)
}

/// Shows an explanation in the middle of a page without content.
pub struct Placeholder {
    icon: IconName,
    title: SharedString,
    explanation: Option<SharedString>,
    actions: Vec<AnyElement>,
}

impl Placeholder {
    pub fn new(icon: IconName, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            explanation: None,
            actions: Vec::new(),
        }
    }

    /// Explains why the page is empty, or what the user can do.
    pub fn explanation(mut self, text: impl Into<SharedString>) -> Self {
        self.explanation = Some(text.into());
        self
    }

    /// Adds a button.
    pub fn action(mut self, button: impl IntoElement) -> Self {
        self.actions.push(button.into_any_element());
        self
    }

    pub fn render(self, cx: &App) -> Div {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .child(
                Icon::new(self.icon)
                    .size_8()
                    .text_color(cx.theme().muted_foreground.opacity(0.6)),
            )
            .child(
                v_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(TITLE)
                            .font_semibold()
                            .text_center()
                            .child(self.title),
                    )
                    .children(self.explanation.map(|text| {
                        div()
                            .max_w(px(EXPLANATION_WIDTH))
                            .text_size(BODY)
                            .line_height(relative(1.5))
                            .text_center()
                            .text_color(cx.theme().muted_foreground)
                            .child(text)
                    })),
            )
            .when(!self.actions.is_empty(), |this| {
                this.child(h_flex().gap_2().pt_1().children(self.actions))
            })
    }
}

/// Shows that a page reads its content.
pub fn reading(text: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .text_size(BODY)
        .text_color(cx.theme().muted_foreground)
        .child(Spinner::new().small())
        .child(text.into())
}

/// Shows an important state above the content of a page.
pub fn banner(icon: IconName, color: Hsla, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .min_h_10()
        .gap_2()
        .px_4()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(color.opacity(0.08))
        .text_size(BODY)
        .child(Icon::new(icon).small().text_color(color))
        .child(content)
}

/// Returns a button with only an icon. The tooltip and VoiceOver use `label`.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .small()
        .icon(Icon::new(icon))
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// Shows the names of some views above the selected one. A red line marks the selected
/// name.
pub fn tab_strip<T: Copy + PartialEq + 'static, F>(
    label: &'static str,
    tabs: &[(T, &'static str)],
    selected: T,
    on_select: F,
    cx: &App,
) -> impl IntoElement + use<T, F>
where
    F: Fn(T, &mut Window, &mut App) + Clone + 'static,
{
    let theme = cx.theme();
    let tabs = tabs.iter().map(|&(tab, name)| {
        let is_selected = tab == selected;
        let on_select = on_select.clone();
        v_flex()
            .id(name)
            .test_support()
            .role(Role::Tab)
            .aria_label(name)
            .aria_selected(is_selected)
            .h_7()
            .px_2()
            .justify_center()
            .relative()
            .rounded(theme.radius)
            .text_size(BODY)
            .cursor_default()
            .text_color(if is_selected {
                theme.foreground
            } else {
                theme.muted_foreground
            })
            .when(is_selected, |this| this.font_medium())
            .when(!is_selected, |this| {
                this.hover(|this| this.text_color(theme.foreground))
            })
            .child(name)
            .when(is_selected, |this| {
                this.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_2()
                        .right_2()
                        .h(px(2.))
                        .rounded_full()
                        .bg(crate::theme::mark(cx)),
                )
            })
            .on_click(move |_, window, cx| on_select(tab, window, cx))
    });
    h_flex()
        .id(label)
        .role(Role::TabList)
        .aria_label(label)
        .flex_none()
        .gap_1()
        .children(tabs)
}

/// Moves the keyboard to a field, and selects a part of its text.
pub fn focus_field(
    field: &Entity<InputState>,
    range: Range<usize>,
    window: &mut Window,
    cx: &mut App,
) {
    field.update(cx, |field, cx| {
        field.set_selections(vec![(range, false)], cx);
        field.focus(window, cx);
    });
}

/// The number of characters before the first match in a narrow list.
const MATCH_START: usize = 12;

/// Shows a line with emphasized matches. A long start is left out, so that the first
/// match stays visible in a narrow list.
pub fn emphasized(excerpt: &Excerpt, style: HighlightStyle) -> StyledText {
    let (text, matches) = shortened(excerpt);
    StyledText::new(text).with_highlights(matches.into_iter().map(|range| (range, style)))
}

fn shortened(excerpt: &Excerpt) -> (String, Vec<Range<usize>>) {
    let first = excerpt.matches.first().map_or(0, |range| range.start);
    let mut before = excerpt.text[..first].char_indices().rev();
    let start = before.nth(MATCH_START).map_or(0, |(start, _)| start);
    // The text continues with a complete word.
    let start = match excerpt.text[start..first].find(' ') {
        Some(space) if start > 0 => start + space + 1,
        _ => start,
    };
    let sign = if start > 0 { "…" } else { "" };
    let place = |position: usize| position - start + sign.len();
    let matches = excerpt
        .matches
        .iter()
        .map(|range| place(range.start)..place(range.end))
        .collect();
    (format!("{sign}{}", &excerpt.text[start..]), matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shorten(text: &str, found: &str) -> (String, String) {
        let start = text.find(found).unwrap();
        let (text, matches) = shortened(&Excerpt {
            line: 1,
            start: 0,
            text: text.to_owned(),
            matches: std::iter::once(start..start + found.len()).collect(),
        });
        let range = matches[0].clone();
        (text[range].to_owned(), text)
    }

    #[test]
    fn the_first_match_stays_visible() {
        let (found, text) = shorten("Run the scheduler every day before noon.", "before");
        assert_eq!(
            (found.as_str(), text.as_str()),
            ("before", "…every day before noon.")
        );
        let (found, text) = shorten("設定を変更する前にスケジューラーを停止します。", "停止");
        assert_eq!(found, "停止");
        assert!(text.starts_with('…'));
        assert_eq!(shorten("Run it now.", "it").1, "Run it now.");
    }
}
