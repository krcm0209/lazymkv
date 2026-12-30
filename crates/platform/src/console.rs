//! What `cmd.exe` is told when the desktop app opens lazymkvctl in a console window (SP-R22).

/// The text after `/c`, or None when a word holds anything but letters, digits and `-`, so that nothing in it needs
/// quoting and `cmd.exe` reads none of it as its own. The program is named from its own folder, which is the current
/// one, so the folder's name is never on the command line. Without `pause` the last line would vanish with the window.
pub(crate) fn console_line(words: &[&str]) -> Option<String> {
    let plain = |word: &&str| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if !words.iter().all(plain) {
        return None;
    }
    let words: String = words.iter().map(|word| format!(" {word}")).collect();
    Some(format!(r"title lazymkv & .\lazymkvctl.exe{words} & pause"))
}

#[cfg(test)]
mod tests {
    use super::console_line;

    #[test]
    fn only_plain_words_reach_the_console() {
        let line = |words: &[&str]| console_line(words);
        assert_eq!(
            line(&["review", "0a1b-2"]).as_deref(),
            Some(r"title lazymkv & .\lazymkvctl.exe review 0a1b-2 & pause")
        );
        for bad in ["a b", "a&b", "%PATH%", "\"", "", "..\\x"] {
            assert_eq!(line(&["review", bad]), None, "{bad}");
        }
    }
}
