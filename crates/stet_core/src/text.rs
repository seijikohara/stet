//! Lines and positions in a text.
//!
//! CommonMark accepts `\n`, `\r\n`, and `\r` as a line break.

use std::ops::Range;

use memchr::{memchr2, memrchr2};

/// The bytes that [`byte_index`] counts at a time.
const COUNTED_CHUNK: usize = 4096;

/// Returns the start of the line that contains `index`.
pub(crate) fn line_start(text: &str, index: usize) -> usize {
    let bytes = text.as_bytes();
    // The position between the bytes of `\r\n` belongs to the line before.
    let is_inside_break =
        index > 0 && bytes[index - 1] == b'\r' && bytes.get(index) == Some(&b'\n');
    let end = index - usize::from(is_inside_break);
    memrchr2(b'\n', b'\r', &bytes[..end]).map_or(0, |position| position + 1)
}

/// Returns the end of the line that contains `index`, before the line break.
pub(crate) fn line_end(text: &str, index: usize) -> usize {
    let bytes = text.as_bytes();
    let is_inside_break =
        index > 0 && bytes[index - 1] == b'\r' && bytes.get(index) == Some(&b'\n');
    if is_inside_break {
        return index - 1;
    }
    memchr2(b'\n', b'\r', &bytes[index..]).map_or(text.len(), |position| index + position)
}

/// Returns the start of the line after the line that ends at `end`, or the end
/// of the text.
pub(crate) fn after_break(text: &str, end: usize) -> usize {
    let bytes = text.as_bytes();
    match bytes.get(end) {
        Some(b'\r') if bytes.get(end + 1) == Some(&b'\n') => end + 2,
        Some(_) => end + 1,
        None => end,
    }
}

/// Returns the lines without the line breaks. A text that ends with a line break
/// has no empty line at the end.
pub(crate) fn lines(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut start = 0;
    std::iter::from_fn(move || {
        (start < text.len()).then(|| {
            let line = start..line_end(text, start);
            start = after_break(text, line.end);
            line
        })
    })
}

/// Returns whether the text has only white space.
pub(crate) fn is_blank(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_whitespace())
}

/// Returns the bytes of the white space at the start.
pub(crate) fn indentation(text: &str) -> usize {
    text.bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count()
}

/// Returns the range without the white space around it.
pub(crate) fn trimmed(text: &str, range: Range<usize>) -> Range<usize> {
    let part = &text[range.clone()];
    let end = range.start + part.trim_ascii_end().len();
    let start = (range.end - part.trim_ascii_start().len()).min(end);
    start..end
}

/// Returns the length of a text in the UTF-16 units of macOS.
pub(crate) fn utf16_len(text: &str) -> usize {
    // A character of four bytes has two units. The other characters have one.
    const FOUR_BYTES: u8 = 0xF0;
    // The sum of a chunk fits in one byte, which lets the compiler use SIMD.
    const CHUNK: usize = 127;
    text.as_bytes()
        .chunks(CHUNK)
        .map(|chunk| {
            let units = |byte: &u8| {
                let is_continuation = byte & 0b1100_0000 == 0b1000_0000;
                u8::from(!is_continuation) + u8::from(*byte >= FOUR_BYTES)
            };
            usize::from(chunk.iter().map(units).sum::<u8>())
        })
        .sum()
}

/// Returns the byte index of a position in UTF-16 units.
pub(crate) fn byte_index(text: &str, units: usize) -> usize {
    let mut start = 0;
    let mut count = 0;
    while start < text.len() {
        let end = text.ceil_char_boundary(start + COUNTED_CHUNK);
        let next = count + utf16_len(&text[start..end]);
        if next >= units {
            break;
        }
        (start, count) = (end, next);
    }
    text[start..]
        .char_indices()
        .find(|(_, character)| {
            let is_found = count >= units;
            count += character.len_utf16();
            is_found
        })
        .map_or(text.len(), |(index, _)| start + index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_at_every_kind_of_break() {
        let text = "a\nb\r\n\rc";
        let found = lines(text).map(|line| &text[line]).collect::<Vec<_>>();
        assert_eq!(found, ["a", "b", "", "c"]);
        assert_eq!(lines("").count(), 0);
        assert_eq!(lines("a\n").count(), 1);
    }

    #[test]
    fn finds_the_line_of_a_position() {
        let text = "ab\r\ncd";
        assert_eq!((line_start(text, 1), line_end(text, 1)), (0, 2));
        assert_eq!((line_start(text, 3), line_end(text, 3)), (0, 2));
        assert_eq!((line_start(text, 4), line_end(text, 4)), (4, 6));
        assert_eq!((line_start(text, 6), line_end(text, 6)), (4, 6));
    }

    #[test]
    fn converts_positions_in_a_long_text() {
        let text = "a😀語".repeat(2000);
        for repetition in [0, 511, 512, 1999] {
            let (units, bytes) = (repetition * 4, repetition * 8);
            assert_eq!(byte_index(&text, units), bytes);
            assert_eq!(byte_index(&text, units + 3), bytes + 5);
            // The middle of an emoji is not a valid position.
            assert_eq!(byte_index(&text, units + 2), bytes + 5);
            assert_eq!(utf16_len(&text[..bytes]), units);
        }
        assert_eq!(byte_index(&text, usize::MAX), text.len());
    }
}
