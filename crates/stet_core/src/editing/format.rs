//! Bold, italic, struck, and code text.

use std::ops::Range;

use super::{Placed, accepts_marks, edit_around, edit_with_caret, selected_blocks};
use crate::{
    document::{Document, Edit, Replacement},
    markdown::{Markdown, Span, Style},
    text,
};

/// A format that has the same kind of mark on both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineFormat {
    /// `**text**`
    Strong,
    /// `*text*`
    Emphasis,
    /// `~~text~~`
    Strikethrough,
    /// `` `text` ``
    Code,
}

impl InlineFormat {
    fn matches(self, style: &Style) -> bool {
        matches!(
            (self, style),
            (Self::Strong, Style::Strong)
                | (Self::Emphasis, Style::Emphasis)
                | (Self::Strikethrough, Style::Strikethrough)
                | (Self::Code, Style::Code)
        )
    }

    /// Returns the marks around a text.
    fn marks(self, text: &str) -> (String, String) {
        let mark = match self {
            Self::Strong => "**",
            Self::Emphasis => "*",
            Self::Strikethrough => "~~",
            Self::Code => return code_marks(text),
        };
        (mark.to_owned(), mark.to_owned())
    }
}

/// Returns marks with more backticks than the text has in a row.
fn code_marks(text: &str) -> (String, String) {
    let longest = text
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let ticks = "`".repeat(longest + 1);
    if text.starts_with('`') || text.ends_with('`') {
        (format!("{ticks} "), format!(" {ticks}"))
    } else {
        (ticks.clone(), ticks)
    }
}

/// Adds a format to the selection, or removes the format.
///
/// Without a selection, the command changes the word at the insertion point. The
/// command removes the format from the whole span, also when the selection is only
/// a part of it.
pub fn toggle_format(
    document: &Document,
    markdown: &Markdown,
    format: InlineFormat,
) -> Option<Edit> {
    let pieces = selected_text(document, markdown);
    if pieces.is_empty() {
        return insert_marks(document, markdown, format);
    }
    let spans = pieces
        .iter()
        .map(|(placed, piece)| {
            placed
                .block
                .span_around(piece, |style| format.matches(style))
        })
        .collect::<Option<Vec<_>>>();
    let mut replacements = Vec::new();
    if let Some(spans) = spans {
        for ((placed, _), span) in pieces.iter().zip(spans) {
            replacements.extend(removed_marks(placed, span));
        }
    } else {
        for (placed, piece) in &pieces {
            replacements.extend(wrapped(placed, piece.clone(), format));
        }
    }
    edit_around(document, replacements)
}

/// Returns the selected parts of the formatted text, relative to their blocks.
/// Without a selection, returns the word at the insertion point.
pub(super) fn selected_text<'a>(
    document: &Document,
    markdown: &'a Markdown,
) -> Vec<(Placed<'a>, Range<usize>)> {
    let mut selection = document.selection().range();
    if selection.is_empty() {
        let caret = selection.start;
        let is_word = |word: &Range<usize>| is_long_word(&document.text()[word.clone()]);
        let before = document.text().floor_char_boundary(caret.saturating_sub(1));
        selection = [caret, before]
            .into_iter()
            .map(|index| document.word_range(index))
            .find(|word| is_word(word) && word.start <= caret && caret <= word.end)
            .unwrap_or(caret..caret);
    }
    let mut pieces = Vec::new();
    for placed in selected_blocks(document, markdown) {
        for part in placed.block.text_ranges() {
            let absolute = placed.absolute(&part);
            let start = selection.start.max(absolute.start);
            let end = selection.end.min(absolute.end);
            if start < end {
                let piece = text::trimmed(document.text(), start..end);
                if !piece.is_empty() {
                    pieces.push((placed, piece.start - placed.start..piece.end - placed.start));
                }
            }
        }
    }
    pieces
}

/// Returns whether a command can select the word. Japanese text has no spaces, so
/// one of its characters is not a useful word.
fn is_long_word(word: &str) -> bool {
    word.chars().any(char::is_alphanumeric) && (word.is_ascii() || word.chars().nth(1).is_some())
}

/// Inserts two marks, and puts the insertion point between them. Between two marks
/// of the format, the function removes them.
fn insert_marks(document: &Document, markdown: &Markdown, format: InlineFormat) -> Option<Edit> {
    if !document.selection().is_empty() {
        return None;
    }
    let caret = document.selection().head;
    let placed = selected_blocks(document, markdown).next()?;
    let position = caret - placed.start..caret - placed.start;
    let inside = |span: &&Span| {
        format.matches(&span.style)
            && span.content.start <= position.start
            && position.end <= span.content.end
    };
    if let Some(span) = placed.block.spans.iter().rev().find(inside) {
        return edit_around(document, removed_marks(&placed, span));
    }
    let is_code = |style: &Style| matches!(style, Style::Code);
    if !accepts_marks(placed.block, &position)
        || placed.block.span_around(&position, is_code).is_some()
    {
        return None;
    }
    let (opening, closing) = format.marks("");
    let offset = opening.len();
    Some(edit_with_caret(
        caret..caret,
        format!("{opening}{closing}"),
        offset,
    ))
}

pub(super) fn removed_marks(placed: &Placed<'_>, span: &Span) -> Vec<Replacement> {
    [
        span.range.start..span.content.start,
        span.content.end..span.range.end,
    ]
    .into_iter()
    .filter(|mark| !mark.is_empty())
    .map(|mark| Replacement::new(placed.absolute(&mark), ""))
    .collect()
}

/// Returns the replacements that add a format to a part of a block.
fn wrapped(placed: &Placed<'_>, piece: Range<usize>, format: InlineFormat) -> Vec<Replacement> {
    let block = placed.block;
    let mut piece = covering_whole_spans(&block.spans, piece);
    if format != InlineFormat::Code {
        piece = between_letters(&block.source, piece);
    }
    let (opening, closing) = format.marks(&block.source[piece.clone()]);
    let mut replacements = vec![Replacement::new(
        placed.absolute(&(piece.start..piece.start)),
        opening,
    )];
    // The format of the inner spans has no effect any more.
    let is_inside = |span: &&Span| {
        format.matches(&span.style)
            && piece.start <= span.range.start
            && span.range.end <= piece.end
    };
    for span in block.spans.iter().filter(is_inside) {
        replacements.extend(removed_marks(placed, span));
    }
    replacements.push(Replacement::new(
        placed.absolute(&(piece.end..piece.end)),
        closing,
    ));
    replacements.sort_by_key(|replacement| (replacement.range.start, replacement.range.end));
    merged_at_ends(replacements)
}

/// Combines the new marks with the removed marks next to them, so that each
/// position has one replacement.
fn merged_at_ends(replacements: Vec<Replacement>) -> Vec<Replacement> {
    let mut merged = Vec::<Replacement>::new();
    for replacement in replacements {
        match merged.last_mut() {
            Some(last) if last.range.end == replacement.range.start => {
                last.range.end = replacement.range.end;
                last.text.push_str(&replacement.text);
            }
            _ => merged.push(replacement),
        }
    }
    merged
}

/// Extends a part so that it does not cut a span into two pieces.
fn covering_whole_spans(spans: &[Span], mut piece: Range<usize>) -> Range<usize> {
    loop {
        let cut = spans.iter().find(|span| {
            let is_apart = span.range.end <= piece.start || piece.end <= span.range.start;
            let is_inside = piece.start <= span.range.start && span.range.end <= piece.end;
            let is_around = span.content.start <= piece.start && piece.end <= span.content.end;
            !is_apart && !is_inside && !is_around
        });
        match cut {
            Some(span) => {
                piece = piece.start.min(span.range.start)..piece.end.max(span.range.end);
            }
            None => return piece,
        }
    }
}

/// Moves the ends of a part behind punctuation when CommonMark would ignore the
/// marks.
///
/// A mark between a letter and punctuation has no effect, as in `は**「重要」**です`.
/// The marks work inside the brackets.
fn between_letters(source: &str, piece: Range<usize>) -> Range<usize> {
    let is_letter = |character: char| character.is_alphanumeric();
    let is_sign = |character: char| !character.is_alphanumeric() && !character.is_whitespace();
    let mut inner = piece.clone();
    if source[..piece.start].ends_with(is_letter) {
        let rest = source[piece.clone()].trim_start_matches(is_sign);
        inner.start = piece.end - rest.len();
    }
    if source[piece.end..].starts_with(is_letter) {
        let rest = source[piece.start..piece.end].trim_end_matches(is_sign);
        inner.end = piece.start + rest.len();
    }
    if inner.start < inner.end {
        inner
    } else {
        piece
    }
}

#[cfg(test)]
mod tests {
    use super::{super::testing::apply, *};

    fn toggled(text: &str, format: InlineFormat) -> String {
        apply(text, |document, markdown| {
            toggle_format(document, markdown, format)
        })
        .unwrap_or_else(|| "none".to_owned())
    }

    fn strong(text: &str) -> String {
        toggled(text, InlineFormat::Strong)
    }

    #[test]
    fn adds_and_removes_a_format() {
        for (before, after) in [
            ("a |b c| d", "a **|b c|** d"),
            ("a **|b c|** d", "a |b c| d"),
            // The command ignores the white space at the ends.
            ("a| b |c", "a| **b** |c"),
            ("a |**b**| c", "a |b| c"),
            // A part of the span removes the whole format.
            ("a **b |c|** d", "a b |c| d"),
        ] {
            assert_eq!(strong(before), after, "{before}");
        }
        assert_eq!(toggled("|a|", InlineFormat::Emphasis), "*|a|*");
        assert_eq!(toggled("|a|", InlineFormat::Strikethrough), "~~|a|~~");
        assert_eq!(toggled("~|a|~", InlineFormat::Strikethrough), "|a|");
        assert_eq!(toggled("_|a|_", InlineFormat::Emphasis), "|a|");
        assert_eq!(toggled("***|a|***", InlineFormat::Emphasis), "**|a|**");
        assert_eq!(toggled("***|a|***", InlineFormat::Strong), "*|a|*");
    }

    #[test]
    fn uses_the_word_at_the_insertion_point() {
        assert_eq!(strong("one tw|o"), "one **tw|o**");
        assert_eq!(strong("one two|"), "one **two|**");
        assert_eq!(strong("**tw|o**"), "tw|o");
        assert_eq!(strong("one | two"), "one **|** two");
        assert_eq!(strong("one **|** two"), "one ****|**** two");
        assert_eq!(strong("|"), "**|**");
        assert_eq!(strong("- |"), "- **|**");
        assert_eq!(strong("カタ|カナ"), "**カタ|カナ**");
        assert_eq!(strong("漢|字"), "漢**|**字");
    }

    #[test]
    fn formats_the_title_of_a_callout() {
        assert_eq!(strong("> [!info] My |title|"), "> [!info] My **|title|**");
        assert_eq!(strong("> [!info] My |"), "> [!info] My **|**");
        assert_eq!(strong("> [!info] My **|**"), "> [!info] My ****|****");
        assert_eq!(strong("> [!in|fo] My title"), "none");
        assert_eq!(strong("> [!info]|"), "none");
    }

    #[test]
    fn extends_and_joins_formats() {
        assert_eq!(strong("|a **b** c|"), "**|a b c|**");
        assert_eq!(strong("**a |b** c|"), "**a |b c|**");
        assert_eq!(strong("*a |b* c|"), "***a |b* c|**");
        assert_eq!(strong("|**a** b|"), "|**a b|**");
    }

    #[test]
    fn formats_each_block_of_the_selection() {
        assert_eq!(
            strong("- |a\n- b\n\n```\nc\n```\nd|"),
            "- **|a**\n- **b**\n\n```\nc\n```\n**d|**"
        );
        assert_eq!(strong("- **|a**\n- **b|**"), "- |a\n- b|");
        assert_eq!(strong("- **|a**\n- b|"), "- **|a**\n- **b|**");
        assert_eq!(
            strong("| ¦a | b¦ |\n|---|---|"),
            "| **¦a** | **b¦** |\n|---|---|"
        );
    }

    #[test]
    fn puts_marks_where_common_mark_accepts_them() {
        assert_eq!(strong("これは|「重要」|です"), "これは|「**重要**」|です");
        assert_eq!(
            strong("これは |「重要」| です"),
            "これは **|「重要」|** です"
        );
        assert_eq!(strong("a|\"b\"|"), "a|\"**b\"|**");
        let markdown = Markdown::parse("これは「**重要**」です");
        assert_eq!(markdown.blocks()[0].spans[0].style, Style::Strong);
    }

    #[test]
    fn code_can_contain_backticks() {
        let code = |text| toggled(text, InlineFormat::Code);
        assert_eq!(code("|a|"), "`|a|`");
        assert_eq!(code("|a`b|"), "``|a`b|``");
        assert_eq!(code("|`` a` ``|"), "|a`|");
        assert_eq!(code("|a`|"), "`` |a`| ``");
    }

    #[test]
    fn code_blocks_have_no_formats() {
        assert_eq!(strong("```\n|a|\n```"), "none");
        assert_eq!(strong("```\n a |\n```"), "none");
        assert_eq!(strong("`a - |- b`"), "none");
    }
}
