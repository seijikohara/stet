//! The replacement of text in all documents of the folder.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use stet_core::{Control, document::Encoding, library::SearchQuery};

use super::{
    encodings::{HALF_WIDTH, encoded},
    files::change_mode,
    *,
};
use crate::model::WorkspaceEvent;

impl Scene<'_> {
    /// Collects the messages about changed files from now on.
    pub(super) fn reports(&mut self) -> Rc<RefCell<Vec<String>>> {
        let reports = Rc::<RefCell<Vec<String>>>::default();
        let (collected, shell) = (Rc::clone(&reports), self.shell.clone());
        self.cx.update(|cx| {
            let workspace = shell.read(cx).workspace().clone();
            cx.subscribe(&workspace, move |_, event, _| {
                if let WorkspaceEvent::FilesChanged {
                    title, explanation, ..
                } = event
                {
                    let explanation = explanation.clone().unwrap_or_default();
                    let report = format!("{title}. {explanation}");
                    collected.borrow_mut().push(report);
                }
            })
            .detach();
        });
        reports
    }

    /// Searches the folder, opens the dialog, and types the new text.
    pub(super) fn prepare_replacement(&mut self, query: &str, new: &str) {
        self.press("shift-cmd-f");
        self.input(query);
        self.click("replace-in-folder");
        self.input(new);
    }
}

const FILES: [(&str, &str); 3] = [
    ("a.md", "A job\r\nand a job.\r\n"),
    ("b.md", "The job.\n"),
    ("c.md", "No match.\n"),
];

#[gpui_kit::test]
fn one_step_restores_all_files(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.prepare_replacement("job", "task");
    assert_eq!(scene.read("a.md"), FILES[0].1);
    scene.press("enter");
    assert_eq!(scene.read("a.md"), "A task\r\nand a task.\r\n");
    assert_eq!(scene.read("b.md"), "The task.\n");
    scene.click("undo-changes");
    for (name, text) in FILES {
        assert_eq!(scene.read(name), text);
    }
    // The second undo has nothing to restore.
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("a.md"), FILES[0].1);
}

#[gpui_kit::test]
fn the_user_can_exclude_a_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.prepare_replacement("job", "task");
    // The rows are: a.md, two lines, b.md, one line.
    scene.act(|window, cx| {
        window
            .within(("changes", 0_usize))
            .click(("row", 3_usize), cx);
    });
    scene.click("replace");
    assert_eq!(scene.read("a.md"), "A task\r\nand a task.\r\n");
    assert_eq!(scene.read("b.md"), "The job.\n");
}

#[gpui_kit::test]
fn the_space_key_excludes_a_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.prepare_replacement("job", "task");
    scene.press("tab down space");
    scene.click("replace");
    assert_eq!(scene.read("a.md"), FILES[0].1);
    assert_eq!(scene.read("b.md"), "The task.\n");
}

#[gpui_kit::test]
fn a_file_with_a_later_change_stays(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.prepare_replacement("job", "task");
    write(&scene.path("a.md"), "Another job.\n");
    scene.click("replace");
    assert_eq!(scene.read("a.md"), "Another job.\n");
    assert_eq!(scene.read("b.md"), "The task.\n");
    assert!(scene.act(|window, cx| !window.notifications(cx).is_empty()));
    write(&scene.path("b.md"), "The task and more.\n");
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("b.md"), "The task and more.\n");
}

#[gpui_kit::test]
fn an_unsaved_document_changes_in_its_editor(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.change(|values| values.saves_automatically = false);
    scene.open("a.md", "A job");
    scene.input("My job. ");
    scene.prepare_replacement("job", "task");
    scene.click("replace");
    assert_eq!(scene.text(), "My task. A task\nand a task.\n");
    assert_eq!(scene.read("a.md"), FILES[0].1);
    assert_eq!(scene.read("b.md"), "The task.\n");
    assert!(scene.tab(Tab::is_modified));
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.text(), "My job. A job\nand a job.\n");
    assert_eq!(scene.read("a.md"), FILES[0].1);
    assert_eq!(scene.read("b.md"), "The job.\n");
}

#[gpui_kit::test]
fn a_saved_document_shows_the_new_text(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.open("a.md", "A job");
    scene.prepare_replacement("job", "task");
    scene.press("enter");
    assert_eq!(scene.text(), "A task\nand a task.\n");
    assert!(!scene.tab(Tab::is_modified));
    scene.act(|window, cx| {
        window.dispatch_action(Box::new(actions::UndoFileChanges), cx);
    });
    assert_eq!(scene.text(), "A job\nand a job.\n");
    assert_eq!(scene.read("a.md"), FILES[0].1);
}

#[gpui_kit::test]
fn the_return_key_does_not_remove_all_matches(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.prepare_replacement("job", "");
    scene.press("enter");
    assert_eq!(scene.read("b.md"), "The job.\n");
    scene.click("replace");
    assert_eq!(scene.read("b.md"), "The .\n");
}

#[gpui_kit::test]
fn a_file_with_two_possible_encodings_stays(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    // The bytes of the second text are also valid in UTF-8.
    let files = [
        ("kana.md", encoded(HALF_WIDTH, Encoding::ShiftJis)),
        ("kanji.md", encoded("job: 店名\n", Encoding::EucJp)),
    ];
    for (name, bytes) in &files {
        fs::write(scene.path(name), bytes).unwrap();
    }
    scene.press("cmd-r");
    let reports = scene.reports();
    scene.prepare_replacement("job", "作業");
    scene.click("replace");
    for (name, bytes) in files {
        assert_eq!(fs::read(scene.path(name)).unwrap(), bytes, "{name}");
    }
    assert_eq!(scene.read("b.md"), "The 作業.\n");
    assert_eq!(
        reports.take(),
        [
            "Replaced 3 matches in 2 documents. Stet did not change 2 documents. kana.md can have \
             several encodings. Open the file, and choose its encoding. kanji.md can have several \
             encodings. Open the file, and choose its encoding."
        ]
    );
}

#[gpui_kit::test]
fn the_undo_restores_the_bytes_of_other_encodings(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    let files = [
        ("shift_jis.md", Encoding::ShiftJis),
        ("euc_jp.md", Encoding::EucJp),
        ("mark.md", Encoding::Utf8WithMark),
    ];
    // Without the kana, the bytes of Shift_JIS and EUC-JP do not decide the encoding.
    let bytes = files.map(|(name, encoding)| {
        let bytes = encoded("これは一覧\n", encoding);
        fs::write(scene.path(name), &bytes).unwrap();
        bytes
    });
    scene.press("cmd-r");
    // One document is open.
    scene.workspace({
        let path = scene.path("shift_jis.md");
        move |workspace, window, cx| workspace.open_file(path, Target::Unchanged, window, cx)
    });
    scene.prepare_replacement("これは", "");
    scene.click("replace");
    for (name, encoding) in files {
        let bytes = fs::read(scene.path(name)).unwrap();
        assert_eq!(bytes, encoded("一覧\n", encoding), "{name}");
    }
    assert_eq!(scene.text(), "一覧\n");
    scene.click("undo-changes");
    for ((name, _), bytes) in files.into_iter().zip(bytes) {
        assert_eq!(fs::read(scene.path(name)).unwrap(), bytes, "{name}");
    }
    assert_eq!(scene.text(), "これは一覧\n");
    let encoding = scene.tab(|tab, cx| tab.format(cx).encoding);
    assert_eq!(encoding, Encoding::ShiftJis);
}

#[gpui_kit::test]
fn a_replacement_without_a_change_keeps_the_last_undo(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.prepare_replacement("job", "task");
    scene.click("replace");
    scene.act(|window, _| assert!(window.try_find("undo-changes").is_some()));
    let reports = scene.reports();
    scene.prepare_replacement("match", "result");
    write(&scene.path("c.md"), "No match, and more.\n");
    scene.click("replace");
    assert_eq!(scene.read("c.md"), "No match, and more.\n");
    assert_eq!(
        reports.take(),
        [
            "Stet replaced nothing. Stet did not change 1 document. c.md changed after the \
             search."
        ]
    );
    // The message does not offer to undo the replacement before it.
    scene.act(|window, _| assert!(window.try_find("undo-changes").is_none()));
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("a.md"), FILES[0].1);
    assert_eq!(scene.read("b.md"), FILES[1].1);
}

#[gpui_kit::test]
fn the_user_repeats_the_undo_of_a_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.prepare_replacement("job", "task");
    scene.click("replace");
    let path = scene.path("b.md");
    change_mode("+a", &path);
    let reports = scene.reports();
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("a.md"), FILES[0].1);
    assert_eq!(scene.read("b.md"), "The task.\n");
    let report = reports.take().remove(0);
    assert!(
        report.starts_with("Restored 1 document. Stet did not change 1 document. "),
        "{report}"
    );
    assert!(
        report.ends_with("select Edit > Undo Changes of Files."),
        "{report}"
    );
    change_mode("-N", &path);
    // The second undo changes only the file that has the new text.
    write(&scene.path("a.md"), "Another job.\n");
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("a.md"), "Another job.\n");
    assert_eq!(scene.read("b.md"), FILES[1].1);
    assert_eq!(reports.take(), ["Restored 1 document. "]);
}

#[gpui_kit::test]
fn the_user_repeats_the_undo_of_an_unsaved_document(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.change(|values| values.saves_automatically = false);
    scene.prepare_replacement("job", "task");
    scene.click("replace");
    scene.open("b.md", "The task");
    scene.input("My text. ");
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("a.md"), FILES[0].1);
    assert_eq!(scene.text(), "My text. The task.\n");
    scene.press("cmd-z");
    assert_eq!(scene.text(), "The task.\n");
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.text(), "The job.\n");
    assert_eq!(scene.read("b.md"), FILES[1].1);
}

#[gpui_kit::test]
fn another_folder_ends_the_undo(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    let other = scene.path("other");
    write(&other.join("d.md"), "The job.\n");
    scene.prepare_replacement("job", "task");
    scene.click("replace");
    // The same folder keeps the undo.
    let folder = scene.path("");
    scene.workspace(|workspace, _, cx| workspace.open_folder(folder.clone(), cx));
    assert!(scene.workspace(|workspace, _, _| workspace.can_undo_changes()));
    scene.workspace(|workspace, _, cx| workspace.open_folder(other.clone(), cx));
    assert!(!scene.workspace(|workspace, _, _| workspace.can_undo_changes()));
    // The message of the replacement still has its button.
    scene.click("undo-changes");
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("b.md"), "The task.\n");
}

#[gpui_kit::test]
fn a_replacement_starts_only_after_the_end_of_another_one(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    scene.prepare_replacement("job", "task");
    let query = SearchQuery {
        text: "job".into(),
        ..SearchQuery::default()
    };
    let shell = scene.shell.clone();
    // The test scheduler does not run the first replacement during the step.
    scene.step(|window, cx| {
        let workspace = shell.read(cx).workspace().clone();
        workspace.update(cx, |workspace, cx| {
            let (unsaved, control) = (HashMap::new(), Control::default());
            let index = workspace.index().unwrap();
            let files = index.replace(&query, "work", &unsaved, &control).unwrap();
            workspace.replace_in_folder(files, query, window, cx);
        });
        window.click("replace", cx);
        assert!(window.has_active_dialog(cx));
        assert!(!window.notifications(cx).is_empty());
    });
    scene.cx.run_until_parked();
    assert_eq!(scene.read("b.md"), "The work.\n");
}

/// Another order of the background work gives the same result.
#[gpui_kit::test(iterations = 10)]
fn a_replacement_that_ends_in_another_folder_has_no_undo(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &FILES);
    let other = scene.path("other");
    write(&other.join("d.md"), "The job.\n");
    scene.prepare_replacement("job", "task");
    scene.step(|window, cx| window.click("replace", cx));
    scene.workspace(|workspace, _, cx| workspace.open_folder(other, cx));
    assert_eq!(scene.read("b.md"), "The task.\n");
    assert!(!scene.workspace(|workspace, _, _| workspace.can_undo_changes()));
}
