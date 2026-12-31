//! What the page and its parts work out from the room they get: what stands beside each other, how large the letters on
//! the sign are, how many bulbs stand in a row, where the scrollbar's thumb is, and how far the page goes to show
//! something.

/// From this width of the window on, in pixels at 100%, the digits stand beside the sign's letters, and there are the
/// most bulbs. Below it the digits stand under the letters.
const DIGITS_BESIDE: f32 = 980.0;

/// Below this width, in pixels at 100%, the cards stand in one column.
const CARDS_BESIDE: f32 = 980.0;

/// Below this width, in pixels at 100%, the list of the questions stands above the open one and not at its left
/// (RP-R15).
const LIST_BESIDE: f32 = 980.0;

/// From this width of the window on, in pixels at 100%, two tracks of a question stand beside each other, with the list
/// at their left. Each then has the room for its answers in short lines.
const TRACKS_BESIDE: f32 = 1150.0;

/// Below this width, in pixels at 100%, the pages' buttons are no longer in the bar but in a row of their own below it.
/// When later pages make the bar's row longer, this may grow, but not above 960: a window on one half of a screen that
/// is 1920 wide keeps all of it in the bar (Ruling SH-E44).
const PAGES_IN_BAR: f32 = 640.0;

/// Below this width, in pixels at 100%, only the sign says whether lazymkv runs.
const RUNNING_IN_BAR: f32 = 760.0;

/// Below this width, in pixels at 100%, there are the fewest bulbs.
const FEWEST_BULBS: f32 = 640.0;

/// How high the strip of carpet at the bottom of the page is where there is room for all of it, in pixels at 100%.
const CARPET: f32 = 112.0;

/// The least height of the strip in the room that the page leaves, in pixels at 100%. With less room there is none.
const LEAST_CARPET: f32 = 40.0;

/// What a page can be longer than the window for no other reason than the rounding of its parts, in pixels at 100%.
const HALF_A_PIXEL: f32 = 0.5;

/// Whether the digits stand beside the sign's letters in a window this wide, in pixels at 100%.
pub fn digits_beside(width: f32) -> bool {
    width >= DIGITS_BESIDE
}

/// Whether the cards stand beside each other in a window this wide, in pixels at 100%.
pub fn cards_beside(width: f32) -> bool {
    width >= CARDS_BESIDE
}

/// Whether the list of the questions stands at the left of the open one in a window this wide, in pixels at 100%.
pub fn list_beside(width: f32) -> bool {
    width >= LIST_BESIDE
}

/// Whether two tracks of a question stand beside each other in a window this wide, in pixels at 100%.
pub fn tracks_beside(width: f32) -> bool {
    width >= TRACKS_BESIDE
}

/// Whether the bar has room for the pages' buttons in a window this wide, in pixels at 100%.
pub fn pages_in_bar(width: f32) -> bool {
    width >= PAGES_IN_BAR
}

/// Whether the bar says that lazymkv runs in a window this wide, in pixels at 100%.
pub fn running_in_bar(width: f32) -> bool {
    width >= RUNNING_IN_BAR
}

/// How far the page must go up so that something on it is seen, below zero for down. `part` and `view` are where that
/// and what the window shows of the page begin and end, all in one unit. The page goes no further than it has to. Of
/// something that is higher than the window the beginning is seen.
pub fn into_view(part: (f32, f32), view: (f32, f32)) -> f32 {
    let higher = part.1 - part.0 > view.1 - view.0;
    if higher || part.0 < view.0 { part.0 - view.0 } else { (part.1 - view.1).max(0.0) }
}

/// How many bulbs stand in a row in a window this wide, in pixels at 100% (SP-R15).
pub fn bulbs(width: f32) -> usize {
    if width >= DIGITS_BESIDE {
        40
    } else if width >= FEWEST_BULBS {
        20
    } else {
        10
    }
}

/// Whether the page is longer than the window. `room` is what the window has left below all that stands on the page, in
/// pixels at 100%, and below zero where that is too long. The strip of carpet does not count: if it did, a page could
/// scroll only for its carpet, and the strip come and go from one drawing to the next.
pub fn scrolls(room: f32) -> bool {
    room < -HALF_A_PIXEL
}

/// How high the strip of carpet is, in pixels at 100%, or None where there is none. `room` is that of [`scrolls`]. A
/// page that scrolls ends with all of the strip. One that fits has it at the bottom of the window, in the room that is
/// left.
pub fn carpet(room: f32) -> Option<f32> {
    if scrolls(room) {
        return Some(CARPET);
    }
    (room >= LEAST_CARPET).then(|| room.min(CARPET))
}

/// The sizes that a text on the sign can have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    /// In pixels at 100%, from the largest.
    all: &'static [f32],
    /// How many lines the text may take at each size but the smallest, where it takes as many as it needs.
    lines: usize,
}

/// The sizes of the title.
pub const TITLE: Sizes = Sizes { all: &[72.0, 60.0, 48.0, 38.0], lines: 2 };

/// The sizes of the large digits. The smallest is that of the rows below them.
pub const DIGITS: Sizes = Sizes { all: &[124.0, 100.0, 80.0, 60.0, 42.0], lines: 1 };

impl Sizes {
    /// The size for a text when nothing says how much room there is.
    pub fn largest(&self) -> f32 {
        self.all[0]
    }

    /// The largest size at which `text` keeps to its lines and no word is torn in two. `lines_at` measures: how many
    /// lines a text takes at a size in the room that there is.
    pub fn fitting(&self, text: &str, lines_at: impl Fn(&str, f32) -> usize) -> f32 {
        // Between two Chinese or Japanese signs a line may end, so each of them is a word of its own and is never torn.
        // They begin at this place in Unicode.
        let words = || text.split(|sign: char| sign.is_whitespace() || sign >= '\u{2E80}');
        let fits = |size: f32| lines_at(text, size) <= self.lines && words().all(|word| lines_at(word, size) <= 1);
        let smallest = self.all[self.all.len() - 1];
        self.all.iter().copied().find(|size| fits(*size)).unwrap_or(smallest)
    }
}

/// What a page can be longer than the window for no other reason than that GPUI rounds the heights of its parts.
const ROUNDING: f32 = 0.1;

/// The scrollbar's track, which is as high as the part of the page that the window shows. All lengths are in one unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    view: f32,
    beyond: f32,
    line: f32,
}

impl Track {
    /// The track beside a page of which the window shows `view`, with `beyond` more to scroll to. `line` is what an
    /// arrow key scrolls by. There is no track when the page fits.
    pub fn new(view: f32, beyond: f32, line: f32) -> Option<Track> {
        (view > 0.0 && beyond > ROUNDING).then_some(Track { view, beyond, line })
    }

    /// How long the thumb is.
    pub fn thumb(&self) -> f32 {
        let share = self.view / (self.view + self.beyond);
        (self.view * share).max(self.line).min(self.view)
    }

    /// Where the thumb begins when the page is scrolled this far.
    pub fn top(&self, scrolled: f32) -> f32 {
        self.way() * (scrolled / self.beyond).clamp(0.0, 1.0)
    }

    /// How far the page is scrolled when the thumb was dragged to begin at `top`.
    pub fn dragged(&self, top: f32) -> f32 {
        let way = self.way();
        if way > 0.0 { self.beyond * (top / way).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// How far the page is scrolled after a press at `at`: it goes on by nearly what the window shows, as with Page Up
    /// and Page Down. None when the press is on the thumb.
    pub fn pressed(&self, at: f32, scrolled: f32) -> Option<f32> {
        let top = self.top(scrolled);
        let screen = self.view - self.line;
        let to = if at < top {
            scrolled - screen
        } else if at >= top + self.thumb() {
            scrolled + screen
        } else {
            return None;
        };
        Some(to.clamp(0.0, self.beyond))
    }

    /// How far the thumb can be moved.
    fn way(&self) -> f32 {
        self.view - self.thumb()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digits_and_the_bulbs_go_by_the_windows_width() {
        let found = [1280.0, 980.0, 979.0, 640.0, 639.0, 320.0].map(|width| (digits_beside(width), bulbs(width)));
        assert_eq!(found, [(true, 40), (true, 40), (false, 20), (false, 20), (false, 10), (false, 10)]);
    }

    #[test]
    fn a_narrow_window_has_one_column_and_a_row_for_the_pages() {
        let widths = [1280.0, 980.0, 979.0, 760.0, 759.0, 640.0, 639.0, 320.0];
        assert_eq!(widths.map(cards_beside), [true, true, false, false, false, false, false, false]);
        assert_eq!(widths.map(list_beside), [true, true, false, false, false, false, false, false]);
        assert_eq!(widths.map(tracks_beside), [true, false, false, false, false, false, false, false]);
        assert!(tracks_beside(1150.0) && !tracks_beside(1149.0));
        assert_eq!(widths.map(running_in_bar), [true, true, true, true, false, false, false, false]);
        assert_eq!(widths.map(pages_in_bar), [true, true, true, true, true, true, false, false]);
    }

    #[test]
    fn the_carpet_stands_below_a_long_page_or_in_the_room_that_a_short_one_leaves() {
        for (room, expected) in [
            (-5000.0, Some(112.0)),
            (-112.0, Some(112.0)),
            (-40.0, Some(112.0)),
            (-1.0, Some(112.0)),
            // As long as the window, but for what the rounding can add.
            (-0.5, None),
            (0.0, None),
            (1.0, None),
            (39.9, None),
            (40.0, Some(40.0)),
            (80.0, Some(80.0)),
            (111.5, Some(111.5)),
            (112.0, Some(112.0)),
            (5000.0, Some(112.0)),
        ] {
            assert_eq!(carpet(room), expected, "{room} px of room");
        }
    }

    #[test]
    fn a_page_that_is_longer_only_by_the_rounding_does_not_scroll() {
        let rooms = [-5000.0, -1.0, -0.6, -0.5, -0.1, 0.0, 39.0, 5000.0];
        assert_eq!(rooms.map(scrolls), [true, true, true, false, false, false, false, false]);
    }

    #[test]
    fn the_page_goes_only_as_far_as_it_must_to_show_something() {
        let view = (100.0, 500.0);
        for (part, expected) in [
            ((100.0, 150.0), 0.0),
            ((450.0, 500.0), 0.0),
            ((100.0, 500.0), 0.0),
            // Partly or wholly below what is seen, then above it.
            ((480.0, 530.0), 30.0),
            ((900.0, 950.0), 450.0),
            ((80.0, 130.0), -20.0),
            ((-300.0, -250.0), -400.0),
            // Higher than what is seen: its beginning.
            ((100.0, 700.0), 0.0),
            ((300.0, 900.0), 200.0),
            ((-300.0, 300.0), -400.0),
        ] {
            assert_eq!(into_view(part, view), expected, "{part:?}");
        }
    }

    /// How many lines a text takes in a room this wide, set word by word in letters that are half as wide as high. A
    /// word that is wider than the room is torn, as GPUI does it.
    fn lines_in(room: f32) -> impl Fn(&str, f32) -> usize {
        move |text, size| {
            let most = (room / (size * 0.5)) as usize;
            let (mut lines, mut used) = (1, 0);
            for word in text.split_whitespace().map(|word| word.chars().count()) {
                if used > 0 && used + 1 + word <= most {
                    used += 1 + word;
                    continue;
                }
                lines += usize::from(used > 0) + (word - 1) / most;
                used = (word - 1) % most + 1;
            }
            lines
        }
    }

    #[test]
    fn a_title_gets_the_largest_letters_at_which_two_lines_are_enough() {
        let title = "The Paper Lighthouse";
        assert_eq!(TITLE.largest(), 72.0);
        for (room, expected) in [(720.0, 72.0), (400.0, 72.0), (359.0, 60.0), (299.0, 48.0), (239.0, 38.0)] {
            assert_eq!(TITLE.fitting(title, lines_in(room)), expected, "{room}");
        }
        // Two lines are not enough at any size: the smallest one, with as many as it needs.
        let long = "The Paper Lighthouse, the Seven Quiet Kettles and the Long Winter at Tin Harbour, Part Two";
        assert_eq!(TITLE.fitting(long, lines_in(400.0)), 38.0);
        assert!(lines_in(400.0)(long, 38.0) > 2);
    }

    #[test]
    fn a_word_is_not_torn_in_two_while_smaller_letters_keep_it_whole() {
        assert_eq!(lines_in(300.0)("Lighthouse", 72.0), 2);
        assert_eq!(TITLE.fitting("Lighthouse", lines_in(300.0)), 60.0);
        // No size keeps this one whole, so it is torn at the smallest.
        assert_eq!(TITLE.fitting("Lighthousekeepers", lines_in(300.0)), 38.0);
    }

    /// Between two Japanese or Chinese signs a line may end anywhere, so a line's end there tears nothing.
    #[test]
    fn a_title_without_spaces_may_take_two_lines() {
        assert_eq!(lines_in(300.0)("月の青いやかんと海", 72.0), 2);
        assert_eq!(TITLE.fitting("月の青いやかんと海", lines_in(300.0)), 72.0);
    }

    #[test]
    fn the_digits_stay_on_one_line_while_they_can() {
        assert_eq!(DIGITS.largest(), 124.0);
        for (text, expected) in [("62%", 124.0), ("8:40 PM", 80.0), ("8:40 in the evening", 42.0)] {
            assert_eq!(DIGITS.fitting(text, lines_in(300.0)), expected, "{text}");
        }
    }

    #[test]
    fn a_page_that_fits_has_no_track() {
        assert_eq!(Track::new(600.0, 0.0, 48.0), None);
        // What is left over when GPUI adds up the heights of the page's parts.
        assert_eq!(Track::new(600.0, 0.01, 48.0), None);
        assert_eq!(Track::new(0.0, 100.0, 48.0), None);
        assert!(Track::new(600.0, 1.0, 48.0).is_some());
    }

    #[test]
    fn the_thumb_shows_which_part_of_the_page_is_seen() {
        // A third of the page is seen.
        let track = Track::new(600.0, 1200.0, 48.0).expect("a track");
        assert_eq!(track.thumb(), 200.0);
        assert_eq!([0.0, 600.0, 1200.0].map(|scrolled| track.top(scrolled)), [0.0, 200.0, 400.0]);
        // Never outside the track, whatever GPUI says while the page changes its height.
        assert_eq!([-5.0, 5000.0].map(|scrolled| track.top(scrolled)), [0.0, 400.0]);
    }

    #[test]
    fn the_thumb_of_a_very_long_page_is_still_long_enough_to_press() {
        let track = Track::new(600.0, 60_000.0, 48.0).expect("a track");
        assert_eq!((track.thumb(), track.top(60_000.0)), (48.0, 552.0));
        // A window that is lower than that is all thumb, and there is nowhere to drag it.
        let track = Track::new(40.0, 400.0, 48.0).expect("a track");
        assert_eq!((track.thumb(), track.top(400.0), track.dragged(10.0)), (40.0, 0.0, 0.0));
    }

    #[test]
    fn a_dragged_thumb_takes_the_page_with_it() {
        let track = Track::new(600.0, 1200.0, 48.0).expect("a track");
        assert_eq!([-50.0, 0.0, 200.0, 400.0, 900.0].map(|top| track.dragged(top)), [0.0, 0.0, 600.0, 1200.0, 1200.0]);
    }

    /// As Page Up and Page Down do.
    #[test]
    fn a_press_beside_the_thumb_scrolls_by_nearly_a_window() {
        let track = Track::new(600.0, 1200.0, 48.0).expect("a track");
        // The thumb is from 200 to 400.
        assert_eq!([200.0, 399.0].map(|at| track.pressed(at, 600.0)), [None, None]);
        assert_eq!([199.0, 400.0].map(|at| track.pressed(at, 600.0)), [Some(48.0), Some(1152.0)]);
        // Not beyond the page's ends.
        assert_eq!(track.pressed(0.0, 300.0), Some(0.0));
        assert_eq!(track.pressed(599.0, 900.0), Some(1200.0));
    }
}
