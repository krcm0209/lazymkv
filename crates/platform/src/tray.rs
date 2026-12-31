//! The icon beside the clock (the desktop app's design, parts 4, 6 and 10): the trait `Tray`, what an icon shows and
//! what comes back from it, and the parts that need no Windows call, compiled and tested on every system: the length of
//! a text, the picture inside an .ico file, the meaning of the taskbar's codes, and what waits for the icon's thread.
//! `win::tray` makes the Windows calls. No sentence is written here: every word comes from the caller.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Which of the four pictures the icon has (the desktop app's design, part 10). Def: the desktop app's shell, task 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayIcon {
    /// Nothing to do: a disc can go in.
    Ready,
    /// lazymkv works on a disc or a title.
    Working,
    /// lazymkv waits for the user.
    NeedsYou,
    /// lazymkv cannot work.
    CannotWork,
}

/// What the icon shows. Def: the desktop app's shell, task 3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayView {
    /// The picture.
    pub icon: TrayIcon,
    /// The text beside the pointer; Windows takes 127 UTF-16 units, and a longer one is cut (`fit_units`).
    pub tooltip: String,
    /// The plain lines at the top of the menu, which cannot be chosen.
    pub lines: Vec<String>,
}

/// One message from the icon, shown as Windows shows any other. Def: the desktop app's shell, task 3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayMessage {
    /// The title; Windows takes 63 UTF-16 units, and a longer one is cut (`fit_units`).
    pub title: String,
    /// The text; Windows takes 255 UTF-16 units, and a longer one is cut (`fit_units`). Windows shows no message with
    /// an empty text.
    pub text: String,
    /// What a click on the message gives back, in `TrayEvent::MessageClicked`. Never shown.
    pub tag: String,
}

/// What the user or Windows did at the icon. Def: the desktop app's shell, task 3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// The icon was clicked or chosen by a key, or "open" was chosen in its menu.
    Open,
    /// A message was clicked, with the tag of the one that came on the screen last, or of the last one Windows took
    /// when it does not say which came on (Rulings SH-E9 and SP-R28; `MessageTags`).
    MessageClicked(String),
    /// "Close" was chosen in the icon's menu. The icon stays until the `Tray` is dropped.
    CloseAsked,
    /// Windows' colors, contrast theme or another of its settings changed.
    LookChanged,
}

/// The icon beside the clock. Both calls return at once and never wait for Windows' taskbar, and an icon that is not
/// there yet is no error: it gets the newest view, and the last message, once it is. `win::WinTray` is the real one,
/// `fakes::FakeTray` keeps what it was given. Def: the desktop app's shell, task 3. Use: the same, task 9.
pub trait Tray: Send {
    /// Makes `view` what the icon shows.
    fn show(&self, view: &TrayView);
    /// Shows `message` from the icon. One that the taskbar refuses is tried once more after the icon was added again,
    /// unless a newer one came meanwhile. One that is refused twice is dropped, and the caller is not told.
    fn message(&self, message: &TrayMessage);
}

/// The two entries of the icon's menu, in the app's words. Def: the desktop app's shell, task 3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayWords {
    /// The entry that opens the window, the menu's default one.
    pub open: String,
    /// The entry that closes the icon.
    pub close: String,
}

/// The four pictures, each a whole .ico file with one or more sizes inside. Def: the desktop app's shell, task 3.
#[derive(Clone, Copy)]
pub struct TrayIcons {
    /// For `TrayIcon::Ready`.
    pub ready: &'static [u8],
    /// For `TrayIcon::Working`.
    pub working: &'static [u8],
    /// For `TrayIcon::NeedsYou`.
    pub needs_you: &'static [u8],
    /// For `TrayIcon::CannotWork`.
    pub cannot_work: &'static [u8],
}

impl TrayIcons {
    /// The .ico file of `icon`.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn of(&self, icon: TrayIcon) -> &'static [u8] {
        match icon {
            TrayIcon::Ready => self.ready,
            TrayIcon::Working => self.working,
            TrayIcon::NeedsYou => self.needs_you,
            TrayIcon::CannotWork => self.cannot_work,
        }
    }
}

/// `text` in at most `units` UTF-16 units: whole when it fits, else cut after a whole letter, with "…" as its last
/// one. Def: the desktop app's shell, task 3.
pub fn fit_units(text: &str, units: usize) -> String {
    if text.encode_utf16().count() <= units {
        return text.to_string();
    }
    // The "…" takes one unit itself.
    let Some(room) = units.checked_sub(1) else {
        return String::new();
    };
    let mut used = 0;
    let whole = |letter: &char| {
        used += letter.len_utf16();
        used <= room
    };
    let mut fitted: String = text.chars().take_while(whole).collect();
    fitted.push('…');
    fitted
}

/// `text` as one of the fixed UTF-16 arrays of `NOTIFYICONDATAW`: cut by `fit_units` so that a NUL always ends it.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn nul_ended<const N: usize>(text: &str) -> [u16; N] {
    let mut array = [0; N];
    for (place, unit) in array.iter_mut().zip(fit_units(text, N.saturating_sub(1)).encode_utf16()) {
        *place = unit;
    }
    array
}

/// `text` for an entry of a Windows menu: an `&` is doubled, since a single one underlines the letter after it instead
/// of being shown, and a tab, which would push the rest to the menu's right edge, becomes a space.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn menu_text(text: &str) -> String {
    text.replace('&', "&&").replace('\t', " ")
}

/// The bytes of one picture inside the .ico file `ico`, for an icon `size` points wide: the smallest picture that is
/// large enough, or the largest when none is. A picture that is not wholly inside the file is passed over. None when
/// `ico` is not an .ico file, is cut short in its directory, or holds no picture. Def: the desktop app's shell, task 3.
pub fn pick_icon(ico: &[u8], size: u32) -> Option<&[u8]> {
    // The header is three numbers of two bytes: zero, one for an icon (two is a mouse pointer), and how many entries
    // of 16 bytes follow.
    let short = |at: usize| ico.get(at..at + 2).map(|two| u16::from_le_bytes([two[0], two[1]]));
    if (short(0)?, short(2)?) != (0, 1) {
        return None;
    }
    let entries = ico.get(6..6 + 16 * usize::from(short(4)?))?;
    let pictures = entries.chunks_exact(16).filter_map(|entry| {
        let long = |at: usize| u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]) as usize;
        let (length, start) = (long(8), long(12));
        let picture = ico.get(start..start.checked_add(length)?)?;
        // The width has one byte, where 0 stands for 256.
        let width = if entry[0] == 0 { 256 } else { u32::from(entry[0]) };
        (!picture.is_empty()).then_some((width, picture))
    });
    pictures.min_by_key(|&(width, _)| (width < size, width.abs_diff(size))).map(|(_, picture)| picture)
}

/// `NIN_SELECT`: the icon was chosen with the mouse.
const SELECT: u32 = 0x400;
/// `NIN_KEYSELECT`: the icon was chosen with the space bar or Enter.
const KEY_SELECT: u32 = 0x401;
/// `NIN_BALLOONSHOW`: a message came on the screen.
const MESSAGE_SHOW: u32 = 0x402;
/// `WM_CONTEXTMENU`: the icon's menu was asked for, with the mouse or a key.
const CONTEXT_MENU: u32 = 0x07B;
/// `NIN_BALLOONUSERCLICK`: a message was clicked.
const MESSAGE_CLICK: u32 = 0x405;

/// What a code of the taskbar asks for (`tray_click`). Def: the desktop app's shell, task 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayClick {
    /// Open the window.
    Open,
    /// Show the icon's menu.
    Menu,
    /// A message was clicked.
    Message,
    /// A message came on the screen. Nothing is asked for, but a click then means this one.
    MessageShown,
    /// Nothing, such as for a move of the mouse.
    Nothing,
}

/// The meaning of `code`, the low half of the LPARAM the taskbar sends under `NOTIFYICON_VERSION_4`.
/// Def: the desktop app's shell, task 3.
pub fn tray_click(code: u32) -> TrayClick {
    match code {
        SELECT | KEY_SELECT => TrayClick::Open,
        CONTEXT_MENU => TrayClick::Menu,
        MESSAGE_CLICK => TrayClick::Message,
        MESSAGE_SHOW => TrayClick::MessageShown,
        _ => TrayClick::Nothing,
    }
}

/// The place on the screen, as (x, y), in the WPARAM the taskbar sends with a click: two signed numbers of 16 bits,
/// negative on a screen left of or above the main one.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn tray_anchor(wparam: usize) -> (i32, i32) {
    let signed = |half: usize| i32::from(half as u16 as i16);
    (signed(wparam), signed(wparam >> 16))
}

/// The id of the menu's entry that opens the window. The plain lines have 0, which is also Windows' answer when nothing
/// was chosen.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const MENU_OPEN: u32 = 1;
/// The id of the menu's entry that closes the icon.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const MENU_CLOSE: u32 = 2;

/// What choosing the menu's entry `id` reports; None when nothing was chosen.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn menu_event(id: u32) -> Option<TrayEvent> {
    match id {
        MENU_OPEN => Some(TrayEvent::Open),
        MENU_CLOSE => Some(TrayEvent::CloseAsked),
        _ => None,
    }
}

/// A message that was not shown yet.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct WaitingMessage {
    pub(crate) message: TrayMessage,
    /// Whether the taskbar refused it once.
    refused: bool,
}

/// What `Tray::show` and `Tray::message` left for the icon's thread: the newest view and the messages not shown yet.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct TrayGiven {
    /// The newest view.
    view: TrayView,
    /// Whether the taskbar has not been told of `view` yet.
    changed: bool,
    /// The messages not shown yet, oldest first.
    messages: VecDeque<WaitingMessage>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl TrayGiven {
    /// `view`, which the icon is added with, and no message.
    pub(crate) fn new(view: TrayView) -> TrayGiven {
        TrayGiven { view, changed: false, messages: VecDeque::new() }
    }

    /// Makes `view` the newest one.
    pub(crate) fn show(&mut self, view: &TrayView) {
        self.view = view.clone();
        self.changed = true;
    }

    /// Adds `message` as the newest one.
    pub(crate) fn give(&mut self, message: &TrayMessage) {
        self.messages.push_back(WaitingMessage { message: message.clone(), refused: false });
    }

    /// Takes back a message that `next_message` handed out and the taskbar refused. The first time it waits, as the
    /// oldest one, for a second try once the icon was added again: true. The second time it is dropped: false. The icon
    /// was just added then, so the message is what the taskbar does not take, and a third try would only make the icon
    /// come and go.
    pub(crate) fn give_back(&mut self, waiting: WaitingMessage) -> bool {
        if waiting.refused {
            return false;
        }
        self.messages.push_front(WaitingMessage { refused: true, ..waiting });
        true
    }

    /// The newest view, for an icon that is added afresh. Of the messages only the last one stays (Ruling SH-E6): the
    /// icon was not there to show the others, and a row of old ones helps nobody.
    pub(crate) fn start_over(&mut self) -> TrayView {
        self.messages.drain(..self.messages.len().saturating_sub(1));
        self.changed = false;
        self.view.clone()
    }

    /// The newest view when the taskbar has not been told of it yet, handed out once.
    pub(crate) fn take_view(&mut self) -> Option<TrayView> {
        std::mem::take(&mut self.changed).then(|| self.view.clone())
    }

    /// The oldest message not shown yet, handed out once.
    pub(crate) fn next_message(&mut self) -> Option<WaitingMessage> {
        self.messages.pop_front()
    }

    /// The plain lines of the menu.
    pub(crate) fn lines(&self) -> Vec<String> {
        self.view.lines.clone()
    }
}

/// The longest time that Windows leaves one message on the screen, by its own settings: five minutes. A tag that waited
/// longer than that is taken for one that never came on.
const LONGEST_SHOWN: Duration = Duration::from_secs(5 * 60);

/// How many tags wait at most.
const MOST_TAGS: usize = 20;

/// Which message a click means (Rulings SH-E9 and SP-R28). Windows shows one message after the other. It says that one
/// came on the screen and that one was clicked, and never which. So the tags wait in the order in which the taskbar
/// took their messages, and each one that comes on takes the oldest.
///
/// The taskbar also takes a message that it then never shows, as while the user has messages switched off. The tag of
/// such a one would stand before all later ones, and each click would mean a wrong disc. So it is dropped after
/// `LONGEST_SHOWN`. Only a message that comes on within that time after such a one still gets its tag.
/// Def: the desktop app's status page, task 12. Use: the same, `win::tray`.
#[derive(Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct MessageTags {
    /// Those whose message did not come on yet, oldest first, each with when the taskbar was given it.
    waiting: VecDeque<(String, Instant)>,
    /// The one whose message came on last, and when.
    came_on: Option<(String, Instant)>,
    /// The one of the last message that the taskbar was given.
    last: Option<String>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl MessageTags {
    /// The taskbar gets the message with `tag`.
    pub(crate) fn given(&mut self, tag: &str, now: Instant) {
        if self.waiting.len() == MOST_TAGS {
            self.waiting.pop_front();
        }
        self.waiting.push_back((tag.to_string(), now));
        self.last = Some(tag.to_string());
    }

    /// A message came on the screen. When no tag waits, this changes nothing.
    pub(crate) fn came_on(&mut self, now: Instant) {
        while self.waiting.pop_front_if(|(_, given)| is_over(*given, now)).is_some() {}
        if let Some((tag, _)) = self.waiting.pop_front() {
            self.came_on = Some((tag, now));
        }
    }

    /// The tag of the message that a click means: the one on the screen, or the last one when none can be there. None
    /// when there was no message.
    pub(crate) fn clicked(&self, now: Instant) -> Option<String> {
        let on_the_screen = self.came_on.as_ref().filter(|(_, since)| !is_over(*since, now));
        on_the_screen.map(|(tag, _)| tag).or(self.last.as_ref()).cloned()
    }

    /// The icon is not in the taskbar any more, and its messages went with it.
    pub(crate) fn forget(&mut self) {
        *self = MessageTags::default();
    }
}

/// Whether what began at `since` is over by `now`, however long Windows shows a message.
fn is_over(since: Instant, now: Instant) -> bool {
    now.saturating_duration_since(since) > LONGEST_SHOWN
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::ico;

    #[test]
    fn a_long_text_is_cut_at_a_whole_letter() {
        assert_eq!(fit_units("short", 127), "short");
        assert_eq!(fit_units("abcdef", 4), "abc…");
        // The film clapper takes two units and is never split.
        assert_eq!(fit_units("ab🎬cd", 4), "ab…");
        assert_eq!(fit_units(&"x".repeat(300), 127).encode_utf16().count(), 127);
    }

    #[test]
    fn a_text_that_just_fits_is_whole_and_no_room_gives_nothing() {
        assert_eq!(fit_units("ab🎬", 4), "ab🎬");
        assert_eq!(fit_units("ab", 1), "…");
        assert_eq!(fit_units("ab", 0), "");
    }

    /// The arrays of `NOTIFYICONDATAW` hold the text and the NUL that ends it.
    #[test]
    fn a_text_in_a_fixed_array_always_ends_in_a_nul() {
        assert_eq!(nul_ended::<4>("ab"), [u16::from(b'a'), u16::from(b'b'), 0, 0]);
        assert_eq!(nul_ended::<4>("abcdef"), [u16::from(b'a'), u16::from(b'b'), 0x2026, 0]);
    }

    #[test]
    fn the_smallest_picture_that_is_large_enough_is_taken() {
        // 0 stands for 256 in the format.
        let ico = ico(&[(16, b"a"), (32, b"b"), (0, b"c")]);
        assert_eq!(pick_icon(&ico, 16), Some(&b"a"[..]));
        assert_eq!(pick_icon(&ico, 20), Some(&b"b"[..]));
        assert_eq!(pick_icon(&ico, 48), Some(&b"c"[..]));
        // Cut short.
        assert_eq!(pick_icon(&ico[..10], 16), None);
    }

    #[test]
    fn the_largest_picture_is_taken_when_none_is_large_enough() {
        assert_eq!(pick_icon(&ico(&[(16, b"a"), (24, b"b"), (20, b"c")]), 32), Some(&b"b"[..]));
    }

    #[test]
    fn a_picture_outside_the_file_is_passed_over() {
        let whole = ico(&[(16, b"aaaa"), (32, b"bbbb")]);
        assert_eq!(pick_icon(&whole[..whole.len() - 1], 32), Some(&b"aaaa"[..]));
        assert_eq!(pick_icon(&ico(&[(16, b"")]), 16), None);
        // No length of the file reads past its end.
        for end in 0..whole.len() - 4 {
            assert!(matches!(pick_icon(&whole[..end], 16), None | Some(b"aaaa")), "{end}");
        }
    }

    /// The width in the own header of a picture of an .ico file, a PNG or a bitmap. None when it is neither, or a
    /// bitmap that is not of 32 bits, twice as high as wide for its mask, and whole.
    fn own_width(picture: &[u8]) -> Option<u32> {
        let four = |at: usize| picture.get(at..at + 4).and_then(|four| <[u8; 4]>::try_from(four).ok());
        if picture.starts_with(b"\x89PNG\r\n\x1a\n") {
            let width = u32::from_be_bytes(four(16)?);
            return (u32::from_be_bytes(four(20)?) == width).then_some(width);
        }
        let number = |at: usize| four(at).map(u32::from_le_bytes);
        let (header, width, height) = (number(0)?, number(4)?, number(8)?);
        // The header, four bytes for each point, and one bit for each in rows of whole four bytes.
        let length = 40 + 4 * width * width + width.div_ceil(32) * 4 * width;
        let bits = picture.get(14..16)? == [32, 0];
        (header == 40 && height == 2 * width && bits && picture.len() == length as usize).then_some(width)
    }

    /// The desktop app's own pictures: each file holds every size Windows asks for, and `pick_icon` finds it. Below 256
    /// each is a bitmap, and the four states differ in the smallest.
    #[test]
    fn every_icon_of_the_desktop_app_has_each_size() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/assets/icons");
        let mut smallest = Vec::new();
        for name in ["ready", "working", "needs-you", "cannot-work", "app"] {
            let file = std::fs::read(folder.join(format!("{name}.ico"))).unwrap_or_else(|e| panic!("{name}.ico: {e}"));
            for size in [16, 20, 24, 32, 48, 256] {
                let picture = pick_icon(&file, size).unwrap_or_else(|| panic!("{name}.ico: nothing for {size}"));
                assert_eq!(own_width(picture), Some(size), "{name}.ico at {size}");
                let png = picture.starts_with(b"\x89PNG\r\n\x1a\n");
                assert!(size == 256 || !png, "{name}.ico at {size} is a PNG");
            }
            if name != "app" {
                let picture = pick_icon(&file, 16).expect("found above").to_vec();
                assert!(!smallest.contains(&picture), "{name}.ico at 16 is another state's picture");
                smallest.push(picture);
            }
        }
    }

    #[test]
    fn a_file_that_is_no_ico_has_no_picture() {
        let mut cursor = ico(&[(16, b"a")]);
        cursor[2] = 2;
        assert_eq!(pick_icon(&cursor, 16), None);
        assert_eq!(pick_icon(b"", 16), None);
        assert_eq!(pick_icon(b"\x89PNG\r\n\x1a\n and more than a directory's length", 16), None);
    }

    #[test]
    fn each_code_of_the_taskbar_has_its_meaning() {
        // NIN_SELECT, NIN_KEYSELECT, WM_CONTEXTMENU, NIN_BALLOONUSERCLICK, and the mouse that only moved.
        assert_eq!(tray_click(0x400), TrayClick::Open);
        assert_eq!(tray_click(0x401), TrayClick::Open);
        assert_eq!(tray_click(0x07B), TrayClick::Menu);
        assert_eq!(tray_click(0x405), TrayClick::Message);
        assert_eq!(tray_click(0x402), TrayClick::MessageShown);
        assert_eq!(tray_click(0x200), TrayClick::Nothing);
    }

    /// `seconds` after the test began.
    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    fn some(tag: &str) -> Option<String> {
        Some(tag.into())
    }

    /// SP-R28: Windows shows one message after the other, and a click comes without a name.
    #[test]
    fn a_click_means_the_message_that_came_on_last() {
        let (mut tags, start) = (MessageTags::default(), Instant::now());
        tags.given("a", start);
        tags.given("b", after(start, 1));
        tags.came_on(after(start, 1));
        assert_eq!(tags.clicked(after(start, 3)), some("a"));
        tags.came_on(after(start, 6));
        assert_eq!(tags.clicked(after(start, 8)), some("b"));
        // Nothing waits, so such a word names no other one.
        tags.came_on(after(start, 9));
        assert_eq!(tags.clicked(after(start, 9)), some("b"));
    }

    #[test]
    fn a_click_without_a_word_before_it_means_the_last_message() {
        let (mut tags, start) = (MessageTags::default(), Instant::now());
        tags.came_on(start);
        assert_eq!(tags.clicked(start), None);
        tags.given("a", start);
        tags.given("b", after(start, 1));
        assert_eq!(tags.clicked(after(start, 2)), some("b"));
    }

    /// Windows takes a message also while the user has messages switched off, and then never shows it.
    #[test]
    fn a_message_that_never_came_on_does_not_take_the_place_of_a_later_one() {
        let (mut tags, start) = (MessageTags::default(), Instant::now());
        tags.given("a", start);
        tags.given("b", after(start, 200));
        // They are switched on again.
        tags.given("c", after(start, 501));
        tags.came_on(after(start, 501));
        assert_eq!(tags.clicked(after(start, 503)), some("c"));
    }

    /// Such as from Windows' list of past messages, while new ones do not come on the screen.
    #[test]
    fn a_message_that_came_on_long_ago_gives_way_to_the_last_one() {
        let (mut tags, start) = (MessageTags::default(), Instant::now());
        tags.given("a", start);
        tags.came_on(start);
        assert_eq!(tags.clicked(after(start, 3600)), some("a"));
        tags.given("b", after(start, 3600));
        assert_eq!(tags.clicked(after(start, 3601)), some("b"));
    }

    #[test]
    fn at_most_twenty_tags_wait() {
        let (mut tags, start) = (MessageTags::default(), Instant::now());
        for number in 0..25 {
            tags.given(&number.to_string(), start);
        }
        tags.came_on(start);
        assert_eq!(tags.clicked(start), some("5"));
        for _ in 0..19 {
            tags.came_on(start);
        }
        assert_eq!(tags.clicked(start), some("24"));
    }

    /// The taskbar that had them is gone, or the icon was taken out of it.
    #[test]
    fn an_icon_added_afresh_has_no_tags() {
        let (mut tags, start) = (MessageTags::default(), Instant::now());
        tags.given("a", start);
        tags.came_on(start);
        tags.given("b", start);
        tags.forget();
        assert_eq!(tags.clicked(start), None);
        tags.given("c", start);
        tags.came_on(start);
        assert_eq!(tags.clicked(start), some("c"));
    }

    /// A screen left of or above the main one has negative places.
    #[test]
    fn the_place_of_a_click_is_read_with_its_sign() {
        assert_eq!(tray_anchor(0x0438_0780), (1920, 1080));
        assert_eq!(tray_anchor(0xFFF6_FFFF), (-1, -10));
    }

    #[test]
    fn a_line_of_the_menu_shows_its_ampersands() {
        assert_eq!(menu_text("Salt & Pepper"), "Salt && Pepper");
        assert_eq!(menu_text("one\ttwo"), "one two");
    }

    fn view(tooltip: &str) -> TrayView {
        TrayView { icon: TrayIcon::Ready, tooltip: tooltip.into(), lines: Vec::new() }
    }

    fn message(tag: &str) -> TrayMessage {
        TrayMessage { title: "lazymkv".into(), text: format!("the text of {tag}"), tag: tag.into() }
    }

    /// The next message, without whether it was refused before.
    fn next(given: &mut TrayGiven) -> Option<TrayMessage> {
        given.next_message().map(|waiting| waiting.message)
    }

    #[test]
    fn only_the_newest_view_is_taken_and_only_once() {
        let mut given = TrayGiven::new(view("first"));
        assert_eq!(given.take_view(), None);
        given.show(&view("second"));
        given.show(&view("third"));
        assert_eq!(given.take_view(), Some(view("third")));
        assert_eq!(given.take_view(), None);
    }

    #[test]
    fn messages_are_taken_in_their_order() {
        let mut given = TrayGiven::new(view("first"));
        given.give(&message("a"));
        given.give(&message("b"));
        assert_eq!(next(&mut given), Some(message("a")));
        assert_eq!(next(&mut given), Some(message("b")));
        assert_eq!(next(&mut given), None);
    }

    /// SH-E6: the last message waits for the icon, the ones before it do not.
    #[test]
    fn an_icon_added_afresh_gets_the_newest_view_and_the_last_message() {
        let mut given = TrayGiven::new(view("first"));
        given.show(&view("second"));
        given.give(&message("a"));
        given.give(&message("b"));
        assert_eq!(given.start_over(), view("second"));
        assert_eq!(given.take_view(), None);
        assert_eq!(next(&mut given), Some(message("b")));
        assert_eq!(next(&mut given), None);
    }

    /// Each refusal takes the icon out of the taskbar and adds it again, so a message that is always refused must not
    /// wait for ever.
    #[test]
    fn a_refused_message_gets_one_second_try_and_the_next_message_its_own() {
        let mut given = TrayGiven::new(view("first"));
        for tag in ["a", "b"] {
            given.give(&message(tag));
            let first = given.next_message().expect("the first try");
            assert!(given.give_back(first), "{tag} waits for the icon to be added again");
            given.start_over();
            let second = given.next_message().expect("the second try");
            assert_eq!(second.message, message(tag));
            assert!(!given.give_back(second), "{tag} is dropped");
            given.start_over();
            assert_eq!(next(&mut given), None);
        }
    }

    #[test]
    fn a_refused_message_gives_way_to_a_newer_one() {
        let mut given = TrayGiven::new(view("first"));
        given.give(&message("a"));
        let refused = given.next_message().expect("the first try");
        given.give(&message("b"));
        assert!(given.give_back(refused));
        given.start_over();
        assert_eq!(next(&mut given), Some(message("b")));
        assert_eq!(next(&mut given), None);
    }

    #[test]
    fn each_entry_of_the_menu_has_its_event() {
        assert_eq!(menu_event(MENU_OPEN), Some(TrayEvent::Open));
        assert_eq!(menu_event(MENU_CLOSE), Some(TrayEvent::CloseAsked));
        // Nothing was chosen, or a plain line, which has the same id.
        assert_eq!(menu_event(0), None);
    }
}
