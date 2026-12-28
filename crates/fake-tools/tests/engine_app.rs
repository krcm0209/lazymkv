//! What the engine tells a connected client without being asked, over the in-memory transport (the desktop app's
//! design, part 11; the desktop app's engine part, tasks 2 to 5).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Client, WAIT};
use lazymkv_core::job::Event;
use lazymkv_engine::testkit::{ci_factor, Harness, StepScript};
use lazymkv_engine::StepResult;
use lazymkv_platform::SecretStore;
use serde_json::{json, Value};

/// A disc name `Harness::insert` builds a synthetic volume for, labelled `MOVIE-DIRECT`.
const DISC_A: &str = "movie-direct";
/// How long a test listens before it says that no overview came: longer than the second between two of them.
const SILENCE: Duration = Duration::from_millis(1500);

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
        assert_eq!(c.line(), None, "{way}: the connection ends");
        let mut last = None;
        while let Some(overview) = c.next_overview_within(Duration::ZERO) {
            last = Some(minlength(&overview));
        }
        assert_eq!(last, Some(201), "{way}");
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
