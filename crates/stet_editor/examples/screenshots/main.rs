//! Renders the editor with invented documents, and saves the images.
//!
//! The example uses the headless renderer of GPUI, so it needs no permission to record
//! the screen.
//!
//! ```sh
//! cargo run --package stet_editor --example screenshots -- target/screenshots
//! ```
//!
//! A name after the folder renders only the scenes whose names contain it.

use std::{fs::File, io::BufWriter, path::Path, sync::Arc, time::Duration};

use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, EntityInputHandler as _,
    Focusable as _, HeadlessAppContext, InputEvent, IntoElement, Keystroke, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render,
    ScrollDelta, ScrollEvent, Size, Styled as _, Window, div, point, px, size,
};
use image::{DynamicImage, Rgb, RgbImage, RgbaImage};
use stet_core::document::Contents;
use stet_editor::{Editor, Mark, MarkKind, Style};

const WINDOW: Size<Pixels> = size(px(860.), px(1_100.));
const NARROW: Size<Pixels> = size(px(400.), px(1_100.));
const ENGLISH: &str = include_str!("english.md");
const JAPANESE: &str = include_str!("japanese.md");
/// The time after which the commands above a selection are visible.
const PAUSE: Duration = Duration::from_millis(400);

/// The view around the editor. An app has other views beside it.
struct Page {
    editor: Entity<Editor>,
    style: Style,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(self.style.background)
            .child(self.editor.clone())
    }
}

/// A window with a document.
struct Scene<'a> {
    cx: &'a mut HeadlessAppContext,
    window: AnyWindowHandle,
    editor: Entity<Editor>,
}

impl Scene<'_> {
    fn update(&mut self, act: impl FnOnce(&Entity<Editor>, &mut Window, &mut App)) -> Result<()> {
        let editor = self.editor.clone();
        self.cx.update_window(self.window, |_, window, cx| {
            window.draw(cx).clear(cx);
            act(&editor, window, cx);
        })?;
        self.cx.run_until_parked();
        Ok(())
    }

    /// Selects the first text that is equal to `text`.
    fn select(&mut self, text: &'static str) -> Result<()> {
        self.focus()?;
        self.update(|editor, window, cx| {
            editor.update(cx, |editor, cx| {
                let start = editor.document().text().find(text).unwrap_or_default();
                editor.reveal(start..start + text.len(), window, cx);
            });
        })
    }

    /// Puts the insertion point before a text.
    fn click(&mut self, text: &'static str) -> Result<()> {
        self.select(text)?;
        self.press("left")
    }

    fn focus(&mut self) -> Result<()> {
        self.update(|editor, window, cx| {
            window.activate_window();
            window.focus(&editor.focus_handle(cx), cx);
        })
    }

    fn press(&mut self, keys: &'static str) -> Result<()> {
        self.focus()?;
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key)?;
            self.update(|_, window, cx| {
                window.dispatch_keystroke(key, cx);
            })?;
        }
        Ok(())
    }

    fn send(&mut self, event: impl InputEvent) -> Result<()> {
        self.update(|_, window, cx| {
            window.dispatch_event(event.to_platform_input(), cx);
        })
    }

    /// Selects text with the mouse, and waits for the commands.
    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) -> Result<()> {
        self.focus()?;
        self.send(MouseDownEvent {
            position: from,
            ..MouseDownEvent::default()
        })?;
        self.send(MouseMoveEvent {
            position: to,
            pressed_button: Some(MouseButton::Left),
            ..MouseMoveEvent::default()
        })?;
        self.send(MouseUpEvent {
            position: to,
            ..MouseUpEvent::default()
        })?;
        self.cx.advance_clock(PAUSE);
        self.cx.run_until_parked();
        Ok(())
    }

    /// Scrolls the text below the pointer.
    fn scroll(&mut self, position: Point<Pixels>, distance: Point<Pixels>) -> Result<()> {
        self.send(MouseMoveEvent {
            position,
            ..MouseMoveEvent::default()
        })?;
        self.send(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(-distance),
            ..ScrollEvent::default()
        })
    }

    /// Adds a mark of each kind.
    fn mark(&mut self, texts: &'static [(&'static str, MarkKind)]) -> Result<()> {
        self.update(|editor, _, cx| {
            editor.update(cx, |editor, cx| {
                let marks = texts.iter().filter_map(|(text, kind)| {
                    let start = editor.document().text().find(text)?;
                    Some(Mark {
                        range: start..start + text.len(),
                        kind: *kind,
                    })
                });
                let marks = marks.collect();
                editor.set_marks(marks, cx);
            });
        })
    }
}

type Act = fn(&mut Scene<'_>) -> Result<()>;

/// The name, the text, the size of the window, and the steps before the picture.
const SCENES: &[(&str, &str, Size<Pixels>, Act)] = &[
    ("read-english", ENGLISH, WINDOW, |_| Ok(())),
    ("read-english-middle", ENGLISH, WINDOW, |scene| {
        scene.click("Wave | Origin")?;
        scene.press("up up up")
    }),
    ("read-english-end", ENGLISH, WINDOW, |scene| {
        scene.press("cmd-down")
    }),
    ("read-japanese", JAPANESE, WINDOW, |_| Ok(())),
    ("read-japanese-end", JAPANESE, WINDOW, |scene| {
        scene.press("cmd-down")
    }),
    ("narrow-english", ENGLISH, NARROW, |_| Ok(())),
    ("narrow-japanese", JAPANESE, NARROW, |scene| {
        scene.click("始める前に")
    }),
    ("caret-heading", ENGLISH, WINDOW, |scene| {
        scene.click("Before you")
    }),
    ("caret-paragraph", ENGLISH, WINDOW, |scene| {
        scene.click("speed*")
    }),
    ("caret-list", ENGLISH, WINDOW, |scene| {
        scene.click("A gap of")
    }),
    ("caret-quote", ENGLISH, WINDOW, |scene| {
        scene.click("The table does")
    }),
    ("caret-table", ENGLISH, WINDOW, |scene| {
        scene.click("Distance of")
    }),
    ("caret-code", ENGLISH, WINDOW, |scene| {
        scene.click("degrees, and the speed is in degrees for each hour")
    }),
    ("scroll-code", ENGLISH, WINDOW, |scene| {
        scene.scroll(point(px(300.), px(900.)), point(px(120.), px(0.)))
    }),
    ("caret-task", ENGLISH, WINDOW, |scene| {
        scene.click("Show the time")
    }),
    ("caret-image", ENGLISH, WINDOW, |scene| {
        scene.click("The height of the sea at")
    }),
    ("caret-front-matter", ENGLISH, WINDOW, |scene| {
        scene.click("harbor team")
    }),
    ("select-english", ENGLISH, WINDOW, |scene| {
        scene.click("a sum of waves")?;
        scene.press("shift-down shift-down shift-down shift-down shift-down shift-down")
    }),
    ("select-japanese", JAPANESE, WINDOW, |scene| {
        scene.select("海面の高さを予測する")
    }),
    ("select-toolbar", ENGLISH, WINDOW, |scene| {
        scene.drag(point(px(250.), px(225.)), point(px(480.), px(225.)))
    }),
    ("input-japanese", JAPANESE, WINDOW, |scene| {
        scene.click("世界中")?;
        scene.update(|editor, window, cx| {
            editor.update(cx, |editor, cx| {
                let text = "日本の沿岸と";
                editor.replace_and_mark_text_in_range(None, text, Some(3..5), window, cx);
            });
        })
    }),
    ("focus-english", ENGLISH, WINDOW, |scene| {
        scene.click("Each wave has")?;
        scene.update(|editor, _, cx| {
            editor.update(cx, |editor, cx| editor.set_focus_mode(true, cx));
        })
    }),
    ("marks-english", ENGLISH, WINDOW, |scene| {
        scene.mark(&[
            ("the files that it reads", MarkKind::Suggestion),
            ("the limits of the result", MarkKind::Warning),
            ("determine", MarkKind::Kept),
            ("tide", MarkKind::SearchResult),
            ("waves](con", MarkKind::CurrentSearchResult),
        ])
    }),
];

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().context("Pass the folder for the images")?;
    let names: Vec<String> = arguments.collect();
    let documents = tempfile::tempdir()?;
    draw_tide().save(documents.path().join("tide.png"))?;
    std::fs::create_dir_all(&folder)?;
    let mut count = 0;
    for (name, text, window, act) in SCENES {
        if !names.is_empty() && !names.iter().any(|part| name.contains(part.as_str())) {
            continue;
        }
        for (suffix, style) in [("light", Style::light()), ("dark", Style::dark())] {
            let name = format!("{name}-{suffix}");
            let image = render(documents.path(), text, *window, style, *act)
                .with_context(|| format!("Failed to render {name}"))?;
            save(Path::new(&folder), &name, image)?;
            count += 1;
        }
    }
    ensure!(count > 0, "No scene has this name");
    Ok(())
}

/// Opens the window, performs the steps, and returns the image.
fn render(
    folder: &Path,
    text: &str,
    window_size: Size<Pixels>,
    style: Style,
    act: Act,
) -> Result<RgbaImage> {
    let text_system = gpui_kit::platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
        gpui_kit::platform::current_headless_renderer()
    });
    // The window waits for the images of the document.
    cx.allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        stet_editor::init(cx);
    });
    let contents = Contents::from_bytes(text.as_bytes().to_vec())?;
    let mut editor = None;
    let window = cx.open_window(window_size, |window, cx| {
        let view = cx.new(|cx| {
            let mut editor = Editor::new(style.clone(), window, cx);
            editor.open(contents, Some(folder.to_owned()), cx);
            editor
        });
        editor = Some(view.clone());
        cx.new(|_| Page {
            editor: view,
            style,
        })
    })?;
    cx.run_until_parked();
    let mut scene = Scene {
        cx: &mut cx,
        window: window.into(),
        editor: editor.context("The window has a content")?,
    };
    act(&mut scene)?;
    // The first drawing starts to load the images.
    for _ in 0..3 {
        scene.update(|_, _, _| {})?;
    }
    cx.capture_screenshot(window.into())
}

/// Draws the picture of the documents: two waves whose sum changes from day to day.
fn draw_tide() -> RgbImage {
    const WIDTH: u32 = 1_200;
    const HEIGHT: u32 = 360;
    const DAYS: f32 = 15.;
    let height = |x: u32| {
        let hours = x as f32 / WIDTH as f32 * DAYS * 24.;
        let wave = |period: f32| (hours / period * std::f32::consts::TAU).cos();
        let level = wave(12.42) * 0.55 + wave(12.) * 0.3;
        ((1. - level) / 2. * HEIGHT as f32) as u32
    };
    RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
        if y < height(x) {
            Rgb([0xEE, 0xF2, 0xF5])
        } else {
            Rgb([0x4D, 0x7E, 0xA8])
        }
    })
}

fn save(folder: &Path, name: &str, image: RgbaImage) -> Result<()> {
    let target = folder.join(format!("{name}.png"));
    let mut file = BufWriter::new(File::create(&target)?);
    // The window is opaque, so the image needs no transparency.
    let image = DynamicImage::from(DynamicImage::from(image).into_rgb8());
    image.write_to(&mut file, image::ImageFormat::Png)?;
    println!("{}", target.display());
    Ok(())
}
