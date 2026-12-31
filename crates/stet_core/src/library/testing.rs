//! A temporary folder for the tests of the index.

use std::{fs, path::PathBuf};

use super::{Encodings, Library};
use crate::{
    Control,
    document::{Encoding, KnownEncoding},
};

pub(super) struct Folder(tempfile::TempDir);

impl Folder {
    pub(super) fn new(files: &[(&str, &str)]) -> Self {
        let folder = Self(tempfile::tempdir().unwrap());
        for (path, text) in files {
            folder.write(path, text);
        }
        folder
    }

    /// Returns a path without symbolic links, like the paths of the index.
    pub(super) fn path(&self, path: &str) -> PathBuf {
        let root = self.0.path().canonicalize().unwrap();
        if path.is_empty() {
            root
        } else {
            root.join(path)
        }
    }

    pub(super) fn write(&self, path: &str, text: &str) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub(super) fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path(path)).unwrap()
    }

    pub(super) fn open(&self) -> Library {
        Library::open(self.0.path(), &Control::default()).unwrap()
    }

    /// Opens the folder with the encoding that the user selected for a file.
    pub(super) fn open_as(&self, path: &str, encoding: Encoding) -> Library {
        let encodings = self.known(path, encoding);
        Library::open_as(self.0.path(), encodings, &Control::default()).unwrap()
    }

    /// Returns the encoding that the user selected for the current bytes of a file.
    pub(super) fn known(&self, path: &str, encoding: Encoding) -> Encodings {
        let path = self.path(path);
        let known = KnownEncoding::new(encoding, &fs::read(&path).unwrap());
        Encodings::from([(path, known)])
    }

    pub(super) fn update(&self, library: &Library, changed: &[&str]) -> bool {
        let changed = changed
            .iter()
            .map(|path| self.path(path))
            .collect::<Vec<_>>();
        library.update(&changed, &Control::default()).unwrap()
    }

    /// Returns the relative paths of the files in the index.
    pub(super) fn names(&self, library: &Library) -> Vec<String> {
        let index = library.index();
        let files = index.files().iter();
        files.map(|file| index.relative(&file.path)).collect()
    }
}
