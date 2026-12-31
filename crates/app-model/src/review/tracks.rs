//! Which sound tracks and which subtitles of a video are kept, and as what (the review page's design, parts 6.5 and
//! 6.6). A track is called by its place in the question, "Second track", and never by a number that could be taken for
//! the one that a player shows (RP-R11).

use lazymkv_core::disc::StreamKind;
use lazymkv_core::lang::{is_no_language, language_name};
use lazymkv_core::review_doc::{DocTitle, Item};
use lazymkv_core::review_facts::{Became, DocTrack};
use lazymkv_core::review_flow::{By, Does, Field, Question, QuestionId};
use lazymkv_core::review_words::{self, FiledTrack};
use lazymkv_core::tracks::SoundKind;

use super::{
    chosen, does, group, play, title_with, under_the_sign, your_answer, Asked, Folded, Group, PlayLine, View,
};
use crate::status::with_a_large_letter;
use crate::words::{filled, review as text};

/// Of so many tracks "Your answer" names each, and more are counted.
const NAMED: usize = 3;

/// The words for the places that have one.
const WHICH: [&str; 10] = [
    text::FIRST, text::SECOND, text::THIRD, text::FOURTH, text::FIFTH, text::SIXTH, text::SEVENTH, text::EIGHTH,
    text::NINTH, text::TENTH,
];

/// What differs between sound and subtitles.
struct Kind {
    stream: StreamKind,
    other: &'static str,
    others: &'static str,
    place: &'static str,
}

const SOUND: Kind = Kind {
    stream: StreamKind::Audio,
    other: text::OTHER_SOUND,
    others: text::OTHER_SOUNDS,
    place: text::PLACE_OF_SOUND,
};

const SUBTITLES: Kind = Kind {
    stream: StreamKind::Subtitles,
    other: text::OTHER_SUBTITLE,
    others: text::OTHER_SUBTITLES,
    place: text::PLACE_OF_SUBTITLES,
};

pub(super) fn asked(view: &View, question: &Question) -> Asked {
    let of = Tracks::of(view, question);
    // Where no reason is about a single track, the question is about the choice as a whole.
    let none_is_in_doubt = !question.fields.iter().any(|field| field.in_doubt);
    let (mut open, mut folded) = (Vec::new(), Vec::new());
    for (at, field) in question.fields.iter().enumerate() {
        let groups = if field.in_doubt || none_is_in_doubt { &mut open } else { &mut folded };
        groups.push(of.track(view, question, field, at + 1));
    }

    let mut said = under_the_sign(&review_words::says(view.flow, question), &[]);
    // The sentence has a movie in it. A show has a window of its own until its questions are on this page.
    if !view.flow.doc().tv && open.iter().filter(|group| !group.lines.is_empty()).count() > 1 {
        said.push(text::SAME_MOMENTS.to_string());
    }
    let name = match folded.len() {
        1 => of.kind.other.to_string(),
        number => filled(of.kind.others, &[("number", &number.to_string())]),
    };
    let folded = (!folded.is_empty()).then_some(Folded { name, is_open: view.unfolded, groups: folded });
    let your_answer = your_answer(of.says(view, question));
    Asked { said, open, folded, search: None, foot: Vec::new(), your_answer }
}

/// What the tracks of one question have in common.
struct Tracks<'a> {
    kind: &'a Kind,
    title: Option<&'a DocTitle>,
    /// The tracks of the kind that are kept with the answers so far. None where that is open: on a sheet for another
    /// movie, and where an answer to one track can change another one, which is `core`'s to say (`filed`).
    kept: Option<Vec<FiledTrack>>,
}

impl<'a> Tracks<'a> {
    fn of(view: &View<'a>, question: &Question) -> Tracks<'a> {
        let kind = if matches!(question.id, QuestionId::Sound(_)) { &SOUND } else { &SUBTITLES };
        // All tracks of a question are of one video; those of a group of episodes are the first one's.
        let title = question.fields.first().and_then(|field| title_with(view.flow.doc(), &field.id));
        let filed = title.and_then(|title| review_words::filed(view.flow, &title.key));
        let kept = filed.map(|filed| if kind.stream == StreamKind::Audio { filed.sound } else { filed.subtitles });
        Tracks { kind, title, kept }
    }

    /// The track of `field`, the one with this `number` in the question.
    fn track(&self, view: &View, question: &Question, field: &Field, number: usize) -> Group {
        let item = self.item(field);
        let track = item.and_then(|item| self.track_of(item));
        let evidence = |kind: &str| {
            let evidence = item.into_iter().flat_map(|item| &item.evidence).filter(|each| each.kind == kind);
            evidence.map(|each| each.text.clone()).collect::<Vec<String>>()
        };
        let lines = evidence("lines");
        let (mut about, mut room) = (Vec::new(), None);
        if let Some((item, track)) = item.zip(track) {
            about.push(review_words::track(track).name);
            match self.becomes(view, field, item, track) {
                Some(becomes) => about.push(becomes),
                None => room = became(view, question, field),
            }
        }
        if lines.is_empty() && !evidence("unread").is_empty() {
            about.push(text::NOT_READ.to_string());
        }
        let place = track.and_then(|track| track.place);
        let place = place.map(|place| filled(self.kind.place, &[("number", &place.to_string())]));
        let head = with_a_large_letter(&called(number));
        Group {
            name: name(&head, track),
            head: Some(head),
            about,
            room,
            lines,
            play: self.title.and_then(|title| play(view, title, &field.id)).map(|play| PlayLine { place, ..play }),
            ..group(view, question, field)
        }
    }

    fn item(&self, field: &Field) -> Option<&Item> {
        self.title.and_then(|title| title.items.iter().find(|item| item.id == field.id))
    }

    /// The track of `item`. An older or a newer engine can leave it out of the video's list, and the item has its
    /// answers all the same.
    fn track_of(&self, item: &Item) -> Option<&DocTrack> {
        let mut tracks = self.title?.tracks.iter();
        tracks.find(|track| track.kind == self.kind.stream && Some(track.stream) == item.stream)
    }

    /// What becomes of `track` with the answers so far, in `core`'s words. None after another answer about the track
    /// itself, which says it, and while nobody can tell.
    fn becomes(&self, view: &View, field: &Field, item: &Item, track: &DocTrack) -> Option<String> {
        let kept = self.kept.as_ref()?;
        if !is_as_decided(view, field, item) {
            return None;
        }
        let says = |first: bool, became: &Became| {
            review_words::track(&DocTrack { first, became: became.clone(), ..track.clone() }).became
        };
        let Some(now) = kept.iter().find(|each| each.stream == track.stream) else {
            return match &track.became {
                // It goes with the track that it is a copy of, which the user left out.
                Became::KeptSound { kind: Some(SoundKind::SimplerCopy) } => Some(text::GOES_WITH_ITS_TRACK.to_string()),
                Became::KeptSound { .. } | Became::KeptSubtitles { .. } => None,
                as_decided => Some(says(false, as_decided)),
            };
        };
        if now.plays_first {
            return Some(says(true, &track.became));
        }
        // It can be something else than before, as a copy of a track that is a commentary now. Of the movie's own sound
        // and of usual subtitles that had the first place nothing is said: whether they still have it can be open.
        now.what.clone().or_else(|| (!track.first).then(|| says(false, &track.became)))
    }

    // ---- Your answer ----

    /// Which tracks are kept and which are left out, the folded ones too, and which one plays first where the user
    /// chose that. While the answers can change other tracks, only those are spoken of whose answer the engine is told:
    /// it decides on any other one again. Empty while nothing is chosen.
    fn says(&self, view: &View, question: &Question) -> Vec<String> {
        let numbered = || question.fields.iter().zip(1..);
        let is_answered = |field: &Field| match self.kept {
            Some(_) => field.given.as_ref().is_some_and(|given| given.by == By::User),
            None => self.is_told(view, field),
        };
        let only_the_answered = self.kept.is_none() && question.fields.iter().any(is_answered);
        let spoken_of = numbered().filter(|(field, _)| !only_the_answered || is_answered(field));
        let tracks: Vec<(usize, bool)> =
            spoken_of.filter_map(|(field, number)| Some((number, self.is_kept(view, field)?))).collect();
        let have_words = tracks.iter().all(|(number, _)| which(*number).is_some());
        let parts = if tracks.len() <= NAMED && have_words { named(&tracks) } else { counted(&tracks) };
        let kept = (!parts.is_empty()).then(|| parts.join(", ") + ".");

        let is_chosen_first = |field: &Field| does(view, field) == Some(Does::PlayFirst) && is_answered(field);
        let first = numbered().find(|(field, _)| is_chosen_first(field)).map(|(_, number)| match which(number) {
            Some(which) => filled(text::PLAYS_FIRST, &[("which", which)]),
            None => filled(text::NUMBER_PLAYS_FIRST, &[("number", &number.to_string())]),
        });
        let has_others = only_the_answered && !question.fields.iter().all(is_answered);
        let others = has_others.then(|| text::CHOOSES_THE_OTHERS.to_string());
        kept.into_iter().chain(first).chain(others).collect()
    }

    /// Whether the engine is told of the answer of `field`.
    fn is_told(&self, view: &View, field: &Field) -> bool {
        let of = self.title.zip(self.item(field));
        of.is_some_and(|(title, item)| view.flow.told_of_a_track(title, item).is_some())
    }

    /// Whether the track of `field` is kept: by what the video gets, else by its answer.
    fn is_kept(&self, view: &View, field: &Field) -> Option<bool> {
        let track = self.item(field).and_then(|item| self.track_of(item));
        match self.kept.as_ref().zip(track) {
            Some((kept, track)) => Some(kept.iter().any(|each| each.stream == track.stream)),
            None => Some(!matches!(does(view, field)?, Does::LeaveOut | Does::LeaveOutAsCommentary)),
        }
    }
}

/// What the page said of the track of `field` before the user's answers took that away: what it would say without the
/// one about this track, or else without any to `question`. None if it said nothing.
fn became(view: &View, question: &Question, field: &Field) -> Option<String> {
    let said_without = |fields: &[&Field]| {
        let mut flow = view.flow.clone();
        fields.iter().for_each(|field| flow.take_back(&field.id));
        let questions = flow.questions();
        let question = questions.iter().find(|each| each.id == question.id)?;
        let field = question.fields.iter().find(|each| each.id == field.id)?;
        let view = View { flow: &flow, ..*view };
        let tracks = Tracks::of(&view, question);
        let item = tracks.item(field)?;
        tracks.becomes(&view, field, item, tracks.track_of(item)?)
    };
    let is_answered = |field: &&Field| field.given.as_ref().is_some_and(|given| given.by == By::User);
    let answered: Vec<&Field> = question.fields.iter().filter(is_answered).collect();
    let own = is_answered(&field).then(|| said_without(&[field])).flatten();
    own.or_else(|| if answered.is_empty() { None } else { said_without(&answered) })
}

/// Whether the answer of `field` leaves the track `item` as lazymkv decided.
fn is_as_decided(view: &View, field: &Field, item: &Item) -> bool {
    chosen(view, field).is_none_or(|chosen| match chosen.choice.map(|choice| choice.does) {
        Some(Does::KeepAsItIs) => true,
        // It makes such a track the movie's own sound.
        Some(Does::Keep) if item.special => false,
        _ => chosen.word == item.stands,
    })
}

/// What a screen reader says for a track: its head, and the language where the disc gives one that has a name.
fn name(head: &str, track: Option<&DocTrack>) -> String {
    let code = track.and_then(|track| track.language.as_deref()).filter(|code| !is_no_language(Some(code)));
    match code.and_then(language_name) {
        Some(language) => filled(text::TRACK_READS, &[("track", head), ("language", language)]),
        None => head.to_string(),
    }
}

/// What the track with this `number` is called within a sentence: "second track", "track 11".
fn called(number: usize) -> String {
    match which(number) {
        Some(which) => filled(text::TRACK, &[("which", which)]),
        None => filled(text::TRACK_NUMBER, &[("number", &number.to_string())]),
    }
}

fn which(number: usize) -> Option<&'static str> {
    WHICH.get(number.checked_sub(1)?).copied()
}

/// A part of the sentence for each track. `tracks`: their numbers, and whether each is kept.
fn named(tracks: &[(usize, bool)]) -> Vec<String> {
    let part = |(at, (number, is_kept)): (usize, &(usize, bool))| {
        let sentence = match (at, is_kept) {
            (0, true) => text::TRACK_IS_KEPT,
            (0, false) => text::TRACK_IS_LEFT_OUT,
            (_, true) => text::NEXT_IS_KEPT,
            (_, false) => text::NEXT_IS_LEFT_OUT,
        };
        Some(filled(sentence, &[("which", which(*number)?)]))
    };
    tracks.iter().enumerate().filter_map(part).collect()
}

/// How many are kept and how many are not.
fn counted(tracks: &[(usize, bool)]) -> Vec<String> {
    let kept = tracks.iter().filter(|(_, is_kept)| *is_kept).count();
    let left = tracks.len() - kept;
    let of = |sentence: &str, number: usize| filled(sentence, &[("number", &number.to_string())]);
    let kept_part = match kept {
        0 => None,
        1 => Some(text::ONE_TRACK_IS_KEPT.to_string()),
        _ => Some(of(text::TRACKS_ARE_KEPT, kept)),
    };
    let left_part = match (left, kept) {
        (0, _) => None,
        (1, 0) => Some(text::ONE_TRACK_IS_LEFT_OUT.to_string()),
        (_, 0) => Some(of(text::TRACKS_ARE_LEFT_OUT, left)),
        (1, _) => Some(text::ONE_IS_LEFT_OUT.to_string()),
        _ => Some(of(text::OTHERS_ARE_LEFT_OUT, left)),
    };
    kept_part.into_iter().chain(left_part).collect()
}
