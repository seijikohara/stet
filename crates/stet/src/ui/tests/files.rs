//! The commands that move a file. The file always has the latest text.

use std::process::Command as Process;

use stet_core::document::Encoding;

use super::{encodings::encoded, held_keys::open_menu, *};

/// Changes the permissions with `chmod`. The mode `+a` prevents the replacement of a file,
/// although its content is writable. No check before the write finds the problem.
pub(super) fn change_mode(mode: &str, path: &Path) {
    let mut chmod = Process::new("/bin/chmod");
    chmod.arg(mode);
    if mode == "+a" {
        chmod.arg("everyone deny delete");
    }
    assert!(chmod.arg(path).status().unwrap().success());
}

impl Scene<'_> {
    /// Keeps the files of the Trash next to the documents.
    fn keep_trash(&mut self) {
        self.cx.update(|cx| {
            let trash = |file: &Path| {
                fs::rename(file, file.with_extension("trash")).map_err(|error| error.to_string())
            };
            let environment = Environment::get(cx).clone();
            cx.set_global(Environment {
                trash,
                ..environment
            });
        });
    }

    fn trash(&mut self, name: &str) {
        let path = self.path(name);
        self.workspace(|workspace, window, cx| workspace.trash(&path, window, cx));
    }

    /// Accepts a new name in the dialog.
    fn rename_to(&mut self, name: &str) {
        self.dispatch(actions::Rename);
        self.press("cmd-a");
        self.input(name);
        self.press("enter");
    }

    pub(super) fn has_message(&mut self) -> bool {
        self.act(|window, cx| !window.notifications(cx).is_empty())
    }
}

#[gpui_kit::test]
fn the_trash_has_the_latest_text(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("sub/b.md", "Two.\n")]);
    scene.keep_trash();
    scene.change(|values| values.saves_automatically = false);
    scene.open("a.md", "One");
    scene.input("Not ");
    scene.trash("a.md");
    assert_eq!(scene.read("a.trash"), "Not One.\n");
    assert!(scene.names().is_empty());
    // The folder contains an open document.
    scene.open("sub/b.md", "Two");
    scene.input("Not ");
    scene.trash("sub");
    assert_eq!(scene.read("sub.trash/b.md"), "Not Two.\n");
    assert!(scene.names().is_empty());
    assert!(!scene.has_message());
}

#[gpui_kit::test]
fn the_menu_of_a_file_keeps_the_selected_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("b.md", "Two.\n")]);
    scene.keep_trash();
    scene.open("a.md", "One");
    scene.press("cmd-1 down down");
    open_menu(&mut scene, ("files", 0_usize), ("row", 0_usize).into());
    // The list below the menu has the same key.
    scene.press("cmd-backspace");
    assert_eq!(scene.read("a.md"), "One.\n");
    assert_eq!(scene.read("b.md"), "Two.\n");
    scene.press("escape cmd-backspace");
    assert_eq!(scene.read("b.trash"), "Two.\n");
}

#[gpui_kit::test]
fn a_document_with_a_conflict_does_not_move_to_the_trash(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "The text.\n")]);
    scene.keep_trash();
    scene.open("a.md", "The");
    write(&scene.path("a.md"), "Their text.\n");
    scene.input("My ");
    scene.trash("a.md");
    assert!(scene.has_message());
    assert_eq!(scene.read("a.md"), "Their text.\n");
    assert_eq!(scene.text(), "My The text.\n");
}

#[gpui_kit::test]
fn a_rename_saves_the_open_documents_first(cx: &mut TestAppContext) {
    let files = [("a.md", "One.\n"), ("b.md", "Two.\n")];
    let mut scene = Scene::new(cx, &files);
    scene.change(|values| values.saves_automatically = false);
    // The file on the disk has no link yet.
    scene.open("a.md", "One");
    scene.input("See [b](b.md). ");
    scene.open("b.md", "Two");
    scene.input("Not ");
    scene.rename_to("c");
    assert_eq!(scene.read("a.md"), "See [b](c.md). One.\n");
    assert_eq!(scene.read("c.md"), "Not Two.\n");
    assert_eq!(scene.names(), ["a.md", "c.md"]);
    assert!(!scene.tab(Tab::is_modified));
}

#[gpui_kit::test]
fn one_step_restores_the_name_and_the_links(cx: &mut TestAppContext) {
    let files = [
        ("a.md", "See [b](b.md).\n"),
        ("b.md", "Two.\n"),
        ("d.md", "<a href=\"b.md\">b</a>\n"),
    ];
    let mut scene = Scene::new(cx, &files);
    scene.open("a.md", "See");
    scene.open("b.md", "Two");
    scene.rename_to("c");
    assert_eq!(scene.read("a.md"), "See [b](c.md).\n");
    assert_eq!(scene.read("d.md"), "<a href=\"c.md\">b</a>\n");
    scene.click("undo-changes");
    for (name, text) in files {
        assert_eq!(scene.read(name), text);
    }
    assert!(!scene.path("c.md").exists());
    assert_eq!(scene.names(), ["a.md", "b.md"]);
    // The second undo has nothing to restore.
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.names(), ["a.md", "b.md"]);
}

#[gpui_kit::test]
fn the_user_knows_the_documents_that_keep_their_links(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "[b](b.md)\n"), ("b.md", "Two.\n")]);
    let bytes = encoded("店名: [b](b.md)\n", Encoding::EucJp);
    fs::write(scene.path("shop.md"), &bytes).unwrap();
    scene.press("cmd-r");
    scene.open("b.md", "Two");
    let reports = scene.reports();
    scene.dispatch(actions::Rename);
    scene.press("cmd-a");
    scene.input("c");
    let notice = scene.act(|window, _| window.find("uncertain").label().map(str::to_owned));
    let reason = "1 document. shop.md can have several encodings. Open the file, and choose its \
                  encoding.";
    assert_eq!(notice.unwrap(), format!("Stet does not change {reason}"));
    scene.press("enter");
    assert_eq!(scene.read("a.md"), "[b](c.md)\n");
    assert_eq!(fs::read(scene.path("shop.md")).unwrap(), bytes);
    // The undo makes the link of the document valid again.
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(
        reports.take(),
        [
            format!("Renamed b.md to c.md. Stet did not change {reason}"),
            "Restored the name b.md. ".to_owned()
        ]
    );
}

const LINKS: [(&str, &str); 4] = [
    ("a.md", "One.\n"),
    ("b.md", "[a](a.md)\n"),
    ("c.md", "[a](a.md)\n"),
    ("d.md", "[a](a.md)\n"),
];

#[gpui_kit::test]
fn the_user_repeats_an_undo_after_a_failed_write(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &LINKS);
    scene.open("a.md", "One");
    scene.rename_to("z");
    assert_eq!(scene.read("d.md"), "[a](z.md)\n");
    change_mode("+a", &scene.path("c.md"));
    for _ in 0..2 {
        // The undo restores the files before the problem.
        scene.dispatch(actions::UndoFileChanges);
        assert!(scene.has_message());
        assert_eq!(scene.names(), ["a.md"]);
        assert_eq!(scene.read("b.md"), "[a](a.md)\n");
        assert_eq!(scene.read("c.md"), "[a](z.md)\n");
    }
    change_mode("-RN", &scene.path(""));
    scene.dispatch(actions::UndoFileChanges);
    for (name, text) in LINKS {
        assert_eq!(scene.read(name), text, "{name}");
    }
    assert!(!scene.path("z.md").exists());
}

#[gpui_kit::test]
fn the_user_can_undo_a_rename_that_stopped(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &LINKS);
    scene.open("a.md", "One");
    change_mode("+a", &scene.path("c.md"));
    scene.rename_to("z");
    assert_eq!(scene.names(), ["z.md"]);
    assert_eq!(scene.read("b.md"), "[a](z.md)\n");
    assert_eq!(scene.read("d.md"), "[a](a.md)\n");
    scene.dispatch(actions::UndoFileChanges);
    for (name, text) in LINKS {
        assert_eq!(scene.read(name), text, "{name}");
    }
    change_mode("-RN", &scene.path(""));
}

#[gpui_kit::test]
fn a_read_only_document_stops_a_rename_and_its_undo(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &LINKS);
    scene.open("a.md", "One");
    let path = scene.path("c.md");
    change_mode("444", &path);
    scene.rename_to("z");
    assert!(scene.has_message());
    assert_eq!(scene.names(), ["a.md"]);
    assert_eq!(scene.read("b.md"), "[a](a.md)\n");
    change_mode("644", &path);
    scene.rename_to("z");
    change_mode("444", &path);
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.names(), ["z.md"]);
    assert_eq!(scene.read("b.md"), "[a](z.md)\n");
    change_mode("644", &path);
    scene.dispatch(actions::UndoFileChanges);
    for (name, text) in LINKS {
        assert_eq!(scene.read(name), text, "{name}");
    }
}

#[gpui_kit::test]
fn a_later_change_stops_the_undo_of_a_rename(cx: &mut TestAppContext) {
    let files = [("a.md", "See [b](b.md).\n"), ("b.md", "Two.\n")];
    let mut scene = Scene::new(cx, &files);
    scene.open("b.md", "Two");
    scene.rename_to("c");
    write(&scene.path("a.md"), "See [b](c.md) and more.\n");
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("a.md"), "See [b](c.md) and more.\n");
    assert_eq!(scene.names(), ["c.md"]);
    assert!(scene.path("c.md").exists());
    // The user can remove the change, and try again.
    write(&scene.path("a.md"), "See [b](c.md).\n");
    scene.dispatch(actions::UndoFileChanges);
    assert_eq!(scene.read("a.md"), files[0].1);
    assert_eq!(scene.names(), ["b.md"]);
}

#[gpui_kit::test]
fn text_during_a_rename_goes_to_the_new_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "See [b](b.md).\n"), ("b.md", "Two.\n")]);
    scene.open("a.md", "See");
    scene.open("b.md", "Two");
    let (from, to) = (scene.path("b.md"), scene.path("c.md"));
    let shell = scene.shell.clone();
    // The user continues to type and to save while the app renames the file.
    let mut step = |act: &mut dyn FnMut(&mut Window, &mut App)| {
        let act = |_: gpui_kit::AnyView, window: &mut Window, cx: &mut App| {
            window.draw(cx).clear(cx);
            act(window, cx);
        };
        scene.cx.update_window(scene.window, act).unwrap();
        scene.cx.executor().tick();
    };
    step(&mut |window, cx| {
        window.input("Not ", cx);
        let workspace = shell.read(cx).workspace().clone();
        workspace.update(cx, |workspace, cx| {
            let index = workspace.index().unwrap();
            let plan = index.rename(&from, &to, &stet_core::Control::default());
            workspace.rename(plan.unwrap(), window, cx);
        });
    });
    for _ in 0..40 {
        step(&mut |window, cx| {
            window.input("x", cx);
            window.dispatch_action(Box::new(actions::Save), cx);
        });
    }
    scene.act(|_, _| {});
    let expected = format!("Not {}Two.\n", "x".repeat(40));
    assert_eq!(scene.read("c.md"), expected);
    assert_eq!(scene.read("a.md"), "See [b](c.md).\n");
    assert!(!scene.path("b.md").exists());
    assert_eq!(scene.names(), ["a.md", "c.md"]);
}

#[gpui_kit::test]
fn a_conflict_stops_a_rename(cx: &mut TestAppContext) {
    let files = [("a.md", "The [b](b.md).\n"), ("b.md", "Two.\n")];
    let mut scene = Scene::new(cx, &files);
    scene.open("a.md", "The");
    write(&scene.path("a.md"), "Their [b](b.md).\n");
    scene.input("My ");
    scene.open("b.md", "Two");
    scene.rename_to("c");
    assert!(scene.has_message());
    assert!(scene.path("b.md").exists());
    assert!(!scene.path("c.md").exists());
    assert_eq!(scene.names(), ["a.md", "b.md"]);
}

#[gpui_kit::test]
fn the_app_writes_no_file_while_it_moves(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    let update = |scene: &mut Scene<'_>, act: fn(&mut Tab, &mut gpui_kit::Context<Tab>)| {
        scene.workspace(|workspace, _, cx| workspace.active().unwrap().clone().update(cx, act));
    };
    update(&mut scene, Tab::hold);
    scene.input("Not ");
    scene.press("cmd-s cmd-r");
    assert_eq!(scene.read("a.md"), "One.\n");
    update(&mut scene, Tab::release);
    assert_eq!(scene.read("a.md"), "Not One.\n");
}

/// Types text that an input method has not confirmed yet.
fn compose(text: &str, window: &mut Window, cx: &mut App, shell: &Entity<Shell>) {
    use gpui_kit::EntityInputHandler as _;

    let tab = shell.read(cx).workspace().read(cx).active().unwrap();
    let editor = tab.read(cx).editor().clone();
    editor.update(cx, |editor, cx| {
        editor.replace_and_mark_text_in_range(None, text, None, window, cx);
    });
}

#[gpui_kit::test]
fn a_change_of_another_application_waits_for_the_input_method(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n\nTwo.\n")]);
    scene.open("a.md", "Two");
    let shell = scene.shell.clone();
    scene.act_now(|window, cx| compose("にほ", window, cx, &shell));
    write(&scene.path("a.md"), "Zero.\n\nOne.\n\nTwo.\n");
    scene.press("cmd-r");
    assert_eq!(scene.text(), "One.\n\nにほTwo.\n");
    // The input method replaces its own text, and the app then adds the change.
    scene.act_now(|window, cx| compose("にほん", window, cx, &shell));
    scene.input("日本");
    assert_eq!(scene.text(), "Zero.\n\nOne.\n\n日本Two.\n");
    assert_eq!(scene.read("a.md"), scene.text());
}

#[gpui_kit::test]
fn a_confirmed_text_without_a_change_ends_the_wait(cx: &mut TestAppContext) {
    use gpui_kit::EntityInputHandler as _;

    let mut scene = Scene::new(cx, &[("a.md", "One.\n\nTwo.\n")]);
    scene.change(|values| values.saves_automatically = false);
    scene.open("a.md", "Two");
    let shell = scene.shell.clone();
    scene.act_now(|window, cx| compose("日本", window, cx, &shell));
    write(&scene.path("a.md"), "Zero.\n\nOne.\n\nTwo.\n");
    scene.press("cmd-r");
    scene.act(|window, cx| {
        let tab = shell.read(cx).workspace().read(cx).active().unwrap();
        let editor = tab.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.unmark_text(window, cx));
    });
    assert_eq!(scene.text(), "Zero.\n\nOne.\n\n日本Two.\n");
}

#[gpui_kit::test]
fn continuous_changes_do_not_delay_the_comparison(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    write(&scene.path("a.md"), "Zero.\n\nOne.\n");
    let (changed, other) = (scene.path("a.md"), scene.path("build.log"));
    let shell = scene.shell.clone();
    // Another program writes a file every 50 milliseconds.
    for step in 0..24 {
        let paths = vec![if step == 0 { &changed } else { &other }.clone()];
        scene.act_now(|_, cx| {
            let workspace = shell.read(cx).workspace().clone();
            workspace.update(cx, |workspace, cx| workspace.files_changed(paths, cx));
        });
        scene.cx.executor().advance_clock(Duration::from_millis(50));
        scene.cx.run_until_parked();
    }
    assert_eq!(scene.text(), "Zero.\n\nOne.\n");
}

#[gpui_kit::test]
fn a_text_goes_to_a_file_that_another_application_restores(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    fs::remove_file(scene.path("a.md")).unwrap();
    scene.press("cmd-r");
    scene.input("Not ");
    write(&scene.path("a.md"), "One.\n");
    scene.press("cmd-r");
    assert_eq!(scene.read("a.md"), "Not One.\n");
    assert!(!scene.tab(Tab::is_modified));
}

/// Another order of the background work gives the same result.
#[gpui_kit::test(iterations = 10)]
fn the_app_reads_a_file_again_after_a_problem(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    let damaged = [0xE9];
    fs::write(scene.path("a.md"), damaged).unwrap();
    scene.press("cmd-r");
    let is_unreadable =
        |scene: &mut Scene<'_>| scene.tab(|tab, _| matches!(tab.state(), SaveState::Unreadable(_)));
    assert!(is_unreadable(&mut scene));
    // The document can be the last copy of the text, so the app asks.
    scene.press("cmd-w");
    scene.click("save");
    scene.click("save-again");
    assert!(is_unreadable(&mut scene));
    assert_eq!(fs::read(scene.path("a.md")).unwrap(), damaged);
    write(&scene.path("a.md"), "One two.\n");
    scene.click("save-again");
    assert_eq!(scene.tab(|tab, _| tab.state().clone()), SaveState::Ready);
    assert_eq!(scene.text(), "One two.\n");
}
