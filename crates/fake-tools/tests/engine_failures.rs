//! Failures on stand-ins: a share that does not answer (design part 9.3; T35-R16, T35-R17), and a drive that
//! struggles, a rip or a scan that falls silent (design part 9.3, spec 10.4; T35-R5 to T35-R9, T35-R12).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

use common::{Client, WAIT};
use lazymkv_core::ipc::Reply;
use lazymkv_core::job::{Event, Failure, FailureClass, NotifyEvent, OutputCause, State};
use lazymkv_core::plan::Mode;
use lazymkv_engine::testkit::{ci_factor, Harness};
use lazymkv_platform::Reach;
use lazymkv_tools::mkvmerge::STALLED;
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
    watched_over(&[variant], limits)
}

/// `watched` over the base scenario and each of `variants`, laid on in order.
fn watched_over(variants: &[&str], limits: Limits) -> (Harness, Client) {
    let mut scenarios = vec!["movie-direct"];
    scenarios.extend_from_slice(variants);
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, json!({}));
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
    updates_until_any(c, &[state])
}

/// The `job_update` payloads `c` reads until one whose state is one of `states`, that one included.
fn updates_until_any(c: &mut Client, states: &[&str]) -> Vec<Value> {
    let mut seen = Vec::new();
    loop {
        let envelope = c.push();
        if envelope.kind != "job_update" {
            continue;
        }
        let done = states.iter().any(|state| envelope.payload["state"]["state"] == json!(state));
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

/// Sentence 13 for `root`, with the reason these tests give a root that stops answering.
fn unanswered(root: &str) -> String {
    format!("{root} does not answer (gone)")
}

/// The class of a step's failure while a root it uses does not answer (T35-R14).
const SHARE_LOST: Failure = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };

/// The first spawn whose arguments hold every one of its needles, held until `lose` has made a root unreachable.
struct LoseAtSpawn {
    spawned: Receiver<()>,
    lost: Sender<()>,
}

/// Holds the first spawn whose arguments hold every one of `needles` until `LoseAtSpawn::lose` lets it go.
fn lose_at_spawn(h: &Harness, needles: &[&str]) -> LoseAtSpawn {
    let (loss, hold) = held_point();
    h.on_spawn(needles, hold);
    loss
}

/// A `LoseAtSpawn` and the point it holds: the first call of the closure waits until `lose` lets it go; a later call
/// waits for nothing, since `lose` has dropped both ends by then.
fn held_point() -> (LoseAtSpawn, impl Fn() + Send + Sync + 'static) {
    let (started, spawned) = channel::<()>();
    let (lost, share_lost) = channel::<()>();
    let (started, share_lost) = (Mutex::new(started), Mutex::new(share_lost));
    let hold = move || {
        let _ = started.lock().unwrap().send(());
        let _ = share_lost.lock().unwrap().recv_timeout(WAIT * ci_factor());
    };
    (LoseAtSpawn { spawned, lost }, hold)
}

impl LoseAtSpawn {
    /// Waits for the held spawn, makes `root` unreachable with the reason `gone`, then lets the spawn go ahead.
    fn lose(self, h: &Harness, root: &str) {
        self.spawned.recv_timeout(WAIT * ci_factor()).expect("the spawn never came");
        h.shares().set_reach(root, Reach::Unreachable("gone".to_string()));
        self.lost.send(()).unwrap();
    }
}

/// The last event of the job `id`'s transitions. Call it after `h.settle()`.
fn last_event(h: &Harness, id: &str) -> Option<Event> {
    h.transitions(id).into_iter().filter_map(|line| line.event).last()
}

/// Reads `c` until the job waits in AwaitingShare, settles, and checks that it returns to `return_to`, that `failed`
/// with class Output and ShareUnreachable put it there, and that its message is `message`. Returns the job.
fn waits_for_the_share(
    h: &Harness,
    c: &mut Client,
    return_to: State,
    failed: Event,
    message: &str,
) -> String {
    let updates = updates_until_any(c, &["AwaitingShare", "Failed", "Filed"]);
    let id = id_of(&updates[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(return_to) });
    assert_eq!(record.message.as_deref(), Some(message));
    assert_eq!(last_event(h, &id), Some(failed));
    id
}

/// Reads `c` until the job fails, settles, and checks that it failed from `from` as Unknown with `message`.
fn fails_as_unknown(h: &Harness, c: &mut Client, from: State, message: &str) -> String {
    let updates = updates_until_any(c, &["AwaitingShare", "Failed", "Filed"]);
    let id = id_of(&updates[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(from) });
    assert_eq!(record.message.as_deref(), Some(message));
    id
}

/// T35-R10, T35-R14: a remux killed without a progress line while the library share stops answering waits in
/// AwaitingShare to return to Remuxing, with sentence 11, `; ` and sentence 13.
#[test]
fn a_remux_that_stalls_with_the_library_share_lost_waits_in_awaiting_share() {
    let (h, mut c) = watched("movie-direct-remux-hang", limits(|limits| limits.no_line = floor()));
    let library = root(h.library());
    let loss = lose_at_spawn(&h, &["--gui-mode"]);
    insert(&h);
    loss.lose(&h, &library);
    let message = format!("{STALLED}; {}", unanswered(&library));
    let failed = Event::RemuxFailed { failure: SHARE_LOST };
    waits_for_the_share(&h, &mut c, State::Remuxing, failed, &message);
}

/// T35-R14: the same stalled remux with both shares answering fails as Unknown with sentence 11 alone.
#[test]
fn a_remux_that_stalls_with_the_shares_healthy_fails_as_unknown() {
    let (h, mut c) = watched("movie-direct-remux-hang", limits(|limits| limits.no_line = floor()));
    insert(&h);
    fails_as_unknown(&h, &mut c, State::Remuxing, STALLED);
}

/// T35-R10, T35-R14: step 10's extraction killed without a progress line while the staging share stops answering
/// waits in AwaitingShare to return to Inspecting. Only the first `.mks` extraction hangs, and it is the only one: the
/// step ends at its failure.
#[test]
fn an_extraction_that_stalls_with_staging_lost_waits_in_awaiting_share() {
    let variants = ["movie-direct-two-subs", "movie-direct-two-subs-extract-hang"];
    let (h, mut c) = watched_over(&variants, limits(|limits| limits.no_line = floor()));
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &["--gui-mode", ".mks"]);
    insert(&h);
    loss.lose(&h, &staging);
    let message = format!("{STALLED}; {}", unanswered(&staging));
    let failed = Event::DecisionFailed { failure: SHARE_LOST };
    waits_for_the_share(&h, &mut c, State::Inspecting, failed, &message);
}

/// T35-R14: the `mkvmerge -J` of the partial file fails while the library share stops answering, so VerifyFile in
/// Remuxing waits in AwaitingShare to return to Remuxing (ruling T35-E10's scenario).
#[test]
fn a_partial_files_check_with_the_library_lost_waits_in_awaiting_share() {
    let (h, mut c) = watched("movie-direct-partial-ident-error", limits(|_| {}));
    let library = root(h.library());
    let loss = lose_at_spawn(&h, &["-J", ".partial"]);
    insert(&h);
    loss.lose(&h, &library);
    let message = format!("mkvmerge -J exited with code 2; {}", unanswered(&library));
    let failed = Event::FileVerifyFailed { failure: SHARE_LOST };
    waits_for_the_share(&h, &mut c, State::Remuxing, failed, &message);
}

/// T35-R14: a probe that fails while the staging share stops answering waits in AwaitingShare to return to Inspecting.
#[test]
fn a_probe_that_fails_with_staging_lost_waits_in_awaiting_share() {
    let (h, mut c) = watched("movie-direct-probe-error", limits(|_| {}));
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &["-show_streams"]);
    insert(&h);
    loss.lose(&h, &staging);
    let message = format!("ffprobe exited with code 1; {}", unanswered(&staging));
    let failed = Event::ProbeFailed { failure: SHARE_LOST };
    waits_for_the_share(&h, &mut c, State::Inspecting, failed, &message);
}

/// T35-R14: a remux that fails while both shares answer still fails as Unknown, its message unchanged.
#[test]
fn a_remux_error_with_the_shares_healthy_still_fails_as_unknown() {
    let (h, mut c) = watched("movie-direct-remux-error", limits(|_| {}));
    insert(&h);
    let id = fails_as_unknown(&h, &mut c, State::Remuxing, "mkvmerge exited with code 2");
    let unknown = Failure { class: FailureClass::Unknown, output: None };
    assert_eq!(last_event(&h, &id), Some(Event::RemuxFailed { failure: unknown }));
}

/// T35-R14 (ruling T35-E10): the title's own header read in Ripping fails while the staging share stops answering, so
/// the rip waits in AwaitingShare to return to Ripping; no verification failure is counted and no disc is ejected.
#[test]
fn an_ident_that_fails_in_ripping_with_staging_lost_waits_in_awaiting_share() {
    let (h, mut c) = watched("movie-direct-ident-error", limits(|_| {}));
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &["-J", "title_t00.mkv"]);
    insert(&h);
    loss.lose(&h, &staging);
    let message = format!("mkvmerge -J exited with code 2; {}", unanswered(&staging));
    let failed = Event::TitleRipFailed { failure: SHARE_LOST };
    let id = waits_for_the_share(&h, &mut c, State::Ripping, failed, &message);
    assert_eq!(h.record(&id).titles[0].verify_failures, 0);
    assert!(h.ejector().calls().is_empty(), "{:?}", h.ejector().calls());
}

/// The base scenario run to `state` with the engine stopped there, `block` called with the harness and the job, the
/// library root's `reach` answering `answered` more calls and then not (`gone`), or every call when None, and the
/// engine started again. Returns the harness, the job and how many times the library root was asked after the
/// restart, once the job waits, fails or is filed.
fn restarted_with(state: &str, block: impl Fn(&Harness, &str), answered: Option<usize>) -> (Harness, String, usize) {
    let h = harness();
    h.insert("tok0", "movie-direct");
    h.run_until(state);
    let id = h.job_ids().pop().unwrap();
    block(&h, &id);
    let library = root(h.library());
    if let Some(calls) = answered {
        h.shares().set_reach_after(&library, calls, Reach::Unreachable("gone".to_string()));
    }
    let before = h.shares().reaches(&library);
    h.restart();
    h.wait("the step's end", |h| matches!(h.state_of(&id).as_str(), "AwaitingShare" | "Failed" | "Filed"));
    h.settle();
    let asked = h.shares().reaches(&library) - before;
    (h, id, asked)
}

/// The title's final path as the job's decision holds it.
fn final_of(h: &Harness, id: &str) -> PathBuf {
    PathBuf::from(&h.record(id).titles[0].decision.as_ref().unwrap().path.as_ref().unwrap().path)
}

/// The `.mkv` files under `dir`, at any depth.
fn films_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(films_under(&path));
        } else if path.extension().is_some_and(|ext| ext == "mkv") {
            found.push(path);
        }
    }
    found
}

/// Sends `retry` for the job `id` and waits until it is filed.
fn retried_to_filed(h: &Harness, id: &str) {
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(id), "Filed");
}

/// Makes the library root read-only, so File cannot make the film's folder. Unix only; false when the mode does not
/// stop a new folder (as root), and then the caller's test is skipped.
#[cfg(unix)]
fn close_the_library(h: &Harness) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(h.library(), fs::Permissions::from_mode(0o555)).unwrap();
    let probe = h.library().join("probe");
    let stops = fs::create_dir(&probe).is_err();
    let _ = fs::remove_dir(&probe);
    stops
}

#[cfg(unix)]
fn open_the_library(h: &Harness) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(h.library(), fs::Permissions::from_mode(0o755)).unwrap();
}

/// T35-E21: File cannot make the film's folder. With the library root answering the whole time the job fails as
/// Unknown with `<folder>: <error>`; when the root stops answering at the check after the failure, it waits in
/// AwaitingShare to return to Verified with that sentence, `; ` and sentence 13, and once the folder can be made and
/// the root answers, `retry` files the film once. A twin run counts File's `reach` calls of the root. Unix only (mode
/// 0o555 on the library root).
#[cfg(unix)]
#[test]
fn a_final_folder_that_cannot_be_made_with_the_library_lost_waits_and_a_retry_files_it() {
    let closed = std::sync::atomic::AtomicBool::new(true);
    let close = |h: &Harness, _: &str| closed.store(close_the_library(h), std::sync::atomic::Ordering::SeqCst);
    let (twin, id, asked) = restarted_with("Verified", close, None);
    open_the_library(&twin);
    if !closed.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let record = twin.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    let folder = final_of(&twin, &id).parent().unwrap().display().to_string();
    let healthy = record.message.unwrap_or_default();
    assert!(healthy.starts_with(&format!("{folder}: ")), "{healthy}");
    assert!(!healthy.contains("does not answer"), "{healthy}");
    assert!(asked >= 2, "{asked}");

    let (h, id, _) = restarted_with("Verified", close, Some(asked - 1));
    open_the_library(&h);
    let library = root(h.library());
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Verified) });
    let message = record.message.unwrap_or_default();
    let folder = final_of(&h, &id).parent().unwrap().display().to_string();
    assert!(message.starts_with(&format!("{folder}: ")), "{message}");
    assert!(message.ends_with(&format!("; {}", unanswered(&library))), "{message}");
    assert_eq!(last_event(&h, &id), Some(Event::FileFailed { failure: SHARE_LOST }));
    h.shares().set_reach(&library, Reach::Reachable);
    retried_to_filed(&h, &id);
    assert_eq!(films_under(h.library()), vec![final_of(&h, &id)]);
}

/// T35-E21: the partial file's rename fails with nothing moved aside while the library root stops answering, so the
/// job waits in AwaitingShare to return to Verified; once the rename works and the root answers, `retry` files the
/// film once.
#[test]
fn a_rename_that_fails_with_the_library_lost_waits_and_a_retry_files_it() {
    let h = harness();
    let library = root(h.library());
    let (loss, hold) = held_point();
    h.file_rename_with(move |_, _| {
        hold();
        Some(Err(std::io::Error::other("the share hiccuped")))
    });
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    insert(&h);
    loss.lose(&h, &library);
    let id = id_of(&updates_until_any(&mut c, &["AwaitingShare", "Failed", "Filed"])[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Verified) });
    let message = record.message.unwrap_or_default();
    assert!(message.contains(" could not be renamed to "), "{message}");
    assert!(message.ends_with(&format!(": the share hiccuped; {}", unanswered(&library))), "{message}");
    assert_eq!(last_event(&h, &id), Some(Event::FileFailed { failure: SHARE_LOST }));
    h.file_rename_with(|_, _| None);
    h.shares().set_reach(&library, Reach::Reachable);
    retried_to_filed(&h, &id);
    assert_eq!(films_under(h.library()), vec![final_of(&h, &id)]);
}

/// T35-E21: the same rename failure with the library root answering fails as Unknown with the rename's sentence alone.
#[test]
fn a_rename_that_fails_with_the_library_answering_still_fails_as_unknown() {
    let h = harness();
    h.file_rename_with(|_, _| Some(Err(std::io::Error::other("the share hiccuped"))));
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    insert(&h);
    let id = id_of(&updates_until_any(&mut c, &["AwaitingShare", "Failed", "Filed"])[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    let message = record.message.unwrap_or_default();
    assert!(message.contains(" could not be renamed to "), "{message}");
    assert!(message.ends_with(": the share hiccuped"), "{message}");
}

/// A file where Remux's partial folder goes, so `create_dir` of it fails on every OS.
fn block_the_partial_folder(h: &Harness, _: &str) {
    fs::write(h.library().join(".lazymkv-partial"), b"").unwrap();
}

/// T35-E22: Remux cannot make its partial folder. With the library root answering the job fails as Unknown with
/// `<folder>: <error>`; when the root stops answering at the check after the failure, the job waits in AwaitingShare
/// to return to Remuxing with exactly the sentence of Remux's own `reach` check, fed as ShareLost. A twin run counts
/// the restart's `reach` calls of the root.
#[test]
fn a_partial_folder_that_cannot_be_made_with_the_library_lost_waits_as_remux_reach_does() {
    let (twin, id, asked) = restarted_with("Remuxing", block_the_partial_folder, None);
    let record = twin.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    let folder = twin.library().join(".lazymkv-partial").display().to_string();
    let healthy = record.message.unwrap_or_default();
    assert!(healthy.starts_with(&format!("{folder}: ")), "{healthy}");
    assert!(asked >= 2, "{asked}");

    let (h, id, _) = restarted_with("Remuxing", block_the_partial_folder, Some(asked - 1));
    let library = root(h.library());
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Remuxing) });
    let sentence = format!(
        "{KEY}: the library share holding {library} does not answer (gone); the remux was not started, and it runs \
         once the share answers"
    );
    assert_eq!(record.message.as_deref(), Some(sentence.as_str()));
    assert_eq!(last_event(&h, &id), Some(Event::ShareLost));
}
