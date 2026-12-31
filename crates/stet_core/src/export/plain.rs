//! The text of a document without marks.

use std::ops::Range;

use super::{checkbox, is_comment};
use crate::{
    markdown::{Block, BlockKind, Container, Markdown, Style},
    visible::{self, Piece},
};

/// The indentation of a list inside another list.
const INDENTATION: &str = "  ";

pub(super) fn text(markdown: &Markdown, selection: &Range<usize>) -> String {
    let mut paragraphs = Vec::<String>::new();
    for (block, part) in visible::selected(markdown, selection) {
        let Some(text) = block_text(block, &part) else {
            continue;
        };
        // The parts without text can leave more than one empty line.
        let follows_blank = paragraphs.last().is_none_or(String::is_empty);
        if block.kind != BlockKind::Blank || !follows_blank {
            paragraphs.push(text);
        }
    }
    paragraphs.join("\n").trim_end_matches('\n').to_owned()
}

/// Returns the text of a part of a block, or `None` when the reader does not see it.
fn block_text(block: &Block, part: &Range<usize>) -> Option<String> {
    let text = match &block.kind {
        BlockKind::Blank => String::new(),
        BlockKind::Paragraph | BlockKind::Heading(_) => {
            let parts = block.text_ranges();
            let texts = parts
                .iter()
                .filter_map(|text| visible_text(block, text, part));
            texts.collect()
        }
        BlockKind::Table(table) => {
            let rows = table.rows.iter().filter_map(|row| {
                let cells = row.iter().map(|cell| visible_text(block, cell, part));
                let cells = cells.collect::<Vec<_>>();
                let is_selected = cells.iter().any(Option::is_some);
                is_selected.then(|| {
                    let first = cells.iter().position(Option::is_some).unwrap_or_default();
                    let cells = cells.into_iter().skip(first).map(Option::unwrap_or_default);
                    cells.collect::<Vec<_>>().join("\t")
                })
            });
            rows.collect::<Vec<_>>().join("\n")
        }
        BlockKind::Code(code) => {
            let lines = code.lines.iter();
            let lines = lines
                .filter(|line| line.start <= part.end && part.start <= line.end)
                .map(|line| {
                    visible::intersection(line, part).map_or("", |line| &block.source[line])
                });
            lines.collect::<Vec<_>>().join("\n")
        }
        BlockKind::Html if !is_comment(&block.source) => {
            let pieces = visible::pieces(block, part.clone());
            visible::text_without(&pieces, |_| false)
                .trim_end()
                .to_owned()
        }
        BlockKind::CalloutTitle(title) if title.text.is_empty() => title.name.clone(),
        BlockKind::CalloutTitle(title) => visible_text(block, &title.text, part)?,
        BlockKind::Html | BlockKind::Rule | BlockKind::Definition(_) | BlockKind::FrontMatter => {
            return None;
        }
    };
    Some(prefix(block, part) + &text)
}

fn visible_text(block: &Block, text: &Range<usize>, part: &Range<usize>) -> Option<String> {
    let range = visible::intersection(text, part)?;
    let mut result = String::new();
    let mut is_in_comment = false;
    for piece in visible::pieces(block, range) {
        match piece {
            Piece::Open(span) => match span.style {
                Style::FootnoteReference => result.push('['),
                Style::Html => is_in_comment = is_comment(&block.source[span.range.clone()]),
                _ => {}
            },
            Piece::Close(span) => match span.style {
                Style::FootnoteReference => result.push(']'),
                Style::Html => is_in_comment = false,
                _ => {}
            },
            Piece::Text(text) if !is_in_comment => result.push_str(text),
            Piece::Text(_) => {}
        }
    }
    Some(result)
}

/// Returns the selected bullets, numbers, and labels at the start of the block.
fn prefix(block: &Block, part: &Range<usize>) -> String {
    let mut result = String::new();
    let mut indentation = String::new();
    for container in &block.containers {
        let (marker, text) = match container {
            Container::Quote { .. } => continue,
            Container::Item(item) => {
                let bullet = item
                    .number
                    .map_or("- ".to_owned(), |number| format!("{number}. "));
                let checkbox = item.task.map_or("", checkbox);
                (&item.marker, format!("{bullet}{checkbox}"))
            }
            Container::Footnote { label, marker } => (marker, format!("[{label}] ")),
        };
        match marker {
            Some(marker) if part.start <= marker.start => result.push_str(&text),
            _ if matches!(container, Container::Item(_)) => indentation.push_str(INDENTATION),
            _ => {}
        }
    }
    // The other lines of an item need no indentation, because they are other paragraphs.
    if result.is_empty() {
        result
    } else {
        indentation + &result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(source: &str) -> String {
        text(&Markdown::parse(source), &(0..source.len()))
    }

    #[test]
    fn removes_the_marks() {
        for (source, expected) in [
            ("# Title #\n\ntext\n", "Title\n\ntext"),
            ("a **b** `c` [d](e) &amp; \\*\n", "a b c d & *"),
            ("> one\n> two\n", "one\ntwo"),
            ("> [!TIP]\n> text\n", "Tip\ntext"),
            ("- a\n  - [x] b\n- c\n", "- a\n  - ☑ b\n- c"),
            ("3. a\n3. b\n", "3. a\n4. b"),
            ("```rust\nfn a() {\n\n}\n```\n", "fn a() {\n\n}"),
            ("| a | b |\n|---|---|\n| 1 | |\n", "a\tb\n1\t"),
            ("a[^1]\n\n[^1]: note\n", "a[1]\n\n[1] note"),
            ("---\na: b\n---\n\na\n\n[x]: y\n\n***\n\nb\n", "a\n\nb"),
            (
                "a <!-- hidden -->b\n\n<!-- hidden -->\n\n<b>c</b>\n",
                "a b\n\n<b>c</b>",
            ),
            ("![alt](b.png)", "alt"),
        ] {
            assert_eq!(plain(source), expected, "{source}");
        }
    }

    #[test]
    fn copies_a_selection() {
        let source = "- one **two**\n- three\n\n```\nabc\ndef\n```\n";
        let markdown = Markdown::parse(source);
        assert_eq!(text(&markdown, &(3..10)), "ne tw");
        assert_eq!(text(&markdown, &(3..19)), "ne two\n- thr");
        assert_eq!(text(&markdown, &(29..32)), "c\nd");
        assert_eq!(text(&markdown, &(5..5)), "");
    }
}
