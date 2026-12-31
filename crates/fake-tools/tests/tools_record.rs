//! tools::run_recorded and tools::run_kept against the stand-in (design parts 5.3, 7.2; FM-3). The scenario sits
//! beside the copied stand-in, so no environment variable is passed (S15).

use lazymkv_core::ipc::OutputStream;
use lazymkv_core::settings::Settings;
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_engine::testkit::{ci_factor, BusyRetry, Stuck};
use lazymkv_platform::fakes::FakeHost;
use lazymkv_platform::{GuardedChild, KillHandle, ProcessGuard, Spawn, StdProcessGuard};
use lazymkv_tools::{run_kept, run_recorded, with_suffix, CancelToken, Keep, LineAction, Limits, RunResult, ToolCtx};
use std::fs;
use std::io::{self, Read};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

const NOW: u64 = 1_790_000_000;

fn stand_in(dir: &Scratch, scenario: &str) -> PathBuf {
    let tool = dir.0.join(format!("makemkvcon64{}", std::env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &tool).unwrap();
    dir.write("makemkvcon64.json", scenario);
    tool
}

type Seen = Vec<(&'static str, String)>;

/// A backstop for the tests of a kill: a long limit, past which a run whose kill regressed ends as timed out and fails
/// its test instead of hanging it (and CI).
const BACKSTOP: Option<Duration> = Some(Duration::from_secs(30));

/// A token raised after 30 s, so a run whose time limit regressed ends as cancelled and fails its test instead of
/// hanging it.
fn watchdog() -> CancelToken {
    let token = CancelToken::default();
    let raise = token.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        raise.cancel();
    });
    token
}

fn run(
    tool: &Path,
    out: &Path,
    limit: Option<Duration>,
    cancel: CancelToken,
    on_line: &mut dyn FnMut(&str) -> LineAction,
) -> io::Result<(RunResult, Seen)> {
    let guard = BusyRetry(StdProcessGuard);
    let host = FakeHost::new("2026-10-23", NOW);
    let limits = Limits::from_settings(&Settings::default());
    let seen = Mutex::new(Vec::new());
    let on_output = |stream: OutputStream, line: &str| {
        let name = if matches!(stream, OutputStream::Stdout) { "stdout" } else { "stderr" };
        seen.lock().unwrap().push((name, line.to_string()));
    };
    let ctx = ToolCtx { guard: &guard, host: &host, limits: &limits, cancel, on_output: &on_output, on_progress: &|_: f64| {} };
    let result = run_recorded(&ctx, tool, &["info".to_string(), "disc:0".to_string()], out, limit, false, on_line)?;
    Ok((result, seen.into_inner().unwrap()))
}

#[test]
fn a_run_writes_stdout_stderr_timing_and_exit_files() {
    let dir = Scratch::new("rec-files");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","stderr":"err.txt","exit_code":3}]}"#);
    dir.write("out.txt", "MSG:1005,0,1,\"MakeMKV v2.0.0\"\r\nTCOUNT:0\n");
    dir.write("err.txt", "warn\n");
    let out = dir.0.join("job/scan.txt");
    let mut lines = Vec::new();

    let (result, seen) =
        run(&tool, &out, None, CancelToken::default(), &mut |line| { lines.push(line.to_string()); LineAction::Continue }).unwrap();

    assert_eq!(fs::read(&out).unwrap(), b"MSG:1005,0,1,\"MakeMKV v2.0.0\"\r\nTCOUNT:0\n");
    assert_eq!(result.stdout, fs::read(&out).unwrap());
    assert_eq!(fs::read(with_suffix(&out, ".stderr")).unwrap(), b"warn\n");
    let timing: Vec<serde_json::Value> = fs::read_to_string(with_suffix(&out, ".timing.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(timing.len(), 2);
    assert_eq!(timing[1]["n"], 1);
    assert!(timing[1]["t_ms"].is_u64());
    let exit: serde_json::Value = serde_json::from_slice(&fs::read(with_suffix(&out, ".exit.json")).unwrap()).unwrap();
    assert_eq!(exit.as_object().unwrap().keys().collect::<Vec<_>>(), ["exit_code", "elapsed_ms", "lines"]);
    assert_eq!((exit["exit_code"].clone(), exit["lines"].clone()), (serde_json::json!(3), serde_json::json!(2)));
    assert_eq!(
        (result.exit_code, result.lines, result.started_unix, result.timed_out, result.cancelled),
        (Some(3), 2, NOW, false, false)
    );
    assert_eq!(lines, ["MSG:1005,0,1,\"MakeMKV v2.0.0\"", "TCOUNT:0"]);
    assert!(seen.contains(&("stdout", "TCOUNT:0".to_string())));
    assert!(seen.contains(&("stderr", "warn".to_string())));
}

#[test]
fn invalid_utf8_reaches_the_file_unchanged_and_the_callback_replaced() {
    let dir = Scratch::new("rec-utf8");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt"}]}"#);
    dir.write("out.txt", b"caf\xe9\n");
    let out = dir.0.join("scan.txt");
    let mut lines = Vec::new();

    let (result, seen) =
        run(&tool, &out, None, CancelToken::default(), &mut |line| { lines.push(line.to_string()); LineAction::Continue }).unwrap();

    assert_eq!(fs::read(&out).unwrap(), b"caf\xe9\n");
    assert_eq!(result.stdout, b"caf\xe9\n");
    assert_eq!(lines, ["caf\u{fffd}"]);
    assert_eq!(seen, [("stdout", "caf\u{fffd}".to_string())]);
}

#[test]
fn a_header_call_past_its_limit_is_killed_and_reported_timed_out() {
    let dir = Scratch::new("rec-limit");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","hang_after_line":0}]}"#);
    dir.write("out.txt", "never\n");
    let out = dir.0.join("header.json");

    let (result, _) = run(&tool, &out, Some(Duration::from_millis(200)), watchdog(), &mut |_| LineAction::Continue).unwrap();

    assert!(result.timed_out);
    assert!(!result.cancelled);
    assert_eq!(result.lines, 0);
    assert!(result.elapsed_ms >= 200 && result.elapsed_ms < 10_000, "{}", result.elapsed_ms);
    assert_ne!(result.exit_code, Some(0));
    assert!(with_suffix(&out, ".exit.json").exists());
}

#[test]
fn a_cancelled_run_is_killed() {
    let dir = Scratch::new("rec-cancel");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","hang_after_line":1}]}"#);
    dir.write("out.txt", "MSG:5015,0,0,\"Saving 1 titles\"\nTCOUNT:0\n");
    let token = CancelToken::default();
    let trigger = token.clone();

    let (result, _) =
        run(&tool, &dir.0.join("rip.txt"), BACKSTOP, token, &mut |_| { trigger.cancel(); LineAction::Continue }).unwrap();

    assert!(result.cancelled);
    assert!(!result.timed_out);
    assert_eq!(result.lines, 1);
    assert!(result.elapsed_ms < 10_000, "{}", result.elapsed_ms);
}

#[test]
fn a_line_action_kill_stops_the_run() {
    let dir = Scratch::new("rec-kill");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","hang_after_line":1}]}"#);
    dir.write("out.txt", "MSG:3307,0,0,\"x\",\"00800.mpls\",\"1\"\nMSG:5015,0,0,\"Saving 1 titles\"\n");
    let mut calls = 0;

    let (result, _) =
        run(&tool, &dir.0.join("rip.txt"), BACKSTOP, CancelToken::default(), &mut |_| { calls += 1; LineAction::Kill })
            .unwrap();

    assert_eq!(calls, 1);
    assert_eq!(result.lines, 1);
    assert!(!result.cancelled && !result.timed_out);
    assert_ne!(result.exit_code, Some(0));
    assert!(result.elapsed_ms < 10_000, "{}", result.elapsed_ms);
}

#[test]
fn a_program_that_cannot_start_is_an_error_and_writes_no_files() {
    let dir = Scratch::new("rec-missing");
    let out = dir.0.join("scan.txt");

    let outcome = run(&dir.0.join("no-such-tool"), &out, None, CancelToken::default(), &mut |_| LineAction::Continue);

    assert!(outcome.is_err());
    assert!(!out.exists());
    assert!(!with_suffix(&out, ".exit.json").exists());
}

/// engine.md:579 (design part 4.2): on Windows the engine's runner kills a tool's whole tree, so a grandchild that
/// inherited the tool's standard output cannot hold `run_recorded`'s reader open after the time limit's kill. The tool
/// is `cmd.exe` and the grandchild the `ping` it starts, which would hold the pipe for about 60 s. The 15 s bound
/// catches a hang, so it does not scale.
#[cfg(windows)]
#[test]
fn a_time_limit_ends_a_tool_whose_grandchild_holds_its_output() {
    let dir = Scratch::new("rec-tree");
    let cmd = PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot is set")).join(r"System32\cmd.exe");
    let out = dir.0.join("tree.txt");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let guard = lazymkv_platform::native_guard();
        let host = FakeHost::new("2026-10-23", NOW);
        let limits = Limits::from_settings(&Settings::default());
        let ctx = ToolCtx {
            guard: &*guard,
            host: &host,
            limits: &limits,
            cancel: CancelToken::default(),
            on_output: &|_: OutputStream, _: &str| {},
            on_progress: &|_: f64| {},
        };
        let args = ["/c", "ping", "-n", "60", "127.0.0.1"].map(String::from);
        let run = run_recorded(&ctx, &cmd, &args, &out, Some(Duration::from_secs(1)), false, &mut |_| LineAction::Continue);
        tx.send(run.map(|run| run.timed_out).map_err(|error| error.to_string())).unwrap();
    });
    let timed_out = rx.recv_timeout(Duration::from_secs(15)).expect("run_recorded did not return within 15 s of a 1 s limit");
    assert_eq!(timed_out, Ok(true));
}

/// A process runner that notes when the child it started has been waited for, so a test can tell that it is gone.
struct Reaping(Arc<AtomicBool>);

impl ProcessGuard for Reaping {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        Ok(Box::new(ReapingChild { inner: BusyRetry(StdProcessGuard).spawn(spawn)?, reaped: Arc::clone(&self.0) }))
    }
}

struct ReapingChild {
    inner: Box<dyn GuardedChild>,
    reaped: Arc<AtomicBool>,
}

impl GuardedChild for ReapingChild {
    fn take_stdout(&mut self) -> Box<dyn Read + Send> {
        self.inner.take_stdout()
    }

    fn take_stderr(&mut self) -> Box<dyn Read + Send> {
        self.inner.take_stderr()
    }

    fn killer(&self) -> KillHandle {
        self.inner.killer()
    }

    fn wait(&mut self) -> io::Result<Option<i32>> {
        let status = self.inner.wait();
        if status.is_ok() {
            self.reaped.store(true, Ordering::SeqCst);
        }
        status
    }
}

#[test]
fn a_panicking_line_callback_kills_the_child_and_run_recorded_panics() {
    let dir = Scratch::new("rec-panic");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","hang_after_line":1}]}"#);
    dir.write("out.txt", "MSG:5015,0,0,\"Saving 1 titles\"\nTCOUNT:0\n");
    let out = dir.0.join("rip.txt");
    let reaped = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::channel();
    let guard = Reaping(Arc::clone(&reaped));

    // The call runs on its own thread so that a run that never returns fails the test instead of hanging it.
    std::thread::spawn(move || {
        let host = FakeHost::new("2026-10-23", NOW);
        let limits = Limits::from_settings(&Settings::default());
        let ctx = ToolCtx {
            guard: &guard,
            host: &host,
            limits: &limits,
            cancel: CancelToken::default(),
            on_output: &|_: OutputStream, _: &str| {},
            on_progress: &|_: f64| {},
        };
        let args = ["info".to_string(), "disc:0".to_string()];
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            run_recorded(&ctx, &tool, &args, &out, None, false, &mut |_| panic!("the line callback failed"))
        }));
        let _ = sender.send(outcome.is_err());
    });

    let panicked = receiver.recv_timeout(Duration::from_secs(10)).expect("run_recorded did not return within 10 s");
    assert!(panicked, "run_recorded swallowed the panic");
    assert!(reaped.load(Ordering::SeqCst), "the child was not killed and waited for");
}

/// Runs the stand-in with `Keep::ErrorsOnly`, as `run` runs it with `run_recorded`, under `guard`.
fn run_errors_only(
    guard: &dyn ProcessGuard,
    tool: &Path,
    out: &Path,
    limit: Option<Duration>,
    cancel: CancelToken,
    on_line: &mut dyn FnMut(&str) -> LineAction,
) -> io::Result<(RunResult, Seen)> {
    let host = FakeHost::new("2026-10-23", NOW);
    let limits = Limits::from_settings(&Settings::default());
    let seen = Mutex::new(Vec::new());
    let on_output = |stream: OutputStream, line: &str| {
        let name = if matches!(stream, OutputStream::Stdout) { "stdout" } else { "stderr" };
        seen.lock().unwrap().push((name, line.to_string()));
    };
    let ctx = ToolCtx { guard, host: &host, limits: &limits, cancel, on_output: &on_output, on_progress: &|_: f64| {} };
    let spawn = Spawn { program: tool.to_path_buf(), args: vec!["info".to_string()], ..Spawn::default() };
    let result = run_kept(&ctx, &spawn, out, Keep::ErrorsOnly, limit, on_line)?;
    Ok((result, seen.into_inner().unwrap()))
}

/// The names of the files in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn errors_only_keeps_no_output() {
    let dir = Scratch::new("rec-errors-only");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","stderr":"err.txt","exit_code":3}]}"#);
    dir.write("out.txt", b"0,K__\r\ncaf\xe9\n2,no line end");
    dir.write("err.txt", "warn\n");
    let out = dir.0.join("job/piece-1-rip");
    let guard = BusyRetry(StdProcessGuard);
    let mut lines = Vec::new();

    let (result, seen) = run_errors_only(&guard, &tool, &out, None, CancelToken::default(), &mut |line| {
        lines.push(line.to_string());
        LineAction::Continue
    })
    .unwrap();

    assert_eq!(lines, ["0,K__", "caf\u{fffd}", "2,no line end"]);
    assert_eq!(names(&dir.0.join("job")), ["piece-1-rip.exit.json", "piece-1-rip.stderr"]);
    assert_eq!(fs::read(with_suffix(&out, ".stderr")).unwrap(), b"warn\n");
    let exit: serde_json::Value = serde_json::from_slice(&fs::read(with_suffix(&out, ".exit.json")).unwrap()).unwrap();
    assert_eq!((exit["exit_code"].clone(), exit["lines"].clone()), (serde_json::json!(3), serde_json::json!(3)));
    assert!(result.stdout.is_empty());
    assert_eq!((result.exit_code, result.lines, result.timed_out, result.cancelled), (Some(3), 3, false, false));
    assert_eq!(seen, [("stderr", "warn".to_string())], "standard output is not handed to on_output");
}

/// The three ways to stop a run stop one that keeps no output too: the limit, the cancel and a line's own kill.
#[test]
fn errors_only_is_stopped_by_the_limit_a_cancel_and_a_line() {
    let dir = Scratch::new("rec-errors-only-stop");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","hang_after_line":1}]}"#);
    dir.write("out.txt", "0,K__\n1,K__\n");
    let guard = BusyRetry(StdProcessGuard);
    let short = Some(Duration::from_millis(200));
    let out = |name: &str| dir.0.join(name);

    let (late, _) =
        run_errors_only(&guard, &tool, &out("limit"), short, watchdog(), &mut |_| LineAction::Continue).unwrap();
    let token = CancelToken::default();
    let trigger = token.clone();
    let (cancelled, _) = run_errors_only(&guard, &tool, &out("cancel"), BACKSTOP, token, &mut |_| {
        trigger.cancel();
        LineAction::Continue
    })
    .unwrap();
    let (killed, _) =
        run_errors_only(&guard, &tool, &out("kill"), BACKSTOP, CancelToken::default(), &mut |_| LineAction::Kill)
            .unwrap();

    assert_eq!((late.timed_out, late.cancelled), (true, false));
    assert_eq!((cancelled.timed_out, cancelled.cancelled, cancelled.lines), (false, true, 1));
    assert_eq!((killed.timed_out, killed.cancelled, killed.lines), (false, false, 1));
    for run in [late, cancelled, killed] {
        assert_ne!(run.exit_code, Some(0));
        assert!(run.elapsed_ms < 10_000, "{}", run.elapsed_ms);
    }
}

/// A run that keeps no output leaves no tool behind either when it cannot go on: a line callback that panics, and an
/// error file that cannot be made because a folder has its name.
#[test]
fn errors_only_leaves_no_tool_running_after_a_panic_or_an_error() {
    let dir = Scratch::new("rec-errors-only-reap");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","hang_after_line":1}]}"#);
    dir.write("out.txt", "0,K__\n1,K__\n");
    fs::create_dir(dir.0.join("no-file.stderr")).unwrap();
    for (name, panics) in [("panic", true), ("no-file", false)] {
        let (tool, out) = (tool.clone(), dir.0.join(name));
        let reaped = Arc::new(AtomicBool::new(false));
        let guard = Reaping(Arc::clone(&reaped));
        let (sender, receiver) = mpsc::channel();
        // On its own thread, so that a run that never returns fails the test instead of hanging it.
        std::thread::spawn(move || {
            let ran = catch_unwind(AssertUnwindSafe(|| {
                run_errors_only(&guard, &tool, &out, None, CancelToken::default(), &mut |_| {
                    panic!("the line callback failed")
                })
                .is_err()
            }));
            let _ = sender.send(ran.map_err(|_| "panicked"));
        });
        let ran = receiver.recv_timeout(Duration::from_secs(10)).expect("run_kept did not return within 10 s");
        assert_eq!(ran, if panics { Err("panicked") } else { Ok(true) }, "{name}");
        assert!(reaped.load(Ordering::SeqCst), "{name}: the tool was not killed and waited for");
    }
}

/// A process runner that refuses its first `busy` spawns with `ExecutableFileBusy`, as Linux does while another test
/// thread's fork holds a freshly copied stand-in open (R29.c4), and counts every spawn.
struct BusyFirst {
    busy: usize,
    calls: Mutex<usize>,
}

impl ProcessGuard for BusyFirst {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        let mut calls = self.calls.lock().unwrap();
        *calls += 1;
        if *calls <= self.busy {
            return Err(io::Error::from(io::ErrorKind::ExecutableFileBusy));
        }
        StdProcessGuard.spawn(spawn)
    }
}

#[test]
fn busy_retry_starts_a_spawn_refused_as_busy_again_and_gives_up_after_twenty_tries() {
    let dir = Scratch::new("rec-busy");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt"}]}"#);
    dir.write("out.txt", "TCOUNT:0\n");
    let host = FakeHost::new("2026-10-23", NOW);
    let limits = Limits::from_settings(&Settings::default());
    let args = ["info".to_string(), "disc:0".to_string()];
    for (busy, calls) in [(2, 3), (25, 20)] {
        let guard = BusyRetry(BusyFirst { busy, calls: Mutex::new(0) });
        let on_output = |_: OutputStream, _: &str| {};
        let ctx = ToolCtx {
            guard: &guard,
            host: &host,
            limits: &limits,
            cancel: CancelToken::default(),
            on_output: &on_output,
            on_progress: &|_: f64| {},
        };
        let ran = run_recorded(&ctx, &tool, &args, &dir.0.join("scan.txt"), None, false, &mut |_| LineAction::Continue);
        assert_eq!(*guard.0.calls.lock().unwrap(), calls, "{busy} refusals");
        match ran {
            Ok(result) => assert!(busy < 20 && (result.exit_code, result.lines) == (Some(0), 1), "{busy} refusals"),
            Err(error) => assert!(busy >= 20 && error.kind() == io::ErrorKind::ExecutableFileBusy, "{busy}: {error}"),
        }
    }
}

/// How long a run of a tool that cannot be ended may take in these tests before it counts as one that never returns.
const ENDLESS: Duration = Duration::from_secs(10);

/// What `run_kept` returned for a tool that cannot be ended, or that it did not return within `ENDLESS`. The tool
/// prints `first` and then nothing more; the run has `limit` and `cancel`, and `on_line` for each line.
fn run_stuck(
    name: &str,
    keep: Keep,
    limit: Option<Duration>,
    cancel: CancelToken,
    mut on_line: impl FnMut(&str) -> LineAction + Send + 'static,
) -> Result<std::thread::Result<io::Result<RunResult>>, String> {
    let dir = Scratch::new(name);
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","hang_after_line":1}]}"#);
    dir.write("out.txt", "first\nnever\n");
    let stuck = Stuck::default();
    let guard = stuck.guard(BusyRetry(StdProcessGuard));
    let (sender, receiver) = mpsc::channel();
    // The call runs on its own thread so that a run that never returns fails the test instead of hanging it.
    std::thread::spawn(move || {
        let host = FakeHost::new("2026-10-23", NOW);
        let limits = Limits { kill_wait: Duration::from_millis(300), ..Limits::from_settings(&Settings::default()) };
        let ctx = ToolCtx {
            guard: &guard,
            host: &host,
            limits: &limits,
            cancel,
            on_output: &|_: OutputStream, _: &str| {},
            on_progress: &|_: f64| {},
        };
        let spawn = Spawn { program: tool, args: vec!["info".to_string()], ..Spawn::default() };
        let out = dir.0.join("rip.txt");
        let ran = catch_unwind(AssertUnwindSafe(|| run_kept(&ctx, &spawn, &out, keep, limit, &mut on_line)));
        let _ = sender.send(ran);
    });
    let ran = receiver.recv_timeout(ENDLESS * ci_factor()).map_err(|_| "the run did not return".to_string());
    assert!(stuck.killed(), "the tool was not killed");
    stuck.free();
    ran
}

/// T35-R31: a tool that Windows cannot end does not hold its run for ever, whichever way the run was ended and whatever
/// it keeps. The run says that the tool is left running.
#[test]
fn a_run_that_is_ended_returns_though_its_tool_does_not_end() {
    for keep in [Keep::All, Keep::ErrorsOnly] {
        let short = Some(Duration::from_millis(200));
        let late = run_stuck("rec-stuck-limit", keep, short, CancelToken::default(), |_| LineAction::Continue);
        let token = CancelToken::default();
        let trigger = token.clone();
        let cancelled = run_stuck("rec-stuck-cancel", keep, None, token, move |_| {
            trigger.cancel();
            LineAction::Continue
        });
        let killed = run_stuck("rec-stuck-line", keep, None, CancelToken::default(), |_| LineAction::Kill);
        for (ran, timed_out, was_cancelled) in [(late, true, false), (cancelled, false, true), (killed, false, false)] {
            let run = ran.expect("returns").expect("no panic").expect("a run");
            assert_eq!((run.timed_out, run.cancelled, run.left_running), (timed_out, was_cancelled, true), "{keep:?}");
            assert_eq!((run.exit_code, run.lines), (None, 1), "{keep:?}");
        }
    }
}

/// T35-R31: a panic of the line callback goes on to the caller though the tool does not end.
#[test]
fn a_panic_reaches_the_caller_though_the_tool_does_not_end() {
    let ran = run_stuck("rec-stuck-panic", Keep::All, None, CancelToken::default(), |_| panic!("the callback failed"));
    assert!(ran.expect("returns").is_err());
}

/// T35-R31: the wait after a kill bounds no run that nobody ends, however long its tool says nothing.
#[test]
fn a_run_that_nobody_ends_lasts_as_long_as_its_tool() {
    let dir = Scratch::new("rec-slow");
    let scenario =
        r#"{"responses":[{"args_contain":["info"],"stdout":"out.txt","pauses":[{"after_line":1,"ms":1500}]}]}"#;
    let tool = stand_in(&dir, scenario);
    dir.write("out.txt", "first\nlast\n");
    let host = FakeHost::new("2026-10-23", NOW);
    let limits = Limits { kill_wait: Duration::from_millis(1), ..Limits::from_settings(&Settings::default()) };
    let ctx = ToolCtx {
        guard: &BusyRetry(StdProcessGuard),
        host: &host,
        limits: &limits,
        cancel: CancelToken::default(),
        on_output: &|_: OutputStream, _: &str| {},
        on_progress: &|_: f64| {},
    };
    let args = ["info".to_string()];
    let run = run_recorded(&ctx, &tool, &args, &dir.0.join("scan.txt"), BACKSTOP, false, &mut |_| LineAction::Continue)
        .unwrap();
    assert_eq!((run.exit_code, run.lines, run.left_running), (Some(0), 2, false));
}
