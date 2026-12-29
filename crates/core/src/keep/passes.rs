//! Which measuring passes a title needs (the what-to-keep design, parts 10.1 and 10.2): `TitleFacts` holds what is
//! known of a title before anything is measured, and `passes` says from it and the user's answers which pass is due,
//! and why. A pass is skipped only when it is certain that nothing it finds changes what is kept or asked; in doubt it
//! runs. So a track that the user kept is measured like an open one, and the checksums are also due where a copy would
//! be measured against its twin, or where the menu could name a track with the main one's packets. `proof` tries this
//! on made-up titles. `PassesFile` is the table for one title as its folder keeps it, so that a decision knows what was
//! measured, and `asked_about` says which tracks the user is asked about when a result is missing (`MissingPass`). The
//! rulings KP4-R1 to KP4-R13 are plan 4's.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    own_language, Answers, DeafSubtitles, FirstSubtitles, Key, Language, Languages, SoundLanguages, SoundTracks,
    SubtitleLanguages,
};
use crate::codec::{Codec, Family};
use crate::disc::{Flags, Stream, StreamKind, Title};
use crate::lang::{is_no_language, norm_lang, Wanted};
use crate::menu::AudioRole;
use crate::remembered::AudioOverride;
use crate::tracks::audio::{
    decide_audio, group_of, reference_without, words_of, AudioDecision, AudioDrop, AudioFacts, LangGroup,
};
use crate::tracks::subtitle::step10_runs;
use crate::tracks::Counts;

/// A measuring pass, a row of the design's part 10.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pass {
    /// How loud each sound track is: it tells a commentary from the film's sound.
    Levels,
    /// A checksum of each sound track: equal for two tracks with the same packets.
    Checksums,
    /// When the subtitles show, and what they say.
    Subtitles,
    /// The map of the disc's menu, which agent mode makes.
    MenuMap,
}

impl Pass {
    /// Every pass, in the order of the design's table.
    pub const ALL: [Pass; 4] = [Pass::Levels, Pass::Checksums, Pass::Subtitles, Pass::MenuMap];

    /// What a pass is called in the log.
    pub fn name(self) -> &'static str {
        match self {
            Pass::Levels => "sound levels",
            Pass::Checksums => "sound checksums",
            Pass::Subtitles => "subtitle timing and reading",
            Pass::MenuMap => "menu map",
        }
    }
}

/// Whether a pass is due, and why it is or is not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Due {
    pub due: bool,
    pub why: &'static str,
}

/// A pass that was due for a title and has no result, as far as that leaves something to ask (KP4-R7).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MissingPass {
    pub pass: Pass,
    /// The scan streams that the user is asked about for it: those it was due for and that have no word of theirs.
    pub streams: Vec<u32>,
    /// Whether checksums are asked about only because the disc's menu names one of two tracks that look the same, which
    /// has a sentence of its own (KP4-E21). Left out when not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub for_menu: bool,
    /// Whether the menu then names both of them, each as something else (KP4-E24), which the sentence says. Left out
    /// when not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both_named: bool,
}

/// The file in a title's folder that says which passes it needed when it was measured.
pub const PASSES_FILE: &str = "passes.json";

/// The first key of that file, `form`: its name and version.
pub const PASSES_FORM: &str = "lazymkv passes v1";

/// Why the checksums are not due where nothing but the menu could use them and no map of it is made.
const NO_MENU: &str = "only the menu could name one of two tracks that look the same, and no menu map is made";

/// Why the menu map is not due in a job that has agent mode off.
const AGENT_MODE_OFF: &str = "agent mode is off, so no menu map is made";

/// What `passes.json` says of one pass.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub due: bool,
    /// Why it is due, or why it is not.
    pub why: String,
}

/// What `passes.json` says of the sound levels. `main` and `candidates` are the file's own track numbers, left out when
/// the levels are not due.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelsEntry {
    pub due: bool,
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<i64>,
}

/// What `passes.json` says of the sound checksums.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChecksumsEntry {
    pub due: bool,
    pub why: String,
    /// Whether they are due for nothing but the menu, which is so only in a job that has agent mode on. Left out when
    /// not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only_for_menu: bool,
}

/// The table for one title as `passes.json` holds it (KP4-R7): the one it was measured by, or the one that a decision
/// makes again. The what-to-keep design, part 10.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PassesFile {
    /// `PASSES_FORM`.
    pub form: String,
    /// Whether the passes of the tuning evidence were fixed for the title too, whatever is due (the setting
    /// `keep_tuning_evidence` at that time), so that a restart expects their files. Left out when not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub evidence: bool,
    pub levels: LevelsEntry,
    pub checksums: ChecksumsEntry,
    pub subtitles: Entry,
    pub menu_map: Entry,
}

impl PassesFile {
    /// The table for a title. `track` gives the file's own number of a scan stream; before there is a file, the scan's.
    pub fn of(answers: &Answers, facts: &TitleFacts, track: &dyn Fn(u32) -> i64) -> PassesFile {
        let table = passes(answers, facts);
        let entry = |pass: Pass| {
            let (_, Due { due, why }) = table[pass as usize];
            Entry { due, why: why.to_string() }
        };
        let [levels, checksums, subtitles, menu_map] = Pass::ALL.map(entry);
        let (main, candidates) = level_streams(answers, facts).unzip();
        let candidates = candidates.unwrap_or_default().into_iter().map(track).collect();
        PassesFile {
            form: PASSES_FORM.to_string(),
            evidence: false,
            levels: LevelsEntry { due: levels.due, why: levels.why, main: main.map(track), candidates },
            checksums: ChecksumsEntry {
                due: checksums.due,
                why: checksums.why,
                only_for_menu: compared_for(answers, facts) == Some(ComparedFor::Menu),
            },
            subtitles,
            menu_map,
        }
    }

    /// This table for a job that has agent mode off and gets no menu map: neither that one is due, nor are checksums
    /// that only the menu could use.
    pub fn without_menu(self) -> PassesFile {
        let mut passes = self;
        passes.menu_map = Entry { due: false, why: AGENT_MODE_OFF.to_string() };
        if passes.checksums.only_for_menu {
            passes.checksums = ChecksumsEntry { due: false, why: NO_MENU.to_string(), only_for_menu: false };
        }
        passes
    }

    /// Whether something in it is due for the menu, which is so only in a job that has agent mode on.
    pub fn waits_for_menu(&self) -> bool {
        self.menu_map.due || self.checksums.only_for_menu
    }

    pub fn due(&self, pass: Pass) -> bool {
        match pass {
            Pass::Levels => self.levels.due,
            Pass::Checksums => self.checksums.due,
            Pass::Subtitles => self.subtitles.due,
            Pass::MenuMap => self.menu_map.due,
        }
    }

    /// Why the pass is due, or why it is not.
    pub fn why(&self, pass: Pass) -> &str {
        match pass {
            Pass::Levels => &self.levels.why,
            Pass::Checksums => &self.checksums.why,
            Pass::Subtitles => &self.subtitles.why,
            Pass::MenuMap => &self.menu_map.why,
        }
    }

    /// Whether enough was measured for `now`: the same main track, no further candidate, and no pass that is due only
    /// there. The menu map is not asked about, since it is made for the disc and not for one title.
    pub fn covers(&self, now: &PassesFile) -> bool {
        [Pass::Levels, Pass::Checksums, Pass::Subtitles].into_iter().all(|pass| self.covers_pass(pass, now))
    }

    /// `covers` for one pass.
    pub fn covers_pass(&self, pass: Pass, now: &PassesFile) -> bool {
        let measured = &self.levels;
        let asked = &now.levels;
        !now.due(pass)
            || (self.due(pass)
                && (pass != Pass::Levels
                    || (measured.main == asked.main
                        && asked.candidates.iter().all(|track| measured.candidates.contains(track)))))
    }
}

/// What is certain of a sound track before anything is measured. `sound_tracks` is left aside, so a track that only
/// "one for each language" leaves out is not `Out`; and while nobody knows the film's own language, every language
/// counts as chosen (KP4-R2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    /// Not marked, in a chosen language.
    Open,
    /// Not marked, without a language.
    NoLanguage,
    /// In a language that is not chosen.
    NotChosen,
    /// Kept by the user's "keep", in whatever language. The word takes every mark away (KP1-R4, KP4-E9).
    Kept,
    /// Marked, or called a commentary by the user, and kept by its answer.
    Settled,
    /// Left out whatever is measured.
    Out,
    /// A simpler copy, kept or not: it counts with its track.
    Simpler,
}

/// What the language of the main track is, the one that the others are measured against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MainIs {
    /// The film's own, and it is chosen.
    Own,
    /// One that is not chosen. While nobody knows the film's own language, one that a list without it does not name.
    LeftOut,
    /// Another chosen one, or any while nobody knows the film's own and the answers would keep that.
    Other,
}

/// One sound track of a title.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    /// The scan stream.
    pub stream: u32,
    pub standing: Standing,
    /// Whether the user gave it a word, "keep", "commentary" or "drop", in this job's review or for an earlier rip.
    /// What lazymkv's rules wrote down for that one is no word of the user's (KP4-E19).
    pub answered: bool,
    /// As `lang::norm_lang` gives it; None for a track without a language.
    pub language: Option<String>,
    /// Whether a verdict on it would count: it is in a chosen language, in English or in the film's own. While nobody
    /// knows that one, it can be any (KP4-R2).
    pub judged: bool,
    /// The file's name for its format; before there is a file, the scan's.
    pub format: String,
    pub counts: Counts,
}

/// What the table reads of a title.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleFacts {
    /// Every sound track that the file has, in scan order.
    pub sound: Vec<Sound>,
    /// The main track with what its language is; None where no track in a language could be it.
    pub main: Option<(u32, MainIs)>,
    /// Whether English subtitles are chosen. While nobody knows the film's own language, that one can be English.
    pub english: bool,
    /// Whether they are and the title has two or more that can be told apart (`step10_runs`).
    pub timed: bool,
    /// Whether one of these names no language: the text can say that it is not English (KP4-E10).
    pub nameless: bool,
}

/// By scan stream, a track's format name in the file (`MkvTrack.codec`) and its counts. Empty before there is a file.
pub type FileTracks = BTreeMap<u32, (String, Counts)>;

impl TitleFacts {
    /// The facts of a title. `audio` gives TheDiscDB's descriptions, ffprobe's profiles and the user's words; what was
    /// measured or read from a menu is not looked at. `removed` are the streams that MakeMKV removed as empty.
    pub fn read(
        title: &Title,
        work: &Wanted,
        audio: &AudioFacts<'_>,
        removed: &BTreeSet<u32>,
        file: &FileTracks,
        answers: &Answers,
    ) -> TitleFacts {
        let own_unknown = own_language(work).is_none();
        let marks = AudioFacts {
            ffprobe_profile: audio.ffprobe_profile.clone(),
            discdb: audio.discdb,
            remembered: audio.remembered,
            reviewed: audio.reviewed,
            ..AudioFacts::default()
        };
        let mut every_track = Answers { sound_tracks: SoundTracks::Every, ..answers.clone() };
        if own_unknown {
            every_track.sound_languages = SoundLanguages::Every;
        }
        let decision = decide_audio(title, work, &marks, &every_track);
        let words = words_of(title, audio);
        let chosen = Languages::of_sound(answers, work);
        let sound_of = |stream: &Stream| {
            let (format, counts) =
                file.get(&stream.number).cloned().unwrap_or_else(|| (stream.codec_long.clone(), Counts::default()));
            let word = words.get(&stream.number);
            Sound {
                stream: stream.number,
                standing: standing_of(stream, word.map(|(word, _)| word), &decision),
                answered: word.is_some_and(|(_, by_user)| *by_user),
                language: language_of(stream).map(|code| norm_lang(Some(code))),
                judged: language_of(stream)
                    .is_some_and(|code| own_unknown || group_of(Some(code), work, &chosen) != LangGroup::NoLanguage),
                format,
                counts,
            }
        };
        let mut streams = title.streams_of(StreamKind::Audio);
        streams.retain(|stream| !removed.contains(&stream.number));
        let sound: Vec<Sound> = streams.iter().map(|stream| sound_of(stream)).collect();
        // The decision's own reference, so that the two never differ. Where MakeMKV removed that one, the next one by
        // the same rule stands in for it, also in a language that is left out. The decision then sees another main
        // track than its own, and asks. It knows nothing of the removal, so where the answers keep the removed track
        // the remux fails, as it always did (KP4-E23). A list with the film's own language can have no reference while
        // nobody knows that language: the first open track then stands in for it (KP4-R2).
        let gone: Vec<u32> = removed.iter().copied().collect();
        let main = reference_without(title, work, audio, answers, &gone).or_else(|| {
            let open = sound.iter().find(|sound| own_unknown && sound.standing == Standing::Open);
            open.map(|sound| sound.stream)
        });
        let main = main.and_then(|main| {
            let stream = streams.iter().find(|stream| stream.number == main)?;
            Some((main, main_is(language_of(stream)?, work, answers)))
        });
        let names_own =
            matches!(&answers.subtitle_languages, SubtitleLanguages::List(list) if list.contains(&Language::Own));
        let english = Languages::of_subtitles(answers, work).contains("eng") || (own_unknown && names_own);
        let timed = english && step10_runs(title, removed);
        let subtitles = title.streams_of(StreamKind::Subtitles);
        let nameless =
            subtitles.iter().any(|stream| language_of(stream).is_none() && !removed.contains(&stream.number));
        TitleFacts { sound, main, english, timed, nameless: timed && nameless }
    }

    /// The tracks that the levels could say something of: beside `main` the open ones and those the user kept, where a
    /// verdict counts. A kept one can hold the place that another track of its language then loses, a doubt about it is
    /// asked about, and the content rule measures a suspected track again, against the first one of its language. A
    /// track that is kept by its answer is never measured.
    fn in_question(&self, main: u32) -> Vec<u32> {
        let asked = self.sound.iter().filter(|sound| {
            matches!(sound.standing, Standing::Open | Standing::Kept) && sound.judged && sound.stream != main
        });
        asked.map(|sound| sound.stream).collect()
    }

    /// Whether another track could have the main one's packets, so that the menu's word on it would count as its word
    /// on the main one (KP1-E16), whatever became of it. Not one the user gave a word: that settles it (KP1-E18).
    fn has_one_like_the_main(&self) -> bool {
        let main = self.main.and_then(|(main, _)| self.sound.iter().find(|sound| sound.stream == main));
        let like = |main: &Sound| {
            self.sound.iter().any(|other| other.stream != main.stream && !other.answered && alike(main, other))
        };
        main.is_some_and(like)
    }

    /// Whether two tracks that would both be kept could have the same packets, whatever their kinds and languages.
    fn has_two_alike(&self) -> bool {
        any_two_alike(self.sound.iter().filter(|sound| self.would_be_kept(sound)))
    }

    /// Whether a track is kept as far as is known. While nobody knows the film's own language, the main track is open
    /// also where no answer could keep it.
    fn would_be_kept(&self, sound: &Sound) -> bool {
        match sound.standing {
            Standing::Open => self.main != Some((sound.stream, MainIs::LeftOut)),
            Standing::NoLanguage | Standing::Kept | Standing::Settled => true,
            Standing::NotChosen | Standing::Out | Standing::Simpler => false,
        }
    }
}

/// A track's language code; None for one that names no language.
fn language_of(stream: &Stream) -> Option<&str> {
    stream.language.as_deref().filter(|code| !is_no_language(Some(code)))
}

/// What is certain of a stream by `decision`, which knows the marks and the user's `word` alone.
fn standing_of(stream: &Stream, word: Option<&AudioOverride>, decision: &AudioDecision) -> Standing {
    let kept_by_word = matches!(word, Some(AudioOverride::Keep { .. }));
    // The user's word says what the track is: with "keep" or "commentary" it is no simpler copy any more (KP1-R4).
    if stream.flags.has(Flags::DERIVED) && !kept_by_word && word != Some(&AudioOverride::Commentary) {
        return Standing::Simpler;
    }
    if let Some((_, why)) = decision.dropped.iter().find(|(dropped, _)| *dropped == stream.number) {
        return if *why == AudioDrop::UnwantedLanguage { Standing::NotChosen } else { Standing::Out };
    }
    if kept_by_word {
        Standing::Kept
    } else if decision.kept.iter().any(|track| track.stream == stream.number && track.kind.is_some()) {
        Standing::Settled
    } else if language_of(stream).is_none() {
        Standing::NoLanguage
    } else {
        Standing::Open
    }
}

/// What the main track's language `code` is. A list that names the film's own language leaves no main track out: while
/// nobody knows that language, it can be this one.
fn main_is(code: &str, work: &Wanted, answers: &Answers) -> MainIs {
    if !Languages::of_sound(answers, work).contains(code) && !answers.sound_languages.hold_the_own() {
        MainIs::LeftOut
    } else if Language::Own.covers(code, work) {
        MainIs::Own
    } else {
        MainIs::Other
    }
}

/// Whether two tracks have the same format, bytes and frames as far as the file says. A count that is missing tells
/// nothing apart (the design's part 10.2).
fn alike(one: &Sound, other: &Sound) -> bool {
    let same = |one: Option<u64>, other: Option<u64>| one.is_none() || other.is_none() || one == other;
    one.format == other.format
        && same(one.counts.bytes, other.counts.bytes)
        && same(one.counts.frames, other.counts.frames)
}

fn any_two_alike<'a>(sound: impl Iterator<Item = &'a Sound>) -> bool {
    let sound: Vec<&Sound> = sound.collect();
    sound.iter().enumerate().any(|(at, one)| sound[at + 1..].iter().any(|other| alike(one, other)))
}

/// Which passes a title needs, one entry for each, in the order of `Pass::ALL`. The what-to-keep design, part 10.1.
pub fn passes(answers: &Answers, facts: &TitleFacts) -> Vec<(Pass, Due)> {
    Pass::ALL.into_iter().map(|pass| (pass, due(pass, answers, facts))).collect()
}

/// The main track and the tracks to measure against it, ascending, when the levels are due.
pub fn level_streams(answers: &Answers, facts: &TitleFacts) -> Option<(u32, Vec<u32>)> {
    let (main, is) = facts.main?;
    let asked = facts.in_question(main);
    // With the main track in a language that is left out, a lone commentary could be filed as the film's sound.
    let matters = levels_matter(answers) || is == MainIs::LeftOut;
    (matters && !asked.is_empty()).then_some((main, asked))
}

/// How many events a subtitle track has by the file's counts (KP4-R3): half its frames, rounded up, for a Blu-ray's
/// (PGS), which has about two for each event, and its frames for every other kind.
pub fn counted_events(codec: &Codec, counts: Counts) -> Option<usize> {
    let frames = counts.frames?;
    let events = if codec.family == Family::Pgs { frames.div_ceil(2) } else { frames };
    usize::try_from(events).ok()
}

fn left_out(answers: &Answers, key: Key) -> bool {
    answers.keeps(key) == Some(false)
}

/// Whether the answers treat a commentary that nothing marks in another way than the film's sound.
fn levels_matter(answers: &Answers) -> bool {
    left_out(answers, Key::Commentaries) || answers.sound_tracks == SoundTracks::First
}

/// Whether the answers treat a track in another way when the menu names it.
fn menu_matters(answers: &Answers) -> bool {
    levels_matter(answers) || left_out(answers, Key::SoundForBlind)
}

/// Whether the answers do not keep every kind of subtitles. The text can put any kind in doubt, so a kind that is left
/// out counts also beside "both" for the deaf.
fn subtitles_matter(answers: &Answers) -> bool {
    let kinds = [Key::ForeignParts, Key::SpecialSubtitles, Key::FurtherSubtitles];
    answers.subtitles_for_deaf != DeafSubtitles::Both || kinds.into_iter().any(|key| left_out(answers, key))
}

/// Whether the answers name the languages of the subtitles, so that a track in another one is left out.
fn subtitles_named(answers: &Answers) -> bool {
    matches!(answers.subtitle_languages, SubtitleLanguages::List(_))
}

/// Whether two of the tracks that the levels are due for could have the same packets, the main one among them. Without
/// the checksums the content rule would then measure a second copy again, against its own twin, and only note it.
fn measures_two_alike(answers: &Answers, facts: &TitleFacts) -> bool {
    level_streams(answers, facts).is_some_and(|(main, asked)| {
        any_two_alike(facts.sound.iter().filter(|sound| sound.stream == main || asked.contains(&sound.stream)))
    })
}

/// What a due sound pass without a result leaves to the user (KP4-R7): the tracks in scan order, of those it is about
/// the ones without a word of theirs (KP3-R13). Where there are none, nothing is left to ask. For the subtitles
/// `tracks::subtitle::unsettled` says it. A menu map that is not made asks nothing (KP4-R9). The levels tell two tracks
/// apart, so a word on one of them leaves the other in question, the main one too, unless its language is left out
/// (KP4-E17). `named` are the tracks that the menu map calls a commentary or a track for blind viewers. Of two tracks
/// that look the same it has to name one alone, or each as something else: else nobody needs to know whether they are
/// the same (KP4-E21, KP4-E24). None asks as if it named one of every two.
pub fn asked_about(
    pass: Pass,
    answers: &Answers,
    facts: &TitleFacts,
    named: Option<&BTreeMap<u32, AudioRole>>,
) -> MissingPass {
    let sound: Vec<&Sound> = facts.sound.iter().collect();
    let measured = level_streams(answers, facts);
    let is_candidate = |sound: &Sound| measured.as_ref().is_some_and(|(_, asked)| asked.contains(&sound.stream));
    let is_main = |sound: &Sound| facts.main.is_some_and(|(main, _)| main == sound.stream);
    let mut open = BTreeSet::new();
    let (mut for_menu, mut both_named) = (false, false);
    match pass {
        Pass::Levels => {
            let main_stays = facts.main.is_some_and(|(_, is)| is != MainIs::LeftOut);
            let is_asked =
                |sound: &Sound| is_candidate(sound) || (is_main(sound) && main_stays && measured.is_some());
            open.extend(sound.iter().filter(|sound| !sound.answered && is_asked(sound)).map(|sound| sound.stream));
        }
        Pass::Checksums => {
            if left_out(answers, Key::SameTrackTwice) {
                // Of two copies the later one is left out.
                let kept: Vec<&Sound> = sound.iter().copied().filter(|sound| facts.would_be_kept(sound)).collect();
                open.extend(open_twins(&kept, |_, later| !later.answered));
            }
            if sound.iter().any(|sound| !sound.answered && is_candidate(sound)) {
                let compared: Vec<&Sound> =
                    sound.iter().copied().filter(|sound| is_main(sound) || is_candidate(sound)).collect();
                open.extend(open_twins(&compared, |_, _| true));
            }
            if why_menu(answers, facts).is_some() {
                let differ = |one: &Sound, other: &Sound| {
                    named.is_none_or(|named| named.get(&one.stream) != named.get(&other.stream))
                };
                let could_be_both = |one: &Sound, other: &Sound| {
                    differ(one, other) && ((is_main(one) && !other.answered) || (is_main(other) && !one.answered))
                };
                let twins = open_twins(&sound, could_be_both);
                for_menu = open.is_empty() && !twins.is_empty();
                let is_named = |sound: &Sound| named.is_some_and(|named| named.contains_key(&sound.stream));
                let one_is_not = |one: &Sound, other: &Sound| {
                    could_be_both(one, other) && !(is_named(one) && is_named(other))
                };
                both_named = for_menu && open_twins(&sound, one_is_not).is_empty();
                open.extend(twins);
            }
        }
        Pass::Subtitles | Pass::MenuMap => {}
    }
    let streams = sound.iter().map(|sound| sound.stream).filter(|stream| open.contains(stream)).collect();
    MissingPass { pass, streams, for_menu, both_named }
}

/// Of each two tracks of `sound`, an earlier and a later one, that are `alike` and that `asks` is true for, the ones
/// without a word of the user.
fn open_twins(sound: &[&Sound], asks: impl Fn(&Sound, &Sound) -> bool) -> Vec<u32> {
    let mut open = Vec::new();
    for (at, later) in sound.iter().enumerate() {
        for earlier in sound[..at].iter().filter(|earlier| alike(earlier, later) && asks(earlier, later)) {
            open.extend([earlier, later].into_iter().filter(|each| !each.answered).map(|each| each.stream));
        }
    }
    open
}

/// One row of the table: `why` the pass is due, if it is; else whether that is for the answers or for the title.
fn due(pass: Pass, answers: &Answers, facts: &TitleFacts) -> Due {
    let (matters, why) = match pass {
        Pass::Levels => (levels_matter(answers), why_levels(answers, facts)),
        Pass::Checksums => {
            let why = compared_for(answers, facts).map(|compared| match compared {
                ComparedFor::Copies => "two tracks have the same format and size, and a second copy would be left out",
                ComparedFor::Levels => {
                    "two tracks have the same format and size, and a copy must not be measured against its twin"
                }
                ComparedFor::Menu => "two tracks have the same format and size, and the menu can name one of them",
            });
            (left_out(answers, Key::SameTrackTwice), why)
        }
        Pass::Subtitles => {
            let matters = facts.english && subtitles_matter(answers);
            let why = if matters && facts.timed {
                Some("there are two or more tracks, and the answers do not keep every kind")
            } else if subtitles_named(answers) && facts.nameless {
                Some("one of the tracks names no language, and its text can say that it is not English")
            } else {
                None
            };
            (matters, why)
        }
        Pass::MenuMap => (menu_matters(answers), why_menu(answers, facts)),
    };
    match why {
        Some(why) => Due { due: true, why },
        None if matters => Due { due: false, why: "this title has no tracks it could tell apart" },
        None => Due { due: false, why: "the answers treat all it could tell apart alike" },
    }
}

/// What the checksums are due for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ComparedFor {
    /// A second copy would be left out.
    Copies,
    /// A copy would be measured against its twin.
    Levels,
    /// The menu can name one of two that look the same.
    Menu,
}

/// The first of them that holds, so `Menu` says that nothing else needs the checksums.
fn compared_for(answers: &Answers, facts: &TitleFacts) -> Option<ComparedFor> {
    if left_out(answers, Key::SameTrackTwice) && facts.has_two_alike() {
        Some(ComparedFor::Copies)
    } else if measures_two_alike(answers, facts) {
        Some(ComparedFor::Levels)
    } else {
        let is_for_menu = why_menu(answers, facts).is_some() && facts.has_one_like_the_main();
        is_for_menu.then_some(ComparedFor::Menu)
    }
}

/// The languages that the player of the disc's menu gets, for the sound and for the subtitles (the what-to-keep
/// design, part 9.2): `first_language` and `first_subtitles` as three-letter codes, spelled as `norm_lang` does.
/// English stands in for "none", and for the film's own language while nobody knows that.
pub fn menu_languages(answers: &Answers, work: &Wanted) -> (String, String) {
    let code = |language: &Language| match language {
        Language::Own => own_language(work).and_then(|codes| codes.first().cloned()),
        Language::Code(code) => Some(code.clone()),
    };
    let player = |language: Option<&Language>| norm_lang(Some(&language.and_then(code).unwrap_or("eng".to_string())));
    let subtitles = match &answers.first_subtitles {
        FirstSubtitles::None => None,
        FirstSubtitles::Language(language) => Some(language),
    };
    (player(Some(&answers.first_language)), player(subtitles))
}

fn why_levels(answers: &Answers, facts: &TitleFacts) -> Option<&'static str> {
    level_streams(answers, facts)?;
    Some(if left_out(answers, Key::Commentaries) {
        "a commentary that nothing marks would be left out, and one of these tracks could be one"
    } else if answers.sound_tracks == SoundTracks::First {
        "only one track of each language stays, and it must not be a commentary"
    } else {
        "the movie's own language is left out or not known, and a commentary must not pass for the movie's sound"
    })
}

/// KP4-R12 and KP4-R13. With one sound track the menu could only doubt the one sound there is. The menu can also name a
/// marked track that is kept, so any track that would be kept is enough for the first row, and it need not be open.
fn why_menu(answers: &Answers, facts: &TitleFacts) -> Option<&'static str> {
    if facts.sound.iter().filter(|sound| sound.standing != Standing::Simpler).count() < 2 {
        return None;
    }
    let nameless = facts.sound.iter().any(|sound| sound.standing == Standing::NoLanguage);
    let has_a_word = |sound: &Sound| sound.answered || sound.standing == Standing::Kept;
    let mut kept_by_word = facts.sound.iter().filter(|sound| has_a_word(sound) && facts.would_be_kept(sound));
    let doubts_the_kept = match facts.main {
        Some((_, MainIs::LeftOut)) => true,
        // A track without a language can stand for the film's own sound (KP1-R8), unless the menu names it.
        Some((_, MainIs::Other)) => nameless,
        // The same beside a track that the user kept in a language that is not chosen, which is no main track.
        None => nameless && kept_by_word.any(|sound| sound.language.is_some()),
        Some((_, MainIs::Own)) => false,
    };
    if menu_matters(answers) && (doubts_the_kept || facts.sound.iter().any(|sound| facts.would_be_kept(sound))) {
        Some("the menu can name a track that the answers leave out")
    } else if doubts_the_kept {
        Some("the menu can say that a kept track is not the movie's sound")
    } else {
        None
    }
}

#[cfg(test)]
mod proof;

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use serde_json::{json, Value};

    use super::*;
    use crate::audio::rule::Verdict;
    use crate::codec::codec;
    use crate::disc::{disc, Title};
    use crate::keep::{
        Answers, DeafSubtitles, FirstSubtitles, FirstTrack, KeepOrLeave, Language, SoundLanguages, SoundTracks,
        SubtitleLanguages,
    };
    use crate::lang::wanted_languages;
    use crate::recording::files::MkvTrack;
    use crate::remembered::{signature, AudioOverride, AudioOverrideEntry, By};
    use crate::review::ReviewReason;
    use crate::robot::parse;
    use crate::testsupport::scan_text;
    use crate::testsupport::skips::{everything, languages, left_out_if, list};
    use crate::tracks::audio::AudioFacts;
    use crate::tracks::Counts;

    /// `everything()` with these sound languages.
    fn sound_in(languages: SoundLanguages) -> Answers {
        Answers { sound_languages: languages, ..everything() }
    }

    /// One made-up track: its language ("" for none), its format and its flags (attribute 22).
    pub(super) type Track = (&'static str, &'static str, &'static str);

    /// Title 0 of a made-up Blu-ray: a video stream, then these tracks, numbered from 1. "DTS" ranks before "DD", and
    /// "PGS", "VobSub" and "CC" are subtitle tracks.
    pub(super) fn title_of(tracks: &[Track]) -> Title {
        let mut streams = vec![vec![(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, "Mpeg4 AVC High@L4.1")]];
        let stereo_or_mono = |channels| {
            vec![(1, "Audio"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "192 Kb/s"), (14, channels)]
        };
        for &(language, format, flags) in tracks {
            let mut attrs = match format {
                "DTS" => vec![(1, "Audio"), (5, "A_DTS"), (6, "DTS"), (7, "DTS"), (13, "1.5 Mb/s"), (14, "6")],
                "DD" => vec![(1, "Audio"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "448 Kb/s"), (14, "6")],
                "DD stereo" => stereo_or_mono("2"),
                "DD mono" => stereo_or_mono("1"),
                "MA stereo" => {
                    vec![(1, "Audio"), (5, "A_DTS"), (6, "DTS-HD MA"), (7, "DTS-HD Master Audio"), (14, "2")]
                }
                "PGS" => vec![(1, "Subtitles"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")],
                "VobSub" => vec![(1, "Subtitles"), (5, "S_VOBSUB"), (6, ""), (7, "Dvd Subtitles")],
                "CC" => vec![(1, "Subtitles"), (5, "S_CC608/DVD"), (6, "CC"), (7, "Closed Captions")],
                _ => panic!("{format} is not a format of these tests"),
            };
            if !language.is_empty() {
                attrs.push((3, language));
            }
            attrs.push((22, flags));
            streams.push(attrs);
        }
        let numbered: Vec<(u32, &[(u32, &str)])> =
            streams.iter().enumerate().map(|(number, attrs)| (number as u32, attrs.as_slice())).collect();
        let attrs: &[(u32, &str)] = &[(9, "1:40:00"), (16, "00800.mpls"), (26, "1")];
        let text = scan_text(&[(1, "Blu-ray disc")], &[(0, attrs, numbered.as_slice())]);
        disc(&parse(&text)).unwrap().titles[&0].clone()
    }

    /// The user's word on one track.
    type Word = Option<(u32, AudioOverride)>;

    pub(super) const KEEP: AudioOverride = AudioOverride::Keep { order: None, default: false };

    /// What is known of a title before there is a file, for a film whose TMDb original language is `original`.
    fn facts_of(title: &Title, original: Option<&str>, word: &Word, answers: &Answers) -> TitleFacts {
        let reviewed: BTreeMap<u32, AudioOverride> = word.iter().cloned().collect();
        let audio = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
        TitleFacts::read(title, &wanted_languages(original), &audio, &BTreeSet::new(), &FileTracks::new(), answers)
    }

    fn standings(facts: &TitleFacts) -> Vec<Standing> {
        facts.sound.iter().map(|sound| sound.standing).collect()
    }

    /// When a pass is due: whatever the answers are, or with these ones only.
    #[derive(Clone, Copy, Debug)]
    enum Cell {
        Never,
        Always,
        /// `commentaries` out, or `first`.
        L,
        /// `same_track_twice` out.
        C,
        /// Commentaries or sound for the blind out, or `first`.
        M,
        /// Not every kind of subtitles is kept.
        T,
    }

    const ALIKE: &str = "the answers treat all it could tell apart alike";
    const NO_TRACKS: &str = "this title has no tracks it could tell apart";

    /// `cell` as the table's answer: `when` says whether the answers `pass` waits for are given, `why` why it is due.
    fn cell_is(cell: Cell, when: bool, why: &'static str) -> Due {
        match cell {
            Cell::Always => Due { due: true, why },
            Cell::L | Cell::C | Cell::M | Cell::T if when => Due { due: true, why },
            _ => Due { due: false, why: if when { NO_TRACKS } else { ALIKE } },
        }
    }

    #[test]
    fn every_answer_and_every_title_shape_gives_the_cell_written_here() {
        use Cell::*;
        let every = everything;
        let german = || sound_in(list(&["deu"]));
        let (own, other, left_out) = (Some(MainIs::Own), Some(MainIs::Other), Some(MainIs::LeftOut));
        /// The levels, the checksums and the menu map. The checksums have three reasons, of which the first that holds
        /// is given: a second copy that would be left out, a copy that would be measured against its twin, and the
        /// menu's word on one of two.
        type Cells = (Cell, [Cell; 3], Cell);
        // The shape, the film's language, the answers beside the ones tried, the tracks, the user's word, what the main
        // track is, and the cells. Two tracks of one format are alike: no count is known.
        type Shape = (&'static str, Option<&'static str>, Answers, Vec<Track>, Word, Option<MainIs>, Cells);
        let never = [Never, Never, Never];
        let shapes: Vec<Shape> = vec![
            ("R alone", Some("en"), every(), vec![("eng", "DTS", "0")], None, own, (Never, never, Never)),
            (
                "R and its simpler copy, alike", Some("en"), every(),
                vec![("eng", "DTS", "1024"), ("eng", "DTS", "2304")], None, own, (Never, never, Never),
            ),
            (
                "R, one open", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DD", "0")], None, own, (L, never, M),
            ),
            (
                "R, one open in another language", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("fra", "DD", "0")], None, own, (L, never, M),
            ),
            (
                "R, one open, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "0")], None, own, (L, [C, L, M], M),
            ),
            (
                "R, one open in another language, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("fra", "DTS", "0")], None, own, (L, [C, L, M], M),
            ),
            (
                "R, two open, alike", Some("es"), every(),
                vec![("spa", "DD", "0"), ("eng", "DTS", "0"), ("eng", "DTS", "0")], None, own, (L, [C, L, Never], M),
            ),
            (
                "R, one kept by the user, unmarked", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DD", "0")], Some((2, KEEP)), own, (L, never, M),
            ),
            (
                "R, one kept by the user, unmarked, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "0")], Some((2, KEEP)), own, (L, [C, L, Never], M),
            ),
            (
                "R, one kept by the user, unmarked, in a language not chosen", Some("en"), sound_in(list(&["own"])),
                vec![("eng", "DTS", "0"), ("fra", "DD", "0")], Some((2, KEEP)), own, (Never, never, M),
            ),
            (
                "R, one kept by the user, unmarked, in a language not chosen, an unknown film", None,
                sound_in(list(&["own"])),
                vec![("eng", "DTS", "0"), ("fra", "DD", "0")], Some((2, KEEP)), other, (L, never, M),
            ),
            (
                "R, one kept by the user, unmarked, in English, which is not chosen", Some("es"),
                sound_in(list(&["own"])),
                vec![("spa", "DTS", "0"), ("eng", "DD", "0")], Some((2, KEEP)), own, (L, never, M),
            ),
            (
                "R, one kept by the user, unmarked, without a language", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("", "DD", "0")], Some((2, KEEP)), own, (Never, never, M),
            ),
            (
                "R, one settled by its mark, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "512")], None, own, (Never, [C, Never, M], M),
            ),
            (
                "R, one marked and kept by the user, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "1")], Some((2, KEEP)), own, (L, [C, L, Never], M),
            ),
            (
                "R, one without a language", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("", "DD", "0")], None, own, (Never, never, M),
            ),
            (
                "R, one out by the user's word, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "0")], Some((2, AudioOverride::Drop)), own,
                (Never, never, M),
            ),
            (
                "R, one out by its mark, alike", Some("en"),
                Answers { picture_in_picture: KeepOrLeave::LeaveOut, ..everything() },
                vec![("eng", "DTS", "0"), ("eng", "DTS", "512")], None, own, (Never, [Never, Never, M], M),
            ),
            (
                "no R, two without a language", Some("en"), every(),
                vec![("", "DTS", "0"), ("", "DD", "0")], None, None, (Never, never, M),
            ),
            (
                "no R, two without a language, an unknown film", None, every(),
                vec![("", "DTS", "0"), ("", "DD", "0")], None, None, (Never, never, M),
            ),
            (
                "R `Other`, one without a language", Some("es"), every(),
                vec![("deu", "DTS", "0"), ("", "DD", "0")], None, other, (Never, never, Always),
            ),
            (
                "R `Other`, one without a language, an unknown film", None, every(),
                vec![("deu", "DTS", "0"), ("", "DD", "0")], None, other, (Never, never, Always),
            ),
            (
                "R `LeftOut`, one open", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("deu", "DD", "0")], None, left_out, (Always, never, Always),
            ),
            (
                "R `LeftOut`, one open, alike", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("deu", "DTS", "0")], None, left_out,
                (Always, [Never, Always, Always], Always),
            ),
            (
                "R `LeftOut`, one open, alike, an unknown film", None, german(),
                vec![("eng", "DTS", "0"), ("deu", "DTS", "0")], None, left_out,
                (Always, [Never, Always, Always], Always),
            ),
            (
                "R `LeftOut`, two open, alike", Some("es"), german(),
                vec![("spa", "DD", "0"), ("deu", "DTS", "0"), ("deu", "DTS", "0")], None, left_out,
                (Always, [C, Always, Never], Always),
            ),
            (
                "R `LeftOut`, one kept by the user, unmarked, alike, an unknown film", None, german(),
                vec![("eng", "DTS", "0"), ("deu", "DTS", "0")], Some((2, KEEP)), left_out,
                (Always, [Never, Always, Never], Always),
            ),
            (
                "R `LeftOut`, one settled by its mark", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("deu", "DD", "512")], None, left_out, (Never, never, Always),
            ),
            (
                "R `LeftOut`, one settled by its mark, alike", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("deu", "DTS", "512")], None, left_out,
                (Never, [Never, Never, Always], Always),
            ),
            (
                "R `LeftOut`, one without a language", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("", "DD", "0")], None, left_out, (Never, never, Always),
            ),
            (
                "R `LeftOut`, one without a language, alike", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("", "DTS", "0")], None, left_out, (Never, [Never, Never, Always], Always),
            ),
            (
                "R `LeftOut`, one without a language, alike, an unknown film", None, german(),
                vec![("eng", "DTS", "0"), ("", "DTS", "0")], None, left_out, (Never, [Never, Never, Always], Always),
            ),
            (
                "R `LeftOut`, one kept by the user in its language", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("spa", "DD", "0")], Some((2, KEEP)), left_out, (Always, never, Always),
            ),
            // Not in the design's table: what the user's "keep" on R changes, and a title of which nothing is kept.
            (
                "R `LeftOut` and kept by the user, one open, alike", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("deu", "DTS", "0")], Some((1, KEEP)), left_out,
                (Always, [C, Always, Always], Always),
            ),
            (
                "R kept by the user, one settled by its mark", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DD", "512")], Some((1, KEEP)), own, (Never, never, M),
            ),
            (
                "no R, one kept by the user in a language not chosen, one without a language, alike", Some("en"),
                sound_in(list(&["own"])),
                vec![("deu", "DTS", "0"), ("", "DTS", "0")], Some((1, KEEP)), None, (Never, [C, Never, Never], Always),
            ),
            (
                "no R, two in languages not chosen, alike", Some("es"), sound_in(list(&["own"])),
                vec![("deu", "DTS", "0"), ("fra", "DTS", "0")], None, None, (Never, never, Never),
            ),
        ];
        for (shape, original, others, tracks, word, main_is, (levels, [copy, measured, named], menu)) in shapes {
            let title = title_of(&tracks);
            for case in 0..16 {
                let [first, commentaries, blind, twice] = [1, 2, 4, 8].map(|bit| case & bit != 0);
                let answers = Answers {
                    sound_tracks: if first { SoundTracks::First } else { SoundTracks::Every },
                    commentaries: left_out_if(commentaries),
                    sound_for_blind: left_out_if(blind),
                    same_track_twice: left_out_if(twice),
                    ..others.clone()
                };
                let facts = facts_of(&title, original, &word, &answers);
                assert_eq!(facts.main, main_is.map(|is| (1, is)), "{shape}");
                let (l, m) = (commentaries || first, commentaries || blind || first);
                let why_levels = if commentaries {
                    "a commentary that nothing marks would be left out, and one of these tracks could be one"
                } else if first {
                    "only one track of each language stays, and it must not be a commentary"
                } else {
                    "the movie's own language is left out or not known, and a commentary must not pass for the \
                     movie's sound"
                };
                let why_copy = "two tracks have the same format and size, and a second copy would be left out";
                let why_measured =
                    "two tracks have the same format and size, and a copy must not be measured against its twin";
                let why_named = "two tracks have the same format and size, and the menu can name one of them";
                let checksums = [
                    cell_is(copy, twice, why_copy),
                    cell_is(measured, l, why_measured),
                    cell_is(named, m, why_named),
                ];
                let why_menu = if m {
                    "the menu can name a track that the answers leave out"
                } else {
                    "the menu can say that a kept track is not the movie's sound"
                };
                let expected = [
                    (Pass::Levels, cell_is(levels, l, why_levels)),
                    (Pass::Checksums, *checksums.iter().find(|cell| cell.due).unwrap_or(&checksums[0])),
                    // Every kind of subtitles is kept.
                    (Pass::Subtitles, Due { due: false, why: ALIKE }),
                    (Pass::MenuMap, cell_is(menu, m, why_menu)),
                ];
                assert_eq!(passes(&answers, &facts), expected, "{shape}: {first} {commentaries} {blind} {twice}");
                assert_eq!(level_streams(&answers, &facts).is_some(), expected[0].1.due, "{shape}");
            }
        }
        // A count that is known and differs tells two tracks apart; a missing one does not.
        let title = title_of(&[("eng", "DTS", "0"), ("eng", "DTS", "0")]);
        let twice_out = Answers { same_track_twice: KeepOrLeave::LeaveOut, ..everything() };
        let counts = |frames, bytes| Counts { frames, bytes };
        for (first, second, formats, due) in [
            (counts(Some(9), Some(900)), counts(Some(9), Some(900)), ["DTS", "DTS"], true),
            (counts(Some(9), Some(900)), counts(Some(9), None), ["DTS", "DTS"], true),
            (counts(None, Some(900)), counts(Some(9), None), ["DTS", "DTS"], true),
            (counts(Some(9), Some(900)), counts(Some(9), Some(901)), ["DTS", "DTS"], false),
            (counts(Some(9), Some(900)), counts(Some(8), Some(900)), ["DTS", "DTS"], false),
            (counts(None, Some(900)), counts(Some(9), Some(901)), ["DTS", "DTS"], false),
            (counts(Some(9), Some(900)), counts(Some(9), Some(900)), ["DTS", "DTS-ES"], false),
        ] {
            let file = FileTracks::from([(1, (formats[0].to_string(), first)), (2, (formats[1].to_string(), second))]);
            let (work, audio) = (wanted_languages(Some("en")), AudioFacts::default());
            let facts = TitleFacts::read(&title, &work, &audio, &BTreeSet::new(), &file, &twice_out);
            assert_eq!(passes(&twice_out, &facts)[1].1.due, due, "{first:?} {second:?} {formats:?}");
        }

        // The subtitles: the shape, the chosen languages, the tracks, the ones MakeMKV removed, and the cell.
        let own_and_none = [SubtitleLanguages::List(languages(&["own"])), SubtitleLanguages::None];
        let every = || SubtitleLanguages::Every;
        let [full, forced_only, nameless] = [("eng", "PGS", "0"), ("eng", "PGS", "6144"), ("", "PGS", "0")];
        let mut shapes: Vec<(&str, SubtitleLanguages, Vec<Track>, BTreeSet<u32>, Cell)> = vec![
            ("a full track beside a full or a short one", every(), vec![full, full], BTreeSet::new(), T),
            ("the forced-only one made from it", every(), vec![full, forced_only], BTreeSet::new(), T),
            ("one without a language", every(), vec![full, nameless], BTreeSet::new(), T),
            ("one track", every(), vec![full, ("spa", "PGS", "0")], BTreeSet::new(), Never),
            ("two of which MakeMKV removed one", every(), vec![full, forced_only], BTreeSet::from([3]), Never),
        ];
        let english = SubtitleLanguages::List(languages(&["deu", "eng"]));
        // With languages named, the text can say that a track without one is not English (KP4-E10).
        for (shape, tracks, removed, cell) in [
            ("English among others", vec![full, full], BTreeSet::new(), T),
            ("one without a language, English named", vec![full, nameless], BTreeSet::new(), Always),
            ("two without a language, English named", vec![nameless, nameless], BTreeSet::new(), Always),
            ("one without a language, the other one removed", vec![nameless, full], BTreeSet::from([3]), Never),
            ("one without a language that MakeMKV removed", vec![full, full, nameless], BTreeSet::from([4]), T),
        ] {
            shapes.push((shape, english.clone(), tracks, removed, cell));
        }
        let sound = ("spa", "DTS", "0");
        let why_kinds = "there are two or more tracks, and the answers do not keep every kind";
        let why_nameless = "one of the tracks names no language, and its text can say that it is not English";
        let read = |tracks: &[Track], removed: &BTreeSet<u32>, answers: &Answers| {
            let title = title_of(&[&[sound][..], tracks].concat());
            let (work, audio) = (wanted_languages(Some("es")), AudioFacts::default());
            passes(answers, &TitleFacts::read(&title, &work, &audio, removed, &FileTracks::new(), answers))[2]
        };
        for deaf in [DeafSubtitles::Both, DeafSubtitles::Ordinary, DeafSubtitles::ForDeaf] {
            for case in 0..8 {
                let [parts, special, further] = [1, 2, 4].map(|bit| case & bit != 0);
                let answers = |subtitle_languages: &SubtitleLanguages| Answers {
                    subtitle_languages: subtitle_languages.clone(),
                    subtitles_for_deaf: deaf,
                    foreign_parts: left_out_if(parts),
                    special_subtitles: left_out_if(special),
                    further_subtitles: left_out_if(further),
                    ..everything()
                };
                let t = parts || special || further || deaf != DeafSubtitles::Both;
                let why = if t { why_kinds } else { why_nameless };
                for (shape, languages, tracks, removed, cell) in &shapes {
                    let expected = (Pass::Subtitles, cell_is(*cell, t, why));
                    assert_eq!(read(tracks, removed, &answers(languages)), expected, "{shape}: {deaf:?} {case}");
                }
                // Where English is not chosen: a Spanish film's own language, German, or none.
                let german = SubtitleLanguages::List(languages(&["deu"]));
                for languages in own_and_none.iter().chain([&german]) {
                    for second in [full, nameless] {
                        let (_, due) = read(&[full, second], &BTreeSet::new(), &answers(languages));
                        assert_eq!(due, Due { due: false, why: ALIKE }, "{languages:?}: {deaf:?} {case}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_second_row_is_a_reference_in_a_language_left_out() {
        let answers = sound_in(list(&["deu"]));
        let german = [("deu", "DTS", "0"), ("deu", "DD", "0")];
        let title = title_of(&[&[("spa", "DD", "0")], &german[..]].concat());
        let facts = facts_of(&title, Some("es"), &None, &answers);
        assert_eq!(standings(&facts), [Standing::NotChosen, Standing::Open, Standing::Open]);
        assert_eq!(facts.main, Some((1, MainIs::LeftOut)));
        assert_eq!(level_streams(&answers, &facts), Some((1, vec![2, 3])));
        let facts = facts_of(&title_of(&german), Some("es"), &None, &answers);
        assert_eq!(facts.main, Some((1, MainIs::Other)));
        assert_eq!(level_streams(&answers, &facts), None);
    }

    #[test]
    fn an_unknown_own_language_is_measured_in_doubt() {
        let title = title_of(&[("deu", "DTS", "0"), ("spa", "DTS", "0")]);
        let read = |answers: &Answers| {
            let facts = facts_of(&title, None, &None, answers);
            // Every language counts as chosen.
            assert_eq!(standings(&facts), [Standing::Open, Standing::Open]);
            (facts.main, level_streams(answers, &facts))
        };
        assert_eq!(read(&sound_in(list(&["deu"]))), (Some((2, MainIs::LeftOut)), Some((2, vec![1]))));
        assert_eq!(read(&sound_in(list(&["own"]))), (Some((1, MainIs::Other)), None));
        assert_eq!(read(&everything()), (Some((1, MainIs::Other)), None));
        let without = Answers { commentaries: KeepOrLeave::LeaveOut, ..sound_in(list(&["own"])) };
        assert_eq!(read(&without), (Some((1, MainIs::Other)), Some((1, vec![2]))));
        // The own language can turn out to be English, but only where the answers name it.
        let title = title_of(&[("deu", "DTS", "0"), ("eng", "PGS", "0"), ("eng", "PGS", "0")]);
        for (codes, timed) in [(["own"], true), (["deu"], false)] {
            let answers =
                Answers { subtitle_languages: SubtitleLanguages::List(languages(&codes)), ..everything() };
            assert_eq!(facts_of(&title, None, &None, &answers).timed, timed, "{codes:?}");
            assert!(!facts_of(&title, Some("es"), &None, &answers).timed, "{codes:?}");
        }
    }

    #[test]
    fn what_the_title_says_of_each_track() {
        use Standing::*;
        let title = title_of(&[
            ("eng", "DTS", "1024"),
            ("eng", "DTS", "2304"),
            ("eng", "DD", "1"),
            ("ger", "DD", "0"),
            ("", "DD", "0"),
        ]);
        let answers = sound_in(list(&["eng"]));
        let with = |word: Word, answers: &Answers| standings(&facts_of(&title, Some("en"), &word, answers));
        assert_eq!(with(None, &answers), [Open, Simpler, Settled, NotChosen, NoLanguage]);
        assert_eq!(with(None, &everything()), [Open, Simpler, Settled, Open, NoLanguage]);
        // One track for each language leaves out no track here, and a simpler copy is one also when it is left out.
        let few = Answers {
            sound_tracks: SoundTracks::First,
            commentaries: KeepOrLeave::LeaveOut,
            simpler_copy: KeepOrLeave::LeaveOut,
            ..everything()
        };
        assert_eq!(with(None, &few), [Open, Simpler, Out, Open, NoLanguage]);
        // The user's word: "keep" keeps any track, "drop" none, and "commentary" as the answers say.
        for (stream, word, standing) in [
            (4, KEEP, Kept),
            (2, KEEP, Kept),
            (3, KEEP, Kept),
            (5, KEEP, Kept),
            (5, AudioOverride::Drop, Out),
            (4, AudioOverride::Drop, Out),
            (4, AudioOverride::Commentary, Out),
            (2, AudioOverride::Commentary, Out),
        ] {
            let found = with(Some((stream, word.clone())), &few);
            assert_eq!(found[stream as usize - 1], standing, "{stream} {word:?}");
        }
        assert_eq!(with(Some((4, AudioOverride::Commentary)), &everything())[3], Settled);
        // What was measured before changes nothing: only the marks speak.
        let word = BTreeMap::new();
        let audio = AudioFacts {
            md5: (1..=5).map(|stream| (stream, "dddd".to_string())).collect(),
            ..AudioFacts { reviewed: Some(&word), ..AudioFacts::default() }
        };
        let twice_out = Answers { same_track_twice: KeepOrLeave::LeaveOut, ..everything() };
        let counts = Counts { frames: Some(9), bytes: Some(900) };
        let file = FileTracks::from([(4, ("AC-3".to_string(), counts))]);
        let work = wanted_languages(Some("en"));
        let facts = TitleFacts::read(&title, &work, &audio, &BTreeSet::new(), &file, &twice_out);
        assert_eq!(standings(&facts), [Open, Simpler, Settled, Open, NoLanguage]);
        // The language by its one code, and the format and the counts of the file where it is there.
        let german = Sound {
            stream: 4,
            standing: Open,
            answered: false,
            language: Some("deu".to_string()),
            judged: true,
            format: "AC-3".to_string(),
            counts,
        };
        assert_eq!(facts.sound[3], german);
        let nameless = Sound {
            stream: 5,
            standing: NoLanguage,
            answered: false,
            language: None,
            judged: false,
            format: "Dolby Digital".to_string(),
            counts: Counts::default(),
        };
        assert_eq!(facts.sound[4], nameless);
    }

    /// A track that MakeMKV removed is not in the file, so no pass can be asked for it.
    #[test]
    fn a_removed_sound_track_is_no_track_of_the_table() {
        let first = Answers { sound_tracks: SoundTracks::First, ..everything() };
        let read_as = |tracks: &[Track], removed: u32, original: Option<&str>, answers: &Answers| {
            let (work, audio) = (wanted_languages(original), AudioFacts::default());
            let removed = BTreeSet::from([removed]);
            TitleFacts::read(&title_of(tracks), &work, &audio, &removed, &FileTracks::new(), answers)
        };
        let read = |tracks: &[Track], removed: u32| read_as(tracks, removed, Some("en"), &first);
        let [dts, dolby, german] = [("eng", "DTS", "0"), ("eng", "DD", "0"), ("deu", "DD", "0")];
        let facts = read(&[dts, dolby], 2);
        assert_eq!(facts.sound.iter().map(|sound| sound.stream).collect::<Vec<u32>>(), [1]);
        assert_eq!((facts.main, level_streams(&first, &facts)), (Some((1, MainIs::Own)), None));
        assert!(passes(&first, &facts).iter().all(|(_, due)| !due.due));
        assert_eq!(level_streams(&first, &read(&[dts, dolby, dolby], 3)), Some((1, vec![2])));
        // Where it was the main track, the next one that the decision would choose stands in for it.
        assert_eq!(level_streams(&first, &read(&[dts, dolby, dolby], 1)), Some((2, vec![3])));
        assert_eq!(read(&[dts, german], 1).main, Some((2, MainIs::Other)));
        assert_eq!(read(&[dts], 1).main, None);
        // It can be one in a language that is left out. The one chosen track is measured against that one, since a
        // commentary could pass for the movie's sound.
        let german_alone = sound_in(list(&["deu"]));
        let [first_own, second_own] = [("jpn", "DTS", "0"), ("jpn", "DD", "0")];
        let facts = read_as(&[first_own, second_own, german], 1, Some("ja"), &german_alone);
        assert_eq!(facts.main, Some((2, MainIs::LeftOut)));
        assert_eq!(level_streams(&german_alone, &facts), Some((2, vec![3])));
        // While nobody knows the movie's own language, the first open track stands in.
        let own = sound_in(list(&["own"]));
        assert_eq!(read_as(&[first_own, german], 1, None, &own).main, Some((2, MainIs::Other)));
    }

    #[test]
    fn a_track_the_user_kept_is_measured_marked_or_not() {
        let work = wanted_languages(Some("es"));
        let title = title_of(&[("spa", "DTS", "0"), ("eng", "MA stereo", "0"), ("eng", "DD", "0"), ("eng", "DD", "1")]);
        let words = BTreeMap::from([(2, KEEP), (4, KEEP)]);
        let known = AudioFacts { reviewed: Some(&words), ..AudioFacts::default() };
        for (sound_tracks, first_track) in
            [(SoundTracks::Every, FirstTrack::Speakers), (SoundTracks::First, FirstTrack::Quality)]
        {
            let answers =
                Answers { sound_tracks, first_track, commentaries: KeepOrLeave::LeaveOut, ..everything() };
            let facts = TitleFacts::read(&title, &work, &known, &BTreeSet::new(), &FileTracks::new(), &answers);
            // The content rule compares the tracks of a language with its first one, so it needs that one too. The
            // user's "keep" takes the mark of 4 away (KP4-E9).
            assert_eq!(level_streams(&answers, &facts), Some((1, vec![2, 3, 4])));
            // And a doubt found on it is asked about: with one track for each language the other one would go for it.
            let found = AudioFacts {
                verdicts: BTreeMap::from([(2, Verdict::ReferenceUnclear), (3, Verdict::Keep)]),
                verdict_reference: Some(1),
                ..known.clone()
            };
            let decision = decide_audio(&title, &work, &found, &answers);
            let is_first = sound_tracks == SoundTracks::First;
            assert_eq!(decision.dropped, if is_first { vec![(3, AudioDrop::NotFirst)] } else { vec![] });
            assert_eq!(decision.reviews, [ReviewReason::AudioReferenceUnclear]);
            // The same doubt found on the marked one.
            let verdicts = BTreeMap::from([(2, Verdict::Keep), (3, Verdict::Keep), (4, Verdict::ReferenceUnclear)]);
            let decision = decide_audio(&title, &work, &AudioFacts { verdicts, ..found }, &answers);
            assert_eq!(decision.reviews, [ReviewReason::AudioReferenceUnclear]);
        }
    }

    #[test]
    fn events_from_the_file_s_counts() {
        let pgs = codec("S_HDMV/PGS", "PGS", "HDMV PGS Subtitles");
        let vobsub = codec("S_VOBSUB", "", "Dvd Subtitles");
        let captions = codec("S_CC608/DVD", "CC", "Closed Captions");
        let frames = |frames| Counts { frames, bytes: Some(1) };
        assert_eq!(counted_events(&pgs, frames(Some(2001))), Some(1001));
        assert_eq!(counted_events(&pgs, frames(Some(2000))), Some(1000));
        for codec in [&vobsub, &captions] {
            assert_eq!(counted_events(codec, frames(Some(900))), Some(900));
        }
        for codec in [&pgs, &vobsub, &captions] {
            assert_eq!(counted_events(codec, frames(None)), None);
        }
    }

    #[test]
    fn counts_are_read_from_mkvmerge_s_properties() {
        let counts = |properties: Value| {
            let track = json!({"id": 1, "type": "audio", "codec": "AC-3", "properties": properties});
            serde_json::from_value::<MkvTrack>(track).unwrap().counts()
        };
        let read = counts(json!({"tag_number_of_frames": "1234", "tag_number_of_bytes": 1234}));
        assert_eq!(read, Counts { frames: Some(1234), bytes: Some(1234) });
        assert_eq!(counts(json!({"tag_number_of_frames": ""})), Counts::default());
        assert_eq!(counts(json!({"tag_number_of_frames": "+1", "tag_number_of_bytes": -1})), Counts::default());
    }

    /// A `passes.json` whose levels are due for `main` against `candidates`, and the other passes as `rest` says:
    /// checksums, subtitles and the menu map.
    fn measured(main: i64, candidates: &[i64], rest: [bool; 3]) -> PassesFile {
        let entry = |due: bool| Entry { due, why: "a reason".to_string() };
        let levels =
            LevelsEntry { due: true, why: "a reason".to_string(), main: Some(main), candidates: candidates.to_vec() };
        let [checksums, subtitles, menu_map] = rest.map(entry);
        let checksums = ChecksumsEntry { due: checksums.due, why: checksums.why, only_for_menu: false };
        PassesFile { form: PASSES_FORM.to_string(), evidence: false, levels, checksums, subtitles, menu_map }
    }

    fn without_levels(rest: [bool; 3]) -> PassesFile {
        let levels = LevelsEntry { due: false, why: "a reason".to_string(), main: None, candidates: Vec::new() };
        PassesFile { levels, ..measured(1, &[], rest) }
    }

    #[test]
    fn an_older_measure_covers_a_smaller_question() {
        let nothing = [false; 3];
        let older = measured(1, &[2, 3], nothing);
        assert!(older.covers(&older));
        assert!(older.covers(&measured(1, &[3], nothing)));
        assert!(!older.covers(&measured(1, &[4], nothing)));
        assert!(!older.covers(&measured(1, &[3, 4], nothing)));
        // TheDiscDB's late answer calls the old main track a commentary, so another one is the main track now.
        assert!(!older.covers(&measured(2, &[3], nothing)));
        assert!(older.covers(&without_levels(nothing)));
        assert!(!without_levels(nothing).covers(&older));
        // A pass that is due only now is not covered, and one that was due only then does no harm.
        for (rest, pass) in [([true, false, false], Pass::Checksums), ([false, true, false], Pass::Subtitles)] {
            assert!(!older.covers(&measured(1, &[3], rest)), "{pass:?}");
            assert!(measured(1, &[2, 3], rest).covers(&older), "{pass:?}");
            for each in Pass::ALL {
                assert_eq!(older.covers_pass(each, &measured(1, &[3], rest)), each != pass, "{pass:?} {each:?}");
            }
        }
        // The menu map is not made for one title, and no measure of this one stands for it. Nor does the evidence,
        // which no decision reads.
        assert!(older.covers(&measured(1, &[3], [false, false, true])));
        assert!(older.covers(&PassesFile { evidence: true, ..older.clone() }));
    }

    #[test]
    fn the_file_of_a_title_says_what_the_table_says() {
        let title = title_of(&[("eng", "DTS", "0"), ("eng", "DTS", "0"), ("eng", "DD", "0")]);
        let answers = Answers { commentaries: KeepOrLeave::LeaveOut, ..everything() };
        let facts = facts_of(&title, Some("en"), &None, &answers);
        let file = PassesFile::of(&answers, &facts, &|stream| i64::from(stream) + 10);
        let words = "a commentary that nothing marks would be left out, and one of these tracks could be one";
        let twin = "two tracks have the same format and size, and a copy must not be measured against its twin";
        let written = json!({
            "form": "lazymkv passes v1",
            "levels": {"due": true, "why": words, "main": 11, "candidates": [12, 13]},
            "checksums": {"due": true, "why": twin},
            "subtitles": {"due": false, "why": ALIKE},
            "menu_map": {"due": true, "why": "the menu can name a track that the answers leave out"},
        });
        assert_eq!(serde_json::to_value(&file).unwrap(), written);
        let whys = ["levels", "checksums", "subtitles", "menu_map"].map(|name| written[name]["why"].as_str().unwrap());
        assert_eq!(Pass::ALL.map(|pass| file.why(pass)), whys);
        assert_eq!(serde_json::from_value::<PassesFile>(written.clone()).unwrap(), file);
        for at in ["", "/levels", "/checksums"] {
            let mut more = written.clone();
            more.pointer_mut(at).unwrap()["more"] = json!(1);
            assert!(serde_json::from_value::<PassesFile>(more).is_err(), "{at}");
        }
        let staged = PassesFile { evidence: true, ..file.clone() };
        let mut with_evidence = written.clone();
        with_evidence["evidence"] = json!(true);
        assert_eq!(serde_json::to_value(&staged).unwrap(), with_evidence);
        assert_eq!(serde_json::from_value::<PassesFile>(with_evidence).unwrap(), staged);

        let kept = everything();
        let file = PassesFile::of(&kept, &facts_of(&title, Some("en"), &None, &kept), &|stream| i64::from(stream));
        assert_eq!(serde_json::to_value(&file.levels).unwrap(), json!({"due": false, "why": ALIKE}));
        assert_eq!(Pass::ALL.map(|pass| file.due(pass)), [false; 4]);
    }

    /// Without a menu map nothing can name a track, so checksums that only the menu could use are not due.
    #[test]
    fn checksums_for_the_menu_alone_need_a_menu_map() {
        let title = title_of(&[("eng", "DTS", "0"), ("eng", "DTS", "0")]);
        let table = |answers: Answers| {
            let facts = facts_of(&title, Some("en"), &None, &answers);
            PassesFile::of(&answers, &facts, &|stream| i64::from(stream))
        };
        let for_the_menu = table(Answers { sound_for_blind: KeepOrLeave::LeaveOut, ..everything() });
        let why = "two tracks have the same format and size, and the menu can name one of them";
        let written = json!({"due": true, "why": why, "only_for_menu": true});
        assert_eq!(serde_json::to_value(&for_the_menu.checksums).unwrap(), written);
        assert!(for_the_menu.menu_map.due && for_the_menu.waits_for_menu(), "{for_the_menu:?}");
        // The file says it by a field of its own, whatever its sentence is.
        let mut reworded = for_the_menu.clone();
        reworded.checksums.why = "made up".to_string();
        reworded.menu_map.due = false;
        assert!(reworded.waits_for_menu());
        let mut without = for_the_menu.clone().without_menu();
        let why = "only the menu could name one of two tracks that look the same, and no menu map is made";
        assert_eq!(serde_json::to_value(&without.checksums).unwrap(), json!({"due": false, "why": why}));
        assert!(!without.waits_for_menu());
        let off = Entry { due: false, why: "agent mode is off, so no menu map is made".to_string() };
        assert_eq!(without.menu_map, off);
        (without.checksums, without.menu_map) = (for_the_menu.checksums.clone(), for_the_menu.menu_map.clone());
        assert_eq!(without, for_the_menu);
        // Another reason holds without a map.
        for answers in [
            Answers { same_track_twice: KeepOrLeave::LeaveOut, sound_for_blind: KeepOrLeave::LeaveOut, ..everything() },
            Answers { commentaries: KeepOrLeave::LeaveOut, ..everything() },
        ] {
            let table = table(answers);
            assert!(table.checksums.due && !table.checksums.only_for_menu, "{table:?}");
            assert_eq!(table.clone().without_menu(), PassesFile { menu_map: off.clone(), ..table });
        }
    }

    /// KP4-R7: a due pass without a result is a question as long as one of its tracks has no word of the user.
    #[test]
    fn a_word_on_every_track_leaves_nothing_to_ask() {
        let title = title_of(&[("eng", "DTS", "0"), ("eng", "DD", "0"), ("eng", "DD", "0")]);
        let asks = |answers: &Answers, words: &[(u32, AudioOverride)]| {
            let reviewed: BTreeMap<u32, AudioOverride> = words.iter().cloned().collect();
            let audio = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
            let work = wanted_languages(Some("en"));
            let facts = TitleFacts::read(&title, &work, &audio, &BTreeSet::new(), &FileTracks::new(), answers);
            let due = passes(answers, &facts);
            let asks = |pass: Pass| {
                let due = due.iter().any(|(each, due)| *each == pass && due.due);
                due.then(|| !asked_about(pass, answers, &facts, Some(&BTreeMap::new())).streams.is_empty())
            };
            [Pass::Levels, Pass::Checksums].map(asks)
        };
        let commentaries = Answers { commentaries: KeepOrLeave::LeaveOut, ..everything() };
        // The second and the third are alike, so one could be measured against its twin.
        assert_eq!(asks(&commentaries, &[]), [Some(true), Some(true)]);
        assert_eq!(asks(&commentaries, &[(2, KEEP)]), [Some(true), Some(true)]);
        // Then the first one alone has none. A commentary on it would be filed as the movie's sound (KP4-E17).
        assert_eq!(asks(&commentaries, &[(2, KEEP), (3, KEEP)]), [Some(true), Some(false)]);
        assert_eq!(asks(&commentaries, &[(1, KEEP), (2, KEEP), (3, KEEP)]), [Some(false), Some(false)]);
        // Of two copies the later one is left out, unless the user kept it.
        let copies = Answers { same_track_twice: KeepOrLeave::LeaveOut, ..everything() };
        assert_eq!(asks(&copies, &[]), [None, Some(true)]);
        assert_eq!(asks(&copies, &[(2, KEEP)]), [None, Some(true)]);
        assert_eq!(asks(&copies, &[(3, KEEP)]), [None, Some(false)]);
    }

    /// KP4-E18: the question that a missing pass leaves is about the tracks that it was due for, less those that have a
    /// word of the user.
    #[test]
    fn a_missing_pass_is_about_the_tracks_that_nobody_settled() {
        use AudioRole::{AudioDescription, Commentary};
        type Named<'a> = &'a [(u32, AudioRole)];
        let named = |pass: Pass, answers: &Answers, title: &Title, original: &str, words: &[u32], named: Named| {
            let reviewed: BTreeMap<u32, AudioOverride> = words.iter().map(|stream| (*stream, KEEP)).collect();
            let audio = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
            let work = wanted_languages(Some(original));
            let facts = TitleFacts::read(title, &work, &audio, &BTreeSet::new(), &FileTracks::new(), answers);
            let asked = asked_about(pass, answers, &facts, Some(&named.iter().copied().collect()));
            assert_eq!(asked.pass, pass);
            // Of the two tracks that look the same, the menu named both.
            assert_eq!(asked.both_named, asked.for_menu && named.len() == 2, "{words:?} {named:?}");
            (asked.streams, asked.for_menu)
        };
        let about = |pass: Pass, answers: &Answers, title: &Title, original: &str, words: &[u32]| {
            let (streams, for_menu) = named(pass, answers, title, original, words, &[]);
            assert!(!for_menu, "{pass:?} {words:?}");
            streams
        };
        let two_alike = title_of(&[("eng", "DTS", "0"), ("eng", "DD", "0"), ("eng", "DD", "0")]);
        let commentaries = Answers { commentaries: KeepOrLeave::LeaveOut, ..everything() };
        for (words, levels, checksums) in [
            (&[][..], &[1, 2, 3][..], &[2, 3][..]),
            (&[1], &[2, 3], &[2, 3]),
            (&[2], &[1, 3], &[3]),
            (&[2, 3], &[1], &[]),
            (&[1, 2, 3], &[], &[]),
        ] {
            assert_eq!(about(Pass::Levels, &commentaries, &two_alike, "en", words), levels, "{words:?}");
            assert_eq!(about(Pass::Checksums, &commentaries, &two_alike, "en", words), checksums, "{words:?}");
        }
        let copies = Answers { same_track_twice: KeepOrLeave::LeaveOut, ..everything() };
        for (words, checksums) in [(&[][..], &[2, 3][..]), (&[2], &[3]), (&[3], &[])] {
            assert_eq!(about(Pass::Checksums, &copies, &two_alike, "en", words), checksums, "{words:?}");
        }
        // The menu can name the main track by its twin. Where it names neither, or says the same of both, a comparison
        // would change nothing, and nothing is asked (KP4-E21, KP4-E24).
        let twin_of_the_main = title_of(&[("eng", "DTS", "0"), ("eng", "DTS", "0"), ("eng", "DD", "0")]);
        let for_blind = Answers { sound_for_blind: KeepOrLeave::LeaveOut, ..everything() };
        for (words, checksums) in [(&[][..], &[1, 2][..]), (&[1], &[2]), (&[2], &[])] {
            for said in [
                &[(1, AudioDescription)][..],
                &[(2, AudioDescription)],
                &[(1, Commentary), (2, AudioDescription)],
            ] {
                let asked = named(Pass::Checksums, &for_blind, &twin_of_the_main, "en", words, said);
                assert_eq!(asked, (checksums.to_vec(), !checksums.is_empty()), "{words:?} {said:?}");
            }
            for others in [
                &[][..],
                &[(3, AudioDescription)],
                &[(1, AudioDescription), (2, AudioDescription)],
                &[(1, Commentary), (2, Commentary)],
            ] {
                let asked = named(Pass::Checksums, &for_blind, &twin_of_the_main, "en", words, others);
                assert_eq!(asked, (vec![], false), "{words:?} {others:?}");
            }
        }
        // With a third one that looks the same and has no name, one of two is named again.
        let three_alike = title_of(&[("eng", "DTS", "0"); 3]);
        let work = wanted_languages(Some("en"));
        let file = FileTracks::new();
        let facts =
            TitleFacts::read(&three_alike, &work, &AudioFacts::default(), &BTreeSet::new(), &file, &for_blind);
        let said = BTreeMap::from([(1, Commentary), (2, AudioDescription)]);
        let asked = asked_about(Pass::Checksums, &for_blind, &facts, Some(&said));
        assert_eq!((asked.streams, asked.for_menu, asked.both_named), (vec![1, 2, 3], true, false));
        // Where the copies are asked about anyway, that question stands alone.
        let both = Answers { sound_for_blind: KeepOrLeave::LeaveOut, ..copies.clone() };
        let said = [(2, AudioDescription)];
        assert_eq!(named(Pass::Checksums, &both, &twin_of_the_main, "en", &[], &said), (vec![1, 2], false));
        // The main track is left out for its language, whatever it is.
        let foreign = title_of(&[("spa", "DTS", "0"), ("deu", "DD", "0")]);
        let german = sound_in(SoundLanguages::List(languages(&["deu"])));
        assert_eq!(about(Pass::Levels, &german, &foreign, "es", &[]), [2]);
        assert_eq!(about(Pass::Levels, &german, &foreign, "es", &[2]), [0; 0]);
        assert_eq!(about(Pass::Subtitles, &commentaries, &two_alike, "en", &[]), [0; 0]);
        assert_eq!(about(Pass::MenuMap, &commentaries, &two_alike, "en", &[]), [0; 0]);
    }

    /// KP4-E19: what lazymkv's rules wrote down on an earlier rip is decided anew, so it settles nothing.
    #[test]
    fn only_the_user_s_own_word_settles_a_track() {
        let title = title_of(&[("eng", "DTS", "0"), ("eng", "DD", "0")]);
        let answers = Answers { commentaries: KeepOrLeave::LeaveOut, ..everything() };
        let read = |by: Option<By>, action: AudioOverride, said_now: &[u32]| {
            let entry = |stream: usize| {
                let signature = signature(&title.streams, stream);
                AudioOverrideEntry { signature, action: action.clone(), by }
            };
            let remembered = [1, 2].map(entry);
            let reviewed: BTreeMap<u32, AudioOverride> = said_now.iter().map(|stream| (*stream, KEEP)).collect();
            let audio =
                AudioFacts { remembered: Some(&remembered), reviewed: Some(&reviewed), ..AudioFacts::default() };
            let work = wanted_languages(Some("en"));
            let facts = TitleFacts::read(&title, &work, &audio, &BTreeSet::new(), &FileTracks::new(), &answers);
            let answered: Vec<bool> = facts.sound.iter().map(|sound| sound.answered).collect();
            (standings(&facts), answered, asked_about(Pass::Levels, &answers, &facts, None).streams)
        };
        let kept = vec![Standing::Kept; 2];
        assert_eq!(read(Some(By::User), KEEP, &[]), (kept.clone(), vec![true, true], vec![]));
        assert_eq!(read(Some(By::Rules), KEEP, &[]), (kept.clone(), vec![false, false], vec![1, 2]));
        assert_eq!(read(Some(By::Rules), KEEP, &[1]), (kept.clone(), vec![true, false], vec![2]));
        // An older file does not say whose "keep" it is. The rules never wrote "commentary" (KP3-R11).
        assert_eq!(read(None, KEEP, &[]), (kept, vec![false, false], vec![1, 2]));
        assert_eq!(read(None, AudioOverride::Commentary, &[]).1, [true, true]);
    }

    #[test]
    fn the_player_s_languages_follow_the_first_ones() {
        let own = || Language::Own;
        let code = |code: &str| Language::Code(code.to_string());
        let first = |language: Language| FirstSubtitles::Language(language);
        for (sound, subtitles, original, expected) in [
            (own(), FirstSubtitles::None, Some("fr"), ("fra", "eng")),
            (own(), first(own()), Some("fr"), ("fra", "fra")),
            (code("deu"), first(code("fre")), Some("fr"), ("deu", "fra")),
            (own(), first(own()), Some("en"), ("eng", "eng")),
            // Nobody knows the film's own language, or it has none.
            (own(), first(own()), None, ("eng", "eng")),
            (own(), first(code("spa")), Some("xx"), ("eng", "spa")),
        ] {
            let answers = Answers { first_language: sound, first_subtitles: subtitles, ..everything() };
            let found = menu_languages(&answers, &wanted_languages(original));
            assert_eq!((found.0.as_str(), found.1.as_str()), expected, "{answers:?} {original:?}");
        }
    }

    #[test]
    fn the_passes_have_their_names() {
        let names = ["sound levels", "sound checksums", "subtitle timing and reading", "menu map"];
        assert_eq!(Pass::ALL.map(Pass::name), names);
    }
}
