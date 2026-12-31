//! The makemkvcon drivers (design parts 5.3, 5.4, 5.6): the drive listing, the scan, the rip and the whole-disc copy.
//! A scan and a rip read a disc or a copy (phase 3 PR 6). Each one checks that no other MakeMKV process runs, records
//! its run with `run_recorded`, reads each line with `LineReader`, kills the run past its limits, and pauses
//! `limits.after_kill` after any kill before it returns (S55 to S59).

use std::collections::VecDeque;
use std::fmt;
use std::fs;
use std::io;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, UNIX_EPOCH};

use lazymkv_core::disc::TitleSource;
use lazymkv_core::ipc::{CANCELLED, MAKEMKV_RUNS, MAKEMKV_STAYS};
use lazymkv_core::job::{classify_title_failure, Failure, FailureClass, OutputCause};
use lazymkv_core::robot::{self, lines::{Call, LineEvent, LineReader, RunSummary}};
use lazymkv_platform::{did_not_answer, within, Host, SHARE_CALL_LIMIT};

use crate::record::{ms_since, run_recorded, run_watched, with_suffix, LineAction, RunResult, ToolCtx};

/// The flags a job fixes for every makemkvcon call (design parts 5.3, 5.4; spec 9.2). Def: T13. Use: T23.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MakemkvFlags {
    /// `--minlength`: the shortest title, in seconds, MakeMKV lists.
    pub minlength_s: u32,
    /// `--cache`: the read cache, in megabytes.
    pub cache_mb: u32,
    /// `--profile`: the job's profile file.
    pub profile: PathBuf,
    /// Whether `--debug` is passed (S45).
    pub debug: bool,
}

/// `["-r","--cache=1","info","disc:9999"]`, with `"--debug"` after `"-r"` when `debug` (design part 5.4 step 1, S45).
/// Def: T13. Use: T13, T23.
pub fn drive_list_args(debug: bool) -> Vec<String> {
    let mut args = vec!["-r".to_string()];
    if debug {
        args.push("--debug".to_string());
    }
    args.extend(["--cache=1", "info", "disc:9999"].map(String::from));
    args
}

/// What a scan or a rip reads: a drive, written `disc:<n>`, or a copy of a disc, written `file:<folder>` (T36-R17;
/// the trial's F3 and F4). Def: T36-5. Use: T36-7, T36-10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source<'a> {
    /// The drive's `disc:` index.
    Disc(u32),
    /// The folder a whole-disc copy was written to.
    Copy(&'a Path),
}

impl fmt::Display for Source<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Disc(drive) => write!(f, "disc:{drive}"),
            Source::Copy(folder) => write!(f, "file:{}", folder.display()),
        }
    }
}

/// The flags every scan and rip starts with: `-r`, the messages and progress to standard output, `--debug` when on,
/// then the length, cache and profile flags (design part 5.4 step 4).
fn job_flag_args(flags: &MakemkvFlags) -> Vec<String> {
    let mut args = ["-r", "--messages=-stdout", "--progress=-same"].map(String::from).to_vec();
    if flags.debug {
        args.push("--debug".to_string());
    }
    args.push(format!("--minlength={}", flags.minlength_s));
    args.push(format!("--cache={}", flags.cache_mb));
    args.push(format!("--profile={}", flags.profile.display()));
    args
}

/// `["-r","--messages=-stdout","--progress=-same",("--debug",)"--minlength=<m>","--cache=<c>","--profile=<p>","info",
/// "<source>"]` (design part 5.4 step 4; T36-R17 for a copy). Def: T13; T36-5 adds `source`. Use: T13, T23.
pub fn scan_args(flags: &MakemkvFlags, source: Source<'_>) -> Vec<String> {
    let mut args = job_flag_args(flags);
    args.push("info".to_string());
    args.push(source.to_string());
    args
}

/// The scan's flags, then `"mkv","<source>","<title>","<dir>"` (design part 5.6 step 6; T36-R17 for a copy). Def:
/// T13; T36-5 adds `source`. Use: T13, T23.
pub fn rip_args(flags: &MakemkvFlags, source: Source<'_>, title: u32, dir: &Path) -> Vec<String> {
    let mut args = job_flag_args(flags);
    args.push("mkv".to_string());
    args.push(source.to_string());
    args.push(title.to_string());
    args.push(dir.display().to_string());
    args
}

/// `["-r","--messages=-stdout","--progress=-same",("--debug",)"--cache=<c>","backup","--decrypt","disc:<drive>",
/// "<dir>"]`: the whole-disc copy, with no `--minlength` and no `--profile`, as EXP-03 and the trial ran it (spec
/// 6.3). Def: T36-5. Use: T36-7.
pub fn backup_args(flags: &MakemkvFlags, drive: u32, dir: &Path) -> Vec<String> {
    let mut args = ["-r", "--messages=-stdout", "--progress=-same"].map(String::from).to_vec();
    if flags.debug {
        args.push("--debug".to_string());
    }
    args.push(format!("--cache={}", flags.cache_mb));
    args.extend(["backup", "--decrypt"].map(String::from));
    args.push(Source::Disc(drive).to_string());
    args.push(dir.display().to_string());
    args
}

/// Field 0, read as a number, of the first DRV line whose field 6 equals `drive` exactly (design part 5.4 step 1). A
/// line with fewer than 7 fields, or whose field 0 is not a number, is skipped. Def: T13. Use: T13, T23.
pub fn drive_index(drives: &[robot::Drive], drive: &str) -> Option<u32> {
    drives.iter().find_map(|fields| match fields.get(6) {
        Some(id) if id == drive => fields[0].parse().ok(),
        _ => None,
    })
}

/// One drive listing: the index for the drive id, the reducer's summary, the run and which kill ended it (design parts
/// 3.7, 5.4; Ruling W20). Def: T13; T3-19 adds `past_limit`, which PR #14 review round 1 (R31) replaces with `kill`;
/// the desktop app's engine part, task 10, adds `ended`. Use: T23, T26, T3-19.
#[derive(Clone, Debug)]
pub struct DriveListing {
    /// The `disc:` index of the drive id, or None when no DRV line names it.
    pub index: Option<u32>,
    /// What the listing said.
    pub summary: RunSummary,
    /// How the run ended.
    pub run: RunResult,
    /// Which kill ended the run: `Kill::Limit` when `list_drives`' `limit` killed it before its final `MSG:5010`
    /// (Ruling W20), `Kill::ExitWait` when the exit wait did (S57), `Kill::Cancel` for the cancel, `Kill::None` when it
    /// ended by itself (review round 1 of pull request 3, R31).
    pub kill: Kill,
    /// Whether its final message came, so that it named every drive.
    pub ended: bool,
}

/// Runs and records the drive listing into `out` (design part 5.4 step 1). Another MakeMKV process running gives `Err`
/// of kind `ResourceBusy` naming it (S55). With `limit` None, as a job's listing passes (S57), the run is killed only
/// by the exit wait after its `MSG:5010` (`run.timed_out`) or by the cancel (`run.cancelled`). With `Some(limit)`, as
/// the MakeMKV check at engine start and the self-test pass `limits.header` (Ruling W20, amending S57 for the listings
/// outside a job), it is also killed once `limit` has passed since the call started with no `MSG:5010` yet, which
/// sets `kill` to `Kill::Limit` and `run.timed_out`. With or without a limit, a listing that prints no line for
/// `limits.no_line` before its final message is killed as `Kill::NoLine` with `run.timed_out` (T35-R9, T35-E8);
/// whichever passes first ends it. `kill` is what `run_makemkv` reports. Def: T13; T3-19 adds `limit`. Use: T23, T26,
/// T3-19.
pub fn list_drives(
    ctx: &ToolCtx,
    program: &Path,
    debug: bool,
    drive: &str,
    out: &Path,
    limit: Option<Duration>,
) -> io::Result<DriveListing> {
    let args = drive_list_args(debug);
    let (run, summary, kill, ended) = run_makemkv(ctx, program, &args, out, limit, Call::DriveList, None)?;
    Ok(DriveListing { index: drive_index(&summary.drives, drive), summary, run, kill, ended })
}

/// How a scan ended (design part 5.4 step 4, L5). Def: T13. Use: T23.
#[derive(Clone, Debug, PartialEq)]
pub enum ScanOutcome {
    /// The scan finished: its standard output read with replacement, and what it said.
    Done { text: String, summary: RunSummary },
    /// MakeMKV rejected the profile (`MSG:1009`), with the message text.
    ProfileRejected { text: String },
    /// The scan failed, with its class and a message for the job's log.
    Failed { failure: Failure, message: String },
}

/// Runs and records the scan into `out`, killing it past `limits.scan` while it has not printed its final message, and
/// by the exit wait after it (S57); the engine lists the drives and retries once after the limit's kill (RP-5; design
/// parts 5.3, 5.4 step 4). A scan that prints no line for `limits.no_line` before its final message is killed and
/// fails as `Unknown` with `SCAN_SILENT` (T35-R9, T35-E5). Every call writes `out` from the start (S58). A message the
/// table of message classes names gives `Failed` with its class and text (T35-R4), `MSG:1009` gives
/// `ProfileRejected`, and a scan without `MSG:5011` and a `TCOUNT` line fails whatever its exit code; after
/// `MSG:3032` that failure's message starts with `WRONG_REGION`. A failed scan whose `makemkvcon` could not be ended
/// makes the job wait for its end instead, since it keeps the drive (T35-R32). A copy is scanned by the same rules
/// (T36-R12). Def: T13; T36-5 adds `source`. Use: T23.
pub fn scan(
    ctx: &ToolCtx,
    program: &Path,
    flags: &MakemkvFlags,
    source: Source<'_>,
    out: &Path,
) -> io::Result<ScanOutcome> {
    let failed = |failure, message: &str| ScanOutcome::Failed { failure, message: message.to_string() };
    let args = scan_args(flags, source);
    let ran = run_makemkv(ctx, program, &args, out, Some(ctx.limits.scan), Call::Scan, None);
    let (run, summary, kill, _) = match ran {
        Ok(ran) => ran,
        Err(error) => return refused(error).map(|(failure, message)| failed(failure, &message)),
    };
    let outcome = match kill {
        Kill::Limit => failed(UNKNOWN, SCAN_PAST_LIMIT),
        Kill::NoLine => failed(UNKNOWN, SCAN_SILENT),
        // T35-R7: a scan the exit wait killed stays `Unknown`; it wrote nothing to staging.
        Kill::ExitWait => failed(UNKNOWN, EXIT_WAIT_PASSED),
        Kill::Cancel => failed(UNKNOWN, CANCELLED),
        // Only a rip and a copy are killed for silence, a lost share or read errors.
        Kill::None | Kill::LineKill | Kill::Silence | Kill::ShareLost | Kill::ReadErrors => {
            scan_outcome(&run, summary, kill)
        }
    };
    Ok(match outcome {
        ScanOutcome::Failed { message, .. } if stays(&run, kill) => {
            failed(WAITS_FOR_THE_END, &with_the_process(message, &run, kill))
        }
        outcome => outcome,
    })
}

/// The verdict of a scan that ended and that no kill decided, in `scan`'s order: a message the table names, a rejected
/// profile, then whether the scan is complete. `MSG:3032` decides nothing: it only explains a scan that is not.
fn scan_outcome(run: &RunResult, summary: RunSummary, kill: Kill) -> ScanOutcome {
    let failed = |failure, message: String| ScanOutcome::Failed { failure, message };
    if let Some((class, message)) = &summary.classed {
        failed(Failure { class: *class, output: None }, message.text.clone())
    } else if let Some(text) = &summary.profile_rejected {
        ScanOutcome::ProfileRejected { text: text.clone() }
    } else if !summary.scan_complete {
        let code = exit_text(run, kill);
        let mut message = format!("the scan ended without MSG:5011 and a TCOUNT line (exit code {code})");
        if summary.region_mismatch {
            message = format!("{WRONG_REGION}: {message}");
        }
        failed(UNKNOWN, message)
    } else {
        ScanOutcome::Done { text: String::from_utf8_lossy(&run.stdout).into_owned(), summary }
    }
}

/// `classify_title_failure`'s first two arguments, read when a rip has failed (design part 5.6 step 6) and when a
/// rip has made no progress for `limits.stall` (T35-R6), with why the share does not answer. Def: T13. Use: T23.
/// Changed: OR-5 of 2026-12-14.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagingHealth {
    /// None when the staging share can be reached; otherwise sentence 13 of phase 3's pull request 5 for it,
    /// `<root> does not answer (<why>)`.
    pub unanswered: Option<String>,
    /// Whether the staging share is out of space.
    pub out_of_space: bool,
}

impl StagingHealth {
    /// Whether the staging share can be reached.
    pub fn share_healthy(&self) -> bool {
        self.unanswered.is_none()
    }

    /// A failure with `message` classed by this health, `classify_title_failure` given `write_error` and
    /// `read_errors`. While the share does not answer, `; ` and sentence 13 follow the message, so a job that waits
    /// for the share says that the share does not answer (OR-5 of 2026-12-14). Def: OR-5.
    pub fn classed(&self, write_error: bool, read_errors: bool, message: String) -> (Failure, String) {
        let failure = classify_title_failure(self.share_healthy(), self.out_of_space, write_error, read_errors);
        match &self.unanswered {
            Some(unanswered) => (failure, format!("{message}; {unanswered}")),
            None => (failure, message),
        }
    }
}

/// Why a rip marks its drive as struggling (design part 9.3). Def: T35-7. Use: T35-7, T35-9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Struggle {
    /// `limits.stall` passed without progress while the staging share answered (T35-R6).
    NoProgress,
    /// More than `limits.read_error_rate` read errors came within 60 s (T35-R8).
    ReadErrors,
}

/// What a rip asks and tells while it runs (T35-R6, T35-R8). Both are called from the driver's own threads, so they
/// must be `Sync`. Def: T35-7. Use: T35-7, T35-9.
pub struct RipWatch<'a> {
    /// The staging share's health: asked each time `limits.stall` passes without progress, and once when the rip has
    /// failed.
    pub staging: &'a (dyn Fn() -> StagingHealth + Sync),
    /// Told that the drive is struggling, and why.
    pub struggling: &'a (dyn Fn(Struggle) + Sync),
}

/// How a rip ended (design part 5.6 step 6). Def: T13. Use: T23.
#[derive(Clone, Debug, PartialEq)]
pub enum RipOutcome {
    /// MakeMKV saved the title, and the title folder holds this one `.mkv` file.
    Ripped { file: PathBuf },
    /// The index guard found the planned title under another index, and the rip was killed (spec 6.2 step 6).
    IndexMismatch,
    /// A licence or key message, with its text.
    Licence { message: String },
    /// The rip failed, with its class and a message for the job's log.
    Failed { failure: Failure, message: String },
}

/// A rip's outcome, run and summary (design part 5.6 step 6). When another MakeMKV process stopped the rip before it
/// started (S55), `run` has no exit code, no lines and no output, and `summary` is empty. Def: T13. Use: T23.
#[derive(Clone, Debug)]
pub struct RipRun {
    /// How the rip ended.
    pub outcome: RipOutcome,
    /// How the run ended.
    pub run: RunResult,
    /// What the rip said.
    pub summary: RunSummary,
}

/// Runs and records one title's rip into `out`, with the index guard (design part 5.6 step 6). `source` is the disc or
/// the copy it reads (T36-R17), `title` the title's index in that source's scan and `planned` how the guard
/// recognises it; `dir` is the title's empty rip folder. A mismatch kills
/// the rip; a licence message does not (S59). `watch.staging` is read when the rip has failed and by the stall rule;
/// `watch.struggling` is told of a stall on a healthy share and of too many read errors (T35-R6, T35-R8). A title
/// folder that cannot be listed fails the title, classed like any failed title (review round 1, V6); `Err` comes only
/// from a run that could not be started or recorded, never from S55's refusal, which is `Failed`. Def: T13; T35-7
/// replaces `staging` with `watch`; T36-5 adds `source` and names the guard's title source `planned`. Use: T23.
#[allow(clippy::too_many_arguments)]
pub fn rip(
    ctx: &ToolCtx,
    program: &Path,
    flags: &MakemkvFlags,
    source: Source<'_>,
    title: u32,
    planned: TitleSource,
    dir: &Path,
    out: &Path,
    watch: &RipWatch,
) -> io::Result<RipRun> {
    let call = Call::Rip { index: title, source: planned };
    let args = rip_args(flags, source, title, dir);
    let (run, summary, kill, _) = match run_makemkv(ctx, program, &args, out, None, call, Some(watch)) {
        Ok(ran) => ran,
        Err(error) => {
            let (failure, message) = refused(error)?;
            let outcome = RipOutcome::Failed { failure, message };
            return Ok(RipRun { outcome, run: unstarted(ctx), summary: RunSummary::default() });
        }
    };
    let outcome = match rip_outcome(&run, &summary, kill, dir, watch.staging) {
        RipOutcome::Failed { failure, message } => {
            RipOutcome::Failed { failure, message: with_the_process(message, &run, kill) }
        }
        outcome => outcome,
    };
    Ok(RipRun { outcome, run, summary })
}

/// The run of a call S55's refusal stopped before it started: no exit code, no lines and no output.
fn unstarted(ctx: &ToolCtx) -> RunResult {
    RunResult {
        exit_code: None,
        lines: 0,
        elapsed_ms: 0,
        started_unix: ctx.host.now_unix(),
        timed_out: false,
        cancelled: ctx.cancel.is_cancelled(),
        left_running: false,
        stdout: Vec::new(),
    }
}

/// How a whole-disc copy ended (spec 6.3, T36-R6). Def: T36-5. Use: T36-7.
#[derive(Clone, Debug, PartialEq)]
pub enum CopyOutcome {
    /// The copy printed `MSG:5070` or `MSG:5079` and no `MSG:5069`. `hash_errors` is true after `MSG:5079`.
    Copied { hash_errors: bool },
    /// A licence or key message, with its text.
    Licence { message: String },
    /// The copy failed, with its class and a message for the job's log.
    Failed { failure: Failure, message: String },
}

/// A copy's outcome, run and summary. When another MakeMKV process stopped the copy before it started (S55), `run`
/// has no exit code, no lines and no output, and `summary` is empty. Def: T36-5. Use: T36-7.
#[derive(Clone, Debug)]
pub struct CopyRun {
    /// How the copy ended.
    pub outcome: CopyOutcome,
    /// How the run ended.
    pub run: RunResult,
    /// What the copy said.
    pub summary: RunSummary,
}

/// Runs and records the whole-disc copy of drive `drive` into the empty folder `dir`, recorded into `out` (spec 6.3,
/// design part 10 of phase 3). It runs as a rip does: no limit of its own, the exit wait after its final message
/// (`MSG:5069`, `MSG:5070` or `MSG:5079`), and the rip's watchdogs through `watch` (spec 10.4; T35-R6 to T35-R8,
/// PU5-R13). The verdict, in this order: a complete copy killed by the exit wait gives `Copied` (T36-E24); any other
/// kill is classed as a rip's is, with `COPY_SHARE_LOST` for a lost share; a licence message gives `Licence`; another
/// message the table names gives its class; a complete copy gives `Copied`; a `MSG:5069` fails with sentence 2, and
/// with no final message with sentence 1. Those two are classed as a failed rip is, with the staging share asked first
/// (spec 10.2, T36-E24): a lost share, no space, a write error, then `MediaReadError` when the copy read a read error,
/// else `Unknown`. `Err` comes only from a run that could not be started or recorded, never from S55's refusal, which
/// is `Failed`. Def: T36-5. Use: T36-7.
pub fn copy(
    ctx: &ToolCtx,
    program: &Path,
    flags: &MakemkvFlags,
    drive: u32,
    dir: &Path,
    out: &Path,
    watch: &RipWatch<'_>,
) -> io::Result<CopyRun> {
    let args = backup_args(flags, drive, dir);
    let (run, summary, kill, _) = match run_makemkv(ctx, program, &args, out, None, Call::Backup, Some(watch)) {
        Ok(ran) => ran,
        Err(error) => {
            let (failure, message) = refused(error)?;
            let outcome = CopyOutcome::Failed { failure, message };
            return Ok(CopyRun { outcome, run: unstarted(ctx), summary: RunSummary::default() });
        }
    };
    let outcome = match copy_outcome(&run, &summary, kill, watch.staging) {
        CopyOutcome::Failed { failure, message } => {
            CopyOutcome::Failed { failure, message: with_the_process(message, &run, kill) }
        }
        outcome => outcome,
    };
    Ok(CopyRun { outcome, run, summary })
}

/// The verdict of a copy that ran, in `copy`'s order.
fn copy_outcome(
    run: &RunResult,
    summary: &RunSummary,
    kill: Kill,
    staging: &dyn Fn() -> StagingHealth,
) -> CopyOutcome {
    let failed = |failure, message: String| CopyOutcome::Failed { failure, message };
    let did_not_exit = |message: String| {
        let (failure, message) = staging().classed(summary.write_error, true, message);
        failed(failure, message)
    };
    match kill {
        Kill::Cancel => return failed(UNKNOWN, CANCELLED.to_string()),
        Kill::ShareLost => {
            let failure = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
            return failed(failure, COPY_SHARE_LOST.to_string());
        }
        Kill::Silence => return did_not_exit(RIP_SILENT.to_string()),
        Kill::ReadErrors => return did_not_exit(READ_ERRORS_PAST_LIMIT.to_string()),
        // A copy that printed its done line and then did not exit is finished, as `copy_is_complete` reads the
        // same output (T36-E24).
        Kill::ExitWait if summary.copy_complete() => {
            return CopyOutcome::Copied { hash_errors: summary.copy_hash_errors };
        }
        Kill::ExitWait => return did_not_exit(format!("{EXIT_WAIT_PASSED}{DID_NOT_EXIT}")),
        // A copy has no limit, no no-line rule and no index guard.
        Kill::None | Kill::Limit | Kill::NoLine | Kill::LineKill => {}
    }
    if let Some(licence) = &summary.licence {
        return CopyOutcome::Licence { message: licence.text.clone() };
    }
    if let Some((class, message)) = &summary.classed {
        return failed(Failure { class: *class, output: None }, message.text.clone());
    }
    if summary.copy_complete() {
        return CopyOutcome::Copied { hash_errors: summary.copy_hash_errors };
    }
    let message = if summary.copy_failed {
        let text = copy_failed_text(&run.stdout).unwrap_or_default();
        format!("the copy failed (MSG:5069): {text}")
    } else {
        format!("the copy ended without MSG:5070 (exit code {})", exit_text(run, kill))
    };
    // Spec 10.2: the staging share is asked first, as for a rip that ends so (T36-E24).
    let (failure, message) = staging().classed(summary.write_error, summary.read_errors, message);
    failed(failure, message)
}

/// The text of the first `MSG:5069` line in a copy's standard output.
fn copy_failed_text(stdout: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stdout);
    let line = text.lines().find(|line| line.trim_start_matches('\u{feff}').starts_with("MSG:5069,"))?;
    let line = line.trim_start_matches('\u{feff}').trim_end_matches('\r');
    robot::parse(line).messages.into_iter().next().map(|message| message.text)
}

/// The verdict of a rip that ran, in design part 5.6 step 6's order: the kills, the index guard, a licence message,
/// a message of another class the table names (T35-R4), a rejected profile, then the summary and the title folder.
/// A rip ended for a lost share fails as `Output` with `ShareUnreachable` and `RIP_SHARE_LOST`, and asks the share no
/// more (T35-R6). A rip killed for silence or by the exit wait is classed by `staging` with "read errors" true, with
/// `RIP_SILENT` or `EXIT_WAIT_PASSED` and `: process did not exit` (T35-R7). A rip killed for read errors without
/// progress is classed in the same way, with `READ_ERRORS_PAST_LIMIT` (PU5-R13). Whatever `staging` classes carries
/// `; <sentence 13>` after its message while the share does not answer (`StagingHealth::classed`, OR-5).
///
/// A title folder that cannot be listed is a failed title, classed with `staging` like any other (spec 10.2: the
/// share is checked first), and the listing error, naming the folder, is appended to the message (review round 1, V6).
/// The listing runs through `within(SHARE_CALL_LIMIT, ..)` (T35-R17). A listing that answers with an error is classed
/// as above. A listing that does not answer is a lost share at once, as an engine step's listing is (T35-E28): the
/// rip fails as `Output` with `ShareUnreachable`, with the message chosen as above and `; <dir> did not answer within
/// 30 s` after it, and `staging` is not asked (T35-E33). That holds whatever the summary says.
fn rip_outcome(
    run: &RunResult,
    summary: &RunSummary,
    kill: Kill,
    dir: &Path,
    staging: &dyn Fn() -> StagingHealth,
) -> RipOutcome {
    let list = |dir: &Path| {
        let listed = dir.to_path_buf();
        within(SHARE_CALL_LIMIT, move || mkv_files(&listed))
    };
    rip_outcome_listing(run, summary, kill, dir, staging, &list)
}

/// `rip_outcome` with the title folder's listing given: `None` is a listing that did not answer. A seam for tests,
/// which cannot wait for `SHARE_CALL_LIMIT`.
fn rip_outcome_listing(
    run: &RunResult,
    summary: &RunSummary,
    kill: Kill,
    dir: &Path,
    staging: &dyn Fn() -> StagingHealth,
    list: &dyn Fn(&Path) -> Option<io::Result<Vec<PathBuf>>>,
) -> RipOutcome {
    let failed = |message: String| RipOutcome::Failed { failure: UNKNOWN, message };
    let did_not_exit = |message: String| {
        let (failure, message) = staging().classed(summary.write_error, true, message);
        RipOutcome::Failed { failure, message }
    };
    match kill {
        Kill::Cancel => return failed(CANCELLED.to_string()),
        Kill::ShareLost => {
            let failure = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
            return RipOutcome::Failed { failure, message: RIP_SHARE_LOST.to_string() };
        }
        Kill::Silence => return did_not_exit(RIP_SILENT.to_string()),
        Kill::ReadErrors => return did_not_exit(READ_ERRORS_PAST_LIMIT.to_string()),
        Kill::ExitWait => return did_not_exit(format!("{EXIT_WAIT_PASSED}{DID_NOT_EXIT}")),
        // A rip has no limit and no no-line rule of its own.
        Kill::None | Kill::Limit | Kill::NoLine | Kill::LineKill => {}
    }
    if summary.index_guard == Some(false) {
        return RipOutcome::IndexMismatch;
    }
    if let Some(licence) = &summary.licence {
        return RipOutcome::Licence { message: licence.text.clone() };
    }
    if let Some((class, message)) = &summary.classed {
        return RipOutcome::Failed { failure: Failure { class: *class, output: None }, message: message.text.clone() };
    }
    if let Some(text) = &summary.profile_rejected {
        return failed(format!("MakeMKV rejected the profile on the rip: {text}"));
    }
    let listing = list(dir);
    let silent = listing.is_none();
    let (mut files, unlisted) = match listing {
        Some(Ok(files)) => (files, None),
        Some(Err(error)) => (Vec::new(), Some(format!("{}: {error}", dir.display()))),
        None => (Vec::new(), Some(did_not_answer(&dir.display().to_string(), SHARE_CALL_LIMIT))),
    };
    if summary.title_saved && !summary.title_failed && files.len() == 1 {
        return RipOutcome::Ripped { file: files.remove(0) };
    }
    let code = exit_text(run, kill);
    let mut message = if summary.title_failed {
        format!("MakeMKV reported the title failed (exit code {code})")
    } else if !summary.title_saved {
        format!("the rip ended without a success summary (exit code {code})")
    } else if unlisted.is_some() {
        format!("the title folder could not be listed (exit code {code})")
    } else {
        format!("the title folder holds {} .mkv files, not one", files.len())
    };
    if let Some(error) = unlisted {
        message.push_str(&format!("; {error}"));
    }
    if silent {
        let failure = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
        return RipOutcome::Failed { failure, message };
    }
    let (failure, message) = staging().classed(summary.write_error, summary.read_errors, message);
    RipOutcome::Failed { failure, message }
}

/// The regular files directly in `dir` whose extension is `mkv` in any ASCII case, sorted. A missing `dir` holds none.
fn mkv_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mkv")) && entry.file_type()?.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// What replaces MakeMKV's registration key in a saved debug log.
const KEY_REMOVED: &[u8] = b"[app_Key removed]";

/// Saves MakeMKV's debug log as `<out>.makemkv-debug.txt` with every occurrence of the registration key replaced by
/// `[app_Key removed]` (design part 7.2, PIPE-9). The log is copied as bytes, because it need not be UTF-8 (S61), and
/// it is copied unchanged when the host has no key. `started_unix` is the call's start: a log last modified before it
/// belongs to an earlier call and is not saved. The log is opened once (review round 1 of pull request 3 (V14)): on
/// Windows, a log that is a link is not saved, while elsewhere the open follows a link to its target (the round's final
/// review (W7)); the age check and the read use that one open, so no link swapped in between can redirect the read. The
/// `Err` text says why nothing was saved and never holds the key. Def: T14. Use: T23.
pub fn save_debug_log(host: &dyn Host, started_unix: u64, out: &Path) -> Result<(), String> {
    let log = host.makemkv_debug_log().ok_or_else(|| "MakeMKV's debug log path is not known".to_string())?;
    let failed = |path: &Path, error: io::Error| format!("{}: {error}", path.display());
    let mut file = match open_log(&log) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(format!("{}: no debug log was written", log.display()));
        }
        Err(error) => return Err(failed(&log, error)),
    };
    let metadata = file.metadata().map_err(|error| failed(&log, error))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(format!("{}: the debug log is a link, not a file", log.display()));
    }
    let modified = metadata.modified().map_err(|error| failed(&log, error))?;
    if modified.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs()) < started_unix {
        return Err(format!("{}: the debug log is older than the call", log.display()));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|error| failed(&log, error))?;
    if let Some(key) = host.makemkv_app_key().filter(|key| !key.is_empty()) {
        bytes = replace_bytes(&bytes, key.as_bytes(), KEY_REMOVED);
    }
    let target = with_suffix(out, ".makemkv-debug.txt");
    fs::write(&target, bytes).map_err(|error| failed(&target, error))
}

/// `log` opened for reading, once, for `save_debug_log` (review round 1 of pull request 3 (V14)). On Windows the open
/// passes `FILE_FLAG_OPEN_REPARSE_POINT`, so a link is opened itself rather than followed, and the handle's metadata
/// says it is a link, which `save_debug_log` refuses; elsewhere it is a plain open, which follows a link, so the
/// handle's metadata is the target's and a link log is saved (the round's final review (W7)).
fn open_log(log: &Path) -> io::Result<fs::File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // winbase.h's FILE_FLAG_OPEN_REPARSE_POINT.
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(log)
    }
    #[cfg(not(windows))]
    {
        fs::File::open(log)
    }
}

/// `data` with each non-overlapping occurrence of the non-empty `key`, found from the left, replaced by `with`.
fn replace_bytes(data: &[u8], key: &[u8], with: &[u8]) -> Vec<u8> {
    let mut replaced = Vec::with_capacity(data.len());
    let mut at = 0;
    while at < data.len() {
        if data[at..].starts_with(key) {
            replaced.extend_from_slice(with);
            at += key.len();
        } else {
            replaced.push(data[at]);
            at += 1;
        }
    }
    replaced
}

/// The class every failure of the drivers has unless the summary says otherwise.
const UNKNOWN: Failure = Failure { class: FailureClass::Unknown, output: None };

/// How the message of a failed scan starts when MakeMKV had said `MSG:3032`; the engine's words know the case by this
/// start.
pub const WRONG_REGION: &str = "MakeMKV says the drive's region does not match the disc's (3032)";

/// The message of a scan killed past `limits.scan`, which the engine retries once after a fresh drive listing (RP-5,
/// design part 5.3). Def: T13. Use: T13, T23.
pub const SCAN_PAST_LIMIT: &str = "the scan did not finish within scan_timeout_min and was killed";

/// The detail of a MakeMKV check whose drive listing `limits.header` killed before its final message (Ruling W20;
/// engine.md:581 (c), :586). Def: T3-19. Use: T3-19.
pub const LISTING_PAST_LIMIT: &str =
    "makemkvcon did not finish the drive listing within the header limit and was killed";

/// The message of a run killed by the exit wait (S57), also the engine's for a drive listing it killed (design part
/// 5.3). A rip's message adds `DID_NOT_EXIT` (sentence 7, T35-R7). Def: T13. Use: T13, T23.
pub const EXIT_WAIT_PASSED: &str = "makemkvcon did not exit within exit_wait_min of its final message and was killed";

/// What a rip killed for silence or by the exit wait adds to its sentence (sentences 6 and 7).
const DID_NOT_EXIT: &str = ": process did not exit";

/// The message of a rip killed for printing no line for `limits.exit_wait` before its final message (sentence 6,
/// T35-R7). Def: T35-7. Use: T35-7.
pub const RIP_SILENT: &str = "makemkvcon printed no line for exit_wait_min and was killed: process did not exit";

/// The message of a rip or a copy killed because it printed a read error and no `PRGV` moved for `limits.read_errors`
/// (sentence 5 of the unreadable-title plan, PU5-R13). Def: PU5-R13. Use: PU5-R13.
pub const READ_ERRORS_PAST_LIMIT: &str =
    "makemkvcon printed read errors with no progress for read_error_limit_min and was killed";

/// The message of a rip ended because it made no progress for `limits.stall` and the staging share did not answer
/// (sentence 8, T35-R6). Def: T35-7. Use: T35-7.
pub const RIP_SHARE_LOST: &str =
    "makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the rip was ended";

/// The message of a copy ended because it made no progress for `limits.stall` and the staging share did not answer:
/// `RIP_SHARE_LOST` with `copy` in place of `rip` (sentence 3 of phase 3 PR 6). Def: T36-5. Use: T36-5, T36-8.
pub const COPY_SHARE_LOST: &str =
    "makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the copy was ended";

/// The message of a scan killed for printing no line for `limits.no_line` before its final message (sentence 9,
/// T35-R9). Def: T35-7. Use: T35-7, T35-9.
pub const SCAN_SILENT: &str = "the scan printed no line for stall_timeout_s and was killed";

/// The message of a job's drive listing killed for printing no line for `limits.no_line` before its final message
/// (sentence 10, T35-R9, T35-E8). Def: T35-7. Use: T35-7.
pub const LISTING_SILENT: &str =
    "makemkvcon printed no line of the drive listing for stall_timeout_s and was killed";

/// The window in which a rip's read errors are counted against `limits.read_error_rate` (T35-R8).
const READ_ERROR_WINDOW: Duration = Duration::from_secs(60);

/// The process names, lower-cased and without `.exe`, that stop a call when running: the two command-line programs
/// and the graphical one (S55).
const MAKEMKV_PROCESSES: [&str; 3] = ["makemkvcon64", "makemkvcon", MAKEMKV_WINDOW];
/// The graphical one, whose window the user can close.
const MAKEMKV_WINDOW: &str = "makemkv";

/// The prefixes of a rip's final messages (S57).
const RIP_ENDINGS: [&str; 4] = ["MSG:5004,", "MSG:5005,", "MSG:5036,", "MSG:5037,"];

/// The prefixes of a copy's final messages: failed, done, done with hash failures (S57, T36-R6).
const COPY_ENDINGS: [&str; 3] = ["MSG:5069,", "MSG:5070,", "MSG:5079,"];

/// Which kill ended a run (S56, S57). `LineKill` only ever ends a rip. Public for the drive listings, whose callers
/// tell the kills apart by it (review round 1 of pull request 3, R31). Def: T13, public PR #14 review round 1 (R31).
/// Use: T13, T23, T26.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kill {
    /// No kill: the tool ended by itself.
    None,
    /// The run passed its limit before its final message.
    Limit,
    /// The tool did not exit within `limits.exit_wait` of its final message.
    ExitWait,
    /// The line callback asked for the kill (the index guard).
    LineKill,
    /// The owner's cancel.
    Cancel,
    /// A rip or a copy printed no line of standard output for `limits.exit_wait` before its final message (T35-R7).
    Silence,
    /// A scan or a drive listing printed no line of standard output for `limits.no_line` before its final message
    /// (T35-R9, T35-E5).
    NoLine,
    /// A rip or a copy made no progress for `limits.stall` and its staging share did not answer (T35-R6).
    ShareLost,
    /// A rip or a copy printed a read error and no `PRGV` moved for `limits.read_errors`, before its final message
    /// (PU5-R13).
    ReadErrors,
}

/// Which MakeMKV kept a call from running (EP-R17). Def: the desktop app's engine part, task 9. Use: the self-test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusyWith {
    /// Its window is open.
    Window,
    /// Only its command line runs.
    CommandLine,
}

/// S55's refusal, carried inside the `io::Error` so that `scan` and `rip` can tell it from any other error: the name of
/// the first process found, for the text, and what runs.
#[derive(Debug, PartialEq)]
struct Busy {
    name: String,
    with: BusyWith,
}

impl fmt::Display for Busy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{MAKEMKV_RUNS}: {}", self.name)
    }
}

impl std::error::Error for Busy {}

/// Which MakeMKV runs when `error` is S55's refusal, of kind `ResourceBusy`; None for any other error. Def: the desktop
/// app's engine part, task 9. Use: the self-test.
pub fn busy_with(error: &io::Error) -> Option<BusyWith> {
    error.get_ref()?.downcast_ref::<Busy>().map(|busy| busy.with)
}

impl Busy {
    /// The refusal as a failure with its message. A `makemkvcon` ends by itself, or with the restart of the PC when
    /// Windows cannot end it, so the job waits for that as it waits for a missing one, and goes on by itself. An open
    /// window can stay open for days, so it stays a failure that names it (T35-R32).
    fn failure(&self) -> (Failure, String) {
        let failure = match self.with {
            BusyWith::Window => UNKNOWN,
            BusyWith::CommandLine => WAITS_FOR_THE_END,
        };
        (failure, self.to_string())
    }
}

/// S55's refusal as a failure with its message when `error` is that, else `error` itself. Def: T35-R32. Use: the
/// drivers and the engine's drive listing.
pub fn refused(error: io::Error) -> io::Result<(Failure, String)> {
    match error.get_ref().and_then(|inner| inner.downcast_ref::<Busy>()) {
        Some(busy) => Ok(busy.failure()),
        None => Err(error),
    }
}

/// The failure a call would be refused with now, None when no MakeMKV runs. A step asks before it touches a file that
/// an old `makemkvcon` may hold; its window can be open beside that one. Def: T35-R32. Use: the engine's steps.
pub fn makemkv_runs(host: &dyn Host) -> Option<(Failure, String)> {
    makemkv_among(host.running_processes()).map(|busy| busy.failure())
}

/// The failure that makes a job wait until a `makemkvcon` that runs has ended (T35-R32).
const WAITS_FOR_THE_END: Failure = Failure { class: FailureClass::ToolMissing, output: None };

/// Whether the `makemkvcon` of a run that was killed for `kill` is still there. A cancelled run counts as ended: it
/// keeps its own words, by which the app knows it.
fn stays(run: &RunResult, kill: Kill) -> bool {
    run.left_running && kill != Kill::Cancel
}

/// `message` of a run that failed, with `; ` and `MAKEMKV_STAYS` when its `makemkvcon` is still there (T35-R31).
fn with_the_process(message: String, run: &RunResult, kill: Kill) -> String {
    if stays(run, kill) {
        format!("{message}; {MAKEMKV_STAYS}")
    } else {
        message
    }
}

/// S55's refusal when a MakeMKV is among the processes `running`, whose names are as the host reported them. The
/// window can have a `makemkvcon` running beside it, so an open window counts wherever it stands in the list.
fn makemkv_among(mut running: Vec<String>) -> Option<Busy> {
    let stem = |name: &str| {
        let lower = name.to_lowercase();
        lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
    };
    running.retain(|name| MAKEMKV_PROCESSES.contains(&stem(name).as_str()));
    let open = running.iter().any(|name| stem(name) == MAKEMKV_WINDOW);
    let with = if open { BusyWith::Window } else { BusyWith::CommandLine };
    running.into_iter().next().map(|name| Busy { name, with })
}

/// The exit code for a message, or `none` when the process was killed or ended without one.
fn exit_text(run: &RunResult, kill: Kill) -> String {
    match (kill, run.exit_code) {
        (Kill::None, Some(code)) => code.to_string(),
        _ => "none".to_string(),
    }
}

/// Recognises a call's final message by its line prefix, only to start the exit wait (S57).
enum Ending {
    /// The first `MSG:5010`.
    DriveList,
    /// The first `TCOUNT` after a `MSG:5011`.
    Scan { seen_5011: bool },
    /// The first of `RIP_ENDINGS`.
    Rip,
    /// The first of `COPY_ENDINGS`.
    Copy,
}

impl Ending {
    fn of(call: &Call) -> Ending {
        match call {
            Call::DriveList => Ending::DriveList,
            Call::Scan => Ending::Scan { seen_5011: false },
            Call::Rip { .. } => Ending::Rip,
            Call::Backup => Ending::Copy,
        }
    }

    /// Whether `line` is a final message of the call.
    fn is_final(&mut self, line: &str) -> bool {
        match self {
            Ending::DriveList => line.starts_with("MSG:5010,"),
            Ending::Scan { seen_5011 } => {
                if line.starts_with("MSG:5011,") {
                    *seen_5011 = true;
                }
                *seen_5011 && line.starts_with("TCOUNT:")
            }
            Ending::Rip => RIP_ENDINGS.iter().any(|prefix| line.starts_with(prefix)),
            Ending::Copy => COPY_ENDINGS.iter().any(|prefix| line.starts_with(prefix)),
        }
    }
}

/// A rip's read errors within the last `READ_ERROR_WINDOW`, by the driver's own clock (T35-R8).
struct ReadErrorRate {
    rate: u32,
    seen: VecDeque<Instant>,
}

impl ReadErrorRate {
    fn new(rate: u32) -> ReadErrorRate {
        ReadErrorRate { rate, seen: VecDeque::new() }
    }

    /// Counts one read error at `at`, and says whether more than the rate came within the window that ends at `at`.
    /// Exactly the rate is not more.
    fn over(&mut self, at: Instant) -> bool {
        self.seen.push_back(at);
        while self.seen.front().is_some_and(|first| at.saturating_duration_since(*first) >= READ_ERROR_WINDOW) {
            self.seen.pop_front();
        }
        self.seen.len() > self.rate as usize
    }
}

/// The run all four drivers share (design part 5.3): S55's check, then `run_recorded` with no limit of its own, a
/// `LineReader` fed each line, `Progress` forwarded to `ctx.on_progress` once the call no longer only gets ready, an
/// `IndexMismatch` answered with a kill, and a watcher that copies `ctx.cancel`, kills once `limit` has passed since
/// the call started while no final message has come, and kills once `limits.exit_wait` has passed since the final
/// message (S57). A final message ends the limit, so a call that printed it and then hangs is the exit wait's, never
/// reported as past its limit (ruling at the final review). The result's `cancelled` reflects only `ctx.cancel`, and
/// its `timed_out` is true after the limit's or the exit wait's kill, or a watchdog's (below). After any kill it sleeps
/// `limits.after_kill` (S56). It sleeps too when the recorder gives `Err`, because the recorder kills the tool on its
/// error paths without saying so.
///
/// The watchdogs, before the final message only (T35-R5 to T35-R9, PU5-R13). The watcher thread of `run_watched`
/// decides them every `WATCH_EVERY`, by `Instant`s taken from `started`; the line callback restarts their counts.
/// Every line of standard output restarts the silence count, a `MSG:2003` line included (Z14). With `watch` None, as a
/// scan and a listing pass, `limits.no_line` without a line kills the run as `Kill::NoLine`. With `watch`, as a rip and
/// a copy pass: `limits.exit_wait` without a line kills it as `Kill::Silence`. A run that keeps printing read errors is
/// not silent, and this is what ends it: when a `MSG:2003` came since the last moved `PRGV`, and no `PRGV` has moved
/// for `limits.read_errors` (counted from the start when none ever moved), the run is killed as `Kill::ReadErrors`
/// (PU5-R13). The share is not asked before that kill, and the stall check does not start this count again. Each time
/// `limits.stall` passes since the start or the last moved `PRGV`, `watch.staging` is asked on the watcher thread, and
/// a share that does not answer kills the run as `Kill::ShareLost`, unless progress moved while it was asked, while a
/// healthy one gives `watch.struggling(NoProgress)` and starts the count again. A cancel raised during that check wins
/// once the share has answered. In the line callback, more than `limits.read_error_rate` read errors within 60 s give
/// `watch.struggling(ReadErrors)`, once per run. These kills also set `timed_out`.
///
/// The last value of the result says whether the final message came.
fn run_makemkv(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    out: &Path,
    limit: Option<Duration>,
    call: Call,
    watch: Option<&RipWatch>,
) -> io::Result<(RunResult, RunSummary, Kill, bool)> {
    if let Some(busy) = makemkv_among(ctx.host.running_processes()) {
        return Err(io::Error::new(io::ErrorKind::ResourceBusy, busy));
    }
    let mut ending = Ending::of(&call);
    let mut reader = LineReader::new(call);
    let final_at: OnceLock<Instant> = OnceLock::new();
    // The watcher's reason for raising the inner cancel token of `run_watched`, the first one only.
    let reason: OnceLock<Kill> = OnceLock::new();
    let mut line_kill = false;
    // Taken before the spawn, as `run_recorded`'s own limit clock is (Ruling R29.c2b).
    let started = Instant::now();
    // The last line of standard output and the last progress, in milliseconds since `started`.
    let last_line = AtomicU64::new(0);
    let last_progress = AtomicU64::new(0);
    // PU5-R13's own clock, the last moved `PRGV` alone (the stall check restarts `last_progress`), and whether a read
    // error came since that move.
    let last_moved = AtomicU64::new(0);
    let erring = AtomicBool::new(false);
    let mut read_errors = ReadErrorRate::new(ctx.limits.read_error_rate);
    let mut read_errors_marked = false;
    let cancel = ctx.cancel.clone();
    let (exit_wait, stall, no_line) = (ctx.limits.exit_wait, ctx.limits.stall, ctx.limits.no_line);
    let (final_ref, reason_ref) = (&final_at, &reason);
    let (line_ref, progress_ref) = (&last_line, &last_progress);
    let (moved_ref, erring_ref) = (&last_moved, &erring);
    let read_limit = ctx.limits.read_errors;
    // How long since a clock's last mark.
    let quiet = move |clock: &AtomicU64| {
        started.elapsed().saturating_sub(Duration::from_millis(clock.load(Ordering::SeqCst)))
    };
    // `done` says the run has returned, which `run_watched` keeps.
    let verdict = move |done: &AtomicBool| -> Option<Kill> {
        if cancel.is_cancelled() {
            return Some(Kill::Cancel);
        }
        if let Some(at) = final_ref.get() {
            return (at.elapsed() >= exit_wait).then_some(Kill::ExitWait);
        }
        if limit.is_some_and(|limit| started.elapsed() >= limit) {
            return Some(Kill::Limit);
        }
        let Some(watch) = watch else {
            return (quiet(line_ref) >= no_line).then_some(Kill::NoLine);
        };
        if quiet(line_ref) >= exit_wait {
            return Some(Kill::Silence);
        }
        if erring_ref.load(Ordering::SeqCst) && quiet(moved_ref) >= read_limit {
            return Some(Kill::ReadErrors);
        }
        if quiet(progress_ref) < stall {
            return None;
        }
        let health = (watch.staging)();
        if cancel.is_cancelled() {
            return Some(Kill::Cancel);
        }
        if done.load(Ordering::SeqCst) || final_ref.get().is_some() {
            return None;
        }
        if !health.share_healthy() {
            // A share that hung and came back during the check lets MakeMKV move again: a working rip is kept.
            if quiet(progress_ref) < stall {
                return None;
            }
            return Some(Kill::ShareLost);
        }
        (watch.struggling)(Struggle::NoProgress);
        progress_ref.store(ms_since(started), Ordering::SeqCst);
        None
    };
    // The first kill's reason is kept; `run_watched` then raises the inner token and asks no more.
    let decide = move |done: &AtomicBool| match verdict(done) {
        Some(kill) => {
            let _ = reason_ref.set(kill);
            true
        }
        None => false,
    };
    let ran = run_watched(ctx, decide, |inner_ctx| {
        run_recorded(inner_ctx, program, args, out, None, false, &mut |line| {
            last_line.store(ms_since(started), Ordering::SeqCst);
            let line = line.strip_suffix('\r').unwrap_or(line);
            if ending.is_final(line) {
                let _ = final_at.set(Instant::now());
            }
            let mut action = LineAction::Continue;
            for event in reader.feed(line) {
                match event {
                    LineEvent::Progress { fraction, gets_ready, moved } => {
                        if moved {
                            let now = ms_since(started);
                            last_progress.store(now, Ordering::SeqCst);
                            last_moved.store(now, Ordering::SeqCst);
                            erring.store(false, Ordering::SeqCst);
                        }
                        // The opening of the disc moves the limits' clocks, but it is no share of the work.
                        if !gets_ready {
                            (ctx.on_progress)(fraction);
                        }
                    }
                    LineEvent::IndexMismatch => {
                        line_kill = true;
                        action = LineAction::Kill;
                    }
                    LineEvent::ReadError => {
                        erring.store(true, Ordering::SeqCst);
                        let over = read_errors.over(Instant::now());
                        if let Some(watch) = watch.filter(|_| over && !read_errors_marked && final_at.get().is_none()) {
                            read_errors_marked = true;
                            (watch.struggling)(Struggle::ReadErrors);
                        }
                    }
                    // A licence message does not kill the run: MakeMKV ends it itself (S59).
                    LineEvent::Licence { .. } | LineEvent::ProfileRejected { .. } => {}
                }
            }
            action
        })
    });
    let mut run = match ran {
        Ok(run) => run,
        Err(error) => {
            std::thread::sleep(ctx.limits.after_kill);
            return Err(error);
        }
    };
    // `run_recorded` records a raised `inner`, whose reason the watcher set, and not a line kill.
    let kill = if run.cancelled {
        reason.get().copied().unwrap_or(Kill::Cancel)
    } else if line_kill {
        Kill::LineKill
    } else {
        Kill::None
    };
    run.cancelled = ctx.cancel.is_cancelled();
    run.timed_out = matches!(
        kill,
        Kill::Limit | Kill::ExitWait | Kill::Silence | Kill::NoLine | Kill::ShareLost | Kill::ReadErrors
    );
    if kill != Kill::None {
        std::thread::sleep(ctx.limits.after_kill);
    }
    Ok((run, reader.finish(), kill, final_at.get().is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn flags(debug: bool) -> MakemkvFlags {
        MakemkvFlags { minlength_s: 120, cache_mb: 1024, profile: PathBuf::from("p"), debug }
    }

    fn drv(fields: &[&str]) -> Vec<String> {
        fields.iter().map(|field| field.to_string()).collect()
    }

    #[test]
    fn scan_args_match_the_design() {
        assert_eq!(
            scan_args(&flags(false), Source::Disc(0)),
            ["-r", "--messages=-stdout", "--progress=-same", "--minlength=120", "--cache=1024", "--profile=p", "info", "disc:0"]
        );
        assert_eq!(
            scan_args(&flags(true), Source::Disc(2)),
            ["-r", "--messages=-stdout", "--progress=-same", "--debug", "--minlength=120", "--cache=1024", "--profile=p", "info", "disc:2"]
        );
    }

    #[test]
    fn rip_args_end_with_the_title_index_and_folder() {
        assert_eq!(
            rip_args(&flags(false), Source::Disc(1), 3, Path::new("dir")),
            ["-r", "--messages=-stdout", "--progress=-same", "--minlength=120", "--cache=1024", "--profile=p", "mkv", "disc:1", "3", "dir"]
        );
    }

    /// T36-R17 and F3, F4: a copy is scanned and extracted through `file:<folder>` with the scan's flags, a disc
    /// through `disc:<n>`.
    #[test]
    fn a_copy_folder_is_written_as_file_and_a_drive_as_disc() {
        let copy = Path::new("staging").join("j-1").join("backup");
        assert_eq!(Source::Disc(2).to_string(), "disc:2");
        assert_eq!(Source::Copy(&copy).to_string(), format!("file:{}", copy.display()));
        let file = format!("file:{}", copy.display());
        assert_eq!(
            scan_args(&flags(false), Source::Copy(&copy)),
            [
                "-r", "--messages=-stdout", "--progress=-same", "--minlength=120", "--cache=1024", "--profile=p",
                "info", file.as_str(),
            ]
        );
        assert_eq!(
            rip_args(&flags(true), Source::Copy(&copy), 17, Path::new("dir")),
            [
                "-r", "--messages=-stdout", "--progress=-same", "--debug", "--minlength=120", "--cache=1024",
                "--profile=p", "mkv", file.as_str(), "17", "dir",
            ]
        );
    }

    /// EXP-03 and the trial: the copy runs with `-r`, the messages, the progress, `--debug` when on and the cache, then
    /// `backup --decrypt disc:<n> <folder>`. No `--minlength` and no `--profile`.
    #[test]
    fn the_copy_command_has_no_minlength_and_no_profile() {
        assert_eq!(
            backup_args(&flags(false), 0, Path::new("backup")),
            ["-r", "--messages=-stdout", "--progress=-same", "--cache=1024", "backup", "--decrypt", "disc:0", "backup"]
        );
        assert_eq!(
            backup_args(&flags(true), 2, Path::new("backup")),
            [
                "-r", "--messages=-stdout", "--progress=-same", "--debug", "--cache=1024", "backup", "--decrypt",
                "disc:2", "backup",
            ]
        );
    }

    /// T36-R6: a copy's exit wait starts at its `MSG:5069`, `MSG:5070` or `MSG:5079`, and at no rip's final message.
    #[test]
    fn a_copy_ends_at_5069_5070_or_5079() {
        for line in ["MSG:5069,0,0,\"x\",\"x\"", "MSG:5070,128,0,\"x\",\"x\"", "MSG:5079,0,0,\"x\",\"x\""] {
            assert!(Ending::of(&Call::Backup).is_final(line), "{line}");
        }
        for line in ["MSG:5036,0,1,\"x\",\"x\",\"1\"", "MSG:5005,0,1,\"x\",\"x\",\"1\"", "MSG:5081,0,0,\"x\",\"x\"",
            "MSG:5072,0,0,\"x\",\"x\"", "MSG:50700,0,0,\"x\",\"x\""]
        {
            assert!(!Ending::of(&Call::Backup).is_final(line), "{line}");
        }
    }

    #[test]
    fn the_drive_listing_gets_debug_after_r_when_debug_is_on() {
        assert_eq!(drive_list_args(false), ["-r", "--cache=1", "info", "disc:9999"]);
        assert_eq!(drive_list_args(true), ["-r", "--debug", "--cache=1", "info", "disc:9999"]);
    }

    #[test]
    fn the_drive_index_is_the_drv_line_whose_seventh_field_is_the_drive_id() {
        let drives = vec![
            drv(&["0", "2", "999", "12", "BD-RE DRIVE A 1.00 SERIAL", "DISC", "D:"]),
            drv(&["1", "2", "999", "12", "BD-RE DRIVE B 1.00 SERIAL", "OTHER", "E:"]),
            drv(&["2", "256", "999", "0", "", "", ""]),
            drv(&["x", "2", "999", "12", "BROKEN", "", "F:"]),
            drv(&["3", "2", "999"]),
        ];
        assert_eq!(drive_index(&drives, "D:"), Some(0));
        assert_eq!(drive_index(&drives, "E:"), Some(1));
        assert_eq!(drive_index(&drives, "F:"), None);
        assert_eq!(drive_index(&drives, "G:"), None);
    }

    #[test]
    fn the_drive_index_requires_an_exact_match_of_the_seventh_field() {
        let drives = vec![drv(&["0", "2", "999", "12", "BD-RE DRIVE A 1.00 SERIAL", "DISC", "D:"])];
        assert_eq!(drive_index(&drives, "D:"), Some(0));
        assert_eq!(drive_index(&drives, "D:\\"), None);
        assert_eq!(drive_index(&drives, "d:"), None);
    }

    /// EP-R17: the window is told from the command line. A `makemkvcon` can run beside an open window, so the window
    /// counts wherever it stands in the list; the text names the first process, as before.
    #[test]
    fn makemkvs_window_is_told_from_its_command_line() {
        for (running, name, with) in [
            (&["makemkv.exe"][..], "makemkv.exe", BusyWith::Window),
            (&["explorer.exe", "MakeMKV.exe"], "MakeMKV.exe", BusyWith::Window),
            (&["makemkvcon64.exe"], "makemkvcon64.exe", BusyWith::CommandLine),
            (&["makemkvcon.exe"], "makemkvcon.exe", BusyWith::CommandLine),
            (&["makemkvcon64.exe", "makemkv.exe"], "makemkvcon64.exe", BusyWith::Window),
            (&["makemkv", "makemkvcon"], "makemkv", BusyWith::Window),
        ] {
            let busy = makemkv_among(running.iter().map(|name| name.to_string()).collect()).unwrap();
            assert_eq!(busy, Busy { name: name.to_string(), with }, "{running:?}");
            let error = io::Error::new(io::ErrorKind::ResourceBusy, busy);
            assert_eq!(error.to_string(), format!("another MakeMKV process is running: {name}"));
            assert_eq!(busy_with(&error), Some(with), "{running:?}");
        }
        assert_eq!(makemkv_among(vec!["explorer.exe".to_string(), "makemkv-helper.exe".to_string()]), None);
        assert_eq!(busy_with(&io::Error::from(io::ErrorKind::ResourceBusy)), None);
        assert_eq!(busy_with(&io::Error::new(io::ErrorKind::ResourceBusy, "the file is in use")), None);
    }

    use lazymkv_core::job::Tool;
    use lazymkv_platform::Host;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct KeyHost { log: Option<PathBuf>, key: Option<String> }

    impl Host for KeyHost {
        fn now_unix(&self) -> u64 { 0 }
        fn now_ms(&self) -> u64 { 0 }
        fn local_date(&self) -> String { String::new() }
        fn local_time(&self, _: u64) -> String { String::new() }
        fn makemkv_app_key(&self) -> Option<String> { self.key.clone() }
        fn makemkv_debug_log(&self) -> Option<PathBuf> { self.log.clone() }
        fn running_processes(&self) -> Vec<String> { Vec::new() }
        fn volume_label(&self, _: &Path) -> Option<String> { None }
        fn default_install_path(&self, _: Tool) -> Option<PathBuf> { None }
        fn user_writable(&self, _: &Path) -> bool { false }
    }

    fn now() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
    }

    #[test]
    fn the_debug_log_is_saved_with_the_key_removed() {
        let dir = crate::testutil::temp_dir("debug-key");
        let log = dir.join("MakeMKV_log.txt");
        std::fs::write(&log, b"key ABC and ABC again, caf\xe9\n").unwrap();
        let host = KeyHost { log: Some(log), key: Some("ABC".to_string()) };
        save_debug_log(&host, now() - 60, &dir.join("scan.txt")).unwrap();
        assert_eq!(std::fs::read(dir.join("scan.txt.makemkv-debug.txt")).unwrap(),
            b"key [app_Key removed] and [app_Key removed] again, caf\xe9\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_debug_log_older_than_the_call_is_not_saved() {
        let dir = crate::testutil::temp_dir("debug-old");
        let log = dir.join("MakeMKV_log.txt");
        std::fs::write(&log, b"old").unwrap();
        let host = KeyHost { log: Some(log.clone()), key: None };
        assert_eq!(save_debug_log(&host, now() + 3600, &dir.join("scan.txt")),
            Err(format!("{}: the debug log is older than the call", log.display())));
        assert!(!dir.join("scan.txt.makemkv-debug.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_debug_log_is_reported_not_saved() {
        let dir = crate::testutil::temp_dir("debug-missing");
        let log = dir.join("MakeMKV_log.txt");
        let host = KeyHost { log: Some(log.clone()), key: None };
        assert_eq!(save_debug_log(&host, now(), &dir.join("scan.txt")),
            Err(format!("{}: no debug log was written", log.display())));
        let none = KeyHost { log: None, key: None };
        assert_eq!(save_debug_log(&none, now(), &dir.join("scan.txt")),
            Err("MakeMKV's debug log path is not known".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review round 1 of pull request 3 (V14): a debug log that is a link is refused, not followed, so a link planted
    /// where MakeMKV writes its log makes the elevated engine copy no other file into the data folder (S61, design part
    /// 7.2).
    #[cfg(windows)]
    #[test]
    fn a_debug_log_that_is_a_link_is_not_saved() {
        use std::io::Write;

        let dir = crate::testutil::temp_dir("debug-link");
        let target = dir.join("target.txt");
        std::fs::write(&target, b"not a debug log").unwrap();
        let log = dir.join("MakeMKV_log.txt");
        if let Err(error) = std::os::windows::fs::symlink_file(&target, &log) {
            let line = format!("skipped: a file symlink could not be created: {error}\n");
            let _ = std::io::stderr().write_all(line.as_bytes());
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let host = KeyHost { log: Some(log.clone()), key: None };
        let saved = save_debug_log(&host, now() - 60, &dir.join("scan.txt"));
        // assert!, not assert_eq!: a failure would print the temporary folder's path, which holds the account name.
        assert!(saved == Err(format!("{}: the debug log is a link, not a file", log.display())),
            "the link was not refused as a link; saved: {}", saved.is_ok());
        assert!(!dir.join("scan.txt.makemkv-debug.txt").exists(), "a copy was written through the link");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T35-R4: a message the table names with a class other than `Licence` fails the title with that class and the
    /// message's text, before the summary and the title folder are read.
    #[test]
    fn a_classed_message_of_another_class_fails_the_title_with_it() {
        let run = RunResult {
            exit_code: Some(0),
            lines: 0,
            elapsed_ms: 0,
            started_unix: 0,
            timed_out: false,
            cancelled: false,
            left_running: false,
            stdout: Vec::new(),
        };
        let text = "the drive cannot read this disc".to_string();
        let message = robot::Message { code: 9999, text, params: Vec::new() };
        let summary = RunSummary { classed: Some((FailureClass::DriveIncapable, message)), ..RunSummary::default() };
        let staging = || StagingHealth { unanswered: None, out_of_space: false };
        let dir = Path::new("no-such-title-folder");
        assert_eq!(
            rip_outcome(&run, &summary, Kill::None, dir, &staging),
            RipOutcome::Failed {
                failure: Failure { class: FailureClass::DriveIncapable, output: None },
                message: "the drive cannot read this disc".to_string(),
            }
        );
    }

    fn killed_run() -> RunResult {
        RunResult {
            exit_code: None,
            lines: 0,
            elapsed_ms: 0,
            started_unix: 0,
            timed_out: true,
            cancelled: false,
            left_running: false,
            stdout: Vec::new(),
        }
    }

    /// T35-R6: a rip ended for a lost share is `Output` with `ShareUnreachable` and sentence 8, and the share is not
    /// asked again.
    #[test]
    fn a_rip_ended_for_a_lost_share_fails_as_output_without_asking_again() {
        use lazymkv_core::job::OutputCause;

        let staging = || -> StagingHealth { panic!("the share was asked already") };
        let outcome = rip_outcome(&killed_run(), &RunSummary::default(), Kill::ShareLost, Path::new("none"), &staging);
        assert_eq!(
            outcome,
            RipOutcome::Failed {
                failure: Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) },
                message: RIP_SHARE_LOST.to_string(),
            }
        );
    }

    /// T35-R7: a rip killed for silence or by the exit wait is classed by the share check with "read errors" true, so
    /// the share and the summary's write error come first and a healthy share gives `MediaReadError`. OR-5: a lost
    /// share adds `; ` and sentence 13.
    #[test]
    fn a_rip_that_did_not_exit_is_classed_with_read_errors() {
        use lazymkv_core::job::OutputCause;

        let exit_wait = format!("{EXIT_WAIT_PASSED}: process did not exit");
        let silent_lost = format!("{RIP_SILENT}; S does not answer (gone)");
        let read = Failure { class: FailureClass::MediaReadError, output: None };
        let output = |cause| Failure { class: FailureClass::Output, output: Some(cause) };
        let written = RunSummary { write_error: true, ..RunSummary::default() };
        let cases = [
            (Kill::Silence, true, false, RunSummary::default(), read, RIP_SILENT),
            (Kill::ExitWait, true, false, RunSummary::default(), read, exit_wait.as_str()),
            (Kill::Silence, false, false, RunSummary::default(), output(OutputCause::ShareUnreachable), &silent_lost),
            (Kill::Silence, true, true, RunSummary::default(), output(OutputCause::OutOfSpace), RIP_SILENT),
            (Kill::ExitWait, true, false, written, output(OutputCause::WriteError), exit_wait.as_str()),
        ];
        for (kill, share_healthy, out_of_space, summary, failure, message) in cases {
            let unanswered = (!share_healthy).then(|| "S does not answer (gone)".to_string());
            let staging = || StagingHealth { unanswered: unanswered.clone(), out_of_space };
            assert_eq!(
                rip_outcome(&killed_run(), &summary, kill, Path::new("none"), &staging),
                RipOutcome::Failed { failure, message: message.to_string() },
                "{kill:?}"
            );
        }
    }

    /// T35-R8: more than the rate within 60 s is over it; exactly the rate is not, and an error 60 s old no longer
    /// counts.
    #[test]
    fn read_errors_are_over_the_rate_only_past_it_within_a_minute() {
        let start = Instant::now();
        let mut rate = ReadErrorRate::new(2);
        assert!(!rate.over(start));
        assert!(!rate.over(start + Duration::from_secs(1)));
        assert!(rate.over(start + Duration::from_secs(59)), "three within a minute");
        let mut rate = ReadErrorRate::new(2);
        assert!(!rate.over(start));
        assert!(!rate.over(start + Duration::from_secs(30)));
        assert!(!rate.over(start + Duration::from_secs(60)), "the first is 60 s old and no longer counts");
        let mut none = ReadErrorRate::new(0);
        assert!(none.over(start), "a rate of 0: one error is more");
    }

    /// Review round 1, V6: a title folder that cannot be listed still reads the staging health, once, and is classed
    /// with it like any failed title (spec 10.2: the share first, then a write error).
    #[test]
    fn a_title_folder_that_cannot_be_listed_reads_the_staging_health_once() {
        use lazymkv_core::job::OutputCause;
        use std::cell::Cell;

        let scratch = crate::testutil::temp_dir("rip-unlisted");
        let dir = scratch.join("t00-00800");
        std::fs::write(&dir, b"not a folder").unwrap();
        let unlisted = std::fs::read_dir(&dir).unwrap_err();
        assert_ne!(unlisted.kind(), std::io::ErrorKind::NotFound, "the guard: a file is not a missing folder");
        let run = RunResult {
            exit_code: Some(0),
            lines: 0,
            elapsed_ms: 0,
            started_unix: 0,
            timed_out: false,
            cancelled: false,
            left_running: false,
            stdout: Vec::new(),
        };
        let summary = RunSummary { title_failed: true, write_error: true, ..RunSummary::default() };
        for (share_healthy, cause) in [(true, OutputCause::WriteError), (false, OutputCause::ShareUnreachable)] {
            let calls = Cell::new(0);
            let unanswered = (!share_healthy).then(|| "S does not answer (gone)".to_string());
            let staging = || {
                calls.set(calls.get() + 1);
                StagingHealth { unanswered: unanswered.clone(), out_of_space: false }
            };
            match rip_outcome(&run, &summary, Kill::None, &dir, &staging) {
                RipOutcome::Failed { failure, message } => {
                    assert_eq!(failure, Failure { class: FailureClass::Output, output: Some(cause) });
                    assert!(message.starts_with("MakeMKV reported the title failed (exit code 0); "), "{message}");
                    assert!(message.contains(&dir.display().to_string()), "{message}");
                    // OR-5: a lost share's sentence 13 comes last.
                    assert_eq!(message.ends_with("; S does not answer (gone)"), !share_healthy, "{message}");
                }
                other => panic!("expected Failed, got {other:?}"),
            }
            assert_eq!(calls.get(), 1, "staging is read once");
        }
        let _ = std::fs::remove_dir_all(&scratch);
    }

    fn exited_run() -> RunResult {
        RunResult {
            exit_code: Some(0),
            lines: 0,
            elapsed_ms: 0,
            started_unix: 0,
            timed_out: false,
            cancelled: false,
            left_running: false,
            stdout: Vec::new(),
        }
    }

    /// T35-E33: a title folder whose listing does not answer is a lost share at once, whatever the summary says:
    /// `Output` with `ShareUnreachable`, the message of the summary and then the did-not-answer sentence, and the
    /// staging share is not asked.
    #[test]
    fn a_rip_whose_listing_does_not_answer_fails_as_a_lost_share_without_asking_staging() {
        use lazymkv_core::job::OutputCause;
        use std::cell::Cell;

        let dir = Path::new("title-folder");
        let silent = did_not_answer(&dir.display().to_string(), SHARE_CALL_LIMIT);
        let saved = RunSummary { title_saved: true, ..RunSummary::default() };
        let failed = RunSummary { title_failed: true, ..RunSummary::default() };
        let cases = [
            (saved, "the title folder could not be listed (exit code 0)"),
            (failed, "MakeMKV reported the title failed (exit code 0)"),
            (RunSummary::default(), "the rip ended without a success summary (exit code 0)"),
        ];
        for (summary, start) in cases {
            let calls = Cell::new(0);
            let staging = || {
                calls.set(calls.get() + 1);
                StagingHealth { unanswered: None, out_of_space: false }
            };
            let list = |_: &Path| -> Option<io::Result<Vec<PathBuf>>> { None };
            assert_eq!(
                rip_outcome_listing(&exited_run(), &summary, Kill::None, dir, &staging, &list),
                RipOutcome::Failed {
                    failure: Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) },
                    message: format!("{start}; {silent}"),
                }
            );
            assert_eq!(calls.get(), 0, "staging was asked for {start}");
        }
    }

    /// T35-E33: a listing that answers with an error is still classed by the staging share, as before.
    #[test]
    fn a_rip_whose_listing_answers_with_an_error_is_still_classed_by_staging() {
        use std::cell::Cell;

        let summary = RunSummary { title_failed: true, read_errors: true, ..RunSummary::default() };
        let calls = Cell::new(0);
        let staging = || {
            calls.set(calls.get() + 1);
            StagingHealth { unanswered: None, out_of_space: false }
        };
        let list = |_: &Path| Some(Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused")));
        match rip_outcome_listing(&exited_run(), &summary, Kill::None, Path::new("title-folder"), &staging, &list) {
            RipOutcome::Failed { failure, message } => {
                assert_eq!(failure, Failure { class: FailureClass::MediaReadError, output: None });
                assert!(message.ends_with("; title-folder: refused"), "{message}");
            }
            other => panic!("expected Failed, got {other:?}"),
        }
        assert_eq!(calls.get(), 1);
    }

    /// The verdict of a scan that ended by itself with exit code 0 and printed one `MSG` line for each of `codes`, then
    /// `after`.
    fn scan_of(codes: &[u32], after: &[&str]) -> ScanOutcome {
        let mut reader = LineReader::new(Call::Scan);
        for code in codes {
            reader.feed(&format!("MSG:{code},0,0,\"message {code}\",\"message {code}\""));
        }
        for line in after {
            reader.feed(line);
        }
        scan_outcome(&exited_run(), reader.finish(), Kill::None)
    }

    /// MakeMKV prints 3032 also for discs it then reads: a scan that completes is done.
    #[test]
    fn a_scan_with_3032_that_completes_is_done() {
        let ended = scan_of(&[3032, 5011], &["TCOUNT:1"]);
        assert!(matches!(&ended, ScanOutcome::Done { summary, .. } if summary.region_mismatch), "{ended:?}");
    }

    #[test]
    fn a_scan_with_3032_that_ends_early_names_the_region() {
        let message = format!("{WRONG_REGION}: the scan ended without MSG:5011 and a TCOUNT line (exit code 0)");
        assert_eq!(scan_of(&[3032], &[]), ScanOutcome::Failed { failure: UNKNOWN, message });
    }

    #[test]
    fn a_licence_message_beside_3032_stays_the_cause() {
        let failure = Failure { class: FailureClass::Licence, output: None };
        for codes in [[3032, 5021], [5021, 3032]] {
            let message = "message 5021".to_string();
            assert_eq!(scan_of(&codes, &[]), ScanOutcome::Failed { failure, message }, "{codes:?}");
        }
    }

    /// SU-R3: the message that the free trial runs fails no scan. One that it is over does, beside a whole list too.
    #[test]
    fn a_scan_in_the_trial_is_a_whole_scan() {
        let whole = scan_of(&[5050, 3307, 3307, 5011], &["TCOUNT:2"]);
        assert!(matches!(&whole, ScanOutcome::Done { summary, .. } if summary.trial), "{whole:?}");
        let failure = Failure { class: FailureClass::Licence, output: None };
        let over = ScanOutcome::Failed { failure, message: "message 5055".to_string() };
        assert_eq!(scan_of(&[5050, 5055, 3307, 3307, 5011], &["TCOUNT:2"]), over);
    }

    /// The staging share of the OR-5 tests: not answering, with sentence 13 for the root `S`.
    fn lost_staging() -> StagingHealth {
        StagingHealth { unanswered: Some("S does not answer (gone)".to_string()), out_of_space: false }
    }

    /// OR-5 of 2026-12-14 (AC-4 of phase 3's acceptance): a title MakeMKV failed itself while the staging share does
    /// not answer waits for the share, and its message says so: MakeMKV's verdict, `; ` and sentence 13. A healthy
    /// share leaves the verdict alone.
    #[test]
    fn a_title_makemkv_failed_on_a_lost_share_says_the_share_does_not_answer() {
        use lazymkv_core::job::OutputCause;

        let summary = RunSummary { title_failed: true, ..RunSummary::default() };
        let list = |_: &Path| -> Option<io::Result<Vec<PathBuf>>> { Some(Ok(Vec::new())) };
        let dir = Path::new("title-folder");
        assert_eq!(
            rip_outcome_listing(&exited_run(), &summary, Kill::None, dir, &lost_staging, &list),
            RipOutcome::Failed {
                failure: Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) },
                message: "MakeMKV reported the title failed (exit code 0); S does not answer (gone)".to_string(),
            }
        );
        let healthy = || StagingHealth { unanswered: None, out_of_space: false };
        assert_eq!(
            rip_outcome_listing(&exited_run(), &summary, Kill::None, dir, &healthy, &list),
            RipOutcome::Failed { failure: UNKNOWN, message: "MakeMKV reported the title failed (exit code 0)".into() }
        );
    }

    /// OR-5: a copy classed by a staging share that does not answer says so too, whether it ended by itself or was
    /// killed for silence.
    #[test]
    fn a_copy_failed_on_a_lost_share_says_the_share_does_not_answer() {
        use lazymkv_core::job::OutputCause;

        let lost = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
        let ended = copy_outcome(&exited_run(), &RunSummary::default(), Kill::None, &lost_staging);
        let message = "the copy ended without MSG:5070 (exit code 0); S does not answer (gone)".to_string();
        assert_eq!(ended, CopyOutcome::Failed { failure: lost, message });
        let silent = copy_outcome(&killed_run(), &RunSummary::default(), Kill::Silence, &lost_staging);
        let message = format!("{RIP_SILENT}; S does not answer (gone)");
        assert_eq!(silent, CopyOutcome::Failed { failure: lost, message });
    }
}
