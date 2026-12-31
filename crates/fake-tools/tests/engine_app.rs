//! What the engine tells a connected client without being asked, and how it keeps the desktop app open, over the
//! in-memory transport (the desktop app's design, parts 7 and 11; the desktop app's engine part, tasks 2 to 5).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Client, START, WAIT};
use lazymkv_clients::LATEST_RELEASE_URL;
use lazymkv_core::ipc::Envelope;
use lazymkv_core::job::Event;
use lazymkv_engine::testkit::{ci_factor, patient_limits, Harness, StepScript};
use lazymkv_engine::{AppTimes, StepResult, VERSION_FIRST_LOOK_MINUTES, VERSION_LOOK_MINUTES};
use lazymkv_platform::{AppProgram, SecretStore};
use lazymkv_tools::makemkv::LISTING_SILENT;
use lazymkv_tools::Limits;
use serde_json::{json, Value};

/// A disc name `Harness::insert` builds a synthetic volume for, labelled `MOVIE-DIRECT`.
const DISC_A: &str = "movie-direct";
const STOPPING: &str = "the engine is stopping (design part 3.8)";
/// How long a test listens before it says that no overview came: longer than the second between two of them.
const SILENCE: Duration = Duration::from_millis(1500);

fn stand_in(scenarios: &[&str]) -> Harness {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings)
}

fn scripted(script: Vec<(&'static str, StepScript)>) -> Harness {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    Harness::new_scripted(script, settings)
}

/// A client that has read its snapshot, and the snapshot.
fn opened(h: &Harness) -> (Client, Value) {
    let mut client = Client::open(h);
    let snapshot = client.snapshot();
    (client, snapshot)
}

fn set_minlength(c: &mut Client, seconds: u32) {
    c.ok("settings_set", json!({"minlength_s": seconds}));
}

fn minlength(overview: &Value) -> u64 {
    overview["settings"]["minlength_s"].as_u64().unwrap_or_else(|| panic!("no minlength_s in {overview}"))
}

/// Each drive of an overview or a snapshot as "<drive> <state>[ <label>]", in its order.
fn drives(overview: &Value) -> Vec<String> {
    let drives = overview["drives"].as_array().unwrap_or_else(|| panic!("no drives in {overview}"));
    let text = |value: &Value| value.as_str().map(str::to_string);
    drives
        .iter()
        .map(|drive| {
            let words = [text(&drive["drive"]), text(&drive["state"]), text(&drive["label"])];
            words.into_iter().flatten().collect::<Vec<_>>().join(" ")
        })
        .collect()
}

/// Gives the host `list` and waits until the engine has read it: its second question from now on comes after the first
/// one's answer was handed to the owner thread.
fn set_optical_drives(h: &Harness, list: &[&str]) {
    h.host().set_optical_drives(list);
    let (asked, start, wait) = (h.host().optical_asked(), Instant::now(), WAIT * ci_factor());
    while h.host().optical_asked() < asked + 2 {
        assert!(start.elapsed() < wait, "the engine did not ask for the optical drives twice within {wait:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// ---- The overview: settings, secrets, checks ----

#[test]
fn a_client_hears_of_a_changed_setting_without_connecting_again() {
    let h = scripted(vec![]);
    let ((mut a, _), (mut b, _)) = (opened(&h), opened(&h));
    set_minlength(&mut a, 200);
    assert_eq!(minlength(&b.next_overview()), 200);
    assert_eq!(b.next_overview_within(SILENCE), None, "one change, one push");
    assert_eq!(minlength(&a.next_overview()), 200, "the client that asked for the change hears of it too");
}

#[test]
fn many_changes_give_few_overviews_and_the_last_one_is_right() {
    let h = scripted(vec![]);
    let ((mut a, _), (mut b, _)) = (opened(&h), opened(&h));
    let start = Instant::now();
    for seconds in 201..=220 {
        set_minlength(&mut a, seconds);
    }
    let mut count = 1;
    while minlength(&b.next_overview()) != 220 {
        count += 1;
    }
    let took = start.elapsed();
    assert!(count <= 2 + took.as_secs(), "{count} overviews within {took:?}");
    assert_eq!(b.next_overview_within(SILENCE), None, "nothing comes after the last state");
}

/// The state of a new client's snapshot counts as sent: a state it differs from is news again, also when it is the one
/// the last push had.
#[test]
fn a_state_that_comes_back_is_sent_again() {
    let h = scripted(vec![]);
    let (mut first, _) = opened(&h);
    set_optical_drives(&h, &["tok0"]);
    first.until_overview(|o| drives(o) == ["tok0 empty"]);
    drop(first);
    set_optical_drives(&h, &["tok0", "tok1"]);
    let (mut second, snapshot) = opened(&h);
    assert_eq!(drives(&snapshot), ["tok0 empty", "tok1 empty"]);
    set_optical_drives(&h, &["tok0"]);
    assert_eq!(drives(&second.next_overview()), ["tok0 empty"]);
}

/// The second change is still due when the new client connects, whose snapshot holds it. The client that was there
/// before has to get it too.
#[test]
fn a_new_client_does_not_swallow_what_the_others_are_owed() {
    let h = scripted(vec![]);
    let (mut a, _) = opened(&h);
    set_minlength(&mut a, 200);
    set_minlength(&mut a, 201);
    let (mut b, snapshot) = opened(&h);
    assert_eq!(minlength(&snapshot), 201);
    a.until_overview(|o| minlength(o) == 201);
    assert_eq!(b.next_overview_within(SILENCE), None, "the new client's snapshot has it already");
}

/// The step reports every 10 ms, so the owner thread never waits a whole second for its next message.
#[test]
fn overviews_come_through_a_stream_of_progress() {
    let lasting = Duration::from_secs(3) * ci_factor();
    let done = StepResult { event: Some(Event::ScanDone), message: None };
    let h = scripted(vec![("RunScan", StepScript::Reporting(lasting, done))]);
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
    set_minlength(&mut c, 200);
    c.until_overview(|o| minlength(o) == 200);
    set_minlength(&mut c, 201);
    let limit = Duration::from_secs(2) * ci_factor();
    let overview = c.next_overview_within(limit).unwrap_or_else(|| panic!("no overview within {limit:?}"));
    assert_eq!(minlength(&overview), 201);
    assert_eq!(h.steps().calls(), ["RunScan"], "the scan still runs");
}

/// The owner is held in a message past the time the overview is due, with a request waiting behind it, so its inbox is
/// not empty when it is done with the message. Only a look after that message puts the overview before the reply.
#[test]
fn an_overview_that_fell_due_goes_out_before_the_next_message_is_handled() {
    let h = scripted(vec![("RunScan", StepScript::Hang)]);
    let (held, release) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (mut c, _) = opened(&h);
    set_minlength(&mut c, 200);
    c.until_overview(|o| minlength(o) == 200);
    let (in_persist, go) = (Arc::clone(&held), Arc::clone(&release));
    // The hook runs on the owner thread, at the first transition of the disc's job.
    h.refuse_persists(move |_, _| {
        if !in_persist.swap(true, Ordering::SeqCst) {
            let start = Instant::now();
            while !go.load(Ordering::SeqCst) && start.elapsed() < WAIT * ci_factor() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        false
    });
    set_minlength(&mut c, 201);
    h.insert("tok0", DISC_A);
    h.deliver();
    h.wait("the owner is held", |_| held.load(Ordering::SeqCst));
    std::thread::sleep(SILENCE);
    let id = c.send("history", json!({}));
    // Time for the client's reader to hand the request to the owner's inbox.
    std::thread::sleep(Duration::from_millis(300) * ci_factor());
    release.store(true, Ordering::SeqCst);
    loop {
        let line = c.lines.recv_timeout(WAIT * ci_factor()).expect("a line before the overview");
        let value: Value = serde_json::from_str(&line).unwrap();
        assert!(value["id"] != json!(id), "the reply came before the overview that was due");
        if value["type"] == json!("overview") && minlength(&value["payload"]) == 201 {
            break;
        }
    }
}

#[test]
fn setting_the_same_value_sends_nothing() {
    let h = scripted(vec![]);
    let (mut c, snapshot) = opened(&h);
    let today = minlength(&snapshot) as u32;
    set_minlength(&mut c, today);
    assert_eq!(c.next_overview_within(SILENCE), None);
    set_minlength(&mut c, today + 1);
    assert_eq!(minlength(&c.next_overview()), u64::from(today) + 1);
}

#[test]
fn a_stored_and_a_removed_secret_are_seen() {
    let h = scripted(vec![]);
    h.secrets().remove("tmdb_token").unwrap();
    let ((mut a, _), (mut b, snapshot)) = (opened(&h), opened(&h));
    assert_eq!(snapshot["secrets"]["tmdb_token"]["set"], json!(false));
    a.ok("secret_set", json!({"name": "tmdb_token", "value": "token-sentinel-3f7a"}));
    let stored = b.next_overview();
    assert_eq!(stored["secrets"]["tmdb_token"]["set"], json!(true));
    a.ok("secret_unset", json!({"name": "tmdb_token"}));
    let removed = b.next_overview();
    assert_eq!(removed["secrets"]["tmdb_token"]["set"], json!(false));
    for overview in [stored, removed] {
        assert!(!overview.to_string().contains("sentinel"), "{overview}");
    }
}

#[test]
fn a_finished_selftest_is_in_the_overview() {
    let h = scripted(vec![]);
    let ((mut a, _), (mut b, snapshot)) = (opened(&h), opened(&h));
    let result = a.ok("run_selftest", Value::Null);
    assert_ne!(snapshot["selftest"], result, "the run changed the results");
    assert_eq!(b.next_overview()["selftest"], result);
}

#[test]
fn the_engine_says_its_version_and_when_it_started() {
    let h = scripted(vec![]);
    let (mut c, first) = opened(&h);
    let engine = json!({"version": lazymkv_core::VERSION, "started_unix": 1_792_800_000});
    assert_eq!(first["engine"], engine);
    h.host().set_now_ms(1_792_800_060_000);
    set_minlength(&mut c, 200);
    assert_eq!(c.next_overview()["engine"], engine, "the start stays when the clock goes on");
}

/// A listing the engine killed for silence can hold only some of the drives, so it names none.
#[test]
fn a_listing_cut_short_keeps_the_names_of_the_other_drives() {
    let h = stand_in(&[DISC_A]);
    let drives = concat!(
        "DRV:0,2,999,12,\"BD-RE SYNTHETIC DRIVE 1.00 SERIAL\",\"SYNTHETIC_MOVIE\",\"tok0\"\n",
        "DRV:1,0,999,0,\"DVD SYNTHETIC WRITER 2.00\",\"\",\"tok1\"\n",
    );
    let whole = format!("{drives}MSG:5010,0,0,\"Failed to open disc\",\"Failed to open disc\"\n");
    fs::write(h.tools().join("drive-list-two.txt"), whole).unwrap();
    // The check at the next start lists both drives; the job's listing prints the first and then nothing more. The
    // stand-in's counter already holds the run of the check at this start.
    let scenario = r#"{"responses":[
 {"args_contain":["info","disc:9999"],"stdout":"drive-list-two.txt"},
 {"args_contain":["info","disc:9999"],"stdout":"drive-list-two.txt"},
 {"args_contain":["info","disc:9999"],"stdout":"drive-list-two.txt","hang_after_line":1}]}"#;
    fs::write(h.tools().join("makemkvcon64.json"), scenario).unwrap();
    h.set_limits(Limits { no_line: Duration::from_secs(2) * ci_factor(), ..patient_limits() });
    h.host().set_optical_drives(&["tok0", "tok1"]);
    h.restart();
    let names = |h: &Harness| {
        let (_, snapshot) = opened(h);
        let drives = snapshot["drives"].as_array().unwrap().clone();
        drives.iter().map(|drive| drive["name"].clone()).collect::<Vec<_>>()
    };
    let both = [json!("BD-RE SYNTHETIC DRIVE 1.00 SERIAL"), json!("DVD SYNTHETIC WRITER 2.00")];
    h.wait("the check at start names both drives", |h| names(h) == both);
    h.insert("tok0", DISC_A);
    let id = format!("{}-1", h.fingerprint(DISC_A).to_ascii_lowercase());
    h.wait("the listing is killed", |h| h.state_of(&id) == "Failed");
    assert_eq!(h.record(&id).message.as_deref(), Some(LISTING_SILENT));
    assert_eq!(names(&h), both);
}

// ---- A stop ----

/// The second change is still due when the engine stops. A client must not be left with the state before it.
#[test]
fn a_client_gets_the_last_state_before_the_engine_stops() {
    let ways: [(&str, fn(&Harness, &mut Client)); 4] = [
        ("shutdown", |_, c| assert_eq!(c.ok("shutdown", json!({"force": false})), Value::Null)),
        ("shutdown with force", |_, c| assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null)),
        ("shutdown with force while a step runs", |h, c| {
            h.insert("tok0", DISC_A);
            h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
            // The disc's own overviews are over, so the two changes after them meet no other one.
            std::thread::sleep(SILENCE);
            set_minlength(c, 200);
            set_minlength(c, 201);
            assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null);
        }),
        ("the end of the program", |h, _| h.restart()),
    ];
    for (way, stop) in ways {
        let h = scripted(vec![("RunScan", StepScript::Hang)]);
        let (mut c, _) = opened(&h);
        set_minlength(&mut c, 200);
        set_minlength(&mut c, 201);
        stop(&h, &mut c);
        let (last, news) = c.to_the_end();
        assert_eq!(last.map(|envelope| envelope.kind).as_deref(), Some("stopping"), "{way}: {news:?}");
        let last = news.iter().rev().find(|envelope| envelope.kind == "overview");
        assert_eq!(last.map(|envelope| minlength(&envelope.payload)), Some(201), "{way}");
    }
}

/// `stopping` is the last line of a connection, whatever stops the engine, and comes once.
#[test]
fn a_stop_says_why() {
    fn ok(c: &mut Client, payload: Value) {
        assert_eq!(c.ok("shutdown", payload), Value::Null);
    }
    fn scanning(h: &Harness) {
        h.insert("tok0", DISC_A);
        h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
    }
    let ways: [(&str, &str, fn(&Harness, &mut Client)); 7] = [
        ("shutdown for an update", "update", |_, c| ok(c, json!({"force": false, "reason": "update"}))),
        ("shutdown with no reason", "stop", |_, c| ok(c, json!({"force": false}))),
        ("force while a step runs", "stop", |h, c| {
            scanning(h);
            ok(c, json!({"force": true}));
        }),
        ("force for a restart while a step runs", "restart", |h, c| {
            scanning(h);
            ok(c, json!({"force": true, "reason": "restart"}));
        }),
        ("the shutdown handle", "stop", |h, _| h.shutdown_handle().shutdown(false)),
        ("the end of the program", "stop", |h, _| h.restart()),
        ("a part that fails", "restart", |h, _| {
            h.fail_drives();
            let _ = h.ended();
        }),
    ];
    for (way, reason, stop) in ways {
        let h = scripted(vec![("RunScan", StepScript::Hang)]);
        let (mut c, _) = opened(&h);
        stop(&h, &mut c);
        let (last, news) = c.to_the_end();
        let last = last.unwrap_or_else(|| panic!("{way}: the last line is no push of the news: {news:?}"));
        assert_eq!((last.kind.as_str(), &last.payload), ("stopping", &json!({"reason": reason})), "{way}");
        assert_eq!(news.iter().filter(|envelope| envelope.kind == "stopping").count(), 1, "{way}: {news:?}");
    }
}

/// WR-R8: without its drives' thread the engine would run on and see no disc.
#[test]
fn a_part_that_fails_ends_the_engine_unasked() {
    let h = scripted(vec![]);
    h.fail_drives();
    let (asked, stopped) = h.ended();
    assert!(!asked);
    assert_eq!(stopped, Err("lazymkv-engine: an engine thread panicked".to_string()));
    assert!(h.engine_log().contains("the drives' thread failed, so the engine ends"), "{}", h.engine_log());
}

#[test]
fn a_stop_that_was_asked_for_is_known_as_one() {
    let h = scripted(vec![]);
    let (mut c, _) = opened(&h);
    c.ok("shutdown", json!({"force": false}));
    assert_eq!(h.ended(), (true, Ok(())));
}

/// Else the watcher would start an engine again that somebody stopped. The step goes on after its cancel, so the forced
/// shutdown still waits for it when the thread fails.
#[test]
fn a_part_that_fails_during_an_asked_stop_leaves_it_one() {
    let slow = StepResult { event: None, message: None };
    let h = scripted(vec![("RunScan", StepScript::After(Duration::from_secs(3) * ci_factor(), slow))]);
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
    c.send("shutdown", json!({"force": true}));
    // A request is refused only while the forced shutdown waits.
    assert_eq!(c.err("history", json!({})), STOPPING);
    h.fail_drives();
    h.wait("the line of the failure", |h| {
        h.engine_log().contains("the drives' thread failed while the engine stops")
    });
    assert_eq!(c.err("history", json!({})), STOPPING, "the shutdown still waited");
    let (asked, stopped) = h.ended();
    assert!(asked && stopped.is_err(), "{asked}, {stopped:?}");
    let (last, news) = c.to_the_end();
    let last = last.unwrap_or_else(|| panic!("the last line is no push of the news: {news:?}"));
    assert_eq!((last.kind.as_str(), &last.payload), ("stopping", &json!({"reason": "stop"})));
}

/// The drives' thread fails, and the clients' thread after it, while `h`'s engine has yet to wait for something.
fn both_failures_are_logged(h: &Harness) {
    h.fail_drives();
    h.wait("the first failure", |h| h.engine_log().contains("the drives' thread failed, so the engine ends"));
    h.clients_failed();
    let _ = h.ended();
    assert!(h.engine_log().contains("the clients' thread failed while the engine stops"), "{}", h.engine_log());
}

#[test]
fn a_part_that_fails_while_the_last_step_ends_is_logged() {
    let slow = StepResult { event: None, message: None };
    let h = scripted(vec![("RunScan", StepScript::After(Duration::from_secs(3) * ci_factor(), slow))]);
    h.insert("tok0", DISC_A);
    h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
    both_failures_are_logged(&h);
}

/// No step runs, so nobody reads the messages while the engine waits for a start of the app.
#[test]
fn a_part_that_fails_at_the_very_end_of_a_stop_is_logged() {
    let h = scripted(vec![]);
    let app = h.use_app(QUICK);
    app.start_takes(LONG_START * ci_factor());
    h.restart();
    h.wait("the start is under way", |_| app.starts() == 1);
    both_failures_are_logged(&h);
}

/// The step goes on after its cancel, so the forced shutdown still waits for it when the program stops the engine.
#[test]
fn a_stop_while_a_forced_shutdown_waits_keeps_its_reason() {
    let slow = StepResult { event: None, message: None };
    let h = scripted(vec![("RunScan", StepScript::After(Duration::from_secs(3) * ci_factor(), slow))]);
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
    c.send("shutdown", json!({"force": true, "reason": "restart"}));
    // A request is refused only while the forced shutdown waits.
    assert_eq!(c.err("history", json!({})), STOPPING);
    h.restart();
    let (last, news) = c.to_the_end();
    let last = last.unwrap_or_else(|| panic!("the last line is no push of the news: {news:?}"));
    assert_eq!((last.kind.as_str(), &last.payload), ("stopping", &json!({"reason": "restart"})));
    assert_eq!(news.iter().filter(|envelope| envelope.kind == "stopping").count(), 1, "{news:?}");
}

/// The app takes the end of a connection without `stopping` for a crash, and then starts the engine's task. The step
/// goes on after its cancel, so the forced shutdown still waits for it when the new client comes.
#[test]
fn a_client_that_connects_during_a_forced_shutdown_hears_why_and_nothing_else() {
    let slow = StepResult { event: None, message: None };
    let h = scripted(vec![("RunScan", StepScript::After(Duration::from_secs(3) * ci_factor(), slow))]);
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
    c.send("shutdown", json!({"force": true, "reason": "update"}));
    // A request is refused only while the forced shutdown waits.
    assert_eq!(c.err("history", json!({})), STOPPING);
    let lines = Client::open(&h).whole_connection();
    assert_eq!(lines, [("stopping".to_string(), json!({"reason": "update"}))]);
    assert_eq!(c.err("history", json!({})), STOPPING, "the shutdown still waited");
}

/// The clients there were have heard why already, and the engine only waits for a start of the app to end.
#[test]
fn a_client_that_connects_at_the_very_end_of_a_stop_hears_why_too() {
    let h = scripted(vec![]);
    let app = h.use_app(QUICK);
    app.start_takes(LONG_START * ci_factor());
    h.restart();
    h.wait("the start is under way", |_| app.starts() == 1);
    let (mut c, _) = opened(&h);
    assert_eq!(c.ok("shutdown", json!({"force": false, "reason": "update"})), Value::Null);
    let mut late = Client::open(&h);
    assert!(!app.runs(), "the client came while the start lasted");
    assert_eq!(late.whole_connection(), [("stopping".to_string(), json!({"reason": "update"}))]);
}

// ---- Notices and the message channels ----

const HA_URL: &str = "http://ha.local:8123/api/webhook/hook-sentinel-7f3a";
const HOOK_URL: &str = "http://hooks.local/hook-sentinel-1c4b";

/// A stand-in harness whose notifications go to both webhooks, which answer, with a client.
fn with_webhooks() -> (Harness, Client) {
    let h = stand_in(&[DISC_A]);
    h.use_webhook_sink();
    h.secrets().set("ha_webhook_url", HA_URL).unwrap();
    h.secrets().set("webhook_url", HOOK_URL).unwrap();
    h.http().answer(HA_URL, 200, b"");
    h.http().answer(HOOK_URL, 200, b"");
    h.restart();
    let (c, _) = opened(&h);
    (h, c)
}

/// Each request to a webhook as its address and the object it carried.
fn posted(h: &Harness) -> Vec<(String, Value)> {
    let object = |body: &[u8]| serde_json::from_slice(body).unwrap();
    h.http().posts().iter().map(|(url, _, body)| (url.clone(), object(body))).collect()
}

/// Takes the filed disc out and puts it in again, which raises `already_ripped`.
fn insert_again(h: &Harness) {
    h.remove("tok0");
    h.insert("tok0", DISC_A);
    h.deliver();
}

#[test]
fn a_notice_is_the_object_the_webhooks_get() {
    let (h, mut c) = with_webhooks();
    h.insert("tok0", DISC_A);
    h.deliver();
    let notices = [c.next_notice(), c.next_notice()];
    assert_eq!((&notices[0]["event"], &notices[1]["event"]), (&json!("disc_done"), &json!("filed")));
    h.wait("four requests", |h| h.http().posts().len() == 4);
    let twice = notices.iter().flat_map(|n| [(HA_URL.to_string(), n.clone()), (HOOK_URL.to_string(), n.clone())]);
    assert_eq!(posted(&h), twice.collect::<Vec<_>>());
    c.ok("settings_set", json!({"messages": {"windows": false, "home_assistant": false, "webhook": false}}));
    insert_again(&h);
    assert_eq!(c.next_notice()["event"], json!("already_ripped"), "a notice comes whatever the settings say");
    // A stop waits for the notifier, so no request can still come.
    h.restart();
    assert_eq!(h.http().posts().len(), 4);
}

#[test]
fn switching_a_channel_off_counts_for_the_next_message() {
    let (h, mut c) = with_webhooks();
    h.insert("tok0", DISC_A);
    h.deliver();
    h.wait("four requests", |h| h.http().posts().len() == 4);
    let id = h.job_ids().pop().expect("the disc has a job");
    h.wait("the job is filed", |h| h.state_of(&id) == "Filed");
    c.ok("settings_set", json!({"messages": {"home_assistant": false}}));
    insert_again(&h);
    h.wait("the next message's request", |h| h.http().posts().len() > 4);
    h.restart();
    let after: Vec<(String, Value)> = posted(&h).split_off(4);
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!((after[0].0.as_str(), &after[0].1["event"]), (HOOK_URL, &json!("already_ripped")));
}

/// The one message about a disc that waits for the answers on what to keep has no job, and goes the way of the others.
#[test]
fn the_message_of_a_waiting_disc_goes_to_the_clients_and_to_the_channels_that_are_on() {
    let (h, mut c) = with_webhooks();
    c.ok("settings_set", json!({"keep": null, "messages": {"home_assistant": false}}));
    h.insert("tok0", DISC_A);
    h.deliver();
    let notice = c.next_notice();
    assert_eq!((&notice["event"], &notice["reason"]), (&json!("waiting"), &json!("answers")));
    assert_eq!((&notice["drive"], &notice["job_id"]), (&json!("tok0"), &Value::Null));
    // A stop waits for the notifier, so no request can still come. The disc is out, so the next start tells nothing.
    h.remove("tok0");
    h.deliver();
    h.restart();
    assert_eq!(posted(&h), [(HOOK_URL.to_string(), notice)]);
}

// ---- The message after a crash (the installer's watcher, task 3) ----

const RESTARTED: &str = "lazymkv stopped by itself and was started again. A disc in work repeats the step it was at. \
                         If this happens often, please report it.";

#[test]
fn an_engine_that_crashed_tells_the_app_once_it_says_hello() {
    let h = scripted(vec![]);
    h.restarted_after("0xC0000005");
    h.restart();
    let line = "the engine before this one ended by itself with the code 0xC0000005";
    assert!(h.engine_log().contains(line), "{}", h.engine_log());

    // Another client gets nothing, and does not use the message up.
    let (mut other, _) = opened(&h);
    other.ok("hello", hello_as("else"));
    let (mut app, _) = opened(&h);
    app.ok("hello", hello_as("app"));
    let notice = app.next_notice();
    assert_eq!(notice["event"], "engine_restarted");
    assert_eq!(notice["message"], RESTARTED);
    for key in ["job_id", "fingerprint", "title", "drive"] {
        assert_eq!(notice[key], Value::Null, "{key}");
    }
    // Once: not to a second hello, not to the next app, and not after the next start.
    app.ok("hello", hello_as("app"));
    let (mut next, _) = opened(&h);
    next.ok("hello", hello_as("app"));
    h.restart();
    let (mut later, _) = opened(&h);
    later.ok("hello", hello_as("app"));
    h.restart();
    for client in [&mut other, &mut app, &mut next, &mut later] {
        let (_, news) = client.to_the_end();
        assert!(news.iter().all(|envelope| envelope.kind != "notice"), "{news:?}");
    }
}

/// An app of another version passes over all that the engine tells, and after an update by hand the old one can still
/// be open (SP-E96).
#[test]
fn a_kept_message_waits_for_an_app_of_the_engines_version() {
    let h = scripted(vec![]);
    h.restarted_after("3");
    h.restart();
    let (mut older, _) = opened(&h);
    older.ok("hello", hello_of_an_older_app());
    let mut app = app_client(&h);
    assert_eq!(app.next_notice()["event"], "engine_restarted");
    h.restart();
    for client in [&mut older, &mut app] {
        let (_, news) = client.to_the_end();
        assert!(news.iter().all(|envelope| envelope.kind != "notice"), "{news:?}");
    }
}

/// `Client`'s reads set a notice aside until it is asked for, so the order is read from the lines themselves.
#[test]
fn the_message_of_a_crash_comes_after_the_ok_of_hello() {
    let h = scripted(vec![]);
    h.restarted_after("3");
    h.restart();
    let mut app = Client::open(&h);
    app.send("hello", hello_as("app"));
    let mut kinds: Vec<String> = Vec::new();
    while !kinds.iter().any(|kind| kind == "notice") {
        let line = app.lines.recv_timeout(WAIT * ci_factor()).expect("a line from the engine");
        let line: Value = serde_json::from_str(&line).unwrap();
        kinds.extend(line["type"].as_str().filter(|kind| ["ok", "notice"].contains(kind)).map(str::to_string));
    }
    assert_eq!(kinds, ["ok", "notice"]);
}

#[test]
fn the_message_of_a_crash_goes_to_the_webhooks_that_are_on_with_no_client() {
    let (h, _) = with_webhooks();
    h.restarted_after("3");
    h.restart();
    // A stop waits for the notifier, so no request can still come.
    h.restart();
    let both = posted(&h);
    assert_eq!(both.iter().map(|(url, _)| url.as_str()).collect::<Vec<_>>(), [HA_URL, HOOK_URL]);
    for (_, body) in &both {
        assert_eq!((&body["event"], &body["message"]), (&json!("engine_restarted"), &json!(RESTARTED)));
    }
    let (mut c, _) = opened(&h);
    c.ok("settings_set", json!({"messages": {"webhook": false}}));
    h.restarted_after("3");
    h.restart();
    h.restart();
    let after: Vec<(String, Value)> = posted(&h).split_off(2);
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!((after[0].0.as_str(), &after[0].1["event"]), (HA_URL, &json!("engine_restarted")));
}

// ---- The notice about a new version (the installer's pull request 3) ----

const DAY: u64 = 86_400;
const CHECK_FILE: &str = "version-check.json";
const IS_OUT: &str = "lazymkv 0.2.0 is out. You have 0.1.0. You can download it from the lazymkv page on GitHub. \
                      Nothing is installed by itself.";

/// Both webhooks, and an engine that takes itself for version 0.1.0.
fn first_release() -> (Harness, Client) {
    let (h, _) = with_webhooks();
    h.own_version(Some("0.1.0"));
    h.restart();
    let (c, _) = opened(&h);
    (h, c)
}

/// GitHub's newest release is `version`, once the answers before this one are used.
fn release(h: &Harness, version: &str) {
    let answer = json!({"tag_name": format!("v{version}"), "name": "Made up"}).to_string();
    h.http().answer(LATEST_RELEASE_URL, 200, answer.as_bytes());
}

/// How often GitHub was asked.
fn asked(h: &Harness) -> usize {
    h.http().requests().iter().filter(|(url, _)| url == LATEST_RELEASE_URL).count()
}

/// The look whose timer lasts `minutes`, at `at` seconds after `START`. It has ended when the engine has answered a
/// request sent after it; a request to GitHub that it made can still be under way.
fn look(h: &Harness, c: &mut Client, minutes: u32, at: u64) {
    common::clock_at(h, at);
    h.timers().fire_lasting(minutes);
    c.ok("history", json!({}));
}

/// What version-check.json holds; None while there is none.
fn kept(h: &Harness) -> Option<Value> {
    fs::read(h.data().join(CHECK_FILE)).ok().map(|bytes| serde_json::from_slice(&bytes).unwrap())
}

/// Waits until the engine has noted an answer that names `version`.
fn noted(h: &Harness, version: &str) {
    h.wait("the answer is noted", |h| kept(h).is_some_and(|kept| kept["newest"] == version));
}

/// Changes one key of the harness's settings.json.
fn set_in_file(h: &Harness, key: &str, value: Value) {
    let path = h.data().join("settings.json");
    let mut settings: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    settings[key] = value;
    fs::write(&path, settings.to_string()).unwrap();
}

/// The versions of the notices among `news`, all of which must be of this kind.
fn versions_told(news: &[Envelope]) -> Vec<String> {
    let notices = news.iter().filter(|envelope| envelope.kind == "notice").map(|envelope| &envelope.payload);
    let version = |notice: &Value| notice["version"].as_str().unwrap_or_else(|| panic!("{notice}")).to_string();
    notices.map(version).collect()
}

#[test]
fn a_new_version_is_told_once_and_stays_in_the_overview() {
    let (h, mut c) = first_release();
    c.ok("hello", hello_as("app"));
    release(&h, "0.2.0");
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
    let notice = c.next_notice();
    assert_eq!(notice, json!({"event": "new_version", "version": "0.2.0", "job_id": null, "fingerprint": null,
        "title": null, "drive": null, "message": IS_OUT, "time": START,
        "plain": {"about": "lazymkv", "said": IS_OUT}}));
    c.until_overview(|overview| overview["new_version"] == "0.2.0");
    let file = json!({"format": "lazymkv version check v1", "asked_unix": START, "newest": "0.2.0", "told": "0.2.0"});
    assert_eq!(kept(&h), Some(file));

    // A stop waits for the notifier, so no request can still come.
    h.restart();
    assert_eq!(posted(&h), [(HA_URL.to_string(), notice.clone()), (HOOK_URL.to_string(), notice)]);
    let (mut c, snapshot) = opened(&h);
    assert_eq!((&snapshot["new_version"], asked(&h)), (&json!("0.2.0"), 1));
    c.ok("hello", hello_as("app"));
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, DAY);
    h.wait("GitHub is asked again", |h| asked(h) == 2);
    h.settle();
    h.restart();
    assert_eq!(versions_told(&c.to_the_end().1), [""; 0]);
    assert_eq!(posted(&h).len(), 2);
}

#[test]
fn github_is_asked_once_a_day() {
    let (h, mut c) = first_release();
    release(&h, "0.1.0");
    assert_eq!(h.timers().pending(), [VERSION_FIRST_LOOK_MINUTES]);
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
    noted(&h, "0.1.0");
    assert_eq!(h.timers().pending(), [VERSION_LOOK_MINUTES]);
    look(&h, &mut c, VERSION_LOOK_MINUTES, DAY - 1);
    h.restart();
    let (mut c, snapshot) = opened(&h);
    assert_eq!(snapshot["new_version"], Value::Null);
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, DAY - 1);
    // The time is written before GitHub is asked, so an old one says that no request is under way.
    assert_eq!((kept(&h).unwrap()["asked_unix"].as_u64(), asked(&h)), (Some(START), 1));
    look(&h, &mut c, VERSION_LOOK_MINUTES, DAY);
    assert_eq!(kept(&h).unwrap()["asked_unix"].as_u64(), Some(START + DAY));
    h.wait("GitHub is asked again", |h| asked(h) == 2);
    h.settle();
    h.restart();
    assert_eq!((versions_told(&c.to_the_end().1), posted(&h)), (vec![], vec![]));
}

#[test]
fn nothing_is_asked_before_it_may_be() {
    let prepared = |h: &Harness, case: &str| match case {
        "switched off" => set_in_file(h, "version_check", json!(false)),
        "not set up" => set_in_file(h, "setup_done", json!(false)),
        "damaged" => fs::write(h.data().join("settings.json"), r#"{"version_check": false, "x"#).unwrap(),
        "no release" => h.own_version(Some("0.0.0")),
        "no version" => h.own_version(None),
        "all is well" => {}
        other => panic!("{other}"),
    };
    for (case, asks) in [
        ("switched off", false),
        ("not set up", false),
        ("damaged", false),
        ("no release", false),
        ("no version", false),
        ("all is well", true),
    ] {
        let h = scripted(vec![]);
        h.own_version(Some("0.1.0"));
        prepared(&h, case);
        h.restart();
        release(&h, "0.2.0");
        let (mut c, _) = opened(&h);
        let looks = !["no release", "no version"].contains(&case);
        assert_eq!(h.timers().pending() == [VERSION_FIRST_LOOK_MINUTES], looks, "{case}");
        look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
        look(&h, &mut c, VERSION_LOOK_MINUTES, 2 * DAY);
        assert_eq!(kept(&h).is_some(), asks, "{case}");
        h.settle();
        assert_eq!(asked(&h) > 0, asks, "{case}");
    }
}

#[test]
fn a_switch_that_is_turned_off_silences_an_answer_that_is_on_its_way() {
    let (h, mut c) = first_release();
    c.ok("hello", hello_as("app"));
    release(&h, "0.2.0");
    let gate = h.http().gate(LATEST_RELEASE_URL);
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
    h.wait("GitHub is asked", |h| asked(h) == 1);
    c.ok("settings_set", json!({"version_check": false}));
    gate.open();
    h.settle();
    assert_eq!(kept(&h).unwrap()["newest"], Value::Null);
    c.ok("settings_set", json!({"version_check": true}));
    look(&h, &mut c, VERSION_LOOK_MINUTES, DAY);
    assert_eq!(c.next_notice()["version"], "0.2.0");
    c.until_overview(|overview| overview["new_version"] == "0.2.0");
    // The line goes with the switch, and comes back with it.
    c.ok("settings_set", json!({"version_check": false}));
    c.until_overview(|overview| overview["new_version"] == Value::Null);
    c.ok("settings_set", json!({"version_check": true}));
    c.until_overview(|overview| overview["new_version"] == "0.2.0");
    h.restart();
    assert_eq!(versions_told(&c.to_the_end().1), [""; 0]);
    assert_eq!(posted(&h).len(), 2);
}

#[test]
fn without_the_app_the_message_is_kept_and_a_newer_one_takes_its_place() {
    let (h, mut c) = first_release();
    release(&h, "0.2.0");
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
    noted(&h, "0.2.0");
    release(&h, "0.3.0");
    look(&h, &mut c, VERSION_LOOK_MINUTES, DAY);
    noted(&h, "0.3.0");
    h.wait("both webhooks have both", |h| h.http().posts().len() == 4);
    let told: Vec<Value> = posted(&h).into_iter().map(|(_, body)| body["version"].clone()).collect();
    assert_eq!(told, ["0.2.0", "0.2.0", "0.3.0", "0.3.0"]);
    let (mut app, _) = opened(&h);
    app.ok("hello", hello_as("app"));
    assert_eq!(app.next_notice()["version"], "0.3.0");
    let (mut next, _) = opened(&h);
    next.ok("hello", hello_as("app"));
    h.restart();
    for client in [&mut c, &mut app, &mut next] {
        assert_eq!(versions_told(&client.to_the_end().1), [""; 0]);
    }
}

/// It would be told to nobody else, since each version is told once (SP-E96).
#[test]
fn a_new_version_is_kept_while_only_an_app_of_another_version_is_there() {
    let (h, mut older) = first_release();
    older.ok("hello", hello_of_an_older_app());
    release(&h, "0.2.0");
    look(&h, &mut older, VERSION_FIRST_LOOK_MINUTES, 0);
    noted(&h, "0.2.0");
    let mut app = app_client(&h);
    assert_eq!(app.next_notice()["version"], "0.2.0");
    h.restart();
    for client in [&mut older, &mut app] {
        assert_eq!(versions_told(&client.to_the_end().1), [""; 0]);
    }
}

/// A message that is kept for the app is out of date when it speaks of a version that was taken back, or when the user
/// wants to hear of none any more.
#[test]
fn a_kept_message_that_is_out_of_date_is_not_given_to_the_app() {
    for (case, line) in [("taken back", json!("0.2.1")), ("switched off", Value::Null)] {
        let (h, mut c) = first_release();
        release(&h, "0.3.0");
        look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
        noted(&h, "0.3.0");
        if case == "taken back" {
            release(&h, "0.2.1");
            look(&h, &mut c, VERSION_LOOK_MINUTES, DAY);
            noted(&h, "0.2.1");
        } else {
            c.ok("settings_set", json!({"version_check": false}));
        }
        h.settle();
        let (mut app, snapshot) = opened(&h);
        assert_eq!(snapshot["new_version"], line, "{case}");
        app.ok("hello", hello_as("app"));
        h.restart();
        assert_eq!(versions_told(&app.to_the_end().1), [""; 0], "{case}");
    }
}

#[test]
fn a_message_of_a_crash_is_kept_beside_the_one_of_a_new_version() {
    let (h, _) = first_release();
    h.restarted_after("3");
    h.restart();
    release(&h, "0.2.0");
    let (mut c, _) = opened(&h);
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
    noted(&h, "0.2.0");
    c.ok("hello", hello_as("app"));
    let events = [c.next_notice()["event"].clone(), c.next_notice()["event"].clone()];
    assert_eq!(events, ["engine_restarted", "new_version"]);
}

#[test]
fn no_answer_is_one_line_in_the_log() {
    let (h, mut c) = first_release();
    h.http().answer(LATEST_RELEASE_URL, 404, br#"{"message": "Not Found"}"#);
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
    let line = "GitHub gave no version number: HTTP 404\n";
    h.wait("the line in the log", |h| h.engine_log().contains(line));
    look(&h, &mut c, VERSION_LOOK_MINUTES, 3600);
    let file = json!({"format": "lazymkv version check v1", "asked_unix": START, "newest": null, "told": null});
    assert_eq!((kept(&h), asked(&h)), (Some(file), 1));
    h.restart();
    assert_eq!(h.engine_log().matches("GitHub").count(), 1, "{}", h.engine_log());
    assert_eq!((versions_told(&c.to_the_end().1), posted(&h)), (vec![], vec![]));
}

#[test]
fn a_file_that_cannot_be_written_keeps_github_unasked() {
    let (h, mut c) = first_release();
    release(&h, "0.2.0");
    // Neither a file nor a rename takes the place of a folder.
    fs::create_dir(h.data().join(CHECK_FILE)).unwrap();
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
    look(&h, &mut c, VERSION_LOOK_MINUTES, 3600);
    let line = "version-check.json could not be written, so GitHub is not asked: ";
    assert_eq!(h.engine_log().matches(line).count(), 1, "{}", h.engine_log());
    h.settle();
    assert_eq!(asked(&h), 0);
}

#[test]
fn a_damaged_file_is_begun_anew() {
    let (h, _) = first_release();
    release(&h, "0.2.0");
    fs::write(h.data().join(CHECK_FILE), "{").unwrap();
    h.restart();
    let line = "version-check.json is dropped, so GitHub is asked anew: ";
    assert_eq!(h.engine_log().matches(line).count(), 1, "{}", h.engine_log());
    let (mut c, _) = opened(&h);
    look(&h, &mut c, VERSION_FIRST_LOOK_MINUTES, 0);
    noted(&h, "0.2.0");
    assert_eq!(kept(&h).unwrap()["told"], "0.2.0");
}

/// Its row passes and says so, and nobody is asked, also for an address that would not pass.
#[test]
fn the_selftest_asks_no_channel_that_is_switched_off() {
    let h = scripted(vec![]);
    h.secrets().set("ha_webhook_url", HA_URL).unwrap();
    h.secrets().set("webhook_url", "not an address").unwrap();
    let (mut c, _) = opened(&h);
    c.ok("settings_set", json!({"messages": {"home_assistant": false, "webhook": false}}));
    let result = c.ok("run_selftest", Value::Null);
    for name in ["ha_webhook_url", "webhook_url"] {
        let checks = result["checks"].as_array().unwrap();
        let row = checks.iter().find(|row| row["name"] == json!(name)).unwrap_or_else(|| panic!("no {name}"));
        assert_eq!((&row["ok"], &row["detail"]), (&json!(true), &json!("switched off; it sends nothing")), "{name}");
    }
    assert!(h.http().connects().is_empty(), "{:?}", h.http().connects());
}

// ---- The progress of the whole disc ----

/// Makes the stand-in sleep after each of `lines` of its response for `needle`, 0 being before the first one, longer
/// than the second between two progress pushes of a job, so that the progress which follows is pushed. Returns the path
/// of what the response prints.
fn pause_after(h: &Harness, scenario: &str, needle: &str, lines: &[usize]) -> PathBuf {
    let path = h.tools().join(scenario);
    let mut read: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let responses = read["responses"].as_array_mut().unwrap();
    let named = |response: &&mut Value| response["args_contain"].as_array().unwrap().contains(&json!(needle));
    let response = responses.iter_mut().find(named).unwrap_or_else(|| panic!("no response for {needle}"));
    response["pauses"] = lines.iter().map(|line| json!({"after_line": line, "ms": 1500})).collect();
    let printed = h.tools().join(response["stdout"].as_str().unwrap());
    fs::write(&path, read.to_string()).unwrap();
    printed
}

fn pause_before(h: &Harness, scenario: &str, needle: &str) {
    pause_after(h, scenario, needle, &[0]);
}

/// The progress payloads until the job's state is `state`.
fn progress_until(c: &mut Client, state: &str) -> Vec<Value> {
    let mut seen = Vec::new();
    loop {
        let envelope = c.push();
        match envelope.kind.as_str() {
            "progress" => seen.push(envelope.payload),
            "job_update" if envelope.payload["state"]["state"] == json!(state) => return seen,
            _ => {}
        }
    }
}

fn of_step<'a>(progress: &'a [Value], step: &str, title: &str) -> Vec<&'a Value> {
    let of = |payload: &&Value| payload["step"] == json!(step) && payload["title"] == json!(title);
    progress.iter().filter(of).collect()
}

#[test]
fn the_progress_of_a_rip_says_how_much_of_the_disc_is_done() {
    // Two titles of the disc are ripped.
    let h = stand_in(&[DISC_A, "movie-direct-rivals"]);
    pause_before(&h, "makemkvcon64.json", "t01-00801");
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.deliver();
    let progress = progress_until(&mut c, "NeedsReview");
    let id = h.job_ids().pop().expect("the disc has a job");
    let plan = h.record(&id).plan.expect("the job has a plan");
    let size = |key: &str| {
        let title = plan.wanted_titles().find(|title| title.key == key);
        title.and_then(|title| title.size).unwrap_or_else(|| panic!("no size for {key}")) as f64
    };
    let (first, second) = (size("t00-00800"), size("t01-00801"));
    let rips = of_step(&progress, "RipTitle", "t01-00801");
    assert!(!rips.is_empty(), "no progress of the second title: {progress:?}");
    for payload in rips {
        let fraction = payload["fraction"].as_f64().unwrap();
        let overall = payload["overall"].as_f64().unwrap_or_else(|| panic!("no overall in {payload}"));
        let expected = (first + fraction * second) / (first + second);
        assert!((overall - expected).abs() < 1e-9, "{overall} is not {expected} in {payload}");
    }

    // A remux is no part of copying the disc.
    let h = stand_in(&[DISC_A]);
    pause_before(&h, "ffmpeg-files.json", ".partial");
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.deliver();
    let progress = progress_until(&mut c, "Filed");
    let remuxes = of_step(&progress, "Remux", "t00-00800");
    assert!(!remuxes.is_empty(), "no progress of the remux: {progress:?}");
    for payload in remuxes {
        assert!(!payload.as_object().unwrap().contains_key("overall"), "{payload}");
    }
}

/// MakeMKV counts to the end while it looks for the drives, and again from nothing while it opens the disc and while it
/// copies. A client hears of the copy alone, so the share of the disc never falls. While the disc opens for the second
/// title, a client that is there and one that comes then hold the share of the first.
#[test]
fn the_share_of_the_disc_does_not_fall_while_makemkv_opens_it_for_the_next_title() {
    let h = stand_in(&[DISC_A, "movie-direct-rivals"]);
    let opening = concat!(
        "PRGT:5018,0,\"Scanning CD-ROM devices\"\nPRGV:65536,65536,65536\n",
        "PRGT:3404,0,\"Opening Blu-ray disc\"\nPRGV:0,13107,65536\n",
        "PRGT:5024,0,\"Saving all titles to MKV files\"\n"
    );
    // Before each of the opening's two shares, and before the first one of the copy, which comes after three messages.
    let rip = pause_after(&h, "makemkvcon64.json", "t01-00801", &[1, 3, 8]);
    let copy = fs::read_to_string(&rip).unwrap();
    assert!(copy.lines().nth(3).unwrap().starts_with("PRGV:"), "{copy}");
    fs::write(&rip, format!("{opening}{copy}")).unwrap();
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.deliver();
    let mut progress = Vec::new();
    while progress.last().is_none_or(|payload: &Value| payload["title"] != json!("t01-00801")) {
        let envelope = c.push();
        if envelope.kind == "progress" {
            progress.push(envelope.payload);
        }
    }
    let (mut late, _) = opened(&h);
    let first = late.push();
    assert_eq!((first.kind.as_str(), Some(&first.payload)), ("progress", progress.last()));
    progress.extend(progress_until(&mut c, "NeedsReview"));
    let mut of_the_late = vec![first.payload];
    of_the_late.extend(progress_until(&mut late, "NeedsReview"));
    for progress in [&progress, &of_the_late] {
        let of_the_second = of_step(progress, "RipTitle", "t01-00801");
        let fractions: Vec<&Value> = of_the_second.iter().map(|payload| &payload["fraction"]).take(2).collect();
        assert_eq!(fractions, [&json!(0.0), &json!(0.5)], "{progress:?}");
        let shares: Vec<f64> = progress.iter().filter_map(|payload| payload["overall"].as_f64()).collect();
        assert!(shares[0] > 0.0 && shares.is_sorted(), "{shares:?}");
    }
}

// ---- The drives ----

#[test]
fn a_drive_goes_from_empty_to_reading_to_disc() {
    let h = scripted(vec![]);
    // The client first: its snapshot could show the drives already, and then no overview would be owed.
    let (mut c, _) = opened(&h);
    h.host().set_optical_drives(&["tok0", "tok1"]);
    c.until_overview(|o| drives(o) == ["tok0 empty", "tok1 empty"]);
    h.insert("tok0", DISC_A);
    h.deliver();
    let with_disc = c.until_overview(|o| drives(o)[0].starts_with("tok0 disc"));
    assert_eq!(drives(&with_disc), ["tok0 disc MOVIE-DIRECT", "tok1 empty"]);
    h.remove("tok0");
    h.deliver();
    c.until_overview(|o| drives(o) == ["tok0 empty", "tok1 empty"]);
}

/// Something is in the drive, so it is not empty, and the failure has its own message.
#[test]
fn a_disc_that_cannot_be_read_is_a_disc_without_a_label() {
    let h = scripted(vec![]);
    let blank = h.data().join("../volumes/blank");
    fs::create_dir_all(&blank).unwrap();
    let (mut c, _) = opened(&h);
    h.insert_root("tok0", &blank);
    h.deliver();
    c.until_overview(|o| drives(o) == ["tok0 disc"]);
    assert!(h.engine_log().contains("tok0: the disc's fingerprint could not be computed: "));
}

/// The job waits for a missing tool, so the drive's name comes with a listing long after the disc's own overviews.
#[test]
fn a_drives_name_comes_with_makemkvs_listing() {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &[DISC_A], settings);
    let stored: Value = serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    let tool = PathBuf::from(stored["tool_paths"]["makemkvcon"].as_str().unwrap());
    let aside = tool.with_extension("aside");
    fs::rename(&tool, &aside).unwrap();
    h.restart();
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.deliver();
    let job = c.until_state(None, "AwaitingTool")["id"].clone();
    let disc = c.until_overview(|o| drives(o).iter().any(|drive| drive.starts_with("tok0 disc")));
    assert_eq!(disc["drives"][0]["name"], Value::Null);
    while c.next_overview_within(SILENCE).is_some() {}
    fs::rename(&aside, &tool).unwrap();
    c.ok("retry", json!({"job": job}));
    let named = c.next_overview();
    assert_eq!(named["drives"][0]["name"], json!("BD-RE SYNTHETIC DRIVE 1.00 SERIAL"));
    assert_eq!(drives(&named), drives(&disc), "nothing else has changed");
}

/// SP-E80, over the copy of a whole disc: every update of the job says that its disc is in until it is out, and none
/// does from then on. The drive says that it is empty, and the step that opens it says that it is done. Either can
/// reach the engine first: the update of `Ejected` is without the disc already, or it still has it and one more
/// update follows.
#[test]
fn a_job_says_where_its_disc_is_until_it_is_out() {
    let h = stand_in(&[DISC_A]);
    let (mut c, _) = opened(&h);
    let is_update = |envelope: &Envelope| envelope.kind == "job_update";
    let place = |update: &Envelope| update.payload.get("disc").cloned();
    let is = |e: &Envelope, state: &str| is_update(e) && e.payload["state"]["state"] == json!(state);
    h.insert("tok0", DISC_A);
    h.deliver();
    let told = c.until("a job without its disc", |e| is_update(e) && place(e).is_none());
    let (out, before) = told.split_last().expect("the disc is out");
    let updates: Vec<&Envelope> = told.iter().filter(|envelope| is_update(envelope)).collect();
    assert!(is(updates[0], "Detected"), "{}", updates[0].payload);
    for update in before.iter().filter(|envelope| is_update(envelope)) {
        assert_eq!(place(update), Some(json!("in")), "{}", update.payload);
    }
    let ejected = told.iter().position(|e| is(e, "Ejected")).expect("the place goes no earlier than that");
    // When the step came first, the job says so before its drive does.
    let drives_say = |e: &Envelope| e.kind == "overview" && drives(&e.payload) == ["tok0 empty"];
    assert!(!told[ejected..].iter().any(drives_say), "{told:?}");

    if !is(out, "Filed") {
        for update in c.until("Filed", |e| is(e, "Filed")).iter().filter(|envelope| is_update(envelope)) {
            assert_eq!(place(update), None, "{}", update.payload);
        }
    }
}

// ---- The desktop app ----

const NOT_THE_APP: &str = "ui_quit is for the desktop app, after its hello";
const STARTED: &str = "the desktop app was started";
/// All crates of the workspace have one version.
const SAID_HELLO: &str = concat!("the desktop app said hello (", env!("CARGO_PKG_VERSION"), ")");
const GAVE_UP: &str = "the desktop app did not stay open; no more tries until the engine's next start";
const SILENT: &str = "the desktop app runs, but it has not reported to the engine";
/// A start that is still under way when a test has done what it does meanwhile; times `ci_factor`.
const LONG_START: Duration = Duration::from_secs(3);
/// Short waits, so that a test sees many looks. The three more starts in ten minutes are the real ones.
const QUICK: AppTimes = AppTimes {
    look: Duration::from_millis(200),
    again: Duration::from_millis(50),
    window: Duration::from_secs(600),
    most: 3,
};

/// The hello of a client that has the engine's version.
fn hello_as(client: &str) -> Value {
    json!({"client": client, "version": lazymkv_core::VERSION})
}

/// The hello of an app that was not updated with the engine.
fn hello_of_an_older_app() -> Value {
    json!({"client": "app", "version": "0.0.0-older"})
}

/// What engine.log says of the desktop app, without the times. `SILENT` is left out: with the `QUICK` looks it comes
/// wherever a slow PC takes a moment to say hello. `silent_lines` counts it.
fn app_lines(h: &Harness) -> Vec<String> {
    let mut lines = all_app_lines(h);
    lines.retain(|said| said != SILENT);
    lines
}

fn silent_lines(h: &Harness) -> usize {
    all_app_lines(h).iter().filter(|said| *said == SILENT).count()
}

fn all_app_lines(h: &Harness) -> Vec<String> {
    let said = |line: &str| line.split_once(' ').map(|(_, said)| said.to_string());
    h.engine_log().lines().filter_map(said).filter(|said| said.starts_with("the desktop app ")).collect()
}

/// A client that said hello as the app.
fn app_client(h: &Harness) -> Client {
    let (mut client, _) = opened(h);
    client.ok("hello", hello_as("app"));
    client
}

#[test]
fn hello_is_answered_with_the_engines_version_and_start() {
    let h = scripted(vec![]);
    let (mut c, snapshot) = opened(&h);
    let engine = json!({"version": lazymkv_core::VERSION, "started_unix": 1_792_800_000});
    assert_eq!(c.ok("hello", hello_as("else")), engine);
    assert_eq!(app_lines(&h), [""; 0], "another client changes nothing");
    for _ in 0..2 {
        assert_eq!(c.ok("hello", hello_as("app")), engine);
    }
    assert_eq!(snapshot["engine"], engine);
    assert_eq!(app_lines(&h), [SAID_HELLO], "one line for each app, not for each hello");
}

#[test]
fn only_the_app_may_close_the_icon() {
    let h = scripted(vec![]);
    let ((mut silent, _), (mut other, _)) = (opened(&h), opened(&h));
    other.ok("hello", hello_as("else"));
    let mut app = app_client(&h);
    for client in [&mut silent, &mut other] {
        assert_eq!(client.err("ui_quit", Value::Null), NOT_THE_APP);
    }
    assert_eq!(app_lines(&h), [SAID_HELLO]);
    assert_eq!(app.ok("ui_quit", Value::Null), Value::Null);
    assert_eq!(app_lines(&h), [SAID_HELLO, "the desktop app was closed by the user"]);
}

#[test]
fn the_engine_starts_the_app_and_starts_it_again_after_a_crash() {
    let h = scripted(vec![]);
    let app = h.use_app(QUICK);
    h.restart();
    h.wait("the app is started", |h| app_lines(h) == [STARTED]);
    let client = app_client(&h);
    app.set_runs(false);
    drop(client);
    h.wait("the app is started again", |h| app_lines(h) == [STARTED, SAID_HELLO, STARTED]);
    // This one runs and says no hello, so the engine looks again and again. It says so once, and starts none beside it.
    h.wait("the log names the app that says nothing", |h| silent_lines(h) == 1);
    std::thread::sleep(QUICK.look * 5);
    assert_eq!((silent_lines(&h), app.starts()), (1, 2));
}

#[test]
fn an_app_the_user_closed_is_watched_again_once_the_user_opens_it() {
    let h = scripted(vec![]);
    let app = h.use_app(QUICK);
    h.restart();
    h.wait("the app is started", |h| app_lines(h) == [STARTED]);
    let mut client = app_client(&h);
    client.ok("ui_quit", Value::Null);
    app.set_runs(false);
    drop(client);
    std::thread::sleep(QUICK.look * 5);
    assert_eq!(app.starts(), 1, "the user closed it");
    app.set_runs(true);
    let client = app_client(&h);
    app.set_runs(false);
    drop(client);
    h.wait("the app is started again", |_| app.starts() == 2);
}

#[test]
fn a_start_that_fails_is_one_line_in_the_log_for_each_try_and_no_disc_waits() {
    let h = stand_in(&[DISC_A]);
    let app = h.use_app(QUICK);
    app.fail_start(Some("no such program"));
    h.restart();
    h.insert("tok0", DISC_A);
    h.wait("the disc is filed", |h| h.job_ids().first().is_some_and(|id| h.state_of(id) == "Filed"));
    h.wait("the engine gives up", |h| app_lines(h).len() == 5);
    std::thread::sleep(QUICK.look * 5);
    let lines = app_lines(&h);
    let count = |line: &str| lines.iter().filter(|said| *said == line).count();
    let failed = count("the desktop app could not be started: no such program");
    assert_eq!((failed, count(GAVE_UP), lines.len(), app.starts()), (4, 1, 5, 4), "{lines:?}");
}

/// Each start works, and each app ends at once, before its hello.
#[test]
fn an_app_that_ends_at_once_is_started_four_times_and_no_more() {
    let h = scripted(vec![]);
    let app = h.use_app(QUICK);
    app.comes_up(false);
    h.restart();
    h.wait("the engine gives up", |h| app_lines(h).last().is_some_and(|said| said == GAVE_UP));
    std::thread::sleep(QUICK.look * 5);
    assert_eq!(app_lines(&h), [STARTED, STARTED, STARTED, STARTED, GAVE_UP]);
    assert_eq!((app.starts(), silent_lines(&h)), (4, 0));
}

/// A virus scan can hold up a start for longer than the ten seconds between two looks.
#[test]
fn a_start_that_lasts_gets_no_second_one_beside_it() {
    let h = scripted(vec![]);
    let app = h.use_app(QUICK);
    app.start_takes(LONG_START * ci_factor());
    h.restart();
    h.wait("the start is under way", |_| app.starts() == 1);
    // The start has a thread of its own, so the engine answers while it lasts.
    let (mut c, _) = opened(&h);
    c.ok("history", json!({}));
    assert!(!app.runs(), "the engine answered only once the start was over");
    // Several looks find the start under way, which is no app that says nothing.
    std::thread::sleep(QUICK.look * 5);
    assert_eq!(silent_lines(&h), 0);
    assert!(!app.runs(), "the start was over before the looks");
    h.wait("the app runs", |_| app.runs());
    assert_eq!(app.starts(), 1);
}

/// The stop waits for the start, and the start's own thread writes its line, so no stop loses it.
#[test]
fn a_stop_while_a_start_lasts_leaves_its_line_in_the_log() {
    let h = scripted(vec![]);
    let app = h.use_app(QUICK);
    app.start_takes(LONG_START * ci_factor());
    h.restart();
    h.wait("the start is under way", |_| app.starts() == 1);
    let (mut c, _) = opened(&h);
    assert_eq!(c.ok("shutdown", json!({"force": false})), Value::Null);
    assert!(!app.runs(), "the stop came while the start lasted");
    assert!(h.wait_for_exit(WAIT * ci_factor()), "the engine did not stop");
    assert_eq!(app_lines(&h), [STARTED]);
}

/// The version is the client's own word, so it can neither add a line to the log nor fill it.
#[test]
fn a_hellos_version_is_logged_without_control_characters_and_cut() {
    let h = scripted(vec![]);
    let (mut c, _) = opened(&h);
    let version = format!("1.\r\n\u{1b}2{}", "x".repeat(50));
    c.ok("hello", json!({"client": "app", "version": version}));
    assert_eq!(app_lines(&h), [format!("the desktop app said hello (1.2{})", "x".repeat(37))]);
}

#[test]
fn an_engine_without_an_app_program_starts_nothing() {
    let h = scripted(vec![]);
    drop(app_client(&h));
    std::thread::sleep(SILENCE);
    assert_eq!(app_lines(&h), [SAID_HELLO]);
}

/// The app runs and has said no hello, so a look for it is always due. It ends while the engine waits for its step.
#[test]
fn a_stopping_engine_starts_nothing() {
    let slow = StepResult { event: None, message: None };
    let h = scripted(vec![("RunScan", StepScript::After(Duration::from_secs(3) * ci_factor(), slow))]);
    let app = h.use_app(QUICK);
    h.restart();
    h.wait("the app is started", |h| app_lines(h) == [STARTED]);
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC_A);
    h.wait("the scan runs", |h| h.steps().calls() == ["RunScan"]);
    c.send("shutdown", json!({"force": true}));
    // A request is refused only while the forced shutdown waits.
    assert_eq!(c.err("history", json!({})), STOPPING);
    app.set_runs(false);
    assert!(h.wait_for_exit(WAIT * ci_factor()), "the engine did not stop");
    assert_eq!(app.starts(), 1);
}
