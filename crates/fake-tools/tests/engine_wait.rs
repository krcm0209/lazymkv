//! A `shutdown` with `wait` over the in-memory transport and scripted steps (the installer's design, part 5.5; WR-R12
//! to WR-R17): it lets the running steps end, starts none after them, and is taken back when nobody waits any more. And
//! the answers that wait for their turn when the engine stops (WR-R18, WR-R19).

mod common;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use common::{
    answer_number, change_answer, hold_without_watchdogs, rips, wait_filed, wait_taken, Client, ProbeHold, FINAL, WAIT,
};
use lazymkv_core::decision::Disposition;
use lazymkv_core::ipc::{Reply, CANCELLED};
use lazymkv_core::job::{Event, Failure, FailureClass, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::plan::Mode;
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review::ReviewReason;
use lazymkv_engine::testkit::{ci_factor, Harness, StepScript};
use lazymkv_engine::StepResult;
use lazymkv_platform::{Host, IpcConnector};
use serde_json::{json, Value};

const DISC_A: &str = "movie-direct";
const DISC_B: &str = "disc-b";
const DISC_C: &str = "disc-c";

/// The lines of engine.log that say when a wait begins and when it is taken back (WR-R21).
const WAITS: &str = "a stop waits for the running steps of ";
const TAKEN_BACK: &str = "the stop was taken back: nobody waits for it any more";

type Script = Vec<(&'static str, StepScript)>;

fn settings() -> Value { json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1}) }

fn step(event: Event) -> StepScript { StepScript::Result(StepResult { event: Some(event), message: None }) }
fn none() -> StepScript { StepScript::Result(StepResult { event: None, message: None }) }

/// How long a slow step runs, far longer than what a test does meanwhile.
fn slow_time() -> Duration { Duration::from_secs(2) * ci_factor() }

/// A step that ends with `event` after `slow_time`, cancelled or not.
fn slow(event: Event) -> StepScript {
    StepScript::After(slow_time(), StepResult { event: Some(event), message: None })
}

/// The main line to Filed, in the order its actions run.
fn main_line() -> Script {
    vec![
        ("RunScan", step(Event::ScanDone)), ("Plan", step(Event::PlanDone { mode: Mode::Direct })),
        ("CheckSpace", step(Event::SpaceOk)), ("RipTitle", step(Event::TitleRipped)),
        ("VerifyFile", step(Event::TitleVerified { last: true })), ("Eject", step(Event::Ejected)),
        ("Probe", step(Event::ProbeDone)), ("ExtractSubtitleEvidence", none()),
        ("MakeMenuMap", none()),
        ("Decide", step(Event::DecisionDone { disposition: Disposition::AutoFile, reasons: vec![], has_path: true })),
        ("CheckSpace", step(Event::SpaceOk)), ("Remux", step(Event::RemuxDone)),
        ("VerifyFile", step(Event::FileVerified)), ("File", step(Event::FileDone)),
    ]
}

/// The main line with the `nth` (from 0) entry of `tag` made slow.
fn slow_at(tag: &str, nth: usize) -> Script {
    let mut script = main_line();
    let found = script.iter_mut().filter(|(entry, _)| *entry == tag).nth(nth);
    let (_, entry) = found.unwrap_or_else(|| panic!("no {tag} #{nth} in the main line"));
    let StepScript::Result(StepResult { event: Some(event), .. }) = &*entry else { panic!("{tag} gives no event") };
    let event = event.clone();
    *entry = slow(event);
    script
}

/// The main line with `tag`, which is in it once, played as `with`.
fn main_line_with(tag: &str, with: StepScript) -> Script {
    let mut script = main_line();
    let at = script.iter().position(|(entry, _)| *entry == tag).unwrap_or_else(|| panic!("no {tag} in the main line"));
    script[at].1 = with;
    script
}

/// Disc A's main line up to a `Remux` that ends only when it is cancelled, then `more`, which is for disc B.
fn a_remuxes_and(more: Script) -> Script {
    let mut script = main_line_with("Remux", StepScript::Hang);
    script.extend(more);
    script
}

fn scripted(script: Script) -> Harness {
    Harness::new_scripted(script, settings())
}

fn count(h: &Harness, tag: &str) -> usize {
    h.steps().calls().iter().filter(|call| call.as_str() == tag).count()
}

fn wait_for_call(h: &Harness, tag: &str, times: usize) {
    let (start, wait) = (Instant::now(), WAIT * ci_factor());
    while count(h, tag) < times {
        assert!(start.elapsed() < wait, "{tag} was not called {times} times within {wait:?}: {:?}", h.steps().calls());
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The first job of `disc`.
fn id_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Puts disc A in and waits until its `Remux` runs, so the token of the disc phase is free; then disc B, and waits
/// until its `RunScan` runs: the IDs of both jobs.
fn a_remuxes_while_b_scans(h: &Harness) -> (String, String) {
    h.insert("tok0", DISC_A);
    wait_for_call(h, "Remux", 1);
    h.insert("tok1", DISC_B);
    wait_for_call(h, "RunScan", 2);
    (id_of(h, DISC_A), id_of(h, DISC_B))
}

/// A client whose snapshot is read.
fn client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// Asks for a stop that waits, for `reason`: the client that asked, and the number of its request.
fn ask_for(h: &Harness, reason: &str) -> (Client, u64) {
    let mut c = Client::open(h);
    let id = c.send("shutdown", json!({"force": false, "wait": true, "reason": reason}));
    (c, id)
}

/// `ask_for` an update.
fn ask(h: &Harness) -> (Client, u64) {
    ask_for(h, "update")
}

/// `ask`, once the wait has begun.
fn waiting(h: &Harness) -> (Client, u64) {
    let asked = ask(h);
    h.wait("the wait began", |h| h.engine_log().contains(WAITS));
    asked
}

/// The engine answers one message after the other, so the ones before this answer are dealt with once it is here.
fn all_dealt_with(c: &mut Client) {
    c.ok("history", json!({}));
}

/// Reads to the end of `c`'s connection: an `ok` came for the request `id`, and the last line is `stopping` for
/// `reason`.
fn stopped_for(c: Client, id: u64, reason: &str) {
    let wait = WAIT * ci_factor();
    let deadline = Instant::now() + wait;
    let mut lines: Vec<Value> = Vec::new();
    loop {
        match c.lines.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => {
                let line: Value = serde_json::from_str(&line).unwrap();
                assert!(line["id"] != json!(id) || line["type"] == json!("ok"), "{line}");
                lines.push(line);
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => panic!("the connection did not end within {wait:?}: {lines:?}"),
        }
    }
    assert_eq!(lines.iter().filter(|line| line["id"] == json!(id)).count(), 1, "one answer: {lines:?}");
    let last = lines.last().unwrap();
    assert_eq!((&last["type"], &last["payload"]), (&json!("stopping"), &json!({"reason": reason})), "{lines:?}");
}

/// `stopped_for` an update.
fn stopped(c: Client, id: u64) {
    stopped_for(c, id, "update");
}

#[test]
fn a_waiting_stop_lets_the_step_end_and_the_next_engine_goes_on() {
    let h = scripted(slow_at("RunScan", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (c, id) = ask(&h);
    // Everything else is as ever.
    let mut other = Client::open(&h);
    let job = other.snapshot()["jobs"][0]["id"].as_str().unwrap().to_string();
    other.ok("history", json!({}));
    let refused = other.err("shutdown", json!({"force": false}));
    let ways = "stop --wait stops after it, stop --force cancels it";
    assert_eq!(refused, format!("a step is running for {job}; {ways} (design part 3.8)"));
    stopped(c, id);
    assert_eq!(h.steps().calls(), ["RunScan"], "no step after it");
    assert_eq!(h.state_of(&job), "Scanned", "and its result is kept");
    assert!(h.engine_log().contains(&format!("{WAITS}{job}")), "{}", h.engine_log());
    h.restart();
    h.wait("the job is filed", |h| h.state_of(&job) == "Filed");
    assert_eq!(count(&h, "RunScan"), 1);
}

/// WR-R12: a restart throws a title away that was not checked, so the check still belongs to the step, and so does the
/// eject after the last title.
#[test]
fn what_was_just_made_is_checked_before_the_stop() {
    for (tag, last, state) in [("RipTitle", "Eject", "Ejected"), ("Remux", "VerifyFile", "Verified")] {
        let h = scripted(slow_at(tag, 0));
        h.insert("tok0", DISC_A);
        wait_for_call(&h, tag, 1);
        let (c, id) = ask(&h);
        stopped(c, id);
        assert_eq!(h.steps().calls().last().map(String::as_str), Some(last), "{tag}");
        assert_eq!(h.state_of(&h.job_ids()[0]), state, "{tag}");
        h.restart();
        h.wait("the job is filed", |h| h.state_of(&h.job_ids()[0]) == "Filed");
        let calls = h.steps().calls();
        assert_eq!(calls.iter().filter(|call| *call == tag).count(), 1, "{tag}: {calls:?}");
        assert_eq!(calls.iter().filter(|call| *call == "VerifyFile").count(), 2, "{tag}: {calls:?}");
    }
}

#[test]
fn with_no_step_running_it_stops_at_once() {
    let h = scripted(vec![]);
    let (c, id) = ask(&h);
    stopped(c, id);
    assert!(!h.engine_log().contains(WAITS), "{}", h.engine_log());
}

#[test]
fn a_stop_whose_asker_went_away_is_taken_back() {
    let h = scripted(slow_at("RunScan", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (c, _) = waiting(&h);
    drop(c);
    h.wait("the job is filed", |h| h.job_ids().first().is_some_and(|id| h.state_of(id) == "Filed"));
    assert!(h.engine_log().contains(TAKEN_BACK), "{}", h.engine_log());
}

/// WR-R17: the engine closes a client that takes no lines, and hears no end of its connection, since the client still
/// holds it. The one here never reads, so the first line to it fails.
#[test]
fn an_asker_the_engine_closed_keeps_no_stop() {
    let h = scripted(slow_at("RunScan", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let stream = h.client().connect().unwrap_or_else(|_| panic!("the engine accepts the client"));
    drop(stream.reader);
    let mut writer = stream.writer;
    let ask = json!({"v": 1, "type": "shutdown", "id": 1, "payload": {"force": false, "wait": true}});
    writer.write_all(format!("{ask}\n").as_bytes()).unwrap();
    h.wait("the wait began", |h| h.engine_log().contains(WAITS));
    h.wait("the job is filed", |h| h.state_of(&id_of(h, DISC_A)) == "Filed");
    assert!(h.engine_log().contains(TAKEN_BACK), "{}", h.engine_log());
    drop(writer);
}

/// A's `Remux` ends only when it is cancelled, so what runs after the asker has gone runs beside it.
#[test]
fn one_that_came_to_its_end_goes_on_too() {
    let h = scripted(a_remuxes_and(vec![("RunScan", slow(Event::ScanDone)), ("Plan", StepScript::Hang)]));
    let (a, b) = a_remuxes_while_b_scans(&h);
    let mut other = client(&h);
    let (c, _) = waiting(&h);
    h.wait("B's scan is saved", |h| h.state_of(&b) == "Scanned");
    all_dealt_with(&mut other);
    assert_eq!(count(&h, "Plan"), 1, "only A's: {:?}", h.steps().calls());
    drop(c);
    wait_for_call(&h, "Plan", 2);
    all_dealt_with(&mut other);
    assert_eq!(h.state_of(&a), "Remuxing");
    assert_eq!((count(&h, "Remux"), count(&h, "Plan")), (1, 2), "{:?}", h.steps().calls());
}

/// WR-R14: the token of the disc phase is free, since only A's remux runs, and a new disc waits all the same.
#[test]
fn a_disc_put_in_while_it_waits_is_taken_after_the_restart() {
    let mut script = slow_at("Remux", 0);
    script.extend(main_line());
    let h = scripted(script);
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "Remux", 1);
    let mut other = client(&h);
    let (c, id) = waiting(&h);
    put_b_in(&h, &mut other);
    stopped(c, id);
    assert_eq!(h.job_ids(), [id_of(&h, DISC_A)], "no job for B before the stop");
    assert_eq!(count(&h, "RunScan"), 1);
    h.restart();
    let both = [id_of(&h, DISC_A), id_of(&h, DISC_B)];
    h.wait("both are filed", |h| both.iter().all(|id| h.state_of(id) == "Filed"));
    assert_eq!((count(&h, "RunScan"), count(&h, "Remux")), (2, 2), "{:?}", h.steps().calls());
}

#[test]
fn a_disc_put_in_while_it_waits_is_taken_when_the_stop_is_taken_back() {
    let h = scripted(a_remuxes_and(vec![("RunScan", StepScript::Hang)]));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "Remux", 1);
    let mut other = client(&h);
    let (c, _) = waiting(&h);
    put_b_in(&h, &mut other);
    drop(c);
    wait_for_call(&h, "RunScan", 2);
    assert_eq!(h.state_of(&id_of(&h, DISC_B)), "Fingerprinted");
}

/// Puts disc B in while a stop waits, and shows that the engine has seen it and made no job.
fn put_b_in(h: &Harness, other: &mut Client) {
    let b = h.fingerprint(DISC_B);
    h.insert("tok1", DISC_B);
    h.wait("the engine has seen disc B", |h| h.drives_json()["drives"]["tok1"]["fingerprint"] == json!(b));
    all_dealt_with(other);
    assert_eq!(h.job_ids(), [id_of(h, DISC_A)], "no job for B while the stop waits");
}

#[test]
fn two_steps_both_end_before_the_stop() {
    let remuxed = StepResult { event: Some(Event::RemuxDone), message: None };
    let mut script = main_line_with("Remux", StepScript::After(slow_time() * 2, remuxed));
    script.push(("RunScan", slow(Event::ScanDone)));
    let h = scripted(script);
    let (a, b) = a_remuxes_while_b_scans(&h);
    let (c, id) = ask(&h);
    stopped(c, id);
    assert_eq!((h.state_of(&a), h.state_of(&b)), ("Verified".to_string(), "Scanned".to_string()));
    assert_eq!((count(&h, "Plan"), count(&h, "VerifyFile"), count(&h, "File")), (1, 2, 0), "{:?}", h.steps().calls());
    let mut jobs = [a, b];
    jobs.sort();
    assert!(h.engine_log().contains(&format!("{WAITS}{}", jobs.join(", "))), "{}", h.engine_log());
}

#[test]
fn a_held_step_of_a_disc_that_left_is_not_started() {
    let h = scripted(a_remuxes_and(vec![("RunScan", slow(Event::ScanDone)), ("Plan", StepScript::Hang)]));
    let (_, b) = a_remuxes_while_b_scans(&h);
    let mut other = client(&h);
    let (c, _) = waiting(&h);
    h.wait("B's scan is saved", |h| h.state_of(&b) == "Scanned");
    h.remove("tok1");
    let left = |h: &Harness| h.transitions(&b).last().and_then(|line| line.event.clone()) == Some(Event::MediaRemoved);
    h.wait("B waits for its disc", left);
    drop(c);
    h.wait("the stop is taken back", |h| h.engine_log().contains(TAKEN_BACK));
    all_dealt_with(&mut other);
    assert_eq!(count(&h, "Plan"), 1, "only A's: {:?}", h.steps().calls());
    assert!(left(&h), "{:?}", h.transitions(&b));
    h.insert("tok1", DISC_B);
    wait_for_call(&h, "Plan", 2);
}

#[test]
fn a_second_asker_keeps_the_stop() {
    let h = scripted(slow_at("RunScan", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (first, _) = waiting(&h);
    let (mut second, id) = ask_for(&h, "restart");
    // Its `ok` is not among what this reads, or `all_dealt_with` would have met it.
    all_dealt_with(&mut second);
    drop(first);
    stopped_for(second, id, "restart");
    assert_eq!(h.steps().calls(), ["RunScan"]);
    assert!(!h.engine_log().contains(TAKEN_BACK), "{}", h.engine_log());
    assert_eq!(h.engine_log().matches(WAITS).count(), 1, "one wait: {}", h.engine_log());
}

/// WR-R16: the engine stops for the first of them that is still there.
#[test]
fn two_askers_both_hear_why_the_first_one_asked() {
    let h = scripted(slow_at("RunScan", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (first, first_id) = waiting(&h);
    let (second, second_id) = ask_for(&h, "restart");
    stopped_for(first, first_id, "update");
    stopped_for(second, second_id, "update");
}

#[test]
fn a_forced_stop_takes_a_waiting_one_over() {
    let h = scripted(vec![("RunScan", StepScript::Hang)]);
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (c, id) = waiting(&h);
    let mut forced = client(&h);
    // `force` counts where a request has both (WR-R16).
    let forced_id = forced.send("shutdown", json!({"force": true, "wait": true, "reason": "restart"}));
    stopped_for(forced, forced_id, "restart");
    stopped_for(c, id, "restart");
    let job = h.record(&id_of(&h, DISC_A));
    assert_eq!(job.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Fingerprinted) });
    assert_eq!(job.message.as_deref(), Some(CANCELLED));
    assert!(h.ended().0);
}

/// WR-R12: after a first read error the job stays in `Copying` until the disc is out, and a restart in between would
/// copy the bad disc again. The scripted eject leaves the drive as it is, so the test takes the disc out.
#[test]
fn a_bad_disc_comes_out_before_the_stop() {
    let class = FailureClass::MediaReadError;
    let unread = Event::CopyFailed { failure: Failure { class, output: None }, second: false };
    let h = scripted(vec![
        ("RunScan", step(Event::ScanDone)), ("Plan", step(Event::PlanDone { mode: Mode::Copy })),
        ("CheckSpace", step(Event::SpaceOk)), ("CopyDisc", slow(unread)), ("Eject", step(Event::Ejected)),
    ]);
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "CopyDisc", 1);
    let (c, id) = ask(&h);
    stopped(c, id);
    let job = id_of(&h, DISC_A);
    let failed = State::Failed { class, from: Box::new(State::Copying) };
    assert_eq!(h.steps().calls(), ["RunScan", "Plan", "CheckSpace", "CopyDisc", "Eject"]);
    assert_eq!(h.record(&job).state, failed);
    h.remove("tok0");
    h.restart();
    all_dealt_with(&mut client(&h));
    assert_eq!(count(&h, "CopyDisc"), 1);
    assert_eq!(h.record(&job).state, failed);
}

/// WR-R12: no restart deletes the partial file of a film that was not filed.
#[test]
fn a_film_that_is_not_filed_leaves_no_partial_file_behind() {
    let collided = Event::FileCollided { reasons: vec![ReviewReason::PathCollision] };
    let h = scripted(main_line_with("File", slow(collided)));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "File", 1);
    let (c, id) = ask(&h);
    stopped(c, id);
    assert_eq!(h.state_of(&id_of(&h, DISC_A)), "NeedsReview");
    assert_eq!(h.steps().calls().last().map(String::as_str), Some("DeletePartialFile"));
}

/// Disc A's film is checked and its `File` held, while disc B's `RunScan` keeps the stop waiting: the harness, A's job,
/// the client that asked, and another one.
fn a_waits_to_be_filed() -> (Harness, String, Client, Client) {
    let mut script = slow_at("Remux", 0);
    script.push(("RunScan", StepScript::Hang));
    let h = scripted(script);
    let (a, _) = a_remuxes_while_b_scans(&h);
    let mut other = client(&h);
    let (c, _) = waiting(&h);
    h.wait("A's film is checked", |h| h.state_of(&a) == "Verified");
    all_dealt_with(&mut other);
    assert_eq!(count(&h, "File"), 0);
    (h, a, c, other)
}

#[test]
fn rip_again_leaves_a_held_step_alone() {
    let (h, a, c, mut other) = a_waits_to_be_filed();
    other.ok("rip_again", json!({"job": a}));
    assert!(h.record(&a).rip_again);
    drop(c);
    h.wait("A is filed", |h| h.state_of(&a) == "Filed");
    assert_eq!(count(&h, "File"), 1);
}

/// A held step counts as one that runs: a `rip_again` that could not be saved fails no job that has one.
#[test]
fn a_rip_again_that_is_not_saved_leaves_a_held_step_alone() {
    let (h, a, c, mut other) = a_waits_to_be_filed();
    h.refuse_persists(|_, transition| transition.event == Some(Event::RipAgain));
    other.ok("rip_again", json!({"job": a}));
    h.allow_persists();
    assert_eq!(h.state_of(&a), "Verified");
    drop(c);
    h.wait("A is filed", |h| h.state_of(&a) == "Filed");
    assert_eq!(count(&h, "File"), 1);
}

#[test]
fn a_cancel_while_it_waits_is_carried_out() {
    let h = scripted(main_line_with("RipTitle", StepScript::Hang));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RipTitle", 1);
    let job = id_of(&h, DISC_A);
    let mut other = client(&h);
    let (c, id) = waiting(&h);
    assert_eq!(other.ok("cancel", json!({"job": job})), Value::Null);
    stopped(c, id);
    let record = h.record(&job);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) });
    assert_eq!(record.message.as_deref(), Some(CANCELLED));
}

/// WR-R13, WR-R15: a job whose step was cancelled has left its place in the file phase, and its Retry waits for one.
#[test]
fn a_retry_given_while_it_waits_is_taken_when_the_stop_is_taken_back() {
    let h = scripted(a_remuxes_and(vec![("RunScan", StepScript::Hang), ("Remux", StepScript::Hang)]));
    let (a, b) = a_remuxes_while_b_scans(&h);
    let mut other = client(&h);
    let (c, _) = waiting(&h);
    other.ok("cancel", json!({"job": a}));
    other.ok("retry", json!({"job": a}));
    all_dealt_with(&mut other);
    assert_eq!((h.state_of(&a).as_str(), count(&h, "Remux")), ("Failed", 1));
    drop(c);
    wait_for_call(&h, "Remux", 2);
    assert_eq!(h.state_of(&b), "Fingerprinted", "B's scan still runs");
}

/// A step that a pulled disc left behind is none that runs, so the stop follows at once; the engine still waits for its
/// end, and drops its result.
#[test]
fn a_disc_pulled_while_it_waits_ends_the_wait() {
    let rip = slow_time() * 3;
    let ripped = StepResult { event: Some(Event::TitleRipped), message: None };
    let h = scripted(main_line_with("RipTitle", StepScript::After(rip, ripped)));
    // The rip begins later than this, so it ends later than `rip` after it.
    let before = Instant::now();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RipTitle", 1);
    let job = id_of(&h, DISC_A);
    let (c, id) = waiting(&h);
    h.remove("tok0");
    h.deliver();
    stopped(c, id);
    let answered = before.elapsed();
    assert!(answered < rip, "the client waited for the step that the disc left behind: {answered:?}");
    assert!(h.ended().0);
    let last = h.transitions(&job).pop().unwrap();
    assert_eq!((last.event, last.new), (Some(Event::MediaRemoved), State::Ripping));
    assert_eq!(count(&h, "VerifyFile"), 0);
}

/// The film of `DISC_A` over the stand-in tools, and its extras.
const FILM: &str = "t00-00800";
const EXTRAS: [&str; 3] = ["t01-00901", "t02-00902", "t03-00903"];

/// `DISC_A` over the stand-in tools, for a user who keeps extras.
fn keeping_extras() -> Harness {
    let settings = json!({"keep": {"extras": "keep"}});
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct", "movie-extras"], settings)
}

/// The film of `job` is ripped and its disc has left: the job is Ejected, with all extras left out because of that.
fn film_goes_on_alone(h: &Harness, job: &str) {
    let record = h.record(job);
    assert_eq!(record.state, State::Ejected { after_copy: false }, "{:?}", record.message);
    let left_out = record.titles.iter().filter_map(|title| Some((title.key.as_str(), title.left_out.as_deref()?)));
    assert_eq!(left_out.collect::<Vec<_>>(), EXTRAS.map(|key| (key, "the disc was taken out")));
}

/// No job waits for a disc because of an extra, also when a stop waits: the eject that ends the disc's part belongs to
/// the step before it, and the next engine files the film.
#[test]
fn a_disc_pulled_in_an_extra_s_rip_while_it_waits_lets_the_film_go_on() {
    let h = keeping_extras();
    hold_without_watchdogs(&h);
    let needles = ["mkv", "disc:0", EXTRAS[0]];
    change_answer(&h, "makemkvcon64.json", &needles, |rip| rip["hang_after_line"] = json!(3));
    h.insert("tok0", DISC_A);
    wait_taken(&h, &answer_number(&h, &needles));
    let job = id_of(&h, DISC_A);
    let (c, id) = waiting(&h);
    h.remove("tok0");
    h.deliver();
    stopped(c, id);
    film_goes_on_alone(&h, &job);
    h.restart();
    wait_filed(&h, &job);
    h.settle();
    assert!(h.library().join(FINAL).is_file());
    assert_eq!(rips(&h), [FILM, EXTRAS[0]]);
}

/// The same when the stop has held the first extra's rip back, while the step of another job runs: here the first job
/// of the same disc, whose film the next engine files before it looks at this one's.
#[test]
fn a_disc_pulled_before_an_extra_s_held_rip_lets_the_film_go_on() {
    let h = keeping_extras();
    let probe = ProbeHold::new(&h);
    h.insert("tok0", DISC_A);
    h.deliver();
    assert!(probe.wait_reached(), "the first job never reached its Probe");
    let (first, film) = (id_of(&h, DISC_A), ProbeHold::on(&h, &["mkv", "disc:0", FILM]));
    let mut other = client(&h);
    other.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", DISC_A);
    h.deliver();
    assert!(film.wait_reached(), "the second job never ripped the film");
    let second = first.replace("-1", "-2");
    let (c, id) = waiting(&h);
    film.release();
    let checked = Some(Event::TitleVerified { last: false });
    h.wait("the film's rip is checked", |h| h.transitions(&second).last().is_some_and(|line| line.event == checked));
    all_dealt_with(&mut other);
    h.remove("tok0");
    h.wait("the second job is done with its disc", |h| h.state_of(&second) == "Ejected");
    film_goes_on_alone(&h, &second);
    probe.release();
    stopped(c, id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2], FILM]);
    h.restart();
    wait_filed(&h, &first);
    // The library has this film by now, so the second job asks.
    h.wait("the second job was decided", |h| h.state_of(&second) == "NeedsReview");
}

/// WR-R14: the check gets the token that no job gets, so its row of MakeMKV is not one that only says it was busy.
#[test]
fn a_check_runs_while_it_waits() {
    let h = scripted(slow_at("Remux", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "Remux", 1);
    let job = id_of(&h, DISC_A);
    let mut other = client(&h);
    let (c, id) = waiting(&h);
    let checked = other.ok("run_selftest", json!({"names": ["makemkvcon"]}));
    let rows = checked["checks"].as_array().unwrap();
    let row = rows.iter().find(|row| row["name"] == json!("makemkvcon")).unwrap();
    assert_eq!(row["busy"], json!(false), "{row}");
    assert_eq!(h.state_of(&job), "Remuxing", "the check did not wait for the step");
    stopped(c, id);
    assert_eq!(h.state_of(&job), "Verified");
}

/// Else the watcher would start an engine again that somebody stopped (WR-R7).
#[test]
fn a_part_that_fails_while_it_waits_is_still_an_asked_stop() {
    let h = scripted(vec![("RunScan", StepScript::Hang)]);
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (c, id) = waiting(&h);
    h.fail_drives();
    stopped(c, id);
    assert!(h.ended().0);
}

/// WR-R7: a stop that was taken back is none that was asked for, so the watcher starts an engine again that ends by
/// itself after it.
#[test]
fn a_part_that_fails_after_a_stop_was_taken_back_ends_the_engine_unasked() {
    let h = scripted(vec![("RunScan", StepScript::Hang)]);
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RunScan", 1);
    let (c, _) = waiting(&h);
    drop(c);
    h.wait("the stop is taken back", |h| h.engine_log().contains(TAKEN_BACK));
    all_dealt_with(&mut client(&h));
    h.fail_drives();
    assert!(!h.ended().0);
}

// ---- Answers that wait for their turn (WR-R18, WR-R19) ----

/// The main line up to its first `tag`, which ends with `end`.
fn up_to(tag: &'static str, end: Event) -> Script {
    let mut script: Script = main_line().into_iter().take_while(|(entry, _)| *entry != tag).collect();
    script.push((tag, step(end)));
    script
}

/// The main line from its first `tag` on: what is left to a job that `up_to` stopped there.
fn rest_from(tag: &str) -> Script {
    main_line().into_iter().skip_while(|(entry, _)| *entry != tag).collect()
}

/// The main line up to a decision that holds the job.
fn up_to_a_hold() -> Script {
    let reasons = vec![ReviewReason::IdentityUnknown];
    up_to("Decide", Event::DecisionDone { disposition: Disposition::NeedsReview, reasons, has_path: true })
}

fn failure(class: FailureClass) -> Failure { Failure { class, output: None } }

/// Disc A's job plays `first`, which leaves it in `state`; then disc B's plays `busy`, until its step `tag` runs;
/// `rest` is what is left to A's. The harness and the IDs of both jobs.
fn beside(first: Script, state: &str, busy: Script, tag: &str, rest: Script) -> (Harness, String, String) {
    let h = scripted(first.into_iter().chain(busy).chain(rest).collect());
    h.insert("tok0", DISC_A);
    let a = id_of(&h, DISC_A);
    h.wait("A's job stops", |h| h.state_of(&a) == state);
    let before = count(&h, tag);
    h.insert("tok1", DISC_B);
    wait_for_call(&h, tag, before + 1);
    let b = id_of(&h, DISC_B);
    (h, a, b)
}

/// Disc A's job is held for review, and disc B's has the file phase's place while its slow step `tag` runs.
fn held_and_busy(tag: &str) -> (Harness, String, String) {
    beside(up_to_a_hold(), "NeedsReview", slow_at(tag, 0), tag, rest_from("Decide"))
}

fn approve(c: &mut Client, job: &str) {
    assert_eq!(c.ok("review_action", json!({"job": job, "action": "approve"})), Value::Null);
}

/// The file with the answers that a stop keeps.
fn kept_file(h: &Harness) -> std::path::PathBuf {
    h.data().join("kept-answers.json")
}

/// The jobs whose answers the last stop kept, in the file's order.
fn kept_jobs(h: &Harness) -> Vec<String> {
    let kept: Value = serde_json::from_slice(&fs::read(kept_file(h)).unwrap()).unwrap();
    kept["answers"].as_array().unwrap().iter().map(|answer| answer["job"].as_str().unwrap().to_string()).collect()
}

/// How many of the job's transitions came from an event like `wanted`.
fn given(h: &Harness, id: &str, wanted: fn(&Event) -> bool) -> usize {
    h.transitions(id).iter().filter(|line| line.event.as_ref().is_some_and(wanted)).count()
}

fn is_approval(event: &Event) -> bool { matches!(event, Event::ReviewApproved { .. }) }
fn is_retry(event: &Event) -> bool { matches!(event, Event::Retry | Event::NetworkRetry) }
fn is_filing_again(event: &Event) -> bool { matches!(event, Event::ReFinalise { .. }) }

#[test]
fn an_approval_given_while_it_waits_counts_after_the_restart() {
    let (h, a, _) = held_and_busy("Remux");
    let (c, id) = ask(&h);
    let mut other = Client::open(&h);
    other.snapshot();
    other.ok("review_action", json!({"job": a, "action": "approve"}));
    stopped(c, id);
    assert_eq!(h.state_of(&a), "NeedsReview", "it waited for its turn");
    assert!(h.data().join("kept-answers.json").exists());
    h.restart();
    h.wait("the approved job is filed", |h| h.state_of(&a) == "Filed");
    assert!(!h.data().join("kept-answers.json").exists());
    let approvals = |h: &Harness| h.transitions(&a).iter()
        .filter(|line| matches!(line.event, Some(Event::ReviewApproved { .. }))).count();
    assert_eq!(approvals(&h), 1);
    h.restart();
    assert_eq!(approvals(&h), 1, "an answer is given once");
}

/// RF-R2, RF-R5: the approval that the start gives again waits for its turn as before the stop, since the disc's second
/// rip has the file phase's place again, and the job says so. So its sheet has the stamp that it had between the answer
/// and the stop, and an answer to the sheet from before the first one is refused.
#[test]
fn an_approval_that_waits_again_after_the_restart_counts_as_an_answer() {
    let stack = [DISC_A, "movie-direct-two-subs"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &stack, settings());
    let a = common::held(&h, DISC_A);
    let (probe, second) = common::second_rip_holds_the_slot(&h, &a);
    let stamp = |c: &mut Client| c.ok("review", json!({"job": a}))["stamp"].as_str().unwrap().to_string();
    let answer = |stamp: &str| json!({"job": a, "action": "approve", "stamp": stamp});
    let mut other = client(&h);
    let before = stamp(&mut other);
    other.ok("review_action", answer(&before));
    let answered = stamp(&mut other);
    assert_ne!(answered, before);
    let (c, id) = waiting(&h);
    probe.release();
    stopped(c, id);
    assert_eq!(kept_jobs(&h), [a.as_str()]);

    let busy = ProbeHold::on(&h, &[&second]);
    h.restart();
    assert!(busy.wait_reached(), "the second rip's job has no step in the file phase after the restart");
    assert_eq!(common::seen(&h, &a)["answered"], json!(true));
    let mut c = client(&h);
    assert_eq!(stamp(&mut c), answered);
    match c.request("review_action", answer(&before)) {
        Reply::Error { code, .. } => assert_eq!(code, Some(RefusalCode::AnsweredAlready)),
        other => panic!("not refused: {other:?}"),
    }
    assert_eq!(given(&h, &a, is_approval), 0, "it waits");
    busy.release();
    h.wait("the approval is given", |h| given(h, &a, is_approval) == 1);
}

/// Disc A's job, still in its drive, stopped at its step `tag` as `first` says. It is told to go on while the engine
/// waits for disc B's step of that name; after the restart it plays `rest`, whose `tag` is called. The harness and the
/// IDs of both jobs.
fn told_to_go_on(tag: &str, first: Script, state: &str, busy: Script, rest: Script) -> (Harness, String, String) {
    let (h, a, b) = beside(first, state, busy, tag, rest);
    let (c, id) = ask(&h);
    client(&h).ok("retry", json!({"job": a}));
    stopped(c, id);
    assert_eq!((h.state_of(&a).as_str(), count(&h, tag)), (state, 2), "it waited for its turn");
    assert_eq!(kept_jobs(&h), [a.as_str()]);
    a_minute_later(&h);
    h.restart();
    wait_for_call(&h, tag, 3);
    assert_eq!(given(&h, &a, is_retry), 1);
    assert!(!kept_file(&h).exists());
    (h, a, b)
}

#[test]
fn a_retry_given_while_it_waits_counts_after_the_restart() {
    let mut busy = slow_at("Remux", 0);
    // After the restart B's job files for a while, in the place that A's has to wait for.
    busy.iter_mut().find(|(entry, _)| *entry == "File").unwrap().1 = slow(Event::FileDone);
    let failed = up_to("Remux", Event::RemuxFailed { failure: failure(FailureClass::Unknown) });
    let (h, a, b) = told_to_go_on("Remux", failed, "Failed", busy, rest_from("Remux"));
    assert_eq!(h.state_of(&b), "Filed", "A's job waited for its place again");
    h.wait("the job is filed", |h| h.state_of(&a) == "Filed");
}

/// The Retry of a disc phase's step waits for the token, and so does the return of a job that waited for the network.
/// Neither takes a place in the file phase: disc B's job is filed while A's still scans.
#[test]
fn a_job_that_waits_for_the_token_goes_on_after_the_restart() {
    for (class, state) in [(FailureClass::Unknown, "Failed"), (FailureClass::NeedsNetwork, "AwaitingNetwork")] {
        let failed = up_to("RunScan", Event::ScanFailed { failure: failure(class) });
        let hang = vec![("RunScan", StepScript::Hang)];
        let (h, a, b) = told_to_go_on("RunScan", failed, state, slow_at("RunScan", 0), hang);
        h.wait("disc B's job is filed", |h| h.state_of(&b) == "Filed");
        assert_eq!(h.state_of(&a), "Fingerprinted", "{state}");
    }
}

/// The approval of a whole disc's copy leads to `makemkvcon`, so it has its place in the file phase and waits for the
/// token of the disc phase, which the copy of disc B has.
#[test]
fn an_approval_that_waits_for_the_token_counts_after_the_restart() {
    let stack = [DISC_A, "movie-direct-copy-plan", "movie-direct-copy"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &stack, common::copy_only());
    let a = common::held_after_copy(&h, DISC_A);
    let copy = common::ProbeHold::on(&h, &["backup"]);
    h.scan_waits_for_lookups(false);
    h.remove("tok0");
    h.insert("tok0", DISC_B);
    h.deliver();
    assert!(copy.wait_reached(), "disc B's copy never started");
    let mut other = client(&h);
    common::approve_titles(&mut other, &a, 0);
    all_dealt_with(&mut other);
    let (c, id) = waiting(&h);
    copy.release();
    stopped(c, id);
    assert_eq!(h.state_of(&a), "NeedsReview", "it waited for its turn");
    assert_eq!(kept_jobs(&h), [a.as_str()], "once, though it is in both queues");
    h.restart();
    h.wait("the approved job is filed", |h| h.state_of(&a) == "Filed");
    assert_eq!(given(&h, &a, is_approval), 1);
}

/// The one with the higher ID is approved first, so this is not the order of the IDs. B's remux ends only when it is
/// cancelled, so the stop is a forced one.
#[test]
fn answers_keep_the_order_in_which_they_were_given() {
    let mut script = up_to_a_hold();
    script.extend(up_to_a_hold());
    script.extend(main_line_with("Remux", StepScript::Hang));
    script.extend(rest_from("Decide"));
    script.extend(rest_from("Decide"));
    let h = scripted(script);
    for (drive, disc) in [("tok0", DISC_A), ("tok2", DISC_C)] {
        h.insert(drive, disc);
        h.wait("the job is held", |h| h.state_of(&id_of(h, disc)) == "NeedsReview");
    }
    h.insert("tok1", DISC_B);
    wait_for_call(&h, "Remux", 1);
    let mut held = [id_of(&h, DISC_A), id_of(&h, DISC_C)];
    held.sort_by(|a, b| b.cmp(a));
    let mut other = client(&h);
    for job in &held {
        approve(&mut other, job);
    }
    let id = other.send("shutdown", json!({"force": true, "reason": "update"}));
    stopped(other, id);
    assert_eq!(kept_jobs(&h), held);
    h.restart();
    h.wait("both are filed", |h| held.iter().all(|job| h.state_of(job) == "Filed"));
}

#[test]
fn a_stop_that_is_taken_back_keeps_no_answer() {
    let (h, a, _) = held_and_busy("Remux");
    let (c, _) = waiting(&h);
    approve(&mut client(&h), &a);
    drop(c);
    h.wait("the stop is taken back", |h| h.engine_log().contains(TAKEN_BACK));
    assert!(!kept_file(&h).exists());
    h.wait("the approved job is filed", |h| h.state_of(&a) == "Filed");
    let (c, id) = ask(&h);
    stopped(c, id);
    assert!(!kept_file(&h).exists(), "nothing waits any more");
    h.restart();
    all_dealt_with(&mut client(&h));
    assert_eq!(given(&h, &a, is_approval), 1);
}

#[test]
fn a_part_that_fails_keeps_what_waits() {
    let mut busy = main_line_with("Remux", StepScript::Hang);
    busy.push(("Remux", step(Event::RemuxDone)));
    let (h, a, _) = beside(up_to_a_hold(), "NeedsReview", busy, "Remux", rest_from("Decide"));
    approve(&mut client(&h), &a);
    h.fail_drives();
    assert!(!h.ended().0, "nobody asked for this stop");
    assert_eq!(h.state_of(&a), "NeedsReview");
    assert_eq!(kept_jobs(&h), [a.as_str()]);
    h.restart();
    h.wait("the approved job is filed", |h| h.state_of(&a) == "Filed");
    assert_eq!(given(&h, &a, is_approval), 1);
}

/// The clock of a harness moves only when it is told to.
fn a_minute_later(h: &Harness) {
    h.host().set_now_ms(h.host().now_ms() + 60_000);
}

/// `kept-answers.json` with `event` for each of `jobs` as it is now.
fn keep(h: &Harness, jobs: &[&str], event: Event) {
    let known = h.job_ids();
    let changed = |job: &str| if known.iter().any(|id| id == job) { h.record(job).updated_unix } else { 0 };
    let answer = |job: &&str| json!({"job": job, "updated_unix": changed(job), "event": event});
    let answers: Vec<Value> = jobs.iter().map(answer).collect();
    fs::write(kept_file(h), json!({"format": "lazymkv kept answers v1", "answers": answers}).to_string()).unwrap();
}

fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap_or_default()
}

#[test]
fn an_answer_the_job_no_longer_takes_is_dropped() {
    let h = scripted(up_to_a_hold());
    h.insert("tok0", DISC_A);
    let a = id_of(&h, DISC_A);
    h.wait("the job is held", |h| h.state_of(&a) == "NeedsReview");
    client(&h).ok("discard", json!({"job": a}));
    h.wait("the pass's end", |h| !h.busy());
    let (lines, calls) = (h.transitions(&a).len(), h.steps().calls());
    let approval = Event::ReviewApproved { overrides: Default::default(), approved_reasons: vec![] };
    keep(&h, &[a.as_str(), "no-such-job-1"], approval);
    h.restart();
    all_dealt_with(&mut client(&h));
    let log = job_log(&h, &a);
    assert!(log.contains("rejected ReviewApproved in Discarded"), "{log}");
    assert!(h.engine_log().contains("no-such-job-1"), "{}", h.engine_log());
    assert_eq!((h.state_of(&a).as_str(), h.transitions(&a).len()), ("Discarded", lines));
    assert_eq!((h.job_ids(), h.steps().calls()), (vec![a], calls));
    assert!(!h.job_dir("no-such-job-1").exists());
    assert!(!kept_file(&h).exists());
}

/// A start that could not delete the file gave nothing, so the job was told to go on by hand. A later start finds the
/// job failed again, but not as the stop had left it.
#[test]
fn an_answer_from_before_the_job_went_on_is_dropped() {
    let failed = || Event::RemuxFailed { failure: failure(FailureClass::Unknown) };
    let mut script = up_to("Remux", failed());
    script.push(("Remux", step(failed())));
    let h = scripted(script);
    h.insert("tok0", DISC_A);
    let a = id_of(&h, DISC_A);
    h.wait("the job fails", |h| h.state_of(&a) == "Failed");
    keep(&h, &[a.as_str()], Event::Retry);
    let kept = fs::read(kept_file(&h)).unwrap();
    fs::remove_file(kept_file(&h)).unwrap();
    a_minute_later(&h);
    client(&h).ok("retry", json!({"job": a}));
    h.wait("the job fails again", |h| count(h, "Remux") == 2 && h.state_of(&a) == "Failed");
    fs::write(kept_file(&h), kept).unwrap();
    h.restart();
    all_dealt_with(&mut client(&h));
    assert_eq!((given(&h, &a, is_retry), count(&h, "Remux")), (1, 2));
    let log = job_log(&h, &a);
    assert!(log.contains("the Retry kept at the last stop is not given: the job has changed since"), "{log}");
    assert!(!kept_file(&h).exists());
}

/// A folder has taken the file's name.
#[test]
fn an_answer_that_could_not_be_kept_is_named_in_the_jobs_log() {
    let (h, a, _) = held_and_busy("Remux");
    let (c, id) = ask(&h);
    approve(&mut client(&h), &a);
    fs::create_dir(kept_file(&h)).unwrap();
    stopped(c, id);
    let log = h.engine_log();
    assert!(log.contains("the answers that wait for their turn could not be kept: "), "{log}");
    let log = job_log(&h, &a);
    assert!(log.contains("the ReviewApproved that waited for its turn is lost at this stop: "), "{log}");
    fs::remove_dir(kept_file(&h)).unwrap();
    h.restart();
    all_dealt_with(&mut client(&h));
    assert_eq!((h.state_of(&a).as_str(), given(&h, &a, is_approval)), ("NeedsReview", 0));
}

#[test]
fn a_damaged_file_does_not_stop_the_start() {
    let h = scripted(vec![]);
    fs::write(kept_file(&h), "{").unwrap();
    h.restart();
    all_dealt_with(&mut client(&h));
    let named = |h: &Harness| h.engine_log().matches("kept-answers.json").count();
    assert_eq!(named(&h), 1, "{}", h.engine_log());
    assert!(!kept_file(&h).exists());
    h.restart();
    all_dealt_with(&mut client(&h));
    assert_eq!(named(&h), 1, "it is told once: {}", h.engine_log());
}

/// A harness with the stand-in tools, and its job of `movie-direct` filed with both its subtitle tracks.
fn filed_with_two() -> (Harness, String) {
    let scenarios = [DISC_A, "movie-direct-two-subs"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings());
    let id = common::filed_with_both_subtitles(&h);
    (h, id)
}

/// The labels in the job's review-labels.json; none when it is not there.
fn labels_of(h: &Harness, id: &str) -> usize {
    let Ok(text) = fs::read(h.job_dir(id).join("review-labels.json")) else { return 0 };
    serde_json::from_slice::<Value>(&text).unwrap()["labels"].as_array().unwrap().len()
}

#[test]
fn a_filing_again_given_while_it_waits_is_carried_out() {
    let (h, a) = filed_with_two();
    let (hold, _) = common::second_rip_holds_the_slot(&h, &a);
    let (c, id) = waiting(&h);
    let mut other = client(&h);
    let answer = common::refinalise_with_a_label(&h, &mut other, &a);
    common::file_with_one_subtitle(&h, &a);
    other.ok("review_action", answer);
    hold.release();
    stopped(c, id);
    assert_eq!((h.state_of(&a).as_str(), given(&h, &a, is_filing_again)), ("Filed", 0), "it waited for its turn");
    assert_eq!(kept_jobs(&h), [a.as_str()]);
    h.restart();
    assert_eq!(common::refiling_end(&h, &a, 1), "Filed", "{:?}", h.record(&a).message);
    assert_eq!(h.record(&a).titles[0].decision.clone().unwrap().subtitles.kept.len(), 1);
    assert_eq!(labels_of(&h, &a), 1);
    assert!(!kept_file(&h).exists());
}

/// After the restart the new film's record is in the job's folder alone.
#[test]
fn a_filing_again_as_another_film_is_carried_out() {
    let (h, a) = filed_with_two();
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900003 };
    let record = common::film_record(film.id, "Another Made Up Film", 119);
    h.http().answer(&lazymkv_clients::record_url(film), 200, &record);
    let (hold, _) = common::second_rip_holds_the_slot(&h, &a);
    let (c, id) = waiting(&h);
    let named = json!({"identity": {"kind": "movie", "id": film.id}});
    client(&h).ok("review_action", json!({"job": a, "action": "refinalise", "overrides": named}));
    hold.release();
    stopped(c, id);
    h.restart();
    assert_eq!(common::refiling_end(&h, &a, 1), "Filed", "{:?}", h.record(&a).message);
    let moved = "Another Made Up Film (1999) {tmdb-900003}/Another Made Up Film (1999) {tmdb-900003} - 1080p.mkv";
    assert!(h.library().join(moved).is_file(), "{:?}", h.record(&a).titles[0].in_library);
    assert!(!h.library().join(common::FINAL).exists());
}

/// Of the same disc: a filed job, a held one, and one whose Probe has the file phase's place.
#[test]
fn a_forced_stop_keeps_the_approval_and_drops_the_filing_again() {
    let (h, filed) = filed_with_two();
    let mut other = client(&h);
    other.ok("rip_again", json!({"job": filed}));
    h.remove("tok0");
    h.insert("tok0", DISC_A);
    let held = filed.replace("-1", "-2");
    h.wait("the second job is held", |h| h.state_of(&held) == "NeedsReview");
    let (hold, _) = common::second_rip_holds_the_slot(&h, &held);
    let answer = common::refinalise_with_a_label(&h, &mut other, &filed);
    other.ok("review_action", answer);
    approve(&mut other, &held);
    h.shutdown_handle().shutdown(true);
    // The handle's request reaches the owner before this one, so the forced stop already waits for the Probe.
    assert_eq!(other.err("review", json!({"job": held})), "the engine is stopping (design part 3.8)");
    hold.release();
    assert!(h.ended().0);
    assert_eq!(kept_jobs(&h), [held.as_str()]);
    h.restart();
    h.wait("the approval is given", |h| given(h, &held, is_approval) == 1);
    all_dealt_with(&mut client(&h));
    assert_eq!((h.state_of(&filed).as_str(), given(&h, &filed, is_filing_again)), ("Filed", 0));
    assert_eq!(labels_of(&h, &filed), 0);
}

/// A folder has taken the name of review.json.
#[test]
fn a_filing_again_whose_answers_cannot_be_saved_at_the_stop_is_dropped() {
    let (h, a) = filed_with_two();
    let (hold, _) = common::second_rip_holds_the_slot(&h, &a);
    let (c, id) = waiting(&h);
    let mut other = client(&h);
    let answer = common::refinalise_with_a_label(&h, &mut other, &a);
    other.ok("review_action", answer);
    let review = h.job_dir(&a).join("review.json");
    fs::remove_file(&review).unwrap();
    fs::create_dir(&review).unwrap();
    hold.release();
    stopped(c, id);
    let log = job_log(&h, &a);
    let line = log.lines().find(|line| line.starts_with(&format!("refinalise: {}: ", review.display())));
    assert!(line.is_some_and(|line| line.ends_with("; the job stays as it is filed")), "{log}");
    assert!(!kept_file(&h).exists());
    fs::remove_dir(&review).unwrap();
    h.restart();
    all_dealt_with(&mut client(&h));
    assert_eq!((h.state_of(&a).as_str(), given(&h, &a, is_filing_again)), ("Filed", 0));
}

/// Two jobs of the same disc: the Probe of one has the file phase's place, and the scan of the other was cancelled. The
/// listing of a self-test has the token, so the Retry waits behind it, and the listing ends before the Probe does.
#[test]
fn a_forced_stop_keeps_a_retry_that_waits_behind_a_check() {
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &[DISC_A], settings());
    let probe = common::ProbeHold::new(&h);
    h.insert("tok0", DISC_A);
    h.deliver();
    assert!(probe.wait_reached(), "the first job never reached its Probe");
    let first = id_of(&h, DISC_A);
    let mut other = client(&h);
    other.ok("rip_again", json!({"job": first}));
    let scan = common::ProbeHold::on(&h, &["info", "disc:0"]);
    h.remove("tok0");
    h.insert("tok0", DISC_A);
    h.deliver();
    assert!(scan.wait_reached(), "the second job never reached its scan");
    let second = first.replace("-1", "-2");
    let cancel = other.send("cancel", json!({"job": second}));
    // Requests are read in order, so the engine has the cancel before the scan ends.
    other.ok("history", json!({}));
    scan.release();
    other.reply_to(cancel);
    assert_eq!(h.state_of(&second), "Failed");
    let listing = common::ProbeHold::on(&h, &["info", "disc:9999"]);
    let mut checker = client(&h);
    let check = checker.send("run_selftest", Value::Null);
    assert!(listing.wait_reached(), "the self-test never listed the drives");
    other.ok("retry", json!({"job": second}));
    assert_eq!(h.state_of(&second), "Failed", "it waits for the token");
    h.shutdown_handle().shutdown(true);
    // The handle's request reaches the owner before this one, so the forced stop already waits for the Probe.
    assert_eq!(other.err("review", json!({"job": first})), "the engine is stopping (design part 3.8)");
    listing.release();
    // The self-test's end is answered while the Probe still runs.
    assert!(matches!(checker.reply_to(check).1, Reply::Error { .. }));
    probe.release();
    assert!(h.ended().0);
    assert_eq!(kept_jobs(&h), [second.as_str()]);
    h.restart();
    h.wait("the Retry is given", |h| given(h, &second, is_retry) == 1);
}
