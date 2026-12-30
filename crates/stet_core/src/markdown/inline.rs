//! The parts of a line that the parser does not report.

use std::ops::Range;

use memchr::memchr3;

use super::block::{Definition, Link, LinkKind, Span, Style};
use crate::text;

/// Punctuation that does not belong to a URL when it is at the end.
const TRAILING_PUNCTUATION: [char; 11] = ['?', '!', '.', ',', ':', ';', '*', '_', '~', '\'', '"'];

/// Returns the text between two marks.
///
/// The parser can cut the start of a part that contains the bar of a wiki link, such as
/// `[[![a|b](c)]]`. The part then has no opening mark.
pub(super) fn between(
    text: &str,
    range: &Range<usize>,
    opening: &str,
    closing: &str,
) -> Range<usize> {
    let source = &text[range.clone()];
    let inner = source.strip_prefix(opening).unwrap_or(source);
    let start = range.end - inner.len();
    let inner = inner.strip_suffix(closing).unwrap_or(inner);
    start..start + inner.len()
}

/// Returns the spans in the order of the text, where each span is inside the content of
/// the span around it, and no position is inside a character.
///
/// A part that the parser cut can have inner parts before its start. The reader does not
/// see the text there, so the function removes them.
pub(super) fn nested(source: &str, spans: Vec<Span>) -> Vec<Span> {
    let mut result = Vec::<Span>::with_capacity(spans.len());
    let mut open = Vec::<Range<usize>>::new();
    for mut span in spans {
        while open
            .last()
            .is_some_and(|content| content.end <= span.range.start)
        {
            open.pop();
        }
        let around = open.last().cloned().unwrap_or(0..source.len());
        let range = within(source, &span.range, &around);
        if range.is_empty() && !span.range.is_empty() {
            continue;
        }
        span.content = within(source, &span.content, &range);
        if let Style::Link(link) | Style::Image(link) = &mut span.style {
            link.destination = link
                .destination
                .take()
                .map(|destination| within(source, &destination, &range));
        }
        span.range = range;
        open.push(span.content.clone());
        result.push(span);
    }
    result
}

/// Returns the part of a range that is inside another range, between two characters.
fn within(source: &str, range: &Range<usize>, around: &Range<usize>) -> Range<usize> {
    let valid = |index: usize| {
        let index = index.clamp(around.start, around.end);
        source.floor_char_boundary(index)
    };
    let start = valid(range.start);
    start..valid(range.end).max(start)
}

/// Returns the text of a code span without the backticks and without the space
/// that separates them from the text.
pub(super) fn code_content(text: &str, range: &Range<usize>) -> Range<usize> {
    let source = &text[range.clone()];
    let start = source.len() - source.trim_start_matches('`').len();
    let end = source.len() - source.trim_end_matches('`').len();
    // In a damaged table, the range of the parser can have only one of the marks.
    let ticks = start.min(end).min(source.len() / 2);
    let content = range.start + ticks..range.end - ticks;
    let inner = &text[content.clone()];
    let is_space = |character: char| matches!(character, ' ' | '\n');
    if inner.starts_with(is_space) && inner.ends_with(is_space) && !text::is_blank(inner) {
        content.start + 1..content.end - 1
    } else {
        content
    }
}

/// Returns the visible text and the target of `[[target|text]]`. `inner` is the range
/// between the brackets. `target` is the target of a link that has a bar.
pub(super) fn wiki_parts(
    text: &str,
    inner: Range<usize>,
    target: Option<&str>,
) -> (Range<usize>, Range<usize>) {
    let source = &text[inner.clone()];
    let Some(target) = target else {
        return (inner.clone(), inner);
    };
    // A code span in the target can contain another bar.
    let start = source.floor_char_boundary(target.len());
    let bar = source[start..]
        .find('|')
        .map_or(source.len(), |bar| start + bar);
    let content = (inner.start + bar + 1).min(inner.end)..inner.end;
    // A table needs a backslash before the bar.
    let target = source[..bar].trim_end_matches('\\');
    (content, inner.start..inner.start + target.len())
}

/// Returns the bytes of the URL or the path in `[text](target "title")`. `range`
/// starts after the opening parenthesis.
pub(super) fn destination(text: &str, range: Range<usize>) -> Range<usize> {
    let end = range.end.max(range.start);
    let range = range.start.min(text.len())..end.min(text.len());
    let source = &text[range.clone()];
    let start = range.start + source.len() - source.trim_ascii_start().len();
    let source = &text[start..range.end];
    if let Some(inner) = source.strip_prefix('<') {
        let length = end_of(inner, |character| character == '>');
        return start + 1..start + 1 + length;
    }
    let mut depth = 0_usize;
    let length = end_of(source, |character| {
        match character {
            '(' => depth += 1,
            ')' if depth == 0 => return true,
            ')' => depth -= 1,
            _ => {}
        }
        character.is_ascii_whitespace()
    });
    start..start + length
}

/// Returns the position of the first character that `is_end` accepts. A character
/// after a backslash is not an end.
fn end_of(text: &str, mut is_end: impl FnMut(char) -> bool) -> usize {
    let mut is_escaped = false;
    for (index, character) in text.char_indices() {
        if is_escaped {
            is_escaped = false;
        } else if character == '\\' {
            is_escaped = true;
        } else if is_end(character) {
            return index;
        }
    }
    text.len()
}

/// Reads `[label]: target` at `start`. `target` is the target without escapes.
pub(super) fn definition(source: &str, start: usize, target: Option<String>) -> Option<Definition> {
    let line = source[start..].strip_prefix('[')?;
    let label = &line[..line.find("]:")?];
    let after = start + "[".len() + label.len() + "]:".len();
    let destination = destination(source, after..source.len());
    Some(Definition {
        label: label.to_owned(),
        target: target.unwrap_or_else(|| source[destination.clone()].to_owned()),
        destination,
    })
}

/// Adds the URLs and the email addresses that have no marks around them.
///
/// GitHub continues a URL up to the next white space. This function also stops at
/// a character outside ASCII, because Japanese text has no space after a URL.
pub(super) fn add_automatic_links(source: &str, spans: &mut Vec<Span>) {
    let bytes = source.as_bytes();
    let mut position = 0;
    let mut has_new_spans = false;
    while let Some(sign) =
        memchr3(b':', b'.', b'@', &bytes[position..]).map(|offset| position + offset)
    {
        position = sign + 1;
        let is_blocked = spans.iter().any(|span| {
            let has_own_text = matches!(
                span.style,
                Style::Code | Style::Link(_) | Style::Image(_) | Style::Html
            );
            has_own_text && span.range.contains(&sign)
        });
        if is_blocked {
            continue;
        }
        let Some((mut range, prefix)) = automatic_link(source, sign) else {
            continue;
        };
        for span in spans.iter() {
            // The closing mark of a format around the URL is not part of it.
            if span.range.start < range.start && range.contains(&span.content.end) {
                range.end = span.content.end;
            }
            // Text with its own form, such as `[a](b)`, is not part of it either.
            let ends_url = match span.style {
                Style::Strong | Style::Emphasis | Style::Strikethrough => false,
                Style::Entity(_) => span.range.end >= range.end,
                _ => true,
            };
            if ends_url && range.contains(&span.range.start) {
                range.end = span.range.start;
            }
        }
        if range.end <= sign {
            continue;
        }
        // An underscore in a URL is not emphasis.
        spans.retain(|span| {
            !matches!(
                span.style,
                Style::Strong | Style::Emphasis | Style::Strikethrough
            ) || span.range.start < range.start
                || span.range.end > range.end
        });
        position = range.end;
        has_new_spans = true;
        spans.push(Span {
            range: range.clone(),
            content: range.clone(),
            style: Style::Link(Link {
                kind: LinkKind::Automatic,
                target: format!("{prefix}{}", &source[range.clone()]),
                title: None,
                destination: Some(range),
            }),
        });
    }
    if has_new_spans {
        spans.sort_by_key(|span| (span.range.start, std::cmp::Reverse(span.range.end)));
    }
}

/// Returns the link around the sign at `sign`, and the part of its target that
/// the text does not contain.
fn automatic_link(source: &str, sign: usize) -> Option<(Range<usize>, &'static str)> {
    let (before, after) = source.split_at(sign);
    let starts_word = |start: usize| {
        !source[..start].ends_with(|character: char| character.is_ascii_alphanumeric())
    };
    match source.as_bytes()[sign] {
        b':' => {
            let start = ["https", "http"].into_iter().find_map(|scheme| {
                let start = sign.checked_sub(scheme.len())?;
                before
                    .get(start..)?
                    .eq_ignore_ascii_case(scheme)
                    .then_some(start)
            })?;
            let host = after.strip_prefix("://")?;
            (starts_word(start) && host.starts_with(|first: char| first.is_ascii_alphanumeric()))
                .then(|| (start..url_end(source, start), ""))
        }
        b'.' => {
            let start = sign.checked_sub("www".len())?;
            let has_host = after[1..].starts_with(|first: char| first.is_ascii_alphanumeric());
            (before.ends_with("www") && starts_word(start) && has_host)
                .then(|| (start..url_end(source, start), "http://"))
        }
        _ => {
            let is_local = |character: char| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_' | '+')
            };
            let is_domain = |character: char| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
            };
            let start = before.trim_end_matches(is_local).len();
            let domain = &after[1..];
            let domain = &domain[..domain
                .find(|found| !is_domain(found))
                .unwrap_or(domain.len())];
            let domain = domain.trim_end_matches(['.', '-']);
            let is_address = start < sign
                && domain.starts_with(|first: char| first.is_ascii_alphanumeric())
                && domain.contains('.');
            is_address.then(|| (start..sign + 1 + domain.len(), "mailto:"))
        }
    }
}

/// Returns the end of the URL that starts at `start`.
fn url_end(source: &str, start: usize) -> usize {
    let rest = &source[start..];
    let is_outside = |character: char| {
        !character.is_ascii_graphic() || matches!(character, '<' | '>' | '"' | '`' | '|' | '\\')
    };
    let mut url = &rest[..rest.find(is_outside).unwrap_or(rest.len())];
    loop {
        let shorter = url.trim_end_matches(TRAILING_PUNCTUATION);
        // A closing bracket without a partner belongs to the sentence.
        let shorter = [('(', ')'), ('[', ']')]
            .into_iter()
            .find_map(|(opening, closing)| {
                let is_extra = shorter.matches(closing).count() > shorter.matches(opening).count();
                shorter.strip_suffix(closing).filter(|_| is_extra)
            })
            .unwrap_or(shorter);
        if shorter.len() == url.len() {
            return start + url.len();
        }
        url = shorter;
    }
}
