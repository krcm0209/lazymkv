//! Whole jobs through a review, over the stand-ins (phase 3 design, parts 6.2 to 6.7): a disc with two English subtitle
//! streams is inserted and held at the disposition gate by a file at its final path; the owner's `review` document is
//! read from the engine, an answer is built from an item of that document, and the job is approved and filed.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{first_kept_subtitle, held, hold_two_subs, remux_subtitle_tracks, subtitle_item_id};
use common::{Client, WAIT};
use lazymkv_core::decision::FileDecision;
use lazymkv_core::ipc::Reply;
use lazymkv_core::job::{Action, Event, Held, NotifyEvent, State};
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
/// `review_action`. The answer is built from an item of the engine's own document, and the stand-in mkvmerge is asked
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
    h.on_spawn(&["-J", ".partial"], move || {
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
    let answers = answers_of(&doc, &[(collision.id.clone(), "keep_both".to_string())]).unwrap();
    assert!(answers.overrides.subtitles.is_empty() && answers.overrides.audio.is_empty(), "{:?}", answers.overrides);
    assert_eq!(answers.overrides.collision.len(), 1);
    let second = serde_json::to_value(&answers.overrides).unwrap();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": second}));
    filed(&h, &id);
    let folder = "Synthetic Movie (2001) {tmdb-900001}";
    let copy = h.library().join(folder).join(format!("{folder} - 1080p 2.mkv"));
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

/// KP3-R9: an approval that only names a track with the word it stands as is recorded, in review.json and in the disc's
/// remembered file, though it changes nothing; and so is one with nothing in it of a job whose two tracks were asked
/// about. A job held for the file at its path alone was asked nothing: approved with nothing, it writes neither file.
#[test]
fn an_approval_that_only_confirms_writes_both_files() {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let one_track = || Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], settings.clone());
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
    let mut ident = json_file(&h.tools().join("ident-raw.json"));
    let mut second = ident["tracks"][1].clone();
    (second["id"], second["properties"]["language"]) = (json!(2), json!("ger"));
    ident["tracks"][1]["properties"]["language"] = json!(first.unwrap_or("und"));
    ident["tracks"].as_array_mut().unwrap().push(second);
    fs::write(h.tools().join("ident-raw.json"), ident.to_string()).unwrap();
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
