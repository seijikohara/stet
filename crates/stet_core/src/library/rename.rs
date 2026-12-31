//! The links to change after a file has another name.

use std::{
    fmt, fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{Destination, FileChange, FileKind, Index, Page, index::is_same_path};
use crate::{
    Control, Error,
    document::{Contents, Encoding, KnownEncoding, Replacement},
    markdown::Markdown,
    parallel,
};

/// A new name for a file or a folder, and the links that must change with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    /// The path of the file or the folder.
    pub from: PathBuf,
    /// The new path.
    pub to: PathBuf,
    /// The changes, in the order of the files. The caller can remove a file.
    pub edits: Vec<FileEdit>,
    /// The pages with a link to change whose bytes do not decide their encoding. The
    /// rename does not change them, because a new target in the wrong encoding damages
    /// them.
    pub uncertain: Vec<Arc<Path>>,
}

/// The changes of the links in one page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEdit {
    /// The path before the move.
    pub path: Arc<Path>,
    /// The new targets, in the order of the text.
    pub replacements: Vec<Replacement>,
    /// The page that the ranges refer to.
    page: Arc<Page>,
    /// The encoding of the page.
    encoding: Encoding,
    known: Option<KnownEncoding>,
}

/// A finished rename. [`Renamed::undo`] takes it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renamed {
    /// The path before the move.
    pub from: PathBuf,
    /// The path after the move.
    pub to: PathBuf,
    /// The changes of the links. The paths are the ones after the move.
    pub changes: Vec<FileChange>,
    /// The files of [`Rename::uncertain`] with their paths after the move. An undo restores
    /// the target of their links, so its result has no files.
    pub uncertain: Vec<Arc<Path>>,
}

/// Explains why [`Rename::apply`] or [`Renamed::undo`] stopped.
#[derive(Debug, thiserror::Error)]
pub struct RenameFailure {
    /// The files after the failure, or `None` when nothing changed.
    pub partial: Option<Box<PartialRename>>,
    /// The reason.
    #[source]
    pub error: Error,
}

/// The state of the files after an operation that stopped before its last file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialRename {
    /// The part of the operation that is complete.
    pub renamed: Renamed,
    /// The changes that the user can still take back with [`Renamed::undo`]. After a failed
    /// undo, they are the changes that it did not reach.
    pub remaining: Renamed,
}

impl fmt::Display for RenameFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.error)?;
        if let Some(PartialRename { renamed, .. }) = self.partial.as_deref() {
            let count = renamed.changes.len();
            let noun = if count == 1 { "file" } else { "files" };
            let name = renamed.to.file_name().unwrap_or_default();
            write!(
                formatter,
                ". The name is {}, and Stet changed the links in {count} {noun}",
                name.display()
            )?;
        }
        Ok(())
    }
}

impl Index {
    /// Returns the links to change when a file or a folder moves from one path to
    /// another. The function does not change the disk.
    ///
    /// The result contains the links to the moved files, and the relative links in the
    /// moved pages. It includes `<a href>` and `<img src>`. A link that refers to the same
    /// file after the move stays the same.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Canceled`] after a cancellation.
    pub fn rename(&self, from: &Path, to: &Path, control: &Control) -> Result<Rename, Error> {
        let after = self.moved(from, to);
        let edits = parallel::map(&self.files_with_pages(), control, |(file, page)| FileEdit {
            path: Arc::clone(&file.path),
            replacements: self.new_targets(&file.path, page, (from, to), &after),
            page: Arc::clone(page),
            encoding: file.encoding,
            known: file.known.clone(),
        })?;
        let uncertain = parallel::map(self.problems(), control, |problem| {
            let path = &problem.path;
            let has_change = |encoding: &Encoding| {
                Contents::read_as(path, Some(*encoding)).is_ok_and(|contents| {
                    let text = contents.text();
                    let page = Page::new(path, text, &Markdown::parse(text));
                    !self.new_targets(path, &page, (from, to), &after).is_empty()
                })
            };
            let is_found = problem.encodings.iter().any(has_change);
            is_found.then(|| Arc::clone(path))
        })?;
        Ok(Rename {
            from: from.to_owned(),
            to: to.to_owned(),
            edits: edits
                .into_iter()
                .filter(|edit| !edit.replacements.is_empty())
                .collect(),
            uncertain: uncertain.into_iter().flatten().collect(),
        })
    }

    /// Returns the new targets of the links in a page. `after` is the index after the move.
    fn new_targets(
        &self,
        path: &Path,
        page: &Page,
        (from, to): (&Path, &Path),
        after: &Self,
    ) -> Vec<Replacement> {
        let new_path = moved(path, from, to);
        let mut replacements = page
            .links
            .iter()
            .chain(&page.html_links)
            .filter_map(|link| {
                let before = self.locate(path, link.kind, &link.target);
                let old = local_path(before.destination)?;
                let new = moved(&old, from, to);
                let found = after.locate(&new_path, link.kind, &link.target);
                let has_case = found.is_same_case || !before.is_same_case;
                let found = local_path(found.destination);
                if has_case && found.is_some_and(|found| is_same_path(&found, &new)) {
                    return None;
                }
                let target = after.redirected(&new_path, &page.text, link, Some(&old), &new);
                let range = link.destination.clone();
                // A link to an ignored file next to a moved page stays the same.
                (page.text[range.clone()] != target).then(|| Replacement::new(range, target))
            })
            .collect::<Vec<_>>();
        replacements.sort_by_key(|replacement| replacement.range.start);
        replacements
    }

    /// Returns the index after a move.
    fn moved(&self, from: &Path, to: &Path) -> Self {
        let new_path = |path: &Path| Arc::from(moved(path, from, to));
        let files = self.files().iter().map(|file| {
            let mut file = file.clone();
            file.path = new_path(&file.path);
            file.kind = FileKind::of(&file.path);
            file
        });
        let folders = self.folders().iter().map(|folder| new_path(folder));
        self.with_files(files.collect(), folders.collect(), Vec::new())
    }
}

/// Returns the path after a move of `from`, which can be the path or a folder above it.
pub fn moved(path: &Path, from: &Path, to: &Path) -> PathBuf {
    match path.strip_prefix(from) {
        Ok(rest) if rest.as_os_str().is_empty() => to.to_owned(),
        Ok(rest) => to.join(rest),
        Err(_) => path.to_owned(),
    }
}

fn local_path(destination: Destination) -> Option<PathBuf> {
    match destination {
        Destination::File { path, .. } | Destination::Folder(path) => Some(path),
        Destination::External(_) | Destination::Missing => None,
    }
}

impl Rename {
    /// Moves the file or the folder, and changes the links on the disk.
    ///
    /// The function first checks that it can read and write all files, so most failures
    /// change nothing.
    ///
    /// # Errors
    ///
    /// The error in [`RenameFailure`] is one of these:
    ///
    /// - [`Error::AlreadyExists`] when another file has the new name.
    /// - [`Error::ChangedOnDisk`] when a page changed after the index read it. Update
    ///   the library, and call [`Index::rename`] again.
    /// - [`Error::Read`], [`Error::Move`], [`Error::Write`], or [`Error::Leftover`] when
    ///   the operating system refuses the step.
    pub fn apply(&self) -> Result<Renamed, RenameFailure> {
        let changes = self.edits.iter().map(|edit| {
            let text = &edit.page.text;
            let known = edit.known.as_ref();
            // The caller updates the library directly before a rename, so the index has the
            // latest encodings.
            let latest = None;
            FileChange::of_file(
                &edit.path,
                text,
                edit.encoding,
                known,
                latest,
                &edit.replacements,
            )
        });
        let changes = changes.collect::<Result<Vec<_>, _>>();
        changes
            .map_err(Stopped::from)
            .and_then(|changes| move_files(&self.from, &self.to, changes))
            .map(|renamed| {
                let paths = self.uncertain.iter();
                Renamed {
                    uncertain: paths
                        .map(|path| moved(path, &self.from, &self.to).into())
                        .collect(),
                    ..renamed
                }
            })
            .map_err(|stopped| {
                stopped.explain(|renamed, _| PartialRename {
                    remaining: renamed.clone(),
                    renamed,
                })
            })
    }
}

impl Renamed {
    /// Moves the file or the folder back, and restores the old links.
    ///
    /// The function first checks that no file with new links changed after the rename, and
    /// that it can write the files. The other files keep their text.
    ///
    /// # Errors
    ///
    /// The errors are the same as for [`Rename::apply`]. [`PartialRename::remaining`] can
    /// complete the undo after the correction of the problem.
    pub fn undo(&self) -> Result<Self, RenameFailure> {
        let changes = self.changes.iter().map(FileChange::reversed).collect();
        move_files(&self.to, &self.from, changes).map_err(|stopped| {
            stopped.explain(|renamed, rest| PartialRename {
                renamed,
                remaining: Self {
                    // The old name is back already.
                    from: self.from.clone(),
                    to: self.from.clone(),
                    changes: rest.iter().map(FileChange::reversed).collect(),
                    uncertain: Vec::new(),
                },
            })
        })
    }
}

/// The end of [`move_files`] after an error.
struct Stopped {
    /// The complete part, and the changes after it, or `None` when nothing changed. The
    /// paths are the ones after the move.
    parts: Option<Box<(Renamed, Vec<FileChange>)>>,
    error: Error,
}

impl From<Error> for Stopped {
    fn from(error: Error) -> Self {
        Self { parts: None, error }
    }
}

impl Stopped {
    fn explain(
        self,
        partial: impl FnOnce(Renamed, Vec<FileChange>) -> PartialRename,
    ) -> RenameFailure {
        RenameFailure {
            partial: self.parts.map(|parts| Box::new(partial(parts.0, parts.1))),
            error: self.error,
        }
    }
}

/// Checks the files, moves one file or folder, and then changes the files. The paths of
/// `changes` are the ones before the move.
fn move_files(from: &Path, to: &Path, changes: Vec<FileChange>) -> Result<Renamed, Stopped> {
    changes.iter().try_for_each(FileChange::check)?;
    move_file(from, to)?;
    let mut renamed = Renamed {
        from: from.to_owned(),
        to: to.to_owned(),
        changes: Vec::new(),
        uncertain: Vec::new(),
    };
    let mut changes = changes.into_iter().map(|mut change| {
        change.path = moved(&change.path, from, to);
        change
    });
    while let Some(change) = changes.next() {
        if let Err(error) = change.apply() {
            let rest = std::iter::once(change).chain(changes).collect();
            return Err(Stopped {
                parts: Some(Box::new((renamed, rest))),
                error,
            });
        }
        renamed.changes.push(change);
    }
    Ok(renamed)
}

fn move_file(from: &Path, to: &Path) -> Result<(), Error> {
    if from == to {
        // An undo continues after its move.
        return Ok(());
    }
    let failed = |source| Error::Move {
        path: from.to_owned(),
        source,
    };
    let old = fs::symlink_metadata(from).map_err(failed)?;
    match fs::symlink_metadata(to) {
        // The new name can differ only in the case of its letters.
        Ok(new) if (new.dev(), new.ino()) != (old.dev(), old.ino()) => {
            return Err(Error::AlreadyExists(to.to_owned()));
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(failed(error)),
        _ => {}
    }
    fs::rename(from, to).map_err(failed)
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::PermissionsExt as _, process::Command};

    use super::*;
    use crate::{document::Format, library::testing::Folder};

    fn rename(folder: &Folder, from: &str, to: &str) -> Rename {
        let index = folder.open().index();
        let rename = index.rename(&folder.path(from), &folder.path(to), &Control::default());
        rename.unwrap()
    }

    /// Moves a file, and checks that every link refers to the same file as before.
    fn check(folder: &Folder, from: &str, to: &str) {
        let destinations = |new_path: &dyn Fn(&Path) -> PathBuf| {
            let index = folder.open().index();
            let mut result = Vec::new();
            for (path, page) in index.pages() {
                for link in &page.links {
                    let to = local_path(index.resolve(path, link.kind, &link.target));
                    result.push((new_path(path), to.map(|to| new_path(&to))));
                }
            }
            result.sort();
            result
        };
        let (old, new) = (folder.path(from), folder.path(to));
        let expected = destinations(&|path| moved(path, &old, &new));
        rename(folder, from, to).apply().unwrap();
        assert_eq!(destinations(&Path::to_owned), expected);
    }

    #[test]
    fn changes_the_links_to_a_file() {
        let folder = Folder::new(&[
            ("a.md", "# A\n\n[self](a.md#a)\n"),
            (
                "b.md",
                "[1](a.md) [2](./a.md#x \"t\") [3](<a.md>) ![4](a.md) [5](b.md) [6](/a.md)\r\n\
                 [[a]] [[a#A|text]] [[A.md]] `[7](a.md)` [8](https://x.example/a.md)\r\n\r\n\
                 [9]: a.md?raw=1#x\r\n",
            ),
            ("c/d.md", "[1](../a.md) [2](gone.md) [[a]]\n"),
        ]);
        check(&folder, "a.md", "新しい 名前.md");
        assert_eq!(
            folder.read("新しい 名前.md"),
            "# A\n\n[self](新しい%20名前.md#a)\n"
        );
        assert_eq!(
            folder.read("b.md"),
            "[1](新しい%20名前.md) [2](./新しい%20名前.md#x \"t\") [3](<新しい 名前.md>) \
             ![4](新しい%20名前.md) [5](b.md) [6](/新しい%20名前.md)\r\n\
             [[新しい 名前]] [[新しい 名前#A|text]] [[新しい 名前.md]] `[7](a.md)` \
             [8](https://x.example/a.md)\r\n\r\n\
             [9]: 新しい%20名前.md?raw=1#x\r\n"
        );
        assert_eq!(
            folder.read("c/d.md"),
            "[1](../新しい%20名前.md) [2](gone.md) [[新しい 名前]]\n"
        );
    }

    #[test]
    fn changes_the_links_in_a_moved_file() {
        let folder = Folder::new(&[
            (
                "a.md",
                "[1](b.md) [2](img/x.png) [3](#a) [[b]] [4](sub/c.md) [5](sub)\n",
            ),
            ("b.md", "[[a]] [1](a.md)\n"),
            ("img/x.png", ""),
            ("sub/c.md", "text"),
        ]);
        check(&folder, "a.md", "sub/a.md");
        assert_eq!(
            folder.read("sub/a.md"),
            "[1](../b.md) [2](../img/x.png) [3](#a) [[b]] [4](c.md) [5](.)\n"
        );
        // The short name still finds the page.
        assert_eq!(folder.read("b.md"), "[[a]] [1](sub/a.md)\n");
    }

    #[test]
    fn changes_the_links_to_a_folder() {
        let folder = Folder::new(&[
            (
                "a.md",
                "[1](docs/) [2](docs/b.md) [[docs/b]] [3](docs/%E5%9B%B3.png)\n",
            ),
            ("docs/b.md", "[1](c.md) [2](../a.md) ![3](図.png)\n"),
            ("docs/c.md", "[[b]]\n"),
            ("docs/図.png", ""),
        ]);
        check(&folder, "docs", "文書");
        assert_eq!(
            folder.read("a.md"),
            "[1](文書/) [2](文書/b.md) [[文書/b]] [3](%E6%96%87%E6%9B%B8/%E5%9B%B3.png)\n"
        );
        assert_eq!(
            folder.read("文書/b.md"),
            "[1](c.md) [2](../a.md) ![3](図.png)\n"
        );
    }

    #[test]
    fn changes_the_links_in_html() {
        let folder = Folder::new(&[
            (
                "a.md",
                "<p align=\"center\">\n<img src=\"img/x.png\" width=\"3\">\n\
                 <a href='b%20c.md?x=1&amp;y=2#d'>b</a>\n</p>\n\n\
                 Text <a href=img/x.png>x</a> <a href=\"https://x.example/img/x.png\">y</a>\n\n\
                 `<img src=\"img/x.png\">` <!-- <img src=\"img/x.png\"> -->\n",
            ),
            ("b c.md", "<a href=\"a.md\">a</a> [a](a.md)\n"),
            ("img/x.png", ""),
        ]);
        rename(&folder, "img", "it's & more").apply().unwrap();
        rename(&folder, "b c.md", "sub.md").apply().unwrap();
        assert_eq!(
            folder.read("a.md"),
            "<p align=\"center\">\n<img src=\"it%27s%20%26%20more/x.png\" width=\"3\">\n\
             <a href='sub.md?x=1&amp;y=2#d'>b</a>\n</p>\n\n\
             Text <a href=it%27s%20%26%20more/x.png>x</a> \
             <a href=\"https://x.example/img/x.png\">y</a>\n\n\
             `<img src=\"img/x.png\">` <!-- <img src=\"img/x.png\"> -->\n"
        );
        fs::create_dir(folder.path("deep")).unwrap();
        rename(&folder, "sub.md", "deep/sub.md").apply().unwrap();
        assert_eq!(
            folder.read("deep/sub.md"),
            "<a href=\"../a.md\">a</a> [a](../a.md)\n"
        );
    }

    #[test]
    fn a_short_name_gets_a_folder_when_it_is_not_enough() {
        let folder = Folder::new(&[("a.md", "[[c]]"), ("b.md", ""), ("x/c.md", "")]);
        // After the move, two pages have the name `b`.
        let rename = rename(&folder, "x/c.md", "x/b.md");
        assert_eq!(rename.edits[0].replacements[0].text, "x/b");
    }

    #[test]
    fn does_not_change_anything_when_a_check_fails() {
        let folder = Folder::new(&[("a.md", ""), ("b.md", "[a](a.md)"), ("c.md", "")]);
        let failure = rename(&folder, "a.md", "c.md").apply().unwrap_err();
        assert!(matches!(failure.error, Error::AlreadyExists(_)));
        assert!(failure.partial.is_none());

        let plan = rename(&folder, "a.md", "d.md");
        folder.write("b.md", "changed [a](a.md)");
        let failure = plan.apply().unwrap_err();
        assert!(matches!(failure.error, Error::ChangedOnDisk(_)));
        assert!(folder.path("a.md").exists() && failure.partial.is_none());

        let failure = rename(&folder, "a.md", "none/a.md").apply().unwrap_err();
        assert!(matches!(failure.error, Error::Move { .. }));
        assert_eq!(folder.read("b.md"), "changed [a](a.md)");
    }

    /// Runs a tool of macOS on a file of the folder.
    fn run(program: &str, arguments: &[&str], path: &Path) {
        let output = Command::new(program).args(arguments).arg(path).output();
        let output = output.unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    /// Prevents the replacement of a file, although its content is writable. No check
    /// before the write finds the problem.
    fn protect(path: &Path) {
        run("/bin/chmod", &["+a", "everyone deny delete"], path);
    }

    /// Takes [`protect`] back for all files, also for the copy of a stopped write.
    fn release(folder: &Folder) {
        run("/bin/chmod", &["-RN"], &folder.path(""));
    }

    const LINKS: [(&str, &str); 4] = [
        ("a.md", "[self](a.md)"),
        ("b.md", "[a](a.md)"),
        ("c.md", "[a](a.md)\r\n"),
        ("sub/d.md", "[a](../a.md)"),
    ];

    /// Checks that the files are the ones of [`LINKS`].
    fn check_old_files(folder: &Folder) {
        for (name, text) in LINKS {
            assert_eq!(folder.read(name), text, "{name}");
        }
        assert!(!folder.path("z.md").exists());
    }

    #[test]
    fn changes_nothing_when_a_file_is_not_writable() {
        let mode = |mode: u32| {
            move |path: &Path| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap()
        };
        let flag = |flag: &'static str| move |path: &Path| run("/usr/bin/chflags", &[flag], path);
        type Change<'a> = &'a dyn Fn(&Path);
        let cases: [(&str, Change<'_>, Change<'_>); 3] = [
            ("c.md", &mode(0o444), &mode(0o644)),
            ("c.md", &flag("uchg"), &flag("nouchg")),
            ("sub", &mode(0o555), &mode(0o755)),
        ];
        for (name, close, open) in cases {
            let folder = Folder::new(&LINKS);
            let count = || fs::read_dir(folder.path("")).unwrap().count();
            let files = count();
            let path = folder.path(name);
            let plan = rename(&folder, "a.md", "z.md");
            close(&path);
            let failure = plan.apply().unwrap_err();
            open(&path);
            assert!(matches!(&failure.error, Error::Write { path: file, .. }
                if file.starts_with(&path)));
            assert!(failure.partial.is_none());
            check_old_files(&folder);

            let renamed = plan.apply().unwrap();
            close(&path);
            let failure = renamed.undo().unwrap_err();
            open(&path);
            assert!(failure.partial.is_none());
            assert_eq!(folder.read("b.md"), "[a](z.md)");
            assert!(folder.path("z.md").exists() && !folder.path("a.md").exists());
            assert_eq!(count(), files, "a check leaves no file");
            // The same undo works after the correction of the problem.
            renamed.undo().unwrap();
            check_old_files(&folder);
        }
    }

    #[test]
    fn a_link_never_gets_a_similar_character() {
        let folder = Folder::new(&[("a.md", ""), ("b.md", "")]);
        let format = Format {
            encoding: Encoding::ShiftJis,
            ..Format::default()
        };
        let page = Contents::new("これは[リンク](a.md)", format);
        let bytes = page.to_bytes().unwrap();
        fs::write(folder.path("b.md"), &bytes).unwrap();
        // Shift_JIS has only the character `～` for the same sign.
        let failure = rename(&folder, "a.md", "1〜2.md").apply().unwrap_err();
        assert!(matches!(
            failure.error,
            Error::Unencodable {
                character: '〜',
                ..
            }
        ));
        assert!(folder.path("a.md").exists() && failure.partial.is_none());
        assert_eq!(fs::read(folder.path("b.md")).unwrap(), bytes);
    }

    #[test]
    fn names_the_pages_with_an_uncertain_encoding() {
        let folder = Folder::new(&[("a.md", ""), ("b.md", "[a](a.md)")]);
        let format = |encoding| Format {
            encoding,
            ..Format::default()
        };
        // The bytes are valid in both Japanese encodings, and the second text also in UTF-8.
        let files = [
            ("sub/link.md", "ｶﾀｶﾅ､ [a](../a.md)", Encoding::ShiftJis),
            ("sub/店.md", "<a href=\"../a.md\">店名</a>", Encoding::EucJp),
            ("other.md", "ｶﾀｶﾅ､ [b](b.md)", Encoding::ShiftJis),
        ]
        .map(|(name, text, encoding)| {
            folder.write(name, "");
            let bytes = Contents::new(text, format(encoding)).to_bytes().unwrap();
            fs::write(folder.path(name), &bytes).unwrap();
            (folder.path(name), bytes)
        });
        let paths = |names: [&str; 2]| names.map(|name| Arc::from(folder.path(name)));
        let plan = rename(&folder, "a.md", "c.md");
        assert_eq!(plan.edits.len(), 1);
        assert_eq!(plan.uncertain, paths(["sub/link.md", "sub/店.md"]));
        let renamed = plan.apply().unwrap();
        assert_eq!(renamed.uncertain, plan.uncertain);
        for (path, bytes) in files {
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
        assert_eq!(renamed.undo().unwrap().uncertain, []);
        // The links of a moved page also change.
        let plan = rename(&folder, "sub", "a/b");
        assert_eq!(plan.uncertain, paths(["sub/link.md", "sub/店.md"]));
        fs::create_dir(folder.path("a")).unwrap();
        let renamed = plan.apply().unwrap();
        assert_eq!(renamed.uncertain, paths(["a/b/link.md", "a/b/店.md"]));
    }

    #[test]
    fn names_a_page_that_only_its_earlier_encoding_makes_uncertain() {
        let folder = Folder::new(&[("a.md", "¾"), ("b.md", "")]);
        let library = folder.open_as("a.md", Encoding::EucJp);
        // The bytes start with `他` in EUC-JP. Without the earlier encoding, they are UTF-8.
        folder.write("a.md", "¾ [b](b.md)");
        assert!(folder.update(&library, &["a.md"]));
        let (from, to) = (folder.path("b.md"), folder.path("c.md"));
        let plan = library.index().rename(&from, &to, &Control::default());
        let plan = plan.unwrap();
        assert_eq!(plan.edits, []);
        assert_eq!(plan.uncertain, [Arc::from(folder.path("a.md"))]);
    }

    #[test]
    fn changes_the_links_in_the_selected_encoding() {
        // The bytes start with `他` in EUC-JP, and with `¾` in UTF-8.
        const OLD: &[u8] = b"\xC2\xBE [b](<b.md>)";
        const NEW: &[u8] = b"\xC2\xBE [b](<\xBA\xEE \xB6\xC8.md>)";
        let folder = Folder::new(&[("a.md", ""), ("b.md", "")]);
        let path = folder.path("a.md");
        fs::write(&path, OLD).unwrap();
        let index = folder.open_as("a.md", Encoding::EucJp).index();
        let (from, to) = (folder.path("b.md"), folder.path("作 業.md"));
        let plan = index.rename(&from, &to, &Control::default()).unwrap();
        let renamed = plan.apply().unwrap();
        assert_eq!(fs::read(&path).unwrap(), NEW);
        renamed.undo().unwrap();
        assert_eq!(fs::read(&path).unwrap(), OLD);
        // Another application saves the same text in UTF-8, or the same text with another
        // line break.
        for bytes in ["他 [b](<b.md>)".as_bytes(), &[OLD, b"\r\n"].concat()] {
            fs::write(&path, bytes).unwrap();
            let failure = plan.apply().unwrap_err();
            assert!(matches!(failure.error, Error::ChangedOnDisk(_)));
            assert!(failure.partial.is_none() && from.exists());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn an_undo_restores_the_files_after_a_failure() {
        let folder = Folder::new(&LINKS);
        let plan = rename(&folder, "a.md", "z.md");
        protect(&folder.path("c.md"));
        let failure = plan.apply().unwrap_err();
        assert!(
            matches!(&failure.error, Error::Write { path, .. } if *path == folder.path("c.md"))
        );
        let message = failure.to_string();
        assert!(message.ends_with("The name is z.md, and Stet changed the links in 2 files"));
        let partial = failure.partial.unwrap();
        let paths: Vec<_> = partial
            .renamed
            .changes
            .iter()
            .map(|change| &change.path)
            .collect();
        assert_eq!(paths, [&folder.path("z.md"), &folder.path("b.md")]);
        assert_eq!(folder.read("sub/d.md"), "[a](../a.md)");
        // The files without a change do not prevent the undo.
        partial.remaining.undo().unwrap();
        check_old_files(&folder);
        release(&folder);
    }

    #[test]
    fn a_failed_undo_can_continue() {
        let folder = Folder::new(&LINKS);
        let renamed = rename(&folder, "a.md", "z.md").apply().unwrap();
        protect(&folder.path("c.md"));
        let failure = renamed.undo().unwrap_err();
        let message = failure.to_string();
        assert!(message.ends_with("The name is a.md, and Stet changed the links in 2 files"));
        assert_eq!(folder.read("b.md"), "[a](a.md)");
        assert_eq!(folder.read("c.md"), "[a](z.md)\r\n");
        assert_eq!(folder.read("sub/d.md"), "[a](../z.md)");
        // The second attempt has the same problem, and it loses nothing.
        let failure = failure.partial.unwrap().remaining.undo().unwrap_err();
        let remaining = failure.partial.unwrap().remaining;
        assert_eq!(remaining.changes.len(), 2);
        release(&folder);
        // The rest does not depend on the renamed file.
        folder.write("a.md", "other");
        assert_eq!(remaining.undo().unwrap().changes.len(), 2);
        assert_eq!(folder.read("a.md"), "other");
        folder.write("a.md", LINKS[0].1);
        check_old_files(&folder);
    }

    #[test]
    fn undo_restores_the_name_and_the_links() {
        let files = [
            ("a.md", "[b](docs/b.md) <a href=\"docs/b.md\">b</a>\r\n"),
            ("docs/b.md", "[a](../a.md)\r\n"),
        ];
        let folder = Folder::new(&files);
        let renamed = rename(&folder, "docs", "deep").apply().unwrap();
        assert_eq!(renamed.changes.len(), 1);
        // The moved file has other text, but no other link.
        folder.write("deep/b.md", "[a](../a.md) and more");
        renamed.undo().unwrap();
        assert_eq!(folder.read("a.md"), files[0].1);
        assert_eq!(folder.read("docs/b.md"), "[a](../a.md) and more");
        assert!(!folder.path("deep").exists());
    }

    #[test]
    fn undo_changes_nothing_after_a_later_change() {
        let folder = Folder::new(&[("a.md", ""), ("b.md", "[a](a.md)"), ("c.md", "[a](a.md)")]);
        let renamed = rename(&folder, "a.md", "z.md").apply().unwrap();
        folder.write("c.md", "[a](z.md) and more");
        let failure = renamed.undo().unwrap_err();
        assert!(matches!(failure.error, Error::ChangedOnDisk(_)));
        assert!(failure.partial.is_none() && folder.path("z.md").exists());
        assert_eq!(folder.read("b.md"), "[a](z.md)");

        folder.write("c.md", "[a](z.md)");
        // Another file has the old name.
        folder.write("a.md", "other");
        let failure = renamed.undo().unwrap_err();
        assert!(matches!(failure.error, Error::AlreadyExists(_)));
        assert_eq!(folder.read("a.md"), "other");
    }

    #[test]
    fn changes_the_link_in_the_title_of_a_callout() {
        let folder = Folder::new(&[("a.md", ""), ("b.md", "> [!info]- See [a](a.md)\n")]);
        rename(&folder, "a.md", "z.md").apply().unwrap();
        assert_eq!(folder.read("b.md"), "> [!info]- See [a](z.md)\n");
    }

    #[test]
    fn can_change_only_the_case() {
        let folder = Folder::new(&[("guide.md", ""), ("b.md", "[a](guide.md) [[guide]]")]);
        rename(&folder, "guide.md", "Guide.md").apply().unwrap();
        assert_eq!(folder.names(&folder.open()), ["Guide.md", "b.md"]);
        assert!(folder.read("b.md").starts_with("[a](Guide.md)"));
    }
}
