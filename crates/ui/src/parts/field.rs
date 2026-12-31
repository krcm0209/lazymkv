//! A text field with its name above it.

use gpui_kit::base::input::{Input, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, Div, Entity, InteractiveElement as _, ParentElement as _, Stateful, Window, div,
};

use crate::skin::Skin;

/// The text of a field, which the page keeps for as long as it shows the field. It has neither a role nor a name yet.
pub fn new_field(_label: &str, _hidden: bool, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx))
}

/// A text field. It draws only the line of text yet.
pub fn field(
    state: &Entity<InputState>,
    _label: &str,
    _about: Option<&str>,
    _lines: Vec<AnyElement>,
    _beside: Vec<AnyElement>,
    _skin: &Skin,
) -> Stateful<Div> {
    div().id(("field", state.entity_id())).child(Input::new(state))
}
