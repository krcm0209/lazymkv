//! lazymkvctl's engine commands against the real engine over the in-memory transport (design part 9.6, Task 28).

mod common;

use common::{
    ctl_as, file_with_one_subtitle, filed_as_the_three_episodes, filed_with_both_subtitles, first_kept_subtitle,
    hold_two_subs, hold_without_watchdogs, refiling_end, remux_subtitle_tracks, subtitle_item_id, tv_harness, tv_held,
    with_pace, ProbeHold, FINAL, SKETCHES, START,
};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::lookup::Kind;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{HeldAs, ReviewDoc};
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_ctl::{run, Env};
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::{patient_limits, Harness};
use lazymkv_platform::SecretStore;
use lazymkv_tools::Limits;
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// An engine on the movie-direct scenario; with `filed_job`, its disc is taken to Filed and the engine restarted, so
/// that the job is Filed and no step runs. Returns the job's ID when there is one.
fn engine(filed_job: bool) -> (Harness, Option<String>) {
    let harness = Harness::new(
        Path::new(env!("CARGO_BIN_EXE_fake-tool")),
        &["movie-direct"],
        json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1}),
    );
    if !filed_job {
        return (harness, None);
    }
    harness.insert("tok0", "movie-direct");
    harness.run_until("Filed");
    harness.restart();
    let id = std::fs::read_dir(harness.data().join("jobs")).unwrap().next().unwrap().unwrap().file_name();
    (harness, Some(id.into_string().unwrap()))
}

fn ctl(harness: &Harness, argv: &[&str], stdin: &[u8]) -> (i32, String, String) {
    ctl_as(harness, argv, stdin, false)
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn status_prints_the_snapshot() {
    let (harness, id) = engine(true);
    let id = id.unwrap();
    let (code, out, err) = ctl(&harness, &["status"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let snapshot = json_of(&out);
    let keys: Vec<&str> = snapshot.as_object().unwrap().keys().map(String::as_str).collect();
    let expected = [
        "jobs",
        "settings",
        "problems",
        "secrets",
        "selftest",
        "keep_open",
        "discs_waiting",
        "engine",
        "drives",
        "new_version",
    ];
    assert_eq!(keys, expected);
    assert_eq!(snapshot["jobs"][0]["id"], id.as_str());
    assert_eq!(snapshot["jobs"][0]["state"], json!({"state": "Filed"}));
    assert!(snapshot["selftest"]["checks"].is_array());
    assert!(out.starts_with("{\n \"jobs\": ["), "{out}");
}

#[test]
fn history_sends_before_and_prints_the_page() {
    let (harness, id) = engine(true);
    let id = id.unwrap();
    let (code, out, _) = ctl(&harness, &["history"], b"");
    let page = json_of(&out);
    assert_eq!((code, page.as_array().unwrap().len()), (0, 1));
    assert_eq!(page[0]["id"], id.as_str());
    let (code, out, _) = ctl(&harness, &["history", "--before", id.as_str()], b"");
    assert_eq!((code, json_of(&out)), (0, json!([])));
}

#[test]
fn settings_get_prints_the_snapshots_settings() {
    let (harness, _) = engine(false);
    let (code, out, err) = ctl(&harness, &["settings", "get"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let settings = json_of(&out);
    assert_eq!(settings["keep_tuning_evidence"], false);
    assert_eq!(settings["drive_settle_s"], 0);
    assert_eq!(settings["cache_mb"], 1024);
    assert_eq!(settings, json_of(&ctl(&harness, &["status"], b"").1)["settings"]);
}

#[test]
fn settings_set_reads_a_file() {
    let (harness, _) = engine(false);
    let files = Scratch::new("ctl-settings-set");
    let good = files.write_path("good.json", r#"{"cache_mb": 512}"#);
    let bad = files.write_path("bad.json", r#"{"cache_mb": "big"}"#);
    let (code, out, err) = ctl(&harness, &["settings", "set", good.to_str().unwrap()], b"");
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    assert_eq!(json_of(&ctl(&harness, &["settings", "get"], b"").1)["cache_mb"], 512);
    let saved = json_of(&std::fs::read_to_string(harness.data().join("settings.json")).unwrap());
    assert_eq!(saved["cache_mb"], 512);
    let (code, _, err) = ctl(&harness, &["settings", "set", bad.to_str().unwrap()], b"");
    assert_eq!(code, 1);
    assert!(err.starts_with("lazymkvctl: "), "{err}");
    assert_eq!(json_of(&ctl(&harness, &["settings", "get"], b"").1)["cache_mb"], 512);
}

#[test]
fn secret_set_reads_the_value_from_stdin() {
    let (harness, _) = engine(false);
    let before = json_of(&ctl(&harness, &["status"], b"").1);
    assert_eq!(before["secrets"]["ha_webhook_url"]["set"], false);
    // PF-2: the secret part is a value that cannot occur in any path the status shows.
    let url = b"http://ha.local:8123/api/webhook/hook-secret-7f3a\n";
    let (code, out, err) = ctl(&harness, &["secret", "set", "ha_webhook_url"], url);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    let (_, status, _) = ctl(&harness, &["status"], b"");
    assert_eq!(json_of(&status)["secrets"]["ha_webhook_url"]["set"], true);
    assert!(!status.contains("hook-secret-7f3a"), "{status}");
    let (code, out, err) = ctl(&harness, &["secret", "set", "nope"], b"hidden-value\n");
    assert_eq!(code, 1);
    assert!(err.starts_with("lazymkvctl: "), "{err}");
    assert!(!out.contains("hidden-value") && !err.contains("hidden-value"));
}

#[test]
fn secret_unset_over_the_test_pipe() {
    let (harness, _) = engine(false);
    let url = b"http://ha.local:8123/api/webhook/hook-secret-7f3a\n";
    assert_eq!(ctl(&harness, &["secret", "set", "ha_webhook_url"], url), (0, String::new(), String::new()));
    let (_, status, _) = ctl(&harness, &["status"], b"");
    assert_eq!(json_of(&status)["secrets"]["ha_webhook_url"]["set"], true);
    let (code, out, err) = ctl(&harness, &["secret", "unset", "ha_webhook_url"], b"");
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    let (_, status, _) = ctl(&harness, &["status"], b"");
    assert_eq!(json_of(&status)["secrets"]["ha_webhook_url"]["set"], false);
    let (code, _, err) = ctl(&harness, &["secret", "unset", "nope"], b"");
    assert_eq!(code, 1);
    assert_eq!(err, "lazymkvctl: nope is not a secret name (design part 9.4)\n");
}

#[test]
fn selftest_sends_run_selftest_and_prints_the_result() {
    let (harness, _) = engine(false);
    let (code, out, err) = ctl(&harness, &["selftest"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let result = json_of(&out);
    let checks = result["checks"].as_array().unwrap();
    let names: Vec<&str> = checks.iter().map(|check| check["name"].as_str().unwrap()).collect();
    for tool in ["makemkvcon", "mkvmerge", "ffprobe"] {
        assert!(names.contains(&tool), "{names:?}");
    }
    let makemkvcon = checks.iter().find(|check| check["name"] == "makemkvcon").unwrap();
    assert_eq!(makemkvcon["found"], "settings");
}

/// Named rows only, in words with `--plain`; a row that failed changes no exit code, and an unknown one is refused.
#[test]
fn selftest_checks_the_named_rows_and_prints_only_these() {
    let (harness, _) = engine(false);
    harness.http().answer(&lazymkv_clients::authentication_url(), 401, b"{}");
    let (code, out, err) = ctl(&harness, &["selftest", "tmdb_token"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let result = json_of(&out);
    let rows: Vec<&Value> = result["checks"].as_array().unwrap().iter().map(|row| &row["name"]).collect();
    assert_eq!((rows, &result["finished_unix"]), (vec![&json!("tmdb_token")], &Value::Null));
    let (code, out, err) = ctl(&harness, &["selftest", "tmdb_token", "--plain", "ffprobe"], b"");
    let lines = "ffprobe: Ready.\ntmdb_token: TMDb does not accept this key. Copy it again, the whole text.\n";
    assert_eq!((code, out.as_str(), err.as_str()), (0, lines, ""));
    let (code, out, err) = ctl(&harness, &["selftest", "moon"], b"");
    assert_eq!((code, out.as_str(), err.as_str()), (1, "", "lazymkvctl: the self-test has no row \"moon\"\n"));
}

/// PU-3: `test-message` prints one line per channel and exits 0 only when the message arrived at one channel at least and
/// at every one that is set and on; with none set it says how to set one. No part of a URL is printed.
#[test]
fn test_message_says_for_each_channel_whether_the_message_arrived() {
    let (harness, _) = engine(false);
    let ha = "http://ha.local:8123/api/webhook/hook-sentinel-7f3a";
    let hook = "http://hooks.local/api/webhook/hook-sentinel-1c4b";

    let (code, out, err) = ctl(&harness, &["test-message"], b"");
    let lines = "Home Assistant: not set up.\n\
                 webhook: not set up.\n\
                 To set one up: lazymkvctl secret set ha_webhook_url\n";
    assert_eq!((code, out.as_str(), err.as_str()), (1, lines, ""));

    harness.secrets().set("ha_webhook_url", ha).unwrap();
    harness.http().answer(ha, 200, b"");
    let (code, out, err) = ctl(&harness, &["test-message"], b"");
    assert_eq!((code, out.as_str(), err.as_str()), (0, "Home Assistant: delivered.\nwebhook: not set up.\n", ""));

    harness.secrets().set("webhook_url", hook).unwrap();
    harness.http().answer(hook, 404, b"");
    let (code, out, err) = ctl(&harness, &["test-message"], b"");
    let lines = "Home Assistant: delivered.\n\
                 webhook: not delivered. Details: webhook_url: HTTP 404 after 3 attempts\n";
    assert_eq!((code, out.as_str(), err.as_str()), (1, lines, ""));
    for needle in ["hook-sentinel", "/api/webhook", "hooks.local", "ha.local"] {
        assert!(!out.contains(needle), "{out}");
    }

    // A channel that is switched off gets nothing, and the line says how to switch it on.
    let files = Scratch::new("ctl-test-message");
    let switch = |messages: &str| {
        let file = files.write_path("messages.json", &format!(r#"{{"messages": {messages}}}"#));
        assert_eq!(ctl(&harness, &["settings", "set", file.to_str().unwrap()], b"").0, 0);
    };
    switch(r#"{"webhook": false}"#);
    let (code, out, err) = ctl(&harness, &["test-message"], b"");
    let off = "webhook: switched off. To switch it on, set messages.webhook to true in the settings.\n";
    assert_eq!((code, out, err.as_str()), (0, format!("Home Assistant: delivered.\n{off}"), ""));
    switch(r#"{"home_assistant": false, "webhook": false}"#);
    let (code, out, err) = ctl(&harness, &["test-message"], b"");
    let ha_off =
        "Home Assistant: switched off. To switch it on, set messages.home_assistant to true in the settings.\n";
    assert_eq!((code, out, err.as_str()), (1, format!("{ha_off}{off}"), ""));

    let (code, out, err) = ctl(&harness, &["test-message", "now"], b"");
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.starts_with("usage: lazymkvctl test-message\n"), "{err}");
}

#[test]
fn retry_cancel_rip_again_approve_and_stop_map_ok_to_0_and_error_to_1() {
    let (harness, id) = engine(true);
    let id = id.unwrap();
    let cases: [(&[&str], i32, Option<&str>); 6] = [
        (&["rip-again", id.as_str()], 0, None),
        (&["retry", "nosuch-1"], 1, None),
        (&["cancel", id.as_str()], 1, Some("Filed")),
        (&["approve", id.as_str()], 1, Some("Filed")),
        (&["rip-again", "nosuch-1"], 1, None),
        (&["stop"], 0, None),
    ];
    for (argv, expected, names) in cases {
        let (code, out, err) = ctl(&harness, argv, b"");
        assert_eq!((code, out.as_str()), (expected, ""), "{argv:?}: {err}");
        if expected == 0 {
            assert_eq!(err, "", "{argv:?}");
        } else {
            assert!(err.starts_with("lazymkvctl: "), "{argv:?}: {err}");
            if let Some(state) = names {
                assert!(err.contains(state), "{argv:?}: {err}");
            }
        }
    }
}

/// WR-R20: `stop --wait` ends with 0 only after the running step has ended, and says on standard error that it waits.
#[test]
fn stop_wait_ends_after_the_running_step_and_says_that_it_waits() {
    let harness = engine_over(&["movie-direct"]);
    let hold = ProbeHold::new(&harness);
    harness.insert("tok0", "movie-direct");
    harness.deliver();
    assert!(hold.wait_reached(), "the job never reached its Probe");
    std::thread::scope(|scope| {
        let stopping = scope.spawn(|| ctl(&harness, &["stop", "--wait"], b""));
        harness.wait("the wait began", |h| h.engine_log().contains("a stop waits for the running steps of "));
        assert!(!stopping.is_finished(), "stop --wait ended while the step ran");
        hold.release();
        let said = "lazymkvctl: lazymkv stops as soon as no step runs, which can take an hour or more. To take this \
                    back, end this command.\n";
        assert_eq!(stopping.join().unwrap(), (0, String::new(), said.to_string()));
    });
}

/// Z4-17: `sessions` prints the rows, `sessions close ID` and `sessions forget ID` print nothing, and an ID the engine
/// does not hold exits 1 with sentence 8.
#[test]
fn sessions_close_and_forget_over_the_test_pipe() {
    let (harness, _) = engine(false);
    let dir = harness.data().join("sessions");
    fs::create_dir_all(&dir).unwrap();
    let stored = json!({
        "format": "lazymkv session v1", "show_id": 900201, "season": 1, "discs": ["STANDIN-DISC"],
        "assigned": [{"episode": 1, "fingerprint": "STANDIN-DISC", "title": 1}], "episode_count": 8, "closed": false
    });
    fs::write(dir.join("900201-s01.json"), stored.to_string()).unwrap();
    let (code, out, err) = ctl(&harness, &["sessions"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(json_of(&out), json!([{
        "id": "900201-s01", "show_id": 900201, "show": null, "season": 1, "episodes": [1], "count": 8, "discs": 1,
        "closed": false
    }]));
    assert_eq!(ctl(&harness, &["sessions", "close", "900201-s01"], b""), (0, String::new(), String::new()));
    assert_eq!(json_of(&ctl(&harness, &["sessions"], b"").1)[0]["closed"], json!(true));
    let (code, out, err) = ctl(&harness, &["sessions", "close", "900999-s01"], b"");
    assert_eq!((code, out.as_str(), err.as_str()), (1, "", "lazymkvctl: no session 900999-s01\n"));
    assert_eq!(ctl(&harness, &["sessions", "forget", "900201-s01"], b""), (0, String::new(), String::new()));
    assert!(!dir.join("900201-s01.json").exists());
    assert_eq!(json_of(&ctl(&harness, &["sessions"], b"").1), json!([]));
    let (code, _, err) = ctl(&harness, &["sessions", "forget", "900201-s01"], b"");
    assert_eq!((code, err.as_str()), (1, "lazymkvctl: no session 900201-s01\n"));
}

/// Sentence 7 of the library folders plan, over the test pipe: `folders` says where the next disc of each film and show
/// goes, and `folders forget ID` drops one entry. An ID that no entry has exits 1, and a missing one exits 2.
#[test]
fn folders_are_listed_and_forgotten_over_the_test_pipe() {
    let (harness, _) = engine(false);
    let done = |text: &str| (0, text.to_string(), String::new());
    assert_eq!(ctl(&harness, &["folders"], b""), done("No folder is remembered for the library folders set now.\n"));
    let entry = |id: i64, title: &str, folder: Value| {
        json!({"kind": "movie", "tmdb_id": id, "title": title, "root": harness.library().to_str().unwrap(),
               "folder": folder, "how": "answer", "job": "a-1", "time_unix": 7})
    };
    let entries = [entry(900001, "Synthetic Movie", json!(BY_HAND)), entry(900002, "Another One", Value::Null)];
    let file = json!({"format": "lazymkv folders v1", "folders": entries});
    fs::write(harness.data().join("folders.json"), file.to_string()).unwrap();
    let both = concat!(
        "movie-900002  Another One  goes into  a folder of its own\n",
        "movie-900001  Synthetic Movie  goes into  Synthetic Movie (2001)\n"
    );
    assert_eq!(ctl(&harness, &["folders"], b""), done(both));
    let forgotten = "Forgotten. The next disc of it is looked up again.\n";
    assert_eq!(ctl(&harness, &["folders", "forget", "movie-900001"], b""), done(forgotten));
    let refused = "lazymkvctl: no folder is remembered as movie-900001\n";
    let again = ctl(&harness, &["folders", "forget", "movie-900001"], b"");
    assert_eq!(again, (1, String::new(), refused.to_string()));
    let missing = "usage: lazymkvctl folders | folders forget ID\n\
                   lazymkvctl folders: error: the following arguments are required: ID\n";
    assert_eq!(ctl(&harness, &["folders", "forget"], b""), (2, String::new(), missing.to_string()));
    assert_eq!(ctl(&harness, &["folders"], b"").1, both.lines().next().unwrap().to_string() + "\n");
}

/// T42-R18 (phase 4 design part 7.2, Z4-24): a filed TV job's row in `lazymkvctl status` and `lazymkvctl history`
/// carries `episodes`, sentence 3, right after `title`, which stays the show's title.
#[test]
fn status_and_history_show_the_episodes_over_the_test_pipe() {
    let harness = Harness::with_shows(
        Path::new(env!("CARGO_BIN_EXE_fake-tool")),
        &["movie-direct", "tv-mapped-season"],
        json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1}),
    );
    harness.insert("tok0", "movie-direct");
    let id = format!("{}-1", harness.fingerprint("movie-direct").to_ascii_lowercase());
    harness.run_until("Filed");
    harness.restart();
    let (code, status, err) = ctl(&harness, &["status"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let (code, history, err) = ctl(&harness, &["history"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let status = json_of(&status);
    let history = json_of(&history);
    for rows in [&status["jobs"], &history] {
        let row = rows.as_array().unwrap().iter().find(|row| row["id"] == id.as_str()).expect("the job's row");
        assert_eq!(row["state"], json!({"state": "Filed"}));
        assert_eq!(row["title"], "Stand-in Show");
        assert_eq!(row["episodes"], "Stand-in Show (2011), season 1, episodes 1 to 4");
        let keys: Vec<&str> = row.as_object().unwrap().keys().map(String::as_str).collect();
        let at = keys.iter().position(|key| *key == "title").unwrap();
        assert_eq!(keys.get(at + 1), Some(&"episodes"), "{keys:?}");
    }
}

#[test]
fn plan_job_with_a_refused_command_exits_2() {
    let (harness, _) = engine(false);
    let (code, out, err) = ctl(&harness, &["plan", "--job", "nosuch-1"], b"");
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.starts_with("lazymkvctl: "), "{err}");
}

/// An engine over `scenarios`, with the settings the movie-direct engine above runs on.
fn engine_over(scenarios: &[&str]) -> Harness {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings)
}

/// `lazymkvctl review JOB --answer ID=drop --yes` over the test pipe: the held job's id is taken from `review --json`'s
/// document, the answer is the whole `Overrides` value lazymkvctl serialises, the engine accepts it and the job files
/// with one of its two subtitle tracks.
#[test]
fn review_over_the_test_pipe_files_a_held_job() {
    let harness = engine_over(&["movie-direct", "movie-direct-two-subs"]);
    let (id, target) = hold_two_subs(&harness);
    let (code, out, err) = ctl(&harness, &["review", id.as_str(), "--json"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let doc: ReviewDoc = serde_json::from_value(json_of(&out)).unwrap();
    let dropped = first_kept_subtitle(&harness, &id);
    let item = subtitle_item_id(&doc, dropped);
    fs::remove_file(&target).unwrap();
    file_with_one_subtitle(&harness, &id);
    // Without --yes nothing is sent.
    let answer = format!("{item}=drop");
    let (code, out, err) = ctl(&harness, &["review", id.as_str(), "--answer", answer.as_str()], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.starts_with("Nothing was sent."), "{out}");
    assert_eq!(harness.state_of(&id), "NeedsReview");
    let (code, out, err) = ctl(&harness, &["review", id.as_str(), "--answer", answer.as_str(), "--yes"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out, "Accepted. The job is queued to file; watch it with: lazymkvctl watch\n");
    harness.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    assert_eq!(harness.state_of(&id), "Filed", "{:?}", harness.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
    // The engine took the answer as lazymkvctl serialised it, and it was applied.
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    let title = harness.record(&id).titles[0].scan_title;
    assert_eq!(review["overrides"]["subtitles"], json!([{"title": title, "stream": dropped, "action": "drop"}]));
    assert_eq!(harness.record(&id).titles[0].decision.as_ref().unwrap().subtitles.kept.len(), 1);
    let kept = remux_subtitle_tracks(&harness);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(!kept[0].is_empty() && !kept[0].contains(','), "one subtitle track kept: {kept:?}");
}

/// `lazymkvctl discard JOB --yes` over the test pipe: a job that failed in its remux becomes Discarded, and the cleanup
/// pass the discard starts deletes its staging data.
#[test]
fn discard_over_the_test_pipe_frees_a_failed_job() {
    // The remux's stand-in exits 2, so the job fails with the raw rip still in its staging folder.
    let harness = engine_over(&["movie-direct", "movie-direct-remux-error"]);
    harness.insert("tok0", "movie-direct");
    let id = format!("{}-1", harness.fingerprint("movie-direct").to_ascii_lowercase());
    harness.wait("Failed", |h| h.state_of(&id) == "Failed");
    let staged = harness.staging().join(&id);
    assert!(staged.join("rip").is_dir(), "the failed job's rip is in staging");
    let (code, out, err) = ctl(&harness, &["discard", id.as_str(), "--yes"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out, format!("Discarded. Job {id}'s rip will be deleted (now, or when the staging share answers).\n"));
    assert_eq!(harness.state_of(&id), "Discarded");
    let deleted = format!("cleanup: {id}: deleted its staging folder");
    harness.wait("the cleanup pass", |h| h.engine_log().contains(&deleted));
    harness.wait("the pass's end", |h| !h.busy());
    assert!(!staged.exists());
    assert!(harness.staging().is_dir());
}

/// `lazymkvctl review JOB --answer ID=drop --yes` on a filed job over the test pipe: the item's id is taken from
/// `review --json`'s document of the filed job, lazymkvctl sends `refinalise`, and the job is filed again with one of
/// its two subtitle tracks, at the same path. The re-filing is recorded with what the user named, beside the approval,
/// which left both tracks as they stood and was asked about them (KP3-R9).
#[test]
fn review_over_the_test_pipe_files_a_filed_job_again() {
    let harness = engine_over(&["movie-direct", "movie-direct-two-subs"]);
    let id = filed_with_both_subtitles(&harness);
    let target = harness.library().join(FINAL);
    let (code, out, err) = ctl(&harness, &["review", id.as_str(), "--json"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let doc: ReviewDoc = serde_json::from_value(json_of(&out)).unwrap();
    assert_eq!(doc.held, HeldAs::Filed);
    let dropped = first_kept_subtitle(&harness, &id);
    let answer = format!("{}=drop", subtitle_item_id(&doc, dropped));
    file_with_one_subtitle(&harness, &id);
    let (code, out, err) = ctl(&harness, &["review", id.as_str(), "--answer", answer.as_str(), "--yes"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out, "Accepted. The job is queued to file again; watch it with: lazymkvctl watch\n");
    assert_eq!(refiling_end(&harness, &id, 1), "Filed", "{:?}", harness.record(&id).message);
    assert!(target.is_file());
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    let title = harness.record(&id).titles[0].scan_title;
    assert_eq!(review["overrides"]["subtitles"], json!([{"title": title, "stream": dropped, "action": "drop"}]));
    let reviews = review["reviews"].as_array().unwrap();
    assert_eq!(reviews.iter().map(|each| &each["action"]).collect::<Vec<_>>(), ["approve", "refinalise"], "{review}");
    assert_eq!((reviews[0]["asked"].as_array().map(Vec::len), reviews[0].get("named")), (Some(2), None), "{review}");
    let named = json!({subtitle_item_id(&doc, dropped): "drop"});
    assert_eq!((reviews[1].get("asked"), &reviews[1]["named"]), (None, &named), "{review}");
    assert_eq!(harness.record(&id).titles[0].decision.as_ref().unwrap().subtitles.kept.len(), 1);
    let kept = remux_subtitle_tracks(&harness);
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert!(!kept[1].is_empty() && !kept[1].contains(','), "one subtitle track kept: {kept:?}");
}

/// The rivals' film folder in the library.
const RIVALS: &str = "Synthetic Movie (2001) {tmdb-900001}";

/// The names of the files in `folder` of the library, sorted; empty when it is not there.
fn library_folder(harness: &Harness, folder: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(harness.library().join(folder)) else { return Vec::new() };
    let name = |entry: std::io::Result<fs::DirEntry>| entry.unwrap().file_name().to_string_lossy().into_owned();
    let mut names: Vec<String> = entries.map(name).collect();
    names.sort();
    names
}

/// Waits until `id` is Filed or Failed; the test fails, with the job's message, unless it is Filed.
fn filed(harness: &Harness, id: &str) {
    harness.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(harness.state_of(id), "Filed", "{:?}", harness.record(id).message);
}

/// `lazymkvctl review JOB --answer "KEY title=WORD" ... --yes` over the test pipe: the two rivals are given as the
/// film and the cut "Extended Cut" in the one-line form, and the job files them as two editions.
#[test]
fn review_over_the_test_pipe_files_two_editions() {
    let harness = engine_over(&["movie-direct", "movie-direct-rivals"]);
    let id = common::held(&harness, "movie-direct");
    let argv = ["review", id.as_str(), "--answer", "t00-00800 title=feature", "--answer",
                "t01-00801 title=cut Extended Cut", "--yes"];
    let (code, out, err) = ctl(&harness, &argv, b"");
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out, "Accepted. The job is queued to file; watch it with: lazymkvctl watch\n");
    filed(&harness, &id);
    assert_eq!(
        library_folder(&harness, RIVALS),
        [format!("{RIVALS} - 1080p Extended Cut.mkv"), format!("{RIVALS} - 1080p Theatrical Cut.mkv")]
    );
    // The engine took the answers as lazymkvctl serialised them.
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    let titles = json!([{"title": 0, "role": "feature"}, {"title": 1, "role": "cut", "edition": "Extended Cut"}]);
    assert_eq!(review["overrides"]["titles"], titles, "{review}");
}

/// Phase 4 design part 9 (T44-R7) over the test pipe: `lazymkvctl review JOB` at a terminal on two unnamed rivals of
/// which title 0 fits TMDb's 119 minutes and title 1 runs 9 minutes longer. Enter takes the proposed film, Enter takes
/// the proposed cut and asks its name at once, `Extended Cut` is typed, then `y`; the job files the two editions.
#[test]
fn review_over_the_test_pipe_takes_the_proposed_film_and_cut() {
    let harness = engine_over(&["movie-direct", "movie-direct-rivals", "movie-direct-rivals-longer"]);
    let id = common::held(&harness, "movie-direct");
    harness.settle();
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"\n\nExtended Cut\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("One point needs your answer."), "{out}");
    assert!(out.contains("title t00-00800 is:  f the movie   c a named cut   n not wanted     [Enter = f]"), "{out}");
    assert!(out.contains("title t01-00801 is:  f the movie   c a named cut   n not wanted     [Enter = c]"), "{out}");
    let asked = out.split("[Enter = c]").nth(1).unwrap_or("");
    assert!(asked.trim_start().starts_with("Name of this cut, 1 to 32 characters"), "the name is asked at once: {out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    filed(&harness, &id);
    assert_eq!(
        library_folder(&harness, RIVALS),
        [format!("{RIVALS} - 1080p Extended Cut.mkv"), format!("{RIVALS} - 1080p Theatrical Cut.mkv")]
    );
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    let titles = json!([{"title": 0, "role": "feature"}, {"title": 1, "role": "cut", "edition": "Extended Cut"}]);
    assert_eq!(review["overrides"]["titles"], titles, "{review}");
}

/// Phase 4 design part 11 (T44-R21) over the test pipe: `lazymkvctl review JOB` at a terminal on a TV disc copied whole
/// and held. Enter takes the show the sheet offers, `1` is the season, and Enter on each of the nine lines takes the
/// three suggestions and says no to the six clips. No track and no last question is asked: the answers go once after
/// the last line, the last line printed is sentence 19, and the job extracts the three titles of episode length and
/// files S01E01 to S01E03 under the Shows folder (and nothing under the Movies folder).
#[test]
fn review_over_the_test_pipe_answers_a_copied_show() {
    let harness = tv_harness();
    let id = tv_held(&harness);
    harness.settle();
    let stdin = format!("\n1\n{}", "\n".repeat(9));
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], stdin.as_bytes(), true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out.lines().last(), Some("Accepted. The titles are extracted from the copy now."), "{out}");
    assert!(out.contains("Season?  Type a number, or 0 for the specials.\n"), "{out}");
    let each = "Each title:  Enter = as shown, or not wanted where nothing is shown";
    assert_eq!(out.matches(each).count(), 3, "the first sheet, the sheet asked again and the questions: {out}");
    assert!(!out.contains("File it now?") && !out.contains("Accepted. The job is queued"), "{out}");
    let answers = "--answer \"identity=tv 900221\" --answer \"season=1\"";
    assert!(out.contains(&format!("lazymkvctl review {id} {answers} --answer \"t00-00803 episode=3\"")), "{out}");
    filed_as_the_three_episodes(&harness, &id);
    // The engine took the answers as lazymkvctl serialised them: the show, the season, the three episodes, and every
    // other title not wanted.
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    let overrides = &review["overrides"];
    assert_eq!(overrides["identity"], json!({"kind": "tv", "id": SKETCHES.id}), "{review}");
    assert_eq!(overrides["season"], json!(1), "{review}");
    let roles: Vec<(u64, &str)> = overrides["titles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["title"].as_u64().unwrap(), entry["role"].as_str().unwrap()))
        .collect();
    let mut wanted = vec![(0, "episodes"), (1, "episodes"), (2, "episodes")];
    wanted.extend((3..=8).map(|clip| (clip, "ignored")));
    assert_eq!(roles, wanted, "{review}");
}

/// The name the identity test searches TMDb for, and TMDb's made-up answer: one film and one TV show.
const SEARCHED: &str = "made up film";
const SEARCH_ANSWER: &str = r#"{"page": 1, "results": [
    {"media_type": "tv", "id": 900013, "name": "Made Up Film: The Show", "first_air_date": "2007-08-09"},
    {"media_type": "movie", "id": 900011, "title": "Made Up Film", "release_date": "2001-02-03"}
], "total_pages": 1, "total_results": 2}"#;

/// `lazymkvctl review JOB` at a terminal over the test pipe, for a film TMDb gave no identity for: a typed name is
/// searched through the engine, the number 2 picks the film of the rows, `y` files it, and the job is filed under the
/// picked film, whose record the engine fetched. The search and the record are answered at run time.
#[test]
fn review_over_the_test_pipe_gives_a_job_its_identity() {
    let harness = engine_over(&["movie-direct", "movie-direct-no-identity"]);
    let id = common::held(&harness, "movie-direct");
    harness.http().answer(&lazymkv_clients::search_url(SEARCHED), 200, SEARCH_ANSWER.as_bytes());
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900011 };
    let record = json!({"id": 900011, "title": "Made Up Film", "original_title": "Made Up Film",
                        "release_date": "2001-02-03", "original_language": "en", "runtime": 119,
                        "external_ids": {"imdb_id": "tt900011"}});
    harness.http().answer(&lazymkv_clients::record_url(film), 200, record.to_string().as_bytes());
    let stdin = format!("{SEARCHED}\n2\ny\n");
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], stdin.as_bytes(), true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("1. TV show   Made Up Film: The Show (2007)   TMDb 900013\n"), "{out}");
    assert!(out.contains("2. movie   Made Up Film (2001)   TMDb 900011\n"), "{out}");
    let one_line = format!("lazymkvctl review {id} --answer \"identity=movie 900011\" --yes");
    assert!(out.contains(&format!("{one_line}\n")), "{out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    filed(&harness, &id);
    let folder = "Made Up Film (2001) {tmdb-900011}";
    assert_eq!(library_folder(&harness, folder), [format!("{folder} - 1080p.mkv")]);
    let searched = lazymkv_clients::search_url(SEARCHED);
    let searches = harness.http().requests().into_iter().filter(|(url, _)| *url == searched).count();
    assert_eq!(searches, 1, "one search");
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    assert_eq!(review["overrides"]["identity"], json!({"kind": "movie", "id": 900011}), "{review}");
}

/// Phase 4b (PU-1) over the test pipe: at a terminal, a film is given that runs far longer than the disc. The sheet
/// asks no titles, so it is not printed again, but how short the disc is for that film is said before the next
/// question.
#[test]
fn review_over_the_test_pipe_says_a_picked_film_is_too_long_for_the_disc() {
    let harness = engine_over(&["movie-direct", "movie-direct-no-identity"]);
    let id = common::held(&harness, "movie-direct");
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900011 };
    let record = json!({"id": 900011, "title": "Made Up Film", "original_title": "Made Up Film",
                        "release_date": "2001-02-03", "original_language": "en", "runtime": 179,
                        "external_ids": {"imdb_id": "tt900011"}});
    harness.http().answer(&lazymkv_clients::record_url(film), 200, record.to_string().as_bytes());
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"movie 900011\nn\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let line = "This disc holds 1 h 59 min of a film that runs 2 h 59 min. It may be one of two discs.\n";
    let after_the_question = out.split("[Enter = leave it as it is]\n").nth(1).unwrap_or("");
    let said = after_the_question.lines().next().unwrap_or("");
    assert!(said.starts_with("Which movie: ") && format!("{said}\n").ends_with(line), "{out}");
    assert!(after_the_question.contains("File it now?"), "{out}");
    assert_eq!((out.matches(line).count(), out.matches("Held since").count()), (1, 1), "{out}");
    assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    assert_eq!(harness.state_of(&id), "NeedsReview");
}

/// The same with TMDb not answering for the given film: its running time is not known, so nothing is said of its
/// length, and the review goes on to its last question.
#[test]
fn review_over_the_test_pipe_goes_on_when_tmdb_does_not_answer_for_a_picked_film() {
    let harness = engine_over(&["movie-direct", "movie-direct-no-identity"]);
    let id = common::held(&harness, "movie-direct");
    let url = lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id: 900011 });
    harness.http().fail(&url, lazymkv_clients::TransportError::Timeout);
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"movie 900011\nn\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(harness.http().requests().iter().any(|(asked, _)| *asked == url), "TMDb was asked for the film");
    let after_the_question = out.split("[Enter = leave it as it is]\n").nth(1).unwrap_or("");
    assert!(after_the_question.trim_start().starts_with("Your answers:"), "{out}");
    assert!(after_the_question.contains("File it now?"), "{out}");
    assert!(out.ends_with("Nothing was changed.\n"), "{out}");
    assert_eq!(harness.state_of(&id), "NeedsReview");
}

/// The film's folder as a person makes it, and the one of `another_film`.
const BY_HAND: &str = "Synthetic Movie (2001)";
const ANOTHERS: &str = "Another Synthetic Movie (1999)";

/// LF-R6 over the test pipe: a disc whose film has a folder made by hand is held for it alone. At a terminal, Enter
/// takes the one folder and `y` files the job there, and no second folder is made.
#[test]
fn review_over_the_test_pipe_files_in_the_folder_that_is_there() {
    let harness = engine_over(&["movie-direct"]);
    fs::create_dir(harness.library().join(BY_HAND)).unwrap();
    let id = common::held(&harness, "movie-direct");
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("\"new\".     [Enter = 1]\n"), "{out}");
    assert!(out.contains(&format!("Your answers:\n  the folder: {BY_HAND}\nFile it now?")), "{out}");
    assert!(out.contains(&format!("lazymkvctl review {id} --answer \"folder=1\" --yes\n")), "{out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    filed(&harness, &id);
    assert_eq!(library_folder(&harness, BY_HAND), [format!("{BY_HAND} - 1080p.mkv")]);
    assert!(!harness.library().join(RIVALS).exists());
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    assert_eq!(review["overrides"]["folder"], json!({"use": BY_HAND}), "{review}");
}

/// LF-R8, LF-R14 over the test pipe: a filed job is given another film at a terminal. The sheet is asked for again, so
/// that film's folder is answered in the same go, and the job is filed there without a hold.
#[test]
fn review_over_the_test_pipe_gives_a_filed_job_another_film_and_its_folder() {
    let harness = engine_over(&["movie-direct"]);
    fs::create_dir(harness.library().join(ANOTHERS)).unwrap();
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900002 };
    let record = common::film_record(film.id, "Another Synthetic Movie", 119);
    harness.http().answer(&lazymkv_clients::record_url(film), 200, &record);
    harness.insert("tok0", "movie-direct");
    let id = format!("{}-1", harness.fingerprint("movie-direct").to_ascii_lowercase());
    filed(&harness, &id);
    let argv = ["review", id.as_str(), "--all"];
    let (code, out, err) = ctl_as(&harness, &argv, b"movie 900002\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out.matches("Filed on").count(), 2, "the sheet is printed again: {out}");
    let answers = format!("Your answers:\n  the movie: TMDb 900002\n  the folder: {ANOTHERS}\nFile it again");
    assert!(out.contains(&answers), "{out}");
    assert_eq!(refiling_end(&harness, &id, 1), "Filed", "{:?}", harness.record(&id).message);
    assert_eq!(library_folder(&harness, ANOTHERS), [format!("{ANOTHERS} - 1080p.mkv")]);
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    assert_eq!(review["overrides"]["identity"], json!({"kind": "movie", "id": 900002}), "{review}");
    assert_eq!(review["overrides"]["folder"], json!({"use": ANOTHERS}), "{review}");
}

/// LF-R14 over the test pipe: `--answer folder=new` on a filed job files it again in a new folder and leaves none of
/// its own behind, and `folders` says where the film's next disc goes.
#[test]
fn review_over_the_test_pipe_moves_a_filed_film_to_a_new_folder() {
    let harness = engine_over(&["movie-direct"]);
    fs::create_dir(harness.library().join(BY_HAND)).unwrap();
    let id = common::held(&harness, "movie-direct");
    let (code, out, err) = ctl(&harness, &["review", id.as_str(), "--answer", "folder=1", "--yes"], b"");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    filed(&harness, &id);
    assert_eq!(library_folder(&harness, BY_HAND), [format!("{BY_HAND} - 1080p.mkv")]);
    let remembered = format!("movie-900001  Synthetic Movie  goes into  {BY_HAND}\n");
    assert_eq!(ctl(&harness, &["folders"], b"").1, remembered);
    let (code, out, err) = ctl(&harness, &["review", id.as_str(), "--answer", "folder=new", "--yes"], b"");
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(refiling_end(&harness, &id, 1), "Filed", "{:?}", harness.record(&id).message);
    let namers = "Synthetic Movie (2001) {tmdb-900001}";
    assert_eq!(library_folder(&harness, namers), [format!("{namers} - 1080p.mkv")]);
    assert!(!harness.library().join(BY_HAND).exists());
    let remembered = "movie-900001  Synthetic Movie  goes into  a folder of its own\n";
    assert_eq!(ctl(&harness, &["folders"], b"").1, remembered);
}

/// Standard output shared with the test while `lazymkvctl watch` writes to it on its own thread.
#[derive(Clone, Default)]
struct SharedOut(Arc<Mutex<Vec<u8>>>);

impl SharedOut {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for SharedOut {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Stops the engine when the test's thread unwinds, so a `watch` thread waiting for the connection to close ends and
/// `std::thread::scope` can join it: a failed wait or assertion then fails the test instead of hanging it. The drop
/// cannot panic: a panic inside `Drop` while the thread already unwinds would abort the whole test binary, so a
/// panic of `restart` is caught and dropped.
struct StopOnPanic<'a>(&'a Harness);

impl Drop for StopOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let harness = self.0;
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| harness.restart()));
        }
    }
}

/// The JSON lines `watch` printed whose job is `id` and whose `struggling` is true.
fn struggling_lines(out: &str, id: &str) -> Vec<Value> {
    let lines = out.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    let jobs = lines.flat_map(|line| match line["type"].as_str() {
        Some("job_update") => vec![line["payload"].clone()],
        Some("snapshot") => line["payload"]["jobs"].as_array().cloned().unwrap_or_default(),
        _ => Vec::new(),
    });
    jobs.filter(|job| job["id"] == json!(id) && job["struggling"] == json!(true)).collect()
}

/// Design part 9.2, T35-R12: a rip whose progress stands still marks its drive; `lazymkvctl status` shows the job with
/// `struggling` true, and `lazymkvctl watch`, started before the disc went in, prints a line that shows it too. The
/// rip hangs with no line and its silence limit is long, so the mark lasts until the engine stops, which ends `watch`.
#[test]
fn status_and_watch_show_struggling_over_the_test_pipe() {
    let harness = engine_over(&["movie-direct", "movie-direct-hang"]);
    harness.set_limits(Limits {
        exit_wait: Duration::from_secs(600),
        stall: Duration::from_millis(100),
        ..patient_limits()
    });
    harness.restart();
    let out = SharedOut::default();
    std::thread::scope(|scope| {
        let watching = {
            let (harness, mut out) = (&harness, out.clone());
            scope.spawn(move || {
                let scratch = Scratch::new("ctl-watch-struggling");
                let ctx = Ctx::for_test(&scratch.0);
                let connector = harness.client();
                let (mut input, mut err) = (&b""[..], Vec::new());
                let argv = vec!["watch".to_string()];
                let env = Env { ctx: &ctx, connector: Some(&connector), stdin: &mut input, out: &mut out, err: &mut err,
                                interactive: false };
                (run(&argv, env), String::from_utf8(err).unwrap())
            })
        };
        let _stop = StopOnPanic(&harness);
        harness.wait("watch's snapshot", |_| out.text().contains("\"type\":\"snapshot\""));
        harness.insert("tok0", "movie-direct");
        let id = format!("{}-1", harness.fingerprint("movie-direct").to_ascii_lowercase());
        let marked = |h: &Harness| {
            let (code, status, _) = ctl(h, &["status"], b"");
            code == 0 && json_of(&status)["jobs"].as_array().unwrap().iter().any(|job| {
                job["id"] == json!(id) && job["struggling"] == json!(true)
            })
        };
        harness.wait("status shows the job struggling", marked);
        let (_, status, _) = ctl(&harness, &["status"], b"");
        let job = json_of(&status)["jobs"].as_array().unwrap().iter().find(|job| job["id"] == json!(id)).cloned();
        assert_eq!(job.as_ref().map(|job| job["state"].clone()), Some(json!({"state": "Ripping"})), "{status}");
        harness.wait("watch shows the job struggling", |_| !struggling_lines(&out.text(), &id).is_empty());
        harness.restart();
        let (code, err) = watching.join().unwrap();
        assert_eq!((code, err.as_str()), (0, ""));
        let shown = struggling_lines(&out.text(), &id);
        assert!(shown.iter().all(|job| job["state"] == json!({"state": "Ripping"})), "{shown:?}");
    });
}

/// `lazymkvctl status` prints when the disc of a job is out and when its movie is in the library, and the words for it.
/// No pass is due on the movie's one sound track, so its times are the rip's hour and the remux's half hour.
#[test]
fn status_carries_the_expected_times() {
    let harness = engine_over(&["movie-direct", "movie-direct-hang"]);
    hold_without_watchdogs(&harness);
    with_pace(&harness);
    harness.insert("tok0", "movie-direct");
    let id = format!("{}-1", harness.fingerprint("movie-direct").to_ascii_lowercase());
    harness.wait("Ripping", |h| h.state_of(&id) == "Ripping");
    let (code, out, err) = ctl(&harness, &["status"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let job = &json_of(&out)["jobs"][0];
    assert_eq!(job["id"], json!(id));
    assert_eq!(job["expected_disc_out_unix"], json!(START + 3600));
    assert_eq!(job["expected_in_library_unix"], json!(START + 3600 + 1800));
    let words = "Disc out at about 01:00. In the library at about 01:30, if nothing has to be asked.";
    assert_eq!(job["expected"], json!(words));
}

/// The show `tv-unknown-season`'s disc is held for, and its folder under the Shows folder.
const STAND_IN_SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900201 };
const STAND_IN_FOLDER: &str = "Stand-in Show (2011) {tmdb-900201}/Season 01";

/// Every file under `dir`, relative to it with '/' separators, sorted.
fn files_below(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(at) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&at) else { continue };
        for path in entries.map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                dirs.push(path);
            } else {
                found.push(path.strip_prefix(dir).unwrap().to_str().unwrap().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

/// Design parts 8.1 to 8.3 and T43-R21 over the test pipe: `lazymkvctl review JOB` at a terminal on an unknown TV disc
/// (`tv-unknown-season`: three titles of 44 minutes and one of 27). Its season is not known, so `1` is typed at the
/// season, which asks the sheet again for season 1 (design part 8.2); then Enter at the first three lines and `n` at
/// the fourth, then `y`. The job files the three files of `an_unknown_tv_disc_is_held_answered_and_filed`,
/// and each `Files as:` line printed before the last question is the path the engine filed. The saved answers hold
/// one role per ripped title: `lazymkvctl` sends each Enter as an explicit episode answer (T43-R11, design part 8.3).
#[test]
fn review_over_the_test_pipe_answers_a_tv_job() {
    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season"];
    let harness = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let record = fs::read(harness.tools().join("tmdb-tv-answer.json")).unwrap();
    let season = fs::read(harness.tools().join("tmdb-season-answer.json")).unwrap();
    harness.http().answer(&lazymkv_clients::record_url(STAND_IN_SHOW), 200, &record);
    harness.http().answer(&lazymkv_clients::season_url(STAND_IN_SHOW.id, 1), 200, &season);
    let id = common::held(&harness, "movie-direct");
    harness.settle();
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"1\n\n\n\nn\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    filed(&harness, &id);
    let shows = harness.shows();
    let wanted = [
        format!("{STAND_IN_FOLDER}/Stand-in Show (2011) - S01E01 - First.mkv"),
        format!("{STAND_IN_FOLDER}/Stand-in Show (2011) - S01E02-E03.mkv"),
        format!("{STAND_IN_FOLDER}/Stand-in Show (2011) - S01E04 - Fourth.mkv"),
    ];
    assert_eq!(files_below(&shows), wanted);
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    let episodes =
        |title: u32, numbers: &[u32]| json!({"title": title, "role": "episodes", "season": 1, "episodes": numbers});
    let every = json!([episodes(0, &[1]), episodes(1, &[2, 3]), episodes(2, &[4]), {"title": 4, "role": "ignored"}]);
    assert_eq!(review["overrides"]["titles"], every, "{review}");
    // T43-R21: each file said before the last question (after the lines asked) is one that was filed.
    let asked = out.rsplit("Each title:").next().and_then(|rest| rest.split("File it now?").next()).unwrap_or("");
    let said: Vec<&str> = asked.lines().filter_map(|line| line.strip_prefix("Files as: ")).collect();
    let titles = harness.record(&id).titles;
    let filed: Vec<String> = titles.iter().filter_map(|title| title.filed.clone()).map(|at| at.path).collect();
    assert_eq!(said.len(), 3, "{out}");
    for path in said {
        assert!(filed.iter().any(|at| Path::new(at) == Path::new(path)), "{path} is not among {filed:?}");
    }
}

/// A show whose season 1 has the pilot last, as TMDb lists some shows: its record, then the season, then its specials.
/// Title 1 of the mapped season's disc runs 88 minutes.
const PILOT_SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900231 };
const PILOT_RECORD: &str = r#"{"id":900231,"name":"Stand-in Pilot","original_name":"Stand-in Pilot",
 "first_air_date":"2012-09-14","original_language":"en","seasons":[
 {"season_number":0,"episode_count":1},{"season_number":1,"episode_count":11}]}"#;
const PILOT_LAST: &str = r#"{"season_number":1,"episodes":[
 {"episode_number":1,"name":"The Train Job","runtime":88},
 {"episode_number":2,"name":"Bushwhacked","runtime":44},
 {"episode_number":3,"name":"Our Mrs. Reynolds","runtime":44},
 {"episode_number":4,"name":"Jaynestown","runtime":44},
 {"episode_number":5,"name":"Out of Gas","runtime":44},
 {"episode_number":6,"name":"Shindig","runtime":44},
 {"episode_number":7,"name":"Safe","runtime":44},
 {"episode_number":8,"name":"Ariel","runtime":44},
 {"episode_number":9,"name":"War Stories","runtime":44},
 {"episode_number":10,"name":"Objects in Space","runtime":44},
 {"episode_number":11,"name":"Serenity","runtime":44}]}"#;
const PILOT_SPECIALS: &str = r#"{"season_number":0,"episodes":[
 {"episode_number":1,"name":"Making the Show","runtime":44}]}"#;

/// Puts in a disc of `PILOT_SHOW` whose three titles TheDiscDB maps as `titles` (name, season, episode), one of them
/// or more numbered wrong. The held job's ID.
fn held_pilot_disc(harness: &Harness, titles: [(&str, u32, u32); 3]) -> String {
    const PILOT_DISC: &str = "standin-pilot";
    let was = [("First", "1"), ("Second and Third", "2-3"), ("Fourth", "4")];
    let mapped = fs::read_to_string(harness.tools().join("thediscdb-season-d1.json")).unwrap();
    let mapped = was.into_iter().zip(titles).fold(mapped, |body, ((from, numbers), (name, season, episode))| {
        let from = format!(r#""title":"{from}","type":"Episode","season":"1","episode":"{numbers}""#);
        assert_eq!(body.matches(&from).count(), 1, "{from}");
        body.replace(&from, &format!(r#""title":"{name}","type":"Episode","season":"{season}","episode":"{episode}""#))
    });
    harness.answer_disc(PILOT_DISC, &mapped.replace(r#""tmdb":"900201""#, r#""tmdb":"900231""#));
    harness.answer_record(PILOT_SHOW, PILOT_RECORD.as_bytes());
    harness.answer_season(PILOT_SHOW.id, 0, PILOT_SPECIALS.as_bytes());
    harness.answer_season(PILOT_SHOW.id, 1, PILOT_LAST.as_bytes());
    let id = common::held(harness, PILOT_DISC);
    harness.settle();
    let reasons = lazymkv_core::ipc::job_summary(&harness.record(&id)).review_reasons;
    assert_eq!(reasons, [ReviewReason::EpisodeMisnumbered]);
    id
}

/// `lazymkvctl review JOB` at a terminal with Enter at the season and at each of the three lines, then `y`: the job is
/// filed. Gives the files below the show's folder and the titles of the saved answers.
fn filed_with_enter(harness: &Harness, id: &str) -> (Vec<String>, Value) {
    let (code, out, err) = ctl_as(harness, &["review", id], b"\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    filed(harness, id);
    let review = json_of(&fs::read_to_string(harness.job_dir(id).join("review.json")).unwrap());
    (files_below(&harness.shows().join("Stand-in Pilot (2012) {tmdb-900231}")), review["overrides"]["titles"].clone())
}

/// One title's saved answer: `title` is `episode` of `season`.
fn saved_episode(title: u32, season: u32, episode: u32) -> Value {
    json!({"title": title, "role": "episodes", "season": season, "episodes": [episode]})
}

/// PU-2 over the test pipe: a disc TheDiscDB numbers from the pilot, which TMDb lists as episode 11, is held for
/// `episode_misnumbered` alone. `approve` is refused and files nothing. `lazymkvctl review JOB` at a terminal proposes
/// the numbers the names fit: Enter at the season and at each line, then `y`, files the three episodes under them,
/// each with TMDb's name.
#[test]
fn a_wrongly_numbered_disc_is_filed_under_the_right_numbers_with_enter() {
    let all = ["movie-direct", "tv-mapped-season"];
    let harness = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let id = held_pilot_disc(&harness, [("Serenity", 1, 1), ("The Train Job", 1, 2), ("Bushwhacked", 1, 3)]);
    let (code, out, err) = ctl(&harness, &["approve", id.as_str()], b"");
    let refused = format!("job {id} has titles with no episode number yet. Answer them with: lazymkvctl review {id}");
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert!(err.contains(&refused), "{err}");
    harness.settle();
    assert_eq!((harness.state_of(&id).as_str(), files_below(&harness.shows())), ("NeedsReview", vec![]));
    let (files, answers) = filed_with_enter(&harness, &id);
    let wanted = ["S01E01 - The Train Job", "S01E02 - Bushwhacked", "S01E11 - Serenity"]
        .map(|file| format!("Season 01/Stand-in Pilot (2012) - {file}.mkv"));
    assert_eq!(files, wanted);
    assert_eq!(answers, json!([saved_episode(0, 1, 11), saved_episode(1, 1, 1), saved_episode(2, 1, 2)]));
}

/// PU-2: such a disc with a special beside its episodes. The plan's first episode is the special, but the review opens
/// on season 1, so Enter gives the fitting numbers in that season and leaves the special in season 0.
#[test]
fn a_wrongly_numbered_disc_with_a_special_is_filed_right_with_enter() {
    let all = ["movie-direct", "tv-mapped-season"];
    let harness = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let id = held_pilot_disc(&harness, [("Making the Show", 0, 1), ("Serenity", 1, 1), ("The Train Job", 1, 2)]);
    let (files, answers) = filed_with_enter(&harness, &id);
    let wanted = [
        "Season 00/Stand-in Pilot (2012) - S00E01 - Making the Show.mkv",
        "Season 01/Stand-in Pilot (2012) - S01E01 - The Train Job.mkv",
        "Season 01/Stand-in Pilot (2012) - S01E11 - Serenity.mkv",
    ];
    assert_eq!(files, wanted);
    assert_eq!(answers, json!([saved_episode(0, 0, 1), saved_episode(1, 1, 11), saved_episode(2, 1, 1)]));
}

/// LO-R8 over the test pipe: `lazymkvctl review JOB` at a terminal on `tv-unknown-feature`, a UHD stand-in whose
/// first title has a 1080-line picture and whose three others are episodes. `1` is typed at the season (the disc's
/// name gives none), then Enter on every line and `y`. The feature's line is asked first, as `not wanted?` with its
/// reason, and Enter on it sends what `n` sends: the job files three episodes and no fourth file, review.json holds
/// the feature as not wanted, and `lazymkvctl status` names the three episodes filed.
#[test]
fn review_over_the_test_pipe_leaves_out_a_feature_with_enter() {
    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season", "tv-unknown-feature"];
    let harness = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let record = fs::read(harness.tools().join("tmdb-tv-answer.json")).unwrap();
    let season = fs::read(harness.tools().join("tmdb-season-answer.json")).unwrap();
    harness.http().answer(&lazymkv_clients::record_url(STAND_IN_SHOW), 200, &record);
    harness.http().answer(&lazymkv_clients::season_url(STAND_IN_SHOW.id, 1), 200, &season);
    let id = common::held(&harness, "movie-direct");
    harness.settle();
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"1\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    let asked = out.rsplit("Each title:").next().unwrap_or("");
    let first = asked.lines().nth(1).unwrap_or("");
    assert!(first.starts_with("title 0 ") && first.ends_with("not wanted?   smaller picture than the other titles"),
            "{out}");
    assert!(!out.contains("This title has no suggestion."), "{out}");
    assert!(out.contains("--answer \"t00-00801 episode=not_wanted\""), "{out}");
    filed(&harness, &id);
    let wanted = [
        format!("{STAND_IN_FOLDER}/Stand-in Show (2011) - S01E01 - First.mkv"),
        format!("{STAND_IN_FOLDER}/Stand-in Show (2011) - S01E02 - Second.mkv"),
        format!("{STAND_IN_FOLDER}/Stand-in Show (2011) - S01E03 - Third.mkv"),
    ];
    assert_eq!(files_below(&harness.shows()), wanted);
    let review = json_of(&fs::read_to_string(harness.job_dir(&id).join("review.json")).unwrap());
    let titles = review["overrides"]["titles"].as_array().cloned().unwrap_or_default();
    assert!(titles.contains(&json!({"title": 0, "role": "ignored"})), "{review}");
    for (title, number) in [(1, 1), (2, 2), (3, 3)] {
        let episode = json!({"title": title, "role": "episodes", "season": 1, "episodes": [number]});
        assert!(titles.contains(&episode), "{title}: {review}");
    }
    let (code, status, err) = ctl(&harness, &["status"], b"");
    assert_eq!((code, err.as_str()), (0, ""));
    let status = json_of(&status);
    let row = status["jobs"].as_array().unwrap().iter().find(|row| row["id"] == id.as_str()).expect("the job's row");
    assert_eq!(row["episodes"], "Stand-in Show (2011), season 1, episodes 1 to 3", "{row}");
}

/// Design part 14 item 3 and part 7.3 over the test pipe: the first disc of `tv-unknown-season` is answered as
/// `review_over_the_test_pipe_answers_a_tv_job` answers it. The season's second disc, which TheDiscDB does not know and
/// whose name finds the same show, is then answered with Enter at the season (the open session's 1) and at the lines of
/// episodes 5, 6-7 and 8, `n` at the 27-minute title, then `y`.
/// The season's eight episodes are filed in six files, and the stored session holds all eight and is closed.
#[test]
fn the_second_disc_answered_with_enter_files_and_closes_the_session() {
    let all = ["movie-direct", "tv-mapped-season", "tv-mapped-season-d2", "tv-unknown-season", "tv-unknown-season-d2"];
    let harness = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let record = fs::read(harness.tools().join("tmdb-tv-answer.json")).unwrap();
    let season = fs::read(harness.tools().join("tmdb-season-answer.json")).unwrap();
    harness.http().answer(&lazymkv_clients::record_url(STAND_IN_SHOW), 200, &record);
    harness.http().answer(&lazymkv_clients::season_url(STAND_IN_SHOW.id, 1), 200, &season);
    let search = fs::read_to_string(harness.tools().join("tmdb-search-show.json")).unwrap();
    harness.miss_disc("stand-in_show_d2", &search);
    let first = common::held(&harness, "movie-direct");
    harness.settle();
    let (code, out, err) = ctl_as(&harness, &["review", first.as_str()], b"1\n\n\n\nn\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    filed(&harness, &first);
    harness.insert("tok1", "stand-in_show_d2");
    let second = format!("{}-1", harness.fingerprint("stand-in_show_d2").to_ascii_lowercase());
    harness.wait("the second job is held", |h| h.state_of(&second) == "NeedsReview");
    harness.settle();
    let (code, out, err) = ctl_as(&harness, &["review", second.as_str()], b"\n\n\n\nn\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("Season?     [Enter = 1]"), "{out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    filed(&harness, &second);
    let named = |code: &str| format!("{STAND_IN_FOLDER}/Stand-in Show (2011) - {code}.mkv");
    let wanted = [
        named("S01E01 - First"),
        named("S01E02-E03"),
        named("S01E04 - Fourth"),
        named("S01E05 - Fifth"),
        named("S01E06-E07"),
        named("S01E08 - Eighth"),
    ];
    assert_eq!(files_below(&harness.shows()), wanted);
    let stored = json_of(&fs::read_to_string(harness.data().join("sessions/900201-s01.json")).unwrap());
    let assigned = stored["assigned"].as_array().unwrap();
    let numbers: Vec<u64> = assigned.iter().map(|entry| entry["episode"].as_u64().unwrap()).collect();
    assert_eq!(numbers, (1..=8).collect::<Vec<u64>>(), "{stored}");
    assert_eq!(stored["closed"], json!(true), "{stored}");
}

/// PU-15 over the test pipe: the season's second disc is put in first. `1` is typed at the season, since none is known,
/// then `4` at the first episode, which asks the sheet again with it; then Enter at each of the four lines and `y`. The
/// disc's titles are filed from episode 4 on.
#[test]
fn a_second_disc_put_in_first_is_asked_for_its_first_episode() {
    let all = ["movie-direct", "tv-mapped-season", "tv-mapped-season-d2", "tv-unknown-season", "tv-unknown-season-d2"];
    let harness = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let record = fs::read(harness.tools().join("tmdb-tv-answer.json")).unwrap();
    let season = fs::read(harness.tools().join("tmdb-season-answer.json")).unwrap();
    harness.http().answer(&lazymkv_clients::record_url(STAND_IN_SHOW), 200, &record);
    harness.http().answer(&lazymkv_clients::season_url(STAND_IN_SHOW.id, 1), 200, &season);
    let search = fs::read_to_string(harness.tools().join("tmdb-search-show.json")).unwrap();
    harness.miss_disc("stand-in_show_d2", &search);
    common::answer_film_result(&harness);
    harness.insert("tok1", "stand-in_show_d2");
    let id = format!("{}-1", harness.fingerprint("stand-in_show_d2").to_ascii_lowercase());
    harness.wait("the job is held", |h| h.state_of(&id) == "NeedsReview");
    harness.settle();
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"1\n4\n\n\n\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.contains("The disc's name says disc 2, and no earlier disc of this season is known."), "{out}");
    assert!(out.contains("First episode on this disc?  Type its number, or Enter"), "{out}");
    assert!(out.contains("and start at episode 4, the first on this disc as you said."), "{out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    filed(&harness, &id);
    let named = |code: &str| format!("{STAND_IN_FOLDER}/Stand-in Show (2011) - {code}.mkv");
    let wanted =
        [named("S01E04 - Fourth"), named("S01E05-E06"), named("S01E07 - Seventh"), named("S01E08 - Eighth")];
    assert_eq!(files_below(&harness.shows()), wanted);
}

/// The answers that the job `id` saved.
fn saved(harness: &Harness, id: &str) -> Value {
    json_of(&fs::read_to_string(harness.job_dir(id).join("review.json")).unwrap())["overrides"].clone()
}

/// The review page's answers, task 8: `lazymkvctl review` asks the questions of `core::review_flow`, and the engine
/// takes the answers of each kind of held disc and files it. A movie is held for its two subtitle tracks, of which the
/// first is dropped. A show's episodes are answered and filed; its three episodes have the same tracks, so their sound
/// is one question, and its answer is saved for each. A movie's disc was copied whole; there Enter at the movie sends
/// it, with the title that is the film (RF-R16).
#[test]
fn the_shared_questions_answer_a_real_engine() {
    let fake_tool = Path::new(env!("CARGO_BIN_EXE_fake-tool"));
    let queued = "Accepted. The job is queued to file; watch it with: lazymkvctl watch\n";

    let harness = engine_over(&["movie-direct", "movie-direct-two-subs"]);
    let id = common::held(&harness, "movie-direct");
    harness.settle();
    let dropped = first_kept_subtitle(&harness, &id);
    file_with_one_subtitle(&harness, &id);
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"d\n\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.ends_with(queued), "{out}");
    filed(&harness, &id);
    let title = harness.record(&id).titles[0].scan_title;
    let subtitles = json!([{"title": title, "stream": dropped, "action": "drop"}]);
    assert_eq!(saved(&harness, &id)["subtitles"], subtitles);
    assert_eq!(remux_subtitle_tracks(&harness).len(), 1);

    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season"];
    let harness = Harness::with_shows(fake_tool, &all, json!({}));
    common::answer_show(&harness);
    common::answer_film_result(&harness);
    let id = common::held(&harness, "movie-direct");
    harness.settle();
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"1\n\n\n\nn\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    filed(&harness, &id);
    harness.settle();
    let files = files_below(&harness.shows());
    // The sheet of the filed show asks the show, the season and the four titles, then the sound of the three episodes
    // as one question.
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str()], b"\n\n\n\n\n\nk\ny\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out.matches("track 1 is:").count(), 1, "{out}");
    assert_eq!(refiling_end(&harness, &id, 1), "Filed", "{:?}", harness.record(&id).message);
    assert_eq!(files_below(&harness.shows()), files);
    let sound = saved(&harness, &id)["audio"].as_array().unwrap().clone();
    let titles: Vec<u64> = sound.iter().map(|entry| entry["title"].as_u64().unwrap()).collect();
    assert_eq!(titles, [0, 1, 2], "{sound:?}");

    let all = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy"];
    let harness = Harness::new(fake_tool, &all, common::copy_only());
    let id = common::held_after_copy(&harness, "movie-direct");
    harness.settle();
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str(), "--all"], b"\nf\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.ends_with("Accepted. The titles are extracted from the copy now.\n"), "{out}");
    filed(&harness, &id);
    let answers = saved(&harness, &id);
    assert_eq!(answers["identity"], json!({"kind": "movie", "id": 900001}), "{answers}");
    assert_eq!(answers["titles"], json!([{"title": 0, "role": "feature"}, {"title": 1, "role": "ignored"}]));
    assert!(harness.library().join(FINAL).is_file());
}

/// The review page's answers, the review of its second half (ruling RF-E40). A movie's disc was copied whole, so the
/// movie is sent with the answers though the user only pressed Enter (RF-R16). lazymkv has its record from when the
/// disc was put in, so the answers are taken while TMDb does not answer. Another movie still needs TMDb, and is
/// refused.
#[test]
fn the_jobs_own_movie_is_taken_while_tmdb_does_not_answer() {
    let fake_tool = Path::new(env!("CARGO_BIN_EXE_fake-tool"));
    let all = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy"];
    let harness = Harness::new(fake_tool, &all, common::copy_only());
    let id = common::held_after_copy(&harness, "movie-direct");
    harness.settle();
    let movie = |id: i64| lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id });
    for number in [900001, 900009] {
        harness.http().fail(&movie(number), lazymkv_clients::TransportError::Timeout);
    }
    let asked = || harness.http().requests().into_iter().filter(|(url, _)| *url == movie(900001)).count();
    let before = asked();

    let title = format!("{} title=feature", harness.record(&id).titles[0].key);
    let other = ["review", id.as_str(), "--all", "--answer", "identity=movie 900009", "--answer", &title, "--yes"];
    let (code, out, err) = ctl_as(&harness, &other, b"", false);
    let silent = "TMDb did not answer (no answer within 10 s), so movie 900009 could not be checked";
    assert_eq!((code, err), (1, format!("lazymkvctl: {silent}; nothing was changed\n")), "{out}");
    assert_eq!(harness.state_of(&id), "NeedsReview");

    let (code, out, err) = ctl_as(&harness, &["review", id.as_str(), "--all"], b"\nf\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.ends_with("Accepted. The titles are extracted from the copy now.\n"), "{out}");
    assert_eq!(asked(), before, "TMDb is not asked for the movie that the job has");
    filed(&harness, &id);
    assert_eq!(saved(&harness, &id)["identity"], json!({"kind": "movie", "id": 900001}));
    assert!(harness.library().join(FINAL).is_file());
}

/// The same where the record came too late for the plan, which took the movie's disc for a show (T44-R12): with the
/// answers the plan is made again, and it reads the record that the job has.
#[test]
fn a_plan_made_again_reads_the_record_of_the_jobs_own_movie() {
    let all = ["movie-direct", "movie-direct-three-alike", "movie-direct-record-late"];
    let harness = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    harness.scan_waits_for_lookups(false);
    let id = common::held(&harness, "movie-direct");
    harness.settle();
    let plan = harness.record(&id).plan.unwrap();
    let own = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
    assert_eq!((plan.kind, plan.identity.tmdb), (Kind::Tv, Some(own)));
    harness.http().fail(&lazymkv_clients::record_url(own), lazymkv_clients::TransportError::Timeout);
    let mut line = vec!["review", id.as_str(), "--answer", "identity=movie 900001"];
    for title in ["t00-00800 title=not_wanted", "t01-00801 title=feature", "t02-00802 title=not_wanted"] {
        line.extend(["--answer", title]);
    }
    line.push("--yes");
    let (code, out, err) = ctl_as(&harness, &line, b"", false);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    filed(&harness, &id);
    assert_eq!(harness.record(&id).plan.unwrap().kind, Kind::Movie);
    assert!(harness.library().join(FINAL).is_file());
}

/// A copied disc is held before its job asks again for a lookup that failed, so the record of the job's own movie can
/// still lack there. With nothing in hand TMDb is asked, as for another movie.
#[test]
fn the_jobs_own_movie_without_its_record_is_asked_for() {
    let fake_tool = Path::new(env!("CARGO_BIN_EXE_fake-tool"));
    let all = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy", "movie-direct-record-late"];
    // The scan waits in vain for the record, so the plan has the search's answer on a slow machine too.
    let harness = Harness::new(fake_tool, &all, common::copy_only());
    let id = common::held_after_copy(&harness, "movie-direct");
    harness.settle();
    let own = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
    assert_eq!(harness.record(&id).plan.and_then(|plan| plan.identity.tmdb), Some(own));
    let url = lazymkv_clients::record_url(own);
    let asked = || harness.http().requests().into_iter().filter(|(sent, _)| *sent == url).count();
    assert_eq!(asked(), 1, "the record has not come yet");
    let (code, out, err) = ctl_as(&harness, &["review", id.as_str(), "--all"], b"\nf\n\n", true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(asked(), 2);
    filed(&harness, &id);
}
