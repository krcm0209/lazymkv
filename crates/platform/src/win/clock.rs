//! A time and a date as Windows is set to show them, in the user's own locale, for the desktop app's status page.
//! Compiled only on Windows.

use std::ptr::null;

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, DATE_SHORTDATE, TIME_NOSECONDS};

use super::host::local_system_time;

/// The units of a buffer that holds any time or date Windows forms, NUL included.
const UNITS: usize = 128;

/// The time of day of `unix` in the form Windows is set to, without seconds: "8:40 PM", "20:40". Empty when Windows
/// cannot form it.
/// Def: the desktop app's status page, task 1.
pub fn clock_time(unix: u64) -> String {
    formed(unix, |time, text| {
        // SAFETY: `time` is a live SYSTEMTIME; the null locale name is the user's own and the null format its form;
        // `text` holds the `UNITS` passed.
        unsafe { GetTimeFormatEx(null(), TIME_NOSECONDS, time, null(), text.as_mut_ptr(), UNITS as i32) }
    })
}

/// The local date of `unix` in Windows' short form: "12/24/2026". Empty when Windows cannot form it.
/// Def: the desktop app's status page, task 1.
pub fn short_date(unix: u64) -> String {
    formed(unix, |time, text| {
        // SAFETY: as in `clock_time`; the calendar's name is reserved and must be null.
        unsafe { GetDateFormatEx(null(), DATE_SHORTDATE, time, null(), text.as_mut_ptr(), UNITS as i32, null()) }
    })
}

/// The text that `call` writes for the local time of `unix`. `call` returns the units it wrote, NUL included, and 0
/// when it failed.
fn formed(unix: u64, call: impl FnOnce(&SYSTEMTIME, &mut [u16; UNITS]) -> i32) -> String {
    let Some(time) = local_system_time(unix.saturating_mul(1000)) else {
        return String::new();
    };
    let mut text = [0u16; UNITS];
    let written = call(&time, &mut text);
    let length = usize::try_from(written).unwrap_or(0).saturating_sub(1).min(UNITS);
    plain(&String::from_utf16_lossy(&text[..length]))
}

/// `text` with letters the app's fonts have: Barlow and Jersey 10 lack the narrow no-break space (U+202F), which
/// becomes an ordinary space, and the marks of writing direction, which go.
fn plain(text: &str) -> String {
    text.replace('\u{202F}', " ").replace(['\u{200E}', '\u{200F}', '\u{061C}'], "")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-29 12:00:05 UTC, early in a minute in every time zone, since offsets are whole minutes.
    const EARLY: u64 = 1_798_545_605;

    #[test]
    fn the_time_has_no_seconds_and_no_odd_spaces() {
        let text = clock_time(EARLY);
        assert_eq!(clock_time(EARLY + 30), text);
        assert!(!text.is_empty());
        assert!(!text.contains(['\u{202F}', '\u{200E}']), "{text:?}");
    }

    #[test]
    fn the_date_is_formed() {
        assert!(!short_date(EARLY).is_empty());
    }

    /// Whatever the locale of the machine that runs the tests is set to.
    #[test]
    fn letters_the_fonts_lack_are_taken_out() {
        assert_eq!(plain("\u{200F}8:40\u{202F}PM\u{200E}\u{061C}"), "8:40 PM");
    }
}
