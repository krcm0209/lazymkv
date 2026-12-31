//! What the review page asks about one thing, such as a track, and a list of such groups that can be folded away.

use gpui_kit::base::input::InputState;
use gpui_kit::{App, Div, Entity, InteractiveElement as _, SharedString, Stateful, Window, div};
use lazymkv_app_model::review::{Folded, Group, Press};

use super::around::Around;

/// A group as a card. `typed` is the text of its field.
pub fn group(
    group: &Group,
    _typed: Option<&Entity<InputState>>,
    _around: &Around,
    _on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    div().id(SharedString::from(&group.field))
}

/// A list that can be folded away.
pub fn folded(
    _folded: &Folded,
    _around: &Around,
    _on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    div().id("folded")
}
