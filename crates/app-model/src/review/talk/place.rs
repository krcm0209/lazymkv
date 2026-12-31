//! Where the page is, and what is on it.

use std::collections::BTreeSet;

use lazymkv_core::review_doc::{ItemKind, IDENTITY_ID};
use lazymkv_core::review_flow::{By, Flow, Question, QuestionId};

use super::gate::{can_be_answered, needs_a_yes};
use super::page::NoClock;
use super::{Goal, Talk, Turn, Why};
use crate::review::movie::SEARCH;
use crate::review::{is_answered, question, question_of, Asked, Group, Press, Step};

impl Talk {
    // ---- Which page a press was made on ----

    /// The number of the page that is shown.
    pub(super) fn number(&self) -> u64 {
        self.pages.last_key_value().map_or(0, |(number, _)| *number)
    }

    /// Whether the page `page` was one of this disc, at the place where it is now.
    pub(super) fn was_here(&self, page: u64) -> bool {
        self.pages.get(&page) == Some(&self.at)
    }

    /// Whether `press` counts if it was made on the page `page` (RP-E1, RP-E2).
    pub(super) fn takes(&self, page: u64, press: &Press) -> bool {
        match press {
            Press::Next | Press::Send | Press::Again | Press::Delete | Press::Sure(_) => page == self.number(),
            // The word of a folder is its place in the document's list (RP-E2).
            Press::Choose { .. } => page == self.number(),
            Press::Open(step) if self.is_later(step) => page == self.number(),
            Press::Later | Press::ToStatus => self.pages.contains_key(&page),
            _ => self.was_here(page),
        }
    }

    /// Whether `step` comes after the place where the page is.
    fn is_later(&self, step: &Step) -> bool {
        let questions = self.questions();
        let is_it = |question: &Question, step: &Step| *step == Step::Question(question.id.clone());
        let place = |step: &Step| questions.iter().position(|question| is_it(question, step));
        place(step).unwrap_or(questions.len()) > place(&self.at).unwrap_or(questions.len())
    }

    // ---- Where the page is ----

    /// Opens `step`.
    pub(super) fn goes_to(&mut self, step: Step) {
        if self.at != step {
            self.is_another = true;
            self.problems.clear();
            self.unfolded = false;
            self.copied = None;
        }
        if let Step::Question(id) = &step {
            self.fresh.retain(|each| each != id);
            if !self.reached.contains(id) {
                self.reached.push(id.clone());
            }
        }
        self.at = step;
    }

    /// Next: the first question after this one that has no answer or says something new, else the first one before it,
    /// else the end. One before it that offers no answer is opened once, since the last page can lead back to it, and
    /// not again.
    pub(super) fn goes_on(&mut self) {
        let questions = self.questions();
        let here = questions.iter().position(|question| self.is_here(question));
        let after = here.map_or(questions.len(), |here| here + 1);
        let (before, after) = questions.split_at(after);
        let next = after.iter().find(|question| self.is_open(question));
        let next = next.or_else(|| {
            let is_held_back = |question: &Question| self.reached.contains(&question.id) && !can_be_answered(question);
            let mut before = before.iter().filter(|question| !self.is_here(question) && !is_held_back(question));
            before.find(|question| self.is_open(question))
        });
        self.goes_to(next.map_or(Step::LookItOver, |question| Step::Question(question.id.clone())));
    }

    /// Opens `step`, or a question before it that nobody has seen, as a new document can bring one.
    pub(super) fn arrives(&mut self, step: Step) {
        let step = self.first_unseen(&step).unwrap_or(step);
        self.goes_to(step);
        self.settles_down();
    }

    /// The first question before `step` that says something new, or has no answer and was never open.
    pub(super) fn first_unseen(&self, step: &Step) -> Option<Step> {
        let is_unseen = |question: &Question| {
            let is_new = !self.reached.contains(&question.id) && self.is_open(question);
            is_new || self.fresh.contains(&question.id)
        };
        let questions = self.questions();
        let mut before = questions.iter().take_while(|question| *step != Step::Question(question.id.clone()));
        before.find(|question| is_unseen(question)).map(|question| Step::Question(question.id.clone()))
    }

    /// Whether Next leads to `question`.
    fn is_open(&self, question: &Question) -> bool {
        let Some(view) = self.view(&NoClock) else { return false };
        let questions = view.flow.questions();
        let missing = view.flow.missing();
        let lacking: Vec<&QuestionId> =
            missing.iter().filter_map(|missing| Some(&question_of(&questions, missing)?.id)).collect();
        self.fresh.contains(&question.id) || !is_answered(&view, question, &lacking)
    }

    /// Brings what the conversation keeps in line with the answers: a yes goes with its answer, and a question that is
    /// gone is left.
    pub(super) fn settles_down(&mut self) {
        let questions = self.questions();
        let fields = questions.iter().flat_map(|question| &question.fields);
        let replacing: Vec<&String> = fields.filter(|field| needs_a_yes(field)).map(|field| &field.id).collect();
        self.agreed.retain(|field| replacing.contains(&field));
        let is_there = |id: &QuestionId| questions.iter().any(|question| question.id == *id);
        self.fresh.retain(is_there);
        if let Some(flow) = &self.flow {
            self.changed.retain(|field| flow.given(field).is_some_and(|given| given.by == By::User));
        }
        let is_gone = matches!(&self.at, Step::Question(id) if !is_there(id));
        if is_gone && !questions.is_empty() {
            self.goes_on();
        } else if is_gone {
            self.goes_to(Step::LookItOver);
        }
    }

    /// The user does something else than to wait for a document (RP-E62). The page does not go any more where a press
    /// wanted to go, and nobody waits. One for a movie or show that is picked and not taken yet is called off: whatever
    /// comes of it is an `old` answer, and Next asks anew. Nor does "Try again" go on for one that did not come.
    pub(super) fn stays(&mut self, old: &mut BTreeSet<u64>) {
        self.failed.iter_mut().for_each(|failed| failed.goal = Goal::Stay);
        let Some(document) = &mut self.document else { return };
        (document.goal, document.is_awaited) = (Goal::Stay, false);
        if self.flow.as_ref().is_none_or(|flow| document.with == *flow.asked()) {
            return;
        }
        if let Turn::Out(id) = document.turn {
            old.insert(id);
        }
        if document.why == Why::OutOfDate {
            // The one in hand is an old one all the same, though the job's line does not say so.
            self.seen = None;
        }
        self.document = None;
    }

    // ---- What is on the page ----

    pub(super) fn questions(&self) -> Vec<Question> {
        self.flow.as_ref().map(Flow::questions).unwrap_or_default()
    }

    /// The open question.
    pub(super) fn question(&self) -> Option<Question> {
        self.questions().into_iter().find(|question| self.is_here(question))
    }

    pub(super) fn is_here(&self, question: &Question) -> bool {
        matches!(&self.at, Step::Question(id) if *id == question.id)
    }

    fn asked(&self) -> Option<Asked> {
        Some(question(&self.view(&NoClock)?, &self.question()?))
    }

    /// The groups of the open question, the folded ones too.
    pub(super) fn groups(&self) -> Vec<Group> {
        let Some(Asked { open, folded, .. }) = self.asked() else { return Vec::new() };
        open.into_iter().chain(folded.into_iter().flat_map(|folded| folded.groups)).collect()
    }

    pub(super) fn has_group(&self, field: &str) -> bool {
        self.groups().iter().any(|group| group.field == field)
    }

    /// Where a refusal about `about` stands: at an answer's ID, or for a title's key at the row that says what the
    /// video is. None for a place that no question shows.
    pub(super) fn place_of(&self, about: &str) -> Option<(Step, String)> {
        let questions = self.questions();
        let has = |question: &&Question, id: &str| question.fields.iter().any(|field| field.id == id);
        if let Some(question) = questions.iter().find(|question| has(question, about)) {
            return Some((Step::Question(question.id.clone()), about.to_string()));
        }
        let title = self.flow.as_ref()?.doc().titles.iter().find(|title| title.key == about)?;
        let row = title.items.iter().find(|item| item.kind == ItemKind::Title)?;
        let question = questions.iter().find(|question| has(question, &row.id))?;
        Some((Step::Question(question.id.clone()), row.id.clone()))
    }

    /// `sentence` stands at the group of `field` of the open question, in place of what stood there. If that group is
    /// folded away, it is folded open.
    pub(super) fn stands_at(&mut self, field: &str, sentence: String) {
        self.clears(field);
        self.problems.push((field.to_string(), sentence));
        let folded = self.asked().and_then(|asked| asked.folded);
        self.unfolded |= folded.is_some_and(|folded| folded.groups.iter().any(|group| group.field == field));
    }

    /// What stands at `field` is over. Without a movie to pick from, what is said of the movie and what is said of the
    /// search stand at the same place (`movie::asked`), so there is one of them at a time.
    pub(super) fn clears(&mut self, field: &str) {
        let both = [IDENTITY_ID, SEARCH];
        let is_one_place = both.contains(&field) && !self.has_group(IDENTITY_ID);
        self.problems.retain(|(at, _)| at != field && !(is_one_place && both.contains(&at.as_str())));
    }
}
