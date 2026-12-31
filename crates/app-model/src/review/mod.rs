//! The page on which the user answers the questions about a disc, as one plain value (the review page's design, parts 5
//! to 7; RP-R10): the list of the questions, what stands on the sign, what the question says, its answers and which of
//! them is chosen. Nothing is drawn here, and nothing here knows a window. The page is drawn again only when the value
//! differs from the last one.
//!
//! What an answer means and what counts without one is `core`'s to say (`review_flow::Flow`), and so are nearly all
//! sentences (`review_words`); the page's own words are in [`crate::words::review`]. Each kind of question has a file:
//! [`movie`], [`folder`], [`versions`], [`tracks`] for the sound and the subtitles, and [`file`] for a file in the way
//! and a damaged copy. A question of any other kind is shown as `core` describes it ([`plain`]). The end of the page,
//! and the second question before something is deleted or replaced, are in [`last`]. What happens when somebody presses
//! something, and what is asked of the engine, is in [`talk`], which also puts the page together. Where the focus goes
//! when the page changes is in [`focus`].
//!
//! The values here hold titles, paths and what somebody typed. None of them goes into a log.

mod file;
mod focus;
mod folder;
mod last;
mod movie;
#[cfg(any(test, feature = "samples"))]
pub mod rehearsal;
#[cfg(any(test, feature = "samples"))]
pub mod samples;
mod talk;
#[cfg(test)]
mod tests;
mod tracks;
mod versions;

use std::collections::{BTreeMap, BTreeSet};

use lazymkv_core::lookup::tmdb::TmdbIdentity;
use lazymkv_core::review_doc::{shown_text, DocTitle, IdentityCandidate, ReviewDoc, IDENTITY_ID};
use lazymkv_core::review_flow::{By, Choice, Does, Field, Flow, Missing, Question, WHOLE_ID};
use lazymkv_core::review_words::{self, Said};
use lazymkv_core::tracks::SubtitleRole;
use lazymkv_platform::video_path;

use crate::status::{with_a_large_letter, PressedDisc, SignText};
use crate::times::Clock;
use crate::words::{self, filled, review as text};

/// Which question a [`Step`] leads to.
pub use lazymkv_core::review_flow::QuestionId;

pub use focus::{FieldText, Goes, Lead};
pub use last::{Block, Lacks, Last, Row, Sure};
/// The field of the search, for [`Did::Typed`].
pub use movie::SEARCH;
pub use talk::{Banner, Did, Ended, NextDisc, Reviews, Wants};

/// Where the page is: at a question, or at its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Question(QuestionId),
    LookItOver,
}

/// The whole page.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewPage {
    /// The job that the page is about.
    pub job: String,
    /// Which page it is (RP-E1). No other one has it, of any disc, as long as the app runs. It changes with each step,
    /// with each second question and with a document that differs, and not with an answer or a text. What the user does
    /// carries it ([`Did`]), so that a press is only taken for the page that it was made on.
    pub number: u64,
    /// The questions, from the first one, and the end.
    pub list: Vec<ListLine>,
    pub sign: SignText,
    /// What a screen reader reads of the sign.
    pub reads: String,
    /// What happened since the last press, above the question.
    pub notice: Option<Notice>,
    pub body: Body,
    /// From the left.
    pub buttons: Vec<ReviewButton>,
}

impl ReviewPage {
    /// Whether the page has `press`, and it is on.
    ///
    /// The app asks this of a page made at that moment, before it takes a press: one that comes late, as after a lost
    /// connection or while the answers are on their way, is then for nothing that is there. [`Reviews::on`] looks at
    /// the number beside that, since the same button can stand on two pages.
    pub fn offers(&self, press: &Press) -> bool {
        let (asked, last) = match &self.body {
            Body::Question(asked) => (Some(asked), None),
            Body::Last(last) => (None, Some(last)),
            Body::Wait | Body::Sure(_) => (None, None),
        };
        let folded = asked.and_then(|asked| asked.folded.as_ref());
        let unfolded = folded.filter(|folded| folded.is_open).into_iter().flat_map(|folded| &folded.groups);
        let mut groups = asked.into_iter().flat_map(|asked| &asked.open).chain(unfolded);
        let lacks = last.and_then(|last| last.missing.as_ref());
        match press {
            // These leave the page, which is open to everybody at any time (RP-E2).
            Press::ToStatus | Press::Later => true,
            // "Change" too leads to a question of the list.
            Press::Open(step) => self.list.iter().any(|line| line.can_go && line.step == *step),
            Press::Choose { field, word } => {
                groups.any(|group| group.field == *field && group.answers.iter().any(|answer| answer.word == *word))
            }
            Press::LookUp(address) => {
                groups.flat_map(|group| &group.answers).any(|answer| answer.look_up.as_ref() == Some(address))
            }
            Press::Play { field, video } => {
                let plays = |play: &PlayLine| play.video == *video;
                groups.any(|group| group.field == *field && group.play.as_ref().is_some_and(plays))
            }
            Press::CopyPath { field, path } | Press::ShowFolder { field, path } => {
                let has_it = |play: &PlayLine| play.path.as_ref() == Some(path);
                groups.any(|group| group.field == *field && group.play.as_ref().is_some_and(has_it))
            }
            Press::Fold => folded.is_some(),
            // It asks the engine.
            Press::Search => self.sign.lit && asked.is_some_and(|asked| asked.search.is_some()),
            Press::ToFolders => lacks.is_some_and(|lacks| lacks.folders),
            Press::Again => self.notice.as_ref().is_some_and(|notice| notice.again),
            Press::Back | Press::Next | Press::Delete | Press::Sure(_) | Press::Send => {
                self.buttons.iter().any(|button| button.press == *press && !button.is_off)
            }
        }
    }
}

/// A line of the list of questions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListLine {
    pub step: Step,
    pub name: String,
    /// How far it is, in a word.
    pub under: &'static str,
    /// The page is here.
    pub now: bool,
    /// Everything it asks has an answer.
    pub done: bool,
    /// A press leads there. Not to the open one, nor to one that was not reached yet.
    pub can_go: bool,
}

/// What happened, in a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    /// With "Try again".
    pub again: bool,
}

/// What stands under the sign.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// The page has nothing to show yet: it waits for the engine, or `ReviewPage.notice` says why nothing came.
    Wait,
    Question(Asked),
    /// The end, where everything is looked over.
    Last(Last),
    /// Before something is deleted or replaced.
    Sure(Sure),
}

/// A question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// What lazymkv found and why it asks, under the sign.
    pub said: Vec<String>,
    /// What is asked, each with its answers.
    pub open: Vec<Group>,
    /// What can be answered too, and is folded away.
    pub folded: Option<Folded>,
    /// The search for a movie or show, under its list.
    pub search: Option<Search>,
    /// Under all of it.
    pub foot: Vec<String>,
    /// What is chosen, in a sentence.
    pub your_answer: String,
}

/// One thing that takes an answer of its own: the movie, the folder, a video, a track, a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// The field of the `Flow` that it answers. One of several damaged videos has its key here, since one answer goes
    /// for all of them.
    pub field: String,
    /// None where the sign says it.
    pub head: Option<String>,
    /// Its name for a screen reader.
    pub name: String,
    /// What is known about it.
    pub about: Vec<String>,
    /// The sentence that was the second one of `about` before the user's answers took it away. Nobody sees or hears it.
    /// It only holds its room, so that no answer moves away from under the mouse.
    pub room: Option<String>,
    /// Lines of its subtitles.
    pub lines: Vec<String>,
    pub play: Option<PlayLine>,
    /// Empty for a video that nothing can be answered about, where `about` says why, and for one of several damaged
    /// videos, whose answers stand under the last one.
    pub answers: Vec<AnswerLine>,
    /// A field that belongs to the chosen answer.
    pub text: Option<TextLine>,
    /// Why the answer is not taken, or that one is missing.
    pub problem: Option<String>,
}

/// An answer to pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnswerLine {
    /// What `Flow::answer` takes for it, or the start of that ([`versions::version_word`]).
    pub word: String,
    pub head: String,
    pub more: Option<String>,
    /// lazymkv proposes it. The mark stays when another one is chosen.
    pub guess: bool,
    pub chosen: bool,
    /// The address of its page in the browser.
    pub look_up: Option<String>,
    /// What a screen reader says for the button that opens that address.
    pub look_up_reads: Option<String>,
}

/// A text field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextLine {
    pub label: &'static str,
    pub text: String,
    /// Texts that can be picked in place of typing.
    pub usual: &'static [&'static str],
}

/// The search for a movie or show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// Above it. It speaks of the list only where there is one.
    pub heading: &'static str,
    pub text: String,
    /// What came of it, where that is no list.
    pub said: Option<String>,
    /// It is on its way, and "Search" does nothing. With another text in the field it searches for that.
    pub waits: bool,
}

/// Groups that are folded away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folded {
    pub name: String,
    pub is_open: bool,
    pub groups: Vec<Group>,
}

/// The button that plays a video, and what stands under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayLine {
    /// The video's key, which [`Press::Play`] takes with the field of the group. It is never shown.
    pub video: String,
    pub label: String,
    /// Where the player lists the track that this is about.
    pub place: Option<String>,
    /// Where the file is, after the first press here.
    pub path: Option<String>,
    /// Windows did not open it at the last try, nor its folder. So nothing may say that a player asks for something, or
    /// that the file is there.
    pub failed: bool,
    /// That path was just copied, with the button here.
    pub copied: bool,
}

/// A button under the question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewButton {
    pub label: &'static str,
    pub press: Press,
    /// The one that goes on.
    pub main: bool,
    /// It was pressed, and its answer is on its way.
    pub waits: bool,
    pub is_off: bool,
}

/// What can be pressed on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    ToStatus,
    /// A line of the list, or "Change" on the last page.
    Open(Step),
    /// An answer.
    Choose { field: String, word: String },
    /// Folds the other tracks open or away.
    Fold,
    Search,
    /// Opens this address in the browser.
    LookUp(String),
    Back,
    Next,
    Later,
    Delete,
    /// The second question: true for the button that does it.
    Sure(bool),
    Send,
    /// Plays the video with this key. `field` is the group's where it was pressed.
    Play { field: String, video: String },
    /// Copies this path. `field` is the group's where it was pressed, which says so then.
    CopyPath { field: String, path: String },
    /// Shows the file at this path in its folder. `field` is the group's where it was pressed.
    ShowFolder { field: String, path: String },
    /// Opens the folder step of the set-up.
    ToFolders,
    /// Asks the engine once more.
    Again,
}

/// What the page is made from.
pub(crate) struct View<'a> {
    flow: &'a Flow,
    /// What the status page calls the disc, for as long as nobody knows the movie.
    disc: &'a PressedDisc,
    at: &'a Step,
    /// What the last search brought. It takes the place of the document's list.
    found: Option<&'a [IdentityCandidate]>,
    /// The movie or show that was last picked from a search, which gives it its name also when a later search does not
    /// bring it.
    picked: Option<&'a IdentityCandidate>,
    /// What stands in the text fields and is not taken yet, by field; the search has [`movie::SEARCH`]. An entry for a
    /// video, also an empty one, means that "another version" is chosen there.
    typed: &'a BTreeMap<String, String>,
    /// Sentences by the field that they stand at.
    problems: &'a [(String, String)],
    /// The groups where Play was pressed, by their fields.
    played: &'a BTreeSet<String>,
    /// Those of them where the last try to open the file, or its folder, failed.
    not_opened: &'a BTreeSet<String>,
    /// The path that was just copied, after the field of the group where that was pressed.
    copied: Option<(&'a str, &'a str)>,
    /// The other tracks are folded open.
    unfolded: bool,
    /// The questions that were open once.
    reached: &'a [QuestionId],
    /// A search is on its way, and no other text was typed since.
    waits: bool,
    clock: &'a dyn Clock,
}

// ---- Around the question ----

/// The list of the questions, and the end.
pub(crate) fn list(view: &View) -> Vec<ListLine> {
    let questions = view.flow.questions();
    let missing = view.flow.missing();
    let lacking: Vec<&QuestionId> =
        missing.iter().filter_map(|missing| Some(&question_of(&questions, missing)?.id)).collect();
    let mut all_can_open = true;
    let mut lines: Vec<ListLine> = Vec::new();
    for question in &questions {
        let step = Step::Question(question.id.clone());
        let (now, done) = (step == *view.at, is_answered(view, question, &lacking));
        let can_open = done || view.reached.contains(&question.id);
        all_can_open &= can_open;
        let under = match (now, done) {
            (true, _) => text::UNDER_NOW,
            (false, true) => text::UNDER_ANSWERED,
            (false, false) => text::UNDER_NEXT,
        };
        lines.push(ListLine { step, name: name_of(view, question), under, now, done, can_go: can_open && !now });
    }
    let now = *view.at == Step::LookItOver;
    let under = if now { text::UNDER_NOW } else { text::UNDER_LAST };
    let name = text::LOOK_IT_OVER.to_string();
    lines.push(ListLine { step: Step::LookItOver, name, under, now, done: false, can_go: all_can_open && !now });
    lines
}

/// The video that `question` is about, in the words of a sentence. None where the disc has only one, as in `core`'s
/// sentences, and for a question about the whole disc or its copy.
fn video_of(view: &View, question: &Question) -> Option<String> {
    let (QuestionId::Sound(key) | QuestionId::Subtitles(key) | QuestionId::Collision(key)) = &question.id else {
        return None;
    };
    has_several(view).then(|| video_within(view, key))
}

/// Whether the disc has several videos, so that the page names the one that it speaks of.
fn has_several(view: &View) -> bool {
    view.flow.doc().titles.len() > 1
}

/// The name of `question` in the list.
fn name_of(view: &View, question: &Question) -> String {
    let of = |name: &str, of_a_video: &str| match video_of(view, question) {
        None => name.to_string(),
        Some(video) => filled(of_a_video, &[("video", &video)]),
    };
    match &question.id {
        QuestionId::Identity => text::LIST_MOVIE.to_string(),
        QuestionId::Folder => text::LIST_FOLDER.to_string(),
        QuestionId::Titles if question.fields.iter().any(|field| field.id == WHOLE_ID) => text::LIST_WHOLE.to_string(),
        QuestionId::Titles => text::LIST_VERSION.to_string(),
        QuestionId::Sound(_) => of(text::LIST_SOUND, text::LIST_SOUND_OF),
        QuestionId::Subtitles(_) => of(text::LIST_SUBTITLES, text::LIST_SUBTITLES_OF),
        QuestionId::Collision(_) => of(text::LIST_FILE, text::LIST_FILE_OF),
        QuestionId::Damage => text::LIST_DAMAGE.to_string(),
        QuestionId::Episodes => review_words::asks(view.flow, question),
    }
}

/// The question among `questions` that something missing belongs to. None for what no answer on this page helps with,
/// as a library folder that is not set, and for a question that is not among them.
pub(crate) fn question_of<'a>(questions: &'a [Question], missing: &Missing) -> Option<&'a Question> {
    let is_it = |question: &&Question| match (missing, &question.id) {
        (Missing::Identity, QuestionId::Identity) | (Missing::Folder, QuestionId::Folder) => true,
        (Missing::Season | Missing::Episodes(_), QuestionId::Episodes) => true,
        // A show's sheet asks for the videos and their episodes in one.
        (Missing::Video | Missing::SameName(_), QuestionId::Titles | QuestionId::Episodes) => true,
        // Not by the key in the ID: of videos that are asked about as one it has only the first one's.
        (Missing::FileInTheWay(key), QuestionId::Collision(_)) | (Missing::OwnSound(key), QuestionId::Sound(_)) => {
            question.titles.contains(key)
        }
        (Missing::Choice(id), _) => question.fields.iter().any(|field| field.id == *id),
        _ => false,
    };
    questions.iter().find(is_it)
}

/// Whether the answers of `question` would be taken as they are: nothing of it is among what `core` misses
/// (`lacking`), no version is chosen whose name is not taken yet, and nothing is left open. A field has an answer, or
/// is a video that takes none, or can stay open, which is `core`'s to say. The movie takes an answer also where there
/// is none to pick from. A question that needs no answer at all has it once the page was there.
fn is_answered(view: &View, question: &Question, lacking: &[&QuestionId]) -> bool {
    let is_untaken = |field: &Field| typed_version(view, field).is_some_and(|word| given(field) != Some(word.as_str()));
    if lacking.contains(&&question.id) || question.fields.iter().any(is_untaken) {
        return false;
    }
    let was_there = view.reached.contains(&question.id);
    let has_answer = |field: &Field| given(field).is_some();
    let takes_none = |field: &Field| field.choices.is_empty() && title_with(view.flow.doc(), &field.id).is_some();
    let can_stay_open = |field: &Field| field.proposed.is_none() && view.flow.clone().accept(&field.id).is_ok();
    let is_settled = |field: &Field| has_answer(field) || takes_none(field) || can_stay_open(field);
    question.fields.iter().all(is_settled) && (was_there || question.fields.iter().any(has_answer))
}

/// The three lines of the sign. `lit`: the app is connected to a running engine. A question about one of several videos
/// names it, since another one can have the same question.
pub(crate) fn sign(view: &View, lit: bool) -> SignText {
    let called = known_as(view).unwrap_or_else(|| at_the_start(&view.disc.title));
    let (small, title) = match current(view) {
        Some((number, all, question)) => {
            let (number, all, video) = (number.to_string(), all.to_string(), video_of(view, &question));
            let small = if video.is_some() { text::SIGN_SMALL_OF } else { text::SIGN_SMALL };
            let video = video.unwrap_or_default();
            let places = [("title", called.as_str()), ("video", &video), ("number", &number), ("all", &all)];
            (filled(small, &places), review_words::asks(view.flow, &question))
        }
        None => (called, text::LOOK_IT_OVER.to_string()),
    };
    SignText { small, title, line: String::new(), lit }
}

/// What a screen reader reads of the sign.
pub(crate) fn reads(view: &View) -> String {
    let Some((number, all, question)) = current(view) else { return text::LOOK_IT_OVER.to_string() };
    let (asks, video) = (review_words::asks(view.flow, &question), video_of(view, &question));
    let reads = if video.is_some() { text::SIGN_READS_OF } else { text::SIGN_READS };
    let (number, all, video) = (number.to_string(), all.to_string(), video.unwrap_or_default());
    filled(reads, &[("number", number.as_str()), ("all", &all), ("video", &video), ("question", &asks)])
}

/// The question that the page is at, its place among all of them from 1, and how many there are. None at the end, and
/// for a question that is gone.
fn current(view: &View) -> Option<(usize, usize, Question)> {
    let Step::Question(id) = view.at else { return None };
    let questions = view.flow.questions();
    let (all, place) = (questions.len(), questions.iter().position(|question| question.id == *id)?);
    questions.into_iter().nth(place).map(|question| (place + 1, all, question))
}

/// What the status page calls a disc without a title begins with a small letter, since it stands within sentences
/// (`status::disc_of`). The title of a movie stays as it is.
fn at_the_start(called: &str) -> String {
    match called.chars().next() {
        Some(first) if called.starts_with("the disc ") || called == words::ASK_YOUR_DISC => {
            first.to_uppercase().chain(called.chars().skip(1)).collect()
        }
        _ => called.to_string(),
    }
}

// ---- The movie or show ----

/// A movie or show by its name.
struct Named {
    title: String,
    year: Option<i32>,
}

/// The title of the movie or show, once the document or an answer says which one it is (RP-R25).
fn known_as(view: &View) -> Option<String> {
    Some(named(view, known(view)?)?.title)
}

/// The movie or show, once the document or an answer says which one it is. While that is asked and has no answer
/// nobody knows it, also where lazymkv has a guess.
fn known(view: &View) -> Option<TmdbIdentity> {
    let is_asked = view.flow.questions().iter().any(|question| question.id == QuestionId::Identity && question.open);
    if is_asked && view.flow.given(IDENTITY_ID).is_none() {
        return None;
    }
    view.flow.identity()
}

/// The name of `identity`: from the last search, the search that it was picked from, the document's list, the movie
/// that the document was made for, or the job's own. None for one that only its address told of, before its document is
/// there.
fn named(view: &View, identity: TmdbIdentity) -> Option<Named> {
    let doc = view.flow.doc();
    let listed = view.found.unwrap_or_default().iter().chain(view.picked).chain(&doc.identity.candidates);
    let listed = listed.filter(|each| TmdbIdentity { kind: each.kind, id: each.id } == identity);
    let listed = listed.map(|each| (Some(&each.title), each.year));
    let built = doc.built_for.iter().filter(|built| built.identity == Some(identity));
    let built = built.map(|built| (built.title.as_ref(), built.year));
    let own = Some(&doc.identity).filter(|own| own.tmdb == Some(identity)).map(|own| (own.title.as_ref(), own.year));
    let mut names = listed.chain(built).chain(own).filter_map(|(title, year)| {
        let title = shown_text(title?).trim().to_string();
        (!title.is_empty()).then_some(Named { title, year })
    });
    names.next()
}

// ---- The question ----

/// What `question` shows.
pub(crate) fn question(view: &View, question: &Question) -> Asked {
    let question = &with_known_answers(question);
    match &question.id {
        QuestionId::Identity => movie::asked(view, question),
        QuestionId::Folder => folder::asked(view, question),
        QuestionId::Titles => versions::asked(view, question),
        QuestionId::Sound(_) | QuestionId::Subtitles(_) => tracks::asked(view, question),
        QuestionId::Collision(_) => file::in_the_way(view, question),
        QuestionId::Damage => file::damaged(view, question),
        QuestionId::Episodes => plain(view, question),
    }
}

/// `question` without the answers of a newer engine. `core` takes a word that it does not know for a kind of answer
/// that it does know: a video's for an episode's number, a track's for further subtitles, a file's for "Both.". This
/// page has no words for such an answer, and on a movie's disc no video is an episode.
fn with_known_answers(question: &Question) -> Question {
    let is_known = |choice: &Choice| match choice.does {
        Does::Episode => question.id == QuestionId::Episodes,
        Does::KeepFurther => {
            [SubtitleRole::Special, SubtitleRole::Further].iter().any(|role| role.as_str() == choice.word)
        }
        Does::Both => choice.word == "keep_both",
        _ => true,
    };
    let mut known = question.clone();
    known.fields.iter_mut().for_each(|field| field.choices.retain(is_known));
    known
}

/// A question of a kind that has no file of its own: a group for each field, with what `core` says of its answers.
fn plain(view: &View, question: &Question) -> Asked {
    let says = |field: &Field| {
        let choice = chosen(view, field)?.choice?;
        Some(review_words::choice(view.flow, field, choice).head)
    };
    Asked {
        said: under_the_sign(&review_words::says(view.flow, question), &[]),
        open: question.fields.iter().map(|field| group(view, question, field)).collect(),
        folded: None,
        search: None,
        foot: Vec::new(),
        your_answer: your_answer(question.fields.iter().filter_map(says).collect()),
    }
}

/// The group of `field` with its answers. The sign says what is asked, so it has no head.
fn group(view: &View, question: &Question, field: &Field) -> Group {
    Group {
        field: field.id.clone(),
        head: None,
        name: review_words::asks(view.flow, question),
        about: Vec::new(),
        room: None,
        lines: Vec::new(),
        play: None,
        answers: answers(view, field),
        text: None,
        problem: problem(view, &field.id),
    }
}

/// The answers of `field`, as `core` offers them.
fn answers(view: &View, field: &Field) -> Vec<AnswerLine> {
    let chosen = chosen(view, field).and_then(|chosen| chosen.choice);
    let proposed = proposed(field).and_then(|word| choice_of(field, word));
    let line = |choice: &Choice| {
        let words = review_words::choice(view.flow, field, choice);
        AnswerLine {
            word: choice.word.clone(),
            head: words.head,
            more: words.more,
            guess: proposed == Some(choice),
            chosen: chosen == Some(choice),
            look_up: None,
            look_up_reads: None,
        }
    };
    field.choices.iter().map(line).collect()
}

/// What is chosen at a field.
struct Chosen<'a> {
    /// The answer for the `Flow`.
    word: String,
    /// The choice that it is of. None for one that the field does not list, as a movie that a search found.
    choice: Option<&'a Choice>,
}

/// What is chosen at `field`: the version whose name is being typed, else the answer, else what is proposed. Next would
/// take the same.
fn chosen<'a>(view: &View, field: &'a Field) -> Option<Chosen<'a>> {
    let typed = typed_version(view, field);
    let word = typed.or_else(|| given(field).or_else(|| proposed(field)).map(str::to_string))?;
    let choice = choice_of(field, &word);
    Some(Chosen { word, choice })
}

/// What the chosen answer of `field` does.
fn does(view: &View, field: &Field) -> Option<Does> {
    Some(chosen(view, field)?.choice?.does)
}

/// The version whose name is being typed at `field`, as an answer for the `Flow`.
fn typed_version(view: &View, field: &Field) -> Option<String> {
    view.typed.get(&field.id).and_then(|name| versions::with_name(field, name))
}

/// The answer that `field` has. Where the user has to choose, one that was only passed is none.
fn given(field: &Field) -> Option<&str> {
    let given = field.given.as_ref().filter(|given| !(field.must_choose && given.by == By::Proposal))?;
    Some(&given.word)
}

/// lazymkv's guess for `field`. What may be bad is no guess (RC-4).
fn proposed(field: &Field) -> Option<&str> {
    field.proposed.as_deref().filter(|_| !field.must_choose)
}

/// The choice of `field` that `word` is of. A version has its name behind the choice's word.
fn choice_of<'a>(field: &'a Field, word: &str) -> Option<&'a Choice> {
    let is_it = |choice: &&Choice| {
        choice.word == word || (choice.does == Does::Version && versions::name_in(choice, word).is_some())
    };
    field.choices.iter().find(is_it)
}

/// The sentence that stands at `field`.
fn problem(view: &View, field: &str) -> Option<String> {
    view.problems.iter().find(|(at, _)| at == field).map(|(_, sentence)| sentence.clone())
}

/// What stands under the sign: each sentence that is about no video, and one about a video that has no row in `rows`.
fn under_the_sign(said: &[Said], rows: &[&str]) -> Vec<String> {
    let has_a_row = |said: &Said| said.title.as_deref().is_some_and(|key| rows.contains(&key));
    let mut above: Vec<String> = Vec::new();
    for said in said.iter().filter(|said| !has_a_row(said)) {
        if !above.contains(&said.text) {
            above.push(said.text.clone());
        }
    }
    above
}

/// The line with the answer. `sentences` begin with a small letter, as they stand after "Your answer:"; a second one
/// begins anew, but the program's name has a small letter everywhere.
fn your_answer(sentences: Vec<String>) -> String {
    let mut sentences = sentences.into_iter();
    let Some(mut answer) = sentences.next() else { return text::NOTHING_CHOSEN.to_string() };
    for sentence in sentences {
        answer.push(' ');
        match sentence.starts_with(words::NAME) {
            true => answer.push_str(&sentence),
            false => answer.push_str(&with_a_large_letter(&sentence)),
        }
    }
    filled(text::YOUR_ANSWER, &[("answer", &answer)])
}

// ---- A video ----

/// The video `key` within a sentence: "video 2".
fn video_within(view: &View, key: &str) -> String {
    review_words::video(view.flow.doc(), key).to_lowercase()
}

/// The head of `title`: "Video 2, 2 h 12 min", or without a length where nobody knows it.
fn video_with_length(view: &View, title: &DocTitle) -> String {
    let video = review_words::video(view.flow.doc(), &title.key);
    match title.seconds {
        Some(seconds) => filled(text::VIDEO, &[("video", &video), ("length", &review_words::length(seconds))]),
        None => video,
    }
}

/// The video that has the item `id`.
fn title_with<'a>(doc: &'a ReviewDoc, id: &str) -> Option<&'a DocTitle> {
    doc.titles.iter().find(|title| title.items.iter().any(|item| item.id == id))
}

/// The path of the file of `title`; None where the document has no file of it, or one that is not opened (RP-R21).
/// While a copy of the whole disc waits, the engine takes the path from the disc's own list of files, so a video that
/// the copy lacks can have one too. In every other case the path is that of the .mkv in the video's own folder.
fn path_of(title: &DocTitle) -> Option<String> {
    if title.missing_from_copy || title.not_extracted {
        return None;
    }
    video_path(title.staged_path.as_deref()?)
}

/// The button that plays `title` in the group of `field`; None for a video without a path. Once it was pressed there
/// the path stands under it, and not at the other groups of the same video. The same goes for what says that it was
/// copied.
fn play(view: &View, title: &DocTitle, field: &str) -> Option<PlayLine> {
    let path = path_of(title)?;
    let label = match view.flow.doc().titles.len() {
        1 => text::PLAY_MOVIE.to_string(),
        _ => filled(text::PLAY_VIDEO, &[("video", &video_within(view, &title.key))]),
    };
    let copied = view.copied == Some((field, path.as_str()));
    let path = Some(path).filter(|_| view.played.contains(field));
    let (video, failed) = (title.key.clone(), view.not_opened.contains(field));
    Some(PlayLine { video, label, place: None, copied: copied && path.is_some(), path, failed })
}
