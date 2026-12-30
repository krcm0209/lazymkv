//! Design part 5.8's space checks: the promises of unfinished steps, by volume, the Direct rip's check and the remux's
//! check. A check adds, on each volume it reads, this job's later steps there and what other jobs' unfinished steps
//! were promised. Every share read happens on the step or check thread that needs it, before the promises are locked,
//! so a share that stalls never holds the lock the owner thread takes (engine.md:584); a promise rebuilt on the owner
//! thread reads no share and no staged file (engine.md:585): a Remuxing job's Remux promise is the plan's estimate
//! until its Remux step replaces it with the staged sizes (`refine_remux_promise`, Ruling T3-17-a). It also holds the
//! engine's folder rule (design part 6.2, Ruling W15): `make_root` and `root_ready`.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use lazymkv_core::job::{Event, State};
use lazymkv_core::plan::{staging_bytes_needed, write_bytes_needed, Kind, Mode, Plan};
use lazymkv_core::record::{JobRecord, TitleRecord, Transition};
use lazymkv_core::settings::Settings;
use lazymkv_platform::{Reach, ShareConnector};

use crate::restart::held_promise;
use crate::steps::{mkv_files, staged_dir};

/// Design part 5.8's two steps that promise space. Def: T23. Use: T23, T24, T25.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PromisedStep {
    /// A Direct rip's staged titles, on staging, or a whole-disc copy (T36-R14).
    Rip,
    /// A remux's final files, on the library.
    Remux,
}

/// Space promised to unfinished steps, by (job, step), each on one volume (design part 5.8). Def: T23. Use: T23, T24,
/// T25.
#[derive(Default)]
pub(crate) struct Promises {
    /// (job, step) to (volume, bytes).
    held: BTreeMap<(String, PromisedStep), (String, u64)>,
}

impl Promises {
    /// Promises `bytes` on `volume` to `job`'s `step`, replacing any earlier promise of that step (design part 5.8).
    /// Def: T23. Use: T23, T24, T25.
    pub(crate) fn promise(&mut self, job: &str, step: PromisedStep, volume: &str, bytes: u64) {
        self.held.insert((job.to_string(), step), (volume.to_string(), bytes));
    }

    /// Drops the promise of `job`'s `step`, once the step has finished or will not run (design part 5.8). Def: T23.
    /// Use: T23, T24, T25.
    pub(crate) fn release(&mut self, job: &str, step: PromisedStep) {
        self.held.remove(&(job.to_string(), step));
    }

    /// Replaces the promise of `job`'s `step` when one is held, and promises nothing otherwise, so a refinement never
    /// re-creates a promise a release dropped. Def: PR #14 review round 1 (R30). Use: refine_remux_promise.
    pub(crate) fn replace(&mut self, job: &str, step: PromisedStep, volume: &str, bytes: u64) {
        if let Some(held) = self.held.get_mut(&(job.to_string(), step)) {
            *held = (volume.to_string(), bytes);
        }
    }

    /// The bytes promised on `volume` to every job but `except_job` (design part 5.8). Def: T23. Use: T23, T24, T25.
    pub(crate) fn promised(&self, volume: &str, except_job: &str) -> u64 {
        self.held
            .iter()
            .filter(|((job, _), (on, _))| job != except_job && on == volume)
            .map(|(_, (_, bytes))| *bytes)
            .fold(0, u64::saturating_add)
    }
}

/// `shares.volume(root)`, else the root itself (S11, design part 6.1). Def: T23. Use: T23, T24, T25.
pub(crate) fn volume_of(shares: &dyn ShareConnector, root: &str) -> String {
    shares.volume(root).unwrap_or_else(|| root.to_string())
}

/// What a short check found (design part 9.5, T35-R26): the root whose volume is short, that volume, and the bytes
/// missing, needed and free there. Def: T35-13. Use: T35-13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shortfall {
    pub root: String,
    pub volume: String,
    pub missing: u64,
    pub needed: u64,
    pub free: u64,
}

/// A space check's answer: the event it gives, its sentence, and what is missing when it gives SpaceShort. ShareLost
/// carries the sentence that names the root and why; SpaceShort carries sentence 15 (`short_sentence`) and `short`;
/// SpaceOk carries no sentence unless the staged files could not be read (`staged_remux_check`). Def: T35-13.
/// Use: T35-13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpaceCheck {
    pub event: Event,
    pub why: Option<String>,
    pub short: Option<Shortfall>,
}

impl SpaceCheck {
    /// SpaceOk with no sentence.
    pub(crate) fn ok() -> SpaceCheck {
        SpaceCheck { event: Event::SpaceOk, why: None, short: None }
    }

    /// ShareLost with its sentence.
    pub(crate) fn lost(why: String) -> SpaceCheck {
        SpaceCheck { event: Event::ShareLost, why: Some(why), short: None }
    }

    /// SpaceShort of `root` on `volume`, which holds `free` bytes of the `needed`, with sentence 15.
    pub(crate) fn short(root: &str, volume: &str, needed: u64, free: u64) -> SpaceCheck {
        let missing = needed.saturating_sub(free);
        let short = Shortfall { root: root.to_string(), volume: volume.to_string(), missing, needed, free };
        SpaceCheck { event: Event::SpaceShort, why: Some(short_sentence(&short)), short: Some(short) }
    }
}

/// Sentence 15 (design part 9.5, T35-R26): `<root> needs <n> GB more room (<needed> GB needed, <free> GB free)`, in
/// decimal gigabytes with one decimal, the missing amount rounded up and the two others to the nearest tenth. Def:
/// T35-13. Use: T35-13.
pub(crate) fn short_sentence(short: &Shortfall) -> String {
    let missing = gigabytes(u128::from(short.missing).div_ceil(TENTH_GB));
    let needed = gigabytes((u128::from(short.needed) + TENTH_GB / 2) / TENTH_GB);
    let free = gigabytes((u128::from(short.free) + TENTH_GB / 2) / TENTH_GB);
    format!("{} needs {missing} GB more room ({needed} GB needed, {free} GB free)", short.root)
}

/// The bytes of a tenth of a decimal gigabyte.
const TENTH_GB: u128 = 100_000_000;

/// `tenths` tenths of a gigabyte as `<whole>.<tenth>`.
fn gigabytes(tenths: u128) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// ShareLost's sentence for a root that does not answer: `<root> is unreachable: <why>` (design part 6.1, "the error
/// says which"; review round 1, V15). CheckSpace words its own reach with it (review round 1 of pull request 3, R33).
pub(crate) fn unreachable(root: &str, why: &str) -> String {
    format!("{root} is unreachable: {why}")
}

/// ShareLost's sentence for a root whose free space cannot be read: `the free space of <root> could not be read:
/// <error>` (design part 6.1; review round 1, V15).
fn free_space_unread(root: &str, error: &io::Error) -> String {
    format!("the free space of {root} could not be read: {error}")
}

/// Design part 6.2, Ruling W15: a missing `staging_root` or `tuning_root` is created with `fs::create_dir` when its
/// parent is a folder, never deeper; a library root is never passed. Ok when `root` is a folder or was made
/// (`AlreadyExists` counts as made when `root` is then a folder, made by another process in between). Err:
/// `<root> does not exist and could not be created: <parent> is not a folder`;
/// `<root> does not exist and could not be created: <error>`; `<root> is not a folder` for a root that exists and is
/// not a folder (review round 1 of pull request 3, V11) or has no parent. It calls `root_ready` before
/// `fs::create_dir`. Def: T3-17, PR #14 review round 1 (V11). Use: T3-17.
pub(crate) fn make_root(root: &str) -> Result<(), String> {
    root_ready(root)?;
    if Path::new(root).is_dir() {
        return Ok(());
    }
    match fs::create_dir(root) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if Path::new(root).is_dir() {
                Ok(())
            } else {
                Err(format!("{root} is not a folder"))
            }
        }
        Err(error) => Err(format!("{root} does not exist and could not be created: {error}")),
    }
}

/// Whether `make_root` could succeed, creating nothing: Ok when `root` is a folder, or is absent and its parent is a
/// folder; Err `make_root`'s text otherwise, `<root> is not a folder` for a root that exists and is not a folder
/// (review round 1 of pull request 3, V11; a root whose metadata cannot be read keeps the parent rule). It is
/// `make_root`'s first step (review round 1 of pull request 3, R26). Def: T3-17, PR #14 review round 1 (V11, R26).
/// Use: `make_root`.
fn root_ready(root: &str) -> Result<(), String> {
    let path = Path::new(root);
    if path.is_dir() {
        return Ok(());
    }
    if path.exists() {
        return Err(format!("{root} is not a folder"));
    }
    match path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        Some(parent) if parent.is_dir() => Ok(()),
        Some(parent) => {
            Err(format!("{root} does not exist and could not be created: {} is not a folder", parent.display()))
        }
        None => Err(format!("{root} is not a folder")),
    }
}

/// Design part 5.8's releases of `transition`, from it alone, so the owner locks the promises only when there is
/// something to release (engine.md:584): Rip when it leaves Ripping, Copying or Extracting (T36-R14), Remux when it
/// leaves Remuxing, both when it enters a waiting state or Failed; each at most once, Rip first. Def: T3-17; T36-7 adds
/// Copying, T36-10 Extracting. Use: T3-17.
pub(crate) fn released_steps(transition: &Transition) -> Vec<PromisedStep> {
    let stops = transition.new.is_waiting() || matches!(transition.new, State::Failed { .. });
    let leaves = |state: State| transition.old.as_ref() == Some(&state) && transition.new != state;
    let mut steps = Vec::new();
    if stops || leaves(State::Ripping) || leaves(State::Copying) || leaves(State::Extracting) {
        steps.push(PromisedStep::Rip);
    }
    if stops || leaves(State::Remuxing) {
        steps.push(PromisedStep::Remux);
    }
    steps
}

/// The Direct rip's check (design part 5.8, S54): an unreachable staging or library root gives ShareLost; staging must
/// hold `rip_bytes`, plus `remux_bytes` when the library shares its volume, plus what other jobs were promised there; a
/// library on its own volume must hold `remux_bytes` plus what other jobs were promised there. A `free_bytes` error
/// gives ShareLost and a short volume SpaceShort. Otherwise the job is promised Rip on staging and Remux on the
/// library (on staging when no library is set), and the check gives SpaceOk. ShareLost comes with its sentence, which
/// names the root and why (`<root> is unreachable: <why>`, staging first, or `the free space of <root> could not be
/// read: <error>`; design part 6.1, review round 1's V15); SpaceShort comes with sentence 15 and what is missing on the
/// short root's volume (`SpaceCheck::short`, T35-R26); SpaceOk comes with none. It reads `reach`,
/// `volume` and `free_bytes` (staging's, and the library's when on its own volume) before it locks `promises`, and
/// holds the lock only to add the promised amounts, compare and promise, so a share that stalls never holds the lock
/// the owner thread takes (engine.md:584). It reaches the roots and then runs `rip_check_reached`. Def: T23, its
/// sentence PR #6 review (V15), its lock T3-17, its split PR #14 review round 1 (R33). Use: T23, T26, T3-17.
pub(crate) fn rip_check(
    rip_bytes: u64,
    remux_bytes: u64,
    staging: &str,
    library: Option<&str>,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) -> SpaceCheck {
    for root in std::iter::once(staging).chain(library) {
        if let Reach::Unreachable(why) = shares.reach(root) {
            return SpaceCheck::lost(unreachable(root, &why));
        }
    }
    rip_check_reached(rip_bytes, remux_bytes, staging, library, shares, promises, job)
}

/// `rip_check` past its `reach`, for a caller that reached staging and the library root this time: CheckSpace, which
/// makes the staging root between the two (review round 1 of pull request 3, R33). It reads `volume` and `free_bytes`
/// before it locks `promises` (engine.md:584), and gives what `rip_check` gives after its reach. Def: PR #14 review
/// round 1 (R33). Use: `rip_check`, `check_space`.
pub(crate) fn rip_check_reached(
    rip_bytes: u64,
    remux_bytes: u64,
    staging: &str,
    library: Option<&str>,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) -> SpaceCheck {
    let staging_volume = volume_of(shares, staging);
    let library_volume = library.map(|root| volume_of(shares, root));
    let shared = library_volume.as_deref().is_none_or(|volume| volume == staging_volume);
    let staging_free = shares.free_bytes(staging);
    let library_free = match (library, library_volume.as_deref(), shared) {
        (Some(root), Some(volume), false) => Some((root, volume, shares.free_bytes(root))),
        _ => None,
    };
    let mut promises = promises.lock().unwrap_or_else(PoisonError::into_inner);
    let staging_needs = rip_bytes
        .saturating_add(if shared && library.is_some() { remux_bytes } else { 0 })
        .saturating_add(promises.promised(&staging_volume, job));
    let mut checks = vec![(staging, staging_volume.as_str(), staging_free, staging_needs)];
    if let Some((root, volume, free)) = library_free {
        checks.push((root, volume, free, remux_bytes.saturating_add(promises.promised(volume, job))));
    }
    for (root, volume, free, needs) in checks {
        match free {
            Err(error) => return SpaceCheck::lost(free_space_unread(root, &error)),
            Ok(free) if free < needs => return SpaceCheck::short(root, volume, needs, free),
            Ok(_) => {}
        }
    }
    promises.promise(job, PromisedStep::Rip, &staging_volume, rip_bytes);
    let remux_volume = library_volume.unwrap_or(staging_volume);
    promises.promise(job, PromisedStep::Remux, &remux_volume, remux_bytes);
    SpaceCheck::ok()
}

/// CheckSpace's check in Planned, past the roots' reach (design part 5.8, T36-R14). A Direct plan runs
/// `rip_check_reached` of its rip and remux promises against staging and `library`. A plan in copy mode chooses no
/// title before the copy, so only staging is checked, for `staging_bytes_needed(plan, disc_size)`, the disc's size
/// plus 2 percent, and that is promised as Rip, the job's staged data; `library` is not read and nothing is promised
/// on it. Def: T36-7. Use: `check_space`.
pub(crate) fn planned_check(
    plan: &Plan,
    disc_size: u64,
    staging: &str,
    library: Option<&str>,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) -> SpaceCheck {
    let rip_bytes = rip_promise(plan, disc_size);
    match plan.mode {
        Mode::Direct => {
            rip_check_reached(rip_bytes, planned_remux_promise(plan), staging, library, shares, promises, job)
        }
        Mode::Copy => staging_check_reached(rip_bytes, staging, shares, promises, job),
    }
}

/// CheckSpace's check in Extracting, past staging's reach (T36-R14): staging alone is checked, for `extract_promise`,
/// the main titles' sizes plus 5 percent, and that is promised as Rip; the library is not read and nothing is
/// promised on it, as before the copy. Def: T36-10. Use: `extract_space`.
pub(crate) fn extract_check(
    plan: &Plan,
    staging: &str,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) -> SpaceCheck {
    staging_check_reached(extract_promise(plan), staging, shares, promises, job)
}

/// The extraction's Rip promise on staging (T36-R14): `write_bytes_needed` of the main titles' sizes, the files the
/// extraction writes first, neither a title that is not wanted nor an extra counted (`extra_check`). Def: T36-10. Use:
/// `extract_check`, `rebuild_promise`.
pub(crate) fn extract_promise(plan: &Plan) -> u64 {
    planned_remux_promise(plan)
}

/// Staging alone must hold `bytes` plus what other jobs were promised on its volume; then `job` is promised Rip there
/// and the check gives SpaceOk. A `free_bytes` error gives ShareLost and a short volume SpaceShort with sentence 15. It
/// reads `volume` and `free_bytes` before it locks `promises` (engine.md:584). Def: T36-7. Use: `planned_check`,
/// `extract_check`.
fn staging_check_reached(
    bytes: u64,
    staging: &str,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) -> SpaceCheck {
    let volume = volume_of(shares, staging);
    let free = shares.free_bytes(staging);
    let mut promises = promises.lock().unwrap_or_else(PoisonError::into_inner);
    let needs = bytes.saturating_add(promises.promised(&volume, job));
    match free {
        Err(error) => SpaceCheck::lost(free_space_unread(staging, &error)),
        Ok(free) if free < needs => SpaceCheck::short(staging, &volume, needs, free),
        Ok(_) => {
            promises.promise(job, PromisedStep::Rip, &volume, bytes);
            SpaceCheck::ok()
        }
    }
}

/// The check of one extra before its rip or its extraction (the what-to-keep design, part 9.5), past the reach of
/// `root`, the staging root: `root` must hold `write_bytes_needed(bytes)`, the extra's own size, plus what other jobs
/// were promised on its volume, plus `movie`, what this job's film still needs there. With room, the job's promise of
/// `step` there becomes this extra's, and the check gives SpaceOk; without it no promise changes. A `free_bytes` error
/// gives ShareLost and a short volume SpaceShort with sentence 15. It reads `volume` and `free_bytes` before it locks
/// `promises` (engine.md:584). Def: what-to-keep plan 6, T5. Use: the engine's RipTitle and ExtractTitle.
pub(crate) fn extra_check(
    bytes: u64,
    movie: u64,
    step: PromisedStep,
    root: &str,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) -> SpaceCheck {
    let volume = volume_of(shares, root);
    let free = shares.free_bytes(root);
    let bytes = write_bytes_needed(bytes);
    let mut promises = promises.lock().unwrap_or_else(PoisonError::into_inner);
    let needs = bytes.saturating_add(movie).saturating_add(promises.promised(&volume, job));
    match free {
        Err(error) => SpaceCheck::lost(free_space_unread(root, &error)),
        Ok(free) if free < needs => SpaceCheck::short(root, &volume, needs, free),
        Ok(_) => {
            promises.promise(job, step, &volume, bytes);
            SpaceCheck::ok()
        }
    }
}

/// The Rip promise on staging: `staging_bytes_needed(plan, disc_size)` (plan/mod.rs; design part 5.8). Def: T23.
/// Use: T23, T25.
pub(crate) fn rip_promise(plan: &Plan, disc_size: u64) -> u64 {
    staging_bytes_needed(plan, disc_size)
}

/// The rip check's Remux promise on the library: `write_bytes_needed` of the main titles' sizes (S54, design part 5.8;
/// a title that is not wanted is not remuxed, T34-R5, and an extra gets its room when its turn comes, `extra_check`).
/// Def: T23. Use: T23, T25.
pub(crate) fn planned_remux_promise(plan: &Plan) -> u64 {
    write_bytes_needed(plan.main_titles().map(|title| title.size.unwrap_or(0)).fold(0, u64::saturating_add))
}

/// The remux check's Remux promise: `write_bytes_needed(staged_bytes)`, the staged files' sizes (S54, design part
/// 5.8). Def: T23. Use: T24, T25.
pub(crate) fn remux_promise(staged_bytes: u64) -> u64 {
    write_bytes_needed(staged_bytes)
}

/// The staged `.mkv` files' sizes summed: the files of each main title's staging folder, `staged_dir` of the title's
/// record in `titles`, so `<staging>/<id>/extract/<title key>` for a title extracted from the copy and
/// `<staging>/<id>/rip/<title key>` otherwise, a title with no record included (design part 5.6 step 6, S54, T36-R18;
/// a title that is not wanted is not remuxed, so its size is not counted, T34-R5, and in copy mode it was never
/// extracted, T36-R29; an extra is no part of the movie's remux and may have no file), listed with `mkv_files`. A
/// folder that cannot be listed, a missing one included, or a file whose size cannot be read is an Err naming it
/// (review round 1, V3; RR1-6(a)), never 0 bytes. It reads staging, so a caller computes it on its own thread before
/// it locks the `Promises`, never on the owner thread (engine.md:585). Def: PR #6 review (V3). Use: `remux_space`,
/// `space_freed`, `remux` (through `refine_remux_promise`, T3-17). Changed: T36-10 (`titles`).
pub(crate) fn staged_bytes(staging: &str, id: &str, plan: &Plan, titles: &[TitleRecord]) -> Result<u64, String> {
    let mut total: u64 = 0;
    for planned in plan.main_titles() {
        let dir = match titles.iter().find(|title| title.key == planned.key) {
            Some(title) => staged_dir(staging, id, plan, title),
            None => Path::new(staging).join(id).join("rip").join(&planned.key),
        };
        for file in mkv_files(&dir)? {
            let size = fs::metadata(&file).map_err(|error| format!("{}: {error}", file.display()))?.len();
            total = total.saturating_add(size);
        }
    }
    Ok(total)
}

/// The remux check of Decided over `staged_bytes`' result (design part 5.8, S54; review round 1, V3 and RR1-6(b)):
/// with the staged sizes, `remux_check` of `remux_promise(bytes)`. Without them, staging that `reach` finds
/// unreachable gives ShareLost naming it, the staging error after it, and no promise is touched; staging that answers
/// gives `remux_check` of the rip check's estimate, `planned_remux_promise(plan)`, never 0 bytes (design part 5.8: a
/// passed check means the job can finish), with `the staged files could not be read: <error>` as the sentence when the
/// check gives none: CheckSpace carries it with SpaceOk, and with SpaceShort, which carries sentence 15, CheckSpace
/// writes the staged error only to job.log (`remux_space`; the final review of review round 1, N1). ShareLost is
/// never fed for a staging error on a share that answers, which AwaitingShare's re-check, reading no staged file (S81,
/// Ruling W21), could not clear. Its share reads, as `remux_check`'s, come before the `promises` lock
/// (engine.md:584). Def: PR #6 review (V3), its lock T3-17. Use: `remux_space`, `space_freed`.
pub(crate) fn staged_remux_check(
    staged: Result<u64, String>,
    plan: &Plan,
    staging: &str,
    library: &str,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) -> SpaceCheck {
    let error = match staged {
        Ok(bytes) => return remux_check(remux_promise(bytes), library, shares, promises, job),
        Err(error) => error,
    };
    if let Reach::Unreachable(why) = shares.reach(staging) {
        return SpaceCheck::lost(format!("{}; the staged files could not be read: {error}", unreachable(staging, &why)));
    }
    let mut checked = remux_check(planned_remux_promise(plan), library, shares, promises, job);
    if checked.why.is_none() {
        checked.why = Some(format!("the staged files could not be read: {error}"));
    }
    checked
}

/// The promises a job holds across a restart, a return from a wait or a Retry, which no check made in this engine run
/// (design parts 5.8, 5.10, Rulings S75, R25.c2): `held_promise`'s step through Task 23's functions (`rebuild_promise`:
/// Rip in Ripping, and in Remuxing the plan's estimate, which the Remux step replaces with the staged sizes,
/// `refine_remux_promise`, Ruling T3-17-a; in Extracting the extraction's Rip promise), and from Ripping to Decided
/// (Ripping, RipVerified, Ejected, Inspecting, Decided) the Remux promise `rip_check` made,
/// `planned_remux_promise(plan)` on the volume of the plan kind's library root, or of staging when none is set, as
/// `rip_check` places it; the remux check replaces it in Decided. Every other state holds none, as `release_promises`
/// leaves it. A job between its copy and the hold after it (RipVerified and Ejected with `after_copy`) has chosen no
/// title yet, so it holds no Remux promise (T36-R14), and a Copying job holds the copy's Rip promise (`held_promise`).
/// A job in copy mode is checked on the library only before its remux, so in Inspecting and Decided it holds no Remux
/// promise either, as in the live run (Task 11). Nothing is promised without a plan or a `staging_root`. It reads no
/// share and no staged file, only the job folder's meta.json and `volume`, which answers from the root's text, so the
/// owner thread may call it (engine.md:585). Def: T25, its Remux promise T3-17. Use: T25.
pub(crate) fn rebuild_promises(
    promises: &mut Promises,
    shares: &dyn ShareConnector,
    record: &JobRecord,
    settings: &Settings,
    job_dir: &Path,
) {
    if let Some(step) = held_promise(&record.state) {
        rebuild_promise(promises, shares, step, record, settings, job_dir);
    }
    let checked = matches!(
        record.state,
        State::Ripping
            | State::RipVerified { after_copy: false }
            | State::Ejected { after_copy: false }
            | State::Inspecting
            | State::Decided { .. }
    );
    let (true, Some(plan), Some(staging)) = (checked, &record.plan, settings.staging_root.as_deref()) else {
        return;
    };
    // T36-R14: a job in copy mode made no rip check, so nothing is promised on the library before its remux check.
    if plan.mode == Mode::Copy {
        return;
    }
    let volume = volume_of(shares, library_root(plan, settings).unwrap_or(staging));
    promises.promise(&record.id, PromisedStep::Remux, &volume, planned_remux_promise(plan));
}

/// Ruling S75: `record`'s promise of `step` rebuilt from the job folder, through Task 23's functions. Rip is
/// `rip_promise(plan, meta.json's total_bytes)` on `volume_of` the job's `staging_root`, and in Extracting
/// `extract_promise(plan)`, the main titles' sizes, not the disc's (T36-R14); Remux is the rip check's
/// estimate, `planned_remux_promise(plan)`, on `volume_of` the plan kind's library root (`movies_root` for a movie),
/// read from no staged file, so the owner thread never lists staging (engine.md:585); the Remux step replaces it with
/// `remux_promise` of the staged sizes (`refine_remux_promise`). Nothing is promised without a plan or those roots.
/// Ruling T3-17-a amends S75 and V3(c): the Remuxing job's rebuilt Remux promise is the plan's estimate.
fn rebuild_promise(
    promises: &mut Promises,
    shares: &dyn ShareConnector,
    step: PromisedStep,
    record: &JobRecord,
    settings: &Settings,
    job_dir: &Path,
) {
    let (Some(plan), Some(staging)) = (&record.plan, settings.staging_root.as_deref()) else {
        return;
    };
    match step {
        PromisedStep::Rip if record.state == State::Extracting => {
            promises.promise(&record.id, step, &volume_of(shares, staging), extract_promise(plan));
        }
        PromisedStep::Rip => {
            let meta = fs::read(job_dir.join("meta.json")).ok();
            let meta = meta.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
            let disc_size = meta.and_then(|meta| meta["total_bytes"].as_u64()).unwrap_or(0);
            promises.promise(&record.id, step, &volume_of(shares, staging), rip_promise(plan, disc_size));
        }
        PromisedStep::Remux => {
            let Some(library) = library_root(plan, settings) else {
                return;
            };
            promises.promise(&record.id, step, &volume_of(shares, library), planned_remux_promise(plan));
        }
    }
}

/// The library root of the plan's kind: `movies_root` or `tv_root`. Def: T25. Use: T25; PR #14 review round 1 (R51):
/// check_space, decide, remux.
pub(crate) fn library_root<'a>(plan: &Plan, settings: &'a Settings) -> Option<&'a str> {
    match plan.kind {
        Kind::Movie => settings.movies_root.as_deref(),
        Kind::Tv => settings.tv_root.as_deref(),
    }
}

/// The remux's check (design part 5.8, S54): the staged files' sizes; SpaceOk replaces this job's Remux promise. An
/// unreachable library root, or a `free_bytes` error, gives ShareLost, with its sentence naming the root and why
/// (design part 6.1; review round 1, V15); a library that does not hold `remux_bytes` plus what other jobs were
/// promised on its volume gives SpaceShort with sentence 15 (T35-R26). Otherwise `job`'s Remux promise becomes
/// `remux_bytes` on the library's volume and the check gives SpaceOk. It reads `reach`, `volume` and `free_bytes`
/// before it locks `promises`, and holds the lock only to add the promised amounts, compare and promise
/// (engine.md:584). Def: T24, its sentence PR #6 review (V15), its lock T3-17. Use: T24, T3-17.
pub(crate) fn remux_check(
    remux_bytes: u64,
    library: &str,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) -> SpaceCheck {
    if let Reach::Unreachable(why) = shares.reach(library) {
        return SpaceCheck::lost(unreachable(library, &why));
    }
    let volume = volume_of(shares, library);
    let free = shares.free_bytes(library);
    let mut promises = promises.lock().unwrap_or_else(PoisonError::into_inner);
    let needs = remux_bytes.saturating_add(promises.promised(&volume, job));
    match free {
        Err(error) => SpaceCheck::lost(free_space_unread(library, &error)),
        Ok(free) if free < needs => SpaceCheck::short(library, &volume, needs, free),
        Ok(_) => {
            promises.promise(job, PromisedStep::Remux, &volume, remux_bytes);
            SpaceCheck::ok()
        }
    }
}

/// engine.md:585 (Ruling S75): the Remux step's own promise once its staged sizes are read with no lock held:
/// `remux_promise(bytes)` on `volume_of(library)`, written under the lock with `Promises::replace`, so the step
/// replaces only a Remux promise the job holds. Every way into Remuxing promises one before the step starts
/// (`remux_check`'s SpaceOk; `rebuild_promises` at a restart, a return or a Retry), and the owner releases a Remuxing
/// job's Remux promise only after the step has ended (step_done feeds its result, or a cancel's failure), so a release
/// is never undone, whatever the order (review round 1 of pull request 3, R30). Err leaves the estimate in place.
/// Ruling T3-17-a: it replaces the plan's estimate `rebuild_promise` gives a Remuxing job. Def: T3-17, its replace
/// PR #14 review round 1 (R30). Use: T3-17.
pub(crate) fn refine_remux_promise(
    staged: Result<u64, String>,
    library: &str,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    job: &str,
) {
    let Ok(bytes) = staged else {
        return;
    };
    let volume = volume_of(shares, library);
    let mut promises = promises.lock().unwrap_or_else(PoisonError::into_inner);
    promises.replace(job, PromisedStep::Remux, &volume, remux_promise(bytes));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use lazymkv_core::disc::disc;
    use lazymkv_core::job::FailureClass;
    use lazymkv_core::lookup::LookupInputs;
    use lazymkv_core::plan::extras::ExtraKind;
    use lazymkv_core::plan::movie::LibraryFacts;
    use lazymkv_core::plan::{Mode, PlannedRole};
    use lazymkv_core::plan::{plan as make_plan, PlanInputs};
    use lazymkv_core::record::Transition;
    use lazymkv_core::record::{TitleRecord, JOB_FORMAT};
    use lazymkv_core::robot::parse;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_platform::fakes::FakeShares;
    use lazymkv_platform::NoReach;

    /// movie-direct's plan: one title, `t00-00800`, whose estimate `planned_remux_promise` is more than 0.
    fn movie_plan() -> Plan {
        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/scan.txt");
        let typed = disc(&parse(&fs::read_to_string(scan).unwrap())).unwrap();
        let settings =
            Settings { staging_root: Some("/s".into()), movies_root: Some("/m".into()), ..Settings::default() };
        make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("AAA"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &settings,
        })
        .unwrap()
    }

    /// movie-direct-copy-plan's plan with `direct_candidates_max` 0: a plan in copy mode (T34-R4).
    fn copy_plan() -> Plan {
        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy-plan/scan.txt");
        let typed = disc(&parse(&fs::read_to_string(scan).unwrap())).unwrap();
        let settings = Settings {
            staging_root: Some("/s".into()),
            movies_root: Some("/m".into()),
            direct_candidates_max: 0,
            ..Settings::default()
        };
        let planned = make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("AAA"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &settings,
        })
        .unwrap();
        assert_eq!(planned.mode, Mode::Copy);
        planned
    }

    /// A job `a-1` in `state` with `plan`.
    fn job_in(state: State, plan: Plan) -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(), id: "a-1".to_string(), fingerprint: "AAA".to_string(), disc_id: None,
            drive: "tok0".to_string(), created_unix: 1, updated_unix: 1, state, message: None, rip_again: false,
            profile: "job.mmcp.xml".to_string(), plan: Some(plan), titles: Vec::<TitleRecord>::new(), filed_unix: None,
            collisions: vec![], notes: vec![], tuning_copy: None, rip_deleted_unix: None, copy_read_failures: 0,
            titles_read: 0, unread: false,
        }
    }

    /// T36-R14: before the copy only staging is checked, for the disc's size plus 2 percent, and promised as Rip; a
    /// library with no room does not stop the copy, and nothing is promised on it. A Direct plan with the same library
    /// waits for it.
    #[test]
    fn the_copy_asks_staging_for_the_disc_and_not_the_library() {
        let plan = copy_plan();
        let disc_size = 1_000_000;
        let needed = staging_bytes_needed(&plan, disc_size);
        assert_eq!(needed, 1_020_000);
        let shares = FakeShares::new();
        shares.set_free("/m", 0);
        shares.set_free("/s", needed - 1);
        let promises = Mutex::new(Promises::default());
        let short = planned_check(&plan, disc_size, "/s", Some("/m"), &shares, &promises, "a-1");
        assert_eq!(short.event, Event::SpaceShort);
        assert_eq!(short.short.map(|short| (short.root, short.needed)), Some(("/s".to_string(), needed)));
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/s"), "b-1"), 0);
        shares.set_free("/s", needed);
        assert_eq!(planned_check(&plan, disc_size, "/s", Some("/m"), &shares, &promises, "a-1"), SpaceCheck::ok());
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/s"), "b-1"), needed);
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/m"), "b-1"), 0);
        promises.lock().unwrap().release("a-1", PromisedStep::Rip);
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/s"), "b-1"), 0);
        let direct = planned_check(&movie_plan(), disc_size, "/s", Some("/m"), &shares, &promises, "b-1");
        assert_eq!(direct.short.map(|short| short.root), Some("/m".to_string()));
    }

    /// T36-R14: no title is chosen before the hold after the copy, so a job between the copy and the hold promises no
    /// remux on the library, and its copy's promise on staging ended with Copying.
    #[test]
    fn a_job_ejected_after_its_copy_promises_nothing_on_the_library() {
        let s = Scratch::new("ejected-after-copy");
        s.write("meta.json", r#"{"total_bytes": 1000000}"#);
        let settings =
            Settings { staging_root: Some("/s".into()), movies_root: Some("/m".into()), ..Settings::default() };
        let shares = FakeShares::new();
        for state in [State::RipVerified { after_copy: true }, State::Ejected { after_copy: true }] {
            let name = state.as_str();
            let mut promises = Promises::default();
            rebuild_promises(&mut promises, &shares, &job_in(state, copy_plan()), &settings, &s.0);
            assert_eq!(promises.promised(&volume_of(&shares, "/m"), "b-1"), 0, "{name} on the library");
            assert_eq!(promises.promised(&volume_of(&shares, "/s"), "b-1"), 0, "{name} on staging");
        }
    }

    /// T36-R14: a job in copy mode is checked on the library only before its remux, as a live run promises nothing
    /// there before that check; so after a restart, or a return from a wait, Inspecting and Decided hold no promise on
    /// the library either. A Direct job keeps the Remux promise its rip check made.
    #[test]
    fn a_copy_job_promises_nothing_on_the_library_before_its_remux_check() {
        let s = Scratch::new("copy-before-remux");
        s.write("meta.json", r#"{"total_bytes": 1000000}"#);
        let settings =
            Settings { staging_root: Some("/s".into()), movies_root: Some("/m".into()), ..Settings::default() };
        let shares = FakeShares::new();
        let (plan, _) = copy_plan_answered();
        for state in [State::Inspecting, State::Decided { approved: None }] {
            let name = state.as_str();
            let mut promises = Promises::default();
            rebuild_promises(&mut promises, &shares, &job_in(state.clone(), plan.clone()), &settings, &s.0);
            assert_eq!(promises.promised(&volume_of(&shares, "/m"), "b-1"), 0, "{name} on the library");
            assert_eq!(promises.promised(&volume_of(&shares, "/s"), "b-1"), 0, "{name} on staging");
            let mut direct = Promises::default();
            rebuild_promises(&mut direct, &shares, &job_in(state, movie_plan()), &settings, &s.0);
            let estimate = planned_remux_promise(&movie_plan());
            assert_eq!(direct.promised(&volume_of(&shares, "/m"), "b-1"), estimate, "{name}");
        }
    }

    /// `copy_plan` with its second title not wanted, as the plan made again after the hold leaves it when the owner
    /// names the first; and each title's record, with its number in the copy's scan.
    fn copy_plan_answered() -> (Plan, Vec<TitleRecord>) {
        let mut plan = copy_plan();
        plan.titles[1].role = PlannedRole::NotWanted;
        let record = |at: usize| TitleRecord {
            key: plan.titles[at].key.clone(), scan_title: plan.titles[at].title, rip_index: None, attempts: 0,
            verified: false, verify_failures: 0, read_errors: Vec::new(), rip_reviews: Vec::new(), decision: None,
            filed: None, in_library: None, rip_started_ms: None, copy_index: Some(plan.titles[at].title),
            read_failures: 0,
            left_out: None,
        };
        let records = vec![record(0), record(1)];
        (plan, records)
    }

    /// T36-R14: before the extraction staging alone is checked, for the wanted titles' sizes plus 5 percent, and that
    /// is promised as Rip; a title not wanted is not counted, and the library is neither read nor promised anything.
    #[test]
    fn the_extraction_asks_staging_for_the_wanted_titles_only() {
        let (plan, _) = copy_plan_answered();
        let wanted = plan.titles[0].size.unwrap_or(0);
        assert!(wanted > 0 && plan.titles[1].size.unwrap_or(0) > 0);
        let needed = extract_promise(&plan);
        assert_eq!(needed, write_bytes_needed(wanted));
        let shares = FakeShares::new();
        shares.set_free("/m", 0);
        shares.set_free("/s", needed - 1);
        let promises = Mutex::new(Promises::default());
        let short = extract_check(&plan, "/s", &shares, &promises, "a-1");
        assert_eq!(short.short.map(|short| (short.root, short.needed)), Some(("/s".to_string(), needed)));
        shares.set_free("/s", needed);
        assert_eq!(extract_check(&plan, "/s", &shares, &promises, "a-1"), SpaceCheck::ok());
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/s"), "b-1"), needed);
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/m"), "b-1"), 0);
        assert_eq!(shares.free_reads("/m"), 0, "the library was read");
        promises.lock().unwrap().release("a-1", PromisedStep::Rip);
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/s"), "b-1"), 0);
    }

    /// T36-R14: a job in Extracting holds Rip across a restart, the wanted titles' sizes plus 5 percent on staging, not
    /// the disc's size, and nothing on the library; leaving Extracting releases it.
    #[test]
    fn an_extracting_job_promises_its_wanted_titles_after_a_restart() {
        let s = Scratch::new("extracting-promise");
        s.write("meta.json", r#"{"total_bytes": 1000000}"#);
        let settings =
            Settings { staging_root: Some("/s".into()), movies_root: Some("/m".into()), ..Settings::default() };
        let shares = FakeShares::new();
        let (plan, _) = copy_plan_answered();
        let mut promises = Promises::default();
        rebuild_promises(&mut promises, &shares, &job_in(State::Extracting, plan.clone()), &settings, &s.0);
        assert_eq!(promises.promised(&volume_of(&shares, "/s"), "b-1"), extract_promise(&plan));
        assert_ne!(extract_promise(&plan), staging_bytes_needed(&plan, 1_000_000));
        assert_eq!(promises.promised(&volume_of(&shares, "/m"), "b-1"), 0);
        let left = Transition {
            time_unix: 1, event: Some(Event::TitleVerified { last: true }), old: Some(State::Extracting),
            new: State::Inspecting, actions: Vec::new(),
        };
        assert_eq!(released_steps(&left), vec![PromisedStep::Rip]);
    }

    /// T36-R18, T36-R29: the staged size of a job in copy mode is the wanted titles' extracted files, under `extract`;
    /// a title not wanted, never extracted, is not counted and its missing folder is no error.
    #[test]
    fn the_staged_size_of_a_copy_job_counts_the_wanted_titles_only() {
        let s = Scratch::new("staged-bytes-copy");
        let (plan, records) = copy_plan_answered();
        let key = plan.titles[0].key.clone();
        s.write(&format!("a-1/extract/{key}/title_t01.mkv"), [0u8; 16]);
        s.write(&format!("a-1/rip/{key}/title_t00.mkv"), [0u8; 1000]);
        assert_eq!(staged_bytes(s.0.to_str().unwrap(), "a-1", &plan, &records), Ok(16));
        let missing = staged_bytes(s.0.to_str().unwrap(), "b-1", &plan, &records).unwrap_err();
        let folder = s.0.join("b-1").join("extract").join(&key);
        assert!(missing.starts_with(&format!("{}: ", folder.display())), "{missing}");
    }

    #[test]
    fn a_rip_check_on_a_volume_shared_with_the_library_counts_its_own_remux() {
        let shares = FakeShares::new();
        shares.same_volume("/s", "/m");
        shares.set_free("/s", 8601);
        shares.set_free("/m", 8601);
        let promises = Mutex::new(Promises::default());
        assert_eq!(rip_check(4301, 4301, "/s", Some("/m"), &shares, &promises, "a-1").event, Event::SpaceShort);
        shares.set_free("/s", 8602);
        shares.set_free("/m", 8602);
        assert_eq!(rip_check(4301, 4301, "/s", Some("/m"), &shares, &promises, "a-1"), SpaceCheck::ok());
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/s"), "other"), 8602);
    }

    #[test]
    fn another_jobs_promised_remux_counts_against_this_rip() {
        let shares = FakeShares::new();
        shares.same_volume("/s", "/m");
        let promises = Mutex::new(Promises::default());
        promises.lock().unwrap().promise("a-1", PromisedStep::Remux, &volume_of(&shares, "/m"), 4301);
        shares.set_free("/s", 12902);
        shares.set_free("/m", 12902);
        assert_eq!(rip_check(4301, 4301, "/s", Some("/m"), &shares, &promises, "b-1").event, Event::SpaceShort);
        shares.set_free("/s", 12903);
        shares.set_free("/m", 12903);
        assert_eq!(rip_check(4301, 4301, "/s", Some("/m"), &shares, &promises, "b-1"), SpaceCheck::ok());
    }

    #[test]
    fn the_remux_check_replaces_the_rips_remux_promise_with_the_staged_size() {
        let shares = FakeShares::new();
        let promises = Mutex::new(Promises::default());
        let library = volume_of(&shares, "/m");
        promises.lock().unwrap().promise("a-1", PromisedStep::Remux, &library, 4301);
        shares.set_free("/m", 17);
        assert_eq!(remux_check(17, "/m", &shares, &promises, "a-1"), SpaceCheck::ok());
        assert_eq!(promises.lock().unwrap().promised(&library, "b-1"), 17);
        shares.set_free("/m", 16);
        assert_eq!(remux_check(17, "/m", &shares, &promises, "a-1").event, Event::SpaceShort);
    }

    #[test]
    fn a_promise_is_released_when_its_step_finishes() {
        let mut promises = Promises::default();
        promises.promise("a-1", PromisedStep::Rip, "v", 100);
        promises.promise("a-1", PromisedStep::Remux, "v", 50);
        assert_eq!(promises.promised("v", "b-1"), 150);
        assert_eq!(promises.promised("v", "a-1"), 0);
        promises.release("a-1", PromisedStep::Rip);
        assert_eq!(promises.promised("v", "b-1"), 50);
    }

    /// Review round 1, V15 (design part 6.1): ShareLost names the root that does not answer and why, staging first, and
    /// makes no promise.
    #[test]
    fn an_unreachable_root_is_named_with_its_reason() {
        let shares = FakeShares::new();
        shares.set_reach("/m", Reach::Unreachable("cable out".to_string()));
        let promises = Mutex::new(Promises::default());
        let lost = rip_check(4301, 4301, "/s", Some("/m"), &shares, &promises, "a-1");
        assert_eq!(lost, SpaceCheck::lost("/m is unreachable: cable out".to_string()));
        shares.set_reach("/s", Reach::Unreachable("gone".to_string()));
        let lost = rip_check(4301, 4301, "/s", Some("/m"), &shares, &promises, "a-1");
        assert_eq!(lost, SpaceCheck::lost("/s is unreachable: gone".to_string()));
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/s"), "b-1"), 0);
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/m"), "b-1"), 0);
    }

    /// Review round 1, V15: the remux check names an unreachable library and leaves the job's earlier Remux promise as
    /// it was.
    #[test]
    fn the_remux_check_names_an_unreachable_library() {
        let shares = FakeShares::new();
        let promises = Mutex::new(Promises::default());
        let library = volume_of(&shares, "/m");
        promises.lock().unwrap().promise("a-1", PromisedStep::Remux, &library, 4301);
        shares.set_reach("/m", Reach::Unreachable("cable out".to_string()));
        let lost = remux_check(17, "/m", &shares, &promises, "a-1");
        assert_eq!(lost, SpaceCheck::lost("/m is unreachable: cable out".to_string()));
        assert_eq!(promises.lock().unwrap().promised(&library, "b-1"), 4301);
    }

    /// Review round 1, V15: a free space that cannot be read is ShareLost naming the root and the error, in both
    /// checks. `/m` answers while its free space cannot be read (`FakeShares::set_free_error`, Ruling W21).
    #[test]
    fn a_free_space_error_is_named_with_its_root() {
        let named = SpaceCheck::lost("the free space of /m could not be read: access is denied".to_string());
        let shares = FakeShares::new();
        shares.set_free_error("/m", "access is denied");
        let promises = Mutex::new(Promises::default());
        let rip = rip_check(4301, 4301, "/s", Some("/m"), &shares, &promises, "a-1");
        assert_eq!(rip, named.clone());
        assert_eq!(remux_check(17, "/m", &shares, &promises, "a-1"), named);
        assert_eq!(promises.lock().unwrap().promised("/m", "b-1"), 0);
    }

    /// Review round 1, V3: the staged sizes are every planned title's `.mkv` files summed, and only those.
    #[test]
    fn staged_bytes_sums_every_planned_titles_staged_file() {
        let s = Scratch::new("staged-bytes");
        let mut plan = movie_plan();
        let mut second = plan.titles[0].clone();
        second.key = "t01-00801".to_string();
        plan.titles.push(second);
        s.write("a-1/rip/t00-00800/title_t00.mkv", [0u8; 16]);
        s.write("a-1/rip/t00-00800/notes.txt", [0u8; 100]);
        s.write("a-1/rip/t01-00801/title_t01.MKV", [0u8; 5]);
        s.write("a-1/rip/t02-00802/title_t02.mkv", [0u8; 1000]);
        assert_eq!(staged_bytes(s.0.to_str().unwrap(), "a-1", &plan, &[]), Ok(21));
        let missing = staged_bytes(s.0.to_str().unwrap(), "b-1", &plan, &[]).unwrap_err();
        let folder = s.0.join("b-1").join("rip").join("t00-00800");
        assert!(missing.starts_with(&format!("{}: ", folder.display())), "{missing}");
    }

    /// T34-R5: a title that is not wanted is not remuxed, so neither its staged file nor its planned size is counted
    /// for the remux.
    #[test]
    fn a_title_not_wanted_is_not_counted_for_the_remux() {
        let s = Scratch::new("staged-bytes-not-wanted");
        let mut plan = movie_plan();
        let mut second = plan.titles[0].clone();
        second.key = "t01-00801".to_string();
        plan.titles.push(second);
        let both = planned_remux_promise(&plan);
        plan.titles[1].role = PlannedRole::NotWanted;
        let one = planned_remux_promise(&plan);
        assert!(one < both, "{one} {both}");
        plan.titles.truncate(1);
        assert_eq!(planned_remux_promise(&plan), one);
        let mut plan_again = plan.clone();
        let mut not_wanted = plan.titles[0].clone();
        not_wanted.key = "t01-00801".to_string();
        not_wanted.role = PlannedRole::NotWanted;
        plan_again.titles.push(not_wanted);
        s.write("a-1/rip/t00-00800/title_t00.mkv", [0u8; 16]);
        s.write("a-1/rip/t01-00801/title_t01.mkv", [0u8; 5]);
        assert_eq!(staged_bytes(s.0.to_str().unwrap(), "a-1", &plan_again, &[]), Ok(16));
    }

    /// `movie_plan` with an extra of its size, `t01-00901`.
    pub(crate) fn plan_with_an_extra() -> Plan {
        let mut plan = movie_plan();
        let mut extra = plan.titles[0].clone();
        extra.key = "t01-00901".to_string();
        extra.role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
        plan.titles.push(extra);
        plan
    }

    /// The what-to-keep design, part 9.5: an extra is remuxed after the movie is filed, so neither its planned size
    /// nor its staged file is counted for the movie's remux.
    #[test]
    fn the_film_s_checks_count_no_extra() {
        let s = Scratch::new("staged-bytes-extra");
        let plan = plan_with_an_extra();
        assert_eq!(planned_remux_promise(&plan), planned_remux_promise(&movie_plan()));
        assert_eq!(extract_promise(&plan), extract_promise(&movie_plan()));
        s.write("a-1/rip/t00-00800/title_t00.mkv", [0u8; 16]);
        assert_eq!(staged_bytes(s.0.to_str().unwrap(), "a-1", &plan, &[]), Ok(16), "the extra has no folder");
        s.write("a-1/rip/t01-00901/title_t01.mkv", [0u8; 5]);
        assert_eq!(staged_bytes(s.0.to_str().unwrap(), "a-1", &plan, &[]), Ok(16));
    }

    /// The what-to-keep design, part 9.5: an extra gets room only beside what the movie still needs there and what
    /// other jobs were promised. The job's own promise does not count, and with room it becomes the extra's. Without
    /// room no promise changes.
    #[test]
    fn an_extra_gets_room_only_beside_what_the_film_needs() {
        let shares = FakeShares::new();
        shares.set_free("/s", 100);
        let volume = volume_of(&shares, "/s");
        let promises = Mutex::new(Promises::default());
        promises.lock().unwrap().promise("a-1", PromisedStep::Rip, &volume, 70);
        let check = |movie: u64| extra_check(40, movie, PromisedStep::Rip, "/s", &shares, &promises, "a-1");
        let promised = || promises.lock().unwrap().promised(&volume, "other");
        assert_eq!(check(60), SpaceCheck::short("/s", &volume, 102, 100));
        assert_eq!(promised(), 70);
        assert_eq!(check(50), SpaceCheck::ok());
        assert_eq!(promised(), 42);
        promises.lock().unwrap().promise("b-1", PromisedStep::Remux, &volume, 8);
        assert_eq!(check(50), SpaceCheck::ok());
        promises.lock().unwrap().promise("b-1", PromisedStep::Remux, &volume, 9);
        assert_eq!(check(50), SpaceCheck::short("/s", &volume, 101, 100));
        assert_eq!(promised(), 51);
        shares.set_free_error("/s", "access is denied");
        let lost = SpaceCheck::lost("the free space of /s could not be read: access is denied".to_string());
        assert_eq!(check(0), lost);
    }

    /// Review round 1, V3 (RR1-6(b)): staged sizes that cannot be read give ShareLost only when staging does not
    /// answer, leaving the job's promise as it was; otherwise the check promises the plan's estimate, not 0 bytes, and
    /// says why.
    #[test]
    fn an_unreadable_title_folder_gives_share_lost_only_when_staging_is_unreachable() {
        let plan = movie_plan();
        let estimate = planned_remux_promise(&plan);
        let shares = FakeShares::new();
        let library = volume_of(&shares, "/m");
        let promises = Mutex::new(Promises::default());
        promises.lock().unwrap().promise("a-1", PromisedStep::Remux, &library, 4301);
        let unread = || Err::<u64, String>("/s/a-1/rip/t00-00800: not found".to_string());
        shares.set_reach("/s", Reach::Unreachable("gone".to_string()));
        let SpaceCheck { event: found, why, .. } =
            staged_remux_check(unread(), &plan, "/s", "/m", &shares, &promises, "a-1");
        assert_eq!(found, Event::ShareLost);
        let named = "/s is unreachable: gone; the staged files could not be read: /s/a-1/rip/t00-00800: not found";
        assert_eq!(why.as_deref(), Some(named));
        assert_eq!(promises.lock().unwrap().promised(&library, "b-1"), 4301);
        shares.set_reach("/s", Reach::Reachable);
        let SpaceCheck { event: found, why, .. } =
            staged_remux_check(unread(), &plan, "/s", "/m", &shares, &promises, "a-1");
        assert_eq!(found, Event::SpaceOk);
        assert_eq!(why.as_deref(), Some("the staged files could not be read: /s/a-1/rip/t00-00800: not found"));
        assert!(estimate > 0);
        assert_eq!(promises.lock().unwrap().promised(&library, "b-1"), estimate);
        assert_eq!(staged_remux_check(Ok(16), &plan, "/s", "/m", &shares, &promises, "a-1"), SpaceCheck::ok());
        assert_eq!(promises.lock().unwrap().promised(&library, "b-1"), remux_promise(16));
    }

    /// Shares that fail the test when a read runs while the promises are locked (engine.md:584).
    struct LockProbe(Arc<Mutex<Promises>>);

    impl ShareConnector for LockProbe {
        fn reach(&self, root: &str) -> Reach {
            assert!(self.0.try_lock().is_ok(), "reach({root}) ran under the promises lock");
            Reach::Reachable
        }
        fn free_bytes(&self, root: &str) -> io::Result<u64> {
            assert!(self.0.try_lock().is_ok(), "free_bytes({root}) ran under the promises lock");
            Ok(u64::MAX)
        }
        fn volume(&self, root: &str) -> Option<String> {
            Some(root.to_string())
        }
        fn try_login(&self, share: &str, _: &str, _: &str) -> Result<(), (NoReach, String)> {
            panic!("a login was tried at {share}")
        }
    }

    #[test]
    fn the_checks_read_the_shares_before_they_take_the_promises_lock() {
        let promises = Arc::new(Mutex::new(Promises::default()));
        let probe = LockProbe(Arc::clone(&promises));
        assert_eq!(rip_check(1, 1, "/s", Some("/m"), &probe, &promises, "a-1"), SpaceCheck::ok());
        assert_eq!(remux_check(1, "/m", &probe, &promises, "a-1"), SpaceCheck::ok());
        let unread = Err("/s/a-1/rip/t00-00800: not found".to_string());
        let checked = staged_remux_check(unread, &movie_plan(), "/s", "/m", &probe, &promises, "a-1");
        assert_eq!(checked.event, Event::SpaceOk);
    }

    #[test]
    fn the_steps_a_transition_releases_are_computed_from_it_alone() {
        let released =
            |old: Option<State>, new: State| released_steps(&Transition { time_unix: 1, event: None, old, new, actions: vec![] });
        let planned = || State::Planned { mode: Mode::Direct };
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) };
        let both = vec![PromisedStep::Rip, PromisedStep::Remux];
        assert_eq!(released(Some(State::Ripping), State::RipVerified { after_copy: false }), vec![PromisedStep::Rip]);
        assert_eq!(released(Some(State::Remuxing), State::Verified), vec![PromisedStep::Remux]);
        assert_eq!(released(Some(planned()), State::AwaitingSpace { return_to: Box::new(planned()) }), both);
        assert_eq!(released(Some(State::Ripping), failed), both);
        assert_eq!(released(None, State::Fingerprinted), Vec::<PromisedStep>::new());
        assert_eq!(released(Some(planned()), planned()), Vec::<PromisedStep>::new());
        assert_eq!(released(Some(State::Decided { approved: None }), State::Remuxing), Vec::<PromisedStep>::new());
    }

    #[test]
    fn a_missing_root_under_a_folder_is_made_and_nothing_deeper() {
        let s = Scratch::new("make-root");
        let made = s.0.join("engine");
        assert_eq!(make_root(made.to_str().unwrap()), Ok(()));
        assert!(made.is_dir());
        assert_eq!(make_root(made.to_str().unwrap()), Ok(()));
        let parent = s.0.join("absent");
        let deeper = parent.join("engine");
        let refused = make_root(deeper.to_str().unwrap()).unwrap_err();
        let expected =
            format!("{} does not exist and could not be created: {} is not a folder", deeper.display(), parent.display());
        assert_eq!(refused, expected);
        assert!(!parent.exists());
    }

    /// Review round 1 of pull request 3 (V11): a root that exists and is not a folder is refused by `make_root` and
    /// `root_ready` alike, and is left as it was.
    #[test]
    fn a_root_that_is_a_file_is_not_a_folder_and_is_left_alone() {
        let s = Scratch::new("root-file");
        let file = s.write_path("engine", "x");
        let root = file.to_str().unwrap();
        let expected = format!("{root} is not a folder");
        assert_eq!(make_root(root), Err(expected.clone()));
        assert_eq!(root_ready(root), Err(expected));
        assert_eq!(fs::read_to_string(&file).unwrap(), "x");
    }

    /// engine.md:585: a Remuxing job's rebuilt Remux promise is the plan's estimate on the library's volume whatever
    /// staging holds, so the owner thread reads no staged file; its Remux step replaces it (`refine_remux_promise`).
    /// Replaces `an_unreadable_staging_folder_rebuilds_the_remux_promise_from_the_plan`, with its record and settings.
    #[test]
    fn a_rebuilt_remux_promise_is_the_plans_estimate_and_reads_no_staged_file() {
        let plan = movie_plan();
        let s = Scratch::new("rebuild-estimate");
        let staging = s.0.join("staging");
        let settings = Settings {
            staging_root: Some(staging.to_str().unwrap().to_string()),
            movies_root: Some("/m".to_string()),
            ..Settings::default()
        };
        let record = JobRecord {
            format: JOB_FORMAT.to_string(), id: "a-1".to_string(), fingerprint: "AAA".to_string(), disc_id: None,
            drive: "tok0".to_string(), created_unix: 1, updated_unix: 1, state: State::Remuxing, message: None,
            rip_again: false, profile: "job.mmcp.xml".to_string(), plan: Some(plan.clone()),
            titles: Vec::<TitleRecord>::new(), filed_unix: None, collisions: vec![], notes: vec![], tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        };
        let shares = FakeShares::new();
        for staged in [false, true] {
            if staged {
                s.write("staging/a-1/rip/t00-00800/title_t00.mkv", [0u8; 16]);
            }
            let mut promises = Promises::default();
            rebuild_promises(&mut promises, &shares, &record, &settings, &s.0);
            assert_eq!(promises.promised(&volume_of(&shares, "/m"), "b-1"), planned_remux_promise(&plan), "{staged}");
        }
    }

    #[test]
    fn the_remux_step_replaces_the_estimate_with_the_staged_sizes() {
        let shares = FakeShares::new();
        let library = volume_of(&shares, "/m");
        let promises = Mutex::new(Promises::default());
        promises.lock().unwrap().promise("a-1", PromisedStep::Remux, &library, 4301);
        refine_remux_promise(Err("/s/a-1/rip/t00-00800: not found".to_string()), "/m", &shares, &promises, "a-1");
        assert_eq!(promises.lock().unwrap().promised(&library, "b-1"), 4301);
        refine_remux_promise(Ok(16), "/m", &shares, &promises, "a-1");
        assert_eq!(promises.lock().unwrap().promised(&library, "b-1"), remux_promise(16));
        promises.lock().unwrap().release("a-1", PromisedStep::Remux);
        refine_remux_promise(Ok(16), "/m", &shares, &promises, "a-1");
        assert_eq!(promises.lock().unwrap().promised(&library, "b-1"), 0);
    }

    /// Design part 9.5, T35-R26: a short check names the short root, its volume and the bytes missing, needed and
    /// free there, in its sentence and in `short`; a shared volume names staging, a library on its own volume itself.
    #[test]
    fn a_short_check_names_the_root_and_the_missing_bytes() {
        let shares = FakeShares::new();
        shares.set_free("/s", 2_000_000_000);
        let promises = Mutex::new(Promises::default());
        let short = rip_check(4_250_000_000, 1, "/s", Some("/m"), &shares, &promises, "a-1");
        let expected = Shortfall {
            root: "/s".to_string(), volume: volume_of(&shares, "/s"), missing: 2_250_000_000, needed: 4_250_000_000,
            free: 2_000_000_000,
        };
        assert_eq!(short.event, Event::SpaceShort);
        assert_eq!(short.why.as_deref(), Some("/s needs 2.3 GB more room (4.3 GB needed, 2.0 GB free)"));
        assert_eq!(short.short, Some(expected));
        shares.set_free("/s", u64::MAX);
        shares.set_free("/m", 300_000_000);
        let library = rip_check(1, 400_000_000, "/s", Some("/m"), &shares, &promises, "a-1");
        assert_eq!(library.short.as_ref().map(|short| (short.root.as_str(), short.missing)), Some(("/m", 100_000_000)));
        assert_eq!(library.why.as_deref(), Some("/m needs 0.1 GB more room (0.4 GB needed, 0.3 GB free)"));
        let remux = remux_check(400_000_000, "/m", &shares, &promises, "a-1");
        assert_eq!(remux, library);
        assert_eq!(promises.lock().unwrap().promised(&volume_of(&shares, "/m"), "b-1"), 0);
    }

    /// T35-R26: the missing amount is rounded up, so 1 byte missing reads 0.1 GB; the needed and free amounts are
    /// rounded to the nearest tenth.
    #[test]
    fn the_sentence_rounds_the_missing_amount_up() {
        let short = |needed: u64, free: u64| {
            let missing = needed - free;
            short_sentence(&Shortfall { root: "/s".to_string(), volume: "/s".to_string(), missing, needed, free })
        };
        assert_eq!(short(4_301, 4_300), "/s needs 0.1 GB more room (0.0 GB needed, 0.0 GB free)");
        assert_eq!(short(1_000_000_002, 1), "/s needs 1.1 GB more room (1.0 GB needed, 0.0 GB free)");
        assert_eq!(short(1_050_000_000, 949_999_999), "/s needs 0.2 GB more room (1.1 GB needed, 0.9 GB free)");
        let most = "/s needs 18446744073.8 GB more room (18446744073.7 GB needed, 0.0 GB free)";
        assert_eq!(short(u64::MAX, 0), most);
    }
}
