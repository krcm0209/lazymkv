//! A question's answers, of which one can be chosen, or several.

use gpui_kit::{App, Div, ElementId, InteractiveElement as _, SharedString, Stateful, Window, div};

use crate::skin::Skin;

/// An answer as the list shows it. It has no `Debug`, since a movie's title can be in it.
#[derive(Clone)]
pub struct Shown {
    /// What the page knows the answer by. No two in a list have the same.
    pub value: SharedString,
    /// What happens with this answer, beginning with a verb.
    pub head: SharedString,
    /// Why, or what it means.
    pub below: Option<SharedString>,
    /// What stands in a frame at the right, such as that lazymkv would guess this one.
    pub mark: Option<SharedString>,
    /// Whether it is chosen now.
    pub chosen: bool,
}

/// The answers to `question`, one below the other. It draws none of them yet.
pub fn answers(
    id: impl Into<ElementId>,
    _question: &str,
    _several: bool,
    _answers: &[Shown],
    _skin: &Skin,
    _on_choose: impl Fn(&str, bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div().id(id)
}
