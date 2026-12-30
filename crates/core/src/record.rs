//! The engine's persisted records: state.json, transitions.jsonl and drives.json (design parts 7.3, 7.4; RP23).
//! Plain serde types with no I/O (RP19).

use std::collections::BTreeMap;

use serde::Serializer;

use crate::decision::FileDecision;
use crate::job::{Action, Event, State};
use crate::plan::Plan;
use crate::review::{Noted, ReviewReason};
use crate::verify::ReadError;

/// state.json's format (design part 7.4). Def: T6. Use: T21.
pub const JOB_FORMAT: &str = "lazymkv job v1";
/// drives.json's format (design part 7.4). Def: T6. Use: T21, T22.
pub const DRIVES_FORMAT: &str = "lazymkv drives v1";
/// A remembered decision's format (design part 7.4). Def: T6. Use: T21, T23.
pub const REMEMBERED_FORMAT: &str = "lazymkv remembered v1";
/// A season session file's format (phase 4 design part 7.3, T42-R10). Def: phase 4 pull request 2.
pub const SESSION_FORMAT: &str = "lazymkv session v1";
/// The job folder's `sessions.json` format (phase 4 design part 7.3, T42-R10). Def: phase 4 pull request 2.
pub const SESSIONS_FILE_FORMAT: &str = "lazymkv sessions v1";
/// folders.json's format: the library folder of each film and show that has been filed (LF-R12). Def: LF-T3.
pub const FOLDERS_FORMAT: &str = "lazymkv folders v1";

/// Ok when `document["format"]` is `expected` or a minor version of it (`<name> v<major>[.<minor>]`, same name and
/// major); Err naming both strings otherwise (design part 7.4: refused, reported, never overwritten). Def: T6. Use: T21.
pub fn check_format(document: &serde_json::Value, expected: &str) -> Result<(), String> {
    let Some(found) = document.get("format").and_then(serde_json::Value::as_str) else {
        return Err(format!("format is missing; expected \"{expected}\""));
    };
    let refused = || Err(format!("format \"{found}\" is not \"{expected}\" or a minor version of it"));
    let Some((name, major)) = expected.rsplit_once(" v") else {
        return if found == expected { Ok(()) } else { refused() };
    };
    let Some(version) = found.strip_prefix(name).and_then(|rest| rest.strip_prefix(" v")) else {
        return refused();
    };
    let same_major = version == major;
    let minor_of_it = version
        .strip_prefix(major)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|minor| !minor.is_empty() && minor.bytes().all(|b| b.is_ascii_digit()));
    if same_major || minor_of_it {
        Ok(())
    } else {
        refused()
    }
}

/// Whether `id` is shaped like a job ID (K3; design part 5.9): 32 lower-case hexadecimal digits, a dash, and a decimal
/// number of 1 or more without a leading zero. A pass leaves any other name alone. Def: T4-11. Use: T4-11.
pub fn job_id_shaped(id: &str) -> bool {
    let Some((fingerprint, number)) = id.split_once('-') else {
        return false;
    };
    fingerprint.len() == 32
        && fingerprint.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        && !number.is_empty()
        && number.bytes().all(|byte| byte.is_ascii_digit())
        && !number.starts_with('0')
}

/// The state of a job's copy to `<tuning_root>\dataset\<job id>\` (design parts 7.3, 7.5; call 10; T5-R14): pending
/// from the unit's DecisionDone of a job whose own settings keep tuning evidence until every file has landed, then
/// done; or dropped, when the job was discarded while its copy was pending (phase 3 design, part 6.8). Def: T5-19,
/// `Dropped` P3-T10. Use: T5-19, T5-22, P3-T15, P3-T16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TuningCopy {
    /// Owed and not yet landed; holds the job's staging data from the cleanup (C2).
    Pending,
    /// Every file landed, the level folders' `audio-proxy.json` last.
    Done,
    /// The job was discarded while the copy was pending (phase 3 design, part 6.8): the copy is not tried again and
    /// holds nothing from the cleanup. Serialised `dropped`. Def: P3-T10. Use: P3-T15, P3-T16.
    Dropped,
}

/// state.json (design part 7.3; S1). No deny_unknown_fields, so a minor version's added key reads.
/// `titles` serialise in key order and `notes` by note (RP23). Field order is the file's key order. `tuning_copy` is
/// skipped when None (T5-R14), and so is `rip_deleted_unix` (T35-R24).
/// Def: T6. Use: T7, T21, T22, T25.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct JobRecord {
    /// `lazymkv job v1` (design part 7.4).
    pub format: String,
    /// The job's ID (K3: lower case).
    pub id: String,
    /// The disc's fingerprint.
    pub fingerprint: String,
    /// The disc's Disc ID, once known.
    pub disc_id: Option<String>,
    /// The drive's ID the job runs on.
    pub drive: String,
    /// When the job was created, in Unix seconds.
    pub created_unix: u64,
    /// When the record was last written, in Unix seconds.
    pub updated_unix: u64,
    /// The job's state.
    pub state: State,
    /// The message of the state, when it has one.
    pub message: Option<String>,
    /// Whether Rip again was armed.
    pub rip_again: bool,
    /// The profile file the job rips with.
    pub profile: String,
    /// The plan, once planned.
    pub plan: Option<Plan>,
    /// The planned titles' progress, serialised in key order.
    #[serde(serialize_with = "sorted_titles")]
    pub titles: Vec<TitleRecord>,
    /// When the job was filed, in Unix seconds.
    pub filed_unix: Option<u64>,
    /// The collisions found at filing.
    pub collisions: Vec<String>,
    /// The job's notes, serialised sorted by note.
    #[serde(serialize_with = "sorted_notes")]
    pub notes: Vec<Noted>,
    /// The job's dataset copy (call 10, C2; T5-R14); absent when no copy is owed, so a record written before the key
    /// existed reads and writes byte-identical (design part 7.4). The cleanup and the relay read it, never the note.
    /// Def: T5-19. Use: T5-19, T5-22.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tuning_copy: Option<TuningCopy>,
    /// The second the job's rip was given up to make room for another job (design part 9.5; T35-R24). Absent when the
    /// rip was never deleted early, so a record written before the key existed reads and writes byte-identical.
    /// Def: T35-4. Use: T35-13.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rip_deleted_unix: Option<u64>,
    /// How many of the job's whole-disc copies failed on a read error (phase 3 PR 6, T36-R11). The second one falls
    /// back to direct mode. Absent when 0, so a record written before the key existed reads and writes
    /// byte-identical.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub copy_read_failures: u32,
    /// How many titles became done since the disc last went in (PU5-R4, PU5-R5): it goes up when a title is done, not
    /// when its rip succeeds. More than 0 gives an unread title its second try. Absent when 0, so a record written
    /// before the key existed reads and writes byte-identical. Def: PU5-T2. Use: `unread::next_title`, PU5-T5.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub titles_read: u32,
    /// Whether a title of the job could not be read at some time (PU5-R10): set at the first read failure and never
    /// cleared, also when the count starts again, so that a drive trouble in Ripping keeps the job one that its disc
    /// resumes. Absent when false, so a record written before the key existed reads and writes byte-identical.
    /// Def: PU5-T2. Use: `unread::start_count_again`, PU5-T5.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

/// `titles` sorted by key (RP23), so that every writer's output is in the sorted form.
pub(crate) fn sorted_titles<S: Serializer>(titles: &[TitleRecord], serializer: S) -> Result<S::Ok, S::Error> {
    let mut sorted: Vec<&TitleRecord> = titles.iter().collect();
    sorted.sort_by(|a, b| a.key.cmp(&b.key));
    serializer.collect_seq(sorted)
}

/// `notes` sorted by `(note, stream, detail)`, `Note`'s own order first (RP23), so that every writer's output is in the
/// sorted form.
pub(crate) fn sorted_notes<S: Serializer>(notes: &[Noted], serializer: S) -> Result<S::Ok, S::Error> {
    let mut sorted: Vec<&Noted> = notes.iter().collect();
    sorted.sort_by(|a, b| (a.note, a.stream, &a.detail).cmp(&(b.note, b.stream, &b.detail)));
    serializer.collect_seq(sorted)
}

/// One planned title's progress in state.json (design part 7.3). Def: T6. Use: T23, T24.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TitleRecord {
    /// The plan's title key.
    pub key: String,
    /// The scan's title number.
    pub scan_title: u32,
    /// The ripped file's index, once ripped.
    pub rip_index: Option<u32>,
    /// How many times the title was ripped.
    pub attempts: u32,
    /// Whether the ripped file passed verification.
    pub verified: bool,
    /// How many times the rip's verification failed (spec 6.2 step 7): a first failure re-rips the title, a second goes
    /// on with verify_failed. Kept in state.json so that a restart or a Retry keeps the count (design part 7.3; review
    /// round 1, V12 and RR1-13). A record written before the key existed reads as 0. Def: PR #6 review (V12). Use:
    /// phase 2.
    #[serde(default)]
    pub verify_failures: u32,
    /// The rip log's read errors.
    pub read_errors: Vec<ReadError>,
    /// The review reasons the rip's verification added.
    pub rip_reviews: Vec<ReviewReason>,
    /// The title's file-phase decision, once decided.
    pub decision: Option<FileDecision>,
    /// The filed file, once filed.
    pub filed: Option<FiledFile>,
    /// The file the job last put in the library for this title: its path, size and modification time (ruling T33-R4).
    /// File writes it beside `filed`. VerifyFile replaces `filed` with the partial file's size and leaves this key.
    /// "The job's own file" is a file at this path with this size and time. A record written before the key existed
    /// reads as None and writes back unchanged. Def: T33-8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_library: Option<FiledFile>,
    /// When the title's last rip started, in Unix milliseconds: RipTitle posts it before `makemkvcon` runs, and
    /// VerifyFile writes rip-summary.json's `started` from it, so the start lives in state.json, not in memory (R23.4,
    /// R23.7; Ruling W16). A record written before the key existed reads as None and writes back unchanged (design
    /// part 7.4). Def: T3-9. Use: T3-9.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rip_started_ms: Option<u64>,
    /// The title's number in the copy's scan, which can differ from `scan_title` (phase 3 PR 6, T36-R11). Absent
    /// when the title has none, so an older record reads and writes byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_index: Option<u32>,
    /// How many of the title's rips ended on read errors since the disc last went in (PU5-R4, PU5-R5). Absent when 0,
    /// so a record written before the key existed reads and writes byte-identical. Def: PU5-T2. Use:
    /// `unread::next_title`, PU5-T5.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub read_failures: u32,
    /// Why this extra has no rip, such as "it could not be read" (the what-to-keep design, part 9.5): nothing about an
    /// extra holds the movie, so what fails on one leaves it out. None for every other title. Absent when None, so a
    /// record written before the key existed reads and writes byte-identical. Def: what-to-keep plan 6, T5. Use:
    /// `unread::is_done`, `progress::overall`, the engine's steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<String>,
}

/// A filed file's exact path, size and modification time (design part 7.3). Def: T6. Use: T24.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FiledFile {
    /// The file's exact path.
    pub path: String,
    /// The file's size in bytes.
    pub size: u64,
    /// The file's modification time, in Unix seconds.
    pub mtime_unix: u64,
}

/// One transitions.jsonl line (design part 7.3). Def: T6. Use: T21.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Transition {
    /// When the transition was taken, in Unix seconds.
    pub time_unix: u64,
    /// The event that caused it; None for a job's first line.
    pub event: Option<Event>,
    /// The state before; None for a job's first line.
    pub old: Option<State>,
    /// The state after.
    pub new: State,
    /// The actions the transition asked for.
    pub actions: Vec<Action>,
}

/// drives.json (design part 7.4, L1a; S3). No deny_unknown_fields, so a minor version's added key reads.
/// Def: T6. Use: T21, T22, T25.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DrivesFile {
    /// `lazymkv drives v1` (design part 7.4).
    pub format: String,
    /// Each drive's record, keyed by the drive's ID.
    pub drives: BTreeMap<String, DriveRecord>,
    /// The DriveIncapable failures seen so far.
    pub drive_incapable: Vec<DriveIncapableEntry>,
    /// The set of questions (`keep::SET`) whose news was last told by a notification; not written before the first.
    /// Def: what-to-keep plan 6, Task 8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told_questions: Option<u32>,
}

/// One drive's last disc and whether its arrival was handled (design part 7.4, L1a). Def: T6. Use: T22.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DriveRecord {
    /// The fingerprint of the drive's last disc.
    pub fingerprint: Option<String>,
    /// Whether that disc's arrival was handled.
    pub handled: bool,
}

/// One DriveIncapable failure (design part 7.4, spec 10.2). Def: T6. Use: phase 5.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DriveIncapableEntry {
    /// The drive's name without its serial (`drive_name_without_serial`).
    pub drive_name: String,
    /// The disc's format ("bluray", "dvd"), when known.
    pub format: Option<String>,
    /// The job that failed.
    pub job_id: String,
    /// When it failed, in Unix seconds.
    pub time_unix: u64,
    /// The failure's message.
    pub message: String,
}

/// A DRV line's field 4 cut at its last ASCII space (the serial dropped), the rest byte for byte; the whole field when
/// it has no space; "" when the line has no field 4 (spec 3, design part 7.4). Def: T6. Use: phase 5.
pub fn drive_name_without_serial(drv: &[String]) -> String {
    let Some(field) = drv.get(4) else {
        return String::new();
    };
    match field.rfind(' ') {
        Some(space) => field[..space].to_string(),
        None => field.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::{Action, Event, FailureClass, State};
    use crate::review::{Note, Noted};
    use serde_json::json;
    use std::collections::BTreeMap;

    fn id(n: u64) -> String {
        format!("{n:032x}-1")
    }

    #[test]
    fn job_id_shaped_takes_only_a_fingerprint_and_a_number() {
        assert!(job_id_shaped(&id(1)));
        assert!(job_id_shaped(&format!("{:032x}-12", 7)));
        for refused in [
            "..".to_string(),
            "abc-1".to_string(),
            // An upper-case hex digit is not a job ID (id(1) holds no hex letter, so it is upper-cased from 0xab).
            id(0xab).to_ascii_uppercase(),
            format!("{:032x}-0", 1),
            format!("{:032x}-01", 1),
            format!("{:032x}", 1),
            format!("{:031x}-1", 1),
        ] {
            assert!(!job_id_shaped(&refused), "{refused}");
        }
    }

    fn job() -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(),
            id: "abc-1".to_string(),
            fingerprint: "ABC".to_string(),
            disc_id: None,
            drive: "tok0".to_string(),
            created_unix: 1,
            updated_unix: 2,
            state: State::Detected,
            message: None,
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan: None,
            titles: vec![],
            filed_unix: None,
            collisions: vec![],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    fn title(key: &str) -> TitleRecord {
        TitleRecord {
            key: key.to_string(),
            scan_title: 0,
            rip_index: None,
            attempts: 1,
            verified: true,
            verify_failures: 0,
            read_errors: vec![],
            rip_reviews: vec![],
            decision: None,
            filed: None,
            in_library: None,
            rip_started_ms: None,
            copy_index: None,
            read_failures: 0,
            left_out: None,
        }
    }

    fn noted(note: Note) -> Noted {
        Noted { note, stream: None, detail: "d".to_string() }
    }

    #[test]
    fn a_job_record_round_trips_with_its_format_first() {
        let mut record = job();
        record.titles = vec![title("t00-00800")];
        record.titles[0].filed = Some(FiledFile { path: "/lib/a.mkv".to_string(), size: 16, mtime_unix: 8 });
        record.titles[0].verify_failures = 2;
        record.filed_unix = Some(9);
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.starts_with(r#"{"format":"lazymkv job v1","id":"abc-1","#), "{text}");
        assert!(text.contains(r#""verify_failures":2"#), "{text}");
        assert!(text.contains(r#""filed":{"path":"/lib/a.mkv","size":16,"mtime_unix":8}"#), "{text}");
        assert!(text.contains(r#""filed_unix":9"#), "{text}");
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(check_format(&value, JOB_FORMAT), Ok(()));
        assert_eq!(serde_json::from_value::<JobRecord>(value).unwrap(), record);
    }

    /// Review round 1, V12 (RR1-13): a title written before `verify_failures` existed reads as no failure, so the
    /// format stays `lazymkv job v1`.
    #[test]
    fn a_title_record_without_verify_failures_reads_as_zero() {
        let mut value = serde_json::to_value(title("t00-00800")).unwrap();
        value.as_object_mut().unwrap().remove("verify_failures");
        assert_eq!(serde_json::from_value::<TitleRecord>(value).unwrap(), title("t00-00800"));
    }

    /// Ruling W16 (design part 7.4): a title written before `rip_started_ms` existed reads as None and writes back
    /// byte for byte, so the format stays `lazymkv job v1`.
    #[test]
    fn a_title_record_without_rip_started_reads_and_writes_back_unchanged() {
        let text = serde_json::to_string(&title("t00-00800")).unwrap();
        assert!(!text.contains("rip_started_ms"), "{text}");
        let read: TitleRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(read.rip_started_ms, None);
        assert_eq!(serde_json::to_string(&read).unwrap(), text);
    }

    /// Ruling T33-R4: a title written before `in_library` existed reads as None and writes back byte for byte, so
    /// every stored state.json and golden file keeps its bytes.
    #[test]
    fn a_title_record_without_in_library_reads_and_writes_back_unchanged() {
        let text = serde_json::to_string(&title("t00-00800")).unwrap();
        assert!(!text.contains("in_library"), "{text}");
        let read: TitleRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(read.in_library, None);
        assert_eq!(serde_json::to_string(&read).unwrap(), text);
    }

    #[test]
    fn in_library_round_trips() {
        let mut record = title("t00-00800");
        record.in_library = Some(FiledFile { path: "/lib/a.mkv".to_string(), size: 16, mtime_unix: 8 });
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.contains(r#""in_library":{"path":"/lib/a.mkv","size":16,"mtime_unix":8}"#), "{text}");
        assert_eq!(serde_json::from_str::<TitleRecord>(&text).unwrap(), record);
    }

    /// The what-to-keep design, part 9.5: a title written before `left_out` existed reads as None and writes back byte
    /// for byte; a reason given is kept.
    #[test]
    fn a_title_record_without_left_out_reads_and_writes_back_unchanged() {
        let text = serde_json::to_string(&title("t00-00800")).unwrap();
        assert!(!text.contains("left_out"), "{text}");
        let mut read: TitleRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(read.left_out, None);
        assert_eq!(serde_json::to_string(&read).unwrap(), text);
        read.left_out = Some("it could not be read".to_string());
        let text = serde_json::to_string(&read).unwrap();
        assert!(text.ends_with(r#""left_out":"it could not be read"}"#), "{text}");
        assert_eq!(serde_json::from_str::<TitleRecord>(&text).unwrap(), read);
    }

    #[test]
    fn rip_started_ms_round_trips() {
        let mut record = title("t00-00800");
        record.rip_started_ms = Some(1_792_800_000_123);
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.contains(r#""rip_started_ms":1792800000123"#), "{text}");
        assert_eq!(serde_json::from_str::<TitleRecord>(&text).unwrap(), record);
    }

    #[test]
    fn a_record_with_no_format_is_refused() {
        let refused = r#"format is missing; expected "lazymkv job v1""#.to_string();
        assert_eq!(check_format(&json!({"id": "abc-1"}), JOB_FORMAT), Err(refused.clone()));
        assert_eq!(check_format(&json!({"format": 1}), JOB_FORMAT), Err(refused));
    }

    #[test]
    fn a_record_of_another_major_version_is_refused() {
        assert_eq!(
            check_format(&json!({"format": "lazymkv job v2"}), JOB_FORMAT),
            Err(r#"format "lazymkv job v2" is not "lazymkv job v1" or a minor version of it"#.to_string())
        );
        for found in ["lazymkv job v10", "lazymkv job v1.", "lazymkv job v1x", "lazymkv job v1.1.1", "lazymkv drives v1"] {
            assert!(check_format(&json!({ "format": found }), JOB_FORMAT).is_err(), "{found}");
        }
    }

    #[test]
    fn a_minor_version_is_accepted() {
        assert_eq!(check_format(&json!({"format": "lazymkv job v1.1"}), JOB_FORMAT), Ok(()));
        assert_eq!(check_format(&json!({"format": "lazymkv drives v1"}), DRIVES_FORMAT), Ok(()));
        assert_eq!(check_format(&json!({"format": "lazymkv remembered v1.12"}), REMEMBERED_FORMAT), Ok(()));
    }

    #[test]
    fn a_minor_versions_added_key_is_ignored_on_read() {
        let mut value = serde_json::to_value(job()).unwrap();
        value["added_in_v1_1"] = json!(true);
        assert_eq!(serde_json::from_value::<JobRecord>(value).unwrap(), job());
    }

    #[test]
    fn a_failed_state_keeps_its_class_and_from() {
        let mut record = job();
        record.state = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Scanned) };
        record.message = Some("needs whole-disc copy mode".to_string());
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.contains(r#""state":{"state":"Failed","class":"Unknown","from":{"state":"Scanned"}}"#), "{text}");
        assert_eq!(serde_json::from_str::<JobRecord>(&text).unwrap(), record);
    }

    #[test]
    fn the_first_transition_has_no_event_and_no_old_state() {
        let first = Transition { time_unix: 7, event: None, old: None, new: State::Detected, actions: vec![Action::Fingerprint] };
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            r#"{"time_unix":7,"event":null,"old":null,"new":{"state":"Detected"},"actions":[{"action":"Fingerprint"}]}"#
        );
        let second = Transition {
            time_unix: 8,
            event: Some(Event::FingerprintDone),
            old: Some(State::Detected),
            new: State::Fingerprinted,
            actions: vec![Action::RunScan],
        };
        let text = serde_json::to_string(&second).unwrap();
        assert_eq!(
            text,
            r#"{"time_unix":8,"event":{"event":"FingerprintDone"},"old":{"state":"Detected"},"new":{"state":"Fingerprinted"},"actions":[{"action":"RunScan"}]}"#
        );
        assert_eq!(serde_json::from_str::<Transition>(&text).unwrap(), second);
    }

    #[test]
    fn drives_are_keyed_by_drive_id() {
        let file = DrivesFile {
            format: DRIVES_FORMAT.to_string(),
            drives: BTreeMap::from([("D:".to_string(), DriveRecord { fingerprint: None, handled: false })]),
            drive_incapable: vec![],
            told_questions: None,
        };
        let text = serde_json::to_string(&file).unwrap();
        assert_eq!(
            text,
            r#"{"format":"lazymkv drives v1","drives":{"D:":{"fingerprint":null,"handled":false}},"drive_incapable":[]}"#
        );
        assert_eq!(serde_json::from_str::<DrivesFile>(&text).unwrap(), file);
        let told = DrivesFile { told_questions: Some(2), ..file };
        let text = serde_json::to_string(&told).unwrap();
        assert!(text.ends_with(r#","drive_incapable":[],"told_questions":2}"#), "{text}");
        assert_eq!(serde_json::from_str::<DrivesFile>(&text).unwrap(), told);
    }

    #[test]
    fn a_drive_incapable_entry_keeps_its_five_keys_in_order() {
        let entry = DriveIncapableEntry {
            drive_name: "BD-RE SYNTHETIC DRIVE 1.00".to_string(),
            format: Some("bluray".to_string()),
            job_id: "abc-1".to_string(),
            time_unix: 7,
            message: "m".to_string(),
        };
        assert_eq!(
            serde_json::to_string(&entry).unwrap(),
            r#"{"drive_name":"BD-RE SYNTHETIC DRIVE 1.00","format":"bluray","job_id":"abc-1","time_unix":7,"message":"m"}"#
        );
    }

    #[test]
    fn a_drive_name_drops_the_serial() {
        let drv = |name: &str| ["0", "2", "999", "12", name, "L", "D:"].map(String::from).to_vec();
        assert_eq!(drive_name_without_serial(&drv("BD-RE PIONEER BD-RW  BDR-XS07U 1.01 SERIAL")), "BD-RE PIONEER BD-RW  BDR-XS07U 1.01");
        assert_eq!(drive_name_without_serial(&drv("DRIVE")), "DRIVE");
        assert_eq!(drive_name_without_serial(&["0".to_string()]), "");
    }

    #[test]
    fn notes_serialise_sorted_by_note() {
        let mut record = job();
        record.notes = vec![noted(Note::LabelRuleUnavailable), noted(Note::TuningEvidencePending)];
        let text = serde_json::to_string(&record).unwrap();
        let tuning = text.find(r#""note":"tuning_evidence_pending""#).unwrap();
        let label = text.find(r#""note":"label_rule_unavailable""#).unwrap();
        assert!(tuning < label, "{text}");
    }

    #[test]
    fn titles_serialise_in_key_order() {
        let mut record = job();
        record.titles = vec![title("t01-00055"), title("t00-00800")];
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.find(r#""key":"t00-00800""#).unwrap() < text.find(r#""key":"t01-00055""#).unwrap(), "{text}");
    }
    /// Call 10, T5-R14 (design part 7.4): a record with no copy owed, every record written before this key existed
    /// included, reads and writes byte-identical, so the format stays `lazymkv job v1`.
    #[test]
    fn state_json_without_tuning_copy_reads_and_writes_byte_identical() {
        let text = serde_json::to_string_pretty(&job()).unwrap();
        assert!(!text.contains("tuning_copy"), "{text}");
        let read: JobRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(read.tuning_copy, None);
        assert_eq!(serde_json::to_string_pretty(&read).unwrap(), text);
    }

    #[test]
    fn tuning_copy_serialises_as_pending_done_and_dropped() {
        let mut record = job();
        let words = [(TuningCopy::Pending, "pending"), (TuningCopy::Done, "done"), (TuningCopy::Dropped, "dropped")];
        for (copy, word) in words {
            record.tuning_copy = Some(copy);
            let text = serde_json::to_string(&record).unwrap();
            assert!(text.ends_with(&format!(r#""notes":[],"tuning_copy":"{word}"}}"#)), "{text}");
            assert_eq!(serde_json::from_str::<JobRecord>(&text).unwrap(), record);
        }
        assert!(serde_json::from_str::<TuningCopy>(r#""Pending""#).is_err());
    }

    /// T36-R11: a record written before the copy keys existed reads and writes the same bytes.
    #[test]
    fn a_record_without_copy_keys_reads_and_writes_back_unchanged() {
        let mut record = job();
        record.titles = vec![title("t00-00800")];
        let text = serde_json::to_string_pretty(&record).unwrap();
        assert!(!text.contains("copy_read_failures") && !text.contains("copy_index"), "{text}");
        let read: JobRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(read.copy_read_failures, 0);
        assert_eq!(read.titles[0].copy_index, None);
        assert_eq!(serde_json::to_string_pretty(&read).unwrap(), text);
    }

    #[test]
    fn copy_keys_are_written_only_when_set() {
        let mut record = job();
        record.titles = vec![title("t00-00800")];
        record.copy_read_failures = 1;
        record.titles[0].copy_index = Some(4);
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.contains(r#""copy_read_failures":1"#), "{text}");
        assert!(text.contains(r#""copy_index":4"#), "{text}");
        assert_eq!(serde_json::from_str::<JobRecord>(&text).unwrap(), record);
    }

    /// PU5-R5, PU5-R10: a record written before the read counts and the mark existed reads as 0 and as no mark, and
    /// writes the same bytes.
    #[test]
    fn a_record_without_the_read_counts_reads_as_zero_and_writes_back_unchanged() {
        let mut record = job();
        record.titles = vec![title("t00-00800")];
        let text = serde_json::to_string_pretty(&record).unwrap();
        for key in ["read_failures", "titles_read", "unread"] {
            assert!(!text.contains(&format!("\"{key}\"")), "{text}");
        }
        let read: JobRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(read.titles_read, 0);
        assert!(!read.unread);
        assert_eq!(read.titles[0].read_failures, 0);
        assert_eq!(serde_json::to_string_pretty(&read).unwrap(), text);
    }

    #[test]
    fn the_read_counts_and_the_mark_are_written_only_when_set() {
        let mut record = job();
        record.titles = vec![title("t00-00800")];
        record.titles[0].read_failures = 2;
        record.titles_read = 1;
        record.unread = true;
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.contains(r#""read_failures":2"#), "{text}");
        assert!(text.ends_with(r#""notes":[],"titles_read":1,"unread":true}"#), "{text}");
        assert_eq!(serde_json::from_str::<JobRecord>(&text).unwrap(), record);
    }

    /// T35-R24 (design part 9.5): a record whose rip was never deleted early, every record written before this key
    /// existed included, reads and writes the same bytes. Set, the key is written after `tuning_copy` and reads back.
    #[test]
    fn a_record_without_rip_deleted_unix_reads_and_writes_as_before() {
        let text = serde_json::to_string_pretty(&job()).unwrap();
        assert!(!text.contains("rip_deleted_unix"), "{text}");
        let read: JobRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(read.rip_deleted_unix, None);
        assert_eq!(serde_json::to_string_pretty(&read).unwrap(), text);
        let mut record = job();
        record.tuning_copy = Some(TuningCopy::Done);
        record.rip_deleted_unix = Some(1_800_000_000);
        let text = serde_json::to_string(&record).unwrap();
        assert!(text.ends_with(r#""tuning_copy":"done","rip_deleted_unix":1800000000}"#), "{text}");
        assert_eq!(serde_json::from_str::<JobRecord>(&text).unwrap(), record);
    }
}
