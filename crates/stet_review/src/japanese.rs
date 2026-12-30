//! The rules that read one Japanese sentence.
//!
//! The rules use no dictionary, so they know only the characters around an
//! expression. Each rule skips the cases that the characters cannot decide.

use std::ops::Range;

use crate::{
    Finding, ProseKind, Rule,
    script::{is_hiragana, is_kanji, is_katakana},
    sentence,
    text::{LITERAL, Text},
};

/// The number of characters of the longest sentence without a finding.
const MAX_CHARACTERS: usize = 60;
/// The number of commas that makes a sentence hard to follow.
const MANY_COMMAS: usize = 4;

/// The characters that separate the parts of a sentence.
const COMMAS: [char; 2] = ['、', '，'];

const STATE_THE_CONDITION: &str = "State the condition, the value, or the method that you mean.";
const REMOVE_OR_NAME: &str = "Remove the word, or name the steps or the result that you mean.";
const STATE_THE_CASES: &str = "Remove the word, or state the cases in which it is different.";

/// Vague words with the advice for each word.
const VAGUE_WORDS: &[(&str, &str)] = &[
    ("適切に", STATE_THE_CONDITION),
    ("適切な", STATE_THE_CONDITION),
    ("適宜", STATE_THE_CONDITION),
    ("ある程度", STATE_THE_CONDITION),
    ("なるべく", STATE_THE_CONDITION),
    ("できるだけ", STATE_THE_CONDITION),
    ("可能な限り", STATE_THE_CONDITION),
    ("きちんと", STATE_THE_CONDITION),
    ("しっかり", STATE_THE_CONDITION),
    ("ちゃんと", STATE_THE_CONDITION),
    ("いろいろ", STATE_THE_CONDITION),
    ("色々", STATE_THE_CONDITION),
    ("かなり", STATE_THE_CONDITION),
    ("ちょっと", STATE_THE_CONDITION),
    ("簡単に", REMOVE_OR_NAME),
    ("基本的に", STATE_THE_CASES),
];

/// The character after "など" if the list of examples is the whole object. Before
/// "の" and "、", the examples describe a noun, so the reader knows the kind.
const AFTER_INCOMPLETE_LIST: [char; 6] = ['を', 'が', 'は', 'に', 'も', '。'];

/// Expressions that present a fact as a guess.
const SPECULATIONS: &[&str] = &[
    "と思います",
    "と思う",
    "と思われます",
    "と思われる",
    "かもしれません",
    "かもしれない",
    "かも知れません",
    "かも知れない",
    "でしょう",
    "だろう",
];

/// Phrases with a shorter form.
const WORDY_PHRASES: &[(&str, &str)] = &[
    ("まず最初に", "最初に"),
    ("まずはじめに", "最初に"),
    ("まず初めに", "最初に"),
    ("一番最初", "最初"),
    ("一番最後", "最後"),
    ("必ず必要", "必要"),
    ("まだ未", "未"),
    ("あらかじめ事前に", "事前に"),
    ("ということができ", "と言え"),
];

/// Two negations with the same meaning as a positive sentence.
const DOUBLE_NEGATIVES: &[&str] = &[
    "ないわけではない",
    "ないわけではありません",
    "ないわけじゃない",
    "ないわけでもない",
    "ないわけでもありません",
    "ないことはない",
    "ないことはありません",
    "ないこともない",
    "ないこともありません",
    "ないではない",
    "ないでもない",
    "なくはない",
    "なくはありません",
    "なくもない",
    "なくもありません",
    "ないとは限らない",
    "ないとは限りません",
    "ないとは言えない",
    "ないとは言えません",
];

/// Nouns that become a verb with "する".
const VERBAL_NOUNS: &[&str] = &[
    "インストール",
    "コピー",
    "コンパイル",
    "テスト",
    "デプロイ",
    "ビルド",
    "レビュー",
    "ログイン",
    "移動",
    "移行",
    "監視",
    "解析",
    "確認",
    "管理",
    "起動",
    "計算",
    "決定",
    "検索",
    "検証",
    "更新",
    "再起動",
    "削除",
    "作成",
    "指定",
    "実行",
    "実装",
    "取得",
    "修正",
    "受信",
    "出力",
    "処理",
    "初期化",
    "接続",
    "設定",
    "選択",
    "送信",
    "測定",
    "調査",
    "調整",
    "追加",
    "通知",
    "通信",
    "停止",
    "定義",
    "同期",
    "登録",
    "入力",
    "認証",
    "判定",
    "判断",
    "比較",
    "評価",
    "分析",
    "変換",
    "変更",
    "保存",
];

/// The forms of "を行う" with the matching form of "する". An earlier entry
/// wins.
const FORMS_OF_DO: &[(&str, &str)] = &[
    ("を行う", "する"),
    ("を行います", "します"),
    ("を行いました", "しました"),
    ("を行い", "し"),
    ("を行って", "して"),
    ("を行った", "した"),
    ("を行わない", "しない"),
    ("を行えば", "すれば"),
    ("を行える", "できる"),
    ("を行えます", "できます"),
];

/// Particles that mark one noun of a verb. "は" and "に" are not in the list,
/// because they often follow adverbs, as in "通常は" and "必要に".
const PARTICLES: [char; 3] = ['が', 'を', 'で'];
/// The last characters of nouns that are adverbs with "で", as in "手動で".
const BEFORE_ADVERBIAL_DE: [char; 6] = ['動', '独', '体', '力', '分', '点'];

/// A sentence with the parts that the rules skip.
struct Sentence<'a> {
    text: &'a Text<'a>,
    range: Range<usize>,
    /// The positions of brackets in the visible text.
    brackets: Vec<Range<usize>>,
}

/// Reviews the sentences of a Japanese block.
pub(crate) fn review(text: &Text, findings: &mut Vec<Finding>) {
    for range in sentence::japanese(&text.visible) {
        let brackets = sentence::brackets(&text.visible[range.clone()]);
        let sentence = Sentence {
            text,
            brackets: brackets
                .into_iter()
                .map(|bracket| range.start + bracket.start..range.start + bracket.end)
                .collect(),
            range,
        };
        if matches!(text.prose.kind, ProseKind::Paragraph | ProseKind::ListItem) {
            findings.extend(sentence.long_sentence());
            findings.extend(sentence.many_commas());
        }
        sentence.vague_words(findings);
        sentence.wordy_phrases(findings);
        sentence.speculations(findings);
        sentence.double_negatives(findings);
        sentence.repeated_particles(findings);
    }
}

impl Sentence<'_> {
    fn visible(&self) -> &str {
        &self.text.visible[self.range.clone()]
    }

    /// Returns the occurrences of an expression outside quotation marks.
    fn find<'b>(&'b self, expression: &'b str) -> impl Iterator<Item = Range<usize>> + 'b {
        self.visible()
            .match_indices(expression)
            .map(|(position, _)| {
                let start = self.range.start + position;
                start..start + expression.len()
            })
            .filter(|range| {
                !self.brackets.iter().any(|bracket| {
                    bracket.contains(&range.start)
                        && self.text.visible[bracket.start..].starts_with(['「', '『', '“'])
                })
            })
    }

    /// Returns the text of the sentence before a position.
    fn before(&self, position: usize) -> &str {
        &self.text.visible[self.range.start..position]
    }

    /// Returns the text of the sentence after a position.
    fn after(&self, position: usize) -> &str {
        &self.text.visible[position..self.range.end]
    }

    /// Creates a finding with a replacement of the same range.
    fn rewrite(&self, range: &Range<usize>, reason: String, short: &str) -> Finding {
        let advice = format!("Write “{short}”.");
        let mut finding = self.text.finding(Rule::WordyPhrase, range, reason, advice);
        finding.replacements = self.text.replacement(range, short).into_iter().collect();
        finding
    }

    fn long_sentence(&self) -> Option<Finding> {
        // A complete sentence in brackets is not part of this sentence.
        let notes: usize = self
            .brackets
            .iter()
            .map(|bracket| &self.text.visible[bracket.clone()])
            .filter(|bracket| {
                let content = bracket.trim_end_matches(['）', ')']);
                content.len() < bracket.len() && sentence::ends_sentence(content)
            })
            .map(length)
            .sum();
        let count = length(self.visible()) - notes;
        (count > MAX_CHARACTERS).then(|| {
            let exception = if self.visible().contains(LITERAL) {
                ", and code and URLs count as one each"
            } else {
                ""
            };
            self.text.finding(
                Rule::LongSentence,
                &self.range,
                format!(
                    "This sentence has {count} characters{exception}. Sentences over \
                     {MAX_CHARACTERS} characters are hard to follow."
                ),
                "Split it into sentences with one idea each, or turn the items into a list.",
            )
        })
    }

    fn many_commas(&self) -> Option<Finding> {
        let visible = self.visible();
        // Replace the brackets, because their commas do not divide the sentence.
        let mut outside = String::new();
        let mut position = 0;
        for bracket in &self.brackets {
            let start = bracket.start - self.range.start;
            outside.push_str(&visible[position..start]);
            outside.push(LITERAL);
            position = bracket.end - self.range.start;
        }
        outside.push_str(&visible[position..]);

        // A comma next to a noun without a particle separates the items of a
        // list.
        let parts: Vec<&str> = outside.split(COMMAS).collect();
        let is_item = |part: &str| !part.contains(is_hiragana);
        let count = parts
            .windows(2)
            .filter(|pair| !is_item(pair[0]) && !is_item(pair[1]))
            .count();
        (count >= MANY_COMMAS).then(|| {
            self.text.finding(
                Rule::ManyCommas,
                &self.range,
                format!("This sentence has {count} commas between its clauses."),
                "End the sentence after a clause, or turn the clauses into a list.",
            )
        })
    }

    fn vague_words(&self, findings: &mut Vec<Finding>) {
        for (word, advice) in VAGUE_WORDS {
            for range in self.find(word) {
                let after = self.after(range.end);
                let has_other_meaning = match *word {
                    "適切に" | "適切な" => self.before(range.start).ends_with('不'),
                    // "Only possible" and "all that is possible".
                    "できるだけ" => after.starts_with(['で', 'の']),
                    // "In short" and "becomes simple".
                    "簡単に" => [
                        "言",
                        "いう",
                        "説明",
                        "紹介",
                        "まとめ",
                        "触れ",
                        "な",
                        "し",
                        "す",
                    ]
                    .iter()
                    .any(|verb| after.starts_with(verb)),
                    // "Small".
                    "ちょっと" => after.starts_with("した"),
                    _ => false,
                };
                if !has_other_meaning {
                    let reason = if *advice == REMOVE_OR_NAME {
                        format!("“{word}” judges the difficulty and adds no fact.")
                    } else {
                        format!("“{word}” leaves the decision to the reader.")
                    };
                    findings.push(self.text.finding(Rule::VagueWord, &range, reason, *advice));
                }
            }
        }
        for range in self.find("など") {
            let after = self.after(range.end);
            if after.starts_with(AFTER_INCOMPLETE_LIST) {
                findings.push(self.text.finding(
                    Rule::VagueWord,
                    &range,
                    "“など” hides the other items from the reader.",
                    "List every item, or name the kind of the items, as in “JSON などの形式”.",
                ));
            }
        }
    }

    fn wordy_phrases(&self, findings: &mut Vec<Finding>) {
        for (phrase, short) in WORDY_PHRASES {
            for range in self.find(phrase) {
                let reason = format!("“{phrase}” says the same thing twice.");
                findings.push(self.rewrite(&range, reason, short));
            }
        }
        for range in self.find("たいと思います") {
            findings.push(self.text.finding(
                Rule::WordyPhrase,
                &range,
                "“たいと思います” announces an action in place of the action itself.",
                "Write the verb with “ます”, for example “説明します”.",
            ));
        }
        self.can_do(findings);
        self.perform(findings);
        self.each(findings);
    }

    /// Finds "することができる" and "することが可能".
    fn can_do(&self, findings: &mut Vec<Finding>) {
        const ENDINGS: &[(&str, &str)] = &[
            ("することができ", "でき"),
            ("することが出来", "でき"),
            ("することが可能です", "できます"),
            ("することが可能である", "できる"),
            ("することが可能な", "できる"),
            ("することが可能だ", "できる"),
        ];
        for (phrase, short) in ENDINGS {
            for mut range in self.find(phrase) {
                let before = self.before(range.start).trim_end();
                if let Some(noun) = before.strip_suffix('を') {
                    // "設定をすることができる" becomes "設定できる".
                    range.start = self.range.start + noun.len();
                } else if !before.ends_with(is_noun) && !before.ends_with('に') {
                    continue;
                }
                let original = &self.text.visible[range.clone()];
                let reason = format!("“{original}” has a shorter form with the same meaning.");
                findings.push(self.rewrite(&range, reason, short));
            }
        }
    }

    /// Finds "を行う" after a noun that is a verb with "する".
    fn perform(&self, findings: &mut Vec<Finding>) {
        for start in self.find("を行").map(|range| range.start) {
            let after = self.after(start);
            let form = FORMS_OF_DO
                .iter()
                .filter(|(form, _)| after.starts_with(form))
                .max_by_key(|(form, _)| form.len());
            let Some((form, short)) = form else {
                continue;
            };
            let before = self.before(start);
            let rest = before.trim_end_matches(is_noun);
            let noun = &before[rest.len()..];
            // After "の" or an adjective, the noun has to stay a noun.
            // After a comma, the noun can be the last item of a list.
            let clause = rest.trim_end_matches(COMMAS);
            let is_free = rest.is_empty()
                || rest.ends_with(['は', 'で', 'に', 'て'])
                || (clause.len() < rest.len() && clause.ends_with(is_hiragana));
            if is_free && VERBAL_NOUNS.iter().any(|verbal| noun.ends_with(verbal)) {
                let reason = format!("“{form}” adds a verb to a noun that is a verb with “する”.");
                findings.push(self.rewrite(&(start..start + form.len()), reason, short));
            }
        }
    }

    /// Finds "各" and "ごと" around the same noun.
    fn each(&self, findings: &mut Vec<Finding>) {
        for range in self.find("ごと") {
            let before = self.before(range.start).trim_end();
            let noun = &before[before.trim_end_matches(is_noun).len()..];
            let Some(position) = noun.rfind('各') else {
                continue;
            };
            let start = self.range.start + before.len() - noun.len() + position;
            let phrase = start..range.end;
            let short = self.text.visible[start + '各'.len_utf8()..range.end].to_owned();
            if short.len() > "ごと".len() {
                let reason = "“各” and “ごと” both mean “each”.".to_owned();
                findings.push(self.rewrite(&phrase, reason, &short));
            }
        }
    }

    fn speculations(&self, findings: &mut Vec<Finding>) {
        for expression in SPECULATIONS {
            for range in self.find(expression) {
                let before = self.before(range.start);
                let after = self.after(range.end);
                let is_question = after.starts_with('か');
                // "たいと思います" is a wordy phrase and not a guess.
                let is_wish = before.ends_with("たい");
                // Inside a sentence, the plain forms can quote another person.
                let is_plain = matches!(*expression, "と思う" | "だろう" | "と思われる");
                let ends_clause = after.is_empty() || after.starts_with(['。', '、', 'が']);
                if !is_question && !is_wish && (ends_clause || !is_plain) {
                    findings.push(self.text.finding(
                        Rule::Speculation,
                        &range,
                        format!("“{expression}” presents the statement as a guess."),
                        "State the fact, or state the condition under which it is true.",
                    ));
                }
            }
        }
    }

    fn double_negatives(&self, findings: &mut Vec<Finding>) {
        for expression in DOUBLE_NEGATIVES {
            for range in self.find(expression) {
                // "少なくはない" contains one negation.
                if !self.before(range.start).ends_with(['少', '危']) {
                    findings.push(self.text.finding(
                        Rule::DoubleNegative,
                        &range,
                        format!("“{expression}” contains two negations that cancel each other."),
                        "Write the positive form, and state the condition or the frequency.",
                    ));
                }
            }
        }
    }

    /// Finds two nouns in a row with the same particle. A verb between them
    /// contains Hiragana, so only the characters of nouns can be between them.
    fn repeated_particles(&self, findings: &mut Vec<Finding>) {
        let visible = self.visible();
        for (position, particle) in visible.char_indices() {
            if !PARTICLES.contains(&particle) {
                continue;
            }
            let (before, after) = (
                visible[..position].trim_end(),
                &visible[position + particle.len_utf8()..],
            );
            let rest = after.trim_start_matches(|character| is_noun(character) || character == ' ');
            let noun = after[..after.len() - rest.len()].trim();
            let Some(end) = rest.strip_prefix(particle) else {
                continue;
            };
            let is_particle = before.ends_with(is_noun)
                && !noun.is_empty()
                && !end.starts_with(is_hiragana)
                && !(particle == 'で'
                    && (before.ends_with(BEFORE_ADVERBIAL_DE)
                        || noun.ends_with(BEFORE_ADVERBIAL_DE)));
            if is_particle {
                let noun_start = before.trim_end_matches(is_noun).len();
                let range =
                    self.range.start + noun_start..self.range.start + visible.len() - end.len();
                findings.push(self.text.finding(
                    Rule::RepeatedParticle,
                    &range,
                    format!("“{particle}” marks two nouns in a row, so their roles are unclear."),
                    "Use “の” or another particle for one of the nouns, or add the missing verb.",
                ));
            }
        }
    }
}

/// Returns the number of characters without spaces.
fn length(text: &str) -> usize {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .count()
}

/// Returns whether a character is typical for a noun.
fn is_noun(character: char) -> bool {
    is_kanji(character)
        || is_katakana(character)
        || character.is_ascii_alphanumeric()
        || matches!(character, LITERAL | '_' | '-')
}

#[cfg(test)]
mod tests {
    use crate::{
        ProseKind, Rule,
        testing::{fixed, found, found_in},
    };

    #[test]
    fn a_long_sentence_has_more_than_60_characters() {
        let text = |count: usize| format!("{}する。", "設".repeat(count - 3));
        assert_eq!(found(Rule::LongSentence, &text(60)), [""; 0]);
        assert_eq!(found(Rule::LongSentence, &text(61)), [text(61)]);
        // Spaces do not count, and the full stop ends the count.
        assert_eq!(
            found(Rule::LongSentence, &text(60).replace('す', " す")),
            [""; 0]
        );
        assert_eq!(found(Rule::LongSentence, &(text(60) + &text(60))), [""; 0]);
        assert_eq!(
            found_in(ProseKind::TableCell, Rule::LongSentence, &text(61)),
            [""; 0]
        );
    }

    #[test]
    fn a_sentence_in_brackets_does_not_make_a_sentence_long() {
        let text = format!("設定（{}する。）を保存する。", "値".repeat(60));
        assert_eq!(found(Rule::LongSentence, &text), [""; 0]);
        let text = format!("設定（{}）を保存する。", "値".repeat(60));
        assert_eq!(found(Rule::LongSentence, &text).len(), 1);
    }

    #[test]
    fn many_commas_separate_clauses() {
        let text = "値を読み、型を調べ、結果を比べ、差を示し、終わる。";
        assert_eq!(found(Rule::ManyCommas, text), [text]);
        for text in [
            "値を読み、型を調べ、結果を比べ、終わる。",
            // A list of nouns has many commas.
            "赤、青、黄、緑、黒、白を選ぶ。",
            // The commas in brackets do not divide the sentence.
            "値を読み（型を調べ、差を示し、比べ、終え）、結果を示す。",
        ] {
            assert_eq!(found(Rule::ManyCommas, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn finds_vague_words() {
        for (text, word) in [
            ("値を適切に設定する。", "適切に"),
            ("設定などを変更する。", "など"),
            ("簡単に使える。", "簡単に"),
            ("できるだけ短くする。", "できるだけ"),
        ] {
            assert_eq!(found(Rule::VagueWord, text), [word], "{text}");
        }
        for text in [
            "不適切な値を拒否する。",
            "JSON などの形式で保存する。",
            "保存など、時間のかかる操作を示す。",
            "簡単に言うと、索引である。",
            "手順が簡単になる。",
            "指定できるだけでなく、変更もできる。",
            "ちょっとした変更である。",
            "「適切に」という語を避ける。",
        ] {
            assert_eq!(found(Rule::VagueWord, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn shortens_wordy_phrases() {
        for (text, new) in [
            ("値を保存することができます。", "値を保存できます。"),
            ("値を保存することができない。", "値を保存できない。"),
            ("設定をすることができる。", "設定できる。"),
            ("値を 1 にすることができる。", "値を 1 にできる。"),
            ("値を保存することが可能です。", "値を保存できます。"),
            ("値を保存することが可能な形式。", "値を保存できる形式。"),
            ("次に検証を行います。", "次に検証します。"),
            ("起動し、確認を行って終わる。", "起動し、確認して終わる。"),
            ("各ファイルごとに設定する。", "ファイルごとに設定する。"),
            ("まず最初に開く。", "最初に開く。"),
        ] {
            assert_eq!(fixed(Rule::WordyPhrase, text), new);
        }
        assert_eq!(
            found(Rule::WordyPhrase, "手順を説明したいと思います。"),
            ["たいと思います"]
        );
    }

    #[test]
    fn keeps_phrases_without_a_shorter_form() {
        for text in [
            "本を読むことができる。",
            "保存することもできる。",
            "次の設定を行う。",
            "作成、更新、削除を行う。",
            "会議を行う。",
            "ファイルごとに設定する。",
            "各種の設定ごとに保存する。",
        ] {
            assert_eq!(found(Rule::WordyPhrase, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn finds_speculation() {
        for (text, expression) in [
            ("正しいと思います。", "と思います"),
            ("失敗するかもしれません。", "かもしれません"),
            ("速いでしょう。", "でしょう"),
            ("速いだろう。", "だろう"),
        ] {
            assert_eq!(found(Rule::Speculation, text), [expression], "{text}");
        }
        for text in [
            "正しいでしょうか。",
            "確かめてみましょう。",
            "必要だと思う人が選ぶ。",
            "手順を説明したいと思います。",
            "「失敗するかもしれません」と表示する。",
        ] {
            assert_eq!(found(Rule::Speculation, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn finds_double_negatives() {
        assert_eq!(
            found(Rule::DoubleNegative, "使えないわけではない。"),
            ["ないわけではない"]
        );
        assert_eq!(
            found(Rule::DoubleNegative, "問題がなくはない。"),
            ["なくはない"]
        );
        for text in [
            "設定しなければならない。",
            "数は少なくはない。",
            "使えるわけではない。",
        ] {
            assert_eq!(found(Rule::DoubleNegative, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn finds_two_nouns_with_the_same_particle() {
        for (text, phrase) in [
            ("画面でファイルを設定を変更する。", "ファイルを設定を"),
            ("本番環境で Docker で動かす。", "本番環境で Docker で"),
            ("利用者が権限が必要な操作。", "利用者が権限が"),
        ] {
            assert_eq!(found(Rule::RepeatedParticle, text), [phrase], "{text}");
        }
        for text in [
            // A verb or a comma is between the particles.
            "ファイルを開く画面を表示する。",
            "設定を、値を保存する。",
            "環境で手動で実行する。",
            "赤を青にする。",
            "本番環境では Docker で動かす。",
            "上がり下がりがある。",
        ] {
            assert_eq!(found(Rule::RepeatedParticle, text), [""; 0], "{text}");
        }
    }
}
