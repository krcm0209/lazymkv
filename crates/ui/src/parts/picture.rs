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
    image: Arc<RenderImage>,
}

impl Picture {
    /// The picture in this SVG file.
    pub fn new(svg: &'static [u8]) -> Picture {
        Picture { svg, made: Rc::default() }
    }

    /// Paints the picture over these bounds, rounded to whole device pixels. The drawings are the app's own and
    /// `tests/drawings.rs` makes each, so only one without any size cannot be made, and there is nothing to paint.
    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let scale = window.scale_factor();
        let whole = |length: Pixels| (f32::from(length) * scale).round();
        let (width, height) = (whole(bounds.size.width), whole(bounds.size.height));
        let Some(image) = self.made_at(size(DevicePixels(width as i32), DevicePixels(height as i32)), cx) else {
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
            return Some(made.image.clone());
        }
        let renderer = cx.svg_renderer();
        let svg = renderer.parse_svg(self.svg).ok()?;
        let image = renderer.render_parsed(&svg, SvgSize::ExactSize(size)).ok()?;
        self.made.replace(Some(Made { size, image: image.clone() }));
        Some(image)
    }
}
