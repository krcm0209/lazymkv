//! The watcher (the installer design, part 6.2): with `--no-window` the engine starts itself once more as the real
//! engine, waits for its end and starts it again after a crash. This is its portable part. It takes no mutex and no
//! pipe, starts no thread and makes no Job Object. Def: the installer's watcher, task 1.

use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// The pause before each new start. Def: the installer's watcher, task 1. Use: the same.
pub const PAUSE: Duration = Duration::from_secs(2);

/// The word the watcher adds to the engine's arguments. Def: the installer's watcher, task 1. Use: task 2.
pub const WATCHED: &str = "--watched";

/// The word before the code of the crash that the engine follows. Def: the installer's watcher, task 1. Use: task 2.
pub const RESTARTED_AFTER: &str = "--restarted-after";

/// Why no engine runs after the watcher gave up. Def: the installer's watcher, task 1. Use: task 2.
pub const GIVEN_UP: &str = "lazymkv stopped by itself several times, so it was not started again.";

/// The two limits of new starts, each in a window that moves. Def and use: the installer's watcher, task 1.
const SHORT: Duration = Duration::from_secs(10 * 60);
const MOST_IN_SHORT: usize = 3;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const MOST_IN_DAY: usize = 5;

/// What the watcher does after the engine ended. Def: the installer's watcher, task 1. Use: the same.
#[derive(Debug, PartialEq, Eq)]
pub enum After {
    /// A stop that was asked for, or a refused start: end with the same code.
    End(i32),
    /// A crash: start the engine again.
    StartAgain,
    /// A crash too many: end with this code, 1 for an end without one.
    GiveUp(i32),
}

/// The new starts so far. Def: the installer's watcher, task 1. Use: the same.
#[derive(Default)]
pub struct Restarts {
    /// When each new start of the last 24 hours was made, oldest first, from the watcher's own start.
    starts: VecDeque<Duration>,
}

impl Restarts {
    /// What follows an end with `code` (None: a signal outside Windows) at `now`. `StartAgain` counts as a start at
    /// `now`. Def: the installer's watcher, task 1. Use: the same.
    pub fn after(&mut self, code: Option<i32>, now: Duration) -> After {
        if let Some(code @ 0..=2) = code {
            return After::End(code);
        }
        while self.starts.front().is_some_and(|&start| now.saturating_sub(start) > DAY) {
            self.starts.pop_front();
        }
        let in_short = self.starts.iter().filter(|&&start| now.saturating_sub(start) < SHORT).count();
        if in_short >= MOST_IN_SHORT || self.starts.len() >= MOST_IN_DAY {
            return After::GiveUp(code.unwrap_or(1));
        }
        self.starts.push_back(now);
        After::StartAgain
    }
}

/// How the watching ended, with the code of the last end, 1 for an end without one. Def: the installer's watcher,
/// task 1. Use: task 2.
#[derive(Debug, PartialEq, Eq)]
pub enum Watched {
    Ended(i32),
    GaveUp(i32),
}

/// Runs the engine until it is not to be started again. `run` runs it once and gives its code; its argument is
/// `exit_text` of the crash before, None at the first start. `now` is the time since the watcher's own start. An `Err`
/// of `run` ends the loop with it. Def: the installer's watcher, task 1. Use: task 2.
pub fn watch(
    run: &mut dyn FnMut(Option<String>) -> io::Result<Option<i32>>,
    now: &dyn Fn() -> Duration,
    pause: &dyn Fn(Duration),
) -> io::Result<Watched> {
    let mut restarts = Restarts::default();
    let mut crashed = None;
    loop {
        let code = run(crashed.take())?;
        match restarts.after(code, now()) {
            After::End(code) => return Ok(Watched::Ended(code)),
            After::GiveUp(code) => return Ok(Watched::GaveUp(code)),
            After::StartAgain => {
                pause(PAUSE);
                crashed = Some(exit_text(code));
            }
        }
    }
}

/// Runs `program` once with `args`, then `WATCHED`, then `RESTARTED_AFTER <crashed>` if there is one, and waits for
/// its end. Standard input, output and error are inherited. Def: the installer's watcher, task 1. Use: task 2.
pub fn run_once(program: &Path, args: &[String], crashed: Option<&str>) -> io::Result<Option<i32>> {
    let mut command = Command::new(program);
    command.args(args).arg(WATCHED);
    if let Some(crashed) = crashed {
        command.args([RESTARTED_AFTER, crashed]);
    }
    Ok(command.status()?.code())
}

/// An exit code as Windows' own lists show it: a number up to 255, `0xC0000005` above (and for a negative one), and
/// `none` without a code. Def: the installer's watcher, task 1. Use: the same, task 2.
pub fn exit_text(code: Option<i32>) -> String {
    match code {
        None => "none".to_string(),
        Some(code @ 0..=255) => code.to_string(),
        Some(code) => format!("0x{:08X}", code as u32),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const MINUTE: u64 = 60;

    fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn only_an_end_nobody_asked_for_starts_the_engine_again() {
        for code in [0, 1, 2] {
            assert_eq!(Restarts::default().after(Some(code), at(5)), After::End(code));
        }
        // 3 is the engine's own, 101 a panic. The negative ones are Windows' for a crash and for a program ended from
        // outside, and None is a signal outside Windows.
        for code in [Some(3), Some(101), Some(-1), Some(-1_073_741_819), None] {
            assert_eq!(Restarts::default().after(code, at(5)), After::StartAgain, "{code:?}");
        }
    }

    #[test]
    fn it_gives_up_after_three_in_ten_minutes_or_five_in_a_day() {
        let crashes = |times: &[u64]| {
            let mut restarts = Restarts::default();
            times.iter().map(|time| restarts.after(Some(3), at(time * MINUTE)) == After::StartAgain).collect::<Vec<_>>()
        };
        assert_eq!(crashes(&[0, 4, 9, 9]), [true, true, true, false]);
        assert_eq!(crashes(&[0, 4, 9, 11]), [true, true, true, true], "the first is more than ten minutes ago");
        assert_eq!(crashes(&[0, 60, 120, 180, 240, 300]), [true, true, true, true, true, false]);
        assert_eq!(crashes(&[0, 60, 120, 180, 240, 24 * 60 + 1]), [true; 6], "the first is more than a day ago");
        let mut restarts = Restarts::default();
        for _ in 0..3 {
            restarts.after(Some(3), at(0));
        }
        assert_eq!(restarts.after(Some(-1), at(1)), After::GiveUp(-1), "with the code of the last end");
        assert_eq!(restarts.after(None, at(1)), After::GiveUp(1), "an end without a code");
    }

    /// The fourth run is long, so its crash is more than ten minutes after the three before it.
    #[test]
    fn a_crash_counts_from_the_end_of_its_run() {
        let clock = Cell::new(Duration::ZERO);
        let mut runs = [(0, 3), (0, 3), (0, 3), (11, 3), (0, 0)].into_iter();
        let mut run = |_: Option<String>| {
            let (minutes, code) = runs.next().expect("no start after the end with 0");
            clock.set(clock.get() + at(minutes * MINUTE));
            Ok(Some(code))
        };
        assert_eq!(watch(&mut run, &|| clock.get(), &|_| {}).unwrap(), Watched::Ended(0));
    }

    #[test]
    fn a_code_reads_as_in_windows_own_lists() {
        let texts = [Some(3), Some(255), Some(-1), Some(-1_073_741_819), None].map(exit_text);
        assert_eq!(texts, ["3", "255", "0xFFFFFFFF", "0xC0000005", "none"]);
    }
}
