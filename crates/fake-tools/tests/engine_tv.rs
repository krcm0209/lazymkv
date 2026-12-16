//! Whole TV jobs on stand-in tools (phase 4 design, parts 6, 7.1 and 14 item 2): a disc TheDiscDB maps files its
//! episodes under the Shows folder (`tv_root`) with no command from the owner.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::Client;
use lazymkv_clients::{record_url, season_url};
use lazymkv_core::ipc::Reply;
use lazymkv_core::job::{Event, NotifyEvent};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::lookup::IdentityStep;
use lazymkv_core::plan::tv::{AssignedEpisode, SeasonSession};
use lazymkv_core::plan::{Kind, KindSource, Plan, PlannedRole, RECORD_CHOSEN_AGAIN};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{PointKind, ReviewDoc};
use lazymkv_dev::cmd::plan::read_sessions;
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::{ci_factor, Harness};
use serde_json::{json, Value};

/// The disc every scenario here is laid over: `movie-direct`'s name, whose volume the harness builds from the merged
/// `disc.json` (here `tv-mapped-season`'s own).
const DISC: &str = "movie-direct";
/// The show folder, the season folder and the stem of every file of `tv-mapped-season` (all made up).
const SHOW: &str = "Stand-in Show (2011) {tmdb-900201}";
const SEASON: &str = "Season 01";
const STEM: &str = "Stand-in Show (2011)";
/// The plan's wanted titles: the three episode titles, not the play-all (`00800`) or the extra (`00810`).
const EPISODE_KEYS: [&str; 3] = ["t00-00801", "t01-00802", "t02-00803"];

/// A harness with a Shows folder set as `tv_root`, over `movie-direct` and then `scenarios`.
fn with_shows(scenarios: &[&str], settings: Value) -> Harness {
    let mut all = vec!["movie-direct"];
    all.extend_from_slice(scenarios);
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, settings)
}

/// The first job of `disc`, in any drive.
fn job_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Inserts `disc` in tok0, waits until its job ends (Filed, NeedsReview or Failed) and settles: the job's ID.
fn run_job(h: &Harness, disc: &str) -> String {
    h.insert("tok0", disc);
    let id = job_of(h, disc);
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    id
}

fn plan_of(h: &Harness, id: &str) -> Plan {
    h.record(id).plan.unwrap_or_else(|| panic!("job {id} has no plan"))
}

/// The keys of the plan's wanted titles, in plan order.
fn wanted(plan: &Plan) -> Vec<&str> {
    plan.titles.iter().filter(|title| title.role != PlannedRole::NotWanted).map(|title| title.key.as_str()).collect()
}

/// The title folder of every rip the stand-in `makemkvcon` was asked for, in order: the name of its last argument,
/// `<staging>/<job>/rip/<key>`, which is the planned title's key.
fn ripped_keys(h: &Harness) -> Vec<String> {
    let rips = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "mkv"));
    let folder = |args: &[String]| Path::new(args.last()?).file_name()?.to_str().map(str::to_string);
    rips.map(|spawn| folder(&spawn.args).unwrap_or_else(|| spawn.args.join(" "))).collect()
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
                found.insert(path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/"));
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(dir, dir, &mut found);
    found
}

/// `<show>/Season 01/<stem> - <code> - <name>.mkv` of `tv-mapped-season`.
fn episode_file(code: &str, name: &str) -> String {
    format!("{SHOW}/{SEASON}/{STEM} - {code} - {name}.mkv")
}

/// Design part 14 item 2: a disc TheDiscDB maps is planned as TV with its three episode titles only, ripped, and
/// filed under the Shows folder with no request from the owner; nothing is written under the Movies folder.
#[test]
fn a_mapped_tv_disc_files_its_episodes_with_no_command() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let plan = plan_of(&h, &id);
    assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Discdb));
    assert_eq!(wanted(&plan), EPISODE_KEYS);
    assert_eq!(ripped_keys(&h), EPISODE_KEYS);
    let filed: BTreeSet<String> = [
        episode_file("S01E01", "First"),
        episode_file("S01E02-E03", "Second and Third"),
        episode_file("S01E04", "Fourth"),
    ]
    .into();
    assert_eq!(files_under(&h.shows()), filed);
    assert!(files_under(&h.shows().join(".lazymkv-partial")).is_empty());
    let movies: Vec<_> = fs::read_dir(h.library()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert!(movies.is_empty(), "the Movies folder holds {movies:?}");
    let sent: Vec<NotifyEvent> =
        h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id.as_str())).map(|n| n.event).collect();
    assert_eq!(sent, [NotifyEvent::DiscDone, NotifyEvent::Filed]);
}

/// T42-R18 (Z4-24): the `filed` notification of a TV job and the `history` row name the show and the episodes.
#[test]
fn the_filed_notification_and_history_name_the_show_and_the_episodes() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let record = h.record(&id);
    let first = record.titles.iter().find_map(|title| title.filed.as_ref()).expect("a filed title").path.clone();
    let show_folder = Path::new(&first).parent().and_then(Path::parent).expect("the show folder").to_path_buf();
    assert!(show_folder.ends_with(SHOW), "{show_folder:?}");
    let sent = h.notifications();
    let filed: Vec<_> = sent
        .iter()
        .filter(|n| n.job_id.as_deref() == Some(id.as_str()) && n.event == NotifyEvent::Filed)
        .collect();
    assert_eq!(filed.len(), 1, "{sent:?}");
    assert_eq!(
        filed[0].message,
        format!(
            "filed Stand-in Show (2011), season 1, episodes 1 to 4 as 3 files under {}",
            show_folder.display()
        )
    );
    assert_eq!(filed[0].title.as_deref(), Some("Stand-in Show"));
    let mut c = Client::open(&h);
    c.snapshot();
    let history = c.ok("history", json!({}));
    let row = history.as_array().unwrap().iter().find(|row| row["id"] == id.as_str()).expect("the job's row");
    assert_eq!(row["episodes"], "Stand-in Show (2011), season 1, episodes 1 to 4");
    assert_eq!(row["title"], "Stand-in Show");
}

/// Every URL the whole TV job asks has a recorded answer: the scenario is complete.
#[test]
fn the_whole_tv_job_runs_with_no_unrecorded_url() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}

/// T42-R19: `answer_disc` gives a synthetic disc its own TheDiscDB answer, so the season's second disc is mapped and
/// files its own episodes (here with no first disc and no session).
#[test]
fn a_disc_answered_through_answer_disc_files_its_own_episodes() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d2.json")).unwrap();
    h.answer_disc("standin-second", &body);
    let id = run_job(&h, "standin-second");
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let filed: BTreeSet<String> = [
        episode_file("S01E05", "Fifth"),
        episode_file("S01E06-E07", "Sixth and Seventh"),
        episode_file("S01E08", "Eighth"),
    ]
    .into();
    assert_eq!(files_under(&h.shows()), filed);
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}

/// The reasons of each `needs_review` notification of `id`, in order.
fn review_reasons(h: &Harness, id: &str) -> Vec<Vec<ReviewReason>> {
    let sent = h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id));
    sent.filter_map(|n| match n.event {
        NotifyEvent::NeedsReview { reasons } => Some(reasons),
        _ => None,
    })
    .collect()
}

/// The names directly under `dir`, sorted.
fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// The text of the job's `file` in its folder.
fn job_file(h: &Harness, id: &str, file: &str) -> String {
    fs::read_to_string(h.job_dir(id).join(file)).unwrap_or_else(|error| panic!("{file}: {error}"))
}

/// Whether the job decided any title: a `DecisionDone` was persisted or a title holds a decision.
fn decided(h: &Harness, id: &str) -> bool {
    let done = h.transitions(id).iter().any(|line| matches!(line.event, Some(Event::DecisionDone { .. })));
    done || h.record(id).titles.iter().any(|title| title.decision.is_some())
}

/// The start of the episodes point of a show's sheet with three ripped titles (sentence 5 of phase 4 pull request 3),
/// then sentence 1 of an `episode_unlisted` hold (T42-R2).
const UNLISTED_HEAD: &str = "Episodes: 3 titles are long enough to be episodes. TheDiscDB gives an episode number \
                             that TMDb's season does not list.";
/// Sentence 2 of `tv-mapped-unlisted`: the fourth episode is not among the three the season answer lists.
const UNLISTED_LINE: &str = "t02-00803: season 1, episode 4; TMDb lists 3 episodes in season 1.";

/// Asserts the job is held for `episode_unlisted` alone, that its review document is a show's sheet whose episodes
/// point can be answered, with one episode item per title (phase 4 pull request 3, Task 4), and that nothing was filed
/// under the Shows folder.
fn assert_held_for_the_unlisted_episode(h: &Harness, id: &str) {
    assert_eq!(h.state_of(id), "NeedsReview", "{:?}", h.record(id).message);
    assert_eq!(review_reasons(h, id), [vec![ReviewReason::EpisodeUnlisted]]);
    let mut c = Client::open(h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).expect("a review document");
    assert_eq!(doc.points.len(), 1, "{:?}", doc.points);
    let point = &doc.points[0];
    assert_eq!((point.kind, point.reasons.clone()), (PointKind::Titles, vec![ReviewReason::EpisodeUnlisted]));
    let items = ["t00-00801 episode", "t01-00802 episode", "t02-00803 episode"];
    assert!(point.answerable && point.items == items, "{point:?}");
    assert!(point.sentence.starts_with(UNLISTED_HEAD), "{}", point.sentence);
    assert!(point.sentence.ends_with(UNLISTED_LINE), "{}", point.sentence);
    for name in names_in(&h.shows()) {
        assert_eq!(name, ".lazymkv-partial", "nothing is filed while the job is held");
    }
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
}

/// T42-R1, T42-R2 (design part 6, Z4-6): TMDb's season answer lists episodes 1 to 3, and TheDiscDB maps a title to
/// episode 4. The job is held for `episode_unlisted` alone; `approve` files it as it stands, under TheDiscDB's number.
#[test]
fn an_episode_tmdb_does_not_list_holds_the_job_and_approve_files_it() {
    let h = with_shows(&["tv-mapped-season", "tv-mapped-unlisted"], json!({}));
    let id = run_job(&h, DISC);
    assert_held_for_the_unlisted_episode(&h, &id);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("the job is filed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let filed = files_under(&h.shows());
    assert_eq!(filed.len(), 3, "{filed:?}");
    let fourth = format!("{SHOW}/{SEASON}/{STEM} - S01E04");
    assert!(filed.iter().any(|file| file.starts_with(&fourth)), "{filed:?}");
}

/// Question 1 (a): the season answer does not come before the rip ends, so the job waits in `AwaitingLookup` and
/// decides nothing; once TMDb answers, the job is held for `episode_unlisted`. `tv-mapped-unlisted-late` answers the
/// season with HTTP 503 until the test adds the short answer.
#[test]
fn a_season_answer_that_comes_late_is_waited_for_before_the_job_decides() {
    let h = with_shows(&["tv-mapped-season", "tv-mapped-unlisted", "tv-mapped-unlisted-late"], json!({}));
    h.insert("tok0", DISC);
    let id = job_of(&h, DISC);
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    h.settle();
    let message = h.record(&id).message.unwrap_or_default();
    assert!(message.contains("season-1"), "{message}");
    assert!(!decided(&h, &id), "nothing is decided while the season answer is missing");
    let short = fs::read(h.tools().join("tmdb-season-short.json")).unwrap();
    h.http().answer(&season_url(900201, 1), 200, &short);
    h.fire_timers();
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_held_for_the_unlisted_episode(&h, &id);
}

/// T42-R3, question 1 (a): the disc's name gives season 2 and TheDiscDB maps season 1. The first round asks season 2
/// only (TMDb answers 404); Decide's refetch asks season 1, which the plan names, before it decides; the job files.
#[test]
fn a_season_the_name_does_not_give_is_asked_for_before_decide() {
    const NAMED_S02: &str = "standin_show_s02";
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d1.json")).unwrap();
    h.answer_disc(NAMED_S02, &body);
    h.http().answer(&season_url(900201, 2), 404, b"");
    let id = run_job(&h, NAMED_S02);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let urls = h.http().requests().into_iter().map(|(url, _)| url);
    let seasons: Vec<String> = urls.filter(|url| url.contains("/season/")).collect();
    assert_eq!(seasons, [season_url(900201, 2), season_url(900201, 1)]);
    let refetched = "season 1 of the TMDb copy tmdb-record.json was fetched again";
    assert!(job_file(&h, &id, "job.log").lines().any(|line| line.ends_with(refetched)), "Decide's refetch asks it");
    let plan = plan_of(&h, &id);
    assert!(!plan.identity.lookup_pending, "no later round runs for this plan");
    let filed: BTreeSet<String> = [
        episode_file("S01E01", "First"),
        episode_file("S01E02-E03", "Second and Third"),
        episode_file("S01E04", "Fourth"),
    ]
    .into();
    assert_eq!(files_under(&h.shows()), filed);
    assert!(job_file(&h, &id, "lookup-status.txt").contains("season-1 200\nseason-2 404\n"));
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}

/// `tv-name-show-and-film`'s show and film (made up).
const SHARED_SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900301 };
const SHARED_FILM: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 900302 };

/// A harness over `tv-direct-unmapped` and `tv-name-show-and-film`. The scenario's `http.json` holds the first
/// round's answers only, so the scan waits for those; the show's record and its season are for `answer_show`.
fn show_and_film() -> Harness {
    with_shows(&["tv-direct-unmapped", "tv-name-show-and-film"], json!({}))
}

/// Records the show's record and its season 1 from the scenario's files.
fn answer_show(h: &Harness) {
    let record = fs::read(h.tools().join("tmdb-tv-answer.json")).unwrap();
    let season = fs::read(h.tools().join("tmdb-season-answer.json")).unwrap();
    h.http().answer(&record_url(SHARED_SHOW), 200, &record);
    h.http().answer(&season_url(SHARED_SHOW.id, 1), 200, &season);
}

/// The record and season URLs asked so far, in order.
fn tmdb_records_asked(h: &Harness) -> Vec<String> {
    let urls = h.http().requests().into_iter().map(|(url, _)| url);
    urls.filter(|url| url.contains("/3/movie/") || url.contains("/3/tv/")).collect()
}

/// Asserts the end of a TV disc whose name a film shares (T42-R14, T42-R15, Z4-32): held for `tv_unmapped`, its plan
/// identified as the show at step 4, the show's record saved, the film's line kept, and sentence 14 in the evidence.
fn assert_the_show_is_the_record(h: &Harness, id: &str) {
    assert_eq!(h.state_of(id), "NeedsReview", "{:?}", h.record(id).message);
    let reasons = review_reasons(h, id);
    assert!(reasons.last().is_some_and(|last| last.contains(&ReviewReason::TvUnmapped)), "{reasons:?}");
    let plan = plan_of(h, id);
    assert_eq!(plan.kind, Kind::Tv);
    assert_eq!(plan.identity.tmdb, Some(SHARED_SHOW));
    assert_eq!((plan.identity.step, plan.identity.confidence), (IdentityStep::TmdbOne, 0.90));
    let record: Value = serde_json::from_str(&job_file(h, id, "tmdb-record.json")).unwrap();
    assert_eq!(record["id"], json!(SHARED_SHOW.id));
    let status = job_file(h, id, "lookup-status.txt");
    for line in ["tmdb tv/900301 200", "tmdb-replaced movie/900302 200", "season-1 200"] {
        assert!(status.lines().any(|found| found == line), "{line}: {status}");
    }
    let chosen = format!(
        "{RECORD_CHOSEN_AGAIN}tmdb tv/900301 in place of tmdb movie/900302, which the next lookup round asks for"
    );
    assert!(plan.evidence.sentences.contains(&chosen), "{:?}", plan.evidence.sentences);
}

/// T42-R14, T42-R15 (design part 7.4, Z4-14, Z4-32): the name's search gives a show and a film. The first round,
/// before any plan, fetches the film's record; the plan is TV, so the round after the eject fetches the show's
/// record and its season, and the film's line is kept as `tmdb-replaced`.
#[test]
fn a_tv_disc_whose_name_a_film_shares_gets_the_shows_record() {
    let h = show_and_film();
    answer_show(&h);
    let id = run_job(&h, DISC);
    assert_eq!(
        tmdb_records_asked(&h),
        [record_url(SHARED_FILM), record_url(SHARED_SHOW), season_url(SHARED_SHOW.id, 1)]
    );
    assert_the_show_is_the_record(&h, &id);
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}

/// Review Focus 5: TMDb does not answer for the show's record. The film's record is not used: the job waits in
/// `AwaitingLookup`, its message naming the record; once TMDb answers and the timer fires, it ends as above.
#[test]
fn with_tmdb_down_for_the_shows_record_the_job_waits_and_the_film_is_not_used() {
    let h = show_and_film();
    h.insert("tok0", DISC);
    let id = job_of(&h, DISC);
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    h.settle();
    let message = h.record(&id).message.unwrap_or_default();
    assert!(message.contains("tmdb record"), "{message}");
    assert!(!decided(&h, &id));
    let status = job_file(&h, &id, "lookup-status.txt");
    assert!(status.contains("tmdb tv/900301 000\ntmdb-replaced movie/900302 200\n"), "{status}");
    answer_show(&h);
    h.fire_timers();
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_the_show_is_the_record(&h, &id);
    let asked = tmdb_records_asked(&h);
    assert_eq!(asked.iter().filter(|url| **url == record_url(SHARED_FILM)).count(), 1, "{asked:?}");
    assert_eq!(asked.last(), Some(&season_url(SHARED_SHOW.id, 1)), "{asked:?}");
}

/// The made-up disc whose episodes the stored sessions hold.
const OTHER_DISC: &str = "STANDIN-OTHER-DISC";

/// A session of `show` and `season` holding `episodes` of `OTHER_DISC`, its titles numbered from 1.
fn stored_session(show: i64, season: u32, episodes: &[u32]) -> SeasonSession {
    let mut session = SeasonSession::new(show, season, None);
    session.discs.push(OTHER_DISC.to_string());
    for (title, &episode) in (1..).zip(episodes) {
        session.assigned.push(AssignedEpisode { episode, fingerprint: OTHER_DISC.to_string(), title });
    }
    session
}

/// Writes `session` into the data folder's `sessions/` as the engine's store does: the format key, then its own keys.
fn store_session(h: &Harness, session: &SeasonSession) {
    let mut value = json!({"format": "lazymkv session v1"});
    value.as_object_mut().unwrap().extend(serde_json::to_value(session).unwrap().as_object().unwrap().clone());
    let dir = h.data().join("sessions");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(session.file_name()), serde_json::to_vec_pretty(&value).unwrap()).unwrap();
}

/// The episode numbers of the plan's wanted titles, in plan order.
fn episodes_of(plan: &Plan) -> Vec<Vec<u32>> {
    let numbers = plan.wanted_titles().map(|title| match &title.role {
        PlannedRole::Episode(episode) => episode.episodes.clone(),
        other => panic!("{} is {other:?}", title.key),
    });
    numbers.collect()
}

/// T42-R10 (design part 7.3, Z4-1): the Plan step hands the planner the stored sessions. The show's session holds
/// episodes 1 to 3 of another disc, so this unknown disc's suggestions start at episode 4; the job folder's
/// sessions.json holds that session alone, not the other show's, in the layout `--sessions` reads.
#[test]
fn an_unknown_tv_disc_is_planned_from_the_stored_session() {
    let h = show_and_film();
    answer_show(&h);
    let shows = stored_session(SHARED_SHOW.id, 1, &[1, 2, 3]);
    store_session(&h, &shows);
    store_session(&h, &stored_session(900999, 1, &[1, 2]));
    let id = run_job(&h, DISC);
    assert_the_show_is_the_record(&h, &id);
    let plan = plan_of(&h, &id);
    let episodes = episodes_of(&plan);
    assert_eq!(episodes.first().and_then(|first| first.first()), Some(&4), "{episodes:?}");
    assert!(episodes.iter().flatten().all(|&episode| episode >= 4), "{episodes:?}");
    let copy: Value = serde_json::from_str(&job_file(&h, &id, "sessions.json")).unwrap();
    assert_eq!(copy, json!({"format": "lazymkv sessions v1", "sessions": [serde_json::to_value(&shows).unwrap()]}));
    let ctx = Ctx::for_test(&h.job_dir(&id));
    let read = read_sessions(&ctx, &h.job_dir(&id).join("sessions.json")).map_err(|refused| refused.line);
    assert_eq!(read, Ok(vec![shows]), "the copy reads as the replay reads it");
}

/// T42-R10: a film's plan names no show, so its job folder holds no sessions.json. A copy an earlier Plan of the job
/// left is removed when Plan runs again after a restart; the job files as before.
#[test]
fn a_film_job_leaves_no_sessions_file() {
    let h = with_shows(&[], json!({}));
    store_session(&h, &stored_session(900999, 1, &[1]));
    h.insert("tok0", DISC);
    h.run_until("Scanned");
    let id = job_of(&h, DISC);
    let copy = h.job_dir(&id).join("sessions.json");
    fs::write(&copy, r#"{"format": "lazymkv sessions v1", "sessions": []}"#).unwrap();
    h.restart();
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(plan_of(&h, &id).kind, Kind::Movie);
    assert!(!copy.exists());
}

/// T42-R11, Z4-2, Review Focus 1: a session file of bad JSON fails no job. The mapped disc files its episodes, the
/// file is left as it was, and engine.log names it with sentence 11.
#[test]
fn a_damaged_session_file_fails_no_job() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let dir = h.data().join("sessions");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("900201-s01.json"), "{ not JSON").unwrap();
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()).len(), 3, "{:?}", files_under(&h.shows()));
    assert_eq!(fs::read_to_string(dir.join("900201-s01.json")).unwrap(), "{ not JSON");
    let log = h.engine_log();
    assert!(log.lines().any(|line| line.contains("sessions: 900201-s01.json is not read: ")), "{log}");
}

/// Z4-2, Review Focus 1: the job's own copy, `<job>/sessions.json`, is damaged after its Plan step. The job is stopped
/// at `Ejected`, the copy is overwritten with text that is not JSON, and the engine is started again: the job decides
/// and files its episodes, and the copy is left as it was.
#[test]
fn a_damaged_job_sessions_copy_fails_no_job() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    h.insert("tok0", DISC);
    h.run_until("Ejected");
    let id = job_of(&h, DISC);
    let copy = h.job_dir(&id).join("sessions.json");
    assert!(copy.is_file(), "the Plan step wrote the copy");
    fs::write(&copy, "not json").unwrap();
    h.restart();
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()).len(), 3, "{:?}", files_under(&h.shows()));
    assert_eq!(fs::read_to_string(&copy).unwrap(), "not json");
}

/// The session file of `tv-mapped-season`'s show and season 1 in the data folder.
fn season_file(h: &Harness) -> PathBuf {
    h.data().join("sessions").join("900201-s01.json")
}

/// The episode numbers `fingerprint` holds in the session file, in its order; panics when the file does not read.
fn held_episodes(h: &Harness, fingerprint: &str) -> Vec<u32> {
    let text = fs::read_to_string(season_file(h)).unwrap_or_else(|error| panic!("the session file: {error}"));
    let mut value: Value = serde_json::from_str(&text).unwrap();
    value.as_object_mut().unwrap().remove("format");
    let session: SeasonSession = serde_json::from_value(value).unwrap();
    let entries = session.assigned.iter().filter(|entry| entry.fingerprint == fingerprint);
    entries.map(|entry| entry.episode).collect()
}

/// Sentence 13's first form for `tv-mapped-season`'s first disc.
const HOLDS_LINE: &str = "sessions: 900201-s01 holds this disc's episodes 1 to 4";
/// Sentence 13's second form.
const RELEASED_LINE: &str = "sessions: this disc's episodes were released";

/// T42-R8, Z4-1 (design part 7.3): the session is written right after the gate's transition is persisted, before the
/// transition's actions run: at the first `Decided`, nothing is in the Shows folder and the file is there. It starts
/// with its format, holds one disc and episodes 1 to 4 of TMDb's 8, and is open; job.log holds sentence 13.
#[test]
fn a_tv_job_that_leaves_the_gate_writes_its_session() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    h.insert("tok0", DISC);
    h.run_until("Decided");
    let id = job_of(&h, DISC);
    assert!(season_file(&h).is_file(), "the session is written with the gate's transition");
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
    h.restart();
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let text = fs::read_to_string(season_file(&h)).unwrap();
    assert!(text.starts_with("{\n  \"format\": \"lazymkv session v1\","), "{text}");
    let fingerprint = h.fingerprint(DISC);
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["show_id"], json!(900201));
    assert_eq!(value["season"], json!(1));
    assert_eq!(value["discs"], json!([fingerprint]));
    assert_eq!(value["episode_count"], json!(8));
    assert_eq!(value["closed"], json!(false));
    assert_eq!(held_episodes(&h, &fingerprint), [1, 2, 3, 4]);
    let log = job_file(&h, &id, "job.log");
    assert_eq!(log.lines().filter(|line| *line == HOLDS_LINE).count(), 1, "{log}");
}

/// T42-R8: a job held at the gate has not left it, so it writes no session; its approval is the transition that does.
#[test]
fn a_held_tv_job_writes_no_session_until_it_is_approved() {
    let h = with_shows(&["tv-mapped-season", "tv-mapped-unlisted"], json!({}));
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    assert!(!season_file(&h).exists(), "a held job writes no session");
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("the job is filed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(held_episodes(&h, &h.fingerprint(DISC)), [1, 2, 3, 4]);
}

/// Design part 7.3: a job that left the gate and then failed keeps its entries; its discard releases them. The disc
/// was the session's only one, so the file is deleted, and job.log holds sentence 13's second form.
#[test]
fn a_discarded_tv_job_releases_its_episodes() {
    let h = with_shows(&["tv-mapped-season", "tv-mapped-remux-error"], json!({}));
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "Failed", "{:?}", h.record(&id).message);
    assert_eq!(held_episodes(&h, &h.fingerprint(DISC)), [1, 2, 3, 4], "a failed job keeps its entries");
    assert!(!job_file(&h, &id, "job.log").contains(RELEASED_LINE));
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("discard", json!({"job": id}));
    h.wait("Discarded", |h| h.state_of(&id) == "Discarded");
    h.settle();
    assert!(!season_file(&h).exists(), "the session the disc alone held is gone");
    let log = job_file(&h, &id, "job.log");
    assert_eq!(log.lines().filter(|line| *line == RELEASED_LINE).count(), 1, "{log}");
}

/// T42-R9, Review Focus 4: the disc files, is ripped again, and the second job, held, is discarded. The filed job's
/// episodes are assigned again, so the session still holds episodes 1 to 4 of the disc.
#[test]
fn a_discard_of_a_second_rip_leaves_the_filed_jobs_episodes() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let first = run_job(&h, DISC);
    assert_eq!(h.state_of(&first), "Filed", "{:?}", h.record(&first).message);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    let second = format!("{}-2", h.fingerprint(DISC).to_ascii_lowercase());
    let ended = ["NeedsReview", "Failed", "Filed"];
    h.wait("the second job ends", |h| h.job_ids().contains(&second) && ended.contains(&h.state_of(&second).as_str()));
    h.settle();
    assert_eq!(h.state_of(&second), "NeedsReview", "{:?}", h.record(&second).message);
    c.ok("discard", json!({"job": second}));
    h.wait("Discarded", |h| h.state_of(&second) == "Discarded");
    h.settle();
    assert_eq!(held_episodes(&h, &h.fingerprint(DISC)), [1, 2, 3, 4]);
    assert!(!job_file(&h, &second, "job.log").contains(RELEASED_LINE));
}

/// T42-E21, Review Focus 4: the first job of the disc fails at its remux after the gate, so it keeps its entries, and
/// is ripped again. The second job passes the gate and is held at its first remux; the first job is then discarded.
/// The second job is on its way to filing, so the session still holds the disc's episodes 1 to 4 and the discard
/// logs no release. Let go, the second job files and the session is as it was.
#[test]
fn a_discard_while_a_newer_rip_is_past_the_gate_leaves_its_episodes() {
    let h = with_shows(&["tv-mapped-season", "tv-mapped-remux-error"], json!({}));
    let first = run_job(&h, DISC);
    assert_eq!(h.state_of(&first), "Failed", "{:?}", h.record(&first).message);
    let fingerprint = h.fingerprint(DISC);
    assert_eq!(held_episodes(&h, &fingerprint), [1, 2, 3, 4], "a failed job keeps its entries");
    let remux = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/tv-mapped-season/mkvmerge.json");
    fs::copy(remux, h.tools().join("mkvmerge.json")).unwrap();
    let second = format!("{}-2", fingerprint.to_ascii_lowercase());
    let (let_go, held) = std::sync::mpsc::channel::<()>();
    let held = std::sync::Mutex::new(held);
    let at_remux = Arc::new(AtomicBool::new(false));
    let (entered, cap) = (Arc::clone(&at_remux), Duration::from_secs(60) * ci_factor());
    h.on_spawn(&["--gui-mode", &second], move || {
        if !entered.swap(true, Ordering::SeqCst) {
            let _ = held.lock().unwrap().recv_timeout(cap);
        }
    });
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    h.wait("the second job's first remux", |_| at_remux.load(Ordering::SeqCst));
    assert_eq!(h.state_of(&second), "Remuxing", "{:?}", h.record(&second).message);
    c.ok("discard", json!({"job": first}));
    h.wait("Discarded", |h| h.state_of(&first) == "Discarded");
    h.settle();
    assert_eq!(held_episodes(&h, &fingerprint), [1, 2, 3, 4], "the second job's entries are kept");
    assert!(!job_file(&h, &first, "job.log").contains(RELEASED_LINE));
    let_go.send(()).unwrap();
    h.wait("the second job ends", |h| ["NeedsReview", "Failed", "Filed"].contains(&h.state_of(&second).as_str()));
    h.settle();
    assert_eq!(h.state_of(&second), "Filed", "{:?}", h.record(&second).message);
    assert_eq!(held_episodes(&h, &fingerprint), [1, 2, 3, 4]);
    assert_eq!(files_under(&h.shows()).len(), 3, "{:?}", files_under(&h.shows()));
}

/// T42-R8, Z4-2: a session that cannot be written holds no job. A folder stands where the session's file would be;
/// the job files, and job.log and engine.log hold sentence 12.
#[test]
fn a_session_that_cannot_be_written_holds_no_job() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    fs::create_dir_all(season_file(&h)).unwrap();
    let id = run_job(&h, DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()).len(), 3, "{:?}", files_under(&h.shows()));
    let failed = "sessions: 900201-s01 could not be written: ";
    let log = job_file(&h, &id, "job.log");
    assert!(log.lines().any(|line| line.starts_with(failed)), "{log}");
    let engine = h.engine_log();
    assert!(engine.lines().any(|line| line.contains(failed)), "{engine}");
    assert!(season_file(&h).is_dir());
}

// Task 11: whole jobs of two discs of one season (design part 7.3, part 13's ending for this pull request).

/// The season's second disc: a synthetic disc that `thediscdb-season-d2.json` maps to episodes 5 to 8. It goes in tok1,
/// which `tv-mapped-season-d2` adds, so its scan is `scan-d2.txt`, whose volume name is its own label (a replay takes
/// the disc's name from the scan).
const SECOND: &str = "standin-second";

/// Gives `SECOND` its own TheDiscDB answer (T42-R19).
fn answer_second(h: &Harness) {
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d2.json")).unwrap();
    h.answer_disc(SECOND, &body);
}

/// `scan-d2.txt` is `tv-mapped-season`'s scan.txt with the volume name (`CINFO:32`) changed, and nothing else, so the
/// copy cannot drift from the first disc's scan.
#[test]
fn the_second_discs_scan_differs_from_the_first_in_its_volume_name_only() {
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
    let first = fs::read_to_string(scenarios.join("tv-mapped-season/scan.txt")).unwrap();
    let second = fs::read_to_string(scenarios.join("tv-mapped-season-d2/scan-d2.txt")).unwrap();
    let (first, second): (Vec<&str>, Vec<&str>) = (first.lines().collect(), second.lines().collect());
    assert_eq!(first.len(), second.len());
    let differ: Vec<(&str, &str)> = first.iter().zip(&second).filter(|(a, b)| a != b).map(|(a, b)| (*a, *b)).collect();
    assert_eq!(differ.len(), 1, "{differ:?}");
    let (from, to) = differ[0];
    assert!(from.starts_with("CINFO:32,") && to.starts_with("CINFO:32,"), "{differ:?}");
}

/// Inserts `SECOND` in tok1, waits until its job ends (Filed, NeedsReview or Failed) and settles: the job's ID.
fn run_second(h: &Harness) -> String {
    h.insert("tok1", SECOND);
    let id = job_of(h, SECOND);
    h.wait("the second job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    id
}

/// The six files of the whole season under the Shows folder: both discs' episodes, two of them two-episode files.
fn whole_season() -> BTreeSet<String> {
    [
        episode_file("S01E01", "First"),
        episode_file("S01E02-E03", "Second and Third"),
        episode_file("S01E04", "Fourth"),
        episode_file("S01E05", "Fifth"),
        episode_file("S01E06-E07", "Sixth and Seventh"),
        episode_file("S01E08", "Eighth"),
    ]
    .into()
}

/// The session file of the show's season 1 as a `SeasonSession`, its format key checked and dropped.
fn stored_season(h: &Harness) -> SeasonSession {
    let text = fs::read_to_string(season_file(h)).unwrap_or_else(|error| panic!("the session file: {error}"));
    let mut value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value.as_object_mut().unwrap().remove("format"), Some(json!("lazymkv session v1")));
    serde_json::from_value(value).unwrap()
}

/// The episode numbers of a session's entries, in its order.
fn numbers(session: &SeasonSession) -> Vec<u32> {
    session.assigned.iter().map(|entry| entry.episode).collect()
}

/// The jobs a `filed` notification was sent for, in order.
fn filed_jobs(h: &Harness) -> Vec<String> {
    let filed = h.notifications().into_iter().filter(|n| n.event == NotifyEvent::Filed);
    filed.map(|n| n.job_id.unwrap_or_default()).collect()
}

/// Design part 13's ending for this pull request (7.3, Z4-1): the first disc of the season files; the second disc goes
/// in and files with no request from the test's client. Its job read the session as the first job left it, its plan's
/// session holds both discs, and the stored session holds both discs, all eight episodes and is closed.
#[test]
fn a_second_disc_of_the_season_joins_the_stored_session_and_closes_it() {
    let h = with_shows(&["tv-mapped-season", "tv-mapped-season-d2"], json!({}));
    answer_second(&h);
    let first = run_job(&h, DISC);
    assert_eq!(h.state_of(&first), "Filed", "{:?}", h.record(&first).message);
    let (one, two) = (h.fingerprint(DISC), h.fingerprint(SECOND));
    let left = stored_season(&h);
    assert_eq!((left.discs.clone(), numbers(&left)), (vec![one.clone()], vec![1, 2, 3, 4]));
    let second = run_second(&h);
    assert_eq!(h.state_of(&second), "Filed", "{:?}", h.record(&second).message);
    assert_eq!(files_under(&h.shows()), whole_season());
    let copy: Value = serde_json::from_str(&job_file(&h, &second, "sessions.json")).unwrap();
    assert_eq!(copy, json!({"format": "lazymkv sessions v1", "sessions": [serde_json::to_value(&left).unwrap()]}));
    let planned = plan_of(&h, &second).session.expect("the second plan's session");
    assert_eq!(planned.discs, [one.clone(), two.clone()]);
    assert_eq!(numbers(&planned), (1..=8).collect::<Vec<u32>>());
    let stored = stored_season(&h);
    assert_eq!(stored.discs, [one.clone(), two.clone()]);
    assert_eq!(stored.assigned.len(), 8, "{stored:?}");
    assert_eq!(numbers(&stored), (1..=8).collect::<Vec<u32>>());
    assert_eq!((held_episodes(&h, &one), held_episodes(&h, &two)), (vec![1, 2, 3, 4], vec![5, 6, 7, 8]));
    assert_eq!(stored.episode_count, Some(8));
    assert!(stored.closed, "{stored:?}");
    let holds = "sessions: 900201-s01 holds this disc's episodes 5 to 8";
    let log = job_file(&h, &second, "job.log");
    assert_eq!(log.lines().filter(|line| *line == holds).count(), 1, "{log}");
    assert_eq!(filed_jobs(&h), [first, second]);
}

/// Waits (60 s, more under CI) until a line of the job folder `dir`'s transitions.jsonl goes into `Ejected`, the first
/// state of the file phase: true when one did.
fn ejected(dir: &Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(60) * ci_factor();
    let into = |line: &str| {
        let line: Option<Value> = serde_json::from_str(line).ok();
        line.is_some_and(|line| line["new"]["state"] == "Ejected")
    };
    while Instant::now() < deadline {
        if fs::read_to_string(dir.join("transitions.jsonl")).is_ok_and(|text| text.lines().any(into)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Review Focus 4, its second case: the two discs of the season are in two drives, and both jobs are in the file phase
/// before either decides. Either disc may get the disc phase first, so each job's probe (its first step in the
/// file-phase slot, before Decide) waits until the other job has gone into `Ejected`; neither disc was then planned
/// with a stored session. Both file, and the session holds all eight episodes.
#[test]
fn two_discs_ripped_before_either_is_decided_both_file() {
    let h = with_shows(&["tv-mapped-season", "tv-mapped-season-d2"], json!({}));
    answer_second(&h);
    let (first, second) = (job_of(&h, DISC), job_of(&h, SECOND));
    let waited = [Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false))];
    for (id, other, flag) in [(&first, &second, &waited[0]), (&second, &first, &waited[1])] {
        let (flag, other_dir) = (Arc::clone(flag), h.job_dir(other));
        h.on_spawn(&["-show_streams", id], move || flag.store(ejected(&other_dir), Ordering::SeqCst));
    }
    h.insert("tok0", DISC);
    h.insert("tok1", SECOND);
    let ended = ["Filed", "NeedsReview", "Failed"];
    h.wait("both jobs end", |h| [&first, &second].iter().all(|id| ended.contains(&h.state_of(id).as_str())));
    h.settle();
    let seen = waited.each_ref().map(|flag| flag.load(Ordering::SeqCst));
    assert_eq!(seen, [true, true], "each job's probe ran after the other job went into Ejected");
    for id in [&first, &second] {
        assert_eq!(h.state_of(id), "Filed", "{id}: {:?}", h.record(id).message);
        let into = |state: &str| h.transitions(id).iter().any(|line| line.new.as_str() == state);
        assert!(into("Ejected") && into("Decided"), "{id}");
        let copy: Value = serde_json::from_str(&job_file(&h, id, "sessions.json")).unwrap();
        let empty = json!({"format": "lazymkv sessions v1", "sessions": []});
        assert_eq!(copy, empty, "{id}: no session was stored at its plan");
    }
    assert_eq!(files_under(&h.shows()), whole_season());
    let stored = stored_season(&h);
    assert_eq!(stored.assigned.len(), 8, "{stored:?}");
    assert_eq!(numbers(&stored), (1..=8).collect::<Vec<u32>>());
    let (one, two) = (h.fingerprint(DISC), h.fingerprint(SECOND));
    assert_eq!((held_episodes(&h, &one), held_episodes(&h, &two)), (vec![1, 2, 3, 4], vec![5, 6, 7, 8]));
    let mut filed = filed_jobs(&h);
    filed.sort();
    let mut both = vec![first, second];
    both.sort();
    assert_eq!(filed, both);
}

/// Z4-2, Review Focus 4: a filed TV disc is ripped again. The disc is mapped, so the second job plans the same
/// episodes from TheDiscDB, meets the first job's files and is held for `path_collision` alone; the session's bytes
/// are unchanged.
#[test]
fn a_filed_tv_disc_ripped_again_collides_and_keeps_its_session() {
    let h = with_shows(&["tv-mapped-season"], json!({}));
    let first = run_job(&h, DISC);
    assert_eq!(h.state_of(&first), "Filed", "{:?}", h.record(&first).message);
    let before = fs::read(season_file(&h)).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    let second = format!("{}-2", h.fingerprint(DISC).to_ascii_lowercase());
    let ended = ["NeedsReview", "Failed", "Filed"];
    h.wait("the second job ends", |h| h.job_ids().contains(&second) && ended.contains(&h.state_of(&second).as_str()));
    h.settle();
    assert_eq!(h.state_of(&second), "NeedsReview", "{:?}", h.record(&second).message);
    assert_eq!(review_reasons(&h, &second), [vec![ReviewReason::PathCollision]]);
    let record = h.record(&second);
    for key in EPISODE_KEYS {
        let title = record.titles.iter().find(|title| title.key == key).expect("the title");
        let reviews = &title.decision.as_ref().expect("a decision").reviews;
        assert_eq!(reviews, &[ReviewReason::PathCollision], "{key}");
    }
    assert_eq!(episodes_of(&plan_of(&h, &second)), [vec![1], vec![2, 3], vec![4]]);
    assert_eq!(fs::read(season_file(&h)).unwrap(), before, "the session is unchanged");
    assert_eq!(files_under(&h.shows()).len(), 3, "{:?}", files_under(&h.shows()));
}

/// Sends `words` as a `command`, runs the words the relay gave the stand-in lazymkvctl through the real `lazymkv-dev`,
/// requires exit 0 and gives its output as JSON with those words (as compare_job.rs's `saved`).
fn relayed(h: &Harness, id: &str, words: &[&str]) -> (Value, Vec<String>) {
    let mut c = Client::open(h);
    c.snapshot();
    let (_, reply) = c.command(words);
    assert_eq!(reply, Reply::Ok { id: Some(1), result: json!({"exit_code": 0}) });
    let ctl = h.spawns().into_iter().filter(|spawn| spawn.program.file_stem().is_some_and(|stem| stem == "lazymkvctl"));
    let spawned = ctl.last().expect("a lazymkvctl spawn").args;
    let ctx = Ctx::for_test(&h.job_dir(id));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&ctx, &spawned, &mut out, &mut err);
    assert_eq!((code, String::from_utf8(err).unwrap()), (0, String::new()), "{spawned:?}");
    (serde_json::from_slice(&out).unwrap(), spawned)
}

/// The words hold `--sessions` and the job folder's sessions.json (T42-R20).
fn hands_on_the_sessions(h: &Harness, id: &str, words: &[String]) -> bool {
    let at = words.iter().position(|word| word == "--sessions");
    at.is_some_and(|at| words[at + 1] == h.job_dir(id).join("sessions.json").display().to_string())
}

/// T42-R10, T42-R20 (design part 12, Z4-18): the second disc's job read the first disc's session. Its relayed
/// `plan --job` gives the plan in its state.json, and each relayed `decide --job --title` gives its decide.json
/// without the engine's two extra keys; each relayed command was handed the job's sessions.json.
#[test]
fn a_tv_job_records_and_replays_with_its_sessions() {
    let h = with_shows(&["tv-mapped-season", "tv-mapped-season-d2", "command-relay"], json!({}));
    answer_second(&h);
    let first = run_job(&h, DISC);
    assert_eq!(h.state_of(&first), "Filed", "{:?}", h.record(&first).message);
    let second = run_second(&h);
    assert_eq!(h.state_of(&second), "Filed", "{:?}", h.record(&second).message);
    h.restart();
    let copy: Value = serde_json::from_str(&job_file(&h, &second, "sessions.json")).unwrap();
    assert_eq!(copy["sessions"].as_array().map(Vec::len), Some(1), "the job read the first disc's session");
    let state: Value = serde_json::from_str(&job_file(&h, &second, "state.json")).unwrap();
    let (plan, words) = relayed(&h, &second, &["plan", "--job", &second]);
    assert!(hands_on_the_sessions(&h, &second, &words), "{words:?}");
    assert_eq!(plan["plan"], state["plan"]);
    for key in EPISODE_KEYS {
        let (decided, words) = relayed(&h, &second, &["decide", "--job", &second, "--title", key]);
        assert!(hands_on_the_sessions(&h, &second, &words), "{words:?}");
        let mut own: Value = serde_json::from_str(&job_file(&h, &second, &format!("{key}/decide.json"))).unwrap();
        let object = own.as_object_mut().unwrap();
        for extra in ["audio_rule_version", "lazymkv_version"] {
            assert!(object.remove(extra).is_some(), "{key}: {extra}");
        }
        assert_eq!(decided, own, "{key}");
    }
}
