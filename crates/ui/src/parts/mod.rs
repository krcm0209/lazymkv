//! The parts a page is put together from.

use gpui_kit::{BoxShadow, px};
use lazymkv_app_model::colors::Rgb;

use crate::skin::{Skin, color};

mod answers;
mod around;
mod bar;
mod blocks;
mod bulbs;
mod button;
mod card;
mod carpet;
mod digits;
mod entry;
mod field;
mod fitted;
mod focused;
mod group;
mod live;
mod mark;
mod picture;
mod play_line;
mod running;
mod scrollbar;
mod sign;
mod step_list;
mod steps;
#[cfg(test)]
mod testing;
mod ticket;

pub use answers::{Shown, answers};
pub use around::Around;
pub(crate) use around::{Control, control_row, paragraphs, problem, warned};
pub(crate) use bar::bar;
pub use blocks::blocks;
pub use button::{ButtonKind, button, waiting_button};
pub(crate) use button::{RING, button_row};
pub(crate) use card::{banner, card_heading};
pub use card::{card, paragraph};
pub use carpet::on_carpet;
pub use entry::entry;
pub(crate) use field::typing;
pub use field::{field, new_field};
pub(crate) use focused::can_have_focus;
pub(crate) use group::{folded_while_said, group_while_said};
pub use group::{folded, group};
pub use live::Live;
pub use picture::Picture;
pub use play_line::play_line;
pub(crate) use running::running;
pub use scrollbar::{SCROLLBAR, Scrollbar};
pub use sign::{GLOW_REACH, Sign, sign};
pub use step_list::{ListedStep, step_list};
pub use steps::{checks, steps};
pub use ticket::ticket;

/// The light around a bulb or a card. The sign has a wider one of its own.
fn small_glow(ink: Rgb, opacity: f32, skin: &Skin) -> Vec<BoxShadow> {
    let glow = BoxShadow::new(px(0.0), px(0.0), color(ink).opacity(opacity));
    vec![glow.blur_radius(px(8.0 * skin.factor())).spread_radius(px(3.0 * skin.factor()))]
}
