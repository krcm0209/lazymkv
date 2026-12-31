//! A card: a heading, and below it what the page puts there.

use gpui_kit::base::{Button, TestTextExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Div, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Text, div, relative, text,
};

use super::button::button_row;
use super::small_glow;
use crate::skin::{Skin, color, rem};

/// A card with this heading, of this level. What is in it is added as its children. One that `calls` for the user has a
/// pink frame that shines; its heading says the same in words.
pub fn card(id: impl Into<ElementId>, level: usize, heading: &str, calls: bool, skin: &Skin) -> Stateful<Div> {
    frame(id, calls, skin).child(card_heading(level, heading))
}

/// A card that has no heading yet.
pub(super) fn frame(id: impl Into<ElementId>, calls: bool, skin: &Skin) -> Stateful<Div> {
    let palette = &skin.look.palette;
    let frame = if calls { palette.pink } else { palette.tube_off };
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(rem(14.0))
        .pt(rem(20.0))
        .px(rem(22.0))
        .pb(rem(22.0))
        .rounded(rem(12.0))
        .border(rem(2.0))
        .border_color(color(frame))
        .bg(color(palette.card))
        .text_color(color(palette.text))
        .when(calls && skin.look.decorated, |card| card.shadow(small_glow(frame, 0.35, skin)))
}

/// The heading of a card, of this level. Beside something else it is not wider than the room, so a long one wraps.
pub(crate) fn card_heading(level: usize, heading: &str) -> Stateful<Div> {
    let heading = SharedString::from(heading);
    div()
        .id("heading")
        .role(Role::Heading)
        .aria_level(level)
        .aria_label(heading.clone())
        .min_w_0()
        .text_size(rem(23.0))
        .line_height(relative(1.25))
        .font_weight(FontWeight::BOLD)
        .child(Text::new_inaccessible(heading.clone()).test_text(heading))
}

/// A paragraph of a card.
pub fn paragraph(id: impl Into<ElementId>, text: impl Into<SharedString>) -> impl IntoElement {
    let text = text.into();
    text!(id = id, text.clone()).test_text(text)
}

/// What happened to a disc, above the cards of the status page, with the button that the page made for the next disc.
/// The button stands beside the line, or below it where there is less room. For a screen reader it goes by its text.
/// The page can give it the focus, as it does with a card.
pub(crate) fn banner(text: &str, next: Option<Button>, skin: &Skin) -> Stateful<Div> {
    let text = SharedString::from(text);
    let line = frame("line", false, skin)
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .child(div().min_w_0().child(paragraph("paragraph", text.clone())))
        .children(next.map(|next| button_row(vec![next]).min_w_0()));
    div().id("banner").debug_selector(|| "banner".into()).role(Role::Group).aria_label(text).child(line)
}

#[cfg(test)]
mod tests {
    use gpui_kit::Hsla;
    use lazymkv_app_model::colors::{Look, look};

    use super::*;

    /// The color of a card's frame, and whether the card shines.
    fn frame(calls: bool, look: Look) -> (Option<Hsla>, bool) {
        let mut card = card("card", 2, "heading", calls, &Skin::new(look, 100));
        let style = card.style();
        (style.border_color, style.box_shadow.as_ref().is_some_and(|shadows| !shadows.is_empty()))
    }

    #[test]
    fn only_a_card_that_calls_is_pink_and_shines() {
        let neon = look(None);
        assert_eq!(frame(true, neon), (Some(color(neon.palette.pink)), true));
        assert_eq!(frame(false, neon), (Some(color(neon.palette.tube_off)), false));
        // As in a contrast theme, where nothing shines.
        assert_eq!(frame(true, Look { decorated: false, ..neon }), (Some(color(neon.palette.pink)), false));
    }
}
