//! The bar with the length of the document and the format of its file.

use gpui_kit::{
    App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div, px,
};
use stet_core::document::{Encoding, LineEnding};

use crate::{
    actions::{ShowFindings, WINDOW_CONTEXT, dispatch},
    format,
    model::{SaveState, Tab},
    settings::Settings,
    theme::CAPTION,
};

const HEIGHT: f32 = 28.;

pub fn render(tab: &Entity<Tab>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let tab = tab.read(cx);
    let statistics = tab.statistics();
    // A Japanese text has no spaces, so its words have no meaning.
    let length = if statistics.japanese_characters > statistics.words {
        format::count(statistics.characters, "character")
    } else {
        format::count(statistics.words, "word")
    };
    let document = tab.editor().read(cx).document();
    let (line, column) = position(document.text(), document.selection().head);
    let properties = tab.format(cx);
    let encoding = match properties.encoding {
        Encoding::Utf8 if properties.has_byte_order_mark => "UTF-8 with BOM",
        encoding => encoding.label(),
    };
    let line_ending = match properties.line_ending {
        LineEnding::Lf => "LF",
        LineEnding::CrLf => "CRLF",
    };
    let open = tab.notes().iter().filter(|note| !note.is_kept).count();
    let findings = (Settings::get(cx).shows_review && open > 0).then(|| {
        Button::new("findings")
            .ghost()
            .xsmall()
            .text_color(theme.muted_foreground)
            .label(format::count(open, "finding"))
            .tooltip_with_action("Show the findings", &ShowFindings, Some(WINDOW_CONTEXT))
            .on_click(dispatch(ShowFindings))
    });
    let state = match tab.state() {
        SaveState::Saving => Some("Saving"),
        SaveState::Failed(_)
        | SaveState::Unencodable(_)
        | SaveState::Unreadable(_)
        | SaveState::Missing => Some("Not saved"),
        SaveState::Ready => None,
    };
    h_flex()
        .id("status-bar")
        .flex_none()
        .h(px(HEIGHT))
        .px_4()
        .gap_4()
        .text_size(CAPTION)
        .text_color(theme.muted_foreground)
        .child(length)
        .child(format::reading_time(statistics.reading_time()))
        .children(state)
        .child(div().flex_1())
        .children(findings)
        .child(format!("Line {line}, column {column}"))
        .child(encoding)
        .child(line_ending)
}

/// Returns the numbers of the line and of the character in the line.
fn position(text: &str, index: usize) -> (usize, usize) {
    let before = &text[..index];
    let start = before.rfind('\n').map_or(0, |end| end + 1);
    let line = before.bytes().filter(|byte| *byte == b'\n').count() + 1;
    (line, before[start..].chars().count() + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_counts_characters() {
        assert_eq!(position("", 0), (1, 1));
        assert_eq!(position("値a\nb", 4), (1, 3));
        assert_eq!(position("値a\nb", 5), (2, 1));
        assert_eq!(position("値a\n", 5), (2, 1));
    }
}
