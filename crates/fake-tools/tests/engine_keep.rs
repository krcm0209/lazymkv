//! The gate before a new job (the what-to-keep design, part 8; plan 3, Task 8): a new disc waits until every question
//! on what to keep is answered and the set-up is finished, the snapshot and the `overview` say so, and one notification
//! tells of it.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::{held, wait_filed, Client, ProbeHold};
use lazymkv_core::ipc::Reply;
use lazymkv_core::job::Event;
use lazymkv_core::keep::todays_answers;
use lazymkv_core::settings::SettingsProblem;
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

const DISC: &str = "movie-direct";
/// The volume label of `DISC`, from its `disc.json`.
const LABEL: &str = "SYNTHETIC_MOVIE";
const KEY: &str = "t00-00800";
/// The reasons a waiting disc is listed with.
const ANSWERS: &str = "lazymkv has to know first what to keep.";
const SET_UP: &str = "the set-up is not finished yet.";

fn on(scenarios: &[&str], settings: Value) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings)
}

/// A client that has read its snapshot, and that snapshot.
fn client(h: &Harness) -> (Client, Value) {
    let mut c = Client::open(h);
    let snapshot = c.snapshot();
    (c, snapshot)
}

/// Waits until engine.log has said `times` times that no job starts in `drive` while a question is open.
fn asked_first(h: &Harness, drive: &str, times: usize) {
    let line = format!("{drive}: no job starts: the questions on what to keep are open");
    h.wait("the disc waits for the answers", |h| h.engine_log().matches(&line).count() == times);
}

/// `discs_waiting` with `DISC` alone, in tok0.
fn waiting(reason: &str) -> Value {
    json!([{"drive": "tok0", "label": LABEL, "reason": reason}])
}

/// The folders under `jobs/`, whole or not.
fn job_folders(h: &Harness) -> usize {
    fs::read_dir(h.data().join("jobs")).map_or(0, |entries| entries.count())
}

/// Reads until a job is filed. No overview until then lists a disc that waits, and no second snapshot comes.
fn filed_without_waiting(c: &mut Client) {
    loop {
        let envelope = c.push();
        assert_ne!(envelope.kind, "snapshot");
        if envelope.kind == "job_update" && envelope.payload["state"]["state"] == "Filed" {
            break;
        }
    }
    while let Some(overview) = c.next_overview_within(Duration::ZERO) {
        assert_eq!(overview["discs_waiting"], json!([]));
    }
}

/// Reads the overviews until none has come for longer than the second between two of them, so that the next change is
/// sent at once, before the engine reads another message. It answers nothing: a slow engine may send one more.
fn all_sent(c: &mut Client) {
    while c.next_overview_within(Duration::from_millis(1500)).is_some() {}
}

fn json_of(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// `settings` as a version from before the questions wrote them: without the group and `setup_done`, with the two keys
/// that have left section 14.
fn from_before(mut settings: Value) -> Value {
    let keys = settings.as_object_mut().unwrap();
    assert!(keys.remove("keep").is_some());
    keys.remove("setup_done");
    keys.insert("prefer_most_channels".to_string(), json!(true));
    keys.insert("original_language_first".to_string(), json!(true));
    settings
}

#[test]
fn a_disc_put_in_before_the_answers_waits_and_the_last_answer_starts_it() {
    let h = on(&[DISC], json!({"keep": null}));
    h.insert("tok0", DISC);
    asked_first(&h, "tok0", 1);
    let (mut c, snapshot) = client(&h);
    assert_eq!(snapshot["keep_open"].as_array().unwrap().len(), 18, "{}", snapshot["keep_open"]);
    assert_eq!(snapshot["keep_open"][0], "scope");
    assert_eq!(snapshot["discs_waiting"], waiting(ANSWERS));

    let mut all_but_one = serde_json::to_value(todays_answers()).unwrap();
    all_but_one["cuts"] = json!(null);
    c.ok("settings_set", json!({ "keep": all_but_one }));
    asked_first(&h, "tok0", 2);
    let overview = c.until_overview(|o| {
        assert_eq!(o["discs_waiting"], waiting(ANSWERS), "it waits all the time");
        o["keep_open"] == json!(["cuts"])
    });
    assert_eq!(overview["settings"]["keep"]["cuts"], json!(null));
    h.settle();
    assert_eq!(job_folders(&h), 0);
    assert!(h.ejector().calls().is_empty());

    c.ok("settings_set", json!({"keep": {"cuts": "every"}}));
    // The client hears of the last answer and of the disc in one overview.
    let overview = c.until_overview(|o| o["keep_open"] == json!([]));
    assert_eq!(overview["discs_waiting"], json!([]));
    filed_without_waiting(&mut c);
    let ids = h.job_ids();
    assert_eq!(ids.len(), 1);
    let own = json_of(&h.job_dir(&ids[0]).join("settings.json"));
    assert_eq!(own["keep"], serde_json::to_value(todays_answers()).unwrap());
    assert_eq!(own["keep"]["asked"], 1);
}

#[test]
fn one_notification_for_each_insertion_however_often_the_settings_change() {
    let h = on(&[DISC], json!({"keep": null}));
    h.insert("tok0", DISC);
    asked_first(&h, "tok0", 1);
    let (mut c, _) = client(&h);
    let changes = [json!({"cache_mb": 512}), json!({"retention_days": 3}), json!({"minlength_s": 300})];
    for (times, change) in (2..).zip(changes) {
        c.ok("settings_set", change);
        asked_first(&h, "tok0", times);
    }
    h.settle();
    let sent = h.notifications();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(serde_json::to_value(&sent[0].event).unwrap(), json!({"event": "waiting", "reason": "answers"}));
    assert_eq!((&sent[0].job_id, sent[0].drive.as_deref()), (&None, Some("tok0")));
    assert_eq!(
        sent[0].message,
        "The disc in drive tok0: before I rip it, I need to know what to keep. Answer with: lazymkvctl keep ask"
    );

    h.remove("tok0");
    h.insert("tok0", DISC);
    asked_first(&h, "tok0", 5);
    h.settle();
    let sent = h.notifications();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[0], sent[1]);
}

/// The walk of an earlier insertion ends after the one of the disc that is in the drive now. Its failure is told, but
/// it says nothing of this disc, which stays listed.
#[test]
fn an_older_walk_that_fails_later_leaves_the_disc_listed() {
    let h = on(&[DISC], json!({"keep": null}));
    h.insert_root("tok0", &h.data().join("no-volume"));
    h.insert("tok0", DISC);
    asked_first(&h, "tok0", 1);
    let failed = "tok0: the volume did not appear within drive_ready_timeout_s (1 s)";
    h.wait("the older walk fails", |h| h.engine_log().contains(failed) && h.notifications().len() == 2);
    let (_, snapshot) = client(&h);
    assert_eq!(snapshot["discs_waiting"], waiting(ANSWERS));
}

/// KP3-R6: an engine that starts again does not know what it told before, so it tells once more of a disc that waits.
#[test]
fn the_engine_started_again_tells_of_a_waiting_disc_once_more() {
    let h = on(&[DISC], json!({"keep": null}));
    h.insert("tok0", DISC);
    asked_first(&h, "tok0", 1);
    h.settle();
    assert_eq!(h.notifications().len(), 1);
    h.restart();
    asked_first(&h, "tok0", 2);
    h.settle();
    let sent = h.notifications();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[0], sent[1]);
    let (_, snapshot) = client(&h);
    assert_eq!(snapshot["discs_waiting"], waiting(ANSWERS));
    assert_eq!(job_folders(&h), 0);
}

/// A disc that is to be ripped again starts a new job, so it waits as a new disc does, and stays armed until then.
#[test]
fn a_disc_to_be_ripped_again_waits_for_the_answers_too() {
    let h = on(&[DISC], json!({}));
    h.insert("tok0", DISC);
    let [first, second] = [1, 2].map(|n| format!("{}-{n}", h.fingerprint(DISC).to_ascii_lowercase()));
    wait_filed(&h, &first);
    let (mut c, _) = client(&h);
    c.ok("rip_again", json!({"job": first}));
    c.ok("settings_set", json!({"keep": {"cuts": null}}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    asked_first(&h, "tok0", 1);
    let (_, snapshot) = client(&h);
    assert_eq!((&snapshot["keep_open"], &snapshot["discs_waiting"]), (&json!(["cuts"]), &waiting(ANSWERS)));
    h.settle();
    assert_eq!(h.job_ids(), [first.clone()]);
    assert!(h.record(&first).rip_again);

    c.ok("settings_set", json!({"keep": {"cuts": "every"}}));
    // It is held for the first job's file at its path.
    h.wait("the next job is held", |h| h.job_ids().contains(&second) && h.state_of(&second) == "NeedsReview");
    let (_, snapshot) = client(&h);
    assert_eq!(snapshot["discs_waiting"], json!([]));
    assert_eq!(h.job_ids(), [first, second]);
}

#[test]
fn a_disc_waits_until_the_set_up_is_finished() {
    let h = on(&[DISC], json!({"keep": null, "setup_done": false}));
    h.insert("tok0", DISC);
    asked_first(&h, "tok0", 1);
    let (mut c, snapshot) = client(&h);
    assert_eq!(snapshot["discs_waiting"], waiting(ANSWERS));

    c.ok("settings_set", json!({"keep": todays_answers()}));
    let overview = c.until_overview(|o| {
        assert!(o["keep_open"] != json!([]) || o["discs_waiting"] != waiting(ANSWERS), "{o}");
        o["discs_waiting"] == waiting(SET_UP)
    });
    assert_eq!(overview["keep_open"], json!([]));
    // The user reads what is missing, and engine.log names its key.
    let logged = "tok0: no job starts: the set-up is not finished (setup_done is not on)\n";
    assert_eq!(h.engine_log().matches(logged).count(), 1, "{}", h.engine_log());
    h.settle();
    assert_eq!((h.notifications().len(), job_folders(&h)), (1, 0));

    c.ok("settings_set", json!({"setup_done": true}));
    c.until_overview(|o| o["discs_waiting"] == json!([]));
    filed_without_waiting(&mut c);
    let (_, snapshot) = client(&h);
    assert_eq!(snapshot["discs_waiting"], json!([]));
}

/// The overview with the changed setting does not list the disc with a reason that the change has ended, although its
/// walk has only begun.
#[test]
fn a_disc_is_listed_no_more_with_a_reason_that_is_gone() {
    let broken = json!({"keep_tuning_evidence": true, "tuning_root": null});
    for (key, before) in [
        ("setup_done", json!({"setup_done": false})),
        ("staging_root", json!({"staging_root": null})),
        ("keep_tuning_evidence", broken),
    ] {
        let h = on(&[DISC], before);
        let (mut c, _) = client(&h);
        h.insert("tok0", DISC);
        h.deliver();
        c.until_overview(|o| o["discs_waiting"] != json!([]));
        all_sent(&mut c);
        let set = match key {
            "setup_done" => json!(true),
            "staging_root" => json!(h.staging()),
            _ => json!(false),
        };
        c.ok("settings_set", json!({key: set}));
        let overview = c.next_overview();
        assert_eq!((&overview["settings"][key], &overview["discs_waiting"]), (&set, &json!([])), "{key}");
        filed_without_waiting(&mut c);
    }
}

#[test]
fn a_known_disc_goes_on_while_a_question_is_open() {
    let h = on(&[DISC, "movie-direct-hang"], json!({}));
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let rip = h.job_dir(&id).join(KEY).join("rip.txt");
    h.wait("the rip runs", |_| rip.is_file());
    h.remove("tok0");
    let killed = h.job_dir(&id).join(KEY).join("rip.txt.exit.json");
    h.wait("the rip is killed", |_| killed.is_file());
    h.settle();
    assert_eq!(h.transitions(&id).pop().unwrap().event, Some(Event::MediaRemoved));
    // The next rip ends: the scenario's own answers in place of those that hang.
    let answers = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/makemkvcon64.json");
    fs::write(h.tools().join("makemkvcon64.json"), fs::read(answers).unwrap()).unwrap();
    let (mut c, _) = client(&h);
    c.ok("settings_set", json!({"keep": null}));
    c.until_overview(|o| o["keep_open"].as_array().unwrap().len() == 18);

    // The job that waits for its disc takes it.
    h.insert("tok0", DISC);
    wait_filed(&h, &id);
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::MediaArrived)));
    h.wait("the disc is out", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
    // The filed job's disc is ejected again.
    h.insert("tok0", DISC);
    h.wait("the second eject", |h| h.ejector().calls().len() == 2);
    h.settle();
    assert_eq!(h.job_ids(), [id]);
    assert!(!h.engine_log().contains("no job starts"), "{}", h.engine_log());

    // A new disc waits.
    h.insert("tok1", "disc-b");
    asked_first(&h, "tok1", 1);
    let (_, snapshot) = client(&h);
    assert_eq!(snapshot["discs_waiting"], json!([{"drive": "tok1", "label": "DISC-B", "reason": ANSWERS}]));
}

#[test]
fn a_disc_that_waits_for_a_folder_or_a_broken_setting_is_listed() {
    let h = on(&[DISC], json!({"staging_root": null}));
    let root = h.volume_root(DISC);
    let (mut c, _) = client(&h);
    h.insert("tok0", DISC);
    h.deliver();
    let overview = c.until_overview(|o| o["discs_waiting"] != json!([]));
    assert_eq!(overview["discs_waiting"], waiting("staging_root is not set."));
    assert!(h.engine_log().contains("tok0: no job starts: staging_root is unset"));
    h.settle();
    assert!(h.notifications().is_empty());
    // The walk that the next change starts fails.
    fs::remove_dir_all(root.join("BDMV").join("STREAM")).unwrap();
    c.ok("settings_set", json!({"cache_mb": 512}));
    c.until_overview(|o| o["discs_waiting"] == json!([]));

    let h = on(&[DISC], json!({}));
    fs::write(h.data().join("settings.json"), "{").unwrap();
    // A disc that is in at a restart is routed at once, without the default wait of 10 s.
    h.insert("tok0", DISC);
    h.restart();
    let (_, snapshot) = client(&h);
    let problem = &snapshot["problems"][0];
    assert_eq!(problem["key"], "settings.json");
    let reason = format!("a setting has a problem: settings.json: {}", problem["problem"].as_str().unwrap());
    assert_eq!(snapshot["discs_waiting"], waiting(&reason));
    h.settle();
    assert!(h.notifications().is_empty());
    assert_eq!(job_folders(&h), 0);
}

/// Review Focus 1. The disc in tok1 came before the question opened, and waited for the first job to be done with its
/// disc: it is asked when its turn comes.
#[test]
fn an_answer_that_opens_another_question_stops_the_next_disc_only() {
    let h = on(&[DISC], json!({"keep": {"sound_languages": ["eng"], "first_language": null}}));
    let hold = ProbeHold::on(&h, &["mkv", "disc:0", KEY]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(hold.wait_reached(), "the rip never started");
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    h.insert("tok1", "disc-b");
    let second = h.fingerprint("disc-b");
    h.wait("the second disc is known", |h| h.drives_json()["drives"]["tok1"]["fingerprint"] == json!(second));
    let (mut c, snapshot) = client(&h);
    assert_eq!((&snapshot["keep_open"], &snapshot["discs_waiting"]), (&json!([]), &json!([])));

    c.ok("settings_set", json!({"keep": {"sound_languages": ["eng", "deu"]}}));
    let overview = c.until_overview(|o| o["keep_open"] == json!(["first_language"]));
    assert_eq!(overview["discs_waiting"], json!([]));
    hold.release();
    wait_filed(&h, &id);
    asked_first(&h, "tok1", 1);
    assert_eq!(h.job_ids(), [id.clone()]);
    assert_eq!(json_of(&h.job_dir(&id).join("settings.json"))["keep"]["sound_languages"], json!(["eng"]));
    let (_, snapshot) = client(&h);
    assert_eq!(snapshot["keep_open"], json!(["first_language"]));
    assert_eq!(snapshot["discs_waiting"], json!([{"drive": "tok1", "label": "DISC-B", "reason": ANSWERS}]));
}

/// Review Focus 1. A folder of lazymkv's own that somebody wrote into settings.json by hand: the job that runs goes on
/// with its own settings, and the next disc waits.
#[test]
fn a_folder_of_lazymkvs_own_written_by_hand_stops_the_next_disc_only() {
    let h = on(&[DISC], json!({}));
    let hold = ProbeHold::on(&h, &["mkv", "disc:0", KEY]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(hold.wait_reached(), "the rip never started");
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let path = h.data().join("settings.json");
    let mut settings = json_of(&path);
    settings["tuning_root"] = json!(h.data().join("tuning"));
    fs::write(&path, settings.to_string()).unwrap();
    h.insert("tok1", "disc-b");
    let second = h.fingerprint("disc-b");
    h.wait("the second disc is known", |h| h.drives_json()["drives"]["tok1"]["fingerprint"] == json!(second));

    hold.release();
    wait_filed(&h, &id);
    let line = "tok1: no job starts: the settings have a problem: tuning_root: ";
    h.wait("the second disc waits", |h| h.engine_log().contains(line));
    let (_, snapshot) = client(&h);
    let waiting = snapshot["discs_waiting"].as_array().unwrap();
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!((&waiting[0]["drive"], &waiting[0]["label"]), (&json!("tok1"), &json!("DISC-B")));
    let reason = waiting[0]["reason"].as_str().unwrap();
    assert!(reason.starts_with("a setting has a problem: tuning_root: tuning_root "), "{reason}");
    let problems = snapshot["problems"].as_array().unwrap();
    assert!(problems.iter().any(|problem| problem["key"] == json!("tuning_root")), "{problems:?}");
    assert_eq!(h.job_ids(), [id]);
}

/// The walk of the disc in tok1 ended long before, and nothing else changes in a drive when its turn comes.
#[test]
fn a_client_hears_of_a_disc_that_starts_to_wait_when_its_turn_comes() {
    let h = on(&[DISC], json!({}));
    let hold = ProbeHold::on(&h, &["mkv", "disc:0", KEY]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(hold.wait_reached(), "the rip never started");
    h.insert("tok1", "disc-b");
    let second = h.fingerprint("disc-b");
    h.wait("the second disc is known", |h| h.drives_json()["drives"]["tok1"]["fingerprint"] == json!(second));
    let (mut c, _) = client(&h);
    c.ok("settings_set", json!({"keep": {"cuts": null}}));
    let overview = c.until_overview(|o| o["keep_open"] == json!(["cuts"]));
    assert_eq!(overview["discs_waiting"], json!([]));
    all_sent(&mut c);

    // The disc in tok0 stays in its drive. Requests are read in order, so the engine has the cancel before the rip ends.
    let cancel = c.send("cancel", json!({"job": format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase())}));
    c.ok("history", json!({}));
    hold.release();
    assert!(matches!(c.reply_to(cancel).1, Reply::Ok { .. }));
    let expected = json!([{"drive": "tok1", "label": "DISC-B", "reason": ANSWERS}]);
    c.until_overview(|o| o["discs_waiting"] == expected);
}

/// Review Focus 4: a whole settings file saved by a version from before the questions.
#[test]
fn a_settings_file_from_before_is_refused_by_name() {
    let h = on(&[DISC], json!({}));
    let path = h.data().join("settings.json");
    let before = fs::read(&path).unwrap();
    let (mut c, _) = client(&h);
    let refused = |key: &str, place: &str| SettingsProblem {
        key: key.to_string(),
        problem: format!("{key} is no setting any more. Its place is {place}."),
    };
    let expected = vec![
        refused("prefer_most_channels", "keep.first_track: \"speakers\" or \"quality\""),
        refused("original_language_first", "keep.first_language: \"own\" or a language"),
    ];
    match c.request("settings_set", from_before(json_of(&path))) {
        Reply::Error { message, problems, .. } => {
            assert_eq!((message.as_str(), problems), ("settings_set refused: 2 problems", expected));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read(&path).unwrap(), before);
}

/// KP3-R7: as an `overview`, and in no second snapshot beside it.
#[test]
fn a_client_hears_of_a_waiting_disc_without_connecting_again() {
    let h = on(&[DISC], json!({"keep": null}));
    let (mut c, _) = client(&h);
    h.insert("tok0", DISC);
    h.deliver();
    let overview = c.until_overview(|o| o["discs_waiting"] != json!([]));
    assert_eq!(overview["discs_waiting"], waiting(ANSWERS));
    h.remove("tok0");
    h.deliver();
    c.until_overview(|o| o["discs_waiting"] == json!([]));
    h.settle();
    c.ok("history", json!({}));
    assert!(c.pushes.is_empty(), "{:?}", c.pushes);

    let h = on(&[DISC], json!({}));
    let (mut c, _) = client(&h);
    h.insert("tok0", DISC);
    h.deliver();
    filed_without_waiting(&mut c);
}

/// The engine is done with reading a disc that waits, whatever it waits for, so its drive shows a disc with its label.
/// The walk that a change of the settings starts is no new reading either.
#[test]
fn the_drive_of_a_waiting_disc_shows_a_disc_with_its_label() {
    let shown = |o: &Value| {
        let drives = o["drives"].as_array().unwrap();
        assert_eq!((drives.len(), &drives[0]["drive"]), (1, &json!("tok0")));
        assert_eq!((&drives[0]["state"], &drives[0]["label"]), (&json!("disc"), &json!(LABEL)));
    };
    let h = on(&[DISC], json!({"keep": null, "setup_done": false}));
    let (mut c, _) = client(&h);
    h.insert("tok0", DISC);
    h.deliver();
    let overview = c.until_overview(|o| o["discs_waiting"] == waiting(ANSWERS));
    shown(&overview);
    all_sent(&mut c);
    c.ok("settings_set", json!({"keep": todays_answers()}));
    c.until_overview(|o| {
        shown(o);
        o["discs_waiting"] == waiting(SET_UP)
    });
    let (_, snapshot) = client(&h);
    shown(&snapshot);
    assert_eq!(snapshot["discs_waiting"], waiting(SET_UP));
}

/// An installation from before the questions, updated while a job is held: the job has its own settings and goes on,
/// and the next disc waits.
#[test]
fn a_job_from_before_is_filed_and_the_next_disc_waits() {
    let h = on(&[DISC, "movie-direct-two-subs"], json!({}));
    let id = held(&h, DISC);
    common::file_with_both_subtitles(&h, &id);
    let own = h.job_dir(&id).join("settings.json");
    for path in [&h.data().join("settings.json"), &own] {
        fs::write(path, from_before(json_of(path)).to_string()).unwrap();
    }
    let of_the_job = fs::read(&own).unwrap();
    h.restart();
    h.insert("tok1", "disc-b");
    asked_first(&h, "tok1", 1);
    let (mut c, snapshot) = client(&h);
    assert_eq!(snapshot["keep_open"].as_array().unwrap().len(), 18);
    assert_eq!(snapshot["discs_waiting"], json!([{"drive": "tok1", "label": "DISC-B", "reason": ANSWERS}]));

    c.ok("review_action", json!({"job": id, "action": "approve"}));
    wait_filed(&h, &id);
    assert_eq!(fs::read(&own).unwrap(), of_the_job);
    assert_eq!(h.job_ids(), [id]);
}
