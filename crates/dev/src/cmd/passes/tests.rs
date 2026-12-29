//! Tests of the passes of a made-up rip: which are due, whose results are read, and what is asked about instead.

use std::path::Path;
use std::sync::LazyLock;

use lazymkv_core::audio::rule::Verdict;
use lazymkv_core::decision::FileDecision;
use lazymkv_core::keep::{todays_answers, Key, MissingPass, PassesFile, PASSES_FILE};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::menu::{self, MadeUpItem};
use lazymkv_core::remembered::{AudioOverride, AudioTrackOverride, Overrides, SubtitleOverride, SubtitleTrackOverride};
use lazymkv_core::review::{Note, ReviewReason};
use lazymkv_core::review_doc::{REVIEW_FILE, REVIEW_FORMAT};
use lazymkv_core::testsupport::{commentary, level_file_text, programme, scan_text};
use lazymkv_core::tracks::SubtitleRole;
use serde_json::{json, Value};

use super::*;
use crate::cmd::decide::{
    decide_doc, gathered, menu_input, read_decide_inputs, recorded_decide_inputs, undecided, DecideDoc, DecisionDoc,
    DecisionEntry,
};
use crate::cmd::plan::PlanOptions;
use crate::evidence::{resolve_recording, Ctx};
use crate::testutil::{write, Scratch};

const RAN: &str = "ran";
const SKIPPED: &str = "skipped: nothing it finds can change what is kept";
const MISSING: &str = "due, but not measured: asked about instead";
const SETTLED: &str = "due, but not measured: your answers settle it";
const FOR_THE_EVIDENCE: &str = "ran for the tuning evidence only, not read";
const NOT_MEASURED: &str =
    "the sound levels were not measured for these tracks, so a commentary could pass for the movie's sound";
const NOT_COMPARED: &str = "the sound tracks were not compared, so one of them could be there twice";
const NOT_COMPARED_FOR_THE_MENU: &str = "two sound tracks look the same and the disc's menu names one of them, but \
     they were not compared, so its word could be about both";
const NOT_TIMED: &str = "the subtitles were not timed and read, so only their number of lines says what they are";

/// A film's levels, its mix and its centre channel.
pub(super) static FILM: LazyLock<(Vec<f64>, Vec<f64>)> = LazyLock::new(|| programme(420, 1));
/// Two commentaries on it.
pub(super) static TALK: LazyLock<[Vec<f64>; 2]> = LazyLock::new(|| [7, 8].map(|seed| commentary(&FILM.0, seed)));
/// The film's sound again, more quietly.
pub(super) static QUIET: LazyLock<Vec<f64>> = LazyLock::new(|| FILM.0.iter().map(|level| level - 6.0).collect());

/// One made-up sound track: its language in the scan, its format, "DTS" or "DD", and its bytes in the file.
pub(super) type Sound = (&'static str, &'static str, u64);

/// The recording `recs/made-up` with the rip `all-tracks` of its one title. The numbers of the tracks are the file's:
/// 0 is the video, then comes the sound, then the English subtitles.
pub(super) struct Rip {
    tmp: Scratch,
    sound: Vec<Sound>,
}

impl Rip {
    /// `subtitles` are the numbers of lines of the subtitle tracks, each with the times of the shorter ones. With
    /// `three_d` the disc has a second video stream that no rip keeps, so the scan's numbers are one higher.
    pub(super) fn new(tag: &str, sound: &[Sound], subtitles: &[usize], three_d: bool) -> Rip {
        let rip = Rip { tmp: Scratch::new(tag), sound: sound.to_vec() };
        let video = |name| vec![(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, name), (22, "0")];
        let mut streams = vec![video("Mpeg4 AVC High@L4.1")];
        if three_d {
            streams.push(vec![(1, "Video"), (5, "V_MPEG4/ISO/MVC"), (6, "Mpeg4 MVC"), (7, "Mpeg4 MVC High@L4.1")]);
        }
        let mut tracks = vec![json!({"id": 0, "type": "video", "codec": "AVC/H.264/MPEG-4p10",
                                     "properties": {"language": "und"}})];
        let mut probed = vec![json!({"index": 0, "codec_type": "video", "codec_name": "h264"})];
        for &(language, format, bytes) in sound {
            let (id, name, codec) = match format {
                "DTS" => ("A_DTS", "DTS", "DTS"),
                "DD" => ("A_AC3", "Dolby Digital", "AC-3"),
                _ => panic!("{format} is not a format of these tests"),
            };
            streams.push(vec![(1, "Audio"), (3, language), (5, id), (6, format), (7, name), (14, "6"), (22, "0")]);
            probed.push(json!({"index": tracks.len(), "codec_type": "audio", "codec_name": "made-up", "channels": 6}));
            let properties = json!({"language": language, "audio_channels": 6, "tag_number_of_frames": "1000",
                                    "tag_number_of_bytes": bytes.to_string()});
            tracks.push(json!({"id": tracks.len(), "type": "audio", "codec": codec, "properties": properties}));
        }
        for lines in subtitles {
            let pgs = [(1, "Subtitles"), (3, "eng"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];
            streams.push(pgs.to_vec());
            probed.push(json!({"index": tracks.len(), "codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle"}));
            let properties = json!({"language": "eng", "tag_number_of_frames": (2 * lines).to_string()});
            tracks.push(json!({"id": tracks.len(), "type": "subtitles", "codec": "HDMV PGS",
                               "properties": properties}));
        }
        let numbered: Vec<(u32, &[(u32, &str)])> =
            streams.iter().enumerate().map(|(number, attrs)| (number as u32, attrs.as_slice())).collect();
        let title = [(2, "Made Up Film"), (8, "5"), (9, "0:50:00"), (16, "00800.mpls"), (25, "1"), (26, "1")];
        rip.write("../scan.txt", scan_text(&[(1, "Blu-ray disc")], &[(0, &title, &numbered)]));
        let ident = json!({"tracks": tracks, "chapters": [{"num_entries": 5}],
                           "container": {"properties": {"duration": 3_000_500_000_000_i64}}});
        rip.write("mkvmerge.json", ident.to_string());
        rip.write("ffprobe-streams.json", json!({"streams": probed}).to_string());
        let summary = json!({"ok": true, "title": 0, "profile": "C:\\made-up\\all-tracks.mmcp.xml"});
        rip.write("rip-summary.json", summary.to_string());
        rip.write("rip.txt", "MSG:5011,0,0,\"made-up line\",\"made-up line\"\n");
        rip
    }

    pub(super) fn root(&self) -> &Path {
        &self.tmp.0
    }

    /// Writes a file of the rip's folder.
    pub(super) fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let folder = self.root().join("recs/made-up/all-tracks");
        std::fs::create_dir_all(&folder).unwrap();
        write(&folder.join(name), text);
    }

    /// Takes a file or a folder of the rip away.
    pub(super) fn remove(&self, name: &str) {
        let path = self.root().join("recs/made-up/all-tracks").join(name);
        let removed = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
        removed.unwrap();
    }

    /// The answers of today's rules with these changes.
    fn answers(&self, changes: &[(Key, &str)]) {
        let mut keep = todays_answers();
        for &(key, value) in changes {
            keep.set(key, Some(value)).unwrap();
        }
        write(&self.root().join("settings.json"), json!({ "keep": keep }).to_string());
    }

    /// The answers of `answers` in a job that has agent mode on.
    fn answers_in_agent_mode(&self, changes: &[(Key, &str)]) {
        self.answers(changes);
        let path = self.root().join("settings.json");
        let mut settings: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        settings["menu_agent_command"] = json!(["agent"]);
        write(&path, settings.to_string());
    }

    /// The user names the film, whose original language is `language`, and says these words on its tracks, given by the
    /// scan's numbers.
    pub(super) fn named(&self, language: &str, sound: &[(u32, AudioOverride)]) {
        let film = json!({"id": 4242, "title": "Made Up Film", "original_title": "Made Up Film",
                          "release_date": "2001-05-04", "original_language": language,
                          "external_ids": {"imdb_id": "tt0004242"}, "fetched_at": "2026-10-16"});
        self.write("../tmdb.json", film.to_string());
        let word = |(stream, action): &(u32, AudioOverride)| {
            AudioTrackOverride { title: 0, stream: *stream, action: action.clone() }
        };
        self.reviewed(Overrides { audio: sound.iter().map(word).collect(), ..Overrides::default() });
    }

    fn reviewed(&self, words: Overrides) {
        let identity = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 4242 });
        let review = json!({"format": REVIEW_FORMAT, "overrides": Overrides { identity, ..words }, "reviews": []});
        write(&self.root().join(REVIEW_FILE), review.to_string());
    }

    /// The level folder of the film's sound, `main`, against these tracks.
    pub(super) fn levels(&self, main: usize, candidates: &[(usize, &[f64])]) {
        self.levels_against(main, [&FILM.0, &FILM.1], candidates);
    }

    /// The same where `main` has these levels, those of its mix and of its centre channel.
    pub(super) fn levels_against(&self, main: usize, [mix, centre]: [&[f64]; 2], candidates: &[(usize, &[f64])]) {
        let numbers: Vec<String> = candidates.iter().map(|(track, _)| track.to_string()).collect();
        let folder = format!("audio-levels-20ms-{main}-{}", numbers.join("-"));
        let line = |role: &str, track: usize| {
            let language = self.sound[track - 1].0;
            let centre = if role == "main" { " fc=yes" } else { "" };
            format!(
                "{role}={track} codec=made-up profile=- channels=6 layout=5.1(side) language={language}{centre} \
                 frames=1 md5={}\n",
                digest(track)
            )
        };
        let mut manifest = String::from(
            "# lazymkv audio-levels v2 (experiment 13)\nfile=x.mkv bytes=1 seconds=1 frame_ms=20 band_hz=300-3400\n",
        );
        manifest.push_str(&line("main", main));
        self.write(&format!("{folder}/main-mix.txt"), level_file_text(mix));
        self.write(&format!("{folder}/main-fc.txt"), level_file_text(centre));
        for (track, levels) in candidates {
            manifest.push_str(&line("cand", *track));
            self.write(&format!("{folder}/cand-{track}.txt"), level_file_text(levels));
        }
        self.write(&format!("{folder}/manifest.txt"), manifest);
    }

    /// The checksums of every sound track.
    pub(super) fn checksums(&self) {
        let lines = (0..self.sound.len()).map(|k| format!("{k},a,MD5={}\n", digest(k + 1)));
        self.write("streamhash.txt", lines.collect::<String>());
    }

    /// The times of the subtitles, `lines` of them for each track after the sound.
    pub(super) fn timed(&self, lines: &[usize]) {
        let track = |n: usize| self.sound.len() + 1 + n;
        let entry = |n| {
            json!({"n": n, "track_id": track(n), "language": "eng", "codec": "HDMV PGS", "track_name": null,
                   "forced": false, "default": false})
        };
        self.write("subs/index.json", json!((0..lines.len()).map(entry).collect::<Vec<Value>>()).to_string());
        for (n, lines) in lines.iter().enumerate() {
            let packet = |time: f64, size: &str| json!({"pts_time": format!("{time:.6}"), "size": size});
            let packets: Vec<Value> = (0..*lines)
                .flat_map(|k| [packet(10.0 + 3.0 * k as f64, "3000"), packet(11.5 + 3.0 * k as f64, "30")])
                .collect();
            self.write(&format!("subs/sub-{n}.packets.json"), json!({ "packets": packets }).to_string());
        }
    }

    /// Writes `passes.json` as the step that measures would for what is known now.
    fn fix_passes(&self) -> PassesFile {
        let passes = title_passes(&self.inputs()).unwrap().expect("the answers are chosen");
        self.write(PASSES_FILE, serde_json::to_string(&passes).unwrap());
        passes
    }

    fn options(&self) -> PlanOptions {
        let there = |name: &str| self.root().join(name).is_file().then(|| name.into());
        PlanOptions { settings: there("settings.json"), overrides: there(REVIEW_FILE), ..PlanOptions::default() }
    }

    fn inputs(&self) -> DecideInputs {
        let ctx = Ctx::for_test(self.root());
        let rec = resolve_recording(&ctx, None, "recs/made-up").unwrap();
        read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &self.options()).unwrap()
    }

    fn doc(&self) -> DecideDoc {
        decide_doc(&self.inputs())
    }

    /// The menu map of a rip with two DTS tracks, whose disc this makes fit it: the menu calls the second one `label`.
    pub(super) fn menu_map(&self, label: &str) -> String {
        let mut map: Value = serde_json::from_str(menu::FIXTURE).unwrap();
        map["choices"][1]["label"] = json!(label);
        self.write("../meta.json", json!({"disc_id": map["disc"]["disc_id_sha1"]}).to_string());
        let audio = vec![(0x1100, 0x82, "eng"), (0x1101, 0x82, "eng")];
        let item = MadeUpItem { clip: "00055", in_time: 0, out_time: 135_000_000, audio, subtitles: vec![] };
        let playlists = self.root().join("recs/made-up/nav/BDMV/PLAYLIST");
        std::fs::create_dir_all(&playlists).unwrap();
        write(&playlists.join("00800.mpls"), menu::made_up_playlist(&[item]));
        map.to_string()
    }

    /// The document of the rip with the map of `menu_map`.
    fn doc_with_map(&self, label: &str) -> DecideDoc {
        let map = self.menu_map(label);
        let ctx = Ctx::for_test(self.root());
        let rec = resolve_recording(&ctx, None, "recs/made-up").unwrap();
        let inputs = self.inputs();
        let menu = menu_input(&rec, menu::read(&map).unwrap(), menu::OffDecisions::default(), &inputs);
        decide_doc(&DecideInputs { menu: Some(menu), ..inputs })
    }

    /// The document that a problem report with this one gives again.
    fn replay(&self, recorded: &Value) -> DecideDoc {
        let ctx = Ctx::for_test(self.root());
        let rec = resolve_recording(&ctx, None, "recs/made-up").unwrap();
        decide_doc(&recorded_decide_inputs(&ctx, &rec, "all-tracks", recorded, &self.options()).unwrap())
    }

    fn reviews(&self) -> Vec<ReviewReason> {
        decision(&self.doc()).decision.reviews.clone()
    }
}

/// A made-up checksum of a track.
pub(super) fn digest(track: usize) -> String {
    format!("{track:032x}")
}

fn decision(doc: &DecideDoc) -> &DecisionDoc {
    match &doc.decision {
        DecisionEntry::Results(found) => found,
        DecisionEntry::Skipped { skipped } => panic!("the decision was skipped: {skipped}"),
    }
}

/// The words on the levels, the checksums and the subtitles.
fn words(doc: &DecideDoc) -> [&str; 3] {
    let words = doc.passes.as_ref().expect("the answers are chosen");
    [&words.levels, &words.checksums, &words.subtitles].map(String::as_str)
}

/// The details of the notes `pass_missing`.
fn unknown(decision: &FileDecision) -> Vec<&str> {
    let missing = decision.notes.iter().filter(|noted| noted.note == Note::PassMissing);
    missing.map(|noted| noted.detail.as_str()).collect()
}

/// The verdicts of the sound section, by the file's numbers.
fn verdicts(doc: &DecideDoc) -> Vec<(&str, Verdict)> {
    let folders = doc.audio.iter().filter_map(|entry| match entry {
        AudioEntry::Results(folder) => Some(folder),
        AudioEntry::Skipped { .. } => None,
    });
    let candidates = folders.flat_map(|folder| &folder.candidates);
    candidates.map(|candidate| (candidate.stream.as_str(), candidate.verdict)).collect()
}

/// Every kind and every language kept.
const EVERYTHING: [(Key, &str); 10] = [
    (Key::SoundLanguages, "every"),
    (Key::Commentaries, "keep"),
    (Key::SoundForBlind, "keep"),
    (Key::MusicOnly, "keep"),
    (Key::PictureInPicture, "keep"),
    (Key::SimplerCopy, "keep"),
    (Key::SameTrackTwice, "keep"),
    (Key::SubtitleLanguages, "every"),
    (Key::SpecialSubtitles, "keep"),
    (Key::FurtherSubtitles, "keep"),
];

/// `EVERYTHING` with these changes.
fn everything_but(changes: &[(Key, &'static str)]) -> Vec<(Key, &'static str)> {
    EVERYTHING.iter().chain(changes).copied().collect()
}

const KEEP: AudioOverride = AudioOverride::Keep { order: Some(0), default: false };

/// An English film with three English sound tracks and two subtitle tracks, of which the second is for the deaf.
pub(super) fn english(tag: &str) -> Rip {
    Rip::new(tag, &[("eng", "DTS", 300), ("eng", "DD", 200), ("eng", "DD", 100)], &[600, 800], false)
}

/// All that the three passes give for `english`: a commentary, and the film's sound again.
pub(super) fn measured(rip: &Rip, second: &[f64]) {
    rip.levels(1, &[(2, second), (3, &QUIET)]);
    rip.checksums();
    rip.timed(&[600, 800]);
}

#[test]
fn today_s_answers_read_everything() {
    let rip = english("passes-today");
    rip.named("en", &[]);
    measured(&rip, &TALK[0]);
    let inputs = rip.inputs();
    assert_eq!((&inputs.measured, &inputs.now), (&Ok(None), &None));
    assert_eq!(title_passes(&inputs), Ok(None));
    let doc = decide_doc(&inputs);
    assert_eq!(doc.passes, None);
    let printed = serde_json::to_string(&doc).unwrap();
    let keys: Vec<String> = serde_json::to_value(&doc).unwrap().as_object().unwrap().keys().cloned().collect();
    let as_before = ["slug", "label", "reconcile", "audio", "subtitles", "reviews", "plan", "decision"];
    assert_eq!(keys, as_before);
    assert_eq!(verdicts(&doc), [("2", Verdict::Commentary), ("3", Verdict::Keep)]);
    let facts = &decision(&doc).facts;
    assert_eq!((&facts.md5_streams, &facts.verdict_streams), (&vec![1, 2, 3], &vec![2, 3]));
    assert_eq!((&facts.event_streams, facts.verdict_reference), (&vec![4, 5], Some(1)));
    assert_eq!(decision(&doc).decision.reviews, [ReviewReason::CommentaryDetected]);
    let PlanEntry::Results(plan) = &inputs.plan else {
        panic!("the plan was skipped");
    };
    assert!(gathered(&inputs, plan, &undecided(&inputs)).unwrap().counts.is_empty());
    // A `passes.json` changes nothing, whatever it says, and neither does one that does not read.
    let nothing = json!({"form": "lazymkv passes v1", "levels": {"due": false, "why": "a reason"},
                         "checksums": {"due": false, "why": "a reason"}, "subtitles": {"due": false, "why": "a reason"},
                         "menu_map": {"due": false, "why": "a reason"}});
    for text in [nothing.to_string(), "{".to_string()] {
        rip.write(PASSES_FILE, text);
        assert_eq!(serde_json::to_string(&rip.doc()).unwrap(), printed);
    }
}

#[test]
fn a_result_measured_for_the_evidence_is_not_read() {
    let rip = english("passes-evidence");
    rip.named("en", &[]);
    rip.answers(&EVERYTHING);
    measured(&rip, &TALK[0]);
    let passes = rip.fix_passes();
    assert!(!passes.levels.due && !passes.checksums.due && !passes.subtitles.due, "{passes:?}");
    let inputs = rip.inputs();
    let doc = decide_doc(&inputs);
    assert_eq!(words(&doc), [FOR_THE_EVIDENCE; 3]);
    let folder = "audio-levels-20ms-1-2-3".to_string();
    assert_eq!(doc.audio, [AudioEntry::Skipped { folder, skipped: FOR_THE_EVIDENCE.to_string() }]);
    assert_eq!(doc.subtitles, SubtitleEntry::Skipped { skipped: FOR_THE_EVIDENCE.to_string() });
    let decided = decision(&doc);
    let facts = &decided.facts;
    assert_eq!((&facts.md5_streams, &facts.verdict_streams, &facts.event_streams), (&vec![], &vec![], &vec![]));
    assert_eq!((facts.verdict_reference, &facts.text_streams), (None, &vec![]));
    assert_eq!((&doc.reviews, &decided.decision.reviews), (&vec![], &vec![]));
    let PlanEntry::Results(plan) = &inputs.plan else {
        panic!("the plan was skipped");
    };
    let counts = gathered(&inputs, plan, &undecided(&inputs)).unwrap().counts;
    assert_eq!(counts, BTreeMap::from([(4, Some(600)), (5, Some(800))]));
    // Without the files nothing is said of the evidence, and what is kept is the same.
    for name in ["audio-levels-20ms-1-2-3", "streamhash.txt", "subs"] {
        rip.remove(name);
    }
    let without = rip.doc();
    assert_eq!((words(&without), &without.audio), ([SKIPPED; 3], &vec![]));
    assert_eq!(without.subtitles, SubtitleEntry::Skipped { skipped: SKIPPED.to_string() });
    assert_eq!(decision(&without).decision, decided.decision);
}

/// KP4-E8: a folder can hold more than was asked for, here the commentary that the user has settled.
#[test]
fn only_the_verdicts_that_were_asked_for_are_read() {
    let rip = english("passes-asked");
    rip.answers(&everything_but(&[(Key::Commentaries, "leave_out")]));
    rip.named("en", &[]);
    measured(&rip, &TALK[0]);
    assert_eq!(rip.fix_passes().levels.candidates, [2, 3]);
    assert_eq!(verdicts(&rip.doc()), [("2", Verdict::Commentary), ("3", Verdict::Keep)]);
    rip.named("en", &[(2, AudioOverride::Commentary)]);
    let doc = rip.doc();
    assert_eq!(verdicts(&doc), [("3", Verdict::Keep)]);
    assert_eq!((words(&doc)[0], &decision(&doc).facts.verdict_streams), (RAN, &vec![3]));
    assert_eq!((&doc.reviews, &decision(&doc).decision.reviews), (&vec![], &vec![]));
}

#[test]
fn a_due_pass_without_a_result_is_asked_about() {
    let rip = english("passes-missing");
    rip.answers(&[]);
    rip.named("en", &[]);
    measured(&rip, &QUIET);
    // A recording has no `passes.json`: what is there counts.
    let doc = rip.doc();
    assert_eq!((words(&doc), rip.reviews()), ([RAN, FOR_THE_EVIDENCE, RAN], vec![]));
    assert_eq!(unknown(&decision(&doc).decision), Vec::<&str>::new());

    rip.remove("audio-levels-20ms-1-2-3");
    let doc = rip.doc();
    assert_eq!((words(&doc)[0], rip.reviews()), (MISSING, vec![ReviewReason::AudioReferenceUnclear]));
    assert_eq!(unknown(&decision(&doc).decision), [NOT_MEASURED]);
    // One of the tracks was measured, and it is a commentary. Half an answer is none.
    rip.levels(1, &[(2, &TALK[0])]);
    let doc = rip.doc();
    let folder = "audio-levels-20ms-1-2".to_string();
    assert_eq!(doc.audio, [AudioEntry::Skipped { folder, skipped: MISSING.to_string() }]);
    assert_eq!((&doc.reviews, rip.reviews()), (&vec![], vec![ReviewReason::AudioReferenceUnclear]));
    // Beside the whole answer it is not read either.
    rip.levels(1, &[(2, &QUIET), (3, &QUIET)]);
    let doc = rip.doc();
    assert_eq!(verdicts(&doc), [("2", Verdict::Keep), ("3", Verdict::Keep)]);
    assert_eq!((words(&doc)[0], rip.reviews()), (RAN, vec![]));

    rip.remove("subs");
    let doc = rip.doc();
    assert_eq!((words(&doc)[2], rip.reviews()), (MISSING, vec![ReviewReason::SubtitleAmbiguous]));
    assert_eq!(doc.subtitles, SubtitleEntry::Skipped { skipped: MISSING.to_string() });
    assert_eq!(unknown(&decision(&doc).decision), [NOT_TIMED]);
    // Once each of these tracks has a word of the user, nothing is left to ask.
    let word = |stream, role| SubtitleTrackOverride { title: 0, stream, action: SubtitleOverride::Keep { role } };
    let subtitles = vec![word(4, SubtitleRole::Regular), word(5, SubtitleRole::Sdh)];
    rip.reviewed(Overrides { subtitles, ..Overrides::default() });
    let doc = rip.doc();
    assert_eq!((words(&doc)[2], rip.reviews()), (SETTLED, vec![]));
    assert_eq!(doc.subtitles, SubtitleEntry::Skipped { skipped: SETTLED.to_string() });
    rip.named("en", &[]);
    rip.timed(&[600, 800]);
    assert_eq!(rip.reviews(), []);

    // A `passes.json` that does not read says nothing of what was measured, and it stops no decision.
    for text in ["{", "{}", &serde_json::to_string(&rip.fix_passes()).unwrap().replace("passes v1", "passes v9")] {
        rip.write(PASSES_FILE, text);
        let inputs = rip.inputs();
        assert!(inputs.measured.as_ref().is_err_and(|error| error.contains(PASSES_FILE)), "{:?}", inputs.measured);
        let doc = decide_doc(&inputs);
        assert_eq!(words(&doc), [MISSING, FOR_THE_EVIDENCE, MISSING], "{text}");
        let both = [ReviewReason::AudioReferenceUnclear, ReviewReason::SubtitleAmbiguous];
        assert_eq!(decision(&doc).decision.reviews, both, "{text}");
        assert_eq!(unknown(&decision(&doc).decision), [NOT_MEASURED, NOT_TIMED], "{text}");
        assert_eq!((verdicts(&doc), &decision(&doc).facts.event_streams), (vec![], &vec![]), "{text}");
    }
}

#[test]
fn a_sound_track_without_a_checksum_is_asked_about() {
    // The two DD tracks have the same size, so the later one could be a copy.
    let sound = [("eng", "DTS", 300), ("eng", "DD", 200), ("eng", "DD", 200)];
    let rip = Rip::new("passes-checksums", &sound, &[], false);
    rip.answers(&everything_but(&[(Key::SameTrackTwice, "leave_out")]));
    rip.named("en", &[]);
    rip.checksums();
    let passes = rip.fix_passes();
    assert!(passes.checksums.due && !passes.levels.due, "{passes:?}");
    assert_eq!((words(&rip.doc()), rip.reviews()), ([SKIPPED, RAN, SKIPPED], vec![]));
    // ffprobe lists them all, so a file with fewer checksums does not read. Without the file there are none.
    rip.remove("streamhash.txt");
    let doc = rip.doc();
    assert_eq!((words(&doc)[1], rip.reviews()), (MISSING, vec![ReviewReason::AudioReferenceUnclear]));
    assert_eq!(unknown(&decision(&doc).decision), [NOT_COMPARED]);
    // The manifest of a level folder has some of them. That is not enough.
    rip.levels(1, &[(2, &QUIET)]);
    let doc = rip.doc();
    assert_eq!((words(&doc)[1], rip.reviews()), (MISSING, vec![ReviewReason::AudioReferenceUnclear]));
    assert_eq!(decision(&doc).facts.md5_streams, Vec::<u32>::new());
    rip.named("en", &[(3, KEEP)]);
    assert_eq!((words(&rip.doc())[1], rip.reviews()), (SETTLED, vec![]));
}

/// KP4-E17: the user's "keep" for one track says nothing of the first one, which could be a commentary on it.
#[test]
fn a_main_track_without_a_word_is_asked_about() {
    let rip = Rip::new("passes-main", &[("eng", "DTS", 300), ("eng", "DD", 200)], &[], false);
    rip.answers(&everything_but(&[(Key::Commentaries, "leave_out")]));
    rip.named("en", &[(2, KEEP)]);
    rip.levels_against(1, [&TALK[0], &TALK[0]], &[(2, &FILM.0)]);
    let doc = rip.doc();
    assert_eq!(verdicts(&doc), [("2", Verdict::ReferenceUnclear)]);
    assert_eq!((words(&doc)[0], rip.reviews()), (RAN, vec![ReviewReason::AudioReferenceUnclear]));
    assert_eq!(decision(&doc).decision.missing, []);
    rip.remove("audio-levels-20ms-1-2");
    let doc = rip.doc();
    assert_eq!((words(&doc)[0], rip.reviews()), (MISSING, vec![ReviewReason::AudioReferenceUnclear]));
    let levels = MissingPass { pass: Pass::Levels, streams: vec![1], for_menu: false, both_named: false };
    assert_eq!(decision(&doc).decision.missing, [levels]);
    rip.named("en", &[(1, KEEP), (2, KEEP)]);
    let doc = rip.doc();
    assert_eq!((words(&doc)[0], rip.reviews()), (SETTLED, vec![]));
    assert_eq!(decision(&doc).decision.missing, []);
}

/// A level folder that does not read says why, beside what that means for the pass.
#[test]
fn a_level_folder_that_does_not_read_keeps_its_error() {
    let rip = english("passes-unread");
    rip.named("en", &[]);
    measured(&rip, &QUIET);
    rip.write("audio-levels-20ms-1-2-3/cand-3.txt", "nothing");
    // The rules from before the choices give the error alone.
    let [AudioEntry::Skipped { skipped: error, .. }] = &rip.doc().audio[..] else {
        panic!("the folder was read");
    };
    assert!(error.contains("cand-3.txt"), "{error}");
    rip.answers(&[]);
    let folder = "audio-levels-20ms-1-2-3".to_string();
    let skipped = |words: &str| [AudioEntry::Skipped { folder: folder.clone(), skipped: words.to_string() }];
    let doc = rip.doc();
    assert_eq!((words(&doc)[0], &doc.audio[..]), (MISSING, &skipped(&format!("{MISSING} ({error})"))[..]));
    // Where nothing is read, nothing goes wrong.
    rip.answers(&EVERYTHING);
    assert_eq!(rip.doc().audio, skipped(FOR_THE_EVIDENCE));
}

/// Only German sound is chosen, and the film turns out to be a Spanish one.
#[test]
fn a_film_named_in_review_is_measured_or_asked_about() {
    let made = |tag: &str| {
        let rip = Rip::new(tag, &[("deu", "DTS", 300), ("spa", "DD", 200)], &[], false);
        rip.answers(&everything_but(&[(Key::SoundLanguages, "deu"), (Key::FirstLanguage, "deu")]));
        rip
    };
    for (first, expected) in [(&TALK[0], vec![ReviewReason::NoWantedAudio]), (&*QUIET, vec![])] {
        let rip = made("passes-named");
        let passes = rip.fix_passes();
        assert_eq!((passes.levels.main, &passes.levels.candidates), (Some(2), &vec![1]));
        rip.levels(2, &[(1, first)]);
        rip.named("es", &[]);
        assert_eq!((words(&rip.doc())[0], rip.reviews()), (RAN, expected));
    }
    let rip = made("passes-named-late");
    rip.named("de", &[]);
    assert!(!rip.fix_passes().levels.due);
    assert_eq!((words(&rip.doc())[0], rip.reviews()), (SKIPPED, vec![]));
    rip.named("es", &[]);
    assert_eq!((words(&rip.doc())[0], rip.reviews()), (MISSING, vec![ReviewReason::AudioReferenceUnclear]));
    rip.named("es", &[(1, KEEP)]);
    assert_eq!((words(&rip.doc())[0], rip.reviews()), (SETTLED, vec![]));
}

#[test]
fn the_passes_of_a_title_come_from_its_file_and_answers() {
    // The scan's second stream is not in the file, so its sound tracks 2 and 3 are the file's 1 and 2.
    let sound = [("eng", "DD", 300), ("eng", "DD", 200)];
    let rip = Rip::new("passes-table", &sound, &[], true);
    rip.named("en", &[]);
    assert_eq!(title_passes(&rip.inputs()), Ok(None));
    rip.answers(&everything_but(&[(Key::Commentaries, "leave_out"), (Key::SameTrackTwice, "leave_out")]));
    let passes = title_passes(&rip.inputs()).unwrap().unwrap();
    assert_eq!((passes.levels.due, passes.levels.main, &passes.levels.candidates), (true, Some(1), &vec![2]));
    // The file says that the two have another size. The scan could not tell.
    assert!(!passes.checksums.due, "{passes:?}");
    assert_eq!(rip.inputs().now, Some(passes));
    // The user's word on a track is one of the answers.
    rip.named("en", &[(3, AudioOverride::Drop)]);
    assert!(!title_passes(&rip.inputs()).unwrap().unwrap().levels.due);
    // What was measured is not looked at: files that do not read do not stop the table.
    rip.named("en", &[]);
    rip.write("subs/index.json", "{");
    rip.write("streamhash.txt", "nothing");
    assert!(title_passes(&rip.inputs()).unwrap().unwrap().levels.due);
}

/// The menu names no track where no map of it is made, so checksums that only it could use are not due, and the job is
/// not held for them. A problem report leaves the setting out: there the title's `passes.json` says that it was on.
#[test]
fn checksums_for_the_menu_alone_need_agent_mode() {
    let rip = Rip::new("passes-menu", &[("eng", "DTS", 300), ("eng", "DTS", 300)], &[], false);
    rip.named("en", &[]);
    let answers = everything_but(&[(Key::SoundForBlind, "leave_out")]);
    let table = || title_passes(&rip.inputs()).unwrap().unwrap();
    rip.answers(&answers);
    let why = "only the menu could name one of two tracks that look the same, and no menu map is made";
    assert_eq!((table().checksums.due, table().checksums.why.as_str()), (false, why));
    let off = Entry { due: false, why: "agent mode is off, so no menu map is made".to_string() };
    assert_eq!(table().menu_map, off);
    assert_eq!((words(&rip.doc())[1], rip.reviews()), (SKIPPED, vec![]));

    rip.answers_in_agent_mode(&answers);
    let waits = "two tracks have the same format and size, and the menu can name one of them";
    assert_eq!((table().checksums.due, table().checksums.why.as_str()), (true, waits));
    assert!(table().menu_map.due);
    let fixed = rip.fix_passes();
    rip.checksums();
    let recorded = serde_json::to_value(rip.doc()).unwrap();
    assert_eq!(recorded["passes"]["checksums"], json!(RAN));
    rip.answers(&answers);
    // The file says so by a field of its own, not by its sentence.
    let mut reworded = fixed.clone();
    reworded.checksums.why = "made up".to_string();
    rip.write(PASSES_FILE, serde_json::to_string(&reworded).unwrap());
    assert_eq!(table(), fixed);
    assert_eq!(serde_json::to_value(rip.replay(&recorded)).unwrap()["passes"], recorded["passes"]);
}

/// KP4-E21: checksums that only the menu could use are asked about where a map of it names one of the two tracks that
/// look the same, and nowhere else.
#[test]
fn checksums_for_the_menu_are_asked_about_where_it_names_a_track() {
    let rip = Rip::new("passes-menu-names", &[("eng", "DTS", 300), ("eng", "DTS", 300)], &[], false);
    rip.named("en", &[]);
    rip.answers_in_agent_mode(&everything_but(&[(Key::SoundForBlind, "leave_out")]));
    assert!(rip.fix_passes().checksums.only_for_menu);
    for doc in [rip.doc(), rip.doc_with_map("English 5.1")] {
        assert_eq!((words(&doc)[1], &decision(&doc).decision.missing), (SKIPPED, &vec![]));
        assert_eq!(decision(&doc).decision.reviews, []);
    }
    let doc = rip.doc_with_map("Audio Description");
    let asked = MissingPass { pass: Pass::Checksums, streams: vec![1, 2], for_menu: true, both_named: false };
    assert_eq!((words(&doc)[1], &decision(&doc).decision.missing), (MISSING, &vec![asked]));
    assert_eq!(decision(&doc).decision.reviews, [ReviewReason::AudioReferenceUnclear]);
    assert_eq!(unknown(&decision(&doc).decision), [NOT_COMPARED_FOR_THE_MENU]);
    // Once the user has kept the second track, the menu's word on it changes nothing. The checksums answer it too.
    rip.named("en", &[(2, KEEP)]);
    let doc = rip.doc_with_map("Audio Description");
    assert_eq!((words(&doc)[1], &decision(&doc).decision.missing), (SKIPPED, &vec![]));
    rip.named("en", &[]);
    rip.checksums();
    let doc = rip.doc_with_map("Audio Description");
    assert_eq!((words(&doc)[1], &decision(&doc).decision.missing), (RAN, &vec![]));
    assert_eq!(decision(&doc).decision.reviews, []);
    // Without agent mode they are not due, so a map that is there asks nothing either.
    rip.remove("streamhash.txt");
    rip.remove(PASSES_FILE);
    rip.answers(&everything_but(&[(Key::SoundForBlind, "leave_out")]));
    let doc = rip.doc_with_map("Audio Description");
    assert_eq!((words(&doc)[1], &decision(&doc).decision.missing), (SKIPPED, &vec![]));
}

/// KP4-R8.
#[test]
fn a_file_that_does_not_match_the_listing_measures_nothing() {
    let rip = english("passes-other-file");
    rip.answers_in_agent_mode(&[]);
    rip.named("en", &[]);
    let path = rip.root().join("recs/made-up/all-tracks/mkvmerge.json");
    let ident = std::fs::read_to_string(&path).unwrap().replacen("AC-3", "Opus", 1);
    write(&path, ident);
    let passes = rip.fix_passes();
    let why = "the file's tracks do not match the disc's listing";
    let levels = LevelsEntry { due: false, why: why.to_string(), main: None, candidates: vec![] };
    let not_due = Entry { due: false, why: why.to_string() };
    let checksums = ChecksumsEntry { due: false, why: why.to_string(), only_for_menu: false };
    assert_eq!((&passes.levels, &passes.checksums, &passes.subtitles), (&levels, &checksums, &not_due));
    assert!(passes.menu_map.due);
    let doc = rip.doc();
    assert_eq!(words(&doc), [SKIPPED; 3]);
    // Nobody knows what the two subtitle tracks are, and the rules ask about that by themselves.
    assert_eq!(rip.reviews(), [ReviewReason::SubtitleAmbiguous, ReviewReason::VerifyFailed]);
    assert_eq!(unknown(&decision(&doc).decision), Vec::<&str>::new());
}

/// An answer about one track can leave another without a peer. Then that one is asked about in a second round.
#[test]
fn an_answer_about_one_commentary_brings_up_the_other() {
    let sound = [("spa", "DTS", 300), ("eng", "DD", 200), ("eng", "DD", 100)];
    let rip = Rip::new("passes-peer", &sound, &[], false);
    rip.answers(&everything_but(&[(Key::Commentaries, "leave_out")]));
    rip.named("es", &[]);
    rip.levels(1, &[(2, &TALK[0]), (3, &TALK[1])]);
    assert_eq!(rip.fix_passes().levels.candidates, [2, 3]);
    let first = rip.doc();
    let expected = [("2", Verdict::CommentaryCrossLanguage), ("3", Verdict::NoteCommentary)];
    assert_eq!(verdicts(&first), expected);
    assert_eq!(decision(&first).decision.reviews, [ReviewReason::CommentaryDetected]);

    rip.named("es", &[(2, AudioOverride::Commentary)]);
    let second = rip.doc();
    assert_eq!(title_passes(&rip.inputs()).unwrap().unwrap().levels.candidates, [3]);
    assert_eq!(verdicts(&second), [("3", Verdict::CommentaryCrossLanguage)]);
    assert_eq!((words(&second)[0], rip.reviews()), (RAN, vec![ReviewReason::CommentaryDetected]));
    rip.named("es", &[(2, AudioOverride::Commentary), (3, AudioOverride::Commentary)]);
    assert_eq!(rip.reviews(), []);
}

/// A problem report has neither the levels nor the text. The replay takes the recorded sections, and says the same.
#[test]
fn a_replay_says_the_same_of_the_passes() {
    let rip = english("passes-replay");
    rip.named("en", &[]);
    measured(&rip, &TALK[0]);
    for changes in [&EVERYTHING[..], &[]] {
        rip.answers(changes);
        let doc = rip.doc();
        let recorded = serde_json::to_value(&doc).unwrap();
        rip.remove("audio-levels-20ms-1-2-3");
        // As JSON, since a measure without a value is equal to no other.
        assert_eq!(serde_json::to_value(rip.replay(&recorded)).unwrap(), recorded);
        measured(&rip, &TALK[0]);
    }
}

/// The replay reads of the recorded sections what it would read of the files: the results of the passes that are due.
#[test]
fn a_replay_reads_the_results_of_due_passes_alone() {
    let rip = english("passes-replay-due");
    rip.named("en", &[]);
    measured(&rip, &TALK[0]);
    // Recorded with all that was measured, and with a reading of the subtitles.
    let mut recorded = serde_json::to_value(rip.doc()).unwrap();
    recorded["subtitles"] = json!({"reading": "made-up", "exit_code": 0, "orig_lang": null, "streams": [],
                                   "pairs": [], "text_sha1": {}});
    assert_eq!(serde_json::to_value(rip.replay(&recorded)).unwrap()["subtitles"], recorded["subtitles"]);

    rip.answers(&EVERYTHING);
    let doc = rip.replay(&recorded);
    let folder = "audio-levels-20ms-1-2-3".to_string();
    assert_eq!(doc.audio, [AudioEntry::Skipped { folder, skipped: FOR_THE_EVIDENCE.to_string() }]);
    assert_eq!(doc.subtitles, SubtitleEntry::Skipped { skipped: FOR_THE_EVIDENCE.to_string() });
    assert_eq!((words(&doc)[0], &doc.reviews), (FOR_THE_EVIDENCE, &vec![]));
    assert_eq!(decision(&doc).facts.verdict_streams, Vec::<u32>::new());
    assert_eq!(decision(&doc).decision.reviews, []);

    // The user has settled the second track, so the levels are due for the third alone.
    rip.answers(&everything_but(&[(Key::Commentaries, "leave_out")]));
    rip.named("en", &[(2, AudioOverride::Commentary)]);
    let doc = rip.replay(&recorded);
    assert_eq!((words(&doc)[0], verdicts(&doc)), (RAN, vec![("3", Verdict::Keep)]));
    assert_eq!((&doc.reviews, &decision(&doc).decision.reviews), (&vec![], &vec![]));
}

#[test]
fn the_facts_of_a_pass_that_is_not_due_are_left_out() {
    let rip = english("passes-facts");
    measured(&rip, &TALK[0]);
    let facts = rip.inputs().file;
    let entry = |due| Entry { due, why: "a reason".to_string() };
    let read = |checksums, subtitles| {
        let levels = LevelsEntry { due: true, why: "a reason".to_string(), main: Some(1), candidates: vec![2] };
        let checksums = ChecksumsEntry { due: checksums, why: "a reason".to_string(), only_for_menu: false };
        let [subtitles, menu_map] = [subtitles, true].map(entry);
        let now = PassesFile { levels, checksums, subtitles, menu_map, ..nothing_due("") };
        let facts = due_facts(facts.clone(), Some(&now));
        let there = |index: &Option<Vec<_>>| index.is_some();
        (!facts.level_md5.unwrap().is_empty(), facts.subs_index.as_ref().is_ok_and(there), facts.packets.len())
    };
    assert_eq!(read(true, true), (true, true, 2));
    assert_eq!(read(false, true), (false, true, 2));
    assert_eq!(read(true, false), (true, false, 0));
    let all = due_facts(facts.clone(), None);
    assert_eq!((all.level_md5, all.packets.len()), (facts.level_md5, 2));
}
