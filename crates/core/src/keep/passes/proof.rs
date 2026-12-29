//! A small forerunner of the proof that a skip is safe (the what-to-keep design, part 10.4): made-up sound titles from
//! a fixed seed, each decided with everything that can be found and again with only what `passes` calls due.

use std::collections::{BTreeMap, BTreeSet};

use super::tests::{everything, left_out_if, list, title_of, Track, KEEP};
use super::*;
use crate::audio::rule::Verdict;
use crate::keep::FirstTrack;
use crate::lang::wanted_languages;
use crate::menu::AudioRole;
use crate::tracks::audio::{AudioTrack, MenuConfirmation};
use crate::tracks::SoundKind;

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
/// The flag of a simpler copy.
const COPY: &str = "2048";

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
    /// What the levels say of the tracks with these packets, measured against the main one alone.
    heard: Vec<Verdict>,
    /// Whether D21's veto holds.
    veto: bool,
    /// The track the levels were measured against, when it is not the table's main one; then all is `Keep`.
    another: Option<u32>,
    /// What the menu names: never a simpler copy, nor the only sound track.
    menu: BTreeMap<u32, MenuConfirmation>,
    menu_play: Option<u32>,
}

impl Case {
    fn of(seed: u64) -> Case {
        let mut numbers = Numbers(seed);
        let films = [(Some("en"), "eng"), (Some("es"), "spa"), (Some("es"), "spa"), (None, "spa")];
        let (film, own) = numbers.one_of(&films);
        let film = wanted_languages(film);
        let mut tracks: Vec<Track> = Vec::new();
        for at in 0..numbers.one_of(&[2, 3, 3, 4, 4]) {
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
        let title = title_of(&tracks);
        let file = tracks.iter().zip(&bytes).zip(1..).map(|(((_, format, _), bytes), stream)| {
            (stream, (format.to_string(), Counts { frames: Some(9), bytes: *bytes }))
        });
        let known = AudioFacts { reviewed: Some(&words), ..AudioFacts::default() };
        let facts = TitleFacts::read(&title, &film, &known, &BTreeSet::new(), &file.collect(), &answers);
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
        let real: Vec<u32> = streams.into_iter().filter(|stream| tracks[*stream as usize - 1].2 != COPY).collect();
        let others: Vec<u32> =
            real.iter().copied().filter(|stream| facts.main.is_some_and(|(main, _)| main != *stream)).collect();
        let neither = (false, false);
        let (veto, elsewhere) = numbers.one_of(&[neither, neither, neither, (true, false), (false, true)]);
        let another = (elsewhere && !others.is_empty()).then(|| numbers.one_of(&others));
        let mut menu = BTreeMap::new();
        for _ in 0..numbers.one_of(&[0, 0, 1, 1, 2]) {
            if real.len() > 1 {
                let role = numbers.one_of(&[AudioRole::Commentary, AudioRole::AudioDescription]);
                menu.insert(numbers.one_of(&real), MenuConfirmation { role, choices: Vec::new(), labels: Vec::new() });
            }
        }
        let menu_play = real.into_iter().find(|stream| tracks[*stream as usize - 1].2 == "0");
        Case { film, tracks, title, words, answers, facts, packets, heard, veto, another, menu, menu_play }
    }

    /// The tracks that the content rule is given when everything is measured: every one beside the main track that
    /// nothing marks, that is in a language, and that is in a chosen one or that the user kept.
    fn candidates(&self) -> Vec<u32> {
        let could_be_one = |sound: &&Sound| {
            matches!(sound.standing, Standing::Open | Standing::Kept)
                && sound.language.is_some()
                && self.facts.main.is_some_and(|(main, _)| main != sound.stream)
        };
        self.facts.sound.iter().filter(could_be_one).map(|sound| sound.stream).collect()
    }

    fn heard(&self, stream: u32) -> Verdict {
        let packets = |stream: u32| self.packets[stream as usize - 1];
        let is_the_main = self.facts.main.is_some_and(|(main, _)| packets(main) == packets(stream));
        if is_the_main { Verdict::Keep } else { self.heard[packets(stream)] }
    }

    /// The verdicts on the tracks `asked`, as the content rule gives them (`audio::rule::results`). They depend on each
    /// other in two ways. Where the packets are compared (`hashed`), a second copy has the verdict of the first one,
    /// and `Keep` when that is the main track. And a track that is suspected against a main track in another language
    /// is measured again, against the first one of its own language: it is only noted when that one is suspected too,
    /// as its own twin is where the packets are not compared.
    fn verdicts(&self, asked: &[u32], hashed: bool) -> BTreeMap<u32, Verdict> {
        let Some((main, _)) = self.facts.main else {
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
        let main = self.facts.main.map(|(main, _)| main);
        let sums = (1..).zip(&self.packets).map(|(stream, first)| (stream, format!("{first:032}")));
        AudioFacts {
            md5: if hashed { sums.collect() } else { BTreeMap::new() },
            veto_holds: self.veto && !verdicts.is_empty(),
            verdict_reference: self.another.or(main).filter(|_| !verdicts.is_empty()),
            verdicts,
            menu: if menu { self.menu.clone() } else { BTreeMap::new() },
            menu_play: self.menu_play.filter(|_| menu),
            reviewed: Some(&self.words),
            ..AudioFacts::default()
        }
    }

    /// What is found when every pass runs. A verdict on a track that is no candidate is there too, and must not be
    /// read. But none is on a marked track that the user kept: it is never measured, and `reference_in_doubt` would
    /// read it.
    fn all(&self) -> AudioFacts<'_> {
        let candidates = self.candidates();
        let mut found = self.found(&candidates, true, true);
        let Some((main, _)) = self.facts.main else {
            return found;
        };
        for sound in self.facts.sound.iter().filter(|sound| sound.standing != Standing::Simpler) {
            let never = sound.standing == Standing::Settled && self.words.get(&sound.stream) == Some(&KEEP);
            if never || [Some(main), self.another].contains(&Some(sound.stream)) || candidates.contains(&sound.stream) {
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

    /// What is found when only the passes that are due run; `also` runs all the same.
    fn due_only(&self, also: Option<Pass>) -> AudioFacts<'_> {
        let table = passes(&self.answers, &self.facts);
        let runs = |pass: Pass| also == Some(pass) || table.iter().any(|(one, due)| *one == pass && due.due);
        let asked = match level_streams(&self.answers, &self.facts) {
            _ if also == Some(Pass::Levels) => self.candidates(),
            Some((_, asked)) => asked,
            None => Vec::new(),
        };
        self.found(&asked, runs(Pass::Checksums), runs(Pass::MenuMap))
    }

    fn decided(&self, found: &AudioFacts<'_>) -> AudioDecision {
        decide_audio(&self.title, &self.film, found, &self.answers)
    }

    /// What is not the same in the decision with `left` as in the one with everything, and whether the order was
    /// compared. What is kept and asked must be equal, and so must be the tracks' names, kinds and order, but for the
    /// price of KO-5: when the menu names a track while no map is due (KP4-R13), none of these three; when the levels
    /// would say something against a candidate while they are not due, not the order and who plays first.
    fn compare(&self, left: &AudioFacts<'_>) -> (Option<&'static str>, bool) {
        let everything = self.all();
        let doubts = |stream: &u32| {
            let verdict = everything.verdicts.get(stream);
            verdict.is_some_and(|verdict| !matches!(verdict, Verdict::Keep | Verdict::ReferenceUnclear))
        };
        let no_map = left.menu.len() != everything.menu.len();
        let no_levels = left.verdicts.is_empty() && self.candidates().iter().any(doubts);
        let (all, few) = (self.decided(&everything), self.decided(left));
        let named = |decision: &AudioDecision| -> BTreeMap<u32, (String, Option<SoundKind>)> {
            let of = |track: &AudioTrack| (track.stream, (track.name.clone(), track.kind));
            decision.kept.iter().map(of).collect()
        };
        let (all_named, few_named) = (named(&all), named(&few));
        let differs = if !all_named.keys().eq(few_named.keys()) {
            Some("what is kept")
        } else if (&all.reviews, &all.in_doubt) != (&few.reviews, &few.in_doubt) {
            Some("what is asked")
        } else if !no_map && all_named != few_named {
            Some("a name or a kind")
        } else if !no_map && !no_levels && all.kept != few.kept {
            Some("the order")
        } else {
            None
        };
        (differs, !no_map && !no_levels)
    }
}

#[test]
fn a_made_up_title_is_decided_the_same_without_what_is_not_due() {
    let mut ordered = 0;
    // What differs, with the passes of which each would make it equal again: how many titles, and the first one's seed.
    let mut differ: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for seed in 0..CASES {
        let case = Case::of(seed);
        let (differs, with_the_order) = case.compare(&case.due_only(None));
        ordered += u64::from(with_the_order);
        if let Some(what) = differs {
            let helps = |pass: &Pass| case.compare(&case.due_only(Some(*pass))).0.is_none();
            let missed: Vec<Pass> = Pass::ALL.into_iter().filter(helps).collect();
            differ.entry(format!("{what}, for want of {missed:?}")).or_insert((0, seed)).0 += 1;
        }
    }
    println!("{CASES} titles, {ordered} of them compared with the order; not the same: {differ:?}");
    if let Some((_, seed)) = differ.values().next() {
        let case = Case::of(*seed);
        let (all, due) = (case.decided(&case.all()), case.decided(&case.due_only(None)));
        panic!("{differ:?}\nseed {seed}: {case:#?}\nwith everything: {all:#?}\nwith what is due: {due:#?}");
    }
}
