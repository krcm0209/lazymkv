//! The worker's frame form's caller `tools::read_frames` against the stand-in (agent mode, MB-8). The stand-in is
//! copied as `lazymkv-ocr`, and its scenario writes a canned file to the path after `--out`. The lines are made-up
//! role words, never recognised text.

mod common;

use lazymkv_core::ipc::OutputStream;
use lazymkv_core::menu::settle::GuardLines;
use lazymkv_core::settings::Settings;
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_platform::fakes::FakeHost;
use lazymkv_platform::StdProcessGuard;
use lazymkv_tools::menu_agent::guard::{read_guard, read_guard_with, GuardEnd};
use lazymkv_tools::menu_build::Frame;
use lazymkv_tools::ocr::{FramesEnd, WorkerEnd};
use lazymkv_tools::{read_frames, CancelToken, Limits, ToolCtx};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const NOW: u64 = 1_790_000_000;
const WRITES_CANNED: &str = r#"{"responses":[{"args_contain":["frame"],"creates":[{"arg_after":"--out","copy_from":"canned.txt"}]}]}"#;

/// The stand-in copied as `lazymkv-ocr`, answering from `lazymkv-ocr.json` beside it.
fn stand_in(dir: &Scratch, scenario: &str) -> PathBuf {
    let tool = dir.0.join(format!("lazymkv-ocr{}", std::env::consts::EXE_SUFFIX));
    common::copy_settled(env!("CARGO_BIN_EXE_fake-tool"), &tool);
    dir.write("lazymkv-ocr.json", scenario);
    tool
}

/// An empty folder for the call and `count` frame paths (the files need not exist: the stand-in reads none).
fn call(dir: &Scratch, count: usize) -> (PathBuf, Vec<PathBuf>) {
    let work = dir.0.join("frames-work");
    fs::create_dir_all(&work).unwrap();
    (work, (0..count).map(|i| dir.0.join(format!("f{i}.png"))).collect())
}

fn read(program: &Path, frames: &[PathBuf], work: &Path, cap: Duration) -> FramesEnd {
    read_result(program, frames, work, cap).unwrap()
}

fn read_result(program: &Path, frames: &[PathBuf], work: &Path, cap: Duration) -> io::Result<FramesEnd> {
    let host = FakeHost::new("2026-12-15", NOW);
    let limits = Limits::from_settings(&Settings::default());
    let ctx = ToolCtx {
        guard: &StdProcessGuard,
        host: &host,
        limits: &limits,
        cancel: CancelToken::default(),
        on_output: &|_: OutputStream, _: &str| {},
        on_progress: &|_: f64| {},
    };
    read_frames(&ctx, program, frames, work, cap)
}

#[test]
fn read_frames_gives_the_lines_of_each_frame_in_order() {
    let dir = Scratch::new("frames-read");
    let tool = stand_in(&dir, WRITES_CANNED);
    dir.write(
        "canned.txt",
        "{\"file\":\"x\",\"luma\":[\"Commentary\"],\"inverted\":[]}\n{\"file\":\"y\",\"error\":\"not a png\"}\n",
    );
    let (work, frames) = call(&dir, 2);
    let end = read(&tool, &frames, &work, Duration::from_secs(60));
    assert_eq!(
        end,
        FramesEnd::Read(vec![Some(GuardLines { luma: vec!["Commentary".into()], inverted: Some(vec![]) }), None])
    );
    assert_eq!(fs::read_to_string(work.join("frames.txt")).unwrap().lines().count(), 2);
}

#[test]
fn an_output_of_another_length_is_bad_output() {
    let dir = Scratch::new("frames-length");
    let tool = stand_in(&dir, WRITES_CANNED);
    dir.write("canned.txt", "{\"file\":\"x\",\"luma\":[],\"inverted\":[]}\n");
    let (work, frames) = call(&dir, 2);
    assert_eq!(read(&tool, &frames, &work, Duration::from_secs(60)), FramesEnd::BadOutput);
}

#[test]
fn a_worker_that_refuses_is_failed_with_its_end() {
    let dir = Scratch::new("frames-refused");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["frame"],"stderr":"err.txt","exit_code":3}]}"#);
    dir.write("err.txt", "the list cannot be read\n");
    let (work, frames) = call(&dir, 1);
    match read(&tool, &frames, &work, Duration::from_secs(60)) {
        FramesEnd::Failed(WorkerEnd::Refused(line)) => assert_eq!(line, "the list cannot be read"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_worker_that_hangs_is_failed_as_timed_out() {
    let dir = Scratch::new("frames-hang");
    let tool = stand_in(&dir, r#"{"responses":[{"args_contain":["frame"],"hang_after_line":0}]}"#);
    let (work, frames) = call(&dir, 1);
    assert_eq!(read(&tool, &frames, &work, Duration::from_secs(1)), FramesEnd::Failed(WorkerEnd::TimedOut));
}

#[test]
fn no_frame_starts_no_worker() {
    let dir = Scratch::new("frames-none");
    let missing = dir.0.join("no-such-program");
    let work = dir.0.join("frames-work");
    fs::create_dir_all(&work).unwrap();
    assert_eq!(read(&missing, &[], &work, Duration::from_secs(1)), FramesEnd::Read(vec![]));
    assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
}

#[test]
fn a_frame_path_with_a_space_and_a_non_ascii_letter_is_one_list_line() {
    let dir = Scratch::new("frames-spelled");
    let tool = stand_in(&dir, WRITES_CANNED);
    dir.write("canned.txt", "{\"file\":\"x\",\"luma\":[],\"inverted\":[]}\n");
    let (work, _) = call(&dir, 0);
    let frame = dir.0.join("a made-up fr\u{e9}me.png");
    let end = read(&tool, std::slice::from_ref(&frame), &work, Duration::from_secs(60));
    assert_eq!(end, FramesEnd::Read(vec![Some(GuardLines { luma: vec![], inverted: Some(vec![]) })]));
    let list = fs::read_to_string(work.join("frames.txt")).unwrap();
    assert_eq!(list, format!("{}\n", frame.to_str().unwrap()));
}

#[test]
fn an_existing_list_is_refused_and_left_alone() {
    let dir = Scratch::new("frames-list-exists");
    let (work, frames) = call(&dir, 1);
    fs::write(work.join("frames.txt"), "kept\n").unwrap();
    let error = read_result(&dir.0.join("no-such-program"), &frames, &work, Duration::from_secs(1)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(work.join("frames.txt")).unwrap(), "kept\n");
}

#[cfg(unix)]
#[test]
fn a_frame_path_or_a_folder_that_is_not_plain_text_is_refused_before_anything_is_made() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let dir = Scratch::new("frames-not-text");
    let tool = stand_in(&dir, WRITES_CANNED);
    let (work, mut frames) = call(&dir, 1);
    let mut odd = dir.0.clone().into_os_string();
    odd.push(OsStr::from_bytes(b"/f\xff.png"));
    frames.push(PathBuf::from(odd));
    let error = read_result(&tool, &frames, &work, Duration::from_secs(60)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(fs::read_dir(&work).unwrap().count(), 0, "nothing was made");
    let mut odd_work = dir.0.clone().into_os_string();
    odd_work.push(OsStr::from_bytes(b"/w\xff"));
    let error = read_result(&tool, &frames[..1], Path::new(&odd_work), Duration::from_secs(60)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

// The guard's frames, `menu_agent::guard`, over the same stand-in.

fn ctx_run<T>(body: impl FnOnce(&ToolCtx) -> T) -> T {
    ctx_run_with(CancelToken::default(), body)
}

fn ctx_run_with<T>(cancel: CancelToken, body: impl FnOnce(&ToolCtx) -> T) -> T {
    let host = FakeHost::new("2026-12-15", NOW);
    let limits = Limits::from_settings(&Settings::default());
    let ctx = ToolCtx {
        guard: &StdProcessGuard,
        host: &host,
        limits: &limits,
        cancel,
        on_output: &|_: OutputStream, _: &str| {},
        on_progress: &|_: f64| {},
    };
    body(&ctx)
}

fn guard_frames(dir: &Scratch, ids: &[&str]) -> Vec<Frame> {
    ids.iter().map(|id| Frame { id: id.to_string(), png: dir.0.join(format!("{id}.png")) }).collect()
}

fn guard(program: &Path, frames: &[Frame], dir: &Path, cap: Option<Duration>) -> io::Result<GuardEnd> {
    ctx_run(|ctx| match cap {
        Some(cap) => read_guard_with(ctx, program, frames, dir, cap),
        None => read_guard(ctx, program, frames, dir),
    })
}

#[test]
fn the_guards_lines_are_keyed_by_id_and_an_unread_frame_has_no_entry() {
    let dir = Scratch::new("guard-keyed");
    let tool = stand_in(&dir, WRITES_CANNED);
    dir.write(
        "canned.txt",
        "{\"file\":\"x\",\"luma\":[\"Commentary\"],\"inverted\":[]}\n{\"file\":\"y\",\"error\":\"not a png\"}\n{\"file\":\"z\",\"luma\":[\"Audio description\"],\"inverted\":[\"Bonus\"]}\n",
    );
    let frames = guard_frames(&dir, &["c003", "c001", "c002"]);
    let work = dir.0.join("guard");
    match guard(&tool, &frames, &work, None).unwrap() {
        GuardEnd::Lines(lines) => {
            assert_eq!(lines.keys().map(String::as_str).collect::<Vec<_>>(), ["c002", "c003"]);
            assert_eq!(lines["c003"].luma, vec!["Commentary".to_string()]);
            assert_eq!(lines["c003"].inverted, Some(vec![]));
            assert_eq!(lines["c002"].luma, vec!["Audio description".to_string()]);
            assert_eq!(lines["c002"].inverted, Some(vec!["Bonus".to_string()]));
        }
        other => panic!("{other:?}"),
    }
    assert!(work.join("frames.txt").is_file() && work.join("lines.jsonl").is_file());
}

#[test]
fn a_missing_worker_fails_only_when_a_frame_needs_reading() {
    let dir = Scratch::new("guard-missing");
    let missing = dir.0.join("no-such-program");
    let none = dir.0.join("none");
    assert!(matches!(guard(&missing, &[], &none, None).unwrap(), GuardEnd::Lines(lines) if lines.is_empty()));
    assert!(!none.exists());
    let frames = guard_frames(&dir, &["c001"]);
    assert!(guard(&missing, &frames, &dir.0.join("one"), None).is_err());
}

#[test]
fn a_worker_that_hangs_or_writes_another_length_is_text_recognition_failed() {
    let dir = Scratch::new("guard-failed");
    let frames = guard_frames(&dir, &["c001", "c002"]);
    let hang = stand_in(&dir, r#"{"responses":[{"args_contain":["frame"],"hang_after_line":0}]}"#);
    let end = guard(&hang, &frames, &dir.0.join("hang"), Some(Duration::from_secs(1))).unwrap();
    assert!(matches!(end, GuardEnd::Failed("text recognition failed")), "{end:?}");

    let short = stand_in(&dir, WRITES_CANNED);
    dir.write("canned.txt", "{\"file\":\"x\",\"luma\":[],\"inverted\":[]}\n");
    let end = guard(&short, &frames, &dir.0.join("short"), None).unwrap();
    assert!(matches!(end, GuardEnd::Failed("text recognition failed")), "{end:?}");
}

#[test]
fn an_existing_guard_folder_is_refused_and_left_alone() {
    let dir = Scratch::new("guard-exists");
    let work = dir.0.join("guard");
    fs::create_dir(&work).unwrap();
    let frames = guard_frames(&dir, &["c001"]);
    assert!(guard(&dir.0.join("no-such-program"), &frames, &work, None).is_err());
    assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
}

#[test]
fn a_cancelled_guard_is_cancelled() {
    let dir = Scratch::new("guard-cancelled");
    let hang = stand_in(&dir, r#"{"responses":[{"args_contain":["frame"],"hang_after_line":0}]}"#);
    let frames = guard_frames(&dir, &["c001"]);
    let cancel = CancelToken::default();
    cancel.cancel();
    let started = std::time::Instant::now();
    let end = ctx_run_with(cancel, |ctx| read_guard(ctx, &hang, &frames, &dir.0.join("guard"))).unwrap();
    assert!(matches!(end, GuardEnd::Failed("cancelled")), "{end:?}");
    assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
}
