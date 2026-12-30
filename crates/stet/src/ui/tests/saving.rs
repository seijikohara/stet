//! The ways to close a document. No way loses a text of the user.

use super::*;

impl Scene<'_> {
    /// Performs a step without the tasks that it starts.
    pub(super) fn step(&mut self, act: impl FnOnce(&mut Window, &mut App)) {
        let update = |_: gpui_kit::AnyView, window: &mut Window, cx: &mut App| {
            window.draw(cx).clear(cx);
            act(window, cx);
        };
        self.cx.update_window(self.window, update).unwrap();
    }

    fn quit(window: &mut Window, cx: &mut App) {
        window.dispatch_action(Box::new(actions::Quit), cx);
    }

    pub(super) fn is_open(&mut self) -> bool {
        self.cx.update_window(self.window, |_, _, _| {}).is_ok()
    }

    fn has_question(&mut self) -> bool {
        self.act(|window, cx| window.has_active_dialog(cx))
    }

    fn state(&mut self) -> SaveState {
        self.tab(|tab, _| tab.state().clone())
    }

    fn conflicts(&mut self) -> usize {
        self.tab(|tab, cx| tab.conflicts(cx).len())
    }

    /// Changes the first line of a document while another application changes it too.
    pub(super) fn cause_conflict(&mut self, name: &str) {
        self.open(name, "The");
        write(&self.path(name), "Their text.\n");
        self.input("My ");
        assert_eq!(self.conflicts(), 1);
    }

    /// Answers the dialog for the name of a file.
    fn choose(&mut self, path: Option<PathBuf>) {
        self.cx.simulate_new_path_selection(|_| path);
        self.act(|_, _| {});
    }
}

/// Runs a step while nobody can write to a folder.
pub(super) fn while_read_only<R>(folder: &Path, act: impl FnOnce() -> R) -> R {
    let writable = fs::metadata(folder).unwrap().permissions();
    let mut closed = writable.clone();
    closed.set_readonly(true);
    fs::set_permissions(folder, closed).unwrap();
    let result = act();
    fs::set_permissions(folder, writable).unwrap();
    result
}

#[gpui_kit::test]
fn save_creates_a_deleted_file_again_before_the_document_closes(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    for keys in ["cmd-w", "cmd-q"] {
        scene.open("a.md", "One");
        fs::remove_file(scene.path("a.md")).unwrap();
        scene.press("cmd-r");
        assert_eq!(scene.state(), SaveState::Missing, "{keys}");
        // The document has no change, but no file contains its text.
        assert!(scene.tab(Tab::is_modified), "{keys}");
        scene.press(keys);
        assert!(scene.has_question(), "{keys}");
        scene.act_now(|window, cx| window.click("save", cx));
        assert_eq!(scene.read("a.md"), "One.\n", "{keys}");
    }
    assert!(!scene.is_open());
}

#[gpui_kit::test]
fn a_draft_stays_until_its_file_exists(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("sub/a.md", "One.\n")]);
    scene.press("cmd-n");
    scene.input("A long essay");
    let draft = scene.tab(|tab, _| tab.path().to_owned());
    let (folder, new) = (scene.path("sub"), scene.path("sub/new.md"));
    while_read_only(&folder, || {
        scene.press("cmd-w");
        scene.click("save");
        scene.choose(Some(new.clone()));
    });
    assert!(!new.exists());
    assert_eq!(fs::read_to_string(&draft).unwrap(), "A long essay");
    assert_eq!(scene.names(), ["Untitled"]);
    // The app continues to save the draft.
    scene.input(", and more");
    assert_eq!(fs::read_to_string(&draft).unwrap(), scene.text());
    scene.press("cmd-w");
    assert!(scene.has_question());
    scene.click("save");
    scene.choose(Some(new.clone()));
    assert_eq!(fs::read_to_string(&new).unwrap(), "A long essay, and more");
    assert!(!draft.exists());
    assert!(scene.names().is_empty());
}

#[gpui_kit::test]
fn a_new_name_during_a_save_gets_the_complete_text(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.press("cmd-n");
    let new = scene.path("new.md");
    let shell = scene.shell.clone();
    let (draft, path) = (scene.tab(|tab, _| tab.path().to_owned()), new.clone());
    scene.step(|window, cx| window.input("One", cx));
    scene.step(|_, cx| {
        let workspace = shell.read(cx).workspace().clone();
        let tab = workspace.read(cx).active().unwrap().clone();
        tab.update(cx, |tab, cx| {
            tab.save(cx);
            drop(tab.save_as(path, cx));
        });
    });
    scene.step(|window, cx| window.input(" two", cx));
    scene.act(|_, _| {});
    assert_eq!(fs::read_to_string(&new).unwrap(), "One two");
    assert!(!scene.tab(Tab::is_modified));
    assert!(!draft.exists());
}

#[gpui_kit::test]
fn a_second_quit_waits_for_the_save(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    scene.step(|window, cx| {
        window.input("Not ", cx);
        Scene::quit(window, cx);
    });
    scene.step(Scene::quit);
    assert_eq!(scene.read("a.md"), "One.\n");
    assert!(scene.is_open());
    scene.cx.run_until_parked();
    assert_eq!(scene.read("a.md"), "Not One.\n");
    assert!(!scene.is_open());
}

#[gpui_kit::test]
fn the_text_of_the_last_moment_is_in_the_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    scene.step(|window, cx| {
        window.input("Not ", cx);
        Scene::quit(window, cx);
    });
    // The save has the text of its start.
    scene.step(|window, cx| window.input("only ", cx));
    scene.cx.run_until_parked();
    assert_eq!(scene.read("a.md"), "Not only One.\n");
    assert!(!scene.is_open());
}

#[gpui_kit::test]
fn a_document_that_comes_during_the_last_save_is_on_the_disk(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    scene.step(|window, cx| {
        window.input("Not ", cx);
        Scene::quit(window, cx);
    });
    scene.step(|window, cx| window.press("cmd-n", cx));
    scene.step(|window, cx| window.input("An idea", cx));
    let draft = scene.tab(|tab, _| tab.path().to_owned());
    assert!(!draft.exists());
    scene.cx.run_until_parked();
    assert_eq!(scene.read("a.md"), "Not One.\n");
    assert_eq!(fs::read_to_string(&draft).unwrap(), "An idea");
    assert!(!scene.is_open());
}

#[gpui_kit::test]
fn a_document_that_comes_during_the_last_save_keeps_the_earlier_answer(cx: &mut TestAppContext) {
    for (button, expected) in [("save", "Not B.\n"), ("discard", "B.\n")] {
        let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("b.md", "B.\n")]);
        scene.change(|values| values.saves_automatically = false);
        scene.open("a.md", "One");
        scene.input("Not ");
        scene.press("cmd-n");
        scene.act_now(|window, cx| {
            window.input("An idea", cx);
            Scene::quit(window, cx);
        });
        let (path, shell) = (scene.path("b.md"), scene.shell.clone());
        let workspace = scene.cx.update(|cx| shell.read(cx).workspace().clone());
        scene.step(|window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.open_file(path, Target::Range(0..0), window, cx);
            });
        });
        // The draft needs a save after the answer about the first document.
        scene.step(|window, cx| window.click("discard", cx));
        while scene.cx.update(|cx| workspace.read(cx).tabs().count()) < 3 {
            assert!(scene.cx.executor().tick());
        }
        scene.step(|window, cx| window.input("Not ", cx));
        scene.cx.run_until_parked();
        assert!(scene.has_question(), "{button}");
        assert_eq!(scene.read("b.md"), "B.\n");
        scene.act_now(|window, cx| window.click(button, cx));
        assert!(!scene.is_open(), "{button}");
        assert_eq!(scene.read("b.md"), expected);
        // The second answer is not about the first document.
        assert_eq!(scene.read("a.md"), "One.\n", "{button}");
    }
}

#[gpui_kit::test]
fn a_conflict_stops_the_end_of_the_app(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "The text.\n"), ("b.md", "B.\n")]);
    scene.open("a.md", "The");
    write(&scene.path("a.md"), "Their text.\n");
    scene.act_now(|window, cx| window.input("My ", cx));
    // The band of the document has to explain the problem.
    scene.step(|window, cx| window.press("cmd-n", cx));
    scene.act_now(Scene::quit);
    assert!(scene.is_open());
    assert_eq!(scene.conflicts(), 1);
    // The next command asks, and it does not close the window.
    scene.act_now(Scene::quit);
    assert!(scene.has_question());
    scene.click("cancel");
    assert_eq!(scene.read("a.md"), "Their text.\n");
    // A decision does not continue the old command.
    scene.act_now(|window, cx| window.click("ours", cx));
    assert_eq!(scene.read("a.md"), "My The text.\n");
    assert!(scene.is_open());
}

#[gpui_kit::test]
fn only_the_user_decides_a_conflict(cx: &mut TestAppContext) {
    let files = [("a.md", "The text.\n"), ("b.md", "B.\n")];
    for (button, expected) in [
        ("save", "My The text.\n"),
        ("discard", "Their text.\n"),
        ("cancel", "Their text.\n"),
    ] {
        for keys in ["cmd-w", "cmd-q"] {
            let mut scene = Scene::new(cx, &files);
            scene.open("b.md", "B");
            scene.cause_conflict("a.md");
            scene.press("ctrl-tab ctrl-tab");
            assert_eq!(scene.read("a.md"), "Their text.\n");
            assert_eq!(scene.conflicts(), 1);
            scene.press(keys);
            assert!(scene.has_question(), "{button} {keys}");
            scene.act_now(|window, cx| window.click(button, cx));
            assert_eq!(scene.read("a.md"), expected, "{button} {keys}");
            let is_open = button == "cancel" || keys == "cmd-w";
            assert_eq!(scene.is_open(), is_open, "{button} {keys}");
        }
    }
}

#[gpui_kit::test]
fn a_command_to_save_does_not_hide_a_conflict(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "The text.\n")]);
    scene.cause_conflict("a.md");
    scene.press("cmd-s cmd-w");
    // The version of the other application is only in this window.
    assert!(scene.has_question());
    scene.click("cancel");
    scene.click("theirs");
    assert_eq!(scene.read("a.md"), "Their text.\n");
}

#[gpui_kit::test]
fn dont_save_has_an_effect_only_on_the_documents_of_the_question(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.change(|values| values.saves_automatically = false);
    scene.open("a.md", "One");
    scene.input("Not ");
    scene.press("cmd-n");
    scene.input("An idea");
    let draft = scene.tab(|tab, _| tab.path().to_owned());
    scene.act_now(|window, cx| {
        window.input(" with more", cx);
        Scene::quit(window, cx);
    });
    scene.act_now(|window, cx| window.click("discard", cx));
    assert!(!scene.is_open());
    assert_eq!(scene.read("a.md"), "One.\n");
    assert_eq!(fs::read_to_string(&draft).unwrap(), "An idea with more");
}

#[gpui_kit::test]
fn a_draft_that_is_not_writable_stops_the_end_of_the_app(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.press("cmd-n");
    scene.input("An idea");
    let drafts = scene.tab(|tab, _| tab.path().parent().unwrap().to_owned());
    while_read_only(&drafts, || {
        scene.act_now(|window, cx| {
            window.input(" with more", cx);
            Scene::quit(window, cx);
        });
    });
    assert!(scene.is_open());
    assert_eq!(scene.text(), "An idea with more");
}

#[gpui_kit::test]
fn a_canceled_name_does_not_close_the_document_later(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.press("cmd-n");
    scene.input("An idea");
    scene.press("cmd-w");
    scene.click("save");
    scene.choose(None);
    assert_eq!(scene.names(), ["Untitled"]);
    scene.press("cmd-s");
    let path = scene.path("new.md");
    scene.choose(Some(path));
    assert_eq!(scene.names(), ["new.md"]);
}
