//! The workers that ask TMDb for the review's identity (phase 3 design, part 8.4; ruling T34-R13): a search for a name
//! the owner typed, run on a thread of its own because it asks the network, which the owner thread never does. It
//! saves nothing and logs nothing, and no answer holds the token. Def: phase 3 pull request 4, Task 10.

use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use lazymkv_clients::{reason_text, tmdb_search, HttpTransport, Outcome};
use lazymkv_core::review_doc::IdentityCandidate;

use crate::owner::panic_text;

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

/// The search itself: `tmdb_search`'s outcome as the list of candidates, or the refusal.
fn search(http: &dyn HttpTransport, token: Option<&str>, query: &str) -> Result<Vec<IdentityCandidate>, String> {
    match tmdb_search(http, token, query) {
        Outcome::Answered { value, .. } => Ok(value
            .results
            .iter()
            .filter_map(|result| {
                let identity = result.identity()?;
                let title = result.display_title().to_string();
                Some(IdentityCandidate { kind: identity.kind, id: identity.id, title, year: result.year() })
            })
            .collect()),
        Outcome::Miss { .. } => Ok(Vec::new()),
        Outcome::Pending { reason, .. } => Err(format!("TMDb did not answer ({})", reason_text(&reason))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_clients::{search_url, RecordedTransport};
    use lazymkv_core::lookup::tmdb::TmdbKind;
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

    #[test]
    fn a_result_with_no_date_has_no_year() {
        let http = RecordedTransport::new();
        let body = br#"{"results": [{"media_type": "movie", "id": 900011, "title": "Made Up Film"}]}"#;
        http.answer(&search_url("made up film"), 200, body);
        let film = IdentityCandidate { kind: TmdbKind::Movie, id: 900011, title: "Made Up Film".into(), year: None };
        assert_eq!(searched(http, Some("t0k")), Ok(vec![film]));
    }
}
