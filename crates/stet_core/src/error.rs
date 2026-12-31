//! The errors of this crate.

use std::{io, path::PathBuf};

use crate::document::Encoding;

/// Explains why a function of this crate failed. The messages are ready for the
/// user.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file has another encoding, or it is not a text.
    #[error(
        "Stet does not know the encoding of the file. Convert the file to UTF-8, and open it \
         again"
    )]
    UnknownEncoding,
    /// The file can have one of several encodings. Pass one of them to
    /// [`Contents::read_as`](crate::document::Contents::read_as).
    #[error("Stet is not sure about the encoding of the file. Open the file, and select one")]
    UncertainEncoding(Vec<Encoding>),
    /// The encoding of the file does not have a character of the text.
    #[error(
        "Stet cannot save {}: {} has no character “{character}”. Convert the file to UTF-8, \
         or remove the character", path.display(), encoding.label()
    )]
    Unencodable {
        /// The file.
        path: PathBuf,
        /// The encoding of the file.
        encoding: Encoding,
        /// The first character that the file cannot contain.
        character: char,
    },
    /// Another application wrote the file after Stet read it.
    #[error(
        "Another application changed {}. Merge the changes before you save", .0.display()
    )]
    ChangedOnDisk(PathBuf),
    /// The operating system cannot read the file.
    #[error("Stet cannot read {}: {source}. Check that the file exists and that you may read it", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// The explanation of the operating system.
        source: io::Error,
    },
    /// The operating system cannot write the file.
    #[error("Stet cannot save {}: {source}. Check the permissions of the file and of its folder", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// The explanation of the operating system.
        source: io::Error,
    },
    /// The operating system cannot write the file, and cannot delete the temporary file of
    /// the save.
    #[error(
        "Stet cannot save {}: {source}. Stet also cannot delete its temporary file {}. Check \
         the permissions of the folder, and delete the temporary file", path.display(),
        temporary.display()
    )]
    Leftover {
        /// The file.
        path: PathBuf,
        /// The explanation of the operating system.
        source: io::Error,
        /// The temporary file, which is next to the file.
        temporary: PathBuf,
    },
    /// The operating system cannot move the file or the folder.
    #[error("Stet cannot move {}: {source}. Check the permissions of both folders", path.display())]
    Move {
        /// The file or the folder.
        path: PathBuf,
        /// The explanation of the operating system.
        source: io::Error,
    },
    /// Another file has the new name.
    #[error("{} already exists. Choose another name", .0.display())]
    AlreadyExists(PathBuf),
    /// The search text is not a regular expression.
    #[error("The regular expression is not valid: {0}. Correct it, or search for the text")]
    InvalidPattern(String),
    /// The caller canceled the operation.
    #[error("The operation was canceled")]
    Canceled,
}
