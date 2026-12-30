//! The links of a document, and the symbolic links of the disk.

use std::os::unix::fs::symlink;

use stet_core::markdown::{Link, LinkKind};

use super::*;

impl Scene<'_> {
    /// Opens a link as a click with the Command key does.
    fn follow(&mut self, target: &str) -> Option<String> {
        let link = Link {
            kind: LinkKind::Inline,
            target: target.to_owned(),
            title: None,
            destination: None,
        };
        self.workspace(|workspace, window, cx| {
            let tab = workspace.active().unwrap().clone();
            workspace.open_link(&tab, &link, window, cx);
        });
        self.cx.opened_url()
    }

    fn save_as(&mut self, path: PathBuf) {
        self.dispatch(actions::SaveAs);
        self.cx.simulate_new_path_selection(|_| Some(path));
        self.act(|_, _| {});
    }

    fn messages(&mut self) -> usize {
        self.act(|window, cx| window.notifications(cx).len())
    }
}

#[gpui_kit::test]
fn only_a_link_that_cannot_start_an_app_leaves_the_app(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("sub/b.md", "Two.\n")]);
    scene.open("a.md", "One");
    for url in ["https://a.example/x", "MAILTO:a@b.example", "tel:+1"] {
        assert_eq!(scene.follow(url).as_deref(), Some(url));
    }
    assert_eq!(scene.messages(), 0);
    let last = scene.cx.opened_url();
    for url in [
        "file:///Applications/Calculator.app",
        "x-apple.systempreferences:",
        "javascript:alert(1)",
        "//a.example/x",
    ] {
        assert_eq!(scene.follow(url), last, "{url}");
        assert_eq!(scene.messages(), 1, "{url}");
    }
    // A document of the folder opens in the app.
    scene.follow("sub/b.md");
    assert_eq!(scene.names(), ["a.md", "b.md"]);
    assert_eq!(scene.cx.opened_url(), last);
}

#[gpui_kit::test]
fn a_new_file_behind_a_symbolic_link_has_one_document(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("real/b.md", "Two.\n")]);
    symlink(scene.path("real/b.md"), scene.path("link.md")).unwrap();
    symlink(scene.path("real"), scene.path("folder")).unwrap();
    scene.open("a.md", "One");
    // The file exists, or only its folder.
    for (chosen, resolved) in [("link.md", "real/b.md"), ("folder/new.md", "real/new.md")] {
        let (chosen, resolved) = (scene.path(chosen), scene.path(resolved));
        scene.save_as(chosen.clone());
        assert_eq!(scene.tab(|tab, _| tab.path().to_owned()), resolved);
        assert_eq!(fs::read_to_string(&resolved).unwrap(), "One.\n");
        scene.workspace(|workspace, window, cx| {
            workspace.open_file(chosen, Target::Unchanged, window, cx);
        });
        assert_eq!(scene.names().len(), 1);
    }
    let link = scene.path("link.md");
    assert!(link.symlink_metadata().unwrap().is_symlink());
}

#[gpui_kit::test]
fn a_document_does_not_replace_another_open_document(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("b.md", "Two.\n")]);
    symlink(scene.path("b.md"), scene.path("link.md")).unwrap();
    scene.open("b.md", "Two");
    scene.open("a.md", "One");
    let link = scene.path("link.md");
    scene.save_as(link);
    assert_eq!(scene.messages(), 1);
    assert_eq!(scene.read("b.md"), "Two.\n");
    assert_eq!(scene.names(), ["b.md", "a.md"]);
}

#[gpui_kit::test]
fn the_own_file_as_a_new_file_is_a_normal_save(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n\nTwo.\n")]);
    scene.open("a.md", "Two");
    write(&scene.path("a.md"), "Zero.\n\nOne.\n\nTwo.\n");
    scene.act_now(|window, cx| window.input("Not ", cx));
    // The file system of macOS ignores the case.
    let path = scene.path("A.md");
    scene.save_as(path);
    // The save adds the change of the other application.
    assert_eq!(scene.read("a.md"), "Zero.\n\nOne.\n\nNot Two.\n");
    scene.press("cmd-n");
    scene.input("An idea");
    let draft = scene.tab(|tab, _| tab.path().to_owned());
    scene.save_as(draft.clone());
    assert_eq!(fs::read_to_string(draft).unwrap(), "An idea");
}
