//! The launch (agent mode step 4, pull request 2, Task 3): a launcher or a driver started through the platform's
//! process guard with no input, its two output streams kept in memory (the last `OUTPUT_MAX` bytes of each), a time
//! limit and a way to cancel, and the reading of the Windows launcher's last line. No error text holds output.

use std::io::{self, Read};
use std::panic::resume_unwind;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use lazymkv_platform::{ProcessGuard, Spawn};

use super::OUTPUT_MAX;

/// How often `launch` looks at the time limit and the cancel.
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
/// number or when its `cause` is none of the seven words (ST-6).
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
}

/// The last `cap` bytes `reader` gives, read to its end (so that the child never blocks on a full pipe).
fn keep_last(mut reader: impl Read, cap: usize) -> Vec<u8> {
    let mut kept: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                kept.extend_from_slice(&chunk[..count]);
                // The front is dropped only now and then, so that a long stream costs no copy of the kept bytes for
                // every chunk.
                if kept.len() >= cap.saturating_mul(2).max(chunk.len()) {
                    kept.drain(..kept.len() - cap);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    if kept.len() > cap {
        kept.drain(..kept.len() - cap);
    }
    kept
}

/// Starts `spawn` through `guard` with no input, drains both streams on their own threads keeping the last
/// `OUTPUT_MAX` bytes of each, ends the process tree when `cap` has passed or `cancel` says so (`killed` is then
/// true), and does not return before the process has been reaped. Err is the guard's refusal to start, or a wait that
/// failed (the process is then killed).
pub fn launch(
    guard: &dyn ProcessGuard,
    spawn: &Spawn,
    cap: Duration,
    cancel: &dyn Fn() -> bool,
) -> io::Result<Launched> {
    let started = Instant::now();
    let mut child = guard.spawn(spawn)?;
    let killer = child.killer();
    let stdout = child.take_stdout();
    let stderr = child.take_stderr();
    let (tx, rx) = mpsc::channel();
    let mut killed = false;
    let (waited, out, err) = std::thread::scope(|scope| {
        let out = scope.spawn(move || keep_last(stdout, OUTPUT_MAX));
        let err = scope.spawn(move || keep_last(stderr, OUTPUT_MAX));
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
                    killed = killed || started.elapsed() >= cap || cancel();
                    if killed {
                        let _ = killer.kill();
                    }
                }
                _ => break,
            }
        }
        let waited = waiter.join().unwrap_or_else(|payload| resume_unwind(payload));
        if waited.is_err() {
            // A wait that failed leaves the process in an unknown state: it is ended so that the streams close.
            let _ = killer.kill();
        }
        let out = out.join().unwrap_or_else(|payload| resume_unwind(payload));
        let err = err.join().unwrap_or_else(|payload| resume_unwind(payload));
        (waited, out, err)
    });
    Ok(Launched { exit: waited?, killed, stdout: out, stderr: err, seconds: started.elapsed().as_secs_f64() })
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
