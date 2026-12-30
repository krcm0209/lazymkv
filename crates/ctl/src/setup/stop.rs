//! `lazymkvctl setup stop` (the installer's design, part 5.5): ends lazymkv before its files are replaced or removed.
//! The files are free only when none of its programs runs, so that alone is the end, whatever the engine answered. Pure
//! over `SetupPc` and `Engine`.

use std::time::Duration;

use lazymkv_platform::setup::{Running, SetupPc};
use serde_json::{json, Value};

use super::{Answer, Engine, LOOK};

/// How long the engine has for its answer to the plain question, which it gives at once.
const ASK: Duration = Duration::from_secs(30);
/// How long it has for its `ok` to a forced stop, which comes when every step has ended.
const FORCE: Duration = Duration::from_secs(180);
/// How long an engine may run without an answer. One that is starting takes no questions yet.
const SILENCE: Duration = Duration::from_secs(180);
/// How long the app has to end once no engine runs.
const APP: Duration = Duration::from_secs(15);

/// How the engine is asked to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum How {
    /// Only when it has nothing in work.
    Ask,
    /// Once the steps that run have ended.
    Wait,
    /// Now. The steps that run are cancelled.
    Force,
}

/// What came of `stop`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stopped {
    /// Nothing of lazymkv runs any more.
    Done,
    /// The engine works on a disc, and nothing changed. Only `How::Ask` ends so.
    Busy,
    /// Something still runs. The text is the sentence for the user.
    Failed(String),
}

/// Ends the engine, its watcher and the desktop app, for an update or else for a removal. It looks every half second
/// and asks an engine that runs each time, also after an `ok`, since the watcher starts one again that crashed while it
/// stopped (TS-R20). The app ends with its engine; one that runs without an engine is told to. Nothing runs any more
/// when two looks in a row say so, since an engine that Task Scheduler is just starting is in no list yet. The very
/// first look is enough alone.
pub(crate) fn stop(pc: &dyn SetupPc, engine: &dyn Engine, how: How, update: bool) -> Stopped {
    let (payload, most) = question(how, update);
    // Since when the engine that runs has given no answer.
    let mut silent = None;
    // Since when the app runs without an engine.
    let mut alone = None;
    // Whether a look that finds nothing is enough now.
    let mut clear = true;
    loop {
        let running = match pc.running() {
            Ok(running) => running,
            Err(detail) => return Stopped::Failed(format!("Windows did not say which programs run: {detail}")),
        };
        let now = pc.now();
        match running {
            Running { engine: true, .. } => {
                (clear, alone) = (false, None);
                if silent.is_some_and(|since| now.saturating_sub(since) >= SILENCE) {
                    let sentence = "lazymkv runs but does not answer. Restart the PC, then run this again.";
                    return Stopped::Failed(sentence.to_string());
                }
                match engine.shutdown(&payload, most) {
                    Answer::Done => silent = None,
                    Answer::Refused(_) if how == How::Ask => return Stopped::Busy,
                    Answer::Refused(message) => return Stopped::Failed(message),
                    // It was there until now, and a wait can have taken hours.
                    Answer::BrokeOff => silent = Some(pc.now()),
                    Answer::Nobody => silent = silent.or(Some(now)),
                }
            }
            Running { app: true, .. } => {
                (clear, silent) = (false, None);
                let since = *alone.get_or_insert(now);
                // At each look, since the event is away for a moment when one copy of the app takes over from another.
                let told = pc.close_app();
                if now.saturating_sub(since) >= APP {
                    return Stopped::Failed(app_stays(told));
                }
            }
            Running { .. } if clear => return Stopped::Done,
            Running { .. } => (clear, silent, alone) = (true, None, None),
        }
        pc.pause(LOOK);
    }
}

/// The payload of the request, and how long its answer may take. A removal gives no reason, since the reasons that the
/// engine knows are for a lazymkv that comes back (TS-R21).
fn question(how: How, update: bool) -> (Value, Option<Duration>) {
    let (mut payload, most) = match how {
        How::Ask => (json!({"force": false}), Some(ASK)),
        How::Wait => (json!({"force": false, "wait": true}), None),
        How::Force => (json!({"force": true}), Some(FORCE)),
    };
    if update {
        payload["reason"] = json!("update");
    }
    (payload, most)
}

/// The sentence for an app that still runs, by what the last `close_app` gave.
fn app_stays(told: Result<bool, String>) -> String {
    match told {
        Ok(true) => "lazymkv's icon is still beside the clock. End lazymkv there, then run this again.".to_string(),
        // Only a box of lazymkv.exe is open, or another program has its name.
        Ok(false) => "A window of lazymkv is still open. Close it, then run this again.".to_string(),
        Err(detail) => format!("lazymkv could not be told to end: {detail}"),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use lazymkv_platform::fakes::FakePc;

    use super::super::tests::{idle, runs, APP, ENGINE, ENGINE_AND_APP};
    use super::*;

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn failed(sentence: &str) -> Stopped {
        Stopped::Failed(sentence.to_string())
    }

    /// An engine that gives its answers in turn, the last one again and again, and keeps what it was asked. No answer
    /// takes any time.
    struct Scripted {
        answers: RefCell<VecDeque<Answer>>,
        asked: RefCell<Vec<(Value, Option<Duration>)>>,
    }

    impl Scripted {
        fn new(answers: impl IntoIterator<Item = Answer>) -> Scripted {
            Scripted { answers: RefCell::new(answers.into_iter().collect()), asked: RefCell::default() }
        }

        /// The payloads.
        fn asked(&self) -> Vec<Value> {
            self.asked.borrow().iter().map(|(payload, _)| payload.clone()).collect()
        }
    }

    impl Engine for Scripted {
        fn shutdown(&self, payload: &Value, most: Option<Duration>) -> Answer {
            self.asked.borrow_mut().push((payload.clone(), most));
            let mut answers = self.answers.borrow_mut();
            let last = answers.len() == 1;
            let answer = if last { answers.front().cloned() } else { answers.pop_front() };
            answer.expect("a question that the test does not expect")
        }

        fn version(&self, _most: Duration) -> Option<String> {
            panic!("nobody who stops an engine asks for its version")
        }
    }

    /// An engine whose questions take time on the clock of `pc`: how long each takes, and its answer, the last one
    /// again and again.
    struct Slow<'a> {
        pc: &'a FakePc,
        answers: RefCell<VecDeque<(Duration, Answer)>>,
    }

    impl Engine for Slow<'_> {
        fn shutdown(&self, _payload: &Value, _most: Option<Duration>) -> Answer {
            let mut answers = self.answers.borrow_mut();
            let last = answers.len() == 1;
            let (time, answer) = if last { answers[0].clone() } else { answers.pop_front().unwrap() };
            self.pc.pause(time);
            answer
        }

        fn version(&self, _most: Duration) -> Option<String> {
            panic!("nobody who stops an engine asks for its version")
        }
    }

    fn slow(pc: &FakePc, answers: impl IntoIterator<Item = (Duration, Answer)>) -> Slow<'_> {
        Slow { pc, answers: RefCell::new(answers.into_iter().collect()) }
    }

    #[test]
    fn nothing_runs_and_nothing_is_asked() {
        let (pc, engine) = (idle(), Scripted::new([]));
        assert_eq!(stop(&pc, &engine, How::Ask, true), Stopped::Done);
        assert!(engine.asked().is_empty());
        assert_eq!(pc.now(), Duration::ZERO, "the very first look is enough");
    }

    /// An engine that Task Scheduler is just starting is in no list yet.
    #[test]
    fn one_look_that_finds_nothing_is_not_enough() {
        for before in [ENGINE, APP] {
            let pc = runs(before).until(secs(10), Running::default()).until(Duration::from_millis(10_500), ENGINE);
            let pc = pc.until(secs(20), Running::default());
            let engine = Scripted::new([Answer::Done]);
            assert_eq!(stop(&pc, &engine, How::Ask, true), Stopped::Done);
            assert_eq!(pc.now(), Duration::from_millis(20_500), "{before:?}");
        }
    }

    #[test]
    fn an_idle_engine_is_asked_until_its_programs_are_gone() {
        // The engine ends after 40 s, its watcher with it. The app ends with it.
        let pc = runs(ENGINE_AND_APP).until(secs(40), Running::default());
        let engine = Scripted::new([Answer::Done, Answer::Nobody]);
        assert_eq!(stop(&pc, &engine, How::Ask, true), Stopped::Done);
        assert_eq!(engine.asked()[0], json!({"force": false, "reason": "update"}));
        assert!(pc.now() >= secs(40) && !pc.app_was_told());
    }

    /// TS-R21: a removal gives no reason. The limits are for an engine that is there: only a wait has none.
    #[test]
    fn each_way_has_its_own_question() {
        for (how, update, question, most) in [
            (How::Ask, true, json!({"force": false, "reason": "update"}), Some(secs(30))),
            (How::Ask, false, json!({"force": false}), Some(secs(30))),
            (How::Wait, true, json!({"force": false, "wait": true, "reason": "update"}), None),
            (How::Wait, false, json!({"force": false, "wait": true}), None),
            (How::Force, true, json!({"force": true, "reason": "update"}), Some(secs(180))),
            (How::Force, false, json!({"force": true}), Some(secs(180))),
        ] {
            let pc = runs(ENGINE).until(Duration::from_millis(1), Running::default());
            let engine = Scripted::new([Answer::Done]);
            assert_eq!(stop(&pc, &engine, how, update), Stopped::Done);
            assert_eq!(engine.asked.take(), [(question, most)], "{how:?} {update}");
        }
    }

    #[test]
    fn a_disc_in_work_is_busy_and_nothing_changed() {
        let engine = Scripted::new([Answer::Refused("a step runs".into())]);
        let pc = runs(ENGINE_AND_APP);
        assert_eq!(stop(&pc, &engine, How::Ask, true), Stopped::Busy);
        assert_eq!(engine.asked().len(), 1);
        assert!(!pc.app_was_told());
    }

    /// Such as an engine from before, which does not know `wait`.
    #[test]
    fn who_did_not_ask_for_an_idle_engine_hears_why_it_refuses() {
        for how in [How::Wait, How::Force] {
            let engine = Scripted::new([Answer::Refused("a step runs".into())]);
            assert_eq!(stop(&runs(ENGINE), &engine, how, true), failed("a step runs"));
            assert_eq!(engine.asked().len(), 1);
        }
    }

    /// TS-R20: the watcher starts an engine again that crashed while it stopped.
    #[test]
    fn an_engine_that_runs_after_its_ok_is_asked_again() {
        let pc = runs(ENGINE).until(secs(10), Running::default());
        let engine = Scripted::new([Answer::Done, Answer::Nobody, Answer::Nobody, Answer::Done]);
        assert_eq!(stop(&pc, &engine, How::Wait, true), Stopped::Done);
        assert_eq!(engine.asked().len(), 20, "at each look");
        // The new one may already have a disc in work.
        let engine = Scripted::new([Answer::Done, Answer::Nobody, Answer::Refused("a step runs".into())]);
        assert_eq!(stop(&runs(ENGINE), &engine, How::Ask, true), Stopped::Busy);
    }

    /// Review Focus 2.
    #[test]
    fn an_engine_that_is_still_starting_is_waited_for() {
        let pc = runs(ENGINE).until(secs(150), Running::default());
        let mut answers = vec![Answer::Nobody; 240]; // 2 minutes, twice a second
        answers.push(Answer::Done);
        assert_eq!(stop(&pc, &Scripted::new(answers), How::Ask, true), Stopped::Done);
    }

    #[test]
    fn an_engine_that_never_answers_is_a_failure_after_three_minutes() {
        let pc = runs(ENGINE);
        let said = failed("lazymkv runs but does not answer. Restart the PC, then run this again.");
        assert_eq!(stop(&pc, &Scripted::new([Answer::Nobody]), How::Force, false), said);
        assert!(pc.now() >= secs(180) && pc.now() < secs(182));
    }

    #[test]
    fn the_three_minutes_begin_anew_after_an_answer() {
        let pc = runs(ENGINE).until(secs(320), Running::default());
        let mut answers = vec![Answer::Nobody; 340]; // 170 s
        answers.extend([Answer::Done, Answer::Nobody]);
        assert_eq!(stop(&pc, &Scripted::new(answers), How::Ask, true), Stopped::Done);
    }

    #[test]
    fn an_engine_that_comes_later_has_its_own_three_minutes() {
        let pc = runs(ENGINE_AND_APP).until(secs(170), APP).until(secs(175), ENGINE);
        let pc = pc.until(secs(300), Running::default());
        assert_eq!(stop(&pc, &Scripted::new([Answer::Nobody]), How::Ask, true), Stopped::Done);
    }

    /// The engine crashes while it waits for the end of a step, and the watcher starts it again.
    #[test]
    fn an_hour_of_waiting_is_no_silence() {
        let hour = || (secs(3600), Answer::BrokeOff);
        let pc = runs(ENGINE).until(secs(3610), Running::default());
        let engine = slow(&pc, [hour(), (Duration::ZERO, Answer::Done)]);
        assert_eq!(stop(&pc, &engine, How::Wait, true), Stopped::Done);
        assert_eq!(engine.answers.borrow().len(), 1, "the new engine is asked too");
        // It has its three minutes from there on, also when the first one was slow to answer.
        for before in [0, 100] {
            let pc = runs(ENGINE);
            let silence = vec![(Duration::ZERO, Answer::Nobody); before];
            let engine = slow(&pc, silence.into_iter().chain([hour(), (Duration::ZERO, Answer::Nobody)]));
            let said = failed("lazymkv runs but does not answer. Restart the PC, then run this again.");
            assert_eq!(stop(&pc, &engine, How::Wait, true), said);
            let waited = pc.now() - Duration::from_millis(500) * before as u32;
            assert!(waited >= secs(3780) && waited < secs(3782), "{waited:?}");
        }
    }

    /// An engine that gave its snapshot was there, however it was asked and however long it took.
    #[test]
    fn the_three_minutes_begin_anew_after_an_answer_that_broke_off() {
        for how in [How::Ask, How::Wait, How::Force] {
            for time in [0, 5] {
                let pc = runs(ENGINE);
                let silence = vec![(Duration::ZERO, Answer::Nobody); 200]; // 100 s
                let broken = [(secs(time), Answer::BrokeOff), (Duration::ZERO, Answer::Nobody)];
                let engine = slow(&pc, silence.into_iter().chain(broken));
                let said = failed("lazymkv runs but does not answer. Restart the PC, then run this again.");
                assert_eq!(stop(&pc, &engine, how, true), said);
                let since = pc.now() - secs(100 + time);
                assert!(since >= secs(180) && since < secs(182), "{how:?} {time}: {since:?}");
            }
        }
    }

    /// The 10 seconds that each question waits for a snapshot do not lengthen the three minutes.
    #[test]
    fn a_question_that_nobody_takes_is_silence() {
        for (how, time) in [(How::Ask, 10), (How::Wait, 10), (How::Force, 10), (How::Ask, 40), (How::Force, 185)] {
            let pc = runs(ENGINE);
            let said = failed("lazymkv runs but does not answer. Restart the PC, then run this again.");
            assert_eq!(stop(&pc, &slow(&pc, [(secs(time), Answer::Nobody)]), how, true), said);
            assert!(pc.now() >= secs(180) && pc.now() < secs(182 + time), "{how:?} {time}: {:?}", pc.now());
        }
    }

    /// The connection of an engine that ends without an `ok` breaks too.
    #[test]
    fn an_engine_that_ended_during_the_question_has_stopped() {
        let pc = runs(ENGINE).until(secs(175), Running::default());
        assert_eq!(stop(&pc, &slow(&pc, [(secs(185), Answer::Nobody)]), How::Force, true), Stopped::Done);
    }

    #[test]
    fn the_app_that_lost_its_engine_is_told_to_end() {
        let pc = runs(APP).ends_when_told();
        assert_eq!(stop(&pc, &Scripted::new([]), How::Ask, true), Stopped::Done);
        assert!(pc.app_was_told());
        let stays = failed("lazymkv's icon is still beside the clock. End lazymkv there, then run this again.");
        let pc = runs(APP);
        assert_eq!(stop(&pc, &Scripted::new([]), How::Ask, true), stays);
        assert!(pc.now() >= secs(15) && pc.now() < secs(16));
        // No event: only a box of lazymkv.exe is open, or another program has the name.
        let box_open = failed("A window of lazymkv is still open. Close it, then run this again.");
        let pc = runs(APP).without_event();
        assert_eq!(stop(&pc, &Scripted::new([]), How::Ask, true), box_open);
        assert!(pc.now() >= secs(15) && pc.now() < secs(16));
    }

    /// When one copy of the app hands over to another, the event is away for a moment.
    #[test]
    fn the_app_is_told_at_each_look() {
        for before in [Ok(false), Err("not now".to_string())] {
            let close = vec![(Duration::ZERO, before), (secs(5), Ok(true))];
            let pc = FakePc { close, ..runs(APP).ends_when_told() };
            assert_eq!(stop(&pc, &Scripted::new([]), How::Ask, true), Stopped::Done);
            assert!(pc.now() < secs(7));
        }
        // An app that ended leaves the box of another start.
        let pc = FakePc { close: vec![(Duration::ZERO, Ok(true)), (secs(5), Ok(false))], ..runs(APP) };
        let box_open = failed("A window of lazymkv is still open. Close it, then run this again.");
        assert_eq!(stop(&pc, &Scripted::new([]), How::Ask, true), box_open);
    }

    #[test]
    fn an_app_that_can_not_be_told_is_named_with_the_reason() {
        let pc = FakePc { close: vec![(Duration::ZERO, Err("access denied".into()))], ..runs(APP) };
        let said = failed("lazymkv could not be told to end: access denied");
        assert_eq!(stop(&pc, &Scripted::new([]), How::Ask, true), said);
        assert!(pc.now() >= secs(15) && pc.now() < secs(16));
    }

    /// The app has its own time, after the engine's end, each time anew.
    #[test]
    fn the_apps_time_begins_when_no_engine_runs_any_more() {
        let done = || Scripted::new([Answer::Done, Answer::Nobody]);
        let pc = runs(ENGINE_AND_APP).until(secs(40), APP).until(secs(50), Running::default());
        assert_eq!(stop(&pc, &done(), How::Ask, true), Stopped::Done);
        // The watcher starts the engine again in between.
        let pc = runs(APP).until(secs(10), ENGINE_AND_APP).until(secs(20), APP).until(secs(30), Running::default());
        assert_eq!(stop(&pc, &done(), How::Ask, true), Stopped::Done);
    }

    #[test]
    fn programs_that_windows_does_not_name_are_a_failure() {
        let pc = FakePc { no_list: Some("no list".into()), ..runs(ENGINE) };
        let said = failed("Windows did not say which programs run: no list");
        assert_eq!(stop(&pc, &Scripted::new([]), How::Force, true), said);
    }
}
