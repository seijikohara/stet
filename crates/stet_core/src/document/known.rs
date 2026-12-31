//! The encoding of a file that has the same bytes as before.

use std::fmt::Write as _;

use sha2::{Digest as _, Sha256};

use super::encoding::{Encoding, Hint};

/// The number of bytes of SHA-256 in a fingerprint. Two different files do not get the same
/// 128 bits by accident, and the settings of the application stay small.
const DIGEST_LENGTH: usize = 16;

/// A short text that identifies the bytes of a file.
///
/// The value depends only on the bytes, so every version of the application gets the same
/// one. The default value belongs to no file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fingerprint(String);

impl Fingerprint {
    /// Returns the length of a file in decimal digits, and the start of its SHA-256 in
    /// hexadecimal digits.
    pub fn of(bytes: &[u8]) -> Self {
        let mut text = format!("{}-", bytes.len());
        for byte in &Sha256::digest(bytes)[..DIGEST_LENGTH] {
            // A write to a string has no error.
            let _ = write!(text, "{byte:02x}");
        }
        Self(text)
    }

    /// Returns the text, which [`Fingerprint::from`] accepts.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for Fingerprint {
    fn from(text: String) -> Self {
        Self(text)
    }
}

/// An encoding that the user selected, or that the application found or wrote.
///
/// The encoding is valid only for the bytes with the fingerprint. Another application can
/// write other bytes that the encoding also accepts, but with another meaning. For other
/// bytes, a Japanese encoding stays only without Japanese text, or it adds a question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownEncoding {
    /// The encoding.
    pub encoding: Encoding,
    /// The bytes of the file.
    pub fingerprint: Fingerprint,
}

impl KnownEncoding {
    /// Returns the encoding for a file with these bytes.
    pub fn new(encoding: Encoding, bytes: &[u8]) -> Self {
        Self {
            encoding,
            fingerprint: Fingerprint::of(bytes),
        }
    }

    /// Returns whether a file still has the same bytes.
    pub(crate) fn is_for(&self, bytes: &[u8]) -> bool {
        self.fingerprint == Fingerprint::of(bytes)
    }

    /// Returns the information about the encoding of a file with this fingerprint.
    pub(crate) fn hint(&self, fingerprint: &Fingerprint) -> Hint {
        if self.fingerprint == *fingerprint {
            Hint::Known(self.encoding)
        } else {
            Hint::Earlier(self.encoding)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_version_of_the_app_gets_the_same_fingerprint() {
        // The command `shasum -a 256` gives the same digits.
        for (bytes, text) in [
            (&b""[..], "0-e3b0c44298fc1c149afbf4c8996fb924"),
            (b"abc", "3-ba7816bf8f01cfea414140de5dae2223"),
        ] {
            assert_eq!(Fingerprint::of(bytes).as_str(), text);
            assert_eq!(Fingerprint::from(text.to_owned()), Fingerprint::of(bytes));
        }
    }

    #[test]
    fn the_default_value_belongs_to_no_file() {
        assert!(!KnownEncoding::default().is_for(b""));
        assert!(KnownEncoding::new(Encoding::EucJp, b"").is_for(b""));
    }
}
