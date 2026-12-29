//! Whole TV jobs on stand-ins whose disc has titles that cannot be read (PU-5 in spec 16.1; rulings PU5-R1 to R14 of
//! docs/superpowers/plans/2026-12-27-unreadable-title.md), and the stand-ins themselves.

mod common;

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use common::{
    floor, hold_without_watchdogs, limits, lose_at_spawn, seen, times, title, wait_taken, with_pace, Client, ProbeHold,
    WAIT,
};
use lazymkv_core::ipc::Notification;
use lazymkv_core::job::{Event, FailureClass, NotifyEvent, State, WaitReason};
use lazymkv_core::plan::Kind;
use lazymkv_core::review::ReviewReason;
use lazymkv_engine::testkit::{ci_factor, retry_busy, Harness};
use lazymkv_engine::{SHARE_CHECK_MINUTES, SPACE_CHECK_MINUTES};
use lazymkv_platform::Reach;
use lazymkv_tools::makemkv::{READ_ERRORS_PAST_LIMIT, RIP_SILENT};
use lazymkv_tools::Limits;
use serde_json::{json, Value};

/// The season's first disc, which the harness builds from `tv-mapped-season`'s `disc.json`.
const DISC: &str = "movie-direct";
/// The season's second disc, a synthetic one that `tv` gives its own TheDiscDB answer.
const SECOND: &str = "standin-second";
/// The titles both discs' plans want, in plan order: episode 1, episodes 2 and 3, and episode 4 of the first disc.
const KEYS: [&str; 3] = ["t00-00801", "t01-00802", "t02-00803"];

/// Sentence 1 for the first disc's first title.
const T00_UNREAD: &str = "title 0 (season 1 episode 1, 44 min) could not be read";
/// The end of sentence 2.
const EJECTED: &str = "the disc was ejected; clean it and put it in again";

/// A harness with a Shows folder over the mapped season, its second disc and drive, and `tv-unreadable`, started again
/// with the harness's limits after `change`. No disc is in yet. `DISC` is the season's first disc and `SECOND` the
/// second. The drive listing always holds both drives: `tok0` is `disc:0` and `tok1` is `disc:1`. Every title reads
/// well until `spoil`.
fn tv(change: impl FnOnce(&mut Limits)) -> Harness {
    let scenarios = [DISC, "tv-mapped-season", "tv-mapped-season-d2", "tv-unreadable"];
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, json!({}));
    h.set_limits(limits(change));
    h.restart();
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d2.json")).unwrap();
    h.answer_disc(SECOND, &body);
    h
}

/// How the rip of a title that cannot be read goes. Each leaves a partial file, there before the first line, so a
/// killed run leaves one too.
#[derive(Clone, Copy)]
enum Bad {
    /// MakeMKV gives the title up by itself after 24 read errors at one offset, as the one recorded failure did (spec
    /// 10.2), and the run ends at once with exit code 1.
    Fails,
    /// `NEVER` read errors, 100 ms before each: a run of 20 s that makes no progress, so a limit that must end it is at
    /// most 4 s.
    Never,
    /// Three lines, then nothing until the run is killed.
    Silent,
}

/// The read errors of a `Bad::Never` rip.
const NEVER: usize = 200;

/// Makes the `disc:0` rips of `titles` go bad in `tools`, the folder `h.tools()` gives. It always starts from the
/// answers of `tv-mapped-season-d2`, so it undoes every earlier change of `makemkvcon64.json`: a title it does not name
/// reads well, and an empty list restores them all. The `disc:1` answers stay good. It takes the folder and not the
/// harness, so an `on_spawn` action can own a copy of the path and call it; that spawn then gets the new answer.
fn spoil(tools: &Path, titles: &[(&str, Bad)]) {
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
    let good = fs::read(scenarios.join("tv-mapped-season-d2/makemkvcon64.json")).unwrap();
    let mut scenario: Value = serde_json::from_slice(&good).unwrap();
    let responses = scenario["responses"].as_array_mut().unwrap();
    for (key, bad) in titles {
        let needles = json!(["mkv", "disc:0", key]);
        let rip = responses.iter_mut().find(|response| response["args_contain"] == needles);
        let rip = rip.unwrap_or_else(|| panic!("no disc:0 rip of {key}"));
        let t = key.split('-').next().unwrap();
        let text = format!("rip-unread-{t}.txt");
        let mut answer =
            json!({"args_contain": needles, "stdout": text, "exit_code": 1, "creates_first": rip["creates"]});
        match bad {
            Bad::Fails => {}
            Bad::Never => {
                let recorded = fs::read_to_string(tools.join(&text)).unwrap();
                let is_error = |line: &&str| line.starts_with("MSG:2003,");
                let first = recorded.lines().position(|line| is_error(&line)).unwrap();
                let error = recorded.lines().find(is_error).unwrap();
                let mut lines: Vec<&str> = recorded.lines().filter(|line| !is_error(line)).collect();
                lines.splice(first..first, [error; NEVER]);
                let text = format!("rip-never-{t}.txt");
                put(&tools.join(&text), (lines.join("\n") + "\n").as_bytes());
                answer["stdout"] = json!(text);
                answer["pauses"] = (first..first + NEVER).map(|line| json!({"after_line": line, "ms": 100})).collect();
            }
            Bad::Silent => answer["hang_after_line"] = json!(3),
        }
        *rip = answer;
    }
    put(&tools.join("makemkvcon64.json"), &serde_json::to_vec(&scenario).unwrap());
}

/// Makes `change` to the answer of the scenario `file` in the tools folder whose needles are `needles`. A later `spoil`
/// undoes a change of `makemkvcon64.json`.
fn change_answer(h: &Harness, file: &str, needles: &[&str], change: impl FnOnce(&mut Value)) {
    let path = h.tools().join(file);
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut answers = scenario["responses"].as_array_mut().unwrap().iter_mut();
    let answer = answers.find(|answer| answer["args_contain"] == json!(needles));
    change(answer.unwrap_or_else(|| panic!("no answer for {needles:?} in {file}")));
    put(&path, &serde_json::to_vec(&scenario).unwrap());
}

/// The number by which `wait_taken` knows the answer of the stand-in makemkvcon's scenario whose needles are `needles`:
/// its position in the file.
fn answer_number(h: &Harness, needles: &[&str]) -> String {
    let path = h.tools().join("makemkvcon64.json");
    let scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut answers = scenario["responses"].as_array().unwrap().iter();
    let position = answers.position(|answer| answer["args_contain"] == json!(needles));
    position.unwrap_or_else(|| panic!("no answer for {needles:?}")).to_string()
}

/// Writes `bytes` to a file beside `path` that is then renamed over it. The engine may be running, and a stand-in that
/// reads the file meanwhile gets the old one or the new one, never half of one (as `change_responses` does).
fn put(path: &Path, bytes: &[u8]) {
    let partial = path.with_extension("partial");
    fs::write(&partial, bytes).unwrap();
    fs::rename(&partial, path).unwrap();
}

/// The title key of every rip asked of makemkvcon, in order: the name of its last argument, the title folder
/// `<staging>/<job>/rip/<key>`. It counts the rips of both drives and of both discs, whose keys are the same.
fn rips(h: &Harness) -> Vec<String> {
    let rips = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "mkv"));
    rips.map(|spawn| Path::new(spawn.args.last().unwrap()).file_name().unwrap().to_str().unwrap().to_string()).collect()
}

/// The first job of `disc`, in any drive.
fn job_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Inserts `disc` in `drive`, waits until its job is Filed or Failed, and settles: the job's ID. It is for a disc's
/// first insertion only: a job that has ended before is in such a state already, and the wait would return at once.
fn run_job(h: &Harness, drive: &str, disc: &str) -> String {
    h.insert(drive, disc);
    let id = job_of(h, disc);
    h.wait("the job ends", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    id
}

fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

/// The job.log lines of sentence 7 for the title `key`, in order, each from the title's key on.
fn unread_lines(h: &Harness, id: &str, key: &str) -> Vec<String> {
    let head = format!("{key}: the title could not be read (try ");
    let log = job_log(h, id);
    log.lines().filter_map(|line| line.find(&head).map(|at| line[at..].to_string())).collect()
}

/// The notifications of the job `id`, in order.
fn sent(h: &Harness, id: &str) -> Vec<Notification> {
    h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id)).collect()
}

fn events(h: &Harness, id: &str) -> Vec<NotifyEvent> {
    sent(h, id).into_iter().map(|n| n.event).collect()
}

/// The state of a job whose disc has a title that cannot be read, once it has stopped (PU5-R1).
fn unread() -> State {
    State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Ripping) }
}

/// The `failed` notification of the job of `title` whose disc has a title that cannot be read, with `message`, its
/// record's.
fn read_error_message(title: &str, message: &str) -> String {
    format!(
        "{title}: the drive could not read the whole disc. Clean the disc and put it in again, and I go on where I \
         stopped. If that does not help, try the other drive. Details: {message}"
    )
}

/// Checks that the job `id` ended with its disc ejected once from `tok0` and `message` in its record, and that
/// `failed` was sent alone, with the advice and the message (PU5-R11).
fn ended_unread(h: &Harness, id: &str, message: &str) {
    let record = h.record(id);
    assert_eq!(record.state, unread(), "{:?}", record.message);
    assert_eq!(record.message.as_deref(), Some(message));
    assert_eq!(h.ejector().calls(), ["tok0"]);
    let sent = sent(h, id);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].event, NotifyEvent::Failed { class: FailureClass::MediaReadError });
    let plan = record.plan.expect("a plan");
    let title = if plan.kind == Kind::Tv { "Stand-in Show" } else { "Synthetic Movie" };
    assert_eq!(sent[0].message, read_error_message(title, message));
}

/// The names in the title `key`'s rip folder on staging.
fn staged(h: &Harness, id: &str, key: &str) -> Vec<String> {
    let folder = h.staging().join(id).join("rip").join(key);
    let entries = fs::read_dir(folder).unwrap();
    entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
}

/// Does `act`, which makes the job `id` go on, waits until it is Failed or Filed once more than before, and settles.
fn ends_after(h: &Harness, id: &str, act: impl FnOnce()) {
    let ends = |h: &Harness| {
        h.transitions(id).iter().filter(|line| ["Filed", "Failed"].contains(&line.new.as_str())).count()
    };
    let before = ends(h);
    act();
    h.wait("the job ends", |h| ends(h) > before);
    h.settle();
}

/// Takes the disc out of `tok0` and puts `DISC` in it, for a job of that disc that has ended before (`ends_after`).
fn disc_again(h: &Harness, id: &str) {
    ends_after(h, id, || {
        h.remove("tok0");
        h.insert("tok0", DISC);
    });
}

/// PU5-R1, PU5-R3, PU5-R4 and PU5-R11: the first title cannot be read. The others are ripped, it is tried once more,
/// and the disc comes out with a message that names it. Only `failed` is sent.
#[test]
fn one_unreadable_title_is_tried_twice_and_the_disc_is_ejected() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    ended_unread(&h, &id, &format!("{T00_UNREAD}; 2 of 3 titles are kept; {EJECTED}"));
    let record = h.record(&id);
    assert_eq!(record.titles.iter().map(|title| title.verified).collect::<Vec<_>>(), [false, true, true]);
    assert_eq!((record.titles[0].read_failures, record.titles_read, record.unread), (2, 2, true));
    let lines = unread_lines(&h, &id, KEYS[0]);
    assert_eq!(lines.len(), 2, "{lines:?}");
    for (line, n) in lines.iter().zip(1..) {
        let head = format!("{}: the title could not be read (try {n}): ", KEYS[0]);
        assert!(line.strip_prefix(&head).is_some_and(|reason| !reason.is_empty()), "{line}");
    }
    // The failed rips marked the drive (T35-R12); the mark is gone at the end.
    assert!(job_log(&h, &id).contains("the drive is struggling"), "{}", job_log(&h, &id));
    let snapshot = Client::open(&h).snapshot();
    assert_eq!(snapshot["jobs"][0]["id"], json!(id), "{snapshot}");
    assert_eq!(snapshot["jobs"][0]["struggling"], json!(false), "{snapshot}");
}

/// PU5-R3: a title that reads on its second try is as good as any other: the job is filed with no command and no
/// message about it. The answers are restored as the last title's rip starts.
#[test]
fn a_title_that_reads_on_its_second_try_files_the_job() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    let tools = h.tools().to_path_buf();
    h.on_spawn(&["mkv", "disc:0", KEYS[2]], move || spoil(&tools, &[]));
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    assert_eq!(events(&h, &id), [NotifyEvent::DiscDone, NotifyEvent::Filed]);
    assert_eq!(h.ejector().calls(), ["tok0"]);
}

#[test]
fn an_unreadable_last_title_is_tried_again_at_once() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[2], Bad::Fails)]);
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[2]]);
    let unread = "title 2 (season 1 episode 4, 44 min) could not be read";
    ended_unread(&h, &id, &format!("{unread}; 2 of 3 titles are kept; {EJECTED}"));
}

#[test]
fn two_unreadable_titles_are_both_named() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails), (KEYS[2], Bad::Fails)]);
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0], KEYS[2]]);
    let unread = "titles 0 (season 1 episode 1, 44 min) and 2 (season 1 episode 4, 44 min) could not be read";
    ended_unread(&h, &id, &format!("{unread}; 1 of 3 titles is kept; {EJECTED}"));
}

/// The expected times count the second try of a title that failed once, but not a title that was given up. Such a job
/// is not filed, so nothing is known of the library then. The titles have 5632, 11264 and 5632 bytes, and for 4096 a
/// rip takes 3600 s and a remux 1800.
#[test]
fn a_title_that_was_given_up_is_not_in_the_expected_times() {
    let h = tv(|_| {});
    with_pace(&h);
    spoil(h.tools(), &[(KEYS[0], Bad::Fails), (KEYS[2], Bad::Fails)]);
    let last_rip = || ProbeHold::on(&h, &["mkv", "disc:0", KEYS[2]]);
    let first_try = last_rip();
    h.insert("tok0", DISC);
    h.deliver();
    assert!(first_try.wait_reached(), "the last title was never ripped");
    let id = job_of(&h, DISC);
    let words = "Disc out at about 02:45. In the library at about 05:30, if nothing has to be asked.";
    assert_eq!(times(&seen(&h, &id)), (Some(9900), Some(19_800), words));
    let second_try = last_rip();
    first_try.release();
    assert!(second_try.wait_reached(), "the last title was never tried again");
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0], KEYS[2]]);
    let words = "Disc out at about 01:25. No estimate yet for the library.";
    assert_eq!(times(&seen(&h, &id)), (Some(4950), None, words));
}

/// PU5-R4: with no title read, nothing is tried twice.
#[test]
fn a_disc_of_which_nothing_can_be_read_gets_one_pass() {
    let h = tv(|_| {});
    spoil(h.tools(), &KEYS.map(|key| (key, Bad::Fails)));
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(rips(&h), KEYS);
    let unread = "titles 0 (season 1 episode 1, 44 min), 1 (season 1 episodes 2 to 3, 88 min) and \
                  2 (season 1 episode 4, 44 min) could not be read";
    ended_unread(&h, &id, &format!("{unread}; no title is kept; {EJECTED}"));
}

/// PU5-R4: a film's one title gets one try.
#[test]
fn a_film_that_cannot_be_read_is_tried_once_and_ejected() {
    let fake_tool = Path::new(env!("CARGO_BIN_EXE_fake-tool"));
    let h = Harness::new(fake_tool, &["movie-direct", "movie-direct-read-errors"], json!({}));
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(rips(&h), ["t00-00800"]);
    ended_unread(&h, &id, &format!("title 0 (119 min) could not be read; {EJECTED}"));
}

/// PU5-R4: a title kept after its second failed check (design part 5.6 step 7) was read, so it gives the unread titles
/// their second try, as a verified one does. The second title's header reads as half its length at both checks.
#[test]
fn a_title_kept_after_two_failed_checks_gives_the_others_their_second_try() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails), (KEYS[2], Bad::Fails)]);
    change_answer(&h, "mkvmerge.json", &["-J", "title_t01.mkv"], |ident| ident["stdout"] = json!("ident-44.json"));
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[1], KEYS[2], KEYS[0], KEYS[2]]);
    let record = h.record(&id);
    let kept = title(&record, KEYS[1]);
    assert_eq!((kept.verified, kept.verify_failures), (false, 2));
    assert_eq!(kept.rip_reviews, [ReviewReason::VerifyFailed]);
    assert_eq!(record.titles_read, 1);
    let unread = "titles 0 (season 1 episode 1, 44 min) and 2 (season 1 episode 4, 44 min) could not be read";
    ended_unread(&h, &id, &format!("{unread}; 1 of 3 titles is kept; {EJECTED}"));
}

/// PU5-R13: a rip that only prints read errors is ended by `read_errors`, 1 s here against the stand-in's 20 s, and is
/// put off like one MakeMKV gave up itself.
#[test]
fn a_title_that_never_stops_failing_is_ended_and_the_others_are_ripped() {
    let h = tv(|limits| limits.read_errors = Duration::from_secs(1));
    spoil(h.tools(), &[(KEYS[0], Bad::Never)]);
    let id = run_job(&h, "tok0", DISC);
    let lines = unread_lines(&h, &id, KEYS[0]);
    assert!(lines[0].contains(&format!("(try 1): {READ_ERRORS_PAST_LIMIT}")), "{lines:?}");
    let record = h.record(&id);
    assert!(title(&record, KEYS[1]).verified && title(&record, KEYS[2]).verified, "{:?}", record.titles);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    ended_unread(&h, &id, &format!("{T00_UNREAD}; 2 of 3 titles are kept; {EJECTED}"));
}

/// PU5-R9: a rip killed for silence is put off like any other.
#[test]
fn a_silent_title_is_killed_and_the_next_one_is_ripped() {
    let h = tv(|limits| limits.exit_wait = floor());
    spoil(h.tools(), &[(KEYS[0], Bad::Silent)]);
    let id = run_job(&h, "tok0", DISC);
    let lines = unread_lines(&h, &id, KEYS[0]);
    assert!(lines[0].contains(&format!("(try 1): {RIP_SILENT}")), "{lines:?}");
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    ended_unread(&h, &id, &format!("{T00_UNREAD}; 2 of 3 titles are kept; {EJECTED}"));
}

/// PU5-R8 (Review Focus 2): the job may wait for weeks, so nothing of a title that could not be read stays on staging.
/// Every failed rip of the stand-in leaves a partial file.
#[test]
fn nothing_of_an_unread_title_is_left_on_staging() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.record(&id).state, unread());
    assert_eq!(staged(&h, &id, KEYS[0]), Vec::<String>::new());
    assert_eq!(staged(&h, &id, KEYS[1]), ["title_t01.mkv"]);
    assert_eq!(staged(&h, &id, KEYS[2]), ["title_t02.mkv"]);
}

/// PU5-R10 (Review Focus 3): the drive answers no listing after the first title's failure, which alone would fail the
/// job as Unknown, whose disc starts a new job. The job keeps the class its disc resumes, also when the count was
/// started again by the disc put in while the drive is still not there, and is filed once the drive answers.
#[test]
fn a_drive_that_answers_nothing_after_an_unreadable_title_leaves_the_job_resumable() {
    const NO_DRIVE: &str = "MakeMKV's drive listing has no drive tok0";
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    let list = h.tools().join("drive-list.txt");
    let whole = fs::read(&list).unwrap();
    let text = String::from_utf8(whole.clone()).unwrap();
    let without: String =
        text.lines().filter(|line| !line.ends_with(r#","tok0""#)).map(|line| format!("{line}\n")).collect();
    assert_ne!(without, text);
    let broken = list.clone();
    h.on_spawn(&["mkv", "disc:0", KEYS[0]], move || put(&broken, without.as_bytes()));
    let id = run_job(&h, "tok0", DISC);
    let record = h.record(&id);
    assert_eq!(record.state, unread(), "{:?}", record.message);
    assert_eq!(record.message, Some(format!("{NO_DRIVE}; {T00_UNREAD}")));
    assert_eq!(h.ejector().calls(), Vec::<String>::new());

    disc_again(&h, &id);
    let record = h.record(&id);
    assert_eq!(record.state, unread(), "{:?}", record.message);
    assert_eq!(record.message.as_deref(), Some(NO_DRIVE));
    assert_eq!((record.titles[0].read_failures, record.unread), (0, true));
    assert_eq!(h.job_ids(), [id.as_str()]);
    assert_eq!(rips(&h), [KEYS[0]]);

    put(&list, &whole);
    spoil(h.tools(), &[]);
    disc_again(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(h.job_ids(), [id.as_str()]);
    assert_eq!(rips(&h), [KEYS[0], KEYS[0], KEYS[1], KEYS[2]]);
}

/// PU5-R11: the drive does not open. `failed` says to take the disc out by hand, `eject_failed` is sent as well, and
/// the drive's own reason stays in job.log.
#[test]
fn a_failed_eject_says_both_things() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    h.ejector().fail_next("stuck");
    let id = run_job(&h, "tok0", DISC);
    let message = format!(
        "{T00_UNREAD}; 2 of 3 titles are kept; the disc could not be ejected; take it out by hand, clean it and put \
         it in again"
    );
    let record = h.record(&id);
    assert_eq!(record.state, unread());
    assert_eq!(record.message.as_deref(), Some(message.as_str()));
    let failed = NotifyEvent::Failed { class: FailureClass::MediaReadError };
    assert_eq!(events(&h, &id), [failed, NotifyEvent::EjectFailed]);
    let sent: Vec<String> = sent(&h, &id).into_iter().map(|n| n.message).collect();
    let by_hand = "Stand-in Show: the drive did not let the disc go. Take it out by hand.";
    assert_eq!(sent, [read_error_message("Stand-in Show", &message), by_hand.to_string()]);
    assert!(job_log(&h, &id).contains("the eject failed: stuck"), "{}", job_log(&h, &id));
    assert_eq!(h.ejector().calls(), ["tok0"]);
}

/// PU5-R5: a `retry` starts the count again as the disc put in again does. The disc is still in the drive, which could
/// not eject it, and its first title still cannot be read: that title is tried once, since no other title is left to
/// read (PU5-R4), and the disc is ejected.
#[test]
fn a_retry_after_a_failed_eject_tries_the_title_again() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    h.ejector().fail_next("stuck");
    let id = run_job(&h, "tok0", DISC);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    c.until_state(Some(&id), "Failed");
    h.settle();
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0], KEYS[0]]);
    let lines = unread_lines(&h, &id, KEYS[0]);
    assert_eq!(lines.len(), 3, "{lines:?}");
    for (line, n) in lines.iter().zip([1, 2, 1]) {
        assert!(line.contains(&format!("(try {n}): ")), "{lines:?}");
    }
    let record = h.record(&id);
    assert_eq!(record.message, Some(format!("{T00_UNREAD}; 2 of 3 titles are kept; {EJECTED}")));
    assert_eq!((record.titles[0].read_failures, record.titles_read, record.unread), (1, 0, true));
    assert_eq!(h.ejector().calls(), ["tok0", "tok0"]);
}

/// PU5-R5: a disc that arrives while its job waits starts the count again with the job's return. Here the arrival is
/// a second copy of the disc that waited for the token, so it is routed inside the write of the very step result that
/// makes the job wait for the share, and must not be dropped with what that step posted.
#[test]
fn a_disc_routed_as_its_job_starts_to_wait_starts_the_count_again() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails), (KEYS[1], Bad::Fails)]);
    // The second disc's job holds the token while both copies of the first disc arrive.
    let first = ProbeHold::on(&h, &["mkv", "disc:1", KEYS[0]]);
    h.insert("tok1", SECOND);
    h.deliver();
    assert!(first.wait_reached(), "the second disc's rip never started");
    let fingerprint = json!(h.fingerprint(DISC));
    for drive in ["tok0", "tok2"] {
        h.insert(drive, DISC);
        h.wait("the disc is noted", |h| h.drives_json()["drives"][drive]["fingerprint"] == fingerprint);
    }
    let loss = lose_at_spawn(&h, &["mkv", "disc:0", KEYS[1]]);
    first.release();
    // The share is lost only once the second disc's job needs it no more.
    let second = job_of(&h, SECOND);
    h.wait("the second disc is filed", |h| h.state_of(&second) == "Filed");
    let staging = h.staging().to_str().unwrap().to_string();
    loss.lose(&h, &staging);
    let id = job_of(&h, DISC);
    h.wait("the job waits for the share", |h| common::logged_state(h, &id) == "AwaitingShare");
    h.settle();
    assert_eq!(h.record(&id).titles[0].read_failures, 1);
    // The second copy goes out again, so the job's return rips nothing and waits for a disc.
    h.remove("tok2");
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    h.wait("the share is back", |h| h.transitions(&id).iter().any(|line| line.event == Some(Event::ShareBack)));
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Ripping);
    assert_eq!((record.titles[0].read_failures, record.unread), (0, true));
}

/// PU5-R10 at the check of another title: `mkvmerge` cannot read the header of the second title's rip, which alone
/// would fail the job as Unknown. The class stays the one its disc resumes, the message says both things, and the disc
/// stays in.
#[test]
fn a_check_that_fails_after_an_unreadable_title_leaves_the_job_resumable() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    change_answer(&h, "mkvmerge.json", &["-J", "title_t01.mkv"], |ident| ident["exit_code"] = json!(2));
    let id = run_job(&h, "tok0", DISC);
    let record = h.record(&id);
    assert_eq!(record.state, unread(), "{:?}", record.message);
    assert_eq!(record.message, Some(format!("mkvmerge -J exited with code 2; {T00_UNREAD}")));
    assert_eq!(rips(&h), KEYS[..2]);
    assert_eq!(h.ejector().calls(), Vec::<String>::new());
}

/// Sentence 6 for the job `id`.
fn waits_for_its_disc(id: &str) -> String {
    format!("job {id} waits for its disc; put it in again and it goes on by itself")
}

/// The message of a job whose first title alone could not be read, with the disc ejected (sentence 2).
fn t00_waits() -> String {
    format!("{T00_UNREAD}; 2 of 3 titles are kept; {EJECTED}")
}

/// The job of `DISC` in `tok0`, ended with its first title alone unread and its disc ejected. The answers still fail
/// that title.
fn waits_for_t00(h: &Harness) -> String {
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    let id = run_job(h, "tok0", DISC);
    ended_unread(h, &id, &t00_waits());
    id
}

/// PU5-R1, PU5-R7: the disc put in again goes on under the same job, with no command. Only the missing title is ripped;
/// the files of the others are the ones the first insertion left.
#[test]
fn the_disc_in_again_rips_only_the_missing_title() {
    let h = tv(|_| {});
    let id = waits_for_t00(&h);
    let kept = || {
        ["t01-00802/title_t01.mkv", "t02-00803/title_t02.mkv"].map(|file| {
            let file = fs::metadata(h.staging().join(&id).join("rip").join(file)).unwrap();
            (file.len(), file.modified().unwrap())
        })
    };
    let before = kept();
    spoil(h.tools(), &[]);
    disc_again(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(h.job_ids(), [id.as_str()]);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0], KEYS[0]]);
    let record = h.record(&id);
    assert_eq!([title(&record, KEYS[1]).attempts, title(&record, KEYS[2]).attempts], [1, 1]);
    assert_eq!(kept(), before);
    let failed = NotifyEvent::Failed { class: FailureClass::MediaReadError };
    assert_eq!(events(&h, &id), [failed, NotifyEvent::Resumed, NotifyEvent::DiscDone, NotifyEvent::Filed]);
    assert_eq!(h.ejector().calls(), ["tok0", "tok0"]);
}

/// PU5-R6: the disc is known by its fingerprint, so it goes on in the other drive, which reads the title.
#[test]
fn the_other_drive_can_finish_the_disc() {
    let h = tv(|_| {});
    let id = waits_for_t00(&h);
    ends_after(&h, &id, || h.insert("tok1", DISC));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(h.job_ids(), [id.as_str()]);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0], KEYS[0]]);
    let rip = h.spawns().into_iter().rfind(|spawn| spawn.args.iter().any(|arg| arg == "mkv")).unwrap();
    assert!(rip.args.iter().any(|arg| arg == "disc:1"), "{:?}", rip.args);
    assert_eq!(h.ejector().calls(), ["tok0", "tok1"]);
}

/// PU5-R4: with the other titles done, none is read this time, so the missing one gets one try and the disc comes out
/// with the same message.
#[test]
fn a_disc_still_unreadable_gets_one_more_try_and_comes_out_again() {
    let h = tv(|_| {});
    let id = waits_for_t00(&h);
    disc_again(&h, &id);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0], KEYS[0]]);
    let record = h.record(&id);
    assert_eq!(record.state, unread());
    assert_eq!(record.message, Some(t00_waits()));
    let failed = NotifyEvent::Failed { class: FailureClass::MediaReadError };
    assert_eq!(events(&h, &id), [failed.clone(), NotifyEvent::Resumed, failed]);
    assert_eq!(h.ejector().calls(), ["tok0", "tok0"]);
}

/// PU5-R1: a job that waits for a title holds no drive and no token, so the season's second disc is ripped and comes
/// out, and the first job is as it was.
#[test]
fn another_disc_goes_through_while_one_waits_for_a_title() {
    let h = tv(|_| {});
    let id = waits_for_t00(&h);
    let state = || fs::read_to_string(h.job_dir(&id).join("state.json")).unwrap();
    let before = state();
    h.insert("tok1", SECOND);
    let second = job_of(&h, SECOND);
    h.wait("the second disc is done", |h| events(h, &second).contains(&NotifyEvent::DiscDone));
    h.settle();
    assert_eq!(rips(&h)[4..], KEYS);
    assert_eq!(h.ejector().calls(), ["tok0", "tok1"]);
    assert_eq!(state(), before);
}

/// PU5-R12: with the disc out, `retry` could only drop the message and leave a job that cannot be discarded. It is
/// refused with sentence 6 and changes nothing, and the job can be discarded.
#[test]
fn a_retry_with_the_disc_out_is_refused_and_the_job_can_be_discarded() {
    let h = tv(|_| {});
    let id = waits_for_t00(&h);
    let lines = h.transitions(&id).len();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.err("retry", json!({"job": id})), waits_for_its_disc(&id));
    h.settle();
    assert_eq!(h.transitions(&id).len(), lines);
    ended_unread(&h, &id, &t00_waits());
    c.ok("discard", json!({"job": id}));
    assert_eq!(h.state_of(&id), "Discarded");
}

/// A `retry` of the first disc's job that waits for the token: that job failed on its first title, and its disc could
/// not be ejected from `tok0`; the second disc's job holds the token in `tok1` with a rip that hangs. Gives both jobs'
/// IDs and the client that sent the `retry`.
fn a_retry_behind_the_second_disc(h: &Harness) -> (String, String, Client) {
    hold_without_watchdogs(h);
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    change_answer(h, "makemkvcon64.json", &["mkv", "disc:1", KEYS[0]], |rip| rip["hang_after_line"] = json!(3));
    h.ejector().fail_next("stuck");
    let id = run_job(h, "tok0", DISC);
    assert_eq!(h.record(&id).state, unread());
    h.insert("tok1", SECOND);
    wait_taken(h, &answer_number(h, &["mkv", "disc:1", KEYS[0]]));
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    (id, job_of(h, SECOND), c)
}

/// Takes the disc out of `tok0` and waits until the engine has seen it go.
fn take_out(h: &Harness) {
    h.remove("tok0");
    h.wait("tok0 is empty", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
}

/// Takes the disc out of `tok0` and puts it in again while its job cannot take it, and waits until the engine has noted
/// it there.
fn out_and_in_again(h: &Harness) {
    take_out(h);
    h.insert("tok0", DISC);
    let fingerprint = json!(h.fingerprint(DISC));
    h.wait("the disc is noted", |h| h.drives_json()["drives"]["tok0"]["fingerprint"] == fingerprint);
}

/// Whether the job `id` was ever fed a Retry.
fn retried(h: &Harness, id: &str) -> bool {
    h.transitions(id).iter().any(|line| line.event == Some(Event::Retry))
}

/// PU5-R12: the disc was taken out while the `retry` waited behind another disc. When its turn comes it is dropped with
/// sentence 6 in job.log, and the job keeps its state and message. Nothing holds the token then: the other job, which
/// was cancelled, goes on with its own `retry`.
#[test]
fn a_queued_retry_is_dropped_when_the_disc_was_taken_out() {
    let h = tv(|_| {});
    let (id, second, mut c) = a_retry_behind_the_second_disc(&h);
    let message = h.record(&id).message;
    assert!(message.as_ref().is_some_and(|message| message.starts_with(T00_UNREAD)), "{message:?}");
    take_out(&h);
    assert!(!job_log(&h, &id).contains(&waits_for_its_disc(&id)), "{}", job_log(&h, &id));
    c.ok("cancel", json!({"job": second}));
    h.settle();
    let record = h.record(&id);
    assert_eq!((record.state, record.message), (unread(), message));
    assert!(!retried(&h, &id), "{:?}", h.transitions(&id));
    assert_eq!(job_log(&h, &id).matches(&waits_for_its_disc(&id)).count(), 1, "{}", job_log(&h, &id));
    spoil(h.tools(), &[]);
    c.ok("retry", json!({"job": second}));
    h.wait("the second disc is done", |h| events(h, &second).contains(&NotifyEvent::DiscDone));
}

/// PU5-R12: a dropped `retry` gives the token on to what waits behind it. Here that is the arrival of the very disc,
/// put in again while the other disc's job still held the token, so the job goes on by itself.
#[test]
fn what_waits_behind_a_dropped_retry_is_routed() {
    let h = tv(|_| {});
    let (id, second, mut c) = a_retry_behind_the_second_disc(&h);
    out_and_in_again(&h);
    spoil(h.tools(), &[]);
    ends_after(&h, &id, || {
        c.ok("cancel", json!({"job": second}));
    });
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert!(!retried(&h, &id), "{:?}", h.transitions(&id));
    assert!(job_log(&h, &id).contains(&waits_for_its_disc(&id)), "{}", job_log(&h, &id));
}

/// The job of `DISC` in `tok0` while its second title's rip prints nothing: the first title has failed once, and from
/// now on it alone cannot be read. No limit ends the silent rip.
fn silent_in_the_second_rip(h: &Harness) -> String {
    hold_without_watchdogs(h);
    spoil(h.tools(), &[(KEYS[0], Bad::Fails), (KEYS[1], Bad::Silent)]);
    h.insert("tok0", DISC);
    wait_taken(h, &answer_number(h, &["mkv", "disc:0", KEYS[1]]));
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    let id = job_of(h, DISC);
    assert_eq!(h.record(&id).titles[0].read_failures, 1);
    id
}

/// PU5-R5 (Review Focus 1): the disc is pulled out by hand while another title is ripped, cleaned and put in again. The
/// unread title comes first again with a fresh count, and gets its two tries.
#[test]
fn a_disc_pulled_after_an_unreadable_title_starts_the_count_again() {
    let h = tv(|_| {});
    let id = silent_in_the_second_rip(&h);
    h.remove("tok0");
    h.wait("the job waits for its disc", |h| {
        h.transitions(&id).last().is_some_and(|line| line.event == Some(Event::MediaRemoved))
    });
    ends_after(&h, &id, || h.insert("tok0", DISC));
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    ended_unread(&h, &id, &t00_waits());
    assert_eq!(h.record(&id).titles[0].read_failures, 2);
}

/// PU5-R5 (Review Focus 4): a `cancel` is no read failure, and the `retry` after it keeps the count: the unread title
/// still gets its one more try, after the others, and no more.
#[test]
fn a_cancel_and_a_retry_keep_the_count() {
    let h = tv(|_| {});
    let id = silent_in_the_second_rip(&h);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("cancel", json!({"job": id}));
    let cancelled = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) };
    assert_eq!(h.record(&id).state, cancelled);
    ends_after(&h, &id, || {
        c.ok("retry", json!({"job": id}));
    });
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[1], KEYS[2], KEYS[0]]);
    let record = h.record(&id);
    assert_eq!((record.state, record.message), (unread(), Some(t00_waits())));
    assert_eq!(record.titles[0].read_failures, 2);
    assert_eq!(h.ejector().calls(), ["tok0"]);
}

/// Review Focus 5: the first title's first rip fails its check (its header reads as twice its length) and its second
/// rip cannot be read. The others go on, and both counts stand: its third rip is read and fails the check a second
/// time, so it is kept for a review.
#[test]
fn a_title_that_failed_its_check_and_then_cannot_be_read_keeps_both_counts() {
    let h = tv(|_| {});
    change_answer(&h, "mkvmerge.json", &["-J", "title_t00.mkv"], |ident| ident["stdout"] = json!("ident-88.json"));
    let (spoiled, restored) = (h.tools().to_path_buf(), h.tools().to_path_buf());
    h.on_spawn(&["-J", "title_t00.mkv"], move || spoil(&spoiled, &[(KEYS[0], Bad::Fails)]));
    h.on_spawn(&["mkv", "disc:0", KEYS[2]], move || spoil(&restored, &[]));
    h.insert("tok0", DISC);
    let id = job_of(&h, DISC);
    h.wait("the disc phase ends", |h| events(h, &id).contains(&NotifyEvent::DiscDone));
    h.settle();
    assert_eq!(rips(&h), [KEYS[0], KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    let record = h.record(&id);
    let first = title(&record, KEYS[0]);
    assert_eq!((first.verified, first.verify_failures, first.read_failures), (false, 2, 1));
    assert_eq!(first.rip_reviews, [ReviewReason::VerifyFailed]);
    assert_eq!(h.ejector().calls(), ["tok0"]);
}

fn staging_root(h: &Harness) -> String {
    h.staging().to_str().unwrap().to_string()
}

/// The job of `DISC` in `tok0`, whose first two titles cannot be read, once it waits in `state` because of `trouble`,
/// which happens to the staging root it is given as the second title's rip starts. That failure is the share's and
/// not the disc's (PU5-R2): the first title's stays the only read failure, and the disc stays in.
fn waits_in_the_second_rip(h: &Harness, state: &str, trouble: impl FnOnce(&str)) -> String {
    spoil(h.tools(), &[(KEYS[0], Bad::Fails), (KEYS[1], Bad::Fails)]);
    let rip = ProbeHold::on(h, &["mkv", "disc:0", KEYS[1]]);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(rip.wait_reached(), "the second title's rip never started");
    trouble(&staging_root(h));
    rip.release();
    let id = job_of(h, DISC);
    h.wait("the job waits", |h| common::logged_state(h, &id) == state);
    h.settle();
    assert_eq!(h.record(&id).titles.iter().map(|title| title.read_failures).collect::<Vec<_>>(), [1, 0, 0]);
    assert_eq!(unread_lines(h, &id, KEYS[1]), Vec::<String>::new());
    assert_eq!(h.ejector().calls(), Vec::<String>::new());
    id
}

/// Checks that the job `id` waited for `reason`, went on with its count kept (PU5-R5), and ended with the first title
/// alone unread, tried twice in all.
fn went_on_after_the_wait(h: &Harness, id: &str, reason: WaitReason) {
    assert_eq!(rips(h), [KEYS[0], KEYS[1], KEYS[1], KEYS[2], KEYS[0]]);
    let record = h.record(id);
    assert_eq!(record.titles.iter().map(|title| title.verified).collect::<Vec<_>>(), [false, true, true]);
    assert_eq!((record.state, record.message), (unread(), Some(t00_waits())));
    let failed = NotifyEvent::Failed { class: FailureClass::MediaReadError };
    assert_eq!(events(h, id), [NotifyEvent::Waiting { reason }, NotifyEvent::Resumed, failed]);
    assert_eq!(h.ejector().calls(), ["tok0"]);
}

#[test]
fn a_lost_share_after_an_unreadable_title_waits_and_goes_on() {
    let h = tv(|_| {});
    let lose = |root: &str| h.shares().set_reach(root, Reach::Unreachable("gone".to_string()));
    let id = waits_in_the_second_rip(&h, "AwaitingShare", lose);
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    ends_after(&h, &id, || {
        h.shares().set_reach(&staging_root(&h), Reach::Reachable);
        h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    });
    went_on_after_the_wait(&h, &id, WaitReason::Share);
}

#[test]
fn a_full_share_after_an_unreadable_title_waits() {
    let h = tv(|_| {});
    let id = waits_in_the_second_rip(&h, "AwaitingSpace", |root| h.shares().set_free(root, 0));
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    ends_after(&h, &id, || {
        h.shares().set_free(&staging_root(&h), u64::MAX);
        h.timers().fire_lasting(SPACE_CHECK_MINUTES);
    });
    went_on_after_the_wait(&h, &id, WaitReason::Space);
}

/// PU5-R2: MakeMKV's licence message in the second title's rip is no read failure: the job waits for MakeMKV with its
/// count, and the disc stays in.
#[test]
fn a_licence_message_after_an_unreadable_title_waits() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
    let recorded = fs::read_to_string(scenarios.join("movie-direct-rip-licence/rip.txt")).unwrap();
    let licence = recorded.lines().find(|line| line.starts_with("MSG:5050,")).unwrap();
    let good = fs::read_to_string(h.tools().join("rip-t01.txt")).unwrap();
    let (first, _) = good.split_once('\n').unwrap();
    put(&h.tools().join("rip-licence-t01.txt"), format!("{first}\n{licence}\n").as_bytes());
    let needles = ["mkv", "disc:0", KEYS[1]];
    change_answer(&h, "makemkvcon64.json", &needles, |rip| rip["stdout"] = json!("rip-licence-t01.txt"));
    h.insert("tok0", DISC);
    let id = job_of(&h, DISC);
    h.wait("the job waits for MakeMKV", |h| common::logged_state(h, &id) == "AwaitingMakeMkv");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingMakeMkv { return_to: Box::new(State::Ripping) });
    assert_eq!(record.titles.iter().map(|title| title.read_failures).collect::<Vec<_>>(), [1, 0, 0]);
    assert_eq!(rips(&h), KEYS[..2]);
    assert_eq!(h.ejector().calls(), Vec::<String>::new());
}

/// PU5-R5: a disc taken out, cleaned and put in again while its job waits for the share counts too: the count starts
/// again with the job's return, so the unread title comes first and gets two tries.
#[test]
fn a_disc_cleaned_while_its_job_waits_starts_the_count_again() {
    let h = tv(|_| {});
    let lose = |root: &str| h.shares().set_reach(root, Reach::Unreachable("gone".to_string()));
    let id = waits_in_the_second_rip(&h, "AwaitingShare", lose);
    out_and_in_again(&h);
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingShare");
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    ends_after(&h, &id, || {
        h.shares().set_reach(&staging_root(&h), Reach::Reachable);
        h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    });
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    let record = h.record(&id);
    assert_eq!((record.state, record.message), (unread(), Some(t00_waits())));
    assert_eq!(record.titles[0].read_failures, 2);
}

/// PU5-R5: a restart keeps the count, so it never gives endless tries. The engine stops right after the write of the
/// first read failure; the rips in all are those of a run without the stop.
#[test]
fn a_restart_between_two_titles_keeps_the_count() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    h.insert("tok0", DISC);
    h.run_until_event("the first TitleUnreadable", |event| *event == Event::TitleUnreadable);
    let id = job_of(&h, DISC);
    assert_eq!(h.record(&id).titles[0].read_failures, 1);
    assert_eq!(rips(&h), [KEYS[0]]);
    ends_after(&h, &id, || h.restart());
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    ended_unread(&h, &id, &t00_waits());
}

/// The job of `DISC` in `tok0`, whose first title cannot be read, with the engine stopped right before the eject.
fn stopped_before_the_eject(h: &Harness) -> String {
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    h.insert("tok0", DISC);
    h.run_until_event("DiscUnfinished", |event| *event == Event::DiscUnfinished);
    assert_eq!(rips(h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0]]);
    assert_eq!(h.ejector().calls(), Vec::<String>::new());
    job_of(h, DISC)
}

/// PU5-R5: with the count kept there is no title left to try after the restart, so the disc comes out at once.
#[test]
fn a_restart_before_the_eject_ejects_the_disc() {
    let h = tv(|_| {});
    let id = stopped_before_the_eject(&h);
    ends_after(&h, &id, || h.restart());
    assert_eq!(rips(&h).len(), 4);
    ended_unread(&h, &id, &t00_waits());
}

/// The computer stopped between the eject and the write of its result: the job stays `Ripping` with no message and
/// waits for its disc, which starts a fresh count when it is put in: one try, as no other title is left (PU5-R4). The
/// test takes the disc out itself, in place of the eject whose result was lost.
#[test]
fn a_restart_after_the_eject_waits_for_the_disc() {
    let h = tv(|_| {});
    let id = stopped_before_the_eject(&h);
    h.remove("tok0");
    h.restart();
    h.settle();
    let record = h.record(&id);
    assert_eq!((record.state, record.message), (State::Ripping, None));
    assert_eq!(sent(&h, &id), []);
    assert_eq!(h.ejector().calls(), Vec::<String>::new());
    ends_after(&h, &id, || h.insert("tok0", DISC));
    assert_eq!(rips(&h)[4..], [KEYS[0]]);
    ended_unread(&h, &id, &t00_waits());
    assert_eq!(h.record(&id).titles[0].read_failures, 1);
}

/// An older version's job that failed on a read error has none of the new keys, and its disc is still in the drive. It
/// loads, and `retry` rips only what is missing.
#[test]
fn a_job_an_older_version_failed_rips_only_what_is_missing() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    h.ejector().fail_next("stuck");
    let id = run_job(&h, "tok0", DISC);
    let path = h.job_dir(&id).join("state.json");
    let mut older: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let new_in_title = older["titles"][0].as_object_mut().unwrap().remove("read_failures");
    let new_in_job = ["titles_read", "unread"].map(|key| older.as_object_mut().unwrap().remove(key));
    assert!(new_in_title.is_some() && new_in_job.iter().all(Option::is_some), "{older}");
    put(&path, &serde_json::to_vec_pretty(&older).unwrap());
    h.restart();
    h.settle();
    assert_eq!(h.record(&id).state, unread());
    spoil(h.tools(), &[]);
    let mut c = Client::open(&h);
    c.snapshot();
    ends_after(&h, &id, || {
        c.ok("retry", json!({"job": id}));
    });
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(rips(&h), [KEYS[0], KEYS[1], KEYS[2], KEYS[0], KEYS[0]]);
}

/// The owner's answer 4a: a job that waits for a title is never cleaned by age. The same pass, 400 days later, deletes
/// the rips of the second disc's job, which is filed.
#[test]
fn a_job_that_waits_for_a_title_keeps_its_files_through_a_cleanup_pass() {
    let h = tv(|_| {});
    let id = waits_for_t00(&h);
    let second = run_job(&h, "tok1", SECOND);
    let filed = h.record(&second).filed_unix.expect("the second disc's job is filed");
    assert_eq!(staged(&h, &second, KEYS[0]), ["title_t00.mkv"]);
    h.host().set_now_ms((filed + 400 * 86_400) * 1000);
    h.run_cleanup();
    assert!(!h.staging().join(&second).exists(), "the pass deleted nothing: {}", h.engine_log());
    assert_eq!(staged(&h, &id, KEYS[1]), ["title_t01.mkv"]);
    assert_eq!(staged(&h, &id, KEYS[2]), ["title_t02.mkv"]);
    assert_eq!(h.record(&id).state, unread());
}

// The stand-ins run by hand, as later tests rely on them, and without the engine, whose rules for such a title change.

/// The stand-in makemkvcon run by hand with the arguments of a rip from `disc:0`, killed when dropped.
struct ByHand {
    child: Child,
    /// Each line it printed, without its line end; closed once it has ended.
    lines: Receiver<String>,
    /// The title folder it was given.
    folder: PathBuf,
}

impl ByHand {
    fn rip(h: &Harness, key: &str) -> ByHand {
        let folder = h.tools().join("by-hand").join(key);
        let program = h.tools().join(format!("makemkvcon64{}", std::env::consts::EXE_SUFFIX));
        let start = || {
            let mut command = Command::new(&program);
            command.args(["mkv", "disc:0", "0"]).arg(&folder).stdin(Stdio::null()).stdout(Stdio::piped()).spawn()
        };
        let mut child = retry_busy(start).unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        ByHand { child, lines, folder }
    }

    /// The next line, or None once the run has ended.
    fn line(&self) -> Option<String> {
        match self.lines.recv_timeout(WAIT * ci_factor()) {
            Ok(line) => Some(line),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => panic!("no line from the stand-in"),
        }
    }

    fn running(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }

    /// The names in the title folder.
    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.folder).unwrap();
        entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
    }
}

impl Drop for ByHand {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `Bad::Fails` for each title: the title's own playlist and number, which the index guard reads (spec 6.2 step 6),
/// then a quarter of the title, 24 read errors at one offset and MakeMKV's failure, exit code 1 and a partial file.
#[test]
fn each_title_that_fails_has_its_own_playlist_and_the_recorded_shape() {
    let h = tv(|_| {});
    spoil(h.tools(), &KEYS.map(|key| (key, Bad::Fails)));
    for (n, key) in KEYS.iter().enumerate() {
        let mut run = ByHand::rip(&h, key);
        let lines: Vec<String> = std::iter::from_fn(|| run.line()).collect();
        assert_eq!(run.child.wait().unwrap().code(), Some(1), "{key}");
        let playlist = key.split('-').nth(1).unwrap();
        assert!(lines[1].ends_with(&format!(r#","{playlist}.mpls","{n}""#)), "{}", lines[1]);
        assert_eq!(lines[3], "PRGV:0,16384,65536");
        assert_eq!(lines.iter().filter(|line| **line == lines[4]).count(), 24, "{key}");
        let mut shape: Vec<&str> = lines.iter().map(|line| line.split([',', ':']).nth(1).unwrap()).collect();
        shape.dedup();
        let recorded = ["1005", "3307", "5015", "0", "2003", "5003", "2023", "5004", "5037"];
        assert_eq!(shape, recorded, "{key}");
        assert_eq!(run.files(), [format!("title_t0{n}.mkv")]);
    }
}

/// `Bad::Never` prints read errors 100 ms apart and is still running where `Bad::Fails` has ended, so a limit on read
/// errors without progress has a run to end (PU5-R13).
#[test]
fn a_title_that_never_stops_failing_goes_on_printing_read_errors() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[1], Bad::Never)]);
    let started = Instant::now();
    let mut run = ByHand::rip(&h, KEYS[1]);
    let head: Vec<String> = (0..4).map(|_| run.line().unwrap()).collect();
    assert_eq!(head[3], "PRGV:0,16384,65536");
    for _ in 0..25 {
        let line = run.line().unwrap();
        assert!(line.starts_with("MSG:2003,"), "{line}");
    }
    assert!(started.elapsed() >= Duration::from_millis(2500), "{:?}", started.elapsed());
    assert!(run.running());
    assert_eq!(run.files(), ["title_t01.mkv"]);
}

/// `Bad::Silent` prints its three lines, no progress and no read error, and hangs until it is killed.
#[test]
fn a_silent_title_prints_three_lines_and_hangs() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[2], Bad::Silent)]);
    let mut run = ByHand::rip(&h, KEYS[2]);
    let codes: Vec<String> = (0..3).map(|_| run.line().unwrap()[..8].to_string()).collect();
    assert_eq!(codes, ["MSG:1005", "MSG:3307", "MSG:5015"]);
    assert_eq!(run.lines.recv_timeout(Duration::from_millis(500)), Err(RecvTimeoutError::Timeout));
    assert!(run.running());
    assert_eq!(run.files(), ["title_t02.mkv"]);
}

/// An `on_spawn` action that owns a copy of the tools path restores the answers, and the very rip it runs before, whose
/// title was spoiled, reads well: the job files with one rip of each title.
#[test]
fn answers_restored_as_a_rip_starts_let_that_title_rip_well() {
    let h = tv(|_| {});
    spoil(h.tools(), &KEYS.map(|key| (key, Bad::Fails)));
    let tools = h.tools().to_path_buf();
    h.on_spawn(&["mkv", "disc:0", KEYS[0]], move || spoil(&tools, &[]));
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(rips(&h), KEYS);
}

/// `spoil` leaves the other drive's answers good: with every title of `disc:0` spoiled, both discs of the season rip
/// well in `tok1` and are filed.
#[test]
fn both_discs_rip_well_in_the_other_drive() {
    let h = tv(|_| {});
    spoil(h.tools(), &KEYS.map(|key| (key, Bad::Fails)));
    for disc in [DISC, SECOND] {
        let id = run_job(&h, "tok1", disc);
        assert_eq!(h.state_of(&id), "Filed", "{disc}: {:?}", h.record(&id).message);
    }
    assert_eq!(rips(&h), [KEYS, KEYS].concat());
    assert_eq!(h.ejector().calls(), ["tok1", "tok1"]);
}
