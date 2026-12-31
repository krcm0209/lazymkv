//! What will happen with the answers so far, at the end of the review page.

use gpui_kit::{App, Div, Window, div};
use lazymkv_app_model::review::{Last, Press};

use super::around::Around;

/// What is said first, a card for each video, what is said last, and what is missing.
pub fn blocks(
    _last: &Last,
    _around: &Around,
    _on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    div()
}
