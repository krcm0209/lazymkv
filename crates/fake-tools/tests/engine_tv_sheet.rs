//! Whole TV jobs through the review sheet on stand-in tools (phase 4 design, parts 8.2 to 8.6, 12 and 14 item 3): the
//! engine builds a show's sheet on request, fetching what TMDb it needs and saving nothing (Z4-31, T43-R14), and an
//! approval with a show, a season and episode numbers is checked against that sheet, fetched for if needed, saved and
//! filed (T43-R12, T43-R13). Every name and ID is made up.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use common::Client;
use lazymkv_clients::{record_url, season_url, TransportError};
use lazymkv_core::job::Event;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{PointKind, ReviewDoc};
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

/// The disc every job here is: `movie-direct`'s name over `tv-mapped-season`'s volume, which TheDiscDB does not know
/// (`tv-unknown-season`).
const DISC: &str = "movie-direct";
/// The show the name's search finds (`tv-mapped-season`'s), which the lookups take as the plan's identity.
const SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900201 };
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

/// Records `SHOW`'s record and its season 1 from `tv-mapped-season`'s files.
fn answer_show(h: &Harness) {
    let record = fs::read(h.tools().join("tmdb-tv-answer.json")).unwrap();
    let season = fs::read(h.tools().join("tmdb-season-answer.json")).unwrap();
    h.http().answer(&record_url(SHOW), 200, &record);
    h.http().answer(&season_url(SHOW.id, 1), 200, &season);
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

/// A title's episodes answer.
fn episodes(title: u32, season: u32, numbers: &[u32]) -> Value {
    json!({"title": title, "role": "episodes", "season": season, "episodes": numbers})
}

/// A title not wanted.
fn not_wanted(title: u32) -> Value {
    json!({"title": title, "role": "ignored"})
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
/// under the Shows folder. review.json holds the answers, lookup-status.txt the season, and the stored session the
/// disc's episodes 1 to 4.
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
    assert!(job_file(&h, &id, "lookup-status.txt").lines().any(|line| line == "season-1 200"));
    let session = stored_session(&h, SHOW.id, 1);
    let entries = entries_of(&session, &h.fingerprint(DISC));
    let episodes: Vec<u32> = entries.into_iter().map(|(episode, _)| episode).collect();
    assert_eq!(episodes, [1, 2, 3, 4]);
}

/// T43-R11, design part 8.6: an approval that answers one title of a show's sheet files every wanted title, the
/// answered one as answered and the others as their lines show. The extra's line shows episode 5, so it is filed too.
#[test]
fn an_approval_answering_one_title_files_the_others_as_their_lines_show() {
    let h = harness();
    let id = held(&h);
    let mut c = client(&h);
    let overrides = json!({"season": 1, "titles": [episodes(0, 1, &[1])]});
    assert_eq!(approve(&mut c, &id, overrides), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let mut filed = mapped_files();
    filed.insert(episode_file("S01E05", Some("Fifth")));
    assert_eq!(files_under(&h.shows()), filed);
    let review: Value = serde_json::from_str(&job_file(&h, &id, "review.json")).unwrap();
    let saved = json!([episodes(0, 1, &[1]), episodes(1, 1, &[2, 3]), episodes(2, 1, &[4]), episodes(4, 1, &[5])]);
    assert_eq!(review["overrides"]["titles"], saved);
}

/// Review point 4 (T43-R15): an identity and a season answered together, both other than the plan's (the plan's show
/// is `SHOW` and its season unknown), make the plan again under the answered show. Only the extra title is answered,
/// so the season answer is what gives the three other titles their season. The files are under `OTHER`'s folder, the
/// stored session of `OTHER`'s season 1 holds the episodes the titles were filed with, and `SHOW`'s season 1 holds no
/// entry of this disc.
#[test]
fn an_identity_and_a_season_answered_together_store_what_was_filed() {
    let h = harness();
    let id = held(&h);
    answer_other(&h);
    let mut c = client(&h);
    let overrides = json!({"identity": OTHER, "season": 1, "titles": [not_wanted(4)]});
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

/// Design part 8.6 (T34-E12 lifted): a disc TheDiscDB maps with episode numbers and no season is held; a season answer
/// alone fills the titles' season, and the job files.
#[test]
fn a_season_answer_alone_files_a_mapped_disc_whose_season_was_not_known() {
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
    assert_eq!(approve(&mut c, &id, json!({"season": 1})), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    // TheDiscDB's map names each episode, so these files carry the names engine_tv.rs's mapped test files.
    let named = |code: &str, name: &str| format!("{SHOW_FOLDER}/Season 01/{STEM} - {code} - {name}.mkv");
    let filed: BTreeSet<String> =
        [named("S01E01", "First"), named("S01E02-E03", "Second and Third"), named("S01E04", "Fourth")].into();
    assert_eq!(files_under(&h.shows()), filed);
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

/// Design part 8.6, sentence 28: with no Shows folder set, a TV job answered in full is held again, and its sheet's
/// episodes point says why nothing was filed.
#[test]
fn a_tv_job_with_no_shows_folder_is_held_again_and_says_so() {
    let all = ["movie-direct", "tv-mapped-season", "tv-unknown-season"];
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &all, json!({}));
    let id = held(&h);
    let mut c = client(&h);
    assert_eq!(approve(&mut c, &id, json!({"identity": SHOW, "titles": every_title()})), None);
    ended(&h, &id);
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let doc = sheet(&mut c, &id, json!({}));
    let point = doc.points.iter().find(|point| point.kind == PointKind::Titles);
    let point = point.unwrap_or_else(|| panic!("the episodes point: {}", serde_json::to_string_pretty(&doc).unwrap()));
    let why = "Nothing was filed: no Shows folder is set. Set tv_root and file the job again.";
    assert!(point.sentence.contains(why), "{}", point.sentence);
    // Setting the folder is not an answer on the sheet: the point takes none, and the head line counts it as open.
    assert!(!point.answerable, "{point:?}");
    let head = lazymkv_core::review_doc::render(&doc).lines().next().unwrap().to_string();
    assert!(head.ends_with("One point is open and cannot be answered yet."), "{head}");
    assert!(files_under(h.library()).is_empty(), "{:?}", files_under(h.library()));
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

/// The keys of the titles whose rip is on staging for the job: `<staging>/<id>/rip/<key>/title_tNN.mkv`.
fn ripped_keys(h: &Harness, id: &str) -> Vec<String> {
    let all = ["t00-00800", "t01-00801", "t02-00802", "t03-00803"];
    let on_staging = |key: &str| {
        let file = format!("title_{}.mkv", &key[..3]);
        h.staging().join(id).join("rip").join(key).join(file).is_file()
    };
    all.into_iter().filter(|key| on_staging(key)).map(str::to_string).collect()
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
    let refusal = format!("job {id} is Filed: only a held job can be discarded with an identity to remember");
    assert_eq!(c.err("discard", json!({"job": id, "remember": OTHER})), refusal);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed");
    assert_eq!((remembered_file(&h), folder_bytes(&h, &id)), (remembered, folder));
    // A failed job is refused the same way, not discarded.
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
    let mut c = client(&h);
    let refusal = c.err("discard", json!({"job": id, "remember": SHOW}));
    assert!(refusal.starts_with(&format!("{}: ", blocker.display())), "{refusal}");
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview");
    assert_eq!((folder_bytes(&h, &id), h.transitions(&id).len()), (before, transitions));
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
