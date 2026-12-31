//! What stands before every way forward (RP-R2): before Next, a later line of the list, "Look it over", and the button
//! that sends. The gate stops at the first of these that applies:
//!
//! 1. a name of a version that is not taken, or an address in the search that is none of a movie, or that takes another
//!    answer of the open question away;
//! 2. a field of the open question without an answer: what is shown as chosen is taken, but nothing that may be bad is;
//! 3. what `core` misses of the open question;
//! 4. the second question, for a copy that the answers delete or a file that they replace, without the user's yes;
//! 5. another document, for the movie or show that the answers name;
//! 6. a show, which the text window asks about for now (RP-R9).
//!
//! Answers that replace a file go out only after a last look: the press asks for the document, and if it is the one
//! that the last page was made with, that press sends them (RP-E47).
//!
//! A way back goes past none of it: the answers stay, and the gate stands before the next way forward.

use lazymkv_core::lookup::tmdb::TmdbKind;
use lazymkv_core::refusal::{Refusal, RefusalCode};
use lazymkv_core::review_doc::{HeldAs, ReviewWith, FOLDER_ID, IDENTITY_ID};
use lazymkv_core::review_flow::{Does, Field, Flow, Missing, Question, QuestionId, COPIED_ID};
use lazymkv_core::review_words;

use super::{Comes, End, Failed, Goal, Kind, Out, Second, Talk, What, Why, BY_ITSELF};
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
    /// Goes to `goal`, as far as the gate lets it. If a document has come that a press waited for, another one is asked
    /// for only so many times, and the answers are sent only after the last look. The press then waits for that one.
    pub(super) fn passes(&mut self, goal: Goal, comes: Comes, out: &mut Out) -> Option<End> {
        let end = self.goes_through(goal, comes, out);
        if comes != Comes::ByItself {
            self.awaits();
        }
        end
    }

    fn goes_through(&mut self, goal: Goal, comes: Comes, out: &mut Out) -> Option<End> {
        let is_pressed = comes == Comes::Pressed;
        if self.flow.is_none() || goal == Goal::Stay {
            return None;
        }
        self.problems.clear();
        let to_the_end = goal == Goal::Send || goal == Goal::To(Step::LookItOver);
        let mut here: Vec<String> =
            self.question().into_iter().flat_map(|question| question.fields).map(|field| field.id).collect();
        here.retain(|field| self.changed.contains(field));
        let is_taken = self.takes_address();
        // An address can take another answer away, as a click on a movie does. Where that stood on this page, nobody
        // has seen yet what is there now. One at another question is asked for there.
        if !is_taken || here.iter().any(|field| !self.changed.contains(field)) || !self.takes_names(to_the_end) {
            return None;
        }
        if is_pressed && !out.away && self.is_old() {
            let why = match self.wish() {
                Some(_) => Why::Wish,
                None if goal == Goal::Send && self.replaces() => Why::LastLook,
                None => Why::Changed,
            };
            self.asks(why, goal, out);
            return None;
        }
        if !self.takes_question(to_the_end) || self.has_to_be_sure(&goal, out) {
            return None;
        }
        if self.wish().is_some() {
            if out.away {
                return None;
            }
            if is_pressed || self.by_itself < BY_ITSELF {
                self.by_itself += u8::from(!is_pressed);
                self.asks(Why::Wish, goal, out);
            } else {
                self.fails(text::BUSY.to_string(), Failed { why: Why::Wish, goal });
            }
            return None;
        }
        if !out.away && self.flow.as_ref().is_some_and(|flow| flow.doc().tv || has_picked_a_show(flow)) {
            return Some(End::of_a_show(comes != Comes::ByItself));
        }
        match goal {
            Goal::Stay => {}
            Goal::Next => self.goes_on(),
            Goal::Send if matches!(comes, Comes::Pressed | Comes::Looked) => self.sends_answers(comes, out),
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

    /// 2. and 3. What the open question lacks. What is shown as chosen is taken first (RP-E4). What lacks at another
    /// question holds nobody here, but on the way to the end no answer goes along that this page can't show.
    fn takes_question(&mut self, to_the_end: bool) -> bool {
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
                } else if is_here {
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
        let Some(shown) = self.as_shown() else { return false };
        let what = if shown.deletes() {
            What::Delete { by_answers: true, preview: None, found: None }
        } else {
            let questions = self.questions();
            let mut fields = questions.iter().flat_map(|question| &question.fields);
            let stands = |field: &Field| shown.given(&field.id) == field.given.as_ref();
            let is_open = |field: &&Field| needs_a_yes(field) && stands(field) && !self.agreed.contains(&field.id);
            let Some(field) = fields.find(is_open) else { return false };
            What::Replace(field.id.clone())
        };
        self.asks_second(what, goal.clone(), out);
        true
    }

    /// The answers as the page shows them, for what they delete or replace. Where "another version" is chosen and its
    /// name is not taken yet, it counts, and not lazymkv's guess for that video. They are asked only, and never sent.
    pub(super) fn as_shown(&self) -> Option<Flow> {
        let mut flow = self.flow.clone()?;
        for question in self.questions() {
            for field in &question.fields {
                let name = self.typed.get(&field.id);
                if let Some(word) = name.and_then(|name| version_word(&question, &field.id, name)) {
                    // Also a word that `answer` refuses, as one without a name.
                    flow.keep_typed(&field.id, &word);
                }
            }
        }
        Some(flow)
    }

    /// Whether the answers replace a file. Those that delete the copy need a yes too, and are never sent.
    fn replaces(&self) -> bool {
        self.questions().iter().flat_map(|question| &question.fields).any(needs_a_yes)
    }

    /// Sends the answers, from the last page (RP-R8). Where they replace a file, the last look comes first.
    fn sends_answers(&mut self, comes: Comes, out: &mut Out) {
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
            Ok(_) if self.replaces() && comes != Comes::Looked => self.asks(Why::LastLook, Goal::Send, out),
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
        self.is_another = true;
        self.previews(out);
    }

    /// The second question is gone, without an answer.
    pub(super) fn closes_second(&mut self, out: &mut Out) {
        let Some(Second { what, .. }) = self.sure.take() else { return };
        self.is_another = true;
        if let What::Delete { preview, .. } = what {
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
                self.is_another = true;
                self.passes(goal, Comes::Pressed, out)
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
        self.stays(out.old);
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

    pub(super) fn takes_back(&mut self, field: &str) {
        self.changed.retain(|each| each != field);
        if let Some(flow) = &mut self.flow {
            flow.take_back(field);
        }
    }

    /// The answer that "Keep it" takes back, None while the copy stays. Of those whose own effect is that something is
    /// not kept, it is the last one without which the copy stays. Where two delete the copy, each by itself, it is the
    /// last of the two. An answer of another kind goes only where none of these helps: a movie that was clicked on
    /// after "Delete this copy and remember …" deletes nothing, though without it that answer would go too.
    fn last_that_deletes(&self) -> Option<String> {
        let flow = self.as_shown().filter(Flow::deletes)?;
        let stays_without = |field: &str| {
            let mut other = flow.clone();
            other.take_back(field);
            !other.deletes()
        };
        let questions = flow.questions();
        let does = |field: &str| {
            let field = questions.iter().flat_map(|question| &question.fields).find(|each| each.id == field)?;
            Some(choice_of(field, given(field)?)?.does)
        };
        let deletes = |field: &str| matches!(does(field), Some(Does::DeleteCopy | Does::DeleteAndRemember));
        let leaves_out = |field: &str| matches!(does(field), Some(Does::TheOldOne | Does::LeaveOut | Does::Extra));
        let last = |is_it: &dyn Fn(&str) -> bool| self.changed.iter().rev().find(|field| is_it(field)).cloned();
        last(&|field| (deletes(field) || leaves_out(field)) && stays_without(field))
            .or_else(|| last(&deletes))
            .or_else(|| last(&stays_without))
            .or_else(|| self.changed.last().cloned())
    }

    // ---- A show ----

    /// Whether the page ends with its new document, which was asked for with `asked`, since the text window goes on
    /// with a show. Not if the user had picked that show here and can still have the copy deleted because it was copied
    /// as a movie. What is picked now does not count: it is no more than an answer on the page.
    pub(super) fn ends_with_a_show(&self, asked: &ReviewWith) -> bool {
        let Some(flow) = &self.flow else { return false };
        if !asked.identity.is_some_and(|identity| identity.kind == TmdbKind::Tv) {
            return flow.doc().tv;
        }
        let questions = flow.questions();
        let mut copied = questions.iter().flat_map(|question| &question.fields).filter(|field| field.id == COPIED_ID);
        !copied.any(|field| field.choices.iter().any(|choice| choice.does == Does::DeleteAndRemember))
    }
}

impl End {
    /// How the page of a show ends. The text window opens only for a press that waits for it, and so never by itself
    /// for somebody who went away hours ago (RP-E62).
    pub(super) fn of_a_show(is_awaited: bool) -> End {
        if is_awaited { End::Sheet } else { End::ToStatus }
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
