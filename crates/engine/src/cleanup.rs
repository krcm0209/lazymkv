//! The cleanup task (design part 5.9, S40, P4, R-B4, L11; Rulings T4-R11, FR-1): one pass over every job the owner
//! holds, run on a thread of its own. It deletes the TMDb copies past TMDb's six-month limit in every job's folder,
//! whatever the job's state, and the staging folder of each filed job past its retention whose dataset copy is not
//! pending (C2). A discarded job's staging folder and its own partial files in its library roots' `.lazymkv-partial`
//! folders go at any pass, whatever its age (phase 3 design, part 6.8), but a non-empty `replaced` folder, which holds
//! a library file a "replace" moved aside, is kept until the job's own retention has passed (part 6.7, Z27; Ruling
//! T32-E11). A filed job's rip that was marked as gone early to make room for another job, but is still there after a
//! crash or a failed deletion, loses all but its `replaced` folder at each pass until it is gone (design part 9.5,
//! T35-R23). Under `tuning_root` it deletes only the dataset folder `dataset/<job id>` of a discarded job whose copy
//! the discard dropped, at any pass (ruling T33-R11); `recordings` and every other folder there stay, and so does the
//! dataset of every other job. It never touches anything under `jobs/` but the three TMDb copies, never touches a
//! library file, and never follows a link out of a staging folder, a dataset folder or a partial folder.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError};

use lazymkv_clients::LookupBook;
use lazymkv_core::job::State;
use lazymkv_core::lookup::stale::{add_months, fetched_at, is_stale, TMDB_COPIES};
use lazymkv_core::record::{job_id_shaped, JobRecord, TuningCopy};
use lazymkv_core::settings::configured_root;
use lazymkv_platform::{Reach, ShareConnector};

use crate::file_phase::{PARTIAL_FOLDER, REPLACED_FOLDER};
use crate::refile::retention_ended;
use crate::room::not_deleted_early;
use crate::tuning::DATASET;

/// The seconds of one day of `retention_days`.
const DAY_SECONDS: u64 = 86_400;

/// The end of the `retention_days` days that count from `from_unix`, the last second in which what they keep is kept.
/// Def: the review page's answers, task 5. Use: `replaced_kept_for`, `refile::retention_ended`, the review document.
pub(crate) fn kept_until(from_unix: u64, retention_days: u32) -> u64 {
    from_unix.saturating_add(u64::from(retention_days) * DAY_SECONDS)
}

/// One job as the owner thread hands it to a pass (design part 5.9; Ruling T4-R11): its record, its own settings'
/// staging root and retention_days (ENG-19), and its lookup book, which a round holds for its whole length (R23.1).
/// Def: T4-11. Use: T4-11.
pub(crate) struct CleanupJob {
    /// The job's id, the name of its folder under `jobs/` and under the staging root.
    pub(crate) id: String,
    /// The job's record as the owner holds it.
    pub(crate) record: JobRecord,
    /// The staging root of the job's own settings.
    pub(crate) staging_root: Option<String>,
    /// The library roots of the job's own settings, its `movies_root` and `tv_root` that are set, whose
    /// `.lazymkv-partial` folders a discard empties of the job's partial files (phase 3 design, part 6.8). Def: P3-T10.
    /// Use: P3-T15, P3-T16.
    pub(crate) library_roots: Vec<String>,
    /// The tuning root of the job's own settings, whose `dataset/<id>` folder a pass deletes when a discard dropped the
    /// job's copy (ruling T33-R11). Def: T33-R11. Use: T33-R11.
    pub(crate) tuning_root: Option<String>,
    /// The retention_days of the job's own settings.
    pub(crate) retention_days: u32,
    /// The job's lookup book; a pass skips the job while another holder has it locked.
    pub(crate) lookups: Arc<Mutex<LookupBook>>,
}

/// Whether the staging folder of `job` is due for deletion at `now_unix` (design part 5.9, S40; C2): the job is Filed
/// with a `filed_unix`, `now_unix` is later than that plus its `retention_days`, and its dataset copy is not pending
/// (C2; T5-R14: the note is not read). It is `refile::retention_ended` being Some, so a `refinalise` is refused
/// exactly when a pass would delete the rip (ruling T33-R3). Def: T4-11, T5-19. Use: T4-11, T5-19, T33-12.
pub(crate) fn retention_due(job: &CleanupJob, now_unix: u64) -> bool {
    retention_ended(&job.record, job.retention_days, now_unix).is_some()
}

/// Whether `job`'s rip was marked as gone early to make room for another job (design part 9.5, T35-R23): its record is
/// Filed with `rip_deleted_unix` set, and its dataset copy is not pending. What its staging folder still holds but
/// `replaced` is deleted at each pass until it is gone. Def: T35-13. Use: T35-13.
pub(crate) fn gone_early(job: &CleanupJob) -> bool {
    let record = &job.record;
    record.state == State::Filed && record.rip_deleted_unix.is_some() && record.tuning_copy != Some(TuningCopy::Pending)
}

/// Whether `job`'s staging data and partial files are due for deletion (phase 3 design, part 6.8): its record is
/// Discarded, at any pass and whatever its age or its dataset copy. Def: P3-T10. Use: P3-T15, P3-T16.
pub(crate) fn discard_due(job: &CleanupJob) -> bool {
    job.record.state == State::Discarded
}

/// The roots a pass may use for `job` (phase 3 design, part 6.8; fix round 1): its staging root and its library roots,
/// each through `configured_root`, so an absent, blank or whitespace root and `/` are none and nothing is ever asked or
/// deleted under them. Def: P3-T10. Use: P3-T15, P3-T16.
pub(crate) fn pass_roots(job: &CleanupJob) -> (Option<&str>, Vec<&str>) {
    let staging = configured_root(job.staging_root.as_deref());
    (staging, job.library_roots.iter().filter_map(|root| configured_root(Some(root))).collect())
}

/// The tuning root under which a pass deletes `job`'s dataset folder (ruling T33-R11): Some only when `discard_due`
/// holds and the discard dropped the job's copy (`TuningCopy::Dropped`), and only for a root `configured_root` takes,
/// so an absent, blank or whitespace root and `/` are none. A copy that landed before the discard is `Done` and keeps
/// its dataset. Def: T33-R11. Use: T33-R11.
pub(crate) fn dropped_dataset_root(job: &CleanupJob) -> Option<&str> {
    let dropped = discard_due(job) && job.record.tuning_copy == Some(TuningCopy::Dropped);
    configured_root(job.tuning_root.as_deref()).filter(|_| dropped)
}

/// One cleanup pass over `jobs`, in the order given (design part 5.9, S40, R-B4; Rulings T4-R11, FR-1). Before each job
/// the pass reads `stop`, the engine's stop flag, and ends when it is raised, so a stop waits on at most one share
/// call. For each job: a name not shaped like a job ID is left alone (`job_id_shaped`); a job whose lookup book another
/// holder has locked is skipped this pass, and the pass holds the book only while it deletes the job's TMDb copies,
/// never across the share's reach or the staging deletion (PR #15 review round 1, R6); each TMDb copy in
/// `<data>/jobs/<id>/` whose `fetched_at` is a real date past the six-month limit on `today` is deleted (a copy without
/// one is left to the refetch, Ruling T4-R7); and when `retention_due` or `discard_due` holds, the job's staging folder
/// is deleted once its share answers, without following any link inside it (a root that is absent or blank, `/`
/// included, is none: `pass_roots`); for a Discarded job within `replaced_kept_for`, everything but a `replaced` folder
/// `keeps_replaced` keeps (`delete_staging_but_replaced`; Ruling T32-E11). Otherwise, when `gone_early` holds and the
/// staging share answers, a folder that holds more than `replaced` loses all but `replaced` (`delete_rip_but_replaced`;
/// T35-R23), with the line `deleted its staging folder but its replaced folder` or sentence 19. When `discard_due`
/// holds, the job's partial
/// files in each of its library roots are deleted once that root's share answers (`delete_partial_files`; phase 3
/// design, part 6.8), and, when `dropped_dataset_root` gives a tuning root, its folder `<root>/dataset/<id>` is
/// deleted once that root's share answers, as the staging folder is (`delete_dataset_folder`; ruling T33-R11). The
/// share of each root is asked once per pass and its answer kept for the pass's other jobs. Every deletion and failure
/// gives `log` one engine.log line, and each root not reached gives one line at the pass's end with the count of jobs
/// it skipped, naming it a staging, a library or a tuning root (P3-T10, T33-R11). It returns the ids of the jobs whose
/// TMDb copies it deleted, in the pass's order, each once, for the refresh's mirror (design part 7.5), and the ids of
/// the discarded jobs it found cleaned (`PassDone::cleaned`; T35-R29) and the jobs marked as gone early whose rip is
/// gone (`PassDone::rip_gone`; T35-E32). Def: T4-11; the ids: T5-20; the discard:
/// P3-T10; the dataset: T33-R11; the cleaned jobs: T35-15. Use: T4-11, T5-20, P3-T15, P3-T16, T33-R11, T35-15.
pub(crate) fn run_pass(
    jobs: Vec<CleanupJob>,
    data: &Path,
    shares: &dyn ShareConnector,
    today: &str,
    now_unix: u64,
    stop: &AtomicBool,
    log: &dyn Fn(String),
) -> PassDone {
    let mut roots = Vec::new();
    let mut done = PassDone::default();
    for job in jobs {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let id = job.id.as_str();
        if !job_id_shaped(id) {
            log(format!("cleanup: {id}: left alone: the name is not shaped like a job ID"));
            continue;
        }
        // A round or a refetch holds the book: the job waits for the next pass. A poisoned book is taken as it stands.
        // The book is held only while the copies are deleted, never across the share's reach or the staging deletion,
        // since the owner thread takes it blocking (PR #15 review round 1, R6).
        {
            let _book = match job.lookups.try_lock() {
                Ok(guard) => guard,
                Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => continue,
            };
            if delete_stale_copies(&data.join("jobs").join(id), id, today, log) {
                done.refreshed.push(id.to_string());
            }
        }
        let discarded = discard_due(&job);
        let retention = retention_due(&job, now_unix);
        if !discarded && !retention {
            // T35-R23: a rip marked as gone early that a crash or a failed deletion left loses all but `replaced`.
            if let Some(root) = pass_roots(&job).0.filter(|_| gone_early(&job)) {
                if reached(&mut roots, root, STAGING_ROOT, shares) {
                    // T35-E32: a rip found holding no more than `replaced`, or deleted to that, is gone.
                    let mut gone = true;
                    if holds_more_than_replaced(root, id) {
                        let line = match delete_rip_but_replaced(root, id) {
                            Ok(()) => {
                                format!("cleanup: {id}: deleted its staging folder but its {REPLACED_FOLDER} folder")
                            }
                            Err(error) => {
                                gone = false;
                                not_deleted_early(id, &error.to_string())
                            }
                        };
                        log(line);
                    }
                    // A file or a link where the folder should be is not a rip that is gone.
                    let folder = Path::new(root).join(id);
                    gone &= fs::symlink_metadata(&folder).map_or(true, |metadata| metadata.is_dir());
                    if gone {
                        done.rip_gone.push(id.to_string());
                    }
                }
            }
            continue;
        }
        let (staging_root, library_roots) = pass_roots(&job);
        // T35-R29: whether every root of the job answered and nothing of the job is left on it.
        let mut gone = true;
        if let Some(root) = staging_root {
            gone &= reached(&mut roots, root, STAGING_ROOT, shares)
                && match replaced_kept_for(&job, now_unix).filter(|_| discarded) {
                    Some(seconds) => delete_staging_but_replaced(root, id, seconds, log),
                    None => delete_staging_folder(root, id, log),
                };
        }
        if !discarded {
            // T35-E32: a rip marked as gone early that the retention branch deleted whole is gone.
            if gone && staging_root.is_some() && gone_early(&job) {
                done.rip_gone.push(id.to_string());
            }
            continue;
        }
        for root in library_roots {
            gone &= reached(&mut roots, root, LIBRARY_ROOT, shares) && delete_partial_files(root, id, log);
        }
        if let Some(root) = dropped_dataset_root(&job) {
            gone &= reached(&mut roots, root, TUNING_ROOT, shares) && delete_dataset_folder(root, id, log);
        }
        if gone {
            done.cleaned.push(id.to_string());
        }
    }
    for RootReach { root, kind, failure, skipped } in roots {
        if let Some(why) = failure {
            log(format!("cleanup: the {kind} {root} was not reached: {why}; {skipped} job(s) skipped"));
        }
    }
    done
}

/// What a pass gives the owner at its end (`run_pass`). Def: T35-15 (`refreshed`: T5-20). Use: T35-15.
#[derive(Debug, Default)]
pub(crate) struct PassDone {
    /// The ids of the jobs whose TMDb copies the pass deleted, in its order, each once, for the refresh's mirror
    /// (design part 7.5).
    pub(crate) refreshed: Vec<String>,
    /// The ids of the Discarded jobs whose every root answered this pass with nothing of the job left on it (T35-R29):
    /// no staging folder, not even a kept `replaced` folder, no partial file and no dropped copy's dataset, and no
    /// deletion of them that failed. The owner hands such a job to its later passes `without_roots`.
    pub(crate) cleaned: Vec<String>,
    /// The ids of the jobs marked as gone early (`gone_early`) whose staging root answered this pass and whose staging
    /// folder, at the end of the pass's work on it, holds no more than `replaced` (T35-E32): found so, or deleted to
    /// that. A root not reached, a deletion that failed, a job the pass skipped, and a file or a link where the
    /// folder should be name nothing. The owner ends the hold of such a job's early deletion.
    pub(crate) rip_gone: Vec<String>,
}

/// `job` as the owner hands it to a pass once an earlier pass of the engine run named it in `PassDone::cleaned`
/// (T35-R29): with no staging, library or tuning root, so the pass asks no share for it, deletes nothing of it on a
/// share and counts it in no line of a root not reached. Its TMDb copies past six months are still deleted (S40). A
/// restart forgets which jobs were cleaned, so the first pass after it checks each once more. Def: T35-15.
/// Use: T35-15.
pub(crate) fn without_roots(job: CleanupJob) -> CleanupJob {
    CleanupJob { staging_root: None, library_roots: Vec::new(), tuning_root: None, ..job }
}

/// The name a pass's line gives a staging root it did not reach.
const STAGING_ROOT: &str = "staging root";
/// The name a pass's line gives a library root it did not reach (phase 3 design, part 6.8).
const LIBRARY_ROOT: &str = "library root";
/// The name a pass's line gives a tuning root it did not reach (ruling T33-R11).
const TUNING_ROOT: &str = "tuning root";

/// One root as a pass found it (Ruling FR-1): what kind of root its line names (`STAGING_ROOT`, `LIBRARY_ROOT` or
/// `TUNING_ROOT`, the kind of its first job's ask), the failure text when its share did not answer, and how many jobs
/// it skipped for that.
struct RootReach {
    root: String,
    kind: &'static str,
    failure: Option<String>,
    skipped: usize,
}

/// Whether the share of `root` answered this pass: asked on the root's first job only, its answer kept in `roots`,
/// and a job under a root that did not answer counted as skipped.
fn reached(roots: &mut Vec<RootReach>, root: &str, kind: &'static str, shares: &dyn ShareConnector) -> bool {
    let index = match roots.iter().position(|known| known.root == root) {
        Some(index) => index,
        None => {
            let failure = match shares.reach(root) {
                Reach::Unreachable(why) => Some(why),
                Reach::Reachable => None,
            };
            roots.push(RootReach { root: root.to_string(), kind, failure, skipped: 0 });
            roots.len() - 1
        }
    };
    let known = &mut roots[index];
    if known.failure.is_some() {
        known.skipped += 1;
    }
    known.failure.is_none()
}

/// Deletes each TMDb copy in `folder` whose `fetched_at` is a real date past the six-month limit on `today`; true when
/// it removed at least one.
fn delete_stale_copies(folder: &Path, id: &str, today: &str, log: &dyn Fn(String)) -> bool {
    let mut removed = false;
    for file in TMDB_COPIES {
        let path = folder.join(file);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                log(format!("cleanup: {id}: {file} could not be read: {error}"));
                continue;
            }
        };
        let Some(date) = fetched_at(&String::from_utf8_lossy(&bytes)) else {
            continue;
        };
        if add_months(&date, 0).is_none() || !is_stale(Some(&date), today) {
            continue;
        }
        match fs::remove_file(&path) {
            Ok(()) => {
                removed = true;
                log(format!("cleanup: {id}: deleted {file} (fetched_at {date})"));
            }
            Err(error) => log(format!("cleanup: {id}: {file} could not be deleted: {error}")),
        }
    }
    removed
}

/// The seconds a Discarded `job`'s kept `replaced` folder still has before it is due (Ruling T32-E11, rule 2; phase 3
/// design, part 6.7, Z27): Some while `now_unix` is not later than `record.updated_unix` plus the job's own
/// `retention_days`, None once it is. `updated_unix` is never earlier than the move, so a moved file is kept at least
/// `retention_days` from the day it was replaced; the moved file's own modification time, the old library file's
/// date, is never read. Def: P3-T11 fix round 1. Use: P3-T16.
fn replaced_kept_for(job: &CleanupJob, now_unix: u64) -> Option<u64> {
    let due = kept_until(job.record.updated_unix, job.retention_days);
    (now_unix <= due).then(|| due - now_unix)
}

/// Until when the library files that the job of `record` moved aside are kept, were it discarded at `now_unix`: the day
/// after which a pass deletes them. The end counts from the discard (`replaced_kept_for`), which sets `updated_unix`,
/// so a file that was moved aside days ago is kept as long as one moved now. A job discarded already counts from then,
/// and a filed one, which cannot be discarded, from its filing (`retention_ended`). None once that day is over. Def:
/// the review page's answers, task 5. Use: `discard_preview`.
pub(crate) fn aside_until(record: &JobRecord, retention_days: u32, now_unix: u64) -> Option<u64> {
    let from = match record.state {
        State::Discarded => record.updated_unix,
        State::Filed => record.filed_unix?,
        _ => now_unix,
    };
    Some(kept_until(from, retention_days)).filter(|until| now_unix <= *until)
}

/// Whether `folder` (a job's staging folder) holds a `REPLACED_FOLDER` that a discard keeps (Ruling T32-E11, rule 1;
/// phase 3 design, part 6.7): an entry of that name that is a real folder by `symlink_metadata` (a link is never one)
/// and is not empty. A folder that cannot be listed is kept too, since what it holds is not known. Def: P3-T11 fix
/// round 1. Use: P3-T16.
pub(crate) fn keeps_replaced(folder: &Path) -> bool {
    let replaced = folder.join(REPLACED_FOLDER);
    match fs::symlink_metadata(&replaced) {
        Ok(metadata) if metadata.is_dir() => {}
        _ => return false,
    }
    match fs::read_dir(&replaced) {
        Ok(mut entries) => entries.next().is_some(),
        Err(_) => true,
    }
}

/// A Discarded job's staging folder `<root>/<id>` emptied of everything but its kept `replaced` folder, `kept` seconds
/// before that folder is due (Ruling T32-E11, rules 1, 2 and 4): when `keeps_replaced` holds, each entry directly
/// inside the folder but `REPLACED_FOLDER` is deleted by its own type, never through a link (a folder with
/// `remove_dir_all`, anything else with `remove_file`, a Windows folder link with `remove_dir`), then one line says
/// so and one line that the `replaced` folder is kept and in how many days it is due; each failure gives its own
/// line. Otherwise the whole folder goes as `delete_staging_folder` deletes it. True only when that deletion left
/// nothing of the folder (T35-R29): a kept `replaced` folder is data of the job left. Def: P3-T11 fix round 1.
/// Changed: T35-15. Use: P3-T16.
fn delete_staging_but_replaced(root: &str, id: &str, kept: u64, log: &dyn Fn(String)) -> bool {
    let folder = Path::new(root).join(id);
    match fs::symlink_metadata(&folder) {
        Ok(metadata) if metadata.is_dir() && keeps_replaced(&folder) => {}
        _ => return delete_staging_folder(root, id, log),
    }
    match delete_rip_but_replaced(root, id) {
        Ok(()) => log(format!("cleanup: {id}: deleted its staging folder but its {REPLACED_FOLDER} folder")),
        Err(error) => log(format!("cleanup: {id}: {error}")),
    }
    let days = kept.div_ceil(DAY_SECONDS);
    log(format!(
        "cleanup: {id}: kept its {REPLACED_FOLDER} folder, which holds a replaced library file; it is due for deletion \
         in {days} day(s)"
    ));
    false
}

/// The one deletion of a job's rip that keeps its `replaced` folder (ruling T35-E12): a discard's
/// (`delete_staging_but_replaced`), an early deletion's (`room::with_room`, design part 9.5) and a pass's for a rip
/// marked as gone early (`run_pass`, T35-R23). The caller has asked the share holding `root` and checked that `id` is
/// shaped like a job ID. `<root>/<id>` read without following a link: not there is nothing to delete and Ok; a file or
/// a link there is `<folder> is not a folder`, and nothing is deleted. In a real folder each entry directly inside but
/// `REPLACED_FOLDER`, whatever that holds, is deleted by its own type, never through a link (a folder with
/// `remove_dir_all`, anything else with `remove_file`, a Windows folder link with `remove_dir`). Every entry is tried;
/// the first failure is the Err, `the staging folder could not be read: <error>` or `<name> in its staging folder could
/// not be deleted: <error>`. It writes no log line. Def: T35-13 (from P3-T11's `delete_staging_but_replaced`).
/// Use: T35-13.
pub(crate) fn delete_rip_but_replaced(root: &str, id: &str) -> io::Result<()> {
    let folder = Path::new(root).join(id);
    match fs::symlink_metadata(&folder) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Err(io::Error::other(format!("{} is not a folder", folder.display()))),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    let unread =
        |error: io::Error| io::Error::new(error.kind(), format!("the staging folder could not be read: {error}"));
    let mut first = None;
    for entry in fs::read_dir(&folder).map_err(unread)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                first.get_or_insert(unread(error));
                continue;
            }
        };
        let name = entry.file_name();
        if name == REPLACED_FOLDER {
            continue;
        }
        let path = entry.path();
        // `DirEntry::file_type` does not follow a link.
        let removed = match entry.file_type() {
            Ok(kind) if kind.is_dir() => fs::remove_dir_all(&path),
            Ok(_) => fs::remove_file(&path).or_else(|error| fs::remove_dir(&path).map_err(|_| error)),
            Err(error) => Err(error),
        };
        if let Err(error) = removed {
            let shown = name.to_string_lossy();
            let named = format!("{shown} in its staging folder could not be deleted: {error}");
            first.get_or_insert(io::Error::new(error.kind(), named));
        }
    }
    first.map_or(Ok(()), Err)
}

/// Whether `<root>/<id>` is a real folder holding anything but `REPLACED_FOLDER`, read without following a link: what
/// a pass deletes of a rip marked as gone early (T35-R23). A folder that cannot be listed counts as holding more, so
/// the deletion says why. Def: T35-13. Use: T35-13.
fn holds_more_than_replaced(root: &str, id: &str) -> bool {
    let folder = Path::new(root).join(id);
    match fs::symlink_metadata(&folder) {
        Ok(metadata) if metadata.is_dir() => {}
        _ => return false,
    }
    match fs::read_dir(&folder) {
        Ok(mut entries) => entries.any(|entry| entry.map_or(true, |entry| entry.file_name() != REPLACED_FOLDER)),
        Err(_) => true,
    }
}

/// Deletes `<root>/<id>`, the share holding `root` having answered this pass. `fs::remove_dir_all` removes a symbolic
/// link or a junction inside the folder without following it. True when the folder is gone, or was not there.
fn delete_staging_folder(root: &str, id: &str, log: &dyn Fn(String)) -> bool {
    let folder = Path::new(root).join(id);
    if matches!(fs::symlink_metadata(&folder), Err(error) if error.kind() == ErrorKind::NotFound) {
        return true;
    }
    match fs::remove_dir_all(&folder) {
        Ok(()) => log(format!("cleanup: {id}: deleted its staging folder")),
        Err(error) => {
            log(format!("cleanup: {id}: the staging folder could not be deleted: {error}"));
            return false;
        }
    }
    true
}

/// Deletes `<root>/dataset/<id>`, the dataset copy of a discarded job whose copy the discard dropped, the share holding
/// `root` having answered this pass (ruling T33-R11). It is deleted as `delete_staging_folder` deletes a staging
/// folder: `fs::remove_dir_all` removes the folder, or a link or a junction in its place or inside it, without
/// following any. Nothing else under `root` is read or deleted. The caller has checked that `id` is shaped like a job
/// ID and that `root` is set. True when the folder is gone, or was not there (T35-R29). Def: T33-R11.
/// Use: T33-R11.
fn delete_dataset_folder(root: &str, id: &str, log: &dyn Fn(String)) -> bool {
    let folder = Path::new(root).join(DATASET).join(id);
    if matches!(fs::symlink_metadata(&folder), Err(error) if error.kind() == ErrorKind::NotFound) {
        return true;
    }
    match fs::remove_dir_all(&folder) {
        Ok(()) => log(format!("cleanup: {id}: deleted its dataset copy, which was dropped by the discard")),
        Err(error) => {
            log(format!("cleanup: {id}: its dataset copy could not be deleted: {error}"));
            return false;
        }
    }
    true
}

/// Deletes the partial files of job `id` in `<root>/.lazymkv-partial/`, the share holding `root` having answered this
/// pass (phase 3 design, part 6.8): each entry directly inside that folder whose name starts with `<id>-` and ends with
/// `.partial` (its partial files, its put-back landings and their checked copies' partials; ruling T33-R9) and which is
/// a regular file, by its own type, never by a link's target. A partial folder that is itself a link, or no folder, is
/// left alone; a link, a folder or a deeper entry in it is never deleted or followed; another job's file is left, since
/// its name starts with its own id and a dash. Each deletion and failure gives `log` one line. The caller has checked
/// that `id` is shaped like a job ID and that `root` is set. True when no file of the job is left there (T35-R29):
/// false when the folder or an entry could not be read or a file of the job could not be deleted; a partial folder
/// that is no folder holds no file of the job. Def: P3-T10. Changed: T33-R9, T35-15. Use: P3-T15, P3-T16.
fn delete_partial_files(root: &str, id: &str, log: &dyn Fn(String)) -> bool {
    let folder = Path::new(root).join(PARTIAL_FOLDER);
    let unread = |error: io::Error| {
        log(format!("cleanup: {id}: {} could not be read: {error}", folder.display()));
        false
    };
    match fs::symlink_metadata(&folder) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            log(format!("cleanup: {id}: {} was left alone: it is not a folder", folder.display()));
            return true;
        }
        Err(error) if error.kind() == ErrorKind::NotFound => return true,
        Err(error) => return unread(error),
    }
    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) => return unread(error),
    };
    let prefix = format!("{id}-");
    let mut gone = true;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                gone = unread(error);
                continue;
            }
        };
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !name.starts_with(&prefix) || !name.ends_with(PARTIAL_SUFFIX) {
            continue;
        }
        // `DirEntry::file_type` does not follow a link, so a link to a file or a folder is never a regular file here.
        match entry.file_type() {
            Ok(kind) if kind.is_file() => {}
            Ok(_) => continue,
            Err(error) => {
                log(format!("cleanup: {id}: the partial file {name} could not be read: {error}"));
                gone = false;
                continue;
            }
        }
        match fs::remove_file(folder.join(name)) {
            Ok(()) => log(format!("cleanup: {id}: deleted the partial file {name}")),
            Err(error) => {
                log(format!("cleanup: {id}: the partial file {name} could not be deleted: {error}"));
                gone = false;
            }
        }
    }
    gone
}

/// The end of the name of each file of a job in the partial folder: a partial file (`file_phase::partial_path`), a
/// put-back landing (`file_phase::put_back_landing`) and a checked copy's partial (ruling T33-R9).
const PARTIAL_SUFFIX: &str = ".partial";

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::job::{FailureClass, Held};
    use lazymkv_core::profile::JOB_PROFILE_FILE;
    use lazymkv_core::record::TuningCopy;
    use lazymkv_core::record::JOB_FORMAT;
    use lazymkv_core::review::Note;
    use lazymkv_core::review::Noted;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_platform::fakes::FakeShares;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::time::Duration;

    const NOW: u64 = 1_792_800_000;
    const TODAY: &str = "2026-10-23";
    const DAY: u64 = 86_400;

    fn id(n: u64) -> String {
        format!("{n:032x}-1")
    }

    /// A job built as `restart.rs`'s test helper `record` builds one. Its `staging_root` is the scratch `staging`
    /// folder, which `pass` fills in, since the job is built before the scratch is known.
    fn job(n: u64, state: State, filed_unix: Option<u64>) -> CleanupJob {
        let id = id(n);
        let record = JobRecord {
            format: JOB_FORMAT.to_string(), id: id.clone(), fingerprint: format!("{n:032X}"), disc_id: None,
            drive: "tok0".to_string(), created_unix: n, updated_unix: n, state, message: None, rip_again: false,
            profile: JOB_PROFILE_FILE.to_string(), plan: None, titles: vec![], filed_unix, collisions: vec![],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        };
        CleanupJob {
            id, record, staging_root: None, library_roots: vec![], tuning_root: None, retention_days: 7,
            lookups: Arc::new(Mutex::new(LookupBook::default())),
        }
    }

    const UNANSWERED: &str = "the share did not answer";

    fn library(folders: &Scratch) -> String {
        folders.0.join("library").display().to_string()
    }

    /// A Discarded job (phase 3 design, part 6.8) updated `NOW`, so no age holds it, whose library root is the
    /// scratch `library` folder.
    fn discarded(n: u64) -> CleanupJob {
        let mut job = job(n, State::Discarded, None);
        job.record.updated_unix = NOW;
        job
    }

    /// `pass` with each job's library roots set to the scratch `library` folder (phase 3 design, part 6.8).
    fn pass_with_library(folders: &Scratch, jobs: Vec<CleanupJob>, shares: &FakeShares) -> Vec<String> {
        let root = library(folders);
        let jobs = jobs.into_iter().map(|job| CleanupJob { library_roots: vec![root.clone()], ..job }).collect();
        pass(folders, jobs, shares, TODAY, NOW)
    }

    /// Phase 3 design, part 6.8: a discard deletes at any pass, whatever the job's age, and nothing but its staging
    /// folder and its own partial files; the job folder, the library's files and the tuning root stay (this job's
    /// settings name no tuning root, so its dropped copy's dataset is not asked for: ruling T33-R11).
    #[test]
    fn a_discarded_job_has_its_staging_folder_and_partial_files_deleted_at_any_age() {
        let folders = Scratch::new("cleanup-discarded");
        let id = id(1);
        let state = folders.write_path(&format!("data/jobs/{id}/state.json"), "x");
        folders.write(&format!("staging/{id}/rip/t00-00800/title_t00.mkv"), "b");
        folders.write(&format!("staging/{id}/tuning/t00-00800/audio-proxy.mka"), "mka");
        let partial = format!("{id}-t00-00800.mkv.partial");
        folders.write(&format!("library/.lazymkv-partial/{partial}"), "p");
        let film = folders.write_path("library/Film (2001)/Film (2001) - 1080p.mkv", "film");
        let tuning = folders.write_path(&format!("tuning/dataset/{id}/a.txt"), "t");
        let mut pending = discarded(1);
        pending.record.tuning_copy = Some(TuningCopy::Dropped);
        assert!(discard_due(&pending));
        assert!(!retention_due(&pending, NOW));
        let lines = pass_with_library(&folders, vec![pending], &FakeShares::new());
        assert!(!folders.0.join("staging").join(&id).exists());
        assert!(folders.0.join("staging").is_dir());
        assert!(!folders.0.join("library/.lazymkv-partial").join(&partial).exists());
        assert!(folders.0.join("library/.lazymkv-partial").is_dir(), "the partial folder itself stays");
        assert_eq!(fs::read(&state).unwrap(), b"x");
        assert_eq!(fs::read(&film).unwrap(), b"film");
        assert_eq!(fs::read(&tuning).unwrap(), b"t");
        assert_eq!(
            lines,
            [
                format!("cleanup: {id}: deleted its staging folder"),
                format!("cleanup: {id}: deleted the partial file {partial}"),
            ]
        );
        for state in [held(), failed(), State::Filed, State::Ripping] {
            assert!(!discard_due(&job(2, state, Some(NOW - 30 * DAY))));
        }
    }

    /// A Discarded job's staging folder holding `replaced/Film - 1080p.mkv` (the library file a "replace" moved aside)
    /// and other data; gives the moved file's path.
    fn replaced_and_other(folders: &Scratch, id: &str) -> PathBuf {
        folders.write(&format!("staging/{id}/rip/t00-00800/title_t00.mkv"), "b");
        folders.write(&format!("staging/{id}/evidence/t00-00800.mks"), "e");
        folders.write(&format!("staging/{id}/notes.txt"), "n");
        folders.write_path(&format!("staging/{id}/{REPLACED_FOLDER}/Film - 1080p.mkv"), "owner's film")
    }

    /// Ruling T32-E11, rule 1 (phase 3 design, part 6.7, Z27): a discard deletes everything in the job's staging
    /// folder but a non-empty `replaced` folder, whose file is kept byte for byte, and says until when it is kept.
    #[test]
    fn a_discarded_job_keeps_its_replaced_folder_and_loses_the_rest() {
        let folders = Scratch::new("cleanup-discarded-replaced");
        let id = id(1);
        let moved = replaced_and_other(&folders, &id);
        let lines = pass(&folders, vec![discarded(1)], &FakeShares::new(), TODAY, NOW);
        let job_folder = folders.0.join("staging").join(&id);
        let left: Vec<String> =
            fs::read_dir(&job_folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(left, [REPLACED_FOLDER]);
        assert_eq!(fs::read(&moved).unwrap(), b"owner's film");
        assert_eq!(
            lines,
            [
                format!("cleanup: {id}: deleted its staging folder but its {REPLACED_FOLDER} folder"),
                format!(
                    "cleanup: {id}: kept its {REPLACED_FOLDER} folder, which holds a replaced library file; it is due \
                     for deletion in 7 day(s)"
                ),
            ]
        );
        // A second pass deletes nothing more and says the folder is kept.
        let lines = pass(&folders, vec![discarded(1)], &FakeShares::new(), TODAY, NOW + DAY);
        assert_eq!(fs::read(&moved).unwrap(), b"owner's film");
        assert_eq!(
            lines,
            [
                format!("cleanup: {id}: deleted its staging folder but its {REPLACED_FOLDER} folder"),
                format!(
                    "cleanup: {id}: kept its {REPLACED_FOLDER} folder, which holds a replaced library file; it is due \
                     for deletion in 6 day(s)"
                ),
            ]
        );
    }

    /// Ruling T32-E11, rule 2: past `updated_unix + retention_days` the `replaced` folder and the job's staging folder
    /// go.
    #[test]
    fn a_discarded_jobs_replaced_folder_goes_once_its_retention_has_passed() {
        let folders = Scratch::new("cleanup-discarded-replaced-old");
        let id = id(1);
        replaced_and_other(&folders, &id);
        let at_limit = pass(&folders, vec![discarded(1)], &FakeShares::new(), TODAY, NOW + 7 * DAY);
        assert!(folders.0.join("staging").join(&id).join(REPLACED_FOLDER).is_dir(), "{at_limit:?}");
        let lines = pass(&folders, vec![discarded(1)], &FakeShares::new(), TODAY, NOW + 7 * DAY + 1);
        assert!(!folders.0.join("staging").join(&id).exists());
        assert_eq!(lines, [format!("cleanup: {id}: deleted its staging folder")]);
    }

    /// Ruling T32-E11, rule 1: an empty `replaced` folder keeps nothing, so the job's staging folder goes whole.
    #[test]
    fn a_discarded_job_with_an_empty_replaced_folder_loses_its_whole_staging_folder() {
        let folders = Scratch::new("cleanup-discarded-replaced-empty");
        let id = id(1);
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        fs::create_dir_all(folders.0.join("staging").join(&id).join(REPLACED_FOLDER)).unwrap();
        let lines = pass(&folders, vec![discarded(1)], &FakeShares::new(), TODAY, NOW);
        assert!(!folders.0.join("staging").join(&id).exists());
        assert_eq!(lines, [format!("cleanup: {id}: deleted its staging folder")]);
    }

    /// Ruling T32-E11, rule 1: a `replaced` that is a link to a folder outside staging keeps nothing: the job's staging
    /// folder goes whole, the link is removed and never followed, and its target's file stays.
    #[cfg(unix)]
    #[test]
    fn a_discarded_job_whose_replaced_is_a_link_loses_its_staging_folder_and_not_the_target() {
        let folders = Scratch::new("cleanup-discarded-replaced-link");
        let id = id(1);
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        let outside = folders.write_path("elsewhere/Film - 1080p.mkv", "not staging's");
        std::os::unix::fs::symlink(outside.parent().unwrap(), folders.0.join("staging").join(&id).join(REPLACED_FOLDER))
            .unwrap();
        let lines = pass(&folders, vec![discarded(1)], &FakeShares::new(), TODAY, NOW);
        assert!(fs::symlink_metadata(folders.0.join("staging").join(&id)).is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"not staging's");
        assert_eq!(lines, [format!("cleanup: {id}: deleted its staging folder")]);
    }

    /// Ruling T32-E11, rule 3: a Filed job past its retention loses its whole staging folder, `replaced` included.
    #[test]
    fn a_filed_job_past_its_retention_loses_its_replaced_folder_too() {
        let folders = Scratch::new("cleanup-filed-replaced");
        let id = id(1);
        replaced_and_other(&folders, &id);
        let lines = pass(&folders, vec![job(1, State::Filed, Some(NOW - 8 * DAY))], &FakeShares::new(), TODAY, NOW);
        assert!(!folders.0.join("staging").join(&id).exists());
        assert_eq!(lines, [format!("cleanup: {id}: deleted its staging folder")]);
    }

    /// Phase 3 design, part 6.8: nothing is deleted under a root whose share does not answer, and each such root
    /// gets its line at the pass's end.
    #[test]
    fn a_discarded_job_under_an_unreached_root_keeps_its_data_and_is_logged() {
        let folders = Scratch::new("cleanup-discarded-unreached");
        let id = id(1);
        let staged = folders.write_path(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        let partial = folders.write_path(&format!("library/.lazymkv-partial/{id}-t00.mkv.partial"), "p");
        let (staging_root, library_root) = (staging(&folders), library(&folders));
        let shares = FakeShares::new();
        shares.set_reach(&staging_root, Reach::Unreachable(UNANSWERED.into()));
        shares.set_reach(&library_root, Reach::Unreachable("cable out".into()));
        let lines = pass_with_library(&folders, vec![discarded(1)], &shares);
        assert_eq!(fs::read(&staged).unwrap(), b"b");
        assert_eq!(fs::read(&partial).unwrap(), b"p");
        assert_eq!(
            lines,
            [
                format!("cleanup: the staging root {staging_root} was not reached: {UNANSWERED}; 1 job(s) skipped"),
                format!("cleanup: the library root {library_root} was not reached: cable out; 1 job(s) skipped"),
            ]
        );
        // The library answers: its partial file goes, and the staging data waits for its own share.
        shares.set_reach(&library_root, Reach::Reachable);
        let lines = pass_with_library(&folders, vec![discarded(1)], &shares);
        assert_eq!(fs::read(&staged).unwrap(), b"b");
        assert!(!partial.exists());
        assert_eq!(
            lines,
            [
                format!("cleanup: {id}: deleted the partial file {id}-t00.mkv.partial"),
                format!("cleanup: the staging root {staging_root} was not reached: {UNANSWERED}; 1 job(s) skipped"),
            ]
        );
    }

    /// The roots a pass may use (phase 3 design, part 6.8; fix round 1): an absent, blank or whitespace root and `/`
    /// are none, for a staging root and for a library root. This checks the guard at a level that deletes nothing, since
    /// a literal `/` cannot be placed inside the scratch folder.
    #[test]
    fn a_blank_or_slash_root_is_no_root_a_pass_may_use() {
        let mut job = discarded(1);
        for root in ["", "  ", "/", " / ", "//"] {
            job.staging_root = Some(root.to_string());
            job.library_roots = vec![root.to_string(), "/srv/media/Movies".to_string()];
            assert_eq!(pass_roots(&job), (None, vec!["/srv/media/Movies"]), "{root:?}");
        }
        job.staging_root = None;
        job.library_roots = vec![];
        assert_eq!(pass_roots(&job), (None, vec![]));
        job.staging_root = Some("/srv/staging".to_string());
        assert_eq!(pass_roots(&job), (Some("/srv/staging"), vec![]));
    }

    /// Fix round 1: a pass never asks or deletes under a blank, whitespace or `/` root, for a discarded job's staging
    /// and library roots, a filed job's staging root past its retention, or a dropped copy's tuning root (T33-R11).
    /// Each such root is set unreachable in the fake, so a missing guard would show as a "was not reached" line and a
    /// reach, never as a deletion: a pass whose share does not answer deletes nothing, so the test cannot act on the
    /// real `/` or the working folder even then.
    #[test]
    fn a_pass_never_uses_a_blank_or_slash_root() {
        let folders = Scratch::new("cleanup-blank-roots");
        let shares = FakeShares::new();
        let roots = ["", "  ", "/"];
        for root in roots {
            shares.set_reach(root, Reach::Unreachable("the guard is missing".into()));
        }
        let mut jobs = Vec::new();
        for (n, root) in (1..).zip(roots) {
            let mut staging = discarded(n);
            staging.staging_root = Some(root.to_string());
            let mut filed = job(n + 10, State::Filed, Some(NOW - 30 * DAY));
            filed.staging_root = Some(root.to_string());
            let mut library = discarded(n + 20);
            library.library_roots = vec![root.to_string()];
            let mut tuning = dropped(n + 30);
            tuning.tuning_root = Some(root.to_string());
            jobs.extend([staging, filed, library, tuning]);
        }
        let lines = RefCell::new(Vec::new());
        let stop = AtomicBool::new(false);
        run_pass(jobs, &folders.0.join("data"), &shares, TODAY, NOW, &stop, &|line| lines.borrow_mut().push(line));
        for root in roots {
            assert_eq!(shares.reaches(root), 0, "{root:?} was asked");
        }
        assert_eq!(lines.into_inner(), Vec::<String>::new());
    }

    /// Ruling T33-R9: a discarded job's put-back landing and the landing's checked-copy partial go with its partial
    /// files, and another job's files of those shapes stay.
    #[test]
    fn a_discarded_jobs_put_back_landing_is_deleted_with_its_partial_files() {
        let folders = Scratch::new("cleanup-put-back-landing");
        let other = id(2);
        let id = id(1);
        let own = ["t00.put-back.partial", "t00.put-back.partial.partial"]
            .map(|end| folders.write_path(&format!("library/.lazymkv-partial/{id}-{end}"), "p"));
        let kept = ["t00.put-back.partial", "t00.put-back.partial.partial"]
            .map(|end| folders.write_path(&format!("library/.lazymkv-partial/{other}-{end}"), "other"));
        let lines = pass_with_library(&folders, vec![discarded(1)], &FakeShares::new());
        for path in &own {
            assert!(!path.exists(), "{}", path.display());
        }
        for path in &kept {
            assert_eq!(fs::read(path).unwrap(), b"other");
        }
        let mut lines = lines;
        lines.sort();
        assert_eq!(
            lines,
            [
                format!("cleanup: {id}: deleted the partial file {id}-t00.put-back.partial"),
                format!("cleanup: {id}: deleted the partial file {id}-t00.put-back.partial.partial"),
            ]
        );
    }

    /// Phase 3 design, part 6.8: only the regular files `<job id>-*.partial` directly inside `.lazymkv-partial`
    /// go. Another job's file (one whose number begins with this job's included), a name without the suffix, a folder,
    /// a file outside the partial folder and a link are left, and no link is followed.
    #[test]
    fn a_partial_file_of_another_job_is_left_alone() {
        let folders = Scratch::new("cleanup-partial-others");
        let other = id(2);
        let id = id(1);
        let own = folders.write_path(&format!("library/.lazymkv-partial/{id}-t00.mkv.partial"), "p");
        let kept = [
            folders.write_path(&format!("library/.lazymkv-partial/{other}-t00.mkv.partial"), "other"),
            folders.write_path(&format!("library/.lazymkv-partial/{:032x}-12-t00.mkv.partial", 1), "twelve"),
            folders.write_path(&format!("library/.lazymkv-partial/{id}-t00.mkv"), "no suffix"),
            folders.write_path(&format!("library/.lazymkv-partial/{id}-t01.mkv.partial/inner.mkv.partial"), "inside"),
            folders.write_path(&format!("library/{id}-t00.mkv.partial"), "outside"),
            folders.write_path(&format!("library/.lazymkv-partial/sub/{id}-t00.mkv.partial"), "deeper"),
        ];
        let film = folders.write_path("elsewhere/film.mkv", "film");
        let elsewhere = folders.0.join("elsewhere");
        // A second library root whose partial folder is a link to a folder holding this job's name.
        let linked = folders.write_path(&format!("target/{id}-t00.mkv.partial"), "linked");
        let second = folders.0.join("second");
        fs::create_dir_all(&second).unwrap();
        #[cfg(unix)]
        {
            let folder = folders.0.join("library/.lazymkv-partial");
            std::os::unix::fs::symlink(&film, folder.join(format!("{id}-link.mkv.partial"))).unwrap();
            std::os::unix::fs::symlink(&elsewhere, folder.join(format!("{id}-dirlink.mkv.partial"))).unwrap();
            std::os::unix::fs::symlink(folders.0.join("target"), second.join(".lazymkv-partial")).unwrap();
        }
        #[cfg(windows)]
        {
            let junction = |link: &Path, target: &Path| {
                let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(link).arg(target)
                    .output().unwrap();
                assert!(made.status.success(), "mklink /J failed");
            };
            // Joined part by part: `mklink` reads a forward slash in the link's path as the start of a switch.
            let folder = folders.0.join("library").join(".lazymkv-partial");
            junction(&folder.join(format!("{id}-dirlink.mkv.partial")), &elsewhere);
            junction(&second.join(".lazymkv-partial"), &folders.0.join("target"));
        }
        let mut job = discarded(1);
        job.library_roots = vec![library(&folders), second.display().to_string()];
        let partials = folders.0.join("library/.lazymkv-partial");
        let lines = pass(&folders, vec![job], &FakeShares::new(), TODAY, NOW);
        assert!(!own.exists());
        for path in &kept {
            assert!(path.is_file(), "{}", path.display());
        }
        assert_eq!(fs::read(&film).unwrap(), b"film");
        assert_eq!(fs::read(&linked).unwrap(), b"linked");
        assert!(fs::symlink_metadata(partials.join(format!("{id}-dirlink.mkv.partial"))).is_ok());
        #[cfg(unix)]
        assert!(fs::symlink_metadata(partials.join(format!("{id}-link.mkv.partial"))).is_ok());
        let linked_folder = second.join(".lazymkv-partial");
        assert_eq!(
            lines,
            [
                format!("cleanup: {id}: deleted the partial file {id}-t00.mkv.partial"),
                format!("cleanup: {id}: {} was left alone: it is not a folder", linked_folder.display()),
            ]
        );
    }

    fn staging(folders: &Scratch) -> String {
        folders.0.join("staging").display().to_string()
    }

    /// `run_pass` over `<scratch>/data`, each job's staging root the scratch `staging` folder; the lines `log` got.
    fn pass(folders: &Scratch, jobs: Vec<CleanupJob>, shares: &FakeShares, today: &str, now: u64) -> Vec<String> {
        fs::create_dir_all(folders.0.join("staging")).unwrap();
        let root = staging(folders);
        let jobs = jobs.into_iter().map(|job| CleanupJob { staging_root: Some(root.clone()), ..job }).collect();
        let lines = RefCell::new(Vec::new());
        let stop = AtomicBool::new(false);
        run_pass(jobs, &folders.0.join("data"), shares, today, now, &stop, &|line| lines.borrow_mut().push(line));
        lines.into_inner()
    }

    fn copy(date: &str) -> String {
        format!(r#"{{"id": 1, "fetched_at": "{date}"}}"#)
    }

    /// Every file under `root`, by path, with its bytes.
    fn listing(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    files.insert(path, bytes);
                }
            }
        }
        files
    }

    fn failed() -> State {
        State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) }
    }

    fn held() -> State {
        State::NeedsReview { held: Held::DispositionGate }
    }

    /// T35-R23: a filed job whose rip was marked for early deletion but is still there (a crash or a failed deletion
    /// left it) loses everything but its `replaced` folder at the next pass, whatever its age, and at every pass until
    /// only that folder is left; nothing is said once nothing is left to delete. A job not marked, a job marked but no
    /// longer Filed and a marked job whose share does not answer keep everything. Its retention's end still deletes the
    /// whole folder.
    #[test]
    fn a_marked_rip_still_there_is_deleted_at_the_next_pass_and_replaced_is_kept() {
        let folders = Scratch::new("cleanup-marked");
        let marked_job = |n: u64, state: State| {
            let mut job = job(n, state, Some(NOW - DAY));
            job.record.rip_deleted_unix = Some(NOW - 60);
            job
        };
        let (one, two, three) = (id(1), id(2), id(3));
        let moved = replaced_and_other(&folders, &one);
        folders.write(&format!("staging/{two}/rip/t00-00800/title_t00.mkv"), "b");
        folders.write(&format!("staging/{three}/rip/t00-00800/title_t00.mkv"), "b");
        let jobs = || vec![marked_job(1, State::Filed), job(2, State::Filed, Some(NOW - DAY)), marked_job(3, held())];
        let lines = pass(&folders, jobs(), &FakeShares::new(), TODAY, NOW);
        let left: Vec<String> = fs::read_dir(folders.0.join("staging").join(&one))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(left, [REPLACED_FOLDER]);
        assert_eq!(fs::read(&moved).unwrap(), b"owner's film");
        assert!(folders.0.join("staging").join(&two).join("rip").is_dir());
        assert!(folders.0.join("staging").join(&three).join("rip").is_dir());
        assert_eq!(lines, [format!("cleanup: {one}: deleted its staging folder but its {REPLACED_FOLDER} folder")]);
        // Something put back is deleted at the next pass; a pass that finds only `replaced` says nothing.
        folders.write(&format!("staging/{one}/rip/t00-00800/title_t00.mkv"), "b");
        let lines = pass(&folders, jobs(), &FakeShares::new(), TODAY, NOW + 1);
        assert_eq!(lines, [format!("cleanup: {one}: deleted its staging folder but its {REPLACED_FOLDER} folder")]);
        assert!(pass(&folders, jobs(), &FakeShares::new(), TODAY, NOW + 2).is_empty());
        assert_eq!(fs::read(&moved).unwrap(), b"owner's film");
        // A share that does not answer: nothing is deleted.
        folders.write(&format!("staging/{one}/rip/t00-00800/title_t00.mkv"), "b");
        let shares = FakeShares::new();
        shares.set_reach(&staging(&folders), Reach::Unreachable(UNANSWERED.to_string()));
        pass(&folders, jobs(), &shares, TODAY, NOW + 3);
        assert!(folders.0.join("staging").join(&one).join("rip").is_dir());
        // Once the retention has ended, the whole folder goes, `replaced` with it, as for any filed job.
        let lines = pass(&folders, jobs(), &FakeShares::new(), TODAY, NOW + 30 * DAY);
        assert!(!folders.0.join("staging").join(&one).exists());
        assert!(lines.contains(&format!("cleanup: {one}: deleted its staging folder")), "{lines:?}");
    }

    /// Phase 3 pull request 6, Task 12: the deletion of a copied job's rip (a discard's, an early deletion's) takes the
    /// whole copy and every extraction with it, and keeps only `replaced`.
    #[test]
    fn the_rip_deletion_of_a_copied_job_takes_the_copy_and_the_extractions() {
        let folders = Scratch::new("cleanup-copy-deletion");
        let root = staging(&folders);
        let job = folders.0.join("staging").join(id(1));
        folders.write(&format!("staging/{}/backup/BDMV/STREAM/00001.m2ts", id(1)), "a");
        folders.write(&format!("staging/{}/extract/t00-00800/title_t00.mkv", id(1)), "b");
        folders.write(&format!("staging/{}/rip/t01-00801/title_t01.mkv", id(1)), "c");
        folders.write(&format!("staging/{}/{REPLACED_FOLDER}/old.mkv", id(1)), "d");
        delete_rip_but_replaced(&root, &id(1)).unwrap();
        let left: Vec<_> = fs::read_dir(&job).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(left, vec![std::ffi::OsString::from(REPLACED_FOLDER)]);
        assert!(job.join(REPLACED_FOLDER).join("old.mkv").is_file());
    }

    /// T35-E12: the one deletion of a rip but its `replaced` folder deletes nothing and says why when the job's staging
    /// folder is a file or a link; a folder that is not there is nothing to delete.
    #[test]
    fn the_rip_deletion_follows_no_link_and_needs_a_folder() {
        let folders = Scratch::new("cleanup-rip-deletion");
        let root = staging(&folders);
        let file = folders.write_path(&format!("staging/{}", id(1)), "not a folder");
        // The text names the path as the code joins it, so the separator is the system's own.
        let shown = Path::new(&root).join(id(1));
        let refused = delete_rip_but_replaced(&root, &id(1)).unwrap_err();
        assert_eq!(refused.to_string(), format!("{} is not a folder", shown.display()));
        assert_eq!(fs::read(&file).unwrap(), b"not a folder");
        assert!(delete_rip_but_replaced(&root, &id(2)).is_ok());
        #[cfg(unix)]
        {
            let outside = folders.write_path("outside/keep.mkv", "keep");
            std::os::unix::fs::symlink(outside.parent().unwrap(), folders.0.join("staging").join(id(3))).unwrap();
            assert!(delete_rip_but_replaced(&root, &id(3)).is_err());
            assert_eq!(fs::read(&outside).unwrap(), b"keep");
        }
    }

    /// Fix round 1 of Task 13 (I2): the rip deletion removes a link, never what it points to. A job's staging folder
    /// that is itself a link to a folder outside the staging root is refused and left, the link included; a link
    /// nested in the rip's folder is removed; a link named `replaced` is kept as `replaced` is. In each case the
    /// outside folder and its file are whole. Unix only: a link to a folder needs no rights there, while on Windows a
    /// symbolic link needs a privilege the test cannot count on (the junction case is in
    /// `the_cleanup_never_follows_a_link_out_of_a_staging_folder`).
    #[cfg(unix)]
    #[test]
    fn the_rip_deletion_removes_links_and_never_walks_them() {
        use std::os::unix::fs::symlink;
        let folders = Scratch::new("cleanup-rip-links");
        let root = staging(&folders);
        let outside_file = folders.write_path("outside/keep/film.mkv", "keep");
        let outside = outside_file.parent().unwrap().to_path_buf();
        let whole = || {
            assert_eq!(fs::read(&outside_file).unwrap(), b"keep");
            assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
        };
        fs::create_dir_all(folders.0.join("staging")).unwrap();
        let top = folders.0.join("staging").join(id(1));
        symlink(&outside, &top).unwrap();
        let refused = delete_rip_but_replaced(&root, &id(1)).unwrap_err();
        assert_eq!(refused.to_string(), format!("{} is not a folder", top.display()));
        assert!(fs::symlink_metadata(&top).unwrap().file_type().is_symlink());
        whole();
        folders.write(&format!("staging/{}/rip/t00-00800/title_t00.mkv", id(2)), "rip");
        let nested = folders.0.join("staging").join(id(2)).join("rip").join("t00-00800").join("link");
        symlink(&outside, &nested).unwrap();
        let replaced = folders.0.join("staging").join(id(2)).join(REPLACED_FOLDER);
        symlink(&outside, &replaced).unwrap();
        delete_rip_but_replaced(&root, &id(2)).unwrap();
        assert!(fs::symlink_metadata(&nested).is_err(), "the nested link is removed");
        assert!(!folders.0.join("staging").join(id(2)).join("rip").exists());
        assert!(fs::symlink_metadata(&replaced).unwrap().file_type().is_symlink(), "a link named replaced is kept");
        whole();
    }

    /// C2 (owner item 22's interim ended; R5-code-51, R5-code-52): only a pending dataset copy holds the staging data, and
    /// the note, which stays after the copy lands, holds nothing (T5-R14).
    #[test]
    fn retention_is_due_only_for_a_filed_job_older_than_its_days_without_a_pending_copy() {
        let mut filed = job(1, State::Filed, Some(NOW - 7 * DAY - 1));
        assert!(retention_due(&filed, NOW));
        filed.record.filed_unix = Some(NOW - 7 * DAY);
        assert!(!retention_due(&filed, NOW), "exactly its retention is not older");
        filed.record.filed_unix = Some(NOW - 7 * DAY - 1);
        filed.record.tuning_copy = Some(TuningCopy::Pending);
        assert!(!retention_due(&filed, NOW), "a pending copy holds the staging data");
        filed.record.tuning_copy = Some(TuningCopy::Done);
        filed.record.notes.push(Noted { note: Note::TuningEvidencePending, stream: None, detail: String::new() });
        assert!(retention_due(&filed, NOW), "the note stays after the copy lands and holds nothing");
        for state in [held(), failed(), State::Ripping] {
            assert!(!retention_due(&job(2, state, Some(NOW - 30 * DAY)), NOW));
        }
        assert!(!retention_due(&job(3, State::Filed, None), NOW));
    }

    #[test]
    fn a_filed_job_past_retention_has_its_staging_folder_deleted() {
        let folders = Scratch::new("cleanup-retention");
        let id = id(1);
        let state = folders.write_path(&format!("data/jobs/{id}/state.json"), "x");
        let tmdb = folders.write_path(&format!("data/jobs/{id}/tmdb.json"), copy("2026-10-01"));
        folders.write(&format!("staging/{id}/tuning/a.txt"), "a");
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        let lines = pass(&folders, vec![job(1, State::Filed, Some(NOW - 7 * DAY - 1))], &FakeShares::new(), TODAY, NOW);
        assert!(!folders.0.join("staging").join(&id).exists());
        assert!(folders.0.join("staging").is_dir());
        assert_eq!(fs::read(&state).unwrap(), b"x");
        assert_eq!(fs::read(&tmdb).unwrap(), copy("2026-10-01").as_bytes());
        assert_eq!(lines, [format!("cleanup: {id}: deleted its staging folder")]);
    }

    #[test]
    fn a_filed_job_at_exactly_its_retention_keeps_its_staging_folder() {
        let folders = Scratch::new("cleanup-exact");
        let id = id(1);
        folders.write(&format!("data/jobs/{id}/state.json"), "x");
        folders.write(&format!("data/jobs/{id}/tmdb.json"), copy("2026-10-01"));
        folders.write(&format!("staging/{id}/tuning/a.txt"), "a");
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        let lines = pass(&folders, vec![job(1, State::Filed, Some(NOW - 7 * DAY))], &FakeShares::new(), TODAY, NOW);
        assert!(folders.0.join("staging").join(&id).join("rip/t00/b.mkv").is_file());
        assert!(folders.0.join("staging").join(&id).join("tuning/a.txt").is_file());
        assert_eq!(lines, Vec::<String>::new());
    }

    /// Ruling T33-R11: nothing under `tuning_root` is deleted for a job whose copy is not dropped, whether the job is
    /// filed past its retention or discarded, and its `recordings` folder is never deleted.
    #[test]
    fn the_cleanup_never_touches_tuning_root() {
        let folders = Scratch::new("cleanup-tuning");
        let id = id(1);
        let kept = folders.write_path(&format!("tuning/recordings/{id}/tmdb.json"), copy("2019-01-01"));
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        pass(&folders, vec![job(1, State::Filed, Some(NOW - 7 * DAY - 1))], &FakeShares::new(), TODAY, NOW);
        assert_eq!(fs::read(&kept).unwrap(), copy("2019-01-01").as_bytes());
        let mut jobs = Vec::new();
        for (n, landed) in (2..).zip([None, Some(TuningCopy::Done), Some(TuningCopy::Pending)]) {
            let mut filed = job(n, State::Filed, Some(NOW - 30 * DAY));
            filed.record.tuning_copy = landed;
            let mut gone = discarded(n + 10);
            gone.record.tuning_copy = landed.filter(|landed| *landed != TuningCopy::Pending);
            jobs.extend([filed, gone]);
        }
        for job in &jobs {
            folders.write(&format!("tuning/dataset/{}/t00-00800/a.txt", job.id), "t");
            folders.write(&format!("tuning/recordings/{}/state.json", job.id), "r");
        }
        let before = listing(&folders.0.join("tuning"));
        pass(&folders, with_tuning(&folders, jobs), &FakeShares::new(), TODAY, NOW);
        assert_eq!(listing(&folders.0.join("tuning")), before);
    }

    fn tuning(folders: &Scratch) -> String {
        folders.0.join("tuning").display().to_string()
    }

    /// `jobs` with each one's tuning root the scratch `tuning` folder (ruling T33-R11).
    fn with_tuning(folders: &Scratch, jobs: Vec<CleanupJob>) -> Vec<CleanupJob> {
        let root = tuning(folders);
        jobs.into_iter().map(|job| CleanupJob { tuning_root: Some(root.clone()), ..job }).collect()
    }

    /// A Discarded job whose dataset copy the discard dropped (ruling T33-R11).
    fn dropped(n: u64) -> CleanupJob {
        let mut job = discarded(n);
        job.record.tuning_copy = Some(TuningCopy::Dropped);
        job
    }

    /// Ruling T33-R11: a discarded job whose copy was dropped loses `<tuning_root>/dataset/<id>`, and nothing else
    /// under `tuning_root` goes: its `recordings` folder and another job's dataset stay.
    #[test]
    fn a_dropped_copys_dataset_is_deleted_for_a_discarded_job() {
        let folders = Scratch::new("cleanup-dropped-dataset");
        let other = id(2);
        let id = id(1);
        folders.write(&format!("tuning/dataset/{id}/t00-00800/audio-proxy.mka"), "mka");
        folders.write(&format!("tuning/dataset/{id}/t00-00800/evidence.mks"), "e");
        let recording = folders.write_path(&format!("tuning/recordings/{id}/state.json"), "r");
        let others = folders.write_path(&format!("tuning/dataset/{other}/t00-00800/audio-proxy.mka"), "other");
        let loose = folders.write_path("tuning/dataset/notes.txt", "n");
        let lines = pass(&folders, with_tuning(&folders, vec![dropped(1)]), &FakeShares::new(), TODAY, NOW);
        assert!(!folders.0.join("tuning/dataset").join(&id).exists());
        assert!(folders.0.join("tuning/dataset").is_dir(), "the dataset folder itself stays");
        assert_eq!(fs::read(&recording).unwrap(), b"r");
        assert_eq!(fs::read(&others).unwrap(), b"other");
        assert_eq!(fs::read(&loose).unwrap(), b"n");
        assert_eq!(lines, [format!("cleanup: {id}: deleted its dataset copy, which was dropped by the discard")]);
        // A later pass finds nothing left and says nothing.
        let lines = pass(&folders, with_tuning(&folders, vec![dropped(1)]), &FakeShares::new(), TODAY, NOW);
        assert_eq!(lines, Vec::<String>::new());
    }

    /// Ruling T33-R11: a copy that landed before the discard stays in the dataset.
    #[test]
    fn a_discarded_job_whose_copy_landed_keeps_its_dataset() {
        let folders = Scratch::new("cleanup-landed-dataset");
        let id = id(1);
        let landed = folders.write_path(&format!("tuning/dataset/{id}/t00-00800/audio-proxy.mka"), "mka");
        let mut job = discarded(1);
        job.record.tuning_copy = Some(TuningCopy::Done);
        let lines = pass(&folders, with_tuning(&folders, vec![job]), &FakeShares::new(), TODAY, NOW);
        assert_eq!(fs::read(&landed).unwrap(), b"mka");
        assert_eq!(lines, Vec::<String>::new());
    }

    /// Ruling T33-R11: only a discard removes a dataset. A filed job past its retention keeps it, whatever its copy.
    #[test]
    fn a_filed_job_past_retention_keeps_its_dataset() {
        let folders = Scratch::new("cleanup-filed-dataset");
        let mut jobs = Vec::new();
        for (n, landed) in (1..).zip([None, Some(TuningCopy::Done), Some(TuningCopy::Dropped)]) {
            let mut filed = job(n, State::Filed, Some(NOW - 30 * DAY));
            filed.record.tuning_copy = landed;
            folders.write(&format!("tuning/dataset/{}/t00-00800/a.txt", filed.id), "t");
            folders.write(&format!("staging/{}/rip/t00/b.mkv", filed.id), "b");
            jobs.push(filed);
        }
        let ids: Vec<String> = jobs.iter().map(|job| job.id.clone()).collect();
        let lines = pass(&folders, with_tuning(&folders, jobs), &FakeShares::new(), TODAY, NOW);
        for id in &ids {
            assert_eq!(fs::read(folders.0.join(format!("tuning/dataset/{id}/t00-00800/a.txt"))).unwrap(), b"t");
            assert!(!folders.0.join("staging").join(id).exists(), "{id}");
        }
        let expected: Vec<String> = ids.iter().map(|id| format!("cleanup: {id}: deleted its staging folder")).collect();
        assert_eq!(lines, expected);
    }

    /// Ruling T33-R11: nothing is deleted under a tuning root whose share does not answer; the root gets its line at
    /// the pass's end, and a later pass that reaches it deletes the dataset.
    #[test]
    fn an_unreached_tuning_root_keeps_the_dataset_and_is_logged() {
        let folders = Scratch::new("cleanup-unreached-tuning");
        let id = id(1);
        let copied = folders.write_path(&format!("tuning/dataset/{id}/t00-00800/audio-proxy.mka"), "mka");
        let root = tuning(&folders);
        let shares = FakeShares::new();
        shares.set_reach(&root, Reach::Unreachable(UNANSWERED.into()));
        let lines = pass(&folders, with_tuning(&folders, vec![dropped(1)]), &shares, TODAY, NOW);
        assert_eq!(fs::read(&copied).unwrap(), b"mka");
        assert_eq!(lines, [format!("cleanup: the tuning root {root} was not reached: {UNANSWERED}; 1 job(s) skipped")]);
        shares.set_reach(&root, Reach::Reachable);
        let lines = pass(&folders, with_tuning(&folders, vec![dropped(1)]), &shares, TODAY, NOW);
        assert!(!folders.0.join("tuning/dataset").join(&id).exists());
        assert_eq!(lines, [format!("cleanup: {id}: deleted its dataset copy, which was dropped by the discard")]);
    }

    /// Ruling T33-R11, as the staging folder: a dataset folder that is a link to a folder elsewhere is removed as a
    /// link, and its target's file stays.
    #[test]
    fn a_dataset_folder_that_is_a_link_is_removed_and_not_followed() {
        let folders = Scratch::new("cleanup-dataset-link");
        let other = id(2);
        let id = id(1);
        let outside = folders.write_path("elsewhere/t00-00800/audio-proxy.mka", "not the dataset's");
        let elsewhere = folders.0.join("elsewhere");
        let dataset = folders.0.join("tuning").join("dataset");
        fs::create_dir_all(&dataset).unwrap();
        // A link inside the folder too, for a dataset folder that is a real one.
        let inner = dataset.join(&other).join("t00-00800");
        fs::create_dir_all(&inner).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&elsewhere, dataset.join(&id)).unwrap();
            std::os::unix::fs::symlink(&elsewhere, inner.join("link")).unwrap();
        }
        #[cfg(windows)]
        {
            let junction = |link: &Path, target: &Path| {
                let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(link).arg(target)
                    .output().unwrap();
                assert!(made.status.success(), "mklink /J failed");
            };
            junction(&dataset.join(&id), &elsewhere);
            junction(&inner.join("link"), &elsewhere);
        }
        let jobs = with_tuning(&folders, vec![dropped(1), dropped(2)]);
        let lines = pass(&folders, jobs, &FakeShares::new(), TODAY, NOW);
        assert!(fs::symlink_metadata(dataset.join(&id)).is_err());
        assert!(fs::symlink_metadata(dataset.join(&other)).is_err());
        assert_eq!(fs::read(&outside).unwrap(), b"not the dataset's");
        assert_eq!(
            lines,
            [
                format!("cleanup: {id}: deleted its dataset copy, which was dropped by the discard"),
                format!("cleanup: {other}: deleted its dataset copy, which was dropped by the discard"),
            ]
        );
    }

    /// C2, R1-evidence-35: pull request 4's real job (filed with the setting on, before step 10a existed) has no staged
    /// tuning folder and nothing pending, so it goes once its 7 days have passed.
    #[test]
    fn a_filed_job_with_no_staged_tuning_folder_is_cleaned_once_its_days_pass() {
        let folders = Scratch::new("cleanup-no-tuning");
        let id = id(1);
        folders.write(&format!("staging/{id}/rip/t00-00800/title_t00.mkv"), "b");
        let lines = pass(&folders, vec![job(1, State::Filed, Some(NOW - 7 * DAY - 1))], &FakeShares::new(), TODAY, NOW);
        assert!(!folders.0.join("staging").join(&id).exists());
        assert_eq!(lines, [format!("cleanup: {id}: deleted its staging folder")]);
    }

    #[test]
    fn a_pending_copy_holds_the_staging_data() {
        let folders = Scratch::new("cleanup-pending");
        let id = id(1);
        let proxy = folders.write_path(&format!("staging/{id}/tuning/t00-00800/audio-proxy.mka"), "mka");
        folders.write(&format!("staging/{id}/rip/t00-00800/title_t00.mkv"), "b");
        let mut pending = job(1, State::Filed, Some(NOW - 30 * DAY));
        pending.record.tuning_copy = Some(TuningCopy::Pending);
        let lines = pass(&folders, vec![pending], &FakeShares::new(), TODAY, NOW);
        assert_eq!(fs::read(&proxy).unwrap(), b"mka");
        assert_eq!(lines, Vec::<String>::new());
    }

    /// R1-evidence-37: a job run with the setting off has a staged folder but no copy to make.
    #[test]
    fn a_setting_off_job_has_nothing_pending() {
        let folders = Scratch::new("cleanup-setting-off");
        let id = id(1);
        folders.write(&format!("staging/{id}/tuning/t00-00800/streamhash.txt"), "md5");
        folders.write(&format!("staging/{id}/tuning/t00-00800/subs-ocr/summary.json"), "{}");
        let lines = pass(&folders, vec![job(1, State::Filed, Some(NOW - 7 * DAY - 1))], &FakeShares::new(), TODAY, NOW);
        assert!(!folders.0.join("staging").join(&id).exists());
        assert_eq!(lines, [format!("cleanup: {id}: deleted its staging folder")]);
    }

    #[test]
    fn the_cleanup_deletes_tmdb_copies_older_than_six_months_in_every_job_whatever_its_state() {
        let folders = Scratch::new("cleanup-copies");
        let awaiting = State::AwaitingLookup { return_to: Box::new(State::Ejected { after_copy: false }) };
        let jobs =
            vec![job(1, held(), None), job(2, failed(), None), job(3, State::Filed, Some(NOW)), job(4, awaiting, None)];
        for job in &jobs {
            folders.write(&format!("data/jobs/{}/tmdb.json", job.id), copy("2026-04-22"));
            folders.write(&format!("data/jobs/{}/tmdb-record.json", job.id), copy("2026-04-23"));
            folders.write(&format!("data/jobs/{}/tmdb-search.json", job.id), copy("2026-10-01"));
        }
        let ids: Vec<String> = jobs.iter().map(|job| job.id.clone()).collect();
        let lines = pass(&folders, jobs, &FakeShares::new(), TODAY, NOW);
        for id in &ids {
            let dir = folders.0.join("data/jobs").join(id);
            assert!(!dir.join("tmdb.json").exists(), "{id}");
            assert_eq!(fs::read(dir.join("tmdb-record.json")).unwrap(), copy("2026-04-23").as_bytes());
            assert_eq!(fs::read(dir.join("tmdb-search.json")).unwrap(), copy("2026-10-01").as_bytes());
        }
        let expected: Vec<String> =
            ids.iter().map(|id| format!("cleanup: {id}: deleted tmdb.json (fetched_at 2026-04-22)")).collect();
        assert_eq!(lines, expected);
    }

    #[test]
    fn a_clock_years_ahead_deletes_only_tmdb_copies() {
        let folders = Scratch::new("cleanup-years");
        let mut kept = job(1, State::Filed, Some(NOW));
        kept.record.tuning_copy = Some(TuningCopy::Pending);
        let jobs = vec![kept, job(2, held(), None), job(3, failed(), None), job(4, State::Ripping, None)];
        for job in &jobs {
            let id = &job.id;
            for file in ["state.json", "job.log", "remembered.json", "t00-00800/decide.json"] {
                folders.write(&format!("data/jobs/{id}/{file}"), format!("{id} {file}"));
            }
            for file in TMDB_COPIES {
                folders.write(&format!("data/jobs/{id}/{file}"), copy("2026-10-01"));
            }
            folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        }
        let ids: Vec<String> = jobs.iter().map(|job| job.id.clone()).collect();
        let is_copy = |path: &PathBuf| TMDB_COPIES.iter().any(|file| path.file_name().unwrap() == *file);
        let mut before = listing(&folders.0);
        before.retain(|path, _| !is_copy(path));
        let lines = pass(&folders, jobs, &FakeShares::new(), "2031-10-23", NOW + 5 * 365 * DAY);
        let after = listing(&folders.0);
        assert!(!after.keys().any(is_copy), "{:?}", after.keys());
        assert_eq!(after, before);
        for id in &ids {
            assert!(folders.0.join("staging").join(id).is_dir(), "{id}");
        }
        assert_eq!(lines.len(), 12, "{lines:?}");
    }

    #[test]
    fn the_cleanup_never_deletes_a_folder_not_shaped_like_a_job_id() {
        let folders = Scratch::new("cleanup-shape");
        let mut dots = job(1, State::Filed, Some(NOW - 30 * DAY));
        dots.id = "..".to_string();
        let mut upper = job(1, State::Filed, Some(NOW - 30 * DAY));
        // An upper-case hex digit is not a job ID (id(1) holds no hex letter, so it is upper-cased from 0xab).
        upper.id = id(0xab).to_ascii_uppercase();
        let outside = folders.write_path("data/tmdb.json", copy("2019-01-01"));
        let other = folders.write_path("staging/other/x", "x");
        let lines = pass(&folders, vec![dots, upper], &FakeShares::new(), TODAY, NOW);
        assert_eq!(fs::read(&outside).unwrap(), copy("2019-01-01").as_bytes());
        assert_eq!(fs::read(&other).unwrap(), b"x");
        assert!(folders.0.join("staging").is_dir());
        assert_eq!(
            lines,
            [
                "cleanup: ..: left alone: the name is not shaped like a job ID".to_string(),
                format!("cleanup: {}: left alone: the name is not shaped like a job ID", id(0xab).to_ascii_uppercase()),
            ]
        );
    }

    #[test]
    fn the_cleanup_never_follows_a_link_out_of_a_staging_folder() {
        let folders = Scratch::new("cleanup-link");
        let id = id(1);
        let film = folders.write_path("library/film.mkv", "film");
        let library = folders.0.join("library");
        let rip = folders.0.join("staging").join(&id).join("rip");
        fs::create_dir_all(&rip).unwrap();
        let link = rip.join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&library, &link).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(&link).arg(&library)
                .output().unwrap();
            assert!(made.status.success(), "mklink /J failed");
        }
        pass(&folders, vec![job(1, State::Filed, Some(NOW - 7 * DAY - 1))], &FakeShares::new(), TODAY, NOW);
        assert!(!folders.0.join("staging").join(&id).exists());
        assert_eq!(fs::read(&film).unwrap(), b"film");
    }

    #[test]
    fn a_copy_without_a_readable_fetched_at_is_left_for_the_refetch() {
        let folders = Scratch::new("cleanup-unreadable");
        let id = id(1);
        let tmdb = folders.write_path(&format!("data/jobs/{id}/tmdb.json"), r#"{"id": 1}"#);
        let record = folders.write_path(
            &format!("data/jobs/{id}/tmdb-record.json"),
            r#"{"id": 1, "fetched_at": "2026-13-45"}"#,
        );
        let lines = pass(&folders, vec![job(1, held(), None)], &FakeShares::new(), TODAY, NOW);
        assert_eq!(fs::read(&tmdb).unwrap(), br#"{"id": 1}"#);
        assert_eq!(fs::read(&record).unwrap(), br#"{"id": 1, "fetched_at": "2026-13-45"}"#);
        assert_eq!(lines, Vec::<String>::new());
    }

    #[test]
    fn an_unreached_staging_root_deletes_nothing_and_says_so() {
        let folders = Scratch::new("cleanup-unreached");
        let id = id(1);
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        let shares = FakeShares::new();
        shares.set_reach(&staging(&folders), Reach::Unreachable("the share did not answer".into()));
        let lines = pass(&folders, vec![job(1, State::Filed, Some(NOW - 7 * DAY - 1))], &shares, TODAY, NOW);
        assert!(folders.0.join("staging").join(&id).join("rip/t00/b.mkv").is_file());
        let root = staging(&folders);
        assert_eq!(
            lines,
            [format!("cleanup: the staging root {root} was not reached: the share did not answer; 1 job(s) skipped")]
        );
    }

    #[test]
    fn two_filed_jobs_under_one_unreached_staging_root_reach_it_once_and_log_one_line() {
        let folders = Scratch::new("cleanup-unreached-once");
        let (first, second) = (id(1), id(2));
        folders.write(&format!("staging/{first}/rip/t00/b.mkv"), "b");
        folders.write(&format!("staging/{second}/rip/t00/b.mkv"), "b");
        let root = staging(&folders);
        let shares = FakeShares::new();
        shares.set_reach(&root, Reach::Unreachable("the share did not answer".into()));
        let filed = Some(NOW - 7 * DAY - 1);
        let lines = pass(&folders, vec![job(1, State::Filed, filed), job(2, State::Filed, filed)], &shares, TODAY, NOW);
        assert_eq!(shares.reaches(&root), 1);
        assert!(folders.0.join("staging").join(&first).join("rip/t00/b.mkv").is_file());
        assert!(folders.0.join("staging").join(&second).join("rip/t00/b.mkv").is_file());
        assert_eq!(
            lines,
            [format!("cleanup: the staging root {root} was not reached: the share did not answer; 2 job(s) skipped")]
        );
    }

    #[test]
    fn a_pass_whose_stop_flag_is_raised_after_its_first_job_reaches_no_further_share() {
        let folders = Scratch::new("cleanup-stop");
        let (first, second) = (id(1), id(2));
        folders.write(&format!("staging/{first}/rip/t00/b.mkv"), "b");
        folders.write(&format!("other-staging/{second}/rip/t00/b.mkv"), "b");
        let root = staging(&folders);
        let other = folders.0.join("other-staging").display().to_string();
        let filed = Some(NOW - 7 * DAY - 1);
        let jobs = vec![
            CleanupJob { staging_root: Some(root.clone()), ..job(1, State::Filed, filed) },
            CleanupJob { staging_root: Some(other.clone()), ..job(2, State::Filed, filed) },
        ];
        let shares = FakeShares::new();
        let stop = AtomicBool::new(false);
        let lines = RefCell::new(Vec::new());
        // The engine stops while the first job's line is written.
        run_pass(jobs, &folders.0.join("data"), &shares, TODAY, NOW, &stop, &|line| {
            stop.store(true, Ordering::SeqCst);
            lines.borrow_mut().push(line);
        });
        assert_eq!((shares.reaches(&root), shares.reaches(&other)), (1, 0));
        assert!(!folders.0.join("staging").join(&first).exists());
        assert!(folders.0.join("other-staging").join(&second).join("rip/t00/b.mkv").is_file());
        assert_eq!(lines.into_inner(), [format!("cleanup: {first}: deleted its staging folder")]);
    }

    #[test]
    fn a_pass_holds_no_book_while_it_reaches_the_staging_share() {
        let folders = Scratch::new("cleanup-book-free");
        let id = id(1);
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        let shares = FakeShares::new();
        let gate = shares.stall(&staging(&folders));
        let job = job(1, State::Filed, Some(NOW - 7 * DAY - 1));
        let book = Arc::clone(&job.lookups);
        std::thread::scope(|scope| {
            let passing = scope.spawn(|| pass(&folders, vec![job], &shares, TODAY, NOW));
            let waited = gate.wait_for_caller(Duration::from_secs(10));
            // The owner takes the book blocking; the pass must not hold it while the share is asked.
            let free = book.try_lock().is_ok();
            gate.release();
            let lines = passing.join().unwrap();
            assert!(waited, "the pass never reached the staging share");
            assert!(free, "the pass held the job's book across the share's reach");
            assert_eq!(lines, [format!("cleanup: {id}: deleted its staging folder")]);
        });
    }

    #[test]
    fn a_job_whose_book_a_round_holds_is_skipped_this_pass() {
        let folders = Scratch::new("cleanup-held-book");
        let id = id(1);
        let tmdb = folders.write_path(&format!("data/jobs/{id}/tmdb.json"), copy("2019-01-01"));
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        let job = job(1, State::Filed, Some(NOW - 7 * DAY - 1));
        let book = Arc::clone(&job.lookups);
        let round = book.lock().unwrap();
        let lines = pass(&folders, vec![job], &FakeShares::new(), TODAY, NOW);
        drop(round);
        assert_eq!(fs::read(&tmdb).unwrap(), copy("2019-01-01").as_bytes());
        assert!(folders.0.join("staging").join(&id).join("rip/t00/b.mkv").is_file());
        assert_eq!(lines, Vec::<String>::new());
    }

    #[test]
    fn a_pass_returns_the_ids_of_the_jobs_whose_tmdb_copies_it_deleted() {
        let folders = Scratch::new("cleanup-deleted-ids");
        let (first, second, third) = (id(1), id(2), id(3));
        folders.write(&format!("data/jobs/{first}/tmdb.json"), copy("2026-04-22"));
        folders.write(&format!("data/jobs/{first}/tmdb-search.json"), copy("2026-04-01"));
        folders.write(&format!("data/jobs/{second}/tmdb.json"), copy("2026-10-01"));
        folders.write(&format!("data/jobs/{third}/tmdb-record.json"), copy("2026-01-01"));
        let jobs = vec![job(1, held(), None), job(2, held(), None), job(3, failed(), None)];
        let stop = AtomicBool::new(false);
        let deleted = run_pass(jobs, &folders.0.join("data"), &FakeShares::new(), TODAY, NOW, &stop, &|_| {});
        assert_eq!(deleted.refreshed, [first, third], "each job once, in the pass's order");
    }

    /// `run_pass` over `<scratch>/data`, each job's staging root the scratch `staging` folder and its library root the
    /// scratch `library` folder, unless the job was handed `without_roots`; the lines `log` got and the pass's end.
    fn pass_end(folders: &Scratch, jobs: Vec<CleanupJob>, shares: &FakeShares) -> (Vec<String>, PassDone) {
        fs::create_dir_all(folders.0.join("staging")).unwrap();
        let (staging_root, library_root) = (staging(folders), library(folders));
        let rooted = |job: CleanupJob| CleanupJob {
            staging_root: Some(staging_root.clone()),
            library_roots: vec![library_root.clone()],
            ..job
        };
        let jobs = jobs.into_iter().map(rooted).collect();
        let lines = RefCell::new(Vec::new());
        let stop = AtomicBool::new(false);
        let data = folders.0.join("data");
        let end = run_pass(jobs, &data, shares, TODAY, NOW, &stop, &|line| lines.borrow_mut().push(line));
        (lines.into_inner(), end)
    }

    /// T35-E32: a pass names a marked job whose folder already holds no more than `replaced` (a folder not there, an
    /// empty one, one with only `replaced`) and one whose rip it deleted. It names none that is not marked, that is no
    /// longer Filed, whose root was not reached, whose staging folder is a file, or whose deletion failed. A marked
    /// job past its retention is named once the whole folder is gone.
    #[test]
    fn a_pass_names_the_marked_jobs_whose_rip_is_gone() {
        let folders = Scratch::new("cleanup-rip-gone");
        let marked = |n: u64, state: State| {
            let mut job = job(n, state, Some(NOW - DAY));
            job.record.rip_deleted_unix = Some(NOW - 60);
            job
        };
        let (a, b, c, d, e, f) = (id(1), id(2), id(3), id(4), id(5), id(6));
        folders.write(&format!("staging/{a}/rip/t00-00800/title_t00.mkv"), "rip");
        fs::create_dir_all(folders.0.join("staging").join(&b).join(REPLACED_FOLDER)).unwrap();
        folders.write(&format!("staging/{d}/rip/t00-00800/title_t00.mkv"), "rip");
        folders.write(&format!("staging/{e}/rip/t00-00800/title_t00.mkv"), "rip");
        folders.write(&format!("staging/{f}"), "not a folder");
        let jobs = vec![
            marked(1, State::Filed),
            marked(2, State::Filed),
            marked(3, State::Filed),
            job(4, State::Filed, Some(NOW - DAY)),
            marked(5, held()),
            marked(6, State::Filed),
        ];
        let (_, end) = pass_end(&folders, jobs, &FakeShares::new());
        assert_eq!(end.rip_gone, [a.clone(), b.clone(), c.clone()]);
        assert!(!folders.0.join("staging").join(&a).join("rip").exists());
        assert!(folders.0.join("staging").join(&d).join("rip").is_dir());
        assert!(folders.0.join("staging").join(&e).join("rip").is_dir());
        // A root that did not answer names nothing.
        let shares = FakeShares::new();
        shares.set_reach(&staging(&folders), Reach::Unreachable(UNANSWERED.to_string()));
        let (_, end) = pass_end(&folders, vec![marked(1, State::Filed)], &shares);
        assert!(end.rip_gone.is_empty(), "{:?}", end.rip_gone);
        // A job past its retention is named once the whole folder is gone.
        let mut old = marked(4, State::Filed);
        old.record.filed_unix = Some(NOW - 30 * DAY);
        let (_, end) = pass_end(&folders, vec![old], &FakeShares::new());
        assert_eq!(end.rip_gone, [d.clone()]);
        assert!(!folders.0.join("staging").join(&d).exists());
    }

    /// T35-E32: a deletion that failed names nothing. The failure is forced by a job folder that cannot be changed,
    /// which only a unix system gives (a Windows folder has no such mode), so the test is unix only; and it skips
    /// itself, leaving nothing behind, for a user that can write there anyway (root), where the failure cannot be
    /// shown.
    #[cfg(unix)]
    #[test]
    fn a_pass_names_no_marked_job_whose_deletion_failed() {
        use std::os::unix::fs::PermissionsExt;
        let folders = Scratch::new("cleanup-rip-not-gone");
        let a = id(1);
        folders.write(&format!("staging/{a}/rip/t00-00800/title_t00.mkv"), "rip");
        let folder = folders.0.join("staging").join(&a);
        /// Gives the folder its normal mode back when it goes out of scope, a panic included.
        struct Restore<'a>(&'a Path);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                let _ = fs::set_permissions(self.0, fs::Permissions::from_mode(0o755));
            }
        }
        let _restore = Restore(&folder);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        if fs::write(folder.join("probe"), "p").is_ok() {
            fs::remove_file(folder.join("probe")).unwrap();
            eprintln!("skipped: this user can write into a read-only folder");
            return;
        }
        let mut job = job(1, State::Filed, Some(NOW - DAY));
        job.record.rip_deleted_unix = Some(NOW - 60);
        let (lines, end) = pass_end(&folders, vec![job], &FakeShares::new());
        assert!(end.rip_gone.is_empty(), "{:?}", end.rip_gone);
        assert!(lines.iter().any(|line| line.contains("could not be deleted early")), "{lines:?}");
        assert!(folder.join("rip").is_dir(), "the rip's folder cannot be unlinked from a read-only folder");
    }

    /// T35-R29: a pass that finds a discarded job's data gone on every root it has names the job as cleaned, and a
    /// later pass handed it `without_roots`, as the owner hands it, asks no share for it and counts it in no skipped
    /// root's line, while its TMDb copies past six months still go (S40).
    #[test]
    fn a_discarded_job_whose_data_is_gone_is_left_out_of_later_passes() {
        let folders = Scratch::new("cleanup-discard-cleaned");
        let id = id(1);
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        folders.write(&format!("library/.lazymkv-partial/{id}-t00.mkv.partial"), "p");
        let (staging_root, library_root) = (staging(&folders), library(&folders));
        let shares = FakeShares::new();
        let (lines, end) = pass_end(&folders, vec![discarded(1)], &shares);
        assert!(!folders.0.join("staging").join(&id).exists(), "{lines:?}");
        assert_eq!(end.cleaned, [id.clone()]);
        // A later pass, with the staging root down, leaves the job out of every root and says nothing of it.
        shares.set_reach(&staging_root, Reach::Unreachable(UNANSWERED.into()));
        shares.set_reach(&library_root, Reach::Unreachable(UNANSWERED.into()));
        let tmdb = folders.write_path(&format!("data/jobs/{id}/tmdb.json"), copy("2019-01-01"));
        let later = without_roots(CleanupJob { staging_root: Some(staging_root.clone()), ..discarded(1) });
        let lines = RefCell::new(Vec::new());
        let stop = AtomicBool::new(false);
        let data = folders.0.join("data");
        let end = run_pass(vec![later], &data, &shares, TODAY, NOW, &stop, &|line| lines.borrow_mut().push(line));
        assert_eq!(lines.into_inner(), [format!("cleanup: {id}: deleted tmdb.json (fetched_at 2019-01-01)")]);
        assert!(!tmdb.exists());
        assert_eq!(end.refreshed, [id.clone()]);
        assert_eq!((shares.reaches(&staging_root), shares.reaches(&library_root)), (1, 1), "no share asked again");
    }

    /// T35-R29: a discarded job stays in the passes while a root it has was not reached, while a deletion failed, and
    /// while its `replaced` folder is kept; once every root answers and nothing of it is left, it is named as cleaned.
    #[test]
    fn a_discarded_job_is_kept_in_the_passes_while_a_root_was_not_reached() {
        let folders = Scratch::new("cleanup-discard-not-cleaned");
        let id = id(1);
        let partial = folders.write_path(&format!("library/.lazymkv-partial/{id}-t00.mkv.partial"), "p");
        folders.write(&format!("staging/{id}/rip/t00/b.mkv"), "b");
        let library_root = library(&folders);
        let shares = FakeShares::new();
        shares.set_reach(&library_root, Reach::Unreachable(UNANSWERED.into()));
        let (lines, end) = pass_end(&folders, vec![discarded(1)], &shares);
        assert!(!folders.0.join("staging").join(&id).exists(), "the staging share answered: {lines:?}");
        assert_eq!(fs::read(&partial).unwrap(), b"p");
        assert!(end.cleaned.is_empty(), "the library root was not reached: {:?}", end.cleaned);
        // The library answers, and nothing of the job is left anywhere.
        shares.set_reach(&library_root, Reach::Reachable);
        let (_, end) = pass_end(&folders, vec![discarded(1)], &shares);
        assert!(!partial.exists());
        assert_eq!(end.cleaned, [id.clone()]);
        // A dropped copy's dataset under a tuning root that does not answer keeps the job in the passes.
        let tuning_root = tuning(&folders);
        shares.set_reach(&tuning_root, Reach::Unreachable(UNANSWERED.into()));
        let (_, end) = pass_end(&folders, with_tuning(&folders, vec![dropped(1)]), &shares);
        assert!(end.cleaned.is_empty(), "the tuning root was not reached: {:?}", end.cleaned);
        shares.set_reach(&tuning_root, Reach::Reachable);
        let (_, end) = pass_end(&folders, with_tuning(&folders, vec![dropped(1)]), &shares);
        assert_eq!(end.cleaned, [id.clone()]);
        // A kept `replaced` folder is data of the job left on the staging share.
        replaced_and_other(&folders, &id);
        let (_, end) = pass_end(&folders, vec![discarded(1)], &shares);
        assert!(folders.0.join("staging").join(&id).join(REPLACED_FOLDER).is_dir());
        assert!(end.cleaned.is_empty(), "the replaced folder is kept: {:?}", end.cleaned);
        // A job that is not discarded is never named, and neither is a discarded job skipped for its book.
        fs::remove_dir_all(folders.0.join("staging").join(&id)).unwrap();
        let (_, end) = pass_end(&folders, vec![job(1, State::Filed, Some(NOW - 8 * DAY))], &shares);
        assert!(end.cleaned.is_empty());
        let held_book = discarded(1);
        let book = Arc::clone(&held_book.lookups);
        let round = book.lock().unwrap();
        let (_, end) = pass_end(&folders, vec![held_book], &shares);
        drop(round);
        assert!(end.cleaned.is_empty(), "a job skipped for its book was not looked at");
    }

    /// T35-R29: a deletion that fails keeps the discarded job in the passes. The partial folder cannot be read.
    #[cfg(unix)]
    #[test]
    fn a_discarded_job_whose_partial_folder_cannot_be_read_is_kept_in_the_passes() {
        use std::os::unix::fs::PermissionsExt;
        let folders = Scratch::new("cleanup-discard-unreadable");
        let id = id(1);
        folders.write(&format!("library/.lazymkv-partial/{id}-t00.mkv.partial"), "p");
        let partials = folders.0.join("library/.lazymkv-partial");
        fs::set_permissions(&partials, fs::Permissions::from_mode(0o000)).unwrap();
        let (lines, end) = pass_end(&folders, vec![discarded(1)], &FakeShares::new());
        fs::set_permissions(&partials, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(lines.iter().any(|line| line.contains("could not be read")), "{lines:?}");
        assert!(end.cleaned.is_empty(), "{lines:?}");
    }

    /// RF-R13: the day that is said is the last one before a pass deletes the files, in each state.
    #[test]
    fn files_moved_aside_are_kept_until_the_day_that_is_said() {
        let week = 7 * DAY;
        // A discard counts from the moment it is made, however long ago the job was held and moved a file aside.
        for state in [held(), failed()] {
            let mut job = job(1, state, None);
            job.record.updated_unix = NOW - 5 * DAY;
            let until = aside_until(&job.record, job.retention_days, NOW).unwrap();
            assert_eq!(until, NOW + week);
            (job.record.state, job.record.updated_unix) = (State::Discarded, NOW);
            assert_eq!(aside_until(&job.record, job.retention_days, NOW + DAY), Some(until));
            assert_eq!(replaced_kept_for(&job, until), Some(0));
            assert_eq!((replaced_kept_for(&job, until + 1), aside_until(&job.record, 7, until + 1)), (None, None));
        }
        let filed = job(2, State::Filed, Some(NOW - 5 * DAY));
        let until = aside_until(&filed.record, filed.retention_days, NOW).unwrap();
        assert_eq!(until, NOW + 2 * DAY);
        assert!(!retention_due(&filed, until) && retention_due(&filed, until + 1));
        assert_eq!(aside_until(&filed.record, filed.retention_days, until + 1), None);
        // With 0 days the day is the moment itself, and a pass deletes the files after it.
        let mut none = job(3, held(), None);
        none.retention_days = 0;
        assert_eq!(aside_until(&none.record, 0, NOW), Some(NOW));
        (none.record.state, none.record.updated_unix) = (State::Discarded, NOW);
        assert_eq!((aside_until(&none.record, 0, NOW), aside_until(&none.record, 0, NOW + 1)), (Some(NOW), None));
        assert_eq!((replaced_kept_for(&none, NOW), replaced_kept_for(&none, NOW + 1)), (Some(0), None));
    }
}
