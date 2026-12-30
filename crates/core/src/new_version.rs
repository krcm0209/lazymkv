//! What the engine knows of lazymkv's newest release, and what it says of it (the installer's design, part 6.6). The
//! engine keeps it in `version-check.json`. Also which of two versions is the older one, for Setup (part 5.4). Pure:
//! nothing here reads a file or a clock, or asks anybody.

use serde::{Deserialize, Serialize};

use crate::record::check_format;
use crate::settings::version_triple;

/// The format of `version-check.json`.
pub const VERSION_CHECK_FORMAT: &str = "lazymkv version check v1";
/// The file in the engine's data folder that names the version that used it last. The engine writes it, and
/// `lazymkvctl setup check` reads it. Def: the installer's tasks, task 5, out of the engine's `backup`. Use: both.
pub const LAST_VERSION_FILE: &str = "last-version.txt";
/// The time between two requests, in seconds.
const DAY: u64 = 86_400;

/// The version of this program, when it is a release's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnVersion {
    text: String,
    number: (u32, u32, u32),
    /// It has an ending such as `-rc.1`, and so is older than the same number without one.
    unfinished: bool,
}

impl OwnVersion {
    /// The version `text`: three numbers, and after them an ending with `-`, one with `+`, or both. None for anything
    /// else and for the number 0.0.0, which every build has until the first release.
    pub fn read(text: &str) -> Option<OwnVersion> {
        let end = text.find(['-', '+']).unwrap_or(text.len());
        let number = version_triple(&text[..end]).filter(|number| *number != (0, 0, 0))?;
        Some(OwnVersion { text: text.to_string(), number, unfinished: text[end..].starts_with('-') })
    }

    /// The version as it was given.
    pub fn text(&self) -> &str {
        &self.text
    }

    fn is_older_than(&self, number: (u32, u32, u32)) -> bool {
        self.number < number || (self.number == number && self.unfinished)
    }
}

/// Whether the version `this` is older than the version `than`, so that it may not read what that one left. False when
/// either has no number (`OwnVersion::read`; TS-R18), and between two versions of one number that both have an ending
/// with `-`, since two endings are not compared. Def: the installer's tasks, task 5. Use: `lazymkvctl setup check`.
pub fn is_older(this: &str, than: &str) -> bool {
    match (OwnVersion::read(this), OwnVersion::read(than)) {
        (Some(this), Some(than)) => {
            this.number < than.number || (this.number == than.number && this.unfinished && !than.unfinished)
        }
        _ => false,
    }
}

/// The version of the release in GitHub's `answer`, from its `tag_name`: three numbers, with or without one `v` before
/// them. None for anything else. The text is made anew from the numbers, so nothing else of the answer gets further
/// (VN-R7).
pub fn released(answer: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }
    let release: Release = serde_json::from_slice(answer).ok()?;
    let (major, minor, patch) = version_triple(release.tag_name.strip_prefix('v').unwrap_or(&release.tag_name))?;
    Some(format!("{major}.{minor}.{patch}"))
}

/// What `version-check.json` holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionCheck {
    pub format: String,
    /// When GitHub was asked last, whatever came of it, in Unix seconds; 0 for never.
    pub asked_unix: u64,
    /// The version that the last answer named.
    pub newest: Option<String>,
    /// The version that the user was told of last.
    pub told: Option<String>,
}

impl Default for VersionCheck {
    fn default() -> VersionCheck {
        VersionCheck { format: VERSION_CHECK_FORMAT.to_string(), asked_unix: 0, newest: None, told: None }
    }
}

impl VersionCheck {
    /// Reads `version-check.json`. Err says why it does not read: bytes that are not JSON of this shape, another
    /// format, or a version that is not three numbers.
    pub fn read(document: &[u8]) -> Result<VersionCheck, String> {
        let value: serde_json::Value = serde_json::from_slice(document).map_err(|e| e.to_string())?;
        check_format(&value, VERSION_CHECK_FORMAT)?;
        let check: VersionCheck = serde_json::from_value(value).map_err(|e| e.to_string())?;
        for version in [&check.newest, &check.told].into_iter().flatten() {
            version_triple(version).ok_or_else(|| format!("\"{version}\" is no version"))?;
        }
        Ok(check)
    }

    /// Whether the last request is a day ago at `now_unix`, or there was none. One that lies ahead counts as a day ago:
    /// the clock was set back (VN-R4).
    pub fn due(&self, now_unix: u64) -> bool {
        now_unix.checked_sub(self.asked_unix).is_none_or(|passed| passed >= DAY)
    }

    /// Notes the version that an answer named. True when the user is to be told of it, and then it counts as told: it
    /// is newer than `own` and than the one told last (VN-R10).
    pub fn answered(&mut self, released: &str, own: &OwnVersion) -> bool {
        self.newest = Some(released.to_string());
        let tell = version_triple(released).is_some_and(|number| {
            let told = self.told.as_deref().and_then(version_triple);
            own.is_older_than(number) && told.is_none_or(|told| told < number)
        });
        if tell {
            self.told.clone_from(&self.newest);
        }
        tell
    }

    /// The version that the last answer named, when it is newer than `own`.
    pub fn out(&self, own: &OwnVersion) -> Option<&str> {
        self.newest.as_deref().filter(|newest| version_triple(newest).is_some_and(|number| own.is_older_than(number)))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    fn own(text: &str) -> OwnVersion {
        OwnVersion::read(text).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn a_build_that_is_no_release_has_no_version_to_compare() {
        for text in ["0.0.0", "0.0.0-rc.1", "", "0.1", "v0.1.0", "0.1.0.0", "unknown"] {
            assert_eq!(OwnVersion::read(text), None, "{text}");
        }
        assert_eq!(own("0.1.0-rc.1").text(), "0.1.0-rc.1");
    }

    #[test]
    fn a_version_with_an_ending_is_older_than_the_same_number_without_one() {
        for (have, seen, newer) in [
            ("0.1.0", "0.2.0", true),
            ("0.9.0", "0.10.0", true),
            ("0.1.0", "0.1.0", false),
            ("0.2.0", "0.1.9", false),
            ("0.1.0-rc.1", "0.1.0", true),
            ("0.1.0-rc.1", "0.0.9", false),
            ("0.1.0+build.7", "0.1.0", false),
            ("0.1.0+build-7", "0.1.0", false),
        ] {
            let check = VersionCheck { newest: Some(seen.to_string()), ..VersionCheck::default() };
            assert_eq!(check.out(&own(have)), newer.then_some(seen), "{have} {seen}");
        }
    }

    /// Two endings of the same number are not compared, so neither is older.
    #[test]
    fn a_version_is_older_only_when_both_have_a_number() {
        for (this, than, older) in [
            ("0.1.0", "0.2.0", true),
            ("0.9.0", "0.10.0", true),
            ("0.2.0-rc.1", "0.10.0-rc.1", true),
            ("0.1.0-rc.1", "0.1.0", true),
            ("0.1.0-rc.1", "0.1.0+build.7", true),
            ("0.1.0", "0.1.0", false),
            ("0.2.0", "0.1.9", false),
            ("0.1.0", "0.1.0-rc.1", false),
            ("0.1.0-rc.1", "0.1.0-rc.2", false),
            ("0.1.0-rc.2", "0.1.0-rc.1", false),
            ("0.1.0+build.7", "0.1.0", false),
            ("0.0.0", "0.1.0", false),
            ("0.1.0", "0.0.0", false),
            ("unknown", "0.1.0", false),
            ("0.1.0", "unknown", false),
            ("0.1.0", "", false),
        ] {
            assert_eq!(is_older(this, than), older, "{this} {than}");
        }
    }

    #[test]
    fn only_the_number_of_an_answer_is_read() {
        let of = |tag: &str| {
            let answer = json!({"tag_name": tag, "html_url": "https://example.org/x"});
            released(answer.to_string().as_bytes())
        };
        assert_eq!(of("v0.2.0").as_deref(), Some("0.2.0"));
        assert_eq!(of("0.2.0").as_deref(), Some("0.2.0"));
        assert_eq!(of("v00.2.0").as_deref(), Some("0.2.0"));
        for tag in [
            "",
            "v",
            "vv0.2.0",
            "V0.2.0",
            "v0.2",
            "v0.2.0.1",
            "v0.2.0-rc.1",
            "v0.2.0 ",
            "v0.2.0\nx",
            "v٠.2.0",
            "v99999999999.0.0",
        ] {
            assert_eq!(of(tag), None, "{tag:?}");
        }
        for answer in ["", "[]", "null", "{}", r#"{"tag_name":2}"#, r#"{"name":"v0.2.0"}"#, "<html>v0.2.0</html>"] {
            assert_eq!(released(answer.as_bytes()), None, "{answer}");
        }
    }

    #[test]
    fn a_day_passes_between_two_requests() {
        let asked = VersionCheck { asked_unix: 1_000_000, ..VersionCheck::default() };
        assert!(VersionCheck::default().due(1_000_000));
        assert!(!asked.due(1_000_000));
        assert!(!asked.due(1_000_000 + 86_399));
        assert!(asked.due(1_000_000 + 86_400));
        assert!(asked.due(999_999), "the clock was set back");
    }

    #[test]
    fn each_new_version_is_told_once_and_none_that_was_taken_back() {
        let (mut check, own) = (VersionCheck::default(), own("0.1.0"));
        for (answer, told, out) in [
            ("0.1.0", false, None),
            ("0.2.0", true, Some("0.2.0")),
            ("0.2.0", false, Some("0.2.0")),
            ("0.3.0", true, Some("0.3.0")),
            ("0.2.1", false, Some("0.2.1")),
            ("0.3.0", false, Some("0.3.0")),
            ("0.3.1", true, Some("0.3.1")),
            ("0.0.9", false, None),
        ] {
            assert_eq!(check.answered(answer, &own), told, "{answer}");
            assert_eq!(check.out(&own), out, "{answer}");
        }
        assert_eq!(check.told.as_deref(), Some("0.3.1"));
    }

    #[test]
    fn a_file_that_does_not_fit_is_refused() {
        let written = json!({"format": VERSION_CHECK_FORMAT, "asked_unix": 5, "newest": "0.2.0", "told": null});
        let read = |value: &Value| VersionCheck::read(value.to_string().as_bytes());
        let check = read(&written).unwrap();
        assert_eq!((check.asked_unix, check.newest.as_deref(), &check.told), (5, Some("0.2.0"), &None));
        assert_eq!(serde_json::to_value(&check).unwrap(), written);
        for (key, value) in [
            ("format", json!("lazymkv version check v2")),
            ("asked_unix", json!(-1)),
            ("newest", json!("soon")),
            ("told", json!("v0.2.0")),
        ] {
            let mut other = written.clone();
            other[key] = value;
            assert!(read(&other).is_err(), "{key}");
        }
        assert!(VersionCheck::read(b"").is_err());
    }
}
