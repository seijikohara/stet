//! The links without a destination.

use std::{path::Path, sync::Arc};

use super::{
    Destination, Index, Page, PageLink,
    index::{FileKind, key},
    page::file_stem,
    resolve::Located,
};
use crate::{
    Control, Error,
    markdown::LinkKind,
    parallel,
    url::{self, decode, encode},
};

/// The number of suggestions for a link.
const SUGGESTIONS: usize = 3;

/// The share of the characters that a suggestion has in common with the target.
const LEAST_SIMILARITY: f64 = 0.6;

/// A link that does not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenLink {
    /// The page with the link.
    pub path: Arc<Path>,
    /// The link.
    pub link: PageLink,
    /// The reason.
    pub reason: BrokenReason,
    /// New texts for the bytes [`PageLink::destination`]. The best one is the first.
    pub suggestions: Vec<String>,
}

/// The reason why a link does not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BrokenReason {
    /// The link has no target, such as `[text]()`.
    NoTarget,
    /// No file or folder has the name.
    NoFile,
    /// The page has no heading with the anchor.
    NoHeading,
    /// The case of the letters differs from the name of the file. The link works on a
    /// Mac, but not on GitHub.
    OtherCase,
}

impl Index {
    /// Returns the broken links of all pages, in the order of the files.
    ///
    /// The function does not check URLs. It also ignores the missing targets that
    /// start with a slash, because their root depends on the web server.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Canceled`] after a cancellation.
    pub fn broken_links(&self, control: &Control) -> Result<Vec<BrokenLink>, Error> {
        let links = parallel::map(&self.pages(), control, |(path, page)| {
            self.broken_links_in(path, page)
        })?;
        Ok(links.concat())
    }

    /// Returns the broken links of one page. The page can have text that is not on the
    /// disk yet.
    pub fn broken_links_in(&self, path: &Path, page: &Page) -> Vec<BrokenLink> {
        let shared = Arc::from(path);
        let links = page.links.iter();
        links
            .filter_map(|link| {
                let (reason, suggestions) = self.problem(path, page, link)?;
                Some(BrokenLink {
                    path: Arc::clone(&shared),
                    link: link.clone(),
                    reason,
                    suggestions,
                })
            })
            .collect()
    }

    fn problem(
        &self,
        from: &Path,
        page: &Page,
        link: &PageLink,
    ) -> Option<(BrokenReason, Vec<String>)> {
        if link.target.trim().is_empty() {
            return Some((BrokenReason::NoTarget, Vec::new()));
        }
        let Located {
            destination,
            is_same_case,
        } = self.locate(from, link.kind, &link.target);
        match destination {
            Destination::Missing => {
                let is_rooted = link.kind != LinkKind::Wiki && link.target.starts_with('/');
                (!is_rooted).then(|| (BrokenReason::NoFile, self.similar_files(from, page, link)))
            }
            Destination::File { path, .. } | Destination::Folder(path) if !is_same_case => {
                let target = self.redirected(from, &page.text, link, Some(&path), &path);
                Some((BrokenReason::OtherCase, vec![target]))
            }
            Destination::File {
                path,
                anchor: Some(anchor),
            } => {
                let target = if path == from {
                    page
                } else {
                    self.file(&path)?.page.as_deref()?
                };
                let is_found = if link.kind == LinkKind::Wiki {
                    target.position_of(&anchor).is_some()
                } else {
                    target.has_anchor(&anchor)
                };
                (!is_found).then(|| {
                    let suggestions = similar_headings(page, link, target, &anchor);
                    (BrokenReason::NoHeading, suggestions)
                })
            }
            _ => None,
        }
    }

    /// Returns targets with a similar name.
    fn similar_files(&self, from: &Path, page: &Page, link: &PageLink) -> Vec<String> {
        let target = if link.kind == LinkKind::Wiki {
            link.target.split('#').next().unwrap_or_default().to_owned()
        } else {
            decode(url::parts(&link.target).path)
        };
        let target = Path::new(&target);
        let kind = match FileKind::of(target) {
            _ if link.is_image => FileKind::Image,
            // Many targets omit the extension of a page.
            FileKind::Other if self.files_have_extension(target) => FileKind::Other,
            FileKind::Other => FileKind::Markdown,
            kind => kind,
        };
        let name = key(Path::new(&file_stem(target)));
        let folder = from.parent();
        let files = self.files_with_stems();
        let files = files
            .filter(|(file, _)| file.kind == kind && *file.path != *from)
            .map(|(file, stem)| (stem, &file.path));
        most_similar(&name, files, |path| {
            // The files near the page are more probable.
            let is_elsewhere = path.parent() != folder;
            (is_elsewhere, path.components().count())
        })
        .into_iter()
        .map(|path| self.redirected(from, &page.text, link, None, path))
        .collect()
    }

    /// Returns whether the target has the extension of a file that is not a page.
    fn files_have_extension(&self, target: &Path) -> bool {
        let Some(extension) = target.extension() else {
            return false;
        };
        let mut files = self.files().iter();
        files.any(|file| file.kind == FileKind::Other && file.path.extension() == Some(extension))
    }
}

/// Returns targets with a similar heading of the page `target`.
fn similar_headings(page: &Page, link: &PageLink, target: &Page, anchor: &str) -> Vec<String> {
    let source = &page.text[link.destination.clone()];
    let (path, fragment) = source.split_once('#').unwrap_or((source, ""));
    let is_wiki = link.kind == LinkKind::Wiki;
    let headings = target
        .headings
        .iter()
        .filter(|heading| !heading.anchor.is_empty());
    let headings = headings.map(|heading| (heading.anchor.as_str(), heading));
    most_similar(&anchor.to_lowercase().replace(' ', "-"), headings, |_| ())
        .into_iter()
        .map(|heading| {
            let part = if is_wiki {
                heading.text.clone()
            } else {
                // The new anchor has escapes when the old one has them.
                encode(&heading.anchor, |character| {
                    fragment.contains('%') && !character.is_ascii()
                })
            };
            format!("{path}#{part}")
        })
        .collect()
}

/// Returns the items with the most similar names. `order` decides between equal names.
fn most_similar<'a, T, K: Ord>(
    name: &str,
    items: impl Iterator<Item = (&'a str, T)>,
    order: impl Fn(&T) -> K,
) -> Vec<T> {
    let length = name.chars().count();
    let mut items = items
        .filter_map(|(other, item)| {
            let other_length = other.chars().count();
            // The comparison is slow, and names with other lengths are never similar.
            let shorter = length.min(other_length) as f64;
            if shorter < length.max(other_length) as f64 * LEAST_SIMILARITY {
                return None;
            }
            let similarity = strsim::normalized_levenshtein(name, other);
            (similarity >= LEAST_SIMILARITY).then_some((similarity, item))
        })
        .collect::<Vec<_>>();
    items.sort_by(|(first, first_item), (second, second_item)| {
        second
            .total_cmp(first)
            .then_with(|| order(first_item).cmp(&order(second_item)))
    });
    items.truncate(SUGGESTIONS);
    items.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::testing::Folder, markdown::Markdown};

    /// Returns the target, the reason, and the suggestions of the links in `docs/a.md`.
    fn broken(text: &str) -> Vec<(String, BrokenReason, Vec<String>)> {
        let folder = Folder::new(&[
            ("README.md", "# Read me\n"),
            ("docs/a.md", text),
            (
                "docs/Install Guide.md",
                "## Quick start\n\n## 使い方\n\n<a name=\"old\"></a>\n",
            ),
            ("docs/sub/settings.md", ""),
            ("docs/img/screen.png", ""),
            ("docs/screen.md", ""),
            ("docs/data.csv", ""),
        ]);
        let index = folder.open().index();
        let links = index.broken_links(&Control::default()).unwrap();
        links
            .into_iter()
            .map(|broken| (broken.link.target, broken.reason, broken.suggestions))
            .collect()
    }

    fn assert_broken(text: &str, reason: BrokenReason, suggestions: &[&str]) {
        let found = broken(text);
        assert_eq!(found.len(), 1, "{text}");
        assert_eq!(
            (found[0].1, &found[0].2[..]),
            (reason, &suggestions.map_owned()[..]),
            "{text}"
        );
    }

    trait MapOwned {
        fn map_owned(&self) -> Vec<String>;
    }

    impl MapOwned for [&str] {
        fn map_owned(&self) -> Vec<String> {
            self.iter().map(|text| (*text).to_owned()).collect()
        }
    }

    #[test]
    fn accepts_the_links_that_work() {
        let text = "\
# One\n\n## Two\n\n## Two\n\n[a](#one) [b](#two-1) [c](Install%20Guide.md#quick-start)\n\
[d](Install%20Guide.md#使い方) [e](Install%20Guide.md#old) [f](sub) [g](../README.md)\n\
[[Install Guide#Quick start]] [[settings]] [[#Two]] ![h](img/screen.png)\n\
[i](https://gone.example/) [j](mailto:a@b.example) [k](/route) [l](data.csv#x)\n\
`[m](gone.md)` [n][o]\n\n[o]: ./sub/settings.md\n";
        assert_eq!(broken(text), []);
    }

    #[test]
    fn suggests_a_file_with_a_similar_name() {
        use BrokenReason::NoFile;
        assert_broken("[a](setings.md#x)", NoFile, &["sub/settings.md#x"]);
        assert_broken("[a](./setting)", NoFile, &["./sub/settings.md"]);
        assert_broken(
            "[a](<install-guide.md>)",
            NoFile,
            &["<Install Guide.md>".trim_matches(['<', '>'])],
        );
        assert_broken("[a](install-guide.md)", NoFile, &["Install%20Guide.md"]);
        assert_broken("![a](screen.png)", NoFile, &["img/screen.png"]);
        assert_broken("[a][b]\n\n[b]: setings.md", NoFile, &["sub/settings.md"]);
        assert_broken("[[setings#x|text]]", NoFile, &["settings#x"]);
        assert_broken("[a](date.csv)", NoFile, &["data.csv"]);
        assert_broken("[a](unrelated.md)", NoFile, &[]);
    }

    #[test]
    fn suggests_a_similar_heading() {
        use BrokenReason::NoHeading;
        let guide = "Install%20Guide.md";
        assert_broken(
            &format!("[a]({guide}#quick-strat)"),
            NoHeading,
            &[&format!("{guide}#quick-start")],
        );
        assert_broken(
            &format!("[a]({guide}#Quick-Start)"),
            NoHeading,
            &[&format!("{guide}#quick-start")],
        );
        assert_broken(
            &format!("[a]({guide}#%E4%BD%BF%E3%81%84)"),
            NoHeading,
            &[&format!("{guide}#%E4%BD%BF%E3%81%84%E6%96%B9")],
        );
        assert_broken(
            "[[Install Guide#Quik start]]",
            NoHeading,
            &["Install Guide#Quick start"],
        );
        assert_broken("# One\n\n[a](#on)", NoHeading, &["#one"]);
    }

    #[test]
    fn reports_the_other_case_and_the_empty_target() {
        assert_broken(
            "[a](Sub/Settings.md#x)",
            BrokenReason::OtherCase,
            &["sub/settings.md#x"],
        );
        assert_broken("[a]()", BrokenReason::NoTarget, &[]);
    }

    #[test]
    fn checks_text_that_is_not_on_the_disk() {
        let folder = Folder::new(&[("a.md", "# Old\n"), ("b.md", "")]);
        let index = folder.open().index();
        let path = folder.path("a.md");
        let text = "# New\n\n[a](#new) [b](#old) [c](a.md#new)";
        let page = Page::new(&path, text, &Markdown::parse(text));
        let broken = index.broken_links_in(&path, &page);
        assert_eq!(broken.len(), 1);
        assert_eq!(broken[0].link.target, "#old");
    }
}
