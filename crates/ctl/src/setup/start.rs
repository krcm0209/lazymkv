//! `lazymkvctl setup start` (the installer's design, part 5.3, step 5, and part 5.6): starts the engine after its files
//! were replaced, and waits until it answers. Pure over `SetupPc` and `Engine`, but for the reason of a refused start
//! in the data folder.

use std::time::Duration;

use lazymkv_platform::read_start_refused;
use lazymkv_platform::setup::SetupPc;

use super::{Engine, LOOK, SNAPSHOT};

/// How long the engine has to answer. The start itself goes on after that.
const START: Duration = Duration::from_secs(180);
/// How long Windows has to start the program, from the first request or from the end of an old engine.
const APPEAR: Duration = Duration::from_secs(30);
/// How often the start is asked for again: Task Scheduler ignores one while it still sees the old engine (SP-R3).
const AGAIN: Duration = Duration::from_secs(5);

/// What came of `start`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Started {
    /// It answers, with the right version.
    Runs,
    /// It runs and does not answer yet.
    Starting,
    /// It does not run, or it is another version. The text says why.
    Failed(String),
}

/// Starts the engine's task and looks every half second whether the engine answers with the version `this`. Windows
/// takes the start of a task whose program still runs, also one that just ended, and does nothing. So the start is
/// asked for again until a new engine is there. An engine that ran before the start is the old one until it is gone.
/// While it is there a start that Windows refuses is no failure, since somebody may have started it without the task.
pub(crate) fn start(pc: &dyn SetupPc, engine: &dyn Engine, this: &str) -> Started {
    // The loop reports an error of this look.
    let mut old = pc.running().is_ok_and(|running| running.engine);
    let from = pc.unix();
    let start_task = || pc.start_engine().map_err(|detail| format!("Windows did not start its task: {detail}"));
    match start_task() {
        Err(reason) if !old => return Started::Failed(reason),
        _ => {}
    }
    let mut began = pc.now();
    let mut asked = began;
    // Whether a new engine was there.
    let mut seen = false;
    loop {
        let running = match pc.running() {
            Ok(running) => running,
            Err(detail) => return Started::Failed(format!("Windows did not say which programs run: {detail}")),
        };
        let waited = pc.now().saturating_sub(began);
        if running.engine {
            seen |= !old;
            match engine.version(SNAPSHOT) {
                Some(version) if version == this => return Started::Runs,
                Some(version) => return Started::Failed(format!("Another version of lazymkv answers, {version}.")),
                None if waited >= START && old => {
                    return Started::Failed("It ran before this start and does not answer.".to_string());
                }
                None if waited >= START => return Started::Starting,
                None => {}
            }
        } else if let Some(reason) = refusal(pc, from) {
            return Started::Failed(reason);
        } else if !old && (seen || waited >= APPEAR) {
            return Started::Failed(no_reason(pc));
        } else if old || pc.now().saturating_sub(asked) >= AGAIN {
            if let Err(reason) = start_task() {
                return Started::Failed(reason);
            }
            asked = pc.now();
            if old {
                (old, began) = (false, asked);
            }
        }
        pc.pause(LOOK);
    }
}

/// Why the engine refused to start at `from` or later. The file of an earlier refusal stays there, and its reason is
/// not that of this start (TS-R23).
fn refusal(pc: &dyn SetupPc, from: u64) -> Option<String> {
    let refused = read_start_refused(&pc.data_folder()?)?;
    (refused.time >= from).then_some(refused.message)
}

/// What to say of an engine that ended, or never ran, without a reason.
fn no_reason(pc: &dyn SetupPc) -> String {
    match pc.data_folder() {
        Some(folder) => format!("Its log may say why: {}", folder.join("engine.log").display()),
        None => "It gave no reason.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::FakePc;
    use lazymkv_platform::setup::Running;
    use serde_json::Value;

    use super::super::tests::{runs, ENGINE};
    use super::super::Answer;
    use super::*;

    thread_local! {
        /// The folders of `idle`, which go when the test's thread ends.
        static FOLDERS: RefCell<Vec<Scratch>> = const { RefCell::new(Vec::new()) };
    }

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// A PC on which nothing of lazymkv runs, with a folder of its own.
    fn idle() -> FakePc {
        let scratch = Scratch::new("ctl-setup-start");
        let pc = FakePc::fresh(&scratch.0);
        FOLDERS.with_borrow_mut(|folders| folders.push(scratch));
        pc
    }

    /// An engine that says its version after some questions, or never.
    struct Version {
        silent: Cell<usize>,
        version: Option<&'static str>,
    }

    impl Version {
        /// It answers after `silent` questions without an answer.
        fn after(silent: usize, version: &'static str) -> Version {
            Version { silent: Cell::new(silent), version: Some(version) }
        }

        fn never() -> Version {
            Version { silent: Cell::new(0), version: None }
        }
    }

    impl Engine for Version {
        fn shutdown(&self, _payload: &Value, _most: Option<Duration>) -> Answer {
            panic!("nobody who starts an engine stops it")
        }

        fn version(&self, most: Duration) -> Option<String> {
            assert_eq!(most, secs(10));
            match self.silent.get().checked_sub(1) {
                Some(left) => {
                    self.silent.set(left);
                    None
                }
                None => self.version.map(str::to_string),
            }
        }
    }

    fn its_log(pc: &FakePc) -> Started {
        Started::Failed(format!("Its log may say why: {}", pc.log().display()))
    }

    #[test]
    fn it_is_done_when_this_version_answers() {
        let pc = idle().starts(ENGINE);
        assert_eq!(start(&pc, &Version::after(4, "0.2.0"), "0.2.0"), Started::Runs);
        assert_eq!(pc.now(), secs(2), "four looks without an answer");
        let pc = idle().starts(ENGINE);
        assert_eq!(
            start(&pc, &Version::after(4, "0.1.0"), "0.2.0"),
            Started::Failed("Another version of lazymkv answers, 0.1.0.".into())
        );
    }

    #[test]
    fn an_engine_that_is_slow_is_still_starting() {
        let pc = idle().starts(ENGINE);
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), Started::Starting);
        assert!(pc.now() >= secs(180) && pc.now() < secs(182));
    }

    /// Review Focus 3. The clock of the stand-in begins at 1_800_000_000.
    #[test]
    fn only_a_reason_from_this_start_is_shown() {
        for (time, shown) in [(1_800_000_000, true), (1_799_999_999, false)] {
            let pc = idle().starts_and_ends_after(secs(1)).refused(time, "The disc folder is not there.");
            let expected = if shown {
                Started::Failed("The disc folder is not there.".into())
            } else {
                its_log(&pc)
            };
            assert_eq!(start(&pc, &Version::never(), "0.2.0"), expected, "{time}");
            assert!(pc.now() < secs(2), "its end is seen at once");
        }
    }

    #[test]
    fn an_old_reason_says_nothing_of_an_engine_that_runs() {
        let pc = idle().starts(ENGINE).refused(1_799_999_999, "The disc folder is not there.");
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), Started::Starting);
        let pc = idle().starts(ENGINE).refused(1_799_999_999, "The disc folder is not there.");
        assert_eq!(start(&pc, &Version::after(4, "0.2.0"), "0.2.0"), Started::Runs);
    }

    #[test]
    fn an_engine_that_nobody_saw_is_known_by_its_reason() {
        let pc = idle().starts_and_ends_after(Duration::ZERO).refused(1_800_000_000, "The disc folder is not there.");
        let said = Started::Failed("The disc folder is not there.".into());
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), said);
        assert!(pc.now() < secs(1));
    }

    #[test]
    fn an_engine_that_never_appears_is_a_failure_after_half_a_minute() {
        let pc = idle();
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), its_log(&pc));
        assert!(pc.now() >= secs(30) && pc.now() < secs(32));
        assert_eq!(pc.engine_starts.get(), 6, "at 0, 5, 10, 15, 20 and 25 seconds");
        // One that takes its time is waited for.
        let start_of = Ok(vec![(secs(25), ENGINE)]);
        let pc = FakePc { start: start_of, ..idle() };
        assert_eq!(start(&pc, &Version::after(4, "0.2.0"), "0.2.0"), Started::Runs);
        let pc = FakePc { data_folder: None, ..idle() };
        let said = Started::Failed("It gave no reason.".into());
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), said, "no place to name");
    }

    #[test]
    fn a_task_that_does_not_start_is_a_failure_with_the_detail() {
        let pc = FakePc { start: Err("the task is not there".into()), ..idle() };
        let said = Started::Failed("Windows did not start its task: the task is not there".into());
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), said);
        assert_eq!(pc.now(), Duration::ZERO);
    }

    #[test]
    fn programs_that_windows_does_not_name_are_a_failure() {
        let pc = FakePc { no_list: Some("no list".into()), ..idle().starts(ENGINE) };
        let said = Started::Failed("Windows did not say which programs run: no list".into());
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), said);
    }

    /// An engine that runs before the start, answers nobody and is gone after 1.5 seconds: one that is ending.
    fn ending() -> FakePc {
        idle().until(Duration::ZERO, ENGINE).until(Duration::from_millis(1500), Running::default())
    }

    /// Windows takes the start of a task whose program still runs and does nothing.
    #[test]
    fn an_engine_that_was_still_ending_is_followed_by_a_new_one() {
        let pc = FakePc { ignored_starts: 1, ..ending().starts(ENGINE) };
        assert_eq!(start(&pc, &Version::after(3, "0.2.0"), "0.2.0"), Started::Runs);
        assert_eq!(pc.engine_starts.get(), 2);
    }

    #[test]
    fn a_new_engine_that_ends_is_not_started_again() {
        let pc = idle().starts_and_ends_after(secs(2));
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), its_log(&pc));
        assert_eq!(pc.engine_starts.get(), 1);
    }

    /// Task Scheduler may see the end of a program a moment late, and ignores a start until then.
    #[test]
    fn a_start_that_windows_does_not_take_is_asked_for_again() {
        let pc = FakePc { ignored_starts: 2, ..ending().starts(ENGINE) };
        assert_eq!(start(&pc, &Version::after(3, "0.2.0"), "0.2.0"), Started::Runs);
        assert_eq!(pc.engine_starts.get(), 3, "at 0, at the old engine's end and 5 seconds later");
        // The old engine left the list just before the first look.
        let pc = FakePc { ignored_starts: 1, ..idle().starts(ENGINE) };
        assert_eq!(start(&pc, &Version::after(0, "0.2.0"), "0.2.0"), Started::Runs);
        assert_eq!(pc.engine_starts.get(), 2);
    }

    #[test]
    fn an_old_engine_that_nothing_follows_has_half_a_minute_from_its_end() {
        let pc = FakePc { ignored_starts: 1, ..ending().starts(Running::default()) };
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), its_log(&pc));
        assert!(pc.now() >= secs(31) && pc.now() < secs(33), "{:?}", pc.now());
        assert_eq!(pc.engine_starts.get(), 7, "at 0, then at 1.5 seconds and every 5 seconds from there");
    }

    /// Somebody switched the task off, or started the engine by hand: lazymkv runs all the same.
    #[test]
    fn a_refused_start_is_no_failure_while_an_engine_answers() {
        let pc = FakePc { start: Err("the task is switched off".into()), ..runs(ENGINE) };
        assert_eq!(start(&pc, &Version::after(2, "0.2.0"), "0.2.0"), Started::Runs);
        assert_eq!(pc.now(), secs(1), "two looks without an answer");
    }

    #[test]
    fn a_refused_start_is_a_failure_once_the_old_engine_is_gone() {
        let pc = FakePc { start: Err("the task is switched off".into()), ..ending() };
        let said = Started::Failed("Windows did not start its task: the task is switched off".into());
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), said);
        assert_eq!(pc.now(), Duration::from_millis(1500), "the old engine's end");
    }

    #[test]
    fn an_old_engine_that_stays_and_is_silent_is_a_failure() {
        let pc = runs(ENGINE);
        let said = Started::Failed("It ran before this start and does not answer.".into());
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), said);
        assert!(pc.now() >= secs(180) && pc.now() < secs(182));
        assert_eq!(pc.engine_starts.get(), 1, "Windows takes no start while it runs");
    }

    #[test]
    fn an_old_engine_that_leaves_a_reason_is_not_followed() {
        let pc = FakePc { ignored_starts: 1, ..ending().starts(ENGINE) }.refused(1_800_000_000, "The disc is gone.");
        assert_eq!(start(&pc, &Version::never(), "0.2.0"), Started::Failed("The disc is gone.".into()));
        assert_eq!(pc.engine_starts.get(), 1);
    }

    /// The app that waits for its engine is no engine.
    #[test]
    fn an_app_alone_is_no_start() {
        let pc = idle().starts(Running { engine: false, app: true });
        assert_eq!(start(&pc, &Version::after(0, "0.2.0"), "0.2.0"), its_log(&pc));
    }
}
