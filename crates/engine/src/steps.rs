//! The real step runner on the tools (design parts 5.2, 5.4 to 5.8, 6.4, 6.5): the disc phase (the job profile and its
//! 1009 fallback, the drive listing before every `makemkvcon` call, the scan with its one retry past its limit, the
//! plan, the rip check, the rip with the index guard, the rip's verification and the eject) and the file phase (the
//! probe, the decision rendered through `lazymkv-dev`'s `decide_doc`, the remux check, the remux into the library
//! root's partial folder, the partial file's verification and the rename, which replaces a file only when it is the
//! job's own (T33-R5)). Every run is recorded capture-style in the job folder, with a `run` and an `ended` line in
//! job.log (design part 7.2). A step never posts to the Outbox once its CancelToken is raised (R22.11). The end of
//! File is the one exception: once the film is filed, what becomes of its extras is posted all the same
//! (`post_for_extra`, KP6-R7).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::ops::ControlFlow;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lazymkv_clients::{run_round, HttpTransport, LookupBook, LookupState, PendingReason};
use lazymkv_core::audio::pass::track_hashes;
use lazymkv_core::audio::rule::RULE_VERSION;
use lazymkv_core::decision::{
    filed_role, remember, same_path_reviews, Disposition, FileDecision, Made, COPY_LABEL_MAX, KEEP_BOTH_COPY,
};
use lazymkv_core::disc::{disc, equal_titles, match_in_copy, same_scan_title, Disc, StreamKind, Title, TitleSource};
use lazymkv_core::folders::{FolderAnswer, FolderHow, WorkFolder};
use lazymkv_core::ipc::{job_summary, OutputStream, CANCELLED, MAKEMKV_STAYS, SHARE_HOLDS_A_FILE};
use lazymkv_core::job::{decision_done, Action, Event, Failure, FailureClass, OutputCause, State, Tool};
use lazymkv_core::keep::repeats::{self, Choice, Copies, Rip, Sums};
use lazymkv_core::keep::{menu_languages, Answers, Pass, PassesFile, PASSES_FILE};
use lazymkv_core::lang::Wanted;
use lazymkv_core::lookup::tmdb::TmdbKind;
use lazymkv_core::menu::{identity, DiscId, Identity};
use lazymkv_core::naming::{extra_name, extra_path, extra_title, NamedPath};
use lazymkv_core::pace::{PaceKind, Work};
use lazymkv_core::plan::extras::ExtraKind;
use lazymkv_core::plan::movie::LibraryFacts;
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::plan::{
    fallen_back, offering, plan, Kind, Mode, Plan, PlanInputs, PlannedRole, PlannedTitle, MADE_AGAIN,
};
use lazymkv_core::profile::{
    make_job_profile, ProfileError, ALL_TRACKS_SELECTION, FALLBACK_PROFILE_FILE, FALLBACK_SELECTION, JOB_PROFILE_FILE,
};
use lazymkv_core::reconcile::RIP_LOG_NAMES;
use lazymkv_core::record::{FiledFile, JobRecord, TitleRecord, SESSIONS_FILE_FORMAT};
use lazymkv_core::recording::files::{FfprobeStreams, FileHeader, Selection};
use lazymkv_core::recording::header::{file_header, header_in, HEADER, OLD_HEADER};
use lazymkv_core::remembered::{Collision, CollisionAnswer, Remembered};
use lazymkv_core::review::{sorted_unique, Note, Noted, ReviewReason};
use lazymkv_core::review_doc::{not_copied, FOLDER_ID};
use lazymkv_core::review_tv::keeps_extras;
use lazymkv_core::robot::lines::{Call, LineReader, RunSummary};
use lazymkv_core::robot::{parse, Scan};
use lazymkv_core::settings::{configured_root, path_inside, same_path, version_triple};
use lazymkv_core::subtitle::text::READING;
use lazymkv_core::toolver;
use lazymkv_core::tracks::layout::{keep_all, Layout};
use lazymkv_core::tracks::subtitle::step10_runs;
use lazymkv_core::unread::{is_done, next_title, uncopied_text, unfinished_text, unread_text};
use lazymkv_core::ustar::{ustar_entry, DEFAULT_PROFILE_NAME};
use lazymkv_core::verify::{
    failure_reviews, removed_scan_streams, rip_title, selected_streams, verify_final, verify_rip, VerifyReport,
};
use lazymkv_dev::cmd::decide::{
    decide_doc, read_work_folder, replay_answers, DecideDoc, DecideInputs, DecisionEntry, EngineDecideDoc,
};
use lazymkv_dev::cmd::passes::{nothing_due, title_passes};
use lazymkv_dev::cmd::plan::replay_overrides;
use lazymkv_dev::evidence::{resolve_recording, Ctx};
use lazymkv_dev::pyjson::{dumps, Style};
use lazymkv_platform::{
    did_not_answer, rename_no_replace, rename_replacing, within, write_atomic, Ejector, Host, Platform, ProcessGuard,
    Reach, SecretStore, ShareConnector, SHARE_CALL_LIMIT,
};
use lazymkv_tools::makemkv::{
    makemkv_runs, refused, Kill, EXIT_WAIT_PASSED, LISTING_PAST_LIMIT, LISTING_SILENT, SCAN_PAST_LIMIT, SCAN_SILENT,
};
use lazymkv_tools::{
    backup_args, copy, copy_counts, copy_final, count_differences, cut_short, drive_list_args, ffprobe, final_args,
    find_tool, has_makemkv_numbers, list_drives, met_a_hole, miscounted, pass_ceiling, picture_seconds, piece_args,
    piece_differences, pieces, probe, probe_args, read_piece, rip, rip_args, run_ffmpeg, save_debug_log, scan,
    scan_args, snapshot, track_hash_args, track_pairs, with_suffix, CancelToken, CopyCounts, CopyOutcome, HeaderError,
    Limits, MakemkvFlags, Piece, PieceListing, RipOutcome, RipWatch, RunResult, ScanOutcome, Side, Source,
    StagingHealth, Struggle, ToolCtx, TrackPair, HOLE,
};
use serde_json::{json, Value};

use crate::arrival::{chain_inputs, round_inputs};
use crate::emptying::{delete_folder, empty_folder, Undeleted};
use crate::extras::{
    leave_out, left_out_by, left_out_line, open_extras, place_of, read_filing, same_name, show_disc, write_filing,
    Filing, Found, Look as FileLook, Place, FILING_FILE, NO_ROOM, STOPPED,
};
use crate::file_phase::{
    engine_decide_inputs, is_free, is_own, job_menu, job_passes, job_work, library_facts, library_unread, lookup_word,
    move_aside, own_files, partial_path, place_with, planned_again, put_back_landing, put_back_with, read_back_inputs,
    refetch_stale, refreshed_plan, remove_emptied, replaced_dir, replay_options, settle_earlier,
    settle_unless_filed_there, settle_unwanted, staged_text, Earlier, NotPlaced, OwedCheck, Placed, Refetched, RenameFn,
};
use crate::folders::{in_one_folder, is_there, look, note_filing, Ask, Look, FOLDER_COPY};
use crate::look::LOOK_EVERY;
use crate::menu_keep::{apply_note, hand_over, keep_for_job, NoteChange};
use crate::menu_map::{after_an_answer, disc_id_of, has_mark, made_a_map, make_for_job, AgentSeam, MapNotes, MapWanted};
use crate::owner::{action_tag, panic_text, JobContext, Outbox, StepResult, StepRunner};
use crate::pace::opening_ms;
use crate::passes::{self, Runs};
use crate::restart::READ_BACK_LINE;
use crate::review_build::file_there;
use crate::review_store::{self, ReviewFile, Reviewed};
use crate::room::{with_room, RoomDesk};
use crate::selftest::{below_its_minimum, tool_version, version_args, JudgedTools, MakeMkv, VersionRun};
use crate::space::{
    extra_check, extract_check, library_root, make_root, planned_check, planned_remux_promise, refine_remux_promise,
    staged_bytes, staged_remux_check, unreachable, volume_of, PromisedStep, Promises, SpaceCheck,
};
use crate::staged::{
    clear_incomplete, copy_checked, evidence_file, staged_state, tuning_dir, unit_outputs_left, work_dir, Staged,
    UnitError, CLEARED_INCOMPLETE, CLEARED_STOPPED, WORK,
};
use crate::step10;
use crate::step10::{read_streams, stream_cap, TitleRead, EVIDENCE_OUTPUT, OCR_MISSING};
use crate::step10a::{has_audio, probed, run_pass, PassEnd, PassInputs, NO_AUDIO, WORK_KIND};
use crate::store::{remembered_file, Store, StoredFolder};
use crate::EngineConfig;

/// What job.log says before each problem line of a job's menu map that does not read (`Step::read_job_menu`).
const MENU_MAP_NOT_USED_LINE: &str = "menu map: not used: ";

/// The detail of the job's `menu_map_not_used` note: its menu map does not read.
const MENU_MAP_NOT_READ: &str = "the job's menu map does not read";

/// The detail of the job's `menu_map_not_used` note, and of its job.log line after `menu map: not used: `: its menu
/// map names another disc (SC-8).
const MENU_MAP_OTHER_DISC: &str = "the job's menu map is for another disc";

/// The detail of the job's `menu_map_not_used` note, and of its job.log line after `menu map: not used: `: the job
/// has no disc ID, so its menu map cannot act (SC-8).
const MENU_MAP_NO_DISC_ID: &str = "the job has no disc ID, so its menu map cannot act";

/// The head of each job.log line about the library folder of the job's film or show.
const LIBRARY_FOLDER: &str = "library folder: ";

/// The end of such a line, after the name of a folder that was picked and is gone.
const IS_GONE: &str = " is not there any more";

/// Ruling R23.6: a failed rip's staging is out of space below 1 MiB free, because design part 5.6 gives no number.
const OUT_OF_SPACE: u64 = 1_048_576;

/// Decide's failure for a plan that wants no title (T34-R8 refuses such answers, so only a hand-made review.json
/// reaches it). Def: phase 3 pull request 4, Task 7.
const NOTHING_WANTED: &str = "no title of this job is wanted";

/// Sentence 22, after `<key>: ` in job.log, for a title the plan does not want (T34-R5). Def: phase 3 pull request 4,
/// Task 7.
const NOT_WANTED_LINE: &str = "not wanted; nothing is filed for it and its rip is kept";

/// The line after `<key>: ` in job.log, in place of `NOT_WANTED_LINE`, for a title the plan does not want that was
/// never extracted, so no rip of it exists (OR-11 of 2026-12-14, on AC-9 of phase 3's acceptance). Only a title of a
/// whole-disc copy reaches Decide with none: a direct rip rips every title first. Def: OR-11.
const NEVER_EXTRACTED_LINE: &str = "not wanted; nothing is filed for it and it was never extracted from the copy";

/// The head of sentence 23, after `<key>: ` in job.log, for a title whose filed file File settles because the plan
/// no longer wants it (T34-R15). Def: phase 3 pull request 4, Task 8.
const NO_LONGER_WANTED: &str = "the title is no longer wanted";

/// The same head for an extra whose earlier file File settles because another file in the library is that extra.
const HELD_ALREADY: &str = "the library holds it already";

/// Why an extra is left out when each of its names is taken. Its earlier file stays (KP6-E14).
const NONE_FREE: &str = "every name for it is taken";

/// Why an extra is left out when each name that was free had a file once the extra was ready, `PLACE_TRIES` times.
const ALL_TAKEN: &str = "every name for it was taken";

/// How many names an extra is given in one filing.
const PLACE_TRIES: usize = 3;

/// `ffprobe`'s header of a title's partial file, in the title's folder of the job folder.
const PARTIAL_HEADER: &str = "partial-header.json";

/// What `check_copy` compared of a title and what it found, in the title's folder.
const COPY_CHECK: &str = "copy-check.json";

/// How the names of the listings of `check_copy` begin, in the title's folder: `piece-1-rip`, `piece-1-file`.
const PIECE: &str = "piece-";

/// What a title's copy printed, in the title's folder. FFmpeg's report of the copy is in its `.stderr`.
const REMUX_OUT: &str = "remux-ffmpeg.txt";

/// `ffprobe`'s header of the last file that was found at a path an extra could take, in the extra's folder.
const FOUND_HEADER: &str = "found-header.json";

/// The checksum of each track of an extra's rip, in the title's folder (`Step::extra_sums`).
const EXTRA_HASHES: &str = "extra-streamhash.txt";

/// Why the filed file of a title no longer wanted is left when the record has no `in_library` for it, which a record
/// written before that key existed lacks (the whole-branch review's B4).
const FILED_BEFORE: &str = "it was filed by an earlier version, whose record cannot show it is still the job's own";

/// The job.log line for the title `key` whose recorded library file `path` is the final path of the wanted title
/// `other` in this run, so nothing is deleted there (T34-R15). Def: phase 3 pull request 4, Task 8.
fn filed_there_line(key: &str, path: &str, other: &str) -> String {
    format!("{key}: its earlier path {path} now holds title {other}'s file, so nothing is deleted")
}

/// The class of every failure the engine finds itself (design part 5.2).
const UNKNOWN: Failure = Failure { class: FailureClass::Unknown, output: None };

/// Locks `mutex`, ignoring a poison a panicked thread left.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A step's result: Err is an early end, carrying the result as Ok does.
type Outcome = Result<StepResult, StepResult>;

/// A result feeding `event`, with no message.
fn event(event: Event) -> StepResult {
    StepResult { event: Some(event), message: None }
}

/// A result feeding `event` with `message`.
fn with(event: Event, message: impl Into<String>) -> StepResult {
    StepResult { event: Some(event), message: Some(message.into()) }
}

/// A result feeding `failed(Unknown)` with `message`.
fn unknown(failed: fn(Failure) -> Event, message: impl Into<String>) -> StepResult {
    with(failed(UNKNOWN), message)
}

/// The class of a step's tool or file error while a root the step uses does not answer (T35-R14): the job waits in
/// AwaitingShare. Def: T35-10.
const SHARE_LOST: Failure = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };

/// Sentence 13: `<root> does not answer (<why>)`, added after `; ` to the sentence of a step that failed while that
/// root was down (T35-R14). Def: T35-10. Use: T35-10.
fn root_unanswered(root: &str, why: &str) -> String {
    format!("{root} does not answer ({why})")
}

/// A step's tool or file error `message` classed by the share check (T35-R14): `lost` is asked after the failure, and
/// a root's sentence 13 from it gives `failed` of Output with ShareUnreachable and `<message>; <sentence 13>`;
/// otherwise `failed(Unknown)` with `message` unchanged. A cancel's message is never classed and asks no share.
/// Def: T35-10. Use: T35-10.
fn share_checked(
    failed: fn(Failure) -> Event,
    message: String,
    lost: impl FnOnce() -> Option<String>,
) -> StepResult {
    if message == CANCELLED {
        return unknown(failed, message);
    }
    match lost() {
        Some(lost) => with(failed(SHARE_LOST), format!("{message}; {lost}")),
        None => unknown(failed, message),
    }
}

/// Whether a scan's failure is a kill that takes the scan's one retry: past `scan_timeout_min` (RP-5) or silent for
/// `stall_timeout_s` (T35-R9). Def: T35-9. Use: T35-9.
fn killed_scan(message: &str) -> bool {
    message == SCAN_PAST_LIMIT || message == SCAN_SILENT
}

/// The head of every sentence about a library share that does not answer: `the library share holding <root> does not
/// answer (<why>)` (design part 6.1; review round 1's V7, the round of pull request 2). Each site adds its own tail.
/// Def: PR #14 review round 1 (R52). Use: decide, remux, file, delete_partial_file, `folders::look`.
pub(crate) fn library_unanswered(root: &str, why: &str) -> String {
    format!("the library share holding {root} does not answer ({why})")
}

/// The progress callback of a run that reports none to the owner.
fn no_progress(_: f64) {}

/// A result with no event and `message`.
fn none(message: impl Into<String>) -> StepResult {
    StepResult { event: None, message: Some(message.into()) }
}

/// The result of a step whose CancelToken was raised: no event, and nothing posted (R22.11).
fn cancelled() -> StepResult {
    none(CANCELLED)
}

/// The record of the planned title `planned` before anything was done to it. Def: T23; a function since T36-7. Use:
/// `Step::plan`, `Step::copy_disc`.
fn new_title(planned: &PlannedTitle) -> TitleRecord {
    TitleRecord {
        key: planned.key.clone(),
        scan_title: planned.title,
        rip_index: None,
        attempts: 0,
        verified: false,
        verify_failures: 0,
        read_errors: Vec::new(),
        rip_reviews: Vec::new(),
        decision: None,
        filed: None,
        in_library: None,
        rip_started_ms: None,
        copy_index: None,
        read_failures: 0,
        left_out: None,
    }
}

/// The copy's output in the job folder, `backup.txt` (T36-R11). Def: T36-7. Use: T36-7, T36-8.
pub(crate) const COPY_OUTPUT: &str = "backup.txt";

/// The stored sessions of the plan's show in the job folder, `sessions.json`, which the Plan step writes and a replay
/// reads as `--sessions` (T42-R10, T42-R20). Def: phase 4 pull request 2, Task 7. Use: `file_phase::replay_options`.
pub(crate) const SESSIONS_COPY: &str = "sessions.json";

/// The copy's scan in the job folder, `copy-scan.txt`, which the extraction reads (T36-E10). Def: T36-7. Use: T36-7,
/// T36-10.
pub(crate) const COPY_SCAN: &str = "copy-scan.txt";

/// The stem of a second scan of the copy, after an extraction's index mismatch: `copy-rescan-<n>.txt` in the job
/// folder, n from 2 (T36-E25). Def: the final fix wave.
const COPY_RESCAN: &str = "copy-rescan";

/// Replaces the job folder's `copy-scan.txt` with the scan `name` of the same folder, read as a scan already
/// (T36-E25): copied beside it, then renamed over it, so `copy-scan.txt` is never left partly written. Err names
/// the file and the error. Def: the final fix wave.
fn replace_copy_scan(job_dir: &Path, name: &str) -> Result<(), String> {
    let target = job_dir.join(COPY_SCAN);
    let staged = job_dir.join(format!("{COPY_SCAN}.new"));
    fs::copy(job_dir.join(name), &staged).map_err(|error| shown(&staged, error))?;
    fs::rename(&staged, &target).map_err(|error| shown(&target, error))
}

/// T36-R12 and T36-E9 in one place: the copy's number of the title `number` of the disc's scan `typed`, matched in
/// the copy's scan `copied` by `match_in_copy` with the `MSG:3309` pairs of both scans (`scan` and `copy_scan`). None
/// when the disc's scan has no such title, or the copy's scan matches it not once. Def: the final fix wave. Use:
/// CopyDisc, `match_again`.
fn copy_matches<'a>(
    scan: &Scan,
    typed: &'a Disc,
    copy_scan: &Scan,
    copied: &'a Disc,
) -> impl Fn(u32) -> Option<u32> + 'a {
    let mut equal = equal_titles(scan);
    equal.extend(equal_titles(copy_scan));
    move |number| typed.titles.get(&number).and_then(|title| match_in_copy(title, copied, &equal))
}

/// Posts a second match's `indexes`, each a title key and its new number in the copy's scan, to `titles` (T36-E25).
/// Only a title not yet extracted (no `rip_index`) takes its new number, and the title `extracting`, whose folder was
/// emptied for the run that found it moved, even when an earlier extraction of it did not verify. Any other title
/// that was extracted keeps its `copy_index`, so its file is still found under `extract` (`staged_dir`). A title
/// `indexes` does not name is left alone. Def: the final fix wave.
fn rematch(titles: &mut [TitleRecord], indexes: &[(String, Option<u32>)], extracting: &str) {
    let open = |title: &&mut TitleRecord| title.rip_index.is_none() || title.key == extracting;
    for title in titles.iter_mut().filter(open) {
        if let Some((_, index)) = indexes.iter().find(|(key, _)| *key == title.key) {
            title.copy_index = *index;
        }
    }
}

/// The folder of the job `id`'s whole-disc copy: `<staging>/<id>/backup` (spec 6.3). Def: T36-7. Use: T36-7, T36-8,
/// T36-10.
pub(crate) fn copy_dir(staging: &str, id: &str) -> PathBuf {
    Path::new(staging).join(id).join("backup")
}

/// Where the title `title` of the job `id` is staged (T36-R18): `<staging>/<id>/extract/<key>` when the plan is in
/// copy mode and the title has a number in the copy's scan (`copy_index`), else `<staging>/<id>/rip/<key>`, so a job
/// that fell back to direct mode rips under `rip` as any direct job. Every reader of a title's staged file uses it.
/// Def: T36-10.
pub(crate) fn staged_dir(staging: &str, id: &str, plan: &Plan, title: &TitleRecord) -> PathBuf {
    let folder = match (plan.mode, title.copy_index) {
        (Mode::Copy, Some(_)) => "extract",
        _ => "rip",
    };
    Path::new(staging).join(id).join(folder).join(&title.key)
}

/// `staged_dir` for a record that may have no plan: with none, the title is under `rip`. Def: T36-10.
pub(crate) fn staged_dir_of(staging: &str, id: &str, plan: Option<&Plan>, title: &TitleRecord) -> PathBuf {
    match plan {
        Some(plan) => staged_dir(staging, id, plan, title),
        None => Path::new(staging).join(id).join("rip").join(&title.key),
    }
}

/// The titles of `plan` whose staged file the passes read (T36-R29): in copy mode the main titles only, since a title
/// that is not wanted was never extracted; in direct mode every title but the extras, a title that is not wanted among
/// them, whose rip is kept (T34-R5). No pass runs for an extra (the what-to-keep design, part 9.5). Def: T36-10.
pub(crate) fn staged_titles(plan: &Plan) -> impl Iterator<Item = &PlannedTitle> {
    let copy = plan.mode == Mode::Copy;
    let main = plan.titles.iter().filter(|title| !title.role.is_extra());
    main.filter(move |title| !copy || title.role != PlannedRole::NotWanted)
}

/// What one run of Decide finds of the job's menu map, over all its titles.
struct MenuFound {
    /// The change of the note `menu_map_not_used`, from the map that Decide used. Leave where the job has none.
    not_used: NoteChange,
    /// Whether a map is due for a title now, in a job that has none. Known only after an answer in review.
    is_due: Option<bool>,
}

/// The plan that says what the title `key` is: `decides`, the one that Decide would use, or `plan` where that one has
/// no such title.
fn plan_of<'p>(decides: &'p Plan, plan: &'p Plan, key: &str) -> &'p Plan {
    if decides.titles.iter().any(|title| title.key == key) {
        decides
    } else {
        plan
    }
}

/// Whether the staged title `planned` gets decided: its role in `decides`, the plan that Decide would use, or its own
/// where that plan has no such title. An extra gets no decision (the what-to-keep design, part 9.5).
pub(crate) fn gets_decided(decides: &Plan, planned: &PlannedTitle) -> bool {
    let title = decides.titles.iter().find(|title| title.key == planned.key);
    let role = &title.unwrap_or(planned).role;
    *role != PlannedRole::NotWanted && !role.is_extra()
}

/// Whether `title` has a staged file: false for an extra that is left out (the what-to-keep design, part 9.5), and for
/// a title that `plan`, in copy mode, does not want or calls an extra and that was never extracted (its record has no
/// `rip_index`, which the extraction posts, T36-E21); true with no plan. A title that was extracted and then answered
/// as not wanted keeps its file under `extract/`, as a Direct job's unwanted title keeps its rip. Def: T36-10.
/// Changed: Task 12 (T36-E21). Use: `rip_state`, `read_evidence`, `staged_keys`.
pub(crate) fn has_staged_file(plan: Option<&Plan>, title: &TitleRecord) -> bool {
    title.left_out.is_none() && plan.is_none_or(|plan| {
        plan.mode != Mode::Copy
            || title.rip_index.is_some()
            || staged_titles(plan).any(|planned| planned.key == title.key)
    })
}

/// The keys of the titles the dataset copy takes: the plan's titles, in plan order, whose record title
/// `has_staged_file`. An extra has no dataset. A planned title with no record is left out, and a record with no plan
/// has none. Def: phase 3 pull request 7, Task 1b. Use: the owner's `start_copy`.
pub(crate) fn staged_keys(record: &JobRecord) -> Vec<String> {
    let Some(plan) = record.plan.as_ref() else { return Vec::new() };
    let recorded = |key: &str| record.titles.iter().find(|title| title.key == key);
    let staged = |key: &&str| recorded(key).is_some_and(|title| has_staged_file(Some(plan), title));
    let titles = plan.titles.iter().filter(|planned| !planned.role.is_extra());
    titles.map(|planned| planned.key.as_str()).filter(staged).map(str::to_string).collect()
}

/// The failure an extraction feeds (T36-R5): ExtractFailed with `failure`, but never as MediaReadError, whose row
/// resumes a job when a disc arrives: an extraction reads the copy, not the disc, so such a failure is Unknown.
/// Def: T36-10.
fn extract_failed(failure: Failure) -> Event {
    let failure = match failure.class {
        FailureClass::MediaReadError => UNKNOWN,
        _ => failure,
    };
    Event::ExtractFailed { failure }
}

/// The failure VerifyFile feeds in `state` for a file it could not compare: ExtractFailed in Extracting (through
/// `extract_failed`), which rejects TitleRipFailed, and TitleRipFailed in Ripping. Def: T36-10.
fn unverified_event(state: &State) -> fn(Failure) -> Event {
    match state {
        State::Extracting => extract_failed,
        _ => |failure| Event::TitleRipFailed { failure },
    }
}

/// `reviews` with `copy_hash_errors` added, sorted and unique, when `hash_errors`, else unchanged: the reason CopyDisc
/// gave a title whose copy had hash errors, which its verification keeps (T36-R13). Def: T36-10.
fn with_hash_errors(mut reviews: Vec<ReviewReason>, hash_errors: bool) -> Vec<ReviewReason> {
    if !hash_errors {
        return reviews;
    }
    reviews.push(ReviewReason::CopyHashErrors);
    sorted_unique(reviews)
}

/// The title ExtractTitle and VerifyFile in Extracting work on (T36-R29): the first title of `plan`, in plan order and
/// the extras after all main titles, that is wanted and not done (`is_done`), as its position in `titles` (found by its
/// key), and whether it is the last, no other wanted title being left that is not done. None when every wanted title
/// is done. A wanted title with no record is passed over. Def: T36-10.
fn extraction_target(plan: &Plan, titles: &[TitleRecord]) -> Option<(usize, bool)> {
    let wanted: Vec<usize> = plan
        .main_titles()
        .chain(plan.extras())
        .filter_map(|planned| titles.iter().position(|title| title.key == planned.key))
        .collect();
    let mut open = wanted.into_iter().filter(|at| !is_done(&titles[*at]));
    let first = open.next()?;
    Some((first, open.next().is_none()))
}

/// The extraction's output in a title's folder of the job folder, `<key>/extract.txt` (T36-R17), one of
/// `RIP_LOG_NAMES`. Def: T36-10.
const EXTRACT_OUTPUT: &str = "extract.txt";

/// Sentence 13: a title the copy's scan does not list cannot be extracted. Def: T36-10 (sentence of T36-4).
fn not_in_the_copy(n: u32) -> String {
    format!("title {n} is not in the copy's scan, so it cannot be extracted")
}

/// What the copy run said, read from the job folder's `backup.txt` with the line reader as `Call::Backup` (T36-R11);
/// None when the file cannot be read.
fn copy_summary(job_dir: &Path) -> Option<RunSummary> {
    let text = read_lossy(&job_dir.join(COPY_OUTPUT))?;
    let mut reader = LineReader::new(Call::Backup);
    for line in text.lines() {
        reader.feed(line);
    }
    Some(reader.finish())
}

/// Whether the job's copy is complete (T36-R11): its `backup.txt` gives `copy_complete`, so it printed `MSG:5070` or
/// `MSG:5079` and no `MSG:5069`. False when the file is missing. Read from the job folder, not kept in the record, so
/// a restart after the copy and before the end of its step keeps the copy. Def: T36-7. Use: T36-7, T36-8.
pub(crate) fn copy_is_complete(job_dir: &Path) -> bool {
    copy_summary(job_dir).is_some_and(|summary| summary.copy_complete())
}

/// What CopyDisc does with the job's copy folder (T36-R11; fix round 2 of Task 7).
#[derive(Debug)]
enum CopyStart {
    /// The copy is complete and its `BDMV` is a folder: kept, not copied again.
    Keep,
    /// The disc is copied whole, the folder emptied first.
    Copy,
    /// The copy is complete, but the staging share did not answer (None) or its `BDMV` could not be looked at or is
    /// not a folder (the error): the folder and `backup.txt` are left as they are.
    LeaveAsIs(Option<io::Error>),
}

/// What CopyDisc does with the copy folder: a copy that is not `complete` is copied again; for a complete one the
/// share is asked first (`share_healthy`, read before `bdmv` runs), and only then `bdmv`, whether its `BDMV` is a
/// folder, is looked at. A `BDMV` not found is believed only when the share still answers right after
/// (`answers_again`, asked only then): a dropped share reads as not found on Windows (T36-E26, T35-R15). So a
/// complete copy is copied again only when the share answered both times and `BDMV` is not found; any other answer
/// keeps the copy or leaves it as it is. Def: Task 7 fix round 2. Use: the same. Changed: the final fix wave.
fn copy_start(
    complete: bool,
    share_healthy: bool,
    bdmv: impl FnOnce() -> io::Result<bool>,
    answers_again: impl FnOnce() -> bool,
) -> CopyStart {
    if !complete {
        return CopyStart::Copy;
    }
    if !share_healthy {
        return CopyStart::LeaveAsIs(None);
    }
    match bdmv() {
        Ok(true) => CopyStart::Keep,
        Ok(false) => CopyStart::LeaveAsIs(Some(io::Error::other("it is not a folder"))),
        Err(error) if error.kind() == io::ErrorKind::NotFound && answers_again() => CopyStart::Copy,
        Err(error) if error.kind() == io::ErrorKind::NotFound => CopyStart::LeaveAsIs(None),
        Err(error) => CopyStart::LeaveAsIs(Some(error)),
    }
}

/// Sentence 24, the failure of a step of Extracting when the saved answers of the hold after the copy cannot be read,
/// so the plan cannot be made again (T36-E23). Def: the final fix wave.
const ANSWERS_UNREAD: &str = "the answers of the hold after the copy cannot be read: no title is extracted";

/// Sentence 4, the failure of a copy that cannot be used when the plan has nothing to rip directly (Z28, T36-R15).
/// Def: T36-8.
const NO_TITLE_TO_RIP: &str = "the copy of the disc could not be scanned, and the plan has no title to rip directly: \
                               the copy is kept and the disc is left in";

/// Sentence 22 (T36-E17), the failure of a DVD in copy mode when the plan has nothing to rip directly: classed and
/// handled as sentence 4's failure, but no copy was made. Def: T36-8.
const DVD_NO_TITLE_TO_RIP: &str =
    "a DVD is not copied whole, and the plan has no title to rip directly: the disc is left in";

/// Why CopyDisc falls back to direct mode (T36-R15, T36-R25); each gives its job.log sentence. Def: T36-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FallBack {
    /// The copy's scan failed: sentence 5.
    ScanFailed,
    /// The copy's scan matches none of the `offered` titles that are no extras: sentence 6.
    NoneMatched { offered: usize },
    /// The copy failed a second time on a read error: sentence 7.
    SecondReadError,
    /// A DVD is not copied whole: sentence 8.
    Dvd,
}

impl FallBack {
    /// The job.log sentence of this fallback to `count` titles.
    fn line(self, count: usize) -> String {
        match self {
            FallBack::ScanFailed => {
                format!("the copy's scan ended without MSG:5011 and a TCOUNT line: direct mode for {count} titles")
            }
            FallBack::NoneMatched { offered } => {
                format!("the copy's scan matches none of the {offered} offered titles: direct mode for {count} titles")
            }
            FallBack::SecondReadError => {
                format!("the copy failed a second time on a read error: direct mode for {count} titles")
            }
            FallBack::Dvd => format!("a DVD is not copied whole: direct mode for {count} titles"),
        }
    }
}

/// The fallback of T36-R15 for `why`: the plan cut to its first `max` titles in direct mode (`fallen_back`) and its
/// job.log sentence, which does not count the extras; None when there is nothing to fall back to (the plan has no
/// title, or `max` is 0). Def: T36-8.
fn direct_fallback(plan: &Plan, max: u32, why: FallBack) -> Option<(Plan, String)> {
    let fallen = fallen_back(plan, max)?;
    let line = why.line(fallen.titles.iter().filter(|title| !title.role.is_extra()).count());
    Some((fallen, line))
}

/// Whether the copy's scan that failed with `failure` takes the fallback (T36-R15): one that ended as Unknown (a crash,
/// a kill, no `MSG:5011` and `TCOUNT` line) or as a read error. A failure of another class, a licence or network
/// message for one, is the copy step's own failure, so the job waits or fails by its class and keeps the copy.
/// Def: T36-8.
fn scan_falls_back(failure: Failure) -> bool {
    matches!(failure.class, FailureClass::Unknown | FailureClass::MediaReadError)
}

/// `result` of RipTitle, or of VerifyFile in Ripping, for a job with the mark `unread` (PU5-R10): while a main title is
/// not done, TitleRipFailed of class Unknown (a silent drive listing, the drive missing from it, the index guard) is
/// given as MediaReadError, so the disc put in again goes on with the job and starts no new one, and `; <sentence 1>`
/// follows its message while a title is unread. Any other result is unchanged: a cancelled step's, another event or
/// class, and any result in another state or without the mark. Def: PU5-T5. Use: `RealSteps::run`.
fn kept_resumable(record: &JobRecord, result: StepResult) -> StepResult {
    let failed_unknown = matches!(
        &result.event,
        Some(Event::TitleRipFailed { failure }) if failure.class == FailureClass::Unknown
    );
    let is_extra = |title: &TitleRecord| record.plan.as_ref().is_some_and(|plan| plan.is_extra(&title.key));
    let missing = record.titles.iter().any(|title| !is_done(title) && !is_extra(title));
    let marked = record.state == State::Ripping && record.unread && missing;
    if !failed_unknown || !marked || result.message.as_deref() == Some(CANCELLED) {
        return result;
    }
    let message = match (result.message, unread_text(record)) {
        (Some(message), Some(unread)) => Some(format!("{message}; {unread}")),
        (message, unread) => message.or(unread),
    };
    let failure = Failure { class: FailureClass::MediaReadError, output: None };
    StepResult { event: Some(Event::TitleRipFailed { failure }), message }
}

/// `<stem>-<n>.txt`'s highest n in `dir`, 0 when there is none.
fn highest_numbered(dir: &Path, stem: &str) -> u32 {
    let prefix = format!("{stem}-");
    fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    name.strip_prefix(&prefix)?.strip_suffix(".txt")?.parse::<u32>().ok()
                })
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
}

/// The stem of a stopped run's output kept beside `file`, such as `rip-stopped` for `rip.txt` (`keep_stopped`).
fn stopped_stem(file: &str) -> String {
    format!("{}-stopped", file.trim_end_matches(".txt"))
}

/// Whether an earlier attempt's output is in the title's folder `key_dir`: `file` itself, or a stopped run's when the
/// run after it never began (F14 of phase 4's acceptance).
fn attempt_left(key_dir: &Path, file: &str) -> bool {
    key_dir.join(file).is_file() || highest_numbered(key_dir, &stopped_stem(file)) > 0
}

/// The JSON file at `path`, or None when it is absent or not JSON.
fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// The text of the file at `path` with invalid UTF-8 replaced, or None when it cannot be read.
pub(crate) fn read_lossy(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The title's MakeMKV log in the job folder `job_dir`, `<key>/rip.txt` or `<key>/extract.txt`, the first of
/// `RIP_LOG_NAMES` that can be read, with replacement; None when neither can. Def: T36-10.
fn title_log(job_dir: &Path, key: &str) -> Option<String> {
    let key_dir = job_dir.join(key);
    RIP_LOG_NAMES.iter().find_map(|name| read_lossy(&key_dir.join(name)))
}

/// The staged file's header, `<key>/header.json` of the job folder `job_dir`, else `<key>/mkvmerge.json`, as VerifyFile
/// in Ripping (design part 5.6 step 7) or `read_header` recorded it, which `staged_report`, step 10, the remux and the
/// extras read. Err names the file and the read or parse error. Def: FM-9. Use: FM-9, FM-12.
fn staged_header(job_dir: &Path, key: &str) -> Result<FileHeader, String> {
    let folder = job_dir.join(key);
    let shown = |name: &str| folder.join(name).display().to_string();
    let read = |name: &str| match fs::read(folder.join(name)) {
        Ok(bytes) => Some(Ok(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => Some(Err(format!("{}: {error}", shown(name)))),
    };
    match header_in(&read, &shown) {
        Some((_, header)) => header,
        None => Err(format!("neither {} nor {} is there", shown(HEADER), shown(OLD_HEADER))),
    }
}

/// The staged file's verification report, the call VerifyFile in Ripping made (design part 5.6 step 7): `verify_rip`
/// of the scan title `number`, whose key is `key`, against the header of `<key>` with `Selection::All` and the rip
/// log, read from the job folder `job_dir` so that it survives a restart. Its pairs map each scan stream to the staged
/// file's track ID (S60). The log is `<key>/rip.txt` or, for a title extracted from the copy, `<key>/extract.txt`
/// (`title_log`). Use: `Step::staged_report`, the review document's places. Changed: the review page's answers, task 5
/// (a function of its own).
pub(crate) fn staged_report(
    job_dir: &Path,
    scan: &Scan,
    typed: &Disc,
    key: &str,
    number: u32,
) -> Result<VerifyReport, String> {
    let header = staged_header(job_dir, key)?;
    let title = typed.title(number)?;
    let selection = selected_streams(scan, number, Selection::All)?;
    let rip_log = title_log(job_dir, key);
    Ok(verify_rip(title, &header, &selection, rip_log.as_deref(), typed.is_dvd))
}

/// Adds `path` to the record's collisions unless it is there, keeping them sorted [ENG-22].
fn add_collision(record: &mut JobRecord, path: String) {
    if !record.collisions.contains(&path) {
        record.collisions.push(path);
        record.collisions.sort();
    }
}

/// Why File holds a job instead of filing a title of it.
#[derive(Clone, Debug)]
enum HeldAtFiling {
    /// Something is at the title's final path, which is this one (phase 3 design, part 6.7).
    Collision(String),
    /// The library folder that was picked for the film or show is gone (LF-R11).
    FolderGone,
}

impl HeldAtFiling {
    fn reason(&self) -> ReviewReason {
        match self {
            HeldAtFiling::Collision(_) => ReviewReason::PathCollision,
            HeldAtFiling::FolderGone => ReviewReason::FolderFound,
        }
    }
}

/// The record edit of a job held at filing (phase 3 design, part 6.7): the reason of `why` added to the title `key`'s
/// decision reviews, kept sorted and unique, its disposition NeedsReview as `same_path_reviews` makes it for a shared
/// path, and a collision's path added to the record's collisions [ENG-22]. Every other field, a `filed` record
/// included, is left as it is. Def: P3-T11. Use: P3-T16. Changed: LF-T3.
fn hold_at_filing(record: &mut JobRecord, key: &str, why: HeldAtFiling) {
    let decision = record.titles.iter_mut().find(|title| title.key == key).and_then(|title| title.decision.as_mut());
    if let Some(decision) = decision {
        let mut reviews = std::mem::take(&mut decision.reviews);
        reviews.push(why.reason());
        decision.reviews = sorted_unique(reviews);
        decision.disposition = Disposition::NeedsReview;
    }
    if let HeldAtFiling::Collision(path) = why {
        add_collision(record, path);
    }
}

/// T36-R13 at the gate: each decision whose title's record keeps `copy_hash_errors` (the copy it was extracted from
/// ended with hash errors, and VerifyFile kept the reason) gets that reason in its reviews, kept sorted and unique, and
/// its disposition NeedsReview, as `same_path_reviews` does for a shared path. The decision is rendered from the
/// title's own files, which do not show the copy's hash errors. Def: phase 3 pull request 6, Task 13.
fn copy_hash_reviews(record: &JobRecord, decisions: &mut [FileDecision]) {
    for decision in decisions {
        let title = record.titles.iter().find(|title| title.key == decision.title_key);
        if title.is_some_and(|title| title.rip_reviews.contains(&ReviewReason::CopyHashErrors)) {
            let mut reviews = std::mem::take(&mut decision.reviews);
            reviews.push(ReviewReason::CopyHashErrors);
            decision.reviews = sorted_unique(reviews);
            decision.disposition = Disposition::NeedsReview;
        }
    }
}

/// Whether `a` and `b` name one file, as both names of a rename stopped between its hard link and its remove do: both
/// are files of equal size and modification time (design part 6.5).
#[cfg(not(windows))]
fn one_file(a: &Path, b: &Path) -> bool {
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(a), Ok(b)) => {
            let same_time = a.modified().ok().is_some_and(|at| b.modified().ok() == Some(at));
            a.is_file() && b.is_file() && a.len() == b.len() && same_time
        }
        _ => false,
    }
}

/// The message of a rename whose hard link was made and whose remove of the partial name failed (design part 6.5).
#[cfg(not(windows))]
fn half_done(partial: &Path, target: &str, error: &io::Error) -> String {
    format!("{target} holds the filed file, but the partial file {} could not be removed: {error}", partial.display())
}

/// Whether an earlier run, or a rename that gave an error, has put the extra's file at `entry`'s path (KP6-R14): a file
/// of its size is there, and `partial` is gone or, off Windows, is that same file (`one_file`). Err: one of the two
/// cannot be read, so nobody knows; it is `<path>: <error>`.
fn placed_already(partial: &Path, entry: &FiledFile) -> Result<bool, String> {
    let found = |path: &Path| match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(shown(path, error)),
    };
    let target = Path::new(&entry.path);
    if !found(target)?.is_some_and(|meta| meta.is_file() && meta.len() == entry.size) {
        return Ok(false);
    }
    match found(partial)? {
        None => Ok(true),
        #[cfg(not(windows))]
        Some(_) => Ok(one_file(partial, target)),
        #[cfg(windows)]
        Some(_) => Ok(false),
    }
}

/// Removes `header`, a title's `header.json`, when it was read and does not parse, as a crash leaves it. One that
/// cannot be read now stays: that says nothing of what is in it. Def: FM-13. Use: FM-13.
fn remove_a_broken_header(header: &Path) {
    if fs::read(header).is_ok_and(|bytes| file_header(&bytes).is_err()) {
        let _ = fs::remove_file(header);
    }
}

/// Whether a title of this role gets no decision: one that is not wanted (T34-R5), and an extra (KP6-R10).
fn has_no_decision(role: &PlannedRole) -> bool {
    *role == PlannedRole::NotWanted || role.is_extra()
}

/// The file at `path` as the record keeps it: its path, size and modification time. Err is `<path>: <error>`.
fn filed_now(path: &str) -> Result<FiledFile, String> {
    let meta = fs::metadata(path).map_err(|error| format!("{path}: {error}"))?;
    let modified = meta.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    Ok(FiledFile { path: path.to_string(), size: meta.len(), mtime_unix: modified.map_or(0, |at| at.as_secs()) })
}

/// Title key and path of each file that a filing puts into the library: `finals`, the main titles' final paths, and
/// those of `filing`'s other titles, the extras.
fn paths_of(finals: &[(String, String)], filing: &Filing) -> Vec<(String, String)> {
    let extras = filing.iter().filter(|(key, _)| !finals.iter().any(|(main, _)| main == *key));
    finals.iter().cloned().chain(extras.map(|(key, entry)| (key.clone(), entry.path.clone()))).collect()
}

/// The edit that records `filed` as the file of the title `key`, and as the job's own (ruling T33-R4).
fn filed_as(key: &str, filed: FiledFile) -> impl FnOnce(&mut JobRecord) + Send + 'static {
    let key = key.to_string();
    move |record| {
        if let Some(title) = record.titles.iter_mut().find(|title| title.key == key) {
            title.in_library = Some(filed.clone());
            title.filed = Some(filed);
        }
    }
}

/// The edit that adds the note `note` with `detail`, once.
fn add_note(note: Note, detail: String) -> impl FnOnce(&mut JobRecord) + Send + 'static {
    let noted = Noted { note, stream: None, detail };
    move |record| {
        if !record.notes.contains(&noted) {
            record.notes.push(noted);
        }
        record.notes.sort_by_key(|noted| noted.note);
    }
}

/// The regular `.mkv` files directly in `dir`, in any ASCII case, sorted (design part 5.6 step 6: a title's staging
/// folder holds one). Every caller runs after RipTitle made the folder, so a folder that cannot be listed, a missing
/// one included, and an entry that cannot be read are an Err naming the folder, `<dir>: <error>` (review round 1, V3;
/// RR1-6(a)). The tools crate's copy, which reads a missing folder as empty for the rip's own count, stays separate.
///
/// Changed (T35-R17): the listing runs through `within(SHARE_CALL_LIMIT, ..)`, so a share that does not answer is an
/// Err `<dir> did not answer within 30 s` after the limit, and the caller goes on. A step whose verdict rests on the
/// listing uses `step_mkv_files` instead.
/// Def: T23, its Err PR #6 review (V3), its bound T35-6. Use: T23, T24, T25, T35-6.
pub(crate) fn mkv_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let listed = dir.to_path_buf();
    within(SHARE_CALL_LIMIT, move || list_mkv_files(&listed))
        .unwrap_or_else(|| Err(did_not_answer(&dir.display().to_string(), SHARE_CALL_LIMIT)))
}

/// A bounded listing's error (design part 9.3; T35-E28): its sentence, and whether it is the listing that did not
/// answer within the share limit, or one of `folders::look` that found nothing while the share did not answer. Such a
/// listing is a lost share at once; any other error is classed by `reach` as before. A plain sentence converts to one
/// that did not time out. Def: whole-branch review B1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unlisted {
    pub(crate) message: String,
    pub(crate) timed_out: bool,
}

impl From<String> for Unlisted {
    fn from(message: String) -> Unlisted {
        Unlisted { message, timed_out: false }
    }
}

/// Why a finished file does not pass as a copy of its rip (`check_copy`), with a sentence that calls the two files `the
/// rip` and `the finished file`. What comes of it is the caller's to say: a film is not filed (FM-R20), an extra is
/// left out. Def: FM-13. Use: FM-13.
enum CopyFault {
    /// The two files differ, or FFmpeg's report of the copy does not say that they are the same.
    Differs(String),
    /// The rip could not be read, so the staging root is the one to ask.
    RipUnread(Unlisted),
    /// FFmpeg passed over a hole in the rip, and nothing shows what is missing: a failed read of the rip too, but one
    /// that no other try mends.
    RipHasHole(String),
    /// The finished file holds what FFmpeg could read of the rip, but MakeMKV wrote another number of packets or bytes
    /// (FM-R35). The share can have cut the read short, so one more try is worth it.
    RipMiscounted(String),
    /// The finished file could not be read, so its library root is the one to ask.
    FileUnread(String),
    Cancelled,
}

/// What stands behind the sentence of a rip of which FFmpeg read another number of packets than MakeMKV wrote, in the
/// message of a job that has failed (FM-R35, FM-R36): the share can have cut the read short, so one Retry is worth it.
/// Def: FM-R36. Use: FM-13, FM-12.
pub(crate) const RETRY_ONCE: &str =
    ". Retry copies the same rip once more: if the numbers stay the same, the disc has to be ripped again";

/// A driver's sentence about `file` with `the rip` or `the finished file` in the place of the file's name, since the
/// rip's may hold the disc's. Def: FM-13. Use: FM-13.
pub(crate) fn renamed(message: &str, file: &Path, side: Side) -> String {
    match file.file_name() {
        Some(name) => message.replace(name.to_string_lossy().as_ref(), side.name()),
        None => message.to_string(),
    }
}

/// `renamed` for a read that failed while there are two files to read: `the rip: ` or `the finished file: ` stands
/// before a sentence that does not name the file, as `ffprobe exited with code 1`. Def: FM-13. Use: FM-13.
fn read_failed(message: &str, file: &Path, side: Side) -> String {
    let said = renamed(message, file, side);
    if said == message { format!("{}: {message}", side.name()) } else { said }
}

/// The size of the rip `raw`. Err calls it `the rip`, since the file's name may hold the disc's. Def: FM-13. Use:
/// `remux_extra`.
fn rip_size(raw: &Path) -> Result<u64, String> {
    fs::metadata(raw).map(|meta| meta.len()).map_err(|error| format!("{}: {error}", Side::Rip.name()))
}

impl CopyFault {
    /// Its sentence; None for a cancel.
    fn sentence(&self) -> Option<&str> {
        match self {
            CopyFault::Differs(message)
            | CopyFault::RipHasHole(message)
            | CopyFault::RipMiscounted(message)
            | CopyFault::FileUnread(message) => Some(message),
            CopyFault::RipUnread(error) => Some(&error.message),
            CopyFault::Cancelled => None,
        }
    }
}

/// `list` of the folder `dir` bounded by `shares.listing_limit()`, with `shares.before_listing(dir)` called first on
/// the listing's own thread (T35-R17). No answer within the limit is sentence 17 for `name` with `timed_out` set
/// (T35-E28). Def: whole-branch review B1. Use: `step_mkv_files`, `file_phase::library_facts`, `bounded_writes`, the
/// review document's look at the files in a job's way.
pub(crate) fn bounded_listing<T: Send + 'static>(
    shares: &Arc<dyn ShareConnector>,
    dir: &Path,
    name: &str,
    list: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, Unlisted> {
    let (connector, at, limit) = (Arc::clone(shares), dir.to_path_buf(), shares.listing_limit());
    let listed = within(limit, move || {
        connector.before_listing(&at);
        list()
    });
    match listed {
        Some(listed) => listed.map_err(Unlisted::from),
        None => Err(Unlisted { message: did_not_answer(name, limit), timed_out: true }),
    }
}

/// `write`, which makes, writes or renames something in the folder `dir`, bounded as `bounded_listing` bounds a
/// listing. A call that hangs on a share can come back long after its limit, when nobody waits for it any more. So
/// `write` is given a question, whether it was given up, and asks it before each step that changes something; a step
/// that has begun may still end. Def: the desktop app's engine part, task 9. Use: the self-test's folders.
pub(crate) fn bounded_writes<T: Send + 'static>(
    shares: &Arc<dyn ShareConnector>,
    dir: &Path,
    name: &str,
    write: impl FnOnce(&dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
) -> Result<T, Unlisted> {
    let given_up = Arc::new(AtomicBool::new(false));
    let asked = Arc::clone(&given_up);
    let written = bounded_listing(shares, dir, name, move || write(&|| asked.load(Ordering::SeqCst)));
    if written.as_ref().is_err_and(|error| error.timed_out) {
        given_up.store(true, Ordering::SeqCst);
    }
    written
}

/// `mkv_files` of a title folder a step's verdict rests on (VerifyFile in Ripping and `Step::staged_file`), bounded
/// through `bounded_listing`, so a listing that does not answer is told apart (T35-E28). Def: whole-branch review B1.
/// Use: `Step::verify_rip`, `Step::staged_file`.
pub(crate) fn step_mkv_files(shares: &Arc<dyn ShareConnector>, dir: &Path) -> Result<Vec<PathBuf>, Unlisted> {
    let listed = dir.to_path_buf();
    bounded_listing(shares, dir, &dir.display().to_string(), move || list_mkv_files(&listed))
}

/// `mkv_files`' listing, with no bound.
fn list_mkv_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|error| shown(dir, error))? {
        let path = entry.map_err(|error| shown(dir, error))?.path();
        if path.is_file() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mkv")) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// The class of a title staging folder that cannot be emptied or made before a rip (spec 7, 10.1, 10.2's last
/// paragraph; review round 1, V5 and RR1-8): a write error on staging, classed by the share check as a failed rip is,
/// so Output, which leads to AwaitingShare, or to AwaitingSpace when staging is out of space; never Unknown. With
/// `message`, followed by `; <sentence 13>` while staging does not answer (`StagingHealth::classed`, OR-5).
/// Changed: OR-5.
fn staging_write_failure(health: StagingHealth, message: String) -> (Failure, String) {
    health.classed(true, false, message)
}

/// A unit error as the step's result (T5-R56): `Failed` gives `DecisionFailed` classed by the share check
/// (`share_checked` over `lost`, T35-R14), so `Unknown` while the staging share answers; `Staging` gives
/// `DecisionFailed` with `staging_write_failure(health())`; the message is the error's sentence, with sentence 13 after
/// it while a root does not answer. `health` is read only for `Staging`, `lost` only for `Failed`. Def: T5-14. Use:
/// T5-14, T5-15, T5-17. Changed: T35-10, OR-5.
fn unit_result(
    error: UnitError,
    health: impl FnOnce() -> StagingHealth,
    lost: impl FnOnce() -> Option<String>,
) -> StepResult {
    match error {
        UnitError::Failed(message) => share_checked(|failure| Event::DecisionFailed { failure }, message, lost),
        UnitError::Staging(message) => {
            let (failure, message) = staging_write_failure(health(), message);
            with(Event::DecisionFailed { failure }, message)
        }
    }
}

/// The class of a title folder VerifyFile cannot list after a rip (review round 1, V3 with V9, RR1-7): classed by the
/// share check with no write error and no read errors, so Output while staging does not answer (AwaitingShare) or is
/// out of space (AwaitingSpace), and Unknown otherwise, never a write error a healthy staging would wait on. With
/// `message`, followed by `; <sentence 13>` while staging does not answer (`StagingHealth::classed`, OR-5).
/// Changed: OR-5.
fn unlisted_title_failure(health: StagingHealth, message: String) -> (Failure, String) {
    health.classed(false, false, message)
}

/// A plain sentence for a profile the default profile could not become.
fn profile_error(error: ProfileError) -> &'static str {
    match error {
        ProfileError::NoNameElement => "has no <name> element",
        ProfileError::NoDefaultSelection => "has no defaultSelection attribute",
    }
}

/// `<makemkvcon's folder>/appdata.tar`'s default profile through make_job_profile, named `lazymkv-<job id>` (S50),
/// written as `<job_dir>/<file>` with write_atomic (design part 5.4 step 4, K6, L4). Every Err names the file at
/// fault. Def: T23. Use: T23.
pub(crate) fn write_job_profile(
    makemkvcon: &Path,
    job_dir: &Path,
    job_id: &str,
    selection: &str,
    file: &str,
) -> Result<PathBuf, String> {
    let tar = makemkvcon.parent().unwrap_or_else(|| Path::new("")).join("appdata.tar");
    let shown = tar.display();
    let archive = fs::read(&tar).map_err(|error| format!("{shown}: {error}"))?;
    let default = ustar_entry(&archive, DEFAULT_PROFILE_NAME)
        .map_err(|error| format!("{shown}: {error}"))?
        .ok_or_else(|| format!("{shown}: holds no {DEFAULT_PROFILE_NAME}"))?;
    let profile = make_job_profile(&String::from_utf8_lossy(default), &format!("lazymkv-{job_id}"), selection)
        .map_err(|error| format!("{shown}: {DEFAULT_PROFILE_NAME} {}", profile_error(error)))?;
    let path = job_dir.join(file);
    fs::create_dir_all(job_dir)
        .and_then(|()| write_atomic(&path, profile.as_bytes()))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

/// The N.N.N of a MSG:1005 version: the word after "MakeMKV v", else the whole text, through version_triple (design
/// part 3.7, spec 9.1). Def: T23. Use: T23, T26.
pub(crate) fn version_of(version: &str) -> Option<(u32, u32, u32)> {
    const BANNER: &str = "MakeMKV v";
    let text = match version.find(BANNER) {
        Some(at) => {
            let rest = &version[at + BANNER.len()..];
            &rest[..rest.find(char::is_whitespace).unwrap_or(rest.len())]
        }
        None => version,
    };
    version_triple(text)
}

/// `<title dir>/attempt-<n>` with n one more than the highest existing attempt (1 for the first; design part 7.1).
/// Def: T23. Use: T23.
pub(crate) fn next_attempt_dir(title_dir: &Path) -> PathBuf {
    let highest = fs::read_dir(title_dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| entry.file_name().to_string_lossy().strip_prefix("attempt-")?.parse::<u32>().ok())
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0);
    title_dir.join(format!("attempt-{}", highest + 1))
}

/// The folder of the job folder the Fingerprint step snapshots into before it compares fingerprints (engine.md:587,
/// review round 1's V10). Def: T3-18. Use: T3-18.
pub(crate) const FRESH_SNAPSHOT: &str = "fingerprint.lazymkv-new";

/// The folder of the job folder the Fingerprint step moves the job's own snapshot entries into before it moves the
/// fresh ones in, and removes once they are in; a crash, or a rollback that could not finish, may leave it, and the
/// next run puts its entries back first (review round 1 of pull request 3, V12). Def: PR #14 review round 1 (V12).
/// Use: snapshot_aside, swap_in, restore_old.
pub(crate) const OLD_SNAPSHOT: &str = "fingerprint.lazymkv-old";

/// The job folder's snapshot entries the swap moves, in its order (review round 1 of pull request 3, V12).
const SNAPSHOT_ENTRIES: [&str; 3] = ["files.json", "nav", "meta.json"];

/// `path` removed, a folder with everything in it and anything else as a file; a missing one is not an error.
fn remove_entry(path: &Path) -> io::Result<()> {
    let removed = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match removed {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

/// Whether an entry is at `path`, read with `symlink_metadata`: NotFound is false, any other error Err. Def: PR #14
/// review round 1 (V12). Use: restore_old, swap_in.
fn entry_exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// The job's own snapshot entries a crash or an unfinished rollback left in `old` put back: each `SNAPSHOT_ENTRIES`
/// entry in `old` whose name the job folder lacks is renamed back, then `old` is removed with whatever it still holds
/// (review round 1 of pull request 3, V12). Def: PR #14 review round 1 (V12). Use: snapshot_aside.
fn restore_old(job_dir: &Path, old: &Path) -> io::Result<()> {
    for name in SNAPSHOT_ENTRIES {
        let (aside, own) = (old.join(name), job_dir.join(name));
        if entry_exists(&aside)? && !entry_exists(&own)? {
            fs::rename(&aside, &own)?;
        }
    }
    remove_entry(old)
}

/// The swap of `snapshot_aside` (review round 1 of pull request 3, V12): `old` is made, each job entry of
/// `SNAPSHOT_ENTRIES` that exists is moved into it, in that order, then each fresh entry that exists is moved into
/// `job_dir`, every move through `rename` and recorded. On a metadata or move failure the moves made are undone, last
/// first (`rename(to, from)`), their errors ignored, so an entry that cannot go back stays in `old` for the next run's
/// `restore_old`; then `old` is removed only when empty, and the first error is returned. On Ok, `old` holds the job's
/// former entries for the caller to remove. Def: PR #14 review round 1 (V12). Use: snapshot_aside.
fn swap_in(
    job_dir: &Path,
    fresh: &Path,
    old: &Path,
    rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    fs::create_dir(old)?;
    let aside = SNAPSHOT_ENTRIES.iter().map(|name| (job_dir.join(name), old.join(name)));
    let placed = SNAPSHOT_ENTRIES.iter().map(|name| (fresh.join(name), job_dir.join(name)));
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (from, to) in aside.chain(placed) {
        let made = match entry_exists(&from) {
            Ok(false) => continue,
            Ok(true) => rename(&from, &to),
            Err(error) => Err(error),
        };
        if let Err(error) = made {
            for (from, to) in moved.iter().rev() {
                let _ = rename(to, from);
            }
            let _ = fs::remove_dir(old);
            return Err(error);
        }
        moved.push((from, to));
    }
    Ok(())
}

/// The Fingerprint step's recording (design part 5.4 step 2; engine.md:587): `tools::snapshot` of the disc at `root`
/// into `<job_dir>/FRESH_SNAPSHOT`, which a crash may have left and is removed first; on the job's `fingerprint`,
/// `files.json`, `nav` and `meta.json` replace the job folder's own, and `FRESH_SNAPSHOT` is removed. On a fingerprint
/// that differs or a snapshot that fails the job folder's snapshot is untouched and `FRESH_SNAPSHOT` is removed.
///
/// The swap (`swap_in`; review round 1 of pull request 3, V12): the job's own entries are moved into `OLD_SNAPSHOT`
/// before the fresh ones are moved in, and removed after. A move that fails puts every moved entry back, so the job
/// folder keeps its own snapshot whole, and the step fails "could not be put in place", leaving `FRESH_SNAPSHOT` to the
/// next run's first removal. A crash between two moves, or a rollback whose own move back fails, can leave the folder
/// mixed between two snapshots of one fingerprint (the fingerprint compared equal before the swap started), and the
/// next successful Fingerprint rewrites it; "put back by the next run" holds for an entry left aside whose name the job
/// folder lacks (`restore_old`, which runs before anything else). Err is the step's message: `the disc's recording could not be
/// written: <error>` (the snapshot, or a leftover that cannot be put back or removed), `the disc's fingerprint <found
/// or "none"> differs from the job's <fingerprint>`, or `the disc's recording could not be put in place: <error>`
/// (the swap). Def: T3-18, its swap PR #14 review round 1 (V12). Use: T3-18.
pub(crate) fn snapshot_aside(
    root: &Path,
    label: &str,
    job_dir: &Path,
    captured_unix: u64,
    fingerprint: &str,
) -> Result<(), String> {
    let (fresh, old) = (job_dir.join(FRESH_SNAPSHOT), job_dir.join(OLD_SNAPSHOT));
    let unwritten = |error: io::Error| format!("the disc's recording could not be written: {error}");
    restore_old(job_dir, &old).map_err(unwritten)?;
    remove_entry(&fresh).map_err(unwritten)?;
    // A removal that fails after a failed or differing snapshot leaves the folder to the next run's first removal, so
    // its error never replaces the step's message (Ruling PF3-S18-20-3).
    let found = match snapshot(root, label, &fresh, captured_unix) {
        Ok(meta) => meta.fingerprint,
        Err(error) => {
            let _ = remove_entry(&fresh);
            return Err(unwritten(error));
        }
    };
    if found.as_deref() != Some(fingerprint) {
        let _ = remove_entry(&fresh);
        let found = found.as_deref().unwrap_or("none");
        return Err(format!("the disc's fingerprint {found} differs from the job's {fingerprint}"));
    }
    let unplaced = |error: io::Error| format!("the disc's recording could not be put in place: {error}");
    swap_in(job_dir, &fresh, &old, &mut |from, to| fs::rename(from, to)).map_err(unplaced)?;
    remove_entry(&old).map_err(unplaced)?;
    fs::remove_dir(&fresh).map_err(unplaced)
}

/// rip-summary.json's `started`: `host.local_time` of the title record's `rip_started_ms`, None when the record has
/// none (R23.7; Ruling W16). Def: T3-9. Use: T3-9 (`write_rip_summary`).
pub(crate) fn rip_started_text(title: &TitleRecord, host: &dyn Host) -> Option<String> {
    title.rip_started_ms.map(|unix_ms| host.local_time(unix_ms))
}

/// One lookup round on its own thread (design part 8.2): run_round over the locked book with `round_inputs` (the
/// remembered identity, Ruling T4-R6), each SavedFile written with write_atomic into the job folder (a write that fails
/// is logged in engine.log); `done` gets `book.pending()` or `round_inputs`' Err. The round holds the book for the
/// whole round (R23.1). Each lookup the round leaves `Pending { Unparsed(sentence) }` writes the job.log line
/// `lookup <word>: <sentence>` (design part 8.3, R24.6). A panic of the round is caught and given to `done` as an Err.
/// Def: T23. Use: T23, T24.
pub(crate) fn spawn_round(
    job_dir: PathBuf,
    lookups: Arc<Mutex<LookupBook>>,
    http: Arc<dyn HttpTransport>,
    token: Option<String>,
    today: String,
    store: Arc<Store>,
    done: Box<dyn FnOnce(Result<(bool, bool), String>) + Send>,
) {
    thread::spawn(move || {
        let round = panic::catch_unwind(AssertUnwindSafe(|| {
            let inputs = round_inputs(&job_dir, &store)?;
            let mut book = lock(&lookups);
            run_round(http.as_ref(), token.as_deref(), &mut book, &inputs, &today, &mut |file| {
                let path = job_dir.join(&file.name);
                if let Err(error) = write_atomic(&path, &file.bytes) {
                    store.log(&format!("{}: the lookup answer could not be written: {error}", path.display()));
                }
            });
            let unparsed: Vec<String> = book
                .states
                .iter()
                .filter_map(|(lookup, state)| match state {
                    LookupState::Pending { reason: PendingReason::Unparsed(sentence) } => {
                        Some(format!("lookup {}: {sentence}", lookup_word(*lookup)))
                    }
                    _ => None,
                })
                .collect();
            let pending = book.pending();
            drop(book);
            if let Some(id) = job_dir.file_name().and_then(|name| name.to_str()) {
                for line in &unparsed {
                    store.job_log(id, line);
                }
            }
            Ok(pending)
        }));
        done(round.unwrap_or_else(|payload| Err(format!("the lookup round panicked: {}", panic_text(&*payload)))));
    });
}

/// The real StepRunner (design part 5.2): Fingerprint, RunScan, Plan, CheckSpace in Planned, RipTitle, VerifyFile in
/// Ripping, Eject and EmptyTitleDirectory for the disc phase (Task 23); Probe, ExtractSubtitleEvidence, Decide,
/// CheckSpace in Decided, Remux, VerifyFile in Remuxing, File and DeletePartialFile for the file phase (Task 24);
/// CopyDisc and EmptyCopyDirectory for a plan in copy mode (phase 3 pull request 6, T36-7).
/// Def: T23. Use: T23 to T29.
pub(crate) struct RealSteps {
    /// The resources folder the tool lookup reads second (design part 3.6).
    resources: Option<PathBuf>,
    /// Limits that replace `Limits::from_settings`, for tests only.
    limits_override: Option<Limits>,
    /// The `PATH` the tool lookup reads last (design part 3.6).
    path_var: Option<OsString>,
    processes: Arc<dyn ProcessGuard>,
    host: Arc<dyn Host>,
    shares: Arc<dyn ShareConnector>,
    secrets: Arc<dyn SecretStore>,
    ejector: Arc<dyn Ejector>,
    http: Arc<dyn HttpTransport>,
    store: Arc<Store>,
    outbox: Outbox,
    promises: Arc<Mutex<Promises>>,
    /// The last scan's MSG:3344 verdict (design part 5.4 step 4).
    java_in_use: Arc<Mutex<Option<bool>>>,
    /// The MakeMKV state each drive listing is observed into (design part 3.7, S79).
    makemkv: Arc<MakeMkv>,
    /// The engine's memory of judged tool files, shared with the checks (T35-R20, ruling T35-E11). Def: T35-12.
    judged: Arc<JudgedTools>,
    /// Where CheckSpace asks for room, the desk the checks share (design part 9.5, T35-R25). Def: T35-13.
    room: Arc<dyn RoomDesk>,
    /// The probe of each (job, title key) Probe ran in this engine run, which Decide reads (design part 5.7 step 11.3).
    probes: Mutex<BTreeMap<(String, String), FfprobeStreams>>,
    /// The data folder's work folder, `<data>\work` (B1 (the worker's folder)). Def: T5-14. Use: T5-15.
    work_root: PathBuf,
    /// The OCR worker step 10 starts (design part 10.7).
    ocr: Option<PathBuf>,
    /// The harness's cap, for tests only (T5-R58).
    ocr_cap_override: Option<Duration>,
    /// The rename File makes into a title's final path, for tests only (`TestHooks::file_rename`); None renames with
    /// `rename_no_replace`. Def: T32-E22. Use: T32-E22.
    file_rename: Option<RenameFn>,
    /// The replacing rename File makes over the job's own file at a title's final path, for tests only
    /// (`TestHooks::file_replace`); None renames with `rename_replacing` (ruling T33-R5). Def: T33-10.
    file_replace: Option<RenameFn>,
    /// Called with the end of the lookup round RunScan started, for tests only (`TestHooks::round_wait`); None waits
    /// for nothing. Def: R29.c2c.
    round_wait: Option<RoundWait>,
    /// Tells the owner thread that the drive of a job's step is struggling, with the job's ID and the step's
    /// generation (`Msg::Struggling`; T35-R12, T35-E9); None tells nobody. Def: T35-9. Use: T35-9.
    struggling: Option<StruggleFn>,
    /// What MakeMenuMap needs from outside the job (SC-2, SC-4, SC-14). Def: the engine step's task 7.
    agent: AgentSeam,
    /// Told what each long step begins and has done, for the expected times (`with_pace`); None tells nobody.
    pace: Option<PaceFn>,
    /// How often a step looks at how far a program is that does not say it by its lines.
    look_every: Duration,
}

/// What a long step says of a piece of its work, for the expected times.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// The piece begins now.
    Began(Work),
    /// The piece is done, or it is not to come any more. `ms` is its run's own time; None: nothing was measured.
    Done { work: Work, ms: Option<u64> },
}

/// What `RealSteps` tells its news: the job's ID, the generation its step was handed at, and the news.
pub type PaceFn = Arc<dyn Fn(&str, u64, News) + Send + Sync>;

/// What sees the news too, for tests only (`TestHooks::news_seen`): the job's ID and the news.
pub(crate) type NewsSeenFn = Arc<dyn Fn(&str, &News) + Send + Sync>;

/// What `RealSteps` tells of a struggling drive: the job's ID and the generation its step was handed at. Def: T35-9.
/// Use: T35-9.
pub(crate) type StruggleFn = Arc<dyn Fn(&str, u64) + Send + Sync>;

/// What RunScan calls, for tests only, once it has started a job's first lookup round, with the job's folder: the
/// receiver gets one `()` when the round has ended, whether its lookups were answered or not, and RunScan goes on when
/// the call returns. Def: R29.c2c. Use: testkit.
pub(crate) type RoundWait = Arc<dyn Fn(&Path, &Receiver<()>) + Send + Sync>;

impl RealSteps {
    /// The runner over the engine's configuration and platform parts (design part 5.2). `java_in_use` holds the last
    /// scan's MSG:3344 verdict (design part 5.4 step 4); the owner keeps the same Arc for Task 26's self-test, which
    /// reads Java use from the last scan (design part 9.4). `makemkv` is the engine's MakeMKV state, which every drive
    /// listing feeds (S79). `judged` is the engine's memory of judged tool files, which the checks share (T35-R20).
    /// `room` is where CheckSpace asks for room, the desk the checks share (T35-R25). `agent` is MakeMenuMap's seam:
    /// the native one, or a test's own (`Harness::set_agent_seam`).
    /// Def: T23, T35-12, T35-13. Use: T23, T26, T35-12, T35-13.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        config: &EngineConfig,
        platform: &Platform,
        http: Arc<dyn HttpTransport>,
        store: Arc<Store>,
        outbox: Outbox,
        promises: Arc<Mutex<Promises>>,
        java_in_use: Arc<Mutex<Option<bool>>>,
        makemkv: Arc<MakeMkv>,
        judged: Arc<JudgedTools>,
        room: Arc<dyn RoomDesk>,
        agent: AgentSeam,
    ) -> RealSteps {
        RealSteps {
            resources: config.resources.clone(),
            limits_override: config.limits_override,
            path_var: config.path_var.clone(),
            processes: Arc::clone(&platform.processes),
            host: Arc::clone(&platform.host),
            shares: Arc::clone(&platform.shares),
            secrets: Arc::clone(&platform.secrets),
            ejector: Arc::clone(&platform.ejector),
            http,
            store,
            outbox,
            promises,
            java_in_use,
            makemkv,
            judged,
            room,
            probes: Mutex::default(),
            work_root: config.data.join(WORK),
            ocr: config.ocr.clone(),
            ocr_cap_override: config.ocr_cap_override,
            file_rename: None,
            file_replace: None,
            round_wait: None,
            struggling: None,
            agent,
            pace: None,
            look_every: LOOK_EVERY,
        }
    }

    /// The runner with `struggling` told of each struggling drive (T35-R12). Def: T35-9. Use: T35-9.
    pub(crate) fn with_struggling(mut self, struggling: StruggleFn) -> RealSteps {
        self.struggling = Some(struggling);
        self
    }

    /// The runner with `pace` told of the news of its long steps.
    pub fn with_pace(mut self, pace: PaceFn) -> RealSteps {
        self.pace = Some(pace);
        self
    }

    /// The runner that looks at how far a program is each time `every` has passed, for tests only
    /// (`TestHooks::look_every`); None is `LOOK_EVERY`.
    pub(crate) fn with_look_every(mut self, every: Option<Duration>) -> RealSteps {
        self.look_every = every.unwrap_or(LOOK_EVERY);
        self
    }

    /// The runner with `rename` in place of `rename_no_replace` for File's renames into a title's final path, for
    /// tests only (`TestHooks::file_rename`). Def: T32-E22. Use: T32-E22.
    pub(crate) fn with_file_rename(mut self, rename: Option<RenameFn>) -> RealSteps {
        self.file_rename = rename;
        self
    }

    /// `from` renamed to `to` by the testkit's rename when one is set, else by `rename_no_replace`; neither replaces a
    /// file at `to`. Def: T32-E22. Use: T32-E22.
    fn rename_into_place(&self, from: &Path, to: &Path) -> io::Result<()> {
        match &self.file_rename {
            Some(rename) => rename(from, to),
            None => rename_no_replace(from, to),
        }
    }

    /// The runner with `replace` in place of `rename_replacing` for File's replacing renames over the job's own file,
    /// for tests only (`TestHooks::file_replace`). Def: T33-10.
    pub(crate) fn with_file_replace(mut self, replace: Option<RenameFn>) -> RealSteps {
        self.file_replace = replace;
        self
    }

    /// The runner whose RunScan calls `wait` with the end of the lookup round it started, for tests only
    /// (`TestHooks::round_wait`). Def: R29.c2c.
    pub(crate) fn with_round_wait(mut self, wait: Option<RoundWait>) -> RealSteps {
        self.round_wait = wait;
        self
    }

    /// `from` renamed over the file at `to` by the testkit's replace when one is set, else by `rename_replacing`. The
    /// caller checks first that the file at `to` is the job's own (`place_with`). Def: T33-10.
    fn replace_into_place(&self, from: &Path, to: &Path) -> io::Result<()> {
        match &self.file_replace {
            Some(replace) => replace(from, to),
            None => rename_replacing(from, to),
        }
    }
}

impl StepRunner for RealSteps {
    fn run(
        &self,
        job: &JobContext,
        action: &Action,
        cancel: CancelToken,
        progress: &(dyn Fn(Option<&str>, f64) + Sync),
    ) -> StepResult {
        let limits = self.limits_override.unwrap_or_else(|| Limits::from_settings(&job.settings));
        let step = Step { steps: self, job, action, id: &job.record.id, cancel, limits, progress };
        // PU5-R10: the one place where both steps are called, so no way out of them is missed.
        let resumable = |outcome: Outcome| Ok(kept_resumable(&job.record, outcome.unwrap_or_else(|early| early)));
        let outcome = match (action, &job.record.state) {
            (Action::Fingerprint, _) => step.fingerprint(),
            (Action::RunScan, _) => step.run_scan(),
            (Action::Plan, _) => step.plan(),
            (Action::CheckSpace, State::Planned { .. }) => step.check_space(),
            (Action::CopyDisc, _) => step.copy_disc(),
            (Action::EmptyCopyDirectory, _) => step.empty_copy_directory(),
            (Action::CheckSpace, State::Decided { .. }) => step.remux_space(),
            (Action::CheckSpace, State::Extracting) => step.extract_space(),
            (Action::RipTitle, _) => resumable(step.or_left_out(step.rip_title())),
            (Action::ExtractTitle, _) => step.or_left_out(step.extract_title()),
            (Action::VerifyFile, State::Ripping) => resumable(step.or_left_out(step.verify_rip())),
            (Action::VerifyFile, State::Extracting) => step.or_left_out(step.verify_extraction()),
            (Action::VerifyFile, State::Remuxing) => step.verify_partial(),
            (Action::Eject, _) => step.eject(),
            (Action::EmptyTitleDirectory, _) => step.empty_title_directory(),
            (Action::Probe, _) => step.probe(),
            (Action::ExtractSubtitleEvidence, _) => step.extract_subtitle_evidence(),
            (Action::MakeMenuMap, _) => step.timed_menu_map(),
            (Action::Decide, _) => step.decide(),
            (Action::Remux, _) => step.remux(),
            (Action::File, _) => step.file(),
            (Action::DeletePartialFile, _) => step.delete_partial_file(),
            (other, state) => {
                Ok(none(format!("{} in {} is not built in this version", action_tag(other), state.as_str())))
            }
        };
        outcome.unwrap_or_else(|early| early)
    }
}

/// `run <name>: <program> <args joined by " ">` (design part 7.1). Def: T5-14. Use: T5-14, T5-15, T5-17.
pub(crate) fn run_line(name: &str, program: &Path, args: &[String]) -> String {
    format!("run {name}: {} {}", program.display(), args.join(" "))
}

/// A run's `<out>.exit.json` for job.log's `ended` lines and the steps' sentences, their one reader of it (T5-R69): its
/// `exit_code`, -1 or absent as None, and its `elapsed_ms`, 0 when absent; None when the file is absent or not JSON.
/// The rip summary copies `rip.txt.exit.json`'s fields as written and does not use it. Def: T5-14. Use: T5-14, T5-15,
/// T5-17.
pub(crate) fn exit_file(out: &Path) -> Option<(Option<i32>, u64)> {
    let exit = read_json(&with_suffix(out, ".exit.json"))?;
    let code = exit["exit_code"].as_i64().filter(|code| *code != -1).and_then(|code| i32::try_from(code).ok());
    Some((code, exit["elapsed_ms"].as_u64().unwrap_or(0)))
}

/// An exit code as the engine's job.log lines and step sentences show it: the number, or `none` (T5-R69); the tools
/// crate's drivers keep their own for their errors. Def: T5-14. Use: T5-14, T5-15, T5-17.
pub(crate) fn code_text(code: Option<i32>) -> String {
    code.map_or_else(|| "none".to_string(), |code| code.to_string())
}

/// `<path>: <error>`, the sentence of a file a step could not read or write (T5-R69). Def: T5-14. Use: T5-14, T5-15,
/// T5-17.
pub(crate) fn shown(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}

/// `ended <name>: exit <code or none> after <elapsed_ms> ms` from `<out>.exit.json`, or `ended <name>: no exit file
/// was written` (design part 7.2). Def: T5-14. Use: T5-14, T5-15, T5-17.
pub(crate) fn ended_line(name: &str, out: &Path) -> String {
    let left_running =
        read_json(&with_suffix(out, ".exit.json")).is_some_and(|exit| exit["left_running"] == json!(true));
    match exit_file(out) {
        Some((code, elapsed_ms)) => ended_text(name, code, elapsed_ms, left_running),
        None => format!("ended {name}: no exit file was written"),
    }
}

/// The job.log line of a run that ended, and of one whose tool was killed and did not end (T35-R31): then `; it could
/// not be ended and still runs` follows.
fn ended_text(name: &str, code: Option<i32>, elapsed_ms: u64, left_running: bool) -> String {
    let stays = if left_running { "; it could not be ended and still runs" } else { "" };
    format!("ended {name}: exit {} after {elapsed_ms} ms{stays}", code_text(code))
}

/// `ended <name>: <error>` for a run that could not be recorded. Def: T5-14. Use: T5-14, T5-15, T5-17.
pub(crate) fn not_run_line(name: &str, error: &io::Error) -> String {
    format!("ended {name}: {error}")
}

/// The piece of `kind` for the title `key` of `plan`, of an extra by the extra's kind: its size is the title's bytes as
/// the scan gives them.
fn title_piece(kind: PaceKind, plan: Option<&Plan>, key: &str) -> Work {
    let kind = if plan.is_some_and(|plan| plan.is_extra(key)) { kind.of_extra() } else { kind };
    let planned = plan.and_then(|plan| plan.titles.iter().find(|planned| planned.key == key));
    Work { kind, title: Some(key.to_string()), size: planned.and_then(|planned| planned.size) }
}

/// The reading of the title `key`, its size the events there are to read.
fn reading_piece(key: &str, events: Option<u64>) -> Work {
    Work { kind: PaceKind::Reading, title: Some(key.to_string()), size: events }
}

/// Whether step 10 runs for the planned title (design part 5.7 step 10): `step10_runs` over the scan title narrowed to
/// `Selection::All`'s streams, less the streams that the rip left out (`removed_scan_streams` over the file's `header`
/// and `rip_log`). Before the title is there it has neither.
pub(crate) fn step10_due(
    scan: &Scan,
    typed: &Disc,
    planned: &PlannedTitle,
    header: Option<&FileHeader>,
    rip_log: Option<&str>,
) -> Result<bool, String> {
    let title = typed.title(planned.title)?;
    let selection = selected_streams(scan, planned.title, Selection::All)?;
    Ok(step10_runs(&rip_title(title, &selection), &removed_scan_streams(title, header, &selection, rip_log)))
}

/// The bytes of the job's disc, as the `meta.json` in `job_dir` has them.
pub(crate) fn disc_bytes(job_dir: &Path) -> Option<u64> {
    read_json(&job_dir.join("meta.json"))?["total_bytes"].as_u64()
}

/// One step of one job: the runner, the job, the action, its cancel token, its limits and the progress callback.
struct Step<'a> {
    steps: &'a RealSteps,
    job: &'a JobContext,
    action: &'a Action,
    id: &'a str,
    cancel: CancelToken,
    limits: Limits,
    progress: &'a (dyn Fn(Option<&str>, f64) + Sync),
}

/// One title of ExtractSubtitleEvidence, before anything of it runs.
struct TitleRuns<'a> {
    planned: &'a PlannedTitle,
    /// The staged file.
    raw: PathBuf,
    runs: Runs,
    /// What an earlier run of the step left.
    state: Staged,
}

/// A file's size and modification time.
type FileStamp = (u64, Option<SystemTime>);

/// What the filing of the extras works with (`Step::file_extras`).
struct ExtrasWork<'a> {
    /// The final path of the plan's first main title, beside which the extras go.
    film: &'a NamedPath,
    /// The scan the plan was made from, or why it cannot be read.
    scan: Result<(Scan, Disc), String>,
    /// By `Tool::as_str`, each tool that an extra has needed so far, or why there is none (`tool_for_extras`).
    tools: RefCell<BTreeMap<&'static str, Result<PathBuf, String>>>,
    /// The job folder's `filing.json`.
    filing: Filing,
    /// Why `filing.json` cannot be written: then no extra is filed, because a stop could file it twice.
    unwritten: Option<String>,
    /// Title key and path of each file of this run: the main titles' final paths, and the extras' so far.
    ours: Vec<(String, String)>,
    /// By path, each foreign file that was read in this filing, so that none is read twice: its size and time before it
    /// was read, and its look. A file of another size or time is another one and is read again.
    looks: RefCell<BTreeMap<String, (FileStamp, Option<FileLook>)>>,
}

/// What was read of the extras before the first of them is filed (`Step::read_extras`), to find what only repeats.
struct Compared {
    /// Each extra whose header could be read.
    rips: Vec<Rip>,
    /// By title key, the checksums of the tracks of each extra that was read.
    sums: BTreeMap<String, Sums>,
    /// The user's answers. None, and nothing is left out, when they cannot be read.
    answers: Option<Answers>,
    /// The languages of the movie or show.
    work: Wanted,
}

impl Compared {
    /// The streams of the extra `key` that are copies of another one, and what job.log says of them.
    fn copies(&self, key: &str) -> (Copies, Option<String>) {
        let rip = self.rips.iter().find(|rip| rip.key == key);
        let (Some(rip), Some(sums), Some(answers)) = (rip, self.sums.get(key), &self.answers) else {
            return (Copies::new(), None);
        };
        let copies = repeats::copies(rip, sums, answers, &self.work);
        let words = repeats::copies_words(rip, &copies);
        (copies, words)
    }

    /// The languages of the subtitles of the extra `key` that the user chose, without `copies`.
    fn chosen_subtitles(&self, key: &str, copies: &Copies) -> Vec<String> {
        let rip = self.rips.iter().find(|rip| rip.key == key);
        let (Some(rip), Some(answers)) = (rip, &self.answers) else { return Vec::new() };
        repeats::chosen_subtitles(rip, copies, answers, &self.work)
    }

    /// Which extras repeat another one, when those of `there` are in the library.
    fn choice(&self, there: &BTreeSet<String>) -> Choice {
        let Some(answers) = &self.answers else { return Choice::default() };
        let read: Vec<(&Rip, &Sums)> =
            self.rips.iter().filter_map(|rip| Some((rip, self.sums.get(&rip.key)?))).collect();
        repeats::choose(&read, there, answers, &self.work)
    }
}

/// An extra that waits for its turn in `Step::file_extras`.
struct OpenExtra<'a> {
    extra: &'a PlannedTitle,
    kind: ExtraKind,
    /// TheDiscDB's name for it, when a file can be called so.
    name: Option<&'a str>,
    /// Its number among the plan's extras without a name.
    number: usize,
}

/// One extra on its way into the library.
struct OneExtra<'a> {
    extra: &'a PlannedTitle,
    /// The names it could have.
    path: &'a dyn Fn(Option<u32>) -> NamedPath,
    /// Whether it has a name of its own.
    named: bool,
    /// The streams that are left out as copies, and what job.log says of them.
    copies: Copies,
    copies_words: Option<String>,
    /// The keys of the extras that repeat it. It takes the place of a file that the job had filed for one of them.
    repeats: Vec<String>,
    /// Only for one whose name comes from an extra that repeats it: the languages of its subtitles that the user chose
    /// (`Step::may_stand_for`).
    borrowed: Option<Vec<String>>,
}

/// What the new file of an extra is made of (`Step::extra_layout`).
struct NewExtra {
    layout: Layout,
    /// The report and the header of the rip.
    staged: VerifyReport,
    header: FileHeader,
    /// How the library's file of this extra may look: first as the new one does, then, when that one leaves out copies,
    /// with every track.
    looks: Vec<FileLook>,
}

/// Why an extra is not filed.
enum NotFiled {
    /// It is left out of this filing, and why. A file the job had filed for it earlier stays.
    LeftOut(String),
    /// The step was cancelled: it is left out too, and the owner thread writes its line in job.log.
    Stopped,
    /// It is left out because the library has the same extra at `at`. The job's earlier file of it is settled.
    NoPlace { why: String, at: String },
    /// A root does not answer: the job waits for it, with this message.
    Lost(String),
}

impl ExtrasWork<'_> {
    /// The file of the extra `key` is at `path`, or about to be, and at no other path of this run.
    fn now_at(&mut self, key: &str, path: &str) {
        self.ours.retain(|(other, _)| other != key);
        self.ours.push((key.to_string(), path.to_string()));
    }

    /// The extra `key` has no file of this run.
    fn forget(&mut self, key: &str) {
        self.ours.retain(|(other, _)| other != key);
        self.filing.remove(key);
    }
}

/// An extra that waits for a root: `lost` says which one does not answer.
fn extra_lost(key: &str, lost: &str) -> NotFiled {
    NotFiled::Lost(format!("{key}: {lost}; the extra was not filed, and the job goes on once the share answers"))
}

impl Step<'_> {
    /// Appends `line` to the job's job.log.
    fn log(&self, line: &str) {
        self.steps.store.job_log(self.id, line);
    }

    /// Tells `news` to whom `with_pace` named.
    fn news(&self, news: News) {
        if let Some(pace) = &self.steps.pace {
            pace(self.id, self.job.generation, news);
        }
    }

    /// Tells that `work` begins now. It goes out before the run's `run` line is written to job.log.
    fn begins(&self, work: &Work) {
        self.news(News::Began(work.clone()));
    }

    /// Tells that `work` is done, in `ms` when that was measured. An extra's rip and extraction are told without the
    /// time in which the disc or its copy was opened (KP6-E26), and without a time when that is not known or was
    /// longer (KP6-E27). Of an extra's final file no time is passed on (KP6-E25): it is small, mostly the program's
    /// start, and would say too much for a movie. The passes are never an extra's, also not while Decide reads one
    /// that an answer made an episode, and the record's plan still calls an extra.
    fn is_over(&self, work: Work, ms: Option<u64>) {
        let is_extra = |key: &String| self.job.record.plan.as_ref().is_some_and(|plan| plan.is_extra(key));
        let ms = match work.kind {
            PaceKind::RipExtra | PaceKind::ExtractExtra => {
                let opening_ms = opening_ms(&self.job.job_dir, work.kind);
                ms.zip(opening_ms).and_then(|(ms, opening_ms)| ms.checked_sub(opening_ms)).filter(|ms| *ms > 0)
            }
            PaceKind::Remux => ms.filter(|_| !work.title.as_ref().is_some_and(is_extra)),
            _ => ms,
        };
        self.news(News::Done { work, ms });
    }

    /// Tells that no pass of the title `key` of `plan` is to come any more, whichever of them ran.
    fn passes_are_over(&self, plan: &Plan, key: &str) {
        for kind in [PaceKind::Subtitles, PaceKind::Levels, PaceKind::Checksums] {
            self.is_over(title_piece(kind, Some(plan), key), None);
        }
        self.is_over(reading_piece(key, None), None);
    }

    /// `find_tool`'s path of `tool` (design part 3.6), when it is a file: a tool the settings name but that is not
    /// there is missing, so its job waits in AwaitingTool (design part 3.7).
    fn tool(&self, tool: Tool) -> Option<PathBuf> {
        let (steps, settings) = (self.steps, &self.job.settings);
        let resources = steps.resources.as_deref();
        let found = find_tool(tool, settings, resources, steps.host.as_ref(), steps.path_var.as_deref());
        found.map(|found| found.path).filter(|path| path.is_file())
    }

    /// `tool`'s path when it is found and not below its minimum (T35-R20): ToolMissing { tool } when it is not found,
    /// and ToolMissing { tool } with sentence 16 when its version is below the minimum, so the job waits in
    /// AwaitingTool in both cases. ffprobe and ffmpeg are judged: a file the engine's memory holds with its
    /// stamp unchanged is not run again; otherwise its version runs on this step's thread, recorded at
    /// `<job folder>/<tool>-version.txt` with its job.log lines, and is judged into the memory. No version, one that
    /// cannot be read and a run that did not complete hold nothing; a cancelled run ends the step as cancelled.
    /// makemkvcon (`check_version`) and java are not judged here. Def: T35-12. Use: T35-12.
    fn usable(&self, tool: Tool) -> Result<PathBuf, StepResult> {
        let path = self.tool(tool).ok_or_else(|| event(Event::ToolMissing { tool }))?;
        if toolver::minimum(tool).is_none() {
            return Ok(path);
        }
        let judged = &self.steps.judged;
        let below = match judged.remembered(&path) {
            Some(below) => below,
            None => {
                let name = format!("{}-version.txt", tool.as_str());
                let out = self.job.job_dir.join(&name);
                let _ = fs::remove_file(with_suffix(&out, ".exit.json"));
                self.started(&name, &path, &version_args());
                let run = judged.judge(tool, &path, || {
                    self.ctx(&no_progress, |ctx| tool_version(ctx, tool, &path, &out))
                });
                match &run {
                    VersionRun::NotRun(error) => self.log(&format!("ended {name}: {error}")),
                    _ => self.ended_from_file(&name, &out),
                }
                self.check_cancel()?;
                below_its_minimum(tool, &run)
            }
        };
        match below {
            Some(sentence) => Err(with(Event::ToolMissing { tool }, sentence)),
            None => Ok(path),
        }
    }

    /// Whether every makemkvcon call gets `--debug` (S45).
    fn debug(&self) -> bool {
        self.job.settings.keep_tuning_evidence
    }

    /// The job's makemkvcon flags with `profile`, a file of the job folder (design part 5.4 step 4).
    fn flags(&self, profile: &str) -> MakemkvFlags {
        let settings = &self.job.settings;
        MakemkvFlags {
            minlength_s: settings.minlength_s,
            cache_mb: settings.cache_mb,
            profile: self.job.job_dir.join(profile),
            debug: self.debug(),
        }
    }

    /// Runs `call` with a ToolCtx over the runner's guard and host, the step's limits and cancel token, no output
    /// callback and `on_progress`.
    fn ctx<R>(&self, on_progress: &(dyn Fn(f64) + Sync), call: impl FnOnce(&ToolCtx) -> R) -> R {
        let on_output = |_: OutputStream, _: &str| {};
        let ctx = ToolCtx {
            guard: self.steps.processes.as_ref(),
            host: self.steps.host.as_ref(),
            limits: &self.limits,
            cancel: self.cancel.clone(),
            on_output: &on_output,
            on_progress,
        };
        call(&ctx)
    }

    /// The job.log line before a run: `run <name>: <program> <args joined by " ">` (design part 7.1).
    fn started(&self, name: &str, program: &Path, args: &[String]) {
        self.log(&run_line(name, program, args));
    }

    /// The job.log line after a run (`ended_text`), from the run.
    fn ended(&self, name: &str, run: &RunResult) {
        self.log(&ended_text(name, run.exit_code, run.elapsed_ms, run.left_running));
    }

    /// `ended` for a driver that gives no RunResult, from the run's `<out>.exit.json` (removed before the run, so it
    /// is this run's); a missing file says so.
    fn ended_from_file(&self, name: &str, out: &Path) {
        self.log(&ended_line(name, out));
    }

    /// The job.log line of a run that could not be recorded.
    fn not_run(&self, name: &str, error: &io::Error) {
        self.log(&not_run_line(name, error));
    }

    /// With `keep_tuning_evidence` on, MakeMKV's debug log saved beside `out` (design part 7.2, S45, S61); a log not
    /// saved only writes `<name>: the MakeMKV debug log was not saved: <reason>`.
    fn keep_debug_log(&self, name: &str, started_unix: u64, out: &Path) {
        if !self.debug() {
            return;
        }
        if let Err(error) = save_debug_log(self.steps.host.as_ref(), started_unix, out) {
            self.log(&format!("{name}: the MakeMKV debug log was not saved: {error}"));
        }
    }

    /// Posts an edit of the job's record, unless the step was cancelled (R22.11). False when cancelled.
    fn post_edit(&self, edit: impl FnOnce(&mut JobRecord) + Send + 'static) -> bool {
        self.steps.outbox.edit_unless(&self.cancel, self.id, edit)
    }

    /// Posts an edit of the title `key`, unless the step was cancelled (R22.11). False when cancelled.
    fn post_title(&self, key: &str, edit: impl FnOnce(&mut TitleRecord) + Send + 'static) -> bool {
        let key = key.to_string();
        self.post_edit(move |record| {
            if let Some(title) = record.titles.iter_mut().find(|title| title.key == key) {
                edit(title);
            }
        })
    }

    /// Posts an edit about an extra once the film is filed, also when the step was cancelled (KP6-R7): the owner thread
    /// takes the posts of such a step when it ended in FileDone, and drops them at a forced stop.
    fn post_for_extra(&self, edit: impl FnOnce(&mut JobRecord) + Send + 'static) {
        self.steps.outbox.edit(self.id, edit);
    }

    /// Posts the edit that makes the title `key` done (`is_done`), unless the step was cancelled (R22.11). In Ripping
    /// the same edit counts the title in `titles_read` (PU5-R4): were it counted before the title is done, VerifyFile
    /// would not find the title just ripped (`next_title`). In Extracting the title was read from the copy, so it is
    /// not counted, and an extra never is (KP6-R6). False when cancelled. Def: PU5-T5. Use: `verify_staged`,
    /// `verify_failed`.
    fn post_done(&self, key: &str, edit: impl FnOnce(&mut TitleRecord) + Send + 'static) -> bool {
        let counted = self.job.record.state == State::Ripping && !self.is_extra(key);
        let key = key.to_string();
        self.post_edit(move |record| {
            if let Some(title) = record.titles.iter_mut().find(|title| title.key == key) {
                edit(title);
                if counted {
                    record.titles_read = record.titles_read.saturating_add(1);
                }
            }
        })
    }

    /// Whether the job's plan calls the title `key` an extra.
    fn is_extra(&self, key: &str) -> bool {
        self.job.record.plan.as_ref().is_some_and(|plan| plan.is_extra(key))
    }

    /// `outcome` of the rip, the extraction or one of their two checks, turned into TitleVerified when it would stop
    /// the job or try again because of an extra (the what-to-keep design, part 9.5): what `left_out_by` says of the
    /// event is left out, the extra the step worked on and, when the next one would end the same way, all later ones.
    /// One posted edit sets `left_out` and adds the notes, then each gets its line in job.log, after the step's own
    /// message. `last` is true when no title is open any more. Every other outcome is unchanged, and so is every
    /// outcome of a main title. A refused post is the cancelled result, with no line. Def: what-to-keep plan 6, T5.
    /// Use: `RealSteps::run`.
    fn or_left_out(&self, outcome: Outcome) -> Outcome {
        let result = outcome.unwrap_or_else(|early| early);
        let Some(leaves) = result.event.as_ref().and_then(left_out_by) else {
            return Ok(result);
        };
        let record = &self.job.record;
        let (plan, at) = if record.state == State::Extracting {
            let plan = self.made_again().ok().map(|(plan, _)| plan);
            let at = plan.as_ref().and_then(|plan| extraction_target(plan, &record.titles)).map(|(at, _)| at);
            (plan, at)
        } else {
            (record.plan.clone(), next_title(record))
        };
        let (Some(plan), Some(at)) = (plan, at) else {
            return Ok(result);
        };
        let key = record.titles[at].key.as_str();
        if !plan.is_extra(key) {
            return Ok(result);
        }
        // An extra is worked on only when every main title is done, so the open extras are all that is left.
        let open = open_extras(&plan, &record.titles);
        let left = if leaves.later_too { open.clone() } else { vec![key.to_string()] };
        let last = open.iter().all(|key| left.contains(key));
        let lines: Vec<String> = left.iter().map(|key| left_out_line(key, leaves.why)).collect();
        if !self.post_edit(leave_out(left, leaves.why)) {
            return Err(cancelled());
        }
        // VerifyFile and the space check have written their sentences themselves.
        let written = *self.action == Action::VerifyFile || result.event == Some(Event::SpaceShort);
        if let Some(message) = result.message.filter(|_| !written) {
            self.log(&format!("{key}: {message}"));
        }
        for line in &lines {
            self.log(line);
        }
        Ok(event(Event::TitleVerified { last }))
    }

    /// The check of the title `key` before its rip or its extraction when `plan` calls it an extra (the what-to-keep
    /// design, part 9.5): the staging root is reached, then asked for the extra's size beside what the movie's remux
    /// still needs there, when the library is on the same volume (`extra_check`, through `with_room`). Before it is
    /// asked, the extra's staging folder `dir` is deleted, so that its first file, which failed its check, does not
    /// count against it (KP6-E13). Err is the step's result: ShareLost, SpaceShort, which `or_left_out` turns into an
    /// extra left out, or `failed` when a file in `dir` is still held, by a MakeMKV that runs or by the share, since
    /// the room cannot be told then (T35-R32, T35-R36). Ok for a main title, whose room the job's own check has asked
    /// for. Def: what-to-keep plan 6, T5. Use: `rip_title`, `extract_title`.
    fn extra_space(
        &self,
        plan: Option<&Plan>,
        key: &str,
        dir: &Path,
        failed: fn(Failure) -> Event,
    ) -> Result<(), StepResult> {
        let settings = &self.job.settings;
        let (Some(plan), Some(staging)) = (plan, settings.staging_root.as_deref()) else {
            return Ok(());
        };
        let Some(extra) = plan.extras().find(|planned| planned.key == key) else {
            return Ok(());
        };
        let shares = self.steps.shares.as_ref();
        let checked = match shares.reach(staging) {
            Reach::Unreachable(why) => SpaceCheck::lost(unreachable(staging, &why)),
            Reach::Reachable => {
                self.makemkv_ended(failed)?;
                // A folder that cannot be deleted for another reason counts, and fails the step when it empties it.
                match delete_folder(&self.steps.shares, dir) {
                    Err(error @ Undeleted::Unanswered(_)) => return Err(self.not_emptied(failed, dir, error)),
                    Ok(()) | Err(Undeleted::Failed(_)) => {}
                }
                let volume = volume_of(shares, staging);
                let shared = library_root(plan, settings).is_some_and(|library| volume_of(shares, library) == volume);
                let movie = if shared { planned_remux_promise(plan) } else { 0 };
                let (bytes, promises) = (extra.size.unwrap_or(0), &self.steps.promises);
                self.with_room(staging, &mut || {
                    extra_check(bytes, movie, PromisedStep::Rip, staging, shares, promises, self.id)
                })
            }
        };
        match checked.event {
            Event::SpaceOk => Ok(()),
            _ => Err(self.space_result(checked)),
        }
    }

    /// Err(cancelled) once the step's CancelToken is raised.
    fn check_cancel(&self) -> Result<(), StepResult> {
        if self.cancel.is_cancelled() {
            Err(cancelled())
        } else {
            Ok(())
        }
    }

    /// The scan the plan was made from, `<job_dir>/scan.txt`, read with replacement and typed.
    fn planned_scan(&self) -> Result<(Scan, Disc), String> {
        let path = self.job.job_dir.join("scan.txt");
        let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let scan = parse(&String::from_utf8_lossy(&bytes));
        let typed = disc(&scan).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok((scan, typed))
    }

    /// The drive listing before a makemkvcon call (design part 5.4 step 1): recorded as `drive-list.txt` at the job's
    /// first listing and as `drive-list-<n>.txt` after it (RP-1), with the job.log line `drive listing <n>: <drive> is
    /// index <index>`. Its (version, licence code) is observed into the engine's MakeMKV state (S79), unless the step
    /// was cancelled. While another `makemkvcon` runs, the listing is refused and gives `failed(ToolMissing)`, so the
    /// job waits for its end; so does a listing that was killed and is still there (T35-R32). A listing the exit wait
    /// killed after its final message gives `failed(Unknown)` with `EXIT_WAIT_PASSED`, the process not having exited
    /// (design part 5.3, spec 10.4), and one a limit killed `LISTING_PAST_LIMIT`, read from the listing's `kill`
    /// (review round 1 of pull request 3, R31). A listing that printed no line for `stall_timeout_s` gives
    /// `failed(Unknown)` with `LISTING_SILENT` (T35-R9, T35-E8). A listing with no DRV line for the job's drive gives
    /// `failed(Unknown)` with `MakeMKV's drive listing has no drive <drive>` (RP-2). A job's listing has no time limit
    /// (S57; Ruling W20 bounds only the checks).
    fn listing(&self, program: &Path, failed: fn(Failure) -> Event) -> Result<(u32, RunSummary), StepResult> {
        let drive = self.job.record.drive.as_str();
        if drive.is_empty() {
            // `drive_index` with an empty id would match an empty DRV slot (Task 13's carried note).
            return Err(unknown(failed, "the job names no drive"));
        }
        let dir = &self.job.job_dir;
        let n = if dir.join("drive-list.txt").is_file() { highest_numbered(dir, "drive-list").max(1) + 1 } else { 1 };
        let name = if n == 1 { "drive-list.txt".to_string() } else { format!("drive-list-{n}.txt") };
        let out = dir.join(&name);
        self.started(&name, program, &drive_list_args(self.debug()));
        let listed = self.ctx(&no_progress, |ctx| list_drives(ctx, program, self.debug(), drive, &out, None));
        let listing = match listed {
            Ok(listing) => listing,
            Err(error) => {
                self.not_run(&name, &error);
                return Err(match refused(error) {
                    Ok((failure, message)) => with(failed(failure), message),
                    Err(error) => unknown(failed, format!("the drive listing could not run: {error}")),
                });
            }
        };
        self.ended(&name, &listing.run);
        self.keep_debug_log(&name, listing.run.started_unix, &out);
        self.check_cancel()?;
        let summary = &listing.summary;
        self.steps.makemkv.observe(summary.version.clone(), summary.licence.as_ref().map(|message| message.code));
        // A listing killed at its limit or for silence can hold only some of the drives, so it names none.
        if !matches!(listing.kill, Kill::Limit | Kill::NoLine) {
            self.steps.makemkv.drives_listed(&summary.drives);
        }
        let ended = match listing.kill {
            Kill::ExitWait => Some(EXIT_WAIT_PASSED),
            Kill::Limit => Some(LISTING_PAST_LIMIT),
            Kill::NoLine => Some(LISTING_SILENT),
            // Only a rip and a copy are killed for silence, a lost share or read errors.
            Kill::None | Kill::LineKill | Kill::Cancel | Kill::Silence | Kill::ShareLost | Kill::ReadErrors => None,
        };
        if let Some(why) = ended {
            // The next listing would be refused because of this one, so the job waits for its end (T35-R32).
            return Err(if listing.run.left_running {
                let waits = Failure { class: FailureClass::ToolMissing, output: None };
                with(failed(waits), format!("{why}; {MAKEMKV_STAYS}"))
            } else {
                unknown(failed, why)
            });
        }
        match listing.index {
            Some(index) => {
                self.log(&format!("drive listing {n}: {drive} is index {index}"));
                Ok((index, listing.summary))
            }
            None => Err(unknown(failed, format!("MakeMKV's drive listing has no drive {drive}"))),
        }
    }

    /// Asked before a step touches the files of a title or a copy (T35-R32): Err is the step's result while a MakeMKV
    /// runs, as `listing` gives it. A `makemkvcon` that Windows could not end holds a file in the folder that the step
    /// would empty, and the step would fail on that file.
    fn makemkv_ended(&self, failed: fn(Failure) -> Event) -> Result<(), StepResult> {
        match makemkv_runs(self.steps.host.as_ref()) {
            Some((failure, message)) => Err(with(failed(failure), message)),
            None => Ok(()),
        }
    }

    /// A scan of `source`, the drive's `disc:` index or a copy's folder, into `<job_dir>/<name>` (design part 5.4 step
    /// 4; T36-R12 for a copy), recorded with its job.log lines. Def: T23; T36-7 takes `source`.
    fn scan_into(&self, name: &str, program: &Path, flags: &MakemkvFlags, source: Source) -> io::Result<ScanOutcome> {
        let out = self.job.job_dir.join(name);
        let _ = fs::remove_file(with_suffix(&out, ".exit.json"));
        self.started(name, program, &scan_args(flags, source));
        let started_unix = self.steps.host.now_unix();
        let scanned = self.ctx(&no_progress, |ctx| scan(ctx, program, flags, source, &out));
        match &scanned {
            Ok(_) => self.ended_from_file(name, &out),
            Err(error) => self.not_run(name, error),
        }
        self.keep_debug_log(name, started_unix, &out);
        scanned
    }

    /// Fingerprint, for a job a restart left in Detected (design parts 5.2, 5.4 step 2): the recording written again
    /// with `snapshot_aside`, into a fresh folder that replaces the job folder's snapshot only when the fingerprint is
    /// the job's (engine.md:587), so a different disc leaves the job's recording as it was; the same fingerprint gives
    /// FingerprintDone, anything else FingerprintFailed { Unknown } with `snapshot_aside`'s message. After a recording
    /// put in place, and before FingerprintDone, the job keeps the disc's menu files as `menu_keep` says, with the
    /// job's own settings and the step's cancel token, as the new job's recording does; it never changes the result
    /// (plan: agent mode step 3, KF-9, KF-10).
    fn fingerprint(&self) -> Outcome {
        let failed = |failure| Event::FingerprintFailed { failure };
        let Some(root) = &self.job.drive_root else {
            return Ok(unknown(failed, "the disc is in no drive"));
        };
        let host = self.steps.host.as_ref();
        let label = host.volume_label(root).unwrap_or_default();
        match snapshot_aside(root, &label, &self.job.job_dir, host.now_unix(), &self.job.record.fingerprint) {
            Ok(()) => {
                let report = keep_for_job(root, &self.job.job_dir, &self.job.settings, &self.cancel);
                hand_over(report, &self.cancel, |line| self.log(line), |edit| {
                    self.post_edit(edit);
                });
                Ok(event(Event::FingerprintDone))
            }
            Err(message) => Ok(unknown(failed, message)),
        }
    }

    /// When the job's book has no lookup yet, the first round starts beside the scan (design parts 5.4 step 3, 8.2);
    /// a book a running round holds already has its round. Under the testkit's `round_wait` the scan waits for that
    /// round's end here, before any tool's limit starts to count (Ruling R29.c2c); the engine itself never waits.
    fn start_lookups(&self) {
        let empty = match self.job.lookups.try_lock() {
            Ok(book) => book.states.is_empty(),
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().states.is_empty(),
            Err(TryLockError::WouldBlock) => false,
        };
        if empty {
            let steps = self.steps;
            let (ended, end) = channel();
            spawn_round(
                self.job.job_dir.clone(),
                Arc::clone(&self.job.lookups),
                Arc::clone(&steps.http),
                steps.secrets.get("tmdb_token"),
                steps.host.local_date(),
                Arc::clone(&steps.store),
                Box::new(move |_| {
                    let _ = ended.send(());
                }),
            );
            if let Some(wait) = &steps.round_wait {
                wait(&self.job.job_dir, &end);
            }
        }
    }

    /// RunScan (design parts 5.2, 5.4 steps 1, 3 and 4). No makemkvcon, then no ffprobe, gives ToolMissing for that
    /// tool before the drives are listed, the lookups start or the job profile is written: without ffprobe no disc is
    /// started (spec 10.2; review round 1, V8; FM-11), since VerifyFile is the first to run it, after a rip.
    /// A scan killed past `scan_timeout_min` or for printing no line for `stall_timeout_s` takes one retry after a
    /// fresh listing; a second kill fails the job as `Unknown`, its sentence followed by ` twice` when both kills were
    /// the same and by `, after one retry` otherwise (RP-5, T35-R9, sentence 9).
    fn run_scan(&self) -> Outcome {
        let failed = |failure| Event::ScanFailed { failure };
        let record = &self.job.record;
        let job_dir = &self.job.job_dir;
        let Some(makemkvcon) = self.tool(Tool::Makemkvcon) else {
            return Ok(event(Event::ToolMissing { tool: Tool::Makemkvcon }));
        };
        self.usable(Tool::Ffprobe)?;
        let noted = record.notes.iter().any(|noted| noted.note == Note::LabelRuleUnavailable);
        if self.tool(Tool::Java).is_none() && !noted {
            self.check_cancel()?;
            self.steps.outbox.feed_first(self.id, Event::ToolMissing { tool: Tool::Java });
        }
        self.start_lookups();
        if !job_dir.join(JOB_PROFILE_FILE).is_file() {
            // RP-3: a makemkvcon without its appdata.tar is an incomplete install.
            let written = write_job_profile(&makemkvcon, job_dir, self.id, ALL_TRACKS_SELECTION, JOB_PROFILE_FILE);
            if let Err(error) = written {
                return Ok(with(Event::ToolMissing { tool: Tool::Makemkvcon }, error));
            }
        }
        let mut profile = record.profile.clone();
        // The first kill's sentence once the scan took its one retry (RP-5, T35-R9).
        let mut retried: Option<String> = None;
        loop {
            let (index, summary) = self.listing(&makemkvcon, failed)?;
            self.check_version(&makemkvcon, &summary)?;
            let scanned = self.scan_into("scan.txt", &makemkvcon, &self.flags(&profile), Source::Disc(index));
            self.check_cancel()?;
            match scanned {
                Err(error) => return Ok(unknown(failed, format!("the scan could not run: {error}"))),
                Ok(ScanOutcome::Done { summary, .. }) => {
                    let version = summary.version.as_deref().unwrap_or("version unknown");
                    self.log(&format!("scan: MakeMKV {version}; java in use: {}", summary.java));
                    *lock(&self.steps.java_in_use) = Some(summary.java);
                    return Ok(event(Event::ScanDone));
                }
                Ok(ScanOutcome::ProfileRejected { text }) if profile == JOB_PROFILE_FILE => {
                    // L4, L5: one fallback only, named by every later call of the job.
                    let written =
                        write_job_profile(&makemkvcon, job_dir, self.id, FALLBACK_SELECTION, FALLBACK_PROFILE_FILE);
                    if let Err(error) = written {
                        return Ok(unknown(failed, format!("MakeMKV rejected {JOB_PROFILE_FILE}: {text}; {error}")));
                    }
                    if !self.post_edit(|record| record.profile = FALLBACK_PROFILE_FILE.to_string()) {
                        return Err(cancelled());
                    }
                    self.log(&format!("MakeMKV rejected {JOB_PROFILE_FILE}: {text}"));
                    profile = FALLBACK_PROFILE_FILE.to_string();
                }
                Ok(ScanOutcome::ProfileRejected { text }) => {
                    return Ok(unknown(failed, format!("MakeMKV rejected the fallback profile: {text}")));
                }
                Ok(ScanOutcome::Failed { message, .. }) if killed_scan(&message) => match retried {
                    None => {
                        // RP-5, S58, T35-R9: the engine lists the drives again and scans once more into the same
                        // scan.txt.
                        self.log(&format!("scan.txt: {message}; the drives are listed and the disc scanned once more"));
                        retried = Some(message);
                    }
                    // Sentence 9: the second kill of one scan.
                    Some(first) if first == message => return Ok(unknown(failed, format!("{message} twice"))),
                    Some(_) => return Ok(unknown(failed, format!("{message}, after one retry"))),
                },
                Ok(ScanOutcome::Failed { failure, message }) => return Ok(with(failed(failure), message)),
            }
        }
    }

    /// The listing's MakeMKV version against `makemkv_min_version` (design part 3.7, spec 9.1): below it gives
    /// ToolMissing { Makemkvcon } with `<tool file stem> is version <found>, below makemkv_min_version <setting>`
    /// (PF-24); no version only writes a job.log line.
    fn check_version(&self, program: &Path, summary: &RunSummary) -> Result<(), StepResult> {
        let Some(found) = summary.version.as_deref() else {
            self.log("the drive listing printed no MakeMKV version");
            return Ok(());
        };
        let minimum = &self.job.settings.makemkv_min_version;
        match (version_of(found), version_triple(minimum)) {
            (Some(have), Some(need)) if have < need => {
                let stem = program.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
                let message = format!("{stem} is version {found}, below makemkv_min_version {minimum}");
                Err(with(Event::ToolMissing { tool: Tool::Makemkvcon }, message))
            }
            _ => Ok(()),
        }
    }

    /// Plan (design part 5.4 step 5, S30): the job's stale TMDb copies fetched again first, unless a running round
    /// holds the book (Ruling T4-R9; one that cannot be fetched gives PlanFailed { Unknown } with `refetch_stale`'s
    /// sentences, read with `for_plan`, so a season still owed never fails it, Ruling RR1-R2a); then
    /// `core::plan::plan` over the scan, the book as it stands (R23.1: a book a
    /// running round holds counts as empty, so every lookup is pending) and the remembered decision, persisted with
    /// one TitleRecord per planned title, and PlanDone with the plan's mode, so a plan in copy mode goes on to its copy
    /// (design part 10 of phase 3; T36-7 replaces P1's PlanFailed). The data
    /// folder's remembered decision is copied to `<job>/remembered.json`; when there is none, when it is refused, or
    /// when the copy cannot be written (`<path>: <error>` in job.log), a copy an earlier Plan of the job left there is
    /// removed, so the job folder never holds a remembered file the plan did not use, unless that copy can be neither
    /// replaced nor removed, both errors then in job.log (review round 1, the prerequisite of V14; the final review's
    /// C7). The stored season sessions are handed to the planner as they are, each file that does not read named in
    /// engine.log (sentence 11), and those of the plan's show copied to `<job>/sessions.json` (`copy_sessions`;
    /// phase 4 design, part 7.3; T42-R10, T42-R11).
    fn plan(&self) -> Outcome {
        let failed = |failure| Event::PlanFailed { failure };
        let record = &self.job.record;
        let (_, typed) = self.planned_scan().map_err(|error| unknown(failed, error))?;
        let inputs = chain_inputs(&self.job.job_dir).map_err(|error| unknown(failed, error))?;
        // A running round is fetching fresh copies, and Plan then counts the book empty (R23.1).
        if !matches!(self.job.lookups.try_lock(), Err(TryLockError::WouldBlock)) {
            // A season still owed is a pending lookup, which the plan reads as lookup-pending (Ruling RR1-R2a).
            self.refetch_copies(record.plan.as_ref()).for_plan().map_err(|reason| unknown(failed, reason))?;
        }
        let book = match self.job.lookups.try_lock() {
            Ok(book) => book.clone(),
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().clone(),
            Err(TryLockError::WouldBlock) => LookupBook::default(),
        };
        let remembered = match self.steps.store.remembered(&record.fingerprint) {
            Ok(Some((remembered, bytes))) => {
                let path = self.job.job_dir.join("remembered.json");
                if let Err(error) = write_atomic(&path, &bytes) {
                    self.log(&format!("{}: {error}", path.display()));
                    // An older copy left in place would hand Decide overrides this plan did not use (C7).
                    self.drop_remembered_copy();
                }
                Some(remembered)
            }
            Ok(None) => {
                self.drop_remembered_copy();
                None
            }
            Err(error) => {
                self.steps.store.log(&format!("{}: the remembered decision is refused: {error}", self.id));
                self.drop_remembered_copy();
                None
            }
        };
        // T42-R10, T42-R11: every stored session, as it is; the planner releases this disc's own entries (T42-R7).
        let stored = self.steps.store.sessions();
        for (id, error) in &stored.unreadable {
            self.steps.store.log(&format!("sessions: {id}.json is not read: {error}"));
        }
        let planned = plan(&PlanInputs {
            disc: &typed,
            fingerprint: Some(&record.fingerprint),
            disc_id: record.disc_id.as_deref(),
            lookups: book.lookup_inputs(inputs.name.as_ref()),
            remembered: remembered.as_ref(),
            overrides: None,
            earlier: None,
            sessions: &stored.sessions,
            library: &LibraryFacts::default(),
            settings: &self.job.settings,
        })
        .map_err(|error| unknown(failed, error))?;
        self.copy_sessions(&planned, &stored.sessions);
        let mode = planned.mode;
        let titles: Vec<TitleRecord> = planned.titles.iter().map(new_title).collect();
        if !self.post_edit(move |record| {
            record.plan = Some(planned);
            record.titles = titles;
        }) {
            return Err(cancelled());
        }
        Ok(event(Event::PlanDone { mode }))
    }

    /// The job's stale TMDb copies fetched again before Plan or Decide reads them (design parts 8.4, 5.10; Ruling
    /// T4-R9): `refetch_stale` with the runner's transport, `tmdb_token` and local date, each of its `log_lines` (a
    /// copy or an owed season fetched again) written in job.log; Plan reads the result with `for_plan`, Decide with
    /// `for_decide` (PR #15 review round 1, R2 follow-up, Ruling RR1-R2a).
    fn refetch_copies(&self, plan: Option<&Plan>) -> Refetched {
        let steps = self.steps;
        let token = steps.secrets.get("tmdb_token");
        let today = steps.host.local_date();
        let job = self.job;
        // Plan and Decide never wait on a round (Ruling RR1-R2b).
        let (lookups, http) = (&job.lookups, steps.http.as_ref());
        let refetched = refetch_stale(&job.job_dir, plan, lookups, http, token.as_deref(), &today, OwedCheck::TryLock);
        for line in refetched.log_lines() {
            self.log(&line);
        }
        refetched
    }

    /// Removes `<job>/remembered.json`, the copy an earlier Plan of the job made, when it is there; a removal that
    /// fails writes `<path>: <error>` in job.log (review round 1, the prerequisite of V14).
    fn drop_remembered_copy(&self) {
        self.drop_job_file("remembered.json");
    }

    /// Writes `<job>/sessions.json` (phase 4 design, part 7.3; T42-R10): the stored sessions of the plan's show as Plan
    /// read them and handed them to the planner, in show and season order, as
    /// `{"format": "lazymkv sessions v1", "sessions": [...]}`, the layout `--sessions` reads in a replay. A plan that
    /// is not TV, or names no TMDb show, leaves no file: an older one is removed. A write that fails is
    /// `<path>: <error>` in job.log and the older copy is removed; nothing fails the step (Z4-2).
    fn copy_sessions(&self, planned: &Plan, sessions: &[SeasonSession]) {
        /// The job folder's sessions.json.
        #[derive(serde::Serialize)]
        struct Copy<'a> {
            format: &'static str,
            sessions: Vec<&'a SeasonSession>,
        }
        let show = planned.identity.tmdb.filter(|tmdb| planned.kind == Kind::Tv && tmdb.kind == TmdbKind::Tv);
        let Some(show) = show else {
            self.drop_job_file(SESSIONS_COPY);
            return;
        };
        let copy = Copy {
            format: SESSIONS_FILE_FORMAT,
            sessions: sessions.iter().filter(|session| session.show_id == show.id).collect(),
        };
        let path = self.job.job_dir.join(SESSIONS_COPY);
        let written = serde_json::to_vec_pretty(&copy).map_err(io::Error::from).and_then(|mut bytes| {
            bytes.push(b'\n');
            write_atomic(&path, &bytes)
        });
        if let Err(error) = written {
            self.log(&format!("{}: {error}", path.display()));
            // An older copy left in place would hand a replay sessions this plan was not given.
            self.drop_job_file(SESSIONS_COPY);
        }
    }

    /// Removes `<job>/<name>` when it is there; a removal that fails writes `<path>: <error>` in job.log.
    fn drop_job_file(&self, name: &str) {
        let path = self.job.job_dir.join(name);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => self.log(&format!("{}: {error}", path.display())),
            _ => {}
        }
    }

    /// CheckSpace's result from a check (design part 6.1, "the error says which"; review round 1, V15): with a
    /// sentence, the job.log line `check space: <sentence>` and the event carrying it, so the record, the waiting
    /// notification and job.log name the root and why. A SpaceShort carries sentence 15, how much room is missing
    /// (design part 9.5, T35-R26; this reverses the final review's N1 of review round 1). Otherwise the event alone.
    /// Called once the `Promises` guard is dropped.
    fn space_result(&self, checked: SpaceCheck) -> StepResult {
        match checked.why {
            Some(why) => {
                self.log(&format!("check space: {why}"));
                with(checked.event, why)
            }
            None => event(checked.event),
        }
    }

    /// `check` through `with_room` (design part 9.5, T35-R25): while it is short on the volume of `root`, the rips of
    /// filed jobs go first, oldest filing first, with sentences 18 and 19 in job.log and engine.log. The step's cancel
    /// token is read before each ask (ruling T35-E26). `root` is the staging root, or for an extra's remux the library
    /// root: no rip goes for a library on a volume of its own, since the owner grants only rips on the volume that is
    /// asked for.
    fn with_room(&self, root: &str, check: &mut dyn FnMut() -> SpaceCheck) -> SpaceCheck {
        let store = &self.steps.store;
        let log = |job: Option<&str>, line: String| match job {
            Some(id) => store.job_log(id, &line),
            None => store.log(&line),
        };
        let volume = volume_of(self.steps.shares.as_ref(), root);
        let cancelled = || self.cancel.is_cancelled();
        with_room(self.steps.room.as_ref(), self.id, &volume, check, &log, &cancelled)
    }

    /// CheckSpace in Planned (design part 5.8): `rip_check_reached` of the plan's rip and remux promises, staging
    /// against the library root of the plan's kind, its result through `space_result`. An unset `staging_root` gives
    /// ShareLost saying so. Each root is reached once (review round 1 of pull request 3, R33): staging first, then
    /// `make_root` of staging, which makes it when only its last folder is missing (design part 6.2, Ruling W15), then
    /// the library root. A root that does not answer gives ShareLost with `<root> is unreachable: <why>`, and a staging
    /// root that cannot be made ShareLost with `make_root`'s sentence; nothing after it is reached. Each root's job.log
    /// line `share access for <root>: <access>`, when `access` reports one, follows its own root's reach, so job.log
    /// names only accesses this check used (design parts 6.1, 7.1; review round 1 of pull request 3, R11). Every share
    /// read runs here, on the step's thread, before `rip_check_reached` locks the promises (engine.md:584). The check
    /// runs through `with_room`, so while it is short on the staging volume the rips of filed jobs go first (design
    /// part 9.5, T35-R25); a root that does not answer is ShareLost before any room is asked for. A plan in copy mode
    /// chooses no title before the copy, so its check reaches staging alone and asks it for the disc's size plus 2
    /// percent, promised as Rip; the library is neither reached nor checked (`planned_check`, T36-R14).
    fn check_space(&self) -> Outcome {
        let record = &self.job.record;
        let Some(plan) = &record.plan else {
            return Ok(none("the job has no plan"));
        };
        let settings = &self.job.settings;
        let Some(staging) = settings.staging_root.as_deref() else {
            return Ok(self.space_result(SpaceCheck::lost("staging_root is unset".to_string())));
        };
        let library = match plan.mode {
            Mode::Direct => library_root(plan, settings),
            Mode::Copy => None,
        };
        let disc_size = disc_bytes(&self.job.job_dir).unwrap_or(0);
        self.check_cancel()?;
        let shares = self.steps.shares.as_ref();
        let reached = |root: &str| match shares.reach(root) {
            Reach::Unreachable(why) => Err(unreachable(root, &why)),
            Reach::Reachable => {
                if let Some(access) = shares.access(root) {
                    self.log(&format!("share access for {root}: {access}"));
                }
                Ok(())
            }
        };
        let ready = reached(staging).and_then(|()| make_root(staging)).and_then(|()| library.map_or(Ok(()), reached));
        let checked = match ready {
            Err(sentence) => SpaceCheck::lost(sentence),
            Ok(()) => self.with_room(staging, &mut || {
                planned_check(plan, disc_size, staging, library, shares, &self.steps.promises, self.id)
            }),
        };
        Ok(self.space_result(checked))
    }

    /// The staging folder of the title `key` (design part 5.6 step 6): `staged_dir` of the record's plan and the
    /// title's record, so `<staging>/<job id>/extract/<key>` for a title extracted from the copy and
    /// `<staging>/<job id>/rip/<key>` otherwise (T36-R18). A key with no record is under `rip`. Changed: T36-10.
    fn rip_dir(&self, key: &str) -> Option<PathBuf> {
        let staging = self.job.settings.staging_root.as_deref()?;
        let record = &self.job.record;
        Some(match record.titles.iter().find(|title| title.key == key) {
            Some(title) => staged_dir_of(staging, self.id, record.plan.as_ref(), title),
            None => Path::new(staging).join(self.id).join("rip").join(key),
        })
    }

    /// `title_log` of this job.
    fn title_log(&self, key: &str) -> Option<String> {
        title_log(&self.job.job_dir, key)
    }

    /// The staging share's health as `classify_title_failure` reads it (design part 5.6 step 6): whether `reach` finds
    /// the staging root reachable, with sentence 13 when it does not (OR-5), and whether its free space reads as below
    /// `OUT_OF_SPACE` (R23.6), read only from a share that answered (`staging_health_of`; review round 1 of pull request
    /// 3, R34).
    fn staging_health(&self) -> StagingHealth {
        let staging = self.job.settings.staging_root.as_deref().unwrap_or_default();
        staging_health_of(self.steps.shares.as_ref(), staging)
    }

    /// The result of a step that could not empty `dir`, a folder of this job on staging, before it writes there. The
    /// share is probed once, after the failure, on this worker thread.
    /// - After an error: `failed` classed by the share check (`staging_write_failure`).
    /// - After a deletion that did not answer: `failed` of a lost share, as for a listing that did not answer
    ///   (T35-E28), so the job waits and no extra is left out. While the share answers, the message ends in
    ///   `SHARE_HOLDS_A_FILE`, so the user does not read that the share is gone.
    ///
    /// Def: T35-R36.
    fn not_emptied(&self, failed: impl FnOnce(Failure) -> Event, dir: &Path, error: Undeleted) -> StepResult {
        let (health, message) = (self.staging_health(), error.shown(dir));
        if matches!(error, Undeleted::Failed(_)) {
            let (failure, message) = staging_write_failure(health, message);
            return with(failed(failure), message);
        }
        let why = health.unanswered.unwrap_or_else(|| SHARE_HOLDS_A_FILE.to_string());
        with(failed(SHARE_LOST), format!("{message}; {why}"))
    }

    /// The first of `roots` that is set and does not answer `reach`, asked in order, as sentence 13; None when every
    /// root that is set answers (T35-R14). Def: T35-10. Use: T35-10.
    fn lost_root(&self, roots: &[Option<&str>]) -> Option<String> {
        roots.iter().flatten().find_map(|root| match self.steps.shares.reach(root) {
            Reach::Unreachable(why) => Some(root_unanswered(root, &why)),
            Reach::Reachable => None,
        })
    }

    /// A tool or file error of a step, classed after it by `reach` of the roots the step uses (T35-R14): with a root
    /// lost, `failed` of Output with ShareUnreachable and `<message>; <sentence 13>`; otherwise `failed(Unknown)` with
    /// `message`. Def: T35-10. Use: T35-10.
    fn share_or_unknown(&self, failed: fn(Failure) -> Event, roots: &[Option<&str>], message: String) -> StepResult {
        share_checked(failed, message, || self.lost_root(roots))
    }

    /// A bounded listing's error as the step's result (design part 9.3; T35-E28): a listing that did not answer
    /// within the share limit is `failed` of Output with ShareUnreachable at once, its sentence (sentence 17 in it) as
    /// the message, and no `reach` is asked; any other error is `share_or_unknown`. Def: whole-branch review B1.
    fn unlisted(&self, failed: fn(Failure) -> Event, roots: &[Option<&str>], error: Unlisted) -> StepResult {
        if error.timed_out {
            return with(failed(SHARE_LOST), error.message);
        }
        self.share_or_unknown(failed, roots, error.message)
    }

    /// `unit_result` of `error` for the staging root: a unit's `Failed` is classed by `reach` of `staging_root`.
    fn unit_end(&self, error: UnitError) -> StepResult {
        let staging = self.job.settings.staging_root.as_deref();
        unit_result(error, || self.staging_health(), || self.lost_root(&[staging]))
    }

    /// RipTitle (design part 5.6 step 6): the title `next_title` gives (PU5-R3), its earlier attempt moved aside, its
    /// staging folder emptied, then the listing and the rip, with the index guard's rescan and remap up to the third
    /// mismatch; each stopped run but the last keeps its output under its own name (`keep_stopped`). With no title left
    /// to try, before any tool is looked for: DiscUnfinished while a title is not done (PU5-R1), else no event. No
    /// makemkvcon, then no ffprobe, gives ToolMissing for that tool before any file is touched, so no title is ripped
    /// that VerifyFile could not check (spec 10.2; review round 1, V8; FM-11). Then an extra gets its own space check
    /// (`extra_space`). A staging folder that cannot be emptied or made gives TitleRipFailed classed by the share
    /// check, `staging_write_failure` (review round 1, V5 and RR1-8), with `<folder>: <error>`. A rip that ended on
    /// read errors is `title_unread`'s, so the job goes on; a rip that failed with another class, and any failure of
    /// the rescan (PU5-R14), gives TitleRipFailed with its class. A drive the rip marks as struggling writes sentence
    /// 20 or 21 to job.log and is told to the owner thread, once per kind and run (T35-R12).
    fn rip_title(&self) -> Outcome {
        let failed = |failure| Event::TitleRipFailed { failure };
        let record = &self.job.record;
        let Some(at) = next_title(record) else {
            let ripped = record.titles.iter().all(is_done);
            return Ok(if ripped { none("every planned title is ripped") } else { event(Event::DiscUnfinished) });
        };
        let title = &record.titles[at];
        let key = title.key.as_str();
        let Some(makemkvcon) = self.tool(Tool::Makemkvcon) else {
            return Ok(event(Event::ToolMissing { tool: Tool::Makemkvcon }));
        };
        self.usable(Tool::Ffprobe)?;
        let rip_dir = self.rip_dir(key).ok_or_else(|| unknown(failed, "staging_root is unset"))?;
        let (_, typed) = self.planned_scan().map_err(|error| unknown(failed, error))?;
        let planned = typed.title(title.scan_title).map_err(|error| unknown(failed, error))?;
        self.extra_space(record.plan.as_ref(), key, &rip_dir, failed)?;
        let key_dir = self.job.job_dir.join(key);
        if attempt_left(&key_dir, "rip.txt") {
            self.move_aside(&key_dir).map_err(|error| unknown(failed, error))?;
        }
        let flags = self.flags(&record.profile);
        let health = || self.staging_health();
        // T35-R12: each kind of struggle is written to job.log and told to the owner once per run.
        let (stalled, erring) = (AtomicBool::new(false), AtomicBool::new(false));
        let rate = self.limits.read_error_rate;
        let struggling = |struggle: Struggle| {
            let (told, why) = match struggle {
                Struggle::NoProgress => (&stalled, "no progress for stall_timeout_s".to_string()),
                Struggle::ReadErrors => (&erring, format!("more than {rate} read errors in a minute")),
            };
            if !told.swap(true, Ordering::SeqCst) {
                self.log(&format!("{key}: the drive is struggling: {why}"));
                if let Some(tell) = &self.steps.struggling {
                    tell(self.id, self.job.generation);
                }
            }
        };
        let watch = RipWatch { staging: &health, struggling: &struggling };
        let on_progress = |fraction: f64| (self.progress)(Some(key), fraction);
        let out = key_dir.join("rip.txt");
        let name = format!("{key}/rip.txt");
        let piece = title_piece(PaceKind::Rip, record.plan.as_ref(), key);
        let mut index = title.rip_index.unwrap_or(title.scan_title);
        let mut moved = 0;
        loop {
            stalled.store(false, Ordering::SeqCst);
            erring.store(false, Ordering::SeqCst);
            self.makemkv_ended(failed)?;
            if let Err(error) = empty_folder(&self.steps.shares, &rip_dir) {
                return Ok(self.not_emptied(failed, &rip_dir, error));
            }
            let (drive, _) = self.listing(&makemkvcon, failed)?;
            let started_ms = self.steps.host.now_ms();
            if !self.post_title(key, move |title| title.rip_started_ms = Some(started_ms)) {
                return Err(cancelled());
            }
            if moved > 0 {
                self.keep_stopped(key, "rip.txt");
            }
            self.begins(&piece);
            self.started(&name, &makemkvcon, &rip_args(&flags, Source::Disc(drive), index, &rip_dir));
            let ripped = self.ctx(&on_progress, |ctx| {
                rip(ctx, &makemkvcon, &flags, Source::Disc(drive), index, planned.source(), &rip_dir, &out, &watch)
            });
            let ripped = match ripped {
                Ok(ripped) => ripped,
                Err(error) => {
                    self.not_run(&name, &error);
                    self.check_cancel()?;
                    return Ok(unknown(failed, format!("the rip could not run: {error}")));
                }
            };
            self.ended(&name, &ripped.run);
            self.keep_debug_log(&name, ripped.run.started_unix, &out);
            self.check_cancel()?;
            match ripped.outcome {
                RipOutcome::Ripped { .. } => {
                    let used = index;
                    if !self.post_title(key, move |title| {
                        title.attempts += 1;
                        title.rip_index = Some(used);
                    }) {
                        return Err(cancelled());
                    }
                    self.is_over(piece, Some(ripped.run.elapsed_ms));
                    return Ok(event(Event::TitleRipped));
                }
                RipOutcome::Licence { message } => return Ok(with(Event::LicenceMessage, message)),
                RipOutcome::Failed { failure, message } if failure.class == FailureClass::MediaReadError => {
                    return self.title_unread(title, &rip_dir, &message);
                }
                RipOutcome::Failed { failure, message } => return Ok(with(failed(failure), message)),
                RipOutcome::IndexMismatch => {
                    moved += 1;
                    if moved == 3 {
                        return Ok(unknown(failed, format!("the index guard found {key} moved three times")));
                    }
                    index = self.remap(&makemkvcon, &flags, key, planned)?;
                }
            }
        }
    }

    /// A rip of `title` that ended on read errors with `reason` (PU5-R1): the job.log line `<key>: the title could not
    /// be read (try <n>): <reason>`, n counted since the disc last went in, then the title's staging folder `rip_dir`
    /// emptied, since the job may wait for weeks (PU5-R8), with an error of that in job.log; then one posted edit that
    /// adds one to the title's `read_failures` and sets the job's mark `unread` (PU5-R10). Gives TitleUnreadable, whose
    /// RipTitle takes the next title. A refused post is the cancelled result. An extra gets one try, so nothing is
    /// counted or marked for it: its folder is emptied, and `or_left_out` leaves it out. Def: PU5-T5.
    fn title_unread(&self, title: &TitleRecord, rip_dir: &Path, reason: &str) -> Outcome {
        let key = title.key.clone();
        let extra = self.is_extra(&key);
        let n = title.read_failures.saturating_add(1);
        if !extra {
            self.log(&format!("{key}: the title could not be read (try {n}): {reason}"));
        }
        if let Err(error) = empty_folder(&self.steps.shares, rip_dir) {
            self.log(&error.shown(rip_dir));
        }
        if extra {
            return Ok(with(Event::TitleUnreadable, reason));
        }
        if !self.post_edit(move |record| {
            record.unread = true;
            if let Some(title) = record.titles.iter_mut().find(|title| title.key == key) {
                title.read_failures = title.read_failures.saturating_add(1);
            }
        }) {
            return Err(cancelled());
        }
        Ok(event(Event::TitleUnreadable))
    }

    /// After an index mismatch (design part 5.6 step 6): the listing, a rescan saved as `rescan-<n>.txt` (n from 2),
    /// and the index of the rescan's first title that `same_scan_title` matches with the planned title.
    fn remap(&self, program: &Path, flags: &MakemkvFlags, key: &str, planned: &Title) -> Result<u32, StepResult> {
        let failed = |failure| Event::TitleRipFailed { failure };
        let (drive, _) = self.listing(program, failed)?;
        let name = format!("rescan-{}.txt", highest_numbered(&self.job.job_dir, "rescan").max(1) + 1);
        let scanned = self.scan_into(&name, program, flags, Source::Disc(drive));
        self.check_cancel()?;
        let text = match scanned {
            Ok(ScanOutcome::Done { text, .. }) => text,
            Ok(ScanOutcome::ProfileRejected { text }) => {
                return Err(unknown(failed, format!("MakeMKV rejected the profile on the rescan: {text}")));
            }
            Ok(ScanOutcome::Failed { failure, message }) => return Err(with(failed(failure), message)),
            Err(error) => return Err(unknown(failed, format!("the rescan could not run: {error}"))),
        };
        let rescanned = disc(&parse(&text)).map_err(|error| unknown(failed, format!("{name}: {error}")))?;
        let found = rescanned.titles.values().find(|title| same_scan_title(title, planned));
        let index = found.map(|title| title.number).ok_or_else(|| {
            unknown(failed, format!("the rescan lists no title matching {key}"))
        })?;
        self.log(&format!("{key}: the index guard found the title moved; {name} lists it as title {index}"));
        Ok(index)
    }

    /// Before the run that follows an index mismatch: `<key>/<file>` of the run the guard stopped, and that run's files
    /// beside it, renamed to `<stem>-stopped-<n>.txt` (n from 1), so `<file>` is always the last run's and its readers
    /// (`RIP_LOG_NAMES`) are unchanged. An output that cannot be renamed is written over, as job.log then says; the
    /// title goes on. Def: F14 of phase 4's acceptance.
    fn keep_stopped(&self, key: &str, file: &str) {
        let key_dir = self.job.job_dir.join(key);
        let stem = stopped_stem(file);
        let kept = format!("{stem}-{}.txt", highest_numbered(&key_dir, &stem) + 1);
        let rename = || -> io::Result<()> {
            for entry in fs::read_dir(&key_dir)? {
                let entry = entry?;
                if let Some(suffix) = entry.file_name().to_string_lossy().strip_prefix(file) {
                    fs::rename(entry.path(), key_dir.join(format!("{kept}{suffix}")))?;
                }
            }
            Ok(())
        };
        match rename() {
            Ok(()) => self.log(&format!("{key}: the stopped run's output was kept as {kept}")),
            Err(error) => self.log(&format!("{key}: the stopped run's output was not kept whole as {kept}: {error}")),
        }
    }

    /// Moves every file directly under `key_dir` into `next_attempt_dir`, so the files under it always describe the
    /// attempt the job kept (design part 7.1).
    fn move_aside(&self, key_dir: &Path) -> Result<(), String> {
        let attempt = next_attempt_dir(key_dir);
        fs::create_dir_all(&attempt).map_err(|error| shown(&attempt, error))?;
        let entries = fs::read_dir(key_dir).map_err(|error| shown(key_dir, error))?;
        for entry in entries {
            let path = entry.map_err(|error| shown(key_dir, error))?.path();
            if path.is_file() {
                let to = attempt.join(path.file_name().unwrap_or_default());
                fs::rename(&path, &to).map_err(|error| shown(&path, error))?;
            }
        }
        self.log(&format!("the earlier attempt was moved to {}", attempt.display()));
        Ok(())
    }

    /// `<key>/rip-summary.json` (design part 7.1, R23.4, R23.7): written before the verification, from the run's
    /// exit file and the title record RipTitle edited. `started` is `rip_started_text`, after `bytes`; a record without
    /// a start writes no `started` (R23.7, Ruling W16). The exit file is the rip's, or the extraction's for a title
    /// extracted from the copy (T36-10).
    fn write_rip_summary(&self, title: &TitleRecord, rip_dir: &Path, files: &[PathBuf]) {
        let key_dir = self.job.job_dir.join(&title.key);
        // The exit file of the run that wrote the title: the rip's or, for a title extracted from the copy, the
        // extraction's (`RIP_LOG_NAMES`, T36-10).
        let exit = RIP_LOG_NAMES.iter().find_map(|name| read_json(&key_dir.join(format!("{name}.exit.json"))));
        let exit = exit.unwrap_or(Value::Null);
        let bytes: u64 = files.iter().filter_map(|file| fs::metadata(file).ok()).map(|meta| meta.len()).sum();
        let names: Vec<String> =
            files.iter().filter_map(|file| file.file_name()).map(|name| name.to_string_lossy().into_owned()).collect();
        let mut summary = json!({
            "ok": true,
            "result": "ok",
            "slug": self.id,
            "label": title.key,
            "title": title.scan_title,
            "profile": self.job.record.profile,
            "bytes": bytes,
        });
        if let Some(started) = rip_started_text(title, self.steps.host.as_ref()) {
            summary["started"] = json!(started);
        }
        summary["elapsed_s"] = json!(exit["elapsed_ms"].as_u64().map(|ms| ms as f64 / 1000.0));
        summary["exit_code"] = exit["exit_code"].clone();
        summary["files"] = json!(names);
        summary["dest"] = json!(rip_dir.display().to_string());
        summary["cache_mb"] = json!(self.job.settings.cache_mb);
        if let Some(index) = title.rip_index.filter(|index| *index != title.scan_title) {
            summary["rip_index"] = json!(index);
        }
        let path = key_dir.join("rip-summary.json");
        let written = serde_json::to_vec_pretty(&summary)
            .map_err(io::Error::from)
            .and_then(|mut text| {
                text.push(b'\n');
                write_atomic(&path, &text)
            });
        if let Err(error) = written {
            self.log(&format!("{}: {error}", path.display()));
        }
    }

    /// VerifyFile in Ripping (design part 5.6 step 7, spec 6.2 step 7), of the title RipTitle just ripped, which is
    /// still the one `next_title` gives: the title folder listed once, rip-summary.json written from it, the header of
    /// the title's one file read with `ffprobe`, then `verify_rip` with `Selection::All`. `last` is true when every
    /// other title is done, whatever its place, since an unread title before this one may still be missing (PU5-R3).
    /// - A pass gives TitleVerified { last }.
    /// - A mismatch, or a folder without exactly one `.mkv`, gives TitleVerifyFailed { second, last }, counted in the
    ///   title's `verify_failures`; the title's earlier count makes it the second (review round 1, V12 and RR1-13). The
    ///   record handed to the step already holds the earlier failure's posted edit (R22.3).
    /// - A header read that fails (its time limit, an exit code other than 0, a file not read to its end, JSON that
    ///   does not parse, a spawn error), a planned scan that cannot be read and a scan title whose streams cannot be
    ///   selected give TitleRipFailed { Unknown } with their sentence, as `cancel` counts the step (design parts 5.3,
    ///   9.4; review round 1, V9): no comparison was made, so nothing is counted and no re-rip is silent. A header read
    ///   that fails is classed by `reach` of the staging root first (`share_or_unknown`, T35-R14): while it does not
    ///   answer, the failure is Output with ShareUnreachable and its sentence is followed by `; ` and sentence 13.
    /// - A folder that cannot be listed writes no rip-summary.json and gives TitleRipFailed classed by the share check
    ///   (`unlisted_title_failure`) with `<folder>: <error>`: Output while staging does not answer or is full, else
    ///   Unknown (RR1-7). A listing that does not answer within the share limit is Output with ShareUnreachable at
    ///   once, with sentence 17 and no `reach` asked (T35-E28).
    fn verify_rip(&self) -> Outcome {
        let record = &self.job.record;
        let Some(at) = next_title(record) else {
            return Ok(none("every planned title is verified"));
        };
        let last = record.titles.iter().enumerate().all(|(other, title)| other == at || is_done(title));
        self.verify_staged(&record.titles[at], last)
    }

    /// VerifyFile in Extracting (spec 6.3 step 9, T36-R13, T36-R29): the rip's verification (`verify_staged`) of the
    /// title ExtractTitle took (`extraction_target` of the plan made again, `extraction_plan`), in its extraction
    /// folder and with its `extract.txt`. `last` is true when no other wanted title is left that is not done. A file it
    /// cannot compare feeds ExtractFailed, never TitleRipFailed, which Extracting rejects. Def: T36-10.
    fn verify_extraction(&self) -> Outcome {
        let plan = self.extraction_plan()?;
        let record = &self.job.record;
        let Some((at, last)) = extraction_target(&plan, &record.titles) else {
            return Ok(none("every wanted title is verified"));
        };
        self.verify_staged(&record.titles[at], last)
    }

    /// The verification of `title`'s staged file, VerifyFile's work in Ripping and in Extracting, `last` saying whether
    /// it is the last title to verify. A title that had `copy_hash_errors` keeps it among its reasons (T36-R13). Each
    /// compared rip has the sentences of its report's `unchecked` written to job.log, and a pass makes the title done
    /// (`post_done`). Its failures are `unverified_event` of the job's state. The header's file, `<key>/header.json`,
    /// is `ffprobe`'s answer; a job from before FM-11 has `mkvmerge.json` there, which `staged_header` still reads.
    /// Def: `verify_rip`'s body, made its own in T36-10. Changed: PU5-T5, FM-8, FM-11.
    fn verify_staged(&self, title: &TitleRecord, last: bool) -> Outcome {
        let failed = unverified_event(&self.job.record.state);
        let key = title.key.as_str();
        let second = title.verify_failures > 0;
        let hash_errors = title.rip_reviews.contains(&ReviewReason::CopyHashErrors);
        let rip_dir = self.rip_dir(key).ok_or_else(|| none("staging_root is unset"))?;
        let files = match step_mkv_files(&self.steps.shares, &rip_dir) {
            Ok(files) => files,
            Err(Unlisted { message, timed_out }) => {
                self.log(&format!("{key}/rip-summary.json was not written: {message}"));
                // A listing that did not answer is a lost share at once, with no second `reach` (T35-E28).
                let (failure, message) = if timed_out {
                    (SHARE_LOST, message)
                } else {
                    unlisted_title_failure(self.staging_health(), message)
                };
                return Ok(with(failed(failure), message));
            }
        };
        self.write_rip_summary(title, &rip_dir, &files);
        let ffprobe = self.usable(Tool::Ffprobe)?;
        let [file] = files.as_slice() else {
            let message = format!("the title folder holds {} .mkv files, not one", files.len());
            return self.verify_failed(key, second, last, None, message);
        };
        let staging = self.job.settings.staging_root.as_deref();
        let read = self.run_header(key, HEADER, &ffprobe, file);
        self.check_cancel()?;
        let header = match read {
            Ok(header) => header,
            Err(error) => {
                let message = renamed(&String::from(error), file, Side::Rip);
                return Ok(self.unverified(key, "the rip's header read failed", &[staging], message));
            }
        };
        let (scan, typed) = match self.planned_scan() {
            Ok(read) => read,
            Err(message) => return Ok(self.unverified(key, "the rip could not be verified", &[], message)),
        };
        let checked = typed.title(title.scan_title).and_then(|planned| {
            let selection = selected_streams(&scan, title.scan_title, Selection::All)?;
            let rip_log = self.title_log(key);
            Ok(verify_rip(planned, &header, &selection, rip_log.as_deref(), typed.is_dvd))
        });
        let report = match checked {
            Ok(report) => report,
            Err(message) => return Ok(self.unverified(key, "the rip could not be verified", &[], message)),
        };
        // Here alone: `staged_report` makes the report again for every later step. Before any post, so that a restart
        // may write a line twice but never loses one.
        for sentence in &report.unchecked {
            self.log(&format!("{key}: {sentence}"));
        }
        if !report.ok {
            let message = report.mismatches.join("; ");
            return self.verify_failed(key, second, last, Some(report), message);
        }
        let reviews = with_hash_errors(failure_reviews(&report, false), hash_errors);
        let read_errors = report.read_errors;
        if !self.post_done(key, move |title| {
            title.verified = true;
            title.read_errors = read_errors;
            title.rip_reviews = reviews;
        }) {
            return Err(cancelled());
        }
        Ok(event(Event::TitleVerified { last }))
    }

    /// A rip VerifyFile could not compare (design part 5.3, spec 6.2 step 7; review round 1, V9): the job.log line
    /// `<key>: <what>: <message>` and TitleRipFailed classed by `reach` of `roots` (`share_or_unknown`, T35-R14), so
    /// Unknown with the message while they answer, never counted as a failed verification. Changed: T35-10.
    fn unverified(&self, key: &str, what: &str, roots: &[Option<&str>], message: String) -> StepResult {
        self.log(&format!("{key}: {what}: {message}"));
        self.share_or_unknown(unverified_event(&self.job.record.state), roots, message)
    }

    /// A failed verification of the title `key` (design part 5.6 step 7, spec 6.2 step 7): the job.log line `<key>: the
    /// rip's verification failed: <message>`, and one posted edit of the title that counts it in `verify_failures`
    /// (review round 1, V12 and RR1-13) and, on the second failure, sets the reasons of `failure_reviews(report, true)`
    /// (verify_failed alone when no report was made) and the report's read errors, which makes the title done
    /// (`post_done`). An extra's failures are only counted: it gets no reason, and `or_left_out` leaves it out after
    /// the second. A refused post is the cancelled result. Changed: PU5-T5.
    fn verify_failed(
        &self,
        key: &str,
        second: bool,
        last: bool,
        report: Option<VerifyReport>,
        message: String,
    ) -> Outcome {
        self.check_cancel()?;
        self.log(&format!("{key}: the rip's verification failed: {message}"));
        let had = |title: &TitleRecord| title.key == key && title.rip_reviews.contains(&ReviewReason::CopyHashErrors);
        let hash_errors = self.job.record.titles.iter().any(had);
        let kept = (second && !self.is_extra(key)).then(|| {
            let reviews = match &report {
                Some(report) => failure_reviews(report, true),
                None => vec![ReviewReason::VerifyFailed],
            };
            let reviews = with_hash_errors(reviews, hash_errors);
            (reviews, report.map(|report| report.read_errors).unwrap_or_default())
        });
        let edit = move |title: &mut TitleRecord| {
            title.verify_failures = title.verify_failures.saturating_add(1);
            if let Some((reviews, read_errors)) = kept {
                title.read_errors = read_errors;
                title.rip_reviews = reviews;
            }
        };
        // An extra is not counted as read, whichever of the two posts its edit (`post_done`).
        if !(if second { self.post_done(key, edit) } else { self.post_title(key, edit) }) {
            return Err(cancelled());
        }
        Ok(with(Event::TitleVerifyFailed { second, last }, message))
    }

    /// Eject (design part 5.6 step 8): Ok gives Ejected; Err gives EjectFailed with the ejector's message, also in
    /// job.log. In Ripping the disc has an unread title and none left to try, and in Copying its copy could not be read
    /// (PU5-R11): either event then carries `unfinished_text` or `uncopied_text`, the message of the job that fails
    /// with it and waits for its disc, and the ejector's own message is in job.log alone. With an extra left out and
    /// the disc out of its drive there is nothing to eject, so it gives Ejected and does not call the ejector (the
    /// what-to-keep design, part 9.5). Changed: PU5-T5, PU5-T6.
    fn eject(&self) -> Outcome {
        let record = &self.job.record;
        if self.job.drive_root.is_none() && record.titles.iter().any(|title| title.left_out.is_some()) {
            return Ok(event(Event::Ejected));
        }
        let unread = |ejected| match record.state {
            State::Ripping => unfinished_text(record, ejected),
            State::Copying => Some(uncopied_text(ejected)),
            _ => None,
        };
        match self.steps.ejector.eject(&record.drive) {
            Ok(()) => Ok(StepResult { event: Some(Event::Ejected), message: unread(true) }),
            Err(message) => {
                self.log(&format!("the eject failed: {message}"));
                Ok(with(Event::EjectFailed, unread(false).unwrap_or(message)))
            }
        }
    }

    /// EmptyTitleDirectory (design part 5.2): the staging folder of the title RipTitle takes next (`next_title`),
    /// emptied, or nothing when no title is left to try; no event. In Extracting it is the extraction folder of the
    /// title ExtractTitle takes next (`extraction_target` of the plan made again, which this step does not post), and
    /// nothing else on staging is touched. Changed: T36-10, PU5-T5.
    fn empty_title_directory(&self) -> Outcome {
        let record = &self.job.record;
        let key = if record.state == State::Extracting {
            let plan = self.made_again().map(|(plan, _)| plan);
            let at = plan.ok().and_then(|plan| extraction_target(&plan, &record.titles)).map(|(at, _)| at);
            at.map(|at| record.titles[at].key.clone())
        } else {
            next_title(record).map(|at| record.titles[at].key.clone())
        };
        if let Some(dir) = key.and_then(|key| self.rip_dir(&key)) {
            if let Err(error) = empty_folder(&self.steps.shares, &dir) {
                self.log(&error.shown(&dir));
            }
        }
        Ok(StepResult { event: None, message: None })
    }

    /// The plan the steps of Extracting work from (T36-R28): the record's plan when its evidence carries `MADE_AGAIN`,
    /// else the plan made again from the job folder with the owner's answers (`planned_again`). The flag says whether
    /// the plan was made again here, so it is to be posted. Err is the reason the plan could not be made again: when
    /// `planned_again` gives none, the saved answers cannot be read, and that is sentence 24 (T36-E23), never the
    /// record's plan, where every candidate still has a role (T36-R28). Def: T36-10. Changed: the final fix wave.
    fn made_again(&self) -> Result<(Plan, bool), String> {
        let plan = self.job.record.plan.as_ref().ok_or_else(|| "the job has no plan".to_string())?;
        if plan.evidence.sentences.iter().any(|sentence| sentence == MADE_AGAIN) {
            return Ok((plan.clone(), false));
        }
        match planned_again(&Ctx::from_process(), &self.job.job_dir)? {
            Some(again) => Ok((again, true)),
            None => Err(ANSWERS_UNREAD.to_string()),
        }
    }

    /// `made_again`'s plan for a step of Extracting that feeds an event: a plan made again here is posted first
    /// (`post_plan`), so the step's own transition writes it. A plan that cannot be made gives
    /// ExtractFailed { Unknown } with its reason. Def: T36-10.
    fn extraction_plan(&self) -> Result<Plan, StepResult> {
        let (plan, again) = self.made_again().map_err(|error| unknown(extract_failed, error))?;
        if again {
            self.post_plan(&plan)?;
        }
        Ok(plan)
    }

    /// CheckSpace in Extracting (spec 7, T36-R14): from the plan made again (`extraction_plan`), staging alone is
    /// reached, made when only its last folder is missing (`make_root`), and asked for the main titles' sizes plus 5
    /// percent (`extract_check`), promised as Rip; the library is neither reached nor checked. It runs through
    /// `with_room`, and its result through `space_result`, as the rip's check. An unset `staging_root` gives ShareLost
    /// saying so. Def: T36-10.
    fn extract_space(&self) -> Outcome {
        let plan = self.extraction_plan()?;
        let Some(staging) = self.job.settings.staging_root.as_deref() else {
            return Ok(self.space_result(SpaceCheck::lost("staging_root is unset".to_string())));
        };
        self.check_cancel()?;
        let shares = self.steps.shares.as_ref();
        let ready = match shares.reach(staging) {
            Reach::Unreachable(why) => Err(unreachable(staging, &why)),
            Reach::Reachable => {
                if let Some(access) = shares.access(staging) {
                    self.log(&format!("share access for {staging}: {access}"));
                }
                make_root(staging)
            }
        };
        let checked = match ready {
            Err(sentence) => SpaceCheck::lost(sentence),
            Ok(()) => self.with_room(staging, &mut || {
                extract_check(&plan, staging, shares, &self.steps.promises, self.id)
            }),
        };
        Ok(self.space_result(checked))
    }

    /// ExtractTitle (spec 6.3 step 9, T36-R17): the title of `extraction_target` of the plan made again
    /// (`extraction_plan`), extracted from the copy with `mkv file:<copy> <copy_index> <folder>`:
    /// - No makemkvcon, then no ffprobe, gives ToolMissing for that tool before any file is touched.
    /// - An extra gets its own space check (`extra_space`).
    /// - Its earlier `<key>/extract.txt` is moved aside, then its folder `staged_dir`, `<staging>/<id>/extract/<key>`,
    ///   is emptied or made; one that cannot be is ExtractFailed classed by the share check. No other folder is
    ///   touched: the copy is read, never changed, and the drive is not listed.
    /// - The run is a rip's (`rip` with `Source::Copy`), recorded as `<key>/extract.txt`, with the job's `RipWatch`
    ///   on staging and a `struggling` that does nothing (there is no drive), and MakeMKV's debug log kept by a rip's
    ///   rule. The index guard expects the source file the copy's scan, `copy-scan.txt`, lists under `copy_index`
    ///   (T36-E10), never the disc's scan's.
    /// - A title saved gives TitleExtracted, with `rip_index` the number it was extracted by. A guard's mismatch scans
    ///   the copy again (`match_again`: a numbered file that then replaces `copy-scan.txt`), matches every title again
    ///   (`copy_matches`), posts the new `copy_index` of each title not yet extracted (`rematch`) and extracts once
    ///   more; a second mismatch is ExtractFailed { Unknown } with sentence 18. A licence message is ExtractFailed
    ///   with class Licence, and any other failure ExtractFailed with its class, but never MediaReadError
    ///   (`extract_failed`, T36-R5).
    ///
    /// Def: T36-10.
    fn extract_title(&self) -> Outcome {
        let failed: fn(Failure) -> Event = extract_failed;
        let plan = self.extraction_plan()?;
        let record = &self.job.record;
        let Some((at, _)) = extraction_target(&plan, &record.titles) else {
            return Ok(none("every wanted title is extracted"));
        };
        let title = &record.titles[at];
        let key = title.key.as_str();
        let Some(makemkvcon) = self.tool(Tool::Makemkvcon) else {
            return Ok(event(Event::ToolMissing { tool: Tool::Makemkvcon }));
        };
        self.usable(Tool::Ffprobe)?;
        let unset = || unknown(failed, "staging_root is unset");
        let staging = self.job.settings.staging_root.as_deref().ok_or_else(unset)?;
        let Some(mut index) = title.copy_index else {
            return Ok(unknown(failed, not_in_the_copy(title.scan_title)));
        };
        let copy = copy_dir(staging, self.id);
        let dir = staged_dir(staging, self.id, &plan, title);
        let mut source = self.copy_source(index).map_err(|error| unknown(failed, error))?;
        self.extra_space(Some(&plan), key, &dir, failed)?;
        let key_dir = self.job.job_dir.join(key);
        if attempt_left(&key_dir, EXTRACT_OUTPUT) {
            self.move_aside(&key_dir).map_err(|error| unknown(failed, error))?;
        }
        let flags = self.flags(&record.profile);
        let health = || self.staging_health();
        // An extraction reads the copy, not the drive, so no drive is marked as struggling.
        let struggling = |_: Struggle| {};
        let watch = RipWatch { staging: &health, struggling: &struggling };
        let on_progress = |fraction: f64| (self.progress)(Some(key), fraction);
        let out = key_dir.join(EXTRACT_OUTPUT);
        let name = format!("{key}/{EXTRACT_OUTPUT}");
        let piece = title_piece(PaceKind::Extract, Some(&plan), key);
        let mut guarded = false;
        loop {
            self.makemkv_ended(failed)?;
            if let Err(error) = empty_folder(&self.steps.shares, &dir) {
                return Ok(self.not_emptied(failed, &dir, error));
            }
            let started_ms = self.steps.host.now_ms();
            if !self.post_title(key, move |title| title.rip_started_ms = Some(started_ms)) {
                return Err(cancelled());
            }
            if guarded {
                self.keep_stopped(key, EXTRACT_OUTPUT);
            }
            self.begins(&piece);
            self.started(&name, &makemkvcon, &rip_args(&flags, Source::Copy(&copy), index, &dir));
            let extracted = self.ctx(&on_progress, |ctx| {
                rip(ctx, &makemkvcon, &flags, Source::Copy(&copy), index, source.clone(), &dir, &out, &watch)
            });
            let extracted = match extracted {
                Ok(extracted) => extracted,
                Err(error) => {
                    self.not_run(&name, &error);
                    self.check_cancel()?;
                    return Ok(unknown(failed, format!("the extraction could not run: {error}")));
                }
            };
            self.ended(&name, &extracted.run);
            self.keep_debug_log(&name, extracted.run.started_unix, &out);
            self.check_cancel()?;
            match extracted.outcome {
                RipOutcome::Ripped { .. } => {
                    let used = index;
                    if !self.post_title(key, move |title| {
                        title.attempts += 1;
                        title.rip_index = Some(used);
                    }) {
                        return Err(cancelled());
                    }
                    self.is_over(piece, Some(extracted.run.elapsed_ms));
                    return Ok(event(Event::TitleExtracted));
                }
                RipOutcome::Licence { message } => {
                    let licence = Failure { class: FailureClass::Licence, output: None };
                    return Ok(with(failed(licence), message));
                }
                RipOutcome::Failed { failure, message } => return Ok(with(failed(failure), message)),
                RipOutcome::IndexMismatch if guarded => {
                    // Sentence 18.
                    let n = title.scan_title;
                    let sentence =
                        format!("the copy listed another title under index {index} twice: title {n} was not extracted");
                    // `or_left_out` writes it for an extra.
                    if !plan.is_extra(key) {
                        self.log(&format!("{key}: {sentence}"));
                    }
                    return Ok(unknown(failed, sentence));
                }
                RipOutcome::IndexMismatch => {
                    guarded = true;
                    (index, source) = self.match_again(&makemkvcon, &flags, title)?;
                }
            }
        }
    }

    /// The source file the copy's scan, `<job dir>/copy-scan.txt`, lists under `index`: the file the index guard of an
    /// extraction by that number expects (T36-E10). Err names the file and why it cannot be read, or that the scan
    /// lists no such title. Def: T36-10.
    fn copy_source(&self, index: u32) -> Result<TitleSource, String> {
        let path = self.job.job_dir.join(COPY_SCAN);
        let text = read_lossy(&path).ok_or_else(|| format!("{}: the copy's scan cannot be read", path.display()))?;
        let copied = disc(&parse(&text)).map_err(|error| shown(&path, error))?;
        let title = copied.title(index).map_err(|error| shown(&path, error))?;
        Ok(title.source())
    }

    /// After an extraction's index mismatch (T36-R17, T36-E25): the copy scanned again with the job's flags into a
    /// numbered file, `<job dir>/copy-rescan-<n>.txt` (n from 2), which replaces `copy-scan.txt` only once its output
    /// has been read as a scan; every title of the record matched again against it (`copy_matches`); the new
    /// `copy_index` posted for each title not yet extracted (`rematch`); and the number and the guard's source file of
    /// `title` given. A scan that fails, or a title the new scan does not match, is ExtractFailed with its reason
    /// (sentence 13 for the latter); a failed scan leaves `copy-scan.txt` as it was, so a Retry extracts from it
    /// again. Def: T36-10. Changed: the final fix wave.
    fn match_again(
        &self,
        program: &Path,
        flags: &MakemkvFlags,
        title: &TitleRecord,
    ) -> Result<(u32, TitleSource), StepResult> {
        let failed: fn(Failure) -> Event = extract_failed;
        let unset = || unknown(failed, "staging_root is unset");
        let staging = self.job.settings.staging_root.as_deref().ok_or_else(unset)?;
        let copy = copy_dir(staging, self.id);
        let job_dir = &self.job.job_dir;
        let name = format!("{COPY_RESCAN}-{}.txt", highest_numbered(job_dir, COPY_RESCAN).max(1) + 1);
        let scanned = self.scan_into(&name, program, flags, Source::Copy(&copy));
        self.check_cancel()?;
        let text = match scanned {
            Ok(ScanOutcome::Done { text, .. }) => text,
            Ok(ScanOutcome::ProfileRejected { text }) => {
                return Err(unknown(failed, format!("MakeMKV rejected the profile on the copy's scan: {text}")));
            }
            Ok(ScanOutcome::Failed { failure, message }) => return Err(with(failed(failure), message)),
            Err(error) => return Err(unknown(failed, format!("the copy's scan could not run: {error}"))),
        };
        let (scan, typed) = self.planned_scan().map_err(|error| unknown(failed, error))?;
        let copy_scan = parse(&text);
        let copied = disc(&copy_scan).map_err(|error| unknown(failed, format!("{name}: {error}")))?;
        replace_copy_scan(job_dir, &name).map_err(|error| unknown(failed, error))?;
        let matched = copy_matches(&scan, &typed, &copy_scan, &copied);
        let indexes: Vec<(String, Option<u32>)> =
            self.job.record.titles.iter().map(|known| (known.key.clone(), matched(known.scan_title))).collect();
        let found = indexes.iter().find(|(key, _)| *key == title.key).and_then(|(_, index)| *index);
        let extracting = title.key.clone();
        if !self.post_edit(move |record| rematch(&mut record.titles, &indexes, &extracting)) {
            return Err(cancelled());
        }
        let Some(index) = found else {
            return Err(unknown(failed, not_in_the_copy(title.scan_title)));
        };
        let source = copied.title(index).map(Title::source).map_err(|error| unknown(failed, error))?;
        let key = &title.key;
        self.log(&format!("{key}: the index guard found the title moved; {COPY_SCAN} lists it as title {index}"));
        Ok((index, source))
    }

    /// EmptyCopyDirectory (spec 6.3, T36-R11): before a resumed copy, the job's copy folder `<staging>/<id>/backup` is
    /// deleted unless the copy is complete (`copy_is_complete`), so a copy cut short is never taken for a whole one and
    /// a whole one is kept. No event: an error only writes `<folder>: <error>` to job.log, and CopyDisc empties the
    /// folder again before it copies. Def: T36-7.
    fn empty_copy_directory(&self) -> Outcome {
        let staging = self.job.settings.staging_root.as_deref();
        if let (Some(staging), false) = (staging, copy_is_complete(&self.job.job_dir)) {
            let dir = copy_dir(staging, self.id);
            match delete_folder(&self.steps.shares, &dir) {
                Ok(()) => self.log(&format!("the copy in {} was not complete and is deleted", dir.display())),
                Err(error) if error.is_missing() => {}
                Err(error) => self.log(&error.shown(&dir)),
            }
        }
        Ok(StepResult { event: None, message: None })
    }

    /// CopyDisc (spec 6.3, design part 10 of phase 3), in this order:
    /// 1. A DVD is not copied (T36-R25): the step takes the fallback at once with job.log sentence 8 (`copy_unusable`).
    /// 2. For a complete copy (`copy_is_complete`) the staging share is asked first, then its `BDMV` looked at
    ///    (`copy_start`). A copy whose `BDMV` is a folder is kept and not copied again (T36-R11); its hash errors are
    ///    read from `backup.txt`. A share that does not answer, or a `BDMV` that cannot be looked at or is not a
    ///    folder, leaves the copy as it is, `backup.txt` included, and the step gives CopyFailed classed by
    ///    `staging_write_failure`, so the job waits for the share and the copy is looked at again.
    ///    A `BDMV` not found is believed only when the share answers again right after (T36-E26); else the copy is
    ///    left as it is, classed by that second answer.
    /// 3. Otherwise, an incomplete copy or a `BDMV` not found on a share that answered, the disc is copied whole
    ///    (`copy_whole`) into `<staging>/<id>/backup`. A copy that fails on a read error is counted and deleted; the
    ///    first one ejects the disc, and the second one falls back (`read_failure`).
    /// 4. The copy is scanned with the disc scan's flags into `<job dir>/copy-scan.txt` (T36-E10), while the disc is
    ///    still in. A scan that fails is `scan_unusable`'s: with the staging share lost the job waits for it, a failure
    ///    of a class that waits is the step's own, and any other takes the fallback with sentence 5.
    /// 5. Each title of the disc's scan is matched in the copy's scan by `match_in_copy`, with the `MSG:3309` pairs of
    ///    both scans (T36-R12, T36-E9). A plan with no title offers every title of the disc's scan the copy matches
    ///    (`offering`, T36-R8). An offered title with no match writes job.log sentence 9; when none but extras is
    ///    matched the step takes the fallback with sentence 6, which does not count the extras (the what-to-keep
    ///    design, part 9.5).
    /// 6. One edit posts the plan, a record for each title the offer added, each offered title's `copy_index`, and,
    ///    after hash errors, `copy_hash_errors` in each offered title's `rip_reviews` (T36-R13). The step gives
    ///    CopyDone { scan_listed_titles: true, hash_errors } when at least one offered title that is no extra is
    ///    matched. An extra that is not matched is left out when it is extracted.
    ///
    /// A complete copy is never deleted here: the fallback after its scan keeps it (spec 6.3 step 6a). A licence
    /// message gives LicenceMessage. Every other failure gives CopyFailed { second: false } with its sentence.
    /// Def: T36-7; the failures, the fallback and the DVD since T36-8.
    fn copy_disc(&self) -> Outcome {
        let failed = |failure| Event::CopyFailed { failure, second: false };
        let record = &self.job.record;
        let job_dir = &self.job.job_dir;
        let Some(makemkvcon) = self.tool(Tool::Makemkvcon) else {
            return Ok(event(Event::ToolMissing { tool: Tool::Makemkvcon }));
        };
        let plan = self.job_plan(failed)?;
        let (scan, typed) = self.planned_scan().map_err(|error| unknown(failed, error))?;
        if typed.is_dvd {
            return self.copy_unusable(plan, FallBack::Dvd, false);
        }
        let staging = self.job.settings.staging_root.as_deref();
        let dir = copy_dir(staging.ok_or_else(|| unknown(failed, "staging_root is unset"))?, self.id);
        let flags = self.flags(&record.profile);
        // The share is asked before BDMV is looked at: reaching it may connect, and only a BDMV not found on a share
        // that answered costs a complete copy its folder.
        let complete = copy_is_complete(job_dir);
        let mut health = complete.then(|| self.staging_health());
        let bdmv = dir.join("BDMV");
        // The share is asked again after a BDMV not found (T36-E26); its answer then classes a copy left as it is.
        let again = std::cell::Cell::new(None);
        let start = copy_start(
            complete,
            health.as_ref().is_some_and(StagingHealth::share_healthy),
            || fs::metadata(&bdmv).map(|meta| meta.is_dir()),
            || {
                let asked = self.staging_health();
                let healthy = asked.share_healthy();
                again.set(Some(asked));
                healthy
            },
        );
        if let Some(asked) = again.take() {
            health = Some(asked);
        }
        let hash_errors = match (start, health) {
            (CopyStart::Keep, _) => {
                self.log(&format!("the copy in {} is complete and is not copied again", dir.display()));
                copy_summary(job_dir).is_some_and(|summary| summary.copy_hash_errors)
            }
            (CopyStart::LeaveAsIs(error), health) => {
                let seen = format!("the complete copy in {} cannot be seen", dir.display());
                let message = error.map_or(seen.clone(), |error| format!("{seen}: {}", shown(&bdmv, error)));
                // A copy left as it is is complete, so the share was asked above; it is asked here only otherwise.
                let health = health.unwrap_or_else(|| self.staging_health());
                let (failure, message) = staging_write_failure(health, message);
                return Ok(with(failed(failure), message));
            }
            (CopyStart::Copy, _) => self.copy_whole(plan, &makemkvcon, &flags, &dir)?,
        };
        let scanned = self.scan_into(COPY_SCAN, &makemkvcon, &flags, Source::Copy(&dir));
        self.check_cancel()?;
        let text = match scanned {
            Ok(ScanOutcome::Done { text, .. }) => text,
            Ok(ScanOutcome::ProfileRejected { text }) => {
                let message = format!("MakeMKV rejected the profile on the copy's scan: {text}");
                return self.scan_unusable(plan, UNKNOWN, message, hash_errors);
            }
            Ok(ScanOutcome::Failed { failure, message }) => {
                return self.scan_unusable(plan, failure, message, hash_errors);
            }
            Err(error) => {
                let message = format!("the copy's scan could not run: {error}");
                return self.scan_unusable(plan, UNKNOWN, message, hash_errors);
            }
        };
        let copy_scan = parse(&text);
        let copied = match disc(&copy_scan) {
            Ok(copied) => copied,
            Err(error) => return self.scan_unusable(plan, UNKNOWN, format!("{COPY_SCAN}: {error}"), hash_errors),
        };
        let matched = copy_matches(&scan, &typed, &copy_scan, &copied);
        let numbers: Vec<u32> = typed.titles.keys().copied().filter(|number| matched(*number).is_some()).collect();
        let offered = offering(plan, &typed, &numbers, typed.is_dvd);
        let indexes: Vec<(String, Option<u32>)> =
            offered.titles.iter().map(|title| (title.key.clone(), matched(title.title))).collect();
        for (title, (_, index)) in offered.titles.iter().zip(&indexes) {
            if index.is_none() {
                // Sentence 9.
                self.log(&format!("the copy's scan does not list title {}", title.title));
            }
        }
        // An extra in the copy is no reason to let go of the disc: the movie could then not be ripped from either.
        let decides: Vec<Option<u32>> = offered
            .titles
            .iter()
            .zip(&indexes)
            .filter(|(title, _)| !title.role.is_extra())
            .map(|(_, (_, index))| *index)
            .collect();
        if decides.iter().all(Option::is_none) {
            return self.copy_unusable(plan, FallBack::NoneMatched { offered: decides.len() }, hash_errors);
        }
        let added: Vec<TitleRecord> = offered
            .titles
            .iter()
            .filter(|title| !record.titles.iter().any(|known| known.key == title.key))
            .map(new_title)
            .collect();
        if !self.post_edit(move |record| {
            record.titles.extend(added);
            for title in &mut record.titles {
                let Some((_, index)) = indexes.iter().find(|(key, _)| *key == title.key) else {
                    continue;
                };
                title.copy_index = *index;
                if hash_errors {
                    let mut reviews = std::mem::take(&mut title.rip_reviews);
                    reviews.push(ReviewReason::CopyHashErrors);
                    title.rip_reviews = sorted_unique(reviews);
                }
            }
            record.plan = Some(offered);
        }) {
            return Err(cancelled());
        }
        Ok(event(Event::CopyDone { scan_listed_titles: true, hash_errors }))
    }

    /// The end of CopyDisc when the copy's scan failed with `failure` and `message` (T36-R15). With the staging share
    /// lost (`lost_root`) the step gives CopyFailed of Output with ShareUnreachable and `<message>; <sentence 13>`, so
    /// the job waits for the share and scans the kept copy again. A failure that does not take the fallback
    /// (`scan_falls_back`) is the step's own, with `message`. Otherwise `message` goes to job.log as `the copy's scan:
    /// <message>` and the copy cannot be used (`copy_unusable`, sentence 5). The copy is complete and kept in every
    /// case. Def: T36-8.
    fn scan_unusable(&self, plan: &Plan, failure: Failure, message: String, hash_errors: bool) -> Outcome {
        let failed = |failure| Event::CopyFailed { failure, second: false };
        if let Some(lost) = self.lost_root(&[self.job.settings.staging_root.as_deref()]) {
            return Ok(with(failed(SHARE_LOST), format!("{message}; {lost}")));
        }
        if !scan_falls_back(failure) {
            return Ok(with(failed(failure), message));
        }
        self.log(&format!("the copy's scan: {message}"));
        self.copy_unusable(plan, FallBack::ScanFailed, hash_errors)
    }

    /// The end of CopyDisc when the copy cannot be used, for `why` (T36-R15, T36-R25): with a fallback
    /// (`direct_fallback`), the fallen-back plan is posted (`post_fallback`) and the step gives CopyDone {
    /// scan_listed_titles: false, hash_errors }, which the reducer answers with Planned { Direct }; with none,
    /// CopyFailed { Unknown, second: false } with sentence 4 (Z28), or for a DVD sentence 22 (T36-E17). Nothing on
    /// staging is deleted: a copy there is complete. Def: T36-8.
    fn copy_unusable(&self, plan: &Plan, why: FallBack, hash_errors: bool) -> Outcome {
        let failed = |failure| Event::CopyFailed { failure, second: false };
        match direct_fallback(plan, self.job.settings.direct_candidates_max, why) {
            Some((fallen, line)) => {
                self.post_fallback(fallen, &line)?;
                Ok(event(Event::CopyDone { scan_listed_titles: false, hash_errors }))
            }
            None if why == FallBack::Dvd => Ok(unknown(failed, DVD_NO_TITLE_TO_RIP)),
            None => Ok(unknown(failed, NO_TITLE_TO_RIP)),
        }
    }

    /// Posts the fallback `fallen` (T36-R15): the plan in direct mode, and the title records cut with it, none with an
    /// index in the copy's scan; then writes `line`, the fallback's sentence, to job.log. Err is the cancelled result,
    /// with nothing posted or written. Def: T36-8.
    fn post_fallback(&self, fallen: Plan, line: &str) -> Result<(), StepResult> {
        let keys: Vec<String> = fallen.titles.iter().map(|title| title.key.clone()).collect();
        if !self.post_edit(move |record| {
            record.titles.retain(|title| keys.contains(&title.key));
            for title in &mut record.titles {
                title.copy_index = None;
            }
            record.plan = Some(fallen);
        }) {
            return Err(cancelled());
        }
        self.log(line);
        Ok(())
    }

    /// A copy that failed on a read error, with `failure` and the driver's `message` (T36-R15): `message` goes to
    /// job.log as `the copy failed on a read error: <message>`, the record's `copy_read_failures` goes up by one, and
    /// the failed copy's folder `dir` is deleted, since the job may wait for weeks (PU5-R8); a copy whose `backup.txt`
    /// says complete is never deleted (T36-R11). The first such failure, or any with nothing to fall back to, gives
    /// CopyFailed { second: false }, which the reducer answers with Eject (PU5-R11), so the job fails as MediaReadError
    /// after the eject and copies again when the disc is inserted again. A later one with a fallback posts the fallback
    /// with sentence 7 and gives CopyFailed { second: true }, which the reducer answers with Planned { Direct }.
    /// Neither answer keeps a message, so the event carries none. Def: T36-8. Changed: PU5-T6.
    fn read_failure(&self, plan: &Plan, failure: Failure, message: &str, dir: &Path) -> StepResult {
        self.log(&format!("the copy failed on a read error: {message}"));
        let before = self.job.record.copy_read_failures;
        if !self.post_edit(|record| record.copy_read_failures = record.copy_read_failures.saturating_add(1)) {
            return cancelled();
        }
        if !copy_is_complete(&self.job.job_dir) {
            match delete_folder(&self.steps.shares, dir) {
                Ok(()) => self.log(&format!("the copy in {} failed and is deleted", dir.display())),
                Err(error) if error.is_missing() => {}
                Err(error) => self.log(&error.shown(dir)),
            }
        }
        let max = self.job.settings.direct_candidates_max;
        let fallback = if before == 0 { None } else { direct_fallback(plan, max, FallBack::SecondReadError) };
        let Some((fallen, line)) = fallback else {
            return event(Event::CopyFailed { failure, second: false });
        };
        if let Err(result) = self.post_fallback(fallen, &line) {
            return result;
        }
        event(Event::CopyFailed { failure, second: true })
    }

    /// The whole-disc copy of CopyDisc (spec 6.3): `backup.txt` removed, then the copy folder `dir` emptied or made,
    /// the drives listed, then `copy` of the drive's index into `dir`, recorded as `<job dir>/backup.txt` and read as
    /// a rip is: with the job's `RipWatch` on staging, MakeMKV's debug log kept by the rip's rule, and a struggling
    /// drive written to job.log as `the copy: the drive is struggling: <why>` and told to the owner thread, once per
    /// kind (T35-R12). Ok with whether the copy had hash errors (`MSG:5079`); Err with the step's result otherwise: a
    /// folder that cannot be emptied or made is classed by the share check (`staging_write_failure`), a licence
    /// message gives LicenceMessage, a copy that failed on a read error is `read_failure`'s, which deletes it, and any
    /// other failed copy gives CopyFailed { second: false } with its class and sentence (a lost staging share's sends
    /// the job to AwaitingShare) and leaves the folder. Def: T36-7; `read_failure` since T36-8.
    fn copy_whole(&self, plan: &Plan, program: &Path, flags: &MakemkvFlags, dir: &Path) -> Result<bool, StepResult> {
        let failed = |failure| Event::CopyFailed { failure, second: false };
        let out = self.job.job_dir.join(COPY_OUTPUT);
        self.makemkv_ended(failed)?;
        // The folder is begun to be emptied only after the marker of a complete copy is gone (T36-R11), so a folder
        // left partly emptied is never taken for a complete copy. CopyDisc comes here for a complete copy only when
        // the staging share answered and its BDMV was not found (`copy_start`).
        match fs::remove_file(&out) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(unknown(failed, shown(&out, error))),
            _ => {}
        }
        if let Err(error) = empty_folder(&self.steps.shares, dir) {
            return Err(self.not_emptied(failed, dir, error));
        }
        let (drive, _) = self.listing(program, failed)?;
        let health = || self.staging_health();
        let (stalled, erring) = (AtomicBool::new(false), AtomicBool::new(false));
        let rate = self.limits.read_error_rate;
        let struggling = |struggle: Struggle| {
            let (told, why) = match struggle {
                Struggle::NoProgress => (&stalled, "no progress for stall_timeout_s".to_string()),
                Struggle::ReadErrors => (&erring, format!("more than {rate} read errors in a minute")),
            };
            if !told.swap(true, Ordering::SeqCst) {
                self.log(&format!("the copy: the drive is struggling: {why}"));
                if let Some(tell) = &self.steps.struggling {
                    tell(self.id, self.job.generation);
                }
            }
        };
        let watch = RipWatch { staging: &health, struggling: &struggling };
        let on_progress = |fraction: f64| (self.progress)(None, fraction);
        let piece = Work { kind: PaceKind::Copy, title: None, size: disc_bytes(&self.job.job_dir) };
        self.begins(&piece);
        self.started(COPY_OUTPUT, program, &backup_args(flags, drive, dir));
        let copied = match self.ctx(&on_progress, |ctx| copy(ctx, program, flags, drive, dir, &out, &watch)) {
            Ok(copied) => copied,
            Err(error) => {
                self.not_run(COPY_OUTPUT, &error);
                self.check_cancel()?;
                return Err(unknown(failed, format!("the copy could not run: {error}")));
            }
        };
        self.ended(COPY_OUTPUT, &copied.run);
        self.keep_debug_log(COPY_OUTPUT, copied.run.started_unix, &out);
        self.check_cancel()?;
        match copied.outcome {
            CopyOutcome::Copied { hash_errors } => {
                self.is_over(piece, Some(copied.run.elapsed_ms));
                Ok(hash_errors)
            }
            CopyOutcome::Licence { message } => Err(with(Event::LicenceMessage, message)),
            CopyOutcome::Failed { failure, message } if failure.class == FailureClass::MediaReadError => {
                Err(self.read_failure(plan, failure, &message, dir))
            }
            CopyOutcome::Failed { failure, message } => Err(with(failed(failure), message)),
        }
    }

    /// The job's plan, or `failed(Unknown)` with `the job has no plan`.
    fn job_plan(&self, failed: fn(Failure) -> Event) -> Result<&Plan, StepResult> {
        self.job.record.plan.as_ref().ok_or_else(|| unknown(failed, "the job has no plan"))
    }

    /// The staged file of the title `key`: the one `.mkv` of its staging folder (design part 5.6 step 6). A folder that
    /// cannot be listed is an Err naming it and the error, which Probe and Remux feed as class Unknown (design part
    /// 5.2, K9; review round 1, V3). A listing that does not answer within the share limit is sentence 17 with
    /// `timed_out` set, which they feed as a lost share (`unlisted`, T35-E28).
    fn staged_file(&self, key: &str) -> Result<PathBuf, Unlisted> {
        let dir = self.rip_dir(key).ok_or_else(|| "staging_root is unset".to_string())?;
        match step_mkv_files(&self.steps.shares, &dir)?.as_slice() {
            [file] => Ok(file.clone()),
            files => Err(format!("{} holds {} .mkv files, not one", dir.display(), files.len()).into()),
        }
    }

    /// The title `key`'s decision and its final path (design part 5.7 step 11).
    fn decided(&self, key: &str) -> Result<(&FileDecision, &NamedPath), String> {
        let title = self.job.record.titles.iter().find(|title| title.key == key);
        let decision = title.and_then(|title| title.decision.as_ref()).ok_or_else(|| format!("{key} has no decision"))?;
        let path = decision.path.as_ref().ok_or_else(|| format!("{key}'s decision has no final path"))?;
        Ok((decision, path))
    }

    /// `ffprobe`'s header of `file`, recorded as `<key>/<name>`: `header.json` for the rip, `partial-header.json` for
    /// the finished file (FM-R4), and `found-header.json` for a file of the library. The caller reads the cancel token
    /// after it. Def: FM-12. Use: `verify_staged`, `read_header`, `verify_partial`, `remux_extra`, `found_at`,
    /// `has_copies`. Changed: FM-13.
    fn run_header(&self, key: &str, name: &str, ffprobe: &Path, file: &Path) -> Result<FileHeader, HeaderError> {
        let out = self.job.job_dir.join(key).join(name);
        let name = format!("{key}/{name}");
        let _ = fs::remove_file(with_suffix(&out, ".exit.json"));
        self.started(&name, ffprobe, &ffprobe::header_args(file));
        let read = self.ctx(&no_progress, |ctx| ffprobe::header(ctx, ffprobe, file, &out));
        match &read {
            Ok(_) => self.ended_from_file(&name, &out),
            Err(error) => self.not_run(&name, error),
        }
        read.unwrap_or_else(|error| Err(HeaderError::NotRead(format!("ffprobe could not run: {error}"))))
    }

    /// Whether the title `key` has a `header.json`, once a broken one is removed (`remove_a_broken_header`). A job that
    /// an older engine ripped has `mkvmerge.json` in its place. The caller asks before it looks for `ffprobe` and the
    /// rip: when one of the two is missing, every other reader would take the broken file for the rip's header
    /// (`staged_header`). Def: FM-12. Use: `remux`, `extra_header`.
    fn has_header_that_is_not_broken(&self, key: &str) -> bool {
        let header = self.job.job_dir.join(key).join(HEADER);
        remove_a_broken_header(&header);
        header.exists()
    }

    /// The rip's header read into `<key>/header.json`, for a title without one (`has_header_that_is_not_broken`).
    /// `mkvmerge.json` does not do for the copy: it lacks the marks that `final_args` writes, and `mkvmerge` counts
    /// chapters and names some sound formats in its own way (FM-R28). When the read fails or is stopped, `header.json`
    /// goes again, since every later step would take it for the rip's (`staged_header`). The caller reads the cancel
    /// token after it. Def: FM-12. Use: `remux`, `extra_header`.
    fn read_header(&self, key: &str, ffprobe: &Path) -> Result<(), Unlisted> {
        let raw = self.staged_file(key)?;
        self.run_header(key, HEADER, ffprobe, &raw).map(|_| ()).map_err(|error| {
            let _ = fs::remove_file(self.job.job_dir.join(key).join(HEADER));
            read_failed(&String::from(error), &raw, Side::Rip).into()
        })
    }

    /// `staged_header` of this job.
    fn staged_header(&self, key: &str) -> Result<FileHeader, String> {
        staged_header(&self.job.job_dir, key)
    }

    /// `staged_report` of this job's title `planned`.
    fn staged_report(&self, scan: &Scan, typed: &Disc, planned: &PlannedTitle) -> Result<VerifyReport, String> {
        staged_report(&self.job.job_dir, scan, typed, &planned.key, planned.title)
    }

    /// Probe (design part 5.7 step 9): first the staging folder of each extra that is left out is deleted, and what
    /// cannot be is a job.log line (the what-to-keep design, part 9.5). Then `ffprobe` of each main title's staged
    /// file, and in direct mode of each title not wanted, in plan order (`staged_titles`, T36-R29), recorded as
    /// `<key>/ffprobe-streams.json` and kept in memory for Decide. No ffprobe gives ToolMissing { Ffprobe }, so the
    /// file phase waits; a staged file that cannot be found or a probe that fails gives ProbeFailed classed by `reach`
    /// of the staging root (`share_or_unknown`, T35-R14): Unknown with its sentence while it answers.
    fn probe(&self) -> Outcome {
        let failed = |failure| Event::ProbeFailed { failure };
        let plan = self.job_plan(failed)?;
        for title in self.job.record.titles.iter().filter(|title| title.left_out.is_some()) {
            let Some(dir) = self.rip_dir(&title.key) else {
                continue;
            };
            match delete_folder(&self.steps.shares, &dir) {
                Err(error) if !error.is_missing() => self.log(&error.shown(&dir)),
                _ => {}
            }
        }
        let titles: Vec<&PlannedTitle> = staged_titles(plan).collect();
        self.probe_titles(&titles, failed)?;
        Ok(event(Event::ProbeDone))
    }

    /// Probe's runs for `titles`, in their order: `probe` for the titles the passes read, and Decide for one that was
    /// no main title until an answer (`read_named_extras`). What goes wrong is `failed`, or ToolMissing. Def:
    /// what-to-keep plan 6, T7.
    fn probe_titles(&self, titles: &[&PlannedTitle], failed: fn(Failure) -> Event) -> Result<(), StepResult> {
        let ffprobe = self.usable(Tool::Ffprobe)?;
        let staging = [self.job.settings.staging_root.as_deref()];
        let mut probed = Vec::new();
        for planned in titles {
            let key = planned.key.as_str();
            let raw = self.staged_file(key).map_err(|error| self.unlisted(failed, &staging, error))?;
            let out = self.job.job_dir.join(key).join("ffprobe-streams.json");
            let name = format!("{key}/ffprobe-streams.json");
            let _ = fs::remove_file(with_suffix(&out, ".exit.json"));
            self.started(&name, &ffprobe, &probe_args(&raw));
            let read = self.ctx(&no_progress, |ctx| probe(ctx, &ffprobe, &raw, &out));
            match &read {
                Ok(_) => self.ended_from_file(&name, &out),
                Err(error) => self.not_run(&name, error),
            }
            self.check_cancel()?;
            match read {
                Ok(Ok(streams)) => probed.push((key.to_string(), streams)),
                Ok(Err(message)) => return Err(self.share_or_unknown(failed, &staging, message)),
                Err(error) => {
                    return Err(self.share_or_unknown(failed, &staging, format!("ffprobe could not run: {error}")));
                }
            }
        }
        let mut probes = lock(&self.steps.probes);
        for (key, streams) in probed {
            probes.insert((self.id.to_string(), key), streams);
        }
        Ok(())
    }

    /// ExtractSubtitleEvidence (design part 5.7 steps 10 and 10a, PF-6; the what-to-keep design, part 10): what the
    /// titles need measured, for each main title (in direct mode each title not wanted too, `staged_titles`, T36-R29),
    /// in plan order. First the passes of all of them are fixed (`title_runs`: `passes.json`, and by it and the job's
    /// own `keep_tuning_evidence` the runs of `passes::runs`). Then the tools are asked for, each only where a title
    /// that is not complete has a run that starts it (KP4-R8): a missing one gives ToolMissing (design part 5.7,
    /// R5-code-28). Then the runs, a title's reading of step 10 finished before its decode of step 10a starts (design
    /// part 10.7). Step 10 is the worker check (`OCR_MISSING`), ffmpeg's copy of the subtitle tracks into the evidence
    /// file (`step10::extract` over the staged file and the header of `<key>`) and `read_streams`. Step 10a is
    /// `run_pass`.
    /// On a re-run of the unit (a retry after a Decide whose refetch failed, a restart), a title whose files are all
    /// there (`staged_state`) runs nothing, with a job.log line, `<key>: ` and `Runs::skipped_line`, and Decide reads
    /// what the first run left in the job folder and the staged folder (design part 5.10). Of any other title what is
    /// left is deleted first (`clear_measured`) and all its runs start again (notes C3; T5-R12, T5-R13). Their errors
    /// feed DecisionFailed, a staging write classed by the share check (`unit_result`, T5-R56); a cancelled step posts
    /// nothing. It returns no event when every title is done. A staged file that cannot be found and every other unit
    /// failure (a tool's error, a kill at the ceiling, a file error) are classed by `reach` of the staging root
    /// (T35-R14): Unknown while it answers, else Output with ShareUnreachable and `; ` and sentence 13 after the
    /// sentence.
    fn extract_subtitle_evidence(&self) -> Outcome {
        let failed = |failure| Event::DecisionFailed { failure };
        let plan = self.job_plan(failed)?;
        let titles: Vec<&PlannedTitle> = staged_titles(plan).collect();
        self.evidence_of(&titles, plan, &self.plan_to_decide_with(plan))?;
        Ok(StepResult { event: None, message: None })
    }

    /// ExtractSubtitleEvidence's work for `titles` of `plan`, their passes fixed for `decides` (`title_runs`):
    /// `extract_subtitle_evidence` for the titles the passes read, and Decide for one that was no main title until an
    /// answer (`read_named_extras`). No other title is measured again. Def: what-to-keep plan 6, T7.
    fn evidence_of(&self, titles: &[&PlannedTitle], plan: &Plan, decides: &Plan) -> Result<(), StepResult> {
        let failed = |failure| Event::DecisionFailed { failure };
        let (scan, typed) = self.planned_scan().map_err(|error| unknown(failed, error))?;
        let staging = self.job.settings.staging_root.as_deref().ok_or_else(|| unknown(failed, "staging_root is unset"))?;
        let mut to_run = Vec::new();
        for planned in titles {
            to_run.push(self.title_runs(&scan, &typed, plan, decides, planned, staging)?);
        }
        let due = |tool: Tool| to_run.iter().any(|title| title.state != Staged::Complete && title.runs.need(tool));
        // A tool is asked for only where a title still has a run that starts it (KP4-R8).
        let asked = |tool: Tool| if due(tool) { self.usable(tool) } else { Ok(PathBuf::new()) };
        let (ffmpeg, ffprobe) = (asked(Tool::Ffmpeg)?, asked(Tool::Ffprobe)?);
        for TitleRuns { planned, raw, runs, state } in &to_run {
            let key = planned.key.as_str();
            let label_dir = self.job.job_dir.join(key);
            let tuning = tuning_dir(staging, self.id, key);
            // T35-R11, FM-R14: each run of step 10a, the subtitle copy and each packet listing get the longer of the
            // exit wait and the title.
            let title_seconds = typed.title(planned.title).ok().and_then(|title| title.seconds).map_or(0, u64::from);
            let ceiling = pass_ceiling(&self.limits, title_seconds);
            if *state == Staged::Complete {
                if let Some(line) = runs.skipped_line() {
                    self.log(&format!("{key}: {line}"));
                }
                self.passes_are_over(plan, key);
                continue;
            }
            self.clear_measured(staging, key)?;
            if *state == Staged::Incomplete {
                let line = if runs.staged() { CLEARED_INCOMPLETE } else { CLEARED_STOPPED };
                self.log(&format!("{key}: {line}"));
            }
            let on_progress = |fraction: f64| (self.progress)(Some(key), fraction);
            if runs.step10 {
                let Some(worker) = self.steps.ocr.clone().filter(|path| path.is_file()) else {
                    return Err(unknown(failed, OCR_MISSING));
                };
                let ident = self.staged_header(key).map_err(|error| unknown(failed, error))?;
                let evidence = evidence_file(staging, self.id, key);
                let piece = title_piece(PaceKind::Subtitles, Some(plan), key);
                self.begins(&piece);
                let extracted = self.ctx(&no_progress, |ctx| {
                    let log = |line: &str| self.log(line);
                    step10::extract(ctx, &ffmpeg, &ffprobe, raw, &ident, &evidence, &label_dir, ceiling, &log)
                });
                self.check_cancel()?;
                let extracted = match extracted {
                    Ok(extracted) => extracted,
                    Err(error) => return Err(self.unit_end(error)),
                };
                self.is_over(piece, exit_file(&label_dir.join(EVIDENCE_OUTPUT)).map(|(_, ms)| ms));
                let title_work = work_dir(&self.steps.work_root, "ocr", self.id, key);
                let over = self.steps.ocr_cap_override;
                let cap = |events: usize| stream_cap(over, events);
                let log = |line: &str| self.log(line);
                let clear_max = self.job.settings.sub_clear_max_bytes;
                // The number of the title's events, 0 until the first word of them, with which the reading begins.
                let events = AtomicU64::new(0);
                let told = |read: u64, all: u64| {
                    if events.swap(all, Ordering::SeqCst) == 0 {
                        self.begins(&reading_piece(key, Some(all)));
                    }
                    on_progress(read as f64 / all as f64);
                };
                let read = self.ctx(&no_progress, |ctx| {
                    read_streams(
                        ctx,
                        &worker,
                        &extracted,
                        &label_dir,
                        &tuning,
                        &title_work,
                        clear_max,
                        &cap,
                        &log,
                        self.steps.look_every,
                        &told,
                    )
                });
                self.check_cancel()?;
                match read {
                    Ok(TitleRead { measured, .. }) => {
                        let events = Some(events.into_inner()).filter(|events| *events > 0);
                        self.is_over(reading_piece(key, events), measured);
                    }
                    Err(error) => return Err(self.unit_end(error)),
                }
            }
            let title_work = work_dir(&self.steps.work_root, WORK_KIND, self.id, key);
            let piece = runs.audio.pace_kind().map(|kind| title_piece(kind, Some(plan), key));
            let pass_begins = || {
                if let Some(piece) = &piece {
                    self.begins(piece);
                }
            };
            let pass_is_over = |ms: Option<u64>| {
                if let Some(piece) = &piece {
                    self.is_over(piece.clone(), ms);
                }
            };
            let inputs = PassInputs {
                raw,
                job_id: self.id,
                key,
                label_dir: &label_dir,
                tuning: &tuning,
                title_work: &title_work,
                run: &runs.audio,
                ceiling,
                seconds: title_seconds,
                look: self.steps.look_every,
                began: &pass_begins,
                ended: &pass_is_over,
            };
            let log = |line: &str| self.log(line);
            let ended = self.ctx(&on_progress, |ctx| run_pass(ctx, &ffmpeg, &ffprobe, &inputs, &log));
            self.check_cancel()?;
            match ended {
                Ok(PassEnd::Levels { folder, proxy_kept: true }) => {
                    self.log(&format!("{key}: step 10a wrote {folder}, proxy kept"))
                }
                Ok(PassEnd::Levels { folder, proxy_kept: false }) => {
                    self.log(&format!("{key}: step 10a wrote {folder}, no proxy kept"))
                }
                Ok(PassEnd::LevelsAlone { folder }) => self.log(&format!("{key}: step 10a wrote {folder}")),
                Ok(PassEnd::Streamhash) => self.log(&format!("{key}: step 10a wrote streamhash.txt")),
                Ok(PassEnd::NoAudio) => self.log(&format!("{key}: {NO_AUDIO}")),
                Ok(PassEnd::Nothing) => {}
                Err(error) => return Err(self.unit_end(error)),
            }
            self.passes_are_over(plan, key);
        }
        Ok(())
    }

    /// The plan that Decide would use now: `plan` made again when the saved answers change it (`planned_again`), and
    /// refreshed while a lookup is pending (`refreshed_plan`). Where one of the two fails, the plan as it was before:
    /// Decide then stops with the reason.
    fn plan_to_decide_with(&self, plan: &Plan) -> Plan {
        let job = self.job;
        let again = planned_again(&Ctx::from_process(), &job.job_dir).ok().flatten();
        let plan = again.unwrap_or_else(|| plan.clone());
        if !plan.identity.lookup_pending {
            return plan;
        }
        refreshed_plan(&plan, &job.record, &job.job_dir, &job.lookups, &job.settings).unwrap_or(plan)
    }

    /// What runs for the title `planned` of `plan`, and what an earlier run of the step left of it. Its passes are
    /// fixed for `decides`, or for `plan` when that one has no such title.
    fn title_runs<'a>(
        &self,
        scan: &Scan,
        typed: &Disc,
        plan: &Plan,
        decides: &Plan,
        planned: &'a PlannedTitle,
        staging: &str,
    ) -> Result<TitleRuns<'a>, StepResult> {
        let failed = |failure| Event::DecisionFailed { failure };
        let key = planned.key.as_str();
        let raw = self.staged_file(key).map_err(|error| self.unlisted(failed, &[Some(staging)], error))?;
        let label_dir = self.job.job_dir.join(key);
        let today = self.needs_step10(scan, typed, planned).map_err(|error| unknown(failed, error))?;
        let probe = probed(&label_dir).map_err(|error| self.unit_end(error))?;
        let evidence = self.job.settings.keep_tuning_evidence; // the job's own settings (R5-code-33)
        let passes = if self.job.settings.answers().is_ok_and(|answers| answers.before_choices) {
            None
        } else if gets_decided(decides, planned) {
            self.fix_passes(plan_of(decides, plan, key), key, &probe, staging, evidence)?
        } else {
            // Nobody decides it, so nothing of it is needed, and it has no table that could stop the job.
            Some(PassesFile { evidence, ..nothing_due("the title is not wanted") })
        };
        let evidence = passes.as_ref().map_or(evidence, |passes| passes.evidence);
        let runs = passes::runs(passes.as_ref(), evidence, has_audio(&probe), today);
        let state = staged_state(&tuning_dir(staging, self.id, key), &label_dir, &runs);
        Ok(TitleRuns { planned, raw, runs, state })
    }

    /// Fixes the passes of the title `key` in its passes.json before anything of it is measured, and says each of them
    /// in job.log (the what-to-keep design, part 10; KP4-R7). The table is made for what is known now, and `evidence`
    /// says whether the tuning evidence is measured too. When the file there covers the table, that one stays, with
    /// what was measured by it, and only its menu map is written anew. Otherwise the title is measured again, which
    /// job.log says with the first pass that asks for more: what is left of the earlier measure is deleted, and then
    /// the new table is written. None in a job from before the choices, which gets no file. The table's error is the
    /// one that Decide would give.
    fn fix_passes(
        &self,
        plan: &Plan,
        key: &str,
        probe: &FfprobeStreams,
        staging: &str,
        evidence: bool,
    ) -> Result<Option<PassesFile>, StepResult> {
        let failed = |failure| Event::DecisionFailed { failure };
        let stopped = |error: String| self.share_or_unknown(failed, &[Some(staging)], error);
        let (now, inputs) = self.passes_now(plan, key, probe).map_err(stopped)?;
        let Some(now) = now else {
            return Ok(None);
        };
        let (passes, written) = match inputs.measured {
            Ok(Some(measured)) if measured.covers(&now) => {
                let written = measured.menu_map == now.menu_map;
                (PassesFile { menu_map: now.menu_map, ..measured }, written)
            }
            measured => {
                match measured {
                    Ok(Some(measured)) => {
                        let asks_more = |pass: &Pass| !measured.covers_pass(*pass, &now);
                        if let Some(pass) = Pass::ALL.into_iter().find(asks_more) {
                            self.log(&format!("{key}: measured again: {}: {}", pass.name(), now.why(pass)));
                        }
                    }
                    Ok(None) => {}
                    Err(reason) => self.log(&format!(
                        "{key}: passes.json does not read, so this title is measured again: {reason}"
                    )),
                }
                self.clear_measured(staging, key)?;
                (PassesFile { evidence, ..now }, false)
            }
        };
        if !written {
            let path = self.job.job_dir.join(key).join(PASSES_FILE);
            let bytes = serde_json::to_vec_pretty(&passes).map_err(io::Error::from).map(|mut bytes| {
                bytes.push(b'\n');
                bytes
            });
            let write = bytes.and_then(|bytes| write_atomic(&path, &bytes));
            write.map_err(|error| unknown(failed, shown(&path, error)))?;
        }
        for line in passes::lines(key, &passes) {
            self.log(&line);
        }
        Ok(Some(passes))
    }

    /// The table of the passes of the title `key` of `plan` for what is known now (`title_passes`), and what it was
    /// made from.
    fn passes_now(
        &self,
        plan: &Plan,
        key: &str,
        probe: &FfprobeStreams,
    ) -> Result<(Option<PassesFile>, DecideInputs), String> {
        let inputs = engine_decide_inputs(&Ctx::from_process(), self.job, plan, key, probe, LibraryFacts::default())?;
        Ok((title_passes(&inputs)?, inputs))
    }

    /// Deletes what steps 10 and 10a left of the title `key`, in the staged tuning folder and the job folder
    /// (`clear_incomplete`), before they run, so no old result stands beside a new one. While something of it is there,
    /// a staging share that does not answer gives the staging failure and nothing is deleted.
    fn clear_measured(&self, staging: &str, key: &str) -> Result<(), StepResult> {
        let label_dir = self.job.job_dir.join(key);
        let tuning = tuning_dir(staging, self.id, key);
        if tuning.is_dir() || unit_outputs_left(&label_dir) {
            if let Reach::Unreachable(why) = self.steps.shares.reach(staging) {
                return Err(self.unit_end(UnitError::Staging(format!("{}: {why}", tuning.display()))));
            }
        }
        clear_incomplete(&tuning, &label_dir).map_err(|error| {
            let message =
                format!("{}: the incomplete staged tuning folder could not be deleted: {error}", tuning.display());
            self.unit_end(UnitError::Staging(message))
        })
    }

    /// `make_menu_map`, with its news: it begins when a run was started, which is also the step's one progress, and it
    /// is over at every end of the step. The time since the start counts when that run made a map.
    fn timed_menu_map(&self) -> Outcome {
        let piece = Work { kind: PaceKind::MenuMap, title: None, size: None };
        let started = Cell::new(None);
        let made = self.make_menu_map(&|| {
            started.set(Some(Instant::now()));
            self.begins(&piece);
            (self.progress)(None, 0.0);
        });
        let started = started.get().filter(|_| made_a_map(&self.job.job_dir));
        self.is_over(piece, started.map(|started| started.elapsed().as_millis() as u64));
        made
    }

    /// MakeMenuMap (agent mode's engine step, SC-6 to SC-8): has the disc's menu map made, after
    /// ExtractSubtitleEvidence and before Decide, through `menu_map::make_for_job` with this step's job.log, when one
    /// of the job's titles needs it (`map_wanted`), and posts the changes of the notes `menu_map_not_used` and
    /// `menu_map_not_needed` unless the step was cancelled. It never fails and never holds the job.
    ///
    /// Before a run could be started, the job's stale TMDb copies are fetched again, as Decide does it. While one
    /// cannot be, the film's name is owed, and nobody knows the languages of the player, of which a job has only one:
    /// the step gives LookupPending, and Inspecting comes back to it once the name is there (KP4-E24). In every other
    /// case it returns no event. `began` is called once a run was started.
    fn make_menu_map(&self, began: &dyn Fn()) -> Outcome {
        let (steps, job) = (self.steps, self.job);
        let is_on = !job.settings.menu_agent_command.is_off();
        let mut was_fetched = false;
        if is_on && !has_mark(&job.job_dir) {
            let copies = self.refetch_copies(job.record.plan.as_ref());
            if let Err(reason) = copies.for_decide() {
                return Ok(with(Event::LookupPending, reason));
            }
            was_fetched = !copies.log_lines().is_empty();
        }
        let wanted = if is_on { self.map_wanted(was_fetched) } else { None };
        let mut log = |line: &str| self.log(line);
        let host = steps.host.as_ref();
        let (record, settings) = (&job.record, &job.settings);
        let notes = make_for_job(
            &steps.agent,
            host,
            &job.job_dir,
            record,
            settings,
            wanted.as_ref(),
            &self.cancel,
            &mut log,
            began,
        );
        self.post_map_notes(notes);
        Ok(StepResult { event: None, message: None })
    }

    /// Posts the changes of the notes `menu_map_not_used` and `menu_map_not_needed`.
    fn post_map_notes(&self, notes: MapNotes) {
        for (note, change) in [(Note::MenuMapNotUsed, notes.not_used), (Note::MenuMapNotNeeded, notes.not_needed)] {
            if change != NoteChange::Leave {
                self.post_edit(move |record| apply_note(record, note, change));
            }
        }
    }

    /// What the player of the disc's menu needs to know, when the passes.json of one of the titles that get decided
    /// says that the menu can change what is kept of it (the what-to-keep design, part 10; KP4-R9). None when that is
    /// so of no title. A title whose file is not there or does not read could need the map. When a TMDb copy
    /// `was_fetched` since the files were written, a table made now says it instead. A job from before the choices
    /// makes its map as it did, with an English player.
    fn map_wanted(&self, was_fetched: bool) -> Option<MapWanted> {
        let english = || MapWanted { audio_lang: "eng".to_string(), pg_lang: "eng".to_string() };
        let answers = self.job.settings.answers().ok().filter(|answers| !answers.before_choices);
        let (Some(answers), Some(plan)) = (answers, &self.job.record.plan) else {
            return Some(english());
        };
        let (ctx, job_dir) = (Ctx::from_process(), &self.job.job_dir);
        let decides = self.plan_to_decide_with(plan);
        let made_now = |key: &str| {
            let probe = probed(&job_dir.join(key)).ok()?;
            self.passes_now(plan_of(&decides, plan, key), key, &probe).ok()?.0
        };
        let needs_it = |planned: &&PlannedTitle| {
            let key = &planned.key;
            let passes = if was_fetched { made_now(key) } else { job_passes(job_dir, key) };
            passes.is_none_or(|passes| passes.menu_map.due)
        };
        let mut decided = staged_titles(plan).filter(|planned| gets_decided(&decides, planned));
        let planned = decided.find(needs_it)?;
        let (audio_lang, pg_lang) = menu_languages(&answers, &job_work(&ctx, job_dir, &decides, &planned.key));
        Some(MapWanted { audio_lang, pg_lang })
    }

    /// `step10_due` with the staged file's header and the title's log (the rip's or the extraction's, `title_log`). A
    /// header that cannot be read makes no stream removed; the steps that need it say what is wrong with it.
    fn needs_step10(&self, scan: &Scan, typed: &Disc, planned: &PlannedTitle) -> Result<bool, String> {
        let header = staged_header(&self.job.job_dir, &planned.key).ok();
        step10_due(scan, typed, planned, header.as_ref(), self.title_log(&planned.key).as_deref())
    }

    /// One title's decision document (design parts 5.7 step 11, 6.4): `decide_doc` over `engine_decide_inputs` with the
    /// probe Probe kept, or over `read_back_inputs` when this engine run holds none (PF-27, Ruling S74), which writes
    /// the job.log line `<key>: ` and `READ_BACK_LINE` (design part 5.10), first with no library
    /// facts, then rendered again with the `library_facts` of the path the last render chose while they differ from
    /// the facts it was rendered with (Ruling R24.c2: the facts can lead to an edition-named path, whose own facts may
    /// hold a collision). The film folder does not change with the edition, so this settles at once; facts seen before
    /// end it too. A keep-both answer for the plain path whose facts were read ends it at the copy-labelled path decide
    /// gives from that plain path, through `free_copy`'s probe for the next free copy label (phase 3 design, part 6.7;
    /// P3-T11b). The decision fed is the document's (Ruling R24.3). Both reads leave out the job's own files
    /// (`own_files`; design part 7, Z26). Err is the reason the inputs, the library facts (`library_facts`' error,
    /// Ruling W22, or `free_copy`'s) or the decision could not be made; only a library listing that did not answer
    /// within the share limit is an Err with `timed_out` set (T35-E28). The library read is an episode's, of its final
    /// path alone, when the title is filed as an episode (`filed_role`, the owner's Assign titles counted; T42-R17).
    /// `menu` gathers what is said of the job's menu map (`read_job_menu`), and `folder` is what Decide's one look at
    /// the library gave (`look_for_folder`).
    fn title_doc(
        &self,
        ctx: &Ctx,
        plan: &Plan,
        key: &str,
        folder: Option<&WorkFolder>,
        menu: &mut MenuFound,
    ) -> Result<DecideDoc, Unlisted> {
        let own = own_files(&self.job.record);
        let probes = lock(&self.steps.probes).get(&(self.id.to_string(), key.to_string())).cloned();
        let mut inputs = match &probes {
            Some(probes) => engine_decide_inputs(ctx, self.job, plan, key, probes, LibraryFacts::default())?,
            None => {
                let text = staged_text(self.job, key);
                let clear_max = self.job.settings.sub_clear_max_bytes;
                let inputs = read_back_inputs(ctx, &self.job.job_dir, plan, key, text.as_deref(), clear_max)?;
                self.log(&format!("{key}: {READ_BACK_LINE}"));
                inputs
            }
        };
        self.read_job_menu(ctx, key, &mut inputs, menu);
        inputs.folder = folder.cloned();
        let planned = plan.titles.iter().find(|title| title.key == key);
        let filed = planned.map(|planned| filed_role(planned, inputs.overrides.as_ref()));
        let episode = matches!(filed, Some(Ok(PlannedRole::Episode(_))));
        let mut seen = vec![inputs.library.clone()];
        let mut read_at: Option<String> = None; // the path whose facts `inputs.library` holds
        loop {
            let doc = decide_doc(&inputs);
            let path = match &doc.decision {
                DecisionEntry::Results(found) => found.decision.path.clone(),
                DecisionEntry::Skipped { skipped } => return Err(skipped.clone().into()),
            };
            // Phase 3 design, part 6.7 (P3-T11, P3-T11b): a keep-both answer for the colliding path whose facts were
            // read gives a copy-labelled path, which is no new edition, so those facts stand; reading the copy's own
            // facts would decide the plain path again and never settle. Only a path the keep-both rule made from that
            // plain path goes to the probe for the next free copy label.
            let answered = |read: &String| inputs.overrides.as_ref().and_then(|given| given.collision_for(read));
            let kept_both =
                inputs.library.path_collision && read_at.as_ref().and_then(answered) == Some(Collision::KeepBoth);
            if let (true, Some(named), Some(plain)) = (kept_both, &path, &read_at) {
                if named.path != *plain && plain_path_of(&mut inputs).as_ref() == Some(plain) {
                    return free_copy(&mut inputs, doc, named.clone(), &own).map_err(Unlisted::from);
                }
            }
            let style = self.job.settings.edition_style;
            read_at = path.as_ref().map(|named| named.path.clone());
            let shares = &self.steps.shares;
            let facts =
                path.map(|path| library_facts(shares, &path, style, &own, episode)).transpose()?.unwrap_or_default();
            if seen.contains(&facts) {
                return Ok(doc);
            }
            seen.push(facts.clone());
            inputs.library = facts;
        }
    }

    /// Sets `inputs.menu` from the job folder's `menu-map.json`, in the one place every document of the title goes
    /// through (`title_doc`, so `plain_path_of` and `free_copy` too), and gathers into `found` the change of the note
    /// `menu_map_not_used` from the map Decide used (SC-8): No file: nothing changes, no line, the note is left. After
    /// an answer in review `found` then says whether a map is due for this title now. A map that does not read leaves
    /// `inputs.menu` None, writes `menu map: not used: <line>` to job.log for each problem line and sets the note with
    /// `MENU_MAP_NOT_READ`. A map that reads is used, and its identity against the job's disc ID (as the step reads it)
    /// gives the note: it matches, the note is removed; it names another disc, or the job has no disc ID, the note is
    /// set with `MENU_MAP_OTHER_DISC` or `MENU_MAP_NO_DISC_ID`, written once a run as `menu map: not used: <sentence>`.
    /// A set note is not changed by a later title's removal.
    fn read_job_menu(&self, ctx: &Ctx, key: &str, inputs: &mut DecideInputs, found: &mut MenuFound) {
        let note = &mut found.not_used;
        let set = |note: &mut NoteChange, sentence: &str| {
            let first = !matches!(note, NoteChange::Set(_));
            if first {
                *note = NoteChange::Set(sentence.to_string());
            }
            first
        };
        match job_menu(ctx, &self.job.job_dir, key, inputs) {
            None if found.is_due == Some(true) || !self.is_after_an_answer() => {}
            // Where the table has an error, Decide stops with it.
            None => found.is_due = Some(matches!(title_passes(inputs), Ok(Some(now)) if now.menu_map.due)),
            Some(Ok(menu)) => {
                let sentence = match disc_id_of(&self.job.record) {
                    None => Some(MENU_MAP_NO_DISC_ID),
                    Some(id) => match identity(&menu.map, &DiscId::Known(id.to_string())) {
                        Identity::Matches(_) => None,
                        _ => Some(MENU_MAP_OTHER_DISC),
                    },
                };
                match sentence {
                    Some(sentence) if set(note, sentence) => self.log(&format!("{MENU_MAP_NOT_USED_LINE}{sentence}")),
                    Some(_) => {}
                    None if *note == NoteChange::Leave => *note = NoteChange::Remove,
                    None => {}
                }
                inputs.menu = Some(menu);
            }
            Some(Err(problems)) => {
                for line in &problems {
                    self.log(&format!("{MENU_MAP_NOT_USED_LINE}{line}"));
                }
                set(note, MENU_MAP_NOT_READ);
            }
        }
    }

    /// Whether this is the Decide of a job in agent mode that an answer in review started. It runs alone. In Inspecting
    /// MakeMenuMap has just run and said what it had to.
    fn is_after_an_answer(&self) -> bool {
        !self.job.settings.menu_agent_command.is_off() && self.job.record.state != State::Inspecting
    }

    /// Posts the gathered change of the note `menu_map_not_used` (`read_job_menu`) once, and leaves `note` as Leave. A
    /// change means that the job has a map, so the note `menu_map_not_needed`, that none was made, goes with it.
    fn post_menu_note(&self, note: &mut NoteChange) {
        let not_used = std::mem::replace(note, NoteChange::Leave);
        if not_used != NoteChange::Leave {
            self.post_map_notes(MapNotes { not_used, not_needed: NoteChange::Remove });
        }
    }

    /// The look at the library for the folder of the film or show of `plan` (LF-R1; `folders::look`) under `root`, the
    /// library root of the plan's kind. None, with nothing read, when the job has no TMDb record of the plan's identity
    /// (the one the title documents name the files with) or the root is blank, as no path is built then (LF-R7). A
    /// file of remembered folders that does not read is the job.log line `folders: <error>`, and none is known then. So
    /// is the job's own folder.json, which then counts as absent. Err as `folders::look`'s, or the refusal line of the
    /// job's answers. Def: LF-T3.
    fn look_for_folder(&self, ctx: &Ctx, plan: &Plan, root: Option<&str>) -> Result<Option<Look>, Unlisted> {
        let Some((root, identity)) = configured_root(root).zip(plan.identity.tmdb) else { return Ok(None) };
        let options = replay_options(&self.job.job_dir);
        let recording = resolve_recording(ctx, None, &self.job.job_dir.display().to_string());
        let answers = recording.ok().and_then(|recording| replay_answers(ctx, &recording, &options).ok());
        let record = answers.and_then(|answers| answers.recorded).filter(|record| record.identity == identity);
        let Some(record) = record.filter(|record| (record.identity.kind == TmdbKind::Tv) == (plan.kind == Kind::Tv))
        else {
            return Ok(None);
        };
        let overrides = replay_overrides(ctx, &options).map_err(|refused| refused.line)?;
        let remembered = self.steps.store.folders().map(|file| file.folders).unwrap_or_else(|error| {
            self.log(&format!("folders: {error}"));
            Vec::new()
        });
        let ask = Ask {
            root: root.to_string(),
            settings: self.job.settings.clone(),
            now: self.steps.store.settings().0,
            record,
            answer: overrides.and_then(|overrides| overrides.folder),
            earlier: self.job_folder(ctx).unwrap_or_else(|error| {
                self.log(&format!("folders: {error}"));
                None
            }),
            remembered,
        };
        look(&self.steps.shares, &ask).map(Some)
    }

    /// The job's folder.json; None when there is none. Err is `read_work_folder`'s sentence, which names the file.
    fn job_folder(&self, ctx: &Ctx) -> Result<Option<WorkFolder>, String> {
        let path = self.job.job_dir.join(FOLDER_COPY);
        match fs::metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            _ => read_work_folder(ctx, &path).map(Some).map_err(|refused| refused.line),
        }
    }

    /// Keeps `folder` as the job's folder.json, which a replay reads, and removes an older one when there is none
    /// (LF-R15). Err is `<path>: <error>`.
    fn keep_folder(&self, folder: Option<&WorkFolder>) -> Result<(), String> {
        let path = self.job.job_dir.join(FOLDER_COPY);
        let kept = match folder {
            Some(folder) => serde_json::to_vec_pretty(folder).map_err(io::Error::from).and_then(|mut bytes| {
                bytes.push(b'\n');
                write_atomic(&path, &bytes)
            }),
            None => match fs::remove_file(&path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => removed,
            },
        };
        kept.map_err(|error| shown(&path, error))
    }

    /// What a look gave, in job.log.
    fn log_look(&self, look: &Look) {
        if let Some(gone) = look.folder.as_ref().and_then(|folder| folder.gone.as_ref()) {
            self.log(&format!("{LIBRARY_FOLDER}{gone}{IS_GONE}"));
        }
        if let Some(listed) = look.listed {
            let found = look.folder.as_ref().map_or(0, |folder| folder.found.len());
            let (names, seconds) = (listed.names, listed.seconds);
            let plural = if names == 1 { "" } else { "s" };
            let looks = if found == 1 { "looks" } else { "look" };
            self.log(&format!(
                "{LIBRARY_FOLDER}{names} folder name{plural} read in {seconds:.1} s, {found} {looks} like this one"
            ));
        }
        let Some(folder) = &look.folder else { return };
        if let Some(name) = &folder.using {
            let how = match folder.how {
                Some(FolderHow::Id) => " (the same ID)",
                Some(FolderHow::Answer) => " (your answer)",
                Some(FolderHow::Remembered) => " (remembered)",
                None => "",
            };
            self.log(&format!("{LIBRARY_FOLDER}{name}{how}"));
        }
    }

    /// `<key>/decide.json` (design part 7.1): the document with the audio rule's and lazymkv's versions as its last two
    /// keys, through `dumps` with `INDENT1_ASCII` and a newline, written with write_atomic.
    fn write_decide_json(&self, doc: DecideDoc) -> Result<(), String> {
        let path = self.job.job_dir.join(&doc.label).join("decide.json");
        let version = lazymkv_core::VERSION.to_string();
        let engine = EngineDecideDoc { doc, audio_rule_version: RULE_VERSION, lazymkv_version: version };
        let value = serde_json::to_value(&engine).map_err(|error| shown(&path, error))?;
        let text = format!("{}\n", dumps(&value, Style::INDENT1_ASCII));
        write_atomic(&path, text.as_bytes()).map_err(|error| shown(&path, error))
    }

    /// The plan Decide decides with, posted to the record before any title is decided (spec 10.1): the plan made again
    /// or refreshed, and no decision for a title it does not want or that is an extra now, so no saved record shows
    /// such a title with a decision (T34-R5, KP6-R10). The edit is persisted with Decide's own transition. Err is the
    /// cancelled result. Def: phase 3 pull request 4, Task 7.
    fn post_plan(&self, plan: &Plan) -> Result<(), StepResult> {
        let posted = plan.clone();
        let undecided = plan.titles.iter().filter(|title| has_no_decision(&title.role));
        let undecided: Vec<String> = undecided.map(|title| title.key.clone()).collect();
        if !self.post_edit(move |record| {
            for title in record.titles.iter_mut().filter(|title| undecided.contains(&title.key)) {
                title.decision = None;
            }
            record.plan = Some(posted);
        }) {
            return Err(cancelled());
        }
        Ok(())
    }

    /// Reads what Probe and ExtractSubtitleEvidence passed over in a job that keeps extras (the what-to-keep design,
    /// part 9.5; KP6-E19): each main title of `plan`, the plan made again or refreshed, that is no main title in the
    /// record's plan. That is an extra, or a title that was not wanted, which may have been an extra before. A step
    /// that ended in the middle of this left the record's plan as it was, so the next one starts here again, and
    /// `staged_state` skips the runs that are complete. A plan that a late lookup refreshed has the main titles that it
    /// had, since a refresh never changes which titles are extras (KP6-E22), so only an answer adds one. A title that
    /// was left out has no file, and the step fails with `not_copied`: a sheet refuses such an answer, so only a
    /// `review.json` that was changed by hand holds one. Def: what-to-keep plan 6, T7.
    fn read_named_extras(&self, plan: &Plan) -> Result<(), StepResult> {
        if !keeps_extras(&self.job.settings) {
            return Ok(());
        }
        let failed = |failure| Event::DecisionFailed { failure };
        let before: BTreeSet<&str> = self.job_plan(failed)?.main_titles().map(|title| title.key.as_str()).collect();
        let titles: Vec<&PlannedTitle> =
            plan.main_titles().filter(|title| !before.contains(title.key.as_str())).collect();
        if titles.is_empty() {
            return Ok(());
        }
        let left_out = self.job.record.titles.iter().filter_map(|title| Some((title, title.left_out.as_deref()?)));
        for (title, why) in left_out {
            if titles.iter().any(|planned| planned.key == title.key) {
                return Err(unknown(failed, not_copied(title.scan_title, &title.key, why).message));
            }
        }
        self.probe_titles(&titles, failed)?;
        self.evidence_of(&titles, plan, plan)
    }

    /// Each title `plan` does not want (T34-R5): the `<key>/decide.json` an earlier Decide wrote for it removed, and
    /// one line written in job.log: sentence 22, `<key>: not wanted; nothing is filed for it and its rip is kept`, or
    /// for a title whose record shows no finished rip or extraction (`attempts` 0) `NEVER_EXTRACTED_LINE` (OR-11). Its
    /// key, its record and its rip, if any, stay. Err is `<path>: <error>` of a decide.json that is there and cannot be
    /// removed. The decide.json of an extra that was a main title before goes too, with no line; one that cannot be
    /// removed is one line in job.log, since an extra never holds the movie. Def: phase 3 pull request 4, Task 7.
    /// Changed: OR-11; what-to-keep plan 6, T6.
    fn leave_out_not_wanted(&self, plan: &Plan) -> Result<(), String> {
        for planned in plan.titles.iter().filter(|title| has_no_decision(&title.role)) {
            let key = planned.key.as_str();
            let path = self.job.job_dir.join(key).join("decide.json");
            match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    let sentence = shown(&path, error);
                    if !planned.role.is_extra() {
                        return Err(sentence);
                    }
                    self.log(&format!("{key}: {sentence}; the old decision was not deleted"));
                }
                _ => {}
            }
            if planned.role.is_extra() {
                continue;
            }
            let mut titles = self.job.record.titles.iter();
            let never = titles.find(|title| title.key == key).is_some_and(|title| title.attempts == 0);
            let line = if never { NEVER_EXTRACTED_LINE } else { NOT_WANTED_LINE };
            self.log(&format!("{key}: {line}"));
        }
        Ok(())
    }

    /// Decide (design parts 5.7 step 11, 8.4): the job's stale TMDb copies fetched again first (Ruling T4-R9; one that
    /// cannot be fetched, or a season still owed (`for_decide`, Ruling RR1-R2a), gives LookupPending in Inspecting and
    /// DecisionFailed { Unknown } otherwise, with `refetch_stale`'s sentences); then the plan made again from the saved
    /// answers when they change it (`planned_again`, T34-R6); the plan refreshed from the saved answers while it is
    /// lookup-pending (R24.2); a plan that wants no title fails with `no title of this job is wanted`; for a plan made
    /// again or refreshed each title that was no main title is read (`read_named_extras`), and the plan is posted to
    /// the record with no decision for a title it does not want (`post_plan`), persisted with Decide's own transition;
    /// each title not wanted left out (`leave_out_not_wanted`: its decide.json removed and sentence 22 in job.log);
    /// each wanted title's `title_doc`; `same_path_reviews` and `copy_hash_reviews` over the titles' decisions, written
    /// back into their documents; each `<key>/decide.json`; the decisions and the colliding paths [ENG-22] recorded;
    /// then `decision_done`. A failure gives DecisionFailed { Unknown } with its sentence. A title whose step 10 ran
    /// decides only when its staged text can be reached: an unreachable staging share waits for the share, as a failed
    /// staged write does (T5-R56; Task 15's review round 1).
    ///
    /// Before anything else it asks `reach` of the plan kind's library root, when that root is set, as File does
    /// (Ruling W22, review round 1's V7): a root that does not answer gives ShareLost (T35-R14) with `the library
    /// share holding <root> does not answer (<why>); the library was not read, and the job decides again once the
    /// share answers`. Once its title documents are built, and before any decision is collected, written or posted, it
    /// asks `reach` of that root again, as File's second `reach` does, made unconditional because every new film's
    /// folder reads NotFound anyway (std reads Windows' 53 and 67 as NotFound): a root that no longer answers gives
    /// ShareLost with `the library share holding <root> does not answer (<why>); what was read of the library was not
    /// used, and the job decides again once the share answers`, and no decide.json is written and no decision or
    /// collision recorded (review round 1 of pull request 3, R28). So a share that does not answer before or after
    /// Decide's reads never reads as an empty library. An unset root asks nothing, as the namer then gives no path. A
    /// title document that cannot be built, a library read that fails included, is DecisionFailed classed by `reach` of
    /// that root (`share_or_unknown`, T35-R14): Unknown with its error while it answers.
    ///
    /// Before the first title it looks once for the library folder that the film or show has already
    /// (`look_for_folder`), and gives what it found to every title's document. Once the second `reach` has answered, it
    /// keeps that as the job's folder.json (`keep_folder`), before the first decide.json, and says in job.log what the
    /// look gave. When Decide ends earlier, folder.json stays as it was (LF-R3, LF-R15).
    fn decide(&self) -> Outcome {
        let failed = |failure| Event::DecisionFailed { failure };
        let mut plan = self.job_plan(failed)?.clone();
        // A season still owed is the Err too, so no Decide runs with it missing (Ruling RR1-R2a).
        if let Err(reason) = self.refetch_copies(Some(&plan)).for_decide() {
            return Ok(match self.job.record.state {
                State::Inspecting => with(Event::LookupPending, reason),
                _ => unknown(failed, reason),
            });
        }
        let ctx = Ctx::from_process();
        // T34-R6: answers that change the plan make it again at every Decide, from the plan the titles were ripped by.
        let again = planned_again(&ctx, &self.job.job_dir).map_err(|error| unknown(failed, error))?;
        let made_again = again.is_some();
        if let Some(again) = again {
            plan = again;
        }
        let settings = &self.job.settings;
        let library = library_root(&plan, settings);
        if let Some(root) = library {
            if let Reach::Unreachable(why) = self.steps.shares.reach(root) {
                let head = library_unanswered(root, &why);
                return Ok(with(
                    Event::ShareLost,
                    format!("{head}; the library was not read, and the job decides again once the share answers"),
                ));
            }
        }
        let refreshed = plan.identity.lookup_pending;
        if refreshed {
            let job = self.job;
            let refreshed = refreshed_plan(&plan, &job.record, &job.job_dir, &job.lookups, &job.settings);
            plan = refreshed.map_err(|error| unknown(failed, error))?;
        }
        if plan.main_titles().next().is_none() {
            return Ok(unknown(failed, NOTHING_WANTED));
        }
        if made_again || refreshed {
            // Before the plan is posted: a step that ends here leaves the title what it was in the record, so the next
            // Decide reads it again.
            self.read_named_extras(&plan)?;
            self.post_plan(&plan)?;
        }
        if let Err(error) = self.leave_out_not_wanted(&plan) {
            return Ok(unknown(failed, error));
        }
        let look = self.look_for_folder(&ctx, &plan, library);
        let look = look.map_err(|error| self.unlisted(failed, &[library], error))?;
        let folder = look.as_ref().and_then(|look| look.folder.as_ref());
        let mut docs = Vec::new();
        // SC-8: one post of the note `menu_map_not_used` for the whole Decide run, from the map it used.
        let mut menu = MenuFound { not_used: NoteChange::Leave, is_due: None };
        for planned in plan.main_titles() {
            let key = planned.key.as_str();
            let ran = self.job.job_dir.join(key).join(READING).join("summary.json").is_file();
            if let (true, Some(root)) = (ran, self.job.settings.staging_root.as_deref()) {
                if let Reach::Unreachable(why) = self.steps.shares.reach(root) {
                    let text = tuning_dir(root, self.id, key).join(READING);
                    let error = UnitError::Staging(format!("{}: {why}", text.display()));
                    return Ok(self.unit_end(error));
                }
            }
            let doc = self.title_doc(&ctx, &plan, &planned.key, folder, &mut menu);
            if doc.is_err() {
                self.post_menu_note(&mut menu.not_used);
            }
            docs.push(doc.map_err(|error| self.unlisted(failed, &[library], error))?);
        }
        self.post_menu_note(&mut menu.not_used);
        if let Some(due) = menu.is_due {
            let notes = after_an_answer(&self.job.record, due, &mut |line: &str| self.log(line));
            self.post_map_notes(notes);
        }
        if let Some(root) = library {
            if let Reach::Unreachable(why) = self.steps.shares.reach(root) {
                let head = library_unanswered(root, &why);
                return Ok(with(
                    Event::ShareLost,
                    format!(
                        "{head}; what was read of the library was not used, and the job decides again once the share \
                         answers"
                    ),
                ));
            }
        }
        let mut decisions = Vec::new();
        for doc in &docs {
            match &doc.decision {
                DecisionEntry::Results(found) => decisions.push(found.decision.clone()),
                DecisionEntry::Skipped { skipped } => return Ok(unknown(failed, skipped.clone())),
            }
        }
        same_path_reviews(&mut decisions);
        copy_hash_reviews(&self.job.record, &mut decisions);
        for (doc, decision) in docs.iter_mut().zip(&decisions) {
            if let DecisionEntry::Results(found) = &mut doc.decision {
                found.decision = decision.clone();
            }
        }
        self.check_cancel()?;
        self.keep_folder(folder).map_err(|error| unknown(failed, error))?;
        if let Some(look) = &look {
            self.log_look(look);
        }
        for doc in docs {
            self.write_decide_json(doc).map_err(|error| unknown(failed, error))?;
        }
        let collisions: BTreeSet<String> = decisions
            .iter()
            .filter(|decision| decision.reviews.contains(&ReviewReason::PathCollision))
            .filter_map(|decision| decision.path.as_ref().map(|path| path.path.clone()))
            .collect();
        let decided = decisions.clone();
        if !self.post_edit(move |record| {
            for decision in decided {
                if let Some(title) = record.titles.iter_mut().find(|title| title.key == decision.title_key) {
                    title.decision = Some(decision);
                }
            }
            for path in collisions {
                add_collision(record, path);
            }
        }) {
            return Err(cancelled());
        }
        Ok(event(decision_done(&decisions)))
    }

    /// CheckSpace in Decided (design part 5.8, S54): `staged_remux_check` of the staged files' sizes, read before the
    /// `Promises` lock, against the library root of the plan's kind, its result through `space_result`. Sizes that
    /// cannot be read give ShareLost only when staging does not answer, and otherwise the plan's estimate (review round
    /// 1, V3 and RR1-6(b)). An unset library root or `staging_root` gives ShareLost saying so. Its share reads all come
    /// before the check locks the promises (engine.md:584). The check runs through `with_room`, reading the staged
    /// sizes again at each run, so while it is short on the staging volume (a library on that volume) the rips of filed
    /// jobs go first (design part 9.5, T35-R25). A SpaceShort's record names the shortage alone (sentence 15), and
    /// staged files that could not be read are a job.log line `check space: the staged files could not be read:
    /// <error>` (the final review of review round 1, N1).
    fn remux_space(&self) -> Outcome {
        let Some(plan) = &self.job.record.plan else {
            return Ok(none("the job has no plan"));
        };
        let settings = &self.job.settings;
        let (name, library) = match plan.kind {
            Kind::Movie => ("movies_root", settings.movies_root.as_deref()),
            Kind::Tv => ("tv_root", settings.tv_root.as_deref()),
        };
        let Some(library) = library else {
            return Ok(self.space_result(SpaceCheck::lost(format!("{name} is unset"))));
        };
        let Some(staging) = settings.staging_root.as_deref() else {
            return Ok(self.space_result(SpaceCheck::lost("staging_root is unset".to_string())));
        };
        self.check_cancel()?;
        let shares = self.steps.shares.as_ref();
        let mut unread = None;
        let checked = self.with_room(staging, &mut || {
            let staged = staged_bytes(staging, self.id, plan, &self.job.record.titles);
            unread = staged.as_ref().err().cloned();
            staged_remux_check(staged, plan, staging, library, shares, &self.steps.promises, self.id)
        });
        // The record names the shortage alone; staged files that could not be read stay a job.log line (N1).
        if let (Event::SpaceShort, Some(error)) = (&checked.event, unread) {
            self.log(&format!("check space: the staged files could not be read: {error}"));
        }
        Ok(self.space_result(checked))
    }

    /// Remux (design part 5.7 step 13): for each wanted planned title in plan order (T34-R5), the partial folder made
    /// inside its library root when missing, never the root itself (Review Focus 3; Rulings W15, M12), then `ffmpeg`'s
    /// copy of its staged file into its partial file (`final_args`: the decision's layout, `-y`), recorded as
    /// `<key>/remux-ffmpeg.txt`, its progress forwarded with the title key. No ffmpeg gives ToolMissing { Ffmpeg }, and
    /// no ffprobe ToolMissing { Ffprobe } before a title is copied, since VerifyFile reads the new file with it. A
    /// copy that cannot be built or fails gives RemuxFailed { Unknown } with its sentence, and the staged file stays. A
    /// staged file that cannot be found and a copy that fails or is killed by `COPY_STALLED` are classed by `reach` of
    /// the staging root and then the title's library root (`share_or_unknown`, T35-R10, T35-R14): while one does not
    /// answer, RemuxFailed is Output with ShareUnreachable and its sentence is followed by `; ` and sentence 13.
    ///
    /// FM-R28: a title whose rip an older engine read with mkvmerge has its header read first (`read_header`), so that
    /// the arguments and the check of the new file come from one program's answer. A read that fails is classed as the
    /// copy's failure is.
    ///
    /// Once the tools are found, the job's Remux promise becomes `remux_promise` of the staged sizes, read here on the
    /// step's thread (`refine_remux_promise`; engine.md:585, Ruling T3-17-a), when `staging_root` and the plan kind's
    /// library root are set. Each title asks `reach` of its library root before it touches the share, the call that
    /// connects with the stored credential (design part 6.1); a root that does not answer gives ShareLost (T35-R14)
    /// with `<key>: the library share holding <root> does not answer (<why>); the remux was not started, and it runs
    /// once the share answers`, so a restart into Remuxing writes nothing to a share it has not reached (engine.md:590,
    /// as File does since review round 1's V7).
    ///
    /// The partial folder is made with `fs::create_dir`, whose error is ignored when the folder is then a folder
    /// (std's own `create_dir_all` test, covering AlreadyExists and a race). Otherwise `reach` of the library root is
    /// asked again, and a root that no longer answers gives the ShareLost above with its sentence (T35-E22). When it
    /// answers and the library root is a folder, it gives RemuxFailed { Unknown } with `<folder>: <error>`; when it is
    /// not, RemuxFailed { Unknown } with
    /// `<key>: the library root <root> is not a folder (<error>); the engine never creates a library root, so the remux
    /// was not started, and a retry once the folder exists runs it`, keeping the OS error, so a dropped share (53, 67)
    /// is told apart from a missing folder (3) (review round 1 of pull request 3, R25).
    fn remux(&self) -> Outcome {
        let failed = |failure| Event::RemuxFailed { failure };
        let plan = self.job_plan(failed)?;
        let ffmpeg = self.usable(Tool::Ffmpeg)?;
        let settings = &self.job.settings;
        let library = library_root(plan, settings);
        if let (Some(staging), Some(library)) = (settings.staging_root.as_deref(), library) {
            let staged = staged_bytes(staging, self.id, plan, &self.job.record.titles);
            let (shares, promises) = (self.steps.shares.as_ref(), &self.steps.promises);
            refine_remux_promise(staged, library, shares, promises, self.id);
        }
        let (scan, typed) = self.planned_scan().map_err(|error| unknown(failed, error))?;
        for planned in plan.main_titles() {
            let key = planned.key.as_str();
            let (decision, path) = self.decided(key).map_err(|error| unknown(failed, error))?;
            let root_lost = |why: &str| {
                let head = library_unanswered(&path.root, why);
                let sentence = format!("{key}: {head}; the remux was not started, and it runs once the share answers");
                with(Event::ShareLost, sentence)
            };
            if let Reach::Unreachable(why) = self.steps.shares.reach(&path.root) {
                return Ok(root_lost(&why));
            }
            // T35-R14: a tool or file error of the remux is classed by the staging root, then the library root.
            let roots = [settings.staging_root.as_deref(), Some(path.root.as_str())];
            let partial = partial_path(&path.root, self.id, key);
            if let Some(folder) = partial.parent() {
                match fs::create_dir(folder) {
                    Err(_) if folder.is_dir() => {}
                    Err(error) => {
                        // T35-E22: a root that stopped answering since the `reach` above is met as that check meets it.
                        if let Reach::Unreachable(why) = self.steps.shares.reach(&path.root) {
                            return Ok(root_lost(&why));
                        }
                        let root = &path.root;
                        let message = if Path::new(root).is_dir() {
                            format!("{}: {error}", folder.display())
                        } else {
                            format!(
                                "{key}: the library root {root} is not a folder ({error}); the engine never creates a \
                                 library root, so the remux was not started, and a retry once the folder exists runs it"
                            )
                        };
                        return Ok(unknown(failed, message));
                    }
                    Ok(()) => {}
                }
            }
            let has_header = self.has_header_that_is_not_broken(key);
            // VerifyFile reads the new file with it, so nothing is copied while it is missing.
            let ffprobe = self.usable(Tool::Ffprobe)?;
            if !has_header {
                let read = self.read_header(key, &ffprobe);
                self.check_cancel()?;
                read.map_err(|error| self.unlisted(failed, &roots, error))?;
            }
            let staged = self.staged_report(&scan, &typed, planned).map_err(|error| unknown(failed, error))?;
            let header = self.staged_header(key).map_err(|error| unknown(failed, error))?;
            let raw = self.staged_file(key).map_err(|error| self.unlisted(failed, &roots, error))?;
            let args = final_args(&partial, &decision.layout, &staged, &header, &raw);
            let args = args.map_err(|error| unknown(failed, error))?;
            // Without its size the copy runs as well, and only reports no progress.
            let raw_bytes = fs::metadata(&raw).map_or(0, |meta| meta.len());
            let ran = self.run_remux(key, &ffmpeg, &args, &raw, raw_bytes);
            self.check_cancel()?;
            if let Err(message) = ran {
                return Ok(self.share_or_unknown(failed, &roots, message));
            }
        }
        Ok(event(Event::RemuxDone))
    }

    /// The copy of the title `key`'s rip, of `raw_bytes`, into its partial file with the arguments `args`, recorded as
    /// `<key>/remux-ffmpeg.txt`. What the check of an earlier copy left goes first (`remove_check`). Err is its
    /// sentence, which calls `raw` `the rip`. The caller reads the cancel token after it, before it judges the error
    /// (FM-R31). Use: `remux`, `remux_extra`. Changed: FM-12, FM-13.
    fn run_remux(
        &self,
        key: &str,
        ffmpeg: &Path,
        args: &[String],
        raw: &Path,
        raw_bytes: u64,
    ) -> Result<(), String> {
        let out = self.job.job_dir.join(key).join(REMUX_OUT);
        let name = format!("{key}/{REMUX_OUT}");
        let _ = fs::remove_file(with_suffix(&out, ".exit.json"));
        self.remove_check(key);
        let piece = title_piece(PaceKind::Remux, self.job.record.plan.as_ref(), key);
        self.begins(&piece);
        self.started(&name, ffmpeg, args);
        let on_progress = |fraction: f64| (self.progress)(Some(key), fraction);
        let ran = self.ctx(&on_progress, |ctx| copy_final(ctx, ffmpeg, args, raw_bytes, &out));
        match &ran {
            Ok(_) => self.ended_from_file(&name, &out),
            Err(error) => self.not_run(&name, error),
        }
        if let Ok(Ok(())) = &ran {
            self.is_over(piece, exit_file(&out).map(|(_, ms)| ms));
        }
        let ran = ran.unwrap_or_else(|error| Err(format!("the remux could not run: {error}")));
        ran.map_err(|message| renamed(&message, raw, Side::Rip))
    }

    /// Removes what `check_copy` left of an earlier copy of the title `key`: `copy-check.json` and the files of its
    /// listings (`PIECE`), of which the next check may write fewer. Def: FM-13. Use: `run_remux`.
    fn remove_check(&self, key: &str) {
        let folder = self.job.job_dir.join(key);
        let _ = fs::remove_file(folder.join(COPY_CHECK));
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(PIECE) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Compares the finished file `partial` of the title `key` with its rip (FM-R16, FM-R18 to FM-R20): the packets and
    /// bytes in FFmpeg's report of the copy, with MakeMKV's numbers in `header`, the rip's; then the pieces, each
    /// listed from the rip and then from the finished file (`list_piece`), as `<key>/piece-<n>-rip` and
    /// `<key>/piece-<n>-file`. The first step with a difference is the last one. The tracks are those of `layout`, in
    /// the finished file's order, and `staged` has their numbers in the rip. A pass and a difference are kept in
    /// `<key>/copy-check.json`, where `pieces` is how many were compared; a read that failed leaves no such file. The
    /// cancel token is read after each run, before its error is judged (FM-R31). Progress goes on under the title's
    /// key, an equal part for each listing.
    ///
    /// A track without MakeMKV's numbers gives a line in job.log: its packets are counted only by what FFmpeg read and
    /// what it wrote. These two agree also when FFmpeg passed over a hole in the rip, so then its line about one
    /// (`met_a_hole`) is a failed read of the rip.
    ///
    /// FM-R35: where FFmpeg wrote what it read and only MakeMKV's numbers are other ones, the fault is the rip's. With
    /// a difference of the finished file beside it, that one is the fault, and all the sentences are told.
    ///
    /// FM-R34: a file that is compared whole has to list as many packets as FFmpeg read or wrote (`miscounted`), else
    /// its read has failed. Def: FM-13. Use: FM-13.
    fn check_copy(
        &self,
        key: &str,
        layout: &Layout,
        staged: &VerifyReport,
        header: &FileHeader,
        ffprobe: &Path,
        partial: &Path,
    ) -> Result<(), CopyFault> {
        let pairs = track_pairs(layout, staged).map_err(|message| CopyFault::RipUnread(message.into()))?;
        // Without the report no track is named in it, which is a difference (`count_differences`).
        let report = fs::read(with_suffix(&self.job.job_dir.join(key).join(REMUX_OUT), ".stderr")).unwrap_or_default();
        let report = String::from_utf8_lossy(&report);
        let lacking = pairs.iter().filter(|pair| !has_makemkv_numbers(pair, header)).count();
        if lacking > 0 {
            self.log(&format!(
                "{key}: the rip's header lacks MakeMKV's numbers for {lacking} of the {} tracks, so the packet counts \
                 of these are compared only between what ffmpeg read and what it wrote",
                pairs.len()
            ));
            if met_a_hole(&report) {
                let message = format!(
                    "ffmpeg could not read a part of the rip ({HOLE}), and the rip's header lacks MakeMKV's numbers, \
                     which would show what is missing. The disc has to be ripped again"
                );
                return Err(CopyFault::RipHasHole(message));
            }
        }

        let counts = copy_counts(&report);
        let counted = count_differences(&pairs, header, &counts);
        let of_the_rip_alone = counted.file.is_empty() && !counted.rip.is_empty();
        let mut differences = counted.all();
        let mut compared = 0;
        if differences.is_empty() {
            let raw = self.staged_file(key);
            let unless_cancelled = || if self.cancel.is_cancelled() { Err(CopyFault::Cancelled) } else { Ok(()) };
            unless_cancelled()?;
            let raw = raw.map_err(|Unlisted { message, timed_out }| {
                CopyFault::RipUnread(Unlisted { message: format!("{}: {message}", Side::Rip.name()), timed_out })
            })?;
            let in_rip: Vec<(u32, StreamKind)> = pairs.iter().map(|pair| pair.on(Side::Rip)).collect();
            let in_file: Vec<(u32, StreamKind)> = pairs.iter().map(|pair| pair.on(Side::Finished)).collect();
            let seconds = picture_seconds(header);
            let wanted = pieces(seconds, &pairs);
            let done = |listings: usize| (self.progress)(Some(key), listings as f64 / (2 * wanted.len()) as f64);
            for piece in wanted {
                let n = compared + 1;
                let whole = |side: Side, listing: PieceListing| match miscounted(&pairs, side, &listing, &counts) {
                    Some(message) if *piece == Piece::Whole => Err(message),
                    _ => Ok(listing),
                };
                let name = format!("{key}/{PIECE}{n}-rip");
                let rip = self.list_piece(&name, ffprobe, &raw, *piece, seconds, &in_rip);
                unless_cancelled()?;
                let rip = rip.map_err(|message| read_failed(&message, &raw, Side::Rip));
                let rip = rip.and_then(|rip| whole(Side::Rip, rip));
                let rip = rip.map_err(|message| CopyFault::RipUnread(message.into()))?;
                done(2 * n - 1);
                let name = format!("{key}/{PIECE}{n}-file");
                let file = self.list_piece(&name, ffprobe, partial, *piece, seconds, &in_file);
                unless_cancelled()?;
                let file = file.map_err(|message| read_failed(&message, partial, Side::Finished));
                let file = file.and_then(|file| whole(Side::Finished, file)).map_err(CopyFault::FileUnread)?;
                done(2 * n);
                compared = n;
                differences = piece_differences(&pairs, *piece, seconds, &rip, &file);
                if !differences.is_empty() {
                    break;
                }
            }
        }
        self.keep_check(key, &pairs, &counts, compared, &differences);
        let said = differences.join("; ");
        if differences.is_empty() {
            Ok(())
        } else if of_the_rip_alone {
            Err(CopyFault::RipMiscounted(said))
        } else {
            Err(CopyFault::Differs(format!("the finished file differs from the rip: {said}")))
        }
    }

    /// One listing of `check_copy`, with `ffprobe` (`read_piece`), recorded as `<name>` of the job folder, of which
    /// only `.stderr` and `.exit.json` exist. Err is its sentence, with the file's name. The caller reads the cancel
    /// token after it. Def: FM-13. Use: `check_copy`.
    fn list_piece(
        &self,
        name: &str,
        ffprobe: &Path,
        file: &Path,
        piece: Piece,
        seconds: u64,
        tracks: &[(u32, StreamKind)],
    ) -> Result<PieceListing, String> {
        let out = self.job.job_dir.join(name);
        let _ = fs::remove_file(with_suffix(&out, ".exit.json"));
        self.started(name, ffprobe, &piece_args(file, piece, seconds));
        let read = self.ctx(&no_progress, |ctx| read_piece(ctx, ffprobe, file, piece, seconds, tracks, &out));
        match &read {
            Ok(_) => self.ended_from_file(name, &out),
            Err(error) => self.not_run(name, error),
        }
        read.unwrap_or_else(|error| Err(format!("ffprobe could not run: {error}")))
    }

    /// Writes `<key>/copy-check.json`: for each track its numbers in the two files and the packets and bytes that
    /// FFmpeg wrote, which are missing when its report does not name the track; how many pieces were compared; and the
    /// differences. One that cannot be written is a line in job.log: it is for the user and for a report, and nothing
    /// reads it again. Def: FM-13. Use: `check_copy`.
    fn keep_check(&self, key: &str, pairs: &[TrackPair], counts: &CopyCounts, compared: usize, differences: &[String]) {
        let track = |pair: &TrackPair| {
            let mut track = json!({"rip": pair.rip, "file": pair.finished});
            if let Some(count) = counts.written.get(&pair.finished) {
                track["packets"] = json!(count.packets);
                track["bytes"] = json!(count.bytes);
            }
            track
        };
        let tracks: Vec<Value> = pairs.iter().map(track).collect();
        let check = json!({"tracks": tracks, "pieces": compared, "differences": differences});
        let path = self.job.job_dir.join(key).join(COPY_CHECK);
        let written = serde_json::to_vec_pretty(&check).map_err(io::Error::from).and_then(|mut bytes| {
            bytes.push(b'\n');
            write_atomic(&path, &bytes)
        });
        if let Err(error) = written {
            self.log(&shown(&path, error));
        }
    }

    /// VerifyFile in Remuxing (design part 5.7 step 14): for each main title of the plan (T34-R5), `ffprobe`'s header
    /// of its partial file, recorded as `<key>/partial-header.json`, then `verify_final` against the decision's layout,
    /// the scan title and the staged file's report, then the comparison with the rip (`check_copy`). The first title
    /// with a difference gives FileVerifyFailed { Unknown } with its sentence, also in job.log, and nothing is filed
    /// (FM-R20). A read that fails gives the same with its own, which says which of the two files it was. It is classed
    /// first by `reach` of the root whose file was read (`share_or_unknown`, T35-R14), as is a partial file whose size
    /// cannot be read: the staging root for the rip, the title's library root for the partial file, and both for a
    /// difference from the rip. While that root does not answer the event is Output with ShareUnreachable. No ffprobe
    /// gives ToolMissing { Ffprobe }. When every title passes, each title's `filed` records its final path and its
    /// partial file's size with `mtime_unix` 0, the verified size that File reads after a restart (RP-7, design part
    /// 6.5); File then records the filed file's own.
    ///
    /// The `filing.json` of an earlier filing goes first (KP6-R14), so that File files every title anew. One that
    /// cannot be removed gives FileVerifyFailed { Unknown } with `<path>: <error>`.
    fn verify_partial(&self) -> Outcome {
        let failed = |failure| Event::FileVerifyFailed { failure };
        let filing = self.job.job_dir.join(FILING_FILE);
        match fs::remove_file(&filing) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Ok(unknown(failed, shown(&filing, error)));
            }
            _ => {}
        }
        let plan = self.job_plan(failed)?;
        let ffprobe = self.usable(Tool::Ffprobe)?;
        let (scan, typed) = self.planned_scan().map_err(|error| unknown(failed, error))?;
        let staging = self.job.settings.staging_root.as_deref();
        let mut verified = Vec::new();
        for planned in plan.main_titles() {
            let key = planned.key.as_str();
            let (decision, path) = self.decided(key).map_err(|error| unknown(failed, error))?;
            let partial = partial_path(&path.root, self.id, key);
            let read = self.run_header(key, PARTIAL_HEADER, &ffprobe, &partial);
            self.check_cancel()?;
            let library = [Some(path.root.as_str())];
            let finished = read.map_err(|error| {
                let message = read_failed(&String::from(error), &partial, Side::Finished);
                self.log(&format!("{key}: {message}"));
                self.share_or_unknown(failed, &library, message)
            })?;
            let staged = self.staged_report(&scan, &typed, planned).map_err(|error| unknown(failed, error))?;
            let title = typed.title(planned.title).map_err(|error| unknown(failed, error))?;
            let report = verify_final(&decision.layout, title, &staged, &finished);
            if !report.ok {
                let message = report.mismatches.join("; ");
                self.log(&format!("{key}: the partial file's verification failed: {message}"));
                return Ok(unknown(failed, message));
            }
            let header = self.staged_header(key).map_err(|error| unknown(failed, error))?;
            if let Err(mut fault) = self.check_copy(key, &decision.layout, &staged, &header, &ffprobe, &partial) {
                // For a film alone: its job has failed and offers Retry, and an extra is only left out.
                match &mut fault {
                    CopyFault::RipHasHole(message) => {
                        message.push_str(": Retry copies the same rip and fails the same way");
                    }
                    CopyFault::RipMiscounted(message) => message.push_str(RETRY_ONCE),
                    _ => {}
                }
                if let Some(said) = fault.sentence() {
                    self.log(&format!("{key}: {said}"));
                }
                return match fault {
                    CopyFault::Cancelled => Err(cancelled()),
                    CopyFault::Differs(message) => {
                        Ok(self.share_or_unknown(failed, &[staging, library[0]], message))
                    }
                    CopyFault::RipUnread(error) => Ok(self.unlisted(failed, &[staging], error)),
                    CopyFault::RipHasHole(message) | CopyFault::RipMiscounted(message) => {
                        Ok(self.share_or_unknown(failed, &[staging], message))
                    }
                    CopyFault::FileUnread(message) => Ok(self.share_or_unknown(failed, &library, message)),
                };
            }
            let size = fs::metadata(&partial).map(|meta| meta.len());
            let size = size.map_err(|error| {
                self.share_or_unknown(failed, &library, format!("{}: {error}", partial.display()))
            })?;
            verified.push((key.to_string(), FiledFile { path: path.path.clone(), size, mtime_unix: 0 }));
        }
        if !self.post_edit(move |record| {
            for (key, filed) in verified {
                if let Some(title) = record.titles.iter_mut().find(|title| title.key == key) {
                    title.filed = Some(filed);
                }
            }
        }) {
            return Err(cancelled());
        }
        Ok(event(Event::FileVerified))
    }

    /// File (design parts 5.7 step 14, 6.5): for each wanted planned title in plan order (T34-R5), the final path's
    /// missing folders made, then the partial file renamed into it with `rename_no_replace`, and the filed file's path,
    /// size and modification time recorded. A file already at the final path (LIB-8: it appeared between the decision
    /// and the rename) holds the job with `collided` (phase 3 design, part 6.7; Def: P3-T11. Use: P3-T16):
    /// FileCollided, whose row deletes the partial file, and the record keeps the colliding path [ENG-22]. An earlier
    /// rename is taken as done, as design part 6.5 says after a restart in Verified, when the partial file is gone and
    /// the final path holds a file of the verified size (the title's `filed` size, RP-7). A partial file that is gone
    /// with any other file at the final path (another size, or no verified size recorded) is a collision and holds the
    /// job with `collided` (Ruling T32-E8: the row deletes the partial file anyway and the approval remuxes again); a
    /// partial file that is gone with nothing at the final path gives FileFailed { Unknown }, unless the folder that
    /// was picked is gone too (LF-R11, below). Off Windows, where
    /// `rename_no_replace` is a hard link then a remove (S13), a rename stopped between the two leaves both names on
    /// one file (`one_file`): its partial name is then removed and the rename taken as done, and a remove that fails
    /// after the link gives FileFailed { Unknown } with a message saying the final path holds the file. On Windows
    /// `MoveFileExW` renames in one step, so that half state cannot arise and those branches are not compiled (Ruling
    /// T3-4-b).
    ///
    /// L7 (design part 6.5, Ruling W28): once `create_dir_all` of the final path's folder returns Ok or
    /// `AlreadyExists`, that folder is opened with `fs::read_dir` before the rename. A folder that is present but
    /// cannot be opened, as phase 0's experiment 9 met on the share, holds the job with `collided` (phase 3 design,
    /// part 6.7: it clears by itself within minutes, and the approval remuxes again), and renames nothing. The folder
    /// opened is the title's own, never the library root, so LIB-7 stands. Any other `create_dir_all` error gives
    /// FileFailed with `<folder>: <error>`, classed by `reach` of the library root (`share_or_unknown`, T35-E21):
    /// Unknown while it answers. A rename that fails with nothing moved aside is classed the same way, with
    /// `<partial> could not be renamed to <path>: <error>`; a replacing rename that fails, and every failure after a
    /// file was moved aside, stay Unknown.
    ///
    /// LF-R11: the library folder that the job's folder.json names for the film or show is never made here. It gets one
    /// metadata read right before `create_dir_all`, and when it is gone while the library root answers `reach`, the job
    /// is held with `folder_gone`: FileCollided with `folder_found`, and the question open again. Decide lets no job
    /// with an open question come this far, so an open folder.json is such a hold that a crash or a stop cut short: the
    /// job is held again, before any title is looked at. A folder.json that does not read cannot say which folder was
    /// picked: a title that is still to be filed gives FileFailed { Unknown } with `<key>: <its sentence>`. A title
    /// that is in no place, neither as a partial file nor at its final path, asks for the folder too: a title that was
    /// filed before the job was cut short went away with it, and the job is held in the same way.
    ///
    /// Replace (phase 3 design, part 6.7; Def: P3-T11. Use: P3-T16): for a title whose final path has a `Replace`
    /// answer in the job's review.json, and only then, `replace_existing` moves the file found at exactly that path
    /// into the job's `replaced` folder just before the rename; a rename that still finds a file is a collision, and so
    /// is another file than the one that the answer is for (RP-E83). A review.json that cannot be read gives
    /// FileFailed { Unknown } with its error, before anything is renamed.
    /// Ruling T32-E22: once a file was moved aside, a rename that fails for any reason but a file at the path puts it
    /// back with `put_back_with` (never replacing) and logs one job.log line, and the step fails as before; a put-back
    /// that fails, and a hold for a file that appeared at the path after the move, end their sentence and job.log line
    /// with `The library file that was at <final path> is now at <path under replaced>.`
    ///
    /// The job's own files (T33-R5 to T33-R7; Def: T33-10): the rename is `place_with` over `rename_into_place` and
    /// `replace_into_place`. A file at the final path that is the job's own (`is_own` over `own_files` of the step's
    /// record, read immediately before the replacing rename) is replaced in place, with the job.log line `<key>: <path>
    /// held the job's earlier file, which was replaced`, and `replace_existing` is never called for it. Nor is it
    /// called for a file that `is_own` cannot read: that file is left to `place_with`, whose own read of it fails the
    /// step (`NotPlaced::Failed`). Anything else there is met as a file at the path always was. A replacing rename that
    /// fails gives FileFailed { Unknown } with
    /// `<partial> could not replace <path>: <error>`, and both files stay. Once a title is recorded as filed, its
    /// earlier library file at another path is deleted when it is still the job's own, or left with the note
    /// `old_file_kept` (`settle_earlier`), which never fails the step. An earlier file that is no longer there gets one
    /// job.log line and no note (ruling T33-E20).
    ///
    /// T34-R15 (phase 3 pull request 4, Task 8): no earlier file at the final path of a main title in this run is
    /// deleted (`settle_unless_filed_there`). Once every main title is filed and settled, each title the plan does
    /// not want is settled by `settle_not_wanted`: its filed file deleted while it is still the job's own, or left
    /// with the note `old_file_kept`, its `filed` and `in_library` cleared, and its own partial file deleted.
    ///
    /// Each title first asks `reach` of its library root, the call that connects with the stored credential (design
    /// part 6.1), and asks again before it reports a partial file gone, because std reads Windows' ERROR_BAD_NETPATH
    /// and ERROR_BAD_NET_NAME as NotFound: only a NotFound on a share that answers counts as a partial file gone or a
    /// final path holding no file. A root that does not answer gives ShareLost (T35-R14) with `<key>: the library share
    /// holding <root> does not answer (<why>); the partial file <partial> was not checked or renamed, and the job files
    /// it once the share answers`. Any other metadata error, the filed file's included, gives FileFailed naming the
    /// title, the path and the error, classed by `reach` of the library root (`share_or_unknown`, T35-R14): Unknown
    /// while it answers (design part 5.2; review round 1, V7 and RR1-9).
    ///
    /// Once every title is filed, `remember_answers` writes the job's answers as the disc's remembered decision (phase 3
    /// design, part 6.6); it feeds no event and never changes the outcome. Then the job's `Replace` answers are
    /// forgotten from its review.json (T33-R7) with the job.log line `the replace answers of this filing are used and
    /// forgotten`; an Err of that is the one job.log line `forget: <error>` and changes nothing else.
    ///
    /// The what-to-keep design, part 9.5: then the film is in the library, and for a plan with extras `file_extras`
    /// files them. What it has put there is in the job folder's `filing.json` (KP6-R14), which this step reads first:
    /// a main title that stands there was filed by an earlier run of the step that a stop or a lost share ended among
    /// the extras. It is not filed again, wherever its file is now, and its entry goes to the record.
    fn file(&self) -> Outcome {
        let failed = |failure| Event::FileFailed { failure };
        let plan = self.job_plan(failed)?;
        let review = review_store::read(&self.job.job_dir).map_err(|error| unknown(failed, error))?;
        let answers = review.as_ref().map(|file| file.overrides.clone()).unwrap_or_default();
        let own = own_files(&self.job.record);
        // T34-R15: each main title's key and final path in this run. No settle deletes a file at one of them. A main
        // title with no decision or no path fails the step here, before anything in the library is touched.
        let finals = plan
            .main_titles()
            .map(|planned| {
                let (_, path) = self.decided(&planned.key).map_err(|error| unknown(failed, error))?;
                Ok((planned.key.clone(), path.path.clone()))
            })
            .collect::<Result<Vec<(String, String)>, StepResult>>()?;
        // A plan without extras has no filing.json, and none is read.
        let extras = plan.extras().next().is_some();
        let mut filing = if extras { self.read_filing() } else { Filing::new() };
        // An extra that an earlier run has placed is not deleted either.
        let ours = paths_of(&finals, &filing);
        let folder = self.job_folder(&Ctx::from_process());
        let folder = folder.map(|folder| folder.filter(|folder| Some(folder.identity) == plan.identity.tmdb));
        let mut job_root = None;
        let mut placed = Vec::new();
        for planned in plan.main_titles() {
            let key = planned.key.as_str();
            let (_, path) = self.decided(key).map_err(|error| unknown(failed, error))?;
            job_root.get_or_insert(path.root.as_str());
            if let Some(entry) = filing.get(key) {
                if !self.post_edit(filed_as(key, entry.clone())) {
                    return Err(cancelled());
                }
                continue;
            }
            // T33-R6: the title's earlier library file as the step's record held it, before `record_filed` replaces it.
            let title = self.job.record.titles.iter().find(|title| title.key == key);
            let earlier = title.and_then(|title| title.in_library.clone());
            let partial = partial_path(&path.root, self.id, key);
            let target = Path::new(&path.path);
            let unanswered = |why: &str| {
                let (head, stays) = (library_unanswered(&path.root, why), partial.display());
                format!(
                    "{key}: {head}; the partial file {stays} was not checked or renamed, and the job files it once the \
                     share answers"
                )
            };
            if let Reach::Unreachable(why) = self.steps.shares.reach(&path.root) {
                return Ok(with(Event::ShareLost, unanswered(&why)));
            }
            if let Ok(Some(folder)) = &folder {
                if folder.open {
                    return self.folder_gone(key, folder);
                }
            }
            let library = [Some(path.root.as_str())];
            let present = match fs::metadata(&partial) {
                Ok(_) => true,
                Err(error) if error.kind() == io::ErrorKind::NotFound => false,
                Err(error) => {
                    let shown = partial.display();
                    let message =
                        format!("{key}: {shown}: {error}; the partial file was not checked, so it was not renamed");
                    return Ok(self.share_or_unknown(failed, &library, message));
                }
            };
            if !present {
                let title = self.job.record.titles.iter().find(|title| title.key == key);
                let verified = title.and_then(|title| title.filed.as_ref()).map(|filed| filed.size);
                let found = match fs::metadata(target) {
                    Ok(meta) => Some(meta).filter(|meta| meta.is_file()),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                    Err(error) => {
                        let (shown, gone) = (&path.path, partial.display());
                        let message = format!(
                            "{key}: {shown}: {error}; the final path was not checked, and the partial file {gone} was \
                             not found"
                        );
                        return Ok(self.share_or_unknown(failed, &library, message));
                    }
                };
                match (found, verified) {
                    (Some(meta), Some(size)) if meta.len() == size => {
                        let shown = &path.path;
                        self.log(&format!("{key}: the partial file is gone and {shown} holds the verified file"));
                        placed.push((key.to_string(), self.record_filed(key, path)?));
                        self.settle_earlier(key, earlier.as_ref(), path, &ours)?;
                        continue;
                    }
                    (Some(_), _) => {
                        // Ruling T32-E8: a file at the final path that is not the job's is a collision, partial or not.
                        let sentence = format!(
                            "{} already exists and is not the verified file, and the partial file {} is gone",
                            path.path,
                            partial.display()
                        );
                        return self.collided(key, &path.path, &sentence);
                    }
                    (None, _) => {
                        // A share that stopped answering since the first `reach` reports a missing path as NotFound.
                        if let Reach::Unreachable(why) = self.steps.shares.reach(&path.root) {
                            return Ok(with(Event::ShareLost, unanswered(&why)));
                        }
                        // LF-R11: a title filed before the job was cut short went away with its folder.
                        let folder = folder.as_ref().ok().and_then(Option::as_ref);
                        if let Some(ended) = self.without_its_folder(key, folder, path, &unanswered) {
                            return ended;
                        }
                        let (gone, shown) = (partial.display(), &path.path);
                        let message = format!("the partial file {gone} is gone and {shown} holds no file");
                        return Ok(unknown(failed, message));
                    }
                }
            }
            // LF-R11: the folder that was picked is never made here.
            let folder = folder.as_ref().map_err(|error| unknown(failed, format!("{key}: {error}")))?;
            if let Some(ended) = self.without_its_folder(key, folder.as_ref(), path, &unanswered) {
                return ended;
            }
            if let Some(folder) = target.parent() {
                match fs::create_dir_all(folder) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => {
                        // T35-E21: a final folder that cannot be made is classed by the library root.
                        let message = format!("{}: {error}", folder.display());
                        return Ok(self.share_or_unknown(failed, &library, message));
                    }
                }
                // L7 (Ruling W28): a folder that is present but cannot be opened stops the rename.
                if let Err(error) = fs::read_dir(folder) {
                    let sentence = format!(
                        "{} is present but cannot be opened ({error}); this clears by itself within minutes",
                        folder.display()
                    );
                    return self.collided(key, &path.path, &sentence);
                }
            }
            self.check_cancel()?;
            let replaces = answers.collision_answer(&path.path).filter(|answer| answer.action == Collision::Replace);
            let moved = match replaces {
                // T33-R7: a replace answer never applies to the job's own file, which `place_with` replaces. A file
                // that cannot be read is not moved aside either: `place_with` meets the same error and fails the step.
                Some(answer) if matches!(is_own(target, &own), Ok(false)) => {
                    self.replace_existing(key, path, target, &partial, answer)?
                }
                _ => None,
            };
            // Ruling T32-E22: once the library file was moved aside, a rename that fails puts it back, or says where
            // it is when it cannot be put back.
            let now_at =
                |moved: &Path| format!("The library file that was at {} is now at {}.", path.path, moved.display());
            let rename = |from: &Path, to: &Path| self.steps.rename_into_place(from, to);
            let replace = |from: &Path, to: &Path| self.steps.replace_into_place(from, to);
            match place_with(&partial, target, &own, &rename, &replace) {
                Ok(Placed::Renamed) => {}
                Ok(Placed::ReplacedOwn) => {
                    self.log(&format!("{key}: {} held the job's earlier file, which was replaced", path.path));
                }
                #[cfg(not(windows))]
                Err(NotPlaced::Taken) if one_file(&partial, target) => {
                    // Design part 6.5: an earlier rename stopped between its hard link and its remove.
                    if let Err(error) = fs::remove_file(&partial) {
                        return Ok(unknown(failed, half_done(&partial, &path.path, &error)));
                    }
                    let shown = &path.path;
                    self.log(&format!("{key}: {shown} already held the partial file, so the rename was finished"));
                }
                Err(NotPlaced::Taken) => {
                    let sentence = format!("{} already exists", path.path);
                    // Something appeared at the path after the move: putting the library file back would replace it.
                    let note = moved.as_deref().map(now_at).unwrap_or_default();
                    return self.collided_noting(key, &path.path, &sentence, &note);
                }
                Err(NotPlaced::ReplaceFailed(error)) => {
                    // Both files stay: the job's own file at the path and the partial file.
                    let mut message = format!("{} could not replace {}: {error}", partial.display(), path.path);
                    if let Some(moved) = moved.as_deref() {
                        message = format!("{message}. {}", now_at(moved));
                    }
                    return Ok(unknown(failed, message));
                }
                #[cfg(not(windows))]
                Err(NotPlaced::Failed(error)) if one_file(&partial, target) => {
                    // The hard link was made and only the remove of the partial name failed.
                    return Ok(unknown(failed, half_done(&partial, &path.path, &error)));
                }
                Err(NotPlaced::Failed(error)) => {
                    let mut message = format!("{} could not be renamed to {}: {error}", partial.display(), path.path);
                    let Some(moved) = moved.as_deref() else {
                        // T35-E21: with nothing moved aside, the rename's failure is classed by the library root.
                        return Ok(self.share_or_unknown(failed, &library, message));
                    };
                    let landing = put_back_landing(&path.root, self.id, key);
                    match put_back_with(moved, target, &landing, &rename, &|from, to| copy_checked(from, to)) {
                        Ok(()) => {
                            let shown = moved.display();
                            self.log(&format!(
                                "{key}: the rename failed, so the library file moved to {shown} was put back at {}",
                                path.path
                            ));
                        }
                        Err(refused) => {
                            message = format!("{message}; {refused}. {}", now_at(moved));
                            self.log(&format!("{key}: {message}"));
                        }
                    }
                    return Ok(unknown(failed, message));
                }
            }
            placed.push((key.to_string(), self.record_filed(key, path)?));
            self.settle_earlier(key, earlier.as_ref(), path, &ours)?;
        }
        // T34-R15: once every wanted title is filed and settled, each title not wanted is settled.
        if let Some(job_root) = job_root {
            for planned in plan.titles.iter().filter(|title| title.role == PlannedRole::NotWanted) {
                self.settle_not_wanted(&planned.key, job_root, &ours)?;
            }
        }
        if let Some(review) = &review {
            self.remember_answers(plan, review);
        }
        if let (Some(root), Some((_, filed))) = (job_root, finals.first()) {
            let answer = review.as_ref().and_then(|review| review.overrides.folder.as_ref());
            if let Err(error) = folder.and_then(|folder| self.remember_folder(plan, folder, answer, root, filed)) {
                self.log(&format!("folders: {error}"));
            }
        }
        // T33-R7: a replace answer is used once; keep-both answers stay, so a re-filing keeps the copy label.
        match review_store::forget_collisions(&self.job.job_dir, &|answer| answer.action != Collision::Replace) {
            Ok(true) => self.log("the replace answers of this filing are used and forgotten"),
            Ok(false) => {}
            Err(error) => self.log(&format!("forget: {error}")),
        }
        if extras {
            filing.extend(placed);
            self.file_extras(plan, filing, &finals)?;
        }
        Ok(event(Event::FileDone))
    }

    /// The job folder's `filing.json`, an empty one with a job.log line when it cannot be read.
    fn read_filing(&self) -> Filing {
        read_filing(&self.job.job_dir).unwrap_or_else(|error| {
            self.log(&format!("{error}; it counts as absent"));
            Filing::new()
        })
    }

    /// The end of `file` (the what-to-keep design, part 9.5; KP6-R4 to R9): each extra that has its rip is remuxed with
    /// all its tracks but copies of others and put beside the film, one after another in plan order. One that has the
    /// picture and the sound of another is left out once that one is in the library (`read_extras`, `Compared`). The
    /// film is filed, and nothing here changes that. An extra that cannot be filed is left out of this filing, with a
    /// note and a line in job.log; a later filing of the job tries it again. Err only for a root that does not answer:
    /// ShareLost, and the job goes on among the extras once the share is back.
    ///
    /// A cancel leaves out the extra it meets and all later ones (KP6-R7), and the step ends in FileDone all the same.
    /// Their lines in job.log are the owner thread's (`stopped_lines`), since the end of the engine, which leaves out
    /// none, raises the same token.
    ///
    /// The notes of an earlier filing about this plan's titles go first, and those about extras without a rip are set
    /// again. Def: what-to-keep plan 6, T6.
    fn file_extras(&self, plan: &Plan, filing: Filing, finals: &[(String, String)]) -> Result<(), StepResult> {
        let Some((_, film)) = plan.main_titles().next().and_then(|main| self.decided(&main.key).ok()) else {
            return Ok(());
        };
        let left_out = |key: &str| self.title_record(key).and_then(|title| title.left_out.clone());
        let heads: Vec<String> = plan.titles.iter().map(|title| left_out_line(&title.key, "")).collect();
        let without: Vec<String> =
            plan.extras().filter_map(|extra| Some(left_out_line(&extra.key, &left_out(&extra.key)?))).collect();
        self.post_for_extra(move |record| {
            let of_a_title = |detail: &str| heads.iter().any(|head| detail.starts_with(head));
            record.notes.retain(|noted| noted.note != Note::ExtraLeftOut || !of_a_title(&noted.detail));
            for detail in without {
                add_note(Note::ExtraLeftOut, detail)(record);
            }
        });
        let mut work = ExtrasWork {
            film,
            scan: self.planned_scan(),
            tools: RefCell::default(),
            unwritten: write_filing(&self.job.job_dir, &filing).err(),
            ours: paths_of(finals, &filing),
            looks: RefCell::default(),
            filing,
        };
        let with_rip: Vec<&PlannedTitle> = plan.extras().filter(|extra| left_out(&extra.key).is_none()).collect();
        let mut compared = self.read_extras(&work, plan, &with_rip)?;
        let show = show_disc(plan, &self.job.record.fingerprint);
        let mut unnamed = 0;
        let mut open: Vec<OpenExtra<'_>> = Vec::new();
        for extra in plan.extras() {
            let PlannedRole::Extra { kind, name } = &extra.role else { continue };
            let name = name.as_deref().filter(|name| extra_title(Some(name)).is_some());
            unnamed += usize::from(name.is_none());
            if left_out(&extra.key).is_none() {
                open.push(OpenExtra { extra, kind: *kind, name, number: unnamed });
            }
        }
        // Filed, found there already or left out: its final file is not to come any more (KP6-E24).
        let is_over = |key: &str| self.is_over(title_piece(PaceKind::Remux, Some(plan), key), None);
        // Those that an earlier run of this filing has placed, and then those that this one finds or puts there.
        let mut there: BTreeSet<String> = work.filing.keys().cloned().collect();
        while !open.is_empty() {
            // Made again each time: an extra that could not be filed does not count any more.
            let choice = compared.choice(&there);
            let stays = |open: &OpenExtra<'_>| !choice.repeats.contains_key(&open.extra.key);
            let next = open.remove(open.iter().position(stays).unwrap_or(0));
            let key = next.extra.key.as_str();
            let borrowed = choice.names.get(key);
            let (kind, name) = match borrowed {
                Some((kind, name)) => (*kind, Some(name.as_str())),
                None => (next.kind, next.name),
            };
            let file_name = extra_name(name, next.number, next.extra.seconds, show.as_ref());
            let path = |copy: Option<u32>| extra_path(film, kind, &file_name, copy);
            let (copies, copies_words) = compared.copies(key);
            let repeats = open.iter().map(|open| &open.extra.key).filter(|open| {
                choice.repeats.get(*open).is_some_and(|repeat| repeat.of == key)
            });
            let repeats: Vec<String> = repeats.cloned().collect();
            let one = OneExtra {
                extra: next.extra,
                path: &path,
                named: name.is_some(),
                borrowed: borrowed.map(|_| compared.chosen_subtitles(key, &copies)),
                copies,
                copies_words,
                repeats,
            };
            let mut made = None;
            let ended = self.file_extra(&mut work, &one, &mut made);
            let at = match &ended {
                Ok(()) => work.filing.get(key).map(|filed| filed.path.clone()),
                Err(NotFiled::NoPlace { at, .. }) => Some(at.clone()),
                Err(_) => None,
            };
            self.extra_ended(&work, key, ended, made.as_deref())?;
            is_over(key);
            let Some(at) = at else {
                compared.sums.remove(key);
                continue;
            };
            there.insert(key.to_string());
            let file_name = Path::new(&at).file_stem().unwrap_or_default().to_string_lossy();
            for repeat in &one.repeats {
                let lacks = choice.repeats.get(repeat).map_or(&[][..], |repeat| &repeat.lacks);
                let why = repeats::same_words(&file_name, lacks);
                self.extra_ended(&work, repeat, Err(NotFiled::NoPlace { why, at: at.clone() }), None)?;
                is_over(repeat);
            }
            open.retain(|open| !one.repeats.contains(&open.extra.key));
        }
        Ok(())
    }

    /// The record of the title `key`.
    fn title_record(&self, key: &str) -> Option<&TitleRecord> {
        self.job.record.titles.iter().find(|title| title.key == key)
    }

    /// What can be known of `extras` before the first is filed: which of them hold a track that is a copy of another
    /// one, and which are another one again. Their headers say which leave that open (`repeats::to_read`), and only
    /// those are read, once (the design of 2026-12-30). One that cannot be read is compared with none, and job.log says
    /// why: `file_extra` files it with every track, or leaves it out when what stopped the read stops its copy too, as
    /// a missing FFmpeg does (FM-R25). Err is ShareLost. Changed: FM-13 (the headers of an old job's extras are read
    /// first).
    fn read_extras(
        &self,
        work: &ExtrasWork<'_>,
        plan: &Plan,
        extras: &[&PlannedTitle],
    ) -> Result<Compared, StepResult> {
        let main = plan.main_titles().next().map_or("", |main| main.key.as_str());
        let mut compared = Compared {
            rips: Vec::new(),
            sums: BTreeMap::new(),
            answers: self.job.settings.answers().ok(),
            work: job_work(&Ctx::from_process(), &self.job.job_dir, plan, main),
        };
        let Some(answers) = &compared.answers else {
            return Ok(compared);
        };
        let staging = [self.job.settings.staging_root.as_deref()];
        for extra in extras {
            match self.extra_header(work, &extra.key, &staging) {
                Ok(()) => compared.rips.extend(self.extra_rip(work, extra)),
                Err(why) => {
                    if self.not_compared(&extra.key, why)?.is_break() {
                        break;
                    }
                }
            }
        }
        let to_read = repeats::to_read(&compared.rips, answers);
        for rip in compared.rips.iter().filter(|rip| to_read.contains(&rip.key)) {
            match self.extra_sums(work, rip) {
                Ok(sums) => {
                    compared.sums.insert(rip.key.clone(), sums);
                }
                Err(why) => {
                    if self.not_compared(&rip.key, why)?.is_break() {
                        break;
                    }
                }
            }
        }
        Ok(compared)
    }

    /// What `read_extras` does after a read of the extra `key` that failed: it goes on with the next one, and job.log
    /// says why this one is not compared; it ends after a cancel, which `file_extra` meets too, where it leaves out
    /// each extra. Err is ShareLost. Def: FM-13. Use: `read_extras`.
    fn not_compared(&self, key: &str, why: NotFiled) -> Result<ControlFlow<()>, StepResult> {
        match why {
            NotFiled::Lost(message) => Err(with(Event::ShareLost, message)),
            NotFiled::Stopped => Ok(ControlFlow::Break(())),
            NotFiled::LeftOut(why) | NotFiled::NoPlace { why, .. } => {
                self.log(&format!("{key}: its tracks were not compared: {why}"));
                Ok(ControlFlow::Continue(()))
            }
        }
    }

    /// The rip of `extra` as the scan and the header in the job folder describe it. None when one of them cannot be
    /// read: `file_extra` then says so.
    fn extra_rip(&self, work: &ExtrasWork<'_>, extra: &PlannedTitle) -> Option<Rip> {
        let PlannedRole::Extra { kind, name } = &extra.role else { return None };
        let (scan, typed) = work.scan.as_ref().ok()?;
        let staged = self.staged_report(scan, typed, extra).ok()?;
        let title = typed.title(extra.title).ok()?;
        let name = name.clone().filter(|name| extra_title(Some(name)).is_some()).map(|name| (*kind, name));
        Some(Rip::new(&extra.key, name, title, &staged, &self.staged_header(&extra.key).ok()?))
    }

    /// The checksums of the tracks of `rip`: those that an earlier filing of the job has left in the job folder, else
    /// FFmpeg's.
    fn extra_sums(&self, work: &ExtrasWork<'_>, rip: &Rip) -> Result<Sums, NotFiled> {
        let key = rip.key.as_str();
        let out = self.job.job_dir.join(key).join(EXTRA_HASHES);
        let tracks: Vec<i64> = rip.tracks.iter().map(|track| track.id).collect();
        // FFmpeg ends with 0 also when it could not read the rip to its end.
        let read = || {
            if let Some(text) = cut_short(&out) {
                return Err(format!("ffmpeg did not read the rip to its end ({text})"));
            }
            let text = fs::read_to_string(&out).map_err(|error| shown(&out, error))?;
            track_hashes(&text, &tracks).map_err(|error| shown(&out, error))
        };
        if self.exit_code_of(key, EXTRA_HASHES) == Some(0) {
            if let Ok(sums) = read() {
                return Ok(sums);
            }
        }
        let roots = [self.job.settings.staging_root.as_deref()];
        self.roots_answer(key, &roots)?;
        let failed = |message: String| self.extra_failed(key, &roots, message);
        let raw = self.staged_file(key).map_err(|error| self.extra_unlisted(key, &roots, error))?;
        let ffmpeg = self.tool_for_extras(work, Tool::Ffmpeg)?;
        let name = format!("{key}/{EXTRA_HASHES}");
        let _ = fs::remove_file(with_suffix(&out, ".exit.json"));
        let args = track_hash_args(&raw, &tracks);
        self.started(&name, &ffmpeg, &args);
        let ceiling = pass_ceiling(&self.limits, rip.seconds.max(0.0) as u64);
        let ran = self.ctx(&no_progress, |ctx| run_ffmpeg(ctx, &ffmpeg, &args, &out, None, ceiling));
        match &ran {
            Ok(_) => self.ended_from_file(&name, &out),
            Err(error) => self.not_run(&name, error),
        }
        self.not_stopped()?;
        let ran = ran.unwrap_or_else(|error| Err(format!("ffmpeg could not run: {error}")));
        ran.and_then(|_| read()).map_err(failed)
    }

    /// One extra from its rip to its place in the library. `made` gets the path for which its folder was made.
    fn file_extra(
        &self,
        work: &mut ExtrasWork<'_>,
        one: &OneExtra<'_>,
        made: &mut Option<String>,
    ) -> Result<(), NotFiled> {
        let extra = one.extra;
        let key = extra.key.as_str();
        let root = work.film.root.as_str();
        let partial = partial_path(root, self.id, key);
        let entry = work.filing.get(key).cloned();
        // An earlier run of this filing has placed it. That is so also after a cancel, and no share is asked for it.
        if let Some(entry) = entry.as_ref().filter(|entry| entry.mtime_unix > 0) {
            self.post_for_extra(filed_as(key, entry.clone()));
            return Ok(());
        }
        let roots = [self.job.settings.staging_root.as_deref(), Some(root)];
        let ready = self.roots_answer(key, &roots);
        if matches!(ready, Err(NotFiled::Lost(_))) {
            return ready;
        }
        if let Some(entry) = entry {
            // An earlier run was about to place it, and has or has not. A cancel leaves out no extra that was placed.
            match (placed_already(&partial, &entry), &ready) {
                (Ok(true), _) => {
                    let placed = NamedPath { root: root.to_string(), components: Vec::new(), path: entry.path };
                    return self.extra_placed(work, key, &placed);
                }
                (_, Err(_)) => {}
                (Ok(false), Ok(())) => {
                    // A share that stopped answering since the roots were asked reports a missing path as NotFound.
                    self.roots_answer(key, &roots)?;
                    self.forget_entry(work, key);
                }
                (Err(message), Ok(())) => return Err(self.extra_failed(key, &roots, message)),
            }
        }
        ready?;
        if let Some(error) = &work.unwritten {
            return Err(NotFiled::LeftOut(error.clone()));
        }
        self.extra_header(work, key, &roots)?;
        let new = self.extra_layout(work, one).map_err(NotFiled::LeftOut)?;
        let mut size = None;
        for _ in 0..PLACE_TRIES {
            let place = match self.place_for(work, one, &new.looks, &roots)? {
                Place::Free(place) => place,
                Place::SameExtra(place) => {
                    let why = format!("{} is already there and is the same", place.path);
                    return Err(NotFiled::NoPlace { why, at: place.path });
                }
                Place::NoneFree => return Err(NotFiled::LeftOut(NONE_FREE.to_string())),
            };
            let own = self.own_at(key, &place.path).cloned();
            if let Some(own) = &own {
                if !self.has_copies(work, key, own, &new.looks)? {
                    self.keep_entry(work, key, own.clone());
                    return Ok(());
                }
            }
            let replaced = own.clone().or_else(|| self.repeat_at(one, &place.path).cloned());
            let placed = self.make_extra(work, one, &new, &place, replaced.as_slice(), &mut size, made, &roots);
            match (placed, own) {
                (Ok(true), _) => return self.extra_placed(work, key, &place),
                (Ok(false), _) => {}
                // The file it has, with every track, is better than none.
                (Err(NotFiled::LeftOut(why)), Some(own)) => {
                    self.log(&format!("{key}: its file in the library stays as it is: {why}"));
                    self.keep_entry(work, key, own);
                    return Ok(());
                }
                (Err(ended), _) => return Err(ended),
            }
        }
        Err(NotFiled::LeftOut(ALL_TAKEN.to_string()))
    }

    /// The new file of an extra, made once for all tries (`size` gets its bytes) and put to `place`, over a file of
    /// `own` alone. Ok(false): something else has come to that path meanwhile.
    #[allow(clippy::too_many_arguments)]
    fn make_extra(
        &self,
        work: &mut ExtrasWork<'_>,
        one: &OneExtra<'_>,
        new: &NewExtra,
        place: &NamedPath,
        own: &[FiledFile],
        size: &mut Option<u64>,
        made: &mut Option<String>,
        roots: &[Option<&str>],
    ) -> Result<bool, NotFiled> {
        let key = one.extra.key.as_str();
        let partial = partial_path(&work.film.root, self.id, key);
        let bytes = match *size {
            Some(bytes) => bytes,
            None => {
                self.film_folder(key, place, roots)?;
                if let Some(words) = &one.copies_words {
                    self.log(&format!("{key}: {words}"));
                }
                *size.insert(self.remux_extra(work, one.extra, new, &partial, roots)?)
            }
        };
        let entry = FiledFile { path: place.path.clone(), size: bytes, mtime_unix: 0 };
        self.place_extra(work, key, &partial, entry, own, made, roots)
    }

    /// Whether the job's own file `own` of the extra `key` was made before copies were left out, so that the extra is
    /// made again. Without copies every remux of an extra gives the same file. A header that cannot be read says
    /// nothing, and the file stays. Err is a cancel.
    fn has_copies(
        &self,
        work: &ExtrasWork<'_>,
        key: &str,
        own: &FiledFile,
        looks: &[FileLook],
    ) -> Result<bool, NotFiled> {
        let [new, _with_every_track] = looks else { return Ok(false) };
        let ffprobe = match self.tool_for_extras(work, Tool::Ffprobe) {
            Err(NotFiled::LeftOut(_)) => return Ok(false),
            found => found?,
        };
        let header = self.run_header(key, FOUND_HEADER, &ffprobe, Path::new(&own.path));
        self.not_stopped()?;
        Ok(header.is_ok_and(|header| FileLook::of(&header).tracks != new.tracks))
    }

    /// What `file_extra` gave for the extra `key`, put into the record and job.log. Every end deletes the partial file,
    /// releases the promise of its room, and removes the folder that was made for it when nothing is in it. Err is
    /// ShareLost.
    fn extra_ended(
        &self,
        work: &ExtrasWork<'_>,
        key: &str,
        ended: Result<(), NotFiled>,
        made: Option<&str>,
    ) -> Result<(), StepResult> {
        let root = work.film.root.as_str();
        let partial = partial_path(root, self.id, key);
        match fs::remove_file(&partial) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                self.log(&format!("{key}: {}; the partial file was not deleted", shown(&partial, error)));
            }
            _ => {}
        }
        lock(&self.steps.promises).release(self.id, PromisedStep::Remux);
        let Err(not_filed) = ended else {
            return Ok(());
        };
        if let Some(made) = made {
            self.remove_emptied_folders(key, made);
        }
        let earlier = self.title_record(key).and_then(|title| title.in_library.as_ref());
        // The path of its earlier file has another title's file now, so the record no longer calls that file its own.
        let given_away = earlier.is_some_and(|earlier| {
            work.ours.iter().any(|(other, path)| other != key && same_name(path, &earlier.path))
        });
        let stopped = matches!(not_filed, NotFiled::Stopped);
        let (why, has_file) = match not_filed {
            NotFiled::Lost(message) => return Err(with(Event::ShareLost, message)),
            NotFiled::Stopped => (STOPPED.to_string(), !given_away),
            NotFiled::LeftOut(why) => (why, !given_away),
            NotFiled::NoPlace { why, at } => {
                // The library's file may be the earlier one itself, which somebody has changed since.
                let is_its_own = !given_away && earlier.is_some_and(|earlier| same_name(&at, &earlier.path));
                let settled = || self.settled_unwanted(key, HELD_ALREADY, root, &work.ours);
                if let Some(sentence) = (!is_its_own).then(settled).flatten() {
                    self.post_for_extra(add_note(Note::OldFileKept, sentence));
                }
                (why, is_its_own)
            }
        };
        let line = left_out_line(key, &why);
        if !stopped {
            self.log(&line);
        }
        let key = key.to_string();
        self.post_for_extra(move |record| {
            if let Some(title) = record.titles.iter_mut().find(|title| title.key == key) {
                title.in_library = title.in_library.take().filter(|_| has_file);
                title.filed = title.in_library.clone();
            }
            add_note(Note::ExtraLeftOut, line)(record);
        });
        Ok(())
    }

    /// The extra is left out once the step was cancelled.
    fn not_stopped(&self) -> Result<(), NotFiled> {
        if self.cancel.is_cancelled() {
            return Err(NotFiled::Stopped);
        }
        Ok(())
    }

    /// Whether the extra `key` can go on: Err is a cancel, else a root of `roots` that does not answer now. A cancel
    /// comes first, also one that came while the roots were asked: the film is filed, and the job waits for nothing.
    fn roots_answer(&self, key: &str, roots: &[Option<&str>]) -> Result<(), NotFiled> {
        self.not_stopped()?;
        let Some(lost) = self.lost_root(roots) else {
            return Ok(());
        };
        self.not_stopped()?;
        Err(extra_lost(key, &lost))
    }

    /// A failure with `message` while the extra `key` was being filed. A cancel is what ends a running tool, and a root
    /// that is gone what fails a read (`roots_answer`). Otherwise the extra is left out because of it.
    fn extra_failed(&self, key: &str, roots: &[Option<&str>], message: String) -> NotFiled {
        self.roots_answer(key, roots).err().unwrap_or(NotFiled::LeftOut(message))
    }

    /// `extra_failed` for a listing: one that did not answer in time is a lost share at once, as in `unlisted`.
    fn extra_unlisted(&self, key: &str, roots: &[Option<&str>], error: Unlisted) -> NotFiled {
        match error.timed_out {
            true => self.not_stopped().err().unwrap_or_else(|| extra_lost(key, &error.message)),
            false => self.extra_failed(key, roots, error.message),
        }
    }

    /// The film's folder, in which the folder of `place` stands or will be made, must be there: looked for before the
    /// remux, which would be for nothing. `place_extra` looks again.
    fn film_folder(&self, key: &str, place: &NamedPath, roots: &[Option<&str>]) -> Result<(), NotFiled> {
        match Path::new(&place.path).parent().and_then(Path::parent) {
            Some(folder) if !folder.is_dir() => {
                Err(self.extra_failed(key, roots, format!("the folder {} is not there", folder.display())))
            }
            _ => Ok(()),
        }
    }

    /// The job's own unchanged file of the title `key`, when it is what stands at `path`. The record may have its name
    /// in letters of another case (`same_name`), so it is read by the path that the record has.
    fn own_at(&self, key: &str, path: &str) -> Option<&FiledFile> {
        let own = self.title_record(key)?.in_library.as_ref().filter(|own| same_name(&own.path, path))?;
        let is_there = fs::symlink_metadata(path).is_ok();
        (is_there && is_own(Path::new(&own.path), std::slice::from_ref(own)).unwrap_or(false)).then_some(own)
    }

    /// The job's own unchanged file of an extra that repeats `one`, when it is what stands at `path` (`own_at`).
    fn repeat_at(&self, one: &OneExtra<'_>, path: &str) -> Option<&FiledFile> {
        one.repeats.iter().find_map(|repeat| self.own_at(repeat, path))
    }

    /// `tool` for the extras, each looked for once in a filing. Without it an extra is left out and the film stays
    /// filed.
    fn tool_for_extras(&self, work: &ExtrasWork<'_>, tool: Tool) -> Result<PathBuf, NotFiled> {
        let name = tool.as_str();
        let known = work.tools.borrow().get(name).cloned();
        let found = match known {
            Some(known) => known,
            None => {
                let found = self.usable(tool);
                self.not_stopped()?;
                let found = found.map_err(|end| end.message.unwrap_or_else(|| format!("{name} was not found")));
                work.tools.borrow_mut().insert(name, found.clone());
                found
            }
        };
        found.map_err(NotFiled::LeftOut)
    }

    /// The extra `key` has a `header.json` (FM-R28): the rip of an old job is read again before anything is compared
    /// with it, as a main title's is before its copy. Def: FM-13. Use: `read_extras`, `file_extra`.
    fn extra_header(&self, work: &ExtrasWork<'_>, key: &str, roots: &[Option<&str>]) -> Result<(), NotFiled> {
        if self.has_header_that_is_not_broken(key) {
            return Ok(());
        }
        let read = self.read_header(key, &self.tool_for_extras(work, Tool::Ffprobe)?);
        self.not_stopped()?;
        read.map_err(|error| self.extra_unlisted(key, roots, error))
    }

    /// What the extra's new file is made of. All of it is read from the job folder.
    fn extra_layout(&self, work: &ExtrasWork<'_>, one: &OneExtra<'_>) -> Result<NewExtra, String> {
        let (scan, typed) = work.scan.as_ref().map_err(String::clone)?;
        let staged = self.staged_report(scan, typed, one.extra)?;
        let title = typed.title(one.extra.title)?;
        let header = self.staged_header(&one.extra.key)?;
        let layout = keep_all(title, &staged, &one.copies);
        let mut looks = vec![FileLook::remuxed(&layout, &staged, &header)];
        if !one.copies.is_empty() {
            looks.push(FileLook::remuxed(&keep_all(title, &staged, &Copies::new()), &staged, &header));
        }
        Ok(NewExtra { layout, staged, header, looks })
    }

    /// The place of an extra in the library (`place_of`), from what stands there now.
    fn place_for(
        &self,
        work: &ExtrasWork<'_>,
        one: &OneExtra<'_>,
        looks: &[FileLook],
        roots: &[Option<&str>],
    ) -> Result<Place, NotFiled> {
        // What ends the search early counts as a free name there and is read here.
        let ended = RefCell::new(None);
        let look = |place: &NamedPath| match self.found_at(work, one, place, roots) {
            Ok(Found::Foreign(Some(look))) if !self.may_stand_for(one, &look) => Found::Foreign(None),
            Ok(found) => found,
            Err(why) => {
                ended.replace(Some(why));
                Found::Nothing
            }
        };
        let place = place_of(one.path, one.named, looks, &look);
        ended.into_inner().map_or(Ok(place), Err)
    }

    /// Whether a foreign file that looks like `look` and has the name of `one` may be the same extra, for which
    /// `place_of` then compares the rest. A name that comes from a repeat says nothing of the subtitles, so the file
    /// has to have those that the user chose. And the job's own unchanged file of `one` does not go for such a file.
    fn may_stand_for(&self, one: &OneExtra<'_>, look: &FileLook) -> bool {
        let Some(chosen) = &one.borrowed else { return true };
        let key = one.extra.key.as_str();
        let earlier = self.title_record(key).and_then(|title| title.in_library.as_ref());
        let in_file = |language: &String| {
            look.tracks.iter().filter(|(kind, _, found)| kind == "subtitles" && found == language).count()
        };
        let needed = |language: &String| chosen.iter().filter(|other| *other == language).count();
        earlier.is_none_or(|earlier| self.own_at(key, &earlier.path).is_none())
            && chosen.iter().all(|language| in_file(language) >= needed(language))
    }

    /// What stands at `place` for the extra `one`. The header of a foreign file is kept as `<key>/found-header.json`.
    /// Err is a cancel, a root that does not answer, no ffprobe, or a file that was not read to its end (KP6-E15,
    /// FM-R27): it could be this extra, and a second one beside it is worse than none.
    fn found_at(
        &self,
        work: &ExtrasWork<'_>,
        one: &OneExtra<'_>,
        place: &NamedPath,
        roots: &[Option<&str>],
    ) -> Result<Found, NotFiled> {
        let key = one.extra.key.as_str();
        let path = place.path.as_str();
        if work.ours.iter().any(|(other, taken)| other != key && same_name(taken, path)) {
            return Ok(Found::OtherOfThisJob);
        }
        let target = Path::new(path);
        // What cannot be read is a foreign file, unless a root is gone.
        let unread = |message: String| match self.extra_failed(key, roots, message) {
            NotFiled::LeftOut(_) => Ok(Found::Foreign(None)),
            ended => Err(ended),
        };
        let meta = match fs::symlink_metadata(target) {
            Ok(meta) => meta,
            // A file in place of the folder is met when the folder is made.
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
                return Ok(Found::Nothing);
            }
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                return Err(self.extra_failed(key, roots, format!("{path}: {error}")));
            }
            Err(error) => return unread(format!("{path}: {error}")),
        };
        if self.own_at(key, path).or_else(|| self.repeat_at(one, path)).is_some() {
            return Ok(Found::ThisExtra);
        }
        let recorded = |title: &TitleRecord| title.in_library.as_ref().is_some_and(|own| same_name(&own.path, path));
        if self.job.record.titles.iter().any(|title| title.key != key && recorded(title)) {
            return Ok(Found::OtherOfThisJob);
        }
        if !meta.is_file() {
            return Ok(Found::Foreign(None));
        }
        let stamp: FileStamp = (meta.len(), meta.modified().ok());
        if let Some((_, look)) = work.looks.borrow().get(path).filter(|(read, _)| *read == stamp) {
            return Ok(Found::Foreign(look.clone()));
        }
        let ffprobe = self.tool_for_extras(work, Tool::Ffprobe)?;
        let found = match self.run_header(key, FOUND_HEADER, &ffprobe, target) {
            Ok(header) => Found::Foreign(Some(FileLook::of(&header))),
            Err(HeaderError::Unreadable(message)) => unread(message)?,
            Err(HeaderError::NotRead(message)) => {
                return Err(self.extra_failed(key, roots, format!("{path}: {message}")));
            }
        };
        if let Found::Foreign(look) = &found {
            work.looks.borrow_mut().insert(path.to_string(), (stamp, look.clone()));
        }
        Ok(found)
    }

    /// The exit code that the run whose output is `<key>/<name>` has left, if any.
    fn exit_code_of(&self, key: &str, name: &str) -> Option<i32> {
        exit_file(&self.job.job_dir.join(key).join(name)).and_then(|(code, _)| code)
    }

    /// The extra remuxed into its partial file, once the library has room for it, and the new file checked as a film's
    /// is: its header, recorded as `<key>/partial-header.json`, with `verify_final`, and then the comparison with the
    /// rip (`check_copy`). A difference and a read that failed leave the extra out (FM-R25). Ok is the new file's size.
    /// Changed: FM-13.
    fn remux_extra(
        &self,
        work: &ExtrasWork<'_>,
        extra: &PlannedTitle,
        new: &NewExtra,
        partial: &Path,
        roots: &[Option<&str>],
    ) -> Result<u64, NotFiled> {
        let key = extra.key.as_str();
        let failed = |message: String| self.extra_failed(key, roots, message);
        let raw = self.staged_file(key).map_err(|error| self.extra_unlisted(key, roots, error))?;
        let bytes = rip_size(&raw).map_err(failed)?;
        // The partial file of an earlier run goes first: its room is the new one's.
        match fs::remove_file(partial) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(failed(shown(partial, error))),
            _ => {}
        }
        self.room_for_extra(work, key, bytes, roots)?;
        let ffmpeg = self.tool_for_extras(work, Tool::Ffmpeg)?;
        // Without it nothing could be checked, so nothing is copied.
        let ffprobe = self.tool_for_extras(work, Tool::Ffprobe)?;
        if let Some(folder) = partial.parent() {
            match fs::create_dir(folder) {
                Err(error) if !folder.is_dir() => return Err(failed(shown(folder, error))),
                _ => {}
            }
        }
        let args = final_args(partial, &new.layout, &new.staged, &new.header, &raw).map_err(NotFiled::LeftOut)?;
        let ran = self.run_remux(key, &ffmpeg, &args, &raw, bytes);
        self.not_stopped()?;
        ran.map_err(failed)?;
        let read = self.run_header(key, PARTIAL_HEADER, &ffprobe, partial);
        self.not_stopped()?;
        let header = read.map_err(|error| failed(read_failed(&String::from(error), partial, Side::Finished)))?;
        let (_, typed) = work.scan.as_ref().map_err(|error| NotFiled::LeftOut(error.clone()))?;
        let title = typed.title(extra.title).map_err(NotFiled::LeftOut)?;
        let report = verify_final(&new.layout, title, &new.staged, &header);
        if !report.ok {
            let message = report.mismatches.join("; ");
            return Err(NotFiled::LeftOut(format!("the partial file's verification failed: {message}")));
        }
        let checked = self.check_copy(key, &new.layout, &new.staged, &new.header, &ffprobe, partial);
        checked.map_err(|fault| match fault {
            CopyFault::Cancelled => NotFiled::Stopped,
            CopyFault::RipUnread(error) => self.extra_unlisted(key, roots, error),
            CopyFault::Differs(message)
            | CopyFault::RipHasHole(message)
            | CopyFault::RipMiscounted(message)
            | CopyFault::FileUnread(message) => failed(message),
        })?;
        fs::metadata(partial).map(|meta| meta.len()).map_err(|error| failed(shown(partial, error)))
    }

    /// Room in the library for a new file of the extra's `bytes` (KP6-R5), promised to it when there is enough.
    fn room_for_extra(
        &self,
        work: &ExtrasWork<'_>,
        key: &str,
        bytes: u64,
        roots: &[Option<&str>],
    ) -> Result<(), NotFiled> {
        let root = work.film.root.as_str();
        let (shares, promises) = (self.steps.shares.as_ref(), &self.steps.promises);
        let checked = self.with_room(root, &mut || {
            extra_check(bytes, 0, PromisedStep::Remux, root, shares, promises, self.id)
        });
        self.not_stopped()?;
        let why = checked.why.unwrap_or_default();
        match checked.event {
            Event::SpaceOk => Ok(()),
            Event::SpaceShort => {
                self.log(&format!("check space: {why}"));
                Err(NotFiled::LeftOut(NO_ROOM.to_string()))
            }
            _ => Err(self.extra_failed(key, roots, why)),
        }
    }

    /// The partial file of the extra `key` renamed to `entry`'s path, whose folder is made with `create_dir`: when the
    /// film's folder is gone, no second one is made (KP6-R8). `entry` goes into `filing.json` first (KP6-R14), and out
    /// again when nothing was placed; it stays while nobody knows. Only a file of `own`, unchanged, is ever replaced:
    /// Ok(false) is another one that has come to that path meanwhile.
    #[allow(clippy::too_many_arguments)]
    fn place_extra(
        &self,
        work: &mut ExtrasWork<'_>,
        key: &str,
        partial: &Path,
        entry: FiledFile,
        own: &[FiledFile],
        made: &mut Option<String>,
        roots: &[Option<&str>],
    ) -> Result<bool, NotFiled> {
        work.now_at(key, &entry.path);
        work.filing.insert(key.to_string(), entry.clone());
        if let Err(error) = write_filing(&self.job.job_dir, &work.filing) {
            work.forget(key);
            return Err(NotFiled::LeftOut(error));
        }
        let target = Path::new(&entry.path);
        let folder = target.parent().unwrap_or(target);
        let ready = match fs::create_dir(folder) {
            Ok(()) => {
                *made = Some(entry.path.clone());
                self.not_stopped()
            }
            Err(_) if folder.is_dir() => self.not_stopped(),
            Err(error) => Err(self.extra_failed(key, roots, shown(folder, error))),
        };
        if ready.is_err() {
            self.forget_entry(work, key);
            return ready.map(|()| false);
        }
        let rename = |from: &Path, to: &Path| self.steps.rename_into_place(from, to);
        let replace = |from: &Path, to: &Path| self.steps.replace_into_place(from, to);
        match place_with(partial, target, own, &rename, &replace) {
            Ok(_) => Ok(true),
            Err(NotPlaced::Taken) => {
                self.forget_entry(work, key);
                Ok(false)
            }
            Err(NotPlaced::Failed(error) | NotPlaced::ReplaceFailed(error)) => {
                let placed = placed_already(partial, &entry);
                if placed == Ok(true) {
                    return Ok(true);
                }
                let message = format!("{} could not be renamed to {}: {error}", partial.display(), entry.path);
                let ended = self.extra_failed(key, roots, message);
                // While a root is gone nobody knows what the rename did: the entry says where the next run looks.
                if placed.is_ok() && !matches!(ended, NotFiled::Lost(_)) {
                    self.forget_entry(work, key);
                }
                Err(ended)
            }
        }
    }

    /// The extra `key` is in the library at `place`: that is recorded, also after a cancel, and its earlier file goes
    /// (`settled_earlier`, KP6-R9). When its new file cannot be read, its entry in `filing.json` stays as it is.
    fn extra_placed(&self, work: &mut ExtrasWork<'_>, key: &str, place: &NamedPath) -> Result<(), NotFiled> {
        let root = Some(place.root.as_str());
        let filed = filed_now(&place.path).map_err(|message| self.extra_failed(key, &[root], message))?;
        let earlier = self.title_record(key).and_then(|title| title.in_library.as_ref());
        work.now_at(key, &filed.path);
        if let Some(sentence) = self.settled_earlier(key, earlier, place, &work.ours) {
            self.post_for_extra(add_note(Note::OldFileKept, sentence));
        }
        self.keep_entry(work, key, filed);
        Ok(())
    }

    /// The extra `key`'s file is `filed`: so says the record, and `filing.json`.
    fn keep_entry(&self, work: &mut ExtrasWork<'_>, key: &str, filed: FiledFile) {
        self.post_for_extra(filed_as(key, filed.clone()));
        work.now_at(key, &filed.path);
        work.filing.insert(key.to_string(), filed);
        self.write_entries(work, key);
    }

    /// The extra `key` was not placed where its entry in `filing.json` says: the entry goes.
    fn forget_entry(&self, work: &mut ExtrasWork<'_>, key: &str) {
        work.forget(key);
        self.write_entries(work, key);
    }

    /// `filing.json` written; an error is one line in job.log.
    fn write_entries(&self, work: &ExtrasWork<'_>, key: &str) {
        if let Err(error) = write_filing(&self.job.job_dir, &work.filing) {
            self.log(&format!("{key}: {error}"));
        }
    }

    /// LF-R12: once every title is filed, `<data>/folders.json` says which folder under `root` the next disc of the
    /// film or show goes into (`folders::note_filing`). `folder` is the job's folder.json, when it is of the plan's
    /// film or show. It gives an entry only when this job found the folder out: by an ID in its name, or by the user's
    /// `answer`. `filed` is the path of one of the job's files now. A job that was filed before, with every main title
    /// in the same folder, says nothing new. An extra does not count: one whose rip is gone stays where it was when its
    /// movie is filed elsewhere. With no earlier file of a main title the job was not filed there before. Err is the
    /// whole reason, with the file's path.
    fn remember_folder(
        &self,
        plan: &Plan,
        folder: Option<WorkFolder>,
        answer: Option<&FolderAnswer>,
        root: &str,
        filed: &str,
    ) -> Result<(), String> {
        let found_out = folder.filter(|folder| !folder.open).and_then(|folder| {
            let how = match (&folder.using, folder.how) {
                (Some(_), how) => how.filter(|how| *how != FolderHow::Remembered)?,
                // An entry that says `new` leaves the same folder.json as the answer does.
                (None, _) => answer.filter(|answer| **answer == FolderAnswer::New).map(|_| FolderHow::Answer)?,
            };
            Some(StoredFolder {
                kind: folder.identity.kind,
                tmdb_id: folder.identity.id,
                title: plan.identity.title.clone().unwrap_or_default(),
                root: root.to_string(),
                folder: folder.using,
                how,
                job: self.id.to_string(),
                time_unix: self.steps.host.now_unix(),
            })
        });
        let record = &self.job.record;
        let main = record.titles.iter().filter(|title| !plan.is_extra(&title.key));
        let mut earlier = main.filter_map(|title| title.in_library.as_ref()).peekable();
        let again = record.filed_unix.is_some()
            && earlier.peek().is_some()
            && earlier.all(|earlier| in_one_folder(root, &earlier.path, filed));
        let work = plan.identity.tmdb;
        let written = self.steps.store.update_folders(|entries| note_filing(entries, self.id, work, found_out, again));
        written.map_err(|error| error.to_string())
    }

    /// Phase 3 design, part 6.6 (Def: P3-T12): once every title is filed, the answers of the job's `review` (any answer
    /// at all, a collision answer included: ruling T32-E14) become the disc's remembered decision,
    /// `<data>/remembered/<fingerprint>.json`, which a later job of the same disc applies. `remember` of the plan, the
    /// scan the plan was made from, the titles' decisions and the job's copy of the remembered file its plan applied
    /// builds it (T33-R12), `Store::write_remembered` replaces the file, never one of a newer format.
    /// No answer writes nothing, nor do tracks that are left as they stand (RP-E82), unless a review of the job asked
    /// something or the user named something in it: what was asked and left as it stood is decided too (the
    /// what-to-keep design, plan 3, KP3-R9). For a job with a group of answers a question about tracks counts also when
    /// it named none (`ask_about_tracks`). The library folder is no decision about the disc: neither its answer nor its
    /// ID counts, or is remembered (LF-R12). An Err of either is the one job.log line `remember: <error>` and nothing
    /// else: the job is filed whether or not the file is written, and no event or record edit follows from it.
    fn remember_answers(&self, plan: &Plan, review: &ReviewFile) {
        let has_group = self.job.settings.keep.is_some();
        let about_tracks = |each: &Reviewed| has_group && review_store::ask_about_tracks(&each.reasons);
        let about_the_disc = |id: &String| id != FOLDER_ID;
        let is_decided = |each: &Reviewed| {
            each.asked.iter().any(about_the_disc) || each.named.keys().any(about_the_disc) || about_tracks(each)
        };
        let decided = review.reviews.iter().any(is_decided);
        if review.overrides.about_the_disc().ask_nothing_new() && !decided {
            return;
        }
        let built = self.remembered_decision(plan, review);
        if let Err(error) = built.and_then(|remembered| {
            self.steps.store.write_remembered(&remembered).map_err(|error| error.to_string())
        }) {
            self.log(&format!("remember: {error}"));
        }
    }

    /// `remember`'s file for the job's decisions with the answers of `review`: the titles' decisions in the plan's
    /// order, and the remembered decision the job's plan applied, `<job>/remembered.json` read with `remembered_file`
    /// (T33-R12). No copy there gives None; a copy that cannot be read is the Err, `<path>: <reason>`, so no file is
    /// written. The job's group of answers and what its reviews asked and the user named, the oldest first, say who
    /// decided (the what-to-keep design, part 9.1).
    fn remembered_decision(&self, plan: &Plan, review: &ReviewFile) -> Result<Remembered, String> {
        let (_, typed) = self.planned_scan()?;
        let decisions: Vec<FileDecision> = plan
            .titles
            .iter()
            .filter_map(|planned| self.decided(&planned.key).ok().map(|(decision, _)| decision.clone()))
            .collect();
        let fingerprint = &self.job.record.fingerprint;
        let earlier = remembered_file(&self.job.job_dir.join("remembered.json"), fingerprint)?;
        let mut made = Made {
            earlier: earlier.as_ref().map(|(earlier, _)| earlier),
            keep: self.job.settings.keep.as_ref(),
            ..Made::default()
        };
        for each in &review.reviews {
            made.asked.extend(each.asked.iter().cloned());
            made.named.extend(each.named.clone());
        }
        made.asked.remove(FOLDER_ID);
        made.named.remove(FOLDER_ID);
        remember(fingerprint, &typed, plan, &decisions, &review.overrides.about_the_disc(), &made)
    }

    /// A collision found at filing for the title `key` at `path` (phase 3 design, part 6.7; LIB-8 and L7): the job is
    /// held as `held_at_filing` holds it, with `path_collision`. Def: P3-T11. Use: P3-T16.
    fn collided(&self, key: &str, path: &str, sentence: &str) -> Outcome {
        self.collided_noting(key, path, sentence, "")
    }

    /// `collided` with `note`, when it is not empty, after the job.log line's end: `... is deleted. <note>` (ruling
    /// T32-E22: where a library file moved aside now is). Def: T32-E22. Use: T32-E22.
    ///
    /// T33-R7: before the record edit is posted, every collision answer of the job's review.json for `path`
    /// (`settings::same_path`) is forgotten, so the sheet asks again; when one was, the job.log line `<key>: the
    /// earlier answer for <path> is forgotten, so the sheet asks again` follows the hold's line. A review.json that
    /// cannot be read or written gives FileFailed { Unknown } with `<key>: <error>`, and the job is not held.
    fn collided_noting(&self, key: &str, path: &str, sentence: &str, note: &str) -> Outcome {
        let failed = |failure| Event::FileFailed { failure };
        let forgotten = review_store::forget_collisions(&self.job.job_dir, &|answer| !same_path(&answer.path, path))
            .map_err(|error| unknown(failed, format!("{key}: {error}")))?;
        let note = if note.is_empty() { String::new() } else { format!(". {note}") };
        let forgotten = forgotten
            .then(|| format!("{key}: the earlier answer for {path} is forgotten, so the sheet asks again"));
        self.held_at_filing(key, HeldAtFiling::Collision(path.to_string()), sentence, &note, forgotten)
    }

    /// How File ends at the title `key`, whose final path is `path`, when the library folder that `folder`, the job's
    /// folder.json, names for the film or show is not there (LF-R11): `folder_gone`, or ShareLost with `unanswered`'s
    /// sentence while the library root does not answer. A read of the folder that fails or gives no answer is
    /// `unlisted`'s. None when the folder is there, and when folder.json names none.
    fn without_its_folder(
        &self,
        key: &str,
        folder: Option<&WorkFolder>,
        path: &NamedPath,
        unanswered: &dyn Fn(&str) -> String,
    ) -> Option<Outcome> {
        let folder = folder?;
        match is_there(&self.steps.shares, &Path::new(&path.root).join(folder.using.as_ref()?)) {
            Ok(true) => None,
            Ok(false) => Some(match self.steps.shares.reach(&path.root) {
                // A share that stopped answering since the first `reach` reports a missing path as NotFound.
                Reach::Unreachable(why) => Ok(with(Event::ShareLost, unanswered(&why))),
                Reach::Reachable => self.folder_gone(key, folder),
            }),
            Err(error) => {
                let failed = |failure| Event::FileFailed { failure };
                Some(Ok(self.unlisted(failed, &[Some(path.root.as_str())], error)))
            }
        }
    }

    /// The library folder that `folder`, the job's folder.json, names for the film or show is gone when the title `key`
    /// is to be filed in it (LF-R11): folder.json says so with its question open again and without that folder in its
    /// list, and the job is held as `held_at_filing` holds it, with `folder_found`. With an open `folder` this is the
    /// hold that did not land, and the folder is the one its `gone` names; only a hand can have left that out, and then
    /// the lines say no more than that the question is open. A folder.json that cannot be written gives FileFailed
    /// { Unknown } with `<key>: <path>: <error>`, and the job is not held. Err is the cancelled result too, with
    /// nothing written. Def: LF-T3.
    fn folder_gone(&self, key: &str, folder: &WorkFolder) -> Outcome {
        self.check_cancel()?;
        let gone = if folder.open { folder.gone.clone() } else { folder.using.clone() };
        let mut asked = WorkFolder {
            using: None,
            how: None,
            gone: gone.clone(),
            open: true,
            seasons: BTreeMap::new(),
            ..folder.clone()
        };
        asked.found.retain(|found| Some(&found.name) != gone.as_ref());
        let failed = |failure| Event::FileFailed { failure };
        self.keep_folder(Some(&asked)).map_err(|error| unknown(failed, format!("{key}: {error}")))?;
        let sentence = match gone {
            Some(_) => "its library folder is gone",
            None => "the question about its library folder is open",
        };
        let line = gone.map(|name| format!("{LIBRARY_FOLDER}{name}{IS_GONE}"));
        self.held_at_filing(key, HeldAtFiling::FolderGone, sentence, "", line)
    }

    /// Holds the job for review because of the title `key` (phase 3 design, part 6.7; LF-R11): the job.log line `<key>:
    /// <sentence>; the job is held for review with <the reason of why> and its partial file is deleted<note>`, then
    /// `line`, then the record edit `hold_at_filing` posted with FileCollided, whose reasons are the job summary's
    /// review reasons after that edit (the job's reasons with that of `why`), sorted and unique. Titles renamed earlier
    /// in this run keep their `filed` record. Err is the cancelled result.
    fn held_at_filing(
        &self,
        key: &str,
        why: HeldAtFiling,
        sentence: &str,
        note: &str,
        line: Option<String>,
    ) -> Outcome {
        let reason = why.reason();
        self.log(&format!(
            "{key}: {sentence}; the job is held for review with {} and its partial file is deleted{note}",
            reason.as_str()
        ));
        if let Some(line) = line {
            self.log(&line);
        }
        let mut after = self.job.record.clone();
        hold_at_filing(&mut after, key, why.clone());
        let mut reasons = job_summary(&after).review_reasons;
        reasons.push(reason);
        let reasons = sorted_unique(reasons);
        let key = key.to_string();
        if !self.post_edit(move |record| hold_at_filing(record, &key, why)) {
            return Err(cancelled());
        }
        Ok(event(Event::FileCollided { reasons }))
    }

    /// Replace (phase 3 design, part 6.7): the file at exactly `target`, the title `key`'s final path `path`, moved by
    /// `move_aside` into `<staging root>\<job id>\replaced\`, before the partial file `partial` is renamed in. Only a
    /// regular file is moved: nothing at `target` (a NotFound on a library share that still answers `reach`) moves
    /// nothing and makes no folder, and anything else there is left for the rename to meet as a collision. Another file
    /// than the one that `answer` is for (its `file`, RP-E83) is not moved either: the job is held again (`collided`).
    /// The staging share is asked `reach` first, as `file` asks the library's. Every failure is FileFailed { Unknown }
    /// naming the paths, and leaves the library file and the partial file as they were (`move_aside`'s errors). The
    /// moved file is never deleted here. Ok is the moved file's path, None when nothing was moved. Def: P3-T11. Use:
    /// P3-T16.
    fn replace_existing(
        &self,
        key: &str,
        path: &NamedPath,
        target: &Path,
        partial: &Path,
        answer: &CollisionAnswer,
    ) -> Result<Option<PathBuf>, StepResult> {
        let failed = |failure| Event::FileFailed { failure };
        let (shown, stays) = (target.display(), partial.display());
        let tail = format!("{shown} was not moved and the partial file {stays} was not renamed");
        match fs::symlink_metadata(target) {
            Ok(meta) if meta.is_file() => {
                if answer.file.as_ref().is_some_and(|file| *file != file_there(&meta)) {
                    let sentence = format!("{} holds another file than the one that was to be replaced", path.path);
                    return Err(self.collided(key, &path.path, &sentence)?);
                }
            }
            Ok(_) => return Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // A share that stopped answering reports a missing path as NotFound.
                if let Reach::Unreachable(why) = self.steps.shares.reach(&path.root) {
                    let head = library_unanswered(&path.root, &why);
                    let message = format!("{key}: {head}; {tail}, and a retry once the share answers files it");
                    return Err(unknown(failed, message));
                }
                return Ok(None);
            }
            Err(error) => return Err(unknown(failed, format!("{key}: {shown}: {error}; {tail}"))),
        }
        let Some(staging) = self.job.settings.staging_root.as_deref() else {
            return Err(unknown(failed, format!("{key}: staging_root is unset; {tail}")));
        };
        if let Reach::Unreachable(why) = self.steps.shares.reach(staging) {
            let message = format!(
                "{key}: the staging share holding {staging} does not answer ({why}); {tail}, and a retry once the \
                 share answers files it"
            );
            return Err(unknown(failed, message));
        }
        match move_aside(target, &replaced_dir(staging, self.id)) {
            Ok(moved) => {
                self.log(&format!("{key}: {shown} was moved to {} before filing (replace)", moved.display()));
                Ok(Some(moved))
            }
            Err(error) => Err(unknown(failed, format!("{key}: {error}; the partial file {stays} was not renamed"))),
        }
    }

    /// T33-R6: the title `key`'s earlier library file `earlier` (its `in_library` as the step's record held it), once
    /// the title is filed at `filed`. None, or the same path (`settings::same_path`), does nothing. Otherwise `reach`
    /// of the earlier file's library root (`root_holding`) is asked first, so a share that does not answer is never
    /// read as a file gone; then `file_phase::settle_earlier`. `Deleted` writes the job.log line `<key>: deleted the
    /// job's earlier file <old path>; the title is now filed as <new path>`, and the folders that delete left empty are
    /// removed (`remove_emptied_folders`, Z4-16). `Kept(why)` and a root that does not answer write `<key>: the earlier
    /// file <old path> was left where it is: <why>` and post the note `old_file_kept` with that sentence as its
    /// detail. None of these fails the step; Err is only the cancelled result. Def: T33-10. Changed: phase 4 pull
    /// request 3, Task 9.
    ///
    /// T34-R15: an earlier path that is the final path of another wanted title in this run, one of `finals`, is never
    /// read or deleted, and no share is asked: `filed_there_line` is written in job.log and no note is posted.
    fn settle_earlier(
        &self,
        key: &str,
        earlier: Option<&FiledFile>,
        filed: &NamedPath,
        finals: &[(String, String)],
    ) -> Result<(), StepResult> {
        match self.settled_earlier(key, earlier, filed, finals) {
            Some(sentence) => self.note_old_file_kept(sentence),
            None => Ok(()),
        }
    }

    /// The title that has its file of this run, one of `finals`, at the path of the title `key`'s file `earlier`, when
    /// one of the two titles is an extra: their paths are one also in letters of another case (`same_name`), as on a
    /// share, so `earlier` is no file to delete.
    fn an_extra_s_now(&self, key: &str, earlier: &FiledFile, finals: &[(String, String)]) -> Option<String> {
        let is_there = |(other, path): &&(String, String)| {
            other != key && (self.is_extra(key) || self.is_extra(other)) && same_name(path, &earlier.path)
        };
        finals.iter().find(is_there).map(|(other, _)| other.clone())
    }

    /// `settle_earlier` without its note: what is done and written in job.log. Some is the sentence of a file that was
    /// left. An extra's earlier path that is `filed` in letters of another case is the same path too. Use:
    /// `settle_earlier`, `extra_placed`.
    fn settled_earlier(
        &self,
        key: &str,
        earlier: Option<&FiledFile>,
        filed: &NamedPath,
        finals: &[(String, String)],
    ) -> Option<String> {
        let is_same = if self.is_extra(key) { same_name } else { same_path };
        let earlier = earlier.filter(|earlier| !is_same(&earlier.path, &filed.path))?;
        let root = self.root_holding(&earlier.path, &filed.root);
        let settle = |earlier: &FiledFile| match self.steps.shares.reach(root) {
            Reach::Unreachable(why) => Earlier::Kept(library_unanswered(root, &why)),
            Reach::Reachable => settle_earlier(earlier, &filed.path),
        };
        let settled = match self.an_extra_s_now(key, earlier, finals) {
            Some(other) => Err(other),
            None => settle_unless_filed_there(earlier, finals, settle),
        };
        let old = &earlier.path;
        let settled = match settled {
            Ok(settled) => settled,
            Err(other) => {
                self.log(&filed_there_line(key, old, &other));
                return None;
            }
        };
        match settled {
            Earlier::Same => {}
            Earlier::Deleted => {
                let new = &filed.path;
                self.log(&format!("{key}: deleted the job's earlier file {old}; the title is now filed as {new}"));
                self.remove_emptied_folders(key, old);
            }
            // Ruling T33-E20: a file that is gone gets no note, which could name a file this job itself deleted.
            Earlier::Gone => {
                let new = &filed.path;
                let gone = format!("{key}: the job's earlier file {old} is no longer there");
                self.log(&format!("{gone}; the title is now filed as {new}"));
            }
            Earlier::Kept(why) => {
                let sentence = format!("{key}: the earlier file {old} was left where it is: {why}");
                self.log(&sentence);
                return Some(sentence);
            }
        }
        None
    }

    /// T34-R15 (the third filing rule): the title `key`, which the plan does not want, settled once every wanted title
    /// is filed and settled. Its filed file, its `in_library` as the step's record held it, is passed over when it is
    /// at the final path of a wanted title in this run, one of `finals` (`filed_there_line` in job.log, no note, no
    /// share asked). Otherwise `reach` of the library root holding it (`root_holding`, else `job_root`) is asked, then
    /// `settle_unwanted`: `Deleted` writes sentence 23, `<key>: the title is no longer wanted; deleted the file the job
    /// had filed for it, <path>`, and removes the folders that delete left empty (`remove_emptied_folders`, Z4-16);
    /// `Gone` writes `<key>: the title is no longer wanted; the file the job had filed for it, <path>, is no longer
    /// there` and no note; `Kept(why)` and a root that does not answer write sentence 23's second form, `<key>: the
    /// title is no longer wanted; its filed file <path> was left where it is: <why>`, and post the note
    /// `old_file_kept` with it. A title filed before `in_library` existed has `filed` and no `in_library`: its file is
    /// left and job.log gets `<key>: the title is no longer wanted; its filed file <path> was left where it is:
    /// <FILED_BEFORE>`, with no note (the whole-branch review's B4). Then the title's `filed` and `in_library` are
    /// cleared, in every case.
    ///
    /// The controller's second resolution of Task 8: T34-R5 gives such a title no partial file, but a hold at filing
    /// whose delete did not run (a share that did not answer, or a stop between the hold's persist and its delete)
    /// leaves one, and DeletePartialFile then passes over a title that is not wanted. So its own partial file under
    /// `job_root`, found by the name `partial_path` gives it and only when it is a regular file, is deleted with the
    /// job.log line `<key>: the title is no longer wanted; deleted its partial file <path>`. A share that does not
    /// answer, or a delete that fails, is one job.log line and leaves it.
    ///
    /// None of these fails the step; Err is only the cancelled result. Def: phase 3 pull request 4, Task 8. Changed:
    /// phase 4 pull request 3, Task 9.
    fn settle_not_wanted(&self, key: &str, job_root: &str, finals: &[(String, String)]) -> Result<(), StepResult> {
        if let Some(sentence) = self.settled_unwanted(key, NO_LONGER_WANTED, job_root, finals) {
            self.note_old_file_kept(sentence)?;
        }
        let title = self.job.record.titles.iter().find(|title| title.key == key);
        if title.is_some_and(|title| title.filed.is_some() || title.in_library.is_some())
            && !self.post_title(key, |title| {
                title.filed = None;
                title.in_library = None;
            })
        {
            return Err(cancelled());
        }
        self.delete_unwanted_partial(key, job_root);
        Ok(())
    }

    /// The filed file of the title `key` settled, for which nothing is filed any more, as `settle_not_wanted` says:
    /// what is done and written in job.log, each line headed by `head`, the reason. Some is the sentence of a file
    /// that was left and gets a note. Use: `settle_not_wanted`, `extra_ended`.
    fn settled_unwanted(&self, key: &str, head: &str, job_root: &str, finals: &[(String, String)]) -> Option<String> {
        let title = self.job.record.titles.iter().find(|title| title.key == key);
        if let Some(earlier) = title.and_then(|title| title.in_library.as_ref()) {
            let root = self.root_holding(&earlier.path, job_root);
            let settle = |earlier: &FiledFile| match self.steps.shares.reach(root) {
                Reach::Unreachable(why) => Earlier::Kept(library_unanswered(root, &why)),
                Reach::Reachable => settle_unwanted(earlier),
            };
            let settled = match self.an_extra_s_now(key, earlier, finals) {
                Some(other) => Err(other),
                None => settle_unless_filed_there(earlier, finals, settle),
            };
            let old = &earlier.path;
            match settled {
                Err(other) => self.log(&filed_there_line(key, old, &other)),
                Ok(Earlier::Deleted) => {
                    self.log(&format!("{key}: {head}; deleted the file the job had filed for it, {old}"));
                    self.remove_emptied_folders(key, old);
                }
                // Ruling T33-E20: a file that is gone gets no note, which could name a file this job itself deleted.
                Ok(Earlier::Gone) => {
                    let gone = format!("the file the job had filed for it, {old}, is no longer there");
                    self.log(&format!("{key}: {head}; {gone}"));
                }
                Ok(Earlier::Kept(why)) => {
                    let left = format!("its filed file {old} was left where it is: {why}");
                    let sentence = format!("{key}: {head}; {left}");
                    self.log(&sentence);
                    return Some(sentence);
                }
                // `settle_unwanted` never gives Same.
                Ok(Earlier::Same) => {}
            }
        } else if let Some(filed) = title.and_then(|title| title.filed.as_ref()) {
            // A title filed before `in_library` existed: nothing shows the file is still the job's own, so it stays.
            let path = &filed.path;
            self.log(&format!("{key}: {head}; its filed file {path} was left where it is: {FILED_BEFORE}"));
        }
        None
    }

    /// The partial file of the title `key`, which the plan does not want, deleted from under `job_root`
    /// (`settle_not_wanted`). Def: phase 3 pull request 4, Task 8.
    fn delete_unwanted_partial(&self, key: &str, job_root: &str) {
        let partial = partial_path(job_root, self.id, key);
        let shown = partial.display();
        if let Reach::Unreachable(why) = self.steps.shares.reach(job_root) {
            let head = library_unanswered(job_root, &why);
            self.log(&format!("{key}: {head}; its partial file {shown} was not checked or deleted"));
            return;
        }
        match fs::symlink_metadata(&partial) {
            Ok(meta) if meta.is_file() => match fs::remove_file(&partial) {
                Ok(()) => self.log(&format!("{key}: {NO_LONGER_WANTED}; deleted its partial file {shown}")),
                Err(error) => self.log(&format!("{key}: {shown}: {error}; the partial file was not deleted")),
            },
            // A folder or a link at the name is not the job's partial file, and nothing there is nothing to do.
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => self.log(&format!("{key}: {shown}: {error}; the partial file was not deleted")),
        }
    }

    /// The note `old_file_kept` with `sentence` as its detail posted, once. Err is the cancelled result.
    fn note_old_file_kept(&self, sentence: String) -> Result<(), StepResult> {
        if !self.post_edit(add_note(Note::OldFileKept, sentence)) {
            return Err(cancelled());
        }
        Ok(())
    }

    /// The library root that holds `path`: the configured `movies_root` or `tv_root` it is inside (`path_inside`),
    /// else `fallback` (ruling T33-E14). Def: T33-10.
    fn root_holding<'a>(&'a self, path: &str, fallback: &'a str) -> &'a str {
        self.library_roots().find(|root| path_inside(path, root)).unwrap_or(fallback)
    }

    /// The job's configured library roots (`configured_root`), `movies_root` first, then `tv_root`: the one list
    /// `root_holding` and `remove_emptied_folders` read. Def: phase 4 pull request 3, Task 9.
    fn library_roots(&self) -> impl Iterator<Item = &str> {
        let settings = &self.job.settings;
        [settings.movies_root.as_deref(), settings.tv_root.as_deref()]
            .into_iter()
            .flatten()
            .filter(|root| configured_root(Some(root)).is_some())
    }

    /// Z4-16, T43-R20: the folders the deletion of the job's own file `old` left empty, removed by
    /// `file_phase::remove_emptied` below the library root that holds it, whatever the job's kind is now. That root is
    /// the deepest configured `movies_root` or `tv_root` that `old` is inside, so a Shows folder set inside the Movies
    /// folder is a root too and is never removed. A file inside neither removes nothing. Each removed folder is the
    /// job.log line `<key>: removed the empty folder <folder>` (sentence 30); an error other than a folder that holds
    /// something or is gone is `<key>: the folder <folder> was left: <error>` and fails nothing. It runs on the file
    /// phase's worker, right after the delete. Def: phase 4 pull request 3, Task 9.
    fn remove_emptied_folders(&self, key: &str, old: &str) {
        let Some(root) = deepest_root(self.library_roots(), old) else { return };
        let old = Path::new(old);
        let (removed, error) = remove_emptied(old, Path::new(root));
        for folder in &removed {
            self.log(&format!("{key}: removed the empty folder {}", folder.display()));
        }
        let left = removed.last().map_or(old.parent(), |folder| folder.parent());
        if let (Some(error), Some(left)) = (error, left) {
            self.log(&format!("{key}: the folder {} was left: {error}", left.display()));
        }
    }

    /// Records the file at `named`'s path as the title `key`'s filed file: its path, size and modification time (design
    /// part 6.5). The same record goes to `in_library`, the job's own file (ruling T33-R4). Err is FileFailed when it
    /// cannot be read, classed by `reach` of `named`'s root (`share_or_unknown`, T35-R14), or the cancelled result. Ok
    /// is what was recorded.
    fn record_filed(&self, key: &str, named: &NamedPath) -> Result<FiledFile, StepResult> {
        let failed = |failure| Event::FileFailed { failure };
        let library = [Some(named.root.as_str())];
        let filed = filed_now(&named.path).map_err(|message| self.share_or_unknown(failed, &library, message))?;
        if !self.post_edit(filed_as(key, filed.clone())) {
            return Err(cancelled());
        }
        Ok(filed)
    }

    /// DeletePartialFile (design part 5.2; 10.1 "Resuming after a restart"): each decided main title's partial file
    /// removed before the remux runs again, a missing one ignored and any other error logged; no event. Each title
    /// first asks `reach` of its library root (engine.md:590, design part 6.1); one that does not answer is skipped
    /// with the job.log line `<key>: the library share holding <root> does not answer (<why>); the partial file
    /// <partial> was not deleted`, and the Remux after it fails naming the share. The title's put-back landing
    /// (`put_back_landing`) and its checked copy's partial, which a run stopped during a put-back across volumes
    /// leaves, go too (ruling T33-R9).
    fn delete_partial_file(&self) -> Outcome {
        let main = self.job.record.plan.iter().flat_map(|plan| plan.main_titles());
        let keys = main.map(|planned| planned.key.as_str());
        for key in keys {
            let Ok((_, path)) = self.decided(key) else {
                continue;
            };
            let partial = partial_path(&path.root, self.id, key);
            if let Reach::Unreachable(why) = self.steps.shares.reach(&path.root) {
                let (head, kept) = (library_unanswered(&path.root, &why), partial.display());
                self.log(&format!("{key}: {head}; the partial file {kept} was not deleted"));
                continue;
            }
            let landing = put_back_landing(&path.root, self.id, key);
            let mut landing_partial = landing.as_os_str().to_os_string();
            landing_partial.push(crate::staged::PARTIAL);
            for file in [partial, landing, PathBuf::from(landing_partial)] {
                match fs::remove_file(&file) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        self.log(&format!("{}: {error}", file.display()));
                    }
                    _ => {}
                }
            }
        }
        Ok(StepResult { event: None, message: None })
    }
}

/// The path of `doc`'s decision; None when it built none or the decision was skipped.
fn path_of_doc(doc: &DecideDoc) -> Option<NamedPath> {
    match &doc.decision {
        DecisionEntry::Results(found) => found.decision.path.clone(),
        DecisionEntry::Skipped { .. } => None,
    }
}

/// The plain final path decide gives with `inputs`' library facts but no collision (phase 3 design, part 6.7): the
/// path keep both labels, since the keep-both rule is the only place `path_collision` changes the path. `inputs` is
/// as it was on return. Def: P3-T11b. Use: `title_doc`.
fn plain_path_of(inputs: &mut DecideInputs) -> Option<String> {
    let facts = inputs.library.clone();
    inputs.library = LibraryFacts { path_collision: false, copy_labels_taken: 0, ..facts.clone() };
    let plain = path_of_doc(&decide_doc(inputs)).map(|named| named.path);
    inputs.library = facts;
    plain
}

/// Phase 3 design, part 6.7 ("Keep both" files under the next free copy label; P3-T11b): `doc` decides the
/// copy-labelled path `copy` for a keep-both answer; `is_free` looks at it, and while something stands there (a file, a
/// folder, a link) `inputs.library.copy_labels_taken` grows by 1 and decide runs again, the plain path's other facts
/// standing (no `library_facts` read of a copy path). A free path gives the document deciding it, also where the job's
/// own file of `own` is; with copy `COPY_LABEL_MAX` taken too it gives that last document, and the never-replacing
/// rename then holds the job. A read error of `is_free` is `library_unread`'s sentence, as `library_facts` gives it
/// (Ruling W22); a skipped decision is its sentence. It runs in the Decide step, never on the owner thread. Def:
/// P3-T11b. Use: `title_doc`.
fn free_copy(
    inputs: &mut DecideInputs,
    mut doc: DecideDoc,
    mut copy: NamedPath,
    own: &[FiledFile],
) -> Result<DecideDoc, String> {
    loop {
        let free = is_free(Path::new(&copy.path), own).map_err(|error| library_unread(&copy, &error))?;
        if free || KEEP_BOTH_COPY + inputs.library.copy_labels_taken >= COPY_LABEL_MAX {
            return Ok(doc);
        }
        inputs.library.copy_labels_taken += 1;
        doc = decide_doc(inputs);
        copy = match &doc.decision {
            DecisionEntry::Results(found) => match &found.decision.path {
                Some(path) => path.clone(),
                None => return Ok(doc),
            },
            DecisionEntry::Skipped { skipped } => return Err(skipped.clone()),
        };
    }
}

/// The staging share's health of `Step::staging_health`: whether `reach` finds `staging` reachable, with sentence 13
/// from the same answer when it does not (OR-5), and whether its free space reads as below `OUT_OF_SPACE` (R23.6).
/// Free space is read only from a share that answered, since `classify_title_failure` ignores it otherwise (review
/// round 1 of pull request 3, R34). Def: PR #14 review round 1 (R34). Use: `Step::staging_health`. Changed: OR-5.
fn staging_health_of(shares: &dyn ShareConnector, staging: &str) -> StagingHealth {
    let unanswered = match shares.reach(staging) {
        Reach::Reachable => None,
        Reach::Unreachable(why) => Some(root_unanswered(staging, &why)),
    };
    let out_of_space = unanswered.is_none() && shares.free_bytes(staging).is_ok_and(|free| free < OUT_OF_SPACE);
    StagingHealth { unanswered, out_of_space }
}

/// The deepest of `roots` that `path` is inside (`path_inside`): the one inside every other root that holds `path`,
/// so a Shows folder set inside the Movies folder is the root of a file under it (T43-E45). None when no root holds
/// `path`. Def: the final review's fix wave (from `remove_emptied_folders`).
fn deepest_root<'a>(roots: impl Iterator<Item = &'a str>, path: &str) -> Option<&'a str> {
    let holding: Vec<&str> = roots.filter(|root| path_inside(path, root)).collect();
    holding.iter().copied().find(|root| holding.iter().all(|other| path_inside(root, other)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::testsupport::{default_profile_xml, header_json, ustar_build, Scratch, ScratchExt};

    /// Engine M8 (T43-E45): with the Shows folder set inside the Movies folder, a file under the Shows folder has the
    /// Shows folder as its root, in either order of the two, so the Shows folder is never removed as a film's folder.
    #[test]
    fn the_deepest_root_holding_a_path_is_its_root() {
        let (movies, shows) = ("M:/Media", "M:/Media/Shows");
        let episode = "M:/Media/Shows/Made Up (2005)/Season 01/Made Up (2005) - S01E01.mkv";
        assert_eq!(deepest_root([movies, shows].into_iter(), episode), Some(shows));
        assert_eq!(deepest_root([shows, movies].into_iter(), episode), Some(shows));
        let film = "M:/Media/Made Up (2001)/Made Up (2001).mkv";
        assert_eq!(deepest_root([movies, shows].into_iter(), film), Some(movies));
        assert_eq!(deepest_root([movies, shows].into_iter(), "N:/Elsewhere/f.mkv"), None);
    }

    /// Only what is in the file makes it a broken one: a header that cannot be read at the moment stays.
    #[test]
    fn only_a_header_that_does_not_parse_is_removed() {
        let folders = Scratch::new("steps-broken-header");
        let ident = r#"{"tracks": [], "chapters": [], "container": {"properties": {"duration": 1000000000}}}"#;
        let good = folders.write_path("good/header.json", &header_json(ident));
        let broken = folders.write_path("broken/header.json", r#"{ "streams": ["#);
        let left = |path: &Path| {
            remove_a_broken_header(path);
            path.exists()
        };
        assert_eq!([&good, &broken, &folders.0.join("none/header.json")].map(|path| left(path)), [true, false, false]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = folders.write_path("locked/header.json", r#"{ "streams": ["#);
            fs::set_permissions(&locked, fs::Permissions::from_mode(0)).unwrap();
            // An administrator reads it all the same.
            if fs::read(&locked).is_err() {
                assert!(left(&locked));
            }
        }
    }

    /// The rip's name may hold the disc's, and a sentence that names no file says whose read it was.
    #[test]
    fn a_failed_read_names_one_of_the_two_files() {
        let raw = Path::new("staging").join("title_t00.mkv");
        for (message, side, said) in [
            ("ffprobe could not read title_t00.mkv to its end (Read error)", Side::Rip,
                "ffprobe could not read the rip to its end (Read error)"),
            ("ffprobe exited with code 1", Side::Rip, "the rip: ffprobe exited with code 1"),
            ("title_t00.mkv holds no picture", Side::Finished, "the finished file holds no picture"),
            ("ffprobe exited with code 1", Side::Finished, "the finished file: ffprobe exited with code 1"),
        ] {
            assert_eq!(read_failed(message, &raw, side), said);
        }
        assert_eq!(renamed("ffmpeg exited with code 1", &raw, Side::Rip), "ffmpeg exited with code 1");
    }

    /// What it says goes into the extra's note and job.log.
    #[test]
    fn a_rip_whose_size_cannot_be_read_is_not_named() {
        let folders = Scratch::new("steps-rip-size");
        let raw = folders.write_path("t01-00901/Made_Up_Film_t01.mkv", "12345");
        assert_eq!(rip_size(&raw), Ok(5));
        fs::remove_file(&raw).unwrap();
        let error = fs::metadata(&raw).unwrap_err();
        assert_eq!(rip_size(&raw), Err(format!("the rip: {error}")));
    }

    /// A staging share's health for these tests: answering, or not answering with sentence 13 for `S` (gone).
    fn health(share_healthy: bool, out_of_space: bool) -> StagingHealth {
        let unanswered = (!share_healthy).then(|| root_unanswered("S", "gone"));
        StagingHealth { unanswered, out_of_space }
    }

    /// Review round 1 of pull request 3 (R34): free space is read only from a staging share that answered.
    #[test]
    fn a_staging_share_that_does_not_answer_reads_no_free_space() {
        use lazymkv_platform::fakes::FakeShares;
        let down = FakeShares::new();
        down.set_reach("/s", Reach::Unreachable("gone".to_string()));
        let unanswered = Some("/s does not answer (gone)".to_string());
        assert_eq!(staging_health_of(&down, "/s"), StagingHealth { unanswered, out_of_space: false });
        assert_eq!(down.free_reads("/s"), 0);
        let full = FakeShares::new();
        full.set_free("/s", 0);
        assert_eq!(staging_health_of(&full, "/s"), StagingHealth { unanswered: None, out_of_space: true });
        assert_eq!(full.free_reads("/s"), 1);
    }

    /// T34-R14: a round in a job whose answers hold an identity fetches that film's record, though the saved search
    /// names another film, and the status line and the saved copies name the reviewed film.
    #[test]
    fn a_round_keeps_the_record_of_an_identity_the_answers_hold() {
        use lazymkv_clients::{dischash_url, record_url, search_url, RecordedTransport};
        use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
        use lazymkv_core::testsupport::{search_json, tmdb_movie_json};
        let data = Scratch::new("round-reviewed-data");
        let job = Scratch::new("round-reviewed-job");
        let store = Arc::new(Store::new(data.0.clone(), Arc::new(|| 7), None));
        job.write(
            "meta.json",
            concat!(
                r#"{"volume_label":"SYNTHETIC_MOVIE","format":"bluray","fingerprint":"ABC","disc_id":null,"#,
                r#""file_count":5,"total_bytes":1,"captured_unix":7}"#
            ),
        );
        job.write(
            "review.json",
            r#"{"format":"lazymkv review v1","overrides":{"identity":{"kind":"movie","id":900002}},"reviews":[]}"#,
        );
        let movie = |id| TmdbIdentity { kind: TmdbKind::Movie, id };
        let http = Arc::new(RecordedTransport::new());
        http.answer(&dischash_url("ABC"), 404, b"");
        let search = search_json(&[("movie", 900001, "Synthetic Movie", "Synthetic Movie", "2001-02-03")]);
        http.answer(&search_url("SYNTHETIC MOVIE"), 200, search.as_bytes());
        let other = tmdb_movie_json(900001, "Synthetic Movie", "Synthetic Movie", "2001-02-03", "en", Some(100));
        http.answer(&record_url(movie(900001)), 200, other.as_bytes());
        let chosen = tmdb_movie_json(900002, "Another Film", "Another Film", "2004-05-06", "en", Some(100));
        http.answer(&record_url(movie(900002)), 200, chosen.as_bytes());
        let lookups = Arc::new(Mutex::new(LookupBook::default()));
        let (sender, receiver) = std::sync::mpsc::channel();
        spawn_round(
            job.0.clone(),
            Arc::clone(&lookups),
            http.clone(),
            Some("tok".to_string()),
            "2026-10-23".to_string(),
            store,
            Box::new(move |result| sender.send(result).unwrap()),
        );
        assert_eq!(receiver.recv_timeout(Duration::from_secs(30)).unwrap(), Ok((false, false)));
        let asked: Vec<String> = http.requests().into_iter().map(|(url, _)| url).collect();
        assert!(asked.contains(&record_url(movie(900002))), "{asked:?}");
        assert!(!asked.contains(&record_url(movie(900001))), "{asked:?}");
        let record = fs::read_to_string(job.0.join("tmdb-record.json")).unwrap();
        assert!(record.contains("Another Film") && !record.contains("\"Synthetic Movie\""), "{record}");
        assert!(fs::read_to_string(job.0.join("tmdb.json")).unwrap().contains("Another Film"));
        let status = fs::read_to_string(job.0.join("lookup-status.txt")).unwrap();
        assert!(status.lines().any(|line| line == "tmdb movie/900002 200"), "{status}");
        assert!(!status.contains("900001"), "{status}");
    }

    /// T34-E29: a round in a job whose `review.json` cannot be read does not run: `done` gets the reader's sentence,
    /// which the owner writes to job.log as `the lookup round could not run: <sentence>`, and nothing is asked.
    #[test]
    fn a_round_with_unreadable_answers_asks_nothing() {
        use lazymkv_clients::RecordedTransport;
        let data = Scratch::new("round-unreadable-data");
        let job = Scratch::new("round-unreadable-job");
        let store = Arc::new(Store::new(data.0.clone(), Arc::new(|| 7), None));
        job.write(
            "meta.json",
            concat!(
                r#"{"volume_label":"SYNTHETIC_MOVIE","format":"bluray","fingerprint":"ABC","disc_id":null,"#,
                r#""file_count":5,"total_bytes":1,"captured_unix":7}"#
            ),
        );
        job.write("review.json", "not json");
        let http = Arc::new(RecordedTransport::new());
        let lookups = Arc::new(Mutex::new(LookupBook::default()));
        let (sender, receiver) = std::sync::mpsc::channel();
        spawn_round(
            job.0.clone(),
            Arc::clone(&lookups),
            http.clone(),
            Some("tok".to_string()),
            "2026-10-23".to_string(),
            store,
            Box::new(move |result| sender.send(result).unwrap()),
        );
        let refused = receiver.recv_timeout(Duration::from_secs(30)).unwrap().unwrap_err();
        let shown = job.0.join("review.json").display().to_string();
        assert!(refused.starts_with(&format!("{shown}: ")), "{refused}");
        assert_eq!(http.requests(), Vec::new());
        assert!(!job.0.join("lookup-status.txt").exists());
    }

    #[test]
    fn version_of_reads_the_banner_or_a_bare_version() {
        assert_eq!(version_of("MakeMKV v2.0.0 win(x64-release)"), Some((2, 0, 0)));
        assert_eq!(version_of("1.17.0"), Some((1, 17, 0)));
        assert_eq!(version_of("MakeMKV v2.0 beta"), None);
    }

    #[test]
    fn the_job_profile_is_written_from_appdata_tar_with_a_job_unique_name() {
        let s = Scratch::new("profile");
        s.write("tools/appdata.tar", ustar_build(&[("data/default.mmcp.xml", default_profile_xml().as_bytes())]));
        let written = write_job_profile(&s.0.join("tools/makemkvcon64"), &s.0.join("job"), "abc-1", ALL_TRACKS_SELECTION, JOB_PROFILE_FILE).unwrap();
        assert_eq!(written, s.0.join("job/job.mmcp.xml"));
        let xml = std::fs::read_to_string(written).unwrap();
        assert!(xml.contains("<name lang=\"eng\">lazymkv-abc-1</name>"));
        assert_eq!(xml.matches("defaultSelection=\"+sel:all,-sel:mvcvideo,=100:all\"").count(), 2);
    }

    #[test]
    fn a_missing_appdata_tar_is_an_error_naming_it() {
        let s = Scratch::new("no-tar");
        let error = write_job_profile(&s.0.join("makemkvcon64"), &s.0.join("job"), "abc-1", ALL_TRACKS_SELECTION, JOB_PROFILE_FILE).unwrap_err();
        assert!(error.contains("appdata.tar"), "{error}");
    }

    #[test]
    fn the_attempt_folder_is_numbered_after_the_last() {
        let s = Scratch::new("attempts");
        assert_eq!(next_attempt_dir(&s.0), s.0.join("attempt-1"));
        s.write("attempt-1/rip.txt", "");
        assert_eq!(next_attempt_dir(&s.0), s.0.join("attempt-2"));
    }

    /// Review round 1, V3: only the regular files whose extension is `mkv` in any ASCII case, sorted.
    #[test]
    fn mkv_files_lists_the_regular_mkv_files_sorted_in_any_case() {
        let s = Scratch::new("mkv-files");
        s.write("b.mkv", "b");
        s.write("A.MKV", "a");
        s.write("c.txt", "c");
        fs::create_dir_all(s.0.join("d.mkv")).unwrap();
        assert_eq!(mkv_files(&s.0), Ok(vec![s.0.join("A.MKV"), s.0.join("b.mkv")]));
    }

    /// Review round 1, V3 (RR1-6(a)): every caller runs after RipTitle made the folder, so a missing one is an error
    /// naming it, not an empty list.
    #[test]
    fn a_missing_title_folder_is_an_error_naming_it() {
        let s = Scratch::new("mkv-files-missing");
        let dir = s.0.join("t00-00800");
        let error = mkv_files(&dir).unwrap_err();
        assert!(error.starts_with(&format!("{}: ", dir.display())), "{error}");
    }

    /// Review round 1, V3: a path that is a regular file cannot be listed, on every OS, and the error names it.
    #[test]
    fn a_title_folder_that_is_a_file_is_an_error_naming_it() {
        let s = Scratch::new("mkv-files-file");
        s.write("t00-00800", "");
        let dir = s.0.join("t00-00800");
        let error = mkv_files(&dir).unwrap_err();
        assert!(error.starts_with(&format!("{}: ", dir.display())), "{error}");
    }

    /// B1, T35-E28: a step's title folder listing that does not answer within the share limit is sentence 17 with
    /// `timed_out` set; a listing error of another kind is the same sentence as `mkv_files` gives, with it unset.
    #[test]
    fn a_title_folder_listing_that_does_not_answer_is_told_apart() {
        let s = Scratch::new("mkv-files-unanswered");
        let dir = s.0.join("t00-00800");
        let fake = Arc::new(lazymkv_platform::fakes::FakeShares::new());
        let limit = Duration::from_millis(100);
        let shares: Arc<dyn ShareConnector> = Arc::new(lazymkv_platform::Bounded::new(Arc::clone(&fake) as _, limit));
        let missing = step_mkv_files(&shares, &dir).unwrap_err();
        assert_eq!(missing, Unlisted { message: mkv_files(&dir).unwrap_err(), timed_out: false });
        let gate = fake.stall_listings(s.0.to_str().unwrap());
        let error = step_mkv_files(&shares, &dir).unwrap_err();
        gate.release();
        let message = format!("{} did not answer within 0.1 s", dir.display());
        assert_eq!(error, Unlisted { message, timed_out: true });
    }

    /// Review round 1, V5 (RR1-8): a staging folder that cannot be emptied is a write error on staging, so its class is
    /// Output whatever the share check says, never Unknown or MediaReadError.
    #[test]
    fn a_title_folder_that_cannot_be_emptied_is_classed_by_the_share_check() {
        use lazymkv_core::job::OutputCause;
        let output = |cause| Failure { class: FailureClass::Output, output: Some(cause) };
        let classed = |healthy, full| staging_write_failure(health(healthy, full), "F".into()).0;
        assert_eq!(classed(false, false), output(OutputCause::ShareUnreachable));
        assert_eq!(classed(false, true), output(OutputCause::ShareUnreachable));
        assert_eq!(classed(true, true), output(OutputCause::OutOfSpace));
        assert_eq!(classed(true, false), output(OutputCause::WriteError));
    }

    /// The final review of review round 1 (C1, RR1-7): a title folder VerifyFile cannot list is classed by the share
    /// check with no write error, so a healthy staging fails Unknown rather than cycling through AwaitingShare.
    #[test]
    fn a_title_folder_verify_cannot_list_is_unknown_on_a_healthy_staging() {
        use lazymkv_core::job::OutputCause;
        let output = |cause| Failure { class: FailureClass::Output, output: Some(cause) };
        let classed = |healthy, full| unlisted_title_failure(health(healthy, full), "F".into()).0;
        assert_eq!(classed(true, false), Failure { class: FailureClass::Unknown, output: None });
        assert_eq!(classed(false, false), output(OutputCause::ShareUnreachable));
        assert_eq!(classed(false, true), output(OutputCause::ShareUnreachable));
        assert_eq!(classed(true, true), output(OutputCause::OutOfSpace));
    }

    /// Ruling T5-R56 (design part 5.6 step 6, review round 1 of pull request 3, V5): a unit's write error on the staging
    /// share waits for the share as a failed rip does, and any other unit failure is Unknown while the staging share
    /// answers, without reading its health.
    #[test]
    fn a_unit_staging_error_is_classed_by_the_share_check_and_a_failed_one_is_unknown() {
        use lazymkv_core::job::OutputCause;
        let output = |cause| Failure { class: FailureClass::Output, output: Some(cause) };
        let down = || health(false, false);
        let unasked = || -> Option<String> { panic!("a staging error asks no root") };
        let staged = unit_result(UnitError::Staging("S/abc-1/evidence: denied".to_string()), down, unasked);
        assert_eq!(staged.event, Some(Event::DecisionFailed { failure: output(OutputCause::ShareUnreachable) }));
        // OR-5: a job that waits for the share says the share does not answer.
        assert_eq!(staged.message.as_deref(), Some("S/abc-1/evidence: denied; S does not answer (gone)"));
        let full = || health(true, true);
        let staged = unit_result(UnitError::Staging("S/abc-1/evidence/t00.mks: no space".to_string()), full, unasked);
        assert_eq!(staged.event, Some(Event::DecisionFailed { failure: output(OutputCause::OutOfSpace) }));
        assert_eq!(staged.message.as_deref(), Some("S/abc-1/evidence/t00.mks: no space"));
        let unread = || -> StagingHealth { panic!("a failed unit reads no health") };
        let failed = unit_result(UnitError::Failed("ffmpeg exited with code 2".to_string()), unread, || None);
        assert_eq!(failed.event, Some(Event::DecisionFailed { failure: UNKNOWN }));
        assert_eq!(failed.message.as_deref(), Some("ffmpeg exited with code 2"));
    }

    /// T35-R14: a failed unit while the staging root does not answer waits for the share, its message followed by `; `
    /// and sentence 13; a cancel is never classed and asks no root.
    #[test]
    fn a_failed_unit_on_a_lost_staging_share_waits_for_it_and_a_cancel_is_not_classed() {
        let unread = || -> StagingHealth { panic!("a failed unit reads no health") };
        let lost = || Some(root_unanswered("S", "gone"));
        let failed = unit_result(UnitError::Failed("ffmpeg exited with code 2".to_string()), unread, lost);
        assert_eq!(failed.event, Some(Event::DecisionFailed { failure: SHARE_LOST }));
        assert_eq!(failed.message.as_deref(), Some("ffmpeg exited with code 2; S does not answer (gone)"));
        let unasked = || -> Option<String> { panic!("a cancel asks no root") };
        let cancelled = unit_result(UnitError::Failed(CANCELLED.to_string()), unread, unasked);
        assert_eq!(cancelled.event, Some(Event::DecisionFailed { failure: UNKNOWN }));
        assert_eq!(cancelled.message.as_deref(), Some(CANCELLED));
    }

    /// Ruling W16: `started` is the record's start, not the clock at VerifyFile.
    #[test]
    fn started_is_the_records_rip_start_not_the_clock() {
        let host = lazymkv_platform::fakes::FakeHost::new("2026-10-23", 1_792_800_000);
        let mut title = TitleRecord {
            key: "t00-00800".to_string(), scan_title: 0, rip_index: None, attempts: 1, verified: false,
            verify_failures: 0, read_errors: Vec::new(), rip_reviews: Vec::new(), decision: None, filed: None,
            in_library: None, rip_started_ms: Some(1_700_000_000_123), copy_index: None, read_failures: 0,
            left_out: None,
        };
        assert_eq!(rip_started_text(&title, &host).as_deref(), Some("2023-11-14 22:13:20.123"));
        title.rip_started_ms = None;
        assert_eq!(rip_started_text(&title, &host), None);
    }

    /// PU5-R10: which results of RipTitle and VerifyFile `kept_resumable` changes, and which it leaves alone.
    #[test]
    fn only_an_unknown_failure_of_a_job_with_unread_titles_is_made_a_read_error() {
        let title = |scan_title: u32, read_failures: u32, verified: bool| TitleRecord {
            key: format!("t{scan_title:02}-00800"), scan_title, rip_index: None, attempts: 1, verified,
            verify_failures: 0, read_errors: Vec::new(), rip_reviews: Vec::new(), decision: None, filed: None,
            in_library: None, rip_started_ms: None, copy_index: None, read_failures, left_out: None,
        };
        let unread = JobRecord {
            format: "x".to_string(), id: "abc-1".to_string(), fingerprint: "AAA".to_string(), disc_id: None,
            drive: "tok0".to_string(), created_unix: 1, updated_unix: 1, state: State::Ripping, message: None,
            rip_again: false, profile: "job.mmcp.xml".to_string(), plan: None,
            titles: vec![title(0, 1, false), title(1, 0, true)], filed_unix: None, collisions: Vec::new(),
            notes: Vec::new(), tuning_copy: None, rip_deleted_unix: None, copy_read_failures: 0, titles_read: 1,
            unread: true,
        };
        let failed = |class| Event::TitleRipFailed { failure: Failure { class, output: None } };
        let read_error = failed(FailureClass::MediaReadError);
        let unknown = || with(failed(FailureClass::Unknown), "no drive".to_string());
        let changed = kept_resumable(&unread, unknown());
        assert_eq!(changed.event, Some(read_error.clone()));
        assert_eq!(changed.message.as_deref(), Some("no drive; title 0 could not be read"));
        // The count was started again: the mark still says it, and no title is unread now.
        let again = JobRecord { titles: vec![title(0, 0, false), title(1, 0, true)], ..unread.clone() };
        let changed = kept_resumable(&again, unknown());
        assert_eq!((changed.event, changed.message.as_deref()), (Some(read_error), Some("no drive")));

        let same = |record: &JobRecord, result: fn() -> StepResult| {
            let (before, after) = (result(), kept_resumable(record, result()));
            assert_eq!((after.event, after.message), (before.event, before.message));
        };
        let no_drive = || with(Event::TitleRipFailed { failure: UNKNOWN }, "no drive".to_string());
        same(&JobRecord { unread: false, ..unread.clone() }, no_drive);
        same(&JobRecord { titles: vec![title(0, 1, true), title(1, 0, true)], ..unread.clone() }, no_drive);
        same(&JobRecord { state: State::Extracting, ..unread.clone() }, no_drive);
        same(&unread, || with(Event::TitleRipFailed { failure: UNKNOWN }, CANCELLED.to_string()));
        same(&unread, || with(Event::TitleRipFailed { failure: SHARE_LOST }, "S does not answer".to_string()));
        same(&unread, cancelled);
        same(&unread, || event(Event::DiscUnfinished));
        same(&unread, || with(Event::TitleVerifyFailed { second: false, last: false }, "short".to_string()));
    }

    /// T36-R11: whether the copy is complete is read from the job folder's `backup.txt` with the line reader: a copy
    /// that printed `MSG:5070` is, one that printed `MSG:5069`, one cut before its final message and a missing file are
    /// not. The copy's folder is `<staging>/<job id>/backup`.
    #[test]
    fn a_complete_copy_is_read_from_backup_txt() {
        let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
        let done = fs::read_to_string(scenarios.join("movie-direct-copy/copy.txt")).unwrap();
        let failed = fs::read_to_string(scenarios.join("movie-direct-copy-read-errors/copy-read-errors.txt")).unwrap();
        assert!(done.contains("MSG:5070,") && failed.contains("MSG:5069,"));
        let before_the_end = done.lines().take_while(|line| !line.starts_with("MSG:5070,"));
        let cut: String = before_the_end.map(|line| format!("{line}\n")).collect();
        assert!(cut.lines().count() > 1);
        let s = Scratch::new("copy-complete");
        assert!(!copy_is_complete(&s.0), "no backup.txt");
        s.write("backup.txt", &done);
        assert!(copy_is_complete(&s.0), "MSG:5070");
        s.write("backup.txt", &failed);
        assert!(!copy_is_complete(&s.0), "MSG:5069");
        s.write("backup.txt", &cut);
        assert!(!copy_is_complete(&s.0), "cut before its final message");
        assert_eq!(copy_dir("/s", "abc-1"), Path::new("/s").join("abc-1").join("backup"));
    }

    /// Fix round 2 of Task 7 (T36-R11): a complete copy is copied again only when the staging share answered, asked
    /// first, and its `BDMV` is truly not there; `BDMV` that cannot be looked at, or that is not a folder, leaves the
    /// copy as it is. An incomplete copy is copied again without asking either.
    #[test]
    fn a_complete_copy_is_copied_again_only_when_the_share_answers_and_bdmv_is_not_there() {
        let refused = || Err(io::Error::from(io::ErrorKind::PermissionDenied));
        let missing = || Err(io::Error::from(io::ErrorKind::NotFound));
        let never = || -> io::Result<bool> { panic!("BDMV must not be looked at") };
        let answers = || true;
        let unasked = || -> bool { panic!("the share must not be asked again") };
        assert!(matches!(copy_start(false, false, never, unasked), CopyStart::Copy));
        assert!(matches!(copy_start(false, true, never, unasked), CopyStart::Copy));
        assert!(matches!(copy_start(true, false, never, unasked), CopyStart::LeaveAsIs(None)));
        assert!(matches!(copy_start(true, true, || Ok(true), unasked), CopyStart::Keep));
        assert!(matches!(copy_start(true, true, missing, answers), CopyStart::Copy));
        let left = copy_start(true, true, refused, unasked);
        assert!(matches!(&left, CopyStart::LeaveAsIs(Some(e)) if e.kind() == io::ErrorKind::PermissionDenied));
        assert!(matches!(copy_start(true, true, || Ok(false), unasked), CopyStart::LeaveAsIs(Some(_))));
    }

    /// T36-E26 and T35-R15: a `BDMV` of a complete copy that reads as not found is believed only when the staging
    /// share still answers right after. A share that dropped between the first check and the look (Windows reads its
    /// errors 53 and 67 as not found) leaves the copy as it is, `backup.txt` included.
    #[test]
    fn a_bdmv_not_found_on_a_share_that_then_drops_leaves_the_copy_as_it_is() {
        let missing = || Err(io::Error::from(io::ErrorKind::NotFound));
        let asked = std::cell::Cell::new(0);
        let dropped = || {
            asked.set(asked.get() + 1);
            false
        };
        assert!(matches!(copy_start(true, true, missing, dropped), CopyStart::LeaveAsIs(None)));
        assert_eq!(asked.get(), 1, "the share is asked again after the not found");
    }

    /// movie-direct-copy-plan's plan with `direct_candidates_max` 0, a plan in copy mode (T34-R4), its first title
    /// the film and its second not wanted.
    fn copy_plan() -> Plan {
        use lazymkv_core::lookup::LookupInputs;
        use lazymkv_core::settings::Settings;
        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy-plan/scan.txt");
        let typed = disc(&parse(&fs::read_to_string(scan).unwrap())).unwrap();
        let settings = Settings { direct_candidates_max: 0, ..Settings::default() };
        let mut planned = plan(&PlanInputs {
            disc: &typed, fingerprint: Some("AAA"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &settings,
        })
        .unwrap();
        assert_eq!((planned.mode, planned.titles.len()), (Mode::Copy, 2));
        planned.titles[0].role = PlannedRole::Feature { edition: None, theatrical: true };
        planned.titles[1].role = PlannedRole::NotWanted;
        planned
    }

    /// The record of each title of `plan`, each with its number in the copy's scan.
    fn records_of(plan: &Plan) -> Vec<TitleRecord> {
        let indexed = |planned: &PlannedTitle| TitleRecord { copy_index: Some(planned.title), ..new_title(planned) };
        plan.titles.iter().map(indexed).collect()
    }

    /// T36-R18: a title of a plan in copy mode with a number in the copy's scan is staged under `extract`; a title
    /// with no such number, and every title of a plan in direct mode (a job that fell back included), under `rip`.
    #[test]
    fn a_title_of_a_copy_job_is_staged_under_extract_and_a_ripped_one_under_rip() {
        let copy = copy_plan();
        let records = records_of(&copy);
        let key = records[0].key.clone();
        let under = |kind: &str| Path::new("/s").join("a-1").join(kind).join(&key);
        assert_eq!(staged_dir("/s", "a-1", &copy, &records[0]), under("extract"));
        let unmatched = TitleRecord { copy_index: None, ..records[0].clone() };
        assert_eq!(staged_dir("/s", "a-1", &copy, &unmatched), under("rip"));
        let fell_back = fallen_back(&copy, 1).unwrap();
        assert_eq!(fell_back.mode, Mode::Direct);
        assert_eq!(staged_dir("/s", "a-1", &fell_back, &records[0]), under("rip"));
        assert_eq!(staged_dir("/s", "a-1", &fell_back, &unmatched), under("rip"));
    }

    /// The what-to-keep design, part 9.5: no pass runs for an extra, so the dataset copy takes nothing of one, ripped
    /// or left out, in a direct job and in a copy job.
    #[test]
    fn the_dataset_copy_takes_no_extra() {
        let mut plan = crate::space::tests::plan_with_an_extra();
        let mut record = JobRecord {
            format: "x".to_string(), id: "abc-1".to_string(), fingerprint: "AAA".to_string(), disc_id: None,
            drive: "d".to_string(), created_unix: 0, updated_unix: 0, state: State::RipVerified { after_copy: false },
            message: None, rip_again: false, profile: "p".to_string(), plan: None, titles: records_of(&plan),
            filed_unix: None, collisions: Vec::new(), notes: Vec::new(), tuning_copy: None, rip_deleted_unix: None,
            copy_read_failures: 0, titles_read: 1, unread: false,
        };
        for title in &mut record.titles {
            (title.rip_index, title.verified) = (Some(title.scan_title), true);
        }
        for mode in [Mode::Direct, Mode::Copy] {
            plan.mode = mode;
            record.plan = Some(plan.clone());
            assert_eq!(staged_keys(&record), ["t00-00800"], "{mode:?}");
            assert!(has_staged_file(Some(&plan), &record.titles[1]), "{mode:?}");
            let left_out = TitleRecord { left_out: Some("reading it failed".into()), ..record.titles[1].clone() };
            assert!(!has_staged_file(Some(&plan), &left_out), "{mode:?}");
        }
    }

    /// T36-E25: at the copy's second match only a title not yet extracted takes its new number; a title already
    /// extracted (it has a `rip_index`) keeps its `copy_index`, even when the new scan matches it under another number
    /// or not at all, so its file is still found under `extract`. A title the second match does not name is left alone.
    #[test]
    fn a_title_already_extracted_keeps_its_copy_index_through_the_second_match() {
        let copy = copy_plan();
        let mut records = records_of(&copy);
        let (film, cut) = (records[0].key.clone(), records[1].key.clone());
        records[0].rip_index = Some(0);
        let mut extra = records[1].clone();
        extra.key = "t09-00809".to_string();
        records.push(extra);
        let before = records.clone();
        rematch(&mut records, &[(film.clone(), None), (cut.clone(), Some(0))], &cut);
        assert_eq!(records[0], before[0], "the extracted title keeps its copy_index");
        assert_eq!(records[1].copy_index, Some(0), "a title not yet extracted takes its new number");
        assert_eq!(records[2], before[2], "a title the match does not name is left alone");
        rematch(&mut records, &[(film.clone(), Some(1)), (cut.clone(), None)], &cut);
        assert_eq!(records[0].copy_index, before[0].copy_index);
        assert_eq!(records[1].copy_index, None);
        let under = |kind: &str| Path::new("/s").join("a-1").join(kind).join(&records[0].key);
        assert_eq!(staged_dir("/s", "a-1", &copy, &records[0]), under("extract"));
        // The title being extracted again, after an extraction that did not verify, takes its new number.
        rematch(&mut records, &[(film.clone(), Some(1))], &film);
        assert_eq!(records[0].copy_index, Some(1));
    }

    /// T36-R5: an extraction never fails as MediaReadError, so the row that resumes a job when a disc arrives is never
    /// reached: such a failure is fed as Unknown, every other class as it is, and Extracting takes each.
    #[test]
    fn an_extraction_never_fails_as_a_read_error() {
        use lazymkv_core::job::reduce;
        let classes = [
            FailureClass::DriveIncapable, FailureClass::MediaReadError, FailureClass::Licence,
            FailureClass::NeedsMakeMkvUpdate, FailureClass::NeedsNetwork, FailureClass::Output,
            FailureClass::LookupUnavailable, FailureClass::ToolMissing, FailureClass::Unknown,
        ];
        for class in classes {
            let output = (class == FailureClass::Output).then_some(OutputCause::ShareUnreachable);
            let fed = extract_failed(Failure { class, output });
            let Event::ExtractFailed { failure } = fed else { panic!("{fed:?}") };
            let expected = if class == FailureClass::MediaReadError { FailureClass::Unknown } else { class };
            assert_eq!((failure.class, failure.output), (expected, output), "{class:?}");
            let (state, _) = reduce(&State::Extracting, &fed).unwrap_or_else(|e| panic!("{class:?}: {e:?}"));
            assert!(!matches!(state, State::Failed { class: FailureClass::MediaReadError, .. }), "{state:?}");
        }
    }

    /// T36-R5: a file VerifyFile cannot compare in Extracting feeds ExtractFailed, which Extracting takes, never
    /// TitleRipFailed, which it rejects; in Ripping it stays TitleRipFailed.
    #[test]
    fn a_file_that_cannot_be_verified_in_extracting_feeds_extract_failed() {
        use lazymkv_core::job::reduce;
        let failure = UNKNOWN;
        let extracting = unverified_event(&State::Extracting)(failure);
        assert_eq!(extracting, Event::ExtractFailed { failure });
        let (state, _) = reduce(&State::Extracting, &extracting).unwrap();
        assert_eq!(state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Extracting) });
        assert!(reduce(&State::Extracting, &Event::TitleRipFailed { failure }).is_err());
        assert_eq!(unverified_event(&State::Ripping)(failure), Event::TitleRipFailed { failure });
    }

    /// T36-R29: the title an extraction takes is the first wanted title of the plan that is not done, and it is the
    /// last when no other wanted title is left, whatever unwanted titles follow it.
    #[test]
    fn the_last_wanted_title_ends_the_extraction_with_unwanted_titles_after_it() {
        let mut plan = copy_plan();
        let mut records = records_of(&plan);
        assert_eq!(extraction_target(&plan, &records), Some((0, true)));
        plan.titles[1].role = PlannedRole::Feature { edition: Some("Extended Cut".to_string()), theatrical: false };
        assert_eq!(extraction_target(&plan, &records), Some((0, false)));
        records[0].verified = true;
        assert_eq!(extraction_target(&plan, &records), Some((1, true)));
        records[0].verified = false;
        plan.titles[0].role = PlannedRole::NotWanted;
        assert_eq!(extraction_target(&plan, &records), Some((1, true)));
        records[1].rip_reviews = vec![ReviewReason::CopyHashErrors, ReviewReason::VerifyFailed];
        assert_eq!(extraction_target(&plan, &records), None, "a title kept after its second failure is done");
        records.reverse();
        plan.titles[0].role = PlannedRole::Feature { edition: None, theatrical: true };
        assert_eq!(extraction_target(&plan, &records), Some((1, true)), "the record found by its key");
    }

    /// A synthetic disc under `s` as the harness builds one: an index, a playlist and a stream of `stream` zero bytes.
    fn disc_volume(s: &Scratch, name: &str, stream: usize) -> PathBuf {
        s.write(&format!("{name}/BDMV/index.bdmv"), "INDX0200");
        s.write(&format!("{name}/BDMV/PLAYLIST/00800.mpls"), "MPLS0200");
        s.write(&format!("{name}/BDMV/STREAM/00001.m2ts"), vec![0u8; stream]);
        s.0.join(name)
    }

    /// The job folder's snapshot, read whole.
    fn snapshot_files(job: &Path) -> Vec<Vec<u8>> {
        ["files.json", "meta.json", "nav/BDMV/index.bdmv", "nav/BDMV/PLAYLIST/00800.mpls"]
            .iter()
            .map(|file| fs::read(job.join(file)).unwrap())
            .collect()
    }

    /// engine.md:587 (V10): a different disc in the job's drive leaves the job's nav/, files.json and meta.json as they
    /// were, and no fresh snapshot behind.
    #[test]
    fn a_different_disc_leaves_the_jobs_snapshot_unchanged() {
        let s = Scratch::new("aside-differs");
        let job = s.0.join("job");
        let fingerprint = snapshot(&disc_volume(&s, "a", 1000), "A", &job, 1).unwrap().fingerprint.unwrap();
        let before = snapshot_files(&job);
        let error = snapshot_aside(&disc_volume(&s, "b", 2000), "B", &job, 2, &fingerprint).unwrap_err();
        let tail = format!(" differs from the job's {fingerprint}");
        assert!(error.starts_with("the disc's fingerprint ") && error.ends_with(&tail), "{error}");
        assert_eq!(snapshot_files(&job), before);
        assert!(!job.join(FRESH_SNAPSHOT).exists());
    }

    #[test]
    fn a_matching_disc_swaps_in_the_new_snapshot() {
        let s = Scratch::new("aside-matches");
        let job = s.0.join("job");
        let disc = disc_volume(&s, "a", 1000);
        let fingerprint = snapshot(&disc, "A", &job, 1).unwrap().fingerprint.unwrap();
        fs::write(job.join("nav/BDMV/stale.bdmv"), b"an older snapshot's file").unwrap();
        snapshot_aside(&disc, "A", &job, 2, &fingerprint).unwrap();
        let meta: Value = serde_json::from_slice(&fs::read(job.join("meta.json")).unwrap()).unwrap();
        assert_eq!(meta["captured_unix"], json!(2));
        assert!(job.join("nav/BDMV/index.bdmv").is_file());
        assert!(!job.join("nav/BDMV/stale.bdmv").exists());
        assert!(!job.join(FRESH_SNAPSHOT).exists());
        assert!(!job.join(OLD_SNAPSHOT).exists());
    }

    /// The job folder `<s>/job` snapshotted from disc a (captured 1) and `FRESH_SNAPSHOT` from disc a (captured 2), so
    /// meta.json differs from its fresh copy; with the job folder, disc a's fingerprint.
    fn job_and_fresh(s: &Scratch) -> (PathBuf, String) {
        let job = s.0.join("job");
        let disc = disc_volume(s, "a", 1000);
        let fingerprint = snapshot(&disc, "A", &job, 1).unwrap().fingerprint.unwrap();
        snapshot(&disc, "A", &job.join(FRESH_SNAPSHOT), 2).unwrap();
        (job, fingerprint)
    }

    /// A rename that fails its calls numbered in `fail` (counted from 1) with `held`, and renames otherwise.
    fn failing_rename(fail: &[usize]) -> impl FnMut(&Path, &Path) -> io::Result<()> + '_ {
        let mut calls = 0;
        move |from, to| {
            calls += 1;
            if fail.contains(&calls) {
                return Err(io::Error::other("held"));
            }
            fs::rename(from, to)
        }
    }

    /// Review round 1 of pull request 3 (V12): whichever of the swap's six moves fails, every entry moved goes back, so
    /// the job folder keeps its own snapshot whole, and OLD_SNAPSHOT is gone. Only because each failure here is one
    /// move and the rollback's own moves succeed: a crash between two moves, or a rollback whose own move back fails,
    /// can leave the folder mixed between two snapshots of one fingerprint, and the next successful Fingerprint
    /// rewrites it (the round's final review, W2).
    #[test]
    fn a_swap_that_fails_at_any_move_leaves_the_jobs_own_snapshot_whole() {
        for fail_at in 1..=6 {
            let s = Scratch::new(&format!("swap-fails-{fail_at}"));
            let (job, _) = job_and_fresh(&s);
            let before = snapshot_files(&job);
            let fail = [fail_at];
            let mut rename = failing_rename(&fail);
            let error = swap_in(&job, &job.join(FRESH_SNAPSHOT), &job.join(OLD_SNAPSHOT), &mut rename).unwrap_err();
            assert_eq!(error.to_string(), "held", "{fail_at}");
            assert_eq!(snapshot_files(&job), before, "{fail_at}");
            assert!(!job.join(OLD_SNAPSHOT).exists(), "{fail_at}");
        }
    }

    /// Review round 1 of pull request 3 (V12): an entry a rollback could not put back stays in OLD_SNAPSHOT, as one a
    /// crash left there would, and the next run puts it back before anything else.
    #[test]
    fn an_entry_left_aside_by_a_failed_rollback_or_a_crash_is_put_back_by_the_next_run() {
        let s = Scratch::new("swap-left-aside");
        let (job, fingerprint) = job_and_fresh(&s);
        let before = snapshot_files(&job);
        let index = fs::read(job.join("nav/BDMV/index.bdmv")).unwrap();
        let fail = [5, 8];
        let mut rename = failing_rename(&fail);
        swap_in(&job, &job.join(FRESH_SNAPSHOT), &job.join(OLD_SNAPSHOT), &mut rename).unwrap_err();
        assert!(!job.join("nav").exists());
        assert_eq!(fs::read(job.join(OLD_SNAPSHOT).join("nav/BDMV/index.bdmv")).unwrap(), index);
        let error = snapshot_aside(&disc_volume(&s, "b", 2000), "B", &job, 3, &fingerprint).unwrap_err();
        assert!(error.starts_with("the disc's fingerprint "), "{error}");
        assert_eq!(snapshot_files(&job), before);
        assert!(!job.join(OLD_SNAPSHOT).exists());
    }

    /// Review round 1 of pull request 3 (V12): a job file another process holds stops the swap at its move aside (os
    /// error 32), every entry already moved goes back, so the job's snapshot is whole, and a second call once the file
    /// is let go swaps the new snapshot in.
    #[cfg(windows)]
    #[test]
    fn a_held_job_file_stops_the_swap_and_leaves_the_snapshot_whole() {
        use std::os::windows::fs::OpenOptionsExt;
        let s = Scratch::new("aside-held");
        let job = s.0.join("job");
        let disc = disc_volume(&s, "a", 1000);
        let fingerprint = snapshot(&disc, "A", &job, 1).unwrap().fingerprint.unwrap();
        let before = snapshot_files(&job);
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(job.join("meta.json")).unwrap();
        let error = snapshot_aside(&disc, "A", &job, 2, &fingerprint).unwrap_err();
        assert!(error.starts_with("the disc's recording could not be put in place: "), "{error}");
        assert!(error.contains("os error 32"), "{error}");
        drop(held);
        assert_eq!(snapshot_files(&job), before);
        assert!(!job.join(OLD_SNAPSHOT).exists());
        snapshot_aside(&disc, "A", &job, 2, &fingerprint).unwrap();
        let meta: Value = serde_json::from_slice(&fs::read(job.join("meta.json")).unwrap()).unwrap();
        assert_eq!(meta["captured_unix"], json!(2));
    }

    #[test]
    fn a_fresh_snapshot_a_crash_left_is_replaced() {
        let s = Scratch::new("aside-leftover");
        let job = s.0.join("job");
        let disc = disc_volume(&s, "a", 1000);
        let fingerprint = snapshot(&disc, "A", &job, 1).unwrap().fingerprint.unwrap();
        s.write(&format!("job/{FRESH_SNAPSHOT}/nav/BDMV/left.bdmv"), "left by a crash");
        snapshot_aside(&disc, "A", &job, 2, &fingerprint).unwrap();
        assert!(!job.join(FRESH_SNAPSHOT).exists());
        assert!(!job.join("nav/BDMV/left.bdmv").exists());
    }

    #[test]
    fn a_disc_that_cannot_be_walked_leaves_the_jobs_snapshot_unchanged() {
        let s = Scratch::new("aside-unwalked");
        let job = s.0.join("job");
        let fingerprint = snapshot(&disc_volume(&s, "a", 1000), "A", &job, 1).unwrap().fingerprint.unwrap();
        let before = snapshot_files(&job);
        let error = snapshot_aside(&s.0.join("absent"), "", &job, 2, &fingerprint).unwrap_err();
        assert!(error.starts_with("the disc's recording could not be written: "), "{error}");
        assert_eq!(snapshot_files(&job), before);
        assert!(!job.join(FRESH_SNAPSHOT).exists());
    }
}
