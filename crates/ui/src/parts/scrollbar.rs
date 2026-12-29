//! The bar at the right of a page that is longer than the window.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, Div, Hitbox, HitboxBehavior, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, RenderOnce, ScrollHandle, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, container_query, div, point, px,
};
use lazymkv_app_model::colors::{Look, Rgb};
use lazymkv_app_model::layout::Track;

use crate::skin::{Skin, color, rem};

/// How wide the scrollbar's place is, in pixels at 100%. The mouse can press the thumb on all of it. What is on the
/// page ends before it.
pub const SCROLLBAR: f32 = 24.0;

/// How wide the thumb looks, in pixels at 100%.
const THUMB: f32 = 8.0;

/// What an arrow key scrolls by, in pixels at 100%. The thumb is never shorter.
const LINE: f32 = 48.0;

/// Where in the thumb the mouse took hold of it, counted from its upper end, for as long as it is dragged.
type Held = Rc<Cell<Option<f32>>>;

/// The scrollbar of what `scroll` scrolls, for the mouse alone. The page's keys scroll without it, so the Tab key does
/// not stop here, and a screen reader, which is given the whole page, is not told of it. It is at the right edge of the
/// element around it, which must be `relative` and as high as what scrolls. It must come after what scrolls, which
/// knows only once it is laid out how long it is.
#[derive(IntoElement)]
pub struct Scrollbar {
    scroll: ScrollHandle,
    skin: Skin,
}

impl Scrollbar {
    /// The scrollbar of what this handle scrolls.
    pub fn new(scroll: &ScrollHandle, skin: &Skin) -> Scrollbar {
        Scrollbar { scroll: scroll.clone(), skin: *skin }
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Scrollbar { scroll, skin } = self;
        // It must outlast this drawing, since each move of the mouse makes a new one.
        let held: Held = window.use_keyed_state("scrollbar-held", cx, |_, _| Held::default()).read(cx).clone();
        let bar = container_query(move |room, window, _| {
            let line = rem(LINE).to_pixels(window.rem_size());
            let track = Track::new(room.height.into(), scroll.max_offset().y.into(), line.into());
            div().size_full().children(track.map(|track| shown(track, scroll, held, &skin)))
        });
        div().absolute().top_0().bottom_0().right_0().w(rem(SCROLLBAR)).child(bar)
    }
}

/// The track, which nobody sees, with the thumb on it. The mouse wheel goes through both to the page behind them.
fn shown(track: Track, scroll: ScrollHandle, held: Held, skin: &Skin) -> Stateful<Div> {
    let [rest, hover, pressed] = colors(&skin.look);
    let line = div()
        .id("line")
        .debug_selector(|| "thumb-line".into())
        .w(rem(THUMB))
        .h_full()
        .rounded(rem(THUMB / 2.0))
        .bg(color(rest))
        .when(skin.mouse_here, |line| {
            line.group_hover("thumb", |style| style.bg(color(hover)))
                .group_active("thumb", |style| style.bg(color(pressed)))
        });
    let thumb = div()
        .id("thumb")
        .group("thumb")
        .debug_selector(|| "thumb".into())
        .absolute()
        .left_0()
        .right_0()
        .top(px(track.top(scrolled(&scroll))))
        .h(px(track.thumb()))
        .flex()
        .justify_center()
        .child(line);
    let mouse = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, place, window, _| hear(track, bounds, place, scroll, held, window),
    );
    div()
        .id("scrollbar")
        .block_mouse_except_scroll()
        .relative()
        .size_full()
        .child(thumb)
        .child(mouse.absolute().inset_0())
}

/// The thumb's colors at rest, under the mouse and while it is dragged. Each is told from the page's ground.
fn colors(look: &Look) -> [Rgb; 3] {
    let palette = &look.palette;
    if look.decorated {
        [palette.tube_off, palette.dusk, palette.text]
    } else {
        [palette.text, palette.teal, palette.teal]
    }
}

/// How far the page is scrolled. GPUI counts it as how far the page has gone up, which is below zero.
fn scrolled(scroll: &ScrollHandle) -> f32 {
    -f32::from(scroll.offset().y)
}

/// Takes the mouse on the track at `bounds`, of which `place` is what GPUI knows of the mouse there. A press on the
/// thumb holds it, and one beside it scrolls towards the mouse. A held thumb goes with the mouse wherever that goes.
fn hear(track: Track, bounds: Bounds<Pixels>, place: Hitbox, scroll: ScrollHandle, held: Held, window: &mut Window) {
    let on_track = move |mouse: Pixels| f32::from(mouse - bounds.top());
    let scroll_to = move |scroll: &ScrollHandle, to: f32, window: &mut Window| {
        scroll.set_offset(point(px(0.0), px(-to)));
        window.refresh();
    };
    window.on_mouse_event({
        let (scroll, held) = (scroll.clone(), held.clone());
        move |event: &MouseDownEvent, phase, window, _| {
            if !phase.bubble() || event.button != MouseButton::Left || !place.is_hovered(window) {
                return;
            }
            let (at, now) = (on_track(event.position.y), scrolled(&scroll));
            match track.pressed(at, now) {
                Some(to) => scroll_to(&scroll, to, window),
                None => held.set(Some(at - track.top(now))),
            }
        }
    });
    window.on_mouse_event({
        let held = held.clone();
        move |event: &MouseMoveEvent, phase, window, _| {
            let Some(from) = held.get().filter(|_| phase.bubble()) else {
                return;
            };
            if event.pressed_button == Some(MouseButton::Left) {
                scroll_to(&scroll, track.dragged(on_track(event.position.y) - from), window);
            } else {
                // The button was let go where GPUI did not hear of it, outside the window.
                held.set(None);
            }
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, _, _, _| {
        if event.button == MouseButton::Left {
            held.set(None);
        }
    });
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestEventExt as _;
    use gpui_kit::{Point, TestAppContext, VisualTestContext, size};
    use lazymkv_app_model::colors::look;

    use super::*;
    use crate::parts::testing::{open, start};

    /// A page of this height in a window that is 640 px wide and 300 px high, with the scrollbar at its right.
    fn page(cx: &mut TestAppContext, high: f32) -> (ScrollHandle, VisualTestContext) {
        let scroll = ScrollHandle::new();
        let handle = scroll.clone();
        let cx = open(cx, (640.0, 300.0), Skin::new(look(None), 100), move |skin| {
            let content = div().w_full().h(px(high));
            let page = div().id("page").size_full().overflow_y_scroll().track_scroll(&handle).child(content);
            div().relative().size_full().child(page).child(Scrollbar::new(&handle, skin)).into_any_element()
        });
        (scroll, cx)
    }

    /// Presses the mouse's button at the first place, moves the mouse to the second one and lets the button go there.
    fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
        cx.update(|window, cx| {
            window.pointer_down(from, MouseButton::Left, cx);
            window.pointer_move(to, Some(MouseButton::Left), cx);
            window.pointer_up(to, MouseButton::Left, cx);
        });
    }

    #[gpui_kit::test]
    fn only_a_page_longer_than_the_window_has_a_scrollbar(cx: &mut TestAppContext) {
        start(cx);
        for (high, expected) in [(200.0, false), (300.0, false), (301.0, true), (900.0, true)] {
            let (_, mut cx) = page(cx, high);
            assert_eq!(cx.debug_bounds("thumb").is_some(), expected, "{high} px");
        }
    }

    #[gpui_kit::test]
    fn the_thumb_can_be_pressed_on_24_pixels(cx: &mut TestAppContext) {
        start(cx);
        // The window shows a third of the page, so the thumb is a third of the track, and 200 px of way are 600 px.
        for (x, expected) in [(615.0, 0.0), (617.0, 300.0), (628.0, 300.0), (639.0, 300.0)] {
            let (scroll, mut cx) = page(cx, 900.0);
            let thumb = cx.debug_bounds("thumb").expect("the thumb");
            assert_eq!(thumb, Bounds { origin: point(px(616.0), px(0.0)), size: size(px(24.0), px(100.0)) });
            let line = cx.debug_bounds("thumb-line").expect("what is seen of the thumb");
            assert_eq!((line.left(), line.size), (px(624.0), size(px(8.0), px(100.0))));
            drag(&mut cx, point(px(x), px(50.0)), point(px(x), px(150.0)));
            assert_eq!(scrolled(&scroll), expected, "{x} px");
            let thumb = cx.debug_bounds("thumb").expect("the thumb");
            assert_eq!(thumb.top(), px(expected / 3.0), "{x} px");
        }
    }

    #[gpui_kit::test]
    fn the_thumb_goes_with_the_mouse_until_the_button_is_let_go(cx: &mut TestAppContext) {
        start(cx);
        let (scroll, mut cx) = page(cx, 900.0);
        let at = |x: f32, y: f32| point(px(x), px(y));
        let moved = |cx: &mut VisualTestContext, to: Point<Pixels>, button: Option<MouseButton>| {
            cx.update(|window, cx| window.pointer_move(to, button, cx));
            scrolled(&scroll)
        };
        cx.update(|window, cx| window.pointer_down(at(630.0, 50.0), MouseButton::Left, cx));
        assert_eq!(scrolled(&scroll), 0.0);
        // Also where the mouse is no longer on the track, and not beyond the page's end.
        assert_eq!(moved(&mut cx, at(100.0, 150.0), Some(MouseButton::Left)), 300.0);
        assert_eq!(moved(&mut cx, at(100.0, 290.0), Some(MouseButton::Left)), 600.0);
        cx.update(|window, cx| window.pointer_up(at(100.0, 290.0), MouseButton::Left, cx));
        assert_eq!(moved(&mut cx, at(630.0, 60.0), Some(MouseButton::Left)), 600.0);
        // The button is let go outside the window, where GPUI hears nothing of it.
        cx.update(|window, cx| window.pointer_down(at(630.0, 250.0), MouseButton::Left, cx));
        assert_eq!(moved(&mut cx, at(630.0, 240.0), None), 600.0);
        assert_eq!(moved(&mut cx, at(630.0, 100.0), Some(MouseButton::Left)), 600.0);
    }

    #[gpui_kit::test]
    fn a_press_on_the_track_scrolls_by_nearly_a_window(cx: &mut TestAppContext) {
        start(cx);
        let (scroll, mut cx) = page(cx, 900.0);
        let below = point(px(630.0), px(290.0));
        drag(&mut cx, below, below);
        assert_eq!(scrolled(&scroll), 252.0);
        let above = point(px(630.0), px(5.0));
        drag(&mut cx, above, above);
        assert_eq!(scrolled(&scroll), 0.0);
    }

    #[test]
    fn in_a_contrast_theme_the_thumb_has_the_colors_of_the_theme() {
        let neon = look(None);
        let palette = &neon.palette;
        assert_eq!(colors(&neon), [palette.tube_off, palette.dusk, palette.text]);
        let plain = Look { decorated: false, ..neon };
        assert_eq!(colors(&plain), [palette.text, palette.teal, palette.teal]);
    }
}
