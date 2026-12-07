//! Failures on stand-ins: a share that does not answer (design part 9.3; T35-R16, T35-R17), and a drive that
//! struggles, a rip or a scan that falls silent (design part 9.3, spec 10.4; T35-R5 to T35-R9, T35-R12).

mod common;

use std::fs;
use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;

use common::{Client, WAIT};
use lazymkv_core::ipc::Reply;
use lazymkv_core::job::{Event, Failure, FailureClass, NotifyEvent, OutputCause, State};
use lazymkv_core::plan::Mode;
use lazymkv_engine::testkit::{ci_factor, Harness};
use lazymkv_platform::Reach;
use lazymkv_tools::Limits;
use serde_json::{json, Value};

/// The share limit these tests give the engine: short, so no test meets the real 30 s.
const SHARE_LIMIT: Duration = Duration::from_millis(300);

fn harness() -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], json!({}))
}

fn run_to(h: &Harness, state: &str) -> String {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait(state, |h| h.transitions(&id).iter().any(|line| line.new.as_str() == state));
    id
}

fn root(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

/// T35-R16: a staging share whose `reach` never returns counts as unreachable after the limit, so the job waits in
/// AwaitingShare with sentence 17 as the reason.
#[test]
fn a_reach_that_never_returns_waits_in_awaiting_share_after_the_limit() {
    let h = harness();
    h.set_share_limit(SHARE_LIMIT);
    h.restart();
    let staging = root(h.staging());
    let _gate = h.shares().stall(&staging);
    let id = run_to(&h, "AwaitingShare");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
    let why = format!("{staging} is unreachable: {staging} did not answer within 0.3 s");
    assert_eq!(record.message.as_deref(), Some(why.as_str()));
}

/// Review Focus 2: the engine stops while a share call has not returned; the call's thread does not hold it.
#[test]
fn the_engine_stops_while_a_share_call_never_returns() {
    let h = harness();
    h.set_share_limit(SHARE_LIMIT);
    h.restart();
    let staging = root(h.staging());
    let gate = h.shares().stall(&staging);
    run_to(&h, "AwaitingShare");
    assert!(gate.wait_for_caller(Duration::from_secs(5) * ci_factor()), "no share call is waiting");
    drop(h);
    // The gate is still closed: the call never returned while the engine stopped.
    assert!(gate.wait_for_caller(Duration::ZERO));
    drop(gate);
}

/// The title key of the base scenario's one title.
const KEY: &str = "t00-00800";

/// The rip's stall limit in these tests: meeting it early only marks the drive (T35-E5).
const STALL: Duration = Duration::from_millis(100);

/// Sentence 6, a rip that printed no line for `exit_wait_min`.
const RIP_SILENT: &str = "makemkvcon printed no line for exit_wait_min and was killed: process did not exit";

/// Sentence 8, a rip without progress whose staging share does not answer.
const RIP_SHARE_LOST: &str =
    "makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the rip was ended";

/// Sentence 9, a scan that printed no line for `stall_timeout_s`.
const SCAN_SILENT: &str = "the scan printed no line for stall_timeout_s and was killed";

/// Sentence 20 of the base scenario's title.
fn no_progress_line() -> String {
    format!("{KEY}: the drive is struggling: no progress for stall_timeout_s")
}

/// The floor of a limit a healthy run must stay under in a whole-job test (T35-E5).
fn floor() -> Duration {
    Duration::from_secs(2) * ci_factor()
}

/// The harness's own limits with `change` made.
fn limits(change: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits {
        header: Duration::from_secs(10),
        scan: Duration::from_secs(10),
        exit_wait: Duration::from_secs(10),
        after_kill: Duration::from_millis(50),
        stall: Duration::from_secs(10),
        no_line: Duration::from_secs(10),
        read_error_rate: 20,
    };
    change(&mut limits);
    limits
}

/// A harness over the base scenario and `variant`, started again with `limits`, and a client that has read its
/// snapshot. No disc is in yet.
fn watched(variant: &str, limits: Limits) -> (Harness, Client) {
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct", variant], json!({}));
    h.set_limits(limits);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    (h, c)
}

/// Inserts the base scenario's disc.
fn insert(h: &Harness) {
    h.insert("tok0", "movie-direct");
    h.deliver();
}

/// The `job_update` payloads `c` reads until one whose state is `state`, that one included.
fn updates_until(c: &mut Client, state: &str) -> Vec<Value> {
    let mut seen = Vec::new();
    loop {
        let envelope = c.push();
        if envelope.kind != "job_update" {
            continue;
        }
        let done = envelope.payload["state"]["state"] == json!(state);
        seen.push(envelope.payload);
        if done {
            return seen;
        }
    }
}

fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

fn id_of(update: &Value) -> String {
    update["id"].as_str().unwrap().to_string()
}

/// Spec 10.4, T35-R12: a rip whose progress stands still while the staging share answers marks its drive. A
/// `job_update` in Ripping shows the mark, a later one clears it, the rip goes on to Filed, job.log holds sentence 20
/// once and no notification names the mark.
#[test]
fn a_stalled_rip_with_the_share_healthy_shows_struggling_and_is_filed() {
    let (h, mut c) = watched("movie-direct-rip-stall", limits(|limits| limits.stall = STALL));
    insert(&h);
    let updates = updates_until(&mut c, "Filed");
    let marked = updates.iter().position(|update| update["struggling"] == json!(true));
    let marked = marked.expect("no update marks the drive");
    assert_eq!(updates[marked]["state"]["state"], json!("Ripping"), "{updates:?}");
    assert!(updates[marked + 1..].iter().any(|update| update["struggling"] == json!(false)), "{updates:?}");
    assert_eq!(updates.last().unwrap()["struggling"], json!(false));
    let id = id_of(&updates[0]);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(job_log(&h, &id).matches(&no_progress_line()).count(), 1, "{}", job_log(&h, &id));
    let notifications = h.notifications();
    assert!(!notifications.is_empty());
    assert!(notifications.iter().all(|n| !n.message.contains("struggling")), "{notifications:?}");
}

/// T35-R6: a rip without progress whose staging share stops answering when the rip starts is ended, and the job waits
/// in AwaitingShare to return to Ripping with sentence 8.
#[test]
fn a_stalled_rip_with_the_share_lost_waits_in_awaiting_share() {
    let (h, mut c) = watched("movie-direct-rip-stall", limits(|limits| limits.stall = STALL));
    let staging = h.staging().to_str().unwrap().to_string();
    // The rip's spawn waits until the test has made the staging root unreachable.
    let (started, rip_started) = channel::<()>();
    let (lost, share_lost) = channel::<()>();
    let (started, share_lost) = (Mutex::new(started), Mutex::new(share_lost));
    h.on_spawn(&["mkv", "disc:0", KEY], move || {
        let _ = started.lock().unwrap().send(());
        let _ = share_lost.lock().unwrap().recv_timeout(WAIT * ci_factor());
    });
    insert(&h);
    rip_started.recv_timeout(WAIT * ci_factor()).expect("the rip never started");
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    lost.send(()).unwrap();
    let updates = updates_until(&mut c, "AwaitingShare");
    let id = id_of(&updates[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    assert_eq!(record.message.as_deref(), Some(RIP_SHARE_LOST));
    assert!(!job_log(&h, &id).contains("the drive is struggling"), "{}", job_log(&h, &id));
}

/// T35-R8, spec 10.4: more read errors in a minute than `read_error_rate` mark the drive, and the failed title fails
/// the job as MediaReadError from Ripping with sentence 21 in job.log and the `failed` notification's advice.
#[test]
fn read_errors_with_a_failed_title_fail_the_job_as_media_read_error() {
    let (h, mut c) = watched("movie-direct-read-errors", limits(|_| {}));
    insert(&h);
    let updates = updates_until(&mut c, "Failed");
    let id = id_of(&updates[0]);
    h.settle();
    let failed = State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Ripping) };
    assert_eq!(h.record(&id).state, failed);
    let line = format!("{KEY}: the drive is struggling: more than 20 read errors in a minute");
    assert_eq!(job_log(&h, &id).matches(&line).count(), 1, "{}", job_log(&h, &id));
    let failed = h.notifications().pop().unwrap();
    assert_eq!(failed.event, NotifyEvent::Failed { class: FailureClass::MediaReadError });
    assert!(failed.message.ends_with("; try the other drive"), "{}", failed.message);
}

/// T35-R7: a rip that prints no line for `exit_wait_min` before its final message is killed and, with the staging
/// share healthy, fails the job as MediaReadError with sentence 6; the disc is not ejected.
#[test]
fn a_silent_rip_is_killed_and_fails_as_media_read_error_with_no_eject() {
    let (h, mut c) = watched("movie-direct-hang", limits(|limits| limits.exit_wait = floor()));
    insert(&h);
    let updates = updates_until(&mut c, "Failed");
    let id = id_of(&updates[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Ripping) });
    assert_eq!(record.message.as_deref(), Some(RIP_SILENT));
    assert!(h.ejector().calls().is_empty(), "{:?}", h.ejector().calls());
}

/// Spec 10.2: a rip that reports a write error fails as Output with WriteError, and the job waits in AwaitingShare.
#[test]
fn a_write_error_waits_in_awaiting_share() {
    let (h, mut c) = watched("movie-direct-write-error", limits(|_| {}));
    insert(&h);
    let updates = updates_until(&mut c, "AwaitingShare");
    let id = id_of(&updates[0]);
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    let write_error = Failure { class: FailureClass::Output, output: Some(OutputCause::WriteError) };
    let failed = h.transitions(&id).into_iter().filter_map(|line| line.event).last();
    assert_eq!(failed, Some(Event::TitleRipFailed { failure: write_error }));
}

/// T35-R9: a scan that prints no line for `stall_timeout_s` is killed and takes the scan's one retry after a fresh
/// drive listing; job.log holds the retry line with sentence 9, and the job goes on to Filed.
#[test]
fn a_silent_scan_is_retried_once_and_the_job_goes_on() {
    // The scan's own limit is well past `no_line`, so only the silence rule ends the hanging scan.
    let (h, mut c) = watched("movie-direct-scan-hang", limits(|limits| {
        limits.no_line = floor();
        limits.scan = floor() * 5;
    }));
    insert(&h);
    let updates = updates_until(&mut c, "Filed");
    let id = id_of(&updates[0]);
    h.settle();
    let retry = format!("scan.txt: {SCAN_SILENT}; the drives are listed and the disc scanned once more");
    assert_eq!(job_log(&h, &id).matches(&retry).count(), 1, "{}", job_log(&h, &id));
}

/// T35-R12: the mark of a struggling drive goes when its step is cancelled; the next `job_update` shows it cleared.
#[test]
fn the_mark_is_cleared_when_the_rip_is_cancelled() {
    // The hanging rip makes no progress, so the 100 ms stall marks it; its silence ends it only after 10 s.
    let (h, mut c) = watched("movie-direct-hang", limits(|limits| limits.stall = STALL));
    insert(&h);
    let id = loop {
        let envelope = c.push();
        if envelope.kind == "job_update" && envelope.payload["struggling"] == json!(true) {
            assert_eq!(envelope.payload["state"]["state"], json!("Ripping"));
            break id_of(&envelope.payload);
        }
    };
    let sent = c.send("cancel", json!({"job": id}));
    let next = loop {
        match c.read() {
            Reply::Push(envelope) if envelope.kind == "job_update" => break envelope.payload,
            Reply::Push(_) => {}
            Reply::Ok { id: Some(n), .. } if n == sent => {}
            other => panic!("unexpected {other:?}"),
        }
    };
    assert_eq!(next["struggling"], json!(false), "{next}");
}
