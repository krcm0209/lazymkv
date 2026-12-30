//! The stand-in scenarios of a whole-disc copy (phase 3 design part 14.1; plan Task 6): each answers the copy, the
//! scan of the copy and an extraction of a title, with the folders and lines the trial showed (T36-R2 to T36-R6,
//! T36-R17, T36-E9, T36-E10). The stand-in `makemkvcon` is run with the arguments the drivers build. Every run of the
//! freshly copied stand-in goes through `retry_busy` (Rulings R29.c3, R29.c4).

use lazymkv_core::recording::files::MkvmergeIdent;
use lazymkv_core::recording::header::file_header;
use lazymkv_core::testsupport::Scratch;
use lazymkv_engine::testkit::retry_busy;
use lazymkv_tools::{backup_args, rip_args, scan_args, MakemkvFlags, Source};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const EXE: &str = std::env::consts::EXE_SUFFIX;
const BASE: [&str; 3] = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy"];

/// A stand-in `makemkvcon64` with the scenario folders `layers` laid over each other, in order (as the harness does).
fn stand_in(scratch: &Scratch, layers: &[&str]) -> PathBuf {
    let tools = scratch.0.join("tools");
    fs::create_dir_all(&tools).unwrap();
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
    for layer in layers {
        for entry in fs::read_dir(scenarios.join(layer)).unwrap_or_else(|e| panic!("scenario {layer}: {e}")) {
            let entry = entry.unwrap();
            fs::copy(entry.path(), tools.join(entry.file_name())).unwrap();
        }
    }
    let program = tools.join(format!("makemkvcon64{EXE}"));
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
    let program = stand_in(&scratch, &BASE);
    let mkvmerge = scratch.0.join("tools").join(format!("mkvmerge{EXE}"));
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &mkvmerge).unwrap();
    for file in ["title_t00.mkv", "title_t01.mkv"] {
        let ran = run(&mkvmerge, &["-J".to_string(), format!("extract/t00-00800/{file}")]);
        assert_eq!(ran.code, 0, "{file}");
        assert!(ran.lines.iter().any(|line| line.contains("\"tracks\"")), "{file}: {:?}", ran.lines);
    }
    drop(program);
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
    let mkvmerge = scratch.0.join("tools").join(format!("mkvmerge{EXE}"));
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &mkvmerge).unwrap();
    let ran = run(&mkvmerge, &["-J".to_string(), "extract/t00-00800/title_t00.mkv".to_string()]);
    let ident: serde_json::Value = serde_json::from_str(&ran.lines.join("\n")).unwrap();
    let tracks = ident["tracks"].as_array().unwrap().iter().filter(|track| track["type"] == "subtitles").count();
    assert_eq!(tracks, 2, "{ident}");
}

/// The marks that `mkvmerge -J` may leave out, which a header of `ffprobe` always gives.
const MARKS: [&str; 6] = [
    "default_track",
    "forced_track",
    "flag_hearing_impaired",
    "flag_original",
    "flag_commentary",
    "flag_visual_impaired",
];

/// The stand-ins give each header in both forms until mkvmerge leaves the engine (FM-R29): beside `ident…` stands
/// `header…`, beside `partial-ident…` stands `header-partial…`, and `file_header` reads from the new file what the old
/// one says. A scenario that is laid over another replaces the two together, by their names. A mark that the old file
/// leaves out is off, and a track without a language is `und`, as `mkvmerge` itself writes it.
#[test]
fn both_answers_say_the_same() {
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
    let (mut pairs, mut new_files) = (0, 0);
    for scenario in fs::read_dir(&scenarios).unwrap() {
        let folder = scenario.unwrap().path();
        for entry in fs::read_dir(&folder).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if !name.ends_with(".json") {
                continue;
            }
            new_files += usize::from(name.starts_with("header"));
            let twin = match (name.strip_prefix("partial-ident"), name.strip_prefix("ident")) {
                (Some(rest), _) => format!("header-partial{rest}"),
                (None, Some(rest)) => format!("header{rest}"),
                (None, None) => continue,
            };
            let shown = format!("{}/{name}", folder.file_name().unwrap().to_string_lossy());
            let mut old: MkvmergeIdent = serde_json::from_slice(&fs::read(folder.join(&name)).unwrap())
                .unwrap_or_else(|error| panic!("{shown}: {error}"));
            for track in &mut old.tracks {
                for mark in MARKS {
                    track.properties.entry(mark.to_string()).or_insert(false.into());
                }
                track.properties.entry("language".to_string()).or_insert("und".into());
            }
            let new = fs::read(folder.join(&twin)).unwrap_or_else(|error| panic!("{shown}: {twin}: {error}"));
            assert_eq!(file_header(&new), Ok(old), "{shown} and {twin}");
            pairs += 1;
        }
    }
    assert_eq!((pairs, new_files), (56, 56), "pairs, and headers in ffprobe's form");
}
