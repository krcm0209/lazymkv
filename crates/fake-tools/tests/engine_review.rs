//! Whole jobs through a review, over the stand-ins (phase 3 design, parts 6.2 to 6.7): a disc with two English subtitle
//! streams is inserted and held at the disposition gate by a file at its final path; the owner's `review` document is
//! read from the engine, an answer is built from an item of that document, and the job is approved and filed.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{first_kept_subtitle, held, hold_two_subs, remux_subtitle_tracks, subtitle_item_id};
use common::{Client, WAIT};
use lazymkv_clients::{record_url, Gate};
use lazymkv_core::decision::FileDecision;
use lazymkv_core::disc::StreamKind;
use lazymkv_core::ipc::{Envelope, Reply};
use lazymkv_core::job::{Action, Event, Held, NotifyEvent, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::remembered::{
    overrides_from_value, Overrides, SubtitleOverride, SubtitleTrackOverride, TitleOverrideEntry, TitleRole,
};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{answers_of, asked_items, HeldAs, ItemKind, LabelKind, ReviewDoc, ReviewLabel};
use lazymkv_engine::testkit::{ci_factor, Harness};
use lazymkv_platform::Reach;
use serde_json::{json, Value};

const KEY: &str = "t00-00800";

/// The job.log line a Decide writes when it read its inputs back from the job folder (design part 5.10).
const READ_BACK: &str = "decide inputs read back from the job folder with lazymkv-dev's readers (design part 5.10)";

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

/// The `overrides` of an answer that drops the held job's first kept subtitle stream, built from that stream's item in
/// the engine's document with the word `drop` (the way `lazymkvctl review --answer` builds it).
fn drop_the_first_kept(h: &Harness, id: &str, doc: &ReviewDoc) -> Value {
    let item = subtitle_item_id(doc, first_kept_subtitle(h, id));
    let answers = answers_of(doc, &[(item, "drop".to_string())]).unwrap_or_else(|message| panic!("{message}"));
    assert_eq!(answers.overrides.subtitles.len(), 1, "{:?}", answers.overrides);
    assert!(answers.overrides.collision.is_empty() && answers.overrides.audio.is_empty());
    serde_json::to_value(&answers.overrides).unwrap()
}

/// Waits until `id` is Filed or Failed; the test fails, with the job's message, unless it is Filed.
fn filed(h: &Harness, id: &str) {
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

fn events(h: &Harness, id: &str) -> Vec<Event> {
    h.transitions(id).into_iter().filter_map(|line| line.event).collect()
}

fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

/// The decision's subtitle part of the finished job: the kept streams and the dropped ones with their reasons.
fn decide_subtitles(h: &Harness, id: &str) -> Value {
    let text = fs::read_to_string(h.job_dir(id).join(KEY).join("decide.json")).unwrap();
    serde_json::from_str::<Value>(&text).unwrap()["decision"]["decision"]["subtitles"].clone()
}

/// The first answer dropped `stream` and the decision names the drop as the owner's.
fn assert_dropped_by_review(h: &Harness, id: &str, stream: u32) {
    let subtitles = decide_subtitles(h, id);
    assert_eq!(subtitles["kept"].as_array().unwrap().len(), 1, "{subtitles}");
    assert!(subtitles["dropped"].as_array().unwrap().contains(&json!([stream, {"why": "reviewed"}])), "{subtitles}");
}

/// The design's ending for this pull request: from the disc's insertion to Filed, through the engine's `review` and
/// `review_action`. The answer is built from an item of the engine's own document, and the stand-in ffmpeg is asked
/// to keep one subtitle track of the two.
#[test]
fn a_job_held_with_two_english_subtitle_tracks_is_reviewed_and_filed_with_one() {
    let h = harness();
    let (id, target) = hold_two_subs(&h);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let subtitles = doc.titles.iter().flat_map(|title| &title.items).filter(|item| item.kind == ItemKind::Subtitle);
    assert_eq!(subtitles.count(), 2, "two subtitle items on the sheet: {doc:?}");
    let dropped = first_kept_subtitle(&h, &id);
    let overrides = drop_the_first_kept(&h, &id, &doc);
    fs::remove_file(&target).unwrap();
    common::file_with_one_subtitle(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    filed(&h, &id);
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
    let record = h.record(&id);
    assert_eq!(record.titles[0].filed.as_ref().map(|filed| PathBuf::from(&filed.path)), Some(target));
    assert_eq!(record.titles[0].decision.as_ref().unwrap().subtitles.kept.len(), 1);
    assert_dropped_by_review(&h, &id, dropped);
    // The remux kept one subtitle track: a lone track ID, not a list.
    let kept = remux_subtitle_tracks(&h);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(!kept[0].is_empty() && !kept[0].contains(','), "one subtitle track kept: {kept:?}");
}

/// Review Focus 2: the engine stops after the approval and before its Decide persists, and starts again with the job in
/// Decided. The answer is read back from the job folder (review.json) and the job files with it; job.log holds the
/// line that says the Decide read its inputs back, which the Decide before the restart did not write.
#[test]
fn a_restart_between_the_approval_and_the_decision_keeps_the_answers() {
    let h = harness();
    let (id, target) = hold_two_subs(&h);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let dropped = first_kept_subtitle(&h, &id);
    let overrides = drop_the_first_kept(&h, &id, &doc);
    fs::remove_file(&target).unwrap();
    common::file_with_one_subtitle(&h, &id);
    // The decision of the approved job and its failure cannot be persisted, so the job keeps the persisted state the
    // approval gave it, as it does when the engine stops there.
    let refused = id.clone();
    h.refuse_persists(move |record, transition| {
        record.id == refused
            && (matches!(transition.event, Some(Event::DecisionDone { .. })) || matches!(transition.new, State::Failed { .. }))
    });
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    let kept = format!("{id}: keeps its persisted state Decided until a restart resumes it");
    h.wait("the approved job kept in Decided", |h| h.engine_log().contains(&kept));
    h.settle();
    assert!(matches!(h.record(&id).state, State::Decided { approved: Some(_) }), "{:?}", h.record(&id).state);
    assert!(h.job_dir(&id).join("review.json").is_file());
    assert!(!job_log(&h, &id).contains(READ_BACK), "the Decide before the restart kept its probes");
    drop(c);
    h.allow_persists();
    h.restart();
    filed(&h, &id);
    let restarted = h.transitions(&id).into_iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. })));
    let restarted = restarted.expect("an EngineRestart line");
    assert!(matches!(restarted.old, Some(State::Decided { approved: Some(_) })), "{:?}", restarted.old);
    assert!(job_log(&h, &id).contains(&format!("{KEY}: {READ_BACK}")), "{}", job_log(&h, &id));
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
    assert_eq!(h.record(&id).titles[0].decision.as_ref().unwrap().subtitles.kept.len(), 1);
    assert_dropped_by_review(&h, &id, dropped);
    let kept = remux_subtitle_tracks(&h);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(!kept[0].is_empty() && !kept[0].contains(','), "one subtitle track kept: {kept:?}");
}

/// Review Focus 2: the first approval answers a track and the job is held again by a file that appeared at its final
/// path; the second approval answers only that collision, and the job files under the copy label with the first
/// review's track answer still in force.
#[test]
fn a_second_review_changes_one_track_and_keeps_the_other_answer() {
    let h = harness();
    let (id, target) = hold_two_subs(&h);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let dropped = first_kept_subtitle(&h, &id);
    let first = drop_the_first_kept(&h, &id, &doc);
    fs::remove_file(&target).unwrap();
    common::file_with_one_subtitle(&h, &id);
    // The file comes back once the remux has made its partial file, before the rename.
    let late = target.clone();
    h.on_spawn(&common::FILE_HEADER, move || {
        fs::create_dir_all(late.parent().unwrap()).unwrap();
        fs::write(&late, b"late").unwrap();
    });
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": first}));
    h.wait("FileCollided", |h| events(h, &id).iter().any(|event| matches!(event, Event::FileCollided { .. })));
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::NeedsReview { held: Held::DispositionGate });
    assert!(record.titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::PathCollision));
    assert_eq!(fs::read(&target).unwrap(), b"late");
    // The second review answers the collision and nothing else.
    let doc = document(&mut c, &id);
    let collision = doc.titles.iter().flat_map(|title| &title.items).find(|item| item.kind == ItemKind::Collision);
    let collision = collision.unwrap_or_else(|| panic!("a collision item: {doc:?}"));
    // Each track has its place in the staged file, which holds them all as the disc does (RF-R11).
    let places: Vec<(StreamKind, Option<u32>)> =
        doc.titles[0].tracks.iter().map(|track| (track.kind, track.place)).collect();
    let subtitles = [1, 2].map(|place| (StreamKind::Subtitles, Some(place)));
    assert_eq!(places, [[(StreamKind::Audio, Some(1))].as_slice(), &subtitles].concat());
    // The name that the sheet gives the second file is the one it is filed under below (RF-R12).
    let named = collision.second_path.clone().map(PathBuf::from);
    assert_eq!(collision.file.map(|file| file.bytes), Some(4), "{collision:?}");
    let answers = answers_of(&doc, &[(collision.id.clone(), "keep_both".to_string())]).unwrap();
    assert!(answers.overrides.subtitles.is_empty() && answers.overrides.audio.is_empty(), "{:?}", answers.overrides);
    assert_eq!(answers.overrides.collision.len(), 1);
    let second = serde_json::to_value(&answers.overrides).unwrap();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": second}));
    filed(&h, &id);
    let folder = "Synthetic Movie (2001) {tmdb-900001}";
    let copy = h.library().join(folder).join(format!("{folder} - 1080p 2.mkv"));
    assert_eq!(named, Some(copy.clone()));
    assert_eq!(h.record(&id).titles[0].filed.as_ref().map(|filed| PathBuf::from(&filed.path)), Some(copy.clone()));
    assert_eq!(fs::read(&copy).unwrap(), b"lazymkv-test-mkv");
    assert_eq!(fs::read(&target).unwrap(), b"late");
    // review.json holds both approvals' answers, and the file filed keeps the track dropped by the first.
    let review: Value = serde_json::from_str(&fs::read_to_string(h.job_dir(&id).join("review.json")).unwrap()).unwrap();
    assert_eq!(review["overrides"]["subtitles"].as_array().unwrap().len(), 1, "{review}");
    assert_eq!(review["overrides"]["collision"].as_array().unwrap().len(), 1, "{review}");
    assert_eq!(review["reviews"].as_array().unwrap().len(), 2, "{review}");
    assert_dropped_by_review(&h, &id, dropped);
    let kept = remux_subtitle_tracks(&h);
    assert_eq!(kept.len(), 2, "one remux per approval: {kept:?}");
    for each in &kept {
        assert!(!each.is_empty() && !each.contains(','), "one subtitle track kept: {kept:?}");
    }
}

/// RF-R6: a refused answer says in the error line what is wrong and which item or title it is about, so that a client
/// can show the sentence there. An error of a program has neither. Nothing is saved.
#[test]
fn a_refused_answer_names_its_code_and_its_place() {
    let h = harness();
    let (id, _) = hold_two_subs(&h);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let items = doc.titles.iter().flat_map(|title| &title.items);
    let sounds = items.filter(|item| item.kind == ItemKind::Audio);
    let silent: Vec<Value> =
        sounds.map(|item| json!({"title": item.title, "stream": item.stream, "action": "drop"})).collect();
    let subtitle = subtitle_item_id(&doc, first_kept_subtitle(&h, &id));
    let mut refused = |answers: Value| {
        let mut approval = json!({"job": id, "action": "approve"});
        approval.as_object_mut().unwrap().extend(answers.as_object().unwrap().clone());
        match c.request("review_action", approval) {
            Reply::Error { message, code, about, .. } => (message, code, about),
            other => panic!("not refused: {other:?}"),
        }
    };
    let unknown = json!({"title": 0, "stream": 99, "action": "drop"});
    let unknown = refused(json!({"overrides": {"subtitles": [unknown]}}));
    let sentence = "no item \"t00-00800 sub 99\" on this sheet".to_string();
    assert_eq!(unknown, (sentence, Some(RefusalCode::NotOnSheet), Some("t00-00800 sub 99".to_string())));
    let (message, code, about) = refused(json!({"named": {subtitle.clone(): "louder"}}));
    assert!(message.starts_with(&format!("\"louder\" is not an answer for {subtitle} (")), "{message}");
    assert_eq!((code, about), (Some(RefusalCode::NotAChoice), Some(subtitle)));
    let silent = refused(json!({"overrides": {"audio": silent}}));
    let sentence = "title t00-00800 would have no sound. Keep at least one of its sound tracks.".to_string();
    assert_eq!(silent, (sentence, Some(RefusalCode::NoSound), Some(KEY.to_string())));
    let (message, code, about) = refused(json!({"overrides": {"sound": []}}));
    assert_eq!((code, about), (None, None), "{message}");
    assert!(!h.job_dir(&id).join("review.json").exists());
}

/// `movie-direct` as it is, which is held for the file at its path alone (`hold_two_subs`): it is asked nothing, so an
/// approval without an answer writes no review.json.
fn one_track() -> Harness {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], settings)
}

/// The `review_action` that approves the sheet `doc` with its stamp and the keys of `more`.
fn approving(doc: &ReviewDoc, more: Value) -> Value {
    let stamp = doc.stamp.as_ref().expect("the sheet has a stamp");
    let mut approval = json!({"job": doc.job, "action": "approve", "stamp": stamp});
    approval.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    approval
}

/// The engine's refusal of a request: its code and its sentence.
fn refusal_of(c: &mut Client, kind: &str, payload: Value) -> (Option<RefusalCode>, String) {
    match c.request(kind, payload) {
        Reply::Error { message, code, .. } => (code, message),
        other => panic!("not refused: {other:?}"),
    }
}

/// RF-R3's two refusals of an answer to a sheet that is no longer the job's.
fn answered_already(id: &str) -> (Option<RefusalCode>, String) {
    (Some(RefusalCode::AnsweredAlready), format!("job {id} was answered already"))
}

fn out_of_date(id: &str) -> (Option<RefusalCode>, String) {
    let sentence = format!("job {id} changed since this sheet was made; ask for it again");
    (Some(RefusalCode::OutOfDate), sentence)
}

/// The `job_update`s of `id` that came since the last read of the pushes: the state and the key `answered` of each. The
/// engine answers a request first, so that every push before it is in.
fn updates(c: &mut Client, id: &str) -> Vec<(String, Option<bool>)> {
    c.ok("sessions", json!({}));
    let of_the_job = c.pushes.drain(..).filter(|push| push.kind == "job_update" && push.payload["id"] == json!(id));
    let told = |job: &Value| job.get("answered").map(|answered| answered.as_bool().unwrap());
    of_the_job
        .map(|push| (push.payload["state"]["state"].as_str().unwrap().to_string(), told(&push.payload)))
        .collect()
}

/// Whether a new client is told that the job `id` is answered (`updates`' second word).
fn seen_answered(h: &Harness, id: &str) -> Option<bool> {
    common::seen(h, id).get("answered").map(|answered| answered.as_bool().unwrap())
}

/// Review Focus 1 (RF-R3): two windows show one sheet. The second one approves it, and the job is held again by a file
/// that came to its path. The first one's answer then changes nothing, and its user is told that the job was answered.
/// The sheet of now takes an answer.
#[test]
fn an_answer_to_an_old_sheet_is_refused_and_nothing_is_saved() {
    let h = harness();
    let (id, target) = hold_two_subs(&h);
    let (mut first, mut second) = (client(&h), client(&h));
    let old = document(&mut first, &id);
    fs::remove_file(&target).unwrap();
    common::file_with_both_subtitles(&h, &id);
    let late = target.clone();
    h.on_spawn(&common::FILE_HEADER, move || {
        fs::create_dir_all(late.parent().unwrap()).unwrap();
        fs::write(&late, b"late").unwrap();
    });
    let sheet = document(&mut second, &id);
    assert_eq!(sheet.stamp, old.stamp);
    second.ok("review_action", approving(&sheet, json!({})));
    h.wait("FileCollided", |h| events(h, &id).iter().any(|event| matches!(event, Event::FileCollided { .. })));
    h.settle();
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::DispositionGate });
    let files = || ["review.json", "state.json"].map(|name| fs::read_to_string(h.job_dir(&id).join(name)).unwrap());
    let before = files();
    let answer = approving(&old, json!({"overrides": drop_the_first_kept(&h, &id, &old)}));
    assert_eq!(refusal_of(&mut first, "review_action", answer), answered_already(&id));
    assert_eq!(files(), before);
    fs::remove_file(&target).unwrap();
    let now = document(&mut first, &id);
    assert_ne!(now.stamp, old.stamp);
    first.ok("review_action", approving(&now, json!({})));
    filed(&h, &id);
}

/// RF-R3: nobody answered anything, but the job was decided again and its sheet says something else now: the approval
/// left no answer, its decision failed, and the retry finds the film in the library under another name. The user is
/// told to ask for the sheet again, also by a discard, which deletes nothing.
#[test]
fn a_job_decided_again_with_another_result_is_out_of_date() {
    let h = one_track();
    let (id, target) = hold_two_subs(&h);
    let staged = h.staging().join(&id);
    let mut c = client(&h);
    let old = document(&mut c, &id);
    h.refuse_persists(|_, transition| matches!(transition.event, Some(Event::DecisionDone { .. })));
    c.ok("review_action", approving(&old, json!({})));
    h.wait("the decision that failed", |h| h.state_of(&id) == "Failed");
    h.allow_persists();
    let folder = "Synthetic Movie (2001) {tmdb-900001}";
    fs::rename(&target, target.with_file_name(format!("{folder} - 1080p Theatrical Cut.mkv"))).unwrap();
    c.ok("retry", json!({"job": id}));
    let decisions = |h: &Harness| common::decided_reasons(h, &id).len();
    h.wait("held again", |h| h.state_of(&id) == "NeedsReview" && decisions(h) == 2);
    assert!(!h.job_dir(&id).join("review.json").exists());
    assert_eq!(refusal_of(&mut c, "review_action", approving(&old, json!({}))), out_of_date(&id));
    let discard = |doc: &ReviewDoc| json!({"job": id, "stamp": doc.stamp});
    assert_eq!(refusal_of(&mut c, "discard", discard(&old)), out_of_date(&id));
    assert!(staged.is_dir());
    assert_eq!(h.state_of(&id), "NeedsReview");
    let now = document(&mut c, &id);
    assert_eq!(c.ok("discard", discard(&now)), Value::Null);
    h.wait("the staging folder deleted", |_| !staged.exists());
}

/// RF-R2: the approval changed nothing, since the file is still at the job's path, so the sheet says what it said and
/// the old one is taken.
#[test]
fn a_job_decided_again_with_the_same_result_takes_the_old_sheet() {
    let h = one_track();
    let (id, target) = hold_two_subs(&h);
    let mut c = client(&h);
    let old = document(&mut c, &id);
    c.ok("review_action", approving(&old, json!({})));
    assert_eq!(common::stopped_after(&h, &id, 2), "NeedsReview");
    assert_eq!(document(&mut c, &id).stamp, old.stamp);
    fs::remove_file(&target).unwrap();
    c.ok("review_action", approving(&old, json!({})));
    filed(&h, &id);
}

/// RF-R3: an older program sends no stamp. Its second approval is taken while the first one waits for its turn, and so
/// is its discard, as before there was a stamp.
#[test]
fn a_program_without_a_stamp_is_treated_as_today() {
    let h = harness();
    let id = held(&h, "movie-direct");
    let (_slot, _) = common::second_rip_holds_the_slot(&h, &id);
    let mut c = client(&h);
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    c.ok("review_action", json!({"job": id, "action": "approve", "stamp": null}));
    let review = json_file(&h.job_dir(&id).join("review.json"));
    assert_eq!(review["reviews"].as_array().unwrap().len(), 2, "{review}");
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    assert_eq!(h.state_of(&id), "Discarded");
}

/// RF-R3: while another job has the slot, an answer is taken and waits, and its user can change their mind: the sheet
/// asked for anew takes another answer, the one from before does not. Both answers are in review.json, and of two for
/// one track the later one is what the file gets.
#[test]
fn an_answer_can_be_corrected_while_the_disc_waits_for_its_turn() {
    let h = harness();
    let id = held(&h, "movie-direct");
    let (slot, _) = common::second_rip_holds_the_slot(&h, &id);
    let mut c = client(&h);
    let first = document(&mut c, &id);
    let dropped = first_kept_subtitle(&h, &id);
    c.ok("review_action", approving(&first, json!({"overrides": drop_the_first_kept(&h, &id, &first)})));
    let again = document(&mut c, &id);
    assert_ne!(again.stamp, first.stamp);
    assert_eq!(refusal_of(&mut c, "review_action", approving(&first, json!({}))), answered_already(&id));
    // The dropped track comes back in another role, and the other one goes.
    let items = again.titles.iter().flat_map(|title| &title.items).filter(|item| item.kind == ItemKind::Subtitle);
    let (back, others): (Vec<_>, Vec<_>) = items.partition(|item| item.stream == Some(dropped));
    let role = if back[0].stands == "sdh" { "regular" } else { "sdh" };
    let words = [(back[0].id.clone(), role.to_string()), (others[0].id.clone(), "drop".to_string())];
    let answers = answers_of(&again, &words).unwrap();
    common::ident_follows_the_next_remux(&h, &id);
    c.ok("review_action", approving(&again, json!({"overrides": answers.overrides, "labels": answers.labels})));
    let review = json_file(&h.job_dir(&id).join("review.json"));
    assert_eq!(review["reviews"].as_array().unwrap().len(), 2, "{review}");
    slot.release();
    filed(&h, &id);
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    let kept: Vec<_> = decision.subtitles.kept.iter().map(|track| (track.stream, track.role.as_str())).collect();
    assert_eq!(kept, [(dropped, role)]);
}

/// A held job whose first answer, which drops a track, waits for the slot, and whose user changes their mind to another
/// film on the sheet asked for anew: TMDb is asked for that film and does not answer yet.
struct Correction {
    id: String,
    /// The file at the job's path that is the user's own.
    target: PathBuf,
    c: Client,
    /// The number of the second request, which has no reply yet.
    sent: u64,
    tmdb: Gate,
    /// The files of the job (`saved`) as the first answer left them.
    first: [String; 2],
    slot: common::ProbeHold,
    /// The last field, so that the engine stops after the slot is let go.
    h: Harness,
}

const OTHER_FILM: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 900002 };

/// Sends `overrides`, which name `OTHER_FILM`, as the answer to the sheet that the job `id` has now, and waits until
/// TMDb is asked for that film: the number of the request, which has no reply yet, and the gate that holds TMDb's
/// answer back.
fn correct(h: &Harness, c: &mut Client, id: &str, overrides: Value) -> (u64, Gate) {
    let sheet = document(c, id);
    let url = record_url(OTHER_FILM);
    let tmdb = h.http().gate(&url);
    h.http().answer(&url, 200, &common::film_record(OTHER_FILM.id, "Seven Quiet Kettles", 119));
    let sent = c.send("review_action", approving(&sheet, json!({"overrides": overrides})));
    h.wait("TMDb asked for the film", |h| h.http().requests().iter().any(|(asked, _)| *asked == url));
    (sent, tmdb)
}

impl Correction {
    fn new() -> Correction {
        let h = harness();
        let (id, target) = hold_two_subs(&h);
        let (slot, _) = common::second_rip_holds_the_slot(&h, &id);
        let mut c = client(&h);
        let sheet = document(&mut c, &id);
        c.ok("review_action", approving(&sheet, json!({"overrides": drop_the_first_kept(&h, &id, &sheet)})));
        let first = saved(&h, &id);
        let (sent, tmdb) = correct(&h, &mut c, &id, json!({"identity": OTHER_FILM}));
        Correction { id, target, c, sent, tmdb, first, slot, h }
    }

    /// Lets TMDb answer, and gives the engine's reply to the second request.
    fn answered_by_tmdb(&mut self) -> Reply {
        self.tmdb.open();
        self.c.reply_to(self.sent).1
    }

    /// The second answer is refused as RF-R3 says and left nothing.
    fn assert_refused(&mut self) {
        match self.answered_by_tmdb() {
            Reply::Error { message, code, .. } => assert_eq!((code, message), answered_already(&self.id)),
            other => panic!("not refused: {other:?}"),
        }
        assert_eq!(saved(&self.h, &self.id), self.first);
    }
}

/// What an approval with another film writes into the job's folder: its answers and TMDb's record of the film.
fn saved(h: &Harness, id: &str) -> [String; 2] {
    ["review.json", "tmdb-record.json"].map(|name| fs::read_to_string(h.job_dir(id).join(name)).unwrap())
}

/// RF-R3: the slot comes free while TMDb is asked, so the first answer is the one that counts. The job is in work when
/// TMDb answers, and the user of the second answer is told that it was answered, not that it is held no more.
#[test]
fn an_answer_that_waited_for_tmdb_is_refused_once_the_job_went_on() {
    let mut late = Correction::new();
    fs::remove_file(&late.target).unwrap();
    common::file_with_one_subtitle(&late.h, &late.id);
    let work = common::ProbeHold::on(&late.h, &common::remux_of(&late.id));
    late.slot.release();
    assert!(work.wait_reached(), "the job never went on");
    late.assert_refused();
    work.release();
    filed(&late.h, &late.id);
}

/// RF-R3: as above, but the first answer's decision has held the job at the gate again when TMDb answers, for the file
/// that is still at its path. The second answer was given to a sheet that is no longer the job's, and is not saved. The
/// job does not say that it is answered while TMDb is asked: only an answer that was taken counts (RF-R5).
#[test]
fn an_answer_that_waited_for_tmdb_is_refused_once_the_job_is_held_again() {
    let mut late = Correction::new();
    assert_eq!(seen_answered(&late.h, &late.id), Some(true));
    late.slot.release();
    assert_eq!(common::stopped_after(&late.h, &late.id, 2), "NeedsReview");
    assert_eq!(seen_answered(&late.h, &late.id), None);
    late.assert_refused();
    assert_eq!(late.h.record(&late.id).state, State::NeedsReview { held: Held::DispositionGate });
    assert_eq!(common::decided_reasons(&late.h, &late.id).len(), 2);
}

/// RF-R3: while the first answer still waits for the slot, nothing has changed, and the correction is taken when TMDb
/// answers.
#[test]
fn an_answer_that_waited_for_tmdb_is_taken_while_the_first_one_waits() {
    let mut late = Correction::new();
    let reply = late.answered_by_tmdb();
    assert!(matches!(reply, Reply::Ok { .. }), "{reply:?}");
    let review = json_file(&late.h.job_dir(&late.id).join("review.json"));
    assert_eq!(review["reviews"].as_array().unwrap().len(), 2, "{review}");
    assert_eq!(review["overrides"]["identity"], json!(OTHER_FILM), "{review}");
}

/// RF-E22: two discs were copied whole. The first answer for one waits for the slot, which the other disc's job has,
/// and the correction waits for TMDb. Then the slot comes free, and the first answer has its place and waits for the
/// drive alone, which a third disc's copy has. Nothing on the sheet has changed, but the job goes on with the first
/// answer: the correction is refused and not saved, where it was said to be taken and then dropped.
#[test]
fn an_answer_that_waited_for_tmdb_is_refused_once_the_first_one_has_its_place() {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    h.scan_waits_for_lookups(false);
    h.remove("tok0");
    let other = common::held_after_copy(&h, "disc-b");
    let slot = common::ProbeHold::new(&h);
    let mut c = client(&h);
    common::approve_titles(&mut c, &other, 0);
    assert!(slot.wait_reached(), "the other disc's job never had the slot");
    let copy = common::ProbeHold::on(&h, &["backup"]);
    h.remove("tok0");
    h.insert("tok0", "disc-c");
    h.deliver();
    assert!(copy.wait_reached(), "the third disc's copy never started");

    let film = json!([{"title": 0, "role": "feature"}]);
    let sheet = document(&mut c, &id);
    c.ok("review_action", approving(&sheet, json!({"overrides": {"titles": film}})));
    let first = saved(&h, &id);
    let (sent, tmdb) = correct(&h, &mut c, &id, json!({"identity": OTHER_FILM, "titles": film}));
    slot.release();
    let gate = State::NeedsReview { held: Held::DispositionGate };
    h.wait("the slot comes free", |h| h.record(&other).state == gate);
    assert_eq!(seen_answered(&h, &id), Some(true), "the first answer still waits");
    tmdb.open();
    match c.reply_to(sent).1 {
        Reply::Error { message, code, .. } => {
            let waits = (Some(RefusalCode::AnsweredAlready), format!("job {id} is already being answered"));
            assert_eq!((code, message), waits);
        }
        other => panic!("not refused: {other:?}"),
    }
    assert_eq!(saved(&h, &id), first);
    copy.release();
    c.until_state(Some(&id), "Extracting");
    let given = events(&h, &id).into_iter().find_map(|event| match event {
        Event::ReviewApproved { overrides, .. } => Some(overrides.identity),
        _ => None,
    });
    assert_eq!(given, Some(None), "the first answer, which names no film");
}

/// RF-R5: while another job has the slot, a job whose answer was taken is still held, and its summary says that it is
/// answered: in one update to the clients that are there, and in the snapshot of a new one. Once it goes on it says so
/// no more. So it is with an answer and with an approval that has none and writes no file.
#[test]
fn an_answered_disc_says_so_until_it_goes_on() {
    for has_answer in [true, false] {
        let h = if has_answer { harness() } else { one_track() };
        let id = if has_answer { held(&h, "movie-direct") } else { hold_two_subs(&h).0 };
        let (slot, second) = common::second_rip_holds_the_slot(&h, &id);
        let mut c = client(&h);
        let doc = document(&mut c, &id);
        updates(&mut c, &id);
        assert_eq!(seen_answered(&h, &id), None);
        let more = if has_answer { json!({"overrides": drop_the_first_kept(&h, &id, &doc)}) } else { json!({}) };
        c.ok("review_action", approving(&doc, more));
        assert_eq!(updates(&mut c, &id), [("NeedsReview".to_string(), Some(true))], "{has_answer}");
        assert_eq!((seen_answered(&h, &id), seen_answered(&h, &second)), (Some(true), None));
        assert_eq!(h.job_dir(&id).join("review.json").exists(), has_answer);
        slot.release();
        let on = c.until_state(Some(&id), "Decided");
        assert_eq!(on.get("answered"), None, "{on}");
        assert_eq!(seen_answered(&h, &id), None);
    }
}

/// RF-R5: an approval after the copy waits for the disc drive's turn with its place in the slot, and is an answer that
/// waits too. The old sheet is refused as answered, before the older refusal that the sheet of now still gets: such an
/// answer cannot be corrected. One that cannot be written into the job's record at its turn is taken back.
#[test]
fn an_answer_that_waits_for_another_discs_copy_says_so_too() {
    for is_delivered in [true, false] {
        an_answer_waits_for_another_discs_copy(is_delivered);
    }
}

fn an_answer_waits_for_another_discs_copy(is_delivered: bool) {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    let copy = common::ProbeHold::on(&h, &["backup"]);
    h.scan_waits_for_lookups(false);
    h.remove("tok0");
    h.insert("tok0", "disc-b");
    h.deliver();
    assert!(copy.wait_reached(), "the second disc's copy never started");
    let mut c = client(&h);
    let old = document(&mut c, &id);
    updates(&mut c, &id);
    let film = json!({"overrides": {"titles": [{"title": 0, "role": "feature"}]}});
    c.ok("review_action", approving(&old, film.clone()));
    assert_eq!(updates(&mut c, &id), [("NeedsReview".to_string(), Some(true))]);
    assert_eq!(refusal_of(&mut c, "review_action", approving(&old, film.clone())), answered_already(&id));
    let now = document(&mut c, &id);
    let waits = (Some(RefusalCode::AnsweredAlready), format!("job {id} is already being answered"));
    assert_eq!(refusal_of(&mut c, "review_action", approving(&now, film.clone())), waits);
    if !is_delivered {
        h.refuse_persists(|_, transition| matches!(transition.event, Some(Event::ReviewApproved { .. })));
        copy.release();
        let taken_back = |push: &Envelope| {
            push.kind == "job_update" && push.payload["id"] == json!(id) && push.payload.get("answered").is_none()
        };
        let told = c.until("the answer taken back", taken_back);
        assert_eq!(told.last().unwrap().payload["state"]["state"], "NeedsReview");
        assert_eq!(seen_answered(&h, &id), None);
        h.allow_persists();
        let again = document(&mut c, &id);
        c.ok("review_action", approving(&again, film));
    }
    copy.release();
    let on = c.until_state(Some(&id), "Extracting");
    assert_eq!(on.get("answered"), None, "{on}");
}

/// RF-R5: a `retry` that waits for the slot is no answer: the job has failed and says so.
#[test]
fn a_retry_that_waits_for_its_turn_is_no_answer() {
    let h = one_track();
    let (id, _) = hold_two_subs(&h);
    let mut c = client(&h);
    h.refuse_persists(|_, transition| matches!(transition.event, Some(Event::DecisionDone { .. })));
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("the decision that failed", |h| h.state_of(&id) == "Failed");
    h.allow_persists();
    let (slot, _) = common::second_rip_holds_the_slot(&h, &id);
    updates(&mut c, &id);
    c.ok("retry", json!({"job": id}));
    let told = updates(&mut c, &id);
    assert!(told.iter().all(|(state, answered)| state == "Failed" && answered.is_none()), "{told:?}");
    assert_eq!((h.state_of(&id).as_str(), seen_answered(&h, &id)), ("Failed", None));
    slot.release();
    let on = c.until_state(Some(&id), "Decided");
    assert_eq!(on.get("answered"), None, "{on}");
}

/// RF-R5: the slot is granted, but the approval cannot be written into the job's record, so it is gone and the job is
/// held as before. The clients are told that it waits for an answer again, and its sheet takes one.
#[test]
fn an_answer_that_could_not_be_delivered_is_taken_back() {
    let h = one_track();
    let (id, target) = hold_two_subs(&h);
    let (slot, _) = common::second_rip_holds_the_slot(&h, &id);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    updates(&mut c, &id);
    h.refuse_persists(|_, transition| matches!(transition.event, Some(Event::ReviewApproved { .. })));
    c.ok("review_action", approving(&doc, json!({})));
    assert_eq!(updates(&mut c, &id), [("NeedsReview".to_string(), Some(true))]);
    slot.release();
    let of_the_job = |push: &Envelope| push.kind == "job_update" && push.payload["id"] == json!(id);
    let told = c.until("the answer taken back", |push| of_the_job(push) && push.payload.get("answered").is_none());
    assert_eq!(told.last().unwrap().payload["state"]["state"], "NeedsReview");
    assert_eq!(seen_answered(&h, &id), None);
    h.allow_persists();
    fs::remove_file(&target).unwrap();
    c.ok("review_action", approving(&doc, json!({})));
    filed(&h, &id);
}

/// A review.json that is there and cannot be read is no empty one: nobody could tell whether the job was answered. The
/// sheet and every answer that brings a stamp are refused with the file and the reason, until it can be read again.
#[test]
fn a_review_file_that_cannot_be_read_is_not_taken_for_none() {
    let h = one_track();
    let (id, _) = hold_two_subs(&h);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    let review = h.job_dir(&id).join("review.json");
    fs::create_dir(&review).unwrap();
    let discard = json!({"job": id, "stamp": doc.stamp});
    let approval = approving(&doc, json!({}));
    for (kind, payload) in [("review", json!({"job": id})), ("review_action", approval), ("discard", discard.clone())] {
        let (code, message) = refusal_of(&mut c, kind, payload);
        assert!(code.is_none() && message.starts_with(&format!("{}: ", review.display())), "{kind}: {message}");
    }
    assert_eq!(h.state_of(&id), "NeedsReview");
    fs::remove_dir(&review).unwrap();
    assert_eq!(document(&mut c, &id).stamp, doc.stamp);
    assert_eq!(c.ok("discard", discard), Value::Null);
}

/// KP3-R9: an approval that only names a track with the word it stands as is recorded, in review.json and in the disc's
/// remembered file, though it changes nothing; and so is one with nothing in it of a job whose two tracks were asked
/// about. A job held for the file at its path alone was asked nothing: approved with nothing, it writes neither file.
#[test]
fn an_approval_that_only_confirms_writes_both_files() {
    for (h, asks, confirms) in [(harness(), true, true), (harness(), true, false), (one_track(), false, false)] {
        let (id, target) = hold_two_subs(&h);
        let mut c = client(&h);
        let doc = document(&mut c, &id);
        let items = doc.titles.iter().flat_map(|title| &title.items);
        let tracks: Vec<_> = items.filter(|item| item.kind == ItemKind::Subtitle).collect();
        assert_eq!(tracks.iter().filter(|item| item.in_doubt).count(), if asks { 2 } else { 0 }, "{doc:?}");
        fs::remove_file(&target).unwrap();
        if asks {
            common::file_with_both_subtitles(&h, &id);
        }
        let review = h.job_dir(&id).join("review.json");
        let remembered = h.data().join("remembered").join(format!("{}.json", h.fingerprint("movie-direct")));
        let mut approval = json!({"job": id, "action": "approve"});
        if confirms {
            // A name that is no item's is refused as an answer with it is, and nothing is written.
            let wrong = json!({"job": id, "action": "approve", "named": {"t00-00800 sub 99": "regular"}});
            assert_eq!(c.err("review_action", wrong), "no item \"t00-00800 sub 99\" on this sheet");
            assert!(!review.exists());
            approval["named"] = json!({tracks[0].id.clone(): tracks[0].stands});
        }
        c.ok("review_action", approval);
        filed(&h, &id);
        assert_eq!((review.is_file(), remembered.is_file()), (asks, asks), "{}", job_log(&h, &id));
        if !asks {
            continue;
        }
        assert_eq!(h.record(&id).titles[0].decision.as_ref().unwrap().subtitles.kept.len(), 2);
        let written: Value = serde_json::from_str(&fs::read_to_string(&review).unwrap()).unwrap();
        assert_eq!(overrides_from_value(&written["overrides"]).unwrap(), Overrides::default(), "{written}");
        let reviews = written["reviews"].as_array().unwrap();
        assert_eq!(reviews.len(), 1, "{written}");
        assert_eq!(reviews[0]["asked"], json!([tracks[0].id, tracks[1].id]), "{written}");
        let named = json!({tracks[0].id.clone(): tracks[0].stands});
        assert_eq!(reviews[0].get("named"), confirms.then_some(&named), "{written}");
    }
}

/// KP3-R9: the two subtitle tracks that the user was asked about and approved with nothing are the user's in the
/// disc's remembered file, so the next rip of the disc, under the same answers, is not held for them. It is held for
/// the first job's file at its path.
#[test]
fn a_question_approved_as_it_stands_is_not_asked_at_the_next_rip() {
    let h = harness();
    let first = common::filed_with_both_subtitles(&h);
    let decided = |id: &str| h.record(id).titles[0].decision.clone().unwrap();
    assert!(decided(&first).reviews.contains(&ReviewReason::SubtitleAmbiguous));
    let remembered = h.data().join("remembered").join(format!("{}.json", h.fingerprint("movie-direct")));
    let remembered: Value = serde_json::from_str(&fs::read_to_string(remembered).unwrap()).unwrap();
    let title = &remembered["titles"][0];
    assert_eq!(title["subtitles"].as_array().unwrap().len(), 2, "{remembered}");
    assert!(title["subtitles"].as_array().unwrap().iter().all(|entry| entry["by"] == "user"), "{remembered}");
    assert!(title["audio"].as_array().unwrap().iter().all(|entry| entry["by"] == "rules"), "{remembered}");
    assert!(remembered["by"] == "rules" && remembered["keep"].is_object(), "{remembered}");

    let mut c = client(&h);
    c.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", "movie-direct");
    let second = format!("{}-2", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("the second job is held", |h| h.job_ids().contains(&second) && h.state_of(&second) == "NeedsReview");
    let (before, after) = (decided(&first), decided(&second));
    assert_eq!(after.reviews, [ReviewReason::PathCollision]);
    let kept = |decision: &FileDecision| -> Vec<_> {
        decision.subtitles.kept.iter().map(|track| (track.stream, track.role)).collect()
    };
    assert_eq!(kept(&after), kept(&before));
    assert!(after.subtitles.kept.iter().all(|track| track.decided_by == "remembered"), "{:?}", after.subtitles);
}

/// KP3-R9 for a question that names no track: neither subtitle track has a line, so none is kept and nothing on the
/// sheet is in doubt. An approval with nothing in it is recorded all the same, and the disc's remembered file is
/// written, so the next rip is held for the first job's file alone. A job from before the questions on what to keep
/// writes no such file, also when a label puts its review into review.json.
#[test]
fn a_question_that_names_no_track_is_not_asked_at_the_next_rip() {
    for of_the_group in [true, false] {
        let h = harness();
        let no_line = r#"{"packets": [{"pts_time": "3.000000", "duration_time": "0.000000", "size": "30"}]}"#;
        for packets in ["packets-s0.json", "packets-s1.json"] {
            fs::write(h.tools().join(packets), no_line).unwrap();
        }
        // What the copy says it wrote is what the listings hold, or the job fails there.
        let path = h.tools().join("evidence-report.txt");
        let report = fs::read_to_string(&path).unwrap();
        assert_eq!(report.matches(": 3 packets ").count(), 4, "{report}");
        fs::write(&path, report.replace(": 3 packets ", ": 1 packets ")).unwrap();
        let fingerprint = h.fingerprint("movie-direct");
        let [first, second] = [1, 2].map(|n| format!("{}-{n}", fingerprint.to_ascii_lowercase()));
        let decided = |id: &str| h.record(id).titles[0].decision.clone().unwrap();
        h.insert("tok0", "movie-direct");
        h.wait("the job is held", |h| h.state_of(&first) == "NeedsReview");
        assert_eq!(decided(&first).reviews, [ReviewReason::SubtitleAmbiguous]);
        let mut approval = json!({"job": first, "action": "approve"});
        if !of_the_group {
            let path = h.job_dir(&first).join("settings.json");
            let mut own: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert!(own.as_object_mut().unwrap().remove("keep").is_some());
            fs::write(&path, own.to_string()).unwrap();
            h.restart();
            approval["labels"] = json!([{"title": 0, "stream": 1, "kind": "audio", "label": "commentary"}]);
        }
        let mut c = client(&h);
        let doc = document(&mut c, &first);
        assert!(asked_items(&doc).is_empty(), "{doc:?}");
        c.ok("review_action", approval);
        filed(&h, &first);
        assert!(decided(&first).subtitles.kept.is_empty());
        let review = fs::read_to_string(h.job_dir(&first).join("review.json")).expect("review.json is written");
        let review: Value = serde_json::from_str(&review).unwrap();
        assert_eq!(review["reviews"][0]["reasons"], json!(["subtitle_ambiguous"]), "{review}");
        assert_eq!((review["reviews"][0].get("asked"), review["reviews"][0].get("named")), (None, None), "{review}");
        let remembered = h.data().join("remembered").join(format!("{fingerprint}.json"));
        assert_eq!(remembered.is_file(), of_the_group, "{}", job_log(&h, &first));
        if of_the_group {
            let remembered: Value = serde_json::from_str(&fs::read_to_string(remembered).unwrap()).unwrap();
            let entries = remembered["titles"][0]["subtitles"].as_array().unwrap();
            assert!(entries.iter().all(|entry| entry["by"] == "rules"), "{remembered}");
            c.ok("rip_again", json!({"job": first}));
            h.remove("tok0");
            h.insert("tok0", "movie-direct");
            h.wait("the second job is held", |h| h.job_ids().contains(&second) && h.state_of(&second) == "NeedsReview");
            assert_eq!(decided(&second).reviews, [ReviewReason::PathCollision]);
        }
    }
}

/// `movie-direct` with two sound tracks in place of its one: stream 1 in the language `first`, or without one, and
/// stream 2 in German.
fn harness_with_two_sounds(first: Option<&str>) -> Harness {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], settings);
    let scan = fs::read_to_string(h.tools().join("scan.txt")).unwrap();
    let (sound, others): (Vec<&str>, Vec<&str>) = scan.lines().partition(|line| line.starts_with("SINFO:0,1,"));
    let mut lines: Vec<String> = others.iter().map(|line| line.to_string()).collect();
    // Attributes 3, 4 and 30 name the language.
    let names_it = |line: &str| [3, 4, 30].iter().any(|at| line.starts_with(&format!("SINFO:0,1,{at},")));
    for (stream, language) in [(1, first), (2, Some("deu"))] {
        let own = sound.iter().filter(|line| !names_it(line));
        lines.extend(own.map(|line| line.replacen("SINFO:0,1,", &format!("SINFO:0,{stream},"), 1)));
        lines.extend(language.map(|code| format!("SINFO:0,{stream},3,0,\"{code}\"")));
    }
    fs::write(h.tools().join("scan.txt"), lines.join("\n") + "\n").unwrap();
    let mut probed = json_file(&h.tools().join("ffprobe-streams.json"));
    let mut second = probed["streams"][1].clone();
    (second["index"], second["tags"]["language"]) = (json!(2), json!("ger"));
    probed["streams"][1]["tags"] = first.map_or(json!({}), |code| json!({"language": code}));
    probed["streams"].as_array_mut().unwrap().push(second);
    fs::write(h.tools().join("ffprobe-streams.json"), probed.to_string()).unwrap();
    let mut ident = common::ident_of(&h.tools().join(common::RAW_HEADER));
    let mut second = ident["tracks"][1].clone();
    (second["id"], second["properties"]["language"]) = (json!(2), json!("ger"));
    ident["tracks"][1]["properties"]["language"] = json!(first.unwrap_or("und"));
    ident["tracks"].as_array_mut().unwrap().push(second);
    common::write_header(&h, common::RAW_HEADER, &ident);
    let hashes = "0,a,MD5=0f343b0931126a20f133d67c2b018a3b\n1,a,MD5=1f343b0931126a20f133d67c2b018a3b\n";
    fs::write(h.tools().join("streamhash-1.txt"), hashes).unwrap();
    h
}

fn json_file(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// KC-9 for two approvals of one job: while the file-phase slot is busy an approved job is still held, and can be
/// approved again. The second approval is judged with the answers of the first, which are in review.json. So it cannot
/// take the first one's sound track away and leave the movie silent, and one without words is taken where the first
/// one named a track.
#[test]
fn a_second_approval_does_not_take_the_first_ones_sound_away() {
    let answer = |stream: u32, word: &str| match word {
        "drop" => json!({"title": 0, "stream": stream, "action": "drop"}),
        _ => json!({"title": 0, "stream": stream, "action": "keep", "order": 0, "default": true}),
    };
    // Both tracks are left out for their languages; without a language the first one stands as kept.
    for (language, stands) in [(Some("spa"), vec![]), (None, vec![1])] {
        let h = harness_with_two_sounds(language);
        let id = held(&h, "movie-direct");
        let kept = |h: &Harness| -> Vec<u32> {
            let decision = h.record(&id).titles[0].decision.clone().unwrap();
            decision.audio.kept.iter().map(|track| track.stream).collect()
        };
        assert_eq!(kept(&h), stands, "{language:?}");
        // The job of the disc's next rip holds the slot in its Probe.
        let (slot, _) = common::second_rip_holds_the_slot(&h, &id);
        let mut c = client(&h);
        let mut first = json!({"job": id, "action": "approve"});
        first["overrides"] = json!({"audio": [answer(1, "drop"), answer(2, "keep")]});
        c.ok("review_action", first);
        let review = h.job_dir(&id).join("review.json");
        let recorded = json_file(&review);
        let second = json!({"job": id, "action": "approve", "overrides": {"audio": [answer(2, "drop")]}});
        let refused = "title t00-00800 would have no sound. Keep at least one of its sound tracks.";
        assert_eq!(c.err("review_action", second), refused, "{language:?}");
        assert_eq!(json_file(&review), recorded, "{language:?}");
        c.ok("review_action", json!({"job": id, "action": "approve"}));
        let audio = json_file(&review)["overrides"]["audio"].clone();
        assert_eq!(audio, recorded["overrides"]["audio"], "{language:?}");
        assert!(matches!(h.record(&id).state, State::NeedsReview { .. }), "{:?}", h.record(&id).state);

        slot.release();
        h.wait("the decision made again", |h| kept(h) == [2]);
    }
}

/// T35-R28: at most 8 review workers run at a time. With the staging share stalled, eight `review` requests for a filed
/// job each wait on a worker; a ninth review request, and a `discard_preview`, which runs as a review worker too, are
/// refused with sentence 4. Once the share answers the eight are answered, and the ended workers no longer count.
/// The gate is released when it is dropped too, so a failed assertion leaves no worker waiting.
#[test]
fn the_ninth_review_request_is_refused() {
    let h = harness();
    let id = common::filed_with_both_subtitles(&h);
    let mut c = client(&h);
    let staging = h.staging().to_str().unwrap().to_string();
    let gate = h.shares().stall(&staging);
    let waiting: Vec<u64> = (0..8).map(|_| c.send("review", json!({"job": id}))).collect();
    assert!(gate.wait_for_caller(WAIT * ci_factor()), "no review reached the staging share");
    let busy = "the engine is working on 8 review requests already; ask again in a moment";
    assert_eq!(c.err("review", json!({"job": id})), busy);
    assert_eq!(c.err("discard_preview", json!({"job": id})), busy);
    gate.release();
    let mut answered = Vec::new();
    while answered.len() < waiting.len() {
        match c.read() {
            Reply::Ok { id: Some(n), .. } => answered.push(n),
            Reply::Push(_) => {}
            other => panic!("a review not answered with its document: {other:?}"),
        }
    }
    answered.sort_unstable();
    assert_eq!(answered, waiting);
    // A worker answers before its thread has finished, and the owner counts threads not yet finished, so the next
    // request may still be refused for a moment. It is sent again until it is taken, within a bounded wait.
    let deadline = std::time::Instant::now() + WAIT * ci_factor();
    let doc = loop {
        match c.request("review", json!({"job": id})) {
            Reply::Ok { result, .. } => break result,
            Reply::Error { message, .. } if message == busy && std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => panic!("the review after the eight was not taken: {other:?}"),
        }
    };
    let _: ReviewDoc = serde_json::from_value(doc).expect("the engine's document is a review document");
}

/// T35-R29: a discarded job whose data a pass found gone on every root is left out of the later passes of the engine
/// run, so a staging share that is down later counts no job of it as skipped.
#[test]
fn a_discarded_job_whose_data_is_gone_is_left_out_of_later_passes() {
    let h = harness();
    let (id, _) = hold_two_subs(&h);
    let staged = h.staging().join(&id);
    fs::create_dir_all(staged.join("rip")).unwrap();
    fs::write(staged.join("rip/title_t00.mkv"), b"rip").unwrap();
    let mut c = client(&h);
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    h.wait("the discard's pass", |h| h.engine_log().contains(&format!("cleanup: {id}: deleted its staging folder")));
    h.run_cleanup();
    assert!(!staged.exists());
    let root = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&root, Reach::Unreachable("cable out".to_string()));
    let library = h.library().to_str().unwrap().to_string();
    h.shares().set_reach(&library, Reach::Unreachable("cable out".to_string()));
    h.run_cleanup();
    let log = h.engine_log();
    assert!(!log.contains("job(s) skipped"), "{log}");
}

/// movie-direct planned in copy mode and copied (T36-E16's stack), with no title ripped directly.
fn copy_harness() -> Harness {
    let scenarios = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy"];
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, common::copy_only())
}

/// Sentence 11: an approval after the copy that gives no title a role.
fn no_title(id: &str) -> String {
    format!("job {id} is held after its copy: say which titles to extract (review {id})")
}

/// Sentence 15: a track answer or a label at a hold after the copy.
fn tracks_later(id: &str) -> String {
    format!("job {id} is held after its copy: its tracks are answered once its titles are extracted")
}

/// `<staging>\<job id>\backup\BDMV\STREAM\<clip>`, the file of the copy a title of a copy hold names to play.
fn in_the_copy(h: &Harness, id: &str, clip: &str) -> String {
    h.staging().join(id).join("backup").join("BDMV").join("STREAM").join(clip).display().to_string()
}

/// T36-R19, T36-R24: a job held after its copy is reviewed from the scans alone. The document is a copy hold's, with
/// both offered titles, each with its segment map, and the largest clip of its segments in the copy to play, as the
/// job folder's `files.json` sizes them. The disc lists only clip 1, so title 1 has no file until `files.json` lists
/// clip 2. The owner was told the job needs review.
#[test]
fn a_copy_hold_is_reviewed_with_scan_data_and_a_file_to_play() {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    assert_eq!(doc.held, HeldAs::AfterCopy);
    let titles: Vec<(&str, u32, Option<&str>)> =
        doc.titles.iter().map(|title| (title.key.as_str(), title.scan_title, title.segments.as_deref())).collect();
    assert_eq!(titles, [("t00-00800", 0, Some("1")), ("t01-00801", 1, Some("2"))]);
    assert_eq!(doc.titles[0].staged_path, Some(in_the_copy(&h, &id, "00001.m2ts")));
    assert_eq!(doc.titles[1].staged_path, None, "the disc's files.json does not list clip 2");
    let told = h.notifications().iter().any(|sent| matches!(sent.event, NotifyEvent::NeedsReview { .. }));
    assert!(told, "{:?}", h.notifications());
    let listing = h.job_dir(&id).join("files.json");
    let mut files: Value = serde_json::from_slice(&fs::read(&listing).unwrap()).unwrap();
    files.as_array_mut().unwrap().push(json!({"path": "BDMV/STREAM/00002.m2ts", "size": 2048}));
    fs::write(&listing, files.to_string()).unwrap();
    let doc = document(&mut c, &id);
    assert_eq!(doc.titles[1].staged_path, Some(in_the_copy(&h, &id, "00002.m2ts")));
}

/// Review focus 5, T36-R10: an approval after the copy with no answer is refused with sentence 11, answers that want
/// no title with sentence 12, and a track answer or a label with sentence 15, the label before anything else. Nothing
/// is written and the job is still held after its copy.
#[test]
fn an_approval_after_the_copy_without_a_wanted_title_is_refused() {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve"})), no_title(&id));
    let neither = json!({"titles": [{"title": 0, "role": "ignored"}, {"title": 1, "role": "ignored"}]});
    let refused = c.err("review_action", json!({"job": id, "action": "approve", "overrides": neither}));
    let nothing = "the answers leave no title to extract: give at least one title a role, or discard the job";
    assert_eq!(refused, nothing);
    let track = Overrides {
        subtitles: vec![SubtitleTrackOverride { title: 0, stream: 3, action: SubtitleOverride::Drop }],
        ..Overrides::default()
    };
    let track = serde_json::to_value(&track).unwrap();
    let refused = c.err("review_action", json!({"job": id, "action": "approve", "overrides": track}));
    assert_eq!(refused, tracks_later(&id));
    let film = json!({"titles": [{"title": 0, "role": "feature"}]});
    let label = ReviewLabel { title: 0, stream: 3, kind: LabelKind::Subtitle, label: "sdh".to_string() };
    let labels = serde_json::to_value([label]).unwrap();
    let approval = json!({"job": id, "action": "approve", "overrides": film, "labels": labels});
    // The refusal is about the track that the label names (RF-R6).
    match c.request("review_action", approval) {
        Reply::Error { message, code, about, .. } => {
            assert_eq!((message, code), (tracks_later(&id), Some(RefusalCode::TracksLater)));
            assert_eq!(about.as_deref(), Some("t00-00800 sub 3"));
        }
        other => panic!("not refused: {other:?}"),
    }
    h.settle();
    for file in ["review.json", "review-labels.json"] {
        assert!(!h.job_dir(&id).join(file).exists(), "{file} was written");
    }
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::AfterCopy });
    assert!(!events(&h, &id).iter().any(|event| matches!(event, Event::ReviewApproved { .. })));
}

/// T36-R9, T36-R10: an approval after the copy that names one title saves both, the other as not wanted, and starts
/// the extraction: ReviewApproved with those answers and no approved reason gives Extracting with CheckSpace. The
/// extraction is Task 10's, so the test ends there.
#[test]
fn an_approval_after_the_copy_saves_every_title_and_starts_the_extraction() {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    common::approve_titles(&mut c, &id, 0);
    let approved = |h: &Harness| events(h, &id).iter().any(|event| matches!(event, Event::ReviewApproved { .. }));
    h.wait("the approval delivered", approved);
    let both = vec![
        TitleOverrideEntry { title: 0, role: TitleRole::Feature },
        TitleOverrideEntry { title: 1, role: TitleRole::Ignored },
    ];
    let saved: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("review.json")).unwrap()).unwrap();
    let saved = overrides_from_value(&saved["overrides"]).unwrap();
    assert_eq!(saved.titles, both);
    let lines = h.transitions(&id);
    let line = lines.iter().find(|line| matches!(line.event, Some(Event::ReviewApproved { .. }))).unwrap();
    let Some(Event::ReviewApproved { overrides, approved_reasons }) = &line.event else { unreachable!() };
    assert_eq!((&overrides.titles, approved_reasons.is_empty()), (&both, true), "{line:?}");
    assert_eq!(line.old, Some(State::NeedsReview { held: Held::AfterCopy }));
    assert_eq!((&line.new, &line.actions), (&State::Extracting, &vec![Action::CheckSpace]));
}

/// Spec 6.3, T36-R20: a job held after its copy can be discarded; its whole folder on staging, the copy with it, is
/// deleted.
#[test]
fn a_job_held_after_its_copy_can_be_discarded() {
    let h = copy_harness();
    let id = common::held_after_copy(&h, "movie-direct");
    let staged = h.staging().join(&id);
    assert!(staged.join("backup").join("BDMV").join("index.bdmv").is_file());
    let mut c = client(&h);
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    h.wait("the staging folder deleted", |_| !staged.exists());
    assert_eq!(h.state_of(&id), "Discarded");
}
