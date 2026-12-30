//! Whole jobs through a fix-after, over the stand-ins (phase 3 design, part 7; part 13 item 3's ending: "a filed
//! stand-in job is changed and its file replaced; a file that no longer matches its record is left alone"; rulings
//! T33-R4 to T33-R7). A disc with two English subtitle streams is filed, its review document is read from the engine,
//! an answer is built from an item of that document, and the job is filed again with `refinalise`.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{
    collision_item, dropping_the_first_kept, file_with_both_subtitles, file_with_one_subtitle,
    filed_with_both_subtitles, first_kept_subtitle, hold_two_subs, ident_follows_the_next_remux, refiling_end,
    remux_subtitle_tracks, subtitle_item_id, Client, FINAL,
};
use lazymkv_core::ipc::{Envelope, Reply};
use lazymkv_core::job::{Event, FailureClass, Held, State};
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review::{Note, ReviewReason};
use lazymkv_core::review_doc::{answers_of, HeldAs, ItemKind, ReviewDoc};
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

const KEY: &str = "t00-00800";

/// The film's folder under the library.
const FOLDER: &str = "Synthetic Movie (2001) {tmdb-900001}";

/// The bytes of the stand-in remux's file at the first filing (the scenario's `placeholder.mkv`).
const OLD: &[u8] = b"lazymkv-test-mkv";

/// The bytes of the stand-in remux's file at a re-filing (`remux_anew`): another size than `OLD`, so a test can tell
/// the two files apart by their bytes and by the size the record holds.
const NEW: &[u8] = b"lazymkv-refiled-file";

/// movie-direct with two English subtitle streams.
fn harness() -> Harness {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct", "movie-direct-two-subs"], settings)
}

/// A client that has read its snapshot.
fn client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// The engine's review document of `id`, read as the owner's tools read it.
fn document(c: &mut Client, id: &str) -> ReviewDoc {
    serde_json::from_value(c.ok("review", json!({"job": id}))).expect("the engine's document is a review document")
}

/// The stand-in remux writes `NEW` from now on.
fn remux_anew(h: &Harness) {
    fs::write(h.tools().join("placeholder.mkv"), NEW).unwrap();
}

/// The film's file under the copy label `n` (`... - 1080p <n>.mkv`).
fn copy_path(h: &Harness, n: u32) -> PathBuf {
    h.library().join(FOLDER).join(format!("{FOLDER} - 1080p {n}.mkv"))
}

/// The files of the film's folder.
fn folder_files(h: &Harness) -> BTreeSet<PathBuf> {
    fs::read_dir(h.library().join(FOLDER)).unwrap().map(|entry| entry.unwrap().path()).collect()
}

fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

/// The title's `in_library` path as the record holds it.
fn in_library(h: &Harness, id: &str) -> String {
    h.record(id).titles[0].in_library.clone().expect("the title has an in_library entry").path
}

/// The job's partial file of the title.
fn partial_of(h: &Harness, id: &str) -> PathBuf {
    h.library().join(".lazymkv-partial").join(format!("{id}-{KEY}.mkv.partial"))
}

/// The states the job entered after its last ReFinalise line.
fn states_since_refinalise(h: &Harness, id: &str) -> Vec<State> {
    let lines = h.transitions(id);
    let at = lines.iter().rposition(|line| matches!(line.event, Some(Event::ReFinalise { .. }))).expect("a ReFinalise");
    lines[at..].iter().map(|line| line.new.clone()).collect()
}

/// Waits until `id` is Filed or Failed; the test fails, with the job's message, unless it is Filed.
fn filed(h: &Harness, id: &str) {
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

/// The `overrides` of an answer of `word` to the collision item of `doc`.
fn answering_the_collision(doc: &ReviewDoc, word: &str) -> Value {
    let answers = answers_of(doc, &[(collision_item(doc).id, word.to_string())]).unwrap();
    assert_eq!(answers.overrides.collision.len(), 1, "{:?}", answers.overrides);
    serde_json::to_value(&answers.overrides).unwrap()
}

/// Reads the document of the filed job `id`, then sends `refinalise` with an answer dropping its first kept subtitle
/// stream, built from the document's item, with the stand-in remux set to keep one subtitle track and write `NEW`.
fn refinalise_dropping(h: &Harness, c: &mut Client, id: &str) {
    let doc = document(c, id);
    assert_eq!(doc.held, HeldAs::Filed);
    let overrides = dropping_the_first_kept(h, id, &doc);
    file_with_one_subtitle(h, id);
    remux_anew(h);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
}

/// Asserts that the job, filed again, was held at the gate with path_collision before any remux started.
fn assert_held_before_any_remux(h: &Harness, id: &str) {
    let record = h.record(id);
    assert_eq!(record.state, State::NeedsReview { held: Held::DispositionGate });
    assert!(record.titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::PathCollision));
    let states = states_since_refinalise(h, id);
    assert!(!states.contains(&State::Remuxing), "{states:?}");
    assert_eq!(remux_subtitle_tracks(h).len(), 1, "only the first filing's remux ran");
}

/// The design's first ending (part 13 item 3): a filed job's document lists every track and can be filed again; one
/// subtitle answer files it again, and its file is replaced at the same path.
#[test]
fn a_filed_job_is_changed_and_its_file_replaced() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let target = h.library().join(FINAL);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    assert_eq!(doc.held, HeldAs::Filed);
    assert_eq!(doc.cannot_refile, None);
    // The job was held for a reason and approved: the record carries it, and the sheet has no open point (T33-E27).
    assert!(h.record(&id).titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::SubtitleAmbiguous));
    assert!(!doc.points.is_empty() && doc.points.iter().all(|point| point.reasons.is_empty()), "{:?}", doc.points);
    let sheet = lazymkv_core::review_doc::render(&doc);
    assert!(sheet.lines().next().unwrap().ends_with(" Nothing is open."), "{sheet}");
    // Every track of the title is an item: each audio stream the decision kept or dropped, each subtitle stream; and
    // the title itself, as the film.
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    let mut tracks: BTreeSet<(&str, u32)> = BTreeSet::new();
    tracks.extend(decision.audio.kept.iter().map(|track| ("audio", track.stream)));
    tracks.extend(decision.audio.dropped.iter().map(|(stream, _)| ("audio", *stream)));
    tracks.extend(decision.subtitles.kept.iter().map(|track| ("subtitle", track.stream)));
    tracks.extend(decision.subtitles.dropped.iter().map(|(stream, _)| ("subtitle", *stream)));
    tracks.insert(("title", u32::MAX));
    let kind = |item: &lazymkv_core::review_doc::Item| match item.kind {
        ItemKind::Audio => "audio",
        ItemKind::Subtitle => "subtitle",
        ItemKind::Collision => "collision",
        ItemKind::Title => "title",
        ItemKind::Episode => "episode",
    };
    let items = doc.titles.iter().flat_map(|title| &title.items);
    let shown: BTreeSet<(&str, u32)> = items.map(|item| (kind(item), item.stream.unwrap_or(u32::MAX))).collect();
    assert_eq!(shown, tracks);
    assert_eq!(shown.iter().filter(|(kind, _)| *kind == "subtitle").count(), 2, "{shown:?}");
    let labels = h.job_dir(&id).join("review-labels.json");
    let labels_before = fs::read(&labels).ok();
    let earlier = in_library(&h, &id);
    let dropped = first_kept_subtitle(&h, &id);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    // One file in the film's folder, at the same path, and it is the new one.
    assert_eq!(folder_files(&h), BTreeSet::from([target.clone()]));
    assert_eq!(fs::read(&target).unwrap(), NEW);
    let title = h.record(&id).titles[0].clone();
    assert_eq!(title.filed.as_ref().map(|filed| PathBuf::from(&filed.path)), Some(target.clone()));
    let own = title.in_library.clone().unwrap();
    assert_eq!((PathBuf::from(&own.path), own.size), (target.clone(), NEW.len() as u64));
    let line = format!("{KEY}: {earlier} held the job's earlier file, which was replaced");
    assert_eq!(job_log(&h, &id).lines().filter(|l| *l == line).count(), 1, "{}", job_log(&h, &id));
    assert!(!partial_of(&h, &id).exists());
    // The first remux kept both subtitle tracks; the re-filing's keeps one.
    let remuxes = remux_subtitle_tracks(&h);
    assert_eq!(remuxes.len(), 2, "{remuxes:?}");
    assert!(remuxes[0].contains(','), "{remuxes:?}");
    assert!(!remuxes[1].is_empty() && !remuxes[1].contains(','), "{remuxes:?}");
    assert!(title.decision.unwrap().subtitles.dropped.iter().any(|(stream, _)| *stream == dropped));
    // The remembered file holds the drop; a drop gives no label, so review-labels.json is as it was.
    let fingerprint = h.record(&id).fingerprint;
    let path = h.data().join("remembered").join(format!("{fingerprint}.json"));
    let remembered: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let subtitles = remembered["titles"][0]["subtitles"].as_array().unwrap();
    assert_eq!(subtitles.iter().filter(|entry| entry["action"] == json!("drop")).count(), 1, "{remembered}");
    assert_eq!(fs::read(&labels).ok(), labels_before);
}

/// The design's second ending (part 13 item 3; Review Focus 2): a library file rewritten after the filing is no longer
/// the job's own, so the re-filing is held with path_collision before any remux and the file is never touched. A
/// keep-both answer then files the job under the copy label and leaves the changed file with the note old_file_kept.
#[test]
fn a_file_that_no_longer_matches_its_record_is_left_alone() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let target = h.library().join(FINAL);
    let earlier = in_library(&h, &id);
    let changed: &[u8] = b"the owner's own edit";
    fs::write(&target, changed).unwrap();
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "NeedsReview", "{:?}", h.record(&id).message);
    assert_held_before_any_remux(&h, &id);
    assert_eq!(fs::read(&target).unwrap(), changed);
    let doc = document(&mut c, &id);
    assert_eq!(doc.held, HeldAs::Gate);
    let file: Vec<String> =
        collision_item(&doc).evidence.iter().filter(|e| e.kind == "file").map(|e| e.text.clone()).collect();
    assert_eq!(file.len(), 1, "{doc:?}");
    assert!(file[0].starts_with(&format!("{} bytes, ", changed.len())), "{file:?}");
    // Keep both: the job files under the copy label, and the changed file stays with a note.
    let keep_both = answering_the_collision(&doc, "keep_both");
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": keep_both}));
    filed(&h, &id);
    let copy = copy_path(&h, 2);
    assert_eq!(fs::read(&copy).unwrap(), NEW);
    assert_eq!(fs::read(&target).unwrap(), changed);
    assert_eq!(folder_files(&h), BTreeSet::from([target.clone(), copy.clone()]));
    assert_eq!(in_library(&h, &id), copy.display().to_string());
    let line = format!("{KEY}: the earlier file {earlier} was left where it is: it no longer matches the job's record");
    assert_eq!(job_log(&h, &id).lines().filter(|l| *l == line).count(), 1, "{}", job_log(&h, &id));
    let notes = h.record(&id).notes;
    assert!(notes.iter().any(|noted| noted.note == Note::OldFileKept && noted.detail == line), "{notes:?}");
}

/// Ruling T33-R14: a re-filing held for a file that no longer matches its record is discarded at the gate. The job is
/// Discarded, the cleanup pass deletes its staging folder, and the library file stays with the owner's bytes; nothing
/// else in the film's folder changes.
#[test]
fn a_held_refiling_is_discarded_and_its_library_file_stays() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let target = h.library().join(FINAL);
    let changed: &[u8] = b"the owner's own edit";
    fs::write(&target, changed).unwrap();
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "NeedsReview", "{:?}", h.record(&id).message);
    assert_held_before_any_remux(&h, &id);
    let contents = |h: &Harness| -> Vec<(PathBuf, Vec<u8>)> {
        folder_files(h).into_iter().map(|path| (path.clone(), fs::read(&path).unwrap())).collect()
    };
    let before = contents(&h);
    assert_eq!(before, vec![(target.clone(), changed.to_vec())]);
    let staged = h.staging().join(&id);
    assert!(staged.is_dir());
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    assert_eq!(h.record(&id).state, State::Discarded);
    let deleted = format!("cleanup: {id}: deleted its staging folder");
    h.wait(&deleted, |h| h.engine_log().contains(&deleted));
    h.wait("the pass's end", |h| !h.busy());
    assert!(!staged.exists());
    assert_eq!(contents(&h), before, "the library file stays with the owner's bytes");
}

/// Review Focus 2: a file of the recorded size whose modification time is ten seconds later is not the job's own.
#[test]
fn the_same_size_at_another_time_is_not_the_jobs_own_file() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let target = h.library().join(FINAL);
    let file = fs::File::options().write(true).open(&target).unwrap();
    let later = file.metadata().unwrap().modified().unwrap() + Duration::from_secs(10);
    file.set_modified(later).unwrap();
    drop(file);
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "NeedsReview", "{:?}", h.record(&id).message);
    assert_held_before_any_remux(&h, &id);
    assert_eq!(fs::read(&target).unwrap(), OLD);
    assert_eq!(fs::metadata(&target).unwrap().modified().unwrap(), later);
}

/// movie-direct held for a file at its final path (`hold_two_subs`), answered keep_both and filed under the copy label
/// beside that file: the job's ID, the owner's file and the job's copy.
fn filed_beside_the_owners_file(h: &Harness) -> (String, PathBuf, PathBuf) {
    let (id, target) = hold_two_subs(h);
    let mut c = client(h);
    let doc = document(&mut c, &id);
    file_with_both_subtitles(h, &id);
    let keep_both = answering_the_collision(&doc, "keep_both");
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": keep_both}));
    filed(h, &id);
    let copy = copy_path(h, 2);
    assert_eq!(in_library(h, &id), copy.display().to_string());
    assert_eq!(fs::read(&copy).unwrap(), OLD);
    assert_eq!(fs::read(&target).unwrap(), b"owner's");
    (id, target, copy)
}

/// Task 9's own-file branch of `free_copy`: a job filed as `... 2.mkv` beside the owner's file keeps its keep-both
/// answer, so it is filed there again, replacing its own file, and no third copy is made.
#[test]
fn a_keep_both_job_is_filed_again_at_its_own_copy_path() {
    let h = harness();
    let (id, target, copy) = filed_beside_the_owners_file(&h);
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&copy).unwrap(), NEW);
    assert_eq!(fs::read(&target).unwrap(), b"owner's");
    assert!(!copy_path(&h, 3).exists());
    assert_eq!(folder_files(&h), BTreeSet::from([target, copy.clone()]));
    assert_eq!(in_library(&h, &id), copy.display().to_string());
    let line = format!("{KEY}: {} held the job's earlier file, which was replaced", copy.display());
    assert_eq!(job_log(&h, &id).lines().filter(|l| *l == line).count(), 1, "{}", job_log(&h, &id));
}

/// T33-R6: the owner's file is gone, so the keep-both job's re-filing decides the plain path; the new file is filed
/// there and the job's copy, still its own, is deleted.
#[test]
fn a_keep_both_job_whose_collision_is_gone_moves_to_the_plain_path() {
    let h = harness();
    let (id, target, copy) = filed_beside_the_owners_file(&h);
    fs::remove_file(&target).unwrap();
    let earlier = in_library(&h, &id);
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), NEW);
    assert!(!copy.exists());
    assert_eq!(folder_files(&h), BTreeSet::from([target.clone()]));
    let now = in_library(&h, &id);
    // Compared as paths: `FINAL` joins its folder with '/', and the engine's path has '\\' there on Windows.
    assert_eq!(PathBuf::from(&now), target);
    let line = format!("{KEY}: deleted the job's earlier file {earlier}; the title is now filed as {now}");
    assert_eq!(job_log(&h, &id).lines().filter(|l| *l == line).count(), 1, "{}", job_log(&h, &id));
    assert!(h.record(&id).notes.iter().all(|noted| noted.note != Note::OldFileKept));
}

/// T33-R6: as above, with the job's copy rewritten first: it is no longer the job's own, so it is left with the note
/// old_file_kept, and both files are there.
#[test]
fn a_moved_job_whose_old_file_changed_keeps_it_with_a_note() {
    let h = harness();
    let (id, target, copy) = filed_beside_the_owners_file(&h);
    fs::remove_file(&target).unwrap();
    let changed: &[u8] = b"rewritten by another program";
    fs::write(&copy, changed).unwrap();
    let earlier = in_library(&h, &id);
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), NEW);
    assert_eq!(fs::read(&copy).unwrap(), changed);
    assert_eq!(folder_files(&h), BTreeSet::from([target.clone(), copy]));
    // Compared as paths, as in the test above.
    assert_eq!(PathBuf::from(in_library(&h, &id)), target);
    let line = format!("{KEY}: the earlier file {earlier} was left where it is: it no longer matches the job's record");
    assert_eq!(job_log(&h, &id).lines().filter(|l| *l == line).count(), 1, "{}", job_log(&h, &id));
    let notes = h.record(&id).notes;
    assert!(notes.iter().any(|noted| noted.note == Note::OldFileKept && noted.detail == line), "{notes:?}");
}

/// Z5: a second re-filing changes the other subtitle track, and the first re-filing's answer still holds.
#[test]
fn a_refiled_job_can_be_changed_a_second_time() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let target = h.library().join(FINAL);
    let first = first_kept_subtitle(&h, &id);
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    // The second answer gives the track left another role.
    let other = h.record(&id).titles[0].decision.clone().unwrap().subtitles.kept[0].clone();
    assert_ne!(other.stream, first);
    let role = if other.role == lazymkv_core::tracks::SubtitleRole::Sdh { "regular" } else { "sdh" };
    let doc = document(&mut c, &id);
    let answers = answers_of(&doc, &[(subtitle_item_id(&doc, other.stream), role.to_string())]).unwrap();
    assert_eq!(answers.overrides.subtitles.len(), 1, "{:?}", answers.overrides);
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    let labels = serde_json::to_value(&answers.labels).unwrap();
    ident_follows_the_next_remux(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides, "labels": labels}));
    assert_eq!(refiling_end(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    let kept: Vec<(u32, &str)> =
        decision.subtitles.kept.iter().map(|track| (track.stream, track.role.as_str())).collect();
    assert_eq!(kept, vec![(other.stream, role)], "the first answer's drop holds");
    assert!(decision.subtitles.dropped.iter().any(|(stream, _)| *stream == first), "{:?}", decision.subtitles);
    let review: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("review.json")).unwrap()).unwrap();
    let mut answered: Vec<(u64, String)> = review["overrides"]["subtitles"].as_array().unwrap().iter()
        .map(|entry| (entry["stream"].as_u64().unwrap(), entry["action"].as_str().unwrap().to_string()))
        .collect();
    answered.sort();
    let mut expected = vec![(first as u64, "drop".to_string()), (other.stream as u64, "keep".to_string())];
    expected.sort();
    assert_eq!(answered, expected, "{review}");
    // The approval, which was asked about both tracks (KP3-R9), and the two changes.
    assert_eq!(review["reviews"].as_array().unwrap().len(), 3, "{review}");
    assert_eq!(remux_subtitle_tracks(&h).len(), 3);
    assert_eq!(folder_files(&h), BTreeSet::from([target.clone()]));
    assert_eq!(fs::read(&target).unwrap(), NEW);
}

/// RF-R3 for a movie that is filed: a change is saved only at its grant, so while it waits for the slot the job is
/// Filed and says that it is answered (RF-R5), and the sheet it was made on takes no second change. Nor does that sheet
/// once the movie is filed again, and nothing of the refused change is saved. The sheet of now takes one.
#[test]
fn a_change_of_a_filed_movie_needs_its_present_stamp() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let (hold, _) = common::second_rip_holds_the_slot(&h, &id);
    let mut c = client(&h);
    let old = document(&mut c, &id);
    let change = |doc: &ReviewDoc, overrides: Value| {
        let stamp = doc.stamp.as_ref().expect("the sheet has a stamp");
        json!({"job": id, "action": "refinalise", "overrides": overrides, "stamp": stamp})
    };
    let refused = |c: &mut Client, change: Value| match c.request("review_action", change) {
        Reply::Error { message, code, .. } => (code, message),
        other => panic!("not refused: {other:?}"),
    };
    let answered = (Some(RefusalCode::AnsweredAlready), format!("job {id} was answered already"));
    let review = || fs::read_to_string(h.job_dir(&id).join("review.json")).unwrap();
    let first = change(&old, dropping_the_first_kept(&h, &id, &old));
    let before = review();
    file_with_one_subtitle(&h, &id);
    remux_anew(&h);
    c.ok("review_action", first.clone());
    let told = c.until("the change told", |push| push.kind == "job_update" && push.payload.get("answered").is_some());
    let told = &told.last().unwrap().payload;
    assert_eq!((&told["id"], &told["state"]["state"], &told["answered"]), (&json!(id), &json!("Filed"), &json!(true)));
    assert_eq!(refused(&mut c, first.clone()), answered);
    let waiting = document(&mut c, &id);
    let queued = (Some(RefusalCode::AnsweredAlready), format!("job {id} is already queued to file again"));
    assert_eq!(refused(&mut c, change(&waiting, first["overrides"].clone())), queued);
    assert_eq!(review(), before);
    hold.release();
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(common::seen(&h, &id).get("answered"), None);
    h.settle();
    let before = (review(), h.transitions(&id).len());
    assert_eq!(refused(&mut c, first), answered);
    assert_eq!((review(), h.transitions(&id).len()), before);
    // Both tracks were asked about and one is left: it is dropped too.
    let now = document(&mut c, &id);
    let last = change(&now, dropping_the_first_kept(&h, &id, &now));
    c.ok("review_action", last);
    refiling_end(&h, &id, 2);
}

/// RF-R5: a change whose answers cannot be saved at its grant is taken back: the movie is filed as it was, and the
/// clients are told that nothing waits.
#[test]
fn a_change_that_could_not_be_saved_is_taken_back() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let (hold, _) = common::second_rip_holds_the_slot(&h, &id);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let overrides = dropping_the_first_kept(&h, &id, &doc);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(common::seen(&h, &id)["answered"], json!(true));
    let review = h.job_dir(&id).join("review.json");
    fs::remove_file(&review).unwrap();
    fs::create_dir(&review).unwrap();
    let is_told = |answered: bool| {
        let id = id.clone();
        move |push: &Envelope| {
            push.kind == "job_update"
                && push.payload["id"] == json!(id)
                && push.payload.get("answered").is_some() == answered
        }
    };
    c.until("the change told", is_told(true));
    hold.release();
    let told = c.until("the change taken back", is_told(false));
    assert_eq!(told.last().unwrap().payload["state"]["state"], "Filed");
    assert_eq!(common::seen(&h, &id).get("answered"), None);
}

/// Review Focus 3 (Task 10's rule 2): a replacing rename that a program holding the file open refuses fails the step,
/// and both files stay; a retry then files the new file.
#[test]
fn a_program_that_holds_the_file_open_fails_the_step_and_a_retry_files_it() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let target = h.library().join(FINAL);
    let earlier = in_library(&h, &id);
    let refused = AtomicBool::new(false);
    h.file_replace_with(move |_, _| {
        let error = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "the file is open in another program");
        (!refused.swap(true, Ordering::SeqCst)).then_some(Err(error))
    });
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    let partial = partial_of(&h, &id);
    let sentence =
        format!("{} could not replace {earlier}: the file is open in another program", partial.display());
    assert_eq!(record.message.as_deref(), Some(sentence.as_str()));
    assert_eq!(fs::read(&target).unwrap(), OLD);
    assert_eq!(fs::read(&partial).unwrap(), NEW);
    c.ok("retry", json!({"job": id}));
    filed(&h, &id);
    assert_eq!(fs::read(&target).unwrap(), NEW);
    assert!(!partial.exists());
    assert_eq!(folder_files(&h), BTreeSet::from([target]));
    let own = h.record(&id).titles[0].in_library.clone().unwrap();
    assert_eq!((own.path, own.size), (earlier, NEW.len() as u64));
}

/// Review Focus 2: the library file is rewritten while the re-filing's remux runs, after the Decide found it the job's
/// own; File meets a file that is no longer the job's own, holds the job with path_collision and never touches it.
#[test]
fn a_file_that_changes_during_the_remux_is_a_collision() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let target = h.library().join(FINAL);
    let changed: &[u8] = b"written during the remux";
    let late = target.clone();
    h.on_spawn(&["--track-order"], move || fs::write(&late, changed).unwrap());
    let mut c = client(&h);
    refinalise_dropping(&h, &mut c, &id);
    assert_eq!(refiling_end(&h, &id, 1), "NeedsReview", "{:?}", h.record(&id).message);
    let record = h.record(&id);
    assert_eq!(record.state, State::NeedsReview { held: Held::DispositionGate });
    assert!(record.titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::PathCollision));
    let collided = h.transitions(&id).iter().any(|line| matches!(line.event, Some(Event::FileCollided { .. })));
    assert!(collided, "File met the collision: {:?}", states_since_refinalise(&h, &id));
    assert_eq!(fs::read(&target).unwrap(), changed);
    // The hold's own action deletes the partial file, after the hold is persisted (spec 10.1).
    let partial = partial_of(&h, &id);
    h.wait("the partial file deleted at the hold", |_| !partial.exists());
}

/// Ruling T33-E19: an accepted re-filing waits for the slot, which a second rip's Probe holds; at the grant review.json
/// cannot be written, a folder having taken its name, so nothing is fed, the job stays Filed and job.log says why. The
/// re-filing is no longer queued: once review.json can be written, the next `refinalise` files the job again.
#[test]
fn a_refiling_whose_answers_cannot_be_saved_at_its_grant_stays_filed() {
    let h = harness();
    let id = filed_with_both_subtitles(&h);
    let target = h.library().join(FINAL);
    let (hold, _) = common::second_rip_holds_the_slot(&h, &id);
    h.settle();
    let (before, review) = (h.transitions(&id).len(), h.job_dir(&id).join("review.json"));
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let refinalise = json!({"job": id, "action": "refinalise", "overrides": dropping_the_first_kept(&h, &id, &doc)});
    file_with_one_subtitle(&h, &id);
    remux_anew(&h);
    c.ok("review_action", refinalise.clone());
    // The approval's review.json (KP3-R9) makes room for the folder.
    fs::remove_file(&review).unwrap();
    fs::create_dir(&review).unwrap();
    hold.release();
    let failed = |h: &Harness| {
        let log = job_log(h, &id);
        let line = log.lines().find(|line| line.starts_with("refinalise: ")).map(str::to_string);
        line.filter(|line| line.ends_with("; the job stays as it is filed"))
    };
    h.wait("the refinalise line", |h| failed(h).is_some());
    let line = failed(&h).unwrap();
    assert!(line.starts_with(&format!("refinalise: {}: ", review.display())), "{line}");
    assert_eq!(h.record(&id).state, State::Filed);
    assert_eq!(h.transitions(&id).len(), before, "no ReFinalise was fed");
    assert_eq!(fs::read(&target).unwrap(), OLD);
    assert!(review.is_dir());
    fs::remove_dir(&review).unwrap();
    c.ok("review_action", refinalise);
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), NEW);
}

// Phase 3 pull request 6, Task 12: a job that was copied whole and filed is changed with a fix-after (T36-R18,
// T36-R21).

/// The key of the copy plan's second title, which no test of this part extracts.
const CUT_KEY: &str = "t01-00801";

/// movie-direct planned in copy mode and copied (T36-E16's stack), with `copy_only`'s settings.
fn copy_harness() -> Harness {
    let stack = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy"];
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &stack, common::copy_only())
}

/// A copy job approved with title 0 as the film and filed: its id. Title 1 is never extracted.
fn filed_copy(h: &Harness) -> String {
    let id = common::held_after_copy(h, "movie-direct");
    let mut c = client(h);
    common::approve_titles(&mut c, &id, 0);
    filed(h, &id);
    id
}

/// The extractions makemkvcon ran from the copy: each spawn whose arguments hold `mkv` and a `file:` source.
fn extraction_count(h: &Harness) -> usize {
    let extracts = |spawn: &lazymkv_platform::Spawn| {
        spawn.args.iter().any(|arg| arg == "mkv") && spawn.args.iter().any(|arg| arg.starts_with("file:"))
    };
    h.spawns().iter().filter(|spawn| extracts(spawn)).count()
}

/// The file each remux (the mkvmerge run whose arguments hold `--track-order`) reads: its last argument, in order.
fn remux_inputs(h: &Harness) -> Vec<String> {
    let remuxes = h.spawns().into_iter().filter(|spawn| {
        let mkvmerge = spawn.program.file_stem().is_some_and(|stem| stem == "mkvmerge");
        mkvmerge && spawn.args.iter().any(|arg| arg == "--track-order")
    });
    remuxes.map(|spawn| spawn.args.last().cloned().unwrap_or_default()).collect()
}

/// `<staging>/<id>/extract/<key>`, a title's extraction folder (T36-R18).
fn extract_dir(h: &Harness, id: &str, key: &str) -> PathBuf {
    h.staging().join(id).join("extract").join(key)
}

/// Every file under `dir`, sorted, as paths under it.
fn files_below(dir: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.insert(path);
            }
        }
    }
    found
}

/// T36-R21, sentence 14: title 1 of the filed copy job was never extracted, so a role for it is refused and nothing is
/// written: no ReFinalise, no change to review.json, the staging folder or the library. Not wanted,
/// which is what it stands as, is taken by the check, and the sheet lists the title so with no path.
#[test]
fn a_title_that_was_never_extracted_cannot_be_given_a_role_after_filing() {
    let h = copy_harness();
    let id = filed_copy(&h);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    assert_eq!(doc.held, HeldAs::Filed);
    let never = doc.titles.iter().find(|title| title.key == CUT_KEY).expect("the sheet lists the title");
    assert!(never.not_extracted && never.role == "not_wanted" && never.staged_path.is_none(), "{never:?}");
    assert!(never.items.iter().all(|item| item.path.is_none() && item.stands == "not_wanted"), "{never:?}");
    let film = doc.titles.iter().find(|title| title.key == KEY).unwrap();
    assert!(!film.not_extracted && film.role == "feature", "{film:?}");
    let (lines, review) = (h.transitions(&id).len(), fs::read(h.job_dir(&id).join("review.json")).unwrap());
    let (staged, library) = (files_below(&h.staging().join(&id)), files_below(h.library()));
    let target = h.library().join(FINAL);
    let refused = "title 1 was not extracted from the copy: this version cannot extract it after the job is filed";
    let wanted = json!({"title": 0, "role": "feature"});
    let cut = json!({"title": 1, "role": "cut", "edition": "Extended Cut"});
    for role in [json!({"title": 1, "role": "feature"}), cut] {
        let overrides = json!({"titles": [wanted.clone(), role]});
        let answer = json!({"job": id, "action": "refinalise", "overrides": overrides});
        assert_eq!(c.err("review_action", answer), refused);
    }
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(h.transitions(&id).len(), lines, "no ReFinalise was fed");
    assert_eq!(fs::read(h.job_dir(&id).join("review.json")).unwrap(), review);
    assert_eq!((files_below(&h.staging().join(&id)), files_below(h.library())), (staged, library));
    assert_eq!(fs::read(&target).unwrap(), OLD);
    assert!(!extract_dir(&h, &id, CUT_KEY).exists());
}

/// T36-R18: a track answer on the filed copy job files it again from the title's file under `extract/<key>/`: the
/// remux reads that file and replaces the library file, no extraction runs again, and no `rip` folder is made.
#[test]
fn a_filed_copy_jobs_track_answer_is_refiled_from_the_extracted_file() {
    let h = copy_harness();
    let id = filed_copy(&h);
    let target = h.library().join(FINAL);
    assert_eq!(fs::read(&target).unwrap(), OLD);
    let extracted = extract_dir(&h, &id, KEY).join("title_t00.mkv");
    assert!(extracted.is_file());
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let item = format!("{KEY} audio 1");
    let answers = answers_of(&doc, &[(item, "keep".to_string())]).unwrap();
    assert_eq!(answers.overrides.audio.len(), 1, "{:?}", answers.overrides);
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    let (extractions, remuxes) = (extraction_count(&h), remux_inputs(&h).len());
    assert!(extractions > 0, "the first filing extracted the title");
    assert_eq!(remuxes, 1);
    remux_anew(&h);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), NEW);
    assert_eq!(folder_files(&h), BTreeSet::from([target.clone()]));
    let inputs = remux_inputs(&h);
    assert_eq!(inputs.len(), 2, "{inputs:?}");
    assert_eq!(inputs[1], inputs[0], "the re-filing reads the same file as the first filing");
    assert_eq!(PathBuf::from(&inputs[1]), extracted);
    assert_eq!(extraction_count(&h), extractions, "no extraction ran again");
    assert!(extracted.is_file());
    assert!(!h.staging().join(&id).join("rip").exists(), "a rip folder was made");
    assert!(!extract_dir(&h, &id, CUT_KEY).exists());
    let kept = h.record(&id).titles.iter().find(|title| title.key == KEY).unwrap().decision.clone().unwrap();
    assert_eq!(kept.audio.kept.len(), 1);
}

/// T36-R18, the cleanup pass: a filed copy job keeps its copy and its extraction while its retention runs, and after
/// `retention_days` the pass deletes the job's whole folder on staging, the copy with the rest. The clock is the
/// host's, moved past the retention; nothing waits.
#[test]
fn a_filed_copy_jobs_retention_deletes_the_copy_with_the_rest() {
    let h = copy_harness();
    let id = filed_copy(&h);
    let job = h.staging().join(&id);
    let copy = job.join("backup");
    assert!(copy.is_dir() && extract_dir(&h, &id, KEY).is_dir());
    let (filed_at, retention) = (h.record(&id).filed_unix.unwrap(), 7 * 86_400);
    // One day short of the retention: the pass leaves everything.
    h.host().set_now_ms((filed_at + retention - 86_400) * 1000);
    h.run_cleanup();
    assert!(copy.is_dir() && extract_dir(&h, &id, KEY).is_dir(), "the pass deleted a job inside its retention");
    // One day past it: the whole folder goes.
    h.host().set_now_ms((filed_at + retention + 86_400) * 1000);
    h.run_cleanup();
    let deleted = format!("cleanup: {id}: deleted its staging folder");
    assert!(h.engine_log().contains(&deleted), "{}", h.engine_log());
    assert!(!job.exists(), "{:?}", files_below(&job));
    assert!(h.library().join(FINAL).is_file(), "the filed file stays");
}

/// T36-R18, discard: a copy job held after its copy and discarded has its folder deleted by the pass, the copy with it.
#[test]
fn a_discarded_copy_jobs_folder_is_deleted_with_the_copy() {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    let job = h.staging().join(&id);
    assert!(job.join("backup").is_dir());
    let mut c = client(&h);
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    assert_eq!(h.record(&id).state, State::Discarded);
    let deleted = format!("cleanup: {id}: deleted its staging folder");
    h.wait(&deleted, |h| h.engine_log().contains(&deleted));
    h.wait("the pass's end", |h| !h.busy());
    assert!(!job.exists(), "{:?}", files_below(&job));
}

/// T36-E21: a title that was extracted and then answered as not wanted keeps its file under `extract/<key>/`, so a
/// later answer that gives it a role again is taken and the job is filed again from that file.
#[test]
fn a_title_extracted_then_not_wanted_is_refiled_from_its_extracted_file_when_given_a_role_again() {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    let cut = json!({"title": 1, "role": "cut", "edition": "Extended Cut"});
    let both = json!({"titles": [{"title": 0, "role": "feature"}, cut]});
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": both.clone()}));
    filed(&h, &id);
    let second = extract_dir(&h, &id, CUT_KEY).join("title_t01.mkv");
    assert!(second.is_file() && extract_dir(&h, &id, KEY).join("title_t00.mkv").is_file());
    let extractions = extraction_count(&h);
    assert_eq!(extractions, 2);
    // The second title is answered as not wanted: both titles have a file, so the sheet marks neither.
    let doc = document(&mut c, &id);
    assert!(doc.titles.iter().all(|title| !title.not_extracted), "{:?}", doc.titles);
    let off = json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "ignored"}]});
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": off}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    let inputs = remux_inputs(&h).len();
    // Given a role again, it is filed from the file it kept.
    let doc = document(&mut c, &id);
    let film = doc.titles.iter().find(|title| title.key == CUT_KEY).unwrap();
    assert!(!film.not_extracted && film.role == "not_wanted", "{film:?}");
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": both}));
    assert_eq!(refiling_end(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    let reads = remux_inputs(&h);
    assert!(reads.len() > inputs, "{reads:?}");
    assert_eq!(PathBuf::from(reads.last().unwrap()), second, "{reads:?}");
    assert_eq!(extraction_count(&h), extractions, "no extraction ran again");
    assert!(h.record(&id).titles.iter().all(|title| title.filed.is_some()), "{:?}", h.record(&id).titles);
    assert!(!h.staging().join(&id).join("rip").exists());
}

/// T36-E21: the check of a re-filing asks for the file of a title that has been extracted, whatever the plan wants of
/// it now. A title answered as not wanted whose file is then gone, given a role again, is refused naming its folder
/// (sentence 13's words), not left to fail late in the file phase.
#[test]
fn a_title_extracted_then_not_wanted_whose_file_is_gone_cannot_be_given_a_role_again() {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    let cut = json!({"title": 1, "role": "cut", "edition": "Extended Cut"});
    let both = json!({"titles": [{"title": 0, "role": "feature"}, cut]});
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": both.clone()}));
    filed(&h, &id);
    let off = json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "ignored"}]});
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": off}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    let folder = extract_dir(&h, &id, CUT_KEY);
    fs::remove_file(folder.join("title_t01.mkv")).unwrap();
    let lines = h.transitions(&id).len();
    let refused = c.err("review_action", json!({"job": id, "action": "refinalise", "overrides": both}));
    assert!(refused.contains(&folder.display().to_string()), "{refused}");
    assert!(refused.contains("rip-again"), "{refused}");
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(h.transitions(&id).len(), lines, "no ReFinalise was fed");
}

/// T42-R8, Z4-1 (design part 7.3): a fix-after is a way through the gate, so it writes the session too. The session
/// file of a filed TV job is deleted by hand; a `refinalise` that changes nothing (its one answer keeps an audio
/// stream the job kept) is accepted, and the file is there again.
#[test]
fn a_refinalise_of_a_filed_tv_job_writes_its_session_again() {
    let h = Harness::with_shows(
        Path::new(env!("CARGO_BIN_EXE_fake-tool")),
        &["movie-direct", "tv-mapped-season"],
        json!({"keep_tuning_evidence": false}),
    );
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    filed(&h, &id);
    h.settle();
    let session = h.data().join("sessions").join("900201-s01.json");
    assert!(session.is_file(), "the first filing wrote the session");
    fs::remove_file(&session).unwrap();
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let kept = h.record(&id).titles[0].decision.clone().unwrap().audio.kept[0].stream;
    let items = doc.titles.iter().flat_map(|title| &title.items);
    let audio = items.filter(|item| item.kind == ItemKind::Audio).find(|item| item.stream == Some(kept)).unwrap();
    let answers = answers_of(&doc, &[(audio.id.clone(), "keep".to_string())]).unwrap();
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let text = fs::read_to_string(&session).unwrap_or_else(|error| panic!("the session is written again: {error}"));
    let value: Value = serde_json::from_str(&text).unwrap();
    let assigned = value["assigned"].as_array().unwrap();
    let episodes: Vec<u64> = assigned.iter().map(|entry| entry["episode"].as_u64().unwrap()).collect();
    assert_eq!(episodes, [1, 2, 3, 4]);
    let line = "sessions: 900201-s01 holds this disc's episodes 1 to 4";
    assert_eq!(job_log(&h, &id).lines().filter(|found| *found == line).count(), 2, "{}", job_log(&h, &id));
}
