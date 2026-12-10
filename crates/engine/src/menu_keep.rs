//! The job's side of keeping a Java menu's files (plan: agent mode step 3, KF-9 to KF-14): what a job in `Detected`
//! does with `keep_menu_files` once its recording is written, on both paths that record a disc.
//!
//! The two callers, the new job's recording thread (`arrival::spawn_recording`) and the Fingerprint step of a restart,
//! a return or a Retry (`steps`), do the same three things in the same order: `keep_for_job`, then `hand_over`, which
//! writes the line to job.log and then posts the note's change. With `menu_agent_command` empty nothing here reads or
//! writes a file, and nothing is posted.

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::time::{Duration, Instant};

use lazymkv_core::fingerprint::DiscFile;
use lazymkv_core::record::JobRecord;
use lazymkv_core::recording::files::FilesEntry;
use lazymkv_core::review::{Note, Noted};
use lazymkv_core::settings::Settings;
use lazymkv_core::snapshot::{MENU_FILES_MAX_BYTES, MENU_FILES_MAX_FILES};
use lazymkv_tools::{keep_menu_files, size_text, CancelToken, MenuFilesKept, Stop, MENU_FILES_NEW};

use crate::owner::{panic_text, RecordEdit};

/// How long the copy of the menu files may take, in seconds, before it is stopped as out of time (KF-5).
pub(crate) const MENU_FILES_SECONDS: u64 = 120;

/// What a caller writes after a copy (KF-13): the line for job.log, when there is one, and what becomes of the job's
/// `menu_files_not_kept` note.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct KeepReport {
    /// The job.log line; None only when agent mode is off.
    pub(crate) log: Option<String>,
    /// The change to the job's note.
    pub(crate) note: NoteChange,
}

/// What becomes of the job's `menu_files_not_kept` note (KF-13).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NoteChange {
    /// The note stays as it is, there or not.
    Leave,
    /// The note goes, when the job has it.
    Remove,
    /// The note is put on the job with this sentence as its detail, replacing the sentence it had.
    Set(String),
}

/// The line and the note's change for a copy's outcome (KF-13): files kept, or kept before, take the note away; a disc
/// without a Java menu and a cancelled copy leave it; a copy over a cap, one that failed and one out of time set it,
/// and job.log gets the note's sentence.
pub(crate) fn report(kept: &MenuFilesKept) -> KeepReport {
    let line = |text: String, note: NoteChange| KeepReport { log: Some(text), note };
    let noted = |sentence: String| KeepReport { log: Some(sentence.clone()), note: NoteChange::Set(sentence) };
    let not_kept = |reason: &str| {
        noted(format!(
            "the disc's menu files could not be kept ({reason}), so agent mode has nothing to read for this job"
        ))
    };
    match kept {
        MenuFilesKept::Kept { files, bytes } => {
            line(format!("menu files: kept {files} files, {}", size_text(*bytes)), NoteChange::Remove)
        }
        MenuFilesKept::AlreadyKept => line("menu files: already kept".to_string(), NoteChange::Remove),
        MenuFilesKept::NoJavaMenu => {
            line("menu files: none kept, the disc has no Java menu".to_string(), NoteChange::Leave)
        }
        MenuFilesKept::OverCap { files, bytes } => noted(format!(
            "the disc's menu files are {} in {files} files, over the cap of {} MiB or {MENU_FILES_MAX_FILES} files, so \
             none was kept and agent mode has nothing to read for this job",
            size_text(*bytes),
            MENU_FILES_MAX_BYTES / (1024 * 1024)
        )),
        MenuFilesKept::Failed { reason } => not_kept(reason),
        MenuFilesKept::Stopped(Stop::OutOfTime) => {
            not_kept(&format!("the copy took longer than {MENU_FILES_SECONDS} s"))
        }
        MenuFilesKept::Stopped(Stop::Cancelled) => {
            line("menu files: the copy was stopped".to_string(), NoteChange::Leave)
        }
    }
}

/// Keeps the menu files of the disc at `root` in `job_dir` when agent mode is on (KF-1, KF-9 to KF-14), and says what
/// to write. With `settings.menu_agent_command` empty it returns `{ log: None, note: Leave }` and touches nothing.
/// Otherwise the copy plans from `<job_dir>/files.json` (KF-11; unreadable, not a list, or a negative size is `Failed`
/// with the reason `files.json: <error>`), runs inside `catch_unwind` (a panic is `Failed` with the reason `it
/// panicked: <text>`), and is stopped as `Cancelled` once `cancel` is raised (KF-14) or as `OutOfTime` once
/// `MENU_FILES_SECONDS` have passed since the call (KF-5). A folder already kept is left as it is and a leftover
/// `menu-files.lazymkv-new` beside it is removed (KF-9).
pub(crate) fn keep_for_job(root: &Path, job_dir: &Path, settings: &Settings, cancel: &CancelToken) -> KeepReport {
    if settings.menu_agent_command.is_empty() {
        return KeepReport { log: None, note: NoteChange::Leave };
    }
    let kept = match listing(job_dir) {
        Err(reason) => MenuFilesKept::Failed { reason },
        Ok(files) => {
            let (started, limit) = (Instant::now(), Duration::from_secs(MENU_FILES_SECONDS));
            let should_stop = || {
                if cancel.is_cancelled() {
                    Some(Stop::Cancelled)
                } else if started.elapsed() >= limit {
                    Some(Stop::OutOfTime)
                } else {
                    None
                }
            };
            let copied = panic::catch_unwind(AssertUnwindSafe(|| {
                keep_menu_files(root, &files, job_dir, MENU_FILES_MAX_BYTES, MENU_FILES_MAX_FILES, &should_stop)
            }));
            copied.unwrap_or_else(|payload| MenuFilesKept::Failed {
                reason: format!("it panicked: {}", panic_text(&*payload)),
            })
        }
    };
    if kept == MenuFilesKept::AlreadyKept {
        remove_leftover(job_dir);
    }
    report(&kept)
}

/// The job's listing from `<job_dir>/files.json` (KF-11). Err is the reason `files.json: <error>`.
fn listing(job_dir: &Path) -> Result<Vec<DiscFile>, String> {
    let bytes = fs::read(job_dir.join("files.json")).map_err(|error| format!("files.json: {error}"))?;
    let entries: Vec<FilesEntry> = serde_json::from_slice(&bytes).map_err(|error| format!("files.json: {error}"))?;
    entries
        .into_iter()
        .map(|entry| match u64::try_from(entry.size) {
            Ok(size) => Ok(DiscFile { path: entry.path, size }),
            Err(_) => Err(format!("files.json: {} has the negative size {}", entry.path, entry.size)),
        })
        .collect()
}

/// A `menu-files.lazymkv-new` beside a kept folder removed (KF-9). `keep_menu_files` answers `AlreadyKept` before it
/// looks for the leftover, so the job does it; an error is ignored, as the folder is never read.
fn remove_leftover(job_dir: &Path) {
    let leftover = job_dir.join(MENU_FILES_NEW);
    let _ = match fs::symlink_metadata(&leftover) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(&leftover),
        Ok(_) => fs::remove_file(&leftover),
        Err(_) => Ok(()),
    };
}

/// Writes the report's line with `log`, then posts its note change with `post` (KF-13, KF-14): nothing is posted for
/// `Leave`, nor when `cancel` is raised, and the posted edit changes nothing if `cancel` has been raised by the time
/// it is applied. So a recording whose result the owner drops as stale (a cancel, a removed disc) leaves no note
/// change waiting for the job's next step. Both callers use this, so they write and post alike.
pub(crate) fn hand_over(
    report: KeepReport,
    cancel: &CancelToken,
    log: impl FnOnce(&str),
    post: impl FnOnce(RecordEdit),
) {
    if let Some(line) = &report.log {
        log(line);
    }
    if report.note == NoteChange::Leave || cancel.is_cancelled() {
        return;
    }
    let (token, change) = (cancel.clone(), report.note);
    post(Box::new(move |record: &mut JobRecord| {
        if !token.is_cancelled() {
            apply_note(record, change);
        }
    }));
}

/// Applies `change` to the record's `menu_files_not_kept` note, the job's one such note (KF-13), keeping the notes
/// sorted by note. `Leave` changes nothing.
pub(crate) fn apply_note(record: &mut JobRecord, change: NoteChange) {
    let ours = |noted: &Noted| noted.note == Note::MenuFilesNotKept;
    match change {
        NoteChange::Leave => return,
        NoteChange::Remove => record.notes.retain(|noted| !ours(noted)),
        NoteChange::Set(detail) => {
            record.notes.retain(|noted| !ours(noted));
            record.notes.push(Noted { note: Note::MenuFilesNotKept, stream: None, detail });
        }
    }
    record.notes.sort_by_key(|noted| noted.note);
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::job::State;
    use lazymkv_core::review::{Note, Noted};
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_tools::{MENU_FILES_DIR, MENU_FILES_NEW};
    use std::fs;

    const NOT_KEPT: &str = "so agent mode has nothing to read for this job";

    fn record_with(notes: Vec<Noted>) -> JobRecord {
        JobRecord {
            format: "lazymkv job v1".to_string(),
            id: "abc-1".to_string(),
            fingerprint: "F".to_string(),
            disc_id: None,
            drive: "tok0".to_string(),
            created_unix: 1,
            updated_unix: 1,
            state: State::Detected,
            message: None,
            rip_again: false,
            profile: "profile.mmcp.xml".to_string(),
            plan: None,
            titles: Vec::new(),
            filed_unix: None,
            collisions: Vec::new(),
            notes,
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
        }
    }

    fn noted(note: Note, detail: &str) -> Noted {
        Noted { note, stream: None, detail: detail.to_string() }
    }

    fn on() -> Settings {
        Settings { menu_agent_command: vec!["agent".to_string()], ..Settings::default() }
    }

    /// A Java disc under `<scratch>/disc` and its job folder `<scratch>/job` holding the disc's files.json.
    fn java_disc(scratch: &Scratch) -> (std::path::PathBuf, std::path::PathBuf) {
        let files = [
            ("BDMV/BDJO/00000.bdjo", "BDJO0200"),
            ("BDMV/JAR/00000.jar", "PK-jar"),
            ("BDMV/STREAM/00001.m2ts", "stream"),
            ("BDMV/index.bdmv", "INDX0200"),
        ];
        let mut listing = Vec::new();
        for (path, text) in files {
            scratch.write(&format!("disc/{path}"), text);
            listing.push(serde_json::json!({"path": path, "size": text.len()}));
        }
        listing.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
        scratch.write("job/files.json", serde_json::to_vec_pretty(&listing).unwrap());
        (scratch.0.join("disc"), scratch.0.join("job"))
    }

    fn folder_names(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> =
            fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn kept_files_give_the_kept_line_and_take_the_note_away() {
        let kept = MenuFilesKept::Kept { files: 185, bytes: 13_631_488 };
        let expected =
            KeepReport { log: Some("menu files: kept 185 files, 13.0 MiB".to_string()), note: NoteChange::Remove };
        assert_eq!(report(&kept), expected);
    }

    #[test]
    fn an_already_kept_folder_gives_its_line_and_takes_the_note_away() {
        let expected = KeepReport { log: Some("menu files: already kept".to_string()), note: NoteChange::Remove };
        assert_eq!(report(&MenuFilesKept::AlreadyKept), expected);
    }

    #[test]
    fn a_disc_without_a_java_menu_gives_its_line_and_leaves_the_note() {
        let line = "menu files: none kept, the disc has no Java menu";
        let expected = KeepReport { log: Some(line.to_string()), note: NoteChange::Leave };
        assert_eq!(report(&MenuFilesKept::NoJavaMenu), expected);
    }

    #[test]
    fn files_over_the_cap_set_the_note_with_the_sizes_and_the_cap() {
        let sentence = "the disc's menu files are 600.0 MiB in 5 files, over the cap of 512 MiB or 4096 files, so none \
                        was kept and agent mode has nothing to read for this job";
        let kept = MenuFilesKept::OverCap { files: 5, bytes: 600 * 1024 * 1024 };
        let expected = KeepReport { log: Some(sentence.to_string()), note: NoteChange::Set(sentence.to_string()) };
        assert_eq!(report(&kept), expected);
    }

    #[test]
    fn a_failed_copy_sets_the_note_with_its_reason() {
        let sentence = "the disc's menu files could not be kept (BDMV/JAR/00000.jar: denied), so agent mode has \
                        nothing to read for this job";
        let kept = MenuFilesKept::Failed { reason: "BDMV/JAR/00000.jar: denied".to_string() };
        let expected = KeepReport { log: Some(sentence.to_string()), note: NoteChange::Set(sentence.to_string()) };
        assert_eq!(report(&kept), expected);
    }

    #[test]
    fn a_copy_out_of_time_sets_the_note_as_a_failure_of_120_s() {
        let sentence = "the disc's menu files could not be kept (the copy took longer than 120 s), so agent mode has \
                        nothing to read for this job";
        let expected = KeepReport { log: Some(sentence.to_string()), note: NoteChange::Set(sentence.to_string()) };
        assert_eq!(report(&MenuFilesKept::Stopped(Stop::OutOfTime)), expected);
    }

    #[test]
    fn a_cancelled_copy_gives_the_stopped_line_and_leaves_the_note() {
        let stopped = Some("menu files: the copy was stopped".to_string());
        let expected = KeepReport { log: stopped, note: NoteChange::Leave };
        assert_eq!(report(&MenuFilesKept::Stopped(Stop::Cancelled)), expected);
    }

    #[test]
    fn apply_note_sets_the_note_and_keeps_the_notes_sorted() {
        let mut record = record_with(vec![noted(Note::LabelRuleUnavailable, "a"), noted(Note::OldFileKept, "b")]);
        apply_note(&mut record, NoteChange::Set("first".to_string()));
        let mut expected = record_with(vec![noted(Note::LabelRuleUnavailable, "a"), noted(Note::OldFileKept, "b")]);
        expected.notes.push(noted(Note::MenuFilesNotKept, "first"));
        expected.notes.sort_by_key(|noted| noted.note);
        assert_eq!(record.notes, expected.notes);
        assert!(record.notes.windows(2).all(|pair| pair[0].note <= pair[1].note));
    }

    #[test]
    fn apply_note_replaces_the_sentence_of_the_one_note() {
        let notes = vec![noted(Note::MenuFilesNotKept, "old"), noted(Note::LabelRuleUnavailable, "a")];
        let mut record = record_with(notes);
        apply_note(&mut record, NoteChange::Set("new".to_string()));
        let ours: Vec<&Noted> = record.notes.iter().filter(|noted| noted.note == Note::MenuFilesNotKept).collect();
        assert_eq!(ours, vec![&noted(Note::MenuFilesNotKept, "new")]);
        assert_eq!(record.notes.len(), 2);
        assert!(record.notes.windows(2).all(|pair| pair[0].note <= pair[1].note));
    }

    #[test]
    fn apply_note_removes_the_one_note_and_keeps_the_others() {
        let mut others = vec![noted(Note::LabelRuleUnavailable, "a"), noted(Note::OldFileKept, "b")];
        others.sort_by_key(|noted| noted.note);
        let mut record = record_with(vec![others[0].clone(), noted(Note::MenuFilesNotKept, "x"), others[1].clone()]);
        apply_note(&mut record, NoteChange::Remove);
        assert_eq!(record.notes, others);
        apply_note(&mut record, NoteChange::Leave);
        assert_eq!(record.notes, others);
    }

    #[test]
    fn with_an_empty_command_the_job_folder_is_left_as_it_was() {
        let scratch = Scratch::new("menu-keep-off");
        let (disc, job) = java_disc(&scratch);
        let before = fs::read(job.join("files.json")).unwrap();
        let kept = keep_for_job(&disc, &job, &Settings::default(), &CancelToken::default());
        assert_eq!(kept, KeepReport { log: None, note: NoteChange::Leave });
        assert_eq!(folder_names(&job), vec!["files.json".to_string()]);
        assert_eq!(fs::read(job.join("files.json")).unwrap(), before);
    }

    #[test]
    fn with_the_mode_on_a_java_disc_s_files_are_kept() {
        let scratch = Scratch::new("menu-keep-on");
        let (disc, job) = java_disc(&scratch);
        let kept = keep_for_job(&disc, &job, &on(), &CancelToken::default());
        let line = "menu files: kept 2 files, 0.0 MiB";
        assert_eq!(kept, KeepReport { log: Some(line.to_string()), note: NoteChange::Remove });
        assert_eq!(fs::read(job.join(MENU_FILES_DIR).join("BDMV/JAR/00000.jar")).unwrap(), b"PK-jar");
    }

    #[test]
    fn a_cancelled_token_stops_the_copy_and_leaves_no_folder() {
        let scratch = Scratch::new("menu-keep-cancelled");
        let (disc, job) = java_disc(&scratch);
        let cancel = CancelToken::default();
        cancel.cancel();
        let kept = keep_for_job(&disc, &job, &on(), &cancel);
        let stopped = Some("menu files: the copy was stopped".to_string());
        let expected = KeepReport { log: stopped, note: NoteChange::Leave };
        assert_eq!(kept, expected);
        assert!(!job.join(MENU_FILES_DIR).exists());
        assert!(!job.join(MENU_FILES_NEW).exists());
    }

    #[test]
    fn a_files_json_that_is_not_json_fails_naming_files_json() {
        let scratch = Scratch::new("menu-keep-not-json");
        let (disc, job) = java_disc(&scratch);
        scratch.write("job/files.json", "not json");
        let kept = keep_for_job(&disc, &job, &on(), &CancelToken::default());
        let line = kept.log.clone().unwrap();
        assert!(line.starts_with("the disc's menu files could not be kept (files.json: "), "{line}");
        assert!(line.ends_with(NOT_KEPT), "{line}");
        assert_eq!(kept.note, NoteChange::Set(line));
        assert!(!job.join(MENU_FILES_DIR).exists());
    }

    #[test]
    fn a_files_json_with_a_negative_size_fails_naming_files_json() {
        let scratch = Scratch::new("menu-keep-negative");
        let (disc, job) = java_disc(&scratch);
        scratch.write("job/files.json", r#"[{"path": "BDMV/BDJO/00000.bdjo", "size": -1}]"#);
        let kept = keep_for_job(&disc, &job, &on(), &CancelToken::default());
        let line = kept.log.unwrap();
        assert!(line.starts_with("the disc's menu files could not be kept (files.json: "), "{line}");
        assert!(line.contains("BDMV/BDJO/00000.bdjo"), "{line}");
    }

    #[test]
    fn an_already_kept_folder_is_left_and_a_leftover_is_removed() {
        let scratch = Scratch::new("menu-keep-leftover");
        let (disc, job) = java_disc(&scratch);
        scratch.write("job/menu-files/BDMV/JAR/00000.jar", "earlier");
        scratch.write("job/menu-files.lazymkv-new/stale", "stale");
        let kept = keep_for_job(&disc, &job, &on(), &CancelToken::default());
        assert_eq!(kept, KeepReport { log: Some("menu files: already kept".to_string()), note: NoteChange::Remove });
        assert_eq!(fs::read(job.join("menu-files/BDMV/JAR/00000.jar")).unwrap(), b"earlier");
        assert!(!job.join(MENU_FILES_NEW).exists());
    }

    #[test]
    fn hand_over_writes_the_line_then_posts_the_change_unless_cancelled() {
        let lines = std::cell::RefCell::new(Vec::new());
        let posted = std::cell::RefCell::new(Vec::new());
        let set = || KeepReport { log: Some("line".to_string()), note: NoteChange::Set("why".to_string()) };
        let log = |line: &str| lines.borrow_mut().push(line.to_string());
        let post = |edit: RecordEdit| posted.borrow_mut().push(edit);
        let cancel = CancelToken::default();
        hand_over(set(), &cancel, &log, &post);
        assert_eq!(*lines.borrow(), vec!["line".to_string()]);
        let mut record = record_with(Vec::new());
        for edit in posted.borrow_mut().drain(..) {
            edit(&mut record);
        }
        assert_eq!(record.notes, vec![noted(Note::MenuFilesNotKept, "why")]);
        // A Leave posts nothing.
        let leave = KeepReport { log: None, note: NoteChange::Leave };
        hand_over(leave, &cancel, &log, &post);
        assert!(posted.borrow().is_empty());
        assert_eq!(lines.borrow().len(), 1);
        // A cancelled token writes the line and posts nothing.
        cancel.cancel();
        hand_over(set(), &cancel, &log, &post);
        assert_eq!(lines.borrow().len(), 2);
        assert!(posted.borrow().is_empty());
    }

    #[test]
    fn an_edit_posted_before_a_cancel_changes_nothing_when_it_is_applied() {
        let posted = std::cell::RefCell::new(Vec::new());
        let cancel = CancelToken::default();
        let set = KeepReport { log: None, note: NoteChange::Set("why".to_string()) };
        hand_over(set, &cancel, |_| {}, |edit| posted.borrow_mut().push(edit));
        cancel.cancel();
        let mut record = record_with(vec![noted(Note::MenuFilesNotKept, "earlier")]);
        for edit in posted.borrow_mut().drain(..) {
            edit(&mut record);
        }
        assert_eq!(record.notes, vec![noted(Note::MenuFilesNotKept, "earlier")]);
    }
}
