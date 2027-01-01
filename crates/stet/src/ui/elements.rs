//! Small elements that several parts of the window share.

use std::{ops::Range, panic::Location};

use gpui_kit::{
    App, Div, ElementId, Entity, HighlightStyle, InteractiveElement, Interactivity,
    ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement, Styled as _,
    StyledText, Text, Window,
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
        h_flex,
        input::InputState,
        spinner::Spinner,
        tab::{Tab, TabBar},
    },
    div, px, text,
};

use stet_core::library::Excerpt;

use crate::{
    assets::IconName,
    theme::{BODY, CAPTION, TITLE},
};

/// The widest line of an explanation.
const EXPLANATION_WIDTH: f32 = 440.;

/// Shows secondary information.
///
/// The place of the call identifies the text for VoiceOver. A call that runs several times
/// needs a parent with a different ID each time.
#[track_caller]
pub fn caption(text: impl Into<SharedString>, cx: &App) -> Div {
    let id = ElementId::CodeLocation(*Location::caller());
    caption_style(cx).child(Text::new(id, text.into()))
}

/// Creates a [`caption`] inside an element with a name, such as a button or a row.
///
/// VoiceOver reads only the name and the description of such an element. The caller adds the
/// text to one of them.
pub fn button_caption(text: impl Into<SharedString>, cx: &App) -> Div {
    caption_style(cx).child(text.into())
}

fn caption_style(cx: &App) -> Div {
    div()
        .text_size(CAPTION)
        .text_color(cx.theme().muted_foreground)
}

/// Gives a button a description for VoiceOver.
pub trait Described {
    /// Sets the text that VoiceOver reads after the name.
    fn accessibility_description(self, description: impl Into<SharedString>) -> Self;
}

impl Described for Button {
    fn accessibility_description(mut self, description: impl Into<SharedString>) -> Self {
        // The button of the library has no such method. Its tooltip also sets the
        // description, but the tooltip is visible.
        struct Node<'a>(&'a mut Button);

        impl InteractiveElement for Node<'_> {
            fn interactivity(&mut self) -> &mut Interactivity {
                self.0.interactivity()
            }
        }

        impl StatefulInteractiveElement for Node<'_> {}

        Node(&mut self).aria_description(description);
        self
    }
}

/// Shows an icon in the color of secondary information.
pub fn quiet_icon(icon: IconName, cx: &App) -> Icon {
    Icon::new(icon)
        .small()
        .text_color(cx.theme().muted_foreground)
}

/// Explains in the middle of a page why the page has no content, or what the user can do.
pub fn empty(
    icon: IconName,
    title: impl Into<SharedString>,
    explanation: impl Into<SharedString>,
) -> Empty {
    let media = EmptyMedia::new()
        .with_variant(EmptyMediaVariant::Icon)
        .child(Icon::new(icon));
    let (title, explanation) = (text!(title), text!(explanation));
    Empty::new().size_full().header(
        EmptyHeader::new()
            .max_w(px(EXPLANATION_WIDTH))
            .media(media)
            .title(EmptyTitle::new().text_size(TITLE).child(title))
            .description(EmptyDescription::new().text_size(BODY).child(explanation)),
    )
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
        .child(text!(text))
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

/// Shows the names of some pages above the selected one.
pub fn page_tabs<T: Copy + PartialEq + 'static>(
    label: &'static str,
    pages: &[(T, &'static str)],
    selected: T,
    on_select: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let choices: Vec<T> = pages.iter().map(|(page, _)| *page).collect();
    let tabs = pages.iter().map(|(_, name)| Tab::new().label(*name));
    let bar = TabBar::new("pages")
        .underline()
        .small()
        .children(tabs)
        .on_click(move |index, window, cx| {
            if let Some(page) = choices.get(*index) {
                on_select(*page, window, cx);
            }
        });
    let position = pages.iter().position(|(page, _)| *page == selected);
    keep_keyboard(div())
        .id(label)
        .role(Role::Group)
        .aria_label(label)
        .w_full()
        .child(bar.selected_index(position.unwrap_or_default()))
}

/// Keeps the keyboard in the document when the user clicks a tab inside the element.
///
/// A tab of GPUI Kit takes the keyboard from the text, unless a parent handles the press.
pub fn keep_keyboard<E: InteractiveElement>(element: E) -> E {
    element.capture_any_mouse_down(|_, window, _| window.prevent_default())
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
/// match stays visible in a narrow list. The name of the row contains the complete line for
/// VoiceOver.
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
