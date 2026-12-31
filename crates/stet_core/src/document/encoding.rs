//! The encodings of a file.

use std::{borrow::Cow, ops::RangeInclusive};

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{EUC_JP, SHIFT_JIS, UTF_16BE, UTF_16LE};

use crate::Error;

const UTF_8_MARK: &[u8] = b"\xEF\xBB\xBF";
const UTF_16_LE_MARK: &[u8] = b"\xFF\xFE";
const UTF_16_BE_MARK: &[u8] = b"\xFE\xFF";
/// The mark of UTF-32 starts with the mark of UTF-16.
const UTF_32_LE_MARK: &[u8] = b"\xFF\xFE\0\0";

/// The encodings without a mark at the start of the file.
const JAPANESE: [Encoding; 2] = [Encoding::ShiftJis, Encoding::EucJp];

/// The full-width hiragana and katakana. A Japanese sentence contains some of them.
const KANA: RangeInclusive<char> = 'ぁ'..='ヶ';

/// The rule that turns the bytes of a file into characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-8, with or without a byte order mark.
    #[default]
    Utf8,
    /// UTF-16 with the low byte first. The file always has a byte order mark.
    Utf16Le,
    /// UTF-16 with the high byte first. The file always has a byte order mark.
    Utf16Be,
    /// Shift_JIS with the additions of Windows.
    ShiftJis,
    /// EUC-JP.
    EucJp,
}

/// The characters of a file, and the way to write them again.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Decoded {
    pub(super) text: String,
    pub(super) encoding: Encoding,
    pub(super) has_byte_order_mark: bool,
}

impl Encoding {
    /// Returns the name for the user.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::ShiftJis => "Shift_JIS",
            Self::EucJp => "EUC-JP",
        }
    }

    const fn mark(self) -> &'static [u8] {
        match self {
            Self::Utf8 => UTF_8_MARK,
            Self::Utf16Le => UTF_16_LE_MARK,
            Self::Utf16Be => UTF_16_BE_MARK,
            Self::ShiftJis | Self::EucJp => b"",
        }
    }

    /// Returns the bytes of a file, or the first character that the encoding does not
    /// have. A file in UTF-16 always gets its mark.
    pub(super) fn encode(self, text: &str, has_mark: bool) -> Result<Vec<u8>, char> {
        let has_mark = has_mark || matches!(self, Self::Utf16Le | Self::Utf16Be);
        let mut bytes = if has_mark { self.mark() } else { b"" }.to_vec();
        match self {
            Self::Utf8 => bytes.extend_from_slice(text.as_bytes()),
            Self::Utf16Le => bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes)),
            Self::Utf16Be => bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes)),
            Self::ShiftJis | Self::EucJp => {
                bytes.extend_from_slice(&self.encode_exactly(text).ok_or_else(|| {
                    let mut buffer = [0; 4];
                    text.chars()
                        .find(|sign| self.encode_exactly(sign.encode_utf8(&mut buffer)).is_none())
                        .unwrap_or(char::REPLACEMENT_CHARACTER)
                })?);
            }
        }
        Ok(bytes)
    }

    /// Returns the bytes in a Japanese encoding if they give the same text again. The
    /// encoders replace some signs with a similar one, such as `¥` with `\`.
    fn encode_exactly(self, text: &str) -> Option<Cow<'_, [u8]>> {
        let (bytes, _, has_unknown) = self.codec()?.encode(text);
        let is_same = !has_unknown && self.decode(&bytes)? == text;
        is_same.then_some(bytes)
    }

    /// Returns the text of bytes without a mark, or `None` when they are not valid.
    fn decode(self, bytes: &[u8]) -> Option<Cow<'_, str>> {
        self.codec()?
            .decode_without_bom_handling_and_without_replacement(bytes)
    }

    const fn codec(self) -> Option<&'static encoding_rs::Encoding> {
        match self {
            Self::Utf8 => None,
            Self::Utf16Le => Some(UTF_16LE),
            Self::Utf16Be => Some(UTF_16BE),
            Self::ShiftJis => Some(SHIFT_JIS),
            Self::EucJp => Some(EUC_JP),
        }
    }
}

/// Finds the encoding of a file, and returns its text.
///
/// `known` is the encoding that the user selected, or the one that the file had before. If
/// both Japanese encodings can read the bytes, `known` decides. Without it, the function
/// returns [`Error::UncertainEncoding`] with the more likely encoding first.
pub(super) fn decode(bytes: Vec<u8>, known: Option<Encoding>) -> Result<Decoded, Error> {
    let marked = |encoding: Encoding| {
        let text = encoding.decode(&bytes[encoding.mark().len()..]);
        text.map(|text| Decoded {
            text: text.into_owned(),
            encoding,
            has_byte_order_mark: true,
        })
        .ok_or(Error::UnknownEncoding)
    };
    if bytes.starts_with(UTF_32_LE_MARK) {
        return Err(Error::UnknownEncoding);
    }
    if bytes.starts_with(UTF_16_LE_MARK) {
        return marked(Encoding::Utf16Le);
    }
    if bytes.starts_with(UTF_16_BE_MARK) {
        return marked(Encoding::Utf16Be);
    }
    let known = known.filter(|known| JAPANESE.contains(known));
    let bytes = match String::from_utf8(bytes) {
        Ok(mut text) => {
            let has_byte_order_mark = text.as_bytes().starts_with(UTF_8_MARK);
            if has_byte_order_mark {
                text.drain(..UTF_8_MARK.len());
            }
            // The bytes of these characters are the same in all three encodings.
            let encoding = known.filter(|_| text.is_ascii()).unwrap_or_default();
            return Ok(Decoded {
                text,
                encoding,
                has_byte_order_mark,
            });
        }
        Err(error) => error.into_bytes(),
    };
    let (encoding, text) = japanese(&bytes, known)?;
    Ok(Decoded {
        text,
        encoding,
        has_byte_order_mark: false,
    })
}

/// Finds the Japanese encoding of a file. The bytes alone decide only if one encoding can
/// read them.
fn japanese(bytes: &[u8], known: Option<Encoding>) -> Result<(Encoding, String), Error> {
    let mut texts = JAPANESE
        .into_iter()
        .filter_map(|encoding| {
            let text = encoding.decode(bytes)?;
            // A binary file can also have valid bytes. A save must not change the bytes of
            // the text that the user does not edit.
            let is_text = !text.contains('\0')
                && encoding
                    .encode_exactly(&text)
                    .is_some_and(|copy| *copy == *bytes);
            is_text.then(|| (encoding, text.into_owned()))
        })
        .collect::<Vec<_>>();
    let has_kana = |text: &str| text.contains(|sign| KANA.contains(&sign));
    let known = texts
        .iter()
        .position(|(encoding, _)| Some(*encoding) == known);
    let found = known.or_else(|| match texts.as_slice() {
        [(encoding, text)] => {
            // Other encodings, such as the ones for Chinese and Korean, share the valid
            // bytes.
            let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
            detector.feed(bytes, true);
            let guess = detector.guess(None, Utf8Detection::Deny);
            let is_certain = *encoding == Encoding::ShiftJis && has_kana(text)
                || encoding.codec() == Some(guess);
            is_certain.then_some(0)
        }
        _ => None,
    });
    if let Some(index) = found {
        return Ok(texts.swap_remove(index));
    }
    if texts.is_empty() {
        return Err(Error::UnknownEncoding);
    }
    // The half-width katakana of Shift_JIS are full-width characters in EUC-JP. A Japanese
    // sentence contains kana, so the version with kana is the first choice.
    if let [_, (Encoding::EucJp, text)] = texts.as_slice()
        && has_kana(text)
    {
        texts.reverse();
    }
    Err(Error::UncertainEncoding(
        texts.into_iter().map(|(encoding, _)| encoding).collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(text: &str, encoding: Encoding) -> Vec<u8> {
        encoding.encode(text, false).unwrap()
    }

    /// Returns the encoding of a file, and checks its text.
    fn found(text: &str, encoding: Encoding) -> Result<Encoding, Error> {
        let decoded = decode(encoded(text, encoding), None)?;
        assert_eq!(decoded.text, text);
        Ok(decoded.encoding)
    }

    #[test]
    fn finds_the_japanese_encodings() {
        for text in [
            "# メモ\n",
            "日本",
            "表示と\r\n入力。\r\n",
            "# 議事録\n\n次回は①を確認します。\n",
            "髙橋さん: 50~60%\n",
        ] {
            for encoding in JAPANESE {
                let result = found(text, encoding).unwrap();
                assert_eq!(result, encoding, "{text}");
            }
        }
    }

    #[test]
    fn a_mark_decides_the_encoding() {
        for encoding in [Encoding::Utf16Le, Encoding::Utf16Be] {
            for text in ["", "a", "日本語\r\n😀"] {
                let bytes = encoded(text, encoding);
                assert!(bytes.starts_with(encoding.mark()));
                let decoded = decode(bytes.clone(), Some(Encoding::ShiftJis)).unwrap();
                assert_eq!((decoded.text.as_str(), decoded.encoding), (text, encoding));
                assert_eq!(encoding.encode(&decoded.text, true), Ok(bytes));
            }
        }
        let bytes = Encoding::Utf8.encode("é", true).unwrap();
        assert_eq!(bytes, b"\xEF\xBB\xBF\xC3\xA9");
        let decoded = decode(bytes, None).unwrap();
        assert!(decoded.has_byte_order_mark);
        assert_eq!(decoded.text, "é");
    }

    #[test]
    fn the_user_decides_when_the_bytes_do_not() {
        // The first text is `あ` in EUC-JP, or `､｢` in Shift_JIS.
        let bytes = encoded("あ", Encoding::EucJp);
        let Err(Error::UncertainEncoding(choices)) = decode(bytes.clone(), None) else {
            panic!("the bytes have two meanings");
        };
        assert_eq!(choices, [Encoding::EucJp, Encoding::ShiftJis]);
        for (known, text) in [(Encoding::EucJp, "あ"), (Encoding::ShiftJis, "､｢")] {
            let decoded = decode(bytes.clone(), Some(known)).unwrap();
            assert_eq!((decoded.text.as_str(), decoded.encoding), (text, known));
        }
        // A text in Chinese or Korean can have valid bytes.
        for bytes in [
            encoding_rs::GBK.encode("你好").0,
            encoding_rs::EUC_KR.encode("한국어 문서입니다.").0,
        ] {
            let result = decode(bytes.into_owned(), None);
            assert!(matches!(result, Err(Error::UncertainEncoding(_))));
        }
    }

    #[test]
    fn text_in_two_encodings_needs_the_user() {
        // In EUC-JP, the half-width katakana of Shift_JIS are other characters.
        for (text, choices) in [
            ("job ｶﾀｶﾅ､ｶﾀｶﾅ｡", [Encoding::EucJp, Encoding::ShiftJis]),
            ("･ｱｲｳ\n･ｶｷｸ\n", [Encoding::EucJp, Encoding::ShiftJis]),
            // The characters in EUC-JP are only kanji.
            ("ｱｲｳｴ", [Encoding::ShiftJis, Encoding::EucJp]),
        ] {
            let bytes = encoded(text, Encoding::ShiftJis);
            let Err(Error::UncertainEncoding(found)) = decode(bytes.clone(), None) else {
                panic!("the bytes have two meanings: {text}");
            };
            assert_eq!(found, choices, "{text}");
            let decoded = decode(bytes, Some(Encoding::ShiftJis)).unwrap();
            assert_eq!(
                (decoded.text.as_str(), decoded.encoding),
                (text, Encoding::ShiftJis)
            );
        }
    }

    #[test]
    fn the_known_encoding_stays_without_japanese_text() {
        let decoded = decode(b"abc".to_vec(), Some(Encoding::EucJp)).unwrap();
        assert_eq!(decoded.encoding, Encoding::EucJp);
        // Another application converted the file.
        let decoded = decode("日本".into(), Some(Encoding::EucJp)).unwrap();
        assert_eq!(decoded.encoding, Encoding::Utf8);
        let bytes = encoded("日本です。", Encoding::ShiftJis);
        let decoded = decode(bytes, Some(Encoding::EucJp)).unwrap();
        assert_eq!(decoded.encoding, Encoding::ShiftJis);
    }

    #[test]
    fn refuses_files_that_a_save_would_change() {
        for bytes in [
            // French in Windows-1252.
            &b"Le caf\xE9 est ferm\xE9."[..],
            // A binary file with valid bytes.
            b"\x82\xA0\0",
            // Half of a character, half of a pair, and UTF-32.
            b"\xFF\xFEa",
            b"\xFF\xFE\x3D\xD8",
            b"\xFF\xFE\0\0a\0\0\0",
            // The sign `≒` of NEC. The encoder writes the bytes 81 E0.
            b"\x82\xA0\x87\x90",
        ] {
            let result = decode(bytes.to_vec(), None);
            assert!(matches!(result, Err(Error::UnknownEncoding)), "{bytes:?}");
        }
    }

    #[test]
    fn names_the_character_that_the_encoding_does_not_have() {
        for encoding in JAPANESE {
            assert_eq!(encoding.encode("日本 😀", false), Err('😀'));
            // The encoders would replace the signs with `\` and `－`.
            assert_eq!(encoding.encode("¥100", false), Err('¥'));
            assert_eq!(encoding.encode("日−本", false), Err('−'));
        }
    }
}
