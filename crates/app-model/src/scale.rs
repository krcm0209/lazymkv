//! The app's size: Windows' text size and the app's own zoom, which multiply (design part 5.2).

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
