//! lazymkv-engine: the job-owner loop over core::job::reduce, the job store, the IPC (inter-process communication) server and the self-test (design parts 4.1, 4.4, 7.3).

/// When the engine starts the desktop app, and when it stops trying (its design, part 7.1). Def: the desktop app's
/// engine part, task 5.
mod app_run;
mod arrival;
/// The backup of the settings and records before a new version's first start. Def: the installer's small protections.
mod backup;
/// A value that is tried before it is saved, and a folder that is made (`check_value`, `make_folder`). Def and use: the
/// desktop app's engine part, task 12.
mod check_value;
mod cleanup;
/// The `discard_preview` request's worker, which counts a job's staging folder off the owner thread (phase 3 design,
/// part 6.8; ruling T32-R7). Def: P3-T10. Use: P3-T15, P3-T16.
mod discard;
mod emptying;
mod extras;
mod file_phase;
/// The look at the library for a folder that the job's film or show already has (the library folders plan, LF-R1 to
/// LF-R4). Def: LF-T3.
mod folders;
/// The `identity_search` request's worker, which asks TMDb for a name off the owner thread (ruling T34-R13). Def: phase
/// 3 pull request 4, Task 10.
mod identity;
mod ipc_server;
/// Looks at how far a step's program is, while it runs. Def and use: the expected times.
mod look;
/// The job's side of keeping a Java menu's files while it is `Detected`, shared by the new job's recording and the
/// Fingerprint step (plan: agent mode step 3, KF-9 to KF-14).
mod menu_keep;
/// Agent mode's engine step: the job's menu map made by the runner with the user's own rights (SC-1 to SC-21).
mod menu_map;
/// Where a job's menu runtime, its launcher and its Java 8 are found, and the access entry on the release's runtime
/// folder (agent mode's menu runtime, step 3).
mod menu_runtime;
/// The engine on Windows (design parts 3.1 to 3.8). Def: T3-23. Use: T3-23.
#[cfg(windows)]
pub mod native;
mod notify;
/// lazymkv's own folders, which no folder of the settings may lie in or hold (the installer's small protections).
mod own_folders;
mod owner;
mod pace;
mod passes;
/// The check a `refinalise` runs: whether a filed job's rip is still there to be filed again (phase 3 design, part 7;
/// ruling T33-R3). Def: T33-12.
mod refile;
mod relay;
mod restart;
/// The `review` request's worker, which builds the job's review document off the owner thread (phase 3 design, part
/// 6.2). Def: P3-T9. Use: P3-T13, P3-T14, P3-T16.
mod review_build;
/// The job's review answers, `review.json`, and its review labels, `review-labels.json` (phase 3 design, parts 6.4,
/// 6.6). Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
mod review_store;
/// Room made from filed jobs' rips before a job waits for space (design part 9.5; T35-R21 to T35-R25). Def: T35-13.
mod room;
/// The `score` request's worker, which counts the job histories off the owner thread (PU-7). Def: LF-T8.
mod score;
mod selftest;
mod selftest_menu;
mod space;
mod staged;
mod step10;
mod step10a;
mod steps;
mod store;
#[cfg(any(test, feature = "testkit"))]
pub mod testkit;
mod timers;
mod tuning;
/// The watcher that starts a crashed engine again (the installer design, part 6.2). Def: the installer's watcher,
/// task 1. Use: the installer's watcher, task 2.
pub mod watcher;
/// The words of the owner's messages (spec 12); `notify` delivers them.
mod words;

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use lazymkv_dev::Args;
use lazymkv_tools::Limits;

use crate::watcher::{RESTARTED_AFTER, WATCHED};

pub use app_run::AppTimes;
pub use menu_map::{AgentSeam, RuntimeAccess, LAUNCHER_NAME, MENU_PROFILE, MENU_WORK_DIR};
pub use notify::{NotifySink, WebhookSink, ATTEMPT_WAITS_S, NOTIFY_DRAIN_S};
pub use owner::{start, EngineHandle, JobContext, Services, ShutdownHandle, StepResult, StepRunner};
pub use timers::{StdTimers, Timers};

/// The engine's start-up configuration (design parts 3.5, 3.6, 9.5; S44): the data folder, the resources folder the
/// tool lookup reads second, limits that replace `Limits::from_settings` (tests only), the `PATH` the tool lookup reads
/// last, the `lazymkvctl` the `command` relay runs, the console writer, the OCR worker and, for tests only, its cap
/// override. Def: T21, T5-15. Use: T22 to T29, T5-15.
pub struct EngineConfig {
    /// The data folder (`--data DIR`, design part 3.5).
    pub data: PathBuf,
    /// lazymkv's own folders, in which no folder of the settings may lie and which none may hold (SP-R1):
    /// `own_folders::own_folders` in a native run, the data folder and a made-up program folder in the testkit harness.
    /// Def and use: the installer's small protections.
    pub own_folders: Vec<PathBuf>,
    /// The resources folder the tool lookup reads second (design part 3.6).
    pub resources: Option<PathBuf>,
    /// Limits that replace `Limits::from_settings`, for tests only.
    pub limits_override: Option<Limits>,
    /// The `PATH` the tool lookup reads last (design part 3.6).
    pub path_var: Option<OsString>,
    /// The `lazymkvctl` the `command` relay runs as its child (design part 9.5); None refuses `command` with
    /// `COMMAND_NO_CTL`. Def: T3-10. Use: T3-22, T3-23.
    pub ctl: Option<PathBuf>,
    /// Where every engine.log line is also written: standard error in a console run (design part 3.5), the harness's
    /// buffer in tests; None writes engine.log only. It is written by a thread of its own from a bounded queue, so no
    /// engine thread waits on it; a full queue drops the console copy only (review round 1 of pull request 3, V5).
    /// Def: T3-10. Use: T3-10, T3-23, PR #14 review round 1 (V5).
    pub console: Option<Box<dyn Write + Send>>,
    /// The cleanup's period in minutes (design part 5.9; Ruling T4-R11): Some runs a pass at start and then each
    /// period on a thread of its own; None runs none (tests). Def: T4-11. Use: T4-11, T4-17.
    pub cleanup_minutes: Option<u32>,
    /// The OCR worker step 10 starts (design parts 10.2, 10.7; K2): `native::binary_paths`' sibling `lazymkv-ocr` in a
    /// native run, the stand-in copy in the testkit harness. None, or a path that is not a file, fails a title that
    /// needs step 10 with `OCR_MISSING`. Def: T5-15. Use: T5-15.
    pub ocr: Option<PathBuf>,
    /// The time cap that replaces `time_cap_s(events)` for every worker run, for tests only, as `limits_override` is
    /// (design part 10.8; T5-R10, T5-R58): no settings key reads it and the native main passes None. Def: T5-15. Use:
    /// T5-15.
    pub ocr_cap_override: Option<Duration>,
    /// The runner `lazymkv-menu-run` the menu map step starts (SC-1): `native::binary_paths`' sibling in a native run;
    /// None in the testkit harness, whose tests give a seam of their own. Def: the engine step's task 7.
    pub menu_run: Option<PathBuf>,
    /// The menu tool `lazymkv-menu` the runner binds for the agent: `native::binary_paths`' sibling in a native run;
    /// None in the testkit harness. Def: the engine step's task 7.
    pub menu: Option<PathBuf>,
    /// The launcher `lazymkv-menu-launch`, which plays a runtime of the second form: `native::binary_paths`' sibling in
    /// a native run; None in the testkit harness. Def: menu runtime step 3, Task 9.
    pub menu_launch: Option<PathBuf>,
    /// The release's runtime file, `menu-runtime/runtime.json` beside the engine's folder (MR3-R4), whether it is there
    /// or not; None in the testkit harness. Def: menu runtime step 3, Task 9.
    pub menu_runtime: Option<PathBuf>,
    /// Whether the engine looks at its three folders after the start (EP-R24): true in a native run, false in the
    /// testkit harness until `Harness::check_folders_at_start`. Def: the desktop app's engine part, task 13. Use: the
    /// same.
    pub folders_at_start: bool,
    /// The code with which the engine before this one ended by itself (`--restarted-after`), which this engine writes
    /// to engine.log and tells of (WR-R10); None for every other start. Def: the installer's watcher, task 3. Use: the
    /// same.
    pub restarted_after: Option<String>,
    /// The version that a new release is compared with: this program's own in a native run, None in the testkit harness
    /// until `Harness::own_version`. None, and one that is no release's, as every build's before the first is, asks
    /// GitHub nothing. Def: the notice about new versions, task 3. Use: the same.
    pub own_version: Option<String>,
}

/// The binary's usage line; `--no-window` and `--data` are both optional (design part 3.1; Ruling W1; OR-10).
/// Def: T21, T3-23; OR-10. Use: T21, T3-23, OR-10.
pub const USAGE: &str = "usage: lazymkv-engine [--no-window] [--data DIR]";

/// The binary's cleanup period: hourly (design part 5.9). Def: T4-11. Use: T4-17.
pub const CLEANUP_MINUTES: u32 = 60;

/// The period of the timed check of a job in AwaitingShare, and of one in AwaitingTool that waits for a `makemkvcon` to
/// end (design part 9.4; T35-R18, T35-R32). Def: T35-11. Use: T35-11.
pub const SHARE_CHECK_MINUTES: u32 = 1;

/// The period of the timed check of a job in AwaitingSpace (design part 9.4; T35-R18). Def: T35-11. Use: T35-11.
pub const SPACE_CHECK_MINUTES: u32 = 10;

/// The period of the timed check of a job in AwaitingTool or AwaitingMakeMkv (design part 9.4; T35-R18).
/// Def: T35-11. Use: T35-11.
pub const TOOL_CHECK_MINUTES: u32 = 60;

/// The longest period of a timed check, however often a timed check returned the job (T35-R19). Def: T35-11.
/// Use: T35-11.
pub const WAIT_CHECK_MOST_MINUTES: u32 = 60;

/// How long after the first look at the folders after a start the second one comes (EP-R24): the network of a PC that
/// has just started may need that long. Def: the desktop app's engine part, task 13. Use: the same.
pub const SECOND_LOOK_MINUTES: u32 = 2;

/// How long after a start the engine looks for the first time whether GitHub is to be asked for a new version (VN-R1).
/// Def: the notice about new versions, task 3. Use: the same.
pub const VERSION_FIRST_LOOK_MINUTES: u32 = 5;

/// The time between two such looks (VN-R1). A look reads local files only; a request goes out once a day at most. Def:
/// the notice about new versions, task 3. Use: the same.
pub const VERSION_LOOK_MINUTES: u32 = 60;

/// The lazymkv-engine binary's run (design parts 3.1, 4.2, 4.6; S28; Rulings W1, W2). On Windows, `--no-window` without
/// the watcher's own word is the watcher, `native::run_watched` (WR-R1), and everything else
/// `native::run_with(args, err, NativeOptions::production())`. Elsewhere it reads the arguments with `start_args`: a
/// usage error prints `USAGE` and `lazymkv-engine: error: <message>` to `err` and returns 2; otherwise it prints
/// `lazymkv-engine runs only on Windows in this version` and returns 1, creating nothing. Def: T21, T3-23; the
/// installer's watcher, task 2. Use: T21, T3-23.
pub fn main_with(args: &[String], err: &mut dyn Write) -> i32 {
    #[cfg(windows)]
    {
        match start_args(args) {
            Ok(parsed) if parsed.no_window && !parsed.watched => native::run_watched(args, &parsed, err),
            // An argument error too, which `run_with` says.
            _ => native::run_with(args, err, native::NativeOptions::production()),
        }
    }
    #[cfg(not(windows))]
    {
        if let Err(message) = start_args(args) {
            let _ = writeln!(err, "{USAGE}\nlazymkv-engine: error: {message}");
            return 2;
        }
        let _ = writeln!(err, "lazymkv-engine runs only on Windows in this version");
        1
    }
}

/// The binary's arguments as text (M7, amended at review round 1 of pull request 3 (R5)): each word through
/// `OsString::into_string`, in order. Err is `lazymkv-engine: an argument is not Unicode: <the word, U+FFFD for each
/// unit that is not>` for the first word that is not Unicode, and the words after it are not read; the binary prints
/// it and exits 1 before it reads, creates or locks anything, on every system, so such a word never exits 101 and
/// never names another data folder. Def: PR #14 review round 1 (R5). Use: main.rs.
pub fn unicode_args(args: impl IntoIterator<Item = OsString>) -> Result<Vec<String>, String> {
    args.into_iter()
        .map(|word| {
            word.into_string()
                .map_err(|word| format!("lazymkv-engine: an argument is not Unicode: {}", word.to_string_lossy()))
        })
        .collect()
}

/// The binary's arguments (design part 3.1; Ruling W1; OR-10): `--data`'s folder, None without it, whether
/// `--no-window` was given, and the watcher's two words, which are for its own engine only (WR-R1). Def: OR-10; the
/// installer's watcher, task 2. Use: OR-10.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StartArgs {
    /// `--data`'s value.
    pub data: Option<String>,
    /// Whether the console window is hidden first (OR-10).
    pub no_window: bool,
    /// Whether a watcher started this engine (`watcher::WATCHED`).
    pub watched: bool,
    /// How the engine before this one ended (`watcher::RESTARTED_AFTER`); None unless this one follows a crash.
    pub restarted_after: Option<String>,
}

/// The binary's arguments as `StartArgs`, or the usage error's message in argparse's words: a missing `--data` value,
/// or `unrecognized arguments: <the words left, joined by " ">`. Def: OR-10. Use: OR-10.
pub(crate) fn start_args(args: &[String]) -> Result<StartArgs, String> {
    let mut parsed = Args::new(args, &["--data", "--no-window", WATCHED, RESTARTED_AFTER]);
    let no_window = parsed.switch("--no-window");
    let watched = parsed.switch(WATCHED);
    let data = parsed.flag("--data")?;
    let restarted_after = parsed.flag(RESTARTED_AFTER)?;
    let rest = parsed.positionals()?;
    if !rest.is_empty() {
        return Err(format!("unrecognized arguments: {}", rest.join(" ")));
    }
    Ok(StartArgs { data, no_window, watched, restarted_after })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &[&str]) -> Vec<String> {
        text.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn a_missing_data_value_is_a_usage_error_exit_2() {
        let mut err = Vec::new();
        assert_eq!(main_with(&words(&["--data"]), &mut err), 2);
        assert_eq!(String::from_utf8(err).unwrap(),
                   "usage: lazymkv-engine [--no-window] [--data DIR]\nlazymkv-engine: error: argument --data: expected one argument\n");
        let mut err = Vec::new();
        assert_eq!(main_with(&words(&["--data", "x", "extra"]), &mut err), 2);
        assert_eq!(String::from_utf8(err).unwrap(),
                   "usage: lazymkv-engine [--no-window] [--data DIR]\nlazymkv-engine: error: unrecognized arguments: extra\n");
    }

    /// Ruling W1 and OR-10: both arguments are optional and come in either order. It never calls `main_with` with valid
    /// arguments, which would start an engine on Windows.
    #[test]
    fn data_and_no_window_are_optional_in_either_order() {
        let start = |data: Option<&str>, no_window| {
            Ok(StartArgs { data: data.map(String::from), no_window, watched: false, restarted_after: None })
        };
        assert_eq!(start_args(&[]), start(None, false));
        assert_eq!(start_args(&words(&["--data", "x"])), start(Some("x"), false));
        assert_eq!(start_args(&words(&["--no-window"])), start(None, true));
        assert_eq!(start_args(&words(&["--no-window", "--data", "D"])), start(Some("D"), true));
        assert_eq!(start_args(&words(&["--data", "D", "--no-window"])), start(Some("D"), true));
        assert_eq!(start_args(&words(&["--no-window", "x"])), Err("unrecognized arguments: x".to_string()));
    }

    /// WR-R1: the watcher's two words are for its own engine, so the usage line does not name them.
    #[test]
    fn the_watchers_words_are_read_and_not_shown() {
        let line = ["--no-window", "--data", "D", "--watched", "--restarted-after", "0xC0000005"];
        let start = StartArgs {
            data: Some("D".to_string()),
            no_window: true,
            watched: true,
            restarted_after: Some("0xC0000005".to_string()),
        };
        assert_eq!(start_args(&words(&line)), Ok(start));
        assert!(!USAGE.contains("watched") && !USAGE.contains("restarted"));
    }

    #[test]
    fn unicode_arguments_pass_through_in_order() {
        let args = ["--data", "x"].map(OsString::from);
        assert_eq!(unicode_args(args), Ok(words(&["--data", "x"])));
    }

    /// A byte that is not UTF-8 on Unix, an unpaired surrogate on Windows: the refusal names the first such word
    /// lossily, and the words after it are not read.
    #[test]
    fn an_argument_that_is_not_unicode_is_refused_by_name() {
        #[cfg(unix)]
        let word = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(b"a-\xff".to_vec())
        };
        #[cfg(windows)]
        let word = {
            use std::os::windows::ffi::OsStringExt;
            OsString::from_wide(&[u16::from(b'a'), u16::from(b'-'), 0xD800])
        };
        let after = std::iter::from_fn(|| -> Option<OsString> { panic!("a word after the refused one was read") });
        let args = [OsString::from("--data"), word].into_iter().chain(after);
        assert_eq!(unicode_args(args), Err("lazymkv-engine: an argument is not Unicode: a-\u{FFFD}".to_string()));
    }

    #[test]
    fn words_left_over_are_a_usage_error() {
        let mut err = Vec::new();
        assert_eq!(main_with(&words(&["extra"]), &mut err), 2);
        assert_eq!(String::from_utf8(err).unwrap(),
                   "usage: lazymkv-engine [--no-window] [--data DIR]\nlazymkv-engine: error: unrecognized arguments: extra\n");
    }
}
