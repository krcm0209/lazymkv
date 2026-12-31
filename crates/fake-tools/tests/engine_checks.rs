//! The checks that a client asks for one at a time, over the in-memory transport (the desktop app's engine part, from
//! task 11 on).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use common::{Client, WAIT};
use lazymkv_clients::{authentication_url, record_url};
use lazymkv_core::check_text::CHECK_ROWS;
use lazymkv_core::decision::Disposition;
use lazymkv_core::ipc::{Notification, Reply};
use lazymkv_core::job::{Event, Failure, FailureClass, Held, NotifyEvent, OutputCause, State, Tool};
use lazymkv_core::plan::Mode;
use lazymkv_core::review::ReviewReason;
use lazymkv_engine::testkit::{ci_factor, Harness, StepScript};
use lazymkv_engine::StepResult;
use lazymkv_platform::{NoReach, Reach, SecretStore};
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

/// The row `makemkv_key` is made with MakeMKV's own, so a check of it helps such a job as well.
#[test]
fn a_check_of_the_key_lets_a_job_that_waits_for_makemkv_go_on() {
    let h = stand_in(&[DISC]);
    let (mut c, _) = opened(&h);
    let tool = h.tools().join(exe_name(Tool::Makemkvcon));
    let aside = tool.with_extension("aside");
    fs::rename(&tool, &aside).unwrap();
    h.insert("tok0", DISC);
    h.deliver();
    let id = c.until_state(None, "AwaitingTool")["id"].as_str().unwrap().to_string();
    fs::rename(&aside, &tool).unwrap();
    let result = checked(&mut c, &["makemkv_key"]);
    assert_eq!((word(&result, "makemkvcon"), word(&result, "makemkv_key")), ("ok", "no_key"));
    c.until_state(Some(&id), "Fingerprinted");
}

// ---- MakeMKV's key (the set-up's plan, SU-R4) ----

/// How often the job came back from its wait for MakeMKV, and how often its disc, the one in the first drive, was
/// scanned.
fn returns_and_scans(h: &Harness, id: &str) -> (usize, usize) {
    returns_and_scans_of(h, id, "disc:0")
}

/// `returns_and_scans` of a job whose disc MakeMKV calls `disc`.
fn returns_and_scans_of(h: &Harness, id: &str, disc: &str) -> (usize, usize) {
    let lines = h.transitions(id);
    let returns = lines.iter().filter(|line| line.event == Some(Event::MakeMkvChanged)).count();
    let scans = h.spawns().iter().filter(|spawn| spawn.args.iter().any(|arg| arg == disc)).count();
    (returns, scans)
}

/// Makes every later drive listing print MakeMKV's message `code` about its key, None for a listing with none.
fn listings_say(h: &Harness, code: Option<u32>) {
    let path = h.tools().join("drive-list.txt");
    let listing = fs::read_to_string(&path).unwrap();
    let (first, rest) = listing.split_once('\n').unwrap();
    let rest: Vec<&str> = rest.lines().filter(|line| !line.contains("Synthetic word about the key")).collect();
    let said = code.map(|code| {
        format!("MSG:{code},0,0,\"Synthetic word about the key\",\"Synthetic word about the key\"\n")
    });
    let listing = format!("{first}\n{}{}\n", said.unwrap_or_default(), rest.join("\n"));
    common::put(&path, listing.as_bytes());
}

/// A disc that MakeMKV refused goes back to its scan when a person presses "Try again" and MakeMKV and its key pass,
/// once each time, though nothing changed. While the listing itself says that something is wrong it stays.
#[test]
fn try_again_wakes_a_disc_that_waits_for_makemkv() {
    let h = stand_in(&[DISC, "movie-direct-licence"]);
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC);
    h.deliver();
    let id = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    h.settle();
    assert_eq!(returns_and_scans(&h, &id), (0, 1));
    for again in 1..=2 {
        c.ok("retry", json!({"job": id}));
        h.wait("the next scan", |h| returns_and_scans(h, &id).1 > again);
        h.settle();
        assert_eq!(h.state_of(&id), "AwaitingMakeMkv", "the scan was refused as before");
        assert_eq!(returns_and_scans(&h, &id), (again, again + 1));
    }

    // The key is refused at the listing. The change of the licence message wakes the disc once, as always, and then
    // neither the hourly look nor a person does.
    listings_say(&h, Some(5052));
    c.ok("retry", json!({"job": id}));
    h.wait("the scan after the change", |h| returns_and_scans(h, &id).1 == 4);
    h.settle();
    assert_eq!(returns_and_scans(&h, &id), (3, 4));
    c.ok("retry", json!({"job": id}));
    h.settle();
    assert_eq!((h.state_of(&id).as_str(), returns_and_scans(&h, &id)), ("AwaitingMakeMkv", (3, 4)));

    // The key was entered, so the message is gone and the key is new: one return, not three.
    listings_say(&h, None);
    h.host().set_app_key("T-made-up");
    c.ok("retry", json!({"job": id}));
    h.wait("the scan with the key", |h| returns_and_scans(h, &id).1 == 5);
    h.settle();
    assert_eq!((h.state_of(&id).as_str(), returns_and_scans(&h, &id)), ("AwaitingMakeMkv", (4, 5)));
    assert!(!h.engine_log().contains("T-made-up"));
}

/// The disc's own scan is the first to see a key that was entered since the last check, and MakeMKV refuses it. The
/// scan ran with that key already, so the news does not send the disc back.
#[test]
fn a_disc_whose_own_scan_sees_a_new_key_is_scanned_once() {
    let h = stand_in(&[DISC, "movie-direct-licence"]);
    let (mut c, _) = opened(&h);
    h.host().set_app_key("T-made-up");
    h.insert("tok0", DISC);
    h.deliver();
    let id = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    h.settle();
    assert_eq!((h.state_of(&id).as_str(), returns_and_scans(&h, &id)), ("AwaitingMakeMkv", (0, 1)));
}

/// The same for a rip: the key is entered during the scan, and the rip's own listing sees it.
#[test]
fn a_disc_whose_own_rip_sees_a_new_key_is_ripped_once() {
    let h = stand_in(&[DISC, "movie-direct-rip-licence"]);
    let (mut c, _) = opened(&h);
    let host = Arc::clone(h.host());
    h.on_spawn(&["info", "disc:0"], move || host.set_app_key("T-made-up"));
    h.insert("tok0", DISC);
    h.deliver();
    let id = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingMakeMkv { return_to: Box::new(State::Ripping) });
    assert_eq!((returns_and_scans(&h, &id).0, common::rips(&h).len()), (0, 1));
}

/// The news that a disc's own scan brings is for the discs that wait already: each goes back to its scan, once.
#[test]
fn a_new_key_that_another_discs_scan_sees_wakes_a_waiting_disc_once() {
    let h = stand_in(&[DISC, "movie-direct-licence"]);
    let list = h.tools().join("drive-list.txt");
    let second = "DRV:1,2,999,12,\"BD-RE SYNTHETIC DRIVE 1.00 SERIAL2\",\"SYNTHETIC_MOVIE\",\"tok1\"";
    let two = fs::read_to_string(&list).unwrap().replace("DRV:1,256,999,0,\"\",\"\",\"\"", second);
    assert!(two.contains(second), "{two}");
    common::put(&list, two.as_bytes());
    let answers = h.tools().join("makemkvcon64.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&answers).unwrap()).unwrap();
    let scan = json!({"args_contain": ["info", "disc:1"], "stdout": "scan.txt"});
    scenario["responses"].as_array_mut().unwrap().push(scan);
    common::put(&answers, &serde_json::to_vec(&scenario).unwrap());

    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC);
    h.deliver();
    let waits = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    h.settle();
    assert_eq!(returns_and_scans(&h, &waits), (0, 1));
    h.host().set_app_key("T-made-up");
    h.insert("tok1", "disc-b");
    h.deliver();
    let sees = common::job_of(&h, "disc-b");
    c.until_state(Some(&sees), "AwaitingMakeMkv");
    h.wait("the scan of the disc that waited", |h| returns_and_scans(h, &waits).1 == 2);
    h.settle();
    assert_eq!((h.state_of(&waits).as_str(), returns_and_scans(&h, &waits)), ("AwaitingMakeMkv", (1, 2)));
    let own = returns_and_scans_of(&h, &sees, "disc:1");
    assert_eq!((h.state_of(&sees).as_str(), own), ("AwaitingMakeMkv", (0, 1)));
}

/// Somebody has MakeMKV open: nothing passes, so the disc waits on.
#[test]
fn try_again_with_makemkv_open_wakes_no_disc() {
    let h = stand_in(&[DISC, "movie-direct-licence"]);
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC);
    h.deliver();
    let id = c.until_state(None, "AwaitingMakeMkv")["id"].as_str().unwrap().to_string();
    h.settle();
    h.host().set_running(vec!["makemkv.exe".to_string()]);
    c.ok("retry", json!({"job": id}));
    h.settle();
    assert_eq!((h.state_of(&id).as_str(), returns_and_scans(&h, &id)), ("AwaitingMakeMkv", (0, 1)));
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
    assert_eq!((word(&result, "movies_root"), word(&result, "ffprobe")), ("ok", "not_checked"));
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

// ---- A value that is only tried (the desktop app's engine part, task 12) ----

/// A made-up share, the name of its login, and that login.
const SHARE: &str = r"\\homeserver\media";
const LOGIN: &str = r"share:\\homeserver\media";
const NAME_AND_HALF: &str = "someone\nright-half";

/// What stands for a key, an address or a password that nobody may see again.
const SENTINEL: &str = "sentinel-5d1e";

/// A folder of the scratch root, not made.
fn beside(h: &Harness, name: &str) -> PathBuf {
    h.staging().parent().unwrap().join(name)
}

/// The answer to a value that is tried.
fn tried(c: &mut Client, name: &str, value: &str) -> Value {
    c.ok("check_value", json!({"name": name, "value": value}))
}

/// The word of that answer, whose row must have the value's name.
fn tried_word(c: &mut Client, name: &str, value: &str) -> String {
    let answer = tried(c, name, value);
    assert_eq!(answer["name"], json!(name));
    answer["code"].as_str().unwrap_or_else(|| panic!("no word in {answer}")).to_string()
}

/// A link at `at` to the folder `target`: on Windows a junction, which needs no right.
fn link(target: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, at).unwrap();
    #[cfg(windows)]
    {
        let made = Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(at).arg(target).output().unwrap();
        assert!(made.status.success(), "mklink /J failed");
    }
}

fn is_empty(dir: &Path) -> bool {
    fs::read_dir(dir).unwrap().next().is_none()
}

#[test]
fn a_folder_is_tried_and_nothing_is_saved() {
    let h = Harness::new_scripted(vec![], settings());
    let films = beside(&h, "films");
    fs::create_dir(&films).unwrap();
    let films_text = films.display().to_string();
    h.shares().set_free(&films_text, 250_000_000_000);
    let saved = || fs::read(h.data().join("settings.json")).unwrap();
    let before = saved();
    let (mut c, _) = opened(&h);
    // Every folder is tried in itself: an empty one stays empty, with no `.lazymkv-partial`.
    for name in ["movies_root", "tv_root", "staging_root", "tuning_root"] {
        let answer = tried(&mut c, name, &films_text);
        assert_eq!((&answer["code"], &answer["ok"]), (&json!("ok"), &json!(true)), "{answer}");
        assert_eq!((&answer["name"], &answer["path"]), (&json!(name), &json!(films_text)));
        assert_eq!(answer["free_bytes"], json!(250_000_000_000u64));
        assert!(is_empty(&films), "{name}: something was left in the folder");
    }
    // Only the work folder warns of little room.
    h.shares().set_free(&films_text, 3_000_000_000);
    assert_eq!(tried_word(&mut c, "movies_root", &films_text), "ok");
    assert_eq!(tried_word(&mut c, "staging_root", &films_text), "little_room");
    // An overview that is owed goes out within a second.
    assert_eq!(c.next_overview_within(Duration::from_millis(1500)), None);
    assert_eq!(c.pushes.len(), 0, "a push came: {:?}", c.pushes);
    assert_eq!(saved(), before);
    assert_eq!(word(&opened(&h).1, "staging_root"), "not_checked", "the self-test took the answer");
}

#[test]
fn each_folder_that_will_not_do_has_its_word() {
    let h = Harness::new_scripted(vec![], settings());
    let (mut c, _) = opened(&h);
    let text = |path: PathBuf| path.display().to_string();
    let missing = beside(&h, "missing");
    let data = h.data().to_path_buf();
    h.puts("inside");
    fs::create_dir(data.join("inside")).unwrap();
    let in_library = h.library().join("work");
    fs::create_dir(&in_library).unwrap();
    let root = h.data().parent().unwrap().to_path_buf();
    for (name, value, code) in [
        ("movies_root", "".to_string(), "not_set"),
        ("movies_root", " ".to_string(), "not_set"),
        ("staging_root", "".to_string(), "not_set"),
        ("movies_root", "Movies".to_string(), "not_a_path"),
        ("staging_root", "D:Movies".to_string(), "not_a_path"),
        ("movies_root", text(missing.clone()), "missing"),
        ("tv_root", text(missing.clone()), "missing"),
        ("staging_root", text(missing.clone()), "missing"),
        ("tuning_root", text(missing.clone()), "missing"),
        ("movies_root", text(data.clone()), "inside_lazymkv"),
        ("staging_root", text(data.join("inside")), "inside_lazymkv"),
        ("movies_root", text(root.clone()), "holds_lazymkv"),
        ("tv_root", text(root.join("program").join("films")), "inside_lazymkv"),
        ("staging_root", text(h.library().join("..").join("..").join("data")), "inside_lazymkv"),
        ("staging_root", text(in_library.clone()), "overlaps"),
    ] {
        let answer = tried(&mut c, name, &value);
        assert_eq!((&answer["code"], &answer["ok"]), (&json!(code), &json!(false)), "{name} {value}: {answer}");
        assert!(!missing.exists(), "{name}: the missing folder was made");
    }
    assert!(is_empty(&in_library) && is_empty(&data.join("inside")));
    // What need not be set passes, as in the self-test.
    for name in ["tv_root", "tuning_root"] {
        let answer = tried(&mut c, name, "");
        assert_eq!((&answer["code"], &answer["ok"]), (&json!("not_set"), &json!(true)), "{answer}");
    }
    let root = format!(r"{SHARE}\movies");
    for (why, code) in [
        (NoReach::NoAnswer, "no_answer"),
        (NoReach::NoShare, "missing"),
        (NoReach::AsksLogin, "asks_login"),
        (NoReach::LoginRefused, "login_refused"),
        (NoReach::LoginBlocked, "login_blocked"),
        (NoReach::OtherLogin, "other_login"),
        (NoReach::NoAccess, "no_access"),
        (NoReach::Other, "failed"),
    ] {
        h.shares().refuse(&root, why);
        let answer = tried(&mut c, "movies_root", &root);
        assert_eq!((&answer["code"], &answer["host"]), (&json!(code), &json!("homeserver")), "{answer}");
    }
}

#[test]
fn a_folder_is_also_judged_by_its_real_place() {
    let h = Harness::new_scripted(vec![], settings());
    let (mut c, _) = opened(&h);
    let root = h.data().parent().unwrap().to_path_buf();
    for (target, word) in [
        (h.data().to_path_buf(), "inside_lazymkv"),
        (root, "holds_lazymkv"),
        (h.library().to_path_buf(), "ok"),
    ] {
        let at = beside(&h, &format!("link-to-{word}"));
        link(&target, &at);
        assert_eq!(tried_word(&mut c, "tv_root", &at.display().to_string()), word);
    }
    let at = beside(&h, "link-to-inside_lazymkv").display().to_string();
    let answer = tried(&mut c, "tv_root", &at);
    assert_eq!(answer["ok"], json!(false));
    let detail = answer["detail"].as_str().unwrap();
    assert!(detail.starts_with(&format!("{at} is really ")), "{detail}");
}

#[test]
fn a_key_an_address_and_a_login_are_tried() {
    let h = Harness::new_scripted(vec![], settings());
    let (mut c, _) = opened(&h);
    let stored = h.secrets().get("tmdb_token");
    let asked = || h.http().requests().iter().filter(|(url, _)| *url == authentication_url()).count();
    let before = asked();
    // TMDb has a short key and a long one, and lazymkv needs the long one.
    assert_eq!(tried_word(&mut c, "tmdb_token", "0123456789abcdef0123456789ABCDEF"), "short_key");
    assert_eq!((tried_word(&mut c, "tmdb_token", ""), asked() - before), ("not_set".to_string(), 0));
    h.http().answer(&authentication_url(), 200, b"{}");
    assert_eq!((tried_word(&mut c, "tmdb_token", "a-long-key"), asked() - before), ("ok".to_string(), 1));
    let (_, headers) = h.http().requests().pop().unwrap();
    assert!(headers.contains(&("Authorization".to_string(), "Bearer a-long-key".to_string())));
    h.http().answer(&authentication_url(), 401, b"{}");
    assert_eq!(tried_word(&mut c, "tmdb_token", "a-long-key"), "key_refused");
    let before = asked();
    assert_eq!(tried_word(&mut c, "tmdb_token", "a-long-\nkey"), "key_refused");
    assert_eq!(asked(), before, "a key with a line break was sent");

    assert_eq!(tried_word(&mut c, "webhook_url", "homeserver/hook"), "not_an_address");
    assert_eq!(tried_word(&mut c, "webhook_url", ""), "not_set");
    assert!(h.http().connects().is_empty());
    h.http().connect_answer("homeserver", 8123, Ok(()));
    for name in ["webhook_url", "ha_webhook_url"] {
        let answer = tried(&mut c, name, "http://homeserver:8123/x");
        assert_eq!((&answer["code"], &answer["host"]), (&json!("ok"), &json!("homeserver")), "{answer}");
    }
    assert_eq!(h.http().connects(), vec![("homeserver".to_string(), 8123); 2]);
    assert!(h.http().posts().is_empty(), "something was posted");

    h.shares().accept_login(SHARE, "someone", "right-half");
    for (value, code, logins) in [
        (NAME_AND_HALF, "ok", 1),
        ("someone\nwrong-half", "login_refused", 2),
        ("someone\r\nright-half", "ok", 3),
        ("", "not_set", 3),
        ("someone", "failed", 3),
    ] {
        let answer = tried(&mut c, LOGIN, value);
        assert_eq!((&answer["code"], &answer["host"]), (&json!(code), &json!("homeserver")), "{answer}");
        assert_eq!(h.shares().logins(), logins, "{code}");
    }
    // A login that did not get in has the reason in one word, and Windows' own text for it.
    for (why, code, detail) in [
        (NoReach::NoAnswer, "no_answer", format!("{SHARE} does not answer")),
        (NoReach::NoShare, "missing", format!("nothing is shared as {SHARE}")),
        (NoReach::LoginRefused, "login_refused", format!("{SHARE} refused this login")),
        (NoReach::LoginBlocked, "login_blocked", format!("{SHARE} refused this login")),
        (NoReach::OtherLogin, "other_login", format!("this session reaches the server of {SHARE} as another user")),
        (NoReach::NoAccess, "no_access", format!("{SHARE} does not let this account in")),
        (NoReach::Other, "failed", format!("{SHARE}: Windows could not use this login")),
    ] {
        h.shares().refuse(SHARE, why);
        let answer = tried(&mut c, LOGIN, NAME_AND_HALF);
        assert_eq!((&answer["code"], &answer["ok"]), (&json!(code), &json!(false)), "{answer}");
        assert_eq!(answer["detail"], json!(format!("{detail}: the fake refused it: {why:?}")), "{code}");
    }
    // Nothing of it is stored, and the folder of the share was not asked for.
    assert_eq!(h.secrets().get("tmdb_token"), stored);
    for name in ["webhook_url", "ha_webhook_url", LOGIN] {
        assert_eq!(h.secrets().get(name), None, "{name}");
    }
    assert_eq!(h.shares().reaches(SHARE), 0);
}

/// What `a_tried_value_is_nowhere` runs as a program of its own: every panic of it is written to standard error, which
/// the test harness would hold back.
#[test]
#[ignore = "a_tried_value_is_nowhere starts it"]
fn tries_a_value_that_nobody_may_see() {
    let h = Harness::new_scripted(vec![], settings());
    // The shares have a limit around every call, as in the real engine, which this test never sees pass.
    h.set_share_limit(Duration::from_secs(3600));
    h.restart();
    let (mut other, (mut c, _)) = (Client::open(&h), opened(&h));
    let folder = beside(&h, SENTINEL).display().to_string();
    let address = format!("http://{SENTINEL}:8123/{SENTINEL}");
    let login = format!("{SENTINEL}\n{SENTINEL}");
    let values = [("tmdb_token", SENTINEL), ("webhook_url", &address), (LOGIN, &login), ("movies_root", &folder)];
    // No answer, an answer, and values of no use.
    for (name, value) in values.into_iter().take(3) {
        let answer = tried(&mut c, name, &value.replace(&format!("//{SENTINEL}"), "//homeserver"));
        assert!(!answer.to_string().contains(SENTINEL), "{answer}");
    }
    h.http().answer(&authentication_url(), 401, b"{}");
    for (name, value) in [("tmdb_token", SENTINEL), ("webhook_url", SENTINEL), (LOGIN, SENTINEL)] {
        let answer = tried(&mut c, name, value);
        assert_eq!(answer["ok"], json!(false));
        assert!(!answer.to_string().contains(SENTINEL), "{answer}");
    }
    // Somebody may have put the value where its name belongs, so a name that is none is not said again.
    for name in ["moon", SENTINEL] {
        let refused = c.err("check_value", json!({"name": name, "value": SENTINEL}));
        assert_eq!(refused, "no value of that name can be checked; the names are staging_root, tuning_root, \
                             movies_root, tv_root, tmdb_token, ha_webhook_url, webhook_url and \
                             share:\\\\server\\share");
    }

    h.http().panic_with_what_comes();
    h.shares().panic_with_what_comes();
    for (name, value) in values {
        let refused = c.err("check_value", json!({"name": name, "value": value}));
        assert_eq!(refused, format!("the check of {name} failed inside lazymkv"));
        assert!(h.engine_log().contains(&refused), "{}", h.engine_log());
    }
    let refused = c.err("make_folder", json!({"path": folder}));
    assert_eq!(refused, "the check of folder failed inside lazymkv");
    // The checks go on.
    assert_eq!(tried_word(&mut c, "tmdb_token", "0123456789abcdef0123456789abcdef"), "short_key");

    for name in ["tmdb_token", "webhook_url", LOGIN] {
        assert!(!h.secrets().get(name).is_some_and(|stored| stored.contains(SENTINEL)), "{name} is stored");
    }
    c.ok("shutdown", json!({"force": false}));
    assert!(c.pushes.is_empty(), "{:?}", c.pushes);
    let (last, news) = c.to_the_end();
    for (told, what) in [
        (format!("{:?}", other.whole_connection()), "what every client is told"),
        (format!("{last:?} {news:?}"), "what the asking client is told"),
        (h.console_text(), "the engine's console"),
    ] {
        assert!(!told.contains(SENTINEL), "{what}: {told}");
    }
    let mut folders = vec![h.data().parent().unwrap().to_path_buf()];
    while let Some(dir) = folders.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            assert!(!path.display().to_string().contains(SENTINEL), "{}", path.display());
            if path.is_dir() {
                folders.push(path);
            } else {
                let held = fs::read(&path).unwrap();
                assert!(!String::from_utf8_lossy(&held).contains(SENTINEL), "{}", path.display());
            }
        }
    }
}

#[test]
fn a_tried_value_is_nowhere() {
    let run = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tries_a_value_that_nobody_may_see", "--ignored", "--nocapture"])
        .output()
        .unwrap();
    let written = format!("{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    assert!(run.status.success() && written.contains("1 passed"), "{written}");
    assert!(!written.contains(SENTINEL), "{written}");
}

#[test]
fn a_share_that_hangs_gives_an_answer_and_holds_nothing() {
    let h = Harness::new_scripted(vec![], settings());
    let root = format!(r"{SHARE}\movies");
    h.set_share_limit(Duration::from_millis(300) * ci_factor());
    h.restart();
    let _held = [h.shares().stall(&root), h.shares().stall(SHARE)];
    let (mut c, _) = opened(&h);
    let hanging = [("movies_root", root.as_str(), root.as_str()), (LOGIN, NAME_AND_HALF, SHARE)];
    for (name, value, _) in hanging {
        let answer = tried(&mut c, name, value);
        assert_eq!((&answer["code"], &answer["host"]), (&json!("no_answer"), &json!("homeserver")), "{answer}");
    }
    let made = c.ok("make_folder", json!({"path": root}));
    assert_eq!((&made["code"], &made["host"]), (&json!("no_answer"), &json!("homeserver")), "{made}");
    assert_eq!(tried_word(&mut c, "tmdb_token", "0123456789abcdef0123456789abcdef"), "short_key");
    // With a limit that this test never sees pass, only the stop can end the wait.
    h.set_share_limit(Duration::from_secs(3600));
    h.restart();
    for (name, value, asked) in hanging {
        let gate = h.shares().stall(asked);
        let (mut c, _) = opened(&h);
        c.send("check_value", json!({"name": name, "value": value}));
        assert!(gate.wait_for_caller(WAIT * ci_factor()), "{name}: the check did not ask the share");
        c.send("shutdown", json!({"force": false}));
        assert!(h.wait_for_exit(WAIT * ci_factor()), "{name}: the engine waited for the share");
        h.restart();
    }
}

/// Someone waits in front of a form for this answer, so it does not wait for a self-test that has not begun.
#[test]
fn a_value_goes_before_the_checks_that_wait() {
    let h = Harness::new_scripted(vec![], settings());
    let gate = h.shares().stall(&h.library().display().to_string());
    let (mut c, _) = opened(&h);
    let running = c.send("run_selftest", json!({"names": ["movies_root"]}));
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the check did not ask for the folder");
    let waiting = c.send("run_selftest", json!({"names": ["tmdb_token"]}));
    let first = c.send("check_value", json!({"name": "webhook_url", "value": ""}));
    let folder = c.send("make_folder", json!({"path": h.library().display().to_string()}));
    let last = c.send("check_value", json!({"name": "webhook_url", "value": "x"}));
    // The owner thread answers in order, so all of them are in the queue when this answer comes.
    c.ok("history", json!({}));
    gate.release();
    // `reply_to` fails on an answer to another request, so this is their order: the values as they came.
    for id in [running, first, folder, last, waiting] {
        assert!(matches!(c.reply_to(id).1, Reply::Ok { .. }), "{id}");
    }
}

#[test]
fn a_folder_is_made_only_beside_others() {
    let h = Harness::new_scripted(vec![], settings());
    let (mut c, _) = opened(&h);
    let mut make = |path: &Path| {
        let answer = c.ok("make_folder", json!({"path": path.display().to_string()}));
        assert_eq!(answer["name"], json!("folder"));
        (answer["code"].as_str().unwrap().to_string(), answer["ok"].as_bool().unwrap())
    };
    let word = |code: &str, ok: bool| (code.to_string(), ok);
    let shows = beside(&h, "series");
    assert_eq!(make(&shows), word("ok", true));
    assert!(shows.is_dir() && is_empty(&shows));
    assert_eq!(make(&shows), word("ok", true), "it is there already");
    assert_eq!(make(&beside(&h, "a").join("b")), word("missing", false));
    assert!(!beside(&h, "a").exists());
    assert_eq!(make(&h.data().join("mine")), word("inside_lazymkv", false));
    assert!(!h.data().join("mine").exists());
    assert_eq!(make(h.data().parent().unwrap()), word("holds_lazymkv", false));
    assert_eq!(make(Path::new("series")), word("not_a_path", false));
    assert_eq!(make(Path::new("")), word("not_set", false));
    fs::write(beside(&h, "file"), "a file").unwrap();
    assert_eq!(make(&beside(&h, "file")), word("failed", false));
    assert_eq!(fs::read_to_string(beside(&h, "file")).unwrap(), "a file");
}

#[test]
fn a_secret_that_the_helper_stored_is_listed() {
    let h = Harness::new_scripted(vec![], settings());
    let (mut c, _) = opened(&h);
    let missing = c.err("secret_stored", json!({"name": LOGIN}));
    assert_eq!(missing, format!("nothing is stored under the name {LOGIN}"));
    h.secrets().set(LOGIN, NAME_AND_HALF).unwrap();
    assert_eq!(c.ok("secret_stored", json!({"name": LOGIN})), Value::Null);
    let set = json!({"set": true, "host": null});
    c.until_overview(|overview| overview["secrets"][LOGIN] == set);
    assert_eq!(c.err("secret_stored", json!({"name": "tmdb"})), "tmdb is not a secret name (design part 9.4)");
    // An address is looked at as `secret_set` looks at it.
    h.secrets().set("webhook_url", SENTINEL).unwrap();
    let refused = c.err("secret_stored", json!({"name": "webhook_url"}));
    assert_eq!(refused, "webhook_url is stored, but the value must be an http or https URL with a host");
    h.secrets().set("webhook_url", "http://homeserver:8123/x").unwrap();
    assert_eq!(c.ok("secret_stored", json!({"name": "webhook_url"})), Value::Null);
}

// ---- The three folders after each start (EP-R24; the desktop app's engine part, task 13) ----

/// The rows of the three folders, in the order in which a message names them.
const FOLDERS: [&str; 3] = ["movies_root", "tv_root", "staging_root"];

/// A harness with the three folders set. `arrange` makes them what they are, then the engine starts again and looks at
/// them.
fn looked_at(arrange: impl FnOnce(&Harness)) -> Harness {
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &[DISC], settings());
    arrange(&h);
    h.check_folders_at_start();
    h.restart();
    h
}

/// Movies and TV shows, as the settings name them.
fn libraries(h: &Harness) -> [String; 2] {
    [h.library().display().to_string(), h.shows().display().to_string()]
}

/// The self-test once every look that was due has ended: checks run one at a time, so this one, which is of no folder,
/// comes after them.
fn after_the_look(c: &mut Client) -> Value {
    checked(c, &["start_at_sign_in"])
}

/// The words of the three folders' rows.
fn folder_words(selftest: &Value) -> [&str; 3] {
    FOLDERS.map(|name| word(selftest, name))
}

/// How often the engine asked for each of the three folders.
fn asked(h: &Harness) -> [usize; 3] {
    let [movies, shows] = libraries(h);
    [movies, shows, h.staging().display().to_string()].map(|root| h.shares().reaches(&root))
}

/// Every message the harness's engines sent. The engine is stopped for it, since a stop waits for the notifier.
fn all_sent(h: &Harness, c: &mut Client) -> Vec<Notification> {
    c.ok("shutdown", json!({"force": false}));
    assert!(h.wait_for_exit(WAIT * ci_factor()), "the engine did not stop");
    h.notifications()
}

#[test]
fn folders_that_open_say_nothing() {
    let h = looked_at(|_| ());
    let (mut c, _) = opened(&h);
    after_the_look(&mut c);
    let (_, selftest) = opened(&h);
    assert_eq!(folder_words(&selftest), ["ok"; 3], "nobody asked for a self-test");
    for name in ["tuning_root", "tmdb_token", "ffmpeg"] {
        assert_eq!(word(&selftest, name), "not_checked", "{name}");
    }
    assert_eq!(selftest["finished_unix"], Value::Null, "it is no whole self-test");
    assert_eq!(h.timers().pending(), [0; 0]);
    assert_eq!(all_sent(&h, &mut c), []);
}

#[test]
fn a_folder_that_stays_closed_gives_one_message() {
    let h = looked_at(|h| libraries(h).iter().for_each(|root| h.shares().refuse(root, NoReach::AsksLogin)));
    set_clock(&h, 1_792_900_000);
    let (mut c, _) = opened(&h);
    assert_eq!(folder_words(&after_the_look(&mut c)), ["asks_login", "asks_login", "ok"]);
    assert_eq!(h.timers().pending(), [2]);
    // A client that comes only now hears nothing of a message sent before.
    let (mut late, _) = opened(&h);
    h.fire_timers();
    let told = "lazymkv can't use the folders for movies and TV shows. This folder asks for a name and a password.";
    assert_eq!(late.next_notice(), json!({
        "event": "folders_closed", "folders": ["movies_root", "tv_root"],
        "job_id": null, "fingerprint": null, "title": null, "drive": null, "message": told,
        "time": 1_792_900_000, "plain": {"about": "lazymkv", "said": told},
    }));
    after_the_look(&mut c);
    assert_eq!(h.timers().pending(), [0; 0], "a third look is due");
    assert_eq!(all_sent(&h, &mut c).len(), 1);
}

/// SP-E6: no disc starts while a folder of lazymkv's own, or one around it, stands in settings.json. Somebody can have
/// written it there by hand, so the message says it, and the look makes nothing in the folder.
#[test]
fn a_saved_folder_that_is_refused_gives_one_message() {
    for (around, code, reason) in [
        (true, "holds_lazymkv", "lazymkv itself is inside this folder. Please choose another one."),
        (false, "inside_lazymkv", "Please choose a folder outside lazymkv's own folder."),
    ] {
        let folder = |h: &Harness| match around {
            true => h.data().parent().unwrap().to_path_buf(),
            false => h.data().join("films"),
        };
        let h = looked_at(|h| {
            h.puts("films");
            fs::create_dir_all(folder(h)).unwrap();
            let path = h.data().join("settings.json");
            let mut stored: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            stored["movies_root"] = json!(folder(h).display().to_string());
            fs::write(&path, stored.to_string()).unwrap();
        });
        let (mut c, _) = opened(&h);
        assert_eq!(folder_words(&after_the_look(&mut c)), [code, "ok", "ok"]);
        assert_eq!(h.timers().pending(), [2]);
        h.fire_timers();
        let notice = c.next_notice();
        assert_eq!(notice["folders"], json!(["movies_root"]));
        assert_eq!(notice["message"], json!(format!("lazymkv can't use the folder for movies. {reason}")));
        assert_eq!(folder_words(&after_the_look(&mut c)), [code, "ok", "ok"]);
        assert_eq!(h.timers().pending(), [0; 0], "{code}: a third look is due");
        assert_eq!(all_sent(&h, &mut c).len(), 1, "{code}");
        assert!(!folder(&h).join(".lazymkv-partial").exists(), "{code}: something was made in the folder");
    }
}

#[test]
fn a_network_that_comes_late_gives_no_message() {
    let h = looked_at(|h| libraries(h).iter().for_each(|root| h.shares().refuse(root, NoReach::NoAnswer)));
    let (mut c, _) = opened(&h);
    assert_eq!(folder_words(&after_the_look(&mut c)), ["no_answer", "no_answer", "ok"]);
    libraries(&h).iter().for_each(|root| h.shares().set_reach(root, Reach::Reachable));
    h.fire_timers();
    let selftest = after_the_look(&mut c);
    assert_eq!((folder_words(&selftest), &selftest["finished_unix"]), (["ok"; 3], &Value::Null));
    assert_eq!(h.timers().pending(), [0; 0]);
    assert_eq!(all_sent(&h, &mut c), []);
}

/// The look takes no disc-phase token.
#[test]
fn a_disc_put_in_right_after_the_start_does_not_wait() {
    let mut gate = None;
    let h = looked_at(|h| gate = Some(h.shares().stall(&h.library().display().to_string())));
    let gate = gate.unwrap();
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the engine did not look at the folder");
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC);
    h.deliver();
    c.until_state(None, "Scanned");
    assert_eq!(folder_words(&opened(&h).1), ["not_checked"; 3], "the look had ended before the scan");
    gate.release();
    assert_eq!(folder_words(&after_the_look(&mut c)), ["ok"; 3]);
}

/// Whoever asked for the folders: the engine by itself, twice, or somebody with a whole self-test.
#[test]
fn a_stop_does_not_wait_for_a_folder_that_hangs() {
    for asks in ["the first look", "the second look", "a whole self-test"] {
        let mut gate = None;
        let h = looked_at(|h| {
            // With a limit that this test never sees pass, only the stop can end the wait.
            h.set_share_limit(Duration::from_secs(3600));
            let movies = &libraries(h)[0];
            match asks {
                "the first look" => gate = Some(h.shares().stall(movies)),
                "the second look" => h.shares().refuse(movies, NoReach::NoAnswer),
                _ => {}
            }
        });
        let (mut c, _) = opened(&h);
        let gate = gate.unwrap_or_else(|| {
            after_the_look(&mut c);
            let gate = h.shares().stall(&libraries(&h)[0]);
            if asks == "the second look" {
                h.fire_timers();
            } else {
                c.send("run_selftest", Value::Null);
            }
            gate
        });
        assert!(gate.wait_for_caller(WAIT * ci_factor()), "{asks}: the engine did not look at the folder");
        c.send("shutdown", json!({"force": false}));
        assert!(h.wait_for_exit(WAIT * ci_factor()), "{asks}: the engine waited for the folder");
        assert_eq!(h.notifications(), [], "{asks}");
    }
}

#[test]
fn an_engine_that_was_never_set_up_checks_nothing() {
    let unset = json!({"staging_root": null, "movies_root": null, "tv_root": null});
    let h = Harness::new_scripted(vec![], unset);
    h.check_folders_at_start();
    h.restart();
    let (mut c, _) = opened(&h);
    let selftest = after_the_look(&mut c);
    for name in FOLDERS.into_iter().chain(["tuning_root", "tmdb_token"]) {
        assert_eq!(word(&selftest, name), "not_checked", "{name}");
    }
    assert_eq!(h.timers().pending(), [0; 0]);
    assert_eq!(all_sent(&h, &mut c), []);
}

/// The second look asks only for the folders that were closed at the first, and the message names only those that are
/// closed still.
#[test]
fn the_second_look_asks_only_for_the_closed_folders() {
    let h = looked_at(|h| libraries(h).iter().for_each(|root| h.shares().refuse(root, NoReach::NoAnswer)));
    let (mut c, _) = opened(&h);
    after_the_look(&mut c);
    let first = asked(&h);
    h.shares().set_reach(&libraries(&h)[1], Reach::Reachable);
    // The work folder closes only now, after the look at it.
    h.shares().refuse(&h.staging().display().to_string(), NoReach::NoAnswer);
    h.fire_timers();
    let notice = c.next_notice();
    assert_eq!(notice["folders"], json!(["movies_root"]));
    let text = "lazymkv can't use the folder for movies. This drive is not there. Is it plugged in?";
    assert_eq!(notice["message"], json!(text));
    assert_eq!(folder_words(&after_the_look(&mut c)), ["no_answer", "ok", "ok"]);
    let second = asked(&h);
    assert!(second[0] > first[0] && second[1] > first[1], "{first:?} {second:?}");
    assert_eq!(second[2], first[2], "the work folder was open at the first look");
}

/// The second look goes by the settings of its own time.
#[test]
fn a_folder_that_was_changed_between_the_looks_is_judged_anew() {
    for (movies, words) in [
        (Some("other movies"), ["ok", "asks_login", "ok"]),
        // Without a folder left to look at, nothing is looked at, not everything.
        (None, ["asks_login", "asks_login", "ok"]),
    ] {
        let h = looked_at(|h| libraries(h).iter().for_each(|root| h.shares().refuse(root, NoReach::AsksLogin)));
        let (mut c, _) = opened(&h);
        after_the_look(&mut c);
        let movies = movies.map(|name| {
            let folder = beside(&h, name);
            fs::create_dir(&folder).unwrap();
            folder.display().to_string()
        });
        c.ok("settings_set", json!({"movies_root": movies, "tv_root": null}));
        h.fire_timers();
        let selftest = after_the_look(&mut c);
        assert_eq!((folder_words(&selftest), word(&selftest, "tmdb_token")), (words, "not_checked"), "{movies:?}");
        assert_eq!(h.timers().pending(), [0; 0]);
        assert_eq!(all_sent(&h, &mut c), [], "{movies:?}");
    }
}

/// The second look is about the folders of its own time, and so is its message: a folder that is changed while the look
/// is at it is not named, and one that is closed still is.
#[test]
fn a_folder_that_was_changed_during_the_second_look_is_not_called_closed() {
    for closed_still in [&[][..], &["tv_root"]] {
        let h = looked_at(|h| libraries(h).iter().for_each(|root| h.shares().refuse(root, NoReach::AsksLogin)));
        let (mut c, _) = opened(&h);
        after_the_look(&mut c);
        let [movies, shows] = libraries(&h);
        if closed_still.is_empty() {
            h.shares().set_reach(&shows, Reach::Reachable);
        }
        let gate = h.shares().stall(&movies);
        h.fire_timers();
        assert!(gate.wait_for_caller(WAIT * ci_factor()), "the second look did not come to the folder");
        let other = beside(&h, "other movies");
        fs::create_dir(&other).unwrap();
        c.ok("settings_set", json!({"movies_root": other.display().to_string()}));
        gate.release();
        assert_eq!(word(&after_the_look(&mut c), "movies_root"), "asks_login", "the look was at the old folder");
        assert_eq!(h.timers().pending(), [0; 0]);
        let named: Vec<NotifyEvent> = all_sent(&h, &mut c).into_iter().map(|sent| sent.event).collect();
        let folders: Vec<String> = closed_still.iter().map(|name| name.to_string()).collect();
        let expected: Vec<NotifyEvent> =
            if folders.is_empty() { vec![] } else { vec![NotifyEvent::FoldersClosed { folders }] };
        assert_eq!(named, expected);
    }
}

/// A forced stop that waits for a step (`quiet_message`): the look that it ends is no reason for a message or for
/// another look, although a folder was found closed before the stop. A second look that comes due then never begins.
#[test]
fn a_forced_stop_ends_the_looks_without_a_message() {
    for looks in ["the first look runs", "the second look runs", "the second look is due"] {
        let mut look = None;
        let h = looked_at(|h| {
            let [movies, shows] = libraries(h);
            h.shares().refuse(&movies, NoReach::NoAnswer);
            if looks == "the first look runs" {
                look = Some(h.shares().stall(&shows));
            } else {
                h.shares().refuse(&shows, NoReach::NoAnswer);
            }
        });
        let (mut c, _) = opened(&h);
        let [movies, shows] = libraries(&h);
        if looks != "the first look runs" {
            after_the_look(&mut c);
        }
        if looks == "the second look runs" {
            look = Some(h.shares().stall(&shows));
            h.fire_timers();
        }
        // The folder for movies comes before the one for TV shows, so its row is done.
        if let Some(look) = &look {
            assert!(look.wait_for_caller(WAIT * ci_factor()), "{looks}: the look did not come to the folder");
        }
        // A step that no stop cancels: the space check of a disc, held at the work folder.
        h.shares().set_reach(&movies, Reach::Reachable);
        let step = h.shares().stall(&h.staging().display().to_string());
        h.insert("tok0", DISC);
        h.deliver();
        c.until_state(None, "Planned");
        assert!(step.wait_for_caller(WAIT * ci_factor()), "{looks}: the space check did not begin");
        let stop = c.send("shutdown", json!({"force": true}));
        // The engine takes one message after the other, so it waits for the step when this answer comes.
        assert_eq!(c.err("history", json!({})), "the engine is stopping (design part 3.8)", "{looks}");
        let asked = h.shares().reaches(&shows);
        if look.is_some() {
            // Time for the end of the look to come while the engine still waits.
            h.settle();
        } else {
            h.fire_timers();
        }
        step.release();
        assert!(matches!(c.reply_to(stop).1, Reply::Ok { .. }), "{looks}: the stop was refused");
        assert!(h.wait_for_exit(WAIT * ci_factor()), "{looks}: the engine did not stop");
        assert_eq!(h.notifications(), [], "{looks}");
        assert_eq!(h.timers().pending(), [0; 0], "{looks}: another look is due");
        assert_eq!(h.shares().reaches(&shows), asked, "{looks}: another look was made");
    }
}

#[test]
fn a_client_that_connects_during_the_look_sees_the_rows_come() {
    let mut gate = None;
    let h = looked_at(|h| gate = Some(h.shares().stall(&h.library().display().to_string())));
    let gate = gate.unwrap();
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "the engine did not look at the folder");
    let (mut c, first) = opened(&h);
    assert_eq!(folder_words(&first), ["not_checked"; 3]);
    gate.release();
    let push = c.push();
    assert_eq!((push.kind.as_str(), folder_words(&push.payload)), ("selftest_result", ["ok"; 3]));
    c.until_overview(|overview| overview["selftest"] == push.payload);
}

// ---- The sentence in a job's summary ----

/// The sentence of the job `id` among `jobs`.
fn sentence_of(jobs: &Value, id: &str) -> Value {
    let found = jobs.as_array().unwrap().iter().find(|job| job["id"] == json!(id));
    found.unwrap_or_else(|| panic!("no {id} in {jobs}"))["sentence"].clone()
}

/// Asserts that the sentence of the job in `update`, the `job_update` of the state it stopped in, is the message of the
/// last notification the job sent, and its parts the notification's, and that a new client finds the sentence in the
/// snapshot. Returns the notification.
fn says_its_message(h: &Harness, update: &Value) -> Notification {
    let id = update["id"].as_str().unwrap();
    h.settle();
    let sent = h.notifications().into_iter().rfind(|sent| sent.job_id.as_deref() == Some(id));
    let sent = sent.unwrap_or_else(|| panic!("{id} sent nothing"));
    assert_eq!(update["sentence"], json!(sent.message), "job_update: {:?}", sent.event);
    assert_eq!(update["plain"], json!(sent.plain.as_ref().expect("the parts of the message")), "{:?}", sent.event);
    let jobs = Client::open(h).snapshot()["jobs"].clone();
    assert_eq!(sentence_of(&jobs, id), json!(sent.message), "snapshot: {:?}", sent.event);
    sent
}

/// Each way a job stops, by a scan that fails with each class, and a job that is filed. The jobs get into their states
/// by themselves; only the steps' results are made up.
#[test]
fn the_sentence_of_a_waiting_held_or_failed_job_is_its_messages_text() {
    let step = |event| StepScript::Result(StepResult { event: Some(event), message: None });
    let failures = FailureClass::ALL.into_iter().flat_map(|class| {
        let causes = [OutputCause::ShareUnreachable, OutputCause::OutOfSpace, OutputCause::WriteError];
        let output: Vec<_> = if class == FailureClass::Output { causes.map(Some).to_vec() } else { vec![None] };
        output.into_iter().map(move |output| Failure { class, output })
    });
    let failures: Vec<Failure> = failures.collect();
    let failed = |failure: &Failure| {
        let message = Some(format!("made up for {}", failure.class.as_str()));
        ("RunScan", StepScript::Result(StepResult { event: Some(Event::ScanFailed { failure: *failure }), message }))
    };
    let gate = |disposition, reasons| Event::DecisionDone { disposition, reasons, has_path: true };
    let mut script: Vec<(&'static str, StepScript)> = failures.iter().map(failed).collect();
    for decided in [gate(Disposition::NeedsReview, vec![]), gate(Disposition::AutoFile, vec![])] {
        script.extend([
            ("RunScan", step(Event::ScanDone)),
            ("Plan", step(Event::PlanDone { mode: Mode::Direct })),
            ("CheckSpace", step(Event::SpaceOk)),
            ("RipTitle", step(Event::TitleRipped)),
            ("VerifyFile", step(Event::TitleVerified { last: true })),
            ("Eject", step(Event::Ejected)),
            ("Probe", step(Event::ProbeDone)),
            ("ExtractSubtitleEvidence", StepScript::Result(StepResult { event: None, message: None })),
            ("MakeMenuMap", StepScript::Result(StepResult { event: None, message: None })),
            ("Decide", step(decided)),
        ]);
    }
    script.extend([
        ("CheckSpace", step(Event::SpaceOk)),
        ("Remux", step(Event::RemuxDone)),
        ("VerifyFile", step(Event::FileVerified)),
        ("File", step(Event::FileDone)),
    ]);
    let h = Harness::new_scripted(script, settings());
    let (mut c, _) = opened(&h);

    let stops = |state: &str| state.starts_with("Awaiting") || ["Failed", "NeedsReview"].contains(&state);
    let mut stopped: Vec<(String, Value)> = Vec::new();
    for at in 0..failures.len() + 2 {
        h.insert(&format!("tok{at}"), &format!("disc-{at}"));
        h.deliver();
        // Every line about the job on its way, to the one of the state it stops in.
        let (state, update) = loop {
            let push = c.push();
            if push.kind != "job_update" {
                continue;
            }
            let state = push.payload["state"]["state"].as_str().unwrap().to_string();
            if stops(&state) {
                break (state, push.payload);
            }
            assert_eq!(push.payload.get("sentence"), Some(&Value::Null), "{state}");
            if state == "Filed" {
                break (state, push.payload);
            }
        };
        if state != "Filed" {
            says_its_message(&h, &update);
        }
        stopped.push((state, update));
    }

    let mut states: Vec<&str> = stopped.iter().map(|(state, _)| state.as_str()).collect();
    states.sort();
    states.dedup();
    let all = ["AwaitingLookup", "AwaitingMakeMkv", "AwaitingNetwork", "AwaitingShare", "AwaitingSpace", "AwaitingTool",
        "Failed", "Filed", "NeedsReview"];
    assert_eq!(states, all, "a state in which a job stops was not reached");
    // A new client, and one after the engine's next start, read the same of every job. `history` has the finished ones.
    for restarted in [false, true] {
        if restarted {
            h.restart();
        }
        let mut c = Client::open(&h);
        let (snapshot, history) = (c.snapshot(), c.ok("history", json!({})));
        for (state, update) in &stopped {
            let id = update["id"].as_str().unwrap();
            assert_eq!(sentence_of(&snapshot["jobs"], id), update["sentence"], "{state}, restarted: {restarted}");
            if ["Failed", "Filed"].contains(&state.as_str()) {
                assert_eq!(sentence_of(&history, id), update["sentence"], "{state}, restarted: {restarted}");
            }
        }
    }
}

/// A held job's reasons come from its record, which has no list of what the message said: at the gate from the titles'
/// decisions, after a copy from the plan too. Each job here comes to its hold by itself.
#[test]
fn a_held_jobs_sentence_has_the_reasons_of_its_message() {
    let tool = Path::new(env!("CARGO_BIN_EXE_fake-tool"));
    let taken = |h: &Harness| {
        let target = h.library().join(common::FINAL);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, b"already here").unwrap();
    };
    let gate = Held::DispositionGate;
    type Arrange<'a> = &'a dyn Fn(&Harness);
    let copied = [DISC, "movie-direct-copy-plan", "movie-direct-copy", "movie-direct-copy-hash"];
    let cases: [(&str, &[&str], Value, Arrange, Held, &[ReviewReason]); 6] = [
        ("two reasons at the gate", &[DISC, "movie-direct-two-subs"], settings(), &taken, gate,
            &[ReviewReason::SubtitleAmbiguous, ReviewReason::PathCollision]),
        ("a film nobody knows", &[DISC, "movie-direct-no-identity"], settings(), &|_| (), gate,
            &[ReviewReason::IdentityUnknown]),
        ("half a film", &[DISC, "movie-direct-main-playlist"], settings(), &|h| {
            h.http().answer(&record_url(common::FILM), 200, &common::film_of(h, 179));
            common::skip_the_scenarios_film(h);
        }, gate, &[ReviewReason::FilmTooShort]),
        ("a file that came at the last moment", &[DISC], settings(), &|h| {
            let target = h.library().join(common::FINAL);
            h.on_spawn(&common::FILE_HEADER, move || {
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::write(&target, b"late").unwrap();
            });
        }, gate, &[ReviewReason::PathCollision]),
        ("after a copy", &copied[..3], common::copy_only(), &|_| (), Held::AfterCopy,
            &[ReviewReason::MultipleFeatures]),
        ("after a copy with damage", &copied, common::copy_only(), &|_| (), Held::AfterCopy,
            &[ReviewReason::MultipleFeatures, ReviewReason::CopyHashErrors]),
    ];
    for (name, scenarios, settings, arrange, held, expected) in cases {
        let h = Harness::new(tool, scenarios, settings);
        arrange(&h);
        let (mut c, _) = opened(&h);
        h.insert("tok0", DISC);
        h.deliver();
        let update = c.until_state(None, "NeedsReview");
        let id = update["id"].as_str().unwrap();
        assert_eq!(h.record(id).state, State::NeedsReview { held }, "{name}");
        let sent = says_its_message(&h, &update);
        assert_eq!(sent.event, NotifyEvent::NeedsReview { reasons: expected.to_vec() }, "{name}");
        h.restart();
        let jobs = Client::open(&h).snapshot()["jobs"].clone();
        assert_eq!(sentence_of(&jobs, id), json!(sent.message), "{name}, after a restart");
    }
}

/// A job that waits for a lookup asks again each hour. When it then waits for another reason, its sentence says so,
/// and nobody gets a message for that.
#[test]
fn the_sentence_follows_a_lookup_that_waits_for_another_reason() {
    let h = stand_in(&[DISC, "movie-direct-lookup-partial"]);
    h.scan_waits_for_lookups(false);
    let (mut c, _) = opened(&h);
    h.insert("tok0", DISC);
    h.deliver();
    let first = c.until_state(None, "AwaitingLookup");
    let id = first["id"].as_str().unwrap();
    let said = says_its_message(&h, &first).message;
    assert!(said.contains("dischash: "), "{said}");
    let sent = h.notifications();
    // A client that has none of the first round's lines still to read.
    let (mut c, _) = opened(&h);
    h.fire_timers();
    let second = c.until_state(Some(id), "AwaitingLookup");
    let now = second["sentence"].as_str().unwrap();
    // TheDiscDB answered in the second round, and TMDb did not.
    assert!(now.contains("Details: ") && !now.contains("dischash: "), "{now}");
    h.settle();
    assert_eq!(h.notifications(), sent, "a message was sent about it");
    assert_eq!(sentence_of(&Client::open(&h).snapshot()["jobs"], id), second["sentence"]);
}
