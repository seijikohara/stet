//! The search for a file by a part of its path.

use std::{cmp::Reverse, ops::Range, path::Path, sync::Arc};

use unicode_normalization::UnicodeNormalization as _;
use unicode_segmentation::UnicodeSegmentation as _;

use super::{
    FileKind, Index,
    index::{is_same_path, key},
};
use crate::script::is_word_boundary;

// The points of a match. Only their relations matter.
const MATCH: i32 = 16;
/// The character is directly after the match before.
const CONSECUTIVE: i32 = 20;
/// The character starts a word.
const WORD_START: i32 = 10;
/// The character starts the name of the file.
const NAME_START: i32 = 8;
/// The character is in the name of the file, not in a folder.
const IN_NAME: i32 = 3;
/// The points that each character between two matches removes.
const GAP: i32 = 1;
/// The points of the most recent file. Each file after it has fewer points.
const RECENT: i32 = 24;
const RECENT_STEP: i32 = 3;

/// A file that matches a query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    /// The path.
    pub path: Arc<Path>,
    /// The path below the root.
    pub text: String,
    /// The bytes of [`Self::text`] to emphasize.
    pub matches: Vec<Range<usize>>,
}

/// A character of a path.
struct Symbol {
    /// The composed form in lower case.
    folded: String,
    range: Range<usize>,
    /// The points for a match with the character.
    points: i32,
}

impl Index {
    /// Returns the files of a kind whose path contains the characters of the query in
    /// their order. The best file is the first.
    ///
    /// White space separates parts that can match in any order. `recent` contains the
    /// files that the user opened, with the last one first. An empty query returns
    /// these files before the others.
    pub fn find_files(
        &self,
        query: &str,
        kind: FileKind,
        recent: &[Arc<Path>],
        limit: usize,
    ) -> Vec<FoundFile> {
        let terms = query.split_whitespace().map(folded).collect::<Vec<_>>();
        let files = self.files().iter().filter(|file| file.kind == kind);
        let mut found = files
            .filter_map(|file| {
                let text = self.relative(&file.path);
                let (mut points, matches) = score(&text, &terms)?;
                let rank = recent
                    .iter()
                    .position(|path| is_same_path(path, &file.path));
                if let Some(rank) = rank.and_then(|rank| i32::try_from(rank).ok()) {
                    let bonus = RECENT.saturating_sub(rank.saturating_mul(RECENT_STEP));
                    // Without a query, every recent file is before the others.
                    points += bonus.max(i32::from(terms.is_empty()));
                }
                let path = Arc::clone(&file.path);
                Some((
                    Reverse(points),
                    rank,
                    FoundFile {
                        path,
                        text,
                        matches,
                    },
                ))
            })
            .collect::<Vec<_>>();
        found.sort_by(|(points, rank, file), (other_points, other_rank, other)| {
            let length = |file: &FoundFile| if terms.is_empty() { 0 } else { file.text.len() };
            points
                .cmp(other_points)
                .then_with(|| {
                    rank.unwrap_or(usize::MAX)
                        .cmp(&other_rank.unwrap_or(usize::MAX))
                })
                .then_with(|| length(file).cmp(&length(other)))
        });
        found.truncate(limit);
        found.into_iter().map(|(_, _, file)| file).collect()
    }
}

fn folded(text: &str) -> Vec<String> {
    let text = text.nfc().collect::<String>().to_lowercase();
    text.graphemes(true).map(str::to_owned).collect()
}

/// Returns the points and the matched bytes, or `None` when a term does not match.
fn score(text: &str, terms: &[Vec<String>]) -> Option<(i32, Vec<Range<usize>>)> {
    if terms.is_empty() {
        return Some((0, Vec::new()));
    }
    // This check is much faster than the table, and most files fail it.
    let text_key = key(Path::new(text));
    if !terms.iter().all(|term| contains_in_order(&text_key, term)) {
        return None;
    }
    let symbols = symbols(text);
    let mut points = 0;
    let mut indexes = Vec::new();
    for term in terms {
        let (term_points, term_indexes) = best_match(&symbols, term)?;
        points += term_points;
        indexes.extend(term_indexes);
    }
    indexes.sort_unstable();
    indexes.dedup();
    let mut matches = Vec::<Range<usize>>::new();
    for index in indexes {
        let range = &symbols[index].range;
        match matches.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => matches.push(range.clone()),
        }
    }
    Some((points, matches))
}

/// Returns whether the text contains the characters of a term in their order.
fn contains_in_order(text: &str, term: &[String]) -> bool {
    let mut rest = text;
    term.iter().all(|character| {
        let after = rest.split_once(character.as_str());
        rest = after.map_or("", |(_, after)| after);
        after.is_some()
    })
}

fn symbols(text: &str) -> Vec<Symbol> {
    let name_start = text.rfind('/').map_or(0, |slash| slash + 1);
    let mut before = None;
    text.grapheme_indices(true)
        .map(|(start, grapheme)| {
            let character = grapheme.nfc().next();
            let is_hump =
                before.is_some_and(char::is_lowercase) && character.is_some_and(char::is_uppercase);
            let is_word = character.is_some_and(char::is_alphanumeric);
            let mut points = MATCH;
            if is_word && (is_hump || is_word_boundary(before, character) || before == Some('_')) {
                points += WORD_START;
            }
            if start >= name_start {
                points += IN_NAME;
            }
            if start == name_start {
                points += NAME_START;
            }
            before = character;
            Symbol {
                folded: grapheme.nfc().collect::<String>().to_lowercase(),
                range: start..start + grapheme.len(),
                points,
            }
        })
        .collect()
}

/// Returns the match of a term with the most points, and the indexes of its symbols.
fn best_match(symbols: &[Symbol], term: &[String]) -> Option<(i32, Vec<usize>)> {
    // For each character of the term and each symbol, the table has the points of the
    // best match that ends there, and the symbol of the character before.
    let mut table = Vec::<Vec<Option<(i32, usize)>>>::with_capacity(term.len());
    for character in term {
        let row = {
            let before = table.last();
            // The best match before the symbol, apart from the symbol directly before.
            let mut distant = None::<(i32, usize)>;
            let mut row = Vec::with_capacity(symbols.len());
            for (index, symbol) in symbols.iter().enumerate() {
                let adjacent = before
                    .zip(index.checked_sub(1))
                    .and_then(|(before, last)| Some((before[last]?.0, last)));
                let is_match = symbol.folded == *character;
                let start = match before {
                    None => Some((0, index)),
                    Some(_) => adjacent
                        .map(|(points, last)| (points + CONSECUTIVE, last))
                        .max(distant),
                };
                row.push(
                    start
                        .filter(|_| is_match)
                        .map(|(points, last)| (points + symbol.points, last)),
                );
                distant = distant
                    .max(adjacent)
                    .map(|(points, last)| (points - GAP, last));
            }
            row
        };
        table.push(row);
    }
    let ends = table.last()?.iter().enumerate();
    let (mut index, points) = ends
        .filter_map(|(index, cell)| Some((index, (*cell)?.0)))
        .max_by_key(|(index, points)| (*points, Reverse(*index)))?;
    let mut indexes = Vec::with_capacity(term.len());
    for row in table.iter().rev() {
        indexes.push(index);
        index = row[index]?.1;
    }
    Some((points, indexes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::Folder;

    /// Returns the paths of the files with `[` and `]` around the matches.
    fn find(files: &[&str], query: &str, recent: &[&str]) -> Vec<String> {
        let folder = Folder::new(&files.iter().map(|path| (*path, "")).collect::<Vec<_>>());
        let index = folder.open().index();
        let recent = recent
            .iter()
            .map(|path| Arc::from(folder.path(path)))
            .collect::<Vec<_>>();
        let found = index.find_files(query, FileKind::Markdown, &recent, 10);
        found
            .into_iter()
            .map(|file| {
                let mut text = file.text;
                for range in file.matches.iter().rev() {
                    text.insert(range.end, ']');
                    text.insert(range.start, '[');
                }
                text
            })
            .collect()
    }

    #[test]
    fn prefers_consecutive_characters_and_the_start_of_words() {
        assert_eq!(
            find(
                &["s-e-t-x.md", "a/settings.md", "reset.md", "other.md"],
                "set",
                &[]
            ),
            ["a/[set]tings.md", "re[set].md", "[s]-[e]-[t]-x.md"]
        );
        assert_eq!(
            find(
                &["quagga.md", "docs/quick-guide.md", "QuickGuide.md"],
                "qg",
                &[]
            ),
            [
                "[Q]uick[G]uide.md",
                "docs/[q]uick-[g]uide.md",
                "[q]ua[g]ga.md"
            ]
        );
    }

    #[test]
    fn prefers_the_name_to_the_folder() {
        assert_eq!(
            find(&["guide/other.md", "other/guide.md"], "guide", &[]),
            ["other/[guide].md", "[guide]/other.md"]
        );
        assert_eq!(
            find(&["guide/install.md", "install.md"], "inst gui", &[]).len(),
            1
        );
        assert_eq!(
            find(&["guide/install.md"], "g/i", &[]),
            ["[g]uide[/i]nstall.md"]
        );
    }

    #[test]
    fn prefers_recent_files() {
        let files = ["a1.md", "a2.md", "a3.md", "b.md"];
        assert_eq!(
            find(&files, "a", &["a3.md", "a2.md"]),
            ["[a]3.md", "[a]2.md", "[a]1.md"]
        );
        assert_eq!(
            find(&files, "", &["b.md", "a2.md"]),
            ["b.md", "a2.md", "a1.md", "a3.md"]
        );
        // A recent file is not better than a much better match.
        let files = ["setup.md", "s-e-t-u-p.md"];
        assert_eq!(find(&files, "setup", &["s-e-t-u-p.md"])[0], "[setup].md");
    }

    #[test]
    fn finds_japanese_names_in_both_forms() {
        let decomposed = "設定カ\u{3099}イト\u{3099}.md";
        assert_eq!(
            find(&[decomposed, "設定.md"], "ガイド", &[]),
            ["設定[カ\u{3099}イト\u{3099}].md"]
        );
        // The query without the voiced sound mark is another word.
        assert_eq!(find(&[decomposed], "カイト", &[]), [""; 0]);
        assert_eq!(
            find(&["利用の手引き.md"], "利手", &[]),
            ["[利]用の[手]引き.md"]
        );
    }
}
