//! The file phase's own parts (design parts 5.7, 6.4, 8.3, 8.4): the file-phase slot and its queue, the partial
//! file's path, the engine's `DecideInputs` for one title (K5), the library facts read at the namer's path, the
//! identity refreshed from the saved answers, the waiting message of a pending lookup, and the refetch of a job's
//! stale TMDb copies. The file phase's steps are `RealSteps`' (steps.rs).

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};

use lazymkv_clients::{
    json_file, reason_text, refetch_record, refetch_search, refetch_seasons, stale_copies, status_file, status_record,
    ChainInputs, HttpTransport, Lookup, LookupBook, LookupState, PendingReason, RecordRefetch, SavedFile, Seasons,
    SeasonsFetched, StaleCopy,
};
use lazymkv_core::decision::wanted_of;
use lazymkv_core::disc::{disc, Disc};
use lazymkv_core::job::State;
use lazymkv_core::keep::{PassesFile, PASSES_FILE};
use lazymkv_core::lang::Wanted;
use lazymkv_core::lookup::{search_queries, LookupInputs};
use lazymkv_core::lookup::tmdb::TmdbRecord;
use lazymkv_core::menu::FILE_NAME as MENU_MAP_FILE;
use lazymkv_core::naming::{edition_label, NamedPath};
use lazymkv_core::pace::Places;
use lazymkv_core::plan::movie::{LibraryFacts, THEATRICAL_CUT};
use lazymkv_core::plan::season::plan_seasons;
use lazymkv_core::plan::{refresh_identity, Plan, PlannedRole};
use lazymkv_core::recording::files::{FfprobeStreams, MkvmergeIdent, Selection};
use lazymkv_core::recording::{read_text, text_mode, Encoding, Errors, Tree};
use lazymkv_core::reconcile::{reconcile, RipLog, RIP_LOG_NAMES};
use lazymkv_core::review_doc::REVIEW_FILE;
use lazymkv_core::robot::parse;
use lazymkv_core::record::{FiledFile, JobRecord, TitleRecord};
use lazymkv_core::settings::{path_inside, same_path, EditionStyle, Settings};
use lazymkv_core::subtitle::text::READING;
use lazymkv_dev::cmd::decide::{
    menu_input, no_text_entry, read_level_md5, read_menu_pair, read_subs, read_unread, read_without_sections,
    rec_folder, record_for_naming, replay_answers, replay_remembered, DecideInputs, FileFacts, MenuInput, PlanEntry,
    RipLogText,
};
use lazymkv_dev::cmd::passes::{passes_of, read_passes, read_sections};
use lazymkv_dev::cmd::plan::{plan_doc, read_sessions, replay_overrides, PlanOptions, PlanSource};
use lazymkv_dev::evidence::{resolve_recording, Ctx};
use lazymkv_platform::{write_atomic, ShareConnector};
use serde_json::Value;

use crate::arrival::{chain_inputs, reviewed_identity};
use crate::owner::JobContext;
use crate::steps::{bounded_listing, Unlisted, SESSIONS_COPY};
use crate::staged::tuning_dir;
use crate::store::STATE_FILE;

/// The folder under a library root that holds the partial files (design part 5.7 step 13), where the self-test probes
/// a library root and a forced shutdown deletes a cancelled job's partial files (design part 3.8). Def: T24. Use: T24,
/// T26.
pub(crate) const PARTIAL_FOLDER: &str = ".lazymkv-partial";

/// `naming::resolution_label`'s values, the `<R>` of a file name the namer builds (Ruling R24.5).
const RESOLUTIONS: [&str; 5] = ["2160p", "1080p", "720p", "576p", "480p"];

/// The cut key of the theatrical or main cut in `LibraryFacts.earlier_edition_names` (spec 8.4).
const THEATRICAL_KEY: &str = "theatrical";

/// The file-phase slot, first in first out (design part 5.7): `capacity` places, the jobs holding one, and the jobs in
/// `Ejected { after_copy: false }` waiting for one, oldest first. Def: T24. Use: T24, T25, T26.
pub(crate) struct SlotQueue {
    /// `settings.file_phase_concurrency`.
    capacity: usize,
    /// The jobs holding a place, in the order they were granted it.
    holders: Vec<String>,
    /// The jobs waiting for a place, oldest first.
    queue: VecDeque<String>,
}

impl SlotQueue {
    /// No holder and no job waiting; `capacity` is `settings.file_phase_concurrency` (design part 5.7). Def: T24.
    /// Use: T24, T25.
    pub(crate) fn new(capacity: usize) -> SlotQueue {
        SlotQueue { capacity, holders: Vec::new(), queue: VecDeque::new() }
    }

    /// The slot as a restart finds it (design parts 5.7, 5.10, Ruling S72): `holders` hold their places whatever the
    /// capacity, as a wait entered after the grant keeps it, and `queue` waits in its order, oldest first. Def: T25.
    /// Use: T25.
    pub(crate) fn seed(&mut self, holders: &[String], queue: &[String]) {
        for holder in holders {
            self.grant(holder);
        }
        for queued in queue {
            self.join(queued);
        }
    }

    /// The places as the estimate of the expected times takes them.
    pub(crate) fn places(&self) -> Places {
        Places { count: self.capacity, holders: self.holders.clone(), queue: self.queue.iter().cloned().collect() }
    }

    /// Sets the number of places to `capacity`, after a `settings_set` of `file_phase_concurrency` (design part 9.4);
    /// a holder keeps its place whatever the capacity. Def: T26. Use: T26.
    pub(crate) fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity;
    }

    /// Appends `job` to the queue; a job already queued or holding a place keeps its place (design part 5.7).
    /// Def: T24. Use: T24, T25, T26.
    pub(crate) fn join(&mut self, job: &str) {
        if !self.holders.iter().any(|holder| holder == job) && !self.queue.iter().any(|queued| queued == job) {
            self.queue.push_back(job.to_string());
        }
    }

    /// Takes `job` out of the queue, and out of the place it holds if it holds one (design parts 5.7, 8.3: a job whose
    /// lookup is still pending after its round leaves the queue for AwaitingLookup). Def: T24. Use: T24, T26.
    pub(crate) fn leave(&mut self, job: &str) {
        self.queue.retain(|queued| queued != job);
        self.holders.retain(|holder| holder != job);
    }

    /// The oldest waiting job, only while a place is free (design part 5.7). Def: T24. Use: T24.
    pub(crate) fn next(&self) -> Option<String> {
        if self.holders.len() < self.capacity {
            self.queue.front().cloned()
        } else {
            None
        }
    }

    /// The jobs that wait for a place, oldest first. Def and use: the installer's watcher, task 5.
    pub(crate) fn queued(&self) -> impl Iterator<Item = &str> {
        self.queue.iter().map(String::as_str)
    }

    /// Moves `job` from the queue into a place (design part 5.7). Def: T24. Use: T24, T26.
    pub(crate) fn grant(&mut self, job: &str) {
        self.queue.retain(|queued| queued != job);
        if !self.holders.iter().any(|holder| holder == job) {
            self.holders.push(job.to_string());
        }
    }

    /// After a transition of `job` into `state`: a job that reached Filed, NeedsReview, Failed or Discarded leaves the
    /// slot, and the result is true when it held a place (or waited for one) and so freed it. A job keeps its place
    /// through any other state, a wait entered after the grant included (design part 5.7). Def: T24. Use: T24, T26.
    pub(crate) fn after(&mut self, job: &str, state: &State) -> bool {
        let done = matches!(state, State::Filed | State::NeedsReview { .. } | State::Failed { .. } | State::Discarded);
        if !done {
            return false;
        }
        let before = self.holders.len() + self.queue.len();
        self.leave(job);
        self.holders.len() + self.queue.len() != before
    }

    /// Whether any job holds a place, which keeps KeepAwake held (design parts 4.2, 5.7). Def: T24. Use: T24.
    pub(crate) fn held(&self) -> bool {
        !self.holders.is_empty()
    }
}

/// `<library root>/.lazymkv-partial/<job id>-<title key>.mkv.partial` (design part 5.7 step 13). Def: T24. Use: T24,
/// T25, T26.
pub(crate) fn partial_path(library_root: &str, job_id: &str, key: &str) -> PathBuf {
    Path::new(library_root).join(PARTIAL_FOLDER).join(format!("{job_id}-{key}.mkv.partial"))
}

/// The folder under a job's staging folder, `<staging>\<job id>\replaced\`, that holds each library file a "replace"
/// answer moved aside before filing (phase 3 design, part 6.7; Z27: kept, never deleted for space). Def: P3-T11.
/// Use: P3-T16.
pub(crate) const REPLACED_FOLDER: &str = "replaced";

/// `<staging root>/<job id>/replaced` (phase 3 design, part 6.7). Def: P3-T11. Use: P3-T16.
pub(crate) fn replaced_dir(staging_root: &str, job_id: &str) -> PathBuf {
    Path::new(staging_root).join(job_id).join(REPLACED_FOLDER)
}

/// The first free name in `folder` for a file named `name` (phase 3 design, part 6.7): `name` itself, then ` 2`, ` 3`
/// and so on before its extension (`Film - 1080p 2.mkv`; a name without an extension gets the number at its end). A
/// name is free when neither it nor its `copy_checked` partial name (`<name>.partial`) is there. Err is a read error
/// other than NotFound. Def: P3-T11. Use: P3-T16.
fn free_name(folder: &Path, name: &str) -> io::Result<PathBuf> {
    let taken = |path: &Path| match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    };
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    for n in 1u32.. {
        let candidate = if n == 1 { name.to_string() } else { format!("{stem} {n}{extension}") };
        let path = folder.join(&candidate);
        if !taken(&path)? && !taken(&folder.join(format!("{candidate}{}", crate::staged::PARTIAL)))? {
            return Ok(path);
        }
    }
    unreachable!("a u32 of names is never all taken")
}

/// Whether `a` and `b` are one file, as both names of a `rename_no_replace` stopped between its hard link and its
/// remove are (design part 6.5). Def: P3-T11. Use: P3-T16.
#[cfg(not(windows))]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// `move_aside` with its rename and its copy given, the fault seam of the tests. Def: P3-T11. Use: P3-T16.
pub(crate) fn move_aside_with(
    source: &Path,
    folder: &Path,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
    copy: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<PathBuf, String> {
    let shown = source.display();
    let refused =
        |to: &Path, error: &dyn std::fmt::Display| format!("{shown} could not be moved to {}: {error}", to.display());
    let name = source.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    fs::create_dir_all(folder).map_err(|error| refused(folder, &error))?;
    let to = free_name(folder, &name).map_err(|error| refused(folder, &error))?;
    match rename(source, &to) {
        Ok(()) => Ok(to),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            if let Err(error) = copy(source, &to) {
                let mut partial = to.as_os_str().to_os_string();
                partial.push(crate::staged::PARTIAL);
                let _ = fs::remove_file(PathBuf::from(partial));
                return Err(refused(&to, &error));
            }
            match fs::remove_file(source) {
                Ok(()) => Ok(to),
                Err(error) => Err(format!(
                    "{shown} was copied to {} but could not be removed: {error}; the copy is kept",
                    to.display()
                )),
            }
        }
        Err(error) => {
            // Off Windows the rename is a hard link then a remove: a link left by a failed remove is undone.
            #[cfg(not(windows))]
            if error.kind() != io::ErrorKind::AlreadyExists && same_file(source, &to) {
                let _ = fs::remove_file(&to);
            }
            Err(refused(&to, &error))
        }
    }
}

/// The file at `source` moved into `folder` under its own name, or the first free name `free_name` gives (phase 3
/// design, part 6.7): `folder` made when absent, then `rename_no_replace`, which never replaces a file in `folder`. A
/// rename refused because `folder` is on another volume (`CrossesDevices`) copies with `copy_checked` instead and
/// removes `source` only after the copy succeeded. Gives the moved file's path. Every Err names `source` and the
/// destination: a failed copy removes its partial copy, a failed remove after the copy keeps the copy (so `source`
/// and a whole copy both remain), and every other failure leaves `source` where it was and nothing new in `folder`
/// but the folder itself. Def: P3-T11. Use: P3-T16.
pub(crate) fn move_aside(source: &Path, folder: &Path) -> Result<PathBuf, String> {
    move_aside_with(source, folder, &|from, to| lazymkv_platform::rename_no_replace(from, to), &|from, to| {
        crate::staged::copy_checked(from, to)
    })
}

/// A rename that never replaces a file at its destination, as `rename_no_replace` is: the one File renames into a
/// title's final path with, which the testkit replaces (`TestHooks::file_rename`). Def: T32-E22. Use: T32-E22.
pub(crate) type RenameFn = std::sync::Arc<dyn Fn(&Path, &Path) -> io::Result<()> + Send + Sync>;

/// `<library root>/.lazymkv-partial/<job id>-<title key>.put-back.partial`, where a put-back across volumes lands its
/// copy (ruling T33-R9), so nothing is ever written beside a library file. Def: T33-R9. Use: T33-R9.
pub(crate) fn put_back_landing(library_root: &str, job_id: &str, key: &str) -> PathBuf {
    Path::new(library_root).join(PARTIAL_FOLDER).join(format!("{job_id}-{key}.put-back.partial"))
}

/// The library file `moved` (`move_aside`'s result) put back at `target`, its path before the move (ruling T32-E22),
/// with `rename`, which never replaces a file at `target`. A rename refused because the two are on different volumes
/// (`CrossesDevices`) copies with `copy` (the checked copy) to `landing` (`put_back_landing`, in the library root's
/// partial folder, made when missing; ruling T33-R9) instead, renames `landing` to `target` with `rename`, so the copy
/// never replaces a file there either, and removes `moved` only after that rename succeeded, as `move_aside` does.
/// Nothing is written beside `target`. Err names both paths: a failed copy or a failed rename of the landing removes
/// the landing and the checked copy's own partial, and a failed remove after the copy keeps both. Def: T32-E22.
/// Changed: T33-R9. Use: T32-E22.
pub(crate) fn put_back_with(
    moved: &Path,
    target: &Path,
    landing: &Path,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
    copy: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), String> {
    let (from, to) = (moved.display(), target.display());
    let refused = |error: &dyn std::fmt::Display| format!("{from} could not be put back at {to}: {error}");
    match rename(moved, target) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            let made = landing.parent().map_or(Ok(()), fs::create_dir_all);
            let landed = made.and_then(|()| copy(moved, landing)).and_then(|()| rename(landing, target));
            if let Err(error) = landed {
                let mut partial = landing.as_os_str().to_os_string();
                partial.push(crate::staged::PARTIAL);
                let _ = fs::remove_file(PathBuf::from(partial));
                let _ = fs::remove_file(landing);
                return Err(refused(&error));
            }
            fs::remove_file(moved).map_err(|error| {
                format!("{from} was copied back to {to} but could not be removed: {error}; both are kept")
            })
        }
        Err(error) => Err(refused(&error)),
    }
}

/// The replay files of a job folder as `lazymkv-dev plan` and `decide` take them (design part 7.1):
/// `settings.json`, `tmdb-search.json`, `tmdb-record.json`, `remembered.json`, the owner's answers `review.json`
/// (`REVIEW_FILE`, as `--overrides`; phase 3 design, part 6.4), the job's record `state.json` (as `--again`, whose
/// plan is the earlier plan when the answers change the plan; T34-R6) and `sessions.json` (as `--sessions`; T42-R20),
/// each its absolute path in the job folder. `settings.json` is always given (KP3-E8): when it is not there its reader
/// refuses it by name, so that Decide fails and never follows the default settings, whose rules are those from before
/// the questions on what to keep. Each of the others is given only when the file exists. A `sessions.json` that does
/// not read (`read_sessions`) is left out, as a session is advice only (Z4-2): no job fails for it. The same
/// `state.json` is also `planned` (as `--planned`; T44-R15 as amended by T44-E2) when it holds a plan, so a replay,
/// with or without answers, follows that plan's record of the kind's TMDb match: planned with a lookup pending, no
/// match is read and the plan says so; planned with a match that fit, the match is read whatever is pending now;
/// neither, no match is read (phase 4 design, part 10). The `command` relay gives the child the same files (design part
/// 9.5), `state.json` only once phase 3 pull request 4's Task 14 hands it on.
/// Def: T24, P3-T7. Use: T24, T3-22, P3-T8, P3-T12, P3-T16.
/// Changed: phase 3 pull request 4, Task 7 (`again`); phase 4 pull request 2 (`sessions`); phase 4 pull request 4
/// (`planned`).
pub(crate) fn replay_options(job_dir: &Path) -> PlanOptions {
    let given = |name: &str| Some(job_dir.join(name)).filter(|path| path.is_file());
    PlanOptions {
        settings: Some(job_dir.join("settings.json")),
        tmdb_search: given("tmdb-search.json"),
        tmdb_record: given("tmdb-record.json"),
        remembered: given("remembered.json"),
        overrides: given(REVIEW_FILE),
        again: given(STATE_FILE),
        sessions: given(SESSIONS_COPY).filter(|path| read_sessions(&Ctx::from_process(), path).is_ok()),
        planned: given(STATE_FILE).filter(|path| holds_a_plan(path)),
    }
}

/// Whether the state file `path` holds a plan (a `plan` key that is not null). A file that does not read or parse holds
/// none, so no replay is given a file `--planned` would refuse. Def: phase 4 pull request 4. Use: `replay_options`.
fn holds_a_plan(path: &Path) -> bool {
    let value: Option<serde_json::Value> = fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    value.and_then(|value| value.get("plan").map(|plan| !plan.is_null())).unwrap_or(false)
}

/// The plan made again from the job's saved answers (phase 3 design, part 6.5; T34-R6), when they change the plan
/// (`Overrides::change_the_plan`: an identity, a season or a title role): the plan of `plan_doc` over the job folder
/// with `replay_options`, the readers the relay's child uses, whose `again` hands the job's `state.json`, so the plan
/// the titles were ripped by (or its result, which gives the same plan) is the earlier plan and every ripped title
/// keeps its key. None when the job has no answers or they do not change the plan. Err is the refusal line of a file
/// that could not be read, or of the plan. It reads only the local job folder. Def: phase 3 pull request 4, Task 7.
pub(crate) fn planned_again(ctx: &Ctx, job_dir: &Path) -> Result<Option<Plan>, String> {
    let options = replay_options(job_dir);
    let answers = replay_overrides(ctx, &options).map_err(|refused| refused.line)?;
    if !answers.is_some_and(|answers| answers.change_the_plan()) {
        return Ok(None);
    }
    let rec = resolve_recording(ctx, None, &job_dir.display().to_string()).map_err(|refused| refused.line)?;
    let found = plan_doc(ctx, &PlanSource::Recording(&rec), &options).map_err(|refused| refused.line)?;
    Ok(Some(found.plan))
}

/// The engine's DecideInputs for one title (K5, R-B1, design part 5.7 step 11.3), built from what it measured and read
/// as `read_decide_inputs` reads the same files: the rip label `<job dir>/<key>` through `rec_folder`, the planned scan
/// title with `Selection::All` (the one value both the inputs and `reconcile` take), scan.txt, the title's
/// mkvmerge.json and rip log, `reconcile`, the packet MD5 values that `read_level_md5` reads from the label folder step
/// 10a wrote (design part 5.7 step 11.3), the subtitle index, packet lists and unread streams of the job folder, the
/// title's passes.json (`read_passes`), the plan section of `plan_doc` over the job folder with its `.plan` replaced
/// by `plan`, the plan the job decides with (RP-4), the answers of `replay_answers` with the same replay files, the
/// remembered decision of `replay_remembered` over the job's own remembered.json (the copy the plan applied, never the
/// data folder's file, which can change after Plan: R-B1, the PR #6 review's V14), the owner's answers of
/// `replay_overrides` over the job's review.json (phase 3 design, part 6.4: the file the relay hands `--overrides`, so
/// the two documents of R-B1 read it one way), the probe the engine ran, and `library`. Last, `read_sections` makes the
/// table of the passes for that plan, and by it the audio section and the subtitles section, over the staged OCR text
/// (`staged_text`, none when step 10 did not run) at the job's `sub_clear_max_bytes`. Err is the sentence of a file
/// that could not be read (a review.json the strict reader refuses included), or reconcile's. Def: T24, T5-15, T5-17,
/// P3-T7. Use: T24, T25, T5-15, T5-17, P3-T8.
pub(crate) fn engine_decide_inputs(
    ctx: &Ctx,
    job: &JobContext,
    plan: &Plan,
    key: &str,
    probes: &FfprobeStreams,
    library: LibraryFacts,
) -> Result<DecideInputs, String> {
    let planned = plan.titles.iter().find(|title| title.key == key);
    let title = planned.ok_or_else(|| format!("the plan has no title {key}"))?.title;
    let (rec, label) = rec_folder(ctx, &job.job_dir.join(key).display().to_string()).map_err(|refused| refused.line)?;
    let tree: &dyn Tree = &rec.tree;
    let label_dir = rec.dir.join(&label);
    let scan = parse(&text_mode(&read_text(tree, &rec.dir.join("scan.txt"), Encoding::Utf8, Errors::Replace)?));
    let ident_path = label_dir.join("mkvmerge.json");
    let ident: MkvmergeIdent = serde_json::from_str(&read_text(tree, &ident_path, Encoding::Utf8Sig, Errors::Strict)?)
        .map_err(|error| format!("{}: {error}", tree.display(&ident_path)))?;
    let rip_log = match RIP_LOG_NAMES.iter().map(|name| label_dir.join(name)).find(|path| tree.exists(path)) {
        Some(path) => {
            let text = text_mode(&read_text(tree, &path, Encoding::Utf8, Errors::Replace)?);
            Some(RipLogText { shown: tree.display(&path), text })
        }
        None => None,
    };
    let log = rip_log.as_ref().map(|log| RipLog { shown: log.shown.clone(), text: log.text.as_str() });
    let report = reconcile(&scan, title, &ident, Selection::All, log)?;
    let options = replay_options(&job.job_dir);
    let plan_entry = match plan_doc(ctx, &PlanSource::Recording(&rec), &options) {
        Ok(mut found) => {
            found.plan = plan.clone();
            PlanEntry::Results(found)
        }
        Err(refused) => PlanEntry::Skipped { skipped: refused.line },
    };
    let answers = replay_answers(ctx, &rec, &options);
    let remembered = replay_remembered(ctx, &options);
    let overrides = replay_overrides(ctx, &options).map_err(|refused| refused.line)?;
    let (subs_index, packets) = read_subs(tree, &label_dir);
    let file = FileFacts {
        level_md5: read_level_md5(tree, &label_dir),
        probes: Ok(Some(probes.clone())),
        subs_index,
        packets,
        unread: read_unread(tree, &label_dir),
    };
    let mut inputs = DecideInputs {
        slug: job.record.id.clone(),
        label: key.to_string(),
        title: i64::from(title),
        selection: Selection::All,
        scan,
        ident,
        rip_log,
        reconcile: report,
        audio: Vec::new(),
        subtitles: no_text_entry(),
        plan: plan_entry,
        answers,
        remembered,
        file,
        library,
        overrides,
        menu: None,
        measured: read_passes(tree, &label_dir),
        now: None,
        folder: None,
    };
    read_sections(&mut inputs, &rec, staged_text(job, key).as_deref(), job.settings.sub_clear_max_bytes);
    Ok(inputs)
}

/// The DecideInputs of a title whose probe the engine no longer holds, as after a restart (design part 5.10, PF-27):
/// `read_without_sections` over the rip label `<job dir>/<key>` with `Selection::All` and the replay files of
/// `engine_decide_inputs`, its plan section's `.plan` replaced by `plan` when the section has results (RP-4); the
/// readers' `replay_remembered` reads the same remembered.json, and their `replay_overrides` the same review.json
/// (phase 3 design, part 6.5: after a restart the answers are read back with the rest). Then `read_sections`, which
/// needs the plan that the job decides with: `text` is the staged OCR text and `clear_max` the job's
/// `sub_clear_max_bytes`. Err is the readers' refusal line. Def: T24, T5-15. Use: T24, T25, T5-15, P3-T8.
pub(crate) fn read_back_inputs(
    ctx: &Ctx,
    job_dir: &Path,
    plan: &Plan,
    key: &str,
    text: Option<&Path>,
    clear_max: i64,
) -> Result<DecideInputs, String> {
    let (rec, label) = rec_folder(ctx, &job_dir.join(key).display().to_string()).map_err(|refused| refused.line)?;
    let options = replay_options(job_dir);
    let mut inputs =
        read_without_sections(ctx, &rec, &label, Some(Selection::All), &options).map_err(|refused| refused.line)?;
    if let PlanEntry::Results(found) = &mut inputs.plan {
        found.plan = plan.clone();
    }
    read_sections(&mut inputs, &rec, text, clear_max);
    Ok(inputs)
}

/// The passes.json of the title `key` in a job folder, read by its own path: None where there is none, and where it
/// does not read (`passes_of`).
pub(crate) fn job_passes(job_dir: &Path, key: &str) -> Option<PassesFile> {
    passes_of(&fs::read(job_dir.join(key).join(PASSES_FILE)).ok()?).ok()
}

/// The languages of the work that the title `key` of `plan` is filed under, as `decide_doc` reads them (`wanted_of`):
/// from the record in the job folder that names the file, else the plan's.
pub(crate) fn job_work(ctx: &Ctx, job_dir: &Path, plan: &Plan, key: &str) -> Wanted {
    let folder = rec_folder(ctx, &job_dir.join(key).display().to_string()).ok();
    let answers = folder.and_then(|(rec, _)| replay_answers(ctx, &rec, &replay_options(job_dir)).ok());
    let record = record_for_naming(plan.identity.tmdb, answers.and_then(|answers| answers.recorded));
    wanted_of(plan, record.as_ref())
}

/// The menu input of a job folder: None when the folder has no `menu-map.json`; Err with one line for each problem
/// when the map, or the off-decisions beside it, does not read. It is read through the readers `decide --menu` uses
/// (`read_menu_pair`, `menu_input`), over the rip label `<job_dir>/<key>` and the `inputs` already built for it.
pub fn job_menu(
    ctx: &Ctx,
    job_dir: &Path,
    key: &str,
    inputs: &DecideInputs,
) -> Option<Result<MenuInput, Vec<String>>> {
    let map_path = job_dir.join(MENU_MAP_FILE);
    if !map_path.is_file() {
        return None;
    }
    let lines = |line: String| line.split('\n').map(str::to_string).collect::<Vec<String>>();
    let (map, off) = match read_menu_pair(ctx, &map_path.display().to_string()) {
        Ok(pair) => pair,
        Err(refused) => return Some(Err(lines(refused.line))),
    };
    let rec = match rec_folder(ctx, &job_dir.join(key).display().to_string()) {
        Ok((rec, _)) => rec,
        Err(refused) => return Some(Err(lines(refused.line))),
    };
    Some(Ok(menu_input(&rec, map, off, inputs)))
}

/// The staged OCR text of the title `key` (design parts 7.5, 10.12): `<staging_root>\<job id>\tuning\<key>\subs-ocr\`
/// when it is a folder, else None (step 10 did not run, or `staging_root` is unset). Def: T5-15. Use: T5-15.
pub(crate) fn staged_text(job: &JobContext, key: &str) -> Option<PathBuf> {
    let root = job.settings.staging_root.as_deref()?;
    Some(tuning_dir(root, &job.record.id, key).join(READING)).filter(|dir| dir.is_dir())
}

/// What one file name in the film's folder says (Ruling R24.5).
enum Cut {
    /// `<F> - <R>.mkv`: a copy filed without an edition name.
    Plain,
    /// A copy filed under this edition name.
    Edition(String),
}

/// The cut a file the namer builds for the film folder `film` names under `style` (Ruling R24.5): `<F> - <R>.mkv` is
/// a plain copy, and `<F> - <R> <part>.mkv` an edition whose part is `E` (Jellyfin) or `E {edition-E}` (Combined), `E`
/// being neither empty nor ASCII digits only (a copy number) and equal to `edition_label(E)`. Plex files an edition in
/// its own folder, so a part names nothing there. None for any other name.
fn namer_cut(name: &str, film: &str, style: EditionStyle) -> Option<Cut> {
    let rest = name.strip_suffix(".mkv")?.strip_prefix(film)?.strip_prefix(" - ")?;
    let (resolution, part) = match rest.split_once(' ') {
        Some((resolution, part)) => (resolution, Some(part)),
        None => (rest, None),
    };
    if !RESOLUTIONS.contains(&resolution) {
        return None;
    }
    let Some(part) = part else {
        return Some(Cut::Plain);
    };
    let edition = match style {
        EditionStyle::Plex => return None,
        EditionStyle::Jellyfin => part,
        EditionStyle::Combined => {
            let (edition, tag) = part.split_once(" {edition-")?;
            if tag.strip_suffix('}')? != edition {
                return None;
            }
            edition
        }
    };
    let copy_number = edition.bytes().all(|byte| byte.is_ascii_digit());
    if edition.is_empty() || copy_number || edition_label(edition) != edition {
        return None;
    }
    Some(Cut::Edition(edition.to_string()))
}

/// The film's folder of the namer's path (Ruling W22, R-B1): `<root>/<components[0]>`, or `path.path` without
/// components. Def: T24, P3-T11b. Use: T24, P3-T11b.
fn film_folder(path: &NamedPath) -> PathBuf {
    match path.components.first() {
        Some(film) => Path::new(&path.root).join(film),
        None => PathBuf::from(&path.path),
    }
}

/// `the library folder <folder> could not be read: <error>`, `<folder>` being `path`'s film folder (`film_folder`):
/// the one sentence for a library read that fails other than NotFound, `library_facts`' and `title_doc`'s probe of a
/// copy-labelled path's (Ruling W22; phase 3 design, part 6.7). Def: T24, P3-T11b. Use: T24, P3-T11b.
pub(crate) fn library_unread(path: &NamedPath, error: &io::Error) -> String {
    folder_unread(&film_folder(path), error)
}

/// `library_unread`'s sentence for the folder `folder` of the library. Def: LF-T3.
pub(crate) fn folder_unread(folder: &Path, error: &io::Error) -> String {
    format!("the library folder {} could not be read: {error}", folder.display())
}

/// LibraryFacts at the namer's path (design part 6.4): `path_collision` when anything but the job's own file is at
/// `path.path`, read without following a link, so a dangling link counts; and the edition facts from one listing of
/// the film's folder `<root>/<components[0]>` (Ruling R24.5); a missing folder gives no facts.
/// The names are read in byte order and the first wins a key: a plain copy gives `theatrical` the name "", and an
/// edition sets `folder_has_edition_named_file` and gives `theatrical` (for "Theatrical Cut") or its lower-cased name
/// the edition name.
///
/// Changed (Ruling W22, R-B1; engine.md:591): every read error but NotFound is Err(`the library folder <folder> could
/// not be read: <error>`), `<folder>` being the film's folder `<root>/<components[0]>` (or `path.path` without
/// components), for the final path's metadata, the folder's listing, an entry of it and an entry's metadata. NotFound
/// reads as absent, as before, so inputs that read without error give the same facts and decide's output is unchanged.
///
/// Changed (design part 7, Z26; ruling T33-R4): the job's own files `own` (`is_own`) are left out. Such a file at
/// `path.path` is no collision, and such a file of the film's folder gives no edition fact. A file at a recorded path
/// that does not match its record counts as any other file. A read error of `is_own` is the same sentence.
///
/// Changed (T35-R17): the reads run through `bounded_listing`, bounded by `shares.listing_limit()`, so a library
/// share that does not answer is Err(`<folder> did not answer within <n> s`) after the limit, `<folder>` being the
/// same film's folder, with `timed_out` set: Decide then waits for the share (T35-E28). Every other error has
/// `timed_out` unset.
///
/// Changed (T42-R17, Z4-19): with `episode`, the title is filed as an episode, and only `path_collision` is read: the
/// final path's metadata (and `is_own`'s of the same path). No folder is listed, since an episode has no edition, and
/// every other fact is its default. A film's read (`episode` false) is as before.
/// Def: T24, its errors T3-18, its bound T35-6. Use: T24, T35-6. Changed: whole-branch review B1; phase 4 pull
/// request 2 (`episode`).
pub(crate) fn library_facts(
    shares: &Arc<dyn ShareConnector>,
    path: &NamedPath,
    style: EditionStyle,
    own: &[FiledFile],
    episode: bool,
) -> Result<LibraryFacts, Unlisted> {
    let (read, owned, folder) = (path.clone(), own.to_vec(), film_folder(path));
    let facts = move || read_library_facts(&read, style, &owned, episode);
    bounded_listing(shares, &folder, &folder.display().to_string(), facts)
}

/// `library_facts`' reads, with no bound; with `episode`, the final path's alone.
fn read_library_facts(
    path: &NamedPath,
    style: EditionStyle,
    own: &[FiledFile],
    episode: bool,
) -> Result<LibraryFacts, String> {
    let folder = film_folder(path);
    let unread = |error: io::Error| library_unread(path, &error);
    // Read without following a link, so anything at the path is seen, a dangling link included.
    let path_collision = match fs::symlink_metadata(&path.path) {
        Ok(_) => !is_own(Path::new(&path.path), own).map_err(unread)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(unread(error)),
    };
    let mut facts = LibraryFacts { path_collision, ..LibraryFacts::default() };
    let Some(film) = path.components.first().filter(|_| !episode) else {
        return Ok(facts);
    };
    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(facts),
        Err(error) => return Err(unread(error)),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(unread)?;
        let is_dir = match fs::metadata(entry.path()) {
            Ok(meta) => meta.is_dir(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(unread(error)),
        };
        if is_dir || is_own(&entry.path(), own).map_err(unread)? {
            continue;
        }
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    names.sort();
    for name in &names {
        match namer_cut(name, film, style) {
            Some(Cut::Plain) => {
                facts.earlier_edition_names.entry(THEATRICAL_KEY.to_string()).or_default();
            }
            Some(Cut::Edition(edition)) => {
                facts.folder_has_edition_named_file = true;
                let key = if edition == THEATRICAL_CUT { THEATRICAL_KEY.to_string() } else { edition.to_lowercase() };
                facts.earlier_edition_names.entry(key).or_insert(edition);
            }
            None => {}
        }
    }
    Ok(facts)
}

/// The plan with its identity made again from the job's saved answers (design part 8.4, R24.2): `refresh_identity`
/// over the book's `lookup_inputs` with the disc name of `chain_inputs(job_dir)`, the identity of the job's
/// `review.json` as `reviewed` (T34-R14) and the job's settings, the book locked only for the refresh. The disc's scan
/// goes with them when an extra still has to get its name (`scan_for_names`, KP6-E22). Err is chain_inputs' sentence,
/// or the sentence of a `review.json` that cannot be read (T34-E20: the plan is not refreshed with another film's
/// identity); each caller keeps the plan it has and says so. It also runs on the owner thread and reads only the job
/// folder. Def: T24, T34-9. Use: T24, T34-9.
pub(crate) fn refreshed_plan(
    plan: &Plan,
    record: &JobRecord,
    job_dir: &Path,
    lookups: &Mutex<LookupBook>,
    settings: &Settings,
) -> Result<Plan, String> {
    let inputs = chain_inputs(job_dir)?;
    let reviewed = reviewed_identity(job_dir)?;
    let scan = scan_for_names(plan, record, job_dir);
    let book = lookups.lock().unwrap_or_else(PoisonError::into_inner);
    let lookup = LookupInputs { reviewed, ..book.lookup_inputs(inputs.name.as_ref()) };
    Ok(refresh_identity(plan, &lookup, settings, scan.as_ref()))
}

/// The scan of the job's disc when `plan` has an extra without a name that a late answer can name (KP6-E22), else None.
/// A job that has a file in the library, or had one, keeps the names that its extras were filed with. A scan that
/// cannot be read gives None too: the extras then stay without a name, and the job goes on.
fn scan_for_names(plan: &Plan, record: &JobRecord, job_dir: &Path) -> Option<Disc> {
    let nameless = |role: &PlannedRole| matches!(role, PlannedRole::Extra { name: None, .. });
    let has_filed = |title: &TitleRecord| title.filed.is_some() || title.in_library.is_some();
    let is_new = record.filed_unix.is_none() && !record.titles.iter().any(has_filed);
    if !is_new || !plan.extras().any(|extra| nameless(&extra.role)) {
        return None;
    }
    let bytes = fs::read(job_dir.join("scan.txt")).ok()?;
    disc(&parse(&String::from_utf8_lossy(&bytes))).ok()
}

/// A lookup's word in the waiting message and job.log, the first word of its status line except the record's
/// (Rulings R24.6, T4-R1): `dischash`, `discid`, `search`, `search-tagged`, `search-entry`, `tmdb record`,
/// `season-<n>`. Def: T4-2. Use: T4-3, T4-4.
pub(crate) fn lookup_word(lookup: Lookup) -> String {
    let word = match lookup {
        Lookup::Dischash => "dischash",
        Lookup::Discid => "discid",
        Lookup::Search => "search",
        Lookup::TaggedSearch => "search-tagged",
        Lookup::EntrySearch => "search-entry",
        Lookup::Record => "tmdb record",
        Lookup::Season(n) => return format!("season-{n}"),
    };
    word.to_string()
}

/// The waiting message of a pending lookup (design part 8.3): each pending lookup in `Lookup` order as
/// `<word>: <reason>`, joined by "; ", the word being `lookup_word`'s and the reason `lazymkv_clients::reason_text`'s
/// (Ruling R24.6).
/// Def: T24. Use: T24, T26.
pub(crate) fn waiting_message(book: &LookupBook) -> String {
    let pending = book.states.iter().filter_map(|(lookup, state)| match state {
        LookupState::Pending { reason } => Some(format!("{}: {}", lookup_word(*lookup), reason_text(reason))),
        _ => None,
    });
    pending.collect::<Vec<String>>().join("; ")
}

/// The two copies a record fetch writes (design part 8.4).
const RECORD_COPIES: [&str; 2] = ["tmdb.json", "tmdb-record.json"];
/// The search's copy (design part 8.4).
const SEARCH_COPY: &str = "tmdb-search.json";

/// Whether the TMDb copy `file` keeps `lookup`'s answer (Ruling T4-R8): `tmdb.json` and `tmdb-record.json` keep the
/// record's and each season's, `tmdb-search.json` the three searches'. Def: T4-9. Use: T4-9.
pub(crate) fn copy_holds(file: &str, lookup: Lookup) -> bool {
    match lookup {
        Lookup::Record | Lookup::Season(_) => RECORD_COPIES.contains(&file),
        Lookup::Search | Lookup::TaggedSearch | Lookup::EntrySearch => file == SEARCH_COPY,
        Lookup::Dischash | Lookup::Discid => false,
    }
}

/// Why a stale TMDb copy was not fetched again, as a sentence (design part 8.4; Ruling T4-R9): `<file>: the TMDb copy
/// is more than six months old (fetched_at <date>) and could not be fetched again: <reason>` for a copy with a date;
/// `has no fetched_at date` in place of the age for a copy present without one; `was deleted` for a copy no longer in
/// `job_dir`. The reason is `reason_text`'s. Def: T4-9. Use: T4-9.
pub(crate) fn stale_sentence(job_dir: &Path, copy: &StaleCopy, reason: &PendingReason) -> String {
    let file = copy.file;
    let why = match &copy.fetched_at {
        Some(date) => format!("is more than six months old (fetched_at {date})"),
        None if job_dir.join(file).exists() => "has no fetched_at date".to_string(),
        None => "was deleted".to_string(),
    };
    format!("{file}: the TMDb copy {why} and could not be fetched again: {}", reason_text(reason))
}

/// Writes `files` into `job_dir` with `write_atomic`, in order, stopping at the first that fails; Err is that copy's
/// reason, `<path>: the TMDb copy could not be written: <error>`.
fn write_copies(job_dir: &Path, files: &[SavedFile]) -> Result<(), PendingReason> {
    for file in files {
        let path = job_dir.join(&file.name);
        if let Err(error) = write_atomic(&path, &file.bytes) {
            let sentence = format!("{}: the TMDb copy could not be written: {error}", path.display());
            return Err(PendingReason::Unparsed(sentence));
        }
    }
    Ok(())
}

/// A JSON file's value after one byte order mark, or None when it cannot be read or is not JSON.
fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text)).ok()
}

/// Every state of the lookups `file` holds that is `Pending { Stale(_) }` becomes `Answered { status: 200 }`.
fn answer_stale(book: &mut LookupBook, file: &str) {
    for (lookup, state) in book.states.iter_mut() {
        if copy_holds(file, *lookup) && matches!(state, LookupState::Pending { reason: PendingReason::Stale(_) }) {
            *state = LookupState::Answered { status: 200 };
        }
    }
}

/// The seasons a refetch owes (PR #15 review round 1, R2): the pending one and each after it, not asked, all with
/// the pending season's reason, in the order asked.
fn owed(seasons: &SeasonsFetched) -> Vec<(u32, &PendingReason)> {
    let Some((n, reason)) = &seasons.pending else { return Vec::new() };
    std::iter::once((*n, reason)).chain(seasons.unasked.iter().map(|m| (*m, reason))).collect()
}

/// The states of the seasons a refetch asked (design part 8.4; PR #15 review round 1, R4 and R2): each season merged
/// is `Answered { status: 200 }` (added when the book lacks it, so the status file names it), each reported missing
/// `Answered { status: 404 }`, and each owed (`owed`) `Pending` with its reason, so the next round or refetch asks it.
fn answer_seasons(book: &mut LookupBook, seasons: &SeasonsFetched) {
    for n in &seasons.merged {
        book.states.insert(Lookup::Season(*n), LookupState::Answered { status: 200 });
    }
    for n in &seasons.missing {
        book.states.insert(Lookup::Season(*n), LookupState::Answered { status: 404 });
    }
    for (n, reason) in owed(seasons) {
        book.states.insert(Lookup::Season(n), LookupState::Pending { reason: reason.clone() });
    }
}

/// The states of a record fetched again (design part 8.4; PR #15 review round 1, R4 and R2): `Record` is
/// `Answered { status: 200 }`; each `Season(n)` of the book the refetch neither merged nor reported (the record no
/// longer lists it) is `Answered { status: 404 }`; then `answer_seasons`.
fn answer_record(book: &mut LookupBook, seasons: &SeasonsFetched) {
    book.states.insert(Lookup::Record, LookupState::Answered { status: 200 });
    let owed: Vec<u32> = owed(seasons).into_iter().map(|(n, _)| n).collect();
    for (lookup, state) in book.states.iter_mut() {
        if let Lookup::Season(n) = lookup {
            if !seasons.merged.contains(n) && !owed.contains(n) {
                *state = LookupState::Answered { status: 404 };
            }
        }
    }
    answer_seasons(book, seasons);
}

/// `tmdb-record.json: season <n> could not be fetched again: <reason>` for each season `owed` names, in order, the
/// reason being `reason_text`'s (PR #15 review round 1, R2).
fn owed_sentences(seasons: &SeasonsFetched) -> Vec<String> {
    owed(seasons)
        .into_iter()
        .map(|(n, reason)| format!("tmdb-record.json: season {n} could not be fetched again: {}", reason_text(reason)))
        .collect()
}

/// What the book owes of an answered TV record whose copies are fresh (PR #15 review round 1, R2): when `Record` is
/// `Answered { status: 200 }` with a record and `record_file` in hand, and one or more `Season(n)` are `Pending` (any
/// reason, so a restart that read `000` or `429` back still owes it) or one of `plan_seasons` the record lists has no
/// `Season(n)` state or one not asked yet (question 1 (a), T42-R3: the season answer of every season the plan names
/// is in hand before Decide), a copy of the record and its file and those seasons in order; else None. A season
/// answered 404 is not owed again.
fn owed_by_book(book: &LookupBook, plan_seasons: &[u32]) -> Option<(TmdbRecord, Value, Vec<u32>)> {
    let answered = matches!(book.states.get(&Lookup::Record), Some(LookupState::Answered { status: 200 }));
    let mut seasons: Vec<u32> = book
        .states
        .iter()
        .filter_map(|(lookup, state)| match (lookup, state) {
            (Lookup::Season(n), LookupState::Pending { .. }) => Some(*n),
            _ => None,
        })
        .collect();
    if let Some(record) = &book.answers.record {
        let never_asked = |n: &&u32| {
            let state = book.states.get(&Lookup::Season(**n));
            record.season(**n).is_some() && matches!(state, None | Some(LookupState::NotAsked))
        };
        seasons.extend(plan_seasons.iter().filter(never_asked));
        seasons.sort_unstable();
        seasons.dedup();
    }
    match (&book.answers.record, &book.record_file) {
        (Some(record), Some(file)) if answered && !seasons.is_empty() => Some((record.clone(), file.clone(), seasons)),
        _ => None,
    }
}

/// `lookup-status.txt` written from the book with the round's writer (`status_file`; S46's words), so the states a
/// refetch set persist across a restart (PR #15 review round 1, R4). Err is the sentence of a write that failed.
fn write_status(job_dir: &Path, book: &LookupBook, inputs: Option<&ChainInputs>) -> Result<(), String> {
    let fallback = ChainInputs {
        fingerprint: String::new(),
        disc_id: None,
        name: None,
        remembered: None,
        reviewed: None,
        kind: None,
        plan_seasons: Vec::new(),
    };
    let file = status_file(book, inputs.unwrap_or(&fallback));
    let path = job_dir.join(&file.name);
    write_atomic(&path, &file.bytes)
        .map_err(|error| format!("{}: the lookup status could not be written: {error}", path.display()))
}

/// What `refetch_stale` did (design part 8.4; PR #15 review round 1, R2 follow-up, Ruling RR1-R2a): the copies written
/// again in `TMDB_COPIES` order, the owed seasons merged on the owed-season path, the sentence of each season still
/// owed, and the sentence of each copy not fetched again (then of a status file that could not be written). A Plan
/// reads it with `for_plan`, a Decide and the relay with `for_decide`. Def: T4-9 (PR #15 review round 1, R2). Use:
/// T4-9.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Refetched {
    /// The copies written again, each one's job.log line `the TMDb copy <file> was fetched again`.
    pub(crate) fetched: Vec<String>,
    /// The owed seasons fetched and merged into tmdb-record.json, each one's job.log line `season <n> of the TMDb copy
    /// tmdb-record.json was fetched again`.
    pub(crate) seasons: Vec<u32>,
    /// `tmdb-record.json: season <n> could not be fetched again: <reason>` for each season still owed.
    pub(crate) owed: Vec<String>,
    /// A `stale_sentence` per copy not fetched again, then a copy or status file that could not be written.
    pub(crate) failed: Vec<String>,
}

impl Refetched {
    /// The job.log lines of what was fetched again: `fetched`'s, then `seasons`'. Def: T4-9 (PR #15 review round 1,
    /// R2). Use: T4-9.
    pub(crate) fn log_lines(&self) -> Vec<String> {
        let copies = self.fetched.iter().map(|file| format!("the TMDb copy {file} was fetched again"));
        let seasons =
            self.seasons.iter().map(|n| format!("season {n} of the TMDb copy tmdb-record.json was fetched again"));
        copies.chain(seasons).collect()
    }

    /// A Plan's reading (Ruling RR1-R2a): Err joins `failed` with "; "; a season still owed is a pending lookup, which
    /// Plan reads as lookup-pending, so it goes on. Def: T4-9 (PR #15 review round 1, R2). Use: T4-9.
    pub(crate) fn for_plan(&self) -> Result<(), String> {
        if self.failed.is_empty() { Ok(()) } else { Err(self.failed.join("; ")) }
    }

    /// A Decide's and the relay's reading (Ruling RR1-R2a): Err joins `owed`, then `failed`, with "; ", so neither
    /// decides, nor runs a child, with a season missing. Def: T4-9 (PR #15 review round 1, R2). Use: T4-9.
    pub(crate) fn for_decide(&self) -> Result<(), String> {
        let sentences: Vec<&str> = self.owed.iter().chain(&self.failed).map(String::as_str).collect();
        if sentences.is_empty() { Ok(()) } else { Err(sentences.join("; ")) }
    }
}

/// How `refetch_stale` takes the book to check the seasons it owes (PR #15 review round 1, R2 follow-up 2, Ruling
/// RR1-R2b): `TryLock` skips the check while a round holds the book (Plan and Decide, on the owner's step, never wait
/// on a round; the round asks the owed seasons itself, and Decide never runs beside one), `Wait` locks it and so waits
/// for the round to end (the relay's refetch, on its own thread, whose child must never run with a season missing).
/// Def: T4-9 (PR #15 review round 1, R2). Use: T4-9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OwedCheck {
    TryLock,
    Wait,
}

/// The job's stale TMDb copies fetched again (design parts 8.4, 5.10, 9.5; Rulings T4-R8, T4-R9), before Plan, Decide
/// and the relay's child read them. The copies are `stale_copies` over `lookup-status.txt` (empty when absent) in a job
/// folder on `today`; none asks nothing and gives the empty `Refetched`. A listed `tmdb.json` or `tmdb-record.json` is
/// fetched once for both with `refetch_record`, by the plan's TMDb identity, else the status file's record
/// (`status_record`), asking the seasons the chain's round would (`Seasons::Chain`, T42-R3): the season of
/// `chain_inputs`' disc name when that reads, then each season the plan names that the record lists, else every
/// season the record lists (PR #15 review round 1, R3); no identity fails both with `no TMDb ID names the record`.
/// A listed `tmdb-search.json` is fetched with `refetch_search` over the file's `queries`, else
/// `search_queries` over the book. Each fetched file is written with `write_atomic` (a record fetch writes both of its
/// files, and one that cannot be written fails the copies of its fetch). The book is locked only to read the queries
/// and to install an answer, never across a request: the record and `record_file`, or the page into `answers.entry`
/// when the status holds `search-entry 200`, else `answers.search` (and `answers.tagged` too when the status holds
/// `search-tagged 200`), each `Pending { Stale(_) }` state of that file's
/// lookups becoming `Answered { status: 200 }`. A copy that failed sets its file's lookups present in the book to
/// `Pending { Stale(<first failed file of its fetch>) }`, so the next round asks them again. A record fetched again
/// sets its states with `answer_record` in place of the flip above (each season merged answered 200, one TMDb
/// answered 404 or the record no longer lists answered 404), and once it is installed `lookup-status.txt` is written
/// from the book with `status_file` over `chain_inputs`, the book locked (PR #15 review round 1, R4); a `review.json`
/// that cannot be read leaves that file as it was and adds its sentence to `failed` (T34-E20).
///
/// PR #15 review round 1, R2 (the owner's ruling): a TV refetch that stopped at a pending season still writes both
/// record files and installs the record with the seasons it merged; the pending season and each after it stay
/// `Pending` with its reason (owed), each with its sentence in `owed`. When no record copy is listed and the book owes
/// seasons, those seasons alone are asked with `refetch_seasons` before anything else, each one merged spliced into
/// `record_file` and `tmdb-record.json` written from it (its `fetched_at` stays the record's), the states set as
/// above, each season still pending in `owed`, and the status file written; a file that cannot be written is in
/// `failed`. `fetched` holds the listed copies written again, in `TMDB_COPIES` order.
///
/// What the book owes is `owed_by_book`'s, given the seasons `plan` names (`plan_seasons`), so a season the plan
/// names that the book never asked is owed too. A plan that names another show than the book's record owes none of
/// its seasons, as after an answer that named another show (phase 4 pull request 3, Task 7); a plan that names no
/// show yet owes them. The book is taken as `owed_check` says: with `OwedCheck::TryLock` a round that holds the book
/// asks the seasons itself, so the path is skipped; with `OwedCheck::Wait` the check waits for that round (Ruling
/// RR1-R2b). Def: T4-9. Use: T4-9.
pub(crate) fn refetch_stale(
    job_dir: &Path,
    plan: Option<&Plan>,
    lookups: &Mutex<LookupBook>,
    http: &dyn HttpTransport,
    token: Option<&str>,
    today: &str,
    owed_check: OwedCheck,
) -> Refetched {
    let status = fs::read_to_string(job_dir.join("lookup-status.txt")).unwrap_or_default();
    let copies = stale_copies(&status, &|file| fs::read(job_dir.join(file)).ok(), true, today);
    let lock = || lookups.lock().unwrap_or_else(PoisonError::into_inner);
    let listed = |file: &str| copies.iter().any(|copy| copy.file == file);
    let record_listed = RECORD_COPIES.iter().any(|file| listed(file));
    // The plan's seasons are its show's: none are owed when the plan names another show than the book's record, as
    // after an answer that named another (phase 4 pull request 3, Task 7). A plan with no show yet owes them.
    let named = |book: &LookupBook| -> Vec<u32> {
        let show = book.answers.record.as_ref().map(|record| record.identity);
        let same_show = |plan: &&Plan| plan.identity.tmdb.map_or(true, |id| Some(id) == show);
        plan.filter(same_show).map(plan_seasons).unwrap_or_default()
    };
    let owed_seasons = if record_listed {
        None
    } else if owed_check == OwedCheck::Wait {
        let book = lock();
        owed_by_book(&book, &named(&book))
    } else {
        match lookups.try_lock() {
            Ok(book) => owed_by_book(&book, &named(&book)),
            Err(TryLockError::Poisoned(poisoned)) => {
                let book = poisoned.into_inner();
                owed_by_book(&book, &named(&book))
            }
            Err(TryLockError::WouldBlock) => None,
        }
    };
    let mut done = Refetched::default();
    if copies.is_empty() && owed_seasons.is_none() {
        return done;
    }
    // The status file this writes names the reviewed identity's record while the record is not in hand (T34-R14). When
    // the answers cannot be read, the status file is not written, so it never names another film's record (T34-E20),
    // and the sentence joins `failed`.
    let answers = reviewed_identity(job_dir);
    let reviewed = answers.as_ref().ok().copied().flatten();
    let inputs = chain_inputs(job_dir).ok().map(|inputs| ChainInputs { reviewed, ..inputs });
    let name = inputs.as_ref().and_then(|inputs| inputs.name.clone());
    let mut failed: BTreeMap<&str, PendingReason> = BTreeMap::new();
    let mut installed = false;
    let mut write_failed = Vec::new();
    if let Some((mut record, mut file, seasons)) = owed_seasons {
        let fetched = refetch_seasons(http, token, &mut record, &mut file, &seasons);
        let written = if fetched.merged.is_empty() {
            Ok(())
        } else {
            write_copies(job_dir, &[json_file("tmdb-record.json", &file)])
        };
        match written {
            Ok(()) => {
                let mut book = lock();
                if !fetched.merged.is_empty() {
                    book.answers.record = Some(record);
                    book.record_file = Some(file);
                }
                answer_seasons(&mut book, &fetched);
                installed = true;
                done.seasons = fetched.merged.clone();
                done.owed = owed_sentences(&fetched);
            }
            Err(reason) => write_failed.push(reason_text(&reason)),
        }
    }
    if record_listed {
        let identity = plan.and_then(|plan| plan.identity.tmdb).or_else(|| status_record(&status));
        let season = name.as_ref().and_then(|name| name.season);
        let chain = Seasons::Chain { season, plan: plan.map(plan_seasons).unwrap_or_default() };
        let fetched = match identity {
            None => Err(PendingReason::Unparsed("no TMDb ID names the record".to_string())),
            Some(id) => refetch_record(http, token, id, chain, today),
        };
        let fetched = fetched.and_then(|refetched| write_copies(job_dir, &refetched.files).map(|()| refetched));
        match fetched {
            Ok(RecordRefetch { record, files, seasons }) => {
                let saved = files.iter().find(|file| file.name == "tmdb-record.json");
                let record_file = saved.and_then(|file| serde_json::from_slice(&file.bytes).ok());
                let mut book = lock();
                book.answers.record = Some(record);
                book.record_file = record_file;
                answer_record(&mut book, &seasons);
                installed = true;
                done.owed = owed_sentences(&seasons);
            }
            Err(reason) => {
                for file in RECORD_COPIES.into_iter().filter(|file| listed(file)) {
                    failed.insert(file, reason.clone());
                }
            }
        }
    }
    if listed(SEARCH_COPY) {
        let saved = read_json(&job_dir.join(SEARCH_COPY));
        let saved = saved.as_ref().and_then(|saved| saved["queries"].as_array()).map(Vec::as_slice).unwrap_or_default();
        let mut queries: Vec<String> = saved.iter().filter_map(|query| query.as_str().map(str::to_string)).collect();
        if queries.is_empty() {
            queries = search_queries(&lock().lookup_inputs(name.as_ref()));
        }
        let fetched = refetch_search(http, token, &queries, today)
            .and_then(|(page, file)| write_copies(job_dir, std::slice::from_ref(&file)).map(|()| page));
        match fetched {
            Ok(page) => {
                let answered = |key: &str| {
                    status.lines().any(|line| {
                        let words: Vec<&str> = line.split_whitespace().collect();
                        words.first() == Some(&key) && words.last() == Some(&"200")
                    })
                };
                let mut book = lock();
                if answered("search-entry") {
                    book.answers.entry = Some(page);
                } else {
                    // The page merges both queries, and merge_pages of a page with itself is the page (J8), as
                    // rebuild_book reads a `search-tagged 200` line.
                    if answered("search-tagged") {
                        book.answers.tagged = Some(page.clone());
                    }
                    book.answers.search = Some(page);
                }
                answer_stale(&mut book, SEARCH_COPY);
            }
            Err(reason) => {
                failed.insert(SEARCH_COPY, reason);
            }
        }
    }
    let written = copies.iter().filter(|copy| !failed.contains_key(copy.file));
    done.fetched = written.map(|copy| copy.file.to_string()).collect();
    let mut status_error = None;
    {
        let mut book = lock();
        let mut marked: BTreeMap<Lookup, &str> = BTreeMap::new();
        for copy in copies.iter().filter(|copy| failed.contains_key(copy.file)) {
            for lookup in book.states.keys().filter(|lookup| copy_holds(copy.file, **lookup)) {
                marked.entry(*lookup).or_insert(copy.file);
            }
        }
        for (lookup, file) in marked {
            book.states.insert(lookup, LookupState::Pending { reason: PendingReason::Stale(file.to_string()) });
        }
        if installed && answers.is_ok() {
            status_error = write_status(job_dir, &book, inputs.as_ref()).err();
        }
    }
    done.failed = write_failed;
    done.failed.extend(
        copies.iter().filter_map(|copy| failed.get(copy.file).map(|reason| stale_sentence(job_dir, copy, reason))),
    );
    done.failed.extend(status_error);
    if let Err(error) = answers {
        done.failed.push(format!("{error}; the lookup status was not written from this refetch"));
    }
    done
}

/// The files `record`'s job put in the library: each title's `in_library` (ruling T33-R4). Def: T33-8.
pub(crate) fn own_files(record: &JobRecord) -> Vec<FiledFile> {
    record.titles.iter().filter_map(|title| title.in_library.clone()).collect()
}

/// Whether the file at `path` is one the job put in the library: an entry of `own` names `path` (`same_path`, which
/// ignores letter case) and `path` is a regular file of that entry's size and modification time in whole seconds. A
/// path no entry names is not read. A missing file, a folder and any difference are `Ok(false)`; any other read error
/// is the Err (ruling T33-R4). The path is read without following a link, so a link there is never own (T33-E12).
/// Def: T33-8.
pub(crate) fn is_own(path: &Path, own: &[FiledFile]) -> io::Result<bool> {
    let shown = path.to_string_lossy();
    let named: Vec<&FiledFile> = own.iter().filter(|entry| same_path(&entry.path, &shown)).collect();
    if named.is_empty() {
        return Ok(false);
    }
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !meta.is_file() {
        return Ok(false);
    }
    let modified = meta.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
    let mtime_unix = modified.map_or(0, |at| at.as_secs());
    Ok(named.iter().any(|entry| entry.size == meta.len() && entry.mtime_unix == mtime_unix))
}

/// Whether a file of the job can be filed at `path` under a copy number: nothing is there, or the job's own file is
/// (`is_own` over `own`; design part 7, Z26). Another file, a folder and a link take the path. Any read error but
/// NotFound is the Err. Def: the review page's answers, task 5. Use: Decide's `free_copy`, and the name that the review
/// document gives a second file.
pub(crate) fn is_free(path: &Path, own: &[FiledFile]) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
        Ok(_) => is_own(path, own),
    }
}

/// How `place_with` put the partial file at the final path. Def: T33-10.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Placed {
    /// The path was free and the partial file was renamed into it.
    Renamed,
    /// The path held the job's own file, which the partial file replaced (ruling T33-R5).
    ReplacedOwn,
}

/// Why `place_with` did not put the partial file at the final path. Def: T33-10.
#[derive(Debug)]
pub(crate) enum NotPlaced {
    /// Something that is not the job's own file is at the final path.
    Taken,
    /// The rename failed for another reason.
    Failed(io::Error),
    /// The file there is the job's own, and the replacing rename failed.
    ReplaceFailed(io::Error),
}

/// `rename(partial, target)`, which never replaces. On `AlreadyExists`, when `is_own(target, own)`, `replace(partial,
/// target)`. An `is_own` that cannot read the file is `Failed`.
///
/// Ruling T33-R5: `is_own` reads `target` immediately before the replacing rename, so only a file the job put there is
/// ever replaced (design part 4). A file that takes its place between the two, a few milliseconds, is replaced. A
/// replace that fails leaves both files as they were. Def: T33-10.
pub(crate) fn place_with(
    partial: &Path,
    target: &Path,
    own: &[FiledFile],
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
    replace: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<Placed, NotPlaced> {
    match rename(partial, target) {
        Ok(()) => Ok(Placed::Renamed),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => match is_own(target, own) {
            Ok(true) => replace(partial, target).map(|()| Placed::ReplacedOwn).map_err(NotPlaced::ReplaceFailed),
            Ok(false) => Err(NotPlaced::Taken),
            Err(error) => Err(NotPlaced::Failed(error)),
        },
        Err(error) => Err(NotPlaced::Failed(error)),
    }
}

/// What `settle_earlier` did with a title's earlier library file. Def: T33-10.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Earlier {
    /// The earlier file is at the path the title is filed at now.
    Same,
    /// The earlier file was still the job's own and was removed.
    Deleted,
    /// The earlier file is no longer there (ruling T33-E20).
    Gone,
    /// The earlier file was left where it is, and why.
    Kept(String),
}

/// What becomes of a title's earlier library file once the title is filed at `filed_path`: `Same` when it is that
/// path; `Deleted` when it was still the job's own and was removed; `Gone` when it is not there; `Kept(why)` when it
/// no longer matches its record (`it no longer matches the job's record`) or could not be read or removed (the
/// error's text).
///
/// Ruling T33-R6 and T33-E20 (it amends T33-E4): a file that is gone is `Gone`, read once before `is_own`, which reads
/// the file again immediately before the delete. The folder the delete leaves empty is not touched here: the caller
/// removes it with `remove_emptied` (Z4-16, T43-R20). The caller asks `reach` of the file's library root first, so a
/// NotFound here is a file gone. Def: T33-10. Changed: phase 4 pull request 3, Task 9.
pub(crate) fn settle_earlier(earlier: &FiledFile, filed_path: &str) -> Earlier {
    if same_path(&earlier.path, filed_path) {
        return Earlier::Same;
    }
    settle_unwanted(earlier)
}

/// `settle(earlier)`, unless `earlier`'s path is the final path of a wanted title in this run: one of `finals`, each a
/// title's key and final path, compared with `same_path`. Then nothing is read or deleted, and the Err is that title's
/// key: that title's file is there, or will be. So two titles that trade paths never delete a file the job has just
/// filed, though its size and second match the other title's record (T34-R15). Def: phase 3 pull request 4, Task 8.
pub(crate) fn settle_unless_filed_there(
    earlier: &FiledFile,
    finals: &[(String, String)],
    settle: impl FnOnce(&FiledFile) -> Earlier,
) -> Result<Earlier, String> {
    match finals.iter().find(|(_, path)| same_path(&earlier.path, path)) {
        Some((key, _)) => Err(key.clone()),
        None => Ok(settle(earlier)),
    }
}

/// What becomes of the filed file `earlier` of a title that is no longer wanted (T34-R15), and the second half of
/// `settle_earlier`: `Deleted` when it was still the job's own (`is_own`) and was removed; `Gone` when it is not there;
/// `Kept(why)` when it no longer matches its record (`it no longer matches the job's record`; a link there never
/// does) or could not be read or removed (the error's text). Never `Same`. The file is read once before `is_own`,
/// which reads it again immediately before the delete. The caller asks `reach` of the file's library root first, so a
/// NotFound here is a file gone. The folder the delete leaves empty is not touched here: the caller removes it with
/// `remove_emptied` (Z4-16, T43-R20). Def: phase 3 pull request 4, Task 8. Changed: phase 4 pull request 3, Task 9.
pub(crate) fn settle_unwanted(earlier: &FiledFile) -> Earlier {
    let path = Path::new(&earlier.path);
    match fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Earlier::Gone,
        Err(error) => return Earlier::Kept(error.to_string()),
    }
    match is_own(path, std::slice::from_ref(earlier)) {
        Ok(true) => match fs::remove_file(path) {
            Ok(()) => Earlier::Deleted,
            Err(error) => Earlier::Kept(error.to_string()),
        },
        Ok(false) => Earlier::Kept("it no longer matches the job's record".to_string()),
        Err(error) => Earlier::Kept(error.to_string()),
    }
}

/// Z4-16, T43-R20: after the job's own file `old` was deleted, removes `old`'s folder and then the folder above it
/// with `fs::remove_dir`, each only while it is strictly below `root`. Stops at the first folder that is not removed.
/// Returns the folders removed and, for an error other than a folder that holds something or is gone, its text.
///
/// Nothing is listed: the call itself refuses a folder that holds anything, a media server's own files included, and
/// such a folder, or one that is gone, ends the walk with no error (`io::ErrorKind`, never the error's text). "Below
/// `root`" is `settings::path_inside` and not `same_path`, so a root written in another letter case or with a trailing
/// separator is still the root. A folder that is a symbolic link, or on Windows any reparse point, ends the walk
/// quietly too, and is not removed (T43-E57). Def: phase 4 pull request 3, Task 9. Changed: the final review's fix
/// wave.
pub(crate) fn remove_emptied(old: &Path, root: &Path) -> (Vec<PathBuf>, Option<String>) {
    let root = root.to_string_lossy();
    let mut removed = Vec::new();
    let mut folder = old.parent();
    while let Some(dir) = folder.filter(|_| removed.len() < 2) {
        let shown = dir.to_string_lossy();
        if !path_inside(&shown, &root) || same_path(&shown, &root) {
            break;
        }
        // A link is never removed, whatever it points at (T43-E57): it ends the walk as a folder that holds
        // something does. An error reading it ends the walk as `remove_dir`'s would.
        match fs::symlink_metadata(dir) {
            Ok(found) if is_link(&found) => break,
            Ok(_) => {}
            Err(error) if left_quietly(error.kind()) => break,
            Err(error) => return (removed, Some(error.to_string())),
        }
        match fs::remove_dir(dir) {
            Ok(()) => removed.push(dir.to_path_buf()),
            Err(error) if left_quietly(error.kind()) => break,
            Err(error) => return (removed, Some(error.to_string())),
        }
        folder = dir.parent();
    }
    (removed, None)
}

/// Whether `found` is a symbolic link, or on Windows any reparse point (a junction or a directory link): the folder
/// it stands for may hold files elsewhere, and `remove_dir` would remove the link itself.
fn is_link(found: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        /// `FILE_ATTRIBUTE_REPARSE_POINT`.
        const REPARSE_POINT: u32 = 0x400;
        if found.file_attributes() & REPARSE_POINT != 0 {
            return true;
        }
    }
    found.file_type().is_symlink()
}

/// Whether `remove_dir`'s error is a folder that holds something or is gone: `DirectoryNotEmpty`, `AlreadyExists`
/// (POSIX allows EEXIST for a folder that holds something) or `NotFound`.
fn left_quietly(kind: io::ErrorKind) -> bool {
    matches!(kind, io::ErrorKind::DirectoryNotEmpty | io::ErrorKind::AlreadyExists | io::ErrorKind::NotFound)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_clients::{PendingReason, RecordedTransport};
    use lazymkv_core::naming::join;
    use lazymkv_core::record::JOB_FORMAT;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    /// T44-R15: the job's state.json is `planned` when it holds a plan, and `again` as before.
    #[test]
    fn a_job_state_file_is_planned_only_when_it_holds_a_plan() {
        let s = Scratch::new("replay-planned");
        let given = |name: &str, text: &str| {
            s.write(&format!("{name}/state.json"), text);
            replay_options(&s.0.join(name))
        };
        let state = |name: &str| s.0.join(name).join("state.json");
        let with_plan = given("plan", r#"{"plan": {}}"#);
        assert_eq!((with_plan.planned, with_plan.again), (Some(state("plan")), Some(state("plan"))));
        for (name, text) in [("null", r#"{"plan": null}"#), ("none", "{}"), ("junk", "not json")] {
            let options = given(name, text);
            assert_eq!((options.planned, options.again), (None, Some(state(name))), "{name}");
        }
        assert_eq!(replay_options(&s.0.join("absent")).planned, None);
    }

    /// KP3-E8: settings.json is named also when it is not there, so that its reader refuses it by name. Every other
    /// file is given only when it is there.
    #[test]
    fn a_missing_job_settings_file_is_still_named_in_the_replay() {
        let s = Scratch::new("replay-settings");
        s.write("given/settings.json", "{}");
        for name in ["given", "absent"] {
            let found = replay_options(&s.0.join(name));
            assert_eq!(found.settings, Some(s.0.join(name).join("settings.json")), "{name}");
            let others = [
                found.tmdb_search, found.tmdb_record, found.remembered, found.overrides, found.again, found.sessions,
                found.planned,
            ];
            assert!(others.iter().all(Option::is_none), "{name}: {others:?}");
        }
    }

    /// Z4-2, T42-R20: a job folder's sessions.json that does not read is left out of the replay, so no job fails.
    #[test]
    fn a_damaged_job_sessions_file_is_left_out_of_the_replay() {
        let s = Scratch::new("replay-sessions");
        let given = |name: &str, text: &str| {
            s.write(&format!("{name}/sessions.json"), text);
            replay_options(&s.0.join(name)).sessions
        };
        assert_eq!(given("not-json", "not json"), None);
        assert_eq!(given("other", r#"{"format": "lazymkv sessions v2", "sessions": []}"#), None);
        assert_eq!(replay_options(&s.0.join("absent")).sessions, None);
        let good = given("good", r#"{"format": "lazymkv sessions v1", "sessions": []}"#);
        assert_eq!(good, Some(s.0.join("good").join("sessions.json")));
    }

    #[test]
    fn the_slot_is_granted_to_the_oldest_ejected_job() {
        let mut slots = SlotQueue::new(1);
        slots.join("b-1");
        slots.join("a-1");
        slots.join("b-1");
        assert!(slots.queued().eq(["b-1", "a-1"]));
        assert_eq!(slots.next(), Some("b-1".to_string()));
        slots.grant("b-1");
        assert!(slots.queued().eq(["a-1"]), "its holder waits no more");
        assert_eq!(slots.next(), None);
        assert!(!slots.after("b-1", &State::Remuxing));
        assert!(slots.after("b-1", &State::Filed));
        assert_eq!(slots.next(), Some("a-1".to_string()));
    }

    #[test]
    fn places_shows_the_holders_and_the_line_in_order() {
        let mut slots = SlotQueue::new(2);
        let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<String>>();
        slots.seed(&ids(&["b-1", "a-1"]), &ids(&["d-1", "c-1"]));
        let places = Places { count: 2, holders: ids(&["b-1", "a-1"]), queue: ids(&["d-1", "c-1"]) };
        assert_eq!(slots.places(), places);
    }

    #[test]
    fn the_slot_is_held_through_a_wait_entered_after_the_grant() {
        let mut slots = SlotQueue::new(1);
        slots.join("a-1");
        slots.grant("a-1");
        assert!(!slots.after("a-1", &State::AwaitingSpace { return_to: Box::new(State::Decided { approved: None }) }));
        assert!(slots.after("a-1", &State::NeedsReview { held: lazymkv_core::job::Held::DispositionGate }));
    }

    #[test]
    fn a_partial_file_is_named_by_job_and_title_key() {
        assert_eq!(partial_path("/lib/Movies", "abc-1", "t00-00800"), std::path::Path::new("/lib/Movies/.lazymkv-partial/abc-1-t00-00800.mkv.partial"));
    }

    /// Ruling T33-R4: the job's own file is the file at an `in_library` path with that entry's size and modification
    /// time in whole seconds.
    #[test]
    fn a_file_is_the_jobs_own_only_at_its_path_size_and_time() {
        let s = Scratch::new("own-file");
        let file = s.write_path("Movies/Synthetic Movie (2001)/film.mkv", "sixteen bytes!!!");
        let mtime = fs::metadata(&file).unwrap().modified().unwrap();
        let mtime_unix = mtime.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let entry = |path: &str, size: u64, mtime_unix: u64| FiledFile { path: path.to_string(), size, mtime_unix };
        let shown = file.to_str().unwrap();
        let named = |own: Vec<FiledFile>| is_own(&file, &own).unwrap();
        assert!(named(vec![entry(shown, 16, mtime_unix)]));
        // The same path in another letter case is the same path.
        let upper = format!("{}/FILM.MKV", file.parent().unwrap().to_str().unwrap());
        assert!(named(vec![entry(&upper, 16, mtime_unix)]));
        // Any entry of several can name it.
        assert!(named(vec![entry("/elsewhere/other.mkv", 16, mtime_unix), entry(shown, 16, mtime_unix)]));
        // One byte more, a time one second later, a path no entry names, and no entry at all are not own.
        assert!(!named(vec![entry(shown, 17, mtime_unix)]));
        assert!(!named(vec![entry(shown, 16, mtime_unix + 1)]));
        assert!(!named(vec![entry("/elsewhere/other.mkv", 16, mtime_unix)]));
        assert!(!named(vec![]));
        // A file that is gone is not own, and is not an error.
        let gone = file.with_file_name("gone.mkv");
        assert!(!is_own(&gone, &[entry(gone.to_str().unwrap(), 16, mtime_unix)]).unwrap());
        // A folder at the path is not own, even with a matching size and time.
        let folder = s.0.join("Movies/Synthetic Movie (2001)/folder.mkv");
        fs::create_dir_all(&folder).unwrap();
        let meta = fs::metadata(&folder).unwrap();
        let folder_time = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert!(!is_own(&folder, &[entry(folder.to_str().unwrap(), meta.len(), folder_time)]).unwrap());
    }

    /// Ruling T33-E12: a link at a recorded path is never the job's own, even to a file of the recorded size and time.
    #[cfg(unix)]
    #[test]
    fn a_link_at_a_recorded_path_is_not_the_jobs_own() {
        let s = Scratch::new("own-link");
        let target = s.write_path("elsewhere/film.mkv", "sixteen bytes!!!");
        let link = s.0.join("Movies/film.mkv");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let recorded = FiledFile { path: link.to_str().unwrap().to_string(), ..filed_as(&target, 0) };
        assert!(!is_own(&link, &[recorded]).unwrap());
    }

    fn an_entry(path: &str) -> FiledFile {
        FiledFile { path: path.to_string(), size: 1, mtime_unix: 2 }
    }

    fn a_title(key: &str, in_library: Option<FiledFile>) -> TitleRecord {
        TitleRecord {
            key: key.to_string(), scan_title: 0, rip_index: None, attempts: 0, verified: false, verify_failures: 0,
            read_errors: vec![], rip_reviews: vec![], decision: None, filed: None, in_library, rip_started_ms: None,
            copy_index: None,
            read_failures: 0,
            left_out: None,
        }
    }

    /// The record of a job with `titles` that was never filed.
    fn a_record(titles: Vec<TitleRecord>) -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(),
            id: "abc-1".to_string(),
            fingerprint: "ABC".to_string(),
            disc_id: None,
            drive: "tok0".to_string(),
            created_unix: 1,
            updated_unix: 2,
            state: State::Filed,
            message: None,
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan: None,
            titles,
            filed_unix: None,
            collisions: vec![],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    #[test]
    fn the_own_files_of_a_job_are_its_titles_in_library_entries() {
        let titles = vec![
            a_title("t00", Some(an_entry("/lib/a.mkv"))),
            a_title("t01", None),
            a_title("t02", Some(an_entry("/lib/b.mkv"))),
        ];
        let record = JobRecord { filed_unix: Some(3), ..a_record(titles) };
        assert_eq!(own_files(&record), vec![an_entry("/lib/a.mkv"), an_entry("/lib/b.mkv")]);
    }

    /// `library_facts` over shares that answer at once, its Err as its sentence.
    fn facts(path: &NamedPath, style: EditionStyle, own: &[FiledFile]) -> Result<LibraryFacts, String> {
        let shares: Arc<dyn ShareConnector> = Arc::new(lazymkv_platform::fakes::FakeShares::new());
        library_facts(&shares, path, style, own, false).map_err(|error| {
            assert!(!error.timed_out, "{error:?}");
            error.message
        })
    }

    /// B1, T35-E28: a film folder whose listing does not answer within the share limit is an Err with sentence 17
    /// for the folder and `timed_out` set, which Decide classes as a lost share; the gate is released after.
    #[test]
    fn a_film_folder_listing_that_does_not_answer_is_told_apart() {
        let s = Scratch::new("unanswered-film");
        let path = film_path(&s.0);
        let fake = Arc::new(lazymkv_platform::fakes::FakeShares::new());
        let limit = std::time::Duration::from_millis(100);
        let shares: Arc<dyn ShareConnector> = Arc::new(lazymkv_platform::Bounded::new(Arc::clone(&fake) as _, limit));
        let gate = fake.stall_listings(&path.root);
        let error = library_facts(&shares, &path, EditionStyle::Jellyfin, &[], false).unwrap_err();
        gate.release();
        let message = format!("{} did not answer within 0.1 s", s.0.join(&path.components[0]).display());
        assert_eq!(error, Unlisted { message, timed_out: true });
    }

    fn film_path(root: &std::path::Path) -> NamedPath {
        let folder = "Synthetic Movie (2001) {tmdb-900001}".to_string();
        let components = vec![folder.clone(), format!("{folder} - 1080p.mkv")];
        let root = root.to_str().unwrap().to_string();
        NamedPath { path: join(&root, &components), root, components }
    }

    #[test]
    fn an_edition_named_file_in_the_film_folder_sets_folder_has_edition_named_file() {
        let s = Scratch::new("edition-facts");
        let path = film_path(&s.0);
        let folder = path.components[0].clone();
        s.write(&format!("{folder}/{folder} - 2160p Extended Cut.mkv"), "x");
        s.write(&format!("{folder}/{folder} - 1080p 2.mkv"), "x");
        s.write(&format!("{folder}/poster.jpg"), "x");
        assert_eq!(
            facts(&path, EditionStyle::Jellyfin, &[]).unwrap(),
            LibraryFacts {
                folder_has_edition_named_file: true,
                earlier_edition_names: [("extended cut".to_string(), "Extended Cut".to_string())].into(),
                path_collision: false,
                copy_labels_taken: 0,
            }
        );
        assert_eq!(facts(&path, EditionStyle::Combined, &[]).unwrap(), LibraryFacts::default());
    }

    #[test]
    fn an_earlier_copy_without_an_edition_is_the_theatrical_cut_and_a_collision() {
        let s = Scratch::new("theatrical-facts");
        let path = film_path(&s.0);
        let folder = path.components[0].clone();
        s.write(&format!("{folder}/{}", path.components[1]), "x");
        s.write(&format!("{folder}/{folder} - 2160p Theatrical Cut {{edition-Theatrical Cut}}.mkv"), "x");
        let facts = facts(&path, EditionStyle::Combined, &[]).unwrap();
        assert!(facts.path_collision && facts.folder_has_edition_named_file);
        assert_eq!(facts.earlier_edition_names, [("theatrical".to_string(), String::new())].into());
    }

    #[test]
    fn a_missing_film_folder_gives_no_facts() {
        let s = Scratch::new("no-film-folder");
        assert_eq!(facts(&film_path(&s.0), EditionStyle::Jellyfin, &[]).unwrap(), LibraryFacts::default());
    }

    /// Ruling W22: a film folder that cannot be listed is an error naming it, not a folder holding nothing. A regular
    /// file stands where the folder goes, so the read fails on every system with an error other than NotFound.
    #[test]
    fn a_film_folder_that_cannot_be_listed_is_an_error_naming_it() {
        let s = Scratch::new("unlistable-film");
        let path = film_path(&s.0);
        let folder = s.0.join(&path.components[0]);
        std::fs::write(&folder, b"").unwrap();
        let error = facts(&path, EditionStyle::Jellyfin, &[]).unwrap_err();
        assert!(error.starts_with(&format!("the library folder {} could not be read: ", folder.display())), "{error}");
    }

    /// An episode's final path under `root`: `<show>/Season 01/<show stem> - S01E01 - First.mkv` (all made up).
    fn episode_path(root: &std::path::Path) -> NamedPath {
        let show = "Stand-in Show (2011) {tmdb-900201}".to_string();
        let components = vec![show, "Season 01".to_string(), "Stand-in Show (2011) - S01E01 - First.mkv".to_string()];
        let root = root.to_str().unwrap().to_string();
        NamedPath { path: join(&root, &components), root, components }
    }

    /// The show folder of `path` holding a loose file with a cut's name (an edition, as a film folder's would be) and a
    /// season folder holding another episode.
    fn show_folder_with_a_cut(s: &Scratch, path: &NamedPath) {
        let show = &path.components[0];
        s.write(&format!("{show}/{show} - 2160p Extended Cut.mkv"), "x");
        s.write(&format!("{show}/Season 01/Stand-in Show (2011) - S01E02 - Second.mkv"), "x");
    }

    /// T42-R17 (Z4-19): an episode's library read asks only whether its final path exists. The show folder is not
    /// listed, so a cut-named file in it gives no edition fact, and every fact but `path_collision` is its default.
    #[test]
    fn an_episode_reads_only_its_final_path() {
        let s = Scratch::new("episode-facts");
        let path = episode_path(&s.0);
        show_folder_with_a_cut(&s, &path);
        let shares: Arc<dyn ShareConnector> = Arc::new(lazymkv_platform::fakes::FakeShares::new());
        let read = |path: &NamedPath| library_facts(&shares, path, EditionStyle::Jellyfin, &[], true).unwrap();
        assert_eq!(read(&path), LibraryFacts::default());
        s.write(&path.components.join("/"), "x");
        assert_eq!(read(&path), LibraryFacts { path_collision: true, ..LibraryFacts::default() });
        assert_eq!(read_library_facts(&path, EditionStyle::Jellyfin, &[], true).unwrap(), read(&path));
    }

    /// T42-R17: a film's read is unchanged: it still lists the film's folder for the edition facts.
    #[test]
    fn a_films_library_read_is_unchanged() {
        let s = Scratch::new("film-facts-unchanged");
        let path = film_path(&s.0);
        let folder = path.components[0].clone();
        s.write(&format!("{folder}/{}", path.components[1]), "x");
        s.write(&format!("{folder}/{folder} - 2160p Extended Cut.mkv"), "x");
        let expected = LibraryFacts {
            folder_has_edition_named_file: true,
            earlier_edition_names: [
                ("extended cut".to_string(), "Extended Cut".to_string()),
                ("theatrical".to_string(), String::new()),
            ]
            .into(),
            path_collision: true,
            copy_labels_taken: 0,
        };
        assert_eq!(facts(&path, EditionStyle::Jellyfin, &[]).unwrap(), expected);
        assert_eq!(read_library_facts(&path, EditionStyle::Jellyfin, &[], false).unwrap(), expected);
    }

    /// The record of the file at `path` as File writes it (ruling T33-R4), its size `size_off` bytes larger.
    fn filed_as(path: &Path, size_off: u64) -> FiledFile {
        let meta = fs::metadata(path).unwrap();
        let mtime_unix = meta.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        FiledFile { path: path.to_str().unwrap().to_string(), size: meta.len() + size_off, mtime_unix }
    }

    /// Design part 7 (Z26): the job's own file at the final path is no collision and no earlier copy.
    #[test]
    fn the_jobs_own_file_at_the_final_path_is_no_collision() {
        let s = Scratch::new("own-final-path");
        let path = film_path(&s.0);
        let own = s.write_path(&format!("{}/{}", path.components[0], path.components[1]), "x");
        let facts = facts(&path, EditionStyle::Jellyfin, &[filed_as(&own, 0)]).unwrap();
        assert_eq!(facts, LibraryFacts::default());
    }

    /// Design part 7 (Z26): the job's own plain file is left out of the edition names; another job's edition stays.
    #[test]
    fn the_jobs_own_file_is_no_earlier_copy_for_the_edition_names() {
        let s = Scratch::new("own-edition-names");
        let path = film_path(&s.0);
        let folder = path.components[0].clone();
        let own = s.write_path(&format!("{folder}/{}", path.components[1]), "x");
        s.write(&format!("{folder}/{folder} - 1080p Director's Cut.mkv"), "x");
        let facts = facts(&path, EditionStyle::Jellyfin, &[filed_as(&own, 0)]).unwrap();
        assert!(!facts.path_collision);
        assert!(facts.folder_has_edition_named_file);
        assert_eq!(facts.earlier_edition_names, [("director's cut".to_string(), "Director's Cut".to_string())].into());
    }

    /// Ruling T33-R4: a file at a recorded path whose size differs from its record is not the job's own.
    #[test]
    fn a_file_at_the_recorded_path_that_does_not_match_counts_as_any_other_file() {
        let s = Scratch::new("own-mismatch");
        let path = film_path(&s.0);
        let file = s.write_path(&format!("{}/{}", path.components[0], path.components[1]), "x");
        let facts = facts(&path, EditionStyle::Jellyfin, &[filed_as(&file, 1)]).unwrap();
        assert!(facts.path_collision);
        assert_eq!(facts.earlier_edition_names, [("theatrical".to_string(), String::new())].into());
    }

    /// Ruling T33-E12: a link at the final path to a file of the recorded size and time is a collision.
    #[cfg(unix)]
    #[test]
    fn a_link_at_the_final_path_is_a_collision() {
        let s = Scratch::new("own-link-final");
        let path = film_path(&s.0);
        let target = s.write_path("elsewhere/film.mkv", "x");
        fs::create_dir_all(s.0.join(&path.components[0])).unwrap();
        std::os::unix::fs::symlink(&target, &path.path).unwrap();
        let recorded = FiledFile { path: path.path.clone(), ..filed_as(&target, 0) };
        assert!(facts(&path, EditionStyle::Jellyfin, &[recorded]).unwrap().path_collision);
    }

    /// A dangling link at the final path is a collision: the path is read without following the link, so Decide sees
    /// what File's rename that never replaces would meet.
    #[cfg(unix)]
    #[test]
    fn a_dangling_link_at_the_final_path_is_a_collision() {
        let s = Scratch::new("dangling-link-final");
        let path = film_path(&s.0);
        fs::create_dir_all(s.0.join(&path.components[0])).unwrap();
        std::os::unix::fs::symlink(s.0.join("nowhere/film.mkv"), &path.path).unwrap();
        assert!(facts(&path, EditionStyle::Jellyfin, &[]).unwrap().path_collision);
    }

    /// A library file `Film - 1080p.mkv` holding `bytes` in `<scratch>/library`, and the job's `replaced` folder
    /// (not made) in `<scratch>/staging`.
    fn aside(s: &Scratch, bytes: &[u8]) -> (PathBuf, PathBuf) {
        let library = s.0.join("library");
        std::fs::create_dir_all(&library).unwrap();
        let source = library.join("Film - 1080p.mkv");
        std::fs::write(&source, bytes).unwrap();
        (source, replaced_dir(s.0.join("staging").to_str().unwrap(), "job-1"))
    }

    /// Phase 3 design, part 6.7: the file is moved into `<staging>/<job>/replaced`, made for it, under its own name.
    #[test]
    fn a_replaced_file_is_moved_under_its_own_name_into_the_folder_made_for_it() {
        let s = Scratch::new("aside-own-name");
        let (source, folder) = aside(&s, b"owner's");
        assert!(folder.ends_with(Path::new("staging").join("job-1").join(REPLACED_FOLDER)));
        let moved = move_aside(&source, &folder).unwrap();
        assert_eq!(moved, folder.join("Film - 1080p.mkv"));
        assert_eq!(std::fs::read(&moved).unwrap(), b"owner's");
        assert!(!source.exists());
    }

    /// Phase 3 design, part 6.7: a name already taken in `replaced` gets ` 2`, ` 3` before the extension.
    #[test]
    fn a_name_taken_in_the_folder_gets_2_then_3_before_the_extension() {
        let s = Scratch::new("aside-taken");
        let (source, folder) = aside(&s, b"third");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("Film - 1080p.mkv"), b"first").unwrap();
        std::fs::write(folder.join("Film - 1080p 2.mkv"), b"second").unwrap();
        let moved = move_aside(&source, &folder).unwrap();
        assert_eq!(moved, folder.join("Film - 1080p 3.mkv"));
        assert_eq!(std::fs::read(folder.join("Film - 1080p.mkv")).unwrap(), b"first");
        assert_eq!(std::fs::read(folder.join("Film - 1080p 2.mkv")).unwrap(), b"second");
        assert_eq!(std::fs::read(&moved).unwrap(), b"third");
    }

    fn across_volumes(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::CrossesDevices))
    }

    /// Phase 3 design, part 6.7: a rename refused across volumes copies with `copy_checked`, then removes the source.
    #[test]
    fn across_volumes_the_file_is_copied_and_then_removed() {
        let s = Scratch::new("aside-volumes");
        let (source, folder) = aside(&s, b"owner's");
        let copy = |from: &Path, to: &Path| crate::staged::copy_checked(from, to);
        let moved = move_aside_with(&source, &folder, &across_volumes, &copy).unwrap();
        assert_eq!(std::fs::read(&moved).unwrap(), b"owner's");
        assert!(!source.exists());
    }

    /// Phase 3 design, part 6.7: a copy that fails leaves the source as it was and no partial copy in `replaced`, and
    /// its error names both paths.
    #[test]
    fn a_failed_copy_across_volumes_removes_its_partial_and_keeps_the_source() {
        let s = Scratch::new("aside-copy-fails");
        let (source, folder) = aside(&s, b"owner's");
        let copy = |_: &Path, to: &Path| -> io::Result<()> {
            let mut partial = to.as_os_str().to_os_string();
            partial.push(crate::staged::PARTIAL);
            std::fs::write(PathBuf::from(partial), b"own")?;
            Err(io::Error::other("disk full"))
        };
        let error = move_aside_with(&source, &folder, &across_volumes, &copy).unwrap_err();
        let to = folder.join("Film - 1080p.mkv");
        assert_eq!(error, format!("{} could not be moved to {}: disk full", source.display(), to.display()));
        assert_eq!(std::fs::read(&source).unwrap(), b"owner's");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    }

    /// Phase 3 design, part 6.7: any other rename error leaves the source as it was and names both paths; nothing is
    /// copied.
    #[test]
    fn another_rename_error_leaves_the_source_and_copies_nothing() {
        let s = Scratch::new("aside-refused");
        let (source, folder) = aside(&s, b"owner's");
        let refused = |_: &Path, _: &Path| -> io::Result<()> { Err(io::Error::other("access denied")) };
        let copy = |_: &Path, _: &Path| -> io::Result<()> { panic!("no copy after another error") };
        let error = move_aside_with(&source, &folder, &refused, &copy).unwrap_err();
        let to = folder.join("Film - 1080p.mkv");
        assert_eq!(error, format!("{} could not be moved to {}: access denied", source.display(), to.display()));
        assert_eq!(std::fs::read(&source).unwrap(), b"owner's");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    }

    #[test]
    fn a_put_back_landing_is_named_by_job_and_title_key() {
        assert_eq!(
            put_back_landing("/lib/Movies", "abc-1", "t00-00800"),
            Path::new("/lib/Movies/.lazymkv-partial/abc-1-t00-00800.put-back.partial")
        );
    }

    /// The landing of the put-backs below: `<scratch>/library` is the library root, the job `job-1`, the title `t00`.
    fn landing_of(s: &Scratch) -> PathBuf {
        put_back_landing(s.0.join("library").to_str().unwrap(), "job-1", "t00")
    }

    /// Ruling T33-R9: across volumes the put-back copies to the landing in the partial folder, made for it, and renames
    /// the landing in. A file named `<target>.partial` beside the library file is never written or removed, after a
    /// put-back that succeeds and after one whose copy fails.
    #[test]
    fn the_put_back_lands_in_the_partial_folder() {
        let s = Scratch::new("put-back-landing");
        let (target, folder) = aside(&s, b"owner's");
        let landing = landing_of(&s);
        let beside = target.with_file_name("Film - 1080p.mkv.partial");
        let moved = move_aside(&target, &folder).unwrap();
        std::fs::write(&beside, b"someone else's").unwrap();
        let rename = |from: &Path, to: &Path| {
            if from == moved {
                return Err(io::Error::from(io::ErrorKind::CrossesDevices));
            }
            lazymkv_platform::rename_no_replace(from, to)
        };
        // A copy that fails after writing its own partial: nothing of it is left, and the moved file is kept.
        let failing = |_: &Path, to: &Path| -> io::Result<()> {
            let mut partial = to.as_os_str().to_os_string();
            partial.push(crate::staged::PARTIAL);
            std::fs::write(PathBuf::from(partial), b"own")?;
            Err(io::Error::other("disk full"))
        };
        let error = put_back_with(&moved, &target, &landing, &rename, &failing).unwrap_err();
        assert_eq!(error, format!("{} could not be put back at {}: disk full", moved.display(), target.display()));
        assert_eq!(std::fs::read(&beside).unwrap(), b"someone else's");
        assert_eq!(std::fs::read(&moved).unwrap(), b"owner's");
        assert!(!target.exists());
        assert_eq!(std::fs::read_dir(landing.parent().unwrap()).unwrap().count(), 0);
        // A copy that succeeds goes to the landing, which is then renamed to the library path.
        let copied_to = std::cell::RefCell::new(Vec::new());
        let copy = |from: &Path, to: &Path| {
            copied_to.borrow_mut().push(to.to_path_buf());
            crate::staged::copy_checked(from, to)
        };
        put_back_with(&moved, &target, &landing, &rename, &copy).unwrap();
        assert_eq!(copied_to.into_inner(), [landing.clone()]);
        assert_eq!(std::fs::read(&target).unwrap(), b"owner's");
        assert_eq!(std::fs::read(&beside).unwrap(), b"someone else's");
        assert!(!moved.exists());
        assert!(!landing.exists());
        assert_eq!(std::fs::read_dir(landing.parent().unwrap()).unwrap().count(), 0);
    }

    /// Ruling T32-E22: across volumes a file that appeared at the library path is never replaced: the landing is
    /// removed, the moved file is kept, and the error names both paths.
    #[test]
    fn across_volumes_the_put_back_never_replaces_a_file_that_appeared() {
        let s = Scratch::new("put-back-appeared");
        let (target, folder) = aside(&s, b"owner's");
        let landing = landing_of(&s);
        let moved = move_aside(&target, &folder).unwrap();
        std::fs::write(&target, b"late").unwrap();
        let rename = |from: &Path, to: &Path| {
            if from == moved {
                return Err(io::Error::from(io::ErrorKind::CrossesDevices));
            }
            lazymkv_platform::rename_no_replace(from, to)
        };
        let copy = |from: &Path, to: &Path| crate::staged::copy_checked(from, to);
        let error = put_back_with(&moved, &target, &landing, &rename, &copy);
        let head = format!("{} could not be put back at {}: ", moved.display(), target.display());
        assert!(error.as_ref().unwrap_err().starts_with(&head), "{error:?}");
        assert_eq!(std::fs::read(&target).unwrap(), b"late");
        assert_eq!(std::fs::read(&moved).unwrap(), b"owner's");
        assert_eq!(std::fs::read_dir(landing.parent().unwrap()).unwrap().count(), 0);
        let library = std::fs::read_dir(target.parent().unwrap()).unwrap();
        let beside: Vec<_> = library.map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(beside.len(), 2, "{beside:?}");
        assert!(beside.contains(&PARTIAL_FOLDER.into()), "{beside:?}");
    }

    /// T34-R14: a refresh of a plan's identity passes the identity the job's answers hold, so a search that names
    /// another film does not replace it.
    #[test]
    fn a_refresh_keeps_an_identity_the_answers_hold() {
        use lazymkv_core::disc::disc;
        use lazymkv_core::lookup::tmdb::{parse_search, TmdbIdentity, TmdbKind};
        use lazymkv_core::lookup::IdentityStep;
        use lazymkv_core::plan::movie::LibraryFacts;
        use lazymkv_core::plan::{plan as make_plan, PlanInputs};
        use lazymkv_core::robot::parse;
        use lazymkv_core::settings::Settings;
        use lazymkv_core::testsupport::search_json;

        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/scan.txt");
        let typed = disc(&parse(&fs::read_to_string(scan).unwrap())).unwrap();
        let settings = Settings::default();
        let movie = |id| TmdbIdentity { kind: TmdbKind::Movie, id };
        let mut plan = make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("ABC"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &settings,
        })
        .unwrap();
        plan.identity.step = IdentityStep::TmdbOne;
        plan.identity.tmdb = Some(movie(900001));
        let job = Scratch::new("refresh-reviewed");
        job.write(
            "meta.json",
            concat!(
                r#"{"volume_label":"SYNTHETIC_MOVIE","format":"bluray","fingerprint":"ABC","disc_id":null,"#,
                r#""file_count":5,"total_bytes":1,"captured_unix":7}"#
            ),
        );
        let page = search_json(&[("movie", 900002, "Synthetic Movie", "Synthetic Movie", "2001-02-03")]);
        let mut book = LookupBook::default();
        book.answers.search = Some(parse_search(&page, "search").unwrap());
        let lookups = Mutex::new(book);
        let record = a_record(vec![]);
        // Without answers the search's film is the identity.
        let refreshed = refreshed_plan(&plan, &record, &job.0, &lookups, &settings).unwrap();
        assert_eq!(refreshed.identity.tmdb, Some(movie(900002)));
        assert_ne!(refreshed.identity.step, IdentityStep::Reviewed);
        // With an identity in review.json it is the reviewed one.
        job.write(
            "review.json",
            r#"{"format":"lazymkv review v1","overrides":{"identity":{"kind":"movie","id":900003}},"reviews":[]}"#,
        );
        let refreshed = refreshed_plan(&plan, &record, &job.0, &lookups, &settings).unwrap();
        assert_eq!((refreshed.identity.step, refreshed.identity.tmdb), (IdentityStep::Reviewed, Some(movie(900003))));
        // A file that cannot be read is an Err naming it, and no plan: the search's film does not replace the answer.
        job.write("review.json", "not json");
        let error = refreshed_plan(&plan, &record, &job.0, &lookups, &settings).unwrap_err();
        let path = job.0.join("review.json");
        assert!(error.starts_with(&format!("{}: ", path.display())), "{error}");
    }

    /// KP6-E22: a late answer names the extras of a job that has filed nothing yet. A scan that cannot be read leaves
    /// them without a name, and so does a job that was filed before: its files keep the names that they have.
    #[test]
    fn a_refresh_names_the_extras_until_something_is_filed() {
        use lazymkv_core::keep::todays_answers;
        use lazymkv_core::lookup::discdb::parse_dischash;
        use lazymkv_core::plan::{plan as make_plan, PlanInputs};

        let scenario = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-extras");
        let read = |name: &str| fs::read_to_string(scenario.join(name)).unwrap();
        let typed = disc(&parse(&read("scan.txt"))).unwrap();
        let mut keep = todays_answers();
        keep.set(lazymkv_core::keep::Key::Extras, Some("keep")).unwrap();
        let settings = Settings { keep: Some(keep), ..Settings::default() };
        let plan = make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("ABC"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &settings,
        })
        .unwrap();
        let names = |plan: &Plan| -> Vec<Option<String>> {
            let name = |role: &PlannedRole| match role {
                PlannedRole::Extra { name, .. } => name.clone(),
                _ => panic!("{role:?}"),
            };
            plan.extras().map(|extra| name(&extra.role)).collect()
        };
        assert_eq!(names(&plan), [None, None, None]);
        let mut book = LookupBook::default();
        book.answers.by_fingerprint = parse_dischash(&read("thediscdb-extras.json"), "test").unwrap();
        let lookups = Mutex::new(book);
        let job = Scratch::new("refresh-extras");
        job.write(
            "meta.json",
            concat!(
                r#"{"volume_label":"SYNTHETIC_MOVIE","format":"bluray","fingerprint":"ABC","disc_id":null,"#,
                r#""file_count":5,"total_bytes":1,"captured_unix":7}"#
            ),
        );
        let refreshed = |record: &JobRecord| {
            names(&refreshed_plan(&plan, record, &job.0, &lookups, &settings).unwrap())
        };
        let new = a_record(vec![a_title("t00-00800", None)]);
        assert_eq!(refreshed(&new), [None, None, None], "there is no scan");
        job.write("scan.txt", "no scan");
        assert_eq!(refreshed(&new), [None, None, None], "the scan has no title");
        job.write("scan.txt", read("scan.txt"));
        let named = [Some("Making the Movie".to_string()), Some("Teaser".to_string()), None];
        assert_eq!(refreshed(&new), named);
        let has_a_file = a_record(vec![a_title("t00-00800", Some(an_entry("/lib/a.mkv")))]);
        for filed in [has_a_file, JobRecord { filed_unix: Some(3), ..new }] {
            assert_eq!(refreshed(&filed), [None, None, None]);
        }
    }

    #[test]
    fn the_waiting_message_names_each_pending_lookup_and_its_reason() {
        let mut book = LookupBook::default();
        book.states.insert(Lookup::Dischash, LookupState::Pending { reason: PendingReason::Timeout });
        book.states.insert(Lookup::Discid, LookupState::Answered { status: 404 });
        book.states.insert(Lookup::Search, LookupState::Pending { reason: PendingReason::TokenRefused });
        book.states.insert(Lookup::Record, LookupState::Pending { reason: PendingReason::Status(503) });
        assert_eq!(
            waiting_message(&book),
            "dischash: no answer within 10 s; search: TMDb refused the token (HTTP 401); tmdb record: HTTP 503"
        );
        book.states.insert(Lookup::Dischash, LookupState::Pending { reason: PendingReason::Unparsed("x: bad".to_string()) });
        book.states.insert(Lookup::Search, LookupState::Pending { reason: PendingReason::NoToken });
        book.states.remove(&Lookup::Record);
        assert_eq!(waiting_message(&book), "dischash: x: bad; search: no tmdb_token is set");
    }

    #[test]
    fn the_waiting_message_names_a_tv_record_season() {
        let mut book = LookupBook::default();
        book.states.insert(Lookup::Season(2), LookupState::Pending { reason: PendingReason::Timeout });
        assert_eq!(lookup_word(Lookup::Season(2)), "season-2");
        assert_eq!(waiting_message(&book), "season-2: no answer within 10 s");
    }

    /// A slim copy of movie 900001 fetched on `date`.
    fn movie_copy(date: &str) -> String {
        format!(r#"{{"id": 900001, "title": "Synthetic Movie", "original_title": "Synthetic Movie", "release_date": "2001-02-03", "original_language": "en", "kind": "movie", "runtime": 119, "fetched_at": "{date}"}}"#)
    }

    /// A job folder whose status says the search and movie 900001 answered 200, with a slim tmdb-search.json fetched
    /// 2026-10-01 and each `(file, fetched_at)` of `copies` as a slim copy of movie 900001.
    fn stale_folder(copies: &[(&str, &str)]) -> Scratch {
        let s = Scratch::new("stale-folder");
        s.write("lookup-status.txt", "dischash 404\nsearch 200\ntmdb movie/900001 200\n");
        let page = r#"{"results": [{"media_type": "movie", "id": 900001, "title": "Synthetic Movie", "original_title": "Synthetic Movie", "release_date": "2001-02-03"}], "queries": ["Synthetic Movie"], "fetched_at": "2026-10-01"}"#;
        s.write("tmdb-search.json", page);
        for (file, date) in copies {
            s.write(file, movie_copy(date));
        }
        s
    }

    /// `refetch_stale` read as a Decide reads it: Ok holds the copies fetched again; Err the owed and failed sentences.
    fn decided(
        job_dir: &Path,
        plan: Option<&Plan>,
        lookups: &Mutex<LookupBook>,
        http: &dyn HttpTransport,
        token: Option<&str>,
        today: &str,
    ) -> Result<Vec<String>, String> {
        let refetched = refetch_stale(job_dir, plan, lookups, http, token, today, OwedCheck::TryLock);
        refetched.for_decide().map(|()| refetched.fetched)
    }

    fn lock(book: &Mutex<LookupBook>) -> std::sync::MutexGuard<'_, LookupBook> {
        book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn refetch_stale_of_fresh_copies_asks_nothing() {
        let s = stale_folder(&[("tmdb.json", "2026-10-01"), ("tmdb-record.json", "2026-10-01")]);
        let t = RecordedTransport::new();
        assert_eq!(decided(&s.0, None, &Mutex::default(), &t, None, "2026-10-23"), Ok(vec![]));
        assert!(t.requests().is_empty());
    }

    #[test]
    fn refetch_stale_names_each_copy_it_could_not_fetch() {
        let s = stale_folder(&[("tmdb.json", "2026-01-01")]); // tmdb-record.json deleted
        let (t, book) = (RecordedTransport::new(), Mutex::new(LookupBook::default()));
        lock(&book).states.insert(Lookup::Record, LookupState::Answered { status: 200 });
        let error = decided(&s.0, None, &book, &t, None, "2026-10-23").unwrap_err();
        assert_eq!(error, [
            "tmdb.json: the TMDb copy is more than six months old (fetched_at 2026-01-01) and could not be fetched again: no tmdb_token is set",
            "tmdb-record.json: the TMDb copy was deleted and could not be fetched again: no tmdb_token is set",
        ].join("; "));
        assert_eq!(lock(&book).states[&Lookup::Record], LookupState::Pending { reason: PendingReason::Stale("tmdb.json".into()) });
        assert!(t.requests().is_empty());
    }

    const TODAY: &str = "2026-10-23";
    const TOKEN: &str = "token-sentinel-5d2e";

    /// `stale_folder` with both record copies stale on `TODAY`, a meta.json, the answer of movie 900001's record, and
    /// the book a restart reads from it.
    fn stale_record_job() -> (Scratch, RecordedTransport, Mutex<LookupBook>) {
        let s = stale_folder(&[("tmdb.json", "2026-01-01"), ("tmdb-record.json", "2026-01-01")]);
        s.write(
            "meta.json",
            concat!(
                r#"{"volume_label":"SYNTHETIC_MOVIE","format":"bluray","fingerprint":"ABC","disc_id":null,"#,
                r#""file_count":5,"total_bytes":1,"captured_unix":7}"#
            ),
        );
        let t = RecordedTransport::new();
        let record = concat!(
            r#"{"id": 900001, "title": "Synthetic Movie", "original_title": "Synthetic Movie", "#,
            r#""release_date": "2001-02-03", "original_language": "en", "runtime": 119, "#,
            r#""external_ids": {"imdb_id": "tt0900001"}}"#
        );
        let (kind, id) = (lazymkv_core::lookup::tmdb::TmdbKind::Movie, 900001);
        let identity = lazymkv_core::lookup::tmdb::TmdbIdentity { kind, id };
        t.answer(&lazymkv_clients::record_url(identity), 200, record.as_bytes());
        let book = Mutex::new(crate::restart::rebuild_book(&s.0, TODAY));
        (s, t, book)
    }

    /// T34-E20: answers that cannot be read are said in `failed`, and the status file is left as it was.
    #[test]
    fn refetch_stale_says_when_the_answers_cannot_be_read_and_leaves_the_status_file() {
        let (s, t, book) = stale_record_job();
        s.write("review.json", "not json");
        // Lines out of order, which a status file written from the book would put right.
        s.write("lookup-status.txt", "tmdb movie/900001 200\ndischash 404\nsearch 200\n");
        let before = status_of(&s);
        let refetched = refetch_stale(&s.0, None, &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        assert_eq!(refetched.fetched, ["tmdb.json", "tmdb-record.json"]);
        let path = s.0.join("review.json");
        let [sentence] = refetched.failed.as_slice() else { panic!("{:?}", refetched.failed) };
        assert!(sentence.starts_with(&format!("{}: ", path.display())), "{sentence}");
        assert!(sentence.ends_with("the lookup status was not written from this refetch"), "{sentence}");
        assert!(refetched.for_plan().is_err() && refetched.for_decide().is_err());
        assert_eq!(status_of(&s), before);
    }

    /// The same refetch with readable answers (one that names an identity too) says nothing and writes the status.
    #[test]
    fn refetch_stale_with_readable_answers_writes_the_status_file() {
        let (s, t, book) = stale_record_job();
        s.write(
            "review.json",
            r#"{"format":"lazymkv review v1","overrides":{"identity":{"kind":"movie","id":900002}},"reviews":[]}"#,
        );
        let refetched = refetch_stale(&s.0, None, &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        assert_eq!(refetched.failed, Vec::<String>::new());
        assert_eq!(refetched.fetched, ["tmdb.json", "tmdb-record.json"]);
        assert_eq!(status_of(&s), "dischash 404\nsearch 200\ntmdb movie/900001 200\n");
    }
    const SHOW: lazymkv_core::lookup::tmdb::TmdbIdentity =
        lazymkv_core::lookup::tmdb::TmdbIdentity { kind: lazymkv_core::lookup::tmdb::TmdbKind::Tv, id: 1437 };

    /// A /tv/1437 answer listing `seasons`, two episodes each, without their episodes.
    fn show_body(seasons: &[u32]) -> String {
        let listed: Vec<Value> = seasons.iter().map(|n| serde_json::json!({"season_number": n, "episode_count": 2})).collect();
        serde_json::json!({"id": 1437, "name": "Firefly", "original_name": "Firefly", "first_air_date": "2002-09-20",
                           "original_language": "en", "external_ids": {"imdb_id": "tt0303461", "tvdb_id": 78874},
                           "seasons": listed})
        .to_string()
    }

    /// A /tv/1437/season/<n> answer with episodes 1 (44 minutes) and 2 (43 minutes).
    fn season_body(n: u32) -> String {
        serde_json::json!({"season_number": n, "episodes": [{"episode_number": 1, "name": "One", "runtime": 44},
                                                            {"episode_number": 2, "name": "Two", "runtime": 43}]})
        .to_string()
    }

    /// A job folder whose status says show 1437 and each of `seasons` answered 200, with both record copies fetched
    /// 2026-01-01 (stale on `TODAY`).
    fn stale_show(seasons: &[u32]) -> Scratch {
        let s = Scratch::new("stale-show");
        let lines: String = seasons.iter().map(|n| format!("season-{n} 200\n")).collect();
        s.write("lookup-status.txt", format!("dischash 404\n{lines}tmdb tv/1437 200\n"));
        for file in RECORD_COPIES {
            s.write(file, r#"{"id": 1437, "fetched_at": "2026-01-01"}"#);
        }
        s
    }

    /// The book a restart reads back from `s` on `TODAY`.
    fn rebuilt(s: &Scratch) -> Mutex<LookupBook> {
        Mutex::new(crate::restart::rebuild_book(&s.0, TODAY))
    }

    fn status_of(s: &Scratch) -> String {
        std::fs::read_to_string(s.0.join("lookup-status.txt")).unwrap()
    }

    const ANSWERED_200: LookupState = LookupState::Answered { status: 200 };
    const ANSWERED_404: LookupState = LookupState::Answered { status: 404 };

    /// PR #15 review round 1, R4: a season TMDb answers 404 on the refetch is answered 404, in the book and in
    /// lookup-status.txt, so a restart reads it so.
    #[test]
    fn a_season_answered_404_on_refetch_is_answered_404_and_written_so() {
        let s = stale_show(&[1, 2]);
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::record_url(SHOW), 200, show_body(&[1, 2]).as_bytes());
        t.answer(&lazymkv_clients::season_url(1437, 1), 200, season_body(1).as_bytes());
        t.answer(&lazymkv_clients::season_url(1437, 2), 404, b"{}");
        let book = rebuilt(&s);
        let fetched = decided(&s.0, None, &book, &t, Some(TOKEN), TODAY);
        assert_eq!(fetched, Ok(vec!["tmdb.json".to_string(), "tmdb-record.json".to_string()]));
        assert_eq!(lock(&book).states[&Lookup::Season(1)], ANSWERED_200);
        assert_eq!(lock(&book).states[&Lookup::Season(2)], ANSWERED_404);
        assert_eq!(status_of(&s), "dischash 404\nseason-1 200\nseason-2 404\ntmdb tv/1437 200\n");
        let back = crate::restart::rebuild_book(&s.0, TODAY);
        assert_eq!(back.states[&Lookup::Season(2)], ANSWERED_404);
        assert_eq!(back.states[&Lookup::Record], ANSWERED_200);
    }

    /// PR #15 review round 1, R4: a season the book holds that the refetched record no longer lists is answered 404.
    #[test]
    fn a_season_the_refetched_record_no_longer_lists_is_answered_404() {
        let s = stale_show(&[1, 2, 3]);
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::record_url(SHOW), 200, show_body(&[1, 2]).as_bytes());
        for n in [1, 2] {
            t.answer(&lazymkv_clients::season_url(1437, n), 200, season_body(n).as_bytes());
        }
        let book = rebuilt(&s);
        assert!(decided(&s.0, None, &book, &t, Some(TOKEN), TODAY).is_ok());
        assert_eq!(t.requests().len(), 3, "season 3 is not asked");
        assert_eq!(lock(&book).states[&Lookup::Season(3)], ANSWERED_404);
        assert_eq!(status_of(&s), "dischash 404\nseason-1 200\nseason-2 200\nseason-3 404\ntmdb tv/1437 200\n");
    }

    /// PR #15 review round 1, R4: only a season the refetch merged is answered 200 (one the book lacked is added), and
    /// only those seasons hold episodes in the record and in tmdb-record.json.
    #[test]
    fn only_the_seasons_a_refetch_merged_become_answered_200() {
        let s = stale_show(&[1, 2]);
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::record_url(SHOW), 200, show_body(&[0, 1, 2]).as_bytes());
        t.answer(&lazymkv_clients::season_url(1437, 0), 200, season_body(0).as_bytes());
        t.answer(&lazymkv_clients::season_url(1437, 1), 404, b"{}");
        t.answer(&lazymkv_clients::season_url(1437, 2), 200, season_body(2).as_bytes());
        let book = rebuilt(&s);
        assert!(decided(&s.0, None, &book, &t, Some(TOKEN), TODAY).is_ok());
        let book = lock(&book);
        let seasons: Vec<(Lookup, LookupState)> = book
            .states
            .iter()
            .filter(|(lookup, _)| matches!(lookup, Lookup::Season(_)))
            .map(|(lookup, state)| (*lookup, state.clone()))
            .collect();
        assert_eq!(seasons, [(Lookup::Season(0), ANSWERED_200), (Lookup::Season(1), ANSWERED_404), (Lookup::Season(2), ANSWERED_200)]);
        let record = book.answers.record.as_ref().unwrap();
        assert_eq!(record.season(2).unwrap().episodes.len(), 2);
        assert!(record.season(1).unwrap().episodes.is_empty());
        let saved: Value = serde_json::from_slice(&std::fs::read(s.0.join("tmdb-record.json")).unwrap()).unwrap();
        assert_eq!(saved["seasons"][1].get("episodes"), None);
        assert_eq!(saved["seasons"][2]["episodes"].as_array().map(Vec::len), Some(2));
        assert_eq!(book.record_file.as_ref(), Some(&saved));
    }

    const HTTP_429: LookupState = LookupState::Pending { reason: PendingReason::Status(429) };

    /// `stale_show(&[1, 2, 3])` refetched once with season 1 answered and season 2 answered 429 (season 3 never
    /// reached): the folder, the book and the refetch's result.
    fn refetched_with_season_2_pending() -> (Scratch, Mutex<LookupBook>, Refetched, usize) {
        let s = stale_show(&[1, 2, 3]);
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::record_url(SHOW), 200, show_body(&[1, 2, 3]).as_bytes());
        t.answer(&lazymkv_clients::season_url(1437, 1), 200, season_body(1).as_bytes());
        t.answer(&lazymkv_clients::season_url(1437, 2), 429, b"{}");
        t.answer(&lazymkv_clients::season_url(1437, 3), 200, season_body(3).as_bytes());
        let book = rebuilt(&s);
        let fetched = refetch_stale(&s.0, None, &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        let asked = t.requests().len();
        (s, book, fetched, asked)
    }

    /// PR #15 review round 1, R2 (the owner's ruling): a partial TV refetch writes both record files with the season
    /// it merged, stops at the pending season, and owes that season and the one after it in the book and in
    /// lookup-status.txt; the refetch still fails, naming each owed season.
    #[test]
    fn a_refetch_with_one_pending_season_writes_the_record_files_and_owes_that_season() {
        let (s, book, fetched, asked) = refetched_with_season_2_pending();
        assert_eq!(fetched.for_decide(), Err([
            "tmdb-record.json: season 2 could not be fetched again: HTTP 429",
            "tmdb-record.json: season 3 could not be fetched again: HTTP 429",
        ].join("; ")));
        assert_eq!(fetched.for_plan(), Ok(()), "a Plan goes on with the seasons pending (Ruling RR1-R2a)");
        assert_eq!(fetched.log_lines(), [
            "the TMDb copy tmdb.json was fetched again",
            "the TMDb copy tmdb-record.json was fetched again",
        ]);
        assert_eq!(asked, 3, "the record, season 1 and season 2");
        for file in RECORD_COPIES {
            let text = std::fs::read_to_string(s.0.join(file)).unwrap();
            assert_eq!(lazymkv_core::lookup::stale::fetched_at(&text).as_deref(), Some(TODAY), "{file}");
        }
        let saved: Value = serde_json::from_slice(&std::fs::read(s.0.join("tmdb-record.json")).unwrap()).unwrap();
        assert_eq!(saved["seasons"][0]["episodes"].as_array().map(Vec::len), Some(2));
        assert_eq!(saved["seasons"][1].get("episodes"), None);
        let book = lock(&book);
        assert_eq!(book.states[&Lookup::Record], ANSWERED_200);
        assert_eq!(book.states[&Lookup::Season(1)], ANSWERED_200);
        assert_eq!(book.states[&Lookup::Season(2)], HTTP_429);
        assert_eq!(book.states[&Lookup::Season(3)], HTTP_429);
        assert!(book.answers.record.is_some() && book.record_file.is_some());
        assert_eq!(status_of(&s), "dischash 404\nseason-1 200\nseason-2 429\nseason-3 429\ntmdb tv/1437 200\n");
    }

    /// PR #15 review round 1, R2: the next refetch, with no copy stale, asks only the owed seasons and splices them
    /// into tmdb-record.json.
    #[test]
    fn the_next_refetch_asks_only_the_owed_season() {
        let (s, book, _, _) = refetched_with_season_2_pending();
        let t = RecordedTransport::new();
        for n in [2, 3] {
            t.answer(&lazymkv_clients::season_url(1437, n), 200, season_body(n).as_bytes());
        }
        let refetched = refetch_stale(&s.0, None, &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        assert_eq!(refetched.for_decide(), Ok(()));
        assert_eq!(refetched.log_lines(), [
            "season 2 of the TMDb copy tmdb-record.json was fetched again",
            "season 3 of the TMDb copy tmdb-record.json was fetched again",
        ]);
        let urls: Vec<String> = t.requests().into_iter().map(|(url, _)| url).collect();
        assert_eq!(urls, [lazymkv_clients::season_url(1437, 2), lazymkv_clients::season_url(1437, 3)]);
        let saved: Value = serde_json::from_slice(&std::fs::read(s.0.join("tmdb-record.json")).unwrap()).unwrap();
        for at in 0..3 {
            assert_eq!(saved["seasons"][at]["episodes"].as_array().map(Vec::len), Some(2), "season {}", at + 1);
        }
        let book = lock(&book);
        assert_eq!(book.record_file.as_ref(), Some(&saved));
        assert_eq!(book.answers.record.as_ref().unwrap().season(3).unwrap().episodes.len(), 2);
        assert_eq!(status_of(&s), "dischash 404\nseason-1 200\nseason-2 200\nseason-3 200\ntmdb tv/1437 200\n");
    }

    /// PR #15 review round 1, R2 follow-up (Ruling RR1-R2a): an owed season still pending on the next refetch stops it
    /// there and stays owed; a Plan reads that as a pending lookup and goes on, a Decide and the relay as the Err.
    #[test]
    fn an_owed_season_still_pending_stays_owed_and_a_plan_goes_on() {
        let (s, book, _, _) = refetched_with_season_2_pending();
        let before = std::fs::read(s.0.join("tmdb-record.json")).unwrap();
        let t = RecordedTransport::new();
        t.fail(&lazymkv_clients::season_url(1437, 2), lazymkv_clients::TransportError::Timeout);
        t.answer(&lazymkv_clients::season_url(1437, 3), 200, season_body(3).as_bytes());
        let refetched = refetch_stale(&s.0, None, &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        assert_eq!(refetched.for_plan(), Ok(()));
        assert_eq!(refetched.for_decide(), Err([
            "tmdb-record.json: season 2 could not be fetched again: no answer within 10 s",
            "tmdb-record.json: season 3 could not be fetched again: no answer within 10 s",
        ].join("; ")));
        assert!(refetched.log_lines().is_empty());
        assert_eq!(t.requests().len(), 1, "the refetch stops at season 2");
        let timeout = LookupState::Pending { reason: PendingReason::Timeout };
        assert_eq!(lock(&book).states[&Lookup::Season(2)], timeout);
        assert_eq!(lock(&book).states[&Lookup::Season(3)], timeout);
        assert_eq!(std::fs::read(s.0.join("tmdb-record.json")).unwrap(), before, "nothing merged, nothing written");
        assert_eq!(status_of(&s), "dischash 404\nseason-1 200\nseason-2 000\nseason-3 000\ntmdb tv/1437 200\n");
    }

    /// PR #15 review round 1, R2 follow-up: the owed-season path never waits on a book a running round holds; that
    /// round asks the owed seasons itself.
    #[test]
    fn the_owed_seasons_are_not_asked_while_a_round_holds_the_book() {
        let (s, book, _, _) = refetched_with_season_2_pending();
        let t = RecordedTransport::new();
        let held = lock(&book);
        assert_eq!(refetch_stale(&s.0, None, &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock), Refetched::default());
        drop(held);
        assert!(t.requests().is_empty());
    }

    /// PR #15 review round 1, R2 follow-up 2 (Ruling RR1-R2b): the relay's refetch waits for a round that holds the
    /// book, then checks what is owed, so its child never runs with a season missing.
    #[test]
    fn the_relays_refetch_waits_for_a_round_holding_the_book_then_names_the_owed_season() {
        let (s, book, _, _) = refetched_with_season_2_pending();
        let t = RecordedTransport::new();
        t.fail(&lazymkv_clients::season_url(1437, 2), lazymkv_clients::TransportError::Timeout);
        let book = std::sync::Arc::new(book);
        let (held, release) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
        let round = {
            let book = std::sync::Arc::clone(&book);
            let (held, release) = (held.0, release.1);
            std::thread::spawn(move || {
                let _guard = lock(&book);
                held.send(()).unwrap();
                release.recv().unwrap();
                std::thread::sleep(std::time::Duration::from_millis(200));
            })
        };
        held.1.recv().unwrap();
        release.0.send(()).unwrap();
        let refetched = refetch_stale(&s.0, None, &book, &t, Some(TOKEN), TODAY, OwedCheck::Wait);
        round.join().unwrap();
        assert_eq!(t.requests().len(), 1, "season 2 is asked once the round let go of the book");
        assert_eq!(refetched.for_decide(), Err([
            "tmdb-record.json: season 2 could not be fetched again: no answer within 10 s",
            "tmdb-record.json: season 3 could not be fetched again: no answer within 10 s",
        ].join("; ")));
    }

    /// PR #15 review round 1, R2: a season a restart reads back as `000` beside a fresh record copy is owed, and the
    /// refetch asks it alone, keeping the record's fetched_at.
    #[test]
    fn an_owed_season_read_back_after_a_restart_is_asked_again() {
        let s = Scratch::new("owed-season");
        s.write("lookup-status.txt", "dischash 404\nseason-1 200\nseason-2 000\ntmdb tv/1437 200\n");
        let raw: Value = serde_json::from_str(&show_body(&[1, 2])).unwrap();
        let mut file = lazymkv_clients::slim_record(&raw, lazymkv_core::lookup::tmdb::TmdbKind::Tv, "2026-10-01");
        lazymkv_clients::splice_season(&mut file, &serde_json::from_str(&season_body(1)).unwrap());
        s.write("tmdb-record.json", format!("{}\n", serde_json::to_string_pretty(&file).unwrap()));
        s.write("tmdb.json", r#"{"id": 1437, "fetched_at": "2026-10-01"}"#);
        let book = rebuilt(&s);
        assert!(matches!(lock(&book).states[&Lookup::Season(2)], LookupState::Pending { .. }));
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::season_url(1437, 2), 200, season_body(2).as_bytes());
        assert_eq!(decided(&s.0, None, &book, &t, Some(TOKEN), TODAY), Ok(vec![]));
        assert_eq!(t.requests().len(), 1);
        assert_eq!(lock(&book).states[&Lookup::Season(2)], ANSWERED_200);
        let text = std::fs::read_to_string(s.0.join("tmdb-record.json")).unwrap();
        assert_eq!(lazymkv_core::lookup::stale::fetched_at(&text).as_deref(), Some("2026-10-01"));
        let saved: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(saved["seasons"][1]["episodes"].as_array().map(Vec::len), Some(2));
        assert_eq!(status_of(&s), "dischash 404\nseason-1 200\nseason-2 200\ntmdb tv/1437 200\n");
    }

    /// A job folder of show 1437, listing seasons 1 and 2, whose disc name gives season 2: the status says the record
    /// and season 2 answered 200 (season 1 `season_1`, or no line when None), and both record copies are fresh.
    fn show_named_for_season_2(season_1: Option<&str>) -> Scratch {
        let s = Scratch::new("plan-season");
        let meta = serde_json::json!({"fingerprint": "ABCDEF0123456789ABCDEF0123456789", "disc_id": null,
            "volume_label": "SHOW_S02"});
        s.write("meta.json", &meta.to_string());
        let line = season_1.map(|word| format!("season-1 {word}\n")).unwrap_or_default();
        s.write("lookup-status.txt", format!("dischash 404\n{line}season-2 200\ntmdb tv/1437 200\n"));
        let raw: Value = serde_json::from_str(&show_body(&[1, 2])).unwrap();
        let mut file = lazymkv_clients::slim_record(&raw, lazymkv_core::lookup::tmdb::TmdbKind::Tv, "2026-10-01");
        lazymkv_clients::splice_season(&mut file, &serde_json::from_str(&season_body(2)).unwrap());
        s.write("tmdb-record.json", format!("{}\n", serde_json::to_string_pretty(&file).unwrap()));
        s.write("tmdb.json", r#"{"id": 1437, "fetched_at": "2026-10-01"}"#);
        s
    }

    /// A TV plan of show 1437 whose one wanted title is season 1, episode 1 (made from movie-direct's scan).
    fn plan_of_season_1() -> Plan {
        use lazymkv_core::disc::disc;
        use lazymkv_core::lookup::Kind;
        use lazymkv_core::plan::tv::Episode;
        use lazymkv_core::plan::{plan as make_plan, PlanInputs, PlannedRole};
        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/scan.txt");
        let typed = disc(&lazymkv_core::robot::parse(&std::fs::read_to_string(scan).unwrap())).unwrap();
        let mut plan = make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("AAA"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(),
            settings: &Settings::default(),
        })
        .unwrap();
        plan.kind = Kind::Tv;
        plan.identity.tmdb = Some(SHOW);
        plan.titles[0].role = PlannedRole::Episode(Episode { season: Some(1), episodes: vec![1], name: None });
        assert_eq!(plan_seasons(&plan), [1]);
        plan
    }

    /// Question 1 (a), T42-R3: a season the plan names, which the record lists and the book never asked (the disc's
    /// name gave season 2), is owed: Decide's refetch asks it alone, merges it and writes its status line.
    #[test]
    fn a_plan_season_the_book_never_asked_is_owed_and_fetched_before_decide() {
        let s = show_named_for_season_2(None);
        let book = rebuilt(&s);
        assert!(!lock(&book).states.contains_key(&Lookup::Season(1)), "{:?}", lock(&book).states);
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::season_url(1437, 1), 200, season_body(1).as_bytes());
        assert_eq!(decided(&s.0, None, &book, &t, Some(TOKEN), TODAY), Ok(vec![]), "no plan names it");
        assert!(t.requests().is_empty());
        let plan = plan_of_season_1();
        let refetched = refetch_stale(&s.0, Some(&plan), &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        assert_eq!(refetched.for_decide(), Ok(()));
        assert_eq!(refetched.log_lines(), ["season 1 of the TMDb copy tmdb-record.json was fetched again"]);
        let urls: Vec<String> = t.requests().into_iter().map(|(url, _)| url).collect();
        assert_eq!(urls, [lazymkv_clients::season_url(1437, 1)]);
        assert_eq!(lock(&book).states[&Lookup::Season(1)], ANSWERED_200);
        assert_eq!(lock(&book).answers.record.as_ref().unwrap().season(1).unwrap().episodes.len(), 2);
        let saved: Value = serde_json::from_slice(&std::fs::read(s.0.join("tmdb-record.json")).unwrap()).unwrap();
        assert_eq!(saved["seasons"][0]["episodes"].as_array().map(Vec::len), Some(2));
        assert_eq!(status_of(&s), "dischash 404\nseason-1 200\nseason-2 200\ntmdb tv/1437 200\n");
        // Asked once: the next Decide owes nothing.
        assert_eq!(decided(&s.0, Some(&plan), &book, &t, Some(TOKEN), TODAY), Ok(vec![]));
        assert_eq!(t.requests().len(), 1);
    }

    /// Phase 4 pull request 3, Task 7, fix round 2: a plan that names no show yet (its `identity.tmdb` is None, as a
    /// plan made while a lookup was pending) still owes the seasons it names that the book's record lists and the book
    /// never asked. Only a plan that names another show than the book's owes none of its seasons.
    #[test]
    fn a_plan_with_no_show_still_owes_the_seasons_it_names() {
        let s = show_named_for_season_2(None);
        let book = rebuilt(&s);
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::season_url(1437, 1), 200, season_body(1).as_bytes());
        let mut plan = plan_of_season_1();
        plan.identity.tmdb = None;
        let refetched = refetch_stale(&s.0, Some(&plan), &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        assert_eq!(refetched.for_decide(), Ok(()));
        let urls: Vec<String> = t.requests().into_iter().map(|(url, _)| url).collect();
        assert_eq!(urls, [lazymkv_clients::season_url(1437, 1)]);
        assert_eq!(lock(&book).states[&Lookup::Season(1)], ANSWERED_200);
        // A plan of another show owes none of its seasons.
        let s = show_named_for_season_2(None);
        let book = rebuilt(&s);
        let t = RecordedTransport::new();
        let mut plan = plan_of_season_1();
        plan.identity.tmdb = Some(lazymkv_core::lookup::tmdb::TmdbIdentity { id: 900208, ..SHOW });
        let refetched = refetch_stale(&s.0, Some(&plan), &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        assert_eq!(refetched.for_decide(), Ok(()));
        assert!(t.requests().is_empty(), "{:?}", t.requests());
    }

    /// Question 1 (a), T42-R3 (Task 5 review, fix round 1): the record copies are stale at Decide, the disc's name
    /// gives season 2 and the plan names season 1. The record's refetch asks the seasons the chain would, season 2
    /// and then season 1, so season 1 is not marked 404 unasked, and the new `tmdb-record.json` holds its episodes.
    #[test]
    fn a_stale_tv_record_at_decide_asks_the_plans_season_too() {
        let s = show_named_for_season_2(Some("200"));
        s.write("tmdb.json", r#"{"id": 1437, "fetched_at": "2026-03-01"}"#);
        let book = rebuilt(&s);
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::record_url(SHOW), 200, show_body(&[1, 2]).as_bytes());
        t.answer(&lazymkv_clients::season_url(1437, 2), 200, season_body(2).as_bytes());
        t.answer(&lazymkv_clients::season_url(1437, 1), 200, season_body(1).as_bytes());
        let plan = plan_of_season_1();
        let refetched = refetch_stale(&s.0, Some(&plan), &book, &t, Some(TOKEN), TODAY, OwedCheck::TryLock);
        assert_eq!(refetched.for_decide(), Ok(()));
        let urls: Vec<String> = t.requests().into_iter().map(|(url, _)| url).collect();
        let seasons: Vec<&String> = urls.iter().filter(|url| url.contains("/season/")).collect();
        assert_eq!(seasons, [&lazymkv_clients::season_url(1437, 2), &lazymkv_clients::season_url(1437, 1)]);
        assert_eq!(lock(&book).states[&Lookup::Season(1)], ANSWERED_200);
        assert_eq!(lock(&book).states[&Lookup::Season(2)], ANSWERED_200);
        assert_eq!(lock(&book).answers.record.as_ref().unwrap().season(1).unwrap().episodes.len(), 2);
        let saved: Value = serde_json::from_slice(&std::fs::read(s.0.join("tmdb-record.json")).unwrap()).unwrap();
        let season_1 = saved["seasons"].as_array().unwrap().iter().find(|season| season["season_number"] == 1);
        assert_eq!(season_1.and_then(|season| season["episodes"].as_array()).map(Vec::len), Some(2), "{saved}");
        assert_eq!(status_of(&s), "dischash 404\nseason-1 200\nseason-2 200\ntmdb tv/1437 200\n");
    }

    /// T42-R1: a plan season TMDb answered 404 for is answered, so it is not owed again and Decide goes on.
    #[test]
    fn a_plan_season_that_answered_404_is_not_owed_again() {
        let s = show_named_for_season_2(Some("404"));
        let book = rebuilt(&s);
        assert_eq!(lock(&book).states[&Lookup::Season(1)], ANSWERED_404);
        let t = RecordedTransport::new();
        let plan = plan_of_season_1();
        assert_eq!(decided(&s.0, Some(&plan), &book, &t, Some(TOKEN), TODAY), Ok(vec![]));
        assert!(t.requests().is_empty(), "{:?}", t.requests());
        assert_eq!(status_of(&s), "dischash 404\nseason-1 404\nseason-2 200\ntmdb tv/1437 200\n");
    }

    /// T34-E22 (Task 11, fix round 1): a held TV job with a season still owed is answered with a film. Once the film's
    /// record is taken (`identity::take_record`), the book is the film's, so Decide's refetch of owed seasons asks
    /// nothing and the film's `tmdb-record.json` and its line `tmdb movie/900001 200` stay.
    #[test]
    fn an_identity_answer_leaves_no_season_of_the_earlier_show_owed() {
        use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
        let s = Scratch::new("owed-season-answered");
        s.write("lookup-status.txt", "dischash 404\nseason-1 200\nseason-2 000\ntmdb tv/1437 200\n");
        let raw: Value = serde_json::from_str(&show_body(&[1, 2])).unwrap();
        let mut file = lazymkv_clients::slim_record(&raw, TmdbKind::Tv, "2026-10-01");
        lazymkv_clients::splice_season(&mut file, &serde_json::from_str(&season_body(1)).unwrap());
        s.write("tmdb-record.json", format!("{}\n", serde_json::to_string_pretty(&file).unwrap()));
        s.write("tmdb.json", r#"{"id": 1437, "fetched_at": "2026-10-01"}"#);
        let book = rebuilt(&s);
        assert!(matches!(lock(&book).states[&Lookup::Season(2)], LookupState::Pending { .. }));
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
        let raw = serde_json::json!({"id": 900001, "title": "Synthetic Movie", "original_title": "Synthetic Movie",
                                     "release_date": "2001-02-03", "original_language": "en", "runtime": 119});
        let files = vec![
            json_file("tmdb.json", &lazymkv_clients::slim_tmdb(&raw, TODAY)),
            json_file("tmdb-record.json", &lazymkv_clients::slim_record(&raw, film.kind, TODAY)),
        ];
        let record = lazymkv_core::lookup::tmdb::parse_movie(&raw.to_string(), "made-up film").unwrap();
        let fetched = crate::identity::Fetched { identity: film, files, record, seasons: Vec::new() };
        crate::identity::take_record(&s.0, &fetched, &book, TODAY).unwrap();
        assert_eq!(lock(&book).answers.record.as_ref().map(|record| record.identity), Some(film));
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::season_url(1437, 2), 200, season_body(2).as_bytes());
        assert_eq!(decided(&s.0, None, &book, &t, Some(TOKEN), TODAY), Ok(vec![]));
        assert_eq!(t.requests().len(), 0, "no season of the earlier show is asked");
        let saved: Value = serde_json::from_slice(&std::fs::read(s.0.join("tmdb-record.json")).unwrap()).unwrap();
        assert_eq!((saved["id"].as_i64(), saved["title"].as_str()), (Some(900001), Some("Synthetic Movie")));
        assert_eq!(status_of(&s), "dischash 404\ntmdb movie/900001 200\n");
    }

    /// A /search/multi first page holding the one movie `id`.
    fn one_result_page(id: i64, title: &str) -> String {
        format!(r#"{{"page": 1, "results": [{{"media_type": "movie", "id": {id}, "title": "{title}", "original_title": "{title}", "release_date": "2010-08-20"}}], "total_pages": 1, "total_results": 1}}"#)
    }

    #[test]
    fn a_refetched_search_page_fills_the_tagged_answer_when_its_line_says_200() {
        let s = Scratch::new("stale-tagged");
        s.write("lookup-status.txt", "dischash 404\nsearch 200\nsearch-tagged 200\n");
        let page = r#"{"results": [{"media_type": "movie", "id": 900101, "title": "Piranha", "original_title": "Piranha", "release_date": "1978-08-03"}], "queries": ["PIRANHA", "PIRANHA 3D"], "fetched_at": "2026-01-01"}"#;
        s.write("tmdb-search.json", page);
        let t = RecordedTransport::new();
        t.answer(&lazymkv_clients::search_url("PIRANHA"), 200, one_result_page(900101, "Piranha").as_bytes());
        t.answer(&lazymkv_clients::search_url("PIRANHA 3D"), 200, one_result_page(900103, "Piranha 3D").as_bytes());
        let book = Mutex::new(LookupBook::default());
        for lookup in [Lookup::Search, Lookup::TaggedSearch] {
            let stale = LookupState::Pending { reason: PendingReason::Stale("tmdb-search.json".into()) };
            lock(&book).states.insert(lookup, stale);
        }
        let fetched = decided(&s.0, None, &book, &t, Some("token-sentinel-5d2e"), "2026-10-23");
        assert_eq!(fetched, Ok(vec!["tmdb-search.json".to_string()]));
        let book = lock(&book);
        assert_eq!(book.states[&Lookup::Search], LookupState::Answered { status: 200 });
        assert_eq!(book.states[&Lookup::TaggedSearch], LookupState::Answered { status: 200 });
        assert!(book.answers.search.is_some());
        assert_eq!(book.answers.tagged, book.answers.search);
        assert_eq!(book.answers.entry, None);
        let saved: Value = serde_json::from_slice(&std::fs::read(s.0.join("tmdb-search.json")).unwrap()).unwrap();
        assert_eq!(saved["queries"], serde_json::json!(["PIRANHA", "PIRANHA 3D"]));
    }

    #[test]
    fn a_search_answered_http_429_waits_with_http_429() {
        let mut book = LookupBook::default();
        book.states.insert(Lookup::Search, LookupState::Pending { reason: PendingReason::Status(429) });
        assert_eq!(waiting_message(&book), "search: HTTP 429");
    }

    /// The rename File makes, which never replaces.
    fn no_replace(from: &Path, to: &Path) -> io::Result<()> {
        lazymkv_platform::rename_no_replace(from, to)
    }

    /// A replace that must not run.
    fn never_replace(from: &Path, to: &Path) -> io::Result<()> {
        panic!("{} must not replace {}", from.display(), to.display())
    }

    /// A library file `<scratch>/library/Film/Film - 1080p.mkv` holding `old`, and the job's partial file holding
    /// `new` in the library's partial folder.
    fn files_at(s: &Scratch, old: Option<&str>, new: &str) -> (PathBuf, PathBuf) {
        let target = s.0.join("library/Film/Film - 1080p.mkv");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        if let Some(old) = old {
            fs::write(&target, old).unwrap();
        }
        let partial = s.write_path("library/.lazymkv-partial/job-1-t00.mkv.partial", new);
        (partial, target)
    }

    /// Ruling T33-R5: the job's own file at the final path is replaced by the partial file in one replacing rename.
    #[test]
    fn a_partial_file_replaces_the_jobs_own_file() {
        let s = Scratch::new("place-own");
        let (partial, target) = files_at(&s, Some("the earlier filing"), "the new filing, longer");
        let own = [filed_as(&target, 0)];
        let replace = |from: &Path, to: &Path| lazymkv_platform::rename_replacing(from, to);
        let placed = place_with(&partial, &target, &own, &no_replace, &replace);
        assert!(matches!(placed, Ok(Placed::ReplacedOwn)), "{placed:?}");
        assert_eq!(fs::read_to_string(&target).unwrap(), "the new filing, longer");
        assert!(!partial.exists());
    }

    #[test]
    fn a_free_path_is_renamed_into_and_nothing_is_replaced() {
        let s = Scratch::new("place-free");
        let (partial, target) = files_at(&s, None, "the new filing");
        let own = [FiledFile { path: target.to_str().unwrap().to_string(), size: 14, mtime_unix: 1 }];
        let placed = place_with(&partial, &target, &own, &no_replace, &never_replace);
        assert!(matches!(placed, Ok(Placed::Renamed)), "{placed:?}");
        assert_eq!(fs::read_to_string(&target).unwrap(), "the new filing");
        assert!(!partial.exists());
    }

    /// Review Focus 2 (design part 4): a file the job did not put there is never replaced, whatever it shares with
    /// the record.
    #[test]
    fn a_file_that_is_not_the_jobs_own_is_never_replaced() {
        // A file of another size than the record.
        let s = Scratch::new("place-other-size");
        let (partial, target) = files_at(&s, Some("the owner's file"), "the new filing");
        let own = [filed_as(&target, 1)];
        let placed = place_with(&partial, &target, &own, &no_replace, &never_replace);
        assert!(matches!(placed, Err(NotPlaced::Taken)), "{placed:?}");
        assert_eq!(fs::read_to_string(&target).unwrap(), "the owner's file");
        assert_eq!(fs::read_to_string(&partial).unwrap(), "the new filing");
        // A file of the recorded size, changed later than the record.
        let s = Scratch::new("place-later-time");
        let (partial, target) = files_at(&s, Some("the owner's file"), "the new filing");
        let own = [filed_as(&target, 0)];
        let later = fs::metadata(&target).unwrap().modified().unwrap() + std::time::Duration::from_secs(10);
        fs::File::options().write(true).open(&target).unwrap().set_modified(later).unwrap();
        let placed = place_with(&partial, &target, &own, &no_replace, &never_replace);
        assert!(matches!(placed, Err(NotPlaced::Taken)), "{placed:?}");
        assert_eq!(fs::read_to_string(&target).unwrap(), "the owner's file");
        // A folder at the path, with the recorded size and time.
        let s = Scratch::new("place-folder");
        let (partial, target) = files_at(&s, None, "the new filing");
        fs::create_dir_all(&target).unwrap();
        let own = [filed_as(&target, 0)];
        let placed = place_with(&partial, &target, &own, &no_replace, &never_replace);
        assert!(matches!(placed, Err(NotPlaced::Taken)), "{placed:?}");
        assert!(target.is_dir());
        assert_eq!(fs::read_to_string(&partial).unwrap(), "the new filing");
    }

    /// Review Focus 3: a replacing rename that fails leaves the job's own file and the partial file as they were.
    #[test]
    fn a_replace_that_fails_leaves_both_files() {
        let s = Scratch::new("place-replace-fails");
        let (partial, target) = files_at(&s, Some("the earlier filing"), "the new filing");
        let own = [filed_as(&target, 0)];
        let refused = |_: &Path, _: &Path| Err(io::Error::from(io::ErrorKind::PermissionDenied));
        let placed = place_with(&partial, &target, &own, &no_replace, &refused);
        match placed {
            Err(NotPlaced::ReplaceFailed(error)) => assert_eq!(error.kind(), io::ErrorKind::PermissionDenied),
            other => panic!("{other:?}"),
        }
        assert_eq!(fs::read_to_string(&target).unwrap(), "the earlier filing");
        assert_eq!(fs::read_to_string(&partial).unwrap(), "the new filing");
    }

    /// The job's earlier file of a title at `<scratch>/library/Old/Old - 1080p.mkv`, holding `bytes`.
    fn earlier_file(s: &Scratch, bytes: &str) -> PathBuf {
        s.write_path("library/Old/Old - 1080p.mkv", bytes)
    }

    /// Ruling T33-R6: the earlier file, still the job's own, is deleted once the title is filed at another path. The
    /// folder it leaves empty is the caller's to remove (`remove_emptied`), so it is still here.
    #[test]
    fn an_earlier_file_that_is_still_the_jobs_own_is_deleted() {
        let s = Scratch::new("earlier-own");
        let old = earlier_file(&s, "the earlier filing");
        let settled = settle_earlier(&filed_as(&old, 0), s.0.join("library/New/New - 1080p.mkv").to_str().unwrap());
        assert_eq!(settled, Earlier::Deleted);
        assert!(!old.exists());
        assert!(old.parent().unwrap().is_dir());
    }

    #[test]
    fn an_earlier_file_that_changed_is_kept_saying_why() {
        let s = Scratch::new("earlier-changed");
        let old = earlier_file(&s, "the earlier filing");
        let settled = settle_earlier(&filed_as(&old, 1), s.0.join("library/New/New - 1080p.mkv").to_str().unwrap());
        assert_eq!(settled, Earlier::Kept("it no longer matches the job's record".to_string()));
        assert_eq!(fs::read_to_string(&old).unwrap(), "the earlier filing");
    }

    #[test]
    fn an_earlier_file_at_the_filed_path_is_the_same() {
        let s = Scratch::new("earlier-same");
        let old = earlier_file(&s, "the new filing");
        let earlier = filed_as(&old, 0);
        assert_eq!(settle_earlier(&earlier, &earlier.path), Earlier::Same);
        // The same path in another letter case is the same path.
        let upper = format!("{}/OLD - 1080P.MKV", old.parent().unwrap().to_str().unwrap());
        assert_eq!(settle_earlier(&earlier, &upper), Earlier::Same);
        assert_eq!(fs::read_to_string(&old).unwrap(), "the new filing");
    }

    /// Ruling T33-E20: an earlier file that is gone is neither deleted nor kept, so no note names it.
    #[test]
    fn an_earlier_file_that_is_gone_is_neither_deleted_nor_kept() {
        let s = Scratch::new("earlier-gone");
        let old = earlier_file(&s, "the earlier filing");
        let earlier = filed_as(&old, 0);
        fs::remove_file(&old).unwrap();
        let settled = settle_earlier(&earlier, s.0.join("library/New/New - 1080p.mkv").to_str().unwrap());
        assert_eq!(settled, Earlier::Gone);
    }

    /// T34-R15: the filed file of a title that is no longer wanted is deleted while it is still the job's own. The
    /// folder it leaves empty is the caller's to remove (`remove_emptied`), so it is still here.
    #[test]
    fn a_file_of_a_title_no_longer_wanted_is_deleted_while_it_matches() {
        let s = Scratch::new("unwanted-own");
        let old = earlier_file(&s, "the cut's filing");
        assert_eq!(settle_unwanted(&filed_as(&old, 0)), Earlier::Deleted);
        assert!(!old.exists());
        assert!(old.parent().unwrap().is_dir());
    }

    #[test]
    fn one_that_no_longer_matches_is_left() {
        let s = Scratch::new("unwanted-changed");
        let old = earlier_file(&s, "the cut's filing");
        let settled = settle_unwanted(&filed_as(&old, 1));
        assert_eq!(settled, Earlier::Kept("it no longer matches the job's record".to_string()));
        assert_eq!(fs::read_to_string(&old).unwrap(), "the cut's filing");
    }

    #[test]
    fn one_that_is_gone_is_reported_gone() {
        let s = Scratch::new("unwanted-gone");
        let old = earlier_file(&s, "the cut's filing");
        let earlier = filed_as(&old, 0);
        fs::remove_file(&old).unwrap();
        assert_eq!(settle_unwanted(&earlier), Earlier::Gone);
    }

    /// Ruling T33-E12: a link at the recorded path is never the job's own, so neither it nor its target is deleted.
    #[cfg(unix)]
    #[test]
    fn a_link_at_its_path_is_left() {
        let s = Scratch::new("unwanted-link");
        let target = s.write_path("elsewhere/cut.mkv", "the cut's filing");
        let link = s.0.join("library/Old/Old - 1080p.mkv");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let recorded = FiledFile { path: link.to_str().unwrap().to_string(), ..filed_as(&target, 0) };
        let settled = settle_unwanted(&recorded);
        assert_eq!(settled, Earlier::Kept("it no longer matches the job's record".to_string()));
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "the cut's filing");
    }

    /// T34-R15: a recorded path that is the final path of a wanted title in this run is never deleted, though the file
    /// there has the size and second of the record: that title's file is there, or will be. Any other path is settled.
    #[test]
    fn a_path_another_wanted_title_files_at_is_never_deleted() {
        let s = Scratch::new("unwanted-filed-there");
        let old = earlier_file(&s, "the film's new filing");
        let recorded = filed_as(&old, 0);
        // The same path in another letter case is the same path.
        let upper = format!("{}/OLD - 1080P.MKV", old.parent().unwrap().to_str().unwrap());
        let finals = [
            ("t00-00800".to_string(), s.0.join("library/New/New - 1080p.mkv").to_str().unwrap().to_string()),
            ("t01-00801".to_string(), upper),
        ];
        let settled = settle_unless_filed_there(&recorded, &finals, settle_unwanted);
        assert_eq!(settled, Err("t01-00801".to_string()));
        assert_eq!(fs::read_to_string(&old).unwrap(), "the film's new filing");
        let settled = settle_unless_filed_there(&recorded, &finals, |earlier| settle_earlier(earlier, &finals[0].1));
        assert_eq!(settled, Err("t01-00801".to_string()));
        assert_eq!(fs::read_to_string(&old).unwrap(), "the film's new filing");
        // A path no wanted title files at is settled as the rule says.
        assert_eq!(settle_unless_filed_there(&recorded, &finals[..1], settle_unwanted), Ok(Earlier::Deleted));
        assert!(!old.exists());
    }

    /// The made-up path of a deleted episode file under `<scratch>/Shows`: its folders are made, the file is not.
    fn deleted_episode(s: &Scratch, folders: &str) -> PathBuf {
        let folder = s.0.join("Shows").join(folders);
        fs::create_dir_all(&folder).unwrap();
        folder.join("Made Up (2005) - S01E01.mkv")
    }

    /// Z4-16, T43-R20: the season folder the deletion left empty goes, then the show folder it was the last of.
    #[test]
    fn a_season_folder_left_empty_is_removed_and_the_show_folder_after_it() {
        let s = Scratch::new("emptied-season");
        let old = deleted_episode(&s, "Made Up (2005) {tmdb-900401}/Season 01");
        let (season, show) = (old.parent().unwrap().to_path_buf(), s.0.join("Shows/Made Up (2005) {tmdb-900401}"));
        assert_eq!(remove_emptied(&old, &s.0.join("Shows")), (vec![season.clone(), show.clone()], None));
        assert!(!season.exists() && !show.exists());
        assert!(s.0.join("Shows").is_dir());
        // A folder that is gone is no error.
        assert_eq!(remove_emptied(&old, &s.0.join("Shows")), (Vec::new(), None));
    }

    /// Review Focus 4: a season folder that holds another episode is not removed, and that is no error.
    #[test]
    fn a_folder_that_holds_another_file_stays() {
        let s = Scratch::new("emptied-holds-file");
        let old = deleted_episode(&s, "Made Up (2005) {tmdb-900401}/Season 01");
        let other = s.write_path("Shows/Made Up (2005) {tmdb-900401}/Season 01/Made Up (2005) - S01E02.mkv", "two");
        assert_eq!(remove_emptied(&old, &s.0.join("Shows")), (Vec::new(), None));
        assert_eq!(fs::read_to_string(&other).unwrap(), "two");
    }

    /// Review Focus 4: the season folder goes, and the show folder that holds another season stays.
    #[test]
    fn a_show_folder_that_holds_another_season_stays() {
        let s = Scratch::new("emptied-holds-season");
        let old = deleted_episode(&s, "Made Up (2005) {tmdb-900401}/Season 01");
        fs::create_dir_all(s.0.join("Shows/Made Up (2005) {tmdb-900401}/Season 02")).unwrap();
        let season = old.parent().unwrap().to_path_buf();
        assert_eq!(remove_emptied(&old, &s.0.join("Shows")), (vec![season.clone()], None));
        assert!(!season.exists());
        assert!(s.0.join("Shows/Made Up (2005) {tmdb-900401}/Season 02").is_dir());
    }

    /// Review Focus 4: the library root is never removed, empty or not.
    #[test]
    fn the_library_root_is_never_removed() {
        let s = Scratch::new("emptied-root");
        let root = s.0.join("Shows");
        fs::create_dir_all(&root).unwrap();
        // A file directly under the root: its folder is the root.
        assert_eq!(remove_emptied(&root.join("Made Up (2005).mkv"), &root), (Vec::new(), None));
        assert!(root.is_dir());
        // A file one folder below an empty root: that folder goes, the root stays.
        let old = deleted_episode(&s, "Made Up (2005) {tmdb-900401}");
        let show = old.parent().unwrap().to_path_buf();
        assert_eq!(remove_emptied(&old, &root), (vec![show], None));
        assert!(root.is_dir());
    }

    /// Review Focus 4: a root written in another letter case, or with a trailing separator, is still the root.
    /// `settings::same_path` compares paths ignoring ASCII case on every system, so the result is the same on a file
    /// system that tells case apart and on one that does not.
    #[test]
    fn a_root_written_in_another_case_is_still_the_root() {
        let s = Scratch::new("emptied-root-case");
        let root = s.0.join("Shows");
        let upper = PathBuf::from(root.to_str().unwrap().to_ascii_uppercase());
        let trailing = PathBuf::from(format!("{}{}", root.display(), std::path::MAIN_SEPARATOR));
        for written in [upper, trailing] {
            let old = deleted_episode(&s, "Made Up (2005) {tmdb-900401}");
            let show = old.parent().unwrap().to_path_buf();
            assert_eq!(remove_emptied(&old, &written), (vec![show], None), "{}", written.display());
            assert!(root.is_dir(), "{}", written.display());
        }
    }

    /// A file that is not below the root removes nothing.
    #[test]
    fn a_path_that_is_not_below_the_root_removes_nothing() {
        let s = Scratch::new("emptied-elsewhere");
        let old = deleted_episode(&s, "Made Up (2005) {tmdb-900401}/Season 01");
        fs::create_dir_all(s.0.join("Movies")).unwrap();
        assert_eq!(remove_emptied(&old, &s.0.join("Movies")), (Vec::new(), None));
        assert!(old.parent().unwrap().is_dir());
    }

    /// Sentence 30's second form: an error other than a folder that holds something or is gone ends the walk with the
    /// error's text. Here `old`'s "folder" is a regular file, which `remove_dir` refuses as not a folder on every
    /// system. The text is the system's and is not pinned.
    #[test]
    fn another_error_ends_the_walk_with_its_text() {
        let s = Scratch::new("emptied-loud");
        let not_a_folder = s.write_path("Shows/x", "a file");
        let (removed, error) = remove_emptied(&not_a_folder.join("f.mkv"), &s.0.join("Shows"));
        assert_eq!(removed, Vec::<PathBuf>::new());
        assert!(error.is_some_and(|text| !text.is_empty()));
        assert_eq!(fs::read_to_string(&not_a_folder).unwrap(), "a file");
    }

    /// T43-E57 (engine M1): a season folder that is a symbolic link is never removed, nor its target, and that is no
    /// error. The Windows branch (a junction or any reparse point) is built first by CI's Windows job.
    #[cfg(unix)]
    #[test]
    fn a_linked_season_folder_and_its_target_stay() {
        let s = Scratch::new("emptied-link");
        let target = s.0.join("Elsewhere/Season 01");
        fs::create_dir_all(&target).unwrap();
        let show = s.0.join("Shows/Made Up (2005) {tmdb-900401}");
        fs::create_dir_all(&show).unwrap();
        let link = show.join("Season 01");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let old = link.join("Made Up (2005) - S01E01.mkv");
        assert_eq!(remove_emptied(&old, &s.0.join("Shows")), (Vec::new(), None));
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert!(target.is_dir() && show.is_dir());
    }

    /// T43-R20: at most two folders are removed, though the one above them is empty too.
    #[test]
    fn at_most_two_folders_are_removed() {
        let s = Scratch::new("emptied-two");
        let old = deleted_episode(&s, "a/b/c");
        let (a, b, c) = (s.0.join("Shows/a"), s.0.join("Shows/a/b"), s.0.join("Shows/a/b/c"));
        assert_eq!(remove_emptied(&old, &s.0.join("Shows")), (vec![c.clone(), b.clone()], None));
        assert!(!c.exists() && !b.exists());
        assert!(a.is_dir());
    }
}
