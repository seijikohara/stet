//! The finished form of a line.

use std::ops::Range;

use super::block::{Block, Style};

/// The format of a run of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextStyle {
    /// Whether the text is bold.
    pub is_strong: bool,
    /// Whether the text is italic.
    pub is_emphasized: bool,
    /// Whether a line crosses the text.
    pub is_struck: bool,
    /// Whether the text has a fixed width.
    pub is_code: bool,
    /// Whether the text is an HTML tag.
    pub is_html: bool,
    /// Whether the text is a mark that the finished form hides.
    pub is_mark: bool,
    /// The index in [`Block::spans`] of the link, of the image, or of the
    /// footnote reference that contains the text.
    pub link: Option<usize>,
}

/// Text with one format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// The bytes of [`Presentation::text`].
    pub range: Range<usize>,
    /// The format.
    pub style: TextStyle,
}

/// A part of a block as the UI draws it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Presentation {
    /// The text without the hidden marks.
    pub text: String,
    /// The formats. The runs cover the text without gaps.
    pub runs: Vec<Run>,
    /// The visible parts, in the order of the text.
    pieces: Vec<Piece>,
    /// The part of the block.
    source: Range<usize>,
}

/// Bytes of the block and the text that represents them.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    source: Range<usize>,
    visible: Range<usize>,
}

impl Presentation {
    /// Returns the position in the block for a position in the text. The position
    /// of a click between two formats is at the end of the first one.
    pub fn to_source(&self, index: usize) -> usize {
        let piece = self
            .pieces
            .iter()
            .find(|piece| index <= piece.visible.end && (index > 0 || !piece.visible.is_empty()));
        match piece {
            Some(piece) if index >= piece.visible.end => piece.source.end,
            Some(piece) => {
                let position = piece.source.start + index.saturating_sub(piece.visible.start);
                position.min(piece.source.end)
            }
            None => self
                .pieces
                .last()
                .map_or(self.source.end, |piece| piece.source.end),
        }
    }

    /// Returns the position in the text for a position in the block. A position
    /// in a hidden mark moves to the text next to the mark.
    pub fn to_visible(&self, index: usize) -> usize {
        self.pieces
            .iter()
            .rev()
            .find(|piece| piece.source.start <= index)
            .map_or(0, |piece| {
                if index >= piece.source.end {
                    piece.visible.end
                } else {
                    let position = piece.visible.start + index - piece.source.start;
                    position.min(piece.visible.end)
                }
            })
    }
}

impl Block {
    /// Returns the text and the formats of a line, of a cell, or of another part
    /// of the block.
    ///
    /// Pass `true` for `shows_marks` when the insertion point is in the part. The
    /// text is then equal to the source.
    pub fn present(&self, part: Range<usize>, shows_marks: bool) -> Presentation {
        let mut presentation = Presentation {
            source: part.clone(),
            ..Presentation::default()
        };
        let mut cuts = vec![part.start, part.end];
        let marks = || self.marks.iter().filter(|mark| intersects(mark, &part));
        let spans = || {
            self.spans
                .iter()
                .enumerate()
                .filter(|(_, span)| intersects(&span.range, &part))
        };
        cuts.extend(marks().flat_map(|mark| [mark.start, mark.end]));
        cuts.extend(spans().flat_map(|(_, span)| {
            [
                span.range.start,
                span.content.start,
                span.content.end,
                span.range.end,
            ]
        }));
        cuts.retain(|cut| part.start <= *cut && *cut <= part.end);
        cuts.sort_unstable();
        cuts.dedup();

        for cut in cuts.windows(2) {
            let source = cut[0]..cut[1];
            let mut style = TextStyle {
                is_mark: marks().any(|mark| intersects(mark, &source)),
                ..TextStyle::default()
            };
            let mut replacement = None;
            for (index, span) in spans() {
                if !intersects(&span.range, &source) {
                    continue;
                }
                style.is_mark |= !intersects(&span.content, &source);
                match &span.style {
                    Style::Strong => style.is_strong = true,
                    Style::Emphasis => style.is_emphasized = true,
                    Style::Strikethrough => style.is_struck = true,
                    Style::Code => style.is_code = true,
                    Style::Html => style.is_html = true,
                    Style::Link(_) | Style::Image(_) | Style::FootnoteReference => {
                        style.link = Some(index);
                    }
                    Style::Entity(text) => replacement = Some(text.as_str()),
                    Style::Escape | Style::HardBreak => {}
                }
            }
            if shows_marks {
                replacement = None;
            } else if style.is_mark {
                continue;
            }
            presentation.push(
                source.clone(),
                replacement.unwrap_or(&self.source[source]),
                style,
            );
        }
        presentation
    }
}

impl Presentation {
    fn push(&mut self, source: Range<usize>, text: &str, style: TextStyle) {
        let start = self.text.len();
        self.text.push_str(text);
        let visible = start..self.text.len();
        match self.runs.last_mut() {
            Some(run) if run.style == style => run.range.end = visible.end,
            _ => self.runs.push(Run {
                range: visible.clone(),
                style,
            }),
        }
        self.pieces.push(Piece { source, visible });
    }
}

fn intersects(first: &Range<usize>, second: &Range<usize>) -> bool {
    first.start < second.end && second.start < first.end
}

#[cfg(test)]
mod tests {
    use crate::markdown::Markdown;

    use super::*;

    fn block(text: &str) -> Block {
        Block::clone(&Markdown::parse(text).blocks()[0])
    }

    fn visible(text: &str) -> String {
        let block = block(text);
        block.present(0..block.lines()[0].end, false).text
    }

    #[test]
    fn hides_the_marks() {
        for (source, expected) in [
            ("# Title #\n", "Title"),
            ("- [ ] a **b** `c`", "a b c"),
            ("> 1. [text](url \"title\")", "text"),
            ("\\*a\\* &amp; &copy;", "*a* & ©"),
            ("***both*** ~~old~~", "both old"),
            ("[[page|name]] [[other#part]]", "name other#part"),
            (
                "<https://a.example> https://b.example",
                "https://a.example https://b.example",
            ),
            ("`` a`b `` line  ", "a`b line  "),
            ("a <b>c</b>", "a <b>c</b>"),
            ("snake_case * 2", "snake_case * 2"),
        ] {
            assert_eq!(visible(source), expected, "{source}");
        }
    }

    #[test]
    fn the_line_of_the_insertion_point_shows_the_source() {
        let source = "- [x] a **b** &amp; [c](d)";
        let block = block(source);
        let presentation = block.present(0..source.len(), true);
        assert_eq!(presentation.text, source);
        for index in 0..=source.len() {
            assert_eq!(presentation.to_source(index), index);
            assert_eq!(presentation.to_visible(index), index);
        }
        let marks = presentation
            .runs
            .iter()
            .filter(|run| run.style.is_mark)
            .map(|run| &presentation.text[run.range.clone()])
            .collect::<Vec<_>>();
        assert_eq!(marks, ["- [x] ", "**", "**", "[", "](d)"]);
    }

    #[test]
    fn formats_can_overlap() {
        let block = block("a **b *c* [d](e)**");
        let presentation = block.present(0..18, false);
        assert_eq!(presentation.text, "a b c d");
        let style = |text: &str| {
            let start = presentation.text.find(text).unwrap();
            presentation
                .runs
                .iter()
                .find(|run| run.range.contains(&start))
                .unwrap()
                .style
        };
        assert_eq!(style("a"), TextStyle::default());
        assert!(style("b").is_strong && !style("b").is_emphasized);
        assert!(style("c").is_strong && style("c").is_emphasized);
        let link = &block.spans[style("d").link.unwrap()];
        assert!(matches!(&link.style, Style::Link(link) if link.target == "e"));
        let covered = presentation.runs.iter().map(|run| run.range.len());
        assert_eq!(covered.sum::<usize>(), presentation.text.len());
    }

    #[test]
    fn converts_the_position_of_a_click() {
        // The text is "a b & c".
        let block = block("# a **b** &amp; c");
        let presentation = block.present(0..17, false);
        assert_eq!(presentation.text, "a b & c");
        let to_source = |index| presentation.to_source(index);
        assert_eq!([0, 1, 2, 3].map(to_source), [2, 3, 4, 7]);
        assert_eq!([4, 5, 6, 7].map(to_source), [10, 15, 16, 17]);
        let to_visible = |index| presentation.to_visible(index);
        assert_eq!([0, 2, 5, 6, 8, 9].map(to_visible), [0, 0, 2, 2, 3, 3]);
        assert_eq!([10, 12, 15, 17].map(to_visible), [4, 5, 5, 7]);
    }

    #[test]
    fn a_line_without_text_has_a_position() {
        let block = block("## ");
        let presentation = block.present(0..3, false);
        assert_eq!(presentation.text, "");
        assert_eq!(presentation.to_source(0), 3);
        assert_eq!(presentation.to_visible(3), 0);
    }
}
