//! The colors and the text sizes.
//!
//! The file `theme.json` contains the colors of the components. Red marks a place
//! for the attention of the user: a mark of the review, or the selected item. The
//! links and the selected text are blue, as the pencil of an editor.

use std::rc::Rc;

use gpui_kit::{
    App, Global, Hsla, Pixels, Rems, WindowAppearance,
    component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeSet},
    px, rems, rgb,
};
use stet_editor::Style;

use crate::settings::Settings;

/// The text size of titles.
pub const TITLE: Rems = rems(1.0625);
/// The text size of lists and controls.
pub const BODY: Rems = rems(0.8125);
/// The text size of secondary information.
pub const CAPTION: Rems = rems(0.71875);

/// The height of the title bar. Its controls need more space than a title.
pub const TITLE_BAR_HEIGHT: Pixels = px(48.);

const THEMES: &str = include_str!("../assets/theme.json");
/// The red of the marks. Text needs a darker red in the light appearance.
const LIGHT_MARK: u32 = 0xD3_3A2C;
const DARK_MARK: u32 = 0xF2_8376;
/// The color behind the results of a search.
const LIGHT_SEARCH: u32 = 0xFB_E9A9;
const DARK_SEARCH: u32 = 0x4A_3C12;
/// The color behind the current result of a search.
const LIGHT_CURRENT_SEARCH: u32 = 0xF6_C945;
const DARK_CURRENT_SEARCH: u32 = 0x7A_5A0C;

/// The themes of the light and the dark appearance.
struct Themes {
    light: Rc<ThemeConfig>,
    dark: Rc<ThemeConfig>,
}

impl Global for Themes {}

/// Installs the colors, and follows the appearance of macOS.
///
/// Call the function once, after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    let (light, dark) = load();
    cx.set_global(Themes {
        light: Rc::new(light),
        dark: Rc::new(dark),
    });
    apply(cx.window_appearance(), cx);
}

/// Changes the colors to an appearance.
pub fn apply(appearance: WindowAppearance, cx: &mut App) {
    let themes = cx.global::<Themes>();
    let (light, dark) = (themes.light.clone(), themes.dark.clone());
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::change(appearance, None, cx);
}

fn load() -> (ThemeConfig, ThemeConfig) {
    let set: ThemeSet = serde_json::from_str(THEMES).expect("the embedded themes are valid");
    let find = |mode| {
        set.themes
            .iter()
            .find(|theme| theme.mode == mode)
            .expect("the file contains both themes")
            .clone()
    };
    (find(ThemeMode::Light), find(ThemeMode::Dark))
}

fn select(light: u32, dark: u32, cx: &App) -> Hsla {
    rgb(if cx.theme().is_dark() { dark } else { light }).into()
}

/// Returns the color of the marks in the margin.
pub fn mark(cx: &App) -> Hsla {
    select(LIGHT_MARK, DARK_MARK, cx)
}

/// Returns the color behind the results of a search.
pub fn search(cx: &App) -> Hsla {
    select(LIGHT_SEARCH, DARK_SEARCH, cx)
}

/// Returns the look of a document.
pub fn editor_style(cx: &App) -> Style {
    let (theme, values) = (cx.theme(), Settings::get(cx));
    let base = if theme.is_dark() {
        Style::dark()
    } else {
        Style::light()
    };
    Style {
        text: theme.foreground,
        muted: theme.muted_foreground,
        link: theme.link,
        border: theme.border,
        background: theme.background,
        code_background: theme.muted,
        selection: theme.selection,
        caret: theme.caret,
        mark: mark(cx),
        search: search(cx),
        current_search: select(LIGHT_CURRENT_SEARCH, DARK_CURRENT_SEARCH, cx),
        font: theme.font_family.clone(),
        code_font: theme.mono_font_family.clone(),
        text_size: px(values.text_size()),
        line_height: values.line_spacing.factor(),
        measure: values.text_width.characters(),
        ..base
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Rgba, TestAppContext};

    use super::*;
    use crate::settings::Values;

    /// The contrast that WCAG 2.2 requires for text.
    const TEXT: f32 = 4.5;
    /// The contrast that WCAG 2.2 requires for graphical objects.
    const GRAPHICS: f32 = 3.;

    fn luminance(color: Hsla) -> f32 {
        let Rgba { r, g, b, .. } = color.into();
        let linear = |value: f32| {
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.212_6 * linear(r) + 0.715_2 * linear(g) + 0.072_2 * linear(b)
    }

    fn contrast(first: Hsla, second: Hsla) -> f32 {
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[gpui_kit::test]
    fn every_color_is_readable(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            Settings::temporary(Values::default(), cx);
            init(cx);
            for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
                apply(appearance, cx);
                let theme = cx.theme();
                let surfaces = [
                    theme.background,
                    theme.sidebar,
                    theme.list_hover,
                    // A person sees a translucent color on the surface below it.
                    theme.background.blend(theme.list_active),
                    theme.sidebar.blend(theme.list_active),
                ];
                let texts = [
                    theme.foreground,
                    theme.muted_foreground,
                    theme.link,
                    theme.red,
                    theme.yellow,
                    theme.warning,
                ];
                for surface in surfaces {
                    for text in texts {
                        let contrast = contrast(text, surface);
                        assert!(
                            contrast >= TEXT,
                            "{appearance:?}: {text} on {surface} has {contrast:.2}"
                        );
                    }
                }
                assert!(contrast(theme.primary_foreground, theme.primary) >= TEXT);
                assert!(contrast(theme.danger_foreground, theme.danger) >= TEXT);
                // The button of the open finding has the color of a selected button.
                for surface in [theme.background, theme.secondary_active] {
                    assert!(contrast(mark(cx), surface) >= GRAPHICS);
                }
                let style = editor_style(cx);
                for background in [style.search, style.current_search] {
                    assert!(contrast(style.text, background) >= TEXT);
                }
            }
        });
    }
}
