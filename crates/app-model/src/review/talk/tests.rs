//! Tests of the conversation. The samples are the engine's answers, and each request is read as the engine reads it.
//! What the engine does by itself, and what can go wrong, is in `engine.rs`; a file in the way that is another one now
//! is in `files.rs`; which page a press was made on is in `pages.rs`; what goes at random is in `random.rs`.

mod engine;
mod files;
mod pages;
mod random;

use lazymkv_core::ipc::{parse_request, Envelope, Request, PROTOCOL_VERSION};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review_doc::{IdentityCandidate, Item, PointKind, ReviewDoc, ReviewWith, FOLDER_ID, IDENTITY_ID};
use lazymkv_core::review_facts::Fact;
use lazymkv_core::review_flow::{By, QuestionId, COPIED_ID, DAMAGE_ID, WHOLE_ID};
use lazymkv_core::review_words;
use lazymkv_platform::TaskState;
use serde_json::{json, Value};

use super::*;
use crate::review::movie::SEARCH;
use crate::review::samples::{called, document, held, FILES};
use crate::review::{AnswerLine, Asked, Body, Group, Last, PlayLine, ReviewButton, Sure};
use crate::samples::{at, SampleClock};

/// The job of every sample.
const JOB: &str = "job-1";
const KETTLES: &str = "Seven Quiet Kettles";
const BUSY: &str = "lazymkv is busy at the moment.";

/// A request, as the engine reads it.
#[derive(Clone)]
struct Sent {
    id: u64,
    kind: &'static str,
    request: Request,
    payload: Value,
}

/// The page with everything around it: the tests are the engine, the window, the clock and the user.
struct Desk {
    reviews: Reviews,
    ids: Ids,
    /// What the engine lists.
    jobs: Vec<JobSummary>,
    link: Link,
    now: u64,
    sent: Vec<Sent>,
}

impl Desk {
    /// An app that is connected to an engine with a held job for each of `docs`. No page is open.
    fn with(docs: &[ReviewDoc]) -> Desk {
        let jobs = docs.iter().map(held).collect();
        Desk { reviews: Reviews::default(), ids: Ids::new(), jobs, link: Link::Live, now: at(20, 18), sent: Vec::new() }
    }

    /// The page of the sample `name`, with its document.
    fn opens(name: &str) -> Desk {
        Desk::of(document(name))
    }

    fn of(doc: ReviewDoc) -> Desk {
        let mut desk = Desk::with(std::slice::from_ref(&doc));
        assert_eq!(desk.open(&doc), []);
        assert_eq!(desk.kinds(), ["review"]);
        assert_eq!(desk.comes(&doc), []);
        desk
    }

    /// "Answer" for the disc of `doc`.
    fn open(&mut self, doc: &ReviewDoc) -> Vec<Wants> {
        let job = self.jobs.iter().find(|job| job.id == doc.job).expect("the engine lists it");
        let wants = self.reviews.open(job, called(doc), &mut self.ids);
        self.took(wants)
    }

    /// Keeps the requests among `wants`, each read as the engine reads it, and gives the rest.
    fn took(&mut self, wants: Vec<Wants>) -> Vec<Wants> {
        let mut others = Vec::new();
        for want in wants {
            let Wants::Send { id, kind, payload } = want else {
                others.push(want);
                continue;
            };
            let (v, kind_of_it) = (PROTOCOL_VERSION, kind.to_string());
            let line = Envelope { v, kind: kind_of_it, id: Some(id), payload: payload.clone() };
            let read = parse_request(&serde_json::to_string(&line).unwrap()).expect("the engine reads it");
            assert_eq!(read.0, Some(id));
            assert!(self.sent.iter().all(|sent| sent.id != id), "the number {id} is used twice");
            self.sent.push(Sent { id, kind, request: read.1, payload });
        }
        others
    }

    fn does(&mut self, did: Did) -> Vec<Wants> {
        let wants = self.reviews.on(did, &mut self.ids);
        self.took(wants)
    }

    /// The number of the page that is shown, 0 if none is.
    fn number(&self) -> u64 {
        self.reviews.page(&self.link, &SampleClock).map_or(0, |page| page.number)
    }

    fn press(&mut self, press: Press) -> Vec<Wants> {
        self.press_on(self.number(), press)
    }

    /// A press that was made on the page with the number `page`, and comes now.
    fn press_on(&mut self, page: u64, press: Press) -> Vec<Wants> {
        self.does(Did::Pressed { page, press })
    }

    fn choose(&mut self, field: &str, word: &str) {
        let press = Press::Choose { field: field.to_string(), word: word.to_string() };
        assert_eq!(self.press(press), []);
    }

    fn next(&mut self) {
        assert_eq!(self.press(Press::Next), []);
    }

    fn types(&mut self, field: &str, text: &str) {
        self.types_on(self.number(), field, text);
    }

    fn types_on(&mut self, page: u64, field: &str, text: &str) {
        assert_eq!(self.does(Did::Typed { page, field: field.to_string(), text: text.to_string() }), []);
    }

    /// The engine answers the request `id`.
    fn answers(&mut self, id: u64, result: Result<Value, Refused>) -> Option<Vec<Wants>> {
        let wants = self.reviews.answered(id, &result, self.now, &mut self.ids)?;
        Some(self.took(wants))
    }

    /// The engine answers the last request.
    fn comes(&mut self, result: &ReviewDoc) -> Vec<Wants> {
        self.ok(json!(result))
    }

    fn ok(&mut self, result: Value) -> Vec<Wants> {
        self.answers(self.last().id, Ok(result)).expect("it is its own request")
    }

    fn refuses(&mut self, code: RefusalCode, about: Option<&str>) -> Vec<Wants> {
        self.answers(self.last().id, Err(refused(code, about))).expect("it is its own request")
    }

    /// The job of the sample changes, and the engine tells of it.
    fn told(&mut self, change: impl FnOnce(&mut JobSummary)) -> Vec<Wants> {
        change(&mut self.jobs[0]);
        let wants = self.reviews.told(&self.jobs[0], &mut self.ids);
        self.took(wants)
    }

    fn lose(&mut self) {
        self.reviews.lost();
        self.link = Link::NotRunning { stopped: None, task: TaskState::Ready, reason: None };
    }

    fn connect(&mut self) -> Vec<Wants> {
        self.link = Link::Live;
        let jobs: Vec<&JobSummary> = self.jobs.iter().collect();
        let wants = self.reviews.connected(&jobs, &mut self.ids);
        self.took(wants)
    }

    /// `seconds` pass, with a tick in each.
    fn wait(&mut self, seconds: u64) -> Vec<Wants> {
        let mut others = Vec::new();
        for _ in 0..seconds {
            self.now += 1;
            let wants = self.reviews.tick(self.now, &mut self.ids);
            others.extend(self.took(wants));
        }
        others
    }

    // ---- What was sent, and what the page shows ----

    fn last(&self) -> &Sent {
        self.sent.last().expect("a request")
    }

    fn kinds(&self) -> Vec<&'static str> {
        self.sent.iter().map(|sent| sent.kind).collect()
    }

    /// The disc that is offered after that of `done`.
    fn next_after(&self, done: &str) -> Option<NextDisc> {
        self.reviews.next_disc(done, &self.jobs.iter().collect::<Vec<_>>())
    }

    fn page(&self) -> ReviewPage {
        self.reviews.page(&self.link, &SampleClock).expect("the page is open")
    }

    fn step(&self) -> Step {
        let page = self.page();
        page.list.into_iter().find(|line| line.now).expect("the page is somewhere").step
    }

    fn asked(&self) -> Asked {
        match self.page().body {
            Body::Question(asked) => asked,
            other => panic!("a question, not {other:?}"),
        }
    }

    fn end(&self) -> Last {
        match self.page().body {
            Body::Last(last) => last,
            other => panic!("the last page, not {other:?}"),
        }
    }

    fn sure(&self) -> Sure {
        match self.page().body {
            Body::Sure(sure) => sure,
            other => panic!("the second question, not {other:?}"),
        }
    }

    fn is_sure(&self) -> bool {
        matches!(self.page().body, Body::Sure(_))
    }

    fn group(&self, field: &str) -> Group {
        group(&self.asked(), field)
    }

    fn problem(&self, field: &str) -> Option<String> {
        self.group(field).problem
    }

    fn notice(&self) -> Option<String> {
        self.page().notice.map(|notice| notice.text)
    }

    fn button(&self, press: &Press) -> ReviewButton {
        let page = self.page();
        page.buttons.into_iter().find(|button| button.press == *press).unwrap_or_else(|| panic!("no button {press:?}"))
    }

    fn talk(&self) -> &Talk {
        &self.reviews.talks[JOB]
    }

    fn talk_mut(&mut self) -> &mut Talk {
        self.reviews.talks.get_mut(JOB).unwrap()
    }

    fn flow(&self) -> &Flow {
        self.talk().flow.as_ref().expect("the document is there")
    }

    fn given(&self, field: &str) -> Option<(&str, By)> {
        self.flow().given(field).map(|given| (given.word.as_str(), given.by))
    }

    // ---- Ways through the page ----

    /// Clicks each of `clicks` where it is asked, and Next until the last page. Gives the steps on the way.
    fn to_the_end(&mut self, clicks: &[(&str, &str)]) -> Vec<Step> {
        let mut steps = Vec::new();
        while self.step() != Step::LookItOver {
            steps.push(self.step());
            assert!(steps.len() < 40, "it goes round and round: {steps:?}");
            let asked = self.asked();
            for (field, word) in clicks {
                if groups(&asked).any(|group| group.field == *field) {
                    self.choose(field, word);
                }
            }
            self.next();
        }
        steps
    }

    /// Goes to the question `id` as if it had been reached before.
    fn jump(&mut self, id: &QuestionId) {
        let talk = self.talk_mut();
        talk.reached = talk.flow.as_ref().unwrap().questions().into_iter().map(|question| question.id).collect();
        self.stands(Step::Question(id.clone()));
    }

    /// The page is at `step`, without a way there.
    fn stands(&mut self, step: Step) {
        let talk = self.talk_mut();
        (talk.at, talk.is_another) = (step, true);
        self.wait(1);
    }
}

fn refused(code: RefusalCode, about: Option<&str>) -> Refused {
    let message = "job job-1: a sentence for lazymkvctl".to_string();
    Refused { message, code: Some(code), about: about.map(str::to_string) }
}

/// Every group on the page, the folded ones too.
fn groups(asked: &Asked) -> impl Iterator<Item = &Group> {
    asked.open.iter().chain(asked.folded.iter().flat_map(|folded| &folded.groups))
}

fn group(asked: &Asked, field: &str) -> Group {
    groups(asked).find(|group| group.field == field).unwrap_or_else(|| panic!("no group {field}")).clone()
}

fn chosen(group: &Group) -> Vec<&str> {
    group.answers.iter().filter(|answer| answer.chosen).map(|answer| answer.word.as_str()).collect()
}

fn key(number: u32) -> String {
    format!("t{number:02}-{:05}", 800 + number)
}

fn row(number: u32) -> String {
    format!("{} title", key(number))
}

fn file(number: u32) -> String {
    format!("{} collision", key(number))
}

fn at_question(id: QuestionId) -> Step {
    Step::Question(id)
}

/// `everything` with a file in the way of each of its two videos.
fn two_files() -> ReviewDoc {
    let mut doc = document("everything");
    let first = doc.titles[0].items.iter().find(|item| item.id == file(1)).unwrap().clone();
    let path = doc.titles[1].final_path.clone().unwrap();
    let second_path = Some(path.replace(".mkv", " 2.mkv"));
    let second = Item { id: file(2), title: 2, second_path, path: Some(path), ..first };
    doc.titles[1].items.push(second);
    let at = doc.points.iter().position(|point| point.kind == PointKind::Collision).unwrap();
    let mut point = doc.points[at].clone();
    (point.title_key, point.items) = (Some(key(2)), vec![file(2)]);
    point.facts = vec![Fact::Reason { reason: ReviewReason::PathCollision, title: Some(key(2)) }];
    doc.points.insert(at + 1, point);
    doc
}

/// `file-there`, on which it is asked first which video is the movie.
fn movie_and_file() -> ReviewDoc {
    let mut doc = document("file-there");
    let mut titles = document("versions").points.remove(0);
    titles.items.truncate(1);
    titles.facts.truncate(1);
    doc.points.insert(0, titles);
    doc
}

/// The sample `name`, on which it is asked too which movie the disc is.
fn asks_which_movie(name: &str) -> ReviewDoc {
    let mut doc = document(name);
    let ReviewDoc { mut points, identity, .. } = document("guessed");
    doc.points.insert(0, points.remove(0));
    doc.identity.candidates = identity.candidates;
    doc
}

/// The same document, asked for some seconds later.
fn a_moment_later(doc: &ReviewDoc) -> ReviewDoc {
    let aside_until_unix = doc.aside_until_unix.map(|until| until + 7);
    ReviewDoc { stamp: Some("another".to_string()), aside_until_unix, ..doc.clone() }
}

/// The sample `name` as another job's.
fn disc(name: &str, job: &str) -> ReviewDoc {
    ReviewDoc { job: job.to_string(), ..document(name) }
}

/// What the engine's list says of the document for another movie: it was made for that one.
fn made_for(mut doc: ReviewDoc, kind: TmdbKind, id: i64) -> ReviewDoc {
    let built = doc.built_for.get_or_insert_with(|| document("kettles").built_for.unwrap());
    built.identity = Some(TmdbIdentity { kind, id });
    built.another = true;
    (built.title, built.year) = (None, None);
    doc
}

fn found(id: i64, title: &str) -> IdentityCandidate {
    let title = title.to_string();
    IdentityCandidate { kind: TmdbKind::Movie, id, title, year: Some(1994), last_filed: false, by_label: false }
}

fn results(list: &[IdentityCandidate]) -> Value {
    json!({ "results": list })
}

fn left(text: &str) -> Vec<Wants> {
    vec![Wants::Leave(Some(Ended { job: JOB.to_string(), text: text.to_string() }))]
}

fn copies(field: &str, path: &str) -> Press {
    Press::CopyPath { field: field.to_string(), path: path.to_string() }
}

/// "Show it in its folder" at that field.
fn shows(field: &str, path: &str) -> Press {
    Press::ShowFolder { field: field.to_string(), path: path.to_string() }
}

/// What can be pressed on `page`, the button for "Try again" beside its notice too. A second question has no button for
/// "Answer later", and the page is left all the same.
fn presses(page: &ReviewPage) -> Vec<Press> {
    let mut all = vec![Press::ToStatus];
    all.extend(matches!(page.body, Body::Sure(_)).then_some(Press::Later));
    all.extend(page.notice.iter().filter(|notice| notice.again).map(|_| Press::Again));
    all.extend(page.list.iter().filter(|line| line.can_go).map(|line| Press::Open(line.step.clone())));
    all.extend(page.buttons.iter().filter(|button| !button.is_off).map(|button| button.press.clone()));
    match &page.body {
        Body::Question(asked) => {
            let folded = asked.folded.iter().filter(|folded| folded.is_open).flat_map(|folded| &folded.groups);
            for Group { field, play, answers, .. } in asked.open.iter().chain(folded) {
                for AnswerLine { word, look_up, .. } in answers {
                    all.push(Press::Choose { field: field.clone(), word: word.clone() });
                    all.extend(look_up.clone().map(Press::LookUp));
                }
                if let Some(PlayLine { video, path, .. }) = play {
                    all.push(Press::Play { field: field.clone(), video: video.clone() });
                    all.extend(path.iter().flat_map(|path| [copies(field, path), shows(field, path)]));
                }
            }
            all.extend(asked.folded.iter().map(|_| Press::Fold));
            // It asks the engine.
            all.extend(asked.search.iter().filter(|_| page.sign.lit).map(|_| Press::Search));
        }
        Body::Last(last) => {
            let rows = last.blocks.iter().flat_map(|block| &block.rows);
            all.extend(rows.filter_map(|row| row.change.clone()).map(Press::Open));
            let missing = last.missing.iter();
            all.extend(missing.clone().filter_map(|missing| missing.at.clone()).map(Press::Open));
            all.extend(missing.filter(|missing| missing.folders).map(|_| Press::ToFolders));
        }
        Body::Wait | Body::Sure(_) => {}
    }
    all
}

// ---- From the first question to the library ----

#[test]
fn a_movie_from_answer_to_the_library() {
    let mut desk = Desk::opens("everything");
    assert_eq!(desk.last().request, Request::Review { job: JOB.into(), all: false, with: ReviewWith::default() });
    let clicks = [(FOLDER_ID, "new"), (&*file(1), "keep_both"), (DAMAGE_ID, "use")];
    let steps = desk.to_the_end(&clicks);
    assert_eq!(steps.len(), 8);
    assert_eq!(desk.kinds(), ["review"]);
    let send = desk.button(&Press::Send);
    assert_eq!((send.label, send.main, send.waits, send.is_off), ("Put it in my library", true, false, false));

    // The same answers in a flow of their own.
    let mut flow = Flow::new(document("everything"));
    for step in &steps {
        let Step::Question(id) = step else { panic!("a question") };
        let question = flow.questions().into_iter().find(|question| question.id == *id).unwrap();
        for field in question.fields {
            match clicks.iter().find(|(clicked, _)| *clicked == field.id) {
                Some((_, word)) => flow.answer(&field.id, word, By::User).unwrap(),
                None => flow.accept(&field.id).unwrap(),
            }
        }
    }
    assert_eq!(desk.press(Press::Send), []);
    assert_eq!(desk.kinds(), ["review", "review_action"]);
    let Request::ReviewAction { job, action, named, stamp, .. } = &desk.last().request else { panic!("the answers") };
    assert_eq!((job.as_str(), action.as_str()), (JOB, "approve"));
    assert!(stamp.is_some() && *stamp == document("everything").stamp);
    // What was clicked is the user's own word, and what Next took is not.
    assert_eq!(named.keys().map(String::as_str).collect::<Vec<_>>(), [FOLDER_ID, &file(1)]);
    assert_eq!(desk.last().payload, flow.approval().unwrap());

    // The button waits, and nothing is sent a second time.
    let send = desk.button(&Press::Send);
    assert_eq!((send.label, send.waits, send.is_off), ("One moment", true, true));
    assert_eq!((desk.press(Press::Send), desk.kinds().len()), (vec![], 2));
    assert_eq!(desk.ok(Value::Null), left("Thank you. lazymkv goes on with Seven Quiet Kettles."));
    assert_eq!(desk.reviews.page(&Link::Live, &SampleClock), None);
}

/// Whatever is pressed on a question, and whatever comes after it, the engine is only asked something.
#[test]
fn nothing_is_sent_before_the_last_page() {
    let mut pressed = 0;
    for (name, _) in FILES.iter().filter(|(name, _)| *name != "a-show") {
        for question in Flow::new(document(name)).questions() {
            let opened = || {
                let mut desk = Desk::opens(name);
                desk.jump(&question.id);
                if desk.page().offers(&Press::Fold) {
                    desk.press(Press::Fold);
                }
                desk
            };
            let page = opened().page();
            for press in presses(&page) {
                let mut desk = opened();
                desk.types(SEARCH, "Kettles");
                for press in [press, Press::Next, Press::Back, Press::Next] {
                    // One that leaves the page for the text window has nothing more to press.
                    desk.press(press);
                }
                let only_asks = ["review", "identity_search", "discard_preview"];
                assert!(desk.kinds().iter().all(|kind| only_asks.contains(kind)), "{name}: {:?}", desk.kinds());
                pressed += 1;
            }
        }
    }
    assert!(pressed > 300, "{pressed}");
}

// ---- The gate ----

#[test]
fn next_does_not_take_what_may_be_bad() {
    let mut seen = BTreeSet::new();
    for (name, _) in FILES.iter().filter(|(name, _)| *name != "a-show") {
        // The folder that has a file in the way.
        let mut flow = Flow::new(document(name));
        let _ = flow.answer(FOLDER_ID, "new", By::User);
        for question in flow.questions() {
            let risky: Vec<_> = question.fields.iter().filter(|field| field.must_choose).cloned().collect();
            if risky.is_empty() {
                continue;
            }
            let mut desk = Desk::opens(name);
            if flow.given(FOLDER_ID).is_some() {
                desk.choose(FOLDER_ID, "new");
            }
            desk.jump(&question.id);
            // The list leads to the end where every question was open once, as here.
            for way in [Press::Next, Press::Open(Step::LookItOver)] {
                assert_eq!(desk.press(way.clone()), []);
                assert_eq!(desk.step(), at_question(question.id.clone()), "{name}: {way:?}");
                for field in &risky {
                    let sentence = desk.problem(&field.id);
                    let sentence = sentence.unwrap_or_else(|| panic!("{name}: nothing at {}", field.id));
                    assert!(sentence.ends_with('.'), "{sentence}");
                    assert_eq!(desk.given(&field.id), None, "{name}");
                    seen.insert(field.id.clone());
                }
            }
            // The other questions are not read about here.
            assert_eq!(desk.kinds(), ["review"], "{name}");
        }
    }
    let expected = [file(1), row(1), DAMAGE_ID.to_string(), WHOLE_ID.to_string()];
    assert_eq!(seen, BTreeSet::from(expected));
}

#[test]
fn a_name_for_a_version_is_taken_on_next() {
    let mut desk = Desk::opens("versions");
    let is_version = |desk: &Desk, number: u32| chosen(&desk.group(&row(number))) == ["cut"];
    // lazymkv proposes a version there and knows no name for it.
    desk.next();
    assert_eq!(desk.problem(&row(2)).as_deref(), Some("Give this version a name."));
    desk.choose(&row(2), "cut");
    assert!(is_version(&desk, 2));
    assert_eq!(desk.problem(&row(2)), None);
    desk.types(&row(2), &"Long ".repeat(60));
    // The same answer once more does not take the name away.
    desk.choose(&row(2), "cut");
    desk.types(&row(3), "Extended Cut");
    desk.next();
    let sentence = desk.problem(&row(2)).expect("a sentence");
    assert_eq!(Some(sentence), review_words::refusal(desk.flow().doc(), RefusalCode::VersionNeedsName, None));
    assert_eq!(desk.group(&row(2)).text.unwrap().text, "Long ".repeat(60));
    assert_eq!((desk.step(), desk.given(&row(2))), (at_question(QuestionId::Titles), None));

    // Twice the same: both videos have the sentence, since it names none.
    desk.types(&row(2), "Extended Cut");
    desk.next();
    let twice = Some("Two videos have the same name. Give each version its own.".to_string());
    assert_eq!((desk.problem(&row(2)), desk.problem(&row(3)), desk.problem(&row(1))), (twice.clone(), twice, None));
    assert_eq!(desk.step(), at_question(QuestionId::Titles));

    // The movie's own file has this name. The sentence is about the version, so it stands there.
    desk.types(&row(3), "Theatrical Cut 2");
    desk.next();
    let sentence = desk.problem(&row(3)).unwrap();
    assert!(sentence.starts_with("A version called \"Theatrical Cut 2\" gets the same file name"), "{sentence}");
    assert_eq!((desk.problem(&row(1)), desk.step()), (None, at_question(QuestionId::Titles)));

    desk.types(&row(3), "Harbour Cut");
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);
    assert_eq!(desk.given(&row(3)), Some(("cut Harbour Cut", By::User)));
    assert_eq!(desk.given(&row(2)), Some(("cut Extended Cut", By::User)));
    assert_eq!(desk.given(&row(1)), Some(("feature", By::Proposal)));
}

/// "Another version" was pressed, and no name typed. That is not the movie, whatever lazymkv proposed or the user said
/// before.
#[test]
fn another_version_without_a_name_is_not_the_movie() {
    let give_a_name = Some("Give this version a name.".to_string());
    for clicked_before in [false, true] {
        for way in [Press::Next, Press::Open(Step::LookItOver), Press::Send] {
            // Every question was reached, so that the list leads to the end.
            let mut desk = Desk::opens("unjudged");
            desk.next();
            assert_eq!(desk.press(Press::Back), []);
            assert_eq!(desk.step(), at_question(QuestionId::Titles));
            if clicked_before {
                desk.choose(&row(1), "feature");
            }
            desk.choose(&row(1), "cut");
            assert!(!desk.page().list[0].done);
            assert_eq!(desk.press(way.clone()), []);
            assert_eq!(desk.step(), at_question(QuestionId::Titles), "{way:?}");
            assert_eq!(desk.problem(&row(1)), give_a_name, "{way:?}");
            assert_eq!(desk.kinds(), ["review"]);
        }
    }
    // From another question the list does not lead past it either, and "Back" keeps what was typed.
    let mut desk = Desk::opens("everything");
    desk.to_the_end(&[(FOLDER_ID, "1"), (DAMAGE_ID, "use")]);
    desk.press(Press::Open(at_question(QuestionId::Titles)));
    desk.choose(&row(1), "cut");
    desk.types(&row(1), "  ");
    desk.press(Press::Back);
    assert_eq!((desk.step(), desk.page().list[1].done), (at_question(QuestionId::Folder), false));
    desk.press(Press::Open(Step::LookItOver));
    assert_eq!((desk.step(), desk.problem(&row(1))), (at_question(QuestionId::Titles), give_a_name));
    assert_eq!(desk.group(&row(1)).text.unwrap().text, "  ");
    // Another answer takes its place.
    desk.choose(&row(1), "feature");
    assert_eq!((desk.problem(&row(1)), desk.group(&row(1)).text), (None, None));
    desk.press(Press::Open(Step::LookItOver));
    assert_eq!(desk.step(), Step::LookItOver);
}

/// "Another version" is chosen in place of an answer that would delete the copy or replace a file. That one is not on
/// the page any more, so nobody is asked about it.
#[test]
fn an_answer_that_was_replaced_counts_nowhere() {
    let change = |desk: &mut Desk, to: QuestionId, field: &str, word: &str| {
        desk.press(Press::Open(at_question(to)));
        desk.choose(field, word);
    };
    // The file of video 1 stays, and video 2 was to be left out: then nothing is kept.
    for name in ["", "Harbour Cut"] {
        let mut desk = Desk::opens("everything");
        desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_old"), (DAMAGE_ID, "use")]);
        change(&mut desk, QuestionId::Titles, &row(2), "not_wanted");
        assert!(desk.flow().deletes());
        desk.choose(&row(2), "cut");
        desk.types(&row(2), name);
        assert_eq!(desk.given(&row(2)), None);
        desk.press(Press::Back);
        desk.next();
        assert!(!desk.is_sure(), "{name:?}");
        assert_eq!(desk.step(), at_question(QuestionId::Titles));
        assert_eq!((desk.group(&row(2)).text.unwrap().text.as_str(), desk.kinds()), (name, vec!["review"]));
    }
    // lazymkv's own guess was to leave the video out, and it is not chosen either.
    let mut doc = document("everything");
    doc.titles[1].items.iter_mut().find(|item| item.id == row(2)).unwrap().stands = "not_wanted".to_string();
    let mut desk = Desk::of(doc);
    desk.jump(&QuestionId::Titles);
    desk.choose(&row(2), "cut");
    desk.types(&row(2), "Harbour Cut");
    desk.talk_mut().flow.as_mut().unwrap().answer(&file(1), "keep_old", By::User).unwrap();
    desk.press(Press::Back);
    desk.choose(FOLDER_ID, "new");
    desk.next();
    assert!(!desk.is_sure());
    desk.press(Press::Open(Step::LookItOver));
    assert_eq!((desk.is_sure(), desk.given(&row(2))), (false, Some(("cut Harbour Cut", By::User))));

    // The file of video 2 was to be replaced. A version with another name does not go there.
    let mut desk = Desk::of(two_files());
    let clicks = [(FOLDER_ID, "new"), (&*file(1), "keep_both"), (&*file(2), "keep_both"), (DAMAGE_ID, "use")];
    desk.to_the_end(&clicks);
    change(&mut desk, QuestionId::Collision(key(2)), &file(2), "replace");
    change(&mut desk, QuestionId::Titles, &row(2), "cut");
    desk.types(&row(2), "Harbour Cut");
    desk.press(Press::Back);
    desk.next();
    assert!(!desk.is_sure());
    // The name that it had: now the file is in the way, and the question comes.
    desk.types(&row(2), "Extended Cut");
    desk.next();
    assert!(desk.is_sure());
}

#[test]
fn no_way_goes_around_the_second_question() {
    let collision = || at_question(QuestionId::Collision(key(1)));
    // Everything has an answer, and the file is in the way of the first video.
    let answered = || {
        let mut desk = Desk::opens("everything");
        desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
        desk
    };
    let change = |desk: &mut Desk, to: Step, field: &str, word: &str| {
        assert_eq!(desk.press(Press::Open(to.clone())), []);
        assert_eq!(desk.step(), to);
        desk.choose(field, word);
        assert!(!desk.is_sure());
    };
    let end = Press::Open(Step::LookItOver);
    let ways: [&[Press]; 5] = [
        &[Press::Next],
        &[Press::Open(at_question(QuestionId::Damage))],
        &[Press::Back, end.clone()],
        &[Press::Back, Press::Back, Press::Next],
        &[Press::Send],
    ];
    let replace = "Replace the file that is there?";
    for way in ways {
        let mut desk = answered();
        change(&mut desk, collision(), &file(1), "replace");
        way.iter().for_each(|press| assert_eq!(desk.press(press.clone()), []));
        assert_eq!(desk.sure().question, replace, "{way:?}");
        assert_eq!(desk.kinds(), ["review"], "{way:?}");
    }
    let delete = "Delete the copy of Seven Quiet Kettles?";
    for way in [&[Press::Next][..], &[Press::Back, end.clone()], &[Press::Send], std::slice::from_ref(&end)] {
        let mut desk = answered();
        change(&mut desk, at_question(QuestionId::Damage), DAMAGE_ID, "delete");
        way.iter().for_each(|press| assert_eq!(desk.press(press.clone()), []));
        assert_eq!(desk.sure().question, delete, "{way:?}");
        assert_eq!(desk.kinds(), ["review", "discard_preview"], "{way:?}");
    }

    // Yes. Then another answer, and the same one again: it asks again.
    let mut desk = answered();
    change(&mut desk, collision(), &file(1), "replace");
    desk.next();
    assert_eq!(desk.press(Press::Sure(true)), []);
    assert_eq!(desk.step(), Step::LookItOver);
    desk.press(Press::Open(collision()));
    desk.press(end.clone());
    assert_eq!(desk.step(), Step::LookItOver, "the same answer is not asked about twice");
    change(&mut desk, collision(), &file(1), "keep_both");
    desk.choose(&file(1), "replace");
    desk.press(end.clone());
    assert_eq!(desk.sure().question, replace);
    assert_eq!(desk.press(Press::Sure(true)), []);

    // "Change", an answer that sends the video elsewhere, and back: the file has no answer any more, so no yes either.
    change(&mut desk, at_question(QuestionId::Folder), FOLDER_ID, "1");
    desk.choose(FOLDER_ID, "new");
    desk.press(end.clone());
    assert_eq!((desk.step(), desk.end().missing.is_some()), (Step::LookItOver, true));
    assert_eq!((desk.press(Press::Send), desk.kinds()), (vec![], vec!["review"]));
    change(&mut desk, collision(), &file(1), "replace");
    desk.press(end.clone());
    assert_eq!(desk.sure().question, replace);
    assert_eq!(desk.press(Press::Sure(true)), []);

    // Another file is there now: the document drops the answer, and the yes goes with it.
    let mut doc = document("everything");
    doc.titles[0].items.iter_mut().find(|item| item.id == file(1)).unwrap().file.as_mut().unwrap().bytes += 1;
    desk.told(|job| job.updated_unix += 1);
    assert_eq!(desk.kinds(), ["review"], "only the time of the job is another one");
    desk.told(|job| job.review_reasons.clear());
    desk.comes(&doc);
    assert_eq!((desk.step(), desk.given(&file(1))), (collision(), None));
    desk.choose(&file(1), "replace");
    desk.next();
    assert_eq!(desk.sure().question, replace);
}

#[test]
fn no_way_goes_around_another_document() {
    let mut desk = Desk::opens("guessed");
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);
    desk.press(Press::Open(at_question(QuestionId::Identity)));
    desk.choose(IDENTITY_ID, "movie 900005");
    desk.press(Press::Open(Step::LookItOver));
    assert_eq!(desk.step(), at_question(QuestionId::Identity));
    assert_eq!(desk.kinds(), ["review", "review"]);
    let identity = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900_005 });
    let with = ReviewWith { identity, ..ReviewWith::default() };
    assert_eq!(desk.last().request, Request::Review { job: JOB.into(), all: false, with });
    // Nothing goes on before it is there.
    for press in [Press::Next, Press::Open(Step::LookItOver), Press::Send, Press::Delete] {
        assert_eq!(desk.press(press), []);
        assert_eq!((desk.step(), desk.kinds().len()), (at_question(QuestionId::Identity), 2));
    }
    let mut doc = made_for(document("guessed"), TmdbKind::Movie, 900_005);
    doc.points.clear();
    desk.comes(&doc);
    assert_eq!(desk.step(), Step::LookItOver);
}

#[test]
fn next_never_holds_somebody_for_another_question() {
    let mut desk = Desk::opens("too-short");
    desk.choose(WHOLE_ID, "another_movie");
    desk.next();
    assert_eq!(desk.step(), at_question(QuestionId::Identity));
    let names: Vec<String> = desk.page().list.into_iter().map(|line| line.name).collect();
    assert_eq!(names, ["Which movie?", "The whole movie?", "Look it over"]);

    // The job's own movie is not another one. That question is gone then, and the first one is open again.
    desk.press(Press::Open(at_question(QuestionId::Titles)));
    assert_eq!(desk.step(), at_question(QuestionId::Identity), "which movie it is has no answer yet");
    desk.choose(IDENTITY_ID, "movie 900001");
    assert_eq!(desk.given(WHOLE_ID), None);
    desk.next();
    assert_eq!(desk.step(), at_question(QuestionId::Titles));

    // Each way on takes what is shown as chosen, as Next does.
    let mut desk = Desk::opens("whole-copy");
    assert_eq!(chosen(&desk.group(&row(1))), ["feature"]);
    desk.press(Press::Open(Step::LookItOver));
    assert_eq!((desk.step(), desk.given(&row(1))), (Step::LookItOver, Some(("feature", By::Proposal))));
    assert!(!desk.button(&Press::Send).is_off);

    // No video of it takes an answer, so nobody is kept there.
    let mut doc = document("whole-copy");
    doc.titles.iter_mut().for_each(|title| title.missing_from_copy = true);
    let mut desk = Desk::of(doc);
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);
    assert!(desk.end().missing.is_some() && desk.button(&Press::Send).is_off);
}

// ---- Another movie ----

#[test]
fn another_movie_gets_its_own_document() {
    let mut desk = Desk::opens("unknown");
    desk.next();
    assert_eq!(desk.problem(IDENTITY_ID).as_deref(), Some("Pick a movie or show from the list, or search for it."));
    desk.choose(IDENTITY_ID, "movie 900001");
    assert_eq!(desk.kinds(), ["review"], "a click asks for nothing");
    desk.next();
    assert_eq!(desk.last().payload, json!({"job": JOB, "identity": {"kind": "movie", "id": 900_001}}));
    let next = desk.button(&Press::Next);
    assert_eq!((next.label, next.waits, next.is_off), ("One moment", true, true));
    assert!(!desk.button(&Press::Later).is_off);
    assert!(!desk.asked().search.unwrap().waits, "no search is on its way");

    // The movie is too long for the disc, which is read before the page goes on.
    desk.comes(&document("too-long"));
    assert_eq!(desk.step(), at_question(QuestionId::Identity));
    assert_eq!(desk.notice(), None);
    assert!(desk.asked().said.iter().any(|said| said.contains("2 h 59 min") || said.contains("longer")));
    assert_eq!(chosen(&desk.group(IDENTITY_ID)), ["movie 900001"]);
    desk.next();
    assert_eq!((desk.step(), desk.kinds().len()), (Step::LookItOver, 2));
}

#[test]
fn an_engine_that_makes_another_document_ends_the_asking() {
    // It does not say for what the document is made, or it is made for the old movie once more.
    let mut silent = document("unknown");
    silent.built_for = None;
    let old = document("guessed");
    for (name, doc, movie) in [("unknown", silent, "movie 900004"), ("guessed", old, "movie 900005")] {
        let mut desk = Desk::opens(name);
        desk.choose(IDENTITY_ID, movie);
        desk.next();
        desk.comes(&doc);
        assert_eq!((desk.kinds().len(), desk.given(IDENTITY_ID).unwrap().0), (2, movie), "{name}");
        // The page goes on, by itself or with the next press, and asks no more.
        if desk.step() != Step::LookItOver {
            desk.next();
        }
        assert_eq!((desk.step(), desk.kinds().len()), (Step::LookItOver, 2), "{name}");
        desk.press(Press::Back);
        desk.next();
        assert_eq!((desk.step(), desk.kinds().len()), (Step::LookItOver, 2), "{name}");
    }
}

#[test]
fn an_old_search_changes_nothing() {
    let mut desk = Desk::opens("unknown");
    desk.types(SEARCH, " Kettels ");
    desk.press(Press::Search);
    assert_eq!(desk.last().request, Request::IdentitySearch { job: JOB.into(), query: "Kettels".into() });
    let first = desk.last().id;
    assert!(desk.asked().search.unwrap().waits);
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    let second = desk.last().id;
    assert_eq!(desk.answers(second, Ok(results(&[found(900_007, "Kettles, Again")]))), Some(vec![]));
    let list = |desk: &Desk| -> Vec<String> {
        desk.group(IDENTITY_ID).answers.into_iter().map(|answer| answer.word).collect()
    };
    assert_eq!(list(&desk), ["movie 900007"]);
    assert_eq!(desk.answers(first, Ok(results(&[found(900_008, "Kettels")]))), Some(vec![]));
    assert_eq!(list(&desk), ["movie 900007"]);
    let search = desk.asked().search.unwrap();
    assert_eq!((search.text.as_str(), search.said, search.waits), ("Kettles", None, false));

    // The one that was picked keeps its name in the list of a later search.
    desk.choose(IDENTITY_ID, "movie 900007");
    desk.types(SEARCH, "Harbour");
    desk.press(Press::Search);
    desk.ok(results(&[found(900_009, "Winter at Tin Harbour")]));
    assert_eq!(list(&desk), ["movie 900007", "movie 900009"]);
    let answers = desk.group(IDENTITY_ID).answers;
    assert!(answers[0].head.contains("Kettles, Again") && answers[0].chosen, "{answers:?}");

    // A search that finds nothing leaves the list as it was, and so do one for nothing and one that nobody can read.
    desk.types(SEARCH, "Kxttles");
    desk.press(Press::Search);
    desk.ok(results(&[]));
    assert_eq!(desk.asked().search.unwrap().said.as_deref(), Some("TMDb found nothing for \"Kxttles\"."));
    assert_eq!(list(&desk), ["movie 900007", "movie 900009"]);
    let count = desk.kinds().len();
    desk.types(SEARCH, "  ");
    desk.press(Press::Search);
    assert_eq!(desk.asked().search.unwrap().said.as_deref(), Some("Type a name to search for."));
    assert_eq!((desk.kinds().len(), list(&desk).len()), (count, 2));
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    desk.ok(json!({"results": 7}));
    assert_eq!(list(&desk), ["movie 900007", "movie 900009"]);
}

/// Enter that comes twice, or is held, asks once. A search is dropped only for another one.
#[test]
fn what_is_searched_for_is_not_searched_for_again() {
    let mut desk = Desk::opens("unknown");
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    let first = desk.last().id;
    let goes_on = |desk: &Desk, count: usize, after: &str| {
        let search = desk.asked().search.unwrap();
        assert_eq!((search.said, search.waits, desk.kinds().len()), (None, true, count), "{after}");
    };
    goes_on(&desk, 2, "the first time");
    desk.press(Press::Search);
    goes_on(&desk, 2, "the same text");
    for typed in [" Kettles ", "", "  "] {
        desk.types(SEARCH, typed);
        desk.press(Press::Search);
        goes_on(&desk, 2, typed);
    }
    // An address is an answer and takes itself out of the field, so what comes after it is an empty text.
    desk.types(SEARCH, "https://www.themoviedb.org/movie/900011");
    for _ in 0..2 {
        desk.press(Press::Search);
        assert_eq!(desk.given(IDENTITY_ID), Some(("movie 900011", By::User)));
        assert_eq!(desk.asked().search.unwrap().text, "");
        goes_on(&desk, 2, "an address");
    }
    // The same while the engine is asked once more a little later.
    desk.refuses(RefusalCode::Busy, None);
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    goes_on(&desk, 2, "the engine was busy");
    desk.wait(3);
    goes_on(&desk, 3, "it is asked once more");
    let second = desk.last().id;
    assert_ne!(second, first);

    // Another text takes the place of the search that waits, whose answer counts no more. The button waits only for
    // what stands in the field.
    desk.types(SEARCH, "Harbour");
    assert!(!desk.asked().search.unwrap().waits);
    desk.press(Press::Search);
    goes_on(&desk, 4, "another text");
    assert_eq!(desk.last().request, Request::IdentitySearch { job: JOB.into(), query: "Harbour".into() });
    let third = desk.last().id;
    let before = desk.group(IDENTITY_ID);
    assert_eq!(desk.answers(second, Ok(results(&[found(900_007, "Kettles, Again")]))), Some(vec![]));
    assert_eq!(desk.group(IDENTITY_ID), before);
    assert_eq!(desk.answers(third, Ok(results(&[found(900_009, "Winter at Tin Harbour")]))), Some(vec![]));
    assert!(desk.group(IDENTITY_ID).answers.iter().any(|answer| answer.word == "movie 900009"));
    // When its answer is there, the same can be searched for again.
    assert!(!desk.asked().search.unwrap().waits);
    desk.press(Press::Search);
    goes_on(&desk, 5, "the same text, later");
}

#[test]
fn a_silent_tmdb_keeps_the_list() {
    let mut desk = Desk::opens("unknown");
    desk.choose(IDENTITY_ID, "movie 900004");
    let before = desk.group(IDENTITY_ID);
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    desk.refuses(RefusalCode::TmdbSilent, Some(IDENTITY_ID));
    let silent = Some("TMDb did not answer. Please try again in a moment.");
    assert_eq!(desk.asked().search.unwrap().said.as_deref(), silent);
    assert_eq!(desk.group(IDENTITY_ID), before);
    // The same for the document of another movie. The next press asks again.
    desk.next();
    desk.refuses(RefusalCode::TmdbSilent, Some(IDENTITY_ID));
    assert_eq!(desk.problem(IDENTITY_ID).as_deref(), silent);
    assert_eq!(chosen(&desk.group(IDENTITY_ID)), ["movie 900004"]);
    desk.next();
    assert_eq!(desk.kinds(), ["review", "identity_search", "review", "review"]);
}

/// Without a movie to pick from, what is refused about the movie stands at the search. It takes the place of what stood
/// there, and goes as that does.
#[test]
fn without_a_list_all_is_said_at_the_search() {
    let said = |desk: &Desk| (desk.asked().search.unwrap().said, desk.notice());
    let sentence = |text: &str| (Some(text.to_string()), None);
    let mut desk = Desk::opens("no-name");
    desk.types(SEARCH, "Paper Lighthouse");
    desk.press(Press::Search);
    desk.ok(results(&[]));
    assert_eq!(said(&desk), sentence("TMDb found nothing for \"Paper Lighthouse\"."));
    // The engine tells of something new on the disc, and can't make the document.
    desk.told(|job| job.title = Some("Kettles".to_string()));
    desk.refuses(RefusalCode::TmdbSilent, Some(IDENTITY_ID));
    assert_eq!(said(&desk), sentence("TMDb did not answer. Please try again in a moment."));
    desk.types(SEARCH, "Paper Lighthouse, Again");
    assert_eq!(said(&desk), (None, None));
}

/// An address in place of a name is an answer, and no search.
#[test]
fn an_address_needs_no_search() {
    let address = "https://www.themoviedb.org/movie/900011-a-made-up-one";
    for way in [Press::Search, Press::Next] {
        let mut desk = Desk::opens("guessed");
        desk.types(SEARCH, address);
        desk.press(way.clone());
        assert_eq!(desk.given(IDENTITY_ID), Some(("movie 900011", By::User)), "{way:?}");
        if way == Press::Search {
            assert_eq!(desk.kinds(), ["review"]);
            assert_eq!(desk.asked().search.unwrap().text, "");
            desk.next();
        }
        assert_eq!(desk.last().payload["identity"], json!({"kind": "movie", "id": 900_011}));
    }
    let mut desk = Desk::opens("guessed");
    desk.types(SEARCH, "https://example.org/movie/1");
    desk.press(Press::Search);
    let said = "This is not the address of a movie or a show on themoviedb.org.";
    assert_eq!((desk.asked().search.unwrap().said.as_deref(), desk.kinds()), (Some(said), vec!["review"]));
    // It says so each time, and nothing goes on for as long as it stands there.
    for press in [Press::Search, Press::Next, Press::Next, Press::Open(Step::LookItOver), Press::Search] {
        assert_eq!(desk.press(press.clone()), []);
        assert_eq!(desk.step(), at_question(QuestionId::Identity), "{press:?}");
        assert_eq!((desk.asked().search.unwrap().said.as_deref(), desk.kinds()), (Some(said), vec!["review"]));
    }
    // An answer that is clicked after it counts in its place.
    desk.choose(IDENTITY_ID, "movie 900001");
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);

    // So does one that is clicked after a right one was typed, until "Search" is pressed.
    for searches in [false, true] {
        let mut desk = Desk::opens("guessed");
        desk.types(SEARCH, address);
        desk.choose(IDENTITY_ID, "movie 900005");
        let id = if searches { 900_011 } else { 900_005 };
        if searches {
            desk.press(Press::Search);
            assert_eq!(desk.asked().search.unwrap().text, "");
        }
        assert_eq!(chosen(&desk.group(IDENTITY_ID)), [format!("movie {id}")]);
        desk.next();
        assert_eq!(desk.last().payload["identity"]["id"], json!(id));
    }
    // The same address typed once more after the click: now it is what came last.
    let mut desk = Desk::opens("guessed");
    desk.types(SEARCH, address);
    desk.choose(IDENTITY_ID, "movie 900005");
    desk.types(SEARCH, "");
    desk.types(SEARCH, address);
    desk.next();
    assert_eq!(desk.last().payload["identity"]["id"], json!(900_011));
}

/// An address is an answer like a click, so it takes away "Delete this copy and remember …" too. Nobody is taken on
/// from there before they saw that.
#[test]
fn an_address_that_takes_an_answer_away_stays() {
    let mut desk = Desk::opens("copied-as-a-show");
    desk.choose(COPIED_ID, "delete_and_remember");
    desk.types(SEARCH, "https://www.themoviedb.org/movie/900011");
    desk.next();
    assert_eq!((desk.step(), desk.is_sure()), (at_question(QuestionId::Identity), false));
    assert_eq!((desk.given(IDENTITY_ID), desk.given(COPIED_ID)), (Some(("movie 900011", By::User)), None));
    assert_eq!(chosen(&desk.group(COPIED_ID)), ["go_on"]);
    assert_eq!(desk.kinds(), ["review"]);
    desk.next();
    assert_eq!(desk.last().payload["identity"]["id"], json!(900_011));
}

/// Another movie has its videos elsewhere, so the question about a file in the way goes, and its answer with it.
/// Nothing on the page of the movie changes by that.
#[test]
fn an_address_goes_on_when_an_answer_elsewhere_went() {
    let doc = asks_which_movie("file-there");
    let mut desk = Desk::of(doc.clone());
    desk.choose(IDENTITY_ID, "movie 900001");
    desk.next();
    assert_eq!(desk.step(), at_question(QuestionId::Collision(key(1))));
    desk.choose(&file(1), "keep_both");
    desk.press(Press::Back);
    desk.types(SEARCH, "https://www.themoviedb.org/movie/900011");
    desk.next();
    assert_eq!((desk.given(IDENTITY_ID), desk.given(&file(1))), (Some(("movie 900011", By::User)), None));
    assert_eq!(desk.kinds(), ["review", "review"], "the page goes on");
    assert_eq!(desk.last().payload["identity"]["id"], json!(900_011));
    desk.comes(&made_for(doc, TmdbKind::Movie, 900_011));
    assert_eq!(desk.step(), Step::LookItOver);
}

/// Next waits for a document. Whoever presses "Search" does not want to go on.
#[test]
fn a_search_calls_a_waiting_next_off() {
    for typed in ["Kettles", "https://www.themoviedb.org/movie/900001"] {
        let mut desk = Desk::opens("unknown");
        desk.types(SEARCH, typed);
        desk.choose(IDENTITY_ID, "movie 900001");
        desk.next();
        assert_eq!(desk.kinds(), ["review", "review"]);
        let on_its_way = desk.last().id;
        desk.press(Press::Search);
        let mut doc = made_for(document("unknown"), TmdbKind::Movie, 900_001);
        doc.points.clear();
        desk.answers(on_its_way, Ok(json!(doc)));
        assert_eq!(desk.step(), at_question(QuestionId::Identity), "{typed}");
    }
}

/// The document is out of date when Next is pressed. The new one comes, and lazymkv's guess, which that press takes,
/// needs another one.
#[test]
fn next_goes_on_over_two_documents() {
    let mut doc = document("guessed");
    doc.identity.default = Some(1);
    let mut desk = Desk::of(doc.clone());
    assert_eq!(chosen(&desk.group(IDENTITY_ID)), ["movie 900005"]);
    // While a name stands in the search the page does not ask by itself.
    desk.types(SEARCH, "Kettles");
    desk.told(|job| job.title = Some("Kettles".to_string()));
    assert_eq!(desk.kinds(), ["review"]);
    desk.next();
    assert_eq!(desk.last().payload, json!({ "job": JOB }));
    desk.comes(&doc);
    assert_eq!((desk.kinds().len(), desk.last().payload["identity"]["id"].clone()), (3, json!(900_005)));
    let mut second = made_for(doc, TmdbKind::Movie, 900_005);
    second.points.clear();
    desk.comes(&second);
    assert_eq!((desk.step(), desk.kinds().len()), (Step::LookItOver, 3));
}

#[test]
fn it_is_another_movie_leads_to_the_list() {
    let mut desk = Desk::opens("too-short");
    desk.choose(WHOLE_ID, "another_movie");
    desk.next();
    assert_eq!(desk.step(), at_question(QuestionId::Identity));
    let list = desk.group(IDENTITY_ID);
    assert!(!list.answers.is_empty() && chosen(&list).is_empty());
    desk.next();
    assert!(desk.problem(IDENTITY_ID).is_some());
    assert_eq!(desk.kinds(), ["review"]);
}

// ---- The second question ----

fn preview(bytes: u64) -> Value {
    json!({ "bytes": bytes })
}

#[test]
fn deleting_asks_first_and_sends_the_stamp() {
    let deleted = "The copy of Seven Quiet Kettles is deleted.";
    // From the button at the first question.
    let mut desk = Desk::opens("everything");
    desk.press(Press::Delete);
    assert_eq!(desk.last().request, Request::DiscardPreview { job: JOB.into() });
    let sure = desk.sure();
    assert_eq!(sure.question, "Delete the copy of Seven Quiet Kettles?");
    assert_eq!((sure.yes, sure.no), ("Delete", "Keep it"));
    assert!(sure.waits && !sure.said.iter().any(|said| said.contains("frees")));
    let presses_of = |desk: &Desk| desk.page().buttons.into_iter().map(|button| button.press).collect::<Vec<_>>();
    assert_eq!(presses_of(&desk), [Press::Sure(true), Press::Sure(false)]);
    desk.ok(preview(61_200_000_000));
    assert!(!desk.sure().waits && desk.sure().said[0].starts_with("This frees 61"));
    desk.press(Press::Sure(false));
    assert_eq!((desk.step(), desk.kinds()), (at_question(QuestionId::Folder), vec!["review", "discard_preview"]));
    // It can be answered before the size is there.
    desk.press(Press::Delete);
    let size = desk.last().id;
    desk.press(Press::Sure(true));
    let stamp = document("everything").stamp;
    assert!(stamp.is_some());
    assert_eq!(desk.last().request, Request::Discard { job: JOB.into(), remember: None, stamp: stamp.clone() });
    assert!(desk.button(&Press::Sure(true)).waits && desk.button(&Press::Sure(false)).is_off);
    // Neither button does anything more.
    let count = desk.kinds().len();
    desk.press(Press::Sure(true));
    desk.press(Press::Sure(false));
    assert!(desk.is_sure() && desk.kinds().len() == count);
    let discard = desk.last().id;
    assert_eq!(desk.answers(size, Ok(preview(1))), Some(vec![]));
    assert_eq!(desk.answers(discard, Ok(Value::Null)), Some(left(deleted)));

    // From "Delete this copy and remember …".
    let mut desk = Desk::opens("copied-as-a-show");
    desk.choose(COPIED_ID, "delete_and_remember");
    let shown = desk.flow().identity().unwrap();
    desk.next();
    assert_eq!(desk.kinds(), ["review", "discard_preview"]);
    desk.press(Press::Sure(true));
    let Request::Discard { remember, stamp, .. } = &desk.last().request else { panic!("the deletion") };
    assert_eq!(*remember, Some(shown));
    assert_eq!(*stamp, document("copied-as-a-show").stamp);

    // From the damage. "Keep it" takes that answer back.
    let mut desk = Desk::opens("damaged");
    desk.choose(DAMAGE_ID, "delete");
    desk.next();
    desk.ok(preview(5));
    desk.press(Press::Sure(false));
    assert_eq!((desk.given(DAMAGE_ID), desk.step()), (None, at_question(QuestionId::Damage)));
    assert_eq!(desk.kinds(), ["review", "discard_preview"]);
    desk.choose(DAMAGE_ID, "delete");
    desk.next();
    desk.press(Press::Sure(true));
    assert_eq!(desk.last().kind, "discard");

    // From "The old one" where nothing else is kept.
    let mut desk = Desk::opens("file-there");
    desk.choose(&file(1), "keep_old");
    desk.next();
    assert_eq!(desk.sure().yes, "Delete");
    desk.press(Press::Sure(false));
    assert_eq!(desk.given(&file(1)), None);
    // And where the other video is left out after it: that answer was the last one, so it is the one that goes. A sound
    // track that is answered later has nothing to do with it.
    let mut desk = Desk::opens("everything");
    desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_old"), (DAMAGE_ID, "use")]);
    desk.press(Press::Open(at_question(QuestionId::Titles)));
    desk.choose(&row(2), "not_wanted");
    assert!(desk.flow().deletes());
    desk.press(Press::Open(Step::LookItOver));
    desk.press(Press::Sure(false));
    assert_eq!((desk.given(&row(2)), desk.given(&file(1))), (None, Some(("keep_old", By::User))));
    assert_eq!(desk.step(), at_question(QuestionId::Titles));
    assert!(!desk.flow().deletes());
    assert!(!desk.kinds().contains(&"discard"));
}

/// "Keep it" takes back what deletes the copy, and no answer that only came after it.
#[test]
fn keep_it_takes_back_what_deletes() {
    let mut desk = Desk::opens("copied-as-a-show");
    desk.choose(IDENTITY_ID, "movie 900001");
    desk.choose(COPIED_ID, "delete_and_remember");
    desk.choose(IDENTITY_ID, "movie 900001");
    desk.next();
    desk.press(Press::Sure(false));
    assert_eq!((desk.given(IDENTITY_ID), desk.given(COPIED_ID)), (Some(("movie 900001", By::User)), None));

    // Two answers delete it here. The video that is left out has nothing to do with that.
    let mut doc = document("everything");
    doc.not_ripped = 1;
    let mut desk = Desk::of(doc);
    desk.jump(&QuestionId::Damage);
    desk.choose(DAMAGE_ID, "delete");
    desk.jump(&QuestionId::Identity);
    desk.choose(COPIED_ID, "delete_and_remember");
    desk.jump(&QuestionId::Titles);
    desk.choose(&row(1), "not_wanted");
    desk.next();
    desk.press(Press::Sure(false));
    let given = [DAMAGE_ID, COPIED_ID, &row(1)].map(|field| desk.given(field));
    assert_eq!(given, [None, None, Some(("not_wanted", By::User))]);
}

#[test]
fn replacing_asks_first() {
    let mut desk = Desk::opens("file-there");
    desk.choose(&file(1), "replace");
    desk.next();
    let sure = desk.sure();
    let labels = (sure.question.as_str(), sure.yes, sure.no, sure.waits);
    assert_eq!(labels, ("Replace the file that is there?", "Replace it", "Go back", false));
    desk.press(Press::Sure(false));
    assert_eq!((desk.given(&file(1)), desk.step()), (None, at_question(QuestionId::Collision(key(1)))));
    desk.next();
    assert!(desk.problem(&file(1)).is_some());
    desk.choose(&file(1), "replace");
    desk.next();
    desk.press(Press::Sure(true));
    assert_eq!(desk.step(), Step::LookItOver);
    // Neither the way back nor the button that sends asks again.
    desk.press(Press::Back);
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);
    desk.press(Press::Send);
    desk.comes(&document("file-there"));
    assert_eq!(desk.kinds(), ["review", "review", "review_action"]);
    assert_eq!(desk.last().payload["overrides"]["collision"][0]["action"], json!("replace"));
}

/// While the answers delete the copy, one button says so.
#[test]
fn one_button_deletes_the_copy() {
    let labels = |desk: &Desk| desk.page().buttons.iter().map(|button| button.label).collect::<Vec<_>>();
    let mut desk = Desk::opens("everything");
    assert_eq!(labels(&desk), ["Delete this copy", "Answer later", "Next"]);
    desk.choose(FOLDER_ID, "1");
    desk.next();
    assert_eq!(labels(&desk), ["Back", "Answer later", "Next"]);
    desk.to_the_end(&[(DAMAGE_ID, "use")]);
    assert_eq!(labels(&desk), ["Back", "Delete this copy", "Answer later", "Put it in my library"]);
    // A new document can leave the page at its end with answers that delete the copy.
    desk.talk_mut().flow.as_mut().unwrap().answer(DAMAGE_ID, "delete", By::User).unwrap();
    assert_eq!(labels(&desk), ["Back", "Answer later", "Delete this copy"]);
    desk.press(Press::Send);
    assert_eq!((desk.sure().yes, desk.last().kind), ("Delete", "discard_preview"));
    assert_eq!(labels(&Desk::opens("nothing-asked")), ["Delete this copy", "Answer later", "Put it in my library"]);
    assert_eq!(labels(&Desk::opens("whole-copy")).pop(), Some("Next"));
}

// ---- Leaving, and other discs ----

#[test]
fn later_and_back() {
    let (first, second) = (document("everything"), disc("tracks", "job-2"));
    let mut desk = Desk::with(&[first.clone(), second.clone()]);
    desk.open(&first);
    desk.comes(&first);
    desk.choose(FOLDER_ID, "new");
    desk.next();
    desk.choose(&row(2), "cut");
    desk.types(&row(2), "Ext");
    let before = desk.page();
    for leave in [Press::Later, Press::ToStatus] {
        assert_eq!(desk.press(leave), [Wants::Leave(None)]);
        assert_eq!(desk.reviews.page(&Link::Live, &SampleClock), None);
        desk.open(&second);
        if desk.page().body == Body::Wait {
            desk.comes(&second);
        }
        assert_ne!(desk.page(), before);
        let count = desk.kinds().len();
        desk.press(Press::Later);
        desk.open(&first);
        // A file is in the way there, so it is looked at anew.
        assert_eq!(desk.kinds().len(), count + 1);
        desk.comes(&a_moment_later(&first));
        assert_eq!(desk.page(), before);
    }
    // The other tracks stay folded open, and another page of the window hides this one.
    desk.reviews.hide();
    assert_eq!(desk.reviews.page(&Link::Live, &SampleClock), None);
    desk.open(&second);
    desk.press(Press::Fold);
    let before = desk.page();
    let Body::Question(Asked { folded: Some(folded), .. }) = &before.body else { panic!("other tracks") };
    assert!(folded.is_open);
    desk.reviews.hide();
    let count = desk.kinds().len();
    desk.open(&second);
    assert_eq!((desk.page(), desk.kinds().len()), (before, count));
}

#[test]
fn a_show_goes_to_the_text_window() {
    let to_the_window = [Wants::OpenSheet(JOB.into()), Wants::Leave(None)];
    let mut desk = Desk::with(&[document("a-show")]);
    desk.open(&document("a-show"));
    assert_eq!(desk.comes(&document("a-show")), to_the_window);
    assert!(desk.reviews.talks.is_empty());

    // A show that is picked from the list.
    let pick = |copied: u32| {
        let mut desk = Desk::opens("unknown");
        desk.choose(IDENTITY_ID, "tv 900003");
        desk.next();
        assert_eq!(desk.last().payload["identity"], json!({"kind": "tv", "id": 900_003}));
        let mut show = made_for(document("a-show"), TmdbKind::Tv, 900_003);
        show.not_ripped = copied;
        (desk, show)
    };
    let (mut desk, show) = pick(0);
    assert_eq!(desk.comes(&show), to_the_window);
    // The next "Answer" begins anew: the list of movies, with nothing picked.
    desk.open(&document("unknown"));
    desk.comes(&document("unknown"));
    assert_eq!(chosen(&desk.group(IDENTITY_ID)), Vec::<&str>::new());

    // Some episodes were not copied, so what was copied is asked about first, here.
    let (mut desk, show) = pick(2);
    assert_eq!(desk.comes(&show), []);
    assert_eq!(desk.step(), at_question(QuestionId::Identity));
    let copied = desk.group(COPIED_ID);
    assert!(copied.answers.iter().any(|answer| answer.head == "Delete this copy and remember the show."), "{copied:?}");
    desk.choose(COPIED_ID, "delete_and_remember");
    desk.next();
    assert!(desk.is_sure());
    desk.press(Press::Sure(false));
    desk.choose(COPIED_ID, "go_on");
    assert_eq!(desk.press(Press::Next), to_the_window);
    assert!(desk.reviews.talks.is_empty() && !desk.kinds().contains(&"discard"));
}

#[test]
fn after_a_whole_copy_the_movie_is_always_sent() {
    let mut desk = Desk::opens("whole-copy");
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);
    let names = |desk: &Desk| {
        let list = desk.page().list.into_iter();
        list.map(|line| (line.step, line.name, line.under)).collect::<Vec<_>>()
    };
    let list = names(&desk);
    assert_eq!(desk.button(&Press::Send).label, "Go on");
    desk.press(Press::Send);
    let Request::ReviewAction { overrides: Some(overrides), named, .. } = &desk.last().request else { panic!() };
    assert_eq!(overrides["identity"], json!({"kind": "movie", "id": 900_001}));
    assert!(named.is_empty(), "nobody clicked on anything: {named:?}");
    assert_eq!(names(&desk), list);
    assert_eq!(desk.ok(Value::Null), left("Thank you. lazymkv goes on with Seven Quiet Kettles."));
}

#[test]
fn the_same_disc_asks_again() {
    let mut desk = Desk::opens("nothing-asked");
    desk.press(Press::Send);
    desk.ok(Value::Null);
    let doc = document("kettles");
    desk.open(&doc);
    let again = "One more question about Seven Quiet Kettles.";
    assert_eq!(desk.notice().as_deref(), Some(again));
    desk.comes(&doc);
    assert_eq!(desk.notice().as_deref(), Some(again));
    // Once: not after the next press, and not when the page is opened again.
    desk.press(Press::Later);
    desk.open(&doc);
    assert_eq!(desk.notice(), None);
    assert_eq!(Desk::opens("kettles").notice(), None);
}

#[test]
fn the_next_disc_is_offered() {
    let doc = document("nothing-asked");
    let others = [disc("kettles", "job-2"), disc("unknown", "job-3"), disc("kettles", "job-4")];
    let mut desk = Desk::with(&[std::slice::from_ref(&doc), &others].concat());
    // The third has waited longest of those that wait. The last one's answers are there already.
    for (job, created) in desk.jobs.iter_mut().zip([at(18, 0), at(19, 0), at(18, 30), at(17, 0)]) {
        job.created_unix = created;
    }
    desk.jobs[3].answered = true;
    desk.open(&doc);
    desk.comes(&doc);
    desk.press(Press::Send);
    assert_eq!(desk.ok(Value::Null), left("Thank you. lazymkv goes on with Seven Quiet Kettles."));
    let next = desk.next_after(JOB).expect("another disc waits");
    assert_eq!((next.job.as_str(), next.title.as_str()), ("job-3", "the disc \"KETTLES\""));
    assert_eq!(next.label(), "Answer the next one: the disc \"KETTLES\"");
    // A movie that lazymkv is sure of has its title, and nobody is offered the only disc.
    desk.jobs.remove(2);
    desk.jobs.remove(0);
    let next = Some(NextDisc { job: "job-2".into(), title: KETTLES.into(), waits: false });
    assert_eq!((desk.next_after(JOB), desk.next_after("job-2")), (next, None));
}

/// RP-E26: also when the page ended by itself. The line says which disc it is about, so that the next one is another.
#[test]
fn news_that_ends_a_page_offers_the_next_disc() {
    let doc = document("everything");
    for (change, text) in [
        (State::Remuxing, "Seven Quiet Kettles needs no answer any more."),
        (State::Discarded, "The copy of Seven Quiet Kettles is deleted."),
    ] {
        let mut desk = Desk::with(&[doc.clone(), disc("kettles", "job-2")]);
        desk.open(&doc);
        desk.comes(&doc);
        assert_eq!(desk.told(|job| job.state = change), left(text));
        let next = Some(NextDisc { job: "job-2".into(), title: KETTLES.into(), waits: false });
        assert_eq!(desk.next_after(JOB), next);
    }
}

// ---- Play ----

#[test]
fn play_names_a_video_and_gets_its_path() {
    let path = r"\\homeserver\media\lazymkv-staging\job-1\extract\t01-00801\title_t01.mkv";
    let play = |field: &str, number: u32| Press::Play { field: field.to_string(), video: key(number) };
    let mut desk = Desk::opens("versions");
    // What a press starts: whether it is the folder, its job, its field and its path. No two have the same number.
    let mut numbers = BTreeSet::new();
    let mut started = |wants: Vec<Wants>| match &wants[..] {
        [Wants::OpenVideo { id, job, field, path } | Wants::ShowInFolder { id, job, field, path }] => {
            assert!(numbers.insert(*id), "{id} once more");
            (matches!(wants[0], Wants::ShowInFolder { .. }), [job, field, path].map(String::clone))
        }
        other => panic!("{other:?}"),
    };
    let of_the_first = [JOB.to_string(), row(1), path.to_string()];
    assert_eq!(started(desk.press(play(&row(1), 1))), (false, of_the_first.clone()));
    let line = |desk: &Desk, field: &str| desk.group(field).play.expect("it can be played");
    assert_eq!((line(&desk, &row(1)).path.as_deref(), line(&desk, &row(2)).path), (Some(path), None));
    assert_eq!(started(desk.press(shows(&row(1), path))), (true, of_the_first.clone()));
    let page = desk.number();
    assert_eq!(desk.press(copies(&row(1), path)), [Wants::CopyText { page, field: row(1), text: path.into() }]);
    desk.does(Did::Copied { page, field: row(1) });
    assert!(line(&desk, &row(1)).copied);
    // The line stays, and a player that does not start says so there.
    let opened = |job: &str, field: &str, went| Did::Opened { id: 0, job: job.into(), field: field.into(), went };
    assert!(!line(&desk, &row(1)).failed);
    desk.does(opened(JOB, &row(1), false));
    assert_eq!(desk.problem(&row(1)).as_deref(), Some("lazymkv could not open the file."));
    // The line does not say then that the file is there, also when the sentence has gone with an answer.
    assert!(line(&desk, &row(1)).failed);
    desk.choose(&row(1), "feature");
    assert_eq!((desk.problem(&row(1)), line(&desk, &row(1)).failed), (None, true));
    assert_eq!(started(desk.press(play(&row(1), 1))), (false, of_the_first));
    assert_eq!((desk.problem(&row(1)), line(&desk, &row(1)).failed), (None, false));
    desk.does(opened(JOB, &row(1), true));
    assert_eq!((line(&desk, &row(1)).path.as_deref(), line(&desk, &row(1)).copied), (Some(path), false));
    // The folder that is not shown, for example since the file is gone, says the same there until the next try.
    desk.press(shows(&row(1), path));
    desk.does(opened(JOB, &row(1), false));
    assert_eq!(desk.problem(&row(1)).as_deref(), Some("lazymkv could not open the file."));
    assert!(line(&desk, &row(1)).failed);
    desk.press(shows(&row(1), path));
    assert_eq!((desk.problem(&row(1)), line(&desk, &row(1)).failed), (None, false));
    desk.does(opened(JOB, &row(1), true));
    // The answer for another disc's page is none for this one.
    desk.does(opened("job-2", &row(1), false));
    assert_eq!(desk.problem(&row(1)), None);

    // A path that is not opened has no button, and no press gets around that.
    let mut doc = document("versions");
    doc.titles[0].staged_path = Some(r"D:\copy\title.exe".to_string());
    let mut desk = Desk::of(doc);
    assert_eq!(desk.group(&row(1)).play, None);
    assert_eq!(desk.press(play(&row(1), 1)), []);
    assert_eq!(desk.press(copies(&row(1), r"D:\copy\title.exe")), []);
    assert_eq!(desk.press(shows(&row(1), r"C:\Windows")), []);

    // At a track the line stands at that track alone, and a problem at a folded one folds the others open.
    let mut desk = Desk::opens("tracks");
    let asked = desk.asked();
    let folded = asked.folded.expect("other tracks");
    let (one, other) = (asked.open[0].field.clone(), folded.groups[0].field.clone());
    desk.press(play(&one, 1));
    let fields = |desk: &Desk| {
        let asked = desk.asked();
        let played = groups(&asked).filter(|group| group.play.as_ref().is_some_and(|play| play.path.is_some()));
        played.map(|group| group.field.clone()).collect::<Vec<_>>()
    };
    assert_eq!(fields(&desk), [one]);
    desk.does(opened(JOB, &other, false));
    assert!(desk.asked().folded.unwrap().is_open && desk.problem(&other).is_some());
}

/// The tracks of one video have the same path. The user looks for "Copied" where they pressed "Copy".
#[test]
fn only_the_group_where_the_path_was_copied_says_so() {
    let mut desk = Desk::opens("tracks");
    desk.press(Press::Fold);
    let asked = desk.asked();
    let mut fields = groups(&asked).filter(|group| group.play.is_some()).map(|group| group.field.clone());
    let [one, other, third] = [(); 3].map(|()| fields.next().expect("a track that can be played"));
    for field in [&one, &other] {
        desk.press(Press::Play { field: field.clone(), video: key(1) });
    }
    let lines = |desk: &Desk| [&one, &other].map(|field| desk.group(field).play.expect("it can be played"));
    let path = lines(&desk)[0].path.clone().expect("Play was pressed there");
    assert_eq!(lines(&desk).map(|line| (line.path, line.copied)), [(); 2].map(|()| (Some(path.clone()), false)));
    for (field, says) in [(&one, [true, false]), (&other, [false, true]), (&one, [true, false])] {
        assert!(desk.page().offers(&copies(field, &path)), "{field}");
        let page = desk.number();
        let copy = Wants::CopyText { page, field: field.clone(), text: path.clone() };
        assert_eq!(desk.press(copies(field, &path)), [copy], "{field}");
        desk.does(Did::Copied { page, field: field.clone() });
        assert_eq!(lines(&desk).map(|line| line.copied), says, "{field}");
    }
    // Nobody pressed Play at the third one, so it has no path to copy.
    assert!(!desk.page().offers(&copies(&third, &path)));
}

/// RP-E57. Another program can hold the clipboard in that moment, and then nobody says that it has the path.
#[test]
fn copied_is_said_once_the_clipboard_has_it() {
    let mut desk = Desk::opens("tracks");
    desk.press(Press::Fold);
    let asked = desk.asked();
    let mut fields = groups(&asked).filter(|group| group.play.is_some()).map(|group| group.field.clone());
    let [one, other] = [(); 2].map(|()| fields.next().expect("a track that can be played"));
    let plays = |field: &str| Press::Play { field: field.to_string(), video: key(1) };
    desk.press(plays(&one));
    desk.press(plays(&other));
    let line = |desk: &Desk, field: &str| desk.group(field).play.expect("it can be played");
    let says = |desk: &Desk| [&one, &other].map(|field| line(desk, field).copied);
    let path = line(&desk, &one).path.expect("Play was pressed there");
    let copied = |page: u64, field: &str| Did::Copied { page, field: field.to_string() };
    let page = desk.number();
    desk.press(copies(&one, &path));
    assert_eq!(says(&desk), [false, false]);
    desk.does(copied(page, &one));
    assert_eq!(says(&desk), [true, false]);
    // A second press takes it away until that one is there too.
    desk.press(copies(&one, &path));
    assert_eq!(says(&desk), [false, false]);
    desk.does(copied(page, &one));
    assert_eq!(says(&desk), [true, false]);
    // One that comes after the next press is for a text that nobody looks for any more.
    desk.press(copies(&one, &path));
    desk.press(copies(&other, &path));
    desk.does(copied(page, &one));
    assert_eq!(says(&desk), [false, false]);
    desk.press(copies(&one, &path));
    desk.press(plays(&one));
    desk.does(copied(page, &one));
    assert_eq!(says(&desk), [false, false]);
    // Or it comes when another question is open, or this one again.
    desk.press(copies(&one, &path));
    let before = desk.page().number;
    desk.next();
    desk.does(copied(before, &one));
    desk.press(Press::Back);
    desk.does(copied(before, &one));
    desk.press(Press::Fold);
    assert_eq!(says(&desk), [false, false]);
}

#[test]
fn a_video_of_several_damaged_ones_says_that_it_did_not_open() {
    let mut doc = document("everything");
    let mut first = doc.points.last().unwrap().clone();
    first.title_key = Some(key(1));
    let last = doc.points.len() - 1;
    doc.points.insert(last, first);
    let mut desk = Desk::of(doc);
    desk.jump(&QuestionId::Damage);
    let wants = desk.press(Press::Play { field: key(2), video: key(2) });
    assert!(matches!(&wants[..], [Wants::OpenVideo { field, .. }] if *field == key(2)));
    desk.does(Did::Opened { id: 0, job: JOB.into(), field: key(2), went: false });
    assert_eq!(desk.problem(&key(2)).as_deref(), Some("lazymkv could not open the file."));
}

// ---- Nothing private ----

#[test]
fn no_private_word_in_a_debug_text() {
    let mut desk = Desk::opens("everything");
    desk.choose(FOLDER_ID, "new");
    desk.next();
    desk.choose(&row(2), "cut");
    let typed = Did::Typed { page: desk.number(), field: row(2), text: "Secret Cut".into() };
    let mut said = format!("{typed:?}");
    desk.does(typed);
    let presses = presses(&desk.page()).into_iter().chain([
        Press::Play { field: row(1), video: key(1) },
        copies(&row(1), r"\\homeserver\media\lazymkv-staging\job-1\rip\t01-00801\title_t01.mkv"),
        Press::LookUp("https://www.themoviedb.org/movie/900001".into()),
        Press::Choose { field: row(2), word: "cut Secret Cut".into() },
    ]);
    for press in presses {
        let did = Did::Pressed { page: desk.number(), press };
        said += &format!("{did:?}");
        for want in desk.does(did.clone()) {
            said += &format!("{want:?}");
        }
        // It leads away from the page or not, which is open again then.
        desk.open(&document("everything"));
    }
    let wants = [
        Wants::Send { id: 7, kind: "review_action", payload: json!({"job": JOB, "named": {"x": "Secret Cut"}}) },
        Wants::OpenSheet(JOB.into()),
        Wants::OpenVideo { id: 8, job: JOB.into(), field: row(1), path: r"\\homeserver\a.mkv".into() },
        Wants::ShowInFolder { id: 9, job: JOB.into(), field: row(1), path: r"\\homeserver\a.mkv".into() },
        Wants::CopyText { page: 1, field: row(1), text: r"\\homeserver\a.mkv".into() },
        Wants::LookUp("https://www.themoviedb.org/movie/900001".into()),
        Wants::Leave(Some(Ended { job: JOB.into(), text: format!("The copy of {KETTLES} is deleted.") })),
    ];
    said += &format!("{wants:?} {:?}", desk.reviews);
    said += &format!("{:?}", Did::Opened { id: 8, job: JOB.into(), field: row(1), went: false });
    said += &format!("{:?}", Did::Copied { page: 1, field: row(1) });
    said += &format!("{:?}", refused(RefusalCode::Busy, Some(&row(1))));
    for private in ["Kettles", "homeserver", "Secret", "job-1", "t01", "900001", "lazymkvctl"] {
        assert!(!said.contains(private), "{private}: {said}");
    }
    // What helps to find a fault is there.
    assert!(said.contains("review_action") && said.contains("Next") && said.contains("Busy"), "{said}");
}
