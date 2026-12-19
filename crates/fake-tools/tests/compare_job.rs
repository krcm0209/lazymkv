//! Stand-in jobs compared through the relay's words (pull request 7's notes, calls 8 and 9). A job rips on the
//! stand-ins and files; its tuning copy lands; `plan --job` and `decide --job --title` are sent as a `command`, and the
//! stand-in lazymkvctl's spawned arguments (the relay's words) are run through the real `lazymkv-dev` to give the saved
//! outputs, which `compare-job` then compares with the job's own state.json and decide.json.

mod common;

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
use lazymkv_core::plan::KindSource;
use lazymkv_core::record::TuningCopy;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{answers_of, ReviewDoc};
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::Harness;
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
    let settings = json!({"keep_tuning_evidence": true, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings)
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
    let decide = |key: &&str| {
        let (file, words) = saved(h, id, &["decide", "--job", id, "--title", key], &format!("saved-decide-{key}.json"));
        Decided { key: key.to_string(), file, words }
    };
    (plan, keys.iter().map(decide).collect())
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
        let url = lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id: film });
        h.http().answer(&url, 200, &fs::read(h.tools().join("tmdb-movie-answer.json")).unwrap());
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

/// Item 1 on stand-ins: the disc with two English subtitle streams is filed with both and no answer, so nothing is
/// remembered; `rip_again` is set on that job and the disc goes in again. The second job meets the first job's file and
/// is held for its subtitles and that collision. It is answered as the owner answers, one subtitle stream `commentary`
/// (an answer with a label) and the collision `replace`, built with `answers_of` from the engine's document and sent
/// as `lazymkvctl review --answer` sends them, and it files. Gives the harness, settled, and the second job's ID.
fn ripped_again_and_replaced() -> (Harness, String) {
    let h = harness(&["movie-direct-two-subs"]);
    let first = filed_with_both_subtitles(&h);
    h.wait("the first copy's state", |h| h.record(&first).tuning_copy == Some(TuningCopy::Done));
    let mut c = client(&h);
    assert_eq!(c.ok("rip_again", json!({"job": first})), Value::Null);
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
    h.set_limits(Limits {
        header: Duration::from_secs(10),
        scan: Duration::from_secs(10),
        exit_wait: Duration::from_secs(10),
        after_kill: Duration::from_millis(50),
        stall: Duration::from_millis(100),
        no_line: Duration::from_secs(10),
        read_error_rate: 20,
    });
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
    let scenarios = ["movie-direct", "tv-mapped-season", "tv-mapped-season-d2", "command-relay"];
    let settings = json!({"keep_tuning_evidence": true, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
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
    let (plan, plan_words) = saved(&h, &id, &["plan", "--job", &id], "saved-plan.json");
    let decide = |key: &&str| {
        let file = format!("saved-decide-{key}.json");
        let (file, words) = saved(&h, &id, &["decide", "--job", &id, "--title", key], &file);
        Decided { key: key.to_string(), file, words }
    };
    let decided: Vec<Decided> = EPISODE_KEYS.iter().map(decide).collect();
    let sessions = h.job_dir(&id).join("sessions.json").display().to_string();
    for words in [&plan_words].into_iter().chain(decided.iter().map(|one| &one.words)) {
        let at = words.iter().position(|word| word == "--sessions");
        assert_eq!(at.map(|at| &words[at + 1]), Some(&sessions), "{words:?}");
    }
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
