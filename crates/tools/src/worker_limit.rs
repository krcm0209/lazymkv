//! The optical character recognition (OCR) worker's memory limit (design part 5.3; notes A1, A2 and call 10; T6-R2):
//! the frozen `ocr::run_worker` over a `ToolCtx` whose runner is the caller's wrapped in `MemoryLimited`, so on Windows
//! the worker's Job Object holds its whole tree to `WORKER_MEMORY_LIMIT`. No other tool gets a limit.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use lazymkv_platform::{read_plain, MemoryLimited};

use crate::ocr::{frame_args, parse_frames, run_worker, FramesEnd, WorkerEnd};
use crate::record::ToolCtx;

/// The most memory the OCR worker and what it starts may commit together, in bytes: 2 gibibytes (GiB), a fixed value
/// and not a setting (design part 5.3; notes A2; T6-R2). Def: T6-1. Use: T6-1.
pub const WORKER_MEMORY_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// `ocr::run_worker` under `WORKER_MEMORY_LIMIT` (design part 5.3; notes A1 and call 10; T6-R2): `ctx`'s runner
/// wrapped in `MemoryLimited`, `ctx`'s other five fields unchanged. Step 10 and `lazymkv-dev ocr-trial read` start the
/// worker through it, so a trial measures what ships. A stream whose worker meets the limit ends unread, as a
/// worker abort does (notes A1). In a desktop session the end of a worker that met its limit can come some tens of
/// seconds late, held by Windows Error Reporting (31 s to about 60 s measured), and the worker's time cap bounds the
/// wait. Def: T6-1. Use: T6-1.
pub fn run_worker_limited(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    capture: &Path,
    cap: Duration,
) -> io::Result<WorkerEnd> {
    let guard = MemoryLimited::new(ctx.guard, WORKER_MEMORY_LIMIT);
    let limited = ToolCtx {
        guard: &guard,
        host: ctx.host,
        limits: ctx.limits,
        cancel: ctx.cancel.clone(),
        on_output: ctx.on_output,
        on_progress: ctx.on_progress,
    };
    run_worker(&limited, program, args, capture, cap)
}

/// The most bytes of the frame form's output `read_frames` reads: 16 MiB (MB-8). Def: MB-8.
const FRAMES_OUT_MAX: u64 = 16 * 1024 * 1024;

/// Reads the text lines of whole menu frames through the worker's frame form, started with `run_worker_limited`
/// (MB-8). `dir` must exist and be empty: `read_frames` writes the new file `dir/frames.txt` (one path a line),
/// starts `program` with `frame_args(dir/frames.txt, dir/lines.jsonl)` and the capture `dir/worker.out`, and reads
/// `dir/lines.jsonl`. A worker that ends as anything but `WorkerEnd::Read` is `Failed(end)`; an output that does not
/// parse is `BadOutput`; no frame starts no worker. Err when a frame's path or `dir` is not plain text (InvalidInput,
/// before anything is made: no path is changed to fit, A2-1), when the list exists already or cannot be written, or
/// when the worker cannot start, as `run_worker`. Def: MB-8.
pub fn read_frames(ctx: &ToolCtx, program: &Path, frames: &[PathBuf], dir: &Path, cap: Duration) -> io::Result<FramesEnd> {
    if frames.is_empty() {
        return Ok(FramesEnd::Read(Vec::new()));
    }
    let not_text = || io::Error::new(io::ErrorKind::InvalidInput, "a path is not plain text");
    dir.to_str().ok_or_else(not_text)?;
    let named: Vec<&str> = frames.iter().map(|frame| frame.to_str().ok_or_else(not_text)).collect::<io::Result<_>>()?;
    let (list, out) = (dir.join("frames.txt"), dir.join("lines.jsonl"));
    let text: String = named.iter().map(|frame| format!("{frame}\n")).collect();
    OpenOptions::new().write(true).create_new(true).open(&list)?.write_all(text.as_bytes())?;
    match run_worker_limited(ctx, program, &frame_args(&list, &out), &dir.join("worker.out"), cap)? {
        WorkerEnd::Read => {}
        end => return Ok(FramesEnd::Failed(end)),
    }
    let parsed = read_plain(&out, FRAMES_OUT_MAX).ok().and_then(|bytes| parse_frames(&bytes, frames.len()));
    Ok(parsed.map_or(FramesEnd::BadOutput, FramesEnd::Read))
}
