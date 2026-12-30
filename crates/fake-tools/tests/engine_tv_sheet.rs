//! Whole TV jobs through the review sheet on stand-in tools (phase 4 design, parts 8.2 to 8.6, 12 and 14 item 3): the
//! engine builds a show's sheet on request, fetching what TMDb it needs and saving nothing (Z4-31, T43-R14), and an
//! approval with a show, a season and episode numbers is checked against that sheet, fetched for if needed, saved and
//! filed (T43-R12, T43-R13). Every name and ID is made up.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::{
    answer_film_result, answer_show, ctl_as, doc_title, episodes, not_wanted, numbers_on, two_discs, Client, SECOND,
    SHOW,
};
use lazymkv_clients::{dischash_url, record_url, season_url, TransportError};
use lazymkv_core::job::{Event, NotifyEvent};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::lookup::Kind;
use lazymkv_core::plan::{KindSource, PlannedRole};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{FirstEpisode, PointKind, ReviewDoc};
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

/// The disc every job here is: `movie-direct`'s name over `tv-mapped-season`'s volume, which TheDiscDB does not know
/// (`tv-unknown-season`).
const DISC: &str = "movie-direct";
/// A second made-up show, which nothing of the job holds until a sheet or an approval names it.
const OTHER: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900208 };
/// `OTHER`'s record: one season of four episodes.
const OTHER_RECORD: &str = r#"{"id":900208,"name":"Stand-in Again","original_name":"Stand-in Again",
    "first_air_date":"2012-01-02","original_language":"en","seasons":[{"season_number":1,"episode_count":4}],
    "external_ids":{"imdb_id":"tt0900208"}}"#;
/// `OTHER`'s season 1: four episodes of 44 minutes.
const OTHER_SEASON: &str = r#"{"season_number":1,"episodes":[
    {"episode_number":1,"name":"Alpha","runtime":44},{"episode_number":2,"name":"Beta","runtime":44},
    {"episode_number":3,"name":"Gamma","runtime":44},{"episode_number":4,"name":"Delta","runtime":44}]}"#;
/// `tv-mapped-season`'s show folder, season folder and file stem.
const SHOW_FOLDER: &str = "Stand-in Show (2011) {tmdb-900201}";
const STEM: &str = "Stand-in Show (2011)";

/// A harness with a Shows folder over `movie-direct`, `tv-mapped-season` and `tv-unknown-season`.
fn harness() -> Harness {
    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season"];
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}))
}

/// Records `OTHER`'s record and its season 1.
fn answer_other(h: &Harness) {
    h.http().answer(&record_url(OTHER), 200, OTHER_RECORD.as_bytes());
    h.http().answer(&season_url(OTHER.id, 1), 200, OTHER_SEASON.as_bytes());
}

/// Inserts the disc with `SHOW` answered and waits until its job is held: the job's ID. The job is planned as TV, its
/// four titles of episode length ripped, and it is held for `tv_unmapped` alone.
fn held(h: &Harness) -> String {
    answer_show(h);
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let record = h.record(&id);
    let keys: Vec<&str> = record.titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!(keys, ["t00-00801", "t01-00802", "t02-00803", "t03-00810"]);
    id
}

fn client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// The job's review document, asked with `payload`'s keys besides the job.
fn sheet(c: &mut Client, id: &str, payload: Value) -> ReviewDoc {
    let mut asked = json!({"job": id});
    asked.as_object_mut().unwrap().extend(payload.as_object().unwrap().clone());
    serde_json::from_value(c.ok("review", asked)).expect("a review document")
}

/// Every file of the job folder and its bytes.
fn folder_bytes(h: &Harness, id: &str) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut dirs = vec![h.job_dir(id)];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let name = path.strip_prefix(h.job_dir(id)).unwrap().display().to_string();
                found.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    found
}

/// The URLs asked so far, in order.
fn asked(h: &Harness) -> Vec<String> {
    h.http().requests().into_iter().map(|(url, _)| url).collect()
}

/// How many times `url` was asked.
fn times(h: &Harness, url: &str) -> usize {
    asked(h).iter().filter(|asked| *asked == url).count()
}

/// Every title answered: 1, 2-3 and 4 of season 1, and the extra not wanted.
fn every_title() -> Value {
    json!([episodes(0, 1, &[1]), episodes(1, 1, &[2, 3]), episodes(2, 1, &[4]), not_wanted(4)])
}

/// Sends `approve` with `overrides` and gives the reply's error, or None for `ok`.
fn approve(c: &mut Client, id: &str, overrides: Value) -> Option<String> {
    match c.request("review_action", json!({"job": id, "action": "approve", "overrides": overrides})) {
        lazymkv_core::ipc::Reply::Ok { .. } => None,
        lazymkv_core::ipc::Reply::Error { message, .. } => Some(message),
        other => panic!("{other:?}"),
    }
}

/// Waits until the job ends again after an approval and settles.
fn ended(h: &Harness, id: &str) {
    h.wait("the job ends", |h| {
        let state = h.state_of(id);
        ["Filed", "Failed"].contains(&state.as_str())
            || (state == "NeedsReview" && h.transitions(id).iter().any(|line| line.new.as_str() == "Decided"))
    });
    h.settle();
}

/// Every file under `dir`, relative to it with '/' separators.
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

/// `SHOW`'s file of `code` in season 1 under the Shows folder, with TMDb's name of the episode when given. TheDiscDB
/// does not know the disc, so a one-episode file takes TMDb's name from the saved record (design part 8.9, ruling
/// T43-E31), and a two-episode file has none (`decision::episode_name`).
fn episode_file(code: &str, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{SHOW_FOLDER}/Season 01/{STEM} - {code} - {name}.mkv"),
        None => format!("{SHOW_FOLDER}/Season 01/{STEM} - {code}.mkv"),
    }
}

/// A file below the Shows folder as the engine names it in job.log. `name` is one of `episode_file`'s, whose parts are
/// joined with '/'. Each part is joined by itself, so the path prints with '\\' between them on Windows, as the
/// engine's own path does; joined as one string it would print with '/' there and equal no line of the log.
fn in_shows(h: &Harness, name: &str) -> PathBuf {
    name.split('/').fold(h.shows(), |path, part| path.join(part))
}

/// The three files every title's answer files: episodes 1, 2 to 3 and 4.
fn mapped_files() -> BTreeSet<String> {
    [episode_file("S01E01", Some("First")), episode_file("S01E02-E03", None), episode_file("S01E04", Some("Fourth"))]
        .into()
}

/// The stored session of `show`'s `season` as a `SeasonSession`.
fn stored_session(h: &Harness, show: i64, season: u32) -> SeasonSession {
    let path = h.data().join("sessions").join(format!("{show}-s{season:02}.json"));
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut value: Value = serde_json::from_str(&text).unwrap();
    value.as_object_mut().unwrap().remove("format");
    serde_json::from_value(value).unwrap()
}

/// The (episode, title) entries `fingerprint` holds in the session, sorted.
fn entries_of(session: &SeasonSession, fingerprint: &str) -> Vec<(u32, u32)> {
    let mut entries: Vec<(u32, u32)> = session
        .assigned
        .iter()
        .filter(|entry| entry.fingerprint == fingerprint)
        .map(|entry| (entry.episode, entry.title))
        .collect();
    entries.sort_unstable();
    entries
}

/// The text of the job's `file`.
fn job_file(h: &Harness, id: &str, file: &str) -> String {
    fs::read_to_string(h.job_dir(id).join(file)).unwrap_or_else(|error| panic!("{file}: {error}"))
}

/// Z4-31, T43-R14 (design part 8.2): a sheet asked for a show whose record the job does not hold is built for it: the
/// show's record and season are fetched, its lines carry TMDb's names, and nothing is written to the job folder. A
/// second ask uses the record held in memory and asks TMDb for nothing.
#[test]
fn a_sheet_asked_for_a_show_is_built_for_it_and_saves_nothing() {
    let h = harness();
    let id = held(&h);
    answer_other(&h);
    let before = folder_bytes(&h, &id);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({"identity": OTHER, "season": 1}));
    assert!(doc.tv);
    let show = doc.show.as_ref().expect("a show block");
    assert_eq!(show.season, Some(1));
    let names: Vec<&str> = show.listed.iter().filter_map(|episode| episode.name.as_deref()).collect();
    assert_eq!(names, ["Alpha", "Beta", "Gamma", "Delta"]);
    let lines: Vec<Vec<u32>> = doc.titles.iter().map(|title| title.episode.clone().unwrap().episodes).collect();
    assert_eq!(lines[..3], [vec![1], vec![2, 3], vec![4]]);
    let file = doc.titles[0].episode.as_ref().and_then(|line| line.file.clone()).expect("the first line's file");
    assert!(file.ends_with("Stand-in Again (2012) - S01E01 - Alpha.mkv"), "{file}");
    assert_eq!((times(&h, &record_url(OTHER)), times(&h, &season_url(OTHER.id, 1))), (1, 1));
    assert_eq!(folder_bytes(&h, &id), before, "nothing is written to the job folder");
    let count = asked(&h).len();
    let again = sheet(&mut c, &id, json!({"identity": OTHER, "season": 1}));
    assert_eq!(again.show.as_ref().map(|show| show.listed.len()), Some(4));
    assert_eq!(asked(&h).len(), count, "the second ask sends no TMDb request");
    assert_eq!(folder_bytes(&h, &id), before);
}

/// The plan's own show is held by the job's lookups: a sheet asked for it and its season fetches nothing.
#[test]
fn a_sheet_asked_for_the_plans_show_uses_the_jobs_record() {
    let h = harness();
    let id = held(&h);
    let count = asked(&h).len();
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({"identity": SHOW, "season": 1}));
    let show = doc.show.as_ref().expect("a show block");
    assert_eq!((show.season, show.listed.len()), (Some(1), 8));
    assert_eq!(asked(&h).len(), count);
}

/// Sentence 13: with TMDb down for the show the sheet is asked for, the sheet says so and its lines show lengths only;
/// the request is answered with the document, not an error.
#[test]
fn with_tmdb_down_the_sheet_says_so_and_shows_lengths_only() {
    let h = harness();
    let id = held(&h);
    h.http().fail(&record_url(OTHER), TransportError::Timeout);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({"identity": OTHER, "season": 1}));
    let show = doc.show.as_ref().expect("a show block");
    let missing = "TMDb did not answer (no answer within 10 s), so episode names and running times are not shown. You \
                   can still type the numbers, or come back later.";
    assert_eq!(show.tmdb_missing.as_deref(), Some(missing));
    assert!(show.listed.is_empty());
    assert!(doc.titles.iter().all(|title| title.episode.as_ref().is_some_and(|line| line.fits.is_none())));
}

/// T43-R22: a sheet asked with no identity and no season is built from what the job holds, and nothing is fetched.
#[test]
fn a_sheet_asked_with_nothing_fetches_nothing() {
    let h = harness();
    let id = held(&h);
    let count = asked(&h).len();
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({}));
    assert!(doc.tv);
    let all = sheet(&mut c, &id, json!({"all": true}));
    assert!(all.tv);
    assert_eq!(asked(&h).len(), count, "no request after the job was held");
}

/// Design part 14 item 3: an unknown TV disc is held, answered with its show and every title's episodes, and filed
/// under the Shows folder. review.json holds the answers, and the stored session the disc's episodes 1 to 4.
#[test]
fn an_unknown_tv_disc_is_held_answered_and_filed() {
    let h = harness();
    let id = held(&h);
    let mut c = client(&h);
    // T43-R21, ruling T43-E31: the sheet's "Files as:" of a one-episode title is the path it is filed under.
    let doc = sheet(&mut c, &id, json!({"identity": SHOW, "season": 1}));
    let shown = doc.titles.iter().find(|title| title.key == "t00-00801").and_then(|title| title.episode.clone());
    let shown = shown.and_then(|line| line.file).expect("title 0's file on the sheet");
    assert_eq!(approve(&mut c, &id, json!({"identity": SHOW, "titles": every_title()})), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()), mapped_files());
    let record = h.record(&id);
    let first = record.titles.iter().find(|title| title.key == "t00-00801").and_then(|title| title.filed.clone());
    let filed = first.expect("title 0 is filed").path;
    assert_eq!(Path::new(&shown), Path::new(&filed));
    let review: Value = serde_json::from_str(&job_file(&h, &id, "review.json")).unwrap();
    assert_eq!(review["overrides"]["identity"], json!(SHOW));
    assert_eq!(review["overrides"]["titles"], every_title());
    let session = stored_session(&h, SHOW.id, 1);
    let entries = entries_of(&session, &h.fingerprint(DISC));
    let episodes: Vec<u32> = entries.into_iter().map(|(episode, _)| episode).collect();
    assert_eq!(episodes, [1, 2, 3, 4]);
}

/// T43-E55 (design part 8.3): the engine files only numbers it was sent. An approval that answers one title of a
/// show's sheet whose other lines are suggestions is refused with sentence 20, naming the first title left out;
/// nothing is saved and the job stays held.
#[test]
fn an_approval_answering_one_title_beside_suggestions_is_refused() {
    let h = harness();
    let id = held(&h);
    let (before, transitions) = (folder_bytes(&h, &id), h.transitions(&id).len());
    let mut c = client(&h);
    let overrides = json!({"season": 1, "titles": [episodes(0, 1, &[1])]});
    let sentence =
        format!("job {id}: title 1 has no episode. Give every title an episode number, or mark it not wanted.");
    assert_eq!(approve(&mut c, &id, overrides), Some(sentence));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!((folder_bytes(&h, &id), h.transitions(&id).len()), (before, transitions));
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
}

/// Review point 4 (T43-R15): an identity and a season answered together, both other than the plan's (the plan's show
/// is `SHOW` and its season unknown), make the plan again under the answered show, with every title answered (T43-E55).
/// The files are under `OTHER`'s folder, the stored session of `OTHER`'s season 1 holds the episodes the titles were
/// filed with, and `SHOW`'s season 1 holds no entry of this disc.
#[test]
fn an_identity_and_a_season_answered_together_store_what_was_filed() {
    let h = harness();
    let id = held(&h);
    answer_other(&h);
    let mut c = client(&h);
    let overrides = json!({"identity": OTHER, "season": 1, "titles": every_title()});
    assert_eq!(approve(&mut c, &id, overrides), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let folder = "Stand-in Again (2012) {tmdb-900208}/Season 01/Stand-in Again (2012)";
    let filed: BTreeSet<String> =
        ["S01E01 - Alpha", "S01E02-E03", "S01E04 - Delta"].map(|code| format!("{folder} - {code}.mkv")).into();
    assert_eq!(files_under(&h.shows()), filed);
    let fingerprint = h.fingerprint(DISC);
    let session = stored_session(&h, OTHER.id, 1);
    assert_eq!(entries_of(&session, &fingerprint), [(1, 0), (2, 1), (3, 1), (4, 2)]);
    let plans = h.data().join("sessions").join(format!("{}-s01.json", SHOW.id));
    assert!(!plans.exists(), "no session of the plan's show is stored");
}

/// Design part 8.2 (Z22), T43-R13: an approval naming a show whose record the job does not hold fetches it, with the
/// season it names, before it is taken; each URL is asked once, the record is saved with the approval, and the job
/// files under that show.
#[test]
fn an_approval_naming_a_show_not_in_hand_fetches_it_first() {
    let h = harness();
    let id = held(&h);
    answer_other(&h);
    let mut c = client(&h);
    assert_eq!(approve(&mut c, &id, json!({"identity": OTHER, "titles": every_title()})), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!((times(&h, &record_url(OTHER)), times(&h, &season_url(OTHER.id, 1))), (1, 1));
    let folder = "Stand-in Again (2012) {tmdb-900208}/Season 01/Stand-in Again (2012)";
    let filed: BTreeSet<String> =
        ["S01E01 - Alpha", "S01E02-E03", "S01E04 - Delta"].map(|code| format!("{folder} - {code}.mkv")).into();
    assert_eq!(files_under(&h.shows()), filed);
    let status = job_file(&h, &id, "lookup-status.txt");
    for line in ["tmdb tv/900208 200", "season-1 200"] {
        assert!(status.lines().any(|found| found == line), "{line}: {status}");
    }
}

/// Sentence 27 (T43-R13): TMDb does not answer for the show an approval names. The approval is refused, the job stays
/// held, and nothing is written to the job folder.
#[test]
fn an_approval_whose_show_tmdb_does_not_answer_for_is_refused_and_nothing_is_saved() {
    let h = harness();
    let id = held(&h);
    h.http().fail(&record_url(OTHER), TransportError::Timeout);
    let before = folder_bytes(&h, &id);
    let mut c = client(&h);
    let refused = approve(&mut c, &id, json!({"identity": OTHER, "titles": every_title()}));
    let sentence = "TMDb did not answer (no answer within 10 s), so tv 900208 could not be checked; nothing was \
                    changed";
    assert_eq!(refused.as_deref(), Some(sentence));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!(folder_bytes(&h, &id), before);
}

/// Review Focus 3: the engine restarts between the sheet and the approval, so the record held in memory is gone. The
/// approval fetches the show again and the job files.
#[test]
fn an_approval_after_a_restart_fetches_the_show_again() {
    let h = harness();
    let id = held(&h);
    answer_other(&h);
    let mut c = client(&h);
    sheet(&mut c, &id, json!({"identity": OTHER, "season": 1}));
    drop(c);
    h.restart();
    let mut c = client(&h);
    assert_eq!(approve(&mut c, &id, json!({"identity": OTHER, "titles": every_title()})), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(times(&h, &record_url(OTHER)), 2, "the record is fetched again after the restart");
    assert_eq!(files_under(&h.shows()).len(), 3, "{:?}", files_under(&h.shows()));
}

/// Review Focus 3: after a restart TMDb does not answer for the show the sheet was built for. The approval is refused
/// with sentence 27 and nothing is saved.
#[test]
fn an_approval_after_a_restart_with_tmdb_down_is_refused_and_nothing_is_saved() {
    let h = harness();
    let id = held(&h);
    h.http().answer(&record_url(OTHER), 200, OTHER_RECORD.as_bytes());
    h.http().fail(&record_url(OTHER), TransportError::Timeout);
    h.http().answer(&season_url(OTHER.id, 1), 200, OTHER_SEASON.as_bytes());
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({"identity": OTHER, "season": 1}));
    assert_eq!(doc.show.as_ref().map(|show| show.listed.len()), Some(4));
    drop(c);
    h.restart();
    let before = folder_bytes(&h, &id);
    let mut c = client(&h);
    let refused = approve(&mut c, &id, json!({"identity": OTHER, "titles": every_title()}));
    let sentence = "TMDb did not answer (no answer within 10 s), so tv 900208 could not be checked; nothing was \
                    changed";
    assert_eq!(refused.as_deref(), Some(sentence));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!(folder_bytes(&h, &id), before);
}

/// T43-R13, Z4-27: one title is answered as season 2's first episode, which the job's record does not hold. The season
/// 2 URL is asked; TMDb does not have it, so the approval is taken and the file carries no episode name.
#[test]
fn an_approval_naming_another_season_fetches_that_season() {
    let h = harness();
    let id = held(&h);
    h.http().answer(&season_url(SHOW.id, 2), 404, b"");
    let mut c = client(&h);
    let overrides = json!({"season": 1, "titles": [episodes(0, 2, &[1]), episodes(1, 1, &[2, 3]), episodes(2, 1, &[4]),
                                                   not_wanted(4)]});
    assert_eq!(approve(&mut c, &id, overrides), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(times(&h, &season_url(SHOW.id, 2)), 1);
    let filed: BTreeSet<String> = [
        format!("{SHOW_FOLDER}/Season 02/{STEM} - S02E01.mkv"),
        episode_file("S01E02-E03", None),
        episode_file("S01E04", Some("Fourth")),
    ]
    .into();
    assert_eq!(files_under(&h.shows()), filed);
    assert!(job_file(&h, &id, "lookup-status.txt").lines().any(|line| line == "season-2 404"));
}

/// Fix round 1, item 3 (T43-R13): an approval naming another show asks that show for the seasons the answers name
/// only, never for the plan's season numbers, which are the plan's show's. The disc is TheDiscDB's mapped season 1,
/// held because no Shows folder is set; the answers give `OTHER`'s season 2.
#[test]
fn an_approval_naming_another_show_asks_the_answered_seasons_only() {
    const MAPPED: &str = "standin-mapped";
    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    answer_show(&h);
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d1.json")).unwrap();
    h.answer_disc(MAPPED, &body);
    h.insert("tok0", MAPPED);
    let id = format!("{}-1", h.fingerprint(MAPPED).to_ascii_lowercase());
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let plan = h.record(&id).plan.unwrap();
    assert_eq!(lazymkv_core::plan::season::plan_seasons(&plan), [1], "the plan names season 1");
    h.http().answer(&record_url(OTHER), 200, OTHER_RECORD.as_bytes());
    h.http().answer(&season_url(OTHER.id, 2), 404, b"");
    let mut c = client(&h);
    let titles = json!([episodes(0, 2, &[1]), episodes(1, 2, &[2, 3]), episodes(2, 2, &[4])]);
    assert_eq!(approve(&mut c, &id, json!({"identity": OTHER, "titles": titles})), None);
    ended(&h, &id);
    assert_eq!((times(&h, &record_url(OTHER)), times(&h, &season_url(OTHER.id, 2))), (1, 1));
    assert_eq!(times(&h, &season_url(OTHER.id, 1)), 0, "the plan's season 1 is not OTHER's to ask");
    let message = h.record(&id).message.unwrap_or_default();
    assert!(!message.contains("could not be fetched again"), "{message}");
}

/// Sentence 24 (T43-R12): `approve` with no answer while an episode has no number is refused; the job stays held.
#[test]
fn approve_is_refused_while_an_episode_has_no_number() {
    let h = harness();
    let id = held(&h);
    let mut c = client(&h);
    let refused = c.err("review_action", json!({"job": id, "action": "approve"}));
    let sentence = format!("job {id} has titles with no episode number yet. Answer them with: lazymkvctl review {id}");
    assert_eq!(refused, sentence);
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert!(!h.job_dir(&id).join("review.json").exists());
}

/// T43-E58 (design part 8.3): `approve` with no answer on a job held for `tv_unmapped` whose document cannot be built
/// (its scan.txt is gone) is refused with the build's error: the plan's suggestions are not filed, nothing is saved,
/// and the job stays held.
#[test]
fn approve_with_no_sheet_does_not_file_suggestions() {
    let h = harness();
    let id = held(&h);
    let scan = h.job_dir(&id).join("scan.txt");
    fs::remove_file(&scan).unwrap();
    let (before, transitions) = (folder_bytes(&h, &id), h.transitions(&id).len());
    let mut c = client(&h);
    let refused = c.err("review_action", json!({"job": id, "action": "approve"}));
    assert!(refused.starts_with(&format!("{}: ", scan.display())), "{refused}");
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!((folder_bytes(&h, &id), h.transitions(&id).len()), (before, transitions));
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
}

/// Puts in a disc whose first title TheDiscDB numbers 1 and names "Fifth", which TMDb gives to episode 5; its other
/// titles are the mapped season's. The held job's ID.
fn held_misnumbered(h: &Harness) -> String {
    const MISNUMBERED: &str = "standin-misnumbered";
    answer_show(h);
    let mapped = fs::read_to_string(h.tools().join("thediscdb-season-d1.json")).unwrap();
    h.answer_disc(MISNUMBERED, &mapped.replace(r#""title":"First""#, r#""title":"Fifth""#));
    let id = common::held(h, MISNUMBERED);
    h.settle();
    id
}

/// The reasons of each title's decision, in the record's order.
fn decision_reasons(h: &Harness, id: &str) -> Vec<Vec<ReviewReason>> {
    h.record(id).titles.iter().filter_map(|title| Some(title.decision.as_ref()?.reviews.clone())).collect()
}

/// PU-2: a disc that was filed wrongly before has its file in the library under TheDiscDB's number, so its new job
/// holds `episode_misnumbered` and `path_collision` both. The sheet says nothing of that file, which the title will
/// not replace, and the numbers the names fit file the title beside it with no collision answer.
#[test]
fn a_misnumbered_title_whose_old_path_is_taken_files_with_no_collision_answer() {
    let h = harness();
    let earlier = in_shows(&h, &episode_file("S01E01", Some("Fifth")));
    fs::create_dir_all(earlier.parent().unwrap()).unwrap();
    fs::write(&earlier, b"filed before").unwrap();
    let id = held_misnumbered(&h);
    let both = vec![ReviewReason::EpisodeMisnumbered, ReviewReason::PathCollision];
    assert_eq!(decision_reasons(&h, &id), [both, vec![], vec![]]);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({}));
    let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
    assert_eq!(kinds, [PointKind::Titles]);
    let line = doc.titles[0].episode.as_ref().unwrap();
    assert_eq!((line.episodes.as_slice(), line.suggested), (&[5][..], true));
    assert!(approve(&mut c, &id, json!({})).is_some());
    let answers = json!({"titles": [episodes(0, 1, &[5]), episodes(1, 1, &[2, 3]), episodes(2, 1, &[4])]});
    assert_eq!(approve(&mut c, &id, answers), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let filed: BTreeSet<String> =
        [("S01E01", "Fifth"), ("S01E02-E03", "Second and Third"), ("S01E04", "Fourth"), ("S01E05", "Fifth")]
            .map(|(code, name)| episode_file(code, Some(name)))
            .into();
    assert_eq!(files_under(&h.shows()), filed);
    assert_eq!(fs::read(&earlier).unwrap(), b"filed before");
}

/// PU-2: the season's first disc files episodes 1 to 4. TheDiscDB numbers the second disc's first title 5 and names it
/// "First", which TMDb gives to episode 1: the sheet proposes 1 and says that the earlier disc has it.
#[test]
fn a_proposed_number_the_first_disc_holds_is_said_on_the_second_discs_sheet() {
    const SECOND: &str = "standin-second";
    let all = ["movie-direct", "tv-mapped-season", "tv-mapped-season-d2"];
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    answer_show(&h);
    h.insert("tok0", DISC);
    let first = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    ended_once(&h, &first);
    assert_eq!(h.state_of(&first), "Filed", "{:?}", h.record(&first).message);
    let mapped = fs::read_to_string(h.tools().join("thediscdb-season-d2.json")).unwrap();
    assert_eq!(mapped.matches(r#""title":"Fifth""#).count(), 1, "{mapped}");
    h.answer_disc(SECOND, &mapped.replace(r#""title":"Fifth""#, r#""title":"First""#));
    h.insert("tok1", SECOND);
    let id = format!("{}-1", h.fingerprint(SECOND).to_ascii_lowercase());
    ended_once(&h, &id);
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({}));
    let line = "name to episode 1; another disc of this season has already taken episode 1.";
    assert!(doc.points[0].sentence.ends_with(line), "{}", doc.points[0].sentence);
}

/// PU-2: `approve` with no answer on a job held for `episode_misnumbered` whose document cannot be built (its scan.txt
/// is gone) is refused with the build's error, as one held for `tv_unmapped` is: TheDiscDB's wrong numbers are not
/// filed, nothing is saved, and the job stays held.
#[test]
fn approve_with_no_sheet_does_not_file_misnumbered_episodes() {
    let h = harness();
    let id = held_misnumbered(&h);
    assert_eq!(decision_reasons(&h, &id), [vec![ReviewReason::EpisodeMisnumbered], vec![], vec![]]);
    let scan = h.job_dir(&id).join("scan.txt");
    fs::remove_file(&scan).unwrap();
    let (before, transitions) = (folder_bytes(&h, &id), h.transitions(&id).len());
    let mut c = client(&h);
    let refused = c.err("review_action", json!({"job": id, "action": "approve"}));
    assert!(refused.starts_with(&format!("{}: ", scan.display())), "{refused}");
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!((folder_bytes(&h, &id), h.transitions(&id).len()), (before, transitions));
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
}

/// Puts in the mapped season's disc with its extra of 27 minutes numbered by TheDiscDB as episodes 5 and 6, which
/// TMDb gives 88 minutes together. The held job's ID.
fn held_length_off(h: &Harness) -> String {
    const LENGTH_OFF: &str = "standin-length-off";
    const EXTRA: &str = r#""title":"Making the Stand-ins","type":"Extra""#;
    const NUMBERED: &str = r#""title":"Making the Stand-ins","type":"Episode","season":"1","episode":"5-6""#;
    answer_show(h);
    let mapped = fs::read_to_string(h.tools().join("thediscdb-season-d1.json")).unwrap();
    assert_eq!(mapped.matches(EXTRA).count(), 1, "{mapped}");
    h.answer_disc(LENGTH_OFF, &mapped.replace(EXTRA, NUMBERED));
    let id = common::held(h, LENGTH_OFF);
    h.settle();
    id
}

/// PU-2: a mapped title that runs far shorter than TMDb gives its number is held for `episode_length_off`. The number
/// stands, so `approve` with no answer files it under that number.
#[test]
fn an_extra_numbered_as_an_episode_is_held_and_filed_when_approved() {
    let h = harness();
    let id = held_length_off(&h);
    let off = vec![ReviewReason::EpisodeLengthOff];
    assert_eq!(decision_reasons(&h, &id), [vec![], vec![], vec![], off.clone()]);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({}));
    let reasons: Vec<&[ReviewReason]> = doc.points.iter().map(|point| point.reasons.as_slice()).collect();
    assert_eq!(reasons, [off.as_slice()]);
    let line = "this title runs 27 min, and TMDb gives 1 h 28 min for season 1, episodes 5 to 6.";
    assert!(doc.points[0].sentence.ends_with(line), "{}", doc.points[0].sentence);
    assert_eq!(approve(&mut c, &id, json!({})), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let filed: BTreeSet<String> = [
        ("S01E01", "First"),
        ("S01E02-E03", "Second and Third"),
        ("S01E04", "Fourth"),
        ("S01E05-E06", "Making the Stand-ins"),
    ]
    .map(|(code, name)| episode_file(code, Some(name)))
    .into();
    assert_eq!(files_under(&h.shows()), filed);
}

/// PU-2: the length was measured against the plan's show's list, so an approval that names another show does not
/// approve `episode_length_off`: a title that does not fit that list either is held once more, and the next approval,
/// which answers a sheet of that show, files it.
#[test]
fn an_approval_naming_another_show_does_not_approve_an_episodes_length() {
    let h = harness();
    let id = held_length_off(&h);
    // The other show's season 1 is the mapped season's: eight episodes of 44 minutes.
    let record = OTHER_RECORD.replace(r#""episode_count":4"#, r#""episode_count":8"#);
    h.http().answer(&record_url(OTHER), 200, record.as_bytes());
    let season = fs::read(h.tools().join("tmdb-season-answer.json")).unwrap();
    h.http().answer(&season_url(OTHER.id, 1), 200, &season);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({"identity": OTHER}));
    let said = |point: &lazymkv_core::review_doc::Point| point.reasons.contains(&ReviewReason::EpisodeLengthOff);
    assert!(!doc.points.iter().any(said), "{:?}", doc.points);
    let off = vec![ReviewReason::EpisodeLengthOff];
    assert_eq!(approve(&mut c, &id, json!({"identity": OTHER})), None);
    assert_eq!(common::stopped_after(&h, &id, 2), "NeedsReview", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(common::decided_reasons(&h, &id), [off.clone(), off]);
    assert_eq!(h.record(&id).plan.and_then(|plan| plan.identity.tmdb), Some(OTHER));
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
    assert_eq!(approve(&mut c, &id, json!({})), None);
    assert_eq!(common::stopped_after(&h, &id, 3), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    let folder = "Stand-in Again (2012) {tmdb-900208}/Season 01/Stand-in Again (2012)";
    let filed: BTreeSet<String> = ["S01E01 - First", "S01E02-E03", "S01E04 - Fourth", "S01E05-E06"]
        .map(|code| format!("{folder} - {code}.mkv"))
        .into();
    assert_eq!(files_under(&h.shows()), filed);
}

/// T43-E61: the unknown TV disc answered with a film alone, no title given the film, is refused; the job stays held
/// and nothing is saved.
#[test]
fn a_film_given_alone_on_a_tv_disc_is_refused() {
    let h = harness();
    let id = held(&h);
    h.http().answer(&record_url(FILM), 200, &fs::read(h.tools().join("tmdb-movie-answer.json")).unwrap());
    let (before, transitions) = (folder_bytes(&h, &id), h.transitions(&id).len());
    let mut c = client(&h);
    let sentence =
        format!("job {id} has no title that is the movie yet. Answer the titles with: lazymkvctl review {id}");
    assert_eq!(approve(&mut c, &id, json!({"identity": FILM})), Some(sentence));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!((folder_bytes(&h, &id), h.transitions(&id).len()), (before, transitions));
}

/// A disc TheDiscDB maps with episode numbers and no season is held, approved with `overrides` and filed: the harness
/// and the job's ID.
fn mapped_without_a_season_filed(overrides: Value) -> (Harness, String) {
    const NO_SEASON: &str = "standin-no-season";
    let h = harness();
    answer_show(&h);
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d1.json")).unwrap().replace(r#""season":"1","#, "");
    h.answer_disc(NO_SEASON, &body);
    h.insert("tok0", NO_SEASON);
    let id = format!("{}-1", h.fingerprint(NO_SEASON).to_ascii_lowercase());
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let mut c = client(&h);
    assert_eq!(approve(&mut c, &id, overrides), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    (h, id)
}

/// Design part 8.6 (T34-E12 lifted): a disc TheDiscDB maps with episode numbers and no season is held; a season answer
/// alone fills the titles' season, and the job files.
#[test]
fn a_season_answer_alone_files_a_mapped_disc_whose_season_was_not_known() {
    let (h, _) = mapped_without_a_season_filed(json!({"season": 1}));
    // TheDiscDB's map names each episode, so these files carry the names engine_tv.rs's mapped test files.
    let filed: BTreeSet<String> = [("S01E01", "First"), ("S01E02-E03", "Second and Third"), ("S01E04", "Fourth")]
        .map(|(code, name)| episode_file(code, Some(name)))
        .into();
    assert_eq!(files_under(&h.shows()), filed);
}

/// F1's rule for an approval (T43-R11): one title of the same disc is named beside the season, and the others are
/// named as they stand, in the answered season, so review.json holds a role for every title.
#[test]
fn an_approval_naming_one_title_beside_lines_that_stand_names_the_others() {
    let (h, id) = mapped_without_a_season_filed(json!({"season": 1, "titles": [episodes(2, 1, &[5])]}));
    let filed: BTreeSet<String> = [("S01E01", "First"), ("S01E02-E03", "Second and Third"), ("S01E05", "Fifth")]
        .map(|(code, name)| episode_file(code, Some(name)))
        .into();
    assert_eq!(files_under(&h.shows()), filed);
    let review: Value = serde_json::from_str(&job_file(&h, &id, "review.json")).unwrap();
    let named = json!([episodes(0, 1, &[1]), episodes(1, 1, &[2, 3]), episodes(2, 1, &[5])]);
    assert_eq!(review["overrides"]["titles"], named);
}

/// Sentence 21 (Z4-12): two titles given one episode are refused by the engine, and nothing is saved.
#[test]
fn two_titles_given_one_episode_are_refused_by_the_engine() {
    let h = harness();
    let id = held(&h);
    let before = folder_bytes(&h, &id);
    let mut c = client(&h);
    let titles = json!([episodes(0, 1, &[1]), episodes(1, 1, &[1]), episodes(2, 1, &[4]), not_wanted(4)]);
    let refused = approve(&mut c, &id, json!({"identity": SHOW, "titles": titles}));
    let sentence = format!("job {id}: titles 0 and 1 both name season 1 episode 1. One episode is one file.");
    assert_eq!(refused, Some(sentence));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!(folder_bytes(&h, &id), before);
}

/// Design part 8.6, sentence 28: with no Shows folder set, a TV job answered in full is held again: the approval is
/// persisted, the job is held after it, review.json holds the answers, and the sheet's lines stand as answered. Its
/// episodes point says why nothing was filed.
#[test]
fn a_tv_job_with_no_shows_folder_is_held_again_and_says_so() {
    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let id = held(&h);
    let mut c = client(&h);
    let first = h.transitions(&id).len();
    assert_eq!(approve(&mut c, &id, json!({"identity": SHOW, "titles": every_title()})), None);
    let held_again = |h: &Harness| {
        let after: Vec<_> = h.transitions(&id).into_iter().skip(first).collect();
        let approved = after.iter().position(|line| matches!(line.event, Some(Event::ReviewApproved { .. })));
        approved.is_some_and(|at| after[at + 1..].iter().any(|line| line.new.as_str() == "NeedsReview"))
    };
    h.wait("the job is held again", |h| held_again(h) || h.state_of(&id) == "Filed" || h.state_of(&id) == "Failed");
    h.settle();
    assert!(held_again(&h), "{:?}", h.transitions(&id));
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let review: Value = serde_json::from_str(&job_file(&h, &id, "review.json")).unwrap();
    assert_eq!(review["overrides"]["titles"], every_title());
    let doc = sheet(&mut c, &id, json!({}));
    let stand: Vec<(u32, String, bool)> = doc
        .titles
        .iter()
        .map(|title| {
            let item = title.items.iter().find(|item| item.kind == lazymkv_core::review_doc::ItemKind::Episode);
            let suggested = title.episode.as_ref().is_some_and(|line| line.suggested);
            (title.scan_title, item.map(|item| item.stands.clone()).unwrap_or_default(), suggested)
        })
        .collect();
    let answered = [(0, "1", false), (1, "2-3", false), (2, "4", false), (4, "not_wanted", false)];
    assert_eq!(stand, answered.map(|(title, word, suggested)| (title, word.to_string(), suggested)));
    let point = doc.points.iter().find(|point| point.kind == PointKind::Titles);
    let point = point.unwrap_or_else(|| panic!("the episodes point: {}", serde_json::to_string_pretty(&doc).unwrap()));
    let why = "Nothing was filed: no Shows folder is set. Set tv_root, then answer this review.";
    assert!(point.sentence.contains(why), "{}", point.sentence);
    // Setting the folder is not an answer on the sheet: the point takes none, and the head line counts it as open.
    assert!(!point.answerable, "{point:?}");
    let head = lazymkv_core::review_doc::render(&doc).lines().next().unwrap().to_string();
    assert!(head.ends_with("One point is open and cannot be answered yet."), "{head}");
    assert!(files_under(h.library()).is_empty(), "{:?}", files_under(h.library()));
    // The answers were saved, so once the folder is set an approval that answers nothing files the episodes.
    let own = || serde_json::from_str::<Value>(&job_file(&h, &id, "settings.json")).unwrap();
    let mut settings = own();
    assert_eq!(settings["tv_root"], Value::Null);
    fs::create_dir_all(h.shows()).unwrap();
    c.ok("settings_set", json!({"tv_root": h.shows().to_str().unwrap()}));
    let doc = sheet(&mut c, &id, json!({}));
    let text = lazymkv_core::review_doc::render(&doc);
    assert!(!text.contains("Shows folder"), "{text}");
    assert!(text.contains("Files as:"), "{text}");
    approve_and_file(&h, &mut c, &id, json!({}));
    assert_eq!(files_under(&h.shows()), mapped_files());
    assert_eq!(h.job_ids(), [id.clone()]);
    settings["tv_root"] = json!(h.shows().to_str().unwrap());
    assert_eq!(own(), settings, "only the one folder is taken");
}

/// The folder is set before the first answer: the approval that names the show takes it, and nothing is held twice.
#[test]
fn a_show_held_with_no_shows_folder_files_with_its_first_answers_once_it_is_set() {
    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let id = held(&h);
    let mut c = client(&h);
    fs::create_dir_all(h.shows()).unwrap();
    c.ok("settings_set", json!({"tv_root": h.shows().to_str().unwrap()}));
    approve_and_file(&h, &mut c, &id, json!({"identity": SHOW, "titles": every_title()}));
    assert_eq!(files_under(&h.shows()), mapped_files());
    let holds = h.transitions(&id).iter().filter(|line| line.new.as_str() == "NeedsReview").count();
    assert_eq!(holds, 1);
}

/// Review point 4: the engine stops right after the approval is persisted. After the restart the job files the same
/// episodes the answers named, and the stored session holds them.
#[test]
fn a_restart_between_the_approval_and_the_decision_files_the_same_episodes() {
    let h = harness();
    let id = held(&h);
    let mut c = client(&h);
    h.stop_at_event(|event| matches!(event, Event::ReviewApproved { .. }));
    let overrides = json!({"identity": SHOW, "season": 1, "titles": every_title()});
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": overrides}));
    h.stopped_at_event("ReviewApproved");
    drop(c);
    h.restart();
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()), mapped_files());
    let session = stored_session(&h, SHOW.id, 1);
    assert_eq!(entries_of(&session, &h.fingerprint(DISC)), [(1, 0), (2, 1), (3, 1), (4, 2)]);
    let record = h.record(&id);
    let decisions = record.titles.iter().filter_map(|title| title.decision.as_ref());
    let reasons: Vec<ReviewReason> = decisions.flat_map(|decision| decision.reviews.clone()).collect();
    assert!(reasons.is_empty(), "{reasons:?}");
}

/// The scenarios of the film disc that also holds three episode-length titles: `movie-direct`'s volume, the show's
/// TMDb answers of `tv-mapped-season` and `movie-direct-episodes`' scan, which no search finds.
const EPISODES: [&str; 3] = ["movie-direct", "tv-mapped-season", "movie-direct-episodes"];
/// The film `movie-direct`'s TMDb answers describe.
const FILM: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };

/// A harness with a Shows folder over `EPISODES`.
fn episodes_harness() -> Harness {
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &EPISODES, json!({}))
}

/// Waits until the job `id` is held, failed or filed, and settles.
fn ended_once(h: &Harness, id: &str) {
    h.wait("the job ends", |h| {
        h.job_ids().contains(&id.to_string()) && ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(id).as_str())
    });
    h.settle();
}

/// Puts `DISC` in again, after the job before it is gone: the new job's ID, ended.
fn put_in_again(h: &Harness, number: u32) -> String {
    h.remove("tok0");
    h.insert("tok0", DISC);
    let id = format!("{}-{number}", h.fingerprint(DISC).to_ascii_lowercase());
    ended_once(h, &id);
    id
}

/// The disc's remembered file as JSON, None when there is none.
fn remembered_file(h: &Harness) -> Option<Value> {
    let path = h.data().join("remembered").join(format!("{}.json", h.fingerprint(DISC)));
    fs::read_to_string(path).ok().map(|text| serde_json::from_str(&text).unwrap())
}

/// The keys of `movie-direct-episodes`' titles whose rip is on staging for the job (`on_staging`).
fn ripped_keys(h: &Harness, id: &str) -> Vec<String> {
    on_staging(h, id, &["t00-00800", "t01-00801", "t02-00802", "t03-00803"])
}

/// Those of `keys` whose rip is on staging for the job: `<staging>/<id>/rip/<key>/title_tNN.mkv`.
fn on_staging(h: &Harness, id: &str, keys: &[&str]) -> Vec<String> {
    let there = |key: &str| {
        let file = format!("title_{}.mkv", &key[..3]);
        h.staging().join(id).join("rip").join(key).join(file).is_file()
    };
    keys.iter().filter(|key| there(key)).map(|key| key.to_string()).collect()
}

/// A discard with `remember` and the job's wait for `Discarded`.
fn discard_remembering(c: &mut Client, h: &Harness, id: &str, identity: TmdbIdentity) {
    assert_eq!(c.ok("discard", json!({"job": id, "remember": identity})), Value::Null);
    h.wait("Discarded", |h| h.state_of(id) == "Discarded");
    h.settle();
}

/// The remembered file `discard` writes: the disc's fingerprint, the identity and no title.
fn identity_only(h: &Harness, identity: TmdbIdentity) -> Value {
    json!({"format": "lazymkv remembered v1", "fingerprint": h.fingerprint(DISC), "tmdb": identity, "titles": []})
}

/// Z4-9, T43-R18 (design part 8.4): a film disc that holds three episode-length titles is planned as a film, and only
/// the long title is ripped. Discarded with its show remembered, the same disc put in again is planned as TV by the
/// owner's identity, and its titles, the three of 44 minutes among them, are ripped and held for their episodes.
#[test]
fn a_job_discarded_with_its_show_remembered_is_planned_as_tv() {
    let h = episodes_harness();
    h.insert("tok0", DISC);
    let first = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    ended_once(&h, &first);
    assert_eq!(h.state_of(&first), "NeedsReview", "{:?}", h.record(&first).message);
    let plan = h.record(&first).plan.expect("a plan");
    assert_eq!((plan.kind, plan.identity.tmdb), (lazymkv_core::lookup::Kind::Movie, None));
    assert_eq!(ripped_keys(&h, &first), ["t00-00800"]);
    answer_show(&h);
    let count = asked(&h).len();
    let mut c = client(&h);
    discard_remembering(&mut c, &h, &first, SHOW);
    assert_eq!(asked(&h).len(), count, "a discard asks TMDb nothing (T43-R18)");
    assert_eq!(remembered_file(&h), Some(identity_only(&h, SHOW)));
    let second = put_in_again(&h, 2);
    assert_eq!(h.state_of(&second), "NeedsReview", "{:?}", h.record(&second).message);
    let plan = h.record(&second).plan.expect("a plan");
    assert_eq!(plan.kind, lazymkv_core::lookup::Kind::Tv);
    assert_eq!(plan.kind_source, lazymkv_core::plan::KindSource::Owner);
    assert_eq!(plan.identity.tmdb, Some(SHOW));
    // The TV plan rips every title the planner takes for an episode: the three of 44 minutes and the long one.
    assert_eq!(ripped_keys(&h, &second), ["t00-00800", "t01-00801", "t02-00802", "t03-00803"]);
    let seconds: Vec<Option<u32>> = plan.titles.iter().map(|title| title.seconds).collect();
    assert_eq!(seconds, [Some(7080), Some(2640), Some(2640), Some(2640)]);
    let reasons: Vec<ReviewReason> =
        h.record(&second).titles.iter().filter_map(|t| t.decision.as_ref()).flat_map(|d| d.reviews.clone()).collect();
    assert!(reasons.contains(&ReviewReason::TvUnmapped), "{reasons:?}");
    // Design part 8.4: its sheet has the show in place.
    let doc = sheet(&mut c, &second, json!({}));
    assert!(doc.tv && doc.show.is_some());
    assert_eq!(doc.identity.tmdb, Some(SHOW));
}

/// Z4-35: the unknown TV disc discarded with a film remembered is planned as that film when it is put in again.
#[test]
fn a_tv_job_discarded_with_a_film_remembered_is_planned_as_a_film() {
    let h = harness();
    let first = held(&h);
    h.http().answer(&record_url(FILM), 200, &fs::read(h.tools().join("tmdb-movie-answer.json")).unwrap());
    let mut c = client(&h);
    discard_remembering(&mut c, &h, &first, FILM);
    assert_eq!(remembered_file(&h), Some(identity_only(&h, FILM)));
    let second = put_in_again(&h, 2);
    let plan = h.record(&second).plan.unwrap_or_else(|| panic!("a plan: {:?}", h.record(&second).message));
    assert_eq!(plan.kind, lazymkv_core::lookup::Kind::Movie);
    assert_eq!(plan.kind_source, lazymkv_core::plan::KindSource::Owner);
    assert_eq!(plan.identity.tmdb, Some(FILM));
}

/// Sentence 29's refusal: a filed job is not discarded with an identity, and nothing of it or of the disc's remembered
/// file changes.
#[test]
fn a_filed_job_cannot_be_discarded_with_an_identity() {
    let h = harness();
    let id = held(&h);
    let mut c = client(&h);
    assert_eq!(approve(&mut c, &id, json!({"identity": SHOW, "titles": every_title()})), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let (remembered, folder) = (remembered_file(&h), folder_bytes(&h, &id));
    let rips = on_staging(&h, &id, &KEYS);
    assert_eq!(rips, KEYS, "every rip is kept after filing");
    let refusal = format!("job {id} is Filed: only a held job can be discarded with an identity to remember");
    assert_eq!(c.err("discard", json!({"job": id, "remember": OTHER})), refusal);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!((remembered_file(&h), folder_bytes(&h, &id)), (remembered, folder));
    assert_eq!(on_staging(&h, &id, &KEYS), rips, "no rip is deleted");
    // A job that does not exist is refused as no job.
    let missing = c.err("discard", json!({"job": "no-such-job", "remember": OTHER}));
    assert_eq!(missing, "no job no-such-job");
}

/// A discard with no identity is as before: the job is discarded and no remembered file is written.
#[test]
fn a_discard_without_an_identity_is_as_before() {
    let h = harness();
    let id = held(&h);
    let mut c = client(&h);
    assert_eq!(c.ok("discard", json!({"job": id})), Value::Null);
    h.wait("Discarded", |h| h.state_of(&id) == "Discarded");
    h.settle();
    assert_eq!(remembered_file(&h), None);
    assert!(!h.data().join("remembered").exists(), "no remembered folder is made");
}

/// T43-R18: a remembered file that cannot be written refuses the discard with the write's error, and the job stays
/// held with everything it had. Once the file can be written, the same discard goes through.
#[test]
fn a_remembered_file_that_cannot_be_written_refuses_the_discard() {
    let h = harness();
    let id = held(&h);
    let blocker = h.data().join("remembered");
    fs::write(&blocker, "a file").unwrap();
    let (before, transitions) = (folder_bytes(&h, &id), h.transitions(&id).len());
    assert_eq!(on_staging(&h, &id, &KEYS), KEYS);
    let mut c = client(&h);
    let refusal = c.err("discard", json!({"job": id, "remember": SHOW}));
    assert!(refusal.starts_with(&format!("{}: ", blocker.display())), "{refusal}");
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!((folder_bytes(&h, &id), h.transitions(&id).len()), (before, transitions));
    assert_eq!(on_staging(&h, &id, &KEYS), KEYS, "no rip is deleted");
    fs::remove_file(&blocker).unwrap();
    discard_remembering(&mut c, &h, &id, SHOW);
    assert_eq!(remembered_file(&h), Some(identity_only(&h, SHOW)));
}

/// T43-R17: a discard with an identity replaces the disc's remembered file with no title, and a filed job replaces it
/// with its own titles; a discard without an identity and a job that is only held change nothing.
#[test]
fn only_a_discard_with_an_identity_or_a_filed_job_replaces_a_file_with_no_title() {
    let h = harness();
    let first = held(&h);
    let mut c = client(&h);
    discard_remembering(&mut c, &h, &first, SHOW);
    assert_eq!(remembered_file(&h), Some(identity_only(&h, SHOW)));
    // The second job of the disc is held: the file stays as it was.
    let second = put_in_again(&h, 2);
    assert_eq!(h.state_of(&second), "NeedsReview", "{:?}", h.record(&second).message);
    assert_eq!(remembered_file(&h), Some(identity_only(&h, SHOW)));
    // A discard of that job with no identity leaves it too.
    assert_eq!(c.ok("discard", json!({"job": second})), Value::Null);
    h.wait("Discarded", |h| h.state_of(&second) == "Discarded");
    h.settle();
    assert_eq!(remembered_file(&h), Some(identity_only(&h, SHOW)));
    // A discard with another identity replaces it.
    let third = put_in_again(&h, 3);
    discard_remembering(&mut c, &h, &third, OTHER);
    assert_eq!(remembered_file(&h), Some(identity_only(&h, OTHER)));
    // A job that is filed replaces it with its own decisions.
    answer_other(&h);
    let fourth = put_in_again(&h, 4);
    assert_eq!(approve(&mut c, &fourth, json!({"identity": OTHER, "season": 1, "titles": every_title()})), None);
    ended(&h, &fourth);
    assert_eq!(h.state_of(&fourth), "Filed", "{:?}", h.record(&fourth).message);
    let file = remembered_file(&h).expect("the file");
    assert_eq!(file["tmdb"], json!(OTHER));
    assert_eq!(file["titles"].as_array().map(Vec::len), Some(4), "{file}");
}

/// `SHOW`'s season 2: four episodes of 44 minutes, with made-up names.
const SEASON_TWO: &str = r#"{"season_number":2,"episodes":[
    {"episode_number":1,"name":"Later One","runtime":44},{"episode_number":2,"name":"Later Two","runtime":44},
    {"episode_number":3,"name":"Later Three","runtime":44},{"episode_number":4,"name":"Later Four","runtime":44}]}"#;

/// The keys of the four titles `held` rips.
const KEYS: [&str; 4] = ["t00-00801", "t01-00802", "t02-00803", "t03-00810"];

/// The bytes each title's remux writes once `remux_by_title` has run: `lazymkv-remux <key>`.
fn remux_bytes(key: &str) -> Vec<u8> {
    format!("lazymkv-remux {key}").into_bytes()
}

/// The stand-in mkvmerge's remux made to write each title's own bytes (`remux_bytes`) in place of the one placeholder
/// file, so a test can tell which title's file is at a path. Every other answer of the scenario stays.
fn remux_by_title(h: &Harness) {
    let path = h.tools().join("mkvmerge.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let responses = scenario["responses"].as_array_mut().unwrap();
    let remux = |response: &Value| response["args_contain"] == json!(["--gui-mode", "-o"]);
    let at = responses.iter().position(remux).expect("the scenario's remux answer");
    let generic = responses.remove(at);
    for (n, key) in KEYS.iter().enumerate() {
        let file = format!("remux-{key}.mkv");
        fs::write(h.tools().join(&file), remux_bytes(key)).unwrap();
        let mut answer = generic.clone();
        answer["args_contain"] = json!(["--gui-mode", "-o", key]);
        answer["creates"] = json!([{"arg_after": "-o", "copy_from": file}]);
        responses.insert(at + n, answer);
    }
    fs::write(&path, scenario.to_string()).unwrap();
}

/// Task 7's filed job: the held disc approved with every title's answer and filed as `mapped_files`, each file holding
/// its title's own bytes. The job's ID and a client.
fn filed_tv(h: &Harness) -> (String, Client) {
    remux_by_title(h);
    let id = held(h);
    let mut c = client(h);
    assert_eq!(approve(&mut c, &id, json!({"identity": SHOW, "titles": every_title()})), None);
    ended(h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()), mapped_files());
    (id, c)
}

/// Sends `refinalise` with `overrides`, which must be taken, and waits for the re-filing's end: the job's state.
fn refile(h: &Harness, c: &mut Client, id: &str, overrides: Value) -> String {
    let request = json!({"job": id, "action": "refinalise", "overrides": overrides});
    match c.request("review_action", request) {
        lazymkv_core::ipc::Reply::Ok { .. } => {}
        other => panic!("refinalise was refused: {other:?}"),
    }
    common::refiling_end(h, id, 1)
}

/// The folders job.log says `key` removed (sentence 30's first form), as paths.
fn removed_by(h: &Harness, id: &str, key: &str) -> Vec<std::path::PathBuf> {
    let head = format!("{key}: removed the empty folder ");
    let log = job_file(h, id, "job.log");
    log.lines().filter_map(|line| line.strip_prefix(&head)).map(std::path::PathBuf::from).collect()
}

/// The bytes of the file `name` under the Shows folder.
fn shows_bytes(h: &Harness, name: &str) -> Vec<u8> {
    fs::read(h.shows().join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// Design part 8.7: a fix-after gives title 2 episode 5 in place of 4. The new file is filed and the job's old one is
/// deleted, job.log names it, and the stored session holds the disc's episodes 1, 2, 3 and 5. The season folder holds
/// other files, so it stays and no folder is named.
#[test]
fn a_fix_after_changes_an_episode_number_and_the_file_moves() {
    let h = harness();
    let (id, mut c) = filed_tv(&h);
    let old = in_shows(&h, &episode_file("S01E04", Some("Fourth")));
    assert_eq!(refile(&h, &mut c, &id, json!({"titles": [episodes(2, 1, &[5])]})), "Filed", "{:?}", h.record(&id));
    let mut filed = mapped_files();
    filed.remove(&episode_file("S01E04", Some("Fourth")));
    filed.insert(episode_file("S01E05", Some("Fifth")));
    assert_eq!(files_under(&h.shows()), filed);
    assert_eq!(shows_bytes(&h, &episode_file("S01E05", Some("Fifth"))), remux_bytes("t02-00803"));
    let head = format!("t02-00803: deleted the job's earlier file {}; ", old.display());
    let log = job_file(&h, &id, "job.log");
    assert_eq!(log.lines().filter(|line| line.starts_with(&head)).count(), 1, "{log}");
    assert!(KEYS.iter().all(|key| removed_by(&h, &id, key).is_empty()), "{log}");
    let session = stored_session(&h, SHOW.id, 1);
    let entries = entries_of(&session, &h.fingerprint(DISC));
    let episodes: Vec<u32> = entries.into_iter().map(|(episode, _)| episode).collect();
    assert_eq!(episodes, [1, 2, 3, 5]);
}

/// Z4-16 (sentence 30): a fix-after moves every episode to season 2. The last old file's delete leaves "Season 01"
/// empty, so it is removed and job.log says so; the show folder holds "Season 02" and stays.
#[test]
fn a_fix_after_that_moves_every_episode_to_another_season_removes_the_empty_season_folder() {
    let h = harness();
    let (id, mut c) = filed_tv(&h);
    h.http().answer(&season_url(SHOW.id, 2), 200, SEASON_TWO.as_bytes());
    let titles = json!([episodes(0, 2, &[1]), episodes(1, 2, &[2, 3]), episodes(2, 2, &[4])]);
    let state = refile(&h, &mut c, &id, json!({"season": 2, "titles": titles}));
    assert_eq!(state, "Filed", "{:?}", h.record(&id).message);
    let in_two = |code: &str| format!("{SHOW_FOLDER}/Season 02/{STEM} - {code}.mkv");
    let filed: BTreeSet<String> =
        [in_two("S02E01 - Later One"), in_two("S02E02-E03"), in_two("S02E04 - Later Four")].into();
    assert_eq!(files_under(&h.shows()), filed);
    let season_one = h.shows().join(SHOW_FOLDER).join("Season 01");
    assert!(!season_one.exists());
    assert!(h.shows().join(SHOW_FOLDER).is_dir());
    let removed: Vec<_> = KEYS.iter().flat_map(|key| removed_by(&h, &id, key)).collect();
    assert_eq!(removed, [season_one], "{}", job_file(&h, &id, "job.log"));
    // Design part 7.3: a disc moved to another season leaves nothing behind in the season it left.
    let fingerprint = h.fingerprint(DISC);
    assert_eq!(sessions_holding(&h, &fingerprint), [format!("{}-s02.json", SHOW.id)]);
    assert_eq!(entries_of(&stored_session(&h, SHOW.id, 2), &fingerprint), [(1, 0), (2, 1), (3, 1), (4, 2)]);
}

/// T43-E56: a season answer alone on a filed show whose numbers stand in season 1 is refused, naming the first title,
/// and nothing changes: no file, no stored session, no job file.
#[test]
fn a_season_answer_alone_on_a_filed_show_is_refused_and_nothing_changes() {
    let h = harness();
    let (id, mut c) = filed_tv(&h);
    let (before, files) = (folder_bytes(&h, &id), files_under(&h.shows()));
    let session = stored_session(&h, SHOW.id, 1);
    let request = json!({"job": id, "action": "refinalise", "overrides": {"season": 2}});
    let sentence = format!(
        "job {id}: title 0 already has season 1 episode 1. To move it, answer the title itself, as in s2e1."
    );
    assert_eq!(c.err("review_action", request), sentence);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!((folder_bytes(&h, &id), files_under(&h.shows())), (before, files));
    assert_eq!(stored_session(&h, SHOW.id, 1), session);
    assert!(!h.data().join("sessions").join(format!("{}-s02.json", SHOW.id)).exists());
}

/// T43-E62: `refinalise` with no answer on a filed show whose plan lists `tv_unmapped` and whose scan.txt is gone
/// still says there is nothing to file again: the build's error is a held job's refusal only (T43-E58). A filed job's
/// plan lists no review reason once approved, so state.json is given `tv_unmapped` while the engine runs, as an earlier
/// version could have left it, and the engine is restarted to read it.
#[test]
fn refinalise_with_no_answer_and_no_sheet_on_a_filed_show_has_nothing_to_file_again() {
    let h = harness();
    let (id, _) = filed_tv(&h);
    let path = h.job_dir(&id).join("state.json");
    let mut record: lazymkv_core::record::JobRecord = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record.plan.as_mut().expect("a plan").reviews = vec![ReviewReason::TvUnmapped];
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    fs::remove_file(h.job_dir(&id).join("scan.txt")).unwrap();
    h.restart();
    assert_eq!(h.record(&id).plan.expect("a plan").reviews, [ReviewReason::TvUnmapped]);
    let files = files_under(&h.shows());
    let mut c = client(&h);
    let request = json!({"job": id, "action": "refinalise"});
    let sentence = format!("job {id}: no answer was given, so there is nothing to file again");
    assert_eq!(c.err("review_action", request), sentence);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!(files_under(&h.shows()), files);
}

/// Z4-16: a fix-after gives the job another show. The old show's season folder and then its show folder are removed,
/// and the files are under the new show's folder.
#[test]
fn a_fix_after_that_gives_the_job_another_show_removes_the_old_show_folder() {
    let h = harness();
    let (id, mut c) = filed_tv(&h);
    answer_other(&h);
    let state = refile(&h, &mut c, &id, json!({"identity": OTHER, "titles": every_title()}));
    assert_eq!(state, "Filed", "{:?}", h.record(&id).message);
    let folder = "Stand-in Again (2012) {tmdb-900208}/Season 01/Stand-in Again (2012)";
    let filed: BTreeSet<String> =
        ["S01E01 - Alpha", "S01E02-E03", "S01E04 - Delta"].map(|code| format!("{folder} - {code}.mkv")).into();
    assert_eq!(files_under(&h.shows()), filed);
    let old_show = h.shows().join(SHOW_FOLDER);
    assert!(!old_show.exists());
    let removed: Vec<_> = KEYS.iter().flat_map(|key| removed_by(&h, &id, key)).collect();
    assert_eq!(removed, [old_show.join("Season 01"), old_show], "{}", job_file(&h, &id, "job.log"));
    assert!(h.shows().is_dir(), "the Shows folder is a library root");
    // Design part 7.3: the old show's season holds nothing of the disc, the new show's its four entries.
    let fingerprint = h.fingerprint(DISC);
    assert_eq!(sessions_holding(&h, &fingerprint), [format!("{}-s01.json", OTHER.id)]);
    assert_eq!(entries_of(&stored_session(&h, OTHER.id, 1), &fingerprint), [(1, 0), (2, 1), (3, 1), (4, 2)]);
}

/// `tv-mapped-season`'s disc, which TheDiscDB maps to `SHOW` with a name for every episode, filed with no command under
/// those names, and `OTHER` recorded: the harness, the job's ID and a client.
fn mapped_filed() -> (Harness, String, Client) {
    let scenarios = ["movie-direct", "tv-mapped-season"];
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, json!({}));
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let filed: BTreeSet<String> = [("S01E01", "First"), ("S01E02-E03", "Second and Third"), ("S01E04", "Fourth")]
        .map(|(code, name)| episode_file(code, Some(name)))
        .into();
    assert_eq!(files_under(&h.shows()), filed);
    answer_other(&h);
    let c = client(&h);
    (h, id, c)
}

/// The filed job `mapped_filed` gives is answered with `overrides`, which name `OTHER`: the sheet built for `OTHER`
/// shows the files the answer then files (T43-E17), and none holds an episode name of `SHOW`.
fn files_what_the_other_shows_sheet_shows(overrides: Value) {
    let (h, id, mut c) = mapped_filed();
    let doc = sheet(&mut c, &id, json!({"identity": OTHER, "season": 1}));
    let shown: BTreeMap<String, Option<PathBuf>> = doc
        .titles
        .iter()
        .map(|title| (title.key.clone(), title.episode.as_ref().and_then(|line| line.file.clone()).map(PathBuf::from)))
        .collect();
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert_eq!(refile(&h, &mut c, &id, overrides), "Filed", "{:?}", h.record(&id).message);
    let filed: BTreeMap<String, Option<PathBuf>> = h
        .record(&id)
        .titles
        .iter()
        .map(|title| (title.key.clone(), title.filed.as_ref().map(|path| PathBuf::from(&path.path))))
        .collect();
    assert_eq!(filed, shown);
    let folder = "Stand-in Again (2012) {tmdb-900208}/Season 01/Stand-in Again (2012)";
    let files: BTreeSet<String> =
        ["S01E01 - Alpha", "S01E02-E03", "S01E04 - Delta"].map(|code| format!("{folder} - {code}.mkv")).into();
    assert_eq!(files_under(&h.shows()), files);
}

/// Design 8.9 (phase 4 pull request 5): a mapped job answered with another show and every title as it stands is filed
/// under the names its sheet showed, with no episode name of the first show.
#[test]
fn a_mapped_job_given_another_show_files_the_names_its_sheet_shows() {
    let titles = json!([episodes(0, 1, &[1]), episodes(1, 1, &[2, 3]), episodes(2, 1, &[4])]);
    files_what_the_other_shows_sheet_shows(json!({"identity": OTHER, "titles": titles}));
}

/// The same for another show answered alone, with no title named.
#[test]
fn a_mapped_job_given_another_show_alone_files_the_names_its_sheet_shows() {
    files_what_the_other_shows_sheet_shows(json!({"identity": OTHER}));
}

/// F1 (phase 4 pull request 5's notes): a change after filing that names one title of a job nobody has answered. The
/// other titles stand with the numbers the database gave, so the engine names them as an approval does: each keeps its
/// episode and its file, and review.json holds a role for every title.
#[test]
fn a_change_naming_one_title_of_an_unanswered_job_keeps_the_others_as_they_stand() {
    let (h, id, mut c) = mapped_filed();
    let state = refile(&h, &mut c, &id, json!({"titles": [episodes(2, 1, &[5])]}));
    assert_eq!(state, "Filed", "{:?}", h.record(&id).message);
    let filed: BTreeSet<String> = [("S01E01", "First"), ("S01E02-E03", "Second and Third"), ("S01E05", "Fifth")]
        .map(|(code, name)| episode_file(code, Some(name)))
        .into();
    assert_eq!(files_under(&h.shows()), filed);
    let review: Value = serde_json::from_str(&job_file(&h, &id, "review.json")).unwrap();
    let named = json!([episodes(0, 1, &[1]), episodes(1, 1, &[2, 3]), episodes(2, 1, &[5])]);
    assert_eq!(review["overrides"]["titles"], named);
}

/// F1 with another show in the same change: the show's record is fetched first, and the titles the change leaves out
/// are named from the sheet built with it, so the files are the ones that sheet shows.
#[test]
fn a_mapped_job_given_another_show_and_one_title_files_the_names_its_sheet_shows() {
    files_what_the_other_shows_sheet_shows(json!({"identity": OTHER, "titles": [episodes(2, 1, &[4])]}));
}

/// F16 (phase 4 pull request 5's notes): a disc is held as unknown and its job discarded with `remembered`; TheDiscDB
/// then maps the disc to `SHOW` with a name for every episode, and the disc is put in again. The second job, the first
/// one planned from the map, is filed with no command. Its first lookup round asks the remembered show's record and
/// season 1, so both are recorded with a wait: a scan that ended before the round would be planned without the map. The
/// harness, its ID and a client.
fn mapped_with_a_show_remembered(remembered: TmdbIdentity) -> (Harness, String, Client) {
    let h = harness();
    let first = held(&h);
    let mut c = client(&h);
    discard_remembering(&mut c, &h, &first, remembered);
    assert_eq!(remembered_file(&h), Some(identity_only(&h, remembered)));
    let map = fs::read(h.tools().join("thediscdb-season-d1.json")).unwrap();
    h.http().answer(&dischash_url(&h.fingerprint(DISC)), 200, &map);
    let read = |file: &str| fs::read(h.tools().join(file)).unwrap();
    let (record, season) = if remembered == OTHER {
        (OTHER_RECORD.as_bytes().to_vec(), OTHER_SEASON.as_bytes().to_vec())
    } else {
        (read("tmdb-tv-answer.json"), read("tmdb-season-answer.json"))
    };
    h.answer_record(remembered, &record);
    h.answer_season(remembered.id, 1, &season);
    let second = put_in_again(&h, 2);
    assert_eq!(h.state_of(&second), "Filed", "{:?}", h.record(&second).message);
    let plan = h.record(&second).plan.expect("a plan");
    assert_eq!(plan.identity.tmdb, Some(remembered));
    let numbers: Vec<(Option<u32>, Vec<u32>, bool)> = plan
        .titles
        .iter()
        .map(|title| match &title.role {
            PlannedRole::Episode(episode) => (episode.season, episode.episodes.clone(), title.suggested),
            other => panic!("{other:?}"),
        })
        .collect();
    let mapped = [(Some(1), vec![1], false), (Some(1), vec![2, 3], false), (Some(1), vec![4], false)];
    assert_eq!(numbers, mapped, "the map's season and numbers");
    (h, second, c)
}

/// The file of each title of the filed job as its sheet shows it, and as the job filed it, by title key.
fn shown_and_filed(h: &Harness, c: &mut Client, id: &str) -> [BTreeMap<String, Option<PathBuf>>; 2] {
    let doc = sheet(c, id, json!({}));
    let shown = doc.titles.iter().map(|title| {
        let file = title.episode.as_ref().and_then(|line| line.file.as_ref());
        (title.key.clone(), file.map(PathBuf::from))
    });
    let record = h.record(id);
    let filed = record.titles.iter().map(|title| {
        let file = title.filed.as_ref().map(|filed| PathBuf::from(&filed.path));
        (title.key.clone(), file)
    });
    [shown.collect(), filed.collect()]
}

/// Design 8.9, F16: a mapped disc planned for the first time while another show is remembered for it takes the map's
/// season and numbers under that show, and no episode name of the show the map names, in its files and on its sheet.
#[test]
fn a_mapped_disc_first_planned_with_another_show_remembered_files_no_name_of_the_mapped_show() {
    let (h, id, mut c) = mapped_with_a_show_remembered(OTHER);
    let folder = "Stand-in Again (2012) {tmdb-900208}/Season 01/Stand-in Again (2012)";
    let files: BTreeSet<String> =
        ["S01E01 - Alpha", "S01E02-E03", "S01E04 - Delta"].map(|code| format!("{folder} - {code}.mkv")).into();
    assert_eq!(files_under(&h.shows()), files);
    let [shown, filed] = shown_and_filed(&h, &mut c, &id);
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert_eq!(filed, shown);
}

/// The same with the show the map names remembered: every name of the map stays, the two-episode title's among them.
#[test]
fn a_mapped_disc_first_planned_with_its_own_show_remembered_files_the_maps_names() {
    let (h, id, mut c) = mapped_with_a_show_remembered(SHOW);
    let files: BTreeSet<String> = [("S01E01", "First"), ("S01E02-E03", "Second and Third"), ("S01E04", "Fourth")]
        .map(|(code, name)| episode_file(code, Some(name)))
        .into();
    assert_eq!(files_under(&h.shows()), files);
    let [shown, filed] = shown_and_filed(&h, &mut c, &id);
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert_eq!(filed, shown);
}

/// Review Focus 5: titles 0 and 2 trade episodes 1 and 4 in one fix-after. Each new path is the other title's old path,
/// so no old file is deleted: both files are there afterwards, and each holds the other title's bytes.
#[test]
fn two_episodes_trade_numbers_and_no_file_is_lost() {
    let h = harness();
    let (id, mut c) = filed_tv(&h);
    let (first, fourth) = (episode_file("S01E01", Some("First")), episode_file("S01E04", Some("Fourth")));
    assert_eq!(shows_bytes(&h, &first), remux_bytes("t00-00801"));
    assert_eq!(shows_bytes(&h, &fourth), remux_bytes("t02-00803"));
    let titles = json!([episodes(0, 1, &[4]), episodes(2, 1, &[1])]);
    assert_eq!(refile(&h, &mut c, &id, json!({"titles": titles})), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()), mapped_files());
    assert_eq!(shows_bytes(&h, &first), remux_bytes("t02-00803"));
    assert_eq!(shows_bytes(&h, &fourth), remux_bytes("t00-00801"));
    let log = job_file(&h, &id, "job.log");
    assert!(!log.contains("deleted the job's earlier file"), "{log}");
    let session = stored_session(&h, SHOW.id, 1);
    assert_eq!(entries_of(&session, &h.fingerprint(DISC)), [(1, 2), (2, 1), (3, 1), (4, 0)]);
}

/// T34-R15 for an episode: a filed episode answered not wanted has its file deleted (sentence 23); the season folder
/// holds the other two files and stays.
#[test]
fn a_filed_episode_marked_not_wanted_has_its_file_deleted() {
    let h = harness();
    let (id, mut c) = filed_tv(&h);
    let old = in_shows(&h, &episode_file("S01E04", Some("Fourth")));
    assert_eq!(refile(&h, &mut c, &id, json!({"titles": [not_wanted(2)]})), "Filed", "{:?}", h.record(&id).message);
    let mut filed = mapped_files();
    filed.remove(&episode_file("S01E04", Some("Fourth")));
    assert_eq!(files_under(&h.shows()), filed);
    let deleted = "the title is no longer wanted; deleted the file the job had filed for it";
    let line = format!("t02-00803: {deleted}, {}", old.display());
    let log = job_file(&h, &id, "job.log");
    assert_eq!(log.lines().filter(|found| *found == line).count(), 1, "{log}");
    assert!(removed_by(&h, &id, "t02-00803").is_empty(), "{log}");
}

/// Design part 8.7: a filed TV job is given a film, title 0 its feature and the others not wanted. One file is under
/// the Movies folder; every episode file is deleted, and the season and show folders they leave empty are removed.
#[test]
fn a_filed_tv_job_is_given_a_film_and_its_file_moves_to_the_films_folder() {
    let h = harness();
    let (id, mut c) = filed_tv(&h);
    // Title 0 runs 44 min, and so does the film: one of 119 min would be held (PU-1).
    h.http().answer(&record_url(FILM), 200, &common::film_of(&h, 44));
    let titles = json!([{"title": 0, "role": "feature"}, not_wanted(1), not_wanted(2), not_wanted(4)]);
    let state = refile(&h, &mut c, &id, json!({"identity": FILM, "titles": titles}));
    assert_eq!(state, "Filed", "{:?}", h.record(&id).message);
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
    let films: Vec<String> = files_under(h.library()).into_iter().collect();
    assert_eq!(films.len(), 1, "{films:?}");
    assert!(films[0].starts_with("Synthetic Movie (2001) {tmdb-900001}/"), "{films:?}");
    assert_eq!(fs::read(h.library().join(&films[0])).unwrap(), remux_bytes("t00-00801"));
    let old_show = h.shows().join(SHOW_FOLDER);
    assert!(!old_show.exists());
    let removed: Vec<_> = KEYS.iter().flat_map(|key| removed_by(&h, &id, key)).collect();
    assert_eq!(removed, [old_show.join("Season 01"), old_show], "{}", job_file(&h, &id, "job.log"));
    assert!(h.shows().is_dir(), "the Shows folder is a library root");
}

/// Only the approval of a held job takes a folder that was missing, so a filed film's sheet built for a show names no
/// file under a Shows folder that was set since: filing again would not use it.
#[test]
fn a_filed_films_sheet_for_a_show_names_no_file_in_a_folder_set_since() {
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], json!({}));
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    ended_once(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/tv-mapped-season");
    h.http().answer(&record_url(SHOW), 200, &fs::read(corpus.join("tmdb-tv-answer.json")).unwrap());
    h.http().answer(&season_url(SHOW.id, 1), 200, &fs::read(corpus.join("tmdb-season-answer.json")).unwrap());
    let mut c = client(&h);
    fs::create_dir_all(h.shows()).unwrap();
    c.ok("settings_set", json!({"tv_root": h.shows().to_str().unwrap()}));
    let doc = sheet(&mut c, &id, json!({"identity": SHOW, "season": 1}));
    assert_eq!(doc.show.expect("a show's sheet").naming, None);
}

/// Design part 8.7: a filed film is given a show, its title episode 1. The file moves under the Shows folder, and the
/// film's folder it leaves empty is removed; the Movies folder stays.
#[test]
fn a_filed_film_is_given_a_show_and_its_file_moves_to_the_shows_folder() {
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], json!({}));
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let film = h.library().join("Synthetic Movie (2001) {tmdb-900001}");
    assert!(film.is_dir());
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/tv-mapped-season");
    h.http().answer(&record_url(SHOW), 200, &fs::read(corpus.join("tmdb-tv-answer.json")).unwrap());
    h.http().answer(&season_url(SHOW.id, 1), 200, &fs::read(corpus.join("tmdb-season-answer.json")).unwrap());
    let mut c = client(&h);
    let state = refile(&h, &mut c, &id, json!({"identity": SHOW, "titles": [episodes(0, 1, &[1])]}));
    assert_eq!(state, "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()), BTreeSet::from([episode_file("S01E01", Some("First"))]));
    assert!(!film.exists());
    assert_eq!(removed_by(&h, &id, "t00-00800"), [film], "{}", job_file(&h, &id, "job.log"));
    assert!(h.library().is_dir(), "the Movies folder is a library root");
}

/// The end of the job.log line of a title whose file the re-filing replaced at the same path.
const REPLACED: &str = " held the job's earlier file, which was replaced";

/// T43-R19 with design part 8.7: titles 0 and 2 have the same tracks, so the sheet shows one track point for both.
/// A pair given for title 2's own item is that title's alone (`review_tv::expand_groups`), so the fix-after's answer
/// names title 2 only: the saved answers hold one audio entry, of title 2, and every file stays at its path. The
/// engine still files every wanted title again (design part 8.6), which the test pins too.
#[test]
fn a_track_answer_on_one_filed_episode_names_that_title_only() {
    let h = harness();
    let (id, mut c) = filed_tv(&h);
    let doc = sheet(&mut c, &id, json!({}));
    let audio_of = |key: &str| {
        let title = doc.titles.iter().find(|title| title.key == key).expect("the title on the sheet");
        let item = title.items.iter().find(|item| item.kind == lazymkv_core::review_doc::ItemKind::Audio);
        item.expect("an audio item").id.clone()
    };
    let answers = lazymkv_core::review_doc::answers_of(&doc, &[(audio_of("t02-00803"), "keep".to_string())]).unwrap();
    let titles: Vec<u32> = answers.overrides.audio.iter().map(|entry| entry.title).collect();
    assert_eq!(titles, [2], "{:?}", answers.overrides);
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    assert_eq!(refile(&h, &mut c, &id, overrides), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(files_under(&h.shows()), mapped_files());
    let review: Value = serde_json::from_str(&job_file(&h, &id, "review.json")).unwrap();
    let saved: Vec<u64> =
        review["overrides"]["audio"].as_array().unwrap().iter().map(|entry| entry["title"].as_u64().unwrap()).collect();
    assert_eq!(saved, [2], "{review}");
    assert_eq!(review["overrides"]["titles"], every_title());
    let log = job_file(&h, &id, "job.log");
    assert!(!log.contains("deleted the job's earlier file"), "{log}");
    // Design part 8.6: the fix-after decides and files every wanted title again, not only the answered one. Each of
    // titles 0, 1 and 2 is remuxed a second time and replaces its own file at the same path; title 4 is never remuxed.
    assert_eq!(KEYS.map(|key| common::remuxes_of(&h, key)), [2, 2, 2, 0]);
    for key in &KEYS[..3] {
        let replaced = |line: &&str| line.starts_with(&format!("{key}: ")) && line.ends_with(REPLACED);
        assert_eq!(log.lines().filter(replaced).count(), 1, "{key}: {log}");
    }
}

// Task 11: whole jobs on stand-ins (design part 14 item 3, Review Focus 1 and 2).

/// Inserts `SECOND` in tok1 and waits until its job ends: the job's ID.
fn second_ended(h: &Harness) -> String {
    h.insert("tok1", SECOND);
    let id = format!("{}-1", h.fingerprint(SECOND).to_ascii_lowercase());
    ended_once(h, &id);
    id
}

/// Approves `id` with `overrides`, which must be taken, and waits until it is filed.
fn approve_and_file(h: &Harness, c: &mut Client, id: &str, overrides: Value) {
    assert_eq!(approve(c, id, overrides), None);
    ended(h, id);
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

/// The second disc's four files, of episodes 5, 6 to 7 and 8, with TMDb's names where one episode is filed.
fn second_files() -> BTreeSet<String> {
    [episode_file("S01E05", Some("Fifth")), episode_file("S01E06-E07", None), episode_file("S01E08", Some("Eighth"))]
        .into()
}

/// Design part 14 item 3, Review Focus 1 (design parts 7.3, 8.2, 8.3, Z4-7): the first disc is filed with episodes 1,
/// 2-3 and 4, its 27-minute title not wanted. The second disc, which TheDiscDB does not know, is held; its sheet, asked
/// with nothing, takes season 1 from the open session and starts after episode 4: lines 5, 6-7, 8 and 9 (the 27-minute
/// title). The identity's list leads with the show, marked as the show of the last disc filed, and it is the default.
#[test]
fn the_next_discs_sheet_starts_at_the_next_episode() {
    let h = two_discs(&[], json!({}));
    let first = held(&h);
    let mut c = client(&h);
    approve_and_file(&h, &mut c, &first, json!({"identity": SHOW, "titles": every_title()}));
    let second = second_ended(&h);
    assert_eq!(h.state_of(&second), "NeedsReview", "{:?}", h.record(&second).message);
    let doc = sheet(&mut c, &second, json!({}));
    let show = doc.show.as_ref().expect("a show block");
    assert_eq!((show.season, show.after, show.start), (Some(1), Some(4), 5));
    assert_eq!(numbers_on(&doc), [(0, vec![5]), (1, vec![6, 7]), (2, vec![8]), (4, vec![9])]);
    let row = doc.identity.candidates.first().expect("the identity list");
    assert_eq!((row.kind, row.id, row.last_filed), (TmdbKind::Tv, SHOW.id, true));
    assert_eq!(doc.identity.default, Some(0));
}

/// Review Focus 1: both discs are ripped and held before either is reviewed. Asked for the show and season 1, the first
/// disc's sheet suggests 1, 2-3, 4 and 5, and the second's gives no number (PU-15). The first disc is approved with 1,
/// 2-3 and 4, its fourth title not wanted; the second disc's sheet, asked again, starts after the episodes that
/// approval gave: 5, 6-7, 8 and 9.
#[test]
fn two_unknown_discs_ripped_before_either_is_reviewed_get_numbers_that_follow() {
    let h = two_discs(&[], json!({}));
    // Recorded, so neither job waits for that answer and both are held well within the waits' bound.
    answer_film_result(&h);
    h.insert("tok0", DISC);
    h.insert("tok1", SECOND);
    let first = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let second = format!("{}-1", h.fingerprint(SECOND).to_ascii_lowercase());
    ended_once(&h, &first);
    ended_once(&h, &second);
    for id in [&first, &second] {
        assert_eq!(h.state_of(id), "NeedsReview", "{id}: {:?}", h.record(id).message);
    }
    let mut c = client(&h);
    let with = json!({"identity": SHOW, "season": 1});
    let from_one = [(0, vec![1]), (1, vec![2, 3]), (2, vec![4]), (4, vec![5])];
    assert_eq!(numbers_on(&sheet(&mut c, &first, with.clone())), from_one);
    assert_eq!(numbers_on(&sheet(&mut c, &second, with.clone())), without_numbers());
    approve_and_file(&h, &mut c, &first, json!({"identity": SHOW, "titles": every_title()}));
    let doc = sheet(&mut c, &second, with);
    assert_eq!(doc.show.as_ref().map(|show| (show.after, show.start)), Some((Some(4), 5)));
    let next = [(0, vec![5]), (1, vec![6, 7]), (2, vec![8]), (4, vec![9])];
    assert_eq!(numbers_on(&doc), next);
    // The sheet the guided flow asks first, with nothing, is the one the owner presses Enter on: the same lines.
    assert_eq!(numbers_on(&sheet(&mut c, &second, json!({}))), next);
}

/// A made-up fingerprint of another disc of `SHOW`'s season 1.
const ANOTHER_DISC: &str = "0F0F0F0F0F0F0F0F0F0F0F0F0F0F0F0F";

/// Writes `session`, a season 1 of `SHOW`, where the engine stores it.
fn store_session(h: &Harness, session: &SeasonSession) {
    let mut stored = serde_json::to_value(session).unwrap();
    stored.as_object_mut().unwrap().insert("format".to_string(), json!("lazymkv session v1"));
    fs::create_dir_all(h.data().join("sessions")).unwrap();
    fs::write(h.data().join("sessions").join(format!("{}-s01.json", SHOW.id)), stored.to_string()).unwrap();
}

/// Review Focus 2 (design part 7.3, T42-R4, T42-E13): before the disc goes in, `SHOW`'s stored season 1 holds this
/// disc's episodes 1 to 4 from an earlier plan and another disc's 5 and 6. The job's plan reads that session (its
/// sessions.json holds it). The approval names `OTHER`: `OTHER`'s season 1 holds the disc's episodes, and `SHOW`'s no
/// longer holds the disc but keeps the other disc's entries.
#[test]
fn an_answer_that_changes_the_show_writes_the_new_shows_session_and_releases_the_old() {
    let h = harness();
    let fingerprint = h.fingerprint(DISC);
    let mut earlier = SeasonSession::new(SHOW.id, 1, Some(8));
    lazymkv_core::plan::tv::assign(&mut earlier, &fingerprint, &[(1, 0), (2, 1), (3, 1), (4, 2)]);
    lazymkv_core::plan::tv::assign(&mut earlier, ANOTHER_DISC, &[(5, 0), (6, 1)]);
    store_session(&h, &earlier);
    let id = held(&h);
    let copy: Value = serde_json::from_str(&job_file(&h, &id, "sessions.json")).unwrap();
    assert_eq!(copy["sessions"], json!([serde_json::to_value(&earlier).unwrap()]), "the plan read SHOW's session");
    answer_other(&h);
    let mut c = client(&h);
    approve_and_file(&h, &mut c, &id, json!({"identity": OTHER, "season": 1, "titles": every_title()}));
    let new = stored_session(&h, OTHER.id, 1);
    assert_eq!(entries_of(&new, &fingerprint), [(1, 0), (2, 1), (3, 1), (4, 2)]);
    let old = stored_session(&h, SHOW.id, 1);
    assert_eq!(entries_of(&old, &fingerprint), []);
    assert!(!old.discs.contains(&fingerprint), "{old:?}");
    assert_eq!(entries_of(&old, ANOTHER_DISC), [(5, 0), (6, 1)]);
}

/// Every session file under the data folder that holds an entry of `fingerprint`, by file name.
fn sessions_holding(h: &Harness, fingerprint: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(h.data().join("sessions")) else { return Vec::new() };
    let mut found = Vec::new();
    for path in entries.map(|entry| entry.unwrap().path()) {
        let text = fs::read_to_string(&path).unwrap();
        if text.contains(fingerprint) {
            found.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    found
}

/// Design part 14 item 3 and part 8.4 (T43-R16): the unknown TV disc is answered as a film, title 0 the film and the
/// three other ripped titles not wanted. One file is under the Movies folder and none under the Shows folder, no
/// stored session holds the disc, and the plan made again is a film's, its kind the owner's.
#[test]
fn a_disc_planned_as_tv_is_answered_as_a_film_and_filed() {
    let h = harness();
    let id = held(&h);
    // Title 0 runs 44 min, and so does the film: one of 119 min would be held (PU-1).
    h.http().answer(&record_url(FILM), 200, &common::film_of(&h, 44));
    let mut c = client(&h);
    let titles = json!([{"title": 0, "role": "feature"}, not_wanted(1), not_wanted(2), not_wanted(4)]);
    approve_and_file(&h, &mut c, &id, json!({"identity": FILM, "titles": titles}));
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
    let films: Vec<String> = files_under(h.library()).into_iter().collect();
    assert_eq!(films.len(), 1, "{films:?}");
    assert!(films[0].starts_with("Synthetic Movie (2001) {tmdb-900001}/"), "{films:?}");
    assert_eq!(sessions_holding(&h, &h.fingerprint(DISC)), Vec::<String>::new());
    let plan = h.record(&id).plan.expect("a plan");
    assert_eq!(plan.kind, lazymkv_core::lookup::Kind::Movie);
    assert_eq!(plan.kind_source, lazymkv_core::plan::KindSource::Owner);
    assert_eq!(plan.identity.tmdb, Some(FILM));
}

/// Design part 14 item 3 and part 8.4 (Z4-9, T43-R16): `movie-direct-episodes` is planned as a film and only its
/// 118-minute title is ripped. The sheet asked for the show says three fitting titles were not ripped. The ripped title
/// is answered as episodes 1 and 2 of season 1: one file is under the Shows folder, none under the Movies folder, and
/// the plan made again is TV, its kind the owner's.
#[test]
fn a_film_plan_answered_as_a_show_files_what_was_ripped() {
    let h = episodes_harness();
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    ended_once(&h, &id);
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    assert_eq!(ripped_keys(&h, &id), ["t00-00800"]);
    answer_show(&h);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({"identity": SHOW, "season": 1}));
    assert!(doc.tv);
    assert_eq!(doc.not_ripped, 3);
    let title = doc_title(&doc, "t00-00800");
    approve_and_file(&h, &mut c, &id, json!({"identity": SHOW, "titles": [episodes(title, 1, &[1, 2])]}));
    assert_eq!(files_under(&h.shows()), BTreeSet::from([episode_file("S01E01-E02", None)]));
    assert!(files_under(h.library()).is_empty(), "{:?}", files_under(h.library()));
    let plan = h.record(&id).plan.expect("a plan");
    assert_eq!(plan.kind, lazymkv_core::lookup::Kind::Tv);
    assert_eq!(plan.kind_source, lazymkv_core::plan::KindSource::Owner);
}

/// A job planned as a film and answered as a show takes the Shows folder, and its Movies folder stays as it was.
#[test]
fn a_film_answered_as_a_show_takes_the_shows_folder() {
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &EPISODES, json!({"movies_root": null}));
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    ended_once(&h, &id);
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    // Its plan names no film, so the message asks for no Movies folder: a show needs none.
    let mut sent = h.notifications().into_iter();
    let held = sent.find(|sent| matches!(sent.event, NotifyEvent::NeedsReview { .. }));
    let held = held.expect("the held notification").message;
    assert!(!held.contains("folder") && held.ends_with(&format!("lazymkvctl review {id}")), "{held}");
    answer_show(&h);
    let mut c = client(&h);
    let roots = json!({"movies_root": h.library().to_str().unwrap(), "tv_root": h.shows().to_str().unwrap()});
    fs::create_dir_all(h.shows()).unwrap();
    c.ok("settings_set", roots);
    let doc = sheet(&mut c, &id, json!({"identity": SHOW, "season": 1}));
    let title = doc_title(&doc, "t00-00800");
    approve_and_file(&h, &mut c, &id, json!({"identity": SHOW, "titles": [episodes(title, 1, &[1, 2])]}));
    assert_eq!(files_under(&h.shows()), BTreeSet::from([episode_file("S01E01-E02", None)]));
    let own: Value = serde_json::from_str(&job_file(&h, &id, "settings.json")).unwrap();
    assert_eq!((&own["tv_root"], &own["movies_root"]), (&json!(h.shows().to_str().unwrap()), &Value::Null));
}

/// Design part 8.6 (Z6): a TV job filed through the sheet is remembered. Its files are gone from the library (the
/// owner deleted them), and the disc is ripped again: the new job plans from the remembered answers and files the same
/// episodes with no hold and no answer sent, and the stored session holds the same entries.
#[test]
fn a_filed_tv_disc_put_in_again_files_by_itself_from_the_remembered_answers() {
    let h = harness();
    let first = held(&h);
    let mut c = client(&h);
    approve_and_file(&h, &mut c, &first, json!({"identity": SHOW, "titles": every_title()}));
    let remembered = remembered_file(&h).expect("the remembered file");
    assert_eq!(remembered["tmdb"], json!(SHOW));
    fs::remove_dir_all(h.shows().join(SHOW_FOLDER)).unwrap();
    assert_eq!(c.ok("rip_again", json!({"job": first})), Value::Null);
    let second = put_in_again(&h, 2);
    assert_eq!(h.state_of(&second), "Filed", "{:?}", h.record(&second).message);
    assert!(h.transitions(&second).iter().all(|line| line.new.as_str() != "NeedsReview"), "the job was never held");
    assert!(!h.job_dir(&second).join("review.json").exists());
    assert_eq!(files_under(&h.shows()), mapped_files());
    let session = stored_session(&h, SHOW.id, 1);
    assert_eq!(entries_of(&session, &h.fingerprint(DISC)), [(1, 0), (2, 1), (3, 1), (4, 2)]);
}

/// Design part 12 (Z4-18), as `a_tv_job_records_and_replays_with_its_sessions`: an unknown TV disc answered through
/// the sheet and filed. Its relayed `plan --job` gives the plan in its state.json, the plan made again from the
/// answers, and each relayed `decide --job --title` of a filed title gives its decide.json without the engine's two
/// extra keys; each relayed command was handed the job's sessions.json.
#[test]
fn an_answered_tv_job_records_and_replays() {
    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season", "command-relay"];
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let id = held(&h);
    let mut c = client(&h);
    approve_and_file(&h, &mut c, &id, json!({"identity": SHOW, "titles": every_title()}));
    drop(c);
    h.restart();
    let state: Value = serde_json::from_str(&job_file(&h, &id, "state.json")).unwrap();
    let (plan, words) = common::relayed(&h, &id, &["plan", "--job", &id]);
    assert!(common::hands_on_the_sessions(&h, &id, &words), "{words:?}");
    assert_eq!(plan["plan"], state["plan"]);
    for key in &KEYS[..3] {
        let (decided, words) = common::relayed(&h, &id, &["decide", "--job", &id, "--title", key]);
        assert!(common::hands_on_the_sessions(&h, &id, &words), "{words:?}");
        let mut own: Value = serde_json::from_str(&job_file(&h, &id, &format!("{key}/decide.json"))).unwrap();
        let object = own.as_object_mut().unwrap();
        for extra in ["audio_rule_version", "lazymkv_version"] {
            assert!(object.remove(extra).is_some(), "{key}: {extra}");
        }
        assert_eq!(decided, own, "{key}");
    }
}

/// Both discs of the season answered through their sheets and filed, the second with a TheDiscDB miss of its own: once
/// the film result's record is recorded too, no URL was asked that the test had not recorded.
#[test]
fn an_answered_tv_job_runs_with_no_unrecorded_url() {
    let h = two_discs(&[], json!({}));
    answer_film_result(&h);
    let first = held(&h);
    let mut c = client(&h);
    approve_and_file(&h, &mut c, &first, json!({"identity": SHOW, "titles": every_title()}));
    let second = second_ended(&h);
    sheet(&mut c, &second, json!({"identity": SHOW}));
    let titles = json!([episodes(0, 1, &[5]), episodes(1, 1, &[6, 7]), episodes(2, 1, &[8]), not_wanted(4)]);
    approve_and_file(&h, &mut c, &second, json!({"identity": SHOW, "season": 1, "titles": titles}));
    let mut season: BTreeSet<String> = mapped_files();
    season.extend(second_files());
    assert_eq!(files_under(&h.shows()), season);
    assert_eq!(h.http().unrecorded(), Vec::<String>::new());
}

// PU-15: whole jobs with a later disc put in first.

/// Whether the sheet asks for the first episode, where its numbers start and the last one another disc holds.
fn first_of(doc: &ReviewDoc) -> (Option<FirstEpisode>, u32, Option<u32>) {
    let show = doc.show.as_ref().expect("a show block");
    (show.first, show.start, show.after)
}

/// The second disc's lines with no episode number, and its lines when its numbers start at 4.
fn without_numbers() -> [(u32, Vec<u32>); 4] {
    [(0, vec![]), (1, vec![]), (2, vec![]), (4, vec![])]
}

fn from_four() -> [(u32, Vec<u32>); 4] {
    [(0, vec![4]), (1, vec![5, 6]), (2, vec![7]), (4, vec![8])]
}

/// The second disc's four titles filed with the numbers of `from_four`.
fn answered_from_four() -> Value {
    json!([episodes(0, 1, &[4]), episodes(1, 1, &[5, 6]), episodes(2, 1, &[7]), episodes(4, 1, &[8])])
}

/// The files of `answered_from_four`.
fn files_from_four() -> BTreeSet<String> {
    [
        episode_file("S01E04", Some("Fourth")),
        episode_file("S01E05-E06", None),
        episode_file("S01E07", Some("Seventh")),
        episode_file("S01E08", Some("Eighth")),
    ]
    .into()
}

/// PU-15: the season's second disc goes in alone. Its job is held for `tv_unmapped` with no episode number in its plan.
/// Its sheet asks for the first episode, before the season is known and once it is given. Asked again with `first: 4`
/// its lines start at 4, the approval with those answers files them as such, and the stored session holds them.
#[test]
fn a_second_disc_put_in_first_is_filed_from_the_episode_the_owner_names() {
    let h = two_discs(&[], json!({}));
    answer_film_result(&h);
    let id = second_ended(&h);
    let summary = lazymkv_core::ipc::job_summary(&h.record(&id));
    assert_eq!((h.state_of(&id), summary.review_reasons), ("NeedsReview".into(), vec![ReviewReason::TvUnmapped]));
    let plan = h.record(&id).plan.expect("a plan");
    let planned: Vec<Vec<u32>> = plan
        .titles
        .iter()
        .filter_map(|title| match &title.role {
            PlannedRole::Episode(episode) => Some(episode.episodes.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(planned, vec![Vec::<u32>::new(); 4]);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({}));
    assert_eq!(doc.show.as_ref().and_then(|show| show.season), None);
    assert_eq!(first_of(&doc), (Some(FirstEpisode::Ask(2)), 1, None));
    assert_eq!(numbers_on(&doc), without_numbers());
    let season = json!({"identity": SHOW, "season": 1});
    let doc = sheet(&mut c, &id, season.clone());
    assert_eq!(first_of(&doc), (Some(FirstEpisode::Ask(2)), 1, None));
    assert_eq!(numbers_on(&doc), without_numbers());
    let doc = sheet(&mut c, &id, json!({"identity": SHOW, "season": 1, "first": 4}));
    assert_eq!(first_of(&doc), (Some(FirstEpisode::Given), 4, None));
    assert_eq!(numbers_on(&doc), from_four());
    let overrides = json!({"identity": SHOW, "season": 1, "titles": answered_from_four()});
    approve_and_file(&h, &mut c, &id, overrides);
    assert_eq!(files_under(&h.shows()), files_from_four());
    let session = stored_session(&h, SHOW.id, 1);
    assert_eq!(entries_of(&session, &h.fingerprint(SECOND)), [(4, 0), (5, 1), (6, 1), (7, 2), (8, 4)]);
}

/// PU-15: with the first episode not known the sheet has no number to take, and an approval that names no title is
/// refused, with no answers at all and with the show and the season only, and so is one that names one title of four.
/// Nothing is saved or filed and the job stays held.
#[test]
fn approve_is_refused_while_the_first_episode_is_not_known() {
    let h = two_discs(&[], json!({}));
    answer_film_result(&h);
    let id = second_ended(&h);
    let (before, transitions) = (folder_bytes(&h, &id), h.transitions(&id).len());
    let mut c = client(&h);
    // Asked for the season, no line has a number that Enter or an approval could take.
    assert_eq!(numbers_on(&sheet(&mut c, &id, json!({"identity": SHOW, "season": 1}))), without_numbers());
    let none = format!("job {id} has titles with no episode number yet. Answer them with: lazymkvctl review {id}");
    for overrides in [json!({}), json!({"identity": SHOW, "season": 1})] {
        assert_eq!(approve(&mut c, &id, overrides.clone()), Some(none.clone()), "{overrides}");
    }
    // One title answered: no other takes a number by itself.
    let one = json!({"identity": SHOW, "season": 1, "titles": [episodes(0, 1, &[4])]});
    let other = format!("job {id}: title 1 has no episode. Give every title an episode number, or mark it not wanted.");
    assert_eq!(approve(&mut c, &id, one), Some(other));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!((folder_bytes(&h, &id), h.transitions(&id).len()), (before, transitions));
    assert!(files_under(&h.shows()).is_empty(), "{:?}", files_under(&h.shows()));
}

/// PU-15, Review Focus 2: both discs are ripped and held before either is reviewed. The second disc's sheet asks for
/// its first episode until the first disc is answered. Asked again, it asks nothing and goes on after episode 4.
#[test]
fn the_second_disc_asks_nothing_once_the_first_is_answered() {
    let h = two_discs(&[], json!({}));
    answer_film_result(&h);
    h.insert("tok0", DISC);
    h.insert("tok1", SECOND);
    let first = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let second = format!("{}-1", h.fingerprint(SECOND).to_ascii_lowercase());
    ended_once(&h, &first);
    ended_once(&h, &second);
    let mut c = client(&h);
    let season = json!({"identity": SHOW, "season": 1});
    assert_eq!(first_of(&sheet(&mut c, &first, season.clone())).0, None);
    assert_eq!(first_of(&sheet(&mut c, &second, season.clone())).0, Some(FirstEpisode::Ask(2)));
    approve_and_file(&h, &mut c, &first, json!({"identity": SHOW, "titles": every_title()}));
    for with in [season, json!({})] {
        let doc = sheet(&mut c, &second, with);
        assert_eq!(first_of(&doc), (None, 5, Some(4)));
        assert_eq!(numbers_on(&doc), [(0, vec![5]), (1, vec![6, 7]), (2, vec![8]), (4, vec![9])]);
    }
}

/// PU-15, the other order: the second disc is put in first and filed from episode 4 on. The first disc's sheet then
/// asks nothing: it starts at 1, the first episode no other disc holds, and skips the second disc's.
#[test]
fn the_first_disc_after_a_second_disc_starts_at_episode_1() {
    let h = two_discs(&[], json!({}));
    answer_film_result(&h);
    let second = second_ended(&h);
    let mut c = client(&h);
    let overrides = json!({"identity": SHOW, "season": 1, "titles": answered_from_four()});
    approve_and_file(&h, &mut c, &second, overrides);
    let first = held(&h);
    let doc = sheet(&mut c, &first, json!({}));
    assert_eq!(first_of(&doc), (None, 1, Some(8)));
    assert_eq!(numbers_on(&doc), [(0, vec![1]), (1, vec![2, 3]), (2, vec![9]), (4, vec![10])]);
    let text = lazymkv_core::review_doc::render(&doc);
    assert!(text.contains("and start at episode 1, the first one that no other disc holds.\n"), "{text}");
    assert!(!text.contains("First episode on this disc?"), "{text}");
}

/// PU-15: a stored season 1 holds another disc's episodes 5 and 6 and not episode 1, so the second disc is asked all
/// the same. A first episode given that is taken is said to be taken. TMDb lists 8 episodes, so past them no title is
/// known to hold two.
#[test]
fn a_later_disc_is_asked_when_no_known_disc_holds_episode_1() {
    let h = two_discs(&[], json!({}));
    answer_film_result(&h);
    let mut earlier = SeasonSession::new(SHOW.id, 1, Some(8));
    lazymkv_core::plan::tv::assign(&mut earlier, ANOTHER_DISC, &[(5, 0), (6, 1)]);
    store_session(&h, &earlier);
    let id = second_ended(&h);
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({}));
    assert_eq!(doc.show.as_ref().and_then(|show| show.season), Some(1));
    assert_eq!(first_of(&doc), (Some(FirstEpisode::Ask(2)), 1, Some(6)));
    assert_eq!(numbers_on(&doc), without_numbers());
    let text = lazymkv_core::review_doc::render(&doc);
    let unknown = "and no disc with episode 1 is known. The last episode taken by another disc is 6.";
    assert!(text.contains(unknown), "{text}");
    let doc = sheet(&mut c, &id, json!({"first": 5}));
    assert_eq!(numbers_on(&doc), [(0, vec![7]), (1, vec![8]), (2, vec![9]), (4, vec![10])]);
    let text = lazymkv_core::review_doc::render(&doc);
    assert!(text.contains("and start at episode 7: episode 5, the first you said, is taken."), "{text}");
}

/// Design part 8.2 (Z4-7): the session's default is a default on a held sheet. The second disc is filed first, as
/// `OTHER`; then the first disc is filed as `SHOW`, so `SHOW`'s session is the one written last. The second job's
/// sheet, asked again once it is filed, lists `SHOW` (its name's search finds it) but does not offer it as Enter's
/// default or mark it as the show of the last disc filed: the job's own show stands.
#[test]
fn a_filed_jobs_sheet_does_not_default_to_the_show_filed_last() {
    let h = two_discs(&[], json!({}));
    answer_other(&h);
    let second = second_ended(&h);
    assert_eq!(h.state_of(&second), "NeedsReview", "{:?}", h.record(&second).message);
    let mut c = client(&h);
    approve_and_file(&h, &mut c, &second, json!({"identity": OTHER, "season": 1, "titles": every_title()}));
    let first = held(&h);
    approve_and_file(&h, &mut c, &first, json!({"identity": SHOW, "titles": every_title()}));
    let doc = sheet(&mut c, &second, json!({}));
    assert_eq!(doc.identity.tmdb, Some(OTHER));
    assert!(doc.identity.candidates.iter().any(|row| row.id == SHOW.id), "{:?}", doc.identity);
    assert_eq!(doc.identity.default, None, "{:?}", doc.identity);
    assert!(doc.identity.candidates.iter().all(|row| !row.last_filed), "{:?}", doc.identity);
}

// Titles suggested as not wanted (phase 4, titles left out, Task 4): whole jobs on `tv-unknown-feature`, a UHD
// stand-in whose first title in playlist order has a 1080-line picture and whose three other titles, 2160 lines high,
// are episodes 1 to 3 of `SHOW`'s season 1. All four are of episode length.

/// `tv-unknown-season` with `tv-unknown-feature`'s disc in its place.
const FEATURE: [&str; 4] = ["movie-direct", "tv-mapped-season", "tv-unknown-season", "tv-unknown-feature"];
/// `FEATURE` with the season's next disc in tok1: `tv-unknown-feature-d2` holds both discs' scans and rips.
const FEATURE_DISCS: [&str; 6] = [
    "movie-direct",
    "tv-mapped-season",
    "tv-mapped-season-d2",
    "tv-unknown-season",
    "tv-unknown-feature",
    "tv-unknown-feature-d2",
];
/// The four ripped titles of `tv-unknown-feature`: the feature (scan title 0) first.
const FEATURE_KEYS: [&str; 4] = ["t00-00801", "t01-00802", "t02-00803", "t03-00804"];

/// A harness with a Shows folder over `scenarios` and `SHOW` answered.
fn feature_harness(scenarios: &[&str]) -> Harness {
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, json!({}));
    answer_show(&h);
    h
}

/// The `needs_review` notification of a job of `SHOW` held for `tv_unmapped` alone.
fn unmapped_message(id: &str) -> String {
    format!(
        "Stand-in Show: I need to know which season and episodes these are. Answer with: lazymkvctl review {id}"
    )
}

/// Inserts the feature disc and waits until its job is held: the job's ID. Its four titles are ripped.
fn feature_held(h: &Harness) -> String {
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    ended_once(h, &id);
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let record = h.record(&id);
    let keys: Vec<&str> = record.titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!(keys, FEATURE_KEYS);
    id
}

/// The answers Enter gives on every line of the feature disc's sheet (LO-R8): episodes 1 to 3 and the feature not
/// wanted, with the show and season 1.
fn as_entered() -> Value {
    let titles = json!([not_wanted(0), episodes(1, 1, &[1]), episodes(2, 1, &[2]), episodes(3, 1, &[3])]);
    json!({"identity": SHOW, "season": 1, "titles": titles})
}

/// The three files Enter's answers file.
fn three_episodes() -> BTreeSet<String> {
    let names = [("S01E01", "First"), ("S01E02", "Second"), ("S01E03", "Third")];
    names.into_iter().map(|(code, name)| episode_file(code, Some(name))).collect()
}

/// The job's row in the engine's snapshot (what `lazymkvctl status` prints) and in its history (`lazymkvctl
/// history`), which lists finished jobs only: None there for a held job.
fn rows_of(h: &Harness, id: &str) -> (Value, Option<Value>) {
    let mut c = Client::open(h);
    let snapshot = c.snapshot();
    let history = c.ok("history", json!({}));
    let find = |rows: &Value| {
        rows.as_array().unwrap_or_else(|| panic!("{rows}")).iter().find(|row| row["id"] == id).cloned()
    };
    (find(&snapshot["jobs"]).unwrap_or_else(|| panic!("{id}: {snapshot}")), find(&history))
}

/// Review Focus 1 (LO-R1, LO-R7): the feature, an episode role with no numbers in the plan, is ripped and inspected
/// with the three episodes, and the job is held for `tv_unmapped` alone. `status`, `history` and the held
/// notification name no episode while every episode is a suggestion (T42-E20), and no `episode ` stands with nothing
/// after it. The sheet asked for the show and season 1 has the feature's line `left_out: picture` and
/// episodes 1, 2 and 3, and the guided questions ask the feature first.
#[test]
fn a_feature_on_an_unknown_tv_disc_is_ripped_held_and_suggested_as_not_wanted() {
    let h = feature_harness(&FEATURE);
    let id = feature_held(&h);
    let record = h.record(&id);
    assert!(record.titles.iter().all(|title| title.verified), "{:?}", record.titles);
    let plan = record.plan.clone().expect("a plan");
    let feature = plan.titles.iter().find(|title| title.title == 0).expect("the feature in the plan");
    let lazymkv_core::plan::PlannedRole::Episode(episode) = &feature.role else { panic!("{feature:?}") };
    assert!(episode.episodes.is_empty() && feature.suggested, "{feature:?}");
    let evidence = serde_json::to_string(&plan.evidence).unwrap();
    assert!(evidence.contains("title 0 suggested as not wanted: smaller picture than the other titles"), "{evidence}");
    // Every episode of the plan is a suggestion, so the row names none (T42-E20), as for any held unknown TV disc.
    let (row, history) = rows_of(&h, &id);
    assert_eq!(row["state"]["state"], "NeedsReview", "{row}");
    assert_eq!(row["review_reasons"], json!(["tv_unmapped"]), "{row}");
    assert_eq!(row["title"], "Stand-in Show", "{row}");
    assert_eq!(row.get("episodes"), None, "{row}");
    assert_eq!(history, None, "a held job is not in the history");
    let held: Vec<String> = h
        .notifications()
        .into_iter()
        .filter(|sent| matches!(sent.event, lazymkv_core::job::NotifyEvent::NeedsReview { .. }))
        .map(|sent| sent.message)
        .collect();
    assert_eq!(held, [unmapped_message(&id)]);
    let log = job_file(&h, &id, "job.log");
    let empty = |line: &&str| line.trim_end().ends_with(" episode") || line.trim_end().ends_with(" episodes");
    assert_eq!(log.lines().find(empty), None, "{log}");
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({"identity": SHOW, "season": 1}));
    let left_out = |key: &str| doc.titles.iter().find(|title| title.key == key).and_then(|title| title.episode.clone());
    let line = left_out("t00-00801").expect("the feature's line");
    assert_eq!((line.episodes.is_empty(), line.left_out), (true, Some(lazymkv_core::plan::tv::LeftOut::Picture)));
    assert_eq!(serde_json::to_value(line.left_out).unwrap(), "picture");
    assert_eq!(numbers_on(&doc), [(0, vec![]), (1, vec![1]), (2, vec![2]), (3, vec![3])]);
    let titles = doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the episodes point");
    assert_eq!(titles.items.first().map(String::as_str), Some("t00-00801 episode"), "{:?}", titles.items);
}

/// LO-R8 on the real engine: the answers Enter gives file three episodes as `S01E01` to `S01E03` under the Shows
/// folder and no fourth file; the feature is not filed, and the stored session holds episodes 1 to 3. The filed job's
/// `status` and `history` rows name the three episodes.
#[test]
fn enter_on_every_line_files_three_episodes_and_no_feature() {
    let h = feature_harness(&FEATURE);
    let id = feature_held(&h);
    let mut c = client(&h);
    approve_and_file(&h, &mut c, &id, as_entered());
    assert_eq!(files_under(&h.shows()), three_episodes());
    let feature = h.record(&id).titles.into_iter().find(|title| title.scan_title == 0).expect("the feature");
    assert_eq!(feature.filed, None);
    let session = stored_session(&h, SHOW.id, 1);
    assert_eq!(entries_of(&session, &h.fingerprint(DISC)), [(1, 1), (2, 2), (3, 3)]);
    let (row, history) = rows_of(&h, &id);
    let history = history.expect("the filed job's history row");
    for row in [row, history] {
        assert_eq!(row["state"], json!({"state": "Filed"}), "{row}");
        assert_eq!(row["episodes"], "Stand-in Show (2011), season 1, episodes 1 to 3", "{row}");
    }
    let sent = h.notifications().into_iter().find(|sent| sent.event == lazymkv_core::job::NotifyEvent::Filed);
    let sent = sent.expect("the filed notification").message;
    let under = format!("under {}", h.shows().join(SHOW_FOLDER).display());
    assert_eq!(sent, format!("Stand-in Show: season 1, episodes 1 to 3 are in the library, 3 files {under}"));
    let filed = in_shows(&h, &episode_file("S01E01", Some("First")));
    let titles = h.record(&id).titles;
    let paths: Vec<String> = titles.iter().filter_map(|title| title.filed.clone()).map(|at| at.path).collect();
    assert!(paths.iter().any(|path| Path::new(path) == filed), "{paths:?}");
}

/// LO-R1: a number typed on the feature's line files it as that episode: `4` files a fourth file, `S01E04`.
#[test]
fn a_number_typed_on_the_features_line_files_it_as_that_episode() {
    let h = feature_harness(&FEATURE);
    let id = feature_held(&h);
    let mut c = client(&h);
    let titles = json!([episodes(0, 1, &[4]), episodes(1, 1, &[1]), episodes(2, 1, &[2]), episodes(3, 1, &[3])]);
    approve_and_file(&h, &mut c, &id, json!({"identity": SHOW, "season": 1, "titles": titles}));
    let mut wanted = three_episodes();
    wanted.insert(episode_file("S01E04", Some("Fourth")));
    assert_eq!(files_under(&h.shows()), wanted);
    let feature = h.record(&id).titles.into_iter().find(|title| title.scan_title == 0).expect("the feature");
    let filed = feature.filed.expect("the feature is filed").path;
    assert_eq!(Path::new(&filed), in_shows(&h, &episode_file("S01E04", Some("Fourth"))));
}

/// The season's next disc, of the same shape, after the first is filed with Enter's answers: its sheet, asked with
/// nothing, starts at episode 4 (season 1 from the open session), its feature again suggested as not wanted.
#[test]
fn the_next_disc_after_a_feature_starts_at_episode_4() {
    let h = feature_harness(&FEATURE_DISCS);
    let search = fs::read_to_string(h.tools().join("tmdb-search-show.json")).unwrap();
    h.miss_disc(SECOND, &search);
    let first = feature_held(&h);
    let mut c = client(&h);
    approve_and_file(&h, &mut c, &first, as_entered());
    let second = second_ended(&h);
    assert_eq!(h.state_of(&second), "NeedsReview", "{:?}", h.record(&second).message);
    // Review Focus 1 with a season: the plan, in season 1 from the open session, holds the feature with no numbers
    // (last, `plan::episode_order`). `status` names no episode while every one is a suggestion (T42-E20), and the
    // held notification is as for any held TV job.
    let plan = h.record(&second).plan.expect("a plan");
    let last = plan.titles.last().expect("the plan's titles");
    assert_eq!((last.key.as_str(), last.title), ("t03-00801", 0));
    let (row, _) = rows_of(&h, &second);
    assert_eq!((row["review_reasons"].clone(), row.get("episodes")), (json!(["tv_unmapped"]), None), "{row}");
    let held = h.notifications().into_iter().filter(|sent| sent.job_id.as_deref() == Some(second.as_str()));
    let held: Vec<String> = held
        .filter(|sent| matches!(sent.event, lazymkv_core::job::NotifyEvent::NeedsReview { .. }))
        .map(|sent| sent.message)
        .collect();
    assert_eq!(held, [unmapped_message(&second)]);
    let doc = sheet(&mut c, &second, json!({}));
    let show = doc.show.as_ref().expect("a show block");
    assert_eq!((show.season, show.after, show.start), (Some(1), Some(3), 4));
    let mut numbers = numbers_on(&doc);
    numbers.sort();
    assert_eq!(numbers, [(0, vec![]), (1, vec![4]), (2, vec![5]), (3, vec![6])]);
    let feature = doc.titles.iter().find(|title| title.scan_title == 0).and_then(|title| title.episode.clone());
    assert_eq!(feature.and_then(|line| line.left_out), Some(lazymkv_core::plan::tv::LeftOut::Picture));
    // The guided questions ask the feature first (`review_tv::line_order`).
    let titles = doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the episodes point");
    assert_eq!(titles.items.first().map(String::as_str), Some("t03-00801 episode"), "{:?}", titles.items);
}

// A DVD's play-all (PU-16): whole jobs on `tv-unknown-play-all-dvd`, a DVD stand-in of five titles. The first runs
// 88 minutes, as long as the four of 22 minutes after it together. `SHOW`'s season 1 has episodes of 22 minutes there.

/// `tv-unknown-season` with `tv-unknown-play-all-dvd`'s disc and season in its place.
const PLAY_ALL: [&str; 4] = ["movie-direct", "tv-mapped-season", "tv-unknown-season", "tv-unknown-play-all-dvd"];

/// Inserts the DVD and waits until its job is held: the job's ID. Its five titles are ripped, the play-all too.
fn play_all_held(h: &Harness) -> String {
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    ended_once(h, &id);
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let record = h.record(&id);
    assert!(record.titles.iter().all(|title| title.verified), "{:?}", record.titles);
    let keys: Vec<&str> = record.titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!(keys, ["t00-title01", "t01-title02", "t02-title03", "t03-title04", "t04-title05"]);
    id
}

/// `lazymkvctl review JOB` at a terminal with `typed` as the answers: the job is filed. Gives what was printed.
fn review_typed(h: &Harness, id: &str, typed: &[u8]) -> String {
    let (code, out, err) = ctl_as(h, &["review", id], typed, true);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.ends_with("Accepted. The job is queued to file; watch it with: lazymkvctl watch\n"), "{out}");
    ended(h, id);
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
    out
}

/// The files of episodes 1 to 4.
fn four_episodes() -> BTreeSet<String> {
    let names = [("S01E01", "First"), ("S01E02", "Second"), ("S01E03", "Third"), ("S01E04", "Fourth")];
    names.into_iter().map(|(code, name)| episode_file(code, Some(name))).collect()
}

/// PU-16: the job is held for `tv_unmapped` alone and the play-all's line has `left_out: play_all`. `1` is typed at
/// the season, then Enter on every line and `y`: episodes 1 to 4 are filed and no fifth file.
#[test]
fn a_dvd_with_a_play_all_files_four_episodes_with_enter() {
    let h = feature_harness(&PLAY_ALL);
    let id = play_all_held(&h);
    let (row, _) = rows_of(&h, &id);
    assert_eq!(row["review_reasons"], json!(["tv_unmapped"]), "{row}");
    let plan = h.record(&id).plan.expect("a plan");
    assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Structure));
    let mut c = client(&h);
    let doc = sheet(&mut c, &id, json!({"identity": SHOW, "season": 1}));
    let line = doc.titles.iter().find(|title| title.key == "t00-title01").and_then(|title| title.episode.clone());
    let line = line.expect("the play-all's line");
    assert_eq!(serde_json::to_value(line.left_out).unwrap(), "play_all");
    assert_eq!(numbers_on(&doc), [(0, vec![]), (1, vec![1]), (2, vec![2]), (3, vec![3]), (4, vec![4])]);
    let text = lazymkv_core::review_doc::render(&doc);
    let count = "   1 title looks like a play-all of other titles and is suggested as not wanted.\n";
    assert!(text.contains(count), "{text}");
    assert!(!text.contains("special feature"), "{text}");
    let out = review_typed(&h, &id, b"1\n\n\n\n\n\ny\n");
    assert!(out.contains("not wanted?   a play-all: as long as other titles in a row"), "{out}");
    assert_eq!(files_under(&h.shows()), four_episodes());
    let play_all = h.record(&id).titles.into_iter().find(|title| title.scan_title == 0).expect("the play-all");
    assert_eq!(play_all.filed, None);
}

/// PU-16: the play-all is ripped, so `5` typed on its line, the first asked, files it as episode 5.
#[test]
fn a_play_all_can_still_be_filed() {
    let h = feature_harness(&PLAY_ALL);
    let id = play_all_held(&h);
    review_typed(&h, &id, b"1\n5\n\n\n\n\ny\n");
    let mut wanted = four_episodes();
    wanted.insert(episode_file("S01E05", Some("Fifth")));
    assert_eq!(files_under(&h.shows()), wanted);
    let play_all = h.record(&id).titles.into_iter().find(|title| title.scan_title == 0).expect("the play-all");
    let filed = play_all.filed.expect("the play-all is filed").path;
    assert_eq!(Path::new(&filed), in_shows(&h, &episode_file("S01E05", Some("Fifth"))));
}
