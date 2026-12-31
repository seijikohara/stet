//! Commands that change the notation of a document.
//!
//! Each function returns an [`Edit`] for [`Document::apply`], or `None` when the
//! command has no meaning at the insertion point. `markdown` must have the blocks
//! of the current text.

mod format;
mod heading;
mod link;
mod list;
mod table;

use std::ops::Range;

pub use self::{
    format::{InlineFormat, toggle_format},
    heading::set_heading,
    link::{link_to, toggle_link},
    list::{indent, insert_line_break, outdent, toggle_task},
    table::{Side, align_table, delete_column, delete_row, insert_column, insert_row},
};
use crate::{
    document::{Document, Edit, Replacement, Selection},
    markdown::{Block, BlockKind, Markdown},
};

/// A block with its position in the text.
#[derive(Clone, Copy, Debug)]
struct Placed<'a> {
    index: usize,
    start: usize,
    block: &'a Block,
}

impl Placed<'_> {
    /// Converts a range in the block to a range in the text.
    fn absolute(&self, range: &Range<usize>) -> Range<usize> {
        self.start + range.start..self.start + range.end
    }
}

fn placed(markdown: &Markdown, index: usize) -> Placed<'_> {
    Placed {
        index,
        start: markdown.range(index).start,
        block: &markdown.blocks()[index],
    }
}

/// Returns the blocks that the selection touches.
fn selected_blocks<'a>(
    document: &Document,
    markdown: &'a Markdown,
) -> impl Iterator<Item = Placed<'a>> + use<'a> {
    let range = document.selection().range();
    (markdown.block_at(range.start)..=markdown.block_at(range.end))
        .map(|index| placed(markdown, index))
}

/// Returns whether a place in a block can have links and formats.
fn accepts_marks(block: &Block, place: &Range<usize>) -> bool {
    match &block.kind {
        BlockKind::Paragraph | BlockKind::Heading(_) | BlockKind::Table(_) | BlockKind::Blank => {
            true
        }
        // The name before the title is not text.
        BlockKind::CalloutTitle(title) => !title.text.is_empty() && title.text.start <= place.start,
        _ => false,
    }
}

/// Returns the position after the marks at the start of a line.
fn content_start(block: &Block, line_start: usize) -> usize {
    block
        .marks
        .iter()
        .find(|mark| mark.start == line_start)
        .map_or(line_start, |mark| mark.end)
}

/// Returns the start of a line that is a mark itself, such as the line below a
/// heading. The marks of the containers come before it.
fn mark_line_start(block: &Block, line: &Range<usize>) -> usize {
    let start = content_start(block, line.start);
    if start < line.end { start } else { line.start }
}

/// Returns an edit that keeps the same text selected.
fn edit_around(document: &Document, replacements: Vec<Replacement>) -> Option<Edit> {
    let selection = document.selection().around_same_text(&replacements);
    (!replacements.is_empty()).then_some(Edit {
        replacements,
        selection,
    })
}

/// Returns an edit that replaces one range and puts the insertion point at an
/// offset in the new text.
fn edit_with_caret(range: Range<usize>, text: String, caret: usize) -> Edit {
    let selection = Selection::caret(range.start + caret);
    Edit {
        replacements: vec![Replacement::new(range, text)],
        selection,
    }
}

#[cfg(test)]
mod testing {
    use crate::{
        document::{Contents, Document, Edit, Format, Selection},
        markdown::Markdown,
    };

    /// Reads a text where `|` is the insertion point. Two signs are the ends of
    /// the selection. A table needs `¦` instead.
    pub(super) fn document(text: &str) -> Document {
        let sign = if text.contains('¦') { '¦' } else { '|' };
        let start = text.find(sign).expect("the text has an insertion point");
        let end = text.rfind(sign).unwrap();
        let end = if end == start {
            start
        } else {
            end - sign.len_utf8()
        };
        let mut document = Document::new(Contents::new(text.replace(sign, ""), Format::default()));
        document.select(Selection::over(start..end));
        document
    }

    /// Writes a text in the notation of [`document`].
    fn describe(document: &Document, sign: char) -> String {
        let range = document.selection().range();
        let mut text = document.text().to_owned();
        text.insert(range.end, sign);
        if !range.is_empty() {
            text.insert(range.start, sign);
        }
        text
    }

    /// Applies a command, and checks that the undo restores the text.
    pub(super) fn apply(
        text: &str,
        command: impl Fn(&Document, &Markdown) -> Option<Edit>,
    ) -> Option<String> {
        let mut document = document(text);
        let before = document.clone();
        let edit = command(&document, &Markdown::parse(document.text()))?;
        document.apply(&edit);
        let sign = if text.contains('¦') { '¦' } else { '|' };
        let result = describe(&document, sign);
        document.undo();
        assert_eq!(document.text(), before.text());
        assert_eq!(document.selection(), before.selection());
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        document::{Contents, Format},
        testing::Random,
    };

    /// Every command must accept every document and every selection.
    #[test]
    fn the_commands_accept_unusual_documents() {
        const DOCUMENTS: usize = 2000;
        let mut random = Random::new();
        for _ in 0..DOCUMENTS {
            let text = random.text();
            let markdown = Markdown::parse(&text);
            let mut document = Document::new(Contents::new(text.as_str(), Format::default()));
            document.select(Selection {
                anchor: random.below(text.len() + 1),
                head: random.below(text.len() + 1),
            });
            if random.below(2) == 0 {
                document.move_to(document.selection().head, false);
            }
            let format = [
                InlineFormat::Strong,
                InlineFormat::Emphasis,
                InlineFormat::Strikethrough,
                InlineFormat::Code,
            ][random.below(4)];
            let level = u8::try_from(random.below(7)).unwrap();
            let edits = [
                Some(insert_line_break(&document, &markdown)),
                toggle_format(&document, &markdown, format),
                toggle_link(&document, &markdown),
                link_to(&document, &markdown, "https://a.example"),
                set_heading(&document, &markdown, (level > 0).then_some(level)),
                indent(&document, &markdown),
                outdent(&document, &markdown),
                toggle_task(&document, &markdown, document.selection().head),
                insert_row(&document, &markdown, Side::Before),
                insert_row(&document, &markdown, Side::After),
                insert_column(&document, &markdown, Side::Before),
                insert_column(&document, &markdown, Side::After),
                delete_row(&document, &markdown),
                delete_column(&document, &markdown),
                align_table(&document, &markdown),
            ];
            for edit in edits.iter().flatten() {
                check(&document, edit);
            }
        }
    }

    fn check(document: &Document, edit: &Edit) {
        let mut end = 0;
        for replacement in &edit.replacements {
            assert!(end <= replacement.range.start, "{document:?} {edit:?}");
            end = replacement.range.end;
        }
        let mut changed = document.clone();
        changed.apply(edit);
        assert_eq!(changed.selection(), edit.selection, "{document:?} {edit:?}");
        assert!(changed.selection().range().end <= changed.text().len());
        changed.undo();
        assert_eq!(changed.text(), document.text());
    }
}
