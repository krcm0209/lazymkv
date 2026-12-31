//! The ffmpeg driver against the stand-in (design parts 5.3, 5.7 step 10a; R5-code-27; Ruling S12), the runs that
//! copy a rip's tracks (FM-4), and those that list a piece of a file for the check of the copy (FM-5).

use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use lazymkv_core::disc::StreamKind;
use lazymkv_core::ipc::{OutputStream, CANCELLED};
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_engine::testkit::{ci_factor, BusyRetry};
use lazymkv_platform::fakes::FakeHost;
use lazymkv_platform::{GuardedChild, ProcessGuard, Spawn, StdProcessGuard};
use lazymkv_tools::{
    copy_final, copy_subtitles, evidence_args, layouts_args, piece_args, piece_differences, proxy_check_args,
    read_piece, run_ffmpeg, streamhash_args, with_suffix, CancelToken, Limits, Piece, PieceListing, ToolCtx, TrackPair,
    COPY_STALLED,
};

const EXE: &str = std::env::consts::EXE_SUFFIX;
const HASHES: &str = "0,a,MD5=0123456789abcdef0123456789abcdef\n1,a,MD5=fedcba9876543210fedcba9876543210\n";
/// A ceiling no healthy stand-in run comes near (T35-R11).
const CEILING: Duration = Duration::from_secs(60);
const LAYOUTS: &str = "Standard channel layouts:\nNAME           DECOMPOSITION\nmono           FC\nstereo         FL+FR\n5.1            FL+FR+FC+LFE+BL+BR\n";

fn stand_in(scratch: &Scratch, stem: &str, scenario: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let program = scratch.0.join("tools").join(format!("{stem}{EXE}"));
    scratch.write(&format!("tools/{stem}.json"), scenario);
    for (name, bytes) in files {
        scratch.write(&format!("tools/{name}"), bytes);
    }
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &program).unwrap();
    program
}

/// The stand-in's runner, keeping every `Spawn` it is given.
#[derive(Default)]
struct Recording {
    spawns: Mutex<Vec<Spawn>>,
}

impl ProcessGuard for Recording {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        self.spawns.lock().unwrap().push(spawn.clone());
        BusyRetry(StdProcessGuard).spawn(spawn)
    }
}

/// Limits that no healthy run comes near; a kill pauses 300 ms (S56).
fn limits() -> Limits {
    Limits { header: Duration::from_secs(120), scan: Duration::from_secs(60),
        exit_wait: Duration::from_secs(60), after_kill: Duration::from_millis(300), kill_wait: Duration::from_secs(60),
        stall: Duration::from_secs(60), no_line: Duration::from_secs(60), read_error_rate: 20,
        read_errors: Duration::from_secs(60) }
}

/// Runs `f` with a context over `guard` and `limits()`.
fn run<R>(guard: &dyn ProcessGuard, cancel: &CancelToken, f: impl FnOnce(&ToolCtx) -> R) -> R {
    run_within(&limits(), guard, cancel, &|_| {}, f)
}

/// Runs `f` with a context over `guard` and `limits`, which gives each fraction done to `on_progress`.
fn run_within<R>(limits: &Limits, guard: &dyn ProcessGuard, cancel: &CancelToken, on_progress: &(dyn Fn(f64) + Sync),
    f: impl FnOnce(&ToolCtx) -> R) -> R {
    let host = FakeHost::new("2026-10-23", 1_800_000_000);
    let on_output = |_: OutputStream, _: &str| {};
    let ctx = ToolCtx { guard, host: &host, limits, cancel: cancel.clone(), on_output: &on_output, on_progress };
    f(&ctx)
}

#[test]
fn run_ffmpeg_runs_below_normal_in_its_working_folder() {
    let scratch = Scratch::new("ffmpeg-cwd");
    // arg_after "md5" names the relative file streamhash.txt, which the stand-in creates in its own working folder.
    let program = stand_in(&scratch, "ffmpeg", r#"{"responses":[{"args_contain":["-f","streamhash"],
        "creates":[{"arg_after":"md5","copy_from":"hashes.txt"}]}]}"#, &[("hashes.txt", HASHES.as_bytes())]);
    let work = scratch.0.join("work").join("levels-j-t00");
    fs::create_dir_all(&work).unwrap();
    let out = scratch.0.join("job").join("t00").join("streamhash-ffmpeg.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let args = streamhash_args(&scratch.0.join("staging").join("raw.mkv"), "streamhash.txt");
    let guard = Recording::default();
    let ran = run(&guard, &CancelToken::default(), |ctx| run_ffmpeg(ctx, &program, &args, &out, Some(&work), CEILING));
    assert_eq!(ran.unwrap().unwrap().exit_code, Some(0));
    assert_eq!(fs::read_to_string(work.join("streamhash.txt")).unwrap(), HASHES);
    let spawns = guard.spawns.lock().unwrap();
    assert_eq!(spawns.len(), 1);
    assert_eq!((spawns[0].program.as_path(), spawns[0].args.as_slice()), (program.as_path(), args.as_slice()));
    assert!(spawns[0].below_normal, "step 10a's ffmpeg runs below normal (design part 5.3)");
    assert_eq!(spawns[0].cwd.as_deref(), Some(work.as_path()));
    assert!(spawns[0].env.is_empty(), "{:?}", spawns[0].env);
    for suffix in ["", ".stderr", ".timing.jsonl", ".exit.json"] {
        assert!(with_suffix(&out, suffix).is_file(), "no capture file {}{suffix}", out.display());
    }
}

#[test]
fn run_ffmpeg_returns_the_layouts_table_on_standard_output() {
    let scratch = Scratch::new("ffmpeg-layouts");
    let program = stand_in(&scratch, "ffmpeg", r#"{"responses":[{"args_contain":["-layouts"],"stdout":"layouts.txt"}]}"#,
        &[("layouts.txt", LAYOUTS.as_bytes())]);
    let out = scratch.0.join("work").join("levels-j-t00").join("layouts.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let guard = Recording::default();
    let ran = run(&guard, &CancelToken::default(), |ctx| {
        run_ffmpeg(ctx, &program, &layouts_args(), &out, None, CEILING)
    });
    assert_eq!(ran.unwrap().unwrap().stdout, LAYOUTS.as_bytes());
    assert_eq!(fs::read_to_string(&out).unwrap(), LAYOUTS);
    assert_eq!(guard.spawns.lock().unwrap()[0].cwd, None);
}

#[test]
fn a_failed_run_names_the_program_and_its_exit_code() {
    let scratch = Scratch::new("ffmpeg-exit");
    let ffmpeg = stand_in(&scratch, "ffmpeg", r#"{"responses":[{"args_contain":["-layouts"],"exit_code":1}]}"#, &[]);
    let ffprobe = stand_in(&scratch, "ffprobe", r#"{"responses":[{"args_contain":["proxy-check.json"],"exit_code":1}]}"#, &[]);
    let work = scratch.0.join("work").join("levels-j-t00");
    fs::create_dir_all(&work).unwrap();
    let guard = Recording::default();
    let cancel = CancelToken::default();
    let ffmpeg_ran = run(&guard, &cancel, |ctx| {
        run_ffmpeg(ctx, &ffmpeg, &layouts_args(), &work.join("layouts.txt"), None, CEILING)
    });
    assert_eq!(ffmpeg_ran.unwrap().unwrap_err(), "ffmpeg exited with code 1");
    let check = proxy_check_args("audio-proxy.mka.partial");
    let ffprobe_ran = run(&guard, &cancel, |ctx| {
        run_ffmpeg(ctx, &ffprobe, &check, &work.join("proxy-check.txt"), Some(&work), CEILING)
    });
    assert_eq!(ffprobe_ran.unwrap().unwrap_err(), "ffprobe exited with code 1");
}

#[test]
fn a_cancelled_run_is_cancelled_and_pauses_after_the_kill() {
    let scratch = Scratch::new("ffmpeg-cancel");
    let program = stand_in(&scratch, "ffmpeg",
        r#"{"responses":[{"args_contain":["-f","streamhash"],"stdout":"hashes.txt","hang_after_line":0}]}"#,
        &[("hashes.txt", HASHES.as_bytes())]);
    let work = scratch.0.join("work").join("levels-j-t00");
    fs::create_dir_all(&work).unwrap();
    let cancel = CancelToken::default();
    let delay = Duration::from_millis(200) * ci_factor();
    let later = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        later.cancel();
    });
    let started = Instant::now();
    let args = streamhash_args(&scratch.0.join("raw.mkv"), "streamhash.txt");
    let ran = run(&Recording::default(), &cancel, |ctx| {
        run_ffmpeg(ctx, &program, &args, &work.join("ffmpeg.txt"), Some(&work), CEILING)
    });
    assert_eq!(ran.unwrap().unwrap_err(), CANCELLED);
    assert!(started.elapsed() >= delay + Duration::from_millis(300), "the driver returned before limits.after_kill (S56)");
}

/// T35-R11: a pass that does not finish within its ceiling is killed, its text is sentence 12 with the program's file
/// stem, and the driver pauses after the kill (S56). The stand-in hangs until killed.
#[test]
fn a_pass_past_its_ceiling_is_killed_and_says_so() {
    let scratch = Scratch::new("ffmpeg-ceiling");
    let program = stand_in(&scratch, "ffmpeg",
        r#"{"responses":[{"args_contain":["-f","streamhash"],"hang_after_line":0}]}"#, &[]);
    let work = scratch.0.join("work").join("levels-j-t00");
    fs::create_dir_all(&work).unwrap();
    let cancel = CancelToken::default();
    let later = cancel.clone();
    // Cancels after 30 s, so that a broken kill fails the test instead of hanging it.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        later.cancel();
    });
    let ceiling = Duration::from_secs(1);
    let started = Instant::now();
    let args = streamhash_args(&scratch.0.join("raw.mkv"), "streamhash.txt");
    let ran = run(&Recording::default(), &cancel, |ctx| {
        run_ffmpeg(ctx, &program, &args, &work.join("ffmpeg.txt"), Some(&work), ceiling)
    });
    assert_eq!(ran.unwrap().unwrap_err(), "ffmpeg did not finish within 1 s and was killed");
    assert!(!cancel.is_cancelled(), "the ceiling killed the run, not the test's cancel");
    assert!(started.elapsed() >= ceiling + Duration::from_millis(300), "the driver returned before limits.after_kill");
}

// ---- the copy of a rip's tracks (FM-4) ----

/// What `-progress` writes, one block for each size, shortened.
fn blocks(sizes: &[&str]) -> String {
    sizes.iter().map(|size| format!("bitrate=N/A\ntotal_size={size}\nout_time=N/A\nprogress=continue\n")).collect()
}

/// A pause of `ms` before each block of `blocks` but the first.
fn block_pauses(count: usize, ms: u64) -> String {
    let pauses: Vec<String> = (1..count).map(|at| format!(r#"{{"after_line":{},"ms":{ms}}}"#, at * 4)).collect();
    pauses.join(",")
}

/// The stand-in as `ffmpeg`, copying from `staging/raw.mkv`: its nth run gives the nth of `answers`, each a response
/// without its `args_contain`.
struct Copying { scratch: Scratch, program: PathBuf, limits: Limits, cancel: CancelToken, progress: Mutex<Vec<f64>> }

impl Copying {
    fn new(tag: &str, answers: &[&str], files: &[(&str, &[u8])]) -> Copying {
        let scratch = Scratch::new(tag);
        let answers: Vec<String> =
            answers.iter().map(|answer| format!(r#"{{"args_contain":["raw.mkv"],{answer}}}"#)).collect();
        let program = stand_in(&scratch, "ffmpeg", &format!(r#"{{"responses":[{}]}}"#, answers.join(",")), files);
        Copying { scratch, program, limits: limits(), cancel: CancelToken::default(), progress: Mutex::default() }
    }

    fn out(&self) -> PathBuf {
        self.scratch.0.join("job").join("t00").join("copy-ffmpeg.txt")
    }

    fn run(&self, copy: impl FnOnce(&ToolCtx, &[String]) -> io::Result<Result<(), String>>) -> Result<(), String> {
        let staging = self.scratch.0.join("staging");
        let args = evidence_args(&staging.join("t00.mks"), &[2], &staging.join("raw.mkv"));
        let on_progress = |fraction: f64| self.progress.lock().unwrap().push(fraction);
        run_within(&self.limits, &BusyRetry(StdProcessGuard), &self.cancel, &on_progress, |ctx| copy(ctx, &args))
            .unwrap()
    }

    /// The final file's copy of a rip of `raw_bytes` bytes.
    fn film(&self, raw_bytes: u64) -> Result<(), String> {
        self.run(|ctx, args| copy_final(ctx, &self.program, args, raw_bytes, &self.out()))
    }

    fn subtitles(&self, ceiling: Duration) -> Result<(), String> {
        self.run(|ctx, args| copy_subtitles(ctx, &self.program, args, ceiling, &self.out()))
    }

    fn progress(&self) -> Vec<f64> {
        self.progress.lock().unwrap().clone()
    }

    fn cancel_after(&self, delay: Duration) {
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            cancel.cancel();
        });
    }

    /// Cancels after 30 s, so that a broken kill fails the test instead of hanging it.
    fn watchdog(&self) {
        self.cancel_after(Duration::from_secs(30));
    }
}

/// FM-R11: the bytes written so far over the rip's size, at most 1. It never falls, and a rip whose size is not known
/// gives none.
#[test]
fn progress_is_bytes_over_the_rips_size() {
    let sizes = blocks(&["N/A", "0", "25", "50", "40", "50", "120", "130"]);
    let copying = Copying::new("copy-progress", &[r#""stdout":"progress.txt""#], &[("progress.txt", sizes.as_bytes())]);
    assert_eq!(copying.film(100), Ok(()));
    assert_eq!(copying.progress(), [0.25, 0.5, 1.0, 1.0]);
    copying.progress.lock().unwrap().clear();
    assert_eq!(copying.film(0), Ok(()));
    assert_eq!(copying.progress(), Vec::<f64>::new());
}

/// FM-R13: FFmpeg prints a block every two seconds whether it writes or not, so only a larger size keeps the run going.
/// The stand-in repeats one size a hundred times, 100 ms apart, and then hangs.
#[test]
fn a_copy_that_stands_still_is_killed() {
    let answer = format!(r#""stdout":"progress.txt","hang_after_line":400,"pauses":[{}]"#, block_pauses(100, 100));
    let mut copying = Copying::new("copy-still", &[&answer], &[("progress.txt", blocks(&["500"; 100]).as_bytes())]);
    copying.limits.no_line = Duration::from_secs(2);
    copying.watchdog();
    let started = Instant::now();
    assert_eq!(copying.film(1000), Err(COPY_STALLED.to_string()));
    assert!(started.elapsed() >= Duration::from_millis(2300), "the driver returned before limits.after_kill (S56)");
    assert_eq!(COPY_STALLED, "ffmpeg wrote nothing for stall_timeout_s and was killed");
    assert_eq!(copying.progress(), [0.5]);
    let lines = fs::read_to_string(copying.out()).unwrap().lines().count();
    assert!(lines < 400, "all blocks came, so a size that did not grow counted");
    assert!(!copying.cancel.is_cancelled(), "the stall rule killed the run, not the test's cancel");
}

/// The other side of it: a copy that takes longer than `no_line` in all, but grows with each block, is not killed. Each
/// gap is a twelfth of `no_line`.
#[test]
fn a_copy_that_grows_is_not_killed() {
    let answer = format!(r#""stdout":"progress.txt","pauses":[{}]"#, block_pauses(16, 250));
    let sizes: Vec<String> = (1..=16).map(|size| size.to_string()).collect();
    let sizes: Vec<&str> = sizes.iter().map(String::as_str).collect();
    let mut copying = Copying::new("copy-grows", &[&answer], &[("progress.txt", blocks(&sizes).as_bytes())]);
    copying.limits.no_line = Duration::from_secs(3);
    copying.watchdog();
    let started = Instant::now();
    assert_eq!(copying.film(16), Ok(()));
    assert!(started.elapsed() > Duration::from_secs(3), "the run was no longer than no_line");
    assert_eq!(copying.progress().len(), 16);
}

/// FM-R14: with few subtitles FFmpeg may read tens of GB before it writes a byte, so only the ceiling ends this copy.
#[test]
fn subtitles_may_take_long_to_begin() {
    let slow = format!(r#""stdout":"progress.txt","pauses":[{}]"#, block_pauses(10, 100));
    let mut copying = Copying::new("copy-subtitles", &[&slow, r#""hang_after_line":0"#],
        &[("progress.txt", blocks(&["0"; 10]).as_bytes())]);
    copying.limits.no_line = Duration::from_millis(300);
    copying.watchdog();
    let started = Instant::now();
    assert_eq!(copying.subtitles(CEILING), Ok(()));
    assert!(started.elapsed() >= Duration::from_millis(900), "the run was no longer than no_line");
    let (ceiling, started) = (Duration::from_secs(1), Instant::now());
    let passed = Err("ffmpeg did not finish within 1 s and was killed".to_string());
    assert_eq!(copying.subtitles(ceiling), passed);
    assert!(started.elapsed() >= ceiling + Duration::from_millis(300), "the driver returned before limits.after_kill");
    assert!(!copying.cancel.is_cancelled(), "the ceiling killed the run, not the test's cancel");
    assert_eq!(copying.progress(), Vec::<f64>::new());
}

/// Lines as FFmpeg 8.1.2 and 9.0.2 write them at `level+verbose`.
const READ_ERROR: &str = "[in#0/matroska,webm @ 0x7715014000] [error] Read error\n";
const GUESS: &str = "[vost#0:0/copy @ 0x75d9080000] [warning] Invalid DTS: 82 PTS: 42, replacing by guess\n";
const NON_MONOTONIC: &str = "[vost#0:0/copy @ 0x7492c78000] [warning] Non-monotonic DTS; previous: 875, current: 873; \
    changing to 875. This may result in incorrect timestamps in the output file.\n";

/// The same as `NON_MONOTONIC` under `-xerror`, which ends the run there with exit code 234, on Windows -22.
const NON_MONOTONIC_ENDS: &str = "[vost#0:0/copy @ 0x759ecb8000] [error] Non-monotonic DTS; previous: -375, \
    current: -458; Error submitting a packet to the muxer: Invalid argument\n";

/// `mkvmerge`'s exit code 1 was a warning; FFmpeg has none. Errors that name no known reason leave the code alone, and
/// so do a name and a line of a lower level that hold the words of one.
#[test]
fn any_exit_code_but_0_fails() {
    let errors = "[info]       title           : Read error, replacing by guess\n\
        [in#0/matroska,webm @ 0x7715014000] [warning] Read error\n\
        [out#0/matroska @ 0x759ec6c600] [error] Error muxing a packet\n";
    let (one, other) = (r#""stderr":"errors.txt","exit_code":1"#, r#""stderr":"errors.txt","exit_code":234"#);
    let copying = Copying::new("copy-exit", &[one, other, one, other], &[("errors.txt", errors.as_bytes())]);
    for code in [1, 234] {
        assert_eq!(copying.film(100), Err(format!("ffmpeg exited with code {code}")));
    }
    for code in [1, 234] {
        assert_eq!(copying.subtitles(CEILING), Err(format!("ffmpeg exited with code {code}")));
    }
}

/// The first text of FM-R9 or FM-R17 among the errors stands behind the exit code, in either copy.
#[test]
fn the_first_reason_stands_behind_the_exit_code() {
    for (errors, said) in [
        (READ_ERROR.to_string(), "Read error"),
        (NON_MONOTONIC_ENDS.to_string(), "Non-monotonic DTS"),
        (format!("{GUESS}{NON_MONOTONIC_ENDS}"), "replacing by guess"),
        (format!("{GUESS}{READ_ERROR}"), "replacing by guess"),
        (format!("{READ_ERROR}{GUESS}"), "Read error"),
    ] {
        let copying = Copying::new("copy-reason", &[r#""stderr":"errors.txt","exit_code":234"#],
            &[("errors.txt", errors.as_bytes())]);
        let failed = Err(format!("ffmpeg exited with code 234 ({said})"));
        assert_eq!(copying.film(100), failed, "{errors}");
        assert_eq!(copying.subtitles(CEILING), failed, "{errors}");
    }
}

/// What FFmpeg 8.1.2 wrote when the disk of the new file was full. It ended with 228, on Windows -28, and its own
/// message says what the number does not.
#[test]
fn a_full_disk_is_said_in_words() {
    let full = "[aost#0:1/copy @ 0x1] [error] Error submitting a packet to the muxer: No space left on device\n\
        [out#0/matroska @ 0x7940c4c3c0] [error] Error muxing a packet\n\
        [out#0/matroska @ 0x7940c4c3c0] [error] Task finished with error code: -28 (No space left on device)\n\
        [out#0/matroska @ 0x7940c4c3c0] [error] Error writing trailer: No space left on device\n";
    // A reason that stands before it does not hide it.
    for errors in [full.to_string(), format!("{GUESS}{full}")] {
        let copying = Copying::new("copy-full", &[r#""stderr":"errors.txt","exit_code":228"#],
            &[("errors.txt", errors.as_bytes())]);
        let failed = Err("there was no room left where ffmpeg was writing the new file".to_string());
        assert_eq!(copying.film(100), failed, "{errors}");
        assert_eq!(copying.subtitles(CEILING), failed, "{errors}");
    }
    // The name of a track is no error, and neither is a line of a lower level.
    let name = "[info]       title           : No space left on device\n[a @ 0x1] [warning] No space left on device\n";
    let copying = Copying::new("copy-full-name", &[r#""stderr":"errors.txt","exit_code":1"#],
        &[("errors.txt", name.as_bytes())]);
    assert_eq!(copying.film(100), Err("ffmpeg exited with code 1".to_string()));
}

/// FM-R9: FFmpeg may stop at a read error and still end with exit code 0. That comes before a changed time.
#[test]
fn a_rip_not_read_to_its_end_fails() {
    let errors = format!("{GUESS}{READ_ERROR}");
    let copying = Copying::new("copy-cut", &[r#""stderr":"errors.txt""#], &[("errors.txt", errors.as_bytes())]);
    let cut = Err("ffmpeg could not read raw.mkv to its end (Read error)".to_string());
    assert_eq!(copying.film(100), cut);
    assert_eq!(copying.subtitles(CEILING), cut);
}

/// FM-R17: FFmpeg says that it changed a time and ends with exit code 0. In the subtitle file that does no harm.
#[test]
fn a_changed_time_fails_the_final_copy() {
    let unmarked = GUESS.replace("[warning] ", "");
    for (errors, said) in [
        (GUESS, "replacing by guess"),
        (NON_MONOTONIC, "Non-monotonic DTS"),
        (unmarked.as_str(), "replacing by guess"),
    ] {
        let copying = Copying::new("copy-times", &[r#""stderr":"errors.txt""#], &[("errors.txt", errors.as_bytes())]);
        assert_eq!(copying.film(100), Err(format!("ffmpeg changed times while it copied ({said})")));
        assert_eq!(copying.subtitles(CEILING), Ok(()), "{errors}");
    }
}

/// At `level+verbose` FFmpeg prints the tracks' names too, and other warnings are no failure.
#[test]
fn a_name_that_speaks_of_changed_times_is_no_changed_time() {
    let errors = "[info]     Metadata:\n[info]       title           : replacing by guess\n\
        [info]       title           : [warning] Non-monotonic DTS\n\
        [matroska @ 0x75d7064600] [warning] Timestamps are unset in a packet for stream 0. This is deprecated and will \
        stop working in the future. Fix your code to set the timestamps properly\n";
    let copying = Copying::new("copy-names", &[r#""stderr":"errors.txt""#], &[("errors.txt", errors.as_bytes())]);
    assert_eq!(copying.film(100), Ok(()));
}

/// The owner's cancel is a cancel, not the stall rule's kill or the ceiling's, and pauses after the kill (S56).
#[test]
fn a_cancel_is_a_cancel() {
    let delay = Duration::from_millis(200) * ci_factor();
    for film in [true, false] {
        let copying = Copying::new("copy-cancel", &[r#""hang_after_line":0"#], &[]);
        copying.cancel_after(delay);
        let started = Instant::now();
        let ended = if film { copying.film(100) } else { copying.subtitles(CEILING) };
        assert_eq!(ended, Err(CANCELLED.to_string()), "film: {film}");
        assert!(started.elapsed() >= delay + Duration::from_millis(300), "film: {film}: no pause after the kill");
    }
}

// ---- a piece of a file, listed for the check of the copy (FM-5) ----

/// What `ffprobe` 8.1.2 prints of a short film, shortened: a picture track, two sound tracks, side data behind a
/// packet's fields, and a line of side data as other versions may print it.
const PACKETS: &str = "0,0,N/A,41,3148,K__,murmur3:271e0bbf45f93081582bf25ba9229500\n\
    1,-5,-5,32,768,K__,murmur3:945c2ee32e97d1fe62215719cf0b05f5,\n\
    Skip Samples,0,312,0,0\n\
    2,0,0,N/A,1213,K__,murmur3:d121b0638d5ba2514a9e8f4bf6775547\n\
    0,42,42,41,17,___,murmur3:b69b634c57d9130d36481ae17ddb091a\n";

/// The stand-in as `ffprobe`, which lists a piece of `library/film.mkv` with `answer`, a response without its
/// `args_contain`.
struct Listing { scratch: Scratch, program: PathBuf, limits: Limits, cancel: CancelToken, guard: Recording }

impl Listing {
    fn new(tag: &str, answer: &str, files: &[(&str, &[u8])]) -> Listing {
        let scratch = Scratch::new(tag);
        let scenario = format!(r#"{{"responses":[{{"args_contain":["-show_data_hash","film.mkv"],{answer}}}]}}"#);
        let program = stand_in(&scratch, "ffprobe", &scenario, files);
        Listing { scratch, program, limits: limits(), cancel: CancelToken::default(), guard: Recording::default() }
    }

    fn film(&self) -> PathBuf {
        self.scratch.0.join("library").join("film.mkv")
    }

    fn out(&self) -> PathBuf {
        self.scratch.0.join("job").join("t00").join("piece-1-file")
    }

    /// The tracks 0 and 1 of the short film.
    fn run(&self) -> Result<PieceListing, String> {
        let tracks = [(0, StreamKind::Video), (1, StreamKind::Audio)];
        run_within(&self.limits, &self.guard, &self.cancel, &|_| {}, |ctx| {
            read_piece(ctx, &self.program, &self.film(), Piece::Whole, 30, &tracks, &self.out())
        })
        .unwrap()
    }

    fn cancel_after(&self, delay: Duration) {
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            cancel.cancel();
        });
    }
}

/// FM-R18, FM-R20: the run and what it lists. The listing itself is not stored.
#[test]
fn a_piece_is_listed_and_not_stored() {
    let listed = |packets: &str| {
        let listing = Listing::new("piece", r#""stdout":"packets.csv""#, &[("packets.csv", packets.as_bytes())]);
        (listing.run().unwrap(), listing)
    };
    let (rip, listing) = listed(PACKETS);
    let spawns = listing.guard.spawns.lock().unwrap();
    assert_eq!(spawns.len(), 1);
    assert_eq!(spawns[0].program, listing.program);
    assert_eq!(spawns[0].args, piece_args(&listing.film(), Piece::Whole, 30));
    assert!(spawns[0].below_normal);
    let there = ["", ".timing.jsonl", ".stderr", ".exit.json"].map(|end| with_suffix(&listing.out(), end).is_file());
    assert_eq!(there, [false, false, true, true]);
    let pair = |track: u32, kind: StreamKind| TrackPair { rip: track, finished: track, kind };
    let pairs = [pair(0, StreamKind::Video), pair(1, StreamKind::Audio), pair(2, StreamKind::Audio)];
    let differences = |packets: &str| piece_differences(&pairs, Piece::Whole, 30, &rip, &listed(packets).0);
    let not_asked = "track 3 (audio): its packets were not read";
    assert_eq!(differences(PACKETS), [not_asked]);
    let differs = "track 2 (audio): the packets at 0:00:00 differ";
    assert_eq!(differences(&PACKETS.replace("945c", "945d")), [differs, not_asked]);
}

/// FM-R9: `ffprobe` may stop at a read error and still end with exit code 0. That comes before what it printed.
#[test]
fn a_piece_that_was_not_read_says_so() {
    let error = "[matroska,webm @ 0x77c3038000] Read error\n";
    let cut = format!("{PACKETS}0,84");
    for (answer, said) in [
        (r#""stdout":"packets.csv","exit_code":1"#, "ffprobe exited with code 1"),
        (r#""stdout":"packets.csv","stderr":"error.txt","exit_code":1"#, "ffprobe exited with code 1"),
        (r#""stdout":"packets.csv","stderr":"error.txt""#, "ffprobe could not read film.mkv to its end (Read error)"),
        (r#""stdout":"cut.csv","stderr":"error.txt""#, "ffprobe could not read film.mkv to its end (Read error)"),
        (r#""stdout":"cut.csv""#, "line 6 of what ffprobe printed for film.mkv does not read"),
        (r#""stdout":"none.csv""#, "film.mkv holds no picture"),
    ] {
        let listing = Listing::new("piece-errors", answer, &[("packets.csv", PACKETS.as_bytes()),
            ("cut.csv", cut.as_bytes()), ("none.csv", b""), ("error.txt", error.as_bytes())]);
        assert_eq!(listing.run().unwrap_err(), said, "{answer}");
    }
}

/// A listing has no time limit, but one that prints no packet for `stall_timeout_s` is killed. Side data is none. The
/// limit and the lines of side data grow together with `ci_factor`, so those take over nine times the limit.
#[test]
fn a_listing_that_stands_still_is_killed() {
    let (limit, lines) = (Duration::from_secs(1) * ci_factor(), 100 * ci_factor() as usize);
    let side_data = format!("{PACKETS}{}", "Skip Samples,0,312,0,0\n".repeat(lines));
    let pauses: Vec<String> = (6..lines).map(|line| format!(r#"{{"after_line":{line},"ms":100}}"#)).collect();
    let slow = format!(
        r#""stdout":"packets.csv","hang_after_line":{},"pauses":[{}]"#,
        PACKETS.lines().count() + lines,
        pauses.join(",")
    );
    for answer in [r#""stdout":"packets.csv","hang_after_line":2"#, slow.as_str()] {
        let mut listing = Listing::new("piece-still", answer, &[("packets.csv", side_data.as_bytes())]);
        listing.limits.no_line = limit;
        // Cancels in the end, so that a broken kill fails the test instead of hanging it.
        listing.cancel_after(limit * 30);
        let started = Instant::now();
        assert_eq!(listing.run().unwrap_err(), "ffprobe printed no packet for stall_timeout_s and was killed");
        let took = started.elapsed();
        assert!(took >= limit + Duration::from_millis(300), "the driver returned before limits.after_kill (S56)");
        assert!(took < limit * 9, "the side data kept the run going");
        assert!(!listing.cancel.is_cancelled(), "the stall rule killed the run, not the test's cancel");
    }
}

#[test]
fn a_cancelled_listing_is_cancelled() {
    let answer = r#""stdout":"packets.csv","hang_after_line":2"#;
    let listing = Listing::new("piece-cancel", answer, &[("packets.csv", PACKETS.as_bytes())]);
    listing.cancel_after(Duration::from_millis(200) * ci_factor());
    assert_eq!(listing.run().unwrap_err(), CANCELLED);
}
