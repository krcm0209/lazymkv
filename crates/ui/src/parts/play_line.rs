//! The button that plays a video in the user's own player, and what stands under it.

use gpui_kit::{App, Div, InteractiveElement as _, SharedString, Stateful, Window, div};
use lazymkv_app_model::review::{PlayLine, Press};

use super::around::Around;

/// The button that plays the video of the group `field`.
pub fn play_line(
    field: &str,
    _play: &PlayLine,
    _around: &Around,
    _on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    div().id(SharedString::from(format!("play {field}")))
}
