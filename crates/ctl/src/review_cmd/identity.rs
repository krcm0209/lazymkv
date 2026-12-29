use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{self, IdentityCandidate, PointKind, IDENTITY_ID};
use serde_json::json;

use crate::peer::{ask, Failure, UNREADABLE_REPLY};

use super::one_line::titled;
use super::{Session, NOT_A_CHOICE, NUMBER_NAME};

/// The most rows of a search that are printed, and that a number can pick (T34-R13).
const SEARCH_ROWS: usize = 10;
/// How the engine's refusal of a search that TMDb did not answer starts (sentence 8 gives it back with a full stop).
const TMDB_SILENT: &str = "TMDb did not answer (";

/// What the owner typed at the identity question.
pub(super) enum Identified {
    /// The answer word for the ID `identity` (`movie <id>` or `tv <id>`), how the list of answers names it, and the
    /// identity itself.
    Word(String, String, TmdbIdentity),
    /// Enter, or a line of spaces, where the list has no default: the identity stays as it is.
    Enter,
    /// The input ended.
    Ended,
    /// A search was refused by the engine, or the connection failed: the exit code, after the failure was printed.
    Failed(i32),
}

impl Session<'_> {
    /// Whether the sheet asks which film or show this is: it has an identity point that takes answers (a held job's
    /// open point, or any filed job's or `--all`'s). A TV plan's held after its copy has none that does.
    pub(super) fn asks_identity(&self) -> bool {
        self.doc.points.iter().any(|point| {
            point.kind == PointKind::Identity && point.answerable && point.items.iter().any(|id| id == IDENTITY_ID)
        })
    }

    /// The identity question (phase 4's sentence 4), asked until the owner types Enter, a film or a show, or the input
    /// ends. A number picks from the list last shown: the sheet's, then the latest search's first ten rows; a number
    /// off the list is no choice. `movie <id>` and `tv <id>` are taken as typed, and the engine asks TMDb about them.
    /// Any other text is searched, and the question is asked again. Enter takes the sheet's default (Z4-7) while the
    /// sheet's list is the one shown; after a search, and on a list with no default, Enter leaves the identity as it
    /// is.
    pub(super) fn ask_identity(&mut self) -> Identified {
        let mut listed: Vec<IdentityCandidate> = self.doc.identity.candidates.clone();
        let mut default = self.doc.identity.default.filter(|at| *at < listed.len());
        loop {
            let _ = writeln!(self.out, "{}", review_doc::identity_question(default));
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Identified::Ended };
            if typed.is_empty() {
                return match default.and_then(|at| listed.get(at)) {
                    Some(found) => {
                        self.by_enter.insert(IDENTITY_ID.to_string());
                        picked(found)
                    }
                    None => Identified::Enter,
                };
            }
            if let Some(identity) = typed_identity(&typed) {
                let word = format!("{} {}", kind_word(identity.kind), identity.id);
                return Identified::Word(word, format!("TMDb {}", identity.id), identity);
            }
            if typed.bytes().all(|byte| byte.is_ascii_digit()) {
                let at = typed.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
                if let Some(found) = at.and_then(|at| listed.get(at)) {
                    return picked(found);
                }
                let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                let _ = writeln!(self.out, "{NUMBER_NAME}");
                continue;
            }
            match self.search(&typed) {
                Ok(Some(rows)) => {
                    listed = rows;
                    default = None;
                }
                Ok(None) => {}
                Err(code) => return Identified::Failed(code),
            }
        }
    }

    /// On a job held for its film's length whose sheet does not ask which film it is, says how to be asked: a wrong
    /// film found for the disc is a likely cause, and with `--all` the sheet has an identity point (PU-1). Said before
    /// the first question, when only the sheet has been asked for, so leaving there changes nothing.
    pub(super) fn say_how_to_name_another_film(&mut self) {
        if self.asks_identity() || !self.doc.reasons.contains(&ReviewReason::FilmTooShort) {
            return;
        }
        let _ = writeln!(
            self.out,
            "If this disc holds another film, press Ctrl+C and run: lazymkvctl review {} --all",
            self.job
        );
    }

    /// Prints the identity point's sentence when it says how little the disc holds of the film the sheet is built for
    /// (PU-1, `DocIdentity::short`); nothing otherwise.
    pub(super) fn say_how_short(&mut self) {
        let point = self.doc.points.iter().find(|point| point.kind == PointKind::Identity);
        if let Some(point) = point.filter(|_| self.doc.identity.short.is_some()) {
            let _ = writeln!(self.out, "{}", point.sentence);
        }
    }

    /// Searches TMDb for `text` through the engine and prints the first ten rows (sentence 3's form, `identity_row`).
    /// Ok(None) when there is no row to pick from: TMDb found nothing, or did not answer (sentence 8), which are said
    /// here. Err is the exit code of any other failure, which is reported on standard error.
    fn search(&mut self, text: &str) -> Result<Option<Vec<IdentityCandidate>>, i32> {
        let reply = ask(self.connector, "identity_search", json!({"job": self.job, "query": text}));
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

/// A listed film or show as the identity question's answer.
fn picked(found: &IdentityCandidate) -> Identified {
    let identity = TmdbIdentity { kind: found.kind, id: found.id };
    let word = format!("{} {}", kind_word(found.kind), found.id);
    Identified::Word(word, format!("{}, TMDb {}", titled(found), found.id), identity)
}

/// The word an identity answer starts with: `movie` or `tv`.
pub(super) fn kind_word(kind: TmdbKind) -> &'static str {
    match kind {
        TmdbKind::Movie => "movie",
        TmdbKind::Tv => "tv",
    }
}

/// `movie <id>` or `tv <id>` as typed: the word in any case and a whole TMDb ID above 0, with white space between. Any
/// other text, `movie night` too, is a name to search for.
pub(super) fn typed_identity(typed: &str) -> Option<TmdbIdentity> {
    let (word, id) = match typed.split_whitespace().collect::<Vec<&str>>().as_slice() {
        [word, id] if id.bytes().all(|byte| byte.is_ascii_digit()) => (word.to_ascii_lowercase(), *id),
        _ => return None,
    };
    let kind = match word.as_str() {
        "movie" => TmdbKind::Movie,
        "tv" => TmdbKind::Tv,
        _ => return None,
    };
    id.parse::<i64>().ok().filter(|id| *id > 0).map(|id| TmdbIdentity { kind, id })
}
