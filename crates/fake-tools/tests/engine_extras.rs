//! Whole film jobs on stand-ins whose disc has extras that are kept (the what-to-keep design, part 9.5): the extras are
//! ripped after the film, and nothing about an extra holds, delays or fails the film.

mod common;

use std::fs;
use std::path::Path;

use common::{
    answer_number, change_answer, extracted_keys, held_after_copy, hold_without_watchdogs, job_log,
    job_of, logged_state, put, rips, run_job, title, wait_filed, wait_taken, Client, ProbeHold,
};
use lazymkv_core::ipc::Notification;
use lazymkv_core::job::{Event, NotifyEvent, State};
use lazymkv_core::review::Note;
use lazymkv_engine::testkit::Harness;
use lazymkv_engine::SHARE_CHECK_MINUTES;
use lazymkv_platform::Reach;
use serde_json::{json, Value};

const DISC: &str = "movie-direct";
const FILM: &str = "t00-00800";
/// The extras of `movie-extras`, of 12, 3 and 5 minutes.
const EXTRAS: [&str; 3] = ["t01-00901", "t02-00902", "t03-00903"];
/// The recorded rips of a film that `rip_goes_as` gives to another title.
const READ_ERRORS: &str = "movie-direct-read-errors/rip-read-errors.txt";
const WRITE_ERROR: &str = "movie-direct-write-error/rip-write-error.txt";
const LICENCE: &str = "movie-direct-rip-licence/rip.txt";

/// The film of `movie-direct` with the three extras of `movie-extras`, with `extras` as the user's answer about them.
fn answering(extras: &str) -> Harness {
    let settings = json!({"keep": {"extras": extras}});
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct", "movie-extras"], settings)
}

fn keeping_extras() -> Harness {
    answering("keep")
}

/// Makes the rip of `key` go as the rip of the film that the scenario file `log` recorded, with no file and exit code
/// 1. The line that names the ripped title is this title's own.
fn rip_goes_as(h: &Harness, key: &str, log: &str) {
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
    let recorded = fs::read_to_string(scenarios.join(log)).unwrap();
    let added = |text: &str| text.lines().find(|line| line.starts_with("MSG:3307,")).unwrap().to_string();
    let name = format!("rip-bad-{key}.txt");
    change_answer(h, "makemkvcon64.json", &["mkv", "disc:0", key], |rip| {
        let good = fs::read_to_string(h.tools().join(rip["stdout"].as_str().unwrap())).unwrap();
        put(&h.tools().join(&name), recorded.replace(&added(&recorded), &added(&good)).as_bytes());
        *rip = json!({"args_contain": rip["args_contain"], "stdout": name, "exit_code": 1});
    });
}

/// Makes the next drive listing one without a drive, and every later one good again. The stand-in hands out the answers
/// for the same words one per run, so as many good ones as have run come before it.
fn no_drive_in_the_next_listing(tools: &Path) {
    let read = |name: &str| -> Value { serde_json::from_slice(&fs::read(tools.join(name)).unwrap()).unwrap() };
    let mut scenario = read("makemkvcon64.json");
    let answers = scenario["responses"].as_array_mut().unwrap();
    let good = answers[0].clone();
    assert_eq!(good["args_contain"], json!(["info", "disc:9999"]));
    let ran = read("makemkvcon64.calls.json")["0"].as_u64().unwrap();
    let bad = json!({"args_contain": good["args_contain"], "stdout": "no-drive.txt"});
    let before = (0..ran).map(|_| good.clone()).chain([bad]);
    answers.splice(0..0, before.collect::<Vec<_>>());
    put(&tools.join("no-drive.txt"), b"MSG:1005,0,1,\"MakeMKV started\",\"%1 started\",\"MakeMKV\"\n");
    put(&tools.join("makemkvcon64.json"), &serde_json::to_vec(&scenario).unwrap());
}

/// The title and the reason of each extra that the job's record says is left out, in title order. Each one has its note
/// and its line in job.log, and there is no other note about extras.
fn left_out(h: &Harness, id: &str) -> Vec<(String, String)> {
    let record = h.record(id);
    let found = record.titles.iter().filter_map(|title| Some((title.key.clone(), title.left_out.clone()?)));
    let found: Vec<(String, String)> = found.collect();
    let said: Vec<String> = found.iter().map(|(key, why)| format!("{key}: left out: {why}")).collect();
    let notes = record.notes.iter().filter(|noted| noted.note == Note::ExtraLeftOut);
    assert_eq!(notes.map(|noted| noted.detail.clone()).collect::<Vec<_>>(), said);
    let log = job_log(h, id);
    for line in &said {
        assert_eq!(log.lines().filter(|logged| logged.ends_with(line.as_str())).count(), 1, "{line}: {log}");
    }
    found
}

/// `left_out`'s answer when the extras `keys` were left out because of `why`.
fn because(keys: &[&str], why: &str) -> Vec<(String, String)> {
    keys.iter().map(|key| (key.to_string(), why.to_string())).collect()
}

/// The states the job went into, in order.
fn states(h: &Harness, id: &str) -> Vec<String> {
    h.transitions(id).iter().map(|line| line.new.as_str().to_string()).collect()
}

/// Checks that the job is filed with the film alone, and that its messages are those of a job without extras.
fn film_is_filed(h: &Harness, id: &str) {
    let record = h.record(id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    let filed: Vec<&str> =
        record.titles.iter().filter(|title| title.filed.is_some()).map(|title| title.key.as_str()).collect();
    assert_eq!(filed, [FILM]);
    assert!(h.library().join(common::FINAL).is_file());
    assert_eq!((record.titles_read, record.unread), (1, false));
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|sent: Notification| sent.event).collect();
    assert_eq!(sent, [NotifyEvent::DiscDone, NotifyEvent::Filed]);
}

/// Whether the rip of `key` is on staging.
fn has_rip(h: &Harness, id: &str, key: &str) -> bool {
    let folder = h.staging().join(id).join("rip").join(key);
    fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

/// The film is ripped first. After the last check of a rip no tool is given anything of an extra, no decision is
/// written for one, and its rip stays where it is.
#[test]
fn the_passes_and_decide_see_the_film_alone() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), []);
    let spawns = h.spawns();
    let names = |args: &[String], text: &str| args.iter().any(|arg| arg.contains(text));
    let checked = spawns.iter().rposition(|spawn| names(&spawn.args, "title_t03.mkv")).expect("the last rip's check");
    let after = &spawns[checked + 1..];
    let of_an_extra = |args: &[String]| EXTRAS.iter().any(|key| names(args, key));
    assert!(!after.iter().any(|spawn| of_an_extra(&spawn.args)), "{after:?}");
    for needle in ["-show_streams", "--gui-mode"] {
        assert!(after.iter().any(|spawn| names(&spawn.args, needle)), "no {needle} for the film: {after:?}");
        let of_extras = spawns.iter().filter(|spawn| names(&spawn.args, needle) && of_an_extra(&spawn.args));
        assert_eq!(of_extras.count(), 0, "{needle}");
    }
    assert!(h.job_dir(&id).join(FILM).join("decide.json").is_file());
    let record = h.record(&id);
    for key in EXTRAS {
        assert!(!h.job_dir(&id).join(key).join("decide.json").exists(), "{key}");
        assert!(title(&record, key).verified && has_rip(&h, &id, key), "{key}");
    }
}

/// One try and no eject before its time. The film's count of read titles and the disc's end are as without extras.
#[test]
fn an_extra_that_cannot_be_read_is_left_out_and_the_film_is_filed() {
    let h = keeping_extras();
    rip_goes_as(&h, EXTRAS[2], READ_ERRORS);
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
    assert_eq!(h.ejector().calls(), ["tok0"]);
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[2]], "it could not be read"));
    assert!(job_log(&h, &id).contains("t03-00903: left out: it could not be read"));
    assert_eq!(title(&h.record(&id), EXTRAS[2]).read_failures, 0);
    assert!(!has_rip(&h, &id, EXTRAS[2]));
}

#[test]
fn a_drive_fault_or_a_second_failed_check_leaves_out_that_extra() {
    // The listing after title 1's rip, which is title 2's, has no drive line.
    let h = keeping_extras();
    let tools = h.tools().to_path_buf();
    h.on_spawn(&["mkv", "disc:0", EXTRAS[0]], move || no_drive_in_the_next_listing(&tools));
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[1]], "reading it failed"));

    // Title 2's file is four times as long as the title.
    let h = keeping_extras();
    change_answer(&h, "mkvmerge.json", &["-J", "title_t02.mkv"], |ident| ident["stdout"] = json!("ident-01.json"));
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[1], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[1]], "its file failed the check twice"));
    let record = h.record(&id);
    assert_eq!(title(&record, EXTRAS[1]).verify_failures, 2);
    assert!(record.titles.iter().all(|title| title.rip_reviews.is_empty()), "{:?}", record.titles);
    // Its file is gone, and the rips of the others stay.
    assert_eq!(EXTRAS.map(|key| has_rip(&h, &id, key)), [true, false, true]);

    // The header of title 2's file cannot be read. job.log says so once.
    let h = keeping_extras();
    change_answer(&h, "mkvmerge.json", &["-J", "title_t02.mkv"], |ident| ident["exit_code"] = json!(2));
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[1]], "reading it failed"));
    let log = job_log(&h, &id);
    let of_it: Vec<&str> = log.lines().filter(|line| line.contains("t02-00902: ")).collect();
    let [header, out] = of_it.as_slice() else { panic!("{of_it:?}") };
    assert!(header.contains("t02-00902: the rip's header read failed: "), "{header}");
    assert!(out.ends_with("t02-00902: left out: reading it failed"), "{out}");
}

/// An extra's first file, which failed its check, is deleted before the room for its second rip is asked for, so it
/// does not count against it.
#[test]
fn an_extra_s_failed_file_does_not_count_against_its_second_rip() {
    let h = keeping_extras();
    change_answer(&h, "mkvmerge.json", &["-J", "title_t01.mkv"], |ident| ident["stdout"] = json!("ident-02.json"));
    let check = ProbeHold::on(&h, &["-J", "title_t01.mkv"]);
    h.stop_at_event(|event| *event == Event::TitleVerified { last: true });
    h.insert("tok0", DISC);
    h.deliver();
    assert!(check.wait_reached(), "the first extra was never checked");
    let id = job_of(&h, DISC);
    assert!(has_rip(&h, &id, EXTRAS[0]));
    h.shares().set_free(h.staging().to_str().unwrap(), 0);
    check.release();
    h.stopped_at_event("the last TitleVerified");
    assert_eq!(left_out(&h, &id), because(&EXTRAS, "there was no room for it"));
    assert_eq!(rips(&h), [FILM, EXTRAS[0]]);
    // The engine stopped before Probe, which deletes the folders of the extras that are left out.
    assert!(!has_rip(&h, &id, EXTRAS[0]));
}

#[test]
fn a_licence_failure_on_an_extra_leaves_out_the_rest() {
    let h = keeping_extras();
    rip_goes_as(&h, EXTRAS[1], LICENCE);
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1]]);
    let spawns = h.spawns();
    let makemkv = |program: &Path| program.to_string_lossy().contains("makemkvcon64");
    let last = spawns.iter().rfind(|spawn| makemkv(&spawn.program)).expect("a run of MakeMKV");
    assert!(last.args.last().unwrap().ends_with(EXTRAS[1]), "{last:?}");
    assert!(!states(&h, &id).contains(&"AwaitingMakeMkv".to_string()));
    let why = "MakeMKV needs a new key or a new version";
    assert_eq!(left_out(&h, &id), because(&EXTRAS[1..], why));
}

/// The library is on the staging root's volume, so an extra needs room beside the film's new file. With 6000 bytes free
/// there is none for title 1's 2151 beside the film's 4301, and there is for the 538 and 1076 of the others.
#[test]
fn an_extra_without_room_is_left_out_and_a_smaller_one_is_ripped() {
    let h = keeping_extras();
    let root = |path: &Path| path.to_str().unwrap().to_string();
    h.shares().same_volume(&root(h.staging()), &root(h.library()));
    let film = ProbeHold::on(&h, &["mkv", "disc:0", FILM]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(film.wait_reached(), "the film's rip never started");
    h.shares().set_free(&root(h.staging()), 6000);
    h.shares().set_free(&root(h.library()), 6000);
    film.release();
    let id = job_of(&h, DISC);
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
    assert!(!states(&h, &id).contains(&"AwaitingSpace".to_string()));
    assert_eq!(rips(&h), [FILM, EXTRAS[1], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[0]], "there was no room for it"));
}

/// The one thing about an extra that a job waits for.
#[test]
fn a_share_lost_on_an_extra_waits_as_today() {
    let h = keeping_extras();
    let good = fs::read(h.tools().join("makemkvcon64.json")).unwrap();
    rip_goes_as(&h, EXTRAS[0], WRITE_ERROR);
    let staging = h.staging().to_str().unwrap().to_string();
    let rip = ProbeHold::on(&h, &["mkv", "disc:0", EXTRAS[0]]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(rip.wait_reached(), "the first extra's rip never started");
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    rip.release();
    let id = job_of(&h, DISC);
    h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert_eq!(left_out(&h, &id), []);
    put(&h.tools().join("makemkvcon64.json"), &good);
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), []);

    // Lost before the extra's rip starts, when its room is asked for.
    let h = keeping_extras();
    let staging = h.staging().to_str().unwrap().to_string();
    let check = ProbeHold::on(&h, &["-J", "title_t00.mkv"]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(check.wait_reached(), "the film was never checked");
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    check.release();
    let id = job_of(&h, DISC);
    h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert_eq!((rips(&h), left_out(&h, &id)), (vec![FILM.to_string()], vec![]));
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), []);
}

/// Review Focus 4: the disc is out while only extras are left, so the film goes on and the job waits for no disc.
#[test]
fn a_disc_taken_out_among_the_extras_lets_the_film_go_on() {
    let why = "the disc was taken out";
    // During the rip of title 1.
    let h = keeping_extras();
    hold_without_watchdogs(&h);
    let needles = ["mkv", "disc:0", EXTRAS[0]];
    change_answer(&h, "makemkvcon64.json", &needles, |rip| rip["hang_after_line"] = json!(3));
    h.insert("tok0", DISC);
    wait_taken(&h, &answer_number(&h, &needles));
    let id = job_of(&h, DISC);
    // What the rip has written so far.
    put(&h.staging().join(&id).join("rip").join(EXTRAS[0]).join("title_t01.mkv"), b"half");
    h.remove("tok0");
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0]]);
    assert_eq!(left_out(&h, &id), because(&EXTRAS, why));
    // Nothing that the stopped rip had posted is in the record, and its file is gone.
    assert_eq!(title(&h.record(&id), EXTRAS[0]).rip_started_ms, None);
    assert!(!has_rip(&h, &id, EXTRAS[0]));
    assert_eq!(h.ejector().calls(), Vec::<String>::new());

    // While the engine is stopped after the film's rip.
    let h = keeping_extras();
    h.insert("tok0", DISC);
    h.run_until_event("the film's TitleVerified", |event| *event == Event::TitleVerified { last: false });
    let id = job_of(&h, DISC);
    h.remove("tok0");
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM]);
    assert_eq!(left_out(&h, &id), because(&EXTRAS, why));
    assert_eq!(h.ejector().calls(), Vec::<String>::new());

    // While the engine is stopped before the eject, with an extra left out.
    let h = keeping_extras();
    rip_goes_as(&h, EXTRAS[2], READ_ERRORS);
    h.insert("tok0", DISC);
    h.run_until_event("the last TitleVerified", |event| *event == Event::TitleVerified { last: true });
    let id = job_of(&h, DISC);
    h.remove("tok0");
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[2]], "it could not be read"));
    assert_eq!(h.ejector().calls(), Vec::<String>::new());
}

/// What a job is after something went wrong with its film: its state, its message, its notes, its film's record, the
/// rips, the ejects and the messages that were sent.
fn end_of(h: &Harness, id: &str) -> Value {
    let record = h.record(id);
    let sent: Vec<Notification> = h.notifications();
    let end = json!({
        "state": record.state, "message": record.message, "notes": record.notes, "film": title(&record, FILM),
        "read": [json!(record.titles_read), json!(record.unread)], "rips": rips(h), "ejects": h.ejector().calls(),
        "sent": sent.iter().map(|sent| json!([sent.event, sent.message])).collect::<Vec<_>>(),
    });
    // Without the harness's own folder and the time of the rip.
    let mut end: Value = serde_json::from_str(&common::masked(h, &end.to_string())).unwrap();
    end["film"].as_object_mut().unwrap().remove("rip_started_ms");
    end
}

/// Read errors, the disc taken out and no room, each on the film: with the extras kept the job ends as with the extras
/// left out.
#[test]
fn what_fails_on_the_film_acts_as_before() {
    let read_errors = |h: &Harness| {
        rip_goes_as(h, FILM, READ_ERRORS);
        run_job(h, "tok0", DISC)
    };
    let taken_out = |h: &Harness| {
        hold_without_watchdogs(h);
        let needles = ["mkv", "disc:0", FILM];
        change_answer(h, "makemkvcon64.json", &needles, |rip| rip["hang_after_line"] = json!(3));
        h.insert("tok0", DISC);
        wait_taken(h, &answer_number(h, &needles));
        h.remove("tok0");
        let id = job_of(h, DISC);
        h.wait("the job waits for its disc", |h| {
            h.transitions(&id).last().is_some_and(|line| line.event == Some(Event::MediaRemoved))
        });
        h.settle();
        id
    };
    let no_room = |h: &Harness| {
        h.shares().set_free(h.staging().to_str().unwrap(), 100);
        h.insert("tok0", DISC);
        let id = job_of(h, DISC);
        h.wait("the job waits for room", |h| logged_state(h, &id) == "AwaitingSpace");
        h.settle();
        id
    };
    let troubles: [(&str, &dyn Fn(&Harness) -> String); 3] =
        [("Failed", &read_errors), ("Ripping", &taken_out), ("AwaitingSpace", &no_room)];
    for (state, trouble) in troubles {
        let [kept, before] = ["keep", "leave_out"].map(|extras| {
            let h = answering(extras);
            let id = trouble(&h);
            assert_eq!(h.state_of(&id), state, "{extras}");
            end_of(&h, &id)
        });
        assert_eq!(kept, before);
    }
}

/// Approves the film of a job held after its copy, with the extras left out of the saved answers. The approval still
/// saves every title it does not name as not wanted (what-to-keep plan 6, T7 changes that), so the engine is stopped
/// once it is persisted, those answers are taken out of `review.json`, and the engine starts again.
fn approve_the_film_alone(h: &Harness, id: &str) {
    let mut c = Client::open(h);
    c.snapshot();
    h.stop_at_event(|event| matches!(event, Event::ReviewApproved { .. }));
    let overrides = json!({"titles": [{"title": 0, "role": "feature"}]});
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    h.stopped_at_event("ReviewApproved");
    drop(c);
    let path = h.job_dir(id).join("review.json");
    let mut saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let titles = saved["overrides"]["titles"].as_array_mut().unwrap();
    assert_eq!(titles.len(), 4, "{titles:?}");
    titles.retain(|title| title["role"] != "ignored");
    put(&path, &serde_json::to_vec(&saved).unwrap());
    h.restart();
}

/// The scan of the copy lists the film and titles 1 and 3. The film and those two are extracted. No database knows the
/// disc, so the film is chosen at 0.85, and with 0.86 asked for the whole disc is copied.
#[test]
fn an_extra_missing_from_the_copy_is_left_out() {
    let settings = json!({"direct_candidates_max": 0, "auto_threshold": 0.86, "keep": {"extras": "keep"}});
    let scenarios = ["movie-direct", "movie-extras", "movie-extras-copy"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    let id = held_after_copy(&h, DISC);
    approve_the_film_alone(&h, &id);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(extracted_keys(&h), [FILM, EXTRAS[0], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[1]], "reading it failed"));
    let record = h.record(&id);
    assert!(title(&record, FILM).filed.is_some());
    assert!([EXTRAS[0], EXTRAS[2]].iter().all(|key| title(&record, key).verified), "{:?}", record.titles);
}
