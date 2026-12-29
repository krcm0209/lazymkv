//! The proof that a skip is safe (the what-to-keep design, part 10.4): made-up titles, each decided with everything
//! that can be found and again with only what `passes` calls due. One test takes sound titles from a fixed seed; the
//! other goes through every combination of the answers for a few titles, for the sound and for the subtitles.
//! `testsupport::skips` says what must be equal, and what need not be, the price of KO-5. A third side of the sound is
//! a disc whose menu map was made for another title. And each pass is called not due where it is, which must be found.

use std::collections::{BTreeMap, BTreeSet};

use super::tests::{title_of, Track, KEEP};
use super::*;
use crate::audio::rule::Verdict;
use crate::disc::StreamKind;
use crate::keep::FirstTrack;
use crate::lang::{language_name, wanted_languages};
use crate::lookup::discdb::DiscDbTitle;
use crate::menu::{map_streams, AudioRole};
use crate::remembered::{signature, AudioOverrideEntry, By, SubtitleOverride};
use crate::settings::Settings;
use crate::subtitle::text::{Decision, Role, COMMENTARY_NOTE};
use crate::testsupport::skips::{
    everything, left_out_if, list, sound_answers, sound_differs, subtitle_answers, Change, Difference, Exception,
    SubtitlePair, Tally,
};
use crate::tracks::audio::MenuConfirmation;
use crate::tracks::subtitle::{decide_subtitles, SubtitleDecision, SubtitleFacts, SubtitleTrack};
use crate::tracks::SubtitleRole;

/// How many titles are made.
const CASES: u64 = 8_000;

/// Numbers from a seed (SplitMix64), the same ones on every machine.
struct Numbers(u64);

impl Numbers {
    fn one_of<T: Clone>(&mut self, items: &[T]) -> T {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut number = self.0;
        number = (number ^ (number >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        number = (number ^ (number >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        number ^= number >> 31;
        items[(number % items.len() as u64) as usize].clone()
    }
}

const LANGUAGES: [&str; 6] = ["eng", "eng", "eng", "spa", "deu", ""];
const FORMATS: [&str; 6] = ["DTS", "DTS", "DD", "DD stereo", "DD mono", "MA stereo"];
/// The flags of a simpler copy, as MakeMKV writes them: derived, and core audio. A menu map has no number for it.
const COPY: &str = "2304";
/// A simpler copy without the mark of core audio, which a map could name. No scan is known that has one.
const BARE_COPY: &str = "2048";

/// What is known of some titles beside their tracks.
#[derive(Clone, Debug, Default)]
struct Beside {
    /// TheDiscDB's record of the title.
    described: Option<DiscDbTitle>,
    /// What was remembered of an earlier rip.
    remembered: Vec<AudioOverrideEntry>,
    /// The tracks that MakeMKV removed as empty.
    removed: BTreeSet<u32>,
}

/// TheDiscDB's record of `title`, which describes these streams so.
fn record_of(title: &Title, described: &[(u32, &str)]) -> DiscDbTitle {
    let track = |stream: &Stream| {
        let kind = match stream.kind {
            StreamKind::Video => "Video",
            StreamKind::Audio => "Audio",
            StreamKind::Subtitles => "Subtitles",
        };
        let audio_type = match stream.channels {
            Some(1) => Some("Mono"),
            Some(2) => Some("Stereo"),
            Some(6) => Some("Surround 5.1"),
            _ => None,
        };
        let description = described.iter().find(|(number, _)| *number == stream.number).map(|(_, text)| *text);
        serde_json::json!({"index": stream.number, "type": kind, "name": stream.codec_long, "audio_type": audio_type,
                           "language_code": stream.language,
                           "language": stream.language.as_deref().and_then(language_name), "description": description})
    };
    let tracks: Vec<serde_json::Value> = title.streams.iter().map(track).collect();
    serde_json::from_value(serde_json::json!({"index": 0, "tracks": tracks})).unwrap()
}

/// Which passes run on the side that is compared with everything.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Runs {
    /// Those that are due.
    Due,
    /// These and one more.
    And(Pass),
    /// Those but one, as a table would have it that is wrong about that one.
    But(Pass),
}

/// One title with what is known of it, the answers, and what a pass that runs would find.
#[derive(Debug)]
struct Case {
    film: Wanted,
    tracks: Vec<Track>,
    title: Title,
    words: BTreeMap<u32, AudioOverride>,
    answers: Answers,
    facts: TitleFacts,
    /// For each track the first one with its packets. Only tracks of one format and size can have the same.
    packets: Vec<usize>,
    /// What the levels say of the tracks with these packets, measured against the main one alone. Empty when nothing is
    /// known of them, though they were due.
    heard: Vec<Verdict>,
    /// Whether D21's veto holds.
    veto: bool,
    /// The track the levels were measured against, when it is not the table's main one; then all is `Keep`.
    another: Option<u32>,
    /// What the menu names.
    menu: BTreeMap<u32, MenuConfirmation>,
    menu_play: Option<u32>,
    beside: Beside,
}

impl Case {
    /// A title of which the passes find nothing: no two tracks have the same packets, the levels say nothing, and the
    /// menu names none. `counts` are those of the file's tracks.
    fn known(
        film: Option<&str>,
        tracks: &[Track],
        title: &Title,
        counts: &[Counts],
        beside: &Beside,
        words: BTreeMap<u32, AudioOverride>,
        answers: Answers,
    ) -> Case {
        let film = wanted_languages(film);
        let file = tracks.iter().zip(counts).zip(1..).map(|(((_, format, _), counts), stream)| {
            (stream, (format.to_string(), *counts))
        });
        let file = file.filter(|(stream, _)| !beside.removed.contains(stream)).collect();
        let known = AudioFacts {
            discdb: beside.described.as_ref(),
            remembered: Some(&beside.remembered),
            reviewed: Some(&words),
            ..AudioFacts::default()
        };
        let facts = TitleFacts::read(title, &film, &known, &beside.removed, &file, &answers);
        Case {
            film,
            tracks: tracks.to_vec(),
            title: title.clone(),
            words,
            answers,
            facts,
            packets: (0..tracks.len()).collect(),
            heard: Vec::new(),
            veto: false,
            another: None,
            menu: BTreeMap::new(),
            menu_play: (1..).zip(tracks).find(|(_, (.., flags))| *flags == "0").map(|(stream, _)| stream),
            beside: beside.clone(),
        }
    }

    fn of(seed: u64) -> Case {
        let mut numbers = Numbers(seed);
        let films = [(Some("en"), "eng"), (Some("es"), "spa"), (Some("es"), "spa"), (None, "spa")];
        let (film, own) = numbers.one_of(&films);
        let mut tracks: Vec<Track> = Vec::new();
        for at in 0..numbers.one_of(&[1, 2, 2, 3, 3, 3, 4, 4, 4]) {
            // A simpler copy has the language of its track, which stands right before it, and another format. And some
            // discs have the same track twice.
            let before = tracks.last().filter(|(.., flags)| *flags != COPY).copied();
            let track = match (before, numbers.one_of(&[1, 1, 2, 2, 3, 3, 3, 3])) {
                (Some((language, format, _)), 1) if format != "DD" => (language, "DD", COPY),
                (Some(before), 2) => before,
                _ => (
                    // The film's own language stands first on most discs.
                    if at == 0 { numbers.one_of(&[own, own, own, "deu"]) } else { numbers.one_of(&LANGUAGES) },
                    numbers.one_of(&FORMATS),
                    numbers.one_of(&["0", "0", "0", "0", "0", "0", "1", "4"]),
                ),
            };
            tracks.push(track);
        }
        let bytes: Vec<Option<u64>> =
            tracks.iter().map(|_| numbers.one_of(&[Some(900), Some(900), Some(901), None])).collect();
        let streams: Vec<u32> = (1..=tracks.len() as u32).collect();
        let mut words = BTreeMap::new();
        for _ in 0..numbers.one_of(&[0, 1, 1, 1, 2]) {
            let word = numbers.one_of(&[KEEP, KEEP, KEEP, AudioOverride::Commentary, AudioOverride::Drop]);
            words.insert(numbers.one_of(&streams), word);
        }
        let lists: [&[&str]; 5] = [&["own"], &["eng"], &["own", "eng"], &["own", "deu"], &["deu"]];
        let languages = numbers.one_of(&[None, Some(0), Some(1), Some(2), Some(3), Some(4)]);
        let answers = Answers {
            sound_languages: languages.map_or(SoundLanguages::Every, |at: usize| list(lists[at])),
            sound_tracks: numbers.one_of(&[SoundTracks::Every, SoundTracks::First]),
            commentaries: left_out_if(numbers.one_of(&[true, false])),
            sound_for_blind: left_out_if(numbers.one_of(&[true, false])),
            same_track_twice: left_out_if(numbers.one_of(&[true, false])),
            first_language: numbers.one_of(&[Language::Own, Language::Code("eng".to_string())]),
            first_track: numbers.one_of(&[FirstTrack::Speakers, FirstTrack::Quality]),
            ..everything()
        };
        let counts: Vec<Counts> = bytes.iter().map(|bytes| Counts { frames: Some(9), bytes: *bytes }).collect();
        let title = title_of(&tracks);
        let nameable = map_streams(&title).audio;
        let known = Case::known(film, &tracks, &title, &counts, &Beside::default(), words, answers);
        let mut packets: Vec<usize> = Vec::new();
        for at in 0..tracks.len() {
            let same_size = |other: usize| match (bytes[at], bytes[other]) {
                (Some(one), Some(other)) => one == other,
                _ => true,
            };
            let could_be = |first: usize| {
                let mut group = (0..at).filter(|other| packets[*other] == first);
                tracks[first].1 == tracks[at].1 && group.all(same_size)
            };
            let twin = (0..at).find(|first| packets[*first] == *first && could_be(*first));
            let twin = twin.filter(|_| tracks[at].2 != COPY && numbers.one_of(&[true, false]));
            packets.push(twin.unwrap_or(at));
        }
        let kinds = [
            Verdict::Keep,
            Verdict::Keep,
            Verdict::Commentary,
            Verdict::Commentary,
            Verdict::ReferenceUnclear,
            Verdict::NoteCommentary,
            Verdict::AdPattern,
        ];
        let heard = tracks.iter().map(|_| numbers.one_of(&kinds)).collect();
        let could_be_main = |stream: &u32| {
            tracks[*stream as usize - 1].2 != COPY && known.facts.main.is_some_and(|(main, _)| main != *stream)
        };
        let others: Vec<u32> = streams.iter().copied().filter(could_be_main).collect();
        let neither = (false, false);
        let (veto, elsewhere) = numbers.one_of(&[neither, neither, neither, (true, false), (false, true)]);
        let another = (elsewhere && !others.is_empty()).then(|| numbers.one_of(&others));
        let mut menu = BTreeMap::new();
        for _ in 0..numbers.one_of(&[0, 0, 1, 1, 2]) {
            let role = numbers.one_of(&[AudioRole::Commentary, AudioRole::AudioDescription]);
            menu.insert(numbers.one_of(&nameable), MenuConfirmation { role, choices: Vec::new(), labels: Vec::new() });
        }
        Case { packets, heard, veto, another, menu, ..known }
    }

    /// The track that the levels are measured against: the table's main one. Where MakeMKV removed a track it is said
    /// here again which one that must be, the first open one that is left, since without one nothing is measured and
    /// nothing could differ (KP4-E23).
    fn main(&self) -> Option<u32> {
        let mut left = self.facts.sound.iter().filter(|sound| sound.standing == Standing::Open);
        let stands_in = || left.next().filter(|_| !self.beside.removed.is_empty()).map(|sound| sound.stream);
        self.facts.main.map(|(main, _)| main).or_else(stands_in)
    }

    /// The tracks that the content rule is given when everything is measured: every one beside the main track that is
    /// in a language, and that the user kept or that nothing marks and that is in a chosen one.
    fn candidates(&self) -> Vec<u32> {
        let Some(main) = self.main() else {
            return Vec::new();
        };
        let could_be_one = |sound: &&Sound| {
            matches!(sound.standing, Standing::Open | Standing::Kept)
                && sound.language.is_some()
                && main != sound.stream
        };
        self.facts.sound.iter().filter(could_be_one).map(|sound| sound.stream).collect()
    }

    fn heard(&self, stream: u32) -> Verdict {
        let packets = |stream: u32| self.packets[stream as usize - 1];
        let is_the_main = self.main().is_some_and(|main| packets(main) == packets(stream));
        if is_the_main { Verdict::Keep } else { self.heard[packets(stream)] }
    }

    /// The verdicts on the tracks `asked`, as the content rule gives them (`audio::rule::results`). They depend on each
    /// other in two ways. Where the packets are compared (`hashed`), a second copy has the verdict of the first one,
    /// and `Keep` when that is the main track. And a track that is suspected against a main track in another language
    /// is measured again, against the first one of its own language: it is only noted when that one is suspected too,
    /// as its own twin is where the packets are not compared.
    fn verdicts(&self, asked: &[u32], hashed: bool) -> BTreeMap<u32, Verdict> {
        let Some(main) = self.main().filter(|_| !self.heard.is_empty()) else {
            return BTreeMap::new();
        };
        let packets = |stream: u32| self.packets[stream as usize - 1];
        let language = |stream: u32| self.tracks[stream as usize - 1].0;
        let twin = |stream: u32| {
            let earlier = asked.iter().copied().filter(|other| *other < stream);
            [main].into_iter().chain(earlier).find(|other| hashed && packets(*other) == packets(stream))
        };
        let measured = |stream: u32| {
            let mut of_its_language = asked.iter().copied().filter(|other| language(*other) == language(stream));
            let first = of_its_language.find(|other| twin(*other).is_none());
            let beside_another = first.is_some_and(|first| first != stream && self.heard(first) == Verdict::Commentary);
            match self.heard(stream) {
                _ if self.veto => Verdict::ReferenceUnclear,
                Verdict::Commentary if language(stream) == language(main) => Verdict::Commentary,
                Verdict::Commentary if beside_another => Verdict::NoteCommentary,
                Verdict::Commentary => Verdict::CommentaryCrossLanguage,
                verdict => verdict,
            }
        };
        let verdict = |stream: u32| match twin(stream) {
            Some(first) if first == main => Verdict::Keep,
            first => measured(first.unwrap_or(stream)),
        };
        let asked = asked.iter().copied().filter(|stream| Some(*stream) != self.another);
        asked.map(|stream| (stream, if self.another.is_some() { Verdict::Keep } else { verdict(stream) })).collect()
    }

    /// What the passes find: the levels of the tracks `asked`, and the checksums and the menu where these ran.
    fn found(&self, asked: &[u32], hashed: bool, menu: bool) -> AudioFacts<'_> {
        let verdicts = self.verdicts(asked, hashed);
        let sums = (1..).zip(&self.packets).map(|(stream, first)| (stream, format!("{first:032}")));
        let sums = sums.filter(|(stream, _)| !self.beside.removed.contains(stream));
        AudioFacts {
            discdb: self.beside.described.as_ref(),
            remembered: Some(&self.beside.remembered),
            md5: if hashed { sums.collect() } else { BTreeMap::new() },
            veto_holds: self.veto && !verdicts.is_empty(),
            verdict_reference: self.another.or(self.main()).filter(|_| !verdicts.is_empty()),
            verdicts,
            menu: if menu { self.menu.clone() } else { BTreeMap::new() },
            menu_play: self.menu_play.filter(|_| menu),
            reviewed: Some(&self.words),
            ..AudioFacts::default()
        }
    }

    /// What is found when every pass runs. A verdict on a track that is no candidate is there too, and must not be
    /// read.
    fn all(&self) -> AudioFacts<'_> {
        let candidates = self.candidates();
        let mut found = self.found(&candidates, true, true);
        let Some(main) = self.main().filter(|_| !self.heard.is_empty()) else {
            return found;
        };
        for sound in self.facts.sound.iter().filter(|sound| sound.standing != Standing::Simpler) {
            if [Some(main), self.another].contains(&Some(sound.stream)) || candidates.contains(&sound.stream) {
                continue;
            }
            let verdict = match (self.veto, self.another) {
                (true, _) => Verdict::ReferenceUnclear,
                (_, Some(_)) => Verdict::Keep,
                _ => self.heard(sound.stream),
            };
            found.verdicts.insert(sound.stream, verdict);
            found.verdict_reference = self.another.or(Some(main));
            found.veto_holds = self.veto;
        }
        found
    }

    /// What is found when only these passes run.
    fn found_by(&self, runs: Runs) -> AudioFacts<'_> {
        let is_run = |pass: Pass| match runs {
            Runs::And(also) if also == pass => true,
            Runs::But(left_out) if left_out == pass => false,
            _ => due(pass, &self.answers, &self.facts).due,
        };
        let asked = match level_streams(&self.answers, &self.facts) {
            _ if runs == Runs::And(Pass::Levels) => self.candidates(),
            Some((_, asked)) if is_run(Pass::Levels) => asked,
            _ => Vec::new(),
        };
        self.found(&asked, is_run(Pass::Checksums), is_run(Pass::MenuMap))
    }

    /// What is found when the passes run that are due, and the disc has a menu map all the same, since another title
    /// needs one: Decide reads it for every title. The checksums that only a map would need are not there. None where
    /// the title needs the map itself, or the map names none of its tracks.
    fn found_beside_a_map(&self) -> Option<AudioFacts<'_>> {
        let is_due = |pass: Pass| due(pass, &self.answers, &self.facts).due;
        let asked = level_streams(&self.answers, &self.facts).map(|(_, asked)| asked).unwrap_or_default();
        let is_read = !is_due(Pass::MenuMap) && !self.menu.is_empty();
        is_read.then(|| self.found(&asked, is_due(Pass::Checksums), true))
    }

    fn decided(&self, found: &AudioFacts<'_>) -> AudioDecision {
        decide_audio(&self.title, &self.film, found, &self.answers)
    }

    /// What is not the same in the decision with `left` as in the one with everything, and the exceptions that hold.
    fn compare(&self, everything: &AudioFacts<'_>, left: &AudioFacts<'_>) -> (Option<Difference>, Vec<Exception>) {
        let exceptions = Exception::of_sound(&self.facts, &self.answers, everything, left);
        (sound_differs(&self.decided(everything), &self.decided(left), &exceptions), exceptions)
    }

    /// Decides the title with everything and with what `runs`, and counts how the two compare. Of a difference it says
    /// which passes would each make the two equal again. `at` is the title's place in the list, or its seed.
    fn decide_twice(&self, at: usize, runs: Runs, tally: &mut Tally) {
        let (everything, left) = (self.all(), self.found_by(runs));
        if everything == left {
            tally.equal += 1;
            return;
        }
        let (difference, exceptions) = self.compare(&everything, &left);
        tally.add(&exceptions);
        if let Some(Difference { part, how }) = difference {
            let helps = |pass: &Pass| self.compare(&everything, &self.found_by(Runs::And(*pass))).0.is_none();
            let missed: Vec<Pass> = Pass::ALL.into_iter().filter(helps).collect();
            tally.differs(format!("{part}, for want of {missed:?}"), at, || {
                let (all, few) = (self.decided(&everything), self.decided(&left));
                format!("title {at}, {how}: {self:#?}\nwith everything: {all:#?}\nwith what is due: {few:#?}")
            });
        }
    }

    /// Decides the title as `found_beside_a_map` has it, and counts how what is kept and what is asked compare with
    /// both other sides.
    fn decide_beside_a_map(&self, at: usize, tally: &mut Tally) {
        let Some(found) = self.found_beside_a_map() else {
            return;
        };
        let (everything, left) = (self.all(), self.found_by(Runs::Due));
        let [all, map, few] = [&everything, &found, &left].map(|found| self.decided(found));
        let mut only_named = Exception::of_sound(&self.facts, &self.answers, &found, &left);
        only_named.retain(|exception| [Exception::OnlySoundNamed, Exception::RemovedNamed].contains(exception));
        tally.add(&only_named);
        // Of the names, the kinds and the order the proof of the table says enough.
        only_named.push(Exception::MenuNotRead);
        for (one, other, sides, but) in [
            (&all, &map, "everything and a map", vec![Exception::MenuNotRead]),
            (&map, &few, "a map and none", only_named),
        ] {
            if let Some(Difference { part, how }) = sound_differs(one, other, &but) {
                tally.differs(format!("{part}, between {sides}"), at, || format!("title {at}, {how}: {self:#?}"));
            }
        }
    }
}

#[test]
fn a_made_up_title_is_decided_the_same_without_what_is_not_due() {
    let (mut tally, mut maps) = (Tally::default(), Tally::default());
    for seed in 0..CASES {
        let case = Case::of(seed);
        case.decide_twice(seed as usize, Runs::Due, &mut tally);
        case.decide_beside_a_map(seed as usize, &mut maps);
    }
    tally.close("sound titles from a seed");
    maps.close("the same beside a map that another title needs");
}

/// The most pairs of decisions for the sound and for the subtitles.
const MOST_SOUND: u64 = 400_000;
const MOST_SUBTITLES: u64 = 20_000;

/// One made-up title with sound, and what is known of it before anything is measured.
struct SoundTitle {
    film: Option<&'static str>,
    tracks: Vec<Track>,
    title: Title,
    counts: Vec<Counts>,
    /// Two of the tracks, counted from 0, that have the same size and can have the same packets.
    alike: Option<[usize; 2]>,
    beside: Beside,
}

impl SoundTitle {
    /// A title whose tracks all have other sizes.
    fn of(film: Option<&'static str>, tracks: &[Track]) -> SoundTitle {
        let counts = (900..).zip(tracks).map(|(bytes, _)| Counts { frames: Some(9), bytes: Some(bytes) }).collect();
        SoundTitle {
            film,
            tracks: tracks.to_vec(),
            title: title_of(tracks),
            counts,
            alike: None,
            beside: Beside::default(),
        }
    }

    fn alike(mut self, one: usize, other: usize) -> SoundTitle {
        self.counts[other] = self.counts[one];
        SoundTitle { alike: Some([one, other]), ..self }
    }
}

fn sound_titles() -> Vec<SoundTitle> {
    let [dts, dolby, stereo] = ["DTS", "DD", "DD stereo"];
    let (marked, for_blind) = ("1", "4");
    let of = SoundTitle::of;
    let film = |stream: usize| ("eng", if stream == 1 { dts } else { stereo }, "0");
    let mut every = vec![
        // The film's own sound with its simpler copy, a commentary that nothing marks and its twin, and a dub.
        of(
            Some("en"),
            &[("eng", dts, "0"), ("eng", dolby, COPY), ("eng", stereo, "0"), ("eng", stereo, "0"), ("spa", dolby, "0")],
        )
        .alike(2, 3),
        // The main track twice, a marked commentary, and a third language.
        of(Some("en"), &[("eng", dts, "0"), ("eng", dts, "0"), ("eng", stereo, marked), ("deu", dolby, "0")])
            .alike(0, 1),
        // A dub stands first, a track names no language, and a marked commentary looks like one that nothing marks.
        of(
            Some("en"),
            &[("spa", dolby, "0"), ("eng", dts, "0"), ("eng", stereo, "0"), ("eng", stereo, marked), ("", dolby, "0")],
        )
        .alike(2, 3),
        // Two dubs, of which the English one has a commentary twice, and one for blind viewers.
        of(
            Some("es"),
            &[
                ("spa", dts, "0"),
                ("eng", dts, "0"),
                ("eng", stereo, "0"),
                ("eng", stereo, "0"),
                ("deu", dolby, "0"),
                ("spa", stereo, for_blind),
            ],
        )
        .alike(2, 3),
        // The main track twice, a dub with its simpler copy and a marked commentary, and one without a language.
        of(
            Some("es"),
            &[
                ("spa", dts, "0"),
                ("spa", dts, "0"),
                ("eng", dts, "0"),
                ("eng", dolby, COPY),
                ("eng", stereo, marked),
                ("", dolby, "0"),
            ],
        )
        .alike(0, 1),
        // None in the film's own language.
        of(
            Some("es"),
            &[("eng", dts, "0"), ("", dolby, "0"), ("eng", stereo, "0"), ("eng", stereo, "0"), ("deu", dolby, "0")],
        )
        .alike(2, 3),
        // Two languages with tracks of one size, and nobody knows the film's own.
        of(None, &[("eng", dts, "0"), ("spa", dts, "0"), ("eng", stereo, "0"), ("", dolby, "0")]).alike(0, 1),
        of(
            None,
            &[
                ("deu", dts, "0"),
                ("eng", dolby, "0"),
                ("eng", dolby, "0"),
                ("eng", stereo, marked),
                ("spa", dolby, "0"),
            ],
        )
        .alike(1, 2),
        // One sound track alone, which the menu can name (KP4-R13), and one with its simpler copy.
        of(Some("en"), &[film(1)]),
        of(Some("es"), &[film(1), ("eng", dolby, COPY)]),
        // Two sound tracks, and a copy that the menu can name. With one sound track such a title is not here: there the
        // menu's word can leave the copy out while no map is due, and KP4-R13 does not say what holds.
        of(Some("en"), &[film(1), ("eng", dolby, BARE_COPY), film(2)]),
    ];
    // MakeMKV removed the main track, so the levels are measured against the second one (KP4-E23).
    let mut removed = of(Some("en"), &[film(1), film(2), ("spa", dolby, "0")]);
    removed.beside.removed.insert(1);
    // Only TheDiscDB says that the second track is a commentary, and the third one for blind viewers.
    let mut described = of(Some("en"), &[film(1), film(2), ("eng", dolby, "0"), ("spa", dolby, "0")]);
    described.beside.described =
        Some(record_of(&described.title, &[(2, "Director's Commentary"), (3, "Descriptive Audio")]));
    // On an earlier rip the rules kept the main track and its twin. That is no word of the user's (KP4-E19).
    let mut remembered = of(Some("en"), &[film(1), film(1), film(2)]).alike(0, 1);
    let by_rules = |stream: usize| {
        let signature = signature(&remembered.title.streams, stream);
        AudioOverrideEntry { signature, action: KEEP, by: Some(By::Rules) }
    };
    remembered.beside.remembered = [1, 2].map(by_rules).to_vec();
    // Of three tracks with one size the second one does not say how many frames it has, and the third one has others.
    let mut frames = of(Some("en"), &[film(1), film(2), film(3), film(4)]).alike(1, 2);
    frames.counts[2].frames = None;
    frames.counts[3] = Counts { frames: Some(8), ..frames.counts[1] };
    every.extend([removed, described, remembered, frames]);
    every
}

impl Case {
    /// What the levels can say, measured against the table's main track: nothing, nothing against any track, one thing
    /// against one, or that the main track is unclear; and nothing against any, measured against another main track.
    fn every_level(&self) -> Vec<(Vec<Verdict>, bool, Option<u32>)> {
        let keep = vec![Verdict::Keep; self.tracks.len()];
        let mut every = vec![(Vec::new(), false, None), (keep.clone(), false, None), (keep.clone(), true, None)];
        let candidates = self.candidates();
        // Without a candidate nothing is measured, so no verdict comes with another main track.
        every.extend(candidates.first().map(|another| (keep.clone(), false, Some(*another))));
        for stream in candidates {
            for verdict in
                [Verdict::Commentary, Verdict::ReferenceUnclear, Verdict::NoteCommentary, Verdict::AdPattern]
            {
                let mut heard = keep.clone();
                heard[self.packets[stream as usize - 1]] = verdict;
                every.push((heard, false, None));
            }
        }
        every
    }

    /// What the menu can name, of the tracks that a map has a number for: none, one that is not marked as a commentary
    /// or for blind viewers, or the main track and one more as commentaries.
    fn every_menu(&self) -> Vec<BTreeMap<u32, MenuConfirmation>> {
        let named = |streams: &[u32], role: AudioRole| -> BTreeMap<u32, MenuConfirmation> {
            let as_role = || MenuConfirmation { role, choices: Vec::new(), labels: Vec::new() };
            streams.iter().map(|stream| (*stream, as_role())).collect()
        };
        let is_marked = |stream: &u32| !["0", BARE_COPY].contains(&self.tracks[*stream as usize - 1].2);
        let unmarked = map_streams(&self.title).audio.into_iter().filter(|stream| !is_marked(stream));
        let mut every = vec![BTreeMap::new()];
        for stream in unmarked {
            every.push(named(&[stream], AudioRole::Commentary));
            every.push(named(&[stream], AudioRole::AudioDescription));
            every.extend(self.main().filter(|main| *main != stream).map(|main| {
                named(&[main, stream], AudioRole::Commentary)
            }));
        }
        every
    }
}

/// One sound title with every answer: without the user's word everything that the levels, the menu and the checksums
/// can say together, and with one what each of them can say alone. `at` is its place, from 1. With `runs` other than
/// `Due`, only the pairs in which that pass is due, without a word, and up to the first difference.
fn prove_the_sound_of(at: usize, one: &SoundTitle, runs: Runs) -> [Tally; 2] {
    let (mut tally, mut maps) = (Tally::default(), Tally::default());
    let mut unmarked = (1..).zip(&one.tracks).filter(|(_, (.., flags))| *flags == "0").map(|(stream, _)| stream);
    let first = unmarked.next().expect("a track that nothing marks");
    let second = unmarked.next().unwrap_or(first);
    // Which track plays first is not one of the questions that are tried, so the titles take turns.
    let (first_language, first_track) = if at % 2 == 1 {
        (Language::Own, FirstTrack::Speakers)
    } else {
        (Language::Code("eng".to_string()), FirstTrack::Quality)
    };
    let words = [None, Some(KEEP), Some(AudioOverride::Commentary), Some(AudioOverride::Drop)];
    for answers in sound_answers(&first_language, first_track) {
        for word in words.iter().filter(|word| word.is_none() || runs == Runs::Due) {
            let words = word.iter().map(|word| (second, word.clone())).collect();
            let mut case =
                Case::known(one.film, &one.tracks, &one.title, &one.counts, &one.beside, words, answers.clone());
            if matches!(runs, Runs::But(pass) if !due(pass, &case.answers, &case.facts).due) {
                continue;
            }
            let menus = case.every_menu();
            for twins in [None, one.alike].into_iter().take(1 + usize::from(one.alike.is_some())) {
                if let Some([first, second]) = twins {
                    case.packets[second] = first;
                }
                for (level, (heard, veto, another)) in case.every_level().into_iter().enumerate() {
                    (case.heard, case.veto, case.another) = (heard, veto, another);
                    for (menu, named) in menus.iter().enumerate() {
                        let speak = [twins.is_some(), level > 0, menu > 0].into_iter().filter(|speaks| *speaks).count();
                        if word.is_none() || speak <= 1 {
                            case.menu = named.clone();
                            case.decide_twice(at, runs, &mut tally);
                            if runs == Runs::Due {
                                case.decide_beside_a_map(at, &mut maps);
                            } else if tally.different() > 0 {
                                return [tally, maps];
                            }
                        }
                    }
                }
            }
        }
    }
    [tally, maps]
}

/// Every sound title, each in a thread of its own.
fn prove_the_sound(runs: Runs) -> [Tally; 2] {
    let titles = sound_titles();
    std::thread::scope(|scope| {
        let prove = |(at, title)| scope.spawn(move || prove_the_sound_of(at, title, runs));
        let threads: Vec<_> = (1..).zip(&titles).map(prove).collect();
        threads.into_iter().fold(Default::default(), |[sides, maps]: [Tally; 2], one| {
            let [own_sides, own_maps] = one.join().unwrap();
            [sides.and(own_sides), maps.and(own_maps)]
        })
    })
}

/// One subtitle title with what a measure finds in it.
#[derive(Debug)]
struct Lines {
    film: Option<&'static str>,
    dvd: bool,
    tracks: Vec<Track>,
    /// When the events of each track start.
    times: Vec<Vec<f64>>,
    /// What the text rule can say of the tracks: first what agrees with their times, then what does not.
    texts: Vec<Vec<Decision>>,
    /// What TheDiscDB says of the tracks.
    described: Vec<(u32, &'static str)>,
}

impl Lines {
    /// What the pass can find: the times of all tracks with each text, and, less than that: the first track's alone,
    /// all times without a text, and with a track that was not read.
    fn found(&self) -> Vec<SubtitleFacts<'static>> {
        let events: BTreeMap<u32, Vec<f64>> = (1..).zip(self.times.iter().cloned()).collect();
        let first = events.iter().take(1).map(|(stream, times)| (*stream, times.clone())).collect();
        let last = BTreeMap::from([(self.tracks.len() as u32, "time cap of 60 s reached".to_string())]);
        vec![
            SubtitleFacts { events: first, ..SubtitleFacts::default() },
            SubtitleFacts { events: events.clone(), ..SubtitleFacts::default() },
            SubtitleFacts { events, unread: last, ..SubtitleFacts::default() },
        ]
    }
}

fn times(count: usize, first: f64, step: f64) -> Vec<f64> {
    (0..count).map(|event| first + step * event as f64).collect()
}

fn read_as(role: Role) -> Decision {
    Decision { role, review: None, note: None }
}

fn unsure(role: Role) -> Decision {
    Decision { review: Some("subtitle_ambiguous".to_string()), ..read_as(role) }
}

fn dropped_as(note: &str) -> Decision {
    Decision { note: Some(note.to_string()), ..read_as(Role::Drop) }
}

/// The subtitle titles.
fn subtitle_titles() -> Vec<Lines> {
    let (full, forced_only, nameless) = (("eng", "PGS", "0"), ("eng", "PGS", "6144"), ("", "PGS", "0"));
    let german = ("deu", "PGS", "0");
    let both = |mut one: Vec<f64>, other: Vec<f64>| {
        one.extend(other);
        one.sort_by(f64::total_cmp);
        one
    };
    let dialogue = || times(300, 10.0, 6.0);
    // With the sounds between the lines, for the deaf.
    let for_deaf = || both(dialogue(), times(60, 13.0, 6.0));
    let comments = || times(240, 12.5, 6.0);
    let in_between = || both(times(150, 10.0, 6.0), times(180, 912.5, 6.0));
    let few = || times(20, 100.0, 60.0);
    let (regular, sdh, forced) = (|| read_as(Role::Regular), || read_as(Role::Sdh), || read_as(Role::Forced));
    let commentary = || dropped_as(COMMENTARY_NOTE);
    let title = |film, dvd, tracks: &[Track], times: Vec<Vec<f64>>, texts: Vec<Vec<Decision>>| Lines {
        film,
        dvd,
        tracks: tracks.to_vec(),
        times,
        texts,
        described: Vec::new(),
    };
    let mut every = vec![
        title(Some("en"), false, &[full], vec![dialogue()], vec![vec![regular()], vec![unsure(Role::Keep)]]),
        title(
            Some("en"),
            false,
            &[full, full],
            vec![dialogue(), for_deaf()],
            vec![vec![regular(), sdh()], vec![sdh(), regular()], vec![regular(), unsure(Role::Keep)]],
        ),
        title(
            Some("es"),
            false,
            &[full, full],
            vec![dialogue(), comments()],
            vec![vec![regular(), commentary()], vec![regular(), sdh()]],
        ),
        title(
            Some("en"),
            false,
            &[full, full],
            vec![dialogue(), in_between()],
            vec![vec![regular(), sdh()], vec![regular(), commentary()]],
        ),
        title(
            None,
            false,
            &[full, full, full],
            vec![dialogue(), for_deaf(), comments()],
            vec![vec![regular(), sdh(), commentary()], vec![commentary(), regular(), sdh()]],
        ),
        title(
            Some("en"),
            false,
            &[full, full],
            vec![dialogue(), few()],
            vec![vec![regular(), forced()], vec![regular(), commentary()]],
        ),
        title(
            Some("es"),
            false,
            &[full, forced_only],
            vec![dialogue(), few()],
            vec![vec![regular(), forced()], vec![sdh(), dropped_as("partial_subtitle_dropped")]],
        ),
        title(
            Some("en"),
            true,
            &[("eng", "VobSub", "0"), ("eng", "VobSub", "1")],
            vec![dialogue(), comments()],
            vec![vec![regular(), commentary()], vec![regular(), sdh()]],
        ),
        title(
            Some("es"),
            true,
            &[("eng", "VobSub", "0"), ("eng", "CC", "0")],
            vec![dialogue(), for_deaf()],
            vec![vec![regular(), read_as(Role::SetAside)], vec![commentary(), read_as(Role::SetAside)]],
        ),
        title(
            Some("en"),
            false,
            &[full, nameless],
            vec![dialogue(), for_deaf()],
            vec![
                vec![regular(), sdh()],
                vec![regular(), dropped_as("not English (tag und)")],
                vec![regular(), unsure(Role::Keep)],
            ],
        ),
        // Only the counts name the tracks in another language (KP4-R5). Without them no name says "(SDH)" or "(Other)".
        title(
            Some("en"),
            false,
            &[full, german, german, german],
            vec![dialogue(), times(1_600, 10.0, 4.0), times(1_700, 10.0, 3.8), times(160, 100.0, 40.0)],
            vec![vec![regular()]],
        ),
        title(
            Some("es"),
            false,
            &[german, german],
            vec![times(1_600, 10.0, 4.0), times(159, 100.0, 40.0)],
            vec![Vec::new()],
        ),
    ];
    // TheDiscDB says what the English tracks and one of the German ones are.
    let mut described = title(
        Some("en"),
        false,
        &[full, full, full, german, german],
        vec![dialogue(), for_deaf(), comments(), dialogue(), comments()],
        vec![vec![regular(), sdh(), commentary()]],
    );
    described.described = vec![(2, "SDH"), (3, "Director's Commentary"), (5, "Commentary")];
    every.push(described);
    every
}

/// The subtitles of every title with every answer: each text, with and without the file's counts, and each word of the
/// user on the second track. Without a word also what `Lines::found` has, and counts that lack the first track. With
/// `runs` other than `Due`, only the pairs in which the pass is due, without a word, and up to the first difference of
/// each title.
fn prove_the_subtitles(runs: Runs) -> Tally {
    let mut tally = Tally::default();
    let settings = Settings::default();
    let words = [
        None,
        Some(SubtitleOverride::Keep { role: SubtitleRole::Regular }),
        Some(SubtitleOverride::Commentary),
        Some(SubtitleOverride::Drop),
    ];
    'titles: for (at, lines) in (1..).zip(subtitle_titles()) {
        let mut title = title_of(&lines.tracks);
        title.dvd_title = lines.dvd.then(|| "01".to_string());
        let record = record_of(&title, &lines.described);
        let film = wanted_languages(lines.film);
        let of_streams = |events: &dyn Fn(usize, usize) -> Option<usize>| -> BTreeMap<u32, Option<usize>> {
            (1..).zip(&lines.times).map(|(stream, times)| (stream as u32, events(stream, times.len()))).collect()
        };
        let texts: Vec<BTreeMap<u32, Decision>> =
            lines.texts.iter().map(|text| (1..).zip(text.iter().cloned()).collect()).collect();
        let events: BTreeMap<u32, Vec<f64>> = (1..).zip(lines.times.iter().cloned()).collect();
        let whole = |text| SubtitleFacts { events: events.clone(), text: Some(text), ..SubtitleFacts::default() };
        let whole: Vec<SubtitleFacts<'_>> = texts.iter().map(whole).collect();
        let less = lines.found();
        for answers in subtitle_answers() {
            let facts = TitleFacts::read(
                &title, &film, &AudioFacts::default(), &BTreeSet::new(), &FileTracks::new(), &answers,
            );
            let is_due = due(Pass::Subtitles, &answers, &facts).due;
            let is_tried = |word: &&Option<SubtitleOverride>| {
                word.is_none() || (lines.tracks.len() > 1 && runs == Runs::Due)
            };
            if runs != Runs::Due && !is_due {
                continue;
            }
            for word in words.iter().filter(is_tried) {
                let reviewed: BTreeMap<u32, SubtitleOverride> = word.iter().map(|word| (2, word.clone())).collect();
                let every_count = [
                    of_streams(&|_, events| Some(events)),
                    of_streams(&|_, _| None),
                    of_streams(&|stream, events| (stream != 1).then_some(events)),
                ];
                for (counted, counts) in every_count.into_iter().enumerate() {
                    let left = SubtitleFacts {
                        counts,
                        discdb: (!lines.described.is_empty()).then_some(&record),
                        reviewed: Some(&reviewed),
                        ..SubtitleFacts::default()
                    };
                    let less = less.iter().filter(|_| word.is_none() && counted == 0);
                    let whole = whole.iter().filter(|_| word.is_none() || counted < 2);
                    for found in whole.chain(less) {
                        if is_due && runs == Runs::Due {
                            tally.equal += 1;
                            continue;
                        }
                        let everything = SubtitleFacts {
                            events: found.events.clone(),
                            text: found.text,
                            unread: found.unread.clone(),
                            ..left.clone()
                        };
                        let decided = |found| decide_subtitles(&title, &film, found, &answers, &settings);
                        let (all, few) = (decided(&everything), decided(&left));
                        let pair = SubtitlePair {
                            title: &title,
                            work: &film,
                            answers: &answers,
                            facts: &facts,
                            is_due,
                            measured: &everything,
                            all: &all,
                            few: &few,
                        };
                        if let (Some(Difference { part, how }), _) = pair.compare(at, &mut tally) {
                            tally.differs(part.to_string(), at, || {
                                format!(
                                    "title {at}, {how}: {lines:#?}\n{answers:#?}\nword {word:?}, found \
                                     {everything:?}\nwith everything: {all:#?}\nwith what is due: {few:#?}",
                                )
                            });
                            if runs != Runs::Due {
                                continue 'titles;
                            }
                        }
                    }
                }
            }
        }
    }
    tally
}

/// The proof of the design's part 10.4 for made-up titles. Sound and subtitles are decided apart, so their answers are
/// not multiplied.
#[test]
fn taking_away_what_is_not_due_changes_nothing() {
    let ([sound, maps], subtitles) = (prove_the_sound(Runs::Due), prove_the_subtitles(Runs::Due));
    sound.close("sound");
    maps.close("sound beside a map that another title needs");
    subtitles.close("subtitles");
    assert!(sound.pairs <= MOST_SOUND && subtitles.pairs <= MOST_SUBTITLES, "too many pairs for each build");
}

/// The same titles with one pass not run although it is due: each of the four gives differences. So the proof above
/// finds a table that is wrong about any of them.
#[test]
fn a_pass_that_is_due_and_does_not_run_is_found() {
    for pass in Pass::ALL {
        let runs = Runs::But(pass);
        let tally = if pass == Pass::Subtitles {
            prove_the_subtitles(runs)
        } else {
            let [tally, _] = prove_the_sound(runs);
            tally
        };
        // Each title stops at its first difference.
        println!("without the {}: {} titles differ", pass.name(), tally.different());
        assert!(tally.different() > 0, "the made-up titles cannot show a wrong skip of the {}", pass.name());
    }
}

/// Picture subtitles in these languages, with their lines by the measure and by the file's count, decided with
/// everything and with the counts alone, and how the two compare. No pass is due for them. `change` alters the second
/// decision.
fn counted_alone(
    tracks: &[(&'static str, usize, Option<usize>)],
    change: &dyn Fn(&mut SubtitleDecision),
) -> (Tally, Option<Difference>) {
    let title = title_of(&tracks.iter().map(|(language, ..)| (*language, "PGS", "0")).collect::<Vec<Track>>());
    let (film, answers) = (wanted_languages(Some("en")), everything());
    let facts = TitleFacts::read(&title, &film, &AudioFacts::default(), &BTreeSet::new(), &FileTracks::new(), &answers);
    let counts = (1..).zip(tracks.iter().map(|(.., counted)| *counted)).collect();
    let left = SubtitleFacts { counts, ..SubtitleFacts::default() };
    let events = (1..).zip(tracks.iter().map(|(_, lines, _)| times(*lines, 10.0, 2.0))).collect();
    let everything = SubtitleFacts { events, ..left.clone() };
    let decided = |found| decide_subtitles(&title, &film, found, &answers, &Settings::default());
    let mut few = decided(&left);
    change(&mut few);
    let pair = SubtitlePair {
        title: &title,
        work: &film,
        answers: &answers,
        facts: &facts,
        is_due: due(Pass::Subtitles, &answers, &facts).due,
        measured: &everything,
        all: &decided(&everything),
        few: &few,
    };
    let mut tally = Tally::default();
    let (difference, _) = pair.compare(1, &mut tally);
    (tally, difference)
}

/// Where the count and the measure disagree on the forced flag of a track in another language than English, or on which
/// of two is for the deaf, another track can show by itself for whoever wants that language first. KP4-R5 is no excuse
/// for that.
#[test]
fn a_count_can_change_which_german_track_shows_by_itself() {
    use Change::*;
    // The lines by the measure and by the count, and what then differs.
    let german = |lines, counted| ("deu", lines, counted);
    let cases: [(&[(&str, usize, Option<usize>)], &[Change]); 11] = [
        (&[german(200, None)], &[]),
        (&[german(200, Some(100))], &[]),
        (&[german(1_501, None), german(150, None)], &[Name]),
        (&[german(4_000, Some(2_000)), german(300, Some(150))], &[]),
        (&[german(1_600, None), german(1_700, None)], &[ForDeaf]),
        // The file counts nothing: the short track loses its flag.
        (&[german(11, None), german(1, None)], &[ForcedByMeasure, Default]),
        // And of two full ones the longer one, which stands first, is not known to be for the deaf.
        (&[german(2, None), german(1, None)], &[ForDeaf, Default]),
        // The file counts half: a track of 150 to 298 lines beside a full one becomes a short one.
        (&[german(1_501, Some(751)), german(150, Some(75))], &[ForcedByCount, Default]),
        (&[german(2_990, Some(1_495)), german(298, Some(149))], &[ForcedByCount, Default]),
        // The halves are rounded: a short track can become a full one, and two full ones equal.
        (&[german(11, Some(6)), german(1, Some(1))], &[ForcedByMeasure, ForDeaf, Default]),
        (&[german(2, Some(1)), german(1, Some(1))], &[ForDeaf, Default]),
    ];
    for (tracks, changes) in cases {
        let (tally, difference) = counted_alone(tracks, &|_| ());
        assert_eq!(tally.changes.keys().copied().collect::<Vec<_>>(), changes, "{tracks:?}");
        let part = changes.contains(&Default).then_some("subtitles: which one shows by itself");
        assert_eq!(difference.map(|difference| difference.part), part, "{tracks:?}");
        let excused = if changes.is_empty() { BTreeMap::new() } else { BTreeMap::from([(Exception::OnlyCounted, 1)]) };
        assert_eq!(tally.exceptions, excused, "{tracks:?}");
    }
}

/// KP4-R5 excuses the names, the kinds and the flags of the German tracks alone.
#[test]
fn nothing_else_is_excused_where_only_the_counts_name_a_track() {
    let tracks = [("eng", 1_500, Some(1_500)), ("deu", 1_600, None), ("deu", 1_700, None), ("deu", 160, None)];
    let part_of = |change: &dyn Fn(&mut SubtitleDecision)| {
        let (tally, difference) = counted_alone(&tracks, change);
        assert_eq!(tally.exceptions, BTreeMap::from([(Exception::OnlyCounted, 1)]));
        difference.map(|difference| difference.part)
    };
    fn track(decision: &mut SubtitleDecision, stream: u32) -> &mut SubtitleTrack {
        decision.kept.iter_mut().find(|track| track.stream == stream).unwrap()
    }
    assert_eq!(part_of(&|_| ()), None);
    let left_out = part_of(&|few| few.kept.retain(|track| track.stream != 4));
    assert_eq!(left_out, Some("subtitles: which tracks are kept"));
    let asked = part_of(&|few| few.in_doubt.push(4));
    assert_eq!(asked, Some("subtitles: what is asked, and of which tracks"));
    let english_named = part_of(&|few| track(few, 1).name.push('!'));
    assert_eq!(english_named, Some("subtitles: the names"));
    let english_flagged = part_of(&|few| track(few, 1).forced = true);
    assert_eq!(english_flagged, Some("subtitles: the flags (forced, for the deaf)"));
    let english_last = part_of(&|few| few.kept.rotate_left(1));
    assert_eq!(english_last, Some("subtitles: the order"));
    let marked = part_of(&|few| track(few, 4).commentary = true);
    assert_eq!(marked, Some("subtitles: the flags (commentary, captions)"));
}
