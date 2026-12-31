//! The made-up discs that the review page is tested and drawn with (feature `samples`), and a page for every state of
//! it ([`states`]). The documents of the discs are the files in `samples/`, which a test of `core` writes
//! (`review_words::samples`; RP-R24), so none is ever changed by hand. What the page shows of them comes from the same
//! functions as in the app.

#[cfg(test)]
use std::collections::{BTreeMap, BTreeSet};

use lazymkv_core::ipc::{JobSummary, Plain};
use lazymkv_core::job::{Held, State};
use lazymkv_core::lookup::name::disc_name;
#[cfg(test)]
use lazymkv_core::review_doc::IdentityCandidate;
use lazymkv_core::review_doc::{Evidence, HeldAs, ItemKind, ReviewDoc, IDENTITY_ID};
use lazymkv_core::review_flow::{QuestionId, DAMAGE_ID};
#[cfg(test)]
use lazymkv_core::review_flow::{By, Flow, Question};

#[cfg(test)]
use super::last::{last, Last};
use super::rehearsal::Rehearsal;
use super::{Body, Did, Press, ReviewPage, Step, Wants, SEARCH};
#[cfg(test)]
use super::{list, question, reads, sign, Asked, ListLine, View};
#[cfg(test)]
use crate::samples::SampleClock;
use crate::samples::{all_well, at, job, Story};
#[cfg(test)]
use crate::status::SignText;
use crate::status::{self, disc_of, PressedDisc};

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

// ---- Every state of the page ----

/// The name of a state, and the page.
type Shown = (&'static str, ReviewPage);

/// Every state of the page by its name, in the order that somebody comes through them. No disc has the page of
/// another one: each has a job of its own.
pub fn states() -> Vec<Shown> {
    let mut states = which_movie();
    states.extend(which_folder());
    states.extend(which_version());
    states.extend(tracks());
    states.extend(at_the_end());
    states.extend(second_questions());
    states.extend(without_an_answer());
    states.extend(long_names());
    states
}

/// The page of the sample `disc` after what `goes` does on it.
fn state(name: &'static str, disc: &str, goes: impl FnOnce(&mut Rehearsal)) -> Shown {
    state_of(name, document(disc), goes)
}

fn state_of(name: &'static str, doc: ReviewDoc, goes: impl FnOnce(&mut Rehearsal)) -> Shown {
    let mut played = Rehearsal::not_opened(ReviewDoc { job: name.to_string(), ..doc });
    played.opens();
    goes(&mut played);
    (name, played.page().unwrap_or_else(|| panic!("{name}: the page was left")))
}

/// As it opens.
fn opened(_: &mut Rehearsal) {}

fn next(played: &mut Rehearsal) {
    played.press(Press::Next);
}

/// Next until the last page, with each of `clicks` where it is asked. A second question gets a yes.
fn to_the_end(played: &mut Rehearsal, clicks: &[(&str, &str)]) {
    for _ in 0..40 {
        let page = played.page().expect("nothing was sent yet");
        match page.body {
            Body::Last(_) => return,
            Body::Sure(_) => played.press(Press::Sure(true)),
            Body::Question(_) | Body::Wait => {
                clicks.iter().for_each(|(field, word)| played.choose(field, word));
                played.press(Press::Next)
            }
        };
    }
    panic!("it goes round and round");
}

fn which_movie() -> Vec<Shown> {
    let searched = |played: &mut Rehearsal, text: &str| {
        played.types(SEARCH, text);
        played.press(Press::Search);
    };
    vec![
        state("which_movie", "guessed", opened),
        state("which_movie_unknown", "unknown", opened),
        state("which_movie_missing", "unknown", next),
        state("which_movie_alone", "no-name", opened),
        state("which_movie_alone_missing", "no-name", next),
        state("searching", "unknown", |played| {
            played.engine_is_slow();
            searched(played, "kettles");
        }),
        state("found", "unknown", |played| searched(played, "kettles")),
        state("found_nothing", "unknown", |played| searched(played, "The Paper Lighthouse")),
        state("no_address", "unknown", |played| searched(played, "https://www.themoviedb.org/person/900001")),
        state("movie_on_its_way", "unknown", |played| {
            played.engine_is_slow();
            played.choose(IDENTITY_ID, "movie 900001");
            next(played);
        }),
        state("movie_too_long", "too-long", opened),
        state("copied_as_a_show", "copied-as-a-show", opened),
    ]
}

fn which_folder() -> Vec<Shown> {
    vec![
        state("which_folder", "folders", opened),
        state("which_folder_missing", "folders", next),
        state("which_folder_alone", "one-folder", opened),
        state("folder_gone", "folder-gone", opened),
    ]
}

fn which_version() -> Vec<Shown> {
    vec![
        state("which_version", "versions", opened),
        state("version_without_a_name", "versions", next),
        state("version_with_a_name", "versions", |played| {
            played.types("t02-00802 title", "Harbour Cut");
        }),
        state("version_chosen", "unjudged", opened),
        state("whole_movie", "too-short", opened),
        state("whole_movie_beside", "too-short-beside", opened),
        state("whole_copy", "whole-copy", opened),
        state("whole_copy_of_a_dvd", "dvd-copy", opened),
    ]
}

/// The video that the samples can play, and where its file is.
const VIDEO: &str = "t01-00801";

fn tracks() -> Vec<Shown> {
    const TRACK: &str = "t01-00801 sub 9";
    fn plays(played: &mut Rehearsal) {
        played.press(Press::Play { field: TRACK.to_string(), video: VIDEO.to_string() });
    }
    fn path(played: &Rehearsal) -> String {
        let Some(Body::Question(asked)) = played.page().map(|page| page.body) else { panic!("the question") };
        let lines = asked.open.into_iter().filter_map(|group| group.play?.path);
        lines.last().expect("the path stands there after Play")
    }
    vec![
        state("which_sound", "tracks", opened),
        state("which_sound_unfolded", "tracks", |played| {
            played.press(Press::Fold);
        }),
        state("which_subtitles", "kettles", opened),
        state("played", "kettles", plays),
        state("path_copied", "kettles", |played| {
            plays(played);
            let path = path(played);
            for wants in played.press(Press::CopyPath { field: TRACK.to_string(), path }) {
                let Wants::CopyText { page, field, .. } = wants else { panic!("the path is to be copied") };
                played.does(Did::Copied { page, field });
            }
        }),
        state("did_not_play", "kettles", |played| {
            plays(played);
            let job = played.page().expect("it is open").job;
            played.does(Did::Opened { id: 0, job, field: TRACK.to_string(), went: false });
        }),
        state("many_tracks", "tracks", next),
        state("many_tracks_unfolded", "tracks", |played| {
            next(played);
            played.press(Press::Fold);
        }),
        state_of("lines_of_other_letters", with_lines_of_other_letters(), opened),
    ]
}

/// The two tracks of `kettles` with lines in Hebrew, Arabic and Japanese. The first line has a name from left to right
/// in it and a number, the last one is long.
fn with_lines_of_other_letters() -> ReviewDoc {
    let lines: [&[&str]; 2] = [
        &["שמתי את הקומקום של Marmalade על האש, ב-7 בערב.", "هل وضعت الإبريق على النار؟", "やかんを火にかけて。"],
        &[
            "היא מעולם לא חזרה.",
            "كان ذلك قبل أن يصل المركب إلى الميناء، وكانت المصابيح كلها مضاءة، ولم يكن أحد يعرف من الذي وضع الإبريق \
             على النار.",
            "彼女は二度と戻らなかった。港の灯りはすべて消えていて、やかんだけがまだ静かに鳴っていた。",
        ],
    ];
    let mut doc = document("kettles");
    let tracks = doc.titles.iter_mut().flat_map(|title| &mut title.items);
    for (track, lines) in tracks.filter(|item| item.kind == ItemKind::Subtitle).zip(lines) {
        let lines = lines.iter().map(|line| Evidence { kind: "lines".to_string(), text: line.to_string() });
        track.evidence = lines.collect();
    }
    doc
}

/// Beside the file that is in the way of the first video.
const BOTH_FILES: &[(&str, &str)] = &[("folder", "new"), ("t01-00801 collision", "keep_both"), (DAMAGE_ID, "use")];
const NEW_FILE: &[(&str, &str)] = &[("folder", "new"), ("t01-00801 collision", "replace"), (DAMAGE_ID, "use")];

fn at_the_end() -> Vec<Shown> {
    vec![
        state("file_in_the_way", "file-there", opened),
        state("damaged", "damaged", opened),
        state("look_it_over", "everything", |played| to_the_end(played, BOTH_FILES)),
        state("file_replaced", "everything", |played| to_the_end(played, NEW_FILE)),
        // The video goes to another folder and back, so the file there has no answer any more.
        state("something_missing", "everything", |played| {
            to_the_end(played, BOTH_FILES);
            played.press(Press::Open(Step::Question(QuestionId::Folder)));
            played.choose("folder", "1");
            played.choose("folder", "new");
            played.press(Press::Open(Step::LookItOver));
        }),
        state("no_folder_for_movies", "no-library-folder", opened),
        state("nothing_asked", "nothing-asked", opened),
        state("sent", "nothing-asked", |played| {
            played.engine_is_slow();
            played.press(Press::Send);
        }),
    ]
}

fn second_questions() -> Vec<Shown> {
    vec![
        state("replace", "file-there", |played| {
            played.choose("t01-00801 collision", "replace");
            next(played);
        }),
        state("delete_not_known_yet", "everything", |played| {
            played.engine_is_slow();
            played.press(Press::Delete);
        }),
        state("delete", "everything", |played| {
            played.press(Press::Delete);
        }),
        state("deleted", "everything", |played| {
            played.press(Press::Delete);
            played.engine_is_slow();
            played.press(Press::Sure(true));
        }),
    ]
}

/// The page while it waits, and with a sentence about what happened.
fn without_an_answer() -> Vec<Shown> {
    let waits = |name: &'static str, engine: fn(&mut Rehearsal)| {
        let mut played = Rehearsal::not_opened(ReviewDoc { job: name.to_string(), ..document("kettles") });
        engine(&mut played);
        played.opens();
        (name, played.page().expect("it is open"))
    };
    vec![
        waits("waits", Rehearsal::engine_is_slow),
        waits("did_not_come", Rehearsal::engine_is_busy),
        state("movie_did_not_come", "unknown", |played| {
            played.engine_is_busy();
            played.choose(IDENTITY_ID, "movie 900001");
            next(played);
        }),
        // It was answered, and lazymkv asks once more.
        state("one_more_question", "damaged", |played| {
            played.choose(DAMAGE_ID, "use");
            next(played);
            played.press(Press::Send);
            played.opens();
        }),
        state("no_connection", "kettles", Rehearsal::is_cut_off),
    ]
}

/// The longest names that a disc and a library bring, with a word that is wider than the narrowest window.
fn long_names() -> Vec<Shown> {
    let of = |disc: &str| {
        let (_, file) = FILES.iter().find(|(name, _)| *name == disc).expect("the sample is there");
        // Only the names of the read document are others, wherever they stand. The file stays as it is.
        let file = file.replace("Seven Quiet Kettles", LONG_NAME).replace("KETTLES_D1", LONG_WORD);
        serde_json::from_str::<ReviewDoc>(&file).unwrap_or_else(|err| panic!("{disc}: {err}"))
    };
    let copied = |played: &mut Rehearsal| {
        played.press(Press::Play { field: "t01-00801 sub 9".to_string(), video: VIDEO.to_string() });
    };
    vec![
        state_of("long_names", of("guessed"), opened),
        state_of("long_names_of_folders", of("folders"), opened),
        state_of("long_names_played", of("kettles"), copied),
        state_of("long_names_of_files", of("file-there"), opened),
        state_of("long_names_replaced", of("everything"), |played| to_the_end(played, NEW_FILE)),
        state_of("long_names_deleted", of("everything"), |played| {
            played.press(Press::Delete);
        }),
    ]
}

const LONG_NAME: &str =
    "The Paper Lighthouse, the Seven Quiet Kettles and the Long Winter at Llanfairpwllgwyngyllgogerychwyrndrobwll";
const LONG_WORD: &str = "SEVEN_QUIET_KETTLES_AND_THE_PAPER_LIGHTHOUSE_D1";

// ---- A page at a moment of its own, for the tests ----

/// The page of a disc at some moment: what the conversation keeps for it.
#[cfg(test)]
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
    pub(crate) not_opened: BTreeSet<String>,
    pub(crate) copied: Option<(String, String)>,
    pub(crate) unfolded: bool,
    pub(crate) reached: Vec<QuestionId>,
    pub(crate) waits: bool,
}

#[cfg(test)]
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
            not_opened: BTreeSet::new(),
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
            not_opened: &self.not_opened,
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
#[cfg(test)]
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::super::{Group, PlayLine};
    use super::*;

    fn asked(page: &ReviewPage) -> Option<&Asked> {
        if let Body::Question(asked) = &page.body { Some(asked) } else { None }
    }

    /// Whether some state has a question that `is_it` says yes to.
    fn some(states: &[Shown], is_it: impl Fn(&Asked) -> bool) -> bool {
        states.iter().filter_map(|(_, page)| asked(page)).any(is_it)
    }

    fn folded_groups(asked: &Asked) -> impl Iterator<Item = &Group> {
        asked.folded.iter().filter(|folded| folded.is_open).flat_map(|folded| &folded.groups)
    }

    #[test]
    fn each_state_has_a_name_and_a_disc_of_its_own() {
        let states = states();
        let names: BTreeSet<&str> = states.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), states.len());
        for (name, page) in &states {
            assert_eq!(page.job, *name);
        }
        assert_eq!(states, super::states(), "they are the same each time");
        // None of them stands beside a state of the status page with the same name.
        assert!(crate::samples::samples().iter().all(|(name, _)| !names.contains(name)));
    }

    #[test]
    fn every_state_of_the_page_is_there() {
        let states = states();
        // Each kind of question, but for the episodes, which are asked in the text window.
        let mut kinds = [false; 6];
        let nows = states.iter().filter_map(|(_, page)| page.list.iter().find(|line| line.now));
        for now in nows {
            let Step::Question(id) = &now.step else { continue };
            let place = match id {
                QuestionId::Identity => 0,
                QuestionId::Folder => 1,
                QuestionId::Titles => 2,
                QuestionId::Sound(_) => 3,
                QuestionId::Subtitles(_) => 4,
                QuestionId::Collision(_) => 5,
                QuestionId::Damage => continue,
                QuestionId::Episodes => panic!("this is a show"),
            };
            kinds[place] = true;
        }
        assert_eq!(kinds, [true; 6]);
        let is_chosen = |group: &Group| group.answers.iter().any(|answer| answer.chosen);
        assert!(some(&states, |asked| asked.open.iter().any(is_chosen)));
        assert!(some(&states, |asked| asked.open.iter().any(|group| !group.answers.is_empty() && !is_chosen(group))));
        assert!(some(&states, |asked| asked.open.iter().any(|group| group.problem.is_some())));
        assert!(some(&states, |asked| asked.open.iter().any(|group| group.text.is_some())));
        // The search.
        let search = |is_it: fn(&super::super::Search) -> bool| some(&states, |a| a.search.as_ref().is_some_and(is_it));
        assert!(search(|search| search.waits && !search.text.is_empty()));
        assert!(search(|search| search.said.is_some()));
        assert!(search(|search| !search.text.is_empty() && search.said.is_none() && !search.waits));
        // The folded tracks, and thirty tracks in all.
        assert!(some(&states, |asked| asked.folded.as_ref().is_some_and(|folded| !folded.is_open)));
        assert!(some(&states, |asked| folded_groups(asked).count() > 20));
        // Play.
        let plays = |is_it: fn(&PlayLine) -> bool| {
            some(&states, |asked| asked.open.iter().filter_map(|group| group.play.as_ref()).any(is_it))
        };
        assert!(plays(|play| play.path.is_none()) && plays(|play| play.path.is_some() && !play.copied));
        assert!(plays(|play| play.copied));
        // The last page.
        let lasts = || {
            states.iter().filter_map(|(_, page)| match &page.body {
                Body::Last(last) => Some(last),
                _ => None,
            })
        };
        let missing = || lasts().filter_map(|last| last.missing.as_ref());
        assert!(missing().any(|lacks| lacks.at.is_some()) && missing().any(|lacks| lacks.folders));
        assert!(lasts().any(|last| last.missing.is_none()));
        assert!(lasts().any(|last| last.blocks.iter().flat_map(|block| &block.rows).any(|row| row.replaces)));
        // Both second questions, one of them while it is not known what would go.
        let sures = || {
            states.iter().filter_map(|(_, page)| match &page.body {
                Body::Sure(sure) => Some(sure),
                _ => None,
            })
        };
        assert!(["Keep it", "Go back"].iter().all(|no| sures().any(|sure| sure.no == *no)));
        assert!(sures().any(|sure| sure.waits) && sures().any(|sure| !sure.waits));
        // The wait, with and without a sentence, and what else is said above the question.
        let waits = |has_notice: bool| {
            states.iter().any(|(_, page)| page.body == Body::Wait && page.notice.is_some() == has_notice)
        };
        assert!(waits(true) && waits(false));
        let says = |again: bool| {
            states.iter().any(|(_, page)| page.notice.as_ref().is_some_and(|notice| notice.again == again))
        };
        assert!(says(true) && says(false));
        assert!(states.iter().any(|(_, page)| !page.sign.lit));
        assert!(states.iter().any(|(_, page)| page.buttons.iter().any(|button| button.waits)));
        // Letters from right to left, others that stand in no space, and a word wider than the narrowest window.
        let line = |is_in: fn(char) -> bool| {
            some(&states, |asked| asked.open.iter().flat_map(|group| &group.lines).any(|line| line.chars().any(is_in)))
        };
        assert!(line(|one| ('\u{5D0}'..='\u{5EA}').contains(&one)), "Hebrew");
        assert!(line(|one| ('\u{620}'..='\u{64A}').contains(&one)), "Arabic");
        assert!(line(|one| ('\u{3041}'..='\u{3096}').contains(&one)), "Japanese");
        assert!(states.iter().any(|(_, page)| page.sign.small.contains("Llanfairpwllgwyngyllgogerychwyrndrobwll")));
    }
}
