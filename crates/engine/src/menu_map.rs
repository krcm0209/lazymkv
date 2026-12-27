//! Agent mode's engine step, MakeMenuMap (SC-1 to SC-21): with `menu_agent_command` on, the job's menu map is made
//! by the runner `lazymkv-menu-run`, started with the logged-on user's ordinary rights (SC-1, SC-2), and read back
//! into the job folder as `menu-map.json`, which Decide reads (SC-19).
//!
//! The step goes through its gates in order (SC-7), writes its mark `menu-agent.json` and the plan file into the job
//! folder, starts the runner once for the job, ever (SC-6), waits for it (SC-15), and reads back its end record and
//! its map as files of a folder the user can write (SC-5). Every line starts `menu map: ` (SC-8); a gate or an end
//! writes one, a run two, and a job that waits for another job's run one more before them. The note
//! `menu_map_not_used` is set with the line, removed when a map is put in place, and left as it is when the mode is
//! off, when the job kept no menu files (SC-9) and when a cancel ends the step. A job whose mark says a run was started
//! and not ended keeps a map that was made all the same. The step never fails and never holds a job, and it always
//! returns: every end goes on to Decide.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use lazymkv_core::menu::{identity, read, DiscId, Identity, FILE_NAME, MAP_MAX_BYTES};
use lazymkv_core::record::JobRecord;
use lazymkv_core::settings::Settings;
use lazymkv_platform::{
    native_user_starter, read_plain, write_atomic, GuardedChild, Host, UserSpawn, UserStarter, PLAIN_TOO_LARGE,
};
use lazymkv_tools::menu_agent::command::AgentCommands;
use lazymkv_tools::menu_agent::job::{
    job_home, named_env, refusal_of, run_folder, JobEnd, JobPlan, END_FILE, PLAN_FILE, STOP_FILE,
};
use lazymkv_tools::menu_run::Profile;
use lazymkv_tools::{CancelToken, MENU_FILES_DIR};
use serde_json::{json, Value};

use crate::menu_keep::NoteChange;

/// The engine's mark in the job folder, written before the runner is started (SC-6).
pub const MARK_FILE: &str = "menu-agent.json";
/// The `form` of the mark.
pub const MARK_FORM: &str = "lazymkv menu agent step v1";
/// The seconds the runner is given in all before it is asked to stop (SC-15).
pub const RUNNER_SECONDS: u64 = 14_400;
/// The seconds the engine waits for the runner after it asked it to stop, before it ends it (SC-15).
pub const STOP_WAIT_SECONDS: u64 = 20;
/// The seconds the engine waits for the runner's end after it ended it; then it goes on without it.
pub const KILL_WAIT_SECONDS: u64 = 10;
/// The most bytes of the end record that are read (SC-5).
pub const END_MAX_BYTES: u64 = 64 * 1024;
/// The most characters of a sentence of the end record that go into job.log (SC-5).
pub const SENTENCE_MAX: usize = 200;

/// The start of every line of a gate or an end that made no map (SC-8).
const NOT_MADE: &str = "menu map: not made: ";
/// The line when the runner was started (SC-8).
const STARTED_LINE: &str = "menu map: the agent run started (it can take up to 3 hours)";
/// A job whose mark says a run was started and not ended (SC-6).
const CUT_SHORT: &str = "an earlier run for this job was cut short and is not started again";
/// The line of a job whose mark says a run was started and whose map was made all the same: in the job folder, or
/// left by the runner and put there now.
const FOUND_AFTER: &str = "menu map: made (found after the engine stopped)";
/// A job without a mark whose folder in HOME is there already.
const HOME_TAKEN: &str = "the user's folder already holds a run for this job";
/// The line, written once, of a job that waits for another job's run (SC-14).
const WAITING_LINE: &str = "menu map: waiting for another job's agent run";
/// The line of a runner that did not end within `KILL_WAIT_SECONDS` of being ended.
const NOT_ENDED_LINE: &str = "menu map: the run could not be ended";
/// A job without a `menu-files` folder (SC-9).
const NO_MENU_FILES: &str = "the job kept no menu files";
/// A job without a disc ID.
const NO_DISC_ID: &str = "the disc has no disc ID, so no map could act";
/// No `tool_paths.menu_runtime`.
const NO_RUNTIME: &str = "no menu runtime is named (tool_paths.menu_runtime)";
/// After a program's name: it is not a file beside the engine.
const NOT_BESIDE: &str = "is not beside the engine";
/// After a program's name: `Host::user_writable` calls it or its folder writable.
const CHANGEABLE: &str = "can be changed without administrator rights";
/// Before `AgentCommands::check`'s sentence.
const REFUSED: &str = "the agent command is refused: ";
/// HOME is not known (SC-4).
const NO_HOME: &str = "the user's own folder is not known (LOCALAPPDATA is not set where the engine runs)";
/// The mark, the plan file or the map cannot be written into the job folder.
const UNWRITABLE: &str = "the job folder cannot be written";
/// The runner did not end within its time (SC-15).
const OUT_OF_TIME: &str = "the run did not end in its time";
/// The end record is not there, not a plain file below HOME or not of its form (SC-5).
const NO_END: &str = "the run left no end record";
/// Before the first problem of a map that does not read (SC-5).
const MAP_NOT_READ: &str = "the run's map does not read: ";
/// A map whose disc ID is not the job's (SC-5).
const OTHER_DISC: &str = "the run's map names another disc";
/// In place of a sentence that may not go into job.log (SC-5).
const NOT_SHOWN: &str = "(a reason that cannot be shown)";
/// Before the names `named_env` left out (ruling PD-4).
const NOT_HANDED_ON: &str = "menu map: variables not handed on: ";
/// In place of an empty name (ruling PD-4).
const EMPTY_NAME: &str = "(empty)";
/// In place of a name that is not printable ASCII or is longer than `NAME_MAX` (ruling PD-4).
const NAME_NOT_SHOWN: &str = "(a name that cannot be shown)";
/// The longest variable name shown (ruling PD-4).
const NAME_MAX: usize = 64;
/// The map's folder in the run folder.
const MAP_DIR: &str = "map";
/// The most bytes of the mark that are read.
const MARK_MAX_BYTES: u64 = 64 * 1024;
/// How often the step looks at the child, the cancel token and the clock (SC-15).
const TICK: Duration = Duration::from_millis(250);
/// How often a job that waits for the lock looks at its cancel token (SC-14).
const LOCK_TICK: Duration = Duration::from_millis(500);
/// The three programs beside the engine, by the file stem the gate's line names (SC-7).
const RUNNER_NAME: &str = "lazymkv-menu-run";
const MENU_NAME: &str = "lazymkv-menu";
const WORKER_NAME: &str = "lazymkv-ocr";

/// `read_user_file`'s refusals.
const NOT_BELOW: &str = "the file does not lie below its folder";
const NOT_A_FOLDER: &str = "a part of the file's path is not a real folder";
const NOT_THERE: &str = "the file is not there";
const NOT_PLAIN: &str = "the file is not a plain file";
const TOO_LARGE: &str = "the file is over its limit";
const UNREADABLE: &str = "the file cannot be read";
/// A map that is not UTF-8 text.
const NOT_TEXT: &str = "the file is not UTF-8 text";

/// What the step needs from outside the job (SC-2, SC-4, SC-14): the tests give a counting starter and temp folders,
/// the engine `AgentSeam::native`'s. A clone shares the starter, the lock and the environment.
#[derive(Clone)]
pub struct AgentSeam {
    /// Starts the runner with the logged-on user's own rights (SC-2).
    pub starter: Arc<dyn UserStarter>,
    /// HOME, the runner's work folder (SC-4); None when it is not known.
    pub home: Option<PathBuf>,
    /// `lazymkv-menu-run` beside the engine (SC-1).
    pub runner: Option<PathBuf>,
    /// `lazymkv-menu` beside the engine, bound for the agent.
    pub menu: Option<PathBuf>,
    /// The text recognition worker `lazymkv-ocr`, the one the engine uses.
    pub worker: Option<PathBuf>,
    /// One agent run at a time, whatever `file_phase_concurrency` is (SC-14).
    pub lock: Arc<Mutex<()>>,
    /// The engine's own environment: the value of a name, when it is set.
    pub env: Arc<dyn Fn(&str) -> Option<String> + Send + Sync>,
}

impl AgentSeam {
    /// The engine's seam (SC-2, SC-4, SC-14): `native_user_starter()`, HOME by `agent_home` from the engine's own
    /// `LOCALAPPDATA` and the data folder `data`, the programs `runner`, `menu` and `worker`, a lock of its own and
    /// the process's environment.
    pub(crate) fn native(
        data: &Path,
        runner: Option<PathBuf>,
        menu: Option<PathBuf>,
        worker: Option<PathBuf>,
    ) -> AgentSeam {
        let local = std::env::var_os("LOCALAPPDATA");
        AgentSeam {
            starter: native_user_starter(),
            home: agent_home(cfg!(windows), local.as_deref(), data),
            runner,
            menu,
            worker,
            lock: Arc::default(),
            env: Arc::new(|name: &str| std::env::var(name).ok()),
        }
    }
}

/// HOME (SC-4): on Windows (`windows`) `<local>\lazymkv\menu-agent`, where `local` is the value of the engine's own
/// `LOCALAPPDATA`, None when it is unset, empty or not an absolute path; elsewhere `<data>/menu-agent`.
pub(crate) fn agent_home(windows: bool, local: Option<&OsStr>, data: &Path) -> Option<PathBuf> {
    if !windows {
        return Some(data.join("menu-agent"));
    }
    let local = Path::new(local?);
    local.is_absolute().then(|| local.join("lazymkv").join("menu-agent"))
}

/// Where a run stands in the mark (SC-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkState {
    /// The runner was started (or is about to be) and its end is not known.
    Started,
    /// The step ended for this job; it is never started again.
    Ended,
}

/// What an ended run left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A map was put into the job folder.
    Map,
    /// No map was.
    NoMap,
}

/// The mark: `{"form", "state": "started"|"ended", "outcome": "map"|"no_map"|null, "line", "started", "ended"}`, the
/// times in seconds since 1970 by the engine's clock (SC-6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// Where the run stands.
    pub state: MarkState,
    /// What an ended run left; None while it is started.
    pub outcome: Option<Outcome>,
    /// The last line the step wrote for the run.
    pub line: String,
    /// When the mark was first written.
    pub started: u64,
    /// When the run ended; None while it is started.
    pub ended: Option<u64>,
}

impl Mark {
    /// The mark's bytes.
    fn to_json(&self) -> Vec<u8> {
        let state = match self.state {
            MarkState::Started => "started",
            MarkState::Ended => "ended",
        };
        let outcome = self.outcome.map(|outcome| match outcome {
            Outcome::Map => "map",
            Outcome::NoMap => "no_map",
        });
        let value = json!({
            "form": MARK_FORM,
            "state": state,
            "outcome": outcome,
            "line": self.line,
            "started": self.started,
            "ended": self.ended,
        });
        serde_json::to_vec_pretty(&value).expect("a JSON value is always written")
    }

    /// The mark `bytes` hold, None when they are not one of `MARK_FORM`.
    fn from_json(bytes: &[u8]) -> Option<Mark> {
        let value: Value = serde_json::from_slice(bytes).ok()?;
        if value["form"] != MARK_FORM {
            return None;
        }
        let state = match value["state"].as_str()? {
            "started" => MarkState::Started,
            "ended" => MarkState::Ended,
            _ => return None,
        };
        let outcome = match value["outcome"].as_str() {
            Some("map") => Some(Outcome::Map),
            Some("no_map") => Some(Outcome::NoMap),
            _ => None,
        };
        let line = value["line"].as_str()?.to_string();
        Some(Mark { state, outcome, line, started: value["started"].as_u64()?, ended: value["ended"].as_u64() })
    }
}

/// The mark in `job_dir`, None when there is none or it does not read.
fn read_mark(job_dir: &Path) -> Option<Mark> {
    Mark::from_json(&read_plain(&job_dir.join(MARK_FILE), MARK_MAX_BYTES).ok()?)
}

/// The mark written into `job_dir` as a whole file put in place by a rename.
fn write_mark(job_dir: &Path, mark: &Mark) -> io::Result<()> {
    write_atomic(&job_dir.join(MARK_FILE), &mark.to_json())
}

/// SC-10's profile: region `A`, country `us`, `eng` for the menu, audio and subtitles.
fn profile() -> Profile {
    let eng = || "eng".to_string();
    Profile { region: "A".to_string(), country: "us".to_string(), menu_lang: eng(), audio_lang: eng(), pg_lang: eng() }
}

/// The whole step for one job (SC-6 to SC-9). Calls `log` for each `job.log` line and gives the note's change.
pub fn make_for_job(
    seam: &AgentSeam,
    host: &dyn Host,
    job_dir: &Path,
    record: &JobRecord,
    settings: &Settings,
    cancel: &CancelToken,
    log: &mut dyn FnMut(&str),
) -> NoteChange {
    let secs = Duration::from_secs;
    let waits = Waits { runner: secs(RUNNER_SECONDS), stop: secs(STOP_WAIT_SECONDS), kill: secs(KILL_WAIT_SECONDS) };
    make_with(seam, host, job_dir, record, settings, cancel, log, waits)
}

/// `make_for_job` with the runner's time `runner_limit` and the wait after a stop `stop_wait` given, for tests;
/// `stop_wait` is also the wait after the runner was ended.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn make_for_job_within(
    seam: &AgentSeam,
    host: &dyn Host,
    job_dir: &Path,
    record: &JobRecord,
    settings: &Settings,
    cancel: &CancelToken,
    log: &mut dyn FnMut(&str),
    runner_limit: Duration,
    stop_wait: Duration,
) -> NoteChange {
    let waits = Waits { runner: runner_limit, stop: stop_wait, kill: stop_wait };
    make_with(seam, host, job_dir, record, settings, cancel, log, waits)
}

/// The step's three waits (SC-15): the runner's time, the wait after a stop is asked and the wait after the runner
/// was ended.
#[derive(Clone, Copy)]
struct Waits {
    runner: Duration,
    stop: Duration,
    kill: Duration,
}

/// The line of a gate or an end that made no map, for `reason`.
fn not_made(reason: &str) -> String {
    format!("{NOT_MADE}{reason}")
}

/// The job's disc ID, when it has one that is not blank: the one the step and Decide test a map's identity with.
pub(crate) fn disc_id_of(record: &JobRecord) -> Option<&str> {
    record.disc_id.as_deref().map(str::trim).filter(|id| !id.is_empty())
}

/// The whole step with `waits`.
#[allow(clippy::too_many_arguments)]
fn make_with(
    seam: &AgentSeam,
    host: &dyn Host,
    job_dir: &Path,
    record: &JobRecord,
    settings: &Settings,
    cancel: &CancelToken,
    log: &mut dyn FnMut(&str),
    waits: Waits,
) -> NoteChange {
    if settings.menu_agent_command.is_off() {
        return NoteChange::Leave;
    }
    // SC-6: a job with a mark never starts a runner again. A mark that does not read is taken as a started one.
    if fs::symlink_metadata(job_dir.join(MARK_FILE)).is_ok() {
        let earlier = read_mark(job_dir);
        if earlier.as_ref().is_some_and(|mark| mark.state == MarkState::Ended) {
            return NoteChange::Leave;
        }
        let started = earlier.map_or_else(|| host.now_unix(), |mark| mark.started);
        return after_a_stop(seam, host, job_dir, record, started, log);
    }
    if !job_dir.join(MENU_FILES_DIR).is_dir() {
        log(&not_made(NO_MENU_FILES));
        return NoteChange::Leave;
    }
    let Some(disc_id) = disc_id_of(record) else {
        return said(log, not_made(NO_DISC_ID));
    };
    let Some(runtime) = settings.tool_paths.menu_runtime.as_deref().filter(|runtime| !runtime.trim().is_empty()) else {
        return said(log, not_made(NO_RUNTIME));
    };
    let programs = beside(host, RUNNER_NAME, seam.runner.as_deref()).and_then(|runner| {
        Ok((runner, beside(host, MENU_NAME, seam.menu.as_deref())?, beside(host, WORKER_NAME, seam.worker.as_deref())?))
    });
    let (runner, menu, worker) = match programs {
        Ok(programs) => programs,
        Err(reason) => return said(log, not_made(&reason)),
    };
    let setting = &settings.menu_agent_command;
    let commands = AgentCommands {
        explorer: setting.explorer().to_vec(),
        checker: setting.checker().map(<[String]>::to_vec),
        reader: setting.reader().map(<[String]>::to_vec),
    };
    if let Err(sentence) = commands.check() {
        return said(log, not_made(&format!("{REFUSED}{sentence}")));
    }
    let Some(home) = &seam.home else {
        return said(log, not_made(NO_HOME));
    };
    // SC-14: one run at a time; a job that waits says so once and answers a cancel with nothing more written.
    let Some(_held) = take_lock(&seam.lock, cancel, log) else {
        return NoteChange::Leave;
    };
    // A folder of this job in HOME is a run the engine did not mark (its mark lost): the runner would refuse it.
    if fs::symlink_metadata(job_home(home, &record.id)).is_ok() {
        return said(log, not_made(HOME_TAKEN));
    }
    let started_unix = host.now_unix();
    let line = STARTED_LINE.to_string();
    let mark = Mark { state: MarkState::Started, outcome: None, line, started: started_unix, ended: None };
    if write_mark(job_dir, &mark).is_err() {
        return said(log, not_made(UNWRITABLE));
    }
    let end = |line: String, outcome: Outcome| {
        let _ = write_mark(job_dir, &ended(&line, outcome, started_unix, host));
        line
    };
    let plan = JobPlan {
        job: record.id.clone(),
        job_dir: job_dir.to_path_buf(),
        home: home.clone(),
        runtime: PathBuf::from(runtime),
        disc_id_sha1: disc_id.to_string(),
        date: host.local_date(),
        commands,
        env: settings.menu_agent_env.clone(),
        menu,
        worker,
        keep_days: settings.retention_days,
        profile: profile(),
        // A runtime file of the second form needs these; the engine has none to give yet.
        launcher: None,
        java_home: None,
        java_version: None,
        menu_work: None,
    };
    let (plan_file, stop_file) = (job_dir.join(PLAN_FILE), job_dir.join(STOP_FILE));
    if write_atomic(&plan_file, &plan.to_json()).is_err() {
        return said(log, end(not_made(UNWRITABLE), Outcome::NoMap));
    }
    // A stop file left from anything earlier would end the new run at once.
    let _ = fs::remove_file(&stop_file);
    let (pairs, left_out) = named_env(&settings.menu_agent_env, &*seam.env);
    if !left_out.is_empty() {
        let names: Vec<&str> = left_out.iter().map(|name| shown_name(name)).collect();
        log(&format!("{NOT_HANDED_ON}{}", names.join(", ")));
    }
    let cwd = runner.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let args = vec!["job".to_string(), plan_file.to_string_lossy().into_owned()];
    let spawn = UserSpawn { program: runner, args, env: pairs, cwd };
    let child = match seam.starter.start(&spawn) {
        Ok(child) => child,
        Err(error) => return said(log, end(not_made(&error.to_string()), Outcome::NoMap)),
    };
    log(STARTED_LINE);
    let clock = Instant::now();
    let code = match wait_for(child, cancel, waits, &stop_file) {
        Waited::Ended(code) => code,
        Waited::Stopped { why, ended } => {
            if !ended {
                log(NOT_ENDED_LINE);
            }
            return match why {
                Stop::Cancelled => NoteChange::Leave,
                Stop::OutOfTime => said(log, end(not_made(OUT_OF_TIME), Outcome::NoMap)),
            };
        }
    };
    // A refusal of the runner's that writes no end record says why by its exit code; nothing is read back.
    if let Some((stage, sentence)) = code.and_then(refusal_of) {
        return said(log, end(not_made(&format!("{stage}: {sentence}")), Outcome::NoMap));
    }
    let line = match read_back(home, &record.id, disc_id) {
        Err(reason) => not_made(&reason),
        Ok(bytes) if write_atomic(&job_dir.join(FILE_NAME), &bytes).is_err() => not_made(UNWRITABLE),
        Ok(_) => {
            // SC-6: the mark says `map` only once the map is in place.
            log(&end(format!("menu map: made in {} s", clock.elapsed().as_secs()), Outcome::Map));
            return NoteChange::Remove;
        }
    };
    said(log, end(line, Outcome::NoMap))
}

/// The step for a job whose mark says a run was started and not ended, first at `started` (SC-6): nothing is started.
/// A map in the job folder that reads and names the job's disc ends the mark as `map`. Else, with HOME and the disc
/// ID known, what the runner left is read back once: a map is put into the job folder; an end record that says why
/// no map was made gives that reason. Anything else is the cut-short line.
fn after_a_stop(
    seam: &AgentSeam,
    host: &dyn Host,
    job_dir: &Path,
    record: &JobRecord,
    started: u64,
    log: &mut dyn FnMut(&str),
) -> NoteChange {
    let end = |line: String, outcome: Outcome| {
        let _ = write_mark(job_dir, &ended(&line, outcome, started, host));
        line
    };
    if let Some(disc_id) = disc_id_of(record) {
        let in_place = read_plain(&job_dir.join(FILE_NAME), MAP_MAX_BYTES).ok();
        if in_place.is_some_and(|bytes| map_of_disc(&bytes, disc_id).is_ok()) {
            log(&end(FOUND_AFTER.to_string(), Outcome::Map));
            return NoteChange::Remove;
        }
        if let Some(home) = &seam.home {
            match read_back(home, &record.id, disc_id) {
                Ok(bytes) if write_atomic(&job_dir.join(FILE_NAME), &bytes).is_err() => {
                    return said(log, end(not_made(UNWRITABLE), Outcome::NoMap));
                }
                Ok(_) => {
                    log(&end(FOUND_AFTER.to_string(), Outcome::Map));
                    return NoteChange::Remove;
                }
                Err(reason) if reason != NO_END => return said(log, end(not_made(&reason), Outcome::NoMap)),
                Err(_) => {}
            }
        }
    }
    said(log, end(not_made(CUT_SHORT), Outcome::NoMap))
}

/// Writes `line` with `log` and gives the note's change that sets the note with it (SC-8).
fn said(log: &mut dyn FnMut(&str), line: String) -> NoteChange {
    log(&line);
    NoteChange::Set(line)
}

/// The program `name` at `path` (SC-7): Err is the gate's reason when it is not a file or when `host.user_writable`
/// calls it or its folder writable, as `find_tool` judges a file (W17).
fn beside(host: &dyn Host, name: &str, path: Option<&Path>) -> Result<PathBuf, String> {
    match path.filter(|path| path.is_file()) {
        None => Err(format!("{name} {NOT_BESIDE}")),
        Some(path) if host.user_writable(path) || path.parent().is_some_and(|folder| host.user_writable(folder)) => {
            Err(format!("{name} {CHANGEABLE}"))
        }
        Some(path) => Ok(path.to_path_buf()),
    }
}

/// An ended mark with `line` and `outcome`, first written at `started`, ended now by `host`'s clock.
fn ended(line: &str, outcome: Outcome, started: u64, host: &dyn Host) -> Mark {
    let line = line.to_string();
    Mark { state: MarkState::Ended, outcome: Some(outcome), line, started, ended: Some(host.now_unix()) }
}

/// The lock of SC-14, looked for about twice a second until it is free or `cancel` is raised (None). A poisoned lock
/// is taken as free. When the first try does not get it, `log` gets `WAITING_LINE` once.
fn take_lock<'a>(
    lock: &'a Mutex<()>,
    cancel: &CancelToken,
    log: &mut dyn FnMut(&str),
) -> Option<MutexGuard<'a, ()>> {
    let mut said_waiting = false;
    loop {
        if cancel.is_cancelled() {
            return None;
        }
        match lock.try_lock() {
            Ok(held) => return Some(held),
            Err(TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => {
                if !said_waiting {
                    log(WAITING_LINE);
                    said_waiting = true;
                }
                thread::sleep(LOCK_TICK);
            }
        }
    }
}

/// Why the engine asked the runner to stop.
#[derive(Clone, Copy)]
enum Stop {
    /// A cancel came.
    Cancelled,
    /// Its time passed.
    OutOfTime,
}

/// How the wait for the runner ended.
enum Waited {
    /// The runner ended by itself, with its exit code when it has one.
    Ended(Option<i32>),
    /// The runner was asked to stop and, when it did not, ended; `ended` is false when its end was not seen within
    /// the wait after the kill.
    Stopped { why: Stop, ended: bool },
}

/// Waits for `child` on a thread of its own, looking at its end, `cancel` and the clock every `TICK` (SC-15). On a
/// cancel or once `waits.runner` has passed it writes the stop file `stop_file`, waits up to `waits.stop` for the
/// child to end and then ends it with its `killer` (on Windows the killer ends the runner's whole tree through its Job
/// Object; elsewhere the plain starter's kill ends the runner alone). After a kill it waits up to `waits.kill` for the
/// waiting thread; when that does not end, the thread is left behind and the wait returns all the same.
fn wait_for(child: Box<dyn GuardedChild>, cancel: &CancelToken, waits: Waits, stop_file: &Path) -> Waited {
    let killer = child.killer();
    let (done, ends) = channel::<Option<i32>>();
    let waiter = thread::spawn(move || {
        let mut child = child;
        let code = child.wait().ok().flatten();
        let _ = done.send(code);
    });
    let started = Instant::now();
    let why = loop {
        match ends.recv_timeout(TICK) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(code) => {
                let _ = waiter.join();
                return Waited::Ended(code);
            }
            // The waiting thread is gone, which it is only once its wait returned or panicked.
            Err(RecvTimeoutError::Disconnected) => {
                let _ = waiter.join();
                return Waited::Ended(None);
            }
        }
        if cancel.is_cancelled() {
            break Stop::Cancelled;
        }
        if started.elapsed() >= waits.runner {
            break Stop::OutOfTime;
        }
    };
    let _ = write_atomic(stop_file, b"stop\n");
    let mut seen = !matches!(ends.recv_timeout(waits.stop), Err(RecvTimeoutError::Timeout));
    if !seen {
        let _ = killer.kill();
        seen = !matches!(ends.recv_timeout(waits.kill), Err(RecvTimeoutError::Timeout));
    }
    if seen {
        let _ = waiter.join();
    }
    // Else the waiting thread is dropped, not joined: a wait that never returns must not hold the step.
    Waited::Stopped { why, ended: seen }
}

/// The map the runner left for the job `job` under `home`, as its bytes (SC-5): the end record and the map read as
/// files of a folder the user can write; the map must read and name the disc `disc_id`. Err is the reason the line
/// gives after `menu map: not made: `.
fn read_back(home: &Path, job: &str, disc_id: &str) -> Result<Vec<u8>, String> {
    let own = job_home(home, job);
    let end = read_user_file(home, &own.join(END_FILE), END_MAX_BYTES)
        .ok()
        .and_then(|bytes| JobEnd::from_json(&bytes).ok())
        .ok_or_else(|| NO_END.to_string())?;
    if !end.ok {
        // `JobEnd::from_json` takes only a stage of the runner's or the run's.
        return Err(format!("{}: {}", end.stage, shown_sentence(&end.reason)));
    }
    let path = run_folder(home, job).join(MAP_DIR).join(FILE_NAME);
    let bytes = read_user_file(home, &path, MAP_MAX_BYTES).map_err(not_read)?;
    map_of_disc(&bytes, disc_id)?;
    Ok(bytes)
}

/// The reason of a map that does not read for its first problem `problem`.
fn not_read(problem: &str) -> String {
    format!("{MAP_NOT_READ}{}", shown_sentence(problem))
}

/// Ok when `bytes` are a map that passes the format's reader and names the disc `disc_id` (SC-5); Err is the reason
/// the line gives after `menu map: not made: `.
fn map_of_disc(bytes: &[u8], disc_id: &str) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|_| not_read(NOT_TEXT))?;
    let map = read(text).map_err(|problems| not_read(problems.first().map_or("", String::as_str)))?;
    match identity(&map, &DiscId::Known(disc_id.to_string())) {
        Identity::Matches(_) => Ok(()),
        _ => Err(OTHER_DISC.to_string()),
    }
}

/// A file of a folder the user can write (SC-5): every part of `path` below `below` a real folder, the file a regular
/// file and no link, at most `max` bytes read. Err is a fixed sentence. The file is looked at before `read_plain`
/// opens it only for the sentence's sake: Windows refuses to open a folder at all, which would read as "cannot be
/// read"; what is opened is still checked by `read_plain` on its own handle.
pub fn read_user_file(below: &Path, path: &Path, max: u64) -> Result<Vec<u8>, &'static str> {
    let rest = path.strip_prefix(below).map_err(|_| NOT_BELOW)?;
    let parts: Vec<Component> = rest.components().collect();
    if parts.is_empty() || parts.iter().any(|part| !matches!(part, Component::Normal(_))) {
        return Err(NOT_BELOW);
    }
    let mut at = below.to_path_buf();
    for part in &parts[..parts.len() - 1] {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(NOT_A_FOLDER),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(NOT_THERE),
            Err(_) => return Err(UNREADABLE),
        }
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => {}
        Ok(_) => return Err(NOT_PLAIN),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(NOT_THERE),
        Err(_) => return Err(UNREADABLE),
    }
    read_plain(path, max).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => NOT_THERE,
        io::ErrorKind::InvalidInput if error.to_string() == PLAIN_TOO_LARGE => TOO_LARGE,
        io::ErrorKind::InvalidInput => NOT_PLAIN,
        _ => UNREADABLE,
    })
}

/// A sentence from such a file as it may enter job.log: printable ASCII, at most SENTENCE_MAX characters;
/// anything else becomes "(a reason that cannot be shown)".
pub fn shown_sentence(text: &str) -> String {
    let printable = text.len() <= SENTENCE_MAX && text.bytes().all(|byte| (b' '..=b'~').contains(&byte));
    if printable { text } else { NOT_SHOWN }.to_string()
}

/// A variable name as the line of ruling PD-4 shows it: `(empty)`, the name when it is printable ASCII of at most
/// `NAME_MAX` characters, else `(a name that cannot be shown)`.
fn shown_name(name: &str) -> &str {
    if name.is_empty() {
        EMPTY_NAME
    } else if name.len() <= NAME_MAX && name.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
        name
    } else {
        NAME_NOT_SHOWN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
    use std::thread::JoinHandle;

    use lazymkv_core::job::State;
    use lazymkv_core::menu::FIXTURE;
    use lazymkv_core::settings::AgentCommandSetting;
    use lazymkv_core::testsupport::{write, Scratch, ScratchExt};
    use lazymkv_platform::fakes::{kill_handle, FakeHost};
    use lazymkv_platform::{KillHandle, UserStartError};
    use lazymkv_tools::menu_agent::job::read_plan;

    /// The fixture map's disc ID, in lower case: the job's.
    const DISC: &str = "0123456789abcdef0123456789abcdef01234567";
    /// Another disc's ID.
    const OTHER: &str = "FEDCBA9876543210FEDCBA9876543210FEDCBA98";
    const JOB: &str = "job-1";
    const STARTED: &str = "menu map: the agent run started (it can take up to 3 hours)";

    /// What a stand-in runner does with its spawn, until its end or the flag its killer raises.
    type RunFn = Arc<dyn Fn(&UserSpawn, &AtomicBool) + Send + Sync>;

    /// A starter that counts its calls, keeps each spawn and runs `run` on a thread in place of the runner; without
    /// `run` every start fails with `NoDesktop`. It starts no process.
    struct Starter {
        calls: AtomicUsize,
        spawns: Mutex<Vec<UserSpawn>>,
        run: Option<RunFn>,
        killed: Arc<AtomicBool>,
        /// The exit code the child's wait gives.
        code: AtomicI32,
    }

    impl Starter {
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }

        fn killed(&self) -> bool {
            self.killed.load(Ordering::SeqCst)
        }
    }

    impl UserStarter for Starter {
        fn start(&self, spawn: &UserSpawn) -> Result<Box<dyn GuardedChild>, UserStartError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.spawns.lock().unwrap().push(spawn.clone());
            let Some(run) = self.run.clone() else { return Err(UserStartError::NoDesktop) };
            let (spawn, killed) = (spawn.clone(), Arc::clone(&self.killed));
            let thread = thread::spawn(move || run(&spawn, &killed));
            let code = self.code.load(Ordering::SeqCst);
            Ok(Box::new(Child { thread: Some(thread), killed: Arc::clone(&self.killed), code }))
        }
    }

    /// The child `Starter` gives: its wait joins the thread and gives `code`, its killer raises the flag.
    struct Child {
        thread: Option<JoinHandle<()>>,
        killed: Arc<AtomicBool>,
        code: i32,
    }

    impl GuardedChild for Child {
        fn take_stdout(&mut self) -> Box<dyn Read + Send> {
            Box::new(io::empty())
        }

        fn take_stderr(&mut self) -> Box<dyn Read + Send> {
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
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
            Ok(Some(self.code))
        }
    }

    /// One job with the mode on that passes every gate: its folder with `menu-files`, its disc ID, a runtime, the
    /// three programs as files in `<scratch>/bin`, an agent command of a full path and HOME `<scratch>/home`.
    struct Case {
        scratch: Scratch,
        job_dir: PathBuf,
        home: PathBuf,
        seam: AgentSeam,
        starter: Arc<Starter>,
        settings: Settings,
        record: JobRecord,
        host: FakeHost,
    }

    fn case(tag: &str, run: Option<RunFn>) -> Case {
        let scratch = Scratch::new(tag);
        scratch.write(&format!("jobs/{JOB}/menu-files/BDMV/JAR/00000.jar"), "PK-jar");
        let bin = |name: &str| scratch.write_path(&format!("bin/{name}"), "program");
        let (runner, menu, worker) = (bin(RUNNER_NAME), bin(MENU_NAME), bin(WORKER_NAME));
        let (calls, killed) = (AtomicUsize::new(0), Arc::default());
        let starter = Arc::new(Starter { calls, spawns: Mutex::default(), run, killed, code: AtomicI32::new(0) });
        let home = scratch.0.join("home");
        let seam = AgentSeam {
            starter: Arc::clone(&starter) as _,
            home: Some(home.clone()),
            runner: Some(runner),
            menu: Some(menu),
            worker: Some(worker),
            lock: Arc::default(),
            env: Arc::new(|_: &str| None),
        };
        let agent = scratch.0.join("agent").display().to_string();
        let mut settings = Settings {
            menu_agent_command: AgentCommandSetting::One(vec![agent, "{brief}".to_string()]),
            ..Settings::default()
        };
        settings.tool_paths.menu_runtime = Some(scratch.0.join("runtime.json").display().to_string());
        let record = JobRecord {
            format: "lazymkv job v1".to_string(),
            id: JOB.to_string(),
            fingerprint: "F".to_string(),
            disc_id: Some(DISC.to_string()),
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
            notes: Vec::new(),
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
        };
        let job_dir = scratch.0.join("jobs").join(JOB);
        let host = FakeHost::new("2026-12-16", 1_800_000_000);
        Case { scratch, job_dir, home, seam, starter, settings, record, host }
    }

    /// The step on `case` with `cancel` and the waits `limit` and `stop_wait`: the note's change and the lines.
    fn step_within(
        case: &Case,
        cancel: &CancelToken,
        limit: Duration,
        stop_wait: Duration,
    ) -> (NoteChange, Vec<String>) {
        let mut lines = Vec::new();
        let mut log = |line: &str| lines.push(line.to_string());
        let (seam, host, settings) = (&case.seam, &case.host, &case.settings);
        let change =
            make_for_job_within(seam, host, &case.job_dir, &case.record, settings, cancel, &mut log, limit, stop_wait);
        (change, lines)
    }

    /// The step on `case` with the real waits and no cancel.
    fn step(case: &Case) -> (NoteChange, Vec<String>) {
        let mut lines = Vec::new();
        let mut log = |line: &str| lines.push(line.to_string());
        let (seam, host, settings) = (&case.seam, &case.host, &case.settings);
        let change = make_for_job(seam, host, &case.job_dir, &case.record, settings, &CancelToken::default(), &mut log);
        (change, lines)
    }

    fn set(line: &str) -> NoteChange {
        NoteChange::Set(line.to_string())
    }

    /// The fixture map with `disc` as its disc ID.
    fn map_of(disc: &str) -> Vec<u8> {
        let mut map: Value = serde_json::from_str(FIXTURE).unwrap();
        map["disc"]["disc_id_sha1"] = json!(disc);
        serde_json::to_vec_pretty(&map).unwrap()
    }

    fn end_of(ok: bool, stage: &str, reason: &str) -> Vec<u8> {
        JobEnd { ok, stage: stage.to_string(), reason: reason.to_string(), seconds: 7 }.to_json()
    }

    /// A runner that reads its plan file and leaves `end` as its end record and `map`, when given, as its map.
    fn leaves(end: Vec<u8>, map: Option<Vec<u8>>) -> RunFn {
        Arc::new(move |spawn: &UserSpawn, _: &AtomicBool| {
            let plan = read_plan(Path::new(&spawn.args[1])).unwrap();
            write(&job_home(&plan.home, &plan.job).join(END_FILE), &end);
            if let Some(map) = &map {
                write(&run_folder(&plan.home, &plan.job).join(MAP_DIR).join(FILE_NAME), map);
            }
        })
    }

    /// A runner that never ends by itself: it waits for its killer.
    fn never_ends() -> RunFn {
        Arc::new(|_: &UserSpawn, killed: &AtomicBool| {
            while !killed.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(10));
            }
        })
    }

    fn mark_of(case: &Case) -> Mark {
        read_mark(&case.job_dir).expect("the job folder holds a mark")
    }

    fn no_mark(case: &Case) -> bool {
        !case.job_dir.join(MARK_FILE).exists()
    }

    #[test]
    fn the_mode_off_does_nothing() {
        let mut case = case("menu-map-off", Some(leaves(end_of(true, "finish", "done"), Some(map_of(DISC)))));
        case.settings.menu_agent_command = AgentCommandSetting::default();
        let before: Vec<_> = fs::read_dir(&case.job_dir).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(step(&case), (NoteChange::Leave, Vec::new()));
        let after: Vec<_> = fs::read_dir(&case.job_dir).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(after, before);
        assert_eq!(case.starter.calls(), 0);
        assert!(!case.home.exists());
    }

    #[test]
    fn each_gate_writes_its_line_and_starts_nothing() {
        let not_made = |reason: &str| format!("menu map: not made: {reason}");
        // An ended mark: nothing more.
        let ended = case("menu-map-gate-ended", None);
        let line = "x".to_string();
        let earlier = Mark { state: MarkState::Ended, outcome: Some(Outcome::Map), line, started: 5, ended: Some(6) };
        write_mark(&ended.job_dir, &earlier).unwrap();
        assert_eq!(step(&ended), (NoteChange::Leave, Vec::new()));
        assert_eq!(mark_of(&ended), earlier);
        // A started mark: the cut-short line, and the mark ends.
        let started = case("menu-map-gate-started", None);
        let line = STARTED.to_string();
        let mark = Mark { state: MarkState::Started, outcome: None, line, started: 5, ended: None };
        write_mark(&started.job_dir, &mark).unwrap();
        let line = not_made("an earlier run for this job was cut short and is not started again");
        assert_eq!(step(&started), (set(&line), vec![line.clone()]));
        let (outcome, ended) = (Some(Outcome::NoMap), Some(1_800_000_000));
        assert_eq!(mark_of(&started), Mark { state: MarkState::Ended, outcome, line, started: 5, ended });
        assert_eq!(started.starter.calls(), 0);
        // The gates after the mark: each its line, its note change, no start and no mark.
        let gates: Vec<(&str, Box<dyn Fn(&mut Case)>, String, bool)> = vec![
            ("menu-files", Box::new(|case: &mut Case| {
                fs::remove_dir_all(case.job_dir.join(MENU_FILES_DIR)).unwrap();
            }), not_made("the job kept no menu files"), false),
            ("disc-id", Box::new(|case: &mut Case| case.record.disc_id = None),
                not_made("the disc has no disc ID, so no map could act"), true),
            ("blank-disc-id", Box::new(|case: &mut Case| case.record.disc_id = Some(" ".to_string())),
                not_made("the disc has no disc ID, so no map could act"), true),
            ("runtime", Box::new(|case: &mut Case| case.settings.tool_paths.menu_runtime = None),
                not_made("no menu runtime is named (tool_paths.menu_runtime)"), true),
            ("runner", Box::new(|case: &mut Case| case.seam.runner = None),
                not_made("lazymkv-menu-run is not beside the engine"), true),
            ("menu", Box::new(|case: &mut Case| case.seam.menu = Some(case.scratch.0.join("bin/missing"))),
                not_made("lazymkv-menu is not beside the engine"), true),
            ("worker", Box::new(|case: &mut Case| case.seam.worker = Some(case.scratch.0.join("bin"))),
                not_made("lazymkv-ocr is not beside the engine"), true),
            ("writable", Box::new(|case: &mut Case| case.host.set_writable(case.seam.menu.as_deref().unwrap())),
                not_made("lazymkv-menu can be changed without administrator rights"), true),
            ("writable-folder", Box::new(|case: &mut Case| case.host.set_writable(&case.scratch.0.join("bin"))),
                not_made("lazymkv-menu-run can be changed without administrator rights"), true),
            ("command", Box::new(|case: &mut Case| {
                case.settings.menu_agent_command = AgentCommandSetting::One(vec!["agent".to_string()]);
            }), not_made(&format!("the agent command is refused: {}", refused_sentence())), true),
            ("home", Box::new(|case: &mut Case| case.seam.home = None),
                not_made("the user's own folder is not known (LOCALAPPDATA is not set where the engine runs)"), true),
            ("home-taken", Box::new(|case: &mut Case| {
                let own = job_home(&case.home, JOB);
                write(&own.join(END_FILE), end_of(true, "finish", "done"));
                write(&run_folder(&case.home, JOB).join(MAP_DIR).join(FILE_NAME), map_of(DISC));
            }), not_made("the user's folder already holds a run for this job"), true),
        ];
        for (tag, arrange, line, noted) in gates {
            let mut gate = case(&format!("menu-map-gate-{tag}"), Some(never_ends()));
            arrange(&mut gate);
            let expected = if noted { set(&line) } else { NoteChange::Leave };
            assert_eq!(step(&gate), (expected, vec![line.clone()]), "{tag}");
            assert_eq!(gate.starter.calls(), 0, "{tag}");
            assert!(no_mark(&gate), "{tag}");
            assert!(!gate.job_dir.join(PLAN_FILE).exists(), "{tag}");
            assert!(!gate.job_dir.join(FILE_NAME).exists(), "{tag}");
        }
    }

    /// `AgentCommands::check`'s sentence for a program that is not a full path.
    fn refused_sentence() -> String {
        AgentCommands { explorer: vec!["agent".to_string()], checker: None, reader: None }.check().unwrap_err()
    }

    #[test]
    fn a_start_that_fails_ends_the_mark_and_sets_the_note() {
        let case = case("menu-map-start-fails", None);
        let line = "menu map: not made: no desktop of the user was found";
        assert_eq!(step(&case), (set(line), vec![line.to_string()]));
        assert_eq!(case.starter.calls(), 1);
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome, mark.line.as_str()), (MarkState::Ended, Some(Outcome::NoMap), line));
    }

    #[test]
    fn a_job_folder_that_cannot_be_written_starts_nothing() {
        let case = case("menu-map-unwritable", Some(never_ends()));
        fs::create_dir_all(case.job_dir.join(PLAN_FILE).join("in-the-way")).unwrap();
        let line = "menu map: not made: the job folder cannot be written";
        assert_eq!(step(&case), (set(line), vec![line.to_string()]));
        assert_eq!(case.starter.calls(), 0);
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome), (MarkState::Ended, Some(Outcome::NoMap)));
    }

    #[test]
    fn a_made_map_is_put_into_the_job_folder() {
        let map = map_of(&DISC.to_ascii_uppercase());
        let case = case("menu-map-made", Some(leaves(end_of(true, "finish", "done"), Some(map.clone()))));
        let (change, lines) = step(&case);
        assert_eq!(change, NoteChange::Remove);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[0], STARTED);
        assert!(lines[1].starts_with("menu map: made in ") && lines[1].ends_with(" s"), "{lines:?}");
        assert_eq!(fs::read(case.job_dir.join(FILE_NAME)).unwrap(), map);
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome, &mark.line), (MarkState::Ended, Some(Outcome::Map), &lines[1]));
        assert_eq!((mark.started, mark.ended), (1_800_000_000, Some(1_800_000_000)));
        let plan = read_plan(&case.job_dir.join(PLAN_FILE)).unwrap();
        assert_eq!((plan.job.as_str(), &plan.job_dir, &plan.home), (JOB, &case.job_dir, &case.home));
        assert_eq!((plan.disc_id_sha1.as_str(), plan.date.as_str()), (DISC, "2026-12-16"));
        assert_eq!(plan.runtime, case.scratch.0.join("runtime.json"));
        assert_eq!((plan.menu, plan.worker), (case.seam.menu.clone().unwrap(), case.seam.worker.clone().unwrap()));
        assert_eq!(plan.keep_days, case.settings.retention_days);
        let profile = Profile {
            region: "A".to_string(),
            country: "us".to_string(),
            menu_lang: "eng".to_string(),
            audio_lang: "eng".to_string(),
            pg_lang: "eng".to_string(),
        };
        assert_eq!(plan.profile, profile);
        assert_eq!(plan.commands.explorer, case.settings.menu_agent_command.explorer());
        let spawns = case.starter.spawns.lock().unwrap().clone();
        assert_eq!(spawns.len(), 1);
        let runner = case.seam.runner.clone().unwrap();
        assert_eq!(spawns[0].args, ["job".to_string(), case.job_dir.join(PLAN_FILE).display().to_string()]);
        assert_eq!((&spawns[0].program, &spawns[0].cwd), (&runner, &runner.parent().unwrap().to_path_buf()));
    }

    #[test]
    fn the_plan_file_holds_names_and_no_values() {
        let mut case = case("menu-map-env", Some(leaves(end_of(true, "finish", "done"), Some(map_of(DISC)))));
        case.settings.menu_agent_env = vec!["AGENT_KEY".to_string()];
        case.seam.env = Arc::new(|name: &str| (name == "AGENT_KEY").then(|| "made-up-secret".to_string()));
        let (change, lines) = step(&case);
        assert_eq!(change, NoteChange::Remove);
        let secret = "made-up-secret";
        let plan = fs::read_to_string(case.job_dir.join(PLAN_FILE)).unwrap();
        assert!(!plan.contains(secret) && plan.contains("AGENT_KEY"), "{plan}");
        assert!(!fs::read_to_string(case.job_dir.join(MARK_FILE)).unwrap().contains(secret));
        assert!(lines.iter().all(|line| !line.contains(secret)), "{lines:?}");
        let spawns = case.starter.spawns.lock().unwrap().clone();
        assert_eq!(spawns[0].env, vec![("AGENT_KEY".to_string(), secret.to_string())]);
    }

    /// Ruling PD-4: the names `named_env` leaves out are named, never a value, directly before the start line.
    #[test]
    fn the_names_not_handed_on_are_written_before_the_start_line() {
        let mut case = case("menu-map-env-left", Some(leaves(end_of(true, "finish", "done"), Some(map_of(DISC)))));
        let long = "A".repeat(65);
        let names = ["AGENT_KEY", "", "LAZYMKV_X", "NOT_SET", "BAD\u{1b}NAME", long.as_str(), "agent_key"];
        case.settings.menu_agent_env = names.iter().map(|name| name.to_string()).collect();
        case.seam.env = Arc::new(|name: &str| (name == "AGENT_KEY").then(|| "made-up-secret".to_string()));
        let (_, lines) = step(&case);
        let shown = "menu map: variables not handed on: (empty), LAZYMKV_X, NOT_SET, (a name that cannot be shown), \
                     (a name that cannot be shown), agent_key";
        assert_eq!(lines[..2], [shown.to_string(), STARTED.to_string()]);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines.iter().all(|line| !line.contains("made-up-secret")));
    }

    #[test]
    fn a_failed_run_says_its_stage_and_reason() {
        let end = end_of(false, "explore", "the explorer ran out of time");
        let case = case("menu-map-failed", Some(leaves(end, None)));
        let line = "menu map: not made: explore: the explorer ran out of time";
        assert_eq!(step(&case), (set(line), vec![STARTED.to_string(), line.to_string()]));
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome, mark.line.as_str()), (MarkState::Ended, Some(Outcome::NoMap), line));
        assert!(!case.job_dir.join(FILE_NAME).exists());
    }

    /// A case whose runner never ends and whose token is cancelled once the runner runs; the step is run with a 300 ms
    /// stop wait. Gives the note's change, the lines and how long the step took.
    fn cancelled(tag: &str) -> (Case, NoteChange, Vec<String>, Duration) {
        let cancel = CancelToken::default();
        let raise = cancel.clone();
        let runner: RunFn = Arc::new(move |_: &UserSpawn, killed: &AtomicBool| {
            raise.cancel();
            while !killed.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(10));
            }
        });
        let case = case(tag, Some(runner));
        let clock = Instant::now();
        let (change, lines) = step_within(&case, &cancel, Duration::from_secs(60), Duration::from_millis(300));
        let took = clock.elapsed();
        (case, change, lines, took)
    }

    #[test]
    fn a_cancel_ends_the_runner_and_writes_nothing_more() {
        let (case, change, lines, took) = cancelled("menu-map-cancel");
        assert_eq!((change, lines), (NoteChange::Leave, vec![STARTED.to_string()]));
        assert!(case.job_dir.join(STOP_FILE).is_file());
        assert!(case.starter.killed());
        assert!(took < Duration::from_secs(10), "{took:?}");
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome, mark.ended), (MarkState::Started, None, None));
    }

    #[test]
    fn a_job_with_a_started_mark_is_never_started_again() {
        let (case, _, _, _) = cancelled("menu-map-again");
        let line = "menu map: not made: an earlier run for this job was cut short and is not started again";
        assert_eq!(step(&case), (set(line), vec![line.to_string()]));
        assert_eq!(case.starter.calls(), 1);
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome), (MarkState::Ended, Some(Outcome::NoMap)));
        assert_eq!(step(&case), (NoteChange::Leave, Vec::new()));
        assert_eq!(case.starter.calls(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_end_record_is_not_read() {
        let runner: RunFn = Arc::new(|spawn: &UserSpawn, _: &AtomicBool| {
            let plan = read_plan(Path::new(&spawn.args[1])).unwrap();
            let elsewhere = plan.home.join("elsewhere.json");
            write(&elsewhere, end_of(true, "finish", "done"));
            write(&run_folder(&plan.home, &plan.job).join(MAP_DIR).join(FILE_NAME), map_of(DISC));
            std::os::unix::fs::symlink(&elsewhere, job_home(&plan.home, &plan.job).join(END_FILE)).unwrap();
        });
        let case = case("menu-map-end-link", Some(runner));
        let line = "menu map: not made: the run left no end record";
        assert_eq!(step(&case), (set(line), vec![STARTED.to_string(), line.to_string()]));
        assert!(!case.job_dir.join(FILE_NAME).exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_a_folder_of_the_map_is_not_followed() {
        let runner: RunFn = Arc::new(|spawn: &UserSpawn, _: &AtomicBool| {
            let plan = read_plan(Path::new(&spawn.args[1])).unwrap();
            write(&job_home(&plan.home, &plan.job).join(END_FILE), end_of(true, "finish", "done"));
            let elsewhere = plan.home.join("elsewhere");
            write(&elsewhere.join(FILE_NAME), map_of(DISC));
            fs::create_dir_all(run_folder(&plan.home, &plan.job)).unwrap();
            std::os::unix::fs::symlink(&elsewhere, run_folder(&plan.home, &plan.job).join(MAP_DIR)).unwrap();
        });
        let case = case("menu-map-folder-link", Some(runner));
        let line = "menu map: not made: the run's map does not read: a part of the file's path is not a real folder";
        assert_eq!(step(&case), (set(line), vec![STARTED.to_string(), line.to_string()]));
    }

    #[test]
    fn a_map_over_its_limit_is_not_read() {
        let big = vec![b' '; usize::try_from(MAP_MAX_BYTES).unwrap() + 1];
        let case = case("menu-map-big", Some(leaves(end_of(true, "finish", "done"), Some(big))));
        let line = "menu map: not made: the run's map does not read: the file is over its limit";
        assert_eq!(step(&case), (set(line), vec![STARTED.to_string(), line.to_string()]));
        assert!(!case.job_dir.join(FILE_NAME).exists());
    }

    #[test]
    fn a_map_that_does_not_read_gives_its_first_problem() {
        let case = case("menu-map-not-json", Some(leaves(end_of(true, "finish", "done"), Some(b"{".to_vec()))));
        let (change, lines) = step(&case);
        let head = "menu map: not made: the run's map does not read: not JSON: ";
        assert!(lines[1].starts_with(head), "{lines:?}");
        assert_eq!(change, set(&lines[1]));
        assert!(!case.job_dir.join(FILE_NAME).exists());
    }

    #[test]
    fn a_map_of_another_disc_is_not_adopted() {
        let case = case("menu-map-other", Some(leaves(end_of(true, "finish", "done"), Some(map_of(OTHER)))));
        let line = "menu map: not made: the run's map names another disc";
        assert_eq!(step(&case), (set(line), vec![STARTED.to_string(), line.to_string()]));
        assert!(!case.job_dir.join(FILE_NAME).exists());
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome), (MarkState::Ended, Some(Outcome::NoMap)));
    }

    #[test]
    fn a_reason_with_control_characters_is_not_shown() {
        let reason = "first line\nsecond \u{1b}[31mline";
        let case = case("menu-map-control", Some(leaves(end_of(false, "explore", reason), None)));
        let line = "menu map: not made: explore: (a reason that cannot be shown)";
        assert_eq!(step(&case), (set(line), vec![STARTED.to_string(), line.to_string()]));
    }

    #[test]
    fn the_runner_is_given_its_time_and_no_more() {
        let case = case("menu-map-time", Some(never_ends()));
        let (limit, stop_wait) = (Duration::from_millis(500), Duration::from_millis(300));
        let clock = Instant::now();
        let (change, lines) = step_within(&case, &CancelToken::default(), limit, stop_wait);
        assert!(clock.elapsed() < Duration::from_secs(10), "{:?}", clock.elapsed());
        let line = "menu map: not made: the run did not end in its time";
        assert_eq!((change, lines), (set(line), vec![STARTED.to_string(), line.to_string()]));
        assert!(case.job_dir.join(STOP_FILE).is_file());
        assert!(case.starter.killed());
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome), (MarkState::Ended, Some(Outcome::NoMap)));
    }

    #[test]
    fn a_second_job_waits_for_the_lock_and_answers_a_cancel() {
        let case = case("menu-map-lock", Some(never_ends()));
        let held = case.seam.lock.lock().unwrap();
        let cancel = CancelToken::default();
        let (seam, job_dir, record, settings) =
            (case.seam.clone(), case.job_dir.clone(), case.record.clone(), case.settings.clone());
        let token = cancel.clone();
        let (sender, answers) = channel();
        let waiting = thread::spawn(move || {
            let host = FakeHost::new("2026-12-16", 1_800_000_000);
            let mut lines = Vec::new();
            let mut log = |line: &str| lines.push(line.to_string());
            let change = make_for_job(&seam, &host, &job_dir, &record, &settings, &token, &mut log);
            sender.send((change, lines)).unwrap();
        });
        thread::sleep(Duration::from_millis(300));
        assert!(answers.try_recv().is_err(), "the job waits for the lock");
        cancel.cancel();
        let answer = answers.recv_timeout(Duration::from_secs(3)).expect("the job answers the cancel within 3 s");
        waiting.join().unwrap();
        drop(held);
        assert_eq!(answer, (NoteChange::Leave, vec!["menu map: waiting for another job's agent run".to_string()]));
        assert!(no_mark(&case));
        assert_eq!(case.starter.calls(), 0);
    }

    #[test]
    fn a_runner_that_refuses_by_its_exit_code_is_not_read_back() {
        let case = case("menu-map-refused", Some(leaves(end_of(true, "finish", "done"), Some(map_of(DISC)))));
        case.starter.code.store(14, Ordering::SeqCst);
        let line = "menu map: not made: plan: a folder of this job exists already";
        assert_eq!(step(&case), (set(line), vec![STARTED.to_string(), line.to_string()]));
        assert!(!case.job_dir.join(FILE_NAME).exists());
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome, mark.line.as_str()), (MarkState::Ended, Some(Outcome::NoMap), line));
    }

    #[test]
    fn a_map_that_cannot_be_put_into_the_job_folder_gives_its_line() {
        let case = case("menu-map-copy-fails", Some(leaves(end_of(true, "finish", "done"), Some(map_of(DISC)))));
        fs::create_dir_all(case.job_dir.join(FILE_NAME).join("in-the-way")).unwrap();
        let line = "menu map: not made: the job folder cannot be written";
        assert_eq!(step(&case), (set(line), vec![STARTED.to_string(), line.to_string()]));
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome), (MarkState::Ended, Some(Outcome::NoMap)));
    }

    /// A case whose mark says a run was started at 5 and not ended.
    fn stopped(tag: &str) -> Case {
        let case = case(tag, None);
        let line = STARTED.to_string();
        let mark = Mark { state: MarkState::Started, outcome: None, line, started: 5, ended: None };
        write_mark(&case.job_dir, &mark).unwrap();
        case
    }

    const FOUND: &str = "menu map: made (found after the engine stopped)";

    #[test]
    fn a_map_in_the_job_folder_after_a_stop_is_kept() {
        let case = stopped("menu-map-found-in-place");
        write(&case.job_dir.join(FILE_NAME), map_of(DISC));
        assert_eq!(step(&case), (NoteChange::Remove, vec![FOUND.to_string()]));
        assert_eq!(case.starter.calls(), 0);
        let mark = mark_of(&case);
        let seen = (mark.state, mark.outcome, mark.line.as_str(), mark.started);
        assert_eq!(seen, (MarkState::Ended, Some(Outcome::Map), FOUND, 5));
    }

    #[test]
    fn a_map_the_runner_left_after_a_stop_is_put_in_place() {
        let case = stopped("menu-map-found-in-home");
        write(&job_home(&case.home, JOB).join(END_FILE), end_of(true, "finish", "done"));
        write(&run_folder(&case.home, JOB).join(MAP_DIR).join(FILE_NAME), map_of(DISC));
        assert_eq!(step(&case), (NoteChange::Remove, vec![FOUND.to_string()]));
        assert_eq!(case.starter.calls(), 0);
        assert_eq!(fs::read(case.job_dir.join(FILE_NAME)).unwrap(), map_of(DISC));
        assert_eq!(mark_of(&case).outcome, Some(Outcome::Map));
    }

    #[test]
    fn a_failed_run_found_after_a_stop_says_its_reason() {
        let case = stopped("menu-map-found-failed");
        write(&job_home(&case.home, JOB).join(END_FILE), end_of(false, "explore", "cancelled"));
        let line = "menu map: not made: explore: cancelled";
        assert_eq!(step(&case), (set(line), vec![line.to_string()]));
        assert_eq!(case.starter.calls(), 0);
        assert!(!case.job_dir.join(FILE_NAME).exists());
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome, mark.line.as_str()), (MarkState::Ended, Some(Outcome::NoMap), line));
    }

    /// Ruling SD-10: a mark that does not read counts as a started one.
    #[test]
    fn a_mark_that_does_not_read_with_nothing_in_home_is_cut_short() {
        let case = case("menu-map-mark-unread", Some(never_ends()));
        write(&case.job_dir.join(MARK_FILE), b"not a mark".to_vec());
        let line = "menu map: not made: an earlier run for this job was cut short and is not started again";
        assert_eq!(step(&case), (set(line), vec![line.to_string()]));
        assert_eq!(case.starter.calls(), 0);
        let mark = mark_of(&case);
        assert_eq!((mark.state, mark.outcome, mark.started), (MarkState::Ended, Some(Outcome::NoMap), 1_800_000_000));
    }

    #[test]
    fn a_runner_that_cannot_be_ended_does_not_hold_the_step() {
        let release = Arc::new(AtomicBool::new(false));
        let held = Arc::clone(&release);
        // The wait never returns while the test runs and the killer changes nothing.
        let runner: RunFn = Arc::new(move |_: &UserSpawn, _: &AtomicBool| {
            while !held.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(10));
            }
        });
        let case = case("menu-map-unended", Some(runner));
        let (limit, stop_wait) = (Duration::from_millis(300), Duration::from_millis(300));
        let clock = Instant::now();
        let (change, lines) = step_within(&case, &CancelToken::default(), limit, stop_wait);
        assert!(clock.elapsed() < Duration::from_secs(10), "{:?}", clock.elapsed());
        release.store(true, Ordering::SeqCst);
        let line = "menu map: not made: the run did not end in its time";
        let expected = vec![STARTED.to_string(), "menu map: the run could not be ended".to_string(), line.to_string()];
        assert_eq!((change, lines), (set(line), expected));
        assert!(case.starter.killed());
    }

    #[test]
    fn a_poisoned_lock_is_taken_as_free() {
        let case = case("menu-map-poisoned", Some(leaves(end_of(true, "finish", "done"), Some(map_of(DISC)))));
        let lock = Arc::clone(&case.seam.lock);
        let _ = thread::spawn(move || {
            let _held = lock.lock().unwrap();
            panic!("a made-up panic that poisons the lock");
        })
        .join();
        assert!(case.seam.lock.is_poisoned());
        assert_eq!(step(&case).0, NoteChange::Remove);
    }

    #[test]
    fn home_is_local_app_data_on_windows_and_the_data_folder_elsewhere() {
        let data = Path::new("data-folder");
        assert_eq!(agent_home(false, None, data), Some(data.join("menu-agent")));
        assert_eq!(agent_home(false, Some(OsStr::new("ignored")), data), Some(data.join("menu-agent")));
        let local = std::env::temp_dir();
        let expected = local.join("lazymkv").join("menu-agent");
        assert_eq!(agent_home(true, Some(local.as_os_str()), data), Some(expected));
        assert_eq!(agent_home(true, None, data), None);
        assert_eq!(agent_home(true, Some(OsStr::new("")), data), None);
        assert_eq!(agent_home(true, Some(OsStr::new("relative")), data), None);
    }

    #[test]
    fn a_sentence_is_shown_only_as_short_printable_ascii() {
        assert_eq!(shown_sentence("the explorer ran out of time"), "the explorer ran out of time");
        assert_eq!(shown_sentence(&"x".repeat(SENTENCE_MAX)), "x".repeat(SENTENCE_MAX));
        let long = "x".repeat(SENTENCE_MAX + 1);
        for refused in ["a\nb".to_string(), "tab\there".to_string(), "caf\u{e9}".to_string(), long] {
            assert_eq!(shown_sentence(&refused), "(a reason that cannot be shown)", "{refused:?}");
        }
    }

    #[test]
    fn read_user_file_reads_only_a_plain_file_below_its_folder() {
        let scratch = Scratch::new("menu-map-read-user-file");
        let below = scratch.0.join("home");
        let file = scratch.write_path("home/a/b.json", "1234");
        assert_eq!(read_user_file(&below, &file, 4), Ok(b"1234".to_vec()));
        assert_eq!(read_user_file(&below, &file, 3), Err("the file is over its limit"));
        assert_eq!(read_user_file(&below, &below.join("a/missing.json"), 4), Err("the file is not there"));
        assert_eq!(read_user_file(&below, &below.join("a"), 4), Err("the file is not a plain file"));
        assert_eq!(read_user_file(&below, &scratch.write_path("outside.json", "x"), 4),
                   Err("the file does not lie below its folder"));
        let above = below.join("a/../a/b.json");
        assert_eq!(read_user_file(&below, &above, 4), Err("the file does not lie below its folder"));
        scratch.write("home/c", "a file where a folder goes");
        let through = below.join("c/d.json");
        assert_eq!(read_user_file(&below, &through, 4), Err("a part of the file's path is not a real folder"));
    }
}
