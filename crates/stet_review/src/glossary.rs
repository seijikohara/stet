//! Finds the words that the glossary of the user replaces.

use std::ops::Range;

use crate::{
    Finding, Rule, Term,
    script::{is_kanji, is_katakana},
    text::Text,
    word::with_case_of,
};

/// Reviews a block with every entry of the glossary.
pub(crate) fn review(text: &Text, glossary: &[Term], findings: &mut Vec<Finding>) {
    for term in glossary {
        let (avoid, prefer) = (term.avoid.trim(), term.prefer.trim());
        if avoid.is_empty() || avoid == prefer {
            continue;
        }
        for range in occurrences(text, avoid) {
            if is_part_of_preferred(text, &range, avoid, prefer) {
                continue;
            }
            let original = &text.visible[range.clone()];
            let new = if prefer.contains(char::is_uppercase) {
                prefer.to_owned()
            } else {
                with_case_of(original, prefer)
            };
            let reason = format!("Your glossary replaces “{avoid}”.");
            findings.push(if new.is_empty() {
                text.finding(Rule::Glossary, &range, reason, "Use another word.")
            } else {
                let advice = format!("Write “{new}”.");
                let mut finding = text.finding(Rule::Glossary, &range, reason, advice);
                finding.replacements = text.replacement(&range, new).into_iter().collect();
                finding
            });
        }
    }
}

/// Returns the places of a whole word.
fn occurrences(text: &Text, word: &str) -> Vec<Range<usize>> {
    let lower = word.to_ascii_lowercase();
    text.lower
        .match_indices(&lower)
        .map(|(start, _)| start..start + lower.len())
        .filter(|range| {
            let previous = text.visible[..range.start].chars().next_back();
            let next = text.visible[range.end..].chars().next();
            let is_single = lower.chars().count() == 1;
            !joins(previous, lower.chars().next(), is_single)
                && !joins(lower.chars().next_back(), next, is_single)
        })
        .collect()
}

/// Returns whether two characters belong to the same word. Kanji words have no
/// visible limits, so only a single character needs a limit.
fn joins(left: Option<char>, right: Option<char>, is_single: bool) -> bool {
    let (Some(left), Some(right)) = (left, right) else {
        return false;
    };
    let both = |matches: fn(char) -> bool| matches(left) && matches(right);
    both(|character| character.is_alphanumeric() && !is_east_asian(character))
        || both(is_katakana)
        || (is_single && both(is_kanji))
}

fn is_east_asian(character: char) -> bool {
    crate::script::is_wide(character)
}

/// Returns whether the text around an occurrence is already the preferred word,
/// as in "GitHub" for "github" and "GitHub Actions" for "Actions".
fn is_part_of_preferred(text: &Text, range: &Range<usize>, avoid: &str, prefer: &str) -> bool {
    let lower = prefer.to_ascii_lowercase();
    lower
        .match_indices(&avoid.to_ascii_lowercase())
        .any(|(offset, _)| {
            range
                .start
                .checked_sub(offset)
                .is_some_and(|start| text.visible.get(start..start + prefer.len()) == Some(prefer))
        })
}

#[cfg(test)]
mod tests {
    use crate::{Prose, ProseKind, Rule, Settings, Term, review};

    /// Returns the text after all replacements of the glossary.
    fn fixed(avoid: &str, prefer: &str, text: &str) -> String {
        let settings = Settings {
            glossary: vec![Term {
                avoid: avoid.to_owned(),
                prefer: prefer.to_owned(),
            }],
            ..Settings::default()
        };
        let prose = Prose::new(ProseKind::Paragraph, 0, text);
        let mut new = text.to_owned();
        for finding in review(&[prose], &settings).iter().rev() {
            if finding.rule == Rule::Glossary {
                let replacement = &finding.replacements[0];
                new.replace_range(replacement.range.clone(), &replacement.text);
            }
        }
        new
    }

    #[test]
    fn replaces_whole_words() {
        assert_eq!(
            fixed(
                "whitelist",
                "allowlist",
                "Whitelist it. The whitelist, not whitelisted."
            ),
            "Allowlist it. The allowlist, not whitelisted."
        );
        assert_eq!(
            fixed("github", "GitHub", "Github, GitHub, github"),
            "GitHub, GitHub, GitHub"
        );
        assert_eq!(fixed("log-in", "log in", "a log-in b"), "a log in b");
    }

    #[test]
    fn keeps_the_preferred_word() {
        assert_eq!(
            fixed("Actions", "GitHub Actions", "GitHub Actions"),
            "GitHub Actions"
        );
        assert_eq!(
            fixed("サーバ", "サーバー", "サーバとサーバー"),
            "サーバーとサーバー"
        );
        assert_eq!(fixed("same", "same", "same"), "same");
        assert_eq!(fixed(" ", "x", "a b"), "a b");
    }

    #[test]
    fn japanese_words_end_where_the_script_changes() {
        assert_eq!(
            fixed("ユーザ", "利用者", "ユーザIDとユーザビリティ"),
            "利用者IDとユーザビリティ"
        );
        assert_eq!(
            fixed("為", "ため", "保存する為の行為"),
            "保存するための行為"
        );
        assert_eq!(fixed("本番", "production", "本番環境"), "production環境");
    }

    #[test]
    fn a_term_without_a_preferred_word_has_no_replacement() {
        let settings = Settings {
            glossary: vec![Term {
                avoid: "foo".to_owned(),
                prefer: String::new(),
            }],
            ..Settings::default()
        };
        let findings = review(&[Prose::new(ProseKind::Paragraph, 0, "A foo.")], &settings);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].range, 2..5);
        assert!(findings[0].replacements.is_empty());
    }
}
