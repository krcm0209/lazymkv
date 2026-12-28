//! This module is for playing a disc's menu inside a contained runtime (agent mode, design step 4, pull request 2):
//! the disc tree a session plays (`tree.rs`: the files a job keeps, and an empty sparse stand-in for every clip),
//! the runtime file and the check of its files (`runtime.rs`), the launch through the platform's process guard
//! (`launch.rs`), the folders the second form of a runtime is given (`places.rs`), a session's pictures (`ppm.rs`), the
//! log lines an agent is shown (`shown.rs`), one session played through a launcher (`session.rs`), its folder made anew
//! after a launch of the second form (`rebuild.rs`), the second form's set-up (`setup.rs`), the agent's one command,
//! `lazymkv-menu` (`command.rs`), and the replayer (`replay.rs`). No error text holds a label, a reading, a log line or
//! a name from a disc; only the agent's command prints the shown log lines, to the agent that asked.

pub mod bind;
pub mod briefs;
pub mod command;
pub mod launch;
pub mod places;
pub mod ppm;
pub mod rebuild;
pub mod replay;
pub mod runtime;
pub mod session;
pub mod setup;
pub mod shown;
pub mod tree;

use lazymkv_core::snapshot::menu_file_name_refused;
use runtime::Layout;
use serde_json::{json, Value};

/// The folder of a disc tree under a runs folder (ST-7).
pub const DISCS_DIR: &str = "disc";
/// The folder of the sessions under a runs folder (ST-7).
pub const SESSIONS_DIR: &str = "run";
/// The most characters a plain name (a session's or a disc's) may have (ST-7).
pub const NAME_MAX: usize = 64;
/// The seconds a session may run before the launcher ends it (the limits).
pub const SESSION_SECONDS: u32 = 300;
/// The seconds added to a session's time for the launcher's own start and end; past it the whole process tree is
/// killed (the limits).
pub const GRACE_SECONDS: u32 = 60;
/// The seconds a launcher of the second form gets outside its own time cap, for its sweep before the program and its
/// clean-up after it; past them it is ended (MR3-R17).
pub const OUTSIDE_SECONDS_V2: u32 = 180;
/// The most launches of one session, or of one set-up, while the launcher answers that it is busy (MR3-R14).
pub const BUSY_TRIES: u32 = 30;
/// The most characters of a session folder's path with a runtime of the second form (MR3-R8).
pub const SESSION_PATH_MAX: usize = 200;
/// The file of a session folder that holds the launcher's last line (MR3-R13).
pub const LAUNCH_NAME: &str = "launch.txt";
/// The most bytes of each of a session's two output streams that are kept: 8 MiB (the limits).
pub const OUTPUT_MAX: usize = 8 * 1024 * 1024;
/// The most pictures of a session that are converted (the limits).
pub const PICTURES_MAX: usize = 500;

/// The seconds a killed command's session may outlive its `maxsec` (ST-15): the launcher's grace and what it gets
/// outside its cap, and in the second form a second for each try of a busy launcher too. What a session in the second
/// form may wait for held files, five seconds before its launch and five after it (`menu_run/rebuild.rs`), is not
/// counted: they add only when every other time is at its end too.
pub fn mark_grace(layout: Layout) -> u64 {
    match layout {
        Layout::V1 => u64::from(GRACE_SECONDS) * 2,
        Layout::V2 => u64::from(GRACE_SECONDS) + u64::from(OUTSIDE_SECONDS_V2) + u64::from(BUSY_TRIES),
    }
}

/// The player settings a session runs under: the disc's region and the country and languages the player reports.
/// They are always passed to the driver (ST-10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// The region: `A`, `B` or `C`.
    pub region: String,
    /// The country: two ASCII letters.
    pub country: String,
    /// The menu language: three ASCII letters.
    pub menu_lang: String,
    /// The audio language: three ASCII letters.
    pub audio_lang: String,
    /// The subtitle language: three ASCII letters.
    pub pg_lang: String,
}

/// The five keys of a profile.
const PROFILE_KEYS: [&str; 5] = ["region", "country", "menu_lang", "audio_lang", "pg_lang"];

/// The text of `value` when it is a string of exactly `len` ASCII letters.
fn letters(value: &Value, len: usize) -> Option<String> {
    let text = value.as_str()?;
    (text.len() == len && text.bytes().all(|byte| byte.is_ascii_alphabetic())).then(|| text.to_string())
}

impl Profile {
    /// The profile a JSON object holds: exactly the five keys, the region `A`, `B` or `C`, the country two ASCII
    /// letters and each language three. Err is a fixed sentence (ST-10).
    pub fn from_value(value: &Value) -> Result<Profile, String> {
        let object = value.as_object().ok_or("the profile is not an object")?;
        if object.len() != PROFILE_KEYS.len() || PROFILE_KEYS.iter().any(|key| !object.contains_key(*key)) {
            return Err("the profile does not hold exactly its five keys".to_string());
        }
        let region = match object["region"].as_str() {
            Some(text @ ("A" | "B" | "C")) => text.to_string(),
            _ => return Err("the profile's region is not A, B or C".to_string()),
        };
        let country = letters(&object["country"], 2).ok_or("the profile's country is not two letters")?;
        let language = |key: &str| letters(&object[key], 3).ok_or(format!("the profile's {key} is not three letters"));
        Ok(Profile {
            region,
            country,
            menu_lang: language("menu_lang")?,
            audio_lang: language("audio_lang")?,
            pg_lang: language("pg_lang")?,
        })
    }

    /// The profile as a JSON object of its five keys (ST-10).
    pub fn to_value(&self) -> Value {
        json!({
            "region": self.region,
            "country": self.country,
            "menu_lang": self.menu_lang,
            "audio_lang": self.audio_lang,
            "pg_lang": self.pg_lang,
        })
    }

    /// The driver's options for this profile: `-region R -country C -menulang L -audiolang L -pglang L` (ST-10).
    pub fn driver_options(&self) -> Vec<String> {
        [
            ("-region", &self.region),
            ("-country", &self.country),
            ("-menulang", &self.menu_lang),
            ("-audiolang", &self.audio_lang),
            ("-pglang", &self.pg_lang),
        ]
        .into_iter()
        .flat_map(|(option, value)| [option.to_string(), value.clone()])
        .collect()
    }
}

/// True for a plain name (ST-7): 1 to `NAME_MAX` characters of `A-Z a-z 0-9 . _ -`, not `.` or `..`, no dot at the
/// end, and not a Windows device name (`CON`, `NUL`, `COM1`, ... in any case, also before a dot, as the snapshot's
/// name rule has it; A-M8). Such a name is the same on every system and cannot climb out of a folder.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MAX
        && name != "."
        && name != ".."
        && !name.ends_with('.')
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        && !menu_file_name_refused(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_outlives_the_launchers_own_time() {
        assert_eq!((mark_grace(Layout::V1), mark_grace(Layout::V2)), (120, 270));
    }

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

    #[test]
    fn plain_name_refuses_the_windows_device_names() {
        for name in ["CON", "con", "Nul", "aux", "PRN", "COM1", "com9", "LPT0", "nul.txt", "CON.d01"] {
            assert!(!plain_name(name), "{name:?}");
        }
        for name in ["CONS", "con1", "COM10", "LPT", "a.con", "d01", "nul_"] {
            assert!(plain_name(name), "{name:?}");
        }
    }

    #[test]
    fn a_profile_reads_checks_and_gives_the_driver_its_options() {
        let value = json!({"region": "A", "country": "us", "menu_lang": "eng", "audio_lang": "fra", "pg_lang": "deu"});
        let profile = Profile::from_value(&value).unwrap();
        assert_eq!(profile.audio_lang, "fra");
        assert_eq!(profile.to_value(), value);
        assert_eq!(
            profile.driver_options(),
            ["-region", "A", "-country", "us", "-menulang", "eng", "-audiolang", "fra", "-pglang", "deu"]
        );
        let refused = |key: &str, to: Value| {
            let mut changed = value.clone();
            changed[key] = to;
            Profile::from_value(&changed).is_err()
        };
        assert!(refused("region", json!("D")) && refused("region", json!("a")) && refused("region", json!(1)));
        assert!(refused("country", json!("usa")) && refused("country", json!("u1")));
        assert!(refused("menu_lang", json!("en")) && refused("audio_lang", json!("fr1")));
        assert!(refused("pg_lang", json!(null)));
        let mut extra = value.clone();
        extra["more"] = json!(1);
        assert!(Profile::from_value(&extra).is_err());
        let mut missing = value.clone();
        missing.as_object_mut().unwrap().remove("pg_lang");
        assert!(Profile::from_value(&missing).is_err());
        assert!(Profile::from_value(&json!([1])).is_err());
    }
}
