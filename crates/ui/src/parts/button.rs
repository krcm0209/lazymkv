//! The app's buttons.

use std::rc::Rc;

use gpui_kit::base::{Button, TestTextExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, App, Div, ElementId, FontWeight, InteractiveElement as _, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled, Text, Window, div, relative, transparent_black,
};
use lazymkv_app_model::colors::{Look, Rgb};
use lazymkv_app_model::words;

use super::mark::{Mark, mark};
use crate::skin::{Skin, color, rem};

/// How wide the focus ring's box is on each side of a button's face: 3 px of ring and 3 px of room.
pub(crate) const RING: f32 = 6.0;

/// What a button is for, which decides how it looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one thing to do next.
    Main,
    /// Something else that can be done.
    Second,
    /// The same for what plays a video: a triangle stands before its label. The label says it too, so the triangle is
    /// nothing to a screen reader.
    Play,
    /// A way out of the page's own matter, such as Help.
    Quiet,
    /// Something small that belongs to the words beside it. It looks like a link in a text.
    Link,
    /// A page of the app; the current one is underlined.
    Nav {
        /// Whether this page is shown now.
        current: bool,
    },
}

/// The colors of a button's face. They are all that the mouse changes, so nothing moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Colors {
    letters: Rgb,
    /// None for a page that is not shown now, which has no line below it.
    edge: Option<Rgb>,
    /// None where the page's own ground is seen.
    ground: Option<Rgb>,
}

impl Colors {
    /// Gives an element this ground and edge. The letters get their color where they are made.
    fn dress<T: Styled>(self, element: T) -> T {
        let shown = |part: Option<Rgb>| part.map_or(transparent_black(), color);
        element.bg(shown(self.ground)).border_color(shown(self.edge))
    }
}

/// A face's colors at rest, under the mouse and pressed.
fn colors(kind: ButtonKind, look: &Look) -> [Colors; 3] {
    let palette = &look.palette;
    let (letters, edge, ground) = match kind {
        // In a contrast theme a button's ground may be the page's own, so there it has an edge.
        ButtonKind::Main if look.decorated => (palette.button_ink, Some(palette.button), Some(palette.button)),
        ButtonKind::Main => (palette.button_ink, Some(palette.text), Some(palette.button)),
        ButtonKind::Second | ButtonKind::Play => (palette.text, Some(palette.teal), Some(palette.black)),
        ButtonKind::Quiet => (palette.text, Some(palette.tube_off), Some(palette.black)),
        ButtonKind::Link => (palette.teal, None, None),
        ButtonKind::Nav { current: true } => (palette.text, Some(palette.pink), None),
        ButtonKind::Nav { current: false } => (palette.dusk, None, None),
    };
    let answers = |ground: Rgb| {
        let (letters, edge) = match kind {
            ButtonKind::Main => (palette.button_ink, Some(ground)),
            _ => (palette.text, edge),
        };
        Colors { letters: look.on_hover(letters), edge: edge.map(|edge| look.on_hover(edge)), ground: Some(ground) }
    };
    let (hover, pressed) = match kind {
        ButtonKind::Main => (palette.button_hover, palette.button_pressed),
        _ => (palette.hover, palette.pressed),
    };
    [Colors { letters, edge, ground }, answers(hover), answers(pressed)]
}

/// A button with this label, which is also its name for a screen reader. The button itself is a box that nobody sees:
/// its edge is the focus ring, and turns visible when the keyboard moves the focus there. The face is inside, so
/// nothing moves when the ring appears. The box is what takes a click, so the face answers to the mouse on all of it.
/// It must not be made `disabled`, as the kit's button can be: [`waiting_button`] is the one that takes no press.
///
/// It takes the first click of a series and not the others, so that a double click presses once.
pub fn button(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
    skin: &Skin,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    let on_click = Rc::new(on_click);
    let on_press = on_click.clone();
    drawn(id.into(), kind, label.into(), skin, colors(kind, &skin.look), skin.mouse_here)
        .on_click(move |event, window, cx| {
            if event.click_count() <= 1 {
                on_click(window, cx);
            }
        })
        // A screen reader's press. GPUI by itself would click at the button's middle, and that goes nowhere while the
        // button is scrolled out of view. With this listener it does not.
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| on_press(window, cx))
}

/// The colors of a face that cannot be pressed, the same for each kind of button (SP-E53).
fn colors_waiting(look: &Look) -> Colors {
    Colors { letters: look.palette.disabled, edge: Some(look.palette.disabled_edge), ground: None }
}

/// The button while an answer to its press is awaited. It takes no press and does not answer to the mouse, it looks
/// like one that cannot be pressed, and a screen reader is told that it is disabled. With the id of the [`button`]
/// whose place it takes it keeps the focus, and with its kind it has the same size, so nothing moves.
pub fn waiting_button(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
    skin: &Skin,
) -> Button {
    drawn(id.into(), kind, label.into(), skin, [colors_waiting(&skin.look); 3], false).disabled(true)
}

/// Buttons beside each other, and below each other where the room ends. Their faces stand on the lines of what is
/// around them, not the boxes of their focus rings. None is wider than the room, so a long label wraps.
pub(crate) fn button_row(buttons: Vec<Button>) -> Div {
    let buttons = buttons.into_iter().map(|button| button.min_w_0());
    div().flex().flex_wrap().gap(rem(4.0)).m(rem(-RING)).children(buttons)
}

/// A button that does nothing yet, with the colors of its face at rest, under the mouse and pressed. The face answers
/// to the mouse when `answers`.
fn drawn(
    id: ElementId,
    kind: ButtonKind,
    label: SharedString,
    skin: &Skin,
    [rest, hover, pressed]: [Colors; 3],
    answers: bool,
) -> Button {
    // GPUI's name for the box, by which what is inside knows where the mouse is.
    let group = SharedString::from(id.to_string());
    let face = div().flex().items_center().justify_center().min_w(rem(44.0)).line_height(relative(1.25));
    let face = match kind {
        ButtonKind::Main | ButtonKind::Second | ButtonKind::Play => face
            .min_h(rem(48.0))
            .px(rem(24.0))
            .py(rem(8.0))
            .rounded(rem(8.0))
            .border(rem(2.0))
            .text_size(rem(18.0))
            .font_weight(FontWeight::BOLD),
        ButtonKind::Quiet => face
            .min_h(rem(44.0))
            .px(rem(18.0))
            .py(rem(6.0))
            .rounded(rem(8.0))
            .border(rem(2.0))
            .text_size(rem(17.0))
            .font_weight(FontWeight::SEMIBOLD),
        ButtonKind::Link => face
            .min_h(rem(44.0))
            .px(rem(8.0))
            .rounded(rem(8.0))
            .text_size(rem(18.0))
            .font_weight(FontWeight::BOLD)
            .underline(),
        ButtonKind::Nav { .. } => face
            .min_h(rem(44.0))
            .px(rem(6.0))
            .border_b(rem(4.0))
            .text_size(rem(19.0))
            .font_weight(FontWeight::SEMIBOLD),
    };
    // GPUI remembers only of an element with an id that it is pressed.
    let face = rest.dress(face.id("face")).when(answers, |face| {
        face.group_hover(group.clone(), |style| hover.dress(style))
            .group_active(group.clone(), |style| pressed.dress(style))
    });
    // Where a button gets less room than its label needs, the label wraps.
    let letters = |ink: Rgb| {
        let text = Text::new_inaccessible(label.clone()).test_text(label.clone());
        let words = div().min_w_0().text_center().text_color(color(ink)).child(text);
        match kind {
            // It has the color of the letters, also where the mouse changes that.
            ButtonKind::Play => {
                let sign = mark(Mark::Triangle, 20.0, 2.6, ink);
                div().flex().items_center().min_w_0().gap(rem(8.0)).child(sign).child(words)
            }
            _ => words,
        }
    };
    let face = if hover.letters == rest.letters {
        face.child(letters(rest.letters))
    } else {
        // GPUI chooses the color of letters before it knows what is under the mouse, and goes by the last move of the
        // mouse. After a key, or when the page scrolled under the mouse, the ground would be right and the letters
        // not, and in a contrast theme nobody could read them. So the label is there in both colors, one exactly over
        // the other, and which one shows is chosen together with the ground. The other one is clear and not hidden,
        // since a hidden element does not hear of a press, and then neither would show for as long as it lasts.
        let changing = |label: Stateful<Div>, opacity: f32| {
            label.when(answers, |label| {
                label
                    .group_hover(group.clone(), |style| style.opacity(opacity))
                    .group_active(group.clone(), |style| style.opacity(opacity))
            })
        };
        let at_rest = changing(letters(rest.letters).id("at-rest"), 0.0);
        let on_hover = changing(letters(hover.letters).id("on-hover").absolute().inset_0().opacity(0.0), 1.0);
        face.child(div().relative().min_w_0().child(at_rest).child(on_hover))
    };
    let ring = color(skin.look.palette.ring);
    let button = Button::new(id)
        .group(group)
        .accessibility_label(label)
        .p(rem(RING / 2.0))
        .border(rem(RING / 2.0))
        .border_color(transparent_black())
        .rounded(rem(8.0 + RING))
        .focus_visible(move |style| style.border_color(ring))
        .child(face);
    match kind {
        // Windows tells a screen reader "selected" only of tabs, lists and trees, so a button needs it in words.
        ButtonKind::Nav { current } => {
            button.aria_selected(current).when(current, |button| button.aria_description(words::CURRENT_PAGE))
        }
        _ => button,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui_kit::test::{ElementSnapshot, TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
    use gpui_kit::{Background, IntoElement as _, MouseButton, Role, TestAppContext, VisualTestContext};
    use lazymkv_app_model::colors::{NEON, look};
    use lazymkv_platform::look::SystemColors;

    use super::*;
    use crate::parts::testing::{draw, heard, open, start};

    /// Eight made-up colors, all different, so that a wrong one shows.
    fn contrast_theme() -> Look {
        look(Some(&SystemColors {
            window: (1, 1, 1),
            window_text: (2, 2, 2),
            hot_light: (3, 3, 3),
            highlight: (4, 4, 4),
            highlight_text: (5, 5, 5),
            gray_text: (6, 6, 6),
            button_face: (7, 7, 7),
            button_text: (8, 8, 8),
        }))
    }

    #[gpui_kit::test]
    fn a_waiting_button_takes_no_press(cx: &mut TestAppContext) {
        start(cx);
        let (presses, waits) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(false)));
        let (counts, waiting) = (presses.clone(), waits.clone());
        let mut cx = open(cx, (400.0, 200.0), Skin::new(look(None), 100), move |skin| {
            if waiting.get() {
                return waiting_button("stop", ButtonKind::Second, words::BUTTON_STOPPING, skin).into_any_element();
            }
            let counts = counts.clone();
            let press = move |_: &mut Window, _: &mut App| counts.set(counts.get() + 1);
            button("stop", ButtonKind::Second, words::BUTTON_STOP, skin, press).into_any_element()
        });
        let shown = |cx: &mut VisualTestContext| -> ElementSnapshot {
            draw(cx);
            let mut buttons = cx.update(|window, _| window.find_all_by_role(Role::Button));
            assert_eq!(buttons.len(), 1);
            buttons.remove(0)
        };
        let press = |cx: &mut VisualTestContext, key: &str| cx.update(|window, cx| window.press(key, cx));
        // Whether a screen reader can press the button.
        let can_be_pressed = |cx: &mut VisualTestContext| {
            let heard = heard(cx);
            let button = heard.iter().find(|part| part["role"] == "Button").expect("the button");
            button["on_action"].as_array().is_some_and(|actions| actions.iter().any(|action| action == "Click"))
        };
        press(&mut cx, "tab");
        press(&mut cx, "enter");
        assert_eq!(presses.get(), 1);
        assert_eq!(shown(&mut cx).focused(), Some(true));
        assert!(can_be_pressed(&mut cx));

        waits.set(true);
        let button = shown(&mut cx);
        assert_eq!((button.label(), button.disabled()), (Some(words::BUTTON_STOPPING), Some(true)));
        assert!(!can_be_pressed(&mut cx));
        press(&mut cx, "enter");
        press(&mut cx, "space");
        cx.update(|window, cx| {
            window.pointer_down(button.bounds().center(), MouseButton::Left, cx);
            window.pointer_up(button.bounds().center(), MouseButton::Left, cx);
        });
        assert_eq!(presses.get(), 1);
        assert_eq!(shown(&mut cx).focused(), Some(true));

        // The answer came, and the button is again what it was.
        waits.set(false);
        assert_eq!(shown(&mut cx).focused(), Some(true));
        press(&mut cx, "enter");
        assert_eq!(presses.get(), 2);
    }

    /// SP-E53.
    #[test]
    fn a_waiting_button_has_quiet_letters_and_no_ground() {
        let quiet = Colors { letters: NEON.dusk, edge: Some(NEON.tube_off), ground: None };
        assert_eq!(colors_waiting(&look(None)), quiet);
        let gray = Rgb(6, 6, 6);
        assert_eq!(colors_waiting(&contrast_theme()), Colors { letters: gray, edge: Some(gray), ground: None });
    }

    /// "Restart when lazymkv is idle" stays the same words while it waits.
    #[gpui_kit::test]
    fn a_button_that_begins_to_wait_changes_its_ground_and_not_its_place(cx: &mut TestAppContext) {
        start(cx);
        let waits = Rc::new(Cell::new(false));
        let waiting = waits.clone();
        let mut cx = open(cx, (600.0, 200.0), Skin::new(look(None), 100), move |skin| {
            let (kind, label) = (ButtonKind::Main, words::BUTTON_RESTART_IDLE);
            let button = if waiting.get() {
                waiting_button("restart", kind, label, skin)
            } else {
                button("restart", kind, label, skin, |_, _| ())
            };
            // Away from the window's corner, where the mouse is.
            div().p(rem(20.0)).child(button).into_any_element()
        });
        let gold = Background::from(color(NEON.button));
        let mut shown = |waiting: bool| {
            waits.set(waiting);
            draw(&mut cx);
            cx.update(|window, _| {
                let button = window.find_all_by_role(Role::Button).remove(0);
                (button.bounds(), window.painted_quads().iter().any(|quad| quad.background == gold))
            })
        };
        let (place, is_gold) = shown(false);
        assert!(is_gold);
        assert_eq!(shown(true), (place, false));
    }

    #[test]
    fn the_mouse_changes_the_ground_and_little_else() {
        let look = look(None);
        let others = [
            (ButtonKind::Second, NEON.text, Some(NEON.teal)),
            (ButtonKind::Play, NEON.text, Some(NEON.teal)),
            (ButtonKind::Quiet, NEON.text, Some(NEON.tube_off)),
            (ButtonKind::Nav { current: true }, NEON.text, Some(NEON.pink)),
            (ButtonKind::Nav { current: false }, NEON.dusk, None),
        ];
        for (kind, letters, edge) in others {
            let [rest, hover, pressed] = colors(kind, &look);
            assert_eq!((rest.letters, rest.edge), (letters, edge), "{kind:?}");
            assert_eq!(hover, Colors { letters: NEON.text, edge, ground: Some(NEON.hover) }, "{kind:?}");
            assert_eq!(pressed, Colors { letters: NEON.text, edge, ground: Some(NEON.pressed) }, "{kind:?}");
        }
        let main = |ground| Colors { letters: NEON.button_ink, edge: Some(ground), ground: Some(ground) };
        let expected = [main(NEON.button), main(NEON.button_hover), main(NEON.button_pressed)];
        assert_eq!(colors(ButtonKind::Main, &look), expected);
    }

    /// Only its letters say what it is, so they have the color of what can be pressed.
    #[test]
    fn a_link_has_no_edge_and_no_ground_until_the_mouse_is_on_it() {
        let [rest, hover, pressed] = colors(ButtonKind::Link, &look(None));
        assert_eq!(rest, Colors { letters: NEON.teal, edge: None, ground: None });
        assert_eq!(hover, Colors { letters: NEON.text, edge: None, ground: Some(NEON.hover) });
        assert_eq!(pressed, Colors { letters: NEON.text, edge: None, ground: Some(NEON.pressed) });
        // In a contrast theme they have the color of its links, and then the one that it has for its highlight.
        let [rest, hover, _] = colors(ButtonKind::Link, &contrast_theme());
        assert_eq!((rest.letters, hover.letters, hover.ground), (Rgb(3, 3, 3), Rgb(5, 5, 5), Some(Rgb(4, 4, 4))));
    }

    #[test]
    fn in_a_contrast_theme_the_mouse_gives_every_button_the_themes_highlight() {
        let look = contrast_theme();
        let (highlight, letters) = (Rgb(4, 4, 4), Rgb(5, 5, 5));
        for kind in [
            ButtonKind::Main,
            ButtonKind::Second,
            ButtonKind::Play,
            ButtonKind::Quiet,
            ButtonKind::Nav { current: true },
            ButtonKind::Nav { current: false },
        ] {
            // A page that is not shown gets no line, or it would look like the one that is.
            let edge = (kind != ButtonKind::Nav { current: false }).then_some(letters);
            let expected = Colors { letters, edge, ground: Some(highlight) };
            let [_, hover, pressed] = colors(kind, &look);
            assert_eq!((hover, pressed), (expected, expected), "{kind:?}");
        }
    }
}
