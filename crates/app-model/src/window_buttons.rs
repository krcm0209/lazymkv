//! The window's own buttons, at the right end of its top bar: their names, their size, and the signs on them in whole
//! pixels of the screen (design part 5.2).

use crate::words;

/// A button of the window itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowButton {
    /// Puts the window away; it stays in the taskbar.
    Minimize,
    /// Makes the window fill the screen.
    Maximize,
    /// Gives a window that fills the screen its old size back.
    Restore,
    /// Closes the window.
    Close,
}

impl WindowButton {
    /// The window's three buttons, from the left.
    pub fn of(maximized: bool) -> [WindowButton; 3] {
        let size = if maximized { WindowButton::Restore } else { WindowButton::Maximize };
        [WindowButton::Minimize, size, WindowButton::Close]
    }

    /// What a screen reader calls it.
    pub fn name(self) -> &'static str {
        match self {
            WindowButton::Minimize => words::MINIMIZE,
            WindowButton::Maximize => words::MAXIMIZE,
            WindowButton::Restore => words::RESTORE,
            WindowButton::Close => words::CLOSE,
        }
    }

    /// The upright and level lines of its sign, none over another. The cross of `Close` has none.
    pub fn lines(self, sign: Sign) -> Vec<Line> {
        let Sign { side, line } = sign;
        let at = |left, top, width, height| Line { left, top, width, height };
        // The edges of a square with this side: the level ones whole, the upright ones between them.
        let square = |left: i32, top: i32, side: i32| {
            let between = side - 2 * line;
            [
                at(left, top, side, line),
                at(left, top + side - line, side, line),
                at(left, top + line, line, between),
                at(left + side - line, top + line, line, between),
            ]
        };
        match self {
            WindowButton::Minimize => vec![at(0, (side - line) / 2, side, line)],
            WindowButton::Maximize => square(0, 0, side).to_vec(),
            WindowButton::Restore => {
                // How far the square behind is to the right and up. Between the two is at least a line's width of room.
                let behind = (2 * line).max(side / 5);
                let front = side - behind;
                let mut lines = square(0, behind, front).to_vec();
                lines.extend([
                    at(behind, 0, front, line),
                    at(side - line, line, line, front - line),
                    // Its other two edges, up to where the front square covers them.
                    at(behind, line, line, behind - line),
                    at(front, front - line, behind - line, line),
                ]);
                lines
            }
            WindowButton::Close => Vec::new(),
        }
    }
}

/// A button's width and height in pixels at 100%.
const SIZE: (f32, f32) = (48.0, 44.0);

/// The buttons grow with the text up to this factor. Larger ones would leave a narrow window no room for the name.
const LARGEST: f32 = 1.5;

/// The side of a sign's square, in pixels at 100%.
const SIDE: f32 = 12.0;

/// The width of a sign's lines, in pixels at 100%. The slanted ones of the cross have exactly this.
pub const LINE_WIDTH: f32 = 1.3;

/// The width and height of each button, in pixels, where text is this many times its usual size.
pub fn size_at(factor: f32) -> (f32, f32) {
    let factor = factor.min(LARGEST);
    (SIZE.0 * factor, SIZE.1 * factor)
}

/// The size of a sign, in pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sign {
    /// The side of its square.
    pub side: i32,
    /// The width of its level and upright lines.
    pub line: i32,
}

impl Sign {
    /// The sign's size where text is `factor` times its usual size, on a screen with this scale. It grows with the text
    /// without a limit.
    pub fn at(factor: f32, scale: f32) -> Sign {
        let pixels = |length: f32| ((length * factor * scale).round() as i32).max(1);
        Sign { side: pixels(SIDE), line: pixels(LINE_WIDTH) }
    }
}

/// A line of a sign, in pixels of the screen, from the left and the top of the sign's square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// Its left edge.
    pub left: i32,
    /// Its upper edge.
    pub top: i32,
    /// How wide it is.
    pub width: i32,
    /// How high it is.
    pub height: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words;

    /// The screen's scales that Windows offers most, each with the side and the line of a sign at a text size of 100%.
    const SCALES: [(f32, i32, i32); 4] = [(1.0, 12, 1), (1.25, 15, 2), (1.5, 18, 2), (2.0, 24, 3)];

    /// The signs that are made of upright and level lines.
    const LEVEL: [WindowButton; 3] = [WindowButton::Minimize, WindowButton::Maximize, WindowButton::Restore];

    /// How often each pixel of the sign's square is painted, by rows.
    fn painted(button: WindowButton, sign: Sign) -> Vec<Vec<u32>> {
        let mut rows = vec![vec![0; sign.side as usize]; sign.side as usize];
        for line in button.lines(sign) {
            assert!(line.width > 0 && line.height > 0, "{button:?}, {sign:?}: {line:?}");
            for row in line.top..line.top + line.height {
                for column in line.left..line.left + line.width {
                    rows[row as usize][column as usize] += 1; // stops at a pixel that is outside the square
                }
            }
        }
        rows
    }

    fn drawn(button: WindowButton, sign: Sign) -> Vec<String> {
        let row = |row: &Vec<u32>| row.iter().map(|&times| if times == 0 { '.' } else { '#' }).collect();
        painted(button, sign).iter().map(row).collect()
    }

    #[test]
    fn a_maximized_window_offers_its_old_size_in_place_of_the_largest() {
        let names = |maximized| WindowButton::of(maximized).map(WindowButton::name);
        assert_eq!(names(false), [words::MINIMIZE, words::MAXIMIZE, words::CLOSE]);
        assert_eq!(names(true), [words::MINIMIZE, words::RESTORE, words::CLOSE]);
        assert_eq!(names(false), ["Minimize", "Maximize", "Close"]);
        assert_eq!(words::RESTORE, "Restore");
    }

    #[test]
    fn the_buttons_stop_growing_and_their_signs_do_not() {
        for (factor, size, side) in
            [(1.0, (48.0, 44.0), 12), (1.25, (60.0, 55.0), 15), (1.5, (72.0, 66.0), 18), (2.25, (72.0, 66.0), 27)]
        {
            assert_eq!(size_at(factor), size, "{factor}");
            assert_eq!(Sign::at(factor, 1.0).side, side, "{factor}");
        }
        // Text and screen both at their largest: the sign still has room on its button.
        assert_eq!(Sign::at(2.25, 3.0).side, 81);
        assert!(81.0 < 66.0 * 3.0);
    }

    #[test]
    fn the_signs_are_whole_pixels_at_every_scale() {
        for (scale, side, line) in SCALES {
            let sign = Sign::at(1.0, scale);
            assert_eq!(sign, Sign { side, line }, "{scale}");
            for button in LEVEL {
                let painted = painted(button, sign);
                // No line lies over another, so the sign has one color.
                assert!(painted.iter().flatten().all(|&times| times <= 1), "{button:?} at {scale}");
                // Between the lines there is room.
                assert!(painted.iter().flatten().any(|&times| times == 0), "{button:?} at {scale}");
            }
        }
        // As small as nobody has it: still a line.
        assert_eq!(Sign::at(1.0, 0.1), Sign { side: 1, line: 1 });
    }

    #[test]
    fn the_signs_look_as_in_the_drawing() {
        let sign = Sign::at(1.0, 1.0);
        let (empty, full) = (".".repeat(12), "#".repeat(12));
        let mut expected = vec![empty.clone(); 12];
        expected[5] = full.clone();
        assert_eq!(drawn(WindowButton::Minimize, sign), expected);

        let mut expected = vec![format!("#{}#", ".".repeat(10)); 12];
        (expected[0], expected[11]) = (full.clone(), full);
        assert_eq!(drawn(WindowButton::Maximize, sign), expected);

        // The front square whole, and of the one behind it what is not covered.
        assert_eq!(drawn(WindowButton::Restore, sign), [
            "..##########",
            "..#........#",
            "##########.#",
            "#........#.#",
            "#........#.#",
            "#........#.#",
            "#........#.#",
            "#........#.#",
            "#........#.#",
            "#........###",
            "#........#..",
            "##########..",
        ]);

        // The cross is slanted.
        assert_eq!(WindowButton::Close.lines(sign), []);
    }
}
