//! The makemkvcon drivers against the stand-in (design parts 5.3, 5.4, 5.6; Ruling S12).

use lazymkv_core::disc::TitleSource;
use lazymkv_core::ipc::OutputStream;
use lazymkv_core::job::{Failure, FailureClass, OutputCause};
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_platform::fakes::FakeHost;
use lazymkv_engine::testkit::{BusyRetry, Stuck};
use lazymkv_platform::{ProcessGuard, StdProcessGuard};
use lazymkv_core::ipc::{CANCELLED, MAKEMKV_STAYS};
use lazymkv_tools::makemkv::{
    busy_with, makemkv_runs, BusyWith, Kill, COPY_SHARE_LOST, EXIT_WAIT_PASSED, LISTING_SILENT,
    READ_ERRORS_PAST_LIMIT, RIP_SHARE_LOST, RIP_SILENT, SCAN_PAST_LIMIT, SCAN_SILENT,
};
use lazymkv_tools::{
    copy, list_drives, rip, scan, CancelToken, CopyOutcome, CopyRun, Limits, MakemkvFlags, RipOutcome, RipRun,
    RipWatch, ScanOutcome, Source, StagingHealth, Struggle, ToolCtx,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const EXE: &str = std::env::consts::EXE_SUFFIX;
const VERSION: &str = "MSG:1005,0,1,\"MakeMKV v2.0.0 win(x64-release) started\",\"%1 started\",\"MakeMKV v2.0.0 win(x64-release)\"\n";
const ADDED_0: &str = "MSG:3307,0,2,\"File 00800.mpls was added as title #0\",\"File %1 was added as title #%2\",\"00800.mpls\",\"0\"\n";
const ADDED_1: &str = "MSG:3307,0,2,\"File 00800.mpls was added as title #1\",\"File %1 was added as title #%2\",\"00800.mpls\",\"1\"\n";
const TITLE: &str = "TINFO:0,9,0,\"1:59:10\"\nTINFO:0,16,0,\"00800.mpls\"\n";
const COMPLETE: &str = "MSG:5011,0,0,\"Operation successfully completed\",\"Operation successfully completed\"\nTCOUNT:1\n";
const SAVING: &str = "MSG:5015,0,0,\"Saving to MKV file\",\"Saving to MKV file\"\n";
const PROGRESS: &str = "PRGV:32768,32768,65536\n";
const SAVED: &str = "MSG:5036,0,1,\"Copy complete. 1 titles saved.\",\"Copy complete. %1 titles saved.\",\"1\"\n";
const FAILED: &str = "MSG:5037,0,2,\"Copy complete. 0 titles saved, 1 failed.\",\"Copy complete. %1 titles saved, %2 failed.\",\"0\",\"1\"\n";
const FILLER: &str = "MSG:1004,0,0,\"Synthetic debug line\",\"Synthetic debug line\"\n";
const READ_ERROR: &str = "MSG:2003,0,3,\"Error 'Scsi error' occurred while reading '/BDMV/STREAM/00001.m2ts' at offset '6144'\",\"Error '%1' occurred while reading '%2' at offset '%3'\",\"Scsi error\",\"/BDMV/STREAM/00001.m2ts\",\"6144\"\n";
const LICENCE: &str = "MSG:5050,0,0,\"Synthetic licence message\",\"Synthetic licence message\"\n";
const REJECTED: &str = "MSG:1009,0,1,\"Profile parsing error: synthetic\",\"Profile parsing error: %1\",\"synthetic\"\n";
const DRIVES: &str = "DRV:0,2,999,12,\"BD-RE SYNTHETIC DRIVE 1.00 SERIAL\",\"SYNTHETIC_MOVIE\",\"tok0\"\nDRV:1,256,999,0,\"\",\"\",\"\"\nMSG:5010,0,0,\"Failed to open disc\",\"Failed to open disc\"\n";
const HEALTHY: StagingHealth = StagingHealth { unanswered: None, out_of_space: false };

/// A staging share that does not answer, with sentence 13 for the root `S`.
fn lost() -> StagingHealth {
    StagingHealth { unanswered: Some("S does not answer (gone)".to_string()), out_of_space: false }
}
const MOVED: &str = "PRGV:65536,65536,65536\n";
/// How MakeMKV gets ready in every rip and copy: it looks for the drives and opens the disc, and counts from nothing in
/// both.
const GETS_READY: &str = concat!(
    "PRGT:5018,0,\"Scanning CD-ROM devices\"\nPRGV:0,0,65536\nPRGV:65536,65536,65536\nPRGV:0,0,65536\n",
    "PRGT:3404,0,\"Opening Blu-ray disc\"\nPRGV:0,0,65536\nPRGV:0,8192,65536\nPRGV:0,13107,65536\n"
);
const SAVES_ALL: &str = "PRGT:5024,0,\"Saving all titles to MKV files\"\n";
const COPIES_ALL: &str = "PRGT:5047,0,\"Copying all files\"\n";
const SAVE_FAILED: &str = concat!(
    "MSG:5003,0,2,\"Failed to save title 0 to file title_t00.mkv\",\"Failed to save title %1 to file %2\",",
    "\"0\",\"title_t00.mkv\"\n"
);
const WRITE_ERROR: &str = concat!(
    "MSG:2019,0,3,\"Error 'The disk is full' occurred while writing 'title_t00.mkv' at offset '4096'\",",
    "\"Error '%1' occurred while writing '%2' at offset '%3'\",\"The disk is full\",\"title_t00.mkv\",\"4096\"\n"
);

/// A stand-in makemkvcon64 in `<scratch>/tools/` with its scenario and replay files beside it (S15).
fn stand_in(scratch: &Scratch, scenario: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let program = scratch.0.join("tools").join(format!("makemkvcon64{EXE}"));
    scratch.write("tools/makemkvcon64.json", scenario);
    for (name, bytes) in files {
        scratch.write(&format!("tools/{name}"), bytes);
    }
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &program).unwrap();
    program
}

struct Env {
    host: FakeHost,
    limits: Limits,
    cancel: CancelToken,
    progress: Mutex<Vec<f64>>,
    /// Makes every tool one that cannot be ended; None for the tools as they are.
    stuck: Option<Stuck>,
}

impl Env {
    fn new() -> Env {
        Env {
            host: FakeHost::new("2026-10-23", 1_800_000_000),
            limits: Limits {
                header: Duration::from_secs(120),
                scan: Duration::from_secs(60),
                exit_wait: Duration::from_secs(60),
                after_kill: Duration::from_millis(10),
                kill_wait: Duration::from_secs(60),
                stall: Duration::from_secs(60),
                no_line: Duration::from_secs(60),
                read_error_rate: 20,
                read_errors: Duration::from_secs(60),
            },
            cancel: CancelToken::default(),
            progress: Mutex::new(Vec::new()),
            stuck: None,
        }
    }

    fn run<R>(&self, f: impl FnOnce(&ToolCtx) -> R) -> R {
        let on_output = |_: OutputStream, _: &str| {};
        let on_progress = |fraction: f64| self.progress.lock().unwrap().push(fraction);
        let stuck = self.stuck.as_ref().map(|stuck| stuck.guard(BusyRetry(StdProcessGuard)));
        let ctx = ToolCtx {
            guard: stuck.as_ref().map_or(&BusyRetry(StdProcessGuard) as &dyn ProcessGuard, |stuck| stuck),
            host: &self.host,
            limits: &self.limits,
            cancel: self.cancel.clone(),
            on_output: &on_output,
            on_progress: &on_progress,
        };
        f(&ctx)
    }

    /// Cancels after 30 s, so that a broken kill fails the test instead of hanging it.
    fn watchdog(&self) {
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(30));
            cancel.cancel();
        });
    }
}

fn flags(scratch: &Scratch) -> MakemkvFlags {
    MakemkvFlags { minlength_s: 120, cache_mb: 1024, profile: scratch.0.join("job.mmcp.xml"), debug: false }
}

fn scan_failure(outcome: &ScanOutcome) -> (Failure, String) {
    match outcome {
        ScanOutcome::Failed { failure, message } => (*failure, message.clone()),
        other => panic!("expected Failed, got {other:?}"),
    }
}

fn rip_failure(outcome: &RipOutcome) -> (Failure, String) {
    match outcome {
        RipOutcome::Failed { failure, message } => (*failure, message.clone()),
        other => panic!("expected Failed, got {other:?}"),
    }
}

const UNKNOWN: Failure = Failure { class: FailureClass::Unknown, output: None };

/// Runs one scan of `stdout` (exit `exit_code`) and returns the outcome and the recorded scan.txt path.
fn scan_once(scratch: &Scratch, env: &Env, stdout: &[u8], exit_code: i32) -> (ScanOutcome, PathBuf) {
    let scenario = format!(r#"{{"responses":[{{"args_contain":["info","disc:0"],"stdout":"scan.txt","exit_code":{exit_code}}}]}}"#);
    let program = stand_in(scratch, &scenario, &[("scan.txt", stdout)]);
    let out = scratch.0.join("job/scan.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let outcome = env.run(|ctx| scan(ctx, &program, &flags(scratch), Source::Disc(0), &out)).unwrap();
    (outcome, out)
}

/// Every mark a rip's watch was given, in order.
#[derive(Default)]
struct Marks(Mutex<Vec<Struggle>>);

impl Marks {
    fn taken(&self) -> Vec<Struggle> {
        self.0.lock().unwrap().clone()
    }
}

/// Runs one rip of title index 0 (source 00800.mpls) under `scenario`, with `rip.txt` holding `stdout`; `staging`
/// answers the watch's share check and `marks` keeps what it marked.
fn rip_watched(
    scratch: &Scratch,
    env: &Env,
    scenario: &str,
    stdout: &str,
    staging: &(dyn Fn() -> StagingHealth + Sync),
    marks: &Marks,
) -> (RipRun, PathBuf, PathBuf) {
    let program = stand_in(scratch, scenario, &[("rip.txt", stdout.as_bytes()), ("placeholder.mkv", b"placeholder bytes")]);
    let dir = scratch.0.join("staging/j-1/rip/t00-00800");
    let out = scratch.0.join("job/t00-00800/rip.txt");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let source = TitleSource::File { name: "00800.mpls".to_string() };
    let struggling = |struggle: Struggle| marks.0.lock().unwrap().push(struggle);
    let watch = RipWatch { staging, struggling: &struggling };
    let ran =
        env.run(|ctx| rip(ctx, &program, &flags(scratch), Source::Disc(0), 0, source, &dir, &out, &watch)).unwrap();
    (ran, dir, out)
}

/// `rip_watched` with a share that always answers `staging`, and the marks dropped.
fn rip_once(
    scratch: &Scratch,
    env: &Env,
    scenario: &str,
    stdout: &str,
    staging: StagingHealth,
) -> (RipRun, PathBuf, PathBuf) {
    rip_watched(scratch, env, scenario, stdout, &move || staging.clone(), &Marks::default())
}

const ONE_MKV: &str = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt",
    "creates":[{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"placeholder.mkv"}]}]}"#;

#[test]
fn a_drive_listing_finds_the_index_and_ignores_msg_5010() {
    let scratch = Scratch::new("drive-list");
    let env = Env::new();
    let program = stand_in(&scratch, r#"{"responses":[{"args_contain":["info","disc:9999"],"stdout":"drive-list.txt"}]}"#,
        &[("drive-list.txt", DRIVES.as_bytes())]);
    let out = scratch.0.join("job/drive-list.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let listing = env.run(|ctx| list_drives(ctx, &program, false, "tok0", &out, None)).unwrap();
    assert_eq!(listing.index, Some(0));
    assert_eq!(listing.summary.drives.len(), 2);
    assert_eq!(listing.run.exit_code, Some(0));
    assert_eq!(listing.kill, Kill::None);
    assert!(listing.ended, "its final message came");
    assert_eq!(fs::read(&out).unwrap(), DRIVES.as_bytes());
    let other = env.run(|ctx| list_drives(ctx, &program, false, "tok1", &out, None)).unwrap();
    assert_eq!(other.index, None);
}

/// Ruling W20 (S57 amended for the listings outside a job): a listing given a limit is killed once the limit passes
/// with no final `MSG:5010`, and `kill` tells that kill from the exit wait's. The limit is 5 s, long enough for a
/// freshly copied stand-in to start while the other tests run, as in `a_scan_past_its_limit_is_killed_and_fails_as_unknown`.
#[test]
fn a_listing_with_a_limit_is_killed_when_it_hangs() {
    let scratch = Scratch::new("drive-list-limit");
    let env = Env::new();
    env.watchdog();
    let program = stand_in(&scratch,
        r#"{"responses":[{"args_contain":["info","disc:9999"],"stdout":"drive-list.txt","hang_after_line":1}]}"#,
        &[("drive-list.txt", DRIVES.as_bytes())]);
    let out = scratch.0.join("selftest/drive-list.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let started = Instant::now();
    let listing =
        env.run(|ctx| list_drives(ctx, &program, false, "tok0", &out, Some(Duration::from_secs(5)))).unwrap();
    assert!(started.elapsed() >= Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
    assert_eq!(listing.kill, Kill::Limit);
    assert!(!listing.ended, "its final message did not come");
    assert!(listing.run.timed_out);
    assert!(!listing.run.cancelled);
    assert_eq!(listing.index, Some(0));
    assert_eq!(fs::read_to_string(&out).unwrap(), format!("{}\n", DRIVES.lines().next().unwrap()));
}

/// S57 for a job's listing: with no limit, a listing that hangs before its final message is killed by no limit, the
/// header limit included; here only the cancel, raised after 3 s, ends it.
#[test]
fn a_listing_without_a_limit_still_waits_for_its_final_message() {
    let scratch = Scratch::new("drive-list-no-limit");
    let mut env = Env::new();
    env.limits.header = Duration::from_secs(1);
    let program = stand_in(&scratch,
        r#"{"responses":[{"args_contain":["info","disc:9999"],"stdout":"drive-list.txt","hang_after_line":1}]}"#,
        &[("drive-list.txt", DRIVES.as_bytes())]);
    let out = scratch.0.join("job/drive-list.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let cancel = env.cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        cancel.cancel();
    });
    let started = Instant::now();
    let listing = env.run(|ctx| list_drives(ctx, &program, false, "tok0", &out, None)).unwrap();
    assert!(started.elapsed() >= Duration::from_secs(3), "{:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
    assert!(listing.run.cancelled);
    assert_eq!(listing.kill, Kill::Cancel);
}

#[test]
fn a_scan_without_5011_and_tcount_fails_as_unknown_whatever_its_exit_code() {
    let scratch = Scratch::new("scan-incomplete");
    let env = Env::new();
    let text = format!("{VERSION}{ADDED_0}{TITLE}");
    let (outcome, _) = scan_once(&scratch, &env, text.as_bytes(), 0);
    let (failure, message) = scan_failure(&outcome);
    assert_eq!(failure, UNKNOWN);
    assert_eq!(message, "the scan ended without MSG:5011 and a TCOUNT line (exit code 0)");
}

#[test]
fn a_complete_scan_succeeds_whatever_its_exit_code() {
    let scratch = Scratch::new("scan-exit-1");
    let env = Env::new();
    let text = format!("{VERSION}{ADDED_0}{TITLE}{COMPLETE}");
    let (outcome, out) = scan_once(&scratch, &env, text.as_bytes(), 1);
    match outcome {
        ScanOutcome::Done { text: read, summary } => {
            assert_eq!(read, text);
            assert!(summary.scan_complete);
        }
        other => panic!("expected Done, got {other:?}"),
    }
    assert_eq!(fs::read(&out).unwrap(), text.as_bytes());
    for suffix in [".stderr", ".timing.jsonl", ".exit.json"] {
        assert!(PathBuf::from(format!("{}{suffix}", out.display())).is_file(), "{suffix}");
    }
}

#[test]
fn a_scan_licence_message_fails_as_licence() {
    let scratch = Scratch::new("scan-licence");
    let env = Env::new();
    let text = format!("{VERSION}{LICENCE}");
    let (outcome, _) = scan_once(&scratch, &env, text.as_bytes(), 0);
    assert_eq!(
        outcome,
        ScanOutcome::Failed {
            failure: Failure { class: FailureClass::Licence, output: None },
            message: "Synthetic licence message".to_string()
        }
    );
}

#[test]
fn a_1009_on_the_scan_is_reported_as_a_rejected_profile() {
    let scratch = Scratch::new("scan-1009");
    let env = Env::new();
    let text = format!("{VERSION}{REJECTED}{ADDED_0}{TITLE}{COMPLETE}");
    let (outcome, _) = scan_once(&scratch, &env, text.as_bytes(), 0);
    assert_eq!(outcome, ScanOutcome::ProfileRejected { text: "Profile parsing error: synthetic".to_string() });
}

/// RP-5: the driver kills a scan past its limit and fails at once; the engine's retry is Task 23's.
#[test]
fn a_scan_past_its_limit_is_killed_and_fails_as_unknown() {
    let scratch = Scratch::new("scan-limit");
    let mut env = Env::new();
    // Long enough for a freshly copied stand-in to start and write its call counter while the other tests run: with
    // 300 ms it was sometimes killed before the counter was written.
    env.limits.scan = Duration::from_secs(5);
    env.watchdog();
    let text = format!("{VERSION}{ADDED_0}");
    let program = stand_in(&scratch,
        r#"{"responses":[{"args_contain":["info","disc:0"],"stdout":"scan.txt","hang_after_line":0}]}"#,
        &[("scan.txt", text.as_bytes())]);
    let out = scratch.0.join("job/scan.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let started = Instant::now();
    let outcome = env.run(|ctx| scan(ctx, &program, &flags(&scratch), Source::Disc(0), &out)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(20));
    let (failure, message) = scan_failure(&outcome);
    assert_eq!(failure, UNKNOWN);
    assert_eq!(message, "the scan did not finish within scan_timeout_min and was killed");
    // Task 10's counter: the stand-in ran once, so the driver did not retry.
    let counted = fs::read_to_string(scratch.0.join("tools/makemkvcon64.calls.json")).unwrap();
    assert_eq!(counted.trim_end(), r#"{"0":1}"#);
}

/// S57 (ruling at the final review): the scan's limit runs only until its final message, so a scan that printed
/// `MSG:5011` and `TCOUNT` and then hangs is killed by the exit wait and says it did not exit, instead of being
/// reported past its limit and scanned again. Here the limit is shorter than the exit wait: at the 30 and 30 defaults
/// the limit, timed from the spawn, also ran out first whenever the final message came after the spawn.
#[test]
fn a_scan_that_hangs_after_its_final_message_is_killed_by_the_exit_wait() {
    let scratch = Scratch::new("scan-exit-wait");
    let mut env = Env::new();
    env.limits.scan = Duration::from_secs(4);
    env.limits.exit_wait = Duration::from_secs(5);
    env.watchdog();
    let text = format!("{VERSION}{ADDED_0}{TITLE}{COMPLETE}");
    let program = stand_in(&scratch,
        r#"{"responses":[{"args_contain":["info","disc:0"],"stdout":"scan.txt","hang_after_line":100}]}"#,
        &[("scan.txt", text.as_bytes())]);
    let out = scratch.0.join("job/scan.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let started = Instant::now();
    let outcome = env.run(|ctx| scan(ctx, &program, &flags(&scratch), Source::Disc(0), &out)).unwrap();
    assert!(started.elapsed() >= Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
    assert_eq!(
        scan_failure(&outcome),
        (UNKNOWN, "makemkvcon did not exit within exit_wait_min of its final message and was killed".to_string())
    );
    assert_eq!(fs::read(&out).unwrap(), text.as_bytes());
}

#[test]
fn a_scan_line_with_invalid_utf8_is_recorded_byte_for_byte_and_read_with_replacement() {
    let scratch = Scratch::new("scan-1252");
    let env = Env::new();
    let mut bytes = VERSION.as_bytes().to_vec();
    bytes.extend_from_slice(b"CINFO:2,0,\"Caf\xe9 Disc\"\n");
    bytes.extend_from_slice(format!("{ADDED_0}{TITLE}{COMPLETE}").as_bytes());
    let (outcome, out) = scan_once(&scratch, &env, &bytes, 0);
    assert_eq!(fs::read(&out).unwrap(), bytes);
    match outcome {
        ScanOutcome::Done { text, .. } => assert!(text.contains("CINFO:2,0,\"Caf\u{fffd} Disc\"")),
        other => panic!("expected Done, got {other:?}"),
    }
}

#[test]
fn a_rip_succeeds_with_one_saved_title_and_one_mkv() {
    let scratch = Scratch::new("rip-ok");
    let env = Env::new();
    let text = format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}{SAVED}");
    let (ran, dir, out) = rip_once(&scratch, &env, ONE_MKV, &text, HEALTHY);
    assert_eq!(ran.outcome, RipOutcome::Ripped { file: dir.join("title_t00.mkv") });
    assert_eq!(ran.run.exit_code, Some(0));
    assert!(ran.summary.title_saved);
    assert_eq!(ran.summary.index_guard, Some(true));
    assert_eq!(*env.progress.lock().unwrap(), vec![0.5]);
    assert_eq!(fs::read(&out).unwrap(), text.as_bytes());
}

/// Spec 9.2 and design part 12.2's exit without a completion message (ruling at the final review): a rip whose output
/// stops before `MSG:5036` fails with exit code 0. The stand-in returns before its `creates`, so no file is written.
#[test]
fn a_rip_that_stops_before_its_success_summary_fails() {
    let scratch = Scratch::new("rip-cut");
    let env = Env::new();
    let scenario =
        r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt","stop_after_line":4,"exit_code":0}]}"#;
    let text = format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}{SAVED}");
    let (ran, dir, out) = rip_once(&scratch, &env, scenario, &text, HEALTHY);
    let message = "the rip ended without a success summary (exit code 0)".to_string();
    assert_eq!(ran.outcome, RipOutcome::Failed { failure: UNKNOWN, message });
    assert_eq!(ran.run.exit_code, Some(0));
    assert!(!ran.summary.title_saved);
    assert_eq!(fs::read(&out).unwrap(), format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}").as_bytes());
    assert!(fs::read_dir(&dir).unwrap().next().is_none());
}

/// The other half of spec 9.2's rule (ruling at the final review): one `.mkv` in the title folder and exit 0 are not
/// enough without `MSG:5036`. The stand-in cannot write a partial file and exit with a non-zero code in one response,
/// so this pins the exit-0 case, which is the one a dropped `title_saved` check would accept.
#[test]
fn a_rip_with_one_mkv_and_exit_0_but_no_success_summary_fails() {
    let scratch = Scratch::new("rip-unsaved");
    let env = Env::new();
    let (ran, dir, _) = rip_once(&scratch, &env, ONE_MKV, &format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}"), HEALTHY);
    assert!(dir.join("title_t00.mkv").is_file());
    assert_eq!(ran.run.exit_code, Some(0));
    let message = "the rip ended without a success summary (exit code 0)".to_string();
    assert_eq!(rip_failure(&ran.outcome), (UNKNOWN, message));
}

#[test]
fn a_rip_with_two_mkv_files_fails() {
    let scratch = Scratch::new("rip-two");
    let env = Env::new();
    let scenario = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt","creates":[
        {"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"placeholder.mkv"},
        {"dir_arg_from_end":1,"name":"title_t01.mkv","copy_from":"placeholder.mkv"}]}]}"#;
    let (ran, _, _) = rip_once(&scratch, &env, scenario, &format!("{VERSION}{ADDED_0}{SAVING}{SAVED}"), HEALTHY);
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, UNKNOWN);
    assert_eq!(message, "the title folder holds 2 .mkv files, not one");
}

#[test]
fn an_index_mismatch_kills_the_rip() {
    let scratch = Scratch::new("rip-drift");
    let mut env = Env::new();
    env.limits.after_kill = Duration::from_millis(300);
    env.watchdog();
    let scenario = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt","hang_after_line":3}]}"#;
    let started = Instant::now();
    let (ran, _, _) = rip_once(&scratch, &env, scenario, &format!("{VERSION}{ADDED_1}{SAVING}{PROGRESS}{SAVED}"), HEALTHY);
    assert!(started.elapsed() >= Duration::from_millis(300), "the driver returned before limits.after_kill (S56)");
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(ran.outcome, RipOutcome::IndexMismatch);
    assert_eq!(ran.summary.index_guard, Some(false));
    assert_ne!(ran.run.exit_code, Some(0));
}

#[test]
fn a_licence_message_during_a_rip_is_rip_outcome_licence() {
    let scratch = Scratch::new("rip-licence");
    let env = Env::new();
    let (ran, _, _) = rip_once(&scratch, &env, ONE_MKV, &format!("{VERSION}{ADDED_0}{SAVING}{LICENCE}{FAILED}"), HEALTHY);
    assert_eq!(ran.outcome, RipOutcome::Licence { message: "Synthetic licence message".to_string() });
}

#[test]
fn a_1009_first_seen_on_a_rip_fails_the_title_as_unknown() {
    let scratch = Scratch::new("rip-1009");
    let env = Env::new();
    let (ran, _, _) = rip_once(&scratch, &env, ONE_MKV, &format!("{VERSION}{REJECTED}{ADDED_0}{SAVING}{SAVED}"), HEALTHY);
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, UNKNOWN);
    assert_eq!(message, "MakeMKV rejected the profile on the rip: Profile parsing error: synthetic");
}

#[test]
fn a_rip_with_2003_and_a_healthy_share_fails_as_media_read_error() {
    let scratch = Scratch::new("rip-2003");
    let env = Env::new();
    let (ran, _, _) = rip_once(&scratch, &env, ONE_MKV, &format!("{VERSION}{ADDED_0}{SAVING}{READ_ERROR}{FAILED}"), HEALTHY);
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::MediaReadError, output: None });
    assert_eq!(message, "MakeMKV reported the title failed (exit code 0)");
}

#[test]
fn a_rip_with_the_share_unreachable_fails_as_output_share_unreachable() {
    let scratch = Scratch::new("rip-share");
    let env = Env::new();
    let (ran, _, _) = rip_once(&scratch, &env, ONE_MKV, &format!("{VERSION}{ADDED_0}{SAVING}{FAILED}"), lost());
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) });
    // OR-5: the message says the share does not answer.
    assert_eq!(message, "MakeMKV reported the title failed (exit code 0); S does not answer (gone)");
}

/// Review round 1, V6 (design part 5.6 step 6, spec 10.2): a title folder that cannot be listed after a rip MakeMKV
/// ended by itself fails the title, classed with the staging check like any failed title, and the listing error is
/// appended to MakeMKV's verdict; `rip` no longer returns `Err` for it. A regular file stands where the folder should
/// be, and the scenario has no `creates`, so the stand-in never touches it. The stand-in is installed once; only its
/// `rip.txt` changes between the two rips.
#[test]
fn a_rip_whose_title_folder_cannot_be_listed_is_classed_with_the_staging_share() {
    let scratch = Scratch::new("rip-unlisted");
    let env = Env::new();
    let scenario = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt"}]}"#;
    let failed = format!("{VERSION}{ADDED_0}{SAVING}{FAILED}");
    let program = stand_in(&scratch, scenario, &[("rip.txt", failed.as_bytes())]);
    let dir = scratch.0.join("staging/j-1/rip/t00-00800");
    let out = scratch.0.join("job/t00-00800/rip.txt");
    fs::create_dir_all(dir.parent().unwrap()).unwrap();
    fs::write(&dir, b"not a folder").unwrap();
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let unlisted = fs::read_dir(&dir).unwrap_err();
    assert_ne!(unlisted.kind(), std::io::ErrorKind::NotFound, "the guard: a file is not a missing folder");
    let rip_with = |staging: StagingHealth| {
        let source = TitleSource::File { name: "00800.mpls".to_string() };
        let watch = RipWatch { staging: &move || staging.clone(), struggling: &|_| {} };
        env.run(|ctx| rip(ctx, &program, &flags(&scratch), Source::Disc(0), 0, source, &dir, &out, &watch))
            .expect("a folder that cannot be listed fails the title, it is not an error of the run")
    };

    let ran = rip_with(lost());
    assert_eq!(ran.run.exit_code, Some(0));
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) });
    assert!(message.starts_with("MakeMKV reported the title failed (exit code 0); "), "{message}");
    assert!(message.contains(&dir.display().to_string()), "{message}");
    assert!(message.ends_with("; S does not answer (gone)"), "{message}");

    scratch.write("tools/rip.txt", format!("{VERSION}{ADDED_0}{SAVING}{SAVED}"));
    let ran = rip_with(HEALTHY);
    assert!(ran.summary.title_saved);
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, UNKNOWN);
    assert!(message.starts_with("the title folder could not be listed (exit code 0); "), "{message}");
    assert!(message.contains(&dir.display().to_string()), "{message}");
}

/// T35-R7: a rip the exit wait killed after its final message is classed by the share check with "read errors" true,
/// so a healthy share gives `MediaReadError`, and its message is sentence 7. The exit wait is also the silence limit
/// before the final message, so it is 2 s here: long enough for a freshly copied stand-in to print its first line
/// while the other tests run.
#[test]
fn a_rip_that_does_not_exit_within_the_exit_wait_is_killed_and_fails_saying_so() {
    let scratch = Scratch::new("rip-exit-wait");
    let mut env = Env::new();
    env.limits.exit_wait = Duration::from_secs(2);
    env.watchdog();
    let scenario = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt","hang_after_line":4}]}"#;
    let (ran, _, _) = rip_once(&scratch, &env, scenario, &format!("{VERSION}{ADDED_0}{SAVING}{SAVED}{FILLER}"), HEALTHY);
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::MediaReadError, output: None });
    assert_eq!(message, format!("{EXIT_WAIT_PASSED}: process did not exit"));
    let sentence =
        "makemkvcon did not exit within exit_wait_min of its final message and was killed: process did not exit";
    assert_eq!(message, sentence);
    assert!(ran.run.timed_out);
    assert!(!ran.run.cancelled);
}

/// S55, T35-R32: a `makemkvcon` that runs already makes the job wait for its end (`ToolMissing`); MakeMKV's open window
/// stays a failure of the step.
#[test]
fn another_makemkvcon_running_fails_the_step_naming_it() {
    let scratch = Scratch::new("busy");
    let env = Env::new();
    env.host.set_running(vec!["makemkvcon64.exe".to_string()]);
    let (outcome, out) = scan_once(&scratch, &env, format!("{VERSION}{COMPLETE}").as_bytes(), 0);
    let refusal = (WAITS_FOR_ITS_END, "another MakeMKV process is running: makemkvcon64.exe".to_string());
    assert_eq!(scan_failure(&outcome), refusal);
    assert!(!out.exists());
    let (ran, _, _) = rip_once(&scratch, &env, ONE_MKV, &format!("{VERSION}{ADDED_0}{SAVING}{SAVED}"), HEALTHY);
    assert_eq!(rip_failure(&ran.outcome), refusal);
    let copied = format!("{VERSION}{BACKING_UP}{COPY_DONE}");
    let (ran, _, _) = copy_watched(&scratch, &env, SILENT_COPY, &copied, &|| HEALTHY, &Marks::default());
    assert_eq!(copy_failure(&ran.outcome), refusal);
    assert_eq!(makemkv_runs(&env.host), Some(refusal));
    let listed = env.run(|ctx| list_drives(ctx, &scratch.0.join(format!("tools/makemkvcon64{EXE}")), false, "tok0",
        &scratch.0.join("job/drive-list.txt"), None));
    let error = listed.unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::ResourceBusy);
    assert_eq!(error.to_string(), "another MakeMKV process is running: makemkvcon64.exe");
    assert_eq!(busy_with(&error), Some(BusyWith::CommandLine));
    env.host.set_running(vec!["MakeMKV.exe".to_string()]);
    let (ran, _, _) = rip_once(&scratch, &env, ONE_MKV, &format!("{VERSION}{ADDED_0}{SAVING}{SAVED}"), HEALTHY);
    let window = (UNKNOWN, "another MakeMKV process is running: MakeMKV.exe".to_string());
    assert_eq!(rip_failure(&ran.outcome), window);
    assert_eq!(makemkv_runs(&env.host), Some(window));
    env.host.set_running(vec!["explorer.exe".to_string()]);
    assert_eq!(makemkv_runs(&env.host), None);
}

/// AP-R10, AP-R12: each run of MakeMKV gets its key first, a run that is refused gets none, and a key that can't be
/// copied changes nothing about the run.
#[test]
fn makemkv_gets_its_key_before_each_run() {
    let scratch = Scratch::new("key-brought");
    let env = Env::new();
    let text = format!("{VERSION}{COMPLETE}");
    let (first, _) = scan_once(&scratch, &env, text.as_bytes(), 0);
    assert_eq!(env.host.key_brought(), 1);
    let program = scratch.0.join(format!("tools/makemkvcon64{EXE}"));
    let list = scratch.0.join("job/drive-list.txt");
    env.run(|ctx| list_drives(ctx, &program, false, "tok0", &list, None)).unwrap();
    assert_eq!(env.host.key_brought(), 2);
    env.host.set_running(vec!["MakeMKV.exe".to_string()]);
    env.run(|ctx| list_drives(ctx, &program, false, "tok0", &list, None)).unwrap_err();
    assert_eq!(env.host.key_brought(), 2);
    env.host.set_running(Vec::new());
    env.host.set_key_trouble("access denied");
    let (second, _) = scan_once(&scratch, &env, text.as_bytes(), 0);
    assert_eq!(env.host.key_brought(), 3);
    assert_eq!(second, first);
}

/// The failure that makes a job wait until a `makemkvcon` that runs has ended (T35-R32).
const WAITS_FOR_ITS_END: Failure = Failure { class: FailureClass::ToolMissing, output: None };

/// T35-R31: a rip and a copy whose `makemkvcon` cannot be ended keep the class of the kill, and their message says that
/// it still runs. A cancelled one keeps the cancel's words alone, by which the app knows a cancelled job.
#[test]
fn a_makemkvcon_that_cannot_be_ended_keeps_the_class_and_is_named_in_the_message() {
    let lost_share = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
    let env = || {
        let mut env = Env::new();
        env.limits.stall = Duration::from_millis(100);
        env.limits.kill_wait = Duration::from_millis(300);
        env.stuck = Some(Stuck::default());
        env.watchdog();
        env
    };
    let ends = |env: &Env| env.stuck.as_ref().unwrap().free();

    let (scratch, rip_env) = (Scratch::new("rip-stuck"), env());
    let (ran, _, _) = rip_watched(&scratch, &rip_env, STALLED_RIP, &stalled_text(), &lost, &Marks::default());
    assert_eq!(rip_failure(&ran.outcome), (lost_share, format!("{RIP_SHARE_LOST}; {MAKEMKV_STAYS}")));
    assert!(ran.run.left_running);
    ends(&rip_env);

    let (scratch, copy_env) = (Scratch::new("copy-stuck"), env());
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{COPY_DONE}");
    let (ran, _, _) = copy_watched(&scratch, &copy_env, SILENT_COPY, &text, &lost, &Marks::default());
    assert_eq!(copy_failure(&ran.outcome), (lost_share, format!("{COPY_SHARE_LOST}; {MAKEMKV_STAYS}")));
    assert!(ran.run.left_running);
    ends(&copy_env);

    let (scratch, cancelled) = (Scratch::new("rip-stuck-cancelled"), env());
    let (ran, _, _) = rip_watched(&scratch, &cancelled, STALLED_RIP, &stalled_text(), &|| {
        cancelled.cancel.cancel();
        HEALTHY
    }, &Marks::default());
    assert_eq!(rip_failure(&ran.outcome).1, CANCELLED);
    assert!(ran.run.left_running && ran.run.cancelled);
    ends(&cancelled);
}

/// T35-R32: a scan whose `makemkvcon` cannot be ended wrote nothing to staging and keeps the drive, or a file of the
/// copy it reads, so whatever killed it the job waits for its end. A cancelled one stays cancelled.
#[test]
fn a_scan_that_cannot_be_ended_waits_for_its_end() {
    let hangs = r#"{"responses":[{"args_contain":["info","disc:0"],"stdout":"scan.txt","hang_after_line":1}]}"#;
    let ran = |name: &str, change: &dyn Fn(&mut Env)| {
        let scratch = Scratch::new(name);
        let mut env = Env::new();
        env.limits.kill_wait = Duration::from_millis(300);
        env.stuck = Some(Stuck::default());
        change(&mut env);
        let program = stand_in(&scratch, hangs, &[("scan.txt", VERSION.as_bytes())]);
        let out = scratch.0.join("job/scan.txt");
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        let scanned = env.run(|ctx| scan(ctx, &program, &flags(&scratch), Source::Disc(0), &out));
        env.stuck.as_ref().unwrap().free();
        scan_failure(&scanned.unwrap())
    };
    let waits = |why: &str| (WAITS_FOR_ITS_END, format!("{why}; {MAKEMKV_STAYS}"));
    let silent = ran("scan-stuck-silent", &|env| env.limits.no_line = Duration::from_millis(500));
    assert_eq!(silent, waits(SCAN_SILENT));
    let slow = ran("scan-stuck-limit", &|env| env.limits.scan = Duration::from_millis(500));
    assert_eq!(slow, waits(SCAN_PAST_LIMIT));
    assert_eq!(ran("scan-stuck-cancelled", &|env| env.cancel.cancel()), (UNKNOWN, CANCELLED.to_string()));
}

/// The shape of a copy that prints three lines, then nothing until it is killed.
const SILENT_COPY: &str =
    r#"{"responses":[{"args_contain":["backup","disc:0"],"stdout":"copy.txt","hang_after_line":3}]}"#;

// ---- The watchdogs of makemkvcon (T35-R5 to T35-R9) ----

/// The shape of `movie-direct-rip-stall`, shortened (T35-E6): the first lines and a `PRGV` line, then the same `PRGV`
/// line twice with 500 ms before each, then a moved `PRGV` line and the success summary. The title is saved.
const STALLED_RIP: &str = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt",
    "pauses":[{"after_line":4,"ms":500},{"after_line":5,"ms":500}],
    "creates":[{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"placeholder.mkv"}]}]}"#;

fn stalled_text() -> String {
    format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}{PROGRESS}{PROGRESS}{MOVED}{SAVED}")
}

/// The shape of `movie-direct-hang`: the first three lines, then silence until killed.
const SILENT_RIP: &str = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt","hang_after_line":3}]}"#;

/// A rip that exits 1 with no file, as `movie-direct-read-errors` and `movie-direct-write-error` do.
const FAILED_RIP: &str = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt","exit_code":1}]}"#;

/// `count` read errors after the first three lines, then `MSG:5003` and the final `MSG:5037`.
fn read_errors_text(count: usize) -> String {
    format!("{VERSION}{ADDED_0}{SAVING}{}{SAVE_FAILED}{FAILED}", READ_ERROR.repeat(count))
}

const MEDIA_READ_ERROR: Failure = Failure { class: FailureClass::MediaReadError, output: None };

/// T35-R6: each time `stall` passes without progress the share is asked; a healthy one marks the drive and the count
/// starts again, so the rip goes on and saves its title.
#[test]
fn a_rip_without_progress_and_a_healthy_share_is_marked_struggling_and_goes_on() {
    let scratch = Scratch::new("rip-stall-healthy");
    let mut env = Env::new();
    env.limits.stall = Duration::from_millis(100);
    env.watchdog();
    let marks = Marks::default();
    let asked = AtomicUsize::new(0);
    let staging = || {
        asked.fetch_add(1, Ordering::SeqCst);
        HEALTHY
    };
    let (ran, dir, _) = rip_watched(&scratch, &env, STALLED_RIP, &stalled_text(), &staging, &marks);
    assert_eq!(ran.outcome, RipOutcome::Ripped { file: dir.join("title_t00.mkv") });
    let taken = marks.taken();
    assert!(taken.contains(&Struggle::NoProgress), "{taken:?}");
    assert!(!taken.contains(&Struggle::ReadErrors), "{taken:?}");
    // The count starts again after a healthy answer, so one stall asks the share again.
    assert!(asked.load(Ordering::SeqCst) > 1, "asked {} times", asked.load(Ordering::SeqCst));
}

/// T35-R6: a rip without progress whose staging share does not answer is ended, failing as `Output` with
/// `ShareUnreachable` and sentence 8.
#[test]
fn a_rip_without_progress_and_a_lost_share_is_ended_as_output() {
    let scratch = Scratch::new("rip-stall-lost");
    let mut env = Env::new();
    env.limits.stall = Duration::from_millis(100);
    env.watchdog();
    let marks = Marks::default();
    let (ran, _, _) = rip_watched(&scratch, &env, STALLED_RIP, &stalled_text(), &lost, &marks);
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) });
    assert_eq!(message, RIP_SHARE_LOST);
    assert_eq!(
        RIP_SHARE_LOST,
        "makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the rip was ended"
    );
    // A killed process has no exit code on Unix and exit code 1 on Windows. Left alone, the stand-in ends with 0.
    assert_ne!(ran.run.exit_code, Some(0), "the stand-in was killed");
    assert!(!ran.run.cancelled);
    assert!(marks.taken().is_empty(), "{:?}", marks.taken());
}

/// T35-R6: the share is asked each time `stall` passes, not once, so a share that drops later in one long stall is
/// still seen and ends the rip.
#[test]
fn a_share_lost_later_in_one_stall_still_ends_the_rip() {
    let scratch = Scratch::new("rip-stall-lost-later");
    let mut env = Env::new();
    env.limits.stall = Duration::from_millis(100);
    env.watchdog();
    let marks = Marks::default();
    let asked = AtomicUsize::new(0);
    let staging = || if asked.fetch_add(1, Ordering::SeqCst) == 0 { HEALTHY } else { lost() };
    let (ran, _, _) = rip_watched(&scratch, &env, STALLED_RIP, &stalled_text(), &staging, &marks);
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) });
    assert_eq!(message, RIP_SHARE_LOST);
    assert_eq!(marks.taken(), vec![Struggle::NoProgress], "the healthy first answer marked the drive");
    assert_ne!(ran.run.exit_code, Some(0), "the stand-in was killed");
}

/// T35-R7: a rip that prints no line for `exit_wait` before its final message is killed, and a healthy share classes
/// it as `MediaReadError` with sentence 6.
#[test]
fn a_silent_rip_is_killed_after_the_exit_wait_and_fails_as_media_read_error() {
    let scratch = Scratch::new("rip-silent");
    let mut env = Env::new();
    env.limits.exit_wait = Duration::from_millis(300);
    env.limits.stall = Duration::from_secs(10);
    env.watchdog();
    let (ran, _, _) = rip_once(&scratch, &env, SILENT_RIP, &format!("{VERSION}{ADDED_0}{SAVING}{SAVED}"), HEALTHY);
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, MEDIA_READ_ERROR);
    assert_eq!(message, RIP_SILENT);
    assert_eq!(RIP_SILENT, "makemkvcon printed no line for exit_wait_min and was killed: process did not exit");
    assert_ne!(ran.run.exit_code, Some(0), "the stand-in was killed");
    assert!(ran.run.timed_out);
    assert!(!ran.run.cancelled);
}

/// T35-R7: the silent rip's share check comes first, so a lost share gives `Output` with `ShareUnreachable`, and the
/// message says the share does not answer (OR-5).
#[test]
fn a_silent_rip_with_the_share_lost_fails_as_output() {
    let scratch = Scratch::new("rip-silent-lost");
    let mut env = Env::new();
    env.limits.exit_wait = Duration::from_millis(300);
    env.limits.stall = Duration::from_secs(10);
    env.watchdog();
    let (ran, _, _) = rip_once(&scratch, &env, SILENT_RIP, &format!("{VERSION}{ADDED_0}{SAVING}{SAVED}"), lost());
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) });
    assert_eq!(message, format!("{RIP_SILENT}; S does not answer (gone)"));
}

/// T35-R8: more than `read_error_rate` read errors within a minute mark the drive struggling; the rip still ends by
/// itself and fails as `MediaReadError`.
#[test]
fn more_read_errors_in_a_minute_than_the_rate_mark_the_drive_struggling() {
    let scratch = Scratch::new("rip-read-errors");
    let mut env = Env::new();
    env.limits.read_error_rate = 20;
    let marks = Marks::default();
    let (ran, _, _) = rip_watched(&scratch, &env, FAILED_RIP, &read_errors_text(25), &|| HEALTHY, &marks);
    assert_eq!(marks.taken(), vec![Struggle::ReadErrors]);
    let (failure, _) = rip_failure(&ran.outcome);
    assert_eq!(failure, MEDIA_READ_ERROR);
    assert_eq!(ran.run.exit_code, Some(1));
}

/// T35-R8: exactly the rate does not mark the drive.
#[test]
fn read_errors_at_the_rate_do_not_mark_it() {
    let scratch = Scratch::new("rip-read-errors-rate");
    let mut env = Env::new();
    env.limits.read_error_rate = 25;
    let marks = Marks::default();
    let (ran, _, _) = rip_watched(&scratch, &env, FAILED_RIP, &read_errors_text(25), &|| HEALTHY, &marks);
    assert!(marks.taken().is_empty(), "{:?}", marks.taken());
    assert_eq!(rip_failure(&ran.outcome).0, MEDIA_READ_ERROR);
}

/// Z14 (review focus 5): a `MSG:2003` line is a line, so a rip that prints only read errors for longer than the exit
/// wait is never killed as silent: such a run is ended by the read errors' own limit (PU5-R13), which this test leaves
/// at 60 s. The shape of `movie-direct-read-errors-slow`: 30 read errors with 100 ms before each, then the same ending.
/// The exit wait is 2 s, so a freshly copied stand-in's start stays well under it.
#[test]
fn a_rip_that_keeps_printing_read_errors_is_never_killed_as_silent() {
    let scratch = Scratch::new("rip-read-errors-slow");
    let mut env = Env::new();
    env.limits.exit_wait = Duration::from_secs(2);
    env.watchdog();
    let pauses: Vec<String> = (3..33).map(|line| format!(r#"{{"after_line":{line},"ms":100}}"#)).collect();
    let scenario = format!(
        r#"{{"responses":[{{"args_contain":["mkv","disc:0"],"stdout":"rip.txt","exit_code":1,"pauses":[{}]}}]}}"#,
        pauses.join(",")
    );
    let started = Instant::now();
    let (ran, _, _) = rip_once(&scratch, &env, &scenario, &read_errors_text(30), HEALTHY);
    assert!(started.elapsed() > env.limits.exit_wait, "{:?}", started.elapsed());
    assert_eq!(ran.run.exit_code, Some(1), "the run ended by itself");
    assert!(!ran.run.timed_out);
    assert_eq!(rip_failure(&ran.outcome).0, MEDIA_READ_ERROR);
}

/// The shape of `movie-direct-write-error`: one `MSG:2019`, then `MSG:5003` and the final message, exit 1.
#[test]
fn a_write_error_fails_the_title_as_output() {
    let scratch = Scratch::new("rip-write-error");
    let env = Env::new();
    let text = format!("{VERSION}{ADDED_0}{SAVING}{WRITE_ERROR}{SAVE_FAILED}{FAILED}");
    let (ran, _, _) = rip_once(&scratch, &env, FAILED_RIP, &text, HEALTHY);
    let (failure, _) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::Output, output: Some(OutputCause::WriteError) });
}

// ---- The share that a call tells of, and its opening of the disc ----

/// The page shows what the driver tells of, so the count of the drives and of the opening stays here: 0%, 100%, 0%,
/// 20% and 0% again before the copy began.
#[test]
fn a_rip_tells_only_how_far_the_copy_is() {
    let scratch = Scratch::new("rip-copy-share");
    let env = Env::new();
    let text = format!("{VERSION}{GETS_READY}{ADDED_0}{SAVES_ALL}{SAVING}PRGV:0,0,65536\n{PROGRESS}{MOVED}{SAVED}");
    let (ran, dir, _) = rip_once(&scratch, &env, ONE_MKV, &text, HEALTHY);
    assert_eq!(ran.outcome, RipOutcome::Ripped { file: dir.join("title_t00.mkv") });
    assert_eq!(*env.progress.lock().unwrap(), [0.0, 0.5, 1.0]);
}

#[test]
fn a_whole_disc_copy_tells_only_how_far_the_copy_is() {
    let scratch = Scratch::new("copy-copy-share");
    let env = Env::new();
    let text = format!("{VERSION}{GETS_READY}{BACKING_UP}{COPIES_ALL}PRGV:0,0,65536\n{PROGRESS}{MOVED}{COPY_DONE}");
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(0), &text, &|| HEALTHY, &Marks::default());
    assert_eq!(ran.outcome, CopyOutcome::Copied { hash_errors: false });
    assert_eq!(*env.progress.lock().unwrap(), [0.0, 0.5, 1.0]);
}

/// Nobody is told how far the opening is, but it moves, so neither the stall nor the read errors' limit ends a disc
/// that opens slowly, and its drive is not marked. The shape of `progress_between_read_errors_starts_the_limit_again`,
/// with a share that would end the rip at the first stall.
#[test]
fn a_disc_that_opens_slowly_is_neither_ended_nor_marked() {
    let scratch = Scratch::new("rip-slow-opening");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(4);
    env.limits.stall = Duration::from_secs(4);
    env.limits.read_error_rate = 100;
    env.watchdog();
    let pairs: String = [MOVED, PROGRESS].iter().cycle().take(40).map(|moved| format!("{READ_ERROR}{moved}")).collect();
    let text = format!("{VERSION}{GETS_READY}{pairs}{SAVE_FAILED}{FAILED}");
    let first = 1 + GETS_READY.lines().count();
    let marks = Marks::default();
    let started = Instant::now();
    let (ran, _, _) =
        rip_watched(&scratch, &env, &slow_scenario("mkv", "rip.txt", first, 80, 1), &text, &lost, &marks);
    assert!(started.elapsed() > env.limits.read_errors, "{:?}", started.elapsed());
    assert!(!ran.run.timed_out);
    assert_eq!(ran.run.exit_code, Some(1), "the run ended by itself");
    assert!(marks.taken().is_empty(), "{:?}", marks.taken());
    assert!(env.progress.lock().unwrap().is_empty(), "{:?}", env.progress.lock().unwrap());
}

// ---- The limit on read errors without progress (PU5-R13) ----

/// A call of `command` that replays `file` and exits with `exit_code`, with 100 ms before each of the `count` lines
/// that follow the first `first`.
fn slow_scenario(command: &str, file: &str, first: usize, count: usize, exit_code: i32) -> String {
    let pauses: Vec<String> =
        (first..first + count).map(|line| format!(r#"{{"after_line":{line},"ms":100}}"#)).collect();
    format!(
        r#"{{"responses":[{{"args_contain":["{command}","disc:0"],"stdout":"{file}","exit_code":{exit_code},
            "pauses":[{}]}}]}}"#,
        pauses.join(",")
    )
}

/// 100 read errors, one every 100 ms: a run of 10 s that no progress moves. The stand-in left alone exits with 0.
fn only_read_errors() -> (String, String) {
    (slow_scenario("mkv", "rip.txt", 3, 100, 0), read_errors_text(100))
}

/// PU5-R13: a rip that only prints read errors is ended once `read_errors` has passed with no moved `PRGV`, and a
/// healthy share classes it as `MediaReadError` with sentence 5.
#[test]
fn a_rip_that_only_prints_read_errors_is_ended_after_the_limit() {
    let scratch = Scratch::new("rip-read-errors-limit");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(1);
    env.watchdog();
    let (scenario, text) = only_read_errors();
    let (ran, _, _) = rip_once(&scratch, &env, &scenario, &text, HEALTHY);
    assert_eq!(rip_failure(&ran.outcome), (MEDIA_READ_ERROR, READ_ERRORS_PAST_LIMIT.to_string()));
    assert_eq!(
        READ_ERRORS_PAST_LIMIT,
        "makemkvcon printed read errors with no progress for read_error_limit_min and was killed"
    );
    assert!(ran.run.timed_out);
    assert!(!ran.run.cancelled);
    assert_ne!(ran.run.exit_code, Some(0), "the stand-in was killed");
}

/// PU5-R13: a moved `PRGV` starts the limit again, so a rip that goes on between its read errors ends by itself,
/// however long it takes. A `PRGV` comes first, so that a slow process start is not counted against the first error.
#[test]
fn progress_between_read_errors_starts_the_limit_again() {
    let scratch = Scratch::new("rip-read-errors-progress");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(4);
    env.watchdog();
    let pairs: String = [MOVED, PROGRESS].iter().cycle().take(40).map(|moved| format!("{READ_ERROR}{moved}")).collect();
    let text = format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}{pairs}{SAVE_FAILED}{FAILED}");
    let scenario = slow_scenario("mkv", "rip.txt", 4, 80, 1);
    let started = Instant::now();
    let (ran, _, _) = rip_once(&scratch, &env, &scenario, &text, HEALTHY);
    assert!(started.elapsed() > env.limits.read_errors, "{:?}", started.elapsed());
    assert!(!ran.run.timed_out);
    assert_eq!(ran.run.exit_code, Some(1), "the run ended by itself");
    assert_eq!(rip_failure(&ran.outcome).0, MEDIA_READ_ERROR);
}

/// PU5-R13: the limit has its own clock. The stall check starts its count again after each healthy answer, which does
/// not start the limit again.
#[test]
fn the_stall_check_does_not_start_the_limit_again() {
    let scratch = Scratch::new("rip-read-errors-stall");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(1);
    env.limits.stall = Duration::from_millis(100);
    env.watchdog();
    let marks = Marks::default();
    let (scenario, text) = only_read_errors();
    let (ran, _, _) = rip_watched(&scratch, &env, &scenario, &text, &|| HEALTHY, &marks);
    assert_eq!(rip_failure(&ran.outcome), (MEDIA_READ_ERROR, READ_ERRORS_PAST_LIMIT.to_string()));
    assert!(ran.run.timed_out);
    let taken = marks.taken();
    assert!(taken.contains(&Struggle::NoProgress), "{taken:?}");
}

/// PU5-R13: without a read error the limit ends nothing, however long the progress stands still.
#[test]
fn a_long_still_stretch_without_a_read_error_is_not_ended_by_the_limit() {
    let scratch = Scratch::new("rip-read-errors-none");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_millis(100);
    env.watchdog();
    let (ran, dir, _) = rip_once(&scratch, &env, STALLED_RIP, &stalled_text(), HEALTHY);
    assert_eq!(ran.outcome, RipOutcome::Ripped { file: dir.join("title_t00.mkv") });
    assert!(!ran.run.timed_out);
}

/// PU5-R13: a read error counts only until the next moved `PRGV`, so a still stretch after that ends nothing. This is
/// the shape of the harmless read errors of a good DVD rip. The first `PRGV` keeps a slow process start out of the
/// test.
#[test]
fn an_early_read_error_followed_by_progress_does_not_count() {
    let scratch = Scratch::new("rip-read-errors-early");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(1);
    env.watchdog();
    let scenario = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt",
        "pauses":[{"after_line":6,"ms":5000}],
        "creates":[{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"placeholder.mkv"}]}]}"#;
    let text = format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}{READ_ERROR}{MOVED}{SAVED}");
    let (ran, dir, _) = rip_once(&scratch, &env, scenario, &text, HEALTHY);
    assert_eq!(ran.outcome, RipOutcome::Ripped { file: dir.join("title_t00.mkv") });
    assert!(!ran.run.timed_out);
}

/// PU5-R13: the limit holds only before the final message. A rip that read an error and then printed its saved message
/// is left to the exit wait (S57), however long it takes to exit, though no `PRGV` moved after the error. The pause
/// comes after the last line, and the first `PRGV` keeps a slow process start out of the test.
#[test]
fn a_rip_that_saved_its_title_is_not_ended_by_the_limit() {
    let scratch = Scratch::new("rip-read-errors-saved");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(1);
    env.watchdog();
    let scenario = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt",
        "pauses":[{"after_line":6,"ms":5000}],
        "creates":[{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"placeholder.mkv"}]}]}"#;
    let text = format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}{READ_ERROR}{SAVED}");
    let (ran, dir, _) = rip_once(&scratch, &env, scenario, &text, HEALTHY);
    assert_eq!(ran.outcome, RipOutcome::Ripped { file: dir.join("title_t00.mkv") });
    assert!(!ran.run.timed_out);
}

/// PU5-R13: the limit is a rip's and a copy's. A scan that read an error and then stood still is left to its own limits
/// (T35-R9), and gives its normal result.
#[test]
fn a_scan_with_a_read_error_is_not_ended_by_the_limit() {
    let scratch = Scratch::new("scan-read-errors");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(1);
    env.watchdog();
    let text = format!("{VERSION}{ADDED_0}{TITLE}{READ_ERROR}{COMPLETE}");
    let program = stand_in(&scratch,
        r#"{"responses":[{"args_contain":["info","disc:0"],"stdout":"scan.txt",
            "pauses":[{"after_line":5,"ms":5000}]}]}"#,
        &[("scan.txt", text.as_bytes())]);
    let out = scratch.0.join("job/scan.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let outcome = env.run(|ctx| scan(ctx, &program, &flags(&scratch), Source::Disc(0), &out)).unwrap();
    match outcome {
        ScanOutcome::Done { text: read, summary } => {
            assert_eq!(read, text);
            assert!(summary.scan_complete);
        }
        other => panic!("expected Done, got {other:?}"),
    }
}

/// PU5-R13: the share is asked after the kill, so a lost share gives `Output` with `ShareUnreachable`, and the message
/// says the share does not answer (OR-5).
#[test]
fn read_errors_past_the_limit_with_the_share_lost_are_output() {
    let scratch = Scratch::new("rip-read-errors-limit-lost");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(1);
    env.watchdog();
    let (scenario, text) = only_read_errors();
    let (ran, _, _) = rip_once(&scratch, &env, &scenario, &text, lost());
    let (failure, message) = rip_failure(&ran.outcome);
    assert_eq!(failure, Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) });
    assert_eq!(message, format!("{READ_ERRORS_PAST_LIMIT}; S does not answer (gone)"));
    assert!(ran.run.timed_out);
}

/// T35-R9 and T35-E5: a scan that prints no line for `no_line` before its final message is killed and fails as
/// `Unknown` with sentence 9, well inside the scan's own limit. The shape of `movie-direct-scan-hang`.
#[test]
fn a_silent_scan_is_killed_after_the_stall_limit() {
    let scratch = Scratch::new("scan-silent");
    let mut env = Env::new();
    env.limits.no_line = Duration::from_millis(300);
    env.limits.scan = Duration::from_secs(10);
    env.watchdog();
    let program = stand_in(&scratch,
        r#"{"responses":[{"args_contain":["info","disc:0"],"stdout":"scan.txt","hang_after_line":0}]}"#,
        &[("scan.txt", format!("{VERSION}{ADDED_0}").as_bytes())]);
    let out = scratch.0.join("job/scan.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let outcome = env.run(|ctx| scan(ctx, &program, &flags(&scratch), Source::Disc(0), &out)).unwrap();
    assert_eq!(scan_failure(&outcome), (UNKNOWN, SCAN_SILENT.to_string()));
    assert_eq!(SCAN_SILENT, "the scan printed no line for stall_timeout_s and was killed");
}

/// T35-R9 and T35-E8: a drive listing without a limit of its own that prints no line for `no_line` before its final
/// message is killed as `NoLine`. The shape of `movie-direct-listing-hang`.
#[test]
fn a_silent_job_listing_is_killed_after_the_stall_limit() {
    let scratch = Scratch::new("drive-list-silent");
    let mut env = Env::new();
    env.limits.no_line = Duration::from_millis(300);
    env.watchdog();
    let program = stand_in(&scratch,
        r#"{"responses":[{"args_contain":["info","disc:9999"],"stdout":"drive-list.txt","hang_after_line":1}]}"#,
        &[("drive-list.txt", DRIVES.as_bytes())]);
    let out = scratch.0.join("job/drive-list.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let listing = env.run(|ctx| list_drives(ctx, &program, false, "tok0", &out, None)).unwrap();
    assert_eq!(listing.kill, Kill::NoLine);
    assert!(listing.run.timed_out);
    assert!(!listing.run.cancelled);
    assert_eq!(
        LISTING_SILENT,
        "makemkvcon printed no line of the drive listing for stall_timeout_s and was killed"
    );
}

/// Review focus 2 and T35-R6: a cancel raised while the share is asked waits for its answer and then wins, so the rip
/// ends as cancelled and the drive is not marked.
#[test]
fn a_cancel_during_the_share_check_ends_the_rip_as_cancelled() {
    let scratch = Scratch::new("rip-stall-cancel");
    let mut env = Env::new();
    env.limits.stall = Duration::from_millis(100);
    let marks = Marks::default();
    let cancel = env.cancel.clone();
    let staging = move || {
        cancel.cancel();
        std::thread::sleep(Duration::from_millis(300));
        HEALTHY
    };
    let (ran, _, _) = rip_watched(&scratch, &env, STALLED_RIP, &stalled_text(), &staging, &marks);
    assert_eq!(rip_failure(&ran.outcome), (UNKNOWN, CANCELLED.to_string()));
    assert!(ran.run.cancelled);
    assert!(marks.taken().is_empty(), "{:?}", marks.taken());
}

/// A1: a share that hung and came back while it was asked lets MakeMKV move again. The answer is "not healthy", but
/// a moved `PRGV` arrived during the check, so the run is not killed and saves its title. The first check waits until
/// the moved line has come and then says the share does not answer; later checks find it healthy.
#[test]
fn a_share_check_that_fails_after_progress_moved_meanwhile_does_not_end_the_rip() {
    let scratch = Scratch::new("rip-stall-moved-during-check");
    let mut env = Env::new();
    env.limits.stall = Duration::from_millis(100);
    env.watchdog();
    // The first lines and a `PRGV`, 300 ms, a moved `PRGV`, 500 ms, then the success summary.
    let scenario = r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt",
        "pauses":[{"after_line":4,"ms":300},{"after_line":5,"ms":500}],
        "creates":[{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"placeholder.mkv"}]}]}"#;
    let text = format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}{MOVED}{SAVED}");
    let asked = AtomicUsize::new(0);
    let progress = &env.progress;
    let staging = || {
        if asked.fetch_add(1, Ordering::SeqCst) > 0 {
            return HEALTHY;
        }
        // The moved `PRGV` reads as 1.0. The wait is bounded, so a run that never moves fails instead of hanging.
        let deadline = Instant::now() + Duration::from_secs(20);
        while !progress.lock().unwrap().contains(&1.0) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        lost()
    };
    let marks = Marks::default();
    let (ran, dir, _) = rip_watched(&scratch, &env, scenario, &text, &staging, &marks);
    assert_eq!(ran.outcome, RipOutcome::Ripped { file: dir.join("title_t00.mkv") });
    assert!(!ran.run.timed_out);
    assert!(asked.load(Ordering::SeqCst) >= 1);
}

// ---- The whole-disc copy, and a scan and a rip from a copy (phase 3 PR 6: T36-R6, T36-R17) ----

/// The copy's lines, made up in the shape the trial saw (F1): the start of the copy, then its final messages.
const BACKING_UP: &str = concat!(
    "MSG:5072,0,1,\"Backing up disc into folder synthetic\",\"Backing up disc into folder %1\",",
    "\"synthetic\"\n"
);
const COPY_DONE: &str = "MSG:5070,128,0,\"Backup done\",\"Backup done\"\n";
const COPY_HASH: &str =
    "MSG:5079,128,0,\"Backup done, synthetic hash failures\",\"Backup done, synthetic hash failures\"\n";
const COPY_FAILED: &str = "MSG:5069,0,0,\"Synthetic backup failure\",\"Synthetic backup failure\"\n";
const COPY_DONE_AFTER: &str = "MSG:5081,0,0,\"Backup done.\",\"Backup done.\"\n";

/// A copy of drive 0 that prints `copy.txt` and exits with `exit_code`.
fn copy_scenario(exit_code: i32) -> String {
    format!(r#"{{"responses":[{{"args_contain":["backup","disc:0"],"stdout":"copy.txt","exit_code":{exit_code}}}]}}"#)
}

/// Runs one copy of drive 0 under `scenario`, with `copy.txt` holding `stdout`; `staging` answers the watch's share
/// check and `marks` keeps what it marked. Returns the run, the copy folder and the recorded `backup.txt`.
fn copy_watched(
    scratch: &Scratch,
    env: &Env,
    scenario: &str,
    stdout: &str,
    staging: &(dyn Fn() -> StagingHealth + Sync),
    marks: &Marks,
) -> (CopyRun, PathBuf, PathBuf) {
    let program = stand_in(scratch, scenario, &[("copy.txt", stdout.as_bytes())]);
    let dir = scratch.0.join("staging/j-1/backup");
    let out = scratch.0.join("job/backup.txt");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let struggling = |struggle: Struggle| marks.0.lock().unwrap().push(struggle);
    let watch = RipWatch { staging, struggling: &struggling };
    let ran = env.run(|ctx| copy(ctx, &program, &flags(scratch), 0, &dir, &out, &watch)).unwrap();
    (ran, dir, out)
}

fn copy_failure(outcome: &CopyOutcome) -> (Failure, String) {
    match outcome {
        CopyOutcome::Failed { failure, message } => (*failure, message.clone()),
        other => panic!("expected Failed, got {other:?}"),
    }
}

/// T36-R6 and F1: a copy that prints `MSG:5070`, then `MSG:5081`, and exits with 0 is copied, without hash errors.
#[test]
fn a_copy_that_ends_with_5070_is_copied() {
    let scratch = Scratch::new("copy-5070");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{MOVED}{COPY_DONE}{COPY_DONE_AFTER}");
    let (ran, _, out) = copy_watched(&scratch, &env, &copy_scenario(0), &text, &|| HEALTHY, &Marks::default());
    assert_eq!(ran.outcome, CopyOutcome::Copied { hash_errors: false });
    assert!(ran.summary.copy_complete());
    assert_eq!(ran.run.exit_code, Some(0));
    assert!(!ran.run.timed_out);
    assert_eq!(fs::read(&out).unwrap(), text.as_bytes());
    assert_eq!(*env.progress.lock().unwrap(), vec![0.5, 1.0]);
}

/// T36-R6: `MSG:5079` is a copy that is done, with hash failures.
#[test]
fn a_copy_that_ends_with_5079_is_copied_with_hash_errors() {
    let scratch = Scratch::new("copy-5079");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{COPY_HASH}");
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(0), &text, &|| HEALTHY, &Marks::default());
    assert_eq!(ran.outcome, CopyOutcome::Copied { hash_errors: true });
}

/// T36-R6 and sentence 2: `MSG:5069` fails the copy with its text, as `MediaReadError` when the copy read a read
/// error, whatever else it printed.
#[test]
fn a_copy_that_ends_with_5069_after_read_errors_is_a_read_error() {
    let scratch = Scratch::new("copy-5069-read");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{READ_ERROR}{COPY_FAILED}");
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(1), &text, &|| HEALTHY, &Marks::default());
    assert_eq!(
        copy_failure(&ran.outcome),
        (MEDIA_READ_ERROR, "the copy failed (MSG:5069): Synthetic backup failure".to_string())
    );
    assert_eq!(ran.run.exit_code, Some(1));
}

/// Sentence 2: a `MSG:5069` without a read error is `Unknown`, even after a `MSG:5070`.
#[test]
fn a_copy_that_ends_with_5069_without_read_errors_is_unknown() {
    let scratch = Scratch::new("copy-5069");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{COPY_DONE}{COPY_FAILED}");
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(0), &text, &|| HEALTHY, &Marks::default());
    let message = "the copy failed (MSG:5069): Synthetic backup failure".to_string();
    assert_eq!(copy_failure(&ran.outcome), (UNKNOWN, message));
    assert!(!ran.summary.copy_complete());
}

/// Sentence 1: a copy that exits with no final message fails, naming its exit code.
#[test]
fn a_copy_that_exits_with_no_final_message_fails_with_its_exit_code() {
    let scratch = Scratch::new("copy-no-final");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}");
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(3), &text, &|| HEALTHY, &Marks::default());
    assert_eq!(copy_failure(&ran.outcome), (UNKNOWN, "the copy ended without MSG:5070 (exit code 3)".to_string()));
}

/// T36-E24 and spec 10.2: a copy that ends by itself with `MSG:5069` is classed with the staging share asked first,
/// as a rip is. A share that does not answer is `Output` with `ShareUnreachable`, even after a read error, and the
/// message says so (OR-5).
#[test]
fn a_copy_that_ends_with_5069_on_a_lost_share_waits_for_the_share() {
    let scratch = Scratch::new("copy-5069-lost");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{READ_ERROR}{COPY_FAILED}");
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(1), &text, &lost, &Marks::default());
    let failure = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
    let message = "the copy failed (MSG:5069): Synthetic backup failure; S does not answer (gone)".to_string();
    assert_eq!(copy_failure(&ran.outcome), (failure, message));
}

/// T36-E24: a copy with no final message is classed by the staging share too, and a share that is full is
/// `Output` with `OutOfSpace`.
#[test]
fn a_copy_with_no_final_message_on_a_full_share_waits_for_space() {
    let scratch = Scratch::new("copy-no-final-full");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}");
    let full = || StagingHealth { unanswered: None, out_of_space: true };
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(3), &text, &full, &Marks::default());
    let failure = Failure { class: FailureClass::Output, output: Some(OutputCause::OutOfSpace) };
    let message = "the copy ended without MSG:5070 (exit code 3)".to_string();
    assert_eq!(copy_failure(&ran.outcome), (failure, message));
}

/// T36-E24: a copy that printed a write error (`MSG:2019`) and then `MSG:5069` is `Output` with `WriteError` on a
/// healthy share, ahead of its read error.
#[test]
fn a_copy_that_ends_with_5069_after_a_write_error_is_a_write_error() {
    let scratch = Scratch::new("copy-5069-write");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{READ_ERROR}{WRITE_ERROR}{COPY_FAILED}");
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(1), &text, &|| HEALTHY, &Marks::default());
    let failure = Failure { class: FailureClass::Output, output: Some(OutputCause::WriteError) };
    let message = "the copy failed (MSG:5069): Synthetic backup failure".to_string();
    assert_eq!(copy_failure(&ran.outcome), (failure, message));
}

/// T36-E24: a copy with no final message after a write error is a write error as well.
#[test]
fn a_copy_with_no_final_message_after_a_write_error_is_a_write_error() {
    let scratch = Scratch::new("copy-no-final-write");
    let env = Env::new();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{WRITE_ERROR}");
    let (ran, _, _) = copy_watched(&scratch, &env, &copy_scenario(3), &text, &|| HEALTHY, &Marks::default());
    let failure = Failure { class: FailureClass::Output, output: Some(OutputCause::WriteError) };
    let message = "the copy ended without MSG:5070 (exit code 3)".to_string();
    assert_eq!(copy_failure(&ran.outcome), (failure, message));
}

/// T36-E24: a copy that printed `MSG:5070` and then did not exit is a finished copy, as `copy_is_complete` reads
/// the same output. It is killed at the exit wait and is `Copied`.
#[test]
fn a_copy_that_hangs_after_its_done_line_is_copied() {
    let scratch = Scratch::new("copy-hang-done");
    let mut env = Env::new();
    env.limits.exit_wait = Duration::from_millis(300);
    env.limits.stall = Duration::from_secs(10);
    env.watchdog();
    let scenario = r#"{"responses":[{"args_contain":["backup","disc:0"],"stdout":"copy.txt","hang_after_line":5}]}"#;
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{COPY_DONE}{COPY_DONE_AFTER}");
    let (ran, _, _) = copy_watched(&scratch, &env, scenario, &text, &|| HEALTHY, &Marks::default());
    assert_eq!(ran.outcome, CopyOutcome::Copied { hash_errors: false });
    assert!(ran.summary.copy_complete());
    assert_ne!(ran.run.exit_code, Some(0), "the stand-in was killed");
    assert!(ran.run.timed_out);
    assert!(!ran.run.cancelled);
}

/// Spec 10.4 and T35-R7: a copy that prints no line for `exit_wait` before its final message is killed as a rip is,
/// and a healthy share classes it as `MediaReadError`.
#[test]
fn a_silent_copy_is_killed_and_fails_as_a_read_error() {
    let scratch = Scratch::new("copy-silent");
    let mut env = Env::new();
    env.limits.exit_wait = Duration::from_millis(300);
    env.limits.stall = Duration::from_secs(10);
    env.watchdog();
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{COPY_DONE}");
    let (ran, _, _) = copy_watched(&scratch, &env, SILENT_COPY, &text, &|| HEALTHY, &Marks::default());
    assert_eq!(copy_failure(&ran.outcome), (MEDIA_READ_ERROR, RIP_SILENT.to_string()));
    assert_ne!(ran.run.exit_code, Some(0), "the stand-in was killed");
    assert!(ran.run.timed_out);
    assert!(!ran.run.cancelled);
}

/// PU5-R13: the limit holds for a copy as for a rip.
#[test]
fn a_copy_that_only_prints_read_errors_is_ended_after_the_limit() {
    let scratch = Scratch::new("copy-read-errors-limit");
    let mut env = Env::new();
    env.limits.read_errors = Duration::from_secs(1);
    env.watchdog();
    let scenario = slow_scenario("backup", "copy.txt", 3, 100, 0);
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{}{COPY_DONE}", READ_ERROR.repeat(100));
    let (ran, _, _) = copy_watched(&scratch, &env, &scenario, &text, &|| HEALTHY, &Marks::default());
    assert_eq!(copy_failure(&ran.outcome), (MEDIA_READ_ERROR, READ_ERRORS_PAST_LIMIT.to_string()));
    assert!(ran.run.timed_out);
    assert_ne!(ran.run.exit_code, Some(0), "the stand-in was killed");
}

/// Spec 10.4, T35-R6 and sentence 3: a copy without progress is ended when the staging share stops answering, and
/// fails as `Output` with `ShareUnreachable`. The share answers the first check, which marks the drive.
#[test]
fn a_copy_ends_when_staging_stops_answering() {
    let scratch = Scratch::new("copy-share-lost");
    let mut env = Env::new();
    env.limits.stall = Duration::from_millis(100);
    env.watchdog();
    let scenario = r#"{"responses":[{"args_contain":["backup","disc:0"],"stdout":"copy.txt",
        "pauses":[{"after_line":3,"ms":500},{"after_line":4,"ms":500}]}]}"#;
    let text = format!("{VERSION}{BACKING_UP}{PROGRESS}{PROGRESS}{PROGRESS}{MOVED}{COPY_DONE}");
    let marks = Marks::default();
    let asked = AtomicUsize::new(0);
    let staging = || if asked.fetch_add(1, Ordering::SeqCst) == 0 { HEALTHY } else { lost() };
    let (ran, _, _) = copy_watched(&scratch, &env, scenario, &text, &staging, &marks);
    assert_eq!(
        copy_failure(&ran.outcome),
        (
            Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) },
            COPY_SHARE_LOST.to_string()
        )
    );
    assert_eq!(
        COPY_SHARE_LOST,
        "makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the copy was ended"
    );
    assert_eq!(marks.taken(), vec![Struggle::NoProgress]);
    assert_ne!(ran.run.exit_code, Some(0), "the stand-in was killed");
}

/// The copy folder as the stand-in's needle: `file:<folder>`, escaped for JSON.
fn file_needle(copy: &std::path::Path) -> String {
    let needle = format!("file:{}", copy.display());
    format!("\"{}\"", needle.replace('\\', "\\\\"))
}

/// T36-R17 and F3: `scan` with `Source::Copy` passes `file:<folder>` and reads the copy's scan as a disc's: one that
/// ends with `MSG:5011` and `TCOUNT` is done, and one that ends without them fails with the scan's own sentence.
#[test]
fn a_copy_is_scanned_through_file() {
    let scratch = Scratch::new("copy-scan");
    let env = Env::new();
    let copy = scratch.0.join("staging/j-1/backup");
    fs::create_dir_all(&copy).unwrap();
    let scenario = format!(
        r#"{{"responses":[{{"args_contain":["info",{}],"stdout":"scan.txt","exit_code":3}}]}}"#,
        file_needle(&copy)
    );
    let text = format!("{VERSION}{ADDED_0}{TITLE}{COMPLETE}");
    let program = stand_in(&scratch, &scenario, &[("scan.txt", text.as_bytes())]);
    let out = scratch.0.join("job/copy-scan.txt");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let outcome = env.run(|ctx| scan(ctx, &program, &flags(&scratch), Source::Copy(&copy), &out)).unwrap();
    match outcome {
        ScanOutcome::Done { text: read, summary } => {
            assert_eq!(read, text);
            assert!(summary.scan_complete);
        }
        other => panic!("expected Done, got {other:?}"),
    }
    scratch.write("tools/scan.txt", format!("{VERSION}{ADDED_0}{PROGRESS}"));
    let outcome = env.run(|ctx| scan(ctx, &program, &flags(&scratch), Source::Copy(&copy), &out)).unwrap();
    assert_eq!(
        scan_failure(&outcome),
        (UNKNOWN, "the scan ended without MSG:5011 and a TCOUNT line (exit code 3)".to_string())
    );
}

/// T36-R17 and F4: `rip` with `Source::Copy` passes `mkv file:<folder> <index> <dir>`, reads the run as a rip, and
/// gives `Ripped`.
#[test]
fn a_title_is_extracted_through_file() {
    let scratch = Scratch::new("copy-extract");
    let env = Env::new();
    let copy = scratch.0.join("staging/j-1/backup");
    fs::create_dir_all(&copy).unwrap();
    let scenario = format!(
        r#"{{"responses":[{{"args_contain":[{},"t00-00800"],"stdout":"rip.txt",
            "creates":[{{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"placeholder.mkv"}}]}}]}}"#,
        file_needle(&copy)
    );
    let text = format!("{VERSION}{ADDED_0}{SAVING}{PROGRESS}{SAVED}");
    let program = stand_in(&scratch, &scenario, &[("rip.txt", text.as_bytes()), ("placeholder.mkv", b"placeholder")]);
    let dir = scratch.0.join("staging/j-1/extract/t00-00800");
    let out = scratch.0.join("job/t00-00800/extract.txt");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let source = TitleSource::File { name: "00800.mpls".to_string() };
    let watch = RipWatch { staging: &|| HEALTHY, struggling: &|_| {} };
    let ran = env
        .run(|ctx| rip(ctx, &program, &flags(&scratch), Source::Copy(&copy), 0, source, &dir, &out, &watch))
        .unwrap();
    assert_eq!(ran.outcome, RipOutcome::Ripped { file: dir.join("title_t00.mkv") });
    assert_eq!(ran.summary.index_guard, Some(true));
    assert_eq!(fs::read(&out).unwrap(), text.as_bytes());
}
