//! A decision between two versions changes only the lines of the conflict.

use super::*;

const TEXT: &str = "job first\n\nThe text.\n\nKeep this line.\n\njob last\n";

/// The version that another application writes.
fn theirs() -> String {
    TEXT.replace("The text", "Their text")
}

impl<'a> Scene<'a> {
    /// Opens a document where both sides changed the line "The text.".
    fn with_conflict(cx: &'a mut TestAppContext) -> Self {
        let mut scene = Scene::new(cx, &[("a.md", TEXT)]);
        scene.open("a.md", "The");
        write(&scene.path("a.md"), &theirs());
        scene.input("My ");
        assert_eq!(scene.text(), TEXT.replace("The", "My The"));
        scene
    }

    /// Selects the version of the other application, and compares the document and the
    /// file with the text.
    fn expect_with_their_version(&mut self, expected: &str) {
        self.click("theirs");
        assert_eq!(self.text(), expected);
        assert_eq!(self.read("a.md"), expected);
    }

    fn replace_all(&mut self, query: &str, new_text: &str) {
        self.press("alt-cmd-f");
        self.input(query);
        self.press("alt-cmd-f");
        self.input(new_text);
        self.click("replace-all");
    }
}

#[gpui_kit::test]
fn a_replacement_of_all_results_keeps_the_lines_around_a_conflict(cx: &mut TestAppContext) {
    let mut scene = Scene::with_conflict(cx);
    scene.replace_all("job", "task");
    scene.expect_with_their_version(&theirs().replace("job", "task"));
}

#[gpui_kit::test]
fn a_replacement_in_a_conflict_keeps_the_other_lines(cx: &mut TestAppContext) {
    let mut scene = Scene::with_conflict(cx);
    // The query also has a result in the version of the user.
    scene.replace_all("t", "T");
    scene.expect_with_their_version("job firsT\n\nTheir text.\n\nKeep This line.\n\njob lasT\n");
}

#[gpui_kit::test]
fn several_changes_of_another_application_keep_the_lines_around_a_conflict(
    cx: &mut TestAppContext,
) {
    let mut scene = Scene::with_conflict(cx);
    write(&scene.path("a.md"), &theirs().replace("job", "task"));
    scene.press("cmd-r");
    scene.expect_with_their_version(&theirs().replace("job", "task"));
}

#[gpui_kit::test]
fn an_undo_at_several_places_keeps_the_lines_around_a_conflict(cx: &mut TestAppContext) {
    for (keys, expected) in [
        ("cmd-z", theirs()),
        ("cmd-z shift-cmd-z", theirs().replace("job", "task")),
    ] {
        let mut scene = Scene::with_conflict(cx);
        scene.replace_all("job", "task");
        scene.press("escape");
        scene.press(keys);
        scene.expect_with_their_version(&expected);
    }
}

#[gpui_kit::test]
fn the_text_after_a_conflict_does_not_belong_to_it(cx: &mut TestAppContext) {
    let mut scene = Scene::with_conflict(cx);
    // The insertion point is at the start of the line after the conflict.
    scene.press("home down");
    scene.input("A new line.");
    scene.expect_with_their_version(&theirs().replacen("text.\n", "text.\nA new line.", 1));
}

#[gpui_kit::test]
fn a_new_text_for_the_whole_document_stays(cx: &mut TestAppContext) {
    let mut scene = Scene::with_conflict(cx);
    scene.press("cmd-a");
    scene.input("New");
    scene.click("theirs");
    assert!(scene.text().contains("New"), "{:?}", scene.text());
    // The conflict has its old place again after an undo.
    let mut scene = Scene::with_conflict(cx);
    scene.press("cmd-a backspace cmd-z");
    scene.expect_with_their_version(&theirs());
}
