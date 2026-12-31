//! The stand-in scenarios of a whole-disc copy (phase 3 design part 14.1; plan Task 6): each answers the copy, the
//! scan of the copy and an extraction of a title, with the folders and lines the trial showed (T36-R2 to T36-R6,
//! T36-R17, T36-E9, T36-E10). The stand-in `makemkvcon` is run with the arguments the drivers build. Every run of the
//! freshly copied stand-in goes through `retry_busy` (Rulings R29.c3, R29.c4).
//!
//! And the stand-ins' answers about FFmpeg's copies and `ffprobe`'s packet lists, in every scenario (FM-R29).

mod common;

use common::TWO_DISCS;
use lazymkv_core::audio::pass::{ffmpeg_args, graph, parse_layouts, pass_streams};
use lazymkv_core::disc::StreamKind;
use lazymkv_core::ipc::OutputStream;
use lazymkv_core::recording::files::FfprobeStreams;
use lazymkv_core::recording::header::file_header;
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_core::tracks::layout::{Layout, OutputTrack};
use lazymkv_core::verify::VerifyReport;
use lazymkv_engine::testkit::{retry_busy, BusyRetry};
use lazymkv_platform::fakes::FakeHost;
use lazymkv_platform::StdProcessGuard;
use lazymkv_tools::ffmpeg::progress_args;
use lazymkv_tools::{
    backup_args, copy_counts, count_differences, evidence_args, final_args, header_args, layouts_args, packets_args,
    piece_args, piece_differences, pieces, probe_args, proxy_check_args, read_piece, rip_args, scan_args,
    streamhash_args, track_hash_args, CancelToken, Limits, MakemkvFlags, Piece, Side, Source, ToolCtx,
    TrackPair,
};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = std::env::consts::EXE_SUFFIX;
const BASE: [&str; 3] = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy"];

fn scenarios() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios")
}

/// The scenario folders `layers` laid over each other, in order (as the harness does), in the folder of tools.
fn lay(scratch: &Scratch, layers: &[&str]) -> PathBuf {
    let tools = scratch.0.join("tools");
    fs::create_dir_all(&tools).unwrap();
    for layer in layers {
        for entry in fs::read_dir(scenarios().join(layer)).unwrap_or_else(|e| panic!("scenario {layer}: {e}")) {
            let entry = entry.unwrap();
            fs::copy(entry.path(), tools.join(entry.file_name())).unwrap();
        }
    }
    tools
}

/// A stand-in `makemkvcon64` over `lay`'s folder.
fn stand_in(scratch: &Scratch, layers: &[&str]) -> PathBuf {
    let tools = lay(scratch, layers);
    let program = tools.join(format!("makemkvcon64{EXE}"));
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &program).unwrap();
    program
}

/// A stand-in `ffprobe` over `lay`'s folder.
fn stand_in_ffprobe(scratch: &Scratch, layers: &[&str]) -> PathBuf {
    let program = lay(scratch, layers).join(format!("ffprobe{EXE}"));
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &program).unwrap();
    program
}

fn flags(scratch: &Scratch) -> MakemkvFlags {
    MakemkvFlags { minlength_s: 120, cache_mb: 1024, profile: scratch.0.join("job.mmcp.xml"), debug: false }
}

/// What a run printed and how it ended.
struct Ran {
    code: i32,
    lines: Vec<String>,
}

impl Ran {
    fn holds(&self, prefix: &str) -> bool {
        self.lines.iter().any(|line| line.starts_with(prefix))
    }

    /// The source file names of the `MSG:3307` lines, in order.
    fn added(&self) -> Vec<String> {
        let added = self.lines.iter().filter(|line| line.starts_with("MSG:3307,"));
        added.map(|line| line.split('"').nth(1).unwrap().split(' ').nth(1).unwrap().to_string()).collect()
    }
}

fn run(program: &Path, args: &[String]) -> Ran {
    let output = retry_busy(|| Command::new(program).args(args).output()).unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    Ran { code: output.status.code().unwrap(), lines: text.lines().map(String::from).collect() }
}

/// What one scenario does, run by run.
struct Case {
    layers: Vec<&'static str>,
    /// The copy's exit code, its last message, and whether it left the copy's tree.
    copy: (i32, &'static str, bool),
    /// The copy's scan's exit code and the source file names it lists, in title order; none when it prints no 5011.
    scan: (i32, Vec<&'static str>),
    /// For each title key: its number in the copy's scan, the source file its extraction names first and last of the
    /// 3307 lines, and the file it creates. Empty when the scenario does not answer extractions differently.
    extract: Vec<(&'static str, u32, Vec<&'static str>, &'static str)>,
}

fn layers(variant: &'static str) -> Vec<&'static str> {
    let mut all = BASE.to_vec();
    if variant != "movie-direct-copy" {
        all.push(variant);
    }
    all
}

/// The stack of `movie-direct-copy-two-subs` (Task 13): movie-direct-two-subs under the copy plan, for its answers to
/// the subtitle evidence, and the variant over the copy, with the two subtitle streams in both scans.
const TWO_SUBS: [&str; 5] = [
    "movie-direct",
    "movie-direct-two-subs",
    "movie-direct-copy-plan",
    "movie-direct-copy",
    "movie-direct-copy-two-subs",
];

fn normal_extracts() -> Vec<(&'static str, u32, Vec<&'static str>, &'static str)> {
    let names = vec!["00800.mpls", "00801.mpls"];
    vec![("t00-00800", 0, names.clone(), "title_t00.mkv"), ("t01-00801", 1, names, "title_t01.mkv")]
}

fn cases() -> Vec<Case> {
    let normal = vec!["00800.mpls", "00801.mpls"];
    let twin = vec!["00802.mpls", "00801.mpls"];
    let reordered = vec!["00801.mpls", "00800.mpls"];
    vec![
        Case {
            layers: layers("movie-direct-copy"),
            copy: (0, "MSG:5070", true),
            scan: (0, normal.clone()),
            extract: normal_extracts(),
        },
        Case {
            layers: layers("movie-direct-copy-hash"),
            copy: (0, "MSG:5079", true),
            scan: (0, normal.clone()),
            extract: normal_extracts(),
        },
        Case {
            layers: layers("movie-direct-copy-scan-crash"),
            copy: (0, "MSG:5070", true),
            scan: (17, vec![]),
            extract: vec![],
        },
        Case {
            layers: layers("movie-direct-copy-reordered"),
            copy: (0, "MSG:5070", true),
            scan: (0, reordered.clone()),
            extract: vec![
                ("t00-00800", 1, reordered.clone(), "title_t01.mkv"),
                ("t01-00801", 0, reordered, "title_t00.mkv"),
            ],
        },
        Case {
            layers: layers("movie-direct-copy-read-errors"),
            copy: (1, "MSG:5069", false),
            scan: (0, normal),
            extract: normal_extracts(),
        },
        Case {
            layers: TWO_SUBS.to_vec(),
            copy: (0, "MSG:5070", true),
            scan: (0, vec!["00800.mpls", "00801.mpls"]),
            extract: normal_extracts(),
        },
        Case {
            layers: layers("movie-direct-copy-twin"),
            copy: (0, "MSG:5070", true),
            scan: (0, twin.clone()),
            extract: vec![("t00-00800", 0, twin.clone(), "title_t00.mkv"), ("t01-00801", 1, twin, "title_t01.mkv")],
        },
    ]
}

#[test]
fn every_copy_scenario_answers_its_three_runs() {
    for case in cases() {
        let name = *case.layers.last().unwrap();
        let scratch = Scratch::new("copy-scenarios");
        let program = stand_in(&scratch, &case.layers);
        let flags = flags(&scratch);
        let copy = scratch.0.join("staging/j-1/backup");

        // The copy: its own arguments, ending as the scenario says, with the tree of a copy that worked.
        let ran = run(&program, &backup_args(&flags, 0, &copy));
        let (code, last, tree) = case.copy;
        let all = ran.lines.iter().filter(|line| line.starts_with("MSG:"));
        let messages: Vec<&str> = all.map(|line| line.split(',').next().unwrap()).collect();
        // T36-E15: a copy that ends with MSG:5070 prints one MSG:5081 line after it; the others print none.
        let expected: Vec<&str> = if last == "MSG:5070" { vec!["MSG:5070", "MSG:5081"] } else { vec![last] };
        assert_eq!(ran.code, code, "{name}: the copy's exit code");
        assert_eq!(messages[messages.len() - expected.len()..], expected[..], "{name}: the copy's last messages");
        assert_eq!(messages.iter().filter(|m| **m == "MSG:5081").count(), expected.len() - 1, "{name}: 5081");
        for file in ["BDMV/index.bdmv", "BDMV/STREAM/00001.m2ts", "BDMV/STREAM/00002.m2ts"] {
            assert_eq!(copy.join(file).is_file(), tree, "{name}: {file} of the copy");
        }
        if code == 1 {
            assert!(ran.holds("MSG:2003,"), "{name}: the copy prints read errors");
        }

        // The copy's scan: `file:<folder>`, listing the titles under the copy's names, with no volume name.
        let ran = run(&program, &scan_args(&flags, Source::Copy(&copy)));
        let (code, names) = &case.scan;
        assert_eq!(ran.code, *code, "{name}: the scan's exit code");
        assert!(!ran.holds("CINFO:32,"), "{name}: a copy's scan has no volume name");
        if names.is_empty() {
            assert!(!ran.holds("MSG:5011,") && !ran.holds("TCOUNT:"), "{name}: a crashed scan ends early");
            assert!(ran.lines.len() < 10, "{name}: {:?}", ran.lines);
        } else {
            assert_eq!(&ran.added(), names, "{name}: the copy's scan's titles");
            assert!(ran.holds("MSG:5011,") && ran.holds("TCOUNT:2"), "{name}: the scan lists two titles");
        }

        // An extraction of each title: the scan's lines of the copy first, then the saving, as F4 showed.
        for (key, index, names, file) in &case.extract {
            let dir = scratch.0.join("staging/j-1/extract").join(key);
            let ran = run(&program, &rip_args(&flags, Source::Copy(&copy), *index, &dir));
            assert_eq!(ran.code, 0, "{name}: extraction of {key}");
            assert_eq!(&ran.added(), names, "{name}: extraction of {key} names the copy's titles");
            let at = |prefix: &str| ran.lines.iter().position(|line| line.starts_with(prefix)).unwrap();
            let order = ["MSG:3307,", "MSG:5011,", "MSG:5015,", "PRGV:", "MSG:5005,", "MSG:5036,"].map(at);
            assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{name}: {key}: the order of F4: {order:?}");
            assert!(dir.join(file).is_file(), "{name}: extraction of {key} creates {file}");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "{name}: extraction of {key} creates one file");
        }
    }
}

/// The identification of an extracted file is answered for both titles' files, in every scenario of a copy.
#[test]
fn the_extracted_files_are_identified() {
    let scratch = Scratch::new("copy-ident");
    let ffprobe = stand_in_ffprobe(&scratch, &BASE);
    for file in ["title_t00.mkv", "title_t01.mkv"] {
        let ran = run(&ffprobe, &header_args(Path::new(&format!("extract/t00-00800/{file}"))));
        assert_eq!(ran.code, 0, "{file}");
        assert!(file_header(ran.lines.join("\n").as_bytes()).is_ok(), "{file}: {:?}", ran.lines);
    }
}

/// `-copy-moved` (T36-R17, the index guard of an extraction): the copy's first scan lists the film as title 0, but
/// the film's first extraction names another file under 0 and creates nothing; the copy's second scan lists the film
/// as title 1, and the film's second extraction names it under 1 and creates the copy's `title_t01.mkv`.
#[test]
fn the_moved_copy_lists_the_film_elsewhere_at_its_second_scan_and_extraction() {
    let scratch = Scratch::new("copy-moved");
    let program = stand_in(&scratch, &layers("movie-direct-copy-moved"));
    let flags = flags(&scratch);
    let copy = scratch.0.join("staging/j-1/backup");
    let ran = run(&program, &backup_args(&flags, 0, &copy));
    assert_eq!(ran.code, 0);
    assert!(ran.holds("MSG:5070,") && copy.join("BDMV/index.bdmv").is_file(), "{:?}", ran.lines);
    let moved = ["00801.mpls", "00800.mpls"];
    let ran = run(&program, &scan_args(&flags, Source::Copy(&copy)));
    assert_eq!(ran.added(), ["00800.mpls", "00801.mpls"], "the first scan of the copy");
    let film = scratch.0.join("staging/j-1/extract/t00-00800");
    let ran = run(&program, &rip_args(&flags, Source::Copy(&copy), 0, &film));
    assert_eq!(ran.added(), moved, "the first extraction names another file under 0");
    assert!(!film.exists() || fs::read_dir(&film).unwrap().count() == 0, "the first extraction creates nothing");
    let ran = run(&program, &scan_args(&flags, Source::Copy(&copy)));
    assert_eq!(ran.added(), moved, "the second scan of the copy");
    assert!(ran.holds("MSG:5011,") && ran.holds("TCOUNT:2"), "{:?}", ran.lines);
    let ran = run(&program, &rip_args(&flags, Source::Copy(&copy), 1, &film));
    assert_eq!((ran.code, ran.added()), (0, moved.map(String::from).to_vec()));
    assert!(ran.holds("MSG:5036,"), "{:?}", ran.lines);
    assert!(film.join("title_t01.mkv").is_file());
    assert_eq!(fs::read_dir(&film).unwrap().count(), 1);
    let cut = scratch.0.join("staging/j-1/extract/t01-00801");
    let ran = run(&program, &rip_args(&flags, Source::Copy(&copy), 0, &cut));
    assert_eq!(ran.added(), moved);
    assert!(cut.join("title_t00.mkv").is_file());
}

/// `-copy-hang`: the copy stops printing after its tenth line and sleeps until it is killed.
#[test]
fn the_hanging_copy_stops_printing_after_its_tenth_line() {
    let scratch = Scratch::new("copy-hang");
    let program = stand_in(&scratch, &layers("movie-direct-copy-hang"));
    let copy = scratch.0.join("staging/j-1/backup");
    let args = backup_args(&flags(&scratch), 0, &copy);
    let mut child = retry_busy(|| Command::new(&program).args(&args).stdout(Stdio::piped()).spawn()).unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut lines = Vec::new();
    for _ in 0..10 {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0, "the copy ended early: {lines:?}");
        lines.push(line);
    }
    // The stand-in sleeps until it is killed: it is still running, and what it printed after the tenth line is nothing.
    assert!(child.try_wait().unwrap().is_none(), "the copy ended on its own: {lines:?}");
    child.kill().unwrap();
    child.wait().unwrap();
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut reader, &mut rest).unwrap();
    assert_eq!(rest, "", "the copy printed after its tenth line");
    assert!(lines.iter().all(|line| !line.starts_with("MSG:5070")), "{lines:?}");
}

/// `movie-direct-no-title`: the disc's scan ends with 5011 and `TCOUNT:0`, and lists no title.
#[test]
fn a_disc_with_no_title_scans_to_a_count_of_zero() {
    let scratch = Scratch::new("copy-no-title");
    let program = stand_in(&scratch, &["movie-direct", "movie-direct-no-title"]);
    let ran = run(&program, &scan_args(&flags(&scratch), Source::Disc(0)));
    assert_eq!(ran.code, 0);
    assert!(ran.holds("MSG:5011,") && ran.holds("TCOUNT:0"), "{:?}", ran.lines);
    assert!(ran.added().is_empty() && !ran.holds("TINFO:"), "{:?}", ran.lines);
}

/// `movie-direct-copy-two-subs`: the disc's scan and the copy's scan both list the film's two English subtitle streams
/// (2 and 3) and none on the second title, and the film's extracted file is identified with both.
#[test]
fn the_two_subs_copy_lists_two_english_subtitle_streams_in_both_scans() {
    let scratch = Scratch::new("copy-two-subs");
    let program = stand_in(&scratch, &TWO_SUBS);
    let flags = flags(&scratch);
    let copy = scratch.0.join("staging/j-1/backup");
    assert_eq!(run(&program, &backup_args(&flags, 0, &copy)).code, 0);
    let subtitles = |ran: &Ran| {
        let found = ran.lines.iter().filter(|line| line.starts_with("SINFO:") && line.ends_with(",6203,\"Subtitles\""));
        found.map(|line| line.split(',').take(2).collect::<Vec<_>>().join(",")).collect::<Vec<String>>()
    };
    let english = |ran: &Ran| {
        let found = ran.lines.iter().filter(|line| line.starts_with("SINFO:0,") && line.contains(",3,0,\"eng\""));
        found.count()
    };
    for source in [Source::Disc(0), Source::Copy(&copy)] {
        let ran = run(&program, &scan_args(&flags, source));
        assert_eq!(ran.code, 0);
        assert_eq!(subtitles(&ran), ["SINFO:0,2", "SINFO:0,3"], "{:?}", ran.lines);
        assert_eq!(english(&ran), 3, "the audio and both subtitle streams are English: {:?}", ran.lines);
    }
    let ffprobe = stand_in_ffprobe(&scratch, &TWO_SUBS);
    let ran = run(&ffprobe, &header_args(Path::new("extract/t00-00800/title_t00.mkv")));
    let header = file_header(ran.lines.join("\n").as_bytes()).unwrap();
    let subtitles = header.tracks.iter().filter(|track| track.r#type == "subtitles").count();
    assert_eq!(subtitles, 2, "{:?}", ran.lines);
}

/// Every header that a scenario gives is one that lazymkv reads: the finished file's, the rip's, and those of files of
/// the library.
#[test]
fn every_header_of_the_stand_ins_is_read() {
    let mut headers = 0;
    for scenario in scenario_names() {
        for entry in fs::read_dir(scenarios().join(&scenario)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if !(name.starts_with("header") && name.ends_with(".json")) {
                continue;
            }
            let bytes = fs::read(scenarios().join(&scenario).join(&name)).unwrap();
            assert!(file_header(&bytes).is_ok(), "{scenario}/{name}: {:?}", file_header(&bytes));
            headers += 1;
        }
    }
    assert_eq!(headers, 64, "headers in the scenarios");
}

// ---- FFmpeg's copies and ffprobe's packet lists (FM-R29) ----

fn scenario_names() -> Vec<String> {
    let entries = fs::read_dir(scenarios()).unwrap();
    let mut names: Vec<String> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// Stacks of the engine tests that mix the answer files of two scenarios in a way no `stack_of` does. Each stands
/// written out in its test too.
const MIXED: [&[&str]; 5] = [
    &["movie-direct", "movie-direct-two-audio", "movie-direct-two-audio-commentary"],
    &["movie-direct", "movie-direct-two-audio", "movie-direct-rivals"],
    &["movie-direct", "movie-direct-two-audio-alike", "movie-direct-ffmpeg-error"],
    &["movie-direct", "movie-direct-two-audio-alike", "movie-direct-ffmpeg-silent"],
    &["movie-direct", "movie-direct-two-audio-alike", "movie-direct-remux-error"],
];

/// The stacks the answers are checked over: one for each scenario (`stack_of`), those of `MIXED`, and `TWO_SUBS`
/// without its last folder, where the copy's answers stand over those of the two subtitle tracks.
///
/// These are not all the stacks of the tests, many of which stand only in an engine test. A folder without answers of
/// `ffmpeg` or `ffprobe` (a scan, a rip, the lookups) may also lie elsewhere in a test than here. A new
/// test that lays two answering folders in a new way has to add its stack.
fn stacks() -> Vec<Vec<String>> {
    let names = scenario_names();
    let each = names.iter().map(|name| stack_of(name));
    let more = MIXED.into_iter().map(<[&str]>::to_vec).chain([TWO_SUBS[..4].to_vec()]);
    each.chain(more).map(|layers| layers.into_iter().map(String::from).collect()).collect()
}

/// `stacks`, each laid into a scratch folder of its own, with its name for the messages.
fn laid(tag: &str) -> impl Iterator<Item = (String, Scratch, PathBuf)> + '_ {
    stacks().into_iter().map(move |layers| {
        let scratch = Scratch::new(tag);
        let tools = lay(&scratch, &layers.iter().map(String::as_str).collect::<Vec<_>>());
        (layers.join(" + "), scratch, tools)
    })
}

/// The folders under the scenario `name`, and `name` on top: as `cases`, `TWO_SUBS` and `TWO_DISCS` list them, and by
/// the name for the rest, which lies over `movie-direct`.
fn stack_of(name: &str) -> Vec<&str> {
    let listed = cases().into_iter().map(|case| case.layers).chain([TWO_SUBS.to_vec(), TWO_DISCS.to_vec()]);
    for layers in listed {
        if let Some(at) = layers.iter().position(|layer| *layer == name) {
            return layers[..=at].to_vec();
        }
    }
    let under: &[&str] = match name {
        "movie-direct" => return vec!["movie-direct"],
        "movie-extras-copy" | "movie-extras-twice" => &["movie-extras"],
        "movie-direct-rivals-longer" => &["movie-direct-rivals"],
        "tv-copy" | "tv-copy-dvd" => &["tv-copy-plan"],
        "tv-direct-unmapped-extra" => &["tv-direct-unmapped"],
        "tv-extras" => &["tv-mapped-season"],
        "tv-unknown-feature-d2" => &["tv-mapped-season", "tv-unknown-season", "tv-unknown-feature"],
        "movie-direct-two-subs-cap-2s" => &["movie-direct-two-subs", "movie-direct-two-subs-cap"],
        "tv-unreadable" => &["tv-mapped-season", "tv-mapped-season-d2"],
        // Its film is ripped from the disc.
        "movie-direct-copy-differs" => &[],
        _ if name.starts_with("movie-direct-two-subs-") => &["movie-direct-two-subs"],
        _ if name.starts_with("movie-direct-copy") => &BASE[1..],
        _ if name.starts_with("tv-mapped-") => &["tv-mapped-season"],
        _ if name.starts_with("tv-un") => &TWO_DISCS[1..4],
        _ => &[],
    };
    [&["movie-direct"][..], under, &[name]].concat()
}

/// The answers of one answer file of the laid folder; none when there is no such file.
fn answers(tools: &Path, file: &str) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(tools.join(file)) else { return Vec::new() };
    let parsed: Value = serde_json::from_str(&text).unwrap_or_else(|error| panic!("{file}: {error}"));
    parsed["responses"].as_array().unwrap().clone()
}

/// The answers that a run with `args` fits, in their order, as the stand-in matches them.
fn fitting<'a>(answers: &'a [Value], args: &[String]) -> Vec<&'a Value> {
    let fits = |answer: &&Value| {
        let needles = answer["args_contain"].as_array().unwrap().iter().map(|needle| needle.as_str().unwrap());
        needles.into_iter().all(|needle| args.iter().any(|arg| arg.contains(needle)))
    };
    answers.iter().filter(fits).collect()
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| word.to_string()).collect()
}

/// The paths of a job's files, as the engine names them as far as the answers ask: by the title's key.
struct Files {
    root: PathBuf,
    /// The title keys that the answers name, or a film's two.
    keys: Vec<String>,
}

impl Files {
    fn new(root: &Path, answers: &[Value]) -> Files {
        let needles = answers.iter().flat_map(|answer| answer["args_contain"].as_array().unwrap());
        let key = |needle: &str| {
            let key = needle.split('.').next().unwrap_or_default();
            let shaped = key.len() == 9 && key.starts_with('t') && key.as_bytes()[3] == b'-';
            shaped.then(|| key.to_string())
        };
        let found: BTreeSet<String> = needles.filter_map(|needle| key(needle.as_str().unwrap())).collect();
        let mut keys: Vec<String> = found.into_iter().collect();
        if keys.is_empty() {
            keys = words(&["t00-00800", "t01-00801"]);
        }
        Files { root: root.to_path_buf(), keys }
    }

    fn raw(&self, key: &str) -> PathBuf {
        self.root.join("staging").join(key).join(format!("title_t{}.mkv", &key[1..3]))
    }

    fn partial(&self, key: &str) -> PathBuf {
        self.root.join("library").join(format!("j-1-{key}.mkv.partial"))
    }

    fn subtitles(&self, key: &str) -> PathBuf {
        self.root.join("work").join(format!("j-1-{key}")).join("evidence.mks")
    }

    /// The files whose headers `answers` give: rips, finished files and files of the library.
    fn identified(&self, answers: &[Value]) -> Vec<PathBuf> {
        let mut files = BTreeSet::new();
        for answer in answers.iter().filter(|answer| answer["args_contain"][0] == "stream_disposition") {
            let needle = answer["args_contain"][1].as_str().unwrap();
            let of_a_title = answer["args_contain"][2] == ".partial";
            match needle.strip_prefix("title_t") {
                Some(rest) => {
                    files.insert(self.root.join("staging").join("t").join(format!("title_t{rest}")));
                }
                None if needle == ".partial" => files.extend(self.keys.iter().map(|key| self.partial(key))),
                None if of_a_title || needle.ends_with(".partial") => {
                    files.insert(self.partial(needle.split('.').next().unwrap()));
                }
                None => {
                    files.insert(self.root.join("library").join(needle));
                }
            }
        }
        files.into_iter().collect()
    }

    /// The final copy of `key` with `ffmpeg`: a picture alone.
    fn copy(&self, key: &str) -> Vec<String> {
        let video = OutputTrack {
            stream: 0, kind: StreamKind::Video, language: None, name: None, default: true, forced: false,
            hearing_impaired: false, original: false, commentary: false, visual_impaired: false,
        };
        let layout = Layout { tracks: vec![video], chapters_kept: true };
        let staged = VerifyReport {
            duration_ok: true, expected_seconds: 7150.0, file_seconds: 7150.0, chapters_ok: true, scan_chapters: 12,
            file_chapters: 12, tracks_ok: true, pairs: vec![(0, Some(0))], extra_tracks: vec![],
            unknown_removed: vec![], mismatches: vec![], unchecked: vec![], read_errors: vec![], ok: true,
        };
        let header = file_header(&fs::read(scenarios().join("movie-direct/header-raw.json")).unwrap()).unwrap();
        final_args(&self.partial(key), &layout, &staged, &header, &self.raw(key)).unwrap()
    }
}

/// The level pass of `movie-direct`'s film, with the arguments the engine builds for it.
fn level_pass(raw: &Path) -> Vec<String> {
    let film = scenarios().join("movie-direct");
    let probed = fs::read(film.join("ffprobe-streams.json")).unwrap();
    let probed: FfprobeStreams = serde_json::from_slice(&probed).unwrap();
    let layouts = parse_layouts(&fs::read_to_string(film.join("ffmpeg-layouts.txt")).unwrap()).unwrap();
    let graph = graph(&pass_streams(&probed.streams), 1, &[], &layouts, true, 0);
    [progress_args(), ffmpeg_args(&raw.display().to_string(), &graph, true, Some("audio-proxy.mka.partial"))].concat()
}

/// The headers that two answers fit, by the scenario and the file. The rip of the first is made twice, and the second
/// is another file. For the others the answer for this title stands before the one for every finished file.
const HEADERS_TWICE: [(&str, &str); 5] = [
    ("movie-direct-rerip", "title_t00.mkv"),
    ("movie-direct-rivals-longer", "j-1-t01-00801.mkv.partial"),
    ("movie-direct-three-alike", "j-1-t00-00800.mkv.partial"),
    ("movie-direct-three-alike", "j-1-t01-00801.mkv.partial"),
    ("tv-direct-unmapped-extra", "j-1-t03-00803.mkv.partial"),
];

/// FM-R29: in every scenario, laid as the tests lay it, no run of `ffmpeg` and `ffprobe` fits an answer of both of the
/// two answer files. A header is answered once, but for `HEADERS_TWICE`; a copy once; a piece's packets once.
/// One scenario is the exception on purpose: in `movie-direct-copy-differs` the first piece listed from the finished
/// file differs from the rip's, and every later one is equal.
#[test]
fn no_run_fits_two_answers() {
    let (mut twice, mut compared) = (BTreeSet::new(), 0);
    for (name, scratch, tools) in laid("copy-answers") {
        let [ffmpeg, ffmpeg_files, ffprobe, ffprobe_files] =
            ["ffmpeg.json", "ffmpeg-files.json", "ffprobe.json", "ffprobe-files.json"].map(|f| answers(&tools, f));
        let files = Files::new(&scratch.0, &[&ffmpeg_files[..], &ffprobe_files[..]].concat());
        // How many answers of each file a run fits.
        let count = |all: &[Value], args: &[String]| fitting(all, args).len();

        for file in files.identified(&ffprobe_files) {
            let args = header_args(&file);
            let now = (count(&ffprobe_files, &args), count(&ffprobe, &args));
            let top = name.rsplit(" + ").next().unwrap();
            let known = HEADERS_TWICE.into_iter().find(|(scenario, of)| *scenario == top && file.ends_with(of));
            twice.extend(known);
            assert_eq!(now, (if known.is_some() { 2 } else { 1 }, 0), "{name}: header of {}", file.display());
        }
        for key in &files.keys {
            for args in [files.copy(key), evidence_args(&files.subtitles(key), &[3], &files.raw(key))] {
                let now = (count(&ffmpeg_files, &args), count(&ffmpeg, &args));
                assert_eq!(now, (1, 0), "{name}: {args:?}");
            }
            for file in [files.raw(key), files.partial(key)] {
                for piece in [Piece::Whole, Piece::Start, Piece::Middle, Piece::End] {
                    let args = piece_args(&file, piece, 7150);
                    let now = (count(&ffprobe_files, &args), count(&ffprobe, &args));
                    let differs = name.ends_with("movie-direct-copy-differs") && file == files.partial(key);
                    let fits = if differs { 2 } else { 1 };
                    assert_eq!(now, (fits, 0), "{name}: {args:?}");
                }
            }
            // The checksums that tell which extras repeat.
            let args = track_hash_args(&files.raw(key), &[0, 1, 2, 3, 4, 5]);
            assert_eq!(count(&ffmpeg_files, &args), 0, "{name}: ffmpeg {args:?}");
            assert!(count(&ffmpeg, &args) <= 1, "{name}: ffmpeg {args:?}");
            compared += count(&ffmpeg, &args);
        }

        // The other runs. A clip is measured twice, with two answers in turn.
        let raw = files.raw("t00-00800");
        let filter = level_pass(&raw);
        for (args, most) in [
            (filter, 2),
            (streamhash_args(&raw, "streamhash.txt"), 1),
            (layouts_args(), 1),
            (words(&["-version"]), 1),
        ] {
            assert_eq!(count(&ffmpeg_files, &args), 0, "{name}: ffmpeg {args:?}");
            assert!(count(&ffmpeg, &args) <= most, "{name}: ffmpeg {args:?}");
        }
        for args in [
            probe_args(&raw),
            packets_args(0, &files.subtitles("t00-00800")),
            proxy_check_args("audio-proxy.mka.partial"),
            words(&["-version"]),
        ] {
            assert_eq!(count(&ffprobe_files, &args), 0, "{name}: ffprobe {args:?}");
            assert!(count(&ffprobe, &args) <= 1, "{name}: ffprobe {args:?}");
        }
    }
    assert_eq!(twice.len(), HEADERS_TWICE.len(), "{twice:?}");
    assert_eq!(compared, 2, "rips whose checksums are answered: the two of `movie-extras-twice`");
}

/// Each copy of a scenario ends with 0 or 1, a hanging one has made its file before it hangs, and every file that its
/// answer names is there.
#[test]
fn the_copies_answers_are_whole() {
    for (name, scratch, tools) in laid("copy-said") {
        let answered = answers(&tools, "ffmpeg-files.json");
        let files = Files::new(&scratch.0, &answered);
        for key in &files.keys {
            for args in [files.copy(key), evidence_args(&files.subtitles(key), &[3], &files.raw(key))] {
                let answer = fitting(&answered, &args).first().copied();
                let answer = answer.unwrap_or_else(|| panic!("{name}: no answer for {args:?}"));
                let shown = format!("{name}: {answer}");
                assert!((0..=1).contains(&answer["exit_code"].as_i64().unwrap_or(0)), "{shown}");
                let made: Vec<Value> = ["creates_first", "creates"].into_iter()
                    .filter_map(|list| answer[list].as_array()).flatten()
                    .map(|create| create["copy_from"].clone()).collect();
                if !answer["hang_after_line"].is_null() {
                    assert!(!answer["creates_first"].as_array().map_or(true, Vec::is_empty), "{shown}: creates_first");
                    assert_eq!(answer["creates"], Value::Null, "{shown}: the file is there before the run hangs");
                }
                let named = [&answer["stdout"], &answer["stderr"]].into_iter().cloned().chain(made);
                for file in named.filter_map(|file| file.as_str().map(String::from)) {
                    assert!(tools.join(&file).is_file(), "{shown}: {file}");
                }
            }
        }
    }
}

/// The headers of finished files that are like no rip of their scenario: the first is longer than its rip on purpose,
/// and the others are never asked for, since their title is never copied. Two rips fail their own check, and the last
/// title is missing in the whole-disc copy.
const LIKE_NO_RIP: [(&str, &str); 4] = [
    ("movie-direct-partial-long", "header-partial.json"),
    ("movie-direct-ident-error", "header-partial.json"),
    ("movie-direct-verify-twice", "header-partial.json"),
    ("movie-extras-copy", "header-partial-02.json"),
];

/// A finished file is a copy of a rip: its header has the length and the chapters of one of the scenario's rips, and no
/// codec that this rip lacks. Which rip that is stands in no answer, since a copied disc lists its titles anew, and
/// which tracks are kept is the decision's, so the tests of the engine hold these two.
#[test]
fn a_finished_files_header_has_the_facts_of_a_rip() {
    let (mut held, mut unlike) = (0, BTreeSet::new());
    for (name, _scratch, tools) in laid("copy-headers") {
        let headers = |of_a_rip: bool| {
            let mut found = Vec::new();
            for answer in answers(&tools, "ffprobe-files.json") {
                let needles = answer["args_contain"].as_array().unwrap();
                let has = |text: &str| needles.iter().any(|needle| needle.as_str().unwrap().contains(text));
                if !has("stream_disposition") || !has(if of_a_rip { "title_t" } else { ".partial" }) {
                    continue;
                }
                let file = answer["stdout"].as_str().unwrap_or_else(|| panic!("{name}: no header: {answer}"));
                // A header that fails holds nothing.
                let Ok(header) = file_header(&fs::read(tools.join(file)).unwrap()) else { continue };
                let seconds = header.container.properties.duration / 1_000_000_000;
                let chapters: Vec<_> = header.chapters.iter().map(|edition| edition.num_entries).collect();
                let codecs: BTreeSet<String> = header.tracks.into_iter().map(|track| track.codec).collect();
                found.push((file.to_string(), (seconds, chapters), codecs));
            }
            found
        };
        let rips = headers(true);
        for (file, facts, codecs) in headers(false) {
            let of = |(_, rips, all): &(String, _, BTreeSet<String>)| *rips == facts && codecs.is_subset(all);
            let top = name.rsplit(" + ").next().unwrap();
            let known = LIKE_NO_RIP.into_iter().find(|exception| *exception == (top, file.as_str()));
            unlike.extend(known);
            assert_eq!(rips.iter().any(of), known.is_none(), "{name}: {file}: {facts:?}, {codecs:?}: {rips:?}");
            held += 1;
        }
    }
    assert_eq!(unlike.len(), LIKE_NO_RIP.len(), "{unlike:?}");
    assert!(held > 100, "{held} headers of finished files");
}

/// The stand-in `ffmpeg` with a copy's own arguments: it prints its progress and its report and makes the file, and a
/// hanging one has made the file, prints no progress and ends only when it is killed.
#[test]
fn the_stand_in_ffmpeg_makes_the_file_and_reports() {
    let runs = [
        ("movie-direct", false, false),
        ("movie-direct-remux-hang", false, true),
        ("movie-direct-two-subs-extract-hang", true, true),
    ];
    for (name, subtitles, hangs) in runs {
        let scratch = Scratch::new("copy-runs");
        let tools = lay(&scratch, &stack_of(name));
        let program = tools.join(format!("ffmpeg{EXE}"));
        fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &program).unwrap();
        let files = Files::new(&scratch.0, &[]);
        let key = "t00-00800";
        let (args, made) = if subtitles {
            let made = files.subtitles(key);
            (evidence_args(&made, &[3], &files.raw(key)), made)
        } else {
            (files.copy(key), files.partial(key))
        };
        fs::create_dir_all(made.parent().unwrap()).unwrap();
        let spawned = || Command::new(&program).args(&args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        let mut child = retry_busy(spawned).unwrap();
        if hangs {
            let deadline = Instant::now() + common::WAIT;
            while !made.is_file() {
                assert!(Instant::now() < deadline, "{name}: no file while the run goes on");
                std::thread::sleep(Duration::from_millis(10));
            }
            // A run that was about to end would have ended by now.
            std::thread::sleep(Duration::from_millis(500));
            assert!(child.try_wait().unwrap().is_none(), "{name}: the copy ended on its own");
            child.kill().unwrap();
        }
        let output = child.wait_with_output().unwrap();
        let said = String::from_utf8(output.stdout).unwrap();
        if hangs {
            assert_eq!(said, "", "{name}");
            continue;
        }
        assert_eq!(output.status.code(), Some(0), "{name}");
        assert!(said.lines().any(|line| lazymkv_tools::copied_bytes(line).is_some_and(|b| b > 0)), "{name}: {said}");
        let counts = copy_counts(&String::from_utf8(output.stderr).unwrap());
        assert_eq!((counts.read.len(), counts.written.len()), (6, 6), "{name}");
        assert!(made.is_file(), "{name}");
    }
}

/// FM-R9: each subtitle listing holds as many packets as FFmpeg reports it wrote. So the report of a stand-in's
/// subtitle copy says of each of its two tracks what the listing of the same scenario holds.
#[test]
fn the_subtitle_copys_report_counts_the_listings_packets() {
    let mut listed = 0;
    for (name, scratch, tools) in laid("copy-listed") {
        let (copies, listings) = (answers(&tools, "ffmpeg-files.json"), answers(&tools, "ffprobe.json"));
        let files = Files::new(&scratch.0, &[]);
        let key = "t00-00800";
        let args = evidence_args(&files.subtitles(key), &[2, 3], &files.raw(key));
        // A run that fails says why instead of what it copied.
        for answer in fitting(&copies, &args).into_iter().filter(|answer| answer["stderr"] != "copy-error.txt") {
            let file = answer["stderr"].as_str().unwrap_or_else(|| panic!("{name}: no report: {answer}"));
            let counts = copy_counts(&fs::read_to_string(tools.join(file)).unwrap());
            assert_eq!(counts.written.keys().copied().collect::<Vec<_>>(), [0, 1], "{name}: {file}");
            for stream in 0..2 {
                let listing = packets_args(stream, &files.subtitles(key));
                let Some(listing) = fitting(&listings, &listing).first().copied() else { continue };
                let text = fs::read(tools.join(listing["stdout"].as_str().unwrap())).unwrap();
                let text: Value = serde_json::from_slice(&text).unwrap();
                let packets = text["packets"].as_array().unwrap().len() as u64;
                assert_eq!(counts.written[&(stream as u32)].packets, packets, "{name}: {file}, s:{stream}");
                listed += 1;
            }
        }
    }
    assert!(listed > 10, "{listed} listings compared");
}

/// The one scenario whose tracks differ in bytes alone, so its report follows the finished file's tracks by the rip's,
/// as its `header-partial.json` lists them.
const NUMBERED: (&str, [u32; 3]) = ("movie-direct-marked-first", [0, 2, 3]);

/// The one scenario whose rips hold a sound more than once. Its extras have numbers and reports of their own
/// (`the_reports_of_extras_with_copies_agree_with_the_headers`).
const TWICE: &str = "movie-extras-twice";

/// FM-R16: the report that a copy of a scenario prints agrees with the numbers in the headers of its rips. But for
/// `NUMBERED` its six tracks are equal, as are the numbers in the headers, so that any tracks may be kept in any order.
/// Of `TWICE` this is the film alone.
#[test]
fn the_reports_agree_with_the_headers() {
    let mut copies = 0;
    for (name, _scratch, tools) in laid("copy-reports") {
        let counts = copy_counts(&fs::read_to_string(tools.join("copy-report.txt")).unwrap_or_default());
        if answers(&tools, "ffmpeg-files.json").is_empty() {
            continue;
        }
        copies += 1;
        assert_eq!(counts.read.keys().copied().collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5], "{name}");
        assert_eq!(counts.written.len(), 6, "{name}");
        let kept = name.ends_with(NUMBERED.0).then_some(&NUMBERED.1[..]);
        if kept.is_none() {
            let all: BTreeSet<_> = counts.read.values().chain(counts.written.values()).map(|c| (c.packets, c.bytes))
                .collect();
            assert_eq!(all.len(), 1, "{name}: {all:?}");
        }
        for answer in answers(&tools, "ffprobe-files.json") {
            let needles = &answer["args_contain"];
            let rips = if name.ends_with(TWICE) { "title_t00" } else { "title_t" };
            let raw = needles[1].as_str().is_some_and(|needle| needle.starts_with(rips));
            let Some(file) = answer["stdout"].as_str().filter(|_| raw) else { continue };
            // A header that fails holds nothing.
            let bytes = fs::read(tools.join(file)).unwrap_or_else(|error| panic!("{name}: {file}: {error}"));
            let Ok(header) = file_header(&bytes) else { continue };
            let rip: Vec<u32> = header.tracks.iter().map(|track| track.id as u32).collect();
            let pairs: Vec<TrackPair> = kept.map_or(rip, <[u32]>::to_vec).into_iter().enumerate()
                .map(|(finished, rip)| TrackPair { rip, finished: finished as u32, kind: StreamKind::Audio })
                .collect();
            assert_eq!(count_differences(&pairs, &header, &counts).all(), Vec::<String>::new(), "{name}: {file}");
        }
    }
    assert!(copies > 30, "{copies} scenarios copy");
}

/// The same for the extras of `TWICE`. The report that a copy of one prints names the tracks that are left when the
/// copies among them are not taken, as the header of its new file does, and the other report and header all of them.
#[test]
fn the_reports_of_extras_with_copies_agree_with_the_headers() {
    let scratch = Scratch::new("copy-reports-twice");
    let tools = lay(&scratch, &stack_of(TWICE));
    let header = |name: String| file_header(&fs::read(tools.join(&name)).expect(&name)).expect(&name);
    let agree = |report: &str, rip: &str, new_file: &str, kept: &[u32]| {
        let counts = copy_counts(&fs::read_to_string(tools.join(report)).expect(report));
        let written: Vec<u32> = (0..kept.len() as u32).collect();
        assert_eq!(counts.read.keys().copied().collect::<Vec<_>>(), kept, "{report}");
        assert_eq!(counts.written.keys().copied().collect::<Vec<_>>(), written, "{report}");
        let pairs: Vec<TrackPair> = kept.iter().zip(&written)
            .map(|(rip, finished)| TrackPair { rip: *rip, finished: *finished, kind: StreamKind::Audio }).collect();
        let (rip, new_file) = (header(rip.to_string()), header(new_file.to_string()));
        assert_eq!(count_differences(&pairs, &rip, &counts).all(), Vec::<String>::new(), "{report}");
        let taken: Vec<_> = kept.iter().map(|id| &rip.tracks[*id as usize]).map(|track| &track.r#type).collect();
        assert_eq!(new_file.tracks.iter().map(|track| &track.r#type).collect::<Vec<_>>(), taken, "{report}");
    };
    let copies = answers(&tools, "ffmpeg-files.json");
    let headers = answers(&tools, "ffprobe-files.json");
    for (key, kept) in [("t01-00901", &[0, 1, 4, 5][..]), ("t02-00902", &[0, 1, 4, 5]), ("t03-00903", &[0, 1])] {
        let files = Files::new(&scratch.0, &[]);
        let said = |all: &[Value], args: &[String], field: &str| {
            fitting(all, args)[0][field].as_str().unwrap_or_else(|| panic!("{key}: no {field}")).to_string()
        };
        let report = said(&copies, &files.copy(key), "stderr");
        let of_file = |file: &Path| said(&headers, &header_args(file), "stdout");
        agree(&report, &of_file(&files.raw(key)), &of_file(&files.partial(key)), kept);
    }
    for number in ["01", "02"] {
        let (report, new_file) = (format!("whole-report-{number}.txt"), format!("header-whole-{number}.json"));
        agree(&report, &format!("header-{number}.json"), &new_file, &[0, 1, 2, 3, 4, 5]);
    }
}

/// The one packet list of the stand-ins passes the check of the pieces for every stand-in film and whatever is kept:
/// the pairs are (the rip's track, the finished file's), the picture first.
#[test]
fn one_packet_list_passes_every_piece() {
    let scratch = Scratch::new("copy-pieces");
    let tools = lay(&scratch, &["movie-direct"]);
    let program = tools.join(format!("ffprobe{EXE}"));
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &program).unwrap();
    scratch.write("tools/rip.mkv", b"rip");
    let host = FakeHost::new("2026-10-23", 1_800_000_000);
    let limits = Limits { header: Duration::from_secs(120), scan: Duration::from_secs(60),
        exit_wait: Duration::from_secs(60), after_kill: Duration::from_millis(10), kill_wait: Duration::from_secs(60),
        stall: Duration::from_secs(60), no_line: Duration::from_secs(60), read_error_rate: 20,
        read_errors: Duration::from_secs(60) };
    let (on_output, on_progress) = (|_: OutputStream, _: &str| {}, |_: f64| {});
    let ctx = ToolCtx { guard: &BusyRetry(StdProcessGuard), host: &host, limits: &limits,
        cancel: CancelToken::default(), on_output: &on_output, on_progress: &on_progress };
    let kept: [&[(u32, u32)]; 4] = [
        &[(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5)],
        &[(0, 0), (5, 1), (2, 2), (1, 3)],
        &[(3, 0), (0, 1), (4, 2)],
        &[(0, 0)],
    ];
    for seconds in [180, 239, 240, 600, 7680] {
        for tracks in kept {
            let pairs: Vec<TrackPair> = tracks.iter().enumerate().map(|(at, (rip, finished))| {
                let kind = [StreamKind::Video, StreamKind::Audio, StreamKind::Subtitles][at.min(2)];
                TrackPair { rip: *rip, finished: *finished, kind }
            }).collect();
            for &piece in pieces(seconds, &pairs) {
                let read = |side: Side| {
                    let tracks: Vec<(u32, StreamKind)> = pairs.iter().map(|pair| pair.on(side)).collect();
                    let (file, out) = (tools.join("rip.mkv"), scratch.0.join("piece"));
                    read_piece(&ctx, &program, &file, piece, seconds, &tracks, &out).unwrap()
                        .unwrap_or_else(|message| panic!("{seconds} s, {piece:?}: {message}"))
                };
                let (rip, finished) = (read(Side::Rip), read(Side::Finished));
                let differences = piece_differences(&pairs, piece, seconds, &rip, &finished);
                assert_eq!(differences, Vec::<String>::new(), "{seconds} s, {piece:?}, {tracks:?}");
                // The piece is not passed for want of packets: its ends hold one of every track.
                if piece != Piece::Middle {
                    assert!(pairs.iter().all(|pair| rip.packets(pair.rip) == 2), "{seconds} s, {piece:?}");
                }
            }
        }
    }
}
