//! The self-test (design parts 3.7, 9.4; Rulings S53, S79 to S81, RP-9): the MakeMKV check with the (version, licence
//! code) it records across restarts and what is known of MakeMKV's key (the set-up's plan, SU-R1), each tool's path,
//! version and where it was found, with mkvmerge, ffprobe and ffmpeg judged against their minimum versions (S80 as
//! amended by call 9 of pull request 6's notes, decision E1, Rulings T6-R4, T6-R5) and a tool whose version run did not
//! complete failing its check (the review of pull request #21 (X3)), the optical drives (EP-R18), the write, rename and
//! delete probe of the three roots and of `tv_root` when it is set (T42-R16), the TMDb token's check, the two webhooks'
//! connection checks (Ruling T4-R14), what a `retry` re-checks for a waiting job, the four rows about agent mode's menu
//! runtime (`selftest_menu`), and, last, whether Windows starts the engine at sign-in (EP-R18). Every run is recorded
//! capture-style under `<data>/selftest/` (design part 7.2). The owner thread runs none of this itself: it hands each
//! self-test and re-check to a thread of its own (design part 4.4).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime};

use lazymkv_clients::{authentication_url, user_agent, webhook_target, HttpTransport, TransportError, WebhookTarget};
use lazymkv_core::check_text::{CheckCode, CHECK_ROWS, ROOM_FOR_A_DISC};
use lazymkv_core::ipc::{share_credential, OutputStream, SelfTest, SelfTestCheck, WEBHOOK_SECRETS};
use lazymkv_core::job::{Event, State, Tool};
use lazymkv_core::plan::{Kind, Mode};
use lazymkv_core::record::JobRecord;
use lazymkv_core::settings::{configured_root, own_folder, same_path, version_triple, OwnFolder, Settings};
use lazymkv_core::toolver::{self, Standing};
use lazymkv_platform::shares::{host_of, share_of, share_secret_name, SESSION_ACCESS};
use lazymkv_platform::{
    hushed_alike, rename_no_replace, write_atomic, Autostart, Host, NoReach, ProcessGuard, Reach, SecretStore,
    ShareConnector, TaskKind, TaskState,
};
use lazymkv_tools::makemkv::{busy_with, BusyWith, Kill, EXIT_WAIT_PASSED, LISTING_PAST_LIMIT, LISTING_SILENT};
use lazymkv_tools::{
    find_tool, list_drives, run_recorded, save_debug_log, with_suffix, CancelToken, DriveListing, Found, LineAction,
    Limits, ToolCtx, ToolLocation,
};
use serde_json::{json, Value};

use crate::file_phase::PARTIAL_FOLDER;
use crate::menu_map::AgentSeam;
use crate::room::{with_room, RoomDesk};
use crate::selftest_menu::{menu_checks, MENU_CHECKS};
use crate::space::{
    extract_check, make_root, planned_check, planned_remux_promise, rip_check, rip_promise, staged_bytes,
    staged_remux_check, unreachable, volume_of, Promises, SpaceCheck,
};
use crate::steps::{bounded_writes, version_of};

/// The folder of the data folder the self-test records into (design part 7.2, S79).
const SELFTEST_DIR: &str = "selftest";
/// The file the recorded (version, licence code) lives in (RP-9).
const RECORDED_FILE: &str = "makemkv-check.json";
/// The MakeMKV check's run file outside a job (S79).
const DRIVE_LIST_FILE: &str = "drive-list.txt";
/// The root probe's file, and its name after the rename (spec 7).
const PROBE_FILE: &str = "lazymkv-selftest.probe";
const PROBE_RENAMED: &str = "lazymkv-selftest.probe.renamed";
/// The row of the work folder, the only one that warns of little room: a disc is copied there first.
const WORK_FOLDER: &str = "staging_root";
/// The rows of the folders, in the order in which they are looked at.
const FOLDER_ROWS: [&str; 4] = [WORK_FOLDER, "tuning_root", "movies_root", "tv_root"];
/// The row about MakeMKV's key, made together with MakeMKV's own (the set-up's plan, SU-R1).
const KEY_ROW: &str = "makemkv_key";
/// The row about the optical drives.
const DRIVE_ROW: &str = "drive";
/// The row that says whether Windows starts the engine at sign-in.
const START_ROW: &str = "start_at_sign_in";
/// The detail of a check that the check's cancel token kept from running.
const CANCELLED_UNRUN: &str = "the self-test was cancelled before this check ran";
/// The detail of the row `START_ROW` when the check's cancel token was raised while Task Scheduler was asked.
const CANCELLED_ASKING: &str = "the self-test was cancelled before Task Scheduler answered";
/// The detail of a folder's row when the check's cancel token was raised while the folder was looked at.
const CANCELLED_AT_FOLDER: &str = "the self-test was cancelled before the folder answered";
/// How often a check looks at its cancel token while it waits for a folder, for Task Scheduler or for a value that is
/// tried.
pub(crate) const CANCEL_LOOK: Duration = Duration::from_millis(50);
/// The detail of a check that has not run since the engine started (S80).
const NOT_CHECKED: &str = "not checked since the engine started";

/// Locks `mutex`, ignoring a poison a panicked thread left.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// MakeMKV's last check and the (version, licence code) it recorded (design part 3.7), kept in `file` across restarts
/// (RP-9). Def: T26. Use: T26.
pub(crate) struct MakeMkvState {
    /// The rows of the last MakeMKV check outside a job, `makemkvcon` and `makemkv_key`; None until one ran.
    pub last: Option<[SelfTestCheck; 2]>,
    /// The (version, licence code) the last listing recorded, None before the first.
    pub recorded: Option<(Option<String>, Option<u32>)>,
    /// The trial and the key at the last listing of this engine run, None before the first. It is in no file.
    pub seen_key: Option<SeenKey>,
    /// `<data>/selftest/makemkv-check.json`, or None to keep `recorded` in memory only.
    pub file: Option<PathBuf>,
}

/// How it stood with MakeMKV's key at a listing (the set-up's plan, SU-R4). It has no `Debug`, so that not even the
/// hash gets into a text.
pub(crate) struct SeenKey {
    /// MakeMKV said that its free trial runs.
    trial: bool,
    /// A hash of the stored key, to tell another one from it; None without a key. The key itself is not kept.
    key: Option<u64>,
}

impl SeenKey {
    /// An empty `key` is none.
    fn new(trial: bool, key: Option<&str>) -> SeenKey {
        let hash = |key: &str| {
            let mut hasher = DefaultHasher::new();
            key.hash(&mut hasher);
            hasher.finish()
        };
        SeenKey { trial, key: key.filter(|key| !key.is_empty()).map(hash) }
    }

    /// Whether a disc that failed at `before` for want of a key may be read now.
    fn helps_after(&self, before: &SeenKey) -> bool {
        (self.trial && !before.trial) || (self.key.is_some() && self.key != before.key)
    }
}

impl MakeMkvState {
    /// `file` is `<data>/selftest/makemkv-check.json`; `recorded` is read from it, `{"version":..,"licence":..}`,
    /// and stays None when it is absent or unreadable. Def: T26. Use: T26.
    pub(crate) fn open(data: &Path) -> MakeMkvState {
        let file = data.join(SELFTEST_DIR).join(RECORDED_FILE);
        let recorded = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).and_then(
            |value| {
                let version = match &value["version"] {
                    Value::String(version) => Some(version.clone()),
                    Value::Null => None,
                    _ => return None,
                };
                let licence = match &value["licence"] {
                    Value::Null => None,
                    other => Some(u32::try_from(other.as_u64()?).ok()?),
                };
                Some((version, licence))
            },
        );
        MakeMkvState { last: None, recorded, seen_key: None, file: Some(file) }
    }

    /// True when (version, licence) differs from a recorded one; records it, and rewrites `file` with write_atomic
    /// whenever `recorded` changes. A file that cannot be written keeps the new state in memory. True also when the
    /// trial began, or when a key was entered that was not there at the last listing of this engine run; a trial that
    /// ended or a key that was taken away helps no disc, and is only remembered (the set-up's plan, SU-R4). Def: T26.
    /// Use: T26.
    pub(crate) fn observe(
        &mut self,
        version: Option<String>,
        licence: Option<u32>,
        trial: bool,
        key: Option<&str>,
    ) -> bool {
        let now = SeenKey::new(trial, key);
        let helps = self.seen_key.as_ref().is_some_and(|before| now.helps_after(before));
        self.seen_key = Some(now);
        let seen = (version, licence);
        if self.recorded.as_ref() == Some(&seen) {
            return helps;
        }
        let changed = self.recorded.is_some() || helps;
        if let Some(file) = &self.file {
            let bytes = serde_json::to_vec(&json!({"version": seen.0, "licence": seen.1}));
            let parent = file.parent().unwrap_or_else(|| Path::new(""));
            let _ = bytes.map_err(io::Error::from).and_then(|bytes| {
                fs::create_dir_all(parent)?;
                write_atomic(file, &bytes)
            });
        }
        self.recorded = Some(seen);
        changed
    }
}

/// The engine's one `MakeMkvState` (S79), shared by the owner, the checks and every job's drive listing, with the flag
/// a changed (version, licence code), a new key or a trial that began raises until the owner takes it and delivers
/// MakeMkvChanged (design part 3.7). Def: T26. Use: T26.
pub(crate) struct MakeMkv {
    state: Mutex<MakeMkvState>,
    changed: AtomicBool,
    /// Each drive's name by its ID, as the last listing said it (the desktop app's engine part, task 2).
    names: Mutex<BTreeMap<String, String>>,
    /// Raised when `names` changed, until the owner takes it.
    named: AtomicBool,
}

impl MakeMkv {
    /// The shared state over `state` (S79). Def: T26. Use: T26.
    pub(crate) fn new(state: MakeMkvState) -> MakeMkv {
        let (changed, named) = (AtomicBool::new(false), AtomicBool::new(false));
        MakeMkv { state: Mutex::new(state), changed, names: Mutex::default(), named }
    }

    /// `MakeMkvState::observe` of a listing that printed a version; a change raises the flag (design part 3.7, S79). A
    /// listing with no version (a `makemkvcon` that started and died) says nothing about MakeMKV and is not observed,
    /// so it raises no change and leaves the recorded check alone (ruling at the final review). Def: T26. Use: T26
    /// (with every job's drive listing in steps.rs).
    pub(crate) fn observe(&self, version: Option<String>, licence: Option<u32>, trial: bool, key: Option<&str>) {
        if version.is_some() && lock(&self.state).observe(version, licence, trial, key) {
            self.changed.store(true, Ordering::SeqCst);
        }
    }

    /// Whether a change was observed since the last call, lowering the flag (design part 3.7). Def: T26. Use: T26.
    pub(crate) fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::SeqCst)
    }

    /// Takes the drives' names from a listing's `drives`, each DRV line's fields: the name is field 4 (`shown_name`),
    /// the drive's ID field 6, empty for a slot with no drive. A listing without a DRV line says nothing about the
    /// drives and changes nothing. Def: the desktop app's engine part, task 2. Use: the same (with every job's drive
    /// listing in steps.rs).
    pub(crate) fn drives_listed(&self, drives: &[Vec<String>]) {
        if drives.is_empty() {
            return;
        }
        let named = |fields: &Vec<String>| {
            let drive = fields.get(6).filter(|drive| !drive.is_empty())?;
            Some((drive.clone(), shown_name(fields.get(4)?)?))
        };
        let listed: BTreeMap<String, String> = drives.iter().filter_map(named).collect();
        let mut names = lock(&self.names);
        if *names != listed {
            *names = listed;
            self.named.store(true, Ordering::SeqCst);
        }
    }

    /// The name of `drive` in the last listing, None before the first one and for a drive it did not name. Def: the
    /// desktop app's engine part, task 2. Use: the same.
    pub(crate) fn drive_name(&self, drive: &str) -> Option<String> {
        lock(&self.names).get(drive).cloned()
    }

    /// Whether a listing changed the names since the last call, lowering the flag. Def: the desktop app's engine part,
    /// task 2. Use: the same.
    pub(crate) fn take_named(&self) -> bool {
        self.named.swap(false, Ordering::SeqCst)
    }

    /// The two rows of the last check marked busy, for a check that comes while a `makemkvcon` runs (design part 3.7,
    /// S80); without one, busy rows that are not ok, with `why`. A MakeMKV that is not the engine's own is `foreign`:
    /// then the row `makemkvcon` says so and fails, and its version and place stay as last seen (EP-R17). The key's row
    /// repeats its last answer also then.
    fn busy(&self, why: &str, foreign: Option<BusyWith>) -> [SelfTestCheck; 2] {
        let unknown = |name: &str| check(name, CheckCode::NotChecked, why.to_string());
        let last = lock(&self.state).last.clone();
        let [mut check, mut key] = last.unwrap_or_else(|| [Tool::Makemkvcon.as_str(), KEY_ROW].map(unknown));
        check.busy = true;
        key.busy = true;
        if let Some(with) = foreign {
            check.ok = false;
            check.code = match with {
                BusyWith::Window => CheckCode::MakemkvOpen,
                BusyWith::CommandLine => CheckCode::MakemkvBusy,
            };
        }
        [check, key]
    }

    /// Keeps `rows` as the last MakeMKV check.
    fn set_last(&self, rows: &[SelfTestCheck; 2]) {
        lock(&self.state).last = Some(rows.clone());
    }
}

/// The shortest last word of a drive's name that is taken for its serial number.
const SERIAL_LETTERS: usize = 6;

/// A drive's name as MakeMKV lists it, without the serial number at its end: a last word of `SERIAL_LETTERS` or more
/// characters, only letters and digits, with a digit among them. None for an empty name. Def: the desktop app's engine
/// part, task 2. Use: the same.
fn shown_name(field: &str) -> Option<String> {
    let name = field.trim();
    let serial = |word: &str| {
        word.len() >= SERIAL_LETTERS
            && word.chars().all(|letter| letter.is_ascii_alphanumeric())
            && word.chars().any(|letter| letter.is_ascii_digit())
    };
    let shown = match name.rsplit_once(' ') {
        Some((rest, last)) if serial(last) => rest.trim_end(),
        _ => name,
    };
    Some(shown.to_string()).filter(|shown| !shown.is_empty())
}

/// A check with its result in one word (EP-R14), not busy and every optional field None. It passes for the words that
/// hold no disc up. Def: T26. Changed: the desktop app's engine part, task 9.
pub(crate) fn check(name: &str, code: CheckCode, detail: String) -> SelfTestCheck {
    let ok = matches!(
        code,
        CheckCode::Ok
            | CheckCode::SessionLogin
            | CheckCode::LittleRoom
            | CheckCode::SwitchedOff
            | CheckCode::ModeOff
            | CheckCode::NoKey
            | CheckCode::Trial
    );
    SelfTestCheck {
        name: name.to_string(),
        ok,
        detail,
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

/// `check`, passing whatever its word: for a value that is not set and need not be. Def: the desktop app's engine
/// part, task 9. Use: the same.
pub(crate) fn check_passing(name: &str, code: CheckCode, detail: String) -> SelfTestCheck {
    SelfTestCheck { ok: true, ..check(name, code, detail) }
}

/// The check of `name` before it ran (S80): not ok, not busy, every optional field None. Def: T26. Use: T26.
pub(crate) fn not_checked(name: &str) -> SelfTestCheck {
    check(name, CheckCode::NotChecked, NOT_CHECKED.to_string())
}

/// The row `makemkv_key` when the row `makemkvcon`, `makemkv`, says why nothing is known of the key.
fn unknown_key(makemkv: &SelfTestCheck) -> SelfTestCheck {
    check(KEY_ROW, CheckCode::NotChecked, format!("nothing is known of MakeMKV's key: {}", makemkv.detail))
}

/// The self-test a start shows until the first `run_selftest` (S80): `makemkv`, the two rows of the check at start,
/// then the other rows of `CHECK_ROWS`, `not_checked`. Def: T26. Use: T26.
pub(crate) fn first_selftest(makemkv: [SelfTestCheck; 2]) -> SelfTest {
    let others = CHECK_ROWS[makemkv.len()..].iter().map(|name| not_checked(name));
    SelfTest { checks: makemkv.into_iter().chain(others).collect(), finished_unix: None }
}

/// MakeMKV's message that this version has passed its time limit.
const PAST_ITS_TIME: u32 = 5021;

/// The word of the row `makemkv_key` after a whole drive listing (the set-up's plan, SU-R2): `licence` is the code of
/// its message about the key, one of `LICENCE_CODES`, `trial` says that the free trial runs, and `stored` that there is
/// a key. A listing names a key that is missing or refused only if MakeMKV does, so `Ok` means that there is a key, not
/// that MakeMKV accepts it. A version that has passed its time limit says nothing about the key.
fn key_code(licence: Option<u32>, trial: bool, stored: bool) -> CheckCode {
    match licence {
        Some(PAST_ITS_TIME) => CheckCode::NotChecked,
        // The trial is over.
        Some(5052 | 5055) if !stored => CheckCode::TrialOver,
        // Shareware, and the trial has not begun.
        Some(5053) if !stored => CheckCode::NoKey,
        Some(_) => CheckCode::LicenceRefused,
        None if trial => CheckCode::Trial,
        None if stored => CheckCode::Ok,
        None => CheckCode::NoKey,
    }
}

/// Whether a self-test of the rows `names` makes the rows `makemkvcon` and `makemkv_key`: they are one look, so who
/// asks for one gets both. Def and use: the set-up's plan, task 1.
pub(crate) fn rows_ask_makemkv(names: &[String]) -> bool {
    [Tool::Makemkvcon.as_str(), KEY_ROW].into_iter().any(|row| has_row(names, row))
}

/// Whether a self-test of the rows `names` has `row`: without a name it has all. Def: the desktop app's engine part,
/// task 11. Use: the same.
fn has_row(names: &[String], row: &str) -> bool {
    names.is_empty() || names.iter().any(|name| name == row)
}

/// Whether a self-test of the rows `names` runs MakeMKV's drive listing: `drive` is held against it. Def: the desktop
/// app's engine part, task 11. Use: the same.
pub(crate) fn rows_list_drives(names: &[String]) -> bool {
    rows_ask_makemkv(names) || has_row(names, DRIVE_ROW)
}

/// The three folders the engine looks at after a start (EP-R24), those that are set, each as its row and the folder, in
/// the order in which a message names them. Def: the desktop app's engine part, task 13. Use: the same.
pub(crate) fn set_folders(settings: &Settings) -> Vec<(String, String)> {
    let folders =
        [("movies_root", &settings.movies_root), ("tv_root", &settings.tv_root), (WORK_FOLDER, &settings.staging_root)];
    let set = |(name, root): (&str, &Option<String>)| {
        configured_root(root.as_deref()).map(|root| (name.to_string(), root.to_string()))
    };
    folders.into_iter().filter_map(set).collect()
}

/// Whether the row of a folder says that the folder does not open or that nothing can be saved in it. A check that did
/// not run says neither. Every word is named, so that a new one asks for its answer. Def: the desktop app's engine
/// part, task 13. Use: the same.
pub(crate) fn folder_closed(row: &SelfTestCheck) -> bool {
    let closed = match row.code {
        CheckCode::Ok
        | CheckCode::LittleRoom
        | CheckCode::SessionLogin
        | CheckCode::Cancelled
        | CheckCode::NotChecked => false,
        CheckCode::NotFound
        | CheckCode::NotRun
        | CheckCode::BelowMinimum
        | CheckCode::NoKey
        | CheckCode::Trial
        | CheckCode::TrialOver
        | CheckCode::Outdated
        | CheckCode::MakemkvOpen
        | CheckCode::MakemkvBusy
        | CheckCode::LicenceRefused
        | CheckCode::NotSet
        | CheckCode::SwitchedOff
        | CheckCode::ModeOff
        | CheckCode::Missing
        | CheckCode::NotAPath
        | CheckCode::NoAnswer
        | CheckCode::AsksLogin
        | CheckCode::LoginRefused
        | CheckCode::LoginBlocked
        | CheckCode::OtherLogin
        | CheckCode::NoAccess
        | CheckCode::NoWrite
        | CheckCode::InsideLazymkv
        | CheckCode::HoldsLazymkv
        | CheckCode::Overlaps
        | CheckCode::KeyRefused
        | CheckCode::ShortKey
        | CheckCode::NotAnAddress
        | CheckCode::NoDrive
        | CheckCode::DriveUnseen
        | CheckCode::NoTask
        | CheckCode::TaskOff
        | CheckCode::Failed
        | CheckCode::Other => true,
    };
    closed && !row.ok
}

/// The self-test's `drive` row (EP-R18): `windows` holds the letters of the optical drives as Windows lists them, and
/// `makemkv` those that MakeMKV's drive listing named in the same self-test (`listed_letters`). One that both name is
/// enough, since Windows also calls a mounted disc image a drive, and only those count then. Without a whole listing
/// Windows' list decides alone. `found` holds the letters, as `D:, E:`. Def: the desktop app's engine part, task 10.
/// Use: the same.
fn drive_check(windows: &[String], makemkv: Option<&[String]>) -> SelfTestCheck {
    if windows.is_empty() {
        return check(DRIVE_ROW, CheckCode::NoDrive, "Windows lists no optical drive".to_string());
    }
    let all = windows.join(", ");
    let (code, found, makemkvs) = match makemkv {
        None => (CheckCode::Ok, all.clone(), "there is no whole listing of MakeMKV to compare".to_string()),
        Some(listed) => {
            let both: Vec<&str> = windows.iter().filter(|drive| listed.contains(drive)).map(String::as_str).collect();
            if both.is_empty() {
                (CheckCode::DriveUnseen, all.clone(), "MakeMKV lists none of them".to_string())
            } else {
                (CheckCode::Ok, both.join(", "), format!("MakeMKV lists {}", both.join(", ")))
            }
        }
    };
    SelfTestCheck { found: Some(found), ..check(DRIVE_ROW, code, format!("Windows lists {all}; {makemkvs}")) }
}

/// The letters of the drives that `listing` named, without the slots that have none. None unless the listing says which
/// drives there are: it printed its final message and at least one drive line. A `makemkvcon` that was ended before,
/// or that started and died, says nothing about the drives. Def: the desktop app's engine part, task 10. Use: the same.
fn listed_letters(listing: &DriveListing) -> Option<Vec<String>> {
    let drives = &listing.summary.drives;
    let letter = |fields: &Vec<String>| fields.get(6).filter(|drive| !drive.is_empty()).cloned();
    (listing.ended && !drives.is_empty()).then(|| drives.iter().filter_map(letter).collect())
}

/// The self-test's `start_at_sign_in` row (EP-R18): how the engine's task stands in Windows' Task Scheduler. An answer
/// that did not come is `Failed` with its text, never a missing task. It can take as long as a few runs of a program.
/// Def: the desktop app's engine part, task 10. Use: the same.
fn start_check(autostart: &dyn Autostart) -> SelfTestCheck {
    let (code, detail) = match autostart.state(TaskKind::Engine) {
        Ok(TaskState::Ready) => (CheckCode::Ok, "the engine's task is there and switched on".to_string()),
        Ok(TaskState::Off) => {
            (CheckCode::TaskOff, "the engine's task is there, but it does not start at sign-in".to_string())
        }
        Ok(TaskState::Missing) => (CheckCode::NoTask, "Task Scheduler has no task for the engine".to_string()),
        Err(error) => (CheckCode::Failed, error),
    };
    check(START_ROW, code, detail)
}

/// The serde spelling of `found`, as the check's `found` shows it (design part 9.2).
pub(crate) fn found_text(found: Found) -> Option<String> {
    serde_json::to_value(found).ok().and_then(|value| value.as_str().map(str::to_string))
}

/// Whether a MSG:1005 version is below `minimum` (design part 3.7, spec 9.1); an unreadable one is not. Def: T26.
/// Use: T26.
pub(crate) fn below_minimum(version: &str, minimum: &str) -> bool {
    matches!((version_of(version), version_triple(minimum)), (Some(have), Some(need)) if have < need)
}

/// A found tool's word and detail (S80 as amended by call 9, decision E1, Ruling T6-R5): `<tool> <version>` at or
/// above `minimum` or with no minimum; `<tool> is version <version>, below the minimum <minimum>`, `BelowMinimum`; and,
/// `Ok`, `<tool> <version>; the version could not be judged against the minimum <minimum>` for a version
/// `toolver::release_number` cannot read, `<tool> printed no version; it could not be judged against the minimum
/// <minimum>` for no version, or `<tool> printed no version` for no version and no minimum. Def: T6-2. Use: T6-2.
pub(crate) fn judged(name: &str, version: Option<&str>, minimum: Option<&str>) -> (CheckCode, String) {
    let Some(minimum) = minimum else {
        return match version {
            Some(version) => (CheckCode::Ok, format!("{name} {version}")),
            None => (CheckCode::Ok, format!("{name} printed no version")),
        };
    };
    let Some(version) = version else {
        let detail = format!("{name} printed no version; it could not be judged against the minimum {minimum}");
        return (CheckCode::Ok, detail);
    };
    match toolver::standing(version, minimum) {
        Standing::AtLeast => (CheckCode::Ok, format!("{name} {version}")),
        Standing::Below => {
            (CheckCode::BelowMinimum, format!("{name} is version {version}, below the minimum {minimum}"))
        }
        Standing::Unreadable => {
            (CheckCode::Ok, format!("{name} {version}; the version could not be judged against the minimum {minimum}"))
        }
    }
}

/// The version a tool prints (design part 9.2): the word after "mkvmerge v", "ffprobe version " or "ffmpeg version "
/// on stdout's first line, or for java the text between the first two `"` of stderr's first line; None otherwise.
/// Def: T26. Use: T26.
pub(crate) fn version_in(tool: Tool, stdout: &str, stderr: &str) -> Option<String> {
    let first = |text: &str| text.lines().next().unwrap_or_default().to_string();
    let after = |line: String, marker: &str| {
        let rest = &line[line.find(marker)? + marker.len()..];
        let word = rest.split_whitespace().next()?;
        Some(word.to_string())
    };
    match tool {
        Tool::Mkvmerge => after(first(stdout), "mkvmerge v"),
        Tool::Ffprobe => after(first(stdout), "ffprobe version "),
        Tool::Ffmpeg => after(first(stdout), "ffmpeg version "),
        Tool::Java => {
            let line = first(stderr);
            let mut parts = line.split('"').skip(1);
            let inside = parts.next()?;
            parts.next().map(|_| inside.to_string())
        }
        Tool::Makemkvcon => None,
    }
}

/// How a tool's version run ended (design part 9.2; the review of pull request #21 (X3)). Def: T26, the review of
/// pull request #21 (X3). Use: T26.
#[derive(Debug, PartialEq)]
pub(crate) enum VersionRun {
    /// The run completed, whatever its exit code, and `version_in` read this version from it, or none.
    Completed(Option<String>),
    /// The run could not be recorded or the program could not start: the error's text.
    NotRun(String),
    /// `limits.header` passed and the run was killed.
    PastLimit,
    /// The check's cancel token ended the run.
    Cancelled,
}

/// The arguments of `tool`'s version run: `--version` for mkvmerge, `-version` for the others. Def: T35-12.
/// Use: T35-12.
pub(crate) fn version_args(tool: Tool) -> Vec<String> {
    let flag = if tool == Tool::Mkvmerge { "--version" } else { "-version" };
    vec![flag.to_string()]
}

/// Runs `<program> --version` (mkvmerge) or `-version` (ffprobe, ffmpeg, java) under `limits.header`, recorded at
/// `out` (`<data>/selftest/<tool>-version.txt`, design part 7.2): a run that completed, whatever its exit code, is
/// read with `version_in`; a run that could not be recorded or started, one the header limit killed and one the
/// cancel token ended are each told apart, with no version (the review of pull request #21 (X3)). Def: T26.
/// Use: T26.
pub(crate) fn tool_version(ctx: &ToolCtx, tool: Tool, program: &Path, out: &Path) -> VersionRun {
    let ran = run_recorded(ctx, program, &version_args(tool), out, Some(ctx.limits.header), false, &mut |_| {
        LineAction::Continue
    });
    let run = match ran {
        Ok(run) => run,
        Err(error) => return VersionRun::NotRun(error.to_string()),
    };
    if run.cancelled {
        return VersionRun::Cancelled;
    }
    if run.timed_out {
        return VersionRun::PastLimit;
    }
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = fs::read(with_suffix(out, ".stderr")).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    VersionRun::Completed(version_in(tool, &stdout, &stderr.unwrap_or_default()))
}

/// A found tool's word, detail and version from its version run (S80 as amended by call 9, Ruling T6-R5; the review
/// of pull request #21 (X3)): a completed run is `judged` against `minimum` and keeps the version it printed; a run
/// that did not complete fails and has no version, with `<tool> could not run: <error>` when it could not be
/// recorded or started, `<tool> did not finish its version run within the header limit and was killed` when
/// `limits.header` killed it, and `the version run was cancelled` when the check's cancel token ended it, as the
/// MakeMKV check words its listing's. Def: T26, the review of pull request #21 (X3). Use: T26.
pub(crate) fn version_check(
    name: &str,
    run: VersionRun,
    minimum: Option<&str>,
) -> (CheckCode, String, Option<String>) {
    match run {
        VersionRun::Completed(version) => {
            let (code, detail) = judged(name, version.as_deref(), minimum);
            (code, detail, version)
        }
        VersionRun::NotRun(error) => (CheckCode::NotRun, format!("{name} could not run: {error}"), None),
        VersionRun::PastLimit => {
            let detail = format!("{name} did not finish its version run within the header limit and was killed");
            (CheckCode::NotRun, detail, None)
        }
        VersionRun::Cancelled => (CheckCode::Cancelled, "the version run was cancelled".to_string(), None),
    }
}

/// Sentence 16 when `run` read a version of `tool` below its minimum (T35-R20): `<tool> is version <version>, below
/// the minimum <minimum>`, the self-test's words (`judged`). No version, one that cannot be read, a run that did not
/// complete and a tool with no minimum (makemkvcon, java) give None. Def: T35-12. Use: T35-12.
pub(crate) fn below_its_minimum(tool: Tool, run: &VersionRun) -> Option<String> {
    let VersionRun::Completed(Some(version)) = run else {
        return None;
    };
    let minimum = toolver::minimum(tool)?;
    let (code, detail) = judged(tool.as_str(), Some(version), Some(minimum));
    (code == CheckCode::BelowMinimum).then_some(detail)
}

/// A tool file's size and modification time, which say whether it changed since it was judged.
type Stamp = (u64, Option<SystemTime>);

/// The stamp of the file at `path`, None when it cannot be read.
fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// The engine's memory of judged tool files (T35-R20, ruling T35-E11): for each file of mkvmerge, ffprobe or ffmpeg
/// whose version ran in this engine run, its stamp then and sentence 16 when the version was below the minimum. One
/// value is made where the engine starts and shared by the steps (`RealSteps`) and the checks (`CheckEnv`), so a file
/// is judged once per engine run, and again when its size or time changes. A check of a waiting job runs the version
/// again and replaces the entry. Def: T35-12. Use: T35-12.
#[derive(Default)]
pub(crate) struct JudgedTools {
    files: Mutex<BTreeMap<PathBuf, (Stamp, Option<String>)>>,
}

impl JudgedTools {
    /// What the memory holds of the file at `path` while its stamp is unchanged: Some(sentence 16) for a version below
    /// the minimum, Some(None) for one that holds nothing; None when the file was not judged or changed since. Reads
    /// the file's stamp and runs nothing, so the owner thread may ask it. Def: T35-12. Use: T35-12.
    pub(crate) fn remembered(&self, path: &Path) -> Option<Option<String>> {
        let now = stamp(path)?;
        let files = lock(&self.files);
        let (then, below) = files.get(path)?;
        (*then == now).then(|| below.clone())
    }

    /// Judges `tool`'s file at `path` by `run`, its version run, and returns the run. The stamp is read before the run.
    /// A run that completed or that the header limit killed replaces the memory's entry. A run that could not run
    /// removes the entry, since a failed run holds nothing (T35-R20), so an earlier "below" no longer holds the job.
    /// A cancelled run says nothing of the file and leaves the entry, and a tool with no minimum is never kept.
    /// Def: T35-12. Use: T35-12.
    pub(crate) fn judge(&self, tool: Tool, path: &Path, run: impl FnOnce() -> VersionRun) -> VersionRun {
        let before = stamp(path);
        let run = run();
        match (&run, before, toolver::minimum(tool)) {
            (_, _, None) | (VersionRun::Cancelled, _, _) => {}
            (VersionRun::NotRun(_), _, _) | (_, None, _) => {
                lock(&self.files).remove(path);
            }
            (_, Some(before), Some(_)) => {
                lock(&self.files).insert(path.to_path_buf(), (before, below_its_minimum(tool, &run)));
            }
        }
        run
    }
}

/// The word of a folder that takes no write, rename or delete: only a refused access is `NoWrite`, and for any other
/// error `detail` says what it was.
pub(crate) fn no_write(error: &io::Error) -> CheckCode {
    match error.kind() {
        io::ErrorKind::PermissionDenied => CheckCode::NoWrite,
        _ => CheckCode::Failed,
    }
}

/// Err once the check that asked for the file calls has given them up; nobody then reads the word or the text.
pub(crate) fn still_wanted(given_up: &dyn Fn() -> bool) -> Result<(), (CheckCode, String)> {
    if given_up() {
        return Err((CheckCode::NoAnswer, "given up".to_string()));
    }
    Ok(())
}

/// The write, rename and delete probe of spec 7 in `dir`: `lazymkv-selftest.probe` written, renamed with
/// `rename_no_replace` and deleted; Err is the word and the sentence of the step that failed. Once `given_up` it writes
/// and renames nothing more, and removes nothing but what it wrote itself. A file that it could make and not write to
/// the end, as on a full disk, is its own too. The files have the same names in every check, so only one may run in a
/// folder (`Folders`).
fn probe(dir: &Path, given_up: &dyn Fn() -> bool) -> Result<(), (CheckCode, String)> {
    probe_with(dir, given_up, |file| file.write_all(b"lazymkv self-test\n"))
}

/// `probe` with the writing of its file, so that a test can have a full disk. Def: the desktop app's engine part, the
/// fixes after the last review. Use: `probe`.
fn probe_with(
    dir: &Path,
    given_up: &dyn Fn() -> bool,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> Result<(), (CheckCode, String)> {
    let at = |path: &Path, error: io::Error| (no_write(&error), format!("{}: {error}", path.display()));
    let (probe, renamed) = (dir.join(PROBE_FILE), dir.join(PROBE_RENAMED));
    still_wanted(given_up)?;
    // An earlier check may have been unable to remove it.
    let _ = fs::remove_file(&renamed);
    still_wanted(given_up)?;
    let mut file = fs::File::create(&probe).map_err(|error| at(&probe, error))?;
    let written = write(&mut file).map_err(|error| at(&probe, error));
    // Windows keeps the name of a removed file until the file is closed.
    drop(file);
    let moved = written
        .and_then(|()| still_wanted(given_up))
        .and_then(|()| rename_no_replace(&probe, &renamed).map_err(|error| at(&renamed, error)));
    if let Err(refused) = moved {
        let _ = fs::remove_file(&probe);
        return Err(refused);
    }
    fs::remove_file(&renamed).map_err(|error| at(&renamed, error))
}

/// What a look at a folder may make there, and where it puts the probe's file. Def: the desktop app's engine part, task
/// 12. Use: the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// The work folder or the tuning folder: made when only its last folder is missing.
    Own,
    /// A library: the file goes into its partial folder, which is made, and the library never.
    Library,
    /// A folder that is only tried: the file goes into the folder itself, and no folder is made.
    Tried,
}

/// `probe` in `dir`, which is `root` itself or the partial folder of a library, with what `place` lets it make. Err is
/// the word and the sentence of what failed. Once `given_up` it makes nothing more.
fn write_in(
    root: &str,
    dir: &Path,
    place: Place,
    given_up: &dyn Fn() -> bool,
) -> Result<(), (CheckCode, String)> {
    // A folder that this account may not even look at is there.
    let not_there = |detail: String| match fs::metadata(root) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => (CheckCode::NoAccess, detail),
        _ => (CheckCode::Missing, detail),
    };
    // This look can be the call that hangs, so `given_up` is asked after it.
    let there = Path::new(root).is_dir();
    still_wanted(given_up)?;
    if place == Place::Own {
        make_root(root).map_err(not_there)?;
    } else if !there {
        return Err(not_there(format!("{root} is not a folder")));
    }
    if place == Place::Library {
        if let Err(error) = fs::create_dir(dir) {
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err((no_write(&error), format!("{}: {error}", dir.display())));
            }
        }
    }
    probe(dir, given_up)
}

/// Who works on the files of which folder: one work at a time in one folder. A call that hangs outlives its limit and
/// can come back while a newer check of the same folder is at work; without a turn of its own each would take away what
/// the other has just made. Works in other folders never wait for each other. Every clone of `CheckEnv` shares one of
/// these. Def: the desktop app's engine part, task 12. Use: `in_folder`.
#[derive(Default)]
pub(crate) struct Folders {
    works: Mutex<Works>,
    /// Told each time a work ends.
    ended: Condvar,
}

/// The works that run or wait, in the order they came. An entry goes with its work, so no folder's name stays.
#[derive(Default)]
struct Works {
    /// The number of the next work.
    next: u64,
    /// Each work's number and the name of its folder.
    line: Vec<(u64, String)>,
}

/// A work's turn in its folder, until it is dropped.
pub(crate) struct Turn<'a> {
    folders: &'a Folders,
    number: u64,
}

impl Folders {
    /// Waits until every earlier work in the folder `name` has ended, for as long as that takes: only a thread that its
    /// caller can leave behind may ask. Names are compared as `same_path` does. Def and use: as `Folders`.
    pub(crate) fn turn(&self, name: &str) -> Turn<'_> {
        let mut works = lock(&self.works);
        let number = works.next;
        works.next += 1;
        works.line.push((number, name.to_string()));
        let earlier = |works: &mut Works| {
            let mut before = works.line.iter().take_while(|(other, _)| *other != number);
            before.any(|(_, folder)| same_path(folder, name))
        };
        drop(self.ended.wait_while(works, earlier).unwrap_or_else(PoisonError::into_inner));
        Turn { folders: self, number }
    }

    /// How many works run or wait.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        lock(&self.works).line.len()
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        lock(&self.folders.works).line.retain(|(number, _)| *number != self.number);
        self.folders.ended.notify_all();
    }
}

/// Why a share did not answer in this self-test, by its volume key: the text of `reach`, and the reason when the
/// connector gives one. Def: the desktop app's engine part, task 9. Use: the same.
pub(crate) type Down = BTreeMap<String, (String, Option<NoReach>)>;

/// The word of a root whose share or drive did not open (EP-R16).
pub(crate) fn no_reach_word(why: NoReach) -> CheckCode {
    match why {
        NoReach::NoAnswer => CheckCode::NoAnswer,
        NoReach::NoShare => CheckCode::Missing,
        NoReach::AsksLogin => CheckCode::AsksLogin,
        NoReach::LoginRefused => CheckCode::LoginRefused,
        NoReach::LoginBlocked => CheckCode::LoginBlocked,
        NoReach::OtherLogin => CheckCode::OtherLogin,
        NoReach::NoAccess => CheckCode::NoAccess,
        NoReach::Other => CheckCode::Failed,
    }
}

/// The `\\server\share` that holds `root`: from its own text, or else the volume the connector names for it. Asks no
/// share.
fn share_holding(shares: &dyn ShareConnector, root: &str) -> Option<String> {
    share_of(root).or_else(|| share_of(&shares.volume(root)?))
}

/// Whether `root` is open only until the next restart: through this session's access, while lazymkv has no login of
/// its own for `share`.
fn until_restart(shares: &dyn ShareConnector, secrets: &dyn SecretStore, root: &str, share: &str) -> bool {
    let stored = || secrets.get(&share_secret_name(share)).is_some_and(|value| share_credential(&value).is_ok());
    shares.access(root) == Some(SESSION_ACCESS) && !stored()
}

/// The write, rename and delete probe of spec 7 in `root` (in `<root>/.lazymkv-partial` when `library`). Changed:
/// `reach` first (spec 13, "each root reachable"; Ruling W15), then `make_root` for staging and tuning, then the probe.
/// `down` maps a volume key to why its share did not answer earlier in the same self-test: a root on a volume that
/// already did not answer takes that answer without asking again (review round 1 of pull request 3, R36), and a
/// root whose share does not answer adds its volume. Only failures are kept, so a volume that answered is asked again
/// for each root and a share that drops between two checks is still seen; a root with no volume is always asked.
/// A root that does not answer fails with `<root> is unreachable: <why>`, `space.rs`' wording. A staging or tuning
/// root is made when only its last folder is missing (design part 6.2), and fails with `make_root`'s text otherwise.
/// A library root that is not a folder fails with `<root> is not a folder`, and only the partial folder inside an
/// existing root is made, so a mistyped or unmounted root never passes or leaves a folder behind (ruling at the final
/// review). Def: T26, T3-17, its `down` PR #14 review round 1 (R36). Use: T26, T3-17.
///
/// Since the desktop app's engine part, task 9, the row says its word (EP-R14 to EP-R16), and its computer from the
/// root's own text, so also when nothing answered. The calls on the folder's files run on a thread of their own under
/// the shares' limit, because the share of a computer that was just switched off can hang there after `reach`; one that
/// passes the limit counts as a share that did not answer, and then writes nothing more (`bounded_writes`). A folder on
/// a share is `Missing` only while the share still answers, since Windows says "not found" of a share that has just
/// gone, too. A root that passed says its free room, and warns of an access that ends with the next restart or, for
/// the work folder, of little room. Once `cancel` is raised nobody waits for the row any more, and a call that comes
/// back after it changes nothing either.
#[allow(clippy::too_many_arguments)]
pub(crate) fn root_check(
    name: &str,
    root: Option<&str>,
    library: bool,
    shares: &Arc<dyn ShareConnector>,
    secrets: &dyn SecretStore,
    folders: &Arc<Folders>,
    down: &mut Down,
    cancel: &CancelToken,
) -> SelfTestCheck {
    let Some(root) = root else {
        return check(name, CheckCode::NotSet, format!("{name} is unset"));
    };
    let place = if library { Place::Library } else { Place::Own };
    let cancel = cancel.clone();
    folder_check(name, root, place, shares, secrets, folders, down, move || cancel.is_cancelled())
}

/// `root_check` of the folder `root`, with what `place` lets it make. `over` is `in_folder`'s. Def: the desktop app's
/// engine part, task 12. Use: `root_check`, `CheckEnv::check_value`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn folder_check(
    name: &str,
    root: &str,
    place: Place,
    shares: &Arc<dyn ShareConnector>,
    secrets: &dyn SecretStore,
    folders: &Arc<Folders>,
    down: &mut Down,
    over: impl Fn() -> bool + Send + 'static,
) -> SelfTestCheck {
    let dir = if place == Place::Library { Path::new(root).join(PARTIAL_FOLDER) } else { PathBuf::from(root) };
    let (at, to) = (root.to_string(), dir.clone());
    let written =
        in_folder(name, root, shares, folders, down, over, move |given_up| write_in(&at, &to, place, given_up));
    if let Err(row) = written {
        return row;
    }
    let free_bytes = shares.free_bytes(root).ok();
    let little = name == WORK_FOLDER && free_bytes.is_some_and(|free| free < ROOM_FOR_A_DISC);
    let code = match share_holding(shares.as_ref(), root) {
        Some(share) if until_restart(shares.as_ref(), secrets, root, &share) => CheckCode::SessionLogin,
        _ if little => CheckCode::LittleRoom,
        _ => CheckCode::Ok,
    };
    let detail = format!("{} takes a write, a rename and a delete", dir.display());
    SelfTestCheck { free_bytes, ..folder_row(shares.as_ref(), name, root, code, detail) }
}

/// The row `name` about the folder `root`, with the computer that `root` names. It asks no share. Def: the desktop
/// app's engine part, task 12. Use: the same.
pub(crate) fn folder_row(
    shares: &dyn ShareConnector,
    name: &str,
    root: &str,
    code: CheckCode,
    detail: String,
) -> SelfTestCheck {
    SelfTestCheck {
        path: Some(root.to_string()),
        host: share_holding(shares, root).as_deref().and_then(host_of),
        ..check(name, code, detail)
    }
}

/// The row `name` of a folder that lies in one of lazymkv's `own` or holds one, None for any other. It goes by the name
/// alone and asks neither a disk nor a share. Def: the installer's small protections. Use: the self-test's rows of the
/// folders (SP-E6), `CheckEnv::check_value` and `CheckEnv::make_folder`.
pub(crate) fn own_folder_row(
    shares: &dyn ShareConnector,
    own: &[String],
    name: &str,
    root: &str,
) -> Option<SelfTestCheck> {
    let (code, detail) = match own_folder(root, own)? {
        OwnFolder::Inside(mine) => {
            (CheckCode::InsideLazymkv, format!("{root} is inside lazymkv's own folder {mine}"))
        }
        OwnFolder::Holds(mine) => (CheckCode::HoldsLazymkv, format!("{root} holds lazymkv's own folder {mine}")),
    };
    Some(folder_row(shares, name, root, code, detail))
}

/// `work` on the files of the folder `root`, once its share or its drive has answered: what every look at a folder has
/// in common, as `root_check` says it, with `down` as there. `work` runs under the shares' limit, in its turn among the
/// works in this folder (`Folders`), and has the turn until it ends. It is given the question whether it was given up,
/// to ask right before each change: by this limit (`bounded_writes`), or by whoever asked for the whole check (`over`).
/// Err is the whole row of what failed. Def: the desktop app's engine part, task 12. Use: `folder_check`,
/// `CheckEnv::make_folder`.
pub(crate) fn in_folder(
    name: &str,
    root: &str,
    shares: &Arc<dyn ShareConnector>,
    folders: &Arc<Folders>,
    down: &mut Down,
    over: impl Fn() -> bool + Send + 'static,
    work: impl FnOnce(&dyn Fn() -> bool) -> Result<(), (CheckCode, String)> + Send + 'static,
) -> Result<(), SelfTestCheck> {
    let row = |code: CheckCode, detail: String| folder_row(shares.as_ref(), name, root, code, detail);
    let volume = shares.volume(root);
    let known = volume.as_ref().and_then(|key| down.get(key)).cloned();
    let ask = || match shares.reach(root) {
        Reach::Reachable => None,
        Reach::Unreachable(why) => Some((why, shares.refusal(root))),
    };
    let mut closed = |(why, reason): (String, Option<NoReach>)| {
        let code = match reason {
            Some(reason) => no_reach_word(reason),
            // Neither a drive's folder nor a share's.
            None if volume.is_none() => CheckCode::NotAPath,
            None => CheckCode::Failed,
        };
        let detail = format!("{root} is unreachable: {why}");
        if let Some(key) = &volume {
            down.entry(key.clone()).or_insert((why, reason));
        }
        row(code, detail)
    };
    let refused = known.or_else(|| {
        // Someone may have let the account in since the last check, whose sentence asked for it.
        shares.ask_again(root);
        ask()
    });
    if let Some(refused) = refused {
        return Err(closed(refused));
    }
    let (folders, at) = (Arc::clone(folders), root.to_string());
    let in_turn = move |given_up: &dyn Fn() -> bool| {
        let given_up = || given_up() || over();
        let _turn = folders.turn(&at);
        still_wanted(&given_up)?;
        work(&given_up)
    };
    match bounded_writes(shares, Path::new(root), root, move |given_up| Ok(in_turn(given_up))) {
        Ok(Ok(())) => Ok(()),
        Ok(Err((code, detail))) => {
            let on_a_share = share_holding(shares.as_ref(), root).is_some();
            let gone = if code == CheckCode::Missing && on_a_share { ask() } else { None };
            Err(gone.map_or_else(|| row(code, detail), closed))
        }
        Err(silent) => {
            if let Some(key) = volume {
                down.insert(key, (silent.message.clone(), Some(NoReach::NoAnswer)));
            }
            Err(row(CheckCode::NoAnswer, silent.message))
        }
    }
}

/// The detail of the `tv_root` check when `tv_root` is not set: the check passes, as an unset webhook does, because a
/// TV disc is held until it is set (T42-R16, sentence 7). Def: phase 4 pull request 2.
pub(crate) const TV_ROOT_NOT_SET: &str = "tv_root is not set; a TV disc is held until it is";

/// The self-test's check of `tv_root` (T42-R16): set, `root_check` probes it as a library root, inside its
/// `.lazymkv-partial` (sentence 6); unset, it passes with `TV_ROOT_NOT_SET` and asks nothing of a share.
/// Def: phase 4 pull request 2.
pub(crate) fn tv_root_check(
    root: Option<&str>,
    shares: &Arc<dyn ShareConnector>,
    secrets: &dyn SecretStore,
    folders: &Arc<Folders>,
    down: &mut Down,
    cancel: &CancelToken,
) -> SelfTestCheck {
    match root {
        Some(_) => root_check("tv_root", root, true, shares, secrets, folders, down, cancel),
        None => check_passing("tv_root", CheckCode::NotSet, TV_ROOT_NOT_SET.to_string()),
    }
}

/// The detail of the `tuning_root` check when it is not set and no tuning evidence is kept (KP3-E10).
pub(crate) const TUNING_ROOT_NOT_NEEDED: &str = "not set, and not needed: no tuning evidence is kept";

/// The self-test's check of `tuning_root` (KP3-E10): `root_check` as an engine folder, but when it is not set and
/// `evidence`, the setting `keep_tuning_evidence`, is off, it passes with `TUNING_ROOT_NOT_NEEDED` and asks nothing of
/// a share.
pub(crate) fn tuning_root_check(
    root: Option<&str>,
    evidence: bool,
    shares: &Arc<dyn ShareConnector>,
    secrets: &dyn SecretStore,
    folders: &Arc<Folders>,
    down: &mut Down,
    cancel: &CancelToken,
) -> SelfTestCheck {
    match root {
        None if !evidence => {
            check_passing("tuning_root", CheckCode::NotSet, TUNING_ROOT_NOT_NEEDED.to_string())
        }
        _ => root_check("tuning_root", root, false, shares, secrets, folders, down, cancel),
    }
}

/// The words of a transport error, for a check's detail.
fn transport_text(error: &TransportError) -> String {
    match error {
        TransportError::Timeout => "no answer came in time".to_string(),
        TransportError::Unreachable(why) => why.clone(),
        TransportError::Unrecorded(url) => format!("no answer is recorded for {url}"),
    }
}

/// The detail of a token that no request can carry. Def: the desktop app's engine part, the fixes after the last
/// review. Use: `token_check`.
const UNSENDABLE_TOKEN: &str = "the token holds a line break or another character that no token has";

/// GET authentication_url() with the bearer token; ok on 200 (design part 9.4, S53). Only 401 is TMDb's no to the
/// token; any other answer is `Failed`, TMDb's own trouble. A token with a control character is refused here, because
/// no request can carry it. Def: T26. Use: T26.
pub(crate) fn token_check(http: &dyn HttpTransport, token: Option<&str>) -> SelfTestCheck {
    const NAME: &str = "tmdb_token";
    let Some(token) = token else {
        return check(NAME, CheckCode::NotSet, "no tmdb_token is set".to_string());
    };
    if token.contains(char::is_control) {
        return check(NAME, CheckCode::KeyRefused, UNSENDABLE_TOKEN.to_string());
    }
    let (bearer, agent) = (format!("Bearer {token}"), user_agent());
    match http.get(&authentication_url(), &[("Authorization", &bearer), ("User-Agent", &agent)]) {
        Ok(response) => {
            let code = match response.status {
                200 => CheckCode::Ok,
                401 => CheckCode::KeyRefused,
                _ => CheckCode::Failed,
            };
            check(NAME, code, format!("TMDb answered {} to the token", response.status))
        }
        Err(error) => {
            check(NAME, CheckCode::NoAnswer, format!("TMDb could not be asked: {}", transport_text(&error)))
        }
    }
}

/// The detail of a webhook check whose URL is not set: the check passes, because design part 12.7 makes the generic
/// webhook optional and part 8.6 skips an unset channel (Ruling T4-R14). Def: T4-13. Use: T4-13.
pub(crate) const WEBHOOK_NOT_SET: &str = "not set; its notifications are skipped";
/// The detail of a webhook check whose channel `messages` has switched off: the check passes and nothing is asked.
/// Def: the desktop app's engine part, task 3. Use: the same.
const WEBHOOK_OFF: &str = "switched off; it sends nothing";
/// The detail of a webhook check whose stored value `webhook_target` does not read (Ruling T4-R14). Def: T4-13.
/// Use: T4-13.
pub(crate) const NOT_A_WEBHOOK_URL: &str = "the value is not an http or https URL";

/// `<host>:<port>` of a target, the host in brackets when it holds a `:` (an IPv6 address), so `[::1]:8123`.
fn host_port(target: &WebhookTarget) -> String {
    if target.host.contains(':') {
        format!("[{}]:{}", target.host, target.port)
    } else {
        format!("{}:{}", target.host, target.port)
    }
}

/// The self-test's check of webhook secret `name` (design part 8.6, spec 13, S53; Ruling T4-R14): None passes with
/// WEBHOOK_NOT_SET; a value `webhook_target` does not read fails with NOT_A_WEBHOOK_URL; otherwise one
/// `http.connect(host, port)`, no request and no TLS handshake, so the owner's automation never fires: Ok passes with
/// `<host>:<port> accepted a connection`, Err fails with `<host>:<port> could not be reached: <transport_text>`.
/// `path` is always None and no text holds the URL, its path, its query or its userinfo (the URL is a secret,
/// ENG-17); a check that asked names the computer in `host` too. Def: T4-13. Use: T4-13.
pub(crate) fn webhook_check(http: &dyn HttpTransport, name: &str, url: Option<&str>) -> SelfTestCheck {
    let Some(url) = url else {
        return check_passing(name, CheckCode::NotSet, WEBHOOK_NOT_SET.to_string());
    };
    let Some(target) = webhook_target(url) else {
        return check(name, CheckCode::NotAnAddress, NOT_A_WEBHOOK_URL.to_string());
    };
    let place = host_port(&target);
    let (code, detail) = match http.connect(&target.host, target.port) {
        Ok(()) => (CheckCode::Ok, format!("{place} accepted a connection")),
        Err(error) => (CheckCode::NoAnswer, format!("{place} could not be reached: {}", transport_text(&error))),
    };
    SelfTestCheck { host: Some(target.host), ..check(name, code, detail) }
}

/// A waiting job as a `retry` re-checks it (Ruling S81): its record, its own settings (ENG-19) and its folder.
/// Def: T26. Use: T26.
pub(crate) struct RecheckJob {
    /// The job's record when the retry came.
    pub(crate) record: JobRecord,
    /// The settings the job started with.
    pub(crate) settings: Settings,
    /// `<data>/jobs/<id>`.
    pub(crate) job_dir: PathBuf,
}

/// What the self-test and the re-checks run with (design parts 3.6, 3.7, 9.4): the tool lookup's places, the limits,
/// the platform parts, the transport, the secrets, the last scan's Java use, the shared MakeMKV state and the shares
/// (Ruling W15). Def: T26, T3-17. Use: T26, T3-17.
#[derive(Clone)]
pub(crate) struct CheckEnv {
    /// The data folder; the self-test records into `<data>/selftest/`.
    pub(crate) data: PathBuf,
    /// The resources folder the tool lookup reads second (design part 3.6).
    pub(crate) resources: Option<PathBuf>,
    /// The `PATH` the tool lookup reads last (design part 3.6).
    pub(crate) path_var: Option<OsString>,
    /// Limits that replace `Limits::from_settings`, for tests only.
    pub(crate) limits_override: Option<Limits>,
    /// Starts the tools the checks run.
    pub(crate) processes: Arc<dyn ProcessGuard>,
    /// The machine, for the tool lookup and the runs' clock.
    pub(crate) host: Arc<dyn Host>,
    /// The transport the token check asks TMDb over (S53).
    pub(crate) http: Arc<dyn HttpTransport>,
    /// The secrets, for the `tmdb_token` the token check sends.
    pub(crate) secrets: Arc<dyn SecretStore>,
    /// The last scan's MSG:3344 verdict, None before the first scan (design part 9.4).
    pub(crate) java_in_use: Arc<Mutex<Option<bool>>>,
    /// The shared MakeMKV state (S79).
    pub(crate) makemkv: Arc<MakeMkv>,
    /// Stops the check's tool runs: the owner gives each check a token of its own and raises it at a stop or a forced
    /// shutdown (design parts 3.8, 5.3). The drive listing is also bounded by `limits.header` (Ruling W20).
    pub(crate) cancel: CancelToken,
    /// The shares: each root check asks `reach` before its probe (spec 13, Ruling W15), and a retry's re-check
    /// (`recheck`: share_back, space_freed) reads them (review round 1 of pull request 3, R53).
    pub(crate) shares: Arc<dyn ShareConnector>,
    /// lazymkv's own folders, in which no folder of the settings may lie and which none may hold (`Store::own`).
    pub(crate) own: Arc<[String]>,
    /// The turns of the works in the folders that are checked or made, the late ones of earlier checks included.
    pub(crate) folders: Arc<Folders>,
    /// The engine's memory of judged tool files, shared with the steps (T35-R20, ruling T35-E11): the self-test's
    /// version runs fill it, and `tool_found` reads it or, in a re-check, runs the version again.
    pub(crate) judged: Arc<JudgedTools>,
    /// Where AwaitingSpace's re-check asks for room, the desk the steps share (design part 9.5, T35-R25).
    pub(crate) room: Arc<dyn RoomDesk>,
    /// Where that re-check writes sentences 18 and 19: a job's `job.log`, or `engine.log` for None (T35-R25).
    pub(crate) room_log: RoomLog,
    /// Agent mode's seam, shared with the steps: four rows of the self-test look for the menu runtime through it.
    pub(crate) agent: AgentSeam,
    /// Task Scheduler's tasks, asked for the self-test's last row and never changed.
    pub(crate) autostart: Arc<dyn Autostart + Send + Sync>,
}

/// What `with_room` writes through, from a thread that is not the owner's: a line for the job's `job.log`, or for
/// `engine.log` when no job is given. Def: T35-13. Use: T35-13.
pub(crate) type RoomLog = Arc<dyn Fn(Option<&str>, String) + Send + Sync>;

impl CheckEnv {
    /// `find_tool` of `tool` (design part 3.6), when its path is a file: a tool named in the settings but not there
    /// counts as not found (design part 3.7). Def: T26. Use: T26.
    pub(crate) fn locate(&self, tool: Tool, settings: &Settings) -> Option<ToolLocation> {
        let (resources, path_var) = (self.resources.as_deref(), self.path_var.as_deref());
        find_tool(tool, settings, resources, self.host.as_ref(), path_var).filter(|found| found.path.is_file())
    }

    /// Runs `call` with a ToolCtx over the guard and host, the limits, the check's cancel token and no callbacks.
    fn with_ctx<R>(&self, settings: &Settings, call: impl FnOnce(&ToolCtx) -> R) -> R {
        let limits = self.limits_override.unwrap_or_else(|| Limits::from_settings(settings));
        let on_output = |_: OutputStream, _: &str| {};
        let on_progress = |_: f64| {};
        let ctx = ToolCtx {
            guard: self.processes.as_ref(),
            host: self.host.as_ref(),
            limits: &limits,
            cancel: self.cancel.clone(),
            on_output: &on_output,
            on_progress: &on_progress,
        };
        call(&ctx)
    }

    /// `<data>/selftest/<name>`, its folder made.
    fn record_path(&self, name: &str) -> io::Result<PathBuf> {
        let dir = self.data.join(SELFTEST_DIR);
        fs::create_dir_all(&dir)?;
        Ok(dir.join(name))
    }

    /// The MakeMKV check (design part 3.7, S79, S80): while a `makemkvcon` runs (`busy`, or another MakeMKV the
    /// listing finds running) the last check marked busy, with no run, failing with `MakemkvOpen` or `MakemkvBusy`
    /// where it is another MakeMKV (EP-R17); otherwise the drive listing recorded at
    /// `<data>/selftest/drive-list.txt`, its (version, licence code) observed with the trial and the stored key. It is
    /// ok when `makemkvcon` is found, prints a version of at least `makemkv_min_version` and does not say that it has
    /// passed its time limit; any other licence message is about the key and is told by the row `makemkv_key`
    /// (`makemkv_rows`). The check becomes the last one. A listing the check's cancel token ended is not observed and
    /// does not become the last check. The listing runs under `limits.header` (Ruling W20): one that limit killed is
    /// not ok with `LISTING_PAST_LIMIT`, reports no version and is not observed; one that printed no line for
    /// `limits.no_line` is the same with `LISTING_SILENT` (T35-E8); one the exit wait killed is not ok with
    /// `EXIT_WAIT_PASSED` (M2), with its version reported and observed (S79). Def: T26. Use: T26.
    pub(crate) fn makemkv_check(&self, settings: &Settings, busy: bool) -> SelfTestCheck {
        let [makemkv, _] = self.makemkv_rows(settings, busy);
        makemkv
    }

    /// `makemkv_check`, and the row `makemkv_key` from the same listing (`key_code`). It is `NotChecked` while the row
    /// `makemkvcon` is `NotFound`, `NotRun` or `Outdated`, and `Cancelled` with it. The key itself is in neither row,
    /// also when MakeMKV prints it. Def and use: the set-up's plan, task 1.
    pub(crate) fn makemkv_rows(&self, settings: &Settings, busy: bool) -> [SelfTestCheck; 2] {
        self.makemkv_and_drives(settings, busy).0
    }

    /// `makemkv_rows`, and the letters its listing named (`listed_letters`), None also when no listing ran: they are
    /// from this very run, not from an earlier one. Def: the desktop app's engine part, task 10. Use: the same.
    fn makemkv_and_drives(&self, settings: &Settings, busy: bool) -> ([SelfTestCheck; 2], Option<Vec<String>>) {
        let name = Tool::Makemkvcon.as_str();
        if busy {
            return (self.makemkv.busy("a makemkvcon runs for a job and no check ran before it", None), None);
        }
        let Some(location) = self.locate(Tool::Makemkvcon, settings) else {
            let missing = check(name, CheckCode::NotFound, format!("{name} was not found"));
            let missing = [missing.clone(), unknown_key(&missing)];
            self.makemkv.set_last(&missing);
            return (missing, None);
        };
        let debug = settings.keep_tuning_evidence;
        let listed = self.record_path(DRIVE_LIST_FILE).and_then(|out| {
            let listing = self.with_ctx(settings, |ctx| {
                list_drives(ctx, &location.path, debug, "", &out, Some(ctx.limits.header))
            })?;
            if debug {
                let _ = save_debug_log(self.host.as_ref(), listing.run.started_unix, &out);
            }
            Ok(listing)
        });
        let mut letters = None;
        let mut of_the_key = None;
        let (code, detail, version) = match listed {
            Err(error) if error.kind() == io::ErrorKind::ResourceBusy => {
                return (self.makemkv.busy(&error.to_string(), busy_with(&error)), None);
            }
            Err(error) => (CheckCode::NotRun, format!("the drive listing could not run: {error}"), None),
            Ok(listing) if listing.run.cancelled => {
                let cancelled = check(name, CheckCode::Cancelled, "the drive listing was cancelled".to_string());
                let makemkv = SelfTestCheck { path: Some(location.path.display().to_string()), ..cancelled };
                return ([makemkv.clone(), SelfTestCheck { name: KEY_ROW.to_string(), path: None, ..makemkv }], None);
            }
            // A listing the header limit killed is partial and may have stopped before a licence message (Ruling W20).
            Ok(listing) if listing.kill == Kill::Limit => (CheckCode::NotRun, LISTING_PAST_LIMIT.to_string(), None),
            Ok(listing) if listing.kill == Kill::NoLine => (CheckCode::NotRun, LISTING_SILENT.to_string(), None),
            Ok(listing) => {
                letters = listed_letters(&listing);
                let summary = listing.summary;
                let licence = summary.licence.as_ref().map(|message| message.code);
                // Read after the listing, so that one entered meanwhile counts.
                let key = self.host.makemkv_app_key().filter(|key| !key.is_empty());
                self.makemkv.observe(summary.version.clone(), licence, summary.trial, key.as_deref());
                self.makemkv.drives_listed(&summary.drives);
                let said = summary.licence.as_ref().map(|message| {
                    let text = key.as_ref().map_or(message.text.clone(), |key| message.text.replace(key, "..."));
                    format!("MakeMKV printed licence message {}: {text}", message.code)
                });
                let minimum = &settings.makemkv_min_version;
                let (code, detail) = match (&summary.version, &said) {
                    // The listing printed its final message, so its summary is whole (M2; as steps.rs reads a job's).
                    _ if listing.kill == Kill::ExitWait => (CheckCode::NotRun, EXIT_WAIT_PASSED.to_string()),
                    (_, Some(said)) if licence == Some(PAST_ITS_TIME) => (CheckCode::Outdated, said.clone()),
                    (None, _) => (CheckCode::NotRun, format!("{name} printed no version")),
                    (Some(version), _) if below_minimum(version, minimum) => {
                        let detail = format!("{name} is version {version}, below makemkv_min_version {minimum}");
                        (CheckCode::BelowMinimum, detail)
                    }
                    (Some(version), _) => (CheckCode::Ok, format!("MakeMKV {version}")),
                };
                if !matches!(code, CheckCode::NotRun | CheckCode::Outdated) {
                    let detail = said.unwrap_or_else(|| {
                        let stored = if key.is_some() { "a key is stored for MakeMKV" } else { "MakeMKV has no key" };
                        if summary.trial { format!("MakeMKV's free trial runs; {stored}") } else { stored.to_string() }
                    });
                    of_the_key = Some(check(KEY_ROW, key_code(licence, summary.trial, key.is_some()), detail));
                }
                (code, detail, summary.version)
            }
        };
        let found = SelfTestCheck {
            path: Some(location.path.display().to_string()),
            version,
            found: found_text(location.found),
            minimum: Some(settings.makemkv_min_version.clone()),
            ..check(name, code, detail)
        };
        let key = of_the_key.unwrap_or_else(|| unknown_key(&found));
        let rows = [found, key];
        self.makemkv.set_last(&rows);
        (rows, letters)
    }

    /// One of the other four tools' checks (S80 as amended by call 9 of pull request 6's notes): its path, the version
    /// `tool_version` reads, recorded at `<data>/selftest/<tool>-version.txt`, and where it was found; ok, the detail
    /// and the version come from `version_check`: a version run that completed is `judged` against `toolver::minimum`
    /// (Ruling T6-R5), so the tool is ok unless its version is below its minimum, and a run that could not be recorded
    /// or started, that the header limit killed or that the check's cancel token ended is not ok, with no version (the
    /// review of pull request #21 (X3)). The java check's detail also says Java use at the last scan, or that no scan
    /// ran yet. Once the check's cancel token is raised, no tool runs. Each run is judged into the engine's memory of
    /// judged tools, on the self-test's thread (T35-R20). A tool that lazymkv brings and that is missing, broken or too
    /// old means a broken installation; where the settings name another one, the word is `Failed` instead, so that the
    /// detail is read (the desktop app's engine part, task 9).
    fn tool_check(&self, settings: &Settings, tool: Tool) -> SelfTestCheck {
        let name = tool.as_str();
        if self.cancel.is_cancelled() {
            return check(name, CheckCode::Cancelled, CANCELLED_UNRUN.to_string());
        }
        let minimum = toolver::minimum(tool);
        let mut found = match self.locate(tool, settings) {
            None => check(name, CheckCode::NotFound, format!("{name} was not found")),
            Some(location) => {
                let run = match self.record_path(&format!("{name}-version.txt")) {
                    Ok(out) => self.judged.judge(tool, &location.path, || {
                        self.with_ctx(settings, |ctx| tool_version(ctx, tool, &location.path, &out))
                    }),
                    Err(error) => VersionRun::NotRun(error.to_string()),
                };
                let (code, detail, version) = version_check(name, run, minimum);
                SelfTestCheck {
                    path: Some(location.path.display().to_string()),
                    version,
                    found: found_text(location.found),
                    ..check(name, code, detail)
                }
            }
        };
        found.minimum = minimum.map(str::to_string);
        let broken = matches!(found.code, CheckCode::NotFound | CheckCode::NotRun | CheckCode::BelowMinimum);
        if broken && names_its_own(settings, tool) {
            found.code = CheckCode::Failed;
        }
        if tool == Tool::Java {
            match *lock(&self.java_in_use) {
                Some(java) => found.detail.push_str(&format!("; java in use at the last scan: {java}")),
                None => found.detail.push_str("; no scan yet"),
            }
        }
        found
    }

    /// Every check of spec 13's self-test that needs no disc, in S80's order: the MakeMKV check (`busy` while a
    /// `makemkvcon` runs) with the row of its key (`makemkv_rows`), the drives (`drive_check`, EP-R18), mkvmerge,
    /// ffprobe, ffmpeg, java, the three roots (`tuning_root` by `tuning_root_check`, KP3-E10), `tv_root`
    /// (`tv_root_check`, T42-R16), the TMDb token and the two webhooks (design part 9.4, S53; design part 8.6, Ruling
    /// T4-R14), a webhook that is switched off passing unasked (the desktop app's engine part, task 3), then the four
    /// of agent mode's menu runtime (`menu_checks`, MR3-R21) and the engine's start at sign-in (`start_row`, EP-R18):
    /// the rows of `CHECK_ROWS`. `listed` runs once the MakeMKV check has ended, so the owner can free the disc-phase
    /// token the check holds (Ruling R26.c1). The root checks share one `down` map, made in `folder_rows`, so a share
    /// that did not answer is asked once in this self-test; nothing is kept across self-tests or shared with jobs and
    /// re-checks (review round 1 of pull request 3, R36).
    ///
    /// With `names` only these rows are made, and `listed` runs only when one of them needs the drive listing
    /// (`rows_list_drives`). `makemkvcon` and `makemkv_key` are made together, whichever of them is named
    /// (`rows_ask_makemkv`). The others are taken from `last`, the self-test before, and so is `finished_unix`, unless
    /// all rows were asked for and the check was not cancelled (EP-R19; the desktop app's engine part, task 11). The
    /// four of agent mode are made together by `menu_checks`, which finds the runtime once for all four. Def: T26. Use:
    /// T26.
    pub(crate) fn selftest(
        &self,
        settings: &Settings,
        busy: bool,
        listed: &dyn Fn(),
        names: &[String],
        last: &SelfTest,
    ) -> SelfTest {
        let wants = |row: &str| has_row(names, row);
        let mut made = Vec::new();
        if rows_list_drives(names) {
            let (makemkv, letters) = self.makemkv_and_drives(settings, busy);
            listed();
            if rows_ask_makemkv(names) {
                made.extend(makemkv);
            }
            if wants(DRIVE_ROW) {
                made.push(drive_check(&self.host.optical_drives(), letters.as_deref()));
            }
        }
        let tools = [Tool::Mkvmerge, Tool::Ffprobe, Tool::Ffmpeg, Tool::Java];
        made.extend(tools.into_iter().filter(|tool| wants(tool.as_str())).map(|tool| self.tool_check(settings, tool)));
        made.extend(self.folder_rows(settings, names));
        // Each of these three can wait for the network, and the engine's stop waits for this thread.
        let unless_cancelled = |name: &str, ask: &dyn Fn() -> SelfTestCheck| match self.cancel.is_cancelled() {
            true => check(name, CheckCode::Cancelled, CANCELLED_UNRUN.to_string()),
            false => ask(),
        };
        if wants("tmdb_token") {
            let ask = || token_check(self.http.as_ref(), self.secrets.get("tmdb_token").as_deref());
            made.push(unless_cancelled("tmdb_token", &ask));
        }
        for name in WEBHOOK_SECRETS.into_iter().filter(|name| wants(name)) {
            made.push(if settings.messages.allows(name) {
                let ask = || webhook_check(self.http.as_ref(), name, self.secrets.get(name).as_deref());
                unless_cancelled(name, &ask)
            } else {
                check(name, CheckCode::SwitchedOff, WEBHOOK_OFF.to_string())
            });
        }
        if MENU_CHECKS.into_iter().any(wants) {
            // One of them hashes the runtime's files, and the engine's stop waits for this thread.
            let four = if self.cancel.is_cancelled() {
                MENU_CHECKS.map(|name| check(name, CheckCode::Cancelled, CANCELLED_UNRUN.to_string()))
            } else {
                menu_checks(&self.agent, self.host.as_ref(), settings)
            };
            made.extend(four.into_iter().filter(|row| wants(&row.name)));
        }
        if wants(START_ROW) {
            made.push(self.start_row());
        }
        let row = |name: &&str| made.iter().chain(&last.checks).find(|row| row.name == *name).cloned();
        let checks = CHECK_ROWS.iter().filter_map(row).collect();
        let whole = names.is_empty() && !self.cancel.is_cancelled();
        SelfTest { checks, finished_unix: if whole { Some(self.host.now_unix()) } else { last.finished_unix } }
    }

    /// The rows of the folders among `names`, made one after the other with one `down` map, in `until_cancelled`. Once
    /// the check's cancel token is raised, the row in work and those after it are `Cancelled`, and a row that was done
    /// keeps its word. The thread that is left then begins no other row, and `root_check` keeps it from any change.
    /// A folder in one of lazymkv's own or around one is refused by its name and not touched (SP-E6): no disc starts
    /// while it is saved. Def: the desktop app's engine part, task 13. Use: `selftest`.
    fn folder_rows(&self, settings: &Settings, names: &[String]) -> Vec<SelfTestCheck> {
        let wanted: Vec<&str> = FOLDER_ROWS.into_iter().filter(|name| has_row(names, name)).collect();
        let unrun = wanted.iter().map(|name| check(name, CheckCode::Cancelled, CANCELLED_UNRUN.to_string())).collect();
        if wanted.is_empty() || self.cancel.is_cancelled() {
            return unrun;
        }
        let rows = Arc::new(Mutex::new(unrun));
        let (made, settings, cancel) = (Arc::clone(&rows), settings.clone(), self.cancel.clone());
        let (shares, secrets) = (Arc::clone(&self.shares), Arc::clone(&self.secrets));
        let (own, folders) = (Arc::clone(&self.own), Arc::clone(&self.folders));
        let ended = self.until_cancelled(move || {
            let (shares, secrets, folders, down) = (&shares, secrets.as_ref(), &folders, &mut Down::new());
            for (at, name) in wanted.into_iter().enumerate() {
                if cancel.is_cancelled() {
                    return;
                }
                lock(&made)[at].detail = CANCELLED_AT_FOLDER.to_string();
                let root = match name {
                    "tuning_root" => &settings.tuning_root,
                    "movies_root" => &settings.movies_root,
                    "tv_root" => &settings.tv_root,
                    WORK_FOLDER => &settings.staging_root,
                    other => unreachable!("no folder has the row {other}"),
                };
                let root = root.as_deref();
                let refused = root.and_then(|root| own_folder_row(shares.as_ref(), &own, name, root));
                let row = refused.unwrap_or_else(|| match name {
                    "tuning_root" => {
                        let evidence = settings.keep_tuning_evidence;
                        tuning_root_check(root, evidence, shares, secrets, folders, down, &cancel)
                    }
                    "tv_root" => tv_root_check(root, shares, secrets, folders, down, &cancel),
                    _ => root_check(name, root, name == "movies_root", shares, secrets, folders, down, &cancel),
                });
                // The row of a folder that was given up says "no answer", which is not true of the folder.
                if !cancel.is_cancelled() {
                    lock(&made)[at] = row;
                }
            }
        });
        if let Some(Err(fault)) = ended {
            panic::resume_unwind(fault);
        }
        let made = lock(&rows);
        made.clone()
    }

    /// `start_check` in `until_cancelled`, since Windows' program for the tasks may take long. The thread that is left
    /// then ends with its program or with the look at Task Scheduler, and both only read. Def: the desktop app's engine
    /// part, task 10. Use: the same.
    fn start_row(&self) -> SelfTestCheck {
        let row = |code: CheckCode, detail: &str| check(START_ROW, code, detail.to_string());
        if self.cancel.is_cancelled() {
            return row(CheckCode::Cancelled, CANCELLED_UNRUN);
        }
        let autostart = Arc::clone(&self.autostart);
        match self.until_cancelled(move || start_check(&*autostart)) {
            Some(Ok(row)) => row,
            Some(Err(_)) => row(CheckCode::Failed, "the look at Windows' Task Scheduler ended without an answer"),
            None => row(CheckCode::Cancelled, CANCELLED_ASKING),
        }
    }

    /// What `work` gives, on a thread of its own, since the engine's stop waits for this one and `work` may hang: None
    /// within `CANCEL_LOOK` once the check's cancel token is raised. `work` then goes on by itself, so it must change
    /// nothing. Err is its panic, hushed when this thread is. Def: the desktop app's engine part, task 13. Use:
    /// `folder_rows`, `start_row`.
    fn until_cancelled<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Option<thread::Result<T>> {
        let (working, ended) = channel::<()>();
        let worker = thread::spawn(hushed_alike(move || {
            // Dropped when `work` ends, also by a panic, and that ends the wait below.
            let _working = working;
            work()
        }));
        while ended.recv_timeout(CANCEL_LOOK) == Err(RecvTimeoutError::Timeout) {
            if self.cancel.is_cancelled() {
                return None;
            }
        }
        Some(worker.join())
    }

    /// AwaitingTool's re-check (Ruling S81): for a disc-phase return (or an extraction), `makemkvcon` and `mkvmerge`
    /// found and `makemkv`'s check showing a usable `makemkvcon` (found, and a version of at least
    /// `makemkv_min_version`, or running for a job) give ToolFound { Makemkvcon }; for a file-phase return, the tools
    /// its steps use found give ToolFound { Mkvmerge }: `mkvmerge`, `ffprobe` and `ffmpeg` for Inspecting (Probe, then
    /// ExtractSubtitleEvidence with step 10's mkvmerge) and Ejected (Inspecting's steps come next), none for Verified
    /// (File runs no tool), and `mkvmerge` for any other (Remux and VerifyFile in Remuxing) (`needed_tools`). A
    /// needed tool below its minimum gives None too (T35-R20): with `job_dir`, a re-check on its own thread, its
    /// version runs again, recorded at `<job_dir>/<tool>-version.txt`, and replaces the memory's entry, and a run the
    /// check's cancel token ended gives None; without, on the owner thread after a self-test, the memory alone is
    /// read, so no tool runs there and a file not judged since it changed holds nothing. `makemkv` runs only once
    /// every needed tool is found and none is below its minimum.
    /// Def: T26, T35-12. Use: T26, T35-12.
    pub(crate) fn tool_found(
        &self,
        settings: &Settings,
        return_to: &State,
        job_dir: Option<&Path>,
        makemkv: impl FnOnce() -> SelfTestCheck,
    ) -> Option<Event> {
        let disc = return_to.is_disc_phase() || matches!(return_to, State::Extracting);
        for &tool in needed_tools(return_to) {
            let location = self.locate(tool, settings)?;
            let holds = match job_dir {
                Some(job_dir) => self.holds_again(settings, tool, &location.path, job_dir),
                None => self.judged.remembered(&location.path).flatten().is_some(),
            };
            if holds {
                return None;
            }
        }
        if !disc {
            return Some(Event::ToolFound { tool: Tool::Mkvmerge });
        }
        let check = makemkv();
        let minimum = &settings.makemkv_min_version;
        let version_ok = check.version.as_deref().is_some_and(|version| !below_minimum(version, minimum));
        (check.found.is_some() && (check.busy || version_ok)).then_some(Event::ToolFound { tool: Tool::Makemkvcon })
    }

    /// Whether `tool`'s file at `path` still holds the job, its version run again in a re-check, recorded at
    /// `<job_dir>/<tool>-version.txt` and judged into the memory (T35-R20): true when it is below its minimum, or when
    /// the check's cancel token ended the run, so a stopped check returns no job. A tool with no minimum does not run.
    fn holds_again(&self, settings: &Settings, tool: Tool, path: &Path, job_dir: &Path) -> bool {
        if toolver::minimum(tool).is_none() {
            return false;
        }
        let out = job_dir.join(format!("{}-version.txt", tool.as_str()));
        let run = self.judged.judge(tool, path, || self.with_ctx(settings, |ctx| tool_version(ctx, tool, path, &out)));
        run == VersionRun::Cancelled || below_its_minimum(tool, &run).is_some()
    }

    /// What a `retry` in a waiting state re-checks (Ruling S81), as the event its cleared condition gives, or None:
    /// AwaitingShare reaches the roots the return uses (ShareBack); AwaitingSpace runs the CheckSpace computation
    /// (SpaceFreed); AwaitingMakeMkv runs a fresh MakeMKV check, whose observed change the owner delivers; AwaitingTool
    /// runs `tool_found` with a fresh MakeMKV check. `busy` says a `makemkvcon` runs for a job. The shares are the
    /// environment's own (review round 1 of pull request 3, R53). `by_hand` says that a person asked, not a timer
    /// (T35-R18): then AwaitingMakeMkv gives MakeMkvChanged also without a change, when both rows of the check pass,
    /// since the person may have put right what no listing shows. A timed check gives None there, or a disc whose key
    /// MakeMKV refuses at every scan would be read every hour (the set-up's plan, SU-R4). Def: T26. Use: T26.
    pub(crate) fn recheck(
        &self,
        job: &RecheckJob,
        busy: bool,
        promises: &Mutex<Promises>,
        by_hand: bool,
    ) -> Option<Event> {
        let settings = &job.settings;
        let shares = self.shares.as_ref();
        match &job.record.state {
            State::AwaitingShare { .. } => share_back(&job.record, settings, shares),
            State::AwaitingSpace { return_to } => {
                let cancelled = || self.cancel.is_cancelled();
                space_freed(job, return_to, shares, promises, self.room.as_ref(), self.room_log.as_ref(), &cancelled)
            }
            State::AwaitingMakeMkv { .. } => {
                let passed = self.makemkv_rows(settings, busy).iter().all(|row| row.ok);
                (by_hand && passed).then_some(Event::MakeMkvChanged)
            }
            State::AwaitingTool { return_to } => {
                self.tool_found(settings, return_to, Some(&job.job_dir), || self.makemkv_check(settings, busy))
            }
            _ => None,
        }
    }
}

/// Whether the settings name a program in the place of one that lazymkv brings.
fn names_its_own(settings: &Settings, tool: Tool) -> bool {
    let paths = &settings.tool_paths;
    match tool {
        Tool::Mkvmerge => paths.mkvmerge.is_some(),
        Tool::Ffprobe => paths.ffprobe.is_some(),
        Tool::Ffmpeg => paths.ffmpeg.is_some(),
        Tool::Makemkvcon | Tool::Java => false,
    }
}

/// The tools a job returning to `return_to` from AwaitingTool needs, those its steps use (Ruling S81, T35-R20): a
/// disc-phase return (RunScan, RipTitle, VerifyFile in Ripping) and an extraction need `makemkvcon` and `mkvmerge`;
/// Inspecting (Probe, ExtractSubtitleEvidence) and Ejected, whose next steps are Inspecting's, need `mkvmerge`,
/// `ffprobe` and `ffmpeg`; Verified (File) needs none; any other file-phase return (Remux and VerifyFile in Remuxing,
/// and Decided, which goes on to Remuxing) needs `mkvmerge`.
fn needed_tools(return_to: &State) -> &'static [Tool] {
    match return_to {
        _ if return_to.is_disc_phase() => &[Tool::Makemkvcon, Tool::Mkvmerge],
        State::Extracting => &[Tool::Makemkvcon, Tool::Mkvmerge],
        State::Inspecting | State::Ejected { .. } => &[Tool::Mkvmerge, Tool::Ffprobe, Tool::Ffmpeg],
        State::Verified => &[],
        _ => &[Tool::Mkvmerge],
    }
}

/// The library root of a job's plan kind, `movies_root` without a plan.
fn library_root<'a>(record: &JobRecord, settings: &'a Settings) -> Option<&'a str> {
    match record.plan.as_ref().map(|plan| plan.kind) {
        Some(Kind::Tv) => settings.tv_root.as_deref(),
        _ => settings.movies_root.as_deref(),
    }
}

/// AwaitingShare's re-check (Ruling S81, amended by Ruling W21): ShareBack when each root the return state uses
/// answers `reach` and then `free_bytes`, and `staging_root` passes `make_root`, which makes a missing last folder as
/// CheckSpace would next (Ruling W15 as amended; review round 1 of pull request 3, R26), so a share whose free space
/// cannot be read, or a staging root that is not a folder or cannot be made, keeps the job waiting instead of cycling
/// through ShareBack (engine.md:589). `make_root` runs only once every root answered. A Planned return's CheckSpace
/// reads staging and the plan kind's library root, so it waits on both (review round 1, V15: a library that does not
/// answer no longer sends the job back to a CheckSpace that feeds ShareLost again); any other disc-phase return, a
/// rip or a copy, uses staging alone (the final review's Minor 5), and so do an extraction and the CheckSpace before a
/// copy, which read staging alone (T36-R14, T36-R23); any other file-phase return uses staging and the plan kind's
/// library root. Changed: phase 3 pull request 6, Task 11 (Extracting, Planned in copy mode).
fn share_back(record: &JobRecord, settings: &Settings, shares: &dyn ShareConnector) -> Option<Event> {
    let staging = settings.staging_root.as_deref()?;
    let staging_only = matches!(
        &record.state,
        State::AwaitingShare { return_to } if match &**return_to {
            State::Planned { mode } => *mode == Mode::Copy,
            State::Extracting => true,
            other => other.is_disc_phase(),
        }
    );
    let library = if staging_only { None } else { library_root(record, settings) };
    let mut roots = std::iter::once(staging).chain(library);
    let answer = roots.all(|root| shares.reach(root) == Reach::Reachable && shares.free_bytes(root).is_ok());
    (answer && make_root(staging).is_ok()).then_some(Event::ShareBack)
}

/// AwaitingSpace's re-check (Ruling S81): the CheckSpace computation of the return, `rip_check` before a rip,
/// `planned_check` before a copy, a return to Planned in copy mode or to Copying (staging alone, for the disc's size
/// plus 2 percent, T36-R14, as the CheckSpace before the copy checks it), `extract_check` before an extraction
/// (staging alone, for the wanted titles, T36-R14) and `staged_remux_check` of the
/// staged files' sizes before a remux (the plan's estimate when they cannot be read; review round 1, V3), giving
/// SpaceFreed where it gives SpaceOk. The computation runs through `with_room`, so while it is
/// short on the staging volume the rips of filed jobs go first, oldest filing first, and `log` writes sentences 18 and
/// 19 (design parts 9.4, 9.5; T35-R25); `cancelled`, the check's cancel token, is read before each ask (ruling
/// T35-E26). Its event is not fed, so a condition not cleared feeds nothing, ShareLost
/// included. It takes no lock of its own: the job folder and staging are read first, and each check reads the shares
/// before it locks the `Promises` (engine.md:584).
fn space_freed(
    job: &RecheckJob,
    return_to: &State,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    room: &dyn RoomDesk,
    log: &dyn Fn(Option<&str>, String),
    cancelled: &dyn Fn() -> bool,
) -> Option<Event> {
    let (record, settings) = (&job.record, &job.settings);
    let plan = record.plan.as_ref()?;
    let staging = settings.staging_root.as_deref()?;
    let library = library_root(record, settings);
    let staging_volume = volume_of(shares, staging);
    let checked = if return_to.is_disc_phase() {
        let meta = fs::read(job.job_dir.join("meta.json")).ok();
        let meta = meta.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        let disc_size = meta.and_then(|meta| meta["total_bytes"].as_u64()).unwrap_or(0);
        let copying = matches!(return_to, State::Planned { mode: Mode::Copy } | State::Copying);
        let mut check = || {
            if copying {
                // Task 7's check: staging reached, then the disc's size plus 2 percent there; the library is not read.
                if let Reach::Unreachable(why) = shares.reach(staging) {
                    return SpaceCheck::lost(unreachable(staging, &why));
                }
                return planned_check(plan, disc_size, staging, None, shares, promises, &record.id);
            }
            let (rip, remux) = (rip_promise(plan, disc_size), planned_remux_promise(plan));
            rip_check(rip, remux, staging, library, shares, promises, &record.id)
        };
        with_room(room, &record.id, &staging_volume, &mut check, log, cancelled)
    } else if *return_to == State::Extracting {
        let mut check = || extract_check(plan, staging, shares, promises, &record.id);
        with_room(room, &record.id, &staging_volume, &mut check, log, cancelled)
    } else {
        let library = library?;
        let mut check = || {
            let staged = staged_bytes(staging, &record.id, plan, &record.titles);
            staged_remux_check(staged, plan, staging, library, shares, promises, &record.id)
        };
        with_room(room, &record.id, &staging_volume, &mut check, log, cancelled)
    };
    (checked.event == Event::SpaceOk).then_some(Event::SpaceFreed)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lazymkv_clients::{RecordedTransport, Response};
    use lazymkv_core::check_text::check_text;
    use lazymkv_core::robot::lines::{LICENCE_CODES, TRIAL_RUNNING};
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::{kill_handle, AutostartCall, FakeAutostart, FakeHost, FakeShares, MemorySecrets};
    use lazymkv_platform::{Bounded, GuardedChild, KillHandle, RunError, Spawn};
    use lazymkv_tools::exe_name;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::Sender;

    use crate::menu_runtime::testparts::bare_seam;

    const HOOK: &str = "http://ha.local:8123/api/webhook/hook-sentinel-7f3a";

    /// A webhook's whole row, spelled out: nothing but these five may be in it.
    fn webhook_row(name: &str, code: CheckCode, ok: bool, host: Option<&str>, detail: &str) -> SelfTestCheck {
        SelfTestCheck { name: name.to_string(), ok, detail: detail.to_string(), path: None, version: None, found: None,
            busy: false, code, host: host.map(str::to_string), minimum: None, free_bytes: None }
    }

    /// `root_check` without a stored login.
    fn probed(name: &str, root: Option<&str>, library: bool, shares: &Arc<FakeShares>, down: &mut Down)
        -> SelfTestCheck {
        let (shares, secrets, cancel) = (Arc::clone(shares) as _, MemorySecrets::new(), CancelToken::default());
        root_check(name, root, library, &shares, &secrets, &Arc::default(), down, &cancel)
    }

    #[test]
    fn the_webhook_check_connects_to_host_and_port_and_posts_nothing() {
        let http = RecordedTransport::new();
        http.connect_answer("ha.local", 8123, Ok(()));
        let check = webhook_check(&http, "ha_webhook_url", Some(HOOK));
        let accepted = "ha.local:8123 accepted a connection";
        assert_eq!(check, webhook_row("ha_webhook_url", CheckCode::Ok, true, Some("ha.local"), accepted));
        assert_eq!(http.connects(), [("ha.local".to_string(), 8123)]);
        assert!(http.posts().is_empty());
        assert!(http.requests().is_empty());
    }

    #[test]
    fn an_unset_webhook_passes_and_says_its_notifications_are_skipped() {
        let http = RecordedTransport::new();
        assert_eq!(webhook_check(&http, "webhook_url", None),
                   webhook_row("webhook_url", CheckCode::NotSet, true, None, WEBHOOK_NOT_SET));
        assert_eq!(WEBHOOK_NOT_SET, "not set; its notifications are skipped");
        assert!(http.connects().is_empty());
    }

    /// Review Focus 3.
    #[test]
    fn the_webhook_check_shows_only_host_and_port() {
        let http = RecordedTransport::new();
        http.connect_answer("ha.local", 8123, Ok(()));
        http.connect_answer("hooks.example.org", 443, Ok(()));
        http.connect_answer("::1", 8123, Ok(()));
        let full = "http://user-sentinel-7c1e:pass-sentinel-4b9d@ha.local:8123/api/webhook/hook-sentinel-7f3a?x=1#f";
        let check = webhook_check(&http, "ha_webhook_url", Some(full));
        let accepted = "ha.local:8123 accepted a connection";
        assert_eq!(check, webhook_row("ha_webhook_url", CheckCode::Ok, true, Some("ha.local"), accepted));
        let text = serde_json::to_string(&check).unwrap();
        // Named `needle`, not `secret`: CodeQL reads a `secret` variable in a panic message as cleartext logging.
        for needle in ["user-sentinel-7c1e", "pass-sentinel-4b9d", "hook-sentinel-7f3a", "x=1", "/api/webhook", "#f"] {
            assert!(!text.contains(needle), "{needle} reached the check: {text}");
        }
        assert_eq!(webhook_check(&http, "webhook_url", Some("https://hooks.example.org/x")).detail,
                   "hooks.example.org:443 accepted a connection");
        assert_eq!(webhook_check(&http, "webhook_url", Some("http://[::1]:8123/")).detail, "[::1]:8123 accepted a connection");
        assert_eq!(http.connects(), [
            ("ha.local".to_string(), 8123), ("hooks.example.org".to_string(), 443), ("::1".to_string(), 8123),
        ]);
    }

    #[test]
    fn an_unreachable_webhook_fails_with_its_host_and_port() {
        let http = RecordedTransport::new();
        http.connect_answer("ha.local", 8123, Err(TransportError::Unreachable("the connection was refused".to_string())));
        let refused = webhook_check(&http, "ha_webhook_url", Some(HOOK));
        let said = "ha.local:8123 could not be reached: the connection was refused";
        assert_eq!(refused, webhook_row("ha_webhook_url", CheckCode::NoAnswer, false, Some("ha.local"), said));
        let slow = RecordedTransport::new();
        slow.connect_answer("ha.local", 8123, Err(TransportError::Timeout));
        assert_eq!(webhook_check(&slow, "ha_webhook_url", Some(HOOK)).detail,
                   "ha.local:8123 could not be reached: no answer came in time");
        // Task 6: an unrecorded connect names only host and port, so the URL's path cannot reach the detail.
        let unrecorded = webhook_check(&RecordedTransport::new(), "ha_webhook_url", Some(HOOK));
        assert_eq!(unrecorded.detail, "ha.local:8123 could not be reached: no answer is recorded for ha.local:8123");
        assert!(!unrecorded.ok);
    }

    #[test]
    fn a_webhook_value_that_is_not_a_url_fails_without_echoing_it_or_connecting() {
        let http = RecordedTransport::new();
        for value in ["ftp://hook-sentinel-1c4b/x", "hook-sentinel-1c4b", "http:///hook-sentinel-1c4b", "http://h:0/hook-sentinel-1c4b"] {
            let check = webhook_check(&http, "webhook_url", Some(value));
            let refused = webhook_row("webhook_url", CheckCode::NotAnAddress, false, None, NOT_A_WEBHOOK_URL);
            assert_eq!(check, refused, "{value}");
        }
        assert_eq!(NOT_A_WEBHOOK_URL, "the value is not an http or https URL");
        assert!(http.connects().is_empty());
    }

    /// `check_text` knows the rows by the same names. Their order is held by a test of the pipe.
    #[test]
    fn a_start_lists_every_check_as_not_checked() {
        let first = first_selftest(["makemkvcon", "makemkv_key"].map(not_checked));
        let names: Vec<&str> = first.checks.iter().map(|check| check.name.as_str()).collect();
        assert_eq!(names, CHECK_ROWS);
        for check in &first.checks[2..] {
            assert_eq!((check.ok, check.detail.as_str()), (false, "not checked since the engine started"), "{}", check.name);
            assert_eq!(check.code, CheckCode::NotChecked, "{}", check.name);
        }
    }

    /// T42-R16: an unset `tv_root` passes with sentence 7, as an unset webhook passes.
    #[test]
    fn an_unset_tv_root_passes_and_says_so() {
        let shares: Arc<dyn ShareConnector> = Arc::new(FakeShares::new());
        let (secrets, down, cancel) = (MemorySecrets::new(), &mut Down::new(), CancelToken::default());
        let check = tv_root_check(None, &shares, &secrets, &Arc::default(), down, &cancel);
        assert_eq!(check, check_passing("tv_root", CheckCode::NotSet, TV_ROOT_NOT_SET.to_string()));
        assert_eq!(TV_ROOT_NOT_SET, "tv_root is not set; a TV disc is held until it is");
    }

    /// T42-R16, sentence 6: a set `tv_root` is probed as `movies_root` is, inside its `.lazymkv-partial`, which is
    /// left empty and is the only thing made.
    #[test]
    fn a_set_tv_root_is_probed_inside_lazymkv_partial() {
        let s = Scratch::new("probe-tv");
        let root = s.0.to_str().unwrap();
        let shares: Arc<dyn ShareConnector> = Arc::new(FakeShares::new());
        let (secrets, down, cancel) = (MemorySecrets::new(), &mut Down::new(), CancelToken::default());
        let check = tv_root_check(Some(root), &shares, &secrets, &Arc::default(), down, &cancel);
        let partial = s.0.join(".lazymkv-partial");
        assert_eq!(check.name, "tv_root");
        assert!(check.ok, "{}", check.detail);
        assert_eq!(check.detail, format!("{} takes a write, a rename and a delete", partial.display()));
        assert_eq!(check.path.as_deref(), Some(root));
        assert!(partial.is_dir());
        assert_eq!(std::fs::read_dir(&partial).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&s.0).unwrap().count(), 1);
    }

    /// A job waiting in AwaitingShare to return to `return_to`, with no plan (Ruling S81).
    fn waiting_for_share(return_to: State) -> JobRecord {
        JobRecord {
            format: lazymkv_core::record::JOB_FORMAT.to_string(), id: "abc-1".to_string(),
            fingerprint: "ABC".to_string(), disc_id: None, drive: "tok0".to_string(), created_unix: 1, updated_unix: 1,
            state: State::AwaitingShare { return_to: Box::new(return_to) }, message: None, rip_again: false,
            profile: "job.mmcp.xml".to_string(), plan: None, titles: vec![], filed_unix: None, collisions: vec![],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    #[test]
    fn a_library_root_is_probed_inside_lazymkv_partial_and_left_clean() {
        let s = Scratch::new("probe");
        let root = Some(s.0.to_str().unwrap());
        let check = probed("movies_root", root, true, &Arc::default(), &mut Down::new());
        assert!(check.ok, "{}", check.detail);
        assert_eq!(check.name, "movies_root");
        let partial = s.0.join(".lazymkv-partial");
        assert!(partial.is_dir());
        assert_eq!(std::fs::read_dir(&partial).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&s.0).unwrap().count(), 1);
    }

    /// A library root that is not a folder (mistyped, or not mounted) fails its check, and the check creates nothing
    /// (ruling at the final review).
    #[test]
    fn a_missing_library_root_fails_its_check_and_is_not_created() {
        let s = Scratch::new("probe-missing");
        let missing = s.0.join("Moives");
        let root = Some(missing.to_str().unwrap());
        let check = probed("movies_root", root, true, &Arc::default(), &mut Down::new());
        assert!(!check.ok);
        assert_eq!(check.detail, format!("{} is not a folder", missing.display()));
        assert_eq!(check.path.as_deref(), missing.to_str());
        assert!(!missing.exists());
    }

    #[test]
    fn an_unset_root_fails_its_check() {
        for name in ["staging_root", "tuning_root", "movies_root"] {
            let unset = probed(name, None, false, &Arc::default(), &mut Down::new());
            assert_eq!(unset, check(name, CheckCode::NotSet, format!("{name} is unset")));
            assert!(!unset.ok, "{name}");
        }
    }

    /// KP3-E10: without tuning evidence a missing `tuning_root` passes and says that it is not needed. Every other case
    /// is `root_check`'s.
    #[test]
    fn a_tuning_root_that_is_not_needed_passes_and_says_so() {
        let s = Scratch::new("probe-tuning");
        let shares = Arc::new(FakeShares::new());
        let row = |root: Option<&str>, evidence: bool| {
            let (secrets, folders) = (MemorySecrets::new(), Arc::default());
            let (shares, down, cancel) = (Arc::clone(&shares) as _, &mut Down::new(), CancelToken::default());
            tuning_root_check(root, evidence, &shares, &secrets, &folders, down, &cancel)
        };
        let said = "not set, and not needed: no tuning evidence is kept";
        assert_eq!(row(None, false), check_passing("tuning_root", CheckCode::NotSet, said.to_string()));
        assert_eq!(check_text(&row(None, false)), "Not needed.");
        assert_eq!(row(None, true), check("tuning_root", CheckCode::NotSet, "tuning_root is unset".to_string()));
        let missing = s.0.join("no").join("tuning");
        for (root, ok) in [(&s.0, true), (&missing, false)] {
            let root = root.to_str();
            let probed = probed("tuning_root", root, false, &shares, &mut Down::new());
            assert_eq!(probed.ok, ok, "{}", probed.detail);
            for evidence in [false, true] {
                assert_eq!(row(root, evidence), probed);
            }
        }
    }

    /// Review round 1 of pull request 3 (R36): within one self-test, a root on a volume whose share did not answer
    /// takes that answer without asking again, and nothing is made for it.
    #[test]
    fn a_share_that_does_not_answer_is_asked_once_per_selftest() {
        let s = Scratch::new("down-once");
        let (staging, tuning) = (s.0.join("staging"), s.0.join("tuning"));
        let (staging, tuning) = (staging.to_str().unwrap(), tuning.to_str().unwrap());
        let shares = Arc::new(FakeShares::new());
        shares.same_volume(staging, tuning);
        shares.set_reach(staging, Reach::Unreachable("share down".to_string()));
        let mut down = Down::new();
        assert!(!probed("staging_root", Some(staging), false, &shares, &mut down).ok);
        let check = probed("tuning_root", Some(tuning), false, &shares, &mut down);
        assert!(!check.ok);
        assert_eq!(check.detail, format!("{tuning} is unreachable: share down"));
        assert_eq!(shares.reaches(tuning), 0);
        assert!(!Path::new(tuning).exists());
    }

    /// Review round 1 of pull request 3 (R36): a volume that answered is asked again for each root, so a share that
    /// drops between two checks is still seen.
    #[test]
    fn a_share_that_answers_is_asked_again_for_each_root() {
        let s = Scratch::new("answered-again");
        let (staging, tuning) = (s.0.join("staging"), s.0.join("tuning"));
        let (staging, tuning) = (staging.to_str().unwrap(), tuning.to_str().unwrap());
        let shares = Arc::new(FakeShares::new());
        shares.same_volume(staging, tuning);
        shares.set_reach(tuning, Reach::Unreachable("dropped".to_string()));
        let mut down = Down::new();
        let first = probed("staging_root", Some(staging), false, &shares, &mut down);
        assert!(first.ok, "{}", first.detail);
        let check = probed("tuning_root", Some(tuning), false, &shares, &mut down);
        assert!(!check.ok);
        assert_eq!(check.detail, format!("{tuning} is unreachable: dropped"));
    }

    /// Review round 1 of pull request 3 (R36): a root on another volume is still asked after one did not answer.
    #[test]
    fn another_volume_is_still_asked_after_one_did_not_answer() {
        let s = Scratch::new("other-volume");
        let staging = s.0.join("staging");
        let staging = staging.to_str().unwrap();
        let movies = s.0.join("movies");
        fs::create_dir(&movies).unwrap();
        let movies = movies.to_str().unwrap();
        let shares = Arc::new(FakeShares::new());
        shares.set_reach(staging, Reach::Unreachable("share down".to_string()));
        let mut down = Down::new();
        assert!(!probed("staging_root", Some(staging), false, &shares, &mut down).ok);
        let check = probed("movies_root", Some(movies), true, &shares, &mut down);
        assert!(check.ok, "{}", check.detail);
        assert_eq!(shares.reaches(movies), 1);
    }

    /// The share that the fake connector names as the volume of a scratch folder: the folder's file calls then run on
    /// every system, and its row is one of a folder on a share.
    const SHARE: &str = r"\\homeserver\media";
    const LOGIN: &str = r"share:\\homeserver\media";

    /// What is arranged for the work folder before its check.
    #[derive(Clone, Copy, Debug)]
    enum Case {
        Refused(NoReach),
        /// The share answers, and the calls on its files do not.
        HangsAtTheWrite,
        /// The folder and the one above it are not there.
        NoFolder,
        ReadOnly,
        Unset,
        SessionOnly,
        SessionWithStoredLogin,
        Free(u64),
    }

    /// A limit that a call which hangs passes soon, and a slow runner's other calls do not.
    fn short_limit() -> Duration {
        Duration::from_millis(250) * crate::testkit::ci_factor()
    }

    /// Makes `dir` refuse a new file. False when this process writes all the same, as root does; that is said past the
    /// test capture.
    #[cfg(unix)]
    fn refuse_writes(dir: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
        let refused = fs::write(dir.join("try"), "x").is_err();
        if !refused {
            let line = "skipped: the process writes through mode 0o555 (root), so a folder closed for writing was not \
                        checked\n";
            let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
        }
        refused
    }

    /// Makes `dir` refuse the probe's file: a folder has its name, and Windows then refuses the write as it does where
    /// the account may not write. A deny entry would not hold for the elevated runners.
    #[cfg(windows)]
    fn refuse_writes(dir: &Path) -> bool {
        fs::create_dir(dir.join(PROBE_FILE)).unwrap();
        true
    }

    /// The row of the work folder in `case`, asked through the bound the engine puts on every share call.
    fn work_folder(case: Case) -> Option<SelfTestCheck> {
        let s = Scratch::new("root-word");
        let folder = if matches!(case, Case::NoFolder) { s.0.join("absent").join("work") } else { s.0.join("work") };
        if !matches!(case, Case::NoFolder) {
            fs::create_dir(&folder).unwrap();
        }
        let root = folder.to_str().unwrap();
        let fake = Arc::new(FakeShares::new());
        fake.same_volume(SHARE, root);
        let mut secrets = MemorySecrets::new();
        let mut limit = Duration::from_secs(30);
        let mut hold = None;
        match case {
            Case::Refused(why) => fake.refuse(root, why),
            Case::HangsAtTheWrite => {
                limit = short_limit();
                hold = Some(fake.stall_listings(root));
            }
            Case::ReadOnly if !refuse_writes(&folder) => return None,
            Case::NoFolder | Case::ReadOnly | Case::Unset => {}
            Case::SessionOnly => fake.set_access(root, SESSION_ACCESS),
            Case::SessionWithStoredLogin => {
                fake.set_access(root, SESSION_ACCESS);
                secrets = secrets.with(LOGIN, "made-up-user\nmade-up-word");
            }
            Case::Free(bytes) => fake.set_free(root, bytes),
        }
        let shares: Arc<dyn ShareConnector> = Arc::new(Bounded::new(Arc::clone(&fake) as _, limit));
        let asked = (!matches!(case, Case::Unset)).then_some(root);
        let (down, cancel) = (&mut Down::new(), CancelToken::default());
        let row = root_check("staging_root", asked, false, &shares, &secrets, &Arc::default(), down, &cancel);
        drop(hold);
        assert_eq!(row.path.as_deref(), asked, "{case:?}");
        assert_eq!(row.host.as_deref(), asked.map(|_| "homeserver"), "{case:?}");
        assert_eq!(fake.free_reads(root), usize::from(row.ok), "{case:?}: the room is asked for last");
        assert_eq!(row.free_bytes.is_some(), row.ok, "{case:?}");
        Some(row)
    }

    #[test]
    fn a_root_says_why() {
        for (case, code, ok) in [
            (Case::Refused(NoReach::AsksLogin), CheckCode::AsksLogin, false),
            (Case::Refused(NoReach::LoginRefused), CheckCode::LoginRefused, false),
            (Case::Refused(NoReach::LoginBlocked), CheckCode::LoginBlocked, false),
            (Case::Refused(NoReach::OtherLogin), CheckCode::OtherLogin, false),
            (Case::Refused(NoReach::NoAnswer), CheckCode::NoAnswer, false),
            (Case::Refused(NoReach::NoShare), CheckCode::Missing, false),
            (Case::Refused(NoReach::NoAccess), CheckCode::NoAccess, false),
            (Case::HangsAtTheWrite, CheckCode::NoAnswer, false),
            (Case::NoFolder, CheckCode::Missing, false),
            (Case::ReadOnly, CheckCode::NoWrite, false),
            (Case::Unset, CheckCode::NotSet, false),
            (Case::SessionOnly, CheckCode::SessionLogin, true),
            (Case::SessionWithStoredLogin, CheckCode::Ok, true),
            (Case::Free(40_000_000_000), CheckCode::LittleRoom, true),
            (Case::Free(400_000_000_000), CheckCode::Ok, true),
        ] {
            let Some(row) = work_folder(case) else { continue };
            assert_eq!((row.code, row.ok), (code, ok), "{case:?}: {}", row.detail);
            assert_ne!(check_text(&row), row.detail, "{case:?} has a sentence");
        }
    }

    /// The computer's name comes from the root's own text, so also a share that never answered has it; a drive has
    /// none, and an unplugged one says so.
    #[test]
    fn a_root_that_was_not_reached_names_its_computer() {
        let shares = Arc::new(FakeShares::new());
        let off = |host: &str| format!("The computer {host} does not answer. Is it switched on?");
        for (root, host, said) in [
            (r"\\HomeServer\media\work", Some("HomeServer"), off("HomeServer")),
            ("//homeserver/media/work", Some("homeserver"), off("homeserver")),
            (r"Q:\work", None, "This drive is not there. Is it plugged in?".to_string()),
        ] {
            shares.refuse(root, NoReach::NoAnswer);
            let row = probed("staging_root", Some(root), false, &shares, &mut Down::new());
            assert_eq!((row.code, row.host.as_deref()), (CheckCode::NoAnswer, host), "{root}");
            assert_eq!(check_text(&row), said);
        }
    }

    /// A connector that gives no reason leaves its text to be read, and one that knows no volume was given no path.
    #[test]
    fn a_root_without_a_reason_shows_the_engines_text() {
        struct Nowhere;
        impl ShareConnector for Nowhere {
            fn reach(&self, root: &str) -> Reach {
                Reach::Unreachable(format!("{root} is neither a drive folder nor a share"))
            }
            fn free_bytes(&self, _: &str) -> io::Result<u64> {
                panic!("the room was asked for")
            }
            fn volume(&self, _: &str) -> Option<String> {
                None
            }
            fn try_login(&self, _: &str, _: &str, _: &str) -> Result<(), (NoReach, String)> {
                panic!("a login was tried")
            }
        }
        let nowhere: Arc<dyn ShareConnector> = Arc::new(Nowhere);
        let (secrets, folders) = (MemorySecrets::new(), Arc::default());
        let (down, cancel) = (&mut Down::new(), CancelToken::default());
        let row = root_check("staging_root", Some("Movies"), false, &nowhere, &secrets, &folders, down, &cancel);
        assert_eq!((row.code, row.ok), (CheckCode::NotAPath, false));
        let shares = Arc::new(FakeShares::new());
        shares.set_reach(r"\\homeserver\media", Reach::Unreachable("cable out".to_string()));
        let row = probed("movies_root", Some(r"\\homeserver\media"), true, &shares, &mut Down::new());
        assert_eq!((row.code, row.ok), (CheckCode::Failed, false));
        assert_eq!(check_text(&row), r"\\homeserver\media is unreachable: cable out");
        // A reason that only the system's own text says.
        shares.refuse(r"\\homeserver\media", NoReach::Other);
        let row = probed("movies_root", Some(r"\\homeserver\media"), true, &shares, &mut Down::new());
        assert_eq!((row.code, row.ok), (CheckCode::Failed, false));
        assert_eq!(check_text(&row), row.detail);
    }

    /// The second folder of a share that did not answer has the first one's word, also when the first hung at the
    /// write, and nothing of it is asked.
    #[test]
    fn the_second_folder_of_a_closed_share_has_its_word() {
        for hangs in [false, true] {
            let s = Scratch::new("down-word");
            let (staging, movies) = (s.0.join("staging"), s.0.join("movies"));
            fs::create_dir(&staging).unwrap();
            fs::create_dir(&movies).unwrap();
            let (staging, movies) = (staging.to_str().unwrap(), movies.to_str().unwrap());
            let fake = Arc::new(FakeShares::new());
            fake.same_volume(SHARE, staging);
            fake.same_volume(SHARE, movies);
            let hold = hangs.then(|| fake.stall_listings(staging));
            if !hangs {
                fake.refuse(staging, NoReach::LoginRefused);
            }
            let limit = if hangs { short_limit() } else { Duration::from_secs(30) };
            let shares: Arc<dyn ShareConnector> = Arc::new(Bounded::new(Arc::clone(&fake) as _, limit));
            let mut down = Down::new();
            let code = if hangs { CheckCode::NoAnswer } else { CheckCode::LoginRefused };
            let (secrets, folders) = (MemorySecrets::new(), Arc::default());
            let (down, cancel) = (&mut down, CancelToken::default());
            let first = root_check("staging_root", Some(staging), false, &shares, &secrets, &folders, down, &cancel);
            assert_eq!((first.code, first.ok), (code, false), "{}", first.detail);
            let second = tv_root_check(Some(movies), &shares, &secrets, &folders, down, &cancel);
            assert_eq!((second.code, second.host.as_deref()), (code, Some("homeserver")), "{}", second.detail);
            assert!(second.detail.starts_with(&format!("{movies} is unreachable: ")), "{}", second.detail);
            assert_eq!(fake.reaches(movies), 0);
            assert_eq!([fake.asked_again(staging), fake.asked_again(movies)], [1, 0], "a login is tried once more");
            assert!(fs::read_dir(movies).unwrap().next().is_none(), "something was made in it");
            if hangs {
                assert_eq!(first.detail, lazymkv_platform::did_not_answer(staging, limit));
            }
            drop(hold);
        }
    }

    /// The sentence of a login without rights says "let your account in. Then check again", so a check must have the
    /// login tried again, and before it asks the share.
    #[test]
    fn a_check_has_the_login_tried_again_before_it_asks_the_share() {
        let fake = Arc::new(FakeShares::new());
        fake.refuse(SHARE, NoReach::NoAccess);
        let gate = fake.stall(SHARE);
        let row = std::thread::scope(|scope| {
            let check = scope.spawn(|| probed("movies_root", Some(SHARE), true, &fake, &mut Down::new()));
            let asked = gate.wait_for_caller(Duration::from_secs(5) * crate::testkit::ci_factor());
            let before = fake.asked_again(SHARE);
            gate.release();
            assert_eq!((asked, before), (true, 1));
            check.join().unwrap()
        });
        assert_eq!((row.code, fake.asked_again(SHARE)), (CheckCode::NoAccess, 1));
    }

    /// File calls that go on after their limit make and write nothing: the row has long said that the share did not
    /// answer.
    #[test]
    fn a_share_that_comes_back_too_late_is_not_written_to() {
        let s = Scratch::new("late-write");
        let (absent, work, movies) = (s.0.join("absent"), s.0.join("work"), s.0.join("movies"));
        fs::create_dir(&work).unwrap();
        fs::create_dir(&movies).unwrap();
        // A late write would go over this file, and then delete it.
        fs::write(work.join(PROBE_FILE), "kept").unwrap();
        for (folder, library) in [(&absent, false), (&work, false), (&movies, true)] {
            let root = folder.to_str().unwrap();
            let fake = Arc::new(FakeShares::new());
            let gate = fake.stall_listings(root);
            let shares: Arc<dyn ShareConnector> = Arc::new(Bounded::new(Arc::clone(&fake) as _, short_limit()));
            let (secrets, folders) = (MemorySecrets::new(), Arc::default());
            let (down, cancel) = (&mut Down::new(), CancelToken::default());
            let row = root_check("a_root", Some(root), library, &shares, &secrets, &folders, down, &cancel);
            assert_eq!(row.code, CheckCode::NoAnswer, "{root}: {}", row.detail);
            gate.release();
            // The thread of the file calls keeps the connector until it ends.
            let deadline = std::time::Instant::now() + Duration::from_secs(5) * crate::testkit::ci_factor();
            while Arc::strong_count(&shares) > 1 && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(Arc::strong_count(&shares), 1, "{root}: the file calls did not end");
        }
        assert!(!absent.exists(), "the work folder was made");
        assert_eq!(fs::read_to_string(work.join(PROBE_FILE)).ok().as_deref(), Some("kept"));
        assert!(fs::read_dir(&movies).unwrap().next().is_none(), "something was made in the library");
    }

    /// Given up before any of its four steps, a check takes no further one, and what it wrote is removed.
    #[test]
    fn a_check_that_is_given_up_midway_removes_what_it_wrote() {
        for library in [false, true] {
            for steps in 0..=4 {
                let s = Scratch::new("given-up");
                let root = s.0.join("root");
                let dir = if library { root.join(PARTIAL_FOLDER) } else { root.clone() };
                if library {
                    fs::create_dir(&root).unwrap();
                }
                let asked = std::cell::Cell::new(0);
                let given_up = || {
                    asked.set(asked.get() + 1);
                    asked.get() > steps
                };
                let place = if library { Place::Library } else { Place::Own };
                let written = write_in(root.to_str().unwrap(), &dir, place, &given_up);
                assert_eq!(written.is_ok(), steps == 4, "{library} {steps}: {written:?}");
                assert_eq!(asked.get(), 4.min(steps + 1), "{library} {steps}: it went on");
                assert_eq!(dir.is_dir(), steps > 0, "{library} {steps}: the folder is made by the first step");
                let left = fs::read_dir(&dir).map(|files| files.count()).unwrap_or(0);
                assert_eq!(left, 0, "{library} {steps}: the probe's file is still there");
            }
        }
    }

    /// A full disk takes the file's name and not its text. The file is the check's own, so it goes away again, also
    /// when the check was given up in the meantime, and nothing else in the folder does.
    #[test]
    fn a_probe_whose_text_cannot_be_written_leaves_no_file() {
        for given_up_then in [false, true] {
            let s = Scratch::new("full-disk");
            fs::write(s.0.join("kept"), "the user's").unwrap();
            let given_up = std::cell::Cell::new(false);
            let written = probe_with(&s.0, &|| given_up.get(), |file| {
                file.write_all(b"lazymkv").unwrap();
                given_up.set(given_up_then);
                Err(io::ErrorKind::StorageFull.into())
            });
            let detail = format!("{}: {}", s.0.join(PROBE_FILE).display(), io::Error::from(io::ErrorKind::StorageFull));
            assert_eq!(written, Err((CheckCode::Failed, detail)), "{given_up_then}");
            let left: Vec<_> = fs::read_dir(&s.0).unwrap().map(|file| file.unwrap().file_name()).collect();
            assert_eq!(left, ["kept"], "{given_up_then}");
        }
        // What stands there and could not be opened was not written by this check.
        let s = Scratch::new("probe-name-taken");
        fs::create_dir(s.0.join(PROBE_FILE)).unwrap();
        assert!(probe(&s.0, &|| false).is_err());
        assert!(s.0.join(PROBE_FILE).is_dir());
    }

    /// The next work in a folder waits, however the folder is spelled; one in the folder above does not.
    #[test]
    fn a_folder_has_one_line_however_it_is_spelled() {
        let (folders, wait) = (Arc::new(Folders::default()), Duration::from_secs(20) * crate::testkit::ci_factor());
        let first = folders.turn(r"\\homeserver\media\New");
        let ended = Arc::new(AtomicBool::new(false));
        // Whether the first turn had ended when this one came. A turn that never comes fails the test at its limit.
        let turn = |name: &'static str| {
            let (line, first_ended, (sent, came)) = (Arc::clone(&folders), Arc::clone(&ended), channel());
            thread::spawn(move || {
                let turn = line.turn(name);
                let after = first_ended.load(Ordering::SeqCst);
                drop(turn);
                sent.send(after)
            });
            came
        };
        let next = turn("//HOMESERVER/media/new/");
        let deadline = std::time::Instant::now() + wait;
        while folders.len() < 2 && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(turn(r"\\homeserver\media").recv_timeout(wait), Ok(false), "the folder above waited");
        ended.store(true, Ordering::SeqCst);
        drop(first);
        assert_eq!(next.recv_timeout(wait), Ok(true), "it did not wait, or its turn never came");
        assert_eq!(folders.len(), 0);
    }

    /// Given up before the probe, a check also leaves a file there that an earlier one could not remove.
    #[test]
    fn a_check_that_is_given_up_removes_nothing_either() {
        let s = Scratch::new("given-up-earlier-file");
        let earlier = s.0.join(PROBE_RENAMED);
        fs::write(&earlier, "of an earlier check").unwrap();
        assert!(probe(&s.0, &|| true).is_err());
        assert!(earlier.is_file(), "the earlier check's file was removed");
        // The removal of the earlier file can be the call that hangs: nothing is written after it.
        let small = s.0.join(PROBE_FILE);
        fs::write(&small, "of a newer check").unwrap();
        assert!(probe(&s.0, &|| !earlier.exists()).is_err());
        assert_eq!(fs::read_to_string(&small).ok().as_deref(), Some("of a newer check"));
        assert_eq!(probe(&s.0, &|| false), Ok(()));
        assert!(fs::read_dir(&s.0).unwrap().next().is_none(), "a whole probe leaves nothing");
    }

    /// Windows says "not found" of a share that has just gone, too. So a folder on a share is called missing only when
    /// the share still answers, and else the row has the share's answer, as has the next folder there.
    #[test]
    fn a_share_that_drops_after_it_answered_is_not_a_missing_folder() {
        let s = Scratch::new("drops");
        let absent = s.0.join("absent").join("folder");
        let root = absent.to_str().unwrap();
        for library in [false, true] {
            for (on_a_share, drops, code, reaches) in [
                (true, true, CheckCode::NoAnswer, 2),
                (true, false, CheckCode::Missing, 2),
                (false, true, CheckCode::Missing, 1),
            ] {
                let fake = Arc::new(FakeShares::new());
                if on_a_share {
                    fake.same_volume(SHARE, root);
                }
                if drops {
                    fake.refuse_after(root, 1, NoReach::NoAnswer);
                }
                let mut down = Down::new();
                let row = probed("a_root", Some(root), library, &fake, &mut down);
                let case = format!("{library} {on_a_share} {drops}: {}", row.detail);
                assert_eq!((row.code, row.ok), (code, false), "{case}");
                assert_eq!((fake.reaches(root), fake.asked_again(root)), (reaches, 1), "{case}");
                assert_eq!(row.detail.starts_with(&format!("{root} is unreachable: ")), code == CheckCode::NoAnswer);
                assert_eq!(down.get(SHARE).and_then(|(_, why)| *why),
                           (code == CheckCode::NoAnswer).then_some(NoReach::NoAnswer), "{case}");
            }
        }
    }

    /// Several words at once: a failure goes before a warning, and the login before the room.
    #[test]
    fn the_most_important_word_is_said() {
        let s = Scratch::new("root-words");
        let root = s.0.to_str().unwrap();
        let shares = Arc::new(FakeShares::new());
        shares.same_volume(SHARE, root);
        shares.set_access(root, SESSION_ACCESS);
        shares.set_free(root, 1_000);
        let row = |secrets: &MemorySecrets| {
            let (shares, folders) = (Arc::clone(&shares) as _, Arc::default());
            let (down, cancel) = (&mut Down::new(), CancelToken::default());
            root_check("staging_root", Some(root), false, &shares, secrets, &folders, down, &cancel)
        };
        let none = MemorySecrets::new();
        assert_eq!((row(&none).code, row(&none).free_bytes), (CheckCode::SessionLogin, Some(1_000)));
        // A stored value that is no login lets nobody in after a restart.
        assert_eq!(row(&MemorySecrets::new().with(LOGIN, "made-up-user")).code, CheckCode::SessionLogin);
        assert_eq!(row(&MemorySecrets::new().with(LOGIN, "made-up-user\nmade-up-word")).code, CheckCode::LittleRoom);
        shares.set_free_error(root, "the room cannot be read");
        let stored = MemorySecrets::new().with(LOGIN, "made-up-user\nmade-up-word");
        assert_eq!((row(&stored).code, row(&stored).ok, row(&stored).free_bytes), (CheckCode::Ok, true, None));
        if refuse_writes(&s.0) {
            assert_eq!((row(&none).code, row(&none).ok), (CheckCode::NoWrite, false));
        }
    }

    #[test]
    fn only_the_work_folder_warns_of_little_room() {
        let s = Scratch::new("root-room");
        let root = s.0.to_str();
        let shares = Arc::new(FakeShares::new());
        shares.set_free(root.unwrap(), 40_000_000_000);
        for (name, library) in [("movies_root", true), ("tv_root", true), ("tuning_root", false)] {
            let row = probed(name, root, library, &shares, &mut Down::new());
            assert_eq!((row.code, row.free_bytes), (CheckCode::Ok, Some(40_000_000_000)), "{name}");
            assert_eq!(check_text(&row), "lazymkv can save here. 40 GB free.");
        }
        for (free, code) in [(ROOM_FOR_A_DISC - 1, CheckCode::LittleRoom), (ROOM_FOR_A_DISC, CheckCode::Ok)] {
            shares.set_free(root.unwrap(), free);
            let row = probed("staging_root", root, false, &shares, &mut Down::new());
            assert_eq!((row.code, row.ok), (code, true), "{free}");
        }
    }

    /// Only a refused access is `NoWrite`: a file that stands where the partial folder goes is another fault.
    #[test]
    fn a_probe_that_fails_for_another_reason_shows_its_text() {
        let s = Scratch::new("root-other-fault");
        fs::write(s.0.join(PARTIAL_FOLDER), "a file").unwrap();
        let row = probed("movies_root", s.0.to_str(), true, &Arc::default(), &mut Down::new());
        assert_eq!((row.code, row.ok), (CheckCode::Failed, false), "{}", row.detail);
        assert_eq!(check_text(&row), row.detail);
    }

    /// A folder that this account may not even look at is not called missing.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_may_not_be_looked_at_is_not_called_missing() {
        use std::os::unix::fs::PermissionsExt;
        let s = Scratch::new("root-closed");
        let closed = s.0.join("closed");
        let folder = closed.join("movies");
        fs::create_dir_all(&folder).unwrap();
        let mode = |mode| fs::set_permissions(&closed, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o000);
        let seen = fs::metadata(&folder).is_ok();
        let rows = [("movies_root", true), ("staging_root", false)]
            .map(|(name, library)| probed(name, folder.to_str(), library, &Arc::default(), &mut Down::new()));
        mode(0o755);
        if seen {
            let line = "skipped: the process looks through mode 0o000 (root), so \
                        a_folder_that_may_not_be_looked_at_is_not_called_missing did not run\n";
            let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
            return;
        }
        for row in rows {
            assert_eq!((row.code, row.ok), (CheckCode::NoAccess, false), "{}", row.detail);
        }
    }

    #[test]
    fn the_token_check_is_get_3_authentication() {
        let http = RecordedTransport::new();
        http.answer(&lazymkv_clients::authentication_url(), 200, b"{\"success\":true}");
        let check = token_check(&http, Some("test-token"));
        assert!(check.ok);
        let (url, headers) = http.requests().pop().unwrap();
        assert_eq!(url, "https://api.themoviedb.org/3/authentication");
        assert!(headers.contains(&("Authorization".to_string(), "Bearer test-token".to_string())));
        let refused = RecordedTransport::new();
        refused.answer(&lazymkv_clients::authentication_url(), 401, b"");
        let check = token_check(&refused, Some("test-token"));
        assert!(!check.ok && check.detail.contains("401"));
        assert!(!token_check(&RecordedTransport::new(), None).ok);
    }

    /// No request can carry such a token, so TMDb is not asked, and the key is wrong, not TMDb silent. Nothing is cut
    /// off it: what is tried and what is stored must be the same.
    #[test]
    fn a_token_with_a_line_break_is_refused_without_a_request() {
        let tokens = ["test-token\n", "test-token\r\n", "\ntest-token", "test\ntoken", "test\ttoken",
            "test\u{7f}token"];
        for token in tokens {
            let http = RecordedTransport::new();
            http.answer(&authentication_url(), 200, b"");
            let detail = "the token holds a line break or another character that no token has";
            assert_eq!(token_check(&http, Some(token)), check("tmdb_token", CheckCode::KeyRefused, detail.to_string()));
            assert!(http.requests().is_empty(), "{token:?}: TMDb was asked");
        }
    }

    /// Only 401 is a no to the key. Every other answer is TMDb's own trouble, and no answer is no answer.
    #[test]
    fn the_token_check_says_why() {
        let told = |status: u16| {
            let http = RecordedTransport::new();
            http.answer(&authentication_url(), status, b"");
            token_check(&http, Some("test-token"))
        };
        for (row, code, detail) in [
            (told(200), CheckCode::Ok, "TMDb answered 200 to the token"),
            (told(401), CheckCode::KeyRefused, "TMDb answered 401 to the token"),
            (told(403), CheckCode::Failed, "TMDb answered 403 to the token"),
            (told(500), CheckCode::Failed, "TMDb answered 500 to the token"),
            (token_check(&RecordedTransport::new(), None), CheckCode::NotSet, "no tmdb_token is set"),
        ] {
            assert_eq!(row, check("tmdb_token", code, detail.to_string()));
            assert_eq!(row.ok, code == CheckCode::Ok, "{detail}");
        }
        let silent = token_check(&RecordedTransport::new(), Some("test-token"));
        assert_eq!((silent.code, silent.ok), (CheckCode::NoAnswer, false), "{}", silent.detail);
        assert!(!silent.detail.contains("test-token"));
    }

    /// The rows that pass, beside `Ok` itself, are those that hold no disc up.
    #[test]
    fn whether_a_row_passed_follows_from_its_word() {
        let passing = [CheckCode::Ok, CheckCode::SwitchedOff, CheckCode::ModeOff, CheckCode::SessionLogin,
            CheckCode::LittleRoom, CheckCode::NoKey, CheckCode::Trial];
        for code in CheckCode::ALL {
            let row = check("movies_root", code, "said".to_string());
            assert_eq!((row.ok, row.code), (passing.contains(&code), code), "{code:?}");
            assert_eq!(check_passing("movies_root", code, "said".to_string()), SelfTestCheck { ok: true, ..row });
        }
    }

    /// A folder that opened and can be written to is not closed, whatever else there is to say of it, and a check that
    /// did not run says nothing of the folder.
    #[test]
    fn a_folder_is_closed_unless_it_opened_or_was_not_looked_at() {
        let not_closed = [CheckCode::Ok, CheckCode::LittleRoom, CheckCode::SessionLogin, CheckCode::Cancelled,
            CheckCode::NotChecked, CheckCode::SwitchedOff, CheckCode::ModeOff, CheckCode::NoKey, CheckCode::Trial];
        for code in CheckCode::ALL {
            let row = check("movies_root", code, "said".to_string());
            assert_eq!(folder_closed(&row), !not_closed.contains(&code), "{code:?}");
        }
        assert!(!folder_closed(&check_passing("tv_root", CheckCode::NotSet, "said".to_string())));
    }

    #[test]
    fn the_folders_that_are_set_come_in_the_order_of_the_message() {
        let settings = |movies: &str, tv: Option<&str>, staging: &str| Settings {
            staging_root: Some(staging.to_string()),
            movies_root: Some(movies.to_string()),
            tv_root: tv.map(str::to_string),
            tuning_root: Some("/tuning".to_string()),
            ..Settings::default()
        };
        let set = |settings: &Settings| -> Vec<String> {
            set_folders(settings).into_iter().map(|(name, root)| format!("{name} {root}")).collect()
        };
        let all = set(&settings("/movies", Some("/shows"), "/work"));
        assert_eq!(all, ["movies_root /movies", "tv_root /shows", "staging_root /work"]);
        assert_eq!(set(&settings("  ", None, "/work")), ["staging_root /work"]);
        assert_eq!(set(&Settings::default()), [""; 0]);
    }

    #[test]
    fn a_found_tool_is_judged_against_its_minimum() {
        let judged = |v: Option<&str>, m: Option<&str>| judged("ffmpeg", v, m);
        let unjudged = "could not be judged against the minimum 7.0";
        assert_eq!(judged(Some("9.0.2"), Some("7.0")), (CheckCode::Ok, "ffmpeg 9.0.2".to_string()));
        assert_eq!(judged(Some("6.1.1-3ubuntu5"), Some("7.0")),
                   (CheckCode::BelowMinimum, "ffmpeg is version 6.1.1-3ubuntu5, below the minimum 7.0".to_string()));
        assert_eq!(judged(Some("N-121000-g5d8a9d5e3b"), Some("7.0")),
                   (CheckCode::Ok, format!("ffmpeg N-121000-g5d8a9d5e3b; the version {unjudged}")));
        assert_eq!(judged(None, Some("7.0")),
                   (CheckCode::Ok, format!("ffmpeg printed no version; it {unjudged}")));
        assert_eq!(judged(Some("21.0.2"), None), (CheckCode::Ok, "ffmpeg 21.0.2".to_string()));
        assert_eq!(judged(None, None), (CheckCode::Ok, "ffmpeg printed no version".to_string()));
    }

    /// The review of pull request #21 (X3): a version run that completed is judged as before, whatever its exit code,
    /// and keeps its version; one that could not run, that the header limit killed or that was cancelled fails the
    /// check with no version.
    #[test]
    fn a_version_run_that_did_not_complete_fails_the_check() {
        let text = |code: CheckCode, detail: &str, version: Option<&str>| {
            (code, detail.to_string(), version.map(str::to_string))
        };
        let minimum = Some("7.0");
        assert_eq!(version_check("ffmpeg", VersionRun::Completed(Some("7.1".to_string())), minimum),
                   text(CheckCode::Ok, "ffmpeg 7.1", Some("7.1")));
        assert_eq!(version_check("ffmpeg", VersionRun::Completed(Some("6.1.1".to_string())), minimum),
                   text(CheckCode::BelowMinimum, "ffmpeg is version 6.1.1, below the minimum 7.0", Some("6.1.1")));
        assert_eq!(version_check("ffmpeg", VersionRun::Completed(None), minimum),
                   text(CheckCode::Ok, "ffmpeg printed no version; it could not be judged against the minimum 7.0",
                        None));
        assert_eq!(version_check("java", VersionRun::Completed(None), None),
                   text(CheckCode::Ok, "java printed no version", None));
        assert_eq!(version_check("ffmpeg", VersionRun::NotRun("access is denied".to_string()), minimum),
                   text(CheckCode::NotRun, "ffmpeg could not run: access is denied", None));
        assert_eq!(version_check("mkvmerge", VersionRun::PastLimit, Some("65.0")),
                   text(CheckCode::NotRun,
                        "mkvmerge did not finish its version run within the header limit and was killed", None));
        assert_eq!(version_check("java", VersionRun::Cancelled, None),
                   text(CheckCode::Cancelled, "the version run was cancelled", None));
    }

    /// The review of pull request #21 (X3): a program that cannot start gives `VersionRun::NotRun`, not a completed run
    /// that printed no version.
    #[test]
    fn a_program_that_cannot_start_is_a_version_run_that_did_not_run() {
        use std::time::Duration;
        let s = Scratch::new("version-not-run");
        let host = FakeHost::new("2026-10-23", 1_792_800_000);
        let guard = lazymkv_platform::native_guard();
        let second = Duration::from_secs(1);
        let limits = Limits { header: second * 10, scan: second, exit_wait: second, after_kill: Duration::ZERO,
            stall: second, no_line: second, read_error_rate: 20, read_errors: second };
        let on_output = |_: OutputStream, _: &str| {};
        let on_progress = |_: f64| {};
        let ctx = ToolCtx {
            guard: guard.as_ref(),
            host: &host,
            limits: &limits,
            cancel: CancelToken::default(),
            on_output: &on_output,
            on_progress: &on_progress,
        };
        let out = s.0.join("selftest").join("ffmpeg-version.txt");
        let run = tool_version(&ctx, Tool::Ffmpeg, &s.0.join("no-such-tool"), &out);
        assert!(matches!(run, VersionRun::NotRun(_)), "{run:?}");
    }

    #[test]
    fn version_lines_are_read_per_tool() {
        use lazymkv_core::job::Tool;
        assert_eq!(version_in(Tool::Mkvmerge, "mkvmerge v88.0 ('Synthetic') 64-bit\n", "").as_deref(), Some("88.0"));
        assert_eq!(version_in(Tool::Ffprobe, "ffprobe version 7.1 Copyright\n", "").as_deref(), Some("7.1"));
        assert_eq!(version_in(Tool::Ffmpeg, "ffmpeg version 7.1 Copyright\n", "").as_deref(), Some("7.1"));
        assert_eq!(version_in(Tool::Java, "", "openjdk version \"21.0.2\" 2024-01-16\n").as_deref(), Some("21.0.2"));
        assert_eq!(version_in(Tool::Mkvmerge, "something else\n", ""), None);
    }

    #[test]
    fn the_recorded_check_survives_a_reopen() {
        let s = Scratch::new("makemkv-check");
        let mut state = MakeMkvState::open(&s.0);
        assert!(!state.observe(Some("2.0.0".to_string()), None, false, None));
        let reopened = MakeMkvState::open(&s.0);
        assert_eq!(reopened.recorded, Some((Some("2.0.0".to_string()), None)));
        assert!(s.0.join("selftest/makemkv-check.json").is_file());
    }

    #[test]
    fn a_share_recheck_reaches_the_roots_its_return_uses() {
        use lazymkv_core::job::State;
        use lazymkv_platform::fakes::FakeShares;
        // A real folder: the re-check makes the staging root (review round 1 of pull request 3, R26).
        let s = Scratch::new("recheck-roots");
        let settings = Settings {
            staging_root: Some(s.0.to_str().unwrap().to_string()),
            movies_root: Some("/movies".to_string()),
            ..Settings::default()
        };
        let shares = FakeShares::new();
        shares.set_reach("/movies", Reach::Unreachable("cable out".to_string()));
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
        assert_eq!(share_back(&waiting_for_share(State::Remuxing), &settings, &shares), None);
        // Review round 1, V15: a Planned return's CheckSpace reads the library root too.
        let planned = || waiting_for_share(State::Planned { mode: lazymkv_core::plan::Mode::Direct });
        assert_eq!(share_back(&planned(), &settings, &shares), None);
        shares.set_reach("/movies", Reach::Reachable);
        assert_eq!(share_back(&waiting_for_share(State::Remuxing), &settings, &shares), Some(Event::ShareBack));
        assert_eq!(share_back(&planned(), &settings, &shares), Some(Event::ShareBack));
    }

    /// T36-R14, T36-R23: a copy, the CheckSpace before it and an extraction read staging alone, so a job waiting for
    /// the share to return to Copying, to Extracting or to Planned in copy mode is checked on staging alone, and a
    /// library that does not answer keeps none of them waiting. A Direct plan's return still waits for the library.
    #[test]
    fn a_share_recheck_of_a_copy_or_an_extraction_reaches_staging_alone() {
        use lazymkv_core::job::State;
        use lazymkv_core::plan::Mode;
        let s = Scratch::new("recheck-copy");
        let settings = Settings {
            staging_root: Some(s.0.to_str().unwrap().to_string()),
            movies_root: Some("/movies".to_string()),
            ..Settings::default()
        };
        let shares = FakeShares::new();
        shares.set_reach("/movies", Reach::Unreachable("cable out".to_string()));
        for state in [State::Copying, State::Extracting, State::Planned { mode: Mode::Copy }] {
            let name = state.as_str();
            assert_eq!(share_back(&waiting_for_share(state), &settings, &shares), Some(Event::ShareBack), "{name}");
        }
        assert_eq!(shares.reaches("/movies"), 0, "the library was asked");
        assert_eq!(share_back(&waiting_for_share(State::Planned { mode: Mode::Direct }), &settings, &shares), None);
    }

    /// A job `abc-1` in AwaitingSpace returning to `return_to`, with movie-direct-copy-plan's plan made with
    /// `direct_candidates_max` 0 (copy mode), in `job_dir` with a meta.json of 1,000,000 bytes.
    fn waiting_for_space_in_copy_mode(return_to: State, job_dir: &Path, settings: &Settings) -> RecheckJob {
        use lazymkv_core::disc::disc;
        use lazymkv_core::lookup::LookupInputs;
        use lazymkv_core::plan::movie::LibraryFacts;
        use lazymkv_core::plan::{plan as make_plan, Mode, PlanInputs};
        use lazymkv_core::robot::parse;
        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy-plan/scan.txt");
        let typed = disc(&parse(&fs::read_to_string(scan).unwrap())).unwrap();
        let planning = Settings { direct_candidates_max: 0, ..settings.clone() };
        let plan = make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("ABC"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &planning,
        })
        .unwrap();
        assert_eq!(plan.mode, Mode::Copy);
        fs::write(job_dir.join("meta.json"), r#"{"total_bytes": 1000000}"#).unwrap();
        let mut record = waiting_for_share(return_to.clone());
        record.state = State::AwaitingSpace { return_to: Box::new(return_to) };
        record.plan = Some(plan);
        RecheckJob { record, settings: settings.clone(), job_dir: job_dir.to_path_buf() }
    }

    /// T36-R14, T36-R23: a job waiting for space to return to Planned in copy mode, or to Copying, is checked as the
    /// CheckSpace before the copy checks it (Task 7): staging alone, for the disc's size plus 2 percent, promised as
    /// Rip. A library with no room keeps it waiting no longer, and nothing is promised on the library.
    #[test]
    fn a_space_recheck_before_a_copy_runs_the_copys_check() {
        use crate::room::NoRoom;
        use crate::space::{Promises, PromisedStep};
        use lazymkv_core::job::State;
        use lazymkv_core::plan::{staging_bytes_needed, Mode};
        let s = Scratch::new("recheck-copy-space");
        let settings = Settings {
            staging_root: Some("/s".to_string()),
            movies_root: Some("/m".to_string()),
            ..Settings::default()
        };
        let shares = FakeShares::new();
        shares.set_free("/m", 0);
        for return_to in [State::Planned { mode: Mode::Copy }, State::Copying] {
            let name = return_to.as_str();
            let job = waiting_for_space_in_copy_mode(return_to.clone(), &s.0, &settings);
            let needed = staging_bytes_needed(job.record.plan.as_ref().unwrap(), 1_000_000);
            shares.set_free("/s", needed - 1);
            let promises = Mutex::new(Promises::default());
            let freed = |promises: &Mutex<Promises>| {
                space_freed(&job, &return_to, &shares, promises, &NoRoom, &|_, _| {}, &|| false)
            };
            assert_eq!(freed(&promises), None, "{name}: staging is short");
            shares.set_free("/s", needed);
            assert_eq!(freed(&promises), Some(Event::SpaceFreed), "{name}");
            let promised = promises.lock().unwrap();
            assert_eq!(promised.promised(&volume_of(&shares, "/s"), "other-1"), needed, "{name}");
            assert_eq!(promised.promised(&volume_of(&shares, "/m"), "other-1"), 0, "{name}");
            drop(promised);
            promises.lock().unwrap().release("abc-1", PromisedStep::Rip);
        }
        assert_eq!(shares.free_reads("/m"), 0, "the library was read");
    }

    /// Ruling W21 (S81 amended): AwaitingShare's re-check also reads free space, and an error there keeps the job
    /// waiting.
    #[test]
    fn a_share_recheck_waits_while_the_free_space_cannot_be_read() {
        use lazymkv_core::job::State;
        use lazymkv_platform::fakes::FakeShares;
        // A real folder: the re-check makes the staging root (review round 1 of pull request 3, R26).
        let s = Scratch::new("recheck-free");
        let staging = s.0.to_str().unwrap().to_string();
        let settings = Settings { staging_root: Some(staging.clone()), ..Settings::default() };
        let shares = FakeShares::new();
        shares.set_free_error(&staging, "access is denied");
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), None);
        shares.set_free(&staging, 1);
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
    }

    /// engine.md:589, Ruling W21: a staging root `make_root` could not make keeps the job waiting; once its parent
    /// exists, the re-check makes it as CheckSpace would next (review round 1 of pull request 3, R26).
    #[test]
    fn a_share_recheck_waits_while_the_staging_root_cannot_be_made() {
        use lazymkv_core::job::State;
        use lazymkv_platform::fakes::FakeShares;
        let s = Scratch::new("recheck-root");
        let engine = s.0.join("absent").join("engine");
        let settings = Settings { staging_root: Some(engine.to_str().unwrap().to_string()), ..Settings::default() };
        let shares = FakeShares::new();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), None);
        std::fs::create_dir(s.0.join("absent")).unwrap();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
        assert!(engine.is_dir(), "the re-check did not make the root");
    }

    /// Review round 1 of pull request 3 (R26): a staging root whose parent is a folder but which cannot be created
    /// keeps the job waiting, and the re-check makes it once it can. Unix only (mode 0o555 on the parent); skipped as
    /// root, which the mode does not stop, with a `skipped:` line written past the test capture (a direct stderr write,
    /// not `eprintln!`, which the harness captures; the round's final review, W16). Not on Windows: a deny entry on the
    /// parent is not reliable against the elevated runners.
    #[cfg(unix)]
    #[test]
    fn a_share_recheck_waits_while_the_staging_root_cannot_be_created() {
        use lazymkv_core::job::State;
        use std::os::unix::fs::PermissionsExt;
        /// Restores the parent's mode when the test ends, so the scratch folder can be removed.
        struct RestoreMode(PathBuf);
        impl Drop for RestoreMode {
            fn drop(&mut self) {
                let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
            }
        }
        let s = Scratch::new("recheck-root-mode");
        let parent = s.0.join("parent");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o555)).unwrap();
        let restore = RestoreMode(parent.clone());
        let probe = parent.join("probe");
        if fs::create_dir(&probe).is_ok() {
            let _ = fs::remove_dir(&probe);
            // Root writes through mode 0o555: say so past the test capture, so a pass without R26 checked is visible.
            let line = "skipped: the process writes through mode 0o555 (root), so \
                        a_share_recheck_waits_while_the_staging_root_cannot_be_created did not run\n";
            let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
            return;
        }
        let engine = parent.join("engine");
        let settings = Settings { staging_root: Some(engine.to_str().unwrap().to_string()), ..Settings::default() };
        let shares = FakeShares::new();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), None);
        assert!(!engine.exists());
        drop(restore);
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
        assert!(engine.is_dir());
    }

    /// Review round 1 of pull request 3 (V11): a staging root that exists and is not a folder keeps the job waiting.
    #[test]
    fn a_share_recheck_waits_while_the_staging_root_is_a_file() {
        use lazymkv_core::job::State;
        use lazymkv_core::testsupport::ScratchExt;
        let s = Scratch::new("recheck-root-file");
        let engine = s.write_path("engine", "x");
        let settings = Settings { staging_root: Some(engine.to_str().unwrap().to_string()), ..Settings::default() };
        let shares = FakeShares::new();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), None);
        std::fs::remove_file(&engine).unwrap();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
        assert!(engine.is_dir(), "the re-check did not make the root (R26)");
    }

    /// A listing that printed no version says nothing about MakeMKV's version (a makemkvcon that started and died),
    /// so it is not observed: no change is raised and the recorded check stays (ruling at the final review).
    #[test]
    fn a_listing_with_no_version_is_not_observed() {
        let s = Scratch::new("makemkv-no-version");
        let makemkv = MakeMkv::new(MakeMkvState::open(&s.0));
        makemkv.observe(Some("2.0.0".to_string()), None, false, None);
        assert!(!makemkv.take_changed());
        makemkv.observe(None, None, true, Some("T-made-up"));
        assert!(!makemkv.take_changed());
        assert_eq!(MakeMkvState::open(&s.0).recorded, Some((Some("2.0.0".to_string()), None)));
        makemkv.observe(Some("2.0.0".to_string()), None, false, None);
        assert!(!makemkv.take_changed());
    }

    /// A CheckEnv over fakes and `data`, with a memory of judged tools of its own.
    pub(crate) fn fake_env(data: &Path) -> CheckEnv {
        CheckEnv {
            data: data.to_path_buf(),
            resources: None,
            path_var: None,
            limits_override: None,
            processes: lazymkv_platform::native_guard(),
            host: Arc::new(FakeHost::new("2026-10-23", 1_792_800_000)),
            http: Arc::new(RecordedTransport::new()),
            secrets: Arc::new(MemorySecrets::new()),
            java_in_use: Arc::new(Mutex::new(None)),
            makemkv: Arc::new(MakeMkv::new(MakeMkvState { last: None, recorded: None, seen_key: None, file: None })),
            cancel: CancelToken::default(),
            shares: Arc::new(FakeShares::new()),
            own: Arc::default(),
            folders: Arc::default(),
            judged: Arc::new(JudgedTools::default()),
            room: Arc::new(crate::room::NoRoom),
            room_log: Arc::new(|_, _| {}),
            agent: bare_seam(&Arc::default()),
            autostart: Arc::new(FakeAutostart::new()),
        }
    }

    /// A tool that lazymkv brings is missing or broken when the installation is; one that the settings name is not, so
    /// its row shows the engine's text. MakeMKV and Java never come with lazymkv, so their words stay.
    #[test]
    fn a_tool_that_the_settings_name_shows_the_engines_text() {
        let s = Scratch::new("tool-named");
        let env = CheckEnv { resources: Some(s.0.join("resources")), ..fake_env(&s.0) };
        fs::create_dir(s.0.join("resources")).unwrap();
        let tools = [Tool::Mkvmerge, Tool::Ffprobe, Tool::Ffmpeg];
        let nowhere = s.0.join("nowhere").display().to_string();
        let mut named = Settings::default();
        named.tool_paths.mkvmerge = Some(nowhere.clone());
        named.tool_paths.ffprobe = Some(nowhere.clone());
        named.tool_paths.ffmpeg = Some(nowhere);
        let word = |settings: &Settings, tool: Tool| {
            let row = env.tool_check(settings, tool);
            assert_eq!(row.minimum.as_deref(), toolver::minimum(tool), "{tool:?}");
            assert!(!row.ok, "{tool:?}: {}", row.detail);
            row.code
        };
        for tool in tools {
            assert_eq!(word(&Settings::default(), tool), CheckCode::NotFound, "{tool:?}");
            assert_eq!(word(&named, tool), CheckCode::Failed, "{tool:?}");
        }
        assert_eq!(word(&Settings::default(), Tool::Java), CheckCode::NotFound);
        assert_eq!(env.makemkv_check(&Settings::default(), false).code, CheckCode::NotFound);
        // Now each is there and does not run: it is no program.
        for tool in tools {
            let file = s.0.join("resources").join(exe_name(tool));
            fs::write(&file, "no program\n").unwrap();
            let mut own = Settings::default();
            let path = match tool {
                Tool::Mkvmerge => &mut own.tool_paths.mkvmerge,
                Tool::Ffprobe => &mut own.tool_paths.ffprobe,
                _ => &mut own.tool_paths.ffmpeg,
            };
            *path = Some(file.display().to_string());
            assert_eq!(word(&Settings::default(), tool), CheckCode::NotRun, "{tool:?}");
            assert_eq!(word(&own, tool), CheckCode::Failed, "{tool:?}");
        }
    }

    /// How a made-up `makemkvcon` goes on once it has printed its lines.
    #[derive(Clone, Copy, Debug)]
    enum Then {
        Ends,
        /// It says nothing more and does not end.
        Hangs,
        /// It prints nothing, because it does not start.
        NeverStarts,
    }

    /// The runner of one made-up `makemkvcon`, which is also its child and, once `killed`, the end of its output.
    #[derive(Clone)]
    struct MadeUp {
        prints: String,
        then: Then,
        killed: Arc<AtomicBool>,
    }

    impl ProcessGuard for MadeUp {
        fn spawn(&self, _: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
            match self.then {
                Then::NeverStarts => Err(io::Error::from(io::ErrorKind::PermissionDenied)),
                Then::Ends | Then::Hangs => Ok(Box::new(self.clone())),
            }
        }
    }

    impl GuardedChild for MadeUp {
        fn take_stdout(&mut self) -> Box<dyn io::Read + Send> {
            Box::new(io::Read::chain(io::Cursor::new(self.prints.clone()), self.clone()))
        }
        fn take_stderr(&mut self) -> Box<dyn io::Read + Send> {
            Box::new(io::empty())
        }
        fn killer(&self) -> KillHandle {
            let killed = Arc::clone(&self.killed);
            kill_handle(move || {
                killed.store(true, Ordering::SeqCst);
                Ok(())
            })
        }
        fn wait(&mut self) -> io::Result<Option<i32>> {
            io::Read::read(self, &mut [])?;
            Ok(matches!(self.then, Then::Ends).then_some(0))
        }
    }

    impl io::Read for MadeUp {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            while matches!(self.then, Then::Hangs) && !self.killed.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(0)
        }
    }

    /// The message with which every whole listing ends.
    const LAST: &str = "MSG:5010,0,0,\"Failed to open disc\",\"Failed to open disc\"\n";

    /// Limits that do not pass, and then three sets of which one passes at once: the header's, the silence's and the
    /// wait for the exit.
    fn listing_limits(settings: &Settings) -> [Limits; 4] {
        let long = Duration::from_secs(60) * crate::testkit::ci_factor();
        let short = Duration::from_millis(50);
        let limits = Limits { header: long, exit_wait: long, no_line: long, after_kill: Duration::ZERO,
            ..Limits::from_settings(settings) };
        [limits, Limits { header: short, ..limits }, Limits { no_line: short, ..limits },
            Limits { exit_wait: short, ..limits }]
    }

    /// Every way a drive listing of the check can end has its word; what `check_text` needs for its sentence is there.
    #[test]
    fn every_end_of_the_drive_listing_has_its_word() {
        let version = |number: &str| format!("MSG:1005,0,1,\"MakeMKV v{number} win(x64-release) started\",\"%1 \
            started\",\"MakeMKV v{number} win(x64-release)\"\n");
        let last = LAST;
        let (new, old) = (version("2.0.0"), version("1.18.3"));
        let s = Scratch::new("listing-words");
        let program = s.0.join("makemkvcon").display().to_string();
        fs::write(&program, "a made-up tool\n").unwrap();
        let mut settings = Settings { makemkv_min_version: "2.0.0".to_string(), ..Settings::default() };
        settings.tool_paths.makemkvcon = Some(program.clone());
        let [limits, past_limit, silent, no_exit] = listing_limits(&settings);
        let row = |prints: String, then: Then, limits: Limits, cancelled: bool| {
            let cancel = CancelToken::default();
            if cancelled {
                cancel.cancel();
            }
            let processes = Arc::new(MadeUp { prints, then, killed: Arc::default() });
            let env = CheckEnv { processes, cancel, limits_override: Some(limits), ..fake_env(&s.0) };
            let row = env.makemkv_check(&settings, false);
            assert_eq!(row.path.as_deref(), Some(program.as_str()), "{}", row.detail);
            assert_eq!(row.ok, row.code == CheckCode::Ok, "{}", row.detail);
            assert_eq!(row.minimum.as_deref(), (!cancelled).then_some("2.0.0"), "{}", row.detail);
            (row.code, row.version, row.detail)
        };
        let rows = [
            row(new.clone() + last, Then::Ends, limits, false),
            row(new.clone() + &about_the_key(5052) + last, Then::Ends, limits, false),
            row(new.clone() + &about_the_key(5021) + last, Then::Ends, limits, false),
            row(old + last, Then::Ends, limits, false),
            row(last.to_string(), Then::Ends, limits, false),
            row(new.clone(), Then::Hangs, past_limit, false),
            row(new.clone(), Then::Hangs, silent, false),
            row(new.clone() + last, Then::Hangs, no_exit, false),
            row(String::new(), Then::NeverStarts, limits, false),
            row(new, Then::Hangs, limits, true),
        ];
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        let said = |code: CheckCode, version: Option<&str>, detail: &str| {
            (code, version.map(str::to_string), detail.to_string())
        };
        assert_eq!(rows, [
            said(CheckCode::Ok, Some("2.0.0"), "MakeMKV 2.0.0"),
            said(CheckCode::Ok, Some("2.0.0"), "MakeMKV 2.0.0"),
            said(CheckCode::Outdated, Some("2.0.0"), "MakeMKV printed licence message 5021: Made-up message"),
            said(CheckCode::BelowMinimum, Some("1.18.3"),
                 "makemkvcon is version 1.18.3, below makemkv_min_version 2.0.0"),
            said(CheckCode::NotRun, None, "makemkvcon printed no version"),
            said(CheckCode::NotRun, None, LISTING_PAST_LIMIT),
            said(CheckCode::NotRun, None, LISTING_SILENT),
            said(CheckCode::NotRun, Some("2.0.0"), EXIT_WAIT_PASSED),
            said(CheckCode::NotRun, None, &format!("the drive listing could not run: {denied}")),
            said(CheckCode::Cancelled, None, "the drive listing was cancelled"),
        ]);
    }

    /// The first message of a listing by a MakeMKV that is new enough.
    const STARTED: &str = "MSG:1005,0,1,\"MakeMKV v2.1.0 win(x64-release) started\",\"%1 started\",\"MakeMKV v2.1.0 \
        win(x64-release)\"\n";

    /// A message of MakeMKV about its key.
    fn about_the_key(code: u32) -> String {
        format!("MSG:{code},0,0,\"Made-up message\",\"Made-up message\"\n")
    }

    /// The settings that name a made-up `makemkvcon` in `s`.
    fn names_makemkv(s: &Scratch) -> Settings {
        fs::write(s.0.join("makemkvcon"), "a made-up tool\n").unwrap();
        let mut settings = Settings { makemkv_min_version: "2.0.0".to_string(), ..Settings::default() };
        settings.tool_paths.makemkvcon = Some(s.0.join("makemkvcon").display().to_string());
        settings
    }

    /// `env` with a `makemkvcon` that prints the messages `codes` after its first line and then ends, on a PC where
    /// `key` is stored for MakeMKV. The memory of MakeMKV stays `env`'s own.
    fn lists(env: &CheckEnv, settings: &Settings, codes: &[u32], key: Option<&str>) -> CheckEnv {
        let messages: String = codes.iter().map(|code| about_the_key(*code)).collect();
        let processes =
            Arc::new(MadeUp { prints: format!("{STARTED}{messages}{LAST}"), then: Then::Ends, killed: Arc::default() });
        let host = FakeHost::new("2026-12-30", 1_798_600_000);
        if let Some(key) = key {
            host.set_app_key(key);
        }
        let [limits, ..] = listing_limits(settings);
        CheckEnv { processes, host: Arc::new(host), limits_override: Some(limits), ..env.clone() }
    }

    /// SU-R2. A message that MakeMKV prints when it lists the drives, and the word with and without a stored key.
    #[test]
    fn what_the_keys_row_says() {
        let table = [
            (None, CheckCode::Ok, CheckCode::NoKey),
            (Some(TRIAL_RUNNING), CheckCode::Trial, CheckCode::Trial),
            (Some(5021), CheckCode::NotChecked, CheckCode::NotChecked),
            (Some(5052), CheckCode::LicenceRefused, CheckCode::TrialOver),
            (Some(5053), CheckCode::LicenceRefused, CheckCode::NoKey),
            (Some(5055), CheckCode::LicenceRefused, CheckCode::TrialOver),
            (Some(5095), CheckCode::LicenceRefused, CheckCode::LicenceRefused),
        ];
        let s = Scratch::new("keys-row");
        let (env, settings) = (fake_env(&s.0), names_makemkv(&s));
        for (message, with_key, without) in table {
            let trial = message == Some(TRIAL_RUNNING);
            let licence = message.filter(|_| !trial);
            let words = [true, false].map(|stored| key_code(licence, trial, stored));
            assert_eq!(words, [with_key, without], "{message:?}");
            // The row of a listing that prints it. An empty key is none.
            let codes: Vec<u32> = message.into_iter().collect();
            for (key, code) in [(Some("T-made-up"), with_key), (None, without), (Some(""), without)] {
                let [_, row] = lists(&env, &settings, &codes, key).makemkv_rows(&settings, false);
                assert_eq!((row.name.as_str(), row.code), ("makemkv_key", code), "{message:?} {key:?}");
                let passes = [CheckCode::Ok, CheckCode::Trial, CheckCode::NoKey].contains(&code);
                assert_eq!((row.ok, row.busy), (passes, false), "{message:?} {key:?}");
            }
        }
        for code in LICENCE_CODES {
            assert!(table.iter().any(|(message, ..)| *message == Some(code)), "{code} has no line");
        }
        // The trial's days are counted, and then it is over: what is wrong counts.
        assert_eq!(key_code(Some(5052), true, false), CheckCode::TrialOver);
    }

    /// SU-R1: what is wrong with the key says nothing against the program. One that has passed its time limit does not
    /// work at all, and then the key is not what is wrong.
    #[test]
    fn the_program_and_its_key_have_a_row_each() {
        let s = Scratch::new("two-rows");
        let (env, settings) = (fake_env(&s.0), names_makemkv(&s));
        let rows = |code: u32| lists(&env, &settings, &[code], Some("T-made-up")).makemkv_rows(&settings, false);
        let [makemkv, key] = rows(5052);
        assert_eq!((makemkv.name.as_str(), makemkv.code, makemkv.ok), ("makemkvcon", CheckCode::Ok, true));
        assert_eq!((key.name.as_str(), key.code, key.ok), ("makemkv_key", CheckCode::LicenceRefused, false));
        assert_eq!(key.detail, "MakeMKV printed licence message 5052: Made-up message");
        assert_eq!((key.path, key.version, key.minimum), (None, None, None), "they are the program's");
        let [makemkv, key] = rows(5021);
        assert_eq!((makemkv.code, makemkv.ok), (CheckCode::Outdated, false));
        assert_eq!(makemkv.version.as_deref(), Some("2.1.0"));
        assert_eq!((key.code, key.ok), (CheckCode::NotChecked, false));
        // One that is too old for lazymkv still says how it is with its key.
        let newer = Settings { makemkv_min_version: "2.2.0".to_string(), ..settings.clone() };
        let rows = lists(&env, &newer, &[], None).makemkv_rows(&newer, false);
        assert_eq!(rows.map(|row| row.code), [CheckCode::BelowMinimum, CheckCode::NoKey]);
    }

    #[test]
    fn without_makemkv_nothing_is_said_of_its_key() {
        let s = Scratch::new("no-word-of-the-key");
        let settings = names_makemkv(&s);
        let env = || lists(&fake_env(&s.0), &settings, &[], Some("T-made-up"));
        let codes = |env: &CheckEnv, settings: &Settings| env.makemkv_rows(settings, false).map(|row| row.code);
        assert_eq!(codes(&env(), &Settings::default()), [CheckCode::NotFound, CheckCode::NotChecked]);
        for (prints, then) in [(String::new(), Then::NeverStarts), (LAST.to_string(), Then::Ends)] {
            let processes = Arc::new(MadeUp { prints, then, killed: Arc::default() });
            let env = CheckEnv { processes, ..env() };
            assert_eq!(codes(&env, &settings), [CheckCode::NotRun, CheckCode::NotChecked], "{then:?}");
        }
        let host = FakeHost::new("2026-12-30", 1_798_600_000);
        host.set_app_key("T-made-up");
        host.set_running(vec!["makemkv.exe".to_string()]);
        let open = CheckEnv { host: Arc::new(host), ..env() };
        assert_eq!(codes(&open, &settings), [CheckCode::MakemkvOpen, CheckCode::NotChecked]);
        // A check that was stopped says that of both.
        let stopped = env();
        stopped.cancel.cancel();
        assert_eq!(codes(&stopped, &settings), [CheckCode::Cancelled, CheckCode::Cancelled]);
    }

    /// SU-R4. The first look after a start knows no key before, so it is no change.
    #[test]
    fn a_new_key_wakes_waiting_discs() {
        let s = Scratch::new("new-key");
        let (env, settings) = (fake_env(&s.0), names_makemkv(&s));
        let wakes = |codes: &[u32], key: Option<&str>| {
            lists(&env, &settings, codes, key).makemkv_rows(&settings, false);
            (env.makemkv.take_changed(), env.makemkv.take_changed())
        };
        let (once, never) = ((true, false), (false, false));
        assert_eq!(wakes(&[], None), never, "the first look after a start");
        assert_eq!(wakes(&[], Some("T-made-up")), once, "a key was entered");
        assert_eq!(wakes(&[], Some("T-made-up")), never, "the same key");
        assert_eq!(wakes(&[], Some("T-made-up-too")), once, "another key");
        assert_eq!(wakes(&[], Some("")), never, "the key was taken away");
        assert_eq!(wakes(&[], None), never, "an empty key is none");
        assert_eq!(wakes(&[TRIAL_RUNNING], None), once, "the trial began");
        assert_eq!(wakes(&[TRIAL_RUNNING], None), never, "the trial goes on");
        assert_eq!(wakes(&[], None), never, "the trial ended");
        // After a start with a key, or in the trial, nothing is new.
        for (codes, key) in [(&[][..], Some("T-made-up")), (&[TRIAL_RUNNING][..], None)] {
            let env = fake_env(&s.0);
            lists(&env, &settings, codes, key).makemkv_rows(&settings, false);
            assert!(!env.makemkv.take_changed(), "{codes:?}");
        }
        // One change of everything at once is one.
        let env = fake_env(&s.0);
        env.makemkv.observe(Some("2.0.0".to_string()), Some(5052), false, None);
        env.makemkv.observe(Some("2.1.0".to_string()), None, true, Some("T-made-up"));
        assert_eq!((env.makemkv.take_changed(), env.makemkv.take_changed()), once);
    }

    /// The file of the last check keeps what it kept: nothing of the key, and nothing of the trial.
    #[test]
    fn the_recorded_check_holds_nothing_of_the_key() {
        let s = Scratch::new("recorded-key");
        let mut state = MakeMkvState::open(&s.0);
        state.observe(Some("2.1.0".to_string()), None, true, Some("T-made-up"));
        let kept: Value = serde_json::from_slice(&fs::read(s.0.join("selftest/makemkv-check.json")).unwrap()).unwrap();
        assert_eq!(kept, json!({"version": "2.1.0", "licence": null}));
        assert!(!MakeMkvState::open(&s.0).observe(Some("2.1.0".to_string()), None, true, Some("T-made-up-too")));
    }

    /// EP-R17: somebody else's MakeMKV fails its own row only. The key's row repeats its last answer until the next
    /// look, since a key may be entered in that very window.
    #[test]
    fn the_keys_row_while_makemkv_is_open() {
        let s = Scratch::new("key-while-open");
        let settings = names_makemkv(&s);
        for (codes, code) in [(&[][..], CheckCode::Ok), (&[5052][..], CheckCode::LicenceRefused)] {
            let env = fake_env(&s.0);
            let looks = lists(&env, &settings, codes, Some("T-made-up"));
            let [_, before] = looks.makemkv_rows(&settings, false);
            assert_eq!((before.code, before.busy), (code, false));
            let somebodys = [("makemkv.exe", CheckCode::MakemkvOpen), ("makemkvcon64.exe", CheckCode::MakemkvBusy)];
            for (running, word) in somebodys {
                let host = FakeHost::new("2026-12-30", 1_798_600_000);
                host.set_running(vec![running.to_string()]);
                let open = CheckEnv { host: Arc::new(host), ..looks.clone() };
                let [makemkv, key] = open.makemkv_rows(&settings, false);
                assert_eq!((makemkv.code, makemkv.ok), (word, false), "{running}");
                assert_eq!(key, SelfTestCheck { busy: true, ..before.clone() }, "{running}");
            }
            // The engine's own run says nothing against either.
            let [makemkv, key] = looks.makemkv_rows(&settings, true);
            assert_eq!((makemkv.code, makemkv.ok, makemkv.busy), (CheckCode::Ok, true, true));
            assert_eq!(key, SelfTestCheck { busy: true, ..before });
        }
    }

    /// Whatever MakeMKV prints, also if that is the key itself.
    #[test]
    fn no_key_is_ever_in_a_row() {
        let s = Scratch::new("no-key-in-a-row");
        let (env, settings) = (fake_env(&s.0), names_makemkv(&s));
        for code in [0, TRIAL_RUNNING].into_iter().chain(LICENCE_CODES) {
            let prints = format!("{STARTED}MSG:{code},0,0,\"The key T-made-up\",\"The key T-made-up\"\n{LAST}");
            let processes = Arc::new(MadeUp { prints, then: Then::Ends, killed: Arc::default() });
            let env = CheckEnv { processes, ..lists(&env, &settings, &[], Some("T-made-up")) };
            for busy in [false, true] {
                for row in env.makemkv_rows(&settings, busy) {
                    let shown = format!("{row:?} {}", serde_json::to_string(&row).unwrap());
                    assert!(!shown.contains("made-up"), "{code}: the key is in the row {}", row.name);
                }
            }
        }
    }

    /// A row's word and the drives it names.
    fn word(row: SelfTestCheck) -> (CheckCode, Option<String>) {
        assert_eq!((row.name.as_str(), row.ok), ("drive", row.code == CheckCode::Ok), "{}", row.detail);
        (row.code, row.found)
    }

    fn letters(drives: &[&str]) -> Vec<String> {
        drives.iter().map(|drive| drive.to_string()).collect()
    }

    /// EP-R18. One drive that both name is enough: Windows also calls a mounted disc image a drive.
    #[test]
    fn the_drive_row() {
        let row = |windows: &[&str], makemkv: Option<&[&str]>| {
            let makemkv = makemkv.map(letters);
            word(drive_check(&letters(windows), makemkv.as_deref()))
        };
        let said = |code: CheckCode, found: Option<&str>| (code, found.map(str::to_string));
        assert_eq!(row(&["D:"], Some(&["D:"])), said(CheckCode::Ok, Some("D:")));
        assert_eq!(row(&["D:"], None), said(CheckCode::Ok, Some("D:")));
        assert_eq!(row(&["D:", "F:"], None), said(CheckCode::Ok, Some("D:, F:")));
        assert_eq!(row(&["D:", "F:"], Some(&["D:"])), said(CheckCode::Ok, Some("D:")));
        assert_eq!(row(&["D:", "E:", "F:"], Some(&["F:", "D:"])), said(CheckCode::Ok, Some("D:, F:")));
        assert_eq!(row(&["D:"], Some(&[])), said(CheckCode::DriveUnseen, Some("D:")));
        assert_eq!(row(&["D:", "F:"], Some(&["E:"])), said(CheckCode::DriveUnseen, Some("D:, F:")));
        for makemkv in [None, Some(&[][..]), Some(&["D:"][..])] {
            assert_eq!(row(&[], makemkv), said(CheckCode::NoDrive, None), "{makemkv:?}");
        }
    }

    /// Only a listing that ran to its last message and names a drive or an empty slot can say that MakeMKV does not
    /// see one. It is this self-test's own: what an earlier one named counts for nothing.
    #[test]
    fn a_listing_that_was_cut_off_says_nothing_about_the_drive() {
        let slot = |index: u32, letter: &str| format!("DRV:{index},0,999,0,\"A MADE-UP DRIVE\",\"\",\"{letter}\"\n");
        let (seen, other, empty) = (slot(0, "D:"), slot(0, "E:"), slot(1, "").replace("A MADE-UP DRIVE", ""));
        let s = Scratch::new("listing-drives");
        fs::write(s.0.join("makemkvcon"), "a made-up tool\n").unwrap();
        let mut settings = Settings::default();
        settings.tool_paths.makemkvcon = Some(s.0.join("makemkvcon").display().to_string());
        let [limits, past_limit, silent, no_exit] = listing_limits(&settings);
        let row = |prints: String, then: Then, limits: Limits, cancelled: bool, busy: bool, running: &str| {
            let cancel = CancelToken::default();
            if cancelled {
                cancel.cancel();
            }
            let host = FakeHost::new("2026-10-23", 1_792_800_000);
            host.set_optical_drives(&["D:", "F:"]);
            host.set_running(vec![running.to_string()]);
            let processes = Arc::new(MadeUp { prints, then, killed: Arc::default() });
            let env = CheckEnv { processes, cancel, host: Arc::new(host), limits_override: Some(limits),
                ..fake_env(&s.0) };
            // An earlier listing named only E:.
            env.makemkv.drives_listed(&[["0", "0", "999", "0", "ANOTHER", "", "E:"].map(str::to_string).to_vec()]);
            let rows = env.selftest(&settings, busy, &|| {}, &[], &SelfTest::default()).checks;
            word(rows.into_iter().find(|row| row.name == "drive").expect("a drive row"))
        };
        let said = |code: CheckCode, found: &str| (code, Some(found.to_string()));

        let whole = |prints: String| row(prints, Then::Ends, limits, false, false, "");
        assert_eq!(whole(seen.clone() + &empty + LAST), said(CheckCode::Ok, "D:"));
        assert_eq!(whole(other.clone() + &empty + LAST), said(CheckCode::DriveUnseen, "D:, F:"));
        assert_eq!(whole(empty.clone() + LAST), said(CheckCode::DriveUnseen, "D:, F:"));
        // It printed its last message and did not end: nothing of the list is missing.
        let stays = row(other.clone() + LAST, Then::Hangs, no_exit, false, false, "");
        assert_eq!(stays, said(CheckCode::DriveUnseen, "D:, F:"));

        let nothing_said = said(CheckCode::Ok, "D:, F:");
        assert_eq!(whole(other.clone()), nothing_said, "it died before its last message");
        assert_eq!(whole(LAST.to_string()), nothing_said, "no drive line");
        for (prints, then, limits, cancelled, busy, running) in [
            (other.clone(), Then::Hangs, past_limit, false, false, ""),
            (other.clone(), Then::Hangs, silent, false, false, ""),
            (other.clone(), Then::Hangs, limits, true, false, ""),
            (String::new(), Then::NeverStarts, limits, false, false, ""),
            (other.clone() + LAST, Then::Ends, limits, false, true, ""),
            (other.clone() + LAST, Then::Ends, limits, false, false, "makemkv.exe"),
        ] {
            let case = format!("{then:?}, cancelled {cancelled}, busy {busy}, running {running:?}");
            assert_eq!(row(prints, then, limits, cancelled, busy, running), nothing_said, "{case}");
        }
    }

    /// EP-R18.
    #[test]
    fn the_start_row() {
        let tasks = FakeAutostart::new();
        for (state, code) in [
            (Ok(TaskState::Ready), CheckCode::Ok),
            (Ok(TaskState::Off), CheckCode::TaskOff),
            (Ok(TaskState::Missing), CheckCode::NoTask),
            (Err("x".to_string()), CheckCode::Failed),
        ] {
            tasks.set_state(state.clone());
            let row = start_check(&tasks);
            assert_eq!((row.name.as_str(), row.code, row.ok), ("start_at_sign_in", code, code == CheckCode::Ok));
            assert_eq!(row.detail == "x", state.is_err(), "{}", row.detail);
        }
        assert_eq!(tasks.calls(), [AutostartCall::State(TaskKind::Engine); 4], "it only looks, and at one task");
    }

    /// Windows' program for it can take long, and the engine's stop waits for the self-test's thread.
    #[test]
    fn a_stop_does_not_wait_for_the_start_row() {
        /// Says that it was asked, and answers only after `takes`.
        struct Slow {
            asked: Mutex<Sender<()>>,
            takes: Duration,
        }
        impl Autostart for Slow {
            fn install(&self) -> Result<(), String> { panic!("the self-test installs a task") }
            fn remove(&self) -> Result<(), String> { panic!("the self-test removes a task") }
            fn run(&self, _: TaskKind) -> Result<(), RunError> { panic!("the self-test starts a task") }
            fn state(&self, _: TaskKind) -> Result<TaskState, String> {
                lock(&self.asked).send(()).unwrap();
                std::thread::sleep(self.takes);
                Ok(TaskState::Ready)
            }
        }
        let s = Scratch::new("start-row-stop");
        let (asked, was_asked) = channel();
        let takes = Duration::from_secs(5) * crate::testkit::ci_factor();
        let env = CheckEnv { autostart: Arc::new(Slow { asked: Mutex::new(asked), takes }), ..fake_env(&s.0) };
        let cancel = env.cancel.clone();
        let stop = std::thread::spawn(move || {
            was_asked.recv_timeout(takes).expect("the row did not ask");
            cancel.cancel();
        });
        let row = env.start_row();
        stop.join().unwrap();
        assert_eq!((row.name.as_str(), row.code), ("start_at_sign_in", CheckCode::Cancelled), "{}", row.detail);
    }

    /// A fault in the look at the task fails its row alone, and the self-test comes to its end.
    #[test]
    fn a_look_at_the_task_that_panics_fails_only_its_row() {
        struct Broken;
        impl Autostart for Broken {
            fn install(&self) -> Result<(), String> { panic!("the self-test installs a task") }
            fn remove(&self) -> Result<(), String> { panic!("the self-test removes a task") }
            fn run(&self, _: TaskKind) -> Result<(), RunError> { panic!("the self-test starts a task") }
            fn state(&self, _: TaskKind) -> Result<TaskState, String> { panic!("a made-up fault") }
        }
        let s = Scratch::new("start-row-panics");
        let env = CheckEnv { autostart: Arc::new(Broken), ..fake_env(&s.0) };
        let rows = env.selftest(&Settings::default(), false, &|| {}, &[], &SelfTest::default()).checks;
        let row = rows.last().expect("a row");
        assert_eq!((row.name.as_str(), row.code, row.ok), ("start_at_sign_in", CheckCode::Failed, false));
        assert_eq!(row.detail, "the look at Windows' Task Scheduler ended without an answer");
        assert_eq!(rows.iter().filter(|other| other.name == row.name).count(), 1);
    }

    /// The folders are looked at on a thread of their own, and a fault there ends the check as it would on the check's
    /// own thread.
    #[test]
    fn a_look_at_a_folder_that_panics_ends_the_check() {
        let s = Scratch::new("folder-panics");
        let shares = Arc::new(FakeShares::new());
        shares.panic_with_what_comes();
        let env = CheckEnv { shares, ..fake_env(&s.0) };
        let settings = Settings { movies_root: Some(s.0.display().to_string()), ..Settings::default() };
        let names = ["movies_root".to_string()];
        let look = || env.selftest(&settings, false, &|| {}, &names, &SelfTest::default());
        let fault = panic::catch_unwind(panic::AssertUnwindSafe(look)).expect_err("the check went on");
        let text = fault.downcast_ref::<String>().expect("a text");
        assert!(text.starts_with("the fake was made to panic at "), "{text}");
    }

    /// SP-E6: no disc starts while such a folder is saved, so no row may call it fine, and nothing is made in it.
    #[test]
    fn a_folder_in_lazymkvs_own_or_around_it_is_refused_and_left_alone() {
        let s = Scratch::new("own-folders");
        let data = s.0.join("data");
        let inside = data.join("films");
        fs::create_dir_all(&inside).unwrap();
        let shares = Arc::new(FakeShares::new());
        let mine = data.display().to_string();
        let env = CheckEnv { own: [mine.clone()].into(), shares: Arc::clone(&shares) as _, ..fake_env(&s.0) };
        for (folder, code, words) in [
            (&inside, CheckCode::InsideLazymkv, "is inside"),
            (&s.0, CheckCode::HoldsLazymkv, "holds"),
        ] {
            let root = folder.display().to_string();
            let set = Some(root.clone());
            let settings = Settings { staging_root: set.clone(), tuning_root: set.clone(), movies_root: set.clone(),
                tv_root: set, ..Settings::default() };
            let before = fs::read_dir(folder).unwrap().count();
            let rows = env.folder_rows(&settings, &[]);
            assert_eq!(rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), FOLDER_ROWS);
            for row in rows {
                assert_eq!((row.code, row.ok), (code, false), "{}: {}", row.name, row.detail);
                assert_eq!(row.detail, format!("{root} {words} lazymkv's own folder {mine}"));
                assert_eq!(row.path.as_deref(), Some(root.as_str()));
            }
            assert!(!folder.join(PARTIAL_FOLDER).exists(), "{words}: something was made in the folder");
            assert_eq!(fs::read_dir(folder).unwrap().count(), before, "{words}");
            assert_eq!(shares.reaches(&root), 0, "{words}: the folder was looked at");
        }
    }

    /// The folder answers in the moment of the stop. Its row is not "no answer": the engine would call it closed.
    #[test]
    fn a_folder_that_answers_at_the_stop_is_not_called_closed() {
        /// The check is stopped while it asks.
        struct Stops(CancelToken);
        impl ShareConnector for Stops {
            fn reach(&self, _: &str) -> Reach {
                self.0.cancel();
                Reach::Reachable
            }
            fn free_bytes(&self, _: &str) -> io::Result<u64> {
                Ok(u64::MAX)
            }
            fn volume(&self, _: &str) -> Option<String> {
                None
            }
            fn try_login(&self, _: &str, _: &str, _: &str) -> Result<(), (NoReach, String)> {
                panic!("a login was tried")
            }
        }
        let s = Scratch::new("folder-at-the-stop");
        let films = s.0.join("films");
        fs::create_dir(&films).unwrap();
        let env = fake_env(&s.0);
        let env = CheckEnv { shares: Arc::new(Stops(env.cancel.clone())), ..env };
        let settings = Settings { movies_root: Some(films.display().to_string()), ..Settings::default() };
        let rows = env.selftest(&settings, false, &|| {}, &["movies_root".to_string()], &SelfTest::default()).checks;
        assert_eq!(rows, [check("movies_root", CheckCode::Cancelled, CANCELLED_AT_FOLDER.to_string())]);
        assert!(!folder_closed(&rows[0]));
        assert_eq!(fs::read_dir(&films).unwrap().count(), 0, "something was made after the stop");
    }

    /// EP-R17: MakeMKV's open window and somebody else's use of its command line fail the row, each with its word; the
    /// engine's own use leaves the last word and verdict. A job that waits for the tool goes on in all three, as it did
    /// when all three only said busy.
    #[test]
    fn makemkvs_window_is_told_from_the_engines_own_run() {
        let s = Scratch::new("makemkv-busy");
        let mut settings = Settings::default();
        for (name, path) in [("makemkvcon", &mut settings.tool_paths.makemkvcon),
            ("mkvmerge", &mut settings.tool_paths.mkvmerge)] {
            fs::write(s.0.join(name), "a made-up tool\n").unwrap();
            *path = Some(s.0.join(name).display().to_string());
        }
        let host = Arc::new(FakeHost::new("2026-10-23", 1_792_800_000));
        let new_env = || CheckEnv { host: Arc::clone(&host) as _, ..fake_env(&s.0) };
        let goes_on = |env: &CheckEnv, row: &SelfTestCheck| {
            env.tool_found(&settings, &State::Fingerprinted, None, || row.clone())
        };
        let somebodys = [("makemkv.exe", CheckCode::MakemkvOpen), ("makemkvcon64.exe", CheckCode::MakemkvBusy)];
        let env = new_env();
        for (code, detail) in [(CheckCode::Ok, "MakeMKV 2.0.0"), (CheckCode::Outdated, "a licence message")] {
            let last = SelfTestCheck { path: Some("the program".to_string()), version: Some("2.0.0".to_string()),
                found: Some("settings".to_string()), ..check("makemkvcon", code, detail.to_string()) };
            env.makemkv.set_last(&[last.clone(), not_checked("makemkv_key")]);
            for (running, code) in somebodys {
                host.set_running(vec![running.to_string()]);
                let row = env.makemkv_check(&settings, false);
                assert_eq!(row, SelfTestCheck { ok: false, busy: true, code, ..last.clone() }, "{running}");
                assert_eq!(goes_on(&env, &row), Some(Event::ToolFound { tool: Tool::Makemkvcon }), "{running}");
            }
            let row = env.makemkv_check(&settings, true);
            assert_eq!(row, SelfTestCheck { busy: true, ..last }, "the engine's own run");
            assert_eq!(goes_on(&env, &row), Some(Event::ToolFound { tool: Tool::Makemkvcon }));
        }
        // Before the first check nothing is known of a version or a place, and the job waits on.
        for (running, code) in somebodys {
            let env = new_env();
            host.set_running(vec![running.to_string()]);
            let row = env.makemkv_check(&settings, false);
            let detail = format!("another MakeMKV process is running: {running}");
            assert_eq!(row, SelfTestCheck { busy: true, ..check("makemkvcon", code, detail) });
            assert_eq!(goes_on(&env, &row), None);
        }
        let env = new_env();
        let row = env.makemkv_check(&settings, true);
        let detail = "a makemkvcon runs for a job and no check ran before it".to_string();
        assert_eq!(row, SelfTestCheck { busy: true, ..check("makemkvcon", CheckCode::NotChecked, detail) });
        assert_eq!(goes_on(&env, &row), None);
    }

    /// Whatever the settings and the state of the machine, no row is left without a word.
    #[test]
    fn every_row_of_a_selftest_has_a_word() {
        let s = Scratch::new("every-word");
        let (work, movies) = (s.0.join("work"), s.0.join("movies"));
        fs::create_dir(&work).unwrap();
        fs::create_dir(&movies).unwrap();
        fs::write(s.0.join("tool"), "no program\n").unwrap();
        let tool = Some(s.0.join("tool").display().to_string());
        let mut whole = Settings { staging_root: work.to_str().map(str::to_string),
            movies_root: movies.to_str().map(str::to_string), tv_root: s.0.join("absent").to_str().map(str::to_string),
            ..Settings::default() };
        whole.tool_paths.makemkvcon = tool.clone();
        whole.tool_paths.mkvmerge = tool.clone();
        whole.tool_paths.java = tool;
        whole.messages.webhook = false;
        let host = Arc::new(FakeHost::new("2026-10-23", 1_792_800_000));
        for (settings, running, busy, cancelled) in [
            (&Settings::default(), "", false, false),
            (&whole, "", false, false),
            (&whole, "makemkv.exe", false, false),
            (&whole, "", true, false),
            (&whole, "", false, true),
        ] {
            host.set_running(vec![running.to_string()]);
            let cancel = CancelToken::default();
            if cancelled {
                cancel.cancel();
            }
            // Without the ten seconds of rest after a listing that failed or was cancelled.
            let limits = Limits { after_kill: Duration::ZERO, ..Limits::from_settings(settings) };
            let (host, limits_override) = (Arc::clone(&host) as _, Some(limits));
            let env = CheckEnv { host, cancel, limits_override, ..fake_env(&s.0) };
            let last = SelfTest { checks: Vec::new(), finished_unix: Some(7) };
            let SelfTest { checks: rows, finished_unix } = env.selftest(settings, busy, &|| {}, &[], &last);
            assert_eq!(finished_unix, Some(if cancelled { 7 } else { 1_792_800_000 }));
            assert_eq!(rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), CHECK_ROWS);
            for row in &rows {
                assert_ne!(row.code, CheckCode::Other, "{}: {}", row.name, row.detail);
            }
            let stopped = rows.iter().filter(|row| row.code == CheckCode::Cancelled).map(|row| row.name.as_str());
            // `webhook_url` is switched off, so its row asks nobody anyway.
            let unrun = ["mkvmerge", "ffprobe", "ffmpeg", "java", "staging_root", "tuning_root", "movies_root",
                "tv_root", "tmdb_token", "ha_webhook_url", "menu_runtime", "menu_launcher", "menu_access", "menu_java",
                "start_at_sign_in"];
            let stopped: Vec<&str> = stopped.filter(|name| !["makemkvcon", "makemkv_key"].contains(name)).collect();
            assert_eq!(stopped, if cancelled { unrun.to_vec() } else { Vec::new() });
        }
        let first = first_selftest(fake_env(&s.0).makemkv_rows(&Settings::default(), false));
        let words: Vec<CheckCode> = first.checks.iter().map(|row| row.code).collect();
        assert_eq!(words[0], CheckCode::NotFound);
        assert!(words[1..].iter().all(|code| *code == CheckCode::NotChecked), "{words:?}");
    }

    /// The engine's stop waits for the self-test's thread, and each of the three can take its ten seconds. So once the
    /// check is cancelled, also while TMDb is asked, nobody else on the network is.
    #[test]
    fn a_cancelled_selftest_asks_nobody_on_the_network() {
        /// The check is cancelled while TMDb is asked.
        struct Stops(CancelToken, Arc<RecordedTransport>);
        impl HttpTransport for Stops {
            fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, TransportError> {
                self.0.cancel();
                self.1.get(url, headers)
            }
            fn post(&self, _: &str, _: &[(&str, &str)], _: &[u8]) -> Result<Response, TransportError> {
                panic!("something was posted")
            }
            fn connect(&self, host: &str, port: u16) -> Result<(), TransportError> {
                self.1.connect(host, port)
            }
        }
        let s = Scratch::new("cancelled-network");
        let names = ["tmdb_token", "ha_webhook_url", "webhook_url"].map(str::to_string);
        for before in [true, false] {
            let http = Arc::new(RecordedTransport::new());
            http.answer(&authentication_url(), 200, b"");
            http.connect_answer("ha.local", 8123, Ok(()));
            let secrets = MemorySecrets::new().with("tmdb_token", "made-up").with("ha_webhook_url", HOOK);
            let env = fake_env(&s.0);
            let env = CheckEnv { http: Arc::new(Stops(env.cancel.clone(), Arc::clone(&http))),
                secrets: Arc::new(secrets.with("webhook_url", HOOK)), ..env };
            if before {
                env.cancel.cancel();
            }
            let rows = env.selftest(&Settings::default(), false, &|| {}, &names, &SelfTest::default()).checks;
            let unrun = |name: &String| check(name, CheckCode::Cancelled, CANCELLED_UNRUN.to_string());
            let mut expected = names.each_ref().map(unrun);
            if !before {
                expected[0] = check("tmdb_token", CheckCode::Ok, "TMDb answered 200 to the token".to_string());
            }
            assert_eq!(rows, expected, "{before}");
            assert_eq!((http.requests().len(), http.connects().len()), (usize::from(!before), 0), "{before}");
        }
    }

    /// EP-R19: a row that is named alone asks for nothing but itself, and the others stay as they were. `drive` needs
    /// more: MakeMKV's listing. MakeMKV's own row and its key's are made together, from one listing.
    #[test]
    fn a_named_row_asks_for_nothing_else() {
        /// Counts the programs it is asked to start, and starts none.
        #[derive(Default)]
        struct Counted(AtomicUsize);
        impl ProcessGuard for Counted {
            fn spawn(&self, _: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Err(io::ErrorKind::Unsupported.into())
            }
        }
        let s = Scratch::new("named-rows");
        let folder = |name: &str| {
            fs::create_dir(s.0.join(name)).unwrap();
            s.0.join(name).display().to_string()
        };
        let roots = ["staging", "tuning", "movies", "shows"].map(folder);
        let [staging, tuning, movies, shows] = roots.clone().map(Some);
        let mut settings = Settings { staging_root: staging, tuning_root: tuning, movies_root: movies, tv_root: shows,
            ..Settings::default() };
        fs::write(s.0.join("tool"), "a made-up tool\n").unwrap();
        let (paths, tool) = (&mut settings.tool_paths, Some(s.0.join("tool").display().to_string()));
        for path in [&mut paths.makemkvcon, &mut paths.mkvmerge, &mut paths.ffprobe, &mut paths.ffmpeg, &mut paths.java]
        {
            path.clone_from(&tool);
        }
        let limits = Limits { after_kill: Duration::ZERO, ..Limits::from_settings(&settings) };
        let last = SelfTest {
            checks: CHECK_ROWS.map(|name| check(name, CheckCode::Other, "the last check".to_string())).to_vec(),
            finished_unix: Some(7),
        };
        for name in CHECK_ROWS {
            let (programs, shares) = (Arc::new(Counted::default()), Arc::new(FakeShares::new()));
            let (http, tasks, listed) = (Arc::new(RecordedTransport::new()), FakeAutostart::new(), AtomicUsize::new(0));
            let secrets = MemorySecrets::new().with("tmdb_token", "made-up").with("ha_webhook_url", HOOK);
            let env = CheckEnv { processes: Arc::clone(&programs) as _, shares: Arc::clone(&shares) as _,
                http: Arc::clone(&http) as _, autostart: Arc::new(tasks.clone()), limits_override: Some(limits),
                secrets: Arc::new(secrets.with("webhook_url", HOOK)), ..fake_env(&s.0) };
            let count = || {
                listed.fetch_add(1, Ordering::SeqCst);
            };
            let found = env.selftest(&settings, false, &count, &[name.to_string()], &last);
            let asked = [
                listed.load(Ordering::SeqCst),
                programs.0.load(Ordering::SeqCst),
                roots.iter().map(|root| shares.reaches(root)).sum(),
                http.requests().len() + http.connects().len(),
                tasks.calls().len(),
            ];
            let expected = match name {
                "makemkvcon" | "makemkv_key" | "drive" => [1, 1, 0, 0, 0],
                "mkvmerge" | "ffprobe" | "ffmpeg" | "java" => [0, 1, 0, 0, 0],
                "staging_root" | "tuning_root" | "movies_root" | "tv_root" => [0, 0, 1, 0, 0],
                "tmdb_token" | "ha_webhook_url" | "webhook_url" => [0, 0, 0, 1, 0],
                "start_at_sign_in" => [0, 0, 0, 0, 1],
                _ => [0; 5],
            };
            assert_eq!(asked, expected, "{name}: listings, programs, shares, services, tasks");
            assert_eq!(found.finished_unix, Some(7), "{name}");
            assert_eq!(found.checks.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), CHECK_ROWS, "{name}");
            for (row, before) in found.checks.iter().zip(&last.checks) {
                let of_makemkv = |name: &str| ["makemkvcon", "makemkv_key"].contains(&name);
                let made = row.name == name || (of_makemkv(name) && of_makemkv(&row.name));
                assert_eq!(row != before, made, "{name}: {row:?}");
            }
        }
    }

    /// T35-R20: on the owner thread `tool_found` reads the memory of judged tools only. A needed tool remembered below
    /// its minimum gives None; one never judged, one remembered at its minimum, or one whose file changed since it was
    /// judged gives ToolFound.
    #[test]
    fn tool_found_is_none_while_a_needed_tool_is_below_its_minimum() {
        let s = Scratch::new("tool-found-below");
        let (mkvmerge, ffprobe, ffmpeg) = (s.0.join("mkvmerge"), s.0.join("ffprobe"), s.0.join("ffmpeg"));
        for tool in [&mkvmerge, &ffprobe, &ffmpeg] {
            fs::write(tool, "a made-up tool\n").unwrap();
        }
        let mut settings = Settings::default();
        settings.tool_paths.mkvmerge = Some(mkvmerge.display().to_string());
        settings.tool_paths.ffprobe = Some(ffprobe.display().to_string());
        settings.tool_paths.ffmpeg = Some(ffmpeg.display().to_string());
        let env = fake_env(&s.0);
        let found = Some(Event::ToolFound { tool: Tool::Mkvmerge });
        let tool_found = || env.tool_found(&settings, &State::Inspecting, None, || not_checked("makemkvcon"));
        assert_eq!(tool_found(), found, "a tool never judged");
        let completed = |version: &str| VersionRun::Completed(Some(version.to_string()));
        env.judged.judge(Tool::Mkvmerge, &mkvmerge, || completed("64.0"));
        assert_eq!(tool_found(), None);
        env.judged.judge(Tool::Mkvmerge, &mkvmerge, || completed("65.0"));
        assert_eq!(tool_found(), found);
        env.judged.judge(Tool::Ffprobe, &ffprobe, || completed("6.1"));
        assert_eq!(tool_found(), None);
        // A file whose size changed since it was judged is judged again at its next use; until then it holds nothing.
        fs::write(&ffprobe, "a made-up tool, replaced\n").unwrap();
        assert_eq!(tool_found(), found);
        // A version that cannot be read, or a run that did not complete, holds nothing either.
        env.judged.judge(Tool::Ffprobe, &ffprobe, || completed("N-121000-g0a1b2c3d4e"));
        assert_eq!(tool_found(), found);
        env.judged.judge(Tool::Ffprobe, &ffprobe, || VersionRun::PastLimit);
        assert_eq!(tool_found(), found);
        // Fix round 1: ffmpeg holds a job that returns to Inspecting, whose ExtractSubtitleEvidence runs it, and not
        // one that returns to Remuxing, which never runs it.
        env.judged.judge(Tool::Ffmpeg, &ffmpeg, || completed("6.1.1"));
        assert_eq!(tool_found(), None);
        let remuxing = env.tool_found(&settings, &State::Remuxing, None, || not_checked("makemkvcon"));
        assert_eq!(remuxing, found);
    }

    /// The tools of each return state (fix round 1): those its steps use.
    #[test]
    fn each_return_state_needs_the_tools_its_steps_use() {
        let disc = [Tool::Makemkvcon, Tool::Mkvmerge];
        for state in [State::Fingerprinted, State::Ripping, State::Extracting] {
            assert_eq!(needed_tools(&state), disc, "{state:?}");
        }
        let inspecting = [Tool::Mkvmerge, Tool::Ffprobe, Tool::Ffmpeg];
        for state in [State::Inspecting, State::Ejected { after_copy: false }] {
            assert_eq!(needed_tools(&state), inspecting, "{state:?}");
        }
        let decided = State::Decided { approved: None };
        for state in [State::Remuxing, decided] {
            assert_eq!(needed_tools(&state), [Tool::Mkvmerge], "{state:?}");
        }
        assert_eq!(needed_tools(&State::Verified), []);
    }

    /// Fix round 1 (T35-R20): a re-check whose version run cannot start drops the memory's earlier "below", so the
    /// tool holds no job afterwards, and a re-check whose run the check's cancel token ended returns no job.
    #[cfg(unix)]
    #[test]
    fn a_recheck_that_cannot_run_the_tool_drops_its_entry_and_a_cancelled_one_returns_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let s = Scratch::new("recheck-not-run");
        let job_dir = s.0.join("job");
        fs::create_dir(&job_dir).unwrap();
        // Not executable: its version run cannot start.
        let mkvmerge = s.0.join("mkvmerge");
        fs::write(&mkvmerge, "a made-up tool\n").unwrap();
        let mut settings = Settings::default();
        settings.tool_paths.mkvmerge = Some(mkvmerge.display().to_string());
        let env = fake_env(&s.0);
        let found = Some(Event::ToolFound { tool: Tool::Mkvmerge });
        let remuxing = |job_dir: Option<&Path>| {
            env.tool_found(&settings, &State::Remuxing, job_dir, || not_checked("makemkvcon"))
        };
        env.judged.judge(Tool::Mkvmerge, &mkvmerge, || VersionRun::Completed(Some("64.0".to_string())));
        assert_eq!(remuxing(None), None);
        assert_eq!(remuxing(Some(&job_dir)), found);
        assert_eq!(env.judged.remembered(&mkvmerge), None, "the earlier entry was kept");
        assert_eq!(remuxing(None), found);
        // A program that runs until killed, its check already cancelled.
        let slow = s.0.join("slow-mkvmerge");
        fs::write(&slow, "#!/bin/sh\nsleep 30\n").unwrap();
        fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
        settings.tool_paths.mkvmerge = Some(slow.display().to_string());
        let cancel = CancelToken::default();
        cancel.cancel();
        // Rulings R29.c3, R29.c4: on Linux the script just written may be refused with ETXTBSY while another test
        // thread's fork holds its write handle, so the spawn is tried again; a refusal would read as NotRun.
        let processes = Arc::new(crate::testkit::BusyRetry(lazymkv_platform::StdProcessGuard));
        let stopped = CheckEnv { cancel, processes, ..fake_env(&s.0) };
        let checked = stopped.tool_found(&settings, &State::Remuxing, Some(&job_dir), || not_checked("makemkvcon"));
        assert_eq!(checked, None);
    }

    #[test]
    fn a_changed_version_or_licence_state_is_reported_once() {
        let mut state = MakeMkvState { last: None, recorded: None, seen_key: None, file: None };
        assert!(!state.observe(Some("2.0.0".to_string()), None, false, None));
        assert!(!state.observe(Some("2.0.0".to_string()), None, false, None));
        assert!(state.observe(Some("2.0.1".to_string()), None, false, None));
        assert!(state.observe(Some("2.0.1".to_string()), Some(5052), false, None));
        assert!(!state.observe(Some("2.0.1".to_string()), Some(5052), false, None));
    }

    #[test]
    fn a_drives_name_is_shown_without_its_serial_number() {
        let with_serial = shown_name("BD-RE EXAMPLE BD-RE XY40N 1.03 K9AB12C3456");
        assert_eq!(with_serial, Some("BD-RE EXAMPLE BD-RE XY40N 1.03".into()));
        assert_eq!(shown_name("BD-RE EXAMPLE XY40N"), Some("BD-RE EXAMPLE XY40N".into())); // no serial number
        assert_eq!(shown_name("DVD EXAMPLE WRITER"), Some("DVD EXAMPLE WRITER".into())); // no digit
        assert_eq!(shown_name("K9AB12C3456"), Some("K9AB12C3456".into())); // nothing else to show
        assert_eq!(shown_name(""), None);
    }

    #[test]
    fn the_last_listing_names_the_drives() {
        let fields = |name: &str, drive: &str| {
            ["0", "2", "999", "12", name, "A DISC", drive].map(str::to_string).to_vec()
        };
        let makemkv = MakeMkv::new(MakeMkvState { last: None, recorded: None, seen_key: None, file: None });
        assert_eq!((makemkv.drive_name("D:"), makemkv.take_named()), (None, false));
        makemkv.drives_listed(&[fields("BD-RE EXAMPLE 1.03 K9AB12C3456", "D:"), fields("", "")]);
        assert_eq!(makemkv.drive_name("D:").as_deref(), Some("BD-RE EXAMPLE 1.03"));
        assert_eq!(makemkv.drive_name(""), None, "an empty slot is no drive");
        assert_eq!((makemkv.take_named(), makemkv.take_named()), (true, false), "a change is told once");
        // A makemkvcon that started and died lists nothing, and the same list is no change.
        makemkv.drives_listed(&[]);
        makemkv.drives_listed(&[fields("BD-RE EXAMPLE 1.03 K9AB12C3456", "D:")]);
        assert_eq!(makemkv.drive_name("D:").as_deref(), Some("BD-RE EXAMPLE 1.03"));
        assert!(!makemkv.take_named());
        makemkv.drives_listed(&[fields("DVD EXAMPLE 2.00 Z8YX76W5432", "E:")]);
        assert_eq!((makemkv.drive_name("D:"), makemkv.take_named()), (None, true));
    }
}
