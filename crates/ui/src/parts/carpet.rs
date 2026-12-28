//! The strip of carpet at the bottom of the page: decoration, so it has neither a role nor an id.

use gpui_kit::{
    Bounds, ContentMask, Div, InteractiveElement as _, ParentElement as _, Styled as _, canvas, div, point, px, size,
};

use super::Picture;
use crate::skin::{Skin, color, rem};

/// The tile's width and height in the file; it repeats sideways.
const TILE: (f32, f32) = (420.0, 112.0);

/// The carpet, as wide as the page and after everything else on it.
pub fn carpet(picture: &Picture, skin: &Skin) -> Div {
    let picture = picture.clone();
    let tiles = canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            // In whole device pixels, so that no line shows between two tiles.
            let scale = window.scale_factor();
            let width = (f32::from(bounds.size.height) * TILE.0 / TILE.1 * scale).round() / scale;
            if width <= 0.0 {
                return;
            }
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let mut left = bounds.origin.x;
                while left < bounds.right() {
                    let origin = point(left, bounds.origin.y);
                    picture.paint(Bounds { origin, size: size(px(width), bounds.size.height) }, window, cx);
                    left += px(width);
                }
            });
        },
    );
    div()
        .debug_selector(|| "carpet".into())
        .flex_none()
        .w_full()
        .h(rem(TILE.1))
        .mt_auto()
        .bg(color(skin.look.palette.carpet))
        .child(tiles.size_full())
}
