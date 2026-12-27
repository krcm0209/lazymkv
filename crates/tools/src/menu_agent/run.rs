//! One disc's run (agent mode step 5, Task 8): the agent's three roles and the map builder's stages in their order,
//! for one disc. `run_disc` checks everything it can before it makes anything (stage `prepare`), then starts the
//! explorer and builds the map from its answer, selects, starts the checker and checks Play itself, starts the reader
//! for the ids in dispute, reads the guard's frames with the worker, confirms, and replays what was checked. Stage
//! `finish`, which also runs after a run that failed after `prepare`, copies every session's logs into the run folder
//! and reads them back before any session folder is removed (the owner's rule of 2026-12-15, SA-15), then removes the
//! job's session folders, unless a copy failed or a session left a process running (R10), and the two copies of the
//! command (SA-16). `prepare`'s last act claims the job's sessions folder, so that no other run uses it (R11).
//! `run.json` is written whole after every stage.
//! Nothing is printed: `on_line` gets the `ROLE` and `STAGE` lines. Neither those lines nor `run.json` hold a label, a
//! reading, a log line or anything an agent wrote; they hold ids, counts, numbers, stage words and fixed sentences.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lazymkv_core::menu::log::{effect_of, parse};
use lazymkv_core::menu::settle::GuardLines;
use lazymkv_platform::{read_plain, write_atomic};
use serde_json::{json, Map, Value};

use super::command::AgentCommands;
use super::guard::{read_guard, GuardEnd};
use super::reader::prepare_reader;
use super::role::{run_role, Bound, RoleEnd, RolePlan, RoleReport};
use crate::menu_build::{
    load_map, script_problem, Build, BuildFailure, BuildStart, CheckerInput, ExplorerInput, SCRIPT_MAX_BYTES,
};
use crate::menu_run::briefs::BriefRole;
use crate::menu_run::command::{Binding, CHECK_RUNS_DEFAULT, COMMAND, EXPLORER_CAP_DEFAULT};
use crate::menu_run::launch::Stopped;
use crate::menu_run::replay::{replay_map, replay_runs, ReplayPlan, LEFT_RUNNING};
use crate::menu_run::rebuild::{kept_copies, uncleaned_sessions, LEFT_OUT_FILE};
use crate::menu_run::runtime::{check_files, read_runtime, Layout, Places, Runtime};
use crate::menu_run::session::{run_session, Pictures, SessionRequest, DISC_NOT_A_FOLDER};
use crate::menu_run::{plain_name, Profile, DISCS_DIR, LAUNCH_NAME, SESSIONS_DIR, SESSION_SECONDS};
use crate::record::ToolCtx;

/// The `form` of `run.json` (SA-15).
pub const RUN_FORM: &str = "lazymkv menu agent run v1";
/// The run's record in the run folder (SA-15).
pub const RUN_FILE: &str = "run.json";
/// The stages of a run, in their order.
pub const STAGES: [&str; 9] =
    ["prepare", "explore", "select", "check", "third-reading", "guard", "confirm", "replay", "finish"];

/// The map folder in the run folder.
const MAP_DIR: &str = "map";
/// The explorer's role folder in the run folder.
const EXPLORER_DIR: &str = "explorer";
/// The checker's role folder in the run folder.
const CHECKER_DIR: &str = "checker";
/// The reader's role folder in the run folder.
const READER_DIR: &str = "reader";
/// A role's work folder in its role folder.
const WORK_DIR: &str = "work";
/// A bound role's command folder in its role folder.
const CMD_DIR: &str = "cmd";
/// The guard's folder in the run folder.
const GUARD_DIR: &str = "guard";
/// The worker's list of frames in the guard's folder.
const GUARD_LIST: &str = "frames.txt";
/// The copies of the sessions' logs in the run folder.
const LOGS_DIR: &str = "sessions";
/// The explorer's sessions below `ROOT/run/JOB`.
const EXPLORER_FOLDER: &str = "explorer-1";
/// The checker's sessions below `ROOT/run/JOB`.
const CHECKER_FOLDER: &str = "checker-1";
/// Play's checks below `ROOT/run/JOB` (SA-12).
const PLAY_FOLDER: &str = "play";
/// The replays below `ROOT/run/JOB`.
const REPLAY_FOLDER: &str = "replay-1";
/// The id of Play.
const PLAY: &str = "play";
/// The files of a session folder that are copied into the run folder (SA-15).
const LOG_FILES: [&str; 4] = ["log.txt", "script.txt", "stdout.txt", LAUNCH_NAME];
/// The most bytes of one session file that are copied: 64 MiB (SA-15).
const LOG_COPY_MAX: u64 = 64 * 1024 * 1024;

/// The run folder path is not a full path (R7).
const RUN_RELATIVE: &str = "the run folder is not a full path";
/// The run folder exists already.
const RUN_EXISTS: &str = "the run folder exists";
/// A job, disc or slug that is not a plain name.
const NOT_PLAIN: &str = "a name of the run is not a plain name";
/// A date that is not `YYYY-MM-DD`.
const BAD_DATE: &str = "the date is not of the form YYYY-MM-DD";
/// A runtime whose files differ from their hashes.
const RUNTIME_CHANGED: &str = "the runtime's files changed";
/// `ROOT/run/JOB` exists already.
const JOB_TAKEN: &str = "the job has sessions already";
/// The program to bind is not a plain file.
const PROGRAM_NOT_FILE: &str = "the program is not a plain file";
/// An error of the file system in the run's own folder.
const RUN_UNWRITABLE: &str = "the run folder cannot be written";
/// `run_role` refused before the start (R6): its own text is not kept.
const ROLE_NOT_RUN: &str = "the role cannot be run";
/// The disc's time stop (SA-4).
const DISC_TIME: &str = "the disc's time stop";
/// The cancel.
const CANCELLED: &str = "cancelled";
/// A failure of the builder whose reason is not one of its fixed sentences.
const BUILD_FAILED: &str = "the build failed";
/// A refusal of the replayer.
const REPLAY_FAILED: &str = "the replay failed";
/// A frame the reader's work folder could not take.
const READER_FRAME: &str = "a frame picture does not read";
/// The worker could not be started on the guard's frames (SA-13).
const GUARD_FAILED: &str = "text recognition failed";
/// The reason of a run that went through every stage.
const DONE: &str = "done";

/// The builder's sentences without a part filled in.
const BUILD_SENTENCES: [&str; 17] = [
    "the explorer's answer cannot be read",
    "the explorer's answer is not of its form",
    "the checker's answer cannot be read",
    "the checker's answer is not of its form",
    "the reader's answer cannot be read",
    "the reader's answer is not of its form",
    "the sessions folder is missing",
    "the explorer's sessions folder is missing",
    "the stages are out of order",
    "a choice of the map has no id",
    "the map's choices are not a list",
    "the map folder could not be made",
    "the map folder already exists",
    "the map file could not be written",
    "the map file cannot be read",
    "the map file is not JSON",
    "a staging folder could not be made",
];

/// The builder's sentences with parts, each part a slot of one kind: `{id}` an id (`play`, or `c` and three digits),
/// `{ids}` one or more ids separated by `, `, `{session}` an explorer's session name (`e` and three digits),
/// `{staged}` an id or `start`, `{count}` digits, `{kind}` an error's kind (ASCII letters, a capital first), which only
/// the sentence of a map that could not be saved has.
const BUILD_TEMPLATES: [&str; 25] = [
    "the new map does not validate ({count} problem)",
    "the new map does not validate ({count} problems)",
    "the map does not validate ({count} problem)",
    "the map does not validate ({count} problems)",
    "the merged map does not validate ({count} problem)",
    "the merged map does not validate ({count} problems)",
    "session {session} is outside the sessions folder",
    "the script of session {session} cannot be read",
    "the script of {staged} could not be staged",
    "the label picture of {id} could not be made",
    "no choice with id {ids}",
    "thirds names {ids}, which checks does not hold",
    "guard names {ids}, which checks does not hold",
    "the check of {id} has no checker's row",
    "the check session of {id} is outside the sessions folder",
    "{id} and {id} name one check session",
    "the check of {id} has no known level",
    "nothing to replay with id {ids}",
    "a replay session of {id} is outside the sessions folder",
    "a replay session is named more than once (by {id})",
    "a replay session is named more than once (by {id} and {id})",
    "the check session of {id} is inside the explorer's folder",
    "a replay session of {id} is inside the explorer's folder",
    "a replay session of {id} is also a check session",
    "the map could not be saved ({kind})",
];

/// The time stops and counts of one run (SA-4).
#[derive(Debug, Clone)]
pub struct RunLimits {
    /// The explorer's sessions: 150.
    pub explorer_sessions: u32,
    /// The explorer's time stop: 5,400 s.
    pub explorer: Duration,
    /// The checker's time stop: 3,600 s.
    pub checker: Duration,
    /// The reader's time stop: 900 s.
    pub reader: Duration,
    /// The disc's time stop: 10,800 s.
    pub disc: Duration,
    /// The replays of each checked entry: 3.
    pub replay_runs: u32,
}

impl Default for RunLimits {
    /// The limits of question 2 (SA-4).
    fn default() -> RunLimits {
        RunLimits {
            explorer_sessions: EXPLORER_CAP_DEFAULT,
            explorer: Duration::from_secs(5_400),
            checker: Duration::from_secs(3_600),
            reader: Duration::from_secs(900),
            disc: Duration::from_secs(10_800),
            replay_runs: 3,
        }
    }
}

/// One disc's run (SA-1, SA-18, SA-19).
pub struct RunPlan<'a> {
    /// The run folder, a full path: it must not exist, its parent must.
    pub run: &'a Path,
    /// The runtime file.
    pub runtime: &'a Path,
    /// The launcher, the work folder and Java's home, which a runtime file of the second form needs; `None` for one of
    /// the first form, which names its own.
    pub places: Option<&'a Places>,
    /// The version of the Java in `places`.
    pub java_version: Option<&'a str>,
    /// The disc tree's plain name below `ROOT/disc`.
    pub disc: &'a str,
    /// The job's plain name below `ROOT/run`; `ROOT/run/JOB` must not exist.
    pub job: &'a str,
    /// The disc's slug for the map, a plain name.
    pub slug: &'a str,
    /// The disc's ID hash for the map, if known.
    pub disc_id_sha1: Option<&'a str>,
    /// The disc's listing signature for the map, if known.
    pub listing_sig: Option<&'a str>,
    /// `YYYY-MM-DD`, into the map's `made`.
    pub date: &'a str,
    /// The player's profile of every session and of the map (SA-19).
    pub profile: Profile,
    /// The user's agent command of each role.
    pub commands: &'a AgentCommands,
    /// The program bound as `lazymkv-menu`.
    pub program: &'a Path,
    /// The text recognition worker, `lazymkv-ocr`.
    pub worker: &'a Path,
    /// The time stops and counts.
    pub limits: RunLimits,
    /// True to leave the job's session folders after their logs are copied.
    pub keep_sessions: bool,
    /// Variables handed to each role's agent on top of `agent_env`'s. A pair whose name equals one of `agent_env`'s
    /// without regard to ASCII case is left out.
    pub env: &'a [(String, String)],
}

/// How a run ended: `ok`, the stage it ended at (`finish`, or `select` for a menu that ends there well, or the stage
/// that failed) and the reason (`done`, the builder's early reason, or a fixed sentence) (SA-5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEnd {
    /// True when the run ended well.
    pub ok: bool,
    /// The stage the run ended at.
    pub stage: &'static str,
    /// Why, in fixed words.
    pub reason: String,
}

/// Runs one disc (SA-1 to SA-19): see the module's comment. The disc's clock starts here.
pub fn run_disc(ctx: &ToolCtx, plan: &RunPlan, on_line: &mut dyn FnMut(&str)) -> RunEnd {
    let start = Instant::now();
    run_disc_with(ctx, plan, on_line, &|| start.elapsed())
}

/// `run_disc` with the disc's clock given as the time passed since the run began, so that a test can end the disc's
/// time at a stage of its choice without waiting for it.
#[doc(hidden)]
pub fn run_disc_with(
    ctx: &ToolCtx,
    plan: &RunPlan,
    on_line: &mut dyn FnMut(&str),
    elapsed: &dyn Fn() -> Duration,
) -> RunEnd {
    let rt = match prepare(plan) {
        Ok(rt) => rt,
        Err(reason) => return RunEnd { ok: false, stage: "prepare", reason: reason.to_string() },
    };
    if fs::create_dir(plan.run).is_err() {
        return RunEnd { ok: false, stage: "prepare", reason: RUN_UNWRITABLE.to_string() };
    }
    if !claim_job(&rt, plan.job) {
        // As prepare's other refusals: nothing of this run is left, and nothing of another's is touched.
        let _ = fs::remove_dir(plan.run);
        return RunEnd { ok: false, stage: "prepare", reason: JOB_TAKEN.to_string() };
    }
    let mut run = Run { ctx, plan, rt, on_line, elapsed, record: Record::default(), printed: 0 };
    let outcome = run.save("prepare").and_then(|()| run.stages());
    run.finish(outcome)
}

/// Stage 1's refusals, before anything is made: each a fixed sentence.
fn prepare(plan: &RunPlan) -> Result<Runtime, String> {
    if !plan.run.is_absolute() {
        return Err(RUN_RELATIVE.to_string());
    }
    if fs::symlink_metadata(plan.run).is_ok() {
        return Err(RUN_EXISTS.to_string());
    }
    if ![plan.job, plan.disc, plan.slug].into_iter().all(plain_name) {
        return Err(NOT_PLAIN.to_string());
    }
    if !is_date(plan.date) {
        return Err(BAD_DATE.to_string());
    }
    let rt = read_runtime(plan.runtime, plan.places)?;
    check_files(&rt).map_err(|_| RUNTIME_CHANGED.to_string())?;
    let discs = rt.work.join(DISCS_DIR);
    if !real_folder(&discs) || !real_folder(&discs.join(plan.disc)) {
        return Err(DISC_NOT_A_FOLDER.to_string());
    }
    if fs::symlink_metadata(rt.work.join(SESSIONS_DIR).join(plan.job)).is_ok() {
        return Err(JOB_TAKEN.to_string());
    }
    plan.commands.check()?;
    if !fs::metadata(plan.program).is_ok_and(|meta| meta.is_file()) {
        return Err(PROGRAM_NOT_FILE.to_string());
    }
    Ok(rt)
}

/// Stage 1's last act (R11): makes the job's sessions folder `ROOT/run/JOB` new, `ROOT/run` first when it is missing,
/// so that a second run of the same job is refused in its own stage 1 while this one runs. False when `ROOT/run` is
/// not a real folder or `ROOT/run/JOB` cannot be made new.
fn claim_job(rt: &Runtime, job: &str) -> bool {
    let runs = rt.work.join(SESSIONS_DIR);
    if fs::create_dir(&runs).is_err_and(|error| error.kind() != io::ErrorKind::AlreadyExists) {
        return false;
    }
    real_folder(&runs) && fs::create_dir(runs.join(job)).is_ok()
}

/// True for `YYYY-MM-DD` in ASCII digits.
pub(crate) fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// True when `path` is a folder and not a link.
fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// Why a stage stopped the run.
struct Stop {
    stage: &'static str,
    reason: String,
}

fn stop(stage: &'static str, reason: &str) -> Stop {
    Stop { stage, reason: reason.to_string() }
}

/// What `run.json` holds besides the plan's own words (SA-15).
#[derive(Default)]
struct Record {
    status: &'static str,
    stage: &'static str,
    reason: Option<String>,
    roles: Map<String, Value>,
    lines: Vec<String>,
    play_checks: u32,
    replay_sessions: u32,
    logs_kept: Option<bool>,
    sessions_removed: Option<bool>,
    /// A session left a process running: Play's check, a replay, or a role made void by it (R10). Also a role whose
    /// state could not be closed or read after it, so that a session of it may still be running (SB-24).
    process_left: bool,
}

/// A run in progress.
struct Run<'r> {
    ctx: &'r ToolCtx<'r>,
    plan: &'r RunPlan<'r>,
    rt: Runtime,
    on_line: &'r mut dyn FnMut(&str),
    elapsed: &'r dyn Fn() -> Duration,
    record: Record,
    /// The builder's lines already given to `on_line`.
    printed: usize,
}

impl Run<'_> {
    /// Stages 2 to 8, in order: the stage the run ended well at and its reason, or why it stopped.
    fn stages(&mut self) -> Result<(&'static str, String), Stop> {
        self.begin("explore")?;
        let mut build = self.explore()?;

        self.begin("select")?;
        let ended = build.select().map_err(|failure| self.build_stop("select", failure))?;
        self.done("select", &build)?;
        if let Some(reason) = ended {
            return Ok(("select", reason.to_string()));
        }

        self.begin("check")?;
        self.check(&mut build)?;
        self.done("check", &build)?;

        self.begin("third-reading")?;
        self.third_reading(&mut build)?;
        self.done("third-reading", &build)?;

        self.begin("guard")?;
        let lines = self.guard(&build)?;
        self.done("guard", &build)?;

        self.begin("confirm")?;
        let checked = build.confirm(&lines).map_err(|failure| self.build_stop("confirm", failure))?;
        self.done("confirm", &build)?;

        self.begin("replay")?;
        if checked.is_empty() {
            // Nothing to replay: the builder still gives its line, as `build_all` does, and writes nothing.
            build.replay(&BTreeMap::new()).map_err(|failure| self.build_stop("replay", failure))?;
        } else {
            self.replay(&mut build, &checked)?;
        }
        self.done("replay", &build)?;
        Ok(("finish", DONE.to_string()))
    }

    /// Before a stage: the record names it, and a cancel or a disc whose time is over stops the run there.
    fn begin(&mut self, stage: &'static str) -> Result<(), Stop> {
        self.record.stage = stage;
        match self.interrupted() {
            Some(reason) => Err(stop(stage, reason)),
            None => Ok(()),
        }
    }

    /// `cancelled` when the cancel was given, else the disc's time stop when its time is over.
    fn interrupted(&self) -> Option<&'static str> {
        if self.ctx.cancel.is_cancelled() {
            Some(CANCELLED)
        } else if self.disc_over() {
            Some(DISC_TIME)
        } else {
            None
        }
    }

    fn disc_over(&self) -> bool {
        (self.elapsed)() >= self.plan.limits.disc
    }

    /// After a stage: the builder's new lines are given out and `run.json` is written.
    fn done(&mut self, stage: &'static str, build: &Build) -> Result<(), Stop> {
        self.take_lines(build.lines());
        self.save(stage)
    }

    /// Gives `on_line` each of `lines` not given yet, as `STAGE <line>`, and keeps them for the record.
    fn take_lines(&mut self, lines: &[String]) {
        for line in lines.iter().skip(self.printed) {
            (self.on_line)(&format!("STAGE {line}"));
        }
        self.printed = self.printed.max(lines.len());
        self.record.lines = lines.to_vec();
    }

    /// The builder's failure at `stage`: its lines are taken, and its reason kept only when it is one of its fixed
    /// sentences.
    fn build_stop(&mut self, stage: &'static str, failure: BuildFailure) -> Stop {
        self.take_lines(&failure.lines);
        let reason = if builder_sentence(&failure.reason) { failure.reason.as_str() } else { BUILD_FAILED };
        stop(stage, reason)
    }

    /// Writes `run.json` whole at `stage` (SA-15).
    fn save(&mut self, stage: &'static str) -> Result<(), Stop> {
        self.record.stage = stage;
        if self.record.status.is_empty() {
            self.record.status = "running";
        }
        let bytes = serde_json::to_vec_pretty(&self.record_value()).map_err(|_| stop(stage, RUN_UNWRITABLE))?;
        write_atomic(&self.plan.run.join(RUN_FILE), &bytes).map_err(|_| stop(stage, RUN_UNWRITABLE))
    }

    /// `run.json`'s form: only ids, counts, numbers, stage words and fixed sentences (SA-15).
    fn record_value(&self) -> Value {
        let limits = &self.plan.limits;
        let record = &self.record;
        json!({
            "form": RUN_FORM,
            "status": record.status,
            "stage": record.stage,
            "reason": record.reason,
            "date": self.plan.date,
            "disc": self.plan.disc,
            "job": self.plan.job,
            "limits": {
                "explorer_sessions": limits.explorer_sessions,
                "explorer_seconds": limits.explorer.as_secs_f64(),
                "checker_seconds": limits.checker.as_secs_f64(),
                "reader_seconds": limits.reader.as_secs_f64(),
                "disc_seconds": limits.disc.as_secs_f64(),
                "replay_runs": limits.replay_runs,
            },
            "roles": record.roles,
            "lines": record.lines,
            "play_checks": record.play_checks,
            "replay_sessions": record.replay_sessions,
            "logs_kept": record.logs_kept,
            "sessions_removed": record.sessions_removed,
            "process_left": record.process_left,
        })
    }

    /// The job's sessions folder, `ROOT/run/JOB`, as the runtime spells its root.
    fn sessions_dir(&self) -> PathBuf {
        self.rt.work.join(SESSIONS_DIR).join(self.plan.job)
    }

    /// Makes the role folder `name` in the run folder.
    fn make(&self, stage: &'static str, name: &str) -> Result<PathBuf, Stop> {
        let dir = self.plan.run.join(name);
        fs::create_dir(&dir).map_err(|_| stop(stage, RUN_UNWRITABLE))?;
        Ok(dir)
    }

    /// What a bound role's sessions are played with: the run's runtime, disc, job and profile, the briefs' seconds.
    fn binding(&self, folder: &str, dir: &Path) -> Binding {
        Binding {
            runtime: self.plan.runtime.to_path_buf(),
            disc: self.plan.disc.to_string(),
            job: self.plan.job.to_string(),
            folder: folder.to_string(),
            work: dir.join(WORK_DIR),
            profile: self.plan.profile.clone(),
            maxsec: SESSION_SECONDS,
            places: self.plan.places.cloned(),
        }
    }

    /// One role in its folder `dir`: its cap is the smaller of `own` and what is left of the disc's time (SA-4). The
    /// accepted answer, or the stop: the role's own sentence when it is void (SA-5), but `the disc's time stop` when
    /// the role was ended at its time stop and that stop was what was left of the disc's time; `the role cannot be
    /// run` when `run_role` gave an error (R6), which is recorded and printed as the role's end too.
    fn role(
        &mut self,
        stage: &'static str,
        role: BriefRole,
        dir: &Path,
        own: Duration,
        bound: Option<Bound>,
    ) -> Result<(PathBuf, RoleReport), Stop> {
        let cap = own.min(self.plan.limits.disc.saturating_sub((self.elapsed)()));
        let cancel = || self.ctx.cancel.is_cancelled();
        let plan = RolePlan { role, dir, command: self.plan.commands.of(role), cap, bound, env: self.plan.env };
        let word = role_word(role);
        let Ok(report) = run_role(&self.rt, self.ctx.guard, &cancel, &plan) else {
            // Nothing more is known of the role: its error's own text is not kept (R6).
            let unknown = Value::Null;
            self.record.roles.insert(
                word.to_string(),
                json!({
                    "seconds": unknown, "exit": unknown, "stopped": unknown, "cut": unknown, "streams_open": unknown,
                    "waited": unknown, "sessions": unknown, "used": unknown, "end": ROLE_NOT_RUN,
                }),
            );
            (self.on_line)(&format!("ROLE {word} seconds=0 sessions=0 end=void"));
            return Err(stop(stage, ROLE_NOT_RUN));
        };
        let (end, short) = match &report.end {
            RoleEnd::Answer(_) => ("answer", "answer"),
            RoleEnd::Void(reason) => (*reason, "void"),
        };
        let stopped = match report.stopped {
            Stopped::No => "no",
            Stopped::Time => "time",
            Stopped::Cancel => "cancel",
        };
        self.record.roles.insert(
            word.to_string(),
            json!({
                "seconds": tenths(report.seconds),
                "exit": report.exit,
                "stopped": stopped,
                "cut": report.cut,
                "streams_open": report.streams_open,
                "waited": tenths(report.waited),
                "sessions": report.sessions,
                "used": report.used,
                "end": end,
            }),
        );
        let seconds = report.seconds.max(0.0).round() as u64;
        (self.on_line)(&format!("ROLE {word} seconds={seconds} sessions={} end={short}", report.sessions));
        // SB-24: a session of the role may still be writing its folder, whatever sentence ended the role.
        if report.unsettled {
            self.record.process_left = true;
        }
        match &report.end {
            RoleEnd::Answer(answer) => Ok((answer.clone(), report)),
            RoleEnd::Void(reason) => {
                let cut_by_disc = report.stopped == Stopped::Time && cap < own;
                Err(stop(stage, if cut_by_disc { DISC_TIME } else { reason }))
            }
        }
    }

    /// Stage 2: the explorer, then the map made from its answer (SA-18).
    fn explore(&mut self) -> Result<Build, Stop> {
        let dir = self.make("explore", EXPLORER_DIR)?;
        let bound = Bound {
            program: self.plan.program,
            binding: self.binding(EXPLORER_FOLDER, &dir),
            limit: self.plan.limits.explorer_sessions,
            map: None,
            entries: &[],
        };
        let own = self.plan.limits.explorer;
        let (answer, _) = self.role("explore", BriefRole::Explorer, &dir, own, Some(bound))?;
        let sessions = self.sessions_dir();
        let explorer = ExplorerInput { folder: EXPLORER_FOLDER.to_string(), answer };
        let start = BuildStart {
            slug: self.plan.slug,
            disc_id_sha1: self.plan.disc_id_sha1,
            listing_sig: self.plan.listing_sig,
            made: self.made(),
            sessions: &sessions,
            explorer: &explorer,
        };
        let build = Build::explore(start, &self.plan.run.join(MAP_DIR));
        let build = build.map_err(|failure| self.build_stop("explore", failure))?;
        self.done("explore", &build)?;
        Ok(build)
    }

    /// The map's `made` (SA-18).
    fn made(&self) -> Value {
        let driver = self.rt.files.get(&self.rt.driver);
        json!({
            "by": "agent-explorer",
            "checked_by": "agent-checker",
            "date": self.plan.date,
            "driver_sha256": driver,
            "libbluray": self.rt.libbluray,
            "java": self.plan.java_version,
            "profile": self.plan.profile.to_value(),
        })
    }

    /// Stage 4: the checker for the entries (none: no checker), Play's check (SA-12), and the builder's check with each
    /// id's last session.
    fn check(&mut self, build: &mut Build) -> Result<(), Stop> {
        let entries = build.check_entries().map_err(|failure| self.build_stop("check", failure))?;
        let mut sessions: BTreeMap<String, String> = BTreeMap::new();
        let mut answer = None;
        if !entries.is_empty() {
            let dir = self.make("check", CHECKER_DIR)?;
            let map = self.plan.run.join(MAP_DIR);
            let bound = Bound {
                program: self.plan.program,
                binding: self.binding(CHECKER_FOLDER, &dir),
                limit: CHECK_RUNS_DEFAULT,
                map: Some(&map),
                entries: &entries,
            };
            let own = self.plan.limits.checker;
            let (accepted, report) = self.role("check", BriefRole::Checker, &dir, own, Some(bound))?;
            answer = Some(accepted);
            sessions.extend(report.checks);
        }
        if let Some(play) = self.play_check()? {
            sessions.insert(PLAY.to_string(), play);
        }
        build.check(&CheckerInput { answer, sessions }).map_err(|failure| self.build_stop("check", failure))
    }

    /// Play's check (SA-12): the map's Play script played as `play/v-play-1`, and as `play/v-play-2` only when the
    /// first did not run or its log gives no effect; no picture is kept. The last session that ran, or none (a map
    /// whose Play script cannot be read is not checked). A cancel or the disc's time stop during it stops the run; a
    /// session that left a process running stops it too (FR-14), and is recorded first, also when a cancel or the
    /// disc's time stop ended the check (R10).
    fn play_check(&mut self) -> Result<Option<String>, Stop> {
        let map_dir = self.plan.run.join(MAP_DIR);
        let Ok(map) = load_map(&map_dir) else { return Ok(None) };
        let script = map.get("play").and_then(|play| play.get("script")).and_then(Value::as_str);
        if script_problem(&map_dir, script).is_some() {
            return Ok(None);
        }
        let Ok(bytes) = read_plain(&map_dir.join(script.unwrap_or_default()), SCRIPT_MAX_BYTES) else {
            return Ok(None);
        };
        let mut last = None;
        for k in 1..=2 {
            if let Some(reason) = self.interrupted() {
                return Err(stop("check", reason));
            }
            let name = format!("{PLAY_FOLDER}/v-play-{k}");
            let session = format!("{}/{name}", self.plan.job);
            let req = SessionRequest {
                disc: self.plan.disc,
                session: &session,
                script: &bytes,
                profile: &self.plan.profile,
                maxsec: SESSION_SECONDS,
                pictures: Pictures::Drop,
            };
            let cancel = || self.interrupted().is_some();
            let end = run_session(&self.rt, self.ctx.guard, &cancel, &req);
            if end.as_ref().is_ok_and(|end| end.left >= 1) {
                self.record.process_left = true;
            }
            if let Some(reason) = self.interrupted() {
                return Err(stop("check", reason));
            }
            let Ok(end) = end else { continue };
            self.record.play_checks += 1;
            if end.left >= 1 {
                return Err(stop("check", LEFT_RUNNING));
            }
            if end.replaced || !end.ran {
                continue;
            }
            last = Some(name);
            if effect_of(&parse(&end.log)).is_ok() {
                break;
            }
        }
        Ok(last)
    }

    /// Stage 5: the reader for the ids in dispute, with their pictures in its work folder, and the third readings.
    fn third_reading(&mut self, build: &mut Build) -> Result<(), Stop> {
        const STAGE: &str = "third-reading";
        let frames = build.disputed().map_err(|failure| self.build_stop(STAGE, failure))?;
        let answer = if frames.is_empty() {
            None
        } else {
            let dir = self.make(STAGE, READER_DIR)?;
            prepare_reader(&dir.join(WORK_DIR), &frames).map_err(|error| {
                let frame = error.kind() == io::ErrorKind::InvalidInput || error.to_string() == READER_FRAME;
                stop(STAGE, if frame { READER_FRAME } else { RUN_UNWRITABLE })
            })?;
            let own = self.plan.limits.reader;
            let (accepted, _) = self.role(STAGE, BriefRole::Reader, &dir, own, None)?;
            Some(accepted)
        };
        build.third_readings(answer.as_deref()).map_err(|failure| self.build_stop(STAGE, failure))
    }

    /// Stage 6: the guard's frames read by the worker (SA-13, SA-14). A worker that cannot be started is `text
    /// recognition failed`; the guard's folder that cannot be made or written is the run folder's fault.
    fn guard(&mut self, build: &Build) -> Result<BTreeMap<String, GuardLines>, Stop> {
        let frames = build.guard_frames().map_err(|failure| self.build_stop("guard", failure))?;
        let dir = self.plan.run.join(GUARD_DIR);
        match read_guard(self.ctx, self.plan.worker, &frames, &dir) {
            Ok(GuardEnd::Lines(lines)) => Ok(lines),
            Ok(GuardEnd::Failed(reason)) => Err(stop("guard", reason)),
            Err(_) => {
                let listed = fs::symlink_metadata(dir.join(GUARD_LIST)).is_ok_and(|meta| meta.is_file());
                Err(stop("guard", if listed { GUARD_FAILED } else { RUN_UNWRITABLE }))
            }
        }
    }

    /// Stage 8: the checked ids replayed as `replay-1`, then the runs given to the builder. A replay that the cancel
    /// or the disc's time stop cut is not applied. A replay that ended because a session left a process running is
    /// recorded so (R10) and stops the run with that sentence; any other refusal is `the replay failed`.
    fn replay(&mut self, build: &mut Build, checked: &[String]) -> Result<(), Stop> {
        let map_dir = self.plan.run.join(MAP_DIR);
        let plan = ReplayPlan {
            map_dir: &map_dir,
            disc: self.plan.disc,
            job: self.plan.job,
            folder: REPLAY_FOLDER,
            only: Some(checked),
            runs: self.plan.limits.replay_runs,
            maxsec: SESSION_SECONDS,
        };
        let cancel = || self.interrupted().is_some();
        let replayed = replay_map(&self.rt, self.ctx.guard, &cancel, &plan);
        self.record.replay_sessions = count_folders(&self.sessions_dir().join(REPLAY_FOLDER));
        let left = replayed.as_ref().is_err_and(|reason| reason == LEFT_RUNNING);
        if left {
            self.record.process_left = true;
        }
        if let Some(reason) = self.interrupted() {
            return Err(stop("replay", reason));
        }
        let entries = replayed.map_err(|_| stop("replay", if left { LEFT_RUNNING } else { REPLAY_FAILED }))?;
        build.replay(&replay_runs(&entries)).map_err(|failure| self.build_stop("replay", failure))
    }

    /// Stage 9 (SA-15, SA-16): the logs copied and read back, then, unless `keep_sessions`, a copy failed or a session
    /// left a process running (R10), the job's session folders removed, then the two copies of the command, each only
    /// through folders of the run folder proven real (not links); `run.json` gets its last form.
    fn finish(mut self, outcome: Result<(&'static str, String), Stop>) -> RunEnd {
        let job = self.sessions_dir();
        let (kept, unwritable) = copy_logs(&self.rt, self.plan.job, self.plan.run);
        let keep = self.plan.keep_sessions || self.record.process_left;
        let removed = kept && !keep && remove_job(&job, &self.rt.work.join(SESSIONS_DIR));
        let copy = format!("{COMMAND}{}", std::env::consts::EXE_SUFFIX);
        for role in [EXPLORER_DIR, CHECKER_DIR] {
            let (role_dir, cmd) = (self.plan.run.join(role), self.plan.run.join(role).join(CMD_DIR));
            if !real_folder(&role_dir) || !real_folder(&cmd) {
                continue;
            }
            let program = cmd.join(&copy);
            if fs::symlink_metadata(&program).is_ok() {
                let _ = fs::remove_file(&program);
            }
        }
        let mut end = match outcome {
            Ok((stage, reason)) => RunEnd { ok: true, stage, reason },
            Err(Stop { stage, reason }) => RunEnd { ok: false, stage, reason },
        };
        if end.ok && unwritable {
            end = RunEnd { ok: false, stage: "finish", reason: RUN_UNWRITABLE.to_string() };
        }
        self.record.logs_kept = Some(kept);
        self.record.sessions_removed = Some(removed);
        self.record.status = if end.ok { "ok" } else { "failed" };
        self.record.reason = Some(end.reason.clone());
        if self.save(end.stage).is_err() && end.ok {
            end = RunEnd { ok: false, stage: "finish", reason: RUN_UNWRITABLE.to_string() };
            self.record.status = "failed";
            self.record.reason = Some(end.reason.clone());
            let _ = self.save(end.stage);
        }
        end
    }
}

/// The role's word in the record and the lines.
fn role_word(role: BriefRole) -> &'static str {
    match role {
        BriefRole::Explorer => "explorer",
        BriefRole::Checker => "checker",
        BriefRole::Reader => "reader",
    }
}

/// Seconds to a tenth.
fn tenths(seconds: f64) -> f64 {
    (seconds * 10.0).round() / 10.0
}

/// The real folders directly in `dir`; 0 when it cannot be listed.
fn count_folders(dir: &Path) -> u32 {
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    entries.filter_map(Result::ok).filter(|entry| real_folder(&entry.path())).count() as u32
}

/// True when `reason` is one of the builder's fixed sentences: one of `BUILD_SENTENCES`, or one of `BUILD_TEMPLATES`
/// with each slot filled by a part of its own kind. Anything else is `the build failed` to the caller.
fn builder_sentence(reason: &str) -> bool {
    BUILD_SENTENCES.contains(&reason) || BUILD_TEMPLATES.iter().any(|template| fits(template, reason))
}

/// True when `text` is `template` with each slot (`{id}`, `{ids}`, `{session}`, `{staged}`, `{count}`, `{kind}`)
/// filled by a part that `slot_ok` takes for it; each part ends where the template's next words first follow it.
fn fits(template: &str, text: &str) -> bool {
    let mut template = template;
    let mut rest = text;
    while let Some(open) = template.find('{') {
        let Some(after) = rest.strip_prefix(&template[..open]) else { return false };
        let Some(close) = template[open..].find('}') else { return false };
        let slot = &template[open + 1..open + close];
        template = &template[open + close + 1..];
        let words = template.split('{').next().unwrap_or_default();
        let end = if template.is_empty() {
            Some(after.len())
        } else if words.is_empty() {
            None
        } else {
            after.find(words)
        };
        let Some(end) = end else { return false };
        if !slot_ok(slot, &after[..end]) {
            return false;
        }
        rest = &after[end..];
    }
    rest == template
}

/// True when `part` is of the slot's kind (see `BUILD_TEMPLATES`).
fn slot_ok(slot: &str, part: &str) -> bool {
    let numbered = |part: &str, first: u8| {
        let bytes = part.as_bytes();
        bytes.len() == 4 && bytes[0] == first && bytes[1..].iter().all(u8::is_ascii_digit)
    };
    let id = |part: &str| part == PLAY || numbered(part, b'c');
    let letters = |part: &str| part.as_bytes().first().is_some_and(u8::is_ascii_uppercase);
    match slot {
        "id" => id(part),
        "ids" => part.split(", ").all(id),
        "session" => numbered(part, b'e'),
        "staged" => part == "start" || id(part),
        "count" => !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()),
        "kind" => letters(part) && part.bytes().all(|byte| byte.is_ascii_alphabetic()),
        _ => false,
    }
}

/// How one file's copy went.
enum Copied {
    /// Copied, read back and equal.
    Done,
    /// Not there: skipped.
    Absent,
    /// The session's file could not be read as a plain file.
    Unreadable,
    /// The run folder could not take the copy, or it did not read back equal.
    Unwritable,
}

/// Copies the `LOG_FILES` of every session folder `JOB/FOLDER/SESSION` into `RUN/sessions/FOLDER/SESSION` (SA-15):
/// each read through `read_plain` (at most 64 MiB), written new, read back and compared; an absent file is skipped.
/// Each folder of the copies is made new by this call (`create_dir`, never through something that exists) and proven
/// a real folder again before a file is written in it, so a link planted in the run folder is never written through:
/// such a folder is a copy that failed. Gives (every session's files were kept, the run folder could not be written).
/// A job folder that does not exist keeps nothing and loses nothing; one that is not a real folder, and an entry of it
/// or of a role's folder that is not a real folder, count as files that could not be copied, so nothing is removed.
///
/// With a runtime of the second form a session's files are taken from the runner's copy under `WORK/kept` when there is
/// one, also when the session folder itself is gone, and a folder that holds `left-out.txt` counts as one whose files
/// were not all kept, as does a `WORK/kept` that cannot be listed or a list `uncleaned.txt` that cannot be read.
///
/// `launch.txt` is the runner's own file only in that copy and in a session folder that was rebuilt, which is one the
/// list does not name. Anywhere else, and in the first form, a file of that name is the disc's program's own: it is
/// neither copied nor counted.
fn copy_logs(rt: &Runtime, job: &str, run: &Path) -> (bool, bool) {
    let v2 = rt.layout == Layout::V2;
    let (mut kept, mut unwritable) = (true, false);
    let listed = if v2 { kept_copies(&rt.work, job) } else { Ok(BTreeMap::new()) };
    let mut copies = listed.unwrap_or_else(|_| {
        kept = false;
        BTreeMap::new()
    });
    let noted = if v2 { uncleaned_sessions(&rt.work) } else { Ok(BTreeSet::new()) };
    kept &= noted.is_ok();
    let job_name = job;
    let job = rt.work.join(SESSIONS_DIR).join(job);
    let mut sources: Vec<(OsString, OsString, PathBuf)> = Vec::new();
    match fs::symlink_metadata(&job) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Ok(meta) if meta.is_dir() => {
            let Ok(folders) = fs::read_dir(&job) else { return (false, false) };
            for folder in folders {
                let Some((folder_name, folder)) = real_entry(folder) else {
                    kept = false;
                    continue;
                };
                let Ok(sessions) = fs::read_dir(&folder) else {
                    kept = false;
                    continue;
                };
                for session in sessions {
                    match real_entry(session) {
                        Some((name, session)) => sources.push((folder_name.clone(), name, session)),
                        None => kept = false,
                    }
                }
            }
        }
        _ => return (false, false),
    }
    // With each source, whether a `launch.txt` there is the runner's.
    let mut sources: Vec<(OsString, OsString, PathBuf, bool)> = sources
        .into_iter()
        .map(|(folder, session, source)| {
            let names = folder.to_str().zip(session.to_str());
            let copy = names.and_then(|(folder, session)| copies.remove(&(folder.into(), session.into())));
            if let Some(copy) = copy {
                return (folder, session, copy, true);
            }
            let rebuilt = v2
                && names.zip(noted.as_ref().ok()).is_some_and(|((folder, session), noted)| {
                    !noted.contains(&format!("{job_name}/{folder}/{session}"))
                });
            (folder, session, source, rebuilt)
        })
        .collect();
    sources.extend(copies.into_iter().map(|((folder, session), copy)| (folder.into(), session.into(), copy, true)));
    let to = run.join(LOGS_DIR);
    let mut made = MadeFolders::default();
    for (folder, session, source, own_launch) in sources {
        if v2 && fs::symlink_metadata(source.join(LEFT_OUT_FILE)).is_ok() {
            kept = false;
        }
        let levels = [to.clone(), to.join(&folder), to.join(&folder).join(&session)];
        for name in LOG_FILES.into_iter().filter(|name| own_launch || *name != LAUNCH_NAME) {
            match copy_one(&source.join(name), &levels, &mut made, name) {
                Copied::Done | Copied::Absent => {}
                Copied::Unreadable => kept = false,
                Copied::Unwritable => (kept, unwritable) = (false, true),
            }
        }
    }
    (kept, unwritable)
}

/// The folders of the log copies that one call of `copy_logs` made.
#[derive(Default)]
struct MadeFolders(BTreeSet<PathBuf>);

impl MadeFolders {
    /// True when `path` is a real folder that this call made: made new now, or made before and still a real folder.
    fn real(&mut self, path: &Path) -> bool {
        if self.0.contains(path) {
            return real_folder(path);
        }
        let made = fs::create_dir(path).is_ok();
        if made {
            self.0.insert(path.to_path_buf());
        }
        made
    }
}

/// The name and path of a listed entry when it is a real folder.
fn real_entry(entry: io::Result<fs::DirEntry>) -> Option<(OsString, PathBuf)> {
    let entry = entry.ok()?;
    let path = entry.path();
    real_folder(&path).then(|| (entry.file_name(), path))
}

/// One file's copy under `name` into the last of `levels`, the folders from `RUN/sessions` down, each made new by this
/// call of `copy_logs` when missing and proven a real folder before the file is written.
fn copy_one(source: &Path, levels: &[PathBuf], made: &mut MadeFolders, name: &str) -> Copied {
    if fs::symlink_metadata(source).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        return Copied::Absent;
    }
    let Ok(bytes) = read_plain(source, LOG_COPY_MAX) else { return Copied::Unreadable };
    if !levels.iter().all(|level| made.real(level)) {
        return Copied::Unwritable;
    }
    let Some(target) = levels.last() else { return Copied::Unwritable };
    let copy = target.join(name);
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&copy)
        .and_then(|mut file| file.write_all(&bytes).and_then(|()| file.sync_all()));
    match written.and_then(|()| read_plain(&copy, LOG_COPY_MAX)) {
        Ok(back) if back == bytes => Copied::Done,
        _ => Copied::Unwritable,
    }
}

/// Removes the job's sessions folder `job` (SA-16) when it is a real folder, not a link, whose real parent is the
/// real `runs` (`ROOT/run`); no link is followed. True when it was removed.
fn remove_job(job: &Path, runs: &Path) -> bool {
    if !real_folder(job) {
        return false;
    }
    let (Ok(real), Ok(real_runs)) = (fs::canonicalize(job), fs::canonicalize(runs)) else { return false };
    if real.parent() != Some(real_runs.as_path()) {
        return false;
    }
    fs::remove_dir_all(job).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::runtime_at;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    /// The names of what is in `dir`, in order.
    fn names_in(dir: &Path) -> Vec<String> {
        let entries = fs::read_dir(dir).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_sessions_launch_line_is_copied_when_it_is_there() {
        let scratch = Scratch::new("run-copy-launch");
        for name in ["log.txt", "script.txt", "stdout.txt", "launch.txt", "a1.png"] {
            scratch.write(&format!("work/run/job/explorer-1/e001/{name}"), name);
        }
        scratch.write("work/run/job/explorer-1/e002/log.txt", "log");
        let run = scratch.0.join("run");
        fs::create_dir(&run).unwrap();
        assert_eq!(copy_logs(&runtime_at(Layout::V2, scratch.0.join("work")), "job", &run), (true, false));
        let sessions = run.join("sessions/explorer-1");
        assert_eq!(names_in(&sessions.join("e001")), ["launch.txt", "log.txt", "script.txt", "stdout.txt"]);
        assert_eq!(fs::read(sessions.join("e001/launch.txt")).unwrap(), b"launch.txt");
        assert_eq!(names_in(&sessions.join("e002")), ["log.txt"]);
    }

    /// In the first form, and in a session folder of the second that was not rebuilt, a `launch.txt` is the disc's
    /// program's own file, whatever it is: it is neither copied nor counted.
    #[test]
    fn a_discs_own_launch_file_is_neither_copied_nor_counted() {
        for (layout, noted) in [(Layout::V1, false), (Layout::V2, true)] {
            for folder in [false, true] {
                let scratch = Scratch::new("run-copy-discs-launch");
                scratch.write("work/run/job/explorer-1/e001/log.txt", "log");
                let own = if folder { "launch.txt/file" } else { "launch.txt" };
                scratch.write(&format!("work/run/job/explorer-1/e001/{own}"), "a disc's own words");
                if noted {
                    // The session left a process, so its folder stands in the list and was not rebuilt.
                    scratch.write("work/uncleaned.txt", "job/explorer-1/e001\n");
                }
                let run = scratch.0.join("run");
                fs::create_dir(&run).unwrap();
                let copied = copy_logs(&runtime_at(layout, scratch.0.join("work")), "job", &run);
                assert_eq!(copied, (true, false), "{layout:?} {folder}");
                assert_eq!(names_in(&run.join("sessions/explorer-1/e001")), ["log.txt"], "{layout:?} {folder}");
            }
        }
    }

    /// Without the list nobody can tell which folders were rebuilt.
    #[test]
    fn a_list_that_does_not_read_says_the_logs_were_not_kept() {
        let scratch = Scratch::new("run-copy-bad-list");
        scratch.write("work/run/job/explorer-1/e001/log.txt", "log");
        scratch.write("work/run/job/explorer-1/e001/launch.txt", "whose?");
        fs::write(scratch.0.join("work/uncleaned.txt"), b"\xff\n").unwrap();
        let run = scratch.0.join("run");
        fs::create_dir(&run).unwrap();
        assert_eq!(copy_logs(&runtime_at(Layout::V2, scratch.0.join("work")), "job", &run), (false, false));
        assert_eq!(names_in(&run.join("sessions/explorer-1/e001")), ["log.txt"]);
    }

    #[test]
    fn the_logs_of_a_session_come_from_the_runners_copy_when_there_is_one() {
        let scratch = Scratch::new("run-copy-kept");
        let work = scratch.0.join("work");
        // Half deleted; whole; and gone altogether, as the next session leaves one that was noted.
        scratch.write("work/run/job/explorer-1/e001/state/left", "left");
        scratch.write("work/run/job/explorer-1/e002/log.txt", "log 2");
        for name in ["e001", "e003"] {
            scratch.write(&format!("work/kept/job+explorer-1+{name}/log.txt"), format!("kept {name}"));
            scratch.write(&format!("work/kept/job+explorer-1+{name}/launch.txt"), "line");
        }
        scratch.write("work/kept/other+explorer-1+e004/log.txt", "another job's");
        for folder in ["run2", "run1"] {
            fs::create_dir(scratch.0.join(folder)).unwrap();
        }
        let sessions = scratch.0.join("run2/sessions/explorer-1");
        assert_eq!(copy_logs(&runtime_at(Layout::V2, work.clone()), "job", &scratch.0.join("run2")), (true, false));
        assert_eq!(names_in(&sessions), ["e001", "e002", "e003"]);
        assert_eq!(names_in(&sessions.join("e001")), ["launch.txt", "log.txt"]);
        assert_eq!(fs::read(sessions.join("e001/log.txt")).unwrap(), b"kept e001");
        assert_eq!(fs::read(sessions.join("e002/log.txt")).unwrap(), b"log 2");
        assert_eq!(fs::read(sessions.join("e003/log.txt")).unwrap(), b"kept e003");
        // The first form knows no such copies.
        assert_eq!(copy_logs(&runtime_at(Layout::V1, work), "job", &scratch.0.join("run1")), (true, false));
        assert_eq!(names_in(&scratch.0.join("run1/sessions/explorer-1")), ["e002"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_kept_folder_that_cannot_be_listed_says_the_logs_were_not_kept() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("run-copy-unlisted");
        scratch.write("work/run/job/explorer-1/e001/log.txt", "log");
        scratch.write("work/kept/job+explorer-1+e002/log.txt", "kept");
        let kept = scratch.0.join("work/kept");
        let mode = |mode| fs::set_permissions(&kept, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o300);
        // An account that may list it all the same, as root, cannot make this case.
        if fs::read_dir(&kept).is_ok() {
            crate::testutil::skip("a folder without its read right can still be listed");
            mode(0o700);
            return;
        }
        let run = scratch.0.join("run");
        fs::create_dir(&run).unwrap();
        let copied = copy_logs(&runtime_at(Layout::V2, scratch.0.join("work")), "job", &run);
        mode(0o700);
        assert_eq!(copied, (false, false));
        assert!(run.join("sessions/explorer-1/e001/log.txt").is_file(), "the rest is still copied");
    }

    #[test]
    fn a_left_out_file_says_the_logs_were_not_kept() {
        let scratch = Scratch::new("run-copy-left-out");
        scratch.write("w1/run/job/explorer-1/e001/script.txt", "script");
        scratch.write("w1/run/job/explorer-1/e001/left-out.txt", "log.txt\n");
        scratch.write("w2/run/job/explorer-1/e001/log.txt", "log");
        scratch.write("w2/kept/job+explorer-1+e001/left-out.txt", "log.txt\n");
        for (work, layout, kept) in [("w1", Layout::V2, false), ("w2", Layout::V2, false), ("w1", Layout::V1, true)] {
            let run = scratch.0.join(format!("{work}-{layout:?}"));
            fs::create_dir(&run).unwrap();
            assert_eq!(copy_logs(&runtime_at(layout, scratch.0.join(work)), "job", &run), (kept, false), "{work}");
        }
        assert!(scratch.0.join("w1-V2/sessions/explorer-1/e001/script.txt").is_file(), "the rest is still copied");
    }

    #[test]
    fn a_builder_reason_is_kept_only_when_it_is_a_fixed_sentence() {
        for reason in [
            "the explorer's answer is not of its form",
            "the check session of c001 is inside the explorer's folder",
            "no choice with id c001, c002",
            "session e003 is outside the sessions folder",
            "the new map does not validate (1 problem)",
            "the merged map does not validate (12 problems)",
            "c001 and c002 name one check session",
            "the map could not be saved (PermissionDenied)",
        ] {
            assert!(builder_sentence(reason), "{reason}");
        }
        for reason in [
            "no choice with id Zebra commentary",
            "session ../e003 is outside the sessions folder",
            "the map could not be saved (PermissionDenied); the map folder was not fully restored, what could not \
             be put back is in .merge-1-1",
            "something else",
            "",
            "no choice with id ",
        ] {
            assert!(!builder_sentence(reason), "{reason}");
        }
    }

    #[test]
    fn a_slot_takes_only_a_part_of_its_own_kind() {
        for reason in [
            "the map could not be saved (Zebra)",
            "the script of start could not be staged",
            "a replay session is named more than once (by c001 and c002)",
            "nothing to replay with id play",
            "thirds names c002, which checks does not hold",
        ] {
            assert!(builder_sentence(reason), "{reason}");
        }
        for reason in [
            "no choice with id Zebra",
            "no choice with id c001, Zebra",
            "the check of Zebra has no known level",
            "Zebra and c001 name one check session",
            "session Zebra is outside the sessions folder",
            "session c001 is outside the sessions folder",
            "the new map does not validate (Zebra problems)",
            "the new map does not validate (1 Zebra)",
            "the script of Zebra could not be staged",
            "a replay session is named more than once (by Zebra)",
            "a replay session is named more than once (by c001 and Zebra)",
            "the label picture of e001 could not be made",
            "the map could not be saved (zebra)",
            "the map could not be saved (Zebra stripes)",
            "no choice with id c0001",
        ] {
            assert!(!builder_sentence(reason), "{reason}");
        }
    }

    /// The builder's own failure sentences, as its source writes them in `fail(...)`, each with its parts filled as the
    /// builder fills them. The list of `fits` must take every one, so that a sentence of the builder is not turned
    /// into `the build failed` by a list that was not kept up. `None`: read only by `build_all` from an inputs file,
    /// never by a run.
    const BUILDER_FAILURES: [(&str, Option<&[&str]>); 31] = [
        ("a choice of the map has no id", Some(&["a choice of the map has no id"])),
        ("a staging folder could not be made", Some(&["a staging folder could not be made"])),
        ("the explorer's sessions folder is missing", Some(&["the explorer's sessions folder is missing"])),
        ("the map file cannot be read", Some(&["the map file cannot be read"])),
        ("the map file could not be written", Some(&["the map file could not be written"])),
        ("the map file is not JSON", Some(&["the map file is not JSON"])),
        ("the map folder already exists", Some(&["the map folder already exists"])),
        ("the map folder could not be made", Some(&["the map folder could not be made"])),
        ("the map's choices are not a list", Some(&["the map's choices are not a list"])),
        ("the sessions folder is missing", Some(&["the sessions folder is missing"])),
        (
            "a replay session is named more than once (by {ids})",
            Some(&[
                "a replay session is named more than once (by c001)",
                "a replay session is named more than once (by play and c002)",
            ]),
        ),
        (
            "a replay session of {id} is outside the sessions folder",
            Some(&["a replay session of play is outside the sessions folder"]),
        ),
        ("no choice with id {id}", Some(&["no choice with id c004"])),
        ("no choice with id {}", Some(&["no choice with id c004", "no choice with id c004, c010"])),
        ("nothing to replay with id {}", Some(&["nothing to replay with id play, c002"])),
        ("session {} is outside the sessions folder", Some(&["session e012 is outside the sessions folder"])),
        ("the check of {id} has no checker's row", Some(&["the check of c001 has no checker's row"])),
        ("the check of {id} has no known level", Some(&["the check of c001 has no known level"])),
        (
            "the check session of {id} is outside the sessions folder",
            Some(&["the check session of play is outside the sessions folder"]),
        ),
        ("the inputs file {what}", None),
        ("the inputs file: {what}", None),
        ("the label picture of {id} could not be made", Some(&["the label picture of c003 could not be made"])),
        ("the map does not validate ({})", Some(&["the map does not validate (1 problem)"])),
        ("the merged map does not validate ({})", Some(&["the merged map does not validate (2 problems)"])),
        ("the new map does not validate ({})", Some(&["the new map does not validate (30 problems)"])),
        ("the script of session {} cannot be read", Some(&["the script of session e001 cannot be read"])),
        (
            "the script of {name} could not be staged",
            Some(&[
                "the script of start could not be staged",
                "the script of play could not be staged",
                "the script of c002 could not be staged",
            ]),
        ),
        (
            "the {role}'s answer cannot be read",
            Some(&[
                "the explorer's answer cannot be read",
                "the checker's answer cannot be read",
                "the reader's answer cannot be read",
            ]),
        ),
        (
            "the {role}'s answer is not of its form",
            Some(&[
                "the explorer's answer is not of its form",
                "the checker's answer is not of its form",
                "the reader's answer is not of its form",
            ]),
        ),
        ("{first} and {id} name one check session", Some(&["c001 and c002 name one check session"])),
        (
            "{name} names {}, which checks does not hold",
            Some(&[
                "thirds names c002, which checks does not hold",
                "guard names c002, c003, which checks does not hold",
            ]),
        ),
    ];

    #[test]
    fn every_failure_sentence_of_the_builder_is_kept() {
        let sources = [
            include_str!("../menu_build/mod.rs"),
            include_str!("../menu_build/build.rs"),
            include_str!("../menu_build/confirm.rs"),
            include_str!("../menu_build/explore.rs"),
            include_str!("../menu_build/replays.rs"),
            include_str!("../menu_build/picture.rs"),
        ];
        let mut written = BTreeSet::new();
        for source in sources {
            for marker in ["fail(\"", "fail(format!(\""] {
                for piece in source.split(marker).skip(1) {
                    written.insert(piece.split('"').next().unwrap_or_default());
                }
            }
        }
        let listed: BTreeSet<&str> = BUILDER_FAILURES.iter().map(|(written, _)| *written).collect();
        assert_eq!(written, listed, "a failure sentence of the builder was added, changed or removed");
        for (_, filled) in BUILDER_FAILURES {
            for reason in filled.unwrap_or_default() {
                assert!(builder_sentence(reason), "{reason}");
            }
        }
        // The sentences the builder makes outside `fail(...)`.
        for reason in [
            "the stages are out of order",
            "the check session of c001 is inside the explorer's folder",
            "a replay session of c002 is inside the explorer's folder",
            "a replay session of play is also a check session",
            "the map could not be saved (PermissionDenied)",
            "the map could not be saved (StorageFull)",
        ] {
            assert!(builder_sentence(reason), "{reason}");
        }
    }

    #[test]
    fn a_date_is_four_two_and_two_digits() {
        assert!(is_date("2026-12-15"));
        for text in ["2026-12-1", "2026/12/15", "26-12-15xx", "", "2026-12-15 "] {
            assert!(!is_date(text), "{text}");
        }
    }

    #[test]
    fn the_stages_are_in_their_order_and_the_limits_are_question_twos() {
        assert_eq!(STAGES.first(), Some(&"prepare"));
        assert_eq!(STAGES.last(), Some(&"finish"));
        let limits = RunLimits::default();
        assert_eq!((limits.explorer_sessions, limits.replay_runs), (150, 3));
        let seconds = [limits.explorer, limits.checker, limits.reader, limits.disc].map(|stop| stop.as_secs());
        assert_eq!(seconds, [5_400, 3_600, 900, 10_800]);
    }
}
