//! For the tests of the parts: a window that shows only what a test puts into it.

use gpui_kit::base::Root;
use gpui_kit::private::serde_json::{self, Value};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px, relative, size,
};

use crate::skin::{Skin, TEXT_FONT, rem, register};

/// What the window shows, made anew for each drawing.
struct Shown(Box<dyn Fn(&Skin) -> AnyElement>);

impl Render for Shown {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let skin = Skin::now(window, cx);
        window.set_rem_size(px(16.0 * skin.factor()));
        let page = div().size_full().font_family(TEXT_FONT).text_size(rem(18.0)).line_height(relative(1.45));
        page.child((self.0)(&skin))
    }
}

/// Comes once and first in a test that opens windows.
pub(super) fn start(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(register).expect("GPUI takes the app's fonts");
}

/// A window of this width and height with this in it.
pub(super) fn open(
    cx: &mut TestAppContext,
    (width, height): (f32, f32),
    skin: Skin,
    shows: impl Fn(&Skin) -> AnyElement + 'static,
) -> VisualTestContext {
    cx.set_global(skin);
    let window = cx.open_window(size(px(width), px(height)), |window, cx| {
        let shown = cx.new(|_| Shown(Box::new(shows)));
        Root::new(shown, window, cx)
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    draw(&mut cx);
    cx
}

pub(super) fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
}

/// What a screen reader is given of each part of the window, in no order: its role, its name, its value and so on.
pub(super) fn heard(cx: &mut VisualTestContext) -> Vec<Value> {
    cx.simulate_accessibility_activation();
    draw(cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
    let tree: Value = serde_json::from_str(&tree).expect("the tree as JSON");
    let nodes = tree["nodes"].as_object().expect("the tree's parts");
    nodes.values().map(|node| node["aria"].clone()).collect()
}
