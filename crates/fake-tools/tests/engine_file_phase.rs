//! The file phase on stand-ins, from the slot to the filed file (design parts 5.7, 6.4, 6.5, 8.3, 8.4).

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use common::{without_the_questions, Client};
use lazymkv_core::ipc::Reply;
use lazymkv_core::job::{Action, Event, Failure, FailureClass, Held, NotifyEvent, OutputCause, State, Tool, WaitReason};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::lookup::IdentityStep;
use lazymkv_core::plan::guards::ShortFilm;
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review::{Note, Noted, ReviewReason};
use lazymkv_dev::cmd::decide::{decide_doc, read_decide_inputs, rec_folder, DecideInputs, DecisionEntry};
use lazymkv_dev::cmd::plan::PlanOptions;
use lazymkv_dev::evidence::Ctx;
use lazymkv_dev::pyjson::{dumps, Style};
use lazymkv_engine::testkit::ci_factor;
use lazymkv_engine::testkit::Harness;
use lazymkv_platform::Spawn;
use lazymkv_platform::{Host, Reach, SecretStore};
use lazymkv_tools::{evidence_args, exe_name, WORKER_MEMORY_LIMIT};
use lazymkv_tools::ffprobe::packets_args;
use serde_json::{json, Value};

const KEY: &str = "t00-00800";

fn harness(variants: &[&str], settings: Value) -> Harness {
    let mut scenarios = vec!["movie-direct"];
    scenarios.extend_from_slice(variants);
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings)
}

/// Inserts movie-direct in tok0 and waits for a persisted transition into `state` (not the current state).
fn run_to(h: &Harness, state: &str) -> String {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait(state, |h| h.transitions(&id).iter().any(|line| line.new.as_str() == state));
    id
}

fn json_of(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn events(h: &Harness, id: &str) -> Vec<Event> {
    h.transitions(id).into_iter().filter_map(|line| line.event).collect()
}

/// Every file under `dir`, relative to it with '/' separators; empty when `dir` does not exist.
fn files_under(dir: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, dir: &Path, found: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                let relative = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                found.insert(relative);
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(dir, dir, &mut found);
    found
}

/// The rips the job asked of makemkvcon: each spawn whose arguments hold "mkv".
fn rips(h: &Harness) -> Vec<String> {
    h.spawns().into_iter().filter(|s| s.args.iter().any(|a| a == "mkv")).map(|s| s.args.join(" ")).collect()
}

fn final_path(h: &Harness) -> PathBuf {
    let folder = "Synthetic Movie (2001) {tmdb-900001}";
    h.library().join(folder).join(format!("{folder} - 1080p.mkv"))
}

/// Rewrites `<job>/<file>` with its `fetched_at` set to 2026-01-01, past the six-month limit on the harness's date
/// (2026-10-23).
fn stale(h: &Harness, id: &str, file: &str) {
    let path = h.job_dir(id).join(file);
    let mut copy = json_of(&path);
    copy["fetched_at"] = json!("2026-01-01");
    fs::write(&path, serde_json::to_vec_pretty(&copy).unwrap()).unwrap();
}

/// Removes the harness's `tmdb_token`, so the engine has none.
fn no_token(h: &Harness) {
    h.secrets().forget("tmdb_token");
}

/// The level folder step 10a writes for movie-direct: main stream 1, no candidate (levels-args' first line).
const LEVELS: &str = "audio-levels-20ms-1";

/// The files of movie-direct's level folder in the job folder, in name order: phase 0's names for a main stream with
/// a centre channel and no candidate, without the audio-proxy.json that only the dataset copy adds (T5-R13).
const LEVEL_FILES: [&str; 10] = [
    "command.txt", "ffmpeg.txt", "ffprobe.txt", "graph.txt", "main-fc.txt", "main-mix.txt", "manifest.txt",
    "proxy-check.json", "streamhash.txt", "streams.json",
];

/// movie-direct's one audio stream's packet MD5 (corpus/scenarios/movie-direct/streamhash-1.txt).
const MD5: &str = "0f343b0931126a20f133d67c2b018a3b";

/// The harness's tuning evidence on (its defaults keep it off, R5-code-79).
fn evidence_on() -> Value {
    json!({"keep_tuning_evidence": true})
}

/// `<staging>/<job id>/tuning/<KEY>`, the staged tuning folder (design part 7.5).
fn staged(h: &Harness, id: &str) -> PathBuf {
    h.staging().join(id).join("tuning").join(KEY)
}

/// `<data>/work/levels-<job id>-<KEY>`, step 10a's work folder (T5-R39).
fn work(h: &Harness, id: &str) -> PathBuf {
    h.data().join("work").join(format!("levels-{id}-{KEY}"))
}

fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

/// The spawns whose arguments hold every needle, each as a substring of some argument (as the stand-ins match).
fn spawns_holding(h: &Harness, needles: &[&str]) -> Vec<Spawn> {
    h.spawns().into_iter().filter(|s| needles.iter().all(|n| s.args.iter().any(|a| a.contains(n)))).collect()
}

/// R-B1: decide.json without its two extra keys is what dev's readers render over the finished job folder.
fn assert_dev_renders_decide_json(h: &Harness, id: &str) {
    let dir = h.job_dir(id);
    let ctx = Ctx::for_test(h.data());
    let (rec, label) = rec_folder(&ctx, &dir.join(KEY).display().to_string()).unwrap_or_else(|r| panic!("{}", r.line));
    let options = PlanOptions {
        settings: Some(dir.join("settings.json")),
        tmdb_search: Some(dir.join("tmdb-search.json")),
        tmdb_record: Some(dir.join("tmdb-record.json")),
        remembered: None,
        overrides: None,
        again: None,
        sessions: None,
        planned: None,
    };
    let read = read_decide_inputs(&ctx, &rec, &label, None, None, &options).unwrap_or_else(|r| panic!("{}", r.line));
    let mut written = json_of(&dir.join(KEY).join("decide.json"));
    let object = written.as_object_mut().unwrap();
    object.remove("audio_rule_version");
    object.remove("lazymkv_version");
    assert_eq!(
        dumps(&written, Style::INDENT1_ASCII),
        dumps(&serde_json::to_value(decide_doc(&read)).unwrap(), Style::INDENT1_ASCII)
    );
}

/// The made-up word of every stand-in record and of the panicking stand-in's standard error (RP21: never subtitle text).
const SENTINEL: &str = "text-sentinel-3e8f";
/// The refused stand-in's first standard error line, the reason its exit 3 gives (T5-R8).
const REFUSAL: &str = "content encoding 3 of track 3 is not zlib compression or header stripping";
/// The cap scenarios with the harness's override of 2 s (T5-R58).
const CAP: [&str; 2] = ["movie-direct-two-subs-cap", "movie-direct-two-subs-cap-2s"];

/// movie-direct with `movie-direct-two-subs` and `overlays` copied over it.
fn two_subs(overlays: &[&str], settings: Value) -> Harness {
    let mut variants = vec!["movie-direct-two-subs"];
    variants.extend_from_slice(overlays);
    harness(&variants, settings)
}

fn job_id(h: &Harness) -> String {
    format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase())
}

/// Inserts the disc and stops the engine once the job's DecisionDone is persisted, before its actions run.
fn decided(h: &Harness) -> String {
    h.insert("tok0", "movie-direct");
    h.run_until_event("DecisionDone", |event| matches!(event, Event::DecisionDone { .. }));
    job_id(h)
}

/// Inserts the disc, whose job began before the questions on what to keep and goes on from Ejected.
fn begun_before_the_questions(h: &Harness) -> String {
    h.insert("tok0", "movie-direct");
    h.run_until("Ejected");
    let id = job_id(h);
    without_the_questions(h, &id);
    h.restart();
    id
}

/// Two sound tracks that look the same, with commentaries kept: only the checksums are due.
const ONLY_CHECKSUMS: &str = "movie-direct-two-audio-alike";

fn commentaries_kept() -> Value {
    json!({"keep": {"commentaries": "keep"}})
}

/// A file at the final path holds the job with path_collision, so it waits in NeedsReview with its engine running.
fn held(h: &Harness) -> String {
    let target = final_path(h);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"already here").unwrap();
    run_to(h, "NeedsReview")
}

/// `<staging>/<job id>/tuning/<key>/subs-ocr`, where the text lives (design part 10.12 item 1).
fn staged_ocr(h: &Harness, id: &str) -> PathBuf {
    h.staging().join(id).join("tuning").join(KEY).join("subs-ocr")
}

/// `<data>/work/ocr-<job id>-<key>`, the title's work folder (B1 (the worker's folder), T5-R4).
fn work_of(h: &Harness, id: &str) -> PathBuf {
    h.data().join("work").join(format!("ocr-{id}-{KEY}"))
}

fn unread_notes(h: &Harness, id: &str) -> Vec<Noted> {
    let decision = h.record(id).titles[0].decision.clone().expect("the title was decided");
    decision.notes.into_iter().filter(|noted| noted.note == Note::SubtitleTextUnread).collect()
}

fn unread(stream: u32, reason: &str) -> Noted {
    Noted { note: Note::SubtitleTextUnread, stream: Some(stream), detail: format!("stream {stream} was not read: {reason}") }
}

/// The reason of a run killed at the cap scenarios' override after `read` of its 10 events.
fn cap_reason_of(read: usize) -> String {
    let cap = 2.0 * f64::from(ci_factor());
    format!("time cap of {cap:.1} s reached after {read} of 10 events")
}

/// Every file under `dir` whose bytes hold `needle`.
fn holding(dir: &Path, needle: &str) -> Vec<String> {
    let found = |name: &String| fs::read(dir.join(name)).unwrap().windows(needle.len()).any(|w| w == needle.as_bytes());
    files_under(dir).into_iter().filter(found).collect()
}

fn ocr_spawns(h: &Harness) -> Vec<Spawn> {
    h.spawns().into_iter().filter(|spawn| spawn.program.file_stem().is_some_and(|stem| stem == "lazymkv-ocr")).collect()
}

fn replay_files(dir: &Path) -> PlanOptions {
    PlanOptions {
        settings: Some(dir.join("settings.json")),
        tmdb_search: Some(dir.join("tmdb-search.json")),
        tmdb_record: Some(dir.join("tmdb-record.json")),
        remembered: None,
        overrides: None,
        again: None,
        sessions: None,
        planned: None,
    }
}

/// `lazymkv-dev decide`'s inputs over the finished job folder, with `text` as its `--text`.
fn read_back(h: &Harness, id: &str, text: Option<&Path>) -> DecideInputs {
    let dir = h.job_dir(id);
    let ctx = Ctx::for_test(h.data());
    let (rec, label) = rec_folder(&ctx, &dir.join(KEY).display().to_string()).unwrap_or_else(|r| panic!("{}", r.line));
    read_decide_inputs(&ctx, &rec, &label, text, None, &replay_files(&dir)).unwrap_or_else(|r| panic!("{}", r.line))
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn a_lookup_pending_plan_gets_one_round_before_the_slot() {
    let h = harness(&["movie-direct-lookup-late"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "Filed");
    let found = events(&h, &id);
    assert!(!found.contains(&Event::LookupPending));
    assert!(found.contains(&Event::FilePhaseSlot));
    let dischash = lazymkv_clients::dischash_url(&h.fingerprint("movie-direct"));
    assert_eq!(h.http().requests().iter().filter(|(url, _)| *url == dischash).count(), 2);
    assert!(fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap().contains("dischash 404"));
}

#[test]
fn still_pending_after_the_round_waits_in_awaiting_lookup_with_a_60_minute_timer() {
    let h = harness(&["movie-direct-lookup-down"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "AwaitingLookup");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingLookup { return_to: Box::new(State::Ejected { after_copy: false }) });
    assert_eq!(h.timers().pending(), vec![60]);
    assert!(h.notifications().iter().any(|n| n.event == NotifyEvent::Waiting { reason: WaitReason::Lookup }));
}

/// The whole-branch review's B2 (ruling T34-E29): a round whose job has a review.json that cannot be read asks
/// nothing, and job.log says the round could not run, naming the file. The job keeps waiting for the lookup.
#[test]
fn a_round_with_an_unreadable_review_json_asks_nothing_and_job_log_says_why() {
    let h = harness(&["movie-direct-lookup-down"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "AwaitingLookup");
    h.settle();
    let answers = h.job_dir(&id).join("review.json");
    fs::write(&answers, b"not json").unwrap();
    let asked = h.http().requests();
    h.fire_timers();
    let head = format!("the lookup round could not run: {}: ", answers.display());
    h.wait("the round's line", |h| job_log(h, &id).lines().any(|line| line.starts_with(&head)));
    h.settle();
    assert_eq!(h.http().requests(), asked, "nothing is asked");
    let waiting = State::AwaitingLookup { return_to: Box::new(State::Ejected { after_copy: false }) };
    assert_eq!(h.record(&id).state, waiting);
}

#[test]
fn a_timer_expiry_that_answers_returns_with_refresh_identity_first() {
    let h = harness(&["movie-direct-lookup-later"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "AwaitingLookup");
    h.fire_timers();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    let answered = h.transitions(&id).into_iter().find(|l| l.event == Some(Event::LookupAnswered)).unwrap();
    assert_eq!(answered.new, State::Ejected { after_copy: false });
    assert_eq!(answered.actions, vec![Action::RefreshIdentity, Action::Notify { event: NotifyEvent::Resumed }]);
    assert!(!h.record(&id).plan.unwrap().identity.lookup_pending);
}

#[test]
fn an_answer_arriving_during_the_rip_is_saved_and_reaches_decide_without_lookup_answered() {
    let h = harness(&[], json!({}));
    h.scan_waits_for_lookups(false);
    let gate = h.http().gate(&lazymkv_clients::dischash_url(&h.fingerprint("movie-direct")));
    let id = run_to(&h, "Ejected");
    gate.open();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    let found = events(&h, &id);
    assert!(!found.contains(&Event::LookupPending) && !found.contains(&Event::LookupAnswered));
    let record = h.record(&id);
    let plan = record.plan.unwrap();
    assert!(!plan.identity.lookup_pending);
    assert_eq!(plan.identity.step, IdentityStep::TmdbOne);
    assert!(record.titles[0].decision.as_ref().unwrap().path.is_some());
}

#[test]
fn a_refused_token_waits_with_a_message_naming_it() {
    let h = harness(&["movie-direct-lookup-refused"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "AwaitingLookup");
    h.settle();
    let message = h.record(&id).message.unwrap();
    assert!(message.contains("search: TMDb refused the token (HTTP 401)"), "{message}");
    let waiting = h.notifications().into_iter().last().unwrap();
    assert_eq!(waiting.event, NotifyEvent::Waiting { reason: WaitReason::Lookup });
    assert!(waiting.message.contains("TMDb refused the token (HTTP 401)"), "{}", waiting.message);
}

#[test]
fn an_unparsed_answer_puts_the_parsers_sentence_in_job_log_and_the_waiting_message() {
    let h = harness(&["movie-direct-lookup-unparsed"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "AwaitingLookup");
    let message = h.record(&id).message.unwrap();
    assert!(message.starts_with("dischash: "), "{message}");
    let sentence = message["dischash: ".len()..].split("; ").next().unwrap().to_string();
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains(&format!("lookup dischash: {sentence}")), "{log}");
}

#[test]
fn a_partial_answer_is_saved_and_the_job_keeps_waiting() {
    let h = harness(&["movie-direct-lookup-partial"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "AwaitingLookup");
    h.fire_timers();
    h.wait("dischash saved", |h| fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap().contains("dischash 404"));
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingLookup");
    let last = h.transitions(&id).pop().unwrap();
    assert_eq!((last.event, last.actions), (Some(Event::LookupPending), vec![Action::StartTimer { minutes: 60 }]));
    assert_eq!(h.timers().pending(), vec![60]);
}

// ---- A film far shorter than TMDb's running time (phase 4b, PU-1) ----

/// PU-1: a disc whose main title TheDiscDB names holds 1 h 59 min of a film that TMDb says runs 2 h 59 min. The job is
/// held for that alone, with nothing in the library, and an approval files it.
#[test]
fn a_half_of_a_film_is_held_and_approve_files_it() {
    let h = harness(&["movie-direct-main-playlist"], json!({}));
    h.http().answer(&lazymkv_clients::record_url(common::FILM), 200, &common::film_of(&h, 179));
    common::skip_the_scenarios_film(&h);
    let id = run_to(&h, "NeedsReview");
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    assert_eq!(decision.reviews, [ReviewReason::FilmTooShort]);
    assert_eq!(decision.short, Some(ShortFilm { seconds: 7150, runtime_min: 179 }));
    assert_eq!(files_under(h.library()), BTreeSet::new());
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert!(final_path(&h).is_file());
    // Held once: the second decision holds the reason that was approved.
    assert_eq!(common::decided_reasons(&h, &id), [[ReviewReason::FilmTooShort], [ReviewReason::FilmTooShort]]);
}

/// PU-1, Review Focus 2: TMDb does not answer for the film until the job waits in AwaitingLookup, so the film is
/// planned with no running time. The answer then holds the job at its decision. The scan waits for the first lookup
/// round as always, since the plan needs TheDiscDB's title: only the film's record is late.
#[test]
fn a_running_time_that_comes_late_holds_the_film() {
    let h = harness(&["movie-direct-main-playlist"], json!({}));
    let film = lazymkv_clients::record_url(common::FILM);
    h.http().answer(&film, 503, b"");
    common::skip_the_scenarios_film(&h);
    let id = run_to(&h, "AwaitingLookup");
    h.settle();
    let planned = h.record(&id).plan.unwrap();
    assert!(planned.identity.lookup_pending, "{:?}", planned.identity);
    assert_eq!(planned.reviews, [], "nothing was known of the length when the film was planned");
    h.http().answer(&film, 200, &common::film_of(&h, 179));
    h.fire_timers();
    assert_eq!(common::stopped_after(&h, &id, 1), "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(common::decided_reasons(&h, &id), [[ReviewReason::FilmTooShort]]);
    assert_eq!(files_under(h.library()), BTreeSet::new());
}

#[test]
fn decide_json_is_the_renderers_document_with_two_extra_keys() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Filed");
    let doc = json_of(&h.job_dir(&id).join(KEY).join("decide.json"));
    let keys: Vec<&str> = doc.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["slug", "label", "reconcile", "audio", "subtitles", "reviews", "plan", "decision", "passes", "audio_rule_version", "lazymkv_version"]);
    assert_eq!((&doc["slug"], &doc["label"]), (&json!(id), &json!(KEY)));
    assert_eq!(doc["audio_rule_version"], json!(lazymkv_core::audio::rule::RULE_VERSION));
    assert_eq!(doc["lazymkv_version"], json!(lazymkv_core::VERSION));
    assert_eq!(doc["audio"], json!([]));
    assert_eq!(doc["subtitles"]["skipped"], json!("skipped: nothing it finds can change what is kept"));
    assert!(!job_log(&h, &id).contains("step 10a did not run in this version"));
}

#[test]
fn decide_json_uses_the_probe_the_engine_ran() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Filed");
    let doc = json_of(&h.job_dir(&id).join(KEY).join("decide.json"));
    assert_eq!(doc["decision"]["facts"]["profile_streams"], json!([1]));
    assert!(h.job_dir(&id).join(KEY).join("ffprobe-streams.json").is_file());
}

#[test]
fn step_10a_writes_the_level_folder_and_the_proxy_into_the_staged_folder_and_the_level_folder_into_the_job_folder() {
    let h = harness(&[], evidence_on());
    let id = run_to(&h, "Filed");
    let (levels, tuning) = (h.job_dir(&id).join(KEY).join(LEVELS), staged(&h, &id));
    // Task 19 (T5-R13): the job folder's level folder gets its audio-proxy.json once the dataset copy has landed.
    h.wait("the dataset copy", |h| h.record(&id).tuning_copy == Some(lazymkv_core::record::TuningCopy::Done));
    let mut job_level: BTreeSet<String> = LEVEL_FILES.iter().map(|name| name.to_string()).collect();
    job_level.insert("audio-proxy.json".to_string());
    assert_eq!(files_under(&levels), job_level);
    let mut expected: BTreeSet<String> = LEVEL_FILES.iter().map(|name| format!("{LEVELS}/{name}")).collect();
    expected.extend([format!("{LEVELS}/audio-proxy.json"), "audio-proxy.mka".to_string(), "audio-proxy.json".to_string()]);
    assert_eq!(files_under(&tuning), expected);
    for name in LEVEL_FILES {
        assert_eq!(fs::read(levels.join(name)).unwrap(), fs::read(tuning.join(LEVELS).join(name)).unwrap(), "{name}");
    }
    assert_eq!(fs::read(tuning.join("audio-proxy.mka")).unwrap(), b"lazymkv-test-proxy");
    assert_eq!(fs::read(tuning.join(LEVELS).join("audio-proxy.json")).unwrap(), fs::read(tuning.join("audio-proxy.json")).unwrap());
    let proxy = json_of(&tuning.join("audio-proxy.json"));
    assert_eq!((&proxy["format"], &proxy["slug"], &proxy["label"]), (&json!("lazymkv audio proxy v1"), &json!(id), &json!(KEY)));
    assert_eq!((&proxy["encoding"]["gain_db"], &proxy["proxy"]["file"]), (&json!(-18), &json!("audio-proxy.mka")));
    let tracks: Vec<(&Value, &Value)> =
        proxy["tracks"].as_array().unwrap().iter().map(|t| (&t["source_stream"], &t["series"])).collect();
    assert_eq!(tracks, [(&json!(1), &json!("mix")), (&json!(1), &json!("fc"))]);
    assert_eq!(fs::read_to_string(levels.join("streamhash.txt")).unwrap(), format!("0,a,MD5={MD5}\n"));
    let mix = fs::read_to_string(levels.join("main-mix.txt")).unwrap();
    assert!(mix.starts_with("# lazymkv audio levels v2: frame_ms=20 band_hz=300-3400 unit=dB floor=-100 series=main-mix file=title_t00.mkv\r\n"), "{mix}");
    let fc = fs::read_to_string(levels.join("main-fc.txt")).unwrap();
    assert!(fc.starts_with("# lazymkv audio levels v2: frame_ms=20 band_hz=300-3400 unit=dB floor=-100 series=main-fc file=title_t00.mkv\r\n"), "{fc}");
    assert_eq!(mix.split("\r\n").skip(1).collect::<Vec<_>>(), ["-20.1", "-21.4", "-100.0", "-35.6", "-19.9", ""]);
    assert!(!h.job_dir(&id).join(KEY).join("streamhash.txt").exists(), "the bare copy is the setting-off pass's");
    let pass = spawns_holding(&h, &["-/filter_complex"]);
    assert_eq!(pass.len(), 1);
    assert!(pass[0].below_normal && pass[0].args.iter().any(|a| a == "graph.txt"));
    assert_eq!(pass[0].cwd.as_deref(), Some(work(&h, &id).as_path()));
    assert!(!work(&h, &id).exists());
    assert_eq!(fs::read_dir(h.data().join("work")).unwrap().count(), 0);
}

#[test]
fn the_staged_level_folders_audio_proxy_json_is_written_last() {
    let h = harness(&[], evidence_on());
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    // A folder where the copy beside audio-proxy.mka lands: its rename fails, so the copies stop there.
    let blocker = staged(&h, &id).join("audio-proxy.json");
    h.on_spawn(&["-/filter_complex"], move || fs::create_dir_all(&blocker).unwrap());
    h.insert("tok0", "movie-direct");
    h.wait("DecisionFailed", |h| events(h, &id).iter().any(|e| matches!(e, Event::DecisionFailed { .. })));
    let tuning = staged(&h, &id);
    for name in LEVEL_FILES {
        assert!(tuning.join(LEVELS).join(name).is_file(), "{name}");
    }
    assert!(tuning.join("audio-proxy.mka").is_file());
    assert!(!tuning.join(LEVELS).join("audio-proxy.json").exists(), "C3's marker comes after every other file");
    assert!(!h.job_dir(&id).join(KEY).join(LEVELS).join("audio-proxy.json").exists());
}

#[test]
fn with_the_setting_off_step_10a_writes_only_streamhash_txt_in_both_places() {
    let h = harness(&[], json!({}));
    let id = begun_before_the_questions(&h);
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    let key_dir = h.job_dir(&id).join(KEY);
    assert_eq!(fs::read_to_string(key_dir.join("streamhash.txt")).unwrap(), format!("0,a,MD5={MD5}\n"));
    assert_eq!(files_under(&staged(&h, &id)), BTreeSet::from(["streamhash.txt".to_string()]));
    assert_eq!(fs::read(staged(&h, &id).join("streamhash.txt")).unwrap(), fs::read(key_dir.join("streamhash.txt")).unwrap());
    assert!(fs::read_dir(&key_dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with("audio-levels-")));
    let raw = h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv");
    let pass = spawns_holding(&h, &["0:a", "streamhash"]);
    assert_eq!(pass.len(), 1);
    assert_eq!(
        pass[0].args[..4],
        ["-progress", "progress.txt", "-stats_period", "5"],
        "how far it is goes into a file of its working folder"
    );
    assert_eq!(
        pass[0].args[4..],
        ["-i", raw.to_str().unwrap(), "-map", "0:a", "-c", "copy", "-f", "streamhash", "-hash", "md5", "streamhash.txt"]
    );
    assert!(pass[0].below_normal);
    assert_eq!(pass[0].cwd.as_deref(), Some(work(&h, &id).as_path()));
    assert!(spawns_holding(&h, &["-/filter_complex"]).is_empty());
}

#[test]
fn with_the_setting_off_the_streamhash_pass_is_recorded_beside_streamhash_txt() {
    let h = harness(&[ONLY_CHECKSUMS], commentaries_kept());
    let id = run_to(&h, "Filed");
    let key_dir = h.job_dir(&id).join(KEY);
    for suffix in ["", ".stderr", ".timing.jsonl", ".exit.json"] {
        assert!(key_dir.join(format!("streamhash-ffmpeg.txt{suffix}")).is_file(), "{suffix}");
    }
    assert_eq!(json_of(&key_dir.join("streamhash-ffmpeg.txt.exit.json"))["exit_code"], json!(0));
    let log = job_log(&h, &id);
    assert!(log.contains(&format!("run {KEY}/streamhash-ffmpeg.txt: ")), "{log}");
    assert!(log.contains(&format!("ended {KEY}/streamhash-ffmpeg.txt: exit 0 after ")), "{log}");
    assert!(!staged(&h, &id).join("streamhash-ffmpeg.txt").exists(), "the capture is the job folder's only");
    let news = common::news_of(&h, &id);
    let pass = ["checksums t00-00800 4096: t00-00800/streamhash-ffmpeg.txt", "checksums t00-00800 4096: measured"];
    assert_eq!(news[2..9], [&pass[..], &common::TITLE_MEASURED].concat());
}

#[test]
fn a_proxy_that_clips_at_minus_18_is_made_again_at_minus_30_and_nothing_else_changes() {
    let plain = harness(&[], evidence_on());
    let plain_id = run_to(&plain, "Filed");
    let h = harness(&["movie-direct-clip"], evidence_on());
    let id = run_to(&h, "Filed");
    let tuning = staged(&h, &id);
    assert_eq!(fs::read(tuning.join("audio-proxy.mka")).unwrap(), b"lazymkv-test-proxy-redo");
    let proxy = json_of(&tuning.join("audio-proxy.json"));
    assert_eq!((&proxy["encoding"]["gain_db"], &proxy["proxy"]["file"]), (&json!(-30), &json!("audio-proxy.mka")));
    let passes = spawns_holding(&h, &["-/filter_complex"]);
    assert_eq!(passes.len(), 2, "the first pass and the redo");
    assert!(passes[0].args.iter().any(|a| a == "null") && !passes[1].args.iter().any(|a| a == "null"), "only the first measures");
    assert_eq!(passes[1].cwd.as_deref(), Some(work(&h, &id).join("redo").as_path()));
    let (levels, plain_levels) = (h.job_dir(&id).join(KEY).join(LEVELS), plain.job_dir(&plain_id).join(KEY).join(LEVELS));
    for name in ["main-mix.txt", "main-fc.txt", "streamhash.txt", "graph.txt"] {
        assert_eq!(fs::read(levels.join(name)).unwrap(), fs::read(plain_levels.join(name)).unwrap(), "{name}");
    }
    let audio = |h: &Harness, id: &str| json_of(&h.job_dir(id).join(KEY).join("decide.json"))["audio"].clone();
    assert_eq!(audio(&h, &id), audio(&plain, &plain_id));
    let line = format!("{KEY}: the audio proxy of stream 1 (mix) clips at -18 dB, so the title's proxy is made again at -30 dB");
    assert!(job_log(&h, &id).contains(&line));
    // Both decodes say how far they are, into a file of their own working folder. The film's copy, which says it too,
    // tells it on standard output.
    let says = |spawn: &Spawn| spawn.args.windows(2).any(|pair| pair[0] == "-progress" && pair[1] != "pipe:1");
    assert_eq!(h.spawns().into_iter().filter(says).count(), passes.len());
    assert!(passes.iter().all(|pass| pass.args[..4] == ["-progress", "progress.txt", "-stats_period", "5"]));
    // The second decode says nothing of how long one takes.
    let started = [
        "rip t00-00800 4096: t00-00800/rip.txt",
        "rip t00-00800 4096: measured",
        "levels t00-00800 4096: t00-00800/pass.txt",
        "levels t00-00800 4096: measured",
        "levels t00-00800 4096: t00-00800/redo/pass.txt",
        "levels t00-00800 4096: done",
    ];
    let remux = ["remux t00-00800 4096: t00-00800/remux-ffmpeg.txt", "remux t00-00800 4096: measured"];
    assert_eq!(common::news_of(&h, &id), [&started[..], &common::TITLE_MEASURED, &remux].concat());
}

#[test]
fn a_proxy_that_clips_at_minus_30_too_keeps_no_proxy_and_job_log_names_the_stream() {
    let h = harness(&["movie-direct-clip", "movie-direct-clip-twice"], evidence_on());
    let id = run_to(&h, "Filed");
    let tuning = staged(&h, &id);
    assert!(!tuning.join("audio-proxy.mka").exists());
    let proxy = json_of(&tuning.join("audio-proxy.json"));
    assert_eq!((&proxy["proxy"], &proxy["gains_tried"], &proxy["encoding"]["gain_db"]), (&Value::Null, &json!([-18, -30]), &json!(-30)));
    assert_eq!(
        fs::read(tuning.join(LEVELS).join("audio-proxy.json")).unwrap(),
        fs::read(tuning.join("audio-proxy.json")).unwrap(),
        "the staged folder reads complete (call 22)"
    );
    let line = format!("{KEY}: the audio proxy of stream 1 (mix) clips at -30 dB too, so the dataset gets no proxy for this title");
    assert!(job_log(&h, &id).contains(&line));
    assert_eq!(spawns_holding(&h, &["-/filter_complex"]).len(), 2, "no third pass");
}

/// In a job from before the questions, and in one with answers, whose one sound track is decoded for the evidence.
#[test]
fn step_10_reads_before_step_10a_decodes() {
    for (before, settings, decode, left) in [
        (true, json!({}), "streamhash", "streamhash.txt".to_string()),
        (false, evidence_on(), "-/filter_complex", format!("{LEVELS}/manifest.txt")),
    ] {
        let h = harness(&["movie-direct-two-subs"], settings);
        let id = if before {
            begun_before_the_questions(&h)
        } else {
            h.insert("tok0", "movie-direct");
            job_id(&h)
        };
        h.wait("DecisionDone", |h| events(h, &id).iter().any(|e| matches!(e, Event::DecisionDone { .. })));
        let spawns = h.spawns();
        let worker = |s: &Spawn| s.program.file_stem().is_some_and(|stem| stem == "lazymkv-ocr");
        let last_read = spawns.iter().rposition(worker).expect("the worker ran");
        let pass = spawns.iter().position(|s| s.args.iter().any(|a| a == decode)).expect("step 10a ran");
        assert!(last_read < pass, "worker {last_read}, pass {pass}");
        assert!(h.job_dir(&id).join(KEY).join(left).is_file());
        assert_eq!(h.job_dir(&id).join(KEY).join("passes.json").is_file(), !before);
    }
}

#[test]
fn the_decision_carries_the_packet_md5s_and_the_measures_of_step_10a() {
    let h = harness(&["movie-direct-two-audio-alike"], evidence_on());
    let id = run_to(&h, "Filed");
    let doc = json_of(&h.job_dir(&id).join(KEY).join("decide.json"));
    assert_eq!(doc["decision"]["facts"]["md5_streams"], json!([1, 2]));
    assert_eq!(doc["audio"].as_array().unwrap().len(), 1);
    assert_eq!((&doc["audio"][0]["folder"], &doc["audio"][0]["frames"]), (&json!("audio-levels-20ms-1-2"), &json!(5)));
    assert_dev_renders_decide_json(&h, &id);
    // With one sound track no pass over it is due.
    let off = harness(&[], json!({}));
    let off_id = run_to(&off, "Filed");
    let off_doc = json_of(&off.job_dir(&off_id).join(KEY).join("decide.json"));
    assert_eq!((&off_doc["decision"]["facts"]["md5_streams"], &off_doc["audio"]), (&json!([]), &json!([])));
    assert_dev_renders_decide_json(&off, &off_id);
}

#[test]
fn after_a_restart_the_decision_reads_them_back_from_the_job_folder() {
    let first = harness(&[], evidence_on());
    let first_id = run_to(&first, "Filed");
    let expected = json_of(&first.job_dir(&first_id).join(KEY).join("decide.json"));
    let h = harness(&[], evidence_on());
    h.insert("tok0", "movie-direct");
    h.run_until("Decided");
    let id = h.job_ids().pop().unwrap();
    h.restart(); // resume(Decided) runs Decide alone, over read_back_inputs (design part 5.10)
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    let doc = json_of(&h.job_dir(&id).join(KEY).join("decide.json"));
    assert_eq!((&doc["audio"], &doc["decision"]["facts"]), (&expected["audio"], &expected["decision"]["facts"]));
    assert!(job_log(&h, &id).contains(&format!("{KEY}: decide inputs read back from the job folder")));
    assert_eq!(spawns_holding(&h, &["-/filter_complex"]).len(), 1, "the restart decodes nothing again");
}

#[test]
fn a_failed_ffmpeg_pass_is_decision_failed_with_its_class() {
    let h = harness(&[ONLY_CHECKSUMS, "movie-direct-ffmpeg-error"], commentaries_kept());
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) });
    assert_eq!(
        record.message.as_deref(),
        Some("t00-00800: step 10a's ffmpeg pass failed (exit 1): title_t00.mkv: Invalid data found when processing input")
    );
    assert!(!h.job_dir(&id).join(KEY).join("decide.json").exists());
    assert!(!staged(&h, &id).join("streamhash.txt").exists());
    assert!(!work(&h, &id).exists());
}

/// Runs movie-direct with `variants` to Ejected, applies `change`, lets the staging share go away and the engine start
/// again, and waits for the job to wait for its share.
fn share_lost(variants: &[&str], settings: Value, change: impl Fn(&Harness, &str)) -> (Harness, String) {
    let h = harness(variants, settings);
    h.insert("tok0", "movie-direct");
    h.run_until("Ejected");
    let id = h.job_ids().pop().unwrap();
    change(&h, &id);
    h.shares().set_reach(&h.staging().display().to_string(), Reach::Unreachable("cable out".into()));
    h.restart();
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Inspecting) });
    assert!(events(&h, &id).iter().any(|e| matches!(e, Event::DecisionFailed { failure } if failure.class == FailureClass::Output)));
    (h, id)
}

/// The share goes away during the pass that holds `needles`: the staged folder can take no file.
fn no_file_fits(h: &Harness, id: &str, needles: &[&str]) {
    let tuning = staged(h, id);
    h.on_spawn(needles, move || {
        let _ = fs::remove_dir_all(&tuning);
        fs::write(&tuning, b"").unwrap();
    });
}

#[test]
fn a_staging_share_that_stops_answering_during_step_10a_waits_as_awaiting_share() {
    // A job from before the questions, whose checksums are staged.
    let (h, id) = share_lost(&[], json!({}), |h, id| {
        without_the_questions(h, id);
        no_file_fits(h, id, &["0:a", "streamhash"]);
    });
    assert!(h.job_dir(&id).join(KEY).join("streamhash.txt").is_file(), "the job folder's copy lands first");
    // One with answers stages the evidence.
    let (h, id) = share_lost(&[], evidence_on(), |h, id| no_file_fits(h, id, &["-/filter_complex"]));
    assert!(h.job_dir(&id).join(KEY).join("passes.json").is_file());
    assert_eq!(spawns_holding(&h, &["-/filter_complex"]).len(), 1);
    // Without the evidence it stages nothing, and the decode cannot read its file.
    let (h, id) = share_lost(&["movie-direct-two-audio"], json!({}), |h, _| {
        let path = h.tools().join("ffmpeg.json");
        let mut answers = json_of(&path);
        let decode = json!({"args_contain": ["-/filter_complex"], "exit_code": 1});
        answers["responses"].as_array_mut().unwrap().insert(0, decode);
        fs::write(&path, answers.to_string()).unwrap();
    });
    assert!(h.job_dir(&id).join(KEY).join("passes.json").is_file());
    assert_eq!(spawns_holding(&h, &["-/filter_complex"]).len(), 1);
    assert!(!staged(&h, &id).exists());
}

#[test]
fn a_missing_ffmpeg_waits_as_tool_missing() {
    let h = harness(&["movie-direct-two-audio"], json!({"tool_paths": {"ffmpeg": null}}));
    let id = run_to(&h, "AwaitingTool");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Inspecting) });
    assert!(events(&h, &id).contains(&Event::ToolMissing { tool: Tool::Ffmpeg }));
    assert!(!h.job_dir(&id).join(KEY).join("decide.json").exists());
}

/// R5-code-33 (ENG-19): step 10a reads the job's own `keep_tuning_evidence`, not the engine's. The engine's settings
/// turn it off while the engine is stopped before Inspecting; the job keeps the settings it was made under.
#[test]
fn step_10a_follows_the_jobs_own_keep_tuning_evidence() {
    let h = harness(&[], evidence_on());
    h.insert("tok0", "movie-direct");
    h.run_until("Ejected");
    let id = h.job_ids().pop().unwrap();
    let path = h.data().join("settings.json");
    let mut settings = json_of(&path);
    settings["keep_tuning_evidence"] = json!(false);
    fs::write(&path, serde_json::to_vec_pretty(&settings).unwrap()).unwrap();
    h.restart();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    assert_eq!(json_of(&path)["keep_tuning_evidence"], json!(false), "the engine's own setting stayed off");
    assert!(staged(&h, &id).join(LEVELS).join("audio-proxy.json").is_file());
    assert!(staged(&h, &id).join("audio-proxy.json").is_file());
    assert!(h.job_dir(&id).join(KEY).join(LEVELS).is_dir());
    assert!(!h.job_dir(&id).join(KEY).join("streamhash.txt").exists(), "no setting-off pass ran");
}

/// A checksum pass that exits 0 and writes no hash file fails the step with Step 13's sentence.
#[test]
fn a_pass_that_leaves_no_hash_file_is_decision_failed() {
    let h = harness(&[ONLY_CHECKSUMS, "movie-direct-ffmpeg-silent"], commentaries_kept());
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) });
    assert_eq!(record.message.as_deref(), Some("t00-00800: ffmpeg wrote no streamhash.txt"));
    assert!(!h.job_dir(&id).join(KEY).join("decide.json").exists());
    assert!(!work(&h, &id).exists());
}

/// Step 10a's job.log sentence after `<key>: ` for a title whose probe lists no audio stream (T5-R66).
const NO_AUDIO: &str =
    "the file has no audio stream, so step 10a runs no ffmpeg pass and writes an empty streamhash.txt";

/// movie-direct without its audio stream (`movie-direct-no-audio`, then `variants`), the title kept in the plan by a
/// remembered decision (`remembered_no_audio`), since the 8.2 filter leaves a title without audio out as a menu loop.
fn no_audio(variants: &[&str], settings: Value) -> Harness {
    let mut overlays = vec!["movie-direct-no-audio"];
    overlays.extend_from_slice(variants);
    let h = harness(&overlays, settings);
    let fp = h.fingerprint("movie-direct");
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(h.data().join("remembered").join(format!("{fp}.json")), remembered_no_audio(&fp)).unwrap();
    h
}

/// Inserts movie-direct in tok0 and waits until the job is in `state` or Failed and that transition's line is in
/// transitions.jsonl (`common::logged_state`); a failed job fails the test with its message.
fn run_to_or_failed(h: &Harness, state: &str) -> String {
    h.insert("tok0", "movie-direct");
    let id = job_id(h);
    h.wait(state, |h| [state, "Failed"].contains(&common::logged_state(h, &id).as_str()));
    assert_eq!(h.state_of(&id), state, "{:?}", h.record(&id).message);
    id
}

/// Inserts movie-direct in tok0 and files it as `file_after_the_no_audio_hold` says.
fn filed_after_the_no_audio_hold(h: &Harness) -> String {
    h.insert("tok0", "movie-direct");
    let id = job_id(h);
    file_after_the_no_audio_hold(h, &id);
    id
}

/// Waits for the hold of a title without wanted audio (`no_wanted_audio`), approves it and waits until the job is
/// Filed; a failed job fails the test with its message.
fn file_after_the_no_audio_hold(h: &Harness, id: &str) {
    h.wait("NeedsReview", |h| ["NeedsReview", "Failed"].contains(&common::logged_state(h, id).as_str()));
    assert_eq!(h.state_of(id), "NeedsReview", "{:?}", h.record(id).message);
    let no_wanted_audio = [ReviewReason::NoWantedAudio];
    let held = |e: &Event| matches!(e, Event::DecisionDone { reasons, .. } if *reasons == no_wanted_audio);
    assert!(events(h, id).iter().any(held), "{:?}", events(h, id));
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("Filed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

/// T5-R66: a planned title whose probe lists no audio stream gets no step 10a ffmpeg pass. With the setting off, in a
/// job from before the questions, an empty streamhash.txt lands in the job folder and then the staged folder, and the
/// job files once its hold is approved.
#[test]
fn a_title_without_an_audio_stream_writes_an_empty_streamhash_txt_and_files() {
    let h = no_audio(&[], json!({}));
    let id = begun_before_the_questions(&h);
    file_after_the_no_audio_hold(&h, &id);
    let key_dir = h.job_dir(&id).join(KEY);
    assert!(key_dir.join("decide.json").is_file());
    assert_eq!(fs::read(key_dir.join("streamhash.txt")).unwrap(), b"");
    assert_eq!(files_under(&staged(&h, &id)), BTreeSet::from(["streamhash.txt".to_string()]));
    assert_eq!(fs::read(staged(&h, &id).join("streamhash.txt")).unwrap(), b"");
    assert!(spawns_holding(&h, &["0:a", "streamhash"]).is_empty());
    assert!(spawns_holding(&h, &["-/filter_complex"]).is_empty());
    let log = job_log(&h, &id);
    assert!(log.contains(&format!("{KEY}: {NO_AUDIO}")), "{log}");
    assert!(!work(&h, &id).exists());

    // With the questions answered there is nothing to measure, so nothing says that it was.
    let h = no_audio(&[], json!({}));
    let id = filed_after_the_no_audio_hold(&h);
    assert!(!h.job_dir(&id).join(KEY).join("streamhash.txt").exists() && !staged(&h, &id).exists());
    assert!(!job_log(&h, &id).contains(NO_AUDIO));
}

/// T5-R66 with the setting on: no level folder in either place, the staged streamhash.txt is the title's marker, and
/// the dataset copy lands it.
#[test]
fn with_the_setting_on_a_title_without_an_audio_stream_has_no_level_folder_and_its_dataset_copy_lands() {
    let h = no_audio(&[], evidence_on());
    let id = filed_after_the_no_audio_hold(&h);
    let (key_dir, tuning) = (h.job_dir(&id).join(KEY), staged(&h, &id));
    h.wait("the dataset copy", |h| h.record(&id).tuning_copy == Some(lazymkv_core::record::TuningCopy::Done));
    for dir in [&key_dir, &tuning] {
        let names: Vec<String> =
            fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|name| !name.starts_with("audio-levels-20ms-")), "{names:?}");
    }
    assert_eq!(files_under(&tuning), BTreeSet::from(["streamhash.txt".to_string()]));
    assert_eq!(fs::read(tuning.join("streamhash.txt")).unwrap(), b"");
    assert!(spawns_holding(&h, &["-layouts"]).is_empty());
    assert!(spawns_holding(&h, &["-/filter_complex"]).is_empty());
    let copied = h.tuning().join("dataset").join(&id).join(KEY).join("streamhash.txt");
    assert_eq!(fs::read(&copied).unwrap_or_else(|e| panic!("{}: {e}", copied.display())), b"");
}

#[test]
fn the_engines_decide_inputs_render_as_read_decide_inputs_over_the_finished_job_folder() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Filed");
    let dir = h.job_dir(&id);
    let ctx = Ctx::for_test(h.data());
    let (rec, label) = rec_folder(&ctx, &dir.join(KEY).display().to_string()).unwrap_or_else(|r| panic!("{}", r.line));
    let options = PlanOptions {
        settings: Some(dir.join("settings.json")),
        tmdb_search: Some(dir.join("tmdb-search.json")),
        tmdb_record: Some(dir.join("tmdb-record.json")),
        remembered: None,
        overrides: None,
        again: None,
        sessions: None,
        planned: None,
    };
    let read = read_decide_inputs(&ctx, &rec, &label, None, None, &options).unwrap_or_else(|r| panic!("{}", r.line));
    let mut written = json_of(&dir.join(KEY).join("decide.json"));
    let object = written.as_object_mut().unwrap();
    object.remove("audio_rule_version");
    object.remove("lazymkv_version");
    assert_eq!(
        dumps(&written, Style::INDENT1_ASCII),
        dumps(&serde_json::to_value(decide_doc(&read)).unwrap(), Style::INDENT1_ASCII)
    );
}

#[test]
fn a_lookup_pending_job_decides_with_the_refreshed_plan() {
    let h = harness(&["movie-direct-lookup-late"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "Filed");
    let record = h.record(&id);
    let persisted = serde_json::to_value(record.plan.as_ref().unwrap()).unwrap();
    assert_eq!(persisted["identity"]["lookup_pending"], json!(false));
    let doc = json_of(&h.job_dir(&id).join(KEY).join("decide.json"));
    // RP-4: the plan section carries the persisted refreshed plan.
    assert_eq!(doc["plan"]["plan"], persisted);
}

/// A remembered decision for movie-direct's disc `fp` whose one title, the feature 00800.mpls, keeps its one audio
/// stream (English DTS-HD MA 5.1, signature position 0) first and as the default (spec 5, 11 "Override tracks").
fn remembered_keep(fp: &str) -> String {
    format!(concat!(
        r#"{{"format":"lazymkv remembered v1","fingerprint":"{fp}","tmdb":{{"kind":"movie","id":900001}},"titles":[{{"#,
        r#""source_file":"00800.mpls","dvd_title":null,"segment_map":"1","seconds":7150,"role":{{"role":"feature"}},"#,
        r#""audio":[{{"signature":{{"kind":"audio","language":"eng","codec":"dts-hd-ma","channels":6,"position":0}},"#,
        r#""action":"keep","order":0,"default":true}}],"subtitles":[]}}]}}"#), fp = fp)
}

/// `remembered_keep` without its audio entry: a remembered decision for movie-direct's disc `fp` whose one title, the
/// feature 00800.mpls, has no audio stream (`movie-direct-no-audio`).
fn remembered_no_audio(fp: &str) -> String {
    format!(concat!(
        r#"{{"format":"lazymkv remembered v1","fingerprint":"{fp}","tmdb":{{"kind":"movie","id":900001}},"titles":[{{"#,
        r#""source_file":"00800.mpls","dvd_title":null,"segment_map":"1","seconds":7150,"role":{{"role":"feature"}},"#,
        r#""audio":[],"subtitles":[]}}]}}"#), fp = fp)
}

/// Ruling T4-R21, the second half of engine.md's V14 item, accepted with no code: Decide reads only the job's own
/// copy (R-B1), so a copy Plan could not write plans with the remembered identity and titles, decides without the
/// track overrides (audio part 0.95, not the Keep's 1.00), and job.log names the copy.
#[test]
fn an_unwritable_remembered_copy_decides_without_overrides_and_logs_it() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(h.data().join("remembered").join(format!("{fp}.json")), remembered_keep(&fp)).unwrap();
    h.insert("tok0", "movie-direct");
    h.run_until("Scanned");
    let id = format!("{}-1", fp.to_ascii_lowercase());
    let dir = h.job_dir(&id);
    fs::create_dir_all(dir.join(format!("remembered.json{}", lazymkv_platform::TEMP_SUFFIX))).unwrap();
    h.restart();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    assert_eq!(h.record(&id).plan.unwrap().identity.step, IdentityStep::Remembered);
    assert!(!dir.join("remembered.json").exists());
    let doc = json_of(&dir.join(KEY).join("decide.json"));
    assert_eq!(doc["decision"]["decision"]["audio"]["confidence"], json!(0.95));
    let log = fs::read_to_string(dir.join("job.log")).unwrap();
    assert!(log.contains(&format!("{}: ", dir.join("remembered.json").display())), "{log}");
}

/// The PR #6 review's V14 (spec 5, F10, RR1-14): a remembered decision's track overrides reach decide.json. The Keep
/// covers the title's only audio stream, so the audio part is 1.00 (0.95 without it); the track confidence stays 0.95,
/// the case of a title with no English subtitle stream. The filed file is the one without the override, and decide.json
/// is what `read_decide_inputs` renders over the finished job folder with the job's remembered.json (R-B1).
#[test]
fn a_remembered_decisions_track_overrides_reach_decide_json() {
    let plain = harness(&[], json!({}));
    let plain_id = run_to(&plain, "Filed");
    let plain_doc = json_of(&plain.job_dir(&plain_id).join(KEY).join("decide.json"));
    assert_eq!(plain_doc["decision"]["decision"]["audio"]["confidence"], json!(0.95));

    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(h.data().join("remembered").join(format!("{fp}.json")), remembered_keep(&fp)).unwrap();
    let id = run_to(&h, "Filed");
    let dir = h.job_dir(&id);
    let doc = json_of(&dir.join(KEY).join("decide.json"));
    let decision = &doc["decision"]["decision"];
    assert_eq!(decision["audio"]["confidence"], json!(1.0));
    assert_eq!(decision["confidences"]["track"], json!(0.95));
    assert_eq!(decision["layout"], plain_doc["decision"]["decision"]["layout"]);
    assert_eq!(decision["audio"]["kept"], plain_doc["decision"]["decision"]["audio"]["kept"]);
    let record = h.record(&id);
    assert_eq!(Path::new(&record.titles[0].filed.as_ref().unwrap().path), final_path(&h).as_path());

    let ctx = Ctx::for_test(h.data());
    let (rec, label) = rec_folder(&ctx, &dir.join(KEY).display().to_string()).unwrap_or_else(|r| panic!("{}", r.line));
    // The replay files the engine reads, as `lazymkvctl decide` is given them (the engine's replay_options).
    let given = |name: &str| Some(dir.join(name)).filter(|path| path.is_file());
    assert!(given("remembered.json").is_some());
    let options = PlanOptions {
        settings: given("settings.json"),
        tmdb_search: given("tmdb-search.json"),
        tmdb_record: given("tmdb-record.json"),
        remembered: given("remembered.json"),
        overrides: None,
        again: None,
        sessions: None,
        planned: None,
    };
    let read = read_decide_inputs(&ctx, &rec, &label, None, None, &options).unwrap_or_else(|r| panic!("{}", r.line));
    let mut written = doc.clone();
    let object = written.as_object_mut().unwrap();
    object.remove("audio_rule_version");
    object.remove("lazymkv_version");
    assert_eq!(
        dumps(&written, Style::INDENT1_ASCII),
        dumps(&serde_json::to_value(decide_doc(&read)).unwrap(), Style::INDENT1_ASCII)
    );
}

/// The final review of review round 1 (C6; R-B1, RR1-14): the engine's first-pass Decide, which holds the probe it
/// ran, reads the job's remembered.json, never the data folder's file. That file is removed after the job is planned
/// and ejected, and the engine restarted before the file phase, so the Decide that follows runs over the probe of its
/// own run: decide.json still carries the job copy's Keep (audio part 1.00), and no read-back line is written.
#[test]
fn a_first_pass_decide_applies_the_jobs_remembered_copy_not_the_data_folders_file() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    let data_copy = h.data().join("remembered").join(format!("{fp}.json"));
    fs::create_dir_all(data_copy.parent().unwrap()).unwrap();
    fs::write(&data_copy, remembered_keep(&fp)).unwrap();
    h.insert("tok0", "movie-direct");
    h.run_until("Ejected");
    let id = h.job_ids().pop().unwrap();
    let dir = h.job_dir(&id);
    assert!(dir.join("remembered.json").is_file());
    assert!(!dir.join(KEY).join("decide.json").exists());
    fs::remove_file(&data_copy).unwrap();
    h.restart();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    let doc = json_of(&dir.join(KEY).join("decide.json"));
    assert_eq!(doc["decision"]["decision"]["audio"]["confidence"], json!(1.0));
    let log = fs::read_to_string(dir.join("job.log")).unwrap();
    assert!(!log.contains("decide inputs read back"), "{log}");
}

/// Design part 10.2 steps 3 to 5 (S32 removed): both English PGS streams are read, their text and crops land in the
/// staged folder, the counts in the job folder, and decide's subtitles section is the text rule's.
#[test]
fn two_english_subtitle_streams_are_read_by_the_worker_and_decided_with_their_text() {
    let h = two_subs(&[], json!({}));
    let id = held(&h);
    let label = h.job_dir(&id).join(KEY);
    let doc = json_of(&label.join("decide.json"));
    assert_eq!(doc["subtitles"]["reading"], json!("subs-ocr"));
    let streams: Vec<(i64, String, i64)> = doc["subtitles"]["streams"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["n"].as_i64().unwrap(), s["status"].as_str().unwrap().to_string(), s["events"].as_i64().unwrap()))
        .collect();
    assert_eq!(streams, [(0, "read".to_string(), 2), (1, "read".to_string(), 2)]);
    assert!(unread_notes(&h, &id).is_empty());
    assert_eq!(files_under(&label.join("subs-ocr")), set(&["sub-0.frames.json", "sub-1.frames.json", "summary.json"]));
    let frames = json_of(&label.join("subs-ocr").join("sub-0.frames.json"));
    let keys: Vec<&str> = frames[1].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!((frames.as_array().unwrap().len(), keys, &frames[1]["lines"]),
               (2, vec!["frame", "file", "t", "pts", "chars", "lines", "markers"], &json!(2)));
    let staged = staged_ocr(&h, &id);
    assert_eq!(files_under(&staged), set(&[
        "s0/f-000001000.png", "s0/f-000005000.png", "s1/f-000002000.png", "s1/f-000006000.png",
        "sub-0.ocr.jsonl", "sub-0.run.json", "sub-1.ocr.jsonl", "sub-1.run.json", "summary.json",
    ]));
    assert_eq!(fs::read(staged.join("sub-0.ocr.jsonl")).unwrap(), fs::read(h.tools().join("records-s0.txt")).unwrap());
    assert!(!work_of(&h, &id).exists());
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(!log.contains("subtitle evidence (step 10) is not built in this version"), "{log}");
}

/// Design part 10.7, K2, R5-code-35: one run per stream, the next only after the last ended, below normal with
/// RTEN_NUM_THREADS=3 alone, in the title's work folder with the job's sub_clear_max_bytes.
#[test]
fn the_worker_runs_once_per_english_or_no_language_stream_one_at_a_time_below_normal_with_rten_num_threads_3() {
    let h = two_subs(&[], json!({}));
    let id = decided(&h);
    let work = work_of(&h, &id);
    let spawns = ocr_spawns(&h);
    assert_eq!(spawns.len(), 2);
    for (n, spawn) in spawns.iter().enumerate() {
        let want = [
            work.join("evidence.mks").to_string_lossy().into_owned(),
            "--stream".to_string(),
            n.to_string(),
            "--clear-max".to_string(),
            "64".to_string(),
            "--out".to_string(),
            work.join(format!("s{n}")).to_string_lossy().into_owned(),
        ];
        assert_eq!(spawn.args, want);
        assert_eq!(spawn.program, h.tools().join(format!("lazymkv-ocr{}", std::env::consts::EXE_SUFFIX)));
        assert_eq!(spawn.env, [("RTEN_NUM_THREADS".to_string(), "3".to_string())]);
        assert!(spawn.below_normal);
        assert_eq!(spawn.memory_limit, Some(WORKER_MEMORY_LIMIT));
    }
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let at = |needle: &str| log.find(needle).unwrap_or_else(|| panic!("job.log lacks {needle}: {log}"));
    assert!(at("run lazymkv-ocr s0: ") < at("ended lazymkv-ocr s0: exit 0 after "));
    assert!(at("ended lazymkv-ocr s0: exit 0 after ") < at("run lazymkv-ocr s1: "));
    assert!(at("run lazymkv-ocr s1: ") < at("ended lazymkv-ocr s1: exit 0 after "));
}

/// Design part 10.8, T5-R9, T5-R58: past its cap the worker is killed, its partial output deleted, and the note's
/// detail counts its whole records; the note raises no review, so the decision's reviews are those of the same folders
/// with the unread streams taken out.
#[test]
fn a_worker_past_its_cap_leaves_the_stream_unread_with_its_note_and_no_review() {
    let h = two_subs(&CAP, json!({}));
    let id = decided(&h);
    assert_eq!(unread_notes(&h, &id)[0], unread(2, &cap_reason_of(3)));
    assert_eq!(files_under(&staged_ocr(&h, &id)), set(&["summary.json"]));
    assert!(!work_of(&h, &id).exists());
    let mut inputs = read_back(&h, &id, None);
    assert_eq!(inputs.file.unread, Ok(vec![(0, cap_reason_of(3)), (1, cap_reason_of(3))]));
    inputs.file.unread = Ok(Vec::new());
    let DecisionEntry::Results(without) = decide_doc(&inputs).decision else { panic!("the decision was skipped") };
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    assert_eq!(decision.reviews, without.decision.reviews);
    assert!(without.decision.notes.iter().all(|noted| noted.note != Note::SubtitleTextUnread));
}

/// Review Focus 2, T5-R9: a kill in the middle of a record counts only the whole records before it.
#[test]
fn a_killed_worker_with_a_torn_last_record_counts_only_whole_records() {
    let h = two_subs(&CAP, json!({}));
    let records = fs::read_to_string(h.tools().join("records-cap-s1.txt")).unwrap();
    assert_eq!((records.matches('\n').count(), records.ends_with('\n')), (3, false), "the fixture's fourth record is torn");
    let id = decided(&h);
    assert_eq!(unread_notes(&h, &id)[1], unread(3, &cap_reason_of(3)));
}

/// Review Focus 2, T5-R8, design part 10.12: a panic's standard error can hold text, so the reason is the exit code
/// alone and the sentinel reaches no job file, engine.log or the snapshot; no capture file reaches the job folder.
#[test]
fn a_worker_that_panics_leaves_the_stream_unread_with_its_exit_code_and_no_stderr_text() {
    let h = two_subs(&["movie-direct-two-subs-panic"], json!({}));
    assert!(fs::read_to_string(h.tools().join("panic-s1.txt")).unwrap().contains(SENTINEL));
    let id = held(&h);
    assert_eq!(unread_notes(&h, &id), [unread(3, "lazymkv-ocr exited with code 101")]);
    let jobs = h.data().join("jobs");
    assert_eq!(holding(&jobs, SENTINEL), Vec::<String>::new());
    assert!(!h.engine_log().contains(SENTINEL));
    assert!(!Client::open(&h).snapshot().to_string().contains(SENTINEL));
    assert!(files_under(&jobs).iter().all(|name| !name.contains("capture")), "{:?}", files_under(&jobs));
}

/// Notes A1 and call 10, T6-R2: the worker runs under the memory limit and no other tool of the job does. The job is
/// stopped at its DecisionDone, as the worker test above does, by which point the scan and the rip, the header's read,
/// step 10's subtitle copy and packet lists, the worker and step 10a's ffmpeg passes have all run.
#[test]
fn only_the_worker_runs_under_a_memory_limit() {
    let h = two_subs(&[], evidence_on());
    decided(&h);
    let spawns = h.spawns();
    let stem = |spawn: &Spawn| spawn.program.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let stems: BTreeSet<String> = spawns.iter().map(stem).collect();
    assert!(stems.is_superset(&set(&["ffmpeg", "ffprobe", "lazymkv-ocr", "makemkvcon64"])), "{stems:?}");
    for spawn in &spawns {
        let want = (stem(spawn) == "lazymkv-ocr").then_some(WORKER_MEMORY_LIMIT);
        assert_eq!(spawn.memory_limit, want, "{}", spawn.program.display());
    }
}

/// T6-R3: after a worker that exited with a code that is none of its own, job.log names the memory limit in force,
/// once, after that stream's `ended` line; a stream that was read gets no such line.
#[test]
fn a_worker_that_exits_with_a_code_logs_the_memory_limit_in_force() {
    let h = two_subs(&["movie-direct-two-subs-panic"], json!({}));
    let id = held(&h);
    assert_eq!(unread_notes(&h, &id), [unread(3, "lazymkv-ocr exited with code 101")]);
    let log = job_log(&h, &id);
    let line = memory_limit_line(1);
    assert_eq!(log.matches(&line).count(), 1, "{log}");
    let ended = log.find("ended lazymkv-ocr s1: exit 101").unwrap_or_else(|| panic!("job.log lacks s1's end: {log}"));
    assert!(ended < log.find(&line).unwrap(), "{log}");
    assert!(!log.contains("lazymkv-ocr s0 was started with a memory limit"), "{log}");
}

/// T6-R3's job.log line for stream `n`, which says who enforces the limit (the review of pull request #21 (X2)).
fn memory_limit_line(n: usize) -> String {
    let limit = "a memory limit of 2147483648 bytes, which only Windows enforces (design part 5.3)";
    format!("lazymkv-ocr s{n} was started with {limit}")
}

/// T6-R3, the review of pull request #21 (X2): a worker killed by its time cap may have met the memory limit and been
/// held past the cap by Windows Error Reporting, so each such stream gets the line once, after its `ended` line.
#[test]
fn a_worker_killed_by_its_cap_logs_the_memory_limit_in_force() {
    let h = two_subs(&CAP, json!({}));
    let id = decided(&h);
    assert_eq!(unread_notes(&h, &id), [unread(2, &cap_reason_of(3)), unread(3, &cap_reason_of(3))]);
    let log = job_log(&h, &id);
    for n in 0..2 {
        let line = memory_limit_line(n);
        assert_eq!(log.matches(&line).count(), 1, "{log}");
        let end = format!("ended lazymkv-ocr s{n}: ");
        let ended = log.find(&end).unwrap_or_else(|| panic!("job.log lacks s{n}'s end: {log}"));
        assert!(ended < log.find(&line).unwrap(), "{log}");
    }
}

/// T6-R3, the review of pull request #21 (X2): a stream the worker refused (exit 3 with its reason line) and a stream
/// it read get no memory-limit line.
#[test]
fn a_refused_stream_and_a_read_stream_log_no_memory_limit() {
    let h = two_subs(&["movie-direct-two-subs-refused"], json!({}));
    let id = decided(&h);
    assert_eq!(unread_notes(&h, &id), [unread(3, REFUSAL)]);
    let log = job_log(&h, &id);
    assert!(log.contains("ended lazymkv-ocr s1: exit 3 after "), "{log}");
    assert!(!log.contains("was started with a memory limit"), "{log}");
}

/// Review Focus 2, design part 10.3: records the listing does not have leave the stream unread with numbers only.
#[test]
fn a_worker_that_writes_more_records_than_events_is_unread_by_the_cross_check() {
    let h = two_subs(&["movie-direct-two-subs-extra"], json!({}));
    let id = decided(&h);
    assert_eq!(unread_notes(&h, &id)[1], unread(3, "3 events recorded, 2 listed"));
    assert!(!staged_ocr(&h, &id).join("sub-1.ocr.jsonl").exists());
}

/// Design part 10.3, call 24: the sizes are compared too, never count and order alone.
#[test]
fn a_size_disagreement_with_ffprobe_leaves_the_stream_unread() {
    let h = two_subs(&["movie-direct-two-subs-extra"], json!({}));
    let id = decided(&h);
    assert_eq!(unread_notes(&h, &id)[0], unread(2, "event 1: size 1300 recorded, 1200 listed"));
    assert!(!staged_ocr(&h, &id).join("sub-0.ocr.jsonl").exists());
}

/// T5-R8, call 5: exit 3's first standard error line is the note's reason.
#[test]
fn an_exit_3_refusal_is_the_notes_reason() {
    let h = two_subs(&["movie-direct-two-subs-refused"], json!({}));
    let id = decided(&h);
    assert_eq!(unread_notes(&h, &id), [unread(3, REFUSAL)]);
}

/// T5-R8, Step 11 item e: a worker that exits 0 and writes no records leaves each stream unread with that sentence.
#[test]
fn a_worker_that_exits_0_without_records_leaves_each_stream_unread() {
    let h = two_subs(&["movie-direct-two-subs-silent"], json!({}));
    let id = decided(&h);
    assert_eq!(
        unread_notes(&h, &id),
        [unread(2, "lazymkv-ocr wrote no sub-0.ocr.jsonl"), unread(3, "lazymkv-ocr wrote no sub-1.ocr.jsonl")]
    );
    assert_eq!(files_under(&staged_ocr(&h, &id)), set(&["summary.json"]));
    assert!(!work_of(&h, &id).exists());
}

/// Design parts 10.8, 10.12, P19: an unread stream's partial records go; summary.json says why, with its exit code,
/// in the job folder and, byte for byte, in the staged folder.
#[test]
fn an_unread_stream_keeps_no_records_and_summary_json_says_why() {
    let h = two_subs(&["movie-direct-two-subs-panic"], json!({}));
    let id = decided(&h);
    let label = h.job_dir(&id).join(KEY);
    let staged = staged_ocr(&h, &id);
    assert_eq!(files_under(&staged), set(&[
        "s0/f-000001000.png", "s0/f-000005000.png", "sub-0.ocr.jsonl", "sub-0.run.json", "summary.json",
    ]));
    assert!(!label.join("subs-ocr").join("sub-1.frames.json").exists());
    let summary = json_of(&label.join("subs-ocr").join("summary.json"));
    let index = json_of(&label.join("subs").join("index.json"));
    let s1 = &summary["streams"][1];
    assert_eq!((&s1["n"], &s1["codec"], &s1["read"], &s1["why"], &s1["exit"]),
               (&json!(1), &index[1]["codec"], &json!(false), &json!("lazymkv-ocr exited with code 101"), &json!(101)));
    assert_eq!((&summary["streams"][0]["read"], &summary["streams"][0]["exit"]), (&json!(true), &json!(0)));
    assert_eq!(fs::read(staged.join("summary.json")).unwrap(), fs::read(label.join("subs-ocr").join("summary.json")).unwrap());
}

/// T5-R51: the title's subtitles section is the unread line, with no text, and the read stream's records are kept.
#[test]
fn a_title_with_an_unread_stream_has_the_unread_line_as_its_subtitles_section() {
    let h = two_subs(&["movie-direct-two-subs-refused"], json!({}));
    let id = decided(&h);
    let decide = h.job_dir(&id).join(KEY).join("decide.json");
    assert_eq!(json_of(&decide)["subtitles"], json!({"skipped": format!("stream s1 eng: not read by the engine: {REFUSAL}")}));
    assert!(!fs::read_to_string(&decide).unwrap().contains(SENTINEL));
    let staged = staged_ocr(&h, &id);
    assert!(fs::read_to_string(staged.join("sub-0.ocr.jsonl")).unwrap().contains(SENTINEL));
    assert!(!staged.join("sub-1.ocr.jsonl").exists());
}

/// T5-R59: the job's own sub_clear_max_bytes reaches the worker, the cross-check and the subtitles section, so a
/// 50-byte packet is an event at 40 for all three. (The text's reviews stay out at any threshold but 64: dev's
/// `text_decisions` uses no text when `settings.text_rule()` is not the default, RP15.) Dev's readers, given the job's
/// settings.json and the staged text, count at the same threshold and render decide.json (R-B1; T5-R59 as amended at
/// the review of pull request 16).
#[test]
fn a_job_whose_clear_max_is_not_64_decides_with_the_workers_events() {
    let h = two_subs(&["movie-direct-two-subs-clear-40"], json!({"sub_clear_max_bytes": 40}));
    let id = decided(&h);
    for spawn in ocr_spawns(&h) {
        assert!(spawn.args.windows(2).any(|pair| pair == ["--clear-max", "40"]), "{:?}", spawn.args);
    }
    assert!(unread_notes(&h, &id).is_empty());
    let staged = fs::read_to_string(staged_ocr(&h, &id).join("sub-1.ocr.jsonl")).unwrap();
    assert_eq!(staged.lines().count(), 3);
    let doc = json_of(&h.job_dir(&id).join(KEY).join("decide.json"));
    assert_eq!((&doc["subtitles"]["streams"][0]["events"], &doc["subtitles"]["streams"][1]["events"]), (&json!(2), &json!(3)));
    let read = read_back(&h, &id, Some(&staged_ocr(&h, &id)));
    let mut written = doc.clone();
    let object = written.as_object_mut().unwrap();
    object.remove("audio_rule_version");
    object.remove("lazymkv_version");
    assert_eq!(
        dumps(&written, Style::INDENT1_ASCII),
        dumps(&serde_json::to_value(decide_doc(&read)).unwrap(), Style::INDENT1_ASCII)
    );
}

/// T5-R12: the staged summary.json, C3's marker, lands only after the job folder's: when the job folder's cannot be
/// written the step fails and the staged folder holds the streams' files but no summary.json.
#[test]
fn the_staged_summary_json_is_written_after_the_job_folders() {
    let h = two_subs(&[], json!({}));
    let id = job_id(&h);
    let blocker = h.job_dir(&id).join(KEY).join("subs-ocr").join("summary.json");
    let s1 = work_of(&h, &id).join("s1").display().to_string();
    let made = blocker.clone();
    h.on_spawn(&[&s1], move || fs::create_dir_all(&made).unwrap());
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) });
    let message = record.message.unwrap();
    assert!(message.starts_with(&format!("{}: ", blocker.display())), "{message}");
    let staged = staged_ocr(&h, &id);
    assert!(staged.join("sub-0.ocr.jsonl").is_file() && staged.join("sub-1.ocr.jsonl").is_file());
    assert!(!staged.join("summary.json").exists());
    assert!(!work_of(&h, &id).exists());
}

/// Design part 10.12 item 3: the text is in the staged folder and in no file under jobs\, engine.log or the snapshot.
#[test]
fn no_ocr_text_reaches_the_job_folder_logs_state_or_snapshot() {
    let h = two_subs(&[], json!({}));
    let id = held(&h);
    assert!(fs::read_to_string(staged_ocr(&h, &id).join("sub-0.ocr.jsonl")).unwrap().contains(SENTINEL));
    assert_eq!(holding(&h.data().join("jobs"), SENTINEL), Vec::<String>::new());
    assert!(!h.engine_log().contains(SENTINEL));
    assert!(!Client::open(&h).snapshot().to_string().contains(SENTINEL));
}

/// T5-R57: the worker's capture is written to the work folder only and deleted with it.
#[test]
fn no_worker_capture_reaches_the_job_folder() {
    let h = two_subs(&[], json!({}));
    let id = decided(&h);
    for root in [h.data().join("jobs"), h.staging().to_path_buf()] {
        let files = files_under(&root);
        assert!(files.iter().all(|name| !name.contains("capture")), "{files:?}");
    }
    assert!(!work_of(&h, &id).exists());
}

/// Design part 10.7, ENG-13: a cancel kills the running worker, deletes its partial files and ends the job as
/// cancelled by the owner.
#[test]
fn a_cancel_kills_the_worker_and_deletes_its_work_folder() {
    let h = two_subs(&["movie-direct-two-subs-cap"], json!({}));
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", "movie-direct");
    h.deliver();
    let id = job_id(&h);
    let first = work_of(&h, &id).join("s0").join("sub-0.ocr.jsonl");
    h.wait("the worker's first records", |_| first.is_file());
    c.ok("cancel", json!({"job": id}));
    let record = h.record(&id);
    assert!(matches!(record.state, State::Failed { class: FailureClass::Unknown, .. }), "{:?}", record.state);
    assert_eq!(record.message.as_deref(), Some("cancelled by the owner"));
    h.wait("the work folder removed", |h| !work_of(h, &id).exists());
    assert_eq!(files_under(&staged_ocr(&h, &id)), BTreeSet::new());
}

/// T5-R8: a worker that is not beside the engine fails the decision before any extraction.
#[test]
fn a_missing_worker_fails_the_decision_with_ocr_missing() {
    let h = two_subs(&[], json!({}));
    fs::remove_file(h.tools().join(format!("lazymkv-ocr{}", std::env::consts::EXE_SUFFIX))).unwrap();
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) });
    assert_eq!(record.message.as_deref(), Some("lazymkv-ocr is not beside the engine, so step 10 cannot read subtitles"));
    assert!(!h.staging().join(&id).join("evidence").exists());
    assert!(ocr_spawns(&h).is_empty());
}

const TWO_SUBS: &str = "movie-direct-two-subs";
/// What stands behind the sentence of a rip that lacks something, or is in another way not as MakeMKV wrote it.
const RETRY_ONCE: &str =
    ". Retry copies the same rip once more: if the numbers stay the same, the disc has to be ripped again";

/// Inserts movie-direct and waits until its Decide, or the step before it, fed DecisionDone or DecisionFailed; until
/// Task 15 a title that needs step 10 fails there with S32's sentence.
fn until_decided(h: &Harness) -> String {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    let decided = |h: &Harness| {
        h.transitions(&id).iter().any(|line| {
            matches!(line.event, Some(Event::DecisionDone { .. }) | Some(Event::DecisionFailed { .. }))
        })
    };
    h.wait("the decision", decided);
    h.settle();
    id
}

/// The arguments of every run that copies subtitles out, in order: `ffmpeg`'s with `pipe:1`, where it says how far it
/// is, into an `.mks` file.
fn subtitle_copies(h: &Harness) -> Vec<Vec<String>> {
    spawns_with(h, "pipe:1").into_iter().filter(|args| args.last().is_some_and(|to| to.ends_with(".mks"))).collect()
}

/// The arguments of every spawn holding the argument `word` exactly, in order.
fn spawns_with(h: &Harness, word: &str) -> Vec<Vec<String>> {
    h.spawns().into_iter().filter(|s| s.args.iter().any(|a| a == word)).map(|s| s.args).collect()
}

/// `<staging>/<id>/evidence/<KEY>.mks` and the staged raw file `<staging>/<id>/rip/<KEY>/title_t00.mkv`.
fn evidence_and_raw(h: &Harness, id: &str) -> (PathBuf, PathBuf) {
    let job = h.staging().join(id);
    (job.join("evidence").join(format!("{KEY}.mks")), job.join("rip").join(KEY).join("title_t00.mkv"))
}

#[test]
fn step_10_writes_the_evidence_file_the_subtitle_index_and_one_packet_list_per_stream() {
    let h = harness(&[TWO_SUBS], json!({}));
    let id = until_decided(&h);
    let (evidence, raw) = evidence_and_raw(&h, &id);
    assert_eq!(fs::read(&evidence).unwrap(), b"lazymkv-test-mks");
    assert_eq!(subtitle_copies(&h), vec![evidence_args(&evidence, &[2, 3], &raw)]);
    assert_eq!(spawns_with(&h, "-select_streams"), vec![packets_args(0, &evidence), packets_args(1, &evidence)]);
    let dir = h.job_dir(&id).join(KEY);
    for (record, said) in
        [("evidence-ffmpeg.txt", "copy-progress.txt"), ("evidence-ffmpeg.txt.stderr", "evidence-report.txt")]
    {
        assert_eq!(fs::read(dir.join(record)).unwrap(), fs::read(h.tools().join(said)).unwrap(), "{record}");
    }
    assert!(!dir.join("evidence-mkvmerge.txt").exists());
    for n in 0..2 {
        let packets = dir.join("subs").join(format!("sub-{n}.packets.json"));
        assert_eq!(fs::read(&packets).unwrap(), fs::read(h.tools().join(format!("packets-s{n}.json"))).unwrap());
        assert!(dir.join("subs").join(format!("sub-{n}.packets.json.exit.json")).is_file());
    }
    let index = dir.join("subs").join("index.json");
    let track = |n: u32| {
        json!({"n": n, "track_id": n + 2, "language": "eng", "codec": "HDMV PGS", "track_name": null, "forced": false,
               "default": false})
    };
    assert_eq!(json_of(&index), json!([track(0), track(1)]));
    assert!(fs::read_to_string(&index).unwrap().ends_with("}\n]\n"), "pretty JSON and a final newline");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains(&format!("run {KEY}/evidence-ffmpeg.txt: ")), "{log}");
    assert!(log.contains(&format!("ended {KEY}/subs/sub-1.packets.json: exit 0 after ")), "{log}");
}

#[test]
fn probe_summary_json_holds_its_seven_keys_and_no_remux_test_key() {
    let h = harness(&[TWO_SUBS], json!({}));
    let id = until_decided(&h);
    let path = h.job_dir(&id).join(KEY).join("probe-summary.json");
    let summary = json_of(&path);
    let keys: Vec<&str> = summary.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["ok", "result", "file", "file_bytes", "subtitle_tracks", "evidence_bytes", "evidence_ms"]);
    let (_, raw) = evidence_and_raw(&h, &id);
    assert_eq!(
        (&summary["ok"], &summary["result"], &summary["file"]),
        (&json!(true), &json!("ok"), &json!(raw.display().to_string()))
    );
    assert_eq!((&summary["file_bytes"], &summary["subtitle_tracks"]), (&json!(16), &json!(2)));
    assert_eq!(summary["evidence_bytes"], json!(16));
    assert!(summary["evidence_ms"].is_u64(), "{summary}");
    assert!(fs::read_to_string(&path).unwrap().ends_with("}\n"));
}

#[test]
fn a_title_with_one_english_subtitle_stream_runs_no_extraction() {
    let h = harness(&["movie-direct-one-sub"], json!({}));
    let id = until_decided(&h);
    assert!(subtitle_copies(&h).is_empty() && spawns_with(&h, "-select_streams").is_empty());
    assert!(!h.staging().join(&id).join("evidence").exists());
    let dir = h.job_dir(&id).join(KEY);
    for absent in ["subs", "probe-summary.json", "evidence-ffmpeg.txt"] {
        assert!(!dir.join(absent).exists(), "{absent}");
    }
}

/// With the tuning evidence on, the subtitles are read whenever the file holds two English streams. A forced-only one
/// that MakeMKV left out without a message is not in the file, so it does not count.
#[test]
fn a_forced_only_stream_dropped_without_a_message_is_not_extracted() {
    let h = harness(&["movie-direct-one-sub"], evidence_on());
    common::more_subtitles(&h, 3, &[("eng", "6144")]);
    let id = until_decided(&h);
    assert!(subtitle_copies(&h).is_empty() && spawns_with(&h, "-select_streams").is_empty());
    assert!(!h.job_dir(&id).join(KEY).join("subs").exists());
    assert!(is_decided(&h, &id));
}

/// FM-R9: `ffmpeg` ends with 1 after any failure, so nothing it wrote is read: not a file that looks whole, beside a
/// report that names every packet, and none where it wrote no file.
#[test]
fn exit_1_fails_the_subtitle_copy() {
    for (scenario, wrote) in
        [("movie-direct-two-subs-extract-exit-1", true), ("movie-direct-two-subs-extract-error", false)]
    {
        let h = harness(&[TWO_SUBS, scenario], json!({}));
        let id = until_decided(&h);
        let record = h.record(&id);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) };
        assert_eq!(record.state, failed, "{scenario}");
        assert_eq!(record.message.as_deref(), Some("ffmpeg exited with code 1"), "{scenario}");
        assert_eq!(evidence_and_raw(&h, &id).0.is_file(), wrote, "{scenario}");
        assert!(spawns_with(&h, "-select_streams").is_empty(), "{scenario}");
        let dir = h.job_dir(&id).join(KEY);
        let summary = json_of(&dir.join("probe-summary.json"));
        let result = (&summary["ok"], &summary["result"]);
        assert_eq!(result, (&json!(false), &json!("FAILED: ffmpeg exited with code 1")), "{scenario}");
        let sizes = (&summary["subtitle_tracks"], &summary["evidence_bytes"]);
        assert_eq!(sizes, (&json!(2), &Value::Null), "{scenario}");
        assert!(!dir.join("subs").join("index.json").exists(), "{scenario}");
    }
}

/// FM-R9: `ffprobe` can stop at a read error without a word and with exit code 0. So each listing must hold the packets
/// that `ffmpeg` says it wrote, and where `ffmpeg` does not say it for a track nothing vouches for its listing.
#[test]
fn a_listing_shorter_than_the_copy_decides_nothing() {
    let short = |h: &Harness| {
        let path = h.tools().join("packets-s1.json");
        let mut listing = json_of(&path);
        listing["packets"].as_array_mut().unwrap().pop();
        fs::write(&path, listing.to_string()).unwrap();
    };
    let unnamed = |h: &Harness| {
        let path = h.tools().join("evidence-report.txt");
        let report = fs::read_to_string(&path).unwrap();
        let without: Vec<&str> = report.lines().filter(|line| !line.contains("Output stream #0:1 ")).collect();
        assert_eq!(without.len() + 1, report.lines().count());
        fs::write(&path, without.join("\n")).unwrap();
    };
    let changes: [(&dyn Fn(&Harness), &str); 2] = [
        (&short, "subtitle stream s:1: ffprobe listed 2 packets, ffmpeg wrote 3"),
        (&unnamed, "subtitle stream s:1: ffmpeg did not say how many packets it wrote"),
    ];
    for (change, message) in changes {
        let h = harness(&[TWO_SUBS], json!({}));
        change(&h);
        let id = until_decided(&h);
        let record = h.record(&id);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) };
        assert_eq!(record.state, failed, "{message}");
        assert_eq!(record.message.as_deref(), Some(message));
        assert!(ocr_spawns(&h).is_empty(), "{message}: the subtitles were read");
        let dir = h.job_dir(&id).join(KEY);
        assert!(!dir.join("subs").join("index.json").exists() && !dir.join("decide.json").exists(), "{message}");
    }
}

/// `copy_only` of no packet at all.
fn copy_none_of(h: &Harness, n: usize) {
    copy_only(h, n, 0);
}

/// Of the subtitle track `n` of `TWO_SUBS` only `packets` could be read, and no picture is among them: the subtitle
/// copy's report says so, of the rip and of the new file, `ffprobe` lists as many, and the worker finds no event.
fn copy_only(h: &Harness, n: usize, packets: usize) {
    let path = h.tools().join("evidence-report.txt");
    let mut report = fs::read_to_string(&path).unwrap();
    for (stream, done) in [(n + 2, "read"), (n, "muxed")] {
        let full = format!("#0:{stream} (subtitle): 3 packets {done} (12000 bytes)");
        assert_eq!(report.matches(&full).count(), 1, "{full}: {report}");
        let bytes = 50 * packets;
        report = report.replace(&full, &format!("#0:{stream} (subtitle): {packets} packets {done} ({bytes} bytes)"));
    }
    fs::write(&path, report).unwrap();
    let packet = json!({"pts_time": "4.000000", "duration_time": "1.500000", "size": "50"});
    let listing = json!({"packets": vec![packet; packets]});
    fs::write(h.tools().join(format!("packets-s{n}.json")), listing.to_string()).unwrap();
    fs::write(h.tools().join(format!("records-s{n}.txt")), "").unwrap();
    let path = h.tools().join(format!("run-s{n}.json"));
    let mut run = json_of(&path);
    for number in ["events", "distinct", "rows"] {
        run[number] = json!(0);
    }
    fs::write(&path, run.to_string()).unwrap();
}

/// `copy_none_of` for both tracks, with `ffprobe` refusing to list one, as it does with a file in which no track has a
/// packet ("End of file").
fn copy_nothing(h: &Harness) {
    for (n, stream) in ["s:0", "s:1"].into_iter().enumerate() {
        copy_none_of(h, n);
        common::change_answer(h, "ffprobe.json", &["-select_streams", stream], |answer| {
            answer["exit_code"] = json!(1);
        });
    }
}

/// Gives the two subtitle tracks of the rip these numbers of MakeMKV's; None leaves a track without one.
fn makemkv_wrote(h: &Harness, packets: [Option<u64>; 2]) {
    let mut rip = common::ident_of(&h.tools().join(common::RAW_HEADER));
    let tracks = rip["tracks"].as_array_mut().unwrap().iter_mut().filter(|track| track["type"] == "subtitles");
    for (track, packets) in tracks.zip(packets) {
        if let Some(packets) = packets {
            track["properties"]["tag_number_of_frames"] = json!(packets.to_string());
        }
    }
    common::write_header(h, common::RAW_HEADER, &rip);
}

fn is_decided(h: &Harness, id: &str) -> bool {
    events(h, id).iter().any(|event| matches!(event, Event::DecisionDone { .. }))
}

/// A title whose subtitle tracks are all empty, by MakeMKV's numbers too or without them. FFmpeg says so and writes a
/// file without a block, which `ffprobe` would refuse. So nothing is listed, and the film goes on as with one empty
/// track beside a full one.
#[test]
fn subtitle_tracks_that_are_all_empty_are_not_listed() {
    for numbers in [[None, None], [Some(0), Some(0)], [None, Some(0)]] {
        let h = harness(&[TWO_SUBS], json!({}));
        copy_nothing(&h);
        makemkv_wrote(&h, numbers);
        let id = until_decided(&h);
        assert!(is_decided(&h, &id), "{numbers:?}: {:?}", h.record(&id).message);
        assert!(spawns_with(&h, "-select_streams").is_empty(), "ffprobe was asked for a listing");
        let dir = h.job_dir(&id).join(KEY);
        for n in 0..2 {
            assert_eq!(json_of(&dir.join("subs").join(format!("sub-{n}.packets.json"))), json!({"packets": []}));
        }
        assert_eq!(json_of(&dir.join("subs").join("index.json")).as_array().unwrap().len(), 2);
        assert_eq!(json_of(&dir.join("probe-summary.json"))["ok"], json!(true));
        let line = format!("{KEY}: ffmpeg found no packet in the 2 subtitle tracks, so there is nothing to list");
        assert_eq!(job_log(&h, &id).matches(&line).count(), 1, "{}", job_log(&h, &id));
    }
}

/// One empty track beside a full one goes on as such when MakeMKV counted no packet of it either, or gave no number.
#[test]
fn an_empty_subtitle_track_beside_a_full_one_is_an_empty_one() {
    for numbers in [[None, None], [Some(3), Some(0)], [Some(3), None]] {
        let h = harness(&[TWO_SUBS], json!({}));
        copy_none_of(&h, 1);
        makemkv_wrote(&h, numbers);
        let id = until_decided(&h);
        assert!(is_decided(&h, &id), "{numbers:?}: {:?}", h.record(&id).message);
        assert_eq!(spawns_with(&h, "-select_streams").len(), 2);
    }
}

/// FM-R36: a track of which FFmpeg read fewer packets than MakeMKV wrote is one that the rip has lost, wholly or in
/// part, and no empty one, also beside a full one. The title fails before anything is listed or decided. The share may
/// have cut the read short, so a Retry can mend it.
#[test]
fn a_subtitle_track_that_the_rip_has_lost_fails_the_title() {
    let lacks = |n: usize, wrote: u64| {
        format!("subtitle stream s:{n}: MakeMKV wrote {wrote} packets, ffmpeg could read 0")
    };
    let lost_picture = "a part of subtitle stream s:1: MakeMKV wrote 2 packets, ffmpeg could read 1";
    // What could be read of each track: 3 packets are a full one.
    for (read, numbers, told) in [
        ([0, 0], [Some(3), Some(2)], format!("{}; {}", lacks(0, 3), lacks(1, 2))),
        // The one without a number may be empty. The other is lost.
        ([0, 0], [None, Some(3)], lacks(1, 3)),
        ([3, 0], [Some(3), Some(3)], lacks(1, 3)),
        ([0, 3], [Some(3), Some(3)], lacks(0, 3)),
        // A forced track of one picture and the packet that clears it. Without the picture it reads as empty.
        ([3, 1], [Some(3), Some(2)], lost_picture.to_string()),
    ] {
        let h = harness(&[TWO_SUBS], json!({}));
        makemkv_wrote(&h, numbers);
        let names = |n| [format!("packets-s{n}.json"), format!("records-s{n}.txt"), format!("run-s{n}.json")];
        let names = (0..2).flat_map(names).chain(["evidence-report.txt", "ffprobe.json"].map(String::from));
        let whole: Vec<_> = names.map(|name| h.tools().join(name)).map(|f| (fs::read(&f).unwrap(), f)).collect();
        if read == [0, 0] {
            copy_nothing(&h);
        } else {
            (0..2).filter(|n| read[*n] < 3).for_each(|n| copy_only(&h, n, read[n]));
        }
        let id = until_decided(&h);
        let record = h.record(&id);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) };
        assert_eq!(record.state, failed, "{numbers:?}, read {read:?}");
        assert_eq!(record.message, Some(format!("the rip lacks {told}{RETRY_ONCE}")));
        assert!(spawns_with(&h, "-select_streams").is_empty(), "ffprobe was asked for a listing");
        assert!(!is_decided(&h, &id) && !h.job_dir(&id).join(KEY).join("subs").join("index.json").exists());
        assert!(files_under(h.library()).is_empty());

        // The next copy reads 3 packets of each track, for a track of 2 more than MakeMKV says, which is no fault here.
        for (bytes, file) in whole {
            fs::write(file, bytes).unwrap();
        }
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("retry", json!({"job": id}));
        h.wait("the decision", |h| is_decided(h, &id));
    }
}

/// Only FFmpeg's own word makes a track an empty one. Where it met a place in the rip that it could not read, the
/// packets may have been there.
#[test]
fn empty_subtitle_tracks_of_a_damaged_rip_are_listed() {
    let h = harness(&[TWO_SUBS], json!({}));
    copy_nothing(&h);
    let path = h.tools().join("evidence-report.txt");
    let hole = "[matroska,webm @ 0x1] [error] 0x00 at pos 9 (0x9) invalid as first byte of an EBML number";
    fs::write(&path, format!("{hole}\n{}", fs::read_to_string(&path).unwrap())).unwrap();
    let id = until_decided(&h);
    let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) };
    assert_eq!(h.record(&id).state, failed);
    assert_eq!(h.record(&id).message.as_deref(), Some("subtitle stream s:0: ffprobe exited with code 1"));
}

/// FM-R31, design part 10.7: a cancel or a forced stop ends the running copy, and the job ends as cancelled by the
/// owner, not with what a killed copy says.
#[test]
fn a_cancel_or_a_forced_stop_during_the_subtitle_copy_ends_as_cancelled() {
    for forced in [false, true] {
        let h = two_subs(&["movie-direct-two-subs-extract-hang"], json!({}));
        let mut c = Client::open(&h);
        c.snapshot();
        h.insert("tok0", "movie-direct");
        h.deliver();
        let id = job_id(&h);
        let (evidence, _) = evidence_and_raw(&h, &id);
        h.wait("the copy's file", |_| evidence.is_file());
        if forced {
            assert_eq!(c.ok("shutdown", json!({"force": true})), Value::Null);
            assert_eq!(c.line(), None);
        } else {
            c.ok("cancel", json!({"job": id}));
            h.settle();
        }
        let record = h.record(&id);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) };
        assert_eq!(record.state, failed, "forced: {forced}");
        assert_eq!(record.message.as_deref(), Some("cancelled by the owner"), "forced: {forced}");
        // One event, the one that a cancel gives in this step, and none for the copy that was killed.
        let failures = events(&h, &id).iter().filter(|event| matches!(event, Event::DecisionFailed { .. })).count();
        assert_eq!(failures, 1, "forced: {forced}: {:?}", events(&h, &id));
        assert!(spawns_with(&h, "-select_streams").is_empty(), "forced: {forced}");
    }
}

/// Step 10 needs `ffmpeg` too: a film with one sound track has no other pass that would ask for it.
#[test]
fn a_missing_ffmpeg_before_the_subtitle_copy_waits_as_tool_missing() {
    let h = harness(&[TWO_SUBS], json!({}));
    let ffmpeg = h.tools().join(exe_name(Tool::Ffmpeg));
    // Removed when the probe starts, so only step 10 finds it missing.
    h.on_spawn(&["-show_streams"], move || fs::remove_file(&ffmpeg).unwrap());
    let id = run_to(&h, "AwaitingTool");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Inspecting) });
    let found = events(&h, &id);
    let probed = found.iter().position(|e| *e == Event::ProbeDone).expect("the probe ran");
    let missing = found.iter().position(|e| *e == Event::ToolMissing { tool: Tool::Ffmpeg });
    assert!(missing.is_some_and(|missing| probed < missing), "{found:?}");
    assert!(spawns_with(&h, "-select_streams").is_empty());
}

/// Ruling T5-R56: a write error on the staging share during step 10 waits for the share, as RipTitle's does.
#[test]
fn a_staging_share_that_stops_answering_during_the_extraction_waits_as_awaiting_share() {
    let h = harness(&[TWO_SUBS], json!({}));
    h.insert("tok0", "movie-direct");
    h.run_until("Inspecting");
    let id = h.job_ids().pop().unwrap();
    let folder = h.staging().join(&id).join("evidence");
    fs::write(&folder, b"").unwrap(); // a file where the evidence folder goes, so creating it fails
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".into()));
    h.restart();
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Inspecting) });
    let share = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
    assert!(events(&h, &id).contains(&Event::DecisionFailed { failure: share }));
    let message = record.message.unwrap();
    assert!(message.starts_with(&format!("{}: ", folder.display())), "{message}");
    assert!(subtitle_copies(&h).is_empty());
}

#[test]
fn a_collision_holds_the_job_with_path_collision_and_keeps_the_path() {
    let h = harness(&[], json!({}));
    let target = final_path(&h);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"already here").unwrap();
    let id = run_to(&h, "NeedsReview");
    let record = h.record(&id);
    assert_eq!(record.state, State::NeedsReview { held: Held::DispositionGate });
    assert_eq!(record.collisions.iter().map(PathBuf::from).collect::<Vec<_>>(), vec![target.clone()]);
    assert!(record.titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::PathCollision));
    assert_eq!(fs::read(&target).unwrap(), b"already here");
    assert_eq!(fs::read_dir(h.library().join(".lazymkv-partial")).map(|d| d.count()).unwrap_or(0), 0);
}

/// R24.c2: the library facts lead the decision to an edition-named path, and the collision there holds the job.
#[test]
fn a_collision_at_the_path_the_library_facts_lead_to_holds_the_job() {
    let h = harness(&[], json!({"edition_style": "jellyfin"}));
    let folder = "Synthetic Movie (2001) {tmdb-900001}";
    let target = h.library().join(folder).join(format!("{folder} - 1080p Theatrical Cut.mkv"));
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"already here").unwrap();
    let id = run_to(&h, "NeedsReview");
    let record = h.record(&id);
    assert_eq!(record.state, State::NeedsReview { held: Held::DispositionGate });
    let decision = record.titles[0].decision.as_ref().unwrap();
    assert!(decision.reviews.contains(&ReviewReason::PathCollision), "{:?}", decision.reviews);
    assert_eq!(decision.path.as_ref().map(|path| PathBuf::from(&path.path)), Some(target.clone()));
    assert_eq!(record.collisions.iter().map(PathBuf::from).collect::<Vec<_>>(), vec![target.clone()]);
    assert_eq!(fs::read(&target).unwrap(), b"already here");
    assert_eq!(fs::read_dir(h.library().join(".lazymkv-partial")).map(|d| d.count()).unwrap_or(0), 0);
}

/// `<library>/.lazymkv-partial/<job id>-<KEY>.mkv.partial`, the job's partial file (design part 5.7 step 13).
fn partial_of(h: &Harness, id: &str) -> PathBuf {
    h.library().join(".lazymkv-partial").join(format!("{id}-{KEY}.mkv.partial"))
}

/// `<staging>/<job id>/replaced`, where "replace" moves the existing file (phase 3 design, part 6.7).
fn replaced_of(h: &Harness, id: &str) -> PathBuf {
    h.staging().join(id).join("replaced")
}

/// Asserts the job is held at the gate for a collision found at filing (phase 3 design, part 6.7): FileCollided with
/// path_collision, the title's decision and the last needs_review notification holding it, `target` in
/// `record.collisions`, and no partial file left.
fn assert_held_at_filing(h: &Harness, id: &str, target: &Path) {
    h.settle();
    let record = h.record(id);
    assert_eq!(record.state, State::NeedsReview { held: Held::DispositionGate });
    let collided = |e: &Event| matches!(e, Event::FileCollided { reasons } if reasons.contains(&ReviewReason::PathCollision));
    assert!(events(h, id).iter().any(collided), "{:?}", events(h, id));
    assert!(record.titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::PathCollision));
    assert_eq!(record.collisions.iter().map(PathBuf::from).collect::<Vec<_>>(), vec![target.to_path_buf()]);
    let last = h.notifications().into_iter().last().unwrap();
    assert!(
        matches!(&last.event, NotifyEvent::NeedsReview { reasons } if reasons.contains(&ReviewReason::PathCollision)),
        "{:?}",
        last.event
    );
    assert!(!partial_of(h, id).exists());
    assert_eq!(fs::read_dir(h.library().join(".lazymkv-partial")).map(|d| d.count()).unwrap_or(0), 0);
}

/// Approves the held job with `overrides` (phase 3 design, part 6.7) and waits until it is Filed or Failed.
fn approve_and_finish(h: &Harness, id: &str, overrides: Value) {
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    h.settle();
}

/// The held job's final path, as its decision gives it.
fn decided_path(h: &Harness, id: &str) -> String {
    h.record(id).titles[0].decision.clone().unwrap().path.unwrap().path
}

/// LIB-8 (phase 3 design, part 6.7; P3-T11): a file written at the final path while the job is in Remuxing holds the
/// job with path_collision at filing instead of failing it; the partial file is deleted and the file found is kept.
#[test]
fn a_file_that_appears_before_the_rename_holds_the_job_with_path_collision() {
    let h = harness(&[], json!({}));
    let target = final_path(&h);
    let late = target.clone();
    h.on_spawn(&common::FILE_HEADER, move || {
        fs::create_dir_all(late.parent().unwrap()).unwrap();
        fs::write(&late, b"late").unwrap();
    });
    let id = run_to(&h, "NeedsReview");
    assert_held_at_filing(&h, &id, &target);
    assert_eq!(fs::read(&target).unwrap(), b"late");
}

/// Ruling T33-R9: a put-back landing a stopped run left, and its checked copy's partial, are gone after the job's
/// DeletePartialFile runs (here at the hold for a collision found at filing); another job's landing stays.
#[test]
fn a_partial_file_delete_also_removes_a_put_back_landing() {
    let h = harness(&[], json!({}));
    let target = final_path(&h);
    let partials = h.library().join(".lazymkv-partial");
    let id = job_id(&h);
    let own = [".put-back.partial", ".put-back.partial.partial"].map(|end| partials.join(format!("{id}-{KEY}{end}")));
    let other = partials.join(format!("{:032x}-1-{KEY}.put-back.partial", 0xabc));
    let (late, left, others) = (target.clone(), own.clone(), other.clone());
    h.on_spawn(&common::FILE_HEADER, move || {
        fs::create_dir_all(late.parent().unwrap()).unwrap();
        fs::write(&late, b"late").unwrap();
        for path in &left {
            fs::write(path, b"stopped run").unwrap();
        }
        fs::write(&others, b"other").unwrap();
    });
    assert_eq!(run_to(&h, "NeedsReview"), id);
    h.settle();
    for path in &own {
        assert!(!path.exists(), "{}", path.display());
    }
    assert_eq!(fs::read(&other).unwrap(), b"other");
    assert_eq!(fs::read(&target).unwrap(), b"late");
}

/// Phase 3 design, part 6.7: "keep both" files the new copy under the next copy label and leaves the existing file.
#[test]
fn keep_both_files_under_the_copy_label() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let target = final_path(&h);
    approve_and_finish(&h, &id, json!({"collision": [{"path": decided_path(&h, &id), "action": "keep_both"}]}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let folder = "Synthetic Movie (2001) {tmdb-900001}";
    let copy = h.library().join(folder).join(format!("{folder} - 1080p 2.mkv"));
    assert_eq!(fs::read(&copy).unwrap(), b"lazymkv-test-mkv");
    assert_eq!(fs::read(&target).unwrap(), b"already here");
    assert!(!replaced_of(&h, &id).exists());
}

/// `<library>/<film folder>/<film folder> - 1080p <n>.mkv`, the stand-in film's copy-labelled path `n` (phase 3 design,
/// part 6.7).
fn copy_path(h: &Harness, n: u32) -> PathBuf {
    let folder = "Synthetic Movie (2001) {tmdb-900001}";
    h.library().join(folder).join(format!("{folder} - 1080p {n}.mkv"))
}

/// Phase 3 design, part 6.7 (P3-T11b): "keep both" with the copy-2 path taken too files under the next free copy
/// label, copy 3, and leaves both earlier files as they were.
#[test]
fn keep_both_with_copy_2_taken_files_as_copy_3() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let (copy, next) = (copy_path(&h, 2), copy_path(&h, 3));
    fs::write(&copy, b"second").unwrap();
    approve_and_finish(&h, &id, json!({"collision": [{"path": decided_path(&h, &id), "action": "keep_both"}]}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(PathBuf::from(decided_path(&h, &id)), next);
    assert_eq!(fs::read(&next).unwrap(), b"lazymkv-test-mkv");
    assert_eq!(fs::read(final_path(&h)).unwrap(), b"already here");
    assert_eq!(fs::read(&copy).unwrap(), b"second");
    assert_eq!(h.record(&id).titles[0].filed.as_ref().map(|filed| PathBuf::from(&filed.path)), Some(next));
    assert!(!partial_of(&h, &id).exists());
}

/// Phase 3 design, part 6.7 (P3-T11b, LIB-8's hook): a file written at the copy-2 path after a keep-both Decide and
/// before the rename holds the job with path_collision and is kept; the second approval, with the keep-both answer
/// still in review.json, files under copy 3.
#[test]
fn a_file_that_appears_at_the_copy_path_before_the_rename_holds_the_job() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let (copy, next) = (copy_path(&h, 2), copy_path(&h, 3));
    let late = copy.clone();
    h.on_spawn(&common::FILE_HEADER, move || {
        if !late.exists() {
            fs::write(&late, b"late").unwrap();
        }
    });
    let answer = json!({"collision": [{"path": decided_path(&h, &id), "action": "keep_both"}]});
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answer}));
    let collided = |h: &Harness| events(h, &id).iter().any(|e| matches!(e, Event::FileCollided { .. }));
    h.wait("FileCollided", collided);
    h.settle();
    // The hold at Decide recorded the plain path first; the hold at filing adds the copy-2 path.
    let record = h.record(&id);
    assert_eq!(record.state, State::NeedsReview { held: Held::DispositionGate });
    let held_by =
        |e: &Event| matches!(e, Event::FileCollided { reasons } if reasons.contains(&ReviewReason::PathCollision));
    assert!(events(&h, &id).iter().any(held_by), "{:?}", events(&h, &id));
    assert!(record.titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::PathCollision));
    assert!(record.collisions.iter().any(|path| PathBuf::from(path) == copy), "{:?}", record.collisions);
    assert!(!partial_of(&h, &id).exists());
    assert_eq!(fs::read(&copy).unwrap(), b"late");
    assert_eq!(fs::read(final_path(&h)).unwrap(), b"already here");
    assert!(!next.exists());
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&next).unwrap(), b"lazymkv-test-mkv");
    assert_eq!(fs::read(&copy).unwrap(), b"late");
    assert_eq!(fs::read(final_path(&h)).unwrap(), b"already here");
}

/// Phase 3 design, part 6.7: "replace" moves the existing file into `<staging>/<job>/replaced/`, byte for byte under
/// its own name, then files the job's file at the final path.
#[test]
fn replace_moves_the_existing_file_into_the_jobs_staging_folder_and_files() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let target = final_path(&h);
    approve_and_finish(&h, &id, json!({"collision": [{"path": decided_path(&h, &id), "action": "replace"}]}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
    let name = target.file_name().unwrap().to_str().unwrap().to_string();
    assert_eq!(files_under(&replaced_of(&h, &id)), set(&[&name]));
    assert_eq!(fs::read(replaced_of(&h, &id).join(&name)).unwrap(), b"already here");
}

/// The "replace" answer for the file at `path` that the job's sheet shows, as `answers_of` makes it.
fn replace_as_shown(c: &mut Client, id: &str, path: &str) -> Value {
    let doc = c.ok("review", json!({"job": id}));
    let items = doc["titles"][0]["items"].as_array().unwrap();
    let item = items.iter().find(|item| item["kind"] == json!("collision")).unwrap_or_else(|| panic!("{doc}"));
    assert!(item["file"]["bytes"].is_u64() && item["file"]["modified_unix"].is_u64(), "{doc}");
    json!({"collision": [{"path": path, "action": "replace", "file": item["file"]}]})
}

/// RP-E83: "replace" is for the file that was shown. Another one that has its place by then, told by its size or by the
/// moment it was written, is not moved: the job is held again, the answer is forgotten, and the sheet shows the file
/// that is there now, which the next "replace" moves.
#[test]
fn replace_moves_only_the_file_that_was_shown() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let (target, path) = (final_path(&h), decided_path(&h, &id));
    let another = || fs::write(&target, b"another movie").unwrap();
    let written_again = || {
        let file = fs::OpenOptions::new().write(true).open(&target).unwrap();
        let at = file.metadata().unwrap().modified().unwrap();
        file.set_modified(at + Duration::from_secs(10)).unwrap();
    };
    let changes: [&dyn Fn(); 2] = [&another, &written_again];
    let mut c = Client::open(&h);
    c.snapshot();
    for (round, change) in (1..).zip(changes) {
        let answer = replace_as_shown(&mut c, &id, &path);
        change();
        let before = events(&h, &id).len();
        c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answer}));
        h.wait("held again or filed", |h| {
            events(h, &id).len() > before && ["NeedsReview", "Filed", "Failed"].contains(&h.state_of(&id).as_str())
        });
        h.settle();
        assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::DispositionGate }, "round {round}");
        assert_eq!(fs::read(&target).unwrap(), b"another movie");
        assert!(!replaced_of(&h, &id).exists());
        assert_eq!(collision_answers(&h, &id), vec![]);
        let line = format!(
            "{KEY}: {path} holds another file than the one that was to be replaced; the job is held for review with \
             path_collision and its partial file is deleted"
        );
        let log = job_log(&h, &id);
        assert_eq!(log.lines().filter(|l| *l == line).count(), round, "{log}");
    }
    let answer = replace_as_shown(&mut c, &id, &path);
    approve_and_finish(&h, &id, answer);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
    let name = target.file_name().unwrap();
    assert_eq!(fs::read(replaced_of(&h, &id).join(name)).unwrap(), b"another movie");
}

/// Phase 3 design, part 6.7: a "replace" answer with nothing at the final path any more files the job and makes no
/// `replaced` folder.
#[test]
fn replace_with_nothing_at_the_path_any_more_just_files() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let target = final_path(&h);
    fs::remove_file(&target).unwrap();
    approve_and_finish(&h, &id, json!({"collision": [{"path": decided_path(&h, &id), "action": "replace"}]}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
    assert!(!replaced_of(&h, &id).exists());
}

/// Phase 3 design, part 6.7: a move into `replaced` that fails (here a file stands where the folder goes) gives
/// FileFailed { Unknown } naming both paths, and the library file and the partial file are as they were.
#[test]
fn a_replaced_file_that_cannot_be_moved_fails_the_step_and_leaves_both_files() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let target = final_path(&h);
    let replaced = replaced_of(&h, &id);
    fs::create_dir_all(replaced.parent().unwrap()).unwrap();
    fs::write(&replaced, b"in the way").unwrap();
    approve_and_finish(&h, &id, json!({"collision": [{"path": decided_path(&h, &id), "action": "replace"}]}));
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    let failed = |e: &Event| matches!(e, Event::FileFailed { failure } if failure.class == FailureClass::Unknown);
    assert!(events(&h, &id).iter().any(failed), "{:?}", events(&h, &id));
    let message = record.message.unwrap_or_default();
    assert!(message.contains(&target.display().to_string()), "{message}");
    assert!(message.contains(&replaced.display().to_string()), "{message}");
    assert_eq!(fs::read(&target).unwrap(), b"already here");
    assert_eq!(fs::read(partial_of(&h, &id)).unwrap(), b"lazymkv-test-mkv");
    assert_eq!(fs::read(&replaced).unwrap(), b"in the way");
}

/// Whether `from` is a file in a `replaced` folder: the put-back's rename, not the partial file's.
fn from_replaced(from: &Path) -> bool {
    from.parent().and_then(Path::file_name).is_some_and(|name| name == "replaced")
}

/// Ruling T32-E22: the rename of the job's file fails (not for a file at the path) after "replace" moved the library
/// file aside; the library file is put back at its path, byte for byte, with one job.log line, `replaced` holds
/// nothing, and the step fails as before.
#[test]
fn a_rename_that_fails_after_the_move_puts_the_library_file_back() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let target = final_path(&h);
    h.file_rename_with(|from, _| (!from_replaced(from)).then(|| Err(std::io::Error::other("the share hiccuped"))));
    approve_and_finish(&h, &id, json!({"collision": [{"path": decided_path(&h, &id), "action": "replace"}]}));
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    let message = record.message.unwrap_or_default();
    let partial = partial_of(&h, &id);
    let head = format!("{} could not be renamed to {}: the share hiccuped", partial.display(), decided_path(&h, &id));
    assert_eq!(message, head);
    assert_eq!(fs::read(&target).unwrap(), b"already here");
    assert!(replaced_of(&h, &id).is_dir());
    assert_eq!(files_under(&replaced_of(&h, &id)), set(&[]));
    assert_eq!(fs::read(&partial).unwrap(), b"lazymkv-test-mkv");
    let name = target.file_name().unwrap().to_str().unwrap().to_string();
    let moved = replaced_of(&h, &id).join(&name);
    let line = format!(
        "{KEY}: the rename failed, so the library file moved to {} was put back at {}",
        moved.display(),
        decided_path(&h, &id)
    );
    assert_eq!(job_log(&h, &id).lines().filter(|l| *l == line).count(), 1, "{}", job_log(&h, &id));
}

/// Ruling T32-E22: when the put-back fails too, the library file stays in `replaced`, and the failure sentence and
/// job.log end with where it is.
#[test]
fn a_put_back_that_fails_says_where_the_library_file_is() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let target = final_path(&h);
    h.file_rename_with(|_, _| Some(Err(std::io::Error::other("the share hiccuped"))));
    approve_and_finish(&h, &id, json!({"collision": [{"path": decided_path(&h, &id), "action": "replace"}]}));
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    let name = target.file_name().unwrap().to_str().unwrap().to_string();
    let moved = replaced_of(&h, &id).join(&name);
    let tail = format!("The library file that was at {} is now at {}.", decided_path(&h, &id), moved.display());
    let message = record.message.unwrap_or_default();
    assert!(message.ends_with(&tail), "{message}");
    assert!(job_log(&h, &id).lines().any(|line| line.ends_with(&tail)), "{}", job_log(&h, &id));
    assert!(!target.exists());
    assert_eq!(fs::read(&moved).unwrap(), b"already here");
    assert_eq!(fs::read(partial_of(&h, &id)).unwrap(), b"lazymkv-test-mkv");
}

/// Ruling T32-E22: a file that appears at the path after the move holds the job (the library file cannot be put back
/// without replacing it), and the hold's job.log line ends with where the library file is.
#[test]
fn a_file_that_appears_after_the_move_holds_the_job_and_says_where_the_library_file_is() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let target = final_path(&h);
    h.file_rename_with(|from, to| {
        if !from_replaced(from) && !to.exists() {
            fs::write(to, b"late").unwrap();
        }
        None
    });
    let answer = json!({"collision": [{"path": decided_path(&h, &id), "action": "replace"}]});
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answer}));
    h.wait("FileCollided", |h| events(h, &id).iter().any(|e| matches!(e, Event::FileCollided { .. })));
    h.settle();
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::DispositionGate });
    let name = target.file_name().unwrap().to_str().unwrap().to_string();
    let moved = replaced_of(&h, &id).join(&name);
    let tail = format!("The library file that was at {} is now at {}.", decided_path(&h, &id), moved.display());
    let log = job_log(&h, &id);
    let held_line = log.lines().rev().find(|line| line.contains("the job is held for review with path_collision"));
    assert!(held_line.is_some_and(|line| line.ends_with(&tail)), "{log}");
    assert_eq!(fs::read(&target).unwrap(), b"late");
    assert_eq!(fs::read(&moved).unwrap(), b"already here");
}

/// The collision answers of the job folder's review.json, as `[path, action]` pairs.
fn collision_answers(h: &Harness, id: &str) -> Vec<(String, String)> {
    let review = json_of(&h.job_dir(id).join("review.json"));
    let answers = review["overrides"]["collision"].as_array().cloned().unwrap_or_default();
    let text = |value: &Value| value.as_str().unwrap().to_string();
    answers.iter().map(|a| (text(&a["path"]), text(&a["action"]))).collect()
}

/// T33-R7: the hold for a file that appears after the move forgets the replace answer for the path, so an approval
/// with no answer holds the job again with path_collision and the file that appeared is kept, and the sheet asks
/// again with the collision item and the file's size.
#[test]
fn a_file_that_appears_after_the_move_is_asked_again() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let target = final_path(&h);
    h.file_rename_with(|from, to| {
        if !from_replaced(from) && !to.exists() {
            fs::write(to, b"late").unwrap();
        }
        None
    });
    let path = decided_path(&h, &id);
    let answer = json!({"collision": [{"path": path, "action": "replace"}]});
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answer}));
    h.wait("FileCollided", |h| events(h, &id).iter().any(|e| matches!(e, Event::FileCollided { .. })));
    h.settle();
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::DispositionGate });
    assert_eq!(collision_answers(&h, &id), vec![], "the replace answer is forgotten");
    let line = format!("{KEY}: the earlier answer for {path} is forgotten, so the sheet asks again");
    assert_eq!(job_log(&h, &id).lines().filter(|l| *l == line).count(), 1, "{}", job_log(&h, &id));
    // An approval with no answer is held again with path_collision, and the file that appeared stays.
    let before = events(&h, &id).len();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": {}}));
    h.wait("held again", |h| events(h, &id).len() > before && h.state_of(&id) == "NeedsReview");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::NeedsReview { held: Held::DispositionGate });
    assert!(record.titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::PathCollision));
    assert_eq!(fs::read(&target).unwrap(), b"late");
    let doc = c.ok("review", json!({"job": id}));
    let items = doc["titles"][0]["items"].as_array().unwrap();
    let collision = items.iter().find(|item| item["kind"] == json!("collision")).unwrap_or_else(|| panic!("{doc}"));
    let file: Vec<&str> = collision["evidence"].as_array().unwrap().iter().filter(|e| e["kind"] == json!("file"))
        .map(|e| e["text"].as_str().unwrap()).collect();
    assert_eq!(file.len(), 1, "{doc}");
    assert!(file[0].starts_with("4 bytes, "), "{file:?}");
}

/// T33-R7: once the job files, its replace answer is forgotten and its track answer stays.
#[test]
fn a_used_replace_answer_is_forgotten_once_the_job_files() {
    let h = two_subs(&[], json!({}));
    let id = held(&h);
    let (_, stream, mut answer) = two_subs_drop_answer(&h, &id);
    answer["collision"] = json!([{"path": decided_path(&h, &id), "action": "replace"}]);
    approve_and_finish(&h, &id, answer);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(collision_answers(&h, &id), vec![]);
    let review = json_of(&h.job_dir(&id).join("review.json"));
    let subtitles = review["overrides"]["subtitles"].as_array().unwrap();
    assert!(subtitles.iter().any(|s| s["stream"] == json!(stream) && s["action"] == json!("drop")), "{review}");
    let line = "the replace answers of this filing are used and forgotten";
    assert_eq!(job_log(&h, &id).lines().filter(|l| *l == line).count(), 1, "{}", job_log(&h, &id));
}

/// T33-R7: a keep-both answer stays once the job files, so a job filed under a copy label is filed there again.
#[test]
fn a_keep_both_answer_stays_after_the_job_files() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    let path = decided_path(&h, &id);
    approve_and_finish(&h, &id, json!({"collision": [{"path": path, "action": "keep_both"}]}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(collision_answers(&h, &id), vec![(path, "keep_both".to_string())]);
    assert!(!job_log(&h, &id).contains("forgotten"), "{}", job_log(&h, &id));
}

#[test]
fn filed_records_path_size_mtime_and_filed_unix() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Filed");
    h.settle();
    let target = final_path(&h);
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
    let mtime = fs::metadata(&target).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let record = h.record(&id);
    let filed = record.titles[0].filed.clone().unwrap();
    assert_eq!((PathBuf::from(&filed.path), filed.size, filed.mtime_unix), (target.clone(), 16, mtime));
    assert_eq!(record.titles[0].in_library, record.titles[0].filed);
    assert_eq!(record.filed_unix, Some(h.host().now_unix()));
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|n| n.event).collect();
    assert_eq!(sent, vec![NotifyEvent::DiscDone, NotifyEvent::Filed]);
    assert!(h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv").is_file());
}

#[test]
fn the_remux_creates_the_partial_folder_when_the_library_root_has_none() {
    let h = harness(&[], json!({}));
    assert!(h.library().is_dir() && !h.library().join(".lazymkv-partial").exists());
    run_to(&h, "Filed");
    let partial = h.library().join(".lazymkv-partial");
    assert!(partial.is_dir());
    assert_eq!(fs::read_dir(partial).unwrap().count(), 0);
}

/// Review round 1 of pull request 3 (R25; Rulings W15, M12): Remux makes only the partial folder inside an existing
/// library root and never the root, so a missing root fails the remux naming it, the staged file stays, and a retry
/// once the folder exists files the title. On Windows the partial folder's create_dir under the missing root gives os
/// error 3.
#[test]
fn a_missing_library_root_fails_the_remux_and_is_never_created() {
    let h = harness(&[], json!({}));
    fs::remove_dir(h.library()).unwrap();
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    assert!(events(&h, &id).iter().any(|e| matches!(e, Event::RemuxFailed { .. })));
    let message = record.message.unwrap_or_default();
    let head = format!("{KEY}: the library root {} is not a folder (", h.library().display());
    let tail = "); the engine never creates a library root, so the remux was not started, and a retry once the folder \
                exists runs it";
    assert!(message.starts_with(&head) && message.ends_with(tail), "{message}");
    assert!(!h.library().exists());
    assert!(h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv").is_file());
    fs::create_dir(h.library()).unwrap();
    Client::open(&h).ok("retry", json!({"job": id}));
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    assert!(final_path(&h).is_file());
}

#[test]
fn a_probe_error_fails_probe_failed_unknown() {
    let h = harness(&["movie-direct-probe-error"], json!({}));
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) });
    assert_eq!(record.message.as_deref(), Some("ffprobe exited with code 1"));
    assert!(events(&h, &id).iter().any(|e| matches!(e, Event::ProbeFailed { .. })));
}

/// FM-R10, FM-R17: `ffmpeg` makes the finished file with the arguments of `final_args`, `-y` among them, and says how
/// far it is into `remux-ffmpeg.txt`.
#[test]
fn the_remux_is_ffmpegs() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Filed");
    let remuxes = common::remuxes_run(&h);
    let [remux] = &remuxes[..] else { panic!("one remux: {remuxes:?}") };
    assert_eq!(remux.program, h.tools().join(exe_name(Tool::Ffmpeg)));
    assert_eq!(remux.args, common::final_args_of(&h, &id, KEY, remux));
    assert!(remux.args.iter().any(|arg| arg == "-y"), "{remux:?}");
    let folder = h.job_dir(&id).join(KEY);
    for (file, says) in [("remux-ffmpeg.txt", "copy-progress.txt"), ("remux-ffmpeg.txt.stderr", "copy-report.txt")] {
        let text = |path: &Path| fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        assert_eq!(text(&folder.join(file)), text(&h.tools().join(says)), "{file}");
    }
    let log = job_log(&h, &id);
    assert!(log.contains(&format!("run {KEY}/remux-ffmpeg.txt: ")), "{log}");
    assert!(log.contains(&format!("ended {KEY}/remux-ffmpeg.txt: exit 0 after ")), "{log}");
}

/// `ffmpeg` has no exit code for a warning, as 1 was `mkvmerge`'s: any code but 0 fails the job, and the rip stays.
#[test]
fn exit_1_fails_the_copy() {
    let h = harness(&["movie-direct-remux-error"], json!({}));
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    assert_eq!(record.message.as_deref(), Some("ffmpeg exited with code 1"));
    assert!(events(&h, &id).iter().any(|e| matches!(e, Event::RemuxFailed { .. })));
    assert_eq!(fs::read(h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv")).unwrap(), b"lazymkv-test-mkv");
    assert!(!final_path(&h).exists());
}

/// Stops the engine at the first transition into `state` (before its actions) and puts a regular file in place of the
/// title's staging folder `<staging>/<id>/rip/<KEY>`, whose own files are moved aside, so listing the folder fails on
/// every OS with an error other than NotFound (review round 1, V3). Returns the job and the folder.
fn block_the_title_folder(h: &Harness, state: &str) -> (String, PathBuf) {
    h.insert("tok0", "movie-direct");
    h.run_until(state);
    let id = h.job_ids().pop().unwrap();
    let dir = h.staging().join(&id).join("rip").join(KEY);
    fs::rename(&dir, dir.with_extension("aside")).unwrap();
    fs::write(&dir, b"").unwrap();
    (id, dir)
}

/// `block_the_title_folder`, then the engine restarted and run until the job fails.
fn restart_with_the_title_folder_blocked(h: &Harness, state: &str) -> (String, PathBuf) {
    let (id, dir) = block_the_title_folder(h, state);
    h.restart();
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    (id, dir)
}

/// Review round 1, V3 (design part 5.2, K9; RR1-6(a)): a title folder that cannot be listed fails Probe as Unknown
/// naming the folder and the error, not as a folder holding 0 `.mkv` files.
#[test]
fn an_unreadable_title_folder_fails_the_probe_with_its_error() {
    let h = harness(&[], json!({}));
    let (id, dir) = restart_with_the_title_folder_blocked(&h, "Inspecting");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) });
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("{}: ", dir.display())) && !message.contains("holds 0"), "{message}");
    let failed = h.notifications().into_iter().last().unwrap();
    let told = format!(
        "Synthetic Movie: something went wrong, and this disc is not filed. To try again: lazymkvctl retry {id}. \
         Details: {message}"
    );
    assert_eq!((failed.event, failed.message), (NotifyEvent::Failed { class: FailureClass::Unknown }, told));
}

/// Review round 1, V3: the same for Remux, after a restart in Remuxing, whose promise rebuild falls back to the plan's
/// estimate (RR1-6(c)); nothing reaches the final path.
#[test]
fn an_unreadable_title_folder_fails_the_remux_with_its_error() {
    let h = harness(&[], json!({}));
    let (id, dir) = restart_with_the_title_folder_blocked(&h, "Remuxing");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("{}: ", dir.display())) && !message.contains("holds 0"), "{message}");
    assert!(!final_path(&h).exists());
}

/// Review round 1, V3 (S54, RR1-6(b)): with staging answering, the remux check that cannot read the staged sizes
/// promises the plan's estimate and says so in job.log; Remux then fails naming the folder.
#[test]
fn an_unreadable_title_folder_at_the_remux_check_uses_the_planned_promise() {
    let h = harness(&[], json!({}));
    let (id, dir) = restart_with_the_title_folder_blocked(&h, "Decided");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("{}: ", dir.display())), "{message}");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let line = format!("check space: the staged files could not be read: {}: ", dir.display());
    assert!(log.contains(&line), "{log}");
}

/// The final review of review round 1 (N1), as T35-R26 changes it: when the staged sizes cannot be read and the plan's
/// estimate does not fit the library, the job waits in AwaitingSpace saying how much room the library root is missing
/// (sentence 15), and the read error is only a job.log line.
#[test]
fn an_unreadable_title_folder_at_a_short_remux_check_waits_naming_only_the_shortage() {
    let h = harness(&[], json!({}));
    let (id, dir) = block_the_title_folder(&h, "Decided");
    h.shares().set_free(h.library().to_str().unwrap(), 1);
    h.restart();
    h.wait("AwaitingSpace", |h| h.state_of(&id) == "AwaitingSpace");
    h.settle();
    let record = h.record(&id);
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("{} needs ", h.library().display())), "{message}");
    assert!(message.ends_with(" GB needed, 0.0 GB free)"), "{message}");
    assert!(!message.contains("staged files"), "{message}");
    let waiting = h.notifications().into_iter().last().unwrap();
    assert_eq!(waiting.event, NotifyEvent::Waiting { reason: WaitReason::Space });
    let told = "Synthetic Movie: there is not enough free space. Free some, and I go on by myself.";
    assert_eq!(waiting.message, format!("{told} Details: {message}"));
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let line = format!("check space: the staged files could not be read: {}: ", dir.display());
    assert!(log.contains(&line), "{log}");
}

#[test]
fn a_partial_whose_duration_differs_fails_file_verify_failed() {
    let h = harness(&["movie-direct-partial-long"], json!({}));
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    assert!(events(&h, &id).iter().any(|e| matches!(e, Event::FileVerifyFailed { .. })));
    let message = record.message.unwrap_or_default();
    assert!(message.contains("duration: expected 7150 s, file 7153.0 s"), "{message}");
    assert!(!final_path(&h).exists());
}

/// Spec 10.2: "Without `ffmpeg` the disc phase runs and the file phase waits". The film has two sound tracks to
/// measure.
#[test]
fn no_ffmpeg_lets_the_disc_phase_finish_and_waits_in_awaiting_tool() {
    let h = harness(&["movie-direct-two-audio"], json!({"tool_paths": {"ffmpeg": null}}));
    let id = run_to(&h, "AwaitingTool");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Inspecting) });
    let found = events(&h, &id);
    assert!(found.contains(&Event::Ejected) && found.contains(&Event::ToolMissing { tool: Tool::Ffmpeg }), "{found:?}");
    assert!(h.notifications().iter().any(|n| n.event == NotifyEvent::Waiting { reason: WaitReason::Tool }));
}

/// A folder this process cannot open (L7), closed once by `close` (which creates it first) and opened again by `open`
/// or a drop: Unix mode 0o000 and back to 0o755; Windows a handle to the folder opened with share mode 0 and
/// FILE_FLAG_BACKUP_SEMANTICS (0x0200_0000, which opening a folder needs), so the listing and the rename into it fail
/// with a sharing violation until `open` drops it. Windows does not use an access-list deny because the mini PC's
/// elevated SSH session holds the backup and restore privileges, which bypass one (Ruling T3-18-a). So `holds` is
/// always true on Windows, and its guard matters only on Unix, where root opens a folder of mode 0o000.
struct Closed {
    folder: PathBuf,
    once: AtomicBool, // `close` has acted
    shut: AtomicBool, // closed now
    #[cfg(windows)]
    held: std::sync::Mutex<Option<fs::File>>, // the handle that closes the folder
}

impl Closed {
    fn new(folder: PathBuf) -> Closed {
        Closed {
            folder,
            once: AtomicBool::new(false),
            shut: AtomicBool::new(false),
            #[cfg(windows)]
            held: std::sync::Mutex::new(None),
        }
    }

    /// Creates the folder and closes it, on the first call only.
    fn close(&self) {
        if self.once.swap(true, Ordering::SeqCst) {
            return;
        }
        fs::create_dir_all(&self.folder).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o000)).unwrap();
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let mut options = fs::OpenOptions::new();
            let handle = options.read(true).share_mode(0).custom_flags(0x0200_0000).open(&self.folder).unwrap();
            *self.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handle);
        }
        self.shut.store(true, Ordering::SeqCst);
    }

    /// Closed, and `fs::read_dir` of the folder fails (false for root on Unix, which opens a folder of mode 0o000).
    fn holds(&self) -> bool {
        self.shut.load(Ordering::SeqCst) && fs::read_dir(&self.folder).is_err()
    }

    /// Opens the folder again, only while it is closed.
    fn open(&self) {
        if !self.shut.swap(false, Ordering::SeqCst) {
            return;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o755)).unwrap();
        }
        #[cfg(windows)]
        drop(self.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take());
    }
}

impl Drop for Closed {
    fn drop(&mut self) {
        self.open();
    }
}

/// Runs movie-direct to NeedsReview with its film folder closed just before File (the hook fires on VerifyFile's
/// read of the partial file's header, after Decide read the library). Returns the job, the guard and the final path.
fn run_with_the_film_folder_closed(h: &Harness) -> (String, Arc<Closed>, PathBuf) {
    let target = final_path(h);
    let closed = Arc::new(Closed::new(target.parent().unwrap().to_path_buf()));
    let later = Arc::downgrade(&closed);
    h.on_spawn(&common::FILE_HEADER, move || {
        if let Some(closed) = later.upgrade() {
            closed.close();
        }
    });
    let id = run_to(h, "NeedsReview");
    (id, closed, target)
}

/// Ruling W22 (R-B1; engine.md:591): a library folder that cannot be read fails Decide as Unknown naming it, instead of
/// reading as a folder holding nothing.
#[test]
fn a_library_folder_that_cannot_be_read_fails_decide_rather_than_reading_as_empty() {
    let h = harness(&[], json!({}));
    let film = final_path(&h).parent().unwrap().to_path_buf();
    fs::create_dir_all(film.parent().unwrap()).unwrap();
    fs::write(&film, b"").unwrap();
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) });
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("the library folder {} could not be read: ", film.display())), "{message}");
    assert!(events(&h, &id).iter().any(|e| matches!(e, Event::DecisionFailed { .. })));
}

/// KP3-E8: a job whose settings.json is gone at Decide ends as one whose file does not read: a failed decision that
/// names the file, never a decision by the rules from before the questions.
#[test]
fn a_job_whose_settings_json_is_gone_at_decide_fails_as_for_one_that_does_not_read() {
    for text in [Some("not json"), None] {
        let h = harness(&[], json!({}));
        h.insert("tok0", "movie-direct");
        h.run_until("Inspecting");
        let id = h.job_ids().pop().unwrap();
        let settings = h.job_dir(&id).join("settings.json");
        match text {
            Some(text) => fs::write(&settings, text).unwrap(),
            None => fs::remove_file(&settings).unwrap(),
        }
        h.restart();
        h.wait("the end of Decide", |h| ["Failed", "Filed", "NeedsReview"].contains(&h.state_of(&id).as_str()));
        let record = h.record(&id);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) };
        assert_eq!(record.state, failed, "{text:?}");
        let message = record.message.unwrap_or_default();
        assert!(message.starts_with("no plan: ") && message.contains("settings.json"), "{text:?}: {message}");
        assert!(events(&h, &id).iter().any(|e| matches!(e, Event::DecisionFailed { .. })), "{text:?}");
        assert!(!h.job_dir(&id).join(KEY).join("decide.json").exists(), "{text:?}");
    }
}

/// Ruling W22: a film folder that does not exist still reads as no file, so the job files as before.
#[test]
fn an_absent_library_folder_still_reads_as_no_file() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Filed");
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    assert!(!decision.reviews.contains(&ReviewReason::PathCollision), "{:?}", decision.reviews);
    assert_eq!(decision.path.map(|path| PathBuf::from(path.path)), Some(final_path(&h)));
}

/// Ruling W22 (V7, design part 6.1): Decide asks `reach` of the library root before it reads the library, so a share
/// that does not answer makes the job wait for it (ShareLost, T35-R14) instead of reading as an empty folder.
#[test]
fn decide_asks_the_library_share_before_reading_it() {
    let h = harness(&[], json!({}));
    h.insert("tok0", "movie-direct");
    h.run_until("Inspecting");
    let id = h.job_ids().pop().unwrap();
    let library = h.library().to_str().unwrap().to_string();
    h.shares().set_reach(&library, Reach::Unreachable("cable out".into()));
    h.restart();
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Inspecting) });
    assert!(events(&h, &id).contains(&Event::ShareLost));
    let why = format!(
        "the library share holding {library} does not answer (cable out); the library was not read, and the job \
         decides again once the share answers"
    );
    assert_eq!(record.message.as_deref(), Some(why.as_str()));
}

/// Review round 1 of pull request 3 (R28; Ruling W22): a library share that answers Decide's first `reach` and stops
/// answering before its reads are done makes the job wait for it in AwaitingShare (ShareLost, T35-R14) naming the
/// share, and nothing is written: no decide.json and no decision in the record, so a share that drops during the reads
/// never reads as an empty library. If an earlier caller used up the count, the first reach's message appears instead
/// and the test fails.
#[test]
fn a_library_share_lost_during_decide_waits_in_awaiting_share_and_writes_nothing() {
    let h = harness(&[], json!({}));
    h.insert("tok0", "movie-direct");
    h.run_until("Inspecting");
    let id = h.job_ids().pop().unwrap();
    let library = h.library().to_str().unwrap().to_string();
    h.shares().set_reach_after(&library, 1, Reach::Unreachable("cable out".into()));
    h.restart();
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Inspecting) });
    assert!(events(&h, &id).contains(&Event::ShareLost));
    let why = format!(
        "the library share holding {library} does not answer (cable out); what was read of the library was not used, \
         and the job decides again once the share answers"
    );
    assert_eq!(record.message.as_deref(), Some(why.as_str()));
    assert!(!h.job_dir(&id).join(KEY).join("decide.json").exists());
    assert_eq!(record.titles[0].decision, None);
}

/// L7 (design parts 2.10, 6.5; Ruling W28; phase 3 design, part 6.7, P3-T11): the title's folder is present but
/// cannot be opened, so File holds the job with path_collision at the gate instead of failing it, the partial file is
/// deleted, and nothing is renamed. The folder named is the title's, never the library root, so LIB-7 stands.
#[test]
fn a_final_folder_that_cannot_be_opened_holds_the_job_too() {
    let h = harness(&[], json!({}));
    let (id, closed, target) = run_with_the_film_folder_closed(&h);
    if !closed.holds() {
        return; // root on Unix opens a folder of mode 0o000
    }
    assert_held_at_filing(&h, &id, &target);
    let film = target.parent().unwrap().display().to_string();
    let line = format!("{KEY}: {film} is present but cannot be opened (");
    assert!(job_log(&h, &id).contains(&line), "{}", job_log(&h, &id));
    closed.open();
    assert!(!target.exists());
}

/// L7 (phase 3 design, part 6.7): an approval once the folder opens remuxes again and files the title.
#[test]
fn an_approval_after_the_folder_opens_files_the_title() {
    let h = harness(&[], json!({}));
    let (id, closed, target) = run_with_the_film_folder_closed(&h);
    if !closed.holds() {
        return; // root on Unix opens a folder of mode 0o000
    }
    closed.open();
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
}

/// L7 (phase 3 design, part 6.7; ruling T32-E10): the `review` request of a job held for a folder that would not open
/// is the ordinary collision item while the folder is closed (nothing can be said of the path), and once the folder
/// opens with nothing at the path, a collision point with no item that says so; approving with no answers files it.
#[test]
fn review_of_a_job_held_for_a_folder_that_would_not_open_says_nothing_is_there() {
    let h = harness(&[], json!({}));
    let (id, closed, target) = run_with_the_film_folder_closed(&h);
    if !closed.holds() {
        return; // root on Unix opens a folder of mode 0o000
    }
    let mut c = Client::open(&h);
    c.snapshot();
    let collision_ids = |doc: &Value| -> Vec<Value> {
        let items = doc["titles"][0]["items"].as_array().unwrap();
        items.iter().filter(|item| item["kind"] == json!("collision")).cloned().collect()
    };
    // Closed: the share cannot say what is at the path, so the ordinary item stands, with no file to describe. That
    // holds on Unix only, where a folder of mode 0o000 makes the stat of the final path a permission error. Windows
    // closes the folder with a handle of share mode 0, which stops a listing and a rename but not the stat of a child,
    // so the stat says nothing is there and the document already holds the nothing-at-the-path point. The product is
    // right on both; on Windows the closed state makes no claim about collision items, and the request answers `ok`.
    let shut = c.ok("review", json!({"job": id}));
    #[cfg(unix)]
    {
        let items = collision_ids(&shut);
        assert_eq!(items.len(), 1, "{shut}");
        assert_eq!(shut["points"][0]["answerable"], json!(true), "{shut}");
        assert_eq!(items[0]["evidence"], json!([]), "{shut}");
    }
    #[cfg(not(unix))]
    let _ = shut;
    closed.open();
    let doc = c.ok("review", json!({"job": id}));
    let points = doc["points"].as_array().unwrap();
    assert_eq!(points.len(), 1, "{doc}");
    let point = &points[0];
    assert_eq!((&point["kind"], &point["title_key"]), (&json!("collision"), &json!(KEY)), "{doc}");
    assert_eq!((&point["answerable"], &point["items"]), (&json!(false), &json!([])), "{doc}");
    assert_eq!(point["reasons"], json!(["path_collision"]), "{doc}");
    let sentence = format!(
        "Nothing is at {} now. A folder the share could not open clears by itself within minutes, so approving tries \
         to file again.",
        target.display()
    );
    assert_eq!(point["sentence"], json!(sentence), "{doc}");
    assert!(collision_ids(&doc).is_empty(), "{doc}");
    // The answer is the approval itself.
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&target).unwrap(), b"lazymkv-test-mkv");
}

// ---- Remember after filing (phase 3 design, part 6.6; Task 12; ruling T32-E14) ----

/// A job held for a file at its final path with both English subtitle streams kept, and the answer that drops the
/// first of them: the held job's ID, the dropped stream's scan title and number, and the answer. The colliding file is
/// removed, so the approval files, and the stand-in's identification of the remuxed file holds the one subtitle
/// track that stays.
fn held_two_subs_with_a_drop(h: &Harness) -> (String, u32, u32, Value) {
    let id = held(h);
    let (title, stream, answer) = two_subs_drop_answer(h, &id);
    fs::remove_file(final_path(h)).unwrap();
    (id, title, stream, answer)
}

/// For the held two-subtitle job `id`, with both English subtitle streams kept: the answer that drops the first of
/// them, with that stream's scan title and number. The stand-in's identification of the remuxed file is set to hold
/// the one subtitle track that stays.
fn two_subs_drop_answer(h: &Harness, id: &str) -> (u32, u32, Value) {
    let title = h.record(id).titles[0].clone();
    let decision = title.decision.expect("the held title was decided");
    assert_eq!(decision.subtitles.kept.len(), 2, "both subtitle streams are kept before the answer");
    let (dropped, other) = (&decision.subtitles.kept[0], &decision.subtitles.kept[1]);
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/header-partial.json");
    let mut ident = common::ident_of(&base);
    let sdh = other.role == lazymkv_core::tracks::SubtitleRole::Sdh;
    ident["tracks"].as_array_mut().unwrap().push(json!({"id": 2, "type": "subtitles", "codec": "HDMV PGS", "properties": {
        "language": "eng", "track_name": other.name, "forced_track": other.forced, "flag_hearing_impaired": sdh}}));
    common::write_header(h, common::PARTIAL_HEADER, &ident);
    let answer = json!({"subtitles": [{"title": title.scan_title, "stream": dropped.stream, "action": "drop"}]});
    (title.scan_title, dropped.stream, answer)
}

/// The audio and subtitle stream signatures of title 0 of the stand-in disc `scenario`'s scan, as
/// `remembered::stream_list` lists them (corpus/scenarios/<scenario>/scan.txt, the scan every job of it reads).
fn scenario_list(scenario: &str) -> Vec<lazymkv_core::remembered::StreamSignature> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios").join(scenario).join("scan.txt");
    let text = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let typed = lazymkv_core::disc::disc(&lazymkv_core::robot::parse(&String::from_utf8_lossy(&text))).unwrap();
    lazymkv_core::remembered::stream_list(&typed.title(0).unwrap().streams)
}

/// `remembered_keep` for a first rip whose scan listed `scenario`'s streams and one more stream identical to its
/// stream `twin_of`: the list a second rip that lacks one of two identical streams is compared with.
fn remembered_for_one_more(fp: &str, scenario: &str, twin_of: usize) -> Value {
    let mut list = scenario_list(scenario);
    let mut twin = list[twin_of].clone();
    let same = |other: &&lazymkv_core::remembered::StreamSignature| {
        (other.kind, &other.language, other.codec, other.channels) == (twin.kind, &twin.language, twin.codec, twin.channels)
    };
    twin.position = list.iter().filter(same).count() as u32;
    list.push(twin);
    let mut remembered: Value = serde_json::from_str(&remembered_keep(fp)).unwrap();
    remembered["titles"][0]["streams"] = serde_json::to_value(&list).unwrap();
    remembered
}

/// `<data>/remembered/<fingerprint>.json` of the stand-in disc.
fn remembered_path(h: &Harness) -> PathBuf {
    h.data().join("remembered").join(format!("{}.json", h.fingerprint("movie-direct")))
}

/// The signature of the scan's stream `stream` of title `title`, read from the job's scan the way the engine reads it.
fn signature_in_scan(h: &Harness, id: &str, title: u32, stream: u32) -> lazymkv_core::remembered::StreamSignature {
    let text = fs::read(h.job_dir(id).join("scan.txt")).unwrap();
    let typed = lazymkv_core::disc::disc(&lazymkv_core::robot::parse(&String::from_utf8_lossy(&text))).unwrap();
    let streams = &typed.title(title).unwrap().streams;
    let index = streams.iter().position(|candidate| candidate.number == stream).unwrap();
    lazymkv_core::remembered::signature(streams, index)
}

/// The audio and subtitle stream signatures of the scan's title `title`, as `remembered::stream_list` lists them.
fn list_in_scan(h: &Harness, id: &str, title: u32) -> Vec<lazymkv_core::remembered::StreamSignature> {
    let text = fs::read(h.job_dir(id).join("scan.txt")).unwrap();
    let typed = lazymkv_core::disc::disc(&lazymkv_core::robot::parse(&String::from_utf8_lossy(&text))).unwrap();
    lazymkv_core::remembered::stream_list(&typed.title(title).unwrap().streams)
}

/// Phase 3 design, part 6.6: a job approved with an answer writes the disc's remembered decision when it files, with
/// the dropped subtitle stream's signature and `drop`, and the file is the one the store reads (format v1, this disc).
#[test]
fn a_reviewed_job_is_remembered_when_it_files() {
    let h = two_subs(&[], json!({}));
    let (id, title, stream, answer) = held_two_subs_with_a_drop(&h);
    assert!(!remembered_path(&h).exists());
    approve_and_finish(&h, &id, answer);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let text = fs::read_to_string(remembered_path(&h)).unwrap();
    let remembered: lazymkv_core::remembered::Remembered = serde_json::from_str(&text).unwrap();
    assert_eq!(json_of(&remembered_path(&h))["format"], json!("lazymkv remembered v1"));
    assert!(remembered.fingerprint.eq_ignore_ascii_case(&h.fingerprint("movie-direct")), "{text}");
    assert_eq!(remembered.titles.len(), 1, "{text}");
    let dropped = signature_in_scan(&h, &id, title, stream);
    let drops: Vec<_> = remembered.titles[0]
        .subtitles
        .iter()
        .filter(|entry| entry.action == lazymkv_core::remembered::SubtitleOverride::Drop)
        .collect();
    assert_eq!(drops.len(), 1, "{text}");
    assert_eq!(drops[0].signature, dropped, "{text}");
    assert_eq!(remembered.titles[0].subtitles.len(), 2, "the stream that stays is remembered too: {text}");
    // The remembered-stream-list design: the title keeps the list of the scan title's audio and subtitle streams.
    let list = list_in_scan(&h, &id, title);
    assert!(list.contains(&dropped) && list.len() >= 3, "{list:?}");
    assert_eq!(remembered.titles[0].streams, Some(list), "{text}");
    let log = job_log(&h, &id);
    assert!(!log.contains("remember:"), "{log}");
}

/// The owner's ruling of 2026-12-01 (the remembered-stream-list design; phase 3's finding E-I3): a remembered decision
/// given for two identical audio streams, where this rip's scan lists one, is not applied: the stream left does not
/// take the first stream's answer. The job is held with remembered_streams_differ though its confidences would file
/// it, the identity stays remembered, and approving the hold unchanged files the job.
#[test]
fn a_remembered_file_for_another_stream_list_holds_the_job() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    // The first rip's list: this scan's own streams and a second audio stream identical to its one audio stream.
    let own = scenario_list("movie-direct");
    let audio = own.iter().position(|signature| signature.kind == lazymkv_core::disc::StreamKind::Audio).unwrap();
    let remembered = remembered_for_one_more(&fp, "movie-direct", audio);
    assert_eq!(remembered["titles"][0]["streams"].as_array().unwrap().len(), own.len() + 1);
    assert_eq!(remembered["titles"][0]["audio"][0]["signature"], serde_json::to_value(&own[audio]).unwrap());
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(remembered_path(&h), remembered.to_string()).unwrap();
    let id = run_to_or_failed(&h, "NeedsReview");
    h.settle();
    let differ = [ReviewReason::RememberedStreamsDiffer];
    let held = |e: &Event| matches!(e, Event::DecisionDone { reasons, .. } if *reasons == differ);
    assert!(events(&h, &id).iter().any(held), "{:?}", events(&h, &id));
    let doc = json_of(&h.job_dir(&id).join(KEY).join("decide.json"));
    let decision = &doc["decision"]["decision"];
    assert_eq!(decision["reviews"], json!(["remembered_streams_differ"]));
    assert_eq!(decision["disposition"], json!("needs_review"));
    // The Keep was not applied: the audio part is the rule's 0.95, not the 1.00 of a covered title.
    assert_eq!(decision["audio"]["confidence"], json!(0.95));
    assert_eq!(decision["confidences"]["track"], json!(0.95));
    assert_eq!(h.record(&id).plan.unwrap().identity.step, IdentityStep::Remembered);
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(final_path(&h)).unwrap(), b"lazymkv-test-mkv");
    // Call S4 (ruling T32-E14): an approval with no answer writes no remembered file, so the earlier one stays.
    assert_eq!(fs::read_to_string(remembered_path(&h)).unwrap(), remembered.to_string());
    assert!(!job_log(&h, &id).contains("remember:"));
}

/// The remembered-stream-list design, the way out of call S4: a job held with remembered_streams_differ and approved
/// with an answer writes a new remembered file that lists this scan's streams with this review's answers, and the
/// same disc ripped again then files without a hold.
#[test]
fn a_differing_job_approved_with_an_answer_is_remembered_for_its_own_list() {
    let h = two_subs(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    // The first rip listed a third English subtitle stream, identical to this scan's last one.
    let own = scenario_list("movie-direct-two-subs");
    let remembered = remembered_for_one_more(&fp, "movie-direct-two-subs", own.len() - 1);
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(remembered_path(&h), remembered.to_string()).unwrap();
    let id = run_to_or_failed(&h, "NeedsReview");
    // No remembered answer is applied, so the rules decide the two subtitle tracks and raise their own reason too.
    assert_eq!(
        h.record(&id).titles[0].decision.clone().unwrap().reviews,
        vec![ReviewReason::SubtitleAmbiguous, ReviewReason::RememberedStreamsDiffer]
    );
    let (title, stream, answer) = two_subs_drop_answer(&h, &id);
    approve_and_finish(&h, &id, answer);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    // The new file replaces the earlier one: this scan's list, and the drop the owner just gave.
    let text = fs::read_to_string(remembered_path(&h)).unwrap();
    let written: lazymkv_core::remembered::Remembered = serde_json::from_str(&text).unwrap();
    assert_eq!(written.titles[0].streams, Some(own.clone()), "{text}");
    assert_eq!(list_in_scan(&h, &id, title), own);
    let dropped = signature_in_scan(&h, &id, title, stream);
    let drop = lazymkv_core::remembered::SubtitleOverride::Drop;
    assert!(written.titles[0].subtitles.iter().any(|entry| entry.signature == dropped && entry.action == drop), "{text}");
    // The second rip: the list is the same, the answers apply, and nothing holds the job.
    fs::remove_file(final_path(&h)).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("rip_again", json!({"job": id})), Value::Null);
    h.remove("tok0");
    h.insert("tok0", "movie-direct");
    let second = id.replace("-1", "-2");
    h.wait("the second job Filed", |h| h.job_ids().contains(&second) && h.state_of(&second) == "Filed");
    h.settle();
    assert!(!h.transitions(&second).iter().any(|line| line.new.as_str() == "NeedsReview"));
    let decision = h.record(&second).titles[0].decision.clone().unwrap();
    assert_eq!(decision.reviews, Vec::new(), "{decision:?}");
    assert_eq!(decision.subtitles.kept.len(), 1, "{decision:?}");
}

/// T33-R12, design part 7.4: a remembered file of a newer major version, there before the disc goes in, is never
/// overwritten. The job is planned without it, is approved with an answer and files, and job.log says why no
/// remembered file was written.
#[test]
fn a_newer_remembered_file_is_left_alone_and_the_job_files() {
    let h = two_subs(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    let newer = remembered_keep(&fp).replace("lazymkv remembered v1", "lazymkv remembered v2");
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(remembered_path(&h), &newer).unwrap();
    let (id, _, _, answer) = held_two_subs_with_a_drop(&h);
    approve_and_finish(&h, &id, answer);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read_to_string(remembered_path(&h)).unwrap(), newer);
    let log = job_log(&h, &id);
    let lines: Vec<&str> = log.lines().filter(|line| line.starts_with("remember: ")).collect();
    assert_eq!(lines.len(), 1, "{log}");
    assert!(lines[0].contains(&remembered_path(&h).display().to_string()), "{log}");
    assert!(lines[0].contains("lazymkv remembered v2"), "{log}");
}

/// T33-R12: the remembered file the job's plan applied holds a title of role ignored whose source file this scan does
/// not list. The job's own answers name no title, so the new remembered file keeps that title as it was.
#[test]
fn a_reviewed_jobs_new_remembered_file_keeps_an_ignored_title_of_the_earlier_one() {
    let h = two_subs(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    let own = scenario_list("movie-direct-two-subs");
    let mut remembered = remembered_for_one_more(&fp, "movie-direct-two-subs", own.len() - 1);
    let ignored = json!({"source_file": "00999.mpls", "dvd_title": null, "segment_map": "999", "seconds": 61,
        "role": {"role": "ignored"}, "audio": [], "subtitles": []});
    remembered["titles"].as_array_mut().unwrap().push(ignored.clone());
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(remembered_path(&h), remembered.to_string()).unwrap();
    let id = run_to_or_failed(&h, "NeedsReview");
    assert!(h.job_dir(&id).join("remembered.json").is_file());
    let (_, _, answer) = two_subs_drop_answer(&h, &id);
    approve_and_finish(&h, &id, answer);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let written = json_of(&remembered_path(&h));
    let titles = written["titles"].as_array().unwrap();
    assert_eq!(titles.len(), 2, "{written}");
    assert_eq!(titles[0]["streams"], serde_json::to_value(&own).unwrap(), "{written}");
    assert_eq!(titles[1], ignored, "{written}");
    assert!(!job_log(&h, &id).contains("remember:"));
}

/// Phase 3 design, part 6.6: a second rip of the same disc applies the remembered answers and files without a hold,
/// with no needs_review notification of its own.
#[test]
fn the_same_disc_ripped_again_files_without_a_hold() {
    let h = two_subs(&[], json!({}));
    let (id, _, _, answer) = held_two_subs_with_a_drop(&h);
    approve_and_finish(&h, &id, answer);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert!(remembered_path(&h).is_file());
    // The first job's filed file would collide with the second job's path.
    fs::remove_file(final_path(&h)).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("rip_again", json!({"job": id})), Value::Null);
    let earlier = h.notifications().len();
    h.remove("tok0");
    h.insert("tok0", "movie-direct");
    let second = id.replace("-1", "-2");
    h.wait("the second job Filed", |h| h.job_ids().contains(&second) && h.state_of(&second) == "Filed");
    h.settle();
    assert_eq!(h.state_of(&second), "Filed", "{:?}", h.record(&second).message);
    let notified = h.notifications().split_off(earlier);
    assert!(notified.iter().all(|sent| !matches!(sent.event, NotifyEvent::NeedsReview { .. })), "{notified:?}");
    assert!(!h.transitions(&second).iter().any(|line| line.new.as_str() == "NeedsReview"));
    assert_eq!(fs::read(final_path(&h)).unwrap(), b"lazymkv-test-mkv");
    // The remembered answer was applied: the second job keeps one subtitle track, as the first did after its drop.
    let decision = h.record(&second).titles[0].decision.clone().unwrap();
    assert_eq!(decision.subtitles.kept.len(), 1, "{decision:?}");
    assert!(!h.job_dir(&second).join("review.json").exists());
}

/// Ruling T32-E14: a job approved with no answer writes no remembered file.
#[test]
fn a_job_approved_unchanged_writes_no_remembered_file() {
    let h = harness(&[], json!({}));
    let id = held(&h);
    fs::remove_file(final_path(&h)).unwrap();
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert!(!h.data().join("remembered").exists(), "{:?}", files_under(h.data()));
    assert!(!job_log(&h, &id).contains("remember:"));
}

/// RP-E82: to leave a track as it stands is no answer to remember for the disc either. The job is one from before the
/// questions on what to keep, for which the words that the user named are not remembered.
#[test]
fn a_track_that_is_left_as_it_stands_writes_no_remembered_file() {
    let h = harness(&[], json!({}));
    let target = final_path(&h);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"already here").unwrap();
    let id = begun_before_the_questions(&h);
    h.wait("held", |h| h.state_of(&id) == "NeedsReview");
    h.settle();
    fs::remove_file(&target).unwrap();
    let title = h.record(&id).titles[0].clone();
    let kept = title.decision.unwrap().audio.kept[0].clone();
    let keep = json!({"title": title.scan_title, "stream": kept.stream, "action": "keep", "order": 0,
                      "default": kept.default});
    approve_and_finish(&h, &id, json!({"stays": {"audio": [keep]}}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let review = json_of(&h.job_dir(&id).join("review.json"));
    assert_eq!(review["overrides"]["stays"]["audio"], json!([keep]), "{review}");
    assert!(!h.data().join("remembered").exists(), "{:?}", files_under(h.data()));
}

/// Design part 6.6: a remembered file that cannot be written (a plain file stands where the folder should be) is one
/// `remember: <error>` line in job.log and never fails the job.
#[test]
fn a_remembered_file_that_cannot_be_written_is_logged_and_the_job_stays_filed() {
    let h = two_subs(&[], json!({}));
    let (id, _, _, answer) = held_two_subs_with_a_drop(&h);
    let blocker = h.data().join("remembered");
    fs::write(&blocker, b"not a folder").unwrap();
    approve_and_finish(&h, &id, answer);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(fs::read(&blocker).unwrap(), b"not a folder");
    let log = job_log(&h, &id);
    let lines: Vec<&str> = log.lines().filter(|line| line.starts_with("remember: ")).collect();
    assert_eq!(lines.len(), 1, "{log}");
    assert!(!lines[0].contains(SENTINEL));
    assert_eq!(fs::read(final_path(&h)).unwrap(), b"lazymkv-test-mkv");
    assert!(h.transitions(&id).iter().all(|line| line.new.as_str() != "Failed"));
}

#[test]
fn a_first_decide_with_a_stale_copy_it_cannot_fetch_waits_for_its_lookup() {
    let h = harness(&[], json!({}));
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.insert("tok0", "movie-direct");
    h.run_until("Inspecting");
    stale(&h, &id, "tmdb-record.json");
    no_token(&h);
    h.restart();
    // The store replaces state.json before it appends the transition's line, so the wait is on the event (Ruling T9-R2).
    h.wait("LookupPending", |h| events(h, &id).contains(&Event::LookupPending));
    assert_eq!(h.state_of(&id), "AwaitingLookup");
    let message = h.record(&id).message.unwrap();
    assert!(message.contains("tmdb-record.json: the TMDb copy is more than six months old (fetched_at 2026-01-01) and could \
        not be fetched again: no tmdb_token is set"), "{message}");
    assert!(!message.contains("test-token"));
    assert!(events(&h, &id).contains(&Event::LookupPending));
}

/// Sets `season-1 000` in the job's lookup-status.txt beside its fresh TV record copies, so a restart's book owes
/// season 1 (PR #15 review round 1, R2), and has every later request for season 1 time out.
fn owe_season_1(h: &Harness, id: &str) {
    let path = h.job_dir(id).join("lookup-status.txt");
    let status = fs::read_to_string(&path).unwrap();
    assert!(status.contains("season-1 200\n"), "{status}");
    fs::write(&path, status.replace("season-1 200\n", "season-1 000\n")).unwrap();
    h.http().fail(&lazymkv_clients::season_url(900101, 1), lazymkv_clients::TransportError::Timeout);
}

/// PR #15 review round 1, R2 follow-up (Ruling RR1-R2a): a first Decide whose fresh TV record still owes a season the
/// refetch cannot fetch waits for its lookup, and never decides with the season missing.
#[test]
fn a_first_decide_with_an_owed_season_it_cannot_fetch_waits_for_its_lookup() {
    let h = harness(&["tv-direct-series"], json!({}));
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.insert("tok0", "movie-direct");
    h.run_until("Inspecting");
    owe_season_1(&h, &id);
    h.restart();
    // The store replaces state.json before it appends the transition's line, so the wait is on the event (Ruling T9-R2).
    h.wait("LookupPending", |h| events(h, &id).contains(&Event::LookupPending));
    assert_eq!(h.state_of(&id), "AwaitingLookup");
    let message = h.record(&id).message.unwrap();
    assert!(message.contains("tmdb-record.json: season 1 could not be fetched again: no answer within 10 s"), "{message}");
}

#[test]
fn a_decide_in_decided_after_a_restart_with_a_stale_copy_it_cannot_fetch_fails_unknown() {
    let h = harness(&[], json!({}));
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.insert("tok0", "movie-direct");
    h.run_until("Decided");
    stale(&h, &id, "tmdb-record.json");
    no_token(&h);
    h.restart(); // resume(Decided) runs Decide (core job.rs:741)
    // The store replaces state.json before it appends the transition's line, so the wait is on the event (Ruling T9-R2).
    let failed = |h: &Harness| events(h, &id).iter().any(|e| matches!(e, Event::DecisionFailed { failure } if failure.class == FailureClass::Unknown));
    h.wait("DecisionFailed", failed);
    assert_eq!(h.state_of(&id), "Failed");
    assert!(failed(&h));
    let message = h.record(&id).message.unwrap();
    assert!(message.contains("tmdb-record.json: the TMDb copy is more than six months old"), "{message}");
    assert!(!message.contains("test-token"));
}

#[test]
fn a_plan_again_from_scanned_with_a_deleted_copy_fetches_it_and_plans() {
    let h = harness(&[], json!({}));
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.insert("tok0", "movie-direct");
    h.run_until("Scanned");
    fs::remove_file(h.job_dir(&id).join("tmdb-record.json")).unwrap();
    let movie = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
    let record_asks = |h: &Harness| h.http().requests().iter().filter(|(url, _)| *url == lazymkv_clients::record_url(movie)).count();
    let before = record_asks(&h);
    h.restart();
    h.wait("Planned", |h| h.transitions(&id).iter().any(|l| l.event.as_ref().is_some_and(|e| matches!(e, Event::PlanDone { .. }))));
    assert_eq!(record_asks(&h), before + 1, "the deleted copy is fetched again, once");
    assert_eq!(json_of(&h.job_dir(&id).join("tmdb-record.json"))["fetched_at"], json!("2026-10-23"));
    let plan = h.record(&id).plan.unwrap();
    assert_eq!((plan.identity.tmdb, plan.identity.lookup_pending), (Some(movie), false));
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains("the TMDb copy tmdb-record.json was fetched again"), "{log}");
    assert!(!log.contains("the TMDb copy tmdb.json was fetched again"), "only listed copies are named: {log}");
}

#[test]
fn a_plan_again_from_scanned_with_a_stale_copy_it_cannot_fetch_fails_unknown() {
    let h = harness(&[], json!({}));
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.insert("tok0", "movie-direct");
    h.run_until("Scanned");
    stale(&h, &id, "tmdb-record.json");
    no_token(&h);
    h.restart();
    // The store replaces state.json before it appends the transition's line, so the wait is on the event (Ruling T9-R2).
    let failed = |h: &Harness| events(h, &id).iter().any(|e| matches!(e, Event::PlanFailed { failure } if failure.class == FailureClass::Unknown));
    h.wait("PlanFailed", failed);
    assert_eq!(h.state_of(&id), "Failed");
    assert!(failed(&h));
    let message = h.record(&id).message;
    assert_eq!(message.as_deref(), Some("tmdb-record.json: the TMDb copy is more than six months old \
        (fetched_at 2026-01-01) and could not be fetched again: no tmdb_token is set"));
    assert!(!message.unwrap().contains("test-token"));
    h.secrets().set("tmdb_token", "test-token").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({ "job": id }));
    h.wait("Planned", |h| h.transitions(&id).iter().any(|l| l.event.as_ref().is_some_and(|e| matches!(e, Event::PlanDone { .. }))));
}

#[test]
fn a_stale_copy_fetched_again_replaces_the_file_and_the_decision_uses_it() {
    let h = harness(&[], json!({}));
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.insert("tok0", "movie-direct");
    h.run_until("Inspecting");
    let path = h.job_dir(&id).join("tmdb-record.json");
    let mut copy = json_of(&path);
    copy["title"] = json!("Stale Title");
    copy["fetched_at"] = json!("2026-01-01");
    fs::write(&path, serde_json::to_vec_pretty(&copy).unwrap()).unwrap();
    h.restart();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    let fresh = json_of(&path);
    assert_eq!((&fresh["title"], &fresh["fetched_at"]), (&json!("Synthetic Movie"), &json!("2026-10-23")));
    assert!(!fs::read_to_string(h.job_dir(&id).join(KEY).join("decide.json")).unwrap().contains("Stale Title"));
    assert!(final_path(&h).is_file());
    assert!(fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap().contains("the TMDb copy tmdb-record.json was fetched again"));
}

/// PU-3: a job that waits for want of a TMDb token says how to set one, and goes on by itself once it is set: the
/// lookup's timer reads the secret again.
#[test]
fn a_job_waiting_for_a_token_says_so_and_goes_on_once_it_is_set() {
    let h = harness(&[], json!({}));
    no_token(&h);
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "AwaitingLookup");
    h.settle();
    let waiting = NotifyEvent::Waiting { reason: WaitReason::Lookup };
    let sent = h.notifications().into_iter().find(|n| n.event == waiting).expect("a waiting notification");
    let told = "I need a working TMDb token. On the ripping PC: lazymkvctl secret set tmdb_token. I go on by myself \
                within an hour after that. Details: ";
    assert!(sent.message.contains(told), "{}", sent.message);
    assert!(sent.message.contains("search: no tmdb_token is set"), "{}", sent.message);
    h.secrets().set("tmdb_token", "test-token").unwrap();
    h.fire_timers();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
}

/// PU-3: a film held only because no Movies folder is set says so, and names the review. Ripping the disc again once
/// the folder is set files it too: the new job begins with the settings of that moment.
#[test]
fn a_film_with_no_movies_folder_is_held_and_ripping_it_again_files_it() {
    let h = harness(&[], json!({"movies_root": null}));
    let id = run_to(&h, "NeedsReview");
    h.settle();
    let held = h.notifications().into_iter().find(|n| matches!(n.event, NotifyEvent::NeedsReview { .. }));
    let told = format!(
        "Synthetic Movie: no folder for movies is set, so I could not file it. Set one, then: lazymkvctl review {id}"
    );
    assert_eq!(held.expect("a held notification").message, told);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("settings_set", json!({"movies_root": h.library().to_str().unwrap()}));
    assert_eq!(c.ok("rip_again", json!({"job": id})), Value::Null);
    h.remove("tok0");
    h.insert("tok0", "movie-direct");
    let second = id.replace("-1", "-2");
    h.wait("the second job Filed", |h| h.job_ids().contains(&second) && h.state_of(&second) == "Filed");
}

/// The engine's settings, each key of `changes` set.
fn set_settings(h: &Harness, changes: Value) {
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("settings_set", changes);
}

/// The settings the job `id` keeps in its folder.
fn own_settings(h: &Harness, id: &str) -> Value {
    json_of(&h.job_dir(id).join("settings.json"))
}

/// `settings` with `key` set to `path`: what a job's own settings are once it has taken one library folder.
fn with_folder(mut settings: Value, key: &str, path: &Path) -> Value {
    settings[key] = json!(path.to_str().unwrap());
    settings
}

/// The film's review document, asked over a client of its own.
fn film_sheet(h: &Harness, id: &str) -> lazymkv_core::review_doc::ReviewDoc {
    let mut c = Client::open(h);
    c.snapshot();
    serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document")
}

/// The head line of the job's sheet, and the sheet.
fn head_and_sheet(h: &Harness, id: &str) -> (String, String) {
    let text = lazymkv_core::review_doc::render(&film_sheet(h, id));
    (text.lines().next().unwrap_or_default().to_string(), text)
}

/// The film's sentence for a missing library folder, as its sheet breaks it.
const NO_MOVIES_FOLDER: &str =
    "\n1. Titles: nothing was filed: no Movies folder is set.\n   Set movies_root, then answer this review.\n";

/// A film held only because no Movies folder was set takes the engine's folder when its review is approved, and files
/// from the rip it has: one job, one rip, and of its own settings only that key is changed. Its sheet says what is
/// missing until the folder is set.
#[test]
fn a_film_held_for_want_of_a_movies_folder_files_once_the_folder_is_set() {
    let h = harness(&[], json!({"movies_root": null}));
    let id = run_to(&h, "NeedsReview");
    h.settle();
    let (head, text) = head_and_sheet(&h, &id);
    assert!(head.ends_with("One point is open and cannot be answered yet."), "{text}");
    assert!(text.contains(NO_MOVIES_FOLDER), "{text}");
    let before = own_settings(&h, &id);
    assert_eq!(before["movies_root"], Value::Null);
    // A second setting changed since stays the engine's alone.
    set_settings(&h, json!({"movies_root": h.library().to_str().unwrap(), "retention_days": 21}));
    let (head, text) = head_and_sheet(&h, &id);
    assert!(head.ends_with("Nothing is open.") && !text.contains("Movies folder"), "{text}");
    assert_eq!(own_settings(&h, &id), before, "a sheet changes nothing");
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert!(final_path(&h).is_file());
    assert_eq!((h.job_ids(), rips(&h).len()), (vec![id.clone()], 1));
    assert_eq!(own_settings(&h, &id), with_folder(before, "movies_root", h.library()));
    let log = job_log(&h, &id);
    let line = format!("movies_root was not set when the job began; it files under {} now", h.library().display());
    assert_eq!(log.lines().filter(|logged| *logged == line).count(), 1, "{log}");
}

/// The engine stops right after the approval is persisted: the job's own settings hold the folder already, so the
/// decision after the restart files the film.
#[test]
fn a_restart_after_the_approval_still_files_under_the_folder_the_job_took() {
    let h = harness(&[], json!({"movies_root": null}));
    let id = run_to(&h, "NeedsReview");
    h.settle();
    set_settings(&h, json!({"movies_root": h.library().to_str().unwrap()}));
    let mut c = copy_client(&h);
    h.stop_at_event(|event| matches!(event, Event::ReviewApproved { .. }));
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": {}}));
    h.stopped_at_event("ReviewApproved");
    drop(c);
    h.restart();
    wait_filed(&h, &id);
    assert!(final_path(&h).is_file());
}

/// ENG-19: a job that has a Movies folder keeps it, also when the setting names another one by the time its review is
/// approved.
#[test]
fn a_job_with_a_movies_folder_keeps_it_when_the_setting_changed_since() {
    let h = harness(&["movie-direct-main-playlist"], json!({}));
    h.http().answer(&lazymkv_clients::record_url(common::FILM), 200, &common::film_of(&h, 179));
    common::skip_the_scenarios_film(&h);
    let id = run_to(&h, "NeedsReview");
    h.settle();
    let before = own_settings(&h, &id);
    set_settings(&h, json!({"movies_root": h.shows().to_str().unwrap()}));
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert!(final_path(&h).is_file());
    assert_eq!(files_under(&h.shows()), BTreeSet::new());
    assert_eq!(own_settings(&h, &id), before);
}

/// The folder is set after the disc came in and before the job is held: the job does not take it by itself, and the
/// message says that the review files the film.
#[test]
fn a_folder_set_during_the_rip_is_named_by_the_hold_and_taken_by_the_approval() {
    let h = harness(&[], json!({"movies_root": null}));
    h.insert("tok0", "movie-direct");
    h.run_until("Ejected");
    let id = job_id(&h);
    let path = h.data().join("settings.json");
    fs::write(&path, with_folder(json_of(&path), "movies_root", h.library()).to_string()).unwrap();
    h.restart();
    h.wait("NeedsReview", |h| h.state_of(&id) == "NeedsReview");
    h.settle();
    let held = h.notifications().into_iter().find(|n| matches!(n.event, NotifyEvent::NeedsReview { .. }));
    let told = format!(
        "Synthetic Movie: no folder for movies was set when this disc came in. One is set now, so this files it: \
         lazymkvctl review {id}"
    );
    assert_eq!(held.expect("a held notification").message, told);
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
}

/// An approval while no Movies folder is set is taken, and the job is held again.
#[test]
fn an_approval_with_no_movies_folder_set_holds_the_film_again() {
    let h = harness(&[], json!({"movies_root": null}));
    let id = run_to(&h, "NeedsReview");
    h.settle();
    let (before, first) = (own_settings(&h, &id), h.transitions(&id).len());
    let mut c = copy_client(&h);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": {}}));
    let again = |h: &Harness| {
        h.transitions(&id).iter().skip(first).any(|line| matches!(line.new, State::NeedsReview { .. }))
    };
    h.wait("held again", again);
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!(own_settings(&h, &id), before);
    set_settings(&h, json!({"movies_root": h.library().to_str().unwrap()}));
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
}

/// The job's own staging folder may not lie inside a library folder, so a folder that holds it is not taken: the
/// approval is refused with the settings' own sentence and the library folder's code, and nothing of the job changes.
#[test]
fn a_folder_that_holds_the_jobs_staging_folder_is_refused() {
    let h = harness(&[], json!({"movies_root": null, "tuning_root": null}));
    // One folder down, so that the folder around it holds none of lazymkv's own.
    let (around, work) = (h.staging().to_path_buf(), h.staging().join("work"));
    fs::create_dir(&work).unwrap();
    set_settings(&h, json!({"staging_root": work.to_str().unwrap()}));
    let id = run_to(&h, "NeedsReview");
    h.settle();
    // The engine's own staging folder is another one by now, so its settings take the folder.
    set_settings(&h, json!({"staging_root": "/elsewhere/staging", "movies_root": around.to_str().unwrap()}));
    let (before, first) = (own_settings(&h, &id), h.transitions(&id).len());
    let mut c = copy_client(&h);
    let head = format!("staging_root {} is inside movies_root {}: ", work.display(), around.display());
    match c.request("review_action", json!({"job": id, "action": "approve", "overrides": {}})) {
        Reply::Error { message, code, about, .. } => {
            assert!(message.starts_with(&head), "{message}");
            assert_eq!((code, about), (Some(RefusalCode::LibraryFolder), None));
        }
        other => panic!("not refused: {other:?}"),
    }
    h.settle();
    assert_eq!((h.state_of(&id).as_str(), h.transitions(&id).len()), ("NeedsReview", first));
    assert_eq!(own_settings(&h, &id), before);
    assert!(!h.job_dir(&id).join("review.json").exists());
}

/// SP-R7: a folder of lazymkv's own that somebody wrote into settings.json by hand is not taken either.
#[test]
fn an_approval_takes_no_folder_of_lazymkvs_own() {
    let h = harness(&[], json!({"movies_root": null}));
    let id = run_to(&h, "NeedsReview");
    h.settle();
    let (path, films) = (h.data().join("settings.json"), h.data().join("films"));
    fs::write(&path, with_folder(json_of(&path), "movies_root", &films).to_string()).unwrap();
    let (before, first) = (own_settings(&h, &id), h.transitions(&id).len());
    let mut c = copy_client(&h);
    let refusal = c.err("review_action", json!({"job": id, "action": "approve", "overrides": {}}));
    let head = format!("movies_root {} is inside lazymkv's own folder ", films.display());
    assert!(refusal.starts_with(&head), "{refusal}");
    h.settle();
    assert_eq!((h.state_of(&id).as_str(), h.transitions(&id).len()), ("NeedsReview", first));
    assert_eq!(own_settings(&h, &id), before);
    assert!(!h.job_dir(&id).join("review.json").exists());
}

/// A folder that cannot be written into the job's own settings refuses the approval: a restart would decide without it.
#[test]
fn a_folder_that_cannot_be_kept_refuses_the_approval() {
    let h = harness(&[], json!({"movies_root": null}));
    let id = run_to(&h, "NeedsReview");
    h.settle();
    set_settings(&h, json!({"movies_root": h.library().to_str().unwrap()}));
    let path = h.job_dir(&id).join("settings.json");
    let kept = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let mut c = copy_client(&h);
    let refusal = c.err("review_action", json!({"job": id, "action": "approve", "overrides": {}}));
    assert!(refusal.starts_with(&format!("{}: ", path.display())), "{refusal}");
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    fs::remove_dir(&path).unwrap();
    fs::write(&path, kept).unwrap();
    approve_and_finish(&h, &id, json!({}));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
}

/// A film held after its whole-disc copy takes the folder with the answer that starts the extraction, so it is not
/// held a second time for it. Its sheet there says nothing of the folder.
#[test]
fn a_film_held_after_its_copy_takes_the_folder_with_its_first_answer() {
    let mut settings = common::copy_only();
    settings["movies_root"] = Value::Null;
    let h = harness(&["movie-direct-copy-plan", "movie-direct-copy"], settings);
    let id = common::held_after_copy(&h, "movie-direct");
    h.settle();
    let (_, text) = head_and_sheet(&h, &id);
    assert!(!text.contains("Movies folder"), "{text}");
    set_settings(&h, json!({"movies_root": h.library().to_str().unwrap()}));
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    let holds = h.transitions(&id).iter().filter(|line| matches!(line.new, State::NeedsReview { .. })).count();
    assert_eq!(holds, 1);
    assert!(h.library().join(common::FINAL).is_file());
}

#[test]
fn the_engine_never_reads_tmdb_token_from_its_environment() {
    let h = harness(&[], json!({}));
    no_token(&h);
    std::env::set_var("TMDB_TOKEN", "token-sentinel-5d2e");
    h.scan_waits_for_lookups(false);
    let id = run_to(&h, "AwaitingLookup");
    std::env::remove_var("TMDB_TOKEN");
    let requests = h.http().requests();
    assert!(requests.iter().all(|(url, _)| !url.starts_with(lazymkv_clients::TMDB)), "{requests:?}");
    assert!(requests.iter().flat_map(|(_, headers)| headers).all(|(_, value)| !value.contains("token-sentinel-5d2e")));
    let message = h.record(&id).message.unwrap();
    assert!(message.contains("search: no tmdb_token is set"), "{message}");
    assert!(!message.contains("token-sentinel-5d2e") && !message.contains("test-token"));
}

#[test]
fn an_identified_disc_with_two_feature_length_playlists_rips_only_its_main_title() {
    let h = harness(&["movie-direct-main-playlist"], json!({}));
    let id = run_to(&h, "Filed");
    let rips = rips(&h);
    assert_eq!(rips.len(), 1, "{rips:?}");
    assert!(rips[0].contains("t00-00801") && !rips[0].contains("t00-00800"), "{rips:?}");
    assert!(fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap().contains("dischash 200"));
    assert!(!h.record(&id).message.unwrap_or_default().contains("copy mode"));
}

#[test]
fn an_identified_disc_with_three_same_length_playlists_rips_the_one_its_record_names() {
    let h = harness(&["movie-direct-three-playlists"], json!({}));
    let id = run_to(&h, "Filed");
    let rips = rips(&h);
    assert_eq!(rips.len(), 1, "{rips:?}");
    assert!(rips[0].contains("t00-00802"), "{rips:?}");
    assert!(!h.record(&id).message.unwrap_or_default().contains("copy mode"));
}

#[test]
fn a_tv_disc_identified_through_its_seasons_is_held_with_no_path() {
    let h = harness(&["tv-direct-series"], json!({})); // the harness leaves tv_root unset
    let id = run_to(&h, "NeedsReview");
    let status = fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap();
    assert!(status.contains("tmdb tv/900101 200") && status.contains("season-1 200"), "{status}");
    let record = json_of(&h.job_dir(&id).join("tmdb-record.json"));
    assert_eq!(record["seasons"][0]["episodes"], json!([{"episode_number": 1, "name": "Pilot", "runtime": 119}]));
    assert!(h.record(&id).titles.iter().all(|t| t.filed.is_none()));
    assert!(files_under(h.library()).is_empty(), "nothing is written under movies_root (A5, design part 6.6)");
    h.settle();
    let held = h.notifications().into_iter().find(|n| matches!(n.event, NotifyEvent::NeedsReview { .. }));
    let message = held.expect("a held notification").message;
    let told =
        format!(": no folder for shows is set, so I could not file it. Set one, then: lazymkvctl review {id}");
    assert!(message.ends_with(&told), "{message}");
}

/// C3 (notes lines 83 to 88): a re-run of steps 10, 10a and 11 after a Decide in Inspecting whose refetch failed.
mod rerun {
    use super::*;

    /// keep_tuning_evidence on; the harness sets tuning_root to its scratch folder.
    fn on() -> Value {
        json!({"keep_tuning_evidence": true})
    }

    /// The job's ID, with `tmdb-record.json` made stale just before the job's first Probe, so the unit's Decide asks
    /// TMDb for it again (`movie-direct-two-subs-lookup-late` answers that ask with a timeout).
    pub(super) fn stale_before_the_probe(h: &Harness) -> String {
        let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
        let path = h.job_dir(&id).join("tmdb-record.json");
        h.on_spawn(&["-show_streams"], move || {
            let mut copy: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            copy["fetched_at"] = json!("2026-01-01");
            fs::write(&path, serde_json::to_vec_pretty(&copy).unwrap()).unwrap();
        });
        id
    }

    /// The spawns of steps 10 and 10a: the worker, and ffmpeg where it copies the subtitles into an `.mks` evidence
    /// file or reads the sound, so not its `-version` and not the copy of the finished file; each as its program's stem
    /// and its arguments.
    pub(super) fn unit_spawns(h: &Harness) -> Vec<String> {
        h.spawns()
            .into_iter()
            .filter_map(|s| {
                let stem = s.program.file_stem()?.to_str()?.to_string();
                let unit = match stem.as_str() {
                    "lazymkv-ocr" => true,
                    "ffmpeg" => !s.args.iter().any(|a| a == "-version" || a.ends_with(".partial")),
                    _ => false,
                };
                unit.then(|| format!("{stem} {}", s.args.join(" ")))
            })
            .collect()
    }

    fn workers(spawns: &[String]) -> usize {
        spawns.iter().filter(|s| s.starts_with("lazymkv-ocr ")).count()
    }

    /// The reason LookupAnswered's new identity adds to decide.json (design part 8.1, `movie-direct`'s TMDb answer): a
    /// re-run after the round has it, a run with no failed refetch does not, so `decided` leaves it out.
    const REFRESHED: &str = "the identity was made again with the answered lookups (8.1): step tmdb_one, confidence 0.90";

    /// `doc` without its `REFRESHED` line, the comma before it taken away when that line was an array's last.
    fn without_refreshed(doc: &str) -> String {
        let mut lines: Vec<String> = Vec::new();
        for line in doc.lines() {
            if !line.contains(REFRESHED) {
                lines.push(line.to_string());
            } else if !line.ends_with(',') {
                if let Some(last) = lines.last_mut().filter(|last| last.ends_with(',')) {
                    last.pop();
                }
            }
        }
        lines.join("\n")
    }

    /// What the job's first DecisionDone leaves: decide.json, the title's decision and the job's
    /// `subtitle_text_unread` notes, each without the harness's own folder (`common::masked`) and decide.json
    /// without `REFRESHED`, so two harnesses compare.
    pub(super) fn decided(h: &Harness, id: &str) -> String {
        h.wait("DecisionDone", |h| events(h, id).iter().any(|e| matches!(e, Event::DecisionDone { .. })));
        let record = h.record(id);
        let unread: Vec<_> = record
            .notes
            .iter()
            .filter(|n| serde_json::to_value(&n.note).unwrap() == json!("subtitle_text_unread"))
            .collect();
        let text = [
            without_refreshed(&fs::read_to_string(h.job_dir(id).join(KEY).join("decide.json")).unwrap()),
            serde_json::to_string(&record.titles[0].decision).unwrap(),
            serde_json::to_string(&unread).unwrap(),
        ]
        .join("\n");
        common::masked(h, &text)
    }

    pub(super) fn tuning(h: &Harness, id: &str) -> PathBuf {
        h.staging().join(id).join("tuning").join(KEY)
    }

    /// The one `audio-levels-20ms-*` folder of `dir`.
    pub(super) fn level_folder(dir: &Path) -> PathBuf {
        fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.is_dir() && p.file_name().unwrap().to_str().unwrap().starts_with("audio-levels-20ms-"))
            .unwrap_or_else(|| panic!("{}: no level folder", dir.display()))
    }

    fn job_log(h: &Harness, id: &str) -> String {
        fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
    }

    const SKIPPED: &str = "t00-00800: steps 10 and 10a skipped: the staged tuning folder is complete";
    const CLEARED: &str =
        "t00-00800: the staged tuning folder was incomplete, so it was deleted and steps 10 and 10a run again";

    #[test]
    fn a_retry_after_a_lookup_pending_decide_does_not_decode_again() {
        let baseline = harness(&["movie-direct-two-subs"], on());
        let base_id = run_to(&baseline, "Inspecting");
        let expected = decided(&baseline, &base_id);

        let h = harness(&["movie-direct-two-subs", "movie-direct-two-subs-lookup-late"], on());
        let id = stale_before_the_probe(&h);
        run_to(&h, "AwaitingLookup");
        let first = unit_spawns(&h);
        assert_eq!(workers(&first), 2, "{first:?}");
        assert!(events(&h, &id).contains(&Event::LookupPending));
        h.fire_timers();
        let got = decided(&h, &id);
        assert!(events(&h, &id).contains(&Event::LookupAnswered));
        assert_eq!(unit_spawns(&h), first, "steps 10 and 10a ran again");
        assert_eq!(job_log(&h, &id).matches(SKIPPED).count(), 1);
        assert_eq!(got, expected);
    }

    #[test]
    fn an_incomplete_staged_folder_is_deleted_and_both_steps_run_again() {
        let baseline = harness(&["movie-direct-two-subs"], on());
        let base_id = run_to(&baseline, "Inspecting");
        let expected = decided(&baseline, &base_id);

        let h = harness(&["movie-direct-two-subs", "movie-direct-two-subs-lookup-late"], on());
        let id = stale_before_the_probe(&h);
        run_to(&h, "AwaitingLookup");
        let first = unit_spawns(&h);
        let staged = tuning(&h, &id);
        fs::remove_file(level_folder(&staged).join("audio-proxy.json")).unwrap();
        fs::write(staged.join("leftover.txt"), b"x").unwrap();
        let job_subs = h.job_dir(&id).join(KEY).join("subs-ocr");
        fs::write(job_subs.join("leftover.txt"), b"x").unwrap();
        // The stand-in worker answers its runs in turn (stream 0's files, then stream 1's for every later run), so its
        // count starts again for the second unit's two streams.
        fs::remove_file(h.tools().join("lazymkv-ocr.calls.json")).unwrap();
        h.fire_timers();
        let got = decided(&h, &id);
        let second = unit_spawns(&h);
        assert_eq!(second.len(), 2 * first.len(), "{second:?}");
        assert_eq!(workers(&second), 4);
        assert!(!staged.join("leftover.txt").exists() && !job_subs.join("leftover.txt").exists());
        assert!(level_folder(&staged).join("audio-proxy.json").is_file());
        assert!(staged.join("subs-ocr").join("summary.json").is_file());
        assert_eq!(job_log(&h, &id).matches(CLEARED).count(), 1);
        assert!(!job_log(&h, &id).contains(SKIPPED));
        assert_eq!(got, expected);
    }

    /// Task 18's deferred item 2: a staged tuning folder that reads as absent while the staging share does not answer
    /// deletes none of the job folder's outputs of steps 10 and 10a; the job waits for the share, and once it answers
    /// both steps run again.
    #[test]
    fn an_absent_staged_folder_on_an_unreachable_share_waits_and_deletes_nothing() {
        let baseline = harness(&["movie-direct-two-subs"], on());
        let base_id = run_to(&baseline, "Inspecting");
        let expected = decided(&baseline, &base_id);

        let h = harness(&["movie-direct-two-subs", "movie-direct-two-subs-lookup-late"], on());
        let id = stale_before_the_probe(&h);
        run_to(&h, "AwaitingLookup");
        let first = unit_spawns(&h);
        fs::remove_dir_all(tuning(&h, &id)).unwrap();
        let label_dir = h.job_dir(&id).join(KEY);
        let job_subs = label_dir.join("subs-ocr");
        let job_levels = level_folder(&label_dir);
        assert!(job_subs.is_dir());
        fs::remove_file(h.tools().join("lazymkv-ocr.calls.json")).unwrap();
        let staging = h.staging().to_str().unwrap().to_string();
        h.shares().set_reach(&staging, Reach::Unreachable("cable out".into()));
        h.fire_timers();
        h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
        assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Inspecting) });
        assert!(job_subs.is_dir() && job_levels.is_dir(), "the job folder's outputs are kept");
        assert!(!job_log(&h, &id).contains(CLEARED));
        assert_eq!(unit_spawns(&h), first, "steps 10 and 10a did not run");

        h.shares().set_reach(&staging, Reach::Reachable);
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("retry", json!({"job": id}));
        let got = decided(&h, &id);
        let second = unit_spawns(&h);
        assert_eq!(second.len(), 2 * first.len(), "{second:?}");
        assert!(level_folder(&tuning(&h, &id)).join("audio-proxy.json").is_file());
        assert!(job_subs.join("summary.json").is_file());
        assert_eq!(got, expected);
    }

    /// Task 18's deferred item 1: a staged tuning folder that cannot be deleted is a write error on staging (T5-R56),
    /// classed by the share check, so on a share that answers it waits as AwaitingShare with `WriteError`.
    #[test]
    fn a_staged_folder_that_cannot_be_deleted_waits_with_a_write_error() {
        // movie-direct's one English stream: no step 10 and no worker run, so the first unit is short under load.
        let h = harness(&["movie-direct-two-subs-lookup-late"], on());
        let id = stale_before_the_probe(&h);
        run_to(&h, "AwaitingLookup");
        let staged = tuning(&h, &id);
        fs::remove_dir_all(&staged).unwrap();
        fs::write(&staged, b"a file where the folder goes").unwrap();
        h.fire_timers();
        h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
        h.settle();
        let record = h.record(&id);
        assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Inspecting) });
        let write = Failure { class: FailureClass::Output, output: Some(OutputCause::WriteError) };
        assert!(events(&h, &id).contains(&Event::DecisionFailed { failure: write }));
        let message = record.message.unwrap();
        let head = format!("{}: the incomplete staged tuning folder could not be deleted: ", staged.display());
        assert!(message.starts_with(&head), "{message}");
        assert!(level_folder(&h.job_dir(&id).join(KEY)).is_dir(), "the job folder's level folder is kept");
    }

    #[test]
    fn with_the_setting_off_streamhash_txt_marks_the_folder_complete() {
        let h = harness(&["movie-direct-two-subs", "movie-direct-two-subs-lookup-late"], json!({}));
        let id = stale_before_the_probe(&h);
        begun_before_the_questions(&h);
        h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
        let staged = tuning(&h, &id);
        assert!(staged.join("streamhash.txt").is_file());
        assert!(fs::read_dir(&staged).unwrap().all(|e| {
            !e.unwrap().file_name().to_str().unwrap().starts_with("audio-levels-20ms-")
        }));
        let first = unit_spawns(&h);
        h.fire_timers();
        decided(&h, &id);
        assert_eq!(unit_spawns(&h), first, "steps 10 and 10a ran again");
        assert_eq!(job_log(&h, &id).matches(SKIPPED).count(), 1);
    }

    #[test]
    fn a_title_without_step_10_is_complete_without_summary_json() {
        let h = harness(&["movie-direct-two-subs-lookup-late"], on());
        let id = stale_before_the_probe(&h);
        run_to(&h, "AwaitingLookup");
        let staged = tuning(&h, &id);
        assert!(!staged.join("subs-ocr").exists(), "movie-direct has one English subtitle stream");
        assert!(level_folder(&staged).join("audio-proxy.json").is_file());
        let first = unit_spawns(&h);
        assert_eq!(workers(&first), 0);
        h.fire_timers();
        decided(&h, &id);
        assert_eq!(unit_spawns(&h), first, "step 10a ran again");
        assert_eq!(job_log(&h, &id).matches(SKIPPED).count(), 1);
    }

    /// T5-R66: with the setting on, a title without an audio stream has no level folder, and its staged streamhash.txt
    /// marks the folder complete, so a re-run skips steps 10 and 10a.
    #[test]
    fn a_title_without_an_audio_stream_is_skipped_as_complete_on_a_rerun() {
        let h = no_audio(&["movie-direct-two-subs-lookup-late"], on());
        let id = stale_before_the_probe(&h);
        assert_eq!(run_to_or_failed(&h, "AwaitingLookup"), id);
        let first = unit_spawns(&h);
        assert!(first.is_empty(), "{first:?}");
        h.fire_timers();
        decided(&h, &id);
        assert_eq!(unit_spawns(&h), first, "steps 10 and 10a ran again");
        assert!(!job_log(&h, &id).contains(CLEARED));
        assert_eq!(job_log(&h, &id).matches(SKIPPED).count(), 1);
    }
}

// Phase 3 pull request 6, Task 10: the extraction of the chosen titles from the whole-disc copy, their verification,
// and the file phase that finds each title's file under `extract\` (T36-R17, T36-R18, T36-R28, T36-R29).

/// The second title of the copy plan's disc.
const CUT_KEY: &str = "t01-00801";

/// movie-direct planned in copy mode and copied (T36-E16's stack), then `variant` when given, with `copy_only`'s
/// settings.
fn copy_harness(variant: Option<&str>) -> Harness {
    let mut variants = vec!["movie-direct-copy-plan", "movie-direct-copy"];
    variants.extend(variant);
    harness(&variants, common::copy_only())
}

/// A client that has read its snapshot.
fn copy_client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// Waits until the job `id` is Filed or Failed, and asserts Filed, naming the record's message otherwise.
fn wait_filed(h: &Harness, id: &str) {
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

/// The extractions the job asked of makemkvcon: each spawn whose arguments hold `mkv` and a `file:` source, as its
/// arguments joined by spaces.
fn extractions(h: &Harness) -> Vec<Vec<String>> {
    let extracts = |spawn: &Spawn| {
        spawn.args.iter().any(|arg| arg == "mkv") && spawn.args.iter().any(|arg| arg.starts_with("file:"))
    };
    h.spawns().into_iter().filter(extracts).map(|spawn| spawn.args).collect()
}

/// The extractions of the title `key`: those whose output folder, the last argument, ends with `key`.
fn extractions_of(h: &Harness, key: &str) -> Vec<Vec<String>> {
    extractions(h).into_iter().filter(|args| args.last().is_some_and(|dir| dir.ends_with(key))).collect()
}

/// `<staging>/<id>/extract/<key>`, a title's extraction folder (T36-R18).
fn extract_dir(h: &Harness, id: &str, key: &str) -> PathBuf {
    h.staging().join(id).join("extract").join(key)
}

/// Every spawn whose arguments name `key` anywhere.
fn spawns_naming(h: &Harness, key: &str) -> Vec<Spawn> {
    h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg.contains(key))).collect()
}

/// T36-R17, T36-R18, T36-R29: the chosen title is extracted from the copy into `extract\<key>\`, verified and filed;
/// no `rip\` folder is made, the extraction's log is `<key>/extract.txt` in the job folder, and the title not chosen
/// is never extracted, identified or probed.
#[test]
fn the_chosen_title_is_extracted_verified_and_filed() {
    let h = copy_harness(None);
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    assert_eq!(files_under(&extract_dir(&h, &id, KEY)), set(&["title_t00.mkv"]));
    assert!(!h.staging().join(&id).join("rip").exists(), "a rip folder was made");
    assert!(h.job_dir(&id).join(KEY).join("extract.txt").is_file());
    assert!(!h.job_dir(&id).join(KEY).join("rip.txt").exists());
    assert_eq!(extractions(&h).len(), 1, "{:?}", extractions(&h));
    assert_eq!(extractions_of(&h, KEY).len(), 1);
    assert!(!extract_dir(&h, &id, CUT_KEY).exists());
    assert!(spawns_naming(&h, CUT_KEY).is_empty(), "{:?}", spawns_naming(&h, CUT_KEY));
    assert!(spawns_naming(&h, "title_t01").is_empty(), "{:?}", spawns_naming(&h, "title_t01"));
    let record = h.record(&id);
    assert!(common::title(&record, KEY).verified);
    assert!(common::title(&record, KEY).filed.is_some());
    assert!(!common::title(&record, CUT_KEY).verified);
    assert!(final_path(&h).is_file());
}

/// T36-R13: a title whose copy had hash errors keeps `copy_hash_errors` among its reasons once its extraction is
/// verified, so the owner still hears of it.
#[test]
fn a_title_extracted_from_a_copy_with_hash_errors_keeps_the_reason_once_verified() {
    let h = copy_harness(Some("movie-direct-copy-hash"));
    let id = common::held_after_copy(&h, "movie-direct");
    assert!(common::title(&h.record(&id), KEY).rip_reviews.contains(&ReviewReason::CopyHashErrors));
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    h.wait("the title verified", |h| common::title(&h.record(&id), KEY).verified);
    let record = h.record(&id);
    let title = common::title(&record, KEY);
    assert!(title.rip_reviews.contains(&ReviewReason::CopyHashErrors), "{:?}", title.rip_reviews);
    assert_eq!(extractions_of(&h, KEY).len(), 1);
}

/// T36-R28: the engine stops once ReviewApproved is persisted, before the space check runs, so the record still holds
/// the plan made before the copy, with a role for each candidate. After the restart the extraction makes the plan
/// again with the owner's answers and extracts only the chosen title.
#[test]
fn a_restart_right_after_the_approval_extracts_only_the_chosen_title() {
    let h = copy_harness(None);
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    h.stop_at_event(|event| matches!(event, Event::ReviewApproved { .. }));
    let overrides = json!({"titles": [{"title": 0, "role": "feature"}]});
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    h.stopped_at_event("ReviewApproved");
    drop(c);
    let last = h.transitions(&id).pop().unwrap();
    assert!(matches!(last.event, Some(Event::ReviewApproved { .. })), "{last:?}");
    assert_eq!((&last.new, &last.actions), (&State::Extracting, &vec![Action::CheckSpace]));
    assert!(extractions(&h).is_empty());
    h.restart();
    wait_filed(&h, &id);
    assert_eq!(extractions(&h).len(), 1, "{:?}", extractions(&h));
    assert_eq!(extractions_of(&h, KEY).len(), 1);
    assert!(!extract_dir(&h, &id, CUT_KEY).exists());
}

/// T36-E23: the engine stops once ReviewApproved is persisted, and the saved answers are then removed. After the
/// restart the plan cannot be made again, so nothing is extracted and nothing is emptied: the job fails from
/// Extracting with ExtractFailed { Unknown } and sentence 24. The record's plan, with a role for every candidate, is
/// never extracted whole.
#[test]
fn answers_that_cannot_be_read_after_the_approval_extract_nothing() {
    let h = copy_harness(None);
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    h.stop_at_event(|event| matches!(event, Event::ReviewApproved { .. }));
    let overrides = json!({"titles": [{"title": 0, "role": "feature"}]});
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    h.stopped_at_event("ReviewApproved");
    drop(c);
    let answers = h.job_dir(&id).join("review.json");
    assert!(answers.is_file(), "the approval saved its answers");
    fs::remove_file(&answers).unwrap();
    let copy = h.staging().join(&id).join("backup");
    let copied = files_under(&copy);
    assert!(!copied.is_empty());
    h.restart();
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Extracting) });
    let unknown = Failure { class: FailureClass::Unknown, output: None };
    assert_eq!(h.transitions(&id).pop().unwrap().event, Some(Event::ExtractFailed { failure: unknown }));
    let sentence = "the answers of the hold after the copy cannot be read: no title is extracted";
    assert_eq!(record.message.as_deref(), Some(sentence));
    assert!(extractions(&h).is_empty(), "{:?}", extractions(&h));
    assert!(!extract_dir(&h, &id, KEY).exists());
    assert!(!extract_dir(&h, &id, CUT_KEY).exists());
    assert_eq!(files_under(&copy), copied, "the copy was changed");
}

/// Review focus 3, T36-E10: the copy's scan lists the chosen title under another number than the disc's scan does; the
/// extraction asks for the copy's number, and the file filed is the chosen title's.
#[test]
fn the_extraction_takes_the_copy_scans_index_not_the_disc_scans() {
    let h = copy_harness(Some("movie-direct-copy-reordered"));
    let id = common::held_after_copy(&h, "movie-direct");
    assert_eq!(common::title(&h.record(&id), KEY).copy_index, Some(1));
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    let ran = extractions(&h);
    assert_eq!(ran.len(), 1, "{ran:?}");
    let args = &ran[0];
    assert!(args.last().unwrap().ends_with(KEY), "{args:?}");
    assert_eq!(args[args.len() - 2], "1", "{args:?}");
    // The copy's title #1 is written as title_t01.mkv: the copy scan's name for the chosen title.
    assert_eq!(files_under(&extract_dir(&h, &id, KEY)), set(&["title_t01.mkv"]));
    let record = h.record(&id);
    assert_eq!(common::title(&record, KEY).rip_index, Some(1));
    assert!(common::title(&record, KEY).filed.is_some());
    assert!(common::title(&record, CUT_KEY).filed.is_none());
}

/// T36-E9, T36-E10: a title matched through its equal playlist is extracted with the copy scan's file as the index
/// guard's: one extraction, no second scan of the copy, and the job files.
#[test]
fn a_title_matched_through_its_equal_playlist_is_extracted_without_a_mismatch() {
    let h = copy_harness(Some("movie-direct-copy-twin"));
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    assert_eq!(extractions(&h).len(), 1, "{:?}", extractions(&h));
    let copy_scans = h.spawns().into_iter().filter(|spawn| {
        spawn.args.iter().any(|arg| arg == "info") && spawn.args.iter().any(|arg| arg.starts_with("file:"))
    });
    assert_eq!(copy_scans.count(), 1, "the copy was scanned again");
    assert!(!events(&h, &id).iter().any(|e| matches!(e, Event::ExtractFailed { .. })));
}

/// The copy's scans the job asked of makemkvcon: each spawn whose arguments hold `info` and a `file:` source.
fn copy_scans(h: &Harness) -> usize {
    let scans = |spawn: &Spawn| {
        spawn.args.iter().any(|arg| arg == "info") && spawn.args.iter().any(|arg| arg.starts_with("file:"))
    };
    h.spawns().into_iter().filter(scans).count()
}

/// The copy's index an extraction asked for: its argument before the output folder.
fn asked_index(args: &[String]) -> &str {
    &args[args.len() - 2]
}

/// Changes the stand-in `makemkvcon`'s responses with `change`, before the job's runs reach them.
fn change_responses(h: &Harness, change: impl FnOnce(&mut Vec<Value>)) {
    let path = h.tools().join("makemkvcon64.json");
    let mut answers = json_of(&path);
    change(answers["responses"].as_array_mut().unwrap());
    fs::write(&path, answers.to_string()).unwrap();
}

/// The `movie-direct-copy-moved` response of the film's extraction that answers its run `n` (1 or 2).
fn film_extraction(responses: &mut [Value], n: usize) -> &mut Value {
    let film = |response: &&mut Value| response["args_contain"].to_string().contains("t00-00800");
    responses.iter_mut().filter(film).nth(n - 1).unwrap()
}

/// T36-R17, T36-E25: the film's first extraction names another title under the copy's index 0, so the index guard
/// ends it. The copy is scanned again into a numbered file, which then replaces `copy-scan.txt`; the film is matched
/// again under its new number 1, extracted under it, verified and filed. The title already extracted keeps its file
/// and nothing of another title is filed.
#[test]
fn an_extraction_whose_title_moved_scans_the_copy_again_and_extracts_it_under_its_new_number() {
    let h = copy_harness(Some("movie-direct-copy-moved"));
    let id = common::held_after_copy(&h, "movie-direct");
    assert_eq!(common::title(&h.record(&id), KEY).copy_index, Some(0));
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    let ran = extractions(&h);
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert!(ran.iter().all(|args| args.last().unwrap().ends_with(KEY)), "{ran:?}");
    assert_eq!((asked_index(&ran[0]), asked_index(&ran[1])), ("0", "1"), "{ran:?}");
    assert_eq!(copy_scans(&h), 2, "the copy was scanned again once");
    let moved = fs::read_to_string(h.tools().join("copy-scan-moved.txt")).unwrap();
    assert_eq!(fs::read_to_string(h.job_dir(&id).join("copy-scan.txt")).unwrap(), moved);
    assert!(job_log(&h, &id).contains("the index guard found the title moved"), "{}", job_log(&h, &id));
    assert_eq!(files_under(&extract_dir(&h, &id, KEY)), set(&["title_t01.mkv"]));
    let record = h.record(&id);
    let film = common::title(&record, KEY);
    assert_eq!((film.copy_index, film.rip_index), (Some(1), Some(1)));
    assert!(film.filed.is_some());
    let cut = common::title(&record, CUT_KEY);
    assert_eq!(cut.copy_index, Some(0), "a title not yet extracted takes its new number");
    assert!(cut.filed.is_none() && cut.rip_index.is_none());
    assert!(!extract_dir(&h, &id, CUT_KEY).exists());
    let failed = events(&h, &id).into_iter().filter(|e| matches!(e, Event::ExtractFailed { .. })).count();
    assert_eq!(failed, 0);
    assert!(final_path(&h).is_file());
    // The title moved under its first run, so that one began and nothing was measured of it.
    let bytes = json_of(&h.job_dir(&id).join("meta.json"))["total_bytes"].clone();
    let expected = [
        format!("copy - {bytes}: backup.txt"),
        format!("copy - {bytes}: measured"),
        "extract t00-00800 4096: t00-00800/extract.txt".to_string(),
        "extract t00-00800 4096: t00-00800/extract.txt".to_string(),
        "extract t00-00800 4096: measured".to_string(),
    ];
    assert_eq!(common::news_of(&h, &id)[..5], expected);
}

/// T36-R17 and sentence 18: the copy's second scan lists the film under index 0 again, and its second extraction
/// names another title under 0 again. The title fails with sentence 18 exactly; nothing of another title is filed. Each
/// stopped extraction keeps its output.
#[test]
fn an_extraction_whose_title_moves_twice_fails_with_sentence_18() {
    let h = copy_harness(Some("movie-direct-copy-moved"));
    change_responses(&h, |responses| {
        let scan = |response: &&mut Value| response["stdout"] == "copy-scan-moved.txt";
        responses.iter_mut().find(scan).unwrap()["stdout"] = json!("copy-scan.txt");
        let second = film_extraction(responses, 2);
        second.as_object_mut().unwrap().remove("creates");
        second["stdout"] = json!("extract-second.txt");
    });
    let first = fs::read_to_string(h.tools().join("extract-moved.txt")).unwrap();
    fs::write(h.tools().join("extract-second.txt"), format!("MSG:1,0,0,\"second run\"\n{first}")).unwrap();
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    h.wait("Failed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Extracting) });
    let unknown = Failure { class: FailureClass::Unknown, output: None };
    assert_eq!(h.transitions(&id).pop().unwrap().event, Some(Event::ExtractFailed { failure: unknown }));
    let sentence = "the copy listed another title under index 0 twice: title 0 was not extracted";
    assert_eq!(record.message.as_deref(), Some(sentence));
    assert!(job_log(&h, &id).contains(&format!("{KEY}: {sentence}")), "{}", job_log(&h, &id));
    let ran = extractions(&h);
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert!(ran.iter().all(|args| args.last().unwrap().ends_with(KEY) && asked_index(args) == "0"), "{ran:?}");
    assert_eq!(copy_scans(&h), 2);
    // F14 of phase 4's acceptance: the first stopped run keeps its output, and `extract.txt` is the last run's.
    let output = |name: &str| fs::read_to_string(h.job_dir(&id).join(KEY).join(name)).unwrap_or_default();
    assert!(output("extract.txt").contains("second run"), "{}", output("extract.txt"));
    let stopped = output("extract-stopped-1.txt");
    assert!(stopped.contains("MSG:3307") && !stopped.contains("second run"), "{stopped}");
    assert!(!output("extract-stopped-1.txt.exit.json").is_empty() && output("extract-stopped-2.txt").is_empty());
    // As when the second run never began: with no `extract.txt`, a retry still moves the stopped run's output aside.
    fs::remove_file(h.job_dir(&id).join(KEY).join("extract.txt")).unwrap();
    c.ok("retry", json!({"job": id}));
    let failed = |h: &Harness| h.transitions(&id).iter().filter(|line| line.new.as_str() == "Failed").count();
    h.wait("the retry's failure", |h| failed(h) == 2);
    assert_eq!(output("attempt-1/extract-stopped-1.txt"), stopped);
    assert!(output("extract-stopped-1.txt").contains("second run") && output("extract-stopped-2.txt").is_empty());
    assert!(files_under(&extract_dir(&h, &id, KEY)).is_empty());
    assert!(!extract_dir(&h, &id, CUT_KEY).exists());
    assert!(record.titles.iter().all(|title| title.filed.is_none() && title.rip_index.is_none()));
    assert!(!final_path(&h).exists());
}

/// T36-E25: the copy's second scan, after the film's first extraction found it moved, crashes before its end. The
/// extraction fails as ExtractFailed { Unknown } with the scan's sentence; `copy-scan.txt` is left as it was, and the
/// crashed scan stays in its own numbered file. A Retry then extracts again: the copy is scanned once more, the film
/// is found under its new number, extracted and filed.
#[test]
fn a_second_scan_of_the_copy_that_crashes_keeps_copy_scan_txt_and_a_retry_files() {
    let h = copy_harness(Some("movie-direct-copy-moved"));
    change_responses(&h, |responses| {
        let at = responses.iter().position(|response| response["stdout"] == "copy-scan-moved.txt").unwrap();
        let crash = json!({"args_contain": ["info", "file:"], "stdout": "copy-scan-moved.txt",
            "stop_after_line": 3, "exit_code": 17});
        responses.insert(at, crash);
    });
    let id = common::held_after_copy(&h, "movie-direct");
    let scanned = h.job_dir(&id).join("copy-scan.txt");
    let first = fs::read_to_string(&scanned).unwrap();
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    h.wait("Failed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Extracting) });
    let unknown = Failure { class: FailureClass::Unknown, output: None };
    assert_eq!(h.transitions(&id).pop().unwrap().event, Some(Event::ExtractFailed { failure: unknown }));
    let message = record.message.clone().unwrap_or_default();
    assert_eq!(message, "the scan ended without MSG:5011 and a TCOUNT line (exit code 17)");
    assert_eq!(fs::read_to_string(&scanned).unwrap(), first, "copy-scan.txt was changed by the failed scan");
    let crashed = fs::read_to_string(h.job_dir(&id).join("copy-rescan-2.txt")).unwrap();
    assert_eq!(crashed.lines().count(), 3, "{crashed}");
    assert_eq!(common::title(&record, KEY).copy_index, Some(0));
    c.ok("retry", json!({"job": id}));
    wait_filed(&h, &id);
    let ran = extractions_of(&h, KEY);
    let asked: Vec<&str> = ran.iter().map(|args| asked_index(args)).collect();
    assert_eq!(asked, ["0", "0", "1"], "{ran:?}");
    assert_eq!(copy_scans(&h), 3);
    let moved = fs::read_to_string(h.tools().join("copy-scan-moved.txt")).unwrap();
    assert_eq!(fs::read_to_string(&scanned).unwrap(), moved);
    assert_eq!(fs::read_to_string(h.job_dir(&id).join("copy-rescan-3.txt")).unwrap(), moved);
    assert_eq!(files_under(&extract_dir(&h, &id, KEY)), set(&["title_t01.mkv"]));
    assert!(common::title(&h.record(&id), KEY).filed.is_some());
}

/// T36-R5, T36-R17: a licence message in an extraction feeds ExtractFailed with class Licence, so the job waits for
/// MakeMKV to return to Extracting. Nothing is filed.
#[test]
fn a_licence_message_in_an_extraction_waits_for_makemkv() {
    let h = copy_harness(None);
    let base = fs::read_to_string(h.tools().join("extract-00.txt")).unwrap();
    let licence = "MSG:5050,0,0,\"Synthetic licence message\",\"Synthetic licence message\"\n";
    let at = base.find("MSG:5011,").unwrap();
    fs::write(h.tools().join("extract-licence.txt"), format!("{}{licence}{}", &base[..at], &base[at..])).unwrap();
    change_responses(&h, |responses| {
        let film = |response: &&mut Value| response["args_contain"].to_string().contains("t00-00800");
        let film = responses.iter_mut().find(film).unwrap();
        film["stdout"] = json!("extract-licence.txt");
        film.as_object_mut().unwrap().remove("creates");
    });
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    h.wait("AwaitingMakeMkv", |h| ["AwaitingMakeMkv", "Failed", "Filed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingMakeMkv { return_to: Box::new(State::Extracting) });
    let licence = Failure { class: FailureClass::Licence, output: None };
    assert_eq!(h.transitions(&id).pop().unwrap().event, Some(Event::ExtractFailed { failure: licence }));
    assert_eq!(record.message.as_deref(), Some("Synthetic licence message"));
    assert_eq!(extractions_of(&h, KEY).len(), 1);
    assert!(record.titles.iter().all(|title| title.filed.is_none()));
}

/// Two wanted titles, the film and a named cut, are extracted one after the other, each verified, and filed as two
/// editions.
#[test]
fn two_titles_are_extracted_one_after_the_other() {
    let h = copy_harness(None);
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    let titles = json!([{"title": 0, "role": "feature"}, {"title": 1, "role": "cut", "edition": "Extended Cut"}]);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": {"titles": titles}}));
    wait_filed(&h, &id);
    let ran = extractions(&h);
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert!(ran[0].last().unwrap().ends_with(KEY), "{ran:?}");
    assert!(ran[1].last().unwrap().ends_with(CUT_KEY), "{ran:?}");
    assert_eq!(files_under(&extract_dir(&h, &id, CUT_KEY)), set(&["title_t01.mkv"]));
    let record = h.record(&id);
    let film = common::title(&record, KEY).filed.clone().expect("the film is filed").path;
    let cut = common::title(&record, CUT_KEY).filed.clone().expect("the cut is filed").path;
    assert_ne!(film, cut);
    assert!(cut.contains("Extended Cut"), "{cut}");
    assert!(Path::new(&film).is_file() && Path::new(&cut).is_file());
}

/// Spec 6.2 step 7 for an extraction: a first header that does not agree with the disc's scan fails the
/// verification once; the title's folder is emptied and the title extracted again, and the job files.
#[test]
fn a_title_whose_extraction_does_not_verify_is_extracted_again() {
    let h = copy_harness(None);
    let mut short = common::ident_of(&h.tools().join(common::RAW_HEADER));
    short["container"]["properties"]["duration"] = json!(60_000_000_000u64);
    let short = lazymkv_core::testsupport::header_json(&short.to_string());
    fs::write(h.tools().join("header-short.json"), short).unwrap();
    let path = h.tools().join("ffprobe-files.json");
    let mut answers = json_of(&path);
    let first = json!({"args_contain": ["stream_disposition", "title_t00.mkv"], "stdout": "header-short.json"});
    answers["responses"].as_array_mut().unwrap().insert(0, first);
    fs::write(&path, answers.to_string()).unwrap();
    let id = common::held_after_copy(&h, "movie-direct");
    let left = extract_dir(&h, &id, KEY).join("left-by-the-first.bin");
    let marker = left.clone();
    h.on_spawn(&["stream_disposition", "title_t00.mkv"], move || fs::write(&marker, b"first").unwrap());
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    let failed = events(&h, &id).into_iter().filter(|e| matches!(e, Event::TitleVerifyFailed { second: false, .. }));
    assert_eq!(failed.count(), 1);
    assert_eq!(extractions_of(&h, KEY).len(), 2);
    assert!(!left.exists(), "the folder was not emptied");
    assert_eq!(files_under(&extract_dir(&h, &id, KEY)), set(&["title_t00.mkv"]));
    assert!(h.job_dir(&id).join(KEY).join("attempt-1").join("extract.txt").is_file());
    assert_eq!(common::title(&h.record(&id), KEY).verify_failures, 1);
}

/// T36-R22: a cancelled extraction fails as Unknown from Extracting with ExtractFailed; a retry empties the title's
/// folder and extracts it again, and the job files.
#[test]
fn a_cancelled_extraction_fails_and_extracts_again_on_retry() {
    let h = copy_harness(None);
    fs::write(h.tools().join("makemkvcon64.json"), common::hanging(&h, KEY, 3)).unwrap();
    common::hold_without_watchdogs(&h);
    let id = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    common::wait_taken(&h, "4");
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy/makemkvcon64.json");
    fs::copy(base, h.tools().join("makemkvcon64.json")).unwrap();
    fs::write(extract_dir(&h, &id, KEY).join("left-by-the-cut.bin"), b"partial").unwrap();
    c.ok("cancel", json!({"job": id}));
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Extracting) });
    let unknown = Failure { class: FailureClass::Unknown, output: None };
    assert_eq!(h.transitions(&id).pop().unwrap().event, Some(Event::ExtractFailed { failure: unknown }));
    c.ok("retry", json!({"job": id}));
    wait_filed(&h, &id);
    let retried = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::Retry));
    assert_eq!(retried.unwrap().actions, [Action::EmptyTitleDirectory, Action::ExtractTitle]);
    assert_eq!(extractions_of(&h, KEY).len(), 2);
    assert_eq!(files_under(&extract_dir(&h, &id, KEY)), set(&["title_t00.mkv"]));
}

/// T36-R14, spec 7: with staging too short for the wanted titles before the extraction, the job waits in AwaitingSpace
/// to return to Extracting; once room is there its timed check returns it by itself, and it extracts and files.
#[test]
fn staging_short_before_the_extraction_waits_for_space() {
    let h = copy_harness(None);
    let id = common::held_after_copy(&h, "movie-direct");
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_free(&staging, 1);
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &id, 0);
    h.wait("AwaitingSpace", |h| h.state_of(&id) == "AwaitingSpace");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingSpace { return_to: Box::new(State::Extracting) });
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("{staging} needs ")), "{message}");
    assert!(extractions(&h).is_empty());
    h.shares().set_free(&staging, u64::MAX);
    h.timers().fire_lasting(lazymkv_engine::SPACE_CHECK_MINUTES);
    wait_filed(&h, &id);
    assert!(events(&h, &id).contains(&Event::SpaceFreed));
    assert_eq!(extractions(&h).len(), 1, "{:?}", extractions(&h));
}

// Phase 3 pull request 6, Task 11: an extraction runs `makemkvcon`, so it takes the disc phase's token after the
// file-phase slot, and keeps its place in the slot while it waits for the token (T36-R16, T36-R23; spec 10.4).

/// The second disc of these tests: a synthetic volume, as the harness builds any disc but its first scenario's, whose
/// runs the stand-ins answer as they answer movie-direct's.
const SECOND: &str = "disc-b";

/// How many `makemkvcon` runs the engine has asked for, the one a hold keeps from starting included.
fn makemkvcon_runs(h: &Harness) -> usize {
    let makemkvcon = |spawn: &&Spawn| {
        spawn.program.file_stem().is_some_and(|stem| stem.to_string_lossy().starts_with("makemkvcon"))
    };
    h.spawns().iter().filter(makemkvcon).count()
}

/// Takes the first disc out of tok0, whose job was held after its copy, puts `SECOND` in, and waits until the engine
/// has noted it there and has nothing left to do: the second disc's job ID. Its scan does not wait for lookups it has
/// no recording of.
fn second_disc(h: &Harness) -> String {
    h.scan_waits_for_lookups(false);
    h.remove("tok0");
    h.insert("tok0", SECOND);
    let fingerprint = h.fingerprint(SECOND);
    h.wait("the second disc noted", |h| h.drives_json()["drives"]["tok0"]["fingerprint"] == json!(fingerprint));
    h.settle();
    format!("{}-1", fingerprint.to_ascii_lowercase())
}

/// The position among the spawns of the first one whose arguments hold every one of `needles`.
fn spawn_at(h: &Harness, needles: &[&str]) -> usize {
    let holds = |spawn: &Spawn| needles.iter().all(|needle| spawn.args.iter().any(|arg| arg.contains(needle)));
    h.spawns().iter().position(holds).unwrap_or_else(|| panic!("no spawn holds {needles:?}"))
}

/// Waits until the job `id` is held after its copy.
fn wait_held_after_copy(h: &Harness, id: &str) {
    let held = State::NeedsReview { held: Held::AfterCopy };
    h.wait("held after the copy", |h| h.job_ids().iter().any(|job| job == id) && h.record(id).state == held);
}

/// The first job is held after its copy; the second disc goes in and its copy is held before it starts, so the second
/// job holds the disc phase's token; then the first job is approved. Gives the client, the first job, the second job
/// and the hold on the second disc's copy.
fn approved_during_another_discs_copy(h: &Harness) -> (Client, String, String, common::ProbeHold) {
    let a = common::held_after_copy(h, "movie-direct");
    let copy = common::ProbeHold::on(h, &["backup"]);
    let b = second_disc(h);
    assert!(copy.wait_reached(), "the second disc's copy never started");
    let mut c = copy_client(h);
    common::approve_titles(&mut c, &a, 0);
    h.settle();
    (c, a, b, copy)
}

/// Review focus 2, spec 10.4: a disc put in while titles are extracted waits for the extraction. No job is made for it
/// and no second `makemkvcon` starts while the extraction runs; once it ends the disc's job starts, and both jobs end.
#[test]
fn a_disc_put_in_during_an_extraction_waits_for_it() {
    let h = copy_harness(None);
    let a = common::held_after_copy(&h, "movie-direct");
    let extraction = common::ProbeHold::on(&h, &["mkv", "file:", KEY]);
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &a, 0);
    assert!(extraction.wait_reached(), "the extraction never started");
    let runs = makemkvcon_runs(&h);
    let b = second_disc(&h);
    assert_eq!(h.job_ids(), vec![a.clone()], "a job was made for the second disc");
    assert_eq!(makemkvcon_runs(&h), runs, "a second makemkvcon started during the extraction");
    assert_eq!(h.state_of(&a), "Extracting");
    extraction.release();
    wait_filed(&h, &a);
    wait_held_after_copy(&h, &b);
    let extracted = spawn_at(&h, &["mkv", "file:", KEY]);
    assert!(spawn_at(&h, &["backup"]) < extracted, "the first disc's copy");
    let reads = h.spawns().into_iter().enumerate().filter(|(_, spawn)| spawn.args.iter().any(|arg| arg == "disc:0"));
    let after: Vec<usize> = reads.map(|(at, _)| at).filter(|at| *at > extracted).collect();
    assert!(!after.is_empty(), "the second disc was never read after the extraction");
}

/// T36-R16: titles are not extracted while another disc's `makemkvcon` runs. The held job approved during the second
/// disc's copy takes its place in the slot and waits for the token; once the copy has ended and its disc is ejected,
/// the extraction runs and the job is filed.
#[test]
fn an_approval_during_another_discs_rip_extracts_after_it() {
    let h = copy_harness(None);
    let (mut c, a, b, copy) = approved_during_another_discs_copy(&h);
    assert_eq!(h.record(&a).state, State::NeedsReview { held: Held::AfterCopy });
    assert!(!events(&h, &a).iter().any(|event| matches!(event, Event::ReviewApproved { .. })));
    assert!(extractions(&h).is_empty(), "{:?}", extractions(&h));
    // A second approval while the first waits for the token is refused, so the place has one event to free it.
    let overrides = json!({"titles": [{"title": 1, "role": "feature"}]});
    let refused = c.err("review_action", json!({"job": a, "action": "approve", "overrides": overrides}));
    assert_eq!(refused, format!("job {a} is already being answered"));
    copy.release();
    wait_filed(&h, &a);
    wait_held_after_copy(&h, &b);
    let ejected = h.transitions(&b).into_iter().position(|line| line.new == State::Ejected { after_copy: true });
    assert!(ejected.is_some(), "the second disc was not ejected");
    let scans_copy = |spawn: &Spawn| {
        spawn.args.iter().any(|arg| arg == "info") && spawn.args.iter().any(|arg| arg.starts_with("file:"))
    };
    let copy_scans: Vec<usize> =
        h.spawns().iter().enumerate().filter(|(_, spawn)| scans_copy(spawn)).map(|(at, _)| at).collect();
    assert_eq!(copy_scans.len(), 2, "{copy_scans:?}");
    assert!(copy_scans[1] < spawn_at(&h, &["mkv", "file:", KEY]), "the extraction ran before the second copy's scan");
    assert_eq!(extractions(&h).len(), 1, "{:?}", extractions(&h));
}

/// Phase 3 design, part 6.8, T36-R16: a job discarded while its approval waits for the token, with its place in the
/// slot, leaves both: its approval is never delivered once the token is free, and the next job's file phase is
/// granted the place.
#[test]
fn a_job_discarded_while_it_waits_for_the_token_leaves_both_queues() {
    let h = copy_harness(None);
    let (mut c, a, b, copy) = approved_during_another_discs_copy(&h);
    assert_eq!(c.ok("discard", json!({"job": a})), Value::Null);
    assert_eq!(h.state_of(&a), "Discarded");
    copy.release();
    wait_held_after_copy(&h, &b);
    h.settle();
    assert_eq!(h.state_of(&a), "Discarded");
    assert!(!events(&h, &a).iter().any(|event| matches!(event, Event::ReviewApproved { .. })));
    assert!(extractions(&h).is_empty(), "{:?}", extractions(&h));
    common::approve_titles(&mut c, &b, 0);
    h.wait("the next job's extraction", |h| extractions(h).iter().any(|args| args.iter().any(|arg| arg.contains(&b))));
    assert!(events(&h, &b).iter().any(|event| matches!(event, Event::ReviewApproved { .. })));
}

/// Design part 7.3, T36-R16: an approval delivered once the token is free whose transition cannot be persisted leaves
/// the job held, gives its place in the slot back with the job.log line of an undelivered grant, and gives the token
/// back, so the next job's file phase is granted and extracts.
#[test]
fn an_approval_that_cannot_be_persisted_once_the_token_is_free_gives_its_place_back() {
    let h = copy_harness(None);
    let (mut c, a, b, copy) = approved_during_another_discs_copy(&h);
    let refused = a.clone();
    h.refuse_persists(move |record, transition| {
        record.id == refused && matches!(transition.event, Some(Event::ReviewApproved { .. }))
    });
    copy.release();
    wait_held_after_copy(&h, &b);
    let line = "ReviewApproved was not delivered: its transition could not be persisted";
    let job_log = |h: &Harness| fs::read_to_string(h.job_dir(&a).join("job.log")).unwrap_or_default();
    h.wait("the undelivered approval's line", |h| job_log(h).contains(line));
    h.settle();
    h.allow_persists();
    assert_eq!(h.record(&a).state, State::NeedsReview { held: Held::AfterCopy });
    assert!(extractions(&h).is_empty(), "{:?}", extractions(&h));
    common::approve_titles(&mut c, &b, 0);
    h.wait("the next job's extraction", |h| extractions(h).iter().any(|args| args.iter().any(|arg| arg.contains(&b))));
    assert_eq!(h.record(&a).state, State::NeedsReview { held: Held::AfterCopy });
}

/// T36-R23: a share lost during an extraction (staging does not answer its space check) makes the job wait to return
/// to Extracting; its re-check asks staging alone, so a library that does not answer does not keep it waiting, and
/// the job returns and extracts.
#[test]
fn a_share_lost_during_an_extraction_waits_and_returns() {
    let h = copy_harness(None);
    let a = common::held_after_copy(&h, "movie-direct");
    let (staging, library) = (h.staging().to_str().unwrap().to_string(), h.library().to_str().unwrap().to_string());
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".into()));
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &a, 0);
    h.wait("AwaitingShare", |h| h.state_of(&a) == "AwaitingShare");
    h.settle();
    assert_eq!(h.record(&a).state, State::AwaitingShare { return_to: Box::new(State::Extracting) });
    assert!(extractions(&h).is_empty());
    let extraction = common::ProbeHold::on(&h, &["mkv", "file:", KEY]);
    h.shares().set_reach(&library, Reach::Unreachable("cable out".into()));
    h.shares().set_reach(&staging, Reach::Reachable);
    let asked = h.shares().reaches(&library);
    assert_eq!(c.ok("retry", json!({"job": a})), Value::Null);
    assert!(extraction.wait_reached(), "the job did not return to extract");
    assert_eq!(h.shares().reaches(&library), asked, "the library was asked");
    assert!(events(&h, &a).contains(&Event::ShareBack));
    h.shares().set_reach(&library, Reach::Reachable);
    extraction.release();
    wait_filed(&h, &a);
}

/// T36-R16: a Retry of a failed extraction is granted its place in the slot and waits for the token while another
/// disc's copy runs; a second `retry` meanwhile adds nothing. The extraction runs once the copy has ended, the job is
/// filed and frees its place, so the next job's file phase is granted.
#[test]
fn a_retried_extraction_waits_for_the_token_with_its_place() {
    let h = copy_harness(None);
    fs::write(h.tools().join("makemkvcon64.json"), common::hanging(&h, KEY, 3)).unwrap();
    common::hold_without_watchdogs(&h);
    let a = common::held_after_copy(&h, "movie-direct");
    let mut c = copy_client(&h);
    common::approve_titles(&mut c, &a, 0);
    common::wait_taken(&h, "4");
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy/makemkvcon64.json");
    fs::copy(base, h.tools().join("makemkvcon64.json")).unwrap();
    c.ok("cancel", json!({"job": a}));
    h.wait("Failed", |h| h.state_of(&a) == "Failed");
    let copy = common::ProbeHold::on(&h, &["backup"]);
    let b = second_disc(&h);
    assert!(copy.wait_reached(), "the second disc's copy never started");
    assert_eq!(c.ok("retry", json!({"job": a})), Value::Null);
    assert_eq!(c.ok("retry", json!({"job": a})), Value::Null);
    h.settle();
    assert_eq!(h.state_of(&a), "Failed");
    assert_eq!(extractions_of(&h, KEY).len(), 1, "{:?}", extractions(&h));
    copy.release();
    h.wait("the retry delivered", |h| events(h, &a).contains(&Event::Retry));
    wait_filed(&h, &a);
    assert_eq!(events(&h, &a).iter().filter(|event| **event == Event::Retry).count(), 1);
    wait_held_after_copy(&h, &b);
    common::approve_titles(&mut c, &b, 0);
    h.wait("the next job's extraction", |h| extractions(h).iter().any(|args| args.iter().any(|arg| arg.contains(&b))));
}

/// T36-R16, fix round 1 of Task 11: a `rip_again` on a job whose approval waits for the token with its place in the
/// slot only arms it, and the job keeps its place: it is extracted once the token is free, and the next job's approval
/// is not granted while the first job's file phase runs, only once it is filed.
#[test]
fn a_rip_again_on_a_job_waiting_for_the_token_keeps_its_place() {
    let h = copy_harness(None);
    let (mut c, a, b, copy) = approved_during_another_discs_copy(&h);
    assert_eq!(c.ok("rip_again", json!({"job": a})), Value::Null);
    let probe = common::ProbeHold::new(&h);
    copy.release();
    assert!(probe.wait_reached(), "the first job never reached its Probe");
    wait_held_after_copy(&h, &b);
    common::approve_titles(&mut c, &b, 0);
    h.settle();
    assert_eq!(h.state_of(&a), "Inspecting");
    let approved = |event: &Event| matches!(event, Event::ReviewApproved { .. });
    assert!(!events(&h, &b).iter().any(approved), "B was granted A's place");
    probe.release();
    wait_filed(&h, &a);
    assert!(h.record(&a).rip_again);
    h.wait("the next job's extraction", |h| extractions(h).iter().any(|args| args.iter().any(|arg| arg.contains(&b))));
}

/// The passes that are due, and no other (the what-to-keep design, part 10). The evidence is off and the answers are
/// today's, but where a test says otherwise.
mod due_passes {
    use lazymkv_core::keep::PassesFile;
    use lazymkv_core::testsupport::{commentary, programme, raw_file_text};

    use super::rerun::{stale_before_the_probe, unit_spawns};
    use super::*;

    const TWO: &str = "movie-direct-two-audio";
    const ALIKE: &str = "movie-direct-two-audio-alike";
    /// Its Decide asks TMDb for the record again, gets no answer, and gets one an hour later.
    const LATE: &str = "movie-direct-two-subs-lookup-late";
    const RECORD: &str = "https://api.themoviedb.org/3/movie/900001?append_to_response=external_ids";

    const RAN: &str = "ran";
    const NOT_DUE: &str = "skipped: nothing it finds can change what is kept";
    const FOR_EVIDENCE: &str = "ran for the tuning evidence only, not read";
    const AGENT_MODE_OFF: &str = "agent mode is off, so no menu map is made";

    /// Every kind and every language kept.
    fn everything() -> Value {
        json!({
            "sound_languages": "every", "commentaries": "keep", "sound_for_blind": "keep", "music_only": "keep",
            "picture_in_picture": "keep", "simpler_copy": "keep", "same_track_twice": "keep",
            "subtitle_languages": "every", "special_subtitles": "keep", "further_subtitles": "keep",
        })
    }

    fn label(h: &Harness, id: &str) -> PathBuf {
        h.job_dir(id).join(KEY)
    }

    fn passes(h: &Harness, id: &str) -> PassesFile {
        serde_json::from_value(json_of(&label(h, id).join("passes.json"))).unwrap()
    }

    /// The title's document, once the job is decided.
    fn document(h: &Harness, id: &str) -> Value {
        h.wait("DecisionDone", |h| events(h, id).iter().any(|event| matches!(event, Event::DecisionDone { .. })));
        json_of(&label(h, id).join("decide.json"))
    }

    fn decide(h: &Harness) -> (String, Value) {
        h.insert("tok0", "movie-direct");
        let id = job_id(h);
        let doc = document(h, &id);
        (id, doc)
    }

    /// What the document says of the levels, the checksums and the subtitles.
    fn words(doc: &Value) -> [&str; 3] {
        ["levels", "checksums", "subtitles"].map(|pass| doc["passes"][pass].as_str().unwrap())
    }

    /// The verdicts of the document, each with its track.
    fn verdicts(doc: &Value) -> Vec<(&str, &str)> {
        let folders = doc["audio"].as_array().unwrap().iter();
        let candidates = folders.filter_map(|folder| folder["candidates"].as_array()).flatten();
        candidates.map(|each| (each["stream"].as_str().unwrap(), each["verdict"].as_str().unwrap())).collect()
    }

    fn decodes(h: &Harness) -> Vec<Spawn> {
        spawns_holding(h, &["-/filter_complex"])
    }

    /// The runs of the pass that makes the checksums alone.
    fn checksum_runs(h: &Harness) -> usize {
        spawns_holding(h, &["0:a", "streamhash"]).len()
    }

    fn holds(spawn: &Spawn, needle: &str) -> bool {
        spawn.args.iter().any(|arg| arg.contains(needle))
    }

    /// The names of the level folders of the title in the job folder.
    fn level_folders(h: &Harness, id: &str) -> Vec<String> {
        let entries = fs::read_dir(label(h, id)).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut found: Vec<String> = names.filter(|name| name.starts_with("audio-levels-20ms-")).collect();
        found.sort();
        found
    }

    /// What job.log says of the title's passes, line by line.
    fn said(h: &Harness, id: &str) -> Vec<String> {
        let of_the_title = |line: &str| line.find(&format!("{KEY}: ")).map(|at| line[at..].to_string());
        let lines = job_log(h, id).lines().filter_map(of_the_title).collect::<Vec<String>>();
        lines.into_iter().filter(|line| line.contains(": due: ") || line.contains(": skipped: ")).collect()
    }

    #[test]
    fn one_sound_track_is_not_measured() {
        let h = harness(&[], json!({}));
        let id = run_to(&h, "Filed");
        assert_eq!((decodes(&h).len(), spawns_holding(&h, &["streamhash"]).len()), (0, 0));
        let nothing = "this title has no tracks it could tell apart";
        let passes = [
            ("sound levels", nothing), ("sound checksums", nothing), ("subtitle timing and reading", nothing),
            ("menu map", AGENT_MODE_OFF),
        ];
        assert_eq!(said(&h, &id), passes.map(|(pass, why)| format!("{KEY}: {pass}: skipped: {why}")));
        assert_eq!(words(&json_of(&label(&h, &id).join("decide.json"))), [NOT_DUE; 3]);
        assert!(!staged(&h, &id).exists() && !label(&h, &id).join("streamhash.txt").exists());
    }

    #[test]
    fn the_levels_alone_go_into_the_job_folder() {
        let h = harness(&[TWO], json!({}));
        let id = run_to(&h, "Filed");
        let files = files_under(&label(&h, &id).join("audio-levels-20ms-1-2"));
        let written = [
            "cand-2.txt", "command.txt", "ffmpeg.txt", "ffprobe.txt", "graph.txt", "main-fc.txt", "main-mix.txt",
            "manifest.txt", "streams.json",
        ];
        assert_eq!(files, set(&written));
        assert!(!staged(&h, &id).exists() && !label(&h, &id).join("streamhash.txt").exists());
        assert!(!work(&h, &id).exists());
        let [decode] = &decodes(&h)[..] else { panic!("one decode") };
        assert!(!holds(decode, "streamhash") && !holds(decode, "audio-proxy"), "{:?}", decode.args);
        assert!(spawns_holding(&h, &["proxy-check.json"]).is_empty());

        let doc = json_of(&label(&h, &id).join("decide.json"));
        assert_eq!(verdicts(&doc), [("2", "not-judged")]);
        assert_eq!(words(&doc), [RAN, NOT_DUE, NOT_DUE]);
        let levels = passes(&h, &id).levels;
        assert_eq!((levels.due, levels.main, levels.candidates), (true, Some(1), vec![2]));
        let why = "a commentary that nothing marks would be left out, and one of these tracks could be one";
        assert_eq!(said(&h, &id)[0], format!("{KEY}: sound levels: due: {why}"));
        // The menu could name the second track, but with agent mode off nobody makes a map of it.
        let entry = passes(&h, &id).menu_map;
        assert_eq!((entry.due, entry.why.as_str()), (false, AGENT_MODE_OFF));
        assert_eq!(said(&h, &id)[3], format!("{KEY}: menu map: skipped: {AGENT_MODE_OFF}"));
    }

    /// MakeMKV takes a sound track that it finds empty out of the file, so nothing is asked of it (`MSG:4047`).
    #[test]
    fn a_sound_track_that_makemkv_removed_is_not_measured() {
        let h = harness(&[TWO], json!({"keep": {"sound_tracks": "first"}}));
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct");
        let headers = [common::RAW_HEADER, common::PARTIAL_HEADER];
        for file in headers.into_iter().chain(["ffprobe-streams.json"]) {
            fs::copy(base.join(file), h.tools().join(file)).unwrap();
        }
        let said = "Audio track #2 turned out to be empty and was removed from output file";
        let path = h.tools().join("rip.txt");
        let rip = fs::read_to_string(&path).unwrap();
        let removed = format!(
            "MSG:4047,16,3,\"AV sync issue in stream 2 at 0:00:00 : {said}\",\"AV sync issue in stream %1 at %2 : \
             %3\",\"2\",\"0:00:00\",\"{said}\"\nMSG:5005,"
        );
        fs::write(&path, rip.replacen("MSG:5005,", &removed, 1)).unwrap();
        let id = run_to_or_failed(&h, "Filed");
        assert!(unit_spawns(&h).is_empty(), "{:?}", unit_spawns(&h));
        let levels = passes(&h, &id).levels;
        assert_eq!((levels.due, levels.main, levels.candidates), (false, None, vec![]));
    }

    /// In direct mode a title that is not wanted is ripped too. No table is made for it, so it cannot fail the job by
    /// one, and nothing of it is measured but the evidence.
    #[test]
    fn a_title_that_is_not_wanted_gets_no_table() {
        const OTHER: &str = "t01-00801";
        for evidence in [false, true] {
            let h = harness(&["movie-direct-rivals"], json!({"keep_tuning_evidence": evidence}));
            h.insert("tok0", "movie-direct");
            h.run_until("Ejected");
            let id = job_id(&h);
            let roles = json!([{"title": 0, "role": "feature"}, {"title": 1, "role": "ignored"}]);
            let answers = json!({"format": "lazymkv review v1", "overrides": {"titles": roles}, "reviews": []});
            fs::write(h.job_dir(&id).join("review.json"), answers.to_string()).unwrap();
            let header = h.job_dir(&id).join(OTHER).join("header.json");
            h.on_spawn(&["-show_streams", OTHER], move || fs::write(&header, "x").unwrap());
            h.restart();
            h.wait("Filed", |h| ["Filed", "Failed"].contains(&common::logged_state(h, &id).as_str()));
            assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
            assert!(label(&h, &id).join("passes.json").is_file());
            let other = h.job_dir(&id).join(OTHER);
            assert!(!other.join("passes.json").exists() && !other.join("decide.json").exists());
            let log = job_log(&h, &id);
            assert!(!log.contains(&format!("{OTHER}: sound levels: ")), "{log}");
            assert_eq!(fs::read_to_string(other.join("header.json")).unwrap(), "x");
            assert_eq!(decodes(&h).len(), if evidence { 2 } else { 0 });
            assert_eq!(h.staging().join(&id).join("tuning").join(OTHER).exists(), evidence);
            assert!(!other.join("streamhash.txt").exists());
        }
    }

    #[test]
    fn checksums_run_with_the_levels_or_alone() {
        let h = harness(&[ALIKE], json!({}));
        let (id, doc) = decide(&h);
        assert_eq!((decodes(&h).len(), checksum_runs(&h)), (1, 0));
        let folder = label(&h, &id).join("audio-levels-20ms-1-2");
        assert_eq!(fs::read_to_string(folder.join("streamhash.txt")).unwrap().lines().count(), 2);
        let manifest = fs::read_to_string(folder.join("manifest.txt")).unwrap();
        assert_eq!(manifest.matches(MD5).count(), 1, "{manifest}");
        assert_eq!(words(&doc), [RAN, RAN, NOT_DUE]);
        assert!(!staged(&h, &id).exists() && !label(&h, &id).join("streamhash.txt").exists());

        // The levels are not due with commentaries kept, and a second copy would still be left out.
        let h = harness(&[ALIKE], json!({"keep": {"commentaries": "keep"}}));
        let (id, doc) = decide(&h);
        assert_eq!((decodes(&h).len(), checksum_runs(&h)), (0, 1));
        assert!(level_folders(&h, &id).is_empty() && !staged(&h, &id).exists());
        assert!(label(&h, &id).join("streamhash.txt").is_file());
        assert_eq!(words(&doc), [NOT_DUE, RAN, NOT_DUE]);
        assert_eq!(doc["decision"]["facts"]["md5_streams"], json!([1, 2]));

        // With every kind kept nothing is measured, not the subtitles either.
        let h = harness(&["movie-direct-two-subs"], json!({"keep": everything()}));
        let (id, doc) = decide(&h);
        assert!(unit_spawns(&h).is_empty(), "{:?}", unit_spawns(&h));
        assert!(!label(&h, &id).join("subs").exists());
        assert_eq!(words(&doc), [NOT_DUE; 3]);
    }

    /// Levels long enough for a verdict in the place of the scenario's short ones: the movie's, and those of somebody
    /// who talks over it.
    fn long_levels(h: &Harness) {
        let (mix, centre) = programme(420, 1);
        for (name, levels) in [
            ("raw-commentary.txt", &commentary(&mix, 7)),
            ("raw-film-fc.txt", &centre),
            ("raw-film.txt", &mix),
        ] {
            fs::write(h.tools().join(name), raw_file_text(levels, 0.02)).unwrap();
        }
    }

    /// The first track has the packets of the third.
    fn a_copy_before_the_candidate(h: &Harness) {
        let path = h.tools().join("streamhash-1.txt");
        let lines = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = lines.lines().collect();
        let third = lines[2].split_once("MD5=").unwrap().1;
        fs::write(&path, format!("0,a,MD5={third}\n{}\n{}\n", lines[1], lines[2])).unwrap();
    }

    /// What was measured beside what a decision needs changes neither the decision, with its `missing`, nor the sheet
    /// with its marks.
    #[test]
    fn the_evidence_setting_changes_no_decision() {
        type Change = fn(&Harness);
        let nothing: Change = |_| {};
        let scenarios: [(&[&str], Change); 6] = [
            (&[TWO], nothing),
            (&[ALIKE], nothing),
            (&[TWO, "movie-direct-two-audio-commentary"], long_levels),
            (&["movie-direct-marked-first"], nothing),
            // Tracks 1 and 3 are copies, and only with the evidence on 1 is measured too, before 3.
            (&["movie-direct-marked-first"], a_copy_before_the_candidate),
            // Tracks 2 and 3 are copies, and both are asked about.
            (&["movie-direct-three-audio"], nothing),
        ];
        for (at, (variants, change)) in scenarios.into_iter().enumerate() {
            for keep in [json!({}), everything()] {
                let run = |evidence: bool| {
                    let h = harness(variants, json!({"keep": keep, "keep_tuning_evidence": evidence}));
                    change(&h);
                    let id = held(&h);
                    let doc = json_of(&label(&h, &id).join("decide.json"));
                    let mut c = Client::open(&h);
                    c.snapshot();
                    let mut sheet = c.ok("review", json!({"job": id}));
                    // The stamp covers the record's paths too, and each harness has a folder of its own.
                    assert!(sheet.as_object_mut().unwrap().remove("stamp").is_some());
                    // So has each its own file in the way, which was written at another moment.
                    let titles = sheet["titles"].as_array_mut().unwrap().iter_mut();
                    for item in titles.flat_map(|title| title["items"].as_array_mut().unwrap()) {
                        if let Some(file) = item.get_mut("file") {
                            assert!(file["modified_unix"].take().is_u64());
                        }
                    }
                    let text = json!({"decision": doc["decision"]["decision"], "sheet": sheet}).to_string();
                    (common::masked(&h, &text), doc, level_folders(&h, &id))
                };
                let case = format!("{variants:?} {keep}");
                let ((off, doc_off, _), (on, doc_on, folders_on)) = (run(false), run(true));
                assert!(off == on, "{case}\n{off}\n{on}");
                assert_eq!(verdicts(&doc_off), verdicts(&doc_on), "{case}");
                let judged = verdicts(&doc_on);
                if keep != json!({}) {
                    assert_eq!(words(&doc_on)[..2], [FOR_EVIDENCE; 2], "{case}");
                    continue;
                }
                assert_eq!(words(&doc_off)[0], RAN, "{case}");
                match at {
                    2 => assert_eq!(judged, [("2", "commentary")], "{case}"),
                    3 | 4 => {
                        assert_eq!(folders_on, ["audio-levels-20ms-2-1-3"], "{case}");
                        assert_eq!(judged.iter().map(|(track, _)| *track).collect::<Vec<&str>>(), ["3"], "{case}");
                    }
                    5 => assert_eq!(judged.len(), 2, "{case}"),
                    _ => assert_eq!(judged.len(), 1, "{case}"),
                }
            }
        }
    }

    /// With one sound track no pass over the sound is due. `ffmpeg` is found for the subtitles all the same, which are
    /// its only run.
    #[test]
    fn only_the_subtitle_pass_finds_ffmpeg() {
        let h = harness(&[TWO_SUBS], json!({}));
        let id = until_decided(&h);
        let doc = json_of(&label(&h, &id).join("decide.json"));
        assert_eq!(words(&doc), [NOT_DUE, NOT_DUE, RAN]);
        let ffmpeg = h.tools().join(exe_name(Tool::Ffmpeg));
        let mut runs = h.spawns();
        runs.retain(|spawn| spawn.program == ffmpeg && !holds(spawn, "-version"));
        let [copy] = &runs[..] else { panic!("one run of ffmpeg: {runs:?}") };
        assert_eq!(subtitle_copies(&h), [copy.args.clone()]);
        assert!(!events(&h, &id).iter().any(|event| matches!(event, Event::ToolMissing { .. })));
    }

    /// The job is decided without `ffmpeg` and asks for it at the remux, before anything is copied. Once it is there a
    /// retry files the film.
    #[test]
    fn a_job_with_nothing_to_measure_asks_for_ffmpeg_at_the_remux_alone() {
        let h = harness(&[], json!({}));
        let ffmpeg = h.tools().join(exe_name(Tool::Ffmpeg));
        fs::rename(&ffmpeg, ffmpeg.with_extension("aside")).unwrap();
        let id = run_to(&h, "AwaitingTool");
        h.settle();
        assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Remuxing) });
        let missing = events(&h, &id).into_iter().filter(|event| matches!(event, Event::ToolMissing { .. }));
        assert_eq!(missing.collect::<Vec<_>>(), [Event::ToolMissing { tool: Tool::Ffmpeg }]);
        assert!(!h.library().join(".lazymkv-partial").exists());
        fs::rename(ffmpeg.with_extension("aside"), &ffmpeg).unwrap();
        Client::open(&h).ok("retry", json!({"job": id}));
        h.wait("Filed", |h| h.state_of(&id) == "Filed");
        assert!(final_path(&h).is_file());
        assert_eq!(common::remuxes_run(&h).len(), 1);
    }

    /// `movie-direct-three-audio` with only the movie's own language chosen, measured while nobody knows that one and
    /// then waiting for TMDb.
    fn waits_for_the_name() -> (Harness, String) {
        let h = harness(&["movie-direct-three-audio"], json!({"keep": {"sound_languages": ["own"]}}));
        let id = stale_before_the_probe(&h);
        run_to(&h, "AwaitingLookup");
        let levels = passes(&h, &id).levels;
        assert_eq!((levels.due, levels.main, levels.candidates), (true, Some(1), vec![2, 3]));
        assert!(label(&h, &id).join("audio-levels-20ms-1-2-3").join("manifest.txt").is_file());
        (h, id)
    }

    /// TMDb answers with the movie, made in this language.
    fn named(h: &Harness, language: &str) {
        let answer = fs::read_to_string(h.tools().join("tmdb-movie-answer.json")).unwrap();
        let answer = answer.replace(r#""original_language":"en""#, &format!(r#""original_language":"{language}""#));
        h.http().answer(RECORD, 200, answer.as_bytes());
        h.fire_timers();
    }

    #[test]
    fn a_film_named_while_the_job_waits_gets_the_passes_it_needs() {
        let (h, id) = waits_for_the_name();
        named(&h, "fr");
        let doc = document(&h, &id);
        let levels = passes(&h, &id).levels;
        assert_eq!((levels.due, levels.main, levels.candidates), (true, Some(2), vec![3]));
        assert_eq!(level_folders(&h, &id), ["audio-levels-20ms-2-3"]);
        assert_eq!(decodes(&h).len(), 2);
        let why = "a commentary that nothing marks would be left out, and one of these tracks could be one";
        let line = format!("{KEY}: measured again: sound levels: {why}");
        let log = job_log(&h, &id);
        assert_eq!((log.matches(&line).count(), log.matches(": measured again: ").count()), (1, 1), "{log}");
        assert_eq!(words(&doc)[0], RAN);
        assert_eq!(verdicts(&doc).iter().map(|(track, _)| *track).collect::<Vec<&str>>(), ["3"]);
        assert_eq!(doc["decision"]["decision"].get("missing"), None);
    }

    #[test]
    fn a_later_name_that_asks_no_more_measures_nothing_again() {
        let (h, id) = waits_for_the_name();
        let first = unit_spawns(&h);
        let path = label(&h, &id).join("passes.json");
        let mut written = json_of(&path);
        for pass in ["levels", "checksums", "subtitles", "menu_map"] {
            written[pass]["why"] = json!("as it was written");
        }
        fs::write(&path, written.to_string()).unwrap();
        named(&h, "en");
        let doc = document(&h, &id);
        assert_eq!(unit_spawns(&h), first, "nothing is measured again");
        assert!(!job_log(&h, &id).contains(": measured again: "));
        let now = json_of(&path);
        for pass in ["levels", "checksums", "subtitles"] {
            assert_eq!(now[pass], written[pass], "what was measured stays written");
        }
        assert_ne!(now["menu_map"]["why"], written["menu_map"]["why"], "the menu map is not measured for a title");
        assert_eq!(level_folders(&h, &id), ["audio-levels-20ms-1-2-3"]);
        assert_eq!(doc["decision"]["decision"].get("missing"), None);
    }

    /// A job with the levels of two unlike tracks measured, waiting for TMDb.
    fn waits_measured(scenario: &str, change: fn(&Harness)) -> (Harness, String) {
        let h = harness(&[scenario, LATE], json!({}));
        change(&h);
        let id = stale_before_the_probe(&h);
        run_to(&h, "AwaitingLookup");
        assert_eq!(level_folders(&h, &id), ["audio-levels-20ms-1-2"]);
        (h, id)
    }

    #[test]
    fn a_passes_json_that_does_not_read_measures_again() {
        let (h, id) = waits_measured(TWO, |_| {});
        let path = label(&h, &id).join("passes.json");
        fs::write(&path, "{}").unwrap();
        fs::write(label(&h, &id).join("audio-levels-20ms-1-2").join("leftover.txt"), "x").unwrap();
        h.fire_timers();
        let doc = document(&h, &id);
        assert_eq!(decodes(&h).len(), 2);
        assert!(!label(&h, &id).join("audio-levels-20ms-1-2").join("leftover.txt").exists());
        assert!(passes(&h, &id).levels.due);
        let line = format!("{KEY}: passes.json does not read, so this title is measured again: ");
        assert_eq!(job_log(&h, &id).matches(&line).count(), 1);
        assert_eq!((words(&doc)[0], doc["decision"]["decision"].get("missing")), (RAN, None));
    }

    /// A pass over a track that is not in the file would leave a folder that looks whole and lacks that track.
    #[test]
    fn a_candidate_that_the_file_lacks_is_not_measured() {
        let (h, id) = waits_measured(TWO, |_| {});
        let path = label(&h, &id).join("passes.json");
        let mut written = json_of(&path);
        written["levels"]["candidates"] = json!([2, 9]);
        fs::write(&path, written.to_string()).unwrap();
        h.fire_timers();
        h.wait("Failed", |h| h.state_of(&id) == "Failed");
        assert_eq!(h.record(&id).message.as_deref(), Some("t00-00800: the file has no stream 9"));
        assert!(level_folders(&h, &id).is_empty());
    }

    /// The levels were measured, and then only the checksums are due. A level folder without checksums that stays would
    /// hide them.
    #[test]
    fn a_new_measure_leaves_nothing_of_the_earlier_one() {
        let (h, id) = waits_measured(ALIKE, |h| {
            let mut file = common::ident_of(&h.tools().join(common::RAW_HEADER));
            file["tracks"][2]["properties"]["tag_number_of_bytes"] = json!("1");
            common::write_header(h, common::RAW_HEADER, &file);
        });
        let first = passes(&h, &id);
        assert_eq!((first.levels.due, first.checksums.due), (true, false));
        let settings = h.job_dir(&id).join("settings.json");
        let mut own = json_of(&settings);
        own["keep"]["commentaries"] = json!("keep");
        fs::write(&settings, own.to_string()).unwrap();
        let header = label(&h, &id).join("header.json");
        let mut file = json_of(&header);
        file["streams"][2]["tags"] = file["streams"][1]["tags"].clone();
        fs::write(&header, file.to_string()).unwrap();
        h.restart();
        h.fire_timers();
        let doc = document(&h, &id);
        let why = "two tracks have the same format and size, and a second copy would be left out";
        assert!(job_log(&h, &id).contains(&format!("{KEY}: measured again: sound checksums: {why}")));
        assert!(level_folders(&h, &id).is_empty());
        assert!(label(&h, &id).join("streamhash.txt").is_file());
        assert_eq!((decodes(&h).len(), checksum_runs(&h)), (1, 1));
        assert_eq!(words(&doc), [NOT_DUE, RAN, NOT_DUE]);
    }
}

/// No film is filed that differs from its rip (FM-R16, FM-R18 to FM-R20): once the finished file's header is right,
/// FFmpeg's report is compared with MakeMKV's numbers, and three pieces of the film are read from both files.
mod copy_check {
    use std::time::Duration;

    use lazymkv_core::ipc::Envelope;
    use lazymkv_core::recording::header::file_header;
    use lazymkv_tools::{header_args, picture_seconds, piece_args, with_suffix, Piece};

    use super::*;

    const DIFFERS: &str = "the finished file differs from the rip: ";
    /// What `ffmpeg` says of bytes in the rip that it cannot read. It goes on behind them and ends with 0.
    const HOLE: &str =
        "[matroska,webm @ 0x1] [error] 0x00 at pos 123456 (0x1e240) invalid as first byte of an EBML number\n";

    fn raw(h: &Harness, id: &str) -> PathBuf {
        h.staging().join(id).join("rip").join(KEY).join("title_t00.mkv")
    }

    fn run_to_its_end(h: &Harness) -> String {
        h.insert("tok0", "movie-direct");
        let id = job_id(h);
        h.wait("its end", |h| ["Filed", "Failed"].contains(&common::logged_state(h, &id).as_str()));
        id
    }

    /// Runs the film until it fails in the check: its ID and what it says. Nothing is filed, and the rip stays.
    fn not_filed(h: &Harness) -> (String, String) {
        let id = run_to_its_end(h);
        h.settle();
        let record = h.record(&id);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) };
        assert_eq!(record.state, failed, "{:?}", record.message);
        assert!(events(h, &id).iter().any(|event| matches!(event, Event::FileVerifyFailed { .. })));
        assert!(!final_path(h).exists());
        assert_eq!(fs::read(raw(h, &id)).unwrap(), b"lazymkv-test-mkv");
        (id, record.message.unwrap_or_default())
    }

    fn check(h: &Harness, id: &str) -> Value {
        json_of(&h.job_dir(id).join(KEY).join("copy-check.json"))
    }

    /// Changes the report that `ffmpeg` gives of the copy.
    fn report(h: &Harness, change: impl FnOnce(String) -> String) {
        let path = h.tools().join("copy-report.txt");
        let report = change(fs::read_to_string(&path).unwrap());
        fs::write(path, report).unwrap();
    }

    /// Gives every track of the rip MakeMKV's numbers, the ones that `ffmpeg` says of it.
    fn with_makemkvs_numbers(h: &Harness) {
        common::with_makemkvs_numbers(h, common::RAW_HEADER, 1000, 4_000_000);
    }

    fn retried(h: &Harness, id: &str) {
        Client::open(h).ok("retry", json!({"job": id}));
        h.wait("Filed", |h| h.state_of(id) == "Filed");
        assert!(final_path(h).is_file());
    }

    #[test]
    fn every_film_is_checked_against_its_rip() {
        let h = harness(&["movie-direct-two-audio"], json!({}));
        with_makemkvs_numbers(&h);
        let id = run_to_its_end(&h);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
        let folder = h.job_dir(&id).join(KEY);
        let header = fs::read(folder.join("partial-header.json")).unwrap();
        assert_eq!(header, fs::read(h.tools().join("header-partial.json")).unwrap());
        let (raw, partial) = (raw(&h, &id), partial_of(&h, &id));
        let spawns = h.spawns();
        let at = spawns.iter().position(|spawn| spawn.args == header_args(&partial)).expect("the file's header");
        let seconds = picture_seconds(&file_header(&fs::read(folder.join("header.json")).unwrap()).unwrap());
        let wanted: Vec<Vec<String>> = [Piece::Start, Piece::Middle, Piece::End]
            .into_iter()
            .flat_map(|piece| [&raw, &partial].map(|file| piece_args(file, piece, seconds)))
            .collect();
        assert_eq!(spawns[at + 1..].iter().map(|spawn| spawn.args.clone()).collect::<Vec<_>>(), wanted);
        assert!(spawns[at..].iter().all(|spawn| spawn.program == h.tools().join(exe_name(Tool::Ffprobe))));
        let track = |n: u32| json!({"rip": n, "file": n, "packets": 1000, "bytes": 4_000_000});
        let tracks = [0, 1, 2].map(track);
        assert_eq!(check(&h, &id), json!({"tracks": tracks, "pieces": 3, "differences": []}));
        let log = job_log(&h, &id);
        for run in ["partial-header.json", "piece-1-rip", "piece-1-file", "piece-3-file"] {
            assert!(log.contains(&format!("run {KEY}/{run}: ")), "{log}");
            assert!(log.contains(&format!("ended {KEY}/{run}: exit 0 after ")), "{log}");
        }
        assert!(!log.contains("MakeMKV's numbers"), "{log}");
    }

    /// FM-R16: a rip without MakeMKV's numbers is no failure. Its packets are then counted only by what FFmpeg read and
    /// wrote, and job.log says so.
    #[test]
    fn a_rip_without_makemkvs_numbers_is_filed_with_a_line_in_the_log() {
        let h = harness(&[], json!({}));
        let id = run_to_its_end(&h);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
        let line = format!(
            "{KEY}: the rip's header lacks MakeMKV's numbers for 2 of the 2 tracks, so the packet counts of these are \
             compared only between what ffmpeg read and what it wrote"
        );
        assert_eq!(job_log(&h, &id).matches(&line).count(), 1, "{}", job_log(&h, &id));
    }

    #[test]
    fn a_file_that_differs_is_not_filed() {
        let h = harness(&["movie-direct-copy-differs"], json!({}));
        let (id, message) = not_filed(&h);
        let difference = "track 2 (audio): the packets at 0:00:00 differ";
        assert_eq!(message, format!("{DIFFERS}{difference}"));
        assert_eq!(common::pieces_listed(&h).len(), 2, "the first difference ends the check");
        let found = check(&h, &id);
        assert_eq!((&found["pieces"], &found["differences"]), (&json!(1), &json!([difference])));
        assert!(job_log(&h, &id).contains(&format!("{KEY}: {message}")), "{}", job_log(&h, &id));
        retried(&h, &id);
        assert_eq!((common::remuxes_run(&h).len(), common::pieces_listed(&h).len()), (2, 8));
        assert_eq!(check(&h, &id)["differences"], json!([]));
    }

    /// FM-R16, FM-R35: the rip lost a packet on its way to FFmpeg, whose own two numbers agree. MakeMKV's shows it, and
    /// the finished file is not blamed. The share may have cut the read short, so Retry can mend it.
    #[test]
    fn a_copy_with_a_packet_too_few_is_not_filed() {
        let h = harness(&["movie-direct-two-audio"], json!({}));
        with_makemkvs_numbers(&h);
        let whole = fs::read_to_string(h.tools().join("copy-report.txt")).unwrap();
        report(&h, |report| {
            assert_eq!(report.matches("#0:1 (audio): 1000 packets").count(), 2);
            report.replace("#0:1 (audio): 1000 packets", "#0:1 (audio): 999 packets")
        });
        let (id, message) = not_filed(&h);
        let difference = "the rip lacks a part of track 2 (audio): MakeMKV wrote 1000 packets, ffmpeg could read 999";
        assert_eq!(message, format!("{difference}{RETRY_ONCE}"));
        assert!(job_log(&h, &id).contains(&format!("{KEY}: {message}")), "{}", job_log(&h, &id));
        assert!(common::pieces_listed(&h).is_empty(), "the counts end the check before a piece is read");
        let found = check(&h, &id);
        assert_eq!((&found["pieces"], &found["differences"]), (&json!(0), &json!([difference])));
        assert_eq!(found["tracks"][1], json!({"rip": 1, "file": 1, "packets": 999, "bytes": 4_000_000}));
        report(&h, |_| whole);
        retried(&h, &id);
        assert_eq!(check(&h, &id)["differences"], json!([]));
    }

    /// FM-R35: FFmpeg wrote fewer packets of the sound than it read, which is the finished file's fault. It stays that
    /// one's when the pictures lack something in the rip as well, and the user is told both.
    #[test]
    fn a_copy_that_lost_a_packet_differs_from_the_rip() {
        let of_file = "track 2 (audio): 1000 packets in the rip, 999 in the file";
        let of_rip = "the rip lacks a part of track 1 (video): MakeMKV wrote 1000 packets, ffmpeg could read 998";
        for (pictures, told) in [("1000", vec![of_file]), ("998", vec![of_file, of_rip])] {
            let h = harness(&["movie-direct-two-audio"], json!({}));
            with_makemkvs_numbers(&h);
            report(&h, |report| {
                let report = report.replace("#0:0 (video): 1000 packets", &format!("#0:0 (video): {pictures} packets"));
                report.replace("#0:1 (audio): 1000 packets muxed", "#0:1 (audio): 999 packets muxed")
            });
            let (id, message) = not_filed(&h);
            assert_eq!(message, format!("{DIFFERS}{}", told.join("; ")));
            let found = check(&h, &id);
            assert_eq!((&found["pieces"], &found["differences"]), (&json!(0), &json!(told)));
        }
    }

    #[test]
    fn a_copy_without_a_report_is_not_filed() {
        let h = harness(&[], json!({}));
        report(&h, |_| "[verbose] Exiting with exit code 0\n".to_string());
        let (id, message) = not_filed(&h);
        let unnamed = ["1 (video)", "2 (audio)"].map(|track| format!("ffmpeg's report does not name track {track}"));
        assert_eq!(message, format!("{DIFFERS}{}", unnamed.join("; ")));
        assert_eq!(check(&h, &id)["tracks"], json!([{"rip": 0, "file": 0}, {"rip": 1, "file": 1}]));
    }

    /// What an earlier check left in the film's folder goes before the film is copied again, also when that copy then
    /// fails.
    #[test]
    fn what_an_earlier_check_left_goes_before_the_next_copy() {
        let h = harness(&["movie-direct-copy-differs"], json!({}));
        let (id, _) = not_filed(&h);
        let folder = h.job_dir(&id).join(KEY);
        let of_a_check = || {
            let names = files_under(&folder).into_iter();
            names.filter(|name| name.starts_with("piece-") || name == "copy-check.json").collect::<Vec<_>>()
        };
        assert_eq!(of_a_check().len(), 1 + 2 * 2, "{:?}", of_a_check());
        common::change_answer(&h, "ffmpeg-files.json", &common::REMUX, |copy| copy["exit_code"] = json!(1));
        Client::open(&h).ok("retry", json!({"job": id}));
        let failed = |h: &Harness| events(h, &id).iter().any(|event| matches!(event, Event::RemuxFailed { .. }));
        h.wait("the failed copy", failed);
        h.settle();
        assert_eq!(h.record(&id).message.as_deref(), Some("ffmpeg exited with code 1"));
        assert_eq!(of_a_check(), Vec::<String>::new());
    }

    /// FM-R9, FM-R34: a film that is compared whole is held against FFmpeg's counts, since `ffprobe` can stop without a
    /// word in both files at one place. Another number is a failed read of that file, and no difference.
    #[test]
    fn a_short_film_is_listed_with_all_its_packets() {
        // By MakeMKV's length of its pictures the film has three minutes. Each listing holds two packets of a track.
        let short = |packets: u32| {
            let h = harness(&[], json!({}));
            let mut rip = common::ident_of(&h.tools().join(common::RAW_HEADER));
            rip["tracks"][0]["properties"]["tag_duration"] = json!("00:03:00.000000000");
            common::write_header(&h, common::RAW_HEADER, &rip);
            report(&h, |report| report.replace("1000 packets", &format!("{packets} packets")));
            h
        };
        let h = short(2);
        let id = run_to_its_end(&h);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
        assert_eq!((common::pieces_listed(&h).len(), &check(&h, &id)["pieces"]), (2, &json!(1)));

        for counted in [1, 3] {
            let h = short(counted);
            let (id, message) = not_filed(&h);
            let said = format!("ffprobe listed 2 packets of track 1 (video) in the rip, and ffmpeg read {counted}");
            assert_eq!(message, said);
            assert_eq!(common::pieces_listed(&h).len(), 1);
            assert!(job_log(&h, &id).contains(&format!("{KEY}: {said}")), "{}", job_log(&h, &id));
            assert!(!h.job_dir(&id).join(KEY).join("copy-check.json").exists());
        }

        // The finished file's list of the sound ends one packet early. By the packets alone that is a difference.
        let h = short(2);
        let packets = fs::read_to_string(h.tools().join("packets.csv")).unwrap();
        let fewer: Vec<&str> = packets.lines().filter(|line| !line.starts_with("1,8000000,")).collect();
        fs::write(h.tools().join("fewer.csv"), fewer.join("\n")).unwrap();
        let answer = json!({"args_contain": common::FILE_LISTED, "stdout": "fewer.csv"});
        common::answer_first(&h, "ffprobe-files.json", answer);
        let (_, message) = not_filed(&h);
        assert_eq!(message, "ffprobe listed 1 packets of track 2 (audio) in the finished file, and ffmpeg wrote 2");
    }

    /// A read that failed says in the message and in job.log whose it was, also where `ffprobe`'s sentence does not
    /// name the file.
    #[test]
    fn a_read_that_fails_says_which_file_it_was() {
        for (needles, file) in [
            (common::RIP_LISTED, "the rip"),
            (common::FILE_LISTED, "the finished file"),
            (common::FILE_HEADER, "the finished file"),
        ] {
            let h = harness(&[], json!({}));
            let answer = json!({"args_contain": needles, "stdout": "packets.csv", "exit_code": 1});
            common::answer_first(&h, "ffprobe-files.json", answer);
            let (id, message) = not_filed(&h);
            assert_eq!(message, format!("{file}: ffprobe exited with code 1"), "{needles:?}");
            assert!(job_log(&h, &id).contains(&format!("{KEY}: {message}")), "{}", job_log(&h, &id));
        }
    }

    /// The rip's file name may hold the disc's name, so the sentence about its copy does not.
    #[test]
    fn a_copy_cut_short_does_not_name_the_rip() {
        let h = harness(&[], json!({}));
        report(&h, |report| format!("[in#0/matroska,webm @ 0x1] [error] Read error\n{report}"));
        let id = run_to_its_end(&h);
        let said = "ffmpeg could not read the rip to its end (Read error)";
        assert_eq!(h.record(&id).message.as_deref(), Some(said));
    }

    /// Both titles are the film's, and the difference is in the second: then the first is not filed either.
    #[test]
    fn a_difference_in_the_second_title_files_neither() {
        let h = harness(&["movie-direct-rivals"], json!({}));
        let packets = fs::read_to_string(h.tools().join("packets.csv")).unwrap();
        let hash = "murmur3:00000000000000000000000000000001";
        fs::write(h.tools().join("other.csv"), packets.replacen(hash, "murmur3:other", 1)).unwrap();
        let answer = json!({"args_contain": ["-show_data_hash", "t01-00801.mkv.partial"], "stdout": "other.csv"});
        common::answer_first(&h, "ffprobe-files.json", answer);
        let id = common::held(&h, "movie-direct");
        common::rivals(&h, None);
        let answers = json!({"titles": [{"title": 0, "role": "feature"},
                                        {"title": 1, "role": "cut", "edition": "Extended Cut"}]});
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answers}));
        h.wait("its end", |h| ["Filed", "Failed"].contains(&common::logged_state(h, &id).as_str()));
        h.settle();
        let record = h.record(&id);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) };
        assert_eq!(record.state, failed, "{:?}", record.message);
        let difference = "track 1 (video): the packets at 0:00:00 differ";
        assert_eq!(record.message, Some(format!("{DIFFERS}{difference}")));
        let found = |key: &str| json_of(&h.job_dir(&id).join(key).join("copy-check.json"))["differences"].clone();
        assert_eq!((found(KEY), found("t01-00801")), (json!([]), json!([difference])));
        let films: Vec<_> = files_under(h.library()).into_iter().filter(|name| name.ends_with(".mkv")).collect();
        assert_eq!(films, Vec::<String>::new());
        assert!(record.titles.iter().all(|title| title.in_library.is_none()));
    }

    /// FM-R16: without MakeMKV's numbers nothing else shows that something of the rip is missing. With them the counts
    /// do, and FFmpeg's line alone is no failure.
    #[test]
    fn a_hole_in_a_rip_without_makemkvs_numbers_is_a_failed_read() {
        let h = harness(&[], json!({}));
        report(&h, |report| format!("{HOLE}{report}"));
        let (id, message) = not_filed(&h);
        let said = "ffmpeg could not read a part of the rip (invalid as first byte of an EBML number), and the rip's \
                    header lacks MakeMKV's numbers, which would show what is missing. The disc has to be ripped \
                    again: Retry copies the same rip and fails the same way";
        assert_eq!(message, said);
        assert!(job_log(&h, &id).contains(&format!("{KEY}: {said}")), "{}", job_log(&h, &id));
        assert!(!h.job_dir(&id).join(KEY).join("copy-check.json").exists(), "nothing was compared");

        let h = harness(&[], json!({}));
        with_makemkvs_numbers(&h);
        report(&h, |report| format!("{HOLE}{report}"));
        let id = run_to_its_end(&h);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);

        // A track that has this text for a name is no hole.
        let h = harness(&[], json!({}));
        report(&h, |report| {
            format!("[info]       title           : invalid as first byte of an EBML number\n{report}")
        });
        let id = run_to_its_end(&h);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    }

    /// FM-R9: `ffprobe` can stop without a word and with exit code 0. An empty listing is a failed read of that file,
    /// whichever it is, and no difference from the other's.
    #[test]
    fn an_empty_listing_is_no_pass() {
        for (needles, file) in [(common::RIP_LISTED, "the rip"), (common::FILE_LISTED, "the finished file")] {
            let h = harness(&[], json!({}));
            fs::write(h.tools().join("empty.csv"), "").unwrap();
            common::answer_first(&h, "ffprobe-files.json", json!({"args_contain": needles, "stdout": "empty.csv"}));
            let (_, message) = not_filed(&h);
            assert_eq!(message, format!("{file} holds no picture in the piece at its start"));
        }
    }

    /// The rip is read again by the check, and it may be gone by then.
    #[test]
    fn a_rip_that_is_gone_ends_the_check() {
        let h = harness(&[], json!({}));
        let rip = raw(&h, &job_id(&h));
        let aside = rip.with_extension("aside");
        let (from, to) = (rip.clone(), aside.clone());
        h.on_spawn(&common::FILE_HEADER, move || fs::rename(&from, &to).unwrap());
        let id = run_to_its_end(&h);
        let record = h.record(&id);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) };
        assert_eq!(record.state, failed, "{:?}", record.message);
        let message = format!("the rip: {} holds 0 .mkv files, not one", rip.parent().unwrap().display());
        assert_eq!(record.message, Some(message));
        fs::rename(&aside, &rip).unwrap();
        retried(&h, &id);
    }

    /// FM-R20: with several sound tracks the listings would add much to the job's folder, so of each only its errors
    /// and its end stay. And they are nothing for a client.
    #[test]
    fn the_check_keeps_no_listing() {
        let h = harness(&[], json!({}));
        let mut c = Client::open(&h);
        let id = run_to_its_end(&h);
        assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
        let folder = h.job_dir(&id).join(KEY);
        for name in (1..=3).flat_map(|n| ["rip", "file"].map(|side| format!("piece-{n}-{side}"))) {
            let out = folder.join(&name);
            assert!(!out.exists() && !with_suffix(&out, ".timing.jsonl").exists(), "{name}");
            assert!(with_suffix(&out, ".stderr").is_file() && with_suffix(&out, ".exit.json").is_file(), "{name}");
        }
        for name in files_under(&h.job_dir(&id)) {
            let bytes = fs::read(h.job_dir(&id).join(&name)).unwrap();
            assert!(!bytes.windows(8).any(|text| text == b"murmur3:"), "{name} holds a listing");
        }
        h.settle();
        c.ok("shutdown", json!({"force": true}));
        let sent = c.whole_connection();
        assert!(!json!(sent).to_string().contains("murmur3:"), "{sent:?}");
    }

    /// The user sees how far the check is, under the film's key: six files are read, one after the other.
    #[test]
    fn the_check_says_how_far_it_is() {
        let h = harness(&[], json!({}));
        let mut c = Client::open(&h);
        c.snapshot();
        // One `progress` a second goes out for a job, and the copy has sent some.
        h.on_spawn(&common::RIP_LISTED, || std::thread::sleep(Duration::from_millis(1100)));
        h.insert("tok0", "movie-direct");
        h.deliver();
        let is_of_the_check = |push: &Envelope| {
            push.kind == "progress" && push.payload["step"] == "VerifyFile" && push.payload["title"] == KEY
        };
        let pushes = c.until("a progress of the check", is_of_the_check);
        assert_eq!(pushes.last().unwrap().payload["fraction"], json!(1.0 / 6.0));
    }
}
