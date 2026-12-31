//! The search in the text of all pages.

use std::{
    ops::Range,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use regex::{Captures, Regex, RegexBuilder};

use super::{Excerpt, Index, excerpt};
use crate::{
    Control, Error,
    document::{Edit, Encoding, Replacement, Selection},
    parallel,
    script::is_word_boundary,
};

/// The text to search for, and the options of the search.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SearchQuery {
    /// The text or the regular expression.
    pub text: String,
    /// Whether `a` differs from `A`.
    pub is_case_sensitive: bool,
    /// Whether a match must start and end at the boundary of a word. In Japanese text,
    /// a word ends where the script changes.
    pub matches_whole_words: bool,
    /// Whether the text is a regular expression. `^` and `$` are the ends of a line.
    pub is_regex: bool,
}

/// A query that is ready for a search. The UI can also use it in the open document.
#[derive(Clone, Debug)]
pub struct Pattern {
    /// An empty query has no expression, and it matches nothing.
    regex: Option<Regex>,
    matches_whole_words: bool,
    /// Whether a replacement can refer to the groups of the expression.
    is_regex: bool,
}

/// The query for the documents of a folder, which can have several encodings.
#[derive(Debug)]
pub(super) struct Patterns {
    unicode: Pattern,
    /// Shift_JIS and EUC-JP have the same signs.
    japanese: Pattern,
}

/// The matches in a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchResults {
    /// The files with a match, in the order of their paths.
    pub files: Vec<FileMatches>,
    /// Whether the results contain all matches. The search ends at the limit.
    pub is_complete: bool,
}

/// The matches in one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMatches {
    /// The file.
    pub path: Arc<Path>,
    /// The lines with a match.
    pub excerpts: Vec<Excerpt>,
}

impl Patterns {
    /// Prepares a query. The errors are the same as for [`Pattern::new`].
    pub(super) fn new(query: &SearchQuery) -> Result<Self, Error> {
        Ok(Self {
            unicode: Pattern::new(query)?,
            japanese: Pattern::for_encoding(query, Encoding::ShiftJis)?,
        })
    }

    /// Returns the pattern for a document with this encoding.
    pub(super) fn get(&self, encoding: Encoding) -> &Pattern {
        if encoding.is_japanese() {
            &self.japanese
        } else {
            &self.unicode
        }
    }
}

impl Pattern {
    /// Prepares a query for a document with this encoding. Shift_JIS and EUC-JP do not
    /// have some signs of the keyboard, such as `〜`. The query then has the signs that the
    /// document has for them.
    ///
    /// # Errors
    ///
    /// The errors are the same as for [`Pattern::new`].
    pub fn for_encoding(query: &SearchQuery, encoding: Encoding) -> Result<Self, Error> {
        let adapted = SearchQuery {
            text: encoding.adapt(&query.text).into_owned(),
            ..query.clone()
        };
        // In an expression such as `[£-§]`, the other sign can be after the end of the range.
        Self::new(&adapted).or_else(|_| Self::new(query))
    }

    /// Prepares a query for a document in Unicode.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPattern`] when the text is not a valid regular
    /// expression.
    pub fn new(query: &SearchQuery) -> Result<Self, Error> {
        let regex = (!query.text.is_empty()).then(|| {
            let text = if query.is_regex {
                query.text.clone()
            } else {
                regex::escape(&query.text)
            };
            RegexBuilder::new(&text)
                .case_insensitive(!query.is_case_sensitive)
                .multi_line(true)
                .crlf(true)
                .build()
        });
        Ok(Self {
            regex: regex.transpose().map_err(|error| invalid(&error))?,
            matches_whole_words: query.matches_whole_words,
            is_regex: query.is_regex,
        })
    }

    /// Returns the matches in the order of the text. A match is never empty.
    pub fn matches<'a>(&'a self, text: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        let mut position = 0;
        std::iter::from_fn(move || {
            let regex = self.regex.as_ref()?;
            loop {
                let found = regex.find_at(text, position)?;
                let range = found.range();
                let is_match = !range.is_empty()
                    && (!self.matches_whole_words || has_word_boundaries(text, &range));
                if is_match {
                    position = range.end;
                    return Some(range);
                }
                // Another match can start inside the range.
                let next = text[range.start..].chars().next()?;
                position = range.start + next.len_utf8();
            }
        })
    }

    /// Returns the edit that replaces some [matches](Self::matches) with `template`.
    /// `selection` is the selection before the edit, and it follows its text.
    ///
    /// For a regular expression, `$1` and `${name}` in the template stand for the text
    /// of a group, and `$$` stands for a dollar sign. A reference to a group that does
    /// not exist stays as it is.
    pub fn replace(
        &self,
        text: &str,
        matches: &[Range<usize>],
        template: &str,
        selection: Selection,
    ) -> Edit {
        let new_text = |range: &Range<usize>| {
            let regex = self.regex.as_ref().filter(|_| self.is_regex);
            let found =
                regex.and_then(|regex| Some((regex, regex.captures_at(text, range.start)?)));
            found.map_or_else(
                || template.to_owned(),
                |(regex, captures)| expand(template, regex, &captures),
            )
        };
        let replacements: Vec<_> = matches
            .iter()
            .map(|range| Replacement::new(range.clone(), new_text(range)))
            .collect();
        Edit {
            selection: selection.after(&replacements),
            replacements,
        }
    }
}

/// Returns the template with the text of the groups.
fn expand(template: &str, regex: &Regex, captures: &Captures<'_>) -> String {
    let mut expanded = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('$') {
        let (text, length) = reference(after, regex, captures).unwrap_or(("$", 0));
        expanded.push_str(before);
        expanded.push_str(text);
        rest = &after[length..];
    }
    expanded + rest
}

/// Returns the text for the reference after a dollar sign, and the length of the
/// reference.
///
/// The syntax of the crate `regex` reads `$1st` as a group with the name `1st`, and
/// removes unknown groups. The user would lose text without a message.
fn reference<'a>(after: &str, regex: &Regex, captures: &Captures<'a>) -> Option<(&'a str, usize)> {
    if after.starts_with('$') {
        return Some(("$", 1));
    }
    let (group, length) = if let Some(braced) = after.strip_prefix('{') {
        let (group, _) = braced.split_once('}')?;
        (group, group.len() + "{}".len())
    } else {
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        (&after[..digits], digits)
    };
    let index = group.parse().ok().or_else(|| {
        let mut names = regex.capture_names();
        names.position(|name| name == Some(group))
    })?;
    let group = (index < captures.len()).then(|| captures.get(index))?;
    // A group that took no part in the match has no text.
    Some((group.map_or("", |found| found.as_str()), length))
}

fn has_word_boundaries(text: &str, range: &Range<usize>) -> bool {
    let (before, rest) = text.split_at(range.start);
    let (found, after) = rest.split_at(range.len());
    is_word_boundary(before.chars().next_back(), found.chars().next())
        && is_word_boundary(found.chars().next_back(), after.chars().next())
}

/// Returns the explanation without the drawing that shows the position.
fn invalid(error: &regex::Error) -> Error {
    let message = error.to_string();
    let reason = message.lines().last().unwrap_or_default();
    Error::InvalidPattern(reason.trim_start_matches("error: ").to_owned())
}

impl Index {
    /// Searches the text of all pages on the disk.
    ///
    /// The results contain the first `limit` matches. A new query must cancel the
    /// search before it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidPattern`] for an invalid regular expression, and
    /// [`Error::Canceled`] after a cancellation.
    pub fn search(
        &self,
        query: &SearchQuery,
        limit: usize,
        control: &Control,
    ) -> Result<SearchResults, Error> {
        let patterns = Patterns::new(query)?;
        let count = AtomicUsize::new(0);
        // The threads take the pages in their order, so only the last pages stay
        // without a search.
        let found = parallel::map(&self.files_with_pages(), control, |(file, page)| {
            if count.load(Ordering::Relaxed) > limit {
                return None;
            }
            // One more match shows that the results are not complete.
            let ranges = patterns
                .get(file.encoding)
                .matches(&page.text)
                .take(limit + 1)
                .take_while(|_| !control.is_canceled())
                .collect::<Vec<_>>();
            count.fetch_add(ranges.len(), Ordering::Relaxed);
            Some((&file.path, *page, ranges))
        })?;

        let mut remaining = limit;
        let mut files = Vec::new();
        for (path, page, mut ranges) in found.into_iter().flatten() {
            ranges.truncate(remaining);
            remaining -= ranges.len();
            if !ranges.is_empty() {
                files.push(FileMatches {
                    path: Arc::clone(path),
                    excerpts: excerpt::excerpts(&page.text, &ranges),
                });
            }
        }
        Ok(SearchResults {
            files,
            is_complete: count.into_inner() <= limit,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        document::{Contents, Document, Format},
        library::testing::Folder,
    };

    fn found(query: &SearchQuery, text: &str) -> Vec<String> {
        let pattern = Pattern::new(query).unwrap();
        let matches = pattern.matches(text);
        matches.map(|range| text[range].to_owned()).collect()
    }

    fn query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.to_owned(),
            ..SearchQuery::default()
        }
    }

    #[test]
    fn follows_the_options() {
        let text = "Cat cat concat C++ c+ a.b axb";
        assert_eq!(found(&query("cat"), text), ["Cat", "cat", "cat"]);
        assert_eq!(found(&query("a.b"), text), ["a.b"]);
        assert_eq!(found(&query(""), text), [""; 0]);
        let sensitive = SearchQuery {
            is_case_sensitive: true,
            ..query("cat")
        };
        assert_eq!(found(&sensitive, text), ["cat", "cat"]);
        let words = SearchQuery {
            matches_whole_words: true,
            ..query("cat")
        };
        assert_eq!(found(&words, text), ["Cat", "cat"]);
        let sign = SearchQuery {
            matches_whole_words: true,
            ..query("c++")
        };
        assert_eq!(found(&sign, text), ["C++"]);
        let regex = SearchQuery {
            is_regex: true,
            ..query("a.b")
        };
        assert_eq!(found(&regex, text), ["a.b", "axb"]);
    }

    #[test]
    fn an_expression_stays_valid_in_each_encoding() {
        let regex = |text| SearchQuery {
            is_regex: true,
            ..query(text)
        };
        let found = |text, encoding| {
            let pattern = Pattern::for_encoding(&regex(text), encoding).unwrap();
            let text = "1￡ 2§";
            let matches = pattern.matches(text).map(|range| &text[range]);
            matches.collect::<Vec<_>>()
        };
        for encoding in [Encoding::ShiftJis, Encoding::EucJp] {
            assert_eq!(found(r"\d£", encoding), ["1￡"]);
            assert_eq!(found(r"\d[£-§]", encoding), ["2§"]);
        }
        assert!(found(r"\d£", Encoding::Utf8).is_empty());
        let error = Pattern::for_encoding(&regex("(£"), Encoding::ShiftJis);
        assert!(matches!(error, Err(Error::InvalidPattern(_))));
    }

    #[test]
    fn finds_the_words_of_japanese_text() {
        let words = |text| SearchQuery {
            matches_whole_words: true,
            ..query(text)
        };
        assert_eq!(
            found(&words("検査"), "文章の検査を検査結果で検査"),
            ["検査", "検査"]
        );
        assert_eq!(found(&words("データ"), "データとデータベース"), ["データ"]);
    }

    #[test]
    fn a_regular_expression_can_use_lines() {
        let regex = |text| SearchQuery {
            is_regex: true,
            ..query(text)
        };
        assert_eq!(found(&regex("^b.*$"), "ab\r\nbc\nb"), ["bc", "b"]);
        assert_eq!(found(&regex("x*"), "axxb"), ["xx"]);
        let error = Pattern::new(&regex("(a")).unwrap_err().to_string();
        assert_eq!(
            error,
            "The regular expression is not valid: unclosed group. \
             Correct it, or search for the text"
        );
    }

    /// Replaces all matches, and returns the new text and the number of matches.
    fn replaced(query: &SearchQuery, text: &str, template: &str) -> (String, usize) {
        let pattern = Pattern::new(query).unwrap();
        let matches: Vec<_> = pattern.matches(text).collect();
        let edit = pattern.replace(text, &matches, template, Selection::default());
        let mut document = Document::new(Contents::new(text, Format::default()));
        document.apply(&edit);
        (document.text().to_owned(), edit.replacements.len())
    }

    #[test]
    fn a_replacement_is_not_searched_again() {
        let word = |text, new| replaced(&query("job"), text, new);
        assert_eq!(word("Job job", "a job"), ("a job a job".to_owned(), 2));
        assert_eq!(word("jojobb", ""), ("job".to_owned(), 1));
        assert_eq!(word("検査jobの", "作業"), ("検査作業の".to_owned(), 1));
        assert_eq!(word("task", "x"), ("task".to_owned(), 0));
        // Only a regular expression has groups.
        assert_eq!(word("a job", "$0 $$ ${x}"), ("a $0 $$ ${x}".to_owned(), 1));
    }

    #[test]
    fn a_replacement_contains_the_groups_of_the_expression() {
        let regex = |expression: &str, text, template| {
            let query = SearchQuery {
                is_regex: true,
                ..query(expression)
            };
            replaced(&query, text, template).0
        };
        let date = r"(?<year>\d+)-(\d+)";
        assert_eq!(regex(date, "2026-12, 2027-01", "$2/$1"), "12/2026, 01/2027");
        assert_eq!(regex(date, "2026-12", "${year}年$2月$$1$"), "2026年12月$1$");
        // Text after the number does not belong to the reference.
        assert_eq!(regex(date, "2026-12", "$1px ${2}0"), "2026px 120");
        // The user sees a wrong reference in the text.
        assert_eq!(regex(date, "2026-12", "$3 ${no} ${1"), "$3 ${no} ${1");
        // The second group took no part in the match.
        assert_eq!(regex("(a)|(b)", "a", "[$1$2]"), "[a]");
        // The text around the match decides about the match.
        assert_eq!(
            regex(r"^(\w)|\b(\w)$", "ab c\nd", "<$1$2>"),
            "<a>b <c>\n<d>"
        );
        // A match can contain a line break.
        assert_eq!(regex(r"(a)\n(b)", "a\nb\nc", "$2\n$1"), "b\na\nc");
    }

    #[test]
    fn a_replacement_keeps_the_other_bytes_and_the_line_breaks() {
        for text in [
            "a job\r\n\r\n- job  \r\n",
            "a job\r\njob\njob\r",
            "\u{FEFF}job\n\tjob",
        ] {
            let contents = Contents::from_bytes(text.into()).unwrap();
            let mut document = Document::new(contents);
            let pattern = Pattern::new(&query("job")).unwrap();
            let matches: Vec<_> = pattern.matches(document.text()).collect();
            let edit = pattern.replace(document.text(), &matches, "task", document.selection());
            document.apply(&edit);
            let bytes = document.contents().to_bytes().unwrap();
            assert_eq!(bytes, text.replace("job", "task").as_bytes());
            document.undo();
            assert_eq!(document.contents().to_bytes().unwrap(), text.as_bytes());
            assert!(!document.can_undo());
        }
    }

    #[test]
    fn the_selection_follows_its_text() {
        let pattern = Pattern::new(&query("job")).unwrap();
        let text = "job job end";
        let matches: Vec<_> = pattern.matches(text).collect();
        let edit = pattern.replace(text, &matches, "task", Selection::over(8..11));
        assert_eq!(edit.selection, Selection::over(10..13));
        let edit = pattern.replace(text, &matches[..1], "task", Selection::caret(3));
        assert_eq!(edit.selection, Selection::caret(4));
    }

    #[test]
    fn stops_at_the_limit() {
        let files = (0..50)
            .map(|number| (format!("{number:02}.md"), "word word\nword"))
            .collect::<Vec<_>>();
        let files = files
            .iter()
            .map(|(name, text)| (name.as_str(), *text))
            .collect::<Vec<_>>();
        let index = Folder::new(&files).open().index();
        let control = Control::default();
        let search = |limit| index.search(&query("WORD"), limit, &control).unwrap();
        let count = |results: &SearchResults| {
            let excerpts = results.files.iter().flat_map(|file| &file.excerpts);
            excerpts.map(|excerpt| excerpt.matches.len()).sum::<usize>()
        };
        let all = search(150);
        assert!(all.is_complete);
        assert_eq!((all.files.len(), count(&all)), (50, 150));
        assert_eq!(all.files[0].excerpts.len(), 2);
        for limit in [0, 1, 7, 149] {
            let results = search(limit);
            assert!(!results.is_complete);
            assert_eq!(count(&results), limit);
            let same = results.files.iter().zip(&all.files);
            assert!(same.into_iter().all(|(some, all)| some.path == all.path));
        }
        control.cancel();
        assert!(matches!(
            index.search(&query("word"), 1, &control),
            Err(Error::Canceled)
        ));
    }
}
