//! The app's buttons.

use std::rc::Rc;

use gpui_kit::base::{Button, TestTextExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, App, FontWeight, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Text, Window, div, relative, transparent_black,
};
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

/// A button with this label, which is also its name for a screen reader. The button itself is a box that nobody sees:
/// its edge is the focus ring, and turns visible when the keyboard moves the focus there. The face is inside, so
/// nothing moves when the ring appears.
pub fn button(
    id: &'static str,
    kind: ButtonKind,
    label: &str,
    skin: &Skin,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    let palette = &skin.look.palette;
    let label = SharedString::from(label);
    let face = div().flex().items_center().justify_center().min_w(rem(44.0)).line_height(relative(1.25));
    let face = match kind {
        ButtonKind::Main | ButtonKind::Second => {
            let (ground, ink, edge) = match kind {
                // In a contrast theme a button's ground may be the page's own, so there it has an edge.
                ButtonKind::Main if skin.look.decorated => (palette.button, palette.button_ink, palette.button),
                ButtonKind::Main => (palette.button, palette.button_ink, palette.text),
                _ => (palette.black, palette.text, palette.teal),
            };
            face.min_h(rem(48.0))
                .px(rem(24.0))
                .py(rem(8.0))
                .rounded(rem(8.0))
                .border(rem(2.0))
                .border_color(color(edge))
                .bg(color(ground))
                .text_color(color(ink))
                .text_size(rem(18.0))
                .font_weight(FontWeight::BOLD)
        }
        ButtonKind::Quiet => face
            .min_h(rem(44.0))
            .px(rem(18.0))
            .py(rem(6.0))
            .rounded(rem(8.0))
            .border(rem(2.0))
            .border_color(color(palette.tube_off))
            .bg(color(palette.black))
            .text_color(color(palette.text))
            .text_size(rem(17.0))
            .font_weight(FontWeight::SEMIBOLD),
        ButtonKind::Nav { current } => face
            .min_h(rem(44.0))
            .px(rem(6.0))
            .border_b(rem(4.0))
            .border_color(if current { color(palette.pink) } else { transparent_black() })
            .text_color(color(if current { palette.text } else { palette.dusk }))
            .text_size(rem(19.0))
            .font_weight(FontWeight::SEMIBOLD),
    };
    let ring = color(palette.ring);
    // Where a button gets less room than its label needs, the label wraps.
    let shown = div().min_w_0().text_center().child(Text::new_inaccessible(label.clone()).test_text(label.clone()));
    let on_click = Rc::new(on_click);
    let on_press = on_click.clone();
    let button = Button::new(id)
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
        .child(face.child(shown));
    match kind {
        // Windows tells a screen reader "selected" only of tabs, lists and trees, so a button needs it in words.
        ButtonKind::Nav { current } => {
            button.aria_selected(current).when(current, |button| button.aria_description(words::CURRENT_PAGE))
        }
        _ => button,
    }
}
