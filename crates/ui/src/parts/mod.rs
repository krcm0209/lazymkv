//! The parts a page is put together from.

use gpui_kit::{BoxShadow, px};
use lazymkv_app_model::colors::Rgb;

use crate::skin::{Skin, color};

mod bar;
mod bulbs;
mod button;
mod card;
mod carpet;
mod digits;
mod entry;
mod fitted;
mod live;
mod mark;
mod picture;
mod scrollbar;
mod sign;
mod steps;
#[cfg(test)]
mod testing;
mod ticket;

pub(crate) use bar::bar;
pub(crate) use button::RING;
pub use button::{ButtonKind, button, waiting_button};
pub use card::{card, paragraph};
pub use carpet::carpet;
pub use entry::entry;
pub use live::Live;
pub use picture::Picture;
pub use scrollbar::{SCROLLBAR, Scrollbar};
pub use sign::{GLOW_REACH, Sign, sign};
pub use steps::steps;
pub use ticket::ticket;

/// The light around a bulb or a card. The sign has a wider one of its own.
fn small_glow(ink: Rgb, opacity: f32, skin: &Skin) -> Vec<BoxShadow> {
    let glow = BoxShadow::new(px(0.0), px(0.0), color(ink).opacity(opacity));
    vec![glow.blur_radius(px(8.0 * skin.factor())).spread_radius(px(4.0 * skin.factor()))]
}
