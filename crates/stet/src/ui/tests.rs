//! The operations of the user in the complete window.

mod conflicts;
mod encodings;
mod export;
mod files;
mod focus;
mod held_keys;
mod links;
mod lists;
mod quit;
mod replace;
mod replace_in_folder;
mod restore;
mod saving;
mod settings;
mod spelling;
mod tabs;
mod voiceover;

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, EntityInputHandler as _, Focusable as _,
    KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput, TestAppContext, Window,
    base::Root,
    component::{WindowExt as _, input},
    test::{TestQueryExt as _, TestWindowExt as _},
};
use stet_core::document::LineEnding;
use stet_editor::{Command, Run};
use tempfile::TempDir;

use super::Shell;
use crate::{
    actions,
    environment::Environment,
    model::{SaveState, Tab, Workspace, workspace::Target},
    settings::{Settings, Values},
    theme,
};

/// Ends every pause of the app.
const PAUSE: Duration = Duration::from_secs(2);
/// The number of repeats that macOS sends while the user holds a key down.
const REPEATS: usize = 4;

/// The window with a folder of documents.
struct Scene<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    folder: TempDir,
}

impl<'a> Scene<'a> {
    fn new(cx: &'a mut TestAppContext, files: &[(&str, &str)]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            write(&folder.path().join("docs").join(name), text);
        }
        cx.executor().allow_parking();
        let root = folder.path().canonicalize().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            let values = Values {
                folders: vec![root.join("docs")],
                has_folder: true,
                ..Values::default()
            };
            Settings::temporary(values, cx);
            Environment::isolate(root.join("support"), cx);
            theme::init(cx);
            actions::init(cx);
        });
        let (window, shell) = open_window(cx);
        let mut scene = Self {
            cx,
            window,
            shell,
            folder,
        };
        scene.act(|_, _| {});
        scene
    }

    fn path(&self, name: &str) -> PathBuf {
        let root = self.folder.path().canonicalize().unwrap();
        root.join("docs").join(name)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    /// Performs a step, and waits until the app is idle.
    fn act<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = self.act_now(act);
        self.cx.executor().advance_clock(PAUSE);
        self.cx.run_until_parked();
        result
    }

    /// Performs a step, and does not wait for the pauses.
    fn act_now<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let update = |_: gpui_kit::AnyView, window: &mut Window, cx: &mut App| {
            window.draw(cx).clear(cx);
            act(window, cx)
        };
        let result = self.cx.update_window(self.window, update).unwrap();
        self.cx.run_until_parked();
        result
    }

    fn press(&mut self, keys: &str) {
        for key in keys.split_whitespace() {
            self.act(|window, cx| window.press(key, cx));
        }
    }

    /// Holds a key down for some repeats, and releases it.
    fn hold(&mut self, key: &'static str) {
        self.key_down(key, false);
        for _ in 0..REPEATS {
            self.key_down(key, true);
        }
        let keystroke = Keystroke::parse(key).unwrap();
        self.act(|window, cx| {
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        });
    }

    /// Sends one press or one repeat of a key. As in macOS, the document gets the text of a
    /// key that no element used.
    fn key_down(&mut self, key: &'static str, is_held: bool) {
        let mut keystroke = Keystroke::parse(key).unwrap();
        if key == "space" {
            keystroke.key_char = Some(" ".to_owned());
        }
        let event = KeyDownEvent {
            keystroke,
            is_held,
            prefer_character_input: false,
        };
        let shell = self.shell.clone();
        self.act(|window, cx| {
            let result = window.dispatch_event(PlatformInput::KeyDown(event), cx);
            let tab = shell.read(cx).workspace().read(cx).active().cloned();
            let editor = tab.map(|tab| tab.read(cx).editor().clone());
            let editor = editor.filter(|editor| editor.focus_handle(cx).is_focused(window));
            if let Some(editor) = editor.filter(|_| result.propagate && key == "space") {
                editor.update(cx, |editor, cx| {
                    editor.replace_text_in_range(None, " ", window, cx);
                });
            }
        });
    }

    fn input(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    fn click(&mut self, id: impl Into<gpui_kit::ElementId>) {
        self.act(|window, cx| window.click(id, cx));
    }

    /// Clicks the center of the element with a name for VoiceOver. An open dialog covers the
    /// elements of the window with the same name.
    fn click_name(&mut self, name: &str) {
        let place = self.act(|window, cx| {
            let mut elements = window.find_all_by_label(name);
            if window.has_active_dialog(cx) {
                elements.retain(|element| element.path().contains(&"dialog".into()));
            }
            assert_eq!(elements.len(), 1, "{name}");
            elements[0].bounds().center()
        });
        self.act(|window, cx| {
            window.drag(place, place, cx);
        });
    }

    fn dispatch(&mut self, action: impl gpui_kit::Action) {
        self.act(|window, cx| window.dispatch_action(Box::new(action), cx));
    }

    /// Opens a document with the insertion point before a text.
    fn open(&mut self, name: &str, text: &str) {
        let start = self.read(name).find(text).unwrap();
        let path = self.path(name);
        self.workspace(|workspace, window, cx| {
            workspace.open_file(path, Target::Range(start..start), window, cx);
        });
    }

    fn workspace<R>(
        &mut self,
        act: impl FnOnce(&mut Workspace, &mut Window, &mut gpui_kit::Context<Workspace>) -> R,
    ) -> R {
        let shell = self.shell.clone();
        self.act(|window, cx| {
            let workspace = shell.read(cx).workspace().clone();
            workspace.update(cx, |workspace, cx| act(workspace, window, cx))
        })
    }

    fn tab<R>(&mut self, read: impl FnOnce(&Tab, &App) -> R) -> R {
        let shell = self.shell.clone();
        self.cx.update(|cx| {
            let tab = shell.read(cx).workspace().read(cx).active().unwrap();
            read(tab.read(cx), cx)
        })
    }

    fn text(&mut self) -> String {
        self.tab(|tab, cx| tab.editor().read(cx).document().text().to_owned())
    }

    fn selected(&mut self) -> String {
        self.tab(|tab, cx| {
            let document = tab.editor().read(cx).document();
            document.text()[document.selection().range()].to_owned()
        })
    }

    fn change(&mut self, change: impl FnOnce(&mut Values)) {
        self.act(|_, cx| Settings::update(cx, change));
    }

    fn names(&mut self) -> Vec<String> {
        self.workspace(|workspace, _, cx| {
            let tabs = workspace.tabs();
            tabs.map(|tab| tab.read(cx).name().to_string()).collect()
        })
    }
}

fn open_window(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
    let mut shell = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| Shell::new(window, cx));
        shell = Some(view.clone());
        // Only an active window reports that the keyboard moved.
        window.activate_window();
        Root::new(view, window, cx)
    });
    (window.into(), shell.unwrap())
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[gpui_kit::test]
fn a_change_is_in_the_file_after_a_pause(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One line.\n")]);
    scene.open("a.md", "line");
    scene.act_now(|window, cx| window.input("short ", cx));
    assert_eq!(scene.read("a.md"), "One line.\n");
    assert!(scene.tab(Tab::is_modified));
    scene.act(|_, _| {});
    assert_eq!(scene.read("a.md"), "One short line.\n");
    assert!(!scene.tab(Tab::is_modified));
}

#[gpui_kit::test]
fn without_the_automatic_save_only_the_command_writes(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One\r\ntwo\r\n")]);
    scene.change(|values| values.saves_automatically = false);
    scene.open("a.md", "One");
    scene.input("Not ");
    assert_eq!(scene.read("a.md"), "One\r\ntwo\r\n");
    scene.press("cmd-s");
    assert_eq!(scene.read("a.md"), "Not One\r\ntwo\r\n");
    let format = scene.tab(|tab, cx| tab.format(cx));
    assert_eq!(format.line_ending, LineEnding::CrLf);
}

#[gpui_kit::test]
fn a_change_of_another_application_appears(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n\nTwo.\n")]);
    scene.open("a.md", "Two");
    write(&scene.path("a.md"), "Zero.\n\nOne.\n\nTwo.\n");
    scene.press("cmd-r");
    assert_eq!(scene.text(), "Zero.\n\nOne.\n\nTwo.\n");
    // The insertion point stays before the same word.
    let caret = scene.tab(|tab, cx| tab.editor().read(cx).document().selection().head);
    assert_eq!(caret, "Zero.\n\nOne.\n\n".len());
}

#[gpui_kit::test]
fn the_user_selects_a_version_of_a_conflict(cx: &mut TestAppContext) {
    for (button, expected) in [("ours", "My text.\n"), ("theirs", "Their text.\n")] {
        let mut scene = Scene::new(cx, &[("a.md", "The text.\n")]);
        scene.change(|values| values.saves_automatically = false);
        scene.open("a.md", "The");
        scene.workspace(|workspace, window, cx| {
            let tab = workspace.active().unwrap().clone();
            tab.update(cx, |tab, cx| tab.replace(0..3, "My", window, cx));
        });
        write(&scene.path("a.md"), "Their text.\n");
        scene.press("cmd-r");
        assert_eq!(scene.tab(|tab, cx| tab.conflicts(cx).len()), 1);
        scene.change(|values| values.saves_automatically = true);
        // A pause does not decide for the user.
        assert_eq!(scene.read("a.md"), "Their text.\n");
        scene.click(button);
        assert_eq!(scene.tab(|tab, cx| tab.conflicts(cx).len()), 0);
        assert_eq!(scene.text(), expected);
        assert_eq!(scene.read("a.md"), expected);
    }
}

#[gpui_kit::test]
fn a_deleted_file_returns_only_after_a_decision(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    fs::remove_file(scene.path("a.md")).unwrap();
    scene.press("cmd-r");
    scene.input("Not ");
    assert_eq!(scene.tab(|tab, _| tab.state().clone()), SaveState::Missing);
    assert!(!scene.path("a.md").exists());
    scene.click("save-again");
    assert_eq!(scene.read("a.md"), "Not One.\n");
}

#[gpui_kit::test]
fn the_app_explains_why_a_file_is_not_writable(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("sub/a.md", "One.\n")]);
    scene.open("sub/a.md", "One");
    let folder = scene.path("sub");
    let writable = fs::metadata(&folder).unwrap().permissions();
    let mut closed = writable.clone();
    closed.set_readonly(true);
    fs::set_permissions(&folder, closed).unwrap();
    scene.input("Not ");
    let state = scene.tab(|tab, _| tab.state().clone());
    fs::set_permissions(&folder, writable).unwrap();
    assert!(matches!(state, SaveState::Failed(_)), "{state:?}");
    scene.click("save-again");
    assert_eq!(scene.read("sub/a.md"), "Not One.\n");
}

const REVIEWED: &str = "In order to start, simply click here.\n\nThe file is read by the app.\n";

#[gpui_kit::test]
fn apply_changes_the_text_and_undo_restores_it(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", REVIEWED)]);
    scene.open("a.md", "In order");
    scene.press("cmd-;");
    assert_eq!(scene.selected(), "In order to");
    assert_eq!(scene.tab(|tab, _| tab.open_note()), Some(0));
    scene.click("apply");
    assert!(scene.text().starts_with("To start, simply"));
    scene.press("cmd-; cmd-enter");
    assert!(scene.text().starts_with("To start, click here."));
    assert_eq!(scene.read("a.md"), scene.text());
    scene.dispatch(input::Undo);
    assert!(scene.text().starts_with("To start, simply click"));
}

#[gpui_kit::test]
fn the_menus_and_the_palette_change_the_text(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One line.\n")]);
    scene.open("a.md", "line");
    scene.dispatch(input::SelectAll);
    assert_eq!(scene.selected(), "One line.\n");
    scene.dispatch(input::Cut);
    assert_eq!(scene.text(), "");
    scene.dispatch(input::Undo);
    assert_eq!(scene.text(), "One line.\n");
    scene.press("cmd-up shift-alt-right cmd-b");
    assert_eq!(scene.text(), "**One** line.\n");
    scene.press("cmd-k");
    scene.input("strike");
    scene.press("enter");
    assert_eq!(scene.text(), "**~~One~~** line.\n");
    // The focus is in the sidebar.
    scene.press("cmd-1 cmd-z cmd-z");
    assert_eq!(scene.text(), "One line.\n");
    scene.dispatch(Run(Command::Heading(Some(2))));
    assert_eq!(scene.text(), "## One line.\n");
}

#[gpui_kit::test]
fn one_undo_restores_the_deleted_rows(cx: &mut TestAppContext) {
    const TABLE: &str = "| a | b |\n|---|---|\n| c | d |\n| e | f |\n| g | h |\n";
    let mut scene = Scene::new(cx, &[("a.md", TABLE)]);
    scene.open("a.md", "c |");
    scene.press("shift-down ctrl-cmd-backspace");
    assert_eq!(scene.text(), "| a | b |\n|---|---|\n| g | h |\n");
    assert_eq!(scene.read("a.md"), scene.text());
    scene.dispatch(input::Undo);
    assert_eq!(scene.text(), TABLE);
    // The column of the insertion point disappears, and the other selected one stays.
    scene.open("a.md", "c |");
    scene.press("shift-alt-right shift-alt-right ctrl-shift-cmd-backspace");
    assert_eq!(scene.text(), "| a |\n|---|\n| c |\n| e |\n| g |\n");
    scene.dispatch(input::Undo);
    assert_eq!(scene.text(), TABLE);
}

#[gpui_kit::test]
fn stet_keeps_the_text_after_changes_around_it(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", REVIEWED)]);
    let kept = |scene: &mut Scene<'_>| {
        scene.tab(|tab, _| {
            let kept = tab.notes().iter().filter(|note| note.is_kept);
            kept.map(|note| note.finding.range.start)
                .collect::<Vec<_>>()
        })
    };
    scene.open("a.md", "In order");
    scene.press("cmd-;");
    scene.click("keep");
    assert_eq!(kept(&mut scene), [0]);
    assert_eq!(scene.text(), REVIEWED);
    scene.open("a.md", "In order");
    scene.input("A new sentence. ");
    assert_eq!(kept(&mut scene), ["A new sentence. ".len()]);
    // The next finding is not the kept one.
    scene.press("cmd-;");
    assert_eq!(scene.selected(), "simply");
    // The same command takes the decision back.
    scene.press("cmd-; shift-cmd-;");
    scene.open("a.md", "In order");
    scene.press("alt-cmd-enter");
    assert_eq!(kept(&mut scene), Vec::<usize>::new());
}

#[gpui_kit::test]
fn a_mark_in_the_margin_opens_its_card(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", REVIEWED)]);
    scene.open("a.md", "The file");
    scene.click(("mark", 1_usize));
    assert_eq!(scene.tab(|tab, _| tab.open_note()), Some(1));
    scene.click(("mark", 1_usize));
    assert_eq!(scene.tab(|tab, _| tab.open_note()), None);
    scene.click(("mark", 1_usize));
    scene.press("escape");
    assert_eq!(scene.tab(|tab, _| tab.open_note()), None);
    // A click on a mark does not take the keyboard from the text.
    scene.input("Now. ");
    assert!(scene.text().contains("Now. The file is read"));
    scene.press("shift-cmd-r");
    scene.act(|window, _| assert!(window.try_find(("mark", 1_usize)).is_none()));
}

#[gpui_kit::test]
fn the_list_of_findings_filters_by_kind(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", REVIEWED)]);
    scene.open("a.md", "The file");
    let rows = |scene: &mut Scene<'_>| {
        scene.act(|window, _| {
            (0..9_usize)
                .filter(|index| window.try_find(("keep-row", *index)).is_some())
                .count()
        })
    };
    let all = rows(&mut scene);
    scene.click("Delete");
    assert!(rows(&mut scene) < all);
    scene.click("All");
    assert_eq!(rows(&mut scene), all);
}

#[gpui_kit::test]
fn the_search_continues_at_the_other_end(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "A job, a Job, and a jobs list.\n")]);
    scene.open("a.md", "and");
    scene.press("cmd-f");
    scene.input("job");
    let current = |scene: &mut Scene<'_>| {
        scene.tab(|tab, _| {
            let (results, current) = tab.search();
            (current, results.len())
        })
    };
    assert_eq!(current(&mut scene), (2, 3));
    scene.press("enter");
    assert_eq!(current(&mut scene), (0, 3));
    scene.press("shift-cmd-g");
    assert_eq!(current(&mut scene), (2, 3));
    scene.click("Match complete words");
    assert_eq!(current(&mut scene).1, 2);
    scene.press("escape");
    assert_eq!(current(&mut scene).1, 0);
    // The user continues to write at the result.
    scene.input("task");
    assert!(scene.text().contains("task"));
}

#[gpui_kit::test]
fn the_search_in_the_folder_opens_a_result(cx: &mut TestAppContext) {
    let files = [("a.md", "One job.\n"), ("b.md", "Two\n\nmore jobs.\n")];
    let mut scene = Scene::new(cx, &files);
    scene.press("cmd-2");
    scene.input("job");
    scene.act(|window, _| assert!(window.try_find(("row", 3_usize)).is_some()));
    scene.click(("row", 3_usize));
    assert_eq!(scene.names(), ["b.md"]);
    assert_eq!(scene.selected(), "job");
}

#[gpui_kit::test]
fn a_rename_changes_the_links_and_the_document(cx: &mut TestAppContext) {
    let files = [
        ("a.md", "See [b](b.md).\n"),
        ("b.md", "# B\n\nIn order to read, open it.\n"),
    ];
    let mut scene = Scene::new(cx, &files);
    scene.open("b.md", "In order");
    scene.press("alt-cmd-enter");
    scene.dispatch(actions::Rename);
    scene.input("c");
    scene.press("enter");
    assert_eq!(scene.read("a.md"), "See [b](c.md).\n");
    assert_eq!(scene.names(), ["c.md"]);
    // The decision of the user follows the file.
    assert!(scene.tab(|tab, _| tab.notes()[0].is_kept));
    scene.input("x");
    assert!(scene.read("c.md").contains('x'));
    assert!(!scene.path("b.md").exists());
}

#[gpui_kit::test]
fn the_tree_moves_a_file_to_the_trash(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("b.md", "Two.\n")]);
    scene.open("a.md", "One");
    scene.press("cmd-1 down cmd-backspace");
    assert!(!scene.path("a.md").exists());
    assert!(scene.path("b.md").exists());
    assert!(scene.names().is_empty());
}

#[gpui_kit::test]
fn the_keyboard_opens_a_file_of_the_tree(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("sub/a.md", "One.\n"), ("b.md", "Two.\n")]);
    scene.press("cmd-1 down left down enter");
    assert_eq!(scene.names(), ["b.md"]);
    scene.press("cmd-1 up right right enter");
    assert_eq!(scene.names(), ["b.md", "a.md"]);
}

#[gpui_kit::test]
fn a_draft_opens_again_after_a_restart(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One two.\n")]);
    scene.open("a.md", "two");
    scene.press("cmd-n");
    scene.input("An idea");
    let (window, shell) = open_window(scene.cx);
    scene.window = window;
    scene.shell = shell;
    scene.act(|_, _| {});
    assert_eq!(scene.names(), ["a.md", "Untitled"]);
    assert_eq!(scene.text(), "An idea");
    scene.press("ctrl-tab");
    let caret = scene.tab(|tab, cx| tab.editor().read(cx).document().selection().head);
    assert_eq!(caret, 4);
}

#[gpui_kit::test]
fn a_draft_gets_a_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.press("cmd-n");
    scene.input("# Release notes");
    let draft = scene.tab(|tab, _| tab.path().to_owned());
    assert!(draft.exists());
    scene.press("cmd-s");
    let path = scene.path("new.md");
    scene.cx.simulate_new_path_selection(|_| Some(path));
    scene.act(|_, _| {});
    assert_eq!(scene.read("new.md"), "# Release notes");
    assert_eq!(scene.names(), ["new.md"]);
    assert!(!draft.exists());
}

#[gpui_kit::test]
fn a_document_with_unsaved_changes_asks_before_it_closes(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.change(|values| values.saves_automatically = false);
    scene.open("a.md", "One");
    scene.input("Not ");
    scene.press("cmd-w");
    assert_eq!(scene.names(), ["a.md"]);
    scene.click("cancel");
    assert_eq!(scene.names(), ["a.md"]);
    scene.press("cmd-w");
    scene.click("save");
    assert_eq!(scene.read("a.md"), "Not One.\n");
    assert!(scene.names().is_empty());

    scene.open("a.md", "One");
    scene.input("really ");
    scene.press("cmd-w");
    scene.click("discard");
    assert_eq!(scene.read("a.md"), "Not One.\n");
    assert!(scene.names().is_empty());
}

#[gpui_kit::test]
fn each_button_of_the_question_reacts_to_the_keyboard(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.change(|values| values.saves_automatically = false);
    scene.open("a.md", "One");
    scene.input("Not ");
    // Save has the focus, and Cancel is the button before it.
    for key in ["enter", "space"] {
        scene.press("cmd-w shift-tab");
        scene.press(key);
        assert!(
            !scene.act(|window, cx| window.has_active_dialog(cx)),
            "{key}"
        );
        assert_eq!(scene.names(), ["a.md"], "{key}");
        assert_eq!(scene.read("a.md"), "One.\n", "{key}");
    }
    scene.press("cmd-w enter");
    assert_eq!(scene.read("a.md"), "Not One.\n");
    assert!(scene.names().is_empty());

    scene.open("a.md", "One");
    scene.input("really ");
    scene.press("cmd-w shift-tab shift-tab enter");
    assert_eq!(scene.read("a.md"), "Not One.\n");
    assert!(scene.names().is_empty());
}

#[gpui_kit::test]
fn cancel_keeps_the_name_of_a_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    scene.dispatch(actions::Rename);
    scene.input("b");
    scene.press("tab enter");
    assert!(!scene.act(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(scene.names(), ["a.md"]);
    assert!(!scene.path("b.md").exists());
}

#[gpui_kit::test]
fn the_window_closes_after_the_last_save(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.open("a.md", "One");
    scene.act_now(|window, cx| {
        window.input("Not ", cx);
        window.dispatch_action(Box::new(actions::Quit), cx);
    });
    assert_eq!(scene.read("a.md"), "Not One.\n");
    let windows = scene.cx.update(|cx| cx.windows().len());
    assert_eq!(windows, 0);
}

#[gpui_kit::test]
fn the_export_is_a_complete_page(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "# Title\n\nSome *text*.\n")]);
    scene.open("a.md", "Some");
    scene.press("shift-cmd-e");
    let path = scene.path("a.html");
    scene.cx.simulate_new_path_selection(|_| Some(path));
    scene.act(|_, _| {});
    let page = scene.read("a.html");
    assert!(page.contains("<em>text</em>"), "{page}");
    scene.dispatch(actions::CopyPlainText);
    let copied = scene.cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(
        copied.as_deref().map(str::trim),
        Some("Title\n\nSome text.")
    );
}
