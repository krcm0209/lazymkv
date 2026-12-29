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

/// The edit that leaves out the extras `keys` because of `why`: `left_out` of each and one note for each.
pub(crate) fn leave_out(keys: Vec<String>, why: &'static str) -> impl FnOnce(&mut JobRecord) + Send + 'static {
    move |record| {
        for title in record.titles.iter_mut().filter(|title| keys.contains(&title.key)) {
            title.left_out = Some(why.to_string());
            let detail = left_out_line(&title.key, why);
            record.notes.push(Noted { note: Note::ExtraLeftOut, stream: None, detail });
        }
        record.notes.sort_by_key(|noted| noted.note);
    }
}
