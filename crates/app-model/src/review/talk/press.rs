//! What the user does on the page: a press, a text, and what becomes of an answer. What leads forward goes through the
//! gate ([`super::gate`]).

use std::collections::BTreeSet;

use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review_doc::{IdentityCandidate, IDENTITY_ID};
use lazymkv_core::review_flow::{By, Does, Field, QuestionId};
use lazymkv_core::review_words;

use super::gate::says;
use super::page::NoClock;
use super::{Comes, Copied, End, Goal, Out, Talk, Wants, What};
use crate::review::movie::{address, word_of, SEARCH};
use crate::review::versions::name_in;
use crate::review::{choice_of, chosen, given, list, path_of, typed_version, Group, Press, Step};
use crate::words::review as text;

impl Talk {
    // ---- A press ----

    /// `press` counts. `is_shown`: it was made on the page that is shown now, and not on one before it.
    pub(super) fn pressed(&mut self, press: Press, is_shown: bool, out: &mut Out) -> Option<End> {
        self.by_itself = 0;
        let looks_only = matches!(
            press,
            Press::Fold
                | Press::Play { .. }
                | Press::CopyPath { .. }
                | Press::ShowFolder { .. }
                | Press::LookUp(_)
                | Press::ToFolders
        );
        if !looks_only {
            if self.sent.is_some() {
                // The answers are on their way. Nothing can be changed any more.
                return None;
            }
            if is_shown {
                self.has_told();
            }
        }
        let end = match press {
            Press::Open(step) => self.opens_line(step, out),
            Press::Choose { field, word } => {
                self.chooses(&field, &word, out);
                None
            }
            Press::Fold => {
                self.unfolded = !self.unfolded;
                None
            }
            Press::Search => {
                self.wants_search(out);
                None
            }
            Press::Back => {
                self.goes_back(out);
                None
            }
            Press::Next if self.can_go_on(out) && self.at != Step::LookItOver => {
                self.passes(Goal::Next, Comes::Pressed, out)
            }
            Press::Send if self.can_go_on(out) => {
                let goal = if self.at == Step::LookItOver { Goal::Send } else { Goal::To(Step::LookItOver) };
                self.passes(goal, Comes::Pressed, out)
            }
            Press::Delete if self.can_go_on(out) && self.flow.is_some() => {
                self.asks_second(What::Delete { by_answers: false, preview: None, found: None }, Goal::Stay, out);
                None
            }
            Press::Sure(true) => self.says_yes(out),
            Press::Sure(false) => {
                self.says_no(out);
                None
            }
            Press::Again if !out.away && !self.waits() => {
                self.tries_again(out);
                None
            }
            Press::Play { field, video } => {
                self.plays(field, &video, out);
                None
            }
            Press::CopyPath { field, path } if self.has_path(&path) => {
                self.copied = Some(Copied { field: field.clone(), path: path.clone(), is_there: false });
                out.wants.push(Wants::CopyText { page: self.number(), field, text: path });
                None
            }
            Press::ShowFolder { field, path } if self.has_path(&path) => {
                self.tries_to_open(&field);
                out.wants.push(Wants::ShowInFolder { id: out.ids.next(), job: self.job.clone(), field, path });
                None
            }
            Press::LookUp(address) => {
                out.wants.push(Wants::LookUp(address));
                None
            }
            Press::ToFolders => {
                out.wants.push(Wants::ToFolders);
                None
            }
            // These hide the page (`Reviews::on`), and the others are off now.
            Press::ToStatus
            | Press::Later
            | Press::Next
            | Press::Send
            | Press::Delete
            | Press::Again
            | Press::CopyPath { .. }
            | Press::ShowFolder { .. } => None,
        };
        if end.is_none() && !self.waits() {
            // What the press led to needs none, so nobody waits for this one.
            self.renews(out);
        }
        end
    }

    /// The user saw what the page says of the disc: they pressed something on it.
    pub(super) fn has_told(&mut self) {
        self.news = None;
        self.notice = None;
        self.one_more = None;
    }

    /// Whether a button that goes on can be pressed.
    fn can_go_on(&self, out: &Out) -> bool {
        self.sure.is_none() && !self.waits() && !out.away
    }

    /// A line of the list, or "Change". An earlier one is free; before a later one stands the gate.
    fn opens_line(&mut self, step: Step, out: &mut Out) -> Option<End> {
        let lines = list(&self.view(&NoClock)?);
        let place = lines.iter().position(|line| line.step == step)?;
        let here = lines.iter().position(|line| line.now).unwrap_or(lines.len());
        if place > here && (!lines[place].can_go || self.waits()) {
            return None;
        }
        // Nothing was said yes to, so what the second question was about is asked again.
        self.closes_second(out);
        if place > here {
            return self.passes(Goal::To(step), Comes::Pressed, out);
        }
        self.stays(out.old);
        self.goes_to(step);
        None
    }

    fn goes_back(&mut self, out: &mut Out) {
        let Some(flow) = self.flow.as_ref().filter(|_| self.sure.is_none()) else { return };
        let mut before: Vec<QuestionId> = flow.questions().into_iter().map(|question| question.id).collect();
        if let Some(here) = before.iter().position(|id| self.at == Step::Question(id.clone())) {
            before.truncate(here);
        }
        if let Some(id) = before.pop() {
            self.stays(out.old);
            self.goes_to(Step::Question(id));
        }
    }

    /// The user leaves the page. It is as it was when they come back (RP-R1).
    pub(super) fn hides(&mut self, old: &mut BTreeSet<u64>) {
        self.stays(old);
        self.one_more = None;
    }

    // ---- Answers and texts ----

    /// An answer is pressed. Only what the page shows can be.
    fn chooses(&mut self, field: &str, word: &str, out: &mut Out) {
        let is_shown = self.groups().iter().any(|group| {
            group.field == field && group.answers.iter().any(|answer| answer.word == word)
        });
        if self.sure.is_some() || !is_shown {
            return;
        }
        self.stays(out.old);
        self.clears(field);
        if let Some((name, is_another)) = self.version_so_far(field, word) {
            self.typed.entry(field.to_string()).or_insert(name);
            if is_another {
                self.takes_back(field);
                self.settles_down();
            }
            return;
        }
        if let Err(sentence) = self.answers(field, word) {
            self.stands_at(field, sentence);
        }
    }

    /// "Another version" is chosen, and its name is typed after that: the name with which it begins, which is the one
    /// that the video has, and whether an answer that is no version stands in its place. That one is not chosen any
    /// more, so it does not wait for the name. None if `word` is another answer.
    fn version_so_far(&self, field: &str, word: &str) -> Option<(String, bool)> {
        let view = self.view(&NoClock)?;
        let question = self.question()?;
        let field = question.fields.iter().find(|each| each.id == field)?;
        let version = choice_of(field, word).filter(|choice| choice.does == Does::Version)?;
        let chosen = chosen(&view, field).map(|chosen| chosen.word).unwrap_or_default();
        let name = name_in(version, &chosen).unwrap_or_default().to_string();
        Some((name, given(field).is_some_and(|given| name_in(version, given).is_none())))
    }

    /// The user's own answer. What it is refused with is a sentence for the field.
    pub(super) fn answers(&mut self, field: &str, word: &str) -> Result<(), String> {
        let Some(flow) = &mut self.flow else { return Ok(()) };
        if let Err(refusal) = flow.answer(field, word, By::User) {
            return Err(says(flow, &refusal));
        }
        self.typed.remove(field);
        self.changed.retain(|each| each != field);
        self.changed.push(field.to_string());
        if field == IDENTITY_ID {
            // An address that was typed before it is no answer any more.
            self.settled = self.typed.get(SEARCH).map(|typed| typed.trim().to_string());
            let is_it = |found: &&IdentityCandidate| word_of(found.kind, found.id) == word;
            self.picked = self.found.iter().flatten().find(is_it).cloned().or(self.picked.take());
        }
        self.settles_down();
        Ok(())
    }

    /// A text changes. Only a field that is on the page takes one.
    pub(super) fn types(&mut self, field: &str, text: String, old: &mut BTreeSet<u64>) {
        let has_field = match field {
            SEARCH => self.at == Step::Question(QuestionId::Identity),
            _ => self.groups().iter().any(|group| group.field == field && group.text.is_some()),
        };
        if self.sure.is_some() || self.sent.is_some() || !has_field {
            return;
        }
        self.stays(old);
        self.clears(field);
        if field == SEARCH && self.typed.get(SEARCH) != Some(&text) {
            // It is typed after the last answer, also when it was there before that.
            self.settled = None;
        }
        self.typed.insert(field.to_string(), text);
    }

    /// Whether a field of the open question has a text with which nothing was done yet.
    pub(super) fn is_typing(&self) -> bool {
        let Some(view) = self.view(&NoClock) else { return false };
        let Some(question) = self.question() else { return false };
        let is_untaken = |field: &Field| typed_version(&view, field).is_some_and(|word| given(field) != Some(&word));
        question.fields.iter().any(is_untaken) || self.unsettled().is_some()
    }

    /// The text of the search at the open question, while nothing was done with it.
    fn unsettled(&self) -> Option<&str> {
        let typed = self.typed.get(SEARCH).filter(|_| self.at == Step::Question(QuestionId::Identity))?.trim();
        (!typed.is_empty() && self.settled.as_deref() != Some(typed)).then_some(typed)
    }

    /// Whether a search is on its way and "Search" does nothing: no other text stands in the field. Enter that comes
    /// twice asks once, and an address that became the answer leaves an empty field behind it.
    pub(super) fn is_searching(&self) -> bool {
        let typed = self.typed.get(SEARCH).map_or("", |typed| typed.trim());
        self.search.as_ref().is_some_and(|search| typed.is_empty() || typed == search.query)
    }

    /// "Search". An address is an answer, and the engine takes a name (RP-R18). It is always what stands in the field,
    /// also if an answer was clicked since it was typed, or the same was searched for before. Another text takes the
    /// place of the one that is on its way.
    fn wants_search(&mut self, out: &mut Out) {
        let is_there = self.at == Step::Question(QuestionId::Identity) && self.sure.is_none();
        if !is_there || out.away || self.is_searching() {
            return;
        }
        // Whoever looks for another movie does not want to go on with this one.
        self.stays(out.old);
        self.clears(SEARCH);
        let typed = self.typed.get(SEARCH).map(|typed| typed.trim().to_string()).unwrap_or_default();
        if typed.is_empty() {
            let flow = self.flow.as_ref();
            let sentence = flow.and_then(|flow| review_words::refusal(flow.doc(), RefusalCode::NeedsAName, None));
            self.stands_at(SEARCH, sentence.unwrap_or_default());
        } else if let Some(read) = address(&typed) {
            self.answers_by_address(read);
        } else {
            self.searches(typed, out);
        }
    }

    /// Takes the address that stands in the search as the answer, unless an answer was clicked after it. False for one
    /// that is no movie's or show's, for as long as it stands there.
    pub(super) fn takes_address(&mut self) -> bool {
        // A name is searched for with the button. What is chosen without it stands on the page.
        let read = self.unsettled().and_then(address);
        read.is_none_or(|read| self.answers_by_address(read))
    }

    /// The same for the address in the search that was read as `read`.
    fn answers_by_address(&mut self, read: Result<String, &'static str>) -> bool {
        match read.map_err(str::to_string).and_then(|word| self.answers(IDENTITY_ID, &word)) {
            Ok(()) => {
                self.typed.remove(SEARCH);
                self.settled = None;
                self.clears(IDENTITY_ID);
                true
            }
            Err(sentence) => {
                self.stands_at(SEARCH, sentence);
                false
            }
        }
    }

    // ---- Play ----

    fn plays(&mut self, field: String, video: &str, out: &mut Out) {
        let plays_it = |group: &Group| group.play.as_ref().is_some_and(|play| play.video == video);
        if !self.groups().iter().any(|group| group.field == field && plays_it(group)) {
            return;
        }
        let mut titles = self.flow.iter().flat_map(|flow| &flow.doc().titles);
        let Some(path) = titles.find(|title| title.key == video).and_then(path_of) else { return };
        self.copied = None;
        self.tries_to_open(&field);
        self.played.insert(field.clone());
        out.wants.push(Wants::OpenVideo { id: out.ids.next(), job: self.job.clone(), field, path });
    }

    /// The clipboard has what was to be copied at `field` last. After another press in between there is no such text.
    pub(super) fn has_copied(&mut self, field: &str) {
        if let Some(copied) = self.copied.as_mut().filter(|copied| copied.field == field) {
            copied.is_there = true;
        }
    }

    /// What was said at `field` of the last try to open its file is not true any more.
    fn tries_to_open(&mut self, field: &str) {
        self.not_opened.remove(field);
        self.problems.retain(|(at, sentence)| at != field || sentence != text::VIDEO_NOT_OPENED);
    }

    /// Whether Windows took the video that was to be played or shown in its folder.
    pub(super) fn opened(&mut self, field: &str, went: bool) {
        if went {
            return;
        }
        // An answer takes the sentence away, and the file is still not there.
        self.not_opened.insert(field.to_string());
        if self.has_group(field) {
            self.stands_at(field, text::VIDEO_NOT_OPENED.to_string());
        }
    }

    /// Only a path of the document can be copied or shown.
    fn has_path(&self, path: &str) -> bool {
        let titles = self.flow.iter().flat_map(|flow| &flow.doc().titles);
        titles.filter_map(path_of).any(|each| each == path)
    }
}
