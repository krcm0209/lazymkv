//! What the desktop app draws, on GPUI (the desktop app's design, part 6). What it decides and says is in
//! `lazymkv-app-model`; its Windows calls are in `lazymkv-platform`.

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Task,
    TitlebarOptions, Window, WindowOptions, div,
};
use lazymkv_app_model::words;

/// Stands where the page comes: the program's name and nothing else.
pub struct NameOnly;

impl Render for NameOnly {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // `text!`, since a screen reader is not told of a bare string.
        div().size_full().bg(gpui_kit::white()).child(gpui_kit::text!(words::NAME))
    }
}

/// Opens the app's window. `gpui_kit::init` ran before, and the app has its graphics.
pub fn open_window(cx: &mut App) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<NameOnly>)>> {
    let titlebar = TitlebarOptions { title: Some(words::NAME.into()), ..Default::default() };
    let options = WindowOptions { titlebar: Some(titlebar), ..Default::default() };
    gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| NameOnly))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, VisualTestContext};

    use super::*;

    /// The window's title is the `label` of the tree's root; the text on the page is a `value`.
    #[gpui_kit::test]
    async fn the_window_shows_the_programs_name(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (window, _) = cx.update(open_window).await.expect("the window opens");
        let mut cx = VisualTestContext::from_window(window, cx);
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
        assert!(tree.contains(&format!("\"value\": \"{}\"", words::NAME)), "{tree}");
    }
}
