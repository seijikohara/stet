//! The parts and the encoding of link targets.

/// Returns the scheme of a URL, such as `https`. A path has no scheme.
pub(crate) fn scheme(target: &str) -> Option<&str> {
    let (scheme, _) = target.split_once(':')?;
    let is_scheme = scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'));
    is_scheme.then_some(scheme)
}

/// Returns whether the target is on another host.
pub(crate) fn is_external(target: &str) -> bool {
    scheme(target).is_some() || target.starts_with("//")
}

/// The parts of a relative target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Parts<'a> {
    pub path: &'a str,
    /// The text between `?` and `#`.
    pub query: Option<&'a str>,
    /// The text after `#`.
    pub fragment: Option<&'a str>,
}

/// Splits a target without decoding it.
pub(crate) fn parts(target: &str) -> Parts<'_> {
    let (rest, fragment) = split(target, '#');
    let (path, query) = split(rest, '?');
    Parts {
        path,
        query,
        fragment,
    }
}

fn split(text: &str, sign: char) -> (&str, Option<&str>) {
    text.split_once(sign)
        .map_or((text, None), |(before, after)| (before, Some(after)))
}

/// Replaces the escapes such as `%20`. A text with an invalid escape stays the same.
pub(crate) fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%')
            .then(|| text.get(index + 1..index + 3))
            .flatten()
            .filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        result.push(escaped.unwrap_or(bytes[index]));
        index += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8(result).unwrap_or_else(|_| text.to_owned())
}

/// Replaces the characters that `needs_escape` accepts with escapes.
pub(crate) fn encode(text: &str, needs_escape: impl Fn(char) -> bool) -> String {
    let mut result = String::with_capacity(text.len());
    let mut buffer = [0; 4];
    for character in text.chars() {
        if needs_escape(character) {
            for byte in character.encode_utf8(&mut buffer).bytes() {
                result.push_str(&format!("%{byte:02X}"));
            }
        } else {
            result.push(character);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_scheme() {
        assert_eq!(scheme("https://a.example"), Some("https"));
        assert_eq!(scheme("mailto:a@b.example"), Some("mailto"));
        for target in [
            "a.md", "./a:b.md", "a/b:c", "#a:b", "", ":a", "1:a", "メモ:a",
        ] {
            assert_eq!(scheme(target), None, "{target}");
        }
    }

    #[test]
    fn splits_a_target() {
        let parts = parts("a.md?raw=1#b?c#d");
        assert_eq!(
            (parts.path, parts.query, parts.fragment),
            ("a.md", Some("raw=1"), Some("b?c#d"))
        );
    }

    #[test]
    fn converts_the_escapes() {
        assert_eq!(decode("a%20b%E8%AA%9E"), "a b語");
        for text in ["100%", "%zz", "%+1", "%FF", "a%2"] {
            assert_eq!(decode(text), text);
        }
        assert_eq!(
            encode("a b語", |c| c == ' ' || !c.is_ascii()),
            "a%20b%E8%AA%9E"
        );
    }
}
