//! Links.

use std::ops::Range;

use super::{
    Placed, accepts_marks, edit_around, edit_with_caret,
    format::{removed_marks, selected_text},
    selected_blocks,
};
use crate::{
    document::{Document, Edit},
    markdown::{Markdown, Style},
};

/// The start of the texts that a link can have as its target.
const URL_STARTS: [&str; 3] = ["https://", "http://", "mailto:"];

/// Changes the selection or the word at the insertion point to a link, or removes
/// the link.
///
/// The insertion point moves to the place of the target. Call the function also
/// for an empty paragraph.
pub fn toggle_link(document: &Document, markdown: &Markdown) -> Option<Edit> {
    let selection = document.selection().range();
    let placed = selected_blocks(document, markdown).next()?;
    let relative = selection.start - placed.start
        ..selection.end.min(placed.start + placed.block.source.len()) - placed.start;
    let is_link = |style: &Style| matches!(style, Style::Link(_));
    if let Some(span) = placed.block.span_around(&relative, is_link) {
        return edit_around(document, removed_marks(&placed, span));
    }
    match selected_text(document, markdown).as_slice() {
        [(placed, piece)] => {
            let (range, text) = link_text(placed, piece)?;
            let caret = text.len() + "[](".len();
            Some(edit_with_caret(range, format!("[{text}]()"), caret))
        }
        [] if selection.is_empty() && accepts_link(&placed, &relative) => {
            Some(edit_with_caret(selection, "[]()".to_owned(), "[".len()))
        }
        _ => None,
    }
}

/// Changes the selection to a link when the user pastes a URL.
///
/// Returns `None` when `clipboard` is not one URL. The UI then inserts the text.
pub fn link_to(document: &Document, markdown: &Markdown, clipboard: &str) -> Option<Edit> {
    let url = clipboard.trim();
    let is_url = |text: &str| {
        URL_STARTS
            .iter()
            .any(|start| text.len() > start.len() && text.starts_with(start))
            && !text
                .contains(|character: char| character.is_whitespace() || "<>".contains(character))
    };
    if document.selection().is_empty() || !is_url(url) || is_url(document.selected_text().trim()) {
        return None;
    }
    let pieces = selected_text(document, markdown);
    let [(placed, piece)] = pieces.as_slice() else {
        return None;
    };
    let (range, text) = link_text(placed, piece)?;
    let target = if has_paired_parentheses(url) {
        url.to_owned()
    } else {
        format!("<{url}>")
    };
    let link = format!("[{text}]({target})");
    let caret = link.len();
    Some(edit_with_caret(range, link, caret))
}

/// Returns the position and the text of a new link. A link cannot contain a part
/// of another span or a second link.
fn link_text<'a>(placed: &Placed<'a>, piece: &Range<usize>) -> Option<(Range<usize>, &'a str)> {
    accepts_link(placed, piece)
        .then(|| (placed.absolute(piece), &placed.block.source[piece.clone()]))
}

fn accepts_link(placed: &Placed<'_>, piece: &Range<usize>) -> bool {
    let is_free = placed.block.spans.iter().all(|span| {
        let is_apart = span.range.end <= piece.start || piece.end <= span.range.start;
        let is_inside = piece.start <= span.range.start && span.range.end <= piece.end;
        let is_around = span.content.start <= piece.start && piece.end <= span.content.end;
        match span.style {
            Style::Link(_) | Style::FootnoteReference => is_apart,
            Style::Code | Style::Image(_) => is_apart || is_inside,
            _ => is_apart || is_inside || is_around,
        }
    });
    accepts_marks(placed.block, piece) && is_free
}

fn has_paired_parentheses(url: &str) -> bool {
    let mut depth = 0_usize;
    for character in url.chars() {
        match character {
            '(' => depth += 1,
            ')' if depth == 0 => return false,
            ')' => depth -= 1,
            _ => {}
        }
    }
    depth == 0
}

#[cfg(test)]
mod tests {
    use super::{super::testing::apply, *};

    fn toggled(text: &str) -> String {
        apply(text, toggle_link).unwrap_or_else(|| "none".to_owned())
    }

    fn pasted(text: &str, clipboard: &str) -> String {
        apply(text, |document, markdown| {
            link_to(document, markdown, clipboard)
        })
        .unwrap_or_else(|| "none".to_owned())
    }

    #[test]
    fn adds_and_removes_a_link() {
        assert_eq!(toggled("see |the page| now"), "see [the page](|) now");
        assert_eq!(toggled("see pa|ge"), "see [page](|)");
        assert_eq!(toggled("see |"), "see [|]()");
        assert_eq!(toggled("|"), "[|]()");
        assert_eq!(
            toggled("see [the pa|ge](a.md \"b\") now"),
            "see the pa|ge now"
        );
        assert_eq!(toggled("[[a|b¦]]"), "b¦");
        assert_eq!(toggled("|a `b` c|"), "[a `b` c](|)");
    }

    #[test]
    fn a_title_of_a_callout_can_have_a_link() {
        let url = "https://a.example/b";
        assert_eq!(
            toggled("> [!info] My |title|\n> a"),
            "> [!info] My [title](|)\n> a"
        );
        assert_eq!(
            pasted("> [!info]- |My title|", url),
            "> [!info]- [My title](https://a.example/b)|"
        );
        assert_eq!(
            toggled("> [!info] [My| title](a.md)"),
            "> [!info] My| title"
        );
        assert_eq!(toggled("> [!info] My |"), "> [!info] My [|]()");
        // A reader does not see the name as text.
        for text in ["> [!in|fo] My title", "> [!info]|", "> |[!NOTE]"] {
            assert_eq!(toggled(text), "none", "{text}");
        }
    }

    #[test]
    fn refuses_places_without_links() {
        assert_eq!(toggled("```\n|a|\n```"), "none");
        assert_eq!(toggled("`a |b| c`"), "none");
        assert_eq!(toggled("|a [b](c) d|"), "none");
        assert_eq!(toggled("|a\n\nb|"), "none");
        assert_eq!(toggled("*a |b* c|"), "none");
    }

    #[test]
    fn a_pasted_url_becomes_the_target() {
        let url = "https://a.example/b";
        assert_eq!(
            pasted("see |this|.", url),
            "see [this](https://a.example/b)|."
        );
        assert_eq!(
            pasted("|this |", " https://a.example/b)c\n"),
            "[this](<https://a.example/b)c>)| "
        );
        for (text, clipboard) in [
            ("a|", url),
            ("|a|", "text"),
            ("|a|", "https://"),
            ("|a|", "https://a.example https://b.example"),
            ("|https://b.example|", url),
            ("```\n|a|\n```", url),
        ] {
            assert_eq!(pasted(text, clipboard), "none", "{text} {clipboard}");
        }
    }
}
