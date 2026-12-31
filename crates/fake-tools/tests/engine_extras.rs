//! Whole film jobs on stand-ins whose disc has extras that are kept (the what-to-keep design, part 9.5): the extras are
//! ripped after the film and filed after it, beside it, and nothing about an extra holds, delays or fails the film.

mod common;
mod repeats;

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

use common::{
    answer_first, answer_number, approve_titles, change_answer, collision_item, copy_report, ctl_as, episodes,
    extracted_keys, files_under, final_args_of, header_answer, held, held_after_copy, hold_without_watchdogs, ident_of,
    job_log, job_of, limits, logged_state, lose_at_spawn, not_wanted, pieces_listed, put, refiling_end, remux_of,
    remuxes_of, remuxes_run, rips, run_job, samples, seen, swap_header_in, times, title, wait_filed, wait_taken,
    with_pace, Client, ProbeHold, FINAL, WAIT,
};
use lazymkv_clients::{dischash_url, record_url, season_url, HttpTransport, TransportError};
use lazymkv_core::ipc::{Notification, CANCELLED, SHARE_HOLDS_A_FILE};
use lazymkv_core::job::{Event, FailureClass, NotifyEvent, State, Tool};
use lazymkv_core::keep::News;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::pace::PaceKind;
use lazymkv_core::plan::extras::ExtraKind;
use lazymkv_core::plan::{Mode, Plan, PlannedRole};
use lazymkv_core::record::{FiledFile, TitleRecord};
use lazymkv_core::review::Note;
use lazymkv_core::review_doc::{answers_of, ReviewDoc};
use lazymkv_engine::testkit::{ci_factor, Harness};
use lazymkv_engine::{SHARE_CHECK_MINUTES, TOOL_CHECK_MINUTES};
use lazymkv_platform::{Reach, Spawn};
use lazymkv_tools::exe_name;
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
    let is_check = |args: &[String]| names(args, "stream_disposition") && names(args, "title_t03.mkv");
    let checked = spawns.iter().rposition(|spawn| is_check(&spawn.args)).expect("the last rip's check");
    let after = &spawns[checked + 1..];
    let of_an_extra = |args: &[String]| EXTRAS.iter().any(|key| names(args, key));
    let (of_the_film, of_extras) =
        after.split_at(after.iter().position(|spawn| of_an_extra(&spawn.args)).expect("a run on an extra"));
    for needle in ["-show_streams", "pipe:1", ".partial"] {
        assert!(of_the_film.iter().any(|spawn| names(&spawn.args, needle)), "no {needle}: {of_the_film:?}");
    }
    // Each extra is remuxed, its new file's header is read, and the two files are compared, three pieces of each, or
    // the whole of a short one. Nothing else runs.
    let run = |spawn: &Spawn| match () {
        _ if names(&spawn.args, "pipe:1") => "remux",
        _ if names(&spawn.args, "-show_data_hash") => "piece",
        _ => "header",
    };
    let runs: Vec<&str> = of_extras.iter().map(run).collect();
    let checked = |pieces: usize| [vec!["remux", "header"], vec!["piece"; 2 * pieces]].concat();
    assert_eq!(runs, [checked(3), checked(1), checked(3)].concat(), "{of_extras:?}");
    assert!(of_extras.iter().all(|spawn| of_an_extra(&spawn.args)), "{of_extras:?}");
    assert!(h.job_dir(&id).join(FILM).join("decide.json").is_file());
    let record = h.record(&id);
    for key in EXTRAS {
        assert!(!h.job_dir(&id).join(key).join("decide.json").exists(), "{key}");
        assert!(title(&record, key).verified && has_rip(&h, &id, key), "{key}");
    }
}

/// An old decision of an extra that cannot be deleted is one line in job.log. A folder of that name stands for it.
#[test]
fn an_extra_s_old_decision_does_not_stop_the_film() {
    let h = keeping_extras();
    let probe = ProbeHold::new(&h);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(probe.wait_reached(), "the film was never probed");
    let id = job_of(&h, DISC);
    fs::create_dir(h.job_dir(&id).join(EXTRAS[0]).join("decide.json")).unwrap();
    probe.release();
    h.wait("the job ends", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    film_is_filed(&h, &id);
    let log = job_log(&h, &id);
    let said = |line: &&str| line.contains("t01-00901: ") && line.contains("decide.json: ");
    assert_eq!(log.lines().filter(said).count(), 1, "{log}");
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
    header_answer(&h, "title_t02.mkv", |header| header["stdout"] = json!("header-01.json"));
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
    header_answer(&h, "title_t02.mkv", |header| header["exit_code"] = json!(1));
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
    header_answer(&h, "title_t01.mkv", |header| header["stdout"] = json!("header-02.json"));
    let check = ProbeHold::on(&h, &["stream_disposition", "title_t01.mkv"]);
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
    let check = ProbeHold::on(&h, &["stream_disposition", "title_t00.mkv"]);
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

/// T35-R36: a share that does not let go of an extra's folder is waited for as a lost one is, and leaves out no extra.
/// So it is with too little room: the old file in that folder may be what takes it.
#[test]
fn a_share_that_holds_an_extra_s_folder_is_waited_for() {
    for free in [None, Some(100)] {
        let h = keeping_extras();
        h.set_share_limit(Duration::from_millis(300));
        h.restart();
        let staging = h.staging().to_str().unwrap().to_string();
        let check = ProbeHold::on(&h, &["stream_disposition", "title_t00.mkv"]);
        h.insert("tok0", DISC);
        h.deliver();
        assert!(check.wait_reached(), "the film was never checked");
        let gate = h.shares().stall_deletions(&staging);
        if let Some(free) = free {
            h.shares().set_free(&staging, free);
        }
        check.release();
        let id = job_of(&h, DISC);
        h.wait("the job waits", |h| h.state_of(&id).starts_with("Awaiting") || h.state_of(&id) == "Filed");
        h.settle();
        let record = h.record(&id);
        assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Ripping) }, "{:?}", record.message);
        assert!(record.message.as_ref().is_some_and(|why| why.ends_with(SHARE_HOLDS_A_FILE)), "{:?}", record.message);
        assert_eq!((rips(&h), left_out(&h, &id)), (vec![FILM.to_string()], vec![]));
        h.shares().set_free(&staging, u64::MAX);
        gate.release();
        h.timers().fire_lasting(SHARE_CHECK_MINUTES);
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
        assert_eq!(left_out(&h, &id), []);
    }
}

/// T35-R32: while an old `makemkvcon` runs, an extra's room is not asked for, since that process may hold the old file
/// in the extra's folder. The job waits for its end and leaves out no extra.
#[test]
fn an_extra_s_room_is_not_asked_for_while_makemkv_runs() {
    let h = keeping_extras();
    let staging = h.staging().to_str().unwrap().to_string();
    let check = ProbeHold::on(&h, &["stream_disposition", "title_t00.mkv"]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(check.wait_reached(), "the film was never checked");
    h.host().set_running(vec!["makemkvcon64.exe".to_string()]);
    h.shares().set_free(&staging, 100);
    check.release();
    let id = job_of(&h, DISC);
    h.wait("the job waits", |h| h.state_of(&id).starts_with("Awaiting") || h.state_of(&id) == "Filed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingTool { return_to: Box::new(State::Ripping) }, "{:?}", record.message);
    assert_eq!((rips(&h), left_out(&h, &id)), (vec![FILM.to_string()], vec![]));
    h.host().set_running(Vec::new());
    h.shares().set_free(&staging, u64::MAX);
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

/// The engine stops in the middle of an extra's rip and the disc stays in the drive. The film is not ripped again, and
/// no extra is lost: the one that was cut short is ripped from its start.
#[test]
fn a_stop_in_the_middle_of_an_extra_s_rip_goes_on_with_the_disc() {
    let h = keeping_extras();
    hold_without_watchdogs(&h);
    let good = fs::read(h.tools().join("makemkvcon64.json")).unwrap();
    let needles = ["mkv", "disc:0", EXTRAS[1]];
    change_answer(&h, "makemkvcon64.json", &needles, |rip| rip["hang_after_line"] = json!(3));
    h.insert("tok0", DISC);
    wait_taken(&h, &answer_number(&h, &needles));
    let id = job_of(&h, DISC);
    put(&h.staging().join(&id).join("rip").join(EXTRAS[1]).join("title_t02.mkv"), b"half");
    put(&h.tools().join("makemkvcon64.json"), &good);
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[1], EXTRAS[2]]);
    assert_eq!(left_out(&h, &id), []);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    assert_eq!(h.ejector().calls(), ["tok0"]);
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

/// The scan of the copy lists the film and titles 1 and 3. The film and those two are extracted. No database knows the
/// disc, so the film is chosen at 0.85, and with 0.86 asked for the whole disc is copied. The approval names the film
/// alone: the other titles stay extras (KP6-E3).
#[test]
fn an_extra_missing_from_the_copy_is_left_out() {
    let settings = json!({"direct_candidates_max": 0, "auto_threshold": 0.86, "keep": {"extras": "keep"}});
    let scenarios = ["movie-direct", "movie-extras", "movie-extras-copy"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    let id = held_after_copy(&h, DISC);
    let mut c = Client::open(&h);
    c.snapshot();
    approve_titles(&mut c, &id, 0);
    drop(c);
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

/// A film's scenario for a disc that is copied whole: no database knows the disc, so the film is chosen at 0.85.
const COPIED: [&str; 3] = ["movie-direct", "movie-extras", "movie-extras-copy"];

/// The settings of a job that is held after its copy, with the extras kept.
fn held_after_its_copy() -> Value {
    json!({"direct_candidates_max": 0, "auto_threshold": 0.86, "keep": {"extras": "keep"}})
}

/// The scan `known` with its `titles` alone, numbered from 0 in this order, as MakeMKV scans a disc that has only them.
fn scan_of(known: &str, titles: &[u32]) -> String {
    let about = |kind: &str, title: u32| format!("{kind}:{title},");
    let file = |title: u32| -> String {
        let start = format!("TINFO:{title},16,0,\"");
        let line = known.lines().find(|line| line.starts_with(&start)).expect("the title's file");
        line[start.len()..].trim_end_matches('"').to_string()
    };
    let of_titles =
        |line: &&str| ["MSG:3307,", "TCOUNT:", "TINFO:", "SINFO:"].iter().any(|kind| line.starts_with(kind));
    let mut text = String::new();
    for line in known.lines().filter(|line| !of_titles(line)) {
        if line.starts_with("MSG:5011,") {
            for (n, title) in titles.iter().enumerate() {
                let file = file(*title);
                text += &format!(
                    "MSG:3307,16777216,2,\"File {file} was added as title #{n}\",\"File %1 was added as title #%2\",\
                     \"{file}\",\"{n}\"\n"
                );
            }
            text += &format!("{line}\nTCOUNT:{}\n", titles.len());
        } else {
            text += &format!("{line}\n");
        }
    }
    for (n, title) in (0u32..).zip(titles) {
        for kind in ["TINFO", "SINFO"] {
            let (from, to) = (about(kind, *title), about(kind, n));
            for line in known.lines().filter(|line| line.starts_with(&from)) {
                let line = line.replacen(&from, &to, 1).replace(&format!("title_t0{title}"), &format!("title_t0{n}"));
                text += &format!("{line}\n");
            }
        }
    }
    text
}

/// Writes the header `ident`, which is in `mkvmerge`'s form, in `ffprobe`'s, and gives that file's name.
fn as_header(h: &Harness, ident: &str) -> String {
    let name = format!("header-of-{ident}");
    let header = lazymkv_core::testsupport::header_json(&fs::read_to_string(h.tools().join(ident)).unwrap());
    put(&h.tools().join(&name), header.as_bytes());
    name
}

/// The next new file whose name ends with `file` has the header `ident`, which is in `mkvmerge`'s form.
fn new_file_is(h: &Harness, file: &str, ident: &str) {
    let header = as_header(h, ident);
    header_answer(h, file, |answer| answer["stdout"] = json!(header));
}

/// The disc of `movie-extras`, which no database knows, with a title 4 beside its film and its three extras: as the
/// film, but `time` long and from another part of the disc. The scan of the disc's whole copy lists the titles
/// `listed`. Each title can be ripped from the disc, and from the copy when it is listed there.
fn copied_whole(settings: Value, time: &str, listed: &[u32]) -> Harness {
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &COPIED, settings);
    let tool = |name: &str| h.tools().join(name);
    let read = |name: &str| fs::read_to_string(tool(name)).unwrap();
    let known = read("scan.txt");
    let film = |line: &&str| line.starts_with("TINFO:0,") || line.starts_with("SINFO:0,");
    let long: String = known.lines().filter(film).map(|line| format!("{line}\n").replacen(":0,", ":4,", 1)).collect();
    let long = long.replace("1:59:10", time).replace("00800.mpls", "00801.mpls").replace("title_t00", "title_t04");
    let known = format!("{known}{}", long.replace("TINFO:4,26,0,\"1\"", "TINFO:4,26,0,\"2\""));
    let copy = scan_of(&known, listed);
    put(&tool("scan.txt"), scan_of(&known, &[0, 1, 2, 3, 4]).as_bytes());
    put(&tool("copy-scan.txt"), copy.as_bytes());

    // A run on the copy lists the copy's titles too. The run on title 1 says that a track without lines was removed.
    let whole = |lines: Vec<&str>| lines.into_iter().map(|line| format!("{line}\n")).collect::<String>();
    let of_a_title = |line: &&str| line.starts_with("MSG:3307,");
    for (from, to) in [("extract-00.txt", "extract.txt"), ("extract-01.txt", "extract-of-1.txt")] {
        let said = read(from);
        let (before, after) = said.split_once("MSG:5011,").unwrap();
        let head = whole(before.lines().filter(|line| !of_a_title(line)).collect());
        let added = whole(copy.lines().filter(of_a_title).collect());
        put(&tool(to), format!("{head}{added}MSG:5011,{after}").as_bytes());
    }

    // A title's key has its place in the plan, which title 4 can change, so each answer goes by the title's file.
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-extras");
    let of_the_disc = |name: &str| -> Value {
        let mut text = fs::read_to_string(scenarios.join(name)).unwrap();
        for key in [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]] {
            text = text.replace(key, &key[3..]);
        }
        serde_json::from_str(&text).unwrap()
    };
    let mut makemkv: Value = serde_json::from_str(&read("makemkvcon64.json")).unwrap();
    let answers = makemkv["responses"].as_array_mut().unwrap();
    answers.retain(|answer| answer["args_contain"][0] != "mkv");
    let mut rips = of_the_disc("makemkvcon64.json")["responses"].as_array().unwrap().clone();
    answers.extend(rips.drain(..).filter(|answer| answer["args_contain"][0] == "mkv"));
    for (n, title) in listed.iter().enumerate() {
        let file = ["-00800", "-00901", "-00902", "-00903", "-00801"][*title as usize];
        let name = format!("title_t0{n}.mkv");
        let saved = json!([{"dir_arg_from_end": 1, "name": name, "copy_from": "placeholder.mkv"}]);
        let said = if *title == 1 { "extract-of-1.txt" } else { "extract.txt" };
        answers.push(json!({"args_contain": ["mkv", "file:", file], "stdout": said, "creates": saved}));
    }
    put(&tool("makemkvcon64.json"), &serde_json::to_vec(&makemkv).unwrap());

    let mut minutes = time.split(':').map(|part| part.parse::<u64>().unwrap());
    let seconds = minutes.by_ref().fold(0, |all, part| all * 60 + part);
    // The new file of title 4 as an extra, whose sound track has no name, and as the film or a version of it.
    for (from, to) in [
        ("header-raw.json", "raw-04.json"),
        ("header-partial-01.json", "partial-04.json"),
        ("header-partial.json", "partial-04-film.json"),
    ] {
        let mut ident = ident_of(&tool(from));
        ident["container"]["properties"]["duration"] = json!(seconds * 1_000_000_000);
        ident["chapters"][0]["num_entries"] = json!(12);
        put(&tool(to), ident.to_string().as_bytes());
    }
    let mut ffprobe = of_the_disc("ffprobe-files.json");
    for (file, ident) in [("title_t04.mkv", "raw-04.json"), ("-00801.mkv.partial", "partial-04.json")] {
        let answer = json!({"args_contain": ["stream_disposition", file], "stdout": as_header(&h, ident)});
        ffprobe["responses"].as_array_mut().unwrap().insert(0, answer);
    }
    put(&tool("ffprobe-files.json"), &serde_json::to_vec(&ffprobe).unwrap());
    let mut ffmpeg = of_the_disc("ffmpeg-files.json");
    let answers = ffmpeg["responses"].as_array_mut().unwrap();
    let mut remux = answers.iter().find(|answer| answer["args_contain"] == json!(remux_of("-00800"))).unwrap().clone();
    remux["args_contain"] = json!(remux_of("-00801"));
    answers.insert(0, remux);
    put(&tool("ffmpeg-files.json"), &serde_json::to_vec(&ffmpeg).unwrap());
    h
}

/// The extras of a disc that was copied whole are extracted when there is room for them. The library is on the staging
/// root's volume, as in `an_extra_without_room_is_left_out_and_a_smaller_one_is_ripped`.
#[test]
fn an_extra_of_a_copied_disc_without_room_is_left_out() {
    let h = copied_whole(held_after_its_copy(), "0:04:00", &[0, 1, 2, 3, 4]);
    let id = held_after_copy(&h, DISC);
    let root = |path: &Path| path.to_str().unwrap().to_string();
    h.shares().same_volume(&root(h.staging()), &root(h.library()));
    let film = ProbeHold::on(&h, &["mkv", "file:", FILM]);
    let mut c = Client::open(&h);
    c.snapshot();
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": the_film_again()}));
    assert!(film.wait_reached(), "the film's extraction never started");
    h.shares().set_free(&root(h.staging()), 6000);
    h.shares().set_free(&root(h.library()), 6000);
    film.release();
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert!(!states(&h, &id).contains(&"AwaitingSpace".to_string()));
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[0], "t04-00801"], "there was no room for it"));
    assert_eq!(extracted_keys(&h), [FILM, EXTRAS[1], EXTRAS[2]]);
    assert_eq!(in_library(&h), beside(FOLDER, &["Other/Extra 02 (3 min).mkv", "Other/Extra 03 (5 min).mkv"]));
}

/// A cancel once the film of a disc that was copied whole is filed leaves out the extras that are left, as KP6-R7 says.
#[test]
fn a_cancel_among_the_extras_of_a_copied_disc_ends_filed() {
    let h = copied_whole(held_after_its_copy(), "0:04:00", &[0, 1, 2, 3, 4]);
    hold_without_watchdogs(&h);
    hang_the_first_remux(&h, "-00902");
    let id = held_after_copy(&h, DISC);
    let mut c = Client::open(&h);
    c.snapshot();
    approve_titles(&mut c, &id, 0);
    h.wait("the second extra's partial file", |h| partial_of(h, &id, EXTRAS[1]).is_file());
    assert_eq!(c.ok("cancel", json!({"job": id})), Value::Null);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(h.record(&id).message, None);
    let stopped = [EXTRAS[1], EXTRAS[2], "t04-00801"].map(|key| format!("{key}: left out: it was stopped"));
    assert_eq!(notes(&h, &id), stopped);
    assert_eq!(in_library(&h), beside(FOLDER, &["Other/Extra 01 (12 min).mkv"]));
}

/// A job of a disc that was copied whole, filed after the user named the film alone: the job's ID.
fn filed_after_its_copy(h: &Harness) -> String {
    let id = held_after_copy(h, DISC);
    let mut c = Client::open(h);
    c.snapshot();
    approve_titles(&mut c, &id, 0);
    wait_filed(h, &id);
    h.settle();
    id
}

/// The key of the disc's title `number` in the job.
fn key_of(h: &Harness, id: &str, number: u32) -> String {
    let record = h.record(id);
    record.titles.iter().find(|title| title.scan_title == number).expect("the title's record").key.clone()
}

/// The answer that the title is an extra.
fn an_extra(title: u32) -> Value {
    json!({"title": title, "role": "extra"})
}

/// The final review's C1: the copy's scan has an extra and neither of the two titles that can be the film, so the copy
/// is of no use, and the disc is still in the drive. The film is ripped from it, as without extras.
#[test]
fn a_copy_that_has_only_an_extra_does_not_take_the_disc_away_from_the_film() {
    let h = copied_whole(json!({"direct_candidates_max": 1, "keep": {"extras": "keep"}}), "1:59:10", &[1]);
    h.insert("tok0", DISC);
    let id = job_of(&h, DISC);
    h.wait("the job stops", |h| ["NeedsReview", "Filed", "Failed"].contains(&logged_state(h, &id).as_str()));
    h.settle();
    let log = job_log(&h, &id);
    let sentence = "the copy's scan matches none of the 2 offered titles: direct mode for 1 titles";
    assert_eq!(log.lines().filter(|line| line.ends_with(sentence)).count(), 1, "{log}");
    let lines = h.transitions(&id);
    let at = |what: &dyn Fn(&Event) -> bool| lines.iter().position(|line| line.event.as_ref().is_some_and(what));
    let copied = at(&|event| matches!(event, Event::CopyDone { .. })).expect("the copy's end");
    assert_eq!(lines[copied].event, Some(Event::CopyDone { scan_listed_titles: false, hash_errors: false }));
    assert_eq!(lines[copied].new, State::Planned { mode: Mode::Direct });
    let ripped = at(&|event| *event == Event::TitleVerified { last: true }).expect("the last rip");
    let ejected = at(&|event| *event == Event::Ejected).expect("the eject");
    assert!(copied < ripped && ripped < ejected, "{lines:?}");
    assert_eq!(h.ejector().calls(), ["tok0"]);
    assert_eq!(rips(&h).len(), 4, "{:?}", rips(&h));

    // Two titles can be the film, so the job asks which one it is.
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    review(&h, &id, "approve", json!({"titles": [{"title": 0, "role": "feature"}]}));
    wait_filed(&h, &id);
    h.settle();
    let extras = ["Other/Extra 01 (12 min).mkv", "Other/Extra 02 (3 min).mkv", "Other/Extra 03 (5 min).mkv"];
    assert_eq!(in_library(&h), beside(FOLDER, &extras));
    assert_eq!(left_out(&h, &id), []);
}

/// An extraction that meets another title under its number twice leaves the extra out. job.log says why once.
#[test]
fn an_extra_that_moves_twice_in_the_copy_is_said_once() {
    let h = copied_whole(held_after_its_copy(), "0:04:00", &[0, 1, 2, 3, 4]);
    let id = held_after_copy(&h, DISC);
    let said = fs::read_to_string(h.tools().join("extract.txt")).unwrap();
    put(&h.tools().join("extract-other.txt"), said.replace("00901", "00999").as_bytes());
    change_answer(&h, "makemkvcon64.json", &["mkv", "file:", "-00901"], |extraction| {
        extraction["stdout"] = json!("extract-other.txt");
        extraction.as_object_mut().unwrap().remove("creates");
    });
    let mut c = Client::open(&h);
    c.snapshot();
    approve_titles(&mut c, &id, 0);
    drop(c);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(left_out(&h, &id), because(&[EXTRAS[0]], "reading it failed"));
    let log = job_log(&h, &id);
    let sentence = "the copy listed another title under index 1 twice: title 1 was not extracted";
    let lines: Vec<&str> = log.lines().filter(|line| line.contains(sentence)).collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].ends_with(&format!("{}: {sentence}", EXTRAS[0])), "{lines:?}");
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
    first_answer(h, "ffmpeg-files.json", &remux_of(key), change);
}

/// Changes the first answer to `needles` in the scenario file `file`, and leaves the later ones as they are.
fn first_answer(h: &Harness, file: &str, needles: &[&str], change: impl FnOnce(&mut Value)) {
    let path = h.tools().join(file);
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let answers = scenario["responses"].as_array_mut().unwrap();
    let at = answers.iter().position(|answer| answer["args_contain"] == json!(needles));
    let at = at.unwrap_or_else(|| panic!("no answer for {needles:?} in {file}"));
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

/// Gives a file whose path has `file` in it, and of which the scenario knows nothing, the header `header`.
fn header_of(h: &Harness, file: &str, header: &str) {
    let path = h.tools().join("ffprobe-files.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let answer = json!({"args_contain": ["stream_disposition", file], "stdout": header});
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

/// A job of the disc that is about to be filed, with the engine stopped: the job's ID.
fn stopped_before_the_filing(h: &Harness) -> String {
    h.insert("tok0", DISC);
    h.run_until("Verified");
    job_of(h, DISC)
}

/// Sends the job to be filed again with `overrides` and stops the engine where it is about to file.
fn stopped_before_the_next_filing(h: &Harness, id: &str, overrides: Value) {
    h.stop_at_event(|event| *event == Event::FileVerified);
    let mut c = Client::open(h);
    c.snapshot();
    c.send("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    h.stopped_at_event("FileVerified");
}

/// A rename into the library that waits until the test lets it go on.
struct HeldRename {
    reached: Receiver<()>,
    go: Sender<()>,
}

/// Holds each rename to a path that has `name` in it, and then does what `rename` says (`Harness::file_rename_with`).
fn hold_the_rename(
    h: &Harness,
    name: &'static str,
    rename: impl Fn(&Path) -> Option<io::Result<()>> + Send + Sync + 'static,
) -> HeldRename {
    let ((started, reached), (go, gone)) = (channel::<()>(), channel::<()>());
    let (started, gone) = (Mutex::new(started), Mutex::new(gone));
    h.file_rename_with(move |from, to| {
        if !to.to_string_lossy().contains(name) {
            return None;
        }
        let _ = started.lock().unwrap().send(());
        let _ = gone.lock().unwrap().recv_timeout(WAIT * ci_factor());
        rename(from)
    });
    HeldRename { reached, go }
}

impl HeldRename {
    fn wait_reached(&self) {
        self.reached.recv_timeout(WAIT * ci_factor()).expect("the rename");
    }

    /// Cancels the job while the rename is held, lets it go on, and waits for the answer to the cancel.
    fn cancel(self, h: &Harness, id: &str) {
        let mut c = Client::open(h);
        c.snapshot();
        let sent = c.send("cancel", json!({"job": id}));
        // The answer to a later request shows that the cancel has been taken.
        c.err("cancel", json!({"job": "no-such-job"}));
        self.go.send(()).unwrap();
        c.reply_to(sent);
        h.settle();
    }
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
    let remux = remuxes_run(&h).pop().unwrap().args;
    let given = |option: &str, value: &str| remux.windows(2).any(|pair| pair[0] == option && pair[1] == value);
    assert!(given("-metadata:s:1", "language=eng") && given("-disposition:1", "default"), "{remux:?}");
    let names: Vec<&String> = remux.iter().filter(|arg| arg.starts_with("title=")).collect();
    assert_eq!(names, ["title="; 2], "{remux:?}");

    let h = answering("leave_out");
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(in_library(&h), beside(FOLDER, &[]));
    let film = title(&h.record(&id), FILM).filed.clone().unwrap().path;
    assert_eq!(filed_words(&h), format!("Synthetic Movie: it is in the library. The file is {film}"));
    assert!(!h.job_dir(&id).join("filing.json").exists());
    assert!(!job_log(&h, &id).contains("extra"), "{}", job_log(&h, &id));
}

/// FM-R25: each extra is copied as the film is, with `final_args`.
#[test]
fn an_extra_is_copied_by_ffmpeg() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    let copies = remuxes_run(&h);
    assert_eq!(copies.len(), 4, "{copies:?}");
    for (copy, key) in copies.iter().zip([FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]) {
        assert_eq!(copy.args, final_args_of(&h, &id, key, copy), "{key}");
        assert!(h.job_dir(&id).join(key).join("remux-ffmpeg.txt").is_file(), "{key}");
    }
}

/// The copy fails with exit code 1, or gives a file that is not what the title is. The film is filed already.
#[test]
fn an_extra_whose_copy_fails_is_left_out() {
    let troubles: [(&str, &dyn Fn(&Harness)); 2] = [
        ("ffmpeg exited with code 1", &|h| {
            change_answer(h, "ffmpeg-files.json", &remux_of(EXTRAS[1]), |remux| remux["exit_code"] = json!(1))
        }),
        // The new file is four times as long as the title.
        ("duration: expected 180 s, file 720.0 s", &|h| {
            header_answer(h, "t02-00902.mkv.partial", |header| header["stdout"] = json!("header-partial-01.json"));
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
        assert!(!partial_of(&h, &id, EXTRAS[1]).exists());
        // It has its rip, so filing the job again tries it again.
        assert_eq!(title(&h.record(&id), EXTRAS[1]).left_out, None);
        assert!(has_rip(&h, &id, EXTRAS[1]));
        assert!(filed_words(&h).contains("it is in the library, with 2 extras."), "{}", filed_words(&h));
    }
}

/// Puts an answer to the next listing of `file`, a rip or a new file, before the scenario's: `packets.csv` as there,
/// but for what `change` says. Every later listing has the scenario's.
fn next_listing(h: &Harness, file: &str, change: impl FnOnce(&mut Value)) {
    let mut answer = json!({"args_contain": ["-show_data_hash", file], "stdout": "packets.csv"});
    change(&mut answer);
    answer_first(h, "ffprobe-files.json", answer);
}

/// Checks that the job filed the film and every extra but the second one, whose copy was made, and gives why.
fn second_is_left_out(h: &Harness, id: &str) -> String {
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
    assert_eq!(in_library(h), beside(FOLDER, &[MAKING, UNNAMED]));
    recorded(h, id, FOLDER, [Some(MAKING), None, Some(UNNAMED)]);
    assert_eq!(remuxes(h), [1, 1, 1, 1]);
    assert!(!partial_of(h, id, EXTRAS[1]).exists());
    // It has its rip, so filing the job again tries it again.
    assert_eq!(title(&h.record(id), EXTRAS[1]).left_out, None);
    assert!(has_rip(h, id, EXTRAS[1]));
    let [note] = &notes(h, id)[..] else { panic!("{:?}", notes(h, id)) };
    let log = job_log(h, id);
    assert_eq!(log.lines().filter(|line| line.ends_with(note.as_str())).count(), 1, "{log}");
    note.strip_prefix("t02-00902: left out: ").unwrap_or_else(|| panic!("{note}")).to_string()
}

/// FM-R20, FM-R25: no extra is filed that differs from its rip, by the packets that FFmpeg counted or by what is in
/// them, or whose rip lacks a part (FM-R35), of which the note says nothing of Retry. The film and the other extras
/// stay, and filing the job again brings this one.
#[test]
fn an_extra_that_differs_is_left_out_and_the_film_stays() {
    let differs = |h: &Harness| {
        let listing = fs::read_to_string(h.tools().join("packets.csv")).unwrap();
        let line = listing.lines().nth(1).unwrap();
        let other = format!("{}2", line.strip_suffix('1').unwrap());
        fs::write(h.tools().join("differs.csv"), listing.replacen(line, &other, 1)).unwrap();
        next_listing(h, "t02-00902.mkv.partial", |listing| listing["stdout"] = json!("differs.csv"));
    };
    let lacks_one = |h: &Harness, done: &[&str]| {
        common::with_makemkvs_numbers(h, "header-02.json", 2, 8000);
        let mut report = fs::read_to_string(h.tools().join("copy-report-short.txt")).unwrap();
        for done in done {
            let whole = format!("#0:1 (audio): 2 packets {done} (8000 bytes)");
            assert_eq!(report.matches(&whole).count(), 1, "{report}");
            report = report.replace(&whole, &format!("#0:1 (audio): 1 packets {done} (4000 bytes)"));
        }
        fs::write(h.tools().join("lacks-one.txt"), report).unwrap();
        first_remux(h, EXTRAS[1], |remux| remux["stderr"] = json!("lacks-one.txt"));
    };
    let file_lacks_one = |h: &Harness| lacks_one(h, &["muxed"]);
    let rip_lacks_one = |h: &Harness| lacks_one(h, &["read", "muxed"]);
    let of_file = "the finished file differs from the rip: ";
    let copies: [(&dyn Fn(&Harness), &str, &str, u32); 3] = [
        (&differs, of_file, "track 2 (audio): the packets at 0:00:00 differ", 1),
        (&file_lacks_one, of_file, "track 2 (audio): 2 packets in the rip, 1 in the file", 0),
        (
            &rip_lacks_one,
            "",
            "the rip lacks a part of track 2 (audio): MakeMKV wrote 2 packets, ffmpeg could read 1",
            0,
        ),
    ];
    for (copy, fault, difference, pieces) in copies {
        let h = keeping_extras();
        copy(&h);
        let id = run_job(&h, "tok0", DISC);
        assert_eq!(second_is_left_out(&h, &id), format!("{fault}{difference}"));
        let check = |key: &str| -> Value {
            serde_json::from_slice(&fs::read(h.job_dir(&id).join(key).join("copy-check.json")).unwrap()).unwrap()
        };
        let found = check(EXTRAS[1]);
        assert_eq!((&found["pieces"], &found["differences"]), (&json!(pieces), &json!([difference])));
        for (key, pieces) in [(EXTRAS[0], 3), (EXTRAS[2], 3)] {
            let found = check(key);
            assert_eq!((&found["pieces"], &found["differences"]), (&json!(pieces), &json!([])), "{key}");
        }

        review(&h, &id, "refinalise", another_film(&h));
        assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
        h.settle();
        assert_eq!(in_library(&h), beside(ANOTHER_FOLDER, &ALL_AGAIN), "{:?}", notes(&h, &id));
        assert_eq!(check(EXTRAS[1])["differences"], json!([]));
    }
}

/// FM-R34 among them: `ffprobe` can stop without a word, and only the number of the packets shows it.
#[test]
fn an_extra_whose_check_cannot_read_a_file_is_left_out() {
    let fails = |answer: &mut Value| answer["exit_code"] = json!(1);
    let stops = |answer: &mut Value| answer["stdout"] = json!("cut-short.csv");
    let reads: [(&str, &dyn Fn(&mut Value), &str); 4] = [
        ("title_t02.mkv", &fails, "the rip: ffprobe exited with code 1"),
        ("t02-00902.mkv.partial", &fails, "the finished file: ffprobe exited with code 1"),
        ("title_t02.mkv", &stops, "ffprobe listed 1 packets of track 1 (video) in the rip, and ffmpeg read 2"),
        (
            "t02-00902.mkv.partial",
            &stops,
            "ffprobe listed 1 packets of track 1 (video) in the finished file, and ffmpeg wrote 2",
        ),
    ];
    for (file, read, why) in reads {
        let h = keeping_extras();
        let listing = fs::read_to_string(h.tools().join("packets.csv")).unwrap();
        let first: String = listing.lines().take(6).map(|line| format!("{line}\n")).collect();
        fs::write(h.tools().join("cut-short.csv"), first).unwrap();
        next_listing(&h, file, read);
        let id = run_job(&h, "tok0", DISC);
        let said = second_is_left_out(&h, &id);
        assert!(said.contains(why), "{file}: {said}");
        assert!(!h.job_dir(&id).join(EXTRAS[1]).join("copy-check.json").exists(), "{file}");
    }
}

/// FM-R16: nothing but FFmpeg's line shows a hole in a rip whose header lacks MakeMKV's numbers. The film's sentence
/// speaks of Retry too, which is not for an extra: the job is filed, and only the extra is missing.
#[test]
fn a_hole_in_an_extra_s_rip_without_makemkvs_numbers_leaves_it_out() {
    let h = keeping_extras();
    let hole = "invalid as first byte of an EBML number";
    let report = fs::read_to_string(h.tools().join("copy-report-short.txt")).unwrap();
    let report = format!("[matroska,webm @ 0x1] [error] 0x00 at pos 123456 (0x1e240) {hole}\n{report}");
    fs::write(h.tools().join("hole.txt"), report).unwrap();
    first_remux(&h, EXTRAS[1], |remux| remux["stderr"] = json!("hole.txt"));
    let id = run_job(&h, "tok0", DISC);
    let said = format!(
        "ffmpeg could not read a part of the rip ({hole}), and the rip's header lacks MakeMKV's numbers, which would \
         show what is missing. The disc has to be ripped again"
    );
    assert_eq!(second_is_left_out(&h, &id), said);
    assert!(!h.job_dir(&id).join(EXTRAS[1]).join("copy-check.json").exists(), "nothing was compared");
}

/// The files that the check of the second extra reads, each with the needles of its run: the new file's header, a piece
/// of the rip and one of the new file.
const CHECK_RUNS: [[&str; 2]; 3] = [
    ["stream_disposition", "t02-00902.mkv.partial"],
    ["-show_data_hash", "title_t02.mkv"],
    ["-show_data_hash", "t02-00902.mkv.partial"],
];

/// Makes the first run with the needles `run`, one of `CHECK_RUNS`, go as `change` says.
fn check_goes_as(h: &Harness, run: [&str; 2], change: impl FnOnce(&mut Value)) {
    match run {
        ["-show_data_hash", file] => next_listing(h, file, change),
        header => first_answer(h, "ffprobe-files.json", &header, change),
    }
}

/// A job whose second extra is being checked, in the run with the needles `run`, which hangs: the job's ID, once that
/// run has taken the answer that makes it hang. A restart before that would leave the answer to the next engine's run.
fn hanging_in_the_second_extra_s_check(h: &Harness, run: [&str; 2]) -> String {
    hold_without_watchdogs(h);
    check_goes_as(h, run, |answer| answer["hang_after_line"] = json!(0));
    h.insert("tok0", DISC);
    common::wait_answered(h, "ffprobe-files", &common::answer_place(h, "ffprobe-files", &run));
    job_of(h, DISC)
}

/// FM-R31, KP6-R7: the cancel ends the run, and what the run says then is not why the extra is left out.
#[test]
fn a_cancel_in_an_extra_s_check_leaves_it_out() {
    for run in CHECK_RUNS {
        let h = keeping_extras();
        let id = hanging_in_the_second_extra_s_check(&h, run);
        let mut c = Client::open(&h);
        c.snapshot();
        assert_eq!(c.ok("cancel", json!({"job": id})), Value::Null);
        assert_eq!(h.state_of(&id), "Filed", "{run:?}: {:?}", h.record(&id).message);
        h.settle();
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING]), "{run:?}");
        recorded(&h, &id, FOLDER, [Some(MAKING), None, None]);
        let stopped = [EXTRAS[1], EXTRAS[2]].map(|key| format!("{key}: left out: it was stopped"));
        assert_eq!(notes(&h, &id), stopped, "{run:?}");
        assert!(!partial_of(&h, &id, EXTRAS[1]).exists(), "{run:?}");
        assert_eq!(remuxes(&h), [1, 1, 1, 0], "{run:?}");
    }
}

/// What was not checked to its end is not filed: the extra is made and checked again.
#[test]
fn a_stop_or_a_lost_share_in_an_extra_s_check_checks_it_again() {
    for run in CHECK_RUNS {
        let h = keeping_extras();
        let id = hanging_in_the_second_extra_s_check(&h, run);
        h.restart();
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]), "{run:?}");
        assert_eq!((remuxes(&h), notes(&h, &id)), ([1, 1, 2, 1], vec![]), "{run:?}");

        // Either share holds the job, whichever of the two files was being read.
        let h = keeping_extras();
        check_goes_as(&h, run, |answer| answer["exit_code"] = json!(1));
        let root = if run[1] == "title_t02.mkv" { h.staging() } else { h.library() }.to_str().unwrap().to_string();
        let lost = lose_at_spawn(&h, &run);
        h.insert("tok0", DISC);
        h.deliver();
        lost.lose(&h, &root);
        let id = job_of(&h, DISC);
        h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
        h.settle();
        let message = h.record(&id).message.unwrap_or_default();
        assert!(message.starts_with("t02-00902: ") && message.contains(&root), "{run:?}: {message}");
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING]), "{run:?}");
        h.shares().set_reach(&root, Reach::Reachable);
        h.timers().fire_lasting(SHARE_CHECK_MINUTES);
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]), "{run:?}");
        assert_eq!((remuxes(&h), notes(&h, &id)), ([1, 1, 2, 1], vec![]), "{run:?}");
    }
}

/// FM-R33: an extra without pictures, as a song or an interview on the radio, has no times to find a piece by. Its two
/// files are compared whole, however long it is, and a packet of it needs no time.
#[test]
fn an_extra_of_sound_alone_is_checked_and_filed() {
    let h = keeping_extras();
    let scan = fs::read_to_string(h.tools().join("scan.txt")).unwrap();
    let sound: String = scan
        .lines()
        .filter(|line| !line.starts_with("SINFO:3,0,"))
        .map(|line| format!("{line}\n").replacen("SINFO:3,1,", "SINFO:3,0,", 1))
        .collect();
    put(&h.tools().join("scan.txt"), sound.as_bytes());
    for name in ["header-03.json", "header-partial-03.json"] {
        let mut header: Value = serde_json::from_slice(&fs::read(h.tools().join(name)).unwrap()).unwrap();
        let streams = header["streams"].as_array_mut().unwrap();
        streams.remove(0);
        streams[0]["index"] = json!(0);
        put(&h.tools().join(name), &serde_json::to_vec(&header).unwrap());
    }
    fs::write(h.tools().join("sound-report.txt"), copy_report(&[(2, 8000)], &[0])).unwrap();
    change_answer(&h, "ffmpeg-files.json", &remux_of(EXTRAS[2]), |remux| remux["stderr"] = json!("sound-report.txt"));
    fs::write(h.tools().join("sound.csv"), "0,N/A,N/A,40,4000,K__,murmur3:1\n".repeat(2)).unwrap();
    for file in ["title_t03.mkv", "t03-00903.mkv.partial"] {
        next_listing(&h, file, |listing| listing["stdout"] = json!("sound.csv"));
    }
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]), "{:?}", notes(&h, &id));
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    let folder = h.job_dir(&id).join(EXTRAS[2]);
    let check: Value = serde_json::from_slice(&fs::read(folder.join("copy-check.json")).unwrap()).unwrap();
    let track = json!({"rip": 0, "file": 0, "packets": 2, "bytes": 8000});
    assert_eq!(check, json!({"tracks": [track], "pieces": 1, "differences": []}));
    let of_it = |spawn: &Spawn| spawn.args.iter().any(|arg| arg.contains(EXTRAS[2]));
    let listed: Vec<Spawn> = pieces_listed(&h).into_iter().filter(of_it).collect();
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(listed.iter().all(|spawn| !spawn.args.iter().any(|arg| arg == "-read_intervals")), "{listed:?}");
}

/// The rip of title 2 has 400 bytes, so its new file needs 420, where 100 are free. The others need 17 each.
#[test]
fn an_extra_without_room_in_the_library_is_left_out() {
    let h = keeping_extras();
    put(&h.tools().join("larger.mkv"), &[7; 400]);
    change_answer(&h, "makemkvcon64.json", &["mkv", "disc:0", EXTRAS[1]], |rip| {
        rip["creates"][0]["copy_from"] = json!("larger.mkv");
    });
    let film = ProbeHold::on(&h, &remux_of(FILM));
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
    h.on_spawn(&remux_of(EXTRAS[0]), move || fs::rename(&old, &new).unwrap());
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), [format!("Watched already/{FOLDER} - 1080p.mkv")].into());
    assert!(!h.library().join(FOLDER).exists());
    let notes = notes(&h, &id);
    assert_eq!(notes.len(), 3, "{notes:?}");
    for (note, key) in notes.iter().zip(EXTRAS) {
        assert!(note.starts_with(&format!("{key}: left out: ")) && note.contains(FOLDER), "{note}");
    }
    // The folder is looked for before each remux too.
    assert_eq!(remuxes(&h), [1, 1, 0, 0]);
}

/// Review Focus 2: a file that is not this extra keeps its name and its bytes, also one that `ffprobe` cannot read,
/// which ends by itself then and says why (FM-R27).
#[test]
fn an_extra_never_replaces_a_file_it_finds() {
    let longer = |header: &mut Value| header["stdout"] = json!("header-partial-01.json");
    let unreadable = |header: &mut Value| {
        header["stderr"] = json!("header-error.txt");
        header["exit_code"] = json!(1);
    };
    let finds: [&dyn Fn(&mut Value); 2] = [&longer, &unreadable];
    for find in finds {
        let h = keeping_extras();
        put(&h.tools().join("header-error.txt"), b"[error] Teaser.mkv: Invalid data found when processing input\n");
        header_answer(&h, "Teaser.mkv", find);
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
        assert!(h.job_dir(&id).join(EXTRAS[1]).join("found-header.json").is_file());
    }
}

#[test]
fn a_name_taken_while_filing_gives_the_next_one() {
    for times in [1, 3] {
        let h = keeping_extras();
        // Another length than the teaser's, so what stands there is not this extra.
        header_answer(&h, "Teaser.mkv", |header| header["stdout"] = json!("header-partial-01.json"));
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
        let is_look = |args: &[String]| args.last().is_some_and(|file| file.ends_with("Teaser.mkv"));
        assert_eq!(h.spawns().iter().filter(|spawn| is_look(&spawn.args)).count(), 1, "one look at each file");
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

/// KP6-E15, FM-R27: a file that is not read in time could be this extra, so there is no second one beside it. The
/// second run ends as one that Windows has killed does, with the code 1 and without a word. The third one was read to a
/// place where the share gave an error, and `ffprobe` ends with the code 0 then.
#[test]
fn an_extra_is_left_out_when_a_found_file_is_not_read_in_time() {
    let hangs = |header: &mut Value| header["hang_after_line"] = json!(0);
    let killed = |header: &mut Value| header["exit_code"] = json!(1);
    let cut_short = |header: &mut Value| header["stderr"] = json!("read-error.txt");
    let runs: [(&dyn Fn(&mut Value), &str); 3] =
        [(&hangs, "did not finish within"), (&killed, "exited with code 1"), (&cut_short, "Read error")];
    for (run, says) in runs {
        let h = keeping_extras();
        h.set_limits(limits(|limits| limits.header = Duration::from_secs(2) * ci_factor()));
        h.restart();
        put(&h.tools().join("read-error.txt"), b"[matroska,webm @ 0x1] [error] Read error\n");
        header_answer(&h, "Teaser.mkv", run);
        let theirs = h.library().join(FOLDER).join(TEASER);
        fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        fs::write(&theirs, THEIRS).unwrap();
        let id = run_job(&h, "tok0", DISC);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
        recorded(&h, &id, FOLDER, [Some(MAKING), None, Some(UNNAMED)]);
        let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
        assert!(note.starts_with("t02-00902: left out: ") && note.contains("Teaser.mkv"), "{note}");
        assert!(note.contains(says), "{note}");
    }
}

/// What was read of a file says nothing of the one that took its place: here somebody puts this very extra there, while
/// the extra is about to get the next name. A file of another size is another one, and so is one of another time.
#[test]
fn a_file_that_was_replaced_is_read_again() {
    for of_another_size in [false, true] {
        let h = keeping_extras();
        let header = |file: &'static str| move |answer: &mut Value| answer["stdout"] = json!(file);
        header_answer(&h, "Teaser.mkv", header("header-partial-01.json"));
        let theirs = h.library().join(FOLDER).join(TEASER);
        fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        fs::write(&theirs, THEIRS).unwrap();
        let written = fs::metadata(&theirs).unwrap().modified().unwrap();
        let rename = hold_the_rename(&h, "Teaser (2)", |_| None);
        h.insert("tok0", DISC);
        h.deliver();
        rename.wait_reached();
        header_answer(&h, "Teaser.mkv", header("header-partial-02.json"));
        let (bytes, at) = match of_another_size {
            true => (&THEIRS[1..], written),
            false => (THEIRS, written + Duration::from_secs(60)),
        };
        fs::write(&theirs, bytes).unwrap();
        fs::File::options().write(true).open(&theirs).unwrap().set_modified(at).unwrap();
        let second = "Trailers/Teaser (2).mkv";
        fs::write(h.library().join(FOLDER).join(second), THEIRS).unwrap();
        rename.go.send(()).unwrap();
        let id = job_of(&h, DISC);
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, second, UNNAMED]), "{of_another_size}");
        recorded(&h, &id, FOLDER, [Some(MAKING), None, Some(UNNAMED)]);
        let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
        let shown = note.strip_prefix("t02-00902: left out: ").and_then(|rest| rest.strip_suffix(THERE));
        // Compared as paths, since on Windows the note has other separators than TEASER.
        assert_eq!(shown.map(Path::new), Some(theirs.as_path()), "{note}");
    }
}

/// The folder that was made for an extra does not stay behind when its file could not be put there.
#[test]
fn a_folder_made_for_an_extra_that_was_not_placed_goes_again() {
    let h = keeping_extras();
    let refused = |to: &Path| to.to_string_lossy().contains("Teaser").then(|| Err(io::Error::other("refused")));
    h.file_rename_with(move |_, to| refused(to));
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, UNNAMED]));
    assert!(!h.library().join(FOLDER).join("Trailers").exists());
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t02-00902: left out: ") && note.contains("could not be renamed to"), "{note}");
}

/// An old partial file takes no room from the new one.
#[test]
fn an_old_partial_file_goes_before_the_room_is_asked_for() {
    let h = keeping_extras();
    let id = stopped_before_the_filing(&h);
    let partial = partial_of(&h, &id, EXTRAS[1]);
    fs::write(&partial, b"half of it").unwrap();
    // The last thing before it is that a file with the extra's name is read.
    let theirs = h.library().join(FOLDER).join(TEASER);
    fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    fs::write(&theirs, THEIRS).unwrap();
    header_answer(&h, "Teaser.mkv", |header| header["stdout"] = json!("header-partial-01.json"));
    let found = ProbeHold::on(&h, &["stream_disposition", "Teaser.mkv"]);
    h.restart();
    assert!(found.wait_reached(), "the file was never read");
    assert!(partial.exists());
    let library = h.library().to_str().unwrap().to_string();
    let (asked, gate) = (h.shares().free_reads(&library), h.shares().stall(&library));
    found.release();
    h.wait("the room is asked for", |h| h.shares().free_reads(&library) > asked);
    assert!(!partial.exists());
    gate.release();
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
}

/// The room of an extra is promised to it only until it is filed. A second job needs all that is free: 4096 bytes for
/// its film, and a twentieth more.
#[test]
fn the_room_of_a_filed_extra_is_free_again() {
    let h = keeping_extras();
    let first = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &first);
    h.shares().set_free(h.library().to_str().unwrap(), 4301);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    let second = first.replace("-1", "-2");
    let ended = |h: &Harness| ["AwaitingSpace", "NeedsReview"].contains(&logged_state(h, &second).as_str());
    h.wait("the second job is held", |h| h.job_ids().contains(&second) && ended(h));
    h.settle();
    assert_eq!(h.state_of(&second), "NeedsReview", "{:?}", h.record(&second).message);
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

/// KP6-E22: TheDiscDB did not answer before the rips, so the plan has no name for an extra. The job waits for the
/// answer before it decides, and then has the kinds and the names, as with an answer that came in time.
#[test]
fn an_answer_that_comes_after_the_rips_names_the_extras() {
    let h = keeping_extras();
    let url = dischash_url(&h.fingerprint(DISC));
    let answer = fs::read(h.tools().join("thediscdb-extras.json")).unwrap();
    h.http().fail(&url, TransportError::Timeout);
    h.http().answer(&url, 200, &answer);
    // The scenario's own answer is served first.
    h.http().get(&url, &[]).expect("the scenario answers its disc");
    h.scan_waits_for_lookups(false);
    let rip = ProbeHold::on(&h, &["mkv", "disc:0", EXTRAS[0]]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(rip.wait_reached(), "the first extra's rip never started");
    let id = job_of(&h, DISC);
    let early = h.record(&id).plan.unwrap();
    assert!(early.identity.lookup_pending);
    assert_eq!(early.extras().map(|extra| extra.role.clone()).collect::<Vec<_>>(), vec![nameless(); 3]);
    rip.release();
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    let keys = |plan: &Plan| plan.titles.iter().map(|title| title.key.clone()).collect::<Vec<_>>();
    assert_eq!(keys(&h.record(&id).plan.unwrap()), keys(&early));
}

/// The same when the engine was restarted while the job waited for the answer.
#[test]
fn a_job_restarted_while_it_waits_for_thediscdb_names_its_extras_when_it_answers() {
    let h = keeping_extras();
    let url = dischash_url(&h.fingerprint(DISC));
    let answer = fs::read(h.tools().join("thediscdb-extras.json")).unwrap();
    // The scenario's own answer is served first, and then the failure for as long as nothing is added.
    h.http().fail(&url, TransportError::Timeout);
    h.http().get(&url, &[]).expect("the scenario answers its disc");
    h.scan_waits_for_lookups(false);
    h.insert("tok0", DISC);
    h.deliver();
    let id = job_of(&h, DISC);
    h.wait("the wait for TheDiscDB", |h| logged_state(h, &id) == "AwaitingLookup");
    h.settle();
    let waiting = h.record(&id).plan.unwrap();
    assert!(waiting.identity.lookup_pending);
    assert_eq!(waiting.extras().map(|extra| extra.role.clone()).collect::<Vec<_>>(), vec![nameless(); 3]);
    h.restart();
    h.http().answer(&url, 200, &answer);
    h.fire_timers();
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
}

/// An extra of which nothing is known.
fn nameless() -> PlannedRole {
    PlannedRole::Extra { kind: ExtraKind::Other, name: None }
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
    first_remux(&h, EXTRAS[1], |remux| remux["exit_code"] = json!(1));
    let library = h.library().to_str().unwrap().to_string();
    let lost = lose_at_spawn(&h, &remux_of(EXTRAS[1]));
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
    let id = stopped_before_the_filing(&h);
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
    let id = stopped_before_the_filing(&h);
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

/// The same with a cancel before its turn: its file is in the library, so the record has it.
#[test]
fn a_cancel_leaves_out_no_extra_that_was_placed_before_the_stop() {
    let h = keeping_extras();
    hold_without_watchdogs(&h);
    hang_the_first_remux(&h, EXTRAS[0]);
    let id = stopped_before_the_filing(&h);
    let placed = h.library().join(FOLDER).join(TEASER);
    about_to_be_placed(&h, &id, EXTRAS[1], &placed, b"placed before the stop");
    h.restart();
    h.wait("the first extra's partial file", |h| partial_of(h, &id, EXTRAS[0]).is_file());
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("cancel", json!({"job": id})), Value::Null);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[TEASER]));
    recorded(&h, &id, FOLDER, [None, Some(TEASER), None]);
    assert_eq!(notes(&h, &id), [EXTRAS[0], EXTRAS[2]].map(|key| format!("{key}: left out: it was stopped")));
}

/// Whether the extra was placed before the stop cannot be seen, so it is not filed a second time. A folder that is a
/// link to itself stands for one that cannot be read.
#[cfg(unix)]
#[test]
fn an_extra_that_may_be_placed_already_is_not_filed_again() {
    let h = keeping_extras();
    let id = stopped_before_the_filing(&h);
    let placed = h.library().join(FOLDER).join(MAKING);
    about_to_be_placed(&h, &id, EXTRAS[0], &placed, b"placed before the stop");
    let entry = filing(&h, &id)[EXTRAS[0]].clone();
    let folder = placed.parent().unwrap();
    fs::remove_dir_all(folder).unwrap();
    std::os::unix::fs::symlink(folder, folder).unwrap();
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    recorded(&h, &id, FOLDER, [None, Some(TEASER), Some(UNNAMED)]);
    assert_eq!(remuxes(&h), [1, 0, 1, 1]);
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with(&format!("t01-00901: left out: {}: ", placed.display())), "{note}");
    assert_eq!(filing(&h, &id)[EXTRAS[0]], entry);
    fs::remove_file(folder).unwrap();
}

/// A share that has just gone says of every file that it is not there, so it is asked again before the entry goes.
#[test]
fn a_share_lost_while_an_entry_is_read_files_the_extra_once() {
    let h = keeping_extras();
    let id = stopped_before_the_filing(&h);
    let placed = h.library().join(FOLDER).join(TEASER);
    about_to_be_placed(&h, &id, EXTRAS[1], &placed, b"placed before the stop");
    let check = ProbeHold::on(&h, &["stream_disposition", "t01-00901.mkv.partial"]);
    h.restart();
    assert!(check.wait_reached(), "the first extra was never checked");
    // The share answers once more, when the second extra's turn comes, and then no longer.
    let library = h.library().to_str().unwrap().to_string();
    h.shares().set_reach_after(&library, 1, Reach::Unreachable("gone".to_string()));
    let aside = h.staging().join("placed.mkv");
    fs::rename(&placed, &aside).unwrap();
    check.release();
    h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert_eq!(filing(&h, &id)[EXTRAS[1]]["mtime_unix"], json!(0));
    fs::rename(&aside, &placed).unwrap();
    h.shares().set_reach(&library, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    assert_eq!(fs::read(&placed).unwrap(), b"placed before the stop");
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    assert_eq!((remuxes(&h), notes(&h, &id)), ([1, 1, 0, 1], vec![]));
}

/// The film and the extras are filed as without the file, each once.
#[test]
fn a_filing_json_that_cannot_be_read_counts_as_absent() {
    let h = keeping_extras();
    let id = stopped_before_the_filing(&h);
    put(&h.job_dir(&id).join("filing.json"), b"{");
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    film_is_filed(&h, &id);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    assert_eq!((remuxes(&h), notes(&h, &id)), ([1, 1, 1, 1], vec![]));
    let log = job_log(&h, &id);
    let said = |line: &&str| line.contains("filing.json: ") && line.ends_with("; it counts as absent");
    assert_eq!(log.lines().filter(said).count(), 1, "{log}");
}

/// Without `filing.json` a stop could file an extra twice, so none is filed. A folder of that name keeps it from being
/// written.
#[test]
fn an_extra_is_left_out_when_filing_json_cannot_be_written() {
    let h = keeping_extras();
    let id = stopped_before_the_filing(&h);
    fs::create_dir(h.job_dir(&id).join("filing.json")).unwrap();
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[]));
    assert!(title(&h.record(&id), FILM).filed.is_some());
    assert_eq!(remuxes(&h), [1, 0, 0, 0]);
    let said = notes(&h, &id);
    assert_eq!(said.len(), 3, "{said:?}");
    for (note, key) in said.iter().zip(EXTRAS) {
        assert!(note.starts_with(&format!("{key}: left out: ")) && note.contains("filing.json: "), "{note}");
    }

    // Only while the first extra is about to be placed: the next one's file says nothing of it.
    let h = keeping_extras();
    let id = stopped_before_the_filing(&h);
    let path = h.job_dir(&id).join("filing.json");
    let (closed, open) = (path.clone(), path);
    h.on_spawn(&["stream_disposition", "t01-00901.mkv.partial"], move || {
        fs::remove_file(&closed).unwrap();
        fs::create_dir(&closed).unwrap();
    });
    h.on_spawn(&remux_of(EXTRAS[1]), move || fs::remove_dir(&open).unwrap());
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[TEASER, UNNAMED]));
    let kept: Vec<String> = filing(&h, &id).as_object().unwrap().keys().cloned().collect();
    assert_eq!(kept, [FILM, EXTRAS[1], EXTRAS[2]]);
}

/// The rename was done, and the share was gone before it could say so.
#[test]
fn a_share_lost_at_the_rename_files_the_extra_once() {
    let h = keeping_extras();
    let aside = h.staging().join("renamed.mkv");
    let to = aside.clone();
    let rename = hold_the_rename(&h, "Teaser", move |from| {
        fs::rename(from, &to).unwrap();
        Some(Err(io::Error::other("the network name is no longer available")))
    });
    h.insert("tok0", DISC);
    h.deliver();
    rename.wait_reached();
    let library = h.library().to_str().unwrap().to_string();
    h.shares().set_reach(&library, Reach::Unreachable("gone".to_string()));
    rename.go.send(()).unwrap();
    let id = job_of(&h, DISC);
    h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert_eq!(filing(&h, &id)[EXTRAS[1]]["mtime_unix"], json!(0));
    let placed = h.library().join(FOLDER).join(TEASER);
    fs::create_dir_all(placed.parent().unwrap()).unwrap();
    fs::rename(&aside, &placed).unwrap();
    h.shares().set_reach(&library, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), Some(UNNAMED)]);
    assert_eq!((remuxes(&h), notes(&h, &id)), ([1, 1, 1, 1], vec![]));
}

/// A program that is gone once the film is filed holds the job for no extra, and nothing is copied that could not be
/// checked then. When an older engine has ripped the extras, a half header that it left goes before `ffprobe` is looked
/// for. Once the program is back, filing the job again brings the extras.
#[test]
fn without_a_tool_the_extras_are_left_out() {
    for (tool, old_job) in [("ffmpeg", false), ("ffprobe", false), ("ffprobe", true)] {
        let h = keeping_extras();
        let program = h.tools().join(format!("{tool}{}", std::env::consts::EXE_SUFFIX));
        let gone = program.with_extension("gone");
        let job = h.job_dir(&job_of(&h, DISC));
        h.file_rename_with({
            let (program, gone) = (program.clone(), gone.clone());
            move |_, _| {
                fs::rename(&program, &gone).unwrap();
                if old_job {
                    EXTRAS.iter().for_each(|key| swap_header_in(&job.join(key)));
                    fs::write(job.join(EXTRAS[1]).join("header.json"), "{ \"streams\": [").unwrap();
                }
                None
            }
        });
        let id = run_job(&h, "tok0", DISC);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
        assert_eq!(in_library(&h), beside(FOLDER, &[]), "{tool}");
        assert_eq!(notes(&h, &id), EXTRAS.map(|key| format!("{key}: left out: {tool} was not found")));
        assert_eq!(remuxes(&h), [1, 0, 0, 0], "{tool}");
        let header = h.job_dir(&id).join(EXTRAS[1]).join("header.json");
        assert_eq!(header.exists(), !old_job, "{tool}");

        h.file_rename_with(|_, _| None);
        fs::rename(&gone, &program).unwrap();
        review(&h, &id, "refinalise", another_film(&h));
        assert_eq!(refiling_end(&h, &id, 1), "Filed", "{tool}: {:?}", h.record(&id).message);
        h.settle();
        assert_eq!(in_library(&h), beside(ANOTHER_FOLDER, &ALL_AGAIN), "{tool}");
        assert_eq!((remuxes(&h), notes(&h, &id)), ([2, 1, 1, 1], vec![]), "{tool}");
    }
}

/// FM-R3, FM-R28: an older engine has ripped the job, and `mkvmerge` has made the file of its third extra, which has no
/// name, for an older job of the disc. It calls the sound track "AC-3 Dolby Surround EX", where `ffprobe` says AC-3.
/// `ffprobe` reads the rip again and the library's file, with the numbers that `mkvmerge` writes into one, or the extra
/// would be filed a second time.
#[test]
fn an_old_job_s_extra_is_not_filed_twice() {
    let h = keeping_extras();
    let change = |name: &str, of_old: &[(&str, &str)]| {
        let mut text = fs::read_to_string(h.tools().join(name)).unwrap();
        for (old, new) in of_old {
            assert!(text.contains(old), "{name}: {old}");
            text = text.replace(old, new);
        }
        fs::write(h.tools().join(name), text).unwrap();
    };
    let sound = |field: &str, value: &str| format!(r#"SINFO:3,1,{field},0,"{value}""#);
    let of_dts = [sound("5", "A_DTS"), sound("6", "DTS-HD MA"), sound("7", "DTS-HD Master Audio")];
    let of_ac3 = [sound("5", "A_AC3"), sound("6", "DD"), sound("7", "Dolby Digital")];
    let fields: Vec<(&str, &str)> = of_dts.iter().map(String::as_str).zip(of_ac3.iter().map(String::as_str)).collect();
    change("scan.txt", &fields);
    change("header-03.json", &[(r#""codec_name":"dts","profile":"DTS-HD MA""#, r#""codec_name":"ac3""#)]);
    let numbers = r#""tags":{"DURATION":"00:05:00.032000000","NUMBER_OF_FRAMES":"9376","language":"eng""#;
    let of_the_library = [
        (r#""codec_name":"dts","profile":"DTS-HD MA""#, r#""codec_name":"ac3""#),
        (r#""tags":{"language":"eng""#, numbers),
        ("300.000000", "300.032000"),
    ];
    change("header-partial-03.json", &of_the_library);

    let id = stopped_before_the_filing(&h);
    let folder = h.job_dir(&id).join(EXTRAS[2]);
    swap_header_in(&folder);
    let old = fs::read_to_string(folder.join("mkvmerge.json")).unwrap();
    assert!(old.contains(r#""AC-3""#), "{old}");
    put(&folder.join("mkvmerge.json"), old.replace(r#""AC-3""#, r#""AC-3 Dolby Surround EX""#).as_bytes());
    let theirs = h.library().join(FOLDER).join(UNNAMED);
    fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    fs::write(&theirs, THEIRS).unwrap();
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    assert_eq!(fs::read(&theirs).unwrap(), THEIRS);
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), None]);
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t03-00903: left out: ") && note.ends_with(THERE), "{note}");
    assert_eq!(remuxes(&h), [1, 1, 1, 0]);
    assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1], EXTRAS[2]]);
}

/// FM-R28, FM-R31: an extra that an older engine ripped and that cannot be read now is left out as one whose copy
/// fails. The rips are read before the first extra is filed, since they may repeat each other, so a cancel meanwhile
/// leaves out every extra. In both cases no half header stays, which would be taken for the rip's from then on.
#[test]
fn an_old_extra_that_cannot_be_read_is_left_out() {
    for cancelled in [false, true] {
        let h = keeping_extras();
        hold_without_watchdogs(&h);
        let id = stopped_before_the_filing(&h);
        let folder = h.job_dir(&id).join(EXTRAS[1]);
        swap_header_in(&folder);
        header_answer(&h, "title_t02.mkv", |header| match cancelled {
            true => header["hang_after_line"] = json!(0),
            false => header["exit_code"] = json!(1),
        });
        h.restart();
        if cancelled {
            // The first run was the check of the rip.
            let read = |spawn: &Spawn| {
                let holds = |needle: &str| spawn.args.iter().any(|arg| arg.contains(needle));
                holds("stream_disposition") && holds("title_t02.mkv")
            };
            h.wait("the rip is read again", |h| h.spawns().iter().filter(|spawn| read(spawn)).count() == 2);
            let mut c = Client::open(&h);
            c.snapshot();
            assert_eq!(c.ok("cancel", json!({"job": id})), Value::Null);
        }
        wait_filed(&h, &id);
        h.settle();
        let (left, why): (&[&str], &str) = match cancelled {
            true => (&EXTRAS, "it was stopped"),
            false => (&EXTRAS[1..2], "the rip: ffprobe exited with code 1"),
        };
        let said: Vec<String> = left.iter().map(|key| format!("{key}: left out: {why}")).collect();
        assert_eq!(notes(&h, &id), said);
        let there: &[&str] = if cancelled { &[] } else { &[MAKING, UNNAMED] };
        assert_eq!(in_library(&h), beside(FOLDER, there));
        assert!(!folder.join("header.json").exists() && folder.join("mkvmerge.json").is_file(), "{cancelled}");
    }
}

/// FM-R28: a share that is lost while the header of an old job's extra is read holds the job, and an engine that stops
/// meanwhile reads it again. Either way every extra is filed in the end, and only once.
#[test]
fn an_old_extra_is_read_again_after_a_lost_share_or_a_stop() {
    for stopped in [false, true] {
        let h = keeping_extras();
        hold_without_watchdogs(&h);
        let id = stopped_before_the_filing(&h);
        let folder = h.job_dir(&id).join(EXTRAS[1]);
        swap_header_in(&folder);
        fs::remove_file(h.tools().join("ffprobe-files.calls.json")).unwrap();
        let needles = ["stream_disposition", "title_t02.mkv"];
        first_answer(&h, "ffprobe-files.json", &needles, |header| match stopped {
            true => header["hang_after_line"] = json!(0),
            false => header["exit_code"] = json!(1),
        });
        if stopped {
            h.restart();
            common::wait_answered(&h, "ffprobe-files", &common::answer_place(&h, "ffprobe-files", &needles));
            h.restart();
        } else {
            let staging = h.staging().to_str().unwrap().to_string();
            let lost = lose_at_spawn(&h, &needles);
            h.restart();
            lost.lose(&h, &staging);
            h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
            h.settle();
            let message = h.record(&id).message.unwrap_or_default();
            assert!(message.starts_with("t02-00902: ") && message.contains(&staging), "{message}");
            assert!(!folder.join("header.json").exists());
            assert_eq!(in_library(&h), beside(FOLDER, &[]));
            h.shares().set_reach(&staging, Reach::Reachable);
            h.timers().fire_lasting(SHARE_CHECK_MINUTES);
        }
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]), "{stopped}");
        assert_eq!((remuxes(&h), notes(&h, &id)), ([1, 1, 1, 1], vec![]), "{stopped}");
        assert!(folder.join("header.json").is_file(), "{stopped}");
    }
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
    let rename = hold_the_rename(&h, "1080p", |_| None);
    h.insert("tok0", DISC);
    h.deliver();
    rename.wait_reached();
    let id = job_of(&h, DISC);
    rename.cancel(&h, &id);
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    assert_eq!(record.message.as_deref(), Some(CANCELLED));
    assert!(EXTRAS.iter().all(|key| title(&record, key).filed.is_none()));
    assert_eq!(remuxes(&h), [1, 0, 0, 0]);
}

/// What is in the library is in the record, whenever the cancel comes.
#[test]
fn a_cancel_while_an_extra_is_placed_records_it() {
    let h = keeping_extras();
    let rename = hold_the_rename(&h, "Teaser", |_| None);
    h.insert("tok0", DISC);
    h.deliver();
    rename.wait_reached();
    let id = job_of(&h, DISC);
    rename.cancel(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER]));
    recorded(&h, &id, FOLDER, [Some(MAKING), Some(TEASER), None]);
    assert_eq!(notes(&h, &id), ["t03-00903: left out: it was stopped"]);

    // The share goes at the same time, so the new file cannot be read. The film is filed all the same.
    let h = keeping_extras();
    let rename = hold_the_rename(&h, "Teaser", |_| Some(Ok(())));
    h.insert("tok0", DISC);
    h.deliver();
    rename.wait_reached();
    let id = job_of(&h, DISC);
    h.shares().set_reach(h.library().to_str().unwrap(), Reach::Unreachable("gone".to_string()));
    rename.cancel(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    recorded(&h, &id, FOLDER, [Some(MAKING), None, None]);
    assert!(title(&h.record(&id), FILM).filed.is_some());
    assert_eq!(notes(&h, &id), [EXTRAS[1], EXTRAS[2]].map(|key| format!("{key}: left out: it was stopped")));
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

/// Asks for the job `id` to be filed again with `overrides` while the ripped file of an extra, in `folder` of the job's
/// staging folder, is gone. That is refused: the job stays filed as it was, and nothing of the answers is kept.
fn is_refused_without_its_rip(h: &Harness, id: &str, folder: &str, overrides: Value) {
    let folder = folder.split('/').fold(h.staging().join(id), |path, part| path.join(part));
    fs::remove_dir_all(&folder).unwrap();
    let answers = || fs::read(h.job_dir(id).join("review.json")).ok();
    let before = (h.record(id), files_under(h.library()), files_under(&h.shows()), answers());
    let mut c = Client::open(h);
    c.snapshot();
    let request = json!({"job": id, "action": "refinalise", "overrides": overrides});
    let refused = c.err("review_action", request);
    let said = format!(
        "job {id}'s rip is not on the staging share ({} holds no ripped file): to change the job, rip the disc again \
         (rip-again)",
        folder.display()
    );
    assert_eq!(refused, said);
    h.settle();
    assert_eq!((h.record(id), files_under(h.library()), files_under(&h.shows()), answers()), before);
    assert_eq!(h.state_of(id), "Filed");
}

/// The final review's C2: the film is filed again without an extra whose rip is gone, but an answer that makes that
/// extra the film, a version of it or an episode needs the rip.
#[test]
fn an_extra_whose_rip_is_gone_cannot_be_named_the_film_or_an_episode() {
    let h = copied_whole(held_after_its_copy(), "1:50:00", &[0, 1, 2, 3, 4]);
    let id = filed_after_its_copy(&h);
    let long = format!("extract/{}", key_of(&h, &id, 4));
    let the_film = json!([an_extra(0), {"title": 4, "role": "feature"}]);
    is_refused_without_its_rip(&h, &id, &long, json!({ "titles": the_film }));
    fs::create_dir(h.staging().join(&id).join("extract").join(key_of(&h, &id, 4))).unwrap();
    let a_version = json!([{"title": 0, "role": "feature"}, {"title": 4, "role": "cut", "edition": "Extended Cut"}]);
    is_refused_without_its_rip(&h, &id, &long, json!({ "titles": a_version }));
    // An answer that makes it neither needs no rip.
    let dropped = json!([{"title": 0, "role": "feature"}, not_wanted(4)]);
    review(&h, &id, "refinalise", json!({ "titles": dropped }));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);

    let h = a_show_with_extras();
    let id = run_job(&h, "tok0", DISC);
    let titles = json!([episodes(0, 1, &[1]), episodes(1, 1, &[2, 3]), episodes(2, 1, &[4]), episodes(4, 1, &[5]),
                        an_extra(5), an_extra(6)]);
    is_refused_without_its_rip(&h, &id, "rip/t03-00810", json!({ "titles": titles }));
}

/// Another movie and an extra without a rip that is named the movie, in the same answers: refused also here, where the
/// other movie's record is fetched first, and the job stays filed as it was.
#[test]
fn another_movie_and_an_extra_without_its_rip_are_refused_together() {
    let h = copied_whole(held_after_its_copy(), "1:50:00", &[0, 1, 2, 3, 4]);
    let id = filed_after_its_copy(&h);
    let long = format!("extract/{}", key_of(&h, &id, 4));
    let mut answers = another_film(&h);
    answers["titles"] = json!([an_extra(0), {"title": 4, "role": "feature"}]);
    is_refused_without_its_rip(&h, &id, &long, answers);
}

/// The final review's Cm1: a file of an extra that stayed in the earlier film's folder says nothing about where the
/// job's film was filed before. So an entry of folders.json that the user removed meanwhile does not come back.
#[test]
fn an_extra_left_in_another_folder_brings_no_forgotten_folder_back() {
    let h = keeping_extras();
    let id = held_for_the_folder(&h);
    review(&h, &id, "approve", json!({"folder": {"use": BY_HAND}}));
    wait_filed(&h, &id);
    h.settle();
    fs::remove_dir_all(h.staging().join(&id).join("rip").join(EXTRAS[1])).unwrap();
    let theirs = "Another Synthetic Movie";
    fs::create_dir(h.library().join(theirs)).unwrap();
    let mut answers = another_film(&h);
    answers["folder"] = json!({"use": theirs});
    review(&h, &id, "refinalise", answers);
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let teaser = title(&h.record(&id), EXTRAS[1]).in_library.clone().unwrap();
    assert_eq!(PathBuf::from(teaser.path), h.library().join(BY_HAND).join(TEASER));

    let remembered = h.data().join("folders.json");
    let mut file: Value = serde_json::from_slice(&fs::read(&remembered).unwrap()).unwrap();
    assert_eq!(file["folders"][0]["folder"], theirs);
    file["folders"] = json!([]);
    let forgotten = serde_json::to_vec(&file).unwrap();
    put(&remembered, &forgotten);
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let after: Value = serde_json::from_slice(&fs::read(&remembered).unwrap()).unwrap();
    assert_eq!(after, file);
}

/// The headers of the new files once title 0 of `copied_whole` is an extra, which keeps its sound track
/// without a name, and title 4 is the film.
fn the_film_and_the_long_one_change_places(h: &Harness) {
    let mut ident = ident_of(&h.tools().join("header-partial-01.json"));
    ident["container"]["properties"]["duration"] = json!(7150_u64 * 1_000_000_000);
    ident["chapters"][0]["num_entries"] = json!(12);
    put(&h.tools().join("as-an-extra.json"), ident.to_string().as_bytes());
    for (file, ident) in [("-00800", "as-an-extra.json"), ("-00801", "partial-04-film.json")] {
        new_file_is(h, &format!("{file}.mkv.partial"), ident);
    }
}

/// The movie is filed as another one, in a folder picked by hand, while the old movie title becomes an extra and a
/// title without a file becomes the movie. No main title has an earlier file then, so the job was not filed there
/// before, and the folder is remembered.
#[test]
fn a_folder_picked_while_film_and_extra_change_places_is_remembered() {
    let h = copied_whole(held_after_its_copy(), "1:50:00", &[0, 1, 2, 3, 4]);
    let id = filed_after_its_copy(&h);
    let long = key_of(&h, &id, 4);
    // Title 4 loses its file, and keeps its rip.
    review(&h, &id, "refinalise", json!({"titles": [{"title": 0, "role": "feature"}, not_wanted(4)]}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(title(&h.record(&id), &long).in_library, None);

    the_film_and_the_long_one_change_places(&h);
    let theirs = "Another Synthetic Movie";
    fs::create_dir(h.library().join(theirs)).unwrap();
    let mut answers = another_film(&h);
    answers["folder"] = json!({"use": theirs});
    answers["titles"] = json!([an_extra(0), {"title": 4, "role": "feature"}]);
    review(&h, &id, "refinalise", answers);
    assert_eq!(refiling_end(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let filed = title(&h.record(&id), &long).in_library.clone().expect("title 4 is filed");
    assert!(PathBuf::from(filed.path).starts_with(h.library().join(theirs)));
    let remembered = fs::read(h.data().join("folders.json")).ok();
    let remembered: Option<Value> = remembered.map(|file| serde_json::from_slice(&file).unwrap());
    assert_eq!(remembered.map(|file| file["folders"][0]["folder"].clone()), Some(json!(theirs)));
}

/// The film and a long extra of a disc that was copied whole are the other way round: title 4 takes the film's file
/// name, and what title 0 was filed as is not deleted there.
#[test]
fn a_film_and_an_extra_that_change_places_are_both_there() {
    let h = copied_whole(held_after_its_copy(), "1:50:00", &[0, 1, 2, 3, 4]);
    let id = filed_after_its_copy(&h);
    let long = key_of(&h, &id, 4);
    the_film_and_the_long_one_change_places(&h);
    // Each remux of the second filing writes its title's file on the disc.
    let path = h.tools().join("ffmpeg-files.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for answer in scenario["responses"].as_array_mut().unwrap() {
        let needles = answer["args_contain"].clone();
        if needles[1] == ".partial" {
            let file = needles[2].as_str().unwrap();
            fs::write(h.tools().join(file), format!("title {file}")).unwrap();
            answer["creates"][0]["copy_from"] = json!(file);
        }
    }
    put(&path, &serde_json::to_vec(&scenario).unwrap());
    let titles = json!([an_extra(0), {"title": 4, "role": "feature"}]);
    review(&h, &id, "refinalise", json!({ "titles": titles }));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let now_extra = "Other/Extra 01 (119 min).mkv";
    let extras = [now_extra, "Other/Extra 02 (12 min).mkv", "Other/Extra 03 (3 min).mkv", "Other/Extra 04 (5 min).mkv"];
    assert_eq!(in_library(&h), beside(FOLDER, &extras), "{}", job_log(&h, &id));
    let made_from = |file: &Path| fs::read_to_string(file).unwrap();
    let (film, other) = (h.library().join(common::FINAL), h.library().join(FOLDER).join(now_extra));
    assert_eq!([made_from(&film), made_from(&other)], ["title -00801", "title -00800"]);
    let record = h.record(&id);
    assert!(title(&record, FILM).decision.is_none() && title(&record, &long).decision.is_some());
    assert!(!h.job_dir(&id).join(FILM).join("decide.json").exists());
    for (key, file) in [(FILM, &other), (long.as_str(), &film)] {
        let filed = title(&record, key).in_library.clone().unwrap();
        assert_eq!(&PathBuf::from(filed.path), file, "{key}");
    }
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

#[test]
fn an_old_extra_goes_when_the_library_holds_it_already() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    let theirs = h.library().join(ANOTHER_FOLDER).join(TEASER_AGAIN);
    fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    fs::write(&theirs, THEIRS).unwrap();
    // It has the length and the tracks of the title, and a number says no more than that.
    header_of(&h, "Extra 02 (3 min).mkv", "header-partial-02.json");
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

/// KP6-E14: the library loses no extra because every name for its new file is taken.
#[test]
fn an_old_extra_stays_when_every_name_is_taken() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    let old = title(&h.record(&id), EXTRAS[1]).in_library.clone();
    // Folders have the names, so that no program is asked about them.
    let names = h.library().join(ANOTHER_FOLDER).join("Trailers");
    for copy in 1..=99 {
        let number = if copy == 1 { String::new() } else { format!(" ({copy})") };
        fs::create_dir_all(names.join(format!("Extra 02 (3 min){number}.mkv"))).unwrap();
    }
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let mut files = beside(ANOTHER_FOLDER, &[MAKING_AGAIN, UNNAMED_AGAIN]);
    files.insert(format!("{FOLDER}/{TEASER}"));
    assert_eq!(in_library(&h), files);
    assert_eq!(notes(&h, &id), ["t02-00902: left out: every name for it is taken"]);
    let record = h.record(&id);
    let teaser = title(&record, EXTRAS[1]);
    assert!(old.is_some());
    assert_eq!((&teaser.filed, &teaser.in_library), (&old, &old));
}

/// The answer that title 0 is the film. The others stay the extras they are: a film's sheet takes no answer for one.
fn the_film_again() -> Value {
    json!({"titles": [{"title": 0, "role": "feature"}]})
}

/// Makes the title `key` one that the job's plan does not want, as an answer on a show's sheet can. The engine is
/// stopped.
fn no_longer_wanted(h: &Harness, id: &str, key: &str) {
    let path = h.job_dir(id).join("state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let planned = state["plan"]["titles"].as_array_mut().unwrap().iter_mut().find(|title| title["key"] == key).unwrap();
    planned["role"] = json!({"role": "not_wanted"});
    put(&path, &serde_json::to_vec(&state).unwrap());
}

/// Changes the paths that the job's record has for the title `key`'s file as `change` says. The engine is stopped.
fn recorded_as(h: &Harness, id: &str, key: &str, change: impl Fn(&str) -> String) {
    let path = h.job_dir(id).join("state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let title = state["titles"].as_array_mut().unwrap().iter_mut().find(|title| title["key"] == key).unwrap();
    for file in ["filed", "in_library"] {
        title[file]["path"] = json!(change(title[file]["path"].as_str().unwrap()));
    }
    put(&path, &serde_json::to_vec(&state).unwrap());
}

/// The job's file is "\u{c9}.mkv", and its name now is "\u{e9}.mkv". Where the file system ignores the case of letters,
/// as a Windows share does and most often a Mac, that is the same file: it is not deleted, also when the user has
/// changed it. Where it does not, the extra gets a file of the new name, and the old one stays.
#[test]
fn a_name_in_letters_of_another_case_is_the_extra_s_own_file() {
    let [old_name, new_name] = ["Trailers/\u{c9}.mkv", "Trailers/\u{e9}.mkv"];
    for changed in [false, true] {
        let h = keeping_extras();
        first_extra_called(&h, "\u{e9}", "Trailer");
        // The same length as the extra's: what the user has changed is still that extra.
        header_of(&h, "\u{e9}.mkv", "header-partial-01.json");
        let id = run_job(&h, "tok0", DISC);
        recorded(&h, &id, FOLDER, [Some(new_name), Some(TEASER), Some(UNNAMED)]);
        stopped_before_the_next_filing(&h, &id, the_film_again());
        let [old, new] = [old_name, new_name].map(|name| h.library().join(FOLDER).join(name));
        fs::rename(&new, new.with_extension("aside")).unwrap();
        fs::rename(new.with_extension("aside"), &old).unwrap();
        if changed {
            fs::write(&old, THEIRS).unwrap();
        }
        recorded_as(&h, &id, EXTRAS[0], |path| path.replace('\u{e9}', "\u{c9}"));
        let before = title(&h.record(&id), EXTRAS[0]).in_library.clone().unwrap();
        assert!(before.path.ends_with("\u{c9}.mkv"), "{before:?}");
        let bytes = fs::read(&old).unwrap();
        let one_name = new.exists();
        h.restart();
        assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
        h.settle();
        assert_eq!(fs::read(&old).unwrap(), bytes);
        let record = h.record(&id);
        let now = title(&record, EXTRAS[0]);
        assert_eq!(now.filed, now.in_library);
        assert!(record.notes.iter().all(|noted| noted.note == Note::ExtraLeftOut), "{:?}", record.notes);
        assert!(!job_log(&h, &id).contains("so nothing is deleted"), "{}", job_log(&h, &id));
        if one_name {
            assert_eq!(in_library(&h), beside(FOLDER, &[old_name, TEASER, UNNAMED]));
            assert_eq!(now.in_library, Some(before));
            assert_eq!(remuxes(&h), [2, 1, 1, 1]);
            assert_eq!(notes(&h, &id).len(), usize::from(changed), "{:?}", notes(&h, &id));
        } else {
            assert_eq!(in_library(&h), beside(FOLDER, &[old_name, new_name, TEASER, UNNAMED]));
            assert_eq!(now.in_library.as_ref().map(|filed| PathBuf::from(&filed.path)), Some(new));
            assert_eq!((remuxes(&h), notes(&h, &id)), ([2, 2, 1, 1], vec![]));
        }
    }
}

/// The file has other tags now, for example. It is that extra all the same, and the record still names it.
#[test]
fn an_extra_that_the_user_has_changed_is_left_as_it_is() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    let old = title(&h.record(&id), EXTRAS[1]).in_library.clone();
    let changed = h.library().join(FOLDER).join(TEASER);
    fs::write(&changed, THEIRS).unwrap();
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    assert_eq!(fs::read(&changed).unwrap(), THEIRS);
    let record = h.record(&id);
    let teaser = title(&record, EXTRAS[1]);
    assert_eq!((&teaser.filed, &teaser.in_library), (&old, &old));
    let [noted] = &record.notes[..] else { panic!("{:?}", record.notes) };
    assert!(noted.note == Note::ExtraLeftOut && noted.detail.ends_with(THERE), "{noted:?}");
    assert!(!job_log(&h, &id).contains("so nothing is deleted"), "{}", job_log(&h, &id));
}

/// An earlier run of the filing has given the second extra the name that the first title's file had, also in letters of
/// another case. That file is the second extra's now, and what becomes of the first title does not delete it.
#[test]
fn no_file_of_another_extra_is_deleted() {
    for (wanted, in_other_letters) in [(false, false), (true, false), (false, true)] {
        let h = keeping_extras();
        if in_other_letters {
            first_extra_called(&h, "\u{e9}", "Trailer");
        }
        let id = run_job(&h, "tok0", DISC);
        let first = title(&h.record(&id), EXTRAS[0]).in_library.clone().unwrap();
        let mut second = first.clone();
        second.path = second.path.replace('\u{e9}', "\u{c9}");
        assert_eq!(second != first, in_other_letters);
        let mut answers = the_film_again();
        if wanted {
            answers["identity"] = another_film(&h)["identity"].take();
        }
        stopped_before_the_next_filing(&h, &id, answers);
        if !wanted {
            no_longer_wanted(&h, &id, EXTRAS[0]);
        }
        put(&h.job_dir(&id).join("filing.json"), &serde_json::to_vec(&json!({ EXTRAS[1]: second })).unwrap());
        h.restart();
        assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
        h.settle();
        assert!(Path::new(&first.path).is_file(), "{:?}", in_library(&h));
        let record = h.record(&id);
        assert_eq!(title(&record, EXTRAS[1]).in_library.as_ref(), Some(&second));
        let now = title(&record, EXTRAS[0]).in_library.as_ref().map(|filed| PathBuf::from(&filed.path));
        assert_eq!(now, wanted.then(|| h.library().join(ANOTHER_FOLDER).join(MAKING_AGAIN)));
        let line = format!("{} now holds title t02-00902's file, so nothing is deleted", first.path);
        assert!(job_log(&h, &id).lines().any(|logged| logged.ends_with(&line)), "{}", job_log(&h, &id));
    }
}

/// How the reason for an extra that the library has already ends.
const THERE: &str = " is already there and is the same";

#[test]
fn an_old_extra_goes_after_a_stop() {
    let h = keeping_extras();
    let id = run_job(&h, "tok0", DISC);
    stopped_before_the_next_filing(&h, &id, another_film(&h));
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

/// Files the show's disc, and again after the user says that title 0, filed as the first episode, and title 4, filed as
/// an extra, are the other way round: the job's ID. `trouble` comes between the two.
fn an_episode_and_an_extra_change_places(h: &Harness, trouble: impl FnOnce(&Harness)) -> String {
    let id = run_job(h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    // Each remux of the second filing writes its title's key.
    for key in ["t00-00801", "t01-00802", "t02-00803", "t03-00810", "t04-00811", "t05-00812"] {
        fs::write(h.tools().join(key), format!("title {key}")).unwrap();
        change_answer(h, "ffmpeg-files.json", &remux_of(key), |remux| remux["creates"][0]["copy_from"] = json!(key));
    }
    // As an extra title 0 keeps its sound track without a name; as an episode title 4 has one.
    let ident = |name: &str, seconds: u64, chapters: u32| {
        let mut ident = ident_of(&h.tools().join(name));
        ident["container"]["properties"]["duration"] = json!(seconds * 1_000_000_000);
        ident["chapters"][0]["num_entries"] = json!(chapters);
        ident.to_string()
    };
    fs::write(h.tools().join("as-an-extra.json"), ident("header-partial-t04.json", 2640, 5)).unwrap();
    fs::write(h.tools().join("as-an-episode.json"), ident("header-partial-44.json", 1620, 3)).unwrap();
    new_file_is(h, "t00-00801.mkv.partial", "as-an-extra.json");
    new_file_is(h, "t03-00810.mkv.partial", "as-an-episode.json");
    let extra = |title: u32| json!({"title": title, "role": "extra"});
    let titles = json!([extra(0), episodes(1, 1, &[2, 3]), episodes(2, 1, &[4]), episodes(4, 1, &[1]), extra(5),
                        extra(6)]);
    trouble(h);
    review(h, &id, "refinalise", json!({ "titles": titles }));
    assert_eq!(refiling_end(h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    id
}

/// The bytes of `file` in the show's folder, which say what title it was made from.
fn made_from(h: &Harness, file: &str) -> String {
    fs::read_to_string(h.shows().join(SHOW).join(file)).unwrap()
}

/// Title 4 takes the file name of title 0, and what title 0 was filed as is not deleted there.
#[test]
fn an_episode_and_an_extra_that_change_places_are_both_there() {
    let h = a_show_with_extras();
    let id = an_episode_and_an_extra_change_places(&h, |_| {});
    let now_extra = "Other/Season 01 - First.mkv";
    let files = [FIRST, SECOND_AND_THIRD, FOURTH, now_extra, GAG_REEL, SHOWS_UNNAMED];
    assert_eq!(files_under(&h.shows()), of_the_show(&files), "{}", job_log(&h, &id));
    assert_eq!([FIRST, now_extra].map(|file| made_from(&h, file)), ["title t03-00810", "title t00-00801"]);
    let record = h.record(&id);
    assert!(title(&record, "t00-00801").decision.is_none() && title(&record, "t03-00810").decision.is_some());
    assert!(!h.job_dir(&id).join("t00-00801").join("decide.json").exists());
    for (key, file) in [("t00-00801", now_extra), ("t03-00810", FIRST)] {
        let filed = title(&record, key).in_library.clone().unwrap();
        assert_eq!(PathBuf::from(filed.path), h.shows().join(SHOW).join(file), "{key}");
    }
}

/// Title 0 is left out as an extra. The file that it was filed as is title 4's now, so the record has none for it.
#[test]
fn a_left_out_extra_whose_name_went_to_an_episode_has_no_file() {
    let h = a_show_with_extras();
    let id = an_episode_and_an_extra_change_places(&h, |h| {
        change_answer(h, "ffmpeg-files.json", &remux_of("t00-00801"), |remux| remux["exit_code"] = json!(1));
    });
    let files = [FIRST, SECOND_AND_THIRD, FOURTH, GAG_REEL, SHOWS_UNNAMED];
    assert_eq!(files_under(&h.shows()), of_the_show(&files), "{}", job_log(&h, &id));
    assert_eq!(made_from(&h, FIRST), "title t03-00810");
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t00-00801: left out: "), "{note}");
    let record = h.record(&id);
    assert_eq!((&title(&record, "t00-00801").filed, &title(&record, "t00-00801").in_library), (&None, &None));
    let episode = title(&record, "t03-00810").in_library.clone().unwrap();
    assert_eq!(PathBuf::from(episode.path), h.shows().join(SHOW).join(FIRST));
}

// ---- The sheets (what-to-keep plan 6, T7) ----

/// The show that the name of `tv-direct-unmapped-extra`'s disc finds, and its folder.
const UNMAPPED_SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900301 };
const UNMAPPED: &str = "Synthetic Movie (2011) {tmdb-900301}";
/// The disc's title of 9 minutes, beside three of 44. It is too short to be suggested as an episode.
const SHORT: &str = "t03-00803";

/// The disc of `tv-direct-unmapped-extra`, whose episodes nobody knows, for a job that keeps extras.
fn an_unmapped_show() -> Harness {
    an_unmapped_show_with(json!({"keep": {"extras": "keep"}}))
}

/// The same disc for a job with `settings`.
fn an_unmapped_show_with(settings: Value) -> Harness {
    let scenarios = ["movie-direct", "tv-direct-unmapped", "tv-name-show-and-film", "tv-direct-unmapped-extra"];
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    let answer = |url: String, file: &str| h.http().answer(&url, 200, &fs::read(h.tools().join(file)).unwrap());
    answer(record_url(UNMAPPED_SHOW), "tmdb-tv-answer.json");
    answer(season_url(UNMAPPED_SHOW.id, 1), "tmdb-season-answer.json");
    h
}

/// The answers that make the short title the first episode, titles 0 and 1 the next two, and title 2 not wanted.
fn the_short_one_is_the_first() -> Value {
    json!({"titles": [episodes(0, 1, &[2]), episodes(1, 1, &[3]), not_wanted(2), episodes(3, 1, &[1])]})
}

/// How often a tool was started on the short title's rip with the argument `option`.
fn runs_of_the_short_one(h: &Harness, option: &str) -> usize {
    let names = |args: &[String], text: &str| args.iter().any(|arg| arg.contains(text));
    let is_run = |args: &[String]| names(args, option) && names(args, "title_t03.mkv");
    h.spawns().iter().filter(|spawn| is_run(&spawn.args)).count()
}

/// How often ffprobe read the streams of the short title's rip.
fn reads_of_the_short_one(h: &Harness) -> usize {
    runs_of_the_short_one(h, "-show_streams")
}

/// How often ffmpeg measured the short title's rip.
fn passes_of_the_short_one(h: &Harness) -> usize {
    runs_of_the_short_one(h, "-/filter_complex")
}

/// The files in the Shows folder once `the_short_one_is_the_first` is filed.
fn three_episodes() -> BTreeSet<String> {
    let file = |of: &str| format!("{UNMAPPED}/Season 01/Synthetic Movie (2011) - {of}.mkv");
    ["S01E01 - One", "S01E02 - Two", "S01E03 - Three"].map(file).into()
}

/// An extra is not read before its job is held. The answer that makes one an episode has it read and measured then.
#[test]
fn an_extra_named_an_episode_is_read_and_filed_as_one() {
    let h = an_unmapped_show();
    let id = held(&h, DISC);
    h.settle();
    let is_extra = |h: &Harness| h.record(&id).plan.unwrap().is_extra(SHORT);
    let file = |name: &str| h.job_dir(&id).join(SHORT).join(name);
    assert!(is_extra(&h) && title(&h.record(&id), SHORT).verified, "{:?}", h.record(&id).plan);
    assert_eq!(reads_of_the_short_one(&h), 0);
    assert!(!file("ffprobe-streams.json").exists() && !file("passes.json").exists());
    review(&h, &id, "approve", the_short_one_is_the_first());
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(reads_of_the_short_one(&h), 1);
    assert!(["ffprobe-streams.json", "passes.json", "decide.json"].iter().all(|name| file(name).is_file()));
    assert!(!is_extra(&h));
    assert_eq!(files_under(&h.shows()), three_episodes());
    let first = title(&h.record(&id), SHORT).filed.clone().expect("the short title is filed");
    assert!(first.path.ends_with("S01E01 - One.mkv"), "{first:?}");
}

/// A share that is lost while the title is read makes the job wait, and the plan in the record still says what the
/// title was, so the next try reads it from the start.
#[test]
fn a_share_lost_while_a_named_extra_is_read_reads_it_again() {
    let h = an_unmapped_show();
    let id = held(&h, DISC);
    h.settle();
    let staging = h.staging().to_str().unwrap().to_string();
    let good = fs::read(h.tools().join("ffprobe.json")).unwrap();
    change_answer(&h, "ffprobe.json", &["-show_streams"], |read| read["exit_code"] = json!(1));
    let read = ProbeHold::on(&h, &["-show_streams", "title_t03.mkv"]);
    review(&h, &id, "approve", the_short_one_is_the_first());
    assert!(read.wait_reached(), "the title was never read");
    h.shares().set_reach(&staging, Reach::Unreachable("gone".to_string()));
    read.release();
    h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert!(h.record(&id).plan.unwrap().is_extra(SHORT));
    put(&h.tools().join("ffprobe.json"), &good);
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(reads_of_the_short_one(&h), 2);
    assert_eq!(files_under(&h.shows()), three_episodes());
}

/// The same for a title that was answered not wanted, and is named an episode once the job is filed (KP6-E19). The
/// share is lost in its first pass, after ffprobe read it. The next try measures it from the start, since the plan in
/// the record still does not want it. The job keeps its tuning evidence, so that each title that is read has a pass.
#[test]
fn a_share_lost_while_a_title_that_was_not_wanted_is_measured_measures_it_again() {
    let h = an_unmapped_show_with(json!({"keep": {"extras": "keep"}, "keep_tuning_evidence": true}));
    let id = held(&h, DISC);
    h.settle();
    let titles = [episodes(0, 1, &[2]), episodes(1, 1, &[3]), not_wanted(2), not_wanted(3)];
    review(&h, &id, "approve", json!({ "titles": titles }));
    wait_filed(&h, &id);
    h.settle();
    let is_unwanted = |h: &Harness| {
        let plan = h.record(&id).plan.unwrap();
        plan.titles.iter().any(|title| title.key == SHORT && title.role == PlannedRole::NotWanted)
    };
    assert!(is_unwanted(&h) && reads_of_the_short_one(&h) == 0, "{:?}", h.record(&id).plan);

    let staging = h.staging().to_str().unwrap().to_string();
    let good = fs::read(h.tools().join("ffmpeg.json")).unwrap();
    change_answer(&h, "ffmpeg.json", &["-/filter_complex"], |pass| pass["exit_code"] = json!(1));
    let lost = lose_at_spawn(&h, &["-/filter_complex", "title_t03.mkv"]);
    review(&h, &id, "refinalise", the_short_one_is_the_first());
    lost.lose(&h, &staging);
    h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert!(is_unwanted(&h), "{:?}", h.record(&id).plan);
    assert!(h.job_dir(&id).join(SHORT).join("ffprobe-streams.json").is_file());
    assert_eq!((reads_of_the_short_one(&h), passes_of_the_short_one(&h)), (1, 1));

    put(&h.tools().join("ffmpeg.json"), &good);
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!((reads_of_the_short_one(&h), passes_of_the_short_one(&h)), (2, 2));
    assert_eq!(files_under(&h.shows()), three_episodes());
}

/// Without ffprobe the title cannot be read. The job waits for the tool, the plan in the record still calls the title
/// an extra, and the job goes on once the tool is there.
#[test]
fn a_missing_ffprobe_while_a_named_extra_is_read_waits_for_the_tool() {
    let h = an_unmapped_show();
    let id = held(&h, DISC);
    h.settle();
    let ffprobe = h.tools().join(exe_name(Tool::Ffprobe));
    let away = ffprobe.with_extension("away");
    fs::rename(&ffprobe, &away).unwrap();
    review(&h, &id, "approve", the_short_one_is_the_first());
    h.wait("the job waits for the tool", |h| logged_state(h, &id) == "AwaitingTool");
    h.settle();
    let record = h.record(&id);
    let decides_again =
        |state: &State| matches!(state, State::AwaitingTool { return_to } if return_to.as_str() == "Decided");
    assert!(decides_again(&record.state), "{:?}", record.state);
    let is_missing = |event: &Event| *event == Event::ToolMissing { tool: Tool::Ffprobe };
    assert!(h.transitions(&id).iter().any(|line| line.event.as_ref().is_some_and(is_missing)));
    assert!(record.plan.unwrap().is_extra(SHORT));
    assert_eq!((reads_of_the_short_one(&h), files_under(&h.shows())), (0, BTreeSet::new()));

    fs::rename(&away, &ffprobe).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    drop(c);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(reads_of_the_short_one(&h), 1);
    assert_eq!(files_under(&h.shows()), three_episodes());
}

/// The check of a waiting job looks for all the tools that this step needs, `ffprobe` and `ffmpeg` too. While one of
/// them is missing the job waits where it is, and does not go on and come back at every check.
#[test]
fn a_named_extra_waits_for_its_tool_and_does_not_start_again_at_each_check() {
    for tool in [Tool::Ffprobe, Tool::Ffmpeg] {
        // With the tuning evidence kept each title that is read has a pass of ffmpeg's.
        let h = an_unmapped_show_with(json!({"keep": {"extras": "keep"}, "keep_tuning_evidence": true}));
        let id = held(&h, DISC);
        h.settle();
        let program = h.tools().join(exe_name(tool));
        let away = program.with_extension("away");
        fs::rename(&program, &away).unwrap();
        review(&h, &id, "approve", the_short_one_is_the_first());
        h.wait("the job waits for the tool", |h| logged_state(h, &id) == "AwaitingTool");
        h.settle();
        let states = |h: &Harness| h.transitions(&id).into_iter().map(|line| line.new).collect::<Vec<State>>();
        let waiting = states(&h);
        for _ in 0..2 {
            h.timers().fire_lasting(TOOL_CHECK_MINUTES);
            h.settle();
        }
        let since = states(&h).split_off(waiting.len());
        assert!(since.is_empty(), "{tool:?}: {since:?}");

        fs::rename(&away, &program).unwrap();
        h.timers().fire_lasting(TOOL_CHECK_MINUTES);
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(files_under(&h.shows()), three_episodes(), "{tool:?}");
    }
}

/// An extra that could not be read from the disc has no file, so it cannot be named an episode. Nothing tries to read
/// it, and the job is filed without it.
#[test]
fn an_extra_that_was_left_out_cannot_be_named_an_episode() {
    let h = an_unmapped_show();
    rip_goes_as(&h, SHORT, READ_ERRORS);
    let id = held(&h, DISC);
    h.settle();
    assert_eq!(left_out(&h, &id), because(&[SHORT], "it could not be read"));
    let mut c = Client::open(&h);
    c.snapshot();
    let refused = c.err("review_action", json!({
        "job": id, "action": "approve", "overrides": the_short_one_is_the_first()
    }));
    let said = "title 3 was not copied from the disc: it could not be read. Rip the disc again to have it.";
    assert_eq!(refused, said);
    drop(c);
    let titles = [episodes(0, 1, &[1]), episodes(1, 1, &[2]), episodes(2, 1, &[3])];
    review(&h, &id, "approve", json!({ "titles": titles }));
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(files_under(&h.shows()), three_episodes());
    assert_eq!(reads_of_the_short_one(&h), 0);
}

/// No sheet takes an answer that makes an extra without a file an episode. Saved answers that say it all the same, as
/// in a `review.json` that was changed by hand, end the job with the sentence of the sheet's refusal, and nothing looks
/// for the file.
#[test]
fn a_plan_that_calls_a_left_out_extra_an_episode_says_that_it_was_not_copied() {
    let h = an_unmapped_show();
    rip_goes_as(&h, SHORT, READ_ERRORS);
    let id = held(&h, DISC);
    let mut c = Client::open(&h);
    c.snapshot();
    h.stop_at_event(|event| matches!(event, Event::ReviewApproved { .. }));
    let overrides = json!({"titles": [episodes(0, 1, &[1]), episodes(1, 1, &[2]), not_wanted(2)]});
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    h.stopped_at_event("ReviewApproved");
    drop(c);
    let path = h.job_dir(&id).join("review.json");
    let mut saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let titles = saved["overrides"]["titles"].as_array_mut().unwrap();
    // The title that was not named is saved as the extra it is.
    assert_eq!(titles[3], json!({"title": 3, "role": "extra"}));
    titles[3] = episodes(3, 1, &[3]);
    put(&path, &serde_json::to_vec(&saved).unwrap());
    h.restart();
    h.wait("the job fails", |h| logged_state(h, &id) == "Failed");
    h.settle();
    let said = "title 3 was not copied from the disc: it could not be read. Rip the disc again to have it.";
    assert_eq!(h.record(&id).message.as_deref(), Some(said));
    assert_eq!(reads_of_the_short_one(&h), 0);
    assert_eq!(files_under(&h.shows()), BTreeSet::new());
}

// ---- An installation from before the question (what-to-keep plan 6, T8) ----

/// The film and its extras, with `keep` as what the settings hold beside today's answers.
fn from_before(keep: Value) -> Harness {
    let settings = json!({ "keep": keep });
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct", "movie-extras"], settings)
}

/// The design's part 9.7 and KO-4: no disc waits for the new question, the extras stay out, and the user is told once.
#[test]
fn an_installation_from_before_goes_on_without_extras_and_is_told_once() {
    let h = from_before(json!({"asked": 1, "extras": null}));
    let news = "lazymkv can now keep the extras of a disc: making-of movies, trailers, deleted scenes. Until you say \
                what you want, they are left out as before. Answer with lazymkvctl keep ask.";
    let told = || -> Vec<Notification> {
        let sent = h.notifications().into_iter();
        sent.filter(|sent| sent.event == NotifyEvent::NewQuestion).collect()
    };
    let first = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&first), "Filed");
    assert_eq!(rips(&h), [FILM]);
    assert_eq!(in_library(&h), beside(FOLDER, &[]));
    let sent = told();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(serde_json::to_value(&sent[0].event).unwrap(), json!({"event": "new_question"}));
    let of_no_job = (&sent[0].job_id, &sent[0].fingerprint, &sent[0].title, &sent[0].drive);
    assert_eq!(of_no_job, (&None, &None, &None, &None));
    assert_eq!(sent[0].message, news);
    let mut c = Client::open(&h);
    assert_eq!(c.snapshot()["keep_news"], news);
    // A change of something else is no answer, and no second message comes.
    c.ok("settings_set", json!({"cache_mb": 512}));
    c.until_overview(|o| o["settings"]["cache_mb"] == 512 && o["keep_news"] == news);
    drop(c);

    h.restart();
    h.settle();
    let mut c = Client::open(&h);
    assert_eq!(c.snapshot()["keep_news"], news);
    assert_eq!(told().len(), 1);
    assert_eq!(h.drives_json()["told_questions"], 2);

    c.ok("settings_set", json!({"keep": {"extras": "keep"}}));
    let overview = c.until_overview(|o| o.get("keep_news").is_none());
    assert_eq!(overview["settings"]["keep"]["asked"], 2);
    // The next disc has its extras: the same one once more, with the first film out of the way.
    fs::remove_file(h.library().join(FINAL)).unwrap();
    c.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    let second = first.replace("-1", "-2");
    wait_filed(&h, &second);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    assert_eq!(told().len(), 1);
}

/// A job that an older version held after its copy: its own settings say `everything` and are from before the question,
/// and its plan has no extra. Only the film is named. No question comes, and the title that was left open is an extra.
#[test]
fn a_job_held_after_its_copy_before_the_question_goes_on() {
    let mut settings = held_after_its_copy();
    settings["keep"] = json!({"asked": 1, "extras": null});
    let h = copied_whole(settings, "1:50:00", &[0, 1, 2, 3, 4]);
    let id = held_after_copy(&h, DISC);
    h.settle();
    let held = h.record(&id).plan.unwrap();
    assert_eq!((held.titles.len(), held.extras().count()), (2, 0));
    let own = h.job_dir(&id).join("settings.json");
    let mut read: Value = serde_json::from_slice(&fs::read(&own).unwrap()).unwrap();
    assert_eq!((&read["keep"]["asked"], &read["keep"]["extras"]), (&json!(1), &json!(null)));
    read["keep"]["scope"] = json!("everything");
    put(&own, &serde_json::to_vec(&read).unwrap());
    let of_the_job = fs::read(&own).unwrap();
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    approve_titles(&mut c, &id, 0);
    drop(c);
    wait_filed(&h, &id);
    h.settle();
    let record = h.record(&id);
    let plan = record.plan.unwrap();
    let others = plan.titles.iter().filter(|planned| planned.key != FILM).map(|planned| &planned.role);
    assert_eq!(others.collect::<Vec<_>>(), [&PlannedRole::Extra { kind: ExtraKind::Other, name: None }]);
    assert_eq!(in_library(&h), beside(FOLDER, &[THE_LONG_ONE]));
    assert_eq!(states(&h, &id).iter().filter(|state| *state == "NeedsReview").count(), 1);
    assert_eq!(fs::read(&own).unwrap(), of_the_job);
}

/// Where drives.json is refused lazymkv cannot note that it told the user, so it sends no message at each start. The
/// snapshot says it.
#[test]
fn with_a_refused_drives_json_only_the_snapshot_has_the_news() {
    let h = from_before(json!({"asked": 1, "extras": "keep"}));
    let refused = br#"{"format":"lazymkv drives v99"}"#;
    put(&h.data().join("drives.json"), refused);
    say_in_settings(&h, |settings| settings["keep"]["extras"] = json!(null));
    for _ in 0..2 {
        h.restart();
        h.settle();
        let mut c = Client::open(&h);
        assert_eq!(c.snapshot()["keep_news"], News::Extras.text());
        assert_eq!(told(&h), Vec::<String>::new());
    }
    assert_eq!(fs::read(h.data().join("drives.json")).unwrap(), refused);
}

/// A user who chose to keep everything is told that the extras are part of it now, once.
#[test]
fn a_user_who_keeps_everything_is_told_that_extras_are_kept_now() {
    let h = from_before(json!({"asked": 1, "extras": null, "scope": "everything"}));
    let news = News::ExtrasByEverything.text();
    h.settle();
    assert_eq!(told(&h), [news.as_str()]);
    let mut c = Client::open(&h);
    assert_eq!(c.snapshot()["keep_news"], news);
    drop(c);
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER, UNNAMED]));
    h.restart();
    h.settle();
    assert_eq!(told(&h), [news.as_str()]);
}

/// The engine tells the news as it starts, when no desktop app is there yet, so it keeps them for the first one that
/// comes. Who keeps everything finds them nowhere else in the app.
#[test]
fn the_desktop_app_is_told_what_is_new_once_it_comes() {
    let h = from_before(json!({"asked": 1, "extras": null, "scope": "everything"}));
    let hello = |client: &str| json!({"client": client, "version": lazymkv_core::VERSION});
    // Another client does not use it up.
    let mut other = Client::open(&h);
    other.ok("hello", hello("else"));
    let mut app = Client::open(&h);
    app.ok("hello", hello("app"));
    let notice = app.next_notice();
    let said = News::ExtrasByEverything.text();
    assert_eq!((&notice["event"], &notice["plain"]["said"]), (&json!("new_question"), &json!(said)));
    app.ok("hello", hello("app"));
    h.restart();
    for client in [&mut other, &mut app] {
        let (_, news) = client.to_the_end();
        assert!(news.iter().all(|envelope| envelope.kind != "notice"), "{news:?}");
    }
    // It was told, so not after the next start either.
    let mut later = Client::open(&h);
    later.ok("hello", hello("app"));
    h.restart();
    let (_, news) = later.to_the_end();
    assert!(news.iter().all(|envelope| envelope.kind != "notice"), "{news:?}");
    assert_eq!(told(&h), [said]);
}

/// "Until you say what you want" is no longer true for whoever has said it in the console before the app came.
#[test]
fn the_desktop_app_is_not_told_of_a_question_that_was_answered() {
    let h = from_before(json!({"asked": 1, "extras": null}));
    let mut console = Client::open(&h);
    console.ok("settings_set", json!({"keep": {"extras": "keep"}}));
    let mut app = Client::open(&h);
    app.ok("hello", json!({"client": "app", "version": lazymkv_core::VERSION}));
    h.restart();
    let (_, news) = app.to_the_end();
    assert!(news.iter().all(|envelope| envelope.kind != "notice"), "{news:?}");
    assert_eq!(told(&h).len(), 1);
}

/// settings.json can become one from before the question while the engine runs, as when an old copy of it is put back.
/// The next change of a setting then tells the user, once.
#[test]
fn a_change_of_the_settings_tells_what_is_new() {
    let h = from_before(json!({"asked": 1, "extras": "keep"}));
    h.settle();
    let mut c = Client::open(&h);
    assert_eq!(c.snapshot().get("keep_news"), None);
    assert_eq!(told(&h), Vec::<String>::new());
    say_in_settings(&h, |settings| settings["keep"]["extras"] = json!(null));
    for cache in [512, 256] {
        c.ok("settings_set", json!({"cache_mb": cache}));
        c.until_overview(|o| o["settings"]["cache_mb"] == cache && o["keep_news"] == News::Extras.text());
        h.settle();
        assert_eq!(told(&h), [News::Extras.text()]);
    }
}

/// The messages about a new question that were sent.
fn told(h: &Harness) -> Vec<String> {
    let sent = h.notifications().into_iter().filter(|sent| sent.event == NotifyEvent::NewQuestion);
    sent.map(|sent| sent.message).collect()
}

/// Changes the installation's settings.json as `change` says.
fn say_in_settings(h: &Harness, change: impl FnOnce(&mut Value)) {
    let path = h.data().join("settings.json");
    let mut settings: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    change(&mut settings);
    put(&path, &serde_json::to_vec(&settings).unwrap());
}

/// A job's own settings stand: one that was held before the question was answered files as it was planned, also when
/// the installation keeps the extras by now. One that kept everything before extras were part of it says `everything`
/// in its own file and has a plan without them: nothing of an extra is ripped or filed for it either.
#[test]
fn a_job_from_before_keeps_its_own_answers() {
    for scope in ["choose", "everything"] {
        let h = from_before(json!({"asked": 1, "extras": null}));
        fs::create_dir_all(h.library().join(FOLDER)).unwrap();
        put(&h.library().join(FINAL), THEIRS);
        let id = held(&h, DISC);
        h.settle();
        assert_eq!(h.record(&id).plan.unwrap().extras().count(), 0);
        let own = h.job_dir(&id).join("settings.json");
        let mut read: Value = serde_json::from_slice(&fs::read(&own).unwrap()).unwrap();
        assert_eq!((&read["keep"]["asked"], &read["keep"]["extras"]), (&json!(1), &json!(null)));
        read["keep"]["scope"] = json!(scope);
        put(&own, &serde_json::to_vec(&read).unwrap());
        let of_the_job = fs::read(&own).unwrap();

        h.restart();
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("settings_set", json!({"keep": {"extras": "keep"}}));
        let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
        let answers = answers_of(&doc, &[(collision_item(&doc).id, "keep_both".to_string())]).unwrap();
        let overrides = serde_json::to_value(&answers.overrides).unwrap();
        c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(fs::read(&own).unwrap(), of_the_job, "{scope}");
        assert_eq!(rips(&h), [FILM], "{scope}");
        assert_eq!(in_library(&h), beside(FOLDER, &[&format!("{FOLDER} - 1080p 2.mkv")]), "{scope}");
        assert_eq!(notes(&h, &id), Vec::<String>::new(), "{scope}");
    }
}

// ---- A title that the user left open after a whole-disc copy (KP6-E21) ----

/// The extras of `copied_whole`'s disc but for title 4, by their place on it when title 4 is an extra too.
const BESIDE_THE_LONG_ONE: [&str; 3] =
    ["Other/Extra 02 (12 min).mkv", "Other/Extra 03 (3 min).mkv", "Other/Extra 04 (5 min).mkv"];
const THE_LONG_ONE: &str = "Other/Extra 01 (110 min).mkv";

/// A job of the disc whose title 4, 110 minutes long, the user left open after the copy, filed: its ID, and the key of
/// that title.
fn with_a_long_extra(h: &Harness) -> (String, String) {
    let id = filed_after_its_copy(h);
    let all = [&[THE_LONG_ONE], &BESIDE_THE_LONG_ONE[..]].concat();
    assert_eq!(in_library(h), beside(FOLDER, &all), "{}", job_log(h, &id));
    let long = key_of(h, &id, 4);
    (id, long)
}

/// The other extras once title 4 is none: a number counts the extras without a name.
const WITHOUT_THE_LONG_ONE: [&str; 3] =
    ["Other/Extra 01 (12 min).mkv", "Other/Extra 02 (3 min).mkv", "Other/Extra 03 (5 min).mkv"];

/// Files the job again with one answer, given as `lazymkvctl review JOB --answer` takes it, for the `round`-th time.
fn answered(h: &Harness, id: &str, answer: &str, round: usize) {
    let (code, out, err) = ctl_as(h, &["review", id, "--answer", answer, "--yes"], b"", false);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(refiling_end(h, id, round), "Filed", "{:?}", h.record(id).message);
    h.settle();
}

/// The film's sheet of the filed job lists the title as the extra it is. The user can leave it so, by Enter or by an
/// answer about something else, and can drop it.
#[test]
fn a_long_extra_of_a_copied_disc_can_be_dropped_later() {
    let h = copied_whole(held_after_its_copy(), "1:50:00", &[0, 1, 2, 3, 4]);
    let (id, long) = with_a_long_extra(&h);
    let before = h.record(&id);
    let (code, out, err) = ctl_as(&h, &["review", id.as_str()], &b"\n".repeat(9), true);
    assert_eq!(code, 0, "{out}{err}");
    for said in [
        format!("   title {long}   1:50:00   12 chapters   0.0 GB   an extra\n"),
        "\n3 more extras go beside the movie. They need no answer.\n".to_string(),
        format!("\ntitle {long} is:  f the movie   c a named cut   x an extra   n not wanted     [Enter = x]\n"),
        "\nYour answers change nothing, so the job stays as it is filed.\n".to_string(),
    ] {
        assert!(out.contains(&said), "{said}: {out}");
    }
    h.settle();
    assert_eq!(h.record(&id), before);

    // An answer about the film alone asks for nothing about the others, and changes none of them.
    answered(&h, &id, &format!("{FILM} title=cut Extended Cut"), 1);
    let film = format!("{FOLDER} - 1080p Extended Cut.mkv");
    let filed = |extras: &[&str]| -> BTreeSet<String> {
        extras.iter().chain([&film.as_str()]).map(|file| format!("{FOLDER}/{file}")).collect()
    };
    assert_eq!(in_library(&h), filed(&[&[THE_LONG_ONE], &BESIDE_THE_LONG_ONE[..]].concat()));

    answered(&h, &id, &format!("{long} title=not_wanted"), 2);
    assert_eq!(in_library(&h), filed(&WITHOUT_THE_LONG_ONE));
    let record = h.record(&id);
    assert_eq!((&title(&record, &long).filed, &title(&record, &long).in_library), (&None, &None));
    let planned = record.plan.unwrap().titles.into_iter().find(|planned| planned.key == long).unwrap();
    assert_eq!(planned.role, PlannedRole::NotWanted);
    assert_eq!(record.notes, []);
}

/// Named a version of the film, the title is read and decided as one and filed beside the film.
#[test]
fn a_long_extra_of_a_copied_disc_can_be_named_a_version_later() {
    let h = copied_whole(held_after_its_copy(), "1:50:00", &[0, 1, 2, 3, 4]);
    let (id, long) = with_a_long_extra(&h);
    assert!(title(&h.record(&id), &long).decision.is_none());
    new_file_is(&h, "-00801.mkv.partial", "partial-04-film.json");
    answered(&h, &id, &format!("{long} title=cut Extended Cut"), 1);
    let versions = ["Theatrical Cut", "Extended Cut"].map(|cut| format!("{FOLDER} - 1080p {cut}.mkv"));
    let files = versions.iter().map(String::as_str).chain(WITHOUT_THE_LONG_ONE);
    assert_eq!(in_library(&h), files.map(|file| format!("{FOLDER}/{file}")).collect(), "{}", job_log(&h, &id));
    let record = h.record(&id);
    assert!(title(&record, &long).decision.is_some());
    assert!(h.job_dir(&id).join(&long).join("decide.json").is_file());
    let filed = title(&record, &long).in_library.clone().unwrap();
    assert_eq!(PathBuf::from(filed.path), h.library().join(FOLDER).join(&versions[1]));
    assert_eq!(record.notes, []);
}

// ---- The expected times (KP6-E24 to KP6-E26) ----

/// The movie of `movie-direct` with two of its extras, of 2048 and 512 bytes beside the movie's 4096: the third one of
/// `movie-extras` is not in this scan.
fn with_two_extras() -> Harness {
    let settings = json!({"keep": {"extras": "keep"}, "keep_tuning_evidence": true});
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct", "movie-extras"], settings);
    let scan = fs::read_to_string(h.tools().join("scan.txt")).unwrap();
    put(&h.tools().join("scan.txt"), scan_of(&scan, &[0, 1, 2]).as_bytes());
    h
}

/// Says of each run of `runs`, a recording in the folder of the job `id`, how many seconds it took.
fn took(h: &Harness, id: &str, runs: &[(&str, u64)]) {
    for (name, seconds) in runs {
        let exit = json!({"exit_code": 0, "elapsed_ms": seconds * 1000, "lines": 1});
        put(&h.job_dir(id).join(format!("{name}.exit.json")), &serde_json::to_vec(&exit).unwrap());
    }
}

/// Puts the disc in, and says before its film is ripped how long the job's runs took: `took`.
fn insert_and_say(h: &Harness, runs: &[(&str, u64)]) -> String {
    let film = ProbeHold::on(h, &["mkv", "disc:0", FILM]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(film.wait_reached(), "the film's rip never started");
    let id = job_of(h, DISC);
    took(h, &id, runs);
    film.release();
    id
}

/// Makes each rip and extraction take 20 ms or more. A stand-in alone can be over in less than one, and a run of 0 ms
/// leaves no speed.
fn no_rip_in_no_time(h: &Harness) {
    let path = h.tools().join("makemkvcon64.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for answer in scenario["responses"].as_array_mut().unwrap() {
        if answer["args_contain"].as_array().unwrap().contains(&json!("mkv")) {
            answer["pauses"] = json!([{"after_line": 0, "ms": 20}]);
        }
    }
    put(&path, &serde_json::to_vec(&scenario).unwrap());
}

/// The lines of job.log that say how long each run took.
fn ended(h: &Harness, id: &str) -> String {
    let log = fs::read_to_string(h.job_dir(id).join("job.log")).unwrap();
    log.lines().filter(|line| line.contains("ended ")).map(|line| format!("{line}\n")).collect()
}

/// An extra is slower than a movie, so its speed would say hours too much for one. `pace.json` keeps the two apart, and
/// an extra's without the time in which the disc is opened. An extra that was ripped faster than the disc was scanned
/// says nothing.
#[test]
fn the_speed_of_an_extra_is_kept_apart() {
    use PaceKind::{Copy, Extract, ExtractExtra, Levels, Remux, Rip, RipExtra};
    let (film, extras) = ([Rip, Levels, Remux], [(RipExtra, Some(2048)), (RipExtra, Some(512))]);
    let film = film.map(|kind| (kind, Some(4096)));
    for (scan_s, extras) in [(0, &extras[..]), (3600, &[])] {
        let h = with_two_extras();
        no_rip_in_no_time(&h);
        let id = insert_and_say(&h, &[("scan.txt", scan_s)]);
        wait_filed(&h, &id);
        h.settle();
        film_is_filed(&h, &id);
        assert_eq!(rips(&h), [FILM, EXTRAS[0], EXTRAS[1]]);
        let kept: Vec<_> = samples(&h).into_iter().map(|sample| (sample.kind, sample.size)).collect();
        assert_eq!(kept, [&film[..1], extras, &film[1..]].concat(), "{scan_s}\n{}", ended(&h, &id));
    }

    // The same of a disc that was copied whole, by the scan of its copy.
    for (scan_s, extras) in [(0, 4), (3600, 0)] {
        let h = copied_whole(held_after_its_copy(), "0:04:00", &[0, 1, 2, 3, 4]);
        no_rip_in_no_time(&h);
        let id = held_after_copy(&h, DISC);
        took(&h, &id, &[("scan.txt", 1800), ("copy-scan.txt", scan_s)]);
        let mut c = Client::open(&h);
        c.snapshot();
        approve_titles(&mut c, &id, 0);
        wait_filed(&h, &id);
        h.settle();
        assert_eq!(extracted_keys(&h).len(), 5);
        let kinds: Vec<PaceKind> = samples(&h).into_iter().map(|sample| sample.kind).collect();
        let expected = [&[Copy, Extract][..], &vec![ExtractExtra; extras], &[Remux]].concat();
        assert_eq!(kinds, expected, "{scan_s}\n{}", ended(&h, &id));
    }
}

/// An engine that stops right after the approval goes on with the extraction itself, which then makes the plan again
/// from the answers while the job's record still has the plan from before. Here that one calls the movie an extra by the
/// user's own word, so that its sheet takes the answer.
#[test]
fn an_extra_named_the_movie_keeps_its_extraction_speed() {
    let h = copied_whole(held_after_its_copy(), "0:04:00", &[0, 1, 2, 3, 4]);
    let id = held_after_copy(&h, DISC);
    h.settle();
    let path = h.job_dir(&id).join("state.json");
    let mut state: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let planned = &mut state["plan"]["titles"][0];
    assert_eq!(planned["key"], FILM);
    (planned["role"], planned["remembered"]) = (json!({"role": "extra", "kind": "other"}), json!(true));
    put(&path, &serde_json::to_vec(&state).unwrap());
    h.restart();
    h.stop_at_event(|event| matches!(event, Event::ReviewApproved { .. }));
    let mut c = Client::open(&h);
    c.snapshot();
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": the_film_again()}));
    h.stopped_at_event("ReviewApproved");
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    let extractions = samples(&h).into_iter().filter(|sample| sample.kind == PaceKind::Extract).count();
    assert_eq!((extracted_keys(&h).first().map(String::as_str), extractions), (Some(FILM), 1));
}

/// When the disc of `id` is out and when the job is in the library, in seconds from now, as a client sees it.
fn expected(h: &Harness, id: &str) -> (Option<u64>, Option<u64>) {
    let job = seen(h, id);
    let (disc, library, _) = times(&job);
    (disc, library)
}

/// With 3600 s for a rip, 1200 s for the levels and 1800 s for a remux of 4096 bytes, the extras take 1800 s and 450 s
/// to rip and 900 s and 225 s to file. Before each rip the drives are listed in 10 s and the disc is opened in 20 s, as
/// this job's first listing and its scan took. The clock stands still.
#[test]
fn a_job_with_extras_has_its_times_until_the_last_extra_is_filed() {
    let h = with_two_extras();
    with_pace(&h);
    let rip = ProbeHold::on(&h, &["mkv", "disc:0", EXTRAS[0]]);
    let filing = ProbeHold::on(&h, &remux_of(EXTRAS[0]));
    let id = insert_and_say(&h, &[("drive-list.txt", 10), ("scan.txt", 20)]);
    assert!(rip.wait_reached(), "the first extra's rip never started");
    let disc = (30 + 1800) + (30 + 450);
    assert_eq!(expected(&h, &id), (Some(disc), Some(disc + 1200 + 1800 + 900 + 225)));
    rip.release();
    assert!(filing.wait_reached(), "the first extra's remux never started");
    assert_eq!(h.state_of(&id), "Verified");
    assert_eq!(expected(&h, &id), (None, Some(900 + 225)));
    filing.release();
    wait_filed(&h, &id);
    h.settle();
    let filed = seen(&h, &id);
    assert_eq!((filed.get("expected"), filed.get("expected_in_library_unix")), (None, None), "{filed}");

    // An extra that is left out while it is filed is to come no more.
    let h = with_two_extras();
    with_pace(&h);
    first_remux(&h, EXTRAS[0], |remux| {
        remux["exit_code"] = json!(1);
        remux.as_object_mut().unwrap().remove("creates");
    });
    let filing = ProbeHold::on(&h, &remux_of(EXTRAS[1]));
    h.insert("tok0", DISC);
    h.deliver();
    assert!(filing.wait_reached(), "the second extra's remux never started");
    let id = job_of(&h, DISC);
    assert_eq!(expected(&h, &id), (None, Some(225)));
    filing.release();
    wait_filed(&h, &id);
    h.settle();
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t01-00901: left out: "), "{note}");
}
