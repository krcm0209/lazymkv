//! Layer 2 of the tests (design part 12.1, G1; calls 20 and 24; T5-R49): the real mkvmerge, ffprobe and ffmpeg on
//! short Matroska files made during the test, from ffmpeg's lavfi sources (libavfilter's virtual input) or from
//! `core::testsupport::mks`, through the drivers the engine uses. Each tool comes from LAZYMKV_TEST_MKVMERGE,
//! LAZYMKV_TEST_FFPROBE or LAZYMKV_TEST_FFMPEG, else the first match on PATH, and ffmpeg and ffprobe must be FFmpeg
//! 7.0 or later (K11). Without a tool, or with an older FFmpeg, a test prints `skipped: <reason>` and passes; on CI
//! (`CI` set), where every runner installs the three, it fails instead, so a green run proves that layer 2 ran. Every
//! file is made up: block shapes, test pictures and sine tones, no byte of the evidence clone (RP21). The lavfi input
//! files are made by the FFmpeg LAZYMKV_TEST_FFMPEG_FULL names when it is set, else by the ffmpeg under test (T6-R8).
//! The tests of FFmpeg's copy and of the quick check (FM-R6 to FM-R20) come last, from `Copying` on.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use lazymkv_core::audio::levels::parse_levels;
use lazymkv_core::audio::pass::{
    centre, ffmpeg_args, graph, last_peak, level_args, level_graph, parse_layouts, parse_streamhash, pass_streams,
    peak_clipped, proxy_check, series_file, track_hashes, GAIN_FIRST_DB,
};
use lazymkv_core::disc::StreamKind;
use lazymkv_core::ipc::OutputStream;
use lazymkv_core::job::Tool;
use lazymkv_core::recording::files::{MkvTrack, MkvmergeIdent, PacketsFile};
use lazymkv_core::subtitle::bitmap::mkv::read_stream;
use lazymkv_core::subtitle::bitmap::CODEC_PGS;
use lazymkv_core::testsupport::mks::{mks, pgs_display_set, MksBlock, MksEncoding, MksShape, MksTrack};
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_core::toolver::{standing, Standing, FFMPEG_MIN};
use lazymkv_core::tracks::layout::{Layout, OutputTrack};
use lazymkv_core::verify::VerifyReport;
use lazymkv_dev::cmd::copy_proof::NULL_DEVICE;
use lazymkv_platform::fakes::FakeHost;
use lazymkv_platform::StdProcessGuard;
use lazymkv_tools::ffmpeg::{progress_args, progress_fraction, PROGRESS_FILE};
use lazymkv_tools::{
    copy_counts, copy_final, copy_subtitles, count_differences, evidence_args, exe_name, extract, extract_args,
    final_args, header, ident, layouts_args, miscounted, packets, packets_args, piece_args, piece_differences, pieces,
    probe, proxy_check_args, read_piece, remux, remux_args, run_ffmpeg, streamhash_args, track_hash_args, CancelToken,
    HeaderError, Limits, Piece, Side, ToolCtx, TrackPair,
};
use serde_json::json;

/// The ceiling of every ffmpeg-suite run here, far above what the three-second made-up files take (T35-R11).
const CEILING: Duration = Duration::from_secs(600);
/// Layer 2's three tools, each with the variable that names it (design part 12.1).
const MKVMERGE: (&str, Tool) = ("LAZYMKV_TEST_MKVMERGE", Tool::Mkvmerge);
const FFPROBE: (&str, Tool) = ("LAZYMKV_TEST_FFPROBE", Tool::Ffprobe);
const FFMPEG: (&str, Tool) = ("LAZYMKV_TEST_FFMPEG", Tool::Ffmpeg);

/// The lavfi sources, 3 s each. VIDEO is a black 64 x 36 picture at 25 frames a second. SURROUND is 5.1 in ffmpeg's
/// order FL FR FC LFE BL BR: 440 Hz at 0.1 on the fronts, 1 kHz at 0.2 on the centre (a root mean square level of -17.0 dB), silence on
/// the LFE (low-frequency effects) channel, 300 Hz at 0.05 on the backs. STEREO is two equal channels of 700 Hz at
/// 0.1, so its side (0.5 L - 0.5 R) is silent. MONO is 500 Hz at 0.1.
const VIDEO: &str = "color=c=black:s=64x36:r=25:d=3";
const SURROUND: &str = "aevalsrc=0.1*sin(2*PI*440*t)|0.1*sin(2*PI*440*t)|0.2*sin(2*PI*1000*t)|0|0.05*sin(2*PI*300*t)|0.05*sin(2*PI*300*t):c=5.1:s=48000:d=3";
const STEREO: &str = "aevalsrc=0.1*sin(2*PI*700*t)|0.1*sin(2*PI*700*t):c=stereo:s=48000:d=3";
const MONO: &str = "aevalsrc=0.1*sin(2*PI*500*t):c=mono:s=48000:d=3";


/// What the tests hand a driver: a fake host, the give-up bounds and a cancel token, as
/// `mkvmerge_ffprobe_driver.rs` builds them. The guard is `StdProcessGuard` itself, since a real tool is not a freshly
/// copied stand-in and has nothing to retry. The progress fraction is ignored but in `run_telling`. The 120 s header
/// bound is a give-up bound, not a wait, so it does not scale by `ci_factor()`.
struct Env { host: FakeHost, limits: Limits, cancel: CancelToken }

impl Env {
    fn new() -> Env {
        Env {
            host: FakeHost::new("2026-10-23", 1_800_000_000),
            limits: Limits { header: Duration::from_secs(120), scan: Duration::from_secs(60),
                exit_wait: Duration::from_secs(60), after_kill: Duration::from_millis(10),
                stall: Duration::from_secs(60), no_line: Duration::from_secs(60), read_error_rate: 20,
                read_errors: Duration::from_secs(60) },
            cancel: CancelToken::default(),
        }
    }

    /// Runs `f` with a context over the real process guard and no output or progress listener.
    fn run<R>(&self, f: impl FnOnce(&ToolCtx) -> R) -> R {
        self.run_telling(&|_: f64| {}, f)
    }

    /// The same with a listener for the progress.
    fn run_telling<R>(&self, on_progress: &(dyn Fn(f64) + Sync), f: impl FnOnce(&ToolCtx) -> R) -> R {
        let on_output = |_: OutputStream, _: &str| {};
        let ctx = ToolCtx { guard: &StdProcessGuard, host: &self.host, limits: &self.limits,
            cancel: self.cancel.clone(), on_output: &on_output, on_progress };
        f(&ctx)
    }
}

/// The text of a file, panicking `<path>: <error>` when it cannot be read.
fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// A JSON value of ffprobe's listing as text: its string as written, another value as its JSON form, none as "".
/// ffprobe writes `pts_time` and `size` as strings.
fn text(value: &Option<serde_json::Value>) -> String {
    match value {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

/// None when the first line of `-version` names FFmpeg 7.0 or later, else the reason it does not (K11). The release
/// word is the third when the second is `version`, none otherwise; `lazymkv_core::toolver::standing` judges it against
/// `FFMPEG_MIN`, the rule the self-test applies, so a dated git build has no release number here too (the review of
/// pull request #21 (X11)).
fn below_7_0(first_line: &str) -> Option<String> {
    let words: Vec<&str> = first_line.split_whitespace().collect();
    if words.is_empty() {
        return Some(
            "-version printed nothing, so layer 2 cannot tell that it is FFmpeg 7.0 or later (K11)".to_string(),
        );
    }
    let shown = words.iter().take(3).copied().collect::<Vec<_>>().join(" ");
    let release = if words.get(1) == Some(&"version") { words.get(2).copied() } else { None };
    let judged = match release {
        Some(word) => standing(word, FFMPEG_MIN),
        None => Standing::Unreadable,
    };
    match judged {
        Standing::AtLeast => None,
        Standing::Below => Some(format!("{shown} is below FFmpeg 7.0, layer 2's minimum (K11)")),
        Standing::Unreadable => Some(format!(
            "{shown} names no release number, so layer 2 cannot tell that it is FFmpeg 7.0 or later (K11)"
        )),
    }
}

/// One tool: the path in `var` when set and not empty (it must be a file), else the first match on `PATH`. ffmpeg and
/// ffprobe must also be FFmpeg 7.0 or later.
fn real_tool(var: &str, tool: Tool) -> Result<PathBuf, String> {
    let path = match std::env::var_os(var).filter(|value| !value.is_empty()) {
        Some(set) => {
            let path = PathBuf::from(set);
            if !path.is_file() {
                return Err(format!("{var} names {}, which is not a file", path.display()));
            }
            path
        }
        None => {
            let name = exe_name(tool);
            let found = std::env::var_os("PATH")
                .and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join(&name)).find(|path| path.is_file()));
            found.ok_or_else(|| format!("no {0} (set {var} or put {0} on PATH)", tool.as_str()))?
        }
    };
    if matches!(tool, Tool::Ffmpeg | Tool::Ffprobe) {
        let output = Command::new(&path)
            .arg("-version")
            .output()
            .map_err(|error| format!("{} -version could not run: {error}", path.display()))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(reason) = below_7_0(stdout.lines().next().unwrap_or("")) {
            return Err(reason);
        }
    }
    Ok(path)
}

/// Prints `skipped: <reason>` and passes; on CI (`CI` set, as GitHub Actions sets it), where every runner installs
/// the three tools, fails instead, so a green run proves that layer 2 ran.
fn skip_or_fail(reason: &str) {
    if std::env::var_os("CI").is_some() {
        panic!("layer 2 must run on CI (call 20, T5-R49): {reason}");
    }
    lazymkv_dev::evidence::skip(reason);
}

/// The paths of the wanted tools in order, or None after a skip (or a CI failure) at the first one missing.
fn real_tools(wanted: &[(&str, Tool)]) -> Option<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for (var, tool) in wanted {
        match real_tool(var, *tool) {
            Ok(path) => paths.push(path),
            Err(reason) => {
                skip_or_fail(&reason);
                return None;
            }
        }
    }
    Some(paths)
}

/// The ffmpeg that makes the lavfi input files (T6-R8): the path LAZYMKV_TEST_FFMPEG_FULL names when it is set and
/// not empty, which must be a file and FFmpeg 7.0 or later, else `ffmpeg`, the tool under test. None after a skip (or
/// a CI failure) when the named one does not qualify. The release's minimal build has no lavfi, so its smoke job names
/// a full FFmpeg here and the minimal one as LAZYMKV_TEST_FFMPEG.
fn generator(ffmpeg: &Path) -> Option<PathBuf> {
    const FULL: &str = "LAZYMKV_TEST_FFMPEG_FULL";
    if std::env::var_os(FULL).filter(|value| !value.is_empty()).is_none() {
        return Some(ffmpeg.to_path_buf());
    }
    match real_tool(FULL, Tool::Ffmpeg) {
        Ok(path) => Some(path),
        Err(reason) => {
            skip_or_fail(&reason);
            None
        }
    }
}

/// Makes `dir/raw.mkv` with the real ffmpeg: one FFV1 video (stream 0) and one FLAC audio stream per `(source,
/// language)` (streams 1 to n), 3 s long, as a rip's streams are numbered. Both encoders are FFmpeg's own, so the file
/// needs no external library.
fn lavfi_mkv(ffmpeg: &Path, dir: &Path, audio: &[(&str, &str)]) -> PathBuf {
    let mut args: Vec<String> =
        ["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i", VIDEO].map(String::from).to_vec();
    for (source, _) in audio {
        args.extend(["-f", "lavfi", "-i", source].map(String::from));
    }
    args.extend(["-map", "0:v"].map(String::from));
    for k in 1..=audio.len() {
        args.extend(["-map".to_string(), format!("{k}:a")]);
    }
    args.extend(["-c:v", "ffv1", "-c:a", "flac"].map(String::from));
    for (k, (_, language)) in audio.iter().enumerate() {
        args.extend([format!("-metadata:s:a:{k}"), format!("language={language}")]);
    }
    args.extend(["-t", "3", "raw.mkv"].map(String::from));
    let output = Command::new(ffmpeg)
        .current_dir(dir)
        .args(&args)
        .output()
        .unwrap_or_else(|error| panic!("{} could not run: {error}", ffmpeg.display()));
    if !output.status.success() {
        panic!("ffmpeg could not make the test file (lavfi, ffv1, flac, matroska): {}",
            String::from_utf8_lossy(&output.stderr).trim());
    }
    dir.join("raw.mkv")
}

/// The pass over the three-second file wrote its progress file in `work`: a time in digits, and the whole film done.
fn assert_progress_reached_the_end(work: &Path) {
    let text = read(&work.join(PROGRESS_FILE));
    let timed = text.lines().filter_map(|line| line.strip_prefix("out_time_us="))
        .any(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()));
    assert!(timed, "no time in the progress file: {text}");
    assert_eq!(progress_fraction(&text, 3), Some(1.0), "{text}");
}

#[test]
fn real_mkvmerge_keeps_zlib_on_a_pgs_track_and_ffprobe_lists_its_inflated_sizes() {
    let Some(tools) = real_tools(&[MKVMERGE, FFPROBE]) else { return };
    let (mkvmerge, ffprobe) = (&tools[0], &tools[1]);
    let scratch = Scratch::new("layer2-zlib");
    let env = Env::new();
    let palette = [(1u8, [235u8, 128, 128, 255])];
    // Tall rectangles, so the four events inflate to about 22 KB: mkvmerge pads even a tiny file with about 5 KB of
    // EBML void elements, so events smaller than that could never show a file smaller than its inflated events.
    let payloads: Vec<Vec<u8>> = (0..4u32)
        .map(|k| pgs_display_set((1920, 1080), &[(0, 10, 10, 1900 - 100 * k, 800 + 80 * k, 1)], &palette))
        .collect();
    let sizes: Vec<u64> = payloads.iter().map(|p| p.len() as u64).collect();
    assert!(sizes.windows(2).all(|w| w[0] != w[1]), "the four made-up events need four sizes: {sizes:?}");
    // The raw file stores the PGS track plain, so any zlib in the evidence file is mkvmerge's own default (K1).
    let track = MksTrack { number: 1, kind: 17, codec_id: CODEC_PGS.to_string(), codec_private: Vec::new(),
        language: "eng".to_string(), encoding: MksEncoding::None };
    let times = [1_000i64, 2_500, 4_000, 61_103];
    let blocks: Vec<MksBlock> = times.iter().zip(&payloads).map(|(t, p)| MksBlock::new(1, *t, p.clone())).collect();
    let raw = scratch.write_path("raw.mks", mks(&[track], &blocks, &MksShape::default()));
    let job = scratch.0.join("job/t00");
    std::fs::create_dir_all(job.join("subs")).unwrap();
    let identified = env.run(|ctx| ident(ctx, mkvmerge, &raw, &job.join("mkvmerge.json"))).unwrap().unwrap();
    let kinds: Vec<(i64, &str, &str)> =
        identified.tracks.iter().map(|t| (t.id, t.r#type.as_str(), t.codec.as_str())).collect();
    assert_eq!(kinds, [(0, "subtitles", "HDMV PGS")]);
    let evidence = scratch.0.join("staging/j/evidence/t00.mks");
    std::fs::create_dir_all(evidence.parent().unwrap()).unwrap();
    let args = extract_args(&evidence, &[0], &raw);
    assert_eq!(env.run(|ctx| extract(ctx, mkvmerge, &args, &job.join("evidence-mkvmerge.txt"))).unwrap(), Ok(()));
    let bytes = std::fs::read(&evidence).unwrap();
    let inflated: u64 = sizes.iter().sum();
    assert!((bytes.len() as u64) < inflated,
        "mkvmerge wrote {} bytes for {inflated} bytes of events, so it did not compress the PGS track (K1)", bytes.len());
    let stream = read_stream(&bytes, 0).unwrap();
    let by_reader: Vec<(i64, u64)> = stream.blocks.iter().map(|b| ((b.pts * 1000.0).round() as i64, b.size)).collect();
    let made: Vec<(i64, u64)> = times.iter().copied().zip(sizes.iter().copied()).collect();
    assert_eq!(by_reader, made, "mkvmerge kept each event's time and bytes");
    let listing = job.join("subs/sub-0.packets.json");
    assert_eq!(env.run(|ctx| packets(ctx, ffprobe, &packets_args(0, &evidence), &listing, CEILING)).unwrap(), Ok(()));
    let listed: PacketsFile = serde_json::from_slice(&std::fs::read(&listing).unwrap()).unwrap();
    let by_ffprobe: Vec<(i64, u64)> = listed
        .packets()
        .iter()
        .map(|p| ((text(&p.pts_time).parse::<f64>().unwrap() * 1000.0).round() as i64, text(&p.size).parse().unwrap()))
        .collect();
    assert_eq!(by_ffprobe, by_reader,
        "call 24: this runner's ffprobe lists other (pts ms, size) pairs than the reader over mkvmerge's file; stop and give the owner both lists");
    println!("cross-check over mkvmerge's file: {} packets, sizes {sizes:?}, equal in number, order and size", by_reader.len());
}

#[test]
fn real_ffmpeg_step_10a_pass_writes_phase_0s_level_files_over_a_lavfi_file() {
    let Some(tools) = real_tools(&[FFMPEG, FFPROBE]) else { return };
    let (ffmpeg, ffprobe) = (&tools[0], &tools[1]);
    let scratch = Scratch::new("layer2-pass");
    let env = Env::new();
    let Some(source) = generator(ffmpeg) else { return };
    let raw = lavfi_mkv(&source, &scratch.0, &[(SURROUND, "eng"), (STEREO, "spa")]);
    let label = scratch.0.join("job/t00");
    let work = scratch.0.join("work/levels-j-t00");
    std::fs::create_dir_all(&label).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    let probed = env.run(|ctx| probe(ctx, ffprobe, &raw, &label.join("ffprobe-streams.json"))).unwrap().unwrap();
    let audio = pass_streams(&probed.streams);
    assert_eq!(audio.iter().map(|s| (s.index, s.channels)).collect::<Vec<_>>(), [(1, 6), (2, 2)]);
    let layouts_out = work.join("ffmpeg-layouts.txt");
    let listed = env.run(|ctx| run_ffmpeg(ctx, ffmpeg, &layouts_args(), &layouts_out, Some(&work), CEILING));
    let layouts = parse_layouts(&String::from_utf8_lossy(&listed.unwrap().unwrap().stdout)).unwrap();
    let main_centre = centre(&audio[0], &layouts);
    assert!(main_centre.has_fc && main_centre.guessed.is_none(), "{main_centre:?}");
    let graph = graph(&audio, 1, &[2], &layouts, true, GAIN_FIRST_DB);
    let series: Vec<(&str, &str)> = graph.series.iter().map(|s| (s.name.as_str(), s.raw.as_str())).collect();
    assert_eq!(series, [("main-mix", "raw-main-mix.txt"), ("main-fc", "raw-main-fc.txt"), ("cand-2", "raw-cand-2.txt")]);
    let proxy: Vec<(i64, &str)> = graph.proxy.iter().map(|t| (t.stream, t.series.as_str())).collect();
    assert_eq!(proxy, [(1, "mix"), (1, "fc"), (2, "mix"), (2, "side")]);
    std::fs::write(work.join("graph.txt"), &graph.text).unwrap();
    let pass_args = ffmpeg_args(&raw.display().to_string(), &graph, true, Some("audio-proxy.mka.partial"));
    let args = [progress_args(), pass_args].concat();
    assert!(args.iter().any(|a| a == "-/filter_complex"), "K11: the pass hands its graph over as -/filter_complex graph.txt");
    let pass = env.run(|ctx| run_ffmpeg(ctx, ffmpeg, &args, &work.join("pass.txt"), Some(&work), CEILING)).unwrap();
    pass.unwrap_or_else(|why| panic!("{why}: {}", read(&work.join("pass.txt.stderr"))));
    assert_progress_reached_the_end(&work);
    let hashes = parse_streamhash(&read(&work.join("streamhash.txt")), audio.len()).unwrap();
    assert_eq!(hashes.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [0, 1]);
    for s in &graph.series {
        let file = series_file(&read(&work.join(&s.raw)), &s.name, "raw.mkv").unwrap();
        let header = format!(
            "# lazymkv audio levels v2: frame_ms=20 band_hz=300-3400 unit=dB floor=-100 series={} file=raw.mkv\r\n",
            s.name
        );
        assert!(file.starts_with(&header), "{}: {:?}", s.name, file.lines().next());
        assert!(file.ends_with("\r\n") && !file.replace("\r\n", "").contains('\n'), "{}: every line ends with CRLF", s.name);
        let values = parse_levels(&file).unwrap();
        assert!((149..=151).contains(&values.len()), "{}: {} frames of 20 ms for 3 s", s.name, values.len());
        assert!(values.iter().all(|v| (-100.0..=0.0).contains(v)), "{}: {values:?}", s.name);
        if s.name == "main-fc" {
            let mut sorted = values.clone();
            sorted.sort_by(f64::total_cmp);
            let median = sorted[sorted.len() / 2];
            assert!((median + 17.0).abs() <= 0.5, "main-fc's median is {median} dB; the centre's 1 kHz tone at 0.2 is -17.0 dB");
        }
    }
    assert!(work.join("audio-proxy.mka.partial").is_file());
    let check = env.run(|ctx| {
        let args = proxy_check_args("audio-proxy.mka.partial");
        run_ffmpeg(ctx, ffprobe, &args, &work.join("proxy-check.txt"), Some(&work), CEILING)
    });
    check.unwrap().unwrap();
    let durations = proxy_check(&read(&work.join("proxy-check.json")), &graph.proxy).unwrap();
    assert_eq!(durations.len(), 4);
    assert!(durations.iter().all(|d| (2.9..=3.1).contains(d)), "{durations:?}");
    for (k, track) in graph.proxy.iter().enumerate() {
        assert_eq!(peak_clipped(&read(&work.join(&track.peak))), Ok(false), "proxy track {k} ({} {})", track.stream, track.series);
    }
    let side = last_peak(&read(&work.join(&graph.proxy[3].peak))).unwrap();
    assert!(side.contains("inf"), "the side of two equal channels is silent: {side}");
}

#[test]
fn the_level_pass_alone_writes_the_same_series_as_the_whole_pass() {
    let Some(tools) = real_tools(&[FFMPEG, FFPROBE]) else { return };
    let (ffmpeg, ffprobe) = (&tools[0], &tools[1]);
    let scratch = Scratch::new("layer2-levels");
    let env = Env::new();
    let Some(source) = generator(ffmpeg) else { return };
    let raw = lavfi_mkv(&source, &scratch.0, &[(SURROUND, "eng"), (STEREO, "spa"), (MONO, "eng")]);
    let label = scratch.0.join("job/t00");
    std::fs::create_dir_all(&label).unwrap();
    let probed = env.run(|ctx| probe(ctx, ffprobe, &raw, &label.join("ffprobe-streams.json"))).unwrap().unwrap();
    let audio = pass_streams(&probed.streams);
    let (whole_work, alone_work) = (scratch.0.join("work/whole"), scratch.0.join("work/alone"));
    std::fs::create_dir_all(&whole_work).unwrap();
    std::fs::create_dir_all(&alone_work).unwrap();
    let layouts_out = alone_work.join("ffmpeg-layouts.txt");
    let listed = env.run(|ctx| run_ffmpeg(ctx, ffmpeg, &layouts_args(), &layouts_out, Some(&alone_work), CEILING));
    let layouts = parse_layouts(&String::from_utf8_lossy(&listed.unwrap().unwrap().stdout)).unwrap();
    let file = raw.display().to_string();
    let whole = graph(&audio, 1, &[3], &layouts, true, GAIN_FIRST_DB);
    let alone = level_graph(&audio, 1, &[3], &layouts);
    let runs = [
        (&whole_work, &whole, ffmpeg_args(&file, &whole, true, Some("audio-proxy.mka.partial"))),
        (&alone_work, &alone, level_args(&file, &alone, Some(&audio))),
    ];
    for (work, graph, args) in &runs {
        std::fs::write(work.join("graph.txt"), &graph.text).unwrap();
        let pass = env.run(|ctx| run_ffmpeg(ctx, ffmpeg, args, &work.join("pass.txt"), Some(work), CEILING)).unwrap();
        pass.unwrap_or_else(|why| panic!("{why}: {}", read(&work.join("pass.txt.stderr"))));
    }
    assert_eq!(alone.series, whole.series);
    assert_eq!(alone.series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["main-mix", "main-fc", "cand-3"]);
    for s in &alone.series {
        let raw = |work: &Path| read(&work.join(&s.raw));
        assert_eq!(raw(&alone_work), raw(&whole_work), "{}", s.name);
        let of = |work: &Path| series_file(&raw(work), &s.name, "raw.mkv").unwrap();
        assert_eq!(of(&alone_work), of(&whole_work), "{}", s.name);
    }
    let hashes = |work: &Path| parse_streamhash(&read(&work.join("streamhash.txt")), audio.len()).unwrap();
    assert_eq!(hashes(&alone_work), hashes(&whole_work));
    assert!(!alone_work.join("audio-proxy.mka.partial").exists());
}

#[test]
fn real_ffmpeg_streamhash_pass_lists_every_audio_stream() {
    let Some(tools) = real_tools(&[FFMPEG]) else { return };
    let ffmpeg = &tools[0];
    let scratch = Scratch::new("layer2-streamhash");
    let env = Env::new();
    let Some(source) = generator(ffmpeg) else { return };
    let raw = lavfi_mkv(&source, &scratch.0, &[(SURROUND, "eng"), (STEREO, "spa"), (MONO, "eng")]);
    let work = scratch.0.join("work/levels-j-t00");
    std::fs::create_dir_all(&work).unwrap();
    let args = [progress_args(), streamhash_args(&raw, "streamhash.txt")].concat();
    let out = work.join("streamhash-ffmpeg.txt");
    let run = env.run(|ctx| run_ffmpeg(ctx, ffmpeg, &args, &out, Some(&work), CEILING)).unwrap();
    run.unwrap_or_else(|why| panic!("{why}: {}", read(&work.join("streamhash-ffmpeg.txt.stderr"))));
    assert_progress_reached_the_end(&work);
    let text = read(&work.join("streamhash.txt"));
    let hashes = parse_streamhash(&text, 3).unwrap();
    assert_eq!(hashes.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [0, 1, 2]);
    assert!(hashes.iter().all(|(_, h)| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit())), "{hashes:?}");
    assert_eq!(hashes.iter().map(|(_, h)| h).collect::<BTreeSet<_>>().len(), 3, "three streams, three digests");
    assert_eq!(parse_streamhash(&text, 4), Err("streamhash.txt holds 3 of 4 stream hashes".to_string()));
    // Phase 0's form names each stream's type in its line, FFmpeg 9.1's format_version 2 in its `#media_type` header.
    assert!(!text.contains(",v,") && !text.contains(": video"), "only the audio streams are hashed: {text}");
}

#[test]
fn real_mkvmerge_identifies_and_remuxes_a_lavfi_file() {
    let Some(tools) = real_tools(&[MKVMERGE, FFMPEG]) else { return };
    let (mkvmerge, ffmpeg) = (&tools[0], &tools[1]);
    let scratch = Scratch::new("layer2-remux");
    let env = Env::new();
    let Some(source) = generator(ffmpeg) else { return };
    let raw = lavfi_mkv(&source, &scratch.0, &[(SURROUND, "spa"), (STEREO, "eng")]);
    let job = scratch.0.join("job/t00");
    std::fs::create_dir_all(&job).unwrap();
    let identified = env.run(|ctx| ident(ctx, mkvmerge, &raw, &job.join("mkvmerge.json"))).unwrap().unwrap();
    let tracks: Vec<serde_json::Value> = identified
        .tracks
        .iter()
        .map(|t| json!({"id": t.id, "type": t.r#type, "language": t.properties.get("language"),
            "channels": t.properties.get("audio_channels")}))
        .collect();
    assert_eq!(tracks, [
        json!({"id": 0, "type": "video", "language": "und", "channels": null}),
        json!({"id": 1, "type": "audio", "language": "spa", "channels": 6}),
        json!({"id": 2, "type": "audio", "language": "eng", "channels": 2}),
    ]);
    let seconds = identified.container.properties.duration as f64 / 1e9;
    assert!((2.9..=3.1).contains(&seconds), "{seconds} s");
    // The layout puts the English stereo first and the Spanish 5.1 second, so the remux reorders the tracks.
    let track = |stream: u32, kind: StreamKind, language: Option<&str>, name: Option<&str>, default: bool, original: bool| {
        OutputTrack { stream, kind, language: language.map(String::from), name: name.map(String::from), default,
            forced: false, hearing_impaired: false, original, commentary: false, visual_impaired: false }
    };
    let layout = Layout {
        tracks: vec![
            track(0, StreamKind::Video, None, None, true, false),
            // Each sound track has one of the two sound flags, so that the real program proves both options, and that
            // the names of the two properties are right: `verify` reads an absent one as no.
            OutputTrack {
                visual_impaired: true,
                ..track(2, StreamKind::Audio, Some("eng"), Some("Stereo"), true, false)
            },
            OutputTrack {
                commentary: true,
                ..track(1, StreamKind::Audio, Some("spa"), Some("Surround 5.1"), false, true)
            },
        ],
        chapters_kept: true,
    };
    let staged = VerifyReport { duration_ok: true, expected_seconds: seconds, file_seconds: seconds, chapters_ok: true,
        scan_chapters: 0, file_chapters: 0, tracks_ok: true, pairs: vec![(0, Some(0)), (1, Some(1)), (2, Some(2))],
        extra_tracks: Vec::new(), unknown_removed: Vec::new(), mismatches: Vec::new(), unchecked: Vec::new(),
        read_errors: Vec::new(), ok: true };
    let partial = scratch.0.join("lib/.lazymkv-partial/t00.mkv.partial");
    std::fs::create_dir_all(partial.parent().unwrap()).unwrap();
    let args = remux_args(&partial, &layout, &staged, &raw).unwrap();
    assert_eq!(env.run(|ctx| remux(ctx, mkvmerge, &args, &job.join("remux-mkvmerge.txt"))).unwrap(), Ok(()));
    let out = env.run(|ctx| ident(ctx, mkvmerge, &partial, &job.join("final-mkvmerge.json"))).unwrap().unwrap();
    let facts: Vec<serde_json::Value> = out
        .tracks
        .iter()
        .map(|t| {
            let p = |key: &str| t.properties.get(key).cloned();
            json!({"id": t.id, "type": t.r#type, "language": p("language"), "name": p("track_name"),
                "default": p("default_track"), "forced": p("forced_track"),
                "hearing_impaired": p("flag_hearing_impaired"), "original": p("flag_original"),
                "commentary": p("flag_commentary").unwrap_or(json!(false)),
                "visual_impaired": p("flag_visual_impaired").unwrap_or(json!(false)),
                "channels": p("audio_channels")})
        })
        .collect();
    assert_eq!(facts, [
        json!({"id": 0, "type": "video", "language": "und", "name": null, "default": true, "forced": false,
            "hearing_impaired": false, "original": false, "commentary": false, "visual_impaired": false,
            "channels": null}),
        json!({"id": 1, "type": "audio", "language": "eng", "name": "Stereo", "default": true, "forced": false,
            "hearing_impaired": false, "original": false, "commentary": false, "visual_impaired": true,
            "channels": 2}),
        json!({"id": 2, "type": "audio", "language": "spa", "name": "Surround 5.1", "default": false, "forced": false,
            "hearing_impaired": false, "original": true, "commentary": true, "visual_impaired": false,
            "channels": 6}),
    ]);
    let final_seconds = out.container.properties.duration as f64 / 1e9;
    assert!((2.9..=3.1).contains(&final_seconds), "{final_seconds} s");
}

#[test]
fn the_layer_2_skip_reads_ffmpegs_version_and_skips_below_7_0() {
    assert_eq!(below_7_0("ffmpeg version 6.1.1-3ubuntu5 Copyright (c) 2000-2023 the FFmpeg developers"),
        Some("ffmpeg version 6.1.1-3ubuntu5 is below FFmpeg 7.0, layer 2's minimum (K11)".to_string()));
    assert_eq!(below_7_0("ffprobe version n6.0 Copyright (c) 2007-2023 the FFmpeg developers"),
        Some("ffprobe version n6.0 is below FFmpeg 7.0, layer 2's minimum (K11)".to_string()));
    for line in [
        "ffmpeg version 7.0 Copyright (c) 2000-2024 the FFmpeg developers",
        "ffmpeg version n7.1.2-12-g0123abcd-20251020 Copyright (c) 2000-2025 the FFmpeg developers",
        "ffprobe version 9.0.2-full_build-www.gyan.dev Copyright (c) 2007-2026 the FFmpeg developers",
        "ffmpeg version 10.0 Copyright (c) 2000-2027 the FFmpeg developers",
    ] {
        assert_eq!(below_7_0(line), None, "{line}");
    }
    assert_eq!(below_7_0("ffmpeg version N-117000-g0123abcd Copyright (c) 2000-2025 the FFmpeg developers"),
        Some("ffmpeg version N-117000-g0123abcd names no release number, so layer 2 cannot tell that it is FFmpeg 7.0 or later (K11)".to_string()));
    let no_number = "names no release number, so layer 2 cannot tell that it is FFmpeg 7.0 or later (K11)";
    assert_eq!(below_7_0("ffmpeg version 2026-10-01-git-0a1b2c3d4e Copyright (c) 2000-2026 the FFmpeg developers"),
        Some(format!("ffmpeg version 2026-10-01-git-0a1b2c3d4e {no_number}")));
    assert_eq!(below_7_0("   "),
        Some("-version printed nothing, so layer 2 cannot tell that it is FFmpeg 7.0 or later (K11)".to_string()));
}

/// Fix-after's replacing rename on real files (phase 3 design, parts 7 and 14.1; ruling T33-R5): the real mkvmerge
/// remuxes one lavfi file twice, first with both audio tracks to the final path, as the first filing leaves it, then
/// with the English one only to a partial file beside it, as a re-filing does; `rename_replacing` puts the second in
/// place of the first, so the final path holds one audio track and no partial file is left.
#[test]
fn real_mkvmerge_writes_a_second_remux_that_replaces_the_first() {
    let Some(tools) = real_tools(&[MKVMERGE, FFMPEG]) else { return };
    let (mkvmerge, ffmpeg) = (&tools[0], &tools[1]);
    let scratch = Scratch::new("layer2-replace");
    let env = Env::new();
    let Some(source) = generator(ffmpeg) else { return };
    let raw = lavfi_mkv(&source, &scratch.0, &[(SURROUND, "spa"), (STEREO, "eng")]);
    let job = scratch.0.join("job/t00");
    std::fs::create_dir_all(&job).unwrap();
    let identified = env.run(|ctx| ident(ctx, mkvmerge, &raw, &job.join("mkvmerge.json"))).unwrap().unwrap();
    let seconds = identified.container.properties.duration as f64 / 1e9;
    let staged = VerifyReport { duration_ok: true, expected_seconds: seconds, file_seconds: seconds, chapters_ok: true,
        scan_chapters: 0, file_chapters: 0, tracks_ok: true, pairs: vec![(0, Some(0)), (1, Some(1)), (2, Some(2))],
        extra_tracks: Vec::new(), unknown_removed: Vec::new(), mismatches: Vec::new(), unchecked: Vec::new(),
        read_errors: Vec::new(), ok: true };
    let track = |stream: u32, kind: StreamKind, language: Option<&str>, default: bool| OutputTrack {
        stream, kind, language: language.map(String::from), name: None, default, forced: false,
        hearing_impaired: false, original: false, commentary: false, visual_impaired: false,
    };
    let video = track(0, StreamKind::Video, None, true);
    let english = track(2, StreamKind::Audio, Some("eng"), true);
    let spanish = track(1, StreamKind::Audio, Some("spa"), false);
    let both = Layout { tracks: vec![video.clone(), english.clone(), spanish], chapters_kept: true };
    let one = Layout { tracks: vec![video, english], chapters_kept: true };
    // The audio tracks of the file at `path`, as (type, language), read with the real mkvmerge -J.
    let audio_of = |path: &Path, out: &str| -> Vec<(String, Option<serde_json::Value>)> {
        let found = env.run(|ctx| ident(ctx, mkvmerge, path, &job.join(out))).unwrap().unwrap();
        found.tracks.iter().filter(|t| t.r#type == "audio")
            .map(|t| (t.r#type.clone(), t.properties.get("language").cloned())).collect()
    };
    let folder = scratch.0.join("lib/Synthetic Movie (2001)");
    std::fs::create_dir_all(&folder).unwrap();
    let target = folder.join("Synthetic Movie (2001) - 1080p.mkv");
    let first = remux_args(&target, &both, &staged, &raw).unwrap();
    assert_eq!(env.run(|ctx| remux(ctx, mkvmerge, &first, &job.join("remux-1-mkvmerge.txt"))).unwrap(), Ok(()));
    assert_eq!(audio_of(&target, "first-mkvmerge.json").len(), 2, "the first remux keeps both audio tracks");
    let partial = folder.join("Synthetic Movie (2001) - 1080p.mkv.partial");
    let second = remux_args(&partial, &one, &staged, &raw).unwrap();
    assert_eq!(env.run(|ctx| remux(ctx, mkvmerge, &second, &job.join("remux-2-mkvmerge.txt"))).unwrap(), Ok(()));
    assert_eq!(audio_of(&partial, "partial-mkvmerge.json").len(), 1, "the second remux keeps one audio track");
    lazymkv_platform::rename_replacing(&partial, &target).unwrap();
    assert_eq!(audio_of(&target, "final-mkvmerge.json"), [("audio".to_string(), Some(json!("eng")))]);
    assert!(!partial.exists(), "no partial file is left");
    let names: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, [target.file_name().unwrap().to_os_string()]);
}

/// A rip and its copies in one test: the programs under test, the FFmpeg that makes the rip, and the test's folder.
struct Copying { ffmpeg: PathBuf, ffprobe: PathBuf, full: PathBuf, env: Env, scratch: Scratch }

/// One packet as ffprobe lists it for the quick check, read here without the check's own code. `time` is its showing
/// time, or its decoding time when it has none, in every track; the check itself does so for pictures alone.
struct Listed { track: u32, time: Option<i64>, size: u64, starts: bool }

/// The rip's text subtitles, the last of its five tracks.
const TEXT: u32 = 4;

impl Copying {
    /// None after a skip (or a CI failure).
    fn new(tag: &str) -> Option<Copying> {
        let mut tools = real_tools(&[FFMPEG, FFPROBE])?;
        let full = generator(&tools[0])?;
        let ffprobe = tools.remove(1);
        Some(Copying { ffmpeg: tools.remove(0), ffprobe, full, env: Env::new(), scratch: Scratch::new(tag) })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.scratch.0.join(name)
    }

    /// Makes `raw.mkv` with the generator, a film of `seconds` with `rate` pictures a second: MPEG-2 pictures that move
    /// and are not stored in the order they are shown in (track 0), sound in AC-3 (1, `fra`), in FLAC (2, `eng`) and in
    /// AC-3 again (3, `spa`), text subtitles (4, `eng`) and three chapters. `options` come last, so they win.
    /// `-strict` allows FFmpeg's TrueHD encoder and 10 pictures a second in MPEG-2.
    fn film(&self, seconds: u32, rate: u32, options: &[String]) -> PathBuf {
        let clock = |ms: u32| format!("00:{:02}:{:02},{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000);
        let cues = 3.max(seconds / 10);
        let step = seconds * 1000 / cues;
        let text: String = (0..cues)
            .map(|k| (k, k * step + step / 2))
            .map(|(k, ms)| format!("{}\n{} --> {}\nLine {k}\n\n", k + 1, clock(ms), clock(ms + step / 4)))
            .collect();
        self.scratch.write("text.srt", text);
        let chapters: String = (0..3)
            .map(|k| format!("[CHAPTER]\nTIMEBASE=1/3\nSTART={}\nEND={}\n", k * seconds, (k + 1) * seconds))
            .collect();
        self.scratch.write("chapters.txt", format!(";FFMETADATA1\n{chapters}"));
        let sine = |hertz: u32| format!("sine=f={hertz}:r=48000:d={seconds}");
        let pictures = format!("testsrc=s=64x36:r={rate}:d={seconds}");
        let mut args: Vec<String> = ["-v", "error", "-nostdin", "-y"].map(String::from).to_vec();
        for source in [pictures, sine(440), sine(700), sine(1000)] {
            args.extend(["-f".to_string(), "lavfi".to_string(), "-i".to_string(), source]);
        }
        args.extend([
            "-i", "text.srt", "-i", "chapters.txt",
            "-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3:a", "-map", "4:s", "-map_chapters", "5",
            "-strict", "-2", "-c:v", "mpeg2video", "-bf", "2",
            "-c:a", "ac3", "-c:a:1", "flac", "-ac:a:0", "2", "-c:s", "srt",
            "-metadata:s:1", "language=fra", "-metadata:s:2", "language=eng", "-metadata:s:3", "language=spa",
            "-metadata:s:4", "language=eng",
        ].map(String::from));
        args.extend_from_slice(options);
        args.push("raw.mkv".to_string());
        let output = Command::new(&self.full).current_dir(&self.scratch.0).args(&args).output().unwrap();
        assert!(output.status.success(), "ffmpeg could not make the rip: {}", String::from_utf8_lossy(&output.stderr));
        self.path("raw.mkv")
    }

    /// `film` of 3 s with the two numbers that MakeMKV writes into each track's tags, its packets and its bytes. They
    /// are counted in a first film with the same options. MakeMKV's bytes are too high for text, and so are these
    /// (FM-R16).
    fn rip(&self, options: &[String]) -> PathBuf {
        let packets = self.listed(&self.film(3, 25, options), Piece::Whole, 3);
        let mut options = options.to_vec();
        let mut numbers = Vec::new();
        for track in 0..=TEXT {
            let sizes: Vec<u64> = packets.iter().filter(|p| p.track == track).map(|p| p.size).collect();
            let bytes = sizes.iter().sum::<u64>() + if track == TEXT { 50 } else { 0 };
            numbers.push([sizes.len().to_string(), bytes.to_string()]);
            for (tag, number) in ["NUMBER_OF_FRAMES-eng", "NUMBER_OF_BYTES-eng"].iter().zip(&numbers[track as usize]) {
                options.extend([format!("-metadata:s:{track}"), format!("{tag}={number}")]);
            }
        }
        let raw = self.film(3, 25, &options);
        let tags = ["tag_number_of_frames", "tag_number_of_bytes"];
        let header = self.header(&raw);
        let read: Vec<_> = header.tracks.iter().map(|track| tags.map(|tag| &track.properties[tag])).collect();
        assert_eq!(json!(read), json!(numbers), "the rip's header gives MakeMKV's numbers");
        raw
    }

    /// The packets of `piece` of `file`, by the arguments of the quick check.
    fn listed(&self, file: &Path, piece: Piece, seconds: u32) -> Vec<Listed> {
        let output = Command::new(&self.ffprobe).args(piece_args(file, piece, seconds.into())).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let packet = |line: &str| {
            let fields: Vec<&str> = line.split(',').collect();
            // A line that does not begin with a track's number is side data.
            let track = fields[0].parse().ok()?;
            let time = fields[1].parse().or_else(|_| fields[2].parse()).ok();
            Some(Listed { track, time, size: fields[4].parse().unwrap(), starts: fields[5].starts_with('K') })
        };
        String::from_utf8(output.stdout).unwrap().lines().filter_map(packet).collect()
    }

    /// The times of the pictures among `packets`, in the order they are stored in.
    fn picture_times(packets: &[Listed]) -> Vec<i64> {
        packets.iter().filter(|p| p.track == 0).map(|p| p.time.unwrap()).collect()
    }

    fn header(&self, file: &Path) -> MkvmergeIdent {
        self.env.run(|ctx| header(ctx, &self.ffprobe, file, &self.path("header.json"))).unwrap().unwrap()
    }

    /// The arguments that the engine will copy `raw` with, into `film.mkv.partial`.
    fn args(&self, raw: &Path, layout: &Layout) -> Vec<String> {
        self.args_into(&self.path("film.mkv.partial"), raw, layout)
    }

    /// The same into another file. Every track of the rip matched the scan.
    fn args_into(&self, to: &Path, raw: &Path, layout: &Layout) -> Vec<String> {
        let header = self.header(raw);
        let pairs = header.tracks.iter().map(|track| (u32::try_from(track.id).unwrap(), Some(track.id))).collect();
        let staged = VerifyReport { duration_ok: true, expected_seconds: 0.0, file_seconds: 0.0, chapters_ok: true,
            scan_chapters: 0, file_chapters: 0, tracks_ok: true, pairs, extra_tracks: Vec::new(),
            unknown_removed: Vec::new(), mismatches: Vec::new(), unchecked: Vec::new(), read_errors: Vec::new(),
            ok: true };
        final_args(to, layout, &staged, &header, raw).unwrap()
    }

    /// The copy of `raw` with `args`, and what it told of its progress.
    fn copy(&self, raw: &Path, args: &[String]) -> (Result<(), String>, Vec<f64>) {
        let told = Mutex::new(Vec::new());
        let bytes = std::fs::metadata(raw).unwrap().len();
        let copied = self.env.run_telling(&|done| told.lock().unwrap().push(done), |ctx| {
            copy_final(ctx, &self.ffmpeg, args, bytes, &self.path("copy.txt"))
        });
        (copied.unwrap(), told.into_inner().unwrap())
    }

    /// What the counts of the last copy say against the finished file.
    fn counted(&self, raw: &Path, pairs: &[TrackPair]) -> Vec<String> {
        count_differences(pairs, &self.header(raw), &copy_counts(&read(&self.path("copy.txt.stderr"))))
    }

    /// What the pieces of a film of `seconds` say against the finished file, that of the last copy. The lists of a film
    /// that is compared whole also hold as many packets as FFmpeg read and wrote (FM-R34).
    fn compared(&self, raw: &Path, pairs: &[TrackPair], seconds: u64) -> Vec<String> {
        let counts = copy_counts(&read(&self.path("copy.txt.stderr")));
        let mut said = Vec::new();
        for piece in pieces(seconds, pairs) {
            let list = |file: &Path, side: Side| {
                let tracks: Vec<(u32, StreamKind)> = pairs.iter().map(|pair| pair.on(side)).collect();
                let out = self.path("piece.txt");
                let run = |ctx: &ToolCtx| read_piece(ctx, &self.ffprobe, file, *piece, seconds, &tracks, &out);
                self.env.run(run).unwrap().unwrap()
            };
            let rip = list(raw, Side::Rip);
            let finished = list(&self.path("film.mkv.partial"), Side::Finished);
            if *piece == Piece::Whole {
                let lists = [(Side::Rip, &rip), (Side::Finished, &finished)];
                said.extend(lists.into_iter().filter_map(|(side, list)| miscounted(pairs, side, list, &counts)));
            }
            said.extend(piece_differences(pairs, *piece, seconds, &rip, &finished));
        }
        said
    }
}

/// A track of a layout with every mark off.
fn plain(stream: u32, kind: StreamKind) -> OutputTrack {
    OutputTrack { stream, kind, language: None, name: None, default: false, forced: false, hearing_impaired: false,
        original: false, commentary: false, visual_impaired: false }
}

/// The made-up film as most tests keep it: the pictures, the FLAC, the AC-3 before it and the text. The last sound
/// track is dropped.
fn swapped() -> Layout {
    let tracks = vec![plain(0, StreamKind::Video), plain(2, StreamKind::Audio), plain(1, StreamKind::Audio),
        plain(TEXT, StreamKind::Subtitles)];
    Layout { tracks, chapters_kept: true }
}

fn pairs(layout: &Layout) -> Vec<TrackPair> {
    let pair = |(track, finished): (&OutputTrack, u32)| TrackPair { rip: track.stream, finished, kind: track.kind };
    layout.tracks.iter().zip(0..).map(pair).collect()
}

/// No difference, in a comparison that shows the sentences when there is one.
const NONE: [&str; 0] = [];

/// FM-R10: pictures that are not stored in the order they are shown in keep their times, and nothing is left out before
/// the first packet that is marked as a place to start from. The first film begins at 2 s, which FFmpeg would move to 0
/// without `-copyts`. The second begins with pictures and TrueHD packets that are not marked.
#[test]
fn real_ffmpeg_keeps_every_time_of_reordered_pictures() {
    let Some(copying) = Copying::new("layer2-times") else { return };
    let unmarked = ["-bsf:v", r"noise=drop=lt(n\,4)", "-c:a:0", "truehd", "-bsf:a:0", r"noise=drop=lt(n\,5)"];
    // The AC-3 begins a few milliseconds before the rest, by the delay of FFmpeg's encoder.
    let late = ["-output_ts_offset", "2"];
    for (marked, options, begins) in [(true, &late[..], 1_900..=2_000), (false, &unmarked[..], -100..=0)] {
        let raw = copying.rip(&options.iter().map(|option| option.to_string()).collect::<Vec<_>>());
        let packets = copying.listed(&raw, Piece::Whole, 3);
        let first = packets.iter().filter_map(|p| p.time).min().unwrap();
        assert!(begins.contains(&first), "marked: {marked}: the film begins at {first} ms");
        assert!(!Copying::picture_times(&packets).is_sorted(), "the pictures are not stored as they are shown");
        for track in [0, 1] {
            assert_eq!(packets.iter().find(|p| p.track == track).unwrap().starts, marked, "track {track}");
        }
        let layout = swapped();
        assert_eq!(copying.copy(&raw, &copying.args(&raw, &layout)).0, Ok(()), "marked: {marked}");
        assert_eq!(copying.counted(&raw, &pairs(&layout)), NONE, "marked: {marked}");
        assert_eq!(copying.compared(&raw, &pairs(&layout), 3), NONE, "marked: {marked}");
    }
}

/// Order, languages, names, marks and chapters, with nothing of the rip's own names and marks left over (FM-R2, FM-R8).
#[test]
fn real_ffmpeg_writes_the_layout_and_ffprobe_reads_it_back() {
    let Some(copying) = Copying::new("layer2-layout") else { return };
    let own = [
        "-metadata:s:0", "title=Left over", "-metadata:s:1", "title=Left over", "-metadata:s:4", "title=Left over",
        "-disposition:0", "forced+original", "-disposition:1", "default+forced+hearing_impaired",
        "-disposition:2", "comment+visual_impaired", "-disposition:4", "default+original",
    ];
    let raw = copying.film(3, 25, &own.map(String::from));
    // The number, the codec, the language, the name, the marks and the channels of each track.
    let facts = |header: &MkvmergeIdent| -> Vec<serde_json::Value> {
        let fact = |track: &MkvTrack| {
            let marks: Vec<&str> = ["default_track", "forced_track", "flag_hearing_impaired", "flag_original",
                "flag_commentary", "flag_visual_impaired"]
                .into_iter().filter(|mark| track.properties[*mark] == json!(true)).collect();
            json!([track.id, track.codec, track.properties["language"], track.properties.get("track_name"), marks,
                track.properties.get("audio_channels")])
        };
        header.tracks.iter().map(fact).collect()
    };
    // What must not be left over is really there before the copy.
    assert_eq!(facts(&copying.header(&raw)), [
        json!([0, "MPEG-1/2", "und", "Left over", ["forced_track", "flag_original"], null]),
        json!([1, "AC-3", "fre", "Left over", ["default_track", "forced_track", "flag_hearing_impaired"], 2]),
        json!([2, "FLAC", "eng", null, ["flag_commentary", "flag_visual_impaired"], 1]),
        json!([3, "AC-3", "spa", null, [], 1]),
        json!([4, "SubRip/SRT", "eng", "Left over", ["default_track", "flag_original"], null]),
    ]);
    let named = |track: OutputTrack, language: &str, name: &str| {
        OutputTrack { language: Some(language.to_string()), name: Some(name.to_string()), ..track }
    };
    let mut layout = swapped();
    // The pictures get no mark at all, though they have two in the rip.
    let [_, flac, ac3, text] = &mut layout.tracks[..] else { panic!("four tracks") };
    *flac = OutputTrack { default: true, original: true, ..named(flac.clone(), "eng", "Main = Stereo") };
    *ac3 = OutputTrack { commentary: true, visual_impaired: true, ..named(ac3.clone(), "fra", "Commentary") };
    *text = OutputTrack { forced: true, hearing_impaired: true, ..named(text.clone(), "eng", "English (Forced)") };
    assert_eq!(copying.copy(&raw, &copying.args(&raw, &layout)).0, Ok(()));
    let finished = copying.header(&copying.path("film.mkv.partial"));
    assert_eq!(facts(&finished), [
        json!([0, "MPEG-1/2", "und", null, [], null]),
        json!([1, "FLAC", "eng", "Main = Stereo", ["default_track", "flag_original"], 1]),
        json!([2, "AC-3", "fre", "Commentary", ["flag_commentary", "flag_visual_impaired"], 2]),
        json!([3, "SubRip/SRT", "eng", "English (Forced)", ["forced_track", "flag_hearing_impaired"], null]),
    ]);
    // The header reads `fra` as `fre`, so the file itself is asked too.
    assert!(read(&copying.path("header.json")).contains(r#""language": "fre""#), "the file holds Matroska's code");
    assert_eq!(finished.chapters.iter().map(|edition| edition.num_entries).collect::<Vec<_>>(), [3]);
    let seconds = finished.container.properties.duration as f64 / 1e9;
    assert!((seconds - 3.0).abs() <= 2.0, "{seconds} s");

    // FM-R27: of a file that is none of its kinds it says so, whatever the exit code would mean.
    for (name, bytes) in [("text.mkv", &b"no film"[..]), ("empty.mkv", b"")] {
        let file = copying.path(name);
        std::fs::write(&file, bytes).unwrap();
        let read = copying.env.run(|ctx| header(ctx, &copying.ffprobe, &file, &copying.path("odd.json"))).unwrap();
        assert!(matches!(read, Err(HeaderError::Unreadable(_))), "{name}: {read:?}");
    }
}

/// FM-R7: FFmpeg writes over what a broken-off copy left, and tells its progress up to the end (FM-R11).
#[test]
fn real_ffmpeg_replaces_a_half_written_file() {
    let Some(copying) = Copying::new("layer2-half") else { return };
    let raw = copying.film(3, 25, &[]);
    let all = [StreamKind::Video, StreamKind::Audio, StreamKind::Audio, StreamKind::Audio, StreamKind::Subtitles];
    let layout = Layout { tracks: (0..).zip(all).map(|(k, kind)| plain(k, kind)).collect(), chapters_kept: true };
    let half = vec![0x5A_u8; 2_000_000];
    let partial = copying.scratch.write_path("film.mkv.partial", &half);
    let (copied, told) = copying.copy(&raw, &copying.args(&raw, &layout));
    assert_eq!(copied, Ok(()));
    let kinds: Vec<String> = copying.header(&partial).tracks.into_iter().map(|track| track.r#type).collect();
    assert_eq!(kinds, ["video", "audio", "audio", "audio", "subtitles"]);
    let bytes = std::fs::metadata(&partial).unwrap().len();
    assert!(bytes < half.len() as u64, "nothing of the old file is left behind the new one: {bytes} bytes");
    assert!(told.last().is_some_and(|last| (0.5..=1.0).contains(last)), "{told:?}");
}

/// `lazymkv-dev copy-proof --reads`: the copy into the null device reads, counts and refuses what the copy into a file
/// does. A run that looked at less would call a rip good that cannot be filed.
#[test]
fn real_ffmpeg_copies_into_the_null_device_as_into_a_file() {
    let Some(copying) = Copying::new("layer2-null") else { return };
    let layout = swapped();
    let raw = copying.rip(&[]);
    let mut counts = Vec::new();
    for to in [&copying.path("film.mkv.partial"), Path::new(NULL_DEVICE)] {
        let (copied, told) = copying.copy(&raw, &copying.args_into(to, &raw, &layout));
        assert_eq!(copied, Ok(()), "{}", to.display());
        assert_eq!(copying.counted(&raw, &pairs(&layout)), NONE, "{}", to.display());
        // Without the size, which tells that the copy moves on, a long one would be killed.
        assert!(told.last().is_some_and(|last| (0.5..=1.0).contains(last)), "{}: {told:?}", to.display());
        counts.push(copy_counts(&read(&copying.path("copy.txt.stderr"))));
    }
    assert_eq!(counts[0], counts[1]);
    // The 41st packet of the first sound track gets a time 1 ms before that of the 40th. FFmpeg's writer would not
    // take a decoding time that steps back, so all of these lie earlier.
    let back = ["-bsf:a:0", r"setts=pts=if(eq(N\,40)\,PREV_OUTPTS-0.001/TB\,PTS):dts=PTS-0.5/TB",
        "-avoid_negative_ts", "disabled"];
    let raw = copying.film(3, 25, &back.map(String::from));
    let packets = copying.listed(&raw, Piece::Whole, 3);
    let times: Vec<i64> = packets.iter().filter(|p| p.track == 1).map(|p| p.time.unwrap()).collect();
    let steps: Vec<i64> = times.windows(2).map(|two| two[1] - two[0]).filter(|step| *step <= 0).collect();
    assert_eq!(steps, [-1], "one packet steps back");
    for to in [&copying.path("film.mkv.partial"), Path::new(NULL_DEVICE)] {
        let (copied, _) = copying.copy(&raw, &copying.args_into(to, &raw, &layout));
        assert!(copied.as_ref().is_err_and(|why| says_a_time_changed(why)), "{}: {copied:?}", to.display());
    }
}

/// Step 10's file: a packed PGS track as in a rip, and one with each picture spread over several blocks, which
/// FFmpeg's writer would join without `-autobsf` (FM-R10).
#[test]
fn real_ffmpegs_subtitle_file_reads_as_the_source() {
    let Some(copying) = Copying::new("layer2-subtitles") else { return };
    let track = |number: u64, encoding: MksEncoding| MksTrack { number, kind: 17, codec_id: CODEC_PGS.to_string(),
        codec_private: Vec::new(), language: "eng".to_string(), encoding };
    let palette = [(1u8, [235u8, 128, 128, 255])];
    let mut blocks = Vec::new();
    for (k, time) in [1_000i64, 2_500, 4_000, 61_103].into_iter().enumerate() {
        let picture = pgs_display_set((1920, 1080), &[(0, 10, 10, 600 - 100 * k as u32, 80, 1)], &palette);
        blocks.push(MksBlock { group: k % 2 == 0, ..MksBlock::new(1, time, picture.clone()) });
        // A segment of PGS is a kind, a length in two bytes and as many bytes.
        let mut rest = &picture[..];
        while !rest.is_empty() {
            let (segment, others) = rest.split_at(3 + usize::from(u16::from_be_bytes([rest[1], rest[2]])));
            blocks.push(MksBlock::new(2, time, segment.to_vec()));
            rest = others;
        }
    }
    let source = mks(&[track(1, MksEncoding::Zlib), track(2, MksEncoding::None)], &blocks, &MksShape::default());
    let raw = copying.scratch.write_path("raw.mkv", &source);
    let evidence = copying.path("t00.mks");
    let args = evidence_args(&evidence, &[1, 0], &raw);
    let copied = copying.env.run(|ctx| copy_subtitles(ctx, &copying.ffmpeg, &args, CEILING, &copying.path("copy.txt")));
    assert_eq!(copied.unwrap(), Ok(()));
    let written = std::fs::read(&evidence).unwrap();
    let listing = |file: &Path, track: usize| {
        let out = copying.path("packets.json");
        let args = packets_args(track as i64, file);
        assert_eq!(copying.env.run(|ctx| packets(ctx, &copying.ffprobe, &args, &out, CEILING)).unwrap(), Ok(()));
        let listed: PacketsFile = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
        let facts = listed.packets().iter().map(|p| [text(&p.pts_time), text(&p.duration_time), text(&p.size)]);
        facts.collect::<Vec<_>>()
    };
    for (in_source, in_evidence, count) in [(0, 1, 4), (1, 0, 20)] {
        let wanted = read_stream(&source, in_source).unwrap();
        let found = read_stream(&written, in_evidence).unwrap();
        assert_eq!(wanted.blocks.len(), count, "the made-up track {in_source}");
        assert!(found.blocks == wanted.blocks, "track {in_source}: the reader finds other blocks in the copy");
        assert_eq!((found.codec, &found.codec_id), (wanted.codec, &wanted.codec_id));
        let packets = listing(&raw, in_source);
        assert_eq!(packets.len(), count);
        assert_eq!(listing(&evidence, in_evidence), packets, "track {in_source}");
    }
}

/// A made-up rip with one VC-1 track, as Matroska holds it from a disc: under the codec of Windows' video files, with
/// `WVC1` and the disc's two headers in its private data. One picture for each of `times`, in milliseconds, in that
/// order; its bytes are no real picture.
fn vc1_film(times: &[i16]) -> Vec<u8> {
    let element = |id: &[u8], body: &[u8]| {
        let size = 0x1000_0000 | u32::try_from(body.len()).unwrap();
        [id, &size.to_be_bytes(), body].concat()
    };
    let number = |id: &[u8], value: u8| element(id, &[value]);
    // The sequence header and the entry point of a picture of 64 x 36.
    let headers = [0x00, 0x00, 0x00, 0x01, 0x0F, 0xDB, 0xFE, 0x01, 0xF0, 0x11, 0x18, 0x80, 0x00, 0x00, 0x01, 0x0E, 0x5C,
        0x60, 0x80];
    // The size of it all, 64 x 36, one plane of 24 bits, the codec, the bytes of a picture and four empty fields.
    let fields = [40 + headers.len() as u32, 64, 36, 1 | (24 << 16), u32::from_le_bytes(*b"WVC1"), 64 * 36 * 3,
        0, 0, 0, 0];
    let private = [&fields.map(u32::to_le_bytes).concat()[..], &headers].concat();
    let video = [number(&[0xB0], 64), number(&[0xBA], 36)].concat();
    let track = [number(&[0xD7], 1), number(&[0x73, 0xC5], 1), number(&[0x83], 1),
        element(&[0x86], b"V_MS/VFW/FOURCC"), element(&[0x63, 0xA2], &private), element(&[0xE0], &video)].concat();
    let mut cluster = number(&[0xE7], 0);
    for (k, time) in times.iter().enumerate() {
        let starts = if k == 0 { 0x80 } else { 0 };
        let picture = [0x00, 0x00, 0x01, 0x0D, k as u8 + 1, 0x55, 0x66, 0x77];
        cluster.extend(element(&[0xA3], &[&[0x81][..], &time.to_be_bytes(), &[starts], &picture].concat()));
    }
    let segment = [
        element(&[0x15, 0x49, 0xA9, 0x66], &element(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes())),
        element(&[0x16, 0x54, 0xAE, 0x6B], &element(&[0xAE], &track)),
        element(&[0x1F, 0x43, 0xB6, 0x75], &cluster),
    ].concat();
    let ebml = [element(&[0x42, 0x82], b"matroska"), number(&[0x42, 0x87], 4), number(&[0x42, 0x85], 2)].concat();
    [element(&[0x1A, 0x45, 0xDF, 0xA3], &ebml), element(&[0x18, 0x53, 0x80, 0x67], &segment)].concat()
}

/// FM-R12: FFmpeg takes the times of a VC-1 track for decoding times. In that order they come out as they are; in the
/// order of showing the copy fails, and nothing wrong is filed.
#[test]
fn real_ffmpeg_copies_vc1_by_the_stored_times() {
    let Some(copying) = Copying::new("layer2-vc1") else { return };
    let layout = Layout { tracks: vec![plain(0, StreamKind::Video)], chapters_kept: true };
    let decoded = [0, 42, 83, 125, 167, 209, 250];
    let raw = copying.scratch.write_path("raw.mkv", vc1_film(&decoded));
    assert_eq!(copying.header(&raw).tracks[0].codec, "VC-1");
    assert_eq!(copying.copy(&raw, &copying.args(&raw, &layout)).0, Ok(()));
    assert_eq!(copying.counted(&raw, &pairs(&layout)), NONE);
    assert_eq!(copying.compared(&raw, &pairs(&layout), 1), NONE);
    let finished = copying.path("film.mkv.partial");
    assert_eq!(copying.header(&finished).tracks[0].codec, "VC-1");
    assert_eq!(Copying::picture_times(&copying.listed(&finished, Piece::Whole, 1)), decoded.map(i64::from));
    let shown = copying.scratch.write_path("shown.mkv", vc1_film(&[0, 125, 42, 83, 250, 167, 209]));
    let (copied, _) = copying.copy(&shown, &copying.args(&shown, &layout));
    assert!(copied.as_ref().is_err_and(|why| says_a_time_changed(why)), "{copied:?}");
}

/// FM-R26: an extra keeps every track of its rip, also one with two kinds of picture. MPEG-2 pictures that are not
/// stored as they are shown need the filter, VC-1 ones must not have it, and both keep their times. A full FFmpeg finds
/// the order of decoding by itself, so its decoders are shut out here, as in `the_check_sees_what_changed`.
#[test]
fn real_ffmpeg_copies_two_kinds_of_picture() {
    let Some(copying) = Copying::new("layer2-two-pictures") else { return };
    copying.film(3, 25, &[]);
    copying.scratch.write_path("vc1.mkv", vc1_film(&[0, 42, 83, 125, 167, 209, 250]));
    let both = ["-v", "error", "-nostdin", "-y", "-i", "raw.mkv", "-fflags", "+noparse", "-i", "vc1.mkv", "-map", "0",
        "-map", "1", "-c", "copy", "-copyts", "both.mkv"];
    let output = Command::new(&copying.full).current_dir(&copying.scratch.0).args(both).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let raw = copying.path("both.mkv");
    let vc1 = TEXT + 1;
    let codecs: Vec<String> = copying.header(&raw).tracks.into_iter().map(|track| track.codec).collect();
    assert_eq!((codecs[0].as_str(), codecs[vc1 as usize].as_str()), ("MPEG-1/2", "VC-1"));
    assert!(!Copying::picture_times(&copying.listed(&raw, Piece::Whole, 3)).is_sorted());
    for order in [[0, 1, vc1], [vc1, 1, 0]] {
        let kind = |stream: u32| if stream == 1 { StreamKind::Audio } else { StreamKind::Video };
        let layout = Layout { tracks: order.map(|stream| plain(stream, kind(stream))).to_vec(), chapters_kept: true };
        let mut args = copying.args(&raw, &layout);
        let input = args.iter().position(|arg| arg == "-i").unwrap();
        args.splice(input..input, ["-codec_whitelist", "none"].map(String::from));
        assert_eq!(copying.copy(&raw, &args).0, Ok(()), "{order:?}");
        assert_eq!(copying.counted(&raw, &pairs(&layout)), NONE, "{order:?}");
        assert_eq!(copying.compared(&raw, &pairs(&layout), 3), NONE, "{order:?}");
    }
}

/// FM-R26: an extra of sound alone, with a text beside it. The quick check asks for pictures, so the packets of the
/// whole files are compared here.
#[test]
fn real_ffmpeg_copies_a_title_without_pictures() {
    let Some(copying) = Copying::new("layer2-sound-alone") else { return };
    let raw = copying.film(3, 25, &["-vn".to_string()]);
    let kinds: Vec<String> = copying.header(&raw).tracks.into_iter().map(|track| track.r#type).collect();
    assert_eq!(kinds, ["audio", "audio", "audio", "subtitles"]);
    let tracks = vec![plain(1, StreamKind::Audio), plain(0, StreamKind::Audio), plain(3, StreamKind::Subtitles)];
    let layout = Layout { tracks, chapters_kept: true };
    assert_eq!(copying.copy(&raw, &copying.args(&raw, &layout)).0, Ok(()));
    assert_eq!(copying.counted(&raw, &pairs(&layout)), NONE);
    let finished = copying.path("film.mkv.partial");
    let packets = |file: &Path, track: u32| {
        let of_the_track = copying.listed(file, Piece::Whole, 3).into_iter().filter(|p| p.track == track);
        of_the_track.map(|p| (p.time, p.size, p.starts)).collect::<Vec<_>>()
    };
    for pair in pairs(&layout) {
        let wanted = packets(&raw, pair.rip);
        assert!(!wanted.is_empty(), "track {} of the rip has no packets", pair.rip);
        assert_eq!(packets(&finished, pair.finished), wanted, "track {} of the rip", pair.rip);
    }
    // FM-R33: it is compared whole, also when it is as long as a film.
    assert_eq!(copying.compared(&raw, &pairs(&layout), 300), NONE);
}

/// Whether the sentence of a failed copy names one of FFmpeg's two texts about times (FM-R17). The exit code before it
/// is another one on Windows.
fn says_a_time_changed(why: &str) -> bool {
    why.contains("replacing by guess") || why.contains("Non-monotonic DTS")
}

/// FM-R18 with the real jumps: five minutes, so three pieces, with the sound tracks at other places in the finished
/// file.
#[test]
fn real_ffprobe_reads_the_same_pieces_of_both_files() {
    let Some(copying) = Copying::new("layer2-pieces") else { return };
    let raw = copying.film(300, 10, &["-g", "10"].map(String::from));
    let layout = swapped();
    assert_eq!(copying.copy(&raw, &copying.args(&raw, &layout)).0, Ok(()));
    assert_eq!(copying.compared(&raw, &pairs(&layout), 300), NONE);
    assert_eq!(pieces(300, &pairs(&layout)), [Piece::Start, Piece::Middle, Piece::End]);
    // Where the first and the last picture of each piece may lie, and the part that is compared, in seconds.
    for (piece, first, last, part) in [
        (Piece::Start, 0..=0, 50..=61, 0..50),
        (Piece::Middle, 110..=120, 175..=181, 130..170),
        (Piece::End, 230..=240, 299..=300, 250..300),
    ] {
        for (file, tracks) in [(&raw, [0, 2, 1, TEXT]), (&copying.path("film.mkv.partial"), [0, 1, 2, 3])] {
            let packets = copying.listed(file, piece, 300);
            let times = Copying::picture_times(&packets);
            let (from, to) = (times.iter().min().unwrap() / 1000, times.iter().max().unwrap() / 1000);
            assert!(first.contains(&from) && last.contains(&to), "{piece:?} holds {from} s to {to} s");
            // No difference in a track says nothing when there was nothing of it to compare.
            for track in tracks {
                let compared = |p: &Listed| p.track == track && p.time.is_some_and(|ms| part.contains(&(ms / 1000)));
                assert!(packets.iter().any(compared), "{piece:?} compares nothing of track {track}");
            }
        }
    }
}

/// Each part of the quick check, and FFmpeg's own words, against a copy that is wrong in the way it is there for.
#[test]
fn the_check_sees_what_changed() {
    let Some(copying) = Copying::new("layer2-changed") else { return };
    let raw = copying.rip(&[]);
    let layout = swapped();
    let pairs = pairs(&layout);
    let good = copying.args(&raw, &layout);
    let filter = good.iter().position(|arg| arg == "-bsf:v:0").unwrap();

    let mut short = good.clone();
    short.splice(good.len() - 1..good.len() - 1, ["-t", "2"].map(String::from));
    assert_eq!(copying.copy(&raw, &short).0, Ok(()));
    let said = copying.counted(&raw, &pairs);
    assert_eq!(said.len(), 4, "{said:?}");
    assert!(said[0].starts_with("track 1 (video): 75 packets in the rip, "), "{said:?}");

    let mut late = good.clone();
    late[filter + 1] = good[filter + 1].replacen("pts=PTS:", "pts=PTS+40:", 1);
    assert_ne!(late, good);
    assert_eq!(copying.copy(&raw, &late).0, Ok(()));
    assert_eq!(copying.counted(&raw, &pairs), NONE);
    assert_eq!(copying.compared(&raw, &pairs, 3), ["track 1 (video): the times differ from 0:00:00 on"]);

    assert_eq!(copying.copy(&raw, &good).0, Ok(()));
    let mut other = pairs.clone();
    (other[1].rip, other[2].rip) = (pairs[2].rip, pairs[1].rip);
    assert_eq!(copying.compared(&raw, &other, 3),
        ["track 2 (audio): the packets at 0:00:00 differ", "track 3 (audio): the packets at 0:00:00 differ"]);

    // Without a decoder, as lazymkv's own FFmpeg is for pictures, the filter alone keeps the times. A full FFmpeg finds
    // the order of decoding by itself, so its decoders are shut out here.
    let mut blind = good.clone();
    let input = good.iter().position(|arg| arg == "-i").unwrap();
    blind.splice(input..input, ["-codec_whitelist", "none"].map(String::from));
    assert_eq!(copying.copy(&raw, &blind).0, Ok(()));
    blind.drain(filter + 2..filter + 4);
    let (copied, _) = copying.copy(&raw, &blind);
    assert!(copied.as_ref().is_err_and(|why| says_a_time_changed(why)), "{copied:?}");
}

/// The checksums that tell which extras repeat: the programs that ship give one for every kind of track, VC-1 too, for
/// which they have no parser.
#[test]
fn real_ffmpeg_gives_a_checksum_for_every_track() {
    let Some(copying) = Copying::new("layer2-track-hashes") else { return };
    let hashes = |raw: &Path, tracks: &[i64]| {
        let (args, out) = (track_hash_args(raw, tracks), copying.path("hashes.txt"));
        let ran = copying.env.run(|ctx| run_ffmpeg(ctx, &copying.ffmpeg, &args, &out, None, CEILING)).unwrap();
        ran.unwrap_or_else(|why| panic!("{why}: {}", read(&copying.path("hashes.txt.stderr"))));
        track_hashes(&read(&out), tracks).unwrap()
    };
    let raw = copying.rip(&[]);
    let all: Vec<i64> = (0..=i64::from(TEXT)).collect();
    let found = hashes(&raw, &all);
    assert_eq!(found.values().collect::<BTreeSet<_>>().len(), all.len(), "five tracks, five checksums");
    assert_eq!(hashes(&raw, &[3, 0]), BTreeMap::from([(0, found[&0].clone()), (3, found[&3].clone())]));
    let vc1 = copying.scratch.write_path("vc1.mkv", vc1_film(&[0, 42, 83]));
    assert_eq!(hashes(&vc1, &[0]).len(), 1);
}
