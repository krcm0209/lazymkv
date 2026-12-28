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

/// What GPUI is told before it is asked for the part of the window at `asked`: that the mouse moved there. It is the
/// place as `WM_MOUSEMOVE` holds it, which counts from `corner`, the corner of what the window draws in. None when the
/// mouse is not at the place that is asked for.
///
/// GPUI does not go by the place it is asked for but by the last move of the mouse that it was told of, and Windows
/// asks first and tells after. So the answer would be for the place before. When the mouse rests after one move from
/// the window's top edge to Maximize, Windows would go on taking its place for the edge: the arrows stay, and the
/// places to snap the window to do not come.
///
/// Not every question is one at which GPUI may be told: `Mouse::may_be_told` decides that.
pub(crate) fn move_before(asked: isize, mouse: (i32, i32), corner: (i32, i32)) -> Option<isize> {
    (place_in(asked) == mouse).then(|| as_message(mouse.0 - corner.0, mouse.1 - corner.1))
}

/// The place that a message holds in one number: 16 bits from the left and above them 16 bits from the top, each of
/// them signed, since a screen can be to the left of the main one or above it.
pub(crate) fn place_in(message: isize) -> (i32, i32) {
    let bits = message as u32;
    (i32::from(bits as i16), i32::from((bits >> 16) as i16))
}

/// The number for a place that a message holds. What is too far for it becomes the farthest place.
pub(crate) fn as_message(left: i32, top: i32) -> isize {
    let bits = |length: i32| u32::from(length.clamp(i16::MIN.into(), i16::MAX.into()) as u16);
    (bits(top) << 16 | bits(left)) as isize
}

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

/// `place`, as a message holds it, moved down by `pixels`.
pub(crate) fn moved_down(place: isize, pixels: i32) -> isize {
    let (left, top) = place_in(place);
    as_message(left, top.saturating_add(pixels))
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

/// Where the mouse is by a message of this number: a move of it or a press of one of its buttons, for which Windows has
/// one row of numbers for each kind. None for any other message, also for the wheel's, which goes to the window that
/// has the keyboard.
pub(crate) const fn area_of(message: u32) -> Option<Area> {
    match message {
        0x0200..=0x0209 | 0x020B..=0x020D => Some(Area::Inside),
        0x00A0..=0x00A9 | 0x00AB..=0x00AD => Some(Area::Frame),
        _ => None,
    }
}

/// The mouse in a window, as far as the window's messages tell of it.
///
/// GPUI asks Windows to tell when the mouse leaves the kind of area where it came in, and takes the answer to mean that
/// it has left the window. When it only went from the page to the bar, or back, nothing in the window answers to it any
/// more until it moves again. After a quick move to Close it rests there, and Close is not lit.
#[derive(Default)]
pub(crate) struct Mouse {
    /// Where its last message was, until Windows says once that it has left.
    last: Cell<Option<Area>>,
    /// Whether the window looks for the mouse just now.
    sought: Cell<bool>,
}

impl Mouse {
    /// The window is told of the mouse there: of a move, or of a button that is pressed or let go. A press can be the
    /// first message from an area, when what is under the resting mouse has changed, or the answer before was late.
    pub(crate) fn is_in(&self, area: Area) {
        self.last.set(Some(area));
    }

    /// The window is told that the mouse has left an area. For None GPUI is to hear of it. For an area it is not, since
    /// the mouse is still in the window, and Windows is to be asked to tell when it leaves this one.
    ///
    /// That is the area of the mouse's last message and not what the window would answer for its place now, since
    /// Windows goes by that message too: asked for another area it would tell at once that the mouse is not there.
    /// Should it do so all the same, that goes to GPUI, since no message of the mouse came between. So they do not run
    /// in a circle, as long as GPUI is told of no move meanwhile (`may_be_told`).
    pub(crate) fn left(&self, over_the_window: bool) -> Option<Area> {
        self.last.take().filter(|_| over_the_window)
    }

    /// Looks whether the mouse is over the window, as `finds` says. For that Windows asks the window for the part at
    /// the mouse's place, though no message of the mouse comes next.
    pub(crate) fn look(&self, finds: impl FnOnce() -> bool) -> bool {
        let before = self.sought.replace(true);
        let found = finds();
        self.sought.set(before);
        found
    }

    /// Whether GPUI may be told of the mouse (`move_before`) when the window is asked for the part at a place. It may
    /// ahead of a message of the mouse, where Windows asks on the window's own thread, and with no button down. When
    /// it is not told, it answers for the place before until that message comes, as it does without all this.
    ///
    /// - While the window looks for the mouse because it has left an area, GPUI would ask Windows to tell when it
    ///   leaves the page. If Windows does not have it there yet, it tells at once. Then the window looks again, and so
    ///   on without end. Windows hands out what it tells before the mouse's and the keyboard's messages, so the window
    ///   would take neither.
    /// - Another thread, so mostly another program, can ask while GPUI draws or tells a screen reader what is new. GPUI
    ///   cannot take a move then, but keeps its place, and drops the message of the real move as a repeat.
    /// - The move that GPUI is told of says that no button is down. While one is, a scrollbar or a selection of text
    ///   would take it as let go.
    pub(crate) fn may_be_told(&self, by_another_thread: bool, button_down: bool) -> bool {
        !by_another_thread && !button_down && !self.sought.get()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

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
    fn gpui_is_told_of_the_mouse_before_it_is_asked_for_its_place() {
        // The screen's place of the mouse, the window's corner, and the mouse's place in the window.
        for (mouse, corner, inside) in [
            ((900, 42), (100, 40), (800, 2)),
            ((-1500, -300), (-1920, -340), (420, 40)),
            // On the frame to the left of what the window draws in.
            ((97, 300), (100, 40), (-3, 260)),
        ] {
            let asked = as_message(mouse.0, mouse.1);
            assert_eq!(move_before(asked, mouse, corner), Some(as_message(inside.0, inside.1)), "{mouse:?}");
            // Another program asks for a place, or the mouse has moved on, of which Windows tells next.
            for beside in [(mouse.0 + 1, mouse.1), (mouse.0, mouse.1 - 1)] {
                assert_eq!(move_before(asked, beside, corner), None, "{beside:?}");
            }
        }
    }

    /// A window as GPUI answers for it: its strip by the place that is asked for, and all below by the last place that
    /// it was told of. Its corner is at 100, 40, Help is from 200, the bar's ground from 400 and Maximize from 1000.
    struct Told(Cell<(i32, i32)>);

    impl Told {
        fn answers(&self, asked: isize) -> isize {
            let (_, top) = place_in(asked);
            match self.0.get().0 {
                _ if (0..=8).contains(&(top - 40)) => TOP,
                200..400 => 1,
                1000.. => MAXIMIZE,
                _ => 2,
            }
        }

        /// One move of the mouse, from Windows' question to its message. Gives the answer, by which Windows goes until
        /// the next move.
        fn jumps(&self, inside: (i32, i32)) -> isize {
            let mouse = (100 + inside.0, 40 + inside.1);
            let asked = as_message(mouse.0, mouse.1);
            if let Some(place) = move_before(asked, mouse, (100, 40)) {
                self.0.set(place_in(place));
            }
            let part = part_at(self.answers(asked), || self.answers(moved_down(asked, 9)));
            self.0.set(inside);
            part
        }
    }

    #[test]
    fn one_jump_is_enough_for_the_right_answer() {
        let window = Told(Cell::new((500, 2)));
        // From the top edge of the bar's ground to the top of Maximize, to Help, to the ground, and to the edge again.
        let jumps = [(1020, 2), (300, 20), (500, 20), (1020, 20), (500, 2)];
        assert_eq!(jumps.map(|place| window.jumps(place)), [MAXIMIZE, 1, 2, MAXIMIZE, TOP]);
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
        mouse: Rc<Mouse>,
        /// Where Windows saw the mouse last. None is outside of the window, or where something lies over it.
        seen: Option<Area>,
        /// Where Windows is to tell when the mouse leaves. It tells once.
        watched: Option<Area>,
        /// How often it has told and the window has not taken it yet.
        waiting: usize,
        /// Whether the mouse is in the window for GPUI. Only then a button is lit.
        lit: bool,
        /// Whether GPUI was not told of a move before Windows went by the answer (`move_before`), since the mouse had
        /// moved on already.
        late: bool,
        /// Whether Windows' own part of the bar asks too to be told when the mouse leaves it.
        two_watch: bool,
    }

    impl Window {
        /// The mouse moves, and the window takes the message of that, which can come before those that wait.
        fn moves(&mut self, to: Option<Area>) {
            if to.is_some() && !self.late {
                self.is_asked();
            }
            self.is_seen(to);
            if let Some(area) = to {
                self.mouse.is_in(area);
                self.gpui_hears_of_a_move(area);
                if self.two_watch && area == Area::Frame {
                    self.watch(area);
                }
            }
        }

        /// The window is asked on its own thread for the part at the mouse's place, with no button down.
        fn is_asked(&mut self) {
            if self.mouse.may_be_told(false, false) {
                self.gpui_hears_of_a_move(Area::Inside);
            }
        }

        /// To find the mouse, Windows asks the window, when nothing lies over it there.
        fn looks(&mut self, over_the_window: bool) -> bool {
            let mouse = Rc::clone(&self.mouse);
            mouse.look(|| {
                if over_the_window {
                    self.is_asked();
                }
                over_the_window
            })
        }

        /// As GPUI's `start_tracking_mouse`.
        fn gpui_hears_of_a_move(&mut self, area: Area) {
            if !self.lit {
                self.lit = true;
                self.watch(area);
            }
        }

        /// One of the mouse's buttons is pressed or let go. GPUI does not begin to watch then.
        fn takes(&mut self, message: u32) {
            let area = if message < 0x0200 { Area::Frame } else { Area::Inside };
            self.is_seen(Some(area));
            if let Some(area) = area_of(message) {
                self.mouse.is_in(area);
            }
        }

        fn is_seen(&mut self, at: Option<Area>) {
            if self.watched.is_some() && self.watched != at {
                self.watched = None;
                self.waiting += 1;
            }
            self.seen = at;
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
                let still_here = self.looks(over_the_window);
                match self.mouse.left(still_here) {
                    Some(area) => self.watch(area),
                    None => self.lit = false,
                }
            }
        }
    }

    #[test]
    fn gpui_is_told_only_ahead_of_a_message_of_the_mouse() {
        let mouse = Mouse::default();
        let told = || {
            // Whether another thread asks, and whether a button is down.
            [(false, false), (true, false), (false, true), (true, true)].map(|(by, down)| mouse.may_be_told(by, down))
        };
        assert_eq!(told(), [true, false, false, false]);
        for found in [true, false] {
            let looked = mouse.look(|| {
                assert_eq!(told(), [false; 4]);
                found
            });
            assert_eq!(looked, found);
            assert_eq!(told(), [true, false, false, false], "after a look");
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

    /// The bar can come to lie under a mouse that rests on the page, or the other way round. Windows hears of it with
    /// the press.
    #[test]
    fn a_button_is_lit_when_its_press_is_the_first_message_from_there() {
        for (from, press) in [(Area::Inside, 0x00A1), (Area::Frame, 0x0201)] {
            let mut window = Window::default();
            window.moves(Some(from));
            window.takes(press);
            window.takes_all(true);
            assert!(window.lit, "from {from:?}");
        }
    }

    #[test]
    fn each_message_of_the_mouse_but_the_wheels_says_where_it_is() {
        // The move, then each button pressed, let go and pressed twice. In the page 10 is the wheel.
        let of_the_mouse = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13];
        for message in 0..=0x0400 {
            let expected = if of_the_mouse.map(|number| 0x0200 + number).contains(&message) {
                Some(Area::Inside)
            } else if of_the_mouse.map(|number| 0x00A0 + number).contains(&message) {
                Some(Area::Frame)
            } else {
                None
            };
            assert_eq!(area_of(message), expected, "{message:#06X}");
        }
    }

    /// Up to four moves in a row, of which GPUI hears early or late. What waits after a move the window takes at once,
    /// or when the mouse is at the next place already and Windows has not told of that yet, or not before that.
    ///
    /// Windows hands out what waits before the next move. GPUI turns that round only while it is busy. If Windows' own
    /// part of the bar asks too, the light can then be missing. It is there again after two more moves in the window at
    /// the latest, wherever they go, once the window takes at once what waits.
    #[test]
    fn after_any_moves_the_mouse_is_where_it_is() {
        #[derive(Clone, Copy, Debug)]
        enum Takes {
            AtOnce,
            WithTheMouseAhead,
            Later,
        }
        let mut steps = Vec::new();
        for to in [None, Some(Area::Inside), Some(Area::Frame)] {
            for takes in [Takes::AtOnce, Takes::WithTheMouseAhead, Takes::Later] {
                steps.extend([true, false].map(|late| (to, takes, late)));
            }
        }
        let next: Vec<_> =
            [Area::Inside, Area::Frame].into_iter().flat_map(|to| [true, false].map(|late| (to, late))).collect();
        for two_watch in [false, true] {
            for moves in 1..=4 {
                for number in 0..steps.len().pow(moves) {
                    let done: Vec<_> = (0..moves).map(|at| steps[number / steps.len().pow(at) % steps.len()]).collect();
                    let after = |more: &[(Area, bool)]| {
                        let mut window = Window { two_watch, ..Window::default() };
                        for (at, &(to, takes, late)) in done.iter().enumerate() {
                            window.late = late;
                            window.moves(to);
                            match (takes, done.get(at + 1)) {
                                (Takes::AtOnce, _) => window.takes_all(to.is_some()),
                                (Takes::WithTheMouseAhead, Some((next, ..))) => window.takes_all(next.is_some()),
                                _ => {}
                            }
                        }
                        window.takes_all(window.seen.is_some());
                        for &(to, late) in more {
                            window.late = late;
                            window.moves(Some(to));
                            window.takes_all(true);
                        }
                        window
                    };
                    let window = after(&[]);
                    let here = window.seen.is_some();
                    let turned_round = done.iter().any(|(_, takes, _)| matches!(takes, Takes::Later));
                    if window.lit || !here || !two_watch || !turned_round {
                        assert_eq!(window.lit, here, "{done:?}, {two_watch}");
                        continue;
                    }
                    for &first in &next {
                        for &second in &next {
                            assert!(after(&[first, second]).lit, "{done:?}, then {first:?} and {second:?}");
                        }
                    }
                }
            }
        }
    }

    /// The mouse is over the window again when the message is taken, but its move there is not told yet. So Windows
    /// answers at once that it is not there. That answer goes to GPUI, and the move comes next.
    #[test]
    fn a_mouse_that_went_out_and_came_back_is_there_with_its_next_move() {
        for two_watch in [false, true] {
            for before in [Area::Inside, Area::Frame] {
                for after in [Area::Inside, Area::Frame] {
                    let mut window = Window { two_watch, ..Window::default() };
                    window.moves(Some(before));
                    window.moves(None);
                    window.takes_all(true);
                    assert!(!window.lit, "{before:?}, {two_watch}");
                    window.moves(Some(after));
                    window.takes_all(true);
                    assert!(window.lit, "{before:?}, then {after:?}, {two_watch}");
                }
            }
        }
    }
}
