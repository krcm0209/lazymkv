//! Whole jobs whose library already has a folder that looks like the disc's film or show (the library folders plan,
//! LF-R1 to LF-R15): the one with the same ID is used, another is asked about, and a replay builds the same path.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{files_under, logged_state, stopped_after, wait_filed, Client, FINAL};
use lazymkv_clients::record_url;
use lazymkv_core::ipc::{Reply, CANCELLED};
use lazymkv_core::job::{Event, FailureClass, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{self, ReviewDoc};
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::Harness;
use lazymkv_platform::Reach;
use serde_json::{json, Value};

const KEY: &str = "t00-00800";

/// The folder that the namer gives the film of `movie-direct`.
const NAMERS: &str = "Synthetic Movie (2001) {tmdb-900001}";
/// The film's folder as a person makes it.
const BY_HAND: &str = "Synthetic Movie (2001)";
/// What the folder of the film is called once it no longer looks like the film.
const RENAMED: &str = "Watched already";

/// The bytes of the stand-in remux's file.
const FILM: &[u8] = b"lazymkv-test-mkv";

fn fake_tool() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_fake-tool"))
}

/// movie-direct with `variants`, and `folders` in the Movies folder before any disc is in.
fn movies_with(variants: &[&str], folders: &[&str]) -> Harness {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let h = Harness::new(fake_tool(), &[&["movie-direct"], variants].concat(), settings);
    for folder in folders {
        fs::create_dir(h.library().join(folder)).unwrap();
    }
    h
}

/// Puts movie-direct in and waits until its first decision has held, filed or failed it: the job's ID and that state.
fn first_stop(h: &Harness) -> (String, String) {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    let state = stopped_after(h, &id, 1);
    h.settle();
    (id, state)
}

/// The ID of the job of movie-direct, which is held for `folder_found` alone.
fn held_for_the_folder(h: &Harness) -> String {
    let (id, state) = first_stop(h);
    assert_eq!(state, "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(common::decided_reasons(h, &id), [[ReviewReason::FolderFound]]);
    id
}

fn approve(h: &Harness, id: &str, overrides: Value) {
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
}

/// Approves with the answer that the folder `name` is the one.
fn approve_using(h: &Harness, id: &str, name: &str) {
    approve(h, id, json!({"folder": {"use": name}}));
}

/// The names in the Movies folder, without the one for partial files.
fn movies(h: &Harness) -> BTreeSet<String> {
    names_in(h.library())
}

fn names_in(folder: &Path) -> BTreeSet<String> {
    let names = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name != ".lazymkv-partial").collect()
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// `<library>/<folder>/<folder> - 1080p.mkv`.
fn film_in(h: &Harness, folder: &str) -> PathBuf {
    h.library().join(folder).join(format!("{folder} - 1080p.mkv"))
}

/// The job's `folder.json`; null when it has none.
fn folder_json(h: &Harness, id: &str) -> Value {
    fs::read(h.job_dir(id).join("folder.json")).map_or(Value::Null, |bytes| serde_json::from_slice(&bytes).unwrap())
}

/// What the job.log lines that begin with `library folder: ` say after that, without the time of a listing.
fn said(h: &Harness, id: &str) -> Vec<String> {
    let log = fs::read_to_string(h.job_dir(id).join("job.log")).unwrap();
    let said = log.lines().filter_map(|line| line.split_once("library folder: "));
    let without_time = |line: &str| match (line.split_once(" read in "), line.split_once(" s, ")) {
        (Some((before, _)), Some((_, after))) => format!("{before} read, {after}"),
        _ => line.to_string(),
    };
    said.map(|(_, line)| without_time(line)).collect()
}

fn library_text(h: &Harness) -> String {
    h.library().to_str().unwrap().to_string()
}

/// A film of which the library has no folder is filed as before, after one listing, and nothing of it is kept.
#[test]
fn a_film_with_no_other_folder_files_as_before() {
    let h = movies_with(&[], &["Another Film (1999)"]);
    let (id, state) = first_stop(&h);
    assert_eq!(state, "Filed", "{:?}", h.record(&id).message);
    assert_eq!(h.job_ids(), [id.clone()]);
    assert_eq!(fs::read(h.library().join(FINAL)).unwrap(), FILM);
    assert_eq!(movies(&h), set(&["Another Film (1999)", NAMERS]));
    assert_eq!(folder_json(&h, &id), Value::Null);
    assert_eq!(h.shares().listings(&library_text(&h)), 1);
    assert_eq!(said(&h, &id), ["1 folder name read, 0 look like this one"]);
}

/// The one folder with the film's ID is used, whatever it is called, and the file is named after it (LF-R4, LF-R9).
#[test]
fn a_folder_with_the_same_id_is_used_without_a_question() {
    let folder = "Old Name (2001) {tmdb-900001}";
    let h = movies_with(&[], &[folder]);
    let (id, state) = first_stop(&h);
    assert_eq!(state, "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(film_in(&h, folder)).unwrap(), FILM);
    assert_eq!(movies(&h), set(&[folder]));
    assert_eq!(
        folder_json(&h, &id),
        json!({"format": "lazymkv folder v1", "identity": {"kind": "movie", "id": 900001}, "using": folder,
               "how": "id", "found": [{"name": folder}], "open": false})
    );
    assert_eq!(said(&h, &id), ["1 folder name read, 1 looks like this one", &format!("{folder} (the same ID)")]);
}

/// A folder with the film's title alone holds a job that would file itself, and the answer files it there (LF-R6).
#[test]
fn a_folder_with_the_same_title_holds_a_job_that_would_file_itself() {
    let h = movies_with(&[], &[BY_HAND]);
    let id = held_for_the_folder(&h);
    assert_eq!(movies(&h), set(&[BY_HAND]));
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    assert_eq!(PathBuf::from(decision.path.unwrap().path), h.library().join(FINAL), "the namer's own until then");
    assert_eq!((&folder_json(&h, &id)["open"], &folder_json(&h, &id)["using"]), (&json!(true), &Value::Null));

    approve_using(&h, &id, BY_HAND);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(fs::read(film_in(&h, BY_HAND)).unwrap(), FILM);
    assert_eq!(movies(&h), set(&[BY_HAND]), "no second folder");
    let kept = folder_json(&h, &id);
    assert_eq!((&kept["using"], &kept["how"], &kept["open"]), (&json!(BY_HAND), &json!("answer"), &json!(false)));
    assert_eq!(kept["found"], json!([{"name": BY_HAND}]), "the list stays after the answer");
    assert_eq!(h.shares().listings(&library_text(&h)), 1, "an answer lists nothing");
    let lines = ["1 folder name read, 1 looks like this one", &format!("{BY_HAND} (your answer)")];
    assert_eq!(said(&h, &id), lines);
}

#[test]
fn an_answer_new_makes_the_folder() {
    let h = movies_with(&[], &[BY_HAND]);
    let id = held_for_the_folder(&h);
    approve(&h, &id, json!({"folder": "new"}));
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(fs::read(h.library().join(FINAL)).unwrap(), FILM);
    assert_eq!(movies(&h), set(&[BY_HAND, NAMERS]));
    assert!(names_in(&h.library().join(BY_HAND)).is_empty());
    let kept = folder_json(&h, &id);
    assert_eq!((&kept["using"], &kept["open"]), (&Value::Null, &json!(false)));
    assert_eq!(kept["found"], json!([{"name": BY_HAND}]));
}

/// An approval that does not say which folder holds the job again: filing it would make the second folder (LF-R6).
#[test]
fn an_approval_without_the_answer_holds_again() {
    let h = movies_with(&[], &[BY_HAND]);
    let id = held_for_the_folder(&h);
    approve(&h, &id, json!({}));
    assert_eq!(stopped_after(&h, &id, 2), "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(common::decided_reasons(&h, &id), [[ReviewReason::FolderFound], [ReviewReason::FolderFound]]);
    assert_eq!(movies(&h), set(&[BY_HAND]));
}

/// LF-R15: once nothing looks like the film any more there is no question, and the file of the earlier one goes.
#[test]
fn a_question_that_fell_away_leaves_no_file() {
    let h = movies_with(&[], &[BY_HAND]);
    let id = held_for_the_folder(&h);
    fs::rename(h.library().join(BY_HAND), h.library().join(RENAMED)).unwrap();
    approve(&h, &id, json!({}));
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(movies(&h), set(&[RENAMED, NAMERS]));
    assert_eq!(folder_json(&h, &id), Value::Null);
}

/// A file of remembered folders or a folder.json that does not read is one line in job.log each time, and no more.
#[test]
fn a_file_that_does_not_read_is_a_line_and_the_look_goes_on() {
    let h = movies_with(&[], &[BY_HAND]);
    let remembered = h.data().join("folders.json");
    fs::write(&remembered, "{").unwrap();
    let id = held_for_the_folder(&h);
    fs::write(h.job_dir(&id).join("folder.json"), "{").unwrap();
    approve_using(&h, &id, BY_HAND);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(fs::read(film_in(&h, BY_HAND)).unwrap(), FILM);
    assert_eq!(folder_json(&h, &id)["using"], BY_HAND);
    assert_eq!(fs::read_to_string(&remembered).unwrap(), "{");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let lines: Vec<&str> = log.lines().filter(|line| line.contains("folders: ")).collect();
    let of = |name: &str| lines.iter().filter(|line| line.contains(name)).count();
    assert_eq!((lines.len(), of("folders.json"), of("folder.json")), (3, 2, 1), "{lines:?}");
}

/// Review Focus 3: the folder is renamed before the answer is used, so the job asks again and makes neither folder.
#[test]
fn a_folder_renamed_after_the_answer_is_asked_about_again() {
    let h = movies_with(&[], &[BY_HAND]);
    let id = held_for_the_folder(&h);
    fs::rename(h.library().join(BY_HAND), h.library().join(RENAMED)).unwrap();
    approve_using(&h, &id, BY_HAND);
    assert_eq!(stopped_after(&h, &id, 2), "NeedsReview", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(common::decided_reasons(&h, &id)[1], [ReviewReason::FolderFound]);
    let kept = folder_json(&h, &id);
    assert_eq!((&kept["gone"], &kept["open"], &kept["using"]), (&json!(BY_HAND), &json!(true), &Value::Null));
    assert_eq!(kept.get("found"), None, "nothing looks like the film any more");
    assert_eq!(movies(&h), set(&[RENAMED]));
    let lines = said(&h, &id);
    let gone = format!("{BY_HAND} is not there any more");
    assert_eq!(lines[1..], [gone.as_str(), "1 folder name read, 0 look like this one"]);
}

/// A second folder that looks like the film.
const NO_YEAR: &str = "Synthetic Movie";

/// Whether File held the job for `folder_found` alone.
fn held_at_filing(h: &Harness, id: &str) -> bool {
    let held = Event::FileCollided { reasons: vec![ReviewReason::FolderFound] };
    h.transitions(id).iter().any(|line| line.event.as_ref() == Some(&held)) && logged_state(h, id) == "NeedsReview"
}

/// Waits until File has held the job for `folder_found`, and fails the test when the job is filed or fails.
fn wait_held_at_filing(h: &Harness, id: &str) {
    h.wait("the job is held at filing", |h| {
        assert!(!["Filed", "Failed"].contains(&logged_state(h, id).as_str()), "{:?}", h.record(id).message);
        held_at_filing(h, id)
    });
    h.settle();
}

/// Review Focus 3: the folder is renamed while the film is remuxed. File makes no picked folder, so the job is held as
/// for a collision, its partial file is deleted, and the next answer files it (LF-R11).
#[test]
fn a_folder_renamed_during_the_remux_is_asked_about_again() {
    let h = movies_with(&[], &[BY_HAND, NO_YEAR]);
    let id = held_for_the_folder(&h);
    let (from, to) = (h.library().join(BY_HAND), h.library().join(RENAMED));
    h.on_spawn(&["-J", ".partial"], move || fs::rename(&from, &to).unwrap());
    approve_using(&h, &id, BY_HAND);
    wait_held_at_filing(&h, &id);
    let record = h.record(&id);
    assert_eq!(record.titles[0].decision.as_ref().unwrap().reviews, [ReviewReason::FolderFound]);
    assert!(record.collisions.is_empty(), "nothing is at the final path: {:?}", record.collisions);
    assert!(partial_files(&h).is_empty());
    assert_eq!(movies(&h), set(&[RENAMED, NO_YEAR]));
    let kept = folder_json(&h, &id);
    assert_eq!((&kept["gone"], &kept["open"], &kept["using"]), (&json!(BY_HAND), &json!(true), &Value::Null));
    assert_eq!(kept["found"], json!([{"name": NO_YEAR}]), "the list without the folder that is gone");
    assert_eq!(said(&h, &id).last().unwrap(), &format!("{BY_HAND} is not there any more"));
    // The record keeps the path in that folder, and the sheet does not say that the film goes there.
    let decided = record.titles[0].decision.as_ref().unwrap().path.as_ref().unwrap();
    assert_eq!(decided.components[0], BY_HAND);
    assert_eq!(sheet(&h, &id, None).titles[0].final_path, None);

    approve(&h, &id, json!({"folder": "new"}));
    wait_filed(&h, &id);
    assert_eq!(movies(&h), set(&[RENAMED, NO_YEAR, NAMERS]));
}

fn partial_files(h: &Harness) -> BTreeSet<String> {
    files_under(&h.library().join(".lazymkv-partial"))
}

/// movie-direct answered with the folder made by hand, and stopped when its partial file is checked, before File.
fn stopped_before_filing() -> (Harness, String) {
    let h = movies_with(&[], &[BY_HAND]);
    let id = held_for_the_folder(&h);
    h.stop_at_event(|event| matches!(event, Event::FileVerified));
    approve_using(&h, &id, BY_HAND);
    h.stopped_at_event("FileVerified");
    assert_eq!(h.record(&id).state, State::Verified);
    assert_eq!((partial_files(&h).len(), names_in(&h.library().join(BY_HAND)).len()), (1, 0));
    (h, id)
}

/// Gives the folder of `stopped_before_filing` another name, or its own again.
fn rename(h: &Harness, from: &str, to: &str) {
    fs::rename(h.library().join(from), h.library().join(to)).unwrap();
}

/// Writes the job's folder.json as File leaves it when it holds the job because the folder `gone` is gone.
fn write_open_folder_json(h: &Harness, id: &str, gone: &Value) {
    let mut kept = folder_json(h, id);
    for field in ["using", "how", "found", "seasons"] {
        kept.as_object_mut().unwrap().remove(field);
    }
    kept["open"] = json!(true);
    kept["gone"] = gone.clone();
    fs::write(h.job_dir(id).join("folder.json"), kept.to_string()).unwrap();
}

/// LF-R11: the engine stopped after File had written that the folder is gone and before the job was held. The open
/// question in folder.json holds the job again, so the folder that is gone is not made.
#[test]
fn a_hold_at_filing_that_was_cut_short_holds_again() {
    for gone in [json!(BY_HAND), Value::Null] {
        let (h, id) = stopped_before_filing();
        rename(&h, BY_HAND, RENAMED);
        write_open_folder_json(&h, &id, &gone);
        h.restart();
        wait_held_at_filing(&h, &id);
        assert_eq!(movies(&h), set(&[RENAMED]));
        assert!(partial_files(&h).is_empty());
        let kept = folder_json(&h, &id);
        assert_eq!((&kept["gone"], &kept["open"], &kept["using"]), (&gone, &json!(true), &Value::Null));
        let line = said(&h, &id).pop().unwrap();
        // Only a hand can have left out which folder is gone.
        let expected = if gone.is_null() { "(your answer)" } else { "is not there any more" };
        assert_eq!(line, format!("{BY_HAND} {expected}"));
        approve(&h, &id, json!({"folder": "new"}));
        wait_filed(&h, &id);
        assert_eq!(movies(&h), set(&[RENAMED, NAMERS]));
    }
}

/// The same for a show of which the first episode was in the folder already. It went away with the folder, and the job
/// is held all the same.
#[test]
fn a_hold_that_was_cut_short_after_the_first_episode_holds_again() {
    let h = Harness::with_shows(fake_tool(), &["movie-direct", "tv-mapped-season"], json!({}));
    fs::create_dir(h.shows().join(SHOW)).unwrap();
    let id = held_for_the_folder(&h);
    h.stop_at_event(|event| matches!(event, Event::FileVerified));
    approve_using(&h, &id, SHOW);
    h.stopped_at_event("FileVerified");
    let partials = h.shows().join(".lazymkv-partial");
    let first = h.record(&id).titles[0].key.clone();
    let of_the_first: Vec<String> = files_under(&partials).into_iter().filter(|file| file.contains(&first)).collect();
    assert_eq!((files_under(&partials).len(), of_the_first.len()), (3, 1), "{of_the_first:?}");
    fs::remove_file(partials.join(&of_the_first[0])).unwrap();
    fs::rename(h.shows().join(SHOW), h.shows().join(RENAMED)).unwrap();
    write_open_folder_json(&h, &id, &json!(SHOW));
    h.restart();
    wait_held_at_filing(&h, &id);
    assert_eq!(names_in(&h.shows()), set(&[RENAMED]));
    assert!(files_under(&partials).is_empty());
}

/// A cancel while File asks for the picked folder, which is gone: nothing is written, so the retry asks for it again.
#[test]
fn a_cancel_at_filing_leaves_folder_json_as_it_was() {
    let (h, id) = stopped_before_filing();
    rename(&h, BY_HAND, RENAMED);
    let before = fs::read_to_string(h.job_dir(&id).join("folder.json")).unwrap();
    let folder = h.library().join(BY_HAND);
    let asked = h.shares().listings(folder.to_str().unwrap());
    let gate = h.shares().stall_listings(folder.to_str().unwrap());
    h.restart();
    h.wait("File asks for the folder", |h| h.shares().listings(folder.to_str().unwrap()) > asked);
    let mut c = Client::open(&h);
    c.snapshot();
    let cancel = c.send("cancel", json!({"job": id}));
    // The engine takes one client's requests in turn, so this answer says that it has taken the cancel. The cancel's
    // own answer comes once File has ended.
    assert_eq!(c.err("cancel", json!({"job": "nope-1"})), "no job nope-1");
    gate.release();
    assert!(matches!(c.reply_to(cancel).1, Reply::Ok { .. }));
    assert_eq!(logged_state(&h, &id), "Failed");
    assert_eq!(h.record(&id).message.as_deref(), Some(CANCELLED));
    assert_eq!(fs::read_to_string(h.job_dir(&id).join("folder.json")).unwrap(), before);
    assert_eq!((movies(&h), partial_files(&h).len()), (set(&[RENAMED]), 1));
    c.ok("retry", json!({"job": id}));
    h.wait("the job is held at filing", |h| held_at_filing(h, &id));
    h.settle();
    assert_eq!(movies(&h), set(&[RENAMED]));
}

/// A folder.json that does not read cannot say which folder was picked, so File makes none.
#[test]
fn a_folder_json_that_does_not_read_fails_the_filing() {
    let (h, id) = stopped_before_filing();
    rename(&h, BY_HAND, RENAMED);
    fs::write(h.job_dir(&id).join("folder.json"), "{").unwrap();
    h.restart();
    h.wait("Failed or Filed", |h| ["Failed", "Filed"].contains(&logged_state(h, &id).as_str()));
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    let message = record.message.unwrap();
    assert!(message.starts_with(&format!("{KEY}: ")) && message.contains("folder.json: "), "{message}");
    assert_eq!((movies(&h), partial_files(&h).len()), (set(&[RENAMED]), 1));
}

/// Review Focus 2 at File: the picked folder is not found while the library no longer answers, so the job waits for the
/// share and nothing says that the folder is gone.
#[test]
fn a_share_lost_while_file_asks_for_the_folder_waits() {
    let (h, id) = stopped_before_filing();
    rename(&h, BY_HAND, RENAMED);
    let before = fs::read_to_string(h.job_dir(&id).join("folder.json")).unwrap();
    let library = library_text(&h);
    let asked = h.shares().reaches(&library);
    h.shares().set_reach_after(&library, 1, Reach::Unreachable("cable out".into()));
    h.restart();
    waits_for_the_share_at_filing(&h, &id, &before);
    assert_eq!(h.shares().reaches(&library), asked + 2, "before the title and after the folder was not found");
    assert!(h.record(&id).message.unwrap().contains("cable out"));
    rename(&h, RENAMED, BY_HAND);
    h.shares().set_reach(&library, Reach::Reachable);
    files_in_the_folder_after_a_retry(&h, &id);
}

/// Review Focus 2 at File: the library does not say in time whether the picked folder is there.
#[test]
fn a_folder_that_file_gets_no_answer_about_waits_for_the_share() {
    let (h, id) = stopped_before_filing();
    let before = fs::read_to_string(h.job_dir(&id).join("folder.json")).unwrap();
    let folder = h.library().join(BY_HAND);
    let gate = h.shares().stall_listings(folder.to_str().unwrap());
    h.set_share_limit(Duration::from_millis(300));
    h.restart();
    waits_for_the_share_at_filing(&h, &id, &before);
    let message = h.record(&id).message.unwrap();
    assert_eq!(message, format!("{} did not answer within 0.3 s", folder.display()));
    gate.release();
    files_in_the_folder_after_a_retry(&h, &id);
}

/// File waits for the share, and what it had is as it was: `before` is folder.json's text.
fn waits_for_the_share_at_filing(h: &Harness, id: &str, before: &str) {
    h.wait("AwaitingShare", |h| {
        let state = logged_state(h, id);
        assert!(!["NeedsReview", "Filed", "Failed"].contains(&state.as_str()), "{state}: {:?}", h.record(id).message);
        state == "AwaitingShare"
    });
    h.settle();
    assert_eq!(h.record(id).state, State::AwaitingShare { return_to: Box::new(State::Verified) });
    assert_eq!(fs::read_to_string(h.job_dir(id).join("folder.json")).unwrap(), before);
    assert_eq!(partial_files(h).len(), 1);
    assert!(!said(h, id).iter().any(|line| line.contains("is not there any more")));
}

fn files_in_the_folder_after_a_retry(h: &Harness, id: &str) {
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    wait_filed(h, id);
    assert_eq!(fs::read(film_in(h, BY_HAND)).unwrap(), FILM);
    assert_eq!(movies(h), set(&[BY_HAND]));
}

/// The job's own `folder.json` settles the folder (LF-R1, step 2), so what another job remembers since does not move a
/// film when one of its tracks is corrected.
#[test]
fn a_correction_of_one_track_stays_in_the_jobs_folder() {
    let (folder, other) = ("Old Name (2001) {tmdb-900001}", "Another Place (2001)");
    let h = movies_with(&["movie-direct-two-subs"], &[folder, other]);
    let id = common::filed_with_both_subtitles(&h);
    h.settle();
    let film = film_in(&h, folder);
    assert_eq!(h.record(&id).titles[0].in_library.as_ref().map(|filed| PathBuf::from(&filed.path)), Some(film.clone()));
    let entry = json!({"kind": "movie", "tmdb_id": 900001, "title": "Synthetic Movie", "root": library_text(&h),
        "folder": other, "how": "answer", "job": "another-1", "time_unix": 1});
    let remembered = json!({"format": "lazymkv folders v1", "folders": [entry]});
    fs::write(h.data().join("folders.json"), remembered.to_string()).unwrap();

    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
    let overrides = common::dropping_the_first_kept(&h, &id, &doc);
    common::file_with_one_subtitle(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(common::refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(names_in(&h.library().join(folder)), set(&[&format!("{folder} - 1080p.mkv")]));
    assert!(names_in(&h.library().join(other)).is_empty());
    let kept = folder_json(&h, &id);
    assert_eq!((&kept["using"], &kept["how"]), (&json!(folder), &json!("id")));
    assert_eq!(h.shares().listings(&library_text(&h)), 1, "the correction listed nothing");
}

/// Review Focus 2: a library that stops answering during the look makes the job wait for its share. Nothing is written,
/// and it is never read as a library without the folder.
#[test]
fn a_root_that_stops_answering_during_the_look_waits_for_the_share() {
    let h = movies_with(&[], &[BY_HAND]);
    h.set_share_limit(Duration::from_millis(300));
    h.restart();
    let gate = h.shares().stall_listings(&library_text(&h));
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("AwaitingShare", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Inspecting) });
    let message = h.record(&id).message.unwrap();
    assert_eq!(message, format!("{} did not answer within 0.3 s", h.library().join(NAMERS).display()));
    assert_eq!(folder_json(&h, &id), Value::Null);
    assert!(!h.job_dir(&id).join(KEY).join("decide.json").exists());

    gate.release();
    h.fire_timers();
    assert_eq!(stopped_after(&h, &id, 1), "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(common::decided_reasons(&h, &id), [[ReviewReason::FolderFound]]);
    assert_eq!(folder_json(&h, &id)["found"], json!([{"name": BY_HAND}]));
}

/// Review Focus 2: a share that is gone once the look is over. What the look found is not kept.
#[test]
fn a_share_lost_after_the_look_keeps_nothing_of_it() {
    let h = movies_with(&[], &[BY_HAND]);
    h.insert("tok0", "movie-direct");
    h.run_until("Inspecting");
    let id = h.job_ids().pop().unwrap();
    h.shares().set_reach_after(&library_text(&h), 1, Reach::Unreachable("cable out".into()));
    h.restart();
    h.wait("AwaitingShare", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert_eq!(h.shares().listings(&library_text(&h)), 1);
    assert_eq!(folder_json(&h, &id), Value::Null);
    assert_eq!(said(&h, &id), Vec::<String>::new());
    assert_eq!(h.record(&id).titles[0].decision, None);
}

/// The Shows folder with `Stand-in Show (2011)` in it and `season` in that, and the disc of its first four episodes,
/// which TheDiscDB knows: held for the folder and answered with it. The job's ID.
fn show_filed_by_hand(h: &Harness, season: &str) -> String {
    let show = h.shows().join(SHOW);
    fs::create_dir_all(show.join(season)).unwrap();
    let id = held_for_the_folder(h);
    approve_using(h, &id, SHOW);
    wait_filed(h, &id);
    h.settle();
    id
}

/// The show's folder as a person makes it.
const SHOW: &str = "Stand-in Show (2011)";

/// LF-R10: the episodes go in the season folder that the show's folder has, whatever its zeros.
#[test]
fn a_show_uses_the_season_folder_that_is_there() {
    let h = Harness::with_shows(fake_tool(), &["movie-direct", "tv-mapped-season"], json!({}));
    let id = show_filed_by_hand(&h, "Season 1");
    assert_eq!(names_in(&h.shows()), set(&[SHOW]));
    assert_eq!(names_in(&h.shows().join(SHOW)), set(&["Season 1"]), "no Season 01");
    let episodes = ["S01E01 - First", "S01E02-E03 - Second and Third", "S01E04 - Fourth"];
    let files: BTreeSet<String> = episodes.iter().map(|episode| format!("{SHOW} - {episode}.mkv")).collect();
    assert_eq!(names_in(&h.shows().join(SHOW).join("Season 1")), files);
    assert_eq!(folder_json(&h, &id)["seasons"], json!({"1": "Season 1"}));
}

/// LF-R15: the relay hands `folder.json` to `decide`, so a replay of the job builds the path the engine built.
#[test]
fn a_replay_builds_the_same_path() {
    let h = Harness::with_shows(fake_tool(), &["movie-direct", "tv-mapped-season", "command-relay"], json!({}));
    let id = show_filed_by_hand(&h, "Season 1");
    let keys: Vec<String> = h.record(&id).titles.iter().map(|title| title.key.clone()).collect();
    assert_eq!(keys.len(), 3);
    let (plan, words) = common::relayed(&h, &id, &["plan", "--job", &id]);
    assert!(!words.iter().any(|word| word == "--folder"), "a plan has no folder: {words:?}");
    let write = |name: String, value: &Value| {
        let path = h.data().join(name);
        fs::write(&path, value.to_string()).unwrap();
        path.display().to_string()
    };
    let mut argv = ["compare-job", h.job_dir(&id).to_str().unwrap(), "--plan"].map(String::from).to_vec();
    argv.push(write("saved-plan.json".to_string(), &plan));
    for key in &keys {
        let (decided, words) = common::relayed(&h, &id, &["decide", "--job", &id, "--title", key]);
        let at = words.iter().position(|word| word == "--folder").unwrap_or_else(|| panic!("no --folder in {words:?}"));
        assert_eq!(words[at + 1], h.job_dir(&id).join("folder.json").display().to_string());
        let path = decided["decision"]["decision"]["path"]["path"].as_str().unwrap().to_string();
        assert_eq!(Path::new(&path).parent().unwrap(), h.shows().join(SHOW).join("Season 1"));
        argv.extend(["--decide".to_string(), format!("{key}={}", write(format!("saved-{key}.json"), &decided))]);
    }
    let ctx = Ctx::for_test(&h.job_dir(&id));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&ctx, &argv, &mut out, &mut err);
    let (out, err) = (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
    assert_eq!((code, out.as_str(), err.as_str()), (0, "compare-job: no difference\n", ""));
}

/// Another film than the disc's, which the user names on the sheet, and its folder in the library.
const ANOTHER: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 900002 };
const ANOTHERS: &str = "Another Synthetic Movie (1999)";

/// The job of movie-direct held for the folder, with `ANOTHERS` in the library too and TMDb's record of that film.
fn held_beside_another_film() -> (Harness, String) {
    let h = movies_with(&[], &[BY_HAND, ANOTHERS]);
    h.http().answer(&record_url(ANOTHER), 200, &common::film_record(ANOTHER.id, "Another Synthetic Movie", 119));
    let id = held_for_the_folder(&h);
    (h, id)
}

/// The job's sheet, built for `identity` or for the job's own film.
fn sheet(h: &Harness, id: &str, identity: Option<TmdbIdentity>) -> ReviewDoc {
    let mut c = Client::open(h);
    c.snapshot();
    let request = match identity {
        Some(identity) => json!({"job": id, "identity": identity}),
        None => json!({"job": id}),
    };
    serde_json::from_value(c.ok("review", request)).unwrap()
}

/// The names in the sheet's folder list; None when it has none.
fn listed(doc: &ReviewDoc) -> Option<Vec<&str>> {
    doc.folder.as_ref().map(|folder| folder.found.iter().map(|found| found.name.as_str()).collect())
}

fn asks_for_the_folder(doc: &ReviewDoc) -> bool {
    doc.points.iter().any(|point| point.reasons == [ReviewReason::FolderFound])
}

/// LF-R8: the sheet asked again for another film lists that film's folders, so both are answered in one go and the job
/// files without a second hold. The sheet for the job's own film lists what its folder.json holds and never looks.
#[test]
fn a_sheet_asked_again_for_another_film_looks_for_its_folder() {
    let (h, id) = held_beside_another_film();
    let before = folder_json(&h, &id);
    let own = sheet(&h, &id, None);
    assert_eq!((listed(&own), asks_for_the_folder(&own)), (Some(vec![BY_HAND]), true));
    assert_eq!(sheet(&h, &id, Some(TmdbIdentity { id: 900001, ..ANOTHER })).folder, own.folder);
    assert_eq!(h.shares().listings(&library_text(&h)), 1, "the first decision's");

    let doc = sheet(&h, &id, Some(ANOTHER));
    assert_eq!((listed(&doc), asks_for_the_folder(&doc)), (Some(vec![ANOTHERS]), true));
    assert_eq!(doc.folder.as_ref().unwrap().new, "Another Synthetic Movie (1999) {tmdb-900002}");
    assert_eq!(h.shares().listings(&library_text(&h)), 2);
    assert_eq!(folder_json(&h, &id), before, "a sheet writes nothing");

    let words = [("identity", "movie 900002"), ("folder", "1")].map(|(id, word)| (id.to_string(), word.to_string()));
    let answers = review_doc::answers_of(&doc, &words).unwrap().overrides;
    approve(&h, &id, serde_json::to_value(answers).unwrap());
    assert_eq!(stopped_after(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(fs::read(film_in(&h, ANOTHERS)).unwrap(), FILM);
    assert_eq!(movies(&h), set(&[BY_HAND, ANOTHERS]));
    let kept = folder_json(&h, &id);
    assert_eq!((&kept["using"], &kept["how"]), (&json!(ANOTHERS), &json!("answer")));
    assert_eq!(kept["found"], json!([{"name": ANOTHERS}]), "the folder in use is in its own list");
    // The sheet of the filed job says so and offers the namer's own.
    let filed = sheet(&h, &id, None);
    assert!(!asks_for_the_folder(&filed));
    let text = review_doc::render(&filed);
    assert!(text.contains(&format!("As it stands: the folder {ANOTHERS}.")), "{text}");
}

/// LF-R8: a library that does not answer gives the sheet for another film without the folder point, and Decide asks
/// later.
#[test]
fn a_sheet_for_another_film_is_answered_while_the_library_is_not() {
    let (h, id) = held_beside_another_film();
    let library = library_text(&h);
    h.set_share_limit(Duration::from_millis(300));
    h.restart();
    let gate = h.shares().stall_listings(&library);
    let stalled = sheet(&h, &id, Some(ANOTHER));
    assert_eq!((listed(&stalled), asks_for_the_folder(&stalled)), (None, false));
    gate.release();
    assert_eq!(listed(&sheet(&h, &id, Some(ANOTHER))), Some(vec![ANOTHERS]));

    h.shares().set_reach(&library, Reach::Unreachable("cable out".into()));
    let asked = h.shares().listings(&library);
    let unreachable = sheet(&h, &id, Some(ANOTHER));
    assert_eq!((listed(&unreachable), asks_for_the_folder(&unreachable)), (None, false));
    assert_eq!(h.shares().listings(&library), asked, "a library that does not answer is not listed");
    let own = sheet(&h, &id, None);
    assert_eq!((listed(&own), asks_for_the_folder(&own)), (Some(vec![BY_HAND]), true), "its own needs no share");
}
