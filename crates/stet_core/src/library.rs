//! The index of a folder with Markdown files.
//!
//! The functions read the disk or many files, so call them in the background.
//!
//! 1. Open a folder or one file with [`Library::open`].
//! 2. Take the current [`Index`] with [`Library::index`]. The index never changes, so
//!    the UI can keep it while a background thread updates the library.
//! 3. Pass the changed paths of the file system events to [`Library::update`], and take
//!    the new index when the function returns `true`.
//! 4. Read [`Index::files`], and call [`Index::search`], [`Index::find_files`],
//!    [`Index::backlinks`], or [`Index::broken_links`].
//! 5. For text that is not on the disk yet, make a [`Page`], and pass it to
//!    [`Index::broken_links_in`].
//! 6. Before the user renames a file, call [`Index::rename`], show the edits, and call
//!    [`Rename::apply`]. Save the open documents first. [`Renamed::undo`] takes the rename
//!    back.
//! 7. Before the user replaces text in all files, call [`Index::replace`], show the lines,
//!    and call [`FileReplacement::apply`]. The [`FileChange`] can undo the change.
//! 8. When the user selects an encoding, and after each write to the file, call
//!    [`Library::set_encodings`], and pass its result to [`Library::update`]. Without the
//!    encoding for the current bytes, the file is one of [`Index::problems`].
//!
//! All paths are absolute. [`Index::root`] has no symbolic links, so its paths can
//! differ from the path that the user chose.
//!
//! ```
//! use stet_core::{
//!     Control,
//!     library::{Library, SearchQuery},
//! };
//!
//! # let folder = tempfile::tempdir().unwrap();
//! # let folder = folder.path();
//! std::fs::write(folder.join("a.md"), "# Title\n\nSee [b](b.md#usage).\n").unwrap();
//! std::fs::write(folder.join("b.md"), "## Usage\n").unwrap();
//!
//! let control = Control::default();
//! let library = Library::open(folder, &control)?;
//! let index = library.index();
//! assert_eq!(index.files()[0].title(), "Title");
//! assert_eq!(index.broken_links(&control)?, []);
//!
//! let query = SearchQuery { text: "usage".into(), ..SearchQuery::default() };
//! assert_eq!(index.search(&query, 100, &control)?.files.len(), 2);
//!
//! let b = index.root().join("b.md");
//! let edits = index.rename(&b, &index.root().join("c d.md"), &control)?.edits;
//! assert_eq!(edits[0].replacements[0].text, "c%20d.md#usage");
//! # Ok::<(), stet_core::Error>(())
//! ```

mod broken;
mod change;
mod destination;
mod excerpt;
mod finder;
mod front_matter;
mod html;
mod index;
mod page;
mod rename;
mod replace;
mod resolve;
mod scan;
mod search;
#[cfg(test)]
mod testing;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, RwLock},
};

pub use self::{
    broken::{BrokenLink, BrokenReason},
    change::FileChange,
    excerpt::Excerpt,
    finder::FoundFile,
    index::{Backlink, Encodings, File, FileKind, Index, Problem, TagCount},
    page::{Heading, Page, PageLink, Tag, headings},
    rename::{FileEdit, PartialRename, Rename, RenameFailure, Renamed, moved},
    replace::FileReplacement,
    resolve::Destination,
    search::{FileMatches, Pattern, SearchQuery, SearchResults},
};
use crate::{Control, Error};

/// A folder or one file that the user opened.
///
/// Many threads can use the library. The readers do not wait for an update.
#[derive(Debug)]
pub struct Library {
    index: RwLock<Arc<Index>>,
    encodings: RwLock<Arc<Encodings>>,
    /// Only one thread updates the index at a time.
    update: Mutex<()>,
}

impl Library {
    /// Reads a folder. When `path` is a file, the library contains only the file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Read`] when the path does not exist, and [`Error::Canceled`]
    /// after a cancellation. [`Index::problems`] lists the files that the operating
    /// system cannot read.
    pub fn open(path: &Path, control: &Control) -> Result<Self, Error> {
        Self::open_as(path, Encodings::new(), control)
    }

    /// Reads a folder. `encodings` has an effect on the files whose bytes can have several
    /// encodings, as for [`Contents::read_known`](crate::document::Contents::read_known).
    ///
    /// # Errors
    ///
    /// The errors are the same as for [`Library::open`].
    pub fn open_as(path: &Path, encodings: Encodings, control: &Control) -> Result<Self, Error> {
        Ok(Self {
            index: RwLock::new(Arc::new(Index::read(path, &encodings, control)?)),
            encodings: RwLock::new(Arc::new(encodings)),
            update: Mutex::default(),
        })
    }

    /// Replaces the encodings of [`Library::open_as`]. Returns the files with another entry,
    /// which the index contains in their old encoding until [`Library::update`] reads them.
    pub fn set_encodings(&self, encodings: Encodings) -> Vec<PathBuf> {
        let mut known = self
            .encodings
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let paths = known.keys().chain(encodings.keys());
        let mut changed = paths
            .filter(|path| known.get(*path) != encodings.get(*path))
            .cloned()
            .collect::<Vec<_>>();
        // Two different entries for one file give its path twice.
        changed.sort();
        changed.dedup();
        *known = Arc::new(encodings);
        changed
    }

    /// Returns the current index.
    pub fn index(&self) -> Arc<Index> {
        Arc::clone(&self.index.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Reads the changed files and folders again, and returns whether the index
    /// changed.
    ///
    /// A path can be new, changed, or gone. The path of a folder stands for all its
    /// files, and [`Index::root`] stands for everything. The function ignores the paths
    /// outside the folder.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Read`] when the opened folder is gone, and
    /// [`Error::Canceled`] after a cancellation. The index then stays the same.
    pub fn update(&self, changed: &[PathBuf], control: &Control) -> Result<bool, Error> {
        let _guard = self.update.lock().unwrap_or_else(PoisonError::into_inner);
        let old = self.index();
        let encodings = Arc::clone(
            &self
                .encodings
                .read()
                .unwrap_or_else(PoisonError::into_inner),
        );
        let new = old.updated(changed, &encodings, control)?;
        let is_changed = new != *old;
        if is_changed {
            *self.index.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(new);
        }
        Ok(is_changed)
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, fs, os::unix::fs::symlink, thread};

    use super::{testing::Folder, *};
    use crate::document::{Contents, Encoding, Format};

    #[test]
    fn a_reader_does_not_wait_for_an_update() {
        fn assert_shared<T: Send + Sync>() {}
        assert_shared::<Library>();
        assert_shared::<Index>();

        let folder = Folder::new(&[("a.md", "one")]);
        let library = folder.open();
        let _guard = library.update.lock().unwrap();
        thread::scope(|scope| {
            let reader = scope.spawn(|| library.index().files().len());
            assert_eq!(reader.join().unwrap(), 1);
        });
    }

    #[test]
    fn an_old_index_does_not_change() {
        let folder = Folder::new(&[("a.md", "# One")]);
        let library = folder.open();
        let old = library.index();
        folder.write("a.md", "# Two");
        assert!(folder.update(&library, &["a.md"]));
        assert_eq!(old.files()[0].title(), "One");
        assert_eq!(library.index().files()[0].title(), "Two");
        // The second event for the same change has no effect.
        assert!(!folder.update(&library, &["a.md"]));
    }

    #[test]
    fn every_update_has_the_same_result_as_a_new_index() {
        let folder = Folder::new(&[
            ("a.md", "# A"),
            ("b/c.md", "# C"),
            ("b/d/e.md", "# E"),
            ("b/x.png", ""),
        ]);
        let library = folder.open();
        let check = |changed: &[&str]| {
            assert!(folder.update(&library, changed), "{changed:?}");
            assert_eq!(*library.index(), *folder.open().index(), "{changed:?}");
        };

        folder.write("new/deep/f.md", "# F");
        check(&["new"]);
        folder.write("new/deep/g.md", "# G");
        check(&["new/deep/g.md"]);
        fs::remove_file(folder.path("a.md")).unwrap();
        check(&["a.md"]);
        fs::rename(folder.path("b"), folder.path("moved")).unwrap();
        check(&["b", "moved"]);
        assert_eq!(folder.names(&library)[0], "moved/c.md");
        fs::remove_dir_all(folder.path("moved/d")).unwrap();
        check(&["moved/d"]);
        folder.write(".gitignore", "new/\n");
        check(&[".gitignore"]);
        assert_eq!(folder.names(&library), ["moved/c.md", "moved/x.png"]);
        folder.write("new/deep/g.md", "# Ignored");
        assert!(!folder.update(&library, &["new/deep/g.md"]));
        fs::remove_file(folder.path(".gitignore")).unwrap();
        check(&[".gitignore"]);
        // A file replaces a folder.
        fs::remove_dir_all(folder.path("new")).unwrap();
        folder.write("new", "text");
        check(&["new"]);
        folder.write("late/h.md", "# H");
        fs::create_dir(folder.path("empty")).unwrap();
        let root = library.index().root().to_owned();
        assert!(library.update(&[root], &Control::default()).unwrap());
        assert_eq!(*library.index(), *folder.open().index());
    }

    #[test]
    fn ignores_the_events_of_other_files() {
        let folder = Folder::new(&[("a.md", "")]);
        let library = folder.open();
        folder.write(".stet-Ab12", "temporary");
        folder.write(".git/index", "");
        assert!(!folder.update(&library, &[".stet-Ab12", ".git/index", ".git"]));
        assert!(!library.update(&["/".into()], &Control::default()).unwrap());
        assert_eq!(folder.names(&library), ["a.md"]);
    }

    #[test]
    fn accepts_paths_through_a_symbolic_link() {
        let folder = Folder::new(&[("real/a.md", "one")]);
        let link = folder.path("link");
        symlink("real", &link).unwrap();
        let library = Library::open(&link, &Control::default()).unwrap();
        assert!(library.index().root().ends_with("real"));
        folder.write("real/a.md", "# Two");
        let changed = [link.join("a.md")];
        assert!(library.update(&changed, &Control::default()).unwrap());
        assert_eq!(library.index().files()[0].title(), "Two");
    }

    #[test]
    fn one_file_has_the_same_functions() {
        let folder = Folder::new(&[
            ("a.md", "# A\n\n[b](b.md) [[b]] [gone](c.md) [self](#a)"),
            ("b.md", "[a](a.md)"),
        ]);
        let path = folder.path("a.md");
        let library = Library::open(&path, &Control::default()).unwrap();
        let index = library.index();
        assert_eq!(folder.names(&library), ["a.md"]);
        assert_eq!(
            index
                .backlinks(&index.files()[0].path, &Control::default())
                .unwrap(),
            []
        );
        let broken = index.broken_links(&Control::default()).unwrap();
        assert_eq!(broken.len(), 1);
        assert_eq!(broken[0].link.target, "c.md");

        folder.write("other.md", "");
        assert!(!folder.update(&library, &["other.md"]));
        folder.write("a.md", "# B");
        assert!(folder.update(&library, &["a.md"]));
        assert_eq!(library.index().files()[0].title(), "B");
        fs::remove_file(&path).unwrap();
        assert!(folder.update(&library, &["a.md"]));
        assert_eq!(library.index().files(), []);
    }

    /// The bytes are also valid in Shift_JIS.
    const ROMANIAN: &str = "job: roșii [b](b.md)";

    #[test]
    fn a_selected_encoding_adds_the_file_to_the_index() {
        let folder = Folder::new(&[("a.md", ROMANIAN), ("b.md", "")]);
        let library = folder.open();
        let problems = library.index().problems().to_vec();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].is_uncertain());

        let path = folder.path("a.md");
        let changed = library.set_encodings(folder.known("a.md", Encoding::Utf8));
        assert_eq!(changed, std::slice::from_ref(&path));
        assert!(library.update(&changed, &Control::default()).unwrap());
        let index = library.index();
        assert_eq!(index.problems(), []);
        assert_eq!(
            index.file(&path).unwrap().page.as_ref().unwrap().text,
            ROMANIAN
        );
        // The same selection needs no work.
        let changed = library.set_encodings(folder.known("a.md", Encoding::Utf8));
        assert!(changed.is_empty());
        // The selection does not belong to the text of another application.
        let text = format!("{ROMANIAN}!");
        folder.write("a.md", &text);
        assert!(folder.update(&library, &["a.md"]));
        assert_eq!(library.index().problems(), problems);
        // The application wrote the text itself.
        let changed = library.set_encodings(folder.known("a.md", Encoding::Utf8));
        assert_eq!(changed, std::slice::from_ref(&path));
        assert!(library.update(&changed, &Control::default()).unwrap());
        assert_eq!(library.index().problems(), []);

        let encodings = folder.known("a.md", Encoding::Utf8);
        let opened = Library::open_as(&folder.path(""), encodings, &Control::default()).unwrap();
        assert_eq!(*opened.index(), *library.index());
        let changed = library.set_encodings(Encodings::new());
        assert_eq!(changed, [path]);
        assert!(library.update(&changed, &Control::default()).unwrap());
        assert_eq!(library.index().problems(), problems);
    }

    #[test]
    fn a_selected_encoding_has_no_effect_on_bytes_of_another_encoding() {
        let folder = Folder::new(&[("a.md", ROMANIAN)]);
        let path = folder.path("a.md");
        let encodings = folder.known("a.md", Encoding::Utf8);
        let library = Library::open_as(&folder.path(""), encodings, &Control::default()).unwrap();
        // Another application writes `これはメモです。` in Shift_JIS.
        let format = Format {
            encoding: Encoding::ShiftJis,
            ..Format::default()
        };
        let bytes = Contents::new("これはメモです。", format)
            .to_bytes()
            .unwrap();
        fs::write(&path, bytes).unwrap();
        assert!(folder.update(&library, &["a.md"]));
        let index = library.index();
        let file = index.file(&path).unwrap();
        assert_eq!(file.encoding, Encoding::ShiftJis);
        assert_eq!(file.page.as_ref().unwrap().text, "これはメモです。");
    }

    #[test]
    fn a_selected_encoding_has_no_effect_on_other_bytes_that_it_accepts() {
        const CONVERTED: &str = "日本 café job";
        let folder = Folder::new(&[("a.md", ROMANIAN), ("b.md", "")]);
        // The second text is `job: 店名` in EUC-JP, and the third one is `job: ﾈｺ` in Shift_JIS.
        // Both are valid in UTF-8.
        let texts = [
            (ROMANIAN.as_bytes(), Encoding::Utf8),
            (b"job: \xC5\xB9\xCC\xBE", Encoding::EucJp),
            (b"job: \xC8\xBA", Encoding::ShiftJis),
        ];
        let path = folder.path("a.md");
        for (bytes, encoding) in texts {
            for (other, _) in texts.into_iter().filter(|(other, _)| *other != bytes) {
                fs::write(&path, bytes).unwrap();
                let library = folder.open_as("a.md", encoding);
                let index = library.index();
                assert_eq!(index.file(&path).unwrap().encoding, encoding);
                let plan = |index: &Index| {
                    let query = SearchQuery {
                        text: "job".into(),
                        ..SearchQuery::default()
                    };
                    let (unsaved, control) = (HashMap::new(), Control::default());
                    index.replace(&query, "作業", &unsaved, &control).unwrap()
                };
                let files = plan(&index);
                fs::write(&path, other).unwrap();
                assert!(matches!(files[0].apply(None), Err(Error::ChangedOnDisk(_))));
                assert!(folder.update(&library, &["a.md"]));
                assert!(library.index().problems()[0].is_uncertain());
                assert_eq!(plan(&library.index()), []);
                assert_eq!(fs::read(&path).unwrap(), other);
                // The bytes of the selection are back.
                fs::write(&path, bytes).unwrap();
                assert!(folder.update(&library, &["a.md"]));
                assert_eq!(*library.index(), *index);
            }
        }
        fs::write(&path, texts[1].0).unwrap();
        let library = folder.open_as("a.md", Encoding::EucJp);
        // The bytes are also `caf辿 job` in EUC-JP, so the file can still have the encoding.
        folder.write("a.md", "café job");
        assert!(folder.update(&library, &["a.md"]));
        assert!(library.index().problems()[0].is_uncertain());
        // Only UTF-8 has the bytes of the kanji.
        folder.write("a.md", CONVERTED);
        assert!(folder.update(&library, &["a.md"]));
        let index = library.index();
        let file = index.file(&path).unwrap();
        assert_eq!(file.encoding, Encoding::Utf8);
        assert_eq!(file.page.as_ref().unwrap().text, CONVERTED);
    }

    #[test]
    fn a_file_without_japanese_text_keeps_its_encoding() {
        // The bytes are `他 job` in EUC-JP, and `¾ job` in UTF-8.
        const JOB: &str = "¾ job";
        let folder = Folder::new(&[("a.md", JOB)]);
        let library = folder.open_as("a.md", Encoding::EucJp);
        let path = folder.path("a.md");
        for text in ["", "job"] {
            folder.write("a.md", text);
            assert!(folder.update(&library, &["a.md"]));
            let index = library.index();
            assert_eq!(index.file(&path).unwrap().encoding, Encoding::EucJp);
            // Another application continues in the same encoding.
            folder.write("a.md", "¾ job x");
            assert!(folder.update(&library, &["a.md"]));
            assert_eq!(library.index().problems().len(), 1, "{text}");
        }
        folder.write("a.md", "job");
        assert!(folder.update(&library, &["a.md"]));
        let query = SearchQuery {
            text: "job".into(),
            ..SearchQuery::default()
        };
        let (unsaved, control) = (HashMap::new(), Control::default());
        let files = library
            .index()
            .replace(&query, "作業", &unsaved, &control)
            .unwrap();
        files[0].apply(None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"\xBA\xEE\xB6\xC8");
    }

    #[test]
    fn reports_a_missing_folder_and_a_cancellation() {
        let folder = Folder::new(&[("a/b.md", "")]);
        let control = Control::default();
        assert!(matches!(
            Library::open(&folder.path("none"), &control),
            Err(Error::Read { .. })
        ));
        let library = Library::open(&folder.path("a"), &control).unwrap();
        fs::remove_dir_all(folder.path("a")).unwrap();
        let root = library.index().root().to_owned();
        assert!(matches!(
            library.update(&[root], &control),
            Err(Error::Read { .. })
        ));
        assert_eq!(library.index().files().len(), 1);
        control.cancel();
        assert!(matches!(
            Library::open(&folder.path(""), &control),
            Err(Error::Canceled)
        ));
    }
}
