//! The links to change after a file has another name.

use std::{
    fmt, fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{Destination, FileKind, Index, Page, index::is_same_path};
use crate::{
    Control, Error,
    document::{Contents, Replacement},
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
}

/// Explains why [`Rename::apply`] stopped.
#[derive(Debug, thiserror::Error)]
pub struct RenameFailure {
    /// Whether the file or the folder has the new name.
    pub is_moved: bool,
    /// The pages with new links. The paths are the ones after the move.
    pub changed: Vec<PathBuf>,
    /// The reason.
    #[source]
    pub error: Error,
}

impl fmt::Display for RenameFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.error)?;
        if self.is_moved {
            let count = self.changed.len();
            let noun = if count == 1 { "file" } else { "files" };
            write!(
                formatter,
                ". The file has its new name, and Stet changed the links in {count} {noun}"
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
    /// moved pages. A link that refers to the same file after the move stays the same.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Canceled`] after a cancellation.
    pub fn rename(&self, from: &Path, to: &Path, control: &Control) -> Result<Rename, Error> {
        let after = self.moved(from, to);
        let edits = parallel::map(&self.pages(), control, |(path, page)| {
            let new_path = moved(path, from, to);
            let mut replacements = page
                .links
                .iter()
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
            FileEdit {
                path: Arc::clone(path),
                replacements,
                page: Arc::clone(page),
            }
        })?;
        Ok(Rename {
            from: from.to_owned(),
            to: to.to_owned(),
            edits: edits
                .into_iter()
                .filter(|edit| !edit.replacements.is_empty())
                .collect(),
        })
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
fn moved(path: &Path, from: &Path, to: &Path) -> PathBuf {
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
    /// Moves the file or the folder, and changes the links on the disk. Returns the
    /// changed pages with their paths after the move.
    ///
    /// The function first checks all files, so most failures change nothing.
    ///
    /// # Errors
    ///
    /// The error in [`RenameFailure`] is one of these:
    ///
    /// - [`Error::AlreadyExists`] when another file has the new name.
    /// - [`Error::ChangedOnDisk`] when a page changed after the index read it. Update
    ///   the library, and call [`Index::rename`] again.
    /// - [`Error::Read`], [`Error::Move`], or [`Error::Write`] when the operating
    ///   system refuses the step.
    pub fn apply(&self) -> Result<Vec<PathBuf>, RenameFailure> {
        let mut failure = RenameFailure {
            is_moved: false,
            changed: Vec::new(),
            error: Error::Canceled,
        };
        match self.run(&mut failure.is_moved, &mut failure.changed) {
            Ok(()) => Ok(failure.changed),
            Err(error) => Err(RenameFailure { error, ..failure }),
        }
    }

    fn run(&self, is_moved: &mut bool, changed: &mut Vec<PathBuf>) -> Result<(), Error> {
        let pages = self
            .edits
            .iter()
            .map(|edit| {
                let contents = Contents::read(&edit.path)?;
                if contents.text() == edit.page.text {
                    Ok((edit, contents))
                } else {
                    Err(Error::ChangedOnDisk(edit.path.to_path_buf()))
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.move_file()?;
        *is_moved = true;
        for (edit, contents) in pages {
            let path = moved(&edit.path, &self.from, &self.to);
            let mut new = contents.clone();
            new.replace(&edit.replacements);
            new.write(&path, Some(&contents))?;
            changed.push(path);
        }
        Ok(())
    }

    fn move_file(&self) -> Result<(), Error> {
        let failed = |source| Error::Move {
            path: self.from.clone(),
            source,
        };
        let old = fs::symlink_metadata(&self.from).map_err(failed)?;
        match fs::symlink_metadata(&self.to) {
            // The new name can differ only in the case of its letters.
            Ok(new) if (new.dev(), new.ino()) != (old.dev(), old.ino()) => {
                return Err(Error::AlreadyExists(self.to.clone()));
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(failed(error)),
            _ => {}
        }
        fs::rename(&self.from, &self.to).map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;
    use crate::library::testing::Folder;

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
        assert!(!failure.is_moved);

        let plan = rename(&folder, "a.md", "d.md");
        folder.write("b.md", "changed [a](a.md)");
        let failure = plan.apply().unwrap_err();
        assert!(matches!(failure.error, Error::ChangedOnDisk(_)));
        assert!(folder.path("a.md").exists() && failure.changed.is_empty());

        let failure = rename(&folder, "a.md", "none/a.md").apply().unwrap_err();
        assert!(matches!(failure.error, Error::Move { .. }));
        assert_eq!(folder.read("b.md"), "changed [a](a.md)");
    }

    #[test]
    fn reports_the_changed_files_after_a_failure() {
        let folder = Folder::new(&[
            ("a.md", "[self](a.md)"),
            ("b.md", "[a](a.md)"),
            ("c.md", "[a](a.md)"),
        ]);
        let read_only = fs::Permissions::from_mode(0o444);
        fs::set_permissions(folder.path("b.md"), read_only).unwrap();
        let failure = rename(&folder, "a.md", "z.md").apply().unwrap_err();
        assert!(failure.is_moved);
        assert_eq!(failure.changed, [folder.path("z.md")]);
        assert!(
            matches!(&failure.error, Error::Write { path, .. } if *path == folder.path("b.md"))
        );
        assert!(failure.to_string().ends_with("changed the links in 1 file"));
        let failure = RenameFailure {
            changed: vec![PathBuf::new(); 2],
            ..failure
        };
        assert!(
            failure
                .to_string()
                .ends_with("changed the links in 2 files")
        );
        assert_eq!(folder.read("c.md"), "[a](a.md)");
    }

    #[test]
    fn can_change_only_the_case() {
        let folder = Folder::new(&[("guide.md", ""), ("b.md", "[a](guide.md) [[guide]]")]);
        rename(&folder, "guide.md", "Guide.md").apply().unwrap();
        assert_eq!(folder.names(&folder.open()), ["Guide.md", "b.md"]);
        assert!(folder.read("b.md").starts_with("[a](Guide.md)"));
    }
}
