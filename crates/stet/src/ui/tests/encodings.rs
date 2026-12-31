//! Documents with another encoding than UTF-8.

use stet_core::document::{Contents, Encoding, Format};

use super::*;
use crate::format;

const NOTE: &str = "これはメモです。\n";
/// The bytes in Shift_JIS are also valid in EUC-JP.
pub(super) const HALF_WIDTH: &str = "job ｶﾀｶﾅ､ｶﾀｶﾅ｡\n";
/// The bytes in UTF-8 are also valid in Shift_JIS.
const ROMANIAN: &str = "job: roșii [b](b.md)\n";
/// The place of UTF-8 in the question about the encoding of the text.
const ROMANIAN_CHOICE: usize = 1;
/// A save needs fewer steps of the test scheduler. More steps mean that it repeats itself.
const STEP_LIMIT: usize = 1000;

pub(super) fn encoded(text: &str, encoding: Encoding) -> Vec<u8> {
    let format = Format {
        encoding,
        line_ending: LineEnding::CrLf,
    };
    Contents::new(text, format).to_bytes().unwrap()
}

impl Scene<'_> {
    /// Opens a file with these bytes.
    fn open_bytes(&mut self, name: &str, bytes: &[u8]) {
        let path = self.path(name);
        fs::write(&path, bytes).unwrap();
        self.workspace(|workspace, window, cx| {
            workspace.open_file(path, Target::Unchanged, window, cx);
        });
    }

    fn bytes(&self, name: &str) -> Vec<u8> {
        fs::read(self.path(name)).unwrap()
    }

    fn encoding(&mut self) -> Encoding {
        self.tab(|tab, cx| tab.format(cx).encoding)
    }

    fn asks(&mut self) -> bool {
        self.act(|window, cx| window.has_active_dialog(cx))
    }

    /// Returns the names of the files that the folder does not contain.
    fn problems(&mut self) -> Vec<String> {
        self.workspace(|workspace, _, _| {
            let problems = workspace.index().unwrap().problems().iter();
            problems
                .map(|problem| format::name(&problem.path))
                .collect()
        })
    }

    /// Replaces a word in the folder, and restores it. Returns the changed file.
    fn replace_and_undo(&mut self, name: &str, new: &str) -> Vec<u8> {
        self.prepare_replacement("job", new);
        self.click("replace");
        let changed = self.bytes(name);
        self.dispatch(actions::UndoFileChanges);
        changed
    }

    /// Renames `b.md` to `c.md`, and restores the name. Returns the changed file.
    fn rename_and_undo(&mut self, name: &str) -> String {
        let (from, to) = (self.path("b.md"), self.path("c.md"));
        self.workspace(|workspace, window, cx| {
            let index = workspace.index().unwrap();
            let plan = index.rename(&from, &to, &stet_core::Control::default());
            workspace.rename(plan.unwrap(), window, cx);
        });
        let changed = self.read(name);
        self.dispatch(actions::UndoFileChanges);
        changed
    }
}

#[gpui_kit::test]
fn a_save_keeps_the_encoding(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    for encoding in [
        Encoding::ShiftJis,
        Encoding::EucJp,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
    ] {
        let name = format!("{}.md", encoding.label());
        scene.open_bytes(&name, &encoded(NOTE, encoding));
        assert_eq!(scene.text(), NOTE);
        assert_eq!(scene.encoding(), encoding);
        scene.input("はい\n");
        let expected = encoded(&format!("はい\n{NOTE}"), encoding);
        assert_eq!(scene.bytes(&name), expected, "{encoding:?}");
        assert!(!scene.tab(Tab::is_modified));
    }
}

#[gpui_kit::test]
fn a_character_that_the_encoding_does_not_have_stops_the_save(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    let bytes = encoded(NOTE, Encoding::ShiftJis);
    scene.open_bytes("a.md", &bytes);
    scene.input("😀");
    assert_eq!(scene.bytes("a.md"), bytes);
    let state = scene.tab(|tab, _| tab.state().clone());
    let SaveState::Unencodable(error) = state else {
        panic!("the app saved the text: {state:?}");
    };
    assert!(error.contains("Shift_JIS has no character “😀”"), "{error}");
    // The app saves the text again without the character.
    scene.press("backspace");
    scene.input("は");
    let expected = encoded(&format!("は{NOTE}"), Encoding::ShiftJis);
    assert_eq!(scene.bytes("a.md"), expected);
    // The button of the message converts the file.
    scene.input("😀");
    assert!(scene.tab(Tab::is_modified));
    scene.click("save-again");
    assert_eq!(scene.read("a.md"), "は😀これはメモです。\r\n");
    assert_eq!(scene.encoding(), Encoding::Utf8);
    assert!(!scene.tab(Tab::is_modified));
}

#[gpui_kit::test]
fn the_signs_of_an_input_method_do_not_stop_the_save(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    let bytes = encoded(NOTE, Encoding::ShiftJis);
    scene.open_bytes("a.md", &bytes);
    // The sign `¢` has fewer bytes in UTF-8 than the one of Shift_JIS.
    scene.input("10¢〜20¢");
    scene.input("、");
    let text = format!("10￠～20￠、{NOTE}");
    assert_eq!(scene.text(), text);
    assert_eq!(scene.bytes("a.md"), encoded(&text, Encoding::ShiftJis));
    assert!(!scene.tab(Tab::is_modified));
    while scene.tab(|tab, cx| tab.editor().read(cx).document().can_undo()) {
        scene.press("cmd-z");
    }
    assert_eq!(scene.text(), NOTE);
    assert_eq!(scene.bytes("a.md"), bytes);
}

#[gpui_kit::test]
fn the_search_finds_the_signs_of_an_input_method(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    let text = "9〜17、18～20です。\n";
    let expected = "9～18、18～20です。\n";
    for (name, bytes, found) in [
        (
            "a.md",
            encoded("9～17、18～20です。\n", Encoding::ShiftJis),
            2,
        ),
        ("b.md", text.as_bytes().to_vec(), 1),
    ] {
        scene.open_bytes(name, &bytes);
        scene.press("alt-cmd-f");
        scene.input("〜");
        let results = scene.tab(|tab, _| tab.search().0.len());
        assert_eq!(results, found, "{name}");
        scene.press("escape");
    }
    scene.press("cmd-r shift-cmd-f");
    scene.input("9〜17");
    scene.click("replace-in-folder");
    scene.input("9〜18");
    scene.click("replace");
    assert_eq!(scene.bytes("a.md"), encoded(expected, Encoding::ShiftJis));
    assert_eq!(scene.read("b.md"), "9〜18、18～20です。\n");
}

#[gpui_kit::test]
fn the_command_converts_a_document(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    scene.change(|values| values.saves_automatically = false);
    let bytes = encoded(NOTE, Encoding::Utf16Le);
    scene.open_bytes("a.md", &bytes);
    scene.dispatch(actions::ConvertToUtf8);
    assert!(scene.tab(Tab::is_modified));
    assert_eq!(scene.bytes("a.md"), bytes);
    scene.dispatch(actions::Save);
    assert_eq!(scene.read("a.md"), "これはメモです。\r\n");
    assert!(!scene.tab(Tab::is_modified));
}

#[gpui_kit::test]
fn a_conversion_during_a_save_stays(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    scene.open_bytes("a.md", &encoded(NOTE, Encoding::EucJp));
    scene.act(|window, cx| {
        window.input("は", cx);
        window.dispatch_action(Box::new(actions::Save), cx);
        window.dispatch_action(Box::new(actions::ConvertToUtf8), cx);
    });
    assert_eq!(scene.read("a.md"), "はこれはメモです。\r\n");
    assert_eq!(scene.encoding(), Encoding::Utf8);
}

#[gpui_kit::test]
fn the_user_selects_an_uncertain_encoding(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    // The bytes are `､｢` in Shift_JIS, and `あ` in EUC-JP. The version with kana is first.
    let bytes = encoded("あ", Encoding::EucJp);
    scene.open_bytes("a.md", &bytes);
    assert!(scene.asks());
    assert!(scene.names().is_empty());
    scene.click("cancel");
    assert!(!scene.asks() && scene.names().is_empty());
    scene.open_bytes("a.md", &bytes);
    scene.click(("encoding", 0_usize));
    assert!(!scene.asks());
    assert_eq!(scene.text(), "あ");
    scene.input("い");
    assert_eq!(scene.bytes("a.md"), encoded("いあ", Encoding::EucJp));
    // The app remembers the answer when another application changes the file.
    fs::write(scene.path("a.md"), &bytes).unwrap();
    let tab = scene.workspace(|workspace, _, _| workspace.active().unwrap().clone());
    scene.act(|_, cx| tab.update(cx, Tab::check_file));
    assert_eq!(scene.text(), "あ");
}

#[gpui_kit::test]
fn the_folder_contains_the_text_of_another_encoding(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("b.md", "Two.\n")]);
    let note = "これは[リンク](b.md)です。\n";
    scene.open_bytes("a.md", &encoded(note, Encoding::ShiftJis));
    scene.open("b.md", "Two");
    let (from, to) = (scene.path("b.md"), scene.path("😀.md"));
    let mut rename = |to: &Path| {
        scene.workspace(|workspace, window, cx| {
            workspace.refresh(cx);
            let index = workspace.index().unwrap();
            let plan = index.rename(&from, to, &stet_core::Control::default());
            workspace.rename(plan.unwrap(), window, cx);
        });
    };
    // The page cannot contain the new name, so no file changes.
    rename(&to);
    rename(&from.with_file_name("c.md"));
    assert!(!scene.path("😀.md").exists());
    let expected = encoded(&note.replace("b.md", "c.md"), Encoding::ShiftJis);
    assert_eq!(scene.bytes("a.md"), expected);
}

#[gpui_kit::test]
fn half_width_katakana_do_not_become_kanji(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    scene.open_bytes("a.md", &encoded(HALF_WIDTH, Encoding::ShiftJis));
    assert!(scene.asks());
    scene.click(("encoding", 1_usize));
    assert_eq!(scene.text(), HALF_WIDTH);
    // The selected encoding stays, although EUC-JP can also read the file.
    let twice = HALF_WIDTH.repeat(2);
    fs::write(scene.path("a.md"), encoded(&twice, Encoding::ShiftJis)).unwrap();
    scene.press("cmd-r");
    assert_eq!(scene.text(), twice);
    scene.input("は");
    let expected = encoded(&format!("は{twice}"), Encoding::ShiftJis);
    assert_eq!(scene.bytes("a.md"), expected);
}

#[gpui_kit::test]
fn a_save_ends_after_another_app_adds_a_byte_order_mark(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    for encoding in [Encoding::ShiftJis, Encoding::EucJp] {
        let name = format!("{}.md", encoding.label());
        scene.open_bytes(&name, &encoded(NOTE, encoding));
        write(&scene.path(&name), "\u{FEFF}Note.\r\n");
        scene.press("cmd-r");
        assert_eq!(scene.text(), "Note.\n");
        assert_eq!(scene.encoding(), Encoding::Utf8WithMark);
        scene.step(|window, cx| {
            window.input("My ", cx);
            window.dispatch_action(Box::new(actions::Save), cx);
        });
        let is_idle = (0..STEP_LIMIT).any(|_| !scene.cx.executor().tick());
        if !is_idle {
            // Without the file, the app stops. The end of the test waits for the app.
            fs::remove_file(scene.path(&name)).unwrap();
            scene.cx.run_until_parked();
            panic!("the app repeats the save: {encoding:?}");
        }
        assert_eq!(scene.read(&name), "\u{FEFF}My Note.\r\n");
        assert!(!scene.tab(Tab::is_modified));
        // The next character needs no question about the encoding.
        scene.input("日記: ");
        assert_eq!(scene.read(&name), "\u{FEFF}My 日記: Note.\r\n");
    }
}

#[gpui_kit::test]
fn the_folder_contains_a_file_after_the_selection_of_its_encoding(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", ROMANIAN), ("b.md", "Two.\n")]);
    assert_eq!(scene.problems(), ["a.md"]);
    scene.open("a.md", "job");
    scene.click(("encoding", ROMANIAN_CHOICE));
    assert_eq!(scene.text(), ROMANIAN);
    let check = |scene: &mut Scene<'_>, state: &str| {
        assert!(scene.problems().is_empty(), "{state}");
        let replaced = scene.replace_and_undo("a.md", "作業");
        assert_eq!(
            replaced,
            ROMANIAN.replace("job", "作業").as_bytes(),
            "{state}"
        );
        let renamed = scene.rename_and_undo("a.md");
        assert_eq!(renamed, ROMANIAN.replace("b.md", "c.md"), "{state}");
        assert_eq!(scene.read("a.md"), ROMANIAN, "{state}");
    };
    check(&mut scene, "open");
    scene.dispatch(actions::CloseTab);
    assert!(scene.names().is_empty());
    check(&mut scene, "closed");
    scene.quit_at_once();
    scene.start();
    scene.finish_start();
    assert!(scene.names().is_empty());
    check(&mut scene, "after a start");
    // The app asks again, so the user can correct the selection.
    scene.open("a.md", "job");
    assert!(scene.asks());
}

#[gpui_kit::test]
fn the_folder_uses_the_encoding_of_an_open_document(cx: &mut TestAppContext) {
    // The bytes are `他 job` and `他 作業` in EUC-JP. The first text is `¾ job` in UTF-8.
    const JOB: &[u8] = b"\xC2\xBE job\r\n";
    const TASK: &[u8] = b"\xC2\xBE \xBA\xEE\xB6\xC8\r\n";
    let mut scene = Scene::new(cx, &[("z.md", "")]);
    // The bytes of the longer text decide the encoding.
    scene.open_bytes("a.md", &encoded("これは他 job\n", Encoding::EucJp));
    scene.press("cmd-up shift-right shift-right shift-right backspace");
    assert_eq!(scene.bytes("a.md"), JOB);
    assert_eq!(scene.replace_and_undo("a.md", "作業"), TASK);
    assert_eq!(scene.bytes("a.md"), JOB);
    assert_eq!(scene.text(), "他 job\n");
}

#[gpui_kit::test]
fn a_change_by_another_app_ends_the_effect_of_a_selection(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", ROMANIAN)]);
    scene.open("a.md", "job");
    scene.click(("encoding", ROMANIAN_CHOICE));
    scene.dispatch(actions::CloseTab);
    let text = "これは job です。\n";
    fs::write(scene.path("a.md"), encoded(text, Encoding::ShiftJis)).unwrap();
    scene.press("cmd-r");
    assert!(scene.problems().is_empty());
    let expected = encoded(&text.replace("job", "作業"), Encoding::ShiftJis);
    assert_eq!(scene.replace_and_undo("a.md", "作業"), expected);
    scene.workspace({
        let path = scene.path("a.md");
        move |workspace, window, cx| workspace.open_file(path, Target::Unchanged, window, cx)
    });
    assert_eq!(scene.text(), text);
    assert_eq!(scene.encoding(), Encoding::ShiftJis);
}

#[gpui_kit::test]
fn the_app_remembers_a_conversion(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("b.md", "Two.\n")]);
    scene.open_bytes("a.md", &encoded(ROMANIAN, Encoding::Utf16Le));
    scene.dispatch(actions::ConvertToUtf8);
    let converted = ROMANIAN.replace('\n', "\r\n");
    assert_eq!(scene.read("a.md"), converted);
    scene.dispatch(actions::CloseTab);
    assert!(scene.problems().is_empty());
    // The selection follows the file to its new name.
    let (from, to) = (scene.path("a.md"), scene.path("d.md"));
    scene.workspace(|workspace, window, cx| {
        let index = workspace.index().unwrap();
        let plan = index.rename(&from, &to, &stet_core::Control::default());
        workspace.rename(plan.unwrap(), window, cx);
    });
    scene.press("cmd-r");
    assert!(scene.problems().is_empty());
    let renamed = scene.rename_and_undo("d.md");
    assert_eq!(renamed, converted.replace("b.md", "c.md"));
}

#[gpui_kit::test]
fn a_new_text_replaces_the_selection_for_its_file(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("b.md", "¾ job\n")]);
    let (old, new) = (scene.path("a.md"), scene.path("b.md"));
    fs::write(&old, encoded("他 job\n", Encoding::EucJp)).unwrap();
    scene.workspace(|workspace, window, cx| {
        let path = old.clone();
        workspace.open_file_as(path, Encoding::EucJp, Target::Unchanged, window, cx);
    });
    assert_eq!(scene.text(), "他 job\n");
    scene.dispatch(actions::CloseTab);
    // The user agrees to replace the file.
    scene.workspace(|workspace, window, cx| {
        workspace.open_file(new, Target::Unchanged, window, cx);
    });
    scene.workspace(|workspace, _, cx| {
        let tab = workspace.active().unwrap().clone();
        workspace.save_as(&tab, old, cx).detach();
    });
    scene.dispatch(actions::CloseTab);
    let replaced = scene.replace_and_undo("a.md", "作業");
    assert_eq!(replaced, "¾ 作業\n".as_bytes());
}

#[gpui_kit::test]
fn the_app_forgets_the_encodings_of_files_that_are_gone(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", ""), ("b.md", "")]);
    let paths = [scene.path("a.md"), scene.path("b.md")];
    scene.change(|values| {
        for path in &paths {
            values.select_encoding(path, Encoding::Utf8);
        }
    });
    fs::remove_file(&paths[0]).unwrap();
    scene.quit_at_once();
    scene.start();
    scene.finish_start();
    let known = scene.cx.update(|cx| Settings::get(cx).encodings.clone());
    let known: Vec<_> = known.into_iter().map(|known| known.path).collect();
    assert_eq!(known, paths[1..]);
}

#[gpui_kit::test]
fn the_search_names_the_number_of_the_other_documents(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", ROMANIAN), ("b.md", "Two.\n")]);
    let omission = |scene: &mut Scene<'_>| {
        scene.act(|window, _| {
            let button = window.try_find("uncertain-documents")?;
            button.label().map(str::to_owned)
        })
    };
    scene.press("shift-cmd-f");
    assert_eq!(omission(&mut scene), None, "without a search");
    scene.input("job");
    let expected = "Stet did not search 1 document, because its encoding is uncertain.";
    assert_eq!(omission(&mut scene).as_deref(), Some(expected));
    fs::write(scene.path("c.md"), encoded(HALF_WIDTH, Encoding::ShiftJis)).unwrap();
    scene.press("cmd-r");
    let expected = "Stet did not search 2 documents, because their encoding is uncertain.";
    assert_eq!(omission(&mut scene).as_deref(), Some(expected));
    fs::remove_file(scene.path("c.md")).unwrap();
    scene.press("cmd-r");
    // The button opens the list of the documents.
    scene.click("uncertain-documents");
    scene.press("down enter");
    assert!(scene.asks());
    scene.click(("encoding", ROMANIAN_CHOICE));
    assert_eq!(scene.names(), ["a.md"]);
    scene.press("shift-cmd-f");
    assert_eq!(omission(&mut scene), None, "after the selection");
    scene.act(|window, _| assert!(window.try_find("replace-in-folder").is_some()));
}
