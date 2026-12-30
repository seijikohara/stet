//! Measures the time of a frame in a long document.
//!
//! ```sh
//! cargo run --release --package stet_editor --example measure -- FILE
//! ```
//!
//! A time ends when GPUI has the scene of the frame. The example does not measure the
//! work of the graphics processor.

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use gpui_kit::{
    AnyWindowHandle, App, Entity, EntityInputHandler as _, Focusable as _, HeadlessAppContext,
    InputEvent as _, Keystroke, Pixels, ScrollDelta, ScrollEvent, Size, Window, point, px, size,
};
use stet_core::document::Contents;
use stet_editor::{Editor, Style};

const WINDOW: Size<Pixels> = size(px(1_000.), px(900.));
/// The number of frames for each result.
const FRAMES: usize = 200;
/// The distance of a fast movement on the trackpad in one frame.
const SCROLL: Pixels = px(60.);

struct Measurement {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    editor: Entity<Editor>,
}

impl Measurement {
    fn new(contents: Contents) -> Result<Self> {
        let text_system = gpui_kit::platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
            gpui_kit::platform::current_headless_renderer()
        });
        cx.update(|cx| {
            gpui_kit::init(cx);
            stet_editor::init(cx);
        });
        let start = Instant::now();
        let mut editor = None;
        let window = cx.open_window(WINDOW, |window, cx| {
            let view = gpui_kit::AppContext::new(cx, |cx| {
                let mut editor = Editor::new(Style::light(), window, cx);
                editor.open(contents, None, cx);
                editor
            });
            editor = Some(view.clone());
            view
        })?;
        let mut measurement = Self {
            cx,
            window: window.into(),
            editor: editor.context("The window has an editor")?,
        };
        measurement.frame(|editor, window, cx| {
            window.activate_window();
            window.focus(&editor.focus_handle(cx), cx);
        })?;
        println!("open: {:?}", start.elapsed());
        Ok(measurement)
    }

    /// Performs an action, draws the window, and returns the time of both.
    fn frame(
        &mut self,
        act: impl FnOnce(&Entity<Editor>, &mut Window, &mut App),
    ) -> Result<Duration> {
        let editor = self.editor.clone();
        let time = self.cx.update_window(self.window, |_, window, cx| {
            let start = Instant::now();
            act(&editor, window, cx);
            window.draw(cx).clear(cx);
            start.elapsed()
        })?;
        self.cx.run_until_parked();
        Ok(time)
    }

    /// Prints the median and the longest time of an action.
    fn repeat(
        &mut self,
        name: &str,
        act: impl Fn(&Entity<Editor>, &mut Window, &mut App),
    ) -> Result<()> {
        let mut times = (0..FRAMES)
            .map(|_| self.frame(&act))
            .collect::<Result<Vec<_>>>()?;
        times.sort_unstable();
        let (median, longest) = (times[FRAMES / 2], times[FRAMES - 1]);
        println!("{name}: median {median:?}, longest {longest:?}");
        Ok(())
    }
}

fn main() -> Result<()> {
    let file = std::env::args().nth(1).map(PathBuf::from);
    let contents = Contents::read(&file.context("Pass the path of a Markdown file")?)?;
    let length = contents.text().len();
    println!("{length} bytes");
    let mut measurement = Measurement::new(contents)?;
    for (place, part) in [("start", 0), ("middle", length / 2), ("end", length)] {
        measurement.frame(|editor, window, cx| {
            editor.update(cx, |editor, cx| {
                let position = editor.document().text().floor_char_boundary(part);
                editor.reveal(position..position, window, cx);
            });
        })?;
        measurement.repeat(&format!("type at the {place}"), |editor, window, cx| {
            editor.update(cx, |editor, cx| {
                editor.replace_text_in_range(None, "x", window, cx);
            });
        })?;
    }
    for (name, key) in [("move up", "up"), ("move left", "left")] {
        let key = Keystroke::parse(key)?;
        measurement.repeat(name, |_, window, cx| {
            window.dispatch_keystroke(key.clone(), cx);
        })?;
    }
    for (name, distance) in [("scroll up", SCROLL), ("scroll down again", -SCROLL)] {
        measurement.repeat(name, |_, window, cx| {
            let event = ScrollEvent {
                position: point(WINDOW.width / 2., WINDOW.height / 2.),
                delta: ScrollDelta::Pixels(point(px(0.), distance)),
                ..ScrollEvent::default()
            };
            window.dispatch_event(event.to_platform_input(), cx);
        })?;
    }
    Ok(())
}
