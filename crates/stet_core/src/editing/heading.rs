//! Headings.

use super::{Placed, content_start, edit_around, mark_line_start, selected_blocks};
use crate::{
    document::{Document, Edit, Replacement},
    markdown::{BlockKind, Markdown},
    text,
};

/// Changes the selected lines to a heading with a level from 1 to 6, or to a
/// paragraph.
///
/// A heading with a line of `=` or `-` below it keeps this notation for the levels
/// 1 and 2.
pub fn set_heading(document: &Document, markdown: &Markdown, level: Option<u8>) -> Option<Edit> {
    let selection = document.selection().range();
    let mark = level.map_or(String::new(), |level| "#".repeat(level.into()) + " ");
    let mut replacements = Vec::new();
    for placed in selected_blocks(document, markdown) {
        let block = placed.block;
        let lines = block.lines();
        match block.kind {
            BlockKind::Heading(_) if lines.len() > 1 => {
                replacements.extend(underlined(&placed, level, &mark));
            }
            BlockKind::Heading(_) => {
                let start = block.source.find('#').unwrap_or(0);
                let signs = block.source[start..].len()
                    - block.source[start..].trim_start_matches('#').len();
                let end = start + signs + text::indentation(&block.source[start + signs..]);
                let old = placed.absolute(&(start..end));
                if document.text()[old.clone()] != mark {
                    replacements.push(Replacement::new(old, mark.clone()));
                }
            }
            BlockKind::Paragraph | BlockKind::Blank if level.is_some() => {
                let is_selected = |line: &std::ops::Range<usize>| {
                    let line = placed.absolute(line);
                    line.start <= selection.end && selection.start <= line.end
                };
                for line in lines.into_iter().filter(is_selected) {
                    let start = content_start(block, line.start);
                    // An empty line in a selection of several lines stays empty.
                    if start < line.end || selection.is_empty() {
                        replacements.push(Replacement::new(
                            placed.absolute(&(start..start)),
                            mark.clone(),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    let mut edit = edit_around(document, replacements)?;
    if selection.is_empty() {
        // The user continues to type behind the new mark.
        edit.selection = document.selection().after(&edit.replacements);
    }
    Some(edit)
}

/// Returns the replacements for a heading with a line below it.
fn underlined(placed: &Placed<'_>, level: Option<u8>, mark: &str) -> Vec<Replacement> {
    let block = placed.block;
    let lines = block.lines();
    let (first, last) = (&lines[0], &lines[lines.len() - 1]);
    let underline = text::trimmed(&block.source, mark_line_start(block, last)..last.end);
    let sign = match level {
        Some(1) => "=",
        Some(2) => "-",
        _ => {
            let start = content_start(block, first.start);
            let previous_end = lines[lines.len() - 2].end;
            let mut replacements = Vec::new();
            if !mark.is_empty() {
                replacements.push(Replacement::new(placed.absolute(&(start..start)), mark));
                // The other notation has room for one line.
                for pair in lines[..lines.len() - 1].windows(2) {
                    let end = content_start(block, pair[1].start);
                    replacements.push(Replacement::new(placed.absolute(&(pair[0].end..end)), " "));
                }
            }
            replacements.push(Replacement::new(
                placed.absolute(&(previous_end..last.end)),
                "",
            ));
            return replacements;
        }
    };
    let new = sign.repeat(underline.len());
    if block.source[underline.clone()] == new {
        return Vec::new();
    }
    vec![Replacement::new(placed.absolute(&underline), new)]
}

#[cfg(test)]
mod tests {
    use super::{super::testing::apply, *};

    fn heading(text: &str, level: u8) -> String {
        apply(text, |document, markdown| {
            set_heading(document, markdown, (level > 0).then_some(level))
        })
        .unwrap_or_else(|| "none".to_owned())
    }

    #[test]
    fn changes_the_level() {
        assert_eq!(heading("a|b", 2), "## a|b");
        assert_eq!(heading("## a|b ##", 3), "### a|b ##");
        assert_eq!(heading("#  a|b", 0), "a|b");
        assert_eq!(heading("# a|b", 1), "none");
        assert_eq!(heading("a|b", 0), "none");
        assert_eq!(heading("|", 1), "# |");
        assert_eq!(heading("> - |a", 1), "> - # |a");
        assert_eq!(heading("one\ntw|o\nthree", 1), "one\n# tw|o\nthree");
        assert_eq!(heading("|a\n\nb|", 1), "# |a\n\n# b|");
        assert_eq!(heading("```\n|a\n```", 1), "none");
    }

    #[test]
    fn changes_a_heading_with_a_line_below() {
        assert_eq!(heading("a|b\n===\nc", 2), "a|b\n---\nc");
        assert_eq!(heading("> a|b\n> ---\n", 1), "> a|b\n> ===\n");
        assert_eq!(heading("a|b\nc\n---\n\nd", 3), "### a|b c\n\nd");
        assert_eq!(heading("a|b\n---\n", 0), "a|b\n");
        assert_eq!(heading("a|b\n---", 2), "none");
    }
}
