//! Failures on stand-ins: a share that does not answer (design part 9.3; T35-R16, T35-R17), a drive that struggles, a
//! rip or a scan that falls silent (design part 9.3, spec 10.4; T35-R5 to T35-R9, T35-R12), and room made from filed
//! jobs' rips before a job waits for space (design part 9.5; T35-R21 to T35-R26).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;

use common::{
    change_answer, dropping_the_first_kept, file_with_both_subtitles, filed_with_both_subtitles, floor, held_point,
    limits, lose_at_spawn, Client, WAIT,
};
use lazymkv_core::ipc::{Reply, MAKEMKV_STAYS, SHARE_HOLDS_A_FILE};
use lazymkv_core::job::{Event, Failure, FailureClass, Held, NotifyEvent, OutputCause, State, WaitReason};
use lazymkv_core::plan::{staging_bytes_needed, Mode};
use lazymkv_core::record::{JobRecord, TuningCopy};
use lazymkv_core::review_doc::ReviewDoc;
use lazymkv_engine::testkit::{ci_factor, Harness, StepScript};
use lazymkv_engine::StepResult;
use lazymkv_engine::{SHARE_CHECK_MINUTES, SPACE_CHECK_MINUTES, TOOL_CHECK_MINUTES};
use lazymkv_platform::fakes::StallGate;
use lazymkv_platform::Reach;
use lazymkv_tools::makemkv::LISTING_SILENT;
use lazymkv_tools::track_copy::COPY_STALLED;
use lazymkv_tools::{ceiling_passed, Limits};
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

/// PU-3: a scan that prints MSG:3032 and ends early tells the owner that the drive's region is not the disc's.
#[test]
fn a_scan_that_ends_early_after_3032_says_that_the_region_is_wrong() {
    let (h, _c) = watched_over(&[], limits(|_| {}));
    let line = "MSG:3032,0,0,\"Synthetic region line\",\"Synthetic region line\"\n";
    fs::write(h.tools().join("scan-region.txt"), line).unwrap();
    change_responses(&h, "makemkvcon64.json", |responses| {
        for response in responses.iter_mut() {
            if answers(response, "info") && answers(response, "disc:0") {
                *response = json!({"args_contain": ["info", "disc:0"], "stdout": "scan-region.txt"});
            }
        }
    });
    insert(&h);
    let sent = |h: &Harness| h.notifications().into_iter().find(|n| matches!(n.event, NotifyEvent::Failed { .. }));
    h.wait("the failed notification", |h| sent(h).is_some());
    let message = sent(&h).unwrap().message;
    assert!(message.contains("the drive is set to another region than the disc"), "{message}");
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

/// The `failed` notification of the base disc's job that could not be read, with its record's message `why`.
fn read_error_message(why: &str) -> String {
    format!(
        "Synthetic Movie: the drive could not read the whole disc. Clean the disc and put it in again, and I go on \
         where I stopped. If that does not help, try the other drive. Details: {why}"
    )
}

/// T35-R8, spec 10.4: more read errors in a minute than `read_error_rate` mark the drive, with sentence 21 in job.log.
/// The disc's one title is tried once (PU5-R4), so the disc is ejected and the job fails as MediaReadError from Ripping
/// with the `failed` notification's advice.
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
    let why = h.record(&id).message.expect("the failure's message");
    assert_eq!(failed.message, read_error_message(&why));
    assert_eq!(h.ejector().calls(), ["tok0"]);
}

/// T35-R7: a rip that prints no line for `exit_wait_min` before its final message is killed and, with the staging
/// share healthy, is a read failure with sentence 6 in job.log. The disc's one title is tried once (PU5-R4), so the
/// disc is ejected and the job fails as MediaReadError with the message that names the title (PU5-R11).
#[test]
fn a_silent_rip_is_killed_and_fails_as_media_read_error_and_the_disc_is_ejected() {
    let (h, mut c) = watched("movie-direct-hang", limits(|limits| limits.exit_wait = floor()));
    insert(&h);
    let updates = updates_until(&mut c, "Failed");
    let id = id_of(&updates[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Ripping) });
    let message = "title 0 (119 min) could not be read; the disc was ejected; clean it and put it in again";
    assert_eq!(record.message.as_deref(), Some(message));
    let line = format!("{KEY}: the title could not be read (try 1): {RIP_SILENT}");
    assert_eq!(job_log(&h, &id).matches(&line).count(), 1, "{}", job_log(&h, &id));
    assert_eq!(h.ejector().calls(), ["tok0"]);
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

/// T35-R31, T35-R32: a silent scan that Windows cannot end. A second scan would be refused while the old one is there,
/// so the job waits for its end and does not fail; then the disc is scanned again and filed.
#[test]
fn a_scan_that_windows_cannot_end_makes_the_job_wait() {
    let (h, mut c) = watched("movie-direct-scan-hang", limits(|limits| {
        limits.no_line = floor();
        limits.kill_wait = STALL;
    }));
    let stuck = h.cannot_end(&["info", "disc:0"]);
    let host = h.host().clone();
    h.on_spawn(&["info", "disc:0"], move || host.set_running(vec!["makemkvcon64.exe".to_string()]));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingTool")[0]);
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    assert_eq!(h.record(&id).message, Some(format!("{SCAN_SILENT}; {MAKEMKV_STAYS}")));
    let log = job_log(&h, &id);
    assert!(log.contains("ended scan.txt: exit none after ") && log.contains("; it could not be ended"), "{log}");
    assert_eq!(h.timers().pending(), vec![SHARE_CHECK_MINUTES]);
    stuck.free();
    h.host().set_running(Vec::new());
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    updates_until(&mut c, "Filed");
}

/// Rewrites the stand-in's scenario `name` in the tools folder with `change` made to its responses. The engine may be
/// running, so the new text goes to a file beside it that is then renamed over it: a stand-in that reads the scenario
/// meanwhile gets the old file or the new one, never half of one.
fn change_responses(h: &Harness, name: &str, change: impl FnOnce(&mut Vec<Value>)) {
    let path = h.tools().join(name);
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    change(scenario["responses"].as_array_mut().unwrap());
    let partial = path.with_extension("json.partial");
    fs::write(&partial, serde_json::to_vec(&scenario).unwrap()).unwrap();
    fs::rename(&partial, &path).unwrap();
}

/// Whether `response` answers a makemkvcon call whose arguments hold `needle` (`disc:0` for the scan, `disc:9999`
/// for a drive listing).
fn answers(response: &Value, needle: &str) -> bool {
    response["args_contain"].as_array().unwrap().iter().any(|arg| arg == needle)
}

/// Waits for the job of `c`'s first `job_update` to fail, settles, and checks that it failed from Fingerprinted as
/// Unknown with `message`. Returns the job.
fn scan_fails_with(h: &Harness, c: &mut Client, message: &str) -> String {
    let updates = updates_until_any(c, &["Failed", "Filed"]);
    let id = id_of(&updates[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Fingerprinted) });
    assert_eq!(record.message.as_deref(), Some(message));
    id
}

/// Sentence 9, C7: a scan that prints no line on its first run and on its one retry is killed twice the same way, so
/// the job fails as Unknown with sentence 9 and ` twice`. Every scan of `movie-direct-scan-hang` hangs here.
#[test]
fn a_scan_silent_on_both_runs_fails_saying_twice() {
    let (h, mut c) = watched("movie-direct-scan-hang", limits(|limits| {
        limits.no_line = floor();
        limits.scan = floor() * 5;
    }));
    change_responses(&h, "makemkvcon64.json", |responses| {
        responses.retain(|response| !answers(response, "disc:0") || response.get("hang_after_line").is_some());
    });
    insert(&h);
    let twice = format!("{SCAN_SILENT} twice");
    assert_eq!(twice, "the scan printed no line for stall_timeout_s and was killed twice");
    let id = scan_fails_with(&h, &mut c, &twice);
    let retry = format!("scan.txt: {SCAN_SILENT}; the drives are listed and the disc scanned once more");
    assert_eq!(job_log(&h, &id).matches(&retry).count(), 1, "{}", job_log(&h, &id));
}

/// Sentence 9, C7: a scan silent on its first run whose retry prints a line often but passes the scan's own limit is
/// killed another way, so the message is the second kill's sentence and `, after one retry`. The retry's gap between
/// lines is a tenth of `no_line`, and the scan's limit is twice `no_line`, well before its last line.
#[test]
fn a_scan_killed_another_way_on_its_retry_fails_saying_after_one_retry() {
    let (h, mut c) = watched("movie-direct-scan-hang", limits(|limits| {
        limits.no_line = floor();
        limits.scan = floor() * 2;
    }));
    let gap = u64::try_from((floor() / 10).as_millis()).unwrap();
    let filler = "MSG:1004,0,0,\"Synthetic debug line\",\"Synthetic debug line\"\n";
    fs::write(h.tools().join("scan-slow.txt"), filler.repeat(60)).unwrap();
    let pauses: Vec<Value> = (1..60).map(|line| json!({"after_line": line, "ms": gap})).collect();
    change_responses(&h, "makemkvcon64.json", |responses| {
        for response in responses.iter_mut() {
            if answers(response, "disc:0") && response.get("hang_after_line").is_none() {
                *response = json!({"args_contain": ["info", "disc:0"], "stdout": "scan-slow.txt", "pauses": pauses});
            }
        }
    });
    insert(&h);
    let past = "the scan did not finish within scan_timeout_min and was killed";
    scan_fails_with(&h, &mut c, &format!("{past}, after one retry"));
}

/// C8, T35-R9: the job's drive listing prints no line, so it is killed after `no_line` and the job fails as Unknown
/// from Fingerprinted with sentence 10. The listings of the engine's start have run by then; only the job's hangs.
#[test]
fn a_silent_drive_listing_fails_the_job_with_sentence_10() {
    let (h, mut c) = watched_over(&[], limits(|limits| limits.no_line = floor()));
    h.settle();
    change_responses(&h, "makemkvcon64.json", |responses| {
        for response in responses.iter_mut().filter(|response| answers(response, "disc:9999")) {
            response["hang_after_line"] = json!(0);
        }
    });
    insert(&h);
    let silent = "makemkvcon printed no line of the drive listing for stall_timeout_s and was killed";
    let id = scan_fails_with(&h, &mut c, silent);
    assert!(h.job_dir(&id).join("drive-list.txt").is_file());
    let scans = h.spawns().iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "disc:0")).count();
    assert_eq!(scans, 0, "no scan ran after the silent listing");
}

/// T35-R12: the mark of a struggling drive goes when its step is cancelled; the next `job_update` shows it cleared.
#[test]
fn the_mark_is_cleared_when_the_rip_is_cancelled() {
    // The hanging rip makes no progress, so the 100 ms stall marks it; its silence ends it only after 10 s or more.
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
    let loss = lose_at_spawn(&h, &common::REMUX);
    insert(&h);
    loss.lose(&h, &library);
    let message = format!("{COPY_STALLED}; {}", unanswered(&library));
    let failed = Event::RemuxFailed { failure: SHARE_LOST };
    waits_for_the_share(&h, &mut c, State::Remuxing, failed, &message);
}

/// FM-R13: `ffmpeg` says every two seconds how far it is, also while the share takes nothing. So a copy whose file does
/// not grow is killed though its lines keep coming, and then the library root is asked.
#[test]
fn a_copy_that_stands_still_waits_for_the_share() {
    let (h, mut c) = watched_over(&[], limits(|limits| limits.no_line = floor()));
    // One block every 100 ms, for half as long again as the limit.
    let count = 30 * ci_factor() as usize;
    let block = "bitrate=N/A\ntotal_size=500\nout_time=N/A\nprogress=continue\n";
    fs::write(h.tools().join("still.txt"), block.repeat(count)).unwrap();
    let pauses: Vec<Value> = (1..count).map(|at| json!({"after_line": at * 4, "ms": 100})).collect();
    change_answer(&h, "ffmpeg-files.json", &common::REMUX, |remux| {
        remux["stdout"] = json!("still.txt");
        remux["pauses"] = json!(pauses);
        remux["hang_after_line"] = json!(count * 4);
    });
    let library = root(h.library());
    let loss = lose_at_spawn(&h, &common::REMUX);
    insert(&h);
    loss.lose(&h, &library);
    let message = format!("{COPY_STALLED}; {}", unanswered(&library));
    let failed = Event::RemuxFailed { failure: SHARE_LOST };
    let id = waits_for_the_share(&h, &mut c, State::Remuxing, failed, &message);
    let said = fs::read_to_string(h.job_dir(&id).join("t00-00800").join("remux-ffmpeg.txt")).unwrap();
    assert!((1..count * 4).contains(&said.lines().count()), "the lines had ended before the copy was killed");
}

/// T35-R14: the same stalled remux with both shares answering fails as Unknown with sentence 11 alone.
#[test]
fn a_remux_that_stalls_with_the_shares_healthy_fails_as_unknown() {
    let (h, mut c) = watched("movie-direct-remux-hang", limits(|limits| limits.no_line = floor()));
    insert(&h);
    fails_as_unknown(&h, &mut c, State::Remuxing, COPY_STALLED);
}

/// FM-R14, T35-R14: step 10's subtitle copy has the ceiling of a packet listing, the longer of `exit_wait_min` and the
/// title's length. A copy killed there while the staging share stops answering waits in AwaitingShare to return to
/// Inspecting. In the scan that the step reads the film's two hours are made one second, or the test would last as
/// long.
#[test]
fn a_subtitle_copy_past_its_ceiling_with_staging_lost_waits_in_awaiting_share() {
    let variants = ["movie-direct-two-subs", "movie-direct-two-subs-extract-hang"];
    let (h, mut c) = watched_over(&variants, limits(|limits| limits.exit_wait = floor()));
    let scan = h.job_dir(&format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase())).join("scan.txt");
    h.on_spawn(&["-show_streams"], move || {
        let text = fs::read_to_string(&scan).unwrap();
        assert!(text.contains(r#"TINFO:0,9,0,"1:59:10""#), "{text}");
        fs::write(&scan, text.replace(r#"TINFO:0,9,0,"1:59:10""#, r#"TINFO:0,9,0,"0:00:01""#)).unwrap();
    });
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &["pipe:1", ".mks"]);
    insert(&h);
    loss.lose(&h, &staging);
    let message = format!("{}; {}", ceiling_passed(Path::new("ffmpeg"), floor()), unanswered(&staging));
    let failed = Event::DecisionFailed { failure: SHARE_LOST };
    waits_for_the_share(&h, &mut c, State::Inspecting, failed, &message);
}

/// FM-R9: `ffmpeg` ends with 0 after a read error in the middle of the rip, and its file and its report look whole. The
/// decision fails, or waits for the share while staging does not answer, and nothing of the half file is read.
#[test]
fn subtitles_cut_short_decide_nothing() {
    let nothing_is_read = |h: &Harness| {
        let reads = h.spawns().into_iter().filter(|spawn| {
            let is_reader = spawn.program.file_stem().is_some_and(|stem| stem == "lazymkv-ocr");
            is_reader || spawn.args.iter().any(|arg| arg == "-select_streams")
        });
        assert_eq!(reads.map(|spawn| spawn.args).collect::<Vec<_>>(), Vec::<Vec<String>>::new());
    };
    let cut_short = || {
        let (h, c) = watched_over(&["movie-direct-two-subs"], limits(|_| {}));
        let path = h.tools().join("evidence-report.txt");
        let report = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("[in#0/matroska,webm @ 0x1] [error] Read error\n{report}")).unwrap();
        (h, c)
    };
    let said = "ffmpeg could not read the rip to its end (Read error)";

    let (h, mut c) = cut_short();
    insert(&h);
    fails_as_unknown(&h, &mut c, State::Inspecting, said);
    nothing_is_read(&h);

    let (h, mut c) = cut_short();
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &["pipe:1", ".mks"]);
    insert(&h);
    loss.lose(&h, &staging);
    let failed = Event::DecisionFailed { failure: SHARE_LOST };
    let message = format!("{said}; {}", unanswered(&staging));
    waits_for_the_share(&h, &mut c, State::Inspecting, failed, &message);
    nothing_is_read(&h);
}

/// T35-R14: the read of the partial file's header fails while the library share stops answering, so VerifyFile in
/// Remuxing waits in AwaitingShare to return to Remuxing (ruling T35-E10's scenario).
#[test]
fn a_partial_files_check_with_the_library_lost_waits_in_awaiting_share() {
    let (h, mut c) = watched("movie-direct-partial-ident-error", limits(|_| {}));
    let library = root(h.library());
    let loss = lose_at_spawn(&h, &common::FILE_HEADER);
    insert(&h);
    loss.lose(&h, &library);
    let message = format!("the finished file: ffprobe exited with code 1; {}", unanswered(&library));
    let failed = Event::FileVerifyFailed { failure: SHARE_LOST };
    waits_for_the_share(&h, &mut c, State::Remuxing, failed, &message);
}

/// FM-R9, FM-R18: `ffprobe` ends with 0 after a read error in the middle of a file. A piece that was listed so far is
/// a failed read, never a difference. It is the rip's or the finished file's, so the staging root or the library root
/// is asked, and that one alone: the job waits for that share, and fails while it answers, whatever the other one does.
/// The rip's file name may hold the disc's name, so the sentence does not.
#[test]
fn a_listing_cut_short_waits_for_the_share() {
    for (needles, file) in [(common::RIP_LISTED, "the rip"), (common::FILE_LISTED, "the finished file")] {
        let cut_short = || {
            let (h, c) = watched_over(&[], limits(|_| {}));
            fs::write(h.tools().join("read-error.txt"), "[matroska,webm @ 0x1] Read error\n").unwrap();
            // Fewer packets than the other file's: this must not count.
            let packets = fs::read_to_string(h.tools().join("packets.csv")).unwrap();
            let cut: Vec<&str> = packets.lines().filter(|line| !line.starts_with("1,0,")).collect();
            fs::write(h.tools().join("cut.csv"), cut.join("\n")).unwrap();
            let answer = json!({"args_contain": needles, "stdout": "cut.csv", "stderr": "read-error.txt"});
            common::answer_first(&h, "ffprobe-files.json", answer);
            (h, c)
        };
        let said = format!("ffprobe could not read {file} to its end (Read error)");

        let (h, mut c) = cut_short();
        insert(&h);
        fails_as_unknown(&h, &mut c, State::Remuxing, &said);

        let of_the_rip = needles == common::RIP_LISTED;
        let (h, mut c) = cut_short();
        let other = root(if of_the_rip { h.library() } else { h.staging() });
        let loss = lose_at_spawn(&h, &needles);
        insert(&h);
        loss.lose(&h, &other);
        fails_as_unknown(&h, &mut c, State::Remuxing, &said);

        let (h, mut c) = cut_short();
        let lost = root(if of_the_rip { h.staging() } else { h.library() });
        let loss = lose_at_spawn(&h, &needles);
        insert(&h);
        loss.lose(&h, &lost);
        let failed = Event::FileVerifyFailed { failure: SHARE_LOST };
        let id = waits_for_the_share(&h, &mut c, State::Remuxing, failed, &format!("{said}; {}", unanswered(&lost)));
        assert!(films_under(h.library()).is_empty());
        h.shares().set_reach(&lost, Reach::Reachable);
        retried_to_filed(&h, &id);
        assert_eq!(common::remuxes_run(&h).len(), 2, "the film is copied again");
    }
}

/// FM-R20: a difference may be the work of a share that went away, the rip's as well as the library's. So both are
/// asked before the job fails for it.
#[test]
fn a_difference_while_a_share_is_lost_waits() {
    for of_the_rip in [true, false] {
        let (h, mut c) = watched("movie-direct-copy-differs", limits(|_| {}));
        let lost = root(if of_the_rip { h.staging() } else { h.library() });
        let loss = lose_at_spawn(&h, &common::FILE_LISTED);
        insert(&h);
        loss.lose(&h, &lost);
        let failed = Event::FileVerifyFailed { failure: SHARE_LOST };
        let difference = "the finished file differs from the rip: track 2 (audio): the packets at 0:00:00 differ";
        waits_for_the_share(&h, &mut c, State::Remuxing, failed, &format!("{difference}; {}", unanswered(&lost)));
    }
}

/// FM-R16: a hole that FFmpeg met in the rip is a failed read of the rip, so the staging root is asked.
#[test]
fn a_hole_in_the_rip_with_staging_lost_waits_in_awaiting_share() {
    let (h, mut c) = watched_over(&[], limits(|_| {}));
    let path = h.tools().join("copy-report.txt");
    let hole = "[matroska,webm @ 0x1] [error] 0x00 at pos 9 (0x9) invalid as first byte of an EBML number";
    fs::write(&path, format!("{hole}\n{}", fs::read_to_string(&path).unwrap())).unwrap();
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &common::FILE_HEADER);
    insert(&h);
    loss.lose(&h, &staging);
    let updates = updates_until_any(&mut c, &["AwaitingShare", "Failed", "Filed"]);
    let id = id_of(&updates[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Remuxing) });
    let message = record.message.unwrap();
    assert!(message.starts_with("ffmpeg could not read a part of the rip ("), "{message}");
    assert!(message.ends_with(&unanswered(&staging)), "{message}");
}

/// FM-R35: a rip that lacks something by MakeMKV's numbers may have been cut short by its share, so the staging root is
/// asked, and that one alone: the job fails while it answers, whatever the library's does.
#[test]
fn a_rip_that_lacks_a_part_asks_for_the_staging_share() {
    let said = "the rip lacks a part of track 1 (video): MakeMKV wrote 1001 packets, ffmpeg could read 1000; the rip \
                lacks a part of track 2 (audio): MakeMKV wrote 1001 packets, ffmpeg could read 1000. Retry copies the \
                same rip once more: if the numbers stay the same, the disc has to be ripped again";
    for of_the_rip in [true, false] {
        let (h, mut c) = watched_over(&[], limits(|_| {}));
        common::with_makemkvs_numbers(&h, common::RAW_HEADER, 1001, 4_000_000);
        let lost = root(if of_the_rip { h.staging() } else { h.library() });
        let loss = lose_at_spawn(&h, &common::FILE_HEADER);
        insert(&h);
        loss.lose(&h, &lost);
        if of_the_rip {
            let failed = Event::FileVerifyFailed { failure: SHARE_LOST };
            waits_for_the_share(&h, &mut c, State::Remuxing, failed, &format!("{said}; {}", unanswered(&lost)));
        } else {
            fails_as_unknown(&h, &mut c, State::Remuxing, said);
        }
    }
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
    let id = fails_as_unknown(&h, &mut c, State::Remuxing, "ffmpeg exited with code 1");
    let unknown = Failure { class: FailureClass::Unknown, output: None };
    assert_eq!(last_event(&h, &id), Some(Event::RemuxFailed { failure: unknown }));
}

/// T35-R14 (ruling T35-E10): the title's own header read in Ripping fails while the staging share stops answering, so
/// the rip waits in AwaitingShare to return to Ripping; no verification failure is counted and no disc is ejected.
#[test]
fn a_header_read_that_fails_in_ripping_with_staging_lost_waits_in_awaiting_share() {
    let (h, mut c) = watched("movie-direct-ident-error", limits(|_| {}));
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &["stream_disposition", "title_t00.mkv"]);
    insert(&h);
    loss.lose(&h, &staging);
    let message = format!("ffprobe exited with code 1; {}", unanswered(&staging));
    let failed = Event::TitleRipFailed { failure: SHARE_LOST };
    let id = waits_for_the_share(&h, &mut c, State::Ripping, failed, &message);
    assert_eq!(h.record(&id).titles[0].verify_failures, 0);
    assert!(h.ejector().calls().is_empty(), "{:?}", h.ejector().calls());
}

/// OR-5 of 2026-12-14 (AC-4 of phase 3's acceptance): a title MakeMKV fails itself while the staging share stops
/// answering waits in AwaitingShare to return to Ripping, and its message says the share does not answer: MakeMKV's
/// verdict, `; ` and sentence 13. The rip's `exit_code` 1 is the write-error stand-in's.
#[test]
fn a_title_makemkv_failed_with_staging_lost_waits_saying_the_share_does_not_answer() {
    let (h, mut c) = watched("movie-direct-write-error", limits(|_| {}));
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &["mkv", "disc:0", KEY]);
    insert(&h);
    loss.lose(&h, &staging);
    let message = format!("MakeMKV reported the title failed (exit code 1); {}", unanswered(&staging));
    let failed = Event::TitleRipFailed { failure: SHARE_LOST };
    waits_for_the_share(&h, &mut c, State::Ripping, failed, &message);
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

/// A harness over the base scenario and each of `variants`, with the staging root not answering (`gone`), and a client
/// that has read its snapshot; the disc is inserted and the job waits in AwaitingShare to return to Planned. Returns
/// the harness, the client and the job.
fn waiting_for_the_share(variants: &[&str]) -> (Harness, Client, String) {
    let (h, mut c) = watched_over(variants, limits(|_| {}));
    h.shares().set_reach(&root(h.staging()), Reach::Unreachable("gone".to_string()));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingShare")[0]);
    h.settle();
    let planned = State::Planned { mode: Mode::Direct };
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(planned) });
    (h, c, id)
}

/// Waits until a timed check has armed the job's next timer, so the pending timers are `pending`, then settles. Call it
/// right after a `fire_lasting`, which takes the fired timers out at once.
fn armed_again(h: &Harness, pending: &[u32]) {
    h.wait("the next timed check's timer", |h| h.timers().pending() == pending);
    h.settle();
}

/// T35-R18: a job waiting for the share is checked by the engine a minute later; once the share answers, the check
/// returns the job, which is filed with no request from any client. The notifications hold `waiting`, then `resumed`.
#[test]
fn a_job_waiting_for_the_share_returns_by_itself_when_the_share_is_back() {
    let (h, mut c, id) = waiting_for_the_share(&[]);
    assert_eq!(h.timers().pending(), vec![SHARE_CHECK_MINUTES]);
    h.shares().set_reach(&root(h.staging()), Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    // `push` fails the test on any reply line: the client sent nothing, and the timed check answers no one.
    updates_until(&mut c, "Filed");
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::ShareBack)));
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|n| n.event).collect();
    let waiting = sent.iter().position(|e| *e == NotifyEvent::Waiting { reason: WaitReason::Share });
    let resumed = sent.iter().position(|e| *e == NotifyEvent::Resumed);
    assert!(waiting.is_some() && resumed.is_some() && waiting < resumed, "{sent:?}");
}

/// T35-R18: a timed check that finds the share still down leaves the job waiting and arms the next one-minute check.
#[test]
fn a_share_still_down_keeps_the_job_waiting_and_arms_the_next_check() {
    let (h, _c, id) = waiting_for_the_share(&[]);
    let staging = root(h.staging());
    let lines = h.transitions(&id).len();
    let before = h.shares().reaches(&staging);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    armed_again(&h, &[SHARE_CHECK_MINUTES]);
    assert!(h.shares().reaches(&staging) > before, "the timed check did not ask the share");
    assert_eq!(h.state_of(&id), "AwaitingShare");
    assert_eq!(h.transitions(&id).len(), lines);
}

/// A harness whose staging root has 1 byte free, with the job waiting in AwaitingSpace and its ten-minute timer
/// pending; returns the harness, the client and the job.
fn waiting_for_space() -> (Harness, Client, String) {
    let (h, mut c) = watched_over(&[], limits(|_| {}));
    h.shares().set_free(&root(h.staging()), 1);
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingSpace")[0]);
    h.settle();
    assert_eq!(h.timers().pending(), vec![SPACE_CHECK_MINUTES]);
    (h, c, id)
}

/// Design part 9.4: the end of a cleanup pass checks every job in AwaitingSpace at once, with no timer fired.
#[test]
fn a_job_waiting_for_space_is_checked_after_a_cleanup_pass() {
    let (h, mut c, id) = waiting_for_space();
    h.shares().set_free(&root(h.staging()), u64::MAX);
    h.run_cleanup();
    updates_until(&mut c, "Filed");
    h.settle();
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::SpaceFreed)));
    assert_eq!(h.timers().pending(), vec![SPACE_CHECK_MINUTES], "the ten-minute timer did not fire");
}

/// T35-R18: a job waiting for space is checked every ten minutes.
#[test]
fn a_job_waiting_for_space_is_checked_every_ten_minutes() {
    let (h, mut c, id) = waiting_for_space();
    h.shares().set_free(&root(h.staging()), u64::MAX);
    h.timers().fire_lasting(SPACE_CHECK_MINUTES);
    updates_until(&mut c, "Filed");
    h.settle();
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::SpaceFreed)));
}

/// T35-R18: a job waiting for `makemkvcon`, which was moved aside, is checked hourly; once the tool is back the check
/// returns the job and it goes on.
#[test]
fn a_job_waiting_for_a_tool_is_checked_hourly() {
    let (h, mut c) = watched_over(&[], limits(|_| {}));
    let stored: Value = serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    let tool = PathBuf::from(stored["tool_paths"]["makemkvcon"].as_str().unwrap());
    let aside = tool.with_extension("aside");
    fs::rename(&tool, &aside).unwrap();
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingTool")[0]);
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    assert_eq!(h.timers().pending(), vec![TOOL_CHECK_MINUTES]);
    fs::rename(&aside, &tool).unwrap();
    h.timers().fire_lasting(TOOL_CHECK_MINUTES);
    updates_until(&mut c, "Filed");
    h.settle();
    assert!(h.transitions(&id).iter().any(|line| matches!(line.event, Some(Event::ToolFound { .. }))));
}

/// A harness over the base scenario and `movie-direct-licence-update`, not started again, and a client that has read
/// its snapshot; the disc is inserted. With no restart the engine's start used listing 1 and the job's own listing
/// listing 2, both the old version, so only the next check (listing 3) sees the change.
fn waiting_for_makemkv() -> (Harness, Client) {
    let scenarios = ["movie-direct", "movie-direct-licence-update"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, json!({}));
    let mut c = Client::open(&h);
    c.snapshot();
    insert(&h);
    (h, c)
}

/// T35-R18: a job waiting for MakeMKV is checked hourly; the check lists the drives, sees the version change
/// (listing 3 of the variant) and MakeMkvChanged returns the job.
#[test]
fn a_job_waiting_for_makemkv_is_checked_hourly() {
    let (h, mut c) = waiting_for_makemkv();
    let id = id_of(&updates_until(&mut c, "AwaitingMakeMkv")[0]);
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingMakeMkv", "the job returned before any check");
    assert_eq!(h.timers().pending(), vec![TOOL_CHECK_MINUTES]);
    h.timers().fire_lasting(TOOL_CHECK_MINUTES);
    c.until_state(Some(&id), "Fingerprinted");
    h.settle();
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::MakeMkvChanged)));
}

/// SU-R4: MakeMKV and its key pass at every hourly look, and nothing changed. So the disc is not read again, hour
/// after hour, and nobody gets a message. A key that is entered wakes it.
#[test]
fn the_hourly_look_wakes_nothing_without_a_change() {
    let (h, mut c) = watched("movie-direct-licence", limits(|_| {}));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingMakeMkv")[0]);
    h.settle();
    let (lines, sent) = (h.transitions(&id).len(), h.notifications().len());
    for _ in 0..3 {
        h.timers().fire_lasting(TOOL_CHECK_MINUTES);
        armed_again(&h, &[TOOL_CHECK_MINUTES]);
        assert_eq!(h.state_of(&id), "AwaitingMakeMkv");
    }
    assert_eq!((h.transitions(&id).len(), h.notifications().len()), (lines, sent));
    h.host().set_app_key("T-made-up");
    h.timers().fire_lasting(TOOL_CHECK_MINUTES);
    c.until_state(Some(&id), "Fingerprinted");
    let returns = |h: &Harness| {
        h.transitions(&id).iter().filter(|line| line.event == Some(Event::MakeMkvChanged)).count()
    };
    h.wait("the wait after the scan", |h| h.state_of(&id) == "AwaitingMakeMkv");
    h.settle();
    assert_eq!(returns(&h), 1);
    // The scan's own listing knew the key too, so it is nothing new at the next look.
    h.timers().fire_lasting(TOOL_CHECK_MINUTES);
    armed_again(&h, &[TOOL_CHECK_MINUTES]);
    assert_eq!((h.state_of(&id).as_str(), returns(&h)), ("AwaitingMakeMkv", 1));
}

/// A disc's listing that was killed for silence before MakeMKV spoke of the trial does not say that the trial is over.
/// So the next whole listing brings no news, and the disc that waits is not read again.
#[test]
fn a_listing_that_was_cut_short_says_nothing_of_the_trial() {
    let scenarios = ["movie-direct", "movie-direct-licence"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, json!({}));
    let drive = |index: u32| {
        format!("DRV:{index},2,999,12,\"BD-RE SYNTHETIC DRIVE 1.00\",\"SYNTHETIC_MOVIE\",\"tok{index}\"\n")
    };
    let trial = "MSG:5050,0,0,\"Synthetic word about the trial\",\"Synthetic word about the trial\"\n";
    let list = h.tools().join("drive-list.txt");
    let listing = fs::read_to_string(&list).unwrap();
    let lines: Vec<&str> = listing.split_inclusive('\n').collect();
    let whole = format!("{}{trial}{}{}{}", lines[0], drive(0), drive(1), lines[lines.len() - 1]);
    fs::write(&list, whole).unwrap();
    // The checks at the two starts and the first disc's listing are whole; the second disc's ends after its first line.
    change_responses(&h, "makemkvcon64.json", |responses| {
        let at = responses.iter().position(|response| answers(response, "disc:9999")).unwrap();
        let good = responses[at].clone();
        let mut silent = good.clone();
        silent["hang_after_line"] = json!(1);
        responses.splice(at..=at, [good.clone(), good.clone(), good.clone(), silent, good]);
    });
    h.set_limits(limits(|limits| limits.no_line = floor()));
    h.restart();
    let mut c = Client::open(&h);
    assert_eq!(c.snapshot()["selftest"]["checks"][1]["code"], json!("trial"));
    insert(&h);
    let waits = id_of(&updates_until(&mut c, "AwaitingMakeMkv")[0]);
    h.settle();
    h.insert("tok1", "disc-b");
    h.deliver();
    let silent = common::job_of(&h, "disc-b");
    h.wait("the listing is killed", |h| h.state_of(&silent) == "Failed");
    assert_eq!(h.record(&silent).message.as_deref(), Some(LISTING_SILENT));
    let result = c.ok("run_selftest", json!({"names": ["makemkv_key"]}));
    assert_eq!(result["checks"][1]["code"], json!("trial"));
    h.settle();
    assert_eq!(h.state_of(&waits), "AwaitingMakeMkv");
    assert!(!h.transitions(&waits).iter().any(|line| line.event == Some(Event::MakeMkvChanged)), "nothing began");
}

/// Review Focus 1, T35-R19: a share that answers `reach` but refuses every write. Each timed check returns the job,
/// whose rip fails with a write error at once, so it waits again before any step succeeds; each such return doubles
/// the next check's minutes: 2, then 4.
#[test]
fn a_job_that_waits_again_right_after_its_return_is_checked_half_as_often() {
    let (h, mut c) = watched("movie-direct-write-error", limits(|_| {}));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingShare")[0]);
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    assert_eq!(h.timers().pending(), vec![1]);
    for (fired, next) in [(1, 2), (2, 4)] {
        h.timers().fire_lasting(fired);
        c.until_state(Some(&id), "Ripping");
        c.until_state(Some(&id), "AwaitingShare");
        armed_again(&h, &[next]);
        assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    }
}

/// T35-R19: a step that succeeds starts the count again. The timed check returns the job to Planned, its CheckSpace
/// succeeds, and its rip's write error makes it wait again: the next check comes after one minute, not two.
#[test]
fn a_step_that_succeeds_starts_the_count_again() {
    let (h, mut c, id) = waiting_for_the_share(&["movie-direct-write-error"]);
    assert_eq!(h.timers().pending(), vec![1]);
    h.shares().set_reach(&root(h.staging()), Reach::Reachable);
    h.timers().fire_lasting(1);
    c.until_state(Some(&id), "Ripping");
    c.until_state(Some(&id), "AwaitingShare");
    armed_again(&h, &[1]);
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
}

/// T35-R18: a timer of an earlier wait does nothing. The job waits, `retry` returns it, it waits again; the two
/// one-minute timers fire together, and only the second wait's runs a check: it asks the share as often as one check
/// alone does, and arms one timer.
#[test]
fn a_timer_of_an_earlier_wait_does_nothing() {
    let (h, mut c, id) = waiting_for_the_share(&["movie-direct-write-error"]);
    let staging = root(h.staging());
    h.shares().set_reach(&staging, Reach::Reachable);
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Ripping");
    c.until_state(Some(&id), "AwaitingShare");
    h.settle();
    assert_eq!(h.timers().pending(), vec![1, 1]);
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    let before = h.shares().reaches(&staging);
    h.timers().fire_lasting(1);
    armed_again(&h, &[1]);
    let both = h.shares().reaches(&staging) - before;
    let before = h.shares().reaches(&staging);
    h.timers().fire_lasting(1);
    armed_again(&h, &[1]);
    let one = h.shares().reaches(&staging) - before;
    assert!(one > 0);
    assert_eq!(both, one, "the earlier wait's timer ran a check");
    assert_eq!(h.state_of(&id), "AwaitingShare");
}

/// T35-R18: a timed check answers no client: after it ran, the next line a connected client reads that is not a push
/// is the reply to its own request.
#[test]
fn a_timed_check_answers_no_client() {
    let (h, mut c, _id) = waiting_for_the_share(&[]);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    armed_again(&h, &[SHARE_CHECK_MINUTES]);
    let sent = c.send("retry", json!({"job": "no-such-job"}));
    match c.reply_to(sent).1 {
        Reply::Error { id, .. } => assert_eq!(id, Some(sent)),
        other => panic!("unexpected {other:?}"),
    }
}

/// A scripted step's result: `event`, with no message.
fn scripted(event: Event) -> StepScript {
    StepScript::Result(StepResult { event: Some(event), message: None })
}

/// T35-R19 (fix round 1): a timed check's return that waits for the disc-phase token is counted once, when the job
/// really returns. Job B waits for the share to return to Planned; job A then holds the token in a rip that hangs.
/// Three timed checks find the share back and B's return waits in the token's queue: B keeps a one-minute timer, so
/// nothing is counted yet. Once A is cancelled B returns, its CheckSpace loses the share again, and its next check
/// comes after 2 minutes: one return counted, not three.
#[test]
fn a_return_that_waits_for_the_token_is_counted_once() {
    let plan = || scripted(Event::PlanDone { mode: Mode::Direct });
    let script = vec![
        ("RunScan", scripted(Event::ScanDone)),
        ("RunScan", scripted(Event::ScanDone)),
        ("Plan", plan()),
        ("Plan", plan()),
        ("CheckSpace", scripted(Event::ShareLost)),
        ("CheckSpace", scripted(Event::SpaceOk)),
        ("CheckSpace", scripted(Event::ShareLost)),
        ("RipTitle", StepScript::Hang),
    ];
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let h = Harness::new_scripted(script, settings);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok1", "disc-b");
    let b = format!("{}-1", h.fingerprint("disc-b").to_ascii_lowercase());
    c.until_state(Some(&b), "AwaitingShare");
    h.insert("tok0", "disc-a");
    let a = format!("{}-1", h.fingerprint("disc-a").to_ascii_lowercase());
    h.wait("A's rip", |h| h.steps().calls().iter().any(|call| call == "RipTitle"));
    h.settle();
    assert_eq!(h.timers().pending(), vec![1]);
    for _ in 0..3 {
        h.timers().fire_lasting(1);
        armed_again(&h, &[1]);
        assert_eq!(h.state_of(&b), "AwaitingShare");
    }
    c.ok("cancel", json!({"job": a}));
    c.until_state(Some(&b), "Planned");
    c.until_state(Some(&b), "AwaitingShare");
    h.settle();
    // The last one-minute timer, whose round B's return used up, and B's new timer.
    assert_eq!(h.timers().pending(), vec![1, 2]);
    let backs = h.transitions(&b).iter().filter(|line| line.event == Some(Event::ShareBack)).count();
    assert_eq!(backs, 1);
}

/// Fix round 1: a timed check whose thread panics (here the drive listing's spawn) writes `a check panicked: <text>`
/// and still arms the job's next timer, whose check then returns the job.
#[test]
fn a_timed_check_that_panics_still_arms_the_next_check() {
    let (h, mut c) = waiting_for_makemkv();
    let id = id_of(&updates_until(&mut c, "AwaitingMakeMkv")[0]);
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingMakeMkv", "the job returned before any check");
    assert_eq!(h.timers().pending(), vec![TOOL_CHECK_MINUTES]);
    h.on_spawn(&["info", "disc:9999"], || panic!("a stand-in panic"));
    h.timers().fire_lasting(TOOL_CHECK_MINUTES);
    armed_again(&h, &[TOOL_CHECK_MINUTES]);
    assert!(h.engine_log().contains("a check panicked: a stand-in panic"), "{}", h.engine_log());
    assert_eq!(h.state_of(&id), "AwaitingMakeMkv");
    h.timers().fire_lasting(TOOL_CHECK_MINUTES);
    c.until_state(Some(&id), "Fingerprinted");
    h.settle();
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::MakeMkvChanged)));
}

/// T35-R20: an ffmpeg below its minimum lets the disc phase finish: the title is ripped, the disc is ejected, and the
/// job waits in AwaitingTool to return to Inspecting with sentence 16 for ffmpeg.
#[test]
fn an_old_ffmpeg_lets_the_disc_phase_finish_and_holds_the_file_phase() {
    let (h, mut c) = watched_over(&["movie-direct-two-audio", "movie-direct-old-ffmpeg"], limits(|_| {}));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingTool")[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingTool { return_to: Box::new(State::Inspecting) });
    assert_eq!(record.message.as_deref(), Some("ffmpeg is version 6.1, below the minimum 7.0"));
    assert!(h.transitions(&id).iter().any(|line| line.new.as_str() == "Ejected"), "the disc was not ejected");
    assert!(h.job_dir(&id).join("ffmpeg-version.txt").is_file(), "the version run was not recorded");
}

/// T35-R20: a tool whose version cannot be read is not below its minimum, so it holds no job.
#[test]
fn a_tool_whose_version_cannot_be_read_holds_no_job() {
    let (h, mut c) = watched_over(&[], limits(|_| {}));
    for tool in ["ffprobe", "ffmpeg"] {
        fs::write(h.tools().join(format!("{tool}-version.txt")), "a made-up build with no version line\n").unwrap();
    }
    insert(&h);
    let updates = updates_until_any(&mut c, &["Filed", "AwaitingTool"]);
    assert_eq!(updates.last().unwrap()["state"]["state"], json!("Filed"), "{updates:?}");
}

/// The version runs among the harness's spawns, as (tool, count), for the two judged tools.
fn version_runs(h: &Harness) -> Vec<(String, usize)> {
    let spawns = h.spawns();
    ["ffprobe", "ffmpeg"]
        .into_iter()
        .map(|tool| {
            let runs = spawns.iter().filter(|spawn| {
                spawn.program.file_stem().is_some_and(|stem| stem == tool)
                    && spawn.args.iter().any(|arg| arg == "-version")
            });
            (tool.to_string(), runs.count())
        })
        .collect()
}

/// T35-R20: a tool file is judged once per engine run. Two jobs run every step of a film that needs a judged tool, and
/// the spawns hold one version run of each.
#[test]
fn a_tool_is_judged_once_per_engine_run() {
    let (h, mut c) = watched_over(&["movie-direct-two-audio"], limits(|_| {}));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "Filed")[0]);
    for film in films_under(h.library()) {
        fs::remove_file(film).unwrap();
    }
    c.ok("rip_again", json!({"job": id}));
    h.remove("tok0");
    insert(&h);
    let second = id.replace("-1", "-2");
    c.until_state(Some(&second), "Filed");
    let judged = [("ffprobe", 1), ("ffmpeg", 1)].map(|(tool, runs)| (tool.to_string(), runs));
    assert_eq!(version_runs(&h), judged);
}

/// T35-R20: a job held for a tool below its minimum returns once a check finds the tool new enough. The tool file is
/// the same; only its stand-in's answer changes, as the base scenario's version lines are put back in the tools
/// folder. The re-check runs the version again, so `retry` gives ToolFound and the job is filed.
#[test]
fn the_check_returns_a_held_job_once_the_tool_is_new_enough() {
    let (h, mut c) = watched("movie-direct-old-tools", limits(|_| {}));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingTool")[0]);
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    let lines = h.transitions(&id).len();
    c.ok("retry", json!({"job": id}));
    h.settle();
    assert_eq!(h.transitions(&id).len(), lines, "a retry returned the job while the tool was still too old");
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct");
    for tool in ["ffprobe", "ffmpeg"] {
        let name = format!("{tool}-version.txt");
        fs::copy(base.join(&name), h.tools().join(&name)).unwrap();
    }
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
    h.settle();
    assert!(h.transitions(&id).iter().any(|line| matches!(line.event, Some(Event::ToolFound { .. }))));
}

/// The probe runs among the harness's spawns.
fn probe_runs(h: &Harness) -> usize {
    h.spawns().iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "-show_streams")).count()
}

/// T35-R20 (fix round 1): an ffmpeg below its minimum holds the job in Inspecting's ExtractSubtitleEvidence. A timed
/// check runs ffmpeg's version again and, while it is still old, leaves the job waiting: no second probe and no
/// `resumed`. Once ffmpeg's answer is new enough, the next check returns the job and it is filed.
#[test]
fn a_job_held_for_an_old_ffmpeg_stays_until_a_check_finds_it_new_enough() {
    let (h, mut c) = watched_over(&["movie-direct-two-audio", "movie-direct-old-ffmpeg"], limits(|_| {}));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingTool")[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingTool { return_to: Box::new(State::Inspecting) });
    assert_eq!(record.message.as_deref(), Some("ffmpeg is version 6.1, below the minimum 7.0"));
    assert_eq!(h.timers().pending(), vec![TOOL_CHECK_MINUTES]);
    assert_eq!(probe_runs(&h), 1);
    let lines = h.transitions(&id).len();
    h.timers().fire_lasting(TOOL_CHECK_MINUTES);
    armed_again(&h, &[TOOL_CHECK_MINUTES]);
    assert_eq!(h.state_of(&id), "AwaitingTool");
    assert_eq!(h.transitions(&id).len(), lines, "the check returned the job");
    assert_eq!(probe_runs(&h), 1, "the job probed again");
    assert!(!h.notifications().iter().any(|n| n.event == NotifyEvent::Resumed));
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/ffmpeg-version.txt");
    fs::copy(base, h.tools().join("ffmpeg-version.txt")).unwrap();
    h.timers().fire_lasting(TOOL_CHECK_MINUTES);
    updates_until(&mut c, "Filed");
    h.settle();
    assert!(h.transitions(&id).iter().any(|line| matches!(line.event, Some(Event::ToolFound { .. }))));
}

/// Removes every film in the library, so the next job of the base disc is not held for a collision.
fn clear_the_library(h: &Harness) {
    for film in films_under(h.library()) {
        fs::remove_file(film).unwrap();
    }
}

/// The next job of the base disc after the job `last`: the library is emptied, `last` is armed with `rip_again`, and
/// the disc goes in again. Returns the new job's ID; it does not wait for it.
fn next_job(h: &Harness, c: &mut Client, last: &str) -> String {
    clear_the_library(h);
    c.ok("rip_again", json!({"job": last}));
    h.remove("tok0");
    insert(h);
    let (stem, number) = last.rsplit_once('-').unwrap();
    format!("{stem}-{}", number.parse::<u32>().unwrap() + 1)
}

/// `count` jobs of the base disc filed one after the other (the first is the oldest, A), on a harness over `variants`
/// with `settings`, and a client that has read its snapshot. A job's filing day is the harness's fixed second, so the
/// owner orders them by job ID.
fn filed_jobs(variants: &[&str], settings: Value, count: usize) -> (Harness, Client, Vec<String>) {
    let mut scenarios = vec!["movie-direct"];
    scenarios.extend_from_slice(variants);
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    let mut c = Client::open(&h);
    c.snapshot();
    insert(&h);
    let mut ids = vec![format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase())];
    c.until_state(Some(&ids[0]), "Filed");
    while ids.len() < count {
        let next = next_job(&h, &mut c, ids.last().unwrap());
        c.until_state(Some(&next), "Filed");
        ids.push(next);
    }
    h.settle();
    (h, c, ids)
}

/// Whether the job's rip is in the staging folder under `staging`.
fn rip_there(staging: &Path, id: &str) -> bool {
    staging.join(id).join("rip").join(KEY).is_dir()
}

/// Sentence 18.
fn went_early(id: &str, other: &str) -> String {
    format!("cleanup: {id}: its rip is deleted early to make room for job {other}")
}

/// `bytes` in decimal gigabytes with one decimal, rounded up or to the nearest tenth, as sentence 15 writes them.
fn gigabytes(bytes: u64, up: bool) -> String {
    let tenths = if up { bytes.div_ceil(100_000_000) } else { (bytes + 50_000_000) / 100_000_000 };
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Rewrites the job's state.json with `change` made; the running engine reads it at its next start.
fn rewrite_record(h: &Harness, id: &str, change: impl FnOnce(&mut JobRecord)) {
    let path = h.job_dir(id).join("state.json");
    let mut record: JobRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    change(&mut record);
    fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
}

/// Design part 9.5: a rip short of room on staging deletes the oldest filed rip, A's, and goes on. The staging root
/// reads 1 byte free at the third job's first check and enough after it. B's rip stays, A's record has the day, the
/// three logs hold sentence 18, and the third job never waited for space and is filed.
#[test]
fn a_rip_short_of_room_deletes_the_oldest_filed_rip_and_goes_on() {
    let (h, mut c, ids) = filed_jobs(&[], json!({}), 2);
    let (a, b) = (&ids[0], &ids[1]);
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    h.shares().set_free_after(&staging, 1, u64::MAX);
    let third = next_job(&h, &mut c, b);
    c.until_state(Some(&third), "Filed");
    h.settle();
    assert!(!h.staging().join(a).join("rip").exists(), "A's rip is still there");
    assert_eq!(fs::read_dir(h.staging().join(a)).unwrap().count(), 0);
    assert!(rip_there(h.staging(), b), "B's rip went");
    assert!(h.record(a).rip_deleted_unix.is_some());
    assert_eq!(h.record(b).rip_deleted_unix, None);
    let line = went_early(a, &third);
    assert_eq!(h.engine_log().matches(&line).count(), 1, "{}", h.engine_log());
    assert!(job_log(&h, a).contains(&line), "{}", job_log(&h, a));
    assert!(job_log(&h, &third).contains(&line), "{}", job_log(&h, &third));
    assert!(!h.transitions(&third).iter().any(|line| line.new.as_str() == "AwaitingSpace"));
    assert_eq!(h.state_of(&third), "Filed");
}

/// Design part 9.5, T35-R26: with no filed rip left to delete, the job waits in AwaitingSpace; its message is sentence
/// 15, which the `waiting` notification carries as its details.
#[test]
fn with_no_filed_rip_left_the_job_waits_and_the_notification_says_how_much_is_missing() {
    let (h, mut c, ids) = filed_jobs(&[], json!({}), 1);
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    let next = next_job(&h, &mut c, &ids[0]);
    c.until_state(Some(&next), "AwaitingSpace");
    h.settle();
    assert!(!rip_there(h.staging(), &ids[0]), "the filed rip was not taken first");
    let record = h.record(&next);
    let meta: Value = serde_json::from_slice(&fs::read(h.job_dir(&next).join("meta.json")).unwrap()).unwrap();
    let needed = staging_bytes_needed(record.plan.as_ref().unwrap(), meta["total_bytes"].as_u64().unwrap_or(0));
    let sentence = format!(
        "{staging} needs {} GB more room ({} GB needed, 0.0 GB free)",
        gigabytes(needed - 1, true),
        gigabytes(needed, false)
    );
    assert_eq!(record.message.as_deref(), Some(sentence.as_str()));
    let space = NotifyEvent::Waiting { reason: WaitReason::Space };
    let waiting = h.notifications().into_iter().filter(|n| n.event == space).last();
    let told = "Synthetic Movie: there is not enough free space. Free some, and I go on by myself.";
    assert_eq!(waiting.expect("a waiting notification").message, format!("{told} Details: {sentence}"));
}

/// Review Focus 4: a held job, a failed one and one waiting for the share keep their rips, and so does the asking job
/// itself, running its remux check and then waiting with the missing amount named; a timed check of the wait deletes
/// nothing either. The library shares staging's volume, so the remux check's shortage is on the staging volume.
#[test]
fn a_rip_is_never_deleted_for_room_while_its_job_is_held_failed_waiting_or_running() {
    let (h, mut c, ids) = filed_jobs(&[], json!({"file_phase_concurrency": 2}), 3);
    let (staging, library) = (root(h.staging()), root(h.library()));
    // The third job is armed and the disc taken out while the old engine runs, and the old engine is let to settle. The
    // new job is made by the new engine: the disc goes in after the restart, so no restart cuts the job short.
    clear_the_library(&h);
    c.ok("rip_again", json!({"job": &ids[2]}));
    h.remove("tok0");
    h.settle();
    let (stem, number) = ids[2].rsplit_once('-').unwrap();
    let next = format!("{stem}-{}", number.parse::<u32>().unwrap() + 1);
    let held = State::NeedsReview { held: Held::DispositionGate };
    let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) };
    let waiting = State::AwaitingShare { return_to: Box::new(State::Verified) };
    for (id, state) in ids.iter().zip([held, failed, waiting]) {
        rewrite_record(&h, id, |record| record.state = state);
    }
    h.shares().same_volume(&staging, &library);
    h.shares().set_free(&library, 1);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    insert(&h);
    c.until_state(Some(&next), "AwaitingSpace");
    h.settle();
    let decided = State::AwaitingSpace { return_to: Box::new(State::Decided { approved: None }) };
    assert_eq!(h.record(&next).state, decided);
    assert!(h.record(&next).message.unwrap_or_default().starts_with(&format!("{library} needs ")));
    h.timers().fire_lasting(SPACE_CHECK_MINUTES);
    armed_again(&h, &[SHARE_CHECK_MINUTES, SPACE_CHECK_MINUTES]);
    assert_eq!(h.state_of(&next), "AwaitingSpace");
    for id in ids.iter().chain([&next]) {
        assert!(rip_there(h.staging(), id), "{id}'s rip went");
        assert_eq!(h.record(id).rip_deleted_unix, None, "{id}");
    }
    assert!(!h.engine_log().contains("deleted early"), "{}", h.engine_log());
}

/// C2, design part 9.5: a filed job whose dataset copy is pending keeps its rip; the next oldest filed job's rip goes.
#[test]
fn a_filed_job_with_a_pending_tuning_copy_is_never_deleted_for_room() {
    let (h, _c, ids) = filed_jobs(&[], json!({}), 2);
    let (a, b) = (&ids[0], &ids[1]);
    // A's staged tuning folder holds a file: a job that keeps no evidence has none, and then nothing is owed.
    let staged = h.staging().join(a).join("tuning").join(KEY);
    fs::create_dir_all(&staged).unwrap();
    fs::write(staged.join("streamhash.txt"), "").unwrap();
    rewrite_record(&h, a, |record| record.tuning_copy = Some(TuningCopy::Pending));
    // The start's copy attempt waits for tuning_root, so A's copy stays pending.
    h.shares().set_reach(&root(h.tuning()), Reach::Unreachable("cable out".to_string()));
    h.restart();
    assert_eq!(h.wait_copy(), *a);
    assert_eq!(h.record(a).tuning_copy, Some(TuningCopy::Pending));
    // The third job lives wholly in the new engine, and staging is made short just before it starts.
    let mut c = Client::open(&h);
    c.snapshot();
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    h.shares().set_free_after(&staging, 1, u64::MAX);
    let third = next_job(&h, &mut c, b);
    h.wait("the third job filed", |h| h.state_of(&third) == "Filed");
    h.settle();
    assert!(rip_there(h.staging(), a), "A's rip went while its copy was pending");
    assert_eq!(h.record(a).rip_deleted_unix, None);
    assert!(!h.staging().join(b).join("rip").exists(), "B's rip was not taken");
    assert!(h.engine_log().contains(&went_early(b, &third)), "{}", h.engine_log());
}

/// T35-R23: a mark that cannot be written grants nothing. A's state.json is made unreadable while the engine runs, so
/// the owner's write of the day is refused: A's rip stays, engine.log says why, and the job short of room waits.
#[test]
fn a_rip_whose_mark_cannot_be_written_is_kept() {
    let (h, mut c, ids) = filed_jobs(&[], json!({}), 1);
    let a = &ids[0];
    clear_the_library(&h);
    c.ok("rip_again", json!({"job": a}));
    // After the rip_again's own write, so only the mark meets it.
    let state = h.job_dir(a).join("state.json");
    fs::write(&state, b"not a record").unwrap();
    h.shares().set_free(&root(h.staging()), 1);
    h.remove("tok0");
    insert(&h);
    let next = a.replace("-1", "-2");
    c.until_state(Some(&next), "AwaitingSpace");
    h.settle();
    assert!(rip_there(h.staging(), a), "a rip whose mark was not written went");
    assert_eq!(fs::read(&state).unwrap(), b"not a record");
    let refused = format!("{a}: state.json could not be written for the early deletion: ");
    assert!(h.engine_log().contains(&refused), "{}", h.engine_log());
    assert!(!h.engine_log().contains("deleted early"), "{}", h.engine_log());
}

/// Ruling T35-E24: a filed job whose retention has ended is never picked for room, whether the cleanup pass already
/// deleted its staging folder (A) or not yet (B). Neither record changes, engine.log has no sentence 18 for them, and
/// the next job that may give its rip (C) is picked. B's folder is left to the pass, which deletes it by retention and
/// does not mark it as deleted early.
#[test]
fn a_filed_job_whose_retention_has_ended_is_never_picked_for_room() {
    let (h, _c, ids) = filed_jobs(&[], json!({"retention_days": 7}), 3);
    let (a, b, c) = (&ids[0], &ids[1], &ids[2]);
    rewrite_record(&h, a, |record| record.filed_unix = Some(NOW - 30 * 86_400));
    rewrite_record(&h, b, |record| record.filed_unix = Some(NOW - 20 * 86_400));
    fs::remove_dir_all(h.staging().join(a)).unwrap();
    h.restart();
    let state = |id: &str| fs::read(h.job_dir(id).join("state.json")).unwrap();
    let (before_a, before_b) = (state(a), state(b));
    assert_eq!(h.ask_room("asker-1", false).as_deref(), Some(c.as_str()));
    // C's deletion has finished, so no hold of T35-E32 refuses the next ask.
    h.room_done(c, None);
    assert_eq!(state(a), before_a);
    assert_eq!(state(b), before_b);
    assert_eq!(h.record(a).rip_deleted_unix, None);
    assert_eq!(h.record(b).rip_deleted_unix, None);
    assert!(h.record(c).rip_deleted_unix.is_some());
    assert!(rip_there(h.staging(), b), "B's folder was touched");
    let log = h.engine_log();
    assert!(!log.contains(&format!("cleanup: {a}: its rip is deleted early")), "{log}");
    assert!(!log.contains(&format!("cleanup: {b}: its rip is deleted early")), "{log}");
    assert_eq!(log.matches(&went_early(c, "asker-1")).count(), 1, "{log}");
    assert_eq!(h.ask_room("asker-1", false), None, "a job whose retention has ended was picked");
    h.run_cleanup();
    assert!(!h.staging().join(b).exists(), "the pass left B's folder");
    assert_eq!(h.record(b).rip_deleted_unix, None);
}

/// Fix round 1 of Task 13 (I1): an ask its asker gave up before the owner saw it, as at a stop or after the answer
/// limit, marks nothing: the record is unchanged and engine.log has no sentence 18. The same ask, still waiting, is
/// granted.
#[test]
fn an_ask_the_asker_gave_up_marks_nothing() {
    let (h, _c, ids) = filed_jobs(&[], json!({}), 1);
    let a = &ids[0];
    let before = fs::read(h.job_dir(a).join("state.json")).unwrap();
    assert_eq!(h.ask_room("asker-1", true), None);
    h.settle();
    assert_eq!(fs::read(h.job_dir(a).join("state.json")).unwrap(), before);
    assert_eq!(h.record(a).rip_deleted_unix, None);
    assert!(!h.engine_log().contains("deleted early"), "{}", h.engine_log());
    assert_eq!(h.ask_room("asker-1", false).as_deref(), Some(a.as_str()));
    assert!(h.record(a).rip_deleted_unix.is_some());
}

/// Fix round 1 of Task 13 (I3), changed by T35-E32 (the owner's ruling OR-1): two jobs short of room at once get
/// different rips, never the same one, and no more is granted than was asked for. Two asks on two threads: one takes
/// a filed job, the other is refused while that deletion has not finished. Once it has, the next ask takes the other
/// filed job, each marked once, and a third ask gets none. Before T35-E32 both asks of the first step were granted.
#[test]
fn two_short_jobs_at_once_get_different_rips() {
    let (h, _c, ids) = filed_jobs(&[], json!({}), 2);
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| h.ask_room("asker-1", false));
        let second = scope.spawn(|| h.ask_room("asker-2", false));
        (first.join().unwrap(), second.join().unwrap())
    });
    let mut granted: Vec<String> = first.iter().chain(second.iter()).cloned().collect();
    assert_eq!(granted.len(), 1, "{first:?} {second:?}: the second asker was granted while the first rip was going");
    h.room_done(&granted[0], None);
    granted.push(h.ask_room("asker-2", false).expect("the next ask got the other rip"));
    granted.sort();
    assert_eq!(granted, ids);
    assert_eq!(h.ask_room("asker-3", false), None);
    let log = h.engine_log();
    for id in &ids {
        assert!(h.record(id).rip_deleted_unix.is_some());
        assert_eq!(log.matches(&format!("cleanup: {id}: its rip is deleted early")).count(), 1, "{log}");
    }
}

/// Moves the job's staging folder to `<harness>/staging-2` and its own settings' staging root with it, as a job ripped
/// to another staging root; returns that root. The engine reads the job's settings at its next start.
fn on_a_second_staging_root(h: &Harness, id: &str) -> String {
    let second = h.staging().with_file_name("staging-2");
    fs::create_dir_all(&second).unwrap();
    fs::rename(h.staging().join(id), second.join(id)).unwrap();
    let path = h.job_dir(id).join("settings.json");
    let mut settings: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    settings["staging_root"] = json!(root(&second));
    fs::write(&path, serde_json::to_vec_pretty(&settings).unwrap()).unwrap();
    root(&second)
}

/// T35-R21, T35-R22: a filed job whose own staging root is on another volume (here another root, which the fake shares
/// take as its own volume) keeps its rip, and the job short of room waits. Once the fakes put that root on the staging
/// volume (`FakeShares::same_volume`), a `retry` takes the rip and the job goes on.
#[test]
fn a_filed_job_on_another_volume_is_never_deleted_for_room() {
    let (h, _c, ids) = filed_jobs(&[], json!({}), 1);
    let a = &ids[0];
    let second = on_a_second_staging_root(&h, a);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    let next = next_job(&h, &mut c, a);
    c.until_state(Some(&next), "AwaitingSpace");
    h.settle();
    assert!(rip_there(Path::new(&second), a), "a rip on another volume went");
    assert_eq!(h.record(a).rip_deleted_unix, None);
    h.shares().same_volume(&staging, &second);
    h.shares().set_free_after(&staging, 1, u64::MAX);
    c.ok("retry", json!({"job": next}));
    c.until_state(Some(&next), "Ripping");
    h.settle();
    assert!(!Path::new(&second).join(a).join("rip").exists(), "the rip on the staging volume was not taken");
    assert!(h.record(a).rip_deleted_unix.is_some());
}

/// Ruling T33-R15, T35-R22: a filed job whose `refinalise` check is held by its stalled share is being filed again, so
/// its rip is never deleted for room, and the job short of room waits. The filed job's staging root is another root on
/// the staging volume, so only its own share stalls.
#[test]
fn a_filed_job_being_filed_again_is_never_deleted_for_room() {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let scenarios = ["movie-direct", "movie-direct-two-subs"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    let a = filed_with_both_subtitles(&h);
    let second = on_a_second_staging_root(&h, &a);
    let staging = root(h.staging());
    h.shares().same_volume(&staging, &second);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": a}))).unwrap();
    let overrides = dropping_the_first_kept(&h, &a, &doc);
    let gate = h.shares().stall(&second);
    let mut asking = Client::open(&h);
    asking.snapshot();
    asking.send("review_action", json!({"job": a, "action": "refinalise", "overrides": overrides}));
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the refinalise check never reached the share");
    h.shares().set_free(&staging, 1);
    let next = next_job(&h, &mut c, &a);
    c.until_state(Some(&next), "AwaitingSpace");
    h.settle();
    assert!(rip_there(Path::new(&second), &a), "the rip went while its job was being filed again");
    assert_eq!(h.record(&a).rip_deleted_unix, None);
    assert!(!h.engine_log().contains("deleted early"), "{}", h.engine_log());
    drop(gate);
}

/// Makes A's staging folder a file, so the deletion of A's rip fails on every system (sentence 19).
fn make_the_rip_undeletable(h: &Harness, id: &str) {
    fs::remove_dir_all(h.staging().join(id)).unwrap();
    fs::write(h.staging().join(id), b"not a folder").unwrap();
}

/// T35-E32, the owner's ruling OR-1 ("grant nothing more on a volume while an early deletion there has not
/// finished"): A's rip cannot be deleted, so the short job writes sentence 19 for A and waits for space. Its timed
/// check marks nothing more: B's record has no `rip_deleted_unix`, B's rip is there and no sentence 18 names B. Then
/// A's rip is made deletable and a cleanup pass deletes it, which ends the hold; the job's check after the pass is
/// granted B's rip and the job goes on (the room is enough after B's rip, as the stand-in's free room is read: it
/// shows the job short once more, then plenty).
#[test]
fn while_an_early_deletion_has_not_finished_no_other_rip_is_granted_on_the_volume() {
    let (h, mut c, ids) = filed_jobs(&[], json!({}), 2);
    let (a, b) = (&ids[0], &ids[1]);
    make_the_rip_undeletable(&h, a);
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    let next = next_job(&h, &mut c, b);
    c.until_state(Some(&next), "AwaitingSpace");
    armed_again(&h, &[SPACE_CHECK_MINUTES]);
    assert!(h.record(a).rip_deleted_unix.is_some());
    let log = h.engine_log();
    assert!(log.contains(&format!("cleanup: {a}: its rip could not be deleted early: ")), "{log}");
    assert_eq!(h.record(b).rip_deleted_unix, None);
    // The next timed check asks again with the same free room: nothing more is granted.
    h.timers().fire_lasting(SPACE_CHECK_MINUTES);
    armed_again(&h, &[SPACE_CHECK_MINUTES]);
    assert_eq!(h.state_of(&next), "AwaitingSpace");
    assert_eq!(h.record(b).rip_deleted_unix, None, "a second filed job was marked while A's deletion had not ended");
    assert!(rip_there(h.staging(), b), "B's rip went");
    assert!(!h.engine_log().contains(&format!("cleanup: {b}: its rip is deleted early")), "{}", h.engine_log());
    // A's rip is deletable now; the pass deletes it and ends the hold, and the job's check after the pass takes B's.
    fs::remove_file(h.staging().join(a)).unwrap();
    fs::create_dir_all(h.staging().join(a).join("rip").join(KEY)).unwrap();
    fs::write(h.staging().join(a).join("rip").join(KEY).join("film.mkv"), b"rip").unwrap();
    h.shares().set_free(&staging, 1);
    h.shares().set_free_after(&staging, 1, u64::MAX);
    h.run_cleanup();
    c.until_state(Some(&next), "Planned");
    h.settle();
    assert!(!h.staging().join(a).join("rip").exists(), "the pass left A's rip");
    assert!(h.record(b).rip_deleted_unix.is_some(), "the job after the pass was not granted B's rip");
    assert!(!rip_there(h.staging(), b), "B's rip is still there");
    assert!(h.engine_log().contains(&went_early(b, &next)), "{}", h.engine_log());
    assert!(h.transitions(&next).iter().any(|line| line.event == Some(Event::SpaceFreed)));
}

/// T35-E32, the owner's ruling OR-3 ("after a deletion that freed nothing, grant nothing more on that volume until it
/// shows more room"): A's rip goes and the free room does not rise (sentence 22), so the job waits. Its next timed
/// check reads the same free room and marks nothing: B keeps its rip and its record. Then the volume shows more room,
/// still short of the need, and the next check is granted B's rip.
#[test]
fn after_a_deletion_that_freed_no_room_nothing_is_granted_until_the_volume_shows_more_room() {
    let (h, mut c, ids) = filed_jobs(&[], json!({}), 2);
    let (a, b) = (&ids[0], &ids[1]);
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    let next = next_job(&h, &mut c, b);
    c.until_state(Some(&next), "AwaitingSpace");
    armed_again(&h, &[SPACE_CHECK_MINUTES]);
    assert!(!h.staging().join(a).join("rip").exists(), "A's rip is still there");
    assert!(h.record(a).rip_deleted_unix.is_some());
    assert!(h.engine_log().contains(&format!("cleanup: {staging} shows no more room after the rip of {a}")));
    h.timers().fire_lasting(SPACE_CHECK_MINUTES);
    armed_again(&h, &[SPACE_CHECK_MINUTES]);
    assert_eq!(h.record(b).rip_deleted_unix, None, "B was marked with no more room shown");
    assert!(rip_there(h.staging(), b), "B's rip went");
    // More room, still short.
    h.shares().set_free(&staging, 2);
    h.timers().fire_lasting(SPACE_CHECK_MINUTES);
    armed_again(&h, &[SPACE_CHECK_MINUTES]);
    assert!(h.record(b).rip_deleted_unix.is_some(), "B was not granted once the volume showed more room");
    assert!(!rip_there(h.staging(), b), "B's rip is still there");
    assert_eq!(h.state_of(&next), "AwaitingSpace");
}

/// T35-E32: a hold on the staging volume does not stop a grant on another volume. A's rip is granted on the staging
/// volume and not finished, so that volume gives no other rip though B's is there; C's staging root is a volume of its
/// own, where C's rip is granted.
#[test]
fn a_hold_on_one_volume_does_not_stop_a_grant_on_another_volume() {
    let (h, _c, ids) = filed_jobs(&[], json!({}), 3);
    let a = &ids[0];
    let second = on_a_second_staging_root(&h, &ids[2]);
    h.restart();
    assert_eq!(h.ask_room("asker-1", false).as_deref(), Some(a.as_str()));
    assert_eq!(h.ask_room("asker-2", false), None, "the staging volume granted while A's deletion had not ended");
    assert!(h.record(&ids[1]).rip_deleted_unix.is_none());
    assert_eq!(h.ask_room_at("asker-2", &second).as_deref(), Some(ids[2].as_str()));
}

/// T35-E32 fix round 1: two askers on one volume. X is granted A; Y's ask before X's report is refused. X reports that
/// A's deletion freed nothing (floor 5); Y reads more room and is granted B, which stands as unfinished through a late
/// second `NoGain` report for A, and an ask that reads more room than the floor is still refused while B is unfinished.
#[test]
fn a_report_for_one_deletion_never_clears_the_hold_of_another() {
    let (h, _c, ids) = filed_jobs(&[], json!({}), 3);
    let (a, b) = (&ids[0], &ids[1]);
    assert_eq!(h.ask_room_reading("x-1", false, 10).as_deref(), Some(a.as_str()));
    assert_eq!(h.ask_room_reading("y-1", false, 10), None, "Y was granted before X reported");
    h.room_done(a, Some(5));
    assert_eq!(h.ask_room_reading("y-1", false, 5), None, "the floor does not hold");
    assert_eq!(h.ask_room_reading("y-1", false, 6).as_deref(), Some(b.as_str()));
    h.room_done(a, Some(4));
    assert_eq!(h.ask_room_reading("y-1", false, 100), None, "B's deletion had not finished");
    assert_eq!(h.record(&ids[2]).rip_deleted_unix, None);
    h.room_done(b, None);
    assert_eq!(h.ask_room_reading("y-1", false, 5).as_deref(), Some(ids[2].as_str()));
}

/// Design parts 9.4, 9.5: a job waiting for space gets the room pass at its timed check. Job F is held for its two
/// subtitle streams, so job W, the next job of the disc, finds no filed rip and waits; then F is approved and filed.
/// The ten-minute check finds staging short at its first read, deletes F's rip, and W returns.
#[test]
fn a_job_waiting_for_space_gets_the_room_pass_at_its_check() {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let scenarios = ["movie-direct", "movie-direct-two-subs"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    let mut c = Client::open(&h);
    c.snapshot();
    insert(&h);
    let f = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    c.until_state(Some(&f), "NeedsReview");
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    let w = next_job(&h, &mut c, &f);
    c.until_state(Some(&w), "AwaitingSpace");
    file_with_both_subtitles(&h, &f);
    c.ok("review_action", json!({"job": f, "action": "approve"}));
    c.until_state(Some(&f), "Filed");
    h.settle();
    assert_eq!(h.state_of(&w), "AwaitingSpace");
    assert!(rip_there(h.staging(), &f));
    h.shares().set_free_after(&staging, 1, u64::MAX);
    h.timers().fire_lasting(SPACE_CHECK_MINUTES);
    c.until_state(Some(&w), "Planned");
    h.settle();
    assert!(h.transitions(&w).iter().any(|line| line.event == Some(Event::SpaceFreed)));
    assert!(!h.staging().join(&f).join("rip").exists(), "F's rip is still there");
    assert!(h.record(&f).rip_deleted_unix.is_some());
    assert!(job_log(&h, &w).contains(&went_early(&f, &w)), "{}", job_log(&h, &w));
}

/// One filed job, A, whose rip went early for the next job, which is filed; returns the harness, a client, A and the
/// day the rip went.
fn a_rip_gone_early() -> (Harness, Client, String) {
    let (h, mut c, ids) = filed_jobs(&[], json!({}), 1);
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    h.shares().set_free_after(&staging, 1, u64::MAX);
    let next = next_job(&h, &mut c, &ids[0]);
    c.until_state(Some(&next), "Filed");
    h.settle();
    assert_eq!(h.record(&ids[0]).rip_deleted_unix, Some(NOW));
    (h, c, ids[0].clone())
}

/// The harness's clock, the second A's rip went at: 2026-10-24 00:00 UTC.
const NOW: u64 = 1_792_800_000;

/// T35-R24, ruling T35-E16: a `refinalise` of a job whose rip went early is refused with sentence 3, naming the day;
/// once its retention has ended too, the refusal still names that day.
#[test]
fn refinalise_of_a_job_whose_rip_went_early_is_refused_naming_the_day() {
    let (h, mut c, a) = a_rip_gone_early();
    let sentence = format!(
        "job {a}'s rip was deleted on 2026-10-24 to make room for another job: to change the job, rip the disc again \
         (rip-again)"
    );
    let refinalise = json!({"job": a, "action": "refinalise"});
    assert_eq!(c.err("review_action", refinalise.clone()), sentence);
    h.host().set_now_ms((NOW + 60 * 86_400) * 1000);
    assert_eq!(c.err("review_action", refinalise), sentence);
}

/// Task 4's sentence 1: the `review` answer of a job whose rip went early says it cannot be filed again, naming the
/// day.
#[test]
fn the_sheet_of_a_job_whose_rip_went_early_names_the_day() {
    let (_h, mut c, a) = a_rip_gone_early();
    let doc = c.ok("review", json!({"job": a}));
    let sentence = "This job's rip was deleted on 24 Oct to make room for another disc, so the job cannot be filed \
                    again. To change it, rip the disc again (rip-again).";
    assert_eq!(doc["cannot_refile"], json!(sentence), "{doc}");
}

// Whole jobs with no command (design parts 9.2 to 9.5, 14.1, 14.2 item 4): once the disc is in, the test's client sends
// no request. It only reads pushes, fires timers and changes what the fake shares answer.

/// The notifications of the job `id`, in order, as their events.
fn events_of(h: &Harness, id: &str) -> Vec<NotifyEvent> {
    h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id)).map(|n| n.event).collect()
}

/// The runs of the base title's rip among the harness's spawns.
fn rips(h: &Harness) -> usize {
    let needles = ["mkv", "disc:0", KEY];
    let holds = |args: &[String]| needles.iter().all(|needle| args.iter().any(|arg| arg.contains(needle)));
    h.spawns().iter().filter(|spawn| holds(&spawn.args)).count()
}

/// Design part 14.2 item 4 on stand-ins (design part 9.4, spec 10.1): the staging share drops when the rip starts, so
/// the stalled rip is ended and the job waits in AwaitingShare. The share answers again and the one-minute check
/// returns the job: its title folder is emptied, the title is ripped again from its start (the first attempt's output
/// moved aside) and the job is filed. The notifications are `waiting`, `resumed`, `disc_done` and `filed`.
#[test]
fn a_share_dropped_mid_rip_and_back_files_with_no_command() {
    let (h, mut c) = watched("movie-direct-rip-stall", limits(|limits| limits.stall = STALL));
    let staging = root(h.staging());
    let loss = lose_at_spawn(&h, &["mkv", "disc:0", KEY]);
    insert(&h);
    loss.lose(&h, &staging);
    let id = id_of(&updates_until(&mut c, "AwaitingShare")[0]);
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    assert_eq!(h.record(&id).message.as_deref(), Some(RIP_SHARE_LOST));
    assert_eq!(rips(&h), 1);
    // A file left in the title folder by the ended rip, which the return must empty.
    let left = h.staging().join(&id).join("rip").join(KEY).join("left-by-the-first-rip.bin");
    fs::write(&left, b"partial").unwrap();
    assert_eq!(h.timers().pending(), vec![SHARE_CHECK_MINUTES]);
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    // `push` fails the test on any reply line: the client sent nothing, and the timed check answers no one.
    updates_until(&mut c, "Filed");
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert!(!left.exists(), "the title folder was not emptied");
    assert_eq!(rips(&h), 2);
    assert!(h.job_dir(&id).join(KEY).join("attempt-1").join("rip.txt").is_file(), "the first rip was not moved aside");
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::ShareBack)));
    let expected = [
        NotifyEvent::Waiting { reason: WaitReason::Share },
        NotifyEvent::Resumed,
        NotifyEvent::DiscDone,
        NotifyEvent::Filed,
    ];
    assert_eq!(events_of(&h, &id), expected);
}

/// The text of the job's last notification.
fn last_text(h: &Harness, id: &str) -> String {
    h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id)).last().expect("a notification").message
}

/// T35-R31 to T35-R34: the staging share drops mid-rip, and Windows cannot end the `makemkvcon` that writes to it. The
/// job waits for the share all the same and says what helps. While that `makemkvcon` is still there when the share is
/// back, the job waits for its end, looked at every minute or two, with no message repeated, over a restart of the
/// engine too. Once the PC was restarted, the title is ripped again and the job is filed.
#[test]
fn a_rip_that_windows_cannot_end_waits_and_goes_on_after_the_restart_of_the_pc() {
    let (h, mut c) = watched("movie-direct-rip-stall", limits(|limits| {
        limits.stall = STALL;
        limits.kill_wait = STALL;
    }));
    let staging = root(h.staging());
    let stuck = h.cannot_end(&["mkv", "disc:0", KEY]);
    let loss = lose_at_spawn(&h, &["mkv", "disc:0", KEY]);
    insert(&h);
    loss.lose(&h, &staging);
    let id = id_of(&updates_until(&mut c, "AwaitingShare")[0]);
    h.settle();
    assert!(stuck.killed());
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    assert_eq!(h.record(&id).message, Some(format!("{RIP_SHARE_LOST}; {MAKEMKV_STAYS}")));
    let log = job_log(&h, &id);
    let ended = log.lines().find(|line| line.contains("ended t00-00800/rip.txt: exit none after ")).expect(&log);
    assert!(ended.ends_with(" ms; it could not be ended and still runs"), "{ended}");
    assert!(last_text(&h, &id).contains("restart the ripping PC"), "{}", last_text(&h, &id));

    // The share is back, and Windows still lists the old process, which holds a file in the title's folder: a folder
    // that cannot be emptied, as the regular file in its place here.
    h.host().set_running(vec!["makemkvcon64.exe".to_string()]);
    let held = h.staging().join(&id).join("rip").join(KEY);
    fs::remove_dir_all(&held).unwrap();
    fs::write(&held, b"held by the first rip").unwrap();
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    updates_until(&mut c, "AwaitingTool");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Ripping) });
    assert_eq!(h.record(&id).message.as_deref(), Some("another MakeMKV process is running: makemkvcon64.exe"));
    assert!(last_text(&h, &id).contains("restart the ripping PC"), "{}", last_text(&h, &id));
    let expected = [
        NotifyEvent::Waiting { reason: WaitReason::Share },
        NotifyEvent::Resumed,
        NotifyEvent::Waiting { reason: WaitReason::Tool },
    ];
    assert_eq!(events_of(&h, &id), expected);

    // It returned once already, so the next check takes twice as long (T35-R19). The checks change nothing.
    let lines = h.transitions(&id).len();
    assert_eq!(h.timers().pending(), vec![2 * SHARE_CHECK_MINUTES]);
    h.timers().fire_lasting(2 * SHARE_CHECK_MINUTES);
    armed_again(&h, &[2 * SHARE_CHECK_MINUTES]);
    assert_eq!((h.state_of(&id).as_str(), h.transitions(&id).len()), ("AwaitingTool", lines));

    // The engine alone starts again: the old process is still there.
    h.restart();
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingTool");
    assert_eq!(h.timers().pending(), vec![SHARE_CHECK_MINUTES]);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    armed_again(&h, &[SHARE_CHECK_MINUTES]);
    assert_eq!((h.state_of(&id).as_str(), rips(&h)), ("AwaitingTool", 1));

    // The PC starts again: nothing of the old process is left.
    stuck.free();
    h.host().set_running(Vec::new());
    fs::remove_file(&held).unwrap();
    h.restart();
    h.settle();
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    h.settle();
    assert_eq!(rips(&h), 2);
    let expected = [
        NotifyEvent::Waiting { reason: WaitReason::Share },
        NotifyEvent::Resumed,
        NotifyEvent::Waiting { reason: WaitReason::Tool },
        NotifyEvent::Resumed,
        NotifyEvent::DiscDone,
        NotifyEvent::Filed,
    ];
    assert_eq!(events_of(&h, &id), expected);
}

/// T35-R34: a job that waits for the share after such a rip survives the restart of the PC, and rips again.
#[test]
fn a_job_that_waits_for_the_share_after_such_a_rip_rips_again_after_a_restart() {
    let (h, mut c) = watched("movie-direct-rip-stall", limits(|limits| {
        limits.stall = STALL;
        limits.kill_wait = STALL;
    }));
    let staging = root(h.staging());
    let stuck = h.cannot_end(&["mkv", "disc:0", KEY]);
    let loss = lose_at_spawn(&h, &["mkv", "disc:0", KEY]);
    insert(&h);
    loss.lose(&h, &staging);
    let id = id_of(&updates_until(&mut c, "AwaitingShare")[0]);
    h.settle();
    stuck.free();
    h.shares().set_reach(&staging, Reach::Reachable);
    h.restart();
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingShare");
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    assert_eq!(rips(&h), 2);
}

/// T35-R32: a drive listing that Windows cannot end keeps the drive as such a rip does, so the job waits for its end
/// and does not fail. The next listing is refused while the old one is there.
#[test]
fn a_drive_listing_that_windows_cannot_end_makes_the_job_wait() {
    let (h, mut c) = watched("movie-direct-listing-hang", limits(|limits| {
        limits.no_line = floor();
        limits.kill_wait = STALL;
    }));
    let _stuck = h.cannot_end(&["info", "disc:9999"]);
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingTool")[0]);
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    let message = h.record(&id).message.unwrap();
    assert!(message.ends_with(&format!("; {MAKEMKV_STAYS}")), "{message}");
    assert_eq!(h.timers().pending(), vec![SHARE_CHECK_MINUTES]);
    assert!(last_text(&h, &id).contains("restart the ripping PC"), "{}", last_text(&h, &id));
}

/// Design part 9.5 (T35-R22, T35-R25): a job short of room before its rip takes the rip of the one filed job and is
/// filed, never waiting for space. The staging root reads 1 byte free at the new job's first check and enough after
/// the filed rip went.
#[test]
fn a_job_short_of_room_files_after_an_older_rip_is_deleted_with_no_command() {
    let (h, mut c, ids) = filed_jobs(&[], json!({}), 1);
    let older = &ids[0];
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    h.shares().set_free_after(&staging, 1, u64::MAX);
    // `next_job` sends `rip_again` before the disc goes in; after it the client only reads.
    let next = next_job(&h, &mut c, older);
    // `rip_again` itself pushes the older job's update, so the wait names the new job.
    c.until_state(Some(&next), "Filed");
    h.settle();
    assert_eq!(h.state_of(&next), "Filed");
    assert!(!h.staging().join(older).join("rip").exists(), "the older rip is still there");
    assert!(h.record(older).rip_deleted_unix.is_some());
    assert!(job_log(&h, &next).contains(&went_early(older, &next)), "{}", job_log(&h, &next));
    assert!(!h.transitions(&next).iter().any(|line| line.new.as_str() == "AwaitingSpace"));
    assert_eq!(events_of(&h, &next), [NotifyEvent::DiscDone, NotifyEvent::Filed]);
    assert!(h.timers().pending().is_empty(), "{:?}", h.timers().pending());
}

/// Design parts 9.4 and 9.5 (T35-R18, T35-R26): with no filed rip to delete, a job short of room waits in AwaitingSpace
/// with sentence 15. Room appears, the ten-minute check returns the job and it is filed. Nothing was deleted early.
#[test]
fn a_job_short_of_room_with_nothing_to_delete_returns_by_itself_when_room_appears() {
    let (h, mut c) = watched_over(&[], limits(|_| {}));
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingSpace")[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingSpace { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("{staging} needs ")), "{message}");
    assert!(message.ends_with(" GB needed, 0.0 GB free)"), "{message}");
    assert_eq!(h.timers().pending(), vec![SPACE_CHECK_MINUTES]);
    h.shares().set_free(&staging, u64::MAX);
    h.timers().fire_lasting(SPACE_CHECK_MINUTES);
    updates_until(&mut c, "Filed");
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::SpaceFreed)));
    assert!(!h.engine_log().contains("deleted early"), "{}", h.engine_log());
    let expected = [
        NotifyEvent::Waiting { reason: WaitReason::Space },
        NotifyEvent::Resumed,
        NotifyEvent::DiscDone,
        NotifyEvent::Filed,
    ];
    assert_eq!(events_of(&h, &id), expected);
}

/// Adds, after the hanging answer to a remux in the harness's `ffmpeg-files.json`, the same answer without the hang, so
/// the first remux hangs and every later one runs as the base scenario's does. The stand-in hands out matching
/// responses one per run, in file order.
fn the_remux_hangs_once(h: &Harness) {
    change_responses(h, "ffmpeg-files.json", |responses| {
        let at = responses.iter().position(|response| response.get("hang_after_line").is_some()).unwrap();
        let mut healthy = responses[at].clone();
        let healthy_answer = healthy.as_object_mut().unwrap();
        healthy_answer.remove("hang_after_line");
        let created = healthy_answer.remove("creates_first").unwrap();
        healthy_answer.insert("creates".to_string(), created);
        responses.insert(at + 1, healthy);
    });
}

/// Design parts 9.2 to 9.4 (T35-R10, T35-R14): a remux killed without a progress line while the library share stops
/// answering waits in AwaitingShare. The share answers again, the one-minute check returns the job, the remux runs
/// again and the film is filed once, with no partial file left.
#[test]
fn a_stalled_remux_files_once_the_library_share_is_back_with_no_command() {
    let (h, mut c) = watched("movie-direct-remux-hang", limits(|limits| limits.no_line = floor()));
    the_remux_hangs_once(&h);
    let library = root(h.library());
    let loss = lose_at_spawn(&h, &common::REMUX);
    insert(&h);
    loss.lose(&h, &library);
    let message = format!("{COPY_STALLED}; {}", unanswered(&library));
    let failed = Event::RemuxFailed { failure: SHARE_LOST };
    let id = waits_for_the_share(&h, &mut c, State::Remuxing, failed, &message);
    assert_eq!(h.timers().pending(), vec![SHARE_CHECK_MINUTES]);
    h.shares().set_reach(&library, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    updates_until(&mut c, "Filed");
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(films_under(h.library()), vec![final_of(&h, &id)]);
    assert_eq!(common::remuxes_run(&h).len(), 2);
    let expected = [
        NotifyEvent::DiscDone,
        NotifyEvent::Waiting { reason: WaitReason::Share },
        NotifyEvent::Resumed,
        NotifyEvent::Filed,
    ];
    assert_eq!(events_of(&h, &id), expected);
}

/// T35-R31: an `ffmpeg` that Windows cannot end is left running after the same limit, so its job waits for the share
/// as any stalled remux does, and job.log says that it still runs.
#[test]
fn a_remux_that_windows_cannot_end_waits_for_the_share() {
    let (h, mut c) = watched("movie-direct-remux-hang", limits(|limits| {
        limits.no_line = floor();
        limits.kill_wait = STALL;
    }));
    the_remux_hangs_once(&h);
    let library = root(h.library());
    let stuck = h.cannot_end(&common::REMUX);
    let loss = lose_at_spawn(&h, &common::REMUX);
    insert(&h);
    loss.lose(&h, &library);
    let message = format!("{COPY_STALLED}; {}", unanswered(&library));
    let failed = Event::RemuxFailed { failure: SHARE_LOST };
    let id = waits_for_the_share(&h, &mut c, State::Remuxing, failed, &message);
    assert!(stuck.killed());
    assert!(job_log(&h, &id).contains("; it could not be ended and still runs"), "{}", job_log(&h, &id));
    stuck.free();
    h.shares().set_reach(&library, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    updates_until(&mut c, "Filed");
}

/// Spec 10.2 and 10.4, design part 9.2 (T35-R8): a disc whose one title fails with read errors marks the drive, is
/// ejected (PU5-R1) and fails the job as MediaReadError from Ripping, and the `failed` notification tells the owner to
/// try the other drive. No timer is left to bring the job back.
#[test]
fn a_disc_with_read_errors_ends_failed_and_says_to_try_the_other_drive() {
    let (h, mut c) = watched("movie-direct-read-errors", limits(|_| {}));
    insert(&h);
    let updates = updates_until_any(&mut c, &["Failed", "Filed"]);
    let id = id_of(&updates[0]);
    assert!(updates.iter().any(|update| update["struggling"] == json!(true)), "{updates:?}");
    assert_eq!(updates.last().unwrap()["struggling"], json!(false));
    h.settle();
    let failed = State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Ripping) };
    assert_eq!(h.record(&id).state, failed);
    let sent: Vec<_> = h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id.as_str())).collect();
    let last = sent.last().expect("a notification");
    assert_eq!(last.event, NotifyEvent::Failed { class: FailureClass::MediaReadError });
    let why = h.record(&id).message.expect("the failure's message");
    assert_eq!(last.message, read_error_message(&why));
    assert_eq!(h.ejector().calls(), ["tok0"]);
    assert!(h.timers().pending().is_empty(), "{:?}", h.timers().pending());
}

/// Review Focus 1, T35-R19: a share that refuses every write. Each timed check returns the job, whose rip fails at once
/// and waits again, so each next check comes after twice the minutes. Six firings of the pending timer give at most
/// six rips, and the pending period after them is 60 minutes, the most.
#[test]
fn a_share_that_refuses_every_write_does_not_rip_every_minute() {
    let (h, mut c) = watched("movie-direct-write-error", limits(|_| {}));
    insert(&h);
    let id = id_of(&updates_until(&mut c, "AwaitingShare")[0]);
    h.settle();
    let before = rips(&h);
    let mut fired = Vec::new();
    for _ in 0..6 {
        let pending = h.timers().pending();
        assert_eq!(pending.len(), 1, "{pending:?}");
        h.timers().fire_lasting(pending[0]);
        fired.push(pending[0]);
        c.until_state(Some(&id), "Ripping");
        c.until_state(Some(&id), "AwaitingShare");
        h.wait("the next timed check's timer", |h| h.timers().pending().len() == 1);
        h.settle();
    }
    assert_eq!(fired, [1, 2, 4, 8, 16, 32]);
    // With manual timers this cannot fail; the proof is the fired sequence 1, 2, 4, 8, 16, 32 and the pending 60.
    assert!(rips(&h) - before <= 6, "{} rips after {fired:?}", rips(&h) - before);
    assert_eq!(h.timers().pending(), vec![lazymkv_engine::WAIT_CHECK_MOST_MINUTES], "after {fired:?}");
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
}

// ---- A bounded listing that does not answer (design part 9.3; T35-E28) ----

/// The base scenario with the share limit `SHARE_LIMIT`, every bounded listing of a folder under the root `root_of`
/// gives held by the returned gate while that root still answers `reach`, and a client that has read its snapshot. No
/// disc is in yet. The gate is dropped before the harness, so it is released however the test ends.
fn listings_stalled(root_of: fn(&Harness) -> &Path) -> (Harness, StallGate, Client) {
    let h = harness();
    h.set_share_limit(SHARE_LIMIT);
    h.restart();
    let gate = h.shares().stall_listings(&root(root_of(&h)));
    let mut c = Client::open(&h);
    c.snapshot();
    (h, gate, c)
}

/// B1, T35-E28: the title folder's listing after the rip (VerifyFile in Ripping, `mkv_files`) does not answer within
/// the share limit while the staging root still answers `reach`. The listing is a lost share at once: the job waits
/// in AwaitingShare to return to Ripping, with sentence 17 for the folder as its message.
#[test]
fn a_title_folder_listing_that_does_not_answer_waits_in_awaiting_share() {
    let (h, gate, mut c) = listings_stalled(Harness::staging);
    insert(&h);
    let id = id_of(&updates_until_any(&mut c, &["AwaitingShare", "Failed", "Filed"])[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Ripping) }, "{:?}", record.message);
    let folder = h.staging().join(&id).join("rip").join(KEY);
    let message = format!("{} did not answer within 0.3 s", folder.display());
    assert_eq!(record.message.as_deref(), Some(message.as_str()));
    assert_eq!(last_event(&h, &id), Some(Event::TitleRipFailed { failure: SHARE_LOST }));
    gate.release();
}

/// B1, T35-E28: Decide's listing of the film's library folder (`library_facts`) does not answer within the share
/// limit while the library root still answers `reach`. The job waits in AwaitingShare, with sentence 17 for that
/// folder as its message, where it failed as Unknown before.
#[test]
fn a_library_folder_listing_that_does_not_answer_waits_in_awaiting_share() {
    let (h, gate, mut c) = listings_stalled(Harness::library);
    insert(&h);
    let id = id_of(&updates_until_any(&mut c, &["AwaitingShare", "Failed", "Filed"])[0]);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Inspecting) }, "{:?}", record.message);
    let message = record.message.unwrap();
    let library = format!("{}{}", root(h.library()), std::path::MAIN_SEPARATOR);
    assert!(message.starts_with(&library) && message.ends_with(" did not answer within 0.3 s"), "{message}");
    assert_eq!(last_event(&h, &id), Some(Event::DecisionFailed { failure: SHARE_LOST }));
    gate.release();
}

/// B1 with T35-R18, T35-R19 and T35-E30: the job returns by its timed check, the rip runs again and succeeds, the
/// title folder's listing does not answer again, and the job waits again in the same AwaitingShare with the same
/// message. A job back in the same wait keeps its count although a step succeeded in between (T35-E30), so the
/// checks come after 1, 2, 4 and 8 times the period, and the next is 16 times it.
#[test]
fn a_listing_that_keeps_not_answering_is_checked_half_as_often_each_time() {
    let (h, gate, mut c) = listings_stalled(Harness::staging);
    insert(&h);
    let id = id_of(&updates_until_any(&mut c, &["AwaitingShare", "Failed", "Filed"])[0]);
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingShare", "{:?}", h.record(&id).message);
    let message = h.record(&id).message;
    let before = rips(&h);
    let mut fired = Vec::new();
    for _ in 0..4 {
        let pending = h.timers().pending();
        assert_eq!(pending.len(), 1, "{pending:?}");
        h.timers().fire_lasting(pending[0]);
        fired.push(pending[0]);
        c.until_state(Some(&id), "Ripping");
        c.until_state(Some(&id), "AwaitingShare");
        h.wait("the next timed check's timer", |h| h.timers().pending().len() == 1);
        h.settle();
        assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
        assert_eq!(h.record(&id).message, message);
        assert_eq!(last_event(&h, &id), Some(Event::TitleRipFailed { failure: SHARE_LOST }));
    }
    assert_eq!(rips(&h) - before, 4, "one rip per return");
    let m = SHARE_CHECK_MINUTES;
    assert_eq!(fired, [m, 2 * m, 4 * m, 8 * m]);
    assert_eq!(h.timers().pending(), vec![16 * m]);
    gate.release();
}

// ---- A staging folder that the share does not let go of (T35-R36) ----

/// T35-R36: the share answers everything but the deletion of the file that an earlier rip left. RipTitle gives the
/// deletion up after the share limit, so the job waits in AwaitingShare and its message says why. No rip starts while
/// that deletion runs, however often the job comes back: it would lose its file to it. Once the share lets go, the
/// job rips and is filed.
#[test]
fn a_title_folder_that_the_share_holds_waits_and_rips_once_it_is_free() {
    let h = harness();
    h.set_share_limit(SHARE_LIMIT);
    h.restart();
    let gate = h.shares().stall_deletions(&root(h.staging()));
    let mut c = Client::open(&h);
    c.snapshot();
    insert(&h);
    let id = id_of(&updates_until_any(&mut c, &["AwaitingShare", "Failed", "Filed"])[0]);
    h.settle();
    let folder = h.staging().join(&id).join("rip").join(KEY);
    let message = format!("{} did not answer within 0.3 s; {SHARE_HOLDS_A_FILE}", folder.display());
    let waits = |h: &Harness| {
        let record = h.record(&id);
        assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Ripping) }, "{:?}", record.message);
        assert_eq!(record.message.as_deref(), Some(message.as_str()));
        assert_eq!((rips(h), h.shares().deletions(&folder)), (0, 1));
    };
    waits(&h);
    let text = last_text(&h, &id);
    assert!(text.contains("the network storage holds on to an old file of this disc"), "{text}");
    assert!(text.ends_with(&format!("Details: {message}")), "the folder to delete is not named: {text}");

    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    c.until_state(Some(&id), "Ripping");
    c.until_state(Some(&id), "AwaitingShare");
    h.wait("the next timed check's timer", |h| h.timers().pending().len() == 1);
    h.settle();
    waits(&h);

    gate.release();
    h.timers().fire_lasting(2 * SHARE_CHECK_MINUTES);
    updates_until(&mut c, "Filed");
    assert_eq!(rips(&h), 1);
}

/// T35-R36: a share that does not answer at all by then is a lost share, as before.
#[test]
fn a_title_folder_on_a_share_that_is_gone_is_a_lost_share() {
    let h = harness();
    h.set_share_limit(SHARE_LIMIT);
    h.restart();
    let staging = root(h.staging());
    let gate = h.shares().stall_deletions(&staging);
    let mut c = Client::open(&h);
    c.snapshot();
    insert(&h);
    assert!(gate.wait_for_caller(Duration::from_secs(20) * ci_factor()));
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    let id = id_of(&updates_until_any(&mut c, &["AwaitingShare", "Failed", "Filed"])[0]);
    h.settle();
    assert_eq!(last_event(&h, &id), Some(Event::TitleRipFailed { failure: SHARE_LOST }));
    let message = h.record(&id).message.unwrap();
    assert!(message.contains(" did not answer within 0.3 s; ") && !message.contains(SHARE_HOLDS_A_FILE), "{message}");
}

/// A machine that stands still while a tool runs lets the tool's clocks run on: on 2026-12-27 a shared Windows runner
/// printed nothing for 22 s in the middle of a test. The harness's own limits outlast such a pause, 3 s here and four
/// times that under CI, so a job that meets one is filed. A rip silent before its first line stands for the pause.
#[test]
fn the_harness_limits_outlast_a_pause_of_the_machine() {
    let h = harness();
    let pause = u64::try_from((Duration::from_secs(3) * ci_factor()).as_millis()).unwrap();
    change_responses(&h, "makemkvcon64.json", |responses| {
        for response in responses.iter_mut().filter(|response| answers(response, "mkv")) {
            response["pauses"] = json!([{"after_line": 0, "ms": pause}]);
        }
    });
    let id = run_to(&h, "Ripping");
    h.wait("the job ends", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
}

/// A stand-in that cannot answer ends with exit code 2 and says why on standard error only, which the engine keeps in a
/// file of the job folder. That folder goes with the harness, so a failed test must print it first: a CI log of
/// 2026-12-27 held the exit code and not the reason.
#[test]
fn the_failure_report_says_why_a_stand_in_ended() {
    let h = harness();
    change_responses(&h, "makemkvcon64.json", |responses| {
        for response in responses.iter_mut().filter(|response| answers(response, "mkv")) {
            response["stdout"] = json!("not-there.txt");
        }
    });
    let id = run_to(&h, "Failed");
    let message = "the rip ended without a success summary (exit code 2)";
    assert_eq!(h.record(&id).message.as_deref(), Some(message));

    let report = h.failure_report();

    assert!(report.contains(&format!("{id}: Failed, Some({message:?})")), "{report}");
    assert!(report.contains("rip.txt.stderr: not-there.txt: "), "{report}");
}
