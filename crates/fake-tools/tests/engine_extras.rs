//! Whole film jobs on stand-ins whose disc has extras that are kept (the what-to-keep design, part 9.5): the extras are
//! ripped after the film and filed after it, beside it, and nothing about an extra holds, delays or fails the film.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::sync::Mutex;

use common::{
    answer_number, change_answer, collision_item, episodes, extracted_keys, files_under, held, held_after_copy,
    hold_without_watchdogs, job_log, job_of, logged_state, lose_at_spawn, put, refiling_end, remuxes_of, rips, run_job,
    title, wait_filed, wait_taken, Client, ProbeHold, FINAL, WAIT,
};
use lazymkv_clients::{dischash_url, record_url, HttpTransport};
use lazymkv_core::ipc::{Notification, CANCELLED};
use lazymkv_core::job::{Event, FailureClass, NotifyEvent, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::record::{FiledFile, TitleRecord};
use lazymkv_core::review::Note;
use lazymkv_core::review_doc::{answers_of, ReviewDoc};
use lazymkv_engine::testkit::{ci_factor, Harness};
use lazymkv_engine::SHARE_CHECK_MINUTES;
use lazymkv_platform::Reach;
use serde_json::{json, Value};

const DISC: &str = "movie-direct";
const FILM: &str = "t00-00800";
/// The extras of `movie-extras`, of 12, 3 and 5 minutes.
const EXTRAS: [&str; 3] = ["t01-00901", "t02-00902", "t03-00903"];
/// The folder that the namer gives the film.
const FOLDER: &str = "Synthetic Movie (2001) {tmdb-900001}";
/// Where the extras are filed in the film's folder, in the order of `EXTRAS`. No database names the third one.
const MAKING: &str = "Featurettes/Making the Movie.mkv";
const TEASER: &str = "Trailers/Teaser.mkv";
const UNNAMED: &str = "Other/Extra 01 (5 min).mkv";
/// The bytes of a file that lazymkv did not make.
const THEIRS: &[u8] = b"a trailer of their own";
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

/// Checks that the job is filed with the film and each extra that has a rip, and that its messages are those of a job
/// without extras.
fn film_is_filed(h: &Harness, id: &str) {
    let record = h.record(id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    let keys = |kept: &dyn Fn(&&TitleRecord) -> bool| -> Vec<String> {
        record.titles.iter().filter(kept).map(|title| title.key.clone()).collect()
    };
    assert_eq!(keys(&|title| title.filed.is_some()), keys(&|title| title.left_out.is_none()));
    assert!(title(&record, FILM).filed.is_some());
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

/// The film is ripped first. From the last check of a rip until the film is filed no tool is given anything of an
/// extra. No decision is written for one, and its rip stays where it is.
#[test]
fn the_passes_and_decide_see_the_film_alone() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), []);
    let spawns = h.spawns();
    let names = |args: &[String], text: &str| args.iter().any(|arg| arg.contains(text));
    let is_check = |args: &[String]| names(args, "-J") && names(args, "title_t03.mkv");
    let checked = spawns.iter().rposition(|spawn| is_check(&spawn.args)).expect("the last rip's check");
    let after = &spawns[checked + 1..];
    let of_an_extra = |args: &[String]| EXTRAS.iter().any(|key| names(args, key));
    let (of_the_film, of_extras) =
        after.split_at(after.iter().position(|spawn| of_an_extra(&spawn.args)).expect("a run on an extra"));
    for needle in ["-show_streams", "--gui-mode", ".partial"] {
        assert!(of_the_film.iter().any(|spawn| names(&spawn.args, needle)), "no {needle}: {of_the_film:?}");
    }
    // Each extra is remuxed and its new file is checked, and nothing else runs.
    let runs: Vec<&str> =
        of_extras.iter().map(|spawn| if names(&spawn.args, "--gui-mode") { "remux" } else { "check" }).collect();
    assert_eq!(runs, ["remux", "check"].repeat(3), "{of_extras:?}");
    assert!(of_extras.iter().all(|spawn| of_an_extra(&spawn.args)), "{of_extras:?}");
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
    // No database names one, so each has its number on the disc, whatever became of the others.
    assert_eq!(in_library(&h), beside(FOLDER, &["Other/Extra 01 (12 min).mkv", "Other/Extra 03 (5 min).mkv"]));
}

// ---- Filing (what-to-keep plan 6, T6) ----

/// Every file of the Movies folder, partial files too, its parts joined with '/'.
fn in_library(h: &Harness) -> BTreeSet<String> {
    files_under(h.library())
}

/// The film in the Movies folder's `folder`, named as the folder is, and `extras` below that folder.
fn beside(folder: &str, extras: &[&str]) -> BTreeSet<String> {
    let film = format!("{folder}/{folder} - 1080p.mkv");
    extras.iter().map(|extra| format!("{folder}/{extra}")).chain([film]).collect()
}

/// The details of the job's notes about extras that were left out.
fn notes(h: &Harness, id: &str) -> Vec<String> {
    let notes = h.record(id).notes.into_iter().filter(|noted| noted.note == Note::ExtraLeftOut);
    notes.map(|noted| noted.detail).collect()
}

/// Checks that each extra is recorded where the Movies folder has it: `at` below `folder`, or nowhere.
fn recorded(h: &Harness, id: &str, folder: &str, at: [Option<&str>; 3]) {
    let record = h.record(id);
    for (key, at) in EXTRAS.iter().zip(at) {
        let title = title(&record, key);
        assert_eq!(title.filed, title.in_library, "{key}");
        // Compared as paths: the engine's has '\\' on Windows.
        let filed = title.in_library.as_ref().map(|filed| PathBuf::from(&filed.path));
        assert_eq!(filed, at.map(|at| h.library().join(folder).join(at)), "{key}");
        if let Some(filed) = &title.in_library {
            assert_eq!(fs::metadata(&filed.path).unwrap().len(), filed.size, "{key}");
            assert!(filed.mtime_unix > 0, "{key}");
        }
    }
}

/// How many remuxes of each title were started, the film first.
fn remuxes(h: &Harness) -> [usize; 4] {
    [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]].map(|key| remuxes_of(h, key))
}

/// What the message `filed` said.
fn filed_words(h: &Harness) -> String {
    let sent = h.notifications().into_iter().filter(|sent| sent.event == NotifyEvent::Filed);
    sent.last().expect("a message that the job is filed").message
}

/// Makes the first remux of `key` go as `change` says, and every later one well again.
fn first_remux(h: &Harness, key: &str, change: impl FnOnce(&mut Value)) {
    let path = h.tools().join("mkvmerge.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let answers = scenario["responses"].as_array_mut().unwrap();
    let needles = json!(["--gui-mode", "-o", key]);
    let at = answers.iter().position(|answer| answer["args_contain"] == needles).expect("the remux's answer");
    let mut first = answers[at].clone();
    change(&mut first);
    answers.insert(at, first);
    put(&path, &serde_json::to_vec(&scenario).unwrap());
}

/// Makes the first remux of `key` write its file and then hang until it is killed.
fn hang_the_first_remux(h: &Harness, key: &str) {
    first_remux(h, key, |remux| {
        remux["creates_first"] = remux["creates"].take();
        remux.as_object_mut().unwrap().remove("creates");
        remux["hang_after_line"] = json!(0);
    });
}

/// Gives `mkvmerge -J` of a file whose path has `file` in it the header `ident`.
fn header_of(h: &Harness, file: &str, ident: &str) {
    let path = h.tools().join("mkvmerge.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let answer = json!({"args_contain": ["-J", file], "stdout": ident});
    scenario["responses"].as_array_mut().unwrap().push(answer);
    put(&path, &serde_json::to_vec(&scenario).unwrap());
}

/// The partial file of the job's title `key`.
fn partial_of(h: &Harness, id: &str, key: &str) -> PathBuf {
    h.library().join(".lazymkv-partial").join(format!("{id}-{key}.mkv.partial"))
}

/// A job of the disc whose second extra is being remuxed and hangs: the job's ID.
fn hanging_at_the_second_extra(h: &Harness) -> String {
    hold_without_watchdogs(h);
    hang_the_first_remux(h, EXTRAS[1]);
    h.insert("tok0", DISC);
    let id = job_of(h, DISC);
    h.wait("the second extra's partial file", |h| partial_of(h, &id, EXTRAS[1]).is_file());
    id
}

/// What the job folder's `filing.json` says of each title.
fn filing(h: &Harness, id: &str) -> Value {
    serde_json::from_slice(&fs::read(h.job_dir(id).join("filing.json")).unwrap()).unwrap()
}

/// Writes an entry of `filing.json` that says the extra `key` is about to be placed at `path`, where `bytes` stand.
fn about_to_be_placed(h: &Harness, id: &str, key: &str, path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
    let entry = FiledFile { path: path.display().to_string(), size: bytes.len() as u64, mtime_unix: 0 };
    put(&h.job_dir(id).join("filing.json"), &serde_json::to_vec(&json!({ key: entry })).unwrap());
}

fn review(h: &Harness, id: &str, action: &str, overrides: Value) {
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": action, "overrides": overrides}));
}

#[test]
fn extras_are_filed_beside_the_film() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
    let film = title(&h.record(&id), FILM).filed.clone().unwrap().path;
    assert_eq!(filed_words(&h), format!("Synthetic Movie: it is in the library, with 3 extras. The file is {film}"));
    let kept: Vec<String> = filing(&h, &id).as_object().unwrap().keys().cloned().collect();
    assert_eq!(kept, [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
    // The new files have no track names, and the first sound track plays.
    let remux = h.spawns().into_iter().rfind(|spawn| spawn.args.iter().any(|arg| arg == "--gui-mode")).unwrap().args;
    assert!(remux.iter().any(|arg| arg == "1:eng"), "{remux:?}");
    let names = remux.iter().zip(&remux[1..]).filter(|(arg, _)| *arg == "--track-name").map(|(_, name)| name);
    assert!(names.clone().all(|name| name.ends_with(':')), "{:?}", names.collect::<Vec<_>>());

    let h = answering("leave_out");
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(in_library(&h), beside(FOLDER, &[]));
    let film = title(&h.record(&id), FILM).filed.clone().unwrap().path;
    assert_eq!(filed_words(&h), format!("Synthetic Movie: it is in the library. The file is {film}"));
    assert!(!h.job_dir(&id).join("filing.json").exists());
    assert!(!job_log(&h, &id).contains("extra"), "{}", job_log(&h, &id));
}

#[test]
fn an_extra_that_fails_to_remux_leaves_the_film_filed() {
    let troubles: [(&str, &dyn Fn(&Harness)); 2] = [
        ("mkvmerge", &|h| {
            change_answer(h, "mkvmerge.json", &["--gui-mode", "-o", EXTRAS[1]], |remux| remux["exit_code"] = json!(2))
        }),
        // The new file is four times as long as the title.
        ("duration: expected 180 s, file 720.0 s", &|h| {
            let needles = ["-J", "t02-00902.mkv.partial"];
            change_answer(h, "mkvmerge.json", &needles, |ident| ident["stdout"] = json!("partial-ident-01.json"));
        }),
    ];
    for (why, trouble) in troubles {
        let h = keeping_extras();
        trouble(&h);
        let id = run_job(&h, "tok0", DISC);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, UNNAMED]));
        assert!(!h.library().join(FOLDER).join("Trailers").exists());
        recorded(&h, &id, FOLDER, [Some(MAKING), None, Some(UNNAMED)]);
        let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
        assert!(note.starts_with("t02-00902: left out: ") && note.contains(why), "{note}");
        let log = job_log(&h, &id);
        assert_eq!(log.lines().filter(|line| line.ends_with(note.as_str())).count(), 1, "{log}");
        // It has its rip, so filing the job again tries it again.
        assert_eq!(title(&h.record(&id), EXTRAS[1]).left_out, None);
        assert!(has_rip(&h, &id, EXTRAS[1]));
        assert!(filed_words(&h).contains("it is in the library, with 2 extras."), "{}", filed_words(&h));
    }
}

/// The rip of title 2 has 400 bytes, so its new file needs 420, where 100 are free. The others need 17 each.
#[test]
fn an_extra_without_room_in_the_library_is_left_out() {
    let h = keeping_extras();
    put(&h.tools().join("larger.mkv"), &[7; 400]);
    change_answer(&h, "makemkvcon64.json", &["mkv", "disc:0", EXTRAS[1]], |rip| {
        rip["creates"][0]["copy_from"] = json!("larger.mkv");
    });
    let film = ProbeHold::on(&h, &["--gui-mode", "-o", FILM]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(film.wait_reached(), "the film's remux never started");
    h.shares().set_free(h.library().to_str().unwrap(), 100);
    film.release();
    let id = job_of(&h, DISC);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, UNNAMED]));
    assert_eq!(notes(&h, &id), ["t02-00902: left out: there was no room for it"]);
    assert_eq!(remuxes(&h), [1, 1, 0, 1]);
    assert!(!states(&h, &id).contains(&"AwaitingSpace".to_string()));
}

/// KP6-R8: the folder is where the user has put it, and no second one is made.
#[test]
fn extras_make_no_second_folder_for_a_film_that_was_moved() {
    let h = keeping_extras();
    let (old, new) = (h.library().join(FOLDER), h.library().join("Watched already"));
    h.on_spawn(&["--gui-mode", "-o", EXTRAS[0]], move || fs::rename(&old, &new).unwrap());
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), [format!("Watched already/{FOLDER} - 1080p.mkv")].into());
    assert!(!h.library().join(FOLDER).exists());
    let notes = notes(&h, &id);
    assert_eq!(notes.len(), 3, "{notes:?}");
    for (note, key) in notes.iter().zip(EXTRAS) {
        assert!(note.starts_with(&format!("{key}: left out: ")) && note.contains(FOLDER), "{note}");
    }
}

/// Review Focus 2: a file that is not this extra keeps its name and its bytes, also one that mkvmerge cannot read.
#[test]
fn an_extra_never_replaces_a_file_it_finds() {
    let longer = |ident: &mut Value| ident["stdout"] = json!("partial-ident-01.json");
    let unreadable = |ident: &mut Value| ident["exit_code"] = json!(2);
    let finds: [&dyn Fn(&mut Value); 2] = [&longer, &unreadable];
    for find in finds {
        let h = keeping_extras();
        change_answer(&h, "mkvmerge.json", &["-J", "Teaser.mkv"], find);
        let theirs = h.library().join(FOLDER).join(TEASER);
        fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        fs::write(&theirs, THEIRS).unwrap();
        let id = run_job(&h, "tok0", DISC);
        film_is_filed(&h, &id);
        let second = "Trailers/Teaser (2).mkv";
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, second, UNNAMED]));
        assert_eq!(fs::read(&theirs).unwrap(), THEIRS);
        recorded(&h, &id, FOLDER, [Some(MAKING), Some(second), Some(UNNAMED)]);
        assert_eq!(notes(&h, &id), Vec::<String>::new());
        assert!(h.job_dir(&id).join(EXTRAS[1]).join("found-mkvmerge.json").is_file());
    }
}

#[test]
fn a_name_taken_while_filing_gives_the_next_one() {
    for times in [1, 3] {
        let h = keeping_extras();
        // Another length than the teaser's, so what stands there is not this extra.
        let other = |ident: &mut Value| ident["stdout"] = json!("partial-ident-01.json");
        change_answer(&h, "mkvmerge.json", &["-J", "Teaser.mkv"], other);
        let put_there = AtomicUsize::new(0);
        h.file_rename_with(move |_, to| {
            if to.to_string_lossy().contains("Teaser") && put_there.fetch_add(1, Ordering::SeqCst) < times {
                fs::write(to, THEIRS).unwrap();
            }
            None
        });
        let id = run_job(&h, "tok0", DISC);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
        assert_eq!(remuxes(&h), [1, 1, 1, 1]);
        let [second, third] = ["Trailers/Teaser (2).mkv", "Trailers/Teaser (3).mkv"];
        if times == 1 {
            assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, second, UNNAMED]));
            recorded(&h, &id, FOLDER, [Some(MAKING), Some(second), Some(UNNAMED)]);
            assert_eq!(notes(&h, &id), Vec::<String>::new());
        } else {
            assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, second, third, UNNAMED]));
            recorded(&h, &id, FOLDER, [Some(MAKING), None, Some(UNNAMED)]);
            assert_eq!(notes(&h, &id), ["t02-00902: left out: every name for it was taken"]);
            assert_eq!(fs::read(h.library().join(FOLDER).join(third)).unwrap(), THEIRS);
        }
        assert_eq!(fs::read(h.library().join(FOLDER).join(TEASER)).unwrap(), THEIRS);
    }
}

/// TheDiscDB's record of the disc, with `name` and `kind` for title 1.
fn first_extra_called(h: &Harness, name: &str, kind: &str) {
    let url = dischash_url(&h.fingerprint(DISC));
    let answer = fs::read(h.tools().join("thediscdb-extras.json")).unwrap();
    let mut record: Value = serde_json::from_slice(&answer).unwrap();
    let item = &mut record["titles"][1]["item"];
    assert_eq!(item["title"], "Making the Movie");
    *item = json!({"title": name, "type": kind});
    h.http().answer(&url, 200, record.to_string().as_bytes());
    // The scenario's own answer is served first.
    h.http().get(&url, &[]).expect("the scenario answers its disc");
}

/// Two names that differ in the case of their letters are one name on a Windows share.
#[test]
fn two_extras_never_share_a_path() {
    let h = keeping_extras();
    first_extra_called(&h, "TEASER", "Trailer");
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    let [first, second] = ["Trailers/TEASER.mkv", "Trailers/Teaser (2).mkv"];
    assert_eq!(in_library(&h), beside(FOLDER, &[first, second, UNNAMED]));
    recorded(&h, &id, FOLDER, [Some(first), Some(second), Some(UNNAMED)]);

    // A name of which nothing is left counts among those without one.
    let h = keeping_extras();
    first_extra_called(&h, "???", "Extra");
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    let [first, third] = ["Other/Extra 01 (12 min).mkv", "Other/Extra 02 (5 min).mkv"];
    assert_eq!(in_library(&h), beside(FOLDER, &[first, TEASER, third]));
}

#[test]
fn a_second_rip_files_no_extra_twice() {
    let h = keeping_extras();
    let first = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &first);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    let second = first.replace("-1", "-2");
    h.wait("the second job is held", |h| h.job_ids().contains(&second) && logged_state(h, &second) == "NeedsReview");
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": second}))).unwrap();
    let answers = answers_of(&doc, &[(collision_item(&doc).id, "keep_both".to_string())]).unwrap();
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    c.ok("review_action", json!({"job": second, "action": "approve", "overrides": overrides}));
    wait_filed(&h, &second);
    h.settle();
    let copy = format!("{FOLDER} - 1080p 2.mkv");
    assert_eq!(in_library(&h), beside(FOLDER, &[&copy, MAKING, TEASER, UNNAMED]));
    recorded(&h, &second, FOLDER, [None, None, None]);
    recorded(&h, &first, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    let at = |key: &str| title(&h.record(&first), key).in_library.clone().unwrap().path;
    let there = |key: &str| format!("{key}: left out: {} is already there and is the same", at(key));
    assert_eq!(notes(&h, &second), EXTRAS.map(there));
    assert_eq!(remuxes(&h), [2, 1, 1, 1]);
}

/// The film's file under the name that the user has given it meanwhile, and the three extras.
fn renamed_and_all_extras() -> BTreeSet<String> {
    let extras = [MAKING, TEASER, UNNAMED].map(|extra| format!("{FOLDER}/{extra}"));
    extras.into_iter().chain([format!("{FOLDER}/The film.mkv")]).collect()
}

/// Checks a job that went on among its extras after the user had renamed the film's file.
fn went_on_after_the_rename(h: &Harness, id: &str) {
    assert_eq!(in_library(h), renamed_and_all_extras());
    recorded(h, id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    let film = title(&h.record(id), FILM).clone();
    assert_eq!(film.filed, film.in_library);
    assert_eq!(film.filed.map(|filed| PathBuf::from(filed.path)), Some(h.library().join(FINAL)));
    assert_eq!(remuxes(h), [1, 1, 2, 1]);
    assert_eq!(notes(h, id), Vec::<String>::new());
    let log = job_log(h, id);
    assert!(!log.contains("it was stopped"), "{log}");
}

/// Review Focus 3, KP6-R14: what the filing has put into the library stays filed, though the record of the job does
/// not know it when the engine stops.
#[test]
fn a_stop_among_the_extras_files_nothing_twice() {
    let h = keeping_extras();
    let id = hanging_at_the_second_extra(&h);
    fs::rename(h.library().join(FINAL), h.library().join(FOLDER).join("The film.mkv")).unwrap();
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    went_on_after_the_rename(&h, &id);
}

#[test]
fn a_share_lost_among_the_extras_goes_on_later() {
    let h = keeping_extras();
    first_remux(&h, EXTRAS[1], |remux| remux["exit_code"] = json!(2));
    let library = h.library().to_str().unwrap().to_string();
    let lost = lose_at_spawn(&h, &["--gui-mode", "-o", EXTRAS[1]]);
    h.insert("tok0", DISC);
    h.deliver();
    lost.lose(&h, &library);
    let id = job_of(&h, DISC);
    h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    let message = h.record(&id).message.unwrap_or_default();
    assert!(message.starts_with("t02-00902: ") && message.contains(&library), "{message}");
    fs::rename(h.library().join(FINAL), h.library().join(FOLDER).join("The film.mkv")).unwrap();
    h.shares().set_reach(&library, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_filed(&h, &id);
    h.settle();
    went_on_after_the_rename(&h, &id);
}

/// The engine stopped between the placing of title 1 and the note of it in `filing.json`.
#[test]
fn a_stop_after_the_placing_files_no_extra_twice() {
    let h = keeping_extras();
    h.insert("tok0", DISC);
    h.run_until("Verified");
    let id = job_of(&h, DISC);
    let placed = h.library().join(FOLDER).join(MAKING);
    about_to_be_placed(&h, &id, EXTRAS[0], &placed, b"placed before the stop");
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    assert_eq!(fs::read(&placed).unwrap(), b"placed before the stop");
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    assert_eq!(remuxes(&h), [1, 0, 1, 1]);
}

/// The same with both names of the file still there: off Windows a rename is a hard link and then a remove.
#[cfg(not(windows))]
#[test]
fn a_stop_in_the_middle_of_the_placing_files_no_extra_twice() {
    let h = keeping_extras();
    h.insert("tok0", DISC);
    h.run_until("Verified");
    let id = job_of(&h, DISC);
    let placed = h.library().join(FOLDER).join(MAKING);
    about_to_be_placed(&h, &id, EXTRAS[0], &placed, b"placed before the stop");
    fs::hard_link(&placed, partial_of(&h, &id, EXTRAS[0])).unwrap();
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    assert_eq!(fs::read(&placed).unwrap(), b"placed before the stop");
    assert_eq!(remuxes(&h), [1, 0, 1, 1]);
}

/// A program that is gone once the film is filed holds the job for no extra.
#[test]
fn without_mkvmerge_the_extras_are_left_out() {
    let h = keeping_extras();
    let mkvmerge = h.tools().join(format!("mkvmerge{}", std::env::consts::EXE_SUFFIX));
    h.file_rename_with(move |_, _| {
        fs::rename(&mkvmerge, mkvmerge.with_extension("gone")).unwrap();
        None
    });
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[]));
    assert_eq!(notes(&h, &id), EXTRAS.map(|key| format!("{key}: left out: mkvmerge was not found")));
}

/// KP6-R7: once the film is filed, a cancel leaves out the extras that are left.
#[test]
fn a_cancel_among_the_extras_ends_filed() {
    let h = keeping_extras();
    let id = hanging_at_the_second_extra(&h);
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("cancel", json!({"job": id})), Value::Null);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(h.record(&id).message, None);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING]));
    recorded(&h, &id, FOLDER, [Some(MAKING), None, None]);
    let stopped = [EXTRAS[1], EXTRAS[2]].map(|key| format!("{key}: left out: it was stopped"));
    assert_eq!(notes(&h, &id), stopped);
    let log = job_log(&h, &id);
    for line in &stopped {
        assert_eq!(log.lines().filter(|logged| logged.ends_with(line.as_str())).count(), 1, "{log}");
    }
    assert!(!h.library().join(FOLDER).join("Trailers").exists());
    assert!(filed_words(&h).contains("with 1 extra. The file is "), "{}", filed_words(&h));

    // During the film's own filing it fails the job, as it does without extras.
    let h = keeping_extras();
    let ((started, reached), (go, gone)) = (channel::<()>(), channel::<()>());
    let (started, gone) = (Mutex::new(started), Mutex::new(gone));
    h.file_rename_with(move |_, _| {
        let _ = started.lock().unwrap().send(());
        let _ = gone.lock().unwrap().recv_timeout(WAIT * ci_factor());
        None
    });
    h.insert("tok0", DISC);
    h.deliver();
    reached.recv_timeout(WAIT * ci_factor()).expect("the film's rename");
    let id = job_of(&h, DISC);
    let mut c = Client::open(&h);
    c.snapshot();
    let sent = c.send("cancel", json!({"job": id}));
    // The answer to a later request shows that the cancel has been taken.
    c.err("cancel", json!({"job": "no-such-job"}));
    go.send(()).unwrap();
    c.reply_to(sent);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    assert_eq!(record.message.as_deref(), Some(CANCELLED));
    assert!(EXTRAS.iter().all(|key| title(&record, key).filed.is_none()));
    assert_eq!(remuxes(&h), [1, 0, 0, 0]);
}

/// The end of the engine is no word of the user about the extras.
#[test]
fn a_forced_stop_among_the_extras_loses_none() {
    let h = keeping_extras();
    let id = hanging_at_the_second_extra(&h);
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null);
    assert_eq!(c.line(), None);
    let stopped = h.record(&id);
    assert_eq!(stopped.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    assert_eq!(notes(&h, &id), Vec::<String>::new());
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
    assert!(!job_log(&h, &id).contains("left out"), "{}", job_log(&h, &id));
}

/// The folder of the film that a job is filed as again.
const ANOTHER_FOLDER: &str = "Another Synthetic Movie (1999) {tmdb-900002}";

/// Where the extras are filed for it. TheDiscDB's names are for the film that it names, so none is left.
const MAKING_AGAIN: &str = "Featurettes/Extra 01 (12 min).mkv";
const TEASER_AGAIN: &str = "Trailers/Extra 02 (3 min).mkv";
const UNNAMED_AGAIN: &str = "Other/Extra 03 (5 min).mkv";
const ALL_AGAIN: [&str; 3] = [MAKING_AGAIN, TEASER_AGAIN, UNNAMED_AGAIN];

/// Answers that the job is that other film.
fn another_film(h: &Harness) -> Value {
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900002 };
    h.http().answer(&record_url(film), 200, &common::film_record(film.id, "Another Synthetic Movie", 119));
    json!({"identity": film})
}

/// KP6-R9, Review Focus 5.
#[test]
fn extras_move_with_a_film_filed_again() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(ANOTHER_FOLDER, &ALL_AGAIN));
    assert!(!h.library().join(FOLDER).exists());
    recorded(&h, &id, ANOTHER_FOLDER, ALL_AGAIN.map(Some));
    assert_eq!(h.record(&id).notes, []);

    // A file that the user has changed meanwhile stays, with a note, and so does its folder.
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    let changed = h.library().join(FOLDER).join(TEASER);
    fs::write(&changed, THEIRS).unwrap();
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let mut files = beside(ANOTHER_FOLDER, &ALL_AGAIN);
    files.insert(format!("{FOLDER}/{TEASER}"));
    assert_eq!(in_library(&h), files);
    assert_eq!(fs::read(&changed).unwrap(), THEIRS);
    let [noted] = &h.record(&id).notes[..] else { panic!("{:?}", h.record(&id).notes) };
    assert_eq!(noted.note, Note::OldFileKept);
    assert!(noted.detail.starts_with("t02-00902: the earlier file "), "{noted:?}");
}

/// The rip of title 2 is gone from staging, so the film moves without it: its file stays where it was filed.
#[test]
fn an_extra_whose_rip_is_gone_stays_where_it_is() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    fs::remove_dir_all(h.staging().join(&id).join("rip").join(EXTRAS[1])).unwrap();
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let mut files = beside(ANOTHER_FOLDER, &[MAKING_AGAIN, UNNAMED_AGAIN]);
    files.insert(format!("{FOLDER}/{TEASER}"));
    assert_eq!(in_library(&h), files);
    let record = h.record(&id);
    let teaser = title(&record, EXTRAS[1]);
    assert_eq!(teaser.filed, teaser.in_library);
    assert_eq!(PathBuf::from(&teaser.filed.as_ref().unwrap().path), h.library().join(FOLDER).join(TEASER));
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t02-00902: left out: "), "{note}");
}

#[test]
fn an_old_extra_goes_when_the_library_holds_it_already() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    let theirs = h.library().join(ANOTHER_FOLDER).join(TEASER_AGAIN);
    fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    fs::write(&theirs, THEIRS).unwrap();
    // It has the length and the tracks of the title, and a number says no more than that.
    header_of(&h, "Extra 02 (3 min).mkv", "partial-ident-02.json");
    let old = title(&h.record(&id), EXTRAS[1]).in_library.clone().unwrap().path;
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(ANOTHER_FOLDER, &ALL_AGAIN));
    assert_eq!(fs::read(&theirs).unwrap(), THEIRS);
    assert!(!h.library().join(FOLDER).exists());
    recorded(&h, &id, ANOTHER_FOLDER, [Some(MAKING_AGAIN), None, Some(UNNAMED_AGAIN)]);
    let shown = PathBuf::from(notes(&h, &id)[0].strip_prefix("t02-00902: left out: ").unwrap().replace(THERE, ""));
    assert_eq!((notes(&h, &id).len(), shown), (1, theirs));
    let line = format!("t02-00902: the library holds it already; deleted the file the job had filed for it, {old}");
    assert!(job_log(&h, &id).lines().any(|logged| logged.ends_with(&line)), "{}", job_log(&h, &id));
}

/// How the reason for an extra that the library has already ends.
const THERE: &str = " is already there and is the same";

#[test]
fn an_old_extra_goes_after_a_stop() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    let answers = another_film(&h);
    h.stop_at_event(|event| *event == Event::FileVerified);
    let mut c = Client::open(&h);
    c.snapshot();
    c.send("review_action", json!({"job": id, "action": "refinalise", "overrides": answers}));
    h.stopped_at_event("FileVerified");
    drop(c);
    assert!(!h.job_dir(&id).join("filing.json").exists(), "the first filing's");
    let placed = h.library().join(ANOTHER_FOLDER).join(TEASER_AGAIN);
    about_to_be_placed(&h, &id, EXTRAS[1], &placed, b"placed before the stop");
    h.restart();
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(ANOTHER_FOLDER, &ALL_AGAIN));
    assert_eq!(fs::read(&placed).unwrap(), b"placed before the stop");
    assert!(!h.library().join(FOLDER).exists());
    recorded(&h, &id, ANOTHER_FOLDER, ALL_AGAIN.map(Some));
    assert_eq!(remuxes(&h), [2, 2, 1, 2]);
}

/// The film's folder as a person makes it, without the film's ID.
const BY_HAND: &str = "Synthetic Movie (2001)";

/// A job that is held because the Movies folder has `BY_HAND` already.
fn held_for_the_folder(h: &Harness) -> String {
    fs::create_dir(h.library().join(BY_HAND)).unwrap();
    held(h, DISC)
}

#[test]
fn a_held_film_s_extras_wait_with_it() {
    let h = keeping_extras();
    let id = held_for_the_folder(&h);
    h.settle();
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
    assert_eq!((in_library(&h), remuxes(&h)), (BTreeSet::new(), [0; 4]));
    review(&h, &id, "approve", json!({"folder": "new"}));
    wait_filed(&h, &id);
    h.settle();
    film_is_filed_after_a_hold(&h, &id, FOLDER);
}

/// Checks that the film and its three extras are filed in `folder`, and nothing anywhere else.
fn film_is_filed_after_a_hold(h: &Harness, id: &str, folder: &str) {
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
    assert_eq!(in_library(h), beside(folder, &[MAKING, TEASER, UNNAMED]));
    recorded(h, id, folder, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    assert_eq!(notes(h, id), Vec::<String>::new());
}

/// Beside PU-7's library folders: the extras stand in the folder that the user chose for the film.
#[test]
fn a_film_in_a_folder_the_user_chose_has_its_extras_there() {
    let h = keeping_extras();
    let id = held_for_the_folder(&h);
    review(&h, &id, "approve", json!({"folder": {"use": BY_HAND}}));
    wait_filed(&h, &id);
    h.settle();
    film_is_filed_after_a_hold(&h, &id, BY_HAND);
    assert!(!h.library().join(FOLDER).exists());
}

/// The same after an answer that moves the film: the extras go with it, and no empty folder stays.
#[test]
fn an_answer_that_moves_the_film_moves_its_extras() {
    let h = keeping_extras();
    let id = held_for_the_folder(&h);
    review(&h, &id, "approve", json!({"folder": {"use": BY_HAND}}));
    wait_filed(&h, &id);
    h.settle();
    review(&h, &id, "refinalise", json!({"folder": "new"}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    film_is_filed_after_a_hold(&h, &id, FOLDER);
    assert!(!h.library().join(BY_HAND).exists());
    assert_eq!(h.record(&id).notes, []);
}

// ---- A show's disc: three episode files, and the extras `t03-00810`, `t04-00811` and `t05-00812` ----

/// The show's folder.
const SHOW: &str = "Stand-in Show (2011) {tmdb-900201}";

fn a_show_with_extras() -> Harness {
    let scenarios = ["movie-direct", "tv-mapped-season", "tv-extras"];
    let settings = json!({"keep": {"extras": "keep"}});
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings)
}

/// `files` below the show's folder.
fn of_the_show(files: &[&str]) -> BTreeSet<String> {
    files.iter().map(|file| format!("{SHOW}/{file}")).collect()
}

const FIRST: &str = "Season 01/Stand-in Show (2011) - S01E01 - First.mkv";
const SECOND_AND_THIRD: &str = "Season 01/Stand-in Show (2011) - S01E02-E03 - Second and Third.mkv";
const FOURTH: &str = "Season 01/Stand-in Show (2011) - S01E04 - Fourth.mkv";
const SHOWS_MAKING: &str = "Featurettes/Season 01 - Making the Stand-ins.mkv";
const GAG_REEL: &str = "Other/Season 01 - Gag Reel.mkv";
const SHOWS_UNNAMED: &str = "Other/Season 01 Disc 1 - Extra 01 (4 min).mkv";

#[test]
fn a_show_s_extras_stand_in_the_show_s_folder() {
    let h = a_show_with_extras();
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let files = [FIRST, SECOND_AND_THIRD, FOURTH, SHOWS_MAKING, GAG_REEL, SHOWS_UNNAMED];
    assert_eq!(files_under(&h.shows()), of_the_show(&files));
    let show = h.shows().join(SHOW);
    let words = filed_words(&h);
    let said = format!("episodes 1 to 4 are in the library, 3 files under {}, with 3 extras", show.display());
    assert!(words.ends_with(&said), "{words}");
}

/// Title 0 was filed as the first episode and title 4 as an extra, and the user says that it is the other way round.
/// Title 4 takes the file name of title 0, and what title 0 was filed as is not deleted there.
#[test]
fn an_episode_and_an_extra_that_change_places_are_both_there() {
    let h = a_show_with_extras();
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    // Each remux of the second filing writes its title's key.
    let path = h.tools().join("mkvmerge.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let keys = ["t00-00801", "t01-00802", "t02-00803", "t03-00810", "t04-00811", "t05-00812"];
    for answer in scenario["responses"].as_array_mut().unwrap() {
        let Some(key) = keys.into_iter().find(|key| answer["args_contain"][2] == json!(key)) else { continue };
        fs::write(h.tools().join(key), format!("title {key}")).unwrap();
        answer["creates"][0]["copy_from"] = json!(key);
    }
    let needles = json!(["-J", "t00-00801.mkv.partial"]);
    let answers = scenario["responses"].as_array_mut().unwrap();
    // As an extra title 0 keeps its sound track without a name; as an episode title 4 has one.
    let ident = |name: &str, seconds: u64, chapters: u32| {
        let mut ident: Value = serde_json::from_slice(&fs::read(h.tools().join(name)).unwrap()).unwrap();
        ident["container"]["properties"]["duration"] = json!(seconds * 1_000_000_000);
        ident["chapters"][0]["num_entries"] = json!(chapters);
        ident.to_string()
    };
    fs::write(h.tools().join("as-an-extra.json"), ident("partial-ident-t04.json", 2640, 5)).unwrap();
    fs::write(h.tools().join("as-an-episode.json"), ident("partial-ident-44.json", 1620, 3)).unwrap();
    answers.iter_mut().find(|answer| answer["args_contain"] == needles).unwrap()["stdout"] = json!("as-an-extra.json");
    let needles = json!(["-J", "t03-00810.mkv.partial"]);
    let episode = answers.iter_mut().find(|answer| answer["args_contain"] == needles).unwrap();
    episode["stdout"] = json!("as-an-episode.json");
    put(&path, &serde_json::to_vec(&scenario).unwrap());
    let extra = |title: u32| json!({"title": title, "role": "extra"});
    let titles = json!([extra(0), episodes(1, 1, &[2, 3]), episodes(2, 1, &[4]), episodes(4, 1, &[1]), extra(5),
                        extra(6)]);
    review(&h, &id, "refinalise", json!({ "titles": titles }));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let now_extra = "Other/Season 01 - First.mkv";
    let files = [FIRST, SECOND_AND_THIRD, FOURTH, now_extra, GAG_REEL, SHOWS_UNNAMED];
    assert_eq!(files_under(&h.shows()), of_the_show(&files), "{}", job_log(&h, &id));
    let bytes = |file: &str| fs::read_to_string(h.shows().join(SHOW).join(file)).unwrap();
    assert_eq!((bytes(FIRST), bytes(now_extra)), ("title t03-00810".to_string(), "title t00-00801".to_string()));
    let record = h.record(&id);
    assert!(title(&record, "t00-00801").decision.is_none() && title(&record, "t03-00810").decision.is_some());
    assert!(!h.job_dir(&id).join("t00-00801").join("decide.json").exists());
    for (key, file) in [("t00-00801", now_extra), ("t03-00810", FIRST)] {
        let filed = title(&record, key).in_library.clone().unwrap();
        assert_eq!(PathBuf::from(filed.path), h.shows().join(SHOW).join(file), "{key}");
    }
}
