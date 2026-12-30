//! Reviews a small document in the way of the application.

use stet_review::{
    Finding, Prose, ProseKind, Rule, Settings, Severity, Span, SpanKind, Term, review,
};

const DOCUMENT: &str = "\
# Guide

You can **simply** run `simply` in order to
> start it. See [here](https://example.com/etc).

設定を保存することができます。
";

/// Finds a part of the document.
fn range(part: &str) -> std::ops::Range<usize> {
    let start = DOCUMENT.find(part).unwrap();
    start..start + part.len()
}

fn prose() -> Vec<Prose<'static>> {
    let block = |kind, text: &'static str| Prose::new(kind, range(text).start, text);
    let start = range("You can").start;
    let end = range("/etc).").end;
    let mut paragraph = Prose::new(ProseKind::Paragraph, start, &DOCUMENT[start..end]);
    let bold = range("**simply**");
    let link = range("here]");
    for (range, kind) in [
        (bold.start..bold.start + 2, SpanKind::Syntax),
        (bold.end - 2..bold.end, SpanKind::Syntax),
        (range("`simply`"), SpanKind::Literal),
        (range("> "), SpanKind::Syntax),
        (link.start - 1..link.start, SpanKind::Syntax),
        (link.start..link.end - 1, SpanKind::Link),
        (range("](https://example.com/etc)"), SpanKind::Syntax),
    ] {
        paragraph.spans.push(Span { range, kind });
    }
    vec![
        block(ProseKind::Heading { level: 1 }, "Guide"),
        paragraph,
        block(ProseKind::Paragraph, "設定を保存することができます。"),
    ]
}

fn summary(findings: &[Finding]) -> Vec<(Rule, &str)> {
    findings
        .iter()
        .map(|finding| (finding.rule, &DOCUMENT[finding.range.clone()]))
        .collect()
}

#[test]
fn the_ranges_are_positions_in_the_document() {
    let findings = review(&prose(), &Settings::default());
    assert_eq!(
        summary(&findings),
        [
            (Rule::VagueWord, "simply"),
            (Rule::WordyPhrase, "in order to"),
            (Rule::LinkText, "here"),
            (Rule::WordyPhrase, "することができ"),
        ]
    );
    // Removing the word and its space would also remove the end of the bold text.
    assert_eq!(findings[0].replacements, []);
    assert_eq!(findings[1].replacements[0].text, "to");
    assert_eq!(findings[2].severity, Severity::Warning);
}

#[test]
fn the_settings_select_the_rules() {
    let settings = Settings {
        disabled: [Rule::VagueWord, Rule::LinkText, Rule::WordyPhrase].into(),
        glossary: vec![Term {
            avoid: "guide".to_owned(),
            prefer: "manual".to_owned(),
        }],
    };
    let findings = review(&prose(), &settings);
    assert_eq!(summary(&findings), [(Rule::Glossary, "Guide")]);
    assert_eq!(findings[0].replacements[0].text, "Manual");

    let disabled = Settings {
        disabled: Rule::ALL.into(),
        ..settings
    };
    assert_eq!(review(&prose(), &disabled), []);
}

#[test]
fn the_glossary_wins_over_the_spelling_rules() {
    let settings = Settings {
        glossary: vec![Term {
            avoid: "サーバー".to_owned(),
            prefer: "サーバ".to_owned(),
        }],
        ..Settings::default()
    };
    let text = "サーバーとサーバー。サーバを使う。";
    let findings = review(&[Prose::new(ProseKind::Paragraph, 0, text)], &settings);
    let rules: Vec<Rule> = findings.iter().map(|finding| finding.rule).collect();
    assert_eq!(rules, [Rule::Glossary, Rule::Glossary, Rule::LongVowelMark]);
}

#[test]
fn texts_without_words_have_no_findings() {
    for text in ["", " ", "\n", "。", "()", "🙂", "123", "）（", "、、、、、"] {
        let prose = Prose::new(ProseKind::Paragraph, 7, text);
        assert_eq!(review(&[prose], &Settings::default()), [], "{text:?}");
    }
    assert_eq!(review(&[], &Settings::default()), []);
}

#[test]
fn the_settings_have_stable_names() {
    let settings = Settings {
        disabled: [Rule::PassiveVoice].into(),
        glossary: Vec::new(),
    };
    let json = serde_json::to_string(&settings).unwrap();
    assert_eq!(json, r#"{"disabled":["passive-voice"],"glossary":[]}"#);
    assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    // Settings of an older version have fewer fields.
    assert_eq!(
        serde_json::from_str::<Settings>("{}").unwrap(),
        Settings::default()
    );
}

#[test]
fn every_rule_has_a_text_for_the_settings() {
    for rule in Rule::ALL {
        assert!(!rule.title().is_empty());
        assert!(rule.summary().ends_with('.'));
        assert!(!rule.languages().is_empty());
    }
}
