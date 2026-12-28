//! The bar at the top of the window, which the app draws in place of Windows' own (its design, part 5.2): the ground
//! that moves the window, and the window's three buttons in its top right corner.
//!
//! Windows asks the program what is under the mouse, and GPUI answers with the `window_control_area` of the element
//! there. So Windows still moves the window, makes it fill the screen at a double-click and offers the places to snap
//! it to on Maximize, and the presses of the mouse on the three buttons go the way they go in any window. That lasts
//! only as long as nothing here handles the mouse's left button itself, or it would take the button from Windows.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, Bounds, Div, InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder, Pixels, Role,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, canvas, div, fill, point, px, size,
};
use lazymkv_app_model::colors::{Look, Rgb};
use lazymkv_app_model::window_buttons::{LINE_WIDTH, Sign, WindowButton, size_at};

use crate::skin::{Skin, color, rem};

/// The bar, as wide as the window and this high in pixels at 100%, with `row` in it and the window's buttons at the
/// right. All of it moves the window but the buttons, and but each control in `row`, which must `occlude`: GPUI goes
/// by the first area it painted at the place of the mouse, which is the ground, unless something there hides it.
pub(crate) fn bar(height: f32, row: Div, skin: &Skin, window: &Window) -> Div {
    let buttons = WindowButton::of(window.is_maximized()).map(|button| window_button(button, skin, window));
    // The ground is beside the others and not around them, or it would be under the mouse wherever they are.
    div()
        .relative()
        .flex()
        .flex_none()
        .flex_col()
        .w_full()
        .h(rem(height))
        .child(ground(open_menu))
        .child(row)
        .child(div().absolute().top_0().right_0().flex().children(buttons))
}

/// What moves the window, as large as the element around it. Windows leaves one thing to a program that draws its own
/// bar, which is `open_menu`: it comes at a right-click, when the button went down here and is let go here.
fn ground(open_menu: impl Fn() + 'static) -> impl IntoElement {
    div()
        .id("ground")
        .absolute()
        .inset_0()
        .window_control_area(WindowControlArea::Drag)
        // GPUI tells of the middle button here too.
        .on_aux_click(move |click, _, cx| {
            if click.is_right_click() {
                cx.stop_propagation();
                open_menu();
            }
        })
}

/// A button's colors: of its sign at rest and on the ground that the mouse gives it, and of that ground under the mouse
/// and pressed. At rest there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Colors {
    sign: Rgb,
    sign_on_ground: Rgb,
    hover: Rgb,
    pressed: Rgb,
}

fn colors(button: WindowButton, look: &Look, active: bool) -> Colors {
    let palette = &look.palette;
    let (hover, pressed) = match button {
        WindowButton::Close => (palette.close_hover, palette.close_pressed),
        _ => (palette.hover, palette.pressed),
    };
    let sign = if active { palette.text } else { palette.dusk };
    Colors { sign, sign_on_ground: look.on_hover(palette.text), hover, pressed }
}

/// One of the window's buttons. As in Windows' own bar the keyboard does not come to it: Alt+Space, Alt+F4 and Windows
/// with an arrow do the same.
fn window_button(button: WindowButton, skin: &Skin, window: &Window) -> impl IntoElement + use<> {
    // Maximize and Restore are one button for a screen reader, whose name changes.
    let (id, area) = match button {
        WindowButton::Minimize => ("minimize", WindowControlArea::Min),
        WindowButton::Maximize | WindowButton::Restore => ("size", WindowControlArea::Max),
        WindowButton::Close => ("close", WindowControlArea::Close),
    };
    let colors = colors(button, &skin.look, window.is_window_active());
    let factor = skin.factor();
    let (width, height) = size_at(factor);
    let sign = canvas(|_, _, _| (), move |bounds, (), window, _| paint_sign(button, factor, bounds, window));
    // For GPUI an element is pressed until the mouse's button is let go, also while the mouse is dragged off it. So the
    // ground of a pressed button is inside one that only the mouse on the button makes visible. A press ends when the
    // mouse leaves the window: then neither is made, and GPUI forgets what it knew of them.
    let pressed = div().id("pressed").size_full().bg(color(colors.pressed)).opacity(0.0);
    // The `hover` changes nothing and must stay. GPUI tells an element of a press only when the element has a place of
    // its own under the mouse, and `active` alone does not give it one. This place does not hide the button's, so
    // Windows still finds the button there.
    let pressed = pressed.hover(|style| style).active(|style| style.opacity(1.0));
    let under_the_mouse = div().absolute().inset_0().opacity(0.0).group_hover(id, |style| style.opacity(1.0));
    div()
        .id(id)
        .group(id)
        .role(Role::Button)
        .aria_label(button.name())
        .window_control_area(area)
        .occlude()
        // GPUI by itself would click at the button's middle, inside the window, and nothing there hears a click.
        .on_a11y_action(AccessibleAction::Click, move |_, window, _| press(button, window))
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .text_color(color(colors.sign))
        .when(skin.mouse_here, |element| {
            element
                .hover(|style| style.bg(color(colors.hover)).text_color(color(colors.sign_on_ground)))
                .child(under_the_mouse.child(pressed))
        })
        .child(sign.absolute().inset_0())
        .test_support()
}

/// Paints a button's sign in the middle of `bounds`, in the color that text has there. Its level and upright lines are
/// whole pixels of the screen, so they are sharp at every scale. The lines of the cross are slanted and get soft edges.
fn paint_sign(button: WindowButton, factor: f32, bounds: Bounds<Pixels>, window: &mut Window) {
    let color = window.text_style().color;
    let scale = window.scale_factor();
    let sign = Sign::at(factor, scale);
    let side = sign.side as f32;
    let whole = |length: Pixels| (f32::from(length) * scale).round();
    let start = |from: Pixels, to: Pixels| ((whole(from) + whole(to) - side) / 2.0).floor();
    let (left, top) = (start(bounds.left(), bounds.right()), start(bounds.top(), bounds.bottom()));
    // From pixels of the screen, counted from the sign's corner.
    let place = |x: f32, y: f32| point(px((left + x) / scale), px((top + y) / scale));
    for line in button.lines(sign) {
        let origin = place(line.left as f32, line.top as f32);
        let size = size(px(line.width as f32 / scale), px(line.height as f32 / scale));
        window.paint_quad(fill(Bounds { origin, size }, color));
    }
    if button == WindowButton::Close {
        let width = LINE_WIDTH * factor;
        // The ends of a slanted line reach this much further to each side than its middle does.
        let first = width * scale * std::f32::consts::FRAC_1_SQRT_2 / 2.0;
        let last = side - first;
        for (from, to) in [((first, first), (last, last)), ((last, first), (first, last))] {
            let mut line = PathBuilder::stroke(px(width));
            line.move_to(place(from.0, from.1));
            line.line_to(place(to.0, to.1));
            // Only a path without a size or with a number that is none is an error.
            if let Ok(line) = line.build() {
                window.paint_path(line, color);
            }
        }
    }
}

/// What a screen reader's press on a button does. The mouse's goes by way of Windows.
fn press(button: WindowButton, window: &mut Window) {
    match button {
        WindowButton::Minimize => window.minimize_window(),
        WindowButton::Maximize => window.zoom_window(),
        WindowButton::Restore => restore(),
        // What GPUI does itself when Windows closes the window, so the app hears of both in the same way.
        WindowButton::Close => window.remove_window(),
    }
}

/// Gives the window its old size back. On Windows GPUI's `zoom_window` only makes a window fill the screen.
fn restore() {
    #[cfg(windows)]
    lazymkv_platform::win::restore_window();
}

/// Opens the window's menu at the mouse. On Windows GPUI's `show_window_menu` does nothing.
fn open_menu() {
    #[cfg(windows)]
    lazymkv_platform::win::open_window_menu();
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::test::TestEventExt as _;
    use gpui_kit::{Context, Empty, MouseButton, Render, TestAppContext, VisualTestContext};
    use lazymkv_app_model::colors::{NEON, look};
    use lazymkv_platform::look::SystemColors;

    use super::*;

    const ALL: [WindowButton; 4] =
        [WindowButton::Minimize, WindowButton::Maximize, WindowButton::Restore, WindowButton::Close];

    #[test]
    fn only_the_button_that_closes_turns_red() {
        let look = look(None);
        for button in ALL {
            let (hover, pressed) = match button {
                WindowButton::Close => (NEON.close_hover, NEON.close_pressed),
                _ => (NEON.hover, NEON.pressed),
            };
            let expected = Colors { sign: NEON.text, sign_on_ground: NEON.text, hover, pressed };
            assert_eq!(colors(button, &look, true), expected, "{button:?}");
            // Another window has the keyboard.
            assert_eq!(colors(button, &look, false), Colors { sign: NEON.dusk, ..expected }, "{button:?}");
        }
    }

    #[test]
    fn in_a_contrast_theme_each_button_gets_the_themes_highlight() {
        // Eight made-up colors, all different, so that a wrong one shows.
        let look = look(Some(&SystemColors {
            window: (1, 1, 1),
            window_text: (2, 2, 2),
            hot_light: (3, 3, 3),
            highlight: (4, 4, 4),
            highlight_text: (5, 5, 5),
            gray_text: (6, 6, 6),
            button_face: (7, 7, 7),
            button_text: (8, 8, 8),
        }));
        let (highlight, highlight_text) = (Rgb(4, 4, 4), Rgb(5, 5, 5));
        let expected =
            Colors { sign: Rgb(2, 2, 2), sign_on_ground: highlight_text, hover: highlight, pressed: highlight };
        for button in ALL {
            assert_eq!([true, false].map(|active| colors(button, &look, active)), [expected; 2], "{button:?}");
        }
    }

    /// GPUI's test window hands on no press of a screen reader. That each button takes one is tested in tests/page.rs,
    /// and what it does then in the tests from here on. The start test of the real program makes such presses.
    #[gpui_kit::test]
    fn a_press_on_close_closes_the_window_once(cx: &mut TestAppContext) {
        let closed = Rc::new(Cell::new(0));
        let count = closed.clone();
        cx.update(|cx| cx.on_window_closed(move |_, _| count.set(count.get() + 1)).detach());
        let window = cx.open_window(size(px(640.0), px(480.0)), |_, _| Empty);
        window.update(cx, |_, window, _| press(WindowButton::Close, window)).expect("the window is there");
        cx.run_until_parked();
        assert_eq!(closed.get(), 1);
        assert!(window.update(cx, |_, _, _| ()).is_err());
    }

    /// GPUI's test window cannot be minimized, and stops the test when it is asked to be.
    #[gpui_kit::test]
    #[should_panic(expected = "not implemented")]
    fn a_press_on_minimize_reaches_the_window(cx: &mut TestAppContext) {
        let window = cx.open_window(size(px(640.0), px(480.0)), |_, _| Empty);
        let _ = window.update(cx, |_, window, _| press(WindowButton::Minimize, window));
    }

    /// The same for its largest size.
    #[gpui_kit::test]
    #[should_panic(expected = "not implemented")]
    fn a_press_on_maximize_reaches_the_window(cx: &mut TestAppContext) {
        let window = cx.open_window(size(px(640.0), px(480.0)), |_, _| Empty);
        let _ = window.update(cx, |_, window, _| press(WindowButton::Maximize, window));
    }

    /// The bar's ground on the left half of a window, with a count of how often it opens the menu.
    struct HalfGround(Rc<Cell<u32>>);

    impl Render for HalfGround {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let opened = self.0.clone();
            let ground = ground(move || opened.set(opened.get() + 1));
            div().size_full().child(div().relative().w(px(320.0)).h_full().child(ground))
        }
    }

    /// As on Windows' own bar. What the menu then is, the start test of the real program shows.
    #[gpui_kit::test]
    fn the_menu_opens_only_when_the_right_button_goes_down_and_up_on_the_ground(cx: &mut TestAppContext) {
        let opened = Rc::new(Cell::new(0));
        let count = opened.clone();
        let window = cx.open_window(size(px(640.0), px(480.0)), move |_, _| HalfGround(count));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let (ground, beside) = (point(px(100.0), px(100.0)), point(px(500.0), px(100.0)));
        for (button, down, up, expected) in [
            (MouseButton::Right, ground, ground, 1),
            (MouseButton::Right, beside, ground, 0),
            (MouseButton::Right, ground, beside, 0),
            (MouseButton::Left, ground, ground, 0),
            (MouseButton::Middle, ground, ground, 0),
            (MouseButton::Right, ground, ground, 1),
        ] {
            cx.update(|window, cx| {
                window.pointer_down(down, button, cx);
                window.pointer_up(up, button, cx);
            });
            assert_eq!(opened.replace(0), expected, "{button:?} from {down:?} to {up:?}");
        }
    }
}
