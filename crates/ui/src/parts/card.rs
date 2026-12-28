//! A card: a heading and what it is about.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::{
    Div, FontWeight, InteractiveElement as _, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Text, div, relative, text,
};

use crate::skin::{Skin, color, rem};

/// A card with this heading, of this level, and one paragraph.
pub fn card(id: &'static str, level: usize, heading: &str, paragraph: &str, skin: &Skin) -> Stateful<Div> {
    let palette = &skin.look.palette;
    let heading = SharedString::from(heading);
    let paragraph = SharedString::from(paragraph);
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
        .border_color(color(palette.tube_off))
        .bg(color(palette.card))
        .text_color(color(palette.text))
        .child(
            div()
                .id("heading")
                .role(Role::Heading)
                .aria_level(level)
                .aria_label(heading.clone())
                .text_size(rem(23.0))
                .line_height(relative(1.25))
                .font_weight(FontWeight::BOLD)
                .child(Text::new_inaccessible(heading.clone()).test_text(heading)),
        )
        .child(text!(id = "paragraph", paragraph.clone()).test_text(paragraph))
}
