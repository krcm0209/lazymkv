//! What a window whose top bar the program draws itself needs beside GPUI (the desktop app's design, part 5.2), as far
//! as it can be decided without a call to Windows. `win::top_bar` makes the calls.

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
}
