//! Conversations that go at random, each from a seed of its own so that it can be gone through again: presses, texts,
//! answers of an engine that is at times slow, busy, newer or odd, news of the job, and connections that are lost. What
//! has to hold is held after each step.

use lazymkv_core::job::State;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{HeldAs, ItemKind};
use lazymkv_core::review_flow::{Choice, Does, Field, Question};

use super::*;
use crate::picture::asks;
use crate::review::last::last;
use crate::review::movie::address;
use crate::review::versions::{name_in, version_word};
use crate::review::{ListLine, View};

/// How many conversations each sample has, and how many steps each of them.
const RUNS: u64 = 8;
const STEPS: usize = 90;

/// The samples that are made here from others.
const TWO_FILES: &str = "two files";
const LATE_YES: &str = "a yes that comes late";

/// Numbers that look like chance and are the same in each run of the tests (SplitMix64).
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() % end as u64) as usize
    }

    fn one_in(&mut self, many: usize) -> bool {
        self.below(many) == 0
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }
}

/// How often what has to be held did happen, so that nobody holds it of nothing.
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    answers: usize,
    replacements: usize,
    deletions: usize,
    /// Of these, with a movie to remember.
    remembered: usize,
    /// Names of versions and addresses that were typed and became answers.
    texts: usize,
    /// An answer of the user did not fit a new document.
    lost: usize,
    /// Presses that lead on, made on a page that is not shown any more.
    late: usize,
    ends: usize,
    /// Shows that the text window opened for, and those that ended the page while no press waited.
    windows: usize,
    unawaited: usize,
    /// Documents for a show that was picked, which came after the user had done something else.
    called_off: usize,
}

/// What happened in a step.
enum Happened {
    /// "Answer", or a click on a message, also about the disc whose page is shown.
    Opened,
    Pressed { page: u64, press: Press },
    Typed { page: u64, field: String, text: String },
    Answered { sent: Sent, answer: Result<Value, Refused>, is_awaited: bool },
    /// Time went by.
    Ticked,
    Other,
}

/// What was there before a step.
struct Before {
    page: Option<ReviewPage>,
    has_talk: bool,
    is_live: bool,
}

impl Before {
    fn of(desk: &Desk) -> Before {
        let page = desk.reviews.page(&desk.link, &SampleClock);
        Before { page, has_talk: desk.reviews.talks.contains_key(JOB), is_live: desk.link == Link::Live }
    }
}

/// Where the document is that a press asked for before it sends: the answers replace a file, and it may be another one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum LastLook {
    /// No press waits for one.
    #[default]
    None,
    OnItsWay,
    /// It did not come, and "Try again" asks for it.
    Failed,
}

/// What a page is about. Two pages with one number would be the same in this.
#[derive(Clone, Debug, PartialEq)]
struct About {
    talk: usize,
    document: usize,
    step: Option<Step>,
    /// The button for a yes, and the file that the question names.
    sure: Option<(&'static str, Option<String>)>,
}

/// Somebody who watches the user's hands, the window and what the engine answers. They keep a record of their own, and
/// ask the conversation only when it took a text or lazymkv's guess, never which one, and what "Keep it" took back.
#[derive(Default)]
struct Watcher {
    tally: Tally,
    steps: Vec<String>,
    /// The answers. None before the first document.
    flow: Option<Flow>,
    /// The names of versions that were typed and not taken yet, by field.
    names: BTreeMap<String, String>,
    search: String,
    /// The search was typed after the last answer about the movie.
    search_counts: bool,
    /// The files whose replacing was agreed to, by field, for as long as the answer stands.
    replaced: BTreeSet<String>,
    /// The last page, while nothing but second questions came after it.
    last: Option<Last>,
    last_look: LastLook,
    /// A press waits for the document that is on its way (RP-E62).
    waits: bool,
    /// The last request for a document, by its number, while its answer is to come. True if it is for what was picked.
    on_its_way: Option<(u64, bool)>,
    /// Those for what was picked after which the user did something else, so that nothing may come of them.
    called_off: BTreeSet<u64>,
    /// The document that came in this step is the one that was there.
    is_the_same: bool,
    /// The second question came from "Delete this copy", and not from the answers.
    by_button: bool,
    /// An answer of the user went with a document since the last press.
    is_owed: bool,
    /// The disc is another one since the last press, or the engine said so.
    is_different: bool,
    /// The engine said so, and no document has come since. A press does not change that.
    is_out_of_date: bool,
    talks: usize,
    documents: usize,
    pages: BTreeMap<u64, About>,
    /// What each movie is called, by its ID.
    called: BTreeMap<i64, BTreeSet<String>>,
    sent: usize,
}

const SOMETHING_CHANGED: &str = "Something changed on this disc.";
const REMEMBERS: &str = "lazymkv remembers";

/// Every answer, by field.
fn given(flow: &Flow) -> BTreeMap<String, (String, By)> {
    let items = flow.doc().titles.iter().flat_map(|title| &title.items).map(|item| item.id.as_str());
    let fields = items.chain([IDENTITY_ID, FOLDER_ID, COPIED_ID, WHOLE_ID, DAMAGE_ID]);
    let given = fields.filter_map(|field| Some((field, flow.given(field)?)));
    given.map(|(field, given)| (field.to_string(), (given.word.clone(), given.by))).collect()
}

/// The fields that the user answered.
fn users(flow: &Flow) -> BTreeSet<String> {
    given(flow).into_iter().filter(|(_, (_, by))| *by == By::User).map(|(field, _)| field).collect()
}

/// The field `field`, if it is asked about.
fn field(flow: &Flow, field: &str) -> Option<(Question, Field)> {
    flow.questions().into_iter().find_map(|question| {
        let field = question.fields.iter().find(|each| each.id == field)?.clone();
        Some((question, field))
    })
}

/// The answer "another version" of `field`, if it has one.
fn version(field: &Field) -> Option<&Choice> {
    field.choices.iter().find(|choice| choice.does == Does::Version)
}

/// The step that `page` is at.
fn step_of(page: &ReviewPage) -> Option<Step> {
    page.list.iter().find(|line| line.now).map(|line| line.step.clone())
}

/// The file that the second question on `page` names.
fn file_named(sure: &Sure) -> Option<String> {
    let named = sure.said.iter().find_map(|said| said.strip_prefix("The file is \"")?.strip_suffix("\"."));
    named.map(str::to_string)
}

/// Whether `page` waits for something that it needs before it goes on.
fn is_waiting(page: &ReviewPage) -> bool {
    page.buttons.iter().any(|button| button.waits)
}

impl Watcher {
    fn flow(&self) -> &Flow {
        self.flow.as_ref().expect("a document came")
    }

    /// Whether `press`, made on the page `number`, counts (RP-E1, RP-E2).
    fn counts(&self, before: &Before, number: u64, press: &Press) -> bool {
        let Some(page) = &before.page else { return false };
        let (Some(now), Some(then)) = (self.pages.get(&page.number), self.pages.get(&number)) else { return false };
        let is_shown = number == page.number;
        let is_free = before.is_live && !is_waiting(page) && matches!(page.body, Body::Question(_) | Body::Last(_));
        match press {
            Press::ToStatus | Press::Later => then.talk == now.talk,
            // A button that is not on the page can lead to the last page, and to a question whether they are sure.
            Press::Send | Press::Delete => is_shown && is_free,
            // "Keep it" is off without a connection, and changes nothing that anybody else sees.
            Press::Sure(false) => {
                is_shown && matches!(page.body, Body::Sure(_)) && (page.offers(press) || !before.is_live)
            }
            Press::Next | Press::Again | Press::Sure(true) | Press::Choose { .. } => is_shown && page.offers(press),
            Press::Open(step) if is_later(page, step) => is_shown && page.offers(press),
            _ => then.talk == now.talk && then.step == now.step && page.offers(press),
        }
    }

    /// Holds what a step did against what was there before it.
    fn look(&mut self, desk: &Desk, before: &Before, happened: &Happened, wants: &[Wants]) {
        let sent: Vec<Sent> = desk.sent[self.sent..].to_vec();
        self.sent = desk.sent.len();
        assert!(sent.is_empty() || desk.link == Link::Live, "nobody is there to hear it: {:?}", self.steps);

        self.is_the_same = false;
        // What the user did.
        let mut counted = None;
        match happened {
            Happened::Pressed { page, press } => {
                if self.counts(before, *page, press) {
                    counted = Some(press);
                    self.pressed(desk, before, *page, press);
                } else {
                    let commits = matches!(press, Press::Next | Press::Send | Press::Delete | Press::Sure(_));
                    let is_old = before.page.as_ref().is_some_and(|before| before.number != *page);
                    if commits && !is_old {
                        // It was on this page, though it led nowhere: what the page said of the disc is read.
                        (self.is_owed, self.is_different) = (false, false);
                    }
                    self.tally.late += usize::from(commits && is_old);
                    let now = desk.reviews.page(&desk.link, &SampleClock);
                    assert!(!(commits && is_old) || now == before.page, "a late press: {:?}", self.steps);
                }
            }
            Happened::Typed { page, field, text } => self.typed(before, *page, field, text),
            Happened::Answered { sent, answer, .. } if self.called_off.remove(&sent.id) => {
                let now = Before::of(desk);
                let is_as_before = wants.is_empty() && now.has_talk && now.page == before.page;
                assert!(is_as_before, "something came of a press that was called off: {:?}", self.steps);
                self.tally.called_off += usize::from(answer.is_ok() && is_for_a_show(sent));
            }
            Happened::Answered { sent, answer, is_awaited } => self.heard(sent, answer, *is_awaited),
            Happened::Opened => self.waits = true,
            Happened::Ticked | Happened::Other => {}
        }
        self.holds_the_end(desk, before, happened, wants);
        if !desk.reviews.talks.contains_key(JOB) {
            self.tally.ends += usize::from(before.page.is_some());
            let is_left = before.page.is_some() && matches!(happened, Happened::Answered { .. });
            self.tally.windows += usize::from(opens_a_window(wants));
            self.tally.unawaited += usize::from(is_left && *wants == [Wants::Leave(None)]);
            let (tally, steps) = (self.tally, std::mem::take(&mut self.steps));
            let (pages, called) = (std::mem::take(&mut self.pages), std::mem::take(&mut self.called));
            let (talks, sent) = (self.talks + 1, self.sent);
            *self = Watcher { tally, steps, pages, called, talks, sent, ..Watcher::default() };
            return;
        }

        self.takes_what_was_taken(desk);
        self.holds_the_answers(desk);
        self.holds_what_was_sent(desk, before, counted, &sent);
        self.follows_the_last_look(desk, before, happened, counted, &sent);
        self.follows_the_press(desk, happened, counted, &sent);
        self.sees(desk);
    }

    /// Whether `press`, made on `page`, is one that sends the answers: from the last page, or from the question whether
    /// a file is replaced that followed it.
    fn sends(&self, page: &ReviewPage, press: &Press) -> bool {
        let is_last = matches!(page.body, Body::Last(_)) && *press == Press::Send;
        let is_file = matches!(&page.body, Body::Sure(sure) if sure.yes == "Replace it");
        is_last || (is_file && *press == Press::Sure(true) && self.last.is_some())
    }

    /// Whether a press waits after this step for the document that comes before the answers go out.
    fn follows_the_last_look(
        &mut self,
        desk: &Desk,
        before: &Before,
        happened: &Happened,
        counted: Option<&Press>,
        sent: &[Sent],
    ) {
        let asks = sent.iter().any(|sent| sent.kind == "review");
        let is_waiting = desk.talk().document.is_some();
        self.last_look = match (happened, counted, self.last_look) {
            // It has come, or was refused. The first `busy` is asked once more.
            (Happened::Answered { sent, answer, is_awaited: true }, ..) if sent.kind == "review" => match answer {
                Ok(_) => LastLook::None,
                Err(_) if is_waiting || self.last_look == LastLook::None => self.last_look,
                Err(_) => LastLook::Failed,
            },
            (_, Some(Press::Again), LastLook::Failed) if asks => LastLook::OnItsWay,
            (_, Some(Press::Fold | Press::Play { .. } | Press::CopyPath { .. }), look) => look,
            (_, Some(Press::ShowFolder { .. } | Press::LookUp(_) | Press::ToFolders), look) => look,
            (_, Some(press), _) => {
                let page = before.page.as_ref().expect("somebody pressed a button on it");
                match asks && self.sends(page, press) {
                    true => LastLook::OnItsWay,
                    false => LastLook::None,
                }
            }
            _ if desk.link != Link::Live => LastLook::None,
            // Another one was asked for, after news.
            (_, None, LastLook::Failed) if asks => LastLook::None,
            (_, None, look) => look,
        };
    }

    /// Whether a press waits after this step for a document that is on its way. What asks for one by itself waits for
    /// none, and asks for the one of the disc as it is, whatever is picked.
    fn follows_the_press(&mut self, desk: &Desk, happened: &Happened, counted: Option<&Press>, sent: &[Sent]) {
        for sent in sent {
            let Request::Review { with, .. } = &sent.request else { continue };
            let is_for_a_pick = self.flow.as_ref().is_some_and(|flow| with != flow.asked());
            let is_by_a_press = match happened {
                Happened::Opened | Happened::Ticked => true,
                Happened::Pressed { .. } => counted.is_some_and(|press| self.waits && !looks_only(press)),
                // Next had waited for another one, and goes on with it.
                Happened::Answered { .. } => is_for_a_pick,
                Happened::Typed { .. } | Happened::Other => false,
            };
            self.waits &= is_by_a_press;
            assert!(self.waits || !is_for_a_pick, "nobody pressed Next for what is picked: {:?}", self.steps);
            self.on_its_way = Some((sent.id, is_for_a_pick));
        }
        if desk.talk().document.is_none() {
            (self.waits, self.on_its_way) = (false, None);
        }
    }

    /// The user does something else than to wait.
    fn does_something_else(&mut self) {
        self.waits = false;
        self.called_off.extend(self.on_its_way.take_if(|(_, is_for_a_pick)| *is_for_a_pick).map(|(id, _)| id));
    }

    fn pressed(&mut self, desk: &Desk, before: &Before, number: u64, press: &Press) {
        let page = before.page.as_ref().expect("somebody pressed a button on it");
        // Who pressed it on an older page did not read what this one says.
        if number == page.number && !looks_only(press) {
            (self.is_owed, self.is_different) = (false, false);
        }
        match press {
            Press::Next | Press::Send | Press::Again | Press::Sure(true) => self.waits = true,
            Press::Open(step) if is_later(page, step) => self.waits = true,
            Press::Delete => {}
            press if looks_only(press) => {}
            _ => self.does_something_else(),
        }
        match press {
            Press::Choose { field: at, word } => {
                let flow = self.flow.as_mut().expect("a document came");
                let (_, asked) = field(flow, at).expect("it is asked about");
                if let Some(version) = version(&asked).filter(|version| version.word == *word) {
                    let has = |page: &ReviewPage| match &page.body {
                        Body::Question(asked) => group(asked, at).text.map(|text| text.text),
                        _ => None,
                    };
                    // It begins with the name that the video has. A second press leaves the name as it is.
                    let name = self.names.get(at).cloned().or_else(|| has(page)).or_else(|| has(&desk.page()));
                    self.names.insert(at.clone(), name.expect("a name can be typed"));
                    // An answer that is no version is not chosen any more.
                    if asked.given.as_ref().is_some_and(|given| name_in(version, &given.word).is_none()) {
                        flow.take_back(at);
                    }
                } else if flow.answer(at, word, By::User).is_ok() {
                    self.names.remove(at);
                    self.search_counts &= at != IDENTITY_ID;
                }
            }
            Press::Search => self.search_counts |= matches!(address(&self.search), Some(Ok(_))),
            Press::Delete => self.by_button = true,
            Press::Next | Press::Send | Press::Open(_) => self.by_button = false,
            Press::Sure(is_yes) => self.is_answered(desk, page, *is_yes),
            _ => {}
        }
    }

    /// The answers with the names that are typed and not taken yet, as the page shows them. As another version a video
    /// has another file name, so no file is in its way.
    fn as_shown(&self) -> Flow {
        let mut shown = self.flow().clone();
        for (at, name) in &self.names {
            let question = field(&shown, at).map(|(question, _)| question);
            if let Some(word) = question.and_then(|question| version_word(&question, at, name)) {
                shown.keep_typed(at, &word);
            }
        }
        shown
    }

    /// A second question got its answer.
    fn is_answered(&mut self, desk: &Desk, page: &ReviewPage, is_yes: bool) {
        let Body::Sure(sure) = &page.body else { panic!("a second question") };
        let shown = self.as_shown();
        let steps = &self.steps;
        let flow = self.flow.as_mut().expect("a document came");
        let about = (sure.yes == "Replace it").then(|| {
            let questions = shown.questions();
            let is_a_file = |question: &&Question| matches!(question.id, QuestionId::Collision(_));
            let files: Vec<&Field> = questions.iter().filter(is_a_file).flat_map(|question| &question.fields).collect();
            // The question names the file where the disc has several.
            let items = flow.doc().titles.iter().flat_map(|title| &title.items);
            let is_it = |item: &&Item| match file_named(sure) {
                Some(name) => item.path.as_deref().is_some_and(|path| review_words::file_name(path) == name),
                None => files.len() == 1,
            };
            let mut items = items.filter(|item| files.iter().any(|field| field.id == item.id)).filter(is_it);
            let one = items.next().expect("it is about a file").id.clone();
            assert!(items.next().is_none(), "nobody knows which file it is about: {steps:?}");
            one
        });
        if is_yes {
            self.replaced.extend(about);
            return;
        }
        let kept = users(desk.flow());
        let gone: BTreeSet<String> = users(flow).difference(&kept).cloned().collect();
        match about {
            Some(field) => assert_eq!(gone, BTreeSet::from([field]), "{steps:?}"),
            None if self.by_button => assert!(gone.is_empty(), "{gone:?} is gone: {steps:?}"),
            None => assert!(!gone.is_empty(), "it still deletes the copy: {steps:?}"),
        }
        gone.iter().for_each(|field| flow.take_back(field));
        assert!(self.by_button || !flow.deletes(), "it still deletes the copy: {steps:?}");
    }

    fn typed(&mut self, before: &Before, number: u64, field: &str, text: &str) {
        let Some(page) = &before.page else { return };
        let (Some(now), Some(then)) = (self.pages.get(&page.number), self.pages.get(&number)) else { return };
        let Body::Question(asked) = &page.body else { return };
        if (then.talk, &then.step) != (now.talk, &now.step) {
            return;
        }
        if field == SEARCH && asked.search.is_some() {
            self.search_counts |= self.search != text;
            self.search = text.to_string();
            self.does_something_else();
        } else if groups(asked).any(|group| group.field == field && group.text.is_some()) {
            self.names.insert(field.to_string(), text.to_string());
            self.does_something_else();
        }
    }

    /// The engine answered.
    fn heard(&mut self, sent: &Sent, answer: &Result<Value, Refused>, is_awaited: bool) {
        let value = match answer {
            Ok(value) => value,
            Err(refused) => {
                let says_so = [RefusalCode::OutOfDate, RefusalCode::AnsweredAlready];
                if refused.code.is_some_and(|code| says_so.contains(&code)) {
                    (self.is_different, self.is_out_of_date) = (true, true);
                }
                return;
            }
        };
        let list = value.get("results").cloned().unwrap_or_default();
        let list = serde_json::from_value::<Vec<IdentityCandidate>>(list).unwrap_or_default();
        self.is_called(&list);
        let read = serde_json::from_value::<ReviewDoc>(value.clone()).ok();
        let Some(doc) = read.filter(|_| sent.kind == "review" && is_awaited) else { return };
        self.is_called(&doc.identity.candidates);
        let own = doc.identity.tmdb.map(|own| own.id).zip(doc.identity.title.clone());
        self.called.extend(own.map(|(id, title)| (id, BTreeSet::from([title]))));
        let Some(flow) = &mut self.flow else {
            self.flow = Some(Flow::new(doc));
            self.documents += 1;
            return;
        };
        // When it was asked for makes no other document of it.
        let (stamp, aside_until_unix) = (doc.stamp.clone(), doc.aside_until_unix);
        let is_the_same = ReviewDoc { stamp, aside_until_unix, ..flow.doc().clone() } == doc;
        self.is_the_same = is_the_same;
        if !is_the_same {
            // The last page has not shown the answers with this one (RP-E48).
            self.last = None;
        }
        self.documents += usize::from(!is_the_same);
        self.is_different |= !is_the_same || std::mem::take(&mut self.is_out_of_date);
        let before = users(flow);
        // What goes with a movie that the user picked themself is not told of (RP-E19).
        let is_of_another = matches!(&sent.request, Request::Review { with, .. } if with != flow.asked());
        let dropped = flow.renew(doc).dropped;
        if dropped.iter().any(|field| before.contains(field)) && !is_of_another {
            self.is_owed = true;
            self.tally.lost += 1;
        }
    }

    fn is_called(&mut self, list: &[IdentityCandidate]) {
        for each in list {
            self.called.entry(each.id).or_default().insert(each.title.clone());
        }
    }

    /// The texts and the guesses that this step made answers of. What they are is in the record.
    fn takes_what_was_taken(&mut self, desk: &Desk) {
        let (Some(flow), Some(theirs)) = (&mut self.flow, &desk.talk().flow) else { return };
        let steps = &self.steps;
        if !self.search.is_empty() && !desk.talk().typed.contains_key(SEARCH) {
            let Some(Ok(word)) = address(&self.search) else { panic!("the search is gone: {steps:?}") };
            assert!(self.search_counts, "an answer was clicked after it: {steps:?}");
            flow.answer(IDENTITY_ID, &word, By::User).expect("it is a movie's address");
            (self.search, self.search_counts) = (String::new(), false);
            self.tally.texts += 1;
        }
        for (at, name) in std::mem::take(&mut self.names) {
            if desk.talk().typed.contains_key(&at) {
                self.names.insert(at, name);
                continue;
            }
            let (question, _) = field(flow, &at).unwrap_or_else(|| panic!("{name:?} at {at} is gone: {steps:?}"));
            let word = version_word(&question, &at, &name);
            let word = word.unwrap_or_else(|| panic!("{at} takes no name any more: {steps:?}"));
            flow.answer(&at, &word, By::User).unwrap_or_else(|_| panic!("{word:?} is no answer: {steps:?}"));
            self.tally.texts += 1;
        }
        // lazymkv's guess is taken with Next, but none that may be bad.
        let (ours, theirs) = (given(flow), given(theirs));
        for question in flow.questions() {
            for field in &question.fields {
                if !ours.contains_key(&field.id) && theirs.get(&field.id).is_some_and(|(_, by)| *by == By::Proposal) {
                    assert!(!field.must_choose, "nobody chose {}: {steps:?}", field.id);
                    flow.accept(&field.id).expect("it is proposed");
                }
            }
        }
    }

    /// The answers are those of the record, and the page shows them, with the texts.
    fn holds_the_answers(&mut self, desk: &Desk) {
        let steps = &self.steps;
        let Some(theirs) = &desk.talk().flow else {
            assert!(self.flow.is_none(), "{steps:?}");
            return;
        };
        let flow = self.flow.as_ref().expect("a document came");
        assert_eq!(given(theirs), given(flow), "{steps:?}");
        self.replaced.retain(|field| flow.given(field).is_some_and(|given| given.word == "replace"));

        let page = desk.reviews.page(&desk.link, &SampleClock);
        let Some(ReviewPage { body: Body::Question(asked), .. }) = page else { return };
        if let Some(search) = &asked.search {
            assert_eq!(search.text, self.search, "{steps:?}");
        }
        for group in groups(&asked) {
            let Some((_, asked)) = field(flow, &group.field) else { continue };
            let text = group.text.as_ref().map(|text| text.text.as_str());
            let user = asked.given.as_ref().filter(|given| given.by == By::User).map(|given| given.word.as_str());
            // A new document can bring the video without "another version". A name that was typed waits for it then.
            let version = version(&asked);
            let named = user.and_then(|word| name_in(version?, word));
            let name = self.names.get(&group.field).map(String::as_str).or(named);
            if let (Some(name), Some(version)) = (name, version) {
                assert_eq!((text, chosen(group)), (Some(name), vec![version.word.as_str()]), "{steps:?}");
            } else if let Some(word) = user {
                assert_eq!((text, chosen(group)), (None, vec![word]), "{steps:?}");
            }
        }
    }

    fn holds_what_was_sent(&mut self, desk: &Desk, before: &Before, counted: Option<&Press>, sent: &[Sent]) {
        let final_ones: Vec<&Sent> =
            sent.iter().filter(|sent| ["review_action", "discard"].contains(&sent.kind)).collect();
        let steps = &self.steps;
        assert!(final_ones.len() <= 1, "{steps:?}");
        let Some(sent) = final_ones.first() else { return };
        let page = before.page.as_ref().expect("nobody sees it");
        let flow = self.flow();
        // A file is replaced only with a document that has just come: a press that sends asked for it, and it is the
        // one that the last page was made with.
        let collisions = sent.payload["overrides"]["collision"].as_array().cloned().unwrap_or_default();
        let replaced: Vec<&Value> = collisions.iter().filter(|answer| answer["action"] == json!("replace")).collect();
        if !replaced.is_empty() {
            assert!(counted.is_none() && self.last_look == LastLook::OnItsWay, "nobody looked: {steps:?}");
            assert!(self.is_the_same && matches!(page.body, Body::Last(_)), "another one is there: {steps:?}");
            self.holds_the_answers_sent(desk, sent);
            for answer in &replaced {
                let items = flow.doc().titles.iter().flat_map(|title| &title.items);
                let mut files = items.filter(|item| item.kind == ItemKind::Collision);
                let of_it = files.find(|item| item.path.as_deref() == answer["path"].as_str()).expect("a file");
                assert!(self.replaced.contains(&of_it.id), "a file without a yes: {steps:?}");
            }
            self.tally.replacements += replaced.len();
            self.tally.answers += 1;
            return;
        }

        // Else it is a press that sends it, on a button that is there.
        let counted = counted.unwrap_or_else(|| panic!("{} is sent by itself: {steps:?}", sent.kind));
        assert!(page.offers(counted), "{steps:?}");
        if sent.kind == "discard" {
            let Body::Sure(sure) = &page.body else { panic!("a deletion without a question: {steps:?}") };
            assert_eq!((counted, sure.yes), (&Press::Sure(true), "Delete"), "a deletion without a yes: {steps:?}");
            assert_eq!(sent.payload, flow.discard(), "{steps:?}");
            // What lazymkv remembers is what the question named.
            let said = sure.said.iter().find(|said| said.starts_with(REMEMBERS));
            let remembers = serde_json::from_value::<TmdbIdentity>(sent.payload["remember"].clone()).ok();
            match (said, remembers) {
                (None, None) => {}
                (Some(said), Some(TmdbIdentity { kind, id })) => {
                    let kind = if kind == TmdbKind::Movie { "movie" } else { "show" };
                    let names = self.called.get(&id).into_iter().flatten();
                    let mut right: Vec<String> =
                        names.map(|name| format!("lazymkv remembers that this disc is the {kind} {name}.")).collect();
                    right.push(format!("lazymkv remembers which {kind} this disc is."));
                    assert!(right.contains(said), "{said}: {steps:?}");
                    self.tally.remembered += 1;
                }
                other => panic!("{other:?}: {steps:?}"),
            }
            self.tally.deletions += 1;
            return;
        }

        assert!(self.sends(page, counted), "{counted:?}: {steps:?}");
        self.holds_the_answers_sent(desk, sent);
        self.tally.answers += 1;
    }

    /// The answers that go out are what was pressed and typed, and what the last page said.
    fn holds_the_answers_sent(&self, desk: &Desk, sent: &Sent) {
        let (steps, flow) = (&self.steps, self.flow());
        let shown = self.last.as_ref().unwrap_or_else(|| panic!("nobody saw what will happen: {steps:?}"));
        assert_eq!(shown.missing, None, "{steps:?}");
        let is_asked = |at: &String| field(flow, at).is_some();
        // A name stays where the copy lacks the video by now, so that its row has no answers.
        let takes_a_name = |at: &String| field(flow, at).is_some_and(|(_, asked)| version(&asked).is_some());
        assert!(!self.names.keys().any(takes_a_name), "{:?} was not taken: {steps:?}", self.names);
        let is_open = self.search_counts && address(&self.search).is_some() && is_asked(&IDENTITY_ID.to_string());
        assert!(!is_open, "an address was not taken: {steps:?}");
        let mut all = flow.clone();
        if all.doc().held == HeldAs::AfterCopy {
            let _ = all.accept(IDENTITY_ID);
        }
        assert_eq!(sent.payload, all.approval().expect("nothing is missing"), "{steps:?}");
        let nothing = BTreeMap::new();
        let view = desk.talk().view(&SampleClock).expect("it has a document");
        assert_eq!(*shown, last(&View { flow, typed: &nothing, at: &Step::LookItOver, ..view }), "{steps:?}");
    }

    /// An end is only what the engine said.
    fn holds_the_end(&self, desk: &Desk, before: &Before, happened: &Happened, wants: &[Wants]) {
        let (steps, job) = (&self.steps, desk.jobs.first());
        assert!(!opens_a_window(wants) || self.waits, "a text window that nobody waits for: {steps:?}");
        let is_a_document = matches!(happened, Happened::Answered { sent, answer: Ok(_), .. } if sent.kind == "review");
        let is_silent = is_a_document && *wants == [Wants::Leave(None)];
        assert!(!is_silent || !self.waits, "a press that ends without a window and without a word: {steps:?}");
        let says_deleted =
            |want: &Wants| matches!(want, Wants::Leave(Some(said)) if said.text.ends_with("is deleted."));
        if wants.iter().any(says_deleted) {
            let is_done = matches!(happened, Happened::Answered { sent, answer: Ok(_), .. } if sent.kind == "discard");
            let is_discarded = job.is_some_and(|job| job.state == State::Discarded);
            assert!(is_done || is_discarded, "nobody deleted it: {steps:?}");
        }
        if let Happened::Answered { answer: Err(refused), .. } = happened {
            let still_asks = refused.code == Some(RefusalCode::AnsweredAlready) && job.is_some_and(asks);
            let is_gone = before.has_talk && !desk.reviews.talks.contains_key(JOB);
            assert!(!(still_asks && is_gone), "the answers are thrown away: {steps:?}");
        }
    }

    /// The page as it is now, also as it would be without a connection.
    fn sees(&mut self, desk: &Desk) {
        let steps = &self.steps;
        let Some(page) = desk.reviews.page(&desk.link, &SampleClock) else { return };
        let here = page.list.iter().filter(|line| line.now).count();
        assert_eq!(here, usize::from(!page.list.is_empty()), "{steps:?}");

        let sure = match &page.body {
            Body::Sure(sure) => Some((sure.yes, file_named(sure))),
            _ => None,
        };
        let about = About { talk: self.talks, document: self.documents, step: step_of(&page), sure };
        let before = self.pages.entry(page.number).or_insert_with(|| about.clone());
        assert_eq!(*before, about, "two pages have the number {}: {steps:?}", page.number);
        match &page.body {
            Body::Last(last) => self.last = Some(last.clone()),
            Body::Sure(_) => {}
            Body::Question(_) | Body::Wait => self.last = None,
        }
        self.by_button &= matches!(page.body, Body::Sure(_));

        // While the answers are on their way there is nothing to press but what leaves the page.
        let is_sending = desk.talk().sent.is_some();
        for press in presses(&page) {
            let leaves = matches!(press, Press::ToStatus | Press::Later);
            assert_eq!(page.offers(&press), leaves || !is_sending, "{press:?}: {steps:?}");
        }

        let live = desk.reviews.page(&Link::Live, &SampleClock).expect("it is shown");
        let said = live.notice.as_ref().map(|notice| notice.text.as_str()).unwrap_or_default();
        let says_so = said.starts_with(SOMETHING_CHANGED);
        let says_nothing_went = said.contains("Your answers still fit.");
        assert!((says_so && !says_nothing_went) || !self.is_owed, "an answer is gone, and nobody says so: {steps:?}");
        assert!(!says_so || self.is_different, "nothing changed: {steps:?}");

        let away = Link::NotRunning { stopped: None, task: TaskState::Ready, reason: None };
        let away = desk.reviews.page(&away, &SampleClock).expect("it is shown");
        assert_eq!((&away.body, away.number), (&live.body, live.number), "{steps:?}");
        assert!(away.notice.is_some() && away.offers(&Press::ToStatus), "{steps:?}");
        let mut on = away.buttons.iter().filter(|button| !button.is_off);
        assert!(on.all(|button| button.press == Press::Later), "{steps:?}");
        assert!(!away.offers(&Press::Search) && !away.offers(&Press::Again), "{steps:?}");
    }
}

/// Whether `press` only looks at something, so that whatever waits goes on waiting.
fn looks_only(press: &Press) -> bool {
    matches!(press, Press::Fold | Press::Play { .. } | Press::CopyPath { .. })
        || matches!(press, Press::ShowFolder { .. } | Press::LookUp(_) | Press::ToFolders)
}

fn opens_a_window(wants: &[Wants]) -> bool {
    wants.iter().any(|want| matches!(want, Wants::OpenSheet(_)))
}

/// Whether `sent` asks for the document of a show that was picked.
fn is_for_a_show(sent: &Sent) -> bool {
    let identity = if let Request::Review { with, .. } = &sent.request { with.identity } else { None };
    identity.is_some_and(|identity| identity.kind == TmdbKind::Tv)
}

/// Whether `step` is a later line of the list than the one where `page` is.
fn is_later(page: &ReviewPage, step: &Step) -> bool {
    let place = |is_it: &dyn Fn(&ListLine) -> bool| page.list.iter().position(is_it);
    place(&|line| line.step == *step) > place(&|line| line.now)
}

/// The document with something else on it.
fn changed(doc: &ReviewDoc, dice: &mut Dice) -> ReviewDoc {
    let mut doc = doc.clone();
    doc.stamp = Some(format!("stamp {}", dice.below(1_000)));
    for _ in 0..=dice.below(2) {
        let title = dice.below(doc.titles.len());
        match dice.below(10) {
            0 => doc.titles[title].missing_from_copy ^= true,
            1 => puts_another_file(&mut doc),
            2 if !doc.points.is_empty() => {
                let at = dice.below(doc.points.len());
                doc.points.remove(at);
            }
            3 => doc.points.extend(document("folders").points),
            4 => doc.folder = document("folders").folder,
            5 => {
                let mut items: Vec<_> = doc.titles.iter_mut().flat_map(|title| &mut title.items).collect();
                let item = dice.below(items.len());
                items[item].in_doubt ^= true;
            }
            6 => {
                let mut items: Vec<_> = doc.titles.iter_mut().flat_map(|title| &mut title.items).collect();
                let item = dice.below(items.len());
                items[item].answers.push("something_new".to_string());
                items[item].stands = "something_new".to_string();
            }
            7 => doc.titles[title].seconds = Some(600 + dice.below(9_000) as u32),
            // The movie's disc is a show's by now.
            8 => doc.tv = true,
            _ => doc.not_ripped = dice.below(3) as u32,
        }
    }
    doc
}

/// Another file has the place of the one in the way. Nothing else tells of it, the stamp neither.
fn puts_another_file(doc: &mut ReviewDoc) {
    let mut items = doc.titles.iter_mut().flat_map(|title| &mut title.items);
    if let Some(file) = items.find_map(|item| item.file.as_mut()) {
        file.bytes += 1;
    }
}

/// What the engine answers to `sent`. `doc` is its present document of the job. `is_calm`: nothing happened to the
/// disc, and nothing goes wrong.
fn answer(sent: &Sent, doc: &mut ReviewDoc, is_calm: bool, dice: &mut Dice) -> Result<Value, Refused> {
    if !is_calm && dice.one_in(6) {
        let places = [None, Some(IDENTITY_ID), Some(FOLDER_ID), Some("t01-00801 title"), Some("t02-00802"), Some("x")];
        // Those that end the conversation come more seldom.
        let ends = [RefusalCode::NotWaiting, RefusalCode::NoJob];
        let code = *dice.pick(RefusalCode::ALL);
        let code = if ends.contains(&code) && !dice.one_in(4) { RefusalCode::OutOfDate } else { code };
        return Err(refused(code, *dice.pick(&places)));
    }
    if !is_calm && dice.one_in(20) {
        return Ok(dice.pick(&[Value::Null, json!(7), json!({"results": [{}]}), json!({"bytes": "many"})]).clone());
    }
    match &sent.request {
        Request::Review { with, .. } => {
            if !is_calm && dice.one_in(2) {
                *doc = changed(doc, dice);
            } else if !is_calm && dice.one_in(4) {
                puts_another_file(doc);
            }
            // The engine counts it from the moment in which it is asked.
            doc.aside_until_unix = doc.aside_until_unix.map(|until| until + 1 + dice.below(9) as u64);
            match with.identity {
                // A show leads to the text window, which ends the conversation.
                Some(TmdbIdentity { kind, id }) if kind == TmdbKind::Movie || dice.one_in(3) => {
                    Ok(json!(ReviewDoc { tv: kind == TmdbKind::Tv, ..made_for(doc.clone(), kind, id) }))
                }
                _ => Ok(json!(doc)),
            }
        }
        Request::IdentitySearch { .. } => {
            let list = [found(900_007, "Kettles, Again"), found(900_001, KETTLES)];
            Ok(results(&list[dice.below(3)..]))
        }
        Request::DiscardPreview { .. } => Ok(preview(5_000_000_000)),
        _ => Ok(Value::Null),
    }
}

/// The user presses `press` on the page that is shown.
fn does(desk: &mut Desk, watcher: &mut Watcher, press: Press) {
    let (before, page) = (Before::of(desk), desk.number());
    watcher.steps.push(format!("{press:?}"));
    let wants = desk.press_on(page, press.clone());
    watcher.look(desk, &before, &Happened::Pressed { page, press }, &wants);
}

/// The engine answers the last request, which is one for the document.
fn hears(desk: &mut Desk, watcher: &mut Watcher, answer: Result<Value, Refused>) {
    let (before, sent) = (Before::of(desk), desk.last().clone());
    watcher.steps.push(format!("{} is answered", sent.kind));
    let wants = desk.answers(sent.id, answer.clone()).expect("it is a request of the page");
    watcher.look(desk, &before, &Happened::Answered { sent, answer, is_awaited: true }, &wants);
}

/// Both files are to be replaced, and nobody was asked yet whether they are sure. That comes seldom by chance.
fn replaces_both(desk: &mut Desk, watcher: &mut Watcher, doc: &ReviewDoc) {
    hears(desk, watcher, Ok(json!(doc)));
    let choose = |field: &str, word: &str| Press::Choose { field: field.to_string(), word: word.to_string() };
    let (one, two) = (file(1), file(2));
    while desk.step() != Step::LookItOver {
        for (field, word) in [(FOLDER_ID, "new"), (&*one, "keep_both"), (&*two, "keep_both"), (DAMAGE_ID, "use")] {
            if groups(&desk.asked()).any(|group| group.field == field) {
                does(desk, watcher, choose(field, word));
            }
        }
        does(desk, watcher, Press::Next);
    }
    let second = at_question(QuestionId::Collision(key(2)));
    for press in [Press::Open(second), choose(&two, "replace"), Press::Back, choose(&one, "replace")] {
        does(desk, watcher, press);
    }
}

/// Then a yes to both, up to the button that sends.
fn sends_both(desk: &mut Desk, watcher: &mut Watcher) {
    while desk.is_sure() || desk.step() != Step::LookItOver {
        let press = if desk.is_sure() { Press::Sure(true) } else { Press::Next };
        does(desk, watcher, press);
    }
    does(desk, watcher, Press::Send);
}

/// The last page opens before "The new one" has its yes, and another document comes before the press on it gets there
/// (RP-E48). That did not come once by chance. Gives the document that is there at last.
fn agrees_late(desk: &mut Desk, watcher: &mut Watcher, doc: &ReviewDoc) -> ReviewDoc {
    fn news(desk: &mut Desk, watcher: &mut Watcher, title: &str) {
        let before = Before::of(desk);
        watcher.steps.push(format!("news {title}"));
        let wants = desk.told(|job| job.title = Some(title.to_string()));
        watcher.look(desk, &before, &Happened::Other, &wants);
    }
    let choose = |field: String, word: &str| Press::Choose { field, word: word.to_string() };
    hears(desk, watcher, Ok(json!(doc)));
    for press in [choose(row(1), "feature"), Press::Next, choose(file(1), "replace"), Press::Back] {
        does(desk, watcher, press);
    }
    let mut doc = document("file-there");
    news(desk, watcher, "Kettles 1");
    hears(desk, watcher, Ok(json!(doc)));
    news(desk, watcher, "Kettles 2");
    hears(desk, watcher, Err(refused(RefusalCode::NotSaved, None)));
    does(desk, watcher, Press::Send);
    doc.titles[0].seconds = Some(7_921);
    hears(desk, watcher, Ok(json!(doc)));
    for press in [Press::Sure(true), Press::Send] {
        does(desk, watcher, press);
    }
    hears(desk, watcher, Ok(json!(doc)));
    doc
}

fn converse(name: &str, mut doc: ReviewDoc, seed: u64) -> Tally {
    // A test that fails shows it, so that this conversation can be gone through again.
    println!("{name}, seed {seed}");
    let mut dice = Dice(seed);
    let mut desk = Desk::with(std::slice::from_ref(&doc));
    desk.open(&doc);
    let steps = vec![format!("{name}, seed {seed}")];
    let on_its_way = Some((desk.last().id, false));
    let mut watcher = Watcher { steps, sent: 1, waits: true, on_its_way, ..Watcher::default() };
    watcher.sees(&desk);
    let mut open: Vec<u64> = desk.sent.iter().map(|sent| sent.id).collect();
    if name == TWO_FILES && seed % 2 == 0 {
        replaces_both(&mut desk, &mut watcher, &doc);
        open.clear();
        if seed % 4 == 0 {
            sends_both(&mut desk, &mut watcher);
            open.push(desk.last().id);
        }
    }
    if name == LATE_YES {
        doc = agrees_late(&mut desk, &mut watcher, &doc);
        // The answers are on their way.
        open = vec![desk.last().id];
    }
    let (right, wrong) = ("https://www.themoviedb.org/movie/900005", "https://example.org/movie/1");
    let texts = ["", " ", "Extended Cut", "Final", right, right, wrong, "Kettles"];
    for _ in 0..STEPS {
        let before = Before::of(&desk);
        let count = desk.sent.len();
        let mut wants = Vec::new();
        let mut happened = Happened::Other;
        // Most of what the user does is made on the page that is shown, and some of it on an older one.
        let shown = before.page.as_ref().map_or(0, |page| page.number);
        let older: Vec<u64> = watcher.pages.keys().rev().take(4).copied().collect();
        let number = if !older.is_empty() && dice.one_in(8) { *dice.pick(&older) } else { shown };
        // The user often looks on while another document comes after the one that took an answer away.
        let looks_on = watcher.is_owed && before.is_live && !dice.one_in(6);
        // And the disc changes at times just before the answers are sent, with an engine that does not say how.
        let is_last = matches!(&before.page, Some(ReviewPage { body: Body::Last(_), .. }));
        let is_late = is_last && before.is_live && open.is_empty() && dice.one_in(5);
        // Answers that replace a file wait for a document. Often it comes at once.
        let is_look = watcher.last_look == LastLook::OnItsWay && open.len() == 1 && !dice.one_in(4);
        let choice = match (looks_on, is_late) {
            (true, _) => 6 * usize::from(open.is_empty()),
            (_, true) => 6,
            _ if is_look => 0,
            _ => dice.below(20),
        };
        let step = match choice {
            // The engine answers one of the requests, not always the first.
            0..=5 if before.is_live && !open.is_empty() => {
                let id = open.remove(dice.below(open.len()));
                let sent = desk.sent.iter().find(|sent| sent.id == id).unwrap().clone();
                // It is the same one half of the time, else they would hardly ever go out. Or it differs in one thing.
                let luck = if is_look { dice.below(6) } else { 5 };
                match luck {
                    3 => puts_another_file(&mut doc),
                    4 => doc.titles[0].seconds = Some(600 + dice.below(9_000) as u32),
                    _ => {}
                }
                let is_calm = luck < 5;
                let answer = match is_last && !is_calm && sent.kind == "review" && dice.one_in(2) {
                    true => Err(refused(RefusalCode::NotSaved, None)),
                    false => answer(&sent, &mut doc, is_calm, &mut dice),
                };
                let step = match &answer {
                    Ok(_) => format!("{} is answered", sent.kind),
                    Err(refused) => format!("{} is refused: {:?}", sent.kind, refused.code),
                };
                // The conversation waits for the last document that it asked for, if it is still the same one.
                let last = desk.sent.iter().rfind(|sent| sent.kind == "review").map(|sent| sent.id);
                let is_awaited = before.has_talk && last == Some(id);
                wants = desk.answers(id, answer.clone()).expect("it is a request of the page");
                happened = Happened::Answered { sent, answer, is_awaited };
                step
            }
            6 if before.is_live && !desk.jobs.is_empty() => {
                let change = dice.below(12);
                let title = format!("Kettles {}", dice.below(4));
                wants = desk.told(|job| match change {
                    0 => job.answered = true,
                    1 => job.state = State::Decided { approved: None },
                    2 => job.state = State::Discarded,
                    3 | 4 => job.review_reasons = vec![ReviewReason::ReadErrors],
                    5 | 6 => job.review_reasons.clear(),
                    7 | 8 => job.title = Some(title),
                    _ => job.updated_unix += 1,
                });
                format!("news {change}")
            }
            7 if before.is_live && dice.one_in(3) => {
                desk.lose();
                open.clear();
                "lost".to_string()
            }
            7 | 8 if !before.is_live => {
                // At times the engine does not list the job any more.
                let is_gone = dice.one_in(6);
                if is_gone {
                    desk.jobs.clear();
                }
                wants = desk.connect();
                format!("connected, and the job is {}", if is_gone { "gone" } else { "there" })
            }
            9 if before.page.is_some() && before.is_live && !desk.jobs.is_empty() && dice.one_in(3) => {
                assert!(desk.reviews.stays_open(JOB));
                happened = Happened::Opened;
                "a message about it".to_string()
            }
            9 => {
                happened = Happened::Ticked;
                let seconds = 1 + dice.below(4) as u64;
                wants = desk.wait(seconds);
                format!("{seconds} s")
            }
            10 | 11 => {
                let fields: Vec<String> = match before.page.as_ref().map(|page| &page.body) {
                    Some(Body::Question(asked)) => {
                        let texts = groups(asked).filter(|group| group.text.is_some()).map(|group| group.field.clone());
                        texts.chain(asked.search.iter().map(|_| SEARCH.to_string())).collect()
                    }
                    _ => vec![row(1), SEARCH.to_string()],
                };
                if fields.is_empty() {
                    "nothing".to_string()
                } else {
                    let (field, text) = (dice.pick(&fields).clone(), dice.pick(&texts).to_string());
                    desk.types_on(number, &field, &text);
                    let step = format!("{text:?} at {field}, on {number}");
                    happened = Happened::Typed { page: number, field, text };
                    step
                }
            }
            choice => match before.page.as_ref() {
                Some(page) => {
                    let mut presses = presses(page);
                    // A copy that is deleted ends the conversation, so that is wanted seldom, but for one whose movie
                    // is remembered, which comes seldom by itself.
                    let deletes = matches!(&page.body, Body::Sure(sure) if sure.yes == "Delete"
                        && !sure.said.iter().any(|said| said.starts_with(REMEMBERS)));
                    if !dice.one_in(5) {
                        presses.retain(|press| *press != Press::Delete && !(deletes && *press == Press::Sure(true)));
                    }
                    let late = [Press::Send, Press::Next, Press::Delete, Press::Sure(true), Press::Sure(false)];
                    let late = if is_last { &late[..1] } else { &late[..] };
                    let forward = [Press::Next, Press::Send, Press::Sure(true)];
                    let main: Vec<&Press> = presses.iter().filter(|press| forward.contains(press)).collect();
                    // The answers that cost something come more often than one in all that the page has.
                    let costs = |press: &&Press| {
                        let word = if let Press::Choose { word, .. } = press { word.as_str() } else { "" };
                        ["replace", "delete_and_remember"].contains(&word)
                    };
                    let costly: Vec<&Press> = presses.iter().filter(costs).collect();
                    // Something that may not be on the page: an old press that comes late, or one without a connection.
                    let is_old = (choice == 12 || !before.is_live) && dice.one_in(2);
                    let press = if is_old {
                        dice.pick(late).clone()
                    } else if !main.is_empty() && (page.offers(&Press::Again) || dice.one_in(3)) {
                        (*dice.pick(&main)).clone()
                    } else if !costly.is_empty() && dice.one_in(4) {
                        (*dice.pick(&costly)).clone()
                    } else {
                        dice.pick(&presses).clone()
                    };
                    // The app drops what the page does not offer. Now and then it comes through all the same.
                    if page.offers(&press) || (is_old && dice.one_in(2)) {
                        wants = desk.press_on(number, press.clone());
                        let step = match &press {
                            Press::Choose { field, word } => format!("{word} at {field}, on {number} of {shown}"),
                            other => format!("{other:?}, on {number} of {shown}"),
                        };
                        happened = Happened::Pressed { page: number, press };
                        step
                    } else {
                        format!("{press:?} is dropped")
                    }
                }
                None => {
                    // The user opens the page again, and the engine asks about the disc once more. If it was a show's
                    // at the end, it is a movie's again most of the time, or nothing else would come after that.
                    doc.tv &= dice.one_in(3);
                    desk.jobs = vec![held(&doc)];
                    happened = Happened::Opened;
                    wants = desk.open(&doc);
                    "open".to_string()
                }
            },
        };
        watcher.steps.push(step);
        open.extend(desk.sent[count..].iter().map(|sent| sent.id));
        watcher.look(&desk, &before, &happened, &wants);
    }
    watcher.tally
}

#[test]
fn nothing_goes_wrong_by_chance() {
    let mut all = [0; 11];
    // Those with a file in the way, and the one whose copy can be deleted and its movie remembered, have the most to
    // lose.
    let often = ["everything", "file-there", "copied-as-a-show"];
    let samples = FILES.iter().map(|(name, _)| (*name, document(name)));
    for (name, doc) in samples.chain([(TWO_FILES, two_files()), (LATE_YES, movie_and_file())]) {
        // Two yeses in a row, and a document after them that is the same one, come seldom.
        let runs = match name {
            TWO_FILES => 8 * RUNS,
            _ if often.contains(&name) => 4 * RUNS,
            _ => RUNS,
        };
        for run in 0..runs {
            let tally = converse(name, doc.clone(), run);
            let Tally { answers, replacements, deletions, remembered, texts, lost, late, .. } = tally;
            let Tally { ends, windows, unawaited, called_off, .. } = tally;
            let these = [answers, replacements, deletions, remembered, texts, lost, late];
            let these = these.into_iter().chain([ends, windows, unawaited, called_off]);
            all.iter_mut().zip(these).for_each(|(all, these)| *all += these);
        }
    }
    assert!(all.iter().all(|count| *count >= 10), "{all:?}");
}
