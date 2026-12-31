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

/// The last character with two bytes in UTF-8. Two characters of Shift_JIS or EUC-JP can
/// have the same bytes as one of these characters. Japanese text in UTF-8 has at
/// least three bytes for each character.
const LAST_WITH_TWO_BYTES: char = '\u{07FF}';

/// Rare letters, the phonetic alphabet, and combining marks. Many kanji of EUC-JP have the
/// same bytes. The accents of the common languages of Europe are before the range.
const RARE_LETTERS: RangeInclusive<char> = '\u{0180}'..='\u{036F}';

/// Two characters of Unicode for one character of JIS. The input methods and the keyboards
/// of macOS write the first one. Shift_JIS and EUC-JP have only the second one.
const SAME_SIGNS: [(char, char); 7] = [
    ('\u{301C}', '\u{FF5E}'), // 〜 ～
    ('\u{2014}', '\u{2015}'), // — ―
    ('\u{2016}', '\u{2225}'), // ‖ ∥
    ('\u{2212}', '\u{FF0D}'), // − －
    ('\u{00A2}', '\u{FFE0}'), // ¢ ￠
    ('\u{00A3}', '\u{FFE1}'), // £ ￡
    ('\u{00AC}', '\u{FFE2}'), // ¬ ￢
];

/// The rule that turns the bytes of a file into characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-8 without a byte order mark.
    #[default]
    Utf8,
    /// UTF-8 with a byte order mark at the start of the file.
    Utf8WithMark,
    /// UTF-16 with the low byte first. The file always has a byte order mark.
    Utf16Le,
    /// UTF-16 with the high byte first. The file always has a byte order mark.
    Utf16Be,
    /// Shift_JIS with the additions of Windows.
    ShiftJis,
    /// EUC-JP.
    EucJp,
}

/// The information of the application about the encoding of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Hint {
    /// The application has no information.
    #[default]
    None,
    /// The encoding belongs to the same bytes.
    Known(Encoding),
    /// The file had the encoding before another application changed the bytes.
    Earlier(Encoding),
}

/// The characters of a file, and the way to write them again.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Decoded {
    pub(super) text: String,
    pub(super) encoding: Encoding,
}

impl Encoding {
    /// Returns the name for the user.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8WithMark => "UTF-8 with BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::ShiftJis => "Shift_JIS",
            Self::EucJp => "EUC-JP",
        }
    }

    /// Returns the byte order mark, which only the encodings of Unicode have.
    const fn mark(self) -> &'static [u8] {
        match self {
            Self::Utf8WithMark => UTF_8_MARK,
            Self::Utf16Le => UTF_16_LE_MARK,
            Self::Utf16Be => UTF_16_BE_MARK,
            Self::Utf8 | Self::ShiftJis | Self::EucJp => b"",
        }
    }

    /// Returns whether the encoding has only the characters of JIS.
    pub(crate) fn is_japanese(self) -> bool {
        JAPANESE.contains(&self)
    }

    /// Returns the text with the signs that the encoding has for the same characters of
    /// JIS. The new signs have the same length in UTF-16, and at least the same length in
    /// UTF-8.
    pub(crate) fn adapt(self, text: &str) -> Cow<'_, str> {
        let other = |sign: char| {
            let mut signs = SAME_SIGNS.iter();
            signs.find_map(|(from, to)| (*from == sign).then_some(*to))
        };
        if self.is_japanese() && text.contains(|sign| other(sign).is_some()) {
            text.chars()
                .map(|sign| other(sign).unwrap_or(sign))
                .collect()
        } else {
            Cow::Borrowed(text)
        }
    }

    /// Returns the bytes of a file, or the first character that the encoding does not
    /// have.
    pub(super) fn encode(self, text: &str) -> Result<Vec<u8>, char> {
        let mut bytes = self.mark().to_vec();
        match self {
            Self::Utf8 | Self::Utf8WithMark => bytes.extend_from_slice(text.as_bytes()),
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
            Self::Utf8 | Self::Utf8WithMark => None,
            Self::Utf16Le => Some(UTF_16LE),
            Self::Utf16Be => Some(UTF_16BE),
            Self::ShiftJis => Some(SHIFT_JIS),
            Self::EucJp => Some(EUC_JP),
        }
    }
}

impl Hint {
    /// Returns the encoding if it belongs to the bytes.
    const fn known(self) -> Option<Encoding> {
        match self {
            Self::Known(encoding) => Some(encoding),
            Self::None | Self::Earlier(_) => None,
        }
    }

    /// Returns the encoding if the bytes changed after it.
    const fn earlier(self) -> Option<Encoding> {
        match self {
            Self::Earlier(encoding) => Some(encoding),
            Self::None | Self::Known(_) => None,
        }
    }

    /// Returns the encoding if it is Japanese, also if the bytes changed after it.
    fn japanese(self) -> Option<Encoding> {
        let encoding = self.known().or(self.earlier());
        encoding.filter(|encoding| encoding.is_japanese())
    }
}

/// Finds the encoding of a file, and returns its text.
///
/// If several encodings can read the bytes, [`Hint::Known`] decides. Without it, or if its
/// encoding needs a mark that the bytes do not have, the function returns
/// [`Error::UncertainEncoding`] with the more likely encoding first.
///
/// [`Hint::Earlier`] does not decide. The hint adds a question about a short text that is
/// valid in UTF-8 and in the earlier encoding, because the file can still have the earlier
/// one.
///
/// A file with only ASCII characters keeps the Japanese encoding of both hints. Another
/// application can empty the file before it writes the next text in the same encoding.
pub(super) fn decode(bytes: Vec<u8>, hint: Hint) -> Result<Decoded, Error> {
    let marked = |encoding: Encoding| {
        let text = encoding.decode(&bytes[encoding.mark().len()..]);
        text.map(|text| Decoded {
            text: text.into_owned(),
            encoding,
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
    match String::from_utf8(bytes) {
        Ok(mut text) if text.as_bytes().starts_with(UTF_8_MARK) => {
            text.drain(..UTF_8_MARK.len());
            Ok(Decoded {
                text,
                encoding: Encoding::Utf8WithMark,
            })
        }
        Ok(text) => utf_8(text, hint),
        Err(error) => japanese(error.as_bytes(), hint),
    }
}

/// Finds the encoding of a file without a mark that is valid in UTF-8.
fn utf_8(text: String, hint: Hint) -> Result<Decoded, Error> {
    let known = hint.known();
    if text.is_ascii() {
        // The bytes of these characters are the same in all three encodings.
        let encoding = hint.japanese().unwrap_or_default();
        return Ok(Decoded { text, encoding });
    }
    // A file in one of the other encodings starts with a mark.
    let is_utf_8 = known == Some(Encoding::Utf8);
    if !is_utf_8 && text.chars().all(|sign| sign <= LAST_WITH_TWO_BYTES) {
        let mut readings = readings(text.as_bytes());
        if let Some(index) = position(&readings, known) {
            return Ok(readings.swap_remove(index));
        }
        let earlier = position(&readings, hint.earlier());
        if let Some(index) = earlier {
            readings[..=index].rotate_right(1);
        }
        let has_rare_letters = || text.contains(|sign| RARE_LETTERS.contains(&sign));
        if earlier.is_some() || !readings.is_empty() && has_rare_letters() {
            return Err(uncertain(&readings, Some(Encoding::Utf8)));
        }
    }
    Ok(Decoded {
        text,
        encoding: Encoding::Utf8,
    })
}

/// Finds the Japanese encoding of a file. The bytes alone decide only if one encoding can
/// read them.
fn japanese(bytes: &[u8], hint: Hint) -> Result<Decoded, Error> {
    let mut readings = readings(bytes);
    let found = position(&readings, hint.known()).or_else(|| match readings.as_slice() {
        [Decoded { text, encoding }] => {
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
        return Ok(readings.swap_remove(index));
    }
    if readings.is_empty() {
        return Err(Error::UnknownEncoding);
    }
    Err(uncertain(&readings, None))
}

/// Returns the texts of the bytes in the Japanese encodings that can read them. The more
/// likely text is first.
fn readings(bytes: &[u8]) -> Vec<Decoded> {
    let mut readings = JAPANESE
        .into_iter()
        .filter_map(|encoding| {
            let text = encoding.decode(bytes)?;
            // A binary file can also have valid bytes. A save must not change the bytes of
            // the text that the user does not edit.
            let is_text = !text.contains('\0')
                && encoding
                    .encode_exactly(&text)
                    .is_some_and(|copy| *copy == *bytes);
            is_text.then(|| Decoded {
                text: text.into_owned(),
                encoding,
            })
        })
        .collect::<Vec<_>>();
    // The half-width katakana of Shift_JIS are full-width characters in EUC-JP. A Japanese
    // sentence contains kana, so the version with kana is the first choice.
    if let [_, last] = readings.as_slice()
        && last.encoding == Encoding::EucJp
        && has_kana(&last.text)
    {
        readings.reverse();
    }
    readings
}

fn position(readings: &[Decoded], known: Option<Encoding>) -> Option<usize> {
    let mut encodings = readings.iter().map(|reading| reading.encoding);
    encodings.position(|encoding| Some(encoding) == known)
}

fn has_kana(text: &str) -> bool {
    text.contains(|sign| KANA.contains(&sign))
}

/// Returns the error with the encodings that the user can select.
fn uncertain(readings: &[Decoded], last: Option<Encoding>) -> Error {
    let encodings = readings.iter().map(|reading| reading.encoding);
    Error::UncertainEncoding(encodings.chain(last).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(text: &str, encoding: Encoding) -> Vec<u8> {
        encoding.encode(text).unwrap()
    }

    /// Returns the encoding of a file, and checks its text.
    fn found(text: &str, encoding: Encoding) -> Result<Encoding, Error> {
        let decoded = decode(encoded(text, encoding), Hint::None)?;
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
                let decoded = decode(bytes.clone(), Hint::Known(Encoding::ShiftJis)).unwrap();
                assert_eq!((decoded.text.as_str(), decoded.encoding), (text, encoding));
                assert_eq!(encoding.encode(&decoded.text), Ok(bytes));
            }
        }
        // The text without other characters than ASCII has the same bytes in Shift_JIS.
        for (text, bytes) in [
            ("é", &b"\xEF\xBB\xBF\xC3\xA9"[..]),
            ("a", b"\xEF\xBB\xBFa"),
            ("", b"\xEF\xBB\xBF"),
        ] {
            for hint in [
                Hint::None,
                Hint::Known(Encoding::ShiftJis),
                Hint::Known(Encoding::EucJp),
                Hint::Earlier(Encoding::EucJp),
            ] {
                let decoded = decode(bytes.to_vec(), hint).unwrap();
                assert_eq!(decoded.encoding, Encoding::Utf8WithMark);
                assert_eq!(decoded.text, text);
                assert_eq!(decoded.encoding.encode(text).unwrap(), bytes);
            }
        }
    }

    #[test]
    fn the_user_decides_when_the_bytes_do_not() {
        // The first text is `あ` in EUC-JP, or `､｢` in Shift_JIS.
        let bytes = encoded("あ", Encoding::EucJp);
        let Err(Error::UncertainEncoding(choices)) = decode(bytes.clone(), Hint::None) else {
            panic!("the bytes have two meanings");
        };
        assert_eq!(choices, [Encoding::EucJp, Encoding::ShiftJis]);
        for (known, text) in [(Encoding::EucJp, "あ"), (Encoding::ShiftJis, "､｢")] {
            let decoded = decode(bytes.clone(), Hint::Known(known)).unwrap();
            assert_eq!((decoded.text.as_str(), decoded.encoding), (text, known));
        }
        // A text in Chinese or Korean can have valid bytes.
        for bytes in [
            encoding_rs::GBK.encode("你好").0,
            encoding_rs::EUC_KR.encode("한국어 문서입니다.").0,
        ] {
            let result = decode(bytes.into_owned(), Hint::None);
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
            let Err(Error::UncertainEncoding(found)) = decode(bytes.clone(), Hint::None) else {
                panic!("the bytes have two meanings: {text}");
            };
            assert_eq!(found, choices, "{text}");
            let decoded = decode(bytes, Hint::Known(Encoding::ShiftJis)).unwrap();
            assert_eq!(
                (decoded.text.as_str(), decoded.encoding),
                (text, Encoding::ShiftJis)
            );
        }
    }

    #[test]
    fn short_japanese_text_is_not_a_rare_letter_of_utf_8() {
        for (text, encoding, other) in [
            ("job: 店名", Encoding::EucJp, "job: \u{179}\u{33E}"),
            ("有", Encoding::EucJp, "\u{36D}"),
            ("無", Encoding::EucJp, "\u{335}"),
            ("年", Encoding::EucJp, "\u{1EF}"),
            ("ﾈｺ", Encoding::ShiftJis, "\u{23A}"),
        ] {
            let bytes = encoded(text, encoding);
            let Err(Error::UncertainEncoding(choices)) = decode(bytes.clone(), Hint::None) else {
                panic!("the bytes have several meanings: {text}");
            };
            assert_eq!(
                choices,
                [Encoding::ShiftJis, Encoding::EucJp, Encoding::Utf8]
            );
            for (known, text) in [(encoding, text), (Encoding::Utf8, other)] {
                let decoded = decode(bytes.clone(), Hint::Known(known)).unwrap();
                assert_eq!((decoded.text.as_str(), decoded.encoding), (text, known));
            }
        }
    }

    #[test]
    fn an_encoding_with_a_mark_does_not_decide_about_bytes_without_one() {
        // The bytes are `job: 店名` in EUC-JP, `caf辿` in EUC-JP, `､｢` in Shift_JIS, and
        // `これはメモです。` in Shift_JIS. The first two texts are also valid in UTF-8.
        let texts: [&[u8]; 4] = [
            b"job: \xC5\xB9\xCC\xBE",
            b"caf\xC3\xA9",
            b"\xA4\xA2",
            b"\x82\xB1\x82\xEA\x82\xCD\x83\x81\x83\x82\x82\xC5\x82\xB7\x81B",
        ];
        for known in [Encoding::Utf8WithMark, Encoding::Utf16Le, Encoding::Utf16Be] {
            for bytes in texts {
                let result = |hint| format!("{:?}", decode(bytes.to_vec(), hint));
                let expected = result(Hint::None);
                assert_eq!(
                    result(Hint::Known(known)),
                    expected,
                    "{known:?}: {bytes:x?}"
                );
                assert_eq!(
                    result(Hint::Earlier(known)),
                    expected,
                    "{known:?}: {bytes:x?}"
                );
            }
            let result = decode(texts[0].to_vec(), Hint::Known(known));
            assert!(matches!(result, Err(Error::UncertainEncoding(_))));
        }
        let decoded = decode(texts[0].to_vec(), Hint::Known(Encoding::Utf8)).unwrap();
        assert_eq!(decoded.encoding, Encoding::Utf8);
    }

    #[test]
    fn letters_of_europe_need_no_question() {
        // The first two texts are also `他` in EUC-JP and `ﾅｼ` in Shift_JIS.
        for text in ["¾", "ż", "café", "Œuvre", "Привет", "ǅ ẞ", "ȷ 日本"] {
            assert_eq!(found(text, Encoding::Utf8).unwrap(), Encoding::Utf8);
        }
        for (text, encoding) in [("他", Encoding::EucJp), ("ﾅｼ", Encoding::ShiftJis)] {
            let decoded = decode(encoded(text, encoding), Hint::Known(encoding)).unwrap();
            assert_eq!((decoded.text.as_str(), decoded.encoding), (text, encoding));
        }
    }

    #[test]
    fn the_known_encoding_stays_without_japanese_text() {
        for text in ["", "abc"] {
            for encoding in JAPANESE {
                for hint in [Hint::Known(encoding), Hint::Earlier(encoding)] {
                    let decoded = decode(text.into(), hint).unwrap();
                    assert_eq!((decoded.text.as_str(), decoded.encoding), (text, encoding));
                }
            }
            for hint in [
                Hint::None,
                Hint::Known(Encoding::Utf16Le),
                Hint::Earlier(Encoding::Utf8WithMark),
            ] {
                let decoded = decode(text.into(), hint).unwrap();
                assert_eq!(decoded.encoding, Encoding::Utf8, "{hint:?}");
            }
        }
        // Another application converted the file.
        let decoded = decode("日本".into(), Hint::Known(Encoding::EucJp)).unwrap();
        assert_eq!(decoded.encoding, Encoding::Utf8);
        let bytes = encoded("日本です。", Encoding::ShiftJis);
        let decoded = decode(bytes, Hint::Known(Encoding::EucJp)).unwrap();
        assert_eq!(decoded.encoding, Encoding::ShiftJis);
    }

    #[test]
    fn a_short_text_can_still_have_the_encoding_from_before_a_change() {
        // The bytes are `他 job` in EUC-JP, `ﾂｾ job` in Shift_JIS, and `¾ job` in UTF-8.
        let bytes = b"\xC2\xBE job";
        for (earlier, choices) in [
            (
                Encoding::EucJp,
                [Encoding::EucJp, Encoding::ShiftJis, Encoding::Utf8],
            ),
            (
                Encoding::ShiftJis,
                [Encoding::ShiftJis, Encoding::EucJp, Encoding::Utf8],
            ),
        ] {
            let result = decode(bytes.to_vec(), Hint::Earlier(earlier));
            let Err(Error::UncertainEncoding(found)) = result else {
                panic!("the bytes have several meanings");
            };
            assert_eq!(found, choices);
        }
        let decoded = decode(bytes.to_vec(), Hint::Earlier(Encoding::Utf8)).unwrap();
        assert_eq!(decoded.encoding, Encoding::Utf8);
    }

    #[test]
    fn a_conversion_to_utf_8_needs_no_question() {
        // Japanese text in UTF-8 has three bytes for each character. The bytes of `À` are
        // not valid in EUC-JP.
        for text in ["日本 ¾", "À"] {
            let decoded = decode(text.into(), Hint::Earlier(Encoding::EucJp)).unwrap();
            assert_eq!(
                (decoded.text.as_str(), decoded.encoding),
                (text, Encoding::Utf8)
            );
        }
        let bytes = encoded("これはメモです。", Encoding::ShiftJis);
        let decoded = decode(bytes, Hint::Earlier(Encoding::EucJp)).unwrap();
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
            let result = decode(bytes.to_vec(), Hint::None);
            assert!(matches!(result, Err(Error::UnknownEncoding)), "{bytes:?}");
        }
    }

    #[test]
    fn names_the_character_that_the_encoding_does_not_have() {
        for encoding in JAPANESE {
            assert_eq!(encoding.encode("日本 😀"), Err('😀'));
            // The encoders would replace the signs with `\` and `－`.
            assert_eq!(encoding.encode("¥100"), Err('¥'));
            assert_eq!(encoding.encode("日−本"), Err('−'));
        }
    }
}
