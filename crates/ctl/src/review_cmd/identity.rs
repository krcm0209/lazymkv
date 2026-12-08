use lazymkv_core::lookup::tmdb::TmdbKind;
use lazymkv_core::review_doc::{self, IdentityCandidate, PointKind, IDENTITY_ID};
use serde_json::json;

use super::one_line::titled;
use super::peer::Failure;
use super::{Session, NOT_A_CHOICE, NUMBER_NAME, UNREADABLE_REPLY};

/// The most rows of a search that are printed, and that a number can pick (T34-R13).
const SEARCH_ROWS: usize = 10;
/// A TV row was picked (sentence 9).
const TV_ROW: &str = "That is a TV show. lazymkv cannot file episodes yet, so only a film can be chosen.";
/// How the engine's refusal of a search that TMDb did not answer starts (sentence 8 gives it back with a full stop).
const TMDB_SILENT: &str = "TMDb did not answer (";

/// What the owner typed at the identity question.
pub(super) enum Identified {
    /// The answer word for the ID `identity` (`movie <id>`), and how the list of answers names the film.
    Word(String, String),
    /// Enter, or a line of spaces: the identity stays as it is.
    Enter,
    /// The input ended.
    Ended,
    /// A search was refused by the engine, or the connection failed: the exit code, after the failure was printed.
    Failed(i32),
}

impl Session<'_> {
    /// Whether the sheet asks which film this is: it has an identity point that takes answers (a held job's open
    /// point, or any filed job's or `--all`'s). A TV job's has none that does.
    pub(super) fn asks_identity(&self) -> bool {
        self.doc.points.iter().any(|point| {
            point.kind == PointKind::Identity && point.answerable && point.items.iter().any(|id| id == IDENTITY_ID)
        })
    }

    /// The identity question (sentence 7), asked until the owner types Enter, a film, or the input ends. A number picks
    /// from the list last shown: the sheet's, then the latest search's first ten rows; a TV row is refused (sentence 9)
    /// and a number off the list is no choice. `movie <id>` is taken as typed, and the engine asks TMDb about it when
    /// it takes the answer. Any other text is searched, and the question is asked again.
    pub(super) fn ask_identity(&mut self) -> Identified {
        let mut listed: Vec<IdentityCandidate> = self.doc.identity.candidates.clone();
        loop {
            let _ = writeln!(self.out, "{}", review_doc::identity_question());
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Identified::Ended };
            if typed.is_empty() {
                return Identified::Enter;
            }
            if let Some(id) = movie_id(&typed) {
                return Identified::Word(format!("movie {id}"), format!("TMDb {id}"));
            }
            if typed.bytes().all(|byte| byte.is_ascii_digit()) {
                let picked = typed.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|at| listed.get(at));
                match picked {
                    Some(found) if found.kind == TmdbKind::Movie => {
                        let film = format!("{}, TMDb {}", titled(found), found.id);
                        return Identified::Word(format!("movie {}", found.id), film);
                    }
                    Some(_) => {
                        let _ = writeln!(self.out, "{TV_ROW}");
                    }
                    None => {
                        let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                        let _ = writeln!(self.out, "{NUMBER_NAME}");
                    }
                }
                continue;
            }
            match self.search(&typed) {
                Ok(Some(rows)) => listed = rows,
                Ok(None) => {}
                Err(code) => return Identified::Failed(code),
            }
        }
    }

    /// Searches TMDb for `text` through the engine and prints the first ten rows (sentence 3's form, `identity_row`).
    /// Ok(None) when there is no row to pick from: TMDb found nothing, or did not answer (sentence 8), which are said
    /// here. Err is the exit code of any other failure, which is reported on standard error.
    fn search(&mut self, text: &str) -> Result<Option<Vec<IdentityCandidate>>, i32> {
        let reply = self.peer.ask("identity_search", json!({"job": self.job, "query": text}));
        let result = match reply {
            Ok(result) => result,
            Err(Failure::Refused { message, .. }) if message.starts_with(TMDB_SILENT) => {
                let _ = writeln!(self.out, "{message}.");
                return Ok(None);
            }
            Err(failure) => return Err(failure.report(self.err)),
        };
        let rows = result.get("results").cloned();
        let rows = rows.and_then(|rows| serde_json::from_value::<Vec<IdentityCandidate>>(rows).ok());
        let Some(mut rows) = rows else {
            return Err(Failure::Gone(format!("lazymkvctl: {UNREADABLE_REPLY}")).report(self.err));
        };
        rows.truncate(SEARCH_ROWS);
        if rows.is_empty() {
            let _ = writeln!(self.out, "TMDb found nothing for \"{text}\".");
            return Ok(None);
        }
        for (at, row) in rows.iter().enumerate() {
            let _ = writeln!(self.out, "{}", review_doc::identity_row(at + 1, row));
        }
        Ok(Some(rows))
    }
}

/// `movie <id>` as typed: the word `movie` in any case and a whole TMDb ID above 0, with white space between. Any other
/// text, `movie night` too, is a name to search for.
fn movie_id(typed: &str) -> Option<i64> {
    match typed.split_whitespace().collect::<Vec<&str>>().as_slice() {
        [word, id] if word.eq_ignore_ascii_case("movie") && id.bytes().all(|byte| byte.is_ascii_digit()) => {
            id.parse::<i64>().ok().filter(|id| *id > 0)
        }
        _ => None,
    }
}
