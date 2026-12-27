//! The agent's one command (agent mode step 4, pull request 2, Task 5; ST-8): `lazymkv-menu play SCRIPT` (the
//! explorer), `lazymkv-menu check ID` (the checker) and `lazymkv-menu status`. A role is bound by where the program
//! stands (T5-2): a copy of the program is put beside the role's state file `lazymkv-menu.state.json`, in a folder
//! outside the work folder, and the agent runs that copy. No environment variable and no argument names a state, so
//! an agent cannot point the command at a state, or through it at a runtime, of its own. The command counts the
//! sessions, refuses everything outside its bounds and prints the driver's shown log lines and where the pictures are.
//! The agent that runs it is not trusted, and neither is the state file's content (the agent's user can write it):
//! every number is read with bounds, and no content makes it panic. Every verb holds the standard library's exclusive
//! lock on the state file from its first read to its last write, the session included, so a role's sessions run one
//! at a time. A refusal is a fixed sentence that never quotes a file's content or a script's line; the only text of a
//! log that is printed is what `shown_lines` gives, on standard output (the printing rule).

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lazymkv_core::menu::log::{default_shot, parse};
use lazymkv_platform::{is_plain_single, read_plain, ProcessGuard, PLAIN_TOO_LARGE};
use serde_json::{json, Map, Value};

use super::briefs::{brief, BriefRole};
use super::ppm::half;
use super::runtime::{parse_runtime, parse_runtime_file, read_runtime_bytes, sha256_hex, Places};
use super::session::{run_session, Pictures, SessionEnd, SessionRefused, SessionRequest, DISC_NOT_A_FOLDER};
use super::shown::shown_lines;
use super::{mark_grace, plain_name, Profile, DISCS_DIR, SESSIONS_DIR};
use crate::menu_build::picture::{read_png, write_png_new};
use crate::menu_build::{CheckEntry, SCRIPT_MAX_BYTES};

/// The program's name (ST-8): a user allows their agent exactly this one command.
pub const COMMAND: &str = "lazymkv-menu";
/// The name of a role's state file, which stands beside the role's copy of the program (T5-2).
pub const STATE_FILE: &str = "lazymkv-menu.state.json";
/// The `form` a state file must carry (ST-8).
pub const STATE_FORM: &str = "lazymkv menu command state v2";
/// The exit of a session whose result code is 0, and of `status` (ST-9).
pub const EXIT_OK: i32 = 0;
/// The exit of a session whose result code is not 0 (ST-9).
pub const EXIT_FAILED: i32 = 1;
/// The exit of a refusal, of a command without a state and of a call without a verb (ST-9).
pub const EXIT_REFUSED: i32 = 64;
/// The exit when the runtime's files changed (ST-9).
pub const EXIT_RUNTIME: i32 = 69;
/// The exit when the session stop is reached (ST-9).
pub const EXIT_STOP: i32 = 75;
/// The most bytes of a played script (the limits).
pub const SCRIPT_MAX: usize = 65_536;
/// The most bytes of a script line with its line end (the limits).
pub const LINE_MAX: usize = 500;
/// The most bytes of a word of a script line (the limits).
pub const WORD_MAX: usize = 63;
/// The line on standard output when the runtime's files changed (ST-9).
pub const STOP_RUNTIME: &str = "STOP: the menu runtime changed";
/// The line on standard error when the session stop is reached (ST-9).
pub const STOP_SESSIONS: &str = "session stop reached";
/// The line on standard error for a call without a verb (ST-9).
pub const USAGE: &str = "usage: lazymkv-menu play SCRIPT | lazymkv-menu check ID | lazymkv-menu status";

/// The sessions an explorer is bound for when the bind gives no cap (ST-8, T8-1).
pub const EXPLORER_CAP_DEFAULT: u32 = 150;
/// The times each id may be run by a checker when the bind gives no number (ST-8, T8-1).
pub const CHECK_RUNS_DEFAULT: u32 = 2;

/// The last line of `play`, without its line end: `== session NAME exit RC wall Ns pictures K` (ST-9). T7-1: the
/// briefs' tests call this.
pub fn session_line(session: &str, exit: i32, wall: u64, pictures: usize) -> String {
    format!("== session {session} exit {exit} wall {wall}s pictures {pictures}")
}

/// The line of `check`, without its line end: `== check ID run N exit RC picture shots/ID-N.png`, or `picture none`
/// when `picture` is `None` (ST-9). T7-1: the briefs' tests call this.
pub fn check_line(id: &str, run: u64, exit: i32, picture: Option<&str>) -> String {
    format!("== check {id} run {run} exit {exit} picture {}", picture.unwrap_or("none"))
}

/// The line on standard error before a wait for an earlier command's session, without its line end (ST-9, ST-15).
/// T7-1: the briefs' tests call this.
pub fn waiting_line(seconds: u64) -> String {
    format!("waiting {seconds} s for an earlier session to end")
}

/// The line on standard error without a state that reads as the form (ST-8).
const NOT_BOUND: &str = "lazymkv-menu: not bound to a job";
/// The refusal of a session that did not start or did not run (ST-16).
const NOT_STARTED: &str = "the session could not be started";
/// The most bytes of a state file that are read.
const STATE_MAX_BYTES: u64 = 1024 * 1024;
/// The most seconds a session may be given (as `run_session` has it).
const MAXSEC_MAX: u64 = 3600;
/// The highest number of a session's name; past it is the session stop.
const NAME_LAST: u64 = 999;
/// The key of `names` under which an explorer's numbers are kept.
const EXPLORER_KEY: &str = "e";
/// The id of Play.
const PLAY_ID: &str = "play";
/// The fault of a check whose stored script cannot be read: an owner-side cause.
const FAULT_SCRIPT: &str = "script unreadable";
/// The brief a bound work folder holds (T8-1).
const BRIEF_FILE: &str = "BRIEF.md";
/// The explorer's folder of scripts in the work folder (T8-1).
const SCRIPTS_DIR: &str = "scripts";
/// The checker's list of ids in the work folder (T8-1).
const IDS_FILE: &str = "ids.txt";
/// The folder of the agent's pictures in the work folder.
const SHOTS_DIR: &str = "shots";
/// The fault of a session that ran and left a process behind (T5-1).
const FAULT_LEFT: &str = "process left";
/// The fault of a session `run_session` refused (ST-16).
const FAULT_NOT_STARTED: &str = "not started";
/// The keys of a state file, and no others.
const KEYS: [&str; 21] = [
    "form", "role", "runtime", "disc", "job", "folder", "work", "profile", "maxsec", "cap", "entries", "used", "names",
    "checks", "running", "closed", "fault", "runtime_sha", "launcher", "java_home", "menu_work",
];

/// The role a state file binds the command to (ST-8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Plays scripts the agent writes in its work folder.
    Explorer,
    /// Runs the map's stored scripts by id and gets one picture back.
    Checker,
}

impl Role {
    /// The role's word in the state file and in the refusals.
    fn word(self) -> &'static str {
        match self {
            Role::Explorer => "explorer",
            Role::Checker => "checker",
        }
    }
}

/// What a role's sessions are played with (ST-8, ST-10): the runtime file, the disc tree's name, the job and the
/// role's folder (the session is `JOB/FOLDER/NAME`), the agent's work folder, the player's profile, the driver's
/// seconds (1 to 3,600) and the places a runtime file of the second form needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    /// The runtime file, an absolute path.
    pub runtime: PathBuf,
    /// The disc tree's plain name.
    pub disc: String,
    /// The job's plain name.
    pub job: String,
    /// The role's plain folder name, such as `explorer-1`.
    pub folder: String,
    /// The agent's work folder, an absolute path.
    pub work: PathBuf,
    /// The player's profile, passed to every session (ST-10).
    pub profile: Profile,
    /// The driver's `-maxsec` of every session.
    pub maxsec: u32,
    /// The launcher, the menu work folder and Java's home, absolute paths; `None` for a runtime file of the first
    /// form, which names its own.
    pub places: Option<Places>,
}

/// What step 5's runner reads of a state file (ST-15, ST-16, T5-1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateView {
    /// The role.
    pub role: Role,
    /// The sessions counted, plays and checks alike.
    pub used: u32,
    /// The session names of each id's counted checks, in run order.
    pub checks: BTreeMap<String, Vec<String>>,
    /// True while a session's mark is set (a running session, or one of a killed command).
    pub running: bool,
    /// True once `close_state` ran.
    pub closed: bool,
    /// The last fault: `setup 70`-style, `not started` or `process left`.
    pub fault: Option<String>,
}

/// One stored check: the map's script and the explorer's label shot.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    script: PathBuf,
    label_shot: Option<String>,
}

/// A state file as read, every number bounded.
#[derive(Clone, Debug, PartialEq)]
struct State {
    role: Role,
    binding: Binding,
    cap: u32,
    entries: BTreeMap<String, Entry>,
    used: u32,
    names: BTreeMap<String, u64>,
    checks: BTreeMap<String, Vec<String>>,
    /// The mark as the file holds it; `None` for `null`.
    running: Option<Value>,
    closed: bool,
    fault: Option<String>,
    /// The SHA-256 of the runtime file's bytes at the bind (T5-3).
    runtime_sha: String,
}

/// True for an id: `play` or `c` and three digits.
fn is_id(id: &str) -> bool {
    id == PLAY_ID || (id.len() == 4 && id.starts_with('c') && id[1..].bytes().all(|byte| byte.is_ascii_digit()))
}

/// True for a shot name: one or two lower-case letters and one to three digits. The briefs' tests hold the briefs'
/// words for it to this function (D-I4).
pub(crate) fn shot_name(name: &[u8]) -> bool {
    let letters = name.iter().take_while(|byte| byte.is_ascii_lowercase()).count();
    let digits = &name[letters..];
    (1..=2).contains(&letters) && (1..=3).contains(&digits.len()) && digits.iter().all(u8::is_ascii_digit)
}

/// True for 64 lower-case hex digits: a SHA-256 as `sha256_hex` writes it.
fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The runtime file's bytes, read as `read_runtime` reads them; the bind pins their hash (T5-3).
fn runtime_file_bytes(binding: &Binding) -> Result<Vec<u8>, String> {
    read_runtime_bytes(&binding.runtime).map_err(|_| "the runtime file does not read".to_string())
}

/// A number of the state file as a `u32`; a larger one is `u32::MAX`.
fn bounded(value: &Value) -> Option<u32> {
    value.as_u64().map(|number| u32::try_from(number).unwrap_or(u32::MAX))
}

/// The absolute path a string of the state file holds.
fn absolute(value: &Value) -> Option<PathBuf> {
    value.as_str().map(PathBuf::from).filter(|path| path.is_absolute())
}

/// The places a state holds: its three keys all `null` (none), or all three absolute paths. `None` for anything else.
fn places_of(object: &Map<String, Value>) -> Option<Option<Places>> {
    let [launcher, work, java_home] = ["launcher", "menu_work", "java_home"].map(|key| &object[key]);
    if launcher.is_null() && work.is_null() && java_home.is_null() {
        return Some(None);
    }
    let places = Places { launcher: absolute(launcher)?, work: absolute(work)?, java_home: absolute(java_home)? };
    Some(Some(places))
}

/// Err when `binding` has a path that is not absolute, a name that is not plain, an invalid profile or a time outside
/// 1 to 3,600 seconds.
fn check_binding(binding: &Binding) -> Result<(), String> {
    if !binding.runtime.is_absolute() || !binding.work.is_absolute() {
        return Err("the runtime file and the work folder must be absolute paths".to_string());
    }
    if let Some(places) = &binding.places {
        if ![&places.launcher, &places.work, &places.java_home].iter().all(|path| path.is_absolute()) {
            return Err("the launcher, Java's folder and the menu work folder must be absolute paths".to_string());
        }
    }
    if ![&binding.disc, &binding.job, &binding.folder].iter().all(|name| plain_name(name)) {
        return Err("the disc, the job and the folder must be plain names".to_string());
    }
    Profile::from_value(&binding.profile.to_value())?;
    if !(1..=MAXSEC_MAX).contains(&u64::from(binding.maxsec)) {
        return Err("the session's time is not 1 to 3,600 seconds".to_string());
    }
    Ok(())
}

impl State {
    /// A new state: nothing used, nothing run, open.
    fn new(role: Role, binding: &Binding, cap: u32, entries: BTreeMap<String, Entry>, runtime_sha: String) -> State {
        State {
            role,
            binding: binding.clone(),
            cap,
            entries,
            used: 0,
            names: BTreeMap::new(),
            checks: BTreeMap::new(),
            running: None,
            closed: false,
            fault: None,
            runtime_sha,
        }
    }

    /// The state a JSON value holds; `None` for anything but exactly the form's keys with values of their kind.
    fn from_value(value: &Value) -> Option<State> {
        let object = value.as_object()?;
        if object.len() != KEYS.len() || KEYS.iter().any(|key| !object.contains_key(*key)) {
            return None;
        }
        if object["form"].as_str() != Some(STATE_FORM) {
            return None;
        }
        let role = match object["role"].as_str()? {
            "explorer" => Role::Explorer,
            "checker" => Role::Checker,
            _ => return None,
        };
        let name = |key: &str| object[key].as_str().filter(|name| plain_name(name)).map(String::from);
        let maxsec = object["maxsec"].as_u64().filter(|seconds| (1..=MAXSEC_MAX).contains(seconds))?;
        let binding = Binding {
            runtime: absolute(&object["runtime"])?,
            disc: name("disc")?,
            job: name("job")?,
            folder: name("folder")?,
            work: absolute(&object["work"])?,
            profile: Profile::from_value(&object["profile"]).ok()?,
            maxsec: maxsec as u32,
            places: places_of(object)?,
        };
        let mut entries = BTreeMap::new();
        for (id, entry) in object["entries"].as_object()? {
            entries.insert(id.clone(), entry_of(id, entry)?);
        }
        let mut names = BTreeMap::new();
        for (key, number) in object["names"].as_object()? {
            names.insert(key.clone(), number.as_u64()?);
        }
        let mut checks = BTreeMap::new();
        for (id, runs) in object["checks"].as_object()? {
            let runs = runs.as_array()?.iter().map(|run| run.as_str().map(String::from)).collect::<Option<_>>()?;
            checks.insert(id.clone(), runs);
        }
        let fault = match &object["fault"] {
            Value::Null => None,
            Value::String(text) => Some(text.clone()),
            _ => return None,
        };
        Some(State {
            role,
            binding,
            cap: bounded(&object["cap"])?,
            entries,
            used: bounded(&object["used"])?,
            names,
            checks,
            running: Some(object["running"].clone()).filter(|mark| !mark.is_null()),
            closed: object["closed"].as_bool()?,
            fault,
            runtime_sha: object["runtime_sha"].as_str().filter(|sha| is_hash(sha))?.to_string(),
        })
    }

    /// The state as the JSON of its form.
    fn to_value(&self) -> Value {
        let entries: Map<String, Value> = self
            .entries
            .iter()
            .map(|(id, entry)| {
                let script = entry.script.to_string_lossy();
                (id.clone(), json!({"script": script, "label_shot": entry.label_shot}))
            })
            .collect();
        let places = self.binding.places.as_ref();
        let place = |of: fn(&Places) -> &PathBuf| places.map(|places| of(places).to_string_lossy());
        json!({
            "form": STATE_FORM,
            "role": self.role.word(),
            "runtime": self.binding.runtime.to_string_lossy(),
            "disc": self.binding.disc,
            "job": self.binding.job,
            "folder": self.binding.folder,
            "work": self.binding.work.to_string_lossy(),
            "profile": self.binding.profile.to_value(),
            "maxsec": self.binding.maxsec,
            "cap": self.cap,
            "entries": entries,
            "used": self.used,
            "names": self.names,
            "checks": self.checks,
            "running": self.running.clone().unwrap_or(Value::Null),
            "closed": self.closed,
            "fault": self.fault,
            "runtime_sha": self.runtime_sha,
            "launcher": place(|places| &places.launcher),
            "java_home": place(|places| &places.java_home),
            "menu_work": place(|places| &places.work),
        })
    }

    /// The sessions a role may count in all: an explorer's cap, or a checker's cap times its ids.
    fn total(&self) -> u64 {
        match self.role {
            Role::Explorer => u64::from(self.cap),
            Role::Checker => u64::from(self.cap) * self.entries.len() as u64,
        }
    }
}

/// One stored check of the state file: an id, exactly `script` (an absolute path) and `label_shot` (`null` or a shot
/// name).
fn entry_of(id: &str, value: &Value) -> Option<Entry> {
    let object = value.as_object()?;
    if !is_id(id) || object.len() != 2 {
        return None;
    }
    let label_shot = match object.get("label_shot")? {
        Value::Null => None,
        Value::String(shot) if shot_name(shot.as_bytes()) => Some(shot.clone()),
        _ => return None,
    };
    Some(Entry { script: absolute(object.get("script")?)?, label_shot })
}

/// Writes `state` to a new file at `path`; an existing file, link or dangling link there is an error (ST-8).
fn write_new(path: &Path, state: &State) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| "the state file exists already or cannot be made".to_string())?;
    let written = file.write_all(&state_bytes(state)).and_then(|()| file.flush());
    if written.is_err() {
        // The file was made by this call (`create_new`), so it is this call's to remove (T8-2).
        drop(file);
        let gone = fs::remove_file(path).is_ok();
        return Err(format!("the state file cannot be written{}", if gone { "" } else { LEFTOVER }));
    }
    Ok(())
}

/// The bytes of a state file.
fn state_bytes(state: &State) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(&state.to_value()).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

/// The state file of the program at `program`: `STATE_FILE` in the program's folder, not canonicalized; `None` when
/// the path has no parent (T5-2).
pub fn state_beside(program: &Path) -> Option<PathBuf> {
    program.parent().map(|folder| folder.join(STATE_FILE))
}

/// The state file of the running program at `program` (T5-4): the program's real path (a symbolic link it was
/// started through is resolved), which must be a plain file with exactly one link (a hard link is never followed to
/// a state), then `state_beside` of that real path, when that file exists. `None` is not bound. What remains: an
/// agent that can start a program of its own is not held by this command at all.
pub fn own_state(program: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(program).ok()?;
    if !is_plain_single(&real).ok()? {
        return None;
    }
    state_beside(&real).filter(|state| state.exists())
}

/// The real path of `path`, or of its nearest existing parent joined with the rest when it does not exist yet; only
/// for comparisons.
fn real_or_nearest(path: &Path) -> Option<PathBuf> {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(real) = fs::canonicalize(at) {
            return Some(rest.iter().rev().fold(real, |path: PathBuf, part| path.join(part)));
        }
        rest.push(at.file_name()?.to_os_string());
        at = at.parent()?;
    }
}

/// The folder a state file stands in (the current folder for a bare name).
fn state_folder(state: &Path) -> &Path {
    state.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// True when `path` cannot be trusted against whoever can write in `base`: its real path is the real path of `base` or
/// lies inside it, or a part of it as spelled is held there (`held_by`). True too when either path cannot be resolved,
/// which fails on the safe side. Only for comparisons. Not seen: a link outside `base` that leads to a link inside it
/// which leads out again, since no part as spelled stands in `base` and the end lies outside it.
fn lies_in(path: &Path, base: &Path) -> bool {
    match (real_or_nearest(path), real_or_nearest(base)) {
        (Some(real), Some(base)) => real.starts_with(&base) || path.ancestors().any(|part| held_by(part, &base)),
        _ => true,
    }
}

/// True when `part`, a path as spelled, could be led elsewhere by whoever can write in `base`, a real path: it stands
/// below `base` itself (its parent made real, its last name as it is, so a link is not followed), so it can be swapped
/// for a link, or it is a link that cannot be resolved, whose end is not known.
fn held_by(part: &Path, base: &Path) -> bool {
    let link = fs::symlink_metadata(part).is_ok_and(|meta| meta.file_type().is_symlink());
    if link && fs::canonicalize(part).is_err() {
        return true;
    }
    // A root, or a part that ends in `..`, has no name of its own to look at.
    let (Some(parent), Some(name)) = (part.parent(), part.file_name()) else { return false };
    let parent = if parent.as_os_str().is_empty() { Path::new(".") } else { parent };
    // `base` itself cannot be swapped by who writes in it, so a path may pass through it (`base/../x`).
    real_or_nearest(parent).map(|parent| parent.join(name)).is_none_or(|at| at != base && at.starts_with(base))
}

/// T8-3: nothing the command trusts may stand in the agent's work folder, which the agent can write anywhere, and the
/// work folder may not lie in the command folder `folder` either (`lies_in`: real paths and the paths as spelled are
/// compared, equal paths count as inside): the runtime file, each stored script and, when the runtime file parses, the
/// folder of the runtime's programs and the folder of the disc trees and the sessions (in the first form one folder,
/// the runtime's root), and in the second form the launcher and Java's home too. FW-4: nor may the work folder lie in
/// either of those two folders, which hold the programs, the sessions the command and the checker trust and the disc
/// trees, or, in the second form, in Java's home. A runtime file of the second form needs the binding's places. Err is
/// a fixed sentence.
fn check_trusted(folder: &Path, binding: &Binding, runtime_bytes: &[u8], scripts: &[&Path]) -> Result<(), String> {
    if lies_in(&binding.work, folder) {
        return Err("the work folder is inside the command folder".to_string());
    }
    if lies_in(&binding.runtime, &binding.work) {
        return Err("the runtime file is inside the work folder".to_string());
    }
    if let Ok(file) = parse_runtime_file(runtime_bytes, &binding.runtime) {
        let rt = file.with(binding.places.as_ref())?;
        let folders = [rt.programs.as_path(), rt.work.as_path()];
        // Java's home is there for the second form alone; the first form's launcher stands in its root.
        let given = rt.java_home.as_deref().map(|java_home| [rt.launcher.as_path(), java_home]);
        if folders.into_iter().chain(given.into_iter().flatten()).any(|path| lies_in(path, &binding.work)) {
            return Err("the runtime root is inside the work folder".to_string());
        }
        if folders.into_iter().chain(rt.java_home.as_deref()).any(|path| lies_in(&binding.work, path)) {
            return Err("the work folder is inside the runtime root".to_string());
        }
    }
    if scripts.iter().any(|script| lies_in(script, &binding.work)) {
        return Err("the map is inside the work folder".to_string());
    }
    Ok(())
}

/// T5-2: the state file is named `STATE_FILE`, its folder exists as a real folder, and that folder is neither the work
/// folder nor inside it (real paths compared). Err is a fixed sentence.
fn check_state_place(state: &Path, work: &Path) -> Result<(), String> {
    if state.file_name().and_then(|name| name.to_str()) != Some(STATE_FILE) {
        return Err(format!("the state file must be named {STATE_FILE}"));
    }
    let folder = state.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if !real_folder(folder) {
        return Err("the state file's folder must exist".to_string());
    }
    let real = fs::canonicalize(folder).map_err(|_| "the state file's folder must exist".to_string())?;
    let real_work = real_or_nearest(work).ok_or("the state file must not be inside the work folder")?;
    if real.starts_with(&real_work) {
        return Err("the state file must not be inside the work folder".to_string());
    }
    Ok(())
}

/// Binds an explorer: writes a new state file at `state` for `cap` sessions (ST-8). The state must stand where
/// `check_state_place` allows (T5-2); the runtime file is read and its hash pinned in the state (T5-3). Err is a
/// fixed sentence.
pub fn bind_explorer(state: &Path, binding: &Binding, cap: u32) -> Result<(), String> {
    check_binding(binding)?;
    check_state_place(state, &binding.work)?;
    if cap < 1 {
        return Err("the cap must be at least 1".to_string());
    }
    let bytes = runtime_file_bytes(binding)?;
    check_trusted(state_folder(state), binding, &bytes, &[])?;
    write_new(state, &State::new(Role::Explorer, binding, cap, BTreeMap::new(), sha256_hex(&bytes)))
}

/// Binds a checker: writes a new state file at `state` for the ids of `entries`, each run at most `runs_per_id`
/// times (ST-8). Each id is `play` or `c` and three digits and given once, its script an absolute path and its label
/// shot a shot name. The state must stand where `check_state_place` allows (T5-2); the runtime file is read and its
/// hash pinned in the state (T5-3). Err is a fixed sentence.
pub fn bind_checker(state: &Path, binding: &Binding, runs_per_id: u32, entries: &[CheckEntry]) -> Result<(), String> {
    check_binding(binding)?;
    check_state_place(state, &binding.work)?;
    if runs_per_id < 1 {
        return Err("the runs for one id must be at least 1".to_string());
    }
    if entries.is_empty() {
        return Err("a checker needs at least one id".to_string());
    }
    let mut stored = BTreeMap::new();
    for entry in entries {
        let shot_ok = entry.label_shot.as_deref().is_none_or(|shot| shot_name(shot.as_bytes()));
        if !is_id(&entry.id) || !shot_ok || !entry.script.is_absolute() {
            return Err("an entry has a bad id, label shot or script path".to_string());
        }
        let value = Entry { script: entry.script.clone(), label_shot: entry.label_shot.clone() };
        if stored.insert(entry.id.clone(), value).is_some() {
            return Err("an id is given twice".to_string());
        }
    }
    let bytes = runtime_file_bytes(binding)?;
    let scripts: Vec<&Path> = entries.iter().map(|entry| entry.script.as_path()).collect();
    check_trusted(state_folder(state), binding, &bytes, &scripts)?;
    write_new(state, &State::new(Role::Checker, binding, runs_per_id, stored, sha256_hex(&bytes)))
}

/// What a bind checks before it makes or writes anything (T8-1, T8-3): the binding as `bind_explorer` and
/// `bind_checker` check it, a `cap` of at least 1, a runtime file that reads, a command folder `dir`, which need not
/// exist yet, that is not inside the work folder, and `check_trusted` (the work folder, the runtime file, what the
/// runtime and its places name and the checker's `map` folder are not where they must not be). When the runtime file
/// parses, also FW-7: the role's folder `WORK/run/JOB/FOLDER`, `WORK` being the runtime's work folder, must not exist
/// yet (anything there, even a link, is refused as `the role's folder exists already`), and `WORK/disc` and the disc
/// tree must be real folders, refused with the words `run_session` has for it. Err is a fixed sentence without a path.
pub fn check_bind(dir: &Path, binding: &Binding, cap: u32, map: Option<&Path>) -> Result<(), String> {
    check_binding(binding)?;
    if cap < 1 {
        return Err("the cap must be at least 1".to_string());
    }
    let bytes = runtime_file_bytes(binding)?;
    if lies_in(dir, &binding.work) {
        return Err("the command folder must not be inside the work folder".to_string());
    }
    check_trusted(dir, binding, &bytes, map.as_slice())?;
    if let Ok(rt) = parse_runtime(&bytes, &binding.runtime, binding.places.as_ref()) {
        let role_folder = rt.work.join(SESSIONS_DIR).join(&binding.job).join(&binding.folder);
        if present(&role_folder) {
            return Err("the role's folder exists already".to_string());
        }
        let discs = rt.work.join(DISCS_DIR);
        if !real_folder(&discs) || !real_folder(&discs.join(&binding.disc)) {
            return Err(DISC_NOT_A_FOLDER.to_string());
        }
    }
    Ok(())
}

/// FW-8: the program a bind copies must not lie in the work folder (real paths compared), so the agent cannot have
/// written it. Err is a fixed sentence.
pub fn check_program(binding: &Binding, program: &Path) -> Result<(), String> {
    if lies_in(program, &binding.work) {
        return Err("the program is inside the work folder".to_string());
    }
    Ok(())
}

/// T8-3, the early form for a checker: the stored scripts' real paths are not inside the work folder. `bind_checker`
/// checks the same again as the real gate. Err is a fixed sentence.
pub fn check_scripts(binding: &Binding, scripts: &[&Path]) -> Result<(), String> {
    if scripts.iter().any(|script| lies_in(script, &binding.work)) {
        return Err("the map is inside the work folder".to_string());
    }
    Ok(())
}

/// True when something of the names `prepare_work` writes for `role` is in `work` already.
pub fn work_taken(role: Role, work: &Path) -> bool {
    let second = match role {
        Role::Explorer => SCRIPTS_DIR,
        Role::Checker => IDS_FILE,
    };
    [BRIEF_FILE, second].iter().any(|name| present(&work.join(name)))
}

/// The ending of a reason when a call could not remove what it had made (T8-2).
pub const LEFTOVER: &str = "; a leftover could not be removed";

/// Writes `contents` to a new file at `path`; an existing file or link there is an error and nothing is removed. Once
/// the file was made by this call, a failure of the write removes it again (T8-2); if that fails too, the error's
/// text is `LEFTOVER`.
fn write_file_new(path: &Path, contents: &[u8]) -> io::Result<()> {
    write_new_removing(path, |file| file.write_all(contents).and_then(|()| file.flush()))
}

/// Makes the new file `path` and lets `write` fill it. A failure of `write` removes the file this call made, and gives
/// the error of `write`, or the `LEFTOVER` error when the removal fails (T8-2). A failed make removes nothing.
fn write_new_removing(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    match write(&mut file) {
        Ok(()) => Ok(()),
        Err(error) => {
            drop(file);
            Err(if fs::remove_file(path).is_ok() { error } else { io::Error::other(LEFTOVER) })
        }
    }
}

/// Makes `work` when it is missing and writes into it, each one new (T8-1): `BRIEF.md`, the role's brief; for the
/// explorer the empty folder `scripts` (its brief says the folder is there already); for the checker `ids.txt`, one
/// id a line, each line ended by LF. Something of those names there already is an error before anything is written
/// (`work_taken`). A failure after `BRIEF.md` was written removes it again (T8-2); if that fails too, the error's text
/// is `LEFTOVER`. `work` itself, even when this call made it, stays.
pub fn prepare_work(role: Role, work: &Path, ids: &[String]) -> io::Result<()> {
    fs::create_dir_all(work)?;
    if work_taken(role, work) {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    let (kind, lines) = match role {
        Role::Explorer => (BriefRole::Explorer, None),
        Role::Checker => (BriefRole::Checker, Some(ids.iter().map(|id| format!("{id}\n")).collect::<String>())),
    };
    let brief_file = work.join(BRIEF_FILE);
    write_file_new(&brief_file, brief(kind).as_bytes())?;
    let second = match lines {
        None => fs::create_dir(work.join(SCRIPTS_DIR)),
        Some(lines) => write_file_new(&work.join(IDS_FILE), lines.as_bytes()),
    };
    if let Err(error) = second {
        return Err(if fs::remove_file(&brief_file).is_ok() { error } else { io::Error::other(LEFTOVER) });
    }
    Ok(())
}

/// The state file opened for reading and writing and locked: a plain file, not a link. The lock ends with the file.
fn open_locked(path: &Path) -> Option<File> {
    if !fs::symlink_metadata(path).ok()?.file_type().is_file() {
        return None;
    }
    let file = OpenOptions::new().read(true).write(true).open(path).ok()?;
    file.lock().ok()?;
    Some(file)
}

/// The state the locked file holds, at most 1 MiB; `None` when it does not read as the form.
fn load(file: &mut File) -> Option<State> {
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut bytes = Vec::new();
    (&*file).take(STATE_MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > STATE_MAX_BYTES {
        return None;
    }
    State::from_value(&serde_json::from_slice(&bytes).ok()?)
}

/// Rewrites the locked file with `state` through the same handle: the new bytes from the start, padded with spaces to
/// at least the file's old length, then the length cut to the new bytes', then a flush. A write that was cut off
/// before the cut leaves the new state and white space, which still reads as the new state (B-M2), and a failed write
/// does not leave an empty state.
fn save(file: &mut File, state: &State) -> io::Result<()> {
    let old = file.metadata()?.len();
    let (bytes, len) = padded_state_bytes(state, old);
    file.seek(SeekFrom::Start(0))?;
    file.write_all(&bytes)?;
    file.set_len(len)?;
    file.flush()
}

/// The bytes `save` writes for `state` over a file of `old` bytes, and the length it then cuts the file to: the state's
/// bytes with spaces after them up to `old` (none when the state is as long or longer), and the state's own length.
fn padded_state_bytes(state: &State, old: u64) -> (Vec<u8>, u64) {
    let mut bytes = state_bytes(state);
    let len = bytes.len() as u64;
    if old > len {
        bytes.resize(old as usize, b' ');
    }
    (bytes, len)
}

/// Marks the state file closed, under its lock (ST-8): every later verb is refused with `the state is closed`. A
/// closed state stays as it is. Waits while a verb holds the lock. Err is a fixed sentence.
pub fn close_state(state: &Path) -> Result<(), String> {
    let mut file = open_locked(state).ok_or("the state file cannot be opened")?;
    let mut read = load(&mut file).ok_or("the state file does not read as the form")?;
    if !read.closed {
        read.closed = true;
        save(&mut file, &read).map_err(|_| "the state file cannot be written")?;
    }
    Ok(())
}

/// What step 5's runner reads of the state file, under its lock (ST-15, ST-16, T5-1). Waits while a verb holds the
/// lock. Err is a fixed sentence.
pub fn read_state(state: &Path) -> Result<StateView, String> {
    let mut file = open_locked(state).ok_or("the state file cannot be opened")?;
    let read = load(&mut file).ok_or("the state file does not read as the form")?;
    Ok(StateView {
        role: read.role,
        used: read.used,
        checks: read.checks,
        running: read.running.is_some(),
        closed: read.closed,
        fault: read.fault,
    })
}

/// The pause between two tries of the state file's lock in `close_read_state_within` (A3-1).
const STATE_LOCK_POLL: Duration = Duration::from_millis(200);

/// The state file opened for reading and writing without waiting: a plain file, not a link, looked at before the open
/// and again through the opened handle. On Unix the open passes `O_NONBLOCK`, so a path swapped for a FIFO in between
/// is opened at once (and then refused as not a plain file) instead of blocking until a reader or writer comes.
fn open_unwaiting(path: &Path) -> Option<File> {
    if !fs::symlink_metadata(path).ok()?.file_type().is_file() {
        return None;
    }
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // The ABI value of O_NONBLOCK, as `lazymkv_platform`'s plain read has it; any other Unix gets 0.
        #[cfg(target_os = "macos")]
        const O_NONBLOCK: i32 = 0x0004;
        #[cfg(target_os = "linux")]
        const O_NONBLOCK: i32 = 0o4000;
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        const O_NONBLOCK: i32 = 0;
        options.custom_flags(O_NONBLOCK);
    }
    let file = options.open(path).ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

/// Step 5's bounded form of `close_state` followed by `read_state`, for the runner's wait after a role (A3-1, SA-11):
/// the state file is opened without waiting (`open_unwaiting`) and its lock tried with `File::try_lock`; while another
/// handle holds the lock, `sleep` is called with 200 ms (less at the end) and the lock tried again, until the pauses
/// add up to `bound`. Under the lock the state is marked closed, as `close_state` does, and read, as `read_state`
/// does. Gives the view, or a fixed sentence (`the state file stayed locked` when the lock was not got in time), and
/// the time given to `sleep`. `close_state` and `read_state` are left as they are for their callers.
pub fn close_read_state_within(
    state: &Path,
    bound: Duration,
    sleep: &dyn Fn(Duration),
) -> (Result<StateView, String>, Duration) {
    let mut slept = Duration::ZERO;
    let Some(mut file) = open_unwaiting(state) else {
        return (Err("the state file cannot be opened".to_string()), slept);
    };
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if slept < bound => {
                let pause = STATE_LOCK_POLL.min(bound - slept);
                sleep(pause);
                slept += pause;
            }
            Err(fs::TryLockError::WouldBlock) => return (Err("the state file stayed locked".to_string()), slept),
            Err(fs::TryLockError::Error(_)) => return (Err("the state file cannot be opened".to_string()), slept),
        }
    }
    let Some(mut read) = load(&mut file) else {
        return (Err("the state file does not read as the form".to_string()), slept);
    };
    if !read.closed {
        read.closed = true;
        if save(&mut file, &read).is_err() {
            return (Err("the state file cannot be written".to_string()), slept);
        }
    }
    let view = StateView {
        role: read.role,
        used: read.used,
        checks: read.checks,
        running: read.running.is_some(),
        closed: read.closed,
        fault: read.fault,
    };
    (Ok(view), slept)
}

/// How a verb ended other than with a session's exit (ST-9).
#[derive(Debug, PartialEq, Eq)]
enum Fail {
    /// No verb: `USAGE`.
    Usage,
    /// No state, or one that does not read as the form.
    NotBound,
    /// `refused: REASON`, a fixed sentence.
    Refused(String),
    /// The session stop.
    Stop,
    /// The runtime's files changed.
    Runtime,
}

fn refused(reason: impl Into<String>) -> Fail {
    Fail::Refused(reason.into())
}

/// The command (ST-8, ST-9): `args` are the words after the program's name, `state` the role's state file (the
/// program finds it with `state_beside`, T5-2; `None` is not bound). The state's name is not checked here. Writes
/// the verb's lines to `out` and its refusals to `err`, and gives the exit code. A session gets no cancel.
pub fn main_with(
    args: &[String],
    state: Option<&Path>,
    guard: &dyn ProcessGuard,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let code = match command(args, state, guard, out, err) {
        Ok(code) => code,
        Err(Fail::Usage) => {
            let _ = writeln!(err, "{USAGE}");
            EXIT_REFUSED
        }
        Err(Fail::NotBound) => {
            let _ = writeln!(err, "{NOT_BOUND}");
            EXIT_REFUSED
        }
        Err(Fail::Refused(reason)) => {
            let _ = writeln!(err, "refused: {reason}");
            EXIT_REFUSED
        }
        Err(Fail::Stop) => {
            let _ = writeln!(err, "{STOP_SESSIONS}");
            EXIT_STOP
        }
        Err(Fail::Runtime) => {
            let _ = writeln!(out, "{STOP_RUNTIME}");
            EXIT_RUNTIME
        }
    };
    let _ = out.flush();
    let _ = err.flush();
    code
}

/// The verb, with the state file locked until it ends.
fn command(
    args: &[String],
    state: Option<&Path>,
    guard: &dyn ProcessGuard,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, Fail> {
    let (verb, rest) = args.split_first().ok_or(Fail::Usage)?;
    let mut file = open_locked(state.ok_or(Fail::NotBound)?).ok_or(Fail::NotBound)?;
    let mut read = load(&mut file).ok_or(Fail::NotBound)?;
    if read.closed {
        return Err(refused("the state is closed"));
    }
    match verb.as_str() {
        "status" => {
            if !rest.is_empty() {
                return Err(refused("status takes no argument"));
            }
            let _ = writeln!(out, "sessions used {} of {}", read.used, read.total());
            Ok(EXIT_OK)
        }
        "play" => play(&mut file, &mut read, rest, guard, out, err),
        "check" => check(&mut file, &mut read, rest, guard, out, err),
        _ => Err(refused("the verbs are play, check and status")),
    }
}

/// `play SCRIPT` (ST-9): one session of a script in the work folder, its shown lines, its pictures copied into
/// `shots/eNNN/`, and `== session eNNN exit RC wall Ns pictures K`.
fn play(
    file: &mut File,
    state: &mut State,
    rest: &[String],
    guard: &dyn ProcessGuard,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, Fail> {
    if state.role != Role::Explorer {
        return Err(refused(format!("play is not a verb of the {}", state.role.word())));
    }
    let [script] = rest else {
        return Err(refused("play takes one script and nothing else"));
    };
    let number = state.names.get(EXPLORER_KEY).copied().unwrap_or(0).saturating_add(1);
    if state.used >= state.cap || number > NAME_LAST {
        return Err(Fail::Stop);
    }
    let bytes = read_script(&state.binding.work, script)?;
    check_script(&bytes)?;
    let name = format!("e{number:03}");
    let shots = state.binding.work.join(SHOTS_DIR);
    if present(&shots.join(&name)) {
        return Err(refused(format!("shots/{name} already exists")));
    }
    let next = Next { key: EXPLORER_KEY, number, name: &name, check: None, script: &bytes };
    let end = counted(file, state, guard, err, &next)?;
    for line in shown_lines(&end.log) {
        let _ = writeln!(out, "{line}");
    }
    let copied = copy_pictures(&end, &shots, &name);
    // The wall time in whole seconds, cut as the trial's command cut it.
    let wall = end.seconds as u64;
    let _ = writeln!(out, "{}", session_line(&name, end.exit, wall, copied));
    Ok(if end.exit == 0 { EXIT_OK } else { EXIT_FAILED })
}

/// `check ID` (ST-9): one session of the id's stored script, the frame of its label shot written as
/// `shots/ID-N.png` and `shots/ID-N_half.png`, and `== check ID run N exit RC picture shots/ID-N.png` (or `picture
/// none`). `N` is the session name's number, which also names the picture.
fn check(
    file: &mut File,
    state: &mut State,
    rest: &[String],
    guard: &dyn ProcessGuard,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, Fail> {
    if state.role != Role::Checker {
        return Err(refused(format!("check is not a verb of the {}", state.role.word())));
    }
    let [id] = rest else {
        return Err(refused("check takes one id and nothing else"));
    };
    let Some(entry) = state.entries.get(id).cloned() else {
        return Err(refused("not an id of this check"));
    };
    // The id is a key of `entries`, so it is `play` or `c` and three digits.
    let runs = state.checks.get(id).map_or(0, Vec::len);
    if runs as u64 >= u64::from(state.cap) {
        return Err(refused(format!("{id} has been run {runs} times already")));
    }
    let number = state.names.get(id).copied().unwrap_or(0).saturating_add(1);
    if number > NAME_LAST {
        return Err(Fail::Stop);
    }
    let (name, picture) = (format!("v-{id}-{number}"), format!("{id}-{number}"));
    let shots = state.binding.work.join(SHOTS_DIR);
    if [format!("{picture}.png"), format!("{picture}_half.png")].iter().any(|file| present(&shots.join(file))) {
        return Err(refused(format!("shots/{picture}.png already exists")));
    }
    let Ok(bytes) = read_plain(&entry.script, SCRIPT_MAX_BYTES) else {
        // An owner-side cause: nothing is counted, and the fault tells step 5's runner.
        state.fault = Some(FAULT_SCRIPT.to_string());
        let _ = save(file, state);
        return Err(refused(NOT_STARTED));
    };
    let next = Next { key: id, number, name: &name, check: Some(id), script: &bytes };
    let end = counted(file, state, guard, err, &next)?;
    let written = write_frame(&end, entry.label_shot.as_deref(), &shots, &picture);
    let shown = written.then(|| format!("shots/{picture}.png"));
    let _ = writeln!(out, "{}", check_line(id, number, end.exit, shown.as_deref()));
    Ok(if end.exit == 0 { EXIT_OK } else { EXIT_FAILED })
}

/// The session a verb is about to count and play.
struct Next<'a> {
    /// The key of `names` that gets `number`.
    key: &'a str,
    /// The session name's number.
    number: u64,
    /// The session's name.
    name: &'a str,
    /// The id of a check, whose `checks` get the name.
    check: Option<&'a str>,
    /// The script's bytes.
    script: &'a [u8],
}

/// Counts and plays one session (ST-15, ST-16, T5-1, T5-3). The runtime file is read first, once: one that does not
/// read, whose hash is not the state's `runtime_sha` or whose bytes do not parse is the runtime's stop. Then an
/// earlier command's mark is waited out; the name's number, `used`, the check's name and the mark `running =
/// {"session": NAME, "until": START + maxsec + GRACE}`, GRACE being `mark_grace`, are saved; the session is played.
/// `used` and the check's name are taken back, never the number, when `run_session` refuses or the session did not run;
/// a session that did not run sets `fault` to its cause's word and its exit, a refusal to `not started`, and a session
/// that ran and left a process to `process left`. The mark is cleared after.
fn counted(
    file: &mut File,
    state: &mut State,
    guard: &dyn ProcessGuard,
    err: &mut dyn Write,
    next: &Next,
) -> Result<SessionEnd, Fail> {
    // T5-3: the runtime file is read once, its hash must be the bind's, and the same bytes are parsed.
    let bytes = read_runtime_bytes(&state.binding.runtime).map_err(|_| Fail::Runtime)?;
    if sha256_hex(&bytes) != state.runtime_sha {
        return Err(Fail::Runtime);
    }
    let places = state.binding.places.as_ref();
    let rt = parse_runtime(&bytes, &state.binding.runtime, places).map_err(|_| Fail::Runtime)?;
    let grace = mark_grace(rt.layout);
    wait_for_mark(state, grace, err);
    state.names.insert(next.key.to_string(), next.number);
    state.used = state.used.saturating_add(1);
    if let Some(id) = next.check {
        state.checks.entry(id.to_string()).or_default().push(next.name.to_string());
    }
    let until = now_seconds().floor() as u64 + u64::from(state.binding.maxsec) + grace;
    state.running = Some(json!({"session": next.name, "until": until}));
    if save(file, state).is_err() {
        return Err(refused(NOT_STARTED));
    }
    let binding = &state.binding;
    let session = format!("{}/{}/{}", binding.job, binding.folder, next.name);
    let req = SessionRequest {
        disc: &binding.disc,
        session: &session,
        script: next.script,
        profile: &binding.profile,
        maxsec: binding.maxsec,
        pictures: Pictures::Keep,
    };
    let result = run_session(&rt, guard, &|| false, &req);
    state.running = None;
    let outcome = match result {
        Ok(end) if end.ran => {
            if end.left >= 1 {
                state.fault = Some(FAULT_LEFT.to_string());
            }
            Ok(end)
        }
        Ok(end) => {
            state.fault = Some(format!("{} {}", end.cause.word(), end.exit));
            Err(refused(NOT_STARTED))
        }
        Err(SessionRefused::RuntimeChanged(_)) => Err(Fail::Runtime),
        Err(SessionRefused::Exists) => Err(refused(format!("session {} already exists", next.name))),
        Err(
            SessionRefused::Name(_)
            | SessionRefused::NotStarted(_)
            | SessionRefused::TestBuild
            | SessionRefused::Unclean,
        ) => {
            state.fault = Some(FAULT_NOT_STARTED.to_string());
            Err(refused(NOT_STARTED))
        }
    };
    if outcome.is_err() {
        take_back(state, next);
    }
    // A failed save after the session leaves the count saved before it, which is the safe side.
    let _ = save(file, state);
    outcome
}

/// Takes back `used` and the check's name of a session that was not played or did not run (ST-16).
fn take_back(state: &mut State, next: &Next) {
    state.used = state.used.saturating_sub(1);
    if let Some(id) = next.check {
        if let Some(runs) = state.checks.get_mut(id) {
            runs.pop();
            if runs.is_empty() {
                state.checks.remove(id);
            }
        }
    }
}

/// The Unix time in seconds; 0 before 1970.
fn now_seconds() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |since| since.as_secs_f64())
}

/// ST-15: with a mark set, the command that set it is gone (it would hold the lock), and its session may still run.
/// Prints `waiting N s for an earlier session to end` once and sleeps until the mark's `until`, never more than
/// `maxsec + grace` seconds from now whatever the file says, then clears the mark. A mark without a readable `until`
/// is waited out for the whole bound. Nothing is taken back for the dead command's session.
fn wait_for_mark(state: &mut State, grace: u64, err: &mut dyn Write) {
    let Some(mark) = state.running.take() else { return };
    let left = mark_wait(&mark, state.binding.maxsec, grace, now_seconds());
    if left > 0.0 {
        let _ = writeln!(err, "{}", waiting_line(left.ceil() as u64));
        let _ = err.flush();
        std::thread::sleep(Duration::from_secs_f64(left));
    }
}

/// The seconds to wait for `mark` at the Unix time `now` (ST-15): until its `until`, at most `maxsec + grace`; the
/// whole bound for a mark without a readable `until`; 0 or less when its time is over.
fn mark_wait(mark: &Value, maxsec: u32, grace: u64, now: f64) -> f64 {
    let bound = (u64::from(maxsec) + grace) as f64;
    let until = mark.get("until").and_then(Value::as_f64).filter(|until| until.is_finite());
    until.map_or(bound, |until| (until - now).min(bound))
}

/// True when anything at all, even a broken link, is at `path`.
fn present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// True when `path` is a folder and not a link to one.
fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// The bytes of the script `given`, a path taken from the work folder (an absolute one replaces it): its real path
/// must lie inside the work folder's real path (real paths are only compared), and it is read through `read_plain`,
/// so it must be a plain file with one link and at most `SCRIPT_MAX` bytes. After the read the real path is taken
/// again and must be the one checked before: this narrows, and does not close, the window in which a parent folder
/// swapped for a link could be read through.
fn read_script(work: &Path, given: &str) -> Result<Vec<u8>, Fail> {
    let outside = || refused("the script must be a file inside the work folder");
    let path = work.join(given);
    let real_work = fs::canonicalize(work).map_err(|_| outside())?;
    let real = fs::canonicalize(&path).map_err(|_| outside())?;
    if real == real_work || !real.starts_with(&real_work) {
        return Err(outside());
    }
    let bytes = read_plain(&path, SCRIPT_MAX as u64).map_err(|error| {
        if error.kind() == io::ErrorKind::InvalidInput && error.to_string() == PLAIN_TOO_LARGE {
            refused("the script is larger than 64 KiB")
        } else {
            refused("the script is not a plain file with one link")
        }
    })?;
    let again = fs::canonicalize(&path).map_err(|_| outside())?;
    let work_again = fs::canonicalize(work).map_err(|_| outside())?;
    if again != real || work_again != real_work || !again.starts_with(&work_again) {
        return Err(outside());
    }
    Ok(bytes)
}

/// Refuses a script the driver would read otherwise than this code does: a byte that is not printable ASCII, a tab,
/// a CR or an LF; a CR that is not followed by an LF (a reader that ends a line at a lone CR would see two lines where
/// this code sees one; B-M3); a line longer than `LINE_MAX` bytes with its line end; a word (before a `#`) longer than
/// `WORD_MAX` bytes; or a `shot` name or a `keyshot`'s third word that is not a shot name.
fn check_script(bytes: &[u8]) -> Result<(), Fail> {
    if !bytes.iter().all(|byte| matches!(byte, 0x20..=0x7e | b'\t' | b'\r' | b'\n')) {
        return Err(refused("the script holds a character that is not printable ASCII"));
    }
    let lines: Vec<&[u8]> = bytes.split(|byte| *byte == b'\n').collect();
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        // A CR is allowed only as the last byte of a line that an LF ends.
        let ended = index + 1 < lines.len();
        let lone_cr = line.iter().enumerate().any(|(at, byte)| *byte == b'\r' && !(ended && at + 1 == line.len()));
        if lone_cr {
            let what = "a carriage return that is not followed by a line feed";
            return Err(refused(format!("line {number} of the script has {what}")));
        }
        if line.len() + 1 > LINE_MAX {
            return Err(refused(format!("line {number} of the script is longer than {LINE_MAX} bytes")));
        }
        let code = line.split(|byte| *byte == b'#').next().unwrap_or_default();
        let words: Vec<&[u8]> = code.split(u8::is_ascii_whitespace).filter(|word| !word.is_empty()).collect();
        if words.iter().any(|word| word.len() > WORD_MAX) {
            return Err(refused(format!("line {number} of the script has a word longer than {WORD_MAX} bytes")));
        }
        let shot = match words.first().copied() {
            Some(b"shot") => Some(words.get(1).copied().unwrap_or_default()),
            Some(b"keyshot") if words.len() > 2 => Some(words[2]),
            _ => None,
        };
        if shot.is_some_and(|name| !shot_name(name)) {
            let reason = format!("line {number} of the script: a shot name must be a letter or two and a number");
            return Err(refused(reason));
        }
    }
    Ok(())
}

/// `work/shots`, made when missing; false when it is not a real folder.
fn make_shots(shots: &Path) -> bool {
    match fs::create_dir(shots) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => real_folder(shots),
        Err(_) => false,
    }
}

/// Copies each picture the session converted, `SHOT.png` and `SHOT_half.png`, read with `read_png` and written new
/// into `shots/NAME/` (made new). Gives the number of full-size pictures copied. Nothing is read from a session
/// folder that is not a real folder now.
fn copy_pictures(end: &SessionEnd, shots: &Path, name: &str) -> usize {
    let folder = shots.join(name);
    if !make_shots(shots) || fs::create_dir(&folder).is_err() || !real_folder(&end.folder) {
        return 0;
    }
    let mut copied = 0;
    for stem in &end.pictures {
        for (file, full) in [(format!("{stem}.png"), true), (format!("{stem}_half.png"), false)] {
            let Some(picture) = read_png(&end.folder.join(&file)) else { continue };
            if write_png_new(&folder.join(&file), &picture).is_ok() && full {
                copied += 1;
            }
        }
    }
    copied
}

/// Writes the check's picture: the full-size frame of `shot`, or with none of the log's default shot (the last shot
/// before the last ENTER), as `shots/PICTURE.png`, and its half as `shots/PICTURE_half.png`, both new. False, with
/// nothing left written, when there is no such frame or a file cannot be written.
fn write_frame(end: &SessionEnd, shot: Option<&str>, shots: &Path, picture: &str) -> bool {
    if !real_folder(&end.folder) {
        return false;
    }
    let shot = match shot {
        Some(shot) => Some(shot.to_string()),
        None => default_shot(&parse(&end.log)),
    };
    let Some(shot) = shot.filter(|shot| shot_name(shot.as_bytes())) else { return false };
    let Some(frame) = read_png(&end.folder.join(format!("{shot}.png"))) else { return false };
    if !make_shots(shots) {
        return false;
    }
    let full = shots.join(format!("{picture}.png"));
    if write_png_new(&full, &frame).is_err() {
        return false;
    }
    if write_png_new(&shots.join(format!("{picture}_half.png")), &half(&frame)).is_err() {
        let _ = fs::remove_file(&full);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_run::briefs::{brief, BriefRole};
    use crate::menu_run::runtime::{Places, RUNTIME_FORM_V2};
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::StdProcessGuard;

    /// A binding whose runtime file `scratch/runtime.json` exists (it is only read and hashed here).
    fn binding(scratch: &Scratch) -> Binding {
        fs::write(scratch.0.join("runtime.json"), b"{}").unwrap();
        Binding {
            runtime: scratch.0.join("runtime.json"),
            disc: "d01".to_string(),
            job: "job".to_string(),
            folder: "explorer-1".to_string(),
            work: scratch.0.join("work"),
            profile: Profile {
                region: "A".to_string(),
                country: "us".to_string(),
                menu_lang: "eng".to_string(),
                audio_lang: "eng".to_string(),
                pg_lang: "eng".to_string(),
            },
            maxsec: 300,
            places: None,
        }
    }

    /// `cmd/STATE_FILE` in the scratch folder, beside the work folder; `cmd` is made.
    fn state_in(scratch: &Scratch) -> PathBuf {
        fs::create_dir_all(scratch.0.join("cmd")).unwrap();
        scratch.0.join("cmd").join(STATE_FILE)
    }

    /// Runs the command with no runtime behind it: only what ends before a session can be tested here.
    fn menu(state: &Path, args: &[&str]) -> (i32, String, String) {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = main_with(&args, Some(state), &StdProcessGuard, &mut out, &mut err);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    fn script_refusal(bytes: &[u8]) -> Option<String> {
        match check_script(bytes) {
            Ok(()) => None,
            Err(Fail::Refused(reason)) => Some(reason),
            Err(other) => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_script_is_read_as_the_driver_reads_it() {
        assert_eq!(script_refusal(b"key DOWN\r\n\tshot a1 # x\nkeyshot ENTER ab123\n"), None);
        assert_eq!(script_refusal(b"key \x7f\n").unwrap(), "the script holds a character that is not printable ASCII");
        let mut line = vec![b'#'; LINE_MAX - 1];
        assert_eq!(script_refusal(&line), None, "499 bytes and the line end make 500");
        line.push(b'#');
        assert_eq!(script_refusal(&line).unwrap(), "line 1 of the script is longer than 500 bytes");
        let word = format!("key DOWN\nkey {}\n", "A".repeat(WORD_MAX));
        assert_eq!(script_refusal(word.as_bytes()), None);
        let word = format!("key DOWN\nkey {}\n", "A".repeat(WORD_MAX + 1));
        assert_eq!(script_refusal(word.as_bytes()).unwrap(), "line 2 of the script has a word longer than 63 bytes");
        let comment = format!("key DOWN # {}\n", "A".repeat(WORD_MAX + 1));
        assert_eq!(script_refusal(comment.as_bytes()), None, "a word after a # is not read");
        for bad in ["shot\n", "shot A1\n", "shot abc1\n", "shot a1234\n", "shot a\n", "keyshot ENTER 1a\n"] {
            let reason = script_refusal(bad.as_bytes()).unwrap();
            assert_eq!(reason, "line 1 of the script: a shot name must be a letter or two and a number", "{bad:?}");
        }
        assert_eq!(script_refusal(b"keyshot ENTER\nshot zz999\n"), None);
    }

    #[test]
    fn ids_and_shot_names_have_their_forms() {
        for id in ["play", "c000", "c999"] {
            assert!(is_id(id), "{id}");
        }
        for id in ["", "c00", "c0000", "d001", "c00a", "Play", "c\u{661}00"] {
            assert!(!is_id(id), "{id}");
        }
        for shot in ["a1", "ab123", "z9"] {
            assert!(shot_name(shot.as_bytes()), "{shot}");
        }
        for shot in ["", "a", "1", "abc1", "a1234", "A1", "a1b", "a-1"] {
            assert!(!shot_name(shot.as_bytes()), "{shot}");
        }
    }

    #[test]
    fn a_state_with_wild_content_is_not_bound_or_bounded_and_never_panics() {
        let scratch = Scratch::new("command-wild");
        let state = state_in(&scratch);
        bind_explorer(&state, &binding(&scratch), 2).unwrap();
        let good: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        let with = |key: &str, value: Value| {
            let mut changed = good.clone();
            changed[key] = value;
            fs::write(&state, serde_json::to_vec(&changed).unwrap()).unwrap();
        };
        let not_bound = (EXIT_REFUSED, String::new(), "lazymkv-menu: not bound to a job\n".to_string());
        for (key, value) in [
            ("maxsec", json!(0)),
            ("maxsec", json!(3601)),
            ("maxsec", json!(-1)),
            ("used", json!(-1)),
            ("used", json!(1.5)),
            ("cap", json!("2")),
            ("role", json!("reader")),
            ("disc", json!("../d01")),
            ("work", json!("relative")),
            ("names", json!({"e": -3})),
            ("checks", json!({"c001": [1]})),
            ("entries", json!({"x01": {"script": "/s", "label_shot": null}})),
            ("closed", json!("no")),
            ("fault", json!(7)),
            ("form", json!("lazymkv menu command state v3")),
            ("runtime_sha", json!("abc")),
            ("runtime_sha", json!(sha256_hex(b"{}").to_uppercase())),
            ("runtime_sha", json!(null)),
        ] {
            with(key, value.clone());
            assert_eq!(menu(&state, &["status"]), not_bound, "{key} {value}");
        }
        let mut extra = good.clone();
        extra["more"] = json!(1);
        fs::write(&state, serde_json::to_vec(&extra).unwrap()).unwrap();
        assert_eq!(menu(&state, &["status"]), not_bound);
        let deep = vec![b'['; 100_000];
        let big = vec![b' '; STATE_MAX_BYTES as usize + 1];
        for bytes in [b"".as_slice(), b"[]", b"{", deep.as_slice(), big.as_slice()] {
            fs::write(&state, bytes).unwrap();
            assert_eq!(menu(&state, &["status"]), not_bound);
        }
        // Numbers past their range are bounded: a used past the cap, or a huge one, is at the cap.
        with("used", json!(u64::MAX));
        assert_eq!(menu(&state, &["status"]).1, format!("sessions used {} of 2\n", u32::MAX));
        assert_eq!(menu(&state, &["play", "a.txt"]), (EXIT_STOP, String::new(), "session stop reached\n".into()));
        with("used", json!(0));
        with("cap", json!(u64::MAX));
        assert_eq!(menu(&state, &["status"]).1, format!("sessions used 0 of {}\n", u32::MAX));
        // A name number at its last is the session stop.
        with("names", json!({"e": 999}));
        assert_eq!(menu(&state, &["play", "a.txt"]).0, EXIT_STOP);
        with("names", json!({"e": u64::MAX}));
        assert_eq!(menu(&state, &["play", "a.txt"]).0, EXIT_STOP);
        // A mark of any shape does not stop status.
        with("names", json!({}));
        with("running", json!({"until": "soon"}));
        assert_eq!(menu(&state, &["status"]).0, EXIT_OK);
        assert!(read_state(&state).unwrap().running);
    }

    #[test]
    fn a_mark_is_waited_out_to_its_time_and_never_past_maxsec_and_120_seconds() {
        assert_eq!(mark_wait(&json!({"session": "e001", "until": 1010}), 300, 120, 1000.0), 10.0);
        assert!(mark_wait(&json!({"until": 990}), 300, 120, 1000.0) <= 0.0);
        assert_eq!(mark_wait(&json!({"until": 1e300}), 300, 120, 1000.0), 420.0);
        assert_eq!(mark_wait(&json!({"until": 5000}), 1, 120, 1000.0), 121.0);
        for odd in [json!({"until": "soon"}), json!({}), json!([1]), json!(true), json!({"until": null})] {
            assert_eq!(mark_wait(&odd, 60, 120, 1000.0), 180.0, "{odd}");
        }
    }

    #[test]
    fn a_binding_is_checked_before_anything_is_written() {
        let scratch = Scratch::new("command-bind");
        let state = state_in(&scratch);
        let good = binding(&scratch);
        let mut cases = Vec::new();
        for change in 0..6 {
            let mut bad = good.clone();
            match change {
                0 => bad.runtime = PathBuf::from("runtime.json"),
                1 => bad.work = PathBuf::from("work"),
                2 => bad.disc = "d/01".to_string(),
                3 => bad.maxsec = 0,
                4 => bad.maxsec = 3601,
                _ => bad.profile.region = "D".to_string(),
            }
            cases.push(bad);
        }
        for bad in &cases {
            assert!(bind_explorer(&state, bad, 1).is_err(), "{bad:?}");
        }
        assert!(bind_explorer(&state, &good, 0).is_err());
        let entry = |id: &str, shot: Option<&str>, script: &str| CheckEntry {
            id: id.to_string(),
            script: scratch.0.join(script),
            label_shot: shot.map(String::from),
        };
        let checker = Binding { folder: "checker-1".to_string(), ..good.clone() };
        assert!(bind_checker(&state, &checker, 2, &[]).is_err());
        assert!(bind_checker(&state, &checker, 0, &[entry("c001", None, "s")]).is_err());
        assert!(bind_checker(&state, &checker, 2, &[entry("x001", None, "s")]).is_err());
        assert!(bind_checker(&state, &checker, 2, &[entry("c001", Some("A1"), "s")]).is_err());
        let relative = CheckEntry { script: PathBuf::from("s"), ..entry("c001", None, "s") };
        assert!(bind_checker(&state, &checker, 2, &[relative]).is_err());
        assert!(bind_checker(&state, &checker, 2, &[entry("c001", None, "s"), entry("c001", None, "t")]).is_err());
        assert!(!present(&state), "nothing was written");
        bind_checker(&state, &checker, 2, &[entry("c001", Some("a1"), "s"), entry("play", None, "p")]).unwrap();
        let view = read_state(&state).unwrap();
        assert_eq!((view.role, view.used, view.running, view.closed), (Role::Checker, 0, false, false));
        assert_eq!(view.fault, None);
        assert_eq!(menu(&state, &["status"]).1, "sessions used 0 of 4\n");
    }

    #[test]
    fn a_state_is_bound_only_by_its_name_in_a_folder_outside_the_work_folder() {
        let scratch = Scratch::new("command-place");
        let good = binding(&scratch);
        let named = "the state file must be named lazymkv-menu.state.json";
        assert_eq!(bind_explorer(&scratch.0.join("state.json"), &good, 1), Err(named.to_string()));
        let missing = scratch.0.join("absent").join(STATE_FILE);
        assert_eq!(bind_explorer(&missing, &good, 1), Err("the state file's folder must exist".to_string()));
        let inside = "the state file must not be inside the work folder".to_string();
        fs::create_dir_all(scratch.0.join("work/deeper")).unwrap();
        assert_eq!(bind_explorer(&scratch.0.join("work").join(STATE_FILE), &good, 1), Err(inside.clone()));
        assert_eq!(bind_explorer(&scratch.0.join("work/deeper").join(STATE_FILE), &good, 1), Err(inside.clone()));
        // Real paths are compared: a work folder that is a link to the state's folder holds the state.
        let state = state_in(&scratch);
        if crate::testutil::link_dir(&scratch.0.join("cmd"), &scratch.0.join("work-link")) {
            let linked = Binding { work: scratch.0.join("work-link"), ..good.clone() };
            assert_eq!(bind_explorer(&state, &linked, 1), Err(inside.clone()));
        }
        let entry = CheckEntry { id: "c001".into(), script: scratch.0.join("s"), label_shot: None };
        assert_eq!(bind_checker(&scratch.0.join("state.json"), &good, 1, &[entry.clone()]), Err(named.to_string()));
        assert_eq!(bind_checker(&scratch.0.join("work").join(STATE_FILE), &good, 1, &[entry]), Err(inside));
        assert!(!present(&scratch.0.join("work").join(STATE_FILE)));
        // A work folder that does not exist yet is compared through its nearest existing parent, and is no fault.
        let later = Binding { work: scratch.0.join("work-later").join("inner"), ..good.clone() };
        bind_explorer(&state, &later, 1).unwrap();
    }

    #[test]
    fn a_bind_reads_the_runtime_file_and_pins_its_hash() {
        let scratch = Scratch::new("command-pin");
        let good = binding(&scratch);
        let state = state_in(&scratch);
        let absent = Binding { runtime: scratch.0.join("absent.json"), ..good.clone() };
        let refused = Err("the runtime file does not read".to_string());
        assert_eq!(bind_explorer(&state, &absent, 1), refused);
        let entry = CheckEntry { id: "c001".into(), script: scratch.0.join("s"), label_shot: None };
        assert_eq!(bind_checker(&state, &absent, 1, &[entry]), refused);
        fs::create_dir_all(scratch.0.join("folder.json")).unwrap();
        let folder = Binding { runtime: scratch.0.join("folder.json"), ..good.clone() };
        assert_eq!(bind_explorer(&state, &folder, 1), refused);
        assert!(!present(&state));
        bind_explorer(&state, &good, 1).unwrap();
        let value: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        assert_eq!(value["runtime_sha"], json!(sha256_hex(b"{}")));
    }

    #[test]
    fn prepare_work_writes_the_brief_and_the_explorers_folder_or_the_checkers_ids_all_new() {
        let scratch = Scratch::new("command-prepare");
        let explorer = scratch.0.join("deep").join("work-e");
        prepare_work(Role::Explorer, &explorer, &[]).unwrap();
        assert_eq!(fs::read_to_string(explorer.join("BRIEF.md")).unwrap(), brief(BriefRole::Explorer));
        assert!(real_folder(&explorer.join("scripts")));
        assert_eq!(fs::read_dir(explorer.join("scripts")).unwrap().count(), 0);
        assert!(!present(&explorer.join("ids.txt")));
        let checker = scratch.0.join("work-c");
        let ids = ["c001".to_string(), "c002".to_string()];
        prepare_work(Role::Checker, &checker, &ids).unwrap();
        assert_eq!(fs::read_to_string(checker.join("BRIEF.md")).unwrap(), brief(BriefRole::Checker));
        assert_eq!(fs::read_to_string(checker.join("ids.txt")).unwrap(), "c001\nc002\n");
        assert!(!present(&checker.join("scripts")));
        // Everything is written new: a second call is refused and changes nothing.
        for (role, work) in [(Role::Explorer, &explorer), (Role::Checker, &checker)] {
            let error = prepare_work(role, work, &ids).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        }
        assert_eq!(fs::read_to_string(checker.join("ids.txt")).unwrap(), "c001\nc002\n");
        let kept = scratch.0.join("work-k");
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("ids.txt"), b"mine").unwrap();
        assert!(prepare_work(Role::Checker, &kept, &ids).is_err());
        assert_eq!(fs::read_to_string(kept.join("ids.txt")).unwrap(), "mine");
    }

    #[test]
    fn check_bind_refuses_a_bad_binding_or_a_command_folder_in_the_work_folder_before_anything_is_written() {
        let scratch = Scratch::new("command-check-bind");
        let good = binding(&scratch);
        let dir = scratch.0.join("cmd-later");
        assert_eq!(check_bind(&dir, &good, 1, None), Ok(()), "a command folder that is not made yet is no fault");
        assert!(check_bind(&dir, &good, 0, None).is_err());
        let relative = Binding { work: PathBuf::from("work"), ..good.clone() };
        assert!(check_bind(&dir, &relative, 1, None).is_err());
        let absent = Binding { runtime: scratch.0.join("absent.json"), ..good.clone() };
        assert_eq!(check_bind(&dir, &absent, 1, None), Err("the runtime file does not read".to_string()));
        let inside = "the command folder must not be inside the work folder".to_string();
        assert_eq!(check_bind(&good.work, &good, 1, None), Err(inside.clone()));
        assert_eq!(check_bind(&good.work.join("deeper").join("cmd"), &good, 1, None), Err(inside));
        assert!(!present(&good.work) && !present(&dir), "nothing was made");
    }

    /// A runtime file whose root is `root`, written to `at`: made up, with two files named by a made-up hash.
    fn runtime_with_root(at: &Path, root: &Path) {
        let hash = "0123456789abcdef".repeat(4);
        let value = json!({
            "form": "lazymkv menu runtime v1", "root": root.to_string_lossy(), "launcher": "bin/l",
            "result": "exit-code", "launcher_options": [], "driver": "bin/d",
            "files": {"bin/l": hash, "bin/d": hash},
        });
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, serde_json::to_vec(&value).unwrap()).unwrap();
    }

    #[test]
    fn nothing_the_command_trusts_may_stand_in_the_work_folder_and_the_place_check_holds_both_ways() {
        let scratch = Scratch::new("command-trusted");
        let good = binding(&scratch);
        let state = state_in(&scratch);
        let entry = |script: PathBuf| CheckEntry { id: "c001".into(), script, label_shot: None };
        // The work folder inside the command folder.
        let in_cmd = Binding { work: scratch.0.join("cmd").join("work"), ..good.clone() };
        let refused = Err("the work folder is inside the command folder".to_string());
        assert_eq!(bind_explorer(&state, &in_cmd, 1), refused);
        assert_eq!(check_bind(&scratch.0.join("cmd"), &in_cmd, 1, None), refused);
        // The runtime file inside the work folder.
        fs::create_dir_all(scratch.0.join("work")).unwrap();
        fs::write(scratch.0.join("work").join("runtime.json"), b"{}").unwrap();
        let file_in = Binding { runtime: scratch.0.join("work").join("runtime.json"), ..good.clone() };
        let refused = Err("the runtime file is inside the work folder".to_string());
        assert_eq!(bind_explorer(&state, &file_in, 1), refused);
        assert_eq!(check_bind(&scratch.0.join("cmd"), &file_in, 1, None), refused);
        // The runtime's root inside the work folder, and equal to it.
        let refused = Err("the runtime root is inside the work folder".to_string());
        for root in [scratch.0.join("work").join("rt"), scratch.0.join("work")] {
            runtime_with_root(&scratch.0.join("runtime.json"), &root);
            assert_eq!(bind_explorer(&state, &good, 1), refused, "{root:?}");
            assert_eq!(check_bind(&scratch.0.join("cmd"), &good, 1, None), refused);
            assert_eq!(bind_checker(&state, &good, 1, &[entry(scratch.0.join("s"))]), refused);
        }
        // A root outside the work folder passes; the stored scripts are the map's.
        runtime_with_root(&scratch.0.join("runtime.json"), &scratch.0.join("rt"));
        let refused = Err("the map is inside the work folder".to_string());
        let script = scratch.0.join("work").join("map").join("s.txt");
        assert_eq!(bind_checker(&state, &good, 1, &[entry(script)]), refused);
        let map = scratch.0.join("work").join("map");
        assert_eq!(check_bind(&scratch.0.join("cmd"), &good, 1, Some(&map)), refused);
        assert_eq!(check_bind(&scratch.0.join("cmd"), &good, 1, Some(&scratch.0.join("work"))), refused);
        assert!(!present(&state), "nothing was written");
        // FW-7: with a runtime that parses, the disc must be a folder of the runtime for the early check to pass.
        fs::create_dir_all(scratch.0.join("rt").join("disc").join("d01")).unwrap();
        assert_eq!(check_bind(&scratch.0.join("cmd"), &good, 1, Some(&scratch.0.join("maps"))), Ok(()));
        bind_checker(&state, &good, 1, &[entry(scratch.0.join("maps").join("s.txt"))]).unwrap();
    }

    #[test]
    fn the_work_folder_inside_the_runtime_root_is_refused_by_check_bind_and_both_binds() {
        let scratch = Scratch::new("command-work-in-root");
        let root = scratch.0.join("rt");
        fs::create_dir_all(root.join("disc").join("d01")).unwrap();
        let good = binding(&scratch);
        runtime_with_root(&good.runtime, &root);
        let state = state_in(&scratch);
        let refused = Err("the work folder is inside the runtime root".to_string());
        let entry = CheckEntry { id: "c001".into(), script: scratch.0.join("maps").join("s.txt"), label_shot: None };
        // The work folder in the root's sessions, and in a disc tree. (A work folder equal to the root is refused
        // first as the root inside the work folder.)
        for work in [root.join("run").join("job"), root.join("disc").join("d01").join("work")] {
            let inside = Binding { work: work.clone(), ..good.clone() };
            assert_eq!(check_bind(&scratch.0.join("cmd"), &inside, 1, None), refused, "{work:?}");
            assert_eq!(bind_explorer(&state, &inside, 1), refused, "{work:?}");
            assert_eq!(bind_checker(&state, &inside, 1, &[entry.clone()]), refused, "{work:?}");
            assert!(!present(&state), "nothing was written");
        }
        // Real paths are compared: a work folder reached through a link into the root is inside it.
        if crate::testutil::link_dir(&root, &scratch.0.join("root-link")) {
            let linked = Binding { work: scratch.0.join("root-link").join("run").join("job"), ..good.clone() };
            assert_eq!(check_bind(&scratch.0.join("cmd"), &linked, 1, None), refused);
        }
        assert_eq!(check_bind(&scratch.0.join("cmd"), &good, 1, None), Ok(()));
    }

    #[test]
    fn check_bind_refuses_a_role_folder_that_exists_and_a_disc_that_is_not_a_folder_of_the_runtime() {
        let scratch = Scratch::new("command-bind-folders");
        let root = scratch.0.join("rt");
        let good = binding(&scratch);
        runtime_with_root(&good.runtime, &root);
        let dir = scratch.0.join("cmd");
        let disc = "the disc is not a folder of the runtime".to_string();
        // No `ROOT/disc` at all, then no tree of that name, then a file of that name.
        assert_eq!(check_bind(&dir, &good, 1, None), Err(disc.clone()));
        fs::create_dir_all(root.join("disc")).unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), Err(disc.clone()));
        fs::write(root.join("disc").join("d01"), b"x").unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), Err(disc.clone()));
        fs::remove_file(root.join("disc").join("d01")).unwrap();
        fs::create_dir(root.join("disc").join("d01")).unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), Ok(()));
        // The role's folder `ROOT/run/job/explorer-1`, as a folder or as a file; another role's folder is no fault.
        let exists = Err("the role's folder exists already".to_string());
        fs::create_dir_all(root.join("run").join("job").join("explorer-2")).unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), Ok(()));
        fs::write(root.join("run").join("job").join("explorer-1"), b"x").unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), exists);
        fs::remove_file(root.join("run").join("job").join("explorer-1")).unwrap();
        fs::create_dir(root.join("run").join("job").join("explorer-1")).unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), exists);
        assert!(!present(&dir) && !present(&good.work), "nothing was made");
    }

    #[test]
    fn a_program_inside_the_work_folder_is_refused() {
        let scratch = Scratch::new("command-bind-program");
        let good = binding(&scratch);
        let refused = Err("the program is inside the work folder".to_string());
        assert_eq!(check_program(&good, &good.work.join("lazymkv-menu")), refused);
        assert_eq!(check_program(&good, &good.work.join("deeper").join("anything")), refused);
        assert_eq!(check_program(&good, &scratch.0.join("prog").join("lazymkv-menu")), Ok(()));
        if crate::testutil::link_dir(&scratch.0.join("work"), &scratch.0.join("work-link")) {
            fs::create_dir_all(&good.work).unwrap();
            assert_eq!(check_program(&good, &scratch.0.join("work-link").join("lazymkv-menu")), refused);
        }
    }

    #[test]
    fn a_carriage_return_not_followed_by_a_line_feed_refuses_the_script() {
        let reason = |line: usize| {
            format!("line {line} of the script has a carriage return that is not followed by a line feed")
        };
        assert_eq!(script_refusal(b"key DOWN\r\nkey ENTER\r\n"), None, "CR LF line ends are allowed");
        assert_eq!(script_refusal(b"key DOWN\rshot ../x\n").unwrap(), reason(1));
        assert_eq!(script_refusal(b"key DOWN\nkey ENTER\r").unwrap(), reason(2), "a CR at the very end");
        assert_eq!(script_refusal(b"key DOWN\n\r\rkey ENTER\n").unwrap(), reason(2));
        assert_eq!(script_refusal(b"key DOWN # a\rnote\n").unwrap(), reason(1), "in a comment too");
    }

    #[test]
    fn a_state_that_gets_shorter_is_padded_so_a_write_cut_off_before_the_cut_still_reads() {
        let scratch = Scratch::new("command-save-pad");
        let mut long = State::new(Role::Explorer, &binding(&scratch), 3, BTreeMap::new(), sha256_hex(b"{}"));
        long.fault = Some("x".repeat(200));
        long.running = Some(json!({"session": "e001", "until": 1_000_000}));
        let mut short = long.clone();
        short.fault = None;
        short.running = None;
        let old = state_bytes(&long).len() as u64;
        let (written, len) = padded_state_bytes(&short, old);
        assert_eq!(written.len() as u64, old, "padded to the old length");
        assert_eq!(len, state_bytes(&short).len() as u64);
        assert!(written[len as usize..].iter().all(|byte| *byte == b' '));
        // "The write is done, the cut is not": what the file then holds reads as the new state.
        assert_eq!(State::from_value(&serde_json::from_slice(&written).unwrap()), Some(short.clone()));
        // A state as long or longer gets no padding.
        assert_eq!(padded_state_bytes(&long, 10), (state_bytes(&long), old));
        // Through `save` on a real file, the file ends as the new state's bytes exactly.
        let path = scratch.0.join(STATE_FILE);
        fs::write(&path, state_bytes(&long)).unwrap();
        let mut file = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        save(&mut file, &short).unwrap();
        drop(file);
        assert_eq!(fs::read(&path).unwrap(), state_bytes(&short));
    }

    #[test]
    fn a_write_that_fails_after_the_file_was_made_removes_it_and_a_failed_make_removes_nothing() {
        let scratch = Scratch::new("command-write-removing");
        let path = scratch.0.join("part.txt");
        // The write fails after the file exists (and wrote something): the file is gone, the error is the write's.
        let failed = write_new_removing(&path, |file| {
            file.write_all(b"half")?;
            Err(io::Error::from(io::ErrorKind::StorageFull))
        });
        assert_eq!(failed.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert!(!present(&path), "the partial file was removed");
        // The removal itself fails: the error carries the leftover words. Where a removed open file leaves its name at
        // once (Unix, and Windows with POSIX-style deletes) a folder stands where the file was; where the name stays
        // until the file is closed (Windows without them) no folder can be made, and the removal after the close
        // finds nothing. Either way the call's own removal fails.
        let gone = write_new_removing(&path, |_| {
            fs::remove_file(&path)?;
            let _ = fs::create_dir(&path);
            Err(io::Error::from(io::ErrorKind::StorageFull))
        });
        assert_eq!(gone.unwrap_err().to_string(), LEFTOVER);
        // A folder made there is removed by hand; nothing is left at the path.
        let _ = fs::remove_dir(&path);
        assert!(!present(&path));
        // A make that fails removes nothing: a file that is there stays as it was.
        fs::write(&path, b"mine").unwrap();
        let taken = write_new_removing(&path, |_| Ok(()));
        assert_eq!(taken.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"mine");
        // The same writer, given a free name, makes the file.
        fs::remove_file(&path).unwrap();
        write_new_removing(&path, |file| file.write_all(b"whole")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"whole");
    }

    #[test]
    fn prepare_work_refuses_a_taken_name_before_it_writes_anything() {
        let scratch = Scratch::new("command-work-taken");
        let work = scratch.0.join("work");
        fs::create_dir_all(work.join("scripts")).unwrap();
        let error = prepare_work(Role::Explorer, &work, &[]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert!(work_taken(Role::Explorer, &work) && !work_taken(Role::Checker, &work));
        assert!(!present(&work.join("BRIEF.md")), "the brief was not written");
        prepare_work(Role::Checker, &work, &["c001".to_string()]).unwrap();
        assert!(work_taken(Role::Checker, &work));
    }

    #[test]
    fn own_state_takes_the_real_path_of_a_plain_program_with_one_link() {
        let scratch = Scratch::new("command-own");
        fs::create_dir_all(scratch.0.join("cmd")).unwrap();
        let program = scratch.0.join("cmd").join("lazymkv-menu");
        fs::write(&program, b"program").unwrap();
        assert_eq!(own_state(&program), None, "no state beside it");
        let state = scratch.0.join("cmd").join(STATE_FILE);
        fs::write(&state, b"{}").unwrap();
        let real = fs::canonicalize(scratch.0.join("cmd")).unwrap().join(STATE_FILE);
        assert_eq!(own_state(&program), Some(real.clone()));
        assert_eq!(own_state(&scratch.0.join("cmd").join("absent")), None);
        #[cfg(unix)]
        {
            fs::create_dir_all(scratch.0.join("work")).unwrap();
            let link = scratch.0.join("work").join("lazymkv-menu");
            std::os::unix::fs::symlink(&program, &link).unwrap();
            fs::write(scratch.0.join("work").join(STATE_FILE), b"{}").unwrap();
            assert_eq!(own_state(&link), Some(real), "the link is resolved");
            fs::hard_link(&program, scratch.0.join("work").join("hard")).unwrap();
            assert_eq!(own_state(&program), None, "a second link binds nothing");
            assert_eq!(own_state(&scratch.0.join("work").join("hard")), None);
        }
    }

    #[test]
    fn close_state_closes_once_and_keeps_the_rest() {
        let scratch = Scratch::new("command-close");
        let state = state_in(&scratch);
        bind_explorer(&state, &binding(&scratch), 3).unwrap();
        close_state(&state).unwrap();
        let closed = fs::read(&state).unwrap();
        close_state(&state).unwrap();
        assert_eq!(fs::read(&state).unwrap(), closed);
        assert!(read_state(&state).unwrap().closed);
        assert!(close_state(&scratch.0.join("absent.json")).is_err());
        assert_eq!(state_beside(Path::new("/a/b/lazymkv-menu")), Some(PathBuf::from("/a/b").join(STATE_FILE)));
        assert_eq!(state_beside(Path::new("/")), None);
        assert!(read_state(&scratch.0.join("absent.json")).is_err());
    }

    /// A binding on a runtime file of the second form at `scratch/rel/menu-runtime`, with the launcher in
    /// `scratch/rel/bin`, the menu work folder `scratch/menu work` and Java's home `scratch/java`. Only the runtime
    /// file is made: the binds here look at the places and never start anything.
    fn binding_v2(scratch: &Scratch) -> Binding {
        let programs = scratch.0.join("rel").join("menu-runtime");
        fs::create_dir_all(&programs).unwrap();
        let value = json!({
            "form": RUNTIME_FORM_V2,
            "result": "last-line",
            "driver": "menu-drive.exe",
            "libbluray": "1.5.0",
            "files": {"menu-drive.exe": sha256_hex(b"")},
        });
        fs::write(programs.join("runtime.json"), serde_json::to_vec(&value).unwrap()).unwrap();
        let places = Places {
            launcher: scratch.0.join("rel").join("bin").join("launch"),
            work: scratch.0.join("menu work"),
            java_home: scratch.0.join("java"),
        };
        Binding { runtime: programs.join("runtime.json"), places: Some(places), ..binding(scratch) }
    }

    #[test]
    fn a_state_of_the_first_form_is_refused() {
        let scratch = Scratch::new("command-first-form");
        let state = state_in(&scratch);
        bind_explorer(&state, &binding(&scratch), 3).unwrap();
        let mut value: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        value["form"] = json!("lazymkv menu command state v1");
        let mut old = value.clone();
        for key in ["launcher", "java_home", "menu_work"] {
            old.as_object_mut().unwrap().remove(key);
        }
        // The first form as it was written, and its name on the second form's keys.
        for value in [old, value] {
            let bytes = serde_json::to_vec(&value).unwrap();
            fs::write(&state, &bytes).unwrap();
            for args in [["status"].as_slice(), &["play", "scripts/a.txt"], &["check", "c001"]] {
                let not_bound = (EXIT_REFUSED, String::new(), "lazymkv-menu: not bound to a job\n".to_string());
                assert_eq!(menu(&state, args), not_bound, "{args:?}");
            }
            let words = Err("the state file does not read as the form".to_string());
            assert_eq!(read_state(&state).map(|_| ()), words);
            assert_eq!(close_state(&state), words);
            assert_eq!(fs::read(&state).unwrap(), bytes, "nothing was written");
        }
    }

    #[test]
    fn a_states_places_are_all_there_or_none() {
        let scratch = Scratch::new("command-places-state");
        let state = state_in(&scratch);
        bind_explorer(&state, &binding_v2(&scratch), 3).unwrap();
        let good: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        for key in ["launcher", "java_home", "menu_work"] {
            for wrong in [Value::Null, json!("relative"), json!(1)] {
                let mut value = good.clone();
                value[key] = wrong.clone();
                fs::write(&state, serde_json::to_vec(&value).unwrap()).unwrap();
                assert_eq!(menu(&state, &["status"]).0, EXIT_REFUSED, "{key} {wrong}");
            }
        }
        fs::write(&state, serde_json::to_vec(&good).unwrap()).unwrap();
        assert_eq!(menu(&state, &["status"]).1, "sessions used 0 of 3\n");
    }

    #[test]
    fn a_bind_refuses_relative_places_and_a_second_form_without_them() {
        let scratch = Scratch::new("command-places-bind");
        let good = binding_v2(&scratch);
        let state = state_in(&scratch);
        let places = good.places.clone().unwrap();
        let relative = PathBuf::from("relative");
        for bad in [
            Places { launcher: relative.clone(), ..places.clone() },
            Places { work: relative.clone(), ..places.clone() },
            Places { java_home: relative.clone(), ..places.clone() },
        ] {
            let bad = Binding { places: Some(bad), ..good.clone() };
            let words = "the launcher, Java's folder and the menu work folder must be absolute paths";
            assert_eq!(bind_explorer(&state, &bad, 1), Err(words.to_string()));
        }
        let none = Binding { places: None, ..good.clone() };
        let words = Err("the runtime file needs a launcher, a work folder and Java's folder".to_string());
        assert_eq!(bind_explorer(&state, &none, 1), words);
        let entry = CheckEntry { id: "c001".into(), script: scratch.0.join("s"), label_shot: None };
        assert_eq!(bind_checker(&state, &none, 1, &[entry]), words);
        assert_eq!(check_bind(&scratch.0.join("cmd"), &none, 1, None), words);
        assert!(!present(&state), "nothing was written");
    }

    #[test]
    fn a_place_inside_the_agents_work_folder_is_refused_at_the_bind() {
        let scratch = Scratch::new("command-places-inside");
        let good = binding_v2(&scratch);
        let state = state_in(&scratch);
        let root = "the runtime root is inside the work folder";
        for (work, words) in [
            // The launcher alone.
            ("rel/bin", root),
            // The programs' folder, in which the runtime file always stands, so that file is named first.
            ("rel/menu-runtime", "the runtime file is inside the work folder"),
            // The menu work folder alone, then Java's home alone.
            ("menu work", root),
            ("java", root),
            // The other way round, for the two folders that hold what is trusted.
            ("rel/menu-runtime/inner", "the work folder is inside the runtime root"),
            ("menu work/inner", "the work folder is inside the runtime root"),
            // Java's home is trusted too.
            ("java/inner", "the work folder is inside the runtime root"),
        ] {
            let work = work.split('/').fold(scratch.0.clone(), |path, part| path.join(part));
            let inside = Binding { work, ..good.clone() };
            assert_eq!(bind_explorer(&state, &inside, 1), Err(words.to_string()), "{:?}", inside.work);
            assert_eq!(check_bind(&scratch.0.join("cmd"), &inside, 1, None), Err(words.to_string()));
        }
        assert!(!present(&state), "nothing was written");
        bind_explorer(&state, &good, 1).unwrap();
    }

    #[test]
    fn a_place_spelled_through_a_link_in_the_work_folder_is_refused_at_the_bind() {
        let scratch = Scratch::new("command-link-in-work");
        let good = binding_v2(&scratch);
        let state = state_in(&scratch);
        let bin = scratch.0.join("rel").join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&good.work).unwrap();
        let through = |launcher: PathBuf| {
            let places = Places { launcher, ..good.places.clone().unwrap() };
            Binding { places: Some(places), ..good.clone() }
        };
        // The agent's work folder holds the link, so the agent can point it elsewhere after the bind.
        if !crate::testutil::link_dir(&bin, &good.work.join("via")) {
            eprintln!("skipped: this system cannot make a link here");
            return;
        }
        let refused = Err("the runtime root is inside the work folder".to_string());
        let linked = through(good.work.join("via").join("launch"));
        assert_eq!(bind_explorer(&state, &linked, 1), refused);
        assert_eq!(check_bind(&scratch.0.join("cmd"), &linked, 1, None), refused);
        assert!(!present(&state), "nothing was written");
        // A link that stands outside the work folder and leads outside it stays a fine way to spell a place.
        assert!(crate::testutil::link_dir(&bin, &scratch.0.join("elsewhere")));
        bind_explorer(&state, &through(scratch.0.join("elsewhere").join("launch")), 1).unwrap();
    }

    #[test]
    fn a_place_spelled_through_a_dangling_link_is_refused_at_the_bind() {
        let scratch = Scratch::new("command-link-dangling");
        let good = binding_v2(&scratch);
        let state = state_in(&scratch);
        let later = good.work.join("later");
        fs::create_dir_all(&later).unwrap();
        let away = scratch.0.join("away");
        if !crate::testutil::link_dir(&later, &away) {
            eprintln!("skipped: this system cannot make a link here");
            return;
        }
        fs::remove_dir(&later).unwrap();
        // The link itself, and a path below it: where either ends is for the agent to choose.
        for launcher in [away.clone(), away.join("bin").join("launch")] {
            let places = Places { launcher, ..good.places.clone().unwrap() };
            let bound = Binding { places: Some(places), ..good.clone() };
            let refused = Err("the runtime root is inside the work folder".to_string());
            assert_eq!(bind_explorer(&state, &bound, 1), refused, "{:?}", bound.places);
        }
        assert!(!present(&state), "nothing was written");
    }

    #[test]
    fn a_place_spelled_through_the_work_folder_itself_is_fine_and_one_through_a_folder_in_it_is_not() {
        let scratch = Scratch::new("command-through-work");
        let good = binding_v2(&scratch);
        let state = state_in(&scratch);
        fs::create_dir_all(good.work.join("inner")).unwrap();
        fs::create_dir_all(scratch.0.join("rel").join("bin")).unwrap();
        let through = |parts: &str| {
            let launcher = parts.split('/').fold(good.work.clone(), |path, part| path.join(part));
            Binding { places: Some(Places { launcher, ..good.places.clone().unwrap() }), ..good.clone() }
        };
        let refused = Err("the runtime root is inside the work folder".to_string());
        assert_eq!(bind_explorer(&state, &through("inner/../../rel/bin/launch"), 1), refused);
        // The work folder itself.
        let itself = Places { launcher: good.work.clone(), ..good.places.clone().unwrap() };
        assert_eq!(bind_explorer(&state, &Binding { places: Some(itself), ..good.clone() }, 1), refused);
        assert!(!present(&state), "nothing was written");
        // The agent can swap what is in its work folder, not the folder itself.
        assert_eq!(bind_explorer(&state, &through("../rel/bin/launch"), 1), Ok(()));
    }

    #[test]
    fn check_bind_refuses_a_role_folder_and_a_disc_of_the_second_forms_menu_work_folder() {
        let scratch = Scratch::new("command-places-folders");
        let good = binding_v2(&scratch);
        let dir = scratch.0.join("cmd");
        let menu_work = good.places.clone().unwrap().work;
        let disc = Err("the disc is not a folder of the runtime".to_string());
        assert_eq!(check_bind(&dir, &good, 1, None), disc);
        fs::create_dir_all(menu_work.join("disc")).unwrap();
        fs::write(menu_work.join("disc").join("d01"), b"x").unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), disc);
        fs::remove_file(menu_work.join("disc").join("d01")).unwrap();
        fs::create_dir(menu_work.join("disc").join("d01")).unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), Ok(()));
        fs::create_dir_all(menu_work.join("run").join("job").join("explorer-1")).unwrap();
        assert_eq!(check_bind(&dir, &good, 1, None), Err("the role's folder exists already".to_string()));
        assert!(!present(&dir) && !present(&good.work), "nothing was made");
    }
}
