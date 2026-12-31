//! Runs a tool, tees its standard output to a file, and records when each line arrived (design parts 5.3, 7.2): the
//! one recorder every driver uses, with the limits, the cancel token and the line actions of design part 5.3.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::Thread;
use std::time::{Duration, Instant};

use lazymkv_core::ipc::OutputStream;
use lazymkv_core::settings::Settings;
use lazymkv_platform::{GuardedChild, Host, KillHandle, ProcessGuard, Spawn};

use crate::ending::{wait, Exit, KillClock, Piped};

/// Tells how many milliseconds have passed since a run began (design part 7.2). It is a trait so that the tests of
/// `tee_lines` can step a clock by hand. Moved from capture. Def: T11. Use: T13, T14, T23.
pub trait Clock {
    /// Milliseconds since the clock started.
    fn elapsed_ms(&self) -> u64;
}

/// The clock that reads the operating system's monotonic time (design part 7.2). Moved from capture.
/// Def: T11. Use: T13, T14, T23.
pub struct RealClock(Instant);

impl RealClock {
    /// Starts a clock at zero now (design part 7.2). Def: T11. Use: T13, T14, T23.
    pub fn start() -> Self {
        RealClock(Instant::now())
    }
}

impl Clock for RealClock {
    fn elapsed_ms(&self) -> u64 {
        self.0.elapsed().as_millis() as u64
    }
}

/// Copies `reader` line by line to `out` and `echo`, and writes one timing
/// record per line to `timing`. Returns the number of lines. Moved from capture so that there is one recorder
/// (design part 7.2, S17). Def: T11. Use: T13, T14, T23.
pub fn tee_lines(
    reader: &mut dyn BufRead,
    out: &mut dyn Write,
    timing: &mut dyn Write,
    echo: &mut dyn Write,
    clock: &dyn Clock,
) -> io::Result<u64> {
    tee_each(reader, out, timing, clock, &mut |line| {
        // The echo is a convenience: a reader that closes the pipe must not stop the recording.
        let _ = echo.write_all(line);
        let _ = echo.flush();
    })
}

/// The loop of `tee_lines`: copies each line of `reader` to `out`, calls `each` with the line's bytes, and writes its
/// timing record. Returns the number of lines.
fn tee_each(
    reader: &mut dyn BufRead,
    out: &mut dyn Write,
    timing: &mut dyn Write,
    clock: &dyn Clock,
    each: &mut dyn FnMut(&[u8]),
) -> io::Result<u64> {
    let mut line = Vec::new();
    let mut count = 0u64;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let arrived_ms = clock.elapsed_ms();
        out.write_all(&line)?;
        each(&line);
        writeln!(timing, "{{\"n\":{},\"t_ms\":{}}}", count, arrived_ms)?;
        count += 1;
    }
    out.flush()?;
    timing.flush()?;
    Ok(count)
}

/// `path` with `suffix` added to its file name, such as `scan.txt` and `.stderr` (design part 7.2). Moved from
/// capture. Def: T11. Use: T13, T14, T23.
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// How long a tool may run before the engine kills it (design part 5.3). Def: T11. Use: T13, T14, T23.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The longest a header call, such as one of `ffprobe`, may take, and the longest the drive listing of a
    /// MakeMKV check outside a job may run before its final message (Ruling W20).
    pub header: Duration,
    /// The longest a MakeMKV scan may take (`scan_timeout_min`).
    pub scan: Duration,
    /// The longest to wait for MakeMKV to exit after its last line (`exit_wait_min`).
    pub exit_wait: Duration,
    /// The pause a driver takes after any kill before it returns, so that no `makemkvcon` call starts within this
    /// time of a kill (design part 5.3, S56). Task 13's drivers sleep it; `run_recorded` does not.
    pub after_kill: Duration,
    /// How long a run waits for its tool to end once it has asked for the kill. A tool that is still there then is
    /// left running, and the run returns without it (`RunResult::left_running`; T35-R31).
    pub kill_wait: Duration,
    /// How long a rip's progress may stand still before the staging share is asked and the drive is marked
    /// struggling (`stall_timeout_s`; T35-R6, T35-E5).
    pub stall: Duration,
    /// How long a scan or a drive listing may print no line, and a run of `run_while_moving` none that says its work
    /// moved on (`stall_timeout_s`; T35-R9, T35-R10, T35-E5; FM-R13). The makemkvcon drivers and `run_while_moving`
    /// read it.
    pub no_line: Duration,
    /// How many read errors a rip may report within 60 s before its drive is marked struggling (`read_error_rate`;
    /// T35-R8).
    pub read_error_rate: u32,
    /// How long a rip or a copy that has printed a read error may go without a moved `PRGV` before it is ended
    /// (`read_error_limit_min`; PU5-R13).
    pub read_errors: Duration,
}

impl Limits {
    /// The limits of design part 5.3: 120 s for a header call, the settings' scan and exit-wait minutes, 10 s
    /// after a kill, 90 s for a killed tool to end (T35-R31), the settings' stall seconds and read error rate, and the
    /// settings' read error limit minutes (PU5-R13). Def: T11. Use: T13, T14, T23.
    pub fn from_settings(settings: &Settings) -> Limits {
        Limits {
            header: Duration::from_secs(120),
            scan: Duration::from_secs(u64::from(settings.scan_timeout_min) * 60),
            exit_wait: Duration::from_secs(u64::from(settings.exit_wait_min) * 60),
            after_kill: Duration::from_secs(10),
            kill_wait: Duration::from_secs(90),
            stall: Duration::from_secs(u64::from(settings.stall_timeout_s)),
            no_line: Duration::from_secs(u64::from(settings.stall_timeout_s)),
            read_error_rate: settings.read_error_rate,
            read_errors: Duration::from_secs(u64::from(settings.read_error_limit_min) * 60),
        }
    }
}

/// A flag the engine raises to stop a running tool (design part 5.3). Every clone shares the flag.
/// Def: T11. Use: T13, T14, T23.
#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    /// Raises the flag (design part 5.3). Def: T11. Use: T13, T14, T23.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether the flag is raised (design part 5.3). Def: T11. Use: T13, T14, T23.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// How often the watcher of `run_watched` asks its verdict (T35-R5 to T35-R10).
pub(crate) const WATCH_EVERY: Duration = Duration::from_millis(20);

/// The time since `started`, in whole milliseconds, as the watch clocks of the drivers keep it.
pub(crate) fn ms_since(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Tells the watcher of `run_watched` to finish, however the run ends, a panic included.
struct StopWatcher<'a> {
    done: &'a AtomicBool,
    watcher: Thread,
}

impl Drop for StopWatcher<'_> {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        self.watcher.unpark();
    }
}

/// Runs `body` with a copy of `ctx` whose cancel token is an inner one, which a watcher thread raises the first time
/// `verdict` says so; `verdict` is asked every `WATCH_EVERY` until the inner token is raised or `body` has returned,
/// and is given the flag that says `body` has returned. `verdict` copies `ctx.cancel` itself when it should, and keeps
/// its own reason for the kill. The drivers of makemkvcon and `run_while_moving` watch their runs with it (T35-R5 to
/// T35-R10).
pub(crate) fn run_watched<R>(
    ctx: &ToolCtx,
    mut verdict: impl FnMut(&AtomicBool) -> bool + Send,
    body: impl FnOnce(&ToolCtx) -> R,
) -> R {
    let inner = CancelToken::default();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (inner_ref, done_ref) = (&inner, &done);
        let watcher = scope.spawn(move || {
            while !done_ref.load(Ordering::SeqCst) {
                if !inner_ref.is_cancelled() && verdict(done_ref) {
                    inner_ref.cancel();
                }
                std::thread::park_timeout(WATCH_EVERY);
            }
        });
        let _stop = StopWatcher { done: &done, watcher: watcher.thread().clone() };
        let inner_ctx = ToolCtx {
            guard: ctx.guard,
            host: ctx.host,
            limits: ctx.limits,
            cancel: inner.clone(),
            on_output: ctx.on_output,
            on_progress: ctx.on_progress,
        };
        body(&inner_ctx)
    })
}

/// What a driver needs to run a tool (design part 5.3): the process runner, the host, the limits, the cancel flag and
/// the two callbacks. Def: T11. Use: T13, T14, T23.
pub struct ToolCtx<'a> {
    /// Starts the tool.
    pub guard: &'a dyn ProcessGuard,
    /// The clock behind `RunResult::started_unix`.
    pub host: &'a dyn Host,
    /// How long each kind of call may take.
    pub limits: &'a Limits,
    /// Raised to stop the run.
    pub cancel: CancelToken,
    /// Called with each line of the tool's standard output and error, as it arrives.
    pub on_output: &'a (dyn Fn(OutputStream, &str) + Sync),
    /// Called with the fraction done, 0.0 to 1.0, when the tool reports one.
    pub on_progress: &'a (dyn Fn(f64) + Sync),
}

/// How a recorded run ended (design parts 5.3, 7.2). Def: T11. Use: T13, T14, T23.
#[derive(Clone, Debug)]
pub struct RunResult {
    /// The tool's exit code, or None when it ended without one.
    pub exit_code: Option<i32>,
    /// The number of lines of standard output.
    pub lines: u64,
    /// Milliseconds from the start of the run to its end.
    pub elapsed_ms: u64,
    /// When the run began, in seconds since the Unix epoch, from `Host::now_unix`.
    pub started_unix: u64,
    /// Whether the run was killed for passing its limit.
    pub timed_out: bool,
    /// Whether the run was killed because the cancel flag was raised.
    pub cancelled: bool,
    /// Whether the tool was killed and had not ended `Limits::kill_wait` later. It may run on, with everything it had
    /// open; its exit code is None (T35-R31).
    pub left_running: bool,
    /// Every byte the tool wrote to standard output; empty with `Keep::ErrorsOnly`.
    pub stdout: Vec<u8>,
}

/// What `run_recorded`'s line callback tells it to do next (design part 5.3). Def: T11. Use: T13, T14, T23.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineAction {
    /// Keep running.
    Continue,
    /// Kill the tool. Reading goes on to the end of its output.
    Kill,
}

/// Kills the tool, trying again every 20 ms until a kill takes, and then waits for `child` to end, both no longer than
/// `kill_clock` allows.
fn reap(child: Option<Box<dyn GuardedChild>>, killer: &KillHandle, kill_clock: &KillClock) {
    kill_clock.start();
    while killer.kill().is_err() && !kill_clock.passed() {
        std::thread::sleep(Duration::from_millis(20));
    }
    if let Some(child) = child {
        let _ = wait(child, kill_clock);
    }
}

/// Ends a run on every way out of `run_recorded`'s thread scope: when dropped it stops and reaps the tool if still
/// armed, tells the watchdog to finish, and wakes it.
struct RunGuard<'a> {
    /// None once `wait` has it.
    child: Option<Box<dyn GuardedChild>>,
    killer: &'a KillHandle,
    kill_clock: &'a KillClock,
    done: &'a AtomicBool,
    watchdog: &'a Thread,
    armed: bool,
}

impl RunGuard<'_> {
    /// Waits for the tool's end. A wait that failed leaves the tool in an unknown state, so the guard stays armed and
    /// stops it.
    fn wait(&mut self) -> io::Result<Exit> {
        let Some(child) = self.child.take() else {
            return Err(io::Error::other("the tool was waited for already"));
        };
        match wait(child, self.kill_clock) {
            Ok(exit) => {
                self.armed = false;
                Ok(exit)
            }
            Err((error, child)) => {
                self.child = child;
                Err(error)
            }
        }
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            reap(self.child.take(), self.killer, self.kill_clock);
        }
        self.done.store(true, Ordering::SeqCst);
        self.watchdog.unpark();
    }
}

/// A line without its `\n` and the `\r` before it, with any byte that is not UTF-8 replaced (PIPE-14).
fn line_text(line: &[u8]) -> String {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    String::from_utf8_lossy(line).into_owned()
}

/// Runs `program` with `args` under `ctx.guard`. Standard output goes to `out`, line timing to `<out>.timing.jsonl`,
/// standard error to `<out>.stderr`, and the exit code to `<out>.exit.json` (design part 7.2). The output and error
/// files keep every byte the tool wrote. Each line also goes to `ctx.on_output` and, for standard output, to
/// `on_line`; both get the line without its line ending, decoded lossily (PIPE-14). The run is killed when `limit`
/// passes since the start (`timed_out`), when `ctx.cancel` is raised (`cancelled`), or when `on_line` returns
/// `LineAction::Kill`; of the first two, only the one that came first is recorded.
///
/// A program that cannot start gives `Err` before any run file is written. The exit file holds -1 when the tool had
/// no exit code, and `"left_running":true` when the tool did not end. The tool is never left without a kill: a run file
/// that cannot be written, or a pipe that cannot be read, kills it and gives `Err`, and a panic of `on_line` or
/// `on_output` kills it and then goes on panicking. The call waits for the tool's end, after a kill at most
/// `ctx.limits.kill_wait`: a tool that Windows cannot end is then left running (`left_running`; T35-R31). Design parts
/// 5.3, 7.2. It is `run_recorded_in` with `Spawn { program, args, below_normal, ..Spawn::default() }`, so no tool it
/// runs gets an extra environment variable (S43). Def: T11, T5-9. Use: T13, T14, T23.
pub fn run_recorded(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    out: &Path,
    limit: Option<Duration>,
    below_normal: bool,
    on_line: &mut dyn FnMut(&str) -> LineAction,
) -> io::Result<RunResult> {
    run_recorded_in(
        ctx,
        &Spawn { program: program.to_path_buf(), args: args.to_vec(), below_normal, ..Spawn::default() },
        out,
        limit,
        on_line,
    )
}

/// Runs `spawn` under `ctx.guard` exactly as `run_recorded` runs its program: the same four run files, the same
/// limit, cancel and line actions, the same errors (design parts 5.3, 7.2), with the caller's whole `Spawn`, its
/// `env` and `below_normal` included (T5-R37). It is `run_kept` with `Keep::All`. Def: T5-9. Use: T5-9, T5-13.
pub fn run_recorded_in(
    ctx: &ToolCtx,
    spawn: &Spawn,
    out: &Path,
    limit: Option<Duration>,
    on_line: &mut dyn FnMut(&str) -> LineAction,
) -> io::Result<RunResult> {
    run_kept(ctx, spawn, out, Keep::All, limit, on_line)
}

/// What `run_kept` keeps of a run. Def: FM-3. Use: FM-3, FM-4, FM-5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    /// Everything: the four run files, `RunResult::stdout`, and each line to `ctx.on_output`.
    All,
    /// Nothing of standard output, for a listing too long to store: no `<out>`, no `<out>.timing.jsonl`, an empty
    /// `RunResult::stdout`, and no line of it to `ctx.on_output`. Each line still goes to `on_line` and is counted, so
    /// the run needs no more memory for more lines. Standard error and the exit file are kept as with `All`.
    ErrorsOnly,
}

/// Runs `spawn` as `run_recorded_in` does, and keeps of its output what `keep` says. The limit, the cancel, the line
/// actions, the errors and a panic work the same with either. Def: FM-3. Use: FM-3, FM-4, FM-5.
pub fn run_kept(
    ctx: &ToolCtx,
    spawn: &Spawn,
    out: &Path,
    keep: Keep,
    limit: Option<Duration>,
    on_line: &mut dyn FnMut(&str) -> LineAction,
) -> io::Result<RunResult> {
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let started_unix = ctx.host.now_unix();
    let clock = RealClock::start();
    let mut child = ctx.guard.spawn(spawn)?;
    let killer = child.killer();
    let kill_clock = KillClock::new(ctx.limits.kill_wait);

    let opened = (|| -> io::Result<_> {
        let (out_file, timing): (Box<dyn Write>, Box<dyn Write>) = match keep {
            Keep::All => {
                (Box::new(File::create(out)?), Box::new(File::create(with_suffix(out, ".timing.jsonl"))?))
            }
            Keep::ErrorsOnly => (Box::new(io::sink()), Box::new(io::sink())),
        };
        let stderr_file = File::create(with_suffix(out, ".stderr"))?;
        let stdout_reader = BufReader::new(Piped::new(child.take_stdout(), &kill_clock)?);
        let stderr_reader = BufReader::new(Piped::new(child.take_stderr(), &kill_clock)?);
        Ok((out_file, timing, stderr_file, stdout_reader, stderr_reader))
    })();
    let (mut out_file, mut timing, mut stderr_file, mut stdout_reader, stderr_reader) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            // The tool is already running: it must not be left so when its run cannot be recorded.
            reap(Some(child), &killer, &kill_clock);
            return Err(error);
        }
    };

    let done = AtomicBool::new(false);
    // Raised by anything that wants the tool dead without being a time limit or a cancel: a `LineAction::Kill`, or a
    // recording that cannot go on. The watchdog then keeps killing until a kill takes.
    let stop = AtomicBool::new(false);
    let timed_out = AtomicBool::new(false);
    let cancelled = AtomicBool::new(false);
    let stop_ref = &stop;
    let mut stdout = Vec::new();
    let (tee, waited, stderr_outcome) = std::thread::scope(|scope| {
        // The tool's standard error is drained on its own thread: a tool that writes a lot to it would otherwise fill
        // the pipe and stop before it ever closes its standard output. The thread drains to the end of file, or to the
        // end of the wait for a killed tool, whatever happens, and a panic of `on_output` is held back until it has.
        let stderr_thread = scope.spawn(move || -> io::Result<()> {
            let mut reader = stderr_reader;
            let mut failure: Option<io::Error> = None;
            let mut panic = None;
            let mut line = Vec::new();
            loop {
                line.clear();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) => {
                        failure.get_or_insert(error);
                        stop_ref.store(true, Ordering::SeqCst);
                        let _ = io::copy(&mut reader, &mut io::sink());
                        break;
                    }
                }
                if failure.is_none() {
                    if let Err(error) = stderr_file.write_all(&line) {
                        failure = Some(error);
                        stop_ref.store(true, Ordering::SeqCst);
                    }
                }
                if panic.is_none() {
                    let text = line_text(&line);
                    let notify = AssertUnwindSafe(|| (ctx.on_output)(OutputStream::Stderr, &text));
                    if let Err(payload) = catch_unwind(notify) {
                        panic = Some(payload);
                        stop_ref.store(true, Ordering::SeqCst);
                    }
                }
            }
            if let Some(payload) = panic {
                resume_unwind(payload);
            }
            match failure {
                Some(error) => Err(error),
                None => stderr_file.flush(),
            }
        });
        let watchdog = scope.spawn(|| {
            let mut reason: Option<&AtomicBool> = None;
            let mut killed = false;
            while !done.load(Ordering::SeqCst) {
                if reason.is_none() && !stop.load(Ordering::SeqCst) {
                    if limit.is_some_and(|limit| clock.elapsed_ms() >= limit.as_millis() as u64) {
                        reason = Some(&timed_out);
                    } else if ctx.cancel.is_cancelled() {
                        reason = Some(&cancelled);
                    }
                    if let Some(flag) = reason {
                        flag.store(true, Ordering::SeqCst);
                    }
                }
                if (reason.is_some() || stop.load(Ordering::SeqCst)) && !killed {
                    kill_clock.start();
                    killed = killer.kill().is_ok();
                }
                std::thread::park_timeout(Duration::from_millis(20));
            }
        });
        // However this closure ends, the tool is stopped and the watchdog told to finish. A panic of `on_line` or
        // `on_output` below leaves the closure early, and without this the tool would run on and nothing would end.
        let mut guard = RunGuard {
            child: Some(child),
            killer: &killer,
            kill_clock: &kill_clock,
            done: &done,
            watchdog: watchdog.thread(),
            armed: true,
        };

        let tee = tee_each(&mut stdout_reader, &mut *out_file, &mut *timing, &clock, &mut |line| {
            let text = line_text(line);
            if keep == Keep::All {
                stdout.extend_from_slice(line);
                (ctx.on_output)(OutputStream::Stdout, &text);
            }
            if on_line(&text) == LineAction::Kill {
                stop.store(true, Ordering::SeqCst);
                kill_clock.start();
                let _ = killer.kill();
            }
        });
        if tee.is_err() {
            // The recording cannot go on, so the tool must not either. Draining what is left keeps it from blocking
            // on a full pipe while the watchdog kills it.
            stop.store(true, Ordering::SeqCst);
            watchdog.thread().unpark();
            let _ = io::copy(&mut stdout_reader, &mut io::sink());
        }
        let waited = guard.wait();
        drop(guard);
        let stderr_outcome = stderr_thread.join();
        (tee, waited, stderr_outcome)
    });
    let stderr_result = match stderr_outcome {
        Ok(result) => result,
        Err(payload) => resume_unwind(payload),
    };
    let lines = tee?;
    let (exit_code, left_running) = match waited? {
        Exit::Ended(exit_code) => (exit_code, false),
        Exit::LeftRunning => (None, true),
    };
    stderr_result?;

    let elapsed_ms = clock.elapsed_ms();
    std::fs::write(
        with_suffix(out, ".exit.json"),
        format!(
            "{{\"exit_code\":{},\"elapsed_ms\":{},\"lines\":{}{}}}\n",
            exit_code.unwrap_or(-1),
            elapsed_ms,
            lines,
            if left_running { ",\"left_running\":true" } else { "" }
        ),
    )?;
    Ok(RunResult {
        exit_code,
        lines,
        elapsed_ms,
        started_unix,
        timed_out: timed_out.load(Ordering::SeqCst),
        cancelled: cancelled.load(Ordering::SeqCst),
        left_running,
        stdout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_from_settings_are_120s_30min_30min_10s() {
        assert_eq!(
            Limits::from_settings(&Settings::default()),
            Limits {
                header: Duration::from_secs(120),
                scan: Duration::from_secs(30 * 60),
                exit_wait: Duration::from_secs(30 * 60),
                after_kill: Duration::from_secs(10),
                kill_wait: Duration::from_secs(90),
                stall: Duration::from_secs(300),
                no_line: Duration::from_secs(300),
                read_error_rate: 20,
                read_errors: Duration::from_secs(15 * 60),
            }
        );
        let short = Settings { scan_timeout_min: 2, exit_wait_min: 3, ..Settings::default() };
        assert_eq!(Limits::from_settings(&short).scan, Duration::from_secs(120));
        assert_eq!(Limits::from_settings(&short).exit_wait, Duration::from_secs(180));
    }

    #[test]
    fn a_cancel_token_is_shared_by_its_clones() {
        let token = CancelToken::default();
        let clone = token.clone();
        assert!(!clone.is_cancelled());
        token.cancel();
        assert!(clone.is_cancelled());
    }
}
