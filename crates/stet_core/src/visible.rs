//! The formatted text of a block without its marks.

use std::ops::Range;

use crate::markdown::{Block, Markdown, Span, Style};

/// A part of the formatted text. The formats nest without overlaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece<'a> {
    Open(&'a Span),
    Close(&'a Span),
    /// Text that the reader sees. It can contain line breaks.
    Text(&'a str),
}

/// Returns the pieces of a part of a block.
pub(crate) fn pieces(block: &Block, part: Range<usize>) -> Vec<Piece<'_>> {
    let mut walk = Walk {
        block,
        marks: hidden_marks(block),
        pieces: Vec::new(),
    };
    walk.push_spans(part, &block.spans);
    walk.pieces
}

struct Walk<'a> {
    block: &'a Block,
    /// The marks that are not at the ends of a nested span.
    marks: Vec<Range<usize>>,
    pieces: Vec<Piece<'a>>,
}

/// Returns the marks of the block, and the closing marks of the spans that end after
/// the span around them. A URL next to a format can cause such an overlap.
fn hidden_marks(block: &Block) -> Vec<Range<usize>> {
    let mut marks = block.marks.clone();
    let mut ends = Vec::new();
    for span in &block.spans {
        while ends.pop_if(|end| *end <= span.range.start).is_some() {}
        if ends.last().is_some_and(|end| *end < span.range.end) {
            marks.push(span.content.end..span.range.end);
        }
        ends.push(span.range.end);
    }
    marks.sort_unstable_by_key(|mark| mark.start);
    marks
}

impl<'a> Walk<'a> {
    fn push_spans(&mut self, part: Range<usize>, spans: &'a [Span]) {
        let mut position = part.start;
        let mut index = 0;
        while let Some(span) = spans.get(index) {
            index += 1;
            let start = span.range.start.max(part.start);
            if span.range.end <= part.start || span.range.start >= part.end || start < position {
                continue;
            }
            let others = &spans[index..];
            let inner_count = others
                .iter()
                .take_while(|other| other.range.start < span.range.end)
                .count();
            index += inner_count;
            self.push_text(position..start);
            position = span.range.end.min(part.end);
            let content = span.content.start.max(part.start)..span.content.end.min(part.end);
            // A hard break has no content. A selection can contain only the mark.
            if content.start > content.end || (content.is_empty() && !span.content.is_empty()) {
                continue;
            }
            self.pieces.push(Piece::Open(span));
            if let Style::Entity(text) = &span.style {
                self.pieces.push(Piece::Text(text));
            } else {
                self.push_spans(content, &others[..inner_count]);
            }
            self.pieces.push(Piece::Close(span));
        }
        self.push_text(position..part.end);
    }

    /// Adds the text between two spans without the marks.
    fn push_text(&mut self, range: Range<usize>) {
        let mut position = range.start;
        let first = self.marks.partition_point(|mark| mark.end <= range.start);
        let end = self.block.source.len();
        for mark in self.marks[first..].iter().chain([&(end..end)]) {
            let text = position..mark.start.min(range.end);
            if !text.is_empty() {
                self.pieces.push(Piece::Text(&self.block.source[text]));
            }
            position = position.max(mark.end);
            if position >= range.end {
                break;
            }
        }
    }
}

/// Returns the blocks in a range of the document, and the selected part of each block.
pub(crate) fn selected<'a>(
    markdown: &'a Markdown,
    range: &Range<usize>,
) -> impl Iterator<Item = (&'a Block, Range<usize>)> {
    let range = range.clone();
    let first = markdown.block_at(range.start);
    let blocks = markdown.blocks().iter().enumerate().skip(first);
    blocks.map_while(move |(index, block)| {
        let bounds = markdown.range(index);
        let part = intersection(&bounds, &range)?;
        Some((
            block.as_ref(),
            part.start - bounds.start..part.end - bounds.start,
        ))
    })
}

/// Returns the common bytes of two ranges when there are any.
pub(crate) fn intersection(first: &Range<usize>, second: &Range<usize>) -> Option<Range<usize>> {
    let range = first.start.max(second.start)..first.end.min(second.end);
    (range.start < range.end).then_some(range)
}

/// Returns the text of the pieces without the parts whose format `is_hidden`
/// accepts.
pub(crate) fn text_without(pieces: &[Piece<'_>], is_hidden: impl Fn(&Style) -> bool) -> String {
    let mut result = String::new();
    let mut hidden_depth = 0_usize;
    for piece in pieces {
        match piece {
            Piece::Open(span) => hidden_depth += usize::from(is_hidden(&span.style)),
            Piece::Close(span) => hidden_depth -= usize::from(is_hidden(&span.style)),
            Piece::Text(text) if hidden_depth == 0 => result.push_str(text),
            Piece::Text(_) => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use crate::{markdown::Markdown, testing::Random};

    use super::*;

    #[test]
    fn the_text_is_the_same_as_in_the_editor() {
        let mut random = Random::new();
        for _ in 0..3000 {
            let text = random.text();
            for block in Markdown::parse(&text).blocks() {
                for range in block.text_ranges() {
                    let visible = text_without(&pieces(block, range.clone()), |_| false);
                    assert_eq!(visible, block.present(range, false).text, "{text:?}");
                }
            }
        }
    }

    #[test]
    fn a_selection_can_cut_a_format() {
        let markdown = Markdown::parse("a **bold** [link](b.md)");
        let block = &markdown.blocks()[0];
        let text = |range| text_without(&pieces(block, range), |_| false);
        assert_eq!(text(5..14), "old li");
        // The selection contains only marks.
        assert_eq!(pieces(block, 2..4), []);
        assert_eq!(pieces(block, 5..6).len(), 3);
    }
}
