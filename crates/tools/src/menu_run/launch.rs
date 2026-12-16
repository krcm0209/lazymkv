//! The launch (agent mode step 4, pull request 2, Task 3): a launcher or a driver started through the platform's
//! process guard with no input, its two output streams kept in memory (the last `OUTPUT_MAX` bytes of each), a time
//! limit and a way to cancel, and the reading of the Windows launcher's last line. `launch_recorded` (agent mode step
//! 5, Task 4) starts a program the same way but writes its two streams to new files, up to a bound. No error text
//! holds output.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::panic::resume_unwind;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lazymkv_platform::{ProcessGuard, Spawn};

use super::OUTPUT_MAX;

/// How often `launch` and `launch_recorded` look at the time limit and the cancel.
const POLL: Duration = Duration::from_millis(20);

/// Why the launcher ended, the seven words of the Windows launcher's last line, and `Killed`, which is this code's
/// own word for a process it ended itself (no launcher prints it, and `last_line` never gives it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The program ended by itself.
    Exit,
    /// The launcher's time ran out.
    Time,
    /// The launcher's limit on writes was reached.
    Write,
    /// The launcher's memory limit was reached.
    Memory,
    /// The containment could not be set up.
    Setup,
    /// The session's folders could not be made, or there was too little room.
    Folders,
    /// The launcher refused its arguments.
    Refused,
    /// The process was ended by `launch` (the time limit or a cancel).
    Killed,
}

/// The Windows launcher's last line, read (ST-6). `left` is 0 and `seconds` is 0.0 when the line does not carry them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastLine {
    /// The result code.
    pub rc: i32,
    /// Why the launcher ended.
    pub cause: Cause,
    /// The `left=` count the launcher reports.
    pub left: u32,
    /// The seconds the launcher reports.
    pub seconds: f64,
}

/// The last line of `stdout` that starts with `SBRUN rc=`, read; `None` when there is none, when its `rc` is not a
/// number or when its `cause` is none of the seven words (ST-6). This rests on one condition (T3-1): a last-line
/// launcher does not pass the contained program's output to its own standard output, so no line a disc's program
/// writes can be taken for the launcher's.
pub fn last_line(stdout: &[u8]) -> Option<LastLine> {
    let line = stdout.split(|byte| *byte == b'\n').rev().find(|line| line.starts_with(LINE_START))?;
    let text = std::str::from_utf8(line).ok()?.trim_end_matches('\r');
    let (mut rc, mut cause, mut left, mut seconds) = (None, None, 0, 0.0);
    for field in text.split(' ').skip(1) {
        match field.split_once('=') {
            Some(("rc", value)) => rc = rc_of(value),
            Some(("cause", value)) => cause = cause_of(value),
            Some(("left", value)) => left = value.parse().unwrap_or(0),
            Some(("seconds", value)) => {
                seconds = value.parse().ok().filter(|seconds: &f64| seconds.is_finite()).unwrap_or(0.0);
            }
            _ => {}
        }
    }
    Some(LastLine { rc: rc?, cause: cause?, left, seconds })
}

/// What a launcher's last line starts with.
const LINE_START: &[u8] = b"SBRUN rc=";

/// The code of an `rc=` value: a signed number, or an unsigned one the launcher writes for a Windows status (the same
/// 32 bits).
fn rc_of(value: &str) -> Option<i32> {
    let number: i64 = value.parse().ok()?;
    i32::try_from(number).ok().or_else(|| u32::try_from(number).ok().map(|bits| bits as i32))
}

/// The cause a launcher's word names; `killed` is not a launcher's word.
fn cause_of(word: &str) -> Option<Cause> {
    match word {
        "exit" => Some(Cause::Exit),
        "time" => Some(Cause::Time),
        "write" => Some(Cause::Write),
        "memory" => Some(Cause::Memory),
        "setup" => Some(Cause::Setup),
        "folders" => Some(Cause::Folders),
        "refused" => Some(Cause::Refused),
        _ => None,
    }
}

/// What a launched process left behind.
#[derive(Debug)]
pub struct Launched {
    /// The exit code, or `None` when the process ended without one.
    pub exit: Option<i32>,
    /// True when `launch` ended the process (the time limit or a cancel).
    pub killed: bool,
    /// The last `OUTPUT_MAX` bytes of standard output.
    pub stdout: Vec<u8>,
    /// The last `OUTPUT_MAX` bytes of standard error.
    pub stderr: Vec<u8>,
    /// The seconds from the start to the reaping.
    pub seconds: f64,
    /// True when an output stream was still open `SETTLE` after the reaping: a process that inherited it (one the
    /// launched program started) outlived the program. Its reader is left behind and what it had kept is returned.
    pub streams_open: bool,
}

/// How long the two output streams may stay open after the process was reaped.
const SETTLE: Duration = Duration::from_secs(2);
/// How long the two output streams may stay open after the reaping once `cancel` says so.
const CANCEL_SETTLE: Duration = Duration::from_millis(200);

/// Reads `reader` into `kept`, holding about the last `cap` bytes (at most twice that at any time), until its end or
/// its first error other than an interruption: after such an error the bytes read so far are what is kept.
fn drain(mut reader: impl Read, cap: usize, kept: &Mutex<Vec<u8>>) {
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                kept.extend_from_slice(&chunk[..count]);
                // The front is dropped only now and then, so that a long stream costs no copy of the kept bytes for
                // every chunk.
                if kept.len() >= cap.saturating_mul(2).max(chunk.len()) {
                    let excess = kept.len() - cap;
                    kept.drain(..excess);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// The last `cap` bytes of `kept`.
fn tail(kept: &Mutex<Vec<u8>>, cap: usize) -> Vec<u8> {
    let kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    kept[kept.len().saturating_sub(cap)..].to_vec()
}

/// The last `cap` bytes `reader` gives, read to its end (so that the child never blocks on a full pipe) or to its
/// first error other than an interruption.
#[cfg(test)]
fn keep_last(reader: impl Read, cap: usize) -> Vec<u8> {
    let kept = Mutex::new(Vec::new());
    drain(reader, cap, &kept);
    tail(&kept, cap)
}

/// Starts `spawn` through `guard` with no input, drains both streams on their own threads keeping the last
/// `OUTPUT_MAX` bytes of each, ends the process tree when `cap` has passed or `cancel` says so (`killed` is then
/// true), and does not return before the process has been reaped. After the reaping the streams get `SETTLE` more to
/// end, never past `cap` plus `SETTLE` from the start and only `CANCEL_SETTLE` once `cancel` says so; a stream still
/// open then (a process that inherited it lives on) is left to its reader and `streams_open` is true, so a process
/// left behind never holds the return. Err is the guard's refusal to start, or a wait that failed (the process is
/// then killed).
pub fn launch(
    guard: &dyn ProcessGuard,
    spawn: &Spawn,
    cap: Duration,
    cancel: &dyn Fn() -> bool,
) -> io::Result<Launched> {
    let kept = [(); 2].map(|()| Arc::new(Mutex::new(Vec::new())));
    let sinks = kept.clone().map(|kept| -> Sink { Box::new(move |stream| drain(stream, OUTPUT_MAX, &kept)) });
    let watched = watch(guard, spawn, cap, cancel, sinks, false)?;
    let [stdout, stderr] = kept.map(|kept| tail(&kept, OUTPUT_MAX));
    let killed = watched.stopped != Stopped::No;
    let Watched { exit, seconds, streams_open, .. } = watched;
    Ok(Launched { exit, killed, stdout, stderr, seconds, streams_open })
}

/// Why `launch_recorded` ended a process (SA-7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// It was not ended: the process ended by itself.
    No,
    /// The time stop was reached.
    Time,
    /// The cancel said so.
    Cancel,
}

/// What a process started by `launch_recorded` left, beside its two output files (SA-7).
#[derive(Debug)]
pub struct Recorded {
    /// The exit code, or `None` when the process ended without one.
    pub exit: Option<i32>,
    /// Whether, and why, the process was ended.
    pub stopped: Stopped,
    /// The seconds from the start to the reaping.
    pub seconds: f64,
    /// True when an output stream was still open after the settle time and was given up: a process that inherited
    /// it outlived the program.
    pub streams_open: bool,
    /// True when a stream had more than `max_bytes`: the rest was read and dropped.
    pub cut: bool,
}

/// Starts `spawn` through `guard` with no input, as `launch` does, but writes standard output to `out` and standard
/// error to `err` as they arrive, up to `max_bytes` each; past that a stream is still read to its end and dropped,
/// and `cut` is true. Both files are made new before the start: when one exists the error is returned and nothing is
/// started (a file this call had just made is taken away again). The process is ended at `cap` (`Stopped::Time`) or
/// when `cancel` says so (`Stopped::Cancel`) as `launch` ends one, and after it was reaped its kill handle is used
/// once more whatever the end was, which on Windows ends what is left in its Job Object. A stream still open after
/// `launch`'s settle time is given up and `streams_open` is true: its reader is not waited for, and its file may
/// still grow, up to `max_bytes`, until the last writer ends. A write to a file that fails stops the writing to that
/// file; its stream is still read to its end. Err is a file that could not be made, the guard's refusal to start (the
/// two files are then left empty), or a wait that failed (SA-7).
pub fn launch_recorded(
    guard: &dyn ProcessGuard,
    spawn: &Spawn,
    cap: Duration,
    cancel: &dyn Fn() -> bool,
    out: &Path,
    err: &Path,
    max_bytes: u64,
) -> io::Result<Recorded> {
    let out_file = new_file(out)?;
    let err_file = match new_file(err) {
        Ok(file) => file,
        Err(error) => {
            drop(out_file);
            let _ = fs::remove_file(out);
            return Err(error);
        }
    };
    let cut = Arc::new(AtomicBool::new(false));
    let sinks = [out_file, err_file].map(|file| -> Sink {
        let cut = Arc::clone(&cut);
        Box::new(move |stream| record(stream, file, max_bytes, &cut))
    });
    let watched = watch(guard, spawn, cap, cancel, sinks, true)?;
    let Watched { exit, stopped, seconds, streams_open } = watched;
    Ok(Recorded { exit, stopped, seconds, streams_open, cut: cut.load(Ordering::SeqCst) })
}

/// A file made new for writing; an existing one is an error.
fn new_file(path: &Path) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Reads `reader` to its end or its first error other than an interruption, writing the first `max_bytes` to `file`
/// as they arrive; `cut` is set when more came. After a failed write nothing more is written, and the reading goes on.
fn record(mut reader: impl Read, mut file: File, max_bytes: u64, cut: &AtomicBool) {
    let mut chunk = vec![0u8; 64 * 1024];
    let mut written: u64 = 0;
    let mut writable = true;
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                let room = usize::try_from(max_bytes.saturating_sub(written)).unwrap_or(usize::MAX);
                let take = count.min(room);
                if take < count {
                    cut.store(true, Ordering::SeqCst);
                }
                if writable && take > 0 {
                    writable = file.write_all(&chunk[..take]).is_ok();
                }
                written = written.saturating_add(take as u64);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// Where one output stream's bytes go: a function that reads the stream on its own thread.
type Sink = Box<dyn FnOnce(Box<dyn Read + Send>) + Send>;

/// What `watch` saw of a process.
struct Watched {
    exit: Option<i32>,
    stopped: Stopped,
    seconds: f64,
    streams_open: bool,
}

/// The waiting, the polling, the ending and the settle that `launch` and `launch_recorded` share: starts `spawn`
/// through `guard`, hands standard output to the first sink and standard error to the second, each on its own thread,
/// ends the process tree when `cap` has passed or `cancel` says so, and does not return before the process has been
/// reaped. With `kill_after` the kill handle is used once more after the reaping, whatever the end was. Then the
/// streams get the settle time described at `launch`; a stream still open is left to its thread.
fn watch(
    guard: &dyn ProcessGuard,
    spawn: &Spawn,
    cap: Duration,
    cancel: &dyn Fn() -> bool,
    sinks: [Sink; 2],
    kill_after: bool,
) -> io::Result<Watched> {
    let started = Instant::now();
    let mut child = guard.spawn(spawn)?;
    let killer = child.killer();
    // The readers are not scoped threads: one whose stream stays open is left behind and must not hold the return.
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let readers = sinks.len();
    for (stream, sink) in [child.take_stdout(), child.take_stderr()].into_iter().zip(sinks) {
        let done = done_tx.clone();
        std::thread::spawn(move || {
            sink(stream);
            let _ = done.send(());
        });
    }
    drop(done_tx);
    let (tx, rx) = mpsc::channel();
    let mut stopped = Stopped::No;
    let waited = std::thread::scope(|scope| {
        let waiter = scope.spawn(move || {
            let waited = child.wait();
            let _ = tx.send(());
            waited
        });
        // Until the process has been reaped this thread watches the time and the cancel, and keeps asking for the
        // kill, since one ask can fail while the process is still starting.
        loop {
            match rx.recv_timeout(POLL) {
                Err(RecvTimeoutError::Timeout) => {
                    if stopped == Stopped::No {
                        if started.elapsed() >= cap {
                            stopped = Stopped::Time;
                        } else if cancel() {
                            stopped = Stopped::Cancel;
                        }
                    }
                    if stopped != Stopped::No {
                        let _ = killer.kill();
                    }
                }
                _ => break,
            }
        }
        let waited = waiter.join().unwrap_or_else(|payload| resume_unwind(payload));
        if kill_after || waited.is_err() {
            // A wait that failed leaves the process in an unknown state: it is ended so that the streams close.
            // With `kill_after` what the process left in its tree is ended too.
            let _ = killer.kill();
        }
        waited
    });
    let seconds = started.elapsed().as_secs_f64();
    let settled = Instant::now() + SETTLE;
    let mut deadline = started.checked_add(cap.saturating_add(SETTLE)).map_or(settled, |end| end.min(settled));
    let mut finished = 0;
    while finished < readers {
        if cancel() {
            deadline = deadline.min(Instant::now() + CANCEL_SETTLE);
        }
        let Some(left) = deadline.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) else {
            break;
        };
        match done_rx.recv_timeout(left.min(POLL)) {
            Ok(()) => finished += 1,
            Err(RecvTimeoutError::Timeout) => {}
            // Every reader has ended (one that panicked has dropped its sender too).
            Err(RecvTimeoutError::Disconnected) => finished = readers,
        }
    }
    Ok(Watched { exit: waited?, stopped, seconds, streams_open: finished < readers })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_line_is_read() {
        let text = b"noise\nSBRUN rc=71 cause=time seconds=360.1 peak_mb=300 left=0 switches=mitigations\n";
        let line = last_line(text).unwrap();
        assert_eq!((line.rc, line.cause, line.left), (71, Cause::Time, 0));
        assert_eq!(line.seconds, 360.1);
    }

    #[test]
    fn every_cause_word_is_read_and_a_missing_left_or_seconds_is_zero() {
        let words = [
            ("exit", Cause::Exit),
            ("time", Cause::Time),
            ("write", Cause::Write),
            ("memory", Cause::Memory),
            ("setup", Cause::Setup),
            ("folders", Cause::Folders),
            ("refused", Cause::Refused),
        ];
        for (word, cause) in words {
            let line = last_line(format!("SBRUN rc=0 cause={word}\r\n").as_bytes()).unwrap();
            assert_eq!((line.rc, line.cause, line.left, line.seconds), (0, cause, 0, 0.0), "{word}");
        }
        let text = b"SBRUN rc=65 cause=refused reason=args seconds=0.0 peak_mb=1 left=3 switches=x";
        let with_reason = last_line(text).unwrap();
        assert_eq!((with_reason.rc, with_reason.cause, with_reason.left), (65, Cause::Refused, 3));
        // A status the launcher writes as an unsigned number is the same code as a signed one.
        assert_eq!(last_line(b"SBRUN rc=3221225786 cause=exit").unwrap().rc, 3_221_225_786_u32 as i32);
    }

    #[test]
    fn the_last_of_two_lines_counts_and_trailing_text_does_not_hide_it() {
        let two = b"SBRUN rc=1 cause=exit left=1\nSBRUN rc=2 cause=write left=2\n";
        assert_eq!(last_line(two).unwrap().rc, 2);
        let trailing = b"SBRUN rc=3 cause=memory left=4\nsome later text\nmore";
        let line = last_line(trailing).unwrap();
        assert_eq!((line.rc, line.cause, line.left), (3, Cause::Memory, 4));
        // The last line need not end with a line break.
        assert_eq!(last_line(b"x\nSBRUN rc=5 cause=exit").unwrap().rc, 5);
        // The line must start with the words; a line that only holds them does not count.
        assert!(last_line(b"  SBRUN rc=5 cause=exit\nnote SBRUN rc=6 cause=exit\n").is_none());
    }

    #[test]
    fn no_line_an_unknown_cause_or_an_unreadable_rc_gives_none() {
        assert!(last_line(b"").is_none());
        assert!(last_line(b"nothing here\n").is_none());
        assert!(last_line(b"SBRUN rc=1 cause=killed\n").is_none());
        assert!(last_line(b"SBRUN rc=1 cause=\n").is_none());
        assert!(last_line(b"SBRUN rc=1\n").is_none());
        assert!(last_line(b"SBRUN rc=x cause=exit\n").is_none());
        assert!(last_line(b"SBRUN rc= cause=exit\n").is_none());
        assert!(last_line(b"SBRUN rc=99999999999 cause=exit\n").is_none());
        assert!(last_line(b"SBRUN rc=1 cause=exit\nSBRUN rc=x cause=exit\n").is_none());
        assert!(last_line(b"SBRUN rc=1 cause=exit\xff\n").is_none());
    }

    #[test]
    fn keep_last_keeps_the_end_of_a_long_stream_and_all_of_a_short_one() {
        let long: Vec<u8> = (0..100_000_u32).map(|n| (n % 251) as u8).collect();
        assert_eq!(keep_last(&long[..], 1000), &long[99_000..]);
        assert_eq!(keep_last(&long[..], 100_000), long);
        assert_eq!(keep_last(&long[..], 200_000), long);
        assert_eq!(keep_last(&b""[..], 10), b"");
        assert_eq!(keep_last(&b"abc"[..], 0), b"");
        // A reader that gives a few bytes at a time.
        struct Dribble(Vec<u8>);
        impl Read for Dribble {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let n = self.0.len().min(buf.len()).min(7);
                buf[..n].copy_from_slice(&self.0[..n]);
                self.0.drain(..n);
                Ok(n)
            }
        }
        assert_eq!(keep_last(Dribble(long.clone()), 1000), &long[99_000..]);
    }
}
