//! Texts for numbers, times, and paths.

use std::{
    path::{MAIN_SEPARATOR, Path},
    time::Duration,
};

const MINUTE: u64 = 60;

/// Returns a number with its noun, such as "1 file" or "2 files".
pub fn count(number: usize, noun: &str) -> String {
    let digits = digits(number);
    match noun.strip_suffix('y') {
        _ if number == 1 => format!("{digits} {noun}"),
        Some(stem) => format!("{digits} {stem}ies"),
        None if noun.ends_with(['h', 's', 'x']) => format!("{digits} {noun}es"),
        None => format!("{digits} {noun}s"),
    }
}

/// Returns a number with a separator between the thousands.
pub fn digits(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Returns the time that a person needs to read a text, such as "4 min read".
pub fn reading_time(time: Duration) -> String {
    format!("{} min read", time.as_secs().div_ceil(MINUTE).max(1))
}

/// Returns a path with `~` instead of the home folder.
pub fn path(path: &Path) -> String {
    std::env::home_dir()
        .and_then(|home| {
            let rest = path.strip_prefix(home).ok()?;
            Some(if rest.as_os_str().is_empty() {
                "~".to_owned()
            } else {
                format!("~{MAIN_SEPARATOR}{}", rest.display())
            })
        })
        .unwrap_or_else(|| path.display().to_string())
}

/// Returns the last part of a path.
pub fn name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Returns the last part of a path without the extension of a Markdown file.
pub fn stem(path: &Path) -> String {
    let name = name(path);
    let is_markdown = path.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown")
    });
    match name.rsplit_once('.') {
        Some((stem, _)) if is_markdown => stem.to_owned(),
        _ => name,
    }
}

/// Returns the short path of the folder that contains a file.
pub fn location(path: &Path) -> String {
    path.parent().map(self::path).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_a_noun() {
        assert_eq!(count(0, "file"), "0 files");
        assert_eq!(count(1, "reply"), "1 reply");
        assert_eq!(count(2, "reply"), "2 replies");
        assert_eq!(count(12_345, "word"), "12,345 words");
        assert_eq!(count(2, "match"), "2 matches");
        assert_eq!(digits(999), "999");
        assert_eq!(digits(1_234_567), "1,234,567");
    }

    #[test]
    fn a_reading_time_has_at_least_one_minute() {
        let time = |seconds| reading_time(Duration::from_secs(seconds));
        assert_eq!(time(0), "1 min read");
        assert_eq!(time(60), "1 min read");
        assert_eq!(time(61), "2 min read");
    }

    #[test]
    fn a_path_has_a_name_and_a_location() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(path(&home), "~");
        assert_eq!(location(&home.join("docs/a.md")), "~/docs");
        assert_eq!(path(Path::new("/tmp")), "/tmp");
        assert_eq!(name(Path::new("/tmp/a.md")), "a.md");
        assert_eq!(name(Path::new("/")), "/");
        assert_eq!(stem(Path::new("/tmp/a.b.MD")), "a.b");
        assert_eq!(stem(Path::new("/tmp/a.png")), "a.png");
    }
}
