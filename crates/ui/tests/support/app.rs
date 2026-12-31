//! What the tests ask of the app's page in GPUI's test window: its keys, where its parts are, and what a screen reader
//! is given of it.

use gpui_kit::private::serde_json::{self, Value};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, Pixels, TestAppContext, VisualTestContext, px};
use lazymkv_app_model::words;
use lazymkv_ui::register;

pub fn start(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(register).expect("GPUI takes the app's fonts");
}

pub fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
}

/// Presses a key. The page is drawn once more after it, since it scrolls to a control only when the key is done with.
pub fn press(cx: &mut VisualTestContext, key: &str) {
    cx.update(|window, cx| window.press(key, cx));
    draw(cx);
}

/// The names of the window's own buttons, from the left. GPUI's test window never fills the screen.
pub const WINDOW_BUTTONS: [&str; 3] = [words::MINIMIZE, words::MAXIMIZE, words::CLOSE];

/// Where a part of the page is, by the name it has for the tests.
pub fn part(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"))
}

/// Whether all of this is in the part of the window that is the page's.
pub fn is_in_page(cx: &mut VisualTestContext, bounds: Bounds<Pixels>) -> bool {
    let page = part(cx, "page");
    bounds.top() >= page.top() - px(1.0) && bounds.bottom() <= page.bottom() + px(1.0)
}

/// A part of the page as a screen reader is given it: its role, its name or else its value, and its description.
pub type Part = [String; 3];

/// What a screen reader is given, in its order.
pub fn read(cx: &mut VisualTestContext) -> Vec<Part> {
    let tree = tree(cx);
    let mut parts = Vec::new();
    walk(&tree["nodes"], tree["root"].as_str().expect("the tree's root"), &mut parts);
    parts
}

/// What a screen reader is told has the focus: a button, or a part that only the page gives it to.
pub fn has_focus(cx: &mut VisualTestContext) -> Part {
    let tree = tree(cx);
    let focus = tree["gpui_focus"].as_str().unwrap_or_else(|| panic!("nothing has the focus: {tree}"));
    as_part(&tree["nodes"][focus])
}

/// All that a screen reader is given: `nodes` by their ids, and which of them is the `root` and has the focus.
pub fn tree(cx: &mut VisualTestContext) -> Value {
    cx.simulate_accessibility_activation();
    draw(cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
    serde_json::from_str(&tree).expect("the tree as JSON")
}

fn walk(nodes: &Value, id: &str, parts: &mut Vec<Part>) {
    let node = &nodes[id];
    let part = as_part(node);
    // The kit gives the text of a field once more inside of it, in pieces.
    let is_field = part[0] == "TextInput";
    parts.push(part);
    for child in node["children"].as_array().into_iter().flatten().filter(|_| !is_field) {
        walk(nodes, child.as_str().expect("the id of a part"), parts);
    }
}

fn as_part(node: &Value) -> Part {
    let aria = &node["aria"];
    let role = aria["role"].as_str().expect("a role");
    let name = aria["label"].as_str().or(aria["value"].as_str()).unwrap_or_default();
    let description = aria["description"].as_str().unwrap_or_default();
    [role, name, description].map(str::to_owned)
}

pub fn part_of(role: &str, name: &str, description: &str) -> Part {
    [role, name, description].map(str::to_owned)
}

/// What a screen reader is to be given of the bar: the window and the name, then the names of the pages, then the
/// window's buttons.
pub fn told_of_bar(current: &str, running: Option<&str>) -> [Vec<Part>; 3] {
    let page = |name: &str| part_of("Button", name, if name == current { words::CURRENT_PAGE } else { "" });
    let mut pages = vec![page(words::PAGE_STATUS)];
    pages.extend(running.map(|running| part_of("Label", running, "")));
    pages.push(page(words::PAGE_HELP));
    [
        // The test's window has no title.
        vec![part_of("Window", "", ""), part_of("Image", words::NAME, "")],
        pages,
        WINDOW_BUTTONS.map(|name| part_of("Button", name, "")).to_vec(),
    ]
}
