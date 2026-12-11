//! The log lines an agent is shown (agent mode step 4, pull request 2, Task 3): the driver's log holds a disc's own
//! text, so a line is shown only when it names one of the driver's own words, is cut short, and is written as plain
//! ASCII (ST-17), so that no control character or look-alike letter reaches a terminal or a prompt.

use std::collections::VecDeque;

/// The longest a shown line is, in bytes as printed (ST-17, FW-3): the escapes are written first, then the line is
/// cut, never inside an escape, so a cut line can end a few bytes short of this. Printed bytes are ASCII, so this is
/// also the most characters a shown line has.
pub const SHOWN_MAX: usize = 260;

/// The most shown lines of one log (FW-3).
pub const SHOWN_LINES_MAX: usize = 2000;
/// The lines shown at each end of a log with more than `SHOWN_LINES_MAX` (FW-3).
pub const SHOWN_END_LINES: usize = SHOWN_LINES_MAX / 2;

/// The one fixed line between the first and the last `SHOWN_END_LINES` (FW-3).
pub fn not_shown_line(count: usize) -> String {
    format!("... {count} lines not shown ...")
}

/// The log lines to show: those that hold one of the driver's words and not `EVENT END_OF_TITLE`, each with every
/// character outside `0x20` to `0x7e` written as `\xNN`, `\uNNNN` or `\UNNNNNNNN` and then cut to at most `SHOWN_MAX`
/// bytes, never inside an escape (ST-17, FW-3). Bytes that are not UTF-8 show as `�`. When more than
/// `SHOWN_LINES_MAX` lines would be shown, only the first and the last `SHOWN_END_LINES` are, with the one line
/// `not_shown_line(K)` between them, K the number left out (FW-3).
pub fn shown_lines(log: &[u8]) -> Vec<String> {
    let mut head = Vec::new();
    let mut tail = VecDeque::new();
    let mut left_out = 0;
    for line in String::from_utf8_lossy(log).lines().filter(|line| is_shown(line)) {
        if head.len() < SHOWN_END_LINES {
            head.push(printed(line));
            continue;
        }
        tail.push_back(printed(line));
        if tail.len() > SHOWN_END_LINES {
            tail.pop_front();
            left_out += 1;
        }
    }
    // Up to `SHOWN_LINES_MAX` lines are all shown: only the lines past that are left out.
    if left_out == 0 {
        head.extend(tail);
        return head;
    }
    head.push(not_shown_line(left_out));
    head.extend(tail);
    head
}

/// `line` as printed: escaped character by character, ending before the first escape or character that would take
/// it past `SHOWN_MAX` bytes.
fn printed(line: &str) -> String {
    let mut text = String::new();
    for c in line.chars() {
        let written = ascii_only(c);
        if text.len() + written.len() > SHOWN_MAX {
            break;
        }
        text.push_str(&written);
    }
    text
}

/// The driver's own words: a line that holds one of them is shown.
const WORDS: [&str; 35] = [
    "menu_drive start",
    "setting REGION",
    "setting AUDIO_LANG",
    "setting PG_LANG",
    "setting MENU_LANG",
    "setting COUNTRY",
    "bd_open_disc failed",
    "opened in",
    "bd_play ->",
    "SCRIPT ",
    "KEY ",
    "until ",
    "SETTLEPIC",
    "settled after",
    "SHOT ",
    "PIC ",
    "REG PSR",
    "EVENT TITLE",
    "EVENT PLAYLIST",
    "EVENT AUDIO_STREAM",
    "EVENT PG_TEXTST",
    "EVENT ERROR",
    "EVENT MENU",
    "EVENT POPUP",
    "STATE(script",
    "STATE(end",
    "maxsec",
    "VCLIP open",
    "unknown",
    "bytes read",
    "sandbox",
    "deny",
    "Denied",
    "Exception",
    "ERROR",
];

/// True for a line that holds one of the words and is not an end-of-title event.
fn is_shown(line: &str) -> bool {
    WORDS.iter().any(|word| line.contains(word)) && !line.contains("EVENT END_OF_TITLE")
}

/// `c` as printed: itself inside `0x20` to `0x7e`, else `\xNN`, `\uNNNN` or `\UNNNNNNNN`.
fn ascii_only(c: char) -> String {
    match u32::from(c) {
        0x20..=0x7e => c.to_string(),
        code @ 0..=0xff => format!("\\x{code:02x}"),
        code @ 0x100..=0xffff => format!("\\u{code:04x}"),
        code => format!("\\U{code:08x}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_named_lines_are_shown_and_others_are_not() {
        let log = b"[  1.000] KEY ENTER -> 0\n[  1.000] LIB x\n[  2.000] SHOT a1\nplain\n[  3.0] bd_play -> 1\n";
        assert_eq!(shown_lines(log), ["[  1.000] KEY ENTER -> 0", "[  2.000] SHOT a1", "[  3.0] bd_play -> 1"]);
        for word in [
            "menu_drive start", "setting REGION", "setting AUDIO_LANG", "setting PG_LANG", "setting MENU_LANG",
            "setting COUNTRY", "bd_open_disc failed", "opened in", "bd_play ->", "SCRIPT ", "KEY ", "until ",
            "SETTLEPIC", "settled after", "SHOT ", "PIC ", "REG PSR", "EVENT TITLE", "EVENT PLAYLIST",
            "EVENT AUDIO_STREAM", "EVENT PG_TEXTST", "EVENT ERROR", "EVENT MENU", "EVENT POPUP", "STATE(script",
            "STATE(end", "maxsec", "VCLIP open", "unknown", "bytes read", "sandbox", "deny", "Denied", "Exception",
            "ERROR",
        ] {
            let line = format!("[ 1.0] x {word} y");
            assert_eq!(shown_lines(line.as_bytes()), [line], "{word}");
        }
        assert!(shown_lines(b"").is_empty());
        assert!(shown_lines(b"[ 1.0] EVENT SOMETHING\n[ 1.0] key enter\n").is_empty());
    }

    #[test]
    fn end_of_title_events_are_never_shown() {
        assert!(shown_lines(b"[ 9.0] EVENT END_OF_TITLE\n").is_empty());
        assert!(shown_lines(b"[ 9.0] EVENT END_OF_TITLE ERROR\n").is_empty());
        assert_eq!(shown_lines(b"[ 9.0] EVENT END_OF_TITLE\n[ 9.1] EVENT TITLE 2\r\n"), ["[ 9.1] EVENT TITLE 2"]);
    }

    #[test]
    fn a_long_line_is_cut_at_260_and_a_strange_character_is_escaped() {
        let long = format!("KEY {}", "a".repeat(400));
        let shown = shown_lines(long.as_bytes());
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].len(), SHOWN_MAX);
        assert!(long.starts_with(&shown[0]));
        assert_eq!(shown_lines("KEY \u{202e}x\u{7}\u{e9}\u{1f600}\t~ \u{7f}".as_bytes()), [
            "KEY \\u202ex\\x07\\xe9\\U0001f600\\x09~ \\x7f"
        ]);
        // The escapes are written first and the cut counts the printed bytes: 64 escapes of 4 bytes after `KEY `.
        let wide = format!("KEY {}", "\u{e9}".repeat(300));
        let shown = shown_lines(wide.as_bytes());
        assert_eq!(shown[0], format!("KEY {}", "\\xe9".repeat(64)));
        assert_eq!(shown[0].len(), SHOWN_MAX);
        // A byte that is not UTF-8 is a replacement character, escaped.
        assert_eq!(shown_lines(b"KEY \xff\xfe"), ["KEY \\ufffd\\ufffd"]);
        assert!(shown.iter().all(|line| line.bytes().all(|byte| (0x20..=0x7e).contains(&byte))));
    }

    #[test]
    fn an_escape_is_never_cut_so_the_line_can_end_a_few_bytes_short_of_260() {
        // 258 printed bytes, then an escape of 4 that would end at 262: it is left out whole.
        let line = format!("KEY {}\u{e9}tail", "a".repeat(254));
        assert_eq!(shown_lines(line.as_bytes()), [format!("KEY {}", "a".repeat(254))]);
        // 251 printed bytes, then an escape of 10 that would end at 261.
        let line = format!("KEY {}\u{1f600}", "a".repeat(247));
        assert_eq!(shown_lines(line.as_bytes()), [format!("KEY {}", "a".repeat(247))]);
        // An escape that ends exactly at 260 is kept.
        let line = format!("KEY {}\u{1f600}b", "a".repeat(246));
        assert_eq!(shown_lines(line.as_bytes()), [format!("KEY {}\\U0001f600", "a".repeat(246))]);
        for log in [format!("KEY {}", "\u{263a}".repeat(100)), format!("KEY {}", "\u{7}".repeat(300))] {
            let shown = shown_lines(log.as_bytes());
            assert!(shown[0].len() <= SHOWN_MAX && shown[0].len() > SHOWN_MAX - 10, "{}", shown[0].len());
            assert!(shown[0].chars().last().is_some_and(|c| c.is_ascii_hexdigit()), "ends with a whole escape");
        }
    }

    /// A log of `count` lines `KEY n`, n from 1, each with a line that is never shown after it.
    fn numbered(count: usize) -> Vec<u8> {
        (1..=count).flat_map(|n| format!("[ 1.0] KEY {n}\n[ 1.0] LIB hidden\n").into_bytes()).collect()
    }

    #[test]
    fn a_log_of_2001_shown_lines_shows_the_first_and_the_last_1000_with_one_fixed_line_between() {
        assert_eq!((SHOWN_LINES_MAX, SHOWN_END_LINES), (2000, 1000));
        let all = shown_lines(&numbered(2000));
        assert_eq!(all.len(), 2000, "2,000 shown lines are all shown");
        assert_eq!((all[0].as_str(), all[1999].as_str()), ("[ 1.0] KEY 1", "[ 1.0] KEY 2000"));
        let shown = shown_lines(&numbered(2001));
        assert_eq!(shown.len(), 2001);
        assert_eq!(shown[999], "[ 1.0] KEY 1000");
        assert_eq!(shown[1000], "... 1 lines not shown ...");
        assert_eq!(shown[1000], not_shown_line(1));
        assert_eq!(shown[1001], "[ 1.0] KEY 1002");
        assert_eq!(shown[2000], "[ 1.0] KEY 2001");
        // K is the number of shown lines left out; lines that are never shown do not count.
        let shown = shown_lines(&numbered(5000));
        assert_eq!(shown.len(), 2001);
        assert_eq!(shown[1000], "... 3000 lines not shown ...");
        assert_eq!((shown[999].as_str(), shown[1001].as_str()), ("[ 1.0] KEY 1000", "[ 1.0] KEY 4001"));
        assert_eq!(shown.iter().filter(|line| line.starts_with("... ")).count(), 1);
    }
}
