//! What stands before every way forward (RP-R2): before Next, a later line of the list, "Look it over", and the button
//! that sends. The gate stops at the first of these that applies:
//!
//! 1. a name of a version that is not taken, or an address in the search;
//! 2. on Next, a field without an answer: what is shown as chosen is taken, but nothing that may be bad is;
//! 3. what `core` misses of the open question;
//! 4. the second question, for a copy that the answers delete or a file that they replace, without the user's yes;
//! 5. another document, for the movie or show that the answers name;
//! 6. a show, which the text window asks about for now (RP-R9).
//!
//! A way back goes past none of it: the answers stay, and the gate stands before the next way forward.

use lazymkv_core::lookup::tmdb::TmdbKind;
use lazymkv_core::refusal::{Refusal, RefusalCode};
use lazymkv_core::review_doc::{HeldAs, ReviewWith, FOLDER_ID, IDENTITY_ID};
use lazymkv_core::review_flow::{Does, Field, Flow, Missing, Question, QuestionId, COPIED_ID};
use lazymkv_core::review_words;

use super::{End, Goal, Kind, Out, Second, Talk, What, Why};
use crate::review::versions::version_word;
use crate::review::{choice_of, given, question_of, title_with, with_known_answers, Notice, Step};
use crate::words::review as text;

/// A sentence, with the question and the field that it stands at.
struct Problem {
    at: QuestionId,
    field: String,
    sentence: String,
}

impl Talk {
    /// Goes to `goal`, as far as the gate lets it. `may_ask`: a document can be asked for, which one that has just come
    /// does not lead to again, and the answers can be sent, which only a press does.
    pub(super) fn passes(&mut self, goal: Goal, may_ask: bool, out: &mut Out) -> Option<End> {
        if self.flow.is_none() || goal == Goal::Stay {
            return None;
        }
        self.problems.clear();
        let to_the_end = goal == Goal::Send || goal == Goal::To(Step::LookItOver);
        if !self.takes_address() || !self.takes_names(to_the_end) {
            return None;
        }
        if may_ask && !out.away && self.is_old() {
            let why = if self.wish().is_some() { Why::Wish } else { Why::Changed };
            self.asks(why, goal, out);
            return None;
        }
        if !self.takes_question(goal == Goal::Next, to_the_end) || self.has_to_be_sure(&goal, out) {
            return None;
        }
        if self.wish().is_some() {
            if may_ask && !out.away {
                self.asks(Why::Wish, goal, out);
            }
            return None;
        }
        if !out.away && self.flow.as_ref().is_some_and(|flow| flow.doc().tv || has_picked_a_show(flow)) {
            return Some(End::Sheet);
        }
        match goal {
            Goal::Stay => {}
            Goal::Next => self.goes_on(),
            Goal::Send if may_ask => self.sends_answers(out),
            Goal::Send => self.arrives(Step::LookItOver),
            Goal::To(step) => self.arrives(step),
        }
        None
    }

    /// The document that the answers want. None for one that the engine did not make when it was asked to.
    pub(super) fn wish(&self) -> Option<ReviewWith> {
        self.flow.as_ref()?.wants().filter(|wish| self.given_up.as_ref() != Some(wish))
    }

    /// 1. Takes the names of versions that were typed at the open question, or at all of them (`everywhere`).
    /// "Another version" without a name is none, and the answer before it does not take its place.
    fn takes_names(&mut self, everywhere: bool) -> bool {
        let mut problems = Vec::new();
        let mut questions = self.questions();
        questions.retain(|question| everywhere || self.is_here(question));
        for question in questions {
            for field in &question.fields {
                let name = self.typed.get(&field.id);
                let Some(word) = name.and_then(|name| version_word(&question, &field.id, name)) else { continue };
                if let Err(sentence) = self.answers(&field.id, &word) {
                    problems.push(Problem { at: question.id.clone(), field: field.id.clone(), sentence });
                }
            }
        }
        self.has_none(problems)
    }

    /// 2. and 3. What the open question lacks. On Next what is shown as chosen is taken first. What lacks at another
    /// question holds nobody here, but on the way to the end no answer goes along that this page can't show.
    fn takes_question(&mut self, takes: bool, to_the_end: bool) -> bool {
        let mut problems = Vec::new();
        let mut refused = Vec::new();
        for question in self.questions() {
            let is_here = self.is_here(&question);
            if !is_here && !to_the_end {
                continue;
            }
            let known = with_known_answers(&question);
            for (field, known) in question.fields.iter().zip(&known.fields) {
                if given(field).is_some() {
                    continue;
                }
                let is_hidden = |word: &String| field.id != IDENTITY_ID && choice_of(known, word).is_none();
                let hides = field.proposed.as_ref().is_some_and(is_hidden);
                let sentence = if known.choices.is_empty() && !field.choices.is_empty() {
                    Some(text::UNKNOWN_QUESTION.to_string())
                } else if known.choices.is_empty() && field.id != IDENTITY_ID {
                    None
                } else if hides || (is_here && field.must_choose) {
                    Some(self.misses(&Missing::Choice(field.id.clone())))
                } else if is_here && takes {
                    self.accepts(&field.id)
                } else {
                    None
                };
                let at = question.id.clone();
                refused.extend(sentence.map(|sentence| Problem { at, field: field.id.clone(), sentence }));
            }
        }
        // What `core` says of the question comes first, since it knows more than that an answer lacks.
        if let Some(question) = self.question().filter(can_be_answered) {
            let missing = self.flow.as_ref().map(Flow::missing).unwrap_or_default();
            let questions = self.questions();
            let is_of_it = |each: &&Missing| question_of(&questions, each).is_some_and(|of| of.id == question.id);
            for each in missing.iter().filter(is_of_it) {
                let sentence = self.misses(each);
                let fields = self.groups_of(each, &question);
                // A version without a name has the movie's as long as nobody gives it one.
                let has_no_answer = |field: &String| refused.iter().any(|problem| problem.field == *field);
                if matches!(each, Missing::SameName(_)) && fields.iter().any(has_no_answer) {
                    continue;
                }
                problems.extend(fields.into_iter().map(|field| {
                    Problem { at: question.id.clone(), field, sentence: sentence.clone() }
                }));
            }
        }
        for problem in refused {
            if !problems.iter().any(|other| other.field == problem.field) {
                problems.push(problem);
            }
        }
        self.settles_down();
        self.has_none(problems)
    }

    /// Takes what is proposed at `field`, and gives the sentence for a field where nothing is.
    fn accepts(&mut self, field: &str) -> Option<String> {
        let flow = self.flow.as_mut()?;
        let refusal = flow.accept(field).err()?;
        Some(says(flow, &refusal))
    }

    fn misses(&self, missing: &Missing) -> String {
        self.flow.as_ref().map(|flow| review_words::missing(flow, missing)).unwrap_or_default()
    }

    /// Where in `question` the sentence about `missing` stands.
    fn groups_of(&self, missing: &Missing, question: &Question) -> Vec<String> {
        let fields = || question.fields.iter();
        let first_of = |field: Option<&Field>| field.or(question.fields.first()).map(|field| field.id.clone());
        let one = match missing {
            Missing::Identity => Some(IDENTITY_ID.to_string()),
            Missing::Folder => Some(FOLDER_ID.to_string()),
            Missing::Choice(field) => Some(field.clone()),
            Missing::SameName(titles) => {
                let doc = self.flow.as_ref().map(Flow::doc);
                let of = |field: &Field| doc.and_then(|doc| title_with(doc, &field.id)).map(|title| &title.key);
                let is_one = |field: &&Field| of(field).is_some_and(|key| titles.contains(key));
                let theirs: Vec<&Field> = fields().filter(is_one).collect();
                let is = |field: &&&Field, does: Does| {
                    choice_of(field, given(field).unwrap_or_default()).is_some_and(|choice| choice.does == does)
                };
                // With one movie among them the sentence is about the version that has the movie's file name.
                let is_of_versions = theirs.iter().filter(|field| is(field, Does::TheMovie)).count() == 1;
                let rows = theirs.iter().filter(|field| !is_of_versions || !is(field, Does::TheMovie));
                return rows.map(|field| field.id.clone()).collect();
            }
            // The track that was answered last, else the first one that is asked about.
            Missing::OwnSound(_) => {
                let changed = self.changed.iter().rev().find(|field| fields().any(|each| each.id == **field));
                changed.cloned().or_else(|| first_of(fields().find(|field| field.in_doubt)))
            }
            Missing::Video => first_of(fields().find(|field| field.given.is_none() && !field.choices.is_empty())),
            Missing::FileInTheWay(_) | Missing::Season | Missing::Episodes(_) | Missing::NoLibraryFolder(_) => {
                first_of(None)
            }
        };
        one.into_iter().collect()
    }

    /// Whether there is no problem. Else those of one question stand at it: of the open one if it has any, and else of
    /// the first one, which opens.
    fn has_none(&mut self, problems: Vec<Problem>) -> bool {
        let is_here = |problem: &&Problem| self.at == Step::Question(problem.at.clone());
        let Some(first) = problems.iter().find(is_here).or(problems.first()) else { return true };
        let at = first.at.clone();
        self.goes_to(Step::Question(at.clone()));
        for Problem { field, sentence, .. } in problems.into_iter().filter(|problem| problem.at == at) {
            // That one stands above the question (`Talk::page`), which has no answers to stand at.
            if sentence != text::UNKNOWN_QUESTION {
                self.stands_at(&field, sentence);
            }
        }
        false
    }

    /// 4. Asks a second time before the answers delete the copy or replace a file. A yes counts for the one answer that
    /// it was given to (`Talk.agreed`), and one to a deletion sends it at once, so that none is kept.
    fn has_to_be_sure(&mut self, goal: &Goal, out: &mut Out) -> bool {
        let Some(flow) = &self.flow else { return false };
        let what = if flow.deletes() {
            What::Delete { by_answers: true, preview: None, found: None }
        } else {
            let questions = flow.questions();
            let mut fields = questions.iter().flat_map(|question| &question.fields);
            let Some(field) = fields.find(|field| needs_a_yes(field) && !self.agreed.contains(&field.id)) else {
                return false;
            };
            What::Replace(field.id.clone())
        };
        self.asks_second(what, goal.clone(), out);
        true
    }

    /// Sends the answers, from the last page (RP-R8).
    fn sends_answers(&mut self, out: &mut Out) {
        if let Some(step) = self.first_unseen(&Step::LookItOver) {
            self.goes_to(step);
            return;
        }
        let Some(flow) = self.flow.as_ref().filter(|flow| flow.missing().is_empty()) else { return };
        let mut last = flow.clone();
        if last.doc().held == HeldAs::AfterCopy {
            // Without a movie to accept nothing is said about it, which the engine decides on.
            let _ = last.accept(IDENTITY_ID);
        }
        match last.approval() {
            Ok(payload) => self.sends(Kind::Answers, payload, out),
            Err(refusal) => {
                let sentence = says(flow, &refusal);
                match refusal.about.as_deref().and_then(|about| self.place_of(about)) {
                    Some((step, field)) => {
                        self.goes_to(step);
                        self.stands_at(&field, sentence);
                    }
                    None => self.notice = Some(Notice { text: sentence, again: false }),
                }
            }
        }
    }

    // ---- The second question ----

    pub(super) fn asks_second(&mut self, what: What, goal: Goal, out: &mut Out) {
        self.sure = Some(Second { what, goal });
        self.previews(out);
    }

    /// The second question is gone, without an answer.
    pub(super) fn closes_second(&mut self, out: &mut Out) {
        if let Some(Second { what: What::Delete { preview, .. }, .. }) = self.sure.take() {
            out.old.extend(preview);
        }
    }

    pub(super) fn says_yes(&mut self, out: &mut Out) -> Option<End> {
        if self.waits() || out.away {
            return None;
        }
        let sure = self.sure.as_ref()?;
        match &sure.what {
            What::Delete { .. } => {
                let payload = self.flow.as_ref()?.discard();
                self.sends(Kind::Deletion, payload, out);
                None
            }
            What::Replace(field) => {
                self.agreed.insert(field.clone());
                let goal = self.sure.take()?.goal;
                self.passes(goal, true, out)
            }
        }
    }

    /// "Keep it" and "Go back": nothing is sent, and the answer that led there is taken back.
    pub(super) fn says_no(&mut self, out: &mut Out) {
        let field = match self.sure.as_ref().map(|sure| &sure.what) {
            Some(What::Replace(field)) => Some(field.clone()),
            Some(What::Delete { by_answers: true, .. }) => self.last_that_deletes(),
            Some(What::Delete { by_answers: false, .. }) | None => None,
        };
        self.closes_second(out);
        let Some(field) = field else { return };
        let at = self.questions().into_iter().find(|question| question.fields.iter().any(|each| each.id == field));
        self.takes_back(&field);
        // Two answers can delete the copy, each by itself.
        while let Some(field) = self.last_that_deletes() {
            self.takes_back(&field);
        }
        if let Some(question) = at {
            self.goes_to(Step::Question(question.id));
        }
        self.settles_down();
    }

    fn takes_back(&mut self, field: &str) {
        self.changed.retain(|each| each != field);
        if let Some(flow) = &mut self.flow {
            flow.take_back(field);
        }
    }

    /// The answer that was given last of those without which the copy stays. Where more than one deletes it, the last
    /// one that does so by itself. None while the copy stays.
    fn last_that_deletes(&self) -> Option<String> {
        let flow = self.flow.as_ref().filter(|flow| flow.deletes())?;
        let without = |field: &str| {
            let mut other = flow.clone();
            other.take_back(field);
            other
        };
        let questions = flow.questions();
        let deletes = |field: &str| {
            let field = questions.iter().flat_map(|question| &question.fields).find(|each| each.id == field);
            let does = field.and_then(|field| Some(choice_of(field, given(field)?)?.does));
            matches!(does, Some(Does::DeleteCopy | Does::DeleteAndRemember | Does::TheOldOne | Does::LeaveOut))
        };
        let mut changed = self.changed.iter().rev();
        let alone = changed.clone().find(|field| !without(field).deletes());
        alone.or_else(|| changed.find(|field| deletes(field))).or(self.changed.last()).cloned()
    }

    // ---- A show ----

    /// Whether the text window goes on with this disc once its document is there: for a show, unless the user picked it
    /// here and can still have the copy deleted because it was copied as a movie.
    pub(super) fn leads_to_the_sheet(&self) -> bool {
        let Some(flow) = &self.flow else { return false };
        if !has_picked_a_show(flow) {
            return flow.doc().tv;
        }
        let questions = flow.questions();
        let mut copied = questions.iter().flat_map(|question| &question.fields).filter(|field| field.id == COPIED_ID);
        !copied.any(|field| field.choices.iter().any(|choice| choice.does == Does::DeleteAndRemember))
    }
}

/// Whether the user answered that the disc is a show.
fn has_picked_a_show(flow: &Flow) -> bool {
    flow.given(IDENTITY_ID).is_some() && flow.identity().is_some_and(|identity| identity.kind == TmdbKind::Tv)
}

/// Whether the answer of `field` is one that is asked about a second time.
pub(super) fn needs_a_yes(field: &Field) -> bool {
    field.given.as_ref().and_then(|given| choice_of(field, &given.word)).is_some_and(|choice| choice.confirm)
}

/// Whether `question` has a field that takes an answer. Which movie it is does also where there is none to pick from.
pub(super) fn can_be_answered(question: &Question) -> bool {
    question.fields.iter().any(|field| field.id == IDENTITY_ID || !field.choices.is_empty())
}

/// Why the `Flow` refused something, for the user.
pub(super) fn says(flow: &Flow, refusal: &Refusal) -> String {
    let code = refusal.code.unwrap_or(RefusalCode::Other);
    let said = review_words::refusal(flow.doc(), code, refusal.about.as_deref());
    said.unwrap_or_else(|| refusal.message.clone())
}
