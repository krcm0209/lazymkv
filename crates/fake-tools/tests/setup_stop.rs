//! `lazymkvctl setup stop` (the installer's design, part 5.5) against a whole engine with scripted steps, over the
//! in-memory transport: what the disc in work goes through when Setup asks, waits, and goes away.

mod common;

use std::fs;
use std::rc::Rc;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use common::Client;
use lazymkv_core::decision::Disposition;
use lazymkv_core::job::Event;
use lazymkv_core::plan::Mode;
use lazymkv_core::testsupport::Scratch;
use lazymkv_ctl::setup::SetupNeeds;
use lazymkv_ctl::{run_with, Env, Parts};
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::{ci_factor, Harness, StepScript};
use lazymkv_engine::StepResult;
use lazymkv_platform::fakes::FakePc;
use lazymkv_platform::setup::Running;
use lazymkv_tools::CancelToken;
use serde_json::json;

const DISC: &str = "movie-direct";

/// The lines of engine.log that say when a wait begins and when it is taken back (WR-R21).
const WAITS: &str = "a stop waits for the running steps of ";
const TAKEN_BACK: &str = "the stop was taken back: nobody waits for it any more";

/// How often something is looked at that a test waits for.
const LOOK: Duration = Duration::from_millis(10);

/// An engine whose job is in its scan, the ID of the job, and what holds the scan: it ends when that is dropped, as it
/// also is when the test fails.
fn in_a_scan() -> (Rc<Harness>, String, Sender<()>) {
    let (hold, held) = channel::<()>();
    let scan = move |cancel: &CancelToken, _: &(dyn Fn(Option<&str>, f64) + Sync)| {
        while !cancel.is_cancelled() && held.recv_timeout(LOOK) == Err(RecvTimeoutError::Timeout) {}
        StepResult { event: Some(Event::ScanDone), message: None }
    };
    let result = |event| StepResult { event, message: None };
    let step = |event| StepScript::Result(result(Some(event)));
    let decided = Event::DecisionDone { disposition: Disposition::AutoFile, reasons: vec![], has_path: true };
    let script = vec![
        ("RunScan", StepScript::Does(Box::new(scan))),
        ("Plan", step(Event::PlanDone { mode: Mode::Direct })), ("CheckSpace", step(Event::SpaceOk)),
        ("RipTitle", step(Event::TitleRipped)), ("VerifyFile", step(Event::TitleVerified { last: true })),
        ("Eject", step(Event::Ejected)), ("Probe", step(Event::ProbeDone)),
        ("ExtractSubtitleEvidence", StepScript::Result(result(None))),
        ("MakeMenuMap", StepScript::Result(result(None))), ("Decide", step(decided)),
        ("CheckSpace", step(Event::SpaceOk)), ("Remux", step(Event::RemuxDone)),
        ("VerifyFile", step(Event::FileVerified)), ("File", step(Event::FileDone)),
    ];
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let h = Harness::new_scripted(script, settings);
    h.insert("tok0", DISC);
    h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
    let id = h.job_ids().remove(0);
    (Rc::new(h), id, hold)
}

/// Ends the scan once engine.log says that a stop waits for it, on a thread of its own, since `setup_stop` returns only
/// after that. After a minute it ends without the line, so that a test that fails ends too.
fn end_once_a_stop_waits(h: &Harness, hold: Sender<()>) {
    let log = h.data().join("engine.log");
    thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(60) * ci_factor();
        while Instant::now() < until && !fs::read_to_string(&log).unwrap_or_default().contains(WAITS) {
            thread::sleep(LOOK);
        }
        drop(hold);
    });
}

/// `lazymkvctl setup stop` with `words`, on a PC on which only this engine runs: the exit code, standard output and
/// standard error.
fn setup_stop(h: &Rc<Harness>, words: &[&str]) -> (i32, String, String) {
    let engine = Rc::clone(h);
    let pc = FakePc::real_time(move || Running { engine: !engine.wait_for_exit(Duration::ZERO), app: false });
    let scratch = Scratch::new("ctl-setup-stop");
    let ctx = Ctx::for_test(&scratch.0);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut input: &[u8] = b"";
    let argv: Vec<String> = [&["setup", "stop"], words].concat().iter().map(|word| word.to_string()).collect();
    let env = Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false };
    let setup = Some(SetupNeeds { pc: &pc, connector: Arc::new(h.client()) });
    let code = run_with(&argv, env, Parts { setup, ..Parts::default() });
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

fn wait_filed(h: &Harness, id: &str) {
    h.wait("the job is filed", |h| h.state_of(id) == "Filed");
    let scans = h.steps().calls().iter().filter(|call| *call == "RunScan").count();
    assert_eq!(scans, 1, "nothing is done twice: {:?}", h.steps().calls());
}

#[test]
fn a_disc_in_work_is_told_and_goes_on() {
    let (h, id, hold) = in_a_scan();
    let busy = "lazymkv is working on a disc. It can finish the step it is at, and the update follows by itself. That \
                can take an hour or more. Nothing is lost.\n";
    assert_eq!(setup_stop(&h, &[]), (3, busy.to_string(), String::new()));
    drop(hold);
    wait_filed(&h, &id);
    assert!(!h.wait_for_exit(Duration::ZERO), "the engine still runs");
    assert!(!h.engine_log().contains(WAITS), "{}", h.engine_log());
}

#[test]
fn a_waiting_stop_ends_with_the_step_and_the_job_goes_on_later() {
    let (h, id, hold) = in_a_scan();
    end_once_a_stop_waits(&h, hold);
    assert_eq!(setup_stop(&h, &["--wait"]), (0, "lazymkv has stopped.\n".to_string(), String::new()));
    assert!(h.engine_log().contains(WAITS), "{}", h.engine_log());
    assert!(h.wait_for_exit(Duration::ZERO));
    assert_eq!(h.steps().calls(), ["RunScan"], "no step after it");
    assert_eq!(h.state_of(&id), "Scanned", "and its result is kept");
    assert!(!h.engine_log().contains(TAKEN_BACK), "{}", h.engine_log());
    h.restart();
    wait_filed(&h, &id);
}

/// TS-R22: what the engine sees when Setup ends, and `setup stop --wait` with it. That end is an `exit`, which no test
/// can call, so the same request goes over a connection of the test's own.
#[test]
fn a_waiting_stop_that_ends_leaves_the_engine_running() {
    let (h, id, hold) = in_a_scan();
    let mut client = Client::open(&h);
    client.send("shutdown", json!({"force": false, "wait": true, "reason": "update"}));
    h.wait("the wait began", |h| h.engine_log().contains(WAITS));
    drop(client);
    h.wait("the stop was taken back", |h| h.engine_log().contains(TAKEN_BACK));
    drop(hold);
    wait_filed(&h, &id);
    assert!(!h.wait_for_exit(Duration::ZERO), "the engine still runs");
}
