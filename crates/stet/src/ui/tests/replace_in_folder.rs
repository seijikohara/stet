//! The replacement of text in all documents of the folder.

use super::*;

impl Scene<'_> {
    /// Searches the folder, opens the dialog, and types the new text.
    fn prepare_replacement(&mut self, query: &str, new: &str) {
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
