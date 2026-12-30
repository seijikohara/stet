//! The Stet user interface.
#![allow(
    missing_docs,
    missing_debug_implementations,
    reason = "the library exists only for the app and its tests"
)]

pub mod actions;
pub mod assets;
pub mod environment;
pub mod format;
pub mod model;
pub mod quit;
pub mod settings;
pub mod theme;
pub mod ui;

use std::path::PathBuf;

use futures_channel::mpsc;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, Pixels, QuitMode, Result, Size,
    TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, component::TitleBar, point,
    px, size,
};
use stet_macos::WindowFrame;

use crate::{
    assets::Assets, environment::Environment, quit::QuitQuestion, settings::Settings, ui::Shell,
};

const WINDOW_SIZE: Size<Pixels> = size(px(1_200.), px(800.));
const MIN_WINDOW_SIZE: Size<Pixels> = size(px(760.), px(520.));
/// The distance of the window buttons from the corner. The buttons are in the
/// middle of the title bar.
const WINDOW_BUTTONS: (f32, f32) = (16., 17.);

/// Runs the app until the user closes its window.
///
/// A second start shows the window of the first one.
pub fn run() {
    if stet_macos::show_earlier_instance() {
        return;
    }
    let (sender, paths) = mpsc::unbounded();
    let app = gpui_kit::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit);
    // The Dock and the Finder send files and folders, also at the start of the app.
    app.on_open_urls(move |urls| {
        for path in urls.iter().filter_map(|url| stet_macos::file_from_url(url)) {
            // The receiver exists until the window closes.
            let _ = sender.unbounded_send(path);
        }
    });
    let question = QuitQuestion::default();
    question.install();
    app.run(move |cx| {
        gpui_kit::init(cx);
        Settings::load(cx);
        Environment::install(cx);
        theme::init(cx);
        actions::init(cx);
        let window = gpui_kit::open_window(window_options(cx), cx, |window, cx| {
            cx.new(|cx| Shell::new(window, cx))
        });
        cx.spawn(async move |cx| {
            let (window, shell) = window.await?;
            cx.update(|cx| question.follow(window, &shell, cx));
            show(window, &shell, cx)?;
            open_paths(paths, window, &shell, cx).await
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// Shows the window at its previous position, and saves all later positions.
fn show(window: AnyWindowHandle, shell: &Entity<Shell>, cx: &mut AsyncApp) -> Result<()> {
    let frame = window.update(cx, |_, window, _| WindowFrame::new(window))?;
    if let Some(frame) = frame {
        let minimum = (
            f64::from(MIN_WINDOW_SIZE.width),
            f64::from(MIN_WINDOW_SIZE.height),
        );
        frame.restore(minimum);
        frame.show();
    }
    window.update(cx, |_, window, cx| {
        shell.update(cx, |_, cx| {
            cx.observe_window_bounds(window, |_, window, _| save_frame(window))
                .detach();
        });
    })
}

/// A window in full-screen mode has no position, so the last frame stays saved.
fn save_frame(window: &Window) {
    if !window.is_fullscreen()
        && let Some(frame) = WindowFrame::new(window)
    {
        frame.save();
    }
}

/// Opens the files and the folders that the user opens in the Finder, or drops on the
/// icon in the Dock.
async fn open_paths(
    mut paths: mpsc::UnboundedReceiver<PathBuf>,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
    cx: &mut AsyncApp,
) -> Result<()> {
    while let Ok(path) = paths.recv().await {
        window.update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.open(vec![path], window, cx));
            window.activate_window();
        })?;
    }
    Ok(())
}

fn window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, WINDOW_SIZE, cx)),
        // The window appears after it has the position of the previous start.
        show: false,
        window_min_size: Some(MIN_WINDOW_SIZE),
        titlebar: Some(TitlebarOptions {
            title: Some("Stet".into()),
            traffic_light_position: Some(point(px(WINDOW_BUTTONS.0), px(WINDOW_BUTTONS.1))),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}
