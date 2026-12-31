//! The file of a document.

use std::{
    fs,
    io::{self, Write as _},
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

use tempfile::NamedTempFile;

use super::{
    body::{Body, LineEnding},
    edit::Replacement,
    encoding::{self, Encoding},
};
use crate::Error;

/// The name of a temporary file starts with these characters. The folder index
/// must ignore the files.
pub const TEMPORARY_PREFIX: &str = ".stet-";

/// The permissions of a new file before the process applies its `umask`.
const NEW_FILE_MODE: u32 = 0o666;

/// The properties of a file that its text does not contain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    /// The rule that turns the text into bytes.
    pub encoding: Encoding,
    /// The line break of most lines. The first line break of a new document is also
    /// this one.
    pub line_ending: LineEnding,
}

/// The text of a file, and the properties that rebuild the same bytes.
///
/// Two values are equal when they are the same bytes in a file.
#[derive(Clone, Debug, Default)]
pub struct Contents {
    pub(super) body: Body,
    /// The properties of the file.
    pub format: Format,
}

impl PartialEq for Contents {
    fn eq(&self, other: &Self) -> bool {
        self.format.encoding == other.format.encoding && self.body == other.body
            || self
                .to_bytes()
                .is_ok_and(|bytes| other.to_bytes() == Ok(bytes))
    }
}

impl Eq for Contents {}

impl Contents {
    /// Returns the contents of a new file. All lines have the line break of the
    /// format.
    pub fn new(text: impl Into<String>, format: Format) -> Self {
        Self {
            body: Body::new(text.into(), Vec::new(), format.line_ending),
            format,
        }
    }

    /// Reads the bytes of a file, and finds their encoding.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnknownEncoding`] when Stet cannot write the same bytes again,
    /// and [`Error::UncertainEncoding`] when the user has to select an encoding.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, Error> {
        Self::decode(bytes, None)
    }

    fn decode(bytes: Vec<u8>, known: Option<Encoding>) -> Result<Self, Error> {
        let decoded = encoding::decode(bytes, known)?;
        let body = Body::parse(decoded.text);
        Ok(Self {
            format: Format {
                encoding: decoded.encoding,
                line_ending: body.main_ending().unwrap_or_default(),
            },
            body,
        })
    }

    /// Returns the bytes of the file.
    ///
    /// # Errors
    ///
    /// Returns the first character that the encoding of the file does not have.
    pub fn to_bytes(&self) -> Result<Vec<u8>, char> {
        self.format.encoding.encode(&self.body.to_source())
    }

    /// Returns the bytes for a file, or the error for the user.
    pub(crate) fn bytes_for(&self, path: &Path) -> Result<Vec<u8>, Error> {
        self.to_bytes().map_err(|character| Error::Unencodable {
            path: path.to_owned(),
            encoding: self.format.encoding,
            character,
        })
    }

    /// Returns the text without the byte order mark. Every line ends with `\n`, also
    /// when the file has other line breaks.
    pub fn text(&self) -> &str {
        self.body.text()
    }

    /// Changes the text. The ranges are in the order of the text, and they do not
    /// overlap.
    pub fn replace(&mut self, replacements: &[Replacement]) {
        for replacement in replacements.iter().rev() {
            let range = replacement.range.clone();
            let new = replacement.inserted(&self.body, range.start, self.format.line_ending);
            self.body.splice(range, &new);
        }
    }

    /// Reads a file, and finds its encoding.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Read`] when the operating system cannot read the file, and the
    /// errors of [`Contents::from_bytes`].
    pub fn read(path: &Path) -> Result<Self, Error> {
        Self::read_as(path, None)
    }

    /// Reads a file. `known` is the encoding that the user selected, or the one that the
    /// file had before. The function uses it when the bytes can have several encodings.
    ///
    /// # Errors
    ///
    /// The errors are the same as for [`Contents::read`].
    pub fn read_as(path: &Path, known: Option<Encoding>) -> Result<Self, Error> {
        let bytes = fs::read(path).map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::decode(bytes, known)
    }

    /// Replaces a file in one step, and keeps its permissions and its extended
    /// attributes. A symbolic link stays a link.
    ///
    /// `expected` is the last version that the application read or wrote. The
    /// function creates the file when it does not exist.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChangedOnDisk`] when the file differs from `expected`,
    /// [`Error::Unencodable`] when the encoding does not have a character, and
    /// [`Error::Write`] when the operating system cannot write the file. The file stays as
    /// it was.
    pub fn write(&self, path: &Path, expected: Option<&Self>) -> Result<(), Error> {
        let failed = |source| Error::Write {
            path: path.to_owned(),
            source,
        };
        let target = match fs::canonicalize(path) {
            Ok(target) => Some(target),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(failed(error)),
        };
        if let (Some(target), Some(expected)) = (&target, expected)
            && fs::read(target).map_err(failed)? != expected.bytes_for(path)?
        {
            return Err(Error::ChangedOnDisk(path.to_owned()));
        }
        let bytes = self.bytes_for(path)?;
        replace_file(&bytes, path, target).map_err(failed)
    }

    /// Returns [`Error::Write`] when the user may not write a file, or may not create a
    /// file in its folder. The function does not change the file.
    pub(crate) fn check_access(path: &Path) -> Result<(), Error> {
        let check = || {
            let target = fs::canonicalize(path)?;
            fs::OpenOptions::new().write(true).open(&target)?;
            // The value deletes the file immediately.
            temporary_file(&target).map(drop)
        };
        check().map_err(|source| Error::Write {
            path: path.to_owned(),
            source,
        })
    }
}

/// Creates an empty file next to `target`.
fn temporary_file(target: &Path) -> io::Result<NamedTempFile> {
    let folder = target
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    tempfile::Builder::new()
        .prefix(TEMPORARY_PREFIX)
        .permissions(fs::Permissions::from_mode(NEW_FILE_MODE))
        .tempfile_in(folder)
}

fn replace_file(bytes: &[u8], path: &Path, existing: Option<PathBuf>) -> io::Result<()> {
    let target = existing.as_deref().unwrap_or(path);
    let temporary = temporary_file(target)?;
    if existing.is_some() {
        // On macOS, the copy includes the permissions, the extended
        // attributes, and the access control list.
        fs::copy(target, temporary.path())?;
    }
    // A read-only file has a read-only copy, so this step fails.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(temporary.path())?;
    file.write_all(bytes)?;
    file.sync_all()?;
    temporary.persist(target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn contents(text: &str) -> Contents {
        Contents::new(text, Format::default())
    }

    #[test]
    fn rebuilds_the_same_bytes() {
        for bytes in [
            "",
            "a",
            "a\n",
            "a\r\nb\r\n",
            "a\r\nb",
            "\u{FEFF}# 見出し\r\n",
            "\u{FEFF}",
            // Files that mix the line breaks.
            "a\r\nb\nc\r\n",
            "a\rb\r\n",
            "a\r",
            "a\r\r\nb",
        ] {
            let contents = Contents::from_bytes(bytes.into()).unwrap();
            assert_eq!(contents.to_bytes().unwrap(), bytes.as_bytes(), "{bytes:?}");
        }
    }

    #[test]
    fn the_text_has_one_kind_of_line_break() {
        let contents = Contents::from_bytes("\u{FEFF}a\r\nb\r\n".into()).unwrap();
        assert_eq!(contents.text(), "a\nb\n");
        assert_eq!(contents.format.line_ending, LineEnding::CrLf);
        assert_eq!(contents.format.encoding, Encoding::Utf8WithMark);
    }

    #[test]
    fn contents_are_equal_when_their_bytes_are_equal() {
        let read = |source: &str| Contents::from_bytes(source.into()).unwrap();
        let format = Format {
            line_ending: LineEnding::CrLf,
            ..Format::default()
        };
        assert_eq!(Contents::new("a\nb\n", format), read("a\r\nb\r\n"));
        assert_eq!(Contents::new("a", format), read("a"));
        // The user can remove the text between two line breaks.
        let mut joined = read("a\rb\nc");
        joined.replace(&[Replacement::new(2..3, "")]);
        assert_eq!(joined, read("a\r\nc"));
        assert_ne!(read("a\n"), read("a\r\n"));
        assert_ne!(read("a"), read("\u{FEFF}a"));
    }

    #[test]
    fn a_save_keeps_the_encoding_and_the_line_breaks() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        for encoding in [
            Encoding::Utf16Le,
            Encoding::Utf16Be,
            Encoding::ShiftJis,
            Encoding::EucJp,
        ] {
            let bytes = |text: &str| encoding.encode(text).unwrap();
            fs::write(&path, bytes("これはメモ。\r\n次の行\n")).unwrap();
            let old = Contents::read(&path).unwrap();
            assert_eq!(old.format.encoding, encoding);
            let mut new = old.clone();
            new.replace(&[Replacement::new(0..0, "はい\n")]);
            new.write(&path, Some(&old)).unwrap();
            let expected = bytes("はい\r\nこれはメモ。\r\n次の行\n");
            assert_eq!(fs::read(&path).unwrap(), expected, "{encoding:?}");
        }
    }

    #[test]
    fn a_file_stays_when_its_encoding_does_not_have_a_character() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        let bytes = Encoding::ShiftJis.encode("これはメモ。").unwrap();
        fs::write(&path, &bytes).unwrap();
        let old = Contents::read(&path).unwrap();
        let mut new = old.clone();
        new.replace(&[Replacement::new(0..0, "😀")]);
        let error = new.write(&path, Some(&old)).unwrap_err();
        assert!(matches!(
            error,
            Error::Unencodable {
                character: '😀',
                ..
            }
        ));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn keeps_the_permissions_and_the_attributes_of_a_file() {
        const ATTRIBUTE: &str = "io.github.seijikohara.stet.test";
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        fs::write(&path, "old\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let xattr = |arguments: &[&str]| {
            let output = Command::new("/usr/bin/xattr")
                .args(arguments)
                .arg(&path)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        xattr(&["-w", ATTRIBUTE, "kept"]);

        let old = Contents::read(&path).unwrap();
        contents("new and longer\n")
            .write(&path, Some(&old))
            .unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"new and longer\n");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        assert_eq!(xattr(&["-p", ATTRIBUTE]), "kept\n");
        // The temporary file is gone.
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn does_not_overwrite_the_work_of_another_application() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        fs::write(&path, "theirs").unwrap();
        let result = contents("ours").write(&path, Some(&contents("base")));
        assert!(matches!(result, Err(Error::ChangedOnDisk(_))));
        assert_eq!(fs::read(&path).unwrap(), b"theirs");
        contents("ours").write(&path, None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"ours");
    }

    #[test]
    fn creates_a_file_that_others_can_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new.md");
        contents("text").write(&path, None).unwrap();
        let reference = folder.path().join("reference.md");
        fs::write(&reference, "").unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode(&path), mode(&reference));
    }

    #[test]
    fn writes_through_a_symbolic_link() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        let link = folder.path().join("link.md");
        fs::write(&path, "old").unwrap();
        std::os::unix::fs::symlink("a.md", &link).unwrap();
        contents("new").write(&link, None).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn does_not_replace_a_read_only_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        let result = contents("new").write(&path, None);
        assert!(matches!(result, Err(Error::Write { .. })));
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }
}
