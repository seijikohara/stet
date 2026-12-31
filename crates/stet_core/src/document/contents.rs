//! The file of a document.

use std::{
    fs,
    io::{self, Write as _},
    os::unix::fs::PermissionsExt as _,
    path::Path,
    process::{Command, Stdio},
};

use tempfile::TempPath;

use super::{
    body::{Body, LineEnding},
    edit::Replacement,
    encoding::{self, Encoding, Hint},
    flush::flush,
    known::{Fingerprint, KnownEncoding},
};
use crate::Error;

/// The name of a temporary file starts with these characters. The folder index
/// must ignore the files.
pub const TEMPORARY_PREFIX: &str = ".stet-";

/// The permissions of a new file before the process applies its `umask`.
const NEW_FILE_MODE: u32 = 0o666;

/// The number of bytes in UTF-8 at the start of a long text that can show its encoding. The
/// bytes contain about 5,000 Japanese characters.
const SAMPLE_LENGTH: usize = 16 * 1024;

/// The reason for a save that stopped before it replaced the file.
const CHANGED_DURING_SAVE: &str = "another application changed the file";

/// The commands of macOS that remove the locks and the access control list of a file.
const UNLOCK: [(&str, &str); 2] = [
    ("/usr/bin/chflags", "nouchg,nouappnd"),
    ("/bin/chmod", "-N"),
];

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
        Self::decode(bytes, Hint::None)
    }

    /// Finds the encoding of the bytes as [`Contents::from_bytes`] does, with the help of
    /// `hint`.
    pub(crate) fn decode(bytes: Vec<u8>, hint: Hint) -> Result<Self, Error> {
        let decoded = encoding::decode(bytes, hint)?;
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

    /// Reads a file. The function uses `known` when the bytes can have several encodings. If
    /// another application can have changed the file, call [`Contents::read_known`] instead.
    ///
    /// # Errors
    ///
    /// The errors are the same as for [`Contents::read`].
    pub fn read_as(path: &Path, known: Option<Encoding>) -> Result<Self, Error> {
        Self::decode(read_bytes(path)?, known.map_or(Hint::None, Hint::Known))
    }

    /// Reads a file. `known` decides the encoding when the file still has the same bytes. A
    /// file with only ASCII characters also keeps the Japanese encoding of `known`. Returns the
    /// contents, and their encoding for the next call.
    ///
    /// # Errors
    ///
    /// The errors are the same as for [`Contents::read`]. The function also returns
    /// [`Error::UncertainEncoding`] when another application changed the file, and the new
    /// bytes are valid in UTF-8 and in the Japanese encoding of `known`.
    pub fn read_known(
        path: &Path,
        known: Option<&KnownEncoding>,
    ) -> Result<(Self, KnownEncoding), Error> {
        let bytes = read_bytes(path)?;
        let fingerprint = Fingerprint::of(&bytes);
        let hint = known.map_or(Hint::None, |known| known.hint(&fingerprint));
        let contents = Self::decode(bytes, hint)?;
        let encoding = contents.format.encoding;
        let known = KnownEncoding {
            encoding,
            fingerprint,
        };
        Ok((contents, known))
    }

    /// Returns the encoding for a file with these contents.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Unencodable`] when the encoding does not have a character, so no
    /// file can have the contents.
    pub fn known_encoding(&self, path: &Path) -> Result<KnownEncoding, Error> {
        let bytes = self.bytes_for(path)?;
        Ok(KnownEncoding::new(self.format.encoding, &bytes))
    }

    /// Returns whether [`Contents::read`] would not find the encoding of a file with these
    /// contents. The application then has to remember [`Contents::known_encoding`].
    pub fn hides_encoding(&self) -> bool {
        // The bytes of these characters are the same in all encodings without a mark.
        !self.text().is_ascii() && !self.start_shows_encoding() && !self.shows_encoding()
    }

    /// Returns whether [`Contents::read`] would find the encoding, or whether no file can have
    /// the contents.
    fn shows_encoding(&self) -> bool {
        let Ok(bytes) = self.to_bytes() else {
            return true;
        };
        let found = Self::from_bytes(bytes);
        found.is_ok_and(|found| found.format.encoding == self.format.encoding)
    }

    /// Returns whether the first lines of a long Japanese text show the encoding of all its
    /// bytes. The analysis of 14 MB needs more than one second, and the end of the application
    /// waits for it.
    ///
    /// Bytes that another encoding cannot read in the first lines also prevent the other
    /// encoding for the complete file. The sample ends with a line, because no character
    /// contains the byte of a line break. The first lines alone also decide whether the text can
    /// be Chinese or Korean. If the complete file gives another answer, the user has to select
    /// the encoding.
    fn start_shows_encoding(&self) -> bool {
        let text = self.text();
        if !self.format.encoding.is_japanese() || text.len() <= SAMPLE_LENGTH {
            return false;
        }
        let sample = &text[..text.floor_char_boundary(SAMPLE_LENGTH)];
        // A file with a null character is not a text file.
        let end = sample.rfind('\n').filter(|_| !text.contains('\0'));
        end.is_some_and(|end| {
            let sample = Self::new(&sample[..=end], self.format);
            !sample.text().is_ascii() && sample.shows_encoding()
        })
    }

    /// Replaces a file in one step, and keeps its permissions and its extended
    /// attributes. A symbolic link stays a link.
    ///
    /// `expected` is the last version that the application read or wrote. The
    /// function creates the file when it does not exist.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChangedOnDisk`] when the file differs from `expected` before the
    /// function writes, or directly before it replaces the file. Returns
    /// [`Error::Unencodable`] when the encoding does not have a character, and
    /// [`Error::Write`] when the operating system cannot write the file. The file stays as
    /// it was. The error is [`Error::Leftover`] when the function also cannot delete its
    /// temporary file.
    pub fn write(&self, path: &Path, expected: Option<&Self>) -> Result<(), Error> {
        self.write_with(path, expected, fill)
    }

    /// Replaces a file as [`Contents::write`] does. `fill` writes the temporary file.
    fn write_with(
        &self,
        path: &Path,
        expected: Option<&Self>,
        fill: impl FnOnce(&Path, &[u8], Option<&Path>) -> io::Result<()>,
    ) -> Result<(), Error> {
        let failed = |source| Error::Write {
            path: path.to_owned(),
            source,
        };
        let target = match fs::canonicalize(path) {
            Ok(target) => Some(target),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(failed(error)),
        };
        let destination = target.as_deref().unwrap_or(path);
        let expected = expected.map(|expected| expected.bytes_for(path));
        let expected = expected.transpose()?;
        let is_changed = || {
            let Some(expected) = &expected else {
                return Ok(false);
            };
            match fs::read(destination) {
                Ok(bytes) => Ok(bytes != *expected),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(target.is_some()),
                Err(error) => Err(error),
            }
        };
        if is_changed().map_err(failed)? {
            return Err(Error::ChangedOnDisk(path.to_owned()));
        }
        let bytes = self.bytes_for(path)?;
        if let Some(target) = &target {
            check_writable(target).map_err(failed)?;
        }
        let temporary = temporary_file(destination).map_err(failed)?;
        // Another application can write the file while the disk stores the new bytes.
        let filled = fill(&temporary, &bytes, target.as_deref());
        let (source, temporary) = match filled.and_then(|()| is_changed()) {
            Ok(false) => match temporary.persist(destination) {
                Ok(()) => return Ok(()),
                Err(error) => (error.error, error.path),
            },
            Ok(true) => {
                let source = io::Error::other(CHANGED_DURING_SAVE);
                return Err(match clean_up(path, source, temporary) {
                    Error::Write { path, .. } => Error::ChangedOnDisk(path),
                    error => error,
                });
            }
            Err(source) => (source, temporary),
        };
        Err(clean_up(path, source, temporary))
    }

    /// Returns [`Error::Write`] when the user may not write a file, or may not create a
    /// file in its folder. The function does not change the file.
    pub(crate) fn check_access(path: &Path) -> Result<(), Error> {
        let create = || {
            let target = fs::canonicalize(path)?;
            check_writable(&target)?;
            temporary_file(&target)
        };
        let temporary = create().map_err(|source| Error::Write {
            path: path.to_owned(),
            source,
        })?;
        let name = temporary.to_path_buf();
        delete(temporary).map_err(|source| Error::Leftover {
            path: path.to_owned(),
            source,
            temporary: name,
        })
    }
}

/// Reads the bytes of a file.
pub(crate) fn read_bytes(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|source| Error::Read {
        path: path.to_owned(),
        source,
    })
}

/// Returns an error when the user may not write a file. A locked file must not get a
/// temporary copy, because the copy has the same lock.
fn check_writable(target: &Path) -> io::Result<()> {
    fs::OpenOptions::new().write(true).open(target).map(drop)
}

/// Creates an empty file next to `target`.
fn temporary_file(target: &Path) -> io::Result<TempPath> {
    let folder = target
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    tempfile::Builder::new()
        .prefix(TEMPORARY_PREFIX)
        .permissions(fs::Permissions::from_mode(NEW_FILE_MODE))
        .tempfile_in(folder)
        .map(tempfile::NamedTempFile::into_temp_path)
}

/// Writes the new bytes into the temporary file. The file gets the properties of
/// `existing`.
fn fill(temporary: &Path, bytes: &[u8], existing: Option<&Path>) -> io::Result<()> {
    if let Some(existing) = existing {
        // On macOS, the copy includes the permissions, the extended
        // attributes, the locks, and the access control list.
        fs::copy(existing, temporary)?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(temporary)?;
    file.write_all(bytes)?;
    flush(&file)
}

/// Deletes the temporary file of a failed save, and returns the error of the save.
fn clean_up(path: &Path, source: io::Error, temporary: TempPath) -> Error {
    let path = path.to_owned();
    let name = temporary.to_path_buf();
    match delete(temporary) {
        Ok(()) => Error::Write { path, source },
        Err(_) => Error::Leftover {
            path,
            source,
            temporary: name,
        },
    }
}

/// Deletes a temporary file. The access control list of the original file, or of the
/// folder, can prevent the first attempt.
fn delete(temporary: TempPath) -> io::Result<()> {
    let path = temporary.to_path_buf();
    if temporary.close().is_ok() {
        return Ok(());
    }
    for (program, change) in UNLOCK {
        // The second attempt shows whether the commands had an effect.
        let _ = Command::new(program)
            .arg(change)
            .arg(&path)
            .stderr(Stdio::null())
            .status();
    }
    fs::remove_file(path)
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
    fn a_change_during_the_save_stays() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        let (base, ours) = (contents("base"), contents("ours"));
        let names = || {
            let files = fs::read_dir(folder.path()).unwrap();
            files
                .map(|file| file.unwrap().file_name())
                .collect::<Vec<_>>()
        };
        // Another application writes the file, or it creates the file.
        for exists in [true, false] {
            if exists {
                fs::write(&path, "base").unwrap();
            }
            let result = ours.write_with(&path, Some(&base), |temporary, bytes, target| {
                fill(temporary, bytes, target)?;
                fs::write(&path, "theirs")
            });
            assert!(matches!(result, Err(Error::ChangedOnDisk(_))), "{exists}");
            assert_eq!(fs::read(&path).unwrap(), b"theirs");
            assert_eq!(names(), ["a.md"]);
            fs::remove_file(&path).unwrap();
        }
        // Another application deletes the file.
        fs::write(&path, "base").unwrap();
        let result = ours.write_with(&path, Some(&base), |temporary, bytes, target| {
            fill(temporary, bytes, target)?;
            fs::remove_file(&path)
        });
        assert!(matches!(result, Err(Error::ChangedOnDisk(_))));
        assert!(names().is_empty());
        // Without another application, the save is complete.
        ours.write_with(&path, Some(&base), fill).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"ours");
        // Without an expected text, the user agreed to replace the file.
        let result = base.write_with(&path, None, |temporary, bytes, target| {
            fill(temporary, bytes, target)?;
            fs::write(&path, "theirs")
        });
        result.unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"base");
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

    /// Runs a program of macOS that changes the protection of a file.
    fn protect(program: &str, change: &[&str], path: &Path) {
        let status = Command::new(program).args(change).arg(path).status();
        assert!(status.unwrap().success(), "{change:?}");
    }

    #[test]
    fn the_first_lines_show_the_encoding_of_a_long_text() {
        let long = |line: &str| line.repeat(SAMPLE_LENGTH / line.len() + 1);
        // The last value is whether the first lines are sufficient.
        let texts = [
            ("これはメモです。\n", "", true),
            ("次回の会議では、議事録と予算を確認します。\n", "ｱｲｳｴ", true),
            (
                "# 会議の job\n\n内容と予算の配分を確認します。\n",
                "Ａ",
                true,
            ),
            // The analysis reads the complete text.
            ("A job.\n", "他", false),
            ("A job.\n", "これはメモです。", false),
            ("これはメモです。", "", false),
            ("これはメモです。\n", "\0", false),
            ("ｱｲｳｴ\n", "", false),
            ("ｱｲｳｴ\n", "これはメモです。", false),
        ];
        for (encoding, line_ending) in [
            (Encoding::ShiftJis, LineEnding::Lf),
            (Encoding::EucJp, LineEnding::CrLf),
        ] {
            for (line, end, is_sufficient) in texts {
                let format = Format {
                    encoding,
                    line_ending,
                };
                let contents = Contents::new(long(line) + end, format);
                let shows_encoding = contents.shows_encoding();
                assert_eq!(contents.hides_encoding(), !shows_encoding, "{line}{end}");
                let is_found = contents.start_shows_encoding();
                assert_eq!(is_found, is_sufficient, "{encoding:?}: {line}{end}");
            }
        }
        let format = Format {
            encoding: Encoding::EucJp,
            ..Format::default()
        };
        assert!(!Contents::new("これはメモです。\n", format).start_shows_encoding());
        let utf_8 = Contents::new(long("これはメモです。\n"), Format::default());
        assert!(!utf_8.start_shows_encoding() && !utf_8.hides_encoding());
    }

    #[test]
    fn a_failed_save_leaves_no_file_beside_a_protected_file() {
        const LIST: &str = "/bin/chmod";
        const FLAGS: &str = "/usr/bin/chflags";
        for (program, change, is_folder) in [
            (FLAGS, &["uchg"][..], false),
            (FLAGS, &["uappnd"], false),
            (LIST, &["+a", "everyone deny delete"], false),
            (LIST, &["+a", "everyone deny write"], false),
            // The files of the folder get the list of the folder.
            (LIST, &["+a", "everyone deny delete,file_inherit"], true),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("a.md");
            fs::write(&path, "old").unwrap();
            let protected = if is_folder { folder.path() } else { &path };
            protect(program, change, protected);
            let result = contents("new").write(&path, None);
            let names: Vec<_> = fs::read_dir(folder.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            // The end of the test deletes the folder.
            for name in &names {
                protect(FLAGS, &["nouchg,nouappnd"], &folder.path().join(name));
                protect(LIST, &["-N"], &folder.path().join(name));
            }
            protect(LIST, &["-N"], folder.path());
            assert!(matches!(result, Err(Error::Write { .. })), "{change:?}");
            assert_eq!(names, ["a.md"], "{change:?}");
            assert_eq!(fs::read(&path).unwrap(), b"old", "{change:?}");
        }
    }

    #[test]
    fn the_error_names_a_file_that_stays() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.md");
        let temporary = temporary_file(&path).unwrap();
        let name = temporary.to_path_buf();
        let mode = |mode| fs::set_permissions(folder.path(), fs::Permissions::from_mode(mode));
        mode(0o555).unwrap();
        let error = clean_up(&path, io::ErrorKind::PermissionDenied.into(), temporary);
        mode(0o755).unwrap();
        assert!(name.exists());
        assert_eq!(
            error.to_string(),
            format!(
                "Stet cannot save {}: permission denied. Stet also cannot delete its temporary \
                 file {}. Check the permissions of the folder, and delete the temporary file",
                path.display(),
                name.display()
            )
        );
    }
}
