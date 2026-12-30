use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{self, IdentityCandidate, PointKind, IDENTITY_ID};
use lazymkv_core::review_flow::By;
use serde_json::json;

use crate::peer::{ask, Failure, UNREADABLE_REPLY};

use super::one_line::titled;
use super::{Session, Stop, NOT_A_CHOICE, NUMBER_NAME};

/// The most rows of a search that are printed, and that a number can pick (T34-R13).
const SEARCH_ROWS: usize = 10;

impl Session<'_> {
    /// Whether the sheet asks which film or show this is: it has an identity point that takes answers (a held job's
    /// open point, or any filed job's or `--all`'s). A TV plan's held after its copy has none that does.
    pub(super) fn asks_identity(&self) -> bool {
        self.flow.doc().points.iter().any(|point| {
            point.kind == PointKind::Identity && point.answerable && point.items.iter().any(|id| id == IDENTITY_ID)
        })
    }

    /// The identity question (phase 4's sentence 4), asked until the owner types Enter, a film or a show. A number is
    /// one of the list last shown: the sheet's, then the latest search's first ten rows; a number off the list is no
    /// choice. `movie <id>` and `tv <id>` are taken as typed, and the engine asks TMDb about them. Any other text is
    /// searched, and the question is asked again. Enter takes the sheet's default (Z4-7) while the sheet's list is the
    /// one shown; after a search, and on a list with no default, Enter leaves the identity as it is (`keep_identity`).
    ///
    /// Gives how the list of answers names the film or show that is taken; None where Enter leaves it.
    pub(super) fn ask_identity(&mut self) -> Result<Option<String>, Stop> {
        let mut listed: Vec<IdentityCandidate> = self.flow.doc().identity.candidates.clone();
        let mut default = self.flow.doc().identity.default.filter(|at| *at < listed.len());
        loop {
            let _ = writeln!(self.out, "{}", review_doc::identity_question(default));
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if typed.is_empty() {
                let Some(found) = default.and_then(|at| listed.get(at)) else {
                    self.keep_identity();
                    return Ok(None);
                };
                return Ok(Some(self.take(identity_of(found), By::Proposal, named(found))));
            }
            if let Some(identity) = typed_identity(&typed) {
                return Ok(Some(self.take(identity, By::User, format!("TMDb {}", identity.id))));
            }
            if typed.bytes().all(|byte| byte.is_ascii_digit()) {
                let at = typed.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
                if let Some(found) = at.and_then(|at| listed.get(at)) {
                    return Ok(Some(self.take(identity_of(found), By::User, named(found))));
                }
                let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                let _ = writeln!(self.out, "{NUMBER_NAME}");
                continue;
            }
            if let Some(rows) = self.search(&typed).map_err(Stop::Failed)? {
                listed = rows;
                default = None;
            }
        }
    }

    /// Answers `identity`, which `by` gave, and gives back `film`, its name for the list of answers.
    fn take(&mut self, identity: TmdbIdentity, by: By, film: String) -> String {
        // It is a film or a show with a TMDb ID, and one that Enter takes is the sheet's proposal, so none is refused.
        let _ = self.flow.answer(IDENTITY_ID, &identity_word(identity), by);
        film
    }

    /// Enter that leaves the job's own film or show. At a hold after the copy it is an answer all the same: the plan's
    /// identity there is usually unsettled and an approval after the copy approves no reason, so without it the job
    /// would be held again for it once its titles are extracted (T43-E47, RF-R16). The user named nothing by it
    /// (KP3-E1). It is not `Flow::accept`, since the list that a search took the place of can propose another one.
    fn keep_identity(&mut self) {
        if let Some(own) = self.flow.doc().identity.tmdb.filter(|_| self.after_copy()) {
            let _ = self.flow.answer(IDENTITY_ID, &identity_word(own), By::Proposal);
        }
    }

    /// On a job held for its film's length whose sheet does not ask which film it is, says how to be asked: a wrong
    /// film found for the disc is a likely cause, and with `--all` the sheet has an identity point (PU-1). Said before
    /// the first question, when only the sheet has been asked for, so leaving there changes nothing.
    pub(super) fn say_how_to_name_another_film(&mut self) {
        if self.asks_identity() || !self.flow.doc().reasons.contains(&ReviewReason::FilmTooShort) {
            return;
        }
        let _ = writeln!(
            self.out,
            "If this disc holds another movie, press Ctrl+C and run: lazymkvctl review {} --all",
            self.job
        );
    }

    /// Prints the identity point's sentence when it says how little the disc holds of the film the sheet is built for
    /// (PU-1, `DocIdentity::short`); nothing otherwise.
    pub(super) fn say_how_short(&mut self) {
        let doc = self.flow.doc();
        let point = doc.points.iter().find(|point| point.kind == PointKind::Identity);
        if let Some(point) = point.filter(|_| doc.identity.short.is_some()) {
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
            // Sentence 8 is the engine's refusal with a full stop.
            Err(Failure::Refused { message, code: Some(RefusalCode::TmdbSilent), .. }) => {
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

fn identity_of(found: &IdentityCandidate) -> TmdbIdentity {
    TmdbIdentity { kind: found.kind, id: found.id }
}

/// A listed film or show as the list of answers names it.
fn named(found: &IdentityCandidate) -> String {
    format!("{}, TMDb {}", titled(found), found.id)
}

/// The answer word for the ID `identity`: `movie <id>` or `tv <id>`.
pub(super) fn identity_word(identity: TmdbIdentity) -> String {
    format!("{} {}", kind_word(identity.kind), identity.id)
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
