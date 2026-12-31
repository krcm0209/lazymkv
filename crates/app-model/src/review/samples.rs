//! The made-up discs that the review page is tested with, and later drawn with. Their documents are the files in
//! `samples/`, which a test of `core` writes (`review_words::samples`; RP-R24), so none is ever changed by hand. What
//! the page shows of them comes from the same functions as in the app.

use std::collections::{BTreeMap, BTreeSet};

use lazymkv_core::ipc::{JobSummary, Plain};
use lazymkv_core::job::{Held, State};
use lazymkv_core::lookup::name::disc_name;
use lazymkv_core::review_doc::{HeldAs, IdentityCandidate, ReviewDoc};
use lazymkv_core::review_flow::{By, Flow, Question, QuestionId};

use super::last::{last, Last};
use super::{list, question, reads, sign, Asked, ListLine, Step, View};
use crate::samples::{all_well, at, job, SampleClock, Story};
use crate::status::{self, disc_of, PressedDisc, SignText};

macro_rules! files {
    ($($name:literal)*) => { &[$(($name, include_str!(concat!("samples/", $name, ".json")))),*] };
}

/// Every document by its name.
pub(crate) const FILES: &[(&str, &str)] = files!(
    "a-show" "copied-as-a-show" "damaged" "dvd-copy" "everything" "file-there" "folder-gone" "folders" "guessed"
    "kettles" "no-library-folder" "no-name" "nothing-asked" "one-folder" "too-long" "too-short" "too-short-beside"
    "tracks" "unjudged" "unknown" "versions" "whole-copy"
);

/// The document `name`, as the engine sends it.
pub(crate) fn document(name: &str) -> ReviewDoc {
    let (_, file) = FILES.iter().find(|(each, _)| *each == name).unwrap_or_else(|| panic!("no sample {name}"));
    serde_json::from_str(file).unwrap_or_else(|err| panic!("{name}: {err}"))
}

/// The job of `doc`, as the engine tells of it: held, and with a message that names the disc by the title that the
/// engine is sure of, else by the disc's own name, else by the drive.
pub(crate) fn held(doc: &ReviewDoc) -> JobSummary {
    let at_the_end = Held::DispositionGate;
    let waits = State::NeedsReview { held: if doc.held == HeldAs::AfterCopy { Held::AfterCopy } else { at_the_end } };
    let mut held = job(&doc.job, doc.identity.title.as_deref(), at(20, 9), waits);
    held.review_reasons.clone_from(&doc.reasons);
    let own = disc_name(doc.disc_name.as_deref(), None).filter(|name| !name.generic);
    let about = own.map_or("The disc in drive E".to_string(), |name| format!("The disc \"{}\"", name.cleaned));
    held.plain = Some(Plain { about, said: "One question.".to_string(), details: None });
    held
}

/// What the status page calls the disc of `doc`.
pub(crate) fn called(doc: &ReviewDoc) -> PressedDisc {
    let story = Story::begins(all_well(), vec![held(doc)]);
    disc_of(&status::Press::Answer(doc.job.clone()), &story.picture)
}

/// The page of a disc at some moment: what the conversation keeps for it.
#[derive(Clone)]
pub(crate) struct Sample {
    pub(crate) flow: Flow,
    pub(crate) disc: PressedDisc,
    pub(crate) at: Step,
    pub(crate) found: Option<Vec<IdentityCandidate>>,
    pub(crate) picked: Option<IdentityCandidate>,
    pub(crate) typed: BTreeMap<String, String>,
    pub(crate) problems: Vec<(String, String)>,
    pub(crate) played: BTreeSet<String>,
    pub(crate) copied: Option<(String, String)>,
    pub(crate) unfolded: bool,
    pub(crate) reached: Vec<QuestionId>,
    pub(crate) waits: bool,
}

impl Sample {
    /// The disc `name` as its page opens: at the first question, with no answer.
    pub(crate) fn opened(name: &str) -> Sample {
        Sample::of(document(name))
    }

    pub(crate) fn of(doc: ReviewDoc) -> Sample {
        let disc = called(&doc);
        let flow = Flow::new(doc);
        let first = flow.questions().first().map(|question| question.id.clone());
        Sample {
            flow,
            disc,
            at: first.clone().map_or(Step::LookItOver, Step::Question),
            found: None,
            picked: None,
            typed: BTreeMap::new(),
            problems: Vec::new(),
            played: BTreeSet::new(),
            copied: None,
            unfolded: false,
            reached: first.into_iter().collect(),
            waits: false,
        }
    }

    /// The same at the question `id`.
    pub(crate) fn at(mut self, id: &QuestionId) -> Sample {
        self.at = Step::Question(id.clone());
        self
    }

    /// The same after a click on the answer `word` of `field`.
    pub(crate) fn answered(mut self, field: &str, word: &str) -> Sample {
        self.flow.answer(field, word, By::User).unwrap_or_else(|refused| panic!("{field}: {}", refused.message));
        self
    }

    pub(crate) fn view(&self) -> View<'_> {
        View {
            flow: &self.flow,
            disc: &self.disc,
            at: &self.at,
            found: self.found.as_deref(),
            picked: self.picked.as_ref(),
            typed: &self.typed,
            problems: &self.problems,
            played: &self.played,
            copied: self.copied.as_ref().map(|(field, path)| (field.as_str(), path.as_str())),
            unfolded: self.unfolded,
            reached: &self.reached,
            waits: self.waits,
            clock: &SampleClock,
        }
    }

    /// The question that the page is at.
    pub(crate) fn question(&self) -> Question {
        let mut questions = self.flow.questions().into_iter();
        questions.find(|each| self.at == Step::Question(each.id.clone())).expect("the page is at a question")
    }

    pub(crate) fn asked(&self) -> Asked {
        question(&self.view(), &self.question())
    }

    pub(crate) fn list(&self) -> Vec<ListLine> {
        list(&self.view())
    }

    pub(crate) fn sign(&self) -> SignText {
        sign(&self.view(), true)
    }

    pub(crate) fn reads(&self) -> String {
        reads(&self.view())
    }

    pub(crate) fn last(&self) -> Last {
        last(&self.view())
    }
}

/// Every question of every disc, and the end of each, by the name of the disc.
pub(crate) fn all_pages() -> Vec<(&'static str, Sample)> {
    let pages = |name: &'static str| {
        let opened = Sample::opened(name);
        let ids: Vec<QuestionId> = opened.flow.questions().into_iter().map(|question| question.id).collect();
        let mut pages: Vec<Sample> = ids.iter().map(|id| opened.clone().at(id)).collect();
        pages.push(Sample { at: Step::LookItOver, ..opened });
        pages.into_iter().map(move |page| (name, page))
    };
    FILES.iter().flat_map(|(name, _)| pages(name)).collect()
}
