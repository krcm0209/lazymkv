//! The IPC server over the in-memory transport (design parts 3.7, 3.8, 9.1 to 9.4; Ruling S12).

mod common;

use std::fs;
use std::io::BufRead;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use common::{end_hangs_after_10_s, file_with_both_subtitles, file_with_one_subtitle, Client, WAIT};
use lazymkv_clients::{record_url, search_url, OFFLINE};
use lazymkv_core::decision::Disposition;
use lazymkv_core::ipc::{read_reply, Reply, CANCELLED, MAKEMKV_STAYS, MAX_LINE_BYTES, SHARE_HOLDS_A_FILE};
use lazymkv_core::job::{Action, Event, Failure, FailureClass, Held, NotifyEvent, State, Tool, WaitReason};
use lazymkv_core::lookup::name::disc_name;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::plan::tv::{AssignedEpisode, SeasonSession};
use lazymkv_core::plan::Mode;
use lazymkv_core::record::{JobRecord, TuningCopy, JOB_FORMAT};
use lazymkv_core::review::ReviewReason;
use lazymkv_engine::testkit::{ci_factor, Harness, StepScript};
use lazymkv_engine::StepResult;
use lazymkv_engine::NOTIFY_DRAIN_S;
use lazymkv_platform::{IpcConnector, Reach, SecretStore, TaskState};
use lazymkv_tools::makemkv::{EXIT_WAIT_PASSED, LISTING_PAST_LIMIT};
use serde_json::{json, Value};

/// Task 22's disc names: the base scenario's disc, and two discs with their own fingerprints.
const DISC_A: &str = "movie-direct";
const DISC_B: &str = "disc-b";
const DISC_C: &str = "disc-c";
const FINAL: &str = "Synthetic Movie (2001) {tmdb-900001}/Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv";

fn settings() -> Value { json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1}) }

fn stand_in(scenarios: &[&str], settings: Value) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings)
}

fn step(event: Event) -> StepScript { StepScript::Result(StepResult { event: Some(event), message: None }) }
fn none() -> StepScript { StepScript::Result(StepResult { event: None, message: None }) }
fn unknown() -> Failure { Failure { class: FailureClass::Unknown, output: None } }

/// The main line to Filed, in the order its actions run.
fn main_line() -> Vec<(&'static str, StepScript)> {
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

/// The main line up to the `nth` (from 0) entry of `tag`, which hangs; nothing after it.
fn hanging_at(tag: &str, nth: usize) -> Vec<(&'static str, StepScript)> {
    let mut seen = 0;
    let mut out = Vec::new();
    for (t, s) in main_line() {
        if t == tag {
            if seen == nth { out.push((t, StepScript::Hang)); return out; }
            seen += 1;
        }
        out.push((t, s));
    }
    panic!("no {tag} #{nth} in the main line")
}

fn scripted(script: Vec<(&'static str, StepScript)>) -> Harness {
    Harness::new_scripted(script, settings())
}

fn wait_for_call(h: &Harness, tag: &str, count: usize) {
    let (start, wait) = (Instant::now(), WAIT * ci_factor());
    while h.steps().calls().iter().filter(|c| c.as_str() == tag).count() < count {
        assert!(start.elapsed() < wait, "{tag} was not called {count} times within {wait:?}: {:?}", h.steps().calls());
        std::thread::sleep(Duration::from_millis(5));
    }
}

// ---- Envelope (design part 9.1) ----

#[test]
fn a_wrong_v_is_answered_and_the_connection_stays_open() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    c.raw(r#"{"v":2,"type":"history","id":7,"payload":{}}"#);
    assert!(matches!(read_reply(c.line().unwrap().trim_end()).unwrap(), Reply::Error { id: Some(7), .. }));
    assert!(c.ok("history", json!({})).as_array().unwrap().is_empty());
}

#[test]
fn a_line_over_4_mib_is_answered_then_the_client_is_dropped() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    c.raw(&"x".repeat(MAX_LINE_BYTES + 1));
    assert!(matches!(read_reply(c.line().unwrap().trim_end()).unwrap(), Reply::Error { id: None, .. }));
    assert_eq!(c.line(), None);
}

#[test]
fn two_clients_each_get_every_push() {
    let h = scripted(main_line());
    let (mut a, mut b) = (Client::open(&h), Client::open(&h));
    a.snapshot();
    b.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let states = |c: &mut Client| {
        let mut seen = Vec::new();
        loop {
            let e = c.push();
            if e.kind == "job_update" {
                let state = e.payload["state"]["state"].as_str().unwrap().to_string();
                seen.push(state.clone());
                if state == "Filed" { return seen; }
            }
        }
    };
    let (sa, sb) = (states(&mut a), states(&mut b));
    assert_eq!(sa, sb);
    assert_eq!(sa.first().map(String::as_str), Some("Detected"));
}

/// The desktop app's window can stand open for days while nobody presses anything. The engine drops a client that takes
/// no lines (S52), and never one that only sends none: this one takes more lines than its queue of 256 holds, and its
/// first request is answered.
#[test]
fn a_client_that_only_listens_stays() {
    const PUSHES: usize = 300;
    let h = scripted(vec![]);
    let (mut asker, mut listener) = (Client::open(&h), Client::open(&h));
    asker.snapshot();
    listener.snapshot();
    // Every client is told of each check, and the next one starts once this one is answered.
    for _ in 0..PUSHES { asker.ok("run_selftest", json!({"names": ["start_at_sign_in"]})); }
    let mut told = 0;
    while told < PUSHES { told += usize::from(listener.push().kind == "selftest_result"); }
    assert!(listener.ok("history", json!({})).as_array().unwrap().is_empty());
}

#[test]
fn a_reconnect_gets_a_fresh_snapshot() {
    let h = scripted(main_line());
    let mut a = Client::open(&h);
    assert!(a.snapshot()["jobs"].as_array().unwrap().is_empty());
    h.insert("tok0", DISC_A);
    h.deliver();
    a.until_state(None, "Filed");
    drop(a);
    let mut b = Client::open(&h);
    let jobs = b.snapshot()["jobs"].as_array().unwrap().clone();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0]["state"], json!({"state": "Filed"}));
}

#[test]
fn a_path_collision_job_update_carries_the_collisions() {
    let h = stand_in(&["movie-direct"], settings());
    let target = h.library().join(FINAL);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"owner's").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let held = c.until_state(None, "NeedsReview");
    let collisions = held["collisions"].as_array().unwrap();
    assert_eq!(collisions.len(), 1);
    assert!(collisions[0].as_str().unwrap().ends_with("Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv"));
    assert!(held["review_reasons"].as_array().unwrap().contains(&json!("path_collision")));
}

// ---- Snapshot and history (design part 9.2) ----

fn seed(h: &Harness, n: u64, state: State) -> String {
    let fp = format!("{n:032X}");
    let id = format!("{}-1", fp.to_ascii_lowercase());
    let r = JobRecord {
        format: JOB_FORMAT.to_string(), id: id.clone(), fingerprint: fp, disc_id: None, drive: "tok9".to_string(),
        created_unix: n, updated_unix: n, state, message: None, rip_again: false, profile: "job.mmcp.xml".to_string(),
        plan: None, titles: vec![], filed_unix: None, collisions: vec![], notes: vec![], tuning_copy: None,
        rip_deleted_unix: None,
        copy_read_failures: 0,
        titles_read: 0,
        unread: false,
    };
    let dir = h.data().join("jobs").join(&id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("state.json"), serde_json::to_vec(&r).unwrap()).unwrap();
    id
}

/// `seed(h, n, State::Filed)` with `filed_unix` set in the written `state.json` (design part 5.9).
fn seed_filed(h: &Harness, n: u64, filed_unix: u64) -> String {
    let id = seed(h, n, State::Filed);
    let path = h.job_dir(&id).join("state.json");
    let mut r: JobRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    r.filed_unix = Some(filed_unix);
    fs::write(&path, serde_json::to_vec(&r).unwrap()).unwrap();
    id
}

#[test]
fn a_client_gets_a_snapshot_with_unfinished_and_50_recent_jobs() {
    let h = scripted(vec![]);
    for n in 1..=52 { seed(&h, n, State::Filed); }
    let waiting = seed(&h, 60, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    h.restart();
    let mut c = Client::open(&h);
    let snapshot = c.snapshot();
    let jobs = snapshot["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 51);
    assert_eq!(jobs[0]["id"], json!(waiting));
    assert_eq!(jobs[1]["updated_unix"], json!(52));
    assert_eq!(jobs[50]["updated_unix"], json!(3));
    for key in ["jobs", "settings", "problems", "secrets", "selftest"] { assert!(snapshot.get(key).is_some(), "{key}"); }
}

#[test]
fn secrets_show_set_and_only_the_webhook_host() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("secret_set", json!({"name": "ha_webhook_url", "value": "http://ha.local:8123/api/webhook/abc123"})), Value::Null);
    let mut d = Client::open(&h);
    let line = d.line().unwrap();
    assert!(!line.contains("abc123"));
    let secrets: Value = serde_json::from_str::<Value>(&line).unwrap()["payload"]["secrets"].clone();
    assert_eq!(secrets["ha_webhook_url"], json!({"set": true, "host": "ha.local"}));
    assert_eq!(secrets["webhook_url"], json!({"set": false, "host": null}));
}

#[test]
fn history_pages_at_most_50_before_a_job_over_ipc() {
    let h = scripted(vec![]);
    let ids: Vec<String> = (1..=60).map(|n| seed(&h, n, State::Filed)).collect();
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    let first = c.ok("history", json!({}));
    assert_eq!(first.as_array().unwrap().len(), 50);
    let next = c.ok("history", json!({"before": ids[10]}));
    assert_eq!(next.as_array().unwrap().len(), 10);
    assert_eq!(c.err("history", json!({"before": "nope-1"})), "no job nope-1");
}

// ---- Settings and secrets (design part 9.4) ----

#[test]
fn settings_set_with_a_problem_changes_nothing_and_lists_problems() {
    let h = scripted(vec![]);
    let before = fs::read(h.data().join("settings.json")).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    match c.request("settings_set", json!({"file_phase_concurrency": 0})) {
        Reply::Error { message, problems, .. } => {
            assert_eq!(message, "settings_set refused: 1 problems");
            assert_eq!(problems.len(), 1);
            assert_eq!(problems[0].key, "file_phase_concurrency");
        }
        other => panic!("{other:?}"),
    }
    match c.request("settings_set", json!({"nope": 1})) {
        Reply::Error { problems, .. } => assert!(problems.is_empty()),
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read(h.data().join("settings.json")).unwrap(), before);
}

/// No folder of the settings may lie in lazymkv's own folders, or hold one.
#[test]
fn settings_set_refuses_a_folder_in_lazymkvs_own_and_one_around_it() {
    let h = Harness::new_scripted(vec![], json!({"movies_root": null, "tuning_root": null}));
    let root = h.data().parent().unwrap().to_path_buf();
    let before = fs::read(h.data().join("settings.json")).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    for (key, value) in [
        ("tv_root", h.data().join("films")),
        ("tuning_root", h.data().to_path_buf()),
        ("staging_root", root.join("program")),
        ("staging_root", root),
    ] {
        match c.request("settings_set", json!({key: value.display().to_string()})) {
            Reply::Error { message, problems, .. } => {
                assert_eq!((message.as_str(), problems.len()), ("settings_set refused: 1 problems", 1));
                assert_eq!(problems[0].key, key);
            }
            other => panic!("{other:?}"),
        }
    }
    // SP-R6: the rule is asked only when the other rules find nothing.
    let both = json!({"file_phase_concurrency": 0, "tv_root": h.data().join("films").display().to_string()});
    match c.request("settings_set", both) {
        Reply::Error { message, problems, .. } => {
            assert_eq!((message.as_str(), problems.len()), ("settings_set refused: 1 problems", 1));
            assert_eq!(problems[0].key, "file_phase_concurrency");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read(h.data().join("settings.json")).unwrap(), before);
}

/// Design part 9.4 ("names only the keys it changes"; ruling at the final review): a settings_set naming one tool path
/// keeps the other four, as `ToolPaths` lets a file name only the programs it overrides.
#[test]
fn settings_set_of_one_tool_path_keeps_the_others() {
    let h = stand_in(&["movie-direct"], settings());
    let stored = |h: &Harness| -> Value {
        serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap()
    };
    let before = stored(&h);
    let mut c = Client::open(&h);
    c.snapshot();
    let java = h.tools().join("another-java").display().to_string();
    let result = c.ok("settings_set", json!({"tool_paths": {"java": java}}));
    assert_eq!(result["tool_paths"]["java"], json!(java));
    for tool in ["makemkvcon", "ffprobe", "ffmpeg"] {
        assert_eq!(result["tool_paths"][tool], before["tool_paths"][tool], "{tool}");
        assert!(before["tool_paths"][tool].is_string(), "{tool}");
    }
    assert_eq!(stored(&h)["tool_paths"], result["tool_paths"]);
}

#[test]
fn settings_set_clearing_the_last_problem_turns_present_discs_into_arrivals() {
    let h = Harness::new_scripted(main_line(), json!({"keep_tuning_evidence": false, "drive_settle_s": 0,
                                                "drive_ready_timeout_s": 1, "file_phase_concurrency": 0}));
    let mut c = Client::open(&h);
    assert_eq!(c.snapshot()["problems"][0]["key"], json!("file_phase_concurrency"));
    h.insert("tok0", DISC_A);
    h.deliver();
    let result = c.ok("settings_set", json!({"file_phase_concurrency": 1}));
    assert_eq!(result["file_phase_concurrency"], json!(1));
    c.until_state(None, "Filed");
    assert_eq!(h.job_ids().len(), 1);
}

/// T36-R26: the handled disc is one left in after a copy whose scan fails with no title to rip directly (Z28).
#[test]
fn settings_set_does_not_turn_a_handled_disc_into_an_arrival_again() {
    let scenarios = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy", "movie-direct-copy-scan-crash"];
    let h = stand_in(&scenarios, common::copy_only());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    h.settle();
    let lines = h.transitions(&id).len();
    let path = h.data().join("settings.json");
    let mut stored: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    stored["file_phase_concurrency"] = json!(0);
    fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
    assert_eq!(c.ok("settings_set", json!({"file_phase_concurrency": 1}))["file_phase_concurrency"], json!(1));
    h.settle();
    assert_eq!(h.job_ids(), vec![id.clone()]);
    assert_eq!(h.transitions(&id).len(), lines);
    assert!(h.ejector().calls().is_empty());
}

#[test]
fn a_settings_set_mid_job_leaves_the_running_jobs_flags() {
    let h = stand_in(&["movie-direct", "movie-direct-hang"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "Ripping")["id"].as_str().unwrap().to_string();
    c.ok("settings_set", json!({"cache_mb": 512}));
    c.ok("cancel", json!({"job": id}));
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Ripping");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains("--cache=1024"));
    assert!(!log.contains("--cache=512"));
    let job: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("settings.json")).unwrap()).unwrap();
    assert_eq!(job["cache_mb"], json!(1024));
    let data: Value = serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    assert_eq!(data["cache_mb"], json!(512));
    c.ok("cancel", json!({"job": id}));
}

/// Review round 1 (V13; design parts 7.4 and 9.4): a settings_set while settings.json cannot be read is refused with
/// the store's settings.json problem and leaves the file as the owner wrote it, instead of merging the change into the
/// stand-in defaults and replacing the owner's whole file; an arrival names the same problem.
#[test]
fn settings_set_while_settings_json_is_unreadable_is_refused_and_leaves_the_file() {
    let h = scripted(vec![]);
    let path = h.data().join("settings.json");
    let typo = fs::read_to_string(&path).unwrap().replace("\"movies_root\"", "\"movie_root\"");
    fs::write(&path, &typo).unwrap();
    let mut c = Client::open(&h);
    assert_eq!(c.snapshot()["problems"][0]["key"], json!("settings.json"));
    let tuning = h.data().parent().unwrap().join("tuning").display().to_string();
    for (text, payload, named) in [
        (typo.as_str(), json!({"keep_tuning_evidence": false}), "movie_root"),
        (typo.as_str(), json!({"tuning_root": tuning}), "movie_root"),
        ("{", json!({"keep_tuning_evidence": false}), "EOF"),
    ] {
        fs::write(&path, text).unwrap();
        match c.request("settings_set", payload.clone()) {
            Reply::Error { message, problems, .. } => {
                assert_eq!(message, "settings_set refused: 1 problems", "{payload}");
                assert_eq!(problems.len(), 1, "{payload}: {problems:?}");
                assert_eq!(problems[0].key, "settings.json", "{payload}");
                assert!(problems[0].problem.contains(named), "{payload}: {problems:?}");
            }
            other => panic!("{payload}: {other:?}"),
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), text, "{payload}");
    }
    // An arrival under the unreadable file would wait the default 10 s settle; a disc in a drive at a restart is
    // routed at once (L1), and its refusal names settings.json, as the snapshot does.
    h.insert("tok0", "disc-a");
    h.restart();
    let refused = "tok0: no job starts: the settings have a problem: settings.json: ";
    assert!(h.engine_log().contains(refused), "{}", h.engine_log());
    assert!(h.job_ids().is_empty());
}

/// Review round 1 (V13): with no settings.json at all, a settings_set still merges into the defaults and writes the
/// file, as the store reads an absent file as the defaults.
#[test]
fn settings_set_with_no_settings_json_merges_into_the_defaults() {
    let h = scripted(vec![]);
    let path = h.data().join("settings.json");
    fs::remove_file(&path).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    let staging = h.staging().display().to_string();
    let result = c.ok("settings_set", json!({"keep_tuning_evidence": false, "staging_root": staging}));
    assert_eq!((result["cache_mb"].clone(), result["staging_root"].clone()), (json!(1024), json!(staging)));
    let stored: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(stored, result);
}

#[test]
fn secret_set_refuses_an_unknown_name_and_never_echoes_the_value() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    let message = c.err("secret_set", json!({"name": "tmdb", "value": "s3cret-value"}));
    assert_eq!(message, "tmdb is not a secret name (design part 9.4)");
    assert_eq!(c.ok("secret_set", json!({"name": r"share:\\nas\media", "value": "user\npw"})), Value::Null);
    assert_eq!(c.ok("secret_set", json!({"name": "tmdb_token", "value": "s3cret-value"})), Value::Null);
    let log = fs::read_to_string(h.data().join("engine.log")).unwrap_or_default();
    assert!(!log.contains("s3cret-value"));
    let mut d = Client::open(&h);
    assert!(!d.line().unwrap().contains("s3cret-value"));
}

#[test]
fn a_share_value_of_three_lines_is_refused_without_echoing_it() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    let name = r"share:\\nas\media";
    let value = "user-sentinel-7c1e\r\npass-sentinel-4b9d\r\nthird";
    let message = c.err("secret_set", json!({"name": name, "value": value}));
    assert_eq!(message, format!("{name} could not be stored: the value must be a user name and a password on two lines"));
    let mut d = Client::open(&h);
    let line = d.line().unwrap();
    assert!(!line.contains("sentinel"), "{line}");
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["payload"]["secrets"].get(name), None);
    assert!(!h.engine_log().contains("sentinel"));
}

/// Ruling T4-R15: a webhook value that is not an http or https URL with a host is refused, never echoed, and not
/// stored; a URL is stored.
#[test]
fn a_webhook_value_that_is_not_an_http_url_is_refused_without_echoing_it() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    for (name, value) in [("ha_webhook_url", "ftp://hook-sentinel-1c4b/x"), ("webhook_url", "hook-sentinel-1c4b"),
                          ("webhook_url", "http:///hook-sentinel-1c4b")] {
        let message = c.err("secret_set", json!({"name": name, "value": value}));
        assert_eq!(message, format!("{name} could not be stored: the value must be an http or https URL with a host"));
        assert_eq!(h.secrets().get(name), None, "{name}");
    }
    let mut d = Client::open(&h);
    let line = d.line().unwrap();
    assert!(!line.contains("sentinel"), "{line}");
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["payload"]["secrets"]["webhook_url"], json!({"set": false, "host": null}));
    assert!(!h.engine_log().contains("sentinel"));
    let url = "https://ha.local/api/webhook/hook-sentinel-1c4b";
    assert_eq!(c.ok("secret_set", json!({"name": "webhook_url", "value": url})), Value::Null);
    assert_eq!(h.secrets().get("webhook_url").as_deref(), Some(url));
}

#[test]
fn a_two_line_share_value_is_stored() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    let name = r"share:\\nas\media";
    let value = "user-sentinel-7c1e\r\npass-sentinel-4b9d";
    assert_eq!(c.ok("secret_set", json!({"name": name, "value": value})), Value::Null);
    let mut d = Client::open(&h);
    let line = d.line().unwrap();
    assert!(!line.contains("sentinel"), "{line}");
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["payload"]["secrets"][name], json!({"set": true, "host": null}));
    assert!(!h.engine_log().contains("sentinel"));
}

/// Ruling W13: a value the store refuses is answered with the store's reason after the name, is not echoed or logged,
/// and its share is not listed.
#[test]
fn a_secret_the_store_refuses_is_named_and_its_share_not_listed() {
    let h = scripted(vec![]);
    h.secrets().refuse_sets("Credential Manager refused the entry: test refusal");
    let mut c = Client::open(&h);
    c.snapshot();
    let name = r"share:\\nas\media";
    let message = c.err("secret_set", json!({"name": name, "value": "user-sentinel-7c1e\r\npass-sentinel-4b9d"}));
    assert_eq!(message, format!("{name} could not be stored: Credential Manager refused the entry: test refusal"));
    let mut d = Client::open(&h);
    let line = d.line().unwrap();
    assert!(!line.contains("sentinel"), "{line}");
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["payload"]["secrets"].get(name), None);
    assert!(!h.engine_log().contains("sentinel"));
    assert_eq!(h.secrets().get(name), None);
}

/// OR-3: a share's login the store refuses with 1312, as the elevated half of the mini PC's logon does after a restart,
/// is answered with where `lazymkvctl share-login` stores it, and any other secret with where `store-secret` does;
/// another code is not.
#[test]
fn a_share_login_the_store_refuses_with_1312_names_share_login() {
    let h = scripted(vec![]);
    let refusal = "Credential Manager refused the entry: no logon session (os error 1312)";
    h.secrets().refuse_sets(refusal);
    let mut c = Client::open(&h);
    c.snapshot();
    let name = r"share:\\server\share";
    let message = c.err("secret_set", json!({"name": name, "value": "user-sentinel-7c1e\npass-sentinel-4b9d"}));
    assert_eq!(message, format!(
        "{name} could not be stored: {refusal}; an elevated program cannot store a login in this Windows session: \
         run lazymkvctl share-login \\\\server\\share in a Command Prompt that is not elevated"
    ));
    assert!(!message.contains("sentinel"), "{message}");
    for (name, value) in [("tmdb_token", "token-sentinel"), ("webhook_url", "http://homeserver/hook-sentinel")] {
        let message = c.err("secret_set", json!({"name": name, "value": value}));
        assert_eq!(message, format!(
            "{name} could not be stored: {refusal}; an elevated program cannot store it in this Windows session: \
             run lazymkvctl store-secret {name} in a Command Prompt that is not elevated"
        ));
    }
    let refusal = "Credential Manager refused the entry: other (os error 5)";
    h.secrets().refuse_sets(refusal);
    for (name, value) in [(name, "user-sentinel-7c1e\npass-sentinel-4b9d"), ("tmdb_token", "token-sentinel")] {
        let message = c.err("secret_set", json!({"name": name, "value": value}));
        assert_eq!(message, format!("{name} could not be stored: {refusal}"));
    }
}

/// Task 14, T35-R27: `secret_unset` removes a stored secret, and the snapshot shows it unset.
#[test]
fn secret_unset_removes_a_stored_secret_and_the_snapshot_shows_it_unset() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    let url = "http://ha.local:8123/api/webhook/hook-sentinel-1c4b";
    assert_eq!(c.ok("secret_set", json!({"name": "ha_webhook_url", "value": url})), Value::Null);
    assert_eq!(c.ok("secret_unset", json!({"name": "ha_webhook_url"})), Value::Null);
    assert_eq!(h.secrets().get("ha_webhook_url"), None);
    let mut d = Client::open(&h);
    let line = d.line().unwrap();
    assert!(!line.contains("sentinel"), "{line}");
    let secrets = serde_json::from_str::<Value>(&line).unwrap()["payload"]["secrets"].clone();
    assert_eq!(secrets["ha_webhook_url"], json!({"set": false, "host": null}));
    assert!(!h.engine_log().contains("sentinel"));
}

#[test]
fn secret_unset_refuses_an_unknown_name() {
    let h = scripted(vec![]);
    h.secrets().set("tmdb_token", "token-sentinel-5d2e").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.err("secret_unset", json!({"name": "tmdb"})), "tmdb is not a secret name (design part 9.4)");
    let folder = r"share:\\nas";
    assert_eq!(c.err("secret_unset", json!({"name": folder})), format!("{folder} is not a secret name (design part 9.4)"));
    assert_eq!(h.secrets().get("tmdb_token").as_deref(), Some("token-sentinel-5d2e"));
}

#[test]
fn secret_unset_of_a_share_credential_takes_its_share_off_the_list() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    let name = r"share:\\nas\media";
    assert_eq!(c.ok("secret_set", json!({"name": name, "value": "user-sentinel-7c1e\npass-sentinel-4b9d"})), Value::Null);
    let mut d = Client::open(&h);
    let listed = serde_json::from_str::<Value>(&d.line().unwrap()).unwrap()["payload"]["secrets"].clone();
    assert_eq!(listed[name], json!({"set": true, "host": null}));
    assert_eq!(c.ok("secret_unset", json!({"name": name})), Value::Null);
    assert_eq!(h.secrets().get(name), None);
    let mut e = Client::open(&h);
    let line = e.line().unwrap();
    assert!(!line.contains("sentinel"), "{line}");
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["payload"]["secrets"].get(name), None);
    assert!(!h.engine_log().contains("sentinel"));
}

/// The store's reason follows the name, as `secret_set`'s does, and the secret stays set.
#[test]
fn a_secret_the_store_cannot_remove_is_an_error_and_stays_set() {
    let h = scripted(vec![]);
    let name = r"share:\\nas\media";
    h.secrets().set(name, "user-sentinel-7c1e\npass-sentinel-4b9d").unwrap();
    h.secrets().refuse_removes("Credential Manager could not remove the entry: test refusal");
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("secret_set", json!({"name": name, "value": "user-sentinel-7c1e\npass-sentinel-4b9d"})), Value::Null);
    let message = c.err("secret_unset", json!({"name": name}));
    let reason = "Credential Manager could not remove the entry: test refusal";
    assert_eq!(message, format!("{name} could not be removed: {reason}"));
    assert!(h.secrets().get(name).is_some());
    let mut d = Client::open(&h);
    let line = d.line().unwrap();
    assert!(!line.contains("sentinel"), "{line}");
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["payload"]["secrets"][name], json!({"set": true, "host": null}));
    assert!(!h.engine_log().contains("sentinel"));
}

#[test]
fn secret_unset_of_a_name_not_stored_is_ok() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("secret_unset", json!({"name": "webhook_url"})), Value::Null);
    assert_eq!(c.ok("secret_unset", json!({"name": r"share:\\nas\media"})), Value::Null);
    assert_eq!(h.secrets().get("webhook_url"), None);
}

// ---- Retry (design part 9.4, L3) ----

#[test]
fn retry_on_failed_resumes_when_the_token_is_free() {
    let mut script = vec![("RunScan", step(Event::ScanDone)), ("RunScan", step(Event::ScanDone)),
                          ("Plan", step(Event::PlanDone { mode: Mode::Direct })), ("Plan", step(Event::PlanDone { mode: Mode::Direct })),
                          ("CheckSpace", step(Event::SpaceOk)), ("CheckSpace", step(Event::SpaceOk)),
                          ("RipTitle", step(Event::TitleRipFailed { failure: unknown() })), ("RipTitle", StepScript::Hang),
                          ("RipTitle", step(Event::TitleRipped))];
    script.extend(main_line().into_iter().skip(4).filter(|(t, _)| *t != "RipTitle"));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    h.insert("tok1", DISC_B);
    wait_for_call(&h, "RipTitle", 2);
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    c.ok("retry", json!({"job": a}));
    assert!(matches!(h.record(&a).state, State::Failed { .. }));
    c.ok("cancel", json!({"job": b}));
    c.until_state(Some(&a), "Ripping");
}

#[test]
fn retry_in_awaiting_space_feeds_space_freed_when_space_returns() {
    let h = stand_in(&["movie-direct"], settings());
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_free(&staging, 1);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingSpace")["id"].as_str().unwrap().to_string();
    let lines = h.transitions(&id).len();
    c.ok("retry", json!({"job": id}));
    assert_eq!(h.transitions(&id).len(), lines);
    h.shares().set_free(&staging, u64::MAX);
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
    assert!(h.transitions(&id).iter().any(|t| t.event == Some(Event::SpaceFreed)));
}

#[test]
fn retry_in_each_waiting_state_rechecks_its_condition() {
    // Share: the staging share comes back.
    let h = stand_in(&["movie-direct"], settings());
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingShare")["id"].as_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Reachable);
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
    assert!(h.transitions(&id).iter().any(|t| t.event == Some(Event::ShareBack)));
    drop((c, h));

    // MakeMkv: the check after the retry reads v2.0.1 (listing 3 of the variant).
    let h = stand_in(&["movie-direct", "movie-direct-licence-update"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Fingerprinted");
    assert!(h.transitions(&id).iter().any(|t| t.event == Some(Event::MakeMkvChanged)));
    drop((c, h));

    // Tool: makemkvcon is moved away before the insertion and back before the second retry.
    let h = stand_in(&["movie-direct"], settings());
    let stored: Value = serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    let tool = std::path::PathBuf::from(stored["tool_paths"]["makemkvcon"].as_str().unwrap());
    let aside = tool.with_extension("aside");
    let mut c = Client::open(&h);
    c.snapshot();
    fs::rename(&tool, &aside).unwrap();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingTool")["id"].as_str().unwrap().to_string();
    let lines = h.transitions(&id).len();
    c.ok("retry", json!({"job": id}));
    assert_eq!(h.transitions(&id).len(), lines);
    fs::rename(&aside, &tool).unwrap();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Fingerprinted");
    assert!(h.transitions(&id).iter().any(|t| matches!(t.event, Some(Event::ToolFound { .. }))));
    drop((c, h));

    // Lookup: a retry runs a round over the recorded transport; the lookup stays pending, so it feeds nothing (S81).
    let mut script = main_line();
    script.truncate(8);
    script.push(("Decide", step(Event::LookupPending)));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingLookup")["id"].as_str().unwrap().to_string();
    let asked = h.http().requests().len();
    let lines = h.transitions(&id).len();
    c.ok("retry", json!({"job": id}));
    h.wait("the retry's lookup round", |h| h.http().requests().len() > asked);
    h.settle();
    assert_eq!(h.transitions(&id).len(), lines);
    assert_eq!(h.state_of(&id), "AwaitingLookup");
}

/// Review round 1, V15 (S81, design part 6.1): a Planned return waits on the library root its CheckSpace reads, so a
/// retry while the library still does not answer feeds nothing and sends no `resumed`, and one after it answers files
/// the job.
#[test]
fn retry_with_the_library_still_unreachable_feeds_nothing() {
    let h = stand_in(&["movie-direct"], settings());
    let library = h.library().to_str().unwrap().to_string();
    h.shares().set_reach(&library, Reach::Unreachable("cable out".to_string()));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingShare")["id"].as_str().unwrap().to_string();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
    let lines = h.transitions(&id).len();
    c.ok("retry", json!({"job": id}));
    h.settle();
    assert_eq!(h.transitions(&id).len(), lines);
    assert!(!h.notifications().iter().any(|n| n.event == NotifyEvent::Resumed));
    h.shares().set_reach(&library, Reach::Reachable);
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
    assert!(h.transitions(&id).iter().any(|t| t.event == Some(Event::ShareBack)));
}

/// Review round 1, V8, and FM-11 (spec 10.2, S81): a job that waits for ffprobe before its scan stays while a retry
/// still finds none, and scans once a retry finds it.
#[test]
fn a_job_waiting_for_ffprobe_scans_once_a_retry_finds_it() {
    let h = stand_in(&["movie-direct"], settings());
    let stored: Value = serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    let tool = std::path::PathBuf::from(stored["tool_paths"]["ffprobe"].as_str().unwrap());
    let aside = tool.with_extension("aside");
    let mut c = Client::open(&h);
    c.snapshot();
    fs::rename(&tool, &aside).unwrap();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingTool")["id"].as_str().unwrap().to_string();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    let lines = h.transitions(&id).len();
    c.ok("retry", json!({"job": id}));
    assert_eq!(h.transitions(&id).len(), lines);
    fs::rename(&aside, &tool).unwrap();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Scanned");
    assert!(h.transitions(&id).iter().any(|t| matches!(t.event, Some(Event::ToolFound { .. }))));
    assert!(h.job_dir(&id).join("drive-list.txt").is_file());
}

/// FM-14: a job that an older version left waiting for mkvmerge before its scan. Its state does not name the tool, and
/// the line of its journal that does names a tool lazymkv no longer knows. The line reads as one for ffprobe, and the
/// film is filed once ffprobe is there.
#[test]
fn a_job_that_an_older_version_left_waiting_for_mkvmerge_goes_on() {
    let h = stand_in(&["movie-direct"], settings());
    let ffprobe = h.tools().join(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
    fs::rename(&ffprobe, ffprobe.with_extension("aside")).unwrap();
    let id = {
        let mut c = Client::open(&h);
        c.snapshot();
        h.insert("tok0", DISC_A);
        h.deliver();
        c.until_state(None, "AwaitingTool")["id"].as_str().unwrap().to_string()
    };
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    let journal = h.job_dir(&id).join("transitions.jsonl");
    let written = fs::read_to_string(&journal).unwrap();
    let old = written.replace(r#""tool":"ffprobe""#, r#""tool":"mkvmerge""#);
    assert_ne!(old, written, "no line names the tool");
    fs::write(&journal, old).unwrap();
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    let waits = Event::ToolMissing { tool: Tool::Ffprobe };
    assert!(h.transitions(&id).iter().any(|line| line.event.as_ref() == Some(&waits)));
    fs::rename(ffprobe.with_extension("aside"), &ffprobe).unwrap();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
}

/// FM-14: the same of a job that waited for mkvmerge in its remux, which was mkvmerge's own step. `ffprobe`, for which
/// the line reads, is there, but the step needs `ffmpeg` now. So the job waits until that is there too, and is filed.
#[test]
fn a_job_that_an_older_version_left_waiting_at_the_remux_needs_ffmpeg() {
    let h = stand_in(&["movie-direct"], settings());
    h.insert("tok0", DISC_A);
    h.run_until("Remuxing");
    let id = h.job_ids().pop().unwrap();
    common::swap_header(&h, &id, "t00-00800");
    let ffmpeg = h.tools().join(format!("ffmpeg{}", std::env::consts::EXE_SUFFIX));
    fs::rename(&ffmpeg, ffmpeg.with_extension("aside")).unwrap();
    h.restart();
    h.wait("AwaitingTool", |h| h.state_of(&id) == "AwaitingTool");
    h.settle();
    let waits = h.record(&id).state;
    let journal = h.job_dir(&id).join("transitions.jsonl");
    let written = fs::read_to_string(&journal).unwrap();
    let old = written.replace(r#""tool":"ffmpeg""#, r#""tool":"mkvmerge""#);
    assert_ne!(old, written, "no line names the tool");
    fs::write(&journal, old).unwrap();
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    let lines = h.transitions(&id);
    let missing = Event::ToolMissing { tool: Tool::Ffprobe };
    assert!(lines.iter().any(|line| line.event.as_ref() == Some(&missing)));
    c.ok("retry", json!({"job": id}));
    h.settle();
    assert_eq!((h.record(&id).state, h.transitions(&id).len()), (waits, lines.len()), "it went on without ffmpeg");
    fs::rename(ffmpeg.with_extension("aside"), &ffmpeg).unwrap();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
}

/// Review round 1, V5 (RR1-8, S81): a rip waiting for the share because its title folder could not be made rips again
/// after a retry once the folder can be made, counting one attempt.
#[test]
fn a_rip_waiting_for_the_share_rips_again_after_retry() {
    let h = stand_in(&["movie-direct"], settings());
    let id = format!("{}-1", h.fingerprint(DISC_A).to_ascii_lowercase());
    let blocker = h.staging().join(&id);
    fs::write(&blocker, b"").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    c.until_state(Some(&id), "AwaitingShare");
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    fs::remove_file(&blocker).unwrap();
    h.shares().set_reach(h.staging().to_str().unwrap(), Reach::Reachable);
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
    assert!(h.transitions(&id).iter().any(|t| t.event == Some(Event::ShareBack)));
    assert_eq!(h.record(&id).titles[0].attempts, 1);
}

/// Review round 1, V3 (RR1-6(b)): at the remux check, a title folder that cannot be read while staging does not answer
/// feeds ShareLost, so the job waits instead of failing its remux; a retry once both are back files it.
#[test]
fn an_unreachable_staging_at_the_remux_check_waits_for_the_share_and_retry_files_it() {
    let h = stand_in(&["movie-direct"], settings());
    h.insert("tok0", DISC_A);
    h.run_until("Decided");
    let id = h.job_ids().pop().unwrap();
    let dir = h.staging().join(&id).join("rip").join("t00-00800");
    let aside = dir.with_extension("aside");
    fs::rename(&dir, &aside).unwrap();
    fs::write(&dir, b"").unwrap();
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    h.restart();
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Decided { approved: None }) });
    assert!(!h.transitions(&id).iter().any(|t| matches!(t.event, Some(Event::RemuxFailed { .. }))));
    fs::remove_file(&dir).unwrap();
    fs::rename(&aside, &dir).unwrap();
    h.shares().set_reach(&staging, Reach::Reachable);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
    assert!(h.transitions(&id).iter().any(|t| t.event == Some(Event::ShareBack)));
}

/// Review round 1, V7 (RR1-9), T35-R14: File with the library share not answering waits for the share, naming the
/// share, the title and the way out in the waiting notification, and a retry once the share answers files the
/// verified partial.
#[test]
fn file_with_the_library_share_lost_waits_naming_the_share_and_a_retry_files_it() {
    let h = stand_in(&["movie-direct"], settings());
    h.insert("tok0", DISC_A);
    h.run_until("Verified");
    let id = h.job_ids().pop().unwrap();
    let library = h.library().to_str().unwrap().to_string();
    h.shares().set_reach(&library, Reach::Unreachable("cable out".to_string()));
    h.restart();
    h.wait("File's end", |h| matches!(h.state_of(&id).as_str(), "AwaitingShare" | "Failed" | "Filed"));
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Verified) });
    let waiting = h.notifications().into_iter().last().unwrap();
    assert_eq!(waiting.event, NotifyEvent::Waiting { reason: WaitReason::Share });
    for part in ["t00-00800", "cable out", "the job files it once the share answers"] {
        assert!(waiting.message.contains(part), "{part}: {}", waiting.message);
    }
    h.shares().set_reach(&library, Reach::Reachable);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
    assert_eq!(h.record(&id).titles[0].filed.as_ref().unwrap().size, 16);
    assert_eq!(fs::read(h.library().join(FINAL)).unwrap().len(), 16);
}

#[test]
fn retry_of_a_file_phase_failure_waits_for_the_slot() {
    let mut script = main_line();
    script.truncate(6); // A's disc phase
    script.extend(main_line().into_iter().take(6)); // B's disc phase
    script.push(("Probe", step(Event::ProbeFailed { failure: unknown() }))); // A
    script.extend([("Probe", step(Event::ProbeDone)), ("ExtractSubtitleEvidence", none()),
                   ("MakeMenuMap", none()),
                   ("Decide", step(Event::DecisionDone { disposition: Disposition::AutoFile, reasons: vec![], has_path: true })),
                   ("CheckSpace", step(Event::SpaceOk)), ("Remux", StepScript::Hang)]); // B holds the slot
    script.extend([("Probe", step(Event::ProbeDone))]); // A after its retry
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.insert("tok1", DISC_B);
    wait_for_call(&h, "Remux", 1);
    let ids = h.job_ids();
    let a = ids.iter().find(|id| matches!(h.record(id).state, State::Failed { .. })).unwrap().clone();
    let b = ids.iter().find(|id| **id != a).unwrap().clone();
    c.ok("retry", json!({"job": a}));
    assert!(matches!(h.record(&a).state, State::Failed { .. }));
    c.ok("cancel", json!({"job": b}));
    c.until_state(Some(&a), "Inspecting");
}

#[test]
fn a_retry_with_the_disc_absent_feeds_media_removed_and_frees_the_token() {
    let mut script = main_line();
    script[3] = ("RipTitle", step(Event::TitleRipFailed { failure: unknown() }));
    script.extend(main_line()); // a second disc goes the whole way
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    h.remove("tok0");
    h.deliver();
    h.wait("tok0's record emptied", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
    c.ok("retry", json!({"job": a}));
    let lines = h.transitions(&a);
    let n = lines.len();
    assert_eq!(lines[n - 2].event, Some(Event::Retry));
    assert_eq!(lines[n - 1].event, Some(Event::MediaRemoved));
    assert_eq!(lines[n - 1].actions, vec![lazymkv_core::job::Action::WaitForDisc]);
    assert_eq!(h.steps().calls().iter().filter(|c| c.as_str() == "RipTitle").count(), 1);
    h.insert("tok1", DISC_B);
    h.deliver();
    c.until_state(None, "Ejected");
}

#[test]
fn a_retry_queues_behind_an_earlier_arrival() {
    let mut script = main_line();
    script[3] = ("RipTitle", step(Event::TitleRipFailed { failure: unknown() }));
    script.extend(main_line().into_iter().take(3));
    script.push(("RipTitle", StepScript::Hang)); // B holds the token
    script.extend(main_line()); // C, then A
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    h.insert("tok1", DISC_B);
    wait_for_call(&h, "RipTitle", 2);
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    h.insert("tok2", DISC_C);
    h.deliver();
    let c_fingerprint = h.fingerprint(DISC_C);
    h.wait("disc C queued", |h| {
        let record = &h.drives_json()["drives"]["tok2"];
        record["fingerprint"] == json!(c_fingerprint) && record["handled"] == json!(false)
    });
    c.ok("retry", json!({"job": a}));
    c.ok("cancel", json!({"job": b}));
    let mut order = Vec::new();
    while order.len() < 2 {
        let e = c.push();
        if e.kind != "job_update" { continue; }
        let id = e.payload["id"].as_str().unwrap().to_string();
        if id != b && !order.contains(&id) && e.payload["state"]["state"] != json!("Failed") { order.push(id); }
    }
    assert_ne!(order[0], a);
    assert_eq!(order[1], a);
}

/// Core's refusal of a scan with no title (`plan`), the failure of a Plan on `movie-direct-no-title`.
const NO_TITLE: &str = "the scan lists no title, so there is nothing to plan";

/// Ruling at the final review (spec 10.3, design part 5.5, L1a): a plan that fails leaves its disc in; after a
/// restart the failed job has that disc noted, so a Retry plans again at once instead of feeding a MediaRemoved that
/// never happened and waiting for a pull and a reinsertion. The plan fails as the scan lists no title (T36-R26).
#[test]
fn a_retry_after_a_restart_plans_again_with_the_disc_left_in() {
    let h = stand_in(&["movie-direct", "movie-direct-no-title"], settings());
    h.insert("tok0", DISC_A);
    h.run_until("Failed");
    let id = h.job_ids().pop().unwrap();
    assert_eq!(h.record(&id).message.as_deref(), Some(NO_TITLE));
    h.restart();
    h.settle();
    let before = h.transitions(&id).len();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    h.wait("the retry and its plan", |h| h.transitions(&id).len() >= before + 2);
    let lines = h.transitions(&id);
    let after = &lines[before..];
    assert!(after.iter().all(|t| t.event != Some(Event::MediaRemoved)), "{after:?}");
    let retried = (after[0].event.clone(), after[0].actions.clone());
    assert_eq!(retried, (Some(Event::Retry), vec![lazymkv_core::job::Action::Plan]));
    assert!(matches!(after[1].event, Some(Event::PlanFailed { .. })), "{after:?}");
}

/// S73, widened at the final review (design part 8.4): a failed job's lookup book is rebuilt from its folder at a
/// restart, so the Retry's Plan reads the answers saved there instead of an empty book (R23.1: an empty book makes
/// every lookup pending). The first Plan fails as the scan lists no title (T36-R26), so no plan is kept to compare
/// with; while the engine is stopped the job folder's scan becomes the disc's with its title, so the Retry's Plan is
/// made, and it has every answer: the film's TMDb record, not lookup-pending.
#[test]
fn a_retry_after_a_restart_plans_with_the_saved_answers() {
    let h = stand_in(&["movie-direct", "movie-direct-no-title"], settings());
    h.insert("tok0", DISC_A);
    h.run_until("Failed");
    let id = h.job_ids().pop().unwrap();
    let failed = h.transitions(&id).pop().unwrap();
    assert!(matches!(failed.event, Some(Event::PlanFailed { .. })), "{failed:?}");
    assert!(h.record(&id).plan.is_none(), "a scan with no title is not planned");
    let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/scan.txt");
    fs::copy(scan, h.job_dir(&id).join("scan.txt")).unwrap();
    h.restart();
    h.settle();
    let before = h.transitions(&id).len();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    h.wait("the retried plan", |h| h.transitions(&id).len() >= before + 2);
    assert!(matches!(h.transitions(&id)[before + 1].event, Some(Event::PlanDone { .. })));
    let identity = h.record(&id).plan.unwrap().identity;
    assert!(!identity.lookup_pending, "the retried plan had every answer: {identity:?}");
    assert_eq!(identity.tmdb, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 }));
}

/// S73, widened at the final review (design part 8.4): a job that failed before Decide with a lookup-pending plan
/// decides, after a restart and a Retry, from the late answer saved in its folder; an empty book would overwrite its
/// identity with an unknown one and hold it for review.
#[test]
fn a_retry_after_a_restart_decides_with_the_saved_late_answer() {
    let h = stand_in(&["movie-direct", "movie-direct-lookup-late", "movie-direct-probe-error"], settings());
    h.scan_waits_for_lookups(false);
    h.insert("tok0", DISC_A);
    h.run_until("Failed");
    let id = h.job_ids().pop().unwrap();
    assert_eq!(h.record(&id).state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) });
    assert!(fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap().contains("dischash 404"));
    assert!(h.record(&id).plan.unwrap().identity.lookup_pending, "the refresh before Decide has not run yet");
    // The probe works again for the retry.
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/ffprobe.json");
    fs::copy(base, h.tools().join("ffprobe.json")).unwrap();
    h.restart();
    h.settle();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    h.wait("the retried job filed or held", |h| matches!(h.state_of(&id).as_str(), "Filed" | "NeedsReview"));
    let record = h.record(&id);
    assert_eq!(record.state, State::Filed);
    let plan = record.plan.unwrap();
    assert!(!plan.identity.lookup_pending);
    assert_eq!(plan.identity.title.as_deref(), Some("Synthetic Movie"));
    assert_eq!(Path::new(&record.titles[0].filed.as_ref().unwrap().path), h.library().join(FINAL).as_path());
}

#[test]
fn rip_again_arms_the_job_and_the_next_insertion_starts_a_new_job() {
    let mut script = main_line();
    script.extend(main_line());
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "Filed")["id"].as_str().unwrap().to_string();
    assert_eq!(c.ok("rip_again", json!({"job": id})), Value::Null);
    assert!(h.record(&id).rip_again);
    h.remove("tok0");
    h.insert("tok0", DISC_A);
    h.deliver();
    let second = c.until_state(None, "Detected")["id"].as_str().unwrap().to_string();
    assert_eq!(second, id.replace("-1", "-2"));
}

// ---- Cancel (design part 9.4, R-A7) ----

fn assert_cancelled(h: &Harness, id: &str, event_tag: &str, from: &str) {
    let last = h.transitions(id).pop().unwrap();
    let event = serde_json::to_value(&last.event).unwrap();
    assert_eq!(event["event"], json!(event_tag), "{from}");
    assert_eq!(event["failure"]["class"], json!("Unknown"), "{from}");
    assert!(matches!(&last.new, State::Failed { class: FailureClass::Unknown, from: f } if f.as_str() == from), "{from}");
    assert_eq!(h.record(id).message.as_deref(), Some(CANCELLED));
    // The notifier thread delivers the notification after the transition (design part 8.6), so a loaded runner can
    // reach this line first (CI of krcm0209/lazymkv#64): wait for it, as for any other effect of another thread.
    h.wait(&format!("the failed notification after cancelling from {from}"), |h| {
        h.notifications()
            .last()
            .is_some_and(|last| matches!(last.event, NotifyEvent::Failed { class: FailureClass::Unknown }))
    });
}

#[test]
fn each_in_flight_action_cancels_to_its_design_part_9_4_event() {
    for (tag, nth, from, event) in [
        ("RunScan", 0, "Fingerprinted", "ScanFailed"), ("Plan", 0, "Scanned", "PlanFailed"),
        ("RipTitle", 0, "Ripping", "TitleRipFailed"), ("VerifyFile", 0, "Ripping", "TitleRipFailed"),
        ("Probe", 0, "Inspecting", "ProbeFailed"), ("Decide", 0, "Inspecting", "DecisionFailed"),
        ("Remux", 0, "Remuxing", "RemuxFailed"), ("VerifyFile", 1, "Remuxing", "FileVerifyFailed"),
        ("File", 0, "Verified", "FileFailed"),
    ] {
        let h = scripted(hanging_at(tag, nth));
        let mut c = Client::open(&h);
        c.snapshot();
        h.insert("tok0", DISC_A);
        wait_for_call(&h, tag, nth + 1);
        let id = h.job_ids().pop().unwrap();
        c.ok("cancel", json!({"job": id}));
        assert_cancelled(&h, &id, event, from);
    }
    // Fingerprint: a restart in Detected hands Fingerprint to the runner.
    let h = scripted(vec![("Fingerprint", StepScript::Hang)]);
    h.insert("tok0", DISC_A);
    h.run_until("Detected");
    h.restart();
    wait_for_call(&h, "Fingerprint", 1);
    let id = h.job_ids().pop().unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("cancel", json!({"job": id}));
    assert_cancelled(&h, &id, "FingerprintFailed", "Detected");
    // Decide in Decided, after an approval.
    let mut script = hanging_at("Decide", 0);
    script.pop();
    script.push(("Decide", step(Event::DecisionDone { disposition: Disposition::NeedsReview,
                                                      reasons: vec![ReviewReason::IdentityUnknown], has_path: true })));
    script.push(("Decide", StepScript::Hang));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "NeedsReview")["id"].as_str().unwrap().to_string();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    wait_for_call(&h, "Decide", 2);
    c.ok("cancel", json!({"job": id}));
    assert_cancelled(&h, &id, "DecisionFailed", "Decided");
}

#[test]
fn cancel_during_check_space_or_eject_is_refused() {
    for (tag, action) in [("CheckSpace", "CheckSpace"), ("Eject", "Eject")] {
        let h = scripted(hanging_at(tag, 0));
        let mut c = Client::open(&h);
        c.snapshot();
        h.insert("tok0", DISC_A);
        wait_for_call(&h, tag, 1);
        let id = h.job_ids().pop().unwrap();
        assert_eq!(c.err("cancel", json!({"job": id})),
                   format!("job {id} is running {action}, which cancel does not stop (design part 9.4)"));
    }
}

#[test]
fn a_cancel_with_no_running_step_is_refused_naming_the_state() {
    let mut script = main_line();
    script[2] = ("CheckSpace", step(Event::SpaceShort));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingSpace")["id"].as_str().unwrap().to_string();
    assert_eq!(c.err("cancel", json!({"job": id})), format!("job {id} has no running step: it is AwaitingSpace"));
    assert_eq!(c.err("cancel", json!({"job": "nope-1"})), "no job nope-1");
}

#[test]
fn a_cancelled_disc_phase_job_is_not_ejected() {
    let h = stand_in(&["movie-direct", "movie-direct-hang"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "Ripping")["id"].as_str().unwrap().to_string();
    c.ok("cancel", json!({"job": id}));
    h.settle();
    assert!(h.ejector().calls().is_empty());
}

#[test]
fn cancel_during_a_rip_kills_it_and_fails_with_cancelled_by_the_owner() {
    let h = stand_in(&["movie-direct", "movie-direct-hang"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "Ripping")["id"].as_str().unwrap().to_string();
    // Ripping is pushed before the step's drive listing; rip.txt exists once the rip itself is spawned.
    h.wait("the rip to start", |h| h.job_dir(&id).join("t00-00800").join("rip.txt").is_file());
    let start = Instant::now();
    c.ok("cancel", json!({"job": id}));
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_cancelled(&h, &id, "TitleRipFailed", "Ripping");
    let exit = fs::read_dir(h.job_dir(&id)).unwrap().map(|e| e.unwrap().path())
        .map(|p| p.join("rip.txt.exit.json")).find(|p| p.is_file()).unwrap();
    let exit: Value = serde_json::from_slice(&fs::read(exit).unwrap()).unwrap();
    assert_ne!(exit["exit_code"], json!(0));
}

/// Ruling at the final review: after a removal the job's killed step is stale, not the job's running step, so a
/// cancel names no running step instead of failing the job and dropping a later step's result.
#[test]
fn a_cancel_while_only_a_pulled_discs_killed_step_runs_is_refused() {
    let mut script = main_line();
    let ripped = StepResult { event: Some(Event::TitleRipped), message: None };
    script[3] = ("RipTitle", StepScript::After(Duration::from_secs(3), ripped));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RipTitle", 1);
    let id = h.job_ids().pop().unwrap();
    h.remove("tok0");
    h.wait("MediaRemoved", |h| h.transitions(&id).last().unwrap().event == Some(Event::MediaRemoved));
    assert_eq!(c.err("cancel", json!({"job": id})), format!("job {id} has no running step: it is Ripping"));
    h.settle();
    let last = h.transitions(&id).pop().unwrap();
    assert_eq!((last.event, last.new), (Some(Event::MediaRemoved), State::Ripping));
}

/// The final review's re-review (N1, design part 5.3): a disc pulled while a cancelled rip still runs passes the token
/// to `KILLED_HOLDER`; the cancelled step's report fails the job with the cancel's failure and frees the token, so a
/// queued disc starts instead of waiting for an engine restart.
#[test]
fn a_disc_pulled_during_a_cancelled_rip_frees_the_token_once_the_rip_reports() {
    let mut script = main_line();
    script.truncate(4); // A: RunScan, Plan, CheckSpace, then a RipTitle that cancel does not cut short
    let ripped = StepResult { event: Some(Event::TitleRipped), message: None };
    script[3] = ("RipTitle", StepScript::After(Duration::from_secs(3), ripped));
    script.push(("RunScan", StepScript::Hang)); // B
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RipTitle", 1);
    let ripping = Instant::now();
    let a = h.job_ids().pop().unwrap();
    h.insert("tok1", DISC_B);
    let b = h.fingerprint(DISC_B);
    h.wait("disc B queued", |h| h.drives_json()["drives"]["tok1"]["fingerprint"] == json!(b));
    // The cancel's reply waits for the step's end; the history reply after it shows the owner took the cancel.
    c.raw(&json!({"v": 1, "type": "cancel", "id": 77, "payload": {"job": a}}).to_string());
    c.ok("history", json!({}));
    h.remove("tok0");
    h.wait("MediaRemoved", |h| h.transitions(&a).last().unwrap().event == Some(Event::MediaRemoved));
    assert!(ripping.elapsed() < Duration::from_secs(3), "the removal came after the rip's end: {:?}", ripping.elapsed());
    wait_for_call(&h, "RunScan", 2); // B starts once the cancelled rip has reported
    assert!(ripping.elapsed() >= Duration::from_millis(2800), "B started after {:?}", ripping.elapsed());
    loop {
        match read_reply(c.line().expect("the cancel's reply").trim_end()).unwrap() {
            Reply::Ok { id: Some(77), .. } => break,
            Reply::Push(_) => {}
            other => panic!("unexpected {other:?}"),
        }
    }
    let record = h.record(&a);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) });
    assert_eq!(record.message.as_deref(), Some(CANCELLED));
}

/// Design part 5.2 (ruling at the final review): a step that panics fails its job as Unknown, so a file-phase job
/// lets the slot go to the next job and can be retried, instead of holding the slot with no step for ever.
#[test]
fn a_panicking_remux_fails_the_job_frees_the_slot_and_retry_resumes_it() {
    let mut script: Vec<(&'static str, StepScript)> = main_line().into_iter().take(11).collect(); // A up to Remux
    script.push(("Remux", StepScript::Panic("scripted remux panic")));
    script.extend(main_line().into_iter().take(6)); // B's disc phase
    script.push(("Probe", step(Event::ProbeFailed { failure: unknown() }))); // B lets the slot go
    script.extend([("Remux", step(Event::RemuxDone)), ("VerifyFile", step(Event::FileVerified)),
                   ("File", step(Event::FileDone))]); // A after its retry
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    let failed = h.record(&a);
    assert_eq!(failed.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    assert_eq!(failed.message.as_deref(), Some("the step panicked: scripted remux panic"));
    h.wait("A's failed notification", |h| h.notifications().iter().any(|n| {
        n.job_id.as_deref() == Some(a.as_str()) && n.event == NotifyEvent::Failed { class: FailureClass::Unknown }
    }));
    h.insert("tok1", DISC_B);
    h.deliver();
    wait_for_call(&h, "Probe", 2); // B is granted the slot A let go
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    c.until_state(Some(&b), "Failed");
    c.ok("retry", json!({"job": a}));
    c.until_state(Some(&a), "Filed");
}

/// Review round 1 (V11, RR1-12): a CheckSpace that panics in Decided feeds its state's own failure row, DecisionFailed,
/// so the job fails as Unknown and lets the slot go, instead of waiting in AwaitingShare for a share that never left;
/// its Retry decides again.
#[test]
fn a_panicking_remux_space_check_fails_the_job_frees_the_slot_and_retry_resumes_it() {
    let mut script: Vec<(&'static str, StepScript)> = main_line().into_iter().take(10).collect(); // A up to Decide
    script.push(("CheckSpace", StepScript::Panic("scripted space check panic")));
    script.extend(main_line().into_iter().take(6)); // B's disc phase
    script.push(("Probe", step(Event::ProbeFailed { failure: unknown() }))); // B lets the slot go
    script.extend([
        ("Decide", step(Event::DecisionDone { disposition: Disposition::AutoFile, reasons: vec![], has_path: true })),
        ("CheckSpace", step(Event::SpaceOk)), ("Remux", step(Event::RemuxDone)),
        ("VerifyFile", step(Event::FileVerified)), ("File", step(Event::FileDone)),
    ]); // A after its retry
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    let failed = h.record(&a);
    let decided = State::Decided { approved: None };
    assert_eq!(failed.state, State::Failed { class: FailureClass::Unknown, from: Box::new(decided) });
    assert_eq!(failed.message.as_deref(), Some("the step panicked: scripted space check panic"));
    assert!(matches!(h.transitions(&a).pop().unwrap().event, Some(Event::DecisionFailed { .. })));
    let of_a = |h: &Harness| -> Vec<NotifyEvent> {
        h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(a.as_str())).map(|n| n.event).collect()
    };
    h.wait("A's failed notification", |h| of_a(h).contains(&NotifyEvent::Failed { class: FailureClass::Unknown }));
    assert!(!of_a(&h).iter().any(|event| matches!(event, NotifyEvent::Waiting { .. })), "{:?}", of_a(&h));
    h.insert("tok1", DISC_B);
    h.deliver();
    wait_for_call(&h, "Probe", 2); // B is granted the slot A let go
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    c.until_state(Some(&b), "Failed");
    c.ok("retry", json!({"job": a}));
    c.until_state(Some(&a), "Filed");
}

// ---- Persists that fail (review round 1, V1) ----

/// A's disc phase and file phase to its RemuxDone, B's disc phase, B's Probe failing so it lets the slot go, then A's
/// Remux, VerifyFile and File after its retry.
fn remux_then_b() -> Vec<(&'static str, StepScript)> {
    let mut script: Vec<(&'static str, StepScript)> = main_line().into_iter().take(12).collect();
    script.extend(main_line().into_iter().take(6));
    script.push(("Probe", step(Event::ProbeFailed { failure: unknown() })));
    script.extend([("Remux", step(Event::RemuxDone)), ("VerifyFile", step(Event::FileVerified)),
                   ("File", step(Event::FileDone))]);
    script
}

/// The job of `disc` in a scripted harness: its fingerprint in lower case, then `-1` (K3).
fn id_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Whether a `failed` notification was sent for `id`.
fn failed_notified(h: &Harness, id: &str) -> bool {
    h.notifications().iter().any(|n| n.job_id.as_deref() == Some(id) && matches!(n.event, NotifyEvent::Failed { .. }))
}

/// Review round 1 (V1): a remux result whose transition cannot be persisted feeds the state's failure row, persisted
/// as usual, so the job fails as Unknown, lets the file-phase slot go and is notified, and its Retry files it.
#[test]
fn a_remux_result_whose_failure_persists_fails_the_job_and_frees_the_slot() {
    let h = scripted(remux_then_b());
    h.refuse_persists(|_, transition| transition.event == Some(Event::RemuxDone));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    let refused = format!("{a}: the transition into Remuxing could not be persisted, so none of its actions ran");
    assert!(h.engine_log().contains(&refused), "{}", h.engine_log());
    let failed = h.record(&a);
    assert_eq!(failed.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    let message = "the RemuxDone transition into Remuxing could not be persisted: refused by the test";
    assert_eq!(failed.message.as_deref(), Some(message));
    let lines = h.transitions(&a);
    let unknown_remux = |event: &Option<Event>| {
        matches!(event, Some(Event::RemuxFailed { failure }) if failure.class == FailureClass::Unknown)
    };
    assert!(unknown_remux(&lines.last().unwrap().event), "{lines:?}");
    assert!(lines.iter().all(|line| line.event != Some(Event::RemuxDone)));
    h.wait("A's failed notification", |h| failed_notified(h, &a));
    h.insert("tok1", DISC_B);
    h.deliver();
    wait_for_call(&h, "Probe", 2); // B is granted the slot A let go
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    c.until_state(Some(&b), "Failed");
    h.allow_persists();
    c.ok("retry", json!({"job": a}));
    c.until_state(Some(&a), "Filed");
}

/// Review round 1 (V1, RR1-1): when the failure of a transition that could not be persisted cannot be persisted either,
/// the job keeps its persisted state with no step and nothing is published, but it leaves its file-phase place, so the
/// next job gets the slot; it cannot be retried, and the next restart resumes it.
#[test]
fn a_remux_result_and_its_failure_that_cannot_be_persisted_free_the_slot_until_a_restart() {
    let h = scripted(remux_then_b());
    let a = id_of(&h, DISC_A);
    let refused = a.clone();
    h.refuse_persists(move |record, transition| {
        record.id == refused
            && (transition.event == Some(Event::RemuxDone) || matches!(transition.new, State::Failed { .. }))
    });
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let kept = format!("{a}: keeps its persisted state Remuxing until a restart resumes it");
    h.wait("A kept", |h| h.engine_log().contains(&kept));
    assert_eq!(h.record(&a).state, State::Remuxing);
    h.insert("tok1", DISC_B);
    h.deliver();
    wait_for_call(&h, "Probe", 2); // B is granted the slot A left
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    c.until_state(Some(&b), "Failed");
    assert!(!failed_notified(&h, &a), "{:?}", h.notifications());
    assert_eq!(h.record(&a).state, State::Remuxing);
    let refusal =
        format!("job {a} is Remuxing; retry takes a failed or waiting job that can run again (design part 9.4)");
    assert_eq!(c.err("retry", json!({"job": a})), refusal);
    h.allow_persists();
    h.restart();
    h.wait("A filed", |h| h.state_of(&a) == "Filed");
    let restarted = h.transitions(&a).into_iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. })));
    assert_eq!(restarted.unwrap().actions, vec![Action::DeletePartialFile, Action::Remux]);
}

/// Review round 1 (V1): a FilePhaseSlot whose transition cannot be persisted is undone: the job stays in Ejected and
/// holds no place, the owner does not loop on it, the next job gets the slot, and the job is granted it later.
#[test]
fn a_file_phase_slot_grant_that_cannot_be_persisted_lets_the_next_job_have_the_slot() {
    let mut script = main_line();
    script.truncate(6); // A's disc phase
    script.extend(main_line().into_iter().take(6)); // B's disc phase
    script.push(("Probe", StepScript::Hang)); // B holds the slot
    script.extend(main_line().into_iter().skip(6)); // A's file phase, after B
    let h = scripted(script);
    let a = id_of(&h, DISC_A);
    let refused = a.clone();
    h.refuse_persists(move |record, transition| record.id == refused && transition.event == Some(Event::FilePhaseSlot));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let grant = format!("{a}: the transition into Inspecting could not be persisted");
    h.wait("A's refused grant", |h| h.engine_log().contains(&grant));
    h.settle();
    assert_eq!(h.state_of(&a), "Ejected");
    assert_eq!(h.awake().holders(), 0, "A holds a place");
    Client::open(&h).snapshot(); // the owner still answers: no loop over the refused grant
    h.insert("tok1", DISC_B);
    h.deliver();
    wait_for_call(&h, "Probe", 1); // B is granted the slot
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    assert_eq!(h.state_of(&a), "Ejected");
    h.allow_persists();
    c.ok("cancel", json!({"job": b}));
    c.until_state(Some(&a), "Filed");
}

/// Review round 1 (V1): a Retry delivered with the file-phase slot whose transition cannot be persisted is undone:
/// the job stays Failed, holds no place and says so in job.log, and a second retry resumes it.
#[test]
fn a_retry_whose_slot_delivery_cannot_be_persisted_leaves_the_slot_free() {
    let mut script = main_line();
    script.truncate(6); // A's disc phase
    script.push(("Probe", step(Event::ProbeFailed { failure: unknown() }))); // A fails in its file phase
    script.extend(main_line().into_iter().take(6)); // B's disc phase
    script.push(("Probe", StepScript::Hang)); // B holds the slot
    let h = scripted(script);
    h.refuse_persists(|_, transition| transition.event == Some(Event::Retry));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    c.ok("retry", json!({"job": a}));
    assert_eq!(h.state_of(&a), "Failed");
    let job_log = fs::read_to_string(h.job_dir(&a).join("job.log")).unwrap();
    assert!(job_log.contains("Retry was not delivered: its transition could not be persisted"), "{job_log}");
    h.allow_persists();
    h.insert("tok1", DISC_B);
    h.deliver();
    wait_for_call(&h, "Probe", 2); // B is granted the slot: A holds none
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    c.ok("retry", json!({"job": a})); // A waits for the slot B holds
    c.ok("cancel", json!({"job": b}));
    c.until_state(Some(&a), "Inspecting");
}

/// T35-R33: a job that waited because something hung, and now waits for its turn behind another job, no longer says to
/// restart the PC or the storage: that would end the other job's rip. When its turn comes and its return cannot be
/// written down, the job waits on, and its sentence is there again.
#[test]
fn a_job_in_the_queue_does_not_ask_for_a_restart() {
    for why in [MAKEMKV_STAYS, SHARE_HOLDS_A_FILE] {
        let h = scripted(hanging_at("RipTitle", 0)); // A rips
        let waits = State::AwaitingShare { return_to: Box::new(State::Ripping) };
        let b = seed(&h, 60, waits.clone());
        let path = h.job_dir(&b).join("state.json");
        let mut record: JobRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        record.message = Some(format!("made-up sentence; {why}"));
        fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
        h.restart();
        h.insert("tok0", DISC_A);
        wait_for_call(&h, "RipTitle", 1);
        let a = id_of(&h, DISC_A);
        let mut c = Client::open(&h);
        let snapshot = c.snapshot();
        let job = snapshot["jobs"].as_array().unwrap().iter().find(|job| job["id"] == json!(b)).unwrap().clone();
        assert!(job["sentence"].as_str().unwrap().contains("restart the "), "{job}");
        // The next update of B, passed over by a read for a reply or still to come.
        let next_sentence = |c: &mut Client| loop {
            let passed = c.pushes.pop_front();
            let push = passed.or_else(|| match read_reply(c.line().expect("a line").trim_end()) {
                Ok(Reply::Push(push)) => Some(push),
                _ => None,
            });
            if let Some(push) = push.filter(|push| push.kind == "job_update" && push.payload["id"] == json!(b)) {
                break push.payload["sentence"].clone();
            }
        };
        c.ok("retry", json!({"job": b}));
        assert_eq!(next_sentence(&mut c), Value::Null);
        let refused = b.clone();
        h.refuse_persists(move |record, _| record.id == refused);
        c.ok("cancel", json!({"job": a}));
        assert_eq!(next_sentence(&mut c), job["sentence"]);
        assert_eq!(h.record(&b).state, waits);
    }
}

/// Review round 1 (V1, RR1-5): a restart whose EngineRestart line cannot be persisted for a job holding the slot fails
/// that job through its failure row, and the restart seeds no place for it, so the queued job is granted the slot and
/// the failed job's Retry files it. (In this file rather than engine_restart.rs, for its IPC client.)
#[test]
fn a_restart_whose_engine_restart_cannot_be_persisted_holds_no_slot() {
    let mut script = hanging_at("Remux", 0); // A holds the slot in Remuxing
    script.extend(main_line().into_iter().take(6)); // B's disc phase: B queues in Ejected
    script.push(("Probe", step(Event::ProbeFailed { failure: unknown() }))); // B, after the restart
    script.extend([("Remux", step(Event::RemuxDone)), ("VerifyFile", step(Event::FileVerified)),
                   ("File", step(Event::FileDone))]); // A after its retry
    let h = scripted(script);
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "Remux", 1);
    let a = h.job_ids().pop().unwrap();
    h.insert("tok1", DISC_B);
    let b = id_of(&h, DISC_B);
    h.wait("B queued in Ejected", |h| h.state_of(&b) == "Ejected");
    let refused = a.clone();
    h.refuse_persists(move |record, transition| {
        record.id == refused && matches!(transition.event, Some(Event::EngineRestart { .. }))
    });
    h.restart();
    let failed = h.record(&a);
    assert_eq!(failed.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    let message = "the EngineRestart transition into Remuxing could not be persisted: refused by the test";
    assert_eq!(failed.message.as_deref(), Some(message));
    wait_for_call(&h, "Probe", 2); // B is granted the slot after the restart
    h.wait("B failed", |h| h.state_of(&b) == "Failed");
    h.allow_persists();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": a}));
    c.until_state(Some(&a), "Filed");
}

/// Review round 1 (V1, RR1-4; S78 amended): a cancel whose failure transition cannot be persisted is answered with
/// the error naming it, not `ok`; the job keeps its persisted state until a restart resumes it.
#[test]
fn a_cancel_whose_failure_cannot_be_persisted_is_answered_with_the_error() {
    let h = scripted(hanging_at("RipTitle", 0));
    h.refuse_persists(|_, transition| matches!(transition.new, State::Failed { .. }));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RipTitle", 1);
    let id = h.job_ids().pop().unwrap();
    let answer =
        format!("the step of {id} was cancelled, but its failure could not be persisted; a restart resumes it");
    assert_eq!(c.err("cancel", json!({"job": id})), answer);
    assert_eq!(h.record(&id).state, State::Ripping);
    let kept = format!("{id}: keeps its persisted state Ripping until a restart resumes it");
    assert!(h.engine_log().contains(&kept), "{}", h.engine_log());
    assert!(!failed_notified(&h, &id), "{:?}", h.notifications());
}

/// The final review of review round 1 (S1, RR1-16): a VerifyFile whose `TitleVerified { last: true }` cannot be
/// persisted takes its posted edit with it, so the failure fed in its place is written over the persisted record, where
/// the title is not verified; the Retry then rips the title again and the job goes on. Before the fix the failure
/// carried `verified: true`, and the Retry's RipTitle found no title left and stalled the job in Ripping for good.
#[test]
fn a_lost_last_verification_is_not_persisted_with_its_failure_and_retry_rips_again() {
    let h = stand_in(&["movie-direct"], settings());
    h.refuse_persists(|_, transition| transition.event == Some(Event::TitleVerified { last: true }));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    let failed = h.record(&a);
    assert_eq!(failed.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) });
    let message = "the TitleVerified transition into RipVerified could not be persisted: refused by the test";
    assert_eq!(failed.message.as_deref(), Some(message));
    let title = &failed.titles[0];
    assert!(!title.verified && title.rip_reviews.is_empty(), "{title:?}");
    assert_eq!(title.attempts, 1);
    h.allow_persists();
    c.ok("retry", json!({"job": a}));
    c.until_state(Some(&a), "Filed");
    let title = h.record(&a).titles[0].clone();
    assert!(title.verified, "{title:?}");
    assert_eq!(title.attempts, 2);
}

/// The final review of review round 1 (S1, RR1-16): the same for a second failed verification of the last title,
/// whose posted edit counts it and marks it `verify_failed`: the lost transition takes both with it, so the persisted
/// count stays 1 (the count follows the persisted record, V12) and the Retry rips the title again; its third
/// verification fails as the second, and the title goes on with `verify_failed`.
#[test]
fn a_lost_second_verify_failure_is_not_counted_and_retry_rips_again() {
    let h = stand_in(&["movie-direct", "movie-direct-verify-twice"], settings());
    let second = Event::TitleVerifyFailed { second: true, last: true };
    h.refuse_persists(move |_, transition| transition.event.as_ref() == Some(&second));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "Failed")["id"].as_str().unwrap().to_string();
    let failed = h.record(&a);
    assert_eq!(failed.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) });
    let title = &failed.titles[0];
    assert!(!title.verified && title.rip_reviews.is_empty(), "{title:?}");
    assert_eq!((title.attempts, title.verify_failures), (2, 1));
    h.allow_persists();
    c.ok("retry", json!({"job": a}));
    h.wait("Ejected", |h| h.transitions(&a).iter().any(|line| line.new.as_str() == "Ejected"));
    let title = h.record(&a).titles[0].clone();
    assert_eq!(title.rip_reviews, vec![ReviewReason::VerifyFailed]);
    assert_eq!((title.attempts, title.verify_failures), (3, 2));
}

/// Review round 1 of pull request 3 (V7): a `rip_again` on an Ejected job whose refused LookupPending is kept persists
/// a transition that leaves the state as it was and only runs ArmRipAgain, so the kept event stays for its refeed
/// timer, which feeds it and takes the job to AwaitingLookup with its hourly timer. Before the fix the rip_again took
/// the entry out, and the job sat in Ejected with no timer until a restart.
#[test]
fn a_rip_again_beside_a_kept_lookup_pending_leaves_it_to_its_refeed_timer() {
    let h = stand_in(&[DISC_A, "movie-direct-lookup-later"], settings());
    h.scan_waits_for_lookups(false);
    h.refuse_persists(|_, transition| transition.event == Some(Event::LookupPending));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    let id = id_of(&h, DISC_A);
    let kept = format!("{id}: keeps its persisted state Ejected; LookupPending is fed again in 1 minute");
    h.wait("LookupPending kept", |h| h.engine_log().contains(&kept));
    h.settle();
    assert_eq!(c.ok("rip_again", json!({"job": id})), Value::Null);
    let record = h.record(&id);
    assert_eq!((record.state, record.rip_again), (State::Ejected { after_copy: false }, true));
    assert_eq!(h.timers().pending(), vec![1]);
    h.allow_persists();
    h.fire_timers();
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    // state.json is replaced before the transitions line is appended (store.rs), so the line gets its own wait.
    h.wait("the LookupPending line", |h| h.transitions(&id).iter().any(|line| line.event == Some(Event::LookupPending)));
    let fed = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::LookupPending)).unwrap();
    assert_eq!(fed.old, Some(State::Ejected { after_copy: false }));
    let record = h.record(&id);
    assert!(record.message.is_some(), "the waiting message is fed again with the kept event");
    assert!(record.rip_again);
    h.settle();
    assert_eq!(h.timers().pending(), vec![60]);
}

/// Review round 1 of pull request 3 (V7): the same for a refused FilePhaseSlot grant: the `rip_again` leaves the kept
/// grant to its refeed timer, which asks for the slot again, and the job files.
#[test]
fn a_rip_again_beside_a_kept_slot_grant_leaves_it_to_its_refeed_timer() {
    let h = scripted(main_line());
    h.refuse_persists(|_, transition| transition.event == Some(Event::FilePhaseSlot));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = id_of(&h, DISC_A);
    let kept = format!("{a}: keeps its persisted state Ejected; FilePhaseSlot is fed again in 1 minute");
    h.wait("FilePhaseSlot kept", |h| h.engine_log().contains(&kept));
    h.settle();
    assert_eq!(c.ok("rip_again", json!({"job": a})), Value::Null);
    assert!(h.record(&a).rip_again);
    assert_eq!(h.timers().pending(), vec![1]);
    h.allow_persists();
    h.fire_timers();
    c.until_state(Some(&a), "Filed");
    let granted = h.transitions(&a).into_iter().find(|line| line.event == Some(Event::FilePhaseSlot)).unwrap();
    assert_eq!((granted.old, granted.new), (Some(State::Ejected { after_copy: false }), State::Inspecting));
}

/// Review round 1 of pull request 3 (R27): a retry in AwaitingMakeMkv whose check finds the new version records it in
/// `makemkv-check.json` and feeds MakeMkvChanged; when that transition cannot be persisted, the event is kept and fed
/// again at the one-minute refeed timer, since neither a second retry nor a restart would see the change again.
#[test]
fn a_refused_makemkv_changed_is_kept_and_fed_again_after_makemkv_recorded_the_change() {
    let h = stand_in(&[DISC_A, "movie-direct-licence-update"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    h.refuse_persists(|_, transition| transition.event == Some(Event::MakeMkvChanged));
    c.ok("retry", json!({"job": id}));
    let kept = format!("{id}: keeps its persisted state AwaitingMakeMkv; MakeMkvChanged is fed again in 1 minute");
    h.wait("MakeMkvChanged kept", |h| h.engine_log().contains(&kept));
    h.settle();
    let recorded: Value =
        serde_json::from_slice(&fs::read(h.data().join("selftest/makemkv-check.json")).unwrap()).unwrap();
    assert_eq!(recorded["version"], json!("2.0.1"), "{recorded}");
    // T35-R18: the job's hourly timed check, armed when it began to wait, then the one-minute refeed timer.
    assert_eq!(h.timers().pending(), vec![lazymkv_engine::TOOL_CHECK_MINUTES, 1]);
    h.allow_persists();
    h.fire_timers();
    c.until_state(Some(&id), "Fingerprinted");
    assert!(h.transitions(&id).iter().any(|t| t.event == Some(Event::MakeMkvChanged)));
}

// ---- Review actions (design part 9.4, P25, R-A8) ----

fn held_script() -> Vec<(&'static str, StepScript)> {
    let mut script = hanging_at("Decide", 0);
    script.pop();
    script.push(("Decide", step(Event::DecisionDone { disposition: Disposition::NeedsReview,
                                                      reasons: vec![ReviewReason::IdentityUnknown], has_path: true })));
    script
}

#[test]
fn approve_delivers_review_approved_when_the_slot_is_free() {
    let mut script = held_script();
    script.extend(main_line().into_iter().take(6)); // B's disc phase
    script.extend([("Probe", step(Event::ProbeDone)), ("ExtractSubtitleEvidence", none()),
                   ("MakeMenuMap", none()),
                   ("Decide", step(Event::DecisionDone { disposition: Disposition::AutoFile, reasons: vec![], has_path: true })),
                   ("CheckSpace", step(Event::SpaceOk)), ("Remux", StepScript::Hang)]);
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let held = c.until_state(None, "NeedsReview");
    let a = held["id"].as_str().unwrap().to_string();
    let reasons = held["review_reasons"].clone();
    h.insert("tok1", DISC_B);
    wait_for_call(&h, "Remux", 1);
    let b = h.job_ids().into_iter().find(|id| *id != a).unwrap();
    c.ok("review_action", json!({"job": a, "action": "approve", "overrides": {}}));
    assert!(matches!(h.record(&a).state, State::NeedsReview { .. }));
    c.ok("cancel", json!({"job": b}));
    c.until_state(Some(&a), "Decided");
    // state.json is replaced before the transitions line is appended (store.rs), so the line gets its own wait.
    h.wait("the ReviewApproved line", |h| h.transitions(&a).iter().any(|t| matches!(t.event, Some(Event::ReviewApproved { .. }))));
    let approved = h.transitions(&a).into_iter().find(|t| matches!(t.event, Some(Event::ReviewApproved { .. }))).unwrap();
    let event = serde_json::to_value(&approved.event).unwrap();
    assert_eq!(event["approved_reasons"], reasons);
}

#[test]
fn an_approved_job_decides_again_from_its_kept_inputs_and_files() {
    let h = stand_in(&["movie-direct"], settings());
    let target = h.library().join(FINAL);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"owner's").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "NeedsReview")["id"].as_str().unwrap().to_string();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    c.until_state(Some(&id), "NeedsReview"); // path_collision holds it again (blocks_filing)
    fs::remove_file(&target).unwrap();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    c.until_state(Some(&id), "Filed");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(!log.contains("read back from the job folder"));
    assert_eq!(fs::read(&target).unwrap().len(), 16);
    // An approval with no answers keeps no answers file and no labels file (phase 3 design, part 6.5).
    assert!(!h.job_dir(&id).join("review.json").exists());
    assert!(!h.job_dir(&id).join("review-labels.json").exists());
}

#[test]
fn approve_is_refused_outside_the_disposition_gate_naming_the_state() {
    let h = scripted(main_line());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "Filed")["id"].as_str().unwrap().to_string();
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve"})),
               format!("job {id} is Filed, not held at the disposition gate"));
}

// ---- Approval with answers (phase 3 design, parts 6.4 to 6.6; ruling T32-R1) ----

/// movie-direct with `movie-direct-two-subs` held at the disposition gate by a file already at the final path
/// (path_collision): the harness, a client that has had its snapshot, the held job's ID and the colliding file.
fn held_two_subs() -> (Harness, Client, String, std::path::PathBuf) {
    let h = stand_in(&["movie-direct", "movie-direct-two-subs"], settings());
    let target = h.library().join(FINAL);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"owner's").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "NeedsReview")["id"].as_str().unwrap().to_string();
    (h, c, id, target)
}

/// The held job's title key, scan title and first kept subtitle stream with its role's word, read from its record.
fn kept_subtitle(h: &Harness, id: &str) -> (String, u32, u32, String) {
    let title = h.record(id).titles[0].clone();
    let decision = title.decision.expect("the held title was decided");
    assert_eq!(decision.subtitles.kept.len(), 2, "both subtitle streams are kept before the answer");
    let kept = &decision.subtitles.kept[0];
    (title.key, title.scan_title, kept.stream, kept.role.as_str().to_string())
}

/// Asserts that a refused approval left the held job as it was: still held, no new transition, and no answers file.
fn assert_unchanged(h: &Harness, id: &str, transitions: usize) {
    assert_eq!(h.record(id).state, State::NeedsReview { held: Held::DispositionGate });
    assert_eq!(h.transitions(id).len(), transitions);
    assert!(!h.job_dir(id).join("review.json").exists(), "no review.json was written");
    assert!(!h.job_dir(id).join("review-labels.json").exists(), "no review-labels.json was written");
}

#[test]
fn approve_with_a_subtitle_answer_files_the_job_with_that_answer() {
    let (h, mut c, id, target) = held_two_subs();
    let (key, title, stream, verdict) = kept_subtitle(&h, &id);
    let reasons = h.record(&id).titles[0].decision.clone().unwrap().reviews;
    let shown = serde_json::to_value(lazymkv_core::ipc::job_summary(&h.record(&id)).review_reasons).unwrap();
    fs::remove_file(&target).unwrap();
    file_with_one_subtitle(&h, &id);
    let answer = json!({"subtitles": [{"title": title, "stream": stream, "action": "drop"}]});
    let label = json!([{"title": title, "stream": stream, "kind": "subtitle", "label": "commentary"}]);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answer, "labels": label}));
    c.until_state(Some(&id), "Filed");
    let dir = h.job_dir(&id);
    // The decision keeps one subtitle track fewer and names the drop as the owner's.
    let decided = h.record(&id).titles[0].decision.clone().unwrap();
    assert_eq!(decided.subtitles.kept.len(), 1, "{decided:?}");
    assert!(decided.subtitles.kept.iter().all(|track| track.stream != stream));
    let decide: Value = serde_json::from_str(&fs::read_to_string(dir.join(&key).join("decide.json")).unwrap()).unwrap();
    let subtitles = &decide["decision"]["decision"]["subtitles"];
    assert_eq!(subtitles["kept"].as_array().unwrap().len(), 1, "{subtitles}");
    assert!(subtitles["dropped"].as_array().unwrap().contains(&json!([stream, {"why": "reviewed"}])), "{subtitles}");
    // review.json keeps the answer and the review with the reasons the owner was shown.
    let review: Value = serde_json::from_str(&fs::read_to_string(dir.join("review.json")).unwrap()).unwrap();
    assert_eq!(review["format"], json!("lazymkv review v1"));
    assert_eq!(review["overrides"]["subtitles"], json!([{"title": title, "stream": stream, "action": "drop"}]));
    let reviews = review["reviews"].as_array().unwrap();
    assert_eq!(reviews.len(), 1, "{review}");
    assert_eq!(reviews[0]["action"], json!("approve"));
    assert_eq!(reviews[0]["reasons"], shown);
    assert!(reasons.contains(&ReviewReason::PathCollision), "{reasons:?}");
    // The ReviewApproved event carries the merged answers and the same reasons.
    let approved = h.transitions(&id).into_iter().find(|t| matches!(t.event, Some(Event::ReviewApproved { .. }))).unwrap();
    let event = serde_json::to_value(&approved.event).unwrap();
    assert_eq!(event["approved_reasons"], shown);
    assert_eq!(event["overrides"]["subtitles"], review["overrides"]["subtitles"]);
    assert_eq!(reviews[0]["time_unix"], json!(approved.time_unix));
    // review-labels.json holds the label, with the verdict the sheet showed.
    let labels: Value = serde_json::from_str(&fs::read_to_string(dir.join("review-labels.json")).unwrap()).unwrap();
    assert_eq!(labels, json!({"format": "lazymkv review labels v1", "labels": [{
        "time_unix": approved.time_unix, "title_key": key, "stream": stream, "kind": "subtitle", "label": "commentary",
        "verdict": verdict}]}));
}

#[test]
fn an_answer_for_a_stream_the_job_lacks_is_refused_and_nothing_is_saved() {
    let (h, mut c, id, _) = held_two_subs();
    let (key, title, _, _) = kept_subtitle(&h, &id);
    let before = h.transitions(&id).len();
    let answer = json!({"subtitles": [{"title": title, "stream": 99, "action": "drop"}]});
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "overrides": answer})),
               format!("no item \"{key} sub 99\" on this sheet"));
    assert_unchanged(&h, &id, before);
}

#[test]
fn a_misspelt_key_is_refused_naming_it() {
    let (h, mut c, id, _) = held_two_subs();
    let before = h.transitions(&id).len();
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "overrides": {"subtitle": []}})),
               "overrides: unknown key \"subtitle\" (identity, season, titles, audio, subtitles, collision, folder)");
    assert_unchanged(&h, &id, before);
}

/// T34-R11, rulings T43-E32 and RF-E40: a film identity answer is fetched each time before it is taken, but for the
/// job's own film, whose record the job's lookups hold: that one is taken as a show's is (T43-R13).
#[test]
fn the_jobs_own_film_as_an_identity_answer_is_not_fetched_again() {
    let (h, mut c, id, _) = held_two_subs();
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
    assert_eq!(h.record(&id).plan.and_then(|plan| plan.identity.tmdb), Some(film), "the job holds the film");
    let url = record_url(film);
    let asked = |h: &Harness| h.http().requests().into_iter().filter(|(sent, _)| *sent == url).count();
    let before = asked(&h);
    let answer = json!({"job": id, "action": "approve", "overrides": {"identity": {"kind": "movie", "id": 900001}}});
    c.ok("review_action", answer);
    assert_eq!(asked(&h) - before, 0, "the film's record is not asked again");
}

/// A season answer is checked against the job's sheet like any answer (phase 4 pull request 3, Task 7): a film's sheet
/// has no season item, so it is refused naming it; a titles answer that leaves the job's only title not wanted is
/// refused with sentence 15 (T34-R8).
#[test]
fn a_season_answer_is_refused_and_titles_answers_are_checked_against_the_sheet() {
    let (h, mut c, id, _) = held_two_subs();
    let before = h.transitions(&id).len();
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "overrides": {"season": 2}})),
               "no item \"season\" on this sheet");
    let (_, title, stream, _) = kept_subtitle(&h, &id);
    let titles = json!({"titles": [{"title": title, "role": "ignored"}], "season": 2});
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "overrides": titles})),
               "no item \"season\" on this sheet");
    let ignored = json!({"titles": [{"title": title, "role": "ignored"}]});
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "overrides": ignored})),
               "the answers leave no title to file: at least one title must be the movie or a named cut");
    // A whole serialised Overrides with nothing in those three keys is not refused for them.
    let whole = json!({"identity": null, "season": null, "titles": [], "audio": [], "collision": [],
                       "subtitles": [{"title": title, "stream": stream, "action": "bogus"}]});
    let refused = c.err("review_action", json!({"job": id, "action": "approve", "overrides": whole}));
    assert!(refused.starts_with("overrides: "), "{refused}");
    assert_unchanged(&h, &id, before);
}

#[test]
fn an_unknown_action_names_both_actions() {
    let (h, mut c, id, _) = held_two_subs();
    let before = h.transitions(&id).len();
    assert_eq!(c.err("review_action", json!({"job": id, "action": "set_identity"})),
               "\"set_identity\" is not a review action (approve, refinalise)");
    assert_unchanged(&h, &id, before);
}

#[test]
fn a_label_for_a_track_the_sheet_lacks_or_a_word_that_is_no_label_is_refused() {
    let (h, mut c, id, _) = held_two_subs();
    let (key, title, stream, _) = kept_subtitle(&h, &id);
    let before = h.transitions(&id).len();
    let missing = json!([{"title": title, "stream": 99, "kind": "subtitle", "label": "sdh"}]);
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "labels": missing})),
               format!("no item \"{key} sub 99\" on this sheet"));
    let word = json!([{"title": title, "stream": stream, "kind": "subtitle", "label": "drop"}]);
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "labels": word})),
               format!("\"drop\" is not a label for {key} sub {stream}"));
    assert_unchanged(&h, &id, before);
}

#[test]
fn a_collision_answer_for_the_held_path_is_accepted() {
    let (h, mut c, id, target) = held_two_subs();
    let path = h.record(&id).titles[0].decision.clone().unwrap().path.unwrap().path;
    let answer = json!({"collision": [{"path": path, "action": "keep_both"}]});
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answer}));
    let decisions = |h: &Harness| -> Vec<Event> {
        h.transitions(&id).into_iter().filter_map(|t| t.event).filter(|e| matches!(e, Event::DecisionDone { .. })).collect()
    };
    h.wait("the approval decided again", |h| decisions(h).len() >= 2);
    // The second decision, made with the answer, no longer holds the job for the collision.
    let Event::DecisionDone { reasons, .. } = &decisions(&h)[1] else { unreachable!() };
    assert!(!reasons.contains(&ReviewReason::PathCollision), "{reasons:?}");
    let review: Value = serde_json::from_str(&fs::read_to_string(h.job_dir(&id).join("review.json")).unwrap()).unwrap();
    assert_eq!(review["overrides"]["collision"], json!([{"path": path, "action": "keep_both"}]));
    assert!(!h.job_dir(&id).join("review-labels.json").exists(), "a collision answer writes no label");
    assert_eq!(fs::read(&target).unwrap(), b"owner's", "the existing file is kept");
}

#[test]
fn a_corrupt_review_file_refuses_the_approval_naming_it() {
    let (h, mut c, id, _) = held_two_subs();
    let (_, title, stream, _) = kept_subtitle(&h, &id);
    let path = h.job_dir(&id).join("review.json");
    fs::write(&path, b"{").unwrap();
    let before = h.transitions(&id).len();
    let answer = json!({"subtitles": [{"title": title, "stream": stream, "action": "drop"}]});
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "overrides": answer})),
               format!("{}: EOF while parsing an object at line 1 column 1", path.display()));
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::DispositionGate });
    assert_eq!(h.transitions(&id).len(), before);
    assert_eq!(fs::read(&path).unwrap(), b"{", "the file is left as it was");
}

// ---- Fix-after (phase 3 design, part 7; rulings T33-R1 to T33-R4, T33-R15) ----

/// The seconds of one day of `retention_days`.
const DAY: u64 = 86_400;

/// movie-direct with `movie-direct-two-subs`, held for its ambiguous subtitles and approved with no answer, so filed
/// with both subtitle tracks: the harness, a client that has had its snapshot, the filed job's ID and its library file.
/// Its review.json holds that approval, which was asked about both tracks (KP3-R9).
fn filed_two_subs() -> (Harness, Client, String, std::path::PathBuf) {
    let h = stand_in(&["movie-direct", "movie-direct-two-subs"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "NeedsReview")["id"].as_str().unwrap().to_string();
    file_with_both_subtitles(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    c.until_state(Some(&id), "Filed");
    assert_eq!(h.record(&id).titles[0].decision.clone().unwrap().subtitles.kept.len(), 2);
    let target = h.library().join(FINAL);
    assert!(target.is_file(), "the job is filed at {}", target.display());
    (h, c, id, target)
}

/// A `refinalise` that drops the first kept subtitle stream of `id`, with a `commentary` label for it.
fn refinalise_dropping(h: &Harness, id: &str) -> Value {
    let (_, title, stream, _) = kept_subtitle(h, id);
    json!({"job": id, "action": "refinalise",
           "overrides": {"subtitles": [{"title": title, "stream": stream, "action": "drop"}]},
           "labels": [{"title": title, "stream": stream, "kind": "subtitle", "label": "commentary"}]})
}

/// The actions of the reviews that `id`'s review.json holds, in their order.
fn reviews_of(h: &Harness, id: &str) -> Vec<String> {
    let review = fs::read_to_string(h.job_dir(id).join("review.json")).unwrap();
    let review: Value = serde_json::from_str(&review).unwrap();
    let action = |each: &Value| each["action"].as_str().unwrap().to_string();
    review["reviews"].as_array().unwrap().iter().map(action).collect()
}

/// What a refused `refinalise` leaves as it is: the number of the job's transitions, and the bytes of its review.json
/// and of its library file.
fn as_filed(h: &Harness, id: &str, target: &Path) -> (usize, Vec<u8>, Vec<u8>) {
    let review = fs::read(h.job_dir(id).join("review.json")).unwrap();
    (h.transitions(id).len(), review, fs::read(target).unwrap())
}

/// Asserts that a refused `refinalise` left the filed job as it was: still Filed, no new transition, its review.json
/// and its library file with the bytes they had (`before`, which `as_filed` read), and no labels file.
fn assert_still_filed(h: &Harness, id: &str, target: &Path, before: &(usize, Vec<u8>, Vec<u8>)) {
    assert_eq!(h.record(id).state, State::Filed);
    let (transitions, review, library) = as_filed(h, id, target);
    assert_eq!(transitions, before.0);
    assert!(review == before.1, "review.json was written: {}", String::from_utf8_lossy(&review));
    assert!(!h.job_dir(id).join("review-labels.json").exists(), "no review-labels.json was written");
    assert!(library == before.2, "the library file is untouched");
}

/// The staging folder of the job's first title, which holds its ripped file.
fn rip_folder(h: &Harness, id: &str) -> std::path::PathBuf {
    h.staging().join(id).join("rip").join(&h.record(id).titles[0].key)
}

#[test]
fn refinalise_files_a_filed_job_again_with_the_answer() {
    let (h, mut c, id, target) = filed_two_subs();
    let (key, _, stream, verdict) = kept_subtitle(&h, &id);
    let first = h.record(&id).filed_unix.unwrap();
    let later = first + DAY;
    h.host().set_now_ms(later * 1000);
    file_with_one_subtitle(&h, &id);
    c.ok("review_action", refinalise_dropping(&h, &id));
    c.until_state(Some(&id), "Decided");
    c.until_state(Some(&id), "Filed");
    let refinalised =
        |h: &Harness| h.transitions(&id).iter().any(|t| matches!(t.event, Some(Event::ReFinalise { .. })));
    h.wait("the ReFinalise line", refinalised);
    let dir = h.job_dir(&id);
    let review: Value = serde_json::from_str(&fs::read_to_string(dir.join("review.json")).unwrap()).unwrap();
    let reviews = review["reviews"].as_array().unwrap();
    assert_eq!(reviews_of(&h, &id), ["approve", "refinalise"], "{review}");
    assert_eq!(reviews[1]["time_unix"], json!(later));
    let labels: Value = serde_json::from_str(&fs::read_to_string(dir.join("review-labels.json")).unwrap()).unwrap();
    assert_eq!(labels["labels"], json!([{"time_unix": later, "title_key": key, "stream": stream, "kind": "subtitle",
                                         "label": "commentary", "verdict": verdict}]));
    // The first remux kept both subtitle tracks; the re-filing's keeps one.
    let remuxes = common::remux_subtitle_tracks(&h);
    assert_eq!(remuxes.len(), 2, "{remuxes:?}");
    assert!(remuxes[0].contains(','), "{remuxes:?}");
    assert!(!remuxes[1].is_empty() && !remuxes[1].contains(','), "{remuxes:?}");
    // Z17: the retention counts from the new filing.
    let record = h.record(&id);
    assert_eq!(record.state, State::Filed);
    assert_eq!(record.filed_unix, Some(later));
    assert!(target.is_file());
    let filed = |h: &Harness| h.notifications().iter().filter(|n| n.event == NotifyEvent::Filed).count();
    h.wait("the second filed notification", |h| filed(h) == 2);
}

#[test]
fn refinalise_of_a_job_that_is_not_filed_is_refused_naming_its_state() {
    let (h, mut c, id, _) = held_two_subs();
    let before = h.transitions(&id).len();
    assert_eq!(c.err("review_action", refinalise_dropping(&h, &id)),
               format!("job {id} is NeedsReview: only a filed job can be filed again"));
    assert_unchanged(&h, &id, before);
}

#[test]
fn refinalise_without_an_answer_is_refused() {
    let (h, mut c, id, target) = filed_two_subs();
    let before = as_filed(&h, &id, &target);
    let refused = format!("job {id}: no answer was given, so there is nothing to file again");
    assert_eq!(c.err("review_action", json!({"job": id, "action": "refinalise"})), refused);
    let empty = json!({"job": id, "action": "refinalise", "overrides": {}, "labels": []});
    assert_eq!(c.err("review_action", empty), refused);
    // Naming a track with the word it stands as asks for nothing either.
    let (key, _, stream, stands) = kept_subtitle(&h, &id);
    let named = json!({"job": id, "action": "refinalise", "named": {format!("{key} sub {stream}"): stands}});
    assert_eq!(c.err("review_action", named), refused);
    assert_still_filed(&h, &id, &target, &before);
}

#[test]
fn refinalise_after_the_retention_ended_is_refused_naming_the_day() {
    let (h, mut c, id, target) = filed_two_subs();
    let before = as_filed(&h, &id, &target);
    let filed = h.record(&id).filed_unix.unwrap();
    // The fixture's retention_days is the default, 7: eight days on, the retention has ended, and no pass has run.
    h.host().set_now_ms((filed + 8 * DAY) * 1000);
    assert!(rip_folder(&h, &id).is_dir(), "the rip is still there");
    let (year, month, day) = lazymkv_core::lookup::stale::civil_date(filed + 7 * DAY);
    assert_eq!(c.err("review_action", refinalise_dropping(&h, &id)), format!(
        "job {id}'s rip was kept until {year:04}-{month:02}-{day:02} and is deleted: to change the job, rip the disc \
         again (rip-again)"));
    assert_still_filed(&h, &id, &target, &before);
}

#[test]
fn refinalise_of_a_job_whose_rip_is_missing_is_refused_naming_rip_again() {
    let (h, mut c, id, target) = filed_two_subs();
    let before = as_filed(&h, &id, &target);
    let folder = rip_folder(&h, &id);
    for entry in fs::read_dir(&folder).unwrap() {
        fs::remove_file(entry.unwrap().path()).unwrap();
    }
    assert_eq!(c.err("review_action", refinalise_dropping(&h, &id)), format!(
        "job {id}'s rip is not on the staging share ({} holds no ripped file): to change the job, rip the disc again \
         (rip-again)", folder.display()));
    assert_still_filed(&h, &id, &target, &before);
}

#[test]
fn refinalise_while_the_staging_share_is_down_is_refused_and_nothing_is_saved() {
    let (h, mut c, id, target) = filed_two_subs();
    let before = as_filed(&h, &id, &target);
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    assert_eq!(c.err("review_action", refinalise_dropping(&h, &id)), format!(
        "the staging share did not answer (cable out), so the rip of job {id} could not be checked; nothing was \
         changed"));
    assert_still_filed(&h, &id, &target, &before);
}

#[test]
fn a_second_refinalise_while_the_first_is_checked_is_refused() {
    let (h, mut c, id, _) = filed_two_subs();
    file_with_one_subtitle(&h, &id);
    let staging = h.staging().to_str().unwrap().to_string();
    let gate = h.shares().stall(&staging);
    let first = c.send("review_action", refinalise_dropping(&h, &id));
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the check never reached the staging share");
    let mut other = Client::open(&h);
    other.snapshot();
    assert_eq!(other.err("review_action", refinalise_dropping(&h, &id)),
               format!("job {id} is already queued to file again"));
    assert_eq!(reviews_of(&h, &id), ["approve"], "nothing is saved while the rip is checked");
    gate.release();
    assert!(matches!(c.reply_to(first).1, Reply::Ok { .. }), "the first refinalise is accepted");
    c.until_state(Some(&id), "Filed");
    let refinalised = h.transitions(&id).iter().filter(|t| matches!(t.event, Some(Event::ReFinalise { .. }))).count();
    assert_eq!(refinalised, 1);
}

/// On a filed job too: a season answer is refused, as a film's sheet has no season item, and a titles answer that
/// leaves the job's only title not wanted is refused with sentence 15; the filed file stays as it is.
#[test]
fn on_a_filed_job_a_season_answer_is_refused_and_titles_answers_are_checked() {
    let (h, mut c, id, target) = filed_two_subs();
    let before = as_filed(&h, &id, &target);
    let season = json!({"job": id, "action": "refinalise", "overrides": {"season": 2}});
    assert_eq!(c.err("review_action", season), "no item \"season\" on this sheet");
    let title = h.record(&id).titles[0].scan_title;
    let ignored = json!({"titles": [{"title": title, "role": "ignored"}]});
    let titles = json!({"job": id, "action": "refinalise", "overrides": ignored});
    assert_eq!(c.err("review_action", titles),
               "the answers leave no title to file: at least one title must be the movie or a named cut");
    assert_still_filed(&h, &id, &target, &before);
}

#[test]
fn review_of_a_filed_job_whose_rip_is_gone_says_it_cannot_be_filed_again() {
    let (h, mut c, id, _) = filed_two_subs();
    let doc = c.ok("review", json!({"job": id}));
    assert_eq!(doc.get("cannot_refile"), None, "{doc}");
    fs::remove_dir_all(rip_folder(&h, &id)).unwrap();
    let doc = c.ok("review", json!({"job": id}));
    assert_eq!(doc["cannot_refile"], json!(
        "This job's rip is no longer on the staging share, so the job cannot be filed again. To change it, rip the \
         disc again (rip-again)."), "{doc}");
}

/// Sentence 8: while the staging share does not answer, the sheet says so with the reason, and that the job cannot be
/// filed again now.
#[test]
fn review_of_a_filed_job_while_the_staging_share_is_down_says_so() {
    let (h, mut c, id, _) = filed_two_subs();
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    let doc = c.ok("review", json!({"job": id}));
    assert_eq!(doc["cannot_refile"], json!(
        "The staging share does not answer (cable out), so the job cannot be filed again now."), "{doc}");
}

/// Ruling T33-E15: past its retention the sheet says the job cannot be filed again, with the day the retention ended,
/// even while no pass has deleted the rip, as `refinalise` is then refused with that day.
#[test]
fn review_of_a_filed_job_past_its_retention_says_it_cannot_be_filed_again() {
    let (h, mut c, id, _) = filed_two_subs();
    let filed = h.record(&id).filed_unix.unwrap();
    h.host().set_now_ms((filed + 8 * DAY) * 1000);
    assert!(rip_folder(&h, &id).is_dir(), "the rip is still there");
    let (_, month, day) = lazymkv_core::lookup::stale::civil_date(filed + 7 * DAY);
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let doc = c.ok("review", json!({"job": id}));
    let sentence = format!(
        "This job's rip was kept until {day} {} and is deleted, so the job cannot be filed again. To change it, rip \
         the disc again (rip-again).",
        months[month as usize - 1]
    );
    assert_eq!(doc["cannot_refile"], json!(sentence), "{doc}");
}

/// Ruling T33-R4: a record written before `in_library` existed gets it from `filed` when ReFinalise is delivered, so
/// the job's own file is no collision and is replaced in place.
#[test]
fn a_job_filed_before_in_library_existed_is_filed_again_in_place() {
    let h = stand_in(&["movie-direct", "movie-direct-two-subs"], settings());
    h.insert("tok0", DISC_A);
    h.run_until("NeedsReview");
    let id = h.job_ids().into_iter().next().unwrap();
    file_with_both_subtitles(&h, &id);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.run_until("Filed");
    let path = h.job_dir(&id).join("state.json");
    let mut state: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    for title in state["titles"].as_array_mut().unwrap() {
        assert!(title.as_object_mut().unwrap().remove("in_library").is_some(), "File wrote in_library: {title}");
    }
    fs::write(&path, serde_json::to_string_pretty(&state).unwrap()).unwrap();
    assert_eq!(h.record(&id).titles[0].in_library, None);
    file_with_one_subtitle(&h, &id);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", refinalise_dropping(&h, &id));
    h.wait("the job filed again", |h| {
        let lines = h.transitions(&id);
        let at = lines.iter().position(|t| matches!(t.event, Some(Event::ReFinalise { .. })));
        at.is_some_and(|at| lines[at..].last().is_some_and(|t| t.new == State::Filed))
    });
    let lines = h.transitions(&id);
    let at = lines.iter().position(|t| matches!(t.event, Some(Event::ReFinalise { .. }))).unwrap();
    assert!(lines[at..].iter().all(|t| !matches!(t.new, State::NeedsReview { .. })), "never held: {lines:?}");
    let target = h.library().join(FINAL);
    let files: Vec<_> = fs::read_dir(target.parent().unwrap()).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(files, vec![target.clone()], "one file in the film's folder");
    assert!(h.record(&id).titles[0].in_library.is_some());
}

// ---- A film far shorter than TMDb's running time (phase 4b, PU-1) ----

/// Another film than the disc's own, whose record `with_another_film` answers.
const ANOTHER: i64 = 900003;

/// TMDb answers `ANOTHER` with a running time of 170 min, too long for the disc's 1 h 59 min as well.
fn with_another_film(h: &Harness) {
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: ANOTHER };
    h.http().answer(&record_url(film), 200, &common::film_record(ANOTHER, "Another Made Up Film", 170));
}

/// The film's file once the job is filed as `ANOTHER`.
const ANOTHER_FINAL: &str =
    "Another Made Up Film (1999) {tmdb-900003}/Another Made Up Film (1999) {tmdb-900003} - 1080p.mkv";

/// A `review_action` for `id` that names the film `film`.
fn naming_a_film(id: &str, action: &str, film: i64) -> Value {
    json!({"job": id, "action": action, "overrides": {"identity": {"kind": "movie", "id": film}}})
}

/// The reasons the job's last ReviewApproved or ReFinalise approves.
fn last_approved(h: &Harness, id: &str) -> Vec<ReviewReason> {
    let approved = |line: lazymkv_core::record::Transition| match line.event {
        Some(Event::ReviewApproved { approved_reasons, .. } | Event::ReFinalise { approved_reasons }) => {
            Some(approved_reasons)
        }
        _ => None,
    };
    h.transitions(id).into_iter().filter_map(approved).last().expect("an approval or a re-filing")
}

/// The reasons the last review in the job's review.json was given.
fn last_reviewed(h: &Harness, id: &str) -> Value {
    let review: Value = serde_json::from_slice(&fs::read(h.job_dir(id).join("review.json")).unwrap()).unwrap();
    review["reviews"].as_array().unwrap().last().unwrap()["reasons"].clone()
}

/// Answers that keep the job's one sound track, first and as the default: a track answer that changes nothing.
fn keeping_the_sound(h: &Harness, id: &str) -> Value {
    let title = h.record(id).titles[0].scan_title;
    json!({"audio": [{"title": title, "stream": 1, "action": "keep", "order": 0, "default": true}]})
}

/// Asserts that the answers saved in the job's review.json name `ANOTHER` while its plan still names its first film.
fn another_film_is_saved_and_not_planned(h: &Harness, id: &str) {
    let review: Value = serde_json::from_slice(&fs::read(h.job_dir(id).join("review.json")).unwrap()).unwrap();
    assert_eq!(review["overrides"]["identity"], json!({"kind": "movie", "id": ANOTHER}));
    assert_eq!(h.record(id).plan.unwrap().identity.tmdb, Some(common::FILM));
}

/// A disc whose main title TheDiscDB names, 1 h 59 min of a film TMDb says runs 179 min, held for `film_too_short`
/// alone.
fn held_half_film() -> (Harness, Client, String) {
    let h = stand_in(&["movie-direct", "movie-direct-main-playlist"], settings());
    h.http().answer(&record_url(common::FILM), 200, &common::film_of(&h, 179));
    common::skip_the_scenarios_film(&h);
    let id = common::held(&h, DISC_A);
    assert_eq!(common::decided_reasons(&h, &id), [[ReviewReason::FilmTooShort]]);
    let mut c = Client::open(&h);
    c.snapshot();
    (h, c, id)
}

/// The hold's message says how much of the film the disc holds, as the sheet does, from the job folder's scan.
#[test]
fn a_held_half_films_message_says_how_much_of_the_film_the_disc_holds() {
    let (h, _c, id) = held_half_film();
    h.settle();
    let held = h.notifications().into_iter().filter(|sent| matches!(sent.event, NotifyEvent::NeedsReview { .. }));
    let held: Vec<String> = held.map(|sent| sent.message).collect();
    let told = format!(
        "Synthetic Movie: This disc holds 1 h 59 min of a movie that runs 2 h 59 min. It may be one of two discs. \
         Answer with: lazymkvctl review {id}"
    );
    assert_eq!(held, [told]);
}

/// PU-1: the length of a film the owner names in review is checked too. The job is held once more, and a plain
/// approval then files it.
#[test]
fn a_film_named_in_review_that_is_too_long_for_the_disc_is_held_once_more() {
    let h = stand_in(&["movie-direct", "movie-direct-no-identity"], settings());
    with_another_film(&h);
    let id = common::held(&h, DISC_A);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", naming_a_film(&id, "approve", ANOTHER));
    assert_eq!(common::stopped_after(&h, &id, 2), "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(
        common::decided_reasons(&h, &id),
        [[ReviewReason::IdentityUnknown], [ReviewReason::FilmTooShort]]
    );
    assert!(!h.library().join(ANOTHER_FINAL).exists());
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::stopped_after(&h, &id, 3), "Filed", "{:?}", h.record(&id).message);
    assert!(h.library().join(ANOTHER_FINAL).is_file());
}

/// PU-1: a job held as too short for one film is given another film, which is too long for the disc as well. The
/// approval was given for the first film's length, so the job is held again; a plain approval then files it.
#[test]
fn a_second_film_that_is_too_long_is_held_too() {
    let (h, mut c, id) = held_half_film();
    with_another_film(&h);
    c.ok("review_action", naming_a_film(&id, "approve", ANOTHER));
    assert_eq!(common::stopped_after(&h, &id, 2), "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(common::decided_reasons(&h, &id)[1], [ReviewReason::FilmTooShort]);
    assert_eq!(last_approved(&h, &id), []);
    assert_eq!(last_reviewed(&h, &id), json!(["film_too_short"]), "review.json keeps what the owner was shown");
    let short = h.record(&id).titles[0].decision.clone().unwrap().short;
    assert_eq!(short.map(|short| short.runtime_min), Some(170), "the length of the film named last");
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::stopped_after(&h, &id, 3), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(last_approved(&h, &id), [ReviewReason::FilmTooShort]);
    assert!(h.library().join(ANOTHER_FINAL).is_file());
}

/// PU-1: an answer that names the job's own film again keeps the approval of its length, at the gate and when the filed
/// job is filed again.
#[test]
fn the_same_film_named_again_is_not_held_again_for_its_length() {
    let (h, mut c, id) = held_half_film();
    c.ok("review_action", naming_a_film(&id, "approve", common::FILM.id));
    assert_eq!(common::stopped_after(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(last_approved(&h, &id), [ReviewReason::FilmTooShort]);
    c.ok("review_action", naming_a_film(&id, "refinalise", common::FILM.id));
    assert_eq!(common::stopped_after(&h, &id, 3), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(last_approved(&h, &id), [ReviewReason::FilmTooShort]);
}

/// PU-1: the same when a filed job is given another film: its filed decision's length was the first film's. The job is
/// held, and the first film's file stays until the approval files it as the other film.
#[test]
fn a_filed_half_film_given_another_film_that_is_too_long_is_held() {
    let (h, mut c, id) = held_half_film();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::stopped_after(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    with_another_film(&h);
    c.ok("review_action", naming_a_film(&id, "refinalise", ANOTHER));
    assert_eq!(common::stopped_after(&h, &id, 3), "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(common::decided_reasons(&h, &id)[2], [ReviewReason::FilmTooShort]);
    assert_eq!(last_approved(&h, &id), []);
    assert_eq!(last_reviewed(&h, &id), json!(["film_too_short"]), "review.json keeps what the owner was shown");
    assert!(h.library().join(FINAL).is_file() && !h.library().join(ANOTHER_FINAL).exists());
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::stopped_after(&h, &id, 4), "Filed", "{:?}", h.record(&id).message);
    assert!(h.library().join(ANOTHER_FINAL).is_file() && !h.library().join(FINAL).exists());
}

/// PU-1 with the questions on what to keep (KP3-R9): a half film approved as it stands is remembered as the user's
/// answer, so the next rip of the disc files without the question. The approval counts for that one film: another film
/// for which the disc is too short as well is held.
#[test]
fn a_half_film_approved_once_is_filed_without_a_question_at_the_next_rip() {
    let (h, mut c, id) = held_half_film();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::stopped_after(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    let read = |path: &Path| -> Value { serde_json::from_slice(&fs::read(path).unwrap()).unwrap() };
    let review = read(&h.job_dir(&id).join("review.json"));
    let asked = json!([format!("{} title", h.record(&id).titles[0].key)]);
    assert_eq!(review["reviews"][0]["asked"], asked, "{review}");
    let remembered = read(&h.data().join("remembered").join(format!("{}.json", h.fingerprint(DISC_A))));
    assert_eq!(remembered["by"], json!("user"), "{remembered}");

    // The first job's file at its path would hold the second one.
    fs::remove_file(h.library().join(FINAL)).unwrap();
    c.ok("rip_again", json!({"job": id}));
    h.remove("tok0");
    h.insert("tok0", DISC_A);
    let second = id.replace("-1", "-2");
    h.wait("the second job", |h| h.job_ids().contains(&second));
    assert_eq!(common::stopped_after(&h, &second, 1), "Filed", "{:?}", h.record(&second).message);
    assert_eq!(common::decided_reasons(&h, &second), [[]]);
    assert!(h.library().join(FINAL).is_file());

    with_another_film(&h);
    c.ok("review_action", naming_a_film(&second, "refinalise", ANOTHER));
    assert_eq!(common::stopped_after(&h, &second, 2), "NeedsReview", "{:?}", h.record(&second).message);
    assert_eq!(common::decided_reasons(&h, &second)[1], [ReviewReason::FilmTooShort]);
    c.ok("review_action", json!({"job": second, "action": "approve"}));
    assert_eq!(common::stopped_after(&h, &second, 3), "Filed", "{:?}", h.record(&second).message);
    assert!(h.library().join(ANOTHER_FINAL).is_file());
}

/// PU-1, Review Focus 1: a half film filed before the check existed, so its record says nothing of its length. A track
/// answer decides it again: it is held once, for its length, and an approval files it.
#[test]
fn a_filed_half_film_changed_afterwards_is_held_once() {
    let (h, mut c, id) = held_half_film();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.run_until("Filed");
    // The record as an engine without the check wrote it: no reason, no lengths, filed without a question.
    let path = h.job_dir(&id).join("state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let decision = state["titles"][0]["decision"].as_object_mut().unwrap();
    assert_eq!(decision.insert("reviews".to_string(), json!([])), Some(json!(["film_too_short"])));
    assert!(decision.remove("short").is_some());
    assert_eq!(decision.insert("disposition".to_string(), json!("auto_file")), Some(json!("needs_review")));
    fs::write(&path, serde_json::to_string_pretty(&state).unwrap()).unwrap();
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    let keep = keeping_the_sound(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": keep}));
    assert_eq!(common::stopped_after(&h, &id, 3), "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(last_approved(&h, &id), [], "the filed decision had no reason");
    assert_eq!(common::decided_reasons(&h, &id)[2], [ReviewReason::FilmTooShort]);
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::stopped_after(&h, &id, 4), "Filed", "{:?}", h.record(&id).message);
    assert!(h.library().join(FINAL).is_file());
}

/// Makes the held job `id` one from before the questions on what to keep: its own settings without their answers, read
/// by the engine started again.
fn from_before_the_questions(h: &Harness, id: &str) -> Client {
    let path = h.job_dir(id).join("settings.json");
    let mut own: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(own.as_object_mut().unwrap().remove("keep").is_some());
    fs::write(&path, own.to_string()).unwrap();
    h.restart();
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// `held_half_film` approved with `ANOTHER` named while a second rip of the disc has the file-phase slot: the answer is
/// saved and the approval waits, so the job is still held and its plan still names the first film. Gives the hold on
/// the second rip's Probe too.
fn another_film_waits_for_the_slot() -> (Harness, Client, String, common::ProbeHold) {
    another_film_waits(held_half_film())
}

/// The same for this held half film.
fn another_film_waits((h, mut c, id): (Harness, Client, String)) -> (Harness, Client, String, common::ProbeHold) {
    with_another_film(&h);
    let (hold, _) = common::second_rip_holds_the_slot(&h, &id);
    c.ok("review_action", naming_a_film(&id, "approve", ANOTHER));
    assert_eq!(h.state_of(&id), "NeedsReview");
    another_film_is_saved_and_not_planned(&h, &id);
    (h, c, id, hold)
}

/// Asserts that the job's next decision holds it for the length of `ANOTHER` with nothing filed as that film, and that
/// one plain approval then files it.
fn held_for_the_other_film_then_filed(h: &Harness, c: &mut Client, id: &str, decisions: usize) {
    assert_eq!(common::stopped_after(h, id, decisions), "NeedsReview", "{:?}", h.record(id).message);
    assert_eq!(common::decided_reasons(h, id)[decisions - 1], [ReviewReason::FilmTooShort]);
    assert_eq!(last_approved(h, id), []);
    let short = h.record(id).titles[0].decision.clone().unwrap().short;
    assert_eq!(short.map(|short| short.runtime_min), Some(170));
    assert!(!h.library().join(ANOTHER_FINAL).exists());
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::stopped_after(h, id, decisions + 1), "Filed", "{:?}", h.record(id).message);
    assert_eq!(last_approved(h, id), [ReviewReason::FilmTooShort]);
    assert!(h.library().join(ANOTHER_FINAL).is_file());
}

/// PU-1: a plain approval given while the one that named another film still waits for the slot takes its place. The
/// saved answers name the other film, so its length is not approved by it. So it is for a job from before the questions
/// on what to keep too, whose plain approval is not recorded.
#[test]
fn a_plain_approval_over_a_waiting_one_does_not_approve_the_other_films_length() {
    for of_the_group in [true, false] {
        let (h, mut c, id) = held_half_film();
        if !of_the_group {
            drop(c);
            c = from_before_the_questions(&h, &id);
        }
        let (h, mut c, id, hold) = another_film_waits((h, c, id));
        c.ok("review_action", json!({"job": id, "action": "approve"}));
        assert_eq!(common::decided_reasons(&h, &id).len(), 1, "both approvals came before the slot was free");
        let review: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("review.json")).unwrap()).unwrap();
        assert_eq!(review["reviews"].as_array().unwrap().len(), if of_the_group { 2 } else { 1 }, "{review}");
        hold.release();
        held_for_the_other_film_then_filed(&h, &mut c, &id, 2);
    }
}

/// PU-1: the same when the second approval holds a track answer and names no film.
#[test]
fn a_track_answer_over_a_waiting_approval_does_not_approve_the_other_films_length() {
    let (h, mut c, id, hold) = another_film_waits_for_the_slot();
    let keep = keeping_the_sound(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": keep}));
    assert_eq!(common::decided_reasons(&h, &id).len(), 1, "both approvals came before the slot was free");
    hold.release();
    held_for_the_other_film_then_filed(&h, &mut c, &id, 2);
}

/// PU-1 with two approvals of the job's own film (KP3-E34): the one that waits for the slot has a track answer, and the
/// one that takes its place has none. The sheet of both showed the film's length, so the job files at once, with the
/// answer of the first.
#[test]
fn a_plain_approval_over_a_waiting_one_approves_the_films_own_length() {
    let (h, mut c, id) = held_half_film();
    let (hold, _) = common::second_rip_holds_the_slot(&h, &id);
    let keep = keeping_the_sound(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": keep}));
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::decided_reasons(&h, &id).len(), 1, "both approvals came before the slot was free");
    hold.release();
    assert_eq!(common::stopped_after(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(last_approved(&h, &id), [ReviewReason::FilmTooShort]);
    let review: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("review.json")).unwrap()).unwrap();
    assert_eq!(review["overrides"]["audio"], keep["audio"], "{review}");
    let asked: Vec<&Value> = review["reviews"].as_array().unwrap().iter().map(|given| &given["asked"]).collect();
    let film = json!([format!("{} title", h.record(&id).titles[0].key)]);
    assert_eq!(asked, [&film, &film], "{review}");
}

/// PU-1: a plain approval whose saved answers cannot be read is refused, since they may name another film.
#[test]
fn a_plain_approval_with_an_unreadable_review_json_is_refused() {
    let (h, mut c, id) = held_half_film();
    let review = h.job_dir(&id).join("review.json");
    fs::write(&review, b"not json").unwrap();
    let refusal = c.err("review_action", json!({"job": id, "action": "approve"}));
    assert!(refusal.starts_with(&format!("{}: ", review.display())), "{refusal}");
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!(common::decided_reasons(&h, &id).len(), 1, "nothing was delivered");
}

/// Forces the engine to stop while the approval that named another film (`another_film_waits_for_the_slot`) waits for
/// the slot: the harness, with no engine, and the job.
fn stopped_while_another_film_waits() -> (Harness, String) {
    let (h, mut c, id, hold) = another_film_waits_for_the_slot();
    h.shutdown_handle().shutdown(true);
    // The handle's request reaches the owner before this one, so the forced shutdown already waits for the Probe.
    assert_eq!(c.err("review", json!({"job": id})), "the engine is stopping (design part 3.8)");
    hold.release();
    assert!(h.wait_for_exit(WAIT * ci_factor()), "the forced shutdown never ended");
    (h, id)
}

/// PU-1: the engine is stopped while the approval that named another film waits for the slot. The next engine gives the
/// approval again (WR-R18), and it still does not approve that film's length.
#[test]
fn a_waiting_approval_after_a_restart_does_not_approve_the_other_films_length() {
    let (h, id) = stopped_while_another_film_waits();
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    held_for_the_other_film_then_filed(&h, &mut c, &id, 2);
}

/// PU-1: the same with an engine that crashed. The waiting approval is lost and its saved answers are not, so a plain
/// approval to the engine that starts again does not approve that film's length.
#[test]
fn a_plain_approval_after_a_restart_does_not_approve_the_other_films_length() {
    let (h, id) = stopped_while_another_film_waits();
    // A crash keeps no answer.
    fs::remove_file(h.data().join("kept-answers.json")).unwrap();
    h.restart();
    another_film_is_saved_and_not_planned(&h, &id);
    assert_eq!(common::decided_reasons(&h, &id).len(), 1, "the waiting approval was not delivered");
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    held_for_the_other_film_then_filed(&h, &mut c, &id, 2);
}

/// PU-1: a filed job is given another film, whose answer is saved, but the ReFinalise cannot be persisted, so the job
/// stays filed as the first. A later re-filing that names no film is planned as the other one: its length is not
/// approved by the first film's.
#[test]
fn a_later_refiling_does_not_approve_the_length_of_a_film_saved_before() {
    let (h, mut c, id) = held_half_film();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(common::stopped_after(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    with_another_film(&h);
    h.refuse_persists(|_, transition| matches!(transition.event, Some(Event::ReFinalise { .. })));
    c.ok("review_action", naming_a_film(&id, "refinalise", ANOTHER));
    let undone = "ReFinalise was not delivered: its transition could not be persisted";
    let logged = |h: &Harness| fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap().contains(undone);
    h.wait("the undelivered ReFinalise", logged);
    h.allow_persists();
    another_film_is_saved_and_not_planned(&h, &id);
    assert_eq!(h.state_of(&id), "Filed");
    let keep = keeping_the_sound(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": keep}));
    held_for_the_other_film_then_filed(&h, &mut c, &id, 3);
}

// ---- Discard (phase 3 design, part 6.8; ruling T32-R7) ----

/// A job held at the disposition gate in a scripted harness, with a client that has read its snapshot.
fn held_job() -> (Harness, Client, String) {
    let h = scripted(held_script());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "NeedsReview")["id"].as_str().unwrap().to_string();
    (h, c, id)
}

/// Waits for the engine.log line `line`, then for the pass that wrote it to end (`busy` clears at `CleanupDone`).
fn wait_for_pass(h: &Harness, line: &str) {
    h.wait(line, |h| h.engine_log().contains(line));
    h.wait("the pass's end", |h| !h.busy());
}

#[test]
fn a_held_job_is_discarded_and_its_data_goes() {
    let (h, mut c, id) = held_job();
    let staged = h.staging().join(&id);
    fs::create_dir_all(staged.join("rip/t00-00800")).unwrap();
    fs::write(staged.join("rip/t00-00800/title_t00.mkv"), b"rip").unwrap();
    let partials = h.library().join(".lazymkv-partial");
    fs::create_dir_all(&partials).unwrap();
    let own = partials.join(format!("{id}-t00-00800.mkv.partial"));
    fs::write(&own, b"partial").unwrap();
    let other = partials.join(format!("{:032x}-1-t00-00800.mkv.partial", 0xabc));
    fs::write(&other, b"another job's").unwrap();
    let film = h.library().join(FINAL);
    fs::create_dir_all(film.parent().unwrap()).unwrap();
    fs::write(&film, b"owner's").unwrap();
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    assert_eq!(h.record(&id).state, State::Discarded, "persisted before the reply");
    wait_for_pass(&h, &format!("cleanup: {id}: deleted its staging folder"));
    assert!(!staged.exists());
    assert!(h.staging().is_dir());
    assert!(!own.exists());
    assert_eq!(fs::read(&other).unwrap(), b"another job's");
    assert_eq!(fs::read(&film).unwrap(), b"owner's");
    assert!(h.engine_log().contains(&format!("cleanup: {id}: deleted the partial file {id}-t00-00800.mkv.partial")));
    let state: JobRecord = serde_json::from_slice(&fs::read(h.job_dir(&id).join("state.json")).unwrap()).unwrap();
    assert_eq!(state.state, State::Discarded);
    let history = c.ok("history", json!({}));
    let listed = history.as_array().unwrap().iter().find(|job| job["id"] == json!(id)).expect("history lists the job");
    assert_eq!(listed["state"], json!({"state": "Discarded"}));
    let discarded = h.transitions(&id).into_iter().last().unwrap();
    assert_eq!(discarded.event, Some(Event::ReviewDiscarded));
    assert_eq!(discarded.actions, vec![Action::DeleteJobData]);
}

#[test]
fn a_failed_job_and_a_waiting_job_can_be_discarded() {
    let h = scripted(vec![]);
    let failed = seed(&h, 3, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("discard", json!({"job": failed})), Value::Null);
    assert_eq!(h.record(&failed).state, State::Discarded);
    drop((c, h));

    let h = stand_in(&["movie-direct"], settings());
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingShare")["id"].as_str().unwrap().to_string();
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    assert_eq!(h.record(&id).state, State::Discarded);
    // A retry of the discarded job is refused, naming its state.
    assert!(c.err("retry", json!({"job": id})).contains("is Discarded"));
}

#[test]
fn discard_of_a_running_job_is_refused_naming_cancel() {
    let h = scripted(hanging_at("RipTitle", 0));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RipTitle", 1);
    let id = id_of(&h, DISC_A);
    let lines = h.transitions(&id).len();
    assert_eq!(c.err("discard", json!({"job": id})), format!("job {id} has a step running: cancel it first"));
    assert_eq!(h.record(&id).state, State::Ripping);
    assert_eq!(h.transitions(&id).len(), lines);
}

#[test]
fn discard_of_a_filed_job_is_refused_naming_its_state() {
    let h = scripted(vec![]);
    let id = seed_filed(&h, 4, 1_792_800_000 - 30 * 86_400);
    fs::create_dir_all(h.staging().join(&id).join("rip")).unwrap();
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(
        c.err("discard", json!({"job": id})),
        format!("job {id} is Filed: only a held, failed or waiting job can be discarded")
    );
    assert_eq!(c.err("discard", json!({"job": "nope-1"})), "no job nope-1");
    h.settle();
    assert_eq!(h.record(&id).state, State::Filed);
    assert!(h.staging().join(&id).join("rip").is_dir(), "a refused discard starts no deletion");
}

/// Review Focus 3: a discard while the staging share is down is persisted at once and deletes nothing; a later pass
/// deletes the data once the share answers.
#[test]
fn a_discard_while_the_share_is_down_deletes_at_a_later_pass() {
    let (h, mut c, id) = held_job();
    let staged = h.staging().join(&id).join("rip/t00-00800/title_t00.mkv");
    fs::create_dir_all(staged.parent().unwrap()).unwrap();
    fs::write(&staged, b"rip").unwrap();
    let root = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&root, Reach::Unreachable("cable out".to_string()));
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    assert_eq!(h.record(&id).state, State::Discarded);
    wait_for_pass(&h, &format!("cleanup: the staging root {root} was not reached: cable out; 1 job(s) skipped"));
    assert_eq!(fs::read(&staged).unwrap(), b"rip");
    h.shares().set_reach(&root, Reach::Reachable);
    h.run_cleanup();
    assert!(!h.staging().join(&id).exists());
    assert!(h.engine_log().contains(&format!("cleanup: {id}: deleted its staging folder")));
}

#[test]
fn a_discarded_jobs_pending_tuning_copy_is_dropped() {
    let h = scripted(vec![]);
    let id = seed(&h, 5, State::NeedsReview { held: Held::DispositionGate });
    let path = h.job_dir(&id).join("state.json");
    let mut r: JobRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    r.tuning_copy = Some(TuningCopy::Pending);
    fs::write(&path, serde_json::to_vec(&r).unwrap()).unwrap();
    fs::create_dir_all(h.staging().join(&id).join("tuning/t00-00800")).unwrap();
    let (staging, tuning) = (h.staging().to_str().unwrap().to_string(), h.tuning().to_str().unwrap().to_string());
    // With neither share answering, the start's copy attempt waits for tuning_root and the copy stays pending.
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    h.shares().set_reach(&tuning, Reach::Unreachable("cable out".to_string()));
    h.restart();
    h.wait_copy();
    assert_eq!(h.record(&id).tuning_copy, Some(TuningCopy::Pending));
    h.shares().set_reach(&staging, Reach::Reachable);
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    let record = h.record(&id);
    assert_eq!((record.state, record.tuning_copy), (State::Discarded, Some(TuningCopy::Dropped)));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""tuning_copy": "dropped""#) || text.contains(r#""tuning_copy":"dropped""#), "{text}");
    // The cleanup no longer waits for the copy, and the copy is not tried again.
    wait_for_pass(&h, &format!("cleanup: {id}: deleted its staging folder"));
    assert!(!h.staging().join(&id).exists());
    assert_eq!(h.run_copies(), Vec::<String>::new());
    h.shares().set_reach(&tuning, Reach::Reachable);
    h.run_cleanup();
    h.settle();
    assert_eq!(h.record(&id).tuning_copy, Some(TuningCopy::Dropped));
    assert!(!h.tuning().join("dataset").join(&id).exists());
}

#[test]
fn discard_preview_counts_the_staging_folder() {
    let (h, mut c, id) = held_job();
    assert_eq!(c.ok("discard_preview", json!({"job": id})), json!({"bytes": 0, "files": 0}), "no folder yet");
    let staged = h.staging().join(&id);
    fs::create_dir_all(staged.join("rip/t00-00800")).unwrap();
    fs::create_dir_all(staged.join("tuning/t00-00800/empty")).unwrap();
    fs::write(staged.join("rip/t00-00800/title_t00.mkv"), b"12345").unwrap();
    fs::write(staged.join("tuning/t00-00800/audio-proxy.mka"), b"123").unwrap();
    let outside = h.library().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("big.mkv"), vec![0u8; 1000]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, staged.join("rip").join("link")).unwrap();
    #[cfg(windows)]
    {
        // The link's path is joined part by part: `mklink` reads a forward slash in it as the start of a switch.
        let link = staged.join("rip").join("link");
        let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(&link).arg(&outside)
            .output().unwrap();
        assert!(made.status.success(), "mklink /J failed");
    }
    assert_eq!(c.ok("discard_preview", json!({"job": id})), json!({"bytes": 8, "files": 2}));
    // A library file that the job moved aside is kept from the discard on, however long ago it was moved (RF-R13).
    fs::create_dir_all(staged.join("replaced")).unwrap();
    fs::write(staged.join("replaced/Made Up - 1080p.mkv"), b"1234").unwrap();
    let now = 1_792_800_000 + 3 * DAY;
    h.host().set_now_ms(now * 1000);
    assert_eq!(
        c.ok("discard_preview", json!({"job": id})),
        json!({"bytes": 8, "files": 2, "kept_bytes": 4, "kept_files": 1, "aside_until_unix": now + 7 * DAY})
    );
    let root = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&root, Reach::Unreachable("cable out".to_string()));
    assert_eq!(
        c.ok("discard_preview", json!({"job": id})),
        json!({"unknown": "the staging share did not answer: cable out"})
    );
    assert_eq!(c.err("discard_preview", json!({"job": "nope-1"})), "no job nope-1");
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::DispositionGate }, "a preview changes nothing");
    assert!(staged.join("rip/t00-00800/title_t00.mkv").is_file());
}

/// Fix round 1 (phase 3 design, part 6.8): a job held right after DecisionDone whose dataset copy still runs is
/// discarded. No pass deletes its staging folder while the copy reads it; once the copy ends, the record keeps
/// `dropped` and a pass deletes the folder.
#[test]
fn a_discard_while_the_dataset_copy_runs_keeps_the_staging_folder_until_the_copy_ends() {
    let keeping = json!({"keep_tuning_evidence": true, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let h = stand_in(&["movie-direct"], keeping);
    // The colliding file at the final path holds the job for review.
    let film = h.library().join(FINAL);
    fs::create_dir_all(film.parent().unwrap()).unwrap();
    fs::write(&film, b"owner's").unwrap();
    // The copy's first file waits for `released`, at most two minutes so a failing test cannot hang its stop.
    let gate = std::sync::Arc::new((std::sync::Mutex::new((false, false)), std::sync::Condvar::new()));
    let step = std::sync::Arc::clone(&gate);
    h.copy_with(move |from: &Path, to: &Path| -> std::io::Result<u64> {
        let (lock, signal) = &*step;
        let mut state = lock.lock().unwrap();
        state.0 = true; // entered
        signal.notify_all();
        let deadline = Instant::now() + Duration::from_secs(120);
        while !state.1 && Instant::now() < deadline {
            state = signal.wait_timeout(state, Duration::from_millis(50)).unwrap().0;
        }
        drop(state);
        fs::copy(from, to)
    });
    let release = |gate: &std::sync::Arc<(std::sync::Mutex<(bool, bool)>, std::sync::Condvar)>| {
        gate.0.lock().unwrap().1 = true;
        gate.1.notify_all();
    };
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "NeedsReview")["id"].as_str().unwrap().to_string();
    h.wait("the copy runs", |_| gate.0.lock().unwrap().0);
    assert_eq!(h.record(&id).tuning_copy, Some(TuningCopy::Pending));
    let staged = h.staging().join(&id);
    assert!(staged.is_dir());
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    let record = h.record(&id);
    assert_eq!((record.state, record.tuning_copy), (State::Discarded, Some(TuningCopy::Dropped)));
    // The discard's pass, and one more, end while the copy runs: neither deletes the staging folder.
    h.run_cleanup();
    h.run_cleanup();
    let deleted = format!("cleanup: {id}: deleted its staging folder");
    let kept = staged.is_dir() && !h.engine_log().contains(&deleted);
    release(&gate);
    assert!(kept, "a pass deleted the staging folder under the running copy: {}", h.engine_log());
    assert_eq!(h.wait_copy(), id);
    h.wait(&deleted, |h| h.engine_log().contains(&deleted));
    h.wait("the pass's end", |h| !h.busy());
    assert!(!staged.exists());
    assert_eq!(h.record(&id).tuning_copy, Some(TuningCopy::Dropped), "the copy's end keeps dropped");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains("tuning copy: ended after the discard, so the record keeps dropped"), "{log}");
    assert_eq!(fs::read(&film).unwrap(), b"owner's");
}

/// A job that waits in a state entered during its file phase holds the file-phase slot (design part 5.7); its discard
/// frees the slot, and the next job in the queue gets it.
#[test]
fn a_job_discarded_while_it_holds_the_file_phase_slot_frees_it() {
    let mut script: Vec<(&'static str, StepScript)> = main_line().into_iter().take(10).collect(); // A to Decided
    script.push(("CheckSpace", step(Event::ShareLost))); // A waits, holding the slot
    script.extend(main_line().into_iter().take(6)); // B's disc phase
    script.push(("Probe", StepScript::Hang)); // B, once it has the slot
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "AwaitingShare")["id"].as_str().unwrap().to_string();
    assert!(matches!(h.record(&a).state, State::AwaitingShare { .. }));
    h.insert("tok1", DISC_B);
    let b = id_of(&h, DISC_B);
    h.wait("B waits for the slot", |h| h.state_of(&b) == "Ejected");
    h.settle();
    assert_eq!(h.steps().calls().iter().filter(|call| *call == "Probe").count(), 1, "B waits while A holds the slot");
    assert_eq!(c.ok("discard", json!({"job": a})), Value::Null);
    wait_for_call(&h, "Probe", 2);
    h.wait("B has the slot", |h| h.state_of(&b) == "Inspecting");
}

// ---- The review document (phase 3 design, part 6.2; ruling T32-R5) ----

/// The made-up line of `movie-direct-two-subs`' stand-in OCR reading.
const SENTINEL: &str = "text-sentinel-3e8f";

/// The items of the document's one subtitles point, as the document's titles list them.
fn subtitle_items(doc: &Value) -> Vec<Value> {
    let points: Vec<&Value> = doc["points"].as_array().unwrap().iter().filter(|p| p["kind"] == json!("subtitles")).collect();
    assert_eq!(points.len(), 1, "one subtitles point: {doc}");
    let ids = points[0]["items"].as_array().unwrap();
    let items = doc["titles"].as_array().unwrap().iter().flat_map(|t| t["items"].as_array().unwrap().iter());
    items.filter(|item| ids.contains(&item["id"])).cloned().collect()
}

/// The evidence texts of `item` whose kind is `kind`.
fn evidence(item: &Value, kind: &str) -> Vec<String> {
    item["evidence"].as_array().unwrap().iter().filter(|e| e["kind"] == json!(kind))
        .map(|e| e["text"].as_str().unwrap().to_string()).collect()
}

#[test]
fn review_returns_the_document_of_a_held_job_with_its_subtitle_lines() {
    let (h, mut c, id, _) = held_two_subs();
    let doc = c.ok("review", json!({"job": id}));
    assert_eq!(doc["format"], json!("lazymkv review document v3"));
    assert_eq!(doc["job"], json!(id));
    let items = subtitle_items(&doc);
    assert_eq!(items.len(), 2, "{doc}");
    for item in &items {
        let lines = evidence(item, "lines");
        assert!(!lines.is_empty(), "{item}");
        assert!(lines.iter().all(|line| line.split(' ').all(|word| word == SENTINEL)), "{lines:?}");
        assert!(evidence(item, "unread").is_empty(), "{item}");
    }
    let staged = doc["titles"][0]["staged_path"].as_str().unwrap_or_else(|| panic!("a staged path: {doc}"));
    assert!(Path::new(staged).starts_with(h.staging()), "{staged}");
    assert!(staged.ends_with(".mkv"), "{staged}");
    // The colliding file at the final path, its size and day.
    let collision = doc["titles"][0]["items"].as_array().unwrap().iter().find(|i| i["kind"] == json!("collision")).cloned();
    let file = evidence(&collision.expect("a collision item"), "file");
    assert_eq!(file.len(), 1, "{doc}");
    assert!(file[0].starts_with("7 bytes, "), "{file:?}");
    assert_eq!(c.err("review", json!({"job": "nope-1"})), "no job nope-1");
}

/// A file still at the final path keeps the ordinary collision item (phase 3 design, part 6.7; ruling T32-E10): only a
/// path the engine found nothing at loses it.
#[test]
fn review_of_a_collision_with_the_file_still_there_keeps_the_item() {
    let (_h, mut c, id, target) = held_two_subs();
    assert!(target.is_file());
    let doc = c.ok("review", json!({"job": id}));
    let points: Vec<&Value> = doc["points"].as_array().unwrap().iter().filter(|p| p["kind"] == json!("collision")).collect();
    assert_eq!(points.len(), 1, "{doc}");
    let key = points[0]["title_key"].as_str().unwrap();
    assert_eq!((&points[0]["answerable"], &points[0]["items"]), (&json!(true), &json!([format!("{key} collision")])), "{doc}");
    assert!(!points[0]["sentence"].as_str().unwrap().contains("Nothing is at"), "{doc}");
    let item = doc["titles"][0]["items"].as_array().unwrap().iter().find(|i| i["kind"] == json!("collision")).cloned();
    let item = item.expect("a collision item");
    assert_eq!(item["answers"], json!(["keep_both", "replace"]), "{doc}");
    assert_eq!(evidence(&item, "file").len(), 1, "{doc}");
}

#[test]
fn review_of_a_job_whose_staging_share_is_down_still_answers() {
    let (h, mut c, id, _) = held_two_subs();
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    let doc = c.ok("review", json!({"job": id}));
    assert_eq!(doc["titles"][0]["staged_path"], Value::Null, "{doc}");
    let items = subtitle_items(&doc);
    assert_eq!(items.len(), 2, "{doc}");
    for item in &items {
        assert!(evidence(item, "lines").is_empty(), "{item}");
        assert_eq!(evidence(item, "unread"), vec!["the staging share did not answer: cable out".to_string()], "{item}");
    }
}

/// A held job whose `scan.txt` is gone is refused with the scan's read error, naming the file, not with what an empty
/// scan would say.
#[test]
fn review_of_a_held_job_whose_scan_is_gone_names_the_scan() {
    let (h, mut c, id, _) = held_two_subs();
    let scan = h.job_dir(&id).join("scan.txt");
    std::fs::remove_file(&scan).unwrap();
    let error = c.err("review", json!({"job": id}));
    assert!(error.starts_with(&format!("{}: ", scan.display())), "{error}");
    assert!(!error.contains("the scan lists no title"), "{error}");
}

#[test]
fn review_of_a_job_with_nothing_to_review_is_an_error_naming_its_state() {
    let h = scripted(vec![]);
    let id = seed(&h, 7, State::Discarded);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.err("review", json!({"job": id})), format!("job {id} is Discarded: there is nothing to review"));
}

/// The owner thread never reads a share (design part 4.4): while the staging share stalls inside a review's worker,
/// the engine answers other requests, and a stop does not wait for the worker.
#[test]
fn a_review_whose_staging_share_stalls_neither_blocks_the_engine_nor_its_stop() {
    let (h, mut c, id, _) = held_two_subs();
    let staging = h.staging().to_str().unwrap().to_string();
    let gate = h.shares().stall(&staging);
    c.send("review", json!({"job": id}));
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the review never reached the staging share");
    assert!(c.ok("history", json!({})).is_array(), "the engine answers while the review waits");
    // The stall is released after 15 s; a stop that waited for the worker would take that long.
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(15));
        gate.release();
    });
    let start = Instant::now();
    h.restart();
    let took = start.elapsed();
    release.join().unwrap();
    assert!(took < Duration::from_secs(10), "the stop waited {took:?} for the stalled review");
}

#[test]
fn no_subtitle_line_reaches_a_log_or_a_push() {
    let (h, mut c, id, _) = held_two_subs();
    let mut other = Client::open(&h);
    let mut pushed = vec![other.line().unwrap()];
    let doc = c.ok("review", json!({"job": id, "all": true}));
    assert!(doc.to_string().contains(SENTINEL), "the document holds the lines: {doc}");
    // Every line the second client is sent until a quiet second has passed.
    while let Ok(line) = other.lines.recv_timeout(Duration::from_secs(1)) {
        pushed.push(line);
    }
    let pushes: Vec<String> = c.pushes.iter().map(|e| serde_json::to_string(&e.payload).unwrap()).collect();
    let job_log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(!job_log.contains(SENTINEL), "job.log holds a subtitle line");
    assert!(!h.engine_log().contains(SENTINEL), "engine.log holds a subtitle line");
    for line in pushed.iter().chain(&pushes) {
        assert!(!line.contains(SENTINEL), "a push holds a subtitle line: {line}");
    }
}

#[test]
fn ui_quit_is_refused_to_a_client_that_is_not_the_app() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.err("ui_quit", Value::Null), "ui_quit is for the desktop app, after its hello");
}

// ---- Self-test (design parts 3.7, 9.4) ----

fn check<'a>(selftest: &'a Value, name: &str) -> &'a Value {
    selftest["checks"].as_array().unwrap().iter().find(|c| c["name"] == json!(name)).unwrap()
}

#[test]
fn the_engine_runs_the_makemkv_check_at_start_into_the_snapshot() {
    let h = stand_in(&["movie-direct", "movie-direct-licence-update"], settings());
    let mut c = Client::open(&h);
    let snapshot = c.snapshot();
    let makemkv = check(&snapshot["selftest"], "makemkvcon");
    assert_eq!(makemkv["ok"], json!(true));
    assert_eq!(makemkv["version"], json!("2.0.0"));
    assert_eq!(makemkv["found"], json!("settings"));
    assert_eq!(makemkv["busy"], json!(false));
    let names: Vec<&str> = snapshot["selftest"]["checks"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["makemkvcon", "makemkv_key", "drive", "ffprobe", "ffmpeg", "java", "staging_root", "tuning_root",
                       "movies_root", "tv_root", "tmdb_token", "ha_webhook_url", "webhook_url", "menu_runtime",
                       "menu_launcher", "menu_access", "menu_java", "start_at_sign_in"]);
    assert!(h.http().connects().is_empty(), "a start opens no connection (S80)");
}

/// Design part 8.6, Ruling T4-R14: the self-test connects to the webhook's host and port, posts nothing, and an
/// unset `webhook_url` passes.
#[test]
fn a_selftest_checks_each_webhook_by_host_and_port_and_posts_nothing() {
    let h = stand_in(&["movie-direct"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    let url = "http://ha.local:8123/api/webhook/hook-sentinel-7f3a";
    c.ok("secret_set", json!({"name": "ha_webhook_url", "value": url}));
    h.http().connect_answer("ha.local", 8123, Ok(()));
    let result = c.ok("run_selftest", Value::Null);
    let ha = check(&result, "ha_webhook_url");
    assert_eq!((&ha["ok"], &ha["detail"], &ha["path"]), (&json!(true), &json!("ha.local:8123 accepted a connection"), &Value::Null));
    let generic = check(&result, "webhook_url");
    assert_eq!((&generic["ok"], &generic["detail"]), (&json!(true), &json!("not set; its notifications are skipped")));
    assert_eq!(h.http().connects(), [("ha.local".to_string(), 8123)]);
    assert!(h.http().posts().is_empty());
    assert!(!result.to_string().contains("hook-sentinel-7f3a"));
    let mut d = Client::open(&h);
    assert!(!d.line().unwrap().contains("hook-sentinel-7f3a"));
    assert!(!h.engine_log().contains("hook-sentinel-7f3a"));
}

#[test]
fn run_selftest_pushes_results_then_delivers_tool_found() {
    let h = stand_in(&["movie-direct"], settings());
    let stored: Value = serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    let tool = std::path::PathBuf::from(stored["tool_paths"]["makemkvcon"].as_str().unwrap());
    let aside = tool.with_extension("aside");
    let mut c = Client::open(&h);
    c.snapshot();
    fs::rename(&tool, &aside).unwrap();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingTool")["id"].as_str().unwrap().to_string();
    fs::rename(&aside, &tool).unwrap();
    let result = c.ok("run_selftest", Value::Null);
    let pushed = c.pushes.iter().find(|e| e.kind == "selftest_result").expect("selftest_result before the reply");
    assert_eq!(pushed.payload, result);
    c.until_state(Some(&id), "Fingerprinted");
}

#[test]
fn another_discs_listing_with_a_changed_version_returns_a_job_from_awaiting_makemkv_when_the_token_is_free() {
    let h = stand_in(&["movie-direct", "movie-direct-licence-update"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    h.insert("tok1", DISC_B);
    h.deliver();
    let mut b_ejected = false;
    loop {
        let e = c.push();
        if e.kind != "job_update" { continue; }
        if e.payload["id"] != json!(a) && e.payload["state"]["state"] == json!("Ejected") { b_ejected = true; }
        if e.payload["id"] == json!(a) && e.payload["state"]["state"] != json!("AwaitingMakeMkv") {
            assert!(b_ejected, "the job left AwaitingMakeMkv while the other disc held the token");
            break;
        }
    }
    assert!(h.transitions(&a).iter().any(|t| t.event == Some(Event::MakeMkvChanged)));
}

/// Review round 1 (V2): a disc moved to the other drive while its job waits is listed, scanned, ripped and ejected in
/// that drive once the job returns, because the drive listing and the Eject read the record's drive, which now follows
/// the disc.
#[test]
fn a_waiting_jobs_disc_moved_to_the_other_drive_is_scanned_ripped_and_ejected_there() {
    let h = stand_in(&["movie-direct", "movie-direct-licence-update"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    h.remove("tok0");
    h.deliver();
    h.wait("tok0 emptied", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
    h.insert("tok1", DISC_A);
    h.deliver();
    h.wait("tok1 noted", |h| h.drives_json()["drives"]["tok1"]["handled"] == json!(true));
    c.ok("run_selftest", Value::Null); // its listing is the third, which prints the new version
    c.until_state(Some(&a), "Ejected");
    let log = fs::read_to_string(h.job_dir(&a).join("job.log")).unwrap();
    assert!(log.contains("drive listing 2: tok1 is index 1"), "{log}");
    let calls: Value = serde_json::from_slice(&fs::read(h.tools().join("makemkvcon64.calls.json")).unwrap()).unwrap();
    assert_eq!(calls["5"], json!(1), "info disc:1 ran once: {calls}");
    assert_eq!(h.ejector().calls(), vec!["tok1".to_string()]);
    assert_eq!(h.record(&a).drive, "tok1");
}

#[test]
fn a_selftest_while_makemkvcon_runs_reports_the_last_check_marked_busy() {
    let h = stand_in(&["movie-direct", "movie-direct-hang"], settings());
    let mut c = Client::open(&h);
    let at_start = check(&c.snapshot()["selftest"], "makemkvcon").clone();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "Ripping")["id"].as_str().unwrap().to_string();
    let result = c.ok("run_selftest", Value::Null);
    let busy = check(&result, "makemkvcon");
    assert_eq!(busy["busy"], json!(true));
    assert_eq!((busy["ok"].clone(), busy["version"].clone()), (at_start["ok"].clone(), at_start["version"].clone()));
    // EP-R17: the engine's own run says nothing against MakeMKV.
    assert_eq!((&busy["ok"], &busy["code"]), (&json!(true), &json!("ok")));
    c.ok("cancel", json!({"job": id}));
}

#[test]
fn each_tool_check_reports_the_version_its_stand_in_prints() {
    let h = stand_in(&["movie-direct"], settings());
    h.host().set_optical_drives(&["tok0"]);
    let mut c = Client::open(&h);
    let at_start = c.snapshot();
    assert_eq!(check(&at_start["selftest"], "ffprobe")["detail"], json!("not checked since the engine started"));
    let result = c.ok("run_selftest", Value::Null);
    for (tool, version) in [("ffprobe", "7.1"), ("ffmpeg", "7.1"), ("java", "21.0.2")] {
        let found = check(&result, tool);
        assert_eq!((&found["ok"], &found["version"], &found["found"]), (&json!(true), &json!(version), &json!("settings")), "{tool}");
        assert!(found["path"].as_str().unwrap().contains(tool), "{tool}");
        for suffix in ["", ".stderr", ".timing.jsonl", ".exit.json"] {
            assert!(h.data().join(format!("selftest/{tool}-version.txt{suffix}")).is_file(), "{tool}{suffix}");
        }
    }
    // EP-R14: over the pipe each row has a word of its own, and one that did not run yet says that.
    let words = |selftest: &Value| -> Vec<String> {
        selftest["checks"].as_array().unwrap().iter().map(|row| row["code"].as_str().unwrap().to_string()).collect()
    };
    // MakeMKV is asked at the start, and the listing says how it is with its key.
    assert_eq!(words(&at_start["selftest"])[..2], ["ok", "no_key"]);
    assert_eq!(words(&at_start["selftest"])[2..], vec!["not_checked"; 16]);
    assert_eq!(words(&result)[..6], ["ok", "no_key", "ok", "ok", "ok", "ok"]);
    assert!(words(&result).iter().all(|word| word != "other" && word != "not_checked"), "{:?}", words(&result));
    let minimum = lazymkv_core::settings::Settings::default().makemkv_min_version;
    assert_eq!(check(&result, "makemkvcon")["minimum"], json!(minimum));
    assert!(check(&result, "staging_root")["free_bytes"].is_u64(), "{result}");
}

/// EP-R18: the drives as Windows lists them, held against the stand-in's own drive listing, which names tok0, and the
/// engine's task in Task Scheduler.
#[test]
fn a_selftest_looks_for_the_drive_and_for_the_start_at_sign_in() {
    let h = stand_in(&["movie-direct"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    let mut seen = |drives: &[&str], task: Result<TaskState, String>| {
        h.host().set_optical_drives(drives);
        h.autostart().set_state(task);
        let result = c.ok("run_selftest", Value::Null);
        let (drive, start) = (check(&result, "drive"), check(&result, "start_at_sign_in"));
        assert_eq!((&drive["ok"], &start["ok"]), (&json!(drive["code"] == "ok"), &json!(start["code"] == "ok")));
        (drive["code"].clone(), drive["found"].clone(), start["code"].clone(), start["detail"].clone())
    };
    let (drive, found, start, _) = seen(&["tok0", "tok1"], Ok(TaskState::Ready));
    assert_eq!((drive, found, start), (json!("ok"), json!("tok0"), json!("ok")));
    let (drive, found, start, _) = seen(&["tok1"], Ok(TaskState::Off));
    assert_eq!((drive, found, start), (json!("drive_unseen"), json!("tok1"), json!("task_off")));
    let (drive, found, start, _) = seen(&[], Ok(TaskState::Missing));
    assert_eq!((drive, found, start), (json!("no_drive"), Value::Null, json!("no_task")));
    let (_, _, start, detail) = seen(&[], Err("no answer".to_string()));
    assert_eq!((start, detail), (json!("failed"), json!("no answer")));
}

/// S80 as amended by call 9 of pull request 6's notes (decision E1, Ruling T6-R5): ffmpeg 6.1.1 fails its check, and
/// a git build of ffprobe, which has no release number, passes with a note.
#[test]
fn a_tool_below_its_minimum_fails_its_check_and_an_unreadable_version_passes_with_a_note() {
    let h = stand_in(&["movie-direct", "movie-direct-old-tools"], settings());
    let version = "ffprobe version N-121000-g0a1b2c3d4e Copyright (c) the FFmpeg developers\n";
    fs::write(h.tools().join("ffprobe-version.txt"), version).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    let result = c.ok("run_selftest", Value::Null);
    let seen = |tool: &str| {
        let f = check(&result, tool);
        (f["ok"].clone(), f["detail"].clone(), f["version"].clone())
    };
    assert_eq!(seen("ffprobe"), (json!(true),
        json!("ffprobe N-121000-g0a1b2c3d4e; the version could not be judged against the minimum 7.0"),
        json!("N-121000-g0a1b2c3d4e")));
    assert_eq!(seen("ffmpeg"), (json!(false),
        json!("ffmpeg is version 6.1.1-3ubuntu5, below the minimum 7.0"), json!("6.1.1-3ubuntu5")));
}

/// The review of pull request #21 (X3): a found tool whose version run did not complete fails its check with no
/// version, its path and place kept. ffprobe prints its version line and then hangs, so the header limit, 10 s here,
/// kills it and the line it printed is not reported; java's path names a file that is not a program,
/// so it cannot start. This test takes more than 10 s.
#[test]
fn a_tool_whose_version_run_did_not_complete_fails_its_check() {
    let h = stand_in(&[DISC_A], settings());
    end_hangs_after_10_s(&h);
    fs::write(h.tools().join("ffprobe.json"),
        r#"{"responses":[{"args_contain":["-version"],"stdout":"ffprobe-version.txt","hang_after_line":1}]}"#)
        .unwrap();
    let java = h.tools().join(format!("not-a-program{}", std::env::consts::EXE_SUFFIX));
    fs::write(&java, "not a program\n").unwrap();
    let java = java.display().to_string();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("settings_set", json!({"tool_paths": {"java": java}}));
    let started = Instant::now();
    let result = c.ok("run_selftest", Value::Null);
    assert!(started.elapsed() >= Duration::from_secs(10), "{:?}", started.elapsed());
    let ffprobe = check(&result, "ffprobe");
    assert_eq!((&ffprobe["ok"], &ffprobe["detail"], &ffprobe["version"], &ffprobe["found"]), (&json!(false),
        &json!("ffprobe did not finish its version run within the header limit and was killed"), &Value::Null,
        &json!("settings")));
    let java_check = check(&result, "java");
    assert_eq!((&java_check["ok"], &java_check["version"], &java_check["path"], &java_check["found"]),
               (&json!(false), &Value::Null, &json!(java), &json!("settings")));
    let detail = java_check["detail"].as_str().unwrap();
    assert!(detail.starts_with("java could not run: ") && detail.ends_with("; no scan yet"), "{detail}");
}

/// T35-R20: a tool below its minimum holds a job as a missing one does. With the same two scenarios, ffprobe 6.1 holds
/// the job before its scan in AwaitingTool, returning to Fingerprinted, with sentence 16 as its message.
#[test]
fn a_job_is_held_for_a_tool_below_its_minimum() {
    let h = stand_in(&["movie-direct", "movie-direct-old-tools"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    let result = c.ok("run_selftest", Value::Null);
    let ok = ["ffprobe", "ffmpeg"].map(|tool| check(&result, tool)["ok"].clone());
    assert_eq!(ok, [json!(false), json!(false)]);
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingTool")["id"].as_str().unwrap().to_string();
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    assert_eq!(record.message.as_deref(), Some("ffprobe is version 6.1, below the minimum 7.0"));
    assert!(!h.job_dir(&id).join("scan.txt").exists(), "a scan ran");
    let scans = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "--messages=-stdout"));
    assert_eq!(scans.count(), 0, "a scan ran");
}

#[test]
fn the_selftest_java_check_reports_the_last_scans_java_use() {
    let h = stand_in(&["movie-direct", "movie-direct-java"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    let before = c.ok("run_selftest", Value::Null);
    assert!(check(&before, "java")["detail"].as_str().unwrap().contains("no scan yet"));
    h.insert("tok0", DISC_A);
    h.deliver();
    // Filed: no stand-in of the job runs beside the self-test's version calls (the stand-ins' counter files).
    c.until_state(None, "Filed");
    let after = c.ok("run_selftest", Value::Null);
    assert!(check(&after, "java")["detail"].as_str().unwrap().contains("java in use at the last scan: true"));
}

/// Ruling R26.c1 (design part 3.7): the MakeMKV check holds the disc-phase token while its listing runs, so a disc
/// that arrives then waits in the token's queue, and its job's RunScan lists the drives only after the check's
/// listing ended. ffprobe stays set because RunScan needs it (spec 10.2; review round 1, V8; FM-11), so the self-test's
/// one stand-in beside the job's is `ffprobe -version`; the other tools are unset.
#[test]
fn a_makemkv_check_holds_the_disc_phase_token_until_its_listing_ends() {
    let unset = json!({"ffmpeg": null, "java": null});
    let h = stand_in(&["movie-direct"], json!({"keep_tuning_evidence": false, "drive_settle_s": 0,
                                              "drive_ready_timeout_s": 1, "tool_paths": unset}));
    let mut c = Client::open(&h);
    c.snapshot();
    let (entered, in_listing) = channel::<()>();
    let (release, gate) = channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    h.on_spawn(&["info", "disc:9999"], move || {
        let _ = entered.send(());
        let _ = gate.lock().unwrap().recv_timeout(WAIT * ci_factor());
    });
    c.raw(&json!({"v": 1, "type": "run_selftest", "id": 99, "payload": null}).to_string());
    in_listing.recv_timeout(WAIT * ci_factor()).expect("the self-test's listing starts");
    h.insert("tok0", DISC_A);
    h.deliver();
    h.wait("the arrival to be walked", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_string());
    h.settle();
    assert!(h.job_ids().is_empty(), "a job started while the check's listing ran: {:?}", h.job_ids());
    assert_eq!(h.drives_json()["drives"]["tok0"]["handled"], json!(false));
    release.send(()).unwrap();
    let selftest = loop {
        match read_reply(c.line().expect("a line").trim_end()).unwrap() {
            Reply::Ok { id: Some(99), result } => break result,
            Reply::Push(envelope) => c.pushes.push_back(envelope),
            other => panic!("unexpected {other:?}"),
        }
    };
    assert_eq!((&check(&selftest, "makemkvcon")["ok"], &check(&selftest, "makemkvcon")["busy"]), (&json!(true), &json!(false)));
    let id = c.until_state(None, "Scanned")["id"].as_str().unwrap().to_string();
    assert!(h.job_dir(&id).join("drive-list.txt").is_file());
}

/// The running check's CancelToken is raised at stop (design part 5.3): a listing that hangs ends with it.
#[test]
fn stop_cancels_a_makemkv_check_whose_listing_hangs() {
    let h = stand_in(&["movie-direct", "movie-direct-listing-hang"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    let out = h.data().join("selftest").join("drive-list.txt");
    let at_start = fs::read(&out).unwrap();
    c.raw(&json!({"v": 1, "type": "run_selftest", "id": 99, "payload": null}).to_string());
    h.wait("the self-test's listing to hang", |_| fs::read(&out).is_ok_and(|now| !now.is_empty() && now != at_start));
    let (stopped, done) = channel();
    let started = Instant::now();
    std::thread::spawn(move || {
        drop(h);
        let _ = stopped.send(());
    });
    assert!(done.recv_timeout(WAIT).is_ok(), "stop waited for the hanging listing");
    assert!(started.elapsed() < Duration::from_secs(10));
}

// ---- Bounded MakeMKV checks (Ruling W20; engine.md:581 (c), :586, :594) ----

/// A MakeMKV version line newer than the scenario's 2.0.0, so a listing that was observed would change
/// `makemkv-check.json`.
const NEWER_VERSION: &str =
    "MSG:1005,0,1,\"MakeMKV v2.0.1 win(x64-release) started\",\"%1 started\",\"MakeMKV v2.0.1 win(x64-release)\"\n";

/// The check at start lists normally, the self-test's listing hangs after its first line (no `MSG:5010`), and the
/// job's listing, scan and rip are movie-direct's. The stand-in's counter already holds the check at start's run.
const SELF_TEST_LISTING_HANGS: &str = r#"{"responses":[
 {"args_contain":["info","disc:9999"],"stdout":"drive-list.txt"},
 {"args_contain":["info","disc:9999"],"stdout":"drive-list.txt","hang_after_line":1},
 {"args_contain":["info","disc:9999"],"stdout":"drive-list.txt"},
 {"args_contain":["info","disc:0"],"stdout":"scan.txt","timing":"scan.txt.timing.jsonl"},
 {"args_contain":["mkv","disc:0","t00-00800"],"stdout":"rip.txt","creates":[{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"placeholder.mkv"}]}]}"#;

/// The check at start lists normally; the self-test's listing prints all four lines, its `MSG:5010` among them, and
/// then does not exit.
const SELF_TEST_LISTING_DOES_NOT_EXIT: &str = r#"{"responses":[
 {"args_contain":["info","disc:9999"],"stdout":"drive-list.txt"},
 {"args_contain":["info","disc:9999"],"stdout":"drive-list.txt","hang_after_line":100}]}"#;

/// Ruling W20 (engine.md:581 (c)): the MakeMKV check at engine start passes `limits.header`, 10 s here, so a
/// `makemkvcon` that hangs at service start ends there and the engine then serves its clients. A listing the limit
/// killed is partial, so its version is neither reported nor observed. This test takes more than 10 s.
#[test]
fn a_hanging_start_check_ends_at_the_header_limit_and_the_engine_serves() {
    let h = stand_in(&[DISC_A], settings());
    end_hangs_after_10_s(&h);
    let recorded = |h: &Harness| -> Value {
        serde_json::from_slice(&fs::read(h.data().join("selftest/makemkv-check.json")).unwrap()).unwrap()
    };
    assert_eq!(recorded(&h), json!({"version": "2.0.0", "licence": null}));
    fs::write(h.tools().join("drive-list-newer.txt"), NEWER_VERSION).unwrap();
    fs::write(h.tools().join("makemkvcon64.json"),
        r#"{"responses":[{"args_contain":["info","disc:9999"],"stdout":"drive-list-newer.txt","hang_after_line":1}]}"#)
        .unwrap();
    let started = Instant::now();
    h.restart();
    let took = started.elapsed();
    assert!(took >= Duration::from_secs(10), "the check at start ended before the header limit: {took:?}");
    assert!(took < Duration::from_secs(10) + WAIT * ci_factor(), "{took:?}");
    let mut c = Client::open(&h);
    let makemkv = check(&c.snapshot()["selftest"], "makemkvcon").clone();
    assert_eq!((&makemkv["ok"], &makemkv["busy"], &makemkv["version"]), (&json!(false), &json!(false), &Value::Null));
    assert_eq!((&makemkv["code"], &makemkv["detail"]), (&json!("not_run"), &json!(LISTING_PAST_LIMIT)));
    assert_eq!(LISTING_PAST_LIMIT, "makemkvcon did not finish the drive listing within the header limit and was killed");
    assert_eq!(recorded(&h), json!({"version": "2.0.0", "licence": null}), "a listing the limit killed is not observed");
    assert!(c.ok("history", json!({})).as_array().unwrap().is_empty());
}

/// Ruling W20 (engine.md:586): the self-test's listing holds the disc-phase token (R26.c1) only until the header limit,
/// so a disc that arrived while it hung gets the token once the limit kills it. The tools beside the job's are unset
/// as in `a_makemkv_check_holds_the_disc_phase_token_until_its_listing_ends`. This test takes more than 10 s.
#[test]
fn a_hanging_self_test_listing_frees_the_disc_phase_token_at_the_limit() {
    let unset = json!({"ffmpeg": null, "java": null});
    let h = stand_in(&[DISC_A], json!({"keep_tuning_evidence": false, "drive_settle_s": 0,
                                       "drive_ready_timeout_s": 1, "tool_paths": unset}));
    end_hangs_after_10_s(&h);
    fs::write(h.tools().join("makemkvcon64.json"), SELF_TEST_LISTING_HANGS).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    let out = h.data().join("selftest").join("drive-list.txt");
    let at_start = fs::read(&out).unwrap();
    let started = Instant::now();
    c.raw(&json!({"v": 1, "type": "run_selftest", "id": 99, "payload": null}).to_string());
    h.wait("the self-test's listing to hang", |_| fs::read(&out).is_ok_and(|now| !now.is_empty() && now != at_start));
    h.insert("tok0", DISC_A);
    h.deliver();
    h.wait("the arrival to be walked", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_string());
    h.settle();
    assert!(h.job_ids().is_empty(), "a job started while the check's listing hung: {:?}", h.job_ids());
    let selftest = loop {
        match read_reply(c.line().expect("a line").trim_end()).unwrap() {
            Reply::Ok { id: Some(99), result } => break result,
            Reply::Push(envelope) => c.pushes.push_back(envelope),
            other => panic!("unexpected {other:?}"),
        }
    };
    assert!(started.elapsed() >= Duration::from_secs(10), "{:?}", started.elapsed());
    let makemkv = check(&selftest, "makemkvcon");
    assert_eq!((&makemkv["ok"], &makemkv["busy"], &makemkv["code"], &makemkv["detail"]),
               (&json!(false), &json!(false), &json!("not_run"), &json!(LISTING_PAST_LIMIT)));
    let id = c.until_state(None, "Scanned")["id"].as_str().unwrap().to_string();
    assert!(h.job_dir(&id).join("drive-list.txt").is_file());
}

/// M2's half that pull request 2 left optional (engine.md:594; Ruling W20): a check's listing that printed its final
/// `MSG:5010` and then did not exit is killed by the exit wait, 10 s here, and the check is not ok and says so.
/// Its listing was whole, so its version is reported. This test takes more than 10 s.
#[test]
fn a_check_killed_by_the_exit_wait_is_not_ok() {
    let h = stand_in(&[DISC_A], settings());
    end_hangs_after_10_s(&h);
    fs::write(h.tools().join("makemkvcon64.json"), SELF_TEST_LISTING_DOES_NOT_EXIT).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    let started = Instant::now();
    let result = c.ok("run_selftest", Value::Null);
    assert!(started.elapsed() >= Duration::from_secs(10), "{:?}", started.elapsed());
    let makemkv = check(&result, "makemkvcon");
    assert_eq!((&makemkv["ok"], &makemkv["busy"], &makemkv["code"], &makemkv["detail"]),
               (&json!(false), &json!(false), &json!("not_run"), &json!(EXIT_WAIT_PASSED)));
    assert_eq!(makemkv["version"], json!("2.0.0"));
}

#[test]
fn a_restart_with_a_changed_makemkv_version_returns_awaiting_makemkv_jobs() {
    let h = stand_in(&["movie-direct", "movie-direct-licence-update"], settings());
    let recorded = |h: &Harness| -> Value {
        serde_json::from_slice(&fs::read(h.data().join("selftest/makemkv-check.json")).unwrap()).unwrap()
    };
    h.insert("tok0", DISC_A);
    h.run_until("AwaitingMakeMkv");
    let id = h.job_ids().pop().unwrap();
    assert_eq!(recorded(&h), json!({"version": "2.0.0", "licence": null}));
    h.restart();
    h.wait("MakeMkvChanged", |h| h.transitions(&id).iter().any(|t| t.event == Some(Event::MakeMkvChanged)));
    let events: Vec<Event> = h.transitions(&id).into_iter().filter_map(|t| t.event).collect();
    let at = events.iter().position(|e| *e == Event::MakeMkvChanged).unwrap();
    assert!(matches!(events[at - 1], Event::EngineRestart { .. }), "{events:?}");
    assert_eq!(recorded(&h), json!({"version": "2.0.1", "licence": null}));
}

#[test]
fn a_selftest_probes_each_library_root_inside_lazymkv_partial() {
    let h = stand_in(&["movie-direct"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    let result = c.ok("run_selftest", Value::Null);
    for name in ["staging_root", "tuning_root", "movies_root"] { assert_eq!(check(&result, name)["ok"], json!(true), "{name}"); }
    assert!(h.library().join(".lazymkv-partial").is_dir());
    let left: Vec<_> = fs::read_dir(h.library()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, vec![std::ffi::OsString::from(".lazymkv-partial")]);
}

/// KP3-E10: an installation without a tuning_root needs none while no tuning evidence is kept.
#[test]
fn a_selftest_without_tuning_evidence_needs_no_tuning_root() {
    for (evidence, ok, detail) in [
        (false, true, "not set, and not needed: no tuning evidence is kept"),
        (true, false, "tuning_root is unset"),
    ] {
        let mut settings = settings();
        settings["keep_tuning_evidence"] = json!(evidence);
        settings["tuning_root"] = Value::Null;
        let h = stand_in(&["movie-direct"], settings);
        let mut c = Client::open(&h);
        c.snapshot();
        let result = c.ok("run_selftest", Value::Null);
        let found = check(&result, "tuning_root");
        assert_eq!((&found["ok"], &found["detail"]), (&json!(ok), &json!(detail)), "{found}");
    }
}

/// T42-R16: a set `tv_root` is probed inside its `.lazymkv-partial`, and nothing else is left in the Shows folder.
#[test]
fn a_selftest_probes_the_shows_folder_when_it_is_set() {
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    let result = c.ok("run_selftest", Value::Null);
    let found = check(&result, "tv_root");
    assert_eq!(found["ok"], json!(true), "{found}");
    assert_eq!(found["path"], json!(h.shows().to_str().unwrap()));
    assert!(h.shows().join(".lazymkv-partial").is_dir());
    let left: Vec<_> = fs::read_dir(h.shows()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, vec![std::ffi::OsString::from(".lazymkv-partial")]);
}

#[test]
fn the_token_check_runs_over_the_engines_transport() {
    let h = stand_in(&["movie-direct"], settings());
    h.http().answer(&lazymkv_clients::authentication_url(), 200, b"{\"success\":true}");
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("secret_set", json!({"name": "tmdb_token", "value": "test-token"}));
    let result = c.ok("run_selftest", Value::Null);
    assert_eq!(check(&result, "tmdb_token")["ok"], json!(true));
    assert!(h.http().requests().iter().any(|(url, _)| url == "https://api.themoviedb.org/3/authentication"));
}

// ---- The engine's notifier (spec 12; design part 8.6; Ruling T4-R13) ----

const HA_URL: &str = "http://ha.local:8123/api/webhook/hook-sentinel-7f3a";

/// Spec 12 and design part 8.6: a notification no channel accepts is logged in engine.log with its event, its job and
/// the failed channel's name, never its URL, and never blocks the job.
#[test]
fn an_undelivered_notification_is_logged_with_its_channel() {
    let h = stand_in(&[DISC_A], settings());
    h.use_webhook_sink();
    h.secrets().set("ha_webhook_url", HA_URL).unwrap();
    h.http().answer(HA_URL, 500, b"");
    h.restart();
    h.scan_waits_for_lookups(false);
    h.insert("tok0", DISC_A);
    let id = id_of(&h, DISC_A);
    let line = format!("notification disc_done for {id} was not delivered: ha_webhook_url: HTTP 500 after 3 attempts");
    h.wait("the undelivered disc_done", |h| h.engine_log().contains(&line));
    assert!(!h.engine_log().contains("hook-sentinel-7f3a"));
    assert!(h.notifications().is_empty(), "{:?}", h.notifications());
}

/// Ruling T4-R16: with the offline transport every lookup is unreachable, so a disc goes through its disc phase and
/// then waits in AwaitingLookup with its hourly timer, its waiting message naming the transport's reason; the
/// recorded transport is never asked, and with no webhook set nothing is logged undelivered.
#[test]
fn with_the_offline_transport_a_disc_waits_for_its_lookups() {
    let h = stand_in(&[DISC_A], settings());
    h.use_offline_services();
    h.restart();
    h.scan_waits_for_lookups(false);
    h.insert("tok0", DISC_A);
    let id = id_of(&h, DISC_A);
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingLookup { return_to: Box::new(State::Ejected { after_copy: false }) });
    assert!(record.message.unwrap_or_default().contains(&format!("dischash: {OFFLINE}")));
    assert_eq!(h.timers().pending(), vec![60]);
    assert!(h.http().requests().is_empty(), "{:?}", h.http().requests());
    assert!(!h.engine_log().contains("was not delivered"), "no webhook is set: {}", h.engine_log());
}

/// Spec 12 and Ruling T4-R13: a restart loses a notification still being delivered, so a stop waits for the notifier
/// at most `NOTIFY_DRAIN_S` while a webhook hangs.
#[test]
fn stop_returns_within_the_drain_bound_while_a_webhook_hangs() {
    let h = stand_in(&[DISC_A], settings());
    h.use_webhook_sink();
    h.secrets().set("ha_webhook_url", HA_URL).unwrap();
    let gate = h.http().gate(HA_URL);
    h.restart();
    h.scan_waits_for_lookups(false);
    h.insert("tok0", DISC_A);
    h.wait("a held POST", |h| !h.http().posts().is_empty());
    let started = Instant::now();
    h.restart();
    let took = started.elapsed();
    gate.open();
    // The span holds the old engine's stop and the new engine's start; unscaled, it proves the stop gives up in time.
    assert!(took < Duration::from_secs(NOTIFY_DRAIN_S + 10), "{took:?}");
}

// ---- test_message ----

const HOOK_URL: &str = "http://hooks.local/api/webhook/hook-sentinel-1c4b";

/// `test_message` (PU-3) sends one message of event `test`, of no job, to each set channel, and answers what each did:
/// delivered, not set, or failed with a reason. No part of a URL is in the reply or in engine.log.
#[test]
fn test_message_sends_one_message_and_says_what_each_channel_did() {
    let h = stand_in(&[DISC_A], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    let not_set = |name: &str| json!({"name": name, "result": "not_set"});
    assert_eq!(c.ok("test_message", Value::Null),
        json!({"channels": [not_set("ha_webhook_url"), not_set("webhook_url")]}));
    assert!(h.http().posts().is_empty());

    h.secrets().set("ha_webhook_url", HA_URL).unwrap();
    h.http().answer(HA_URL, 200, b"");
    let delivered = json!({"name": "ha_webhook_url", "result": "delivered"});
    assert_eq!(c.ok("test_message", Value::Null), json!({"channels": [delivered, not_set("webhook_url")]}));
    let posts = h.http().posts();
    assert_eq!(posts.iter().map(|(url, _, _)| url.as_str()).collect::<Vec<_>>(), [HA_URL]);
    let mut body: Value = serde_json::from_slice(&posts[0].2).unwrap();
    assert!(body.as_object_mut().unwrap().remove("time").is_some_and(|time| time.is_u64()));
    let told = "This is a test message from lazymkv. If you can read it, messages reach you here.";
    assert_eq!(body, json!({"event": "test", "job_id": null, "fingerprint": null, "title": null, "drive": null,
        "message": told, "plain": {"about": "lazymkv", "said": told}}));
    assert!(!h.engine_log().contains("was not delivered"), "{}", h.engine_log());

    h.secrets().set("webhook_url", HOOK_URL).unwrap();
    h.http().answer(HOOK_URL, 404, b"");
    let reply = c.ok("test_message", Value::Null);
    assert_eq!(reply, json!({"channels": [delivered,
        {"name": "webhook_url", "result": "failed", "reason": "webhook_url: HTTP 404 after 3 attempts"}]}));
    h.wait("the refusal's line", |h| h.engine_log().contains(
        "notification test for no job was not delivered: webhook_url: HTTP 404 after 3 attempts"));
    for needle in ["hook-sentinel", "/api/webhook", "hooks.local", "ha.local"] {
        assert!(!reply.to_string().contains(needle), "{reply}");
        assert!(!h.engine_log().contains(needle), "{}", h.engine_log());
    }
}

/// The message is sent on a thread of its own: the engine answers other requests while a webhook hangs, and a stop does
/// not wait for it.
#[test]
fn test_message_neither_blocks_the_engine_nor_its_stop() {
    let h = stand_in(&[DISC_A], settings());
    h.secrets().set("ha_webhook_url", HA_URL).unwrap();
    h.http().answer(HA_URL, 200, b"");
    let gate = h.http().gate(HA_URL);
    let mut c = Client::open(&h);
    c.snapshot();
    let test = c.send("test_message", Value::Null);
    h.wait("a held POST", |h| !h.http().posts().is_empty());
    // `history` is answered while the POST hangs: its reply comes first.
    assert_eq!(c.ok("history", json!({})), json!([]));
    gate.open();
    let (_, reply) = c.reply_to(test);
    assert!(matches!(reply, Reply::Ok { .. }), "{reply:?}");

    let gate = h.http().gate(HA_URL);
    c.send("test_message", Value::Null);
    h.wait("a second held POST", |h| h.http().posts().len() == 2);
    let started = Instant::now();
    h.restart();
    let took = started.elapsed();
    gate.open();
    assert!(took < Duration::from_secs(NOTIFY_DRAIN_S + 10), "{took:?}");
}

// ---- Shutdown, progress, command and notifications ----

#[test]
fn shutdown_is_refused_while_a_step_runs_and_force_cancels_and_deletes_partials() {
    let h = scripted(hanging_at("Remux", 0));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "Remux", 1);
    let id = h.job_ids().pop().unwrap();
    let partial = h.library().join(".lazymkv-partial");
    fs::create_dir_all(&partial).unwrap();
    fs::write(partial.join(format!("{id}-t00-00800.mkv.partial")), b"x").unwrap();
    fs::write(partial.join("other-1-t00-00800.mkv.partial"), b"y").unwrap();
    let staged = h.staging().join(&id).join("rip").join("t00-00800");
    fs::create_dir_all(&staged).unwrap();
    fs::write(staged.join("title_t00.mkv"), b"raw").unwrap();
    assert_eq!(c.err("shutdown", json!({"force": false})),
               format!("a step is running for {id}; stop --wait stops after it, \
                        stop --force cancels it (design part 3.8)"));
    assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null);
    assert_eq!(c.line(), None);
    assert!(!partial.join(format!("{id}-t00-00800.mkv.partial")).exists());
    assert!(partial.join("other-1-t00-00800.mkv.partial").exists());
    assert_eq!(fs::read(staged.join("title_t00.mkv")).unwrap(), b"raw");
    let stopped = h.record(&id);
    assert_eq!(stopped.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    assert_eq!(stopped.message.as_deref(), Some(CANCELLED));
}

/// S83, narrowed at the final review (design part 3.8: what stays is for Retry): a forced shutdown during File keeps
/// the job's partial file, the verified remux its Retry renames.
#[test]
fn a_forced_shutdown_during_file_keeps_the_verified_partial() {
    let h = scripted(hanging_at("File", 0));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "File", 1);
    let id = h.job_ids().pop().unwrap();
    let partial = h.library().join(".lazymkv-partial");
    fs::create_dir_all(&partial).unwrap();
    let verified = partial.join(format!("{id}-t00-00800.mkv.partial"));
    fs::write(&verified, b"verified").unwrap();
    assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null);
    assert_eq!(c.line(), None);
    assert_eq!(fs::read(&verified).unwrap(), b"verified");
    let stopped = h.record(&id);
    assert_eq!(stopped.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    assert_eq!(stopped.message.as_deref(), Some(CANCELLED));
}

#[test]
fn shutdown_without_force_succeeds_when_only_waiting_held_failed_or_filed_jobs_exist() {
    // DISC_A is filed, DISC_B fails at its scan, DISC_C waits for space, and disc-d is held for review.
    let mut script = main_line();
    script.push(("RunScan", step(Event::ScanFailed { failure: unknown() })));
    script.extend([("RunScan", step(Event::ScanDone)), ("Plan", step(Event::PlanDone { mode: Mode::Direct })),
                   ("CheckSpace", step(Event::SpaceShort))]);
    let mut held = hanging_at("Decide", 0);
    held.pop();
    held.push(("Decide", step(Event::DecisionDone { disposition: Disposition::NeedsReview,
                                                    reasons: vec![ReviewReason::IdentityUnknown], has_path: true })));
    script.extend(held);
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    c.until_state(None, "Filed");
    h.insert("tok1", DISC_B);
    h.deliver();
    c.until_state(None, "Failed");
    h.insert("tok2", DISC_C);
    h.deliver();
    c.until_state(None, "AwaitingSpace");
    h.insert("tok3", "disc-d");
    h.deliver();
    c.until_state(None, "NeedsReview");
    assert_eq!(c.ok("shutdown", json!({"force": false})), Value::Null);
    assert_eq!(c.line(), None);
    let mut states: Vec<String> = h.job_ids().iter().map(|id| h.state_of(id)).collect();
    states.sort();
    assert_eq!(states, ["AwaitingSpace", "Failed", "Filed", "NeedsReview"]);
}

#[test]
fn a_forced_shutdown_lets_an_in_flight_eject_finish_then_persists_it() {
    let mut script = hanging_at("Eject", 0);
    script.pop();
    script.push(("Eject", StepScript::After(Duration::from_millis(500), StepResult { event: Some(Event::Ejected), message: None })));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "Eject", 1);
    let id = h.job_ids().pop().unwrap();
    assert_eq!(c.err("shutdown", json!({"force": false})),
               format!("a step is running for {id}; stop --wait stops after it, \
                        stop --force cancels it (design part 3.8)"));
    assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null);
    assert_eq!(c.line(), None);
    let last = h.transitions(&id).pop().unwrap();
    assert_eq!((last.event, last.new), (Some(Event::Ejected), State::Ejected { after_copy: false }));
}

/// Disc A pulled mid-rip: its rip is killed and stale, still listed for the 3 s it takes to report (M3), and the job
/// waits for its disc in Ripping. The 3 s and the 2 s bound on the removal scale by `ci_factor` (R29.c2, R29.c5; the
/// final review of review round 1, C5), so the removal still comes before the report on a slow runner.
fn pulled_mid_rip() -> (Harness, Client, String) {
    let mut script = main_line();
    let ripped = StepResult { event: Some(Event::TitleRipped), message: None };
    script[3] = ("RipTitle", StepScript::After(Duration::from_secs(3) * ci_factor(), ripped));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "RipTitle", 1);
    let ripping = Instant::now();
    let id = h.job_ids().pop().unwrap();
    h.remove("tok0");
    h.wait("MediaRemoved", |h| h.transitions(&id).last().unwrap().event == Some(Event::MediaRemoved));
    let late = Duration::from_secs(2) * ci_factor();
    assert!(ripping.elapsed() < late, "the removal came late: {:?}", ripping.elapsed());
    (h, c, id)
}

/// The job of a pulled disc still waits for its disc: no rip result or failure was fed, and no `failed` was sent.
fn assert_waits_for_its_disc(h: &Harness, id: &str) {
    let lines = h.transitions(id);
    let rip = |event: &Option<Event>| matches!(event, Some(Event::TitleRipFailed { .. } | Event::TitleRipped));
    assert!(!lines.iter().any(|line| rip(&line.event)), "{lines:?}");
    let last = lines.iter().rev().find(|line| !matches!(line.event, Some(Event::EngineRestart { .. }))).unwrap();
    assert_eq!((last.event.clone(), last.new.clone()), (Some(Event::MediaRemoved), State::Ripping));
    assert_ne!(h.record(id).message.as_deref(), Some(CANCELLED));
    let failed = |n: &lazymkv_core::ipc::Notification| matches!(n.event, NotifyEvent::Failed { .. });
    assert!(!h.notifications().iter().any(failed), "{:?}", h.notifications());
}

/// Review round 1 (V4): a forced shutdown cancels only the steps `cancel` would pick (M3), so a pulled disc's killed
/// rip, which is stale, is neither cancelled nor fed, and its job keeps waiting for its disc.
#[test]
fn a_forced_shutdown_leaves_a_pulled_discs_job_waiting_for_its_disc() {
    let (h, mut c, id) = pulled_mid_rip();
    assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null);
    assert_eq!(c.line(), None);
    assert_waits_for_its_disc(&h, &id);
}

/// Review round 1 (V4, RR1-10): a plain shutdown does not count a pulled disc's killed step as a running step (design
/// part 3.8, "waiting jobs do not count"), so it is accepted; the engine still waits for that step and drops its
/// result.
#[test]
fn a_shutdown_without_force_is_accepted_while_only_a_pulled_discs_killed_step_runs() {
    let (h, mut c, id) = pulled_mid_rip();
    assert_eq!(c.ok("shutdown", json!({"force": false})), Value::Null);
    assert_eq!(c.line(), None);
    h.restart(); // the old engine has waited for the killed rip and dropped its result
    assert_waits_for_its_disc(&h, &id);
}

/// The clients there were have heard why already, and the engine waits for the killed rip. A client that comes then has
/// to hear the same reason, or the desktop app takes the stop for a crash.
#[test]
fn a_client_that_connects_while_a_stop_waits_for_a_killed_step_hears_why() {
    let (h, mut c, id) = pulled_mid_rip();
    assert_eq!(c.ok("shutdown", json!({"force": false, "reason": "update"})), Value::Null);
    let lines = Client::open(&h).whole_connection();
    assert_eq!(lines, [("stopping".to_string(), json!({"reason": "update"}))]);
    assert!(!h.wait_for_exit(Duration::ZERO), "the engine still waited for the killed rip");
    h.restart();
    assert_waits_for_its_disc(&h, &id);
}

/// Review round 1 (V4): after a forced shutdown beside a pulled disc's killed step, the disc inserted again resumes its
/// own job with MediaArrived instead of starting a new job.
#[test]
fn a_pulled_disc_reinserted_after_a_forced_shutdown_resumes_its_job() {
    let (h, mut c, id) = pulled_mid_rip();
    assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null);
    assert_eq!(c.line(), None);
    h.restart();
    h.insert("tok0", DISC_A);
    h.wait("MediaArrived", |h| h.transitions(&id).iter().any(|line| line.event == Some(Event::MediaArrived)));
    assert_eq!(h.job_ids(), vec![id]);
}

#[test]
fn wait_for_exit_returns_after_a_shutdown_request() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    assert!(!h.wait_for_exit(Duration::from_millis(300)), "the owner left its loop before any shutdown");
    assert_eq!(c.ok("shutdown", json!({"force": false})), Value::Null);
    assert!(h.wait_for_exit(WAIT * ci_factor()));
    assert_eq!(c.line(), None);
}

#[test]
fn a_forced_shutdown_from_the_handle_needs_no_client() {
    let h = scripted(hanging_at("Remux", 0));
    h.insert("tok0", DISC_A);
    wait_for_call(&h, "Remux", 1);
    let id = h.job_ids().pop().unwrap();
    h.shutdown_handle().shutdown(false);
    assert!(!h.wait_for_exit(Duration::from_millis(300)), "a shutdown without force stopped a running step");
    h.shutdown_handle().shutdown(true);
    assert!(h.wait_for_exit(WAIT * ci_factor()));
    let stopped = h.record(&id);
    assert_eq!(stopped.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    assert_eq!(stopped.message.as_deref(), Some(CANCELLED));
}

#[test]
fn a_console_engine_mirrors_its_log_lines_to_its_console_writer() {
    let h = scripted(vec![]);
    h.restart();
    h.wait("the console writer to hold every engine.log line", |h| h.console_text() == h.engine_log());
    let log = h.engine_log();
    assert!(log.contains(" engine started (lazymkv ") && log.contains(" engine stopped\n"), "{log}");
}

/// Review round 1 of pull request 3 (V5): a console that takes no output, as a conhost selection or Pause makes it,
/// holds up neither engine.log nor the engine's stop, and gets every line once it takes output again.
#[test]
fn a_held_console_stalls_neither_the_engine_nor_its_stop() {
    let h = scripted(vec![]);
    h.hold_console();
    let bad = h.data().join("jobs").join("bad");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join("state.json"), r#"{"format":"lazymkv job v2"}"#).unwrap();
    std::thread::scope(|scope| {
        let restart = scope.spawn(|| h.restart());
        let deadline = Instant::now() + Duration::from_secs(10) * ci_factor();
        while !restart.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if !restart.is_finished() {
            h.release_console();
            panic!("the restart had not returned 10 s times ci_factor after it began, with the console taking no output");
        }
        restart.join().unwrap();
    });
    let mut c = Client::open(&h);
    c.snapshot();
    let log = h.engine_log();
    assert!(log.contains(" engine stopped\n"), "{log}");
    assert!(log.contains(" a job is refused and left alone: "), "{log}");
    h.release_console();
    let sorted = |text: String| {
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        lines.sort();
        lines
    };
    h.wait("the console to hold every engine.log line", |h| sorted(h.console_text()) == sorted(h.engine_log()));
}

#[test]
fn progress_pushes_name_the_action_and_the_title() {
    let h = stand_in(&["movie-direct"], settings());
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let progress = loop {
        let e = c.push();
        if e.kind == "progress" { break e; }
    };
    assert_eq!(progress.id, None);
    let fraction = progress.payload["fraction"].as_f64().unwrap();
    assert!((0.0..=1.0).contains(&fraction));
    assert!(["RipTitle", "Remux"].contains(&progress.payload["step"].as_str().unwrap()));
    assert_eq!(progress.payload["title"], json!("t00-00800"));
    assert_eq!(progress.payload["job"], json!(h.job_ids().pop().unwrap()));
}

#[test]
fn command_without_lazymkvctl_beside_the_engine_is_refused() {
    let h = scripted(vec![]);
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.err("command", json!({"words": ["plan", "--job", "abc-1"]})),
               "command needs lazymkvctl beside the engine, and this engine has none");
}

#[test]
fn notifications_reach_the_sink_in_order() {
    let mut script = main_line();
    script[6] = ("Probe", step(Event::ProbeFailed { failure: unknown() }));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    c.until_state(None, "Failed");
    // The notifier runs on its own thread, so the test waits until the sink holds both.
    h.wait("the two notifications", |h| h.notifications().len() >= 2);
    let events: Vec<&str> = h.notifications().iter().map(|n| n.event.as_str()).collect();
    assert_eq!(events, ["disc_done", "failed"]);
}

#[test]
fn a_media_read_error_failure_message_says_try_the_other_drive() {
    let mut script = main_line();
    script[3] = ("RipTitle", step(Event::TitleRipFailed { failure: Failure { class: FailureClass::MediaReadError, output: None } }));
    let h = scripted(script);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    c.until_state(None, "Failed");
    // The notifier runs on its own thread, so the test waits until the sink holds the failed notification.
    let failed_sent = |h: &Harness| h.notifications().iter().any(|n| matches!(n.event, NotifyEvent::Failed { .. }));
    h.wait("the failed notification", failed_sent);
    let failed = h.notifications().pop().unwrap();
    assert_eq!(failed.event, NotifyEvent::Failed { class: FailureClass::MediaReadError });
    // The scripted steps make no plan, so the message names the disc by its own name.
    assert_eq!(
        failed.message,
        "The disc \"MOVIE-DIRECT\": the drive could not read the whole disc. Clean the disc and put it in again, \
         and I go on where I stopped. If that does not help, try the other drive."
    );
}

// ---- Share work off the owner thread and the share checks (engine.md:584 to :590; Rulings W15, W21) ----

/// A new client's snapshot, or None when none came within `limit`. The limit proves "does not block" and is not
/// scaled (Global Constraints).
fn snapshot_within(h: &Harness, limit: Duration) -> Option<Value> {
    let stream = h.client().connect().unwrap_or_else(|_| panic!("the engine accepts the client"));
    let (send, lines) = channel();
    let mut reader = stream.reader;
    std::thread::spawn(move || {
        let mut line = String::new();
        if reader.read_line(&mut line).is_ok() {
            let _ = send.send(line);
        }
    });
    let line = lines.recv_timeout(limit).ok();
    drop(stream.writer);
    match read_reply(line?.trim_end()).unwrap() {
        Reply::Push(envelope) if envelope.kind == "snapshot" => Some(envelope.payload),
        other => panic!("expected the snapshot, got {other:?}"),
    }
}

/// Whether a `job_update` of `job` reaches `c` within `limit` (unscaled, as `snapshot_within`); other pushes are kept.
fn job_update_within(c: &mut Client, job: &str, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let Ok(line) = c.lines.recv_timeout(left) else {
            return false;
        };
        if let Reply::Push(envelope) = read_reply(line.trim_end()).unwrap() {
            if envelope.kind == "job_update" && envelope.payload["id"] == json!(job) {
                return true;
            }
            c.pushes.push_back(envelope);
        }
    }
    false
}

/// engine.md:584 (design part 4.4): CheckSpace reads the shares before it locks the promises, so while the staging
/// share stalls inside CheckSpace the owner still persists the removal's MediaRemoved and answers a new client.
#[test]
fn a_stalled_staging_share_does_not_stop_the_engine_answering_status() {
    let h = stand_in(&[DISC_A], settings());
    let staging = h.staging().to_str().unwrap().to_string();
    let gate = h.shares().stall(&staging);
    h.insert("tok0", DISC_A);
    h.deliver();
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "CheckSpace never reached the staging share");
    h.remove("tok0");
    h.deliver();
    h.wait("tok0 emptied", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
    let snapshot = snapshot_within(&h, Duration::from_secs(5)).expect("a snapshot within 5 s while the share stalls");
    assert_eq!(snapshot["jobs"].as_array().unwrap().len(), 1);
    gate.release();
}

/// engine.md:584, :585: a `retry` of an AwaitingSpace job re-checks space on its own thread and reads the shares
/// before it locks the promises, so while that read stalls another disc's arrival is fed and its job_update arrives.
#[test]
fn a_return_from_a_wait_with_a_stalled_share_leaves_drive_events_flowing() {
    let h = stand_in(&[DISC_A], settings());
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_free(&staging, 1);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let a = c.until_state(None, "AwaitingSpace")["id"].as_str().unwrap().to_string();
    let gate = h.shares().stall(&staging);
    c.raw(&json!({"v": 1, "type": "retry", "id": 99, "payload": {"job": a}}).to_string());
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the re-check never reached the staging share");
    h.insert("tok1", DISC_B);
    h.deliver();
    let b = format!("{}-1", h.fingerprint(DISC_B).to_ascii_lowercase());
    assert!(job_update_within(&mut c, &b, Duration::from_secs(5)), "no job_update of {b} while the share stalls");
    gate.release();
}

/// engine.md:585: the restart rebuilds the promises with no share read, and the resumed CheckSpace reads the shares
/// before it locks them, so a client is answered while the staging share stalls.
#[test]
fn a_restart_with_a_stalled_share_answers_a_client_before_the_share_does() {
    let h = stand_in(&[DISC_A], settings());
    h.insert("tok0", DISC_A);
    h.run_until("Planned");
    let staging = h.staging().to_str().unwrap().to_string();
    let gate = h.shares().stall(&staging);
    h.restart();
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the resumed CheckSpace never reached the staging share");
    h.remove("tok0");
    h.deliver();
    h.wait("tok0 emptied", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
    assert!(snapshot_within(&h, Duration::from_secs(5)).is_some(), "no snapshot within 5 s while the share stalls");
    gate.release();
}

/// Ruling W21 (S81 amended): AwaitingShare's re-check asks `reach` and then `free_bytes`, so a share that answers but
/// whose free space cannot be read keeps the job waiting, with no ShareBack to cycle on.
#[test]
fn awaiting_share_stays_while_the_free_space_cannot_be_read() {
    let h = stand_in(&[DISC_A], settings());
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingShare")["id"].as_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Reachable);
    h.shares().set_free_error(&staging, "access is denied");
    c.ok("retry", json!({"job": id}));
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingShare");
    assert!(!h.transitions(&id).iter().any(|t| t.event == Some(Event::ShareBack)));
    h.shares().set_free(&staging, u64::MAX);
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
}

/// engine.md:589 with Ruling W15: a staging root whose parent is missing sends the job to AwaitingShare, and a retry
/// feeds nothing until the parent exists, so it never cycles through ShareBack.
#[test]
fn a_retry_while_the_staging_parent_is_missing_feeds_nothing() {
    let h = stand_in(&[DISC_A], settings());
    let parent = h.staging().join("absent");
    let engine = parent.join("engine");
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("settings_set", json!({"staging_root": engine.to_str().unwrap()}));
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingShare")["id"].as_str().unwrap().to_string();
    c.ok("retry", json!({"job": id}));
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingShare");
    assert!(!h.transitions(&id).iter().any(|t| t.event == Some(Event::ShareBack)));
    std::fs::create_dir(&parent).unwrap();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
}

/// Review round 1 of pull request 3 (V11): a staging root that is a file sends the job to AwaitingShare naming it, and
/// a retry feeds nothing until the file is gone, so it never cycles through ShareBack.
#[test]
fn a_staging_root_that_is_a_file_waits_and_a_retry_feeds_nothing() {
    let h = stand_in(&[DISC_A], settings());
    let file = h.staging().join("engine");
    fs::write(&file, "x").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("settings_set", json!({"staging_root": file.to_str().unwrap()}));
    h.insert("tok0", DISC_A);
    h.deliver();
    let id = c.until_state(None, "AwaitingShare")["id"].as_str().unwrap().to_string();
    assert_eq!(h.record(&id).message, Some(format!("{} is not a folder", file.display())));
    assert!(!h.job_dir(&id).join("t00-00800").join("rip.txt").exists());
    c.ok("retry", json!({"job": id}));
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingShare");
    assert!(!h.transitions(&id).iter().any(|t| t.event == Some(Event::ShareBack)));
    fs::remove_file(&file).unwrap();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Filed");
}

/// Spec 13 ("each root reachable"), Ruling W15: the self-test asks `reach` of each root before its probe.
#[test]
fn the_self_test_reports_an_unreachable_root_from_reach_before_its_probe() {
    let h = stand_in(&[DISC_A], settings());
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    let mut c = Client::open(&h);
    c.snapshot();
    let result = c.ok("run_selftest", Value::Null);
    let found = check(&result, "staging_root");
    assert_eq!(found["ok"], json!(false));
    assert_eq!(found["detail"], json!(format!("{staging} is unreachable: cable out")));
    assert_eq!(check(&result, "movies_root")["ok"], json!(true));
}

/// Design part 6.2, Ruling W15: the self-test creates a missing tuning_root whose parent is a folder.
#[test]
fn the_self_test_creates_a_missing_tuning_root_under_an_existing_parent() {
    let h = stand_in(&[DISC_A], settings());
    let tuning = h.data().parent().unwrap().join("tuning").join("engine");
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("settings_set", json!({"tuning_root": tuning.to_str().unwrap()}));
    let result = c.ok("run_selftest", Value::Null);
    assert_eq!(check(&result, "tuning_root")["ok"], json!(true), "{result}");
    assert!(tuning.is_dir());
}

// ---- The cleanup (design part 5.9; Ruling T4-R11) ----

#[test]
fn the_harness_never_runs_a_cleanup_unasked() {
    let h = scripted(vec![]);
    let id = seed_filed(&h, 1, 1_792_800_000 - 8 * 86_400);
    fs::write(h.job_dir(&id).join("tmdb.json"), r#"{"id": 1, "fetched_at": "2020-01-01"}"#).unwrap();
    fs::create_dir_all(h.staging().join(&id).join("rip")).unwrap();
    h.restart();
    h.settle();
    assert!(h.job_dir(&id).join("tmdb.json").exists());
    assert!(h.staging().join(&id).is_dir());
    assert_eq!(h.timers().pending(), Vec::<u32>::new());
    assert!(!h.engine_log().contains("cleanup:"), "{}", h.engine_log());
    h.run_cleanup(); // one pass, on demand
    assert!(!h.job_dir(&id).join("tmdb.json").exists());
    assert!(!h.staging().join(&id).exists());
    assert!(h.engine_log().contains(&format!("cleanup: {id}: deleted its staging folder")), "{}", h.engine_log());
}

#[test]
fn the_cleanup_runs_off_the_owner_thread() {
    let h = scripted(vec![]);
    let id = seed_filed(&h, 1, 1_792_800_000 - 8 * 86_400);
    fs::create_dir_all(h.staging().join(&id).join("rip")).unwrap();
    let stall = h.shares().stall(&h.staging().to_string_lossy());
    h.schedule_cleanup(Duration::from_secs(3600));
    h.restart();
    assert!(stall.wait_for_caller(WAIT * ci_factor()), "the pass reached the staging share");
    assert!(snapshot_within(&h, WAIT * ci_factor()).is_some(), "the owner answers while the pass waits");
    assert!(h.busy(), "a running pass counts as busy (R24.c1)");
    stall.release();
    // The pass deletes and then logs, so the wait is on the log line (Ruling T11-R2).
    let line = format!("cleanup: {id}: deleted its staging folder");
    h.wait("the staging folder deleted", |h| h.engine_log().contains(&line));
    assert!(!h.staging().join(&id).exists());
    assert!(h.engine_log().contains(&line));
}

#[test]
fn a_configured_cleanup_runs_once_at_start_and_again_each_period() {
    let h = scripted(vec![]);
    let id = seed(&h, 1, State::NeedsReview { held: Held::DispositionGate });
    let copy = h.job_dir(&id).join("tmdb.json");
    fs::write(&copy, r#"{"id": 1, "fetched_at": "2020-01-01"}"#).unwrap();
    h.schedule_cleanup(Duration::from_millis(200));
    h.restart();
    // The pass deletes and then logs, so each wait is on the log line (Ruling T11-R2).
    let first = format!("cleanup: {id}: deleted tmdb.json (fetched_at 2020-01-01)");
    let next = format!("cleanup: {id}: deleted tmdb.json (fetched_at 2020-01-02)");
    h.wait("the first pass", |h| h.engine_log().contains(&first));
    assert!(!copy.exists());
    fs::write(&copy, r#"{"id": 1, "fetched_at": "2020-01-02"}"#).unwrap();
    h.wait("the next pass", |h| h.engine_log().contains(&next));
    assert!(!copy.exists());
    let log = h.engine_log();
    assert!(log.contains(&first), "{log}");
    assert!(log.contains(&next), "{log}");
}

#[test]
fn a_new_token_reaches_the_next_round_without_a_restart() {
    let h = stand_in(&["movie-direct", "movie-direct-lookup-refused"], settings()); // search answers 401
    h.secrets().set("tmdb_token", "token-sentinel-5d2e").unwrap();
    h.scan_waits_for_lookups(false);
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC_A);
    let id = id_of(&h, DISC_A);
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    h.settle();
    assert!(h.record(&id).message.unwrap().contains("search: TMDb refused the token (HTTP 401)"));
    let name = disc_name(Some("Synthetic Movie"), Some("SYNTHETIC_MOVIE")).unwrap();
    let scenario = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct");
    h.http().answer(&search_url(&name.cleaned), 200, &fs::read(scenario.join("tmdb-search-answer.json")).unwrap());
    h.http().answer(
        &record_url(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 }),
        200,
        &fs::read(scenario.join("tmdb-movie-answer.json")).unwrap(),
    );
    assert_eq!(c.ok("secret_set", json!({"name": "tmdb_token", "value": "token-sentinel-2b9c"})), Value::Null);
    c.ok("retry", json!({"job": id}));
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    let bearers: Vec<String> = h
        .http()
        .requests()
        .into_iter()
        .filter(|(url, _)| *url == search_url(&name.cleaned))
        .filter_map(|(_, headers)| headers.into_iter().find(|(k, _)| k == "Authorization").map(|(_, v)| v))
        .collect();
    // The refused search is asked with the first token in every round before AwaitingLookup (at arrival and before
    // the file-phase slot), then once with the new token after the retry.
    assert!(bearers.len() >= 2, "{bearers:?}");
    assert_eq!(bearers.last().map(String::as_str), Some("Bearer token-sentinel-2b9c"), "{bearers:?}");
    assert!(bearers[..bearers.len() - 1].iter().all(|b| b == "Bearer token-sentinel-5d2e"), "{bearers:?}");
    for path in [h.data().join("engine.log"), h.job_dir(&id).join("job.log"), h.job_dir(&id).join("state.json")] {
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("token-sentinel-5d2e") && !text.contains("token-sentinel-2b9c"), "{}", path.display());
    }
}

// ---- Season sessions: `sessions` and `session_action` (phase 4 design, part 12; T42-R11 to T42-R13) ----

/// A session of `show` and season 1 holding `episodes` of a made-up disc.
fn made_up_session(show: i64, episodes: &[u32]) -> SeasonSession {
    let mut session = SeasonSession::new(show, 1, Some(8));
    session.discs.push("STANDIN-SESSION-DISC".to_string());
    for (title, &episode) in (1..).zip(episodes) {
        session.assigned.push(AssignedEpisode { episode, fingerprint: "STANDIN-SESSION-DISC".to_string(), title });
    }
    session
}

/// Writes `session` to `<data>/sessions/` as the engine's store does; the file's path.
fn store_made_up(h: &Harness, session: &SeasonSession) -> std::path::PathBuf {
    let mut value = json!({"format": "lazymkv session v1"});
    value.as_object_mut().unwrap().extend(serde_json::to_value(session).unwrap().as_object().unwrap().clone());
    let dir = h.data().join("sessions");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(session.file_name());
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    path
}

#[test]
fn sessions_lists_every_stored_session() {
    let h = scripted(vec![]);
    store_made_up(&h, &made_up_session(900202, &[1]));
    store_made_up(&h, &made_up_session(900201, &[1, 2, 4]));
    fs::write(h.data().join("sessions").join("900300-s01.json"), "{ not JSON").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    let rows = c.ok("sessions", Value::Null);
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(rows[0], json!({
        "id": "900201-s01", "show_id": 900201, "show": null, "season": 1, "episodes": [1, 2, 4], "count": 8,
        "discs": 1, "closed": false
    }));
    assert_eq!(rows[1]["id"], json!("900202-s01"));
    assert_eq!((rows[2]["id"].clone(), rows[2].as_object().unwrap().len()), (json!("900300-s01"), 2));
    assert!(!rows[2]["error"].as_str().unwrap().is_empty(), "{rows:?}");
    assert!(!Value::Array(rows.clone()).to_string().contains("STANDIN-SESSION-DISC"));
}

#[test]
fn session_action_close_closes_and_is_ok_twice() {
    let h = scripted(vec![]);
    let path = store_made_up(&h, &made_up_session(900201, &[1, 2]));
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("session_action", json!({"id": "900201-s01", "action": "close"})), Value::Null);
    let closed = fs::read(&path).unwrap();
    let stored: Value = serde_json::from_slice(&closed).unwrap();
    assert_eq!((&stored["closed"], &stored["assigned"].as_array().unwrap().len()), (&json!(true), &2));
    assert_eq!(c.ok("session_action", json!({"id": "900201-s01", "action": "close"})), Value::Null);
    assert_eq!(fs::read(&path).unwrap(), closed, "closing a closed session writes nothing");
    assert_eq!(c.ok("sessions", Value::Null)[0]["closed"], json!(true));
}

#[test]
fn session_action_forget_deletes_the_file_and_touches_no_job() {
    let h = scripted(vec![]);
    let job = seed_filed(&h, 4, 1_792_800_000);
    h.restart();
    let before = fs::read(h.job_dir(&job).join("state.json")).unwrap();
    let kept = store_made_up(&h, &made_up_session(900202, &[1]));
    let path = store_made_up(&h, &made_up_session(900201, &[1, 2]));
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("session_action", json!({"id": "900201-s01", "action": "forget"})), Value::Null);
    assert!(!path.exists() && kept.exists());
    assert_eq!(c.err("session_action", json!({"id": "900201-s01", "action": "forget"})), "no session 900201-s01");
    h.settle();
    assert_eq!(fs::read(h.job_dir(&job).join("state.json")).unwrap(), before);
    assert_eq!(h.record(&job).state, State::Filed);
}

/// Review Focus 2: an ID that is not a stored session is refused with sentence 8, and nothing outside `sessions\`
/// is touched.
#[test]
fn session_action_refuses_an_id_that_is_not_stored() {
    let h = scripted(vec![]);
    h.puts("900201-s01.json");
    h.puts("x");
    let stored = store_made_up(&h, &made_up_session(900201, &[1]));
    let outside = h.data().join("900201-s01.json");
    fs::write(&outside, "outside").unwrap();
    fs::write(h.data().join("x"), "outside").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    let ids = [
        r"..\x", "../x", "../900201-s01", r"..\900201-s01", r"C:\Windows\x", "/etc/x", "", "900201-s01.json",
        "900201-s1", "900201-S01", "900201", "900999-s01", "99999999999999999999999-s01", "900201-s01 ", "*",
    ];
    for id in ids {
        for action in ["close", "forget"] {
            let answer = c.err("session_action", json!({"id": id, "action": action}));
            assert_eq!(answer, format!("no session {id}"), "{action} {id:?}");
        }
    }
    assert!(stored.exists(), "the stored session is still there");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "outside");
    assert_eq!(fs::read_to_string(h.data().join("x")).unwrap(), "outside");
    assert_eq!(c.ok("sessions", Value::Null).as_array().unwrap().len(), 1);
}

#[test]
fn session_action_refuses_another_action() {
    let h = scripted(vec![]);
    let path = store_made_up(&h, &made_up_session(900201, &[1]));
    let mut c = Client::open(&h);
    c.snapshot();
    let words = "session_action takes close or forget, not";
    assert_eq!(c.err("session_action", json!({"id": "900201-s01", "action": "frob"})), format!("{words} frob"));
    assert_eq!(c.err("session_action", json!({"id": "900201-s01", "action": "Close"})), format!("{words} Close"));
    assert_eq!(c.err("session_action", json!({"id": "no-such", "action": ""})), format!("{words} "));
    assert!(path.exists());
    assert_eq!(c.ok("sessions", Value::Null)[0]["closed"], json!(false));
}

/// T42-R11: a file that does not read is listed, cannot be closed, and `forget` removes it. No job is touched.
#[test]
fn forget_removes_a_file_that_does_not_read() {
    let h = scripted(vec![]);
    let dir = h.data().join("sessions");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("900201-s01.json");
    fs::write(&path, "{ not JSON").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("sessions", Value::Null)[0]["id"], json!("900201-s01"));
    assert_eq!(c.err("session_action", json!({"id": "900201-s01", "action": "close"})), "no session 900201-s01");
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ not JSON", "close never overwrites it");
    assert_eq!(c.ok("session_action", json!({"id": "900201-s01", "action": "forget"})), Value::Null);
    assert!(!path.exists());
    assert!(c.ok("sessions", Value::Null).as_array().unwrap().is_empty());
}
