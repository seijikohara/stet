//! The replacement of the results of a search in the document.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    ElementInputHandler, WeakEntity,
    component::input::InputState,
    test::{TestInput, TestQueryExt as _},
};

use super::*;

impl Scene<'_> {
    /// Opens the search with both fields, and types a query and the new text.
    fn search_and_type(&mut self, query: &str, new_text: &str) {
        self.press("alt-cmd-f");
        self.input(query);
        self.press("alt-cmd-f");
        self.input(new_text);
    }

    fn status(&mut self) -> String {
        let status = self.act(|window, _| window.find("find-status").label().map(str::to_owned));
        status.unwrap_or_default()
    }

    fn has_replacement(&mut self) -> bool {
        self.act(|window, _| window.try_find("replace").is_some())
    }

    /// Returns whether both buttons are disabled.
    fn is_disabled(&mut self) -> bool {
        self.act(|window, _| {
            let buttons = ["replace", "replace-all"].map(|id| window.find(id).disabled());
            assert_eq!(buttons[0], buttons[1]);
            buttons[0] == Some(true)
        })
    }

    /// Returns the label of the field with the keyboard.
    fn field(&mut self) -> Option<String> {
        let names = ["Find in this document", "Replace with"];
        self.act(|window, _| {
            let has_focus = |name: &&str| {
                let fields = window.find_all_by_label(name);
                fields.iter().any(|field| field.focused() == Some(true))
            };
            names.into_iter().find(has_focus).map(str::to_owned)
        })
    }
}

#[gpui_kit::test]
fn return_replaces_the_result_and_shows_the_next_one(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "A job, a Job, and a job.\n")]);
    scene.open("a.md", "a Job");
    scene.search_and_type("job", "job list");
    assert_eq!(scene.selected(), "Job");
    assert_eq!(scene.status(), "2 of 3");
    scene.press("enter");
    assert_eq!(scene.text(), "A job, a job list, and a job.\n");
    // The result in the new text is not the next one.
    assert_eq!(scene.status(), "3 of 3");
    scene.press("enter");
    assert_eq!(scene.text(), "A job, a job list, and a job list.\n");
    assert_eq!(scene.status(), "1 of 3");
    scene.click("replace");
    assert_eq!(scene.text(), "A job list, a job list, and a job list.\n");
}

#[gpui_kit::test]
fn the_undo_command_restores_the_document_after_a_replacement(cx: &mut TestAppContext) {
    let text = "One job, two jobs.\n";
    let mut scene = Scene::new(cx, &[("a.md", text)]);
    scene.open("a.md", "One");
    scene.search_and_type("job", "task");
    // Before a replacement, the command belongs to the field.
    scene.press("cmd-z shift-cmd-z");
    assert_eq!(scene.text(), text);
    scene.press("enter");
    assert_eq!(scene.text(), "One task, two jobs.\n");
    scene.press("cmd-z");
    assert_eq!(scene.text(), text);
    assert_eq!(scene.selected(), "job");
}

#[gpui_kit::test]
fn replace_all_is_one_step(cx: &mut TestAppContext) {
    let text = "# A job\r\n\r\n- job\r\n- jobs and no task\r\n";
    let mut scene = Scene::new(cx, &[("a.md", text)]);
    scene.open("a.md", "- jobs");
    scene.search_and_type("job", "task");
    scene.click("replace-all");
    assert_eq!(scene.status(), "3 replaced");
    assert_eq!(scene.read("a.md"), text.replace("job", "task"));
    assert!(scene.is_disabled());
    // The new text does not become the query.
    scene.press("cmd-f");
    assert_eq!(scene.status(), "No results");
    scene.press("cmd-z");
    assert_eq!(scene.read("a.md"), text);
    assert_eq!(scene.status(), "1 of 3");
}

#[gpui_kit::test]
fn an_empty_text_removes_the_results(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "Simply click, and simply wait.\n")]);
    scene.open("a.md", "Simply");
    scene.press("alt-cmd-f");
    scene.input("simply ");
    scene.click("replace-all");
    assert_eq!(scene.text(), "click, and wait.\n");
    assert_eq!(scene.status(), "2 replaced");
    // The next search shows its own state.
    scene.click("Match the case");
    assert_eq!(scene.status(), "No results");
}

#[gpui_kit::test]
fn an_expression_uses_its_groups(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "v1.20 and v2.5, not v3.\n")]);
    scene.open("a.md", "v1");
    scene.search_and_type(r"v(\d)\.(?<minor>\d+)", "${minor}/$1");
    assert_eq!(scene.status(), "No results");
    assert!(scene.is_disabled());
    scene.click("Use a regular expression");
    assert!(!scene.is_disabled());
    // The first result differs from the expression, and it does not replace the query.
    scene.press("cmd-f");
    assert_eq!(scene.status(), "1 of 2");
    scene.click("replace-all");
    assert_eq!(scene.text(), "20/1 and 5/2, not v3.\n");
    scene.press("cmd-f");
    scene.input("(v");
    assert_eq!(scene.status(), "The expression is not valid");
    assert!(scene.is_disabled());
}

#[gpui_kit::test]
fn the_keys_select_a_field(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "A job.\n")]);
    scene.open("a.md", "A");
    scene.press("cmd-f");
    assert!(!scene.has_replacement());
    scene.press("alt-cmd-f");
    assert!(scene.has_replacement());
    assert_eq!(scene.field().as_deref(), Some("Find in this document"));
    scene.input("job");
    scene.press("alt-cmd-f");
    assert_eq!(scene.field().as_deref(), Some("Replace with"));
    scene.press("cmd-f");
    assert!(scene.has_replacement());
    assert_eq!(scene.field().as_deref(), Some("Find in this document"));
    scene.press("alt-cmd-f escape cmd-f");
    assert!(!scene.has_replacement());
    scene.press("escape cmd-k");
    scene.input("find and replace");
    scene.press("enter");
    assert!(scene.has_replacement());
    assert_eq!(scene.field().as_deref(), Some("Find in this document"));
}

#[gpui_kit::test]
fn an_unfinished_conversion_does_not_replace(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "検査の job です。\n")]);
    let fields: Rc<RefCell<Vec<WeakEntity<InputState>>>> = Rc::default();
    let created = Rc::clone(&fields);
    let _observer = scene.cx.update(|cx| {
        cx.observe_new::<InputState>(move |_, _, cx| {
            created.borrow_mut().push(cx.weak_entity());
        })
    });
    scene.open("a.md", "検査");
    scene.press("alt-cmd-f");
    scene.input("job");
    scene.press("alt-cmd-f");
    let field = fields.borrow().last().unwrap().upgrade().unwrap();
    let compose = |window: &mut Window, cx: &mut App, is_final: bool| {
        let handler = ElementInputHandler::new(gpui_kit::Bounds::default(), field.clone());
        let mut input = TestInput::new(handler, window);
        if is_final {
            input.commit_text("作業", cx);
        } else {
            input.compose_text(None, "さぎょう", None, cx);
        }
    };
    scene.act(|window, cx| compose(window, cx, false));
    scene.press("enter");
    assert_eq!(scene.text(), "検査の job です。\n");
    scene.act(|window, cx| compose(window, cx, true));
    scene.press("enter");
    assert_eq!(scene.text(), "検査の 作業 です。\n");
}

#[gpui_kit::test]
fn a_change_of_another_application_keeps_the_current_result(cx: &mut TestAppContext) {
    let text = "job one\n\njob two\n\njob three\n";
    for (old, new) in [
        ("job one", "A job\n\njob one"),
        // The other application changes the text on both sides of the result.
        ("o", "O"),
    ] {
        let mut scene = Scene::new(cx, &[("a.md", text)]);
        scene.open("a.md", "job two");
        scene.search_and_type("job", "task");
        let changed = text.replacen(old, new, 1).replace("three", "job three");
        write(&scene.path("a.md"), &changed);
        scene.act(|window, cx| window.dispatch_action(Box::new(actions::Refresh), cx));
        scene.click("replace");
        assert_eq!(scene.text(), changed.replace("job two", "task two"));
    }
}
