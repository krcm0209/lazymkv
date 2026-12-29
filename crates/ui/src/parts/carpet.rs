//! The strip of carpet at the bottom of the page: decoration, so it has neither a role nor an id.

use gpui_kit::{
    Bounds, ContainerQuery, ContentMask, Div, InteractiveElement as _, ParentElement as _, Styled as _, canvas,
    container_query, div, point, px, size,
};

use super::Picture;
use crate::skin::rem;

/// The tile's width and height in the file; it repeats sideways. The strip is as high as this, in pixels at 100%.
const TILE: (f32, f32) = (420.0, 112.0);

/// The least height of the strip, in pixels at 100%. With less room there is none.
const LEAST: f32 = 40.0;

/// How much of the carpet is seen while the sign is not lit.
const FAINT: f32 = 0.3;

/// The carpet, as wide as the page and at the bottom of it, on the page's own ground. It is the last child of the
/// page's column and gets the room that the rest leaves in the window, which is none when the page is longer than that.
/// So it never makes the page scroll: with too little room the strip is lower and its drawing smaller, not cut. It is
/// faint unless `lit`.
pub fn carpet(picture: &Picture, lit: bool) -> ContainerQuery {
    let picture = picture.clone();
    let room = container_query(move |room, window, _| {
        let pixels = |length: f32| rem(length).to_pixels(window.rem_size());
        let strip = (room.height >= pixels(LEAST)).then(|| tiles(picture).h(room.height.min(pixels(TILE.1))));
        let strip = strip.map(|strip| if lit { strip } else { strip.opacity(FAINT) });
        div().size_full().flex().flex_col().justify_end().children(strip)
    });
    room.h_auto().flex_grow_1()
}

/// The tiles beside each other, as high as the element.
fn tiles(picture: Picture) -> Div {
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
    div().debug_selector(|| "carpet".into()).flex_none().w_full().child(tiles.size_full())
}
