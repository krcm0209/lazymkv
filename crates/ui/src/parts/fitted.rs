//! A text in the largest letters that its room allows.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    SharedString, TextStyle, Window, WrappedLine, px, size,
};
use lazymkv_app_model::layout::Sizes;

use crate::skin::rem;

/// A text whose letters are as large as its room allows. GPUI's own text has one size, and only the layout knows the
/// room. It fills the width of the element around it, and takes its font, color and line height, not its text size. It
/// has no id, so a screen reader hears nothing of it: the element around it has the role and the name.
pub(super) struct Fitted {
    text: SharedString,
    sizes: Sizes,
}

impl Fitted {
    pub(super) fn new(text: impl Into<SharedString>, sizes: Sizes) -> Fitted {
        Fitted { text: text.into(), sizes }
    }
}

/// What the layout leaves for the drawing.
pub(super) struct Measured {
    /// GPUI has the style of the elements around only during the layout.
    style: TextStyle,
    /// The last width that the text was measured in.
    room: Rc<Cell<Option<Pixels>>>,
}

/// A text set in lines.
pub(super) struct Lines {
    lines: Vec<WrappedLine>,
    line_height: Pixels,
}

impl Lines {
    /// This text in a room this wide, or on one line where nothing says how wide it is.
    fn new(text: &SharedString, sizes: Sizes, style: &TextStyle, room: Option<Pixels>, window: &Window) -> Lines {
        let rem_size = window.rem_size();
        let set = |text: SharedString, size: f32| -> Vec<WrappedLine> {
            let runs = [style.to_run(text.len())];
            let lines = window.text_system().shape_text(text, rem(size).to_pixels(rem_size), &runs, room, None);
            lines.map(|lines| lines.into_iter().collect()).unwrap_or_default()
        };
        // GPUI sets each line of the text by itself, and says where it had to break it.
        let count = |lines: Vec<WrappedLine>| lines.iter().map(|line| line.wrap_boundaries().len() + 1).sum::<usize>();
        let size = match room {
            Some(_) => sizes.fitting(text, |text, size| count(set(SharedString::from(text), size))),
            None => sizes.largest(),
        };
        let font_size = rem(size).to_pixels(rem_size);
        let line_height = window.pixel_snap(style.line_height.to_pixels(font_size.into(), rem_size));
        Lines { lines: set(text.clone(), size), line_height }
    }

    fn width(&self) -> Pixels {
        self.lines.iter().fold(px(0.0), |widest, line| widest.max(line.size(self.line_height).width))
    }

    fn height(&self) -> Pixels {
        self.lines.iter().fold(px(0.0), |height, line| height + line.size(self.line_height).height)
    }
}

impl Element for Fitted {
    type RequestLayoutState = Measured;
    type PrepaintState = Lines;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, Measured) {
        let measured = Measured { style: window.text_style(), room: Rc::new(Cell::new(None)) };
        let (text, sizes) = (self.text.clone(), self.sizes);
        let (style, last_room) = (measured.style.clone(), measured.room.clone());
        let layout = window.request_measured_layout(Default::default(), move |known, available, window, _| {
            let room = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            if room.is_some() {
                last_room.set(room);
            }
            let lines = Lines::new(&text, sizes, &style, room, window);
            size(room.unwrap_or_else(|| lines.width()), lines.height())
        });
        (layout, measured)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        measured: &mut Measured,
        window: &mut Window,
        _: &mut App,
    ) -> Lines {
        // GPUI rounds the bounds to whole pixels of the screen. In a room that is wider or narrower by that the lines
        // could break in other places, and no longer have the height that the layout gave them.
        let width = bounds.size.width;
        let room = measured.room.get().filter(|room| (*room - width).abs() <= px(1.0)).unwrap_or(width);
        Lines::new(&self.text, self.sizes, &measured.style, Some(room), window)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        measured: &mut Measured,
        lines: &mut Lines,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut place = bounds.origin;
        for line in &lines.lines {
            // A letter that cannot be drawn is an error. GPUI's own text goes on after it too.
            let _ = line.paint(place, lines.line_height, measured.style.text_align, Some(bounds), window, cx);
            place.y += line.size(lines.line_height).height;
        }
    }
}
