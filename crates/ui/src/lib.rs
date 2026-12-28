//! What the desktop app draws, on GPUI (the desktop app's design, part 6). What it decides and says is in
//! `lazymkv-app-model`; its Windows calls are in `lazymkv-platform`.

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, Task, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use lazymkv_app_model::scale::window_size;
use lazymkv_app_model::words;

#[cfg(feature = "demo")]
pub mod demo;
mod page;
pub mod parts;
mod skin;

pub use page::MainPage;
pub use skin::{Skin, register};

/// Opens the app's window in the middle of the screen. `gpui_kit::init` and [`register`] ran before, and the app has
/// its graphics.
pub fn open_window(cx: &mut App) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainPage>)>> {
    let screen = cx.primary_display().map(|display| display.visible_bounds().size);
    let sizes = window_size(screen.map(|room| (f32::from(room.width), f32::from(room.height))));
    let pixels = |(width, height): (f32, f32)| size(px(width), px(height));
    let titlebar = TitlebarOptions { title: Some(words::NAME.into()), ..Default::default() };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, pixels(sizes.size), cx)),
        window_min_size: Some(pixels(sizes.least)),
        titlebar: Some(titlebar),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| MainPage::new(window, cx)))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, VisualTestContext};

    use super::*;

    /// The window's title is the `label` of the tree's root, and the name on the page is the `label` of a picture.
    #[gpui_kit::test]
    async fn the_window_shows_the_programs_name(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(register).expect("the fonts are taken");
        let (window, _) = cx.update(open_window).await.expect("the window opens");
        let mut cx = VisualTestContext::from_window(window, cx);
        cx.simulate_accessibility_activation();
        // GPUI's test screen has 1920 by 1080 points.
        assert_eq!(cx.update(|window, _| window.viewport_size()), size(px(1120.0), px(760.0)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
        assert_eq!(tree.matches(&format!("\"label\": \"{}\"", words::NAME)).count(), 2, "{tree}");
    }
}
