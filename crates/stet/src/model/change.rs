//! The place where a text changed.

use std::ops::Range;

/// The smallest range that contains all differences between two texts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextChange {
    /// The replaced bytes of the old text.
    old: Range<usize>,
    /// The end of the new bytes.
    new_end: usize,
}

impl TextChange {
    /// Compares two versions of a document.
    pub fn between(old: &str, new: &str) -> Self {
        let common = |mut pairs: std::iter::Zip<_, _>| -> usize {
            pairs
                .position(|(a, b): (u8, u8)| a != b)
                .unwrap_or(old.len().min(new.len()))
        };
        let start = common(old.bytes().zip(new.bytes()));
        let start = old
            .floor_char_boundary(start)
            .min(new.floor_char_boundary(start));
        let limit = old.len().min(new.len()) - start;
        let end = old
            .bytes()
            .rev()
            .zip(new.bytes().rev())
            .take(limit)
            .take_while(|(a, b)| a == b)
            .count();
        let end = old.len() - old.ceil_char_boundary(old.len() - end);
        let end = end.min(new.len() - new.ceil_char_boundary(new.len() - end));
        Self {
            old: start..old.len() - end,
            new_end: new.len() - end,
        }
    }

    /// Returns the new position of a range, or `None` when its text changed.
    pub fn outside(&self, range: &Range<usize>) -> Option<Range<usize>> {
        if range.end <= self.old.start {
            Some(range.clone())
        } else if range.start >= self.old.end {
            Some(self.moved(range.start)..self.moved(range.end))
        } else {
            None
        }
    }

    fn moved(&self, position: usize) -> usize {
        position - self.old.end + self.new_end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_outside_a_change_moves() {
        let change = TextChange::between("one two three", "one 22 two three");
        assert_eq!(change.outside(&(0..3)), Some(0..3));
        assert_eq!(change.outside(&(8..13)), Some(11..16));
        let change = TextChange::between("one two three", "one three");
        assert_eq!(change.outside(&(4..7)), None);
        assert_eq!(change.outside(&(0..3)), Some(0..3));
    }

    #[test]
    fn a_change_never_divides_a_character() {
        // Both characters start with the same bytes, or end with the same byte.
        for (old, new) in [("あ", "い"), ("aéb", "aèb"), ("値", ""), ("ああ", "あ")] {
            let change = TextChange::between(old, new);
            assert!(old.is_char_boundary(change.old.start), "{old} {new}");
            assert!(old.is_char_boundary(change.old.end), "{old} {new}");
            assert!(new.is_char_boundary(change.new_end), "{old} {new}");
            let rebuilt = [
                &old[..change.old.start],
                &new[change.old.start..change.new_end],
                &old[change.old.end..],
            ];
            assert_eq!(rebuilt.concat(), new);
        }
    }
}
