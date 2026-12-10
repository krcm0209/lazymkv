//! Label text as the trial compares and stores it (agent mode map builder, task 3). `normalise` and `agree` compare two
//! readings of a label (MB-11); `collapsed`, `choice_key` and `label_problem` are the rules the merge uses for a
//! choice's identity and for what may be stored as a label; `py_repr` (MB-17) writes a string as Python 3's `repr`
//! does, and `json_string` as JSON does. The rules are the trial's own, so a map built here equals a map built by the
//! trial. No I/O.

use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

/// The reason word of an empty label (the trial's own).
const EMPTY: &str = "is empty";

/// The reason word of a label with a control or separator character (the trial's own).
const CONTROL: &str = "has a tab, line break, control character or lone surrogate";

/// Python's `str.isspace()`: Unicode white space plus the four separators U+001C to U+001F.
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python's `str.casefold()` as far as the common letters go: lower case as Rust writes it, `ß` as `ss`, and the
/// final sigma `ς` as `σ`. Python's full case folding table also folds a few rare letters (for example the long s
/// `ſ` and the micro sign `µ` when no NFKD ran before); this does not.
fn fold_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.to_lowercase().chars() {
        match c {
            'ß' => out.push_str("ss"),
            'ς' => out.push('σ'),
            other => out.push(other),
        }
    }
    out
}

/// MB-11: the text of a reading as two readings are compared: NFKD, every character with a canonical combining class
/// other than 0 dropped, case folded (see `fold_case`), each run of white space one space, trimmed.
pub fn normalise(s: &str) -> String {
    let bare: String = s.nfkd().filter(|&c| canonical_combining_class(c) == 0).collect();
    collapsed(&fold_case(&bare))
}

/// MB-11: two readings agree when both are not empty after `normalise` and are equal.
pub fn agree(a: &str, b: &str) -> bool {
    let na = normalise(a);
    !na.is_empty() && na == normalise(b)
}

/// Each run of white space (Python's, with U+001C to U+001F) made one space, the ends trimmed: `' '.join(s.split())`.
pub fn collapsed(s: &str) -> String {
    s.split(is_space).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A choice's identity while merging (the trial's `_key`): the section and the label, each collapsed and then folded
/// with `str.casefold`'s rule (`fold_case`; no NFKD, no mark dropping).
pub fn choice_key(section: &str, label: &str) -> (String, String) {
    (fold_case(&collapsed(section)), fold_case(&collapsed(label)))
}

/// `None` when `s` can be stored as a label; otherwise the trial's reason word: `is empty`, or `has a tab, line break,
/// control character or lone surrogate` (a control character is category Cc, or U+2028 or U+2029; a Rust string holds
/// no lone surrogate).
pub fn label_problem(s: &str) -> Option<&'static str> {
    if s.is_empty() {
        return Some(EMPTY);
    }
    s.chars().any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}').then_some(CONTROL)
}

/// The characters Python's `str.isprintable()` refuses, except the plain space: the general categories Cc, Cf, Co, Cn,
/// Zl, Zp and Zs. (Cs cannot occur in a Rust string.)
static NOT_PRINTABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{Cc}\p{Cf}\p{Co}\p{Cn}\p{Zl}\p{Zp}\p{Zs}]$").expect("a fixed pattern"));

fn printable(c: char) -> bool {
    c == ' ' || !NOT_PRINTABLE.is_match(c.encode_utf8(&mut [0; 4]))
}

/// MB-17: Python 3's `repr` of a string: single quotes, unless the text holds `'` and no `"`; a backslash before a
/// backslash and before the quote in use; `\n`, `\r`, `\t` by name; any other character Python calls not printable as
/// `\xNN`, `\uNNNN` or `\UNNNNNNNN` in lower case hex. Which characters are not printable follows the `regex` crate's
/// Unicode tables, so a character assigned in a newer Unicode than Python's may differ.
pub fn py_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if printable(c) => out.push(c),
            c if (c as u32) < 0x100 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c if (c as u32) < 0x10000 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    out.push(quote);
    out
}

/// A JSON string of `s`: only what JSON demands is escaped (`"`, `\`, characters below U+0020), as the writer does.
pub fn json_string(s: &str) -> String {
    serde_json::to_string(s).expect("a string is always JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_readings_agree_by_the_rule() {
        assert!(agree("Audio  Commentary", "audio commentary"));
        assert!(agree("Cafe\u{301}", "CAFÉ"));
        assert!(agree("STRASSE", "straße"));
        assert!(!agree("", ""));
        assert!(!agree("Commentary 1", "Commentary 2"));
    }

    #[test]
    fn normalise_drops_marks_then_folds_and_trims() {
        assert_eq!(normalise("  ÀB\u{ff21}\tc\u{a0} "), "aba c");
        assert_eq!(normalise("ΟΔΟΣ"), "οδοσ");
        assert_eq!(normalise("ﬁn"), "fin");
        assert_eq!(normalise("\u{1c}\u{2003}"), "");
    }

    #[test]
    fn collapsed_splits_where_python_splits() {
        assert_eq!(collapsed("a\u{1c}b\u{1d}\u{1e}\u{1f}c"), "a b c");
        assert_eq!(collapsed(" \u{a0}a \t\n b\u{3000}"), "a b");
        assert_eq!(collapsed("\u{200b}a"), "\u{200b}a");
    }

    #[test]
    fn the_choice_key_ignores_case_and_spacing() {
        assert_eq!(choice_key("SETUP >  Audio", "Made-up  Label"), choice_key("setup > audio", "made-up label"));
        assert_eq!(choice_key("", " A\tB "), (String::new(), "a b".to_string()));
        assert_ne!(choice_key("a", "b"), choice_key("a", "c"));
        assert_ne!(choice_key("e\u{301}", "x"), choice_key("é", "x"), "marks are not dropped");
    }

    #[test]
    fn a_label_with_a_line_separator_has_a_problem() {
        let word = "has a tab, line break, control character or lone surrogate";
        assert_eq!(label_problem("a\u{2028}b"), Some(word));
        assert_eq!(label_problem("a\u{2029}b"), Some(word));
        assert_eq!(label_problem("a\tb"), Some(word));
        assert_eq!(label_problem("a\u{85}b"), Some(word));
        assert_eq!(label_problem(""), Some("is empty"));
        assert_eq!(label_problem("Made-up label \u{e9}"), None);
        assert_eq!(label_problem("a\u{200b}b"), None);
    }

    #[test]
    fn py_repr_picks_the_quote_as_python_does() {
        assert_eq!(py_repr("it's"), "\"it's\"");
        assert_eq!(py_repr("say \"a\""), "'say \"a\"'");
        assert_eq!(py_repr("it's \"a\""), "'it\\'s \"a\"'");
        assert_eq!(py_repr("a\\b"), "'a\\\\b'");
        assert_eq!(py_repr(""), "''");
    }

    #[test]
    fn py_repr_escapes_what_python_does_not_print() {
        assert_eq!(py_repr("a\tb"), "'a\\tb'");
        assert_eq!(py_repr("\u{85}"), "'\\x85'");
        assert_eq!(py_repr("\u{7f}"), "'\\x7f'");
        assert_eq!(py_repr("\u{a0}"), "'\\xa0'");
        assert_eq!(py_repr("\u{200b}"), "'\\u200b'");
        assert_eq!(py_repr("\u{2028}"), "'\\u2028'");
        assert_eq!(py_repr("\u{e000}"), "'\\ue000'");
        assert_eq!(py_repr("\u{f0000}"), "'\\U000f0000'");
        assert_eq!(py_repr("\u{378}"), "'\\u0378'");
        assert_eq!(py_repr("é \u{4e2d}"), "'é \u{4e2d}'");
    }

    #[test]
    fn a_json_string_escapes_only_what_json_demands() {
        assert_eq!(json_string("é\u{7f}\u{2028}"), "\"é\u{7f}\u{2028}\"");
        assert_eq!(json_string("a\"b\\c\n\r\t\u{8}\u{c}\u{1}\u{1f}"), r#""a\"b\\c\n\r\t\b\f\u0001\u001f""#);
    }
}
