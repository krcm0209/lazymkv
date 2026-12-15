//! The guard's frames (agent mode step 5, Task 7): the label frames of the guard stage read by lazymkv's own text
//! recognition worker, through the frame form with its memory limit. What the worker recognised is returned in
//! `GuardEnd::Lines` and nowhere else: nothing of it is printed, and an error text holds none of it.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use lazymkv_core::menu::settle::GuardLines;

use crate::menu_build::Frame;
use crate::ocr::{FramesEnd, WorkerEnd};
use crate::record::ToolCtx;
use crate::worker_limit::read_frames;

/// The most seconds the worker may take over all the guard's frames: 600 (SA-13).
pub const GUARD_SECONDS: u64 = 600;

/// How the guard's reading ended. Def: SA-13.
#[derive(Debug)]
pub enum GuardEnd {
    /// The lines of each frame the worker read, by id; a frame it could not read has no entry.
    Lines(BTreeMap<String, GuardLines>),
    /// The reading failed: `text recognition failed`, or `cancelled` when the job was cancelled.
    Failed(&'static str),
}

/// Makes `dir` new and reads the frames there with the worker, for at most `GUARD_SECONDS`. A frame the worker could
/// not read gets no entry. No frame gives `Lines` empty, starts nothing and makes nothing. An existing `dir` is an
/// error and is left alone. `Failed` is `text recognition failed` for a worker that did not read the list (a cancel
/// excepted) and for an output that cannot be read, and `cancelled` for a cancel. The worker's list and output stay
/// in `dir`. Err when `dir` cannot be made, the list cannot be written or the worker cannot start (SA-13).
pub fn read_guard(ctx: &ToolCtx, worker: &Path, frames: &[Frame], dir: &Path) -> io::Result<GuardEnd> {
    read_guard_with(ctx, worker, frames, dir, Duration::from_secs(GUARD_SECONDS))
}

/// `read_guard` with the worker's time cap given, so that a test of a worker that hangs need not wait ten minutes.
#[doc(hidden)]
pub fn read_guard_with(ctx: &ToolCtx, worker: &Path, frames: &[Frame], dir: &Path, cap: Duration) -> io::Result<GuardEnd> {
    if frames.is_empty() {
        return Ok(GuardEnd::Lines(BTreeMap::new()));
    }
    fs::create_dir(dir)?;
    let paths: Vec<PathBuf> = frames.iter().map(|frame| frame.png.clone()).collect();
    Ok(match read_frames(ctx, worker, &paths, dir, cap)? {
        FramesEnd::Read(read) => GuardEnd::Lines(
            frames.iter().zip(read).filter_map(|(frame, lines)| Some((frame.id.clone(), lines?))).collect(),
        ),
        FramesEnd::Failed(WorkerEnd::Cancelled) => GuardEnd::Failed("cancelled"),
        FramesEnd::Failed(_) | FramesEnd::BadOutput => GuardEnd::Failed("text recognition failed"),
    })
}
