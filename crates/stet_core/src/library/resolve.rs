//! The files that the links refer to.

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use super::{
    Index,
    index::{File, key},
};
use crate::{
    markdown::LinkKind,
    url::{self, decode},
};

/// The extension that a wiki link omits.
pub(super) const WIKI_EXTENSION: &str = "md";

/// The start of the name of a paragraph in Obsidian, such as `[[page#^name]]`.
const PARAGRAPH_SIGN: char = '^';

/// The anchor of the start of every web page.
const TOP_ANCHOR: &str = "top";

/// The place that a link refers to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// A URL with a scheme. The index does not check it.
    External(String),
    /// A file, which can be outside the index.
    File {
        /// The path.
        path: PathBuf,
        /// The part of the page. Pass it to [`Page::position_of`](super::Page::position_of).
        anchor: Option<String>,
    },
    /// A folder.
    Folder(PathBuf),
    /// No file has the name.
    Missing,
}

/// A destination, and whether the link has the same case as the file.
#[derive(Debug)]
pub(super) struct Located {
    pub destination: Destination,
    pub is_same_case: bool,
}

impl Index {
    /// Returns the place that a link in the file `from` refers to.
    ///
    /// The case of a path can differ, because macOS then also finds the file. The
    /// function reads the disk for a path that the index does not contain, such as an
    /// ignored file.
    pub fn resolve(&self, from: &Path, kind: LinkKind, target: &str) -> Destination {
        self.locate(from, kind, target).destination
    }

    pub(super) fn locate(&self, from: &Path, kind: LinkKind, target: &str) -> Located {
        let found = |destination, is_same_case| Located {
            destination,
            is_same_case,
        };
        if kind == LinkKind::Wiki {
            return found(self.locate_wiki(from, target), true);
        }
        if kind == LinkKind::Automatic || url::is_external(target) {
            return found(Destination::External(target.to_owned()), true);
        }
        let parts = url::parts(target);
        // The query can change the page, so its anchors are not known.
        let fragment = parts.fragment.filter(|_| parts.query.is_none());
        let anchor = fragment
            .map(decode)
            .filter(|anchor| !anchor.is_empty() && anchor != TOP_ANCHOR);
        if parts.path.is_empty() {
            let path = from.to_owned();
            return found(Destination::File { path, anchor }, true);
        }
        let target = decode(parts.path);
        self.bases(from, &target)
            .into_iter()
            .find_map(|base| self.locate_path(&joined(base, &target)))
            .map_or(found(Destination::Missing, true), |mut located| {
                if let Destination::File { anchor: part, .. } = &mut located.destination {
                    *part = anchor;
                }
                located
            })
    }

    /// Returns the folders where the target of a link can start.
    pub(super) fn bases<'a>(&'a self, from: &'a Path, target: &str) -> Vec<&'a Path> {
        if target.starts_with('/') {
            let repository = self.repository.as_deref();
            [Some(self.root()), repository]
                .into_iter()
                .flatten()
                .collect()
        } else {
            from.parent().into_iter().collect()
        }
    }

    fn locate_path(&self, path: &Path) -> Option<Located> {
        let file = |path: &Path| Destination::File {
            path: path.to_owned(),
            anchor: None,
        };
        if let Some((found, is_same_case)) = self.file_with_case(path) {
            return Some(Located {
                destination: file(&found.path),
                is_same_case,
            });
        }
        if let Some(indexes) = self.names.folders.get(&key(path)) {
            let folders = || indexes.iter().map(|index| &self.folders()[*index]);
            let same = folders().find(|folder| super::index::is_same_path(folder, path));
            let folder = same.or_else(|| folders().next())?;
            return Some(Located {
                destination: Destination::Folder(folder.to_path_buf()),
                is_same_case: same.is_some(),
            });
        }
        let metadata = fs::metadata(path).ok()?;
        let destination = if metadata.is_dir() {
            Destination::Folder(path.to_owned())
        } else {
            file(path)
        };
        Some(Located {
            destination,
            is_same_case: true,
        })
    }

    fn locate_wiki(&self, from: &Path, target: &str) -> Destination {
        let (name, headings) = target.split_once('#').unwrap_or((target, ""));
        // `[[page#Heading#Part]]` refers to the last heading.
        let anchor = headings.rsplit('#').next().unwrap_or_default().trim();
        let is_heading = !anchor.is_empty() && !anchor.starts_with(PARAGRAPH_SIGN);
        let anchor = is_heading.then(|| anchor.to_owned());
        let name = name.trim();
        let path = if name.is_empty() {
            Some(from.to_owned())
        } else {
            self.locate_name(from, name)
        };
        path.map_or(Destination::Missing, |path| Destination::File {
            path,
            anchor,
        })
    }

    /// Returns the page or the other file for the name in a wiki link.
    fn locate_name(&self, from: &Path, name: &str) -> Option<PathBuf> {
        let folder = from.parent()?;
        let is_relative = name.starts_with("./") || name.starts_with("../");
        let bases = if is_relative {
            vec![folder]
        } else {
            vec![self.root(), folder]
        };
        let candidates = || {
            bases.iter().flat_map(|base| {
                let path = joined(base, name);
                let page = joined(base, &format!("{name}.{WIKI_EXTENSION}"));
                [page, path]
            })
        };
        let in_index = || {
            name.contains('/')
                .then(|| candidates().find_map(|path| self.file(&path)))
                .flatten()
                .or_else(|| (!is_relative).then(|| self.nearest(folder, name)).flatten())
                .map(|file| file.path.to_path_buf())
        };
        in_index().or_else(|| candidates().find(|path| path.is_file()))
    }

    /// Returns the file whose path ends with a name. A file in the same folder comes
    /// first, and then the file with the shortest path.
    fn nearest(&self, folder: &Path, name: &str) -> Option<&File> {
        let suffix = PathBuf::from(key(Path::new(name.trim_start_matches('/'))));
        let last = suffix.file_name()?.to_str()?;
        let files = self.names.file_names.get(last)?.iter();
        files
            .map(|index| &self.files()[*index])
            .filter(|file| {
                let path = PathBuf::from(key(&file.path));
                path.ends_with(&suffix) || path.with_extension("").ends_with(&suffix)
            })
            .min_by_key(|file| {
                let is_elsewhere = file.path.parent() != Some(folder);
                (is_elsewhere, file.path.components().count())
            })
    }
}

/// Returns the path of a target without `.` and `..`. The base is a folder, also for a
/// target that starts with a slash.
pub(super) fn joined(base: &Path, target: &str) -> PathBuf {
    let mut result = base.to_owned();
    for component in Path::new(target).components() {
        match component {
            Component::ParentDir => {
                result.pop();
            }
            Component::Normal(name) => result.push(name),
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::testing::Folder;

    fn folder() -> Folder {
        Folder::new(&[
            (".git/HEAD", ""),
            (".gitignore", "ignored.md\n"),
            ("README.md", ""),
            ("ignored.md", ""),
            ("docs/a.md", ""),
            ("docs/使い方.md", ""),
            ("docs/my page.md", ""),
            ("docs/v1.2.md", ""),
            ("docs/img/x.png", ""),
            ("docs/sub/a.md", ""),
            ("docs/sub/b.md", ""),
            ("docs/sub/deep/c.md", ""),
        ])
    }

    /// Returns the relative path of the destination, with a slash after a folder.
    fn resolve(index: &Index, from: &str, kind: LinkKind, target: &str) -> String {
        match index.resolve(&index.root().join(from), kind, target) {
            Destination::External(url) => format!("external {url}"),
            Destination::File { path, anchor } => {
                let anchor = anchor.map_or(String::new(), |anchor| format!("#{anchor}"));
                format!("{}{anchor}", index.relative(&path))
            }
            Destination::Folder(path) => format!("{}/", index.relative(&path)),
            Destination::Missing => "missing".into(),
        }
    }

    #[test]
    fn follows_the_paths() {
        let folder = folder();
        let index = folder.open().index();
        for (from, target, expected) in [
            ("docs/a.md", "sub/b.md", "docs/sub/b.md"),
            ("docs/a.md", "./sub/../a.md#part", "docs/a.md#part"),
            ("docs/a.md", "../README.md", "README.md"),
            ("docs/a.md", "/docs/a.md", "docs/a.md"),
            ("docs/a.md", "my%20page.md", "docs/my page.md"),
            (
                "docs/a.md",
                "%E4%BD%BF%E3%81%84%E6%96%B9.md",
                "docs/使い方.md",
            ),
            ("docs/a.md", "#%E8%A6%8B", "docs/a.md#見"),
            ("docs/a.md", "#top", "docs/a.md"),
            ("docs/a.md", "sub/b.md?plain=1#L3", "docs/sub/b.md"),
            ("docs/a.md", "sub/", "docs/sub/"),
            ("docs/a.md", "..", "/"),
            ("docs/a.md", "SUB/B.md", "docs/sub/b.md"),
            // The index does not contain the file.
            ("README.md", "ignored.md", "ignored.md"),
            ("docs/a.md", "b.md", "missing"),
            ("docs/a.md", "sub/b", "missing"),
            ("docs/a.md", "//a.example/b", "external //a.example/b"),
            ("docs/a.md", "tel:1", "external tel:1"),
        ] {
            assert_eq!(
                resolve(&index, from, LinkKind::Inline, target),
                expected,
                "{target}"
            );
        }
    }

    #[test]
    fn follows_the_paths_outside_the_folder() {
        let folder = folder();
        let library = crate::library::Library::open(&folder.path("docs"), &Default::default());
        let index = library.unwrap().index();
        let from = folder.path("docs/a.md");
        for target in ["../README.md", "/README.md"] {
            let destination = index.resolve(&from, LinkKind::Inline, target);
            assert!(
                matches!(destination, Destination::File { path, .. } if path == folder.path("README.md"))
            );
        }
    }

    #[test]
    fn finds_the_pages_of_wiki_links() {
        let folder = folder();
        let index = folder.open().index();
        for (from, target, expected) in [
            ("README.md", "b", "docs/sub/b.md"),
            ("README.md", "B#One#Two", "docs/sub/b.md#Two"),
            ("README.md", "b.md#^id", "docs/sub/b.md"),
            // The nearest page has the name.
            ("README.md", "a", "docs/a.md"),
            ("docs/sub/b.md", "a", "docs/sub/a.md"),
            ("docs/sub/deep/c.md", "a", "docs/a.md"),
            ("README.md", "sub/a", "docs/sub/a.md"),
            ("docs/a.md", "docs/sub/a", "docs/sub/a.md"),
            ("docs/a.md", "../README", "README.md"),
            ("README.md", "v1.2", "docs/v1.2.md"),
            ("README.md", "x.png", "docs/img/x.png"),
            ("README.md", "使い方", "docs/使い方.md"),
            ("README.md", "x", "missing"),
            ("README.md", "ub/a", "missing"),
            ("README.md", "ignored", "ignored.md"),
            ("docs/a.md", "#Part", "docs/a.md#Part"),
        ] {
            assert_eq!(
                resolve(&index, from, LinkKind::Wiki, target),
                expected,
                "{target}"
            );
        }
    }

    #[test]
    fn accepts_both_forms_of_a_japanese_name() {
        // The file has the decomposed name, and the link has the composed name.
        let folder = Folder::new(&[("カ\u{3099}イト\u{3099}.md", ""), ("a.md", "")]);
        let index = folder.open().index();
        let from = folder.path("a.md");
        for (kind, target) in [(LinkKind::Inline, "ガイド.md"), (LinkKind::Wiki, "ガイド")] {
            let located = index.locate(&from, kind, target);
            assert!(located.is_same_case);
            assert!(matches!(located.destination, Destination::File { .. }));
        }
    }
}
