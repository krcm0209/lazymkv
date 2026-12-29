//! The small pictures beside words. The words say the same, so a picture has neither a role nor an id.

use gpui_kit::{
    Bounds, Canvas, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, StrokeOptions, Styled as _, Window, canvas,
    fill, point, size, transparent_black,
};
use lazymkv_app_model::colors::Rgb;

use crate::skin::{color, rem};

/// How wide and high the place is that the pictures are drawn in, in units of its own.
const PLACE: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// A check mark.
    Check,
    /// A circle with a triangle in it, as on a button that plays a movie.
    Play,
    /// An empty circle.
    Circle,
}

/// This picture, `side` pixels wide and high at 100%. `line` is how wide its lines are, in units of its place.
pub(super) fn mark(mark: Mark, side: f32, line: f32, ink: Rgb) -> Canvas<()> {
    canvas(|_, _, _| (), move |bounds, (), window, _| paint(mark, line, ink, bounds, window))
        .flex_none()
        .w(rem(side))
        .h(rem(side))
}

fn paint(mark: Mark, line: f32, ink: Rgb, bounds: Bounds<Pixels>, window: &mut Window) {
    let ink = color(ink);
    let unit = bounds.size.width / PLACE;
    let place = |(x, y): (f32, f32)| point(bounds.left() + unit * x, bounds.top() + unit * y);
    let through = |mut path: PathBuilder, places: [(f32, f32); 3], closed: bool| {
        path.move_to(place(places[0]));
        path.line_to(place(places[1]));
        path.line_to(place(places[2]));
        if closed {
            path.close();
        }
        // Only a path without a size or with a number that is none is an error.
        path.build().ok()
    };
    let path = match mark {
        Mark::Check => {
            let line_width = f32::from(unit * line);
            let (line_cap, line_join) = (LineCap::Round, LineJoin::Round);
            let style = StrokeOptions { line_width, line_cap, line_join, ..Default::default() };
            let pen = PathBuilder::default().with_style(PathStyle::Stroke(style));
            through(pen, [(4.0, 12.5), (9.2, 17.7), (20.0, 7.0)], false)
        }
        Mark::Play => through(PathBuilder::fill(), [(9.6, 8.2), (9.6, 15.8), (15.6, 12.0)], true),
        Mark::Circle => None,
    };
    if let Some(path) = path {
        window.paint_path(path, ink);
    }
    if mark != Mark::Check {
        // The line's middle is 8.4 from the center.
        let radius = 8.4 + line / 2.0;
        let corner = place((PLACE / 2.0 - radius, PLACE / 2.0 - radius));
        let side = unit * (2.0 * radius);
        let circle = Bounds { origin: corner, size: size(side, side) };
        let ring = fill(circle, transparent_black()).corner_radii(side / 2.0).border_widths(unit * line);
        window.paint_quad(ring.border_color(ink));
    }
}
