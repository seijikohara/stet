//! The list of the files in a folder.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use ignore::{DirEntry, WalkBuilder};

use super::index::Problem;
use crate::{Control, Error};

/// The files whose rules hide other files.
const IGNORE_FILES: [&str; 2] = [".gitignore", ".ignore"];

/// The files that a walk found.
#[derive(Debug, Default)]
pub(super) struct Listing {
    pub files: Vec<Found>,
    pub folders: Vec<PathBuf>,
    /// The folders that the operating system cannot read.
    pub problems: Vec<Problem>,
}

#[derive(Debug)]
pub(super) struct Found {
    pub path: PathBuf,
    /// The index does not read the text of a symbolic link, because the text can be
    /// in the index already.
    pub is_link: bool,
}

/// Lists the parts of a folder that are equal to, below, or above one of the paths in
/// `changed`.
///
/// The walk starts at the root, so all rules in the ignore files apply. It enters only
/// the folders on the way to a changed path.
pub(super) fn list(root: &Path, changed: &[PathBuf], control: &Control) -> Result<Listing, Error> {
    // The walk reports a missing root like any other problem.
    fs::read_dir(root).map_err(|source| read_error(root, source))?;
    let paths = changed.to_vec();
    let walk = WalkBuilder::new(root)
        // A copy of a repository without `.git` has the same rules.
        .require_git(false)
        // The filter also hides the hidden files that an ignore file allows.
        .hidden(false)
        .filter_entry(move |entry| {
            let is_visible = entry.depth() == 0 || !is_hidden(entry);
            is_visible
                && paths
                    .iter()
                    .any(|path| path.starts_with(entry.path()) || entry.path().starts_with(path))
        })
        .build();
    let mut listing = Listing::default();
    for entry in walk {
        control.check()?;
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                listing.problems.extend(problem(&error));
                continue;
            }
        };
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        let is_link = file_type.is_symlink();
        if entry.depth() == 0 {
            continue;
        }
        if file_type.is_dir() {
            listing.folders.push(entry.into_path());
        } else if file_type.is_file() || (is_link && entry.path().is_file()) {
            let path = entry.into_path();
            listing.files.push(Found { path, is_link });
        }
    }
    Ok(listing)
}

/// Lists one file, unless it is gone.
pub(super) fn list_file(path: &Path) -> Listing {
    let files = path.is_file().then(|| Found {
        path: path.to_owned(),
        is_link: false,
    });
    Listing {
        files: files.into_iter().collect(),
        ..Listing::default()
    }
}

/// Returns the path that the walk must visit after a change, or `None` when the change
/// does not affect the index.
pub(super) fn affected<'a>(root: &Path, changed: &'a Path) -> Option<&'a Path> {
    let is_ignore_file = IGNORE_FILES
        .iter()
        .any(|name| changed.file_name() == Some(OsStr::new(name)));
    let changed = if is_ignore_file {
        changed.parent()?
    } else {
        changed
    };
    let relative = changed.strip_prefix(root).ok()?;
    let is_hidden = relative
        .iter()
        .any(|part| part.as_encoded_bytes().starts_with(b"."));
    (!is_hidden).then_some(changed)
}

/// Returns whether the name starts with a dot, like the temporary files of Stet.
fn is_hidden(entry: &DirEntry) -> bool {
    entry.file_name().as_encoded_bytes().starts_with(b".")
}

pub(super) fn read_error(path: &Path, source: io::Error) -> Error {
    Error::Read {
        path: path.to_owned(),
        source,
    }
}

/// Returns the folder that the walk cannot read. An error in the syntax of an ignore
/// file has no such folder.
fn problem(error: &ignore::Error) -> Option<Problem> {
    match error {
        ignore::Error::WithPath { path, err } => {
            let source = io::Error::other(err.to_string());
            Some(Problem {
                path: path.as_path().into(),
                message: read_error(path, source).to_string(),
                encodings: Vec::new(),
            })
        }
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            problem(err)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    use super::*;
    use crate::library::testing::Folder;

    #[test]
    fn follows_the_ignore_files() {
        let folder = Folder::new(&[
            (".gitignore", "*.log\nbuild/\n!.github\n"),
            (".ignore", "drafts/\n"),
            ("a.md", ""),
            ("a.log", ""),
            ("build/b.md", ""),
            ("drafts/c.md", ""),
            (".github/d.md", ""),
            (".hidden.md", ""),
            (".stet-Xy12", ""),
            ("docs/.gitignore", "/only-here.md\n"),
            ("docs/only-here.md", ""),
            ("docs/deep/only-here.md", ""),
            ("docs/x.png", ""),
        ]);
        let library = folder.open();
        assert_eq!(
            folder.names(&library),
            ["a.md", "docs/deep/only-here.md", "docs/x.png"]
        );
        // The rules above the opened folder also apply.
        folder.write("docs/build/e.md", "");
        let docs = crate::library::Library::open(&folder.path("docs"), &Control::default());
        assert_eq!(folder.names(&docs.unwrap()), ["deep/only-here.md", "x.png"]);
    }

    #[test]
    fn lists_symbolic_links_without_their_text() {
        let folder = Folder::new(&[("a.md", "# A"), ("real/b.md", "# B")]);
        symlink("a.md", folder.path("link.md")).unwrap();
        symlink("real", folder.path("folder")).unwrap();
        symlink("gone.md", folder.path("broken.md")).unwrap();
        // A loop must not stop the walk.
        symlink("..", folder.path("real/loop")).unwrap();
        let library = folder.open();
        assert_eq!(folder.names(&library), ["a.md", "link.md", "real/b.md"]);
        let index = library.index();
        let link = &index.files()[1];
        assert!(link.page.is_none());
        assert_eq!(link.title(), "link");
    }

    #[test]
    fn reports_a_folder_without_permission() {
        let folder = Folder::new(&[("a.md", ""), ("secret/b.md", "")]);
        let secret = folder.path("secret");
        let set_mode = |mode| fs::set_permissions(&secret, fs::Permissions::from_mode(mode));
        set_mode(0o000).unwrap();
        let library = folder.open();
        let index = library.index();
        assert_eq!(folder.names(&library), ["a.md"]);
        assert_eq!(index.problems().len(), 1);
        assert_eq!(*index.problems()[0].path, *secret);
        assert!(index.problems()[0].message.contains("Permission denied"));

        set_mode(0o755).unwrap();
        assert!(folder.update(&library, &["secret"]));
        assert_eq!(library.index().problems(), []);
        assert_eq!(folder.names(&library), ["a.md", "secret/b.md"]);
    }
}
