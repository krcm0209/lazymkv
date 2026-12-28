//! The page in GPUI's test window: that nothing is cut off, the keyboard, what a screen reader is given, the size and
//! a contrast theme. The test window sets text in a font of its own, 0.6 of its size wide for each letter, which is
//! wider than the app's fonts are.

use gpui_kit::base::Root;
use gpui_kit::base::test_support::{TextSnapshot, texts};
use gpui_kit::private::serde_json::{self, Value};
use gpui_kit::test::{ElementSnapshot, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AppContext as _, Hsla, Role, TestAppContext, VisualTestContext, px, rgb, size};
use lazymkv_app_model::colors::{Look, Rgb, look};
use lazymkv_app_model::words;
use lazymkv_ui::{MainPage, Skin, register};

#[path = "support/theme.rs"]
mod theme;

fn start(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(register).expect("GPUI takes the app's fonts");
}

/// The page in a window of this size, with Windows' text size in percent.
fn open(cx: &mut TestAppContext, width: f32, height: f32, text_percent: u32, look: Look) -> VisualTestContext {
    cx.set_global(Skin::new(look, text_percent));
    let window = cx.open_window(size(px(width), px(height)), |window, cx| {
        let page = cx.new(|cx| MainPage::new(window, cx));
        Root::new(page, window, cx)
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    draw(&mut cx);
    cx
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
}

/// Presses a key. The page is drawn once more after it, since it scrolls to a control only when the key is done with.
fn press(cx: &mut VisualTestContext, key: &str) {
    cx.update(|window, cx| window.press(key, cx));
    draw(cx);
}

/// Every button, from the top to the bottom and from the left to the right.
fn controls(cx: &mut VisualTestContext) -> Vec<ElementSnapshot> {
    cx.update(|window, _| window.find_all_by_role(Role::Button))
}

/// The button that has the focus.
fn focused(cx: &mut VisualTestContext) -> ElementSnapshot {
    let mut focused = controls(cx).into_iter().filter(|control| control.focused() == Some(true));
    focused.next().expect("a button has the focus")
}

fn shown(cx: &mut VisualTestContext) -> Vec<TextSnapshot> {
    cx.update(|window, _| texts(window))
}

/// Whether some of this text is in the window.
fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
    shown(cx).iter().any(|shown| shown.text() == text && shown.visible())
}

/// A part of the page as a screen reader is given it: its role, its name or else its value, and its description.
type Part = [String; 3];

/// What a screen reader is given, in its order.
fn read(cx: &mut VisualTestContext) -> Vec<Part> {
    cx.simulate_accessibility_activation();
    draw(cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
    let tree: Value = serde_json::from_str(&tree).expect("the tree as JSON");
    let mut parts = Vec::new();
    walk(&tree["nodes"], tree["root"].as_str().expect("the tree's root"), &mut parts);
    parts
}

fn walk(nodes: &Value, id: &str, parts: &mut Vec<Part>) {
    let node = &nodes[id];
    let aria = &node["aria"];
    let role = aria["role"].as_str().expect("a role");
    let name = aria["label"].as_str().or(aria["value"].as_str()).unwrap_or_default();
    let description = aria["description"].as_str().unwrap_or_default();
    parts.push([role, name, description].map(str::to_owned));
    for child in node["children"].as_array().into_iter().flatten() {
        walk(nodes, child.as_str().expect("the id of a part"), parts);
    }
}

fn factor(cx: &mut VisualTestContext) -> f32 {
    cx.update(|_, cx| cx.global::<Skin>().factor())
}

/// How high the first button is.
fn height(cx: &mut VisualTestContext) -> f32 {
    f32::from(controls(cx)[0].bounds().size.height)
}

#[gpui_kit::test]
fn nothing_is_cut_off_at_any_width(cx: &mut TestAppContext) {
    start(cx);
    // 640 px at 200% have the room of 320.
    for (width, text_percent) in [(1280.0, 100), (980.0, 100), (640.0, 100), (640.0, 200), (640.0, 225)] {
        let mut cx = open(cx, width, 700.0, text_percent, look(None));
        let at = format!("{width} px, text at {text_percent}%");
        let texts = shown(&mut cx);
        assert_eq!(texts.len(), 6, "{at}: {texts:?}"); // two on the buttons, two on the sign, two on the card
        for text in &texts {
            let bounds = text.bounds();
            assert!(bounds.left() >= px(0.0) && bounds.right() <= px(width), "{at}: {text:?}");
        }
        for part in ["sign", "carpet"] {
            let bounds = cx.debug_bounds(part).expect(part);
            assert!(bounds.left() >= px(0.0) && bounds.right() <= px(width), "{at}: {part} {bounds:?}");
        }
        // The carpet is at the bottom, also of a page that is shorter than the window.
        let carpet = cx.debug_bounds("carpet").expect("the carpet");
        assert!(carpet.bottom() >= px(699.5), "{at}: {carpet:?}");
        let controls = controls(&mut cx);
        assert_eq!(controls.len(), 2, "{at}: {controls:?}");
        for control in &controls {
            let bounds = control.bounds();
            assert!(control.label().is_some_and(|label| !label.is_empty()), "{at}: {control:?}");
            assert!(bounds.left() >= px(0.0) && bounds.right() <= px(width), "{at}: {control:?}");
            // The face of 44 px, with 3 px of ring and 3 px of room over and under it. GPUI rounds each of these four
            // to whole pixels of the screen, which are half a px here, so each can lose a quarter of one.
            let least = 56.0 * text_percent as f32 / 100.0 - 4.0 * 0.25;
            assert!(bounds.size.height >= px(least), "{at}: {control:?}");
        }
        for (index, control) in controls.iter().enumerate() {
            for other in &controls[index + 1..] {
                assert!(!control.bounds().intersects(&other.bounds()), "{at}: {control:?} and {other:?}");
            }
        }
    }
}

#[gpui_kit::test]
fn the_keyboard_reaches_everything_in_reading_order(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 640.0, 480.0, 200, look(None));
    for expected in [words::PAGE_STATUS, words::PAGE_HELP, words::PAGE_STATUS, words::PAGE_HELP] {
        press(&mut cx, "tab");
        let control = focused(&mut cx);
        assert_eq!(control.label(), Some(expected));
        let bounds = control.bounds();
        assert!(bounds.top() >= px(0.0) && bounds.bottom() <= px(480.0), "{control:?} is out of view");
    }
    press(&mut cx, "enter");
    assert!(sees(&mut cx, words::HELP_TEXT));
    assert_eq!(focused(&mut cx).label(), Some(words::PAGE_HELP));
    press(&mut cx, "shift-tab");
    press(&mut cx, "space");
    assert!(shown(&mut cx).iter().any(|text| text.text() == words::CARD_TEXT));
}

/// The ring is the outer edge of the button's own box, so nothing moves when it appears.
#[gpui_kit::test]
fn the_focus_ring_has_its_own_color_and_moves_nothing(cx: &mut TestAppContext) {
    start(cx);
    let mut marked = look(None);
    marked.palette.ring = Rgb(1, 2, 3); // nothing else on the page has this color
    let ring = Hsla::from(rgb(0x01_02_03));
    let mut cx = open(cx, 1280.0, 700.0, 100, marked);
    // The left edge, the right edge and the width of all that has an edge in this color.
    let rings = |cx: &mut VisualTestContext| {
        cx.update(|window, _| {
            let scale = window.scale_factor();
            let quads = window.painted_quads().into_iter().filter(|quad| quad.border_color == ring);
            let edges = quads.map(|quad| (quad.bounds.left().0, quad.bounds.right().0, quad.border_widths.top.0));
            edges.map(|(left, right, width)| (left / scale, right / scale, width / scale)).collect::<Vec<_>>()
        })
    };
    let places = |cx: &mut VisualTestContext| controls(cx).iter().map(ElementSnapshot::bounds).collect::<Vec<_>>();
    let before = places(&mut cx);
    assert!(rings(&mut cx).is_empty());
    press(&mut cx, "tab");
    let status = focused(&mut cx).bounds();
    let found = rings(&mut cx);
    assert!(!found.is_empty());
    for (left, right, width) in found {
        assert!((left - f32::from(status.left())).abs() <= 1.0, "{left}, {status:?}");
        assert!((right - f32::from(status.right())).abs() <= 1.0, "{right}, {status:?}");
        assert_eq!(width, 3.0);
    }
    assert_eq!(places(&mut cx), before);
}

/// Below the two buttons there is only text, which the focus never goes to.
#[gpui_kit::test]
fn the_keyboard_scrolls_the_page(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 640.0, 480.0, 200, look(None));
    assert!(sees(&mut cx, words::PAGE_HELP) && !sees(&mut cx, words::CARD_TEXT));
    press(&mut cx, "end");
    assert!(!sees(&mut cx, words::PAGE_HELP));
    let carpet = cx.debug_bounds("carpet").expect("the carpet");
    assert!((f32::from(carpet.bottom()) - 480.0).abs() < 1.0, "{carpet:?}");
    // A button that gets the focus comes back into view, all of it.
    press(&mut cx, "tab");
    let bounds = focused(&mut cx).bounds();
    assert!(bounds.top() > px(-0.5) && bounds.bottom() < px(480.5), "{bounds:?} is out of view");
    for _ in 0..12 {
        press(&mut cx, "pagedown");
        if sees(&mut cx, words::CARD_TEXT) {
            break;
        }
    }
    assert!(sees(&mut cx, words::CARD_TEXT));
    press(&mut cx, "home");
    assert!(sees(&mut cx, words::PAGE_HELP));
}

#[gpui_kit::test]
fn a_screen_reader_gets_names_and_no_decoration(cx: &mut TestAppContext) {
    start(cx);
    let status = [
        ["Window", "", ""], // the test's window has no title
        ["Image", words::NAME, ""],
        ["Button", words::PAGE_STATUS, words::CURRENT_PAGE],
        ["Button", words::PAGE_HELP, ""],
        ["Label", words::SIGN_SMALL, ""],
        ["Heading", words::SIGN_TITLE, ""],
        ["Heading", words::CARD_HEADING, ""],
        ["Label", words::CARD_TEXT, ""],
    ];
    let help = [
        ["Window", "", ""],
        ["Image", words::NAME, ""],
        ["Button", words::PAGE_STATUS, ""],
        ["Button", words::PAGE_HELP, words::CURRENT_PAGE],
        ["Heading", words::PAGE_HELP, ""],
        ["Label", words::HELP_TEXT, ""],
    ];
    // In a contrast theme the name is letters and no picture, and is still told as one.
    for look in [look(None), theme::contrast_look()] {
        let mut cx = open(cx, 1280.0, 700.0, 100, look);
        assert_eq!(read(&mut cx), status);
        press(&mut cx, "tab");
        press(&mut cx, "tab");
        press(&mut cx, "enter");
        assert_eq!(read(&mut cx), help);
    }
}

#[gpui_kit::test]
fn ctrl_plus_and_minus_change_the_size(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 1280.0, 700.0, 100, look(None));
    let usual = height(&mut cx);
    press(&mut cx, "ctrl-=");
    press(&mut cx, "ctrl-=");
    assert_eq!(factor(&mut cx), 1.25);
    assert!((height(&mut cx) / usual - 1.25).abs() < 0.03);
    press(&mut cx, "ctrl-0");
    assert_eq!((factor(&mut cx), height(&mut cx)), (1.0, usual));
    press(&mut cx, "ctrl-+");
    assert_eq!(factor(&mut cx), 1.1);
    press(&mut cx, "ctrl--");
    assert_eq!(factor(&mut cx), 1.0);
}

/// Neither `press` nor `draw` is used after the change, since both draw the page whether it was marked as changed or
/// not. GPUI draws a test's window by itself only when it was.
#[gpui_kit::test]
fn a_new_text_size_is_drawn_at_once(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 1280.0, 700.0, 100, look(None));
    let usual = height(&mut cx);
    cx.update(|_, cx| cx.global_mut::<Skin>().set_text_percent(200));
    let now = height(&mut cx);
    assert!((now / usual - 2.0).abs() < 0.03, "{usual}, then {now}");
}

/// That the sign has no glow is tested beside it, in `src/parts/sign.rs`.
#[gpui_kit::test]
fn a_contrast_theme_has_no_glow_and_no_carpet(cx: &mut TestAppContext) {
    start(cx);
    let mut plain = open(cx, 1280.0, 700.0, 100, theme::contrast_look());
    assert!(plain.debug_bounds("carpet").is_none());
    assert!(plain.debug_bounds("sign").is_some());
    assert!(sees(&mut plain, words::NAME));
    let mut decorated = open(cx, 1280.0, 700.0, 100, look(None));
    assert!(decorated.debug_bounds("carpet").is_some());
    assert!(!sees(&mut decorated, words::NAME));
}
