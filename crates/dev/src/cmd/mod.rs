//! One file per command (port spec 3.4). Each defines
//! `pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32`; the task that writes
//! it adds the file's `pub mod` line here and its row to `crate::COMMANDS`.

pub mod scan;
pub mod reconcile;
pub mod titles;
pub mod audio_report;
pub mod labels;
pub mod levels_args;
pub mod retune;
pub mod align;
pub mod subs;
pub mod levels_from_proxy;
pub mod exp02;
pub mod encoding;
pub mod hit_rate;
pub mod compare_scans;
pub mod exp11;
pub mod ocr_compare;
pub mod decide;
/// The measuring passes of a title: `passes.json`, and what a decision reads of their results (the what-to-keep design,
/// part 10). No command of its own.
pub mod passes;
pub mod golden;
pub mod plan;
pub mod census;
pub mod menu;
/// The `menu tree`, `menu replay` and `menu bind` verbs (agent mode step 4, pull request 2, Tasks 1, 6 and 8).
mod menu_run;
/// The `menu run` verb (agent mode step 5, pull request 1, Task 9).
mod menu_agent;
pub mod compare_job;
/// The review sheet's reader of subtitle lines (phase 3 design, part 6.2). Def: P3-T9. Use: P3-T13, P3-T14, P3-T16.
pub mod sheet;
/// The measurement of the order of episode suggestions over TheDiscDB's series (phase 4 pull request 3, Task 1).
pub mod episode_order;
/// The suggested episode numbers counted disc by disc over TheDiscDB's series (PU-15 of the design's section 16.1).
pub mod episode_replay;
/// The counts of phase 4b's guards against a wrong filing over TheDiscDB's data (design 16.1, PU-1 and PU-2).
pub mod guards;
/// The count of what the disc's own Play button would decide (PU-17's first step).
pub mod play_count;
/// The problem report of a job, opened and replayed (PU-11).
pub mod report;
/// FFmpeg's copy and the quick check tried on one real rip (FM-R9 to FM-R20).
pub mod copy_proof;
#[cfg(feature = "ocr-trial")]
pub mod ocr_trial;
