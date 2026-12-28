//! Whole TV jobs on stand-ins whose disc has titles that cannot be read (PU-5 in spec 16.1; rulings PU5-R1 to R14 of
//! docs/superpowers/plans/2026-12-27-unreadable-title.md), and the stand-ins themselves.

mod common;

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use common::{floor, limits, lose_at_spawn, title, Client, ProbeHold, WAIT};
use lazymkv_core::ipc::Notification;
use lazymkv_core::job::{Event, FailureClass, NotifyEvent, State};
use lazymkv_core::review::ReviewReason;
use lazymkv_engine::testkit::{ci_factor, retry_busy, Harness};
use lazymkv_engine::SHARE_CHECK_MINUTES;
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

/// Checks that the job `id` ended with its disc ejected once from `tok0` and `message` in its record, and that
/// `failed` was sent alone, with the message and the advice (PU5-R11).
fn ended_unread(h: &Harness, id: &str, message: &str) {
    let record = h.record(id);
    assert_eq!(record.state, unread(), "{:?}", record.message);
    assert_eq!(record.message.as_deref(), Some(message));
    assert_eq!(h.ejector().calls(), ["tok0"]);
    let sent = sent(h, id);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].event, NotifyEvent::Failed { class: FailureClass::MediaReadError });
    assert_eq!(sent[0].message, format!("{message}; try the other drive"));
}

/// The names in the title `key`'s rip folder on staging.
fn staged(h: &Harness, id: &str, key: &str) -> Vec<String> {
    let folder = h.staging().join(id).join("rip").join(key);
    let entries = fs::read_dir(folder).unwrap();
    entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
}

/// Takes the disc out of `tok0` and puts `DISC` in it, for a job of that disc that has ended before: waits until the
/// job `id` is Failed or Filed once more, and settles.
fn disc_again(h: &Harness, id: &str) {
    let ends = |h: &Harness| {
        h.transitions(id).iter().filter(|line| ["Filed", "Failed"].contains(&line.new.as_str())).count()
    };
    let before = ends(h);
    h.remove("tok0");
    h.insert("tok0", DISC);
    h.wait("the job ends again", |h| ends(h) > before);
    h.settle();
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
    let path = h.tools().join("mkvmerge.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let mut idents = scenario["responses"].as_array_mut().unwrap().iter_mut();
    let ident = idents.find(|response| response["args_contain"] == json!(["-J", "title_t01.mkv"])).unwrap();
    ident["stdout"] = json!("ident-44.json");
    put(&path, &serde_json::to_vec(&scenario).unwrap());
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
    assert_eq!(sent(&h, &id)[0].message, format!("{message}; try the other drive"));
    assert!(job_log(&h, &id).contains("the eject failed: stuck"), "{}", job_log(&h, &id));
    assert_eq!(h.ejector().calls(), ["tok0"]);
}

/// PU5-R5: a `retry` starts the count again as the disc put in again does. The disc is still in the drive, which could
/// not eject it, and its first title still cannot be read: that title is tried once, since no other title is left to
/// read (PU5-R4), and the disc is ejected.
#[test]
fn a_retry_after_a_failed_eject_tries_the_unread_title_again() {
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
