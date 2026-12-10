//! The log lines an agent is shown (agent mode step 4, pull request 2, Task 3): the driver's log holds a disc's own
//! text, so a line is shown only when it names one of the driver's own words, is cut short, and is written as plain
//! ASCII (ST-17), so that no control character or look-alike letter reaches a terminal or a prompt.

/// The longest a shown line is, in characters, before its escapes (ST-17). The cut counts characters before escaping,
/// so a shown line can be up to about ten times as many bytes (a character outside the range is written as up to ten).
pub const SHOWN_MAX: usize = 260;

/// The log lines to show: those that hold one of the driver's words and not `EVENT END_OF_TITLE`, each cut to
/// `SHOWN_MAX` characters and with every character outside `0x20` to `0x7e` written as `\xNN`, `\uNNNN` or
/// `\UNNNNNNNN` (ST-17). Bytes that are not UTF-8 show as `�`.
pub fn shown_lines(log: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(log)
        .lines()
        .filter(|line| is_shown(line))
        .map(|line| ascii_only(&line.chars().take(SHOWN_MAX).collect::<String>()))
        .collect()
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

/// `text` with every character outside `0x20` to `0x7e` written as `\xNN`, `\uNNNN` or `\UNNNNNNNN`.
fn ascii_only(text: &str) -> String {
    text.chars()
        .map(|c| match u32::from(c) {
            0x20..=0x7e => c.to_string(),
            code @ 0..=0xff => format!("\\x{code:02x}"),
            code @ 0x100..=0xffff => format!("\\u{code:04x}"),
            code => format!("\\U{code:08x}"),
        })
        .collect()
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
        // The cut counts characters, not bytes, and comes before the escapes.
        let wide = format!("KEY {}", "\u{e9}".repeat(300));
        let shown = shown_lines(wide.as_bytes());
        assert_eq!(shown[0].len(), 4 + (SHOWN_MAX - 4) * 4);
        // A byte that is not UTF-8 is a replacement character, escaped.
        assert_eq!(shown_lines(b"KEY \xff\xfe"), ["KEY \\ufffd\\ufffd"]);
        assert!(shown.iter().all(|line| line.bytes().all(|byte| (0x20..=0x7e).contains(&byte))));
    }
}
