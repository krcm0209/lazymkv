//! A window that shows only what a test puts into it, and what the test can ask of it.

use gpui_kit::base::Root;
use gpui_kit::private::serde_json::{self, Value};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, Hsla, IntoElement, ParentElement as _, Pixels, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, px, relative, rems, rgb, size,
};
use lazymkv_app_model::colors::Rgb;
use lazymkv_ui::{Skin, register};

/// What the window shows, made anew for each drawing as a page of the app makes it.
struct Page(Box<dyn Fn(&Skin) -> AnyElement>);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let skin = Skin::now(window, cx);
        window.set_rem_size(px(16.0 * skin.factor()));
        let page = div().size_full().font_family("Barlow").text_size(rems(18.0 / 16.0)).line_height(relative(1.45));
        // GPUI's test window does not keep the letters, but it keeps a line under them, in their color.
        page.underline().child((self.0)(&skin))
    }
}

/// Comes once and first in a test that opens windows.
pub fn start(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(register).expect("GPUI takes the app's fonts");
}

/// A window of this width and height. `make` is called once, for what has to be there before the first drawing, and
/// gives what the window shows.
pub fn open<S: Fn(&Skin) -> AnyElement + 'static>(
    cx: &mut TestAppContext,
    (width, height): (f32, f32),
    skin: Skin,
    make: impl FnOnce(&mut Window, &mut App) -> S,
) -> VisualTestContext {
    cx.set_global(skin);
    let window = cx.open_window(size(px(width), px(height)), |window, cx| {
        let shows = make(window, cx);
        let page = cx.new(|_| Page(Box::new(shows)));
        Root::new(page, window, cx)
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    draw(&mut cx);
    cx
}

pub fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
}

/// Presses a key and lets it go. The window is drawn once more after it, since it scrolls to a control only when the
/// key is done with.
pub fn press(cx: &mut VisualTestContext, key: &str) {
    cx.update(|window, cx| window.press(key, cx));
    draw(cx);
}

/// Where a part of the window is, by the name it has for the tests.
pub fn part(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"))
}

/// The parts of the window that a screen reader is given, by the ids that they have in the lists of children.
pub fn heard(cx: &mut VisualTestContext) -> Value {
    cx.simulate_accessibility_activation();
    draw(cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
    let mut tree: Value = serde_json::from_str(&tree).expect("the tree as JSON");
    tree["nodes"].take()
}

/// A color of the palette as GPUI has it.
pub fn hsla(Rgb(red, green, blue): Rgb) -> Hsla {
    rgb(u32::from_be_bytes([0, red, green, blue])).into()
}
