//! What the proof over the recordings reads of a title's levels (`recorded.rs`). A disc's recording has the series, and
//! each pair of them is measured once. A job's evidence has none: there the measures of its decide.json stand in for
//! them, and today's rule makes the verdicts.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use lazymkv_core::audio::levels::{frame_ms_of, parse_levels};
use lazymkv_core::audio::measures::{Constants, Measures};
use lazymkv_core::audio::pass::{manifest_text, parse_layouts, pass_streams, LEVEL_PREFIX};
use lazymkv_core::audio::report::FolderJson;
use lazymkv_core::audio::rule::{AnalyseFn, Measured, Plain, Verdict, Veto, RULE_VERSION};
use lazymkv_core::recording::files::FfprobeStreams;
use lazymkv_core::recording::{read_json, read_text, Encoding, Errors};
use serde_json::{json, Value};

use super::super::tests::{digest, Rip, FILM, QUIET, TALK};
use super::super::*;
use crate::cmd::decide::{audio_section_by, rec_folder};
use crate::evidence::{resolve_recording, Ctx};
use crate::testutil::{write, Scratch};

/// Why a title that is compared has no results of the levels.
pub(super) const NO_DOCUMENT: &str = "no decide.json lies in its folder";
pub(super) const DOCUMENT_NOT_READ: &str = "its decide.json does not read";
pub(super) const NO_VERDICT: &str = "its decide.json holds no verdict";
pub(super) const NO_STREAMS: &str = "nothing lists the file's tracks beside its decide.json";
pub(super) const DOCUMENT_NOT_WHOLE: &str = "its decide.json lacks what a verdict was made from";

/// What a decide.json says of the levels and a decision of today would not hear.
pub(super) const COPY: &str =
    "a copy is only a duplicate there, and has its twin's verdict today, which keeps it (KP4-E16)";
pub(super) const COPY_AGAINST: &str =
    "a copy is only a duplicate there, and has its twin's verdict today, which is against it (KP4-E16)";
pub(super) const OTHER_VERDICT: &str =
    "another verdict or veto stands there than today's rule gives for the same measures";
pub(super) const OTHER_RULE: &str = "another version of the rule made it";

/// Why a folder of a document gives no verdicts: another one of the asked tracks would be the first of its language,
/// and the document has no measure against that one.
pub(super) const NOT_RECORDED: &str = "the document does not hold a measure that is asked for";

/// Where the results of a title's levels are from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    Series,
    /// The engine's evidence keeps no series, only what the rule made of them.
    Document,
}

/// What was measured of the pairs of series: a main track, a candidate, and the main track's centre channel. Each
/// series is given by a hash of its file, so that a rip that was recorded twice is measured once.
pub(super) type Known = Mutex<BTreeMap<[Option<u64>; 3], Measured>>;

/// The level folders of a title. Each set of candidates makes the content rule read them again, and a film has long
/// series. So the rule gets folders in which each series is one level that says which one it is, and `measure` gives
/// it what the whole series are measured as. The levels of a job without series are such folders too: the measures are
/// those of its decide.json.
pub(super) struct Levels<'a> {
    /// The recording with the short series.
    short: Recording,
    label: String,
    /// The recorded ones, each after the hash of its file. None for one that the evidence lacks.
    series: Vec<(u64, Option<Vec<f64>>)>,
    measures: &'a Known,
    /// Where the results are from, or why there are none.
    pub(super) source: Result<Source, &'static str>,
    /// What the document says that a decision of today would not hear.
    pub(super) outdated: BTreeSet<&'static str>,
    /// The tracks of a document that knows two of them as the same sound, each with what stands for its checksum.
    pub(super) copies: Vec<(Option<i64>, Option<String>)>,
}

/// `frame_ms_of` reads no more lines than these.
const FIRST_LINES: usize = 201;

impl Levels<'_> {
    /// Writes the short series into `scratch`.
    pub(super) fn read<'a>(
        rec: &Recording,
        label: &str,
        scratch: &Path,
        measures: &'a Known,
    ) -> Result<Levels<'a>, String> {
        let short = scratch.join("levels").join(&rec.slug);
        let short_title = short.join(label);
        std::fs::create_dir_all(&short_title).unwrap();
        let mut series = Vec::new();
        for folder in level_folders(rec, label) {
            let to = short_title.join(folder.name());
            std::fs::create_dir_all(&to).unwrap();
            for file in rec.tree.list(&folder) {
                let is_series = file.name().starts_with("cand-") || file.name().starts_with("main-");
                let is_series = is_series && file.name().ends_with(".txt");
                if !is_series && !["manifest.txt", "streams.json"].contains(&file.name()) {
                    continue;
                }
                let mut text = read_text(&rec.tree, &file, Encoding::Utf8Sig, Errors::Replace)?;
                if is_series {
                    let mut hasher = DefaultHasher::new();
                    hasher.write(text.as_bytes());
                    let levels = parse_levels(&text)?;
                    // The first lines say how long a frame is.
                    let start: String = text.split_inclusive('\n').take(FIRST_LINES).collect();
                    let frame = frame_ms_of(&start).map(|ms| format!("# frame_ms={ms}\n"));
                    let level = short_level(series.len(), &levels).map(|level| format!("{level:.3}\n"));
                    text = frame.unwrap_or_default() + &level.unwrap_or_default();
                    series.push((hasher.finish(), Some(levels)));
                }
                write(&to.join(file.name()), text);
            }
        }
        let mut levels = Levels {
            short: opened(&short)?,
            label: label.to_string(),
            series,
            measures,
            source: Ok(Source::Series),
            outdated: BTreeSet::new(),
            copies: Vec::new(),
        };
        if !levels.section(None).iter().any(|entry| matches!(entry, AudioEntry::Results(_))) {
            levels.source = levels.read_document(rec, &short).map(|()| Source::Document);
            if levels.source.is_err() {
                // Half a document says nothing: its folders go, and what was noted of it.
                let folders = (0..).map(|at| short_title.join(document_folder(at)));
                for folder in folders.take_while(|folder| folder.is_dir()) {
                    std::fs::remove_dir_all(folder).unwrap();
                }
                levels.short = opened(&short)?;
                levels.outdated.clear();
                levels.copies.clear();
            }
        }
        Ok(levels)
    }

    /// Takes what the levels found from the title's decide.json: each folder of its `audio` part becomes one with short
    /// series, whose measures are the recorded ones. So today's rule makes the verdicts, of the asked tracks alone, and
    /// what the document says otherwise is noted. The file's tracks are those of the level folder's streams.json, or of
    /// the ffprobe-streams.json that it is a copy of. `short` is the folder of the short recording. Err says why the
    /// document gives nothing.
    fn read_document(&mut self, rec: &Recording, short: &Path) -> Result<(), &'static str> {
        let title = rec.dir.join(&self.label);
        let path = title.join("decide.json");
        if !rec.tree.is_file(&path) {
            return Err(NO_DOCUMENT);
        }
        let document: Value = read_json(&rec.tree, &path).map_err(|_| DOCUMENT_NOT_READ)?;
        let audio: Vec<AudioEntry> =
            serde_json::from_value(document["audio"].clone()).map_err(|_| DOCUMENT_NOT_READ)?;
        let judged = audio.into_iter().filter_map(|entry| match entry {
            AudioEntry::Results(folder) if !folder.candidates.is_empty() => Some(folder),
            _ => None,
        });
        let judged: Vec<FolderJson> = judged.collect();
        if judged.is_empty() {
            return Err(NO_VERDICT);
        }
        for (at, folder) in judged.iter().enumerate() {
            let streams = [title.join(&folder.folder).join("streams.json"), title.join("ffprobe-streams.json")];
            let streams = streams.iter().find(|path| rec.tree.is_file(path)).ok_or(NO_STREAMS)?;
            let streams = read_text(&rec.tree, streams, Encoding::Utf8Sig, Errors::Strict).map_err(|_| NO_STREAMS)?;
            self.add_folder(folder, &streams, &short.join(&self.label).join(document_folder(at)))?;
        }
        self.short = opened(short).map_err(|_| DOCUMENT_NOT_READ)?;

        // What today's rule makes of all that was measured: as `results` gives it, where a copy is a duplicate, and as
        // it is given when all of it was asked for.
        for (at, folder) in judged.iter().enumerate() {
            let name = document_folder(at);
            let now = |only: Option<&Only>| {
                self.section(only).into_iter().find_map(|entry| match entry {
                    AudioEntry::Results(now) if now.folder == name => Some(now),
                    _ => None,
                })
            };
            let cands = folder.candidates.iter().filter_map(|one| track_of(&one.stream)).collect();
            let main = folder.main.get("main").and_then(|text| track_of(text)).ok_or(DOCUMENT_NOT_WHOLE)?;
            let whole = now(None).ok_or(DOCUMENT_NOT_WHOLE)?;
            let asked = now(Some(&Only { main, cands, md5: true })).ok_or(DOCUMENT_NOT_WHOLE)?;
            let verdict_of = |of: &FolderJson, stream: &str| {
                of.candidates.iter().find(|one| one.stream == stream).map(|one| one.verdict)
            };
            let mut said = BTreeSet::new();
            let is_vetoed = |veto: &Veto| veto.holds == Some(true);
            said.extend((is_vetoed(&whole.veto) != is_vetoed(&folder.veto)).then_some(OTHER_VERDICT));
            for one in &folder.candidates {
                let [whole, asked] = [&whole, &asked].map(|now| verdict_of(now, &one.stream));
                said.extend(match (one.verdict, asked) {
                    (verdict, Some(asked)) if verdict == asked => None,
                    (Verdict::Duplicate, Some(Verdict::Keep)) if one.duplicate_of.is_some() => Some(COPY),
                    (Verdict::Duplicate, Some(_)) if one.duplicate_of.is_some() => Some(COPY_AGAINST),
                    (verdict, _) if Some(verdict) == whole => None,
                    _ => Some(OTHER_VERDICT),
                });
            }
            self.outdated.extend(said);
        }
        if document["audio_rule_version"] != json!(RULE_VERSION) {
            self.outdated.insert(OTHER_RULE);
        }
        Ok(())
    }

    /// Writes one folder of the document to `to`, whose tracks `streams` lists, and notes its measures. Two tracks that
    /// the document knows as the same sound share one series: a copy has no measure of its own.
    fn add_folder(&mut self, folder: &FolderJson, streams: &str, to: &Path) -> Result<(), &'static str> {
        let streams_read: FfprobeStreams = serde_json::from_str(streams).map_err(|_| NO_STREAMS)?;
        let tracks = pass_streams(&streams_read.streams);
        let track = |number: i64| tracks.iter().find(|track| track.index == number).cloned().ok_or(NO_STREAMS);
        let main = folder.main.get("main").and_then(|text| track_of(text)).ok_or(DOCUMENT_NOT_WHOLE)?;
        // Each candidate with the track that it is the same sound as, itself where it is no copy.
        let mut sounds = BTreeMap::from([(main, main)]);
        for one in &folder.candidates {
            let number = track_of(&one.stream).ok_or(DOCUMENT_NOT_WHOLE)?;
            let first = one.duplicate_of.as_ref().map_or(Some(number), |first| track_of(first));
            sounds.insert(number, first.ok_or(DOCUMENT_NOT_WHOLE)?);
        }
        let series_of = |number: i64| {
            let mut hasher = DefaultHasher::new();
            (to, sounds.get(&number).unwrap_or(&number)).hash(&mut hasher);
            hasher.finish()
        };

        let mut measures = self.measures.lock().unwrap();
        let mut note = |against: i64, number: i64, found: &Measures| {
            let measured = Measured { measures: found.clone(), key: None };
            measures.insert([Some(series_of(against)), Some(series_of(number)), None], measured);
        };
        for one in &folder.candidates {
            let number = track_of(&one.stream).ok_or(DOCUMENT_NOT_WHOLE)?;
            if one.duplicate_of.is_none() {
                note(main, number, one.measures.as_ref().ok_or(DOCUMENT_NOT_WHOLE)?);
            }
            if let Some(peer) = &one.peer {
                note(track_of(&peer.stream).ok_or(DOCUMENT_NOT_WHOLE)?, number, &peer.measures);
            }
        }
        for number in sounds.keys() {
            note(*number, *number, &AGAINST_ITSELF);
        }

        let same: Vec<(i64, String)> =
            sounds.iter().map(|(number, first)| (*number, format!("the-sound-of-{first}"))).collect();
        if sounds.iter().any(|(number, first)| number != first) {
            self.copies.extend(same.iter().map(|(number, sum)| (Some(*number), Some(sum.clone()))));
        }
        let mut names = vec![(main, "main-mix.txt".to_string())];
        let mut candidates = Vec::new();
        for one in &folder.candidates {
            let number = track_of(&one.stream).ok_or(DOCUMENT_NOT_WHOLE)?;
            names.push((number, format!("cand-{number}.txt")));
            candidates.push(track(number)?);
        }
        for (number, name) in names {
            let level = short_level(self.series.len(), &[0.0]).unwrap_or_default();
            write(&to.join(name), format!("# frame_ms=20\n{level:.3}\n"));
            self.series.push((series_of(number), None));
        }
        // The centre channel is not needed: no pair is measured any more.
        let layouts = parse_layouts("NAME DECOMPOSITION\nmono FC\n").unwrap();
        let manifest = manifest_text("title", 0, 0.0, &track(main)?, &candidates, &layouts, &[], &same);
        write(&to.join("manifest.txt"), manifest);
        // The rule judges the place of the main track by this list. Without a word on it in the document it had none.
        if folder.veto.holds.is_some() {
            write(&to.join("streams.json"), streams);
        }
        Ok(())
    }

    /// `audio_section` of the title.
    pub(super) fn section(&self, only: Option<&Only>) -> Vec<AudioEntry> {
        audio_section_by(&self.short, &self.label, only, &mut Whole(self))
    }
}

/// The name of the folder that stands for the one at `at` in a document.
fn document_folder(at: usize) -> String {
    format!("{LEVEL_PREFIX}document-{at}")
}

/// A recording's folder as it is now: what is written into it later is not seen.
fn opened(folder: &Path) -> Result<Recording, String> {
    let shown = folder.display().to_string();
    resolve_recording(&Ctx::for_test(folder), None, &shown).map_err(|refused| refused.line)
}

/// What the rule measures of a track against the same sound. A document has none of a copy: there its twin's verdict is
/// its own.
static AGAINST_ITSELF: LazyLock<Measures> = LazyLock::new(|| {
    let consts = Constants::default();
    Plain { consts: &consts }.measure(&FILM.0, &FILM.0, Some(&FILM.1)).unwrap().measures
});

/// The level that stands for the series `at`: a silent one where all of it is silent, since the rule leaves out a
/// silent centre channel. None for an empty series.
fn short_level(at: usize, levels: &[f64]) -> Option<f64> {
    assert!(at < 1_000, "too many series");
    let silent = Constants::default().SILENT_DB;
    let loudest = levels.iter().copied().reduce(f64::max)?;
    Some(if loudest <= silent { silent - 1.0 } else { -1.0 } - at as f64 / 1_000.0)
}

/// Gives the measures of the whole series in the place of the short ones.
struct Whole<'a>(&'a Levels<'a>);

impl AnalyseFn for Whole<'_> {
    fn measure(&mut self, main: &[f64], cand: &[f64], dialogue: Option<&[f64]>) -> Result<Measured, String> {
        let Levels { series, measures, .. } = self.0;
        let whole = |short: &[f64]| {
            let level = short.first()?;
            series.get((level.abs().fract() * 1_000.0).round() as usize)
        };
        let asked = [whole(main), whole(cand), dialogue.and_then(whole)];
        let key = asked.map(|series| series.map(|(hash, _)| *hash));
        if let Some(measured) = measures.lock().unwrap().get(&key) {
            return Ok(measured.clone());
        }
        if asked.iter().flatten().any(|(_, levels)| levels.is_none()) {
            return Err(NOT_RECORDED.to_string());
        }
        let whole = |series: Option<&(u64, Option<Vec<f64>>)>| series.and_then(|(_, levels)| levels.clone());
        let [main, cand, centre] = asked.map(|series| whole(series).unwrap_or_default());
        let centre = dialogue.map(|_| centre.as_slice());
        let measured = Plain { consts: &Constants::default() }.measure(&main, &cand, centre)?;
        measures.lock().unwrap().insert(key, measured.clone());
        Ok(measured)
    }
}

/// `Levels` gives what the rule makes of the whole series, whichever tracks are asked for.
#[test]
fn the_levels_are_measured_once_and_as_they_are() {
    let rip = Rip::new("recorded-levels", &[("eng", "DTS", 300), ("eng", "DD", 200), ("fra", "DD", 100)], &[], false);
    let silence = vec![-95.0; FILM.0.len()];
    rip.levels(1, &[(2, &TALK[0]), (3, &TALK[1])]);
    rip.levels_against(2, [&FILM.0, &silence], &[(1, &QUIET), (3, &silence)]);
    let (rec, label) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
    let measures = Known::default();
    let levels = Levels::read(&rec, &label, rip.root(), &measures).unwrap();
    // The short series have one frame each. Some measures of silence are no number, which equals nothing.
    let whole = |mut section: Vec<AudioEntry>| {
        for entry in &mut section {
            if let AudioEntry::Results(folder) = entry {
                folder.frames = 1;
            }
        }
        format!("{section:?}")
    };
    let asked = |main, cands: &[i64], md5| Some(Only { main, cands: cands.to_vec(), md5 });
    for only in [None, asked(1, &[2, 3], true), asked(1, &[3], false), asked(2, &[1, 3], true), asked(3, &[1], true)] {
        let given = levels.section(only.as_ref());
        assert_eq!(whole(given), whole(audio_section(&rec, &label, only.as_ref())), "{only:?}");
    }
    assert_eq!(levels.section(None).len(), 2);
    // Two candidates against each of the two main tracks, whatever was asked for.
    assert_eq!(measures.lock().unwrap().len(), 4);
}

/// A rip with every shape that the rule can meet: 1 is the film, 2 the film again in French, 3 and 6 French talks over
/// it, 4 the same sound as 1, and 5 the same as 3. Its level folder lists the file's tracks.
pub(super) fn with_copies(tag: &str) -> Rip {
    let sound =
        [("eng", "DTS", 900), ("fra", "DD", 800), ("fra", "DD", 700), ("eng", "DTS", 900), ("fra", "DD", 700)];
    let rip = Rip::new(tag, &[&sound[..], &[("fra", "DD", 600)]].concat(), &[], false);
    rip.levels(1, &[(2, &QUIET), (3, &TALK[0]), (4, &FILM.0), (5, &TALK[0]), (6, &TALK[1])]);
    let folder = rip.root().join("recs/made-up/all-tracks/audio-levels-20ms-1-2-3-4-5-6");
    let twin = |track: usize| [1, 2, 3, 1, 3, 6][track - 1];
    let manifest = std::fs::read_to_string(folder.join("manifest.txt")).unwrap();
    let manifest = (1..=6).fold(manifest, |text, track| text.replace(&digest(track), &digest(twin(track))));
    write(&folder.join("manifest.txt"), manifest);
    let track = |n: usize| {
        let language = if [1, 4].contains(&n) { "eng" } else { "fra" };
        json!({"index": n, "codec_type": "audio", "codec_name": "made-up", "channels": 6,
               "tags": {"language": language}})
    };
    write(&folder.join("streams.json"), json!({"streams": (1..=6).map(track).collect::<Vec<_>>()}).to_string());
    let sums = (1..=6).map(|track| format!("{},a,MD5={}\n", track - 1, digest(twin(track))));
    rip.write("streamhash.txt", sums.collect::<String>());
    rip
}

/// Makes the rip what the engine's evidence keeps of a job: its level folders have no series, and its decide.json says
/// what the rule made of them. `change` alters the document.
pub(super) fn without_series(rip: &Rip, change: impl FnOnce(&mut Value)) {
    let (rec, label) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
    let mut document = json!({"audio": audio_section(&rec, &label, None), "audio_rule_version": RULE_VERSION});
    change(&mut document);
    rip.write("decide.json", document.to_string());
    for folder in level_folders(&rec, &label) {
        let folder = rip.root().join("recs/made-up/all-tracks").join(folder.name());
        for file in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if file.extension().is_some_and(|kind| kind == "txt") {
                std::fs::remove_file(file).unwrap();
            }
        }
    }
}

/// The verdicts of a decide.json are those of the series that it was made from, whichever tracks are asked for: that of
/// a copy, which has no measure of its own, and that of a commentary in another language, which hangs on the first
/// asked track of its language.
#[test]
fn the_verdicts_of_a_document_are_those_of_its_series() {
    let rip = with_copies("recorded-document");
    // A second folder measures against a track that is not the first one of its language: there the veto holds.
    rip.levels(3, &[(2, &QUIET), (6, &TALK[1])]);
    let [streams, second] = ["1-2-3-4-5-6", "3-2-6"].map(|name| format!("audio-levels-20ms-{name}/streams.json"));
    rip.write(&second, std::fs::read(rip.root().join("recs/made-up/all-tracks").join(streams)).unwrap());
    let (rec, label) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
    let asked = |cands: &[i64], md5| Some(Only { main: 1, cands: cands.to_vec(), md5 });
    let every = [2, 3, 4, 5, 6];
    let onlys = [
        None,
        asked(&every, true),
        asked(&every, false),
        asked(&[3], true),
        asked(&[5, 4], false),
        asked(&[3, 5], false),
        asked(&[2, 5], true),
        Some(Only { main: 2, cands: vec![3], md5: true }),
        Some(Only { main: 3, cands: vec![2, 6], md5: true }),
    ];
    let heard = |section: Vec<AudioEntry>| -> Vec<Result<(Option<bool>, Vec<(String, Verdict)>), String>> {
        let of = |entry| match entry {
            AudioEntry::Results(FolderJson { veto, candidates, .. }) => {
                Ok((veto.holds, candidates.into_iter().map(|one| (one.stream, one.verdict)).collect()))
            }
            AudioEntry::Skipped { skipped, .. } => Err(skipped),
        };
        section.into_iter().map(of).collect()
    };
    let by_series = onlys.each_ref().map(|only| heard(audio_section(&rec, &label, only.as_ref())));
    let verdicts = |at: usize| -> Vec<Verdict> {
        by_series[at][0].as_ref().unwrap().1.iter().map(|(_, verdict)| *verdict).collect()
    };
    use Verdict::{CommentaryCrossLanguage as Talk, Duplicate, Keep, NoteCommentary};
    assert_eq!(verdicts(0), [Keep, Talk, Duplicate, Duplicate, Talk]);
    assert_eq!(verdicts(1), [Keep, Talk, Keep, Talk, Talk]);
    let vetoed = ["2", "6"].map(|stream| (stream.to_string(), Verdict::ReferenceUnclear)).to_vec();
    assert_eq!(by_series[8][1], Ok((Some(true), vetoed)));
    // Without its checksum the second copy of a talk is measured against the first one.
    assert_eq!(verdicts(5), [Talk, NoteCommentary]);

    without_series(&rip, |_| ());
    let (rec, _) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
    let scratch = Scratch::new("recorded-document-levels");
    let measures = Known::default();
    let levels = Levels::read(&rec, &label, &scratch.0, &measures).unwrap();
    assert_eq!(levels.source, Ok(Source::Document));
    for (only, by_series) in onlys.iter().zip(by_series) {
        // The two level folders of the recording stay, and have nothing to say.
        let given: Vec<_> = heard(levels.section(only.as_ref())).into_iter().skip(2).collect();
        assert_eq!(given, by_series, "{only:?}");
    }
    // Without 2 the track 6 would be measured against 3, which the rule never did here.
    let unknown = heard(levels.section(asked(&[3, 6], true).as_ref()));
    assert_eq!(unknown[2], Err(NOT_RECORDED.to_string()));
    assert_eq!(levels.outdated, BTreeSet::from([COPY, COPY_AGAINST]));
}

/// Where one folder of a document lacks what its verdicts were made from, nothing of the document is read: the title
/// has no results of the levels, and the last line says so.
#[test]
fn a_document_that_is_not_whole_says_nothing() {
    // The talk in track 3 was measured against track 2 as well, and the second folder measured track 6.
    let lacks_a_peer: fn(&mut Value) = |document| document["audio"][0]["candidates"][1]["peer"] = Value::Null;
    let lacks_a_measure: fn(&mut Value) = |document| document["audio"][1]["candidates"][1]["measures"] = Value::Null;
    for change in [lacks_a_peer, lacks_a_measure] {
        let rip = with_copies("recorded-half");
        rip.levels(3, &[(2, &QUIET), (6, &TALK[1])]);
        without_series(&rip, change);
        let (rec, label) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
        let scratch = Scratch::new("recorded-half-levels");
        let measures = Known::default();
        let levels = Levels::read(&rec, &label, &scratch.0, &measures).unwrap();
        assert_eq!(levels.source, Err(DOCUMENT_NOT_WHOLE));
        let said = levels.section(None);
        assert!(said.iter().all(|entry| matches!(entry, AudioEntry::Skipped { .. })), "{said:?}");
        assert_eq!((&levels.outdated, &levels.copies), (&BTreeSet::new(), &Vec::new()));
    }
}
