//! What a window whose top bar the program draws itself needs beside GPUI (the desktop app's design, part 5.2), as far
//! as it can be decided without a call to Windows. `win::top_bar` makes the calls.

use std::cell::Cell;

/// Answers of a window to the question which part of it is at a place of the screen (`WM_NCHITTEST`): the edge at its
/// top and the corner beside it, where the mouse changes the window's size, and the three buttons.
pub(crate) const TOP: isize = 12;
pub(crate) const TOP_RIGHT: isize = 14;
pub(crate) const MINIMIZE: isize = 8;
pub(crate) const MAXIMIZE: isize = 9;
pub(crate) const CLOSE: isize = 20;

/// The part of the window at a place for which GPUI says `first`. Where the window does not fill the screen, GPUI
/// calls a strip along the top the edge, over the window's buttons too. Windows' own bar gives the buttons all of
/// their box, and so does this. `below` asks GPUI for the same place moved below the strip.
pub(crate) fn part_at(first: isize, below: impl FnOnce() -> isize) -> isize {
    if !matches!(first, TOP | TOP_RIGHT) {
        return first;
    }
    match below() {
        button @ (MINIMIZE | MAXIMIZE | CLOSE) => button,
        _ => first,
    }
}

/// `place` moved down by `pixels`. A message holds a place of the screen in one number: 16 bits from the left and
/// above them 16 bits from the top, each of them signed, since a screen can be to the left of the main one or above it.
pub(crate) fn moved_down(place: isize, pixels: i32) -> isize {
    let bits = place as u32;
    let top = i32::from((bits >> 16) as i16).saturating_add(pixels);
    let top = top.clamp(i16::MIN.into(), i16::MAX.into()) as u16;
    (u32::from(top) << 16 | bits & 0xFFFF) as isize
}

/// Where Windows puts a window that fills the screen, as its left and top edge, its width and its height. `area` is the
/// screen without the taskbar: its left, top, right and bottom edge. The window's `frame` is outside of it on each
/// side, so that all of what the window draws in is on the screen.
pub(crate) fn filling([left, top, right, bottom]: [i32; 4], frame: i32) -> [i32; 4] {
    [left - frame, top - frame, right - left + 2 * frame, bottom - top + 2 * frame]
}

/// The two kinds of a window's parts for each of which Windows tells apart that the mouse has left it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Area {
    /// The page, and in the bar what is no part of a bar for Windows, such as Help.
    Inside,
    /// The bar's ground, the window's three buttons and its edges.
    Frame,
}

/// The mouse in a window, as far as the window's messages tell of it.
///
/// GPUI asks Windows to tell when the mouse leaves the kind of area where it came in, and takes the answer to mean that
/// it has left the window. When it only went from the page to the bar, or back, nothing in the window answers to it any
/// more until it moves again. After a quick move to Close it rests there, and Close is not lit.
#[derive(Default)]
pub(crate) struct Mouse {
    /// Where its last move was, until Windows says once that it has left.
    last_move: Cell<Option<Area>>,
}

impl Mouse {
    /// The window is told of a move of the mouse there.
    pub(crate) fn moved(&self, area: Area) {
        self.last_move.set(Some(area));
    }

    /// The window is told that the mouse has left an area. For None GPUI is to hear of it. For an area it is not, since
    /// the mouse is still in the window, and Windows is to be asked to tell when it leaves this one.
    ///
    /// That is the area of the last move and not what the window would answer for the mouse's place now, since Windows
    /// goes by that move too: asked for another area it would tell at once that the mouse is not there. Should it do so
    /// all the same, that message goes to GPUI, since no move came between the two. So they never run in a circle.
    pub(crate) fn left(&self, over_the_window: bool) -> Option<Area> {
        self.last_move.take().filter(|_| over_the_window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Other answers of a window: nothing it knows of, its page, its bar, and the edge at its left.
    const OTHERS: [isize; 4] = [0, 1, 2, 10];

    #[test]
    fn a_button_has_the_strip_above_it_too() {
        for edge in [TOP, TOP_RIGHT] {
            for button in [MINIMIZE, MAXIMIZE, CLOSE] {
                assert_eq!(part_at(edge, || button), button);
            }
            // Beside the buttons the strip still changes the window's size.
            for other in [TOP, TOP_RIGHT].into_iter().chain(OTHERS) {
                assert_eq!(part_at(edge, || other), edge);
            }
        }
    }

    #[test]
    fn below_the_strip_the_first_answer_holds_and_is_the_only_one() {
        // The corner to the left has the name beside it and no button.
        for part in [MINIMIZE, MAXIMIZE, CLOSE, 13].into_iter().chain(OTHERS) {
            assert_eq!(part_at(part, || panic!("asked twice for {part}")), part);
        }
    }

    #[test]
    fn a_place_moves_down_on_any_screen() {
        // As Windows makes the number: from 16 bits each, without a sign of its own.
        let place = |left: i16, top: i16| (u32::from(top as u16) << 16 | u32::from(left as u16)) as isize;
        for (left, top, moved) in [(0, 0, 9), (1900, 8, 17), (-5, 40, 49), (-1920, -1080, -1071), (7, -4, 5)] {
            assert_eq!(moved_down(place(left, top), 9), place(left, moved), "{left}, {top}");
        }
        // Not to the other end of the numbers.
        assert_eq!(moved_down(place(3, i16::MAX - 2), 9), place(3, i16::MAX));
    }

    #[test]
    fn a_window_that_fills_the_screen_has_its_frame_outside() {
        // A screen of 1920 by 1080 with a taskbar of 48 at 100%, and one to the left of it at 150%.
        assert_eq!(filling([0, 0, 1920, 1032], 8), [-8, -8, 1936, 1048]);
        assert_eq!(filling([-2560, -200, 0, 1168], 11), [-2571, -211, 2582, 1390]);
    }

    /// Windows and GPUI around a `Mouse`, as far as the mouse's leaving goes.
    #[derive(Default)]
    struct Window {
        mouse: Mouse,
        /// Where Windows saw the mouse last. None is outside of the window, or where something lies over it.
        seen: Option<Area>,
        /// Where Windows is to tell when the mouse leaves. It tells once.
        watched: Option<Area>,
        /// How often it has told and the window has not taken it yet.
        waiting: usize,
        /// Whether the mouse is in the window for GPUI. Only then a button is lit.
        lit: bool,
    }

    impl Window {
        /// The mouse moves, and the window takes the message of that, which can come before those that wait.
        fn moves(&mut self, to: Option<Area>) {
            if self.watched.is_some() && self.watched != to {
                self.watched = None;
                self.waiting += 1;
            }
            self.seen = to;
            if let Some(area) = to {
                self.mouse.moved(area);
                // As GPUI's `start_tracking_mouse`.
                if !self.lit {
                    self.lit = true;
                    self.watch(area);
                }
            }
        }

        /// `TrackMouseEvent`. When the mouse is not in that area by what Windows knows, it tells at once.
        fn watch(&mut self, area: Area) {
            if self.seen == Some(area) {
                self.watched = Some(area);
            } else {
                self.waiting += 1;
            }
        }

        /// The window takes all that waits, also what comes of that.
        fn takes_all(&mut self, over_the_window: bool) {
            let mut taken = 0;
            while self.waiting > 0 {
                self.waiting -= 1;
                taken += 1;
                assert!(taken <= 10, "they run in a circle");
                match self.mouse.left(over_the_window) {
                    Some(area) => self.watch(area),
                    None => self.lit = false,
                }
            }
        }
    }

    #[test]
    fn a_button_is_lit_as_long_as_the_mouse_rests_on_it() {
        use Area::{Frame, Inside};
        let mut window = Window::default();
        // From Help to Close in one jump, back, and out of the window.
        for (to, lit) in [(Some(Inside), true), (Some(Frame), true), (Some(Inside), true), (None, false)] {
            window.moves(to);
            window.takes_all(to.is_some());
            assert_eq!(window.lit, lit, "{to:?}");
        }
    }

    /// Up to five moves in a row, and after each one the window takes what waits or does not come to it.
    #[test]
    fn after_any_moves_the_mouse_is_where_it_is() {
        let steps = [None, Some(Area::Inside), Some(Area::Frame)].map(|to| [(to, true), (to, false)]).concat();
        for moves in 1..=5 {
            for mut number in 0..steps.len().pow(moves) {
                let mut window = Window::default();
                let mut done = Vec::new();
                for _ in 0..moves {
                    let (to, takes) = steps[number % steps.len()];
                    number /= steps.len();
                    done.push((to, takes));
                    window.moves(to);
                    if takes {
                        window.takes_all(to.is_some());
                    }
                }
                window.takes_all(window.seen.is_some());
                assert_eq!(window.lit, window.seen.is_some(), "{done:?}");
            }
        }
    }

    /// The mouse is over the window again when the message is taken, but its move there is not told yet. So Windows
    /// answers at once that it is not there. That answer goes to GPUI, and the move comes next.
    #[test]
    fn a_mouse_that_went_out_and_came_back_is_there_with_its_next_move() {
        for before in [Area::Inside, Area::Frame] {
            for after in [Area::Inside, Area::Frame] {
                let mut window = Window::default();
                window.moves(Some(before));
                window.moves(None);
                window.takes_all(true);
                assert!(!window.lit, "{before:?}");
                window.moves(Some(after));
                window.takes_all(true);
                assert!(window.lit, "{before:?}, then {after:?}");
            }
        }
    }
}
