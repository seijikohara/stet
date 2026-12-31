//! The end of the app through macOS: the Dock, a logout, and a restart. AppKit ends the
//! process immediately after the answer, so these tests run no task before they look.

use super::{files::change_mode, saving::while_read_only, *};
use crate::quit::QuitQuestion;

/// The number of attempts of the test scheduler before the time of the last save ends.
/// The default is a random number, which can be too small for a save.
const ENOUGH_TICKS: usize = 1000;

impl Scene<'_> {
    pub(super) fn question(&mut self) -> QuitQuestion {
        let question = QuitQuestion::default();
        let (window, shell) = (self.window, self.shell.clone());
        self.cx.update(|cx| question.follow(window, &shell, cx));
        self.set_ticks(ENOUGH_TICKS);
        question
    }

    fn set_ticks(&mut self, ticks: usize) {
        self.cx.executor().set_block_on_ticks(ticks..=ticks);
    }

    /// Changes the setting for the automatic save, and types a text into a document.
    fn change_without_save(&mut self, name: &str) {
        self.change(|values| values.saves_automatically = false);
        self.open(name, "One");
        self.input("Not ");
    }
}

#[test]
fn the_delegate_of_gpui_accepts_the_question() {
    assert!(stet_macos::ask_before_quit(|| true));
}

#[gpui_kit::test]
fn macos_gets_its_answer_after_the_save(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    let question = scene.question();
    scene.open("a.md", "One");
    scene.step(|window, cx| window.input("Not ", cx));
    scene.step(|window, cx| window.press("cmd-n", cx));
    scene.step(|window, cx| window.input("An idea", cx));
    let draft = scene.tab(|tab, _| tab.path().to_owned());
    assert_eq!(scene.read("a.md"), "One.\n");
    assert!(question.can_quit());
    assert_eq!(scene.read("a.md"), "Not One.\n");
    assert_eq!(fs::read_to_string(&draft).unwrap(), "An idea");
    let tabs = scene.cx.update(|cx| Settings::get(cx).tabs.clone());
    let paths: Vec<PathBuf> = tabs.into_iter().map(|tab| tab.path).collect();
    assert_eq!(paths, [scene.path("a.md"), draft]);
}

#[gpui_kit::test]
fn macos_gets_the_text_that_comes_during_a_save(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    let question = scene.question();
    scene.open("a.md", "One");
    let tab = scene.workspace(|workspace, _, _| workspace.active().unwrap().clone());
    scene.step(|window, cx| window.input("Not ", cx));
    scene.step(|_, cx| tab.update(cx, Tab::save));
    scene.step(|window, cx| window.input("only ", cx));
    assert!(question.can_quit());
    assert_eq!(scene.read("a.md"), "Not only One.\n");
    // The end of the older save changes nothing.
    scene.act(|_, _| {});
    assert_eq!(scene.read("a.md"), "Not only One.\n");
    assert_eq!(scene.tab(|tab, _| tab.state().clone()), SaveState::Ready);
    assert!(!scene.tab(Tab::is_modified));
}

#[gpui_kit::test]
fn macos_does_not_wait_for_a_slow_disk(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    let question = scene.question();
    scene.open("a.md", "One");
    scene.step(|window, cx| window.input("Not ", cx));
    scene.set_ticks(0);
    assert!(!question.can_quit());
    assert_eq!(scene.read("a.md"), "One.\n");
    // The window accepts text, and macOS can ask again.
    scene.step(|window, cx| window.input("only ", cx));
    assert!(!question.can_quit());
    // The app ends the save, and then quits on its own.
    scene.cx.run_until_parked();
    assert_eq!(scene.read("a.md"), "Not only One.\n");
    assert!(!scene.is_open());
    assert!(question.can_quit());
}

#[gpui_kit::test]
fn a_slow_disk_does_not_decide_for_the_user(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    let question = scene.question();
    scene.change_without_save("a.md");
    scene.press("cmd-n");
    scene.step(|window, cx| window.input("An idea", cx));
    let draft = scene.tab(|tab, _| tab.path().to_owned());
    scene.set_ticks(0);
    assert!(!question.can_quit());
    assert!(!draft.exists());
    assert!(scene.act(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(scene.read("a.md"), "One.\n");
    assert_eq!(fs::read_to_string(&draft).unwrap(), "An idea");
}

#[gpui_kit::test]
fn macos_does_not_wait_for_a_save_that_the_app_started_to_quit(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    let question = scene.question();
    scene.open("a.md", "One");
    scene.step(|window, cx| {
        window.input("Not ", cx);
        window.dispatch_action(Box::new(actions::Quit), cx);
    });
    assert_eq!(scene.read("a.md"), "One.\n");
    assert!(question.can_quit());
    assert_eq!(scene.read("a.md"), "Not One.\n");
}

#[gpui_kit::test]
fn macos_waits_for_the_decision_of_the_user(cx: &mut TestAppContext) {
    for (button, expected) in [("save", "Not One.\n"), ("discard", "One.\n")] {
        let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
        let question = scene.question();
        scene.change_without_save("a.md");
        // The app repeats the question for a second command.
        for _ in 0..2 {
            assert!(!question.can_quit(), "{button}");
            assert!(scene.act(|window, cx| window.has_active_dialog(cx)));
            assert_eq!(scene.read("a.md"), "One.\n");
        }
        // The answer continues the command.
        scene.act_now(|window, cx| window.click(button, cx));
        assert_eq!(scene.read("a.md"), expected);
        assert!(!scene.is_open(), "{button}");
        assert!(question.can_quit(), "the app must not ask a closed window");
    }
}

#[gpui_kit::test]
fn macos_waits_for_the_decision_about_a_conflict(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "The text.\n")]);
    let question = scene.question();
    scene.cause_conflict("a.md");
    assert!(!question.can_quit());
    assert!(scene.act(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(scene.read("a.md"), "Their text.\n");
    assert!(scene.is_open());
}

#[gpui_kit::test]
fn a_change_of_the_last_moment_stops_macos_until_the_app_knows_it(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n\nTwo.\n\nThree.\n")]);
    let question = scene.question();
    scene.open("a.md", "One");
    scene.step(|window, cx| window.input("Not ", cx));
    write(&scene.path("a.md"), "One.\n\nTwo.\n\nThree and four.\n");
    assert!(!question.can_quit());
    // The app merges the change, and then quits on its own.
    scene.cx.run_until_parked();
    assert_eq!(scene.read("a.md"), "Not One.\n\nTwo.\n\nThree and four.\n");
    assert!(!scene.is_open());
    assert!(question.can_quit());
}

#[gpui_kit::test]
fn a_failed_save_stops_macos(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    let question = scene.question();
    scene.press("cmd-n");
    scene.input("An idea");
    let drafts = scene.tab(|tab, _| tab.path().parent().unwrap().to_owned());
    while_read_only(&drafts, || {
        scene.step(|window, cx| window.input(" with more", cx));
        assert!(!question.can_quit());
        scene.cx.run_until_parked();
    });
    assert!(scene.act(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(scene.text(), "An idea with more");
    // The disk is writable again.
    scene.click("cancel");
    scene.input(" and more");
    assert!(question.can_quit());
}

#[gpui_kit::test]
fn a_question_during_an_update_is_a_refusal(cx: &mut TestAppContext) {
    assert!(QuitQuestion::default().can_quit(), "there is no window");
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    let question = scene.question();
    scene.act(|_, _| assert!(!question.can_quit()));
    assert!(question.can_quit());
}

const JOBS: [(&str, &str); 3] = [
    ("a.md", "The job.\n"),
    ("b.md", "The job.\n"),
    ("c.md", "One.\n"),
];

impl Scene<'_> {
    /// Starts a replacement in the folder. The test scheduler does not run it.
    fn start_replacement(&mut self) {
        self.prepare_replacement("job", "task");
        self.step(|window, cx| window.click("replace", cx));
    }

    /// Checks that no file of [`JOBS`] changes, also after the end of the window.
    fn check_no_later_change(&mut self) {
        self.cx.executor().advance_clock(PAUSE);
        self.cx.run_until_parked();
        for (name, text) in JOBS {
            assert_eq!(self.read(name), text, "{name}");
        }
    }
}

#[gpui_kit::test]
fn a_replacement_ends_before_the_answer_to_macos(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &JOBS);
    let question = scene.question();
    scene.start_replacement();
    assert!(question.can_quit());
    scene.check_no_later_change();
}

#[gpui_kit::test]
fn macos_does_not_wait_for_a_slow_replacement(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &JOBS);
    let question = scene.question();
    scene.start_replacement();
    scene.set_ticks(0);
    assert!(!question.can_quit());
    assert!(!question.can_quit(), "macOS can ask again");
    // The app ends the replacement, and then quits on its own.
    scene.cx.run_until_parked();
    assert!(!scene.is_open());
    assert!(question.can_quit());
    scene.check_no_later_change();
}

#[gpui_kit::test]
fn the_window_closes_after_the_end_of_a_replacement(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &JOBS);
    scene.start_replacement();
    scene.step(|window, cx| window.dispatch_action(Box::new(actions::Quit), cx));
    assert!(scene.is_open());
    scene.cx.run_until_parked();
    assert!(!scene.is_open());
    scene.check_no_later_change();
}

#[gpui_kit::test]
fn the_app_names_the_files_after_a_canceled_quit(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &JOBS);
    let question = scene.question();
    scene.change_without_save("c.md");
    let reports = scene.reports();
    scene.start_replacement();
    assert!(!question.can_quit());
    assert_eq!(
        reports.take(),
        [
            "Stet replaced nothing. Stet did not change 2 documents. a.md keeps its text, \
             because Stet was about to quit. b.md keeps its text, because Stet was about to \
             quit."
        ]
    );
    // The dialog of the replacement disappears first.
    scene.act(|_, _| {});
    scene.click("cancel");
    scene.check_no_later_change();
    // The user can repeat the replacement.
    scene.prepare_replacement("job", "task");
    scene.click("replace");
    assert_eq!(scene.read("a.md"), "The task.\n");
}

/// The app saves the documents before a rename, and then changes the files. The user can
/// quit in both parts.
const EARLY_STEPS: std::ops::Range<usize> = 0..2;

const LINKED: [(&str, &str); 3] = [
    ("a.md", "See [c](c.md).\n"),
    ("b.md", "See [c](c.md).\n"),
    ("c.md", "One.\n"),
];

impl Scene<'_> {
    /// Starts to rename `c.md` to `d.md`, and runs the first `steps` of the tasks. The
    /// rename does not end in [`EARLY_STEPS`].
    fn start_rename(&mut self, steps: usize) {
        let (from, to) = (self.path("c.md"), self.path("d.md"));
        let shell = self.shell.clone();
        self.step(|window, cx| {
            let workspace = shell.read(cx).workspace().clone();
            workspace.update(cx, |workspace, cx| {
                let index = workspace.index().unwrap();
                let plan = index.rename(&from, &to, &stet_core::Control::default());
                workspace.rename(plan.unwrap(), window, cx);
            });
        });
        self.run_steps(steps);
    }

    fn run_steps(&mut self, steps: usize) {
        for _ in 0..steps {
            self.cx.executor().tick();
        }
        assert!(self.workspace_now(Workspace::is_changing_files));
    }

    fn workspace_now<R>(&mut self, read: impl FnOnce(&Workspace) -> R) -> R {
        let shell = self.shell.clone();
        self.cx
            .update(|cx| read(shell.read(cx).workspace().read(cx)))
    }

    /// Checks the name of the file and the links to it.
    fn check_name(&self, new: &str, old: &str) {
        assert!(!self.path(old).exists());
        for name in ["a.md", "b.md"] {
            assert_eq!(self.read(name), format!("See [c]({new}).\n"), "{name}");
        }
    }
}

#[gpui_kit::test]
fn a_rename_and_its_undo_end_before_the_answer_to_macos(cx: &mut TestAppContext) {
    for steps in EARLY_STEPS {
        let mut scene = Scene::new(cx, &LINKED);
        let question = scene.question();
        scene.start_rename(steps);
        // No document is open.
        assert!(question.can_quit());
        scene.check_name("d.md", "c.md");
        assert_eq!(scene.read("d.md"), "One.\n");
        scene.act(|_, _| {});
        scene.step(|window, cx| window.dispatch_action(Box::new(actions::UndoFileChanges), cx));
        scene.run_steps(steps);
        assert!(question.can_quit());
        scene.check_name("c.md", "d.md");
        assert_eq!(scene.read("c.md"), "One.\n");
    }
}

#[gpui_kit::test]
fn a_slow_rename_continues_to_its_end_before_the_app_quits(cx: &mut TestAppContext) {
    for steps in EARLY_STEPS {
        let mut scene = Scene::new(cx, &LINKED);
        let question = scene.question();
        scene.start_rename(steps);
        scene.set_ticks(0);
        assert!(!question.can_quit());
        assert!(!question.can_quit(), "macOS can ask again");
        assert!(scene.is_open());
        // The app ends the rename, and then quits on its own.
        scene.cx.run_until_parked();
        assert!(!scene.is_open());
        assert!(question.can_quit());
        scene.check_name("d.md", "c.md");
    }
}

#[gpui_kit::test]
fn the_window_closes_after_the_end_of_a_rename(cx: &mut TestAppContext) {
    for steps in EARLY_STEPS {
        let mut scene = Scene::new(cx, &LINKED);
        scene.start_rename(steps);
        scene.step(|window, cx| window.dispatch_action(Box::new(actions::Quit), cx));
        assert!(scene.is_open());
        scene.cx.run_until_parked();
        assert!(!scene.is_open());
        scene.check_name("d.md", "c.md");
    }
}

#[gpui_kit::test]
fn the_new_file_gets_the_text_that_comes_during_a_rename(cx: &mut TestAppContext) {
    for steps in EARLY_STEPS {
        let mut scene = Scene::new(cx, &LINKED);
        let question = scene.question();
        scene.open("c.md", "One");
        scene.start_rename(steps);
        scene.step(|window, cx| window.input("Not ", cx));
        assert!(question.can_quit());
        scene.check_name("d.md", "c.md");
        assert_eq!(scene.read("d.md"), "Not One.\n");
        let tabs = scene.cx.update(|cx| Settings::get(cx).tabs.clone());
        let paths: Vec<PathBuf> = tabs.into_iter().map(|tab| tab.path).collect();
        assert_eq!(paths, [scene.path("d.md")]);
    }
}

#[gpui_kit::test]
fn a_rename_saves_the_documents_before_the_app_quits(cx: &mut TestAppContext) {
    for saves_automatically in [true, false] {
        let mut scene = Scene::new(cx, &LINKED);
        let question = scene.question();
        scene.change(|values| values.saves_automatically = saves_automatically);
        scene.open("a.md", "See");
        scene.step(|window, cx| window.input("Now see [c](c.md). ", cx));
        scene.start_rename(0);
        assert_eq!(scene.read("a.md"), LINKED[0].1);
        assert!(question.can_quit());
        assert_eq!(scene.read("a.md"), "Now see [c](d.md). See [c](d.md).\n");
        assert_eq!(scene.read("b.md"), "See [c](d.md).\n");
        assert_eq!(scene.read("d.md"), "One.\n");
    }
}

#[gpui_kit::test]
fn a_conflict_ends_the_wait_for_a_rename(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "The text.\n"), LINKED[1], LINKED[2]]);
    let question = scene.question();
    scene.cause_conflict("a.md");
    scene.start_rename(0);
    assert!(!question.can_quit());
    assert!(scene.act(|window, cx| window.has_active_dialog(cx)));
    assert!(!scene.workspace_now(Workspace::is_changing_files));
    assert!(scene.path("c.md").exists());
    scene.click("discard");
    assert!(!scene.is_open());
}

impl Scene<'_> {
    /// Checks that the window shows the error of a rename that stopped after `a.md`, and
    /// that the user can restore the files.
    fn check_failed_rename(&mut self) {
        self.act(|_, _| {});
        assert!(self.is_open());
        assert!(self.has_message());
        assert_eq!(self.read("a.md"), "See [c](d.md).\n");
        assert_eq!(self.read("b.md"), LINKED[1].1);
        change_mode("-RN", &self.path(""));
        assert!(self.workspace_now(Workspace::can_undo_changes));
        self.dispatch(actions::UndoFileChanges);
        for (name, text) in LINKED {
            assert_eq!(self.read(name), text, "{name}");
        }
    }
}

#[gpui_kit::test]
fn a_failed_rename_stops_macos(cx: &mut TestAppContext) {
    for steps in EARLY_STEPS {
        for is_slow in [false, true] {
            let mut scene = Scene::new(cx, &LINKED);
            let question = scene.question();
            change_mode("+a", &scene.path("b.md"));
            scene.start_rename(steps);
            if is_slow {
                scene.set_ticks(0);
            }
            assert!(!question.can_quit());
            scene.check_failed_rename();
            // The message does not stop the next attempt.
            scene.set_ticks(ENOUGH_TICKS);
            assert!(question.can_quit());
        }
    }
}

#[gpui_kit::test]
fn a_failed_rename_keeps_the_window_open(cx: &mut TestAppContext) {
    for steps in EARLY_STEPS {
        let mut scene = Scene::new(cx, &LINKED);
        change_mode("+a", &scene.path("b.md"));
        scene.start_rename(steps);
        scene.step(|window, cx| window.dispatch_action(Box::new(actions::Quit), cx));
        scene.cx.run_until_parked();
        scene.check_failed_rename();
        scene.act_now(|window, cx| window.dispatch_action(Box::new(actions::Quit), cx));
        assert!(!scene.is_open());
    }
}
