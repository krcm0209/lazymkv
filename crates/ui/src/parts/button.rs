//! The app's buttons.

use std::rc::Rc;

use gpui_kit::base::{Button, TestTextExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, App, Div, FontWeight, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled, Text, Window, div, relative, transparent_black,
};
use lazymkv_app_model::colors::{Look, Rgb};
use lazymkv_app_model::words;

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
    /// A way out of the page's own matter, such as Help.
    Quiet,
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
        ButtonKind::Second => (palette.text, Some(palette.teal), Some(palette.black)),
        ButtonKind::Quiet => (palette.text, Some(palette.tube_off), Some(palette.black)),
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
/// Nothing here looks at `disabled`, which the kit's button can be: the face would still answer to the mouse.
pub fn button(
    id: &'static str,
    kind: ButtonKind,
    label: &str,
    skin: &Skin,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    let label = SharedString::from(label);
    // GPUI's name for the box, by which what is inside knows where the mouse is.
    let group = SharedString::from(id);
    let [rest, hover, pressed] = colors(kind, &skin.look);
    let face = div().flex().items_center().justify_center().min_w(rem(44.0)).line_height(relative(1.25));
    let face = match kind {
        ButtonKind::Main | ButtonKind::Second => face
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
        ButtonKind::Nav { .. } => face
            .min_h(rem(44.0))
            .px(rem(6.0))
            .border_b(rem(4.0))
            .text_size(rem(19.0))
            .font_weight(FontWeight::SEMIBOLD),
    };
    // GPUI remembers only of an element with an id that it is pressed.
    let face = rest.dress(face.id("face")).when(skin.mouse_here, |face| {
        face.group_hover(group.clone(), |style| hover.dress(style))
            .group_active(group.clone(), |style| pressed.dress(style))
    });
    // Where a button gets less room than its label needs, the label wraps.
    let letters = |ink: Rgb| {
        let text = Text::new_inaccessible(label.clone()).test_text(label.clone());
        div().min_w_0().text_center().text_color(color(ink)).child(text)
    };
    let face = if hover.letters == rest.letters {
        face.child(letters(rest.letters))
    } else {
        // GPUI chooses the color of letters before it knows what is under the mouse, and goes by the last move of the
        // mouse. After a key, or when the page scrolled under the mouse, the ground would be right and the letters
        // not, and in a contrast theme nobody could read them. So the label is there in both colors, one exactly over
        // the other, and which one shows is chosen together with the ground. The other one is clear and not hidden,
        // since a hidden element does not hear of a press, and then neither would show for as long as it lasts.
        let answers = |label: Stateful<Div>, opacity: f32| {
            label.when(skin.mouse_here, |label| {
                label
                    .group_hover(group.clone(), |style| style.opacity(opacity))
                    .group_active(group.clone(), |style| style.opacity(opacity))
            })
        };
        let at_rest = answers(letters(rest.letters).id("at-rest"), 0.0);
        let on_hover = answers(letters(hover.letters).id("on-hover").absolute().inset_0().opacity(0.0), 1.0);
        face.child(div().relative().min_w_0().child(at_rest).child(on_hover))
    };
    let ring = color(skin.look.palette.ring);
    let on_click = Rc::new(on_click);
    let on_press = on_click.clone();
    let button = Button::new(id)
        .group(group)
        .accessibility_label(label)
        .p(rem(RING / 2.0))
        .border(rem(RING / 2.0))
        .border_color(transparent_black())
        .rounded(rem(8.0 + RING))
        .focus_visible(move |style| style.border_color(ring))
        .on_click(move |_, window, cx| on_click(window, cx))
        // A screen reader's press. GPUI by itself would click at the button's middle, and that goes nowhere while the
        // button is scrolled out of view. With this listener it does not.
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| on_press(window, cx))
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
    use lazymkv_app_model::colors::{NEON, look};
    use lazymkv_platform::look::SystemColors;

    use super::*;

    #[test]
    fn the_mouse_changes_the_ground_and_little_else() {
        let look = look(None);
        let others = [
            (ButtonKind::Second, NEON.text, Some(NEON.teal)),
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

    #[test]
    fn in_a_contrast_theme_the_mouse_gives_every_button_the_themes_highlight() {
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
        let (highlight, letters) = (Rgb(4, 4, 4), Rgb(5, 5, 5));
        for kind in [
            ButtonKind::Main,
            ButtonKind::Second,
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
