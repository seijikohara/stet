//! The start of the app with the documents of the last session.

use stet_core::document::{Encoding, KnownEncoding};

use super::{
    encodings::{CONVERTED, JOB, ROMANIAN, SHORT_TEXTS, encoded},
    *,
};
use crate::settings::SavedTab;

/// The app opened the documents after this time.
const RESTORED: Duration = Duration::from_secs(20);

impl Scene<'_> {
    pub(super) fn quit_at_once(&mut self) {
        let quit = |_: gpui_kit::AnyView, window: &mut Window, cx: &mut App| {
            window.draw(cx).clear(cx);
            window.dispatch_action(Box::new(actions::Quit), cx);
        };
        self.cx.update_window(self.window, quit).unwrap();
        self.cx.run_until_parked();
        assert!(self.cx.update_window(self.window, |_, _, _| {}).is_err());
    }

    pub(super) fn start(&mut self) {
        (self.window, self.shell) = open_window(self.cx);
    }

    pub(super) fn finish_start(&mut self) {
        self.act(|_, _| {});
        self.cx.executor().advance_clock(RESTORED);
        self.cx.run_until_parked();
    }

    fn drafts(&mut self) -> PathBuf {
        self.cx.update(|cx| Environment::get(cx).drafts())
    }

    fn mark(&mut self) -> PathBuf {
        self.cx.update(|cx| Environment::get(cx).restore_mark())
    }

    fn saved_tabs(&mut self) -> Vec<SavedTab> {
        self.cx.update(|cx| Settings::get(cx).tabs.clone())
    }
}

#[gpui_kit::test]
fn a_quick_quit_keeps_the_list_of_the_documents(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    scene.press("cmd-n");
    scene.input("An idea");
    let saved = scene.saved_tabs();
    assert_eq!(saved.len(), 2);
    scene.quit_at_once();
    scene.start();
    scene.quit_at_once();
    assert_eq!(scene.saved_tabs(), saved);
    scene.start();
    scene.finish_start();
    assert_eq!(scene.names(), ["a.md", "Untitled"]);
}

#[gpui_kit::test]
fn the_app_remembers_the_encoding_of_a_document(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("b.md", "")]);
    // The bytes are also valid in Shift_JIS, and the last two texts are valid in UTF-8.
    let texts = ["あ", "店名", "他"];
    for text in texts {
        let path = scene.path(&format!("{text}.md"));
        fs::write(&path, encoded(text, Encoding::EucJp)).unwrap();
        scene.open_as(&format!("{text}.md"), Encoding::EucJp);
    }
    let saved = serde_json::to_string(&scene.saved_tabs()).unwrap();
    let saved: Vec<SavedTab> = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved, scene.saved_tabs());
    scene.quit_at_once();
    scene.start();
    scene.finish_start();
    assert_eq!(scene.names(), texts.map(|text| format!("{text}.md")));
    for (index, text) in texts.into_iter().enumerate() {
        scene.workspace(|workspace, _, cx| workspace.activate(index, cx));
        assert_eq!(scene.text(), text);
    }
}

/// `作業: 店名` in EUC-JP.
const TASK: &[u8] = b"\xBA\xEE\xB6\xC8: \xC5\xB9\xCC\xBE\n";

#[gpui_kit::test]
fn a_discarded_conversion_does_not_change_the_encoding(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "")]);
    scene.change(|values| values.saves_automatically = false);
    let (bytes, encoding) = SHORT_TEXTS[0];
    fs::write(scene.path("a.md"), bytes).unwrap();
    scene.open_as("a.md", encoding);
    scene.dispatch(actions::ConvertToUtf8);
    assert_eq!(scene.encoding(), Encoding::Utf8);
    scene.act(|window, cx| window.dispatch_action(Box::new(actions::Quit), cx));
    scene.act_now(|window, cx| window.click("discard", cx));
    scene.start();
    scene.finish_start();
    assert!(!scene.asks());
    assert_eq!(scene.names(), ["a.md"]);
    assert_eq!(scene.text(), "job: 店名\n");
    assert_eq!(scene.encoding(), encoding);
    assert_eq!(scene.replace_and_undo("a.md", "作業"), TASK);
    assert_eq!(scene.bytes("a.md"), bytes);
}

#[gpui_kit::test]
fn a_conversion_ends_with_the_app(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "")]);
    scene.change(|values| values.saves_automatically = false);
    let (bytes, encoding) = SHORT_TEXTS[0];
    fs::write(scene.path("a.md"), bytes).unwrap();
    scene.open_as("a.md", encoding);
    scene.dispatch(actions::ConvertToUtf8);
    scene.input("ș ");
    // The save of the draft also saves the list of the documents.
    scene.press("cmd-n");
    scene.input("ș");
    // macOS ends the app without a question.
    let close = |_: gpui_kit::AnyView, window: &mut Window, _: &mut App| window.remove_window();
    scene.cx.update_window(scene.window, close).unwrap();
    scene.start();
    scene.finish_start();
    assert!(!scene.asks());
    assert_eq!(scene.names(), ["a.md", "Untitled"]);
    assert_eq!(
        (scene.text().as_str(), scene.encoding()),
        ("ș", Encoding::Utf8)
    );
    scene.workspace(|workspace, _, cx| workspace.activate(0, cx));
    assert_eq!(scene.text(), "job: 店名\n");
    assert_eq!(scene.encoding(), encoding);
    assert_eq!(scene.bytes("a.md"), bytes);
}

#[gpui_kit::test]
fn the_start_finds_the_encoding_of_a_changed_file_again(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "")]);
    let (bytes, encoding) = SHORT_TEXTS[0];
    fs::write(scene.path("a.md"), bytes).unwrap();
    scene.open_as("a.md", encoding);
    scene.quit_at_once();
    write(&scene.path("a.md"), CONVERTED);
    scene.start();
    scene.finish_start();
    assert!(!scene.asks());
    assert_eq!(scene.text(), CONVERTED);
    assert_eq!(scene.encoding(), Encoding::Utf8);
    scene.quit_at_once();
    write(&scene.path("a.md"), ROMANIAN);
    scene.start();
    scene.finish_start();
    assert!(scene.asks());
    assert!(scene.names().is_empty());
}

#[gpui_kit::test]
fn an_uncertain_file_of_the_last_session_is_a_problem(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "job\n")]);
    // The bytes decide the encoding, so the app does not remember it.
    scene.open_bytes("a.md", &encoded("これは他 job\n", Encoding::EucJp));
    scene.quit_at_once();
    fs::write(scene.path("a.md"), JOB).unwrap();
    scene.start();
    scene.finish_start();
    assert!(scene.asks());
    assert_eq!(scene.problems(), ["a.md"]);
    scene.click("cancel");
    assert_eq!(scene.replace_and_undo("a.md", "作業"), JOB);
}

#[test]
fn a_document_of_an_older_version_has_utf_8() {
    let saved = r#"{ "path": "/a.md", "is_draft": false, "position": 1 }"#;
    let saved: SavedTab = serde_json::from_str(saved).unwrap();
    assert_eq!(saved.known, KnownEncoding::default());
}

#[gpui_kit::test]
fn a_draft_outside_the_list_opens(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    let drafts = scene.drafts();
    write(&drafts.join("Untitled 3.md"), "An idea");
    write(&drafts.join("Notes.md"), "Another idea");
    // The user deleted the text, or the app ended during a save.
    write(&drafts.join("Untitled 4.md"), "");
    write(&drafts.join(".stet-1.md"), "Half");
    scene.quit_at_once();
    scene.start();
    scene.finish_start();
    assert_eq!(scene.names(), ["a.md", "Notes", "Untitled 3"]);
    assert_eq!(scene.saved_tabs().len(), 3);
    // The document of the last session stays in front.
    assert_eq!(scene.text(), "One.\n");
}

#[gpui_kit::test]
fn a_mark_exists_only_while_the_documents_open(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    let mark = scene.mark();
    for _ in 0..2 {
        scene.quit_at_once();
        scene.start();
        assert!(mark.exists());
        scene.act(|_, _| {});
        // The window draws the documents, and the review reads them.
        assert_eq!(scene.names(), ["a.md"]);
        assert!(mark.exists());
        scene.finish_start();
        assert!(!mark.exists());
    }
    // The user can quit before the time ends.
    scene.quit_at_once();
    scene.start();
    scene.quit_at_once();
    assert!(!mark.exists());
}

#[gpui_kit::test]
fn no_mark_stays_after_a_logout_during_the_start(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    let mark = scene.mark();
    scene.quit_at_once();
    scene.start();
    let question = scene.question();
    scene.act_now(|_, _| {});
    assert!(mark.exists());
    // macOS ends the process immediately after the answer, so no task runs.
    assert!(question.can_quit());
    assert!(!mark.exists());
}

#[gpui_kit::test]
fn after_a_crash_the_app_starts_without_the_documents(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("b.md", "Two.\n")]);
    scene.open("a.md", "One");
    scene.press("cmd-n");
    scene.input("An idea");
    let (mark, saved) = (scene.mark(), scene.saved_tabs());
    scene.quit_at_once();
    write(&mark, "");
    scene.start();
    scene.finish_start();
    assert!(scene.names().is_empty());
    assert!(scene.workspace(|workspace, _, _| workspace.folder().is_none()));
    assert!(!mark.exists());
    // The next start tries again if the user opens nothing.
    assert_eq!(scene.saved_tabs(), saved);
    scene.open("b.md", "Two");
    scene.click("open-again");
    assert_eq!(scene.names(), ["b.md", "a.md", "Untitled"]);
    assert!(scene.workspace(|workspace, _, _| workspace.folder().is_some()));
    assert_eq!(scene.saved_tabs().len(), 3);
}
