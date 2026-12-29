//! Which measuring passes a title needs (the what-to-keep design, parts 10.1 and 10.2): `TitleFacts` holds what is
//! known of a title before anything is measured, and `passes` says from it and the user's answers which pass is due,
//! and why. A pass is skipped only when it is certain that nothing it finds changes what is kept or asked; in doubt it
//! runs. So the levels are also due for a track the user kept where "one track for each language" could leave out
//! another one for it, and the checksums where the menu could name a track with the main one's packets. `proof` tries
//! this on made-up titles. The rulings KP4-R1 to KP4-R13 are plan 4's.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    own_language, Answers, DeafSubtitles, Key, Language, Languages, SoundLanguages, SoundTracks, SubtitleLanguages,
};
use crate::codec::{Codec, Family};
use crate::disc::{Flags, Stream, StreamKind, Title};
use crate::lang::{is_english, is_no_language, norm_lang, Wanted};
use crate::remembered::AudioOverride;
use crate::tracks::audio::{
    decide_audio, descriptions, is_marked, reference, words_of, AudioDecision, AudioDrop, AudioFacts,
};
use crate::tracks::subtitle::step10_runs;
use crate::tracks::Counts;

/// A measuring pass, a row of the design's part 10.1.
#[derive(Clone, Copy, Debug, PartialEq)]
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
    /// Not marked, and kept by the user's "keep", in whatever language.
    Kept,
    /// Marked and kept, by its answer or by the user's word.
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
    /// Whether the user gave it a word: "keep", "commentary" or "drop".
    pub answered: bool,
    /// As `lang::norm_lang` gives it; None for a track without a language.
    pub language: Option<String>,
    /// The file's name for its format; before there is a file, the scan's.
    pub format: String,
    pub counts: Counts,
}

/// What the table reads of a title.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleFacts {
    /// Every sound track, in scan order.
    pub sound: Vec<Sound>,
    /// The main track with what its language is; None where no track in a language could be it.
    pub main: Option<(u32, MainIs)>,
    /// Whether English subtitles are chosen and the title has two or more that can be told apart (`step10_runs`).
    pub timed: bool,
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
        let (_, described) = descriptions(title, audio.discdb);
        let sound_of = |stream: &Stream| {
            let (format, counts) =
                file.get(&stream.number).cloned().unwrap_or_else(|| (stream.codec_long.clone(), Counts::default()));
            let word = words.get(&stream.number);
            Sound {
                stream: stream.number,
                standing: standing_of(stream, word, is_marked(stream, &described), &decision),
                answered: word.is_some(),
                language: language_of(stream).map(|code| norm_lang(Some(code))),
                format,
                counts,
            }
        };
        let streams = title.streams_of(StreamKind::Audio);
        let sound: Vec<Sound> = streams.iter().map(|stream| sound_of(stream)).collect();
        // The decision's own reference, so that the two never differ. A list with the film's own language can have none
        // while nobody knows that: the first open track then stands in for it (KP4-R2).
        let main = reference(title, work, audio, answers).or_else(|| {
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
        TitleFacts { sound, main, timed: english && step10_runs(title, removed) }
    }

    /// The tracks that the levels could say something of: the open ones beside `main`, and with one track for each
    /// language also one the user kept that `could_push_out` another. A verdict on a marked track or on one without a
    /// language is not read, and beside those cases one on a track the user kept changes only the order (KP4-R2).
    fn in_question(&self, answers: &Answers, main: u32) -> Vec<u32> {
        let one_each = answers.sound_tracks == SoundTracks::First;
        let asked = self.sound.iter().filter(|sound| match sound.standing {
            Standing::Open => sound.stream != main,
            Standing::Kept => sound.stream != main && one_each && self.could_push_out(sound, main),
            _ => false,
        });
        asked.map(|sound| sound.stream).collect()
    }

    /// Whether `kept`, which the user kept, could count as the first track of its language in place of one that then
    /// goes (`tracks::audio::first_tracks`): an open one, or `main`. That one ranks before every unmarked track of its
    /// language, so `kept` alone never takes its place. But a marked one that the user kept too stands in the order
    /// without counting as the first, and beside it the guards can put `main` behind `kept`.
    fn could_push_out(&self, kept: &Sound, main: u32) -> bool {
        let beside = || self.sound.iter().filter(|other| other.language == kept.language);
        let added = beside().any(|other| other.standing == Standing::Settled && other.answered);
        beside().any(|other| if other.stream == main { added } else { other.standing == Standing::Open })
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
        let kept: Vec<&Sound> = self.sound.iter().filter(|sound| self.would_be_kept(sound)).collect();
        kept.iter().enumerate().any(|(at, one)| kept[at + 1..].iter().any(|other| alike(one, other)))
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

/// What is certain of a stream by `decision`, which knows the marks and the user's `word` alone. `marked`: the disc or
/// TheDiscDB says that it is something else than the film's own sound, whatever the user said.
fn standing_of(stream: &Stream, word: Option<&AudioOverride>, marked: bool, decision: &AudioDecision) -> Standing {
    let kept_by_word = matches!(word, Some(AudioOverride::Keep { .. }));
    // The user's word says what the track is: with "keep" or "commentary" it is no simpler copy any more (KP1-R4).
    if stream.flags.has(Flags::DERIVED) && !kept_by_word && word != Some(&AudioOverride::Commentary) {
        return Standing::Simpler;
    }
    if let Some((_, why)) = decision.dropped.iter().find(|(dropped, _)| *dropped == stream.number) {
        return if *why == AudioDrop::UnwantedLanguage { Standing::NotChosen } else { Standing::Out };
    }
    let is_special = decision.kept.iter().any(|track| track.stream == stream.number && track.kind.is_some());
    if is_special || (kept_by_word && marked) {
        Standing::Settled
    } else if kept_by_word {
        Standing::Kept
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

/// Which passes a title needs, one entry for each, in the order of `Pass::ALL`. The what-to-keep design, part 10.1.
pub fn passes(answers: &Answers, facts: &TitleFacts) -> Vec<(Pass, Due)> {
    Pass::ALL.into_iter().map(|pass| (pass, due(pass, answers, facts))).collect()
}

/// The main track and the tracks to measure against it, ascending, when the levels are due.
pub fn level_streams(answers: &Answers, facts: &TitleFacts) -> Option<(u32, Vec<u32>)> {
    let (main, is) = facts.main?;
    let asked = facts.in_question(answers, main);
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

/// Whether the answers can keep English subtitles and do not keep every kind of them. The text can put any kind in
/// doubt, so a kind that is left out counts also beside "both" for the deaf. The film's own language can be English;
/// whether it is, `TitleFacts.timed` knows.
fn subtitles_matter(answers: &Answers) -> bool {
    let english = |language: &Language| match language {
        Language::Own => true,
        Language::Code(code) => is_english(code),
    };
    let can_be_english = match &answers.subtitle_languages {
        SubtitleLanguages::Every => true,
        SubtitleLanguages::None => false,
        SubtitleLanguages::List(list) => list.iter().any(english),
    };
    let kinds = [Key::ForeignParts, Key::SpecialSubtitles, Key::FurtherSubtitles];
    let some_left_out =
        answers.subtitles_for_deaf != DeafSubtitles::Both || kinds.into_iter().any(|key| left_out(answers, key));
    can_be_english && some_left_out
}

/// One row of the table: `why` the pass is due, if it is; else whether that is for the answers or for the title.
fn due(pass: Pass, answers: &Answers, facts: &TitleFacts) -> Due {
    let (matters, why) = match pass {
        Pass::Levels => (levels_matter(answers), why_levels(answers, facts)),
        Pass::Checksums => {
            let matters = left_out(answers, Key::SameTrackTwice);
            let why = if matters && facts.has_two_alike() {
                Some("two tracks have the same format and size, and a second copy would be left out")
            } else if why_menu(answers, facts).is_some() && facts.has_one_like_the_main() {
                Some("two tracks have the same format and size, and the menu can name one of them")
            } else {
                None
            };
            (matters, why)
        }
        Pass::Subtitles => {
            let matters = subtitles_matter(answers);
            let why = "there are two or more tracks, and the answers do not keep every kind";
            (matters, (matters && facts.timed).then_some(why))
        }
        Pass::MenuMap => (menu_matters(answers), why_menu(answers, facts)),
    };
    match why {
        Some(why) => Due { due: true, why },
        None if matters => Due { due: false, why: "this title has no tracks it could tell apart" },
        None => Due { due: false, why: "the answers treat all it could tell apart alike" },
    }
}

fn why_levels(answers: &Answers, facts: &TitleFacts) -> Option<&'static str> {
    let (_, asked) = level_streams(answers, facts)?;
    let mut sound = facts.sound.iter();
    let some_open = sound.any(|sound| sound.standing == Standing::Open && asked.contains(&sound.stream));
    Some(if left_out(answers, Key::Commentaries) && some_open {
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
    let mut kept_by_word = facts.sound.iter().filter(|sound| sound.answered && facts.would_be_kept(sound));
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
        Answers, DeafSubtitles, FirstSubtitles, KeepOrLeave, Language, SoundLanguages, SoundTracks, SubtitleLanguages,
    };
    use crate::lang::wanted_languages;
    use crate::recording::files::MkvTrack;
    use crate::remembered::AudioOverride;
    use crate::robot::parse;
    use crate::settings::Settings;
    use crate::testsupport::scan_text;
    use crate::tracks::audio::AudioFacts;
    use crate::tracks::Counts;

    /// Every language and every kind kept.
    pub(super) fn everything() -> Answers {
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

    /// `everything()` with these sound languages.
    fn sound_in(languages: SoundLanguages) -> Answers {
        Answers { sound_languages: languages, ..everything() }
    }

    /// Languages given by their codes, "own" for the film's own.
    fn languages(codes: &[&str]) -> Vec<Language> {
        let language = |code: &&str| if *code == "own" { Language::Own } else { Language::Code(code.to_string()) };
        codes.iter().map(language).collect()
    }

    pub(super) fn list(codes: &[&str]) -> SoundLanguages {
        SoundLanguages::List(languages(codes))
    }

    pub(super) fn left_out_if(left_out: bool) -> KeepOrLeave {
        if left_out { KeepOrLeave::LeaveOut } else { KeepOrLeave::Keep }
    }

    /// One made-up track: its language ("" for none), its format and its flags (attribute 22).
    pub(super) type Track = (&'static str, &'static str, &'static str);

    /// Title 0 of a made-up Blu-ray: a video stream, then these tracks, numbered from 1. "DTS" ranks before "DD", and
    /// "PGS" is a subtitle track.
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
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Cell {
        Never,
        /// The checksums: because of the menu, whatever `same_track_twice` says.
        Always,
        /// `commentaries` out, or `first`.
        L,
        /// `same_track_twice` out.
        C,
        /// The same, or the menu map is due by M.
        CorM,
        /// The same, or because of the menu, which is always due.
        CorAlways,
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
        let every = || SoundLanguages::Every;
        let german = || list(&["deu"]);
        let (own, other, left_out) = (Some(MainIs::Own), Some(MainIs::Other), Some(MainIs::LeftOut));
        // The shape, the film's language, the chosen ones, the tracks, the user's word, what the main track is, and the
        // cells of the levels, the checksums and the menu map. Two tracks of one format are alike: no count is known.
        type Shape =
            (&'static str, Option<&'static str>, SoundLanguages, Vec<Track>, Word, Option<MainIs>, [Cell; 3]);
        let shapes: Vec<Shape> = vec![
            ("R alone", Some("en"), every(), vec![("eng", "DTS", "0")], None, own, [Never, Never, Never]),
            (
                "R and its simpler copy, alike", Some("en"), every(),
                vec![("eng", "DTS", "1024"), ("eng", "DTS", "2304")], None, own, [Never, Never, Never],
            ),
            (
                "R, one open", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DD", "0")], None, own, [L, Never, M],
            ),
            (
                "R, one open in another language", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("fra", "DD", "0")], None, own, [L, Never, M],
            ),
            (
                "R, one open, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "0")], None, own, [L, CorM, M],
            ),
            (
                "R, one open in another language, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("fra", "DTS", "0")], None, own, [L, CorM, M],
            ),
            (
                "R, one settled by its mark, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "512")], None, own, [Never, CorM, M],
            ),
            (
                "R, one kept by the user, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "0")], Some((2, KEEP)), own, [Never, C, M],
            ),
            (
                "R, one kept by the user in another language", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("fra", "DD", "0")], Some((2, KEEP)), own, [Never, Never, M],
            ),
            (
                "R, one kept by the user and one open in its language", Some("es"), every(),
                vec![("spa", "DD", "0"), ("eng", "DTS", "0"), ("eng", "DTS", "0")], Some((2, KEEP)), own, [L, C, M],
            ),
            (
                "R, one without a language", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("", "DD", "0")], None, own, [Never, Never, M],
            ),
            (
                "R, one out, alike", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DTS", "0")], Some((2, AudioOverride::Drop)), own, [Never, Never, M],
            ),
            (
                "no R, two without a language", Some("en"), every(),
                vec![("", "DTS", "0"), ("", "DD", "0")], None, None, [Never, Never, M],
            ),
            (
                "no R, two without a language, an unknown film", None, every(),
                vec![("", "DTS", "0"), ("", "DD", "0")], None, None, [Never, Never, M],
            ),
            (
                "R `Other`, one without a language", Some("es"), every(),
                vec![("deu", "DTS", "0"), ("", "DD", "0")], None, other, [Never, Never, Always],
            ),
            (
                "R `Other`, one without a language, an unknown film", None, every(),
                vec![("deu", "DTS", "0"), ("", "DD", "0")], None, other, [Never, Never, Always],
            ),
            (
                "R `LeftOut`, one open, alike", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("deu", "DTS", "0")], None, left_out, [Always, Always, Always],
            ),
            (
                "R `LeftOut`, one open, alike, an unknown film", None, german(),
                vec![("eng", "DTS", "0"), ("deu", "DTS", "0")], None, left_out, [Always, Always, Always],
            ),
            (
                "R `LeftOut`, one settled by its mark, alike", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("deu", "DTS", "512")], None, left_out, [Never, Always, Always],
            ),
            (
                "R `LeftOut`, one kept by the user, alike, an unknown film", None, german(),
                vec![("eng", "DTS", "0"), ("deu", "DTS", "0")], Some((2, KEEP)), left_out, [Never, Never, Always],
            ),
            (
                "R `LeftOut`, one without a language, alike", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("", "DTS", "0")], None, left_out, [Never, Always, Always],
            ),
            (
                "R `LeftOut`, one without a language, alike, an unknown film", None, german(),
                vec![("eng", "DTS", "0"), ("", "DTS", "0")], None, left_out, [Never, Always, Always],
            ),
            // Not in the design's table: what the user's "keep" on R changes, and a title of which nothing is kept.
            (
                "R `LeftOut` and kept by the user, one open, alike", Some("es"), german(),
                vec![("spa", "DTS", "0"), ("deu", "DTS", "0")], Some((1, KEEP)), left_out, [Always, CorAlways, Always],
            ),
            (
                "R kept by the user, one settled by its mark", Some("en"), every(),
                vec![("eng", "DTS", "0"), ("eng", "DD", "512")], Some((1, KEEP)), own, [Never, Never, M],
            ),
            (
                "no R, one kept by the user in a language not chosen, one without a language", Some("en"),
                list(&["own"]),
                vec![("deu", "DTS", "0"), ("", "DTS", "0")], Some((1, KEEP)), None, [Never, C, Always],
            ),
            (
                "no R, two in languages not chosen, alike", Some("es"), list(&["own"]),
                vec![("deu", "DTS", "0"), ("fra", "DTS", "0")], None, None, [Never, Never, Never],
            ),
        ];
        for (shape, original, languages, tracks, word, main_is, [levels, checksums, menu]) in shapes {
            let title = title_of(&tracks);
            for case in 0..16 {
                let [first, commentaries, blind, twice] = [1, 2, 4, 8].map(|bit| case & bit != 0);
                let answers = Answers {
                    sound_tracks: if first { SoundTracks::First } else { SoundTracks::Every },
                    commentaries: left_out_if(commentaries),
                    sound_for_blind: left_out_if(blind),
                    same_track_twice: left_out_if(twice),
                    ..sound_in(languages.clone())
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
                let copy = if matches!(checksums, CorM | CorAlways) { C } else { checksums };
                let named = matches!(checksums, Always | CorAlways) || (checksums == CorM && m);
                let copy = cell_is(if copy == C { C } else { Never }, twice, why_copy);
                let named = Due {
                    due: named,
                    why: "two tracks have the same format and size, and the menu can name one of them",
                };
                let why_menu = if m {
                    "the menu can name a track that the answers leave out"
                } else {
                    "the menu can say that a kept track is not the movie's sound"
                };
                let expected = [
                    (Pass::Levels, cell_is(levels, l, why_levels)),
                    (Pass::Checksums, if named.due && !copy.due { named } else { copy }),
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
        shapes.push(("English among others", english, vec![full, full], BTreeSet::new(), T));
        let sound = ("spa", "DTS", "0");
        let why = "there are two or more tracks, and the answers do not keep every kind";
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
                for (shape, languages, tracks, removed, cell) in &shapes {
                    let expected = (Pass::Subtitles, cell_is(*cell, t, why));
                    assert_eq!(read(tracks, removed, &answers(languages)), expected, "{shape}: {deaf:?} {case}");
                }
                // Where English is not chosen: a Spanish film's own language, German, or none.
                let german = SubtitleLanguages::List(languages(&["deu"]));
                for languages in own_and_none.iter().chain([&german]) {
                    let (_, due) = read(&[full, full], &BTreeSet::new(), &answers(languages));
                    assert!(!due.due, "{languages:?}: {deaf:?} {case}");
                }
                let (_, due) = read(&[full, full], &BTreeSet::new(), &answers(&german));
                assert_eq!(due.why, ALIKE);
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
            (2, KEEP, Settled),
            (3, KEEP, Settled),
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
            format: "AC-3".to_string(),
            counts,
        };
        assert_eq!(facts.sound[3], german);
        let nameless = Sound {
            stream: 5,
            standing: NoLanguage,
            answered: false,
            language: None,
            format: "Dolby Digital".to_string(),
            counts: Counts::default(),
        };
        assert_eq!(facts.sound[4], nameless);
    }

    #[test]
    fn a_track_the_user_kept_is_measured_where_another_could_go_for_it() {
        let first = |commentaries| Answers {
            sound_tracks: SoundTracks::First,
            commentaries: left_out_if(commentaries),
            ..everything()
        };
        let work = wanted_languages(Some("es"));
        let read = |title: &Title, kept: &[u32], answers: &Answers| {
            let words = kept.iter().map(|stream| (*stream, KEEP)).collect();
            let audio = AudioFacts { reviewed: Some(&words), ..AudioFacts::default() };
            let facts = TitleFacts::read(title, &work, &audio, &BTreeSet::new(), &FileTracks::new(), answers);
            (level_streams(answers, &facts), passes(answers, &facts)[0].1.why)
        };
        let commentary = "a commentary that nothing marks would be left out, and one of these tracks could be one";
        let one_each = "only one track of each language stays, and it must not be a commentary";
        // An open track of its language could go for it. Where every track stays, only the open one is in question.
        let title = title_of(&[("spa", "DTS", "0"), ("eng", "DTS", "0"), ("eng", "DD", "0")]);
        assert_eq!(read(&title, &[2], &first(true)), (Some((1, vec![2, 3])), commentary));
        assert_eq!(read(&title, &[2], &first(false)), (Some((1, vec![2, 3])), one_each));
        let every = Answers { sound_tracks: SoundTracks::Every, ..first(true) };
        assert_eq!(read(&title, &[2], &every), (Some((1, vec![3])), commentary));
        // Not one of another language, and not the main one.
        let title = title_of(&[("spa", "DTS", "0"), ("eng", "DTS", "0"), ("deu", "DD", "0")]);
        assert_eq!(read(&title, &[2], &first(true)).0, Some((1, vec![3])));
        let title = title_of(&[("spa", "DTS", "0"), ("spa", "DD", "0")]);
        assert_eq!(read(&title, &[2], &first(true)).0, None);
        // But a marked track that the user kept too can put the main one behind it.
        let title = title_of(&[("spa", "DD stereo", "1"), ("spa", "DD mono", "0"), ("spa", "DD stereo", "0")]);
        for commentaries in [true, false] {
            assert_eq!(read(&title, &[1, 3], &first(commentaries)), (Some((2, vec![3])), one_each));
        }
        assert_eq!(read(&title, &[3], &first(false)).0, None);
        let words = BTreeMap::from([(1, KEEP), (3, KEEP)]);
        let kept = |verdict: Verdict| {
            let audio = AudioFacts {
                reviewed: Some(&words),
                verdicts: BTreeMap::from([(3, verdict)]),
                verdict_reference: Some(2),
                ..AudioFacts::default()
            };
            let decision = decide_audio(&title, &work, &audio, &first(true));
            decision.kept.iter().map(|track| track.stream).collect::<BTreeSet<u32>>()
        };
        assert_eq!(kept(Verdict::Keep), BTreeSet::from([1, 3]));
        assert_eq!(kept(Verdict::Commentary), BTreeSet::from([1, 2, 3]));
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

    #[test]
    fn the_passes_have_their_names() {
        let names = ["sound levels", "sound checksums", "subtitle timing and reading", "menu map"];
        assert_eq!(Pass::ALL.map(Pass::name), names);
    }
}
