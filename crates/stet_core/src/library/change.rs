//! The changes of files that the user can undo.

use std::path::{Path, PathBuf};

use crate::{
    Error,
    document::{
        Contents, Document, Edit, Encoding, Fingerprint, Hint, KnownEncoding, Replacement,
        read_bytes,
    },
};

/// A change of one file, with the contents before it and after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    /// The file.
    pub path: PathBuf,
    old: Contents,
    new: Contents,
    /// The replacements that turn the new text into the old one.
    back: Vec<Replacement>,
}

impl FileChange {
    /// Returns the change that some replacements make in the contents of a file. The
    /// function does not write the file.
    pub fn new(path: PathBuf, old: Contents, replacements: &[Replacement]) -> Self {
        let mut new = old.clone();
        new.replace(replacements);
        let back = new_ranges(replacements)
            .zip(replacements)
            .map(|(range, replacement)| {
                Replacement::new(range, &old.text()[replacement.range.clone()])
            })
            .collect();
        Self {
            path,
            old,
            new,
            back,
        }
    }

    /// Returns the change of a file that still has the text and the encoding of the index.
    /// `known` is the value that decided the encoding, or `None` when the bytes did. `latest`
    /// is the entry of [`Encodings`](super::Encodings) for the file at the time of the call.
    /// The application can have written the file after the index read it.
    ///
    /// The function does not write the file. Its error is [`Error::ChangedOnDisk`] when the
    /// file differs, because a new text in the wrong encoding damages the file.
    pub(super) fn of_file(
        path: &Path,
        text: &str,
        encoding: Encoding,
        known: Option<&KnownEncoding>,
        latest: Option<&KnownEncoding>,
        replacements: &[Replacement],
    ) -> Result<Self, Error> {
        let bytes = read_bytes(path)?;
        if known.is_some_and(|known| !known.is_for(&bytes)) {
            return Err(Error::ChangedOnDisk(path.to_owned()));
        }
        let hint = latest
            .or(known)
            .map_or(Hint::None, |known| known.hint(&Fingerprint::of(&bytes)));
        let old = Contents::decode(bytes, hint)?;
        if old.text() != text || old.format.encoding != encoding {
            return Err(Error::ChangedOnDisk(path.to_owned()));
        }
        Ok(Self::new(path.to_owned(), old, replacements))
    }

    /// Returns the encoding of the file before the change, and the one after it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Unencodable`] when no file can have the contents. After
    /// [`FileChange::apply`], the function has no error.
    pub fn known_encodings(&self) -> Result<(KnownEncoding, KnownEncoding), Error> {
        let known = |contents: &Contents| contents.known_encoding(&self.path);
        Ok((known(&self.old)?, known(&self.new)?))
    }

    /// Returns the result of [`Contents::hides_encoding`] before the change, and the one after
    /// it.
    pub fn hides_encodings(&self) -> (bool, bool) {
        (self.old.hides_encoding(), self.new.hides_encoding())
    }

    /// Returns the change that takes this one back.
    pub(super) fn reversed(&self) -> Self {
        Self {
            path: self.path.clone(),
            old: self.new.clone(),
            new: self.old.clone(),
            back: new_ranges(&self.back)
                .zip(&self.back)
                .map(|(range, replacement)| {
                    Replacement::new(range, &self.new.text()[replacement.range.clone()])
                })
                .collect(),
        }
    }

    /// Returns an error unless the file has the old contents and can get the new ones.
    pub(super) fn check(&self) -> Result<(), Error> {
        self.new.bytes_for(&self.path)?;
        self.expect(&self.old)?;
        Contents::check_access(&self.path)
    }

    /// Writes the new contents.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChangedOnDisk`] when the file does not have the old contents, and
    /// the errors of [`Contents::read`] and [`Contents::write`].
    pub fn apply(&self) -> Result<(), Error> {
        self.write(&self.old, &self.new)
    }

    /// Writes the old contents again. The function does not create a deleted file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChangedOnDisk`] when the file does not have the new contents, and
    /// the errors of [`Contents::read`] and [`Contents::write`].
    pub fn undo(&self) -> Result<(), Error> {
        self.write(&self.new, &self.old)
    }

    fn write(&self, from: &Contents, to: &Contents) -> Result<(), Error> {
        self.expect(from)?;
        to.write(&self.path, Some(from))
    }

    fn expect(&self, contents: &Contents) -> Result<(), Error> {
        if read_bytes(&self.path)? == contents.bytes_for(&self.path)? {
            Ok(())
        } else {
            Err(Error::ChangedOnDisk(self.path.clone()))
        }
    }

    /// Returns the edit that restores the old text in an open document, or `None` when
    /// the document changed after the change.
    pub fn undo_edit(&self, document: &Document) -> Option<Edit> {
        (document.contents() == self.new).then(|| Edit {
            selection: document.selection().after(&self.back),
            replacements: self.back.clone(),
        })
    }
}

/// Returns the places of the new texts after all replacements.
pub(super) fn new_ranges(
    replacements: &[Replacement],
) -> impl Iterator<Item = std::ops::Range<usize>> {
    let (mut removed, mut added) = (0, 0);
    replacements.iter().map(move |replacement| {
        let start = replacement.range.start - removed + added;
        removed += replacement.range.len();
        added += replacement.text.len();
        start..start + replacement.text.len()
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::library::testing::Folder;

    const TEXT: &str = "\u{FEFF}a job\r\njob\njobs\r";

    fn change(folder: &Folder) -> FileChange {
        let path = folder.path("a.md");
        let old = Contents::read(&path).unwrap();
        let replacements = [
            Replacement::new(2..5, "task"),
            Replacement::new(5..9, ""),
            Replacement::new(10..13, "作業"),
        ];
        FileChange::new(path, old, &replacements)
    }

    #[test]
    fn undo_restores_the_same_bytes() {
        let folder = Folder::new(&[("a.md", TEXT)]);
        let change = change(&folder);
        change.apply().unwrap();
        assert_eq!(folder.read("a.md"), "\u{FEFF}a task\n作業s\r");
        change.undo().unwrap();
        assert_eq!(folder.read("a.md"), TEXT);
        assert_eq!(change.reversed().reversed(), change);
    }

    #[test]
    fn a_later_change_stays() {
        let folder = Folder::new(&[("a.md", TEXT)]);
        let change = change(&folder);
        folder.write("a.md", "other");
        assert!(matches!(change.apply(), Err(Error::ChangedOnDisk(_))));
        assert!(matches!(change.undo(), Err(Error::ChangedOnDisk(_))));
        assert_eq!(folder.read("a.md"), "other");
        fs::remove_file(folder.path("a.md")).unwrap();
        assert!(matches!(change.undo(), Err(Error::Read { .. })));
        assert!(!folder.path("a.md").exists());
    }

    #[test]
    fn an_edit_restores_an_open_document() {
        let folder = Folder::new(&[("a.md", "a job\r\njob\r\njobs")]);
        let change = change(&folder);
        let mut document = Document::new(change.new.clone());
        document.apply(&change.undo_edit(&document).unwrap());
        assert_eq!(document.contents(), change.old);
        assert!(change.undo_edit(&document).is_none());
    }
}
