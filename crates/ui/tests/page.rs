//! The page in GPUI's test window: that nothing is cut off, the keyboard, what a screen reader is given, the size and
//! a contrast theme. The test window sets text in a font of its own, 0.6 of its size wide for each letter, which is
//! wider than the app's fonts are.
//!
//! Most tests are about what is the same in every state of the status page. They open it in one that has no buttons of
//! its own, `base`. Those at the end go through all of the made-up states.
//!
//! With the feature `demo` the status page has one more card, the trial's. The tests know of it by `TRIAL_TEXTS` and
//! `TRIAL_BUTTONS`, which are empty in the plain build, and by the last tests of this file.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
#[cfg(feature = "demo")]
use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::base::test_support::{TextSnapshot, texts};
use gpui_kit::private::serde_json::{self, Value};
use gpui_kit::test::{ElementSnapshot, TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyView, App, AppContext as _, Background, Bounds, Context, ElementId, Entity, Hsla, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, Render, Role, ScrollDelta, Styled as _, TestAppContext, VisualTestContext,
    Window, div, point, px, rgb, size,
};
use lazymkv_app_model::colors::{Look, Rgb, look};
use lazymkv_app_model::pages::Page;
use lazymkv_app_model::review::Banner;
use lazymkv_app_model::samples::samples;
use lazymkv_app_model::status::{Body, Entry, PageButton, Press, Status};
use lazymkv_app_model::words;
#[cfg(feature = "demo")]
use lazymkv_ui::demo::{Wish, Wishes};
use lazymkv_ui::parts::{GLOW_REACH, SCROLLBAR};
use lazymkv_ui::{MainPage, Skin, open_window};

#[path = "support/app.rs"]
mod app;
#[path = "support/theme.rs"]
mod theme;

use app::{Part, WINDOW_BUTTONS, draw, has_focus, is_in_page, part, part_of, press, read, start, told_of_bar, tree};

/// The names of the trial card's buttons, in their order.
#[cfg(feature = "demo")]
const TRIAL_BUTTONS: [&str; 6] = {
    use words::trial::{CHANGE, END, NEXT_ICON, NEXT_STATE, OPEN_PAGE, SEND_MESSAGE};
    [SEND_MESSAGE, NEXT_ICON, NEXT_STATE, CHANGE, OPEN_PAGE, END]
};
#[cfg(not(feature = "demo"))]
const TRIAL_BUTTONS: [&str; 0] = [];

/// How many texts the trial's card has: two above its buttons, and one on each.
const TRIAL_TEXTS: usize = if cfg!(feature = "demo") { 8 } else { 0 };

/// The made-up state with this name.
fn sample(name: &str) -> Status {
    let found = samples().into_iter().find(|(other, _)| *other == name);
    found.unwrap_or_else(|| panic!("no state {name}")).1
}

/// The state that most tests open the page in: a sign that is lit, and three cards without a button.
fn base() -> Status {
    sample("set_up_open")
}

/// The state in which the user's answers to a disc were just taken and another disc waits, without the line that says
/// so, then with it, and the line.
fn thanked() -> (Status, Status, Banner) {
    let after = sample("thanks_for_the_answers");
    let banner = after.banner.clone().expect("the line above the cards");
    let mut before = after.clone();
    before.banner = None;
    (before, after, banner)
}

/// The last text of that state, far below what is seen of it in a small window. The focus never goes to it.
const LAST_TEXT: &str = "Season 1, episodes 1 to 3, added at 6:31\u{A0}PM";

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
    open_at(cx, (width, height), skin, base(), |_| (), around).1
}

/// The page in this state, in a window of this size. What is pressed on it goes to `on_press`.
fn open_state(
    cx: &mut TestAppContext,
    size: (f32, f32),
    text_percent: u32,
    status: Status,
    on_press: impl Fn(Press) + 'static,
) -> (Entity<MainPage>, VisualTestContext) {
    open_at(cx, size, Skin::new(look(None), text_percent), status, on_press, |page, _| page.into())
}

fn open_at(
    cx: &mut TestAppContext,
    (width, height): (f32, f32),
    skin: Skin,
    status: Status,
    on_press: impl Fn(Press) + 'static,
    around: impl FnOnce(Entity<MainPage>, &mut App) -> AnyView,
) -> (Entity<MainPage>, VisualTestContext) {
    cx.set_global(skin);
    let mut made = None;
    let window = cx.open_window(size(px(width), px(height)), |window, cx| {
        let page = cx.new(|cx| MainPage::new(status, on_press, |_| (), |_| (), window, cx));
        made = Some(page.clone());
        Root::new(around(page, cx), window, cx)
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    draw(&mut cx);
    (made.expect("the window has the page"), cx)
}

/// Shows another state on the page, and draws it.
fn show(cx: &mut VisualTestContext, page: &Entity<MainPage>, status: Status) {
    page.update(cx, |page, cx| page.show_status(status, cx));
    draw(cx);
}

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

/// The name of a button of this entry, or of a card's own.
fn name_of(button: &PageButton, entry: Option<&Entry>) -> String {
    match entry {
        Some(entry) => format!("{}, {}", button.label, entry.title),
        None => button.label.to_owned(),
    }
}

/// The buttons of this state in reading order, each with its name.
fn buttons_of(status: &Status) -> Vec<(String, PageButton)> {
    let mut buttons = Vec::new();
    if let Some(next) = status.banner.as_ref().and_then(|banner| banner.next.as_ref()) {
        // Its label has the disc's title in it, which only its name shows here.
        let label = words::review::BUTTON_NEXT_DISC;
        buttons.push((next.label(), PageButton { label, press: next.press(), main: false, waits: next.waits }));
    }
    for card in &status.cards {
        if let Body::Entries { entries, .. } = &card.body {
            for entry in entries {
                buttons.extend(entry.buttons.iter().map(|button| (name_of(button, Some(entry)), button.clone())));
            }
        }
        buttons.extend(card.body.button().map(|button| (name_of(button, None), button.clone())));
    }
    buttons
}

/// What a screen reader is to be given of the status page in this state, in its order.
fn told(status: &Status) -> Vec<Part> {
    let label = |text: &str| part_of("Label", text, "");
    let button = |button: &PageButton, entry: Option<&Entry>| part_of("Button", &name_of(button, entry), "");
    let sign = &status.sign;
    let mut parts = vec![part_of("Group", &sign.title, ""), label(&sign.small), part_of("Heading", &sign.title, "")];
    parts.extend((!sign.line.is_empty()).then(|| label(&sign.line)));
    parts.push(label(&status.digits.large));
    parts.extend(status.digits.rows.iter().flat_map(|(name, value)| [label(name), label(value)]));
    parts.extend(status.bulbs.iter().map(|_| part_of("ProgressIndicator", words::BULBS, "")));
    parts.extend(status.note.iter().map(|note| label(note)));
    if let Some(Banner { text, next }) = &status.banner {
        parts.extend([part_of("Group", text, ""), label(text)]);
        parts.extend(next.iter().map(|next| part_of("Button", &next.label(), "")));
    }
    for card in &status.cards {
        parts.extend(["Group", "Heading"].map(|role| part_of(role, &card.heading, "")));
        match &card.body {
            Body::Text { paragraphs, .. } => parts.extend(paragraphs.iter().map(|text| label(text))),
            Body::Steps { rows, also, .. } => {
                parts.extend(rows.iter().map(|step| label(&format!("{}, {}", step.label, step.right))));
                parts.extend(also.iter().map(|text| label(text)));
            }
            Body::Checks { rows, .. } => {
                parts.extend(rows.iter().map(|(verdict, name)| label(&format!("{name}, {}", verdict.word()))));
            }
            Body::Entries { entries, below } => {
                for entry in entries {
                    parts.push(part_of("Group", &entry.title, &entry.said));
                    parts.extend([part_of("Heading", &entry.title, ""), label(&entry.said)]);
                    parts.extend(entry.details.iter().map(|text| label(text)));
                    parts.extend(entry.buttons.iter().map(|asks| button(asks, Some(entry))));
                }
                parts.extend(below.iter().map(|text| label(text)));
            }
            Body::Tickets(tickets) => {
                for ticket in tickets {
                    parts.push(part_of("Group", &ticket.title, &ticket.line));
                    parts.extend([label(&ticket.title), label(&ticket.line)]);
                }
            }
        }
        parts.extend(card.body.button().map(|asks| button(asks, None)));
    }
    if cfg!(feature = "demo") {
        parts.extend([part_of("Heading", words::trial::HEADING, ""), label(words::trial::TITLE)]);
        parts.extend(TRIAL_BUTTONS.map(|name| part_of("Button", name, "")));
    }
    parts
}

/// The line that a screen reader says by itself when it changes. It is the last part of the window.
fn told_by_itself(cx: &mut VisualTestContext) -> String {
    let [role, line, _] = read(cx).pop().expect("a part");
    assert_eq!(role, "Status");
    line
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

/// From 760 px at 100% on. In the test's font the words are wider than in the app's, and "Not connected" is the widest.
#[gpui_kit::test]
fn the_bar_says_whether_lazymkv_runs(cx: &mut TestAppContext) {
    start(cx);
    let states = ["copying", "not_running", "starting", "updating"];
    for (state, words) in states.into_iter().zip(["Running", "Not running", "Starting", "Not connected"]) {
        for (width, text_percent, is_there) in
            [(759.0, 100, false), (760.0, 100, true), (949.0, 125, false), (950.0, 125, true), (1920.0, 100, true)]
        {
            let (_, mut cx) = open_state(cx, (width, 700.0), text_percent, sample(state), |_| ());
            let at = format!("{state}, {width} px, text at {text_percent}%");
            assert_eq!(cx.debug_bounds("running").is_some(), is_there, "{at}");
            assert_eq!(sees(&mut cx, words), is_there, "{at}");
            if is_there {
                let [status, help] = [0, 1].map(|place| controls(&mut cx)[place].bounds());
                let running = part(&mut cx, "running");
                let bar = part(&mut cx, "bar");
                assert!(running.left() > status.right() && running.right() < help.left(), "{at}: {running:?}");
                assert!(running.top() >= bar.top() && running.bottom() <= bar.bottom(), "{at}: {running:?}");
                // To Help's face, which is 6 px inside its box.
                let before_help = f32::from(help.left() - running.right()) * 100.0 / text_percent as f32 + 6.0;
                assert!((before_help - 33.0).abs() <= 1.0, "{at}: {before_help}");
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
    cx.update(|window, cx| window.scroll(words::PAGE_HELP, ScrollDelta::Pixels(point(px(0.0), px(-30.0))), cx));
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
    assert!(shown(&mut cx).iter().any(|text| text.text() == LAST_TEXT));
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

/// The room that the window has left below what stands on the page, without the carpet, and how high the strip of
/// carpet is then, both in pixels at 100%. Below zero the page is longer than the window.
const CARPETS: [(f32, Option<f32>); 11] = [
    (300.0, Some(112.0)),
    (112.0, Some(112.0)),
    (80.0, Some(80.0)),
    (41.0, Some(41.0)),
    (39.0, None),
    (1.0, None),
    (0.0, None),
    (-1.0, Some(112.0)),
    (-20.0, Some(112.0)),
    (-100.0, Some(112.0)),
    (-112.0, Some(112.0)),
];

/// Where what stands on the page ends, without the carpet, while the page is at its top.
fn end_of_content(cx: &mut VisualTestContext) -> f32 {
    f32::from(part(cx, "main").bottom())
}

/// Checks the page from its top and then at its end, in a window of this size. `content` is its
/// [`end_of_content`], and `strip` how high its carpet has to be, in the window's pixels.
fn has_carpet(
    cx: &mut VisualTestContext,
    (width, height): (f32, f32),
    content: f32,
    strip: Option<f32>,
    at: &str,
) {
    let scrolls = content - height > 0.5;
    let check = |carpet: Option<Bounds<Pixels>>, bottom: f32| {
        assert_eq!(carpet.is_some(), strip.is_some(), "{at}: {carpet:?}");
        if let (Some(carpet), Some(strip)) = (carpet, strip) {
            assert!((f32::from(carpet.size.height) - strip).abs() <= 1.0, "{at}: {carpet:?}, not {strip} px high");
            assert!((f32::from(carpet.bottom()) - bottom).abs() <= 1.0, "{at}: {carpet:?} does not end at {bottom}");
            assert_eq!((carpet.left(), carpet.right()), (px(0.0), px(width)), "{at}");
        }
    };
    // At the bottom of the window, or right below what stands on a page that is longer than that.
    check(cx.debug_bounds("carpet"), if scrolls { content + strip.unwrap_or(0.0) } else { height });
    // The carpet makes no page scroll that fits without it.
    assert_eq!(cx.debug_bounds("thumb").is_some(), scrolls, "{at}: the scrollbar");
    press(cx, "end");
    // The last that is seen of a long page is the carpet's lower edge. A page that fits stays where it is.
    check(cx.debug_bounds("carpet"), height);
    let (end, expected) = (end_of_content(cx), if scrolls { height - strip.unwrap_or(0.0) } else { content });
    assert!((end - expected).abs() <= 1.0, "{at}: the content ends at {end}, not {expected}");
}

/// A page that is longer than the window ends with the carpet. In a window that has room left below the page it gets
/// that room. Where that is little it is lower, then it is gone.
#[gpui_kit::test]
fn the_carpet_never_makes_the_page_scroll(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in [(1280.0, 100), (640.0, 200)] {
        // The same whatever the window's height is.
        let content = end_of_content(&mut open(cx, width, 700.0, text_percent, look(None)));
        let factor = text_percent as f32 / 100.0;
        for (room, strip) in CARPETS {
            let height = content + room * factor;
            let mut cx = open(cx, width, height, text_percent, look(None));
            let at = format!("{width} px, text at {text_percent}%, {room} px of room");
            has_carpet(&mut cx, (width, height), content, strip.map(|strip| strip * factor), &at);
        }
    }
}

/// The carpet itself makes a long page longer. If that counted, the strip could come and go with each drawing.
#[gpui_kit::test]
fn the_carpet_stays_as_it_is_when_the_page_is_drawn_again(cx: &mut TestAppContext) {
    start(cx);
    let content = end_of_content(&mut open(cx, 1280.0, 700.0, 100, look(None)));
    // The room below the content, whether there is a strip, and whether the page scrolls. Half a pixel is one of the
    // screen here, which is what the rounding can add.
    for (room, strip, scrolls) in [
        (-1.0, true, true),
        (-0.5, false, false),
        (0.0, false, false),
        (0.5, false, false),
        (39.5, false, false),
        (40.0, true, false),
        (111.5, true, false),
        (112.5, true, false),
    ] {
        let mut cx = open(cx, 1280.0, content + room, 100, look(None));
        let parts = |cx: &mut VisualTestContext| ["carpet", "main", "thumb"].map(|part| cx.debug_bounds(part));
        // From its top and at its end.
        for key in ["home", "end"] {
            press(&mut cx, key);
            let first = parts(&mut cx);
            assert_eq!((first[0].is_some(), first[2].is_some()), (strip, scrolls), "{room} px of room, {key}");
            for _ in 0..5 {
                draw(&mut cx);
                assert_eq!(parts(&mut cx), first, "{room} px of room, {key}");
            }
        }
    }
}

/// The page, and how often it was drawn.
struct Counted(Entity<MainPage>, Rc<Cell<usize>>);

impl Render for Counted {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.1.set(self.1.get() + 1);
        div().size_full().child(self.0.clone())
    }
}

/// The strip's height comes from how high the content is, which is known only while the page is drawn. GPUI draws a new
/// window once while it opens it. The other tests draw at least once more before they look.
#[gpui_kit::test]
fn the_first_drawing_has_the_carpet_already(cx: &mut TestAppContext) {
    start(cx);
    let content = end_of_content(&mut open(cx, 1280.0, 700.0, 100, look(None)));
    for (room, strip) in [(-100.0, 112.0), (60.0, 60.0)] {
        let height = content + room;
        let drawn = Rc::new(Cell::new(0));
        let counts = drawn.clone();
        let window = cx.open_window(size(px(1280.0), px(height)), |window, cx| {
            let page = cx.new(|cx| MainPage::new(base(), |_| (), |_| (), |_| (), window, cx));
            Root::new(cx.new(|_| Counted(page, counts)), window, cx)
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let (main, carpet) = (part(&mut cx, "main"), part(&mut cx, "carpet"));
        let thumb = cx.debug_bounds("thumb");
        assert_eq!(drawn.get(), 1, "{room} px of room: how often the window was drawn");
        assert!((f32::from(main.bottom()) - content).abs() <= 1.0, "{room} px of room: {main:?}");
        assert!((f32::from(carpet.size.height) - strip).abs() <= 1.0, "{room} px of room: {carpet:?}");
        let bottom = content.max(height - strip) + strip;
        assert!((f32::from(carpet.bottom()) - bottom).abs() <= 1.0, "{room} px of room: {carpet:?}, not {bottom}");
        assert_eq!(thumb.is_some(), room < 0.0, "{room} px of room: the scrollbar");
    }
}

/// One window that is made lower step by step, from much room below the page to a page that is longer than the window,
/// and then higher again.
#[gpui_kit::test]
fn the_carpet_goes_by_the_windows_height(cx: &mut TestAppContext) {
    start(cx);
    let width = 1280.0;
    let mut cx = open(cx, width, 700.0, 100, look(None));
    let content = end_of_content(&mut cx);
    for (step, (room, strip)) in CARPETS.into_iter().chain(CARPETS.into_iter().rev()).enumerate() {
        let height = content + room;
        cx.simulate_resize(size(px(width), px(height)));
        draw(&mut cx);
        has_carpet(&mut cx, (width, height), content, strip, &format!("step {step}, {room} px of room"));
        press(&mut cx, "home");
    }
}

/// The page of Help is much shorter than that of the status.
#[gpui_kit::test]
fn the_page_of_help_has_the_carpet_too(cx: &mut TestAppContext) {
    start(cx);
    let width = 1280.0;
    let mut cx = open(cx, width, 700.0, 100, look(None));
    cx.update(|window, cx| window.click(words::PAGE_HELP, cx));
    draw(&mut cx);
    assert!(sees(&mut cx, words::HELP_TEXT));
    let content = end_of_content(&mut cx);
    for (room, strip) in [(200.0, Some(112.0)), (60.0, Some(60.0)), (20.0, None), (-20.0, Some(112.0))] {
        let height = content + room;
        cx.simulate_resize(size(px(width), px(height)));
        draw(&mut cx);
        has_carpet(&mut cx, (width, height), content, strip, &format!("{room} px of room"));
        press(&mut cx, "home");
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

/// The last text is below what is seen at first, and the focus never goes to it.
#[gpui_kit::test]
fn the_keyboard_scrolls_the_page(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 640.0, 480.0, 200, look(None));
    assert!(sees(&mut cx, words::PAGE_HELP) && !sees(&mut cx, LAST_TEXT));
    press(&mut cx, "end");
    assert!(!sees(&mut cx, words::PAGE_HELP));
    // The page's end is that of the carpet, which stands right below the content.
    let (main, carpet) = (part(&mut cx, "main"), part(&mut cx, "carpet"));
    assert!((f32::from(carpet.bottom()) - 480.0).abs() < 1.0, "{carpet:?}");
    assert!(f32::from(carpet.top() - main.bottom()).abs() < 1.0, "{main:?} and {carpet:?}");
    // A button that gets the focus comes back into view, all of it.
    press(&mut cx, "tab");
    let (bounds, bar) = (focused(&mut cx).bounds(), part(&mut cx, "bar"));
    assert!(bounds.top() > bar.bottom() - px(0.5) && bounds.bottom() < px(480.5), "{bounds:?} is out of view");
    for _ in 0..12 {
        press(&mut cx, "pagedown");
        if sees(&mut cx, LAST_TEXT) {
            break;
        }
    }
    assert!(sees(&mut cx, LAST_TEXT));
    press(&mut cx, "home");
    assert!(sees(&mut cx, words::PAGE_HELP));
}

#[gpui_kit::test]
fn a_screen_reader_gets_names_and_no_decoration(cx: &mut TestAppContext) {
    start(cx);
    let live = [part_of("Status", "", "")];
    let page = told(&base());
    let [first, pages, of_window] = told_of_bar(words::PAGE_STATUS, Some("Running"));
    let status = [&first[..], &pages, &of_window, &page, &live].concat();
    let [first, pages, of_window] = told_of_bar(words::PAGE_HELP, Some("Running"));
    let text = [part_of("Heading", words::PAGE_HELP, ""), part_of("Label", words::HELP_TEXT, "")];
    let help = [&first[..], &pages, &of_window, &text, &live].concat();
    // In a contrast theme the name is letters and no picture, and is still told as one.
    for look in [look(None), theme::contrast_look()] {
        let mut cx = open(cx, 1280.0, 700.0, 100, look);
        assert_eq!(read(&mut cx), status);
        press(&mut cx, "tab");
        press(&mut cx, "tab");
        press(&mut cx, "enter");
        assert_eq!(read(&mut cx), help);
    }
    // Where the pages' buttons have a row of their own, it comes after the bar.
    let mut cx = open(cx, 640.0, 700.0, 125, look(None));
    let [first, pages, of_window] = told_of_bar(words::PAGE_STATUS, None);
    assert_eq!(read(&mut cx), [&first[..], &of_window, &pages, &page, &live].concat());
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
    // Nor below a page that is longer than the window.
    let mut low = open(cx, 1280.0, 300.0, 100, theme::contrast_look());
    assert!(low.debug_bounds("thumb").is_some() && low.debug_bounds("carpet").is_none());
    assert!(sees(&mut plain, words::NAME));
    let mut decorated = open(cx, 1280.0, 2000.0, 100, look(None));
    assert!(decorated.debug_bounds("carpet").is_some());
    assert!(!sees(&mut decorated, words::NAME));
}

/// Without the carpet a page that is longer than the window ends with what stands on it, and below one that fits there
/// is only room.
#[gpui_kit::test]
fn a_page_in_a_contrast_theme_ends_with_its_content(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in [(1280.0, 100), (640.0, 200)] {
        let content = end_of_content(&mut open(cx, width, 700.0, text_percent, theme::contrast_look()));
        let factor = text_percent as f32 / 100.0;
        for (room, _) in CARPETS {
            let height = content + room * factor;
            let mut cx = open(cx, width, height, text_percent, theme::contrast_look());
            let at = format!("{width} px, text at {text_percent}%, {room} px of room");
            has_carpet(&mut cx, (width, height), content, None, &at);
        }
    }
}

/// What a screen reader knows the parts of the window by: the number that GPUI makes of a part's id and of the ids
/// around it, each with the part's role and name. Then the number of what has the focus.
fn known_by(cx: &mut VisualTestContext) -> (BTreeMap<String, String>, String) {
    let tree = tree(cx);
    let number = |node: &Value| node["accesskit_id"].as_str().expect("a part's number").to_owned();
    let parts = tree["nodes"].as_object().expect("the parts").values();
    let parts = parts.map(|node| (number(node), format!("{} {}", node["aria"]["role"], node["aria"]["label"])));
    let focus = tree["gpui_focus"].as_str().expect("something has the focus");
    (parts.collect(), number(&tree["nodes"][focus]))
}

/// Windows' theme can change while the window is open. If the parts of the page had other ids then, a screen reader
/// would be given a whole new page, and whoever uses it would lose their place.
#[gpui_kit::test]
fn a_change_of_the_theme_keeps_every_id(cx: &mut TestAppContext) {
    start(cx);
    let (page, mut cx) = open_state(cx, (640.0, 480.0), 100, sample("could_not_be_copied"), |_| ());
    let keeps_all = |cx: &mut VisualTestContext, at: &str| {
        let (before, focus) = known_by(cx);
        for (theme, look) in [("a contrast theme", theme::contrast_look()), ("the app's own look", look(None))] {
            cx.update(|_, cx| cx.set_global(Skin::new(look, 100)));
            let (now, focus_now) = known_by(cx);
            let gone: Vec<_> = before.iter().filter(|(id, part)| now.get(*id) != Some(*part)).collect();
            assert!(gone.is_empty(), "{at}, {theme}: a screen reader does not find these again: {gone:?}");
            assert_eq!(now.len(), before.len(), "{at}, {theme}");
            assert_eq!(focus_now, focus, "{at}, {theme}: what has the focus");
        }
    };
    go_to(&mut cx, "Try again, The Paper Lighthouse");
    keeps_all(&mut cx, "the status page");
    let button = focused(&mut cx);
    assert_eq!(button.label(), Some("Try again, The Paper Lighthouse"));
    assert!(is_in_page(&mut cx, button.bounds()), "{button:?}");
    // The page about a disc, whose sign gets the focus.
    let mut discs = lazymkv_app_model::review::samples::states().into_iter();
    let (_, disc) = discs.find(|(name, _)| *name == "which_movie").expect("the made-up state");
    page.update(&mut cx, |page, cx| page.show_review(Some(disc), cx));
    cx.update(|window, cx| page.update(cx, |page, cx| page.show_page(Page::Review, window, cx)));
    draw(&mut cx);
    keeps_all(&mut cx, "the page about a disc");
}

/// Every state at the widths where the page changes, and with the room that the smallest window has at 200%.
#[gpui_kit::test]
fn every_state_fits_every_width(cx: &mut TestAppContext) {
    start(cx);
    for (width, text_percent) in [(1280.0, 100), (980.0, 100), (979.0, 100), (640.0, 100), (639.0, 100), (640.0, 200)] {
        let (page, mut cx) = open_state(cx, (width, 700.0), text_percent, base(), |_| ());
        let factor = text_percent as f32 / 100.0;
        for (name, status) in samples() {
            let at = format!("{name}, {width} px, text at {text_percent}%");
            show(&mut cx, &page, status.clone());
            // The sign and the cards, each without its frame. A card's box for the tests is that of the focus ring.
            let frame = |bounds: Bounds<Pixels>, wide: f32| bounds.inset(px(wide * factor));
            let mut boxes = vec![(ElementId::from("the-sign"), frame(part(&mut cx, "sign"), 4.0 + 8.0 + 2.0))];
            let banner = status.banner.iter().map(|_| "banner");
            for id in banner.chain(status.cards.iter().map(|card| card.id)) {
                let bounds = part(&mut cx, id);
                let end = width - SCROLLBAR * factor;
                assert!(f32::from(bounds.right()) - 6.0 * factor <= end + 0.5, "{at}: {bounds:?} is under the thumb");
                boxes.push((ElementId::from(id), frame(bounds, 6.0 + 2.0)));
            }
            let mut elsewhere = 0;
            for text in shown(&mut cx) {
                let bounds = text.bounds();
                assert!(bounds.left() >= px(0.0) && bounds.right() <= px(width), "{at}: {text:?}");
                match boxes.iter().find(|(id, _)| text.path().contains(id)) {
                    Some((_, around)) => {
                        let slack = px(0.5); // GPUI rounds to whole pixels of the screen
                        let wide = bounds.left() >= around.left() - slack && bounds.right() <= around.right() + slack;
                        let high = bounds.top() >= around.top() - slack && bounds.bottom() <= around.bottom() + slack;
                        assert!(wide && high, "{at}: {text:?} is not inside {around:?}");
                    }
                    None => elsewhere += 1,
                }
            }
            // Status and Help, and what the bar says of the engine.
            let runs = usize::from(width / factor >= 760.0);
            assert_eq!(elsewhere, 2 + runs + TRIAL_TEXTS, "{at}");

            let controls = controls(&mut cx);
            assert_eq!(controls.len(), 2 + buttons_of(&status).len() + TRIAL_BUTTONS.len(), "{at}: {controls:?}");
            let mut parts: Vec<_> = controls.iter().map(ElementSnapshot::bounds).collect();
            for bounds in &parts {
                assert!(bounds.left() >= px(0.0) && bounds.right() <= px(width), "{at}: {bounds:?}");
                // The face, with the ring and the room around it, less what the rounding can take.
                let least = px(56.0 * factor - 1.0);
                assert!(bounds.size.height >= least && bounds.size.width >= least, "{at}: {bounds:?}");
            }
            parts.extend(window_buttons(&mut cx).iter().map(ElementSnapshot::bounds));
            parts.push(part(&mut cx, "name"));
            parts.extend(cx.debug_bounds("running"));
            for (index, part) in parts.iter().enumerate() {
                for other in &parts[index + 1..] {
                    assert!(!part.intersects(other), "{at}: {part:?} and {other:?}");
                }
            }
            // Nothing makes the page wider than the window.
            let main = part(&mut cx, "main");
            assert!(main.left() >= px(0.0) && main.right() <= px(width), "{at}: {main:?}");
        }
    }
}

/// The bar, the sign, its digits and its note, then the cards from the left, each with its buttons.
#[gpui_kit::test]
fn every_state_is_read_in_order(cx: &mut TestAppContext) {
    start(cx);
    let mut states = samples();
    // Two entries with equal buttons, which only their names tell apart.
    let equal = with_entries([("lighthouse", "The Paper Lighthouse"), ("kettles", "Seven Quiet Kettles")]);
    let names: Vec<String> = buttons_of(&equal).into_iter().map(|(name, _)| name).collect();
    assert!(names.contains(&"Try again, The Paper Lighthouse".to_owned()), "{names:?}");
    assert!(names.contains(&"Try again, Seven Quiet Kettles".to_owned()), "{names:?}");
    states.push(("equal buttons", equal));
    for (name, status) in states {
        let page = told(&status);
        let [first, pages, of_window] = told_of_bar(words::PAGE_STATUS, Some(status.running.words()));
        let live = [part_of("Status", "", "")];
        let expected = [&first[..], &pages, &of_window, &page, &live].concat();
        let (_, mut cx) = open_state(cx, (1280.0, 700.0), 100, status, |_| ());
        assert_eq!(read(&mut cx), expected, "{name}");
        for control in controls(&mut cx) {
            assert!(control.label().is_some_and(|label| !label.is_empty()), "{name}: {control:?}");
        }
    }
}

/// The state in which these entries wait, by their keys and titles, each with the same button.
fn with_entries<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> Status {
    let mut status = sample("waiting");
    let card = status.cards.iter_mut().find(|card| card.id == "waiting").expect("the card of what waits");
    let entry = |(key, title): (&str, &str)| Entry {
        key: key.to_owned(),
        title: title.to_owned(),
        said: words::LINE_NOT_COPIED.to_owned(),
        details: None,
        buttons: vec![PageButton {
            label: words::BUTTON_TRY_AGAIN,
            press: Press::TryAgain(key.to_owned()),
            main: true,
            waits: false,
        }],
        calls: true,
    };
    card.body = Body::Entries { entries: entries.into_iter().map(entry).collect(), below: None };
    status
}

/// In the smallest window at 200%, where every button is out of view at some time.
#[gpui_kit::test]
fn the_keyboard_reaches_every_button_of_every_state(cx: &mut TestAppContext) {
    start(cx);
    for (name, status) in samples() {
        // One that waits for an answer takes no press, and the keyboard goes past it.
        let buttons: Vec<_> = buttons_of(&status).into_iter().filter(|(_, button)| !button.waits).collect();
        let pressed = Rc::new(RefCell::new(Vec::new()));
        let hears = pressed.clone();
        let (_, mut cx) =
            open_state(cx, (640.0, 480.0), 200, status, move |press| hears.borrow_mut().push(press));
        let bar = part(&mut cx, "bar");
        let pages = [words::PAGE_STATUS, words::PAGE_HELP];
        let own = buttons.iter().map(|(name, _)| name.as_str());
        for expected in pages.into_iter().chain(own).chain(TRIAL_BUTTONS).chain(pages) {
            press(&mut cx, "tab");
            let control = focused(&mut cx);
            assert_eq!(control.label(), Some(expected), "{name}");
            let bounds = control.bounds();
            let in_view = bounds.top() >= bar.bottom() - px(0.5) && bounds.bottom() <= px(480.5);
            assert!(in_view, "{name}: {control:?} is out of view");
            if let Some((_, button)) = buttons.iter().find(|(label, _)| label == expected) {
                press(&mut cx, "enter");
                press(&mut cx, "space");
                assert_eq!(pressed.take(), [button.press.clone(), button.press.clone()], "{name}: {expected}");
            }
        }
        assert!(pressed.borrow().is_empty(), "{name}");
    }
}

#[gpui_kit::test]
fn the_focus_stays_with_its_job(cx: &mut TestAppContext) {
    start(cx);
    let (kettles, harbour) = (("kettles", "Seven Quiet Kettles"), ("harbour", "Winter at Tin Harbour"));
    let pressed = Rc::new(RefCell::new(Vec::new()));
    let hears = pressed.clone();
    let hear = move |press| hears.borrow_mut().push(press);
    let (page, mut cx) = open_state(cx, (1280.0, 900.0), 100, with_entries([kettles, harbour]), hear);
    let on_harbour = "Try again, Winter at Tin Harbour";
    go_to(&mut cx, on_harbour);
    // The entry above it goes, comes back, and the two change their places.
    for entries in [vec![harbour], vec![kettles, harbour], vec![harbour, kettles]] {
        show(&mut cx, &page, with_entries(entries));
        assert_eq!(focused_label(&mut cx).as_deref(), Some(on_harbour));
    }
    press(&mut cx, "enter");
    assert_eq!(*pressed.borrow(), [Press::TryAgain("harbour".into())]);
}

/// The name of the button that has the focus.
fn focused_label(cx: &mut VisualTestContext) -> Option<String> {
    let focused = controls(cx).into_iter().find(|control| control.focused() == Some(true))?;
    focused.label().map(str::to_owned)
}

/// Presses the Tab key until the button with this name has the focus.
fn go_to(cx: &mut VisualTestContext, name: &str) {
    go_by(cx, "tab", name);
}

fn go_by(cx: &mut VisualTestContext, key: &str, name: &str) {
    for _ in 0..50 {
        if focused_label(cx).as_deref() == Some(name) {
            return;
        }
        press(cx, key);
    }
    panic!("the keyboard does not come to {name}");
}

#[gpui_kit::test]
fn a_button_that_goes_leaves_the_focus_in_its_card(cx: &mut TestAppContext) {
    start(cx);
    let (page, mut cx) = open_state(cx, (1280.0, 900.0), 100, sample("copying"), |_| ());
    go_to(&mut cx, words::BUTTON_STOP);
    show(&mut cx, &page, sample("disc_out"));
    assert_eq!(has_focus(&mut cx), part_of("Group", "The Paper Lighthouse", ""));
    press(&mut cx, "tab");
    assert_eq!(focused_label(&mut cx).as_deref(), Some("Answer, Seven Quiet Kettles"));
    // Its entry goes too, and the card is there with a text in it.
    show(&mut cx, &page, sample("no_disc"));
    assert_eq!(has_focus(&mut cx), part_of("Group", "Waiting for you", ""));
    // The next page has no cards at all.
    show(&mut cx, &page, sample("starting"));
    assert_eq!(has_focus(&mut cx), part_of("Group", "lazymkv is starting", ""));
}

/// The app's own look, but with a focus ring in a color that nothing else on the page has.
fn with_marked_ring() -> Look {
    let mut marked = look(None);
    marked.palette.ring = Rgb(1, 2, 3);
    marked
}

/// Whether anything has the focus ring, in a page `with_marked_ring`.
fn has_ring(cx: &mut VisualTestContext) -> bool {
    let ring = hsla(Rgb(1, 2, 3));
    cx.update(|window, _| window.painted_quads().iter().any(|quad| quad.border_color == ring))
}

/// Presses the button with this name with the mouse.
fn click(cx: &mut VisualTestContext, name: &str) {
    let button = controls(cx).into_iter().find(|control| control.label() == Some(name));
    let middle = button.unwrap_or_else(|| panic!("no button {name}")).bounds().center();
    move_mouse(cx, middle);
    cx.update(|window, cx| window.pointer_down(middle, MouseButton::Left, cx));
    cx.update(|window, cx| window.pointer_up(middle, MouseButton::Left, cx));
    draw(cx);
}

/// A press of the mouse gives a button the focus too. When the button goes, a card or the sign has it, and a ring
/// around that would tell a user of the mouse nothing.
#[gpui_kit::test]
fn a_card_has_the_ring_only_after_a_key(cx: &mut TestAppContext) {
    start(cx);
    for (before, button, after, has) in [
        ("copying", words::BUTTON_STOP, "disc_out", "The Paper Lighthouse"),
        ("not_running", words::BUTTON_START, "starting", "lazymkv is starting"),
    ] {
        for by_keyboard in [false, true] {
            let at = format!("{before}, by keyboard: {by_keyboard}");
            // High enough that no button is below its edge.
            let skin = Skin::new(with_marked_ring(), 100);
            let (page, mut cx) = open_at(cx, (1280.0, 2000.0), skin, sample(before), |_| (), |page, _| page.into());
            if by_keyboard {
                go_to(&mut cx, button);
                press(&mut cx, "enter");
            } else {
                click(&mut cx, button);
            }
            assert_eq!(focused_label(&mut cx).as_deref(), Some(button), "{at}");
            assert_eq!(has_ring(&mut cx), by_keyboard, "{at}");
            show(&mut cx, &page, sample(after));
            assert_eq!(has_focus(&mut cx), part_of("Group", has, ""), "{at}");
            assert_eq!(has_ring(&mut cx), by_keyboard, "{at}");
        }
    }
}

/// Whoever clicks on a message has to see what it was about.
#[gpui_kit::test]
fn what_the_page_led_to_has_the_ring_until_the_focus_moves_on(cx: &mut TestAppContext) {
    start(cx);
    let status = with_entries([("kettles", "Seven Quiet Kettles"), ("harbour", "Winter at Tin Harbour")]);
    // High enough that nothing is below its edge.
    let skin = Skin::new(with_marked_ring(), 100);
    let (page, mut cx) = open_at(cx, (1280.0, 2000.0), skin, status, |_| (), |page, _| page.into());
    // An entry and a ticket, each time after the mouse was used.
    for (key, title) in [("harbour", "Winter at Tin Harbour"), ("station", "Marmalade Station")] {
        click(&mut cx, words::PAGE_HELP);
        assert!(!has_ring(&mut cx), "{key}");
        cx.update(|window, cx| page.update(cx, |page, cx| page.lead_to(key, window, cx)));
        draw(&mut cx);
        let [role, name, _] = has_focus(&mut cx);
        assert_eq!((role.as_str(), name.as_str()), ("Group", title));
        assert!(has_ring(&mut cx), "{key}");
        move_mouse(&mut cx, point(px(1.0), px(1.0)));
        draw(&mut cx);
        assert!(has_ring(&mut cx), "{key}");
        click(&mut cx, words::PAGE_STATUS);
        assert_eq!(focused_label(&mut cx).as_deref(), Some(words::PAGE_STATUS), "{key}");
        assert!(!has_ring(&mut cx), "{key}");
    }
}

/// The entry that a message led to had the ring once. It gets the focus back when its button goes, but the mouse was
/// used since then.
#[gpui_kit::test]
fn an_entry_that_was_led_to_has_no_ring_after_a_click_on_its_button(cx: &mut TestAppContext) {
    start(cx);
    let title = "Seven Quiet Kettles";
    let status = with_entries([("kettles", title)]);
    let mut without_button = status.clone();
    for card in &mut without_button.cards {
        if let Body::Entries { entries, .. } = &mut card.body {
            entries[0].buttons.clear();
        }
    }
    // High enough that nothing is below its edge.
    let skin = Skin::new(with_marked_ring(), 100);
    let (page, mut cx) = open_at(cx, (1280.0, 2000.0), skin, status, |_| (), |page, _| page.into());
    cx.update(|window, cx| page.update(cx, |page, cx| page.lead_to("kettles", window, cx)));
    draw(&mut cx);
    let entry = has_focus(&mut cx);
    assert_eq!(entry[..2], ["Group", title]);
    assert!(has_ring(&mut cx));
    let button = "Try again, Seven Quiet Kettles";
    click(&mut cx, button);
    assert_eq!(focused_label(&mut cx).as_deref(), Some(button));
    assert!(!has_ring(&mut cx));
    show(&mut cx, &page, without_button);
    assert_eq!(has_focus(&mut cx), entry);
    assert!(!has_ring(&mut cx));
}

/// GPUI draws the window again when the page says that it has changed.
#[gpui_kit::test]
fn nothing_is_drawn_for_an_equal_status(cx: &mut TestAppContext) {
    start(cx);
    let (page, mut cx) = open_state(cx, (1280.0, 700.0), 100, sample("copying"), |_| ());
    let changes = Rc::new(Cell::new(0));
    let counts = changes.clone();
    cx.update(|_, cx| cx.observe(&page, move |_, _| counts.set(counts.get() + 1)).detach());
    for (status, expected) in [("copying", 0), ("copying_goes_on", 1), ("copying_goes_on", 1), ("copying", 2)] {
        page.update(&mut cx, |page, cx| page.show_status(sample(status), cx));
        cx.run_until_parked();
        assert_eq!(changes.get(), expected, "{status}");
    }
}

#[gpui_kit::test]
fn a_zoom_keeps_the_focus_in_view(cx: &mut TestAppContext) {
    start(cx);
    // Help is in the bar while the page is scrolled down, and then in the second row, above what is seen.
    let mut on_help = open(cx, 700.0, 400.0, 100, look(None));
    press(&mut on_help, "tab");
    press(&mut on_help, "tab");
    press(&mut on_help, "end");
    for _ in 0..4 {
        press(&mut on_help, "ctrl-+");
        assert!(on_help.debug_bounds("second-row").is_some());
        let help = focused(&mut on_help);
        assert_eq!(help.label(), Some(words::PAGE_HELP));
        assert!(is_in_page(&mut on_help, help.bounds()), "{help:?}");
    }
    // A button far down, which larger text moves out of view, and smaller text again.
    let (_, mut cx) = open_state(cx, (640.0, 360.0), 100, sample("could_not_be_copied"), |_| ());
    let name = "Try again, The Paper Lighthouse";
    go_to(&mut cx, name);
    for key in ["ctrl-+", "ctrl-+", "ctrl-+", "ctrl--", "ctrl--", "ctrl--"] {
        press(&mut cx, key);
        let button = focused(&mut cx);
        assert_eq!(button.label(), Some(name), "{key}");
        assert!(is_in_page(&mut cx, button.bounds()), "{key}: {button:?}");
    }
    // Whoever scrolled away from it wants to see something else. The larger text also gives the page its second row.
    press(&mut cx, "home");
    press(&mut cx, "ctrl-+");
    assert!(cx.debug_bounds("second-row").is_some());
    let button = focused(&mut cx).bounds();
    assert!(!is_in_page(&mut cx, button), "{button:?}");
    assert!(is_at_the_top(&mut cx));
}

/// Whether the page is shown from its top. It begins with the second row where there is one.
fn is_at_the_top(cx: &mut VisualTestContext) -> bool {
    let first = if cx.debug_bounds("second-row").is_some() { "second-row" } else { "main" };
    let below_the_bar = part(cx, first).top() - part(cx, "page").top();
    f32::from(below_the_bar).abs() <= 0.5
}

/// The state in which twelve entries wait, but for those with these numbers.
fn twelve_without(gone: &[u32]) -> Status {
    let left = (1..=12).filter(|number| !gone.contains(number));
    let entries = left.map(|number| (format!("job {number}"), format!("Marmalade Station {number}")));
    let entries: Vec<_> = entries.collect();
    with_entries(entries.iter().map(|(key, title)| (key.as_str(), title.as_str())))
}

/// Whoever goes through a long list, by keyboard or with the mouse, stays where they are when an entry is done with.
#[gpui_kit::test]
fn the_page_does_not_jump_when_an_entry_goes(cx: &mut TestAppContext) {
    start(cx);
    for by_mouse in [false, true] {
        let (page, mut cx) = open_state(cx, (1280.0, 700.0), 100, twelve_without(&[]), |_| ());
        let button = "Try again, Marmalade Station 8";
        go_to(&mut cx, button);
        if by_mouse {
            click(&mut cx, button);
        }
        assert_eq!(focused_label(&mut cx).as_deref(), Some(button));
        assert!(!is_at_the_top(&mut cx));
        let before = part(&mut cx, "main").top();
        show(&mut cx, &page, twelve_without(&[8]));
        draw(&mut cx);
        let after = part(&mut cx, "main").top();
        assert!(f32::from(after - before).abs() <= 1.0, "by mouse: {by_mouse}, {before:?}, then {after:?}");
        assert_eq!(has_focus(&mut cx), part_of("Group", "Marmalade Station 9", words::LINE_NOT_COPIED));
        press(&mut cx, "tab");
        assert_eq!(focused_label(&mut cx).as_deref(), Some("Try again, Marmalade Station 9"));
    }
}

#[gpui_kit::test]
fn lead_to_shows_the_job(cx: &mut TestAppContext) {
    start(cx);
    let (page, mut cx) = open_state(cx, (1280.0, 700.0), 100, twelve_without(&[]), |_| ());
    let lead_to = |cx: &mut VisualTestContext, key: &str| {
        cx.update(|window, cx| page.update(cx, |page, cx| page.lead_to(key, window, cx)));
        draw(cx);
        draw(cx);
    };
    let title = |cx: &mut VisualTestContext, title: &str| {
        let texts = shown(cx);
        texts.iter().find(|text| text.text() == title).unwrap_or_else(|| panic!("no {title}")).bounds()
    };
    let below = title(&mut cx, "Marmalade Station 11");
    assert!(!is_in_page(&mut cx, below));
    lead_to(&mut cx, "job 11");
    assert_eq!(has_focus(&mut cx), part_of("Group", "Marmalade Station 11", words::LINE_NOT_COPIED));
    let there = title(&mut cx, "Marmalade Station 11");
    assert!(is_in_page(&mut cx, there), "{there:?}");
    press(&mut cx, "tab");
    assert_eq!(focused_label(&mut cx).as_deref(), Some("Try again, Marmalade Station 11"));

    // A job that is filed, from the page of Help.
    press(&mut cx, "home");
    cx.update(|window, cx| window.click(words::PAGE_HELP, cx));
    draw(&mut cx);
    assert!(sees(&mut cx, words::HELP_TEXT));
    lead_to(&mut cx, "station");
    assert_eq!(has_focus(&mut cx), part_of("Group", "Marmalade Station", LAST_TEXT));
    let there = title(&mut cx, "Marmalade Station");
    assert!(is_in_page(&mut cx, there), "{there:?}");

    // A job that is gone.
    press(&mut cx, "end");
    assert!(!is_at_the_top(&mut cx));
    lead_to(&mut cx, "job 99");
    assert!(is_at_the_top(&mut cx));
}

/// As for the click on a message that comes while there is no window.
#[gpui_kit::test]
async fn a_window_that_was_just_made_leads_to_a_job(cx: &mut TestAppContext) {
    start(cx);
    let opened = cx.update(|cx| open_window(twelve_without(&[]), |_| (), |_| (), |_| (), cx)).await;
    let (window, page) = opened.expect("the window opens");
    let mut cx = VisualTestContext::from_window(window, cx);
    cx.update(|window, cx| page.update(cx, |page, cx| page.lead_to("job 11", window, cx)));
    draw(&mut cx);
    draw(&mut cx);
    let title = "Marmalade Station 11";
    assert_eq!(has_focus(&mut cx), part_of("Group", title, words::LINE_NOT_COPIED));
    let there = shown(&mut cx).iter().find(|text| text.text() == title).expect("its title").bounds();
    assert!(is_in_page(&mut cx, there), "{there:?}");
}

#[gpui_kit::test]
fn a_state_is_announced_without_its_share(cx: &mut TestAppContext) {
    start(cx);
    let (page, mut cx) = open_state(cx, (1280.0, 700.0), 100, sample("looking"), |_| ());
    // Whoever opens the window reads the page.
    assert_eq!(told_by_itself(&mut cx), "");
    // A disc has waited all along, and the first page of a connection does not tell of it (SP-E74).
    show(&mut cx, &page, sample("copying"));
    let line = told_by_itself(&mut cx);
    assert_eq!(line, "The Paper Lighthouse: Copying from the disc");
    show(&mut cx, &page, sample("copying_goes_on"));
    assert_eq!(told_by_itself(&mut cx), line);
    // Also on the page of Help.
    cx.update(|window, cx| window.click(words::PAGE_HELP, cx));
    show(&mut cx, &page, sample("disc_out"));
    assert_eq!(told_by_itself(&mut cx), "The Paper Lighthouse: The disc is out");
}

/// What happened to the disc whose page was left (RP-R17).
#[gpui_kit::test]
fn the_banner_is_above_the_cards_and_is_said_once(cx: &mut TestAppContext) {
    start(cx);
    let (before, after, Banner { text, .. }) = thanked();
    for width in [1280.0, 640.0] {
        let (page, mut cx) = open_state(cx, (width, 900.0), 100, before.clone(), |_| ());
        assert!(!sees(&mut cx, &text));
        show(&mut cx, &page, after.clone());
        assert!(sees(&mut cx, &text), "{width} px");
        let [sign, line] = ["sign", "banner"].map(|name| part(&mut cx, name));
        assert!(line.top() >= sign.bottom(), "{width} px: {sign:?} and {line:?}");
        assert!(!after.cards.is_empty());
        for card in &after.cards {
            let bounds = part(&mut cx, card.id);
            assert!(bounds.top() >= line.bottom(), "{width} px, {}: {line:?} and {bounds:?}", card.id);
        }
        assert_eq!(told_by_itself(&mut cx), text);
        // The line stays while the sign goes on to something else, and is not said with that.
        let mut goes_on = sample("disc_out");
        goes_on.banner = after.banner.clone();
        let sign = goes_on.said.clone();
        show(&mut cx, &page, goes_on);
        assert!(sees(&mut cx, &text), "{width} px");
        let said = told_by_itself(&mut cx);
        assert!(said.contains(&sign) && !said.contains(&text), "{said}");
    }
}

#[gpui_kit::test]
fn its_button_opens_the_next_disc(cx: &mut TestAppContext) {
    start(cx);
    let (before, after, Banner { text, next }) = thanked();
    let next = next.expect("another disc waits");
    let pressed = Rc::new(RefCell::new(Vec::new()));
    let hears = pressed.clone();
    let hear = move |press| hears.borrow_mut().push(press);
    let (page, mut cx) = open_state(cx, (1280.0, 900.0), 100, after.clone(), hear);
    // It is the first thing below the bar that the keyboard comes to.
    for _ in 0..3 {
        press(&mut cx, "tab");
    }
    assert_eq!(focused_label(&mut cx), Some(next.label()));
    press(&mut cx, "enter");
    press(&mut cx, "space");
    click(&mut cx, &next.label());
    assert_eq!(pressed.take(), vec![Press::Answer(next.job); 3]);
    // Somebody answers that disc in another place, and then the line goes.
    let mut alone = after;
    alone.banner = Some(Banner { text: text.clone(), next: None });
    show(&mut cx, &page, alone);
    assert_eq!(has_focus(&mut cx), part_of("Group", &text, ""));
    let sign = before.sign.title.clone();
    show(&mut cx, &page, before);
    assert_eq!(has_focus(&mut cx), part_of("Group", &sign, ""));
}

/// As the button in the card below does, which can be out of view.
#[gpui_kit::test]
fn its_button_says_that_its_press_waits(cx: &mut TestAppContext) {
    start(cx);
    let (_, after, _) = thanked();
    let pressed = Rc::new(RefCell::new(0));
    let counts = pressed.clone();
    let (page, mut cx) = open_state(cx, (1280.0, 900.0), 100, after.clone(), move |_| *counts.borrow_mut() += 1);
    for _ in 0..3 {
        press(&mut cx, "tab");
    }
    press(&mut cx, "enter");
    assert_eq!(pressed.take(), 1);
    let mut waits = after.clone();
    waits.banner.as_mut().and_then(|banner| banner.next.as_mut()).expect("another disc waits").waits = true;
    show(&mut cx, &page, waits);
    // It keeps the focus and takes no press.
    let button = focused(&mut cx);
    assert_eq!((button.label(), button.disabled()), (Some(words::BUTTON_ONE_MOMENT), Some(true)));
    press(&mut cx, "enter");
    press(&mut cx, "space");
    click(&mut cx, words::BUTTON_ONE_MOMENT);
    assert_eq!(pressed.take(), 0);
    // The text window is there, and the button is what it was.
    show(&mut cx, &page, after);
    assert_ne!(focused(&mut cx).disabled(), Some(true));
    press(&mut cx, "enter");
    assert_eq!(pressed.take(), 1);
}

/// The window says that Help is shown now, and the session leaves the line out from then on.
#[gpui_kit::test]
fn help_opened_from_the_bar_takes_the_banner_away(cx: &mut TestAppContext) {
    start(cx);
    cx.set_global(Skin::new(look(None), 100));
    let (before, after, Banner { text, .. }) = thanked();
    let told = Rc::new(RefCell::new(Vec::new()));
    let hears = told.clone();
    let mut made = None;
    let window = cx.open_window(size(px(1280.0), px(900.0)), |window, cx| {
        let on_page = move |page| hears.borrow_mut().push(page);
        let page = cx.new(|cx| MainPage::new(after, |_| (), |_| (), on_page, window, cx));
        made = Some(page.clone());
        Root::new(page, window, cx)
    });
    let page = made.expect("the window has the page");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    draw(&mut cx);
    assert!(sees(&mut cx, &text));
    click(&mut cx, words::PAGE_HELP);
    assert!(!sees(&mut cx, &text) && sees(&mut cx, words::HELP_TEXT));
    assert_eq!(*told.borrow(), [Page::Help]);
    show(&mut cx, &page, before);
    click(&mut cx, words::PAGE_STATUS);
    assert_eq!(*told.borrow(), [Page::Help, Page::Status]);
    assert!(cx.debug_bounds("banner").is_none() && !sees(&mut cx, &text));
    // Nobody pressed anything on it, and it is not said as something new.
    assert_eq!(told_by_itself(&mut cx), "");
}

/// SP-E74: what comes into "Waiting for you" while the sign goes on with its disc.
#[gpui_kit::test]
fn an_entry_that_comes_is_announced(cx: &mut TestAppContext) {
    start(cx);
    let lighthouse = ("lighthouse", "The Paper Lighthouse");
    let before = with_entries([lighthouse]);
    let after = with_entries([lighthouse, ("kettles", "Seven Quiet Kettles")]);
    let (page, mut cx) = open_state(cx, (1280.0, 700.0), 100, before.clone(), |_| ());
    show(&mut cx, &page, after.clone());
    assert_eq!(told_by_itself(&mut cx), "Seven Quiet Kettles: Waiting for you");
    // The line stays when the entry goes. A screen reader hears it once more only when it changes.
    show(&mut cx, &page, before);
    assert_eq!(told_by_itself(&mut cx), "Seven Quiet Kettles: Waiting for you");
    show(&mut cx, &page, after);
    assert_eq!(told_by_itself(&mut cx), "Seven Quiet Kettles: Waiting for you ");
}

/// The engine can say two things before the window draws once: that a check has ended, and that a disc has a question.
/// GPUI draws a test's window at the end of an update that changed the page, so both come in one.
#[gpui_kit::test]
fn two_messages_before_a_drawing_are_both_said(cx: &mut TestAppContext) {
    start(cx);
    let lighthouse = ("lighthouse", "The Paper Lighthouse");
    let before = with_entries([lighthouse]);
    let mut checked = before.clone();
    checked.checked.times += 1;
    let mut asks = with_entries([lighthouse, ("kettles", "Seven Quiet Kettles")]);
    asks.checked = checked.checked;
    let (page, mut cx) = open_state(cx, (1280.0, 700.0), 100, before, |_| ());
    page.update(&mut cx, |page, cx| {
        page.show_status(checked, cx);
        page.show_status(asks, cx);
    });
    draw(&mut cx);
    assert_eq!(told_by_itself(&mut cx), "Seven Quiet Kettles: Waiting for you. Last check: OK");
}

/// While lazymkv does not run, the name and the line below "Status" are as grey as the tubes of the sign.
#[gpui_kit::test]
fn the_lights_go_out_with_the_sign(cx: &mut TestAppContext) {
    start(cx);
    let mut marked = look(None);
    marked.palette.pink = Rgb(1, 2, 3); // nothing else on the page has this color
    let skin = Skin::new(marked, 100);
    let (page, mut cx) = open_at(cx, (1280.0, 700.0), skin, base(), |_| (), |page, _| page.into());
    let pink = |cx: &mut VisualTestContext| {
        let pink = hsla(Rgb(1, 2, 3));
        cx.update(|window, _| window.painted_quads().iter().filter(|quad| quad.border_color == pink).count())
    };
    assert!(pink(&mut cx) > 0);
    show(&mut cx, &page, sample("not_running"));
    assert_eq!(pink(&mut cx), 0);
    show(&mut cx, &page, base());
    assert!(pink(&mut cx) > 0);
}

/// Every button of the trial's card but the two that change the page asks the app for what is on it.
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

#[cfg(feature = "demo")]
#[gpui_kit::test]
fn next_state_goes_through_all_of_them(cx: &mut TestAppContext) {
    start(cx);
    let states = samples();
    let (_, first) = states[0].clone();
    let (_, mut cx) = open_state(cx, (1280.0, 700.0), 100, first, |_| ());
    go_to(&mut cx, words::trial::NEXT_STATE);
    let is_shown = |cx: &mut VisualTestContext, name: &str, status: &Status| {
        let (parts, page) = (read(cx), told(status));
        assert!(parts.windows(page.len()).any(|parts| parts == page), "{name}: {parts:?}");
    };
    for (name, status) in states.iter().skip(1) {
        press(&mut cx, "enter");
        is_shown(&mut cx, name, status);
        assert_eq!(focused_label(&mut cx).as_deref(), Some(words::trial::NEXT_STATE), "{name}");
    }
    // The page about a disc is next. Its sign gets the focus, or the safe button of a second question, and the card is
    // the last part of the page: backwards the keyboard comes to it over the bar.
    for (name, disc) in lazymkv_app_model::review::samples::states() {
        press(&mut cx, "enter");
        let parts = read(&mut cx);
        assert!(parts.contains(&part_of("Group", &disc.reads, "")), "{name}: {parts:?}");
        go_by(&mut cx, "shift-tab", words::trial::NEXT_STATE);
    }
    // After the last one the first comes again.
    press(&mut cx, "enter");
    is_shown(&mut cx, states[0].0, &states[0].1);
}

/// "Change every second" starts a made-up copy and stops it.
#[cfg(feature = "demo")]
#[gpui_kit::test]
fn the_trials_copy_goes_on_once_a_second(cx: &mut TestAppContext) {
    start(cx);
    let mut cx = open(cx, 1280.0, 700.0, 100, look(None));
    let wait = |cx: &mut VisualTestContext, seconds: u64| {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(seconds));
        cx.run_until_parked();
        draw(cx);
    };
    let says = |cx: &mut VisualTestContext, digits: &str| shown(cx).iter().any(|text| text.text() == digits);
    go_to(&mut cx, words::trial::CHANGE);
    wait(&mut cx, 3);
    assert!(!says(&mut cx, "0%"));
    press(&mut cx, "enter");
    for digits in ["0%", "1%", "2%"] {
        wait(&mut cx, 1);
        assert!(says(&mut cx, digits), "{digits}");
    }
    press(&mut cx, "enter");
    wait(&mut cx, 3);
    assert!(says(&mut cx, "2%"));
    // The next made-up state ends it too.
    press(&mut cx, "enter");
    wait(&mut cx, 1);
    assert!(says(&mut cx, "3%"));
    go_to(&mut cx, words::trial::NEXT_STATE);
    press(&mut cx, "enter");
    wait(&mut cx, 3);
    assert!(says(&mut cx, "Ready"));
}
