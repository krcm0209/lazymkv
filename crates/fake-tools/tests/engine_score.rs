//! The `score` request over the stand-in tools (PU-7, design 16.1; rulings LF-R16 to R21): whole jobs are run, and the
//! engine counts them from their transitions.jsonl files.

mod common;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, MAIN_SEPARATOR};

use common::{
    dropping_the_first_kept, file_with_both_subtitles, file_with_one_subtitle, held, refiling_end, Client,
    ProbeHold, FINAL,
};
use lazymkv_core::ipc::Reply;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::score::{Row, Score};
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

/// The disc of the base scenario.
const DISC: &str = "movie-direct";

fn settings() -> Value {
    json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1})
}

fn harness(scenarios: &[&str]) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings())
}

fn client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// The engine's answer to `score`.
fn score(c: &mut Client) -> Score {
    serde_json::from_value(c.ok("score", Value::Null)).expect("the engine's answer is a score")
}

/// The ID of the disc's `number`th job.
fn job_id(h: &Harness, number: u32) -> String {
    format!("{}-{number}", h.fingerprint(DISC).to_ascii_lowercase())
}

/// Inserts the disc and waits until its first job is Filed: the job's ID.
fn filed(h: &Harness) -> String {
    h.insert("tok0", DISC);
    let id = job_id(h, 1);
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    h.settle();
    id
}

fn row(discs: u32) -> Row {
    Row { discs, ..Row::default() }
}

/// When the job was first filed, as its history says.
fn filed_at(h: &Harness, id: &str) -> u64 {
    let lines = h.transitions(id);
    lines.iter().find(|line| line.new.as_str() == "Filed").expect("a Filed line").time_unix
}

/// Every file under the data folder's `jobs`, with its bytes.
fn job_files(h: &Harness) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else {
                found.insert(path.to_string_lossy().into_owned(), fs::read(&path).unwrap());
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(&h.data().join("jobs"), &mut found);
    found
}

#[test]
fn an_engine_with_no_job_counts_nothing() {
    let h = harness(&[DISC]);
    assert_eq!(score(&mut client(&h)), Score::default());
}

/// A filed disc is without a question; ripped again, it keeps its row (LF-R17, R19).
#[test]
fn a_disc_filed_at_once_keeps_its_row_when_it_is_ripped_again() {
    let h = harness(&[DISC]);
    let id = filed(&h);
    let mut c = client(&h);
    let since = Some(filed_at(&h, &id));
    let expected = Score { since_unix: since, without_question: row(1), ..Score::default() };
    assert_eq!(score(&mut c), expected);

    fs::remove_file(h.library().join(FINAL)).unwrap();
    c.ok("rip_again", json!({"job": id}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    let second = job_id(&h, 2);
    h.wait("the second job is Filed", |h| h.state_of(&second) == "Filed");
    h.settle();
    let without_question = Row { discs: 1, corrected: 0, ripped_again: 1 };
    assert_eq!(score(&mut c), Score { without_question, ..expected });
}

/// A held disc waits for the owner; approved and filed it is after a question, with the reason it was held for; a
/// correction is counted and the disc keeps its row (LF-R17 to R19). The request writes nothing (LF-R21).
#[test]
fn a_held_disc_then_filed_then_corrected() {
    let h = harness(&[DISC, "movie-direct-two-subs"]);
    let id = held(&h, DISC);
    h.settle();
    let mut c = client(&h);
    let reasons = vec![(ReviewReason::SubtitleAmbiguous, 1)];
    assert_eq!(score(&mut c), Score { waiting: 1, reasons: reasons.clone(), ..Score::default() });

    file_with_both_subtitles(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    h.settle();
    let after_approval = Score {
        since_unix: Some(filed_at(&h, &id)),
        after_question: row(1),
        reasons,
        ..Score::default()
    };
    assert_eq!(score(&mut c), after_approval);

    let doc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
    let overrides = dropping_the_first_kept(&h, &id, &doc);
    file_with_one_subtitle(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let after_question = Row { discs: 1, corrected: 1, ripped_again: 0 };
    let (files, log) = (job_files(&h), h.engine_log());
    assert_eq!(score(&mut c), Score { after_question, ..after_approval });
    assert_eq!(job_files(&h), files, "a job folder was written");
    assert_eq!(h.engine_log(), log, "something was logged");
}

/// A job cancelled in its remux and retried filed after a failure (LF-R17).
#[test]
fn a_disc_that_failed_and_was_retried_is_after_a_failure() {
    let h = harness(&[DISC, "movie-direct-remux-hang"]);
    h.insert("tok0", DISC);
    let id = job_id(&h, 1);
    h.wait("Remuxing", |h| h.state_of(&id) == "Remuxing");
    let mut c = client(&h);
    c.ok("cancel", json!({"job": id}));
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    assert_eq!(score(&mut c), Score { failed: 1, ..Score::default() });

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("corpus").join("scenarios");
    for answers in ["mkvmerge.json", "ffmpeg-files.json"] {
        fs::copy(base.join(DISC).join(answers), h.tools().join(answers)).unwrap();
    }
    c.ok("retry", json!({"job": id}));
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    h.settle();
    let expected = Score { since_unix: Some(filed_at(&h, &id)), after_failure: row(1), ..Score::default() };
    assert_eq!(score(&mut c), expected);
}

#[test]
fn a_held_disc_that_is_discarded_counts_as_discarded() {
    let h = harness(&[DISC, "movie-direct-two-subs"]);
    let id = held(&h, DISC);
    let mut c = client(&h);
    c.ok("discard", json!({"job": id}));
    h.wait("Discarded", |h| h.state_of(&id) == "Discarded");
    h.settle();
    let reasons = vec![(ReviewReason::SubtitleAmbiguous, 1)];
    assert_eq!(score(&mut c), Score { discarded: 1, reasons, ..Score::default() });
}

/// A score asked while the job moves on never finds a gap, and nor does one after the job has ended (the history and
/// the state are read together). The job is held in its probe for one answer, so at least one is taken at work.
#[test]
fn a_job_that_moves_on_is_no_gap() {
    let h = harness(&[DISC]);
    let c = RefCell::new(client(&h));
    let probe = ProbeHold::new(&h);
    h.insert("tok0", DISC);
    h.deliver();
    assert!(probe.wait_reached(), "the probe never started");
    assert_eq!(score(&mut c.borrow_mut()), Score { at_work: 1, ..Score::default() });
    probe.release();
    let id = job_id(&h, 1);
    h.wait("Filed, asking for the score all the way", |h| {
        let counted = score(&mut c.borrow_mut());
        assert_eq!(counted.gaps, 0, "{:?}", h.transitions(&id));
        counted.without_question.discs == 1
    });
}

#[test]
fn an_engine_restarted_in_the_middle_of_a_job_leaves_no_gap() {
    for state in ["Detected", "Fingerprinted", "Scanned", "Planned", "Ripping", "RipVerified", "Ejected", "Inspecting",
                  "Decided", "Remuxing", "Verified"] {
        let h = harness(&[DISC]);
        h.insert("tok0", DISC);
        h.run_until(state);
        h.restart();
        h.run_until("Filed");
        h.restart();
        let counted = score(&mut client(&h));
        let id = job_id(&h, 1);
        assert_eq!((counted.gaps, counted.without_question), (0, row(1)), "{state}: {:?}", h.transitions(&id));
    }
}

/// A history with a line cut out of its middle is one gap, and in no other row (LF-R16).
#[test]
fn a_history_with_a_line_cut_out_is_a_gap() {
    let h = harness(&[DISC]);
    let id = filed(&h);
    let path = h.job_dir(&id).join("transitions.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    let cut: String =
        text.lines().enumerate().filter(|(index, _)| *index != 3).map(|(_, line)| format!("{line}\n")).collect();
    fs::write(&path, cut).unwrap();
    assert_eq!(score(&mut client(&h)), Score { gaps: 1, ..Score::default() });
}

/// Another Movies folder in the settings puts the discs filed before into `elsewhere`; the same folder written with a
/// trailing separator does not (LF-R20).
#[test]
fn another_movies_root_makes_the_filed_discs_elsewhere() {
    let h = harness(&[DISC]);
    filed(&h);
    let mut c = client(&h);
    let same = format!("{}{MAIN_SEPARATOR}", h.library().display());
    c.ok("settings_set", json!({ "movies_root": same }));
    assert_eq!(score(&mut c).without_question, row(1));
    let other = h.data().parent().unwrap().join("Other Movies");
    c.ok("settings_set", json!({ "movies_root": other.to_str().unwrap() }));
    assert_eq!(score(&mut c), Score { elsewhere: 1, ..Score::default() });
}

/// Every object key and every string value in `value`, however deep.
fn words_of(value: &Value, keys: &mut BTreeSet<String>, strings: &mut Vec<String>) {
    match value {
        Value::String(text) => strings.push(text.clone()),
        Value::Array(values) => values.iter().for_each(|value| words_of(value, keys, strings)),
        Value::Object(object) => object.iter().for_each(|(key, value)| {
            keys.insert(key.clone());
            words_of(value, keys, strings);
        }),
        _ => {}
    }
}

/// The answer holds counts and reasons, no title, path or job ID (LF-R21): its keys are those of a score, and its only
/// strings are review reasons.
#[test]
fn the_answer_holds_no_title_path_or_job_id() {
    let h = harness(&[DISC, "movie-direct-two-subs"]);
    held(&h, DISC);
    let answer = client(&h).ok("score", Value::Null);
    let (mut keys, mut strings) = (BTreeSet::new(), Vec::new());
    words_of(&answer, &mut keys, &mut strings);
    let (mut of_a_score, mut none) = (BTreeSet::new(), Vec::new());
    words_of(&serde_json::to_value(Score::default()).unwrap(), &mut of_a_score, &mut none);
    of_a_score.extend(["discs", "corrected", "ripped_again"].map(String::from));
    assert_eq!(keys, of_a_score);
    assert_eq!(strings, ["subtitle_ambiguous"]);
    assert!(strings.iter().all(|text| text.parse::<ReviewReason>().is_ok()), "{answer}");
}

/// Makes the job's state.json unreadable and starts the engine again, so the store refuses the job.
fn refuse(h: &Harness, id: &str) {
    fs::write(h.job_dir(id).join("state.json"), "not JSON").unwrap();
    h.restart();
}

/// LF-R16: a job whose state.json is refused at the engine's start is a gap, and so is its disc with a later job that
/// filed, which is in no row.
#[test]
fn a_refused_job_makes_its_disc_a_gap() {
    let h = harness(&[DISC]);
    let first = filed(&h);
    fs::remove_file(h.library().join(FINAL)).unwrap();
    refuse(&h, &first);
    assert_eq!(score(&mut client(&h)), Score { gaps: 1, ..Score::default() });

    h.remove("tok0");
    h.insert("tok0", DISC);
    let second = job_id(&h, 2);
    h.wait("the second job is Filed", |h| h.state_of(&second) == "Filed");
    h.settle();
    assert_eq!(score(&mut client(&h)), Score { gaps: 1, ..Score::default() });
}

/// An unreadable settings.json refuses the score with its problem, rather than counting against the defaults.
#[test]
fn an_unreadable_settings_file_refuses_the_score() {
    let h = harness(&[DISC]);
    filed(&h);
    let mut c = client(&h);
    fs::write(h.data().join("settings.json"), "not JSON").unwrap();
    match c.request("score", Value::Null) {
        Reply::Error { message, problems, .. } => {
            assert_eq!(message, "the score cannot be counted: the settings file cannot be read");
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert_eq!(problems[0].key, "settings.json");
        }
        other => panic!("{other:?}"),
    }
}

/// A jobs folder that cannot be read at the engine's start (here a plain file) refuses the score: nothing says what
/// was filed. The reason, which holds a path, is in engine.log only.
#[test]
fn an_unreadable_jobs_folder_refuses_the_score() {
    let h = harness(&[DISC]);
    fs::write(h.data().join("jobs"), "not a folder").unwrap();
    h.restart();
    match client(&h).request("score", Value::Null) {
        Reply::Error { message, problems, .. } => {
            let expected = "the score cannot be counted: the job folders could not be read when the engine started";
            assert_eq!(message, expected);
            assert!(problems.is_empty(), "{problems:?}");
        }
        other => panic!("{other:?}"),
    }
}
