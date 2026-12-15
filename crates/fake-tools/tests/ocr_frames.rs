//! The worker's frame form's caller `tools::read_frames` against the stand-in (agent mode, MB-8). The stand-in is
//! copied as `lazymkv-ocr`, and its scenario writes a canned file to the path after `--out`. The lines are made-up
//! role words, never recognised text.

use lazymkv_core::ipc::OutputStream;
use lazymkv_core::menu::settle::GuardLines;
use lazymkv_core::settings::Settings;
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_platform::fakes::FakeHost;
use lazymkv_platform::StdProcessGuard;
use lazymkv_tools::ocr::{FramesEnd, WorkerEnd};
use lazymkv_tools::{read_frames, CancelToken, Limits, ToolCtx};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const NOW: u64 = 1_790_000_000;
const WRITES_CANNED: &str = r#"{"responses":[{"args_contain":["frame"],"creates":[{"arg_after":"--out","copy_from":"canned.txt"}]}]}"#;

/// The stand-in copied as `lazymkv-ocr`, answering from `lazymkv-ocr.json` beside it.
fn stand_in(dir: &Scratch, scenario: &str) -> PathBuf {
    let tool = dir.0.join(format!("lazymkv-ocr{}", std::env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &tool).unwrap();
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
    read_frames(&ctx, program, frames, work, cap).unwrap()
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
