//! Times as the app says them (design part 8.2; SP-R17, SP-E9).


use crate::words;

/// Times in the form Windows is set to. An empty text means that the time is not known, and whoever says it leaves it
/// out (SP-E9).
pub trait Clock {
    /// The time of day of `unix`, without seconds.
    fn time(&self, unix: u64) -> String;
    /// The local date of `unix`, as it is shown.
    fn date(&self, unix: u64) -> String;
    /// The local day of `unix`, the same text for two times of one day, to tell what is of today.
    fn day(&self, unix: u64) -> String;
}

/// The step that clock times and minutes are rounded to, in seconds. Every time zone's offset is a multiple of it, so
/// a rounded Unix time is rounded on the local clock too.
const FIVE_MINUTES: u64 = 300;

/// `unix` to the nearest five minutes.
pub fn rounded(unix: u64) -> u64 {
    unix.saturating_add(FIVE_MINUTES / 2) / FIVE_MINUTES * FIVE_MINUTES
}

/// Whether nobody expects anything at `until` any more: it is five minutes past. The engine tells of a new time only
/// when it moved by so much, so what ends a little late is still to come at the old one (SP-E58).
fn is_over(until: u64, now: u64) -> bool {
    now >= until.saturating_add(FIVE_MINUTES)
}

/// The clock time to show for what is expected at `until`; None once that is over. It is the nearest five minutes, or
/// the next ones after `until` where the nearest are past. So it is never more than five minutes old.
pub fn expected(until: u64, now: u64) -> Option<u64> {
    if is_over(until, now) {
        return None;
    }
    let nearest = rounded(until);
    Some(if nearest > now { nearest } else { until.div_ceil(FIVE_MINUTES).saturating_mul(FIVE_MINUTES) })
}

/// How long it is from `now` to `until`, in words; None once that is over. Under five minutes it is "a few", also when
/// it is a little late: rounding there would say "about 0", or 5 when hardly a minute or two are left.
pub fn in_minutes(until: u64, now: u64) -> Option<String> {
    if is_over(until, now) {
        return None;
    }
    let left = until.saturating_sub(now);
    if left < FIVE_MINUTES {
        return Some(words::IN_A_FEW_MINUTES.to_string());
    }
    let minutes = rounded(left) / 60;
    Some(words::filled(words::IN_ABOUT_MINUTES, &[("minutes", &minutes.to_string())]))
}

/// A `time` or a date from a clock for the middle of a sentence, where no line may end within it, as between the number
/// and AM or PM (SP-E54).
pub fn kept_together(time: &str) -> String {
    time.replace(' ', "\u{A0}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Unix time of 17:`minute`:`second` UTC on a day.
    fn at(minute: u64, second: u64) -> u64 {
        20_000 * 86_400 + 17 * 3_600 + minute * 60 + second
    }

    #[test]
    fn times_are_rounded_to_five_minutes() {
        assert_eq!(rounded(at(42, 29)), at(40, 0));
        assert_eq!(rounded(at(42, 30)), at(45, 0));
        assert_eq!(rounded(at(42, 31)), at(45, 0));
        assert_eq!(rounded(at(45, 0)), at(45, 0));
    }

    #[test]
    fn an_expected_time_counts_until_it_is_five_minutes_past() {
        assert_eq!(expected(at(42, 0), at(18, 0)), Some(at(40, 0)));
        assert_eq!(expected(at(42, 0), at(39, 59)), Some(at(40, 0)));
        // 5:40 is over from here on, and what is said does not change again.
        for now in [at(40, 0), at(41, 0), at(42, 0), at(45, 0), at(46, 59)] {
            assert_eq!(expected(at(42, 0), now), Some(at(45, 0)), "{now}");
        }
        assert_eq!(expected(at(42, 0), at(47, 0)), None);
        assert_eq!(expected(at(42, 0), at(50, 0)), None);
        // One that needs no rounding stays what it is.
        assert_eq!(expected(at(40, 0), at(44, 59)), Some(at(40, 0)));
        assert_eq!(expected(at(40, 0), at(45, 0)), None);
        assert_eq!(expected(at(43, 0), at(47, 59)), Some(at(45, 0)));
    }

    #[test]
    fn a_time_is_kept_together() {
        assert_eq!(kept_together("8:40 PM"), "8:40\u{A0}PM");
        assert_eq!(kept_together("오후 8:40"), "오후\u{A0}8:40");
        assert_eq!(kept_together("20:40"), "20:40");
    }

    #[test]
    fn minutes_in_words() {
        let now = at(0, 0);
        let said = |seconds: u64| in_minutes(now + seconds, now);
        assert_eq!(said(1_320).as_deref(), Some("in about 20 minutes"));
        assert_eq!(said(1).as_deref(), Some("in a few minutes"));
        assert_eq!(said(299).as_deref(), Some("in a few minutes"));
        assert_eq!(said(300).as_deref(), Some("in about 5 minutes"));
        assert_eq!(said(449).as_deref(), Some("in about 5 minutes"));
        assert_eq!(said(450).as_deref(), Some("in about 10 minutes"));
        // One that is a little late can still come at any moment.
        for late in [0, 1, 299] {
            assert_eq!(in_minutes(now - late, now).as_deref(), Some("in a few minutes"), "{late}");
        }
        assert_eq!(in_minutes(now - 300, now), None);
        assert_eq!(in_minutes(0, now), None);
    }
}
