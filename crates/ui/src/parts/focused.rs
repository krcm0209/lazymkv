//! What a part looks like that can have the focus and is no button.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Div, FocusHandle, InteractiveElement as _, Stateful, Styled as _, transparent_black};

use super::button::RING;
use crate::skin::{Skin, color, rem};

/// Lets the page give `part` the focus: to show the user what a message was about, or when the button that had it is
/// gone. Then `part` has the focus ring, 3 px wide and 3 px away from what is in it, whose corners are `corner` px
/// round at 100%. As with a button the ring shows only when the keyboard was used last, since a click would else leave
/// one for no reason. With `led`, for what the page has just led the user to, it shows whatever was used (SP-E49). The
/// Tab key does not stop here and goes on to the buttons in it. For a screen reader `part` needs a role and a name too.
pub(crate) fn can_have_focus(
    part: Stateful<Div>,
    focus: &FocusHandle,
    led: bool,
    corner: f32,
    skin: &Skin,
) -> Stateful<Div> {
    let ring = color(skin.look.palette.ring);
    // The margin takes back the room and the ring to the pixel, or `part` would not stand where it does without them.
    let half = skin.whole(RING / 2.0);
    part.track_focus(focus)
        // Only the page gives it the focus. GPUI would do so at a press of any mouse button on its text, too.
        .on_any_mouse_down(|_, window, _| window.prevent_default())
        // The ring is there all the time and only turns visible, so nothing moves.
        .m(-(half * 2.0))
        .p(half)
        .border(half)
        .border_color(transparent_black())
        .rounded(rem(corner + RING))
        .focus_visible(move |style| style.border_color(ring))
        .when(led, |part| part.focus(move |style| style.border_color(ring)))
}
