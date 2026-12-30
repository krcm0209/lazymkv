//! The mkvmerge and ffprobe drivers against the stand-in (design parts 5.3, 5.7, 5.11; Ruling S12), step 10's
//! extraction and packet listing, the header read and the shared ways of running a tool (FM-3), and call 24's size
//! cross-check against the runner's own ffprobe.

use lazymkv_core::ipc::{OutputStream, CANCELLED};
use lazymkv_core::job::Tool;
use lazymkv_core::recording::files::PacketsFile;
use lazymkv_core::subtitle::bitmap::mkv::read_stream;
use lazymkv_core::subtitle::bitmap::CODEC_PGS;
use lazymkv_core::testsupport::mks::{mks, pgs_display_set, MksBlock, MksEncoding, MksShape, MksTrack};
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_platform::fakes::FakeHost;
use lazymkv_engine::testkit::{ci_factor, BusyRetry};
use lazymkv_platform::StdProcessGuard;
use lazymkv_tools::mkvmerge::STALLED;
use lazymkv_tools::{
    cut_short, exe_name, extract, extract_args, header, header_args, ident, packets, packets_args, probe, remux,
    run_while_moving, with_suffix, CancelToken, HeaderError, Keep, Limits, Moving, ToolCtx,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EXE: &str = std::env::consts::EXE_SUFFIX;
/// A ceiling no healthy packet listing comes near (T35-R11).
const CEILING: Duration = Duration::from_secs(60);
const IDENT: &str = r#"{"container":{"properties":{"duration":7150000000000}},"tracks":[{"id":0,"type":"video","codec":"MPEG-H/HEVC/H.265","properties":{"language":"und"}},{"id":1,"type":"audio","codec":"DTS-HD Master Audio","properties":{"language":"eng","audio_channels":6}}],"chapters":[{"num_entries":12}]}
"#;

fn stand_in(scratch: &Scratch, stem: &str, scenario: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let program = scratch.0.join("tools").join(format!("{stem}{EXE}"));
    scratch.write(&format!("tools/{stem}.json"), scenario);
    for (name, bytes) in files {
        scratch.write(&format!("tools/{name}"), bytes);
    }
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &program).unwrap();
    program
}

struct Env { host: FakeHost, limits: Limits, cancel: CancelToken, progress: Mutex<Vec<f64>> }

impl Env {
    fn new() -> Env {
        Env {
            host: FakeHost::new("2026-10-23", 1_800_000_000),
            limits: Limits { header: Duration::from_secs(120), scan: Duration::from_secs(60),
                exit_wait: Duration::from_secs(60), after_kill: Duration::from_millis(10),
                stall: Duration::from_secs(60), no_line: Duration::from_secs(60), read_error_rate: 20,
                read_errors: Duration::from_secs(60) },
            cancel: CancelToken::default(),
            progress: Mutex::new(Vec::new()),
        }
    }

    /// Cancels after 30 s times `ci_factor`, so that a broken kill fails the test instead of hanging it (as
    /// `makemkv_driver`'s does).
    fn watchdog(&self) {
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(30) * ci_factor());
            cancel.cancel();
        });
    }

    fn run<R>(&self, f: impl FnOnce(&ToolCtx) -> R) -> R {
        let on_output = |_: OutputStream, _: &str| {};
        let on_progress = |fraction: f64| self.progress.lock().unwrap().push(fraction);
        let guard = BusyRetry(StdProcessGuard);
        let ctx = ToolCtx { guard: &guard, host: &self.host, limits: &self.limits, cancel: self.cancel.clone(),
            on_output: &on_output, on_progress: &on_progress };
        f(&ctx)
    }
}

#[test]
fn ident_accepts_exit_0_and_exit_1() {
    let scratch = Scratch::new("ident-0-1");
    let env = Env::new();
    let program = stand_in(&scratch, "mkvmerge", r#"{"responses":[
        {"args_contain":["-J","a.mkv"],"stdout":"ident.json"},
        {"args_contain":["-J","b.mkv"],"stdout":"ident.json","exit_code":1}]}"#, &[("ident.json", IDENT.as_bytes())]);
    for name in ["a.mkv", "b.mkv"] {
        let out = scratch.0.join(format!("job/{name}.json"));
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        let read = env.run(|ctx| ident(ctx, &program, &scratch.0.join(name), &out)).unwrap().unwrap();
        assert_eq!(read.tracks.len(), 2, "{name}");
        assert_eq!(read.container.properties.duration, 7_150_000_000_000);
        assert_eq!(fs::read_to_string(&out).unwrap(), IDENT);
    }
}

#[test]
fn ident_refuses_another_exit_code() {
    let scratch = Scratch::new("ident-2");
    let env = Env::new();
    let program = stand_in(&scratch, "mkvmerge",
        r#"{"responses":[{"args_contain":["-J"],"stdout":"ident.json","exit_code":2}]}"#, &[("ident.json", IDENT.as_bytes())]);
    let out = scratch.0.join("job/mkvmerge.json");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    assert_eq!(env.run(|ctx| ident(ctx, &program, &scratch.0.join("t.mkv"), &out)).unwrap().unwrap_err(),
        "mkvmerge -J exited with code 2");
}

#[test]
fn an_ident_past_the_header_limit_fails_saying_so() {
    let scratch = Scratch::new("ident-limit");
    let mut env = Env::new();
    env.limits.header = Duration::from_millis(300);
    env.limits.after_kill = Duration::from_millis(300);
    env.watchdog();
    let program = stand_in(&scratch, "mkvmerge",
        r#"{"responses":[{"args_contain":["-J"],"stdout":"ident.json","hang_after_line":0}]}"#, &[("ident.json", IDENT.as_bytes())]);
    let out = scratch.0.join("job/mkvmerge.json");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let started = Instant::now();
    let result = env.run(|ctx| ident(ctx, &program, &scratch.0.join("t.mkv"), &out)).unwrap();
    assert!(result.unwrap_err().starts_with("mkvmerge -J did not finish within"));
    assert!(started.elapsed() >= Duration::from_millis(600), "the driver returned before limits.after_kill (S56)");
}

#[test]
fn remux_progress_lines_reach_the_progress_callback() {
    let scratch = Scratch::new("remux");
    let env = Env::new();
    let program = stand_in(&scratch, "mkvmerge", r#"{"responses":[{"args_contain":["--gui-mode","-o"],"stdout":"remux.txt",
        "creates":[{"arg_after":"-o","copy_from":"placeholder.mkv"}]}]}"#,
        &[("remux.txt", b"#GUI#progress 45%\n#GUI#warning synthetic\n#GUI#progress 100%\n"), ("placeholder.mkv", b"placeholder bytes")]);
    let partial = scratch.0.join("lib/.lazymkv-partial/j-1-t00-00800.mkv.partial");
    fs::create_dir_all(partial.parent().unwrap()).unwrap();
    let args = vec!["--gui-mode".to_string(), "-o".to_string(), partial.display().to_string(), "raw.mkv".to_string()];
    let out = scratch.0.join("job/t00-00800/remux-mkvmerge.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    assert_eq!(env.run(|ctx| remux(ctx, &program, &args, &out)).unwrap(), Ok(()));
    assert_eq!(*env.progress.lock().unwrap(), vec![0.45, 1.0]);
    assert_eq!(fs::read(&partial).unwrap(), b"placeholder bytes");
}

#[test]
fn a_remux_accepts_exit_1_and_refuses_exit_2() {
    let scratch = Scratch::new("remux-exit");
    let env = Env::new();
    let program = stand_in(&scratch, "mkvmerge", r#"{"responses":[
        {"args_contain":["--gui-mode","one.partial"],"exit_code":1},
        {"args_contain":["--gui-mode","two.partial"],"exit_code":2}]}"#, &[]);
    let out = scratch.0.join("job/remux-mkvmerge.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let args = |name: &str| vec!["--gui-mode".to_string(), "-o".to_string(), name.to_string(), "raw.mkv".to_string()];
    assert_eq!(env.run(|ctx| remux(ctx, &program, &args("one.partial"), &out)).unwrap(), Ok(()));
    assert_eq!(env.run(|ctx| remux(ctx, &program, &args("two.partial"), &out)).unwrap(),
        Err("mkvmerge exited with code 2".to_string()));
}

#[test]
fn a_probe_parses_the_streams() {
    let scratch = Scratch::new("probe");
    let env = Env::new();
    let streams = br#"{"streams":[{"index":0,"codec_type":"video","codec_name":"hevc"},{"index":1,"codec_type":"audio","codec_name":"dts","profile":"DTS-HD MA"}],"format":{"duration":"7150.000000"}}
"#;
    let program = stand_in(&scratch, "ffprobe", r#"{"responses":[{"args_contain":["-show_streams"],"stdout":"streams.json"}]}"#,
        &[("streams.json", streams)]);
    let out = scratch.0.join("job/t00-00800/ffprobe-streams.json");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let read = env.run(|ctx| probe(ctx, &program, &scratch.0.join("raw.mkv"), &out)).unwrap().unwrap();
    assert_eq!(read.streams.len(), 2);
    assert_eq!(read.streams[1].codec_name.as_deref(), Some("dts"));
    assert_eq!(read.streams[1].profile.as_deref(), Some("DTS-HD MA"));
    assert_eq!(fs::read(&out).unwrap(), streams);
}

const PACKETS: &str = r#"{"packets":[{"pts_time":"1.000000","duration_time":"2.000000","size":"2029"}]}
"#;

#[test]
fn extraction_progress_lines_reach_the_progress_callback() {
    let scratch = Scratch::new("extract");
    let env = Env::new();
    let program = stand_in(&scratch, "mkvmerge", r#"{"responses":[{"args_contain":["--gui-mode","-D","-A","-s"],
        "stdout":"extract.txt","creates":[{"arg_after":"-o","copy_from":"evidence.mks"}]}]}"#,
        &[("extract.txt", b"#GUI#progress 50%\n#GUI#progress 100%\n"), ("evidence.mks", b"made-up evidence bytes")]);
    let evidence = scratch.0.join("staging/j/evidence/t00.mks");
    fs::create_dir_all(evidence.parent().unwrap()).unwrap();
    let args = extract_args(&evidence, &[3, 4], &scratch.0.join("raw.mkv"));
    let out = scratch.0.join("job/t00/evidence-mkvmerge.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    assert_eq!(env.run(|ctx| extract(ctx, &program, &args, &out)).unwrap(), Ok(()));
    assert_eq!(*env.progress.lock().unwrap(), vec![0.5, 1.0]);
    assert_eq!(fs::read(&evidence).unwrap(), b"made-up evidence bytes");
}

#[test]
fn an_extraction_accepts_exit_1_and_refuses_exit_2() {
    let scratch = Scratch::new("extract-exit");
    let env = Env::new();
    let program = stand_in(&scratch, "mkvmerge", r#"{"responses":[
        {"args_contain":["-s","one.mks"],"exit_code":1},
        {"args_contain":["-s","two.mks"],"exit_code":2}]}"#, &[]);
    let out = scratch.0.join("job/t00/evidence-mkvmerge.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let args = |name: &str| extract_args(std::path::Path::new(name), &[3], std::path::Path::new("raw.mkv"));
    assert_eq!(env.run(|ctx| extract(ctx, &program, &args("one.mks"), &out)).unwrap(), Ok(()));
    assert_eq!(env.run(|ctx| extract(ctx, &program, &args("two.mks"), &out)).unwrap(),
        Err("mkvmerge exited with code 2".to_string()));
}

#[test]
fn a_packet_listing_keeps_ffprobes_json_and_refuses_another_exit_code() {
    let scratch = Scratch::new("packets");
    let env = Env::new();
    let program = stand_in(&scratch, "ffprobe", r#"{"responses":[
        {"args_contain":["s:0","packet=pts_time"],"stdout":"packets.json"},
        {"args_contain":["s:1","packet=pts_time"],"exit_code":1}]}"#, &[("packets.json", PACKETS.as_bytes())]);
    let evidence = scratch.0.join("t00.mks");
    let out = |n: i64| scratch.0.join(format!("job/t00/subs/sub-{n}.packets.json"));
    fs::create_dir_all(out(0).parent().unwrap()).unwrap();
    assert_eq!(env.run(|ctx| packets(ctx, &program, &packets_args(0, &evidence), &out(0), CEILING)).unwrap(), Ok(()));
    assert_eq!(fs::read_to_string(out(0)).unwrap(), PACKETS);
    assert_eq!(env.run(|ctx| packets(ctx, &program, &packets_args(1, &evidence), &out(1), CEILING)).unwrap(),
        Err("ffprobe exited with code 1".to_string()));
}

// ---- mkvmerge without a progress line, and the packet listing's ceiling (T35-R10, T35-R11) ----

/// The remux's arguments for a partial file in `scratch`, its capture file, and the folders both need.
fn remux_files(scratch: &Scratch) -> (Vec<String>, PathBuf) {
    let partial = scratch.0.join("lib/.lazymkv-partial/j-1-t00-00800.mkv.partial");
    fs::create_dir_all(partial.parent().unwrap()).unwrap();
    let args = vec!["--gui-mode".to_string(), "-o".to_string(), partial.display().to_string(), "raw.mkv".to_string()];
    let out = scratch.0.join("job/t00-00800/remux-mkvmerge.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    (args, out)
}

/// The shape of `movie-direct-remux-hang`: the remux prints no line and hangs until killed.
const REMUX_HANG: &str = r#"{"responses":[{"args_contain":["--gui-mode","-o"],"hang_after_line":0,
    "creates":[{"arg_after":"-o","copy_from":"placeholder.mkv"}]}]}"#;

/// T35-R10 and T35-E5: a remux that prints no `#GUI#progress` line for `no_line` since its start is killed, gives
/// sentence 11 and pauses after the kill (S56).
#[test]
fn a_remux_without_a_progress_line_is_killed_after_the_stall_limit() {
    let scratch = Scratch::new("remux-stalled");
    let mut env = Env::new();
    env.limits.no_line = Duration::from_millis(300);
    env.limits.after_kill = Duration::from_millis(300);
    env.watchdog();
    let program = stand_in(&scratch, "mkvmerge", REMUX_HANG, &[("placeholder.mkv", b"placeholder bytes")]);
    let (args, out) = remux_files(&scratch);
    let started = Instant::now();
    assert_eq!(env.run(|ctx| remux(ctx, &program, &args, &out)).unwrap(), Err(STALLED.to_string()));
    assert_eq!(STALLED, "mkvmerge printed no progress line for stall_timeout_s and was killed");
    assert!(!env.cancel.is_cancelled(), "the stall rule killed the run, not the test's cancel");
    assert!(started.elapsed() >= Duration::from_millis(600), "the driver returned before limits.after_kill (S56)");
}

/// T35-R10: each `#GUI#progress` line starts the count again, so a remux slower than `no_line` in all but never
/// silent that long is not killed. The shape of `movie-direct-remux-slow` (T35-E6): `#GUI#progress 10%`, then five
/// pauses of 500 ms with a progress line after each, then a normal ending. One more pause of 500 ms comes before the
/// first line, so the first progress line comes late but inside the limit (review focus 5). `no_line` is ten times the
/// longest gap.
#[test]
fn a_remux_that_keeps_printing_progress_is_not_killed() {
    let scratch = Scratch::new("remux-slow");
    let mut env = Env::new();
    env.limits.no_line = Duration::from_secs(5);
    env.watchdog();
    let pauses: Vec<String> = (0..=5).map(|line| format!(r#"{{"after_line":{line},"ms":500}}"#)).collect();
    let scenario = format!(
        r#"{{"responses":[{{"args_contain":["--gui-mode","-o"],"stdout":"remux.txt","pauses":[{}],
        "creates":[{{"arg_after":"-o","copy_from":"placeholder.mkv"}}]}}]}}"#,
        pauses.join(",")
    );
    let lines: String = (1..=6).map(|tenth| format!("#GUI#progress {}%\n", tenth * 10)).collect();
    let program = stand_in(&scratch, "mkvmerge", &scenario,
        &[("remux.txt", lines.as_bytes()), ("placeholder.mkv", b"placeholder bytes")]);
    let (args, out) = remux_files(&scratch);
    let started = Instant::now();
    assert_eq!(env.run(|ctx| remux(ctx, &program, &args, &out)).unwrap(), Ok(()));
    assert!(started.elapsed() >= Duration::from_secs(3), "{:?}", started.elapsed());
    assert_eq!(*env.progress.lock().unwrap(), vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
}

/// T35-R10: step 10's extraction takes the same rule as the remux.
#[test]
fn an_extraction_without_a_progress_line_is_killed_after_the_stall_limit() {
    let scratch = Scratch::new("extract-stalled");
    let mut env = Env::new();
    env.limits.no_line = Duration::from_millis(300);
    env.watchdog();
    let program = stand_in(&scratch, "mkvmerge", r#"{"responses":[{"args_contain":["--gui-mode","-D","-A","-s"],
        "stdout":"extract.txt","hang_after_line":1}]}"#, &[("extract.txt", b"#GUI#warning synthetic\n")]);
    let evidence = scratch.0.join("staging/j/evidence/t00.mks");
    fs::create_dir_all(evidence.parent().unwrap()).unwrap();
    let args = extract_args(&evidence, &[3], &scratch.0.join("raw.mkv"));
    let out = scratch.0.join("job/t00/evidence-mkvmerge.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    assert_eq!(env.run(|ctx| extract(ctx, &program, &args, &out)).unwrap(), Err(STALLED.to_string()));
    assert!(!env.cancel.is_cancelled());
}

/// The owner's cancel of a remux is a cancel, not the stall rule's kill, and pauses after the kill (S56).
#[test]
fn a_cancelled_remux_is_cancelled_and_not_stalled() {
    let scratch = Scratch::new("remux-cancel");
    let mut env = Env::new();
    env.limits.after_kill = Duration::from_millis(300);
    let program = stand_in(&scratch, "mkvmerge", REMUX_HANG, &[("placeholder.mkv", b"placeholder bytes")]);
    let (args, out) = remux_files(&scratch);
    let delay = Duration::from_millis(200) * ci_factor();
    let later = env.cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        later.cancel();
    });
    let started = Instant::now();
    assert_eq!(env.run(|ctx| remux(ctx, &program, &args, &out)).unwrap(), Err(CANCELLED.to_string()));
    assert!(started.elapsed() >= delay + Duration::from_millis(300), "the driver returned before limits.after_kill");
}

/// T35-R11: a packet listing past its ceiling is killed, and its text is sentence 12 with the program's stem and the
/// ceiling in the form of sentence 17.
#[test]
fn a_packet_listing_past_its_ceiling_is_killed_and_says_so() {
    let scratch = Scratch::new("packets-ceiling");
    let mut env = Env::new();
    env.limits.after_kill = Duration::from_millis(300);
    env.watchdog();
    let program = stand_in(&scratch, "ffprobe",
        r#"{"responses":[{"args_contain":["s:0","packet=pts_time"],"hang_after_line":0}]}"#, &[]);
    let out = scratch.0.join("job/t00/subs/sub-0.packets.json");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let ceiling = Duration::from_millis(300);
    let started = Instant::now();
    let listed = env.run(|ctx| packets(ctx, &program, &packets_args(0, &scratch.0.join("t00.mks")), &out, ceiling));
    assert_eq!(listed.unwrap(), Err("ffprobe did not finish within 0.3 s and was killed".to_string()));
    assert!(!env.cancel.is_cancelled());
    assert!(started.elapsed() >= Duration::from_millis(600), "the driver returned before limits.after_kill (S56)");
}

// ---- the header read, a run that must move on, and a read that stopped early (FM-3) ----

/// What `ffprobe` answers to `header_args`, shortened: a picture, a French sound track and two chapters.
const HEADER: &str = r#"{"streams":[{"index":0,"codec_name":"hevc","codec_type":"video"},{"index":1,"codec_name":"dts","profile":"DTS-HD MA","codec_type":"audio","channels":6,"tags":{"language":"fra"}}],"chapters":[{"id":1},{"id":2}],"format":{"duration":"7150.000000"}}
"#;

#[test]
fn a_header_is_read_by_ffprobe() {
    assert_eq!(header_args(Path::new("film.mkv")), ["-v", "error", "-show_entries",
        "stream:stream_tags:stream_disposition:format:chapter", "-of", "json", "film.mkv"]);
    let scratch = Scratch::new("header");
    let env = Env::new();
    let program = stand_in(&scratch, "ffprobe", r#"{"responses":[{"stdout":"header.json",
        "args_contain":["-show_entries","stream:stream_tags:stream_disposition:format:chapter","film.mkv"]}]}"#,
        &[("header.json", HEADER.as_bytes())]);
    let out = scratch.0.join("job/t00-00800/header.json");
    let read = env.run(|ctx| header(ctx, &program, &scratch.0.join("film.mkv"), &out)).unwrap().unwrap();
    let tracks: Vec<(&str, &str)> = read.tracks.iter().map(|t| (t.r#type.as_str(), t.codec.as_str())).collect();
    assert_eq!(tracks, [("video", "HEVC/H.265/MPEG-H"), ("audio", "DTS-HD Master Audio")]);
    assert_eq!(read.tracks[1].properties["language"], "fre");
    assert_eq!(read.chapters[0].num_entries, 2);
    assert_eq!(read.container.properties.duration, 7_150_000_000_000);
    assert_eq!(fs::read_to_string(&out).unwrap(), HEADER);
}

#[test]
fn a_header_read_that_fails_says_so() {
    let scratch = Scratch::new("header-fails");
    let env = Env::new();
    let program = stand_in(&scratch, "ffprobe", r#"{"responses":[
        {"args_contain":["-show_entries","broken.mkv"],"stdout":"header.json","exit_code":1},
        {"args_contain":["-show_entries","empty.mkv"],"stdout":"empty.json"}]}"#,
        &[("header.json", HEADER.as_bytes()), ("empty.json", b"{\n\n}\n")]);
    let out = scratch.0.join("job/t00-00800/header.json");
    let read = |name: &str| env.run(|ctx| header(ctx, &program, &scratch.0.join(name), &out)).unwrap().unwrap_err();
    assert_eq!(read("broken.mkv"), HeaderError::NotRead("ffprobe exited with code 1".to_string()));
    let message = format!("{}: the header holds no chapter list", out.display());
    assert_eq!(read("empty.mkv"), HeaderError::NotRead(message));
}

/// FM-R27: `ffprobe` ends with 1 for a file that it cannot read, and a run that Windows killed has 1 as well. Only what
/// it wrote tells them apart.
#[test]
fn a_file_that_ffprobe_cannot_read_is_told_from_one_that_was_not_read() {
    let scratch = Scratch::new("header-unreadable");
    let env = Env::new();
    let program = stand_in(&scratch, "ffprobe", r#"{"responses":[
        {"args_contain":["-show_entries","bad.mkv"],"stderr":"bad.txt","exit_code":1},
        {"args_contain":["-show_entries","odd.mkv"],"stderr":"bad.txt","exit_code":7},
        {"args_contain":["-show_entries","killed.mkv"],"stdout":"header.json","exit_code":1},
        {"args_contain":["-show_entries","blank.mkv"],"stderr":"blank.txt","exit_code":1},
        {"args_contain":["-show_entries","cut.mkv"],"stdout":"header.json","stderr":"cut.txt"},
        {"args_contain":["-show_entries","slow.mkv"],"stderr":"bad.txt","hang_after_line":0}]}"#,
        &[("header.json", HEADER.as_bytes()), ("blank.txt", b"\r\n\n"),
            ("bad.txt", b"bad.mkv: Invalid data found when processing input\n"),
            ("cut.txt", b"[matroska,webm @ 0x78b9018000] Read error\n")]);
    let out = scratch.0.join("job/t00-00800/found-header.json");
    let read = |env: &Env, name: &str| {
        env.run(|ctx| header(ctx, &program, &scratch.0.join(name), &out)).unwrap().unwrap_err()
    };
    let unreadable = |message: &str| HeaderError::Unreadable(message.to_string());
    let not_read = |message: String| HeaderError::NotRead(message);
    assert_eq!(read(&env, "bad.mkv"), unreadable("ffprobe exited with code 1"));
    assert_eq!(read(&env, "odd.mkv"), unreadable("ffprobe exited with code 7"));
    assert_eq!(read(&env, "killed.mkv"), not_read("ffprobe exited with code 1".to_string()));
    assert_eq!(read(&env, "blank.mkv"), not_read("ffprobe exited with code 1".to_string()));
    let cut = "ffprobe could not read cut.mkv to its end (Read error)";
    assert_eq!(read(&env, "cut.mkv"), not_read(cut.to_string()));
    let mut hasty = Env::new();
    hasty.limits.header = Duration::from_millis(300);
    let late = "ffprobe did not finish within 0.3 s and was killed";
    assert_eq!(read(&hasty, "slow.mkv"), not_read(late.to_string()));
    env.cancel.cancel();
    assert_eq!(read(&env, "slow.mkv"), not_read(CANCELLED.to_string()));
}

/// FM-R13: a program may print a line every so often while its work stands still. The stand-in prints one line a
/// hundred times, 100 ms apart, and then hangs. Were each line taken for movement, all hundred would come.
#[test]
fn lines_that_do_not_move_end_the_run() {
    let scratch = Scratch::new("not-moving");
    let mut env = Env::new();
    env.limits.no_line = Duration::from_millis(200);
    env.limits.after_kill = Duration::from_millis(300);
    env.watchdog();
    let pauses: Vec<String> = (1..100).map(|line| format!(r#"{{"after_line":{line},"ms":100}}"#)).collect();
    let scenario = format!(
        r#"{{"responses":[{{"args_contain":["film.mkv"],"stdout":"lines.txt","hang_after_line":100,"pauses":[{}]}}]}}"#,
        pauses.join(",")
    );
    let program = stand_in(&scratch, "ffmpeg", &scenario, &[("lines.txt", "total_size=5\n".repeat(100).as_bytes())]);
    for keep in [Keep::All, Keep::ErrorsOnly] {
        let out = scratch.0.join(format!("job/{keep:?}.txt"));
        let (mut lines, mut largest) = (0, String::new());
        let started = Instant::now();
        let ended = env.run(|ctx| {
            run_while_moving(ctx, &program, &["film.mkv".to_string()], &out, keep, &mut |line| {
                lines += 1;
                let moved = line > largest.as_str();
                largest = line.to_string();
                moved
            })
        });
        assert!(matches!(ended, Ok(Moving::Stalled)), "{keep:?}: {ended:?}");
        assert!(lines < 100, "{keep:?}: all lines came, so a line that did not move counted");
        assert!(started.elapsed() >= Duration::from_millis(500), "{keep:?}: returned before limits.after_kill (S56)");
        assert!(!env.cancel.is_cancelled(), "{keep:?}: the test's cancel ended the run");
    }
}

/// Each line that moves puts the end off: twenty lines that all move, 250 ms apart, take longer in all than `no_line`,
/// and each gap is a twelfth of it. The limit and the number of lines grow together with `ci_factor`, so that a gap is
/// then a smaller part still.
#[test]
fn lines_that_move_keep_the_run_going_past_no_line() {
    let scratch = Scratch::new("moving");
    let mut env = Env::new();
    let (no_line, count) = (Duration::from_secs(3) * ci_factor(), 20 * ci_factor());
    env.limits.no_line = no_line;
    env.watchdog();
    let pauses: Vec<String> = (1..count).map(|line| format!(r#"{{"after_line":{line},"ms":250}}"#)).collect();
    let scenario = format!(
        r#"{{"responses":[{{"args_contain":["film.mkv"],"stdout":"lines.txt","pauses":[{}]}}]}}"#,
        pauses.join(",")
    );
    let lines: String = (1..=count).map(|size| format!("{size}\n")).collect();
    let program = stand_in(&scratch, "ffmpeg", &scenario, &[("lines.txt", lines.as_bytes())]);
    let out = scratch.0.join("job/copy.txt");
    let mut largest = 0;
    let started = Instant::now();
    let ended = env.run(|ctx| {
        run_while_moving(ctx, &program, &["film.mkv".to_string()], &out, Keep::All, &mut |line| {
            let size: u32 = line.parse().unwrap();
            let moved = size > largest;
            largest = size;
            moved
        })
    });
    let all = |lines| lines == u64::from(count);
    assert!(matches!(&ended, Ok(Moving::Ended(run)) if run.exit_code == Some(0) && all(run.lines)), "{ended:?}");
    assert!(started.elapsed() > no_line * 3 / 2, "the run was no longer than no_line");
}

/// FM-R9: `ffprobe` and `ffmpeg` end with 0 after a read that stopped half-way; these are the texts by which it shows,
/// where they write one. The lines are theirs.
#[test]
fn a_read_cut_short_is_seen() {
    let scratch = Scratch::new("cut-short");
    let out = scratch.0.join("copy.txt");
    let errors = with_suffix(&out, ".stderr");
    let other = "[matroska,webm @ 0x78b9018000] Could not find codec parameters for stream 3 (Subtitle: \
        hdmv_pgs_subtitle (pgssub)): unspecified size\n";
    let filler = other.repeat(20_000);
    for (line, seen) in [
        ("[matroska,webm @ 0x78b9018000] Read error at pos. 5000 (0x1388)\n", Some("Read error")),
        ("[in#0/matroska,webm @ 0x78b9018000] [error] Error during demuxing: Input/output error\n",
            Some("Error during demuxing")),
        ("[matroska,webm @ 0x78b9018000] File ended prematurely", Some("File ended prematurely")),
        ("", None),
    ] {
        let text = [b"title: caf\xe9 \xff\r\n", filler.as_bytes(), line.as_bytes()].concat();
        fs::write(&errors, text).unwrap();
        assert_eq!(cut_short(&out), seen, "{line}");
    }
    fs::write(&errors, "").unwrap();
    assert_eq!(cut_short(&out), None, "a run without an error line");
    // Without the record nothing proves that the read came to its end.
    fs::remove_file(&errors).unwrap();
    assert_eq!(cut_short(&out), Some("the record of its errors cannot be read"));
    fs::create_dir(&errors).unwrap();
    assert_eq!(cut_short(&out), Some("the record of its errors cannot be read"));
}

/// FM-R9: with `-loglevel level+verbose` FFmpeg marks each line with its level, after the parts that wrote it, and it
/// prints the names of tracks and chapters at `[info]`. Only an error counts, and the first mark of a line is its own.
/// The form of the lines is that of ffmpeg 8.1.2; on Windows the parts' addresses have no `0x`.
#[test]
fn only_lines_of_errors_say_that_a_read_was_cut_short() {
    let scratch = Scratch::new("cut-short-marks");
    let out = scratch.0.join("copy.txt");
    for (line, seen) in [
        ("[in#0/matroska,webm @ 0x7715014000] [error] File ended prematurely", Some("File ended prematurely")),
        ("[in#0/matroska,webm @ 0000020c3f0a5b40] [error] Read error", Some("Read error")),
        ("[vist#0:0/h264 @ 0x7715014000] [dec:h264 @ 0x7715014a00] [fatal] Read error", Some("Read error")),
        ("[panic] Read error", Some("Read error")),
        ("[matroska,webm @ 0x77c3038000] Read error", Some("Read error")),
        ("Read error", Some("Read error")),
        ("[in#0/matroska,webm @ 0x7715014000] [warning] Read error", None),
        ("[in#0/matroska,webm @ 0000020c3f0a5b40] [verbose] Read error", None),
        ("[info]       title           : Read error", None),
        ("[info]       title           : [error] Read error", None),
        ("[in#0/matroska,webm @ 0x7715014000] [info] [error] Read error", None),
    ] {
        let text = format!("[info] Input #0, matroska,webm, from 'film.mkv':\r\n{line}\r\n[info] Stream mapping:\r\n");
        fs::write(with_suffix(&out, ".stderr"), text).unwrap();
        assert_eq!(cut_short(&out), seen, "{line}");
    }
}

#[test]
fn a_header_read_cut_short_is_an_error() {
    let scratch = Scratch::new("header-cut");
    let env = Env::new();
    let program = stand_in(&scratch, "ffprobe", r#"{"responses":[
        {"args_contain":["-show_entries","film.mkv"],"stdout":"header.json","stderr":"cut.txt"}]}"#,
        &[("header.json", HEADER.as_bytes()), ("cut.txt", b"[matroska,webm @ 0x78b9018000] Read error\n")]);
    let out = scratch.0.join("job/t00-00800/header.json");
    let read = env.run(|ctx| header(ctx, &program, &scratch.0.join("staging/film.mkv"), &out)).unwrap();
    let message = "ffprobe could not read film.mkv to its end (Read error)".to_string();
    assert_eq!(read, Err(HeaderError::NotRead(message)));
}

#[test]
fn subtitle_packets_cut_short_are_an_error() {
    let scratch = Scratch::new("packets-cut");
    let env = Env::new();
    let program = stand_in(&scratch, "ffprobe", r#"{"responses":[
        {"args_contain":["s:0","packet=pts_time"],"stdout":"packets.json","stderr":"cut.txt"},
        {"args_contain":["s:1","packet=pts_time"],"stdout":"packets.json","stderr":"cut.txt","exit_code":1},
        {"args_contain":["s:2","packet=pts_time"],"stdout":"packets.json","stderr":"other.txt"}]}"#,
        &[("packets.json", PACKETS.as_bytes()), ("cut.txt", b"[matroska,webm @ 0x78b9018000] Read error\n"),
            ("other.txt", b"[matroska,webm @ 0x78b9018000] Could not find codec parameters\n")]);
    let evidence = scratch.0.join("staging/t00.mks");
    let listed = |stream: i64| {
        let out = scratch.0.join(format!("job/t00/subs/sub-{stream}.packets.json"));
        env.run(|ctx| packets(ctx, &program, &packets_args(stream, &evidence), &out, CEILING)).unwrap()
    };
    assert_eq!(listed(0), Err("ffprobe could not read t00.mks to its end (Read error)".to_string()));
    assert_eq!(listed(1), Err("ffprobe exited with code 1".to_string()), "another end keeps its sentence");
    assert_eq!(listed(2), Ok(()));
}

/// The ffprobe call 24's cross-check runs: `LAZYMKV_TEST_FFPROBE`, else the first `ffprobe` on `PATH` (K11's lookup
/// for layer 2, with no version floor here).
fn installed_ffprobe() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LAZYMKV_TEST_FFPROBE") {
        return Some(PathBuf::from(path));
    }
    let name = exe_name(Tool::Ffprobe);
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(&name)).find(|path| path.is_file())
}

/// A JSON value of ffprobe's listing as text: its string, else its JSON form.
fn text(value: &Option<serde_json::Value>) -> String {
    match value {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

#[test]
fn the_runners_ffprobe_lists_a_zlib_pgs_tracks_inflated_sizes_as_the_reader_does() {
    let Some(ffprobe) = installed_ffprobe() else {
        assert!(std::env::var_os("CI").is_none(), "CI has no ffprobe, so call 24's cross-check cannot run on this runner");
        lazymkv_dev::evidence::skip(
            "no ffprobe (set LAZYMKV_TEST_FFPROBE or put ffprobe on PATH), so call 24's cross-check did not run",
        );
        return;
    };
    let scratch = Scratch::new("cross-check");
    let env = Env::new();
    let palette = [(1u8, [235u8, 128, 128, 255])];
    let payloads: Vec<Vec<u8>> = (0..4u32)
        .map(|k| pgs_display_set((1920, 1080), &[(0, 10, 10, 1900 - 100 * k, 200 + 20 * k, 1)], &palette))
        .collect();
    let sizes: Vec<u64> = payloads.iter().map(|p| p.len() as u64).collect();
    assert!(sizes.windows(2).all(|w| w[0] != w[1]), "the four made-up events need four sizes: {sizes:?}");
    let track = MksTrack { number: 1, kind: 17, codec_id: CODEC_PGS.to_string(), codec_private: Vec::new(),
        language: "eng".to_string(), encoding: MksEncoding::Zlib };
    let times = [1_000i64, 2_500, 4_000, 61_103];
    let blocks: Vec<MksBlock> = times.iter().zip(&payloads).map(|(t, p)| MksBlock::new(1, *t, p.clone())).collect();
    let bytes = mks(&[track], &blocks, &MksShape::default());
    let inflated: u64 = sizes.iter().sum();
    assert!((bytes.len() as u64) < inflated, "the file is {} bytes for {inflated} inflated, so zlib did not apply", bytes.len());
    let evidence = scratch.write_path("staging/j/evidence/t00.mks", &bytes);
    let out = scratch.0.join("job/t00/subs/sub-0.packets.json");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    assert_eq!(env.run(|ctx| packets(ctx, &ffprobe, &packets_args(0, &evidence), &out, CEILING)).unwrap(), Ok(()));
    let listed: PacketsFile = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
    let by_ffprobe: Vec<(i64, u64)> = listed
        .packets()
        .iter()
        .map(|p| ((text(&p.pts_time).parse::<f64>().unwrap() * 1000.0).round() as i64, text(&p.size).parse().unwrap()))
        .collect();
    let stream = read_stream(&bytes, 0).unwrap();
    let by_reader: Vec<(i64, u64)> = stream.blocks.iter().map(|b| ((b.pts * 1000.0).round() as i64, b.size)).collect();
    assert_eq!(by_reader.iter().map(|r| r.1).collect::<Vec<_>>(), sizes);
    assert_eq!(by_ffprobe, by_reader,
        "call 24: this runner's ffprobe lists other (pts ms, size) pairs than the reader; stop and give the owner both lists");
    println!("cross-check: {} packets, sizes {sizes:?}, equal in number, order and size", by_reader.len());
}
