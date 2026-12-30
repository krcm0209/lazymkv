//! The watcher over real child processes (the installer's watcher, task 1): `fake-engine` stands for the engine and
//! ends as `ends.txt` in the test's folder says.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::Path;
use std::time::Duration;

use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_engine::watcher::{run_once, watch, Watched};

/// A test's own folder, the watcher's clock and the pauses it asked for. A pause moves the clock and waits not at all.
struct Stand {
    dir: Scratch,
    clock: Cell<Duration>,
    pauses: RefCell<Vec<Duration>>,
}

impl Stand {
    /// `ends`: one word for each start in turn.
    fn new(ends: &[&str]) -> Stand {
        let dir = Scratch::new("watcher");
        dir.write("ends.txt", ends.join(" "));
        Stand { dir, clock: Cell::new(Duration::ZERO), pauses: RefCell::new(Vec::new()) }
    }

    /// The arguments every start has before the watcher's own words.
    fn args(&self) -> Vec<String> {
        vec!["--no-window".to_string(), "--data".to_string(), self.dir.0.to_string_lossy().into_owned()]
    }

    fn watch(&self) -> Watched {
        let program = Path::new(env!("CARGO_BIN_EXE_fake-engine"));
        let args = self.args();
        let mut run = |crashed: Option<String>| run_once(program, &args, crashed.as_deref());
        let pause = |length: Duration| {
            self.pauses.borrow_mut().push(length);
            self.clock.set(self.clock.get() + length);
        };
        watch(&mut run, &|| self.clock.get(), &pause).unwrap()
    }

    /// The arguments of each start, without the ones every start has.
    fn starts(&self) -> Vec<String> {
        let before = format!("{} ", self.args().join(" "));
        let text = fs::read_to_string(self.dir.0.join("starts.txt")).unwrap();
        text.lines().map(|line| line.strip_prefix(&before).unwrap_or(line).to_string()).collect()
    }

    fn pauses(&self) -> Vec<Duration> {
        self.pauses.borrow().clone()
    }
}

#[test]
fn a_crashed_engine_is_started_again_and_an_asked_stop_ends_the_watcher() {
    let stand = Stand::new(&["3", "0"]);
    assert_eq!(stand.watch(), Watched::Ended(0));
    assert_eq!(stand.starts(), ["--watched", "--watched --restarted-after 3"]);
    assert_eq!(stand.pauses(), [Duration::from_secs(2)]);
}

#[test]
fn a_refused_start_is_not_tried_again() {
    for (word, code) in [("0", 0), ("1", 1), ("2", 2)] {
        let stand = Stand::new(&[word]);
        assert_eq!(stand.watch(), Watched::Ended(code));
        assert_eq!(stand.starts().len(), 1, "{word}");
    }
    let stand = Stand::new(&["3", "1"]);
    assert_eq!(stand.watch(), Watched::Ended(1), "also after a crash");
    assert_eq!(stand.starts().len(), 2);
}

#[test]
fn a_panic_and_an_abort_count_as_crashes() {
    let stand = Stand::new(&["panic", "abort", "0"]);
    assert_eq!(stand.watch(), Watched::Ended(0));
    let starts = stand.starts();
    assert_eq!(starts.len(), 3);
    assert_eq!(starts[1], "--watched --restarted-after 101");
    // An abort is a signal on Unix and one of Windows' own codes there.
    let aborted = if cfg!(windows) { "--watched --restarted-after 0x" } else { "--watched --restarted-after none" };
    assert!(starts[2].starts_with(aborted), "{starts:?}");
}

#[test]
fn it_gives_up_with_the_last_code() {
    let stand = Stand::new(&["3", "3", "3", "7", "0"]);
    assert_eq!(stand.watch(), Watched::GaveUp(7));
    assert_eq!(stand.starts().len(), 4, "the first start and three more");
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
    let missing = std::env::temp_dir().join("lazymkv-no-such-engine");
    let mut run = |_: Option<String>| run_once(&missing, &[], None);
    assert!(watch(&mut run, &|| Duration::ZERO, &|_| {}).is_err());
}
