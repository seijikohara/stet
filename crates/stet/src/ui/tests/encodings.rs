//! Documents with another encoding than UTF-8.

use stet_core::document::{Contents, Encoding, Format};

use super::*;

const NOTE: &str = "これはメモです。\n";
/// The bytes in Shift_JIS are also valid in EUC-JP.
pub(super) const HALF_WIDTH: &str = "job ｶﾀｶﾅ､ｶﾀｶﾅ｡\n";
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
