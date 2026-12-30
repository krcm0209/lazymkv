//! Leaving out an extra (the what-to-keep design, part 9.5): nothing about an extra holds, delays or fails the movie,
//! so what would stop the job on a main title only leaves the extra out. The steps do it for the title they work on
//! (`steps.rs`, `or_left_out`), the owner thread when the disc is out (`owner.rs`, `extras_without_disc`).
//!
//! And what the filing of the extras knows (`steps.rs`, `file_extras`): which name in the library an extra gets
//! (`place_of`), and what this filing has put there already (`Filing`).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use lazymkv_core::decision::COPY_LABEL_MAX;
use lazymkv_core::disc::DURATION_MATCH_S;
use lazymkv_core::job::{Event, Failure, FailureClass, OutputCause};
use lazymkv_core::keep::repeats::SAME_LENGTH_S;
use lazymkv_core::lang::norm_lang;
use lazymkv_core::naming::{NamedPath, ShowDisc};
use lazymkv_core::plan::{Plan, PlannedRole};
use lazymkv_core::record::{FiledFile, JobRecord, TitleRecord};
use lazymkv_core::recording::files::{MkvTrack, MkvmergeIdent};
use lazymkv_core::review::{Note, Noted};
use lazymkv_core::settings::same_path;
use lazymkv_core::tracks::layout::Layout;
use lazymkv_core::unread::is_done;
use lazymkv_core::verify::{file_duration, file_language, VerifyReport};
use lazymkv_platform::write_atomic;

/// Why the extras still to come are left out when the disc is out of its drive.
pub(crate) const DISC_OUT: &str = "the disc was taken out";
const UNREAD: &str = "it could not be read";
const FAILED: &str = "reading it failed";
const NOT_VERIFIED: &str = "its file failed the check twice";
pub(crate) const NO_ROOM: &str = "there was no room for it";
const NOT_WRITTEN: &str = "its file could not be written";
const NO_LICENCE: &str = "MakeMKV needs a new key or a new version";
const NO_NETWORK: &str = "MakeMKV needs the network";
/// Why an extra is left out of a filing that the user stopped once the film was filed (KP6-R7).
pub(crate) const STOPPED: &str = "it was stopped";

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

/// The lines for job.log about the extras that a stopped filing left out (KP6-R7), as `record`'s notes have them. The
/// step cannot write them itself: the end of the engine stops it in the same way, and then no extra is left out.
pub(crate) fn stopped_lines(record: &JobRecord) -> Vec<String> {
    let notes = record.notes.iter().filter(|noted| noted.note == Note::ExtraLeftOut);
    notes.map(|noted| noted.detail.clone()).filter(|line| line.ends_with(&left_out_line("", STOPPED))).collect()
}

/// `<job>/filing.json` (KP6-R14), by title key: what this filing has put into the library, which the job's record only
/// learns when the step ends. `mtime_unix` 0: this extra is about to be placed. Written whole with `write_atomic`; one
/// that cannot be read counts as absent, with a job.log line.
pub(crate) type Filing = BTreeMap<String, FiledFile>;

/// `Filing`'s file in the job folder.
pub(crate) const FILING_FILE: &str = "filing.json";

/// The job folder's `Filing`, an empty one when there is none. Err is `<path>: <reason>`.
pub(crate) fn read_filing(job_dir: &Path) -> Result<Filing, String> {
    let path = job_dir.join(FILING_FILE);
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Filing::new()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// Err is `<path>: <reason>`.
pub(crate) fn write_filing(job_dir: &Path, filing: &Filing) -> Result<(), String> {
    let path = job_dir.join(FILING_FILE);
    let bytes = serde_json::to_vec_pretty(filing).map_err(|error| format!("{}: {error}", path.display()))?;
    write_atomic(&path, &bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// What stands before the names of a show's extras: the first season number of the plan's episodes, and the disc by its
/// number, else by the first eight signs of its `fingerprint`. None for a movie.
pub(crate) fn show_disc(plan: &Plan, fingerprint: &str) -> Option<ShowDisc> {
    let episodes = plan.main_titles().filter_map(|title| match &title.role {
        PlannedRole::Episode(episode) => Some(episode.season),
        _ => None,
    });
    let mut seasons = episodes.peekable();
    seasons.peek()?;
    let disc = match plan.disc_number {
        Some(number) => number.to_string(),
        None => fingerprint.chars().take(8).collect::<String>().to_ascii_lowercase(),
    };
    Some(ShowDisc { season: seasons.flatten().next(), disc: format!("Disc {disc}") })
}

/// A file's length, and type, codec and language (`file_language`) of each track in its order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub seconds: f64,
    pub tracks: Vec<(String, String, String)>,
}

impl Look {
    pub(crate) fn of(file: &MkvmergeIdent) -> Look {
        let track = |track: &MkvTrack| (track.r#type.clone(), track.codec.clone(), file_language(track));
        Look { seconds: file_duration(file), tracks: file.tracks.iter().map(track).collect() }
    }

    /// The look of the file that a remux with `layout` makes of the staged `file`, whose report is `staged`: the tracks
    /// and languages are the layout's, the codecs and the length the file's own.
    pub(crate) fn remuxed(layout: &Layout, staged: &VerifyReport, file: &MkvmergeIdent) -> Look {
        let tracks = layout.tracks.iter().filter_map(|track| {
            let (_, id) = staged.pairs.iter().find(|(stream, _)| *stream == track.stream)?;
            let found = file.tracks.iter().find(|found| Some(found.id) == *id)?;
            Some((found.r#type.clone(), found.codec.clone(), norm_lang(track.language.as_deref())))
        });
        Look { seconds: file_duration(file), tracks: tracks.collect() }
    }
}

/// What stands at a path an extra could take. ThisExtra: the job's own unchanged file of it. OtherOfThisJob: placed in
/// this run, or recorded for another title. Foreign(None): a file or a path that cannot be read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Found {
    Nothing,
    ThisExtra,
    OtherOfThisJob,
    Foreign(Option<Look>),
}

/// Where an extra goes in the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// To this path, which holds nothing or this extra.
    Free(NamedPath),
    /// Nowhere: this file, which is not the job's own, or no longer as the job left it, is the same extra.
    SameExtra(NamedPath),
    NoneFree,
}

/// The first of `path(None)`, `path(Some(2))` up to `COPY_LABEL_MAX` that holds nothing or this extra. A foreign file
/// that is the same extra ends the search: for one with a name (`named`) the length to 2 seconds, for one without the
/// length to 0.1 second and the same tracks, since such a name says no more than a number (the plan's question 1).
/// `path` is `extra_path`'s. `mine`: the looks this extra may have, of which a file needs only one: that of its new
/// file, and that with every track, from before copies were left out.
pub(crate) fn place_of(
    path: &dyn Fn(Option<u32>) -> NamedPath,
    named: bool,
    mine: &[Look],
    look: &dyn Fn(&NamedPath) -> Found,
) -> Place {
    let is_like = |mine: &Look, theirs: &Look| {
        let apart = (theirs.seconds - mine.seconds).abs();
        if named {
            apart <= f64::from(DURATION_MATCH_S)
        } else {
            apart <= SAME_LENGTH_S && theirs.tracks == mine.tracks
        }
    };
    for copy in std::iter::once(None).chain((2..=COPY_LABEL_MAX).map(Some)) {
        let place = path(copy);
        match look(&place) {
            Found::Nothing | Found::ThisExtra => return Place::Free(place),
            Found::Foreign(Some(theirs)) if mine.iter().any(|mine| is_like(mine, &theirs)) => {
                return Place::SameExtra(place);
            }
            Found::OtherOfThisJob | Found::Foreign(_) => {}
        }
    }
    Place::NoneFree
}

/// Whether the paths `a` and `b` are one on a share that ignores the case of letters, as a Windows share does for
/// every alphabet; `same_path` does so for the letters of ASCII alone, and what it calls the same is the same here.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    same_path(&a.to_lowercase(), &b.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::tests::plan_with_an_extra;
    use lazymkv_core::job::{State, Tool};
    use lazymkv_core::plan::tv::Episode;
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

    /// A look of `seconds` with one picture and `sounds` sound tracks.
    fn look(seconds: f64, sounds: usize) -> Look {
        let track = |says: [&str; 3]| (says[0].to_string(), says[1].to_string(), says[2].to_string());
        let mut tracks = vec![track(["video", "AVC", "und"])];
        tracks.extend((0..sounds).map(|_| track(["audio", "AC-3", "eng"])));
        Look { seconds, tracks }
    }

    /// `place_of` for an extra of 300 seconds with one sound track, at whose first names `found` stands, one after the
    /// other, and nothing at the later ones: the file name and whether it is free, or None when none is.
    fn placed(named: bool, found: Vec<Found>) -> Option<(String, bool)> {
        let found = std::cell::RefCell::new(found.into_iter());
        let path = |copy: Option<u32>| {
            let name = copy.map_or("Extra.mkv".to_string(), |n| format!("Extra ({n}).mkv"));
            NamedPath { root: "/library".to_string(), components: vec![name.clone()], path: format!("/library/{name}") }
        };
        let look_at = |_: &NamedPath| found.borrow_mut().next().unwrap_or(Found::Nothing);
        match place_of(&path, named, &[look(300.0, 1)], &look_at) {
            Place::Free(named) => Some((named.components.concat(), true)),
            Place::SameExtra(named) => Some((named.components.concat(), false)),
            Place::NoneFree => None,
        }
    }

    /// The names of an extra, and what stands at them (KP6-R9 and the plan's question 1).
    #[test]
    fn a_name_is_free_the_same_or_taken() {
        let free = |name: &str| Some((name.to_string(), true));
        let same = |name: &str| Some((name.to_string(), false));
        let theirs = |seconds: f64, sounds: usize| Found::Foreign(Some(look(seconds, sounds)));
        for named in [true, false] {
            assert_eq!(placed(named, vec![]), free("Extra.mkv"));
            assert_eq!(placed(named, vec![Found::ThisExtra]), free("Extra.mkv"));
            assert_eq!(placed(named, vec![Found::OtherOfThisJob]), free("Extra (2).mkv"));
            assert_eq!(placed(named, vec![Found::Foreign(None)]), free("Extra (2).mkv"));
            assert_eq!(placed(named, vec![Found::Foreign(None), Found::ThisExtra]), free("Extra (2).mkv"));
            let taken = |_| if named { theirs(100.0, 1) } else { Found::Foreign(None) };
            assert_eq!(placed(named, (0..COPY_LABEL_MAX).map(taken).collect()), None);
            assert_eq!(placed(named, (1..COPY_LABEL_MAX).map(taken).collect()), free("Extra (99).mkv"));
        }
        // With a name, the length alone says whether it is the same extra, whatever its tracks are.
        assert_eq!(placed(true, vec![theirs(302.1, 1)]), free("Extra (2).mkv"));
        assert_eq!(placed(true, vec![theirs(302.1, 1), theirs(298.0, 3)]), same("Extra (2).mkv"));
        assert_eq!(placed(true, vec![theirs(302.0, 1)]), same("Extra.mkv"));
        // Without one, a number is all that the name says.
        assert_eq!(placed(false, vec![theirs(300.5, 1)]), free("Extra (2).mkv"));
        assert_eq!(placed(false, vec![theirs(300.0, 2)]), free("Extra (2).mkv"));
        assert_eq!(placed(false, vec![theirs(300.05, 1)]), same("Extra.mkv"));
    }

    #[test]
    fn a_show_s_disc_has_its_number_or_the_signs_of_its_fingerprint() {
        let mut plan = plan_with_an_extra();
        assert_eq!(show_disc(&plan, "0123456789ABCDEF"), None, "a movie's");
        let episode = |season| PlannedRole::Episode(Episode { season, episodes: vec![1], name: None });
        plan.titles[0].role = episode(None);
        let mut second = plan.titles[0].clone();
        second.role = episode(Some(3));
        plan.titles.insert(1, second);
        plan.disc_number = None;
        let disc = |season, disc: &str| Some(ShowDisc { season, disc: disc.to_string() });
        assert_eq!(show_disc(&plan, "ABCDEF0123456789"), disc(Some(3), "Disc abcdef01"));
        plan.disc_number = Some(2);
        assert_eq!(show_disc(&plan, "ABCDEF0123456789"), disc(Some(3), "Disc 2"));
        plan.titles.remove(1);
        assert_eq!(show_disc(&plan, "ABCDEF0123456789"), disc(None, "Disc 2"));
    }

    #[test]
    fn letters_of_another_case_are_the_same_name() {
        assert!(same_name("/library/Extra \u{c9}t\u{e9}.mkv", "\\library/EXTRA \u{e9}t\u{c9}.mkv"));
        assert!(same_name("//library/Extra \u{c9}.mkv", "/library//Extra \u{e9}.mkv/"), "all that same_path ignores");
        assert!(!same_name("/library/Extra.mkv", "/library/Extra (2).mkv"));
    }

    /// `filing.json` says of each title the file that this filing put into the library (KP6-R14).
    #[test]
    fn what_was_filed_is_read_back() {
        let dir = std::env::temp_dir().join(format!("lazymkv-filing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let filed = FiledFile { path: "/library/Extra.mkv".to_string(), size: 16, mtime_unix: 0 };
        let filing = Filing::from([("t01-00901".to_string(), filed)]);
        let absent = read_filing(&dir);
        let written = write_filing(&dir, &filing);
        let read = read_filing(&dir);
        std::fs::write(dir.join(FILING_FILE), "{").unwrap();
        let broken = read_filing(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((absent, written, read), (Ok(Filing::new()), Ok(()), Ok(filing)));
        assert!(broken.unwrap_err().starts_with(&dir.join(FILING_FILE).display().to_string()));
    }
}
