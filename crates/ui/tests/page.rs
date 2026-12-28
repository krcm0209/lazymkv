//! The page in GPUI's test window: that nothing is cut off, the keyboard, what a screen reader is given, the size and
//! a contrast theme. The test window sets text in a font of its own, 0.6 of its size wide for each letter, which is
//! wider than the app's fonts are.
//!
//! With the feature `demo` the status page has one more card, the trial's. The tests know of it by `TRIAL_TEXTS` and
//! `TRIAL_BUTTONS`, which are empty in the plain build, and by the tests at the end of this file.

#[cfg(feature = "demo")]
use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::base::Root;
use gpui_kit::base::test_support::{TextSnapshot, texts};
use gpui_kit::private::serde_json::{self, Value};
use gpui_kit::test::{ElementSnapshot, TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyView, App, AppContext as _, Background, Bounds, Context, Entity, Hsla, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, Render, Role, ScrollDelta, Styled as _, TestAppContext, VisualTestContext,
    Window, div, point, px, rgb, size,
};
use lazymkv_app_model::colors::{Look, Rgb, look};
use lazymkv_app_model::words;
#[cfg(feature = "demo")]
use lazymkv_ui::demo::{Wish, Wishes};
use lazymkv_ui::parts::GLOW_REACH;
use lazymkv_ui::{MainPage, Skin, register};

#[path = "support/theme.rs"]
mod theme;

/// The names of the trial card's buttons, in their order.
#[cfg(feature = "demo")]
const TRIAL_BUTTONS: [&str; 5] = {
    use words::trial::{CHANGE, END, NEXT_ICON, OPEN_PAGE, SEND_MESSAGE};
    [SEND_MESSAGE, NEXT_ICON, OPEN_PAGE, CHANGE, END]
};
#[cfg(not(feature = "demo"))]
const TRIAL_BUTTONS: [&str; 0] = [];

/// How many texts the trial's card has: two above its buttons, one on each and one below them.
const TRIAL_TEXTS: usize = if cfg!(feature = "demo") { 8 } else { 0 };

fn start(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(register).expect("GPUI takes the app's fonts");
}

/// The page in a window of this size, with Windows' text size in percent.
fn open(cx: &mut TestAppContext, width: f32, height: f32, text_percent: u32, look: Look) -> VisualTestContext {
    open_as(cx, width, height, Skin::new(look, text_percent), |page, _| page.into())
}

/// The page in a window of this size with this skin, inside what `around` makes of it.
fn open_as(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
    skin: Skin,
    around: impl FnOnce(Entity<MainPage>, &mut App) -> AnyView,
) -> VisualTestContext {
    cx.set_global(skin);
    let window = cx.open_window(size(px(width), px(height)), |window, cx| {
        let page = cx.new(|cx| MainPage::new(window, cx));
        Root::new(around(page, cx), window, cx)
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

/// The names of the window's own buttons, from the left. GPUI's test window never fills the screen.
const WINDOW_BUTTONS: [&str; 3] = [words::MINIMIZE, words::MAXIMIZE, words::CLOSE];

/// Every button but the window's own, from the top to the bottom and from the left to the right.
fn controls(cx: &mut VisualTestContext) -> Vec<ElementSnapshot> {
    buttons(cx).0
}

/// The window's own buttons, from the left.
fn window_buttons(cx: &mut VisualTestContext) -> Vec<ElementSnapshot> {
    buttons(cx).1
}

fn buttons(cx: &mut VisualTestContext) -> (Vec<ElementSnapshot>, Vec<ElementSnapshot>) {
    let all = cx.update(|window, _| window.find_all_by_role(Role::Button));
    all.into_iter().partition(|button| !button.label().is_some_and(|label| WINDOW_BUTTONS.contains(&label)))
}

/// Where a part of the page is, by the name it has for the tests.
fn part(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}"))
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
    for (width, text_percent) in [
        (1280.0, 100),
        (1120.0, 100),
        (980.0, 100),
        (979.0, 100),
        (960.0, 100),
        (640.0, 100),
        (639.0, 100),
        (800.0, 125),
        (799.0, 125),
        (640.0, 200),
        (640.0, 225),
    ] {
        let mut cx = open(cx, width, 700.0, text_percent, look(None));
        let at = format!("{width} px, text at {text_percent}%");
        let texts = shown(&mut cx);
        // Two on the buttons, two on the sign, two on the card.
        assert_eq!(texts.len(), 6 + TRIAL_TEXTS, "{at}: {texts:?}");
        for text in &texts {
            let bounds = text.bounds();
            assert!(bounds.left() >= px(0.0) && bounds.right() <= px(width), "{at}: {text:?}");
        }
        let sign = cx.debug_bounds("sign").expect("the sign");
        assert!(sign.left() >= px(0.0) && sign.right() <= px(width), "{at}: {sign:?}");
        let controls = controls(&mut cx);
        assert_eq!(controls.len(), 2 + TRIAL_BUTTONS.len(), "{at}: {controls:?}");
        for control in &controls {
            let bounds = control.bounds();
            assert!(control.label().is_some_and(|label| !label.is_empty()), "{at}: {control:?}");
            assert!(bounds.left() >= px(0.0) && bounds.right() <= px(width), "{at}: {control:?}");
            // The face of 44 px, with 3 px of ring and 3 px of room over and under it. GPUI rounds each of these four
            // to whole pixels of the screen, which are half a px here, so each can lose a quarter of one.
            let least = 56.0 * text_percent as f32 / 100.0 - 4.0 * 0.25;
            assert!(bounds.size.height >= px(least), "{at}: {control:?}");
        }
        let mut parts: Vec<_> = controls.iter().map(ElementSnapshot::bounds).collect();
        parts.extend(window_buttons(&mut cx).iter().map(ElementSnapshot::bounds));
        parts.push(part(&mut cx, "name"));
        assert_eq!(parts.len(), controls.len() + 4, "{at}");
        for (index, part) in parts.iter().enumerate() {
            for other in &parts[index + 1..] {
                assert!(!part.intersects(other), "{at}: {part:?} and {other:?}");
            }
        }
    }
}

/// Down to 640 px at 100% Status and Help stand in the bar between the name and the window's buttons, and leave ground
/// to move the window by.
#[gpui_kit::test]
fn the_bars_one_row_has_room_for_all_of_it(cx: &mut TestAppContext) {
    start(cx);
    // One half of a screen of 1920, then the room of 640 px four times. The window's buttons grow up to 150%.
    for (width, text_percent) in [(960.0, 100), (640.0, 100), (800.0, 125), (960.0, 150), (1280.0, 200)] {
        for look in [look(None), theme::contrast_look()] {
            let mut cx = open(cx, width, 700.0, text_percent, look);
            let at = format!("{width} px, text at {text_percent}%, decorated: {}", look.decorated);
            assert!(cx.debug_bounds("second-row").is_none(), "{at}");
            let bar = part(&mut cx, "bar");
            let name = part(&mut cx, "name");
            let [status, help] = [0, 1].map(|place| controls(&mut cx)[place].bounds());
            let buttons = window_buttons(&mut cx)[0].bounds();
            for part in [name, status, help] {
                assert!(part.top() >= bar.top() && part.bottom() <= bar.bottom(), "{at}: {part:?} in {bar:?}");
            }
            // From one part to the next, in pixels at 100%. The focus ring's box is 6 px wider than the button's face.
            let between = |left: Bounds<Pixels>, right: Bounds<Pixels>| {
                f32::from(right.left() - left.right()) * 100.0 / text_percent as f32
            };
            let rooms = [between(name, status), between(status, help), between(help, buttons)];
            assert!((rooms[0] - 22.0).abs() <= 1.0, "{at}: {rooms:?}");
            assert!(rooms[1] >= 60.0, "{at}: {rooms:?}");
            assert!((rooms[2] - 12.0).abs() <= 1.0, "{at}: {rooms:?}");
        }
    }
}

/// In a contrast theme the name is letters, which in the test's font are wider than the picture.
#[gpui_kit::test]
fn the_letters_of_the_name_end_before_the_windows_buttons(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in [(639.0, 100), (640.0, 100), (640.0, 225), (980.0, 100)] {
        let mut cx = open(cx, width, 700.0, text_percent, theme::contrast_look());
        let texts = shown(&mut cx);
        let name = texts.iter().find(|text| text.text() == words::NAME).expect("the name").bounds();
        let bar = part(&mut cx, "bar");
        let first = window_buttons(&mut cx)[0].bounds();
        let at = format!("{width} px, text at {text_percent}%: {name:?}, {first:?}, {bar:?}");
        assert!(name.left() >= px(0.0) && name.right() <= first.left(), "{at}");
        assert!(name.top() >= bar.top() && name.bottom() <= bar.bottom(), "{at}");
    }
}

/// They grow with the text up to one and a half times their size, and the keyboard does not come to them.
#[gpui_kit::test]
fn the_windows_buttons_are_in_its_corner(cx: &mut TestAppContext) {
    start(cx);
    // The window's width, the text size, and the width and height of each button.
    for (width, text_percent, (wide, high)) in [
        (1120.0, 100, (48.0, 44.0)),
        (1920.0, 100, (48.0, 44.0)),
        (640.0, 100, (48.0, 44.0)),
        (1280.0, 125, (60.0, 55.0)),
        (640.0, 200, (72.0, 66.0)),
        (640.0, 225, (72.0, 66.0)),
    ] {
        let mut cx = open(cx, width, 700.0, text_percent, look(None));
        let buttons = window_buttons(&mut cx);
        let at = format!("{width} px, text at {text_percent}%: {buttons:?}");
        assert_eq!(buttons.iter().map(ElementSnapshot::label).collect::<Vec<_>>(), WINDOW_BUTTONS.map(Some), "{at}");
        for (button, place) in buttons.iter().zip([3.0, 2.0, 1.0]) {
            let expected = Bounds { origin: point(px(width - place * wide), px(0.0)), size: size(px(wide), px(high)) };
            assert_eq!(button.bounds(), expected, "{at}");
            assert_eq!(button.focused(), None, "{at}");
        }
    }
}

/// Where a screen reader would press one of the window's buttons, GPUI must find a listener: without one it clicks
/// inside the window, and the button does nothing.
#[gpui_kit::test]
fn a_screen_reader_can_press_the_windows_buttons(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 1120.0, 900.0, 100, look(None));
    cx.simulate_accessibility_activation();
    draw(&mut cx);
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
    let tree: Value = serde_json::from_str(&tree).expect("the tree as JSON");
    let nodes = tree["nodes"].as_object().expect("the tree's parts");
    for name in WINDOW_BUTTONS {
        let aria: Vec<_> = nodes.values().map(|node| &node["aria"]).filter(|aria| aria["label"] == name).collect();
        assert_eq!(aria.len(), 1, "{name}: {aria:?}");
        assert_eq!(aria[0]["role"], "Button", "{name}");
        assert_eq!(aria[0]["on_action"], serde_json::json!(["Click"]), "{name}");
    }
}

/// The bar stays where it is. With less room than 640 px at 100% it is the name and the window's buttons, and the row
/// with Status and Help below it scrolls with the page.
#[gpui_kit::test]
fn only_what_is_below_the_bar_scrolls(cx: &mut TestAppContext) {
    start(cx);
    // The window's width, the text size, the bar's height, and whether there is a second row.
    for (width, text_percent, high, second) in [
        (1120.0, 100, 72.0, false),
        (960.0, 100, 72.0, false),
        (640.0, 100, 72.0, false),
        (639.0, 100, 56.0, true),
        (800.0, 125, 90.0, false),
        (799.0, 125, 70.0, true),
        (1120.0, 200, 112.0, true),
    ] {
        // Low enough that the page scrolls.
        let mut cx = open(cx, width, 300.0, text_percent, look(None));
        let at = format!("{width} px, text at {text_percent}%");
        let bar = Bounds { origin: point(px(0.0), px(0.0)), size: size(px(width), px(high)) };
        let row = |cx: &mut VisualTestContext| cx.debug_bounds("second-row");
        assert_eq!(part(&mut cx, "bar"), bar, "{at}");
        assert_eq!(part(&mut cx, "page").top(), px(high), "{at}");
        assert_eq!(row(&mut cx).map(|row| row.top()), second.then_some(px(high)), "{at}");
        let before = (controls(&mut cx)[0].bounds(), part(&mut cx, "main"));
        let middle = f32::from(before.0.center().y);
        let expected = if second { high * 1.5 } else { high / 2.0 };
        assert!((middle - expected).abs() <= 1.0, "{at}: {middle}, not {expected}");
        let of_window = |cx: &mut VisualTestContext| {
            window_buttons(cx).iter().map(ElementSnapshot::bounds).collect::<Vec<_>>()
        };
        let corner = of_window(&mut cx);
        press(&mut cx, "end");
        assert_eq!((part(&mut cx, "bar"), of_window(&mut cx)), (bar, corner), "{at}");
        assert!(part(&mut cx, "main").top() < before.1.top(), "{at}");
        assert_eq!(row(&mut cx).is_some_and(|row| row.top() < px(high)), second, "{at}");
        let mut controls = controls(&mut cx).into_iter();
        let status = controls.find(|control| control.label() == Some(words::PAGE_STATUS)).expect("Status").bounds();
        assert_eq!(status == before.0, !second, "{at}: {status:?}");
    }
}

/// The bar and the page are one ground, with one row at the top and with two.
#[gpui_kit::test]
fn no_line_goes_across_the_window(cx: &mut TestAppContext) {
    start(cx);
    for width in [1120.0, 640.0, 639.0] {
        let mut cx = open(cx, width, 700.0, 100, look(None));
        let lines = cx.update(|window, _| {
            let scale = window.scale_factor();
            let quads = window.painted_quads().into_iter().filter(|quad| quad.border_widths.top.0 > 0.0);
            let widths = quads.map(|quad| (quad.bounds.right().0 - quad.bounds.left().0) / scale);
            widths.filter(|found| *found >= width - 1.0).count()
        });
        assert_eq!(lines, 0, "{width} px");
    }
}

/// The page is cut off at the bar. With less room than it needs, the sign's glow would end there in a straight line, as
/// if the bar had an edge.
#[gpui_kit::test]
fn the_signs_glow_has_all_of_its_room_below_the_bar(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in
        [(1920.0, 100), (1120.0, 100), (640.0, 100), (639.0, 100), (800.0, 125), (1280.0, 200), (640.0, 200)]
    {
        let mut cx = open(cx, width, 700.0, text_percent, look(None));
        let room = f32::from(part(&mut cx, "sign").top() - part(&mut cx, "page").top());
        let reach = GLOW_REACH * factor(&mut cx);
        // GPUI rounds to whole pixels of the screen, which are half a px here.
        assert!(room >= reach - 0.5, "{width} px, text at {text_percent}%: {room}, not {reach}");
    }
}

/// The buttons in the bar keep all of the mouse from the bar behind them. Those in the second row must not, or the
/// mouse wheel would do nothing there.
#[gpui_kit::test]
fn the_mouse_wheel_scrolls_the_page_on_a_button_of_the_second_row(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 639.0, 300.0, 100, look(None));
    let before = part(&mut cx, "main").top();
    cx.update(|window, cx| window.scroll("help", ScrollDelta::Pixels(point(px(0.0), px(-30.0))), cx));
    draw(&mut cx);
    let after = part(&mut cx, "main").top();
    assert!(after < before, "{before:?}, then {after:?}");
}

#[gpui_kit::test]
fn the_keyboard_reaches_everything_in_reading_order(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 640.0, 480.0, 200, look(None));
    let first = [words::PAGE_STATUS, words::PAGE_HELP];
    // The plain page does not scroll for its two buttons. A page that did can stand between two points of the screen.
    let slack = px(if cfg!(feature = "demo") { 0.5 } else { 0.0 });
    let bar = part(&mut cx, "bar");
    for expected in first.into_iter().chain(TRIAL_BUTTONS).chain(first) {
        press(&mut cx, "tab");
        let control = focused(&mut cx);
        assert_eq!(control.label(), Some(expected));
        let bounds = control.bounds();
        // Not under the bar either, which stays at the top.
        let in_view = bounds.top() >= bar.bottom() - slack && bounds.bottom() <= px(480.0) + slack;
        assert!(in_view, "{control:?} is out of view");
    }
    press(&mut cx, "enter");
    assert!(sees(&mut cx, words::HELP_TEXT));
    assert_eq!(focused(&mut cx).label(), Some(words::PAGE_HELP));
    press(&mut cx, "shift-tab");
    press(&mut cx, "space");
    assert!(shown(&mut cx).iter().any(|text| text.text() == words::CARD_TEXT));
}

/// Status and Help are in the bar or in the row below it. The focus goes with its button, or the keyboard would have
/// to begin again at each step over the border.
#[gpui_kit::test]
fn the_focus_stays_on_help_when_the_text_size_moves_it(cx: &mut TestAppContext) {
    start(cx);
    // At 110% this width has the room of 636 px, which is too little for one row.
    let mut cx = open(cx, 700.0, 700.0, 100, look(None));
    assert!(cx.debug_bounds("second-row").is_none());
    press(&mut cx, "tab");
    press(&mut cx, "tab");
    for (key, two_rows) in [("ctrl-+", true), ("ctrl--", false), ("ctrl-+", true)] {
        press(&mut cx, key);
        assert_eq!(cx.debug_bounds("second-row").is_some(), two_rows, "{key}");
        assert_eq!(focused(&mut cx).label(), Some(words::PAGE_HELP), "{key}");
        press(&mut cx, "enter");
        assert!(sees(&mut cx, words::HELP_TEXT), "{key}");
        // To the first page and back to Help, which is still the button after Status.
        press(&mut cx, "shift-tab");
        press(&mut cx, "enter");
        assert!(!sees(&mut cx, words::HELP_TEXT), "{key}");
        press(&mut cx, "tab");
    }
}

/// The same at a new size of the window, as when it is dragged smaller. With large text the smallest window has too
/// little room for one row.
#[gpui_kit::test]
fn the_focus_stays_on_status_when_the_windows_size_moves_it(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 1120.0, 700.0, 125, look(None));
    press(&mut cx, "tab");
    for (width, two_rows) in [(640.0, true), (1120.0, false)] {
        // From Status to the page of Help, and only with the focus back to Status.
        for key in ["tab", "enter", "shift-tab"] {
            press(&mut cx, key);
        }
        assert!(sees(&mut cx, words::HELP_TEXT));
        cx.simulate_resize(size(px(width), px(700.0)));
        draw(&mut cx);
        assert_eq!(cx.debug_bounds("second-row").is_some(), two_rows, "{width} px");
        assert_eq!(focused(&mut cx).label(), Some(words::PAGE_STATUS), "{width} px");
        press(&mut cx, "enter");
        assert!(!sees(&mut cx, words::HELP_TEXT), "{width} px");
    }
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

/// Made-up grounds of a button under the mouse and of a pressed one, which nothing else on the page has.
const HOVER: Rgb = Rgb(1, 2, 3);
const PRESSED: Rgb = Rgb(4, 5, 6);

/// This look with the made-up grounds.
fn with_marked_grounds(mut look: Look) -> Look {
    (look.palette.hover, look.palette.pressed) = (HOVER, PRESSED);
    look
}

/// Where this ground is: the edges of all that is filled with it, from the left and the top, then the right and the
/// bottom.
fn ground(cx: &mut VisualTestContext, Rgb(red, green, blue): Rgb) -> Vec<[f32; 4]> {
    let ground = Background::from(rgb(u32::from_be_bytes([0, red, green, blue])));
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let quads = window.painted_quads().into_iter().filter(|quad| quad.background == ground);
        let edges = quads.map(|quad| {
            let bounds = quad.bounds;
            [bounds.left().0, bounds.top().0, bounds.right().0, bounds.bottom().0].map(|edge| edge / scale)
        });
        edges.collect()
    })
}

/// Whether this ground is on the face of the button with this box, and nowhere else.
fn is_on_face(cx: &mut VisualTestContext, color: Rgb, button: Bounds<Pixels>) -> bool {
    // The face is inside the focus ring's box, which is 6 px on each side.
    is_on(cx, color, button, 6.0)
}

/// Whether this ground is everywhere in this box but so many pixels at each edge, and nowhere else.
fn is_on(cx: &mut VisualTestContext, color: Rgb, bounds: Bounds<Pixels>, edge: f32) -> bool {
    let expected = [
        f32::from(bounds.left()) + edge,
        f32::from(bounds.top()) + edge,
        f32::from(bounds.right()) - edge,
        f32::from(bounds.bottom()) - edge,
    ];
    let found = ground(cx, color);
    let same = |edges: &[f32; 4]| edges.iter().zip(expected).all(|(edge, expected)| (edge - expected).abs() <= 1.0);
    !found.is_empty() && found.iter().all(same)
}

/// Moves the mouse there, with no button down.
fn move_mouse(cx: &mut VisualTestContext, position: Point<Pixels>) {
    cx.update(|window, cx| window.pointer_move(position, None, cx));
}

/// The outermost corner of a button's box, where the focus ring would be: 6 px from the face in both directions.
fn corner(button: Bounds<Pixels>) -> Point<Pixels> {
    button.origin + point(px(1.0), px(1.0))
}

/// A press of the mouse on "Status" shows the page that is there already, so nothing but the button can change.
#[gpui_kit::test]
fn a_button_answers_to_the_mouse_on_all_of_its_box(cx: &mut TestAppContext) {
    start(cx);
    // High enough that no button is below its edge.
    let skin = Skin::new(with_marked_grounds(look(None)), 100).with_mouse();
    let mut cx = open_as(cx, 1280.0, 2000.0, skin, |page, _| page.into());
    let places = |cx: &mut VisualTestContext| controls(cx).iter().map(ElementSnapshot::bounds).collect::<Vec<_>>();
    let before = places(&mut cx);
    let (none, away) = (Vec::<[f32; 4]>::new(), point(px(1.0), px(1.0)));
    assert_eq!((ground(&mut cx, HOVER), ground(&mut cx, PRESSED)), (none.clone(), none.clone()));
    for &button in &before {
        move_mouse(&mut cx, corner(button));
        assert!(is_on_face(&mut cx, HOVER, button), "{button:?}: {:?}", ground(&mut cx, HOVER));
        assert_eq!(ground(&mut cx, PRESSED), none);
        assert_eq!(places(&mut cx), before);
    }
    let status = before[0];
    move_mouse(&mut cx, corner(status));
    cx.update(|window, cx| window.pointer_down(corner(status), MouseButton::Left, cx));
    assert!(is_on_face(&mut cx, PRESSED, status), "{status:?}: {:?}", ground(&mut cx, PRESSED));
    assert_eq!(ground(&mut cx, HOVER), none);
    assert_eq!(places(&mut cx), before);
    cx.update(|window, cx| window.pointer_up(corner(status), MouseButton::Left, cx));
    assert!(is_on_face(&mut cx, HOVER, status), "{status:?}: {:?}", ground(&mut cx, HOVER));
    assert_eq!(ground(&mut cx, PRESSED), none);
    move_mouse(&mut cx, away);
    assert_eq!((ground(&mut cx, HOVER), ground(&mut cx, PRESSED)), (none.clone(), none));
    assert_eq!(places(&mut cx), before);
}

/// The page with a line under all of its text. GPUI's test window does not keep the letters, but it keeps such a line,
/// in the color and as clear as the letters are.
struct Underlined(Entity<MainPage>);

impl Render for Underlined {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().underline().child(self.0.clone())
    }
}

/// The colors of the letters that are seen on the button with this box, in a page that is `Underlined`.
fn letters(cx: &mut VisualTestContext, button: Bounds<Pixels>) -> Vec<Hsla> {
    cx.update(|window, _| {
        let scale = window.scale_factor();
        let on_button = |place: Point<Pixels>| button.contains(&place);
        let lines = window.painted_underlines().into_iter().filter(|line| line.color.a > 0.0);
        let lines = lines.filter(|line| {
            on_button(point(px(line.bounds.left().0 / scale), px(line.bounds.top().0 / scale)))
        });
        lines.map(|line| line.color).collect()
    })
}

fn hsla(Rgb(red, green, blue): Rgb) -> Hsla {
    rgb(u32::from_be_bytes([0, red, green, blue])).into()
}

/// On the highlight of a contrast theme only the theme's letters for it can be read, and on any other ground only the
/// usual ones. A key takes the ground away while the mouse stays where it is.
#[gpui_kit::test]
fn a_buttons_letters_change_with_its_ground(cx: &mut TestAppContext) {
    start(cx);
    let look = with_marked_grounds(theme::contrast_look());
    let (usual, on_highlight) = (hsla(look.palette.text), hsla(look.on_hover(look.palette.text)));
    assert_ne!(usual, on_highlight);
    let skin = Skin::new(look, 100).with_mouse();
    let mut cx = open_as(cx, 1280.0, 700.0, skin, |page, cx| cx.new(|_| Underlined(page)).into());
    let help = controls(&mut cx)[1].bounds();
    assert_eq!((ground(&mut cx, HOVER).is_empty(), letters(&mut cx, help)), (true, vec![usual]));
    move_mouse(&mut cx, corner(help));
    assert!(is_on_face(&mut cx, HOVER, help));
    assert_eq!(letters(&mut cx, help), [on_highlight]);
    press(&mut cx, "tab");
    assert_eq!((ground(&mut cx, HOVER).is_empty(), letters(&mut cx, help)), (true, vec![usual]));
    // The mouse has not moved since the key, so the letters for the highlight are not seen when the press comes. They
    // must hear of it all the same.
    cx.update(|window, cx| window.pointer_down(corner(help), MouseButton::Left, cx));
    assert!(is_on_face(&mut cx, PRESSED, help));
    assert_eq!(letters(&mut cx, help), [on_highlight]);
    // The press lasts until the mouse button is let go, wherever that is.
    let away = point(px(1.0), px(1.0));
    cx.update(|window, cx| window.pointer_move(away, Some(MouseButton::Left), cx));
    assert!(is_on_face(&mut cx, PRESSED, help));
    assert_eq!(letters(&mut cx, help), [on_highlight]);
    cx.update(|window, cx| window.pointer_up(away, MouseButton::Left, cx));
    assert_eq!((ground(&mut cx, PRESSED).is_empty(), letters(&mut cx, help)), (true, vec![usual]));
}

/// When the mouse leaves the window, GPUI keeps the last place it had there and says only that it is gone.
#[gpui_kit::test]
fn no_button_answers_to_a_mouse_that_left_the_window(cx: &mut TestAppContext) {
    start(cx);
    let gone = Skin::new(with_marked_grounds(look(None)), 100);
    let mut cx = open_as(cx, 1280.0, 700.0, gone.with_mouse(), |page, _| page.into());
    let help = controls(&mut cx)[1].bounds();
    move_mouse(&mut cx, help.center());
    assert!(is_on_face(&mut cx, HOVER, help));
    let mut change = |skin: Skin| {
        cx.update(|_, cx| cx.set_global(skin));
        draw(&mut cx);
        ground(&mut cx, HOVER).is_empty()
    };
    assert!(change(gone));
    assert!(!change(gone.with_mouse()));
}

/// Made-up grounds of the button that closes the window, and a made-up color for what is on a contrast theme's
/// highlight.
const CLOSE_HOVER: Rgb = Rgb(7, 8, 9);
const CLOSE_PRESSED: Rgb = Rgb(10, 11, 12);
const ON_HIGHLIGHT: Rgb = Rgb(13, 14, 15);

/// The mouse gives each of the window's buttons a ground on all of its box, and only while it is there. A press shows
/// only while the mouse is on the button too, and it ends when the mouse leaves the window, where it can be let go
/// without GPUI hearing of it.
#[gpui_kit::test]
fn the_windows_buttons_answer_to_the_mouse(cx: &mut TestAppContext) {
    start(cx);
    for look in [look(None), theme::contrast_look()] {
        let mut look = with_marked_grounds(look);
        let palette = &mut look.palette;
        (palette.close_hover, palette.close_pressed, palette.ink) = (CLOSE_HOVER, CLOSE_PRESSED, ON_HIGHLIGHT);
        let skin = Skin::new(look, 100).with_mouse();
        let mut cx = open_as(cx, 1120.0, 900.0, skin, |page, _| page.into());
        let buttons = window_buttons(&mut cx);
        let away = point(px(300.0), px(1.0));
        // In a contrast theme the big sign on the page has a line in this color too.
        let on_the_page = ground(&mut cx, ON_HIGHLIGHT);
        let nothing = |cx: &mut VisualTestContext| {
            [HOVER, PRESSED, CLOSE_HOVER, CLOSE_PRESSED].iter().all(|&color| ground(cx, color).is_empty())
        };
        for button in &buttons {
            let bounds = button.bounds();
            let (hover, pressed) = match button.label() {
                Some(words::CLOSE) => (CLOSE_HOVER, CLOSE_PRESSED),
                _ => (HOVER, PRESSED),
            };
            move_mouse(&mut cx, bounds.center());
            assert!(is_on(&mut cx, hover, bounds, 0.0), "{button:?}: {:?}", ground(&mut cx, hover));
            assert!(ground(&mut cx, pressed).is_empty(), "{button:?}");
            cx.update(|window, cx| window.pointer_down(bounds.center(), MouseButton::Left, cx));
            assert!(is_on(&mut cx, pressed, bounds, 0.0), "{button:?}: {:?}", ground(&mut cx, pressed));
            cx.update(|window, cx| window.pointer_move(away, Some(MouseButton::Left), cx));
            assert!(nothing(&mut cx), "{button:?}");
            cx.update(|window, cx| window.pointer_move(bounds.center(), Some(MouseButton::Left), cx));
            assert!(is_on(&mut cx, pressed, bounds, 0.0), "{button:?}: {:?}", ground(&mut cx, pressed));
            cx.update(|window, cx| window.pointer_up(bounds.center(), MouseButton::Left, cx));
            assert!(is_on(&mut cx, hover, bounds, 0.0), "{button:?}: {:?}", ground(&mut cx, hover));
            assert!(ground(&mut cx, pressed).is_empty(), "{button:?}");
            // The signs of the first two are made of rectangles. On a contrast theme's highlight they have its color.
            if !look.decorated && button.label() != Some(words::CLOSE) {
                let mut sign = ground(&mut cx, ON_HIGHLIGHT);
                sign.retain(|line| !on_the_page.contains(line));
                let [left, top, right, bottom] =
                    [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()].map(f32::from);
                let inside = |&[from_left, from_top, to_right, to_bottom]: &[f32; 4]| {
                    from_left > left && from_top > top && to_right < right && to_bottom < bottom
                };
                assert!(!sign.is_empty() && sign.iter().all(inside), "{button:?}: {sign:?}");
            }
            move_mouse(&mut cx, away);
            assert!(nothing(&mut cx), "{button:?}");
        }
        // The mouse leaves the window from Close, which it pressed, and comes back there.
        let close = buttons[2].bounds();
        move_mouse(&mut cx, close.center());
        cx.update(|window, cx| window.pointer_down(close.center(), MouseButton::Left, cx));
        assert!(is_on(&mut cx, CLOSE_PRESSED, close, 0.0), "{:?}", ground(&mut cx, CLOSE_PRESSED));
        cx.update(|_, cx| cx.set_global(Skin::new(look, 100)));
        draw(&mut cx);
        assert!(nothing(&mut cx));
        cx.update(|_, cx| cx.set_global(Skin::new(look, 100).with_mouse()));
        draw(&mut cx);
        assert!(is_on(&mut cx, CLOSE_HOVER, close, 0.0), "{:?}", ground(&mut cx, CLOSE_HOVER));
        assert!(ground(&mut cx, CLOSE_PRESSED).is_empty());
    }
}

/// The carpet gets the room that the rest of the page leaves. Where that is little it is lower, then it is gone, and
/// the page scrolls for its content alone.
#[gpui_kit::test]
fn the_carpet_never_makes_the_page_scroll(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in [(1280.0, 100), (640.0, 200)] {
        // How high the page is without its carpet, whatever the window's height is.
        let mut any = open(cx, width, 700.0, text_percent, look(None));
        let content = f32::from(any.debug_bounds("main").expect("the content").bottom());
        // The room below that in the window and the strip's height, in pixels at 100%.
        for (room, strip) in [
            (300.0, Some(112.0)),
            (112.0, Some(112.0)),
            (80.0, Some(80.0)),
            (41.0, Some(41.0)),
            (39.0, None),
            (0.0, None),
            (-100.0, None),
        ] {
            let factor = text_percent as f32 / 100.0;
            let height = content + room * factor;
            let at = format!("{width} px, text at {text_percent}%, {room} px of room");
            let mut cx = open(cx, width, height, text_percent, look(None));
            let carpet = cx.debug_bounds("carpet");
            assert_eq!(carpet.is_some(), strip.is_some(), "{at}: {carpet:?}");
            if let (Some(carpet), Some(strip)) = (carpet, strip) {
                assert!((f32::from(carpet.size.height) - strip * factor).abs() <= 1.0, "{at}: {carpet:?}");
                assert!((f32::from(carpet.bottom()) - height).abs() <= 1.0, "{at}: {carpet:?}");
                assert_eq!((carpet.left(), carpet.right()), (px(0.0), px(width)), "{at}");
            }
            // As far down as the page goes: not at all where the content fits, else to the content's end.
            press(&mut cx, "end");
            let end = f32::from(cx.debug_bounds("main").expect("the content").bottom());
            assert!((end - content.min(height)).abs() <= 1.0, "{at}: {end}, not {}", content.min(height));
        }
    }
}

/// In a very wide window the content is no wider than its limit, which grows with the text, and stands in the middle.
#[gpui_kit::test]
fn the_content_has_a_greatest_width_and_the_carpet_has_none(cx: &mut TestAppContext) {
    start(cx);
    // The window's width, the text size, and the room beside the content on each side.
    for (width, text_percent, beside) in [(1280.0, 100, 0.0), (1920.0, 100, 320.0), (1920.0, 150, 0.0)] {
        // High enough that the page leaves room for the carpet.
        let mut cx = open(cx, width, 2000.0, text_percent, look(None));
        let [_, main, carpet] = [("header", beside), ("main", beside), ("carpet", 0.0)].map(|(part, left)| {
            let bounds = cx.debug_bounds(part).unwrap_or_else(|| panic!("no {part}"));
            let at = format!("{width} px, text at {text_percent}%, {part}: {bounds:?}");
            assert!((f32::from(bounds.left()) - left).abs() <= 0.5, "{at}");
            assert!((f32::from(bounds.right()) - (width - left)).abs() <= 0.5, "{at}");
            bounds
        });
        // Below the content, not beside it.
        assert!(carpet.top() >= main.bottom() - px(0.5), "{width} px: {carpet:?} and {main:?}");
        // Help ends where the content does, or 18 px before the window's buttons where those are above the content.
        let factor = text_percent as f32 / 100.0;
        let help = f32::from(controls(&mut cx)[1].bounds().right()) - 6.0 * factor; // its face, inside the focus ring
        let buttons = f32::from(window_buttons(&mut cx)[0].bounds().left());
        let expected = (width - beside - 32.0 * factor).min(buttons - 18.0 * factor);
        assert!((help - expected).abs() <= 1.0, "{width} px, text at {text_percent}%: {help}, not {expected}");
    }
}

/// The card's text is below what is seen at first, and the focus never goes to it.
#[gpui_kit::test]
fn the_keyboard_scrolls_the_page(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 640.0, 480.0, 200, look(None));
    assert!(sees(&mut cx, words::PAGE_HELP) && !sees(&mut cx, words::CARD_TEXT));
    press(&mut cx, "end");
    assert!(!sees(&mut cx, words::PAGE_HELP));
    let main = cx.debug_bounds("main").expect("the content");
    assert!((f32::from(main.bottom()) - 480.0).abs() < 1.0, "{main:?}");
    // A button that gets the focus comes back into view, all of it.
    press(&mut cx, "tab");
    let (bounds, bar) = (focused(&mut cx).bounds(), part(&mut cx, "bar"));
    assert!(bounds.top() > bar.bottom() - px(0.5) && bounds.bottom() < px(480.5), "{bounds:?} is out of view");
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
    let changes = words::trial::changes(0);
    let mut status = vec![
        ["Window", "", ""], // the test's window has no title
        ["Image", words::NAME, ""],
        ["Button", words::PAGE_STATUS, words::CURRENT_PAGE],
        ["Button", words::PAGE_HELP, ""],
        ["Button", words::MINIMIZE, ""],
        ["Button", words::MAXIMIZE, ""],
        ["Button", words::CLOSE, ""],
        ["Label", words::SIGN_SMALL, ""],
        ["Heading", words::SIGN_TITLE, ""],
        ["Heading", words::CARD_HEADING, ""],
        ["Label", words::CARD_TEXT, ""],
    ];
    if cfg!(feature = "demo") {
        status.extend([["Heading", words::trial::HEADING, ""], ["Label", words::trial::TITLE, ""]]);
        status.extend(TRIAL_BUTTONS.map(|name| ["Button", name, ""]));
        status.push(["Label", &changes, ""]);
    }
    let help = [
        ["Window", "", ""],
        ["Image", words::NAME, ""],
        ["Button", words::PAGE_STATUS, ""],
        ["Button", words::PAGE_HELP, words::CURRENT_PAGE],
        ["Button", words::MINIMIZE, ""],
        ["Button", words::MAXIMIZE, ""],
        ["Button", words::CLOSE, ""],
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
    // Where Status and Help have a row of their own, it comes after the bar.
    let mut cx = open(cx, 640.0, 700.0, 125, look(None));
    let (pages, of_window) = (&status[2..4], &status[4..7]);
    let expected = [&status[..2], of_window, pages, &status[7..]].concat();
    assert_eq!(read(&mut cx), expected);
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
    // High enough that the page leaves room for the carpet.
    let mut plain = open(cx, 1280.0, 2000.0, 100, theme::contrast_look());
    assert!(plain.debug_bounds("carpet").is_none());
    assert!(plain.debug_bounds("sign").is_some());
    assert!(sees(&mut plain, words::NAME));
    let mut decorated = open(cx, 1280.0, 2000.0, 100, look(None));
    assert!(decorated.debug_bounds("carpet").is_some());
    assert!(!sees(&mut decorated, words::NAME));
}

/// Every button of the trial's card but "Change every second" asks the app for what is on it.
#[cfg(feature = "demo")]
#[gpui_kit::test]
fn the_trials_buttons_ask_by_keyboard(cx: &mut TestAppContext) {
    start(cx);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let hears = asked.clone();
    cx.set_global(Wishes(Box::new(move |wish| hears.borrow_mut().push(wish))));
    let mut cx = open(cx, 640.0, 700.0, 200, look(None));
    press(&mut cx, "tab");
    press(&mut cx, "tab");
    for name in TRIAL_BUTTONS {
        press(&mut cx, "tab");
        assert_eq!(focused(&mut cx).label(), Some(name));
        press(&mut cx, "enter");
    }
    assert_eq!(*asked.borrow(), [Wish::Message, Wish::NextIcon, Wish::WebPage, Wish::End]);
}

/// "Change every second" starts the changes of the card's last line and stops them.
#[cfg(feature = "demo")]
#[gpui_kit::test]
fn the_trials_line_changes_once_a_second(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 1280.0, 700.0, 100, look(None));
    let wait = |cx: &mut VisualTestContext, seconds: u64| {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(seconds));
        cx.run_until_parked();
        draw(cx);
    };
    let says = |cx: &mut VisualTestContext, count: u32| {
        let line = words::trial::changes(count);
        shown(cx).iter().any(|text| text.text() == line)
    };
    let place = TRIAL_BUTTONS.iter().position(|name| *name == words::trial::CHANGE).expect("the card has the button");
    for _ in 0..2 + place + 1 {
        press(&mut cx, "tab");
    }
    assert_eq!(focused(&mut cx).label(), Some(words::trial::CHANGE));
    wait(&mut cx, 3);
    assert!(says(&mut cx, 0));
    press(&mut cx, "enter");
    for count in 1..=3 {
        wait(&mut cx, 1);
        assert!(says(&mut cx, count));
    }
    press(&mut cx, "enter");
    wait(&mut cx, 3);
    assert!(says(&mut cx, 3));
}
