//! What the two proofs that a skip is safe share (the what-to-keep design, part 10.4): the one over made-up titles
//! (`keep::passes::proof`) and the one over the recorded ones (`lazymkv-dev`). Each decides a title with everything
//! that was found and again with only what `keep::passes` calls due. What is kept and what is asked must be equal, and
//! so must be the names, the flags and the order, but for the price of KO-5 (`Exception`).
//!
//! Not compared are the notes, the reason why a track was left out, what became of each word of the menu, how a
//! subtitle track was decided and its number of lines, the confidence, and the review's own list of the passes that are
//! `missing`: in a proof what is due is there.

use std::collections::{BTreeMap, BTreeSet};

use crate::audio::rule::Verdict;
use crate::disc::Title;
use crate::keep::{
    todays_answers, Answers, DeafSubtitles, FirstSubtitles, FirstTrack, KeepOrLeave, Language, SoundLanguages,
    SoundTracks, Standing, SubtitleLanguages, TitleFacts,
};
use crate::lang::{is_english, is_no_language, Wanted};
use crate::review::{Note, ReviewReason};
use crate::settings::Settings;
use crate::subtitle::text::{Decision, Role, COMMENTARY_NOTE};
use crate::tracks::audio::{AudioDecision, AudioFacts, AudioTrack};
use crate::tracks::layout::default_subtitle;
use crate::tracks::subtitle::{english_or_none, SubtitleDecision, SubtitleFacts, SubtitleTrack};
use crate::tracks::SubtitleRole;

/// Every language and every kind kept.
pub fn everything() -> Answers {
    Answers {
        sound_languages: SoundLanguages::Every,
        sound_tracks: SoundTracks::Every,
        commentaries: KeepOrLeave::Keep,
        sound_for_blind: KeepOrLeave::Keep,
        music_only: KeepOrLeave::Keep,
        picture_in_picture: KeepOrLeave::Keep,
        simpler_copy: KeepOrLeave::Keep,
        same_track_twice: KeepOrLeave::Keep,
        first_subtitles: FirstSubtitles::None,
        subtitle_languages: SubtitleLanguages::Every,
        subtitles_for_deaf: DeafSubtitles::Both,
        foreign_parts: KeepOrLeave::Keep,
        special_subtitles: KeepOrLeave::Keep,
        further_subtitles: KeepOrLeave::Keep,
        before_choices: false,
        ..Answers::before_choices(&Settings::default())
    }
}

/// Languages given by their codes, "own" for the film's own.
pub fn languages(codes: &[&str]) -> Vec<Language> {
    let language = |code: &&str| if *code == "own" { Language::Own } else { Language::Code(code.to_string()) };
    codes.iter().map(language).collect()
}

pub fn list(codes: &[&str]) -> SoundLanguages {
    SoundLanguages::List(languages(codes))
}

pub fn left_out_if(left_out: bool) -> KeepOrLeave {
    if left_out { KeepOrLeave::LeaveOut } else { KeepOrLeave::Keep }
}

/// Every combination of these many questions with two answers.
fn combinations<const QUESTIONS: usize>() -> impl Iterator<Item = [bool; QUESTIONS]> {
    (0..1_usize << QUESTIONS).map(|case| std::array::from_fn(|at| case >> at & 1 == 1))
}

/// The rules from before the choices as answers. Of all that the proofs try, they alone leave simpler copies, music and
/// picture in picture out.
fn todays() -> Answers {
    todays_answers().answers().expect("every question has its answer")
}

/// The answers for the sound that the proofs try: 96 with one answer on what plays first, and today's.
pub fn sound_answers(first_language: &Language, first_track: FirstTrack) -> Vec<Answers> {
    let lists = [&["own"][..], &["eng"], &["own", "eng"], &["own", "deu"], &["deu"]].map(list);
    let mut every = Vec::new();
    for sound_languages in [SoundLanguages::Every].into_iter().chain(lists) {
        every.extend(combinations().map(|[first, commentaries, blind, twice]| Answers {
            sound_languages: sound_languages.clone(),
            sound_tracks: if first { SoundTracks::First } else { SoundTracks::Every },
            commentaries: left_out_if(commentaries),
            sound_for_blind: left_out_if(blind),
            same_track_twice: left_out_if(twice),
            first_language: first_language.clone(),
            first_track,
            ..everything()
        }));
    }
    every.push(todays());
    every
}

/// The answers for the subtitles that the proofs try: 96, and today's. English ones show by themselves.
pub fn subtitle_answers() -> Vec<Answers> {
    let named = |codes: &[&str]| SubtitleLanguages::List(languages(codes));
    let mut every = Vec::new();
    for subtitle_languages in [SubtitleLanguages::Every, SubtitleLanguages::None, named(&["eng"]), named(&["own"])] {
        for subtitles_for_deaf in [DeafSubtitles::Both, DeafSubtitles::Ordinary, DeafSubtitles::ForDeaf] {
            every.extend(combinations().map(|[parts, special, further]| Answers {
                subtitle_languages: subtitle_languages.clone(),
                subtitles_for_deaf,
                foreign_parts: left_out_if(parts),
                special_subtitles: left_out_if(special),
                further_subtitles: left_out_if(further),
                first_subtitles: FirstSubtitles::Language(Language::Code("eng".to_string())),
                ..everything()
            }));
        }
    }
    every.push(todays());
    every
}

/// Why a part of the two decisions on a title is not compared: the price of KO-5, or a doubt that the menu alone would
/// raise about the only sound track or about one that is not in the file. Nothing else is left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Exception {
    /// The menu names the only sound track, simpler copies aside. The decision that reads the menu can ask about the
    /// main track for it, and the other one does not. Nothing else is left out.
    OnlySoundNamed,
    /// The menu names a track that MakeMKV removed as empty, and none that is left could be the main track. The
    /// decision knows nothing of the removal. So the one that reads the menu can ask about a main track that is not in
    /// the file. Nothing else is left out.
    RemovedNamed,
    /// Only the set of kept tracks and what is asked are compared.
    MenuNotRead,
    /// The order and the flags are not compared.
    LevelsNotMeasured,
    /// The names, the kinds and the flags of the English tracks are not compared, nor which of them shows by itself. A
    /// track without a language counts as English here.
    NotTimed,
    /// The decision with everything can ask more, for the track's language. The other one must not ask anything that it
    /// does not. It is always `NotTimed` too.
    NotRead,
    /// The names, the kinds and the flags of the tracks in another language than English are not compared, but which
    /// of them shows by itself is. `Change` says what of them differs. The pair is only under it when something
    /// does.
    OnlyCounted,
}

/// What the file's counts alone change of the kept subtitle tracks. All but the last one are about tracks in another
/// language than English, under `OnlyCounted`. `Name` stands alone; of the others a pair can have several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// Names, and no flag.
    Name,
    /// A track is flagged forced by the measure and not by the count.
    ForcedByMeasure,
    /// A track is flagged forced by the count and not by the measure.
    ForcedByCount,
    /// A track is flagged for the deaf by one of the two alone.
    ForDeaf,
    /// Another track shows by itself. No exception covers that.
    Default,
    /// Under `NotTimed`: another English track, or one without a language, shows by itself.
    EnglishDefault,
}

impl Change {
    fn words(self) -> &'static str {
        match self {
            Change::Name => "only the name differs",
            Change::ForcedByMeasure => "flagged forced by the measure and not by the count",
            Change::ForcedByCount => "flagged forced by the count and not by the measure",
            Change::ForDeaf => "the flag for the deaf differs",
            Change::Default => "the default flag differs",
            Change::EnglishDefault => "another English track shows by itself (KP4-R4, KP4-E26)",
        }
    }
}

impl Exception {
    /// The ruling that allows it, and when it holds.
    pub fn ruling(self) -> &'static str {
        match self {
            Exception::OnlySoundNamed => "KP4-R13, the menu names the only sound track, which is no reason for a map",
            Exception::RemovedNamed => "KP4-E23, the menu names a main track that is not in the file",
            Exception::MenuNotRead => "KP4-R13, the menu names a track while no map is due",
            Exception::LevelsNotMeasured => {
                "KO-5, the levels say something against an open or kept track that they were not due for"
            }
            Exception::NotTimed => "KP4-R4, two or more English tracks while every kind is kept",
            Exception::NotRead => {
                "KP4-E10, the text says that a track without a language is not English, while every language is kept"
            }
            Exception::OnlyCounted => {
                "KP4-R5, only the file's counts name and flag a track in another language than English"
            }
        }
    }

    /// Those that hold for the sound of a title that was decided with `all` and with `few`. The answers must be the
    /// ones that the ruling is about, so that a table that is wrong for others is no excuse.
    pub fn of_sound(
        facts: &TitleFacts,
        answers: &Answers,
        all: &AudioFacts<'_>,
        few: &AudioFacts<'_>,
    ) -> Vec<Exception> {
        let sounds = facts.sound.iter().filter(|sound| sound.standing != Standing::Simpler);
        let is_there = |stream: &u32| facts.sound.iter().any(|sound| sound.stream == *stream);
        // A main track without a language is none for the table, but it is in the file.
        let is_main_gone = facts.main.is_none() && facts.sound.iter().all(|sound| sound.language.is_some());
        let not_read = few.menu.is_empty() && !all.menu.is_empty();
        let mut named = Vec::new();
        named.extend((not_read && sounds.count() == 1).then_some(Exception::OnlySoundNamed));
        let is_gone_named = is_main_gone && !all.menu.keys().all(is_there);
        named.extend((not_read && is_gone_named).then_some(Exception::RemovedNamed));
        if answers.commentaries != KeepOrLeave::Keep || answers.sound_tracks != SoundTracks::Every {
            return named;
        }
        let not_read = all.menu.len() != few.menu.len() && answers.sound_for_blind == KeepOrLeave::Keep;
        let says_something = |stream: u32| {
            let verdict = all.verdicts.get(&stream);
            verdict.is_some_and(|verdict| !matches!(verdict, Verdict::Keep | Verdict::ReferenceUnclear))
        };
        let mut measurable = facts.sound.iter().filter(|sound| {
            matches!(sound.standing, Standing::Open | Standing::Kept)
                && sound.language.is_some()
                && facts.main.is_some_and(|(main, _)| main != sound.stream)
        });
        let not_measured = few.verdicts.is_empty() && measurable.any(|sound| says_something(sound.stream));
        let every = [(not_read, Exception::MenuNotRead), (not_measured, Exception::LevelsNotMeasured)];
        let every = every.into_iter().filter(|(holds, _)| *holds).map(|(_, exception)| exception);
        named.into_iter().chain(every).collect()
    }
}

/// The part of two decisions that is not equal, and how the one with everything and the one with what is due have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub part: &'static str,
    pub how: String,
}

/// `part` with both sides of it where they differ and `is_compared`.
fn differ<T: PartialEq + std::fmt::Debug>(part: &'static str, is_compared: bool, all: T, few: T) -> Option<Difference> {
    let how = || format!("{all:?} with everything, {few:?} with what is due");
    (is_compared && all != few).then(|| Difference { part, how: how() })
}

/// The first part in which two decisions on the sound differ, but for these exceptions.
pub fn sound_differs(all: &AudioDecision, few: &AudioDecision, but: &[Exception]) -> Option<Difference> {
    let is_read = !but.contains(&Exception::MenuNotRead);
    let is_ordered = is_read && !but.contains(&Exception::LevelsNotMeasured);
    let kept = |decision: &AudioDecision| -> BTreeSet<u32> { decision.kept.iter().map(|track| track.stream).collect() };
    // The menu can only add its own doubt about the main track, and that is not asked without a map.
    let is_named = but.contains(&Exception::OnlySoundNamed) || but.contains(&Exception::RemovedNamed);
    let is_doubted = is_named && all.doubted_by_menu && !few.doubted_by_menu;
    let asked = |decision: &AudioDecision| {
        let is_added = |review: &ReviewReason| {
            is_doubted && decision.doubted_by_menu && *review == ReviewReason::AudioReferenceUnclear
        };
        let reviews: Vec<_> = decision.reviews.iter().filter(|review| !is_added(review)).cloned().collect();
        (reviews, decision.in_doubt.clone())
    };
    let named = |decision: &AudioDecision| -> BTreeMap<u32, String> {
        decision.kept.iter().map(|track| (track.stream, track.name.clone())).collect()
    };
    let kinds = |decision: &AudioDecision| -> BTreeMap<u32, String> {
        decision.kept.iter().map(|track| (track.stream, format!("{:?}", track.kind))).collect()
    };
    let order = |decision: &AudioDecision| -> Vec<u32> { decision.kept.iter().map(|track| track.stream).collect() };
    let flags = |decision: &AudioDecision| -> Vec<(u32, bool, bool)> {
        let of = |track: &AudioTrack| (track.stream, track.default, track.original);
        decision.kept.iter().map(of).collect()
    };
    differ("sound: which tracks are kept", true, kept(all), kept(few))
        .or_else(|| differ("sound: what is asked, and of which tracks", true, asked(all), asked(few)))
        .or_else(|| {
            let part = "sound: whether the menu alone raises the doubt about the main track";
            differ(part, !is_doubted, all.doubted_by_menu, few.doubted_by_menu)
        })
        .or_else(|| differ("sound: the names", is_read, named(all), named(few)))
        .or_else(|| differ("sound: the kinds", is_read, kinds(all), kinds(few)))
        .or_else(|| differ("sound: the order", is_ordered, order(all), order(few)))
        .or_else(|| differ("sound: the flags (default, original)", is_ordered, flags(all), flags(few)))
        .or_else(|| differ("sound: something else of a kept track", is_ordered, &all.kept, &few.kept))
}

/// Whether a subtitle track in `language` is in another one than English. One without a language is not.
pub fn is_elsewhere(language: Option<&str>) -> bool {
    !english_or_none(language)
}

/// A language that the user could want to see first, and which track then shows by itself: with everything and with
/// what is due, and each time with sound in that language and with other sound.
type ShownOtherwise = (String, [[Option<u32>; 2]; 2]);

/// Two decisions on the subtitles of a title: with everything that was measured, and with what is due.
pub struct SubtitlePair<'a> {
    pub title: &'a Title,
    pub work: &'a Wanted,
    pub answers: &'a Answers,
    pub facts: &'a TitleFacts,
    /// Whether the subtitle pass is due.
    pub is_due: bool,
    /// Everything that was measured.
    pub measured: &'a SubtitleFacts<'a>,
    pub all: &'a SubtitleDecision,
    pub few: &'a SubtitleDecision,
}

impl SubtitlePair<'_> {
    /// Counts the pair as one of the title at `place` in the list. Gives the first part that differs, if one does, but
    /// for the exceptions that hold, and these.
    pub fn compare(&self, place: usize, tally: &mut Tally) -> (Option<Difference>, Vec<Exception>) {
        let shown = self.shown_otherwise();
        let (mut but, mut changed) = (self.exceptions(), self.changed_elsewhere(&shown));
        if !self.is_due && !changed.is_empty() {
            but.push(Exception::OnlyCounted);
        }
        if but.contains(&Exception::NotTimed) && shown.iter().any(|(first, _)| is_english(first)) {
            changed.insert(Change::EnglishDefault);
        }
        tally.add(&but);
        tally.changed(place, &changed);
        (self.differs(&but, &shown), but)
    }

    fn language(&self, stream: u32) -> Option<&str> {
        let found = self.title.streams.iter().find(|each| each.number == stream);
        found.and_then(|found| found.language.as_deref())
    }

    fn is_elsewhere(&self, stream: u32) -> bool {
        is_elsewhere(self.language(stream))
    }

    /// The exceptions for English tracks and those without a language. The answers must be the ones that the ruling is
    /// about, so that a table that is wrong for others is no excuse.
    fn exceptions(&self) -> Vec<Exception> {
        let answers = self.answers;
        let kinds = [answers.foreign_parts, answers.special_subtitles, answers.further_subtitles];
        let is_every_kind_kept =
            answers.subtitles_for_deaf == DeafSubtitles::Both && kinds.iter().all(|kind| *kind == KeepOrLeave::Keep);
        if self.is_due || !self.facts.timed || !is_every_kind_kept {
            return Vec::new();
        }
        let is_foreign = |(stream, read): (&u32, &Decision)| {
            let other_notes = [COMMENTARY_NOTE, Note::PartialSubtitleDropped.as_str()];
            let not_english = read.note.as_deref().is_some_and(|note| !other_notes.contains(&note));
            read.role == Role::Drop && not_english && is_no_language(self.language(*stream))
        };
        let not_read = answers.subtitle_languages == SubtitleLanguages::Every
            && self.facts.nameless
            && self.measured.text.is_some_and(|text| text.iter().any(is_foreign));
        [Exception::NotTimed].into_iter().chain(not_read.then_some(Exception::NotRead)).collect()
    }

    /// What differs of the kept tracks in another language than English.
    fn changed_elsewhere(&self, shown: &[ShownOtherwise]) -> BTreeSet<Change> {
        let mut changed = BTreeSet::new();
        let mut is_named = false;
        for one in self.all.kept.iter().filter(|track| self.is_elsewhere(track.stream)) {
            let Some(other) = self.few.kept.iter().find(|other| other.stream == one.stream) else {
                continue;
            };
            is_named |= (&one.name, one.role) != (&other.name, other.role);
            changed.extend((one.forced && !other.forced).then_some(Change::ForcedByMeasure));
            changed.extend((other.forced && !one.forced).then_some(Change::ForcedByCount));
            changed.extend((one.hearing_impaired != other.hearing_impaired).then_some(Change::ForDeaf));
        }
        let is_default = shown.iter().any(|(first, _)| !is_english(first));
        changed.extend(is_default.then_some(Change::Default));
        changed.extend((is_named && changed.is_empty()).then_some(Change::Name));
        changed
    }

    /// The languages that the user could want to see first and in which the two decisions let another track show by
    /// itself. The pair's own answer is only one of these: the decision reads it for the order of the languages alone,
    /// so that it need not be made again. Only a language of a track that changed can be one.
    fn shown_otherwise(&self) -> Vec<ShownOtherwise> {
        let places = |decision: &SubtitleDecision| -> BTreeMap<String, Vec<(u32, SubtitleRole)>> {
            let mut places: BTreeMap<String, Vec<(u32, SubtitleRole)>> = BTreeMap::new();
            for track in &decision.kept {
                let named = self.language(track.stream).filter(|_| self.is_elsewhere(track.stream));
                places.entry(named.unwrap_or(ENGLISH).to_string()).or_default().push((track.stream, track.role));
            }
            places
        };
        let (all, few) = (places(self.all), places(self.few));
        let languages: BTreeSet<&String> = all.keys().chain(few.keys()).collect();
        let shown = |first: &str, decision: &SubtitleDecision| {
            let first_subtitles = FirstSubtitles::Language(Language::Code(first.to_string()));
            let answers = Answers { first_subtitles, ..self.answers.clone() };
            [Some(first), None].map(|sound| default_subtitle(self.title, self.work, sound, decision, &answers))
        };
        let both = |first: &String| (first.clone(), [self.all, self.few].map(|decision| shown(first, decision)));
        let changed = languages.into_iter().filter(|first| all.get(*first) != few.get(*first));
        changed.map(both).filter(|(_, [all, few])| all != few).collect()
    }

    /// The first part that differs but for these exceptions.
    fn differs(&self, but: &[Exception], shown: &[ShownOtherwise]) -> Option<Difference> {
        let (all, few) = (self.all, self.few);
        let [is_timed, is_measured] =
            [Exception::NotTimed, Exception::OnlyCounted].map(|exception| !but.contains(&exception));
        let is_compared = |stream: u32| if self.is_elsewhere(stream) { is_measured } else { is_timed };
        let kept =
            |decision: &SubtitleDecision| -> BTreeSet<u32> { decision.kept.iter().map(|track| track.stream).collect() };
        let asked = |decision: &SubtitleDecision| (decision.reviews.clone(), decision.in_doubt.clone());
        let compared = |decision: &SubtitleDecision| -> Vec<SubtitleTrack> {
            decision.kept.iter().filter(|track| is_compared(track.stream)).cloned().collect()
        };
        let named = |decision: &SubtitleDecision| -> BTreeMap<u32, String> {
            compared(decision).into_iter().map(|track| (track.stream, track.name)).collect()
        };
        let kinds = |decision: &SubtitleDecision| -> BTreeMap<u32, SubtitleRole> {
            compared(decision).iter().map(|track| (track.stream, track.role)).collect()
        };
        let flags = |decision: &SubtitleDecision| -> BTreeMap<u32, [bool; 2]> {
            compared(decision).iter().map(|track| (track.stream, [track.forced, track.hearing_impaired])).collect()
        };
        // No count makes a track in another language a commentary or captions.
        let marks = |decision: &SubtitleDecision| -> BTreeMap<u32, [bool; 2]> {
            let marked = decision.kept.iter().filter(|track| is_timed || self.is_elsewhere(track.stream));
            marked.map(|track| (track.stream, [track.commentary, track.closed_captions])).collect()
        };
        // A track that is not compared stands elsewhere where it has another kind. All others keep their order.
        let role = |decision: &SubtitleDecision, stream: u32| {
            decision.kept.iter().find(|track| track.stream == stream).map(|track| track.role)
        };
        let order = |decision: &SubtitleDecision| -> Vec<u32> {
            let streams = decision.kept.iter().map(|track| track.stream);
            streams.filter(|stream| is_compared(*stream) || role(all, *stream) == role(few, *stream)).collect()
        };
        let mut shown = shown.iter().filter(|(first, _)| is_timed || !is_english(first));
        let asks_no_more = few.reviews.iter().all(|review| all.reviews.contains(review))
            && few.in_doubt.iter().all(|stream| all.in_doubt.contains(stream));
        let is_asked = !but.contains(&Exception::NotRead) || !asks_no_more;
        differ("subtitles: which tracks are kept", true, kept(all), kept(few))
            .or_else(|| differ("subtitles: what is asked, and of which tracks", is_asked, asked(all), asked(few)))
            .or_else(|| differ("subtitles: the names", true, named(all), named(few)))
            .or_else(|| differ("subtitles: the kinds", true, kinds(all), kinds(few)))
            .or_else(|| differ("subtitles: the order", true, order(all), order(few)))
            .or_else(|| differ("subtitles: the flags (forced, for the deaf)", true, flags(all), flags(few)))
            .or_else(|| differ("subtitles: the flags (commentary, captions)", true, marks(all), marks(few)))
            .or_else(|| {
                let (first, [all, few]) = shown.next()?;
                let part = "subtitles: which one shows by itself";
                differ(part, true, all, few).map(|difference| Difference {
                    how: format!("{first} first, with {first} and with other sound: {}", difference.how),
                    ..difference
                })
            })
    }
}

const ENGLISH: &str = "eng";

/// How many pairs of decisions were compared, and how they came out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub pairs: u64,
    /// The pairs that are not among them, since both sides read the same facts: there is nothing to compare.
    pub equal: u64,
    /// How many pairs each exception covers. One pair can be under two.
    pub exceptions: BTreeMap<Exception, u64>,
    /// What the file's counts alone change of the subtitles: in how many pairs, and at which places in the list their
    /// titles stand.
    pub changes: BTreeMap<Change, (u64, BTreeSet<usize>)>,
    /// What differs: in how many pairs, and the first of them, by the lowest place of its title.
    pub differences: BTreeMap<String, (u64, usize, String)>,
}

impl Tally {
    pub fn add(&mut self, exceptions: &[Exception]) {
        self.pairs += 1;
        for exception in exceptions {
            *self.exceptions.entry(*exception).or_default() += 1;
        }
    }

    fn changed(&mut self, place: usize, changed: &BTreeSet<Change>) {
        for change in changed {
            let (pairs, places) = self.changes.entry(*change).or_default();
            *pairs += 1;
            places.insert(place);
        }
    }

    /// Counts a pair that differs in `part`. `place` is its title's place in the list, and `pair` describes it.
    pub fn differs(&mut self, part: String, place: usize, pair: impl FnOnce() -> String) {
        let found = self.differences.entry(part).or_insert((0, usize::MAX, String::new()));
        found.0 += 1;
        if place < found.1 {
            (found.1, found.2) = (place, pair());
        }
    }

    /// The counts of both, whichever comes first.
    pub fn and(mut self, other: Tally) -> Tally {
        self.pairs += other.pairs;
        self.equal += other.equal;
        for (exception, count) in other.exceptions {
            *self.exceptions.entry(exception).or_default() += count;
        }
        for (change, (count, places)) in other.changes {
            let (pairs, own_places) = self.changes.entry(change).or_default();
            *pairs += count;
            own_places.extend(places);
        }
        for (part, (count, place, pair)) in other.differences {
            self.differs(part.clone(), place, || pair);
            self.differences.entry(part).and_modify(|found| found.0 += count - 1);
        }
        self
    }

    /// How many pairs differ.
    pub fn different(&self) -> u64 {
        self.differences.values().map(|(count, ..)| count).sum()
    }

    /// One line with the counts.
    pub fn line(&self) -> String {
        let covered = |(exception, count): (&Exception, &u64)| format!("; {count} under {}", exception.ruling());
        let exceptions: String = self.exceptions.iter().map(covered).collect();
        let of_change = |(change, (count, places)): (&Change, &(u64, BTreeSet<usize>))| {
            format!("{} in {count} (titles {places:?})", change.words())
        };
        let changes: Vec<String> = self.changes.iter().map(of_change).collect();
        let by = if changes.is_empty() { "" } else { "; by the counts: " };
        let changes = format!("{by}{}", changes.join(", "));
        format!(
            "{} pairs of decisions, {} of them differ{exceptions}{changes}; {} more with the same facts on both sides, \
             nothing to compare",
            self.pairs,
            self.different(),
            self.equal
        )
    }

    /// What differs, a text for each part with its first pair, the lowest place first.
    pub fn failures(&self) -> Vec<String> {
        let mut every: Vec<_> = self.differences.iter().collect();
        every.sort_by_key(|(_, (_, place, _))| *place);
        every.into_iter().map(|(part, (count, _, pair))| format!("{part}, {count} pairs. The first: {pair}")).collect()
    }

    /// Prints the counts, and fails where a pair differs.
    pub fn close(&self, of: &str) {
        println!("{of}: {}", self.line());
        assert!(self.differences.is_empty(), "{of}: {}\n{}", self.line(), self.failures().join("\n"));
    }
}
