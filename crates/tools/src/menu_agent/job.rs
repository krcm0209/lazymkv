//! The runner's one job (the engine step, Task 6): on Windows the engine runs with raised rights and does not start a
//! user's agent program itself, so it starts the runner, `lazymkv-menu-run`, with the user's ordinary rights (SC-1,
//! SC-2), and hands it a plan file. `run_job` does the whole job in its stages: it refuses raised rights (`rights`),
//! takes the work folder HOME's lock and makes the job's own folder `HOME/<job>` with the runner's mark (`plan`), reads
//! and checks the runtime (and, for one of the second form, makes its work folder), refuses a root or a job folder
//! inside HOME or HOME inside the root, and removes what earlier jobs left (`runtime`), has the launcher of a runtime
//! of the second form make its container profile (`set-up`), makes the disc tree from the job's kept files (`tree`),
//! plays one first session to see that the runtime plays at all (`first-session`, SC-13), runs the disc (`run_disc`'s
//! stages) and removes the tree again (`clean-up`). It writes `end.json` last whenever `HOME/<job>` could be made. It
//! only reads in the job folder (on Windows it has no right to write there). No line and no record holds a path, a
//! label or anything an agent wrote: they hold stage words, counts and fixed sentences, or a sentence of the parts it
//! calls.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lazymkv_core::ipc::OutputStream;
use lazymkv_core::lookup::stale::civil_date;
use lazymkv_core::settings::Settings;
use lazymkv_platform::{native_guard, process_is_raised, process_session, read_plain, write_atomic, Host};
use serde_json::{json, Map, Value};

use super::command::AgentCommands;
use super::run::{is_date, run_disc, RunLimits, RunPlan, STAGES};
use crate::menu_run::rebuild::KEPT_DIR;
use crate::menu_run::places::real_path;
use crate::menu_run::replay::refusal_words;
use crate::menu_run::runtime::{check_files, read_runtime_file, Layout, Places, Runtime};
use crate::menu_run::session::{run_session, take_lock as take_session_lock, Pictures, SessionRequest, Waits};
use crate::menu_run::setup::{ask_setup, SetupEnd};
use crate::menu_run::tree::{listing_sig, make_tree, PART_SUFFIX};
use crate::menu_run::{plain_name, Profile, DISCS_DIR, SESSIONS_DIR};
use crate::record::{CancelToken, Limits, ToolCtx};

/// The `form` of the plan file.
pub const JOB_FORM: &str = "lazymkv menu agent job v2";
/// The plan file in the job folder, written by the engine.
pub const PLAN_FILE: &str = "menu-agent-plan.json";
/// The stop file in the job folder, written by the engine to end a run.
pub const STOP_FILE: &str = "menu-agent.stop";
/// The `form` of the end record.
pub const END_FORM: &str = "lazymkv menu agent job end v1";
/// The end record in `HOME/<job>`, written last by the runner.
pub const END_FILE: &str = "end.json";
/// The lock file in HOME, held for the whole of a job.
pub const LOCK_FILE: &str = "run.lock";
/// The runner's mark in `HOME/<job>`, written first when the runner makes the folder; `prune` handles only a folder
/// that holds it.
pub const MARK_FILE: &str = "runner.json";
/// The `form` of the mark.
pub const MARK_FORM: &str = "lazymkv menu agent job folder v1";
/// The seconds of the first session (SC-13).
pub const FIRST_SESSION_SECONDS: u32 = 60;
/// The script of the first session (SC-13).
pub const FIRST_SESSION_SCRIPT: &[u8] = b"wait 3000\nstate\n";
/// The stages a job can end in before or after the run's own (`run::STAGES`).
pub const JOB_STAGES: [&str; 7] = ["rights", "plan", "runtime", "set-up", "tree", "first-session", "clean-up"];

/// The run folder in `HOME/<job>`.
const RUN_DIR: &str = "run";
/// What is appended to the job's ID for the first session's job folder below `ROOT/run` (SC-13).
const FIRST_SUFFIX: &str = ".first";
/// The first session's name in its job folder.
const FIRST_SESSION: &str = "s1";
/// The most bytes of a plan file that are read: 1 MiB.
const PLAN_MAX_BYTES: u64 = 1024 * 1024;
/// The most variables handed to the agent.
const ENV_MAX: usize = 32;
/// The names, ASCII letters in capitals, that are never handed to the agent by name.
const ENV_RESERVED: [&str; 2] = ["PATH", "NODEFAULTCURRENTDIRECTORYINEXEPATH"];
/// The start of the names of lazymkv's own variables, ASCII letters in capitals.
const ENV_OWN_PREFIX: &str = "LAZYMKV_";
/// The seconds of a day.
const DAY_SECONDS: u64 = 86_400;

/// The keys of a plan file.
const PLAN_KEYS: [&str; 17] = [
    "form",
    "job",
    "job_dir",
    "home",
    "runtime",
    "disc_id_sha1",
    "date",
    "commands",
    "env",
    "menu",
    "worker",
    "keep_days",
    "profile",
    "launcher",
    "java_home",
    "java_version",
    "menu_work",
];
/// The keys of an end record.
const END_KEYS: [&str; 5] = ["form", "ok", "stage", "reason", "seconds"];

/// The runner was started with raised rights (SC-1).
const RAISED: &str = "the runner has raised rights";
/// The job's ID is not a plain name, or its first session's folder would not be.
const NAME_REFUSED: &str = "the job's name is refused";
/// Another runner holds HOME's lock.
const ANOTHER_RUN: &str = "another agent run is going";
/// `HOME/<job>` exists already.
const JOB_EXISTS: &str = "a folder of this job exists already";
/// HOME, its lock file or `HOME/<job>` cannot be made.
const WORK_UNMADE: &str = "the work folder cannot be made";
/// HOME lies inside the runtime's root.
const HOME_INSIDE_ROOT: &str = "the work folder lies inside the runtime's root";
/// The runtime's root is HOME or lies inside it.
const ROOT_INSIDE_HOME: &str = "the runtime's root lies inside the work folder";
/// The job folder is HOME or lies inside it.
const JOB_INSIDE_HOME: &str = "the job folder lies inside the work folder";
/// The most bytes of a mark that are read.
const MARK_MAX_BYTES: u64 = 4 * 1024;
/// A file of the runtime differs from its hash.
const RUNTIME_CHANGED: &str = "the runtime's files changed";
/// The menu work folder of a runtime of the second form is not there and cannot be made, or is no folder.
const MENU_WORK_UNMADE: &str = "the menu work folder cannot be made";
/// A runtime file of the second form, and a plan without the places it needs.
const PLAN_UNFIT: &str = "the job plan does not fit the runtime file";
/// The launcher answered that it was busy at every try of the set-up.
const LAUNCHER_BUSY: &str = "the launcher was busy";
/// The launcher's answer to the set-up is none it gives.
const LAUNCHER_SILENT: &str = "the launcher gave no answer";
/// The first session did not run, or left a process (SC-13).
const NO_FIRST_SESSION: &str = "the menu runtime did not play a first session";
/// The reason of the end record `prune` writes for a job that has none.
const CUT_SHORT: &str = "the run was cut short";
/// A plan file that cannot be read.
const PLAN_UNREAD: &str = "the job plan cannot be read";
/// A plan file that is not JSON, lacks a key, has another or holds a value of the wrong kind.
const PLAN_NOT_FORM: &str = "the job plan is not of its form";
/// A plan file of another form.
const PLAN_OTHER_FORM: &str = "the job plan is of another form";
/// A plan whose paths are not full paths, whose command fails its check, whose date is not a date, whose menu tool
/// or worker is not a file or whose places are not all there (checked whole before anything is made).
const PLAN_REFUSED: &str = "the job plan is refused";
/// An end record that is not JSON, lacks a key, has another, holds a value of the wrong kind or an unknown stage.
const END_NOT_FORM: &str = "the end record is not of its form";
/// An end record of another form.
const END_OTHER_FORM: &str = "the end record is of another form";

/// The refusals that end a job before `HOME/<job>` is this run's own, so that no end record is written: each with the
/// program's exit code, its stage and its fixed sentence. The code 15 stands for every plan file that does not read
/// or is not of its form (`the job plan is not of its form` and `the job plan is of another form` included); its
/// sentence here is the first. The program gives 0 when the end record was written and 2 for any other ending
/// without one.
pub const REFUSALS: [(u8, &str, &str); 7] = [
    (10, "rights", RAISED),
    (11, "plan", NAME_REFUSED),
    (12, "plan", WORK_UNMADE),
    (13, "plan", ANOTHER_RUN),
    (14, "plan", JOB_EXISTS),
    (15, "plan", PLAN_UNREAD),
    (16, "plan", PLAN_REFUSED),
];

/// The stage and the fixed sentence of the refusal whose exit code is `code` (`REFUSALS`), or None for any other code.
pub fn refusal_of(code: i32) -> Option<(&'static str, &'static str)> {
    REFUSALS.iter().find(|(own, _, _)| i32::from(*own) == code).map(|&(_, stage, sentence)| (stage, sentence))
}

/// The exit code of a refusal at `stage` with the sentence `reason` (`REFUSALS`), or None.
fn refusal_code(stage: &str, reason: &str) -> Option<u8> {
    REFUSALS.iter().find(|(_, own, sentence)| *own == stage && *sentence == reason).map(|&(code, _, _)| code)
}

/// One job of the runner, as the engine writes it in the plan file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobPlan {
    /// The job's ID: the slug, the disc tree's name and the run's job name.
    pub job: String,
    /// The job folder, which holds `files.json`, `nav`, `menu-files`, the plan file and the stop file.
    pub job_dir: PathBuf,
    /// HOME, the runner's work folder, a full path.
    pub home: PathBuf,
    /// The runtime file.
    pub runtime: PathBuf,
    /// The disc's ID hash for the map.
    pub disc_id_sha1: String,
    /// `YYYY-MM-DD`, into the map's `made`.
    pub date: String,
    /// The user's agent command of each role.
    pub commands: AgentCommands,
    /// The names of the variables handed to the agent; their values are this process's own.
    pub env: Vec<String>,
    /// The program bound as `lazymkv-menu`.
    pub menu: PathBuf,
    /// The text recognition worker, `lazymkv-ocr`.
    pub worker: PathBuf,
    /// The days a finished job's folder in HOME is kept.
    pub keep_days: u32,
    /// The player's profile of every session and of the map.
    pub profile: Profile,
    /// The launcher's full path, for a runtime file of the second form; it, `java_home` and `menu_work` are all there
    /// or all `None`.
    pub launcher: Option<String>,
    /// Java's home, a full path.
    pub java_home: Option<String>,
    /// The version of the Java in `java_home`; `None` without the places.
    pub java_version: Option<String>,
    /// The work folder of a runtime of the second form, a full path; the runner makes it.
    pub menu_work: Option<String>,
}

/// The object of `value` when it is of `form` and holds exactly `keys`: else `not_form`, or `other_form` for an object
/// whose `form` is another text.
fn keyed<'v>(
    value: &'v Value,
    keys: &[&str],
    form: &str,
    not_form: &str,
    other_form: &str,
) -> Result<&'v Map<String, Value>, String> {
    let object = value.as_object().ok_or(not_form)?;
    match object.get("form").and_then(Value::as_str) {
        Some(text) if text == form => {}
        Some(_) => return Err(other_form.to_string()),
        None => return Err(not_form.to_string()),
    }
    if object.len() != keys.len() || keys.iter().any(|key| !object.contains_key(*key)) {
        return Err(not_form.to_string());
    }
    Ok(object)
}

/// The text of a path for a file another program reads.
fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

impl JobPlan {
    /// The plan a plan file holds: one object with `form` (`JOB_FORM`) and one key for each field, `commands` as
    /// `AgentCommands::from_json` reads it and `profile` as `Profile::from_value` does. Err is a fixed sentence.
    pub fn from_json(bytes: &[u8]) -> Result<JobPlan, String> {
        let value: Value = serde_json::from_slice(bytes).map_err(|_| PLAN_NOT_FORM.to_string())?;
        let object = keyed(&value, &PLAN_KEYS, JOB_FORM, PLAN_NOT_FORM, PLAN_OTHER_FORM)?;
        let text = |key: &str| object[key].as_str().map(str::to_string).ok_or_else(|| PLAN_NOT_FORM.to_string());
        let path = |key: &str| text(key).map(PathBuf::from);
        let optional = |key: &str| if object[key].is_null() { Ok(None) } else { text(key).map(Some) };
        let env = object["env"]
            .as_array()
            .and_then(|names| names.iter().map(|name| name.as_str().map(str::to_string)).collect::<Option<Vec<_>>>())
            .ok_or_else(|| PLAN_NOT_FORM.to_string())?;
        let keep_days = object["keep_days"].as_u64().and_then(|days| u32::try_from(days).ok());
        Ok(JobPlan {
            job: text("job")?,
            job_dir: path("job_dir")?,
            home: path("home")?,
            runtime: path("runtime")?,
            disc_id_sha1: text("disc_id_sha1")?,
            date: text("date")?,
            commands: AgentCommands::from_json(object["commands"].to_string().as_bytes())?,
            env,
            menu: path("menu")?,
            worker: path("worker")?,
            keep_days: keep_days.ok_or_else(|| PLAN_NOT_FORM.to_string())?,
            profile: Profile::from_value(&object["profile"])?,
            launcher: optional("launcher")?,
            java_home: optional("java_home")?,
            java_version: optional("java_version")?,
            menu_work: optional("menu_work")?,
        })
    }

    /// The plan file's bytes; `commands` is an object with `explorer` and the roles that have their own command.
    pub fn to_json(&self) -> Vec<u8> {
        let mut commands = Map::new();
        commands.insert("explorer".to_string(), json!(self.commands.explorer));
        if let Some(checker) = &self.commands.checker {
            commands.insert("checker".to_string(), json!(checker));
        }
        if let Some(reader) = &self.commands.reader {
            commands.insert("reader".to_string(), json!(reader));
        }
        let value = json!({
            "form": JOB_FORM,
            "job": self.job,
            "job_dir": path_text(&self.job_dir),
            "home": path_text(&self.home),
            "runtime": path_text(&self.runtime),
            "disc_id_sha1": self.disc_id_sha1,
            "date": self.date,
            "commands": commands,
            "env": self.env,
            "menu": path_text(&self.menu),
            "worker": path_text(&self.worker),
            "keep_days": self.keep_days,
            "profile": self.profile.to_value(),
            "launcher": self.launcher,
            "java_home": self.java_home,
            "java_version": self.java_version,
            "menu_work": self.menu_work,
        });
        serde_json::to_vec_pretty(&value).expect("a JSON value is always written")
    }
}

/// How a job ended: `ok`, the stage it ended at (one of `JOB_STAGES` or `run::STAGES`), the reason in fixed words and
/// the whole seconds the job took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobEnd {
    /// True when the run ended well.
    pub ok: bool,
    /// The stage the job ended at.
    pub stage: String,
    /// Why, in fixed words.
    pub reason: String,
    /// The whole seconds from the start of `run_job` to its end.
    pub seconds: u64,
}

impl JobEnd {
    /// The end an end record holds: one object with `form` (`END_FORM`), `ok`, `stage` (a known stage), `reason` and
    /// `seconds`. Err is a fixed sentence.
    pub fn from_json(bytes: &[u8]) -> Result<JobEnd, String> {
        let value: Value = serde_json::from_slice(bytes).map_err(|_| END_NOT_FORM.to_string())?;
        let object = keyed(&value, &END_KEYS, END_FORM, END_NOT_FORM, END_OTHER_FORM)?;
        let stage = object["stage"].as_str().filter(|stage| JOB_STAGES.contains(stage) || STAGES.contains(stage));
        match (object["ok"].as_bool(), stage, object["reason"].as_str(), object["seconds"].as_u64()) {
            (Some(ok), Some(stage), Some(reason), Some(seconds)) => {
                Ok(JobEnd { ok, stage: stage.to_string(), reason: reason.to_string(), seconds })
            }
            _ => Err(END_NOT_FORM.to_string()),
        }
    }

    /// The end record's bytes.
    pub fn to_json(&self) -> Vec<u8> {
        let value = json!({
            "form": END_FORM,
            "ok": self.ok,
            "stage": self.stage,
            "reason": self.reason,
            "seconds": self.seconds,
        });
        serde_json::to_vec_pretty(&value).expect("a JSON value is always written")
    }
}

/// The job's own folder, `HOME/<job>`.
pub fn job_home(home: &Path, job: &str) -> PathBuf {
    home.join(job)
}

/// The job's run folder, `HOME/<job>/run`.
pub fn run_folder(home: &Path, job: &str) -> PathBuf {
    job_home(home, job).join(RUN_DIR)
}

/// The plan in the plan file at `path`, read as a plain file of at most 1 MiB. Err is a fixed sentence.
pub fn read_plan(path: &Path) -> Result<JobPlan, String> {
    let bytes = read_plain(path, PLAN_MAX_BYTES).map_err(|_| PLAN_UNREAD.to_string())?;
    JobPlan::from_json(&bytes)
}

/// The names of `names` that are allowed (question 2) and set, with their values, and the names left out, each in
/// the order given. A name is left out when it is empty, holds `=` or NUL, starts with `LAZYMKV_`, is `PATH` or
/// `NoDefaultCurrentDirectoryInExePath`, repeats an earlier name (ASCII case ignored in all four) or is not set; at
/// most 32 names are taken, the rest left out. `get` is asked only for an allowed name.
pub fn named_env(names: &[String], get: &dyn Fn(&str) -> Option<String>) -> (Vec<(String, String)>, Vec<String>) {
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut left = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for name in names {
        let folded = name.to_ascii_uppercase();
        let allowed = !name.is_empty()
            && !name.contains(['=', '\0'])
            && !folded.starts_with(ENV_OWN_PREFIX)
            && !ENV_RESERVED.contains(&folded.as_str())
            && !seen.contains(&folded);
        seen.push(folded);
        match (allowed && pairs.len() < ENV_MAX).then(|| get(name)).flatten() {
            Some(value) => pairs.push((name.clone(), value)),
            None => left.push(name.clone()),
        }
    }
    (pairs, left)
}

/// True when `path` is a folder and not a link.
fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// The mark's bytes for the job `job`.
fn mark(job: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({"form": MARK_FORM, "job": job})).expect("a JSON value is always written")
}

/// True when `folder` holds the runner's mark, a plain file (not a link) of `MARK_FORM` that names the job `name`.
fn marked(folder: &Path, name: &str) -> bool {
    let path = folder.join(MARK_FILE);
    if !fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
        return false;
    }
    let value = read_plain(&path, MARK_MAX_BYTES).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    value.is_some_and(|value| value["form"] == MARK_FORM && value["job"] == name)
}

/// The modification time of `meta` in seconds since 1970, when it has one.
fn modified_unix(meta: &fs::Metadata) -> Option<u64> {
    meta.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|since| since.as_secs())
}

/// The newest modification time of the files below `folder`, links not followed (a link counts with its own time),
/// or the folder's own when it holds no file.
fn newest_unix(folder: &Path) -> Option<u64> {
    let mut newest = None;
    newest_below(folder, &mut newest);
    newest.or_else(|| modified_unix(&fs::symlink_metadata(folder).ok()?))
}

fn newest_below(folder: &Path, newest: &mut Option<u64>) {
    let Ok(entries) = fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
        if meta.is_dir() {
            newest_below(&entry.path(), newest);
        } else if let Some(time) = modified_unix(&meta) {
            *newest = Some(newest.map_or(time, |before| before.max(time)));
        }
    }
}

/// Removes the real folder at `path`: true when nothing is left there. A link or a file is left alone (false).
fn remove_real_folder(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Err(error) => error.kind() == io::ErrorKind::NotFound,
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path).is_ok(),
        Ok(_) => false,
    }
}

/// Removes what the job `name` left under the runtime's root `root`: its disc tree, the part folder of a tree whose
/// making was cut short, its sessions and its first session. True when none of them is left.
fn remove_leftovers(root: &Path, name: &str) -> bool {
    let sessions = root.join(SESSIONS_DIR);
    let discs = root.join(DISCS_DIR);
    let mut paths = vec![discs.join(name), discs.join(format!("{name}{PART_SUFFIX}")), sessions.join(name)];
    let first = format!("{name}{FIRST_SUFFIX}");
    if plain_name(&first) {
        paths.push(sessions.join(first));
    }
    paths.iter().map(|path| remove_real_folder(path)).fold(true, |all, gone| all && gone)
}

/// Removes the copies of sessions whose folder could not be rebuilt, `WORK/kept`, whole. Only a runtime of the second
/// form has them; in the first form's root nothing is touched. A link of that name is left alone. The session lock is
/// held meanwhile, since a session of another HOME on the same work folder may be making its copy there; without the
/// lock the copies stay for the next job. They stay too when `WORK/run` is something else than a real folder, since the
/// lock would then be made through it.
fn remove_kept(rt: &Runtime) {
    let kept = rt.work.join(KEPT_DIR);
    if rt.layout != Layout::V2 || !real_folder(&kept) {
        return;
    }
    let sessions = rt.work.join(SESSIONS_DIR);
    if fs::symlink_metadata(&sessions).is_ok() && !real_folder(&sessions) {
        return;
    }
    if let Ok(_lock) = take_session_lock(&sessions) {
        remove_real_folder(&kept);
    }
}

/// Removes what an earlier job of this HOME left under the runtime's root, and each HOME/<job> whose newest file is
/// older than `keep_days` days. The caller must hold HOME's lock: this function takes none. Never follows a link;
/// never touches a name that is not a folder of HOME.
///
/// Only a folder the runner made is handled: a real folder of HOME whose name is a plain name and that holds the
/// runner's mark, a plain file naming that job; every other entry of HOME is left alone, whatever its age. Such a
/// folder that holds no end record is a job that was cut short: its disc tree, sessions and first session under
/// `root` are removed, and once none is left it gets an end record (stage `clean-up`, `the run was cut short`), so
/// that the next prune does not try again. A folder whose newest file is
/// older than `keep_days` days at `now_unix` is removed whole, a cut-short one only once its leftovers are gone.
/// `on_line` gets one `JOB pruned ...` line of counts when anything was done.
pub fn prune(home: &Path, root: &Path, keep_days: u32, now_unix: u64, on_line: &mut dyn FnMut(&str)) {
    prune_but(home, root, keep_days, now_unix, None, on_line);
}

/// `prune`, leaving alone the folder of the job `running`, when given.
fn prune_but(
    home: &Path,
    root: &Path,
    keep_days: u32,
    now_unix: u64,
    running: Option<&str>,
    on_line: &mut dyn FnMut(&str),
) {
    let Ok(entries) = fs::read_dir(home) else { return };
    let (mut cut_short, mut old_removed) = (0u32, 0u32);
    let keep = u64::from(keep_days).saturating_mul(DAY_SECONDS);
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        let folder = entry.path();
        if Some(name.as_str()) == running || !plain_name(&name) || !real_folder(&folder) || !marked(&folder, &name) {
            continue;
        }
        let old = newest_unix(&folder).is_some_and(|newest| now_unix.saturating_sub(newest) > keep);
        let mut leftovers = false;
        if fs::symlink_metadata(folder.join(END_FILE)).is_err() {
            cut_short += 1;
            leftovers = !remove_leftovers(root, &name);
            if !leftovers && !old {
                let reason = CUT_SHORT.to_string();
                let end = JobEnd { ok: false, stage: "clean-up".to_string(), reason, seconds: 0 };
                let _ = write_atomic(&folder.join(END_FILE), &end.to_json());
            }
        }
        if old && !leftovers && fs::remove_dir_all(&folder).is_ok() {
            old_removed += 1;
        }
    }
    if cut_short + old_removed > 0 {
        on_line(&format!("JOB pruned cut-short={cut_short} old={old_removed}"));
    }
}

/// True when `inner` is `outer` or lies inside it, both as the system resolves them; false when either cannot be.
fn inside(inner: &Path, outer: &Path) -> bool {
    match (fs::canonicalize(inner), fs::canonicalize(outer)) {
        (Ok(inner), Ok(outer)) => inner.starts_with(outer),
        _ => false,
    }
}

/// HOME's lock file, opened and locked without waiting; held until it is dropped.
fn take_lock(home: &Path) -> Result<File, &'static str> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.join(LOCK_FILE))
        .map_err(|_| WORK_UNMADE)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(ANOTHER_RUN),
        Err(TryLockError::Error(_)) => Err(WORK_UNMADE),
    }
}

/// The first part of `plan` that is refused before anything is made, as a fixed word (the plan's key) or the fixed
/// sentence of `AgentCommands::check`: `home`, `job_dir` or `runtime` not a full path, the command, `date` not a
/// date, `menu` or `worker` not an existing regular file, the places (`places_refusal`). None when the plan passes.
fn plan_refusal(plan: &JobPlan) -> Option<String> {
    let paths = [("home", &plan.home), ("job_dir", &plan.job_dir), ("runtime", &plan.runtime)];
    if let Some((word, _)) = paths.iter().find(|(_, path)| !path.is_absolute()) {
        return Some(word.to_string());
    }
    if let Err(sentence) = plan.commands.check() {
        return Some(sentence);
    }
    if !is_date(&plan.date) {
        return Some("date".to_string());
    }
    let files = [("menu", &plan.menu), ("worker", &plan.worker)];
    let missing = files.iter().find(|(_, path)| !fs::metadata(path).is_ok_and(|meta| meta.is_file()));
    missing.map(|(word, _)| *word).or_else(|| places_refusal(plan)).map(str::to_string)
}

/// The key of the plan's places that is refused: with any of `launcher`, `java_home` and `menu_work`, the first of the
/// three that is missing, then the first that is not a full path; without them, `java_version` when it is there.
fn places_refusal(plan: &JobPlan) -> Option<&'static str> {
    let places = [("launcher", &plan.launcher), ("java_home", &plan.java_home), ("menu_work", &plan.menu_work)];
    if places.iter().all(|(_, place)| place.is_none()) {
        return plan.java_version.as_ref().map(|_| "java_version");
    }
    let missing = places.iter().find(|(_, place)| place.is_none());
    let relative = |place: &Option<String>| place.as_ref().is_some_and(|path| !Path::new(path).is_absolute());
    missing.or_else(|| places.iter().find(|(_, place)| relative(place))).map(|(word, _)| *word)
}

/// How the stages after `plan` ended: `ok`, the stage and the reason.
type Outcome = (bool, &'static str, String);

fn failed(stage: &'static str, reason: &str) -> Outcome {
    (false, stage, reason.to_string())
}

/// One job's whole work (see the module's comment). Writes END_FILE whenever HOME/<job> could be made.
pub fn run_job(
    ctx: &ToolCtx,
    plan: &JobPlan,
    raised: bool,
    get_env: &dyn Fn(&str) -> Option<String>,
    now_unix: u64,
    on_line: &mut dyn FnMut(&str),
) -> JobEnd {
    run_job_recorded(ctx, plan, raised, get_env, now_unix, on_line).0
}

/// `run_job`, and whether the end record was written.
fn run_job_recorded(
    ctx: &ToolCtx,
    plan: &JobPlan,
    raised: bool,
    get_env: &dyn Fn(&str) -> Option<String>,
    now_unix: u64,
    on_line: &mut dyn FnMut(&str),
) -> (JobEnd, bool) {
    let start = Instant::now();
    let ended = |ok: bool, stage: &str, reason: &str| JobEnd {
        ok,
        stage: stage.to_string(),
        reason: reason.to_string(),
        seconds: start.elapsed().as_secs(),
    };
    if raised {
        return (ended(false, "rights", RAISED), false);
    }
    let first = format!("{}{FIRST_SUFFIX}", plan.job);
    if !plain_name(&plan.job) || !plain_name(&first) {
        return (ended(false, "plan", NAME_REFUSED), false);
    }
    if let Some(which) = plan_refusal(plan) {
        on_line(&format!("JOB plan refused: {which}"));
        return (ended(false, "plan", PLAN_REFUSED), false);
    }
    if fs::create_dir_all(&plan.home).is_err() {
        return (ended(false, "plan", WORK_UNMADE), false);
    }
    // Held until this function returns, after the end record is written.
    let _lock = match take_lock(&plan.home) {
        Ok(lock) => lock,
        Err(reason) => return (ended(false, "plan", reason), false),
    };
    let own = job_home(&plan.home, &plan.job);
    match fs::create_dir(&own) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return (ended(false, "plan", JOB_EXISTS), false);
        }
        Err(_) => return (ended(false, "plan", WORK_UNMADE), false),
    }
    // The mark comes first in the folder, so that only a folder the runner made is ever pruned.
    if write_atomic(&own.join(MARK_FILE), &mark(&plan.job)).is_err() {
        let _ = fs::remove_dir_all(&own);
        return (ended(false, "plan", WORK_UNMADE), false);
    }
    let (ok, stage, reason) = work(ctx, plan, &first, get_env, now_unix, on_line);
    let end = ended(ok, stage, &reason);
    let written = write_atomic(&own.join(END_FILE), &end.to_json()).is_ok();
    if !written {
        on_line("JOB the end record cannot be written");
    }
    (end, written)
}

/// The runtime the plan names. For a file of the second form the plan's places are needed, and its work folder is made
/// (its parent must be there) and made a real path; a file of the first form names its own places, and the plan's are
/// not looked at. Err is a fixed sentence.
fn job_runtime(plan: &JobPlan) -> Result<Runtime, String> {
    let file = read_runtime_file(&plan.runtime)?;
    if file.layout == Layout::V1 {
        return file.with(None);
    }
    let (Some(launcher), Some(java_home), Some(menu_work)) = (&plan.launcher, &plan.java_home, &plan.menu_work) else {
        return Err(PLAN_UNFIT.to_string());
    };
    let work = make_menu_work(Path::new(menu_work))?;
    file.with(Some(&Places { launcher: PathBuf::from(launcher), work, java_home: PathBuf::from(java_home) }))
}

/// Makes the one folder `path` when nothing is there, and gives its real path. A link or a file of that name is
/// refused.
fn make_menu_work(path: &Path) -> Result<PathBuf, &'static str> {
    match fs::create_dir(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && real_folder(path) => {}
        Err(_) => return Err(MENU_WORK_UNMADE),
    }
    real_path(path).map_err(|_| MENU_WORK_UNMADE)
}

/// The set-up of a runtime of the second form (MR3-R11). Err is the end record's reason.
fn set_up(ctx: &ToolCtx, rt: &Runtime) -> Result<(), String> {
    let cancel = || ctx.cancel.is_cancelled();
    match ask_setup(&rt.launcher, &rt.work, ctx.guard, &cancel, Waits::of(rt).busy_pause) {
        SetupEnd::Ok => Ok(()),
        SetupEnd::Busy => Err(LAUNCHER_BUSY.to_string()),
        SetupEnd::Failed { call, error } => {
            Err(format!("the container profile could not be made (call={call} error={error})"))
        }
        SetupEnd::NoAnswer => Err(LAUNCHER_SILENT.to_string()),
    }
}

/// The stages from `runtime` on. The disc tree, once made, is removed whatever the end; a tree that cannot be removed
/// adds a line and changes nothing of the end.
fn work(
    ctx: &ToolCtx,
    plan: &JobPlan,
    first: &str,
    get_env: &dyn Fn(&str) -> Option<String>,
    now_unix: u64,
    on_line: &mut dyn FnMut(&str),
) -> Outcome {
    let rt = match job_runtime(plan) {
        Ok(rt) => rt,
        Err(reason) => return (false, "runtime", reason),
    };
    // In the first form the two are the one root.
    let roots = [&rt.work, &rt.programs];
    if roots.iter().any(|root| inside(&plan.home, root)) {
        return failed("runtime", HOME_INSIDE_ROOT);
    }
    if roots.iter().any(|root| inside(root, &plan.home)) {
        return failed("runtime", ROOT_INSIDE_HOME);
    }
    if inside(&plan.job_dir, &plan.home) {
        return failed("runtime", JOB_INSIDE_HOME);
    }
    // Under the lock, with the root known: what earlier jobs of this HOME left.
    prune_but(&plan.home, &rt.work, plan.keep_days, now_unix, Some(&plan.job), on_line);
    remove_kept(&rt);
    if check_files(&rt).is_err() {
        return failed("runtime", RUNTIME_CHANGED);
    }
    if rt.layout == Layout::V2 {
        if let Err(reason) = set_up(ctx, &rt) {
            return (false, "set-up", reason);
        }
    }
    let tree = rt.work.join(DISCS_DIR).join(&plan.job);
    // The work folder of the second form is the runner's own, so the folder of its disc trees is made here. A failure
    // shows as the tree's own refusal.
    if rt.layout == Layout::V2 {
        let _ = fs::create_dir(rt.work.join(DISCS_DIR));
    }
    if let Err(reason) = make_tree(&plan.job_dir, &tree) {
        return (false, "tree", reason);
    }
    let outcome = with_tree(ctx, plan, &rt, first, get_env, on_line);
    if !remove_real_folder(&tree) {
        on_line("JOB the disc tree cannot be removed");
    }
    outcome
}

/// The stages with the disc tree in place: the listing signature, the first session and the run.
fn with_tree(
    ctx: &ToolCtx,
    plan: &JobPlan,
    rt: &Runtime,
    first: &str,
    get_env: &dyn Fn(&str) -> Option<String>,
    on_line: &mut dyn FnMut(&str),
) -> Outcome {
    let sig = match listing_sig(&plan.job_dir) {
        Ok(sig) => sig,
        Err(reason) => return (false, "tree", reason),
    };
    if let Err(reason) = first_session(ctx, plan, rt, first) {
        return (false, "first-session", reason);
    }
    let (env, left_out) = named_env(&plan.env, get_env);
    if !left_out.is_empty() {
        on_line(&format!("JOB variables-left-out={}", left_out.len()));
    }
    let run = run_folder(&plan.home, &plan.job);
    // The places the job's runtime was read with; a runtime of the first form has none.
    let places = rt.java_home.clone().map(|java_home| {
        Places { launcher: rt.launcher.clone(), work: rt.work.clone(), java_home }
    });
    let run_plan = RunPlan {
        run: &run,
        runtime: &plan.runtime,
        places: places.as_ref(),
        java_version: places.as_ref().and(plan.java_version.as_deref()),
        disc: &plan.job,
        job: &plan.job,
        slug: &plan.job,
        disc_id_sha1: Some(&plan.disc_id_sha1),
        listing_sig: Some(&sig),
        date: &plan.date,
        profile: plan.profile.clone(),
        commands: &plan.commands,
        program: &plan.menu,
        worker: &plan.worker,
        limits: RunLimits::default(),
        keep_sessions: false,
        env: &env,
    };
    let end = run_disc(ctx, &run_plan, on_line);
    (end.ok, end.stage, end.reason)
}

/// Plays the first session `<job>.first/s1` (SC-13): Ok when it ran and left no process. Its job folder below
/// `ROOT/run` is removed afterwards, whatever its end. Err is the end record's reason, which for a runtime of the
/// second form holds what the launcher's line says went wrong, or the refusal's words when the session was refused.
fn first_session(ctx: &ToolCtx, plan: &JobPlan, rt: &Runtime, first: &str) -> Result<(), String> {
    let session = format!("{first}/{FIRST_SESSION}");
    let req = SessionRequest {
        disc: &plan.job,
        session: &session,
        script: FIRST_SESSION_SCRIPT,
        profile: &plan.profile,
        maxsec: FIRST_SESSION_SECONDS,
        pictures: Pictures::Drop,
    };
    let cancel = || ctx.cancel.is_cancelled();
    let played = run_session(rt, ctx.guard, &cancel, &req);
    remove_real_folder(&rt.work.join(SESSIONS_DIR).join(first));
    if played.as_ref().is_ok_and(|end| end.ran && end.left == 0) {
        return Ok(());
    }
    if rt.layout == Layout::V1 {
        return Err(NO_FIRST_SESSION.to_string());
    }
    let detail = match played {
        Ok(end) => end.line.map_or_else(|| "no line".to_string(), |line| line.detail()),
        Err(refused) => refusal_words(refused),
    };
    Err(format!("{NO_FIRST_SESSION} ({detail})"))
}

/// A host with the system clock only: the run needs the time and nothing else of a host.
struct ClockHost;

impl Host for ClockHost {
    fn now_unix(&self) -> u64 {
        self.now_ms() / 1000
    }

    fn now_ms(&self) -> u64 {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        now.map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
    }

    fn local_date(&self) -> String {
        let (year, month, day) = civil_date(self.now_unix());
        format!("{year:04}-{month:02}-{day:02}")
    }

    fn local_time(&self, unix_ms: u64) -> String {
        lazymkv_platform::localtime::format_local_time(unix_ms, 0)
    }

    fn makemkv_app_key(&self) -> Option<String> {
        None
    }

    fn makemkv_debug_log(&self) -> Option<PathBuf> {
        None
    }

    fn running_processes(&self) -> Vec<String> {
        Vec::new()
    }

    fn volume_label(&self, _root: &Path) -> Option<String> {
        None
    }

    fn default_install_path(&self, _tool: lazymkv_core::job::Tool) -> Option<PathBuf> {
        None
    }

    fn user_writable(&self, _path: &Path) -> bool {
        true
    }
}

/// `run_job` as the program runs it: the system's process guard, the system clock, the default limits, this process's
/// own variables and the time now, with the cancel `cancel`. The end, and true when the end record was written.
pub fn run_job_here(
    plan: &JobPlan,
    cancel: CancelToken,
    raised: bool,
    on_line: &mut dyn FnMut(&str),
) -> (JobEnd, bool) {
    let host = ClockHost;
    let limits = Limits::from_settings(&Settings::default());
    let guard = native_guard();
    let ctx = ToolCtx {
        guard: &*guard,
        host: &host,
        limits: &limits,
        cancel,
        on_output: &|_: OutputStream, _: &str| {},
        on_progress: &|_: f64| {},
    };
    let get_env = |name: &str| std::env::var(name).ok();
    let now_unix = host.now_unix();
    run_job_recorded(&ctx, plan, raised, &get_env, now_unix, on_line)
}

/// The program's usage line.
const USAGE: &str = "usage: lazymkv-menu-run job PLANFILE | lazymkv-menu-run rights OUT";
/// How often the program looks for the stop file.
const STOP_EVERY: Duration = Duration::from_millis(500);

/// The whole program `lazymkv-menu-run` (the engine step, Task 6; ruling PD-6), its arguments `args` without the
/// program's own name, giving its exit code. The program passes `process_is_raised()` as `raised`; the stand-in
/// `fake-menu-run` passes false, since a test machine may run its tests raised.
///
/// `job PLANFILE` reads the plan file, starts a thread that looks for the job folder's stop file twice a second and
/// cancels the job when it is there, and runs the job through `run_job_here` with `raised`, printing its lines. It
/// gives 0 when the job's end record was written; the code of `REFUSALS` when the job ended at one of those refusals,
/// which write no end record (15 for a plan file that does not read or is not of its form); 2 for any other ending
/// that wrote no end record (the end record could not be written).
/// `rights OUT` writes one line to the file OUT and gives 0: `raised=<yes|no>`, followed on Windows by
/// ` session=<n>`, both asked of the operating system whatever `raised` is, since it reports what is true. Anything
/// else is a usage error (2).
pub fn run_program(args: &[String], raised: bool) -> u8 {
    match args {
        [verb, plan] if verb == "job" => job_program(Path::new(plan), raised),
        [verb, out] if verb == "rights" => rights_program(Path::new(out)),
        _ => {
            eprintln!("{USAGE}");
            2
        }
    }
}

/// `job PLANFILE`.
fn job_program(plan_file: &Path, raised: bool) -> u8 {
    let plan = match read_plan(plan_file) {
        Ok(plan) => plan,
        Err(reason) => {
            eprintln!("lazymkv-menu-run: {reason}");
            return refusal_code("plan", PLAN_UNREAD).unwrap_or(2);
        }
    };
    let cancel = CancelToken::default();
    let stop = plan.job_dir.join(STOP_FILE);
    let raise = cancel.clone();
    // The thread ends with the process.
    std::thread::spawn(move || {
        while fs::symlink_metadata(&stop).is_err() {
            std::thread::sleep(STOP_EVERY);
        }
        raise.cancel();
    });
    // A line that cannot be printed is dropped: the end record is what the engine reads.
    let mut print = |line: &str| {
        let _ = writeln!(io::stdout(), "{line}");
    };
    match run_job_here(&plan, cancel, raised, &mut print) {
        (_, true) => 0,
        (end, false) => refusal_code(&end.stage, &end.reason).unwrap_or(2),
    }
}

/// `rights OUT`.
fn rights_program(out: &Path) -> u8 {
    let mut line = format!("raised={}", if process_is_raised() { "yes" } else { "no" });
    if cfg!(windows) {
        let session = process_session().map_or_else(|| "unknown".to_string(), |session| session.to_string());
        line.push_str(&format!(" session={session}"));
    }
    match fs::write(out, format!("{line}\n")) {
        Ok(()) => 0,
        Err(_) => {
            eprintln!("lazymkv-menu-run: the file cannot be written");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_or_end_that_is_not_of_its_form_is_refused_with_its_sentence() {
        assert_eq!(JobPlan::from_json(b"not json"), Err(PLAN_NOT_FORM.to_string()));
        assert_eq!(JobPlan::from_json(br#"{"form": "another"}"#), Err(PLAN_OTHER_FORM.to_string()));
        assert_eq!(JobPlan::from_json(br#"{"form": "lazymkv menu agent job v2"}"#), Err(PLAN_NOT_FORM.to_string()));
        let end = JobEnd { ok: true, stage: "finish".to_string(), reason: "done".to_string(), seconds: 9 };
        let mut value: Value = serde_json::from_slice(&end.to_json()).unwrap();
        value["stage"] = json!("somewhere");
        assert_eq!(JobEnd::from_json(value.to_string().as_bytes()), Err(END_NOT_FORM.to_string()));
        value["form"] = json!("another");
        assert_eq!(JobEnd::from_json(value.to_string().as_bytes()), Err(END_OTHER_FORM.to_string()));
    }

    #[test]
    fn every_refusal_code_maps_back_and_none_is_0_or_2() {
        for (code, stage, sentence) in REFUSALS {
            assert!(code != 0 && code != 2, "{code}");
            assert_eq!(refusal_of(i32::from(code)), Some((stage, sentence)));
            assert_eq!(refusal_code(stage, sentence), Some(code));
        }
        assert_eq!(refusal_of(0), None);
        assert_eq!(refusal_of(2), None);
        assert_eq!(refusal_of(-1), None);
        assert_eq!(refusal_of(14), Some(("plan", "a folder of this job exists already")));
    }

    #[test]
    fn only_a_plain_mark_naming_its_folder_marks_it() {
        use crate::testutil::link_file;
        use lazymkv_core::testsupport::{Scratch, ScratchExt};
        let scratch = Scratch::new("job-mark");
        let folder = scratch.0.join("j1");
        scratch.write("j1/runner.json", mark("j1"));
        assert!(marked(&folder, "j1"));
        assert!(!marked(&folder, "j2"), "a mark names one job");
        scratch.write("j1/runner.json", serde_json::to_vec(&json!({"form": "another", "job": "j1"})).unwrap());
        assert!(!marked(&folder, "j1"), "a mark of another form");
        scratch.write("elsewhere.json", mark("j3"));
        fs::create_dir_all(scratch.0.join("j3")).unwrap();
        if link_file(&scratch.0.join("elsewhere.json"), &scratch.0.join("j3/runner.json")) {
            assert!(!marked(&scratch.0.join("j3"), "j3"), "a link is no mark");
        }
        assert!(inside(&folder, &scratch.0) && inside(&scratch.0, &scratch.0) && !inside(&scratch.0, &folder));
    }

    #[test]
    fn the_kept_copies_are_removed_for_a_runtime_of_the_second_form_alone() {
        use crate::testutil::{link_dir, runtime_at};
        use lazymkv_core::testsupport::{Scratch, ScratchExt};
        let scratch = Scratch::new("job-kept");
        let runtime = |layout, work: &str| runtime_at(layout, scratch.0.join(work));
        scratch.write("w1/kept/j1+a+e001/log.txt", "log");
        remove_kept(&runtime(Layout::V1, "w1"));
        assert!(scratch.0.join("w1/kept/j1+a+e001/log.txt").is_file());
        fs::create_dir_all(scratch.0.join("w2")).unwrap();
        if link_dir(&scratch.0.join("w1/kept"), &scratch.0.join("w2/kept")) {
            remove_kept(&runtime(Layout::V2, "w2"));
            assert!(scratch.0.join("w1/kept/j1+a+e001/log.txt").is_file(), "a link is not followed");
        }
        remove_kept(&runtime(Layout::V2, "w1"));
        assert!(!scratch.0.join("w1/kept").exists());
    }
    #[test]
    fn the_kept_copies_wait_for_the_session_lock_and_stay_without_it() {
        use crate::testutil::runtime_at;
        use lazymkv_core::testsupport::{Scratch, ScratchExt};
        let scratch = Scratch::new("job-kept-lock");
        let kept = |work: &str| scratch.0.join(work).join("kept/j1+a+e001/log.txt");
        scratch.write("w1/kept/j1+a+e001/log.txt", "log");
        let held = take_session_lock(&scratch.0.join("w1/run")).unwrap();
        std::thread::scope(|scope| {
            let cleaning = scope.spawn(|| remove_kept(&runtime_at(Layout::V2, scratch.0.join("w1"))));
            std::thread::sleep(Duration::from_millis(100));
            assert!(kept("w1").is_file(), "another session may be making its copy");
            drop(held);
            cleaning.join().unwrap();
        });
        assert!(!scratch.0.join("w1/kept").exists());
        // The lock cannot be taken: a file stands where the sessions' folder would be.
        scratch.write("w2/kept/j1+a+e001/log.txt", "log");
        scratch.write("w2/run", "a file");
        remove_kept(&runtime_at(Layout::V2, scratch.0.join("w2")));
        assert!(kept("w2").is_file());
    }

    /// A made-up plan that passes every check made before anything is written; its files are this test program.
    fn good_plan(home: &Path) -> JobPlan {
        let file = std::env::current_exe().unwrap();
        let command = vec![file.to_string_lossy().into_owned(), "{brief}".to_string()];
        let value = json!({"region": "A", "country": "us", "menu_lang": "eng", "audio_lang": "eng", "pg_lang": "eng"});
        JobPlan {
            job: "j1".to_string(),
            job_dir: home.join("a job"),
            home: home.join("home"),
            runtime: home.join("runtime.json"),
            disc_id_sha1: "0".repeat(40),
            date: "2026-12-16".to_string(),
            commands: AgentCommands { explorer: command, checker: None, reader: None },
            env: Vec::new(),
            menu: file.clone(),
            worker: file,
            keep_days: 7,
            profile: Profile::from_value(&value).unwrap(),
            launcher: None,
            java_home: None,
            java_version: None,
            menu_work: None,
        }
    }

    /// `good_plan` with the three places and Java's version.
    fn placed_plan(home: &Path) -> JobPlan {
        let text = |name: &str| Some(home.join(name).to_string_lossy().into_owned());
        JobPlan {
            launcher: text("launch"),
            java_home: text("java"),
            java_version: Some("1.8.0_471".to_string()),
            menu_work: text("menu-work"),
            ..good_plan(home)
        }
    }

    #[test]
    fn the_plan_file_round_trips() {
        let scratch = lazymkv_core::testsupport::Scratch::new("job-plan-v2");
        for plan in [placed_plan(&scratch.0), good_plan(&scratch.0)] {
            assert_eq!(JobPlan::from_json(&plan.to_json()), Ok(plan.clone()));
            let value: Value = serde_json::from_slice(&plan.to_json()).unwrap();
            assert_eq!(value["form"], "lazymkv menu agent job v2");
            for key in ["launcher", "java_home", "java_version", "menu_work"] {
                assert!(value.get(key).is_some_and(|value| value.is_null() || value.is_string()), "{key}");
            }
            let mut wrong = value.clone();
            wrong["menu_work"] = json!(1);
            assert_eq!(JobPlan::from_json(wrong.to_string().as_bytes()), Err(PLAN_NOT_FORM.to_string()));
        }
    }

    #[test]
    fn a_plan_of_the_first_form_is_refused_as_another_form() {
        let scratch = lazymkv_core::testsupport::Scratch::new("job-plan-v1");
        let mut value: Value = serde_json::from_slice(&good_plan(&scratch.0).to_json()).unwrap();
        for key in ["launcher", "java_home", "java_version", "menu_work"] {
            value.as_object_mut().unwrap().remove(key);
        }
        value["form"] = json!("lazymkv menu agent job v1");
        let bytes = value.to_string();
        assert_eq!(JobPlan::from_json(bytes.as_bytes()), Err("the job plan is of another form".to_string()));
        let file = scratch.0.join("plan.json");
        fs::write(&file, bytes).unwrap();
        let args = ["job".to_string(), file.to_string_lossy().into_owned()];
        assert_eq!(run_program(&args, false), 15);
    }

    #[test]
    fn a_plan_with_one_place_but_not_all_is_refused() {
        let scratch = lazymkv_core::testsupport::Scratch::new("job-plan-places");
        let all = placed_plan(&scratch.0);
        let relative = || Some("a relative path".to_string());
        let cases = [
            ("launcher", JobPlan { launcher: None, ..all.clone() }),
            ("java_home", JobPlan { java_home: None, ..all.clone() }),
            ("menu_work", JobPlan { menu_work: None, ..all.clone() }),
            ("launcher", JobPlan { launcher: relative(), ..all.clone() }),
            ("java_home", JobPlan { java_home: relative(), ..all.clone() }),
            ("menu_work", JobPlan { menu_work: relative(), ..all.clone() }),
            ("java_version", JobPlan { java_version: Some("1.8".to_string()), ..good_plan(&scratch.0) }),
        ];
        for (word, plan) in cases {
            let mut lines = Vec::new();
            let (end, written) =
                run_job_here(&plan, CancelToken::default(), false, &mut |line| lines.push(line.to_string()));
            assert_eq!((end.stage.as_str(), end.reason.as_str(), written), ("plan", PLAN_REFUSED, false), "{word}");
            assert_eq!(lines, [format!("JOB plan refused: {word}")]);
            assert!(!plan.home.exists(), "{word}");
        }
        // The version may be left out when the places are there.
        assert_eq!(plan_refusal(&JobPlan { java_version: None, ..all }), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_session_lock_is_not_made_through_a_link_named_run() {
        use crate::testutil::{link_dir, runtime_at};
        use lazymkv_core::testsupport::{Scratch, ScratchExt};
        let scratch = Scratch::new("job-kept-run-link");
        scratch.write("work/kept/j1+a+e001/log.txt", "log");
        fs::create_dir_all(scratch.0.join("elsewhere")).unwrap();
        if link_dir(&scratch.0.join("elsewhere"), &scratch.0.join("work/run")) {
            remove_kept(&runtime_at(Layout::V2, scratch.0.join("work")));
            assert_eq!(fs::read_dir(scratch.0.join("elsewhere")).unwrap().count(), 0, "nothing was made there");
            assert!(scratch.0.join("work/kept/j1+a+e001/log.txt").is_file(), "the copies stay");
        }
    }
}
