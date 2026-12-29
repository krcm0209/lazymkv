//! The job store: the data folder's persisted files and engine.log (design parts 3.5, 7.3, 7.4).

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use lazymkv_core::folders::FolderHow;
use lazymkv_core::job::{Event, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::new_version::VersionCheck;
use lazymkv_core::pace::Pace;
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::record::{
    check_format, DrivesFile, JobRecord, Transition, DRIVES_FORMAT, FOLDERS_FORMAT, JOB_FORMAT, REMEMBERED_FORMAT,
    SESSION_FORMAT,
};
use lazymkv_core::remembered::Remembered;
use lazymkv_core::settings::{configured_root, own_folder_problems, same_path, Settings, SettingsProblem};
use lazymkv_platform::{append_rotated, write_atomic};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The jobs folder under the data folder.
pub(crate) const JOBS_DIR: &str = "jobs";
/// A job's state, replaced on every transition (design part 7.3). `replay_options` hands it as `--again` (T34-R6).
pub(crate) const STATE_FILE: &str = "state.json";
/// A job's transition log, one line appended per transition (design part 7.3).
pub(crate) const TRANSITIONS_FILE: &str = "transitions.jsonl";
/// The drives' records (design part 7.4).
pub(crate) const DRIVES_FILE: &str = "drives.json";
/// The speeds the engine measured, for the expected times.
const PACE_FILE: &str = "pace.json";
/// When GitHub was asked for a new version, and what the user was told of (the installer's design, part 6.6).
const VERSION_CHECK_FILE: &str = "version-check.json";
/// The library folder of each film and show that has been filed (LF-R12).
pub(crate) const FOLDERS_FILE: &str = "folders.json";
/// The answers that waited for their turn when the engine stopped (WR-R18), and its format.
pub(crate) const KEPT_ANSWERS_FILE: &str = "kept-answers.json";
const KEPT_ANSWERS_FORMAT: &str = "lazymkv kept answers v1";
/// The engine's settings (design parts 3.5, 7.4).
pub(crate) const SETTINGS_FILE: &str = "settings.json";
/// The remembered decisions, one file per fingerprint (design part 7.4).
pub(crate) const REMEMBERED_DIR: &str = "remembered";
/// The season sessions, one file per show and season, `<show>-s<NN>.json` (phase 4 design, part 7.3; T42-R10).
pub(crate) const SESSIONS_DIR: &str = "sessions";
/// The engine's own log (design part 3.5). At `ENGINE_LOG_LIMIT` bytes it becomes `ENGINE_LOG_PREVIOUS`.
const ENGINE_LOG: &str = "engine.log";
const ENGINE_LOG_PREVIOUS: &str = "engine.previous.log";
const ENGINE_LOG_LIMIT: u64 = 10_000_000;
/// A job's own log (design part 7.1). The line that takes it to `JOB_LOG_LIMIT` bytes is followed by `JOB_LOG_FULL`,
/// and nothing more is written.
const JOB_LOG: &str = "job.log";
const JOB_LOG_LIMIT: u64 = 5_000_000;
const JOB_LOG_FULL: &str = "This log has reached its limit of 5 MB. Nothing more is written here.\n";
/// How many times `persist` tries to check and replace a state.json another process holds open, and the pause between
/// two tries (RR1-2): 5 on Windows; elsewhere no other process's handle stops a read or a rename, so one try.
const REPLACE_TRIES: u32 = if cfg!(windows) { 5 } else { 1 };
const REPLACE_PAUSE: Duration = Duration::from_millis(100);
/// How many engine.log lines the console mirror's queue holds before it drops the console copy (review round 1 of pull
/// request 3, V5). Def: PR #14 review round 1 (V5). Use: owner.rs.
pub(crate) const CONSOLE_QUEUE: usize = 1024;
/// How long `EngineHandle::stop` waits for the console mirror's queue to empty (review round 1 of pull request 3, V5).
/// Def: PR #14 review round 1 (V5). Use: owner.rs.
pub(crate) const CONSOLE_DRAIN: Duration = Duration::from_secs(1);
/// How often `MirrorDrain::drain` looks at the mirror.
const DRAIN_POLL: Duration = Duration::from_millis(20);

/// What `Store::persist` wrote (design part 7.3; review round 1, V1, RR1-3). Def: PR #6 review (V1). Use: owner.rs.
#[derive(Debug)]
pub(crate) enum Persisted {
    /// state.json was replaced and the transitions line appended and flushed.
    Whole,
    /// state.json was replaced, but the transitions line could not be appended or flushed. The transition counts as
    /// persisted: design part 7.3's crash "loses at most one log line, never a state" (RR1-3).
    LogLineLost(io::Error),
}

/// A fault a test makes `Store::persist` meet (review round 1, V1). Def: PR #6 review (V1). Use: testkit.
#[cfg(any(test, feature = "testkit"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PersistFault {
    /// `persist` writes nothing and fails with `PermissionDenied`, "refused by the test".
    Refuse,
    /// `persist` replaces state.json and appends no transitions line, as a failed append would: `LogLineLost` with
    /// "lost by the test".
    LoseLogLine,
}

/// Which persists meet a fault, asked with the record and transition before each `persist` (review round 1, V1).
/// Def: PR #6 review (V1). Use: testkit, owner.rs.
#[cfg(any(test, feature = "testkit"))]
pub(crate) type PersistFaults = Arc<dyn Fn(&JobRecord, &Transition) -> Option<PersistFault> + Send + Sync>;

/// A job `Store::load_jobs` could not load. Def: LF-T8. Use: owner.rs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RefusedJob {
    /// The job folder's name, which is the job's ID; None when the jobs folder itself could not be read.
    pub id: Option<String>,
    /// "<path>: <reason>".
    pub reason: String,
}

/// `<data>/folders.json`: at most one entry for each kind and TMDb ID (LF-R12). Def: LF-T3.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct FoldersFile {
    /// `FOLDERS_FORMAT`.
    pub(crate) format: String,
    pub(crate) folders: Vec<StoredFolder>,
}

/// The library folder that a film or show was filed in, which its next disc goes into as well (LF-R12). Def: LF-T3.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct StoredFolder {
    pub(crate) kind: TmdbKind,
    pub(crate) tmdb_id: i64,
    /// TMDb's title of the work, for the list of the entries and for `FoundFolder::used_for`.
    pub(crate) title: String,
    /// The library root that the folder is in. Under any other root the entry says nothing.
    pub(crate) root: String,
    /// None is the namer's own folder, by the answer `new`.
    pub(crate) folder: Option<String>,
    /// `Id` or `Answer`.
    pub(crate) how: FolderHow,
    /// The ID of the job that wrote the entry.
    pub(crate) job: String,
    pub(crate) time_unix: u64,
}

impl StoredFolder {
    /// The film or show it is for.
    pub(crate) fn work(&self) -> TmdbIdentity {
        TmdbIdentity { kind: self.kind, id: self.tmdb_id }
    }

    /// Its ID for the user, `movie-<TMDb ID>` or `tv-<TMDb ID>` (LF-R14).
    pub(crate) fn id(&self) -> String {
        format!("{}-{}", self.kind.as_str(), self.tmdb_id)
    }

    /// Whether it is for the library root that `settings` give its kind. An entry for another says nothing (LF-R12).
    pub(crate) fn counts(&self, settings: &Settings) -> bool {
        let root = match self.kind {
            TmdbKind::Movie => &settings.movies_root,
            TmdbKind::Tv => &settings.tv_root,
        };
        configured_root(root.as_deref()).is_some_and(|root| same_path(root, &self.root))
    }
}

/// An answer to a job that waited for its turn when the engine stopped, or the return of a job that waited for
/// something else (WR-R18). Def and use: the installer's watcher, task 5.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct KeptAnswer {
    /// The job's ID, as the file has it: nothing says that there is such a job.
    pub job: String,
    /// The job's `updated_unix` when the file was written: a job with another one has gone on since (WR-R19).
    pub updated_unix: u64,
    /// What the job is given when its turn comes.
    pub event: Event,
}

/// `<data>/kept-answers.json`. Def: the installer's watcher, task 5.
#[derive(Serialize, Deserialize)]
struct KeptAnswersFile {
    /// `KEPT_ANSWERS_FORMAT`.
    format: String,
    /// In the order in which they are given.
    answers: Vec<KeptAnswer>,
}

/// What `Store::sessions` read (phase 4 design, part 7.3; T42-R11). Def: phase 4 pull request 2, Task 7.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct StoredSessions {
    /// The sessions that read, sorted by show and season.
    pub sessions: Vec<SeasonSession>,
    /// Each file that did not read, sorted by name: its ID (the file name without `.json`) and the error.
    pub unreadable: Vec<(String, String)>,
}

/// The data folder's persisted files (design parts 3.5, 7.3, 7.4): `<data>/jobs/<id>/state.json` and
/// `transitions.jsonl`, `<data>/drives.json`, `<data>/folders.json`, `<data>/remembered/<fingerprint>.json`,
/// `<data>/settings.json`, `<data>/sessions/<show>-s<NN>.json` (phase 4), `<data>/kept-answers.json` and
/// `<data>/engine.log`. It is the one writer of each path, as `write_atomic` assumes: its writes take one lock, so two
/// threads never write one file at once. It holds no record in memory. Def: T21. Use: T22 to T26.
pub(crate) struct Store {
    /// The data folder.
    data: PathBuf,
    /// lazymkv's own folders, in which no folder of the settings may lie and which none may hold; none without
    /// `with_own`.
    own: Vec<String>,
    /// The Unix seconds of engine.log lines.
    now: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// The ConsoleMirror `start_until` puts over `EngineConfig.console` (standard error in a console run, the harness's
    /// buffer in tests), so the lock is held only while a line is queued, never across a write to the console (review
    /// round 1 of pull request 3, V5). Its lock also keeps engine.log's lines whole and in order.
    console: Mutex<Option<Box<dyn Write + Send>>>,
    /// Held across every write of a persisted file (design part 7.4), so the store is the one writer per path.
    writing: Mutex<()>,
    /// The faults a test makes `persist` meet (review round 1, V1); None unless the testkit set them.
    #[cfg(any(test, feature = "testkit"))]
    faults: Option<PersistFaults>,
}

impl Store {
    /// The store over `data` (design part 3.5). `now` gives the Unix seconds of engine.log lines. `console` is
    /// the engine's ConsoleMirror, or None. Touches no file. Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn new(
        data: PathBuf,
        now: Arc<dyn Fn() -> u64 + Send + Sync>,
        console: Option<Box<dyn Write + Send>>,
    ) -> Store {
        Store {
            data,
            own: Vec::new(),
            now,
            console: Mutex::new(console),
            writing: Mutex::new(()),
            #[cfg(any(test, feature = "testkit"))]
            faults: None,
        }
    }

    /// The store with lazymkv's `own` folders, to which `settings_file` holds the settings' folders (SP-R1). Def: the
    /// installer's small protections. Use: owner.rs (`start_until`).
    pub(crate) fn with_own(mut self, own: &[PathBuf]) -> Store {
        self.own = own.iter().map(|folder| folder.display().to_string()).collect();
        self
    }

    /// lazymkv's own folders, as `with_own` had them. Def: the installer's small protections. Use: owner.rs.
    pub(crate) fn own(&self) -> &[String] {
        &self.own
    }

    /// The store with `faults`, which `persist` asks before each write (review round 1, V1). Def: PR #6 review (V1).
    /// Use: owner.rs (`start_until`), for the testkit.
    #[cfg(any(test, feature = "testkit"))]
    pub(crate) fn with_faults(mut self, faults: PersistFaults) -> Store {
        self.faults = Some(faults);
        self
    }

    /// `<data>/jobs/<id>` (design part 7.3). Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn job_dir(&self, id: &str) -> PathBuf {
        self.data.join(JOBS_DIR).join(id)
    }

    /// Makes `<data>/jobs/<id>/` and writes the settings the job starts with and keeps there as `settings.json`
    /// (design part 7.1, ENG-19): `write_atomic` of `to_vec_pretty` plus "\n". Returns the folder. Def: T22. Use: T22.
    pub(crate) fn create_job(&self, id: &str, settings: &Settings) -> io::Result<PathBuf> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = self.job_dir(id);
        fs::create_dir_all(&dir)?;
        write_atomic(&dir.join(SETTINGS_FILE), &pretty(settings)?)?;
        Ok(dir)
    }

    /// Replaces the settings `create_job` wrote, for the one change a job's settings ever take (spec 4.5): the library
    /// folder it was made without. Err is `<path>: <reason>`.
    pub(crate) fn write_job_settings(&self, id: &str, settings: &Settings) -> Result<(), String> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = self.job_dir(id).join(SETTINGS_FILE);
        pretty(settings).and_then(|text| write_atomic(&path, &text)).map_err(|error| at(&path, error))
    }

    /// Appends "<line>\n" to `<data>/jobs/<id>/job.log` (design part 7.1: the engine's own lines about the job).
    /// Errors are ignored, as engine.log's are. The log ends at its limit of 5 MB: the line that reaches it is written
    /// whole with `JOB_LOG_FULL` after it, in one write (SP-R9). Def: T22. Use: T22 to T26.
    pub(crate) fn job_log(&self, id: &str, line: &str) {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = self.job_dir(id);
        let _ = fs::create_dir_all(&dir);
        let path = dir.join(JOB_LOG);
        // A file that is not there, or whose size cannot be read, counts as empty.
        let size = fs::metadata(&path).map_or(0, |found| found.len());
        if size >= JOB_LOG_LIMIT {
            return;
        }
        let mut text = format!("{line}\n");
        if size + text.len() as u64 >= JOB_LOG_LIMIT {
            text.push_str(JOB_LOG_FULL);
        }
        if let Ok(mut file) = OpenOptions::new().append(true).create(true).open(path) {
            let _ = file.write_all(text.as_bytes());
        }
    }

    /// Every `<data>/jobs/*/state.json` in folder-name order (design parts 7.3, 7.4). Each is read as a Value, passed
    /// through `check_format(JOB_FORMAT)` and then into JobRecord. An Err holds the folder's name and "<state.json
    /// path>: <reason>". A folder with no state.json is skipped, and an absent jobs folder gives none. Each record
    /// holds `titles` by key and `notes` by note, the order state.json's writer uses (RP23), so a loaded record equals
    /// the one its own state.json reads back as after the next `persist`. Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn load_jobs(&self) -> Vec<Result<JobRecord, RefusedJob>> {
        let jobs = self.data.join(JOBS_DIR);
        let entries = match fs::read_dir(&jobs) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
            Err(error) => return vec![Err(RefusedJob { id: None, reason: at(&jobs, error) })],
        };
        let mut folders: Vec<PathBuf> =
            entries.filter_map(|entry| entry.ok()).map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
        folders.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        folders
            .into_iter()
            .filter_map(|folder| {
                let path = folder.join(STATE_FILE);
                let refused = |reason: String| {
                    RefusedJob { id: folder.file_name().map(|name| name.to_string_lossy().into_owned()), reason }
                };
                match read_checked::<JobRecord>(&path, JOB_FORMAT) {
                    Ok(None) => None,
                    Ok(Some((record, _))) => {
                        Some(in_written_order(&record).map_err(|error| refused(at(&path, error))))
                    }
                    Err(error) => Some(Err(refused(error))),
                }
            })
            .collect()
    }

    /// Persists one transition in design part 7.3's order: `state.json` is replaced with `write_atomic`
    /// (`to_vec_pretty` plus "\n"), then `to_string(transition)` plus "\n" is appended to transitions.jsonl and
    /// `sync_data` flushes it, all before the transition's actions run. It refuses (`ErrorKind::InvalidData`, the
    /// path and the check_format text) when an existing state.json fails `check_format(JOB_FORMAT)` or is not JSON,
    /// and then writes nothing (design part 7.4). RP-8: when transitions.jsonl does not end in "\n", a crash tore its
    /// last line, and the append writes that "\n" first. Amended at review round 1 (V1): on Windows the format check's
    /// read and the replace of state.json are tried again while another process holds the file (`replace_state`,
    /// RR1-2), and an append or flush that fails after the replace gives `Persisted::LogLineLost`, not an error,
    /// because state.json already holds the new state (RR1-3); the append is never tried again, so a line is never
    /// written twice. Every error, the lost line's included, names its file in the store's `<path>: <reason>` form,
    /// keeping its `ErrorKind` (the final review of review round 1, C3). Under the testkit it first asks the faults
    /// `with_faults` set, whose errors name no file. Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn persist(&self, record: &JobRecord, transition: &Transition) -> io::Result<Persisted> {
        #[cfg(any(test, feature = "testkit"))]
        let lose_line = match self.faults.as_ref().and_then(|faults| faults(record, transition)) {
            Some(PersistFault::Refuse) => {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused by the test"));
            }
            Some(PersistFault::LoseLogLine) => true,
            None => false,
        };
        #[cfg(not(any(test, feature = "testkit")))]
        let lose_line = false;
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = self.job_dir(&record.id);
        let state = dir.join(STATE_FILE);
        let bytes = pretty(record).map_err(|error| located(&state, error))?;
        replace_state(&state, &bytes)?;
        if lose_line {
            return Ok(Persisted::LogLineLost(io::Error::other("lost by the test")));
        }
        let transitions = dir.join(TRANSITIONS_FILE);
        match append_line(&transitions, transition) {
            Ok(()) => Ok(Persisted::Whole),
            Err(error) => Ok(Persisted::LogLineLost(located(&transitions, error))),
        }
    }

    /// state.json replaced with no transition line (design parts 7.3, 7.4; call 10): the same check, write and retry as
    /// `persist`'s first half, for the copy's end, which changes `tuning_copy` or adds the note outside the reducer.
    /// Def: T5-19. Use: T5-19.
    pub(crate) fn write_record(&self, record: &JobRecord) -> io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let state = self.job_dir(&record.id).join(STATE_FILE);
        replace_state(&state, &pretty(record).map_err(|error| located(&state, error))?)
    }

    /// The job's state in state.json and the lines of its transitions.jsonl, read under the `writing` lock, so a job
    /// that moves on meanwhile cannot leave the two apart. A last line without its newline, which a crash tore, is
    /// dropped. None when either file cannot be read or a line does not parse. Def: LF-T8. Use: score.rs.
    pub(crate) fn history(&self, id: &str) -> Option<(State, Vec<Transition>)> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = self.job_dir(id);
        let (record, _) = read_checked::<JobRecord>(&dir.join(STATE_FILE), JOB_FORMAT).ok()??;
        let bytes = fs::read(dir.join(TRANSITIONS_FILE)).ok()?;
        let lines = bytes
            .split_inclusive(|&byte| byte == b'\n')
            .filter(|line| line.ends_with(b"\n"))
            .map(|line| serde_json::from_slice(line).ok())
            .collect::<Option<Vec<Transition>>>()?;
        Some((record.state, lines))
    }

    /// `<data>/drives.json` through `check_format(DRIVES_FORMAT)` (design part 7.4). An Err is "<path>: <reason>". An
    /// absent file gives the empty record with DRIVES_FORMAT. Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn drives(&self) -> Result<DrivesFile, String> {
        match read_checked(&self.data.join(DRIVES_FILE), DRIVES_FORMAT)? {
            Some((drives, _)) => Ok(drives),
            None => {
                let format = DRIVES_FORMAT.to_string();
                Ok(DrivesFile { format, drives: BTreeMap::new(), drive_incapable: vec![], told_questions: None })
            }
        }
    }

    /// Replaces `<data>/drives.json` (design part 7.4). It refuses as `persist` does when the existing file fails the
    /// check; otherwise `write_atomic` of `to_vec_pretty` plus "\n". Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn write_drives(&self, drives: &DrivesFile) -> io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = self.data.join(DRIVES_FILE);
        refuse_foreign(&path, DRIVES_FORMAT)?;
        fs::create_dir_all(&self.data)?;
        write_atomic(&path, &pretty(drives)?)
    }

    /// `<data>/pace.json`. An Err is "<path>: <reason>". An absent file is an empty one.
    pub(crate) fn pace(&self) -> Result<Pace, String> {
        let path = self.data.join(PACE_FILE);
        match read_existing(&path) {
            Ok(Some(bytes)) => Pace::read(&bytes).map_err(|error| at(&path, error)),
            Ok(None) => Ok(Pace::default()),
            Err(error) => Err(at(&path, error)),
        }
    }

    /// Replaces `<data>/pace.json`, whatever it held: the speeds are only a help, so a file that does not read, or one
    /// of a later version, is not kept.
    pub(crate) fn write_pace(&self, pace: &Pace) -> io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        fs::create_dir_all(&self.data)?;
        write_atomic(&self.data.join(PACE_FILE), &pretty(pace)?)
    }

    /// `<data>/version-check.json`. An Err is "<path>: <reason>". An absent file is that of an engine that never asked.
    pub(crate) fn version_check(&self) -> Result<VersionCheck, String> {
        let path = self.data.join(VERSION_CHECK_FILE);
        match read_existing(&path) {
            Ok(Some(bytes)) => VersionCheck::read(&bytes).map_err(|error| at(&path, error)),
            Ok(None) => Ok(VersionCheck::default()),
            Err(error) => Err(at(&path, error)),
        }
    }

    /// Replaces `<data>/version-check.json`, whatever it held, as `write_pace` does its file (VN-R5).
    pub(crate) fn write_version_check(&self, check: &VersionCheck) -> io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        fs::create_dir_all(&self.data)?;
        write_atomic(&self.data.join(VERSION_CHECK_FILE), &pretty(check)?)
    }

    /// `<data>/folders.json` through `check_format(FOLDERS_FORMAT)` (LF-R12). An Err is "<path>: <reason>". An absent
    /// file has no entry. Def: LF-T3.
    pub(crate) fn folders(&self) -> Result<FoldersFile, String> {
        let read = read_checked(&self.data.join(FOLDERS_FILE), FOLDERS_FORMAT)?;
        let absent = || FoldersFile { format: FOLDERS_FORMAT.to_string(), folders: Vec::new() };
        Ok(read.map_or_else(absent, |(folders, _)| folders))
    }

    /// Replaces `<data>/folders.json` with its entries after `change`, read and written under one lock, so that no
    /// other job's entry is lost. A change that leaves every entry as it was writes nothing. A file that `folders` does
    /// not read is `ErrorKind::InvalidData` and stays as it is. Each error names the file. Def: LF-T3.
    pub(crate) fn update_folders(&self, change: impl FnOnce(&mut Vec<StoredFolder>)) -> io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut file = self.folders().map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let before = file.folders.clone();
        change(&mut file.folders);
        if file.folders == before {
            return Ok(());
        }
        let path = self.data.join(FOLDERS_FILE);
        let written = fs::create_dir_all(&self.data).and_then(|()| write_atomic(&path, &pretty(&file)?));
        written.map_err(|error| located(&path, error))
    }

    /// Replaces `<data>/kept-answers.json` with `answers`, or deletes it when there are none. Each error names the
    /// file. Def and use: the installer's watcher, task 5.
    pub(crate) fn keep_answers(&self, answers: &[KeptAnswer]) -> io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = self.data.join(KEPT_ANSWERS_FILE);
        if answers.is_empty() {
            return match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(located(&path, error)),
                _ => Ok(()),
            };
        }
        let file = KeptAnswersFile { format: KEPT_ANSWERS_FORMAT.to_string(), answers: answers.to_vec() };
        let written = fs::create_dir_all(&self.data).and_then(|()| write_atomic(&path, &pretty(&file)?));
        written.map_err(|error| located(&path, error))
    }

    /// The answers in `<data>/kept-answers.json`, which is deleted first, so none is ever given twice (WR-R19): an
    /// engine that ends, or whose start fails, before a job has taken its answer has lost it. No file gives none. An
    /// Err is "<path>: <reason>": a file that cannot be read or deleted stays and gives nothing, and one that is
    /// damaged or has another format is gone too. Def and use: the installer's watcher, task 5.
    pub(crate) fn take_kept_answers(&self) -> Result<Vec<KeptAnswer>, String> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = self.data.join(KEPT_ANSWERS_FILE);
        let Some(bytes) = read_existing(&path).map_err(|error| at(&path, error))? else {
            return Ok(Vec::new());
        };
        fs::remove_file(&path).map_err(|error| at(&path, error))?;
        decoded::<KeptAnswersFile>(&path, &bytes, KEPT_ANSWERS_FORMAT).map(|file| file.answers)
    }

    /// `<data>/remembered/<fingerprint>.json` through `remembered_file` (design part 7.4), with the file's bytes for
    /// remembered.json, refused when it remembers another disc. An Err is "<path>: <reason>". Absent gives Ok(None).
    /// Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn remembered(&self, fingerprint: &str) -> Result<Option<(Remembered, Vec<u8>)>, String> {
        let path = self.data.join(REMEMBERED_DIR).join(format!("{fingerprint}.json"));
        remembered_file(&path, fingerprint)
    }

    /// Replaces `<data>/remembered/<fingerprint>.json` (phase 3 design, part 6.6; design part 7.4) with `remembered`,
    /// the path `remembered` reads: the folder made, then `write_atomic` of `to_vec_pretty` plus "\n", with the key
    /// `format` ("lazymkv remembered v1") first. An existing file for the fingerprint is replaced when it passes the
    /// check `remembered` reads with. Otherwise, as in `write_drives`, `refuse_foreign`'s check refuses it with
    /// `ErrorKind::InvalidData` and nothing is written (design part 7.4; T33-R12). Every error names the folder or
    /// file, `<path>: <reason>`, with its `ErrorKind` kept. Def: P3-T12. Use: `Step::file`.
    pub(crate) fn write_remembered(&self, remembered: &Remembered) -> io::Result<()> {
        /// `Remembered` with its format key, which the type itself does not hold.
        #[derive(Serialize)]
        struct Written<'a> {
            format: &'static str,
            #[serde(flatten)]
            remembered: &'a Remembered,
        }
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = self.data.join(REMEMBERED_DIR);
        let path = dir.join(format!("{}.json", remembered.fingerprint));
        let named = |error: io::Error| located(&path, error);
        fs::create_dir_all(&dir).map_err(|error| located(&dir, error))?;
        // `refuse_foreign` in two parts, so a read error is named too (a refusal names the file itself).
        if let Some(bytes) = read_existing(&path).map_err(named)? {
            check_bytes(&path, &bytes, REMEMBERED_FORMAT)?;
        }
        let bytes = pretty(&Written { format: REMEMBERED_FORMAT, remembered }).map_err(named)?;
        write_atomic(&path, &bytes).map_err(named)
    }

    /// Every `<data>/sessions/*.json` (phase 4 design, part 7.3; T42-R11), each read with `session_file`: the sessions
    /// that read, sorted by show and season, and each file that did not, as its ID and the error. A file whose name is
    /// not `<show>-s<NN>.json`, or whose content names another show or season, is one that did not read. Another file,
    /// such as `write_atomic`'s temporary file, is not looked at. An absent folder gives both lists empty; a folder
    /// that cannot be listed gives the one entry `*` with `<path>: <error>`. A session is advice only (Z4-2), so
    /// nothing here is an Err. Def: phase 4 pull request 2, Task 7. Use: `Step::plan`.
    pub(crate) fn sessions(&self) -> StoredSessions {
        let dir = self.data.join(SESSIONS_DIR);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return StoredSessions::default(),
            Err(error) => {
                return StoredSessions { sessions: Vec::new(), unreadable: vec![("*".to_string(), at(&dir, error))] };
            }
        };
        // `.json` in any case: on Windows and macOS `<id>.JSON` is the file a session's `<id>.json` would write over.
        let is_json = |name: &String| {
            name.len() > 5 && name.get(name.len() - 5..).is_some_and(|end| end.eq_ignore_ascii_case(".json"))
        };
        let mut names: Vec<String> = entries
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(is_json)
            .collect();
        names.sort();
        let mut read = StoredSessions::default();
        for name in names {
            match session_file(&dir.join(&name), &name) {
                Ok(session) => read.sessions.push(session),
                Err(error) => read.unreadable.push((name[..name.len() - 5].to_string(), error)),
            }
        }
        read.sessions.sort_by_key(|session| (session.show_id, session.season));
        read
    }

    /// Show IDs by the modified time of their newest session file, newest first; ties by file name (T43-R10). Only a
    /// file named as a session's ID (`session_id_shaped`) counts, whatever it holds: the time it was written last is
    /// the question. A file whose time cannot be read is left out, and an absent folder or one that cannot be listed
    /// gives an empty list. A session is advice only (Z4-2), so nothing here is an Err. Def: phase 4 pull request 3,
    /// Task 7. Use: `Owner::review`, `Owner::approval`.
    pub(crate) fn session_order(&self) -> Vec<i64> {
        let Ok(entries) = fs::read_dir(self.data.join(SESSIONS_DIR)) else {
            return Vec::new();
        };
        let mut newest: BTreeMap<i64, (SystemTime, String)> = BTreeMap::new();
        for entry in entries.filter_map(|entry| entry.ok()) {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let Some(id) = name.strip_suffix(".json").filter(|id| session_id_shaped(id)) else { continue };
            let Some(show) = id.split_once("-s").and_then(|(show, _)| show.parse::<i64>().ok()) else { continue };
            let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else { continue };
            let later = |(time, file): &(SystemTime, String)| modified > *time || (modified == *time && name < *file);
            if newest.get(&show).is_none_or(later) {
                newest.insert(show, (modified, name));
            }
        }
        let mut order: Vec<(i64, SystemTime, String)> =
            newest.into_iter().map(|(show, (time, name))| (show, time, name)).collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
        order.into_iter().map(|(show, _, _)| show).collect()
    }

    /// Changes the stored sessions (phase 4 design, part 7.3; T42-R10, T42-R11). Under the `writing` lock it reads
    /// them as `sessions` does and gives `change` the ones that read. Each session of its answer that is new or differs
    /// is written as `write_remembered` writes (the key `format`, "lazymkv session v1", first, `write_atomic`), and the
    /// file of each session that read and that the answer left out is deleted. The Ok is the answer, sorted by show and
    /// season. It is all or nothing for a file that did not read: when the answer would write over one, the Err names
    /// it and nothing is written or deleted. Otherwise the Err is the first write or delete that failed,
    /// `<path>: <error>`, after the ones before it were made. `change` runs under the `writing` lock, so it must not
    /// call the store. Def: phase 4 pull request 2, Task 7. Use: `Owner::change_sessions`.
    pub(crate) fn update_sessions(
        &self,
        change: &dyn Fn(&[SeasonSession]) -> Vec<SeasonSession>,
    ) -> Result<Vec<SeasonSession>, String> {
        /// A session with its format key, which the type itself does not hold.
        #[derive(Serialize)]
        struct Written<'a> {
            format: &'static str,
            #[serde(flatten)]
            session: &'a SeasonSession,
        }
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = self.data.join(SESSIONS_DIR);
        let stored = self.sessions();
        if let Some((_, error)) = stored.unreadable.iter().find(|(id, _)| id == "*") {
            return Err(error.clone());
        }
        let mut after = change(&stored.sessions);
        after.sort_by_key(|session| (session.show_id, session.season));
        // ASCII case ignored: on Windows and macOS `900201-S01.json` is the file `900201-s01.json`.
        let unreadable = |session: &SeasonSession| {
            stored.unreadable.iter().find(|(id, _)| format!("{id}.json").eq_ignore_ascii_case(&session.file_name()))
        };
        if let Some((id, error)) = after.iter().find_map(unreadable) {
            let path = dir.join(format!("{id}.json"));
            return Err(at(&path, format!("the file is not read, so it is not written over: {error}")));
        }
        // A change that writes nothing, such as a film job's at the gate, leaves no empty folder behind.
        if after.iter().any(|session| !stored.sessions.contains(session)) {
            fs::create_dir_all(&dir).map_err(|error| at(&dir, error))?;
        }
        for session in &after {
            if stored.sessions.contains(session) {
                continue;
            }
            let path = dir.join(session.file_name());
            let bytes = pretty(&Written { format: SESSION_FORMAT, session }).map_err(|error| at(&path, error))?;
            write_atomic(&path, &bytes).map_err(|error| at(&path, error))?;
        }
        let same_file = |a: &SeasonSession, b: &SeasonSession| a.file_name() == b.file_name();
        for left_out in stored.sessions.iter().filter(|old| !after.iter().any(|new| same_file(old, new))) {
            let path = dir.join(left_out.file_name());
            match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(at(&path, error)),
                _ => {}
            }
        }
        Ok(after)
    }

    /// Deletes `<data>/sessions/<id>.json` whether it reads or not (phase 4 design, part 7.3; T42-R13). `id` must be
    /// `<digits>-s<two or more digits>`, each number in its type's range (`session_id_shaped`), so no path is built
    /// from other text: false when it is not, or when no such file is there. Def: phase 4 pull request 2, Task 7.
    /// Use: `Owner::session_action`.
    pub(crate) fn forget_session(&self, id: &str) -> Result<bool, String> {
        if !session_id_shaped(id) {
            return Ok(false);
        }
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let path = self.data.join(SESSIONS_DIR).join(format!("{id}.json"));
        match fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(at(&path, error)),
        }
    }

    /// `<data>/settings.json` through `Settings::from_json` (design parts 3.5, 7.4). Absent gives
    /// `Settings::default()` with its problems. An unreadable file gives `Settings::default()` and one problem
    /// { key: "settings.json", problem: "<path>: <error>" } (Task 21's ruling), which is `settings_file`'s Err. In
    /// every case they are an installation's, through `Settings::for_installation` (KP3-R1): with the group `keep`,
    /// whose questions are all open where the file has none. Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn settings(&self) -> (Settings, Vec<SettingsProblem>) {
        self.settings_file().unwrap_or_else(|problem| (Settings::default().for_installation(), vec![problem]))
    }

    /// `<data>/settings.json` as the file says (review round 1, V13): Ok with the file's settings and their problems,
    /// `validate()`'s and then those of a folder in one of lazymkv's own or around one (`own_folder_problems`), or with
    /// `Settings::default()` and its problems when the file is absent; Err with the one problem { key: "settings.json",
    /// problem: "<path>: <error>" } when it cannot be read: not JSON, an unknown or ill-typed key, not UTF-8, a
    /// byte-order mark, or a read error other than NotFound. `settings_set` never merges into the stand-in defaults of
    /// an unreadable file (design part 7.4: reported, never overwritten). What it gives has been through
    /// `Settings::for_installation` (KP3-R1). Def: PR #6 review (V13). Use: owner.rs (`settings_set`, `route`).
    pub(crate) fn settings_file(&self) -> Result<(Settings, Vec<SettingsProblem>), SettingsProblem> {
        let path = self.data.join(SETTINGS_FILE);
        let unreadable = |error: String| SettingsProblem { key: SETTINGS_FILE.to_string(), problem: at(&path, error) };
        let (settings, mut problems) = match fs::read_to_string(&path) {
            Ok(text) => Settings::from_json(&text).map_err(unreadable)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let settings = Settings::default();
                let problems = settings.validate();
                (settings, problems)
            }
            Err(error) => return Err(unreadable(error.to_string())),
        };
        problems.extend(own_folder_problems(&settings, &self.own));
        Ok((settings.for_installation(), problems))
    }

    /// Replaces `<data>/settings.json` (design part 7.4): `write_atomic` of `to_vec_pretty(settings)` plus "\n", with
    /// no `format` key, because `Settings` refuses an unknown key. Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn write_settings(&self, settings: &Settings) -> io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        fs::create_dir_all(&self.data)?;
        write_atomic(&self.data.join(SETTINGS_FILE), &pretty(settings)?)
    }

    /// Appends "<now> <line>\n" to engine.log (design part 3.5), and writes the same text to `console` when one is
    /// set. Errors are ignored. An engine.log of 10 MB or more becomes engine.previous.log before the line is added.
    /// Def: T21. Use: T22, T23, T25, T26.
    pub(crate) fn log(&self, line: &str) {
        let text = format!("{} {line}\n", (self.now)());
        let mut console = self.console.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = fs::create_dir_all(&self.data);
        let (file, previous) = (self.data.join(ENGINE_LOG), self.data.join(ENGINE_LOG_PREVIOUS));
        let _ = append_rotated(&file, &previous, ENGINE_LOG_LIMIT, text.as_bytes());
        if let Some(console) = console.as_mut() {
            let _ = console.write_all(text.as_bytes());
            let _ = console.flush();
        }
    }
}

/// From here on, a panic on any thread of this process also adds a line to the engine.log in `data`, after the hook
/// that was there before has run (WR-R9). The line says where in the source it was, so that a report says something of
/// the cause: the file without its folder, which can name the user of the PC that built the program, and not the
/// panic's own text, which can hold a path. A panic that is caught gives the line too. It does not go through
/// `Store::log`, whose lock the thread that panics may hold. The hook is the whole process's, so only an engine that a
/// watcher started sets it. Def: the installer's watcher, task 2. Use: `native::run_with`.
#[cfg(any(windows, test))]
pub(crate) fn log_failed_parts(data: &Path) {
    let (file, previous) = (data.join(ENGINE_LOG), data.join(ENGINE_LOG_PREVIOUS));
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        before(panic);
        let now = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let place = panic.location().map_or(String::new(), |place| {
            let source = place.file().rsplit(['/', '\\']).next().unwrap_or_default();
            format!(" at {source}:{}", place.line())
        });
        let line = format!("{now} a part of lazymkv failed{place}\n");
        let _ = append_rotated(&file, &previous, ENGINE_LOG_LIMIT, line.as_bytes());
    }));
}

/// The writing end of a console mirror (`console_mirror`): it queues each write for the mirror thread and never
/// blocks (review round 1 of pull request 3, V5). Def: PR #14 review round 1 (V5). Use: owner.rs.
pub(crate) struct ConsoleMirror {
    /// The mirror thread's bounded queue.
    queue: SyncSender<Vec<u8>>,
    /// The writes queued and not yet written, and a notice while it is written.
    pending: Arc<AtomicUsize>,
    /// The writes a full queue dropped since the last notice.
    dropped: Arc<AtomicUsize>,
}

/// What waits for a console mirror's queue to empty (`console_mirror`; review round 1 of pull request 3, V5).
/// Def: PR #14 review round 1 (V5). Use: owner.rs.
pub(crate) struct MirrorDrain {
    /// `ConsoleMirror::pending`.
    pending: Arc<AtomicUsize>,
    /// The mirror thread.
    thread: JoinHandle<()>,
}

/// A console mirror over `writer` (review round 1 of pull request 3, V5): a thread named `console-mirror` owns
/// `writer` and writes, then flushes, each buffer the ConsoleMirror queued, ignoring errors, from a queue of
/// `capacity` buffers. A write the full queue cannot take is dropped from the console only, and counted; once the queue
/// is empty the thread first writes one notice of how many it dropped. A console that takes no output, as a conhost
/// selection, mark, scroll-thumb hold or Pause makes it, so blocks only this thread, never a writer. The thread ends
/// once every ConsoleMirror is gone. Def: PR #14 review round 1 (V5). Use: owner.rs.
pub(crate) fn console_mirror(writer: Box<dyn Write + Send>, capacity: usize) -> (ConsoleMirror, MirrorDrain) {
    let (queue, lines) = sync_channel::<Vec<u8>>(capacity);
    let pending = Arc::new(AtomicUsize::new(0));
    let dropped = Arc::new(AtomicUsize::new(0));
    let thread = {
        let (pending, dropped) = (Arc::clone(&pending), Arc::clone(&dropped));
        thread::Builder::new()
            .name("console-mirror".to_string())
            .spawn(move || run_mirror(writer, &lines, &pending, &dropped))
            .expect("the console mirror thread starts")
    };
    (ConsoleMirror { queue, pending: Arc::clone(&pending), dropped }, MirrorDrain { pending, thread })
}

/// The console mirror thread's loop (`console_mirror`). The count of the last line or notice written stays in
/// `pending` until the next one is counted or the queue is found empty, so `pending` never reads 0 between a last line
/// and the notice that follows it.
fn run_mirror(
    mut writer: Box<dyn Write + Send>,
    lines: &Receiver<Vec<u8>>,
    pending: &AtomicUsize,
    dropped: &AtomicUsize,
) {
    let mut show = |bytes: &[u8]| {
        let _ = writer.write_all(bytes);
        let _ = writer.flush();
    };
    let mut held = 0;
    loop {
        let line = match lines.try_recv() {
            Ok(line) => Some(line),
            Err(empty) => {
                let missed = dropped.swap(0, Ordering::SeqCst);
                if missed > 0 {
                    pending.fetch_add(1, Ordering::SeqCst);
                    pending.fetch_sub(held, Ordering::SeqCst);
                    show(format!("{}\n", mirror_notice(missed)).as_bytes());
                    held = 1;
                    continue;
                }
                pending.fetch_sub(held, Ordering::SeqCst);
                held = 0;
                if empty == TryRecvError::Disconnected {
                    return;
                }
                lines.recv().ok()
            }
        };
        if let Some(line) = line {
            pending.fetch_sub(held, Ordering::SeqCst);
            show(&line);
            held = 1;
        }
    }
}

/// The console mirror's notice of `missed` lines a full queue dropped (review round 1 of pull request 3, V5).
fn mirror_notice(missed: usize) -> String {
    format!(
        "lazymkv-engine: {missed} engine.log lines were not shown here because the console took no output; engine.log \
         holds them"
    )
}

impl Write for ConsoleMirror {
    /// Queues a copy of `buf` for the mirror thread and gives `Ok(buf.len())` at once: a full queue drops it and
    /// counts it, and a mirror thread that is gone drops it (review round 1 of pull request 3, V5).
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.pending.fetch_add(1, Ordering::SeqCst);
        match self.queue.try_send(buf.to_vec()) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                self.pending.fetch_sub(1, Ordering::SeqCst);
                self.dropped.fetch_add(1, Ordering::SeqCst);
            }
            Err(TrySendError::Disconnected(_)) => {
                self.pending.fetch_sub(1, Ordering::SeqCst);
            }
        }
        Ok(buf.len())
    }

    /// Nothing: the mirror thread flushes after each write.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl MirrorDrain {
    /// Looks every 20 ms until nothing queued is left to write or the mirror thread has ended, and gives true; false
    /// once `limit` has passed (review round 1 of pull request 3, V5). Def: PR #14 review round 1 (V5). Use: owner.rs.
    pub(crate) fn drain(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            if self.pending.load(Ordering::SeqCst) == 0 || self.thread.is_finished() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(DRAIN_POLL);
        }
    }
}

/// A job's state.json at `path` replaced with `bytes` (design parts 7.3, 7.4): `refuse_foreign`'s check, the job folder
/// made, then `write_atomic`. Each error names its file, `<path>: <reason>`, with its `ErrorKind` kept (the final
/// review of review round 1, C3). On Windows the whole is tried again while another process holds state.json (RR1-2,
/// with the final review's C2): a check whose read meets a sharing or lock violation (os errors 32 and 33), or a
/// replace that meets one or the access denied a rename over a file open without delete sharing gives (os errors 5,
/// 32 and 33), starts again up to `REPLACE_TRIES` tries in all, `REPLACE_PAUSE` apart, as an indexer or virus scanner
/// holding state.json for a moment would otherwise fail the transition. The decision reads the raw OS error, so the
/// path is added only after it. Every other error, and every error outside Windows, where `REPLACE_TRIES` is 1, is
/// returned at once. The retry stays now that `write_atomic` replaces with `MoveFileExW`, whose own tries cover only a
/// reader's brief open (10 tries 10 ms apart, Ruling T3-4-a), so a state.json held for good costs the owner thread up
/// to about 0.85 s. It is the engine's first production retry loop (R29.c3 and R29.c4 keep theirs in test code).
fn replace_state(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tries = 1;
    loop {
        let (error, held) = match check_and_replace(path, bytes) {
            Ok(()) => return Ok(()),
            Err(Replace::Located(error)) => return Err(error),
            Err(Replace::Check(error)) => {
                let held = matches!(error.raw_os_error(), Some(32 | 33));
                (error, held)
            }
            Err(Replace::Write(error)) => {
                let held = matches!(error.raw_os_error(), Some(5 | 32 | 33));
                (error, held)
            }
        };
        if !held || tries >= REPLACE_TRIES {
            return Err(located(path, error));
        }
        tries += 1;
        std::thread::sleep(REPLACE_PAUSE);
    }
}

/// Where `check_and_replace` failed: the check's read and the replace give the raw error, which `replace_state` may try
/// again; every other error already names its file.
enum Replace {
    Check(io::Error),
    Write(io::Error),
    Located(io::Error),
}

/// One try of `replace_state`: `refuse_foreign(path, JOB_FORMAT)`, the parent folder made, then `write_atomic`.
fn check_and_replace(path: &Path, bytes: &[u8]) -> Result<(), Replace> {
    match read_existing(path) {
        Ok(Some(existing)) => check_bytes(path, &existing, JOB_FORMAT).map_err(Replace::Located)?,
        Ok(None) => {}
        Err(error) => return Err(Replace::Check(error)),
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|error| Replace::Located(located(dir, error)))?;
    }
    write_atomic(path, bytes).map_err(Replace::Write)
}

/// Appends `to_string(transition)` plus "\n" to the transitions log at `path` and flushes it with `sync_data`, first
/// writing the "\n" a torn last line lacks (RP-8).
fn append_line(path: &Path, transition: &Transition) -> io::Result<()> {
    let mut log = OpenOptions::new().read(true).append(true).create(true).open(path)?;
    let mut line = Vec::new();
    if log.metadata()?.len() > 0 {
        let mut last = [0u8; 1];
        log.seek(SeekFrom::End(-1))?;
        log.read_exact(&mut last)?;
        if last[0] != b'\n' {
            line.push(b'\n');
        }
    }
    serde_json::to_writer(&mut line, transition)?;
    line.push(b'\n');
    log.write_all(&line)?;
    log.sync_data()
}

/// The session in the file `name` at `path` (phase 4 design, part 7.3; T42-R11): `name` must be
/// `<show>-s<NN>.json` (`session_id_shaped`), the file JSON that passes `check_format(SESSION_FORMAT)` and reads as
/// a `SeasonSession`, and `name` that session's own `file_name()`. The Err is the reason alone; the caller names the
/// file.
fn session_file(path: &Path, name: &str) -> Result<SeasonSession, String> {
    if !name.strip_suffix(".json").is_some_and(session_id_shaped) {
        return Err("the name is not <show>-s<NN>.json".to_string());
    }
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    check_format(&value, SESSION_FORMAT)?;
    let session: SeasonSession = serde_json::from_value(value).map_err(|error| error.to_string())?;
    if session.file_name() != name {
        let (show, season, own) = (session.show_id, session.season, session.file_name());
        return Err(format!("it holds show {show}, season {season}, whose file is {own}"));
    }
    Ok(session)
}

/// Whether `id` is a session's ID, `<digits>-s<two or more digits>` (T42-R11, T42-R13): ASCII digits only, the show a
/// number an i64 holds and the season one a u32 holds, so no other text, a path or a name with `.json` among them, is
/// ever joined to the sessions folder.
fn session_id_shaped(id: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let Some((show, season)) = id.split_once("-s") else {
        return false;
    };
    digits(show) && digits(season) && season.len() >= 2 && show.parse::<i64>().is_ok() && season.parse::<u32>().is_ok()
}

/// "<path>: <reason>", the form of every error the store reports.
fn at(path: &Path, reason: impl std::fmt::Display) -> String {
    format!("{}: {reason}", path.display())
}

/// `error` in the store's form, `<path>: <error>`, keeping its `ErrorKind` (the final review of review round 1, C3).
fn located(path: &Path, error: io::Error) -> io::Error {
    let kind = error.kind();
    io::Error::new(kind, at(path, error))
}

/// `value` as `to_vec_pretty` plus "\n", the form of every JSON file the store writes.
fn pretty<T: Serialize>(value: &T) -> io::Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// The versioned file at `path` (design part 7.4): Ok(None) when absent; else `decoded`, with the bytes. Every Err is
/// "<path>: <reason>".
fn read_checked<T: DeserializeOwned>(path: &Path, format: &str) -> Result<Option<(T, Vec<u8>)>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(at(path, error)),
    };
    Ok(Some((decoded(path, &bytes, format)?, bytes)))
}

/// The bytes of the versioned file at `path` read as JSON, passed through `check_format(format)` and read into `T`. An
/// Err is "<path>: <reason>".
fn decoded<T: DeserializeOwned>(path: &Path, bytes: &[u8], format: &str) -> Result<T, String> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|error| at(path, error))?;
    check_format(&value, format).map_err(|error| at(path, error))?;
    serde_json::from_value(value).map_err(|error| at(path, error))
}

/// A remembered-decisions file at `path` through `check_format(REMEMBERED_FORMAT)` (design part 7.4), refused when its
/// inner `fingerprint` is not `fingerprint`, ASCII case ignored (spec 5; engine.md "Pull request 4", the sentence of
/// dev's `--remembered`): Err `<path>: it remembers the disc <inner>, not this disc (<fingerprint>)`. Absent gives
/// Ok(None). Def: T4-5. Use: T4-5.
pub(crate) fn remembered_file(path: &Path, fingerprint: &str) -> Result<Option<(Remembered, Vec<u8>)>, String> {
    let read: Option<(Remembered, Vec<u8>)> = read_checked(path, REMEMBERED_FORMAT)?;
    match read {
        Some((remembered, _)) if !remembered.fingerprint.eq_ignore_ascii_case(fingerprint) => Err(at(
            path,
            format!("it remembers the disc {}, not this disc ({fingerprint})", remembered.fingerprint),
        )),
        read => Ok(read),
    }
}

/// Ok when no file is at `path`, or when it is JSON that passes `check_format(format)`. Otherwise
/// `ErrorKind::InvalidData` with "<path>: <reason>": design part 7.4's refused file, which is never overwritten. It
/// reads the file at each write, so a refusal needs no state in the store. A read error is returned as the OS gave it.
fn refuse_foreign(path: &Path, format: &str) -> io::Result<()> {
    match read_existing(path)? {
        Some(bytes) => check_bytes(path, &bytes, format),
        None => Ok(()),
    }
}

/// The bytes of the file at `path`, None when there is none; a read error as the OS gave it.
fn read_existing(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// `refuse_foreign`'s check of the bytes read from `path`: Ok when they are JSON that passes `check_format(format)`,
/// else `ErrorKind::InvalidData` with "<path>: <reason>".
fn check_bytes(path: &Path, bytes: &[u8], format: &str) -> io::Result<()> {
    let refused = |reason: String| io::Error::new(io::ErrorKind::InvalidData, at(path, reason));
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|error| refused(error.to_string()))?;
    check_format(&value, format).map_err(refused)
}

/// `record` read back through its serialised form, so `titles` and `notes` come in the order state.json's writer
/// puts them (RP23), whatever order the file held.
fn in_written_order(record: &JobRecord) -> Result<JobRecord, serde_json::Error> {
    serde_json::from_value(serde_json::to_value(record)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{mpsc, Arc, Condvar, Mutex};

    use lazymkv_core::job::{Action, Event, State};
    use lazymkv_core::keep::Keep;
    use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
    use lazymkv_core::pace::{PaceKind, Sample};
    use lazymkv_core::plan::tv::AssignedEpisode;
    use lazymkv_core::record::{DriveRecord, DrivesFile, JobRecord, TitleRecord, Transition, DRIVES_FORMAT, JOB_FORMAT};
    use lazymkv_core::remembered::Remembered;
    use lazymkv_core::review::{Note, Noted};
    use lazymkv_core::settings::Settings;
    use lazymkv_platform::TEMP_SUFFIX;
    use serde_json::{json, Value};
    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    use crate::testkit::ci_factor;

    /// A temporary folder removed on drop.
    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Temp {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let n = NEXT.fetch_add(1, Ordering::SeqCst);
            let dir = std::env::temp_dir().join(format!("lazymkv-engine-{tag}-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A console that keeps what it is given.
    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);
    impl Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A console that takes no output while closed, as a conhost selection or Pause makes it (review round 1 of pull
    /// request 3, V5): `write` signals it was entered, waits on the Condvar without holding the buffer's lock, and
    /// appends once the gate is open.
    #[derive(Clone, Default)]
    struct Gate {
        /// (open, entered) and the Condvar both wait on.
        state: Arc<(Mutex<(bool, bool)>, Condvar)>,
        buffer: Arc<Mutex<Vec<u8>>>,
    }
    impl Gate {
        fn open(&self) {
            let (state, changed) = &*self.state;
            state.lock().unwrap().0 = true;
            changed.notify_all();
        }
        fn wait_entered(&self) {
            let (state, changed) = &*self.state;
            let (entered, waited) =
                changed.wait_timeout_while(state.lock().unwrap(), Duration::from_secs(5), |state| !state.1).unwrap();
            drop(entered);
            assert!(!waited.timed_out(), "the console mirror never wrote to the gate");
        }
        fn text(&self) -> String {
            String::from_utf8(self.buffer.lock().unwrap().clone()).unwrap()
        }
    }
    impl Write for Gate {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let (state, changed) = &*self.state;
            let mut entered = state.lock().unwrap();
            entered.1 = true;
            changed.notify_all();
            drop(changed.wait_while(entered, |state| !state.0).unwrap());
            self.buffer.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A console that is gone: every write gives BrokenPipe.
    struct Gone;
    impl Write for Gone {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
    }

    fn store_in(data: &Path) -> Store {
        Store::new(data.to_path_buf(), Arc::new(|| 7), None)
    }

    #[test]
    fn engine_log_is_turned_over_at_ten_megabytes() {
        let tmp = Temp::new("log-limit");
        let store = store_in(&tmp.0);
        fs::File::create(tmp.0.join("engine.log")).unwrap().set_len(9_999_999).unwrap();
        store.log("fits");
        assert!(!tmp.0.join("engine.previous.log").exists());
        store.log("new");
        // The length first: a log that was not turned over would be printed whole.
        assert_eq!(fs::metadata(tmp.0.join("engine.log")).unwrap().len(), "7 new\n".len() as u64);
        assert_eq!(fs::read_to_string(tmp.0.join("engine.log")).unwrap(), "7 new\n");
        let kept = fs::metadata(tmp.0.join("engine.previous.log")).unwrap().len();
        assert_eq!(kept, 9_999_999 + "7 fits\n".len() as u64);
    }

    /// What the next test runs as a program of its own, since the hook is the whole process's. The thread fails while
    /// it holds the log's own lock. Without LAZYMKV_TEST_DATA it returns at once.
    #[test]
    #[ignore = "a_failed_part_is_a_line_in_engine_log starts it"]
    fn a_thread_fails() {
        let Some(data) = std::env::var_os("LAZYMKV_TEST_DATA").map(PathBuf::from) else {
            return;
        };
        log_failed_parts(&data);
        let store = store_in(&data);
        let failing = thread::spawn(move || {
            let _held = store.console.lock().unwrap();
            panic!("said-1c7a")
        });
        let deadline = Instant::now() + Duration::from_secs(10) * ci_factor();
        while !failing.is_finished() {
            assert!(Instant::now() < deadline, "the hook waits for the log's lock");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_failed_part_is_a_line_in_engine_log() {
        let tmp = Temp::new("log-failed");
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "store::tests::a_thread_fails", "--ignored", "--nocapture"])
            .env("LAZYMKV_TEST_DATA", &tmp.0)
            .output()
            .unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
        assert!(run.status.success(), "{said}");
        assert!(said.contains("said-1c7a"), "the hook before it still runs: {said}");
        let log = fs::read_to_string(tmp.0.join("engine.log")).unwrap();
        let line = log.strip_suffix('\n').and_then(|line| line.split_once(" a part of lazymkv failed at store.rs:"));
        let (time, row) = line.unwrap_or_else(|| panic!("{log}"));
        assert!(time.parse::<u64>().is_ok() && row.parse::<u32>().is_ok(), "{log}");
    }

    #[test]
    fn job_log_ends_at_five_megabytes_with_one_line() {
        let tmp = Temp::new("job-log-limit");
        let store = store_in(&tmp.0);
        let path = store.job_dir("a-1").join("job.log");
        store.job_log("a-1", "first");
        fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(4_999_998).unwrap();
        store.job_log("a-1", "last");
        let written = fs::read(&path).unwrap();
        assert!(written.starts_with(b"first\n"));
        let end = "last\nThis log has reached its limit of 5 MB. Nothing more is written here.\n";
        assert_eq!(&written[4_999_998..], end.as_bytes());
        store.job_log("a-1", "lost");
        assert_eq!(fs::read(&path).unwrap().len(), written.len());
    }

    fn record(state: State, updated_unix: u64) -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(), id: "abc-1".to_string(), fingerprint: "ABC".to_string(), disc_id: None,
            drive: "tok0".to_string(), created_unix: 7, updated_unix, state, message: None, rip_again: false,
            profile: "job.mmcp.xml".to_string(), plan: None, titles: Vec::new(), filed_unix: None,
            collisions: Vec::new(), notes: Vec::new(), tuning_copy: None, rip_deleted_unix: None, copy_read_failures: 0,
            titles_read: 0, unread: false,
        }
    }

    fn first() -> Transition {
        Transition { time_unix: 7, event: None, old: None, new: State::Detected, actions: vec![Action::Fingerprint] }
    }

    fn empty_drives() -> DrivesFile {
        let format = DRIVES_FORMAT.to_string();
        DrivesFile { format, drives: BTreeMap::new(), drive_incapable: Vec::new(), told_questions: None }
    }

    #[test]
    fn persist_replaces_state_json_then_appends_one_transition_line() {
        let tmp = Temp::new("persist");
        let store = store_in(&tmp.0);
        let second = Transition {
            time_unix: 8, event: Some(Event::FingerprintDone), old: Some(State::Detected), new: State::Fingerprinted,
            actions: vec![Action::RunScan],
        };
        store.persist(&record(State::Detected, 7), &first()).unwrap();
        store.persist(&record(State::Fingerprinted, 8), &second).unwrap();
        let dir = tmp.0.join("jobs/abc-1");
        assert_eq!(store.job_dir("abc-1"), dir);
        let state = fs::read(dir.join("state.json")).unwrap();
        assert!(
            state.starts_with(b"{\n  \"format\": \"lazymkv job v1\",\n  \"id\": \"abc-1\",\n"),
            "{}",
            String::from_utf8_lossy(&state)
        );
        assert_eq!(serde_json::from_slice::<JobRecord>(&state).unwrap(), record(State::Fingerprinted, 8));
        let lines = fs::read_to_string(dir.join("transitions.jsonl")).unwrap();
        let expected =
            format!("{}\n{}\n", serde_json::to_string(&first()).unwrap(), serde_json::to_string(&second).unwrap());
        assert_eq!(lines, expected);
        let names: Vec<String> =
            fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|name| !name.ends_with(TEMP_SUFFIX)), "{names:?}");
        assert_eq!(store.load_jobs(), vec![Ok(record(State::Fingerprinted, 8))]);
    }

    /// Call 10: the copy's end rewrites state.json with no transitions line, under the same format check as `persist`.
    #[test]
    fn write_record_replaces_state_json_and_appends_no_transition() {
        let tmp = Temp::new("write-record");
        let store = store_in(&tmp.0);
        store.persist(&record(State::Filed, 7), &first()).unwrap();
        let dir = tmp.0.join("jobs/abc-1");
        let lines = fs::read(dir.join("transitions.jsonl")).unwrap();
        let mut done = record(State::Filed, 8);
        done.tuning_copy = Some(lazymkv_core::record::TuningCopy::Done);
        store.write_record(&done).unwrap();
        let mut expected = serde_json::to_vec_pretty(&done).unwrap();
        expected.push(b'\n');
        assert_eq!(fs::read(dir.join("state.json")).unwrap(), expected);
        assert_eq!(fs::read(dir.join("transitions.jsonl")).unwrap(), lines);
        fs::write(dir.join("state.json"), br#"{"format": "lazymkv job v2"}"#).unwrap();
        assert_eq!(store.write_record(&done).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(dir.join("state.json")).unwrap(), br#"{"format": "lazymkv job v2"}"#);
    }

    /// LF-R16: the state and the lines as one; a last line a crash tore is dropped, any other bad line gives nothing.
    #[test]
    fn history_reads_the_state_and_the_whole_lines() {
        let tmp = Temp::new("history");
        let store = store_in(&tmp.0);
        assert_eq!(store.history("abc-1"), None, "no job");
        store.persist(&record(State::Detected, 7), &first()).unwrap();
        let expected = Some((State::Detected, vec![first()]));
        assert_eq!(store.history("abc-1"), expected);
        let path = store.job_dir("abc-1").join("transitions.jsonl");
        let whole = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{whole}{{\"time_unix\":8,")).unwrap();
        assert_eq!(store.history("abc-1"), expected, "a torn last line");
        fs::write(&path, format!("{{\"time_unix\":8,\n{whole}")).unwrap();
        assert_eq!(store.history("abc-1"), None, "a line that does not parse");
        fs::remove_file(&path).unwrap();
        assert_eq!(store.history("abc-1"), None, "no transitions.jsonl");
    }

    /// RP-8: a crash in the middle of an append leaves the last line without its newline; the next append ends it
    /// first, so every line still parses.
    #[test]
    fn persist_ends_a_torn_last_line_before_it_appends() {
        let tmp = Temp::new("torn");
        let store = store_in(&tmp.0);
        let dir = tmp.0.join("jobs/abc-1");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("transitions.jsonl"), "{\"time_unix\":6").unwrap();
        store.persist(&record(State::Detected, 7), &first()).unwrap();
        let expected = format!("{{\"time_unix\":6\n{}\n", serde_json::to_string(&first()).unwrap());
        assert_eq!(fs::read_to_string(dir.join("transitions.jsonl")).unwrap(), expected);
    }

    /// The carried note of Task 21: a loaded record holds `titles` by key and `notes` by note, the order state.json's
    /// writer uses (RP23), so it equals what its own state.json reads back as after the next persist.
    #[test]
    fn a_loaded_record_holds_its_titles_and_notes_in_the_written_order() {
        let tmp = Temp::new("order");
        let store = store_in(&tmp.0);
        let title = |key: &str| TitleRecord {
            key: key.to_string(), scan_title: 0, rip_index: None, attempts: 0, verified: false, verify_failures: 0,
            read_errors: Vec::new(), rip_reviews: Vec::new(), decision: None, filed: None,
            in_library: None, rip_started_ms: None, copy_index: None, read_failures: 0, left_out: None,
        };
        let noted = |note: Note| Noted { note, stream: None, detail: "d".to_string() };
        let mut sorted = record(State::Detected, 7);
        sorted.titles = vec![title("t00-00800"), title("t01-00801")];
        sorted.notes = vec![noted(Note::PossibleCommentary), noted(Note::TuningEvidencePending)];
        // A state.json some other writer left with both lists reversed.
        let mut value = serde_json::to_value(&sorted).unwrap();
        value["titles"] = json!([value["titles"][1].clone(), value["titles"][0].clone()]);
        value["notes"] = json!([value["notes"][1].clone(), value["notes"][0].clone()]);
        fs::create_dir_all(tmp.0.join("jobs/abc-1")).unwrap();
        fs::write(tmp.0.join("jobs/abc-1/state.json"), serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(store.load_jobs(), vec![Ok(sorted.clone())]);
        store.persist(&sorted, &first()).unwrap();
        assert_eq!(store.load_jobs(), vec![Ok(sorted)]);
    }

    #[test]
    fn a_job_folder_with_a_refused_format_is_reported_and_never_overwritten() {
        let tmp = Temp::new("job-format");
        let store = store_in(&tmp.0);
        let refused = r#"{"format":"lazymkv job v2","id":"abc-1"}"#;
        let missing = r#"{"id":"abc-2"}"#;
        for (id, text) in [("abc-1", refused), ("abc-2", missing)] {
            fs::create_dir_all(tmp.0.join("jobs").join(id)).unwrap();
            fs::write(tmp.0.join("jobs").join(id).join("state.json"), text).unwrap();
        }
        // A folder that never persisted its first transition holds no job.
        fs::create_dir_all(tmp.0.join("jobs/abc-3")).unwrap();
        fs::write(tmp.0.join("jobs/abc-3/meta.json"), "{}").unwrap();
        let loaded = store.load_jobs();
        assert_eq!(loaded.len(), 2, "{loaded:?}");
        let ids: Vec<Option<String>> = loaded.iter().map(|job| job.clone().unwrap_err().id).collect();
        assert_eq!(ids, [Some("abc-1".to_string()), Some("abc-2".to_string())]);
        let first_error = loaded[0].clone().unwrap_err().reason;
        assert!(first_error.contains("abc-1") && first_error.contains("lazymkv job v2"), "{first_error}");
        assert!(first_error.contains("lazymkv job v1"), "{first_error}");
        assert!(loaded[1].clone().unwrap_err().reason.contains("abc-2"), "{loaded:?}");
        let error = store.persist(&record(State::Detected, 9), &first()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(tmp.0.join("jobs/abc-1/state.json")).unwrap(), refused);
        assert!(!tmp.0.join("jobs/abc-1/transitions.jsonl").exists());
    }

    /// The final review of review round 1 (C3): a persist that cannot read, make or replace a job's files names the
    /// file it met in the store's `<path>: <reason>` form, and so does a lost transitions line. Each case is a folder
    /// where a file belongs, or a file where a folder belongs, which fails on every OS.
    #[test]
    fn persist_errors_name_the_file_they_met() {
        let shown = |path: PathBuf| path.display().to_string();
        let tmp = Temp::new("persist-path-folder");
        fs::create_dir_all(tmp.0.join("jobs")).unwrap();
        fs::write(tmp.0.join("jobs/abc-1"), "").unwrap();
        let error = store_in(&tmp.0).persist(&record(State::Detected, 7), &first()).unwrap_err().to_string();
        assert!(error.starts_with(&shown(tmp.0.join("jobs").join("abc-1"))), "{error}");
        let tmp = Temp::new("persist-path-state");
        let state = tmp.0.join("jobs").join("abc-1").join("state.json");
        fs::create_dir_all(&state).unwrap();
        let error = store_in(&tmp.0).persist(&record(State::Detected, 7), &first()).unwrap_err().to_string();
        assert!(error.starts_with(&format!("{}: ", shown(state))), "{error}");
        let tmp = Temp::new("persist-path-line");
        let transitions = tmp.0.join("jobs").join("abc-1").join("transitions.jsonl");
        fs::create_dir_all(&transitions).unwrap();
        match store_in(&tmp.0).persist(&record(State::Detected, 7), &first()) {
            Ok(Persisted::LogLineLost(error)) => {
                assert!(error.to_string().starts_with(&format!("{}: ", shown(transitions))), "{error}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_absent_drives_json_is_an_empty_record() {
        let tmp = Temp::new("drives-absent");
        let drives = store_in(&tmp.0).drives().unwrap();
        assert_eq!(
            serde_json::to_value(&drives).unwrap(),
            json!({"format": "lazymkv drives v1", "drives": {}, "drive_incapable": []})
        );
    }

    #[test]
    fn drives_json_is_rewritten_with_its_format() {
        let tmp = Temp::new("drives");
        let store = store_in(&tmp.0);
        let mut drives = empty_drives();
        drives.drives.insert("tok0".to_string(), DriveRecord { fingerprint: Some("ABC".to_string()), handled: false });
        store.write_drives(&drives).unwrap();
        drives.drives.get_mut("tok0").unwrap().handled = true;
        store.write_drives(&drives).unwrap();
        let text = fs::read_to_string(tmp.0.join("drives.json")).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"lazymkv drives v1\",\n"), "{text}");
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value,
            json!({"format": "lazymkv drives v1", "drives": {"tok0": {"fingerprint": "ABC", "handled": true}},
                   "drive_incapable": []})
        );
        assert_eq!(serde_json::to_value(store.drives().unwrap()).unwrap(), value);
    }

    /// The speeds are only a help, so a file that does not read is given up and not kept from being replaced.
    #[test]
    fn pace_json_is_replaced_whatever_it_held() {
        let tmp = Temp::new("pace");
        let store = store_in(&tmp.0);
        assert_eq!(store.pace(), Ok(Pace::default()));
        let path = tmp.0.join("pace.json");
        for held in ["{", r#"{"format":"lazymkv pace v2","samples":[]}"#] {
            fs::write(&path, held).unwrap();
            let error = store.pace().unwrap_err();
            assert!(error.starts_with(&format!("{}: ", path.display())), "{error}");
            let mut pace = Pace::default();
            let sample = Sample { kind: PaceKind::Remux, drive: None, disc: None, size: Some(4096), ms: 7 };
            assert!(pace.add(sample));
            store.write_pace(&pace).unwrap();
            assert_eq!(store.pace(), Ok(pace));
        }
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"lazymkv pace v1\",\n") && text.ends_with("}\n"), "{text}");
    }

    /// Nothing in it is worth more than one request, so a file that does not read is replaced too.
    #[test]
    fn version_check_json_is_replaced_whatever_it_held() {
        let tmp = Temp::new("version-check");
        let store = store_in(&tmp.0);
        assert_eq!(store.version_check(), Ok(VersionCheck::default()));
        let path = tmp.0.join("version-check.json");
        for held in ["{", r#"{"format":"lazymkv version check v2","asked_unix":1,"newest":null,"told":null}"#] {
            fs::write(&path, held).unwrap();
            let error = store.version_check().unwrap_err();
            assert!(error.starts_with(&format!("{}: ", path.display())), "{error}");
            let check = VersionCheck { asked_unix: 7, newest: Some("0.2.0".to_string()), ..VersionCheck::default() };
            store.write_version_check(&check).unwrap();
            assert_eq!(store.version_check(), Ok(check));
        }
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"lazymkv version check v1\",\n"), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
    }

    #[test]
    fn a_drives_json_with_a_refused_format_is_reported_and_never_overwritten() {
        let tmp = Temp::new("drives-format");
        let store = store_in(&tmp.0);
        let text = r#"{"format":"lazymkv drives v2","drives":{}}"#;
        fs::write(tmp.0.join("drives.json"), text).unwrap();
        let error = store.drives().unwrap_err();
        assert!(error.contains("lazymkv drives v2"), "{error}");
        assert_eq!(store.write_drives(&empty_drives()).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read_to_string(tmp.0.join("drives.json")).unwrap(), text);
    }

    /// An approval that waits for a place in the file phase, and a Retry that waits for the token.
    fn two_answers() -> Vec<KeptAnswer> {
        let approved_reasons = vec![lazymkv_core::review::ReviewReason::IdentityUnknown];
        let approval = Event::ReviewApproved { overrides: Default::default(), approved_reasons };
        vec![
            KeptAnswer { job: "b-1".to_string(), updated_unix: 8, event: approval },
            KeptAnswer { job: "a-1".to_string(), updated_unix: 7, event: Event::Retry },
        ]
    }

    #[test]
    fn kept_answers_are_given_once_and_in_their_order() {
        let tmp = Temp::new("kept");
        let store = store_in(&tmp.0);
        let path = tmp.0.join(KEPT_ANSWERS_FILE);
        assert_eq!(store.take_kept_answers(), Ok(vec![]), "no file gives none");
        store.keep_answers(&two_answers()).unwrap();
        let value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["format"], json!("lazymkv kept answers v1"));
        assert_eq!(value["answers"][1], json!({"job": "a-1", "updated_unix": 7, "event": {"event": "Retry"}}));
        assert_eq!(store.take_kept_answers(), Ok(two_answers()));
        assert!(!path.exists());
        assert_eq!(store.take_kept_answers(), Ok(vec![]));
    }

    #[test]
    fn no_answers_leave_no_file() {
        let tmp = Temp::new("kept-none");
        let store = store_in(&tmp.0);
        store.keep_answers(&[]).unwrap();
        store.keep_answers(&two_answers()).unwrap();
        store.keep_answers(&[]).unwrap();
        assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 0);
    }

    #[test]
    fn a_damaged_file_of_kept_answers_is_named_and_does_not_come_back() {
        let tmp = Temp::new("kept-damaged");
        let store = store_in(&tmp.0);
        let path = tmp.0.join(KEPT_ANSWERS_FILE);
        for (text, reason) in [
            ("{", "EOF"),
            (r#"{"format": "lazymkv kept answers v2", "answers": []}"#, "lazymkv kept answers v2"),
            (r#"{"format": "lazymkv kept answers v1", "answers": [{"job": "a-1", "updated_unix": 7}]}"#, "event"),
        ] {
            fs::write(&path, text).unwrap();
            let error = store.take_kept_answers().unwrap_err();
            assert!(error.starts_with(&format!("{}: ", path.display())) && error.contains(reason), "{error}");
            assert_eq!(store.take_kept_answers(), Ok(vec![]), "{text}");
        }
    }

    /// WR-R19: else the next start would give them a second time.
    #[cfg(unix)]
    #[test]
    fn kept_answers_whose_file_cannot_be_deleted_are_not_given() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = Temp::new("kept-stays");
        let store = store_in(&tmp.0);
        let path = tmp.0.join(KEPT_ANSWERS_FILE);
        store.keep_answers(&two_answers()).unwrap();
        let mode = |mode| fs::set_permissions(&tmp.0, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o555);
        let taken = store.take_kept_answers();
        mode(0o755);
        assert!(taken.unwrap_err().starts_with(&format!("{}: ", path.display())));
        assert!(path.exists());
    }

    fn stored_folder(tmdb_id: i64, folder: Option<&str>) -> StoredFolder {
        StoredFolder {
            kind: TmdbKind::Movie,
            tmdb_id,
            title: "Synthetic Movie".to_string(),
            root: "/srv/media/Movies".to_string(),
            folder: folder.map(str::to_string),
            how: FolderHow::Answer,
            job: "abc-1".to_string(),
            time_unix: 7,
        }
    }

    #[test]
    fn folders_json_keeps_the_entries_it_has() {
        let tmp = Temp::new("folders");
        let store = store_in(&tmp.0);
        assert_eq!(store.folders().unwrap().folders, [], "an absent file has no entry");
        assert!(!tmp.0.join("folders.json").exists());
        let (first, second) = (stored_folder(900001, Some("Synthetic Movie (2001)")), stored_folder(900002, None));
        store.update_folders(|folders| folders.push(first.clone())).unwrap();
        store.update_folders(|folders| folders.push(second.clone())).unwrap();
        assert_eq!(store_in(&tmp.0).folders().unwrap().folders, [first, second]);
        let value: Value = serde_json::from_slice(&fs::read(tmp.0.join("folders.json")).unwrap()).unwrap();
        assert_eq!(value["format"], "lazymkv folders v1");
        assert_eq!(
            value["folders"][0],
            json!({"kind": "movie", "tmdb_id": 900001, "title": "Synthetic Movie", "root": "/srv/media/Movies",
                   "folder": "Synthetic Movie (2001)", "how": "answer", "job": "abc-1", "time_unix": 7})
        );
    }

    #[test]
    fn a_change_that_changes_no_entry_writes_nothing() {
        let tmp = Temp::new("folders-same");
        let (store, path) = (store_in(&tmp.0), tmp.0.join("folders.json"));
        store.update_folders(|_| {}).unwrap();
        assert!(!path.exists());
        let entry = serde_json::to_value(stored_folder(900001, None)).unwrap();
        let by_hand = json!({"format": "lazymkv folders v1", "folders": [entry]}).to_string();
        fs::write(&path, &by_hand).unwrap();
        store.update_folders(|folders| folders.retain(|entry| entry.tmdb_id == 900001)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), by_hand);
        store.update_folders(Vec::clear).unwrap();
        assert_eq!(store.folders().unwrap().folders, []);
    }

    #[test]
    fn a_foreign_folders_json_is_reported_and_never_overwritten() {
        let tmp = Temp::new("folders-foreign");
        let (store, path) = (store_in(&tmp.0), tmp.0.join("folders.json"));
        for text in [r#"{"format":"lazymkv folders v2","folders":[]}"#, "{", r#"{"format":"lazymkv folders v1"}"#] {
            fs::write(&path, text).unwrap();
            let error = store.folders().unwrap_err();
            assert!(error.starts_with(&format!("{}: ", path.display())), "{error}");
            let refused = store.update_folders(|folders| folders.push(stored_folder(900001, None))).unwrap_err();
            assert_eq!((refused.kind(), refused.to_string()), (io::ErrorKind::InvalidData, error));
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }

    #[test]
    fn a_written_remembered_file_reads_back_and_a_second_write_replaces_it() {
        let tmp = Temp::new("remembered-write");
        let store = store_in(&tmp.0);
        let mut remembered = Remembered {
            fingerprint: "ABC".to_string(),
            tmdb: TmdbIdentity { kind: TmdbKind::Movie, id: 900001 },
            titles: Vec::new(),
            by: None,
            keep: None,
        };
        store.write_remembered(&remembered).unwrap();
        let path = tmp.0.join("remembered/ABC.json");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"lazymkv remembered v1\",\n"), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
        assert_eq!(store.remembered("ABC").unwrap().map(|(read, _)| read), Some(remembered.clone()));
        remembered.tmdb.id = 2;
        store.write_remembered(&remembered).unwrap();
        assert_eq!(store.remembered("ABC").unwrap().map(|(read, _)| read.tmdb.id), Some(2));
        assert_eq!(fs::read_dir(tmp.0.join("remembered")).unwrap().count(), 1);
        let blocked = Temp::new("remembered-blocked");
        fs::write(blocked.0.join("remembered"), "a file").unwrap();
        let error = store_in(&blocked.0).write_remembered(&remembered).unwrap_err();
        assert!(error.to_string().starts_with(&format!("{}: ", blocked.0.join("remembered").display())), "{error}");
    }

    /// Phase 4 design, part 8.4 (T43-R17): a file that holds an identity and no title is a file like any other. It
    /// reads back equal, its `titles` is an empty list in the file, and a second write replaces it.
    #[test]
    fn a_remembered_file_with_no_title_reads_back() {
        let tmp = Temp::new("remembered-no-title");
        let store = store_in(&tmp.0);
        let identity = TmdbIdentity { kind: TmdbKind::Tv, id: 900401 };
        let remembered = Remembered {
            fingerprint: "ABC".to_string(),
            tmdb: identity,
            titles: Vec::new(),
            by: None,
            keep: None,
        };
        store.write_remembered(&remembered).unwrap();
        let text = fs::read_to_string(tmp.0.join("remembered/ABC.json")).unwrap();
        assert!(text.contains("\"titles\": []"), "{text}");
        let (read, bytes) = store.remembered("ABC").unwrap().expect("the file reads");
        assert_eq!(read, remembered);
        assert_eq!(bytes, text.as_bytes());
        let other = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
        store.write_remembered(&Remembered { tmdb: other, ..remembered.clone() }).unwrap();
        assert_eq!(store.remembered("ABC").unwrap().map(|(read, _)| read.tmdb), Some(other));
    }

    #[test]
    fn a_remembered_file_of_another_major_version_is_refused_by_the_store() {
        let tmp = Temp::new("remembered");
        let store = store_in(&tmp.0);
        let remembered = Remembered {
            fingerprint: "ABC".to_string(),
            tmdb: TmdbIdentity { kind: TmdbKind::Movie, id: 900001 },
            titles: Vec::new(),
            by: None,
            keep: None,
        };
        let with_format = |format: &str| {
            let mut value = serde_json::to_value(&remembered).unwrap();
            value.as_object_mut().unwrap().insert("format".to_string(), json!(format));
            serde_json::to_vec(&value).unwrap()
        };
        assert_eq!(store.remembered("ABC"), Ok(None));
        fs::create_dir_all(tmp.0.join("remembered")).unwrap();
        let v1 = with_format("lazymkv remembered v1");
        fs::write(tmp.0.join("remembered/ABC.json"), &v1).unwrap();
        assert_eq!(store.remembered("ABC"), Ok(Some((remembered.clone(), v1))));
        fs::write(tmp.0.join("remembered/ABC.json"), with_format("lazymkv remembered v2")).unwrap();
        let error = store.remembered("ABC").unwrap_err();
        assert!(error.contains("lazymkv remembered v2"), "{error}");
    }

    /// T33-R12, design part 7.4: a remembered file of a newer major version is never overwritten; a minor version of
    /// the store's own is replaced.
    #[test]
    fn a_remembered_file_of_another_major_version_is_never_overwritten() {
        let tmp = Temp::new("remembered-newer");
        let store = store_in(&tmp.0);
        let remembered = Remembered {
            fingerprint: "ABC".to_string(),
            tmdb: TmdbIdentity { kind: TmdbKind::Movie, id: 900001 },
            titles: Vec::new(),
            by: None,
            keep: None,
        };
        let with_format = |format: &str| {
            let mut value = serde_json::to_value(&remembered).unwrap();
            value.as_object_mut().unwrap().insert("format".to_string(), json!(format));
            serde_json::to_vec(&value).unwrap()
        };
        // Joined one name at a time, as the store joins it, so the error's path is this one on Windows too.
        let path = tmp.0.join("remembered").join("ABC.json");
        fs::create_dir_all(tmp.0.join("remembered")).unwrap();
        let v2 = with_format("lazymkv remembered v2");
        fs::write(&path, &v2).unwrap();
        let error = store.write_remembered(&remembered).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{error}");
        assert!(error.to_string().starts_with(&format!("{}: ", path.display())), "{error}");
        assert!(error.to_string().contains("lazymkv remembered v2"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), v2);
        fs::write(&path, with_format("lazymkv remembered v1.3")).unwrap();
        store.write_remembered(&remembered).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"lazymkv remembered v1\",\n"), "{text}");
    }

    #[test]
    fn settings_json_round_trips_without_a_format_key() {
        let tmp = Temp::new("settings");
        let store = store_in(&tmp.0);
        let (defaults, problems) = store.settings();
        assert_eq!((&defaults, problems), (&Settings::default().for_installation(), vec![]));
        let mut changed = defaults;
        changed.cache_mb = 512;
        store.write_settings(&changed).unwrap();
        let value: Value = serde_json::from_slice(&fs::read(tmp.0.join("settings.json")).unwrap()).unwrap();
        assert!(value.get("format").is_none(), "{value}");
        let problems = changed.validate();
        assert_eq!(store.settings(), (changed, problems));
    }

    #[test]
    fn an_unreadable_settings_json_is_one_problem_and_the_defaults() {
        let tmp = Temp::new("settings-bad");
        let store = store_in(&tmp.0);
        fs::write(tmp.0.join("settings.json"), "{").unwrap();
        let (settings, problems) = store.settings();
        assert_eq!(settings, Settings::default().for_installation());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].key, "settings.json");
        let path = tmp.0.join("settings.json");
        assert!(problems[0].problem.starts_with(&format!("{}: ", path.display())), "{problems:?}");
    }

    /// Review round 1 (V13): `settings_file` reads an absent file as the defaults and a readable one with its problems,
    /// and gives an unreadable one as its one `settings.json` problem, which `settings` turns into the defaults. All
    /// three are an installation's settings, with a group whose every question is open (KP3-R1).
    #[test]
    fn settings_file_is_err_for_an_unreadable_file_and_ok_for_an_absent_one() {
        let tmp = Temp::new("settings-file");
        let store = store_in(&tmp.0);
        let path = tmp.0.join("settings.json");
        let keys =
            |problems: &[SettingsProblem]| problems.iter().map(|problem| problem.key.clone()).collect::<Vec<_>>();
        let (absent, problems) = store.settings_file().unwrap();
        assert_eq!((&absent, problems), (&Settings::default().for_installation(), vec![]));
        assert_eq!(absent.keep, Some(Keep::default()));
        fs::write(&path, r#"{"file_phase_concurrency": 0, "prefer_most_channels": false}"#).unwrap();
        let (read, problems) = store.settings_file().unwrap();
        assert_eq!((read.file_phase_concurrency, keys(&problems)), (0, vec!["file_phase_concurrency".to_string()]));
        assert_eq!((read.keep, read.prefer_most_channels), (Some(Keep::default()), None));
        for text in ["{", r#"{"movie_root": "x"}"#, "\u{feff}{}"] {
            fs::write(&path, text).unwrap();
            let problem = store.settings_file().unwrap_err();
            assert_eq!(problem.key, "settings.json", "{text}");
            assert!(problem.problem.starts_with(&format!("{}: ", path.display())), "{text}: {problem:?}");
            assert_eq!(store.settings(), (Settings::default().for_installation(), vec![problem]), "{text}");
        }
    }

    /// Review round 1 (V1, RR1-2, with the final review's C2): a state.json another process holds open without delete
    /// sharing, as an indexer or a virus scanner may, is replaced once that process lets it go, within the store's five
    /// tries, and the transitions line is written once: a holder that shares reading fails the replace, which is tried
    /// again, and one that shares nothing fails the format check's read, which is tried again too.
    #[cfg(windows)]
    #[test]
    fn persist_retries_a_state_json_another_process_holds_open() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::time::Instant;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        for share in [FILE_SHARE_READ | FILE_SHARE_WRITE, 0] {
            let tmp = Temp::new("held");
            let store = store_in(&tmp.0);
            store.persist(&record(State::Detected, 7), &first()).unwrap();
            let state = tmp.0.join("jobs/abc-1/state.json");
            let held = OpenOptions::new().read(true).share_mode(share).open(&state).unwrap();
            let release = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(150));
                drop(held);
            });
            let second = Transition {
                time_unix: 8, event: Some(Event::FingerprintDone), old: Some(State::Detected),
                new: State::Fingerprinted, actions: vec![Action::RunScan],
            };
            let started = Instant::now();
            let persisted = store.persist(&record(State::Fingerprinted, 8), &second);
            let took = started.elapsed();
            release.join().unwrap();
            assert!(matches!(persisted, Ok(Persisted::Whole)), "share {share:#x}: {persisted:?}");
            assert!(took >= Duration::from_millis(100), "share {share:#x}: the persist did not wait: {took:?}");
            let lines = fs::read_to_string(tmp.0.join("jobs/abc-1/transitions.jsonl")).unwrap();
            assert_eq!(lines.lines().count(), 2, "share {share:#x}: {lines}");
            let written: JobRecord = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
            assert_eq!(written, record(State::Fingerprinted, 8), "share {share:#x}");
        }
    }

    #[test]
    fn engine_log_lines_also_go_to_stderr_in_a_console_run() {
        let tmp = Temp::new("log");
        let console = Shared::default();
        let store = Store::new(tmp.0.clone(), Arc::new(|| 7), Some(Box::new(console.clone())));
        store.log("engine started");
        store.log("an arrival in tok0 made no job: the volume could not be listed");
        let expected = "7 engine started\n7 an arrival in tok0 made no job: the volume could not be listed\n";
        assert_eq!(fs::read_to_string(tmp.0.join("engine.log")).unwrap(), expected);
        assert_eq!(String::from_utf8(console.0.lock().unwrap().clone()).unwrap(), expected);
        let quiet = Temp::new("log-quiet");
        Store::new(quiet.0.clone(), Arc::new(|| 8), None).log("x");
        assert_eq!(fs::read_to_string(quiet.0.join("engine.log")).unwrap(), "8 x\n");
    }

    /// Review round 1 of pull request 3 (V5).
    #[test]
    fn a_console_that_takes_no_output_never_holds_up_engine_log() {
        let tmp = Temp::new("mirror-held");
        let gate = Gate::default();
        let (mirror, drain) = console_mirror(Box::new(gate.clone()), CONSOLE_QUEUE);
        let store = Arc::new(Store::new(tmp.0.clone(), Arc::new(|| 7), Some(Box::new(mirror))));
        let (done, finished) = mpsc::channel();
        for writer in 0..2 {
            let (store, done) = (Arc::clone(&store), done.clone());
            thread::spawn(move || {
                for n in 0..50 {
                    store.log(&format!("writer {writer} line {n}"));
                }
                let _ = done.send(());
            });
        }
        let deadline = Instant::now() + Duration::from_secs(2) * ci_factor();
        for _ in 0..2 {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(finished.recv_timeout(left).is_ok(), "50 log calls had not returned within 2 s times ci_factor");
        }
        let log = fs::read_to_string(tmp.0.join("engine.log")).unwrap();
        assert_eq!(log.lines().count(), 100, "{log}");
        assert!(!drain.drain(Duration::from_millis(100)), "the held console took the lines");
        gate.open();
        assert!(drain.drain(Duration::from_secs(5)), "the console mirror did not drain");
        assert_eq!(gate.text(), log);
    }

    /// Review round 1 of pull request 3 (V5).
    #[test]
    fn a_full_console_queue_drops_only_the_console_copy_and_says_so() {
        let tmp = Temp::new("mirror-full");
        let gate = Gate::default();
        let (mirror, drain) = console_mirror(Box::new(gate.clone()), 2);
        let store = Store::new(tmp.0.clone(), Arc::new(|| 7), Some(Box::new(mirror)));
        store.log("line 1");
        gate.wait_entered();
        for n in 2..=5 {
            store.log(&format!("line {n}"));
        }
        gate.open();
        assert!(drain.drain(Duration::from_secs(5)), "the console mirror did not drain");
        let notice = "lazymkv-engine: 2 engine.log lines were not shown here because the console took no output; \
                      engine.log holds them\n";
        assert_eq!(gate.text(), format!("7 line 1\n7 line 2\n7 line 3\n{notice}"));
        let log = fs::read_to_string(tmp.0.join("engine.log")).unwrap();
        assert_eq!(log, "7 line 1\n7 line 2\n7 line 3\n7 line 4\n7 line 5\n");
    }

    /// Review round 1 of pull request 3 (V5).
    #[test]
    fn a_console_that_is_gone_drains_at_once() {
        let tmp = Temp::new("mirror-gone");
        let (mirror, drain) = console_mirror(Box::new(Gone), CONSOLE_QUEUE);
        let store = Store::new(tmp.0.clone(), Arc::new(|| 7), Some(Box::new(mirror)));
        store.log("engine started");
        assert!(drain.drain(Duration::from_secs(1)), "the console mirror did not drain");
        assert_eq!(fs::read_to_string(tmp.0.join("engine.log")).unwrap(), "7 engine started\n");
    }

    #[test]
    fn a_remembered_file_for_another_disc_is_refused_ascii_case_ignored() {
        let tmp = Scratch::new("remembered-fp");
        let store = Store::new(tmp.0.clone(), Arc::new(|| 7), None);
        let path = tmp.0.join("remembered").join("ABC.json");
        let text = |inner: &str| format!(r#"{{"format":"lazymkv remembered v1","fingerprint":"{inner}","tmdb":{{"kind":"movie","id":2}},"titles":[]}}"#);
        tmp.write("remembered/ABC.json", &text("FFFF"));
        assert_eq!(store.remembered("ABC").unwrap_err(),
            format!("{}: it remembers the disc FFFF, not this disc (ABC)", path.display()));
        tmp.write("remembered/ABC.json", &text("abc"));
        assert_eq!(store.remembered("ABC").unwrap().unwrap().0.tmdb.id, 2);
    }

    /// A made-up session of `show` and `season` holding `episodes` of the disc `disc`, its titles numbered from 0.
    fn session(show: i64, season: u32, disc: &str, episodes: &[u32]) -> SeasonSession {
        let mut session = SeasonSession::new(show, season, Some(10));
        session.discs.push(disc.to_string());
        for (title, &episode) in episodes.iter().enumerate() {
            let title = u32::try_from(title).unwrap();
            session.assigned.push(AssignedEpisode { episode, fingerprint: disc.to_string(), title });
        }
        session
    }

    /// `sessions` as the store's tests write it into `sessions/` by hand: the format key, then the session's own keys.
    fn session_text(session: &SeasonSession) -> String {
        let mut value = json!({"format": "lazymkv session v1"});
        value.as_object_mut().unwrap().extend(serde_json::to_value(session).unwrap().as_object().unwrap().clone());
        serde_json::to_string(&value).unwrap()
    }

    /// T42-R10, T42-R11: a session written by `update_sessions` starts with its format key and reads back.
    #[test]
    fn a_session_is_written_with_its_format_first_and_read_back() {
        let tmp = Scratch::new("session-write");
        let store = store_in(&tmp.0);
        let empty = store.sessions();
        assert_eq!((empty.sessions, empty.unreadable), (vec![], vec![]), "no folder gives both lists empty");
        let first = session(900201, 1, "DISC-A", &[1, 2, 3]);
        let after = store.update_sessions(&|_| vec![first.clone()]).unwrap();
        assert_eq!(after, vec![first.clone()]);
        let text = fs::read_to_string(tmp.0.join("sessions").join("900201-s01.json")).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"lazymkv session v1\",\n  \"show_id\": 900201,"), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
        let read = store.sessions();
        assert_eq!((read.sessions, read.unreadable), (vec![first], vec![]));
    }

    /// T42-R10: `update_sessions` writes a session that is new or changed, leaves an equal one as it is, deletes the
    /// file of a session the change left out, and gives the list after the change, sorted by show and season.
    #[test]
    fn update_sessions_writes_what_changed_and_deletes_what_was_left_out() {
        let tmp = Scratch::new("session-update");
        let store = store_in(&tmp.0);
        let kept = session(900201, 2, "DISC-A", &[1]);
        let changed = session(900201, 1, "DISC-A", &[1]);
        let dropped = session(900202, 1, "DISC-B", &[1]);
        let start = vec![kept.clone(), changed.clone(), dropped.clone()];
        store.update_sessions(&|_| start.clone()).unwrap();
        let sessions = tmp.0.join("sessions");
        // A kept file is not written again: its text stays the hand-written one.
        let kept_text = session_text(&kept);
        fs::write(sessions.join("900201-s02.json"), &kept_text).unwrap();
        let grown = session(900201, 1, "DISC-A", &[1, 2]);
        let added = session(900203, 0, "DISC-C", &[1]);
        let given = Mutex::new(Vec::new());
        let after = store
            .update_sessions(&|read| {
                *given.lock().unwrap() = read.to_vec();
                vec![added.clone(), kept.clone(), grown.clone()]
            })
            .unwrap();
        assert_eq!(*given.lock().unwrap(), vec![changed, kept.clone(), dropped], "read in show and season order");
        assert_eq!(after, vec![grown.clone(), kept.clone(), added.clone()]);
        assert_eq!(fs::read_to_string(sessions.join("900201-s02.json")).unwrap(), kept_text);
        assert!(!sessions.join("900202-s01.json").exists());
        let mut names: Vec<String> =
            fs::read_dir(&sessions).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["900201-s01.json", "900201-s02.json", "900203-s00.json"]);
        assert_eq!(store.sessions().sessions, vec![grown, kept, added]);
    }

    /// T43-R10: shows are ordered by the modified time of their newest session file, newest first, and two shows whose
    /// newest files have one time by the file name. A file that is no session's ID does not count; no folder is no
    /// show.
    #[test]
    fn shows_are_ordered_by_their_newest_session_file() {
        let tmp = Scratch::new("session-order");
        let store = store_in(&tmp.0);
        assert_eq!(store.session_order(), Vec::<i64>::new(), "no folder gives no show");
        let at = |name: &str, secs: u64| {
            tmp.write(&format!("sessions/{name}"), "{}");
            let file = fs::File::options().write(true).open(tmp.0.join("sessions").join(name)).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
        };
        at("900201-s01.json", 1_000);
        at("900201-s02.json", 5_000);
        at("900202-s01.json", 3_000);
        at("900203-s01.json", 5_000);
        at("900204-s01.json", 4_000);
        at("900205-s01.txt", 9_000);
        at("notes.json", 9_000);
        assert_eq!(store.session_order(), vec![900201, 900203, 900204, 900202]);
    }

    /// T42-R11, Review Focus 1: a file that is not JSON, half written or of another format is skipped and named with
    /// its error; the files that read are still given.
    #[test]
    fn a_damaged_session_file_is_skipped_and_named() {
        let tmp = Scratch::new("session-damaged");
        let store = store_in(&tmp.0);
        let good = session(900201, 1, "DISC-A", &[1]);
        tmp.write("sessions/900201-s01.json", &session_text(&good));
        tmp.write("sessions/900202-s01.json", "{\"format\": \"lazymkv session v1\", \"show_id\": 9");
        let other = session_text(&session(900203, 1, "DISC-B", &[1])).replace("session v1", "session v2");
        tmp.write("sessions/900203-s01.json", &other);
        tmp.write("sessions/notes.txt", "not a session");
        let read = store.sessions();
        assert_eq!(read.sessions, vec![good]);
        let ids: Vec<&str> = read.unreadable.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["900202-s01", "900203-s01"]);
        assert!(read.unreadable[0].1.contains("EOF"), "{:?}", read.unreadable);
        assert!(read.unreadable[1].1.contains("lazymkv session v2"), "{:?}", read.unreadable);
    }

    /// T42-R11: a file whose name is not `<digits>-s<two or more digits>.json`, or whose content names another show or
    /// season than its name, is unreadable.
    #[test]
    fn a_file_named_unlike_its_content_is_unreadable() {
        let tmp = Scratch::new("session-misnamed");
        let store = store_in(&tmp.0);
        let text = session_text(&session(900201, 1, "DISC-A", &[1]));
        for name in ["900201-s02", "900999-s01", "0900201-s01", "900201-s1", "first-season"] {
            tmp.write(&format!("sessions/{name}.json"), &text);
        }
        let read = store.sessions();
        assert_eq!(read.sessions, vec![]);
        let ids: Vec<&str> = read.unreadable.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["0900201-s01", "900201-s02", "900201-s1", "900999-s01", "first-season"]);
        assert!(read.unreadable[1].1.contains("show 900201, season 1"), "{:?}", read.unreadable);
        assert!(read.unreadable[2].1.contains("not <show>-s<NN>.json"), "{:?}", read.unreadable);
    }

    /// T42-R11, Review Focus 1: `update_sessions` never writes over a file that does not read; that is the Err, naming
    /// the file, and nothing else of the call is written or deleted.
    #[test]
    fn a_foreign_file_under_sessions_is_never_written_over() {
        let tmp = Scratch::new("session-foreign");
        let store = store_in(&tmp.0);
        let left = session(900202, 1, "DISC-B", &[1]);
        store.update_sessions(&|_| vec![left.clone()]).unwrap();
        tmp.write("sessions/900201-s01.json", "another program's file");
        let error = store
            .update_sessions(&|_| vec![session(900201, 1, "DISC-A", &[1]), session(900203, 1, "DISC-C", &[1])])
            .unwrap_err();
        assert!(error.contains("900201-s01.json"), "{error}");
        let sessions = tmp.0.join("sessions");
        assert_eq!(fs::read_to_string(sessions.join("900201-s01.json")).unwrap(), "another program's file");
        assert!(!sessions.join("900203-s01.json").exists(), "all or nothing: no other session was written");
        assert!(sessions.join("900202-s01.json").exists(), "all or nothing: no session was deleted");
        assert_eq!(store.sessions().sessions, vec![left]);
    }

    /// T42-R11, T42-R13: `forget_session` deletes the file of a well-formed ID whether it reads or not.
    #[test]
    fn forget_deletes_a_file_that_does_not_read() {
        let tmp = Scratch::new("session-forget");
        let store = store_in(&tmp.0);
        tmp.write("sessions/900201-s01.json", "not JSON");
        store.update_sessions(&|_| vec![session(900202, 1, "DISC-B", &[1])]).unwrap();
        assert_eq!(store.forget_session("900201-s01"), Ok(true));
        assert_eq!(store.forget_session("900202-s01"), Ok(true));
        assert_eq!(store.forget_session("900202-s01"), Ok(false), "no such file is there now");
        let read = store.sessions();
        assert_eq!((read.sessions, read.unreadable), (vec![], vec![]));
    }

    /// T42-R13, Review Focus 2: an ID that is not of the form is refused and nothing beside `sessions/` is touched.
    #[test]
    fn forget_refuses_an_id_that_is_not_of_the_form() {
        let tmp = Scratch::new("session-forget-form");
        let store = store_in(&tmp.0);
        tmp.write("x.json", "beside the sessions folder");
        tmp.write("x", "beside the sessions folder");
        tmp.write("sessions/900201-s01.json.json", "{}");
        let twenty = format!("{}-s01", "9".repeat(20));
        for id in ["..\\x", "../x", "C:\\x", "", "900201-s01.json", twenty.as_str(), "900201-s1", "-s01", "900201-s"] {
            assert_eq!(store.forget_session(id), Ok(false), "{id:?}");
        }
        assert!(tmp.0.join("x.json").exists() && tmp.0.join("x").exists());
        assert!(tmp.0.join("sessions").join("900201-s01.json.json").exists());
    }
}
