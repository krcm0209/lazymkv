//! What one kept video gets, before the user approves it: the tracks as a player will list them, with the answers so
//! far (the review page's design, part 6.10; RP-R12). The decision itself is made by the engine, with facts that the
//! sheet does not have. So this starts from what that decided and moves only what an answer moves, by the rules of
//! `tracks::audio` and `tracks::subtitle`, and says nothing where an answer leaves something open.

use crate::disc::StreamKind;
use crate::lang::norm_lang;
use crate::review_doc::{stands_as, DocTitle, HeldAs, Item, ItemKind};
use crate::review_facts::{Became, DocTrack};
use crate::review_flow::{By, Flow, AS_IT_IS, DEFAULT, KEEP};
use crate::tracks::audio::AudioDrop;
use crate::tracks::{SoundKind, SubtitleRole};

use super::title_of;
use super::tracks::{kept_sound, kept_subtitles, name};

/// What one kept video gets with the answers so far, for "Look it over" (RP-R12). Def: the plan for the review page of
/// a movie, task 2. Use: the desktop app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filed {
    /// The kept sound tracks, in the order in which a player lists them.
    pub sound: Vec<FiledTrack>,
    /// The kept subtitle tracks, in the same way.
    pub subtitles: Vec<FiledTrack>,
    /// How many sound tracks of the video are not kept.
    pub left_out_sound: usize,
    pub left_out_subtitles: usize,
}

/// One kept track in words. Def and Use as for `Filed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiledTrack {
    /// "English, for 8 speakers", as `track` has it.
    pub name: String,
    /// Whether a player starts with it. No track of a kind has it where only the engine can tell which one does, such
    /// as after the first one was left out and none was chosen (RP-R13).
    pub plays_first: bool,
    /// "It is kept as a commentary."; None for the movie's own sound and for the usual subtitles.
    pub what: Option<String>,
}

/// What the video `title` gets in the library. None where no track was judged for these answers: at a disc that was
/// copied whole, for another movie or show than the job's, and for a video that was to be left out. None also while
/// nothing says what becomes of a track, which a newer engine can bring about (`Became::Other`). Def: the plan for the
/// review page of a movie, task 2. Use: the desktop app.
pub fn filed(flow: &Flow, title: &str) -> Option<Filed> {
    let doc = flow.doc();
    let is_for_another =
        doc.built_for.as_ref().is_some_and(|built| built.another) || flow.identity() != doc.identity.tmdb;
    let title = title_of(doc, title).filter(|title| !title.tracks.is_empty())?;
    if doc.held == HeldAs::AfterCopy || is_for_another {
        return None;
    }
    let tracks = title.tracks.iter().filter(|track| track.kind != StreamKind::Video);
    let tracks = tracks.map(|track| judged(flow, title, track)).collect::<Option<Vec<Judged>>>()?;
    let sound = sound(&tracks);
    let subtitles = subtitles(&tracks);
    let first_sound = first_sound(&sound);
    let first_subtitles = first_subtitles(&tracks, first_sound);
    let all = |kind: StreamKind| tracks.iter().filter(|each| each.track.kind == kind).count();
    let is_first = |each: &Judged, first: Option<&Judged>| first.is_some_and(|first| first.stream() == each.stream());
    Some(Filed {
        left_out_sound: all(StreamKind::Audio) - sound.len(),
        left_out_subtitles: all(StreamKind::Subtitles) - subtitles.len(),
        sound: sound.iter().map(|each| each.filed(is_first(each, first_sound))).collect(),
        subtitles: subtitles.iter().map(|each| each.filed(is_first(each, first_subtitles))).collect(),
    })
}

/// What becomes of a track.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Goes {
    LeftOut,
    /// None: the movie's own sound.
    Sound(Option<SoundKind>),
    Subtitles { role: SubtitleRole, commentary: bool },
}

/// A track with what becomes of it by the answers so far.
#[derive(Clone, Copy)]
struct Judged<'a> {
    track: &'a DocTrack,
    goes: Goes,
    /// Whether the user's answer says something else than the decision did.
    changed: bool,
    /// The place among the kept sound tracks that an answer gives, from 0 (`AudioOverride::Keep`).
    pinned: Option<u32>,
    /// Whether the user gave it the first place.
    chosen_first: bool,
}

/// The track with the user's answer to it, else as it was decided. What was only passed says nothing new. None: nothing
/// says what becomes of it.
fn judged<'a>(flow: &Flow, title: &DocTitle, track: &'a DocTrack) -> Option<Judged<'a>> {
    let kind = if track.kind == StreamKind::Audio { ItemKind::Audio } else { ItemKind::Subtitle };
    let item = title.items.iter().find(|item| item.kind == kind && item.stream == Some(track.stream));
    let answer = item.and_then(|item| {
        let given = flow.track_answer(title, item).0.filter(|given| given.by == By::User)?;
        (given.word != AS_IT_IS && !stands_as(item, &given.word)).then_some((item, given.word.as_str()))
    });
    let Some((item, word)) = answer else {
        return Some(Judged { track, goes: decided(track)?, changed: false, pinned: None, chosen_first: false });
    };
    let goes = answered(item, word);
    let pinned = (goes == Goes::Sound(None)).then(|| item.order_if_kept.unwrap_or(u32::MAX));
    Some(Judged { track, goes, changed: true, pinned, chosen_first: word == DEFAULT })
}

fn decided(track: &DocTrack) -> Option<Goes> {
    Some(match &track.became {
        Became::KeptSound { kind } => Goes::Sound(*kind),
        Became::KeptSubtitles { role, commentary, .. } => Goes::Subtitles { role: *role, commentary: *commentary },
        Became::LeftOutSound { .. } | Became::LeftOutSubtitles { .. } => Goes::LeftOut,
        Became::Other => return None,
    })
}

/// What the user's `word` for the track `item` does.
fn answered(item: &Item, word: &str) -> Goes {
    let role = SubtitleRole::ALL.into_iter().find(|role| role.as_str() == word);
    match (item.kind, word) {
        (ItemKind::Audio, KEEP | DEFAULT) => Goes::Sound(None),
        (ItemKind::Audio, "commentary") if item.commentary_stays => Goes::Sound(Some(SoundKind::Commentary)),
        (ItemKind::Subtitle, "commentary") if item.commentary_stays => {
            Goes::Subtitles { role: SubtitleRole::Special, commentary: true }
        }
        (ItemKind::Subtitle, _) => role.map_or(Goes::LeftOut, |role| Goes::Subtitles { role, commentary: false }),
        _ => Goes::LeftOut,
    }
}

impl Judged<'_> {
    fn stream(&self) -> u32 {
        self.track.stream
    }

    /// The place that the decision gave the track, from 1.
    fn order(&self) -> u32 {
        self.track.order.unwrap_or(u32::MAX)
    }

    fn language(&self) -> String {
        norm_lang(self.track.language.as_deref())
    }

    /// Whether it is a simpler copy that was taken out of another track. One that has its track's kind does not say so,
    /// and is a track like any other here.
    fn is_a_copy(&self) -> bool {
        matches!(
            self.track.became,
            Became::KeptSound { kind: Some(SoundKind::SimplerCopy) }
                | Became::LeftOutSound { why: AudioDrop::Derived, .. }
        )
    }

    fn filed(&self, plays_first: bool) -> FiledTrack {
        let what = match self.goes {
            Goes::Sound(Some(kind)) => Some(kept_sound(Some(kind))),
            Goes::Subtitles { role, commentary } if role != SubtitleRole::Regular => {
                Some(kept_subtitles(role, commentary))
            }
            Goes::Sound(None) | Goes::Subtitles { .. } | Goes::LeftOut => None,
        };
        FiledTrack { name: name(self.track), plays_first, what: what.map(str::to_string) }
    }
}

// ---- The order ----

/// The kept sound tracks as `tracks::audio` orders them: the movie's own (`keep_orders`), then the others, with each
/// simpler copy right after its track (`add_special`).
fn sound<'a>(tracks: &[Judged<'a>]) -> Vec<Judged<'a>> {
    let mut all = of_kind(tracks, StreamKind::Audio);
    let languages = Languages::of(&all, |goes| match goes {
        Goes::Sound(kind) => Some(kind.is_none()),
        _ => None,
    });
    // Tracks that were left out all have the same place, and there the languages count first.
    all.sort_by_key(|each| (each.order(), languages.place(each), each.stream()));
    let (own, special): (Vec<Judged>, Vec<Judged>) =
        all.into_iter().filter(|each| each.goes != Goes::LeftOut).partition(|each| each.goes == Goes::Sound(None));
    let mut kept = in_their_places(own);
    // One that the user calls a commentary is that and nothing else (`tracks::audio::kinds_of`).
    let (mut copies, others): (Vec<Judged>, Vec<Judged>) =
        special.into_iter().partition(|each| each.is_a_copy() && !each.changed);
    kept.extend(with_the_new(others, |each| (languages.place(each), each.stream())));
    copies.sort_by_key(Judged::stream);
    // From the last copy to the first, so that two copies of one track stand behind it in the disc's order.
    for mut copy in copies.into_iter().rev() {
        let from = copied_from(tracks, &copy);
        let Some(at) = kept.iter().position(|each| Some(each.stream()) == from) else { continue };
        // A copy says what its track is.
        let is_one_of = |kind: &SoundKind| [copy.goes, kept[at].goes].contains(&Goes::Sound(Some(*kind)));
        copy.goes = Goes::Sound(SoundKind::ALL.into_iter().find(is_one_of));
        kept.insert(at + 1, copy);
    }
    kept
}

/// Each track that an answer gives a place takes the first free one at or after it, and the others fill the rest as
/// they stood.
fn in_their_places(own: Vec<Judged>) -> Vec<Judged> {
    let count = own.len();
    let (mut pinned, free): (Vec<Judged>, Vec<Judged>) = own.into_iter().partition(|each| each.pinned.is_some());
    pinned.sort_by_key(|each| each.pinned);
    let (mut pinned, mut free) = (pinned.into_iter().peekable(), free.into_iter());
    let next = |at: usize| match pinned.next_if(|each| each.pinned.is_some_and(|place| place as usize <= at)) {
        Some(due) => Some(due),
        None => free.next().or_else(|| pinned.next()),
    };
    (0..count).map_while(next).collect()
}

/// The track that `copy` was made from, as `tracks::audio::copied_from` finds it.
fn copied_from(tracks: &[Judged], copy: &Judged) -> Option<u32> {
    let may_be = |other: &&Judged| {
        let is_sound = other.track.kind == StreamKind::Audio && !other.is_a_copy();
        is_sound && other.stream() < copy.stream() && other.language() == copy.language()
    };
    tracks.iter().filter(may_be).map(Judged::stream).max()
}

/// The kept subtitle tracks as `tracks::subtitle::place_of` orders them: the further ones behind all others, then by
/// their language, then by what they are.
fn subtitles<'a>(tracks: &[Judged<'a>]) -> Vec<Judged<'a>> {
    let all = of_kind(tracks, StreamKind::Subtitles);
    let is_last = |role: SubtitleRole| matches!(role, SubtitleRole::Special | SubtitleRole::Further);
    let role = |goes: Goes| match goes {
        Goes::Subtitles { role, .. } => Some(role),
        _ => None,
    };
    let languages = Languages::of(&all, |goes| role(goes).map(|role| !is_last(role)));
    let kept: Vec<Judged> = all.into_iter().filter(|each| each.goes != Goes::LeftOut).collect();
    with_the_new(kept, |each| {
        let role = role(each.goes).unwrap_or(SubtitleRole::Further);
        (is_last(role), languages.place(each), role, each.stream())
    })
}

/// The tracks of `kind` in the order that the decision gave them.
fn of_kind<'a>(tracks: &[Judged<'a>], kind: StreamKind) -> Vec<Judged<'a>> {
    let mut all: Vec<Judged> = tracks.iter().filter(|each| each.track.kind == kind).copied().collect();
    all.sort_by_key(|each| (each.order(), each.stream()));
    all
}

/// `kept` with the tracks that the decision had elsewhere put in by `place`. The others stay as they stood.
fn with_the_new<'a, P: Ord>(kept: Vec<Judged<'a>>, place: impl Fn(&Judged<'a>) -> P) -> Vec<Judged<'a>> {
    let (new, mut list): (Vec<Judged>, Vec<Judged>) = kept.into_iter().partition(|each| each.changed);
    for each in new {
        let at = list.iter().position(|other| place(other) > place(&each)).unwrap_or(list.len());
        list.insert(at, each);
    }
    list
}

/// The languages of the tracks of one kind, in the user's order as far as the kept tracks show it.
struct Languages(Vec<String>);

impl Languages {
    /// `all`: in the decision's order. A finished file has two parts, each in the order of the languages: `is_front`
    /// says of a kept track whether it is in the first one. A language that no kept track has stands behind the others,
    /// in the disc's order.
    fn of(all: &[Judged], is_front: impl Fn(Goes) -> Option<bool>) -> Languages {
        let part = |front: bool| -> Vec<String> {
            let is_in_it = |each: &&Judged| decided(each.track).and_then(&is_front) == Some(front);
            all.iter().filter(is_in_it).map(Judged::language).collect()
        };
        let mut known: Vec<String> = Vec::new();
        for language in part(true) {
            if !known.contains(&language) {
                known.push(language);
            }
        }
        // One of the second part alone goes before the one that follows it there.
        let mut next = known.len();
        for language in part(false).into_iter().rev() {
            match known.iter().position(|one| *one == language) {
                Some(at) => next = at,
                None => known.insert(next, language),
            }
        }
        let mut by_disc: Vec<&Judged> = all.iter().collect();
        by_disc.sort_by_key(|each| each.stream());
        for language in by_disc.into_iter().map(Judged::language) {
            if !known.contains(&language) {
                known.push(language);
            }
        }
        Languages(known)
    }

    fn place(&self, track: &Judged) -> Option<usize> {
        self.0.iter().position(|one| *one == track.language())
    }
}

// ---- Which one plays first ----

/// The one that the user gave the first place, else the one that the decision did, while it is the movie's own sound
/// and an answer did not take away what it had that place by. `kept`: in their order.
fn first_sound<'a, 'b>(kept: &'b [Judged<'a>]) -> Option<&'b Judged<'a>> {
    let stays = |(at, each): &(usize, &Judged)| {
        // The very first one of the list plays first, or one that an earlier answer named.
        each.track.first && each.goes == Goes::Sound(None) && (*at == 0 || (!each.changed && each.order() != 1))
    };
    let chosen = kept.iter().find(|each| each.chosen_first);
    chosen.or_else(|| kept.iter().enumerate().find(stays).map(|(_, each)| each))
}

/// The one that the decision has the player turn on, while nothing that this hangs on changed: the sound that plays
/// first and the other subtitles in its language.
fn first_subtitles<'a, 'b>(tracks: &'b [Judged<'a>], sound: Option<&Judged>) -> Option<&'b Judged<'a>> {
    let first = tracks.iter().find(|each| each.track.kind == StreamKind::Subtitles && each.track.first)?;
    let before = tracks.iter().find(|each| each.track.kind == StreamKind::Audio && each.track.first)?;
    let is_changed = |each: &Judged| {
        each.changed && each.track.kind == StreamKind::Subtitles && each.language() == first.language()
    };
    let is_as_before = sound.is_some_and(|sound| sound.language() == before.language());
    (is_as_before && !tracks.iter().any(is_changed)).then_some(first)
}
