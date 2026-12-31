//! Web pages, PDF files, and the print command.

use std::cell::RefCell;

use stet_macos::PrintTarget;

use super::*;
use crate::{environment::PrintAnswer, ui::shell::ExportFormat};

thread_local! {
    /// The pages that the app printed, with their titles.
    static PRINTED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    /// The open print dialogs.
    static DIALOGS: RefCell<Vec<PrintAnswer>> = const { RefCell::new(Vec::new()) };
}

impl Scene<'_> {
    /// Writes the page instead of a PDF file, and remembers the printed pages. A document
    /// with the title `broken.md` causes an error.
    fn keep_pages(&mut self) {
        self.cx.update(|cx| {
            let environment = Environment::get(cx).clone();
            cx.set_global(Environment {
                print_html: |html, title, _, target, finish| {
                    finish(match target {
                        _ if title == "broken.md" => Err("No paper".to_owned()),
                        PrintTarget::Printer => {
                            let page = (title.to_owned(), html.to_owned());
                            PRINTED.with_borrow_mut(|pages| pages.push(page));
                            Ok(true)
                        }
                        PrintTarget::Pdf(file) => {
                            fs::write(file, html).unwrap();
                            Ok(true)
                        }
                    });
                },
                ..environment
            });
        });
    }

    fn export(&mut self, name: &str, format: ExportFormat) {
        let (shell, path) = (self.shell.clone(), self.path(name));
        self.act(|window, cx| {
            let tab = shell
                .read(cx)
                .workspace()
                .read(cx)
                .active()
                .unwrap()
                .clone();
            shell.update(cx, |shell, cx| {
                shell.export_to(&tab, path, format, window, cx)
            });
        });
    }
}

#[gpui_kit::test]
fn a_pdf_file_has_the_content_of_the_web_page(cx: &mut TestAppContext) {
    let text = "# Title\n\n![a](a.png)\n\n<script>x</script>\n";
    let mut scene = Scene::new(cx, &[("a.md", text), ("a.png", "image")]);
    scene.keep_pages();
    scene.open("a.md", "Title");
    scene.act_now(|window, cx| window.input("Latest ", cx));
    scene.export("a.html", ExportFormat::Html);
    scene.export("a.pdf", ExportFormat::Pdf);
    let (html, pdf) = (scene.read("a.html"), scene.read("a.pdf"));
    assert!(html.contains("Latest Title</h1>") && html.contains("data:image/png;base64,"));
    assert!(!html.contains("<script>"));
    let body = |html: &str| html.split_once("<body>").unwrap().1.to_owned();
    assert_eq!(body(&html), body(&pdf));
    // Only the printed page prevents requests.
    assert!(pdf.contains("Content-Security-Policy"));
    assert!(!html.contains("Content-Security-Policy"));
}

#[gpui_kit::test]
fn the_print_command_uses_the_active_document(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n"), ("broken.md", "Two.\n")]);
    scene.keep_pages();
    scene.open("a.md", "One");
    scene.press("alt-cmd-p");
    let printed = PRINTED.take();
    assert_eq!(printed.len(), 1);
    assert_eq!(printed[0].0, "a.md");
    assert!(printed[0].1.contains("<p>One.</p>"));
    assert!(scene.act(|window, cx| window.notifications(cx).is_empty()));
    scene.open("broken.md", "Two");
    scene.press("alt-cmd-p");
    assert!(PRINTED.take().is_empty());
    assert!(scene.act(|window, cx| !window.notifications(cx).is_empty()));
}

#[gpui_kit::test]
fn the_app_shows_one_print_dialog_at_a_time(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, &[("a.md", "One.\n")]);
    scene.act(|_, cx| {
        let mut environment = Environment::get(cx).clone();
        environment.print_html = |_, _, _, _, finish| {
            DIALOGS.with_borrow_mut(|dialogs| dialogs.push(finish));
        };
        cx.set_global(environment);
    });
    scene.open("a.md", "One");
    // The second command comes before the page is ready, and the third one after it.
    scene.act_now(|window, cx| {
        window.press("alt-cmd-p", cx);
        window.press("alt-cmd-p", cx);
    });
    scene.press("alt-cmd-p");
    let mut dialogs = DIALOGS.take();
    assert_eq!(dialogs.len(), 1);
    for result in [Ok(false), Err("No paper".to_owned())] {
        scene.act(|_, _| dialogs.pop().unwrap()(result));
        scene.press("alt-cmd-p");
        dialogs = DIALOGS.take();
        assert_eq!(dialogs.len(), 1);
    }
}
