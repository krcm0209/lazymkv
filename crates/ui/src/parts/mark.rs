//! The small pictures beside words. The words say the same, so a picture has neither a role nor an id.

use gpui_kit::{
    Bounds, Canvas, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, StrokeOptions, Styled as _, Window, canvas,
    fill, point, px, size, transparent_black,
};
use lazymkv_app_model::colors::Rgb;

use crate::skin::{color, rem};

/// How wide and high the place is that the pictures are drawn in, in units of its own.
const PLACE: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// A check mark.
    Check,
    /// A circle with a triangle in it.
    Play,
    /// A triangle alone, on a button that plays a video.
    Triangle,
    /// An empty circle.
    Circle,
    /// A short line.
    Dash,
    /// A triangle with an exclamation mark in it.
    Warning,
    /// The sign on a button that switches something on and off.
    Power,
    /// The head of an arrow to the right: a list that is folded away.
    Closed,
    /// The head of an arrow down: the same list while it is open.
    Open,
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
    let along = |path: &mut PathBuilder, places: &[(f32, f32)]| {
        for (at, &next) in places.iter().enumerate() {
            if at == 0 { path.move_to(place(next)) } else { path.line_to(place(next)) }
        }
    };
    let (line_cap, line_join) = (LineCap::Round, LineJoin::Round);
    let style = StrokeOptions { line_width: f32::from(unit * line), line_cap, line_join, ..Default::default() };
    let mut pen = PathBuilder::default().with_style(PathStyle::Stroke(style));
    let path = match mark {
        Mark::Check => {
            along(&mut pen, &[(4.0, 12.5), (9.2, 17.7), (20.0, 7.0)]);
            Some(pen)
        }
        Mark::Play => {
            let mut triangle = PathBuilder::fill();
            along(&mut triangle, &[(9.6, 8.2), (9.6, 15.8), (15.6, 12.0)]);
            triangle.close();
            Some(triangle)
        }
        Mark::Triangle => {
            along(&mut pen, &[(7.0, 4.5), (19.0, 12.0), (7.0, 19.5)]);
            pen.close();
            Some(pen)
        }
        Mark::Circle => None,
        Mark::Dash => {
            along(&mut pen, &[(6.0, 12.0), (18.0, 12.0)]);
            Some(pen)
        }
        Mark::Warning => {
            along(&mut pen, &[(12.0, 3.2), (22.0, 20.5), (2.0, 20.5)]);
            pen.close();
            along(&mut pen, &[(12.0, 10.0), (12.0, 14.6)]);
            Some(pen)
        }
        Mark::Power => {
            along(&mut pen, &[(12.0, 3.0), (12.0, 11.0)]);
            pen.move_to(place((6.6, 6.6)));
            // The long way round, below the line.
            pen.arc_to(point(unit * 8.0, unit * 8.0), px(0.0), true, false, place((17.4, 6.6)));
            Some(pen)
        }
        Mark::Closed => {
            along(&mut pen, &[(9.0, 5.0), (16.0, 12.0), (9.0, 19.0)]);
            Some(pen)
        }
        Mark::Open => {
            along(&mut pen, &[(5.0, 9.0), (12.0, 16.0), (19.0, 9.0)]);
            Some(pen)
        }
    };
    // Only a path without a size or with a number that is none is an error.
    if let Some(path) = path.and_then(|path| path.build().ok()) {
        window.paint_path(path, ink);
    }
    // A circle whose outer edge is this far from its middle.
    let circle = |middle: (f32, f32), radius: f32| {
        let side = unit * (2.0 * radius);
        let bounds = Bounds { origin: place((middle.0 - radius, middle.1 - radius)), size: size(side, side) };
        fill(bounds, transparent_black()).corner_radii(side / 2.0)
    };
    match mark {
        // The line's middle is 8.4 from the center.
        Mark::Play | Mark::Circle => {
            let ring = circle((PLACE / 2.0, PLACE / 2.0), 8.4 + line / 2.0).border_widths(unit * line);
            window.paint_quad(ring.border_color(ink));
        }
        // The dot below the exclamation mark's line.
        Mark::Warning => window.paint_quad(circle((12.0, 17.65), line / 2.0).background(ink)),
        Mark::Check | Mark::Triangle | Mark::Dash | Mark::Power | Mark::Closed | Mark::Open => {}
    }
}
