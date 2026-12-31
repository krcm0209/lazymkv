//! The strip of carpet at the bottom of the page: decoration, so it has neither a role nor an id.

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, Div, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Size, Styled as _, Window, canvas, div, point, px, size,
};
use lazymkv_app_model::layout;

use super::Picture;
use crate::skin::rem;

/// The tile's width and height in the file; it repeats sideways. The strip is at most as high as this, in pixels at
/// 100%.
const TILE: (f32, f32) = (420.0, 112.0);

/// How much of the carpet is seen while the sign is not lit.
const FAINT: f32 = 0.3;

/// All that stands on a page, with the strip of carpet below it.
#[derive(IntoElement)]
pub struct OnCarpet {
    content: AnyElement,
    view: Size<Pixels>,
    picture: Option<Picture>,
    lit: bool,
}

/// The page with the carpet: `content`, and below it the strip, as wide as the page and on the page's own ground. This
/// is all that the page's scrolling element holds, and `view` is the size of that element.
///
/// A page that is longer than the window ends with the strip. On one that fits, the strip is at the bottom of the
/// window and gets the room that is left there: with too little for all of it, it is lower and its drawing smaller, not
/// cut, and with less than that there is none ([`layout::carpet`]). So it never makes a page scroll that fits without
/// it. It is faint unless `lit`.
///
/// Without `picture`, as in a contrast theme, there is never a strip. The page still goes through here then: a screen
/// reader knows each part by its id and those around it, and this is one of them. So nothing on the page changes its
/// id with the theme.
pub fn on_carpet(content: impl IntoElement, view: Size<Pixels>, picture: Option<&Picture>, lit: bool) -> OnCarpet {
    OnCarpet { content: content.into_any_element(), view, picture: picture.cloned(), lit }
}

impl RenderOnce for OnCarpet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let OnCarpet { mut content, view, picture, lit } = self;
        // The content is laid out by itself and before the strip. So its height is known in this drawing already, and
        // the strip is not in it.
        let space = size(AvailableSpace::Definite(view.width), AvailableSpace::MinContent);
        let high = content.layout_as_root(space, window, cx).height;
        let one = rem(1.0).to_pixels(window.rem_size());
        let room = f32::from(view.height - high) / f32::from(one);
        let strip = picture.zip(layout::carpet(room)).map(|(picture, strip)| tiles(picture).h(rem(strip)));
        let strip = strip.map(|strip| if lit { strip } else { strip.opacity(FAINT) });
        let content = canvas(
            move |bounds, window, cx| {
                content.prepaint_at(bounds.origin, window, cx);
                content
            },
            |_, mut content, window, cx| content.paint(window, cx),
        );
        let page = div().flex().flex_col().justify_between().w_full();
        // One that fits is exactly as high as the window, whatever the rounding adds.
        let page = if layout::scrolls(room) { page } else { page.h_full() };
        page.child(content.flex_none().w_full().h(high)).children(strip)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule for the strip's height is in `lazymkv-app-model`, which knows nothing of the drawing.
    #[test]
    fn the_whole_strip_is_as_high_as_the_tile_in_the_file() {
        let (width, height) = TILE;
        assert_eq!(layout::carpet(f32::INFINITY), Some(height));
        let file = include_str!("../../assets/carpet.svg");
        assert!(file.contains(&format!(r#"viewBox="0 0 {width} {height}""#)), "{width} by {height} is not its size");
    }
}
