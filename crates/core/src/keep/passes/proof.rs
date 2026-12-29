//! A small forerunner of the proof that a skip is safe (the what-to-keep design, part 10.4): made-up sound titles from
//! a fixed seed, each decided with everything that was found and again with only what `passes` calls due.

use std::collections::{BTreeMap, BTreeSet};

use super::tests::{everything, left_out_if, list, title_of, Track, KEEP};
use super::*;
use crate::audio::rule::Verdict;
use crate::keep::FirstTrack;
use crate::lang::wanted_languages;
use crate::menu::AudioRole;
use crate::tracks::audio::MenuConfirmation;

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

/// One title with what is known and found of it, and the answers.
#[derive(Debug)]
struct Case {
    film: Wanted,
    tracks: Vec<Track>,
    title: Title,
    /// The bytes of each track by the file's count; every track has the same number of frames.
    bytes: Vec<Option<u64>>,
    words: BTreeMap<u32, AudioOverride>,
    answers: Answers,
    facts: TitleFacts,
    /// What every pass found.
    found: AudioFacts<'static>,
}

const LANGUAGES: [&str; 6] = ["eng", "eng", "eng", "spa", "deu", ""];
/// The flag of a simpler copy.
const COPY: &str = "2048";

impl Case {
    fn of(seed: u64) -> Case {
        let mut numbers = Numbers(seed);
        let films = [(Some("en"), "eng"), (Some("es"), "spa"), (Some("es"), "spa"), (None, "spa")];
        let (film, own) = numbers.one_of(&films);
        let film = wanted_languages(film);
        let mut tracks: Vec<Track> = Vec::new();
        for at in 0..numbers.one_of(&[2, 3, 3, 4, 4]) {
            // A simpler copy has the language of its track, which stands right before it, and another format.
            let source = tracks.last().filter(|(_, format, flags)| *format != "DD" && *flags != COPY).copied();
            let track = match source.filter(|_| numbers.one_of(&[true, false, false, false])) {
                Some((language, ..)) => (language, "DD", COPY),
                None => (
                    // The film's own language stands first on most discs.
                    if at == 0 { numbers.one_of(&[own, own, own, "deu"]) } else { numbers.one_of(&LANGUAGES) },
                    numbers.one_of(&["DTS", "DTS", "DD", "DD stereo", "MA stereo"]),
                    numbers.one_of(&["0", "0", "0", "0", "0", "0", "1", "4"]),
                ),
            };
            tracks.push(track);
        }
        let bytes: Vec<Option<u64>> =
            tracks.iter().map(|_| numbers.one_of(&[Some(900), Some(900), Some(901), None])).collect();
        let streams: Vec<u32> = (1..=tracks.len() as u32).collect();
        let (commentary, drop) = (AudioOverride::Commentary, AudioOverride::Drop);
        let word = numbers.one_of(&[None, Some(KEEP), Some(KEEP), Some(KEEP), Some(commentary), Some(drop)]);
        let words = word.into_iter().map(|word| (numbers.one_of(&streams), word)).collect();
        let lists: [&[&str]; 5] = [&["own"], &["eng"], &["own", "eng"], &["own", "deu"], &["deu"]];
        let languages = numbers.one_of(&[None, Some(0), Some(1), Some(2), Some(3), Some(4)]);
        let answers = Answers {
            sound_languages: languages.map_or(SoundLanguages::Every, |at: usize| list(lists[at])),
            sound_tracks: numbers.one_of(&[SoundTracks::Every, SoundTracks::First, SoundTracks::First]),
            commentaries: left_out_if(numbers.one_of(&[true, false])),
            sound_for_blind: left_out_if(numbers.one_of(&[true, false])),
            same_track_twice: left_out_if(numbers.one_of(&[true, false])),
            first_language: numbers.one_of(&[Language::Own, Language::Code("eng".to_string())]),
            first_track: numbers.one_of(&[FirstTrack::Speakers, FirstTrack::Quality]),
            ..everything()
        };
        let title = title_of(&tracks);
        let file = tracks.iter().zip(&bytes).zip(1..).map(|(((_, format, _), bytes), stream)| {
            (stream, (format.to_string(), Counts { frames: Some(9), bytes: *bytes }))
        });
        let known = AudioFacts { reviewed: Some(&words), ..AudioFacts::default() };
        let facts = TitleFacts::read(&title, &film, &known, &BTreeSet::new(), &file.collect(), &answers);
        let mut case = Case { film, tracks, title, bytes, words, answers, facts, found: AudioFacts::default() };
        case.found = case.findings(&mut numbers);
        case
    }

    /// What the passes find. Two tracks can have the same packets only with the same format and size, and then their
    /// verdicts are equal too: `Verdict::Duplicate`, which the content rule gives the second one, is left aside. The
    /// verdicts are measured against the table's main track, or they are all `Keep` and were measured against another
    /// one; a veto makes all of them unclear. The menu never names a simpler copy, nor the only sound track.
    fn findings(&self, numbers: &mut Numbers) -> AudioFacts<'static> {
        let main = self.facts.main.map(|(main, _)| main);
        // For each track the first one with its packets.
        let mut packets: Vec<usize> = Vec::new();
        for at in 0..self.tracks.len() {
            let same_size = |other: usize| match (self.bytes[at], self.bytes[other]) {
                (Some(one), Some(other)) => one == other,
                _ => true,
            };
            let could_be = |first: usize| {
                let mut group = (0..at).filter(|other| packets[*other] == first);
                self.tracks[first].1 == self.tracks[at].1 && group.all(same_size)
            };
            let twin = (0..at).find(|first| packets[*first] == *first && could_be(*first));
            let twin = twin.filter(|_| self.tracks[at].2 != COPY && numbers.one_of(&[true, false]));
            packets.push(twin.unwrap_or(at));
        }
        let of = |stream: u32| packets[stream as usize - 1];
        let real: Vec<u32> =
            (1..=self.tracks.len() as u32).filter(|stream| self.tracks[*stream as usize - 1].2 != COPY).collect();
        let others: Vec<u32> = real.iter().copied().filter(|stream| Some(*stream) != main).collect();
        let mut found = AudioFacts {
            md5: (1..=self.tracks.len() as u32).map(|stream| (stream, format!("{:032}", of(stream)))).collect(),
            ..AudioFacts::default()
        };
        let kinds = [
            Verdict::Keep,
            Verdict::Keep,
            Verdict::Commentary,
            Verdict::ReferenceUnclear,
            Verdict::NoteCommentary,
            Verdict::AdPattern,
        ];
        let heard: Vec<Verdict> = packets.iter().map(|_| numbers.one_of(&kinds)).collect();
        let verdict = |stream: u32| if main.map(of) == Some(of(stream)) { Verdict::Keep } else { heard[of(stream)] };
        let measured = numbers.one_of(&["nothing", "all", "all", "all", "all", "a veto", "another main track"]);
        if let Some(main) = main.filter(|_| measured != "nothing" && !others.is_empty()) {
            found.verdict_reference = Some(main);
            found.verdicts = others.iter().map(|stream| (*stream, verdict(*stream))).collect();
            if measured == "a veto" {
                found.veto_holds = true;
                found.verdicts.values_mut().for_each(|verdict| *verdict = Verdict::ReferenceUnclear);
            }
            if measured == "another main track" {
                let other = numbers.one_of(&others);
                found.verdicts.remove(&other);
                found.verdicts.values_mut().for_each(|verdict| *verdict = Verdict::Keep);
                found.verdict_reference = Some(other).filter(|_| !found.verdicts.is_empty());
            }
        }
        for _ in 0..numbers.one_of(&[0, 0, 1, 1, 2]) {
            if real.len() > 1 {
                let role = numbers.one_of(&[AudioRole::Commentary, AudioRole::AudioDescription]);
                let named = MenuConfirmation { role, choices: Vec::new(), labels: Vec::new() };
                found.menu.insert(numbers.one_of(&real), named);
                found.menu_play = real.iter().copied().find(|stream| self.tracks[*stream as usize - 1].2 == "0");
            }
        }
        found
    }

    /// `found` without what the passes that are not due would have found; `also` runs all the same.
    fn due_only(&self, also: Option<Pass>) -> AudioFacts<'static> {
        let table = passes(&self.answers, &self.facts);
        let runs = |pass: Pass| also == Some(pass) || table.iter().any(|(one, due)| *one == pass && due.due);
        let mut found = self.found.clone();
        if also != Some(Pass::Levels) {
            let (_, asked) = level_streams(&self.answers, &self.facts).unwrap_or_default();
            found.verdicts.retain(|stream, _| asked.contains(stream));
            if found.verdicts.is_empty() {
                (found.verdict_reference, found.veto_holds) = (None, false);
            }
        }
        if !runs(Pass::Checksums) {
            found.md5.clear();
        }
        if !runs(Pass::MenuMap) {
            found.menu.clear();
            found.menu_play = None;
        }
        found
    }

    fn decided(&self, found: AudioFacts<'_>) -> AudioDecision {
        let found = AudioFacts { reviewed: Some(&self.words), ..found };
        decide_audio(&self.title, &self.film, &found, &self.answers)
    }

    /// What is not the same in the decision with `left` as in the one with everything, and whether the order and the
    /// names were compared. What is kept and asked must be equal, and the tracks' order, names and kinds too, but for
    /// the price of KO-5: the menu names a track while no map is due (KP4-R13), or the levels say something against a
    /// track that they were not due for.
    fn compare(&self, left: AudioFacts<'_>) -> (Option<&'static str>, bool) {
        let doubts = |verdict: &Verdict| !matches!(verdict, Verdict::Keep | Verdict::ReferenceUnclear);
        let mut verdicts = self.found.verdicts.iter();
        let unread = verdicts.any(|(stream, verdict)| doubts(verdict) && !left.verdicts.contains_key(stream));
        let whole = !unread && left.menu.len() == self.found.menu.len();
        let (all, few) = (self.decided(self.found.clone()), self.decided(left));
        let streams = |decision: &AudioDecision| -> BTreeSet<u32> {
            decision.kept.iter().map(|track| track.stream).collect()
        };
        let differs = if streams(&all) != streams(&few) {
            Some("what is kept")
        } else if (&all.reviews, &all.in_doubt) != (&few.reviews, &few.in_doubt) {
            Some("what is asked")
        } else if whole && all.kept != few.kept {
            Some("the order or the names")
        } else {
            None
        };
        (differs, whole)
    }
}

#[test]
fn a_made_up_title_is_decided_the_same_without_what_is_not_due() {
    let mut whole = 0;
    // What differs, with the passes of which each would make it equal again: how many titles, and the first one's seed.
    let mut differ: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for seed in 0..CASES {
        let case = Case::of(seed);
        let (differs, with_the_order) = case.compare(case.due_only(None));
        whole += u64::from(with_the_order);
        if let Some(what) = differs {
            let helps = |pass: &Pass| case.compare(case.due_only(Some(*pass))).0.is_none();
            let missed: Vec<Pass> = Pass::ALL.into_iter().filter(helps).collect();
            differ.entry(format!("{what}, for want of {missed:?}")).or_insert((0, seed)).0 += 1;
        }
    }
    println!("{CASES} titles, {whole} of them compared with order and names; not the same: {differ:?}");
    if let Some((_, seed)) = differ.values().next() {
        let case = Case::of(*seed);
        let (all, due) = (case.decided(case.found.clone()), case.decided(case.due_only(None)));
        panic!("{differ:?}\nseed {seed}: {case:#?}\nwith everything: {all:#?}\nwith what is due: {due:#?}");
    }
}
