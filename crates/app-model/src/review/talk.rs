//! The conversations about the discs (the review page's design, parts 5, 7 and 8; RP-R1 to RP-R9): one for each disc
//! whose page was opened, of which one is shown. A conversation takes what the user pressed or typed, what the engine
//! answered and what it told of the job, and says what has to be done ([`Wants`]). Nothing is drawn, sent or read here.
//!
//! Every rule about an answer is `core`'s: a conversation drives a `Flow`, and asks it what is missing, what deletes
//! the copy, and for which movie the document has to be made. What the user does on the page is in [`press`], and what
//! stands before a way forward in [`gate`]. What is asked of the engine and what comes back is in [`engine`]. The page
//! is put together in [`page`].
//!
//! Which event leads to which request:
//!
//! - `review`, the document:
//!   - The page of a disc opens, for the first time, after the job changed, while the one that was asked for has not
//!     come, or where the one in hand names a file that is in the way. One for a pick is not asked for again here: it
//!     was called off when the page was left.
//!   - The job's line differs from the one that the document was made with, or a connection is new. That is counted: at
//!     most [`BY_ITSELF`] times until the user presses something. While the page is hidden or somebody types it waits
//!     for the next press.
//!   - A press, while the document is an old one.
//!   - Next, a later line of the list, or the button that sends, when an answer needs another document. A document
//!     that the engine did not make is asked for once, and once more where the app asked for one by itself since then
//!     (RP-E77). Where the press waited for one document, and the guess that it takes then needs another one, that is
//!     counted as above.
//!   - The button that sends, or "Replace it" at the question that came after it, where the answers replace a file: is
//!     it still the one that the page showed?
//!   - The answers or the deletion were refused with `out_of_date`.
//!   - The answers, the deletion or a search were refused with `answered_already`, while the job's line says that the
//!     disc still waits (RP-E25).
//! - `identity_search`: "Search", unless the same is searched for already.
//! - `discard_preview`: the question whether to delete the copy opens, or the document is asked for after a new
//!   connection while it is open.
//! - `discard`: "Delete" at that question.
//! - `review_action`: the button that sends, or "Replace it" at the question that came after that button. Where the
//!   answers replace a file, the document that this press asked for, if it is the same one.
//! - Once more a `review` or an `identity_search` that was refused as `busy`, 3 seconds later and one time, and the
//!   `review` that "Try again" stands beside. Never one of the two that change something.
//!
//! A document belongs to the press that waits for it until the user does something else: then one for what is only
//! picked is called off, and any other counts as one that the app asked for by itself, so that a show's leads to the
//! status page, where "Answer" stands, and not to the text window (RP-E62). A movie or a show that is only picked in
//! the list is not asked for before Next or another way forward is pressed.
//!
//! Every other event leads to none. So a press sends at most one `review_action` or `discard`. No news of the engine
//! leads to one, and of its answers only the document that such a press waits for. What an answer leads to by itself
//! ends: with the second refusal as `busy`, with the document after `out_of_date` or `answered_already`, or with the
//! count.
//!
//! Each page has a number, and what the user does carries that of the page on which they did it ([`Did`]).
//!
//! The values here hold titles, paths and what somebody typed, so their `Debug` texts name none of it.

mod engine;
mod gate;
mod page;
mod place;
mod press;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lazymkv_core::ipc::JobSummary;
use lazymkv_core::job::State;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{shown_text, IdentityCandidate, ReviewWith};
use lazymkv_core::review_flow::{Flow, QuestionId};
use serde_json::Value;

use super::{at_the_start, Notice, Press, ReviewPage, Step};
use crate::incoming::Refused;
use crate::link::Link;
use crate::picture::{asks, sure_title};
use crate::pipe::Ids;
use crate::status::{self, within_a_sentence, PressedDisc};
use crate::times::Clock;
use crate::words::{self, filled, review as text};

/// So many times a conversation asks for its document without a press: often enough for a job that changes, and not
/// without end for an engine that tells of a change each time it is asked, or that goes away each time.
const BY_ITSELF: u8 = 3;

/// What the user did. `page` is the number of the page on which they did it ([`ReviewPage::number`]), which can be an
/// older one than the page that is shown when it comes (RP-E2).
///
/// What leads on, sends or deletes counts only on the page that is shown: Next, a later line of the list, the button
/// that sends, "Try again", "Delete this copy", and both buttons of a second question. Else a second press would say
/// yes to a question that came in between, which can look the same. So does an answer, since the word of a folder is
/// its place in the document's list (RP-E2). The rest counts at the same place of the same disc. So a text stays that
/// was typed while a new document came, and none goes to another question or another disc. Leaving the page costs
/// nothing, and counts wherever on that disc it was pressed. What the page says of the disc stays until a press on that
/// very page.
///
/// That the second click of a double click does not count is the window's part. The page can be drawn anew between the
/// two, and then that click is on the new page, and has its number.
#[derive(Clone, PartialEq)]
pub enum Did {
    Pressed { page: u64, press: Press },
    /// The whole text that now stands in a field: that of a video's version, or the search.
    Typed { page: u64, field: String, text: String },
    /// What became of a [`Wants::OpenVideo`] or a [`Wants::ShowInFolder`], with its number, its job and its field.
    Opened { id: u64, job: String, field: String, went: bool },
    /// The clipboard has the text of a [`Wants::CopyText`], with the page and the field of that.
    Copied { page: u64, field: String },
}

/// What has to be done.
#[derive(Clone, PartialEq)]
pub enum Wants {
    /// A request to the engine. Its answer goes to [`Reviews::answered`].
    Send { id: u64, kind: &'static str, payload: Value },
    /// The text window for this job, which asks about a show.
    OpenSheet(String),
    /// Plays the video at `path`. The rest is for [`Did::Opened`]. No other start and no request has the number `id`.
    OpenVideo { id: u64, job: String, field: String, path: String },
    /// The same for showing it in its folder.
    ShowInFolder { id: u64, job: String, field: String, path: String },
    /// Copies `text`. The rest is for [`Did::Copied`], which comes only once the clipboard has it.
    CopyText { page: u64, field: String, text: String },
    /// Opens this address in the browser.
    LookUp(String),
    /// Opens the folder step of the set-up.
    ToFolders,
    /// Back to the status page, and what it says at its top.
    Leave(Option<Ended>),
}

/// What happened to the disc of `job` whose page was open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub job: String,
    pub text: String,
}

/// The same at the top of the status page (RP-R17), with the disc that is offered next at that moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    pub text: String,
    pub next: Option<NextDisc>,
}

/// Another disc that waits for an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextDisc {
    pub job: String,
    /// What the disc is called within a sentence.
    pub title: String,
    /// Its button was pressed, and nothing has opened yet (RP-E58).
    pub waits: bool,
}

impl NextDisc {
    /// The label of the button that opens its page.
    pub fn label(&self) -> String {
        if self.waits {
            return words::BUTTON_ONE_MOMENT.to_string();
        }
        filled(text::BUTTON_NEXT_DISC, &[("title", &self.title)])
    }

    /// What that button does. It is an "Answer" of the status page.
    pub fn press(&self) -> status::Press {
        status::Press::Answer(self.job.clone())
    }
}

/// All conversations of the app's life.
#[derive(Default)]
pub struct Reviews {
    /// By job.
    talks: BTreeMap<String, Talk>,
    /// The one whose page is shown.
    shown: Option<String>,
    /// The discs whose answers were taken from this app.
    answered: BTreeSet<String>,
    /// There is no connection to the engine.
    away: bool,
    /// Requests whose answers nobody waits for any more.
    old: BTreeSet<u64>,
    /// The number of the last page of all discs.
    pages: u64,
}

/// The conversation about one disc.
struct Talk {
    job: String,
    /// The pages that it had, by their numbers, with where each of them was. The last one is what is shown now.
    pages: BTreeMap<u64, Step>,
    /// What is shown now is another thing than the last of them.
    is_another: bool,
    disc: PressedDisc,
    /// The job as the engine told of it last.
    line: Line,
    /// The same when the document in hand was asked for. None after a new connection.
    seen: Option<Line>,
    /// The document with the answers so far. None before it is there.
    flow: Option<Flow>,
    at: Step,
    /// The questions that were open once.
    reached: Vec<QuestionId>,
    /// Those that say something new since then, and were not opened again. Next leads to them, answered or not.
    fresh: Vec<QuestionId>,
    found: Option<Vec<IdentityCandidate>>,
    picked: Option<IdentityCandidate>,
    /// Texts that are not taken yet, by field (`View.typed`).
    typed: BTreeMap<String, String>,
    /// The text of the search with which something was done: it was searched for, or an answer was picked after it.
    settled: Option<String>,
    problems: Vec<(String, String)>,
    played: BTreeSet<String>,
    not_opened: BTreeSet<String>,
    copied: Option<Copied>,
    unfolded: bool,
    /// What a new document brought. It is said until the next press on a page that says it, whatever comes after it.
    news: Option<News>,
    /// What went wrong. It stands after the news.
    notice: Option<Notice>,
    /// The disc was answered in this app before. It is said until the first press.
    one_more: Option<String>,
    /// The fields whose answer replaces a file and has the user's yes. It is the yes to that answer: it goes with it.
    agreed: BTreeSet<String>,
    /// The fields that the user answered, in the order of the last answers.
    changed: Vec<String>,
    /// The second question, while it is open.
    sure: Option<Second>,
    /// What the engine was asked to make a document for, and made none.
    given_up: Option<ReviewWith>,
    document: Option<Document>,
    search: Option<Waits>,
    /// What "Try again" asks for.
    failed: Option<Failed>,
    /// The answers or the deletion that are on their way.
    sent: Option<Sent>,
    /// The connection was lost while the answers were on their way.
    unsure: bool,
    /// So many documents were asked for since the last press.
    by_itself: u8,
}

/// What the documents that came since the last press brought.
#[derive(Default)]
struct News {
    /// The questions that say something new.
    new: Vec<QuestionId>,
    /// An answer of the user did not fit any more.
    lost: bool,
}

/// What of a job says that its document is another one (RP-R4).
#[derive(Clone, PartialEq)]
struct Line {
    state: State,
    reasons: Vec<ReviewReason>,
    title: Option<String>,
    answered: bool,
}

/// What the second question is about, and where it leads.
struct Second {
    what: What,
    goal: Goal,
}

enum What {
    Delete {
        /// The answers do it, and "Keep it" takes one back. Else it was the button.
        by_answers: bool,
        /// The request for what would be deleted.
        preview: Option<u64>,
        /// The engine's answer to that, and when it came. Null where it said nothing that can be read.
        found: Option<(Value, u64)>,
    },
    /// The field of the file.
    Replace(String),
}

/// The path that was to be copied last, and the field where that was pressed.
struct Copied {
    field: String,
    path: String,
    /// The app has read it back from the clipboard. Only then the page says so (RP-E57).
    is_there: bool,
}

/// Where a press wants to go.
#[derive(Clone, PartialEq)]
enum Goal {
    Stay,
    Next,
    To(Step),
    Send,
}

/// A request, or the time at which it is made once more.
#[derive(Clone, PartialEq)]
enum Turn {
    Out(u64),
    Due(u64),
}

/// A search that is on its way.
#[derive(Clone)]
struct Waits {
    query: String,
    turn: Turn,
    is_second: bool,
}

/// A document that is on its way.
#[derive(Clone)]
struct Document {
    with: ReviewWith,
    why: Why,
    goal: Goal,
    /// A press waits for it that leads on: "Answer", a click on a message, "Try again", or a way forward on the page
    /// ([`Talk::awaits`]). It does so until the user does something else ([`Talk::stays`]).
    is_awaited: bool,
    /// The job when it was asked for.
    line: Line,
    turn: Turn,
    is_second: bool,
}

/// Why a document is asked for.
#[derive(Clone, Copy, PartialEq)]
enum Why {
    /// The job changed, or the connection is new.
    Changed,
    /// An answer needs it.
    Wish,
    /// The answers were made with an old one.
    OutOfDate,
    /// The answers replace a file, and go out if it is still the one that the last page was made with (RP-E47).
    LastLook,
}

/// What brings the conversation to the gate.
#[derive(Clone, Copy, PartialEq)]
enum Comes {
    /// Somebody pressed a button at this moment.
    Pressed,
    /// The document has come that such a press waited for.
    Waited,
    /// One has come that no press waited for, after answers that the engine did not take.
    ByItself,
    /// The same, and it was the last look before the answers go out: the files are those that the last page showed.
    Looked,
}

/// A document that did not come.
struct Failed {
    why: Why,
    goal: Goal,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Answers,
    Deletion,
}

struct Sent {
    kind: Kind,
    id: u64,
}

/// How a conversation ends (RP-R1, RP-R5).
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// Its answers were taken.
    Taken,
    Deleted,
    NotNeeded,
    /// It is a show, and a press waits for it (RP-R9).
    Sheet,
    /// It is a show, and nobody waits for it (RP-E62).
    ToStatus,
}

/// Where a conversation puts its requests and what else it wants, and what it has to know for that.
struct Out<'a> {
    ids: &'a mut Ids,
    old: &'a mut BTreeSet<u64>,
    away: bool,
    /// Its page is shown.
    shown: bool,
    wants: Vec<Wants>,
}

impl Out<'_> {
    /// A request, and its number.
    fn send(&mut self, kind: &'static str, payload: Value) -> u64 {
        let id = self.ids.next();
        self.wants.push(Wants::Send { id, kind, payload });
        id
    }
}

impl Reviews {
    /// "Answer" for the disc of `job`, which the status page calls `disc`. A conversation that was hidden goes on where
    /// it was. The status opens for a job that asks nothing.
    pub fn open(&mut self, job: &JobSummary, disc: PressedDisc, ids: &mut Ids) -> Vec<Wants> {
        self.hide();
        // The engine tells of the job before it answers, and then the answers of this very page are on their way.
        let sends = self.talks.get(&job.id).is_some_and(|talk| talk.sent.is_some());
        if !asks(job) && !sends {
            self.forget(&job.id);
            return vec![Wants::Leave(None)];
        }
        self.shown = Some(job.id.clone());
        let again = self.answered.remove(&job.id);
        let talk = self.talks.entry(job.id.clone()).or_insert_with(|| Talk::new(job));
        talk.disc = disc;
        talk.line = Line::of(job);
        talk.one_more = again.then(|| filled(text::ONE_MORE, &[("title", &talk.disc.title)]));
        self.run(&job.id, ids, |talk, out| {
            talk.opens(out);
            None
        })
    }

    /// What the user did.
    pub fn on(&mut self, did: Did, ids: &mut Ids) -> Vec<Wants> {
        let (page, press) = match did {
            Did::Opened { job, field, went, .. } => {
                if let Some(talk) = self.talks.get_mut(&job) {
                    talk.opened(&field, went);
                }
                return Vec::new();
            }
            Did::Copied { page, field } => {
                let talk = self.shown.as_ref().and_then(|job| self.talks.get_mut(job));
                if let Some(talk) = talk.filter(|talk| talk.was_here(page)) {
                    talk.has_copied(&field);
                }
                return Vec::new();
            }
            Did::Typed { page, field, text } => {
                let talk = self.shown.as_ref().and_then(|job| self.talks.get_mut(job));
                if let Some(talk) = talk.filter(|talk| talk.was_here(page)) {
                    talk.types(&field, text, &mut self.old);
                }
                return Vec::new();
            }
            Did::Pressed { page, press } => (page, press),
        };
        let Some(job) = self.shown.clone() else { return Vec::new() };
        let Some(talk) = self.talks.get_mut(&job).filter(|talk| talk.takes(page, &press)) else { return Vec::new() };
        let is_shown = page == talk.number();
        if matches!(press, Press::Later | Press::ToStatus) {
            if is_shown {
                talk.has_told();
            }
            self.hide();
            return vec![Wants::Leave(None)];
        }
        self.run(&job, ids, |talk, out| talk.pressed(press, is_shown, out))
    }

    /// The engine's answer to the request `id`, which came at `now_unix`. None for a request that is none of these.
    pub fn answered(
        &mut self,
        id: u64,
        result: &Result<Value, Refused>,
        now_unix: u64,
        ids: &mut Ids,
    ) -> Option<Vec<Wants>> {
        if self.old.remove(&id) {
            return Some(Vec::new());
        }
        let job = self.talks.iter().find(|(_, talk)| talk.requests().contains(&id))?.0.clone();
        Some(self.run(&job, ids, |talk, out| talk.hears(id, result, now_unix, out)))
    }

    /// The engine tells of `job`.
    pub fn told(&mut self, job: &JobSummary, ids: &mut Ids) -> Vec<Wants> {
        self.run(&job.id, ids, |talk, out| talk.told(job, out))
    }

    /// The app is connected to an engine that has `jobs`: for the first time, or again.
    pub fn connected(&mut self, jobs: &[&JobSummary], ids: &mut Ids) -> Vec<Wants> {
        self.away = false;
        let mut wants = Vec::new();
        for id in self.talks.keys().cloned().collect::<Vec<_>>() {
            let job = jobs.iter().copied().find(|job| job.id == id);
            wants.extend(self.run(&id, ids, |talk, out| talk.connected(job, out)));
        }
        wants
    }

    /// Time went by. It comes about once a second.
    pub fn tick(&mut self, now_unix: u64, ids: &mut Ids) -> Vec<Wants> {
        let mut wants = Vec::new();
        for id in self.talks.keys().cloned().collect::<Vec<_>>() {
            wants.extend(self.run(&id, ids, |talk, out| {
                talk.tick(now_unix, out);
                None
            }));
        }
        wants
    }

    /// The connection to the engine ended. No answer of it comes any more.
    pub fn lost(&mut self) {
        self.away = true;
        self.old.clear();
        self.talks.values_mut().for_each(Talk::lost);
    }

    /// Another page of the window is shown, or none.
    pub fn hide(&mut self) {
        if let Some(talk) = self.shown.take().and_then(|job| self.talks.get_mut(&job)) {
            talk.hides(&mut self.old);
        }
    }

    /// Shows the page of `job` as it was left, while there is no engine to ask about it. A new connection then goes on
    /// with it as with any page that is shown. False when nothing of it is known here.
    pub fn opens_again(&mut self, job: &str) -> bool {
        self.hide();
        let is_there = self.talks.get(job).is_some_and(|talk| talk.flow.is_some());
        self.shown = is_there.then(|| job.to_string());
        is_there
    }

    /// "Answer", or a click on a message, for the disc of `job`. True if its page is shown already: whoever is there
    /// stays where they are, and waits for the document that is on its way (RP-E62).
    pub fn stays_open(&mut self, job: &str) -> bool {
        let talk = self.talks.get_mut(job).filter(|_| self.shown.as_deref() == Some(job));
        talk.map(Talk::awaits).is_some()
    }

    /// Whether the page of a conversation is shown.
    pub fn is_shown(&self) -> bool {
        self.shown.as_ref().is_some_and(|job| self.talks.contains_key(job))
    }

    /// Whether that is the page about the disc of `job`.
    pub fn is_about(&self, job: &str) -> bool {
        self.is_shown() && self.shown.as_deref() == Some(job)
    }

    /// Whether that page has no document yet and waits for it. Until then nobody knows whether the disc is a show's.
    pub fn waits(&self) -> bool {
        let talk = self.shown.as_ref().and_then(|job| self.talks.get(job));
        talk.is_some_and(|talk| talk.flow.is_none() && talk.document.is_some())
    }

    /// The page of the conversation that is shown.
    pub fn page(&self, link: &Link, clock: &dyn Clock) -> Option<ReviewPage> {
        Some(self.talks.get(self.shown.as_ref()?)?.page(link, clock))
    }

    /// Lets the conversation about `job` do `act`, and ends it when that says so. What it shows then has a number of
    /// its own if it is another thing than before.
    fn run(
        &mut self,
        job: &str,
        ids: &mut Ids,
        act: impl FnOnce(&mut Talk, &mut Out) -> Option<End>,
    ) -> Vec<Wants> {
        let Some(talk) = self.talks.get_mut(job) else { return Vec::new() };
        let shown = self.shown.as_deref() == Some(job);
        let mut out = Out { ids, old: &mut self.old, away: self.away, shown, wants: Vec::new() };
        let end = act(talk, &mut out);
        let mut wants = out.wants;
        if let Some(end) = end {
            wants.extend(self.ends(job, end));
        } else if talk.is_another {
            self.pages += 1;
            talk.pages.insert(self.pages, talk.at.clone());
            talk.is_another = false;
        }
        wants
    }

    /// Ends the conversation about `job`. One that is hidden ends without a word, since another page is shown.
    fn ends(&mut self, job: &str, end: End) -> Vec<Wants> {
        let called = self.talks.get(job).map(Talk::called).unwrap_or_default();
        self.forget(job);
        if end == End::Taken {
            self.answered.insert(job.to_string());
        }
        if self.shown.as_deref() != Some(job) {
            return Vec::new();
        }
        self.shown = None;
        let (sentence, title) = match end {
            End::Sheet => return vec![Wants::OpenSheet(job.to_string()), Wants::Leave(None)],
            End::ToStatus => return vec![Wants::Leave(None)],
            End::Taken => (text::THANKS, called),
            End::Deleted => (text::COPY_WAS_DELETED, called),
            End::NotNeeded => (text::NEEDS_NO_ANSWER, at_the_start(&called)),
        };
        vec![Wants::Leave(Some(Ended { job: job.to_string(), text: filled(sentence, &[("title", &title)]) }))]
    }

    fn forget(&mut self, job: &str) {
        if let Some(talk) = self.talks.remove(job) {
            self.old.extend(talk.requests());
        }
    }

    /// Of the discs that wait for an answer, besides `done`, the one that has waited longest. None whose answers are on
    /// their way from here: the engine may not have said yet that it has them. `jobs` are those that the engine lists.
    pub fn next_disc(&self, done: &str, jobs: &[&JobSummary]) -> Option<NextDisc> {
        let is_answered = |job: &str| self.talks.get(job).is_some_and(|talk| talk.sent.is_some());
        let waiting = jobs.iter().filter(|job| job.id != done && asks(job) && !is_answered(&job.id));
        let job = waiting.min_by_key(|job| (job.created_unix, &job.id))?;
        let title = match (sure_title(job), &job.plain) {
            (Some(title), _) => shown_text(title),
            (None, Some(plain)) => within_a_sentence(shown_text(&plain.about)),
            (None, None) => words::ASK_YOUR_DISC.to_string(),
        };
        Some(NextDisc { job: job.id.clone(), title, waits: false })
    }
}

impl Talk {
    fn new(job: &JobSummary) -> Talk {
        Talk {
            job: job.id.clone(),
            pages: BTreeMap::new(),
            is_another: true,
            disc: PressedDisc::default(),
            line: Line::of(job),
            seen: None,
            flow: None,
            at: Step::LookItOver,
            reached: Vec::new(),
            fresh: Vec::new(),
            found: None,
            picked: None,
            typed: BTreeMap::new(),
            settled: None,
            problems: Vec::new(),
            played: BTreeSet::new(),
            not_opened: BTreeSet::new(),
            copied: None,
            unfolded: false,
            news: None,
            notice: None,
            one_more: None,
            agreed: BTreeSet::new(),
            changed: Vec::new(),
            sure: None,
            given_up: None,
            document: None,
            search: None,
            failed: None,
            sent: None,
            unsure: false,
            by_itself: 0,
        }
    }
}

impl Line {
    fn of(job: &JobSummary) -> Line {
        Line {
            state: job.state.clone(),
            reasons: job.review_reasons.clone(),
            title: job.title.clone(),
            answered: job.answered,
        }
    }

    /// How the job's hold ended, if it did.
    fn end(&self) -> Option<End> {
        match &self.state {
            State::Discarded => Some(End::Deleted),
            State::NeedsReview { .. } if !self.answered => None,
            _ => Some(End::NotNeeded),
        }
    }
}

// ---- What a log may have of them ----

impl fmt::Debug for Did {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Did::Pressed { page, press } => {
                // The name of the press, without what it is about.
                let press = format!("{press:?}");
                let name = press.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default();
                write!(f, "Pressed({name} on page {page})")
            }
            Did::Typed { page, .. } => write!(f, "Typed(on page {page})"),
            Did::Opened { went, .. } => f.debug_struct("Opened").field("went", went).finish_non_exhaustive(),
            Did::Copied { page, .. } => write!(f, "Copied(on page {page})"),
        }
    }
}

impl fmt::Debug for Wants {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Wants::Send { id, kind, .. } => {
                return f.debug_struct("Send").field("id", id).field("kind", kind).finish_non_exhaustive();
            }
            Wants::OpenSheet(_) => "OpenSheet",
            Wants::OpenVideo { .. } => "OpenVideo",
            Wants::ShowInFolder { .. } => "ShowInFolder",
            Wants::CopyText { .. } => "CopyText",
            Wants::LookUp(_) => "LookUp",
            Wants::ToFolders => "ToFolders",
            Wants::Leave(_) => "Leave",
        };
        f.write_str(name)
    }
}

impl fmt::Debug for Reviews {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut reviews = f.debug_struct("Reviews");
        reviews.field("talks", &self.talks.len()).field("is_shown", &self.shown.is_some()).field("away", &self.away);
        reviews.finish_non_exhaustive()
    }
}
