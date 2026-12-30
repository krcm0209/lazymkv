//! The workers that ask TMDb for the review's identity (phase 3 design, part 8.4; rulings T34-R11, T34-R13): a search
//! for a name the owner typed, and the fetch of the record of the film the owner answered, each run on a thread of its
//! own because it asks the network, which the owner thread never does. Neither saves nor logs anything, and no answer
//! holds the token. The fetched record is saved by the owner thread in the job's local folder (`save_record`).
//! Def: phase 3 pull request 4, Task 10 (the search), Task 11 (the fetch).

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use lazymkv_clients::{
    reason_text, refetch_record, status_text, tmdb_search, HttpTransport, LookupBook, Outcome, PendingReason,
    SavedFile, Seasons,
};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbRecord};
use lazymkv_core::refusal::{Refusal, RefusalCode};
use lazymkv_core::review_doc::{IdentityCandidate, IDENTITY_ID};
use lazymkv_platform::write_atomic;

use crate::owner::panic_text;
use crate::restart::rebuild_book;

/// The start of the answer of a search whose worker panicked. Def: phase 3 pull request 4, Task 10.
pub(crate) const SEARCH_PANICKED: &str = "the search could not be made: ";

/// Asks TMDb's `/search/multi` for `query` on a thread of its own and hands the answer to `reply` (ruling T34-R13):
/// every movie and TV result of the first page in TMDb's order, people left out and no test of plausibility. A 404 is
/// an empty list. TMDb not answering, a missing token included (nothing is asked then), is `TMDb did not answer
/// (<reason_text>)`. A panic is answered as `SEARCH_PANICKED` and its text. The owner keeps the handle; a stop does
/// not wait for it. Def: phase 3 pull request 4, Task 10.
pub(crate) fn spawn_search(
    http: Arc<dyn HttpTransport>,
    token: Option<String>,
    query: String,
    reply: impl FnOnce(Result<Vec<IdentityCandidate>, Refusal>) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let found = panic::catch_unwind(AssertUnwindSafe(|| search(http.as_ref(), token.as_deref(), &query)));
        reply(found.unwrap_or_else(|payload| Err(format!("{SEARCH_PANICKED}{}", panic_text(&*payload)).into())));
    })
}

/// The search itself: `tmdb_search`'s outcome as the list of candidates, each made by `IdentityCandidate::of` (so its
/// title holds no control character or hiding mark), or the refusal.
fn search(http: &dyn HttpTransport, token: Option<&str>, query: &str) -> Result<Vec<IdentityCandidate>, Refusal> {
    match tmdb_search(http, token, query) {
        Outcome::Answered { value, .. } => Ok(value.results.iter().filter_map(IdentityCandidate::of).collect()),
        Outcome::Miss { .. } => Ok(Vec::new()),
        Outcome::Pending { reason, .. } => Err(silent(format!("TMDb did not answer ({})", reason_text(&reason)))),
    }
}

/// `message` as the refusal of a request whose question TMDb did not answer. It is about the identity, since that is
/// what TMDb was asked for, also where a season of it could not be read. Def: the review page's answers, task 1.
fn silent(message: String) -> Refusal {
    Refusal::new(RefusalCode::TmdbSilent, message).about(IDENTITY_ID)
}

/// The start of the answer of a record fetch whose worker panicked. Def: phase 3 pull request 4, Task 11.
pub(crate) const FETCH_PANICKED: &str = "the TMDb record could not be fetched, so nothing was changed: ";

/// The status file the record's line is written into (design part 8.4).
const STATUS_FILE: &str = "lookup-status.txt";

/// A TMDb record fetched for a review (ruling T34-R11; phase 4 design, part 8.2): the identity, the slim `tmdb.json`
/// and `tmdb-record.json` dated the fetch's day, the parsed record with each season merged, and each season asked with
/// its status. Def: phase 4 pull request 3, Task 7 (from the two files phase 3 pull request 4 fetched).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fetched {
    pub identity: TmdbIdentity,
    pub files: Vec<SavedFile>,
    pub record: TmdbRecord,
    /// Each season asked, with its status: 200 merged, 404 not there.
    pub seasons: Vec<(u32, u16)>,
}

impl Fetched {
    /// Whether this fetch is of `identity` and holds each of `seasons`, answered or not there (T43-R14).
    pub(crate) fn holds(&self, identity: TmdbIdentity, seasons: &[u32]) -> bool {
        self.identity == identity && seasons.iter().all(|n| self.seasons.iter().any(|(asked, _)| asked == n))
    }
}

/// Why a fetch gave no record: the reason TMDb did not answer, as `reason_text` words it (sentence 13's), and the
/// refusal of an approval (sentence 18 for the record, sentence 27 for a season), whose code says whether TMDb has no
/// such record or did not answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Missed {
    pub why: String,
    pub refusal: Refusal,
}

/// Fetches TMDb's record of `identity` and its `seasons` on a thread of its own and hands `reply` the `Fetched`
/// dated `today` (ruling T34-R11; T43-R13), or the refusal (`fetch`). A panic is answered as `FETCH_PANICKED` and its
/// text. The owner keeps the handle; a stop does not wait for it. Def: phase 3 pull request 4, Task 11. Changed: phase
/// 4 pull request 3, Task 7.
pub(crate) fn spawn_fetch(
    http: Arc<dyn HttpTransport>,
    token: Option<String>,
    identity: TmdbIdentity,
    seasons: Seasons,
    today: String,
    reply: impl FnOnce(Result<Fetched, Refusal>) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let fetch = || fetch(http.as_ref(), token.as_deref(), identity, seasons, &today);
        let fetched = panic::catch_unwind(AssertUnwindSafe(fetch));
        reply(fetched.unwrap_or_else(|payload| Err(format!("{FETCH_PANICKED}{}", panic_text(&*payload)).into())));
    })
}

/// The fetch itself (`refetch_record`): the record and the seasons `seasons` names (none for a film), each merged
/// season 200 and each TMDb does not have 404. Err is sentence 18 for the record: `TMDb has no <kind> <id>; nothing
/// was changed` when TMDb has no such record, else `TMDb did not answer (<reason_text>), so <kind> <id> could not be
/// checked; nothing was changed`, a missing token included (nothing is asked then); and sentence 27 for the first
/// season left pending: `TMDb did not answer (<reason_text>), so season <n> of <kind> <id> could not be read; nothing
/// was changed`. Def: phase 3 pull request 4, Task 11. Changed: phase 4 pull request 3, Task 7.
pub(crate) fn fetch(
    http: &dyn HttpTransport,
    token: Option<&str>,
    identity: TmdbIdentity,
    seasons: Seasons,
    today: &str,
) -> Result<Fetched, Refusal> {
    fetch_or_missed(http, token, identity, seasons, today).map_err(|missed| missed.refusal)
}

/// `fetch`, with the reason TMDb did not answer beside the refusal, for a sheet's sentence 13 (`review_build`).
pub(crate) fn fetch_or_missed(
    http: &dyn HttpTransport,
    token: Option<&str>,
    identity: TmdbIdentity,
    seasons: Seasons,
    today: &str,
) -> Result<Fetched, Missed> {
    let named = format!("{} {}", identity.kind.as_str(), identity.id);
    let fetched = match refetch_record(http, token, identity, seasons, today) {
        Ok(fetched) => fetched,
        Err(PendingReason::Status(404)) => {
            let why = reason_text(&PendingReason::Status(404));
            let message = format!("TMDb has no {named}; nothing was changed");
            return Err(Missed { why, refusal: Refusal::new(RefusalCode::TmdbUnknown, message).about(IDENTITY_ID) });
        }
        Err(reason) => {
            let why = reason_text(&reason);
            let message = format!("TMDb did not answer ({why}), so {named} could not be checked; nothing was changed");
            return Err(Missed { why, refusal: silent(message) });
        }
    };
    if let Some((n, reason)) = &fetched.seasons.pending {
        let why = reason_text(reason);
        let message =
            format!("TMDb did not answer ({why}), so season {n} of {named} could not be read; nothing was changed");
        return Err(Missed { why, refusal: silent(message) });
    }
    let merged = fetched.seasons.merged.iter().map(|n| (*n, 200));
    let mut asked: Vec<(u32, u16)> = merged.chain(fetched.seasons.missing.iter().map(|n| (*n, 404))).collect();
    asked.sort_unstable();
    Ok(Fetched { identity, files: fetched.files, record: fetched.record, seasons: asked })
}

/// Saves a fetched record in the job's local folder (ruling T34-R11): its files with `write_atomic`, in order, then
/// `lookup-status.txt` with the record's line `tmdb <kind>/<id> 200` and one line `season-<n> <status>` for each
/// season fetched. Those lines replace the file's earlier record line and its `season-<n>` lines, which named the
/// record the files replace; every other line stays. A status file that is not there is written with those lines. Err
/// is `<path>: <error>` of the first write that failed, or of a status file that cannot be read. Def: phase 3 pull
/// request 4, Task 11. Changed: phase 4 pull request 3, Task 7.
pub(crate) fn save_record(job_dir: &Path, fetched: &Fetched) -> Result<(), String> {
    for file in &fetched.files {
        let path = job_dir.join(&file.name);
        write_atomic(&path, &file.bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    let path = job_dir.join(STATUS_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let mut lines: BTreeMap<String, String> = text
        .lines()
        .filter_map(|line| line.rsplit_once(' '))
        .filter(|(key, _)| !key.starts_with("tmdb ") && !key.starts_with("season-"))
        .map(|(key, status)| (key.to_string(), status.to_string()))
        .collect();
    let identity = fetched.identity;
    lines.insert(format!("tmdb {}/{}", identity.kind.as_str(), identity.id), "200".to_string());
    for (n, status) in &fetched.seasons {
        lines.insert(format!("season-{n}"), status.to_string());
    }
    write_atomic(&path, status_text(&lines).as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

/// A fetched record taken by the job (ruling T34-R11; T34-E22): `save_record`, then the job's lookup book `lookups`
/// made again from the job folder on `today` (`rebuild_book`, as a restart makes it), so the book in memory and the
/// files agree: its record is the answered identity's, with the seasons fetched, and no season of an earlier show is
/// owed, which Decide's refetch of owed seasons would otherwise write back over the record. It reads only the job
/// folder. When `save_record` fails the book is left as it is. Def: phase 3 pull request 4, Task 11 (fix round 1).
/// Changed: phase 4 pull request 3, Task 7.
pub(crate) fn take_record(
    job_dir: &Path,
    fetched: &Fetched,
    lookups: &Mutex<LookupBook>,
    today: &str,
) -> Result<(), String> {
    save_record(job_dir, fetched)?;
    let book = rebuild_book(job_dir, today);
    *lookups.lock().unwrap_or_else(PoisonError::into_inner) = book;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_clients::{record_url, search_url, season_url, RecordedTransport, TransportError};
    use lazymkv_core::lookup::tmdb::TmdbKind;
    use lazymkv_core::testsupport::Scratch;
    use std::sync::mpsc::channel;

    fn searched(http: RecordedTransport, token: Option<&str>) -> Result<Vec<IdentityCandidate>, Refusal> {
        let (sender, receiver) = channel();
        let reply = move |answer| sender.send(answer).unwrap();
        spawn_search(Arc::new(http), token.map(str::to_string), "made up film".to_string(), reply).join().unwrap();
        receiver.recv().unwrap()
    }

    #[test]
    fn a_404_is_an_empty_list() {
        let http = RecordedTransport::new();
        http.answer(&search_url("made up film"), 404, b"");
        assert_eq!(searched(http, Some("t0k")), Ok(Vec::new()));
    }

    #[test]
    fn a_refused_token_is_tmdb_not_answering_and_the_token_is_not_named() {
        let http = RecordedTransport::new();
        http.answer(&search_url("made up film"), 401, b"");
        let refusal = no_answer("TMDb did not answer (TMDb refused the token (HTTP 401))");
        assert_eq!(searched(http, Some("t0k")), Err(refusal));
    }

    /// RF-R6: `message` as the refusal of a TMDb that did not answer, which is about the identity.
    fn no_answer(message: &str) -> Refusal {
        Refusal::new(RefusalCode::TmdbSilent, message).about("identity")
    }

    fn film(id: i64) -> TmdbIdentity {
        TmdbIdentity { kind: TmdbKind::Movie, id }
    }

    fn fetched(http: Arc<dyn HttpTransport>, token: Option<&str>) -> Result<Vec<SavedFile>, Refusal> {
        let (sender, receiver) = channel();
        let reply = move |answer| sender.send(answer).unwrap();
        let today = "2026-12-05".to_string();
        spawn_fetch(http, token.map(str::to_string), film(900001), Seasons::None, today, reply).join().unwrap();
        receiver.recv().unwrap().map(|fetched| fetched.files)
    }

    fn show(id: i64) -> TmdbIdentity {
        TmdbIdentity { kind: TmdbKind::Tv, id }
    }

    /// A made-up show's record listing seasons 1 and 3.
    const SHOW_BODY: &[u8] = br#"{"id": 900401, "name": "Made Up", "first_air_date": "2005-01-02",
        "seasons": [{"season_number": 1, "episode_count": 2}, {"season_number": 3, "episode_count": 2}]}"#;

    /// Season `n` of the made-up show, with two episodes.
    fn season_body(n: u32) -> String {
        format!(r#"{{"season_number": {n}, "episodes": [{{"episode_number": 1, "name": "One", "runtime": 44}},
            {{"episode_number": 2, "name": "Two", "runtime": 44}}]}}"#)
    }

    /// T43-R13, sentence 27: a show's season TMDb does not answer for refuses the fetch, with the season named; a
    /// season TMDb does not have is fetched as 404 and refuses nothing.
    #[test]
    fn a_season_tmdb_does_not_answer_for_is_sentence_27() {
        let http = RecordedTransport::new();
        http.answer(&record_url(show(900401)), 200, SHOW_BODY);
        http.fail(&season_url(900401, 3), TransportError::Timeout);
        let seasons = Seasons::Chain { season: Some(3), plan: vec![] };
        let refusal = "TMDb did not answer (no answer within 10 s), so season 3 of tv 900401 could not be read; \
                       nothing was changed";
        assert_eq!(fetch(&http, Some("t0k"), show(900401), seasons, "2026-12-16"), Err(no_answer(refusal)));
        let http = RecordedTransport::new();
        http.answer(&record_url(show(900401)), 200, SHOW_BODY);
        http.answer(&season_url(900401, 3), 200, season_body(3).as_bytes());
        http.answer(&season_url(900401, 9), 404, b"");
        let seasons = Seasons::Chain { season: Some(9), plan: vec![3] };
        let fetched = fetch(&http, Some("t0k"), show(900401), seasons, "2026-12-16").unwrap();
        assert_eq!(fetched.seasons, vec![(3, 200), (9, 404)]);
        assert_eq!(fetched.record.season(3).map(|season| season.episodes.len()), Some(2));
        assert!(fetched.holds(show(900401), &[3, 9]) && !fetched.holds(show(900401), &[1]));
    }

    /// T43-R13: the status file of a saved show's record names each season fetched with its status, and no season line
    /// of the record it replaced stays.
    #[test]
    fn a_saved_show_record_lists_its_seasons_in_the_status_file() {
        let s = Scratch::new("identity-show-record");
        let dir = &s.0;
        let status = "dischash 404\nseason-1 200\nseason-2 404\ntmdb tv/900013 200\n";
        std::fs::write(dir.join(STATUS_FILE), status).unwrap();
        let http = RecordedTransport::new();
        http.answer(&record_url(show(900401)), 200, SHOW_BODY);
        http.answer(&season_url(900401, 3), 200, season_body(3).as_bytes());
        http.answer(&season_url(900401, 9), 404, b"");
        let seasons = Seasons::Chain { season: Some(9), plan: vec![3] };
        let fetched = fetch(&http, Some("t0k"), show(900401), seasons, "2026-12-16").unwrap();
        save_record(dir, &fetched).unwrap();
        let written = std::fs::read_to_string(dir.join(STATUS_FILE)).unwrap();
        assert_eq!(written, "dischash 404\nseason-3 200\nseason-9 404\ntmdb tv/900401 200\n");
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("tmdb-record.json")).unwrap()).unwrap();
        assert_eq!(record["id"].as_i64(), Some(900401));
    }

    #[test]
    fn a_fetched_record_gives_its_two_files_dated_today() {
        let http = RecordedTransport::new();
        let body = br#"{"id": 900001, "title": "Made Up Film", "release_date": "2001-02-03"}"#;
        http.answer(&record_url(film(900001)), 200, body);
        let files = fetched(Arc::new(http), Some("t0k")).unwrap();
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, ["tmdb.json", "tmdb-record.json"]);
        let record: serde_json::Value = serde_json::from_slice(&files[1].bytes).unwrap();
        assert_eq!((record["id"].as_i64(), record["fetched_at"].as_str()), (Some(900001), Some("2026-12-05")));
    }

    #[test]
    fn sentence_18_has_a_form_for_an_unknown_id_and_one_for_tmdb_not_answering() {
        let http = RecordedTransport::new();
        http.answer(&record_url(film(900001)), 404, b"");
        let unknown = Refusal::new(RefusalCode::TmdbUnknown, "TMDb has no movie 900001; nothing was changed");
        assert_eq!(fetched(Arc::new(http), Some("t0k")), Err(unknown.about("identity")));
        let http = RecordedTransport::new();
        http.fail(&record_url(film(900001)), lazymkv_clients::TransportError::Timeout);
        let refusal = "TMDb did not answer (no answer within 10 s), so movie 900001 could not be checked; nothing was \
                       changed";
        assert_eq!(fetched(Arc::new(http), Some("t0k")), Err(no_answer(refusal)));
        let http = Arc::new(RecordedTransport::new());
        let refusal = "TMDb did not answer (no tmdb_token is set), so movie 900001 could not be checked; nothing was \
                       changed";
        assert_eq!(fetched(Arc::clone(&http) as Arc<dyn HttpTransport>, None), Err(no_answer(refusal)));
        assert_eq!(http.requests(), Vec::new(), "nothing is asked without a token");
    }

    /// A transport whose every call panics.
    struct Panicking;

    impl HttpTransport for Panicking {
        fn get(&self, _: &str, _: &[(&str, &str)]) -> Result<lazymkv_clients::Response, TransportError> {
            panic!("made up failure")
        }
        fn post(&self, _: &str, _: &[(&str, &str)], _: &[u8]) -> Result<lazymkv_clients::Response, TransportError> {
            panic!("made up failure")
        }
        fn connect(&self, _: &str, _: u16) -> Result<(), TransportError> {
            panic!("made up failure")
        }
    }

    #[test]
    fn a_fetch_that_panics_is_answered_as_a_refusal() {
        let refusal = format!("{FETCH_PANICKED}made up failure");
        assert_eq!(fetched(Arc::new(Panicking), Some("t0k")), Err(Refusal::from(refusal)));
    }

    /// A fetch of the film `identity` with `files` and no season.
    fn saved(identity: TmdbIdentity, files: Vec<SavedFile>) -> Fetched {
        let record = TmdbRecord {
            identity, title: "Made Up Film".into(), original_title: "Made Up Film".into(), year: None,
            original_language: None, runtime: None, imdb_id: None, tvdb_id: None, seasons: Vec::new(),
        };
        Fetched { identity, files, record, seasons: Vec::new() }
    }

    #[test]
    fn the_record_line_replaces_the_earlier_record_and_its_seasons() {
        let s = Scratch::new("identity-record");
        let dir = &s.0;
        let status = "dischash 404\nsearch 200\nseason-1 200\ntmdb tv/900013 200\n";
        std::fs::write(dir.join(STATUS_FILE), status).unwrap();
        let files = vec![SavedFile { name: "tmdb.json".into(), bytes: b"{}\n".to_vec() }];
        save_record(dir, &saved(film(900002), files)).unwrap();
        let written = std::fs::read_to_string(dir.join(STATUS_FILE)).unwrap();
        assert_eq!(written, "dischash 404\nsearch 200\ntmdb movie/900002 200\n");
        assert_eq!(std::fs::read(dir.join("tmdb.json")).unwrap(), b"{}\n");
        std::fs::remove_file(dir.join(STATUS_FILE)).unwrap();
        save_record(dir, &saved(film(900003), Vec::new())).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(STATUS_FILE)).unwrap(), "tmdb movie/900003 200\n");
    }

    #[test]
    fn a_title_with_control_characters_and_hiding_marks_comes_back_clean() {
        let http = RecordedTransport::new();
        let title = r#""title": "Made\u001b[2J Up\u200b Film\u0007""#;
        let body = format!(r#"{{"results": [{{"media_type": "movie", "id": 900012, {title}}}]}}"#);
        http.answer(&search_url("made up film"), 200, body.as_bytes());
        let title = "Made[2J Up Film".into();
        let kind = TmdbKind::Movie;
        let film = IdentityCandidate { kind, id: 900012, title, year: None, last_filed: false, by_label: false };
        assert_eq!(searched(http, Some("t0k")), Ok(vec![film]));
    }

    #[test]
    fn a_result_with_no_date_has_no_year() {
        let http = RecordedTransport::new();
        let body = br#"{"results": [{"media_type": "movie", "id": 900011, "title": "Made Up Film"}]}"#;
        http.answer(&search_url("made up film"), 200, body);
        let title = "Made Up Film".into();
        let kind = TmdbKind::Movie;
        let film = IdentityCandidate { kind, id: 900011, title, year: None, last_filed: false, by_label: false };
        assert_eq!(searched(http, Some("t0k")), Ok(vec![film]));
    }
}
