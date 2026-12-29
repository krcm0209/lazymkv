//! How the app looks now, as one value that every view draws from: the colors, and what every size is multiplied by.

use std::borrow::Cow;

use gpui_kit::{App, Global, Hsla, KeyBinding, Pixels, Rems, Rgba, Window, actions, px, rems};
use lazymkv_app_model::colors::{Look, Rgb, look};
use lazymkv_app_model::scale::{self, Zoom};

actions!(
    lazymkv,
    [
        /// Makes the app larger by one step.
        Larger,
        /// Makes the app smaller by one step.
        Smaller,
        /// Gives the app its usual size back.
        UsualSize
    ]
);

/// The font of all text but the sign's and that of the digits.
pub(crate) const TEXT_FONT: &str = "Barlow";

/// The font of the sign.
pub(crate) const SIGN_FONT: &str = "Anton";

/// The font of the digits beside the sign.
pub(crate) const DIGITS_FONT: &str = "Jersey 10";

/// The app's fonts. Letters they lack, such as Japanese ones, come from Windows' own fonts: DirectWrite finds them as
/// long as no list of fallbacks is set.
const FONTS: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/Anton-Regular.ttf"),
    include_bytes!("../assets/fonts/Jersey10-Regular.ttf"),
    include_bytes!("../assets/fonts/Barlow-Regular.ttf"),
    include_bytes!("../assets/fonts/Barlow-Medium.ttf"),
    include_bytes!("../assets/fonts/Barlow-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Barlow-Bold.ttf"),
];

/// How the app looks now, a global of GPUI's. A change draws every window again.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    /// The colors, and whether glow and carpet are drawn.
    pub look: Look,
    text_percent: u32,
    zoom: Zoom,
    /// How many pixels of the screen one of GPUI's is in the window that is drawn.
    scale: f32,
    /// Whether the mouse is in the window that is drawn. In the global value only a test sets it.
    pub(crate) mouse_here: bool,
}

impl Global for Skin {}

impl Skin {
    /// This look at Windows' text size in percent, with the app's own zoom at 100%.
    pub fn new(look: Look, text_percent: u32) -> Skin {
        Skin { look, text_percent, zoom: Zoom::default(), scale: 1.0, mouse_here: false }
    }

    /// What a view draws with. When the mouse leaves the window GPUI keeps its last place, so what was under it there
    /// would go on answering to it. GPUI draws the window again when the mouse leaves it or comes back. By itself it
    /// takes the way from the page to the bar for leaving too; `win::complete_top_bar` keeps that from it.
    pub fn now(window: &Window, cx: &App) -> Skin {
        let skin = *cx.global::<Skin>();
        let mouse_here = skin.mouse_here || window.is_window_hovered();
        Skin { scale: window.scale_factor(), mouse_here, ..skin }
    }

    /// This skin in a window that has the mouse, for tests: GPUI's test window always says that the mouse is not there.
    /// The program that is released does not have this.
    #[cfg(debug_assertions)]
    pub fn with_mouse(self) -> Skin {
        Skin { mouse_here: true, ..self }
    }

    /// What every size is multiplied by: Windows' text size times the app's own zoom.
    pub fn factor(&self) -> f32 {
        scale::factor(self.text_percent, self.zoom)
    }

    /// A size in pixels at 100%, rounded to whole pixels of the screen as GPUI does it. GPUI rounds each length of an
    /// element for itself, so where one has to take back others exactly, all of them are made from this.
    pub(crate) fn whole(&self, pixels: f32) -> Pixels {
        px((pixels * self.factor() * self.scale - 0.5).ceil() / self.scale)
    }

    /// Takes over Windows' text size in percent, and keeps the app's own zoom.
    pub fn set_text_percent(&mut self, text_percent: u32) {
        self.text_percent = text_percent;
    }

    /// The app's own zoom.
    pub fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// Sets the app's own zoom, and keeps Windows' text size.
    pub fn set_zoom(&mut self, zoom: Zoom) {
        self.zoom = zoom;
    }
}

/// Gives GPUI the app's fonts, its keys and, when there is none yet, a skin: the app's own look at 100%. It is called
/// once, after `gpui_kit::init` and before a window opens.
pub fn register(cx: &mut App) -> gpui_kit::Result<()> {
    cx.text_system().add_fonts(FONTS.into_iter().map(Cow::Borrowed).collect())?;
    if !cx.has_global::<Skin>() {
        cx.set_global(Skin::new(look(None), 100));
    }
    // GPUI names a key by its sign, on the number pad too. "+" is a key of its own there and on many keyboards, and
    // Shift and "=" on others.
    cx.bind_keys([
        KeyBinding::new("ctrl-=", Larger, None),
        KeyBinding::new("ctrl-+", Larger, None),
        KeyBinding::new("ctrl--", Smaller, None),
        KeyBinding::new("ctrl-0", UsualSize, None),
    ]);
    cx.on_action(|_: &Larger, cx| change_zoom(cx, Zoom::larger));
    cx.on_action(|_: &Smaller, cx| change_zoom(cx, Zoom::smaller));
    cx.on_action(|_: &UsualSize, cx| change_zoom(cx, |_| Zoom::default()));
    cx.observe_global::<Skin>(|cx| cx.refresh_windows()).detach();
    Ok(())
}

fn change_zoom(cx: &mut App, step: fn(Zoom) -> Zoom) {
    let skin = cx.global_mut::<Skin>();
    skin.set_zoom(step(skin.zoom()));
}

/// A size in pixels at 100%, as a length that grows with the text: the page makes one rem 16 px times the factor.
pub(crate) fn rem(pixels: f32) -> Rems {
    rems(pixels / 16.0)
}

/// A color of the palette as GPUI takes it.
pub(crate) fn color(Rgb(red, green, blue): Rgb) -> Hsla {
    let part = |value: u8| f32::from(value) / 255.0;
    Rgba { r: part(red), g: part(green), b: part(blue), a: 1.0 }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_size_and_zoom_change_without_losing_each_other() {
        let mut skin = Skin::new(look(None), 150);
        assert_eq!(skin.factor(), 1.5);
        skin.set_zoom(skin.zoom().larger().larger());
        assert_eq!(skin.factor(), 1.875); // 150% times 125%
        skin.set_text_percent(100);
        assert_eq!(skin.factor(), 1.25);
        skin.set_zoom(Zoom::default());
        assert_eq!(skin.factor(), 1.0);
    }

    #[test]
    fn a_whole_size_ends_on_a_pixel_of_the_screen() {
        for (scale, text_percent, expected) in
            [(1.0, 100, 3.0), (1.0, 125, 4.0), (2.0, 125, 3.5), (1.5, 100, 4.0 / 1.5), (1.25, 200, 5.6)]
        {
            let skin = Skin { scale, ..Skin::new(look(None), text_percent) };
            let whole = f32::from(skin.whole(3.0));
            assert!((whole - expected).abs() < 0.001, "{text_percent}% on a screen of {scale}: {whole}");
        }
    }
}
