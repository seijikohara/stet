//! The text that the reader sees, with the position of each part in the source.

use std::ops::Range;

use crate::{Finding, Prose, Replacement, Rule, SpanKind, script::is_wide};

/// The character in the place of a literal, such as inline code. Unicode
/// reserves it for objects in a text.
pub(crate) const LITERAL: char = '\u{FFFC}';

/// The visible text of a block. It contains no syntax. Each soft line break is
/// a space or nothing, and each hard line break is `\n`.
#[derive(Debug)]
pub(crate) struct Text<'a> {
    pub prose: &'a Prose<'a>,
    pub visible: String,
    /// `visible` with ASCII letters in lower case. The positions are the same.
    pub lower: String,
    segments: Vec<Segment>,
}

/// A part of the visible text that comes from one place in the source.
#[derive(Debug)]
struct Segment {
    visible: usize,
    source: Range<usize>,
}

impl<'a> Text<'a> {
    pub fn new(prose: &'a Prose<'a>) -> Self {
        let mut builder = Builder::default();
        let source = prose.text;
        let base = prose.range.start;
        let mut spans: Vec<_> = prose
            .spans
            .iter()
            .filter(|span| span.kind != SpanKind::Link)
            .filter_map(|span| {
                let start = span.range.start.checked_sub(base)?;
                let end = span.range.end.checked_sub(base)?;
                source.get(start..end)?;
                Some((start..end, span.kind))
            })
            .collect();
        spans.sort_by_key(|(range, _)| (range.start, range.end));

        let mut position = 0;
        for (range, kind) in spans {
            // A span inside the span before it has no visible text of its own.
            if range.start < position {
                continue;
            }
            builder.push_text(&source[position..range.start], position);
            match kind {
                SpanKind::Literal => builder.push(LITERAL, range.clone()),
                SpanKind::LineBreak => builder.push('\n', range.clone()),
                SpanKind::Syntax | SpanKind::Link => {}
            }
            position = range.end;
        }
        builder.push_text(&source[position..], position);

        Self {
            prose,
            lower: builder.visible.to_ascii_lowercase(),
            visible: builder.visible,
            segments: builder.segments,
        }
    }

    /// Returns the position in the document of a part of the visible text.
    pub fn source_range(&self, visible: &Range<usize>) -> Range<usize> {
        let base = self.prose.range.start;
        if visible.is_empty() || self.segments.is_empty() {
            return base..base;
        }
        let first = self.segment_at(visible.start);
        let start = if self.is_linear(first) {
            first.source.start + visible.start - first.visible
        } else {
            first.source.start
        };
        let last = self.segment_at(visible.end - 1);
        let end = if self.is_linear(last) {
            last.source.start + visible.end - last.visible
        } else {
            last.source.end
        };
        base + start..base + end
    }

    /// Returns the source at a range of the document inside the block.
    pub fn source(&self, range: &Range<usize>) -> &'a str {
        let base = self.prose.range.start;
        &self.prose.text[range.start - base..range.end - base]
    }

    /// Returns the visible part of a range of the document.
    pub fn visible_range(&self, source: &Range<usize>) -> Range<usize> {
        let base = self.prose.range.start;
        let position = |target: usize| {
            let target = target.saturating_sub(base);
            let index = self
                .segments
                .partition_point(|segment| segment.source.end <= target);
            self.segments
                .get(index)
                .map_or(self.visible.len(), |segment| {
                    segment.visible + target.saturating_sub(segment.source.start)
                })
        };
        let start = position(source.start).min(self.visible.len());
        let end = position(source.end).min(self.visible.len());
        start..end.max(start)
    }

    /// Creates a finding without replacements.
    pub fn finding(
        &self,
        rule: Rule,
        visible: &Range<usize>,
        reason: impl Into<String>,
        advice: impl Into<String>,
    ) -> Finding {
        Finding {
            range: self.source_range(visible),
            rule,
            severity: rule.severity(),
            reason: reason.into(),
            advice: advice.into(),
            replacements: Vec::new(),
        }
    }

    /// Creates a replacement, or returns `None` if it would remove syntax or a
    /// literal.
    pub fn replacement(
        &self,
        visible: &Range<usize>,
        text: impl Into<String>,
    ) -> Option<Replacement> {
        let range = self.source_range(visible);
        let keeps_everything =
            range.len() == visible.len() && !self.visible[visible.clone()].contains(LITERAL);
        keeps_everything.then(|| Replacement {
            range,
            text: text.into(),
        })
    }

    fn segment_at(&self, position: usize) -> &Segment {
        let next = self
            .segments
            .partition_point(|segment| segment.visible <= position);
        &self.segments[next.saturating_sub(1)]
    }

    /// Returns whether each byte of the segment has its own byte in the source.
    fn is_linear(&self, segment: &Segment) -> bool {
        !self.visible[segment.visible..].starts_with([LITERAL, '\n'])
    }
}

#[derive(Default)]
struct Builder {
    visible: String,
    segments: Vec<Segment>,
    /// The position of a soft line break whose effect depends on the next
    /// character.
    soft_break: Option<usize>,
}

impl Builder {
    fn push_text(&mut self, text: &str, start: usize) {
        for (offset, character) in text.char_indices() {
            let position = start + offset;
            if matches!(character, '\n' | '\r') {
                self.soft_break.get_or_insert(position);
            } else if self.soft_break.is_none() || !character.is_whitespace() {
                self.push(character, position..position + character.len_utf8());
            }
        }
    }

    fn push(&mut self, character: char, source: Range<usize>) {
        if let Some(position) = self.soft_break.take() {
            // Japanese has no spaces between words, so a line break adds none.
            let previous = self.visible.chars().next_back();
            let needs_space = previous.is_some_and(|previous| {
                !previous.is_whitespace() && !(is_wide(previous) && is_wide(character))
            });
            if needs_space && character != '\n' {
                self.append(' ', position..position + 1);
            }
        }
        self.append(character, source);
    }

    fn append(&mut self, character: char, source: Range<usize>) {
        let is_plain = |character| !matches!(character, LITERAL | '\n');
        let previous = self.visible.chars().next_back();
        match self.segments.last_mut() {
            Some(last)
                if last.source.end == source.start
                    && is_plain(character)
                    && previous.is_some_and(is_plain) =>
            {
                last.source.end = source.end;
            }
            _ => self.segments.push(Segment {
                visible: self.visible.len(),
                source,
            }),
        }
        self.visible.push(character);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ProseKind, Span};

    const START: usize = 100;

    /// Creates a block at `START` with spans at positions relative to the text.
    fn prose<'a>(text: &'a str, spans: &[(Range<usize>, SpanKind)]) -> Prose<'a> {
        let spans = spans.iter().map(|(range, kind)| Span {
            range: range.start + START..range.end + START,
            kind: *kind,
        });
        Prose {
            spans: spans.collect(),
            ..Prose::new(ProseKind::Paragraph, START, text)
        }
    }

    /// Returns the source of the first occurrence of `part` in the visible text.
    fn source_of<'a>(text: &Text<'a>, part: &str) -> &'a str {
        let start = text.visible.find(part).unwrap();
        let range = text.source_range(&(start..start + part.len()));
        &text.prose.text[range.start - START..range.end - START]
    }

    #[test]
    fn syntax_is_invisible_and_a_literal_is_one_character() {
        let block = prose(
            "Run **now** `ls -l` here",
            &[
                (4..6, SpanKind::Syntax),
                (9..11, SpanKind::Syntax),
                (12..19, SpanKind::Literal),
            ],
        );
        let text = Text::new(&block);
        assert_eq!(text.visible, "Run now \u{FFFC} here");
        assert_eq!(source_of(&text, "now"), "now");
        assert_eq!(source_of(&text, "\u{FFFC}"), "`ls -l`");
        assert_eq!(source_of(&text, "Run now"), "Run **now");
        assert_eq!(source_of(&text, "here"), "here");
    }

    #[test]
    fn a_soft_line_break_is_a_space_only_between_words() {
        let block = prose("one\n> two", &[(4..6, SpanKind::Syntax)]);
        assert_eq!(Text::new(&block).visible, "one two");
        assert_eq!(Text::new(&prose("one \n  two", &[])).visible, "one two");
        assert_eq!(Text::new(&prose("one\r\ntwo", &[])).visible, "one two");

        let block = prose("設定を\n保存する。", &[]);
        let text = Text::new(&block);
        assert_eq!(text.visible, "設定を保存する。");
        assert_eq!(source_of(&text, "を保"), "を\n保");
    }

    #[test]
    fn a_replacement_never_removes_syntax_or_literals() {
        let block = prose(
            "in *order* to `x`",
            &[
                (3..4, SpanKind::Syntax),
                (9..10, SpanKind::Syntax),
                (14..17, SpanKind::Literal),
            ],
        );
        let text = Text::new(&block);
        assert_eq!(text.replacement(&(0..11), "to"), None);
        assert_eq!(text.replacement(&(12..15), "to"), None);
        assert_eq!(
            text.replacement(&(3..8), "case"),
            Some(Replacement {
                range: START + 4..START + 9,
                text: "case".to_owned()
            })
        );
    }

    #[test]
    fn spans_that_do_not_fit_are_ignored() {
        let mut block = prose(
            "設定 x",
            &[(1..4, SpanKind::Literal), (6..90, SpanKind::Syntax)],
        );
        block.spans.push(Span {
            range: 0..START + 3,
            kind: SpanKind::Syntax,
        });
        assert_eq!(Text::new(&block).visible, "設定 x");
    }

    #[test]
    fn finds_the_visible_part_of_a_source_range() {
        let block = prose(
            "a [**b** c](u) d",
            &[
                (2..5, SpanKind::Syntax),
                (6..8, SpanKind::Syntax),
                (10..14, SpanKind::Syntax),
            ],
        );
        let text = Text::new(&block);
        assert_eq!(text.visible, "a b c d");
        let range = text.visible_range(&(START + 3..START + 10));
        assert_eq!(&text.visible[range], "b c");
    }
}
