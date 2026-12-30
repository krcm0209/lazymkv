//! The app's size: Windows' text size and the app's own zoom, which multiply (design part 5.2), and the size of its
//! window.

/// The zoom steps, in percent.
const STEPS: [u16; 6] = [100, 110, 125, 150, 175, 200];

/// The largest text size, which both together do not pass, in percent.
const LARGEST_PERCENT: u16 = 225;

/// The app's own zoom, one of its steps; the default is 100%.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zoom(u16);

impl Default for Zoom {
    fn default() -> Self {
        Zoom(STEPS[0])
    }
}

impl Zoom {
    /// The last step.
    pub const MAX: Zoom = Zoom(STEPS[STEPS.len() - 1]);

    /// The step of `percent`; None when there is no such one.
    pub fn from_percent(percent: u16) -> Option<Zoom> {
        STEPS.contains(&percent).then_some(Zoom(percent))
    }

    /// The same number again.
    pub fn percent(self) -> u16 {
        self.0
    }

    /// The next step up, or this one when it is the last.
    pub fn larger(self) -> Zoom {
        STEPS.into_iter().find(|&step| step > self.0).map_or(self, Zoom)
    }

    /// The next step down, or this one when it is the first.
    pub fn smaller(self) -> Zoom {
        STEPS.into_iter().rev().find(|&step| step < self.0).map_or(self, Zoom)
    }
}

/// What every size is multiplied by: Windows' text size in percent times the zoom, from 1.0 to 2.25.
pub fn factor(text_percent: u32, zoom: Zoom) -> f32 {
    let largest = f32::from(LARGEST_PERCENT) / 100.0;
    let text = text_percent.clamp(100, u32::from(LARGEST_PERCENT)) as f32 / 100.0;
    (text * f32::from(zoom.0) / 100.0).min(largest)
}

/// The window's usual size, in pixels at a scale of 100%, without its frame: its width and height.
const WINDOW: (f32, f32) = (1120.0, 900.0);

/// The smallest size the user can give it.
const LEAST: (f32, f32) = (640.0, 480.0);

/// The room Windows' frame takes beside that: 8 on the left, on the right and at the bottom. It is not seen, but the
/// mouse can move the window's edges there. At the top there is none, since the app draws its own bar.
const FRAME: (f32, f32) = (16.0, 8.0);

/// The sizes a new window gets, each a width and a height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSize {
    /// The size it opens with.
    pub size: (f32, f32),
    /// The smallest size the user can give it.
    pub least: (f32, f32),
}

/// The window's sizes on a screen with this much room beside the taskbar, None when that is not known. With its frame
/// the window is never larger than the screen, not even at its smallest.
pub fn window_size(screen: Option<(f32, f32)>) -> WindowSize {
    let fits = |(width, height): (f32, f32)| match screen {
        Some(room) => (width.min(room.0 - FRAME.0).max(1.0), height.min(room.1 - FRAME.1).max(1.0)),
        None => (width, height),
    };
    WindowSize { size: fits(WINDOW), least: fits(LEAST) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_size_and_zoom_multiply_within_bounds() {
        let normal = Zoom::default();
        assert_eq!(factor(100, normal), 1.0);
        assert_eq!(factor(150, normal.larger().larger()), 1.875); // 150% times 125%
        assert_eq!(factor(225, Zoom::MAX), 2.25);
        assert_eq!(factor(0, normal), 1.0); // a value Windows never writes
        assert_eq!((normal.smaller(), Zoom::MAX.larger()), (normal, Zoom::MAX));
    }

    #[test]
    fn the_window_is_never_larger_than_the_screen() {
        let usual = WindowSize { size: (1120.0, 900.0), least: (640.0, 480.0) };
        assert_eq!(window_size(None), usual);
        assert_eq!(window_size(Some((1920.0, 1040.0))), usual);
        // A PC with 1366 by 768 points, less the taskbar: the frame needs room as well.
        assert_eq!(window_size(Some((1366.0, 728.0))), WindowSize { size: (1120.0, 720.0), ..usual });
        // 1920 by 1080 points at a scale of 300 percent: smaller than the least size.
        assert_eq!(
            window_size(Some((640.0, 344.0))),
            WindowSize { size: (624.0, 336.0), least: (624.0, 336.0) }
        );
        // A size that Windows never gives.
        assert_eq!(window_size(Some((0.0, 0.0))), WindowSize { size: (1.0, 1.0), least: (1.0, 1.0) });
    }

    #[test]
    fn zoom_goes_through_its_steps_and_back() {
        let mut zoom = Zoom::default();
        for expected in [1.1, 1.25, 1.5, 1.75, 2.0] {
            zoom = zoom.larger();
            assert_eq!(factor(100, zoom), expected);
        }
        for expected in [1.75, 1.5, 1.25, 1.1, 1.0] {
            zoom = zoom.smaller();
            assert_eq!(factor(100, zoom), expected);
        }
    }
}
