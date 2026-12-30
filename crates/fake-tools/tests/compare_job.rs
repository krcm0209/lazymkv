//! Stand-in jobs compared through the relay's words (pull request 7's notes, calls 8 and 9). A job rips on the
//! stand-ins and files; its tuning copy lands; `plan --job` and `decide --job --title` are sent as a `command`, and the
//! stand-in lazymkvctl's spawned arguments (the relay's words) are run through the real `lazymkv-dev` to give the saved
//! outputs, which `compare-job` then compares with the job's own state.json and decide.json.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{
    approve_titles, collision_item, dropping_the_first_kept, file_with_one_subtitle, filed_with_both_subtitles,
    first_kept_subtitle, held, held_after_copy, hold_two_subs, ident_follows_the_next_remux, lose_at_spawn,
    refiling_end, subtitle_item_id, Client,
};
use lazymkv_core::ipc::Reply;
use lazymkv_core::job::{Event, Held, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::plan::{Kind, KindSource, PlannedRole};
use lazymkv_core::record::{TitleRecord, TuningCopy};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{answers_of, ReviewDoc};
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::{patient_limits, Harness};
use lazymkv_engine::SHARE_CHECK_MINUTES;
use lazymkv_platform::{Reach, Spawn};
use lazymkv_tools::Limits;
use serde_json::{json, Value};

const KEY: &str = "t00-00800";

/// Pull request 7's notes, call 9: `--text` is for a title whose subtitle text was read.
const TEXT: &str = "--text";

/// The disc, the stand-in lazymkvctl and `variants` over the disc.
fn harness(variants: &[&str]) -> Harness {
    let mut scenarios = vec!["movie-direct"];
    scenarios.extend_from_slice(variants);
    scenarios.push("command-relay");
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, kept())
}

/// The settings of these tests' jobs: tuning evidence kept, and no wait for the drive.
fn kept() -> Value {
    json!({"keep_tuning_evidence": true, "drive_settle_s": 0, "drive_ready_timeout_s": 1})
}

/// A harness with a Shows folder over `scenarios` and the stand-in lazymkvctl, with `kept`'s settings.
fn shows_harness(scenarios: &[&str]) -> Harness {
    let all = [scenarios, &["command-relay"]].concat();
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, kept())
}

/// A harness whose movie-direct job stopped at `stop`, `Filed` or, as the two-stream job does, `NeedsReview` (its
/// stand-in file cannot be verified, so it is not approved), whose tuning copy is Done and whose engine was restarted,
/// so no step runs, with the job's id. A job that stops anywhere else fails the test (item G of the whole-branch
/// review), so a single-stream job that is held is caught.
fn filed_with_copy(variants: &[&str], stop: &str) -> (Harness, String) {
    settled(harness(variants), stop)
}

/// `filed_with_copy` over a harness the caller has set up.
fn settled(h: Harness, stop: &str) -> (Harness, String) {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    let h = settled_as(h, &id, stop);
    (h, id)
}

/// `settled` for the job `id`, already under way: a second job of the disc (`-2`), or one whose answer was sent.
fn settled_as(h: Harness, id: &str, stop: &str) -> Harness {
    let stops = ["Filed", "NeedsReview", "Failed"];
    h.wait("the job stops", |h| h.job_ids().iter().any(|job| job == id) && stops.contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), stop, "{:?}", h.record(id).message);
    h.wait("the copy's state", |h| h.record(id).tuning_copy == Some(TuningCopy::Done));
    h.restart();
    h
}

/// A client that has read its snapshot.
fn client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// The words of the stand-in lazymkvctl's last spawn.
fn last_words(h: &Harness) -> Vec<String> {
    let spawns: Vec<Spawn> =
        h.spawns().into_iter().filter(|spawn| spawn.program.file_stem().is_some_and(|stem| stem == "lazymkvctl")).collect();
    spawns.last().expect("a lazymkvctl spawn").args.clone()
}

/// Sends `words` as a `command`, runs the words the relay gave the stand-in through the real `lazymkv-dev`, requires
/// exit 0 and writes its output to a scratch file, which it returns with those words.
fn saved(h: &Harness, id: &str, words: &[&str], file: &str) -> (PathBuf, Vec<String>) {
    let mut c = client(h);
    let (_, reply) = c.command(words);
    assert_eq!(reply, Reply::Ok { id: Some(1), result: json!({"exit_code": 0}) });
    let spawned = last_words(h);
    let ctx = Ctx::for_test(&h.job_dir(id));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&ctx, &spawned, &mut out, &mut err);
    assert_eq!((code, String::from_utf8(err).unwrap()), (0, String::new()), "{spawned:?}");
    h.puts(file);
    let path = h.data().join(file);
    fs::write(&path, out).unwrap();
    (path, spawned)
}

/// A relayed `decide --job --title`'s saved output: the title's key, the scratch file and the relay's words.
struct Decided {
    key: String,
    file: PathBuf,
    words: Vec<String>,
}

/// Runs `compare-job` over the job folder with the saved plan and one `--decide` for each of `decided` whose key is in
/// `keys`, in the order of `decided`.
fn compared(h: &Harness, id: &str, plan: &Path, decided: &[Decided], keys: &[&str]) -> (i32, String, String) {
    let ctx = Ctx::for_test(&h.job_dir(id));
    let (job, plan) = (h.job_dir(id).display().to_string(), plan.display().to_string());
    let mut argv: Vec<String> = ["compare-job", &job, "--plan", &plan].map(String::from).to_vec();
    for one in decided.iter().filter(|one| keys.contains(&one.key.as_str())) {
        argv.extend(["--decide".to_string(), format!("{}={}", one.key, one.file.display())]);
    }
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&ctx, &argv, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// One job's saved outputs through the relay's words: the plan's file, and a relayed decide for each of `keys`.
fn outputs(h: &Harness, id: &str, keys: &[&str]) -> (PathBuf, Vec<Decided>) {
    let (plan, _) = saved(h, id, &["plan", "--job", id], "saved-plan.json");
    (plan, decides(h, id, keys))
}

/// A relayed decide for each of `keys`.
fn decides(h: &Harness, id: &str, keys: &[&str]) -> Vec<Decided> {
    let decide = |key: &&str| {
        let (file, words) = saved(h, id, &["decide", "--job", id, "--title", key], &format!("saved-decide-{key}.json"));
        Decided { key: key.to_string(), file, words }
    };
    keys.iter().map(decide).collect()
}

/// `outputs` of a TV job: every relayed `plan --job` and `decide --job --title` was handed the job's sessions.json
/// (T42-R20).
fn tv_outputs(h: &Harness, id: &str, keys: &[&str]) -> (PathBuf, Vec<Decided>) {
    let (plan, plan_words) = saved(h, id, &["plan", "--job", id], "saved-plan.json");
    let decided = decides(h, id, keys);
    for words in [&plan_words].into_iter().chain(decided.iter().map(|one| &one.words)) {
        assert!(common::hands_on_the_sessions(h, id, words), "{words:?}");
    }
    (plan, decided)
}

/// The words of `decided`'s only relayed decide.
fn only_words(decided: &[Decided]) -> &[String] {
    assert_eq!(decided.len(), 1);
    &decided[0].words
}

/// `compare-job`'s answer when nothing differs.
fn no_difference() -> (i32, String, String) {
    (0, "compare-job: no difference\n".to_string(), String::new())
}

/// One English subtitle stream: step 10 does not run, so the relayed decide gets no `--text` and its output agrees with
/// the engine's own decide.json (pull request 7's notes, call 9).
#[test]
fn a_single_stream_job_compares_equal_through_the_relays_words() {
    let (h, id) = filed_with_copy(&[], "Filed");
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());
    let words = only_words(&decided);
    assert!(!words.iter().any(|word| word == TEXT), "{words:?}");
}

/// Two English subtitle streams: step 10 runs, so the relayed decide gets `--text <tuning root>/dataset` and its output
/// agrees with the engine's own decide.json (pull request 7's notes, call 9).
#[test]
fn a_two_stream_job_compares_equal_through_the_relays_words() {
    let (h, id) = filed_with_copy(&["movie-direct-two-subs"], "NeedsReview");
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let words = only_words(&decided);
    let at = words.iter().position(|word| word == TEXT).unwrap_or_else(|| panic!("no --text in {words:?}"));
    assert_eq!(words[at + 1], h.tuning().join("dataset").display().to_string());
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());
}

/// A saved plan whose title confidence was changed is a difference: exit 1 and one line about that value.
#[test]
fn a_changed_saved_value_is_a_difference() {
    let (h, id) = filed_with_copy(&[], "Filed");
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let mut value: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    value["plan"]["title_confidence"] = json!(0.0);
    fs::write(&plan, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    let (code, out, err) = compared(&h, &id, &plan, &decided, &[KEY]);
    assert_eq!((code, err.as_str()), (1, ""));
    // The whole output: the one line about that value, then the verdict (item F of the whole-branch review).
    assert_eq!(out, "plan: /title_confidence: 0.85 != 0.0\ncompare-job: 1 difference(s)\n");
}

/// A job planned with a lookup pending (the scenario of engine_file_phase.rs's
/// `a_lookup_pending_job_decides_with_the_refreshed_plan`): its plan was refreshed before the decision, so only the
/// plan's identity is compared, and the relayed outputs agree with it (pull request 7's notes, call 4; the final review
/// of pull request 7, CR-4).
#[test]
fn a_lookup_pending_job_compares_its_identity_only_through_the_relays_words() {
    let h = harness(&["movie-direct-lookup-late"]);
    h.scan_waits_for_lookups(false);
    let (h, id) = settled(h, "Filed");
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let pending = "the job was planned with a lookup pending: only the plan's identity is compared (design part 12.7)";
    assert_eq!(
        compared(&h, &id, &plan, &decided, &[KEY]),
        (0, format!("{pending}\ncompare-job: no difference\n"), String::new())
    );
}

/// The relayed `plan` run again by the real `lazymkv-dev` on the job folder with `words` (the relay's words) minus
/// `--planned` and its value, parsed.
fn replayed_without_planned(h: &Harness, id: &str, words: &[String]) -> Value {
    let at = words.iter().position(|word| word == "--planned").expect("the relay's words hold --planned");
    let mut bare = words.to_vec();
    bare.drain(at..=at + 1);
    let ctx = Ctx::for_test(&h.job_dir(id));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&ctx, &bare, &mut out, &mut err);
    assert_eq!((code, String::from_utf8(err).unwrap()), (0, String::new()), "{bare:?}");
    serde_json::from_slice(&out).unwrap()
}

/// What a plan's JSON says of the kind's TMDb match: the kind's source, the mark and the fit.
fn match_of(plan: &Value) -> (Value, bool, bool) {
    let set = |key: &str| plan["evidence"][key].as_bool().unwrap_or(false);
    (plan["kind_source"].clone(), set("kind_lookup_pending"), set("kind_match_fit"))
}

/// T44-R15, T44-E2 (Z4-33): the kind of `movie-direct`'s one-title disc comes from structure and the one fitting TMDb
/// match. Planned with nothing pending the match is read: `tmdb_match`, the fit recorded, no mark, and the replay
/// (which holds `--planned`) agrees. Planned while the TMDb record's first answer timed out the match could not be
/// read: the job's plan has the earlier source and the mark; the late answer then arrives with a clean word, so the
/// replay's own flags say nothing is pending. The relayed plan, told by `--planned`, follows the plan (same source, the
/// mark, no fit) and `compare-job` finds no difference (it compares only the identity of such a job, so the kind is
/// asserted on the plan's JSON); the same replay without `--planned` reads the match, so only `--planned` makes the
/// replay follow the plan.
#[test]
fn a_replay_follows_the_plans_record_of_a_kind_lookup_that_was_pending() {
    let planned_words = |h: &Harness, id: &str, words: &[String]| {
        let state = h.job_dir(id).join("state.json").display().to_string();
        let at = words.iter().position(|word| word == "--planned");
        assert_eq!(at.map(|at| &words[at + 1]), Some(&state), "{words:?}");
    };
    let (h, id) = filed_with_copy(&[], "Filed");
    let record = h.record(&id).plan.expect("a plan");
    assert_eq!(
        (record.kind_source, record.evidence.kind_lookup_pending, record.evidence.kind_match_fit),
        (KindSource::TmdbMatch, false, true)
    );
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let (saved_plan, words) = saved(&h, &id, &["plan", "--job", &id], "again-plan.json");
    let value: Value = serde_json::from_slice(&fs::read(&saved_plan).unwrap()).unwrap();
    assert_eq!(match_of(&value["plan"]), (json!("tmdb_match"), false, true));
    planned_words(&h, &id, &words);
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());

    let h = harness(&["movie-direct-record-late"]);
    h.scan_waits_for_lookups(false);
    let (h, id) = settled(h, "Filed");
    let record = h.record(&id).plan.expect("a plan");
    assert_eq!(
        (record.kind_source, record.evidence.kind_lookup_pending, record.evidence.kind_match_fit),
        (KindSource::Default, true, false),
        "the job was planned while the record was late"
    );
    let status = fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap();
    assert!(!status.contains("timeout") && status.contains("tmdb"), "the late answer arrived cleanly: {status}");
    assert!(h.job_dir(&id).join("tmdb-record.json").is_file() || h.job_dir(&id).join("tmdb.json").is_file());
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let value: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    assert_eq!(match_of(&value["plan"]), (json!("default"), true, false), "the replay follows the plan's record");
    let words = only_words(&decided).to_vec();
    planned_words(&h, &id, &words);
    let pending = "the job was planned with a lookup pending: only the plan's identity is compared (design part 12.7)";
    assert_eq!(
        compared(&h, &id, &plan, &decided, &[KEY]),
        (0, format!("{pending}\ncompare-job: no difference\n"), String::new())
    );
    let (_, plan_words) = saved(&h, &id, &["plan", "--job", &id], "again-plan-2.json");
    let bare = replayed_without_planned(&h, &id, &plan_words);
    assert_eq!(match_of(&bare["plan"]), (json!("tmdb_match"), false, true), "without --planned the replay reads the match");
}

/// A job held with two English subtitle streams, reviewed with an answer for one track (no collision answer: a replay
/// does not look at the library) and filed: its tuning copy lands and the engine restarts, so no step runs.
fn reviewed_with_a_track_answer() -> (Harness, String) {
    let h = harness(&["movie-direct-two-subs"]);
    let (id, target) = hold_two_subs(&h);
    let mut c = client(&h);
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
    let item = subtitle_item_id(&doc, first_kept_subtitle(&h, &id));
    let answers = answers_of(&doc, &[(item, "drop".to_string())]).unwrap();
    assert_eq!(answers.overrides.subtitles.len(), 1);
    fs::remove_file(&target).unwrap();
    file_with_one_subtitle(&h, &id);
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    h.wait("the copy's state", |h| h.record(&id).tuning_copy == Some(TuningCopy::Done));
    drop(c);
    h.restart();
    (h, id)
}

/// A job filed after a review with a track answer: the relayed `decide --job` is run with the job's review.json as its
/// `--overrides`, so its output agrees with the decide.json the engine's own Decide wrote with that answer.
#[test]
fn a_reviewed_jobs_relayed_decide_equals_its_decide_json() {
    let (h, id) = reviewed_with_a_track_answer();
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let words = only_words(&decided);
    let at = words.iter().position(|word| word == "--overrides").unwrap_or_else(|| panic!("no --overrides in {words:?}"));
    assert_eq!(words[at + 1], h.job_dir(&id).join("review.json").display().to_string());
    assert!(fs::read_to_string(h.job_dir(&id).join("review.json")).unwrap().contains("\"drop\""));
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());
}

/// A job filed with both subtitle streams and then filed again with a track answer (`refinalise`), built from the
/// engine's document: the relayed `decide --job` is run with the job's review.json as its `--overrides`, so its output
/// agrees with the decide.json the re-filing's Decide wrote with that answer.
#[test]
fn a_refiled_jobs_relayed_decide_equals_its_decide_json() {
    let h = harness(&["movie-direct-two-subs"]);
    let id = filed_with_both_subtitles(&h);
    h.wait("the copy's state", |h| h.record(&id).tuning_copy == Some(TuningCopy::Done));
    let mut c = client(&h);
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
    let overrides = dropping_the_first_kept(&h, &id, &doc);
    file_with_one_subtitle(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(h.record(&id).titles[0].decision.as_ref().unwrap().subtitles.kept.len(), 1);
    drop(c);
    h.restart();
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let words = only_words(&decided);
    let at = words.iter().position(|word| word == "--overrides");
    let at = at.unwrap_or_else(|| panic!("no --overrides in {words:?}"));
    assert_eq!(words[at + 1], h.job_dir(&id).join("review.json").display().to_string());
    let review = fs::read_to_string(h.job_dir(&id).join("review.json")).unwrap();
    assert!(review.contains("\"refinalise\"") && review.contains("\"drop\""), "{review}");
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());
}

/// The second key of `movie-direct-rivals`: the rival of KEY.
const RIVAL: &str = "t01-00801";

/// The film with `variants` over the disc, held, approved with `overrides` (an identity answer's film record answered
/// first when `record` is given) and filed: its tuning copy lands and the engine restarts, so no step runs.
fn answered(variants: &[&str], overrides: Value, record: Option<i64>) -> (Harness, String) {
    let h = harness(variants);
    let id = held(&h, "movie-direct");
    if let Some(film) = record {
        answer_film(&h, film);
    }
    let mut c = client(&h);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    h.wait("the copy's state", |h| h.record(&id).tuning_copy == Some(TuningCopy::Done));
    drop(c);
    h.restart();
    (h, id)
}

/// Records the film record `film` from `movie-direct`'s TMDb answer.
fn answer_film(h: &Harness, film: i64) {
    let url = lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id: film });
    h.http().answer(&url, 200, &fs::read(h.tools().join("tmdb-movie-answer.json")).unwrap());
}

/// Whether the relay handed the job's state.json on as `--again` (T34-R6).
fn hands_the_plan_on(h: &Harness, id: &str, words: &[String]) -> bool {
    let at = words.iter().position(|word| word == "--again");
    at.is_some_and(|at| words[at + 1] == h.job_dir(id).join("state.json").display().to_string())
}

/// T34-R6: two rivals answered as the film and a cut and filed as two editions. The relay hands the earlier plan on,
/// so the relayed plan is made again as the engine's Decide made it, and each title's relayed decide agrees with its
/// decide.json.
#[test]
fn a_job_filed_as_two_editions_compares_with_no_difference() {
    let answers = json!({"titles": [{"title": 0, "role": "feature"},
                                    {"title": 1, "role": "cut", "edition": "Extended Cut"}]});
    let (h, id) = answered(&["movie-direct-rivals"], answers, None);
    let (plan, decided) = outputs(&h, &id, &[KEY, RIVAL]);
    assert!(decided.iter().all(|one| hands_the_plan_on(&h, &id, &one.words)));
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY, RIVAL]), no_difference());
}

/// T34-R5: a rival answered as not wanted has no decide.json, so only the wanted title is compared; the relayed decide
/// of the other title prints its skipped entry.
#[test]
fn a_job_with_a_title_not_wanted_compares_with_no_difference() {
    let answers = json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "ignored"}]});
    let (h, id) = answered(&["movie-direct-rivals"], answers, None);
    assert!(!h.job_dir(&id).join(RIVAL).join("decide.json").exists());
    let (plan, decided) = outputs(&h, &id, &[KEY, RIVAL]);
    let rival: Value = serde_json::from_slice(&fs::read(&decided[1].file).unwrap()).unwrap();
    let skipped = "title 1 (t01-00801) is not wanted, so nothing is filed for it";
    assert_eq!(rival["decision"], json!({"skipped": skipped}), "{rival}");
    let lines = format!("not compared: title {RIVAL} has no decide.json\ncompare-job: no difference\n");
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), (0, lines, String::new()));
}

/// T34-R11: a film TMDb gave no identity for is given one at the gate and filed. The relay hands the earlier plan on
/// with the saved record and answers, so the relayed outputs agree with the job's own.
#[test]
fn a_job_given_an_identity_compares_with_no_difference() {
    let answers = json!({"identity": {"kind": "movie", "id": 900001}});
    let (h, id) = answered(&["movie-direct-no-identity"], answers, Some(900001));
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    assert!(hands_the_plan_on(&h, &id, only_words(&decided)));
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());
}

// The shapes the acceptance meets first (phase 3 pull request 7's plan, Task 1): each job is filed with its tuning copy
// landed and the engine restarted before its outputs are saved and compared.

/// Waits until `id` is Filed or Failed, after an answer was sent; the test fails, with the job's message, unless it is
/// Filed.
fn wait_filed(h: &Harness, id: &str) {
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

/// Item 1 on stand-ins: the disc with two English subtitle streams is filed with both and no answer; `rip_again` is set
/// on that job and the disc goes in again. That approval is remembered since the questions on what to keep (KP3-R9),
/// and would settle the second job's subtitles, so its remembered file is deleted first. The second job meets the first
/// job's file and is held for its subtitles and that collision. It is answered as the owner answers, one subtitle
/// stream `commentary` (an answer with a label) and the collision `replace`, built with `answers_of` from the engine's
/// document and sent as `lazymkvctl review --answer` sends them, and it files. Gives the harness, settled, and the
/// second job's ID.
fn ripped_again_and_replaced() -> (Harness, String) {
    let h = harness(&["movie-direct-two-subs"]);
    let first = filed_with_both_subtitles(&h);
    h.wait("the first copy's state", |h| h.record(&first).tuning_copy == Some(TuningCopy::Done));
    let mut c = client(&h);
    assert_eq!(c.ok("rip_again", json!({"job": first})), Value::Null);
    fs::remove_file(h.data().join("remembered").join(format!("{}.json", h.fingerprint("movie-direct")))).unwrap();
    h.remove("tok0");
    h.insert("tok0", "movie-direct");
    let second = format!("{}-2", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("the second job is held", |h| h.job_ids().contains(&second) && h.state_of(&second) == "NeedsReview");
    let reviews = h.record(&second).titles[0].decision.clone().unwrap().reviews;
    let both = [ReviewReason::SubtitleAmbiguous, ReviewReason::PathCollision];
    assert!(both.iter().all(|reason| reviews.contains(reason)), "{reviews:?}");
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": second}))).unwrap();
    let subtitle = subtitle_item_id(&doc, first_kept_subtitle(&h, &second));
    let words = [(subtitle, "commentary".to_string()), (collision_item(&doc).id, "replace".to_string())];
    let answers = answers_of(&doc, &words).unwrap_or_else(|message| panic!("{message}"));
    let counts = (answers.overrides.subtitles.len(), answers.overrides.collision.len(), answers.labels.len());
    assert_eq!(counts, (1, 1, 1), "{answers:?}");
    file_with_one_subtitle(&h, &second);
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    let labels = serde_json::to_value(&answers.labels).unwrap();
    c.ok("review_action", json!({"job": second, "action": "approve", "overrides": overrides, "labels": labels}));
    wait_filed(&h, &second);
    drop(c);
    (settled_as(h, &second, "Filed"), second)
}

/// Item 1: a second job of the same disc meets the first job's file, is given a subtitle answer and `replace`,
/// and files. Asserts `compared(...) == no_difference()` and that the first job's file is in the replaced folder.
#[test]
fn a_job_ripped_again_that_replaced_the_earlier_file_compares_with_no_difference() {
    let (h, id) = ripped_again_and_replaced();
    let target = h.library().join(common::FINAL);
    let name = target.file_name().unwrap();
    let replaced = h.staging().join(&id).join("replaced");
    let moved: Vec<_> = fs::read_dir(&replaced).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(moved, [name], "{}", replaced.display());
    assert!(target.is_file());
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let line = format!("was moved to {} before filing (replace)", replaced.join(name).display());
    assert!(log.lines().any(|one| one.starts_with(KEY) && one.ends_with(&line)), "{log}");
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());
}

/// Item 1's second half: that job filed again after one track answer (`refinalise`), compared after the re-filing.
#[test]
fn that_job_filed_again_after_a_track_change_compares_with_no_difference() {
    let (h, id) = ripped_again_and_replaced();
    let mut c = client(&h);
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
    let dropped = first_kept_subtitle(&h, &id);
    // T37-R8's change: one answer that writes no label.
    let overrides = dropping_the_first_kept(&h, &id, &doc);
    let labels = h.job_dir(&id).join("review-labels.json");
    let labels_before = fs::read(&labels).ok();
    ident_follows_the_next_remux(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    assert!(decision.subtitles.dropped.iter().any(|(stream, _)| *stream == dropped), "{decision:?}");
    assert_eq!(fs::read(&labels).ok(), labels_before);
    drop(c);
    let h = settled_as(h, &id, "Filed");
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let words = only_words(&decided);
    let at = words.iter().position(|word| word == "--overrides");
    let at = at.unwrap_or_else(|| panic!("no --overrides in {words:?}"));
    assert_eq!(words[at + 1], h.job_dir(&id).join("review.json").display().to_string());
    let review = fs::read_to_string(h.job_dir(&id).join("review.json")).unwrap();
    assert!(review.contains("\"refinalise\"") && review.contains("\"drop\""), "{review}");
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());
}

/// Item 4: the staging share is lost in the rip and comes back; `<KEY>/attempt-1/rip.txt` is a file; compared.
#[test]
fn a_job_whose_title_was_ripped_again_after_the_share_came_back_compares_with_no_difference() {
    let h = harness(&["movie-direct-rip-stall"]);
    // engine_failures.rs's limits with a short stall, so the rip whose share is lost is ended at once.
    h.set_limits(Limits { stall: Duration::from_millis(100), ..patient_limits() });
    h.restart();
    let staging = h.staging().to_str().unwrap().to_string();
    let loss = lose_at_spawn(&h, &["mkv", "disc:0", KEY]);
    h.insert("tok0", "movie-direct");
    h.deliver();
    loss.lose(&h, &staging);
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("AwaitingShare", |h| h.job_ids().contains(&id) && h.state_of(&id) == "AwaitingShare");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    let h = settled_as(h, &id, "Filed");
    assert!(h.transitions(&id).iter().any(|line| line.event == Some(Event::ShareBack)));
    assert!(h.job_dir(&id).join(KEY).join("attempt-1").join("rip.txt").is_file(), "the first rip was not moved aside");
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), no_difference());
}

/// The second title the copy plan offers; the answers name the film only, so it is not wanted.
const CUT_KEY: &str = "t01-00801";

/// movie-direct planned in copy mode and copied (engine_copy.rs's stack, then `variant` when given), with the
/// stand-in lazymkvctl, keeping tuning evidence; `direct_candidates_max` 0, so no film is ripped directly (T34-R4).
fn copy_harness(variant: Option<&str>) -> Harness {
    let mut scenarios = vec!["movie-direct", "movie-direct-copy-plan", "movie-direct-copy"];
    scenarios.extend(variant);
    scenarios.push("command-relay");
    let settings = json!({"keep_tuning_evidence": true, "drive_settle_s": 0, "drive_ready_timeout_s": 1,
                          "direct_candidates_max": 0});
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings)
}

/// What `compare-job` prints of the title the answers did not name, which has no decide.json.
fn cut_not_compared() -> String {
    format!("not compared: title {CUT_KEY} has no decide.json")
}

/// Item 5: `direct_candidates_max` 0, copy, the hold after the copy, `approve_titles`, extraction, filed. Asserts
/// the record's `copy_index` is set, the saved plan's `/plan/mode` is "copy", and no difference.
#[test]
fn a_copy_mode_job_compares_with_no_difference() {
    let h = copy_harness(None);
    let id = held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    drop(c);
    let h = settled_as(h, &id, "Filed");
    let record = h.record(&id);
    assert!(common::title(&record, KEY).copy_index.is_some(), "{:?}", common::title(&record, KEY));
    assert!(!h.job_dir(&id).join(CUT_KEY).join("decide.json").exists());
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let saved: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    assert_eq!(saved.pointer("/plan/mode"), Some(&json!("copy")));
    let lines = format!("{}\ncompare-job: no difference\n", cut_not_compared());
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), (0, lines, String::new()));
}

/// Review Focus 4: as `a_copy_mode_job_compares_with_no_difference`, on `movie-direct-copy-reordered`, whose copy scan
/// lists the film under another number than the disc's scan. Also asserts the filed title's `copy_index` differs from
/// its `scan_title`.
#[test]
fn a_copy_mode_job_whose_title_has_another_number_in_the_copy_compares_with_no_difference() {
    let h = copy_harness(Some("movie-direct-copy-reordered"));
    let id = held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    drop(c);
    let h = settled_as(h, &id, "Filed");
    let record = h.record(&id);
    let film = common::title(&record, KEY);
    assert!(film.filed.is_some(), "{film:?}");
    assert!(film.copy_index.is_some_and(|index| index != film.scan_title), "{film:?}");
    assert!(!h.job_dir(&id).join(CUT_KEY).join("decide.json").exists());
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let saved: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    assert_eq!(saved.pointer("/plan/mode"), Some(&json!("copy")));
    let lines = format!("{}\ncompare-job: no difference\n", cut_not_compared());
    assert_eq!(compared(&h, &id, &plan, &decided, &[KEY]), (0, lines, String::new()));
}

/// The three episode titles of `tv-mapped-season`'s scan, which both discs of the season share.
const EPISODE_KEYS: [&str; 3] = ["t00-00801", "t01-00802", "t02-00803"];

/// T42-R10, T42-R20 (phase 4 design part 7.3, Z4-18): the season's first disc files, then its second disc
/// (`tv-mapped-season-d2`'s tok1, answered through `answer_disc`) files with the first disc's session read at its
/// plan. Its relayed `plan --job` and `decide --job --title` are handed the job's sessions.json, and `compare-job`
/// over its three episode titles finds no difference.
#[test]
fn compare_job_agrees_on_a_tv_job_that_read_a_session() {
    let h = shows_harness(&["movie-direct", "tv-mapped-season", "tv-mapped-season-d2"]);
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d2.json")).unwrap();
    h.answer_disc("standin-second", &body);
    h.insert("tok0", "movie-direct");
    let first = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    wait_filed(&h, &first);
    h.insert("tok1", "standin-second");
    let id = format!("{}-1", h.fingerprint("standin-second").to_ascii_lowercase());
    let h = settled_as(h, &id, "Filed");
    let copy: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("sessions.json")).unwrap()).unwrap();
    let read = copy["sessions"].as_array().cloned().unwrap_or_default();
    assert_eq!(read.len(), 1, "the job read the first disc's session: {copy}");
    assert_eq!(read[0]["discs"], json!([h.fingerprint("movie-direct")]));
    let (plan, decided) = tv_outputs(&h, &id, &EPISODE_KEYS);
    let keys: Vec<String> = h.record(&id).titles.iter().map(|title| title.key.clone()).collect();
    assert_eq!(keys, EPISODE_KEYS, "every title of the job has a decide.json to compare");
    assert_eq!(compared(&h, &id, &plan, &decided, &EPISODE_KEYS), no_difference());
}

/// T37-R9: scenario `movie-direct-copy-hash`, approved at the gate and filed. Asserts exit 1 and that every
/// difference line starts with `decide <key>: /decision/decision/reviews` or
/// `decide <key>: /decision/decision/disposition`.
#[test]
fn a_copy_with_hash_errors_differs_only_in_its_decision_reviews_and_disposition() {
    let h = copy_harness(Some("movie-direct-copy-hash"));
    let id = held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    approve_titles(&mut c, &id, 0);
    let gate = State::NeedsReview { held: Held::DispositionGate };
    let ended = |h: &Harness| h.record(&id).state == gate || ["Filed", "Failed"].contains(&h.state_of(&id).as_str());
    h.wait("held at the gate", ended);
    h.settle();
    assert_eq!(h.record(&id).state, gate, "{:?}", h.record(&id).message);
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    wait_filed(&h, &id);
    drop(c);
    let h = settled_as(h, &id, "Filed");
    assert!(common::title(&h.record(&id), KEY).rip_reviews.contains(&ReviewReason::CopyHashErrors));
    let (plan, decided) = outputs(&h, &id, &[KEY]);
    let (code, out, err) = compared(&h, &id, &plan, &decided, &[KEY]);
    assert_eq!((code, err.as_str()), (1, ""), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    let (verdict, rest) = lines.split_last().unwrap();
    let not_compared = cut_not_compared();
    let differences: Vec<&str> = rest.iter().copied().filter(|line| *line != not_compared).collect();
    assert_eq!(rest.len(), differences.len() + 1, "{out}");
    assert_eq!(*verdict, format!("compare-job: {} difference(s)", differences.len()), "{out}");
    let pointers = ["reviews", "disposition"].map(|name| format!("decide {KEY}: /decision/decision/{name}"));
    assert!(differences.iter().all(|line| pointers.iter().any(|at| line.starts_with(at.as_str()))), "{out}");
    assert!(pointers.iter().all(|at| differences.iter().any(|line| line.starts_with(at.as_str()))), "{out}");
}

/// Where parts B and C of phase 4 pull request 4 meet: the TV disc copied whole (`common::tv_harness`'s stack, with
/// the stand-in lazymkvctl), answered at its copy hold with the show, season 1 and the sheet's three suggestions as
/// engine_copy.rs's first whole job answers it, and filed as three episodes. The relayed `plan --job` and `decide
/// --job --title` of the three episode titles agree with the job's own: `compare-job` finds no difference.
#[test]
fn a_tv_disc_copied_whole_and_filed_as_three_episodes_compares_with_no_difference() {
    let scenarios = ["movie-direct", "tv-copy-plan", "tv-copy", "command-relay"];
    let settings = json!({"keep_tuning_evidence": true, "drive_settle_s": 0, "drive_ready_timeout_s": 1,
                          "direct_candidates_max": 0});
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    let id = common::tv_held(&h);
    let episode = |title: u32, number: u32| {
        json!({"title": title, "role": "episodes", "season": 1, "episodes": [number]})
    };
    let overrides = json!({"identity": common::SKETCHES, "season": 1,
                           "titles": [episode(1, 1), episode(2, 2), episode(0, 3)]});
    let mut c = client(&h);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    wait_filed(&h, &id);
    drop(c);
    let h = settled_as(h, &id, "Filed");
    assert_eq!(common::files_under(&h.shows()), common::three_episodes());
    let keys = common::EPISODE_KEYS;
    let (plan, decided) = outputs(&h, &id, &keys);
    let saved: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    assert_eq!((saved.pointer("/plan/kind"), saved.pointer("/plan/mode")), (Some(&json!("tv")), Some(&json!("copy"))));
    let (code, out, err) = compared(&h, &id, &plan, &decided, &keys);
    let not_compared: Vec<String> =
        common::CLIP_KEYS.iter().map(|key| format!("not compared: title {key} has no decide.json")).collect();
    let lines: Vec<&str> = out.lines().filter(|line| !not_compared.iter().any(|clip| clip == line)).collect();
    assert_eq!((code, err.as_str(), lines), (0, "", vec!["compare-job: no difference"]), "{out}");
}

// The shapes phase 4's acceptance meets first (phase 4 pull request 5's plan, Task 1): TV jobs answered on their
// sheets, a TV job filed again with an episode number changed, and discs planned one way and answered another. Each
// job is filed with its tuning copy landed and the engine restarted before its outputs are saved and compared.

/// Settles the filed job `id` (`settled_as`) and compares it over every title that has a decide.json, through
/// `tv_outputs` for a TV job and `outputs` for a film. Asserts that the job has such a title, that every ripped title
/// its saved plan wants has one, and that `compare-job` finds no difference, naming each other title as not compared.
/// Gives the harness and the saved plan as JSON.
fn settled_with_no_difference(h: Harness, id: &str, tv: bool) -> (Harness, Value) {
    let h = settled_as(h, id, "Filed");
    let record = h.record(id);
    let has_decide = |key: &str| h.job_dir(id).join(key).join("decide.json").is_file();
    let keys: Vec<&str> = record.titles.iter().map(|title| title.key.as_str()).filter(|key| has_decide(key)).collect();
    assert!(!keys.is_empty(), "a title with a decide.json: {:?}", record.titles);
    let ripped = |key: &str| record.titles.iter().any(|title| title.key == key);
    let planned = &record.plan.as_ref().expect("a plan").titles;
    let wanted = planned.iter().filter(|title| title.role != PlannedRole::NotWanted).map(|title| title.key.as_str());
    let lost: Vec<&str> = wanted.filter(|key| ripped(key) && !has_decide(key)).collect();
    assert_eq!(lost, Vec::<&str>::new(), "a wanted title with no decide.json");
    let (plan, decided) = if tv { tv_outputs(&h, id, &keys) } else { outputs(&h, id, &keys) };
    let left_out = record.titles.iter().filter(|title| !has_decide(&title.key));
    let not_compared = |title: &TitleRecord| format!("not compared: title {} has no decide.json\n", title.key);
    let mut lines: String = left_out.map(not_compared).collect();
    lines.push_str("compare-job: no difference\n");
    assert_eq!(compared(&h, id, &plan, &decided, &keys), (0, lines, String::new()));
    let saved: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    (h, saved)
}

/// The scan title of the unknown season's 27-minute extra, which these answers leave not wanted.
const EXTRA: u32 = 4;

/// The answers of the unknown TV disc `id` as its sheet, asked for `common::SHOW` and season 1, suggests them: the
/// show, season 1 and each line's episodes, with the extra (`EXTRA`) not wanted. Gives the answers and the sheet's
/// numbers by scan title.
fn as_suggested(c: &mut Client, id: &str) -> (Value, Vec<(u32, Vec<u32>)>) {
    let asked = json!({"job": id, "identity": common::SHOW, "season": 1});
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", asked)).expect("a review document");
    let numbers = common::numbers_on(&doc);
    let answer = |(title, numbers): &(u32, Vec<u32>)| match *title {
        EXTRA => common::not_wanted(EXTRA),
        title => common::episodes(title, 1, numbers),
    };
    let titles: Vec<Value> = numbers.iter().map(answer).collect();
    (json!({"identity": common::SHOW, "season": 1, "titles": titles}), numbers)
}

/// Answers the held unknown TV disc `id` as its sheet suggests (`as_suggested`) and waits until it is filed: the
/// sheet's numbers by scan title.
fn filed_as_suggested(h: &Harness, c: &mut Client, id: &str) -> Vec<(u32, Vec<u32>)> {
    let (answers, numbers) = as_suggested(c, id);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answers}));
    wait_filed(h, id);
    numbers
}

/// The unknown season's first disc (`tv-unknown-season`, `movie-direct`'s name) held for `tv_unmapped`, with `SHOW`
/// and the film its search lists answered: the job's ID.
fn unknown_tv_held(h: &Harness) -> String {
    common::answer_show(h);
    common::answer_film_result(h);
    let id = held(h, "movie-direct");
    assert_eq!(h.record(&id).plan.expect("a plan").reviews, [ReviewReason::TvUnmapped]);
    id
}

/// What the sheet of the season's first disc suggests, by scan title: 1, 2-3, 4, and 5 for the extra.
fn first_suggestions() -> Vec<(u32, Vec<u32>)> {
    vec![(0, vec![1]), (1, vec![2, 3]), (2, vec![4]), (EXTRA, vec![5])]
}

/// The (episode, title) entries of `fingerprint` in `SHOW`'s stored season 1.
fn season_one_entries(h: &Harness, fingerprint: &str) -> Vec<(u32, u32)> {
    common::entries_of(&common::stored_session(h, common::SHOW.id, 1), fingerprint)
}

/// Item 3, first disc: an unknown TV disc held, answered with its show, season 1 and its suggested episodes,
/// filed. Asserts the saved plan's `/plan/kind` is "tv" and `compared(...) == no_difference()`.
#[test]
fn an_unknown_tv_job_answered_on_its_sheet_compares_with_no_difference() {
    let h = shows_harness(&["movie-direct", "tv-mapped-season", "tv-unknown-season"]);
    let id = unknown_tv_held(&h);
    let mut c = client(&h);
    assert_eq!(filed_as_suggested(&h, &mut c, &id), first_suggestions());
    drop(c);
    assert_eq!(season_one_entries(&h, &h.fingerprint("movie-direct")), [(1, 0), (2, 1), (3, 1), (4, 2)]);
    let (_, saved) = settled_with_no_difference(h, &id, true);
    assert_eq!(saved.pointer("/plan/kind"), Some(&json!("tv")));
}

/// Item 3, second disc: both discs of `two_discs` are ripped before either is answered; the first is answered and
/// filed, then the second with the numbers its sheet then suggests. The second job's own `sessions.json` was
/// written at its plan, before the first answer, and is not rewritten. Asserts that the filed episodes of the
/// second job follow the first job's, that the relays hand over that file as it is, and no difference.
#[test]
fn the_next_disc_of_a_season_ripped_before_the_first_was_answered_compares_with_no_difference() {
    let h = common::two_discs(&["command-relay"], kept());
    common::answer_film_result(&h);
    h.insert("tok0", "movie-direct");
    h.insert("tok1", common::SECOND);
    let (one, two) = (h.fingerprint("movie-direct"), h.fingerprint(common::SECOND));
    let (first, second) = (format!("{}-1", one.to_ascii_lowercase()), format!("{}-1", two.to_ascii_lowercase()));
    let is_held = |h: &Harness, id: &String| h.job_ids().contains(id) && h.state_of(id) == "NeedsReview";
    h.wait("both jobs are held", |h| is_held(h, &first) && is_held(h, &second));
    let copy = h.job_dir(&second).join("sessions.json");
    let at_plan = fs::read(&copy).unwrap();
    let mut c = client(&h);
    assert_eq!(filed_as_suggested(&h, &mut c, &first), first_suggestions());
    let next = [(0, vec![5]), (1, vec![6, 7]), (2, vec![8]), (EXTRA, vec![9])];
    assert_eq!(filed_as_suggested(&h, &mut c, &second), next);
    drop(c);
    assert_eq!(season_one_entries(&h, &one), [(1, 0), (2, 1), (3, 1), (4, 2)]);
    assert_eq!(season_one_entries(&h, &two), [(5, 0), (6, 1), (7, 1), (8, 2)]);
    let h = settled_as(h, &first, "Filed");
    // The harness is kept to the end: dropping it removes the job folders.
    let (_kept, _) = settled_with_no_difference(h, &second, true);
    assert_eq!(fs::read(&copy).unwrap(), at_plan, "the second job's sessions.json is as its plan wrote it");
    let read: Value = serde_json::from_slice(&at_plan).unwrap();
    let sessions: Vec<SeasonSession> = serde_json::from_value(read["sessions"].clone()).unwrap();
    let entries: Vec<(u32, u32)> = sessions.iter().flat_map(|session| common::entries_of(session, &one)).collect();
    assert_eq!(entries, [], "the second job's sessions.json holds none of the first disc's episodes");
}

/// The scan title whose episode number the changes below change, and its key on both TV discs.
const CHANGED: (u32, &str) = (2, "t02-00803");

/// Item 5: the filed TV job `id` is settled, filed again (`refinalise`) with `changes[0]`'s overrides, which give
/// `CHANGED` episode 5, and compared, then filed again with `changes[1]`'s, which give it 4 again, and compared.
/// Asserts after each change that the title's file and the stored session hold its new number and that every other
/// file of the first filing is still there, name included, and at the end that the Shows folder holds exactly the
/// files of the first filing.
fn changed_and_changed_back(h: Harness, id: &str, changes: [Value; 2]) {
    let mut h = settled_as(h, id, "Filed");
    let filed = common::files_under(&h.shows());
    let first = common::title(&h.record(id), CHANGED.1).filed.clone().expect("the title is filed").path;
    let first = Path::new(&first).file_name().unwrap().to_string_lossy().into_owned();
    let others: BTreeSet<String> = filed.iter().filter(|file| !file.ends_with(&first)).cloned().collect();
    assert_eq!(others.len() + 1, filed.len(), "{filed:?}");
    for (round, (overrides, number)) in changes.into_iter().zip([5, 4]).enumerate() {
        let mut c = client(&h);
        c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
        assert_eq!(refiling_end(&h, id, round + 1), "Filed", "{:?}", h.record(id).message);
        drop(c);
        let path = common::title(&h.record(id), CHANGED.1).filed.clone().expect("the title is filed").path;
        let name = Path::new(&path).file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.contains(&format!("S01E{number:02}")), "{name}");
        let now = common::files_under(&h.shows());
        assert!(others.is_subset(&now), "{now:?}");
        let entries = season_one_entries(&h, &h.fingerprint("movie-direct"));
        assert!(entries.contains(&(number, CHANGED.0)), "{entries:?}");
        (h, _) = settled_with_no_difference(h, id, true);
    }
    assert_eq!(common::files_under(&h.shows()), filed);
}

/// Item 5 on an answered job, as engine_tv_sheet.rs's `filed_tv` and `refile`: filed, then filed again with one
/// episode's number changed, compared; then filed again with the number changed back, compared again. Asserts no
/// difference both times and that the Shows folder holds exactly the files of the first filing at the end.
#[test]
fn a_tv_job_filed_again_with_an_episode_number_changed_and_changed_back_compares_with_no_difference() {
    let h = shows_harness(&["movie-direct", "tv-mapped-season", "tv-unknown-season"]);
    let id = unknown_tv_held(&h);
    let mut c = client(&h);
    filed_as_suggested(&h, &mut c, &id);
    drop(c);
    let change = |number: u32| json!({"titles": [common::episodes(CHANGED.0, 1, &[number])]});
    changed_and_changed_back(h, &id, [change(5), change(4)]);
}

/// `tv-mapped-season`'s disc, which TheDiscDB maps, filed with no command: the harness and the job's ID.
fn mapped_filed() -> (Harness, String) {
    let h = shows_harness(&["movie-direct", "tv-mapped-season"]);
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    wait_filed(&h, &id);
    (h, id)
}

/// Item 5 on a mapped job (T45-R3): a disc of `tv-mapped-season` filed with no command, then the same two changes,
/// sent as `lazymkvctl review` sends them: every ripped title named as it stands (`review_tv::named_as_shown`), title
/// 2's number changed. The two-episode title, left as it stands, keeps TheDiscDB's name through both changes (design
/// 8.9, phase 4 pull request 5), so the Shows folder ends with exactly the files of the first filing.
#[test]
fn a_mapped_tv_job_filed_again_with_an_episode_number_changed_and_changed_back_compares_with_no_difference() {
    let (h, id) = mapped_filed();
    assert_eq!(h.record(&id).plan.expect("a plan").kind_source, KindSource::Discdb);
    let two = " - S01E02-E03 - Second and Third.mkv";
    assert!(common::files_under(&h.shows()).iter().any(|file| file.ends_with(two)), "{two}");
    let as_it_stands = |number: u32| {
        let titles = [common::episodes(0, 1, &[1]), common::episodes(1, 1, &[2, 3]), common::episodes(2, 1, &[number])];
        json!({"titles": titles})
    };
    changed_and_changed_back(h, &id, [as_it_stands(5), as_it_stands(4)]);
}

/// Item 1: the mapped disc whose scan has a two-episode title, a play-all and an extra, filed with no command.
/// Asserts one filed file names two episodes, the extra and the play-all have no `decide.json`, and no difference.
#[test]
fn a_mapped_tv_job_with_a_two_episode_title_compares_with_no_difference() {
    let (h, id) = mapped_filed();
    // The play-all (`00800`, 2:56) and the 27-minute extra (`00810`) are scan titles 3 and 4.
    for key in ["t03-00800", "t04-00810"] {
        assert!(!h.job_dir(&id).join(key).join("decide.json").exists(), "{key}");
    }
    let (h, saved) = settled_with_no_difference(h, &id, true);
    assert_eq!(saved.pointer("/plan/kind_source"), Some(&json!("discdb")));
    let files = common::files_under(&h.shows());
    let two: Vec<&String> = files.iter().filter(|file| file.contains(" - S01E02-E03 - ")).collect();
    assert_eq!((files.len(), two.len()), (3, 1), "{files:?}");
    let path = common::title(&h.record(&id), "t01-00802").filed.clone().expect("the title is filed").path;
    assert!(Path::new(&path).ends_with(two[0]), "{path}");
}

/// Item 4, the TV path: a disc planned as TV with no map, held, answered as a film with one title the film and
/// the others not wanted, filed under the Movies folder. The stand-in's first plan is TV by its play-all
/// (`play_all`, 8.3 rule 3.1), and the plan made again is the owner's film. Asserts no difference.
#[test]
fn a_disc_planned_as_tv_and_answered_as_a_film_compares_with_no_difference() {
    let h = shows_harness(&["movie-direct", "tv-mapped-season", "tv-unknown-season"]);
    let id = unknown_tv_held(&h);
    let first = h.record(&id).plan.expect("a plan");
    assert_eq!((first.kind, first.kind_source), (Kind::Tv, KindSource::PlayAll));
    // Title 0 runs 44 min, and so does the film: one of 119 min would be held (phase 4b, PU-1).
    let film = common::FILM;
    h.http().answer(&lazymkv_clients::record_url(film), 200, &common::film_of(&h, 44));
    let titles = json!([{"title": 0, "role": "feature"}, common::not_wanted(1), common::not_wanted(2),
                        common::not_wanted(EXTRA)]);
    let overrides = json!({"identity": film, "titles": titles});
    let mut c = client(&h);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    wait_filed(&h, &id);
    drop(c);
    let (h, saved) = settled_with_no_difference(h, &id, true);
    let kind = (saved.pointer("/plan/kind"), saved.pointer("/plan/kind_source"));
    assert_eq!(kind, (Some(&json!("movie")), Some(&json!("owner"))));
    assert!(common::files_under(&h.shows()).is_empty(), "{:?}", common::files_under(&h.shows()));
    let films = common::files_under(h.library());
    let in_folder = films.iter().all(|file| file.starts_with("Synthetic Movie (2001) {tmdb-900001}/"));
    assert!(films.len() == 1 && in_folder, "{films:?}");
}

/// Item 4, the match path: `movie-direct-three-alike` planned as a film by `tmdb_match`, held for its titles,
/// answered the same way, filed. The first plan's `kind_source` is `tmdb_match`; the plan made again from the
/// answers takes the kind of the title roles the owner gave, so the saved plan's `/plan/kind_source` is "owner"
/// (`KindSource::Owner`, T43-R16), as in the job's own state.json. Asserts no difference.
#[test]
fn a_film_of_three_alike_titles_planned_by_its_tmdb_match_compares_with_no_difference() {
    let h = shows_harness(&["movie-direct", "movie-direct-three-alike"]);
    let id = held(&h, "movie-direct");
    let first = h.record(&id).plan.expect("a plan");
    assert_eq!((first.kind, first.kind_source), (Kind::Movie, KindSource::TmdbMatch));
    assert!(first.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", first.reviews);
    let titles = [common::not_wanted(0), json!({"title": 1, "role": "feature"}), common::not_wanted(2)];
    let mut c = client(&h);
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": {"titles": titles}}));
    wait_filed(&h, &id);
    drop(c);
    let (_, saved) = settled_with_no_difference(h, &id, false);
    let kind = (saved.pointer("/plan/kind"), saved.pointer("/plan/kind_source"));
    assert_eq!(kind, (Some(&json!("movie")), Some(&json!("owner"))));
}

/// Ruling R29.c2c: a scan of the harness starts only once the job's first lookup round has ended, also when the round
/// is slow. On Ubuntu CI on 2026-12-28 the round was slower than the guard's 5 s, so the two tests above planned their
/// discs as ones no lookup knows. Here TheDiscDB's answer is held back: until it comes no drive listing and no scan of
/// the job is asked for, and then the disc is planned with every answer.
#[test]
fn a_scan_waits_for_the_end_of_a_slow_lookup_round() {
    let h = harness(&[]);
    let fingerprint = h.fingerprint("movie-direct");
    let url = lazymkv_clients::dischash_url(&fingerprint);
    let gate = h.http().gate(&url);
    // The MakeMKV check at the engine's start lists the drives too.
    let at_start = h.spawns().len();
    h.insert("tok0", "movie-direct");
    h.wait("TheDiscDB asked", |h| h.http().requests().iter().any(|(asked, _)| *asked == url));
    h.settle();
    let early: Vec<Vec<String>> = h.spawns().split_off(at_start).into_iter().map(|spawn| spawn.args).collect();
    gate.open();
    assert!(early.iter().all(|args| !args.iter().any(|arg| arg == "info")), "{early:?}");
    let id = format!("{}-1", fingerprint.to_ascii_lowercase());
    h.wait("the job stops", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    let plan = h.record(&id).plan.expect("a plan");
    assert_eq!((plan.kind_source, plan.identity.lookup_pending), (KindSource::TmdbMatch, false));
}
