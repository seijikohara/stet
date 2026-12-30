//! Lines of a page for the results of a search.

use std::ops::Range;

use memchr::memchr_iter;

use crate::text;

/// The bytes of a line that an excerpt shows. A longer line would not fit in a row.
const LENGTH: usize = 240;

/// The bytes before the first match in an excerpt of a longer line.
const CONTEXT: usize = 40;

/// A line of a page, or a part of a long line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Excerpt {
    /// The number of the line. The first line has the number 1.
    pub line: usize,
    /// The position of the excerpt in the text of the page.
    pub start: usize,
    /// The text without the line break.
    pub text: String,
    /// The bytes of [`Self::text`] to emphasize.
    pub matches: Vec<Range<usize>>,
}

/// Returns the lines with the ranges, which must be in the order of the text.
pub(super) fn excerpts(text: &str, ranges: &[Range<usize>]) -> Vec<Excerpt> {
    let mut result = Vec::<Excerpt>::new();
    let mut line = 1;
    let mut counted = 0;
    for range in ranges {
        if let Some(last) = result.last_mut() {
            let end = last.start + last.text.len();
            if range.start < end || (range.start == end && range.is_empty()) {
                let end = range.end.min(end);
                last.matches
                    .push(range.start - last.start..end - last.start);
                continue;
            }
        }
        let bounds = text::line_start(text, range.start)..text::line_end(text, range.start);
        line += memchr_iter(b'\n', &text.as_bytes()[counted..bounds.start]).count();
        counted = bounds.start;
        let start = if bounds.len() <= LENGTH || range.start - bounds.start <= CONTEXT {
            // The indentation takes space, and it has no meaning in a list of results.
            let indentation = text::indentation(&text[bounds.clone()]);
            range.start.min(bounds.start + indentation)
        } else {
            text.ceil_char_boundary(range.start - CONTEXT)
        };
        let end = text.floor_char_boundary(bounds.end.min(start + LENGTH));
        // A match can continue after the excerpt.
        let visible = range.start - start..range.end.min(end).max(range.start) - start;
        result.push(Excerpt {
            line,
            start,
            text: text[start..end].to_owned(),
            matches: vec![visible],
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, word: &str) -> Vec<Excerpt> {
        let ranges = text
            .match_indices(word)
            .map(|(start, found)| start..start + found.len())
            .collect::<Vec<_>>();
        let excerpts = excerpts(text, &ranges);
        for excerpt in &excerpts {
            assert!(text[excerpt.start..].starts_with(&excerpt.text));
            for range in &excerpt.matches {
                assert_eq!(&excerpt.text[range.clone()], word);
            }
        }
        let count = excerpts.iter().map(|excerpt| excerpt.matches.len());
        assert_eq!(count.sum::<usize>(), ranges.len());
        excerpts
    }

    #[test]
    fn groups_the_matches_of_a_line() {
        let excerpts = found("x\n\n  a x x\r\nb\nx", "x");
        let lines = excerpts
            .iter()
            .map(|excerpt| (excerpt.line, excerpt.text.as_str(), excerpt.matches.len()))
            .collect::<Vec<_>>();
        assert_eq!(lines, [(1, "x", 1), (3, "a x x", 2), (5, "x", 1)]);
    }

    #[test]
    fn a_long_line_has_an_excerpt_for_each_part() {
        let text = format!("{0}検索{0}検索 検索", "長い行".repeat(200));
        let excerpts = found(&text, "検索");
        assert_eq!(excerpts.len(), 2);
        assert!(excerpts.iter().all(|excerpt| excerpt.line == 1));
        assert_eq!(excerpts[1].matches.len(), 2);
    }

    #[test]
    fn a_match_can_have_many_lines() {
        let excerpts = excerpts("ab\ncd", std::slice::from_ref(&(1..4)));
        assert_eq!(excerpts[0].text, "ab");
        assert_eq!(excerpts[0].matches, std::slice::from_ref(&(1..2)));
    }
}
