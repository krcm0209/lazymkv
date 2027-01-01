//! What one kept video gets, before the user approves it: the tracks as a player will list them, with the answers so
//! far (the review page's design, part 6.10; RP-R12). The decision itself is made by the engine, with facts that the
//! sheet does not have. So this starts from what that decided and moves only what an answer moves, by the rules of
//! `tracks::audio` and `tracks::subtitle`, and says nothing where an answer leaves something open.
//!
//! The decision runs again with the answers, and what it makes of one track can hang on another one: the same track
//! twice, one track for each language, a simpler copy, what the disc's menu says, subtitles of one kind alone. So
//! there is no list as soon as an answer can bring back a track that nobody answered, or take one away, by what the
//! sheet shows (`sound_hangs`, `subtitles_hang`). A track that the user said to leave as it stands is answered: the
//! decision holds it (RP-E82). The rest is left, and there the list can be wrong:
//! - that two tracks are the same one, unless one is left out for that. Once the user keeps the one, the other can go;
//!   its sound is in the file all the same.
//! - that a copy is one, where the disc, TheDiscDB or the menu gives it a kind of its own. One that has its track's
//!   kind is seen by its place and its format (`Sound::copy_goes`).
//! - what the measures suspect. With one track for each language a suspected one is not the one that is kept, and that
//!   ends once the track that they were measured against goes.
//! - that only the menu gave a kept track its kind, and what else it names where nothing on the sheet says so.
//! - with one track for each language, which one the rules put first: a track with more speakers is taken for it, and
//!   a less compressed one can stand before that.
//! - where no sound has a language, that a track which the menu left out can come back once the first one goes.
//! - the order: of two tracks that were both left out, of a language that no kept track has (`Languages::of`), where
//!   the user gave places in an earlier round, and where every track is kept and what the measures suspect of one ends
//!   with the track that they were measured against.

use crate::disc::StreamKind;
use crate::lang::{is_no_language, norm_lang};
use crate::review_doc::{stands_as, DocTitle, HeldAs, Item, ItemKind};
use crate::review_facts::{Became, DocTrack, Fact, NoOwnSound};
use crate::review_flow::{Flow, DEFAULT, KEEP};
use crate::tracks::audio::AudioDrop;
use crate::tracks::subtitle::SubtitleDrop;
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
    /// Which one it is, by the number of `DocTrack.stream`. It is never shown.
    pub stream: u32,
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
/// nothing says what becomes of a track: a newer engine can bring that about (`Became::Other`), and so can an answer to
/// another track (see the top of this file). Def: the plan for the review page of a movie, task 2. Use: the desktop
/// app.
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
    let facts = doc.points.iter().flat_map(|point| &point.facts).filter(|fact| fact.title() == Some(&title.key));
    if sound_hangs(&tracks, facts, doc.with_choices) || subtitles_hang(&tracks) {
        return None;
    }
    let sound = sound(&tracks);
    let subtitles = subtitles(&tracks);
    let first_sound = first_sound(&tracks, &sound);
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
    /// The user's answer, where it says something else than the decision did.
    said: Option<&'a str>,
    /// Whether the user's answer is what the decision did, which then stays so.
    held: bool,
    /// The place among the kept sound tracks that an answer gives, from 0 (`AudioOverride::Keep`).
    pinned: Option<u32>,
    /// Whether the user gave it the first place.
    chosen_first: bool,
}

/// The track with the user's answer to it, else as it was decided. What was only passed says nothing new. None: nothing
/// says what becomes of it.
fn judged<'a>(flow: &'a Flow, title: &DocTitle, track: &'a DocTrack) -> Option<Judged<'a>> {
    let kind = if track.kind == StreamKind::Audio { ItemKind::Audio } else { ItemKind::Subtitle };
    let item = title.items.iter().find(|item| item.kind == kind && item.stream == Some(track.stream));
    let answer = item.and_then(|item| Some((item, flow.told_of_a_track(title, item)?)));
    let as_decided = || {
        Some(Judged { track, goes: decided(track)?, said: None, held: false, pinned: None, chosen_first: false })
    };
    let Some((item, word)) = answer else { return as_decided() };
    let chosen_first = word == DEFAULT;
    if stands_as(item, word) {
        return Some(Judged { held: true, chosen_first, ..as_decided()? });
    }
    let goes = answered(item, word);
    let pinned = (goes == Goes::Sound(None)).then(|| item.order_if_kept.unwrap_or(u32::MAX));
    Some(Judged { track, goes, said: Some(word), held: false, pinned, chosen_first })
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

    fn is_changed(&self) -> bool {
        self.said.is_some()
    }

    /// Whether the user said nothing of it, so that an answer to another track can move it.
    fn is_open(&self) -> bool {
        !self.is_changed() && !self.held
    }

    /// Whether it is the movie's own sound with the answers.
    fn is_own(&self) -> bool {
        self.goes == Goes::Sound(None)
    }

    fn was_own(&self) -> bool {
        decided(self.track) == Some(Goes::Sound(None))
    }

    /// Why the decision left the sound track out.
    fn why(&self) -> Option<&AudioDrop> {
        match &self.track.became {
            Became::LeftOutSound { why, .. } => Some(why),
            _ => None,
        }
    }

    /// The place that the decision gave the track, from 1.
    fn order(&self) -> u32 {
        self.track.order.unwrap_or(u32::MAX)
    }

    /// The language that it counts for. Subtitles without one count as English (`tracks::subtitle::place_of`,
    /// `tracks::layout::default_subtitle`), and sound without one is in none.
    fn language(&self) -> String {
        let code = self.track.language.as_deref();
        match self.track.kind {
            StreamKind::Subtitles if is_no_language(code) => "eng".to_string(),
            _ => norm_lang(code),
        }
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
        FiledTrack { stream: self.stream(), name: name(self.track), plays_first, what: what.map(str::to_string) }
    }
}

// ---- What hangs on another track ----

/// Whether the answers can bring back a sound track that has none, or take one away. `with_choices`: whether the job
/// has answers on what to keep; one without them keeps every track of a language.
fn sound_hangs<'f>(tracks: &[Judged], mut facts: impl Iterator<Item = &'f Fact>, with_choices: bool) -> bool {
    let sound = Sound(of_kind(tracks, StreamKind::Audio));
    sound.twin_comes_back()
        || sound.another_is_picked(with_choices)
        || sound.copy_comes_back()
        || sound.copy_goes()
        || sound.menu_lets_go()
        || facts.any(|fact| sound.menu_takes(fact))
}

/// The sound tracks of a video, in the order of the decision.
struct Sound<'a>(Vec<Judged<'a>>);

impl<'a> Sound<'a> {
    fn changed(&self) -> impl Iterator<Item = &Judged<'a>> {
        self.0.iter().filter(|each| each.is_changed())
    }

    fn open(&self) -> impl Iterator<Item = &Judged<'a>> {
        self.0.iter().filter(|each| each.is_open())
    }

    fn find(&self, stream: u32) -> Option<&Judged<'a>> {
        self.0.iter().find(|each| each.stream() == stream)
    }

    /// Whether the track was the first of the movie's own sound in its language.
    fn was_in_front(&self, track: &Judged) -> bool {
        let first = self.0.iter().find(|each| each.was_own() && each.language() == track.language());
        first.is_some_and(|first| first.stream() == track.stream())
    }

    /// The languages whose first track an answer takes out of the movie's own sound. Tracks without a language are in
    /// none: they are all kept, and none of them is the main one.
    fn without_their_first(&self) -> Vec<String> {
        let gone = self.changed().filter(|each| !each.is_own() && self.was_in_front(each));
        gone.filter(|each| has_language(each.track)).map(Judged::language).collect()
    }

    /// Whether a track in `language` can now be the main one, which others are measured against
    /// (`tracks::audio::reference`): the first one in this language went, or all in another one did.
    fn can_have_the_main(&self, language: &str) -> bool {
        let stays = |gone: &str| self.0.iter().any(|each| each.is_own() && each.language() == gone);
        self.without_their_first().iter().any(|gone| gone == language || !stays(gone))
    }

    /// Whether the user has one track of the movie's own sound for each language (`sound_tracks: first`), as far as the
    /// sheet shows it.
    fn has_one_for_each(&self) -> bool {
        self.0.iter().any(|each| each.why() == Some(&AudioDrop::NotFirst))
    }

    /// A second copy is no copy any more: the track that it is a copy of is not kept as the movie's own sound, or it
    /// becomes the main track itself, which is never one (`tracks::audio::step_one`).
    fn twin_comes_back(&self) -> bool {
        self.0.iter().filter(|each| !each.is_own() && each.said != Some("drop")).any(|each| {
            let Some(AudioDrop::Duplicate { of }) = each.why() else { return false };
            self.find(*of).is_some_and(|first| {
                let is_main = || first.language() != each.language() && self.can_have_the_main(&each.language());
                (first.is_changed() && !first.is_own()) || is_main()
            })
        })
    }

    /// Of the tracks in one language another one is kept (`tracks::audio::first_tracks`): the first one went, or one
    /// that could be it is there again.
    fn another_is_picked(&self, with_choices: bool) -> bool {
        let gone = self.without_their_first();
        if self.open().any(|each| each.why() == Some(&AudioDrop::NotFirst) && gone.contains(&each.language())) {
            return true;
        }
        // That every track is kept shows only where one is that would not be: a second one in its language, or a copy.
        let second = |each: &Judged| each.was_own() && !self.was_in_front(each);
        let copy = |each: &Judged| decided(each.track) == Some(Goes::Sound(Some(SoundKind::SimplerCopy)));
        let has_every = !self.has_one_for_each() && self.0.iter().any(|each| second(each) || copy(each));
        if !with_choices || has_every {
            return false;
        }
        // A track that the disc marks, or that step 1 leaves out, does not become the first one by "keep".
        let can_be_first = |each: &&Judged| match each.why() {
            Some(why) => matches!(
                why,
                AudioDrop::Reviewed | AudioDrop::Remembered | AudioDrop::SaidCommentary | AudioDrop::Menu { .. }
            ),
            None => !each.was_own(),
        };
        let back = self.changed().filter(|each| each.is_own() && has_language(each.track)).filter(can_be_first);
        { back }.any(|each| {
            let mut others = self.open().filter(|other| other.is_own() && other.language() == each.language());
            others.any(|other| other.track.channels <= each.track.channels)
        })
    }

    /// A simpler copy is kept with its track (`tracks::audio::add_special`), and that one is kept now. Not where the
    /// user leaves copies out: with one track for each language, or when one is left out though its track was kept.
    fn copy_comes_back(&self) -> bool {
        let sources = self.0.iter().filter(|each| each.why() == Some(&AudioDrop::Derived));
        let sources: Vec<&Judged> = sources.filter_map(|copy| self.find(copied_from(&self.0, copy)?)).collect();
        let leaves_out = sources.iter().any(|from| decided(from.track) != Some(Goes::LeftOut));
        let is_back = |from: &&Judged| from.is_changed() && from.goes != Goes::LeftOut;
        !self.has_one_for_each() && !leaves_out && sources.iter().any(is_back)
    }

    /// The track of a copy goes, or is something else now. A copy of a commentary is called a commentary and not a
    /// copy: it is one of the same kind in another format, right behind its track.
    fn copy_goes(&self) -> bool {
        self.0.windows(2).any(|pair| {
            let [from, copy] = pair else { return false };
            let is_special = matches!(copy.goes, Goes::Sound(Some(kind)) if kind != SoundKind::SimplerCopy);
            let can_be_one = is_special
                && copy.is_open()
                && decided(from.track) == Some(copy.goes)
                && copied_from(&self.0, copy) == Some(from.stream())
                && from.track.codec != copy.track.codec;
            can_be_one && from.is_changed() && from.goes != copy.goes
        })
    }

    /// The menu's word takes no track away that would be the main one without it (`tracks::audio::apply_menu`), so one
    /// that it took is back once that is so.
    fn menu_lets_go(&self) -> bool {
        let is_open = |each: &&Judged| matches!(each.why(), Some(AudioDrop::Menu { .. }));
        self.open().filter(is_open).any(|each| self.can_have_the_main(&each.language()))
    }

    /// The menu names tracks that it could not take away, since it names the main one too, or since no other would be
    /// left. The user's word can settle that, and then the others go. The sheet does not say which ones those are.
    fn menu_takes(&self, fact: &Fact) -> bool {
        let is_settled = match fact {
            // The main one can be in a language that is not kept. Then it is the movie's own sound only by the answer.
            Fact::MenuOnMain { role: Some(_), .. } => {
                self.changed().any(|each| self.was_in_front(each) || (each.is_own() && !each.was_own()))
            }
            Fact::MenuOnMain { role: None, .. } => self.changed().next().is_some(),
            Fact::NoOwnSound { why: NoOwnSound::MenuSaysCommentary | NoOwnSound::MenuSaysForBlind, .. } => {
                self.changed().any(Judged::is_own)
            }
            _ => false,
        };
        let can_be_named = |each: &Judged| each.goes != Goes::LeftOut || each.why() == Some(&AudioDrop::NotFirst);
        is_settled && self.open().any(can_be_named)
    }
}

fn has_language(track: &DocTrack) -> bool {
    !is_no_language(track.language.as_deref())
}

/// The same for subtitles, where only the user who keeps one of the two kinds has it (`tracks::subtitle`): a track of
/// the other kind is left out while its language has one of the wanted kind. One that only the user calls that may not
/// count there: the rules can call it something else.
fn subtitles_hang(tracks: &[Judged]) -> bool {
    use SubtitleRole::{Regular, Sdh};
    let all = of_kind(tracks, StreamKind::Subtitles);
    let is = |goes: Option<Goes>, kind: SubtitleRole| {
        matches!(goes, Some(Goes::Subtitles { role, .. }) if role == kind)
    };
    let by_the_user = |each: &Judged| match &each.track.became {
        Became::KeptSubtitles { how, .. } => how == "reviewed" || how == "remembered",
        Became::LeftOutSubtitles { why, .. } => {
            matches!(why, SubtitleDrop::Reviewed | SubtitleDrop::Remembered | SubtitleDrop::SaidCommentary)
        }
        _ => false,
    };
    let left_out = |each: &Judged| match &each.track.became {
        Became::LeftOutSubtitles { why: SubtitleDrop::NotThatKind, role, .. } => *role,
        _ => None,
    };
    let seen = all.iter().find_map(left_out);
    all.iter().filter(|each| each.is_open()).any(|each| {
        let others: Vec<&Judged> = all.iter().filter(|other| other.language() == each.language()).collect();
        let hangs = |unwanted: SubtitleRole, wanted: SubtitleRole| {
            let were: Vec<&&Judged> = others.iter().filter(|other| is(decided(other.track), wanted)).collect();
            if left_out(each) == Some(unwanted) {
                // It is back once none of the wanted kind is left.
                return were.iter().any(|other| !is(Some(other.goes), wanted))
                    && !were.iter().any(|other| is(Some(other.goes), wanted) && !by_the_user(other));
            }
            // It stayed for want of the other kind, unless both are kept, and goes when the user calls a track that
            // again which they had taken out or called something else.
            is(Some(each.goes), unwanted)
                && seen.is_none_or(|seen| seen == unwanted)
                && were.iter().all(|other| by_the_user(other))
                && others.iter().any(|other| other.is_changed() && by_the_user(other) && is(Some(other.goes), wanted))
        };
        hangs(Regular, Sdh) || hangs(Sdh, Regular)
    })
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
        special.into_iter().partition(|each| each.is_a_copy() && !each.is_changed());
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
    let (new, mut list): (Vec<Judged>, Vec<Judged>) = kept.into_iter().partition(|each| each.is_changed());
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
    /// in the disc's order. That is a guess: the decision knows the user's order and can have it elsewhere, and so it
    /// can with one that only a track of the second part has.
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
fn first_sound<'a, 'b>(tracks: &[Judged], kept: &'b [Judged<'a>]) -> Option<&'b Judged<'a>> {
    let stays = |(at, each): &(usize, &Judged)| {
        // The very first one of the list plays first, or one that an earlier answer named.
        each.track.first && each.is_own() && (*at == 0 || (!each.is_changed() && each.order() != 1))
    };
    let chosen = kept.iter().find(|each| each.chosen_first);
    let decided = || kept.iter().enumerate().find(stays).map(|(_, each)| each);
    chosen.or_else(decided).or_else(|| first_beside_a_special(tracks, kept))
}

/// The same where a special track had the place, which it has only for want of the movie's own sound
/// (`review_doc::first_sound`). It keeps the place while no answer about sound says something new, and also after one
/// that keeps none of the movie's own sound and leaves this track the first one. It gives the place to a track that the
/// user keeps as the movie's own. Of several such ones nobody knows here which one that is.
fn first_beside_a_special<'a, 'b>(tracks: &[Judged], kept: &'b [Judged<'a>]) -> Option<&'b Judged<'a>> {
    let mut sound = tracks.iter().filter(|each| each.track.kind == StreamKind::Audio);
    let special = sound.clone().find(|each| each.track.first && !each.was_own())?;
    if !sound.any(Judged::is_changed) {
        return kept.iter().find(|each| each.stream() == special.stream());
    }
    let mut own = kept.iter().filter(|each| each.is_own());
    match own.next() {
        Some(only) => own.next().is_none().then_some(only),
        None => kept.first().filter(|first| first.stream() == special.stream() && !first.is_changed()),
    }
}

/// The one that the decision has the player turn on, while nothing that this hangs on changed: the sound that plays
/// first and the other subtitles in its language.
fn first_subtitles<'a, 'b>(tracks: &'b [Judged<'a>], sound: Option<&Judged>) -> Option<&'b Judged<'a>> {
    let first = tracks.iter().find(|each| each.track.kind == StreamKind::Subtitles && each.track.first)?;
    let before = tracks.iter().find(|each| each.track.kind == StreamKind::Audio && each.track.first)?;
    let is_changed = |each: &Judged| {
        each.is_changed() && each.track.kind == StreamKind::Subtitles && each.language() == first.language()
    };
    let is_as_before = sound.is_some_and(|sound| sound.language() == before.language());
    (is_as_before && !tracks.iter().any(is_changed)).then_some(first)
}
