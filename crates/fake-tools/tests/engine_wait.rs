//! A `shutdown` with `wait` over the in-memory transport and scripted steps (the installer's design, part 5.5; WR-R12
//! to WR-R17): it lets the running steps end, starts none after them, and is taken back when nobody waits any more.

mod common;

use std::io::Write;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use common::{Client, WAIT};
use lazymkv_core::decision::Disposition;
use lazymkv_core::ipc::CANCELLED;
use lazymkv_core::job::{Event, Failure, FailureClass, State};
use lazymkv_core::plan::Mode;
use lazymkv_core::review::ReviewReason;
use lazymkv_engine::testkit::{ci_factor, Harness, StepScript};
use lazymkv_engine::StepResult;
use lazymkv_platform::IpcConnector;
use serde_json::{json, Value};

const DISC_A: &str = "movie-direct";
const DISC_B: &str = "disc-b";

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
    assert_eq!(refused, format!("a step is running for {job}; stop --force cancels it (design part 3.8)"));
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
