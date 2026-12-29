//! The checks that a client asks for one at a time, over the in-memory transport (the desktop app's engine part, from
//! task 11 on).

mod common;

use std::fs;
use std::path::Path;

use common::{Client, WAIT};
use lazymkv_clients::authentication_url;
use lazymkv_core::check_text::CHECK_ROWS;
use lazymkv_core::ipc::Reply;
use lazymkv_core::job::Tool;
use lazymkv_engine::testkit::{ci_factor, Harness};
use lazymkv_platform::NoReach;
use lazymkv_tools::exe_name;
use serde_json::{json, Value};

/// A disc name `Harness::insert` builds a synthetic volume for.
const DISC: &str = "movie-direct";

fn settings() -> Value {
    json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1})
}

fn stand_in(scenarios: &[&str]) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings())
}

/// A client that has read its snapshot, and the self-test in it.
fn opened(h: &Harness) -> (Client, Value) {
    let mut client = Client::open(h);
    let snapshot = client.snapshot();
    (client, snapshot["selftest"].clone())
}

/// A check of the rows `names`, and its answer.
fn checked(c: &mut Client, names: &[&str]) -> Value {
    c.ok("run_selftest", json!({ "names": names }))
}

fn row<'a>(selftest: &'a Value, name: &str) -> &'a Value {
    let rows = selftest["checks"].as_array().unwrap_or_else(|| panic!("no checks in {selftest}"));
    rows.iter().find(|row| row["name"] == json!(name)).unwrap_or_else(|| panic!("no {name} in {selftest}"))
}

/// The word of the row `name`.
fn word<'a>(selftest: &'a Value, name: &str) -> &'a str {
    row(selftest, name)["code"].as_str().unwrap_or_else(|| panic!("no word for {name} in {selftest}"))
}

/// `selftest` with the row `name` as `other` has it.
fn with_row(selftest: &Value, name: &str, other: &Value) -> Value {
    let mut changed = selftest.clone();
    for check in changed["checks"].as_array_mut().unwrap() {
        if check["name"] == json!(name) {
            *check = row(other, name).clone();
        }
    }
    changed
}

/// Sets the host's clock.
fn set_clock(h: &Harness, unix: u64) {
    h.host().set_now_ms(unix * 1000);
}

// ---- Some rows only (EP-R19) ----

#[test]
fn one_row_is_checked_and_the_others_stay() {
    let h = stand_in(&[DISC]);
    h.http().answer(&authentication_url(), 200, b"{}");
    let ((mut c, _), (mut other, _)) = (opened(&h), opened(&h));
    let whole = c.ok("run_selftest", Value::Null);
    assert_eq!((word(&whole, "tmdb_token"), word(&whole, "ffmpeg")), ("ok", "ok"));
    // Now TMDb refuses the key, ffmpeg is gone and the clock goes on.
    h.http().answer(&authentication_url(), 401, b"{}");
    let ffmpeg = h.tools().join(exe_name(Tool::Ffmpeg));
    fs::rename(&ffmpeg, ffmpeg.with_extension("aside")).unwrap();
    set_clock(&h, 1_792_900_000);
    let programs = h.spawns().len();
    let one = checked(&mut c, &["tmdb_token"]);
    assert_eq!(word(&one, "tmdb_token"), "key_refused");
    assert_eq!(one, with_row(&whole, "tmdb_token", &one), "another row or the end of the whole check changed");
    assert_eq!(h.spawns().len(), programs, "a program ran: {:?}", h.spawns().last());
    // Every client hears of it, and the next check keeps this one's row.
    other.until_overview(|overview| overview["selftest"] == one);
    let two = checked(&mut c, &["ffmpeg"]);
    assert_eq!((word(&two, "ffmpeg"), word(&two, "tmdb_token")), ("failed", "key_refused"));
    assert_eq!(two, with_row(&one, "ffmpeg", &two));
}

#[test]
fn an_unknown_row_is_refused() {
    let h = Harness::new_scripted(vec![], settings());
    let (mut c, _) = opened(&h);
    let refused = c.err("run_selftest", json!({"names": ["tmdb_token", "moon", "sun"]}));
    assert_eq!(refused, "the self-test has no row \"moon\"");
    // Checks run one at a time, so what the refused request had started would have ended before this one.
    let next = checked(&mut c, &["start_at_sign_in"]);
    assert_eq!((word(&next, "tmdb_token"), word(&next, "start_at_sign_in")), ("not_checked", "ok"));
    assert!(h.http().requests().iter().all(|(url, _)| *url != authentication_url()), "TMDb was asked");
}

#[test]
fn the_end_of_a_whole_selftest_is_kept() {
    let h = Harness::new_scripted(vec![], settings());
    let (mut c, first) = opened(&h);
    assert_eq!(first["finished_unix"], Value::Null);
    set_clock(&h, 1_792_900_000);
    assert_eq!(checked(&mut c, &["tmdb_token"])["finished_unix"], Value::Null, "no whole one ran yet");
    assert_eq!(c.ok("run_selftest", Value::Null)["finished_unix"], json!(1_792_900_000));
    assert_eq!(opened(&h).1["finished_unix"], json!(1_792_900_000), "a new client reads it");
    set_clock(&h, 1_792_900_060);
    for names in [&["tmdb_token"][..], &CHECK_ROWS] {
        assert_eq!(checked(&mut c, names)["finished_unix"], json!(1_792_900_000), "{names:?}");
    }
    assert_eq!(checked(&mut c, &[])["finished_unix"], json!(1_792_900_060), "an empty list means all");
}

/// Two folders of one share ask it once, whatever the order of the names, and a name that comes twice counts once.
#[test]
fn two_named_folders_of_a_share_that_does_not_answer_ask_it_once() {
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &[DISC], settings());
    let (movies, shows) = (h.library().display().to_string(), h.shows().display().to_string());
    h.shares().same_volume(&movies, &shows);
    for root in [&movies, &shows] {
        h.shares().refuse(root, NoReach::NoAnswer);
    }
    let (mut c, _) = opened(&h);
    let asked = || h.shares().reaches(&movies) + h.shares().reaches(&shows);
    let before = asked();
    let result = checked(&mut c, &["tv_root", "movies_root", "tv_root"]);
    assert_eq!((word(&result, "movies_root"), word(&result, "tv_root")), ("no_answer", "no_answer"));
    assert_eq!(asked() - before, 1);
    let rows: Vec<&str> =
        result["checks"].as_array().unwrap().iter().map(|row| row["name"].as_str().unwrap()).collect();
    assert_eq!(rows, CHECK_ROWS);
}

/// A check that waited in the queue starts from the rows as they are when it runs, not as they were when it was asked.
#[test]
fn a_check_that_waited_keeps_the_rows_of_the_one_before() {
    let h = Harness::new_scripted(vec![], settings());
    h.http().answer(&authentication_url(), 200, b"{}");
    let gate = h.shares().stall(&h.library().display().to_string());
    let (mut c, _) = opened(&h);
    let folder = c.send("run_selftest", json!({"names": ["movies_root"]}));
    let key = c.send("run_selftest", json!({"names": ["tmdb_token"]}));
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the check did not ask for the folder");
    // The owner thread answers in order, so the second check is in the queue when this answer comes.
    c.ok("history", json!({}));
    gate.release();
    let mut answer = |id| {
        let Reply::Ok { result, .. } = c.reply_to(id).1 else { panic!("the check was refused") };
        (word(&result, "movies_root").to_string(), word(&result, "tmdb_token").to_string())
    };
    assert_eq!(answer(folder), ("ok".to_string(), "not_checked".to_string()));
    assert_eq!(answer(key), ("ok".to_string(), "ok".to_string()));
}

// ---- MakeMKV's listing and the disc-phase token ----

/// `drive` needs MakeMKV's listing, which is observed as every one is, and `makemkvcon` runs it too; each changes its
/// own row only.
#[test]
fn the_drive_row_lists_the_drives_and_leaves_makemkvs_row() {
    let h = stand_in(&[DISC]);
    h.host().set_optical_drives(&["tok0"]);
    let (mut c, first) = opened(&h);
    let recorded = || -> Value {
        serde_json::from_slice(&fs::read(h.data().join("selftest/makemkv-check.json")).unwrap()).unwrap()
    };
    assert_eq!(recorded()["version"], json!("2.0.0"));
    let list = h.tools().join("drive-list.txt");
    let newer = fs::read_to_string(&list).unwrap().replace("v2.0.0", "v2.0.1");
    fs::write(&list, newer).unwrap();
    let drive = checked(&mut c, &["drive"]);
    assert_eq!((word(&drive, "drive"), &row(&drive, "drive")["found"]), ("ok", &json!("tok0")));
    assert_eq!(drive, with_row(&first, "drive", &drive));
    assert_eq!(recorded()["version"], json!("2.0.1"));
    let makemkv = checked(&mut c, &["makemkvcon"]);
    assert_eq!(row(&makemkv, "makemkvcon")["version"], json!("2.0.1"));
    assert_eq!(makemkv, with_row(&drive, "makemkvcon", &makemkv));
}

/// A job that waits for a missing MakeMKV goes on after a check of the row `makemkvcon`, not after one of `drive`.
#[test]
fn a_check_of_makemkv_alone_lets_a_waiting_job_go_on() {
    let h = stand_in(&[DISC]);
    let (mut c, _) = opened(&h);
    let tool = h.tools().join(exe_name(Tool::Makemkvcon));
    let aside = tool.with_extension("aside");
    fs::rename(&tool, &aside).unwrap();
    h.insert("tok0", DISC);
    h.deliver();
    let id = c.until_state(None, "AwaitingTool")["id"].as_str().unwrap().to_string();
    fs::rename(&aside, &tool).unwrap();
    checked(&mut c, &["drive"]);
    // The owner thread answers in order, so what the check delivered is done when this answer comes.
    c.ok("history", json!({}));
    assert_eq!(h.state_of(&id), "AwaitingTool");
    checked(&mut c, &["makemkvcon"]);
    c.until_state(Some(&id), "Fingerprinted");
}

/// A check that does not list the drives takes no disc-phase token, so a disc need not wait until it ends.
#[test]
fn a_disc_does_not_wait_for_a_check_that_hangs() {
    let h = stand_in(&[DISC]);
    let gate = h.shares().stall(&h.library().display().to_string());
    let (mut c, _) = opened(&h);
    let check = c.send("run_selftest", json!({"names": ["movies_root"]}));
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the check did not ask for the folder");
    h.insert("tok0", DISC);
    h.deliver();
    // An answer of the check would end this read, so it still hangs when the scan is done.
    c.until_state(None, "Scanned");
    gate.release();
    let Reply::Ok { result, .. } = c.reply_to(check).1 else { panic!("the check was refused") };
    assert_eq!((word(&result, "movies_root"), word(&result, "mkvmerge")), ("ok", "not_checked"));
}

#[test]
fn a_row_can_be_checked_while_a_disc_is_ripped() {
    let h = stand_in(&[DISC, "movie-direct-hang"]);
    let (mut c, first) = opened(&h);
    h.insert("tok0", DISC);
    h.deliver();
    let id = c.until_state(None, "Ripping")["id"].as_str().unwrap().to_string();
    let result = checked(&mut c, &["movies_root"]);
    assert_eq!(word(&result, "movies_root"), "ok");
    assert_eq!(result, with_row(&first, "movies_root", &result), "MakeMKV's row is as before and not busy");
    assert_eq!(h.state_of(&id), "Ripping");
    c.ok("cancel", json!({"job": id}));
}
