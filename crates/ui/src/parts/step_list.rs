//! The steps of something that is done one after the other, such as the questions of a movie.

use gpui_kit::{App, Div, InteractiveElement as _, SharedString, Stateful, Window, div};

use crate::skin::Skin;

/// A step as the list shows it. It has no `Debug`, since a movie's title can be in it.
#[derive(Clone)]
pub struct ListedStep {
    /// What the step is about.
    pub name: SharedString,
    /// How it is with the step, in a few words.
    pub under: SharedString,
    /// Whether this is the step that is shown now.
    pub now: bool,
    /// Whether it is done.
    pub done: bool,
    /// Whether the user can go to it.
    pub can_go: bool,
}

/// The steps, one below the other. It draws none of them yet.
pub fn step_list(
    _name: &str,
    _steps: &[ListedStep],
    _skin: &Skin,
    _on_go: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div().id("steps")
}
