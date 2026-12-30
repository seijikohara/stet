//! The file of a document.

use std::{
    fs,
    io::{self, Write as _},
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

use super::{
    body::{Body, LineEnding},
    edit::Replacement,
};
use crate::Error;

const BYTE_ORDER_MARK: &str = "\u{FEFF}";

/// The name of a temporary file starts with these characters. The folder index
/// must ignore the files.
pub const TEMPORARY_PREFIX: &str = ".stet-";

/// The permissions of a new file before the process applies its `umask`.
const NEW_FILE_MODE: u32 = 0o666;

/// The properties of a file that its text does not contain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    /// Whether the file starts with a byte order mark.
    pub has_byte_order_mark: bool,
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
        self.format.has_byte_order_mark == other.format.has_byte_order_mark
            && self.body == other.body
            || self.to_bytes() == other.to_bytes()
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

    /// Reads the bytes of a file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotUtf8`] when the bytes are not UTF-8.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, Error> {
        let mut text = String::from_utf8(bytes).map_err(|_| Error::NotUtf8)?;
        let has_byte_order_mark = text.starts_with(BYTE_ORDER_MARK);
        if has_byte_order_mark {
            text.drain(..BYTE_ORDER_MARK.len());
        }
        let body = Body::parse(text);
        Ok(Self {
            format: Format {
                has_byte_order_mark,
                line_ending: body.main_ending().unwrap_or_default(),
            },
            body,
        })
    }

    /// Returns the bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mark = if self.format.has_byte_order_mark {
            BYTE_ORDER_MARK
        } else {
            ""
        };
        [mark.as_bytes(), self.body.to_source().as_bytes()].concat()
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

    /// Reads a file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Read`] when the operating system cannot read the file, and
    /// [`Error::NotUtf8`] when the file is not UTF-8 text.
    pub fn read(path: &Path) -> Result<Self, Error> {
        let bytes = fs::read(path).map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?;
        Self::from_bytes(bytes)
    }

    /// Replaces a file in one step, and keeps its permissions and its extended
    /// attributes. A symbolic link stays a link.
    ///
    /// `expected` is the last version that the application read or wrote. The
    /// function creates the file when it does not exist.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChangedOnDisk`] when the file differs from `expected`, and
    /// [`Error::Write`] when the operating system cannot write the file.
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
            && fs::read(target).map_err(failed)? != expected.to_bytes()
        {
            return Err(Error::ChangedOnDisk(path.to_owned()));
        }
        self.replace_file(path, target).map_err(failed)
    }

    fn replace_file(&self, path: &Path, existing: Option<PathBuf>) -> io::Result<()> {
        let target = existing.as_deref().unwrap_or(path);
        let folder = target
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let temporary = tempfile::Builder::new()
            .prefix(TEMPORARY_PREFIX)
            .permissions(fs::Permissions::from_mode(NEW_FILE_MODE))
            .tempfile_in(folder)?;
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
        file.write_all(&self.to_bytes())?;
        file.sync_all()?;
        temporary.persist(target)?;
        Ok(())
    }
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
            assert_eq!(contents.to_bytes(), bytes.as_bytes(), "{bytes:?}");
        }
    }

    #[test]
    fn the_text_has_one_kind_of_line_break() {
        let contents = Contents::from_bytes("\u{FEFF}a\r\nb\r\n".into()).unwrap();
        assert_eq!(contents.text(), "a\nb\n");
        assert_eq!(contents.format.line_ending, LineEnding::CrLf);
        assert!(contents.format.has_byte_order_mark);
    }

    #[test]
    fn contents_are_equal_when_their_bytes_are_equal() {
        let read = |source: &str| Contents::from_bytes(source.into()).unwrap();
        let format = Format {
            has_byte_order_mark: false,
            line_ending: LineEnding::CrLf,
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
    fn refuses_other_encodings() {
        assert!(matches!(
            Contents::from_bytes(vec![0x82, 0xA0]),
            Err(Error::NotUtf8)
        ));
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
