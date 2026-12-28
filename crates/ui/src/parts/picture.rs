//! A drawing of the app's own, made at the exact size it is shown at. GPUI's `img()` makes it once, at twice the size
//! the file names, so it would blur on a large scale.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{App, Bounds, Corners, DevicePixels, Pixels, RenderImage, Size, SvgSize, Window, point, px, size};

/// An SVG file, and what was last made from it. The view keeps it, so that it is made again only when its size in
/// device pixels changes. A clone shares what was made.
#[derive(Clone)]
pub struct Picture {
    svg: &'static [u8],
    made: Rc<RefCell<Option<Made>>>,
}

struct Made {
    size: Size<DevicePixels>,
    /// None when GPUI could not draw it. That is kept as well, so that it is not tried again for every frame.
    image: Option<Arc<RenderImage>>,
}

impl Picture {
    /// The picture in this SVG file.
    pub fn new(svg: &'static [u8]) -> Picture {
        Picture { svg, made: Rc::default() }
    }

    /// Paints the picture over these bounds, rounded to whole device pixels. The drawings are the app's own and
    /// `tests/drawings.rs` makes each, so one that cannot be made is a mistake in the file: a debug build stops there,
    /// and in a release the place stays empty.
    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let scale = window.scale_factor();
        let whole = |length: Pixels| (f32::from(length) * scale).round();
        let (width, height) = (whole(bounds.size.width), whole(bounds.size.height));
        if width < 1.0 || height < 1.0 {
            return;
        }
        let image = self.made_at(size(DevicePixels(width as i32), DevicePixels(height as i32)), cx);
        debug_assert!(image.is_some(), "GPUI cannot draw a picture of the app's own, {width} by {height}");
        let Some(image) = image else {
            return;
        };
        let place = Bounds {
            origin: point(px(whole(bounds.origin.x) / scale), px(whole(bounds.origin.y) / scale)),
            size: size(px(width / scale), px(height / scale)),
        };
        // An error means that the window's graphics are gone; GPUI draws everything again once they are back.
        let _ = window.paint_image(place, place, Corners::default(), image, 0, false);
    }

    fn made_at(&self, size: Size<DevicePixels>, cx: &App) -> Option<Arc<RenderImage>> {
        if let Some(made) = self.made.borrow().as_ref()
            && made.size == size
        {
            return made.image.clone();
        }
        let renderer = cx.svg_renderer();
        let svg = renderer.parse_svg(self.svg);
        let image = svg.and_then(|svg| renderer.render_parsed(&svg, SvgSize::ExactSize(size))).ok();
        self.made.replace(Some(Made { size, image: image.clone() }));
        image
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    fn device(width: i32, height: i32) -> Size<DevicePixels> {
        size(DevicePixels(width), DevicePixels(height))
    }

    #[gpui_kit::test]
    fn a_picture_is_made_again_only_for_another_size(cx: &mut TestAppContext) {
        let picture = Picture::new(include_bytes!("../../assets/carpet.svg"));
        cx.update(|cx| {
            let first = picture.made_at(device(105, 28), cx).expect("GPUI draws it");
            let again = picture.clone().made_at(device(105, 28), cx).expect("it is kept");
            assert!(Arc::ptr_eq(&first, &again));
            let larger = picture.made_at(device(210, 56), cx).expect("GPUI draws it larger");
            assert!(!Arc::ptr_eq(&first, &larger));
            assert_eq!(larger.size(0), device(210, 56));
        });
    }

    #[gpui_kit::test]
    fn a_failure_is_kept_for_its_size(cx: &mut TestAppContext) {
        let picture = Picture::new(b"not a drawing");
        cx.update(|cx| {
            assert!(picture.made_at(device(105, 28), cx).is_none());
            let kept = picture.made.borrow();
            assert!(kept.as_ref().is_some_and(|made| made.size == device(105, 28) && made.image.is_none()));
        });
    }
}
