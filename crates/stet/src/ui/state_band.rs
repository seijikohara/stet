//! The band above the text that explains a problem with the file.

use gpui_kit::{
    AnyElement, App, Div, Entity, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _, alert::Alert, button::Button, h_flex,
        v_flex,
    },
    div, px, relative, text,
};

use super::elements::caption;
use crate::{
    actions::{SaveAs, dispatch},
    assets::IconName,
    format,
    model::{SaveState, Tab},
    theme::BODY,
};

/// The band shows this height of a long text. The rest scrolls.
const VERSION_HEIGHT: f32 = 120.;
/// The opacity of the color behind a band.
const BAND_OPACITY: f32 = 0.08;
const USE_VERSION: &str = "Use this version";

/// Returns the band for a document that differs from its file in a way that the user has
/// to decide on.
pub fn render(tab: &Entity<Tab>, cx: &App) -> Option<AnyElement> {
    let state = tab.read(cx);
    if !state.conflicts(cx).is_empty() {
        return Some(conflict(tab, cx).into_any_element());
    }
    let (message, button) = problem(state.state())?;
    let is_unencodable = matches!(state.state(), SaveState::Unencodable(_));
    let tab = tab.clone();
    let content = h_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .child(div().flex_1().min_w_0().child(text!(message)))
        .child(
            Button::new("save-again")
                .outline()
                .small()
                .label(button)
                .on_click(move |_, _, cx| {
                    tab.update(cx, |tab, cx| {
                        if is_unencodable {
                            tab.convert_to_utf8(cx);
                        } else {
                            tab.try_again(cx);
                        }
                    });
                }),
        )
        // Another file would have the same encoding.
        .children((!is_unencodable).then(|| {
            Button::new("save-as")
                .outline()
                .small()
                .label("Save as…")
                .on_click(dispatch(SaveAs))
        }));
    let color = cx.theme().yellow;
    Some(banner(IconName::TriangleAlert, color, content, cx).into_any_element())
}

/// Shows an important state above the text, with the buttons that solve it.
///
/// The `Alert` of GPUI Kit contains only text, so it has no place for the buttons.
fn banner(icon: IconName, color: Hsla, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .min_h_10()
        .gap_2()
        .px_4()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(color.opacity(BAND_OPACITY))
        .text_size(BODY)
        .child(Icon::new(icon).small().text_color(color))
        .child(content)
}

/// Returns the explanation of a problem, and the label of the button that solves it.
fn problem(state: &SaveState) -> Option<(SharedString, &'static str)> {
    match state {
        // The error names the operation and the file.
        SaveState::Failed(error) | SaveState::Unreadable(error) => {
            Some((format!("{error}.").into(), "Try again"))
        }
        SaveState::Unencodable(error) => Some((format!("{error}.").into(), "Convert to UTF-8")),
        SaveState::Missing => Some((
            "The file of this document is gone. Create it again, or save the text under \
             another name."
                .into(),
            "Create again",
        )),
        SaveState::Ready | SaveState::Saving => None,
    }
}

/// Shows both versions of the first conflict next to each other.
fn conflict(tab: &Entity<Tab>, cx: &App) -> impl IntoElement + use<> {
    let state = tab.read(cx);
    let conflicts = state.conflicts(cx);
    let first = &conflicts[0];
    let text = state.editor().read(cx).document().text();
    let ours = text.get(first.range.clone()).unwrap_or_default();
    let version = |id: &'static str, title: &'static str, text: &str, uses_theirs: bool| {
        let tab = tab.clone();
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(BODY)
                            .font_medium()
                            .child(text!(id = title, title)),
                    )
                    .child(
                        Button::new(id)
                            .outline()
                            .small()
                            .label(USE_VERSION)
                            .accessibility_label(format!("{USE_VERSION}: {title}"))
                            .on_click(move |_, window, cx| {
                                tab.update(cx, |tab, cx| {
                                    tab.resolve_conflict(0, uses_theirs, window, cx);
                                });
                            }),
                    ),
            )
            .child(
                div()
                    .id((id, 0_usize))
                    .max_h(px(VERSION_HEIGHT))
                    .overflow_y_scroll()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .text_size(BODY)
                    .line_height(relative(1.5))
                    .child(if text.is_empty() {
                        caption("This version has no text here", cx).into_any_element()
                    } else {
                        div()
                            .child(text!(text.trim_end().to_owned()))
                            .into_any_element()
                    }),
            )
    };
    let title = format!(
        "Another application changed the same text. Select a version for {}.",
        if conflicts.len() == 1 {
            "this part".to_owned()
        } else {
            format::count(conflicts.len(), "part")
        }
    );
    v_flex()
        .flex_none()
        .child(
            Alert::warning("conflict", title)
                .banner()
                .border_x_0()
                .border_t_0()
                .text_size(BODY),
        )
        .child(
            h_flex()
                .items_start()
                .gap_4()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(version("ours", "Your version", ours, false))
                .child(version(
                    "theirs",
                    "The version in the file",
                    &first.theirs,
                    true,
                )),
        )
}

#[cfg(test)]
mod tests {
    use std::{io, path::PathBuf};

    use stet_core::Error;

    use super::*;

    #[test]
    fn the_message_names_the_failed_operation_once() {
        let path = PathBuf::from("/docs/a.md");
        let source = || io::Error::from(io::ErrorKind::PermissionDenied);
        let write = Error::Write {
            path: path.clone(),
            source: source(),
        };
        let read = Error::Read {
            path,
            source: source(),
        };
        for (state, operation) in [
            (SaveState::Failed(write.to_string().into()), "save"),
            (SaveState::Unreadable(read.to_string().into()), "read"),
        ] {
            let (message, _) = problem(&state).unwrap();
            let start = format!("Stet cannot {operation} /docs/a.md: ");
            assert!(message.starts_with(&start), "{message}");
            assert_eq!(message.matches("cannot").count(), 1, "{message}");
        }
    }
}
