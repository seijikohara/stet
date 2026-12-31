//! The spelling checker in the review.

use std::cell::RefCell;

use stet_macos::Misspelling;
use stet_review::{Rule, Term};

use super::*;
use crate::environment::SpellingAnswer;

thread_local! {
    /// The words for which the app asked for suggestions, with their languages.
    static GUESSED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// The requests without an answer.
    static REQUESTS: RefCell<Vec<(String, SpellingAnswer)>> = const { RefCell::new(Vec::new()) };
}

/// Knows all words except two.
fn find_words(text: &str) -> Vec<Misspelling> {
    let mut found: Vec<_> = ["teh", "recieve"]
        .into_iter()
        .flat_map(|word| text.match_indices(word))
        .map(|(start, word)| Misspelling {
            range: start..start + word.len(),
            language: "en".into(),
        })
        .collect();
    found.sort_by_key(|word| word.range.start);
    found
}

/// Installs a checker that gives its answer immediately.
fn install_checker(scene: &mut Scene<'_>) {
    scene.act(|_, cx| {
        let mut environment = Environment::get(cx).clone();
        environment.check_spelling = |text, finish| finish(find_words(text));
        environment.guess_words = |word, language| {
            GUESSED.with_borrow_mut(|words| words.push((word.into(), language.into())));
            match word {
                "teh" => vec!["the".into(), "tech".into()],
                _ => vec!["receive".into()],
            }
        };
        cx.set_global(environment);
    });
}

fn unknown(scene: &mut Scene<'_>) -> Vec<String> {
    scene.tab(|tab, cx| {
        let text = tab.editor().read(cx).document().text();
        let notes = tab.notes().iter();
        notes
            .filter(|note| note.finding.rule == Rule::Spelling)
            .map(|note| text[note.finding.range.clone()].to_owned())
            .collect()
    })
}

const TEXT: &str = "Open teh file, and simply recieve it with `teh`.\n\n> A quoted teh.\n\n\
                    <https://example.com/teh> [link](teh.md)\n\n設定の teh を保存する。\n";

#[gpui_kit::test]
fn a_suggestion_replaces_the_unknown_word(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", TEXT)]);
    install_checker(&mut scene);
    scene.open("a.md", "Open");
    assert_eq!(unknown(&mut scene), [""; 0], "the check is off at first");
    scene.change(|values| values.checks_spelling = true);
    assert_eq!(unknown(&mut scene), ["teh", "recieve"]);

    scene.press("cmd-;");
    assert_eq!(scene.selected(), "teh");
    scene.click(("replacement", 0_usize));
    assert!(
        scene
            .text()
            .starts_with("Open the file, and simply recieve")
    );
    assert_eq!(unknown(&mut scene), ["recieve"]);
    // The finding between the words belongs to another rule.
    scene.press("cmd-; cmd-; cmd-enter");
    assert_eq!(unknown(&mut scene), [""; 0]);
    assert!(
        scene
            .text()
            .starts_with("Open the file, and simply receive it")
    );
    scene.dispatch(input::Undo);
    assert_eq!(unknown(&mut scene), ["recieve"]);

    scene.change(|values| values.checks_spelling = false);
    assert_eq!(unknown(&mut scene), [""; 0]);
}

#[gpui_kit::test]
fn a_kept_word_and_an_own_word_are_correct(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "Open teh file.\n\nThey recieve it.\n")]);
    install_checker(&mut scene);
    scene.change(|values| values.checks_spelling = true);
    scene.open("a.md", "Open");
    scene.press("cmd-; alt-cmd-enter");
    let kept = scene.tab(|tab, _| {
        tab.notes()
            .iter()
            .map(|note| note.is_kept)
            .collect::<Vec<_>>()
    });
    assert_eq!(kept, [true, false]);
    scene.change(|values| {
        let word = || "recieve".to_owned();
        values.review.glossary.push(Term {
            avoid: word(),
            prefer: word(),
        });
    });
    assert_eq!(unknown(&mut scene), ["teh"]);
}

#[gpui_kit::test]
fn the_app_asks_for_suggestions_when_a_card_opens(cx: &mut TestAppContext) {
    let text = "Open teh file.\n\nRead teh text.\n\nThey recieve it.\n";
    let mut scene = Scene::new(cx, &[("a.md", text)]);
    install_checker(&mut scene);
    scene.change(|values| values.checks_spelling = true);
    scene.open("a.md", "Open");
    let kinds = |scene: &mut Scene<'_>| {
        scene.tab(|tab, _| {
            let notes = tab.notes().iter();
            notes.map(crate::model::Note::kind).collect::<Vec<_>>()
        })
    };
    let before = kinds(&mut scene);
    assert_eq!(before.len(), 3);
    assert_eq!(GUESSED.take(), []);
    // The second card shows the same word.
    scene.press("cmd-;");
    scene.act(|window, _| assert!(window.try_find(("replacement", 1_usize)).is_some()));
    scene.press("cmd-;");
    scene.act(|window, _| assert!(window.try_find(("replacement", 1_usize)).is_some()));
    assert_eq!(GUESSED.take(), [("teh".to_owned(), "en".to_owned())]);
    assert_eq!(kinds(&mut scene), before, "the marks in the margin stay");
    // The suggestions stay after a change of another paragraph.
    scene.open("a.md", "Open");
    scene.input("Now ");
    scene.press("cmd-;");
    scene.act(|window, _| assert!(window.try_find(("replacement", 1_usize)).is_some()));
    assert_eq!(GUESSED.take(), []);
    // The command also works without an open card.
    scene.press("escape");
    scene.open("a.md", "recieve");
    scene.press("cmd-enter");
    assert!(scene.text().ends_with("They receive it.\n"));
    assert_eq!(GUESSED.take(), [("recieve".to_owned(), "en".to_owned())]);
}

#[gpui_kit::test]
fn an_answer_for_an_older_text_has_no_effect(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "Open teh file.\n")]);
    scene.act(|_, cx| {
        let mut environment = Environment::get(cx).clone();
        environment.check_spelling = |text, finish| {
            REQUESTS.with_borrow_mut(|requests| requests.push((text.into(), finish)));
        };
        cx.set_global(environment);
    });
    scene.change(|values| values.checks_spelling = true);
    scene.open("a.md", "Open");
    let mut requests = REQUESTS.take();
    let (old, answer) = requests.pop().unwrap();
    assert_eq!(old, "Open teh file.\n\n");
    scene.act_now(|window, cx| window.input("Please ", cx));
    scene.act_now(|_, _| answer(find_words(&old)));
    assert_eq!(unknown(&mut scene), [""; 0]);

    scene.act(|_, _| {});
    let (new, answer) = REQUESTS.take().pop().unwrap();
    assert_eq!(new, "Please Open teh file.\n\n");
    scene.act(|_, _| answer(find_words(&new)));
    assert_eq!(unknown(&mut scene), ["teh"]);
}
