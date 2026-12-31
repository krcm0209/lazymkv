//! A review page that is played through as in the app, with an engine that is made up (feature `samples`): the
//! conversation is the app's own ([`Reviews`]), and what the engine would answer comes from the documents of
//! [`super::samples`]. The states of [`super::samples::states`] are moments of it, and the window's tests play it with
//! a keyboard.

use std::collections::VecDeque;

use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review_doc::{IdentityCandidate, ReviewDoc};
use lazymkv_platform::TaskState;
use serde_json::{json, Value};

use super::samples::{called, document, held};
use super::{Did, Press, ReviewPage, Reviews, Wants};
use crate::incoming::Refused;
use crate::link::Link;
use crate::pipe::Ids;
use crate::samples::{SampleClock, NOW};

/// What the engine does with a request.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Engine {
    Answers,
    /// It takes its time, until [`Rehearsal::engine_answers`].
    IsSlow,
    /// It has too much to do, and says so.
    IsBusy,
}

/// The conversation about one disc, and the engine, the clock and the connection around it.
pub struct Rehearsal {
    reviews: Reviews,
    ids: Ids,
    /// The document of the disc.
    doc: ReviewDoc,
    engine: Engine,
    link: Link,
    now: u64,
    /// The requests that have no answer yet, each with its number and what it is.
    asked: VecDeque<(u64, &'static str, Value)>,
}

impl Rehearsal {
    /// The page of the sample `name`, just opened with "Answer".
    pub fn of(name: &str) -> Rehearsal {
        Rehearsal::with(document(name))
    }

    /// A disc of which everything is asked that a movie's disc can be asked: which movie it is, the folder, the
    /// versions, the sound and the subtitles of two videos, a file in the way and a damaged copy.
    pub fn of_a_whole_movie() -> Rehearsal {
        let ReviewDoc { identity, points, .. } = document("guessed");
        let mut all = document("everything");
        all.identity = identity;
        all.points.splice(0..0, points);
        Rehearsal::with(all)
    }

    pub(crate) fn with(doc: ReviewDoc) -> Rehearsal {
        let mut opened = Rehearsal::not_opened(doc);
        opened.opens();
        opened
    }

    /// The same before "Answer".
    pub(crate) fn not_opened(doc: ReviewDoc) -> Rehearsal {
        Rehearsal {
            reviews: Reviews::default(),
            ids: Ids::new(),
            doc,
            engine: Engine::Answers,
            link: Link::Live,
            now: NOW,
            asked: VecDeque::new(),
        }
    }

    /// "Answer" for the disc. Gives what the window has to do.
    pub fn opens(&mut self) -> Vec<Wants> {
        let wants = self.reviews.open(&held(&self.doc), called(&self.doc), &mut self.ids);
        self.goes(wants)
    }

    /// The page as it is shown now, None once it was left.
    pub fn page(&self) -> Option<ReviewPage> {
        self.reviews.page(&self.link, &SampleClock)
    }

    /// What the user did on the page. The engine gets what is asked of it, and answers. Gives the rest, which the
    /// window has to do.
    pub fn does(&mut self, did: Did) -> Vec<Wants> {
        let wants = self.reviews.on(did, &mut self.ids);
        self.goes(wants)
    }

    /// A press on the page that is shown.
    pub fn press(&mut self, press: Press) -> Vec<Wants> {
        self.does(Did::Pressed { page: self.number(), press })
    }

    /// The answer `word` of `field` is pressed.
    pub fn choose(&mut self, field: &str, word: &str) {
        self.press(Press::Choose { field: field.to_string(), word: word.to_string() });
    }

    /// `text` now stands in the field `field`.
    pub fn types(&mut self, field: &str, text: &str) {
        self.does(Did::Typed { page: self.number(), field: field.to_string(), text: text.to_string() });
    }

    /// From now on the engine takes its time with every answer.
    pub fn engine_is_slow(&mut self) {
        self.engine = Engine::IsSlow;
    }

    /// From now on the engine has too much to do for anything. The app asks once more after some seconds, which are
    /// over here.
    pub(crate) fn engine_is_busy(&mut self) {
        self.engine = Engine::IsBusy;
    }

    /// The engine answers what it was asked so far, and from now on at once.
    pub fn engine_answers(&mut self) -> Vec<Wants> {
        self.engine = Engine::Answers;
        self.goes(Vec::new())
    }

    /// The engine goes away.
    pub fn is_cut_off(&mut self) {
        self.reviews.lost();
        self.link = Link::NotRunning { stopped: None, task: TaskState::Ready, reason: None };
    }

    fn number(&self) -> u64 {
        self.page().map_or(0, |page| page.number)
    }

    /// Asks the engine what is for it among `wants`, and whatever follows from its answers. Gives the rest.
    fn goes(&mut self, wants: Vec<Wants>) -> Vec<Wants> {
        let mut others = self.asks(wants);
        while self.engine != Engine::IsSlow {
            let Some((id, kind, payload)) = self.asked.pop_front() else { break };
            let answer = if self.engine == Engine::IsBusy { Err(busy()) } else { Ok(self.says(kind, &payload)) };
            let wants = self.reviews.answered(id, &answer, self.now, &mut self.ids).unwrap_or_default();
            others.extend(self.asks(wants));
            if self.engine == Engine::IsBusy && self.asked.is_empty() {
                // It is asked once more, and not a second time.
                self.now += 5;
                let wants = self.reviews.tick(self.now, &mut self.ids);
                others.extend(self.asks(wants));
            }
        }
        others
    }

    fn asks(&mut self, wants: Vec<Wants>) -> Vec<Wants> {
        let mut others = Vec::new();
        for want in wants {
            match want {
                Wants::Send { id, kind, payload } => self.asked.push_back((id, kind, payload)),
                other => others.push(other),
            }
        }
        others
    }

    /// What the engine answers.
    fn says(&self, kind: &str, payload: &Value) -> Value {
        match kind {
            "review" => json!(self.document(&payload["identity"])),
            "identity_search" => json!({ "results": found(payload["query"].as_str().unwrap_or_default()) }),
            "discard_preview" => json!({ "bytes": 61_200_000_000_u64 }),
            // The answers and the deletion are taken.
            _ => Value::Null,
        }
    }

    /// The document, for the movie `identity` if that is one.
    fn document(&self, identity: &Value) -> ReviewDoc {
        let Ok(identity) = serde_json::from_value::<TmdbIdentity>(identity.clone()) else { return self.doc.clone() };
        let mut doc = self.doc.clone();
        let candidates = doc.identity.candidates.iter().cloned().chain(found("kettles"));
        let picked = candidates.filter(|each| (each.kind, each.id) == (identity.kind, identity.id)).last();
        doc.built_for = document("kettles").built_for.map(|mut built| {
            built.another = Some(identity) != doc.identity.tmdb;
            built.identity = Some(identity);
            built.year = picked.as_ref().and_then(|picked| picked.year);
            built.title = picked.map(|picked| picked.title);
            built
        });
        doc
    }
}

/// What TMDb has for `query`. It knows kettles only.
fn found(query: &str) -> Vec<IdentityCandidate> {
    let movie = |id: i64, title: &str, year: i32| IdentityCandidate {
        kind: TmdbKind::Movie,
        id,
        title: title.to_string(),
        year: Some(year),
        last_filed: false,
        by_label: false,
    };
    let all = vec![movie(900_001, "Seven Quiet Kettles", 1994), movie(900_005, "The Kettles", 2003)];
    if query.to_lowercase().contains("kettle") { all } else { Vec::new() }
}

fn busy() -> Refused {
    Refused { message: String::new(), code: Some(RefusalCode::Busy), about: None }
}

#[cfg(test)]
mod tests {
    use lazymkv_core::review_doc::{FOLDER_ID, IDENTITY_ID};
    use lazymkv_core::review_flow::{QuestionId, DAMAGE_ID};

    use super::super::{Body, Ended, Step, SEARCH};
    use super::*;

    fn step(played: &Rehearsal) -> Step {
        let list = played.page().unwrap().list;
        list.into_iter().find(|line| line.now).unwrap().step
    }

    /// From the first question to the library, with every kind of question on the way.
    #[test]
    fn a_whole_movie_is_played_through() {
        let mut played = Rehearsal::of_a_whole_movie();
        assert_eq!(step(&played), Step::Question(QuestionId::Identity));
        played.types(SEARCH, "kettles");
        played.press(Press::Search);
        let Body::Question(asked) = played.page().unwrap().body else { panic!("the question") };
        let heads: Vec<&str> = asked.open[0].answers.iter().map(|answer| answer.head.as_str()).collect();
        assert_eq!(heads, ["Seven Quiet Kettles", "The Kettles"]);
        played.choose(IDENTITY_ID, "movie 900001");
        let clicks = [(FOLDER_ID, "new"), ("t01-00801 collision", "replace"), (DAMAGE_ID, "use")];
        let mut names = Vec::new();
        while step(&played) != Step::LookItOver {
            names.push(played.page().unwrap().list.into_iter().find(|line| line.now).unwrap().name);
            assert!(names.len() < 20, "it goes round and round: {names:?}");
            clicks.iter().for_each(|(field, word)| played.choose(field, word));
            assert!(played.press(Press::Next).is_empty());
            if matches!(played.page().unwrap().body, Body::Sure(_)) {
                played.press(Press::Sure(true));
            }
        }
        let expected = [
            "Which movie?",
            "Which folder?",
            "Which version?",
            "Sound, video 1",
            "Sound, video 2",
            "Subtitles, video 1",
            "Subtitles, video 2",
            "A file in the way, video 1",
            "A damaged copy",
        ];
        assert_eq!(names, expected);
        let text = "Thank you. lazymkv goes on with Seven Quiet Kettles.".to_string();
        assert!(played.press(Press::Send) == [Wants::Leave(Some(Ended { job: "job-1".to_string(), text }))]);
        assert_eq!(played.page(), None);
    }

    #[test]
    fn a_slow_engine_answers_when_it_is_told_to() {
        let mut played = Rehearsal::of_a_whole_movie();
        played.engine_is_slow();
        played.types(SEARCH, "nothing at all");
        played.press(Press::Search);
        let search = |played: &Rehearsal| match played.page().unwrap().body {
            Body::Question(asked) => asked.search.unwrap(),
            _ => panic!("the question"),
        };
        assert!(search(&played).waits);
        assert!(played.engine_answers().is_empty());
        assert_eq!(search(&played).said.as_deref(), Some("TMDb found nothing for \"nothing at all\"."));
    }

    #[test]
    fn a_busy_engine_is_asked_twice() {
        let mut played = Rehearsal::not_opened(document("kettles"));
        played.engine_is_busy();
        played.opens();
        let notice = played.page().unwrap().notice.unwrap();
        assert_eq!((notice.text.as_str(), notice.again), ("lazymkv is busy at the moment.", true));
        assert!(played.asked.is_empty());
    }
}
