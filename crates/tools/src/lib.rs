//! lazymkv-tools: the makemkvcon, mkvmerge, ffprobe and ffmpeg drivers, their capture-style recorded runs under ProcessGuard, the tool lookup of design part 3.6, and the disc snapshot's file I/O moved from capture (design part 4.1, R-B2).

/// The quick check of a finished file against its rip: the counts of the whole copy and three pieces compared packet by
/// packet (FM-R16 to FM-R20). Def: FM-5. Use: FM-6, FM-13.
pub mod copy_check;
/// The ffmpeg driver: step 10a's argument lists and its runner (design parts 5.3, 5.7 step 10a; R5-code-27). Def:
/// T5-13. Use: T5-17.
pub mod ffmpeg;
/// The ffprobe driver: the header read, the streams read of step 9, step 10's packet listing and step 10a's proxy
/// check (design parts 5.3, 5.7, 5.11; FM-R4). Def: T14, T5-13, FM-3. Use: T24, T5-14, T5-17, FM-11 to FM-13.
pub mod ffprobe;
mod lookup;
/// The makemkvcon drivers: the drive listing, the scan, the rip and the whole-disc copy (design parts 5.3, 5.4, 5.6;
/// spec 6.3). Def: T13, T36-5. Use: T23, T26.
pub mod makemkv;
/// Starting a user's own agent program for agent mode: its command line (agent mode step 5). Def: SA-2.
pub mod menu_agent;
/// Building a menu map from an agent's answers (agent mode step 4). Def: MB-4.
pub mod menu_build;
mod menu_files;
/// Finding the Java 8 that plays a disc's menu in agent mode, without starting anything (MR3-R7). Def: menu runtime
/// step 3, Task 7.
pub mod menu_java;
/// Sessions through a contained runtime and the disc tree they play (agent mode step 4, pull request 2).
pub mod menu_run;
/// The mkvmerge drivers: the identification, the remux and step 10's subtitle extraction (design parts 5.3, 5.7,
/// 5.11). Def: T14, T5-13. Use: T23, T24, T5-14.
pub mod mkvmerge;
/// The OCR worker's driver: its arguments, its one environment variable, its time cap and how its run ended (design
/// parts 5.3, 10.7, 10.8; K2). Def: T5-9. Use: T5-10, T5-15.
pub mod ocr;
mod record;
mod run;
mod snapshot;
/// FFmpeg's copy of a rip's tracks: the finished file and the subtitle file, their arguments and their runs (FM-R6 to
/// FM-R17). Def: FM-4. Use: FM-6, FM-12, FM-13.
pub mod track_copy;
/// The OCR worker's memory limit: `run_worker` through `lazymkv_platform::MemoryLimited` at a fixed 2 gibibytes
/// (GiB) (design part 5.3; notes A1, A2 and call 10; T6-R2). Def: T6-1. Use: T6-1.
pub mod worker_limit;

pub use copy_check::{
    copy_counts, count_differences, has_makemkv_numbers, makemkv_count, miscounted, picture_seconds, piece_args,
    piece_differences, pieces, read_piece, CopyCounts, MakeMkvCount, Piece, PieceListing, Side, TrackCount, TrackPair,
};
pub use ffmpeg::{ceiling_passed, layouts_args, pass_ceiling, run_ffmpeg, streamhash_args, track_hash_args};
pub use ffprobe::{header, header_args, packets, packets_args, probe, probe_args, proxy_check_args, HeaderError};
pub use lookup::{exe_name, find_tool, Found, ToolLocation};
pub use makemkv::{
    backup_args, copy, drive_index, drive_list_args, list_drives, rip, rip_args, save_debug_log, scan, scan_args,
    CopyOutcome, CopyRun, DriveListing, MakemkvFlags, RipOutcome, RipRun, RipWatch, ScanOutcome, Source, StagingHealth,
    Struggle,
};
pub use menu_files::{keep_menu_files, size_text, MenuFilesKept, Stop, MENU_FILES_DIR, MENU_FILES_NEW};
pub use mkvmerge::{extract, extract_args, gui_progress, ident, ident_args, remux, remux_args};
pub use ocr::{end_reason, frame_args, ocr_args, parse_frames, run_worker, FramesEnd, WorkerEnd, RTEN_NUM_THREADS};
pub use record::{
    run_kept, run_recorded, run_recorded_in, tee_lines, with_suffix, CancelToken, Clock, Keep, LineAction, Limits,
    RealClock, RunResult, ToolCtx,
};
pub use run::{cut_short, mark_and_text, met_a_hole, run_while_moving, Moving, HOLE};
pub use snapshot::{list_files, snapshot};
pub use track_copy::{
    copied_bytes, copy_final, copy_subtitles, evidence_args, final_args, track_pairs, COPY_STALLED,
};
pub use worker_limit::{read_frames, run_worker_limited, WORKER_MEMORY_LIMIT};

#[cfg(test)]
pub(crate) mod testutil {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A test whose input cannot be made here: writes "skipped: <reason>" straight to standard error (not through
    /// `eprintln!`, which the test harness captures); the test then returns and passes.
    pub fn skip(reason: &str) {
        let _ = std::io::stderr().write_all(format!("skipped: {reason}\n").as_bytes());
    }

    /// Makes a link at `at` to `target`, a folder or nothing (FR-10): a symbolic link on Unix, a directory link on
    /// Windows. `false`, after one skip line, when the system refuses it (a Windows account without the right).
    pub fn link_dir(target: &Path, at: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, at);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(target, at);
        made.map_err(|e| skip(&format!("a link could not be made ({:?})", e.kind()))).is_ok()
    }

    /// Makes a link at `at` to `target`, a file or nothing (FR-10): a symbolic link on Unix, a file link on Windows.
    /// `false`, after one skip line, when the system refuses it.
    pub fn link_file(target: &Path, at: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, at);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(target, at);
        made.map_err(|e| skip(&format!("a link could not be made ({:?})", e.kind()))).is_ok()
    }

    /// A made-up runtime of which only the form and the work folder mean something.
    pub fn runtime_at(layout: crate::menu_run::runtime::Layout, work: PathBuf) -> crate::menu_run::runtime::Runtime {
        crate::menu_run::runtime::Runtime {
            layout,
            programs: PathBuf::new(),
            work,
            launcher: PathBuf::new(),
            java_home: None,
            result: crate::menu_run::runtime::ResultForm::LastLine,
            launcher_options: Vec::new(),
            driver: String::new(),
            files: Default::default(),
            libbluray: None,
        }
    }

    /// A fresh, empty folder under the system temporary folder, named by `tag`, the process id and a count.
    pub fn temp_dir(tag: &str) -> PathBuf {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("lazymkv-tools-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
