//! What only repeats among a disc's extras (the design of 2026-12-30): one sound that a title lists several times, and
//! whole extras with the same picture and sound as another one. The counts in the files' headers say which extras have
//! to be read (`to_read`); the checksums of their tracks then say which tracks (`copies`) and which extras (`choose`)
//! are left out.

use std::collections::{BTreeMap, BTreeSet};

use super::{Answers, KeepOrLeave, Languages};
use crate::disc::{Flags, StreamKind, Title};
use crate::lang::{is_no_language, language_name, norm_lang, Wanted};
use crate::plan::extras::ExtraKind;
use crate::recording::files::MkvmergeIdent;
use crate::tracks::Counts;
use crate::verify::VerifyReport;

/// How far the lengths of two files may be apart, in seconds, when they are the same extra.
pub const SAME_LENGTH_S: f64 = 0.1;

/// One track of a rip: `stream` is its number in the scan, `id` the one in the file.
#[derive(Clone, Debug, PartialEq)]
pub struct RipTrack {
    pub stream: u32,
    pub id: i64,
    pub kind: StreamKind,
    /// The format, as the file's header names it.
    pub codec: String,
    pub language: Option<String>,
    /// Subtitles that the disc marks as for forced parts only.
    pub forced: bool,
    pub counts: Counts,
}

/// The rip of one extra, as the job folder describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Rip {
    /// The title's key.
    pub key: String,
    pub seconds: f64,
    /// TheDiscDB's name for it, with the kind that goes with it.
    pub name: Option<(ExtraKind, String)>,
    pub tracks: Vec<RipTrack>,
}

impl Rip {
    /// The rip of `title`, whose tracks `staged` pairs with those of `file`. A stream that the file lacks is no track.
    pub fn new(
        key: &str,
        name: Option<(ExtraKind, String)>,
        title: &Title,
        staged: &VerifyReport,
        file: &MkvmergeIdent,
    ) -> Rip {
        let track = |&(number, id): &(u32, Option<i64>)| {
            let id = id?;
            let stream = title.streams.iter().find(|stream| stream.number == number)?;
            let track = file.tracks.iter().find(|track| track.id == id)?;
            Some(RipTrack {
                stream: number,
                id,
                kind: stream.kind,
                codec: track.codec.clone(),
                language: stream.language.clone(),
                forced: stream.kind == StreamKind::Subtitles && stream.flags.has(Flags::FORCED),
                counts: track.counts(),
            })
        };
        let tracks = staged.pairs.iter().filter_map(track).collect();
        Rip { key: key.to_string(), seconds: staged.file_seconds, name, tracks }
    }

    fn of(&self, kind: StreamKind) -> impl Iterator<Item = &RipTrack> {
        self.tracks.iter().filter(move |track| track.kind == kind)
    }
}

/// The MD5 of each track of a rip, by the track's ID.
pub type Sums = BTreeMap<i64, String>;

/// The keys of the rips whose headers leave open that something in them repeats: a sound or subtitles within one, where
/// the user's answers leave out copies, or the picture and the sound of another one.
pub fn to_read(rips: &[Rip], answers: &Answers) -> BTreeSet<String> {
    let twice = |rip: &Rip, kind: StreamKind| {
        let tracks: Vec<&RipTrack> = rip.of(kind).collect();
        let later = |(at, one)| tracks[at + 1..].iter().map(move |two| (one, two));
        let mut pairs = tracks.iter().enumerate().flat_map(later);
        pairs.any(|(one, two)| alike(one, two) && (kind == StreamKind::Audio || same_subtitles(one, two)))
    };
    let mut keys = BTreeSet::new();
    for (at, rip) in rips.iter().enumerate() {
        let sounds = answers.same_track_twice == KeepOrLeave::LeaveOut && twice(rip, StreamKind::Audio);
        if sounds || answers.further_subtitles == KeepOrLeave::LeaveOut && twice(rip, StreamKind::Subtitles) {
            keys.insert(rip.key.clone());
        }
        for other in rips[at + 1..].iter().filter(|other| may_repeat(rip, other)) {
            keys.extend([rip.key.clone(), other.key.clone()]);
        }
    }
    keys
}

/// Whether two tracks may hold the same packets, by their headers. A count that a header lacks rules nothing out.
fn alike(one: &RipTrack, two: &RipTrack) -> bool {
    let same = |one: Option<u64>, two: Option<u64>| one.is_none() || two.is_none() || one == two;
    one.kind == two.kind
        && one.codec == two.codec
        && same(one.counts.frames, two.counts.frames)
        && same(one.counts.bytes, two.counts.bytes)
}

/// Whether two subtitle tracks stand for the same thing when their packets are the same.
fn same_subtitles(one: &RipTrack, two: &RipTrack) -> bool {
    norm_lang(one.language.as_deref()) == norm_lang(two.language.as_deref()) && one.forced == two.forced
}

/// Whether two rips may have the same picture and sound, by their headers.
fn may_repeat(one: &Rip, two: &Rip) -> bool {
    let pictures: (Vec<_>, Vec<_>) = (one.of(StreamKind::Video).collect(), two.of(StreamKind::Video).collect());
    let heard_in = |one: &Rip, two: &Rip| {
        one.of(StreamKind::Audio).all(|sound| two.of(StreamKind::Audio).any(|other| alike(sound, other)))
    };
    same_length(one, two)
        && !two_names(one.name.as_ref(), two.name.as_ref())
        && !pictures.0.is_empty()
        && pictures.0.len() == pictures.1.len()
        && pictures.0.iter().zip(&pictures.1).all(|(one, two)| alike(one, two))
        && heard_in(one, two)
        && heard_in(two, one)
}

fn same_length(one: &Rip, two: &Rip) -> bool {
    (one.seconds - two.seconds).abs() <= SAME_LENGTH_S
}

/// Two extras that TheDiscDB gives different names are two extras.
fn two_names(one: Option<&(ExtraKind, String)>, two: Option<&(ExtraKind, String)>) -> bool {
    matches!((one, two), (Some((_, one)), Some((_, two))) if one != two)
}

/// The streams of an extra that are left out as copies, each with the stream that stays for it.
pub type Copies = BTreeMap<u32, u32>;

/// The copies in `rip`. Of sounds with the same packets the first in a language that the user keeps stays, else the
/// first; of subtitles with the same packets, language and mark the first.
pub fn copies(rip: &Rip, sums: &Sums, answers: &Answers, work: &Wanted) -> Copies {
    let mut left_out = Copies::new();
    if answers.same_track_twice == KeepOrLeave::LeaveOut {
        let kept = Languages::of_sound(answers, work);
        let mut equal: BTreeMap<Packets<'_>, Vec<&RipTrack>> = BTreeMap::new();
        for sound in rip.of(StreamKind::Audio) {
            if let Some(packets) = packets(sound, sums) {
                equal.entry(packets).or_default().push(sound);
            }
        }
        for sounds in equal.values() {
            let wanted = |sound: &&&RipTrack| sound.language.as_deref().is_some_and(|code| kept.contains(code));
            let stays = sounds.iter().find(wanted).unwrap_or(&sounds[0]).stream;
            left_out.extend(sounds.iter().filter(|sound| sound.stream != stays).map(|sound| (sound.stream, stays)));
        }
    }
    if answers.further_subtitles == KeepOrLeave::LeaveOut {
        let mut seen = BTreeMap::new();
        for track in rip.of(StreamKind::Subtitles) {
            let Some(words) = words(track, sums) else { continue };
            let stays = *seen.entry(words).or_insert(track.stream);
            if stays != track.stream {
                left_out.insert(track.stream, stays);
            }
        }
    }
    left_out
}

/// What tells the packets of one track from those of another: the checksum, and the header's counts of frames and
/// bytes. The checksums alone could be equal by a read that broke off where the tracks begin alike.
type Packets<'a> = (&'a String, Option<u64>, Option<u64>);

/// None without a checksum.
fn packets<'a>(track: &RipTrack, sums: &'a Sums) -> Option<Packets<'a>> {
    Some((sums.get(&track.id)?, track.counts.frames, track.counts.bytes))
}

/// What tells one subtitle track from another: its packets, its language and its mark for forced parts.
type Words<'a> = (Packets<'a>, String, bool);

/// None without a checksum.
fn words<'a>(track: &RipTrack, sums: &'a Sums) -> Option<Words<'a>> {
    Some((packets(track, sums)?, norm_lang(track.language.as_deref()), track.forced))
}

/// Whether the user wants subtitles in the language of `track`. A track without a language counts as one that they
/// want, since nobody knows.
fn is_chosen(track: &RipTrack, kept: &Languages) -> bool {
    let code = track.language.as_deref();
    is_no_language(code) || code.is_some_and(|code| kept.contains(code))
}

/// The language of each subtitle track of `rip` that the user wants, but for `copies`: one twice when two tracks have
/// it.
pub fn chosen_subtitles(rip: &Rip, copies: &Copies, answers: &Answers, work: &Wanted) -> Vec<String> {
    let kept = Languages::of_subtitles(answers, work);
    let stay = rip.of(StreamKind::Subtitles).filter(|track| !copies.contains_key(&track.stream));
    stay.filter(|track| is_chosen(track, &kept)).map(|track| norm_lang(track.language.as_deref())).collect()
}

/// An extra that has the picture and the sound of the extra `of`, which has no subtitles in the languages `lacks` that
/// this one has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repeat {
    pub of: String,
    pub lacks: Vec<String>,
}

/// Which of the extras that were read are left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// By the key of the extra that goes.
    pub repeats: BTreeMap<String, Repeat>,
    /// The name, with its kind, that an extra without one takes from one that goes, by its key.
    pub names: BTreeMap<String, (ExtraKind, String)>,
}

/// An extra that stays, by its place in the list of those read, with its name and the ones that repeat it.
struct Stays<'a> {
    at: usize,
    name: Option<&'a (ExtraKind, String)>,
    repeats: Vec<usize>,
}

/// Which extras repeat another one. `read`: the rips with their checksums, in the plan's order; `there`: the keys of
/// those that this filing has put into the library, which never go. Of two with the same picture and sound the one goes
/// whose subtitles in the user's languages (`is_chosen`) the other has too, and of two such the later one. Where each
/// has some that the other lacks, both stay.
pub fn choose(read: &[(&Rip, &Sums)], there: &BTreeSet<String>, answers: &Answers, work: &Wanted) -> Choice {
    let kept = Languages::of_subtitles(answers, work);
    let covers = |stays: usize, goes: usize| {
        let has = subtitles(read[stays]);
        read[goes].0.of(StreamKind::Subtitles).all(|track| {
            !is_chosen(track, &kept) || words(track, read[goes].1).is_some_and(|words| has.contains(&words))
        })
    };
    let is_there = |at: usize| there.contains(&read[at].0.key);

    let mut staying: Vec<Stays<'_>> = Vec::new();
    for new in 0..read.len() {
        let mut name = read[new].0.name.as_ref();
        let same = |stays: &Stays<'_>, name| !two_names(stays.name, name) && same_content(read[stays.at], read[new]);
        if !is_there(new) {
            if let Some(first) = staying.iter_mut().find(|stays| same(stays, name) && covers(stays.at, new)) {
                first.name = first.name.or(name);
                first.repeats.push(new);
                continue;
            }
        }
        let mut repeats = Vec::new();
        let mut place = None;
        for (at, stays) in staying.iter().enumerate() {
            if !is_there(stays.at) && same(stays, name) && covers(new, stays.at) {
                name = name.or(stays.name);
                repeats.push(stays.at);
                repeats.extend(&stays.repeats);
                place = place.or(Some(at));
            }
        }
        staying.retain(|stays| !repeats.contains(&stays.at));
        staying.insert(place.unwrap_or(staying.len()), Stays { at: new, name, repeats });
    }

    let mut choice = Choice::default();
    for stays in staying {
        let rip = read[stays.at].0;
        if let (None, Some(name)) = (&rip.name, stays.name) {
            choice.names.insert(rip.key.clone(), name.clone());
        }
        let has = subtitles(read[stays.at]);
        for goes in stays.repeats {
            let mut lacks: Vec<String> = Vec::new();
            for track in read[goes].0.of(StreamKind::Subtitles) {
                let language = language_of(track);
                if !words(track, read[goes].1).is_some_and(|words| has.contains(&words)) && !lacks.contains(&language) {
                    lacks.push(language);
                }
            }
            choice.repeats.insert(read[goes].0.key.clone(), Repeat { of: rip.key.clone(), lacks });
        }
    }
    choice
}

/// Every subtitle track of one rip, as `words` tells them apart.
fn subtitles<'a>((rip, sums): (&Rip, &'a Sums)) -> BTreeSet<Words<'a>> {
    rip.of(StreamKind::Subtitles).filter_map(|track| words(track, sums)).collect()
}

/// The English name of a subtitle track's language, else its code.
fn language_of(track: &RipTrack) -> String {
    let code = track.language.as_deref().unwrap_or("und");
    language_name(code).map_or_else(|| code.to_string(), str::to_string)
}

/// Whether two rips show and sound the same: equal pictures in the same order, and the same sounds, however often each
/// holds one. A track without a checksum is equal to none.
fn same_content(one: (&Rip, &Sums), two: (&Rip, &Sums)) -> bool {
    let (pictures, heard) = (all_packets(one, StreamKind::Video), all_packets(one, StreamKind::Audio));
    let once = |sounds: Option<Vec<_>>| sounds.map(BTreeSet::from_iter);
    same_length(one.0, two.0)
        && pictures.as_ref().is_some_and(|pictures| !pictures.is_empty())
        && pictures == all_packets(two, StreamKind::Video)
        && heard.is_some()
        && once(heard) == once(all_packets(two, StreamKind::Audio))
}

/// The packets of each track of `kind` in one rip. None when one has no checksum.
fn all_packets<'a>((rip, sums): (&Rip, &'a Sums), kind: StreamKind) -> Option<Vec<Packets<'a>>> {
    rip.of(kind).map(|track| packets(track, sums)).collect()
}

/// Why a repeat is left out. `name` is the file name, without its ending, of the extra that stays.
pub fn same_words(name: &str, lacks: &[String]) -> String {
    let Some((last, others)) = lacks.split_last() else {
        return format!("same picture, sound and subtitles as {name}");
    };
    let languages = if others.is_empty() { last.clone() } else { format!("{} and {last}", others.join(", ")) };
    format!("same picture and sound as {name}; only its {languages} subtitles are missing there")
}

/// The line for the job's log about the tracks of `rip` that are left out as copies; None when there are none.
pub fn copies_words(rip: &Rip, copies: &Copies) -> Option<String> {
    let count = |kind| rip.of(kind).filter(|track| copies.contains_key(&track.stream)).count();
    let some = [(count(StreamKind::Audio), "sound"), (count(StreamKind::Subtitles), "subtitle")];
    let some: Vec<String> = some
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{count} {what} track{}", if count == 1 { "" } else { "s" }))
        .collect();
    let end = match copies.len() {
        0 => return None,
        1 => "that is a copy of another",
        _ => "that are copies of others",
    };
    Some(format!("left out {} {end}", some.join(" and ")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::keep::{Language, SoundLanguages, SubtitleLanguages};
    use crate::lang::wanted_languages;
    use crate::plan::fixtures::{disc_of, BLURAY, ENG_AC3, ENG_PGS, VIDEO};
    use crate::settings::Settings;
    use crate::testsupport::scan_text;
    use StreamKind::{Audio, Subtitles, Video};

    fn answers(subtitles: &[&str]) -> Answers {
        let codes = |codes: &[&str]| codes.iter().map(|code| Language::Code(code.to_string())).collect();
        Answers {
            sound_languages: SoundLanguages::List(codes(&["eng"])),
            subtitle_languages: SubtitleLanguages::List(codes(subtitles)),
            same_track_twice: KeepOrLeave::LeaveOut,
            further_subtitles: KeepOrLeave::LeaveOut,
            ..Answers::before_choices(&Settings::default())
        }
    }

    fn work() -> Wanted {
        wanted_languages(Some("en"))
    }

    /// A rip with these tracks (kind, language, what is in it), numbered from 0 as streams and from 100 as tracks. All
    /// have the same counts, so only the checksums, which are the third part, tell them apart.
    fn rip(key: &str, name: Option<&str>, tracks: &[(StreamKind, Option<&str>, &str)]) -> (Rip, Sums) {
        let track = |(stream, &(kind, language, _)): (u32, &(StreamKind, Option<&str>, &str))| RipTrack {
            stream,
            id: i64::from(stream) + 100,
            kind,
            codec: format!("{kind:?}"),
            language: language.map(str::to_string),
            forced: false,
            counts: Counts { frames: Some(100), bytes: Some(1000) },
        };
        let name = name.map(|name| (ExtraKind::Featurette, name.to_string()));
        let sums = (100..).zip(tracks).map(|(id, (_, _, sum))| (id, sum.to_string())).collect();
        (Rip { key: key.to_string(), seconds: 300.0, name, tracks: (0..).zip(tracks).map(track).collect() }, sums)
    }

    /// The picture and the sound that most of these extras share.
    const SHOWN: [(StreamKind, Option<&str>, &str); 2] = [(Video, None, "p"), (Audio, Some("eng"), "x")];

    /// An extra with `SHOWN` and these subtitles.
    fn with(key: &str, name: Option<&str>, subtitles: &[(Option<&str>, &str)]) -> (Rip, Sums) {
        let subtitles = subtitles.iter().map(|&(language, sum)| (Subtitles, language, sum));
        rip(key, name, &SHOWN.into_iter().chain(subtitles).collect::<Vec<_>>())
    }

    /// What `choose` says: each repeat as (the one that goes, the one that stays, what that one lacks), and the names.
    type Said = (Vec<(String, String, String)>, Vec<(String, String)>);

    fn chosen(rips: &[(Rip, Sums)], there: &[&str], answers: &Answers) -> Said {
        let read: Vec<(&Rip, &Sums)> = rips.iter().map(|(rip, sums)| (rip, sums)).collect();
        let there = there.iter().map(|key| key.to_string()).collect();
        let choice = choose(&read, &there, answers, &work());
        (
            choice.repeats.into_iter().map(|(key, repeat)| (key, repeat.of, repeat.lacks.join(", "))).collect(),
            choice.names.into_iter().map(|(key, (_, name))| (key, name)).collect(),
        )
    }

    fn said(repeats: &[(&str, &str, &str)], names: &[(&str, &str)]) -> Said {
        let text = str::to_string;
        (
            repeats.iter().map(|(goes, stays, lacks)| (text(goes), text(stays), text(lacks))).collect(),
            names.iter().map(|(key, name)| (text(key), text(name))).collect(),
        )
    }

    /// The disc lists one sound for each language of its menu. The one in a language of the user's stays.
    #[test]
    fn one_of_several_equal_sounds_stays() {
        let (mut extra, sums) = rip("a", None, &[
            (Video, None, "p"),
            (Audio, Some("fra"), "x"),
            (Audio, Some("eng"), "x"),
            (Audio, Some("eng"), "x"),
            (Audio, Some("eng"), "y"),
            (Subtitles, Some("eng"), "s"),
            (Subtitles, Some("eng"), "s"),
            (Subtitles, Some("fra"), "s"),
        ]);
        let leave = answers(&["eng"]);
        assert_eq!(copies(&extra, &sums, &leave, &work()), Copies::from([(1, 2), (3, 2), (6, 5)]));
        let both_sounds = Answers { same_track_twice: KeepOrLeave::Keep, ..leave.clone() };
        assert_eq!(copies(&extra, &sums, &both_sounds, &work()), Copies::from([(6, 5)]));
        let both_subtitles = Answers { further_subtitles: KeepOrLeave::Keep, ..leave.clone() };
        assert_eq!(copies(&extra, &sums, &both_subtitles, &work()), Copies::from([(1, 2), (3, 2)]));
        extra.tracks[6].forced = true;
        let left_out = copies(&extra, &sums, &leave, &work());
        assert_eq!(left_out, Copies::from([(1, 2), (3, 2)]), "one is for forced parts only");
        // The one for forced parts, and not the French one.
        assert_eq!(chosen_subtitles(&extra, &left_out, &leave, &work()), ["eng", "eng"]);
        assert_eq!(chosen_subtitles(&extra, &Copies::from([(6, 5)]), &leave, &work()), ["eng"]);

        let (dubs, sums) = rip("a", None, &[(Video, None, "p"), (Audio, Some("fra"), "x"), (Audio, Some("deu"), "x")]);
        let left_out = copies(&dubs, &sums, &leave, &work());
        assert_eq!(left_out, Copies::from([(2, 1)]), "none is in a language of the user's");
    }

    /// Checksums of a read that broke off can be equal where the tracks are not. The counts of the headers then differ.
    #[test]
    fn equal_checksums_with_other_counts_are_no_copies() {
        let subtitles = [(Subtitles, Some("eng"), "s"), (Subtitles, Some("eng"), "s")];
        let sounds = [(Video, None, "p"), (Audio, Some("eng"), "x"), (Audio, Some("eng"), "x")];
        let (mut extra, sums) = rip("a", None, &sounds.into_iter().chain(subtitles).collect::<Vec<_>>());
        extra.tracks[2].counts.bytes = Some(1001);
        extra.tracks[4].counts.frames = Some(101);
        assert!(copies(&extra, &sums, &answers(&["eng"]), &work()).is_empty());

        for changed in [0, 1, 3] {
            let [one, mut two] = making();
            two.0.tracks[changed].counts.bytes = Some(1001);
            assert_eq!(chosen(&[one, two], &[], &answers(&["eng"])), said(&[], &[]), "track {changed}");
        }
    }

    #[test]
    fn only_what_may_repeat_is_read() {
        let leave = answers(&["eng"]);
        let read = |rips: &[&Rip], answers: &Answers| {
            let rips: Vec<Rip> = rips.iter().map(|&rip| rip.clone()).collect();
            to_read(&rips, answers).into_iter().collect::<Vec<_>>().join(" ")
        };
        // Sounds within one extra.
        let sounds = [(Video, None, ""), (Audio, Some("fra"), ""), (Audio, Some("eng"), "")];
        let (mut two, _) = rip("two", None, &sounds);
        let (mut one, _) = rip("one", None, &sounds[..2]);
        one.seconds = 100.0;
        assert_eq!(read(&[&one, &two], &leave), "two");
        two.tracks[2].counts.bytes = Some(1001);
        assert_eq!(read(&[&two], &leave), "", "other bytes, another sound");
        two.tracks[2].counts.bytes = None;
        assert_eq!(read(&[&two], &leave), "two", "a missing count rules nothing out");
        two.tracks[2].codec = "DTS".to_string();
        assert_eq!(read(&[&two], &leave), "", "another format");

        // Subtitles within one extra.
        let (dubs, _) = with("a", None, &[(Some("eng"), ""), (Some("fra"), "")]);
        assert_eq!(read(&[&dubs], &leave), "", "two languages");
        let (twice, _) = with("a", None, &[(Some("eng"), ""), (Some("eng"), "")]);
        assert_eq!(read(&[&twice], &leave), "a");
        let (same_track_twice, further_subtitles) = (KeepOrLeave::Keep, KeepOrLeave::Keep);
        let keep = Answers { same_track_twice, further_subtitles, ..leave.clone() };
        assert_eq!(read(&[&twice], &keep), "");
        let (two, _) = rip("two", None, &sounds);
        assert_eq!(read(&[&two], &keep), "");

        // Two extras. The answers on copies inside a file say nothing about them.
        let (a, _) = rip("a", None, &SHOWN);
        let (b, _) = with("b", Some("B"), &[(Some("jpn"), "")]);
        assert_eq!(read(&[&a, &b], &keep), "a b");
        assert_eq!(read(&[&a, &Rip { seconds: 300.2, ..b.clone() }], &keep), "", "another length");
        let other_name = Rip { name: Some((ExtraKind::Other, "A".into())), ..a.clone() };
        assert_eq!(read(&[&other_name, &b], &keep), "", "two names");
        let mut other = b.clone();
        other.tracks[1].counts.frames = Some(99);
        assert_eq!(read(&[&a, &other], &keep), "", "another sound");
        let (more, _) = rip("b", None, &[SHOWN[0], SHOWN[1], (Audio, Some("fra"), "")]);
        assert_eq!(read(&[&a, &more], &keep), "a b", "the second may hold one sound twice");
        let mut more = more;
        more.tracks[2].counts.frames = Some(99);
        assert_eq!(read(&[&a, &more], &keep), "", "a sound that the first lacks");
        let still = |key: &str| rip(key, None, &SHOWN[1..]).0;
        assert_eq!(read(&[&still("a"), &still("b")], &keep), "", "no picture");
    }

    fn making() -> [(Rip, Sums); 2] {
        [
            with("a", None, &[(Some("eng"), "s1"), (Some("fra"), "s2")]),
            with("b", Some("Making of"), &[(Some("jpn"), "s3"), (Some("eng"), "s1")]),
        ]
    }

    #[test]
    fn the_first_one_stays_when_both_have_the_chosen_subtitles() {
        let found = chosen(&making(), &[], &answers(&["eng"]));
        assert_eq!(found, said(&[("b", "a", "Japanese")], &[("a", "Making of")]));
        let read = making();
        let choice = choose(
            &[(&read[0].0, &read[0].1), (&read[1].0, &read[1].1)], &BTreeSet::new(), &answers(&["eng"]), &work(),
        );
        assert_eq!(choice.names["a"].0, ExtraKind::Featurette, "the kind goes with the name");
    }

    #[test]
    fn the_one_with_all_the_chosen_subtitles_stays() {
        let found = chosen(&making(), &[], &answers(&["eng", "jpn"]));
        assert_eq!(found, said(&[("a", "b", "French")], &[]));
        assert_eq!(chosen(&making(), &[], &answers(&["eng", "fra", "jpn"])), said(&[], &[]));
        let every = Answers { subtitle_languages: SubtitleLanguages::Every, ..answers(&[]) };
        assert_eq!(chosen(&making(), &[], &every), said(&[], &[]));
        let equal = [with("a", None, &[(Some("eng"), "s1")]), with("b", None, &[(Some("eng"), "s1")])];
        assert_eq!(chosen(&equal, &[], &every), said(&[("b", "a", "")], &[]));
        // Nobody knows which language it is, so it may be one of the user's.
        let nameless = [with("a", None, &[(Some("eng"), "s1")]), with("b", None, &[(Some("eng"), "s1"), (None, "s4")])];
        assert_eq!(chosen(&nameless, &[], &answers(&["eng"])), said(&[("a", "b", "")], &[]));
        // The same language with other words in it.
        let words = [with("a", None, &[(Some("eng"), "s1")]), with("b", None, &[(Some("eng"), "s5")])];
        assert_eq!(chosen(&words, &[], &answers(&["eng"])), said(&[], &[]));
    }

    /// The deleted scenes with and without a commentary: every count is the same, and only the checksum of the sound
    /// tells them apart.
    #[test]
    fn two_with_another_sound_both_stay() {
        let plain = rip("a", None, &SHOWN);
        let talk = rip("b", None, &[SHOWN[0], (Audio, Some("eng"), "talk")]);
        assert_eq!(to_read(&[plain.0.clone(), talk.0.clone()], &answers(&["eng"])).len(), 2);
        assert_eq!(chosen(&[plain.clone(), talk], &[], &answers(&["eng"])), said(&[], &[]));
        let mut unknown = rip("b", None, &SHOWN);
        unknown.1.remove(&101);
        assert_eq!(chosen(&[plain, unknown.clone()], &[], &answers(&["eng"])), said(&[], &[]));
        assert_eq!(chosen(&[unknown.clone(), unknown], &[], &answers(&["eng"])), said(&[], &[]));
    }

    #[test]
    fn a_sound_that_one_of_them_holds_several_times_tells_nothing() {
        let once = rip("a", None, &SHOWN);
        let thrice = rip("b", None, &[SHOWN[0], SHOWN[1], (Audio, Some("fra"), "x"), SHOWN[1]]);
        assert_eq!(chosen(&[once, thrice], &[], &answers(&["eng"])), said(&[("b", "a", "")], &[]));
    }

    #[test]
    fn two_names_are_two_extras() {
        let equal = |key: &str, name: Option<&str>| rip(key, name, &SHOWN);
        let named = [equal("a", Some("One")), equal("b", Some("Two"))];
        assert_eq!(chosen(&named, &[], &answers(&["eng"])), said(&[], &[]));
        let three = [equal("a", None), equal("b", Some("One")), equal("c", Some("Two"))];
        assert_eq!(chosen(&three, &[], &answers(&["eng"])), said(&[("b", "a", "")], &[("a", "One")]));
    }

    #[test]
    fn a_later_one_that_covers_two_takes_both() {
        let (eng, fra) = ((Some("eng"), "s1"), (Some("fra"), "s2"));
        let three = [with("a", None, &[eng]), with("b", Some("B"), &[fra]), with("c", None, &[eng, fra])];
        let found = chosen(&three, &[], &answers(&["eng", "fra"]));
        assert_eq!(found, said(&[("a", "c", ""), ("b", "c", "")], &[("c", "B")]));
    }

    #[test]
    fn what_is_in_the_library_is_no_repeat() {
        let eng = answers(&["eng"]);
        assert_eq!(chosen(&making(), &["b"], &eng), said(&[("a", "b", "French")], &[]));
        assert_eq!(chosen(&making(), &["a"], &eng), said(&[("b", "a", "Japanese")], &[("a", "Making of")]));
        assert_eq!(chosen(&making(), &["a", "b"], &eng), said(&[], &[]));
    }

    #[test]
    fn the_words_say_what_is_missing() {
        let words = |lacks: &[&str]| {
            let lacks: Vec<String> = lacks.iter().map(|name| name.to_string()).collect();
            same_words("Making of", &lacks)
        };
        assert_eq!(words(&[]), "same picture, sound and subtitles as Making of");
        assert_eq!(
            words(&["Japanese"]),
            "same picture and sound as Making of; only its Japanese subtitles are missing there"
        );
        assert_eq!(
            words(&["French", "German", "Japanese"]),
            "same picture and sound as Making of; only its French, German and Japanese subtitles are missing there"
        );

        let (extra, _) = with("a", None, &[(Some("eng"), ""), (Some("eng"), "")]);
        let (sounds, _) = rip("a", None, &[SHOWN[1], SHOWN[1], SHOWN[1]]);
        let line = |rip: &Rip, copies: &[u32]| copies_words(rip, &copies.iter().map(|&stream| (stream, 0)).collect());
        assert_eq!(line(&extra, &[]), None);
        assert_eq!(line(&extra, &[1]).unwrap(), "left out 1 sound track that is a copy of another");
        assert_eq!(line(&extra, &[3]).unwrap(), "left out 1 subtitle track that is a copy of another");
        assert_eq!(line(&sounds, &[1, 2]).unwrap(), "left out 2 sound tracks that are copies of others");
        assert_eq!(
            line(&extra, &[1, 3]).unwrap(),
            "left out 1 sound track and 1 subtitle track that are copies of others"
        );
    }

    /// The scan gives the language and the mark, the file's header the format and the counts. A stream without a track
    /// in the file is no track.
    #[test]
    fn a_rip_is_read_from_the_scan_and_the_header() {
        let forced = [ENG_PGS, &[(22, "4096")]].concat();
        let streams = [(0, VIDEO), (1, ENG_AC3), (2, ENG_PGS), (3, forced.as_slice())];
        let disc = disc_of(&scan_text(BLURAY, &[(0, &[(9, "0:05:00")], &streams)]));
        let file: MkvmergeIdent = serde_json::from_value(json!({"tracks": [
            {"id": 0, "type": "video", "codec": "AVC", "properties": {"tag_number_of_frames": "7200"}},
            {"id": 1, "type": "audio", "codec": "AC-3",
             "properties": {"tag_number_of_frames": "9375", "tag_number_of_bytes": "7200000"}},
            {"id": 2, "type": "subtitles", "codec": "HDMV PGS", "properties": {}},
        ]}))
        .unwrap();
        let staged = VerifyReport {
            duration_ok: true, expected_seconds: 300.0, file_seconds: 299.96, chapters_ok: true, scan_chapters: 0,
            file_chapters: 0, tracks_ok: true, pairs: vec![(0, Some(0)), (1, Some(1)), (2, None), (3, Some(2))],
            extra_tracks: vec![], unknown_removed: vec![], mismatches: vec![], unchecked: vec![], read_errors: vec![],
            ok: true,
        };
        let rip = Rip::new("t01-00901", None, &disc.titles[&0], &staged, &file);
        assert_eq!((rip.key.as_str(), rip.seconds, rip.name.is_none()), ("t01-00901", 299.96, true));
        let track = |stream, id, kind, codec: &str, language: Option<&str>, forced, frames, bytes| RipTrack {
            stream, id, kind, codec: codec.to_string(), language: language.map(str::to_string), forced,
            counts: Counts { frames, bytes },
        };
        assert_eq!(rip.tracks, [
            track(0, 0, Video, "AVC", None, false, Some(7200), None),
            track(1, 1, Audio, "AC-3", Some("eng"), false, Some(9375), Some(7_200_000)),
            track(3, 2, Subtitles, "HDMV PGS", Some("eng"), true, None, None),
        ]);
    }
}
