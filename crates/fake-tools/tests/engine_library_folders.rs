//! Whole jobs whose library already has a folder that looks like the disc's film or show (the library folders plan,
//! LF-R1 to LF-R15): the one with the same ID is used, another is asked about, and a replay builds the same path.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{files_under, logged_state, stopped_after, wait_filed, Client, FINAL};
use lazymkv_clients::{record_url, season_url};
use lazymkv_core::folders::FolderAnswer;
use lazymkv_core::ipc::{Reply, CANCELLED};
use lazymkv_core::job::{Event, FailureClass, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::remembered::Overrides;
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
/// The bytes of a file that the user had in the folder before.
const THEIRS: &[u8] = b"a file that lazymkv did not make";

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

/// The path of folders.json, the folders that films and shows were filed in.
fn remembered(h: &Harness) -> PathBuf {
    h.data().join("folders.json")
}

/// What each entry of folders.json says: its kind, its ID, its folder (null for the namer's own), how that was found
/// and the job that wrote it.
fn entries(h: &Harness) -> Vec<Value> {
    let Ok(bytes) = fs::read(remembered(h)) else { return Vec::new() };
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(file["format"], "lazymkv folders v1");
    let keys = ["kind", "tmdb_id", "folder", "how", "job"];
    let says = |entry: &Value| Value::from_iter(keys.map(|key| entry[key].clone()));
    file["folders"].as_array().unwrap().iter().map(says).collect()
}

/// An entry of folders.json that the job `another-1` wrote.
fn by_another(root: &Path, kind: &str, id: i64, folder: Value) -> Value {
    json!({"kind": kind, "tmdb_id": id, "title": "Synthetic Movie", "root": root.to_str().unwrap(), "folder": folder,
           "how": "answer", "job": "another-1", "time_unix": 1})
}

fn write_entries(h: &Harness, entries: &[Value]) {
    let file = json!({"format": "lazymkv folders v1", "folders": entries});
    fs::write(remembered(h), file.to_string()).unwrap();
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
    assert!(!remembered(&h).exists());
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

/// Asserts that the summary of the held job `id` tells a new client the message that the job sent when it was held, and
/// returns that text.
fn sentence_as_sent(h: &Harness, id: &str) -> String {
    h.settle();
    let sent = h.notifications().into_iter().rfind(|sent| sent.job_id.as_deref() == Some(id)).unwrap();
    let snapshot = Client::open(h).snapshot();
    let job = snapshot["jobs"].as_array().unwrap().iter().find(|job| job["id"] == json!(id)).unwrap();
    assert_eq!(job["sentence"], json!(sent.message), "{:?}", sent.event);
    sent.message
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
    let sentence = sentence_as_sent(&h, &id);
    assert!(sentence.contains("Your library already has a folder that looks like this one."), "{sentence}");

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

/// A folder made by hand has the film in it as a rule. A file with the very name that the film would get holds the job,
/// as a file at the final path always does, and nothing happens to it.
#[test]
fn a_file_of_the_same_name_in_the_picked_folder_holds_the_job() {
    let h = movies_with(&[], &[BY_HAND]);
    let theirs = film_in(&h, BY_HAND);
    fs::write(&theirs, THEIRS).unwrap();
    let id = held_for_the_folder(&h);
    approve_using(&h, &id, BY_HAND);
    assert_eq!(stopped_after(&h, &id, 2), "NeedsReview", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(common::decided_reasons(&h, &id)[1], [ReviewReason::PathCollision]);
    assert_eq!(folder_json(&h, &id)["using"], BY_HAND, "the folder is settled");
    assert_eq!(names_in(&h.library().join(BY_HAND)), set(&[&format!("{BY_HAND} - 1080p.mkv")]));
    assert_eq!(fs::read(&theirs).unwrap(), THEIRS);
    assert_eq!((movies(&h), partial_files(&h)), (set(&[BY_HAND]), BTreeSet::new()));
}

/// The same with a file of another name, `<folder>.mkv`: the film is filed beside it, and it stays as it is.
#[test]
fn a_file_of_another_name_in_the_picked_folder_stays_beside_the_film() {
    let h = movies_with(&[], &[BY_HAND]);
    let theirs = h.library().join(BY_HAND).join(format!("{BY_HAND}.mkv"));
    fs::write(&theirs, THEIRS).unwrap();
    let id = held_for_the_folder(&h);
    approve_using(&h, &id, BY_HAND);
    wait_filed(&h, &id);
    h.settle();
    let both = [format!("{BY_HAND} - 1080p.mkv"), format!("{BY_HAND}.mkv")];
    assert_eq!(names_in(&h.library().join(BY_HAND)), both.into());
    assert_eq!((fs::read(film_in(&h, BY_HAND)).unwrap(), fs::read(&theirs).unwrap()), (FILM.into(), THEIRS.into()));
    assert_eq!(movies(&h), set(&[BY_HAND]));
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
    fs::write(remembered(&h), "{").unwrap();
    let id = held_for_the_folder(&h);
    fs::write(h.job_dir(&id).join("folder.json"), "{").unwrap();
    approve_using(&h, &id, BY_HAND);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(fs::read(film_in(&h, BY_HAND)).unwrap(), FILM);
    assert_eq!(folder_json(&h, &id)["using"], BY_HAND);
    assert_eq!(fs::read_to_string(remembered(&h)).unwrap(), "{");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let lines: Vec<&str> = log.lines().filter(|line| line.contains("folders: ")).collect();
    let of = |name: &str| lines.iter().filter(|line| line.contains(name)).count();
    // Each of the two decisions says it of folders.json, and so does File, which could not write its entry.
    assert_eq!((lines.len(), of("folders.json"), of("folder.json")), (4, 3, 1), "{lines:?}");
    assert!(lines.last().unwrap().contains(&format!("folders: {}: ", remembered(&h).display())), "{lines:?}");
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
    let told: Vec<String> = h.notifications().into_iter().map(|sent| sent.message).collect();
    let what = ["Your library already has a folder that looks like this one.",
                "The folder this belongs in is not in your library any more."];
    let messages = what.map(|what| format!("Synthetic Movie: {what} Answer with: lazymkvctl review {id}"));
    let holds: Vec<&String> = told.iter().filter(|message| message.contains("Answer with")).collect();
    assert_eq!(holds, messages.iter().collect::<Vec<_>>());
    let lines = said(&h, &id);
    let gone = format!("{BY_HAND} is not there any more");
    assert_eq!(lines[1..], [gone.as_str(), "1 folder name read, 0 look like this one"]);
}

/// LF-R6: the job is held because the folder that was answered, or the one that is remembered, is gone. It has its name
/// back when the user approves without an answer, so the film is filed in it and no folder is made.
#[test]
fn a_folder_that_has_its_name_back_is_used_without_an_answer() {
    for answered in [true, false] {
        let h = movies_with(&[], &[BY_HAND]);
        let id = if answered {
            let id = held_for_the_folder(&h);
            rename(&h, BY_HAND, RENAMED);
            approve_using(&h, &id, BY_HAND);
            assert_eq!(stopped_after(&h, &id, 2), "NeedsReview", "{:?}", h.record(&id).message);
            h.settle();
            id
        } else {
            write_entries(&h, &[by_another(h.library(), "movie", 900001, json!(BY_HAND))]);
            rename(&h, BY_HAND, RENAMED);
            held_for_the_folder(&h)
        };
        assert_eq!(folder_json(&h, &id)["gone"], BY_HAND);
        assert_eq!(sheet(&h, &id, None).folder.unwrap().gone.as_deref(), Some(BY_HAND));
        let decided = common::decided_reasons(&h, &id).len();
        rename(&h, RENAMED, BY_HAND);
        approve(&h, &id, json!({}));
        assert_eq!(stopped_after(&h, &id, decided + 1), "Filed", "{:?}", h.record(&id).message);
        h.settle();
        assert_eq!(fs::read(film_in(&h, BY_HAND)).unwrap(), FILM);
        assert_eq!(movies(&h), set(&[BY_HAND]), "answered: {answered}");
    }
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
    h.on_spawn(&common::FILE_HEADER, move || fs::rename(&from, &to).unwrap());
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
    let sentence = sentence_as_sent(&h, &id);
    assert!(sentence.contains("The folder this belongs in is not in your library any more."), "{sentence}");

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
    assert_eq!(entries(&h), [json!(["movie", 900001, folder, "id", id])]);
    write_entries(&h, &[by_another(h.library(), "movie", 900001, json!(other))]);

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
    assert_eq!(entries(&h), [json!(["movie", 900001, other, "answer", "another-1"])], "the newer entry stays");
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
        h.puts(&name);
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

/// movie-direct held because no Movies folder is set, which is set now and has `folders`.
fn held_without_a_movies_folder(folders: &[&str]) -> (Harness, String) {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1,
                          "movies_root": null});
    let h = Harness::new(fake_tool(), &["movie-direct"], settings);
    for folder in folders {
        fs::create_dir(h.library().join(folder)).unwrap();
    }
    let (id, state) = first_stop(&h);
    assert_eq!(state, "NeedsReview", "{:?}", h.record(&id).message);
    let none: [ReviewReason; 0] = [];
    assert_eq!(common::decided_reasons(&h, &id), [none], "held for want of a Movies folder alone");
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("settings_set", json!({"movies_root": library_text(&h)}));
    (h, id)
}

/// Spec 4.5 beside LF-R7: the job of a film that had no Movies folder takes the one that is set by its approval, and
/// that decision is the first that can look in it. A folder that looks like the film is asked about then, and the job
/// makes none beside it.
#[test]
fn a_movies_folder_set_after_the_hold_is_looked_in_at_the_approval() {
    let (h, id) = held_without_a_movies_folder(&[BY_HAND]);
    let own = sheet(&h, &id, None);
    assert_eq!((listed(&own), asks_for_the_folder(&own), own.no_library_folder), (None, false, false));
    assert_eq!((h.shares().listings(&library_text(&h)), folder_json(&h, &id)), (0, Value::Null), "nothing looked yet");

    approve(&h, &id, json!({}));
    assert_eq!(stopped_after(&h, &id, 2), "NeedsReview", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(common::decided_reasons(&h, &id)[1], [ReviewReason::FolderFound]);
    assert_eq!(movies(&h), set(&[BY_HAND]));
    let own = sheet(&h, &id, None);
    assert_eq!((listed(&own), asks_for_the_folder(&own)), (Some(vec![BY_HAND]), true));

    approve_using(&h, &id, BY_HAND);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(fs::read(film_in(&h, BY_HAND)).unwrap(), FILM);
    assert_eq!(movies(&h), set(&[BY_HAND]));
}

/// The sheet of such a job for another film looks in the Movies folder that the approval takes, so the film and its
/// folder are answered in one go, as LF-R8 has it for any other job.
#[test]
fn a_sheet_for_another_film_looks_in_the_movies_folder_that_was_missing() {
    let (h, id) = held_without_a_movies_folder(&[BY_HAND, ANOTHERS]);
    h.http().answer(&record_url(ANOTHER), 200, &common::film_record(ANOTHER.id, "Another Synthetic Movie", 119));
    let doc = sheet(&h, &id, Some(ANOTHER));
    assert_eq!((listed(&doc), doc.no_library_folder), (Some(vec![ANOTHERS]), false));
    let words = [("identity", "movie 900002"), ("folder", "1")].map(|(id, word)| (id.to_string(), word.to_string()));
    let answers = review_doc::answers_of(&doc, &words).unwrap().overrides;
    approve(&h, &id, serde_json::to_value(answers).unwrap());
    assert_eq!(stopped_after(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(fs::read(film_in(&h, ANOTHERS)).unwrap(), FILM);
    assert_eq!(movies(&h), set(&[BY_HAND, ANOTHERS]));
}

/// LF-R5 beside spec 4.5: Movies and Shows are one folder by the time the review is approved, and the job took only the
/// setting it had none of. The folder with the film's TMDb ID can then be a show's, so it is not used, and the sheet
/// for another film does not list one either.
#[test]
fn a_missing_movies_folder_that_is_the_shows_folder_too_needs_more_than_an_id() {
    let shows = ["Some Show (2011) {tmdb-900001}", "Some Other Show (2012) {tmdb-900002}"];
    let (h, id) = held_without_a_movies_folder(&shows);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("settings_set", json!({"tv_root": library_text(&h)}));
    h.http().answer(&record_url(ANOTHER), 200, &common::film_record(ANOTHER.id, "Another Synthetic Movie", 119));
    assert_eq!(listed(&sheet(&h, &id, Some(ANOTHER))), None);
    approve(&h, &id, json!({}));
    assert_eq!(stopped_after(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(fs::read(h.library().join(FINAL)).unwrap(), FILM);
    assert_eq!(movies(&h), set(&[shows[0], shows[1], NAMERS]));
    assert!(names_in(&h.library().join(shows[0])).is_empty());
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

/// LF-R12: a folder is remembered once every title is filed, with all that `folders.json` says of it.
#[test]
fn the_folder_of_a_filed_film_is_remembered() {
    let same_id = "Old Name (2001) {tmdb-900001}";
    for (folder, how) in [(BY_HAND, "answer"), (same_id, "id")] {
        let h = movies_with(&[], &[folder]);
        let (id, state) = first_stop(&h);
        if how == "answer" {
            assert_eq!((state.as_str(), remembered(&h).exists()), ("NeedsReview", false));
            approve_using(&h, &id, folder);
            wait_filed(&h, &id);
            h.settle();
        }
        let file: Value = serde_json::from_slice(&fs::read(remembered(&h)).unwrap()).unwrap();
        let entry = json!({"kind": "movie", "tmdb_id": 900001, "title": "Synthetic Movie", "root": library_text(&h),
            "folder": folder, "how": how, "job": id, "time_unix": 1_792_800_000});
        assert_eq!(file, json!({"format": "lazymkv folders v1", "folders": [entry]}));
    }
}

/// LF-R12: an entry that a disc went by stays as it is, with the job that wrote it, a folder or the namer's own.
#[test]
fn a_disc_that_goes_by_an_entry_leaves_it_as_it_is() {
    let other = "Another Place";
    for folder in [json!(other), Value::Null] {
        let h = movies_with(&[], &[BY_HAND, other]);
        write_entries(&h, &[by_another(h.library(), "movie", 900001, folder.clone())]);
        let before = fs::read(remembered(&h)).unwrap();
        let (id, state) = first_stop(&h);
        assert_eq!(state, "Filed", "{:?}", h.record(&id).message);
        assert_eq!(fs::read(film_in(&h, folder.as_str().unwrap_or(NAMERS))).unwrap(), FILM);
        assert_eq!(fs::read(remembered(&h)).unwrap(), before);
        assert_eq!(h.shares().listings(&library_text(&h)), 0);
    }
}

/// LF-R12: an entry that is forgotten after a disc was decided by it does not come back when that disc is filed.
#[test]
fn an_entry_forgotten_before_the_disc_is_filed_stays_forgotten() {
    for folder in [json!(BY_HAND), Value::Null] {
        let h = movies_with(&[], &[BY_HAND]);
        write_entries(&h, &[by_another(h.library(), "movie", 900001, folder.clone())]);
        h.stop_at_event(|event| matches!(event, Event::FileVerified));
        h.insert("tok0", "movie-direct");
        h.stopped_at_event("FileVerified");
        write_entries(&h, &[]);
        h.restart();
        let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
        wait_filed(&h, &id);
        h.settle();
        assert!(film_in(&h, folder.as_str().unwrap_or(NAMERS)).is_file());
        assert_eq!(entries(&h), Vec::<Value>::new());
    }
}

/// LF-R12: only one entry of a film is kept. One for a library folder that is not the current one says nothing, and the
/// film's next filing replaces it.
#[test]
fn an_entry_under_another_root_is_not_used_and_is_replaced() {
    let h = movies_with(&[], &[BY_HAND]);
    let elsewhere = h.library().parent().unwrap().join("Old Movies");
    let of_another_film = by_another(&elsewhere, "movie", 900003, Value::Null);
    write_entries(&h, &[by_another(&elsewhere, "movie", 900001, json!("Another Place")), of_another_film]);
    let id = held_for_the_folder(&h);
    approve_using(&h, &id, BY_HAND);
    wait_filed(&h, &id);
    h.settle();
    let stays = json!(["movie", 900003, null, "answer", "another-1"]);
    assert_eq!(entries(&h), [stays, json!(["movie", 900001, BY_HAND, "answer", id])]);
}

/// LF-R12, LF-R23: the disc's remembered decision never holds a folder. An approval that gave a word for the folder
/// alone writes none, and one that gave a word for something else too writes that without the folder.
#[test]
fn a_folder_answer_is_no_decision_about_the_disc() {
    let h = movies_with(&["movie-direct-two-subs"], &[BY_HAND]);
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    assert_eq!(stopped_after(&h, &id, 1), "NeedsReview");
    h.settle();
    let about_the_disc = h.data().join("remembered").join(format!("{}.json", h.fingerprint("movie-direct")));
    let doc = sheet(&h, &id, None);
    let subtitle = common::subtitle_item_id(&doc, common::first_kept_subtitle(&h, &id));
    common::file_with_both_subtitles(&h, &id);
    let named = json!({"folder": "1", subtitle: "regular"});
    let answer = json!({"job": id, "action": "approve", "overrides": {"folder": {"use": BY_HAND}}, "named": named});
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", answer);
    wait_filed(&h, &id);
    h.settle();
    let written = fs::read_to_string(&about_the_disc).unwrap();
    assert!(!written.contains("folder") && !written.contains(BY_HAND), "{written}");

    let h = movies_with(&[], &[BY_HAND]);
    let id = held_for_the_folder(&h);
    let answer = json!({"job": id, "action": "approve", "overrides": {"folder": {"use": BY_HAND}},
                        "named": {"folder": "1"}});
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", answer);
    wait_filed(&h, &id);
    h.settle();
    let review: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("review.json")).unwrap()).unwrap();
    let reviewed = &review["reviews"][0];
    assert_eq!(reviewed["named"], json!({"folder": "1"}));
    assert!(!h.data().join("remembered").exists(), "nothing about the disc was answered");
    assert_eq!(entries(&h).len(), 1);
}

/// The label of the season's second disc, in tok1: episodes 5 to 8 (engine_tv.rs).
const SECOND: &str = "standin-second";

/// The show's two discs, and `SHOW` in the Shows folder. TheDiscDB's answer for the second one goes through `changed`.
fn two_discs_and_a_folder(changed: impl Fn(String) -> String) -> Harness {
    let h = Harness::with_shows(fake_tool(), &["movie-direct", "tv-mapped-season", "tv-mapped-season-d2"], json!({}));
    h.answer_disc(SECOND, &changed(fs::read_to_string(h.tools().join("thediscdb-season-d2.json")).unwrap()));
    fs::create_dir(h.shows().join(SHOW)).unwrap();
    h
}

/// Puts the show's second disc in and waits until its first decision has held, filed or failed it: the job's ID and
/// that state.
fn second_stop(h: &Harness) -> (String, String) {
    h.insert("tok1", SECOND);
    let id = format!("{}-1", h.fingerprint(SECOND).to_ascii_lowercase());
    let state = stopped_after(h, &id, 1);
    h.settle();
    (id, state)
}

/// The ID of the job of the show's second disc, which is held for `folder_found` alone.
fn second_held_for_the_folder(h: &Harness) -> String {
    let (id, state) = second_stop(h);
    assert_eq!(state, "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(common::decided_reasons(h, &id), [[ReviewReason::FolderFound]]);
    id
}

/// The names of the episodes below the show's folder `name`.
fn episodes_in(h: &Harness, name: &str) -> BTreeSet<String> {
    files_under(&h.shows().join(name)).iter().map(|file| file.rsplit(['/', '\\']).next().unwrap().to_string()).collect()
}

/// The file names of the episodes `codes`.
fn episodes(codes: &[&str]) -> BTreeSet<String> {
    codes.iter().map(|code| format!("{SHOW} - {code}.mkv")).collect()
}

const FIRST_DISC: [&str; 3] = ["S01E01 - First", "S01E02-E03 - Second and Third", "S01E04 - Fourth"];
const SECOND_DISC: [&str; 3] = ["S01E05 - Fifth", "S01E06-E07 - Sixth and Seventh", "S01E08 - Eighth"];

/// What job.log says when the engine decides a waiting job again by itself (LF-R13).
const KNOWN_NOW: &str = "the folder of this film or show is known now, so the job is decided again";

/// The approvals the job was given, as its transitions have them: the answers and the approved reasons.
fn approvals(h: &Harness, id: &str) -> Vec<(Overrides, Vec<ReviewReason>)> {
    let approval = |event| match event {
        Some(Event::ReviewApproved { overrides, approved_reasons }) => Some((overrides, approved_reasons)),
        _ => None,
    };
    h.transitions(id).into_iter().filter_map(|line| approval(line.event)).collect()
}

/// LF-R12: the folder that the first disc of a show was given is the next one's, with no question and no listing.
#[test]
fn the_second_disc_of_a_show_is_not_asked() {
    let h = two_discs_and_a_folder(|answer| answer);
    let shows = h.shows().to_str().unwrap().to_string();
    let first = show_filed_by_hand(&h, "Season 1");
    assert_eq!(h.shares().listings(&shows), 1);
    let (second, state) = second_stop(&h);
    assert_eq!(state, "Filed", "{:?}", h.record(&second).message);
    assert_eq!(names_in(&h.shows()), set(&[SHOW]));
    assert_eq!(names_in(&h.shows().join(SHOW)), set(&["Season 1"]));
    assert_eq!(episodes_in(&h, SHOW), &episodes(&FIRST_DISC) | &episodes(&SECOND_DISC));
    assert_eq!(h.shares().listings(&shows), 1, "the second disc listed nothing");
    assert_eq!(said(&h, &second), [format!("{SHOW} (remembered)")]);
    assert_eq!(entries(&h), [json!(["tv", 900201, SHOW, "answer", first])]);
}

/// LF-R13: two discs of a show wait for the same answer. The first one's answer files both, and the second one's
/// review.json gets no line, since nobody reviewed it.
#[test]
fn discs_that_wait_together_take_the_first_answer() {
    let h = two_discs_and_a_folder(|answer| answer);
    let (first, second) = (held_for_the_folder(&h), second_held_for_the_folder(&h));
    let sent = h.notifications().len();
    approve_using(&h, &first, SHOW);
    wait_filed(&h, &first);
    assert_eq!(stopped_after(&h, &second, 2), "Filed", "{:?}", h.record(&second).message);
    h.settle();
    assert_eq!(names_in(&h.shows()), set(&[SHOW]));
    assert_eq!(episodes_in(&h, SHOW), &episodes(&FIRST_DISC) | &episodes(&SECOND_DISC));
    assert!(!h.job_dir(&second).join("review.json").exists());
    assert_eq!(approvals(&h, &second), [(Overrides::default(), vec![])]);
    assert_eq!(said(&h, &second)[1..], [KNOWN_NOW.to_string(), format!("{SHOW} (remembered)")]);
    assert_eq!(entries(&h), [json!(["tv", 900201, SHOW, "answer", first])]);
    assert_eq!(h.notifications().len(), sent + 2, "one for each filed job: {:?}", h.notifications());
    assert!(!said(&h, &first).contains(&KNOWN_NOW.to_string()));
}

/// LF-R13: a disc that something else holds too waits for its answer, also when that was approved before. That approval
/// is not lost: the next one needs no word about the folder.
#[test]
fn a_disc_with_a_second_reason_stays_held() {
    // TheDiscDB gives the title of 44 minutes two episodes, and the one of 88 minutes one.
    let h = two_discs_and_a_folder(|answer| {
        let changed = answer.replace(r#""episode":"5""#, r#""episode":"5-6""#);
        let changed = changed.replace(r#""episode":"6-7""#, r#""episode":"7""#);
        assert_eq!((changed.matches("5-6").count(), changed.matches("6-7").count()), (1, 0), "{answer}");
        changed
    });
    let first = held_for_the_folder(&h);
    let (second, state) = second_stop(&h);
    assert_eq!(state, "NeedsReview", "{:?}", h.record(&second).message);
    let both = vec![ReviewReason::FolderFound, ReviewReason::EpisodeLengthOff];
    assert_eq!(common::decided_reasons(&h, &second), [both.clone()]);
    approve(&h, &second, json!({}));
    assert_eq!(stopped_after(&h, &second, 2), "NeedsReview", "{:?}", h.record(&second).message);
    h.settle();
    let lines = h.transitions(&second).len();
    approve_using(&h, &first, SHOW);
    wait_filed(&h, &first);
    h.settle();
    assert_eq!((logged_state(&h, &second).as_str(), h.transitions(&second).len()), ("NeedsReview", lines));
    assert!(!said(&h, &second).contains(&KNOWN_NOW.to_string()));
    approve(&h, &second, json!({}));
    assert_eq!(stopped_after(&h, &second, 3), "Filed", "{:?}", h.record(&second).message);
    assert_eq!(approvals(&h, &second), [(Overrides::default(), both.clone()), (Overrides::default(), both)]);
    assert_eq!(names_in(&h.shows()), set(&[SHOW]));
}

/// LF-R13: what the user said earlier of a waiting disc holds when the engine decides it again by itself.
#[test]
fn a_freed_disc_keeps_its_earlier_answers() {
    let h = two_discs_and_a_folder(|answer| answer);
    let (first, second) = (held_for_the_folder(&h), second_held_for_the_folder(&h));
    let without_the_last = json!({"titles": [common::not_wanted(2)]});
    approve(&h, &second, without_the_last);
    assert_eq!(stopped_after(&h, &second, 2), "NeedsReview", "{:?}", h.record(&second).message);
    h.settle();
    assert_eq!(common::decided_reasons(&h, &second)[1], [ReviewReason::FolderFound]);
    let review = fs::read(h.job_dir(&second).join("review.json")).unwrap();
    approve_using(&h, &first, SHOW);
    wait_filed(&h, &first);
    assert_eq!(stopped_after(&h, &second, 3), "Filed", "{:?}", h.record(&second).message);
    h.settle();
    assert_eq!(episodes_in(&h, SHOW), &episodes(&FIRST_DISC) | &episodes(&SECOND_DISC[..2]));
    assert_eq!(fs::read(h.job_dir(&second).join("review.json")).unwrap(), review, "no line for a review nobody made");
    let given = approvals(&h, &second);
    assert!(given.len() == 2 && !given[0].0.titles.is_empty(), "{given:?}");
    assert_eq!(given[1], (given[0].0.clone(), vec![]), "the same answers, and no reason that nobody approved");
}

/// Two answers one after the other: the second disc's own answer waits for its turn while the first is filed. It
/// counts, not the first one's folder, and as the newest it is what is remembered.
#[test]
fn a_disc_that_was_answered_already_keeps_its_own_answer() {
    let h = two_discs_and_a_folder(|answer| answer);
    let (first, second) = (held_for_the_folder(&h), second_held_for_the_folder(&h));
    let namers = format!("{SHOW} {{tmdb-900201}}");
    let hold = common::ProbeHold::on(&h, &common::FILE_HEADER);
    approve_using(&h, &first, SHOW);
    assert!(hold.wait_reached(), "the first disc's partial file is never checked");
    approve(&h, &second, json!({"folder": "new"}));
    hold.release();
    wait_filed(&h, &first);
    wait_filed(&h, &second);
    h.settle();
    assert_eq!((episodes_in(&h, SHOW), episodes_in(&h, &namers)), (episodes(&FIRST_DISC), episodes(&SECOND_DISC)));
    assert!(!said(&h, &second).contains(&KNOWN_NOW.to_string()));
    let own = Overrides { folder: Some(FolderAnswer::New), ..Overrides::default() };
    assert_eq!(approvals(&h, &second), [(own, vec![ReviewReason::FolderFound])]);
    assert_eq!(entries(&h), [json!(["tv", 900201, null, "answer", second])]);
}

/// LF-R13: two discs were both answered with a folder that was renamed before they were filed, so each asks again. The
/// second one's own answer counts before what is remembered: decided again it would only ask once more. So it waits for
/// its own next answer.
#[test]
fn a_disc_with_an_answer_of_its_own_is_not_freed() {
    let h = two_discs_and_a_folder(|answer| answer);
    let (first, second) = (held_for_the_folder(&h), second_held_for_the_folder(&h));
    fs::rename(h.shows().join(SHOW), h.shows().join(RENAMED)).unwrap();
    for id in [&first, &second] {
        approve_using(&h, id, SHOW);
        assert_eq!(stopped_after(&h, id, 2), "NeedsReview", "{:?}", h.record(id).message);
        h.settle();
        assert_eq!(folder_json(&h, id)["gone"], SHOW);
    }
    let (lines, sent) = (h.transitions(&second).len(), h.notifications().len());
    approve_using(&h, &first, RENAMED);
    wait_filed(&h, &first);
    h.settle();
    assert_eq!(entries(&h), [json!(["tv", 900201, RENAMED, "answer", first])]);
    assert_eq!((logged_state(&h, &second).as_str(), h.transitions(&second).len()), ("NeedsReview", lines));
    assert_eq!(h.notifications().len(), sent + 1, "for the filed job alone: {:?}", h.notifications());
    assert!(!said(&h, &second).contains(&KNOWN_NOW.to_string()));

    approve_using(&h, &second, RENAMED);
    wait_filed(&h, &second);
    h.settle();
    assert_eq!(names_in(&h.shows()), set(&[RENAMED]));
    assert_eq!(entries(&h), [json!(["tv", 900201, RENAMED, "answer", second])]);
}

/// The show's season 2: four episodes of 44 minutes.
const SEASON_TWO: &str = r#"{"season_number":2,"episodes":[
    {"episode_number":1,"name":"Later One","runtime":44},{"episode_number":2,"name":"Later Two","runtime":44},
    {"episode_number":3,"name":"Later Three","runtime":44},{"episode_number":4,"name":"Later Four","runtime":44}]}"#;

/// LF-R13: the second disc is answered while the first is filed, and TMDb is still asked for that answer's season. The
/// disc is not decided again without it: the answer is taken once TMDb has given the season.
#[test]
fn a_disc_that_is_being_answered_is_not_freed() {
    let h = two_discs_and_a_folder(|answer| answer);
    let (first, second) = (held_for_the_folder(&h), second_held_for_the_folder(&h));
    let season = season_url(900201, 2);
    h.http().answer(&season, 200, SEASON_TWO.as_bytes());
    let gate = h.http().gate(&season);
    let titles = [common::episodes(0, 2, &[1]), common::episodes(1, 2, &[2, 3]), common::episodes(2, 2, &[4])];
    let mut c = Client::open(&h);
    c.snapshot();
    let answer = json!({"job": second, "action": "approve", "overrides": {"titles": titles}});
    let asked = c.send("review_action", answer);
    h.wait("TMDb asked for the season", |h| h.http().requests().iter().any(|(url, _)| *url == season));
    let lines = h.transitions(&second).len();
    approve_using(&h, &first, SHOW);
    wait_filed(&h, &first);
    h.settle();
    assert_eq!((logged_state(&h, &second).as_str(), h.transitions(&second).len()), ("NeedsReview", lines));
    assert!(!said(&h, &second).contains(&KNOWN_NOW.to_string()));

    gate.open();
    let (_, reply) = c.reply_to(asked);
    assert!(matches!(reply, Reply::Ok { .. }), "{reply:?}");
    wait_filed(&h, &second);
    h.settle();
    let later = ["S02E01 - Later One", "S02E02-E03", "S02E04 - Later Four"];
    assert_eq!(episodes_in(&h, SHOW), &episodes(&FIRST_DISC) | &episodes(&later));
}

/// Files the show's job again without the title `title`, and waits for the end of its `rounds`-th re-filing.
fn filed_again_without(h: &Harness, id: &str, title: u32, rounds: usize) {
    let mut c = Client::open(h);
    c.snapshot();
    let overrides = json!({"titles": [common::not_wanted(title)]});
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(common::refiling_end(h, id, rounds), "Filed", "{:?}", h.record(id).message);
}

/// LF-R12: the folder answer stays in review.json, so a job that is filed again for another answer comes with it once
/// more. It takes back nothing that was said since: an entry that was forgotten stays forgotten, and that of another
/// job stays.
#[test]
fn a_job_filed_again_in_its_folder_writes_no_entry() {
    let h = Harness::with_shows(fake_tool(), &["movie-direct", "tv-mapped-season"], json!({}));
    let id = show_filed_by_hand(&h, "Season 1");
    assert_eq!(entries(&h).len(), 1);
    write_entries(&h, &[]);
    filed_again_without(&h, &id, 2, 1);
    h.settle();
    assert_eq!(episodes_in(&h, SHOW), episodes(&FIRST_DISC[..2]));
    assert_eq!(entries(&h), Vec::<Value>::new(), "an entry that was forgotten does not come back");

    write_entries(&h, &[by_another(&h.shows(), "tv", 900201, Value::Null)]);
    let before = fs::read(remembered(&h)).unwrap();
    filed_again_without(&h, &id, 1, 2);
    h.settle();
    assert_eq!(episodes_in(&h, SHOW), episodes(&FIRST_DISC[..1]));
    assert_eq!(fs::read(remembered(&h)).unwrap(), before, "the newer entry of another job stays");
}

/// LF-R13: an entry whose folder is gone frees a waiting job as well, once for each filing. Its decision then asks
/// again and says which folder is gone, and nothing goes round. The filing did not write that entry itself.
#[test]
fn an_entry_whose_folder_is_gone_frees_a_job_once_for_each_filing() {
    let h = two_discs_and_a_folder(|answer| answer);
    let first = show_filed_by_hand(&h, "Season 1");
    write_entries(&h, &[]);
    let second = second_held_for_the_folder(&h);
    write_entries(&h, &[by_another(&h.shows(), "tv", 900201, json!(RENAMED))]);
    for round in 1..=2 {
        filed_again_without(&h, &first, 3 - round as u32, round);
        assert_eq!(stopped_after(&h, &second, round + 1), "NeedsReview", "{:?}", h.record(&second).message);
        h.settle();
        assert_eq!(common::decided_reasons(&h, &second), vec![[ReviewReason::FolderFound]; round + 1]);
        let kept = folder_json(&h, &second);
        assert_eq!((&kept["gone"], &kept["open"], &kept["using"]), (&json!(RENAMED), &json!(true), &Value::Null));
        assert_eq!(said(&h, &second).iter().filter(|line| *line == KNOWN_NOW).count(), round);
    }
    assert_eq!(names_in(&h.shows()), set(&[SHOW]));
}

/// The show's job, answered with its folder and stopped when the partial files are checked, before File.
fn show_stopped_before_filing() -> (Harness, String) {
    let h = Harness::with_shows(fake_tool(), &["movie-direct", "tv-mapped-season"], json!({}));
    fs::create_dir(h.shows().join(SHOW)).unwrap();
    let id = held_for_the_folder(&h);
    h.stop_at_event(|event| matches!(event, Event::FileVerified));
    approve_using(&h, &id, SHOW);
    h.stopped_at_event("FileVerified");
    assert_eq!(files_under(&h.shows().join(".lazymkv-partial")).len(), 3);
    (h, id)
}

/// `show_stopped_before_filing`, whose filing then failed after the first episode, and whose folder was called `name`
/// before the retry: the retry holds the job, and moves and deletes nothing in the library.
fn show_renamed_between_two_episodes(name: &str) -> (Harness, String) {
    let (h, id) = show_stopped_before_filing();
    let renames = AtomicUsize::new(0);
    h.file_rename_with(move |_, _| {
        let cut = renames.fetch_add(1, Ordering::SeqCst) == 1;
        cut.then(|| Err(std::io::Error::other("the share hiccuped")))
    });
    h.restart();
    h.wait("Failed or Filed", |h| ["Failed", "Filed"].contains(&logged_state(h, &id).as_str()));
    h.settle();
    assert_eq!((logged_state(&h, &id).as_str(), episodes_in(&h, SHOW)), ("Failed", episodes(&FIRST_DISC[..1])));
    fs::rename(h.shows().join(SHOW), h.shows().join(name)).unwrap();

    let lines = h.transitions(&id).len();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    h.wait("the retry has ended", |h| {
        let state = logged_state(h, &id);
        h.transitions(&id).len() > lines + 1 && ["NeedsReview", "Failed", "Filed"].contains(&state.as_str())
    });
    h.settle();
    assert!(held_at_filing(&h, &id), "{:?}", h.record(&id).message);
    assert_eq!(folder_json(&h, &id)["gone"], SHOW);
    assert_eq!((names_in(&h.shows()), episodes_in(&h, name)), (set(&[name]), episodes(&FIRST_DISC[..1])));
    (h, id)
}

/// LF-R11 for a show that was cut short between two episodes: the first one went away with the folder, so its partial
/// file and its file in the library are both not found. That is no failure: the job asks which folder it goes in.
#[test]
fn a_show_whose_folder_is_renamed_between_two_episodes_asks_again() {
    // The folder has its name back: the first episode's file is the job's own there, so it is replaced in place.
    let (h, id) = show_renamed_between_two_episodes(RENAMED);
    fs::rename(h.shows().join(RENAMED), h.shows().join(SHOW)).unwrap();
    approve(&h, &id, json!({}));
    wait_filed(&h, &id);
    h.settle();
    assert_eq!((names_in(&h.shows()), episodes_in(&h, SHOW)), (set(&[SHOW]), episodes(&FIRST_DISC)));

    // The folder under its new name is picked: the first episode is there already, so the job is held for it, and it is
    // neither filed twice nor deleted.
    let other = "Stand-in Show";
    let (h, id) = show_renamed_between_two_episodes(other);
    let decided = common::decided_reasons(&h, &id).len();
    approve_using(&h, &id, other);
    assert_eq!(stopped_after(&h, &id, decided + 1), "NeedsReview", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(common::decided_reasons(&h, &id)[decided], [ReviewReason::PathCollision]);
    assert_eq!((names_in(&h.shows()), episodes_in(&h, other)), (set(&[other]), episodes(&FIRST_DISC[..1])));

    // A new folder is asked for: it gets every episode, and what is in the renamed folder stays there.
    let (h, id) = show_renamed_between_two_episodes(RENAMED);
    approve(&h, &id, json!({"folder": "new"}));
    wait_filed(&h, &id);
    h.settle();
    let namers = format!("{SHOW} {{tmdb-900201}}");
    assert_eq!(names_in(&h.shows()), set(&[RENAMED, &namers]));
    assert_eq!(episodes_in(&h, &namers), episodes(&FIRST_DISC));
    assert_eq!(episodes_in(&h, RENAMED), episodes(&FIRST_DISC[..1]));
}

/// LF-R12: a job that fails after its first title is filed remembers nothing.
#[test]
fn a_job_that_fails_between_two_titles_remembers_nothing() {
    let (h, id) = show_stopped_before_filing();
    let partials = h.shows().join(".lazymkv-partial");
    let second = h.record(&id).titles[1].key.clone();
    let of_the_second = files_under(&partials).into_iter().find(|file| file.contains(&second)).unwrap();
    fs::remove_file(partials.join(of_the_second)).unwrap();
    h.restart();
    h.wait("Failed or Filed", |h| ["Failed", "Filed"].contains(&logged_state(h, &id).as_str()));
    h.settle();
    assert_eq!(logged_state(&h, &id), "Failed");
    assert_eq!(episodes_in(&h, SHOW), episodes(&FIRST_DISC[..1]));
    assert!(!remembered(&h).exists());
}

/// LF-R12: a first filing that was cut short after its first title goes on later. That title is then in the folder
/// already, and the folder is remembered all the same.
#[test]
fn a_first_filing_that_was_cut_short_is_remembered_when_it_goes_on() {
    let (h, id) = show_stopped_before_filing();
    let shows = h.shows().to_str().unwrap().to_string();
    h.shares().set_reach_after(&shows, 1, Reach::Unreachable("cable out".into()));
    h.restart();
    h.wait("AwaitingShare", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    let in_library = |h: &Harness| h.record(&id).titles.iter().filter(|title| title.in_library.is_some()).count();
    assert_eq!((in_library(&h), remembered(&h).exists()), (1, false));
    h.shares().set_reach(&shows, Reach::Reachable);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), 3);
    assert_eq!(entries(&h), [json!(["tv", 900201, SHOW, "answer", id])]);
}

/// LF-R12: a show that moves to a new folder is cut short between two of its files. Once the filing goes on, the new
/// folder is what the job says: also when all that it had filed before had moved and only a title that is new was
/// left, and when some of it had not moved yet and the earlier entry was forgotten.
#[test]
fn a_move_that_was_cut_short_is_remembered_when_it_goes_on() {
    let namers = format!("{SHOW} {{tmdb-900201}}");
    for (moved, forgotten) in [(2, false), (1, true)] {
        let h = Harness::with_shows(fake_tool(), &["movie-direct", "tv-mapped-season"], json!({}));
        fs::create_dir(h.shows().join(SHOW)).unwrap();
        let id = held_for_the_folder(&h);
        approve(&h, &id, json!({"folder": {"use": SHOW}, "titles": [common::not_wanted(2)]}));
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(episodes_in(&h, SHOW), episodes(&FIRST_DISC[..2]));
        assert_eq!(entries(&h), [json!(["tv", 900201, SHOW, "answer", id])]);
        if forgotten {
            write_entries(&h, &[]);
        }

        let renames = AtomicUsize::new(0);
        h.file_rename_with(move |_, _| {
            let cut = renames.fetch_add(1, Ordering::SeqCst) == moved;
            cut.then(|| Err(std::io::Error::other("the share hiccuped")))
        });
        h.restart();
        let mut c = Client::open(&h);
        c.snapshot();
        let overrides = json!({"folder": "new", "titles": [common::episodes(2, 1, &[4])]});
        c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
        assert_eq!(common::refiling_end(&h, &id, 1), "Failed");
        h.settle();
        assert_eq!(episodes_in(&h, &namers), episodes(&FIRST_DISC[..moved]));
        let before = if forgotten { vec![] } else { vec![json!(["tv", 900201, SHOW, "answer", id])] };
        assert_eq!(entries(&h), before, "nothing is said until every title is filed");

        c.ok("retry", json!({"job": id}));
        wait_filed(&h, &id);
        h.settle();
        assert_eq!((names_in(&h.shows()), episodes_in(&h, &namers)), (set(&[&namers]), episodes(&FIRST_DISC)));
        assert_eq!(entries(&h), [json!(["tv", 900201, null, "answer", id])], "{moved} moved before the cut");
    }
}

/// Files movie-direct's job again with `overrides` and waits for the end of its `rounds`-th re-filing, which must be
/// Filed.
fn filed_again(h: &Harness, id: &str, overrides: Value, rounds: usize) {
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(common::refiling_end(h, id, rounds), "Filed", "{:?}", h.record(id).message);
    h.settle();
}

/// Review Focus 4: the user picks a folder, then corrects the film. What the job remembered of the wrong film goes,
/// also when nothing is remembered of the right one. An entry that another job wrote stays.
#[test]
fn a_film_filed_again_as_another_leaves_no_folder_behind() {
    for with_a_folder in [true, false] {
        let folders = if with_a_folder { vec![BY_HAND, ANOTHERS] } else { vec![BY_HAND] };
        let h = movies_with(&[], &folders);
        h.http().answer(&record_url(ANOTHER), 200, &common::film_record(ANOTHER.id, "Another Synthetic Movie", 119));
        let id = held_for_the_folder(&h);
        approve_using(&h, &id, BY_HAND);
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(entries(&h), [json!(["movie", 900001, BY_HAND, "answer", id])]);
        let file: Value = serde_json::from_slice(&fs::read(remembered(&h)).unwrap()).unwrap();
        write_entries(&h, &[file["folders"][0].clone(), by_another(h.library(), "movie", 900003, json!("Third"))]);

        let mut overrides = json!({"identity": ANOTHER});
        if with_a_folder {
            overrides["folder"] = json!({"use": ANOTHERS});
        }
        filed_again(&h, &id, overrides, 1);
        assert_eq!(h.record(&id).plan.unwrap().identity.tmdb, Some(ANOTHER));
        let mut left = vec![json!(["movie", 900003, "Third", "answer", "another-1"])];
        if with_a_folder {
            left.push(json!(["movie", 900002, ANOTHERS, "answer", id]));
        }
        assert_eq!(entries(&h), left, "with a folder of the other film: {with_a_folder}");
    }
}

/// The same when the user keeps the film in the folder they had picked: that is the other film's folder from now on.
#[test]
fn a_film_corrected_within_its_folder_is_remembered_as_the_other_film() {
    let h = movies_with(&[], &[BY_HAND]);
    h.http().answer(&record_url(ANOTHER), 200, &common::film_record(ANOTHER.id, "Another Synthetic Movie", 119));
    let id = held_for_the_folder(&h);
    approve_using(&h, &id, BY_HAND);
    wait_filed(&h, &id);
    h.settle();
    filed_again(&h, &id, json!({"identity": ANOTHER, "folder": {"use": BY_HAND}}), 1);
    assert_eq!(movies(&h), set(&[BY_HAND]));
    assert_eq!(entries(&h), [json!(["movie", 900002, BY_HAND, "answer", id])]);
}

/// LF-R14: `folder=new` on a filed job files it in the namer's folder and deletes the job's own old file. A file that a
/// person put beside it stays, with its folder, and a folder that is left empty goes. The next disc is not asked.
#[test]
fn a_filed_film_moves_to_a_new_folder_when_told() {
    for beside in [true, false] {
        let h = movies_with(&[], &[BY_HAND]);
        let id = held_for_the_folder(&h);
        approve_using(&h, &id, BY_HAND);
        wait_filed(&h, &id);
        h.settle();
        if beside {
            fs::write(h.library().join(BY_HAND).join("notes.txt"), b"by hand").unwrap();
        }
        filed_again(&h, &id, json!({"folder": "new"}), 1);
        assert_eq!(fs::read(h.library().join(FINAL)).unwrap(), FILM);
        assert!(!film_in(&h, BY_HAND).exists());
        if beside {
            assert_eq!(movies(&h), set(&[BY_HAND, NAMERS]));
            assert_eq!(names_in(&h.library().join(BY_HAND)), set(&["notes.txt"]));
        } else {
            assert_eq!(movies(&h), set(&[NAMERS]));
        }
        assert_eq!(entries(&h), [json!(["movie", 900001, null, "answer", id])]);
        if !beside {
            continue;
        }
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("rip_again", json!({"job": id}));
        h.remove("tok0");
        h.insert("tok0", "movie-direct");
        h.deliver();
        let next = id.replace("-1", "-2");
        assert_eq!(stopped_after(&h, &next, 1), "NeedsReview", "{:?}", h.record(&next).message);
        h.settle();
        assert_eq!(common::decided_reasons(&h, &next), [[ReviewReason::PathCollision]], "not asked for the folder");
        assert_eq!(h.shares().listings(&library_text(&h)), 1, "only the first decision listed the library");
    }
}

/// LF-R12 and LF-R14: a film that was moved to a new folder is moved back. Each time the latest answer is remembered.
#[test]
fn a_film_moved_to_a_new_folder_and_back_is_remembered_where_it_is() {
    let h = movies_with(&[], &[BY_HAND]);
    let id = held_for_the_folder(&h);
    approve_using(&h, &id, BY_HAND);
    wait_filed(&h, &id);
    h.settle();
    fs::write(h.library().join(BY_HAND).join("notes.txt"), b"by hand").unwrap();
    for (rounds, answer, film, folder) in [
        (1, json!("new"), h.library().join(FINAL), Value::Null),
        (2, json!({"use": BY_HAND}), film_in(&h, BY_HAND), json!(BY_HAND)),
    ] {
        filed_again(&h, &id, json!({"folder": answer}), rounds);
        assert_eq!(fs::read(&film).unwrap(), FILM);
        assert_eq!(entries(&h), [json!(["movie", 900001, folder, "answer", id])]);
    }
    assert_eq!(movies(&h), set(&[BY_HAND]), "the new folder was left empty");
    assert_eq!(names_in(&h.library().join(BY_HAND)).len(), 2, "the film beside the notes");
}

/// LF-R14: `folders` lists the entries that count, by title and then ID, and `folder_action` forgets one, listed or
/// not. An ID that no entry has is refused as it was given, and nothing but the entry changes.
#[test]
fn the_remembered_folders_are_listed_and_forgotten() {
    let h = Harness::with_shows(fake_tool(), &["movie-direct", "tv-mapped-season"], json!({}));
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("folders", Value::Null), json!([]));
    let refused = |id: &str| format!("no folder is remembered as {id}");
    let forget = |id: &str| json!({"id": id, "action": "forget"});
    assert_eq!(c.err("folder_action", forget("movie-900001")), refused("movie-900001"));
    assert!(!remembered(&h).exists(), "a refusal writes nothing");

    let elsewhere = h.library().parent().unwrap().join("Old Movies");
    let titled = |title: &str, mut entry: Value| {
        entry["title"] = json!(title);
        entry
    };
    fs::create_dir(h.library().join("Beta by Hand")).unwrap();
    write_entries(&h, &[
        titled("Beta", by_another(h.library(), "movie", 900010, json!("Beta by Hand"))),
        titled("Alpha", by_another(&h.shows(), "tv", 900001, json!("Alpha by Hand"))),
        titled("Gamma", by_another(&elsewhere, "movie", 900003, json!("Gamma by Hand"))),
        // The root of the other kind is not the current one of this kind.
        titled("Delta", by_another(&h.shows(), "movie", 900004, json!("Delta by Hand"))),
        titled("Alpha", by_another(h.library(), "movie", 900002, Value::Null)),
    ]);
    let rows = json!([
        {"id": "movie-900002", "kind": "movie", "title": "Alpha", "folder": null},
        {"id": "tv-900001", "kind": "tv", "title": "Alpha", "folder": "Alpha by Hand"},
        {"id": "movie-900010", "kind": "movie", "title": "Beta", "folder": "Beta by Hand"},
    ]);
    assert_eq!(c.ok("folders", Value::Null), rows);

    let other = c.err("folder_action", json!({"id": "movie-900010", "action": "close"}));
    assert_eq!(other, "folder_action takes forget, not close");
    let other = c.err("folder_action", json!({"id": "nothing", "action": "Forget"}));
    assert_eq!(other, "folder_action takes forget, not Forget");
    for id in ["movie-900001", "tv-900010", "900010", "movie-0900010", "MOVIE-900010", "movie-900010 ", "../x", ""] {
        assert_eq!(c.err("folder_action", forget(id)), refused(id));
    }
    assert_eq!(entries(&h).len(), 5);
    for id in ["movie-900010", "movie-900003"] {
        assert_eq!(c.ok("folder_action", forget(id)), Value::Null);
        assert_eq!(c.err("folder_action", forget(id)), refused(id));
    }
    assert_eq!(c.ok("folders", Value::Null), json!([rows[0], rows[1]]));
    let ids: Vec<Value> = entries(&h).iter().map(|entry| entry[1].clone()).collect();
    assert_eq!(ids, [900001, 900004, 900002]);
    assert!(h.library().join("Beta by Hand").is_dir(), "forgetting touches no folder");

    fs::write(remembered(&h), "{").unwrap();
    for said in [c.err("folders", Value::Null), c.err("folder_action", forget("movie-900002"))] {
        assert!(said.starts_with(&format!("{}: ", remembered(&h).display())), "{said}");
    }
    assert_eq!(fs::read_to_string(remembered(&h)).unwrap(), "{");
}

/// LF-R14: after `forget` the film's next disc is looked up again, and the filed job is as it was.
#[test]
fn a_forgotten_folder_is_looked_up_again() {
    let h = two_discs_and_a_folder(|answer| answer);
    let first = show_filed_by_hand(&h, "Season 1");
    let state = fs::read(h.job_dir(&first).join("state.json")).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("folder_action", json!({"id": "tv-900201", "action": "forget"})), Value::Null);
    second_held_for_the_folder(&h);
    assert_eq!(episodes_in(&h, SHOW), episodes(&FIRST_DISC));
    assert_eq!(fs::read(h.job_dir(&first).join("state.json")).unwrap(), state);
}
