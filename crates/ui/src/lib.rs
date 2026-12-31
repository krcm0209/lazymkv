//! The desktop app on GPUI (its design, part 6): what it draws, and the wiring from its start to its end. What it
//! decides and says is in `lazymkv-app-model`; its Windows calls are in `lazymkv-platform`.

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, Task, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use lazymkv_app_model::pages::Page;
use lazymkv_app_model::review::Did;
use lazymkv_app_model::scale::window_size;
use lazymkv_app_model::status::{Press, Status};
use lazymkv_app_model::words;

#[cfg(windows)]
mod app;
#[cfg(feature = "demo")]
pub mod demo;
mod in_view;
mod page;
pub mod parts;
#[cfg(all(windows, not(feature = "demo")))]
mod release;
mod review;
mod skin;
#[cfg(windows)]
mod start;
#[cfg(windows)]
mod threads;

// The names this build goes by, and nothing of the other's.
#[cfg(all(windows, feature = "demo"))]
use demo as build;
#[cfg(all(windows, not(feature = "demo")))]
use release as build;

pub use in_view::InView;
pub use page::MainPage;
pub use skin::{Skin, register};
#[cfg(windows)]
pub use start::start;

/// Opens the app's window in the middle of the screen, with `status` on the status page. What the user does in it goes
/// to the other three, as [`MainPage::new`] has them. `gpui_kit::init` and [`register`] ran before, and the app has its
/// graphics.
pub fn open_window(
    status: Status,
    on_press: impl Fn(Press) + 'static,
    on_review: impl Fn(Did) + 'static,
    on_page: impl Fn(Page) + 'static,
    cx: &mut App,
) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<MainPage>)>> {
    let screen = cx.primary_display().map(|display| display.visible_bounds().size);
    let sizes = window_size(screen.map(|room| (f32::from(room.width), f32::from(room.height))));
    let pixels = |(width, height): (f32, f32)| size(px(width), px(height));
    // The page draws the bar at the top itself. By the title the taskbar and a screen reader still know the window.
    let titlebar =
        TitlebarOptions { title: Some(words::NAME.into()), appears_transparent: true, ..Default::default() };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, pixels(sizes.size), cx)),
        window_min_size: Some(pixels(sizes.least)),
        titlebar: Some(titlebar),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| MainPage::new(status, on_press, on_review, on_page, window, cx))
    })
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, VisualTestContext};
    use lazymkv_app_model::samples::samples;

    use super::*;

    /// The window's title is the `label` of the tree's root, and the name on the page is the `label` of a picture.
    #[gpui_kit::test]
    async fn the_window_shows_the_programs_name(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(register).expect("the fonts are taken");
        // Not a state whose sign has the program's name on it as well.
        let (_, status) = samples().remove(0);
        let opened = cx.update(|cx| open_window(status, |_| (), |_| (), |_| (), cx)).await;
        let (window, _) = opened.expect("the window opens");
        let mut cx = VisualTestContext::from_window(window, cx);
        cx.simulate_accessibility_activation();
        // GPUI's test screen has 1920 by 1080 points.
        assert_eq!(cx.update(|window, _| window.viewport_size()), size(px(1120.0), px(900.0)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
        assert_eq!(tree.matches(&format!("\"label\": \"{}\"", words::NAME)).count(), 2, "{tree}");
    }
}
