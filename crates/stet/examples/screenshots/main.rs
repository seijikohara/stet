//! Renders the window with an invented manual and saves the images.
//!
//! The example uses the headless renderer of GPUI, so it needs no permission to
//! record the screen. The images contain no data of this Mac.
//!
//! ```sh
//! cargo run --package stet --example screenshots
//! ```
//!
//! A name renders only the scenes whose names contain it. With `--all`, the example also
//! renders the states that the documentation does not show, into `target/screenshots`.

mod demo;

use std::{
    fs::File,
    io::BufWriter,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context as _, Result, ensure};
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, HeadlessAppContext, Keystroke, Pixels, Size, Window,
    WindowAppearance, base::Root, px, size, test::TestWindowExt as _,
};
use image::{
    DynamicImage, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use stet::{
    actions,
    assets::Assets,
    environment::Environment,
    model::workspace::Target,
    settings::{Settings, Values},
    theme,
    ui::Shell,
};

const WINDOW: Size<Pixels> = size(px(1_280.), px(800.));
const SMALL_WINDOW: Size<Pixels> = size(px(760.), px(520.));
/// The second process renders the images. The variable contains its folder.
const DEMO: &str = "STET_SCREENSHOTS_HOME";
/// Ends every pause of the app.
const PAUSE: Duration = Duration::from_secs(2);

/// Changes the window before the picture.
type Act = fn(&mut Scene<'_>) -> Result<()>;

/// A window with the manual.
struct Scene<'a> {
    cx: &'a mut HeadlessAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    folder: PathBuf,
}

impl Scene<'_> {
    /// Shows a document, and moves the insertion point to a text.
    fn open(&mut self, name: &str, text: &str) -> Result<()> {
        let path = self.folder.join(name);
        let content = std::fs::read_to_string(&path)?;
        let start = content.find(text).context("The text exists")?;
        let shell = self.shell.clone();
        self.update(|window, cx| {
            let workspace = shell.read(cx).workspace().clone();
            workspace.update(cx, |workspace, cx| {
                workspace.open_file(path, Target::Range(start..start), window, cx);
            });
        })
    }

    /// Opens a file with these bytes outside the folder, which all pictures share.
    fn open_other(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let folder = self
            .folder
            .parent()
            .context("The folder is in the home folder")?;
        let path = folder.join(name);
        std::fs::write(&path, bytes)?;
        let shell = self.shell.clone();
        self.update(|window, cx| {
            let workspace = shell.read(cx).workspace().clone();
            workspace.update(cx, |workspace, cx| {
                workspace.open_file(path, Target::Unchanged, window, cx);
            });
        })
    }

    /// Presses keys, such as `cmd-k`.
    fn press(&mut self, keys: &'static str) -> Result<()> {
        for key in keys.split_whitespace() {
            let key = Keystroke::parse(key)?;
            self.update(|window, cx| {
                window.dispatch_keystroke(key, cx);
            })?;
        }
        Ok(())
    }

    /// Types text into the field with the focus.
    fn write(&mut self, text: &'static str) -> Result<()> {
        self.update(|window, cx| window.input(text, cx))
    }

    fn click(&mut self, name: &'static str) -> Result<()> {
        self.update(|window, cx| window.click(name, cx))
    }

    fn change(&mut self, change: impl FnOnce(&mut Values)) -> Result<()> {
        self.update(|_, cx| Settings::update(cx, change))
    }

    fn update(&mut self, act: impl FnOnce(&mut Window, &mut gpui_kit::App)) -> Result<()> {
        self.cx.update_window(self.window, |_, window, cx| {
            window.draw(cx).clear(cx);
            act(window, cx);
        })?;
        self.cx.run_until_parked();
        self.cx.advance_clock(PAUSE);
        self.cx.run_until_parked();
        Ok(())
    }
}

/// The pictures of the documentation.
const DOCUMENTED: &[(&str, Act)] = &[
    ("write", |scene| {
        scene.open("docs/start.md", "Tidewater runs")
    }),
    ("review", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("cmd-;")
    }),
    ("links", |scene| {
        scene.open("docs/reference/configuration.md", "The key `limit`")?;
        scene.press("cmd-3 cmd-5")
    }),
    ("focus", |scene| {
        scene.open("docs/guide/schedules.md", "Set `time_zone`")?;
        scene.press("shift-cmd-d")
    }),
];

/// Other states that show problems of the layout.
const OTHER: &[(&str, Act)] = &[
    ("other-empty", |_| Ok(())),
    ("other-tabs", |scene| {
        scene.open("docs/install.md", "Move")?;
        scene.open("docs/reference/troubleshooting.md", "Compare")?;
        scene.open("docs/guide/notifications.md", "Mina")?;
        scene.press("cmd-n")?;
        scene.write("A new text")?;
        scene.press("cmd-4 ctrl-tab")
    }),
    ("other-japanese", |scene| {
        scene.open("docs/ja/はじめに.md", "Tidewater は")?;
        scene.press("cmd-; cmd-;")
    }),
    ("other-search", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("cmd-2")?;
        scene.write("schedule")
    }),
    ("other-uncertain-search", |scene| {
        // The bytes are `店名` in EUC-JP. The other pictures do not need the file.
        let path = scene.folder.join("docs/uncertain.md");
        std::fs::write(&path, b"\xC5\xB9\xCC\xBE")?;
        scene.press("cmd-r cmd-2")?;
        scene.write("schedule")?;
        std::fs::remove_file(path)?;
        Ok(())
    }),
    ("other-replace-in-folder", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("cmd-2")?;
        scene.write("job")?;
        scene.click("replace-in-folder")?;
        scene.write("task")
    }),
    ("other-find", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("cmd-f")?;
        scene.write("job")?;
        scene.press("enter")
    }),
    ("other-replace", |scene| {
        // The other pictures show the same file.
        scene.change(|values| values.saves_automatically = false)?;
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("alt-cmd-f")?;
        scene.write("job")?;
        scene.press("alt-cmd-f")?;
        scene.write("task")?;
        scene.press("enter")
    }),
    ("other-replaced", |scene| {
        // The other pictures show the same file.
        scene.change(|values| values.saves_automatically = false)?;
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("alt-cmd-f")?;
        scene.write("job")?;
        scene.press("alt-cmd-f")?;
        scene.write("task")?;
        scene.click("replace-all")
    }),
    ("other-commands", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("cmd-k")
    }),
    ("other-go-to-file", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("cmd-p")?;
        scene.write("conf")
    }),
    ("other-rename", |scene| {
        scene.open("docs/reference/configuration.md", "The key")?;
        scene.update(|window, cx| window.dispatch_action(Box::new(actions::Rename), cx))?;
        scene.write("settings")
    }),
    ("other-close", |scene| {
        scene.change(|values| values.saves_automatically = false)?;
        scene.open("docs/install.md", "Tidewater needs")?;
        scene.write("Today, ")?;
        scene.press("cmd-w")
    }),
    ("other-about", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.update(|window, cx| window.dispatch_action(Box::new(actions::About), cx))
    }),
    ("other-settings", |scene| scene.press("cmd-,")),
    ("other-settings-review", |scene| {
        scene.change(|values| {
            values.review.glossary = vec![
                stet_review::Term {
                    avoid: "job runner".into(),
                    prefer: "scheduler".into(),
                },
                stet_review::Term {
                    avoid: "whitelist".into(),
                    prefer: "allowlist".into(),
                },
            ];
        })?;
        scene.press("cmd-,")?;
        // The page of the review is below the first page in the list.
        scene.press("tab down enter")
    }),
    ("other-settings-glossary", |scene| {
        scene.change(|values| {
            values.review.glossary = vec![stet_review::Term {
                avoid: "job runner".into(),
                prefer: "scheduler".into(),
            }];
        })?;
        scene.press("cmd-,")?;
        scene.write("glossary")
    }),
    ("other-conflict", |scene| {
        scene.change(|values| values.saves_automatically = false)?;
        scene.open("docs/install.md", "Tidewater needs")?;
        scene.write("Today, ")?;
        let path = scene.folder.join("docs/install.md");
        let text = std::fs::read_to_string(&path)?;
        std::fs::write(
            &path,
            text.replace("Tidewater needs", "The scheduler needs"),
        )?;
        scene.press("cmd-r")?;
        std::fs::write(&path, text)?;
        Ok(())
    }),
    ("other-encoding", |scene| {
        // The bytes are the same as `､｢` in Shift_JIS.
        scene.open_other("memo.md", b"# Memo\n\n\xA4\xA2\n")
    }),
    ("other-not-encodable", |scene| {
        // The text is `これはメモです。` in Shift_JIS.
        scene.open_other(
            "memo.md",
            b"\x82\xB1\x82\xEA\x82\xCD\x83\x81\x83\x82\x82\xC5\x82\xB7\x81B",
        )?;
        scene.write("😀")
    }),
    ("other-callouts", |scene| {
        scene.open_other(
            "memo.md",
            b"# Memo\n\n> [!info]\n> The name is the title.\n\n\
              > [!example]- A title with *emphasis*\n> - One\n> - Two\n\n\
              > [!TIP]+ Another title\n> The color stays.\n",
        )
    }),
    ("other-missing", |scene| {
        let path = scene.folder.join("docs/lost.md");
        std::fs::write(&path, "# Lost\n\nAnother application deletes this file.\n")?;
        scene.open("docs/lost.md", "Another")?;
        std::fs::remove_file(&path)?;
        scene.press("cmd-r")
    }),
    ("other-review-off", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("shift-cmd-r")
    }),
    ("other-kept", |scene| {
        scene.open("docs/start.md", "Tidewater runs")?;
        scene.press("cmd-; alt-cmd-enter cmd-; alt-cmd-enter")
    }),
];

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let Some(home) = std::env::var_os(DEMO) else {
        // The app shows paths below the home folder, so a second process gets another one.
        let home = tempfile::tempdir()?;
        let folder = home.path().canonicalize()?;
        let status = Command::new(std::env::current_exe()?)
            .args(std::env::args_os().skip(1))
            .env("HOME", &folder)
            .env(DEMO, &folder)
            .status()?;
        ensure!(status.success(), "The images are not complete");
        return Ok(());
    };
    let home = PathBuf::from(home);
    let (options, names): (Vec<_>, Vec<_>) = std::env::args()
        .skip(1)
        .partition(|argument| argument.starts_with("--"));
    let has_all = options.iter().any(|option| option == "--all");
    let folder = home.join(demo::FOLDER);
    demo::create(&folder)?;

    let documented = DOCUMENTED.iter().map(|scene| (scene, "docs/images"));
    let other = OTHER.iter().map(|scene| (scene, "target/screenshots"));
    let mut count = 0;
    for ((name, act), images) in documented.chain(other) {
        let is_selected = names.iter().any(|part| name.contains(part.as_str()));
        let is_default = names.is_empty() && (has_all || !name.starts_with("other"));
        if is_selected || is_default {
            for (suffix, appearance) in APPEARANCES {
                let name = format!("{name}-{suffix}");
                let image = render(Some(&folder), &home, WINDOW, appearance, *act)
                    .with_context(|| format!("Failed to render {name}"))?;
                save(&root.join(images), &name, image)?;
                count += 1;
            }
        }
    }
    if has_all {
        let images = root.join("target/screenshots");
        for (suffix, appearance) in APPEARANCES {
            let image = render(None, &home, WINDOW, appearance, |_| Ok(()))?;
            save(&images, &format!("other-welcome-{suffix}"), image)?;
            let image = render(Some(&folder), &home, SMALL_WINDOW, appearance, |scene| {
                scene.open("docs/start.md", "Tidewater runs")?;
                scene.press("cmd-;")
            })?;
            save(&images, &format!("other-small-{suffix}"), image)?;
            let image = render(Some(&folder), &home, SMALL_WINDOW, appearance, |scene| {
                scene.press("cmd-, tab down enter")
            })?;
            save(&images, &format!("other-small-settings-{suffix}"), image)?;
            let image = render(Some(&folder), &home, SMALL_WINDOW, appearance, |scene| {
                scene.open("docs/install.md", "Move")?;
                scene.open("docs/reference/troubleshooting.md", "Compare")?;
                scene.open_other(
                    "a-long-name-for-the-notes-of-the-last-release.md",
                    b"Notes.\n",
                )
            })?;
            save(&images, &format!("other-small-tabs-{suffix}"), image)?;
        }
        count += 1;
    }
    ensure!(count > 0, "No scene has this name");
    Ok(())
}

const APPEARANCES: [(&str, WindowAppearance); 2] = [
    ("light", WindowAppearance::Light),
    ("dark", WindowAppearance::Dark),
];

/// Opens the window, performs the steps, and returns the image.
fn render(
    folder: Option<&Path>,
    home: &Path,
    size: Size<Pixels>,
    appearance: WindowAppearance,
    act: Act,
) -> Result<RgbaImage> {
    let text_system = gpui_kit::platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(Assets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    // The window waits for threads that read files.
    cx.allow_parking();
    let support = tempfile::tempdir()?;
    cx.update(|cx| {
        gpui_kit::init(cx);
        let mut values = Values::default();
        if let Some(folder) = folder {
            values.folders = vec![
                folder.to_owned(),
                home.join("Documents/release-notes"),
                home.join("Documents/handbook"),
            ];
            values.has_folder = true;
        }
        Settings::temporary(values, cx);
        Environment::isolate(support.path().to_owned(), cx);
        theme::init(cx);
        actions::init(cx);
        cx.set_reduce_motion(true);
    });
    let mut shell = None;
    let window = cx.open_window(size, |window, cx| {
        let view = cx.new(|cx| Shell::new(window, cx));
        shell = Some(view.clone());
        cx.new(|cx| Root::new(view, window, cx))
    })?;
    cx.run_until_parked();
    // GPUI announces the appearance of a new window, which selects the theme.
    cx.update(|cx| {
        theme::apply(appearance, cx);
        Settings::touch(cx);
    });
    let mut scene = Scene {
        cx: &mut cx,
        window: window.into(),
        shell: shell.context("The window has a content")?,
        folder: folder.map(Path::to_owned).unwrap_or_default(),
    };
    act(&mut scene)?;
    // A part of the layout needs the size from the previous drawing.
    for _ in 0..3 {
        scene.update(|_, _| {})?;
    }
    cx.capture_screenshot(window.into())
}

fn save(folder: &Path, name: &str, image: RgbaImage) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let path = folder.join(format!("{name}.png"));
    let file = BufWriter::new(File::create(&path)?);
    // The window is opaque, so the image needs no transparency.
    let image = DynamicImage::from(DynamicImage::from(image).into_rgb8());
    image.write_with_encoder(PngEncoder::new_with_quality(
        file,
        CompressionType::Best,
        FilterType::Adaptive,
    ))?;
    Ok(())
}
