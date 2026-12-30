//! What the window's bar says of the engine.

use gpui_kit::base::TestTextExt as _;
use gpui_kit::{
    Div, FontWeight, InteractiveElement as _, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Text, div,
};
use lazymkv_app_model::status::Running;

use super::mark::{Mark, mark};
use crate::skin::{Skin, color, rem};

/// Whether lazymkv runs, in words and with a mark that says the same. It is no control: the window is moved by it, as
/// by the bar behind it.
pub(crate) fn running(running: Running, skin: &Skin) -> Stateful<Div> {
    let palette = &skin.look.palette;
    let (picture, ink) = match running {
        Running::Yes => (Mark::Check, palette.teal),
        Running::No => (Mark::Power, palette.text),
        Running::Starting => (Mark::Play, palette.text),
        Running::NotConnected => (Mark::Circle, palette.text),
    };
    let words = SharedString::from(running.words());
    div()
        .id("running")
        .debug_selector(|| "running".into())
        .role(Role::Label)
        .aria_value(words.clone())
        .flex()
        .flex_none()
        .items_center()
        .gap(rem(8.0))
        .text_size(rem(18.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(ink))
        .child(mark(picture, 22.0, 2.6, ink))
        .child(Text::new_inaccessible(words.clone()).test_text(words))
}
