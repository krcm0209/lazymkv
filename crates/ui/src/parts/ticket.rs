//! A ticket's stub: a movie or episodes that lazymkv put in the library.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Bounds, Canvas, Div, FocusHandle, FontWeight, InteractiveElement as _, ParentElement as _, Role, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, canvas, div, fill, point, px, size, text,
};
use lazymkv_app_model::colors::{Look, Rgb};
use lazymkv_app_model::status::Ticket;

use super::focused::can_have_focus;
use super::mark::{Mark, mark};
use crate::skin::{Skin, color, rem};

/// The holes at the line that a ticket is torn at, in pixels at 100%: how wide they are, and where the line is, counted
/// from the ticket's left edge.
const HOLE: f32 = 16.0;
const TORN_AT: f32 = 70.0;

/// How round its corners are, in pixels at 100%.
const CORNER: f32 = 6.0;

/// The ticket: gold for a movie and teal for episodes. Its words say which it is, too. In a contrast theme it is a
/// frame in the color of the text on the window's own ground. The page can give it the focus, and says with `led` that
/// it has led the user here.
pub fn ticket(ticket: &Ticket, focus: &FocusHandle, led: bool, skin: &Skin) -> Stateful<Div> {
    let (ground, ink) = colors(ticket.show, &skin.look);
    let card = color(skin.look.palette.card);
    let title = SharedString::from(&ticket.title);
    let line = SharedString::from(&ticket.line);
    let group = div()
        .id(SharedString::from(&ticket.key))
        .role(Role::Group)
        .aria_label(title.clone())
        .aria_description(line.clone());
    let words = div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(rem(19.0))
                .font_weight(FontWeight::BOLD)
                .child(text!(id = "title", title.clone()).test_text(title)),
        )
        .child(
            div()
                .text_size(rem(16.0))
                .font_weight(FontWeight::MEDIUM)
                .child(text!(id = "line", line.clone()).test_text(line)),
        );
    // One at the upper edge and one at the lower, each with its half beyond the ticket, where it is not seen.
    let hole = || div().absolute().left(rem(TORN_AT - HOLE / 2.0)).w(rem(HOLE)).h(rem(HOLE)).rounded_full().bg(card);
    let stub = div()
        .relative()
        .flex()
        .items_center()
        .w_full()
        .min_h(rem(74.0))
        .pl(rem(20.0))
        .pr(rem(16.0))
        .py(rem(10.0))
        .gap(rem(38.0))
        .rounded(rem(CORNER))
        .bg(color(ground))
        .text_color(color(ink))
        .child(mark(Mark::Check, 30.0, 3.0, ink))
        .child(words)
        .child(dashes(ink).absolute().left(rem(TORN_AT)).top(rem(HOLE / 2.0)).bottom(rem(HOLE / 2.0)).w(rem(2.0)))
        .when(skin.look.decorated, |ticket| {
            ticket.child(hole().top(rem(-HOLE / 2.0))).child(hole().bottom(rem(-HOLE / 2.0)))
        })
        .when(!skin.look.decorated, |ticket| ticket.border(rem(2.0)).border_color(color(ink)));
    can_have_focus(group, focus, led, CORNER, skin).child(stub)
}

/// The color of a ticket's ground, and that of all that is on it.
fn colors(show: bool, look: &Look) -> (Rgb, Rgb) {
    let palette = &look.palette;
    match show {
        _ if !look.decorated => (palette.black, palette.text),
        true => (palette.teal, palette.ink),
        false => (palette.gold, palette.ink),
    }
}

/// The line that a ticket is torn at, as wide as its place: dashes three times as long as wide.
fn dashes(ink: Rgb) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let width = bounds.size.width;
            if width <= px(0.0) {
                return;
            }
            let mut top = bounds.top();
            while top < bounds.bottom() {
                let height = (width * 3.0).min(bounds.bottom() - top);
                let place = Bounds { origin: point(bounds.left(), top), size: size(width, height) };
                window.paint_quad(fill(place, color(ink)));
                top += width * 5.0;
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use lazymkv_app_model::colors::{NEON, look};
    use lazymkv_platform::look::SystemColors;

    use super::*;

    #[test]
    fn a_ticket_is_gold_or_teal_and_in_a_contrast_theme_the_themes_own() {
        assert_eq!([false, true].map(|show| colors(show, &look(None))), [
            (NEON.gold, NEON.ink),
            (NEON.teal, NEON.ink)
        ]);
        // Eight made-up colors, all different, so that a wrong one shows.
        let theme = look(Some(&SystemColors {
            window: (1, 1, 1),
            window_text: (2, 2, 2),
            hot_light: (3, 3, 3),
            highlight: (4, 4, 4),
            highlight_text: (5, 5, 5),
            gray_text: (6, 6, 6),
            button_face: (7, 7, 7),
            button_text: (8, 8, 8),
        }));
        assert_eq!([false, true].map(|show| colors(show, &theme)), [(Rgb(1, 1, 1), Rgb(2, 2, 2)); 2]);
    }
}
