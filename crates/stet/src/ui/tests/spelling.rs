//! The spelling checker in the review.

use stet_macos::Misspelling;
use stet_review::{Rule, Term};

use super::*;

/// Knows all words except two, and gives the answer immediately.
fn install_checker(scene: &mut Scene<'_>) {
    scene.act(|_, cx| {
        let mut environment = Environment::get(cx).clone();
        environment.check_spelling = |text, finish| {
            let mut found: Vec<_> = ["teh", "recieve"]
                .into_iter()
                .flat_map(|word| text.match_indices(word))
                .map(|(start, word)| Misspelling {
                    range: start..start + word.len(),
                    language: "en".into(),
                })
                .collect();
            found.sort_by_key(|word| word.range.start);
            finish(found);
        };
        environment.guess_words = |word, _| match word {
            "teh" => vec!["the".into(), "tech".into()],
            _ => vec!["receive".into()],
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
