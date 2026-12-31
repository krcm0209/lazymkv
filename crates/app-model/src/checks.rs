//! The last self-test in four or five lines, and the free space it found (SP-R18, SP-R19, SP-R31, SP-E5).

use lazymkv_core::check_text::{CheckCode, CHECK_ROWS};
use lazymkv_core::ipc::SelfTestCheck;

use crate::words;

/// A line of the last check, which tells of several rows of the self-test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// MakeMKV, its key, the drive and Java.
    MakeMkv,
    /// The folders of the settings.
    Folders,
    /// TMDb's key.
    MovieNames,
    /// The addresses messages go to.
    Messages,
    /// What comes with lazymkv. The line shows only when it has a problem (SP-R19).
    Parts,
}

impl Group {
    /// The lines of the last check, in their order. [`Group::Parts`] is left out while it has no problem.
    pub const ALL: [Group; 5] = [Group::MakeMkv, Group::Folders, Group::MovieNames, Group::Messages, Group::Parts];

    /// What the page calls the line.
    pub fn name(self) -> &'static str {
        match self {
            Group::MakeMkv => words::GROUP_MAKEMKV,
            Group::Folders => words::GROUP_FOLDERS,
            Group::MovieNames => words::GROUP_MOVIE_NAMES,
            Group::Messages => words::GROUP_MESSAGES,
            Group::Parts => words::GROUP_PARTS,
        }
    }
}

/// The line that tells of the row `row` of the self-test, None for a row this app does not know.
pub fn group_of(row: &str) -> Option<Group> {
    match row {
        "makemkvcon" | "makemkv_key" | "drive" | "java" => Some(Group::MakeMkv),
        "staging_root" | "tuning_root" | "movies_root" | "tv_root" => Some(Group::Folders),
        "tmdb_token" => Some(Group::MovieNames),
        "ha_webhook_url" | "webhook_url" => Some(Group::Messages),
        "ffprobe" | "ffmpeg" | "menu_runtime" | "menu_launcher" | "menu_access" | "menu_java" | "start_at_sign_in" => {
            Some(Group::Parts)
        }
        _ => None,
    }
}

/// What a line of the last check says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// All is well.
    Ok,
    /// Nothing of the line is in use.
    NotNeeded,
    /// Some of it has not been looked at.
    NotChecked,
    /// Something of it is wrong.
    Problem,
}

impl Verdict {
    /// The word beside the line.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Ok => words::CHECK_OK,
            Verdict::NotNeeded => words::CHECK_NOT_NEEDED,
            Verdict::NotChecked => words::CHECK_NOT_YET,
            Verdict::Problem => words::CHECK_PROBLEM,
        }
    }
}

/// What the line of `group` says about `checks`. A problem wins, then what was not checked; "not needed" only when
/// nothing of the line is needed.
pub fn verdict(checks: &[SelfTestCheck], group: Group) -> Verdict {
    let rows: Vec<Verdict> = CHECK_ROWS
        .iter()
        .filter(|name| group_of(name) == Some(group))
        .map(|name| checks.iter().find(|check| check.name == *name).map_or(Verdict::NotChecked, of_row))
        .collect();
    let worst = [Verdict::Problem, Verdict::NotChecked, Verdict::Ok].into_iter().find(|worst| rows.contains(worst));
    worst.unwrap_or(Verdict::NotNeeded)
}

/// What the page calls the row of `check` when it needs somebody; None while the row is well, was not checked, or is
/// one that this app does not know. A folder has a title of its own: the sentence on it does not say which one it is.
pub fn title_of_problem(check: &SelfTestCheck) -> Option<&'static str> {
    if of_row(check) != Verdict::Problem {
        return None;
    }
    Some(match check.name.as_str() {
        "staging_root" => words::FOLDER_FOR_WORK,
        "movies_root" => words::FOLDER_FOR_MOVIES,
        "tv_root" => words::FOLDER_FOR_SHOWS,
        "drive" => words::ROW_DRIVE,
        other => group_of(other)?.name(),
    })
}

/// What one row says.
fn of_row(check: &SelfTestCheck) -> Verdict {
    match check.code {
        CheckCode::NotChecked | CheckCode::Cancelled => Verdict::NotChecked,
        // Java stops no disc, so a PC without it must not ask for somebody for ever (SP-R31).
        _ if !check.ok && check.name != "java" => Verdict::Problem,
        CheckCode::NotSet | CheckCode::SwitchedOff | CheckCode::ModeOff if check.ok => Verdict::NotNeeded,
        _ => Verdict::Ok,
    }
}

/// The folders a disc goes through: any of them stops one when it is full (SP-R18).
const FILLED_BY_A_DISC: [&str; 3] = ["staging_root", "movies_root", "tv_root"];

/// The smallest free space of the folders a disc goes through, None when the check found none.
pub fn free_space(checks: &[SelfTestCheck]) -> Option<String> {
    let folders = checks.iter().filter(|check| FILLED_BY_A_DISC.contains(&check.name.as_str()));
    folders.filter_map(|check| check.free_bytes).min().map(room)
}

/// One GB as drives are sold.
const GB: u64 = 1_000_000_000;

/// A size in words (SP-E5): whole GB, and from 1,000 of them on TB with one decimal. It rounds down as
/// `core::check_text` does, so that one folder has one size (SP-E21).
pub fn room(bytes: u64) -> String {
    if bytes < GB {
        return words::UNDER_A_GIGABYTE.to_string();
    }
    let whole = bytes / GB;
    if whole < 1_000 {
        return words::filled(words::GIGABYTES, &[("size", &whole.to_string())]);
    }
    let tenths = bytes / (100 * GB);
    words::filled(words::TERABYTES, &[("size", &format!("{}.{}", tenths / 10, tenths % 10))])
}

#[cfg(test)]
mod tests {
    use lazymkv_core::check_text::{CheckCode, CHECK_ROWS};
    use lazymkv_core::ipc::SelfTestCheck;

    use super::*;

    fn row(name: &str, code: CheckCode, ok: bool) -> SelfTestCheck {
        SelfTestCheck {
            name: name.to_string(),
            ok,
            detail: String::new(),
            path: None,
            version: None,
            found: None,
            busy: false,
            code,
            host: None,
            minimum: None,
            free_bytes: None,
        }
    }

    /// Every row passed, but for those of `changed`.
    fn all_but(changed: &[SelfTestCheck]) -> Vec<SelfTestCheck> {
        CHECK_ROWS
            .iter()
            .map(|name| {
                let changed = changed.iter().find(|row| row.name == *name);
                changed.cloned().unwrap_or_else(|| row(name, CheckCode::Ok, true))
            })
            .collect()
    }

    #[test]
    fn every_row_of_the_self_test_has_a_group() {
        let of = |group| CHECK_ROWS.into_iter().filter(|name| group_of(name) == Some(group)).collect::<Vec<_>>();
        assert!(CHECK_ROWS.iter().all(|name| group_of(name).is_some()));
        assert_eq!(of(Group::MakeMkv), ["makemkvcon", "makemkv_key", "drive", "java"]);
        assert_eq!(of(Group::Folders), ["staging_root", "tuning_root", "movies_root", "tv_root"]);
        assert_eq!(of(Group::MovieNames), ["tmdb_token"]);
        assert_eq!(of(Group::Messages), ["ha_webhook_url", "webhook_url"]);
        assert_eq!(group_of("folder"), None);
    }

    #[test]
    fn a_group_is_as_good_as_its_worst_row() {
        for group in Group::ALL {
            assert_eq!(verdict(&all_but(&[]), group), Verdict::Ok, "{group:?}");
        }
        let checks = all_but(&[
            row("movies_root", CheckCode::NoWrite, false),
            row("tv_root", CheckCode::NotChecked, false),
        ]);
        assert_eq!(verdict(&checks, Group::Folders), Verdict::Problem);
        assert_eq!(verdict(&checks, Group::MakeMkv), Verdict::Ok);
    }

    #[test]
    fn a_row_not_checked_yet_is_no_problem() {
        for code in [CheckCode::NotChecked, CheckCode::Cancelled] {
            let checks = all_but(&[row("tmdb_token", code, false)]);
            assert_eq!(verdict(&checks, Group::MovieNames), Verdict::NotChecked, "{code:?}");
        }
        // A row that is not in the list was not checked either.
        for group in Group::ALL {
            assert_eq!(verdict(&[], group), Verdict::NotChecked, "{group:?}");
        }
    }

    #[test]
    fn a_row_of_another_name_changes_nothing() {
        let mut checks = all_but(&[]);
        checks.push(row("folder", CheckCode::Missing, false));
        for group in Group::ALL {
            assert_eq!(verdict(&checks, group), Verdict::Ok, "{group:?}");
        }
    }

    #[test]
    fn a_switched_off_channel_is_not_needed() {
        let off = row("ha_webhook_url", CheckCode::SwitchedOff, true);
        let checks = all_but(&[off.clone(), row("webhook_url", CheckCode::NotSet, true)]);
        assert_eq!(verdict(&checks, Group::Messages), Verdict::NotNeeded);
        assert_eq!(verdict(&all_but(&[off]), Group::Messages), Verdict::Ok);
    }

    #[test]
    fn java_is_never_a_problem() {
        for code in [CheckCode::NotFound, CheckCode::NotRun] {
            let checks = all_but(&[row("java", code, false)]);
            assert_eq!(verdict(&checks, Group::MakeMkv), Verdict::Ok, "{code:?}");
        }
    }

    /// DVDs need no key, and a Blu-ray is read in the free trial. A trial that is over and a refused key stop one.
    #[test]
    fn no_key_yet_and_the_free_trial_are_no_problem() {
        let line = |code, ok| {
            let key = row("makemkv_key", code, ok);
            (verdict(&all_but(&[key.clone()]), Group::MakeMkv), title_of_problem(&key))
        };
        for code in [CheckCode::NoKey, CheckCode::Trial] {
            assert_eq!(line(code, true), (Verdict::Ok, None), "{code:?}");
        }
        for code in [CheckCode::TrialOver, CheckCode::LicenceRefused] {
            assert_eq!(line(code, false), (Verdict::Problem, Some("MakeMKV")), "{code:?}");
        }
    }

    #[test]
    fn a_row_with_a_problem_has_a_title() {
        let title = |name: &str| title_of_problem(&row(name, CheckCode::Missing, false));
        assert_eq!(title("movies_root"), Some("Folder for movies"));
        assert_eq!(title("tv_root"), Some("Folder for TV shows"));
        assert_eq!(title("staging_root"), Some("Folder for work in progress"));
        assert_eq!(title("drive"), Some("Drive"));
        assert_eq!(title("tmdb_token"), Some("Movie names"));
        assert_eq!((title("java"), title("folder")), (None, None));
        for name in CHECK_ROWS {
            assert_eq!(title(name).is_some(), name != "java", "{name}");
            assert_eq!(title_of_problem(&row(name, CheckCode::Ok, true)), None, "{name}");
            assert_eq!(title_of_problem(&row(name, CheckCode::NotChecked, false)), None, "{name}");
        }
    }

    #[test]
    fn the_smallest_free_space_counts() {
        let free = |name, bytes| SelfTestCheck { free_bytes: Some(bytes), ..row(name, CheckCode::Ok, true) };
        let checks = [
            free("staging_root", 3_140_000_000_000),
            free("movies_root", 850_000_000_000),
            free("tv_root", 4_000_000_000_000),
            // Not a folder that a disc goes through.
            free("tuning_root", 1_000_000_000),
        ];
        assert_eq!(free_space(&checks).as_deref(), Some("850 GB"));
        assert_eq!(free_space(&checks[..1]).as_deref(), Some("3.1 TB"));
        assert_eq!(free_space(&[row("movies_root", CheckCode::NoAnswer, false)]), None);
    }

    #[test]
    fn a_size_is_written_in_the_unit_that_fits_it() {
        let sizes = [
            (0, "less than 1 GB"),
            (999_999_999, "less than 1 GB"),
            (1_000_000_000, "1 GB"),
            (48_300_000_000, "48 GB"),
            (849_700_000_000, "849 GB"),
            (999_500_000_000, "999 GB"),
            (1_000_000_000_000, "1.0 TB"),
            (3_140_000_000_000, "3.1 TB"),
            (3_190_000_000_000, "3.1 TB"),
            (u64::MAX, "18446744.0 TB"),
        ];
        for (bytes, expected) in sizes {
            assert_eq!(room(bytes), expected, "{bytes}");
        }
    }
}
