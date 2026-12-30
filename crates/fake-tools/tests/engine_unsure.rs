//! Whole jobs on the stand-in discs of unsure titles, unsure identities and unmapped episodes (phase 3 design, parts
//! 8.1 and 8.8): each is planned for a direct rip below the confidence threshold, ripped and held for review.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{held, refiling_end, remuxes_of, rivals_mkvmerge, title, Client};
use lazymkv_core::ipc::Notification;
use lazymkv_core::job::{Event, FailureClass, Held, NotifyEvent, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::lookup::{IdentityStep, Kind};
use lazymkv_core::plan::{KindSource, Mode, Plan, PlannedRole, PlannedTitle};
use lazymkv_core::record::{FiledFile, JobRecord};
use lazymkv_core::review::{Note, ReviewReason};
use lazymkv_core::review_cuts::TmdbDiff;
use lazymkv_core::review_doc::{IdentityCandidate, ItemKind, PointKind, ReviewDoc};
use lazymkv_engine::testkit::Harness;
use lazymkv_platform::Reach;
use serde_json::json;

fn harness(scenarios: &[&str]) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, json!({}))
}

fn plan_of(h: &Harness, id: &str) -> Plan {
    h.record(id).plan.unwrap_or_else(|| panic!("job {id} has no plan"))
}

fn keys(plan: &Plan) -> Vec<&str> {
    plan.titles.iter().map(|title| title.key.as_str()).collect()
}

/// The job's notifications, once the engine has settled.
fn notifications(h: &Harness, id: &str) -> Vec<Notification> {
    h.settle();
    h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id)).collect()
}

/// The reasons of the job's `needs_review` notifications, one list per notification.
fn review_reasons(h: &Harness, id: &str) -> Vec<Vec<ReviewReason>> {
    let sent = notifications(h, id);
    let reasons = sent.into_iter().filter_map(|n| match n.event {
        NotifyEvent::NeedsReview { reasons } => Some(reasons),
        _ => None,
    });
    reasons.collect()
}

/// The job's only `needs_review` notification's reasons; a panic when it has none or several.
fn held_once_for(h: &Harness, id: &str) -> Vec<ReviewReason> {
    let mut sent = review_reasons(h, id);
    assert_eq!(sent.len(), 1, "one needs_review notification: {sent:?}");
    sent.remove(0)
}

/// Whether the ripped file `<staging>/<id>/rip/<key>/<file>` is on staging.
fn ripped(h: &Harness, id: &str, key: &str, file: &str) -> bool {
    h.staging().join(id).join("rip").join(key).join(file).is_file()
}

#[test]
fn two_rivals_are_both_ripped_and_the_job_is_held_once() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    let plan = plan_of(&h, &id);
    assert_eq!(plan.mode, Mode::Direct);
    assert_eq!(keys(&plan), ["t00-00800", "t01-00801"]);
    let record = h.record(&id);
    for key in ["t00-00800", "t01-00801"] {
        assert!(title(&record, key).verified, "{key} is verified");
        assert!(title(&record, key).decision.is_some(), "{key} has a decision");
    }
    assert!(ripped(&h, &id, "t00-00800", "title_t00.mkv"));
    assert!(ripped(&h, &id, "t01-00801", "title_t01.mkv"));
    assert_eq!(h.ejector().calls(), ["tok0"]);
    let done = notifications(&h, &id).into_iter().filter(|n| n.event == NotifyEvent::DiscDone).count();
    assert_eq!(done, 1);
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::TitleAmbiguous), "{reasons:?}");
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}

#[test]
fn a_film_with_no_identity_is_ripped_and_held_with_identity_unknown() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let id = held(&h, "movie-direct");
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::IdentityUnknown), "{reasons:?}");
    assert_eq!(plan_of(&h, &id).identity.step, IdentityStep::Nothing);
    let record = h.record(&id);
    let decision = title(&record, "t00-00800").decision.as_ref().expect("the title has a decision");
    assert_eq!(decision.path, None);
    assert!(ripped(&h, &id, "t00-00800", "title_t00.mkv"));
}

#[test]
fn a_film_with_two_plausible_results_is_held_with_identity_ambiguous() {
    let h = harness(&["movie-direct", "movie-direct-two-films"]);
    let id = held(&h, "movie-direct");
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::IdentityAmbiguous), "{reasons:?}");
    let film = |id| TmdbIdentity { kind: TmdbKind::Movie, id };
    assert_eq!(plan_of(&h, &id).identity.plausible, [film(900001), film(900002)]);
    let record = h.record(&id);
    let decision = title(&record, "t00-00800").decision.as_ref().expect("the title has a decision");
    assert_eq!(decision.path, None);
}

#[test]
fn an_unmapped_tv_disc_is_ripped_title_by_title_and_held() {
    let h = harness(&["movie-direct", "movie-direct-no-identity", "tv-direct-unmapped"]);
    let id = held(&h, "movie-direct");
    let plan = plan_of(&h, &id);
    assert_eq!((plan.kind, plan.mode), (Kind::Tv, Mode::Direct));
    let planned = ["t00-00800", "t01-00801", "t02-00802"];
    assert_eq!(keys(&plan), planned);
    let record = h.record(&id);
    for (key, file) in planned.into_iter().zip(["title_t00.mkv", "title_t01.mkv", "title_t02.mkv"]) {
        assert!(title(&record, key).verified, "{key} is verified");
        assert!(ripped(&h, &id, key, file), "{key} is on staging");
        let decision = title(&record, key).decision.as_ref().expect("a decision");
        assert!(decision.path.is_none(), "{key} has no path");
    }
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::TvUnmapped), "{reasons:?}");
}

/// The engine's review document of the held rivals (T34-R9): the titles point holds the two title items, each with
/// its staged path to watch, and the shared path gives no collision item, though both decisions hold path_collision.
/// The identity's list is the saved search's one plausible film, read by the engine's worker from the job folder.
#[test]
fn the_review_of_two_rivals_holds_a_title_item_for_each() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document");
    let titles: Vec<_> = doc.points.iter().filter(|point| point.kind == PointKind::Titles).collect();
    assert_eq!(titles.len(), 1, "{:?}", doc.points);
    assert_eq!(titles[0].items, ["t00-00800 title", "t01-00801 title"]);
    assert!(titles[0].answerable && titles[0].reasons.contains(&ReviewReason::PathCollision), "{:?}", titles[0]);
    for (key, file) in [("t00-00800", "title_t00.mkv"), ("t01-00801", "title_t01.mkv")] {
        let shown = doc.titles.iter().find(|shown| shown.key == key).unwrap_or_else(|| panic!("{key}: {doc:?}"));
        let item = &shown.items[0];
        assert_eq!((item.id.clone(), item.kind), (format!("{key} title"), ItemKind::Title));
        let staged = h.staging().join(&id).join("rip").join(key).join(file);
        assert_eq!(item.path.as_deref(), Some(staged.display().to_string().as_str()));
        assert_eq!(shown.staged_path, item.path);
    }
    let items = doc.titles.iter().flat_map(|shown| &shown.items);
    assert!(items.clone().all(|item| item.kind != ItemKind::Collision), "{:?}", doc.titles);
    assert!(doc.points.iter().all(|point| point.kind != PointKind::Collision), "{:?}", doc.points);
    let title = "Synthetic Movie".to_string();
    let (kind, year) = (TmdbKind::Movie, Some(2001));
    let film = IdentityCandidate { kind, id: 900001, title, year, last_filed: false, by_label: false };
    assert_eq!(doc.identity.candidates, [film]);
}

/// The answer that makes title 0 of the rivals the film and title 1 the cut "Extended Cut".
fn film_and_cut() -> serde_json::Value {
    json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "cut", "edition": "Extended Cut"}]})
}

/// The answer that makes title 0 of the rivals the film and leaves title 1 not wanted.
fn film_and_not_wanted() -> serde_json::Value {
    json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "ignored"}]})
}

/// Inserts the rivals, waits until they are held and approves them with `overrides`: the job's ID.
fn approved(h: &Harness, overrides: serde_json::Value) -> String {
    let id = held(h, "movie-direct");
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    id
}

/// Waits until `id` is Filed or Failed; the test fails, with the job's message, unless it is Filed.
fn filed(h: &Harness, id: &str) {
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

/// The names of the files in the film's folder of the library, sorted.
fn film_folder(h: &Harness) -> Vec<String> {
    let folder = h.library().join("Synthetic Movie (2001) {tmdb-900001}");
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let name = |entry: std::io::Result<std::fs::DirEntry>| entry.unwrap().file_name().to_string_lossy().into_owned();
    let mut names: Vec<String> = entries.map(name).collect();
    names.sort();
    names
}

/// The disc's remembered file, as JSON.
fn remembered(h: &Harness) -> serde_json::Value {
    let path = h.data().join("remembered").join(format!("{}.json", h.fingerprint("movie-direct")));
    serde_json::from_slice(&std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))).unwrap()
}

/// The roles of the remembered file's titles, in order, as the file writes them.
fn remembered_roles(h: &Harness) -> Vec<serde_json::Value> {
    let file = remembered(h);
    file["titles"].as_array().unwrap_or_else(|| panic!("{file}")).iter().map(|title| title["role"].clone()).collect()
}

fn job_log(h: &Harness, id: &str) -> String {
    std::fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

/// The edition names of the plan's titles, in plan order; None for a title that is no feature.
fn editions(plan: &Plan) -> Vec<Option<String>> {
    let edition = |title: &PlannedTitle| match &title.role {
        PlannedRole::Feature { edition, .. } => edition.clone(),
        _ => None,
    };
    plan.titles.iter().map(edition).collect()
}

/// The two rivals filed as two editions, the record's plan made again from the answers, one `filed` notification and
/// the remembered file holding both roles.
fn assert_two_editions(h: &Harness, id: &str) {
    assert_eq!(
        film_folder(h),
        [
            "Synthetic Movie (2001) {tmdb-900001} - 1080p Extended Cut.mkv",
            "Synthetic Movie (2001) {tmdb-900001} - 1080p Theatrical Cut.mkv",
        ]
    );
    let plan = plan_of(h, id);
    assert_eq!(keys(&plan), ["t00-00800", "t01-00801"]);
    assert_eq!(editions(&plan), [Some("Theatrical Cut".to_string()), Some("Extended Cut".to_string())]);
    assert_eq!(plan.title_confidence, 1.0);
    assert_eq!(plan.mode, Mode::Direct);
    let filed = notifications(h, id).into_iter().filter(|n| n.event == NotifyEvent::Filed).count();
    assert_eq!(filed, 1);
    assert_eq!(
        remembered_roles(h),
        [json!({"role": "feature"}), json!({"role": "cut", "edition": "Extended Cut"})],
        "{}",
        remembered(h)
    );
}

/// The design's first ending (phase 3 design, part 6.5): two rivals are ripped, held once, assigned as the film and a
/// cut, and filed as two editions.
#[test]
fn two_rivals_assigned_as_the_film_and_a_cut_are_filed_as_two_editions() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = approved(&h, film_and_cut());
    filed(&h, &id);
    assert_two_editions(&h, &id);
    assert_eq!(review_reasons(&h, &id).len(), 1, "the job was held once");
}

/// T34-R5: a rival marked not wanted keeps its key, its record and its rip, and gets no decision, no decide.json and
/// no remux; job.log says so once.
#[test]
fn a_rival_marked_not_wanted_is_not_remuxed_and_its_rip_stays() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    assert!(h.job_dir(&id).join("t01-00801").join("decide.json").is_file(), "the held job decided both titles");
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_and_not_wanted()}));
    filed(&h, &id);
    assert_eq!(film_folder(&h), ["Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv"]);
    let remuxes = h.spawns().into_iter().filter(|spawn| {
        spawn.program.file_stem().is_some_and(|stem| stem == "mkvmerge") && spawn.args.iter().any(|arg| arg == "-o")
    });
    let remuxed: Vec<_> = remuxes.filter(|spawn| spawn.args.iter().any(|arg| arg.contains("t01-00801"))).collect();
    assert!(remuxed.is_empty(), "{remuxed:?}");
    assert!(ripped(&h, &id, "t01-00801", "title_t01.mkv"));
    let record = h.record(&id);
    assert_eq!(title(&record, "t01-00801").decision, None);
    assert_eq!(plan_of(&h, &id).titles[1].role, PlannedRole::NotWanted);
    assert_eq!(serde_json::to_value(&plan_of(&h, &id).titles[1].role).unwrap(), json!({"role": "not_wanted"}));
    assert!(!h.job_dir(&id).join("t01-00801").join("decide.json").exists());
    let line = "t01-00801: not wanted; nothing is filed for it and its rip is kept";
    assert_eq!(job_log(&h, &id).matches(line).count(), 1, "{}", job_log(&h, &id));
    assert_eq!(remembered_roles(&h), [json!({"role": "feature"}), json!({"role": "ignored"})], "{}", remembered(&h));
}

/// Review Focus 3: the engine stops after the answers are saved and before the Decide persists, and starts again with
/// the job in Decided. The plan is made again from the same plan and the same answers, and the job files the same two
/// editions.
#[test]
fn a_restart_between_the_answers_and_the_decision_files_the_same_two_editions() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    let ripped_by = plan_of(&h, &id);
    // The decision of the approved job and its failure cannot be persisted, so the job keeps the persisted state the
    // approval gave it, as it does when the engine stops there.
    let refused = id.clone();
    h.refuse_persists(move |record, transition| {
        record.id == refused
            && (matches!(transition.event, Some(Event::DecisionDone { .. }))
                || matches!(transition.new, State::Failed { .. }))
    });
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_and_cut()}));
    let kept = format!("{id}: keeps its persisted state Decided until a restart resumes it");
    h.wait("the approved job kept in Decided", |h| h.engine_log().contains(&kept));
    h.settle();
    assert!(matches!(h.record(&id).state, State::Decided { approved: Some(_) }), "{:?}", h.record(&id).state);
    assert!(h.job_dir(&id).join("review.json").is_file());
    assert_eq!(plan_of(&h, &id), ripped_by, "the plan made again was not persisted");
    assert!(film_folder(&h).is_empty());
    drop(c);
    h.allow_persists();
    h.restart();
    filed(&h, &id);
    let restarted = h.transitions(&id).into_iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. })));
    let restarted = restarted.expect("an EngineRestart line");
    assert!(matches!(restarted.old, Some(State::Decided { approved: Some(_) })), "{:?}", restarted.old);
    assert_two_editions(&h, &id);
}

/// Review Focus 3: the engine stops after the Decide of a job with a title that is not wanted persisted, and before
/// its remux persists. After the restart the title that is not wanted is still not remuxed, and its rip stays.
#[test]
fn a_restart_after_the_decision_does_not_remux_the_title_not_wanted() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    let refused = id.clone();
    h.refuse_persists(move |record, transition| {
        record.id == refused
            && (matches!(transition.event, Some(Event::RemuxDone)) || matches!(transition.new, State::Failed { .. }))
    });
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_and_not_wanted()}));
    let kept = format!("{id}: keeps its persisted state Remuxing until a restart resumes it");
    h.wait("the approved job kept in Remuxing", |h| h.engine_log().contains(&kept));
    h.settle();
    let made_again = plan_of(&h, &id);
    assert_eq!(made_again.titles[1].role, PlannedRole::NotWanted);
    assert_eq!(title(&h.record(&id), "t01-00801").decision, None);
    drop(c);
    h.allow_persists();
    h.restart();
    filed(&h, &id);
    assert_eq!(plan_of(&h, &id), made_again);
    assert_eq!(film_folder(&h), ["Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv"]);
    let remuxes = h.spawns().into_iter().filter(|spawn| {
        spawn.program.file_stem().is_some_and(|stem| stem == "mkvmerge") && spawn.args.iter().any(|arg| arg == "-o")
    });
    let remuxed: Vec<_> = remuxes.filter(|spawn| spawn.args.iter().any(|arg| arg.contains("t01-00801"))).collect();
    assert!(remuxed.is_empty(), "{remuxed:?}");
    assert!(ripped(&h, &id, "t01-00801", "title_t01.mkv"));
}

/// T34-R6: a plan made again is made again at the next Decide from its own result, and it is the same plan. The first
/// Decide after the answers meets an owner's file at the cut's path and holds the job; once that file is gone, an
/// approval with no answer decides again and files the two editions with the plan unchanged.
#[test]
fn a_plan_made_again_is_the_same_when_it_is_made_again_from_itself() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let folder = h.library().join("Synthetic Movie (2001) {tmdb-900001}");
    let owners = folder.join("Synthetic Movie (2001) {tmdb-900001} - 1080p Extended Cut.mkv");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(&owners, b"owner's").unwrap();
    let id = approved(&h, film_and_cut());
    h.wait("the job held again", |h| review_reasons(h, &id).len() == 2);
    assert_eq!(h.state_of(&id), "NeedsReview");
    let made_again = plan_of(&h, &id);
    assert_eq!(editions(&made_again), [Some("Theatrical Cut".to_string()), Some("Extended Cut".to_string())]);
    std::fs::remove_file(&owners).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    filed(&h, &id);
    assert_eq!(plan_of(&h, &id), made_again);
    assert_two_editions(&h, &id);
}

/// Review Focus 1: an answer refused by the engine saves nothing and leaves the job held.
fn assert_refused(h: &Harness, overrides: serde_json::Value, refusal: &str) {
    let id = held(h, "movie-direct");
    // state.json is replaced before the transition's line is appended, so `held` can return a moment before the line
    // of the hold itself lands: settle first, then take the list.
    h.settle();
    let before = h.transitions(&id);
    let mut c = Client::open(h);
    c.snapshot();
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve", "overrides": overrides})), refusal);
    h.settle();
    assert!(!h.job_dir(&id).join("review.json").exists(), "nothing is saved");
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!(h.transitions(&id), before);
    assert!(film_folder(h).is_empty());
}

/// What an answer for title 0 of the rivals alone is refused with (sentence 14): a film's title has no role that could
/// be filled in without asking.
const TITLE_1_UNSAID: &str =
    "the answers do not say what title 1 (t01-00801) is: once one title has a role, every title needs one";

/// F1 (phase 4 pull request 5's notes) on a film's sheet: an approval that names only some of the titles is refused.
#[test]
fn an_approval_that_names_one_of_two_films_titles_is_refused_and_nothing_is_saved() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    assert_refused(&h, json!({"titles": [{"title": 0, "role": "feature"}]}), TITLE_1_UNSAID);
}

/// The same for a change after filing: the filed job, its answers and its files stay as they were.
#[test]
fn a_change_that_names_one_of_two_filed_films_titles_is_refused_and_nothing_changes() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = approved(&h, film_and_cut());
    filed(&h, &id);
    h.settle();
    let review = || std::fs::read(h.job_dir(&id).join("review.json")).unwrap();
    let (before, answers, files) = (h.transitions(&id), review(), film_folder(&h));
    let mut c = Client::open(&h);
    c.snapshot();
    let overrides = json!({"titles": [{"title": 0, "role": "feature"}]});
    let request = json!({"job": id, "action": "refinalise", "overrides": overrides});
    assert_eq!(c.err("review_action", request), TITLE_1_UNSAID);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!((h.transitions(&id), review(), film_folder(&h)), (before, answers, files));
}

#[test]
fn answers_that_leave_nothing_to_file_are_refused_and_nothing_is_saved() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let both = json!({"titles": [{"title": 0, "role": "ignored"}, {"title": 1, "role": "ignored"}]});
    assert_refused(&h, both, "the answers leave no title to file: at least one title must be the film or a named cut");
}

#[test]
fn a_title_the_job_did_not_rip_is_refused() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let answer = json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "ignored"},
                                   {"title": 7, "role": "feature"}]});
    assert_refused(
        &h,
        answer,
        "the answers name title 7, which this job did not rip: to file it, rip the disc again (rip-again)",
    );
}

#[test]
fn two_titles_given_the_film_are_refused() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let answer = json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "feature"}]});
    assert_refused(&h, answer, "titles 0 and 1 are given the same role and name, so both would be one file");
}

/// The rivals approved with no answer are held again (T34-R9): both still file on one path.
#[test]
fn an_approval_as_it_stands_holds_two_rivals_again() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("the job held again", |h| review_reasons(h, &id).len() == 2);
    assert_eq!(h.state_of(&id), "NeedsReview");
    let again = review_reasons(&h, &id).remove(1);
    assert!(again.contains(&ReviewReason::PathCollision), "{again:?}");
    assert!(film_folder(&h).is_empty());
    assert!(!h.library().join("Synthetic Movie (2001) {tmdb-900001}").exists());
}

/// `movie-direct-rivals` with its second title 2:08:00: two rivals of which only title 0 (1:59:10) fits the film's
/// 119 minutes on TMDb.
const LONGER_RIVALS: [&str; 3] = ["movie-direct", "movie-direct-rivals", "movie-direct-rivals-longer"];

/// How many times MakeMKV was asked to rip (`makemkvcon64 mkv ...`).
fn rips(h: &Harness) -> usize {
    let rips = h.spawns().into_iter().filter(|spawn| {
        let makemkvcon = spawn.program.file_stem().is_some_and(|stem| stem == "makemkvcon64");
        makemkvcon && spawn.args.iter().any(|arg| arg == "mkv")
    });
    rips.count()
}

/// Phase 4 design part 9 (T44-R1 to R6): two unnamed rivals, one of which fits TMDb's running time, are both ripped
/// and the job is held once. The review proposes title 0 as the film (0 minutes from TMDb's 119) and title 1 as a
/// named cut (9 minutes longer); the approval naming the film and the cut Extended Cut files two editions under one
/// film folder, and the remembered file holds both roles.
#[test]
fn two_unnamed_rivals_are_proposed_named_and_filed() {
    let h = harness(&LONGER_RIVALS);
    let id = held(&h, "movie-direct");
    assert_eq!(keys(&plan_of(&h, &id)), ["t00-00800", "t01-00801"]);
    assert!(ripped(&h, &id, "t00-00800", "title_t00.mkv"));
    assert!(ripped(&h, &id, "t01-00801", "title_t01.mkv"));
    assert_eq!(rips(&h), 2, "the disc is ripped twice, once per title");
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::TitleAmbiguous), "{reasons:?}");
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document");
    let item = |key: &str| {
        let shown = doc.titles.iter().find(|shown| shown.key == key).unwrap_or_else(|| panic!("{key}: {doc:?}"));
        let item = shown.items.iter().find(|item| item.kind == ItemKind::Title).expect("a title item");
        (item.proposed.clone(), item.tmdb_diff.clone())
    };
    let diff = |minutes| Some(TmdbDiff { minutes, tmdb_minutes: 119 });
    assert_eq!(item("t00-00800"), (Some("feature".to_string()), diff(0)));
    assert_eq!(item("t01-00801"), (Some("cut".to_string()), diff(9)));
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_and_cut()}));
    filed(&h, &id);
    assert_two_editions(&h, &id);
    assert_eq!(review_reasons(&h, &id).len(), 1, "the job was held once");
}

/// T43-R12 (phase 4 pull request 3, Task 5): an unmapped TV job whose lines are suggestions refuses an approval as
/// it stands with sentence 24 and keeps its rips; a discard is still taken.
#[test]
fn an_unmapped_tv_job_refuses_an_approval_and_keeps_its_rips() {
    let h = harness(&["movie-direct", "movie-direct-no-identity", "tv-direct-unmapped"]);
    let id = held(&h, "movie-direct");
    // As in `assert_refused`: the hold's own line can land after `held` returns.
    h.settle();
    let before = h.transitions(&id);
    let mut c = Client::open(&h);
    c.snapshot();
    let refusal =
        format!("job {id} has titles with no episode number yet. Answer them with: lazymkvctl review {id}");
    assert_eq!(c.err("review_action", json!({"job": id, "action": "approve"})), refusal);
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!(h.transitions(&id), before);
    assert!(!h.job_dir(&id).join("review.json").exists());
    let rips = [("t00-00800", "title_t00.mkv"), ("t01-00801", "title_t01.mkv"), ("t02-00802", "title_t02.mkv")];
    for (key, file) in rips {
        assert!(ripped(&h, &id, key, file), "{key} is on staging");
    }
    assert_eq!(c.ok("discard", json!({"job": id})), serde_json::Value::Null);
    h.wait("the job discarded", |h| h.state_of(&id) == "Discarded");
}

/// The film's folder's file named `name` in the library.
fn in_film_folder(h: &Harness, name: &str) -> PathBuf {
    h.library().join("Synthetic Movie (2001) {tmdb-900001}").join(name)
}

/// The film's plain file, filed when the film is the only wanted title.
const PLAIN: &str = "Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv";

/// The film's file beside a named cut.
const THEATRICAL: &str = "Synthetic Movie (2001) {tmdb-900001} - 1080p Theatrical Cut.mkv";

/// The file of the cut "Extended Cut".
const EXTENDED: &str = "Synthetic Movie (2001) {tmdb-900001} - 1080p Extended Cut.mkv";

/// The bytes the stand-in remux writes for the title `key` once `common::rivals_mkvmerge` ran. The two titles' bytes
/// differ and have one size, so a test tells by the bytes which title's remux is at a path, and the size alone tells
/// nothing.
fn refiled(key: &str) -> Vec<u8> {
    format!("lazymkv-remux {key}").into_bytes()
}

/// Sends `refinalise` for the filed job `id` with `overrides`, the stand-in remux writing `refiled` bytes per title,
/// and waits until it is filed again.
fn refinalised(h: &Harness, id: &str, overrides: serde_json::Value) {
    rivals_mkvmerge(h, None);
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert_eq!(refiling_end(h, id, 1), "Filed", "{:?}", h.record(id).message);
}

/// The title `key`'s `in_library` path, size and modification time as the record holds them.
fn in_library(h: &Harness, id: &str, key: &str) -> FiledFile {
    title(&h.record(id), key).in_library.clone().unwrap_or_else(|| panic!("{key} has no in_library entry"))
}

/// The job's notes, by kind.
fn notes(h: &Harness, id: &str) -> Vec<Note> {
    h.record(id).notes.iter().map(|noted| noted.note).collect()
}

/// How many lines of job.log are `line`.
fn logged(h: &Harness, id: &str, line: &str) -> usize {
    job_log(h, id).lines().filter(|logged| *logged == line).count()
}

/// T34-R15: the cut of two filed editions is marked not wanted. Its filed file, still the job's own, is deleted; the
/// film, alone now, is filed under the plain name and its `Theatrical Cut` file is deleted as its earlier file.
#[test]
fn a_filed_cut_marked_not_wanted_has_its_file_deleted() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = approved(&h, film_and_cut());
    filed(&h, &id);
    assert_two_editions(&h, &id);
    let cut = in_library(&h, &id, "t01-00801").path;
    let theatrical = in_library(&h, &id, "t00-00800").path;
    refinalised(&h, &id, film_and_not_wanted());
    assert_eq!(film_folder(&h), [PLAIN]);
    assert_eq!(fs::read(in_film_folder(&h, PLAIN)).unwrap(), refiled("t00-00800"));
    let record = h.record(&id);
    let second = title(&record, "t01-00801");
    assert_eq!((&second.filed, &second.in_library), (&None, &None));
    let film = in_library(&h, &id, "t00-00800");
    assert_eq!(Path::new(&film.path), in_film_folder(&h, PLAIN));
    let line = format!("t01-00801: the title is no longer wanted; deleted the file the job had filed for it, {cut}");
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    let filed_as = &film.path;
    let line = format!("t00-00800: deleted the job's earlier file {theatrical}; the title is now filed as {filed_as}");
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    assert!(!notes(&h, &id).contains(&Note::OldFileKept), "{:?}", record.notes);
    // The film was remuxed again and the cut was not.
    assert_eq!((remuxes_of(&h, "t00-00800"), remuxes_of(&h, "t01-00801")), (2, 1));
}

/// Review Focus 4: the cut's filed file was changed after the filing, so it is no longer the job's own. It stays, with
/// the note old_file_kept, and the film keeps its `Theatrical Cut` name, since the folder still holds an edition-named
/// file that is not the job's own.
#[test]
fn a_changed_file_of_a_title_no_longer_wanted_is_left_with_a_note() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = approved(&h, film_and_cut());
    filed(&h, &id);
    assert_two_editions(&h, &id);
    let cut = in_library(&h, &id, "t01-00801").path;
    fs::write(&cut, b"the owner's own edit of the cut").unwrap();
    refinalised(&h, &id, film_and_not_wanted());
    assert_eq!(film_folder(&h), [EXTENDED, THEATRICAL]);
    assert_eq!(fs::read(&cut).unwrap(), b"the owner's own edit of the cut");
    assert_eq!(fs::read(in_film_folder(&h, THEATRICAL)).unwrap(), refiled("t00-00800"));
    assert_eq!(Path::new(&in_library(&h, &id, "t00-00800").path), in_film_folder(&h, THEATRICAL));
    assert!(notes(&h, &id).contains(&Note::OldFileKept), "{:?}", h.record(&id).notes);
    let record = h.record(&id);
    let second = title(&record, "t01-00801");
    assert_eq!((&second.filed, &second.in_library), (&None, &None));
    let line = format!(
        "t01-00801: the title is no longer wanted; its filed file {cut} was left where it is: it no longer matches the \
         job's record"
    );
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
}

/// T34-R15: the film and a title not wanted trade places. The plain path holds title 1's new file; title 0's record
/// of that path is never used to delete it, and no note is added.
#[test]
fn the_film_and_a_title_not_wanted_trade_places_and_no_file_is_lost() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    // Both filings write files of one size, so only the guard of T34-R15 keeps the new file when the seconds match.
    rivals_mkvmerge(&h, None);
    let id = approved(&h, film_and_not_wanted());
    filed(&h, &id);
    assert_eq!(film_folder(&h), [PLAIN]);
    let plain = in_library(&h, &id, "t00-00800").path;
    let traded = json!({"titles": [{"title": 0, "role": "ignored"}, {"title": 1, "role": "feature"}]});
    refinalised(&h, &id, traded);
    assert_eq!(film_folder(&h), [PLAIN]);
    assert_eq!(fs::read(&plain).unwrap(), refiled("t01-00801"));
    let film = in_library(&h, &id, "t01-00801");
    assert_eq!((film.path.as_str(), film.size), (plain.as_str(), refiled("t01-00801").len() as u64));
    let record = h.record(&id);
    let first = title(&record, "t00-00800");
    assert_eq!((&first.filed, &first.in_library), (&None, &None));
    assert!(!notes(&h, &id).contains(&Note::OldFileKept), "{:?}", record.notes);
    let line = format!("t00-00800: its earlier path {plain} now holds title t01-00801's file, so nothing is deleted");
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    // Each title was remuxed once: title 0 at the first filing, title 1 at the second.
    assert_eq!((remuxes_of(&h, "t00-00800"), remuxes_of(&h, "t01-00801")), (1, 1));
}

/// T34-R15: the film and the cut trade names. Each title's earlier path is the other's final path, so neither is
/// deleted: both files are there, each the other title's new remux, and no note is added.
#[test]
fn the_film_and_a_cut_trade_names_and_both_files_are_there() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    // Both filings write files of one size, so only the guard of T34-R15 keeps the new files when the seconds match.
    rivals_mkvmerge(&h, None);
    let id = approved(&h, film_and_cut());
    filed(&h, &id);
    assert_two_editions(&h, &id);
    let (theatrical, extended) = (in_film_folder(&h, THEATRICAL), in_film_folder(&h, EXTENDED));
    let traded =
        json!({"titles": [{"title": 0, "role": "cut", "edition": "Extended Cut"}, {"title": 1, "role": "feature"}]});
    refinalised(&h, &id, traded);
    assert_eq!(film_folder(&h), [EXTENDED, THEATRICAL]);
    assert_eq!(fs::read(&extended).unwrap(), refiled("t00-00800"));
    assert_eq!(fs::read(&theatrical).unwrap(), refiled("t01-00801"));
    assert_eq!(Path::new(&in_library(&h, &id, "t00-00800").path), extended);
    assert_eq!(Path::new(&in_library(&h, &id, "t01-00801").path), theatrical);
    assert!(!notes(&h, &id).contains(&Note::OldFileKept), "{:?}", h.record(&id).notes);
    let (theatrical, extended) = (theatrical.display(), extended.display());
    let line =
        format!("t00-00800: its earlier path {theatrical} now holds title t01-00801's file, so nothing is deleted");
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    let line =
        format!("t01-00801: its earlier path {extended} now holds title t00-00800's file, so nothing is deleted");
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
}

/// A title not wanted at the first filing is brought back by a fix-after: its kept rip is remuxed, both editions are
/// filed, and the film's plain file, still the job's own, is deleted as its earlier file.
#[test]
fn a_title_not_wanted_is_brought_back_while_its_rip_is_kept() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = approved(&h, film_and_not_wanted());
    filed(&h, &id);
    assert_eq!(film_folder(&h), [PLAIN]);
    let plain = in_library(&h, &id, "t00-00800").path;
    assert_eq!(remuxes_of(&h, "t01-00801"), 0);
    assert!(ripped(&h, &id, "t01-00801", "title_t01.mkv"));
    refinalised(&h, &id, film_and_cut());
    assert_eq!(film_folder(&h), [EXTENDED, THEATRICAL]);
    assert_eq!(fs::read(in_film_folder(&h, THEATRICAL)).unwrap(), refiled("t00-00800"));
    assert_eq!(fs::read(in_film_folder(&h, EXTENDED)).unwrap(), refiled("t01-00801"));
    let filed_as = in_library(&h, &id, "t00-00800").path;
    let line = format!("t00-00800: deleted the job's earlier file {plain}; the title is now filed as {filed_as}");
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    assert_eq!(Path::new(&in_library(&h, &id, "t01-00801").path), in_film_folder(&h, EXTENDED));
    assert!(!notes(&h, &id).contains(&Note::OldFileKept), "{:?}", h.record(&id).notes);
    assert_eq!((remuxes_of(&h, "t00-00800"), remuxes_of(&h, "t01-00801")), (2, 1));
}

/// The controller's second resolution of Task 8: a partial file of a title left in the library's partial folder (a
/// hold whose delete did not run leaves one) is removed when the title is settled as not wanted, with one job.log
/// line. Only the job's own file goes: another job's partial file of the same key stays.
#[test]
fn a_partial_file_left_for_a_title_no_longer_wanted_is_deleted() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    let folder = h.library().join(".lazymkv-partial");
    fs::create_dir_all(&folder).unwrap();
    let own = folder.join(format!("{id}-t01-00801.mkv.partial"));
    let other = folder.join("other-1-t01-00801.mkv.partial");
    fs::write(&own, b"a partial file left by a hold").unwrap();
    fs::write(&other, b"another job's partial file").unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_and_not_wanted()}));
    filed(&h, &id);
    assert_eq!(film_folder(&h), [PLAIN]);
    assert!(!own.exists());
    assert_eq!(fs::read(&other).unwrap(), b"another job's partial file");
    let line = format!("t01-00801: the title is no longer wanted; deleted its partial file {}", own.display());
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    assert_eq!(remuxes_of(&h, "t01-00801"), 0);
    assert_eq!(remuxes_of(&h, "t00-00800"), 1);
}

/// The name the `identity_search` tests search TMDb for, made up.
const SEARCHED: &str = "made up film";

/// TMDb's answer to the search for `SEARCHED`: two films, one person, who is left out, and one TV show.
const SEARCH_ANSWER: &str = r#"{"page": 1, "results": [
    {"media_type": "movie", "id": 900011, "title": "Made Up Film", "release_date": "2001-02-03"},
    {"media_type": "person", "id": 900019, "name": "A Made Up Person"},
    {"media_type": "movie", "id": 900012, "title": "Made Up Film Again", "release_date": "2004-05-06"},
    {"media_type": "tv", "id": 900013, "name": "Made Up Film: The Show", "first_air_date": "2007-08-09"}
], "total_pages": 1, "total_results": 4}"#;

/// The sorted file names of the job folder, read after a settle.
fn job_files(h: &Harness, id: &str) -> Vec<String> {
    h.settle();
    let entries = fs::read_dir(h.job_dir(id)).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned());
    let mut names: Vec<String> = names.collect();
    names.sort();
    names
}

/// Holds the film with no identity, answers the search for `SEARCHED` with `SEARCH_ANSWER` and sends
/// `identity_search` for it: the job's ID, the job folder's file names and `lookup-status.txt` before the request,
/// and the reply's result.
fn searched(h: &Harness) -> (String, Vec<String>, Vec<u8>, serde_json::Value) {
    let id = held(h, "movie-direct");
    let files = job_files(h, &id);
    let status = fs::read(h.job_dir(&id).join("lookup-status.txt")).unwrap();
    h.http().answer(&lazymkv_clients::search_url(SEARCHED), 200, SEARCH_ANSWER.as_bytes());
    let mut c = Client::open(h);
    c.snapshot();
    let result = c.ok("identity_search", json!({"job": id, "query": SEARCHED}));
    (id, files, status, result)
}

/// T34-R13: one search, its results in TMDb's order with kind, ID, title and year, people left out; nothing is saved.
#[test]
fn identity_search_returns_tmdbs_results_and_saves_nothing() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, files, status, result) = searched(&h);
    assert_eq!(result, json!({"results": [
        {"kind": "movie", "id": 900011, "title": "Made Up Film", "year": 2001},
        {"kind": "movie", "id": 900012, "title": "Made Up Film Again", "year": 2004},
        {"kind": "tv", "id": 900013, "title": "Made Up Film: The Show", "year": 2007},
    ]}));
    let candidates: Vec<IdentityCandidate> = serde_json::from_value(result["results"].clone()).unwrap();
    assert_eq!(candidates.len(), 3);
    let asked = h.http().requests().into_iter().filter(|(url, _)| *url == lazymkv_clients::search_url(SEARCHED));
    assert_eq!(asked.count(), 1, "one search");
    assert_eq!(job_files(&h, &id), files);
    assert_eq!(fs::read(h.job_dir(&id).join("lookup-status.txt")).unwrap(), status);
    assert_eq!(h.state_of(&id), "NeedsReview");
}

/// Review Focus 2: TMDb not answering refuses the search with the reason, and nothing is saved.
#[test]
fn identity_search_says_when_tmdb_does_not_answer() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let id = held(&h, "movie-direct");
    let files = job_files(&h, &id);
    h.http().fail(&lazymkv_clients::search_url(SEARCHED), lazymkv_clients::TransportError::Timeout);
    let mut c = Client::open(&h);
    c.snapshot();
    let refusal = c.err("identity_search", json!({"job": id, "query": SEARCHED}));
    assert_eq!(refusal, "TMDb did not answer (no answer within 10 s)");
    assert_eq!(job_files(&h, &id), files, "nothing is saved");
    assert_eq!(h.state_of(&id), "NeedsReview");
}

/// Review Focus 2: with no token TMDb is not asked, and the refusal names the missing token.
#[test]
fn identity_search_without_a_token_asks_nothing() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let id = held(&h, "movie-direct");
    h.secrets().forget("tmdb_token");
    let mut c = Client::open(&h);
    c.snapshot();
    let refusal = c.err("identity_search", json!({"job": id, "query": SEARCHED}));
    assert_eq!(refusal, "TMDb did not answer (no tmdb_token is set)");
    let asked = h.http().requests().into_iter().filter(|(url, _)| *url == lazymkv_clients::search_url(SEARCHED));
    assert_eq!(asked.count(), 0, "no search");
}

/// Sentence 21: a job the engine does not hold, and an empty or blank name, are refused at once.
#[test]
fn identity_search_for_an_unknown_job_or_a_blank_name_is_refused() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let id = held(&h, "movie-direct");
    h.settle();
    let asked = h.http().requests();
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.err("identity_search", json!({"job": "nope-1", "query": SEARCHED})), "no job nope-1");
    for blank in ["", "   ", "\t"] {
        let refusal = c.err("identity_search", json!({"job": id, "query": blank}));
        assert_eq!(refusal, "identity_search needs a name to search for", "{blank:?}");
    }
    assert_eq!(h.http().requests(), asked, "TMDb is not asked");
    assert_eq!(h.state_of(&id), "NeedsReview");
}

/// The global constraint: the TMDb token is in no reply and no log line of a search.
#[test]
fn the_token_is_in_no_reply_and_no_log() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, _, _, result) = searched(&h);
    let sent = h.http().requests().into_iter().find(|(url, _)| *url == lazymkv_clients::search_url(SEARCHED));
    let (_, headers) = sent.expect("the search was sent");
    assert!(headers.iter().any(|(_, value)| value.contains("test-token")), "the request carries the token");
    h.settle();
    assert!(!result.to_string().contains("test-token"), "{result}");
    assert!(!h.engine_log().contains("test-token"), "{}", h.engine_log());
    assert!(!job_log(&h, &id).contains("test-token"), "{}", job_log(&h, &id));
}

/// The identity answer `movie <id>`, as `lazymkvctl` sends it.
fn film_answer(id: i64) -> serde_json::Value {
    json!({"identity": {"kind": "movie", "id": id}})
}

/// TMDb's record URL of the film `id`.
fn film_url(id: i64) -> String {
    lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Movie, id })
}

/// TMDb's record of `movie-direct`'s film, 900001, as the scenario answers it.
fn synthetic_record(h: &Harness) -> Vec<u8> {
    fs::read(h.tools().join("tmdb-movie-answer.json")).unwrap()
}

/// A made-up record of the film `id`, named `title` and released in `year`.
fn made_up_record(id: i64, title: &str, year: u32) -> Vec<u8> {
    let record = json!({"id": id, "title": title, "original_title": title, "release_date": format!("{year}-05-06"),
                        "original_language": "en", "runtime": 119, "external_ids": {"imdb_id": format!("tt{id}")}});
    record.to_string().into_bytes()
}

/// A JSON file of the job folder, read after a settle.
fn job_json(h: &Harness, id: &str, name: &str) -> serde_json::Value {
    h.settle();
    let path = h.job_dir(id).join(name);
    serde_json::from_slice(&fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))).unwrap()
}

/// The TMDb ID and title `tmdb-record.json` of the job holds.
fn saved_record(h: &Harness, id: &str) -> (i64, String) {
    let record = job_json(h, id, "tmdb-record.json");
    (record["id"].as_i64().unwrap(), record["title"].as_str().unwrap().to_string())
}

/// Whether any request so far asked `url`, one still held at a gate included.
fn asked(h: &Harness, url: &str) -> bool {
    h.http().requests().iter().any(|(sent, _)| sent == url)
}

/// The film with no identity, held: the job's ID, its transitions and its folder's files, read after a settle.
fn held_with_no_identity(h: &Harness) -> (String, Vec<lazymkv_core::record::Transition>, Vec<String>) {
    let id = held(h, "movie-direct");
    // As in `assert_refused`: the hold's own line can land after `held` returns.
    h.settle();
    let (transitions, files) = (h.transitions(&id), job_files(h, &id));
    (id, transitions, files)
}

/// Review Focus 2: a refused identity answer changes nothing: no file in the job folder, no transition, still held.
fn assert_unchanged(h: &Harness, id: &str, transitions: &[lazymkv_core::record::Transition], files: &[String]) {
    assert_eq!(job_files(h, id), files, "nothing is saved");
    assert!(!h.job_dir(id).join("review.json").exists());
    assert!(!h.job_dir(id).join("tmdb-record.json").exists());
    assert_eq!(h.state_of(id), "NeedsReview");
    assert_eq!(h.transitions(id), transitions);
    assert!(film_folder(h).is_empty());
}

/// The design's second ending (T34-R11): a film TMDb gave no identity for is given one at the gate, checked with TMDb
/// and filed under it. The record is saved before the answers, and the plan's identity is the reviewed one.
#[test]
fn a_job_with_no_identity_is_given_one_and_filed() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, _, _) = held_with_no_identity(&h);
    h.http().answer(&film_url(900001), 200, &synthetic_record(&h));
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_answer(900001)}));
    filed(&h, &id);
    assert_eq!(film_folder(&h), [PLAIN]);
    let identity = plan_of(&h, &id).identity;
    assert_eq!((identity.step, identity.confidence), (IdentityStep::Reviewed, 1.0));
    assert_eq!(identity.tmdb, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 }));
    assert_eq!(saved_record(&h, &id), (900001, "Synthetic Movie".to_string()));
    assert_eq!(job_json(&h, &id, "tmdb.json")["id"], json!(900001));
    let status = fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap();
    assert!(status.lines().any(|line| line == "tmdb movie/900001 200"), "{status}");
    assert_eq!(job_json(&h, &id, "review.json")["overrides"]["identity"], json!({"kind": "movie", "id": 900001}));
    assert_eq!(remembered(&h)["tmdb"], json!({"kind": "movie", "id": 900001}), "{}", remembered(&h));
}

/// The query the label of `other_label`'s disc is searched with.
const LABEL: &str = "OTHER LABEL";

/// Gives the disc of `movie-direct` the volume label `OTHER_LABEL`, which its own name `Synthetic Movie` does not hold.
/// The jobs inserted after it are scanned with it.
fn other_label(h: &Harness) {
    let path = h.tools().join("scan.txt");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("CINFO:32,0,\"SYNTHETIC_MOVIE\""), "{text}");
    fs::write(&path, text.replace("CINFO:32,0,\"SYNTHETIC_MOVIE\"", "CINFO:32,0,\"OTHER_LABEL\"")).unwrap();
}

/// How often TMDb was searched for the label.
fn label_searches(h: &Harness) -> usize {
    let url = lazymkv_clients::search_url(LABEL);
    h.http().requests().into_iter().filter(|(asked, _)| *asked == url).count()
}

fn sheet_of(c: &mut Client, id: &str, more: serde_json::Value) -> ReviewDoc {
    let mut payload = json!({"job": id});
    payload.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    serde_json::from_value(c.ok("review", payload)).expect("a review document")
}

/// PU-14 (B1): when the disc's own name finds nothing, the sheet lists what the volume label finds. The label is
/// searched once for the sheet, after the job is held; nothing is saved and nothing is filed by it. The owner's pick
/// files the film, and the sheet built for a pick does not search the label again.
#[test]
fn the_sheet_lists_what_the_discs_label_finds() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    other_label(&h);
    h.http().answer(
        &lazymkv_clients::search_url(LABEL),
        200,
        br#"{"results": [
            {"media_type": "movie", "id": 900001, "title": "Synthetic Movie", "release_date": "2001-02-03"}
        ]}"#,
    );
    let (id, transitions, files) = held_with_no_identity(&h);
    assert_eq!(label_searches(&h), 0, "the lookups do not search the label");
    let mut c = Client::open(&h);
    c.snapshot();
    let doc = sheet_of(&mut c, &id, json!({}));
    let title = "Synthetic Movie".to_string();
    let kind = TmdbKind::Movie;
    let film = IdentityCandidate { kind, id: 900001, title, year: Some(2001), last_filed: false, by_label: true };
    assert_eq!((doc.identity.candidates, doc.identity.label_unanswered), (vec![film], None));
    assert_eq!(label_searches(&h), 1);
    assert_unchanged(&h, &id, &transitions, &files);
    // An approval that names no film holds the job again: the one film the label found is not taken for it.
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("the job held again", |h| review_reasons(h, &id).len() == 2);
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert!(film_folder(&h).is_empty());
    assert_eq!(label_searches(&h), 1);

    h.http().answer(&film_url(900001), 200, &synthetic_record(&h));
    sheet_of(&mut c, &id, json!({"identity": {"kind": "movie", "id": 900001}}));
    assert_eq!(label_searches(&h), 1, "the sheet of a picked film asks nothing for the label");
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_answer(900001)}));
    filed(&h, &id);
    assert_eq!(film_folder(&h), [PLAIN]);
}

/// PU14-S5: TMDb not answering for the label still gives the sheet, which says so.
#[test]
fn a_label_search_with_no_answer_still_gives_the_sheet() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    other_label(&h);
    h.http().fail(&lazymkv_clients::search_url(LABEL), lazymkv_clients::TransportError::Timeout);
    let (id, transitions, files) = held_with_no_identity(&h);
    let mut c = Client::open(&h);
    c.snapshot();
    let doc = sheet_of(&mut c, &id, json!({}));
    assert_eq!(doc.identity.candidates, []);
    assert_eq!(doc.identity.label_unanswered.as_deref(), Some("no answer within 10 s"));
    assert_unchanged(&h, &id, &transitions, &files);
}

/// PU14-S2: a job whose name left plausible films does not search the label.
#[test]
fn a_job_with_plausible_films_does_not_search_the_label() {
    let h = harness(&["movie-direct", "movie-direct-two-films"]);
    other_label(&h);
    let id = held(&h, "movie-direct");
    let mut c = Client::open(&h);
    c.snapshot();
    let doc = sheet_of(&mut c, &id, json!({}));
    assert_eq!(doc.identity.candidates.len(), 2);
    assert!(doc.identity.candidates.iter().all(|row| !row.by_label));
    assert_eq!(label_searches(&h), 0);
}

/// PU14-S2: a job whose film is known does not search the label, though its sheet still takes another film.
#[test]
fn a_job_with_its_film_known_does_not_search_the_label() {
    let h = harness(&["movie-direct"]);
    other_label(&h);
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    filed(&h, &id);
    let mut c = Client::open(&h);
    c.snapshot();
    let doc = sheet_of(&mut c, &id, json!({}));
    assert!(doc.identity.tmdb.is_some());
    assert!(doc.points.iter().any(|point| point.kind == PointKind::Identity && point.answerable), "{:?}", doc.points);
    assert!(doc.identity.candidates.iter().all(|row| !row.by_label));
    assert_eq!(label_searches(&h), 0);
}

/// Review Focus 2: TMDb not answering refuses the answer with sentence 18's first form and changes nothing; the same
/// answer, sent again once TMDb answers, files the job.
#[test]
fn an_identity_tmdb_does_not_answer_for_is_refused_and_nothing_changes() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, transitions, files) = held_with_no_identity(&h);
    h.http().fail(&film_url(900001), lazymkv_clients::TransportError::Timeout);
    let mut c = Client::open(&h);
    c.snapshot();
    let approve = json!({"job": id, "action": "approve", "overrides": film_answer(900001)});
    assert_eq!(
        c.err("review_action", approve.clone()),
        "TMDb did not answer (no answer within 10 s), so movie 900001 could not be checked; nothing was changed"
    );
    assert_unchanged(&h, &id, &transitions, &files);
    h.http().answer(&film_url(900001), 200, &synthetic_record(&h));
    c.ok("review_action", approve);
    filed(&h, &id);
    assert_eq!(film_folder(&h), [PLAIN]);
}

/// Review Focus 2: an ID TMDb does not have is refused with sentence 18's second form.
#[test]
fn an_identity_tmdb_does_not_have_is_refused() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, transitions, files) = held_with_no_identity(&h);
    h.http().answer(&film_url(900001), 404, b"");
    let mut c = Client::open(&h);
    c.snapshot();
    let approve = json!({"job": id, "action": "approve", "overrides": film_answer(900001)});
    assert_eq!(c.err("review_action", approve), "TMDb has no movie 900001; nothing was changed");
    assert_unchanged(&h, &id, &transitions, &files);
}

/// Review Focus 2: with no token TMDb is not asked, and the answer is refused naming the missing token.
#[test]
fn an_identity_answer_without_a_token_is_refused() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, transitions, files) = held_with_no_identity(&h);
    h.secrets().forget("tmdb_token");
    let mut c = Client::open(&h);
    c.snapshot();
    let approve = json!({"job": id, "action": "approve", "overrides": film_answer(900001)});
    assert_eq!(
        c.err("review_action", approve),
        "TMDb did not answer (no tmdb_token is set), so movie 900001 could not be checked; nothing was changed"
    );
    assert!(!asked(&h, &film_url(900001)), "TMDb is not asked");
    assert_unchanged(&h, &id, &transitions, &files);
}

/// T43-R13 (phase 4 pull request 3, Task 7; it replaces sentence 17, which refused a TV identity on the owner thread):
/// a TV identity is taken now, so the engine asks TMDb for the show before the approval is taken. An identity alone
/// leaves the titles with no episode number (sentence 24), so the answer gives each one. TMDb has no such show, so the
/// approval is refused with sentence 18 and nothing is changed.
#[test]
fn a_tv_identity_is_fetched_before_the_approval_is_taken() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, transitions, files) = held_with_no_identity(&h);
    let url = lazymkv_clients::record_url(TmdbIdentity { kind: TmdbKind::Tv, id: 900013 });
    h.http().answer(&url, 404, b"");
    let mut c = Client::open(&h);
    c.snapshot();
    // Every title is given an episode, so the sheet's checks pass and the show is what is left to check.
    let titles: Vec<serde_json::Value> = h
        .record(&id)
        .titles
        .iter()
        .enumerate()
        .map(|(at, title)| json!({"title": title.scan_title, "role": "episodes", "season": 1, "episodes": [at + 1]}))
        .collect();
    let show = json!({"identity": {"kind": "tv", "id": 900013}, "titles": titles});
    assert_eq!(
        c.err("review_action", json!({"job": id, "action": "approve", "overrides": show})),
        "TMDb has no tv 900013; nothing was changed"
    );
    let shows: Vec<String> =
        h.http().requests().into_iter().map(|(url, _)| url).filter(|url| url.contains("/tv/")).collect();
    assert_eq!(shows, [url]);
    assert_unchanged(&h, &id, &transitions, &files);
}

/// Sentence 21: while TMDb is asked for the first answer's film, a second `review_action` for the job is refused; once
/// TMDb answers, the first is taken and the job is filed.
#[test]
fn a_second_answer_while_tmdb_is_asked_is_refused() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, _, _) = held_with_no_identity(&h);
    let gate = h.http().gate(&film_url(900001));
    h.http().answer(&film_url(900001), 200, &synthetic_record(&h));
    let mut first = Client::open(&h);
    first.snapshot();
    let sent = first.send("review_action", json!({"job": id, "action": "approve", "overrides": film_answer(900001)}));
    h.wait("TMDb asked for the film", |h| asked(h, &film_url(900001)));
    let mut second = Client::open(&h);
    second.snapshot();
    let refusal = format!("job {id} is already being answered");
    assert_eq!(second.err("review_action", json!({"job": id, "action": "approve"})), refusal);
    let again = json!({"job": id, "action": "approve", "overrides": film_answer(900001)});
    assert_eq!(second.err("review_action", again), refusal);
    assert!(!h.job_dir(&id).join("tmdb-record.json").exists(), "nothing is saved while TMDb is asked");
    gate.open();
    match first.reply_to(sent).1 {
        lazymkv_core::ipc::Reply::Ok { .. } => {}
        other => panic!("the first answer: {other:?}"),
    }
    filed(&h, &id);
    assert_eq!(film_folder(&h), [PLAIN]);
}

/// A job discarded while TMDb is asked takes no answer: the request is refused once TMDb answers, and neither of the
/// record's files nor the answers are written.
#[test]
fn a_job_discarded_while_tmdb_is_asked_takes_no_answer() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, _, _) = held_with_no_identity(&h);
    let gate = h.http().gate(&film_url(900001));
    h.http().answer(&film_url(900001), 200, &synthetic_record(&h));
    let mut first = Client::open(&h);
    first.snapshot();
    let sent = first.send("review_action", json!({"job": id, "action": "approve", "overrides": film_answer(900001)}));
    h.wait("TMDb asked for the film", |h| asked(h, &film_url(900001)));
    let mut second = Client::open(&h);
    second.snapshot();
    assert_eq!(second.ok("discard", json!({"job": id})), serde_json::Value::Null);
    h.wait("the job discarded", |h| h.state_of(&id) == "Discarded");
    gate.open();
    match first.reply_to(sent).1 {
        lazymkv_core::ipc::Reply::Error { message, .. } => {
            assert_eq!(message, format!("job {id} is Discarded, not held at the disposition gate"))
        }
        other => panic!("the first answer: {other:?}"),
    }
    h.settle();
    for name in ["tmdb.json", "tmdb-record.json", "review.json"] {
        assert!(!h.job_dir(&id).join(name).exists(), "{name} is not written");
    }
    assert_eq!(h.state_of(&id), "Discarded");
}

/// Review Focus 3: the engine stops after the identity answer is taken (its record and answers saved, ReviewApproved
/// persisted) and before the Decide persists; after the restart the plan is made again from the saved record and
/// answers, and the job is filed under its new identity.
#[test]
fn a_restart_after_the_answer_files_the_job_under_its_new_identity() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"]);
    let (id, _, _) = held_with_no_identity(&h);
    h.http().answer(&film_url(900001), 200, &synthetic_record(&h));
    let refused = id.clone();
    h.refuse_persists(move |record, transition| {
        record.id == refused
            && (matches!(transition.event, Some(Event::DecisionDone { .. }))
                || matches!(transition.new, State::Failed { .. }))
    });
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_answer(900001)}));
    let kept = format!("{id}: keeps its persisted state Decided until a restart resumes it");
    h.wait("the approved job kept in Decided", |h| h.engine_log().contains(&kept));
    h.settle();
    assert!(matches!(h.record(&id).state, State::Decided { approved: Some(_) }), "{:?}", h.record(&id).state);
    assert_eq!(saved_record(&h, &id), (900001, "Synthetic Movie".to_string()));
    assert!(h.job_dir(&id).join("review.json").is_file());
    assert!(film_folder(&h).is_empty());
    drop(c);
    h.allow_persists();
    h.restart();
    filed(&h, &id);
    let restarted = h.transitions(&id).into_iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. })));
    assert!(restarted.is_some(), "an EngineRestart line");
    assert_eq!(film_folder(&h), [PLAIN]);
    assert_eq!(plan_of(&h, &id).identity.step, IdentityStep::Reviewed);
}

/// T34-R11 and R12: of two plausible films the sheet lists both, and the word `2` picks the second, a film of 1961,
/// whose record is fetched and under which the job is filed.
#[test]
fn a_job_with_two_plausible_films_is_given_the_second_and_filed() {
    let h = harness(&["movie-direct", "movie-direct-two-films"]);
    let id = held(&h, "movie-direct");
    h.http().answer(&film_url(900002), 200, &made_up_record(900002, "Synthetic Movie", 1961));
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document");
    let film = |id, year| {
        let (kind, title) = (TmdbKind::Movie, "Synthetic Movie".to_string());
        IdentityCandidate { kind, id, title, year, last_filed: false, by_label: false }
    };
    assert_eq!(doc.identity.candidates, [film(900001, Some(2001)), film(900002, Some(1961))]);
    let words = [(lazymkv_core::review_doc::IDENTITY_ID.to_string(), "2".to_string())];
    let answers = lazymkv_core::review_doc::answers_of(&doc, &words).unwrap_or_else(|message| panic!("{message}"));
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    assert_eq!(overrides["identity"], json!({"kind": "movie", "id": 900002}));
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    filed(&h, &id);
    let folder = h.library().join("Synthetic Movie (1961) {tmdb-900002}");
    let file = folder.join("Synthetic Movie (1961) {tmdb-900002} - 1080p.mkv");
    assert!(file.is_file(), "{}: {:?}", file.display(), fs::read_dir(h.library()).map(|d| d.count()));
    assert!(film_folder(&h).is_empty());
    assert_eq!(saved_record(&h, &id), (900002, "Synthetic Movie".to_string()));
}

/// T34-R11 (a fix-after, T33-E19): a filed job's identity is changed while a second job holds the file-phase slot. The
/// record is fetched and checked at once, but written only at the slot's grant: while the job waits, its
/// `tmdb-record.json` is still the first film's. Once filed again, its file is in the new film's folder and the earlier
/// file is gone.
#[test]
fn a_filed_jobs_identity_is_changed_and_its_file_moves() {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let fake = Path::new(env!("CARGO_BIN_EXE_fake-tool"));
    let h = Harness::new(fake, &["movie-direct", "movie-direct-two-subs"], settings);
    let id = common::filed_with_both_subtitles(&h);
    let earlier = h.library().join(common::FINAL);
    assert!(earlier.is_file());
    assert_eq!(saved_record(&h, &id), (900001, "Synthetic Movie".to_string()));
    h.http().answer(&film_url(900003), 200, &made_up_record(900003, "Another Made Up Film", 1999));
    let (hold, _) = common::second_rip_holds_the_slot(&h, &id);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": film_answer(900003)}));
    assert!(asked(&h, &film_url(900003)), "the record was fetched before the answer");
    h.settle();
    assert_eq!(saved_record(&h, &id), (900001, "Synthetic Movie".to_string()), "nothing is written while it waits");
    assert_eq!(h.state_of(&id), "Filed");
    hold.release();
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    let moved = h.library().join("Another Made Up Film (1999) {tmdb-900003}");
    let moved = moved.join("Another Made Up Film (1999) {tmdb-900003} - 1080p.mkv");
    assert!(moved.is_file(), "{}", moved.display());
    assert!(!earlier.exists(), "{}", earlier.display());
    assert_eq!(saved_record(&h, &id), (900003, "Another Made Up Film".to_string()));
    let in_library = title(&h.record(&id), &h.record(&id).titles[0].key).in_library.clone().unwrap();
    assert_eq!(Path::new(&in_library.path), moved);
}

/// The collision items of `doc`, over every title.
fn collision_items(doc: &ReviewDoc) -> Vec<lazymkv_core::review_doc::Item> {
    let items = doc.titles.iter().flat_map(|shown| &shown.items);
    items.filter(|item| item.kind == ItemKind::Collision).cloned().collect()
}

/// T33-R16 (T32-E23's case): two editions are assigned, and a file appears at the cut's final path while the cut is
/// remuxed. The film is filed first and the job is held at filing for the cut alone. Answered keep_both, the job's
/// next filing meets the film's file as its own and replaces it, and files the cut under a copy label.
#[test]
fn a_two_title_job_held_at_filing_meets_its_own_first_file() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let extended = in_film_folder(&h, EXTENDED);
    let late = extended.clone();
    h.on_spawn(&["--gui-mode", "-o", "t01-00801"], move || {
        fs::create_dir_all(late.parent().unwrap()).unwrap();
        fs::write(&late, b"the owner's own cut").unwrap();
    });
    let id = approved(&h, film_and_cut());
    h.wait("the job held again", |h| review_reasons(h, &id).len() == 2);
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    let collided = h.transitions(&id).into_iter().filter_map(|line| line.event).filter_map(|event| match event {
        Event::FileCollided { reasons } => Some(reasons),
        _ => None,
    });
    let collided: Vec<Vec<ReviewReason>> = collided.collect();
    assert_eq!(collided.len(), 1, "{collided:?}");
    assert!(collided[0].contains(&ReviewReason::PathCollision), "{collided:?}");
    // The film was filed before the cut met the file.
    let theatrical = in_film_folder(&h, THEATRICAL);
    assert_eq!(film_folder(&h), [EXTENDED, THEATRICAL]);
    assert_eq!(Path::new(&in_library(&h, &id, "t00-00800").path), theatrical);
    assert_eq!(title(&h.record(&id), "t01-00801").in_library, None, "the cut is not filed");
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document");
    let collisions = collision_items(&doc);
    assert_eq!(collisions.len(), 1, "{:?}", doc.titles);
    assert_eq!(collisions[0].path.as_deref(), Some(extended.display().to_string().as_str()), "{:?}", collisions[0]);
    let cut = doc.titles.iter().find(|shown| shown.items.iter().any(|item| item.kind == ItemKind::Collision));
    assert_eq!(cut.map(|shown| shown.key.as_str()), Some("t01-00801"));
    let words = [(collisions[0].id.clone(), "keep_both".to_string())];
    let answers = lazymkv_core::review_doc::answers_of(&doc, &words).unwrap_or_else(|message| panic!("{message}"));
    rivals_mkvmerge(&h, None);
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    filed(&h, &id);
    h.settle();
    let copy = "Synthetic Movie (2001) {tmdb-900001} - 1080p 2 Extended Cut.mkv";
    assert_eq!(film_folder(&h), [copy, EXTENDED, THEATRICAL]);
    assert_eq!(fs::read(&extended).unwrap(), b"the owner's own cut");
    assert_eq!(fs::read(&theatrical).unwrap(), refiled("t00-00800"));
    assert_eq!(fs::read(in_film_folder(&h, copy)).unwrap(), refiled("t01-00801"));
    assert_eq!(Path::new(&in_library(&h, &id, "t01-00801").path), in_film_folder(&h, copy));
    let line = format!("t00-00800: {} held the job's earlier file, which was replaced", theatrical.display());
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    assert_eq!(review_reasons(&h, &id).len(), 2, "the job was held twice, and not again");
}

/// A second fix-after renames the cut: the file with the new name is there, the one with the old name is gone, and
/// the film's file stays where it was. A re-filing remuxes every wanted title, so the film's file is the job's new
/// remux, put in place of its own earlier file at the same path; it is not moved, deleted or copy-labelled.
#[test]
fn a_second_fix_after_renames_a_cut_and_moves_its_file() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = approved(&h, film_and_cut());
    filed(&h, &id);
    assert_two_editions(&h, &id);
    let theatrical = in_film_folder(&h, THEATRICAL);
    assert_eq!(Path::new(&in_library(&h, &id, "t00-00800").path), theatrical);
    let renamed =
        json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "cut", "edition": "Final Cut"}]});
    refinalised(&h, &id, renamed);
    h.settle();
    let final_cut = "Synthetic Movie (2001) {tmdb-900001} - 1080p Final Cut.mkv";
    assert_eq!(film_folder(&h), [final_cut, THEATRICAL]);
    assert!(!in_film_folder(&h, EXTENDED).exists());
    assert_eq!(fs::read(in_film_folder(&h, final_cut)).unwrap(), refiled("t01-00801"));
    assert_eq!(Path::new(&in_library(&h, &id, "t01-00801").path), in_film_folder(&h, final_cut));
    assert_eq!(Path::new(&in_library(&h, &id, "t00-00800").path), theatrical, "the film keeps its path");
    assert_eq!(fs::read(&theatrical).unwrap(), refiled("t00-00800"));
    let line = format!("t00-00800: {} held the job's earlier file, which was replaced", theatrical.display());
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    let (old_name, new_name) = (in_film_folder(&h, EXTENDED), in_film_folder(&h, final_cut));
    let (old_name, new_name) = (old_name.display(), new_name.display());
    let line = format!("t01-00801: deleted the job's earlier file {old_name}; the title is now filed as {new_name}");
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    assert!(!notes(&h, &id).contains(&Note::OldFileKept), "{:?}", h.record(&id).notes);
}

/// Reads the job's state.json, lets `edit` change the record, and writes it back, as a stopped engine left it.
fn edit_record(h: &Harness, id: &str, edit: impl FnOnce(&mut JobRecord)) {
    let path = h.job_dir(id).join("state.json");
    let mut record: JobRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    edit(&mut record);
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
}

/// The title `key` of `record`, to change.
fn title_mut<'a>(record: &'a mut JobRecord, key: &str) -> &'a mut lazymkv_core::record::TitleRecord {
    record.titles.iter_mut().find(|title| title.key == key).unwrap_or_else(|| panic!("no title {key}"))
}

/// The whole-branch review's B1: a wanted title with no decision fails File before anything in the library is
/// touched. The engine stops with both rivals remuxed, state.json is set to Verified and title 1's decision is taken
/// away; after the restart File fails naming the title, the film's folder is empty, and title 0's partial file is still
/// there, not renamed.
#[test]
fn a_wanted_title_without_a_decision_fails_file_before_the_library_is_touched() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    rivals_mkvmerge(&h, None);
    h.refuse_persists(|_, transition| {
        transition.event == Some(Event::FileVerified) || matches!(transition.new, State::Failed { .. })
    });
    let id = approved(&h, film_and_cut());
    let kept = format!("{id}: keeps its persisted state Remuxing until a restart resumes it");
    h.wait("FileVerified kept", |h| h.engine_log().contains(&kept));
    h.settle();
    h.run_until("Remuxing");
    edit_record(&h, &id, |record| {
        record.state = State::Verified;
        title_mut(record, "t01-00801").decision = None;
    });
    h.allow_persists();
    h.restart();
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Verified) });
    assert_eq!(record.message.as_deref(), Some("t01-00801 has no decision"));
    assert!(film_folder(&h).is_empty(), "{:?}", film_folder(&h));
    let partial = h.library().join(".lazymkv-partial").join(format!("{id}-t00-00800.mkv.partial"));
    assert_eq!(fs::read(&partial).unwrap(), refiled("t00-00800"));
}

/// The whole-branch review's B4: a title filed before `in_library` existed has `filed` and no `in_library`. A fix-after
/// cannot show it, since ReFinalise takes `in_library` from `filed` (T33-R4), so the job is set back to held at the
/// gate, as an earlier version's hold after filing the cut would leave it, and approved with the cut not wanted. The
/// cut's file stays byte for byte, job.log names the path that was left, and its `filed` is cleared, with no note.
#[test]
fn a_title_filed_before_in_library_existed_keeps_its_file_and_job_log_names_it() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = approved(&h, film_and_cut());
    filed(&h, &id);
    h.settle();
    let cut = title(&h.record(&id), "t01-00801").filed.clone().expect("the cut was filed").path;
    let bytes = fs::read(&cut).unwrap();
    h.run_until("Filed");
    edit_record(&h, &id, |record| {
        record.state = State::NeedsReview { held: Held::DispositionGate };
        title_mut(record, "t01-00801").in_library = None;
    });
    h.restart();
    rivals_mkvmerge(&h, None);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_and_not_wanted()}));
    filed(&h, &id);
    h.settle();
    assert_eq!(fs::read(&cut).unwrap_or_else(|error| panic!("{error}: {}", job_log(&h, &id))), bytes);
    let line = format!(
        "t01-00801: the title is no longer wanted; its filed file {cut} was left where it is: it was filed by an \
         earlier version, whose record cannot show it is still the job's own"
    );
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    let record = h.record(&id);
    let second = title(&record, "t01-00801");
    assert_eq!((&second.filed, &second.in_library), (&None, &None));
    assert!(!notes(&h, &id).contains(&Note::OldFileKept), "{:?}", record.notes);
}

/// The sorted file names of the library folder `name`.
fn library_folder(h: &Harness, name: &str) -> Vec<String> {
    names_in(&h.library().join(name))
}

/// The sorted names of the files and folders in `dir`.
fn names_in(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display()));
    let names = entries.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned());
    let mut names: Vec<String> = names.collect();
    names.sort();
    names
}

/// The whole-branch review's D1: one approval gives the identity and the titles' roles together. TMDb is asked for the
/// answered film's record at run time, the two editions are filed in that film's folder, and the job folder's
/// `tmdb-record.json` and `review.json` name the answered film, `review.json` with the roles.
#[test]
fn an_identity_and_title_roles_in_one_answer_file_two_editions_of_the_answered_film() {
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let id = held(&h, "movie-direct");
    h.http().answer(&film_url(900003), 200, &made_up_record(900003, "Another Made Up Film", 1999));
    let mut overrides = film_and_cut();
    overrides["identity"] = json!({"kind": "movie", "id": 900003});
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    filed(&h, &id);
    assert!(asked(&h, &film_url(900003)));
    let folder = "Another Made Up Film (1999) {tmdb-900003}";
    assert_eq!(
        library_folder(&h, folder),
        [
            "Another Made Up Film (1999) {tmdb-900003} - 1080p Extended Cut.mkv",
            "Another Made Up Film (1999) {tmdb-900003} - 1080p Theatrical Cut.mkv",
        ]
    );
    assert!(film_folder(&h).is_empty(), "{:?}", film_folder(&h));
    assert_eq!(saved_record(&h, &id), (900003, "Another Made Up Film".to_string()));
    let answers = job_json(&h, &id, "review.json")["overrides"].clone();
    assert_eq!(answers["identity"], json!({"kind": "movie", "id": 900003}), "{answers}");
    assert_eq!(answers["titles"], film_and_cut()["titles"], "{answers}");
}

/// Files the rivals as the film and a cut, then sends the fix-after that leaves the cut not wanted. With `answered`
/// set, the library root answers `reach` that many times during the fix-after and does not answer after them. The
/// job's ID, the cut's path and bytes, and how many times the fix-after asked `reach` of the library root.
fn cut_dropped(h: &Harness, answered: Option<usize>) -> (String, String, Vec<u8>, usize) {
    let id = approved(h, film_and_cut());
    filed(h, &id);
    h.settle();
    let cut = in_library(h, &id, "t01-00801").path;
    let bytes = fs::read(&cut).unwrap();
    let root = h.library().to_str().unwrap().to_string();
    let before = h.shares().reaches(&root);
    if let Some(calls) = answered {
        h.shares().set_reach_after(&root, calls, Reach::Unreachable("cable out".into()));
    }
    refinalised(h, &id, film_and_not_wanted());
    h.settle();
    (id, cut, bytes, h.shares().reaches(&root) - before)
}

/// The whole-branch review's D2: during a fix-after's File the library root of the title no longer wanted stops
/// answering. A twin run counts the fix-after's `reach` calls of the root; the last two are the settle of the title
/// not wanted, its filed file and then its partial file. Its file stays byte for byte, the note old_file_kept carries
/// sentence 23's second form with the root's sentence, the partial file is not checked, `filed` and `in_library` are
/// cleared (T34-E16), and the job is filed.
#[test]
fn a_title_no_longer_wanted_whose_library_root_does_not_answer_keeps_its_file() {
    let twin = harness(&["movie-direct", "movie-direct-rivals"]);
    let (_, _, _, calls) = cut_dropped(&twin, None);
    assert!(calls >= 2, "{calls}");
    let h = harness(&["movie-direct", "movie-direct-rivals"]);
    let (id, cut, bytes, _) = cut_dropped(&h, Some(calls - 2));
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(fs::read(&cut).unwrap(), bytes);
    let root = h.library().display().to_string();
    let unanswered = format!("the library share holding {root} does not answer (cable out)");
    let sentence =
        format!("t01-00801: the title is no longer wanted; its filed file {cut} was left where it is: {unanswered}");
    assert_eq!(logged(&h, &id, &sentence), 1, "{}", job_log(&h, &id));
    let record = h.record(&id);
    let kept: Vec<&str> = record
        .notes
        .iter()
        .filter(|noted| noted.note == Note::OldFileKept)
        .map(|noted| noted.detail.as_str())
        .collect();
    assert_eq!(kept, [sentence.as_str()]);
    let partial = h.library().join(".lazymkv-partial").join(format!("{id}-t01-00801.mkv.partial"));
    let line = format!("t01-00801: {unanswered}; its partial file {} was not checked or deleted", partial.display());
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    let second = title(&record, "t01-00801");
    assert_eq!((&second.filed, &second.in_library), (&None, &None));
}

/// `movie-direct-three-alike` over `movie-direct`: three titles of 1:57:10, 1:58:10 and 1:59:10 with segment maps of
/// their own, three episode-length groups within 15% of each other, so structure alone says TV; each lasts within 3%
/// of the film's 119 minutes on TMDb, the one plausible result of the name's search.
const THREE_ALIKE: [&str; 2] = ["movie-direct", "movie-direct-three-alike"];

/// The three alike titles' keys, in title order.
const ALIKE_KEYS: [&str; 3] = ["t00-00800", "t01-00801", "t02-00802"];

/// The answers that make title 1 of the three alike the film and leave titles 0 and 2 not wanted.
fn second_is_the_film() -> serde_json::Value {
    json!({"titles": [{"title": 0, "role": "ignored"}, {"title": 1, "role": "feature"},
                      {"title": 2, "role": "ignored"}]})
}

/// A harness with a Shows folder over `scenarios`.
fn with_shows(scenarios: &[&str]) -> Harness {
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, json!({}))
}

/// The three alike titles answered with `overrides` and filed: the film's plain file is the only file under the
/// Movies folder (its folder for partial files left empty), and the Shows folder holds nothing.
fn filed_as_the_one_film(h: &Harness, id: &str, overrides: serde_json::Value) {
    let mut c = Client::open(h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    filed(h, id);
    assert_eq!(names_in(h.library()), [".lazymkv-partial", "Synthetic Movie (2001) {tmdb-900001}"]);
    assert_eq!(names_in(&h.library().join(".lazymkv-partial")), Vec::<String>::new());
    assert_eq!(film_folder(h), [PLAIN]);
    assert_eq!(names_in(&h.shows()), Vec::<String>::new());
}

/// Phase 4 design part 10 (T44-R9 to R13): three alike titles that structure takes for TV, each fitting the one TMDb
/// match, a film. The plan is the match's film (`tmdb_match`), held at 0.60 with `title_ambiguous` since structure
/// would have said TV, and all three titles are ripped. The sheet is a film's: each title shows its difference from
/// TMDb's 119 minutes and none is proposed, since all three fit. The approval naming title 1 the film and the others
/// not wanted files one film under the Movies folder and nothing under the Shows folder.
#[test]
fn three_alike_titles_that_fit_one_film_are_planned_as_the_film_held_and_filed() {
    let h = with_shows(&THREE_ALIKE);
    let id = held(&h, "movie-direct");
    let plan = plan_of(&h, &id);
    assert_eq!((plan.kind, plan.kind_source, plan.mode), (Kind::Movie, KindSource::TmdbMatch, Mode::Direct));
    assert_eq!((plan.evidence.kind_match_fit, plan.evidence.kind_lookup_pending), (true, false));
    assert_eq!(plan.title_confidence, 0.60);
    assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
    assert_eq!(keys(&plan), ALIKE_KEYS);
    for (key, file) in ALIKE_KEYS.into_iter().zip(["title_t00.mkv", "title_t01.mkv", "title_t02.mkv"]) {
        assert!(ripped(&h, &id, key, file), "{key} is on staging");
    }
    assert_eq!(rips(&h), 3, "the disc is ripped three times, once per title");
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::TitleAmbiguous), "{reasons:?}");
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document");
    assert!(!doc.tv, "a film's sheet");
    let item = |key: &str| {
        let shown = doc.titles.iter().find(|shown| shown.key == key).unwrap_or_else(|| panic!("{key}: {doc:?}"));
        let item = shown.items.iter().find(|item| item.kind == ItemKind::Title).expect("a title item");
        (item.proposed.clone(), item.tmdb_diff.clone())
    };
    let diff = |minutes| Some(TmdbDiff { minutes, tmdb_minutes: 119 });
    assert_eq!(item("t00-00800"), (None, diff(-2)));
    assert_eq!(item("t01-00801"), (None, diff(-1)));
    assert_eq!(item("t02-00802"), (None, diff(0)));
    filed_as_the_one_film(&h, &id, second_is_the_film());
    assert_eq!(review_reasons(&h, &id).len(), 1, "the job was held once");
}

/// Phase 4 design parts 10 and 8.4 (T44-R12, Z4-33): the same disc, with TMDb's record of the film late at plan time
/// (`movie-direct-record-late`), cannot read the match: the plan is TV by structure with the mark of a pending
/// lookup, and the job is held with `tv_unmapped`. Its sheet is the film's, the plan's identity (T43-R6), with each
/// title's difference from TMDb's running time and no proposal. Answered as a film, title 1 the film and the others
/// not wanted, it files the same film as the first test, and the plan made again is the owner's film with neither
/// mark.
#[test]
fn three_alike_titles_planned_while_the_record_was_late_are_answered_as_the_film() {
    let h = with_shows(&["movie-direct", "movie-direct-three-alike", "movie-direct-record-late"]);
    h.scan_waits_for_lookups(false);
    let id = held(&h, "movie-direct");
    let plan = plan_of(&h, &id);
    assert_eq!((plan.kind, plan.kind_source, plan.mode), (Kind::Tv, KindSource::Structure, Mode::Direct));
    assert_eq!((plan.evidence.kind_lookup_pending, plan.evidence.kind_match_fit), (true, false));
    assert_eq!(keys(&plan), ALIKE_KEYS);
    assert_eq!(rips(&h), 3, "the disc is ripped three times, once per title");
    let reasons = held_once_for(&h, &id);
    assert!(reasons.contains(&ReviewReason::TvUnmapped), "{reasons:?}");
    // The held job's sheet is the film's although the plan is TV: the plan's identity is the film, the name's search
    // result, and a sheet's kind is its identity's (T43-R6). Asked again for the film, it is the same film's sheet
    // (design part 8.4 with part 9): each title, standing as an episode, shows its difference from TMDb's 119 minutes
    // and none is proposed, since all three fit.
    let mut c = Client::open(&h);
    c.snapshot();
    let film = json!({"job": id, "identity": {"kind": "movie", "id": 900001}});
    for asked in [json!({"job": id}), film] {
        let doc: ReviewDoc = serde_json::from_value(c.ok("review", asked)).expect("a review document");
        assert!(!doc.tv && doc.show.is_none(), "a film's sheet: {doc:?}");
        let item = |key: &str| {
            let shown = doc.titles.iter().find(|shown| shown.key == key).unwrap_or_else(|| panic!("{key}: {doc:?}"));
            let item = shown.items.iter().find(|item| item.kind == ItemKind::Title).expect("a title item");
            (item.stands.clone(), item.proposed.clone(), item.tmdb_diff.clone())
        };
        let diff = |minutes| Some(TmdbDiff { minutes, tmdb_minutes: 119 });
        let episode = || "episode".to_string();
        assert_eq!(item("t00-00800"), (episode(), None, diff(-2)));
        assert_eq!(item("t01-00801"), (episode(), None, diff(-1)));
        assert_eq!(item("t02-00802"), (episode(), None, diff(0)));
    }
    drop(c);
    let mut answers = second_is_the_film();
    answers["identity"] = json!({"kind": "movie", "id": 900001});
    filed_as_the_one_film(&h, &id, answers);
    // The plan made again takes the owner's kind (T44-R12: the mark is for a plan whose owner gave no kind).
    let again = plan_of(&h, &id);
    assert_eq!((again.kind, again.kind_source), (Kind::Movie, KindSource::Owner));
    assert_eq!((again.evidence.kind_lookup_pending, again.evidence.kind_match_fit), (false, false));
}

/// FM-9: the review sheet's subtitle lines are read for a title whose header `ffprobe` wrote. The files are swapped
/// while the engine is stopped.
#[test]
fn the_sheet_has_the_subtitle_lines_of_a_title_with_ffprobes_header() {
    let settings = json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1});
    let scenarios = ["movie-direct", "movie-direct-two-subs"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    // A file at the final path holds the job once its subtitles are read.
    let target = h.library().join(common::FINAL);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"owner's").unwrap();
    h.insert("tok0", "movie-direct");
    h.run_until("NeedsReview");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    common::swap_header(&h, &id, "t00-00800");
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document");
    let items: Vec<_> = doc.titles[0].items.iter().filter(|item| item.kind == ItemKind::Subtitle).collect();
    assert_eq!(items.len(), 2, "{doc:?}");
    for item in items {
        let item = serde_json::to_value(item).unwrap();
        let kinds: Vec<&str> =
            item["evidence"].as_array().unwrap().iter().filter_map(|e| e["kind"].as_str()).collect();
        assert!(kinds.contains(&"lines") && !kinds.contains(&"unread"), "{item}");
    }
}
