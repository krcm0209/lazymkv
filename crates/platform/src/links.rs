//! Which web addresses the desktop app opens (its design, part 6). `win::open_link` opens them.

/// Whether `url` is a plain web address: `https://`, a host that starts with a letter or a digit, and nothing but the
/// letters, digits and signs such an address needs. There is no `@`, which can hide the host behind a known name, and
/// no comma, quote, backslash or space, which explorer.exe or the command line could take for the start of something
/// else. Def: the desktop app's shell, task 4. Use: `win::open_link`.
pub fn link_allowed(url: &str) -> bool {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "-._~:/?#&=+%".contains(letter);
    url.strip_prefix("https://")
        .is_some_and(|rest| rest.starts_with(|first: char| first.is_ascii_alphanumeric()) && rest.chars().all(plain))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_web_address_is_opened() {
        assert!(link_allowed("https://www.themoviedb.org/settings/api"));
        for bad in [
            "http://a.b",
            "https://",
            "file:///C:/x",
            "https://a.b/ c",
            "https://a.b/\"x",
            "https://ä.b",
            "-https://a.b",
        ] {
            assert!(!link_allowed(bad), "{bad}");
        }
    }

    /// The address becomes an argument of explorer.exe, which splits its arguments at commas.
    #[test]
    fn an_address_that_explorer_could_read_as_more_is_not_opened() {
        assert!(link_allowed("https://a.b/c_d/~e?f=1&g=%20+h#i-j"));
        for bad in [
            "https://a.b/,/select,C:\\x",
            "https://a.b/,c",
            "https://a.b\\c",
            "https://a.b/\0",
            "https://a.b/\n",
            "https:///c",
            "https://?c",
            "https://-a.b",
            "https://known.site@a.b",
        ] {
            assert!(!link_allowed(bad), "{bad:?}");
        }
    }
}
