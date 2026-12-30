//! Finds polite and plain sentences in one Japanese document.

use std::ops::Range;

use crate::{Finding, ProseKind, Rule, script::is_japanese, sentence, text::Text};

/// The endings of polite sentences.
const POLITE_ENDINGS: &[&str] = &[
    "です",
    "ます",
    "でした",
    "ました",
    "ません",
    "でしょう",
    "ましょう",
    "ください",
    "下さい",
];

/// The endings of plain sentences. A noun can end with the same characters as a
/// verb, so the list contains only endings that nouns do not have.
const PLAIN_ENDINGS: &[&str] = &[
    "である",
    "だった",
    "だろう",
    "する",
    "した",
    "ない",
    "なかった",
    "いる",
    "いた",
    "ある",
    "あった",
    "れる",
    "れた",
    "せる",
    "せた",
    "える",
    "えた",
    "ける",
    "けた",
    "げる",
    "げた",
    "てる",
    "てた",
    "べる",
    "べた",
    "める",
    "めた",
    "きる",
    "きた",
    "なる",
    "なった",
    "行う",
    "行った",
    "使う",
    "使った",
    "従う",
    "扱う",
    "示す",
    "返す",
    "渡す",
    "表す",
    "指す",
    "置く",
    "書く",
    "除く",
    "動く",
    "含む",
    "含んだ",
    "読む",
    "呼ぶ",
    "選ぶ",
    "よい",
    "良い",
    "多い",
    "高い",
    "低い",
    "たい",
    "必要だ",
];

/// The endings that change without a dictionary, as plain and polite.
const CONVERSIONS: &[(&str, &str)] = &[
    ("している", "しています"),
    ("されている", "されています"),
    ("していない", "していません"),
    ("されていない", "されていません"),
    ("される", "されます"),
    ("された", "されました"),
    ("した", "しました"),
    ("できる", "できます"),
    ("できた", "できました"),
    ("できない", "できません"),
];

/// The endings that change only from plain to polite. The other direction needs
/// a dictionary, because "示します" becomes "示す" and not "示する".
const POLITE_FORMS: &[(&str, &str)] = &[
    ("である", "です"),
    ("だった", "でした"),
    ("する", "します"),
    ("ある", "あります"),
    ("なる", "なります"),
    ("れる", "れます"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    Polite,
    Plain,
}

#[derive(Debug)]
struct Ending {
    block: usize,
    /// The words that show the style.
    range: Range<usize>,
    style: Style,
}

/// Compares the sentences of all paragraphs, and the sentences of each list.
///
/// A list often has another style than the paragraphs around it, so the two are
/// separate.
pub(crate) fn review(texts: &[Text], findings: &mut Vec<Finding>) {
    let endings_of = |kind: ProseKind| {
        texts
            .iter()
            .enumerate()
            .filter(move |(_, text)| text.prose.kind == kind)
            .flat_map(|(block, text)| endings(block, text))
    };
    compare(
        texts,
        &endings_of(ProseKind::Paragraph).collect::<Vec<_>>(),
        findings,
    );

    let mut list: Vec<Ending> = Vec::new();
    for ending in endings_of(ProseKind::ListItem) {
        let is_same_list = list.last().is_none_or(|last| {
            texts[last.block..ending.block]
                .iter()
                .all(|text| text.prose.kind == ProseKind::ListItem)
        });
        if !is_same_list {
            compare(texts, &list, findings);
            list.clear();
        }
        list.push(ending);
    }
    compare(texts, &list, findings);
}

/// Creates a finding for each sentence in the less frequent style. If both are
/// equally frequent, the style of the first sentence wins.
fn compare(texts: &[Text], endings: &[Ending], findings: &mut Vec<Finding>) {
    let Some(first) = endings.first() else {
        return;
    };
    let same = endings
        .iter()
        .filter(|ending| ending.style == first.style)
        .count();
    let is_main = |style| (style == first.style) == (same * 2 >= endings.len());
    for ending in endings.iter().filter(|ending| !is_main(ending.style)) {
        let text = &texts[ending.block];
        let original = &text.visible[ending.range.clone()];
        let (reason, advice) = match ending.style {
            Style::Plain => (
                format!("“{original}” is plain, but most sentences here are polite (です・ます)."),
                "End the sentence with “です” or “ます”.",
            ),
            Style::Polite => (
                format!("“{original}” is polite, but most sentences here are plain (である)."),
                "End the sentence with “である” or the plain form of the verb.",
            ),
        };
        let mut finding = text.finding(Rule::MixedStyle, &ending.range, reason, advice);
        finding.replacements = conversion(ending.style, original)
            .and_then(|other| text.replacement(&ending.range, other))
            .into_iter()
            .collect();
        findings.push(finding);
    }
}

/// Returns the ending in the other style.
fn conversion(style: Style, ending: &str) -> Option<&'static str> {
    match style {
        Style::Plain => CONVERSIONS
            .iter()
            .chain(POLITE_FORMS)
            .find_map(|(plain, polite)| (ending == *plain).then_some(*polite)),
        Style::Polite => CONVERSIONS
            .iter()
            .find_map(|(plain, polite)| (ending == *polite).then_some(*plain)),
    }
}

/// Returns the endings of the complete sentences of a block. A sentence that
/// ends with a noun has no style.
fn endings<'t>(block: usize, text: &'t Text) -> impl Iterator<Item = Ending> + use<'t> {
    let sentences = if is_japanese(&text.visible) {
        sentence::japanese(&text.visible)
    } else {
        Vec::new()
    };
    sentences
        .into_iter()
        .filter_map(move |range| ending(block, text, range))
}

fn ending(block: usize, text: &Text, sentence: Range<usize>) -> Option<Ending> {
    let visible = &text.visible[sentence.clone()];
    if !visible.ends_with('。') {
        return None;
    }
    let mut body = visible.trim_end_matches('。');
    // The words before a remark in brackets show the style.
    if let Some(remark) = sentence::brackets(body).last()
        && remark.end == body.len()
        && body.ends_with(['）', ')'])
    {
        body = body[..remark.start].trim_end();
    }
    let verb = body.trim_end_matches(['か', 'ね', 'よ']);
    let longest = |endings: &[&'static str]| {
        let found = endings.iter().filter(|ending| verb.ends_with(**ending));
        found.map(|ending| ending.len()).max()
    };
    let (style, length) = match longest(POLITE_ENDINGS) {
        Some(length) => (Style::Polite, length),
        None => (Style::Plain, longest(PLAIN_ENDINGS)?),
    };
    // Show a whole ending such as "されています" if a conversion exists for it.
    let whole = CONVERSIONS
        .iter()
        .flat_map(|(plain, polite)| [*plain, *polite])
        .filter(|ending| verb.ends_with(ending))
        .map(str::len)
        .max();
    let end = sentence.start + verb.len();
    Some(Ending {
        block,
        range: end - whole.unwrap_or_default().max(length)..end,
        style,
    })
}

#[cfg(test)]
mod tests {
    use crate::{
        ProseKind::{self, Heading, ListItem, Paragraph},
        Rule,
        testing::{fixed, fixed_blocks, found, found_in_blocks},
    };

    #[test]
    fn finds_the_less_frequent_style() {
        assert_eq!(
            fixed(
                Rule::MixedStyle,
                "値を保存します。値を確認しました。設定は必須である。変更できる。"
            ),
            "値を保存します。値を確認しました。設定は必須です。変更できます。"
        );
        assert_eq!(
            found(Rule::MixedStyle, "値を示す。値を保存する。値を示します。"),
            ["ます"]
        );
    }

    #[test]
    fn a_noun_at_the_end_has_no_style() {
        for text in [
            "値を保存します。設定は必須。",
            "値を保存します。保存する場合。変更のため。",
            "値を保存します。「値である。」と表示します。",
            "値を保存します。次の値を使う",
            "値を保存します（任意である）。値を使います（必須だ）。",
        ] {
            assert_eq!(found(Rule::MixedStyle, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_remark_in_brackets_does_not_hide_the_style() {
        assert_eq!(
            found(Rule::MixedStyle, "値を使います。値を保存する（任意）。"),
            ["する"]
        );
    }

    #[test]
    fn each_list_has_its_own_style() {
        let blocks: [(ProseKind, &str); 6] = [
            (Paragraph, "次の操作ができます。"),
            (ListItem, "値を保存する。"),
            (ListItem, "値を削除する。"),
            (Heading { level: 2 }, "手順"),
            (ListItem, "値を開きます。"),
            (ListItem, "値を確認する。"),
        ];
        assert_eq!(found_in_blocks(Rule::MixedStyle, &blocks), ["する"]);
        assert!(fixed_blocks(Rule::MixedStyle, &blocks).ends_with("値を確認します。"));
    }
}
