//! Which sound tracks and which subtitles of a video are kept, and as what (the review page's design, parts 6.5 and
//! 6.6). A track is called by its place in the question, "Second track", and never by a number that could be taken for
//! the one that a player shows (RP-R11).

use lazymkv_core::disc::StreamKind;
use lazymkv_core::lang::{is_no_language, language_name};
use lazymkv_core::review_doc::{DocTitle, Item};
use lazymkv_core::review_facts::DocTrack;
use lazymkv_core::review_flow::{By, Does, Field, Question, QuestionId};
use lazymkv_core::review_words::{self, Filed};

use super::{
    chosen, does, group, play, title_with, under_the_sign, your_answer, Asked, Folded, Group, PlayLine, View,
};
use crate::status::with_a_large_letter;
use crate::words::{filled, review as text};

/// So many tracks are named one by one in "Your answer", and more are counted.
const NAMED: usize = 3;

/// The words for the places that have one.
const WHICH: [&str; 10] = [
    text::FIRST, text::SECOND, text::THIRD, text::FOURTH, text::FIFTH, text::SIXTH, text::SEVENTH, text::EIGHTH,
    text::NINTH, text::TENTH,
];

/// What differs between sound and subtitles.
struct Kind {
    stream: StreamKind,
    name: &'static str,
    name_bare: &'static str,
    other: &'static str,
    others: &'static str,
    place: &'static str,
}

const SOUND: Kind = Kind {
    stream: StreamKind::Audio,
    name: text::SOUND_TRACK,
    name_bare: text::SOUND_TRACK_BARE,
    other: text::OTHER_SOUND,
    others: text::OTHER_SOUNDS,
    place: text::PLACE_OF_SOUND,
};

const SUBTITLES: Kind = Kind {
    stream: StreamKind::Subtitles,
    name: text::SUBTITLE_TRACK,
    name_bare: text::SUBTITLE_TRACK_BARE,
    other: text::OTHER_SUBTITLE,
    others: text::OTHER_SUBTITLES,
    place: text::PLACE_OF_SUBTITLES,
};

pub(super) fn asked(view: &View, question: &Question) -> Asked {
    let doc = view.flow.doc();
    let kind = if matches!(question.id, QuestionId::Sound(_)) { &SOUND } else { &SUBTITLES };
    // All tracks of a question are of one video; those of a group of episodes are the first one's.
    let title = question.fields.first().and_then(|field| title_with(doc, &field.id));
    let of = Tracks {
        kind,
        title,
        filed: title.and_then(|title| review_words::filed(view.flow, &title.key)),
        play: title.and_then(|title| play(view, title)),
    };
    // Where no reason is about a single track, the question is about the choice as a whole.
    let none_is_in_doubt = !question.fields.iter().any(|field| field.in_doubt);
    let (mut open, mut folded) = (Vec::new(), Vec::new());
    for (at, field) in question.fields.iter().enumerate() {
        let groups = if field.in_doubt || none_is_in_doubt { &mut open } else { &mut folded };
        groups.push(of.track(view, question, field, at + 1));
    }

    let mut said = under_the_sign(&review_words::says(view.flow, question), &[]);
    // The sentence has a movie in it. A show has a window of its own until its questions are on this page.
    if !doc.tv && open.iter().filter(|group| !group.lines.is_empty()).count() > 1 {
        said.push(text::SAME_MOMENTS.to_string());
    }
    let name = match folded.len() {
        1 => kind.other.to_string(),
        number => filled(kind.others, &[("number", &number.to_string())]),
    };
    let folded = (!folded.is_empty()).then_some(Folded { name, is_open: view.unfolded, groups: folded });
    let your_answer = your_answer(says(view, question));
    Asked { said, open, folded, search: None, foot: Vec::new(), your_answer }
}

/// What the tracks of one question have in common.
struct Tracks<'a> {
    kind: &'a Kind,
    title: Option<&'a DocTitle>,
    /// What the video gets with the answers so far.
    filed: Option<Filed>,
    play: Option<PlayLine>,
}

impl Tracks<'_> {
    /// The track of `field`, the one with this `number` in the question.
    fn track(&self, view: &View, question: &Question, field: &Field, number: usize) -> Group {
        let item = self.title.and_then(|title| title.items.iter().find(|item| item.id == field.id));
        // An older or a newer engine can leave it out of the video's list. It has its answers all the same.
        let track = self.title.zip(item).and_then(|(title, item)| {
            title.tracks.iter().find(|track| track.kind == self.kind.stream && Some(track.stream) == item.stream)
        });
        let evidence = |kind: &str| {
            let evidence = item.into_iter().flat_map(|item| &item.evidence).filter(|each| each.kind == kind);
            evidence.map(|each| each.text.clone()).collect::<Vec<String>>()
        };
        let lines = evidence("lines");
        let mut about = Vec::new();
        if let Some((item, track)) = item.zip(track) {
            let words = review_words::track(track);
            about.push(words.name);
            about.extend(Some(words.became).filter(|_| self.stays(view, field, item, track)));
        }
        if lines.is_empty() && !evidence("unread").is_empty() {
            about.push(text::NOT_READ.to_string());
        }
        let place = track.and_then(|track| track.place);
        let place = place.map(|place| filled(self.kind.place, &[("number", &place.to_string())]));
        Group {
            head: Some(with_a_large_letter(&called(number))),
            name: self.name(track, number),
            about,
            lines,
            play: self.play.clone().map(|play| PlayLine { place, ..play }),
            ..group(view, question, field)
        }
    }

    /// The name for a screen reader. The number tells two tracks of one language apart.
    fn name(&self, track: Option<&DocTrack>, number: usize) -> String {
        let code = track.and_then(|track| track.language.as_deref()).filter(|code| !is_no_language(Some(code)));
        let number = number.to_string();
        match code.and_then(language_name) {
            Some(language) => filled(self.kind.name, &[("number", &number), ("language", language)]),
            None => filled(self.kind.name_bare, &[("number", &number)]),
        }
    }

    /// Whether what lazymkv decided about `track` is still what happens. It is not after another answer about the
    /// track, nor on a sheet for another movie, nor where an answer to another track may change it, which is `core`'s
    /// to say (`filed`).
    fn stays(&self, view: &View, field: &Field, item: &Item, track: &DocTrack) -> bool {
        let Some(filed) = &self.filed else { return false };
        let of_its_kind = if track.kind == StreamKind::Audio { &filed.sound } else { &filed.subtitles };
        let is_first_still = !track.first || of_its_kind.iter().any(|each| each.plays_first);
        let is_as_decided = chosen(view, field).is_none_or(|chosen| match chosen.choice.map(|choice| choice.does) {
            Some(Does::KeepAsItIs) => true,
            // It makes such a track the movie's own sound.
            Some(Does::Keep) if item.special => false,
            _ => chosen.word == item.stands,
        });
        is_first_still && is_as_decided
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

// ---- Your answer ----

/// Which tracks are kept and which are left out, the folded ones too, and which one plays first where the user chose
/// that. Empty while nothing is chosen.
fn says(view: &View, question: &Question) -> Vec<String> {
    let numbered = || question.fields.iter().zip(1..);
    let is_kept = |field: &Field| Some(!matches!(does(view, field)?, Does::LeaveOut | Does::LeaveOutAsCommentary));
    let tracks: Vec<(usize, bool)> =
        numbered().filter_map(|(field, number)| Some((number, is_kept(field)?))).collect();
    let parts = if question.fields.len() > NAMED { counted(&tracks) } else { named(&tracks) };
    let is_chosen_first = |field: &Field| {
        does(view, field) == Some(Does::PlayFirst) && field.given.as_ref().is_some_and(|given| given.by == By::User)
    };
    let first = numbered().find(|(field, _)| is_chosen_first(field)).map(|(_, number)| match which(number) {
        Some(which) => filled(text::PLAYS_FIRST, &[("which", which)]),
        None => filled(text::NUMBER_PLAYS_FIRST, &[("number", &number.to_string())]),
    });
    let kept = (!parts.is_empty()).then(|| parts.join(", ") + ".");
    kept.into_iter().chain(first).collect()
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
        (_, 0) => Some(of(text::TRACKS_ARE_LEFT_OUT, left)),
        (1, _) => Some(text::ONE_IS_LEFT_OUT.to_string()),
        _ => Some(of(text::OTHERS_ARE_LEFT_OUT, left)),
    };
    kept_part.into_iter().chain(left_part).collect()
}
