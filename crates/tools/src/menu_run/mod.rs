//! This module is for playing a disc's menu inside a contained runtime (agent mode, design step 4, pull request 2):
//! the disc tree a session plays (`tree.rs`: the files a job keeps, and an empty sparse stand-in for every clip),
//! then the sessions through the contained runtime, the agent's command and the replayer, which later tasks add here.
//! No error text holds a label, a reading, a log line or a name from a disc.

pub mod tree;

/// The folder of a disc tree under a runs folder (ST-1).
pub const DISCS_DIR: &str = "disc";
/// The folder of the sessions under a runs folder (ST-1).
pub const SESSIONS_DIR: &str = "run";
/// The most characters a plain name (a session's or a disc's) may have (ST-2).
pub const NAME_MAX: usize = 64;

/// True for a plain name (ST-2): 1 to `NAME_MAX` characters of `A-Z a-z 0-9 . _ -`, not `.` or `..`, and no dot at
/// the end. Such a name is the same on every system and cannot climb out of a folder.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MAX
        && name != "."
        && name != ".."
        && !name.ends_with('.')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_name_takes_only_the_plain_names() {
        for name in ["e001", "v-c001-2", "a.b", "A_b-9", "-", "_"] {
            assert!(plain_name(name), "{name:?}");
        }
        assert!(plain_name(&"a".repeat(NAME_MAX)));
        for name in ["", ".", "..", "a b", "a/b", "a\\b", "a.", "a..", "\u{e9}"] {
            assert!(!plain_name(name), "{name:?}");
        }
        assert!(!plain_name(&"a".repeat(NAME_MAX + 1)));
    }
}
