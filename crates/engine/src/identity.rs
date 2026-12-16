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
use lazymkv_core::lookup::tmdb::TmdbIdentity;
use lazymkv_core::review_doc::IdentityCandidate;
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
    reply: impl FnOnce(Result<Vec<IdentityCandidate>, String>) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let found = panic::catch_unwind(AssertUnwindSafe(|| search(http.as_ref(), token.as_deref(), &query)));
        reply(found.unwrap_or_else(|payload| Err(format!("{SEARCH_PANICKED}{}", panic_text(&*payload)))));
    })
}

/// The search itself: `tmdb_search`'s outcome as the list of candidates, each made by `IdentityCandidate::of` (so its
/// title holds no control character or hiding mark), or the refusal.
fn search(http: &dyn HttpTransport, token: Option<&str>, query: &str) -> Result<Vec<IdentityCandidate>, String> {
    match tmdb_search(http, token, query) {
        Outcome::Answered { value, .. } => Ok(value.results.iter().filter_map(IdentityCandidate::of).collect()),
        Outcome::Miss { .. } => Ok(Vec::new()),
        Outcome::Pending { reason, .. } => Err(format!("TMDb did not answer ({})", reason_text(&reason))),
    }
}

/// The start of the answer of a record fetch whose worker panicked. Def: phase 3 pull request 4, Task 11.
pub(crate) const FETCH_PANICKED: &str = "the TMDb record could not be fetched, so nothing was changed: ";

/// The status file the record's line is written into (design part 8.4).
const STATUS_FILE: &str = "lookup-status.txt";

/// Fetches TMDb's record of `identity` on a thread of its own and hands `reply` the slim `tmdb.json` and
/// `tmdb-record.json` dated `today` (ruling T34-R11), with no season asked: an identity answer is a film. Err is
/// sentence 18: `TMDb has no <kind> <id>; nothing was changed` when TMDb has no such record, else `TMDb did not answer
/// (<reason_text>), so <kind> <id> could not be checked; nothing was changed`, a missing token included (nothing is
/// asked then). A panic is answered as `FETCH_PANICKED` and its text. The owner keeps the handle; a stop does not wait
/// for it. Def: phase 3 pull request 4, Task 11.
pub(crate) fn spawn_fetch(
    http: Arc<dyn HttpTransport>,
    token: Option<String>,
    identity: TmdbIdentity,
    today: String,
    reply: impl FnOnce(Result<Vec<SavedFile>, String>) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let fetch = || fetch(http.as_ref(), token.as_deref(), identity, &today);
        let fetched = panic::catch_unwind(AssertUnwindSafe(fetch));
        reply(fetched.unwrap_or_else(|payload| Err(format!("{FETCH_PANICKED}{}", panic_text(&*payload)))));
    })
}

/// The fetch itself: `refetch_record`'s two files, or sentence 18.
fn fetch(
    http: &dyn HttpTransport,
    token: Option<&str>,
    identity: TmdbIdentity,
    today: &str,
) -> Result<Vec<SavedFile>, String> {
    let named = format!("{} {}", identity.kind.as_str(), identity.id);
    match refetch_record(http, token, identity, Seasons::None, today) {
        Ok(fetched) => Ok(fetched.files),
        Err(PendingReason::Status(404)) => Err(format!("TMDb has no {named}; nothing was changed")),
        Err(reason) => {
            let why = reason_text(&reason);
            Err(format!("TMDb did not answer ({why}), so {named} could not be checked; nothing was changed"))
        }
    }
}

/// Saves a fetched record in the job's local folder (ruling T34-R11): `files` with `write_atomic`, in order, then
/// `lookup-status.txt` with the record's line `tmdb <kind>/<id> 200`. That line replaces the file's earlier record
/// line and its `season-<n>` lines, which named the record the files replace; every other line stays. A status file
/// that is not there is written with that one line. Err is `<path>: <error>` of the first write that failed, or of a
/// status file that cannot be read. Def: phase 3 pull request 4, Task 11.
pub(crate) fn save_record(job_dir: &Path, identity: TmdbIdentity, files: &[SavedFile]) -> Result<(), String> {
    for file in files {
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
    lines.insert(format!("tmdb {}/{}", identity.kind.as_str(), identity.id), "200".to_string());
    write_atomic(&path, status_text(&lines).as_bytes()).map_err(|error| format!("{}: {error}", path.display()))
}

/// A fetched record taken by the job (ruling T34-R11; T34-E22): `save_record`, then the job's lookup book `lookups`
/// made again from the job folder on `today` (`rebuild_book`, as a restart makes it), so the book in memory and the
/// files agree: its record is the answered film's, and no season of an earlier show is owed, which Decide's refetch of
/// owed seasons would otherwise write back over the film's record. It reads only the job folder. When `save_record`
/// fails the book is left as it is. Def: phase 3 pull request 4, Task 11 (fix round 1).
pub(crate) fn take_record(
    job_dir: &Path,
    identity: TmdbIdentity,
    files: &[SavedFile],
    lookups: &Mutex<LookupBook>,
    today: &str,
) -> Result<(), String> {
    save_record(job_dir, identity, files)?;
    let book = rebuild_book(job_dir, today);
    *lookups.lock().unwrap_or_else(PoisonError::into_inner) = book;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_clients::{record_url, search_url, RecordedTransport, TransportError};
    use lazymkv_core::lookup::tmdb::TmdbKind;
    use lazymkv_core::testsupport::Scratch;
    use std::sync::mpsc::channel;

    fn searched(http: RecordedTransport, token: Option<&str>) -> Result<Vec<IdentityCandidate>, String> {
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
        assert_eq!(searched(http, Some("t0k")), Err("TMDb did not answer (TMDb refused the token (HTTP 401))".into()));
    }

    fn film(id: i64) -> TmdbIdentity {
        TmdbIdentity { kind: TmdbKind::Movie, id }
    }

    fn fetched(http: Arc<dyn HttpTransport>, token: Option<&str>) -> Result<Vec<SavedFile>, String> {
        let (sender, receiver) = channel();
        let reply = move |answer| sender.send(answer).unwrap();
        let today = "2026-12-05".to_string();
        spawn_fetch(http, token.map(str::to_string), film(900001), today, reply).join().unwrap();
        receiver.recv().unwrap()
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
        assert_eq!(fetched(Arc::new(http), Some("t0k")), Err("TMDb has no movie 900001; nothing was changed".into()));
        let http = RecordedTransport::new();
        http.fail(&record_url(film(900001)), lazymkv_clients::TransportError::Timeout);
        let refusal = "TMDb did not answer (no answer within 10 s), so movie 900001 could not be checked; nothing was \
                       changed";
        assert_eq!(fetched(Arc::new(http), Some("t0k")), Err(refusal.into()));
        let http = Arc::new(RecordedTransport::new());
        let refusal = "TMDb did not answer (no tmdb_token is set), so movie 900001 could not be checked; nothing was \
                       changed";
        assert_eq!(fetched(Arc::clone(&http) as Arc<dyn HttpTransport>, None), Err(refusal.into()));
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
        assert_eq!(fetched(Arc::new(Panicking), Some("t0k")), Err(refusal));
    }

    #[test]
    fn the_record_line_replaces_the_earlier_record_and_its_seasons() {
        let s = Scratch::new("identity-record");
        let dir = &s.0;
        let status = "dischash 404\nsearch 200\nseason-1 200\ntmdb tv/900013 200\n";
        std::fs::write(dir.join(STATUS_FILE), status).unwrap();
        let files = [SavedFile { name: "tmdb.json".into(), bytes: b"{}\n".to_vec() }];
        save_record(dir, film(900002), &files).unwrap();
        let written = std::fs::read_to_string(dir.join(STATUS_FILE)).unwrap();
        assert_eq!(written, "dischash 404\nsearch 200\ntmdb movie/900002 200\n");
        assert_eq!(std::fs::read(dir.join("tmdb.json")).unwrap(), b"{}\n");
        std::fs::remove_file(dir.join(STATUS_FILE)).unwrap();
        save_record(dir, film(900003), &[]).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(STATUS_FILE)).unwrap(), "tmdb movie/900003 200\n");
    }

    #[test]
    fn a_title_with_control_characters_and_hiding_marks_comes_back_clean() {
        let http = RecordedTransport::new();
        let title = r#""title": "Made\u001b[2J Up\u200b Film\u0007""#;
        let body = format!(r#"{{"results": [{{"media_type": "movie", "id": 900012, {title}}}]}}"#);
        http.answer(&search_url("made up film"), 200, body.as_bytes());
        let title = "Made[2J Up Film".into();
        let film = IdentityCandidate { kind: TmdbKind::Movie, id: 900012, title, year: None, last_filed: false };
        assert_eq!(searched(http, Some("t0k")), Ok(vec![film]));
    }

    #[test]
    fn a_result_with_no_date_has_no_year() {
        let http = RecordedTransport::new();
        let body = br#"{"results": [{"media_type": "movie", "id": 900011, "title": "Made Up Film"}]}"#;
        http.answer(&search_url("made up film"), 200, body);
        let title = "Made Up Film".into();
        let film = IdentityCandidate { kind: TmdbKind::Movie, id: 900011, title, year: None, last_filed: false };
        assert_eq!(searched(http, Some("t0k")), Ok(vec![film]));
    }
}
