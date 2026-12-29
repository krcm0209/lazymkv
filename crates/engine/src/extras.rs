//! Leaving out an extra (the what-to-keep design, part 9.5): nothing about an extra holds, delays or fails the movie,
//! so what would stop the job on a main title only leaves the extra out. The steps do it for the title they work on
//! (`steps.rs`, `or_left_out`), the owner thread when the disc is out (`owner.rs`, `extras_without_disc`).

use lazymkv_core::job::{Event, Failure, FailureClass, OutputCause};
use lazymkv_core::plan::Plan;
use lazymkv_core::record::{JobRecord, TitleRecord};
use lazymkv_core::review::{Note, Noted};
use lazymkv_core::unread::is_done;

/// Why the extras still to come are left out when the disc is out of its drive.
pub(crate) const DISC_OUT: &str = "the disc was taken out";
const UNREAD: &str = "it could not be read";
const FAILED: &str = "reading it failed";
const NOT_VERIFIED: &str = "its file failed the check twice";
const NO_ROOM: &str = "there was no room for it";
const NOT_WRITTEN: &str = "its file could not be written";
const NO_LICENCE: &str = "MakeMKV needs a new key or a new version";
const NO_NETWORK: &str = "MakeMKV needs the network";

/// Which extras are left out by what happened to one, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LeavesOut {
    pub why: &'static str,
    /// Whether the extras after it go too, because the next one would end the same way.
    pub later_too: bool,
}

/// What `event`, a step's result on an extra, leaves out. None for a result the job acts on as for any title: a title
/// that went well, a first failed check, a lost share and a missing tool.
pub(crate) fn left_out_by(event: &Event) -> Option<LeavesOut> {
    let only_it = |why| Some(LeavesOut { why, later_too: false });
    let later_too = |why| Some(LeavesOut { why, later_too: true });
    match event {
        Event::TitleUnreadable => only_it(UNREAD),
        Event::TitleVerifyFailed { second: true, .. } => only_it(NOT_VERIFIED),
        Event::SpaceShort => only_it(NO_ROOM),
        Event::LicenceMessage | Event::VersionMessage => later_too(NO_LICENCE),
        Event::NetworkNeeded => later_too(NO_NETWORK),
        Event::TitleRipFailed { failure } | Event::ExtractFailed { failure } => match failure {
            Failure { class: FailureClass::MediaReadError, .. } => only_it(UNREAD),
            Failure { class: FailureClass::DriveIncapable | FailureClass::Unknown, .. } => only_it(FAILED),
            Failure { class: FailureClass::Licence | FailureClass::NeedsMakeMkvUpdate, .. } => later_too(NO_LICENCE),
            Failure { class: FailureClass::NeedsNetwork, .. } => later_too(NO_NETWORK),
            Failure { output: Some(OutputCause::OutOfSpace | OutputCause::WriteError), .. } => later_too(NOT_WRITTEN),
            Failure {
                class: FailureClass::Output | FailureClass::LookupUnavailable | FailureClass::ToolMissing, ..
            } => None,
        },
        _ => None,
    }
}

/// The keys of `plan`'s extras that are neither ripped and checked nor left out, in plan order.
pub(crate) fn open_extras(plan: &Plan, titles: &[TitleRecord]) -> Vec<String> {
    let is_open = |key: &str| titles.iter().any(|title| title.key == key && !is_done(title));
    plan.extras().filter(|planned| is_open(&planned.key)).map(|planned| planned.key.clone()).collect()
}

/// What the note `extra_left_out` and job.log say of the extra `key`.
pub(crate) fn left_out_line(key: &str, why: &str) -> String {
    format!("{key}: left out: {why}")
}

/// The edit that leaves out the extras `keys` because of `why`: `left_out` of each and one note for each. One that is
/// left out already keeps its first reason and its one note.
pub(crate) fn leave_out(keys: Vec<String>, why: &'static str) -> impl FnOnce(&mut JobRecord) + Send + 'static {
    move |record| {
        let open = |title: &&mut TitleRecord| title.left_out.is_none() && keys.contains(&title.key);
        for title in record.titles.iter_mut().filter(open) {
            title.left_out = Some(why.to_string());
            let detail = left_out_line(&title.key, why);
            record.notes.push(Noted { note: Note::ExtraLeftOut, stream: None, detail });
        }
        record.notes.sort_by_key(|noted| noted.note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::tests::plan_with_an_extra;
    use lazymkv_core::job::{State, Tool};
    use lazymkv_core::profile::JOB_PROFILE_FILE;
    use lazymkv_core::record::JOB_FORMAT;

    /// The table of what-to-keep plan 6, Task 5, row by row, for a rip and for an extraction.
    #[test]
    fn what_goes_wrong_with_an_extra_leaves_it_out_for_the_table_s_reason() {
        let failure = |class, output| Failure { class, output };
        let both = |failure: Failure| [Event::TitleRipFailed { failure }, Event::ExtractFailed { failure }];
        let left_out = |event: &Event| left_out_by(event).map(|leaves| (leaves.why, leaves.later_too));
        let classes = [
            (FailureClass::MediaReadError, "it could not be read", false),
            (FailureClass::DriveIncapable, "reading it failed", false),
            (FailureClass::Unknown, "reading it failed", false),
            (FailureClass::Licence, "MakeMKV needs a new key or a new version", true),
            (FailureClass::NeedsMakeMkvUpdate, "MakeMKV needs a new key or a new version", true),
            (FailureClass::NeedsNetwork, "MakeMKV needs the network", true),
        ];
        for (class, why, later_too) in classes {
            for event in both(failure(class, None)) {
                assert_eq!(left_out(&event), Some((why, later_too)), "{event:?}");
            }
        }
        for cause in [OutputCause::OutOfSpace, OutputCause::WriteError] {
            for event in both(failure(FailureClass::Output, Some(cause))) {
                assert_eq!(left_out(&event), Some(("its file could not be written", true)), "{event:?}");
            }
        }
        let events = [
            (Event::TitleUnreadable, "it could not be read", false),
            (Event::TitleVerifyFailed { second: true, last: false }, "its file failed the check twice", false),
            (Event::SpaceShort, "there was no room for it", false),
            (Event::LicenceMessage, "MakeMKV needs a new key or a new version", true),
            (Event::VersionMessage, "MakeMKV needs a new key or a new version", true),
            (Event::NetworkNeeded, "MakeMKV needs the network", true),
        ];
        for (event, why, later_too) in events {
            assert_eq!(left_out(&event), Some((why, later_too)), "{event:?}");
        }
    }

    /// The table's last row: the job acts as it does for any title. (A cancelled step gives no event at all.)
    #[test]
    fn every_other_result_of_an_extra_acts_as_today() {
        let lost = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
        let no_cause = Failure { class: FailureClass::Output, output: None };
        let no_tool = Failure { class: FailureClass::ToolMissing, output: None };
        let mut events = vec![
            Event::ShareLost,
            Event::ToolMissing { tool: Tool::Makemkvcon },
            Event::TitleVerifyFailed { second: false, last: true },
            Event::TitleRipped,
            Event::TitleExtracted,
            Event::TitleVerified { last: false },
            Event::MediaRemoved,
        ];
        for failure in [lost, no_cause, no_tool] {
            events.extend([Event::TitleRipFailed { failure }, Event::ExtractFailed { failure }]);
        }
        for event in events {
            assert_eq!(left_out_by(&event), None, "{event:?}");
        }
    }

    /// The first reason stays, with its one note.
    #[test]
    fn an_extra_is_left_out_once() {
        let title = |key: &str| TitleRecord {
            key: key.to_string(), scan_title: 0, rip_index: None, attempts: 0, verified: false, verify_failures: 0,
            read_errors: vec![], rip_reviews: vec![], decision: None, filed: None, in_library: None,
            rip_started_ms: None, copy_index: None, read_failures: 0, left_out: None,
        };
        let mut record = JobRecord {
            format: JOB_FORMAT.to_string(), id: "a-1".to_string(), fingerprint: "AAA".to_string(), disc_id: None,
            drive: "tok0".to_string(), created_unix: 1, updated_unix: 1, state: State::Ripping, message: None,
            rip_again: false, profile: JOB_PROFILE_FILE.to_string(), plan: Some(plan_with_an_extra()),
            titles: vec![title("t00-00800"), title("t01-00901")], filed_unix: None, collisions: vec![], notes: vec![],
            tuning_copy: None, rip_deleted_unix: None, copy_read_failures: 0, titles_read: 0, unread: false,
        };
        let keys = || vec!["t01-00901".to_string()];
        leave_out(keys(), UNREAD)(&mut record);
        leave_out(keys(), DISC_OUT)(&mut record);
        assert_eq!(record.titles[1].left_out.as_deref(), Some("it could not be read"));
        let detail = "t01-00901: left out: it could not be read".to_string();
        assert_eq!(record.notes, [Noted { note: Note::ExtraLeftOut, stream: None, detail }]);
        assert_eq!(record.titles[0], title("t00-00800"));
    }
}
