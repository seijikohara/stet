//! The texts that VoiceOver reads.

use super::*;

impl Scene<'_> {
    /// Returns the names, the values, and the descriptions that VoiceOver reads.
    fn spoken(&mut self) -> Vec<String> {
        let window = self.window;
        gpui_kit::VisualTestContext::from_window(window, self.cx)
            .simulate_accessibility_activation();
        // The function `act` draws the window before the step.
        let tree = self.act(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree["nodes"].as_object().unwrap().values();
        nodes
            .flat_map(|node| {
                ["label", "value", "description"].map(|key| node["aria"][key].as_str())
            })
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    fn expect_spoken(&mut self, texts: &[&str]) {
        let spoken = self.spoken();
        for text in texts {
            assert!(
                spoken.iter().any(|spoken| spoken == text),
                "VoiceOver does not read {text:?}: {spoken:#?}"
            );
        }
    }
}

#[gpui_kit::test]
fn voiceover_reads_the_texts_around_the_document(cx: &mut TestAppContext) {
    let text = "In order to start, read [the page](../b.md).\n";
    let mut scene = Scene::new(cx, &[("sub/a.md", text), ("b.md", "Two.\n")]);
    scene.expect_spoken(&[
        "No document is open",
        "Select a file on the left, or create a document.",
        "2 documents",
    ]);
    scene.change(|values| values.saves_automatically = false);
    scene.open("sub/a.md", "In order");
    scene.input("Now. ");
    scene.expect_spoken(&[
        "a.md",
        "sub",
        "Edited",
        "8 words",
        "Line 1, column 6",
        "UTF-8",
    ]);
    // The row names the reason, and the description is the marked text.
    scene.expect_spoken(&[
        "All 1",
        "“In order to” uses 3 words for a short idea.",
        "In order to",
    ]);
    scene.press("cmd-;");
    scene.expect_spoken(&["Write “To”.", "To", "Wordy phrases"]);
    scene.press("escape cmd-3");
    scene.expect_spoken(&["No broken links", "Every link in this folder has a target."]);
    scene.press("shift-cmd-f");
    scene.input("Two");
    scene.expect_spoken(&["b.md, 1 line", "Expanded", "Line 1: Two."]);
}

#[gpui_kit::test]
fn voiceover_reads_the_texts_of_the_settings(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One line.\n")]);
    scene.change(|values| {
        values.review.glossary = vec![stet_review::Term {
            avoid: "job runner".into(),
            prefer: "scheduler".into(),
        }];
    });
    scene.press("cmd-,");
    let size = scene.act(|_, cx| Settings::get(cx).text_size.to_string());
    scene.expect_spoken(&[
        "Text size",
        "The size of the text in a document.",
        &size,
        "Stet saves a document one second after your last change.",
    ]);
    scene.click_name("Review");
    // The list of the pages contains the titles of the groups.
    scene.expect_spoken(&["Languages", "Spelling", "Glossary", "Kept places"]);
    scene.expect_spoken(&["Reviews the paragraphs in English."]);
    scene.press("escape cmd-,");
    scene.input("glossary");
    scene.expect_spoken(&["job runner", "scheduler"]);
}

#[gpui_kit::test]
fn voiceover_reads_the_rows_of_the_command_palette(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("sub/a.md", "One line.\n")]);
    scene.press("cmd-k");
    // The first row also names the group.
    scene.expect_spoken(&["New document, ⌘N, File", "Go to file…, ⌘P"]);
    scene.input("no such command");
    scene.expect_spoken(&["Nothing matches the search"]);
    scene.press("escape escape cmd-p");
    scene.expect_spoken(&["a.md, sub, Documents"]);
    scene.press("escape");
    scene.open("sub/a.md", "One");
    scene.input("# First\n\n##\n\n");
    scene.press("shift-cmd-o");
    scene.expect_spoken(&["First, #, Headings", "Empty heading, ##"]);
    scene.press("escape");
    scene.dispatch(actions::SwitchFolder);
    // The row also contains the path of the temporary folder.
    let spoken = scene.spoken();
    let is_current =
        |text: &String| text.starts_with("docs, ") && text.ends_with(", Current, Folders");
    assert!(spoken.iter().any(is_current), "{spoken:#?}");
}

#[gpui_kit::test]
fn voiceover_reads_the_dialogs_and_the_messages(cx: &mut TestAppContext) {
    let files = [("a.md", "Two [jobs](b.md).\n"), ("b.md", "One.\n")];
    let mut scene = Scene::new(cx, &files);
    scene.change(|values| values.saves_automatically = false);
    scene.open("b.md", "One");
    scene.dispatch(actions::Rename);
    scene.input("c");
    scene.expect_spoken(&[
        "Stet also changes the links in 1 document.",
        "a.md",
        "1 link",
    ]);
    scene.press("escape");
    scene.input("Not ");
    scene.press("cmd-w");
    scene
        .expect_spoken(&["Your changes are not in a file. They are lost if you do not save them."]);
    scene.press("escape");
    scene.dispatch(actions::CopyHtml);
    scene.expect_spoken(&["Copied as HTML"]);
}
