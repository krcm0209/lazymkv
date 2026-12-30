//! The `review` request's worker (phase 3 design, part 6.2): the job's review document, filled with what only the
//! engine can read, built on a thread of its own because those reads touch the staging, tuning and library shares,
//! which the owner thread never reads. Subtitle lines go into the document only: nothing here logs them or puts them in
//! an error. Def: P3-T9. Use: P3-T13, P3-T14, P3-T16.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::UNIX_EPOCH;

use lazymkv_core::decision::{COPY_LABEL_MAX, KEEP_BOTH_COPY};
use lazymkv_core::disc::{Disc, StreamKind};
use lazymkv_core::folders::WorkFolder;
use lazymkv_core::job::{Held, State};
use lazymkv_clients::{reason_text, tmdb_search, HttpTransport, Lookup, LookupState, Outcome, Seasons};
use lazymkv_core::lookup::name::label_to_search;
use lazymkv_core::lookup::tmdb::{TmdbKind, TmdbRecord, TmdbSearch};
use lazymkv_core::lookup::stale::civil_date;
use lazymkv_core::plan::season::plan_seasons;
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::plan::Mode;
use lazymkv_core::record::{FiledFile, JobRecord, TuningCopy};
use lazymkv_core::recording::files::FilesEntry;
use lazymkv_core::refusal::Refusal;
use lazymkv_core::review_doc::{self, DocInputs, FileThere, Item, ItemKind, PointKind, ReviewDoc, ReviewWith, RipCheck};
use lazymkv_core::robot::parse;
use lazymkv_core::settings::{configured_root, Settings};
use lazymkv_core::subtitle::text::READING;
use lazymkv_dev::cmd::sheet::{job_record, job_scan, job_search, job_work_folder, title_reading};
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::{Reach, ShareConnector};

use crate::cleanup::kept_until;
use crate::file_phase::{is_own, own_files, staged_text};
use crate::folders::{look, Ask};
use crate::identity::{fetch_or_missed, Fetched};
use crate::owner::{panic_text, JobContext};
use crate::refile::{retention_ended, rip_state, RipState};
use crate::steps::{bounded_listing, copy_dir, has_staged_file, mkv_files, read_lossy, staged_dir_of, staged_report};
use crate::store::StoredFolder;
use crate::tuning::DATASET;

/// The start of the answer of a review whose worker panicked (phase 3 design, part 6.2). Def: P3-T9. Use: P3-T13,
/// P3-T14, P3-T16.
pub(crate) const REVIEW_PANICKED: &str = "the review could not be built: ";

/// A `review` request's work, handed to `spawn_review` by the owner thread (phase 3 design, part 6.2; phase 4 design,
/// part 8.2): the job, the identity and season the sheet is built for (`with`, Z4-31), whether every item is listed,
/// the stored season sessions, the show order and the remembered folders (`folders`, whose marks a look for another
/// film or show needs, LF-R4) read from the engine's own data folder, the record the owner holds for the job from an
/// earlier sheet (`held`, T43-R14), and what a fetch of TMDb needs. Def: phase 4 pull request 3, Task 7.
pub(crate) struct ReviewJob {
    pub context: JobContext,
    pub with: ReviewWith,
    pub all: bool,
    pub sessions: Vec<SeasonSession>,
    pub session_order: Vec<i64>,
    pub folders: Vec<StoredFolder>,
    /// The engine's settings of the moment, for the look at the library (`folders::Ask`).
    pub now: Settings,
    pub held: Option<Fetched>,
    pub http: Arc<dyn HttpTransport>,
    pub token: Option<String>,
    pub today: String,
    /// The document's stamp. The owner thread makes it when the request comes in, from the record in `context`
    /// (RF-R4): made later, it could be the stamp of a job that has changed since. Def: the review page's answers,
    /// task 2.
    pub stamp: String,
}

/// What a `review` worker built: the document or the refusal, and the record it fetched from TMDb for the sheet, if
/// it fetched one, which the owner keeps in memory for the approval that follows and never saves (Z4-31, T43-R14).
/// Def: phase 4 pull request 3, Task 7.
pub(crate) struct Built {
    pub doc: Result<ReviewDoc, Refusal>,
    pub fetched: Option<Fetched>,
}

/// Builds `job`'s review document on a thread of its own and hands it to `reply` (phase 3 design, part 6.2): the owner
/// thread starts it, keeps the handle (a stop does not wait for it: it only reads, and a share can stall a read) and
/// sends the answer to the asking client. The worker reads `scan.txt`, the saved search `tmdb-search.json` (absent or
/// unreadable gives no list, T34-R12) and each title's files from the job folder, the staged file's path and the OCR
/// reading's lines from the staging share (else the reading of `<tuning_root>\dataset\`), and the colliding library
/// files, asking each share with `shares.reach` first: a share that does not answer gives `unread` evidence or no
/// entry, never an error. A filed job's rip is checked at `now_unix` (`refile::rip_state`). With an identity or a
/// season in `with`, the record the sheet needs is found or fetched first (`sheet_record`), and for another film or
/// show than the job's own its folder is looked for in the library (`library_folder`). A panic is answered as
/// `REVIEW_PANICKED` and its text, with nothing fetched. Def: P3-T9, `now_unix` T33-12. Use: P3-T13, P3-T14, P3-T16.
/// Changed: phase 4 pull request 3, Task 7.
pub(crate) fn spawn_review(
    job: ReviewJob,
    shares: Arc<dyn ShareConnector>,
    now_unix: u64,
    reply: impl FnOnce(Built) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let built = panic::catch_unwind(AssertUnwindSafe(|| build_review(&job, &shares, now_unix)));
        reply(built.unwrap_or_else(|payload| Built {
            doc: Err(format!("{REVIEW_PANICKED}{}", panic_text(&*payload)).into()),
            fetched: None,
        }));
    })
}

/// What the engine read for the document (`DocInputs`' maps).
#[derive(Default)]
struct Read {
    staged: BTreeMap<String, String>,
    lines: BTreeMap<(String, u32), Vec<String>>,
    unread: BTreeMap<(String, u32), String>,
    collisions: BTreeMap<String, String>,
    nothing_at: BTreeSet<String>,
    /// The library roots that answered when the collisions were looked at.
    answered: Vec<String>,
    /// What `rip_state` found of a filed job's rip; None for any other job, whose document is `RipCheck::Kept`, and
    /// for a filed job past its retention.
    rip: Option<RipState>,
    /// The end of a filed job's retention when it has ended (`retention_ended`), which the sheet gives as the rip's
    /// day whatever is still on the staging share (ruling T33-E15).
    retention_ended: Option<u64>,
    /// The job folder's saved search (`job_search`), for the identity's list.
    search: Option<TmdbSearch>,
    /// The job's TMDb record (`tmdb_record`), for a show's season.
    tmdb: Option<TmdbRecord>,
}

/// The record a sheet is built with and why TMDb gave none, and what was fetched for it.
struct SheetRecord {
    tmdb: Option<TmdbRecord>,
    missing: Option<String>,
    fetched: Option<Fetched>,
}

/// The document of `job` (phase 3 design, part 6.2): `review_doc::build` over the job folder's scan, what `read`
/// found and the record `sheet_record` gives. A job folder whose `scan.txt` cannot be read gives
/// `review_doc::nothing_to_review`'s refusal first (such a job may have no scan), else the read error naming the file
/// (`job_scan`). A sheet that nothing names a film or show for also asks TMDb for the disc's label
/// (`suggest_by_label`), which can take up to the request's 10 s. Then the document gets what only the engine knows
/// (RF-R8): the files in the job's way and the names beside them (`look_beside`), until when a file that is moved aside
/// is kept, by the job's own `retention_days` from `now_unix` (RF-R13), and each track's place (`give_places`). What
/// cannot be read is left out, and the document stays. Changed: phase 4 pull request 3, Task 7; PU-14; the library
/// folders plan, Task 4; the review page's answers, task 5.
fn build_review(job: &ReviewJob, shares: &Arc<dyn ShareConnector>, now_unix: u64) -> Built {
    let scanned = match job_scan(&job.context.job_dir, &job.context.record) {
        Ok(scanned) => scanned,
        Err(refusal) => return Built { doc: Err(refusal), fetched: None },
    };
    let read = read_evidence(&job.context, &scanned, shares.as_ref(), now_unix);
    let sheet = sheet_record(job, &scanned, &read);
    let folder = library_folder(job, shares, rip_check(&read), sheet.tmdb.as_ref());
    let inputs = DocInputs {
        tmdb: sheet.tmdb.as_ref(),
        tmdb_missing: sheet.missing.as_deref(),
        folder: folder.as_ref(),
        ..inputs(job, &scanned, &read)
    };
    let mut doc = review_doc::build(&inputs);
    if let Ok(doc) = &mut doc {
        suggest_by_label(job, &scanned, doc);
        look_beside(&inputs, &read.answered, shares, doc);
        if collision_items(doc).next().is_some() {
            doc.aside_until_unix = Some(kept_until(now_unix, job.context.settings.retention_days));
        }
        give_places(&job.context, &scanned, doc);
        doc.stamp = Some(job.stamp.clone());
    }
    Built { doc, fetched: sheet.fetched }
}

/// The folder of the library for the film or show the sheet is built for (LF-R8). For the job's own it is what the last
/// Decide found, the job's folder.json, and the library is not read. Another one of a job held at the gate or filed is
/// looked for now, with its TMDb record `sheet`, so that it and its folder can be answered in one go: once its library
/// root answers (`shares.reach`), with `folders::look`, which waits no longer than the limit of one listing. A share
/// that does not answer, or any other error, gives None: the sheet then has no folder question and Decide asks it.
/// Nor is another one looked for when `rip`, what was found of the job's rip, is not `Kept`: the job cannot be filed
/// again, and its sheet says so (`ReviewDoc.cannot_refile`). Nothing is written.
fn library_folder(
    job: &ReviewJob,
    shares: &Arc<dyn ShareConnector>,
    rip: RipCheck<'_>,
    sheet: Option<&TmdbRecord>,
) -> Option<WorkFolder> {
    let JobContext { record, job_dir, settings, .. } = &job.context;
    let own = record.plan.as_ref().and_then(|plan| plan.identity.tmdb);
    let Some(another) = job.with.identity.filter(|named| Some(*named) != own) else {
        return job_work_folder(&Ctx::from_process(), job_dir);
    };
    let can_move = rip == RipCheck::Kept
        && matches!(record.state, State::NeedsReview { held: Held::DispositionGate } | State::Filed);
    let record = sheet.filter(|record| can_move && record.identity == another)?;
    let root = match another.kind {
        TmdbKind::Movie => &settings.movies_root,
        TmdbKind::Tv => &settings.tv_root,
    };
    let root = configured_root(root.as_deref()).filter(|root| shares.reach(root) == Reach::Reachable)?;
    let ask = Ask {
        root: root.to_string(),
        settings: settings.clone(),
        now: job.now.clone(),
        record: record.clone(),
        answer: None,
        earlier: None,
        remembered: job.folders.clone(),
    };
    look(shares, &ask).ok()?.folder
}

/// The collision items of `doc`.
fn collision_items(doc: &mut ReviewDoc) -> impl Iterator<Item = &mut Item> {
    let items = doc.titles.iter_mut().flat_map(|title| &mut title.items);
    items.filter(|item| item.kind == ItemKind::Collision)
}

/// Gives each collision item of `doc` the file that is at its path and the name of a second one: the first of the
/// copy numbers that is free now, each name by the namer that files it (`path_as_copy`, RF-R12). Only a path under
/// one of `answered`, the library roots that answered for this document, is looked at. One look covers the whole
/// sheet and takes no longer than the limit of one listing (`bounded_listing`), as `library_folder`'s does, however
/// many names it reads: a library that hangs holds the sheet once, and then every item stays as it is. Def: the review
/// page's answers, task 5.
fn look_beside(inputs: &DocInputs<'_>, answered: &[String], shares: &Arc<dyn ShareConnector>, doc: &mut ReviewDoc) {
    let mut asked: Vec<(String, Vec<String>)> = Vec::new();
    for title in &doc.titles {
        for item in title.items.iter().filter(|item| item.kind == ItemKind::Collision) {
            let under = |path: &&String| answered.iter().any(|root| Path::new(path).starts_with(root));
            if let Some(path) = item.path.as_ref().filter(under) {
                let numbers = KEEP_BOTH_COPY..=COPY_LABEL_MAX;
                let names = numbers.map_while(|n| review_doc::path_as_copy(inputs, &title.key, n)).collect();
                asked.push((path.clone(), names));
            }
        }
    }
    let Some(folder) = asked.first().and_then(|(path, _)| Path::new(path).parent()).map(Path::to_path_buf) else {
        return;
    };
    let own = own_files(inputs.record);
    let look = move || {
        let mut found: BTreeMap<String, Beside> = BTreeMap::new();
        for (path, names) in asked {
            let beside = beside(&path, &names, &own);
            found.insert(path, beside);
        }
        Ok(found)
    };
    let Ok(mut found) = bounded_listing(shares, &folder, "the library", look) else { return };
    for item in collision_items(doc) {
        if let Some(beside) = item.path.as_ref().and_then(|path| found.remove(path)) {
            (item.file, item.second_path) = (beside.file, beside.free);
        }
    }
}

/// What `beside` found: the file at a path, and the first free one of the names for a second file.
struct Beside {
    file: Option<FileThere>,
    free: Option<String>,
}

/// What is at `path`, by `symlink_metadata`, and the first of `names` that is free as Decide has it (`free_copy`):
/// nothing is there, or a file of `own`, those that the job itself put in the library. No name when nothing is at
/// `path` any more, since the job then takes that one, when a name cannot be read, and when each is taken.
fn beside(path: &str, names: &[String], own: &[FiledFile]) -> Beside {
    let Ok(there) = fs::symlink_metadata(path) else { return Beside { file: None, free: None } };
    let modified = modified_unix(&there).filter(|_| there.is_file());
    let file = modified.map(|modified_unix| FileThere { bytes: there.len(), modified_unix });
    for name in names {
        let is_free = match fs::symlink_metadata(name) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(true),
            Err(error) => Err(error),
            Ok(_) => is_own(Path::new(name), own),
        };
        match is_free {
            Ok(true) => return Beside { file, free: Some(name.clone()) },
            Ok(false) => {}
            Err(_) => break,
        }
    }
    Beside { file, free: None }
}

/// The modification time in Unix seconds; None when there is none, or one before 1970.
fn modified_unix(meta: &fs::Metadata) -> Option<u64> {
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(since.as_secs())
}

/// Gives each track of `doc` its place in the staged file, counted among the tracks of its kind from 1 (RF-R11), from
/// the job folder alone. The header that was read of the file is held against the scan again (`staged_report`), and
/// only a finished rip whose tracks all matched gives places: else a player told to play the second sound track could
/// play another one. A track that MakeMKV left out of the file has none. Nor has any of a disc that was copied whole.
/// Def: the review page's answers, task 5.
fn give_places(job: &JobContext, scanned: &Disc, doc: &mut ReviewDoc) {
    if job.record.plan.as_ref().is_none_or(|plan| plan.mode == Mode::Copy) {
        return;
    }
    let Some(scan) = read_lossy(&job.job_dir.join("scan.txt")).map(|text| parse(&text)) else { return };
    for title in &mut doc.titles {
        let finished = job.record.titles.iter().any(|ripped| ripped.key == title.key && ripped.verified);
        if !finished || title.tracks.is_empty() {
            continue;
        }
        let report = staged_report(&job.job_dir, &scan, scanned, &title.key, title.scan_title);
        let Some(report) = report.ok().filter(|report| report.tracks_ok) else { continue };
        let Ok(on_disc) = scanned.title(title.scan_title) else { continue };
        let mut counted: BTreeMap<StreamKind, u32> = BTreeMap::new();
        for (stream, _) in &report.pairs {
            let Some(kind) = on_disc.streams.iter().find(|on| on.number == *stream).map(|on| on.kind) else { continue };
            let place = counted.entry(kind).or_default();
            *place += 1;
            if let Some(track) = title.tracks.iter_mut().find(|track| track.stream == *stream) {
                track.place = Some(*place);
            }
        }
    }
}

/// Lists on the sheet what TMDb finds for the disc's volume label (PU-14, ruling B1 of 2026-12-27; PU14-S1, S2), when
/// nothing else names the film or show: the plan has no TMDb ID and no plausible result, the sheet is not built for a
/// picked one, its identity point takes an answer, and `label_to_search` gives a label. TMDb is asked once and nothing
/// is saved, so no plan, decision or replay reads what the label found: only the owner's own pick does anything with
/// it.
fn suggest_by_label(job: &ReviewJob, scanned: &Disc, doc: &mut ReviewDoc) {
    let Some(plan) = job.context.record.plan.as_ref() else { return };
    let named = job.with.identity.is_some() || plan.identity.tmdb.is_some() || !plan.identity.plausible.is_empty();
    let asked = doc.points.iter().any(|point| point.kind == PointKind::Identity && point.answerable);
    let name = plan.evidence.name.as_ref().filter(|_| asked && !named);
    let Some(label) = name.and_then(|name| label_to_search(name, scanned.volume_label.as_deref())) else { return };
    match tmdb_search(job.http.as_ref(), job.token.as_deref(), &label.cleaned) {
        Outcome::Answered { value, .. } => review_doc::add_label_results(doc, &label, Ok(&value)),
        Outcome::Miss { .. } => {}
        Outcome::Pending { reason, .. } => review_doc::add_label_results(doc, &label, Err(reason_text(&reason))),
    }
}

/// The record the sheet is built with (phase 4 design, part 8.2; Z4-31, T43-R14, T43-R22). With neither an identity
/// nor a season in `with`, whether or not it gives a first episode (PU-15), the job's own (`read.tmdb`) and nothing is
/// fetched. Otherwise the identity is `with`'s, else the plan's; with none, the job's own. The season is `with`'s, else
/// the one the sheet finds (`show_block`'s, from a first build with what is in hand); a film has none. The record is
/// the job's lookup book's when the book holds that identity's record and that season, else `held`'s when it does, else
/// it is fetched (`fetch_or_missed`, with `Seasons::Chain` of the season and, when the identity is the plan's show, the
/// plan's seasons, or `Seasons::None` for a film or a show whose season is not known). A fetch that fails gives the
/// reason for sentence 13 and the book's record when it is the identity's.
fn sheet_record(job: &ReviewJob, scanned: &Disc, read: &Read) -> SheetRecord {
    let own = SheetRecord { tmdb: read.tmdb.clone(), missing: None, fetched: None };
    if job.with.identity.is_none() && job.with.season.is_none() {
        return own;
    }
    let plan = job.context.record.plan.as_ref();
    let Some(identity) = job.with.identity.or_else(|| plan.and_then(|plan| plan.identity.tmdb)) else {
        return own;
    };
    let booked = read.tmdb.clone().filter(|record| record.identity == identity);
    let held = job.held.as_ref().filter(|held| held.identity == identity).map(|held| held.record.clone());
    let in_hand = booked.clone().or(held);
    let season = match (identity.kind, job.with.season) {
        (TmdbKind::Movie, _) => None,
        (TmdbKind::Tv, Some(season)) => Some(season),
        (TmdbKind::Tv, None) => {
            let first = DocInputs { tmdb: in_hand.as_ref(), ..inputs(job, scanned, read) };
            review_doc::build(&first).ok().and_then(|doc| doc.show).and_then(|show| show.season)
        }
    };
    let seasons: Vec<u32> = season.into_iter().collect();
    let book_holds = booked.is_some() && {
        let book = job.context.lookups.lock().unwrap_or_else(PoisonError::into_inner);
        let answered = |n: &u32| matches!(book.states.get(&Lookup::Season(*n)), Some(LookupState::Answered { .. }));
        seasons.iter().all(answered)
    };
    if book_holds {
        return SheetRecord { tmdb: booked, missing: None, fetched: None };
    }
    if let Some(held) = job.held.as_ref().filter(|held| held.holds(identity, &seasons)) {
        return SheetRecord { tmdb: Some(held.record.clone()), missing: None, fetched: None };
    }
    // The plan's seasons are the plan's show's: asked only when the sheet is for that show (fix round 1, item 3).
    let plans_show = plan.filter(|plan| plan.identity.tmdb == Some(identity));
    let asked = match season {
        Some(season) => {
            Seasons::Chain { season: Some(season), plan: plans_show.map(plan_seasons).unwrap_or_default() }
        }
        None => Seasons::None,
    };
    match fetch_or_missed(job.http.as_ref(), job.token.as_deref(), identity, asked, &job.today) {
        Ok(fetched) => SheetRecord { tmdb: Some(fetched.record.clone()), missing: None, fetched: Some(fetched) },
        Err(missed) => SheetRecord { tmdb: in_hand, missing: Some(missed.why), fetched: None },
    }
}

/// The job's TMDb record: the lookups' answer, else the job folder's `tmdb-record.json` (`job_record`); None when
/// neither is there. Def: phase 4 pull request 3, Task 4.
fn tmdb_record(job: &JobContext) -> Option<TmdbRecord> {
    let answered = job.lookups.lock().unwrap_or_else(PoisonError::into_inner).answers.record.clone();
    answered.or_else(|| job_record(&job.job_dir))
}

/// The document's inputs: `read`, the request's identity and season, the stored sessions and the job's settings, with
/// the job's own record and no folder (`build_review` gives the sheet's).
fn inputs<'a>(job: &'a ReviewJob, scanned: &'a Disc, read: &'a Read) -> DocInputs<'a> {
    let record: &JobRecord = &job.context.record;
    DocInputs {
        record,
        disc: scanned,
        staged: &read.staged,
        lines: &read.lines,
        unread: &read.unread,
        collisions: &read.collisions,
        nothing_at: &read.nothing_at,
        all: job.all,
        rip: rip_check(read),
        search: read.search.as_ref(),
        with: job.with.clone(),
        tmdb: read.tmdb.as_ref(),
        tmdb_missing: None,
        folder: None,
        sessions: &job.sessions,
        session_order: &job.session_order,
        settings: &job.context.settings,
    }
}

/// What `read` found of the job's rip; `Kept` for a held job.
fn rip_check(read: &Read) -> RipCheck<'_> {
    match read.retention_ended {
        Some(until) => RipCheck::Gone { kept_until_unix: Some(until) },
        None => read.rip.as_ref().map_or(RipCheck::Kept, RipState::check),
    }
}

/// Every subtitle stream the decision of a title lists, kept or dropped: the streams that can be subtitle items.
fn subtitle_streams(record: &JobRecord) -> Vec<(String, u32)> {
    let mut streams = Vec::new();
    for title in &record.titles {
        let Some(decision) = &title.decision else { continue };
        let kept = decision.subtitles.kept.iter().map(|track| track.stream);
        let dropped = decision.subtitles.dropped.iter().map(|(stream, _)| *stream);
        streams.extend(kept.chain(dropped).map(|stream| (title.key.clone(), stream)));
    }
    streams
}

/// What only the engine can read for the document: with the staging root answering, each title's staged file (the
/// one `.mkv` of `<staging_root>\<job id>\rip\<key>\`, as `Step::staged_file` finds it, shown as its path) and the
/// lines of each subtitle stream step 10 read (`lines_of`); with it not answering, no path and no line, and every
/// subtitle stream `the staging share did not answer: <why>`. Then the colliding files (`collision_files`). For a
/// Filed job, last, whether it can be filed again (ruling T33-R13): past its retention at `now_unix`
/// (`retention_ended`), the day it ended, as `refinalise` refuses it then, with no further read (ruling T33-E15);
/// otherwise what `rip_state` finds of its rip. A rip deleted early is `rip_state`'s answer from the record, before the
/// retention is looked at (T35-R24). A held job's stays `RipCheck::Kept`. A job held after its copy gets only the
/// saved search, the job's TMDb record and each title's file to play in the copy (`clips_to_play`; none on a DVD),
/// and no share is read: it has no staged file, no reading and no collision yet (T36-R19). With the stored sessions
/// the request carries (`ReviewJob`) and the record `sheet_record` gives, that is all a show's sheet after the copy
/// needs (T44-R16 to R18). Changed: phase 4 pull request 4, Task 8 (the record named).
fn read_evidence(job: &JobContext, scanned: &Disc, shares: &dyn ShareConnector, now_unix: u64) -> Read {
    let mut read = Read { search: job_search(&job.job_dir), tmdb: tmdb_record(job), ..Read::default() };
    let staging = configured_root(job.settings.staging_root.as_deref());
    if job.record.state == (State::NeedsReview { held: Held::AfterCopy }) {
        if let Some(root) = staging.filter(|_| !scanned.is_dvd) {
            read.staged = clips_to_play(&job.record, scanned, &copy_dir(root, &job.record.id), &job.job_dir);
        }
        return read;
    }
    let mut tuning = TuningShare::new(job, shares);
    match staging.map(|root| (root, shares.reach(root))) {
        Some((_, Reach::Unreachable(why))) => {
            for at in subtitle_streams(&job.record) {
                read.unread.insert(at, format!("the staging share did not answer: {why}"));
            }
        }
        reached => {
            let root = reached.map(|(root, _)| root);
            let plan = job.record.plan.as_ref();
            for title in &job.record.titles {
                if let Some(root) = root.filter(|_| has_staged_file(plan, title)) {
                    // The title's staging folder: `extract/<key>` for a title extracted from the copy (T36-R18).
                    let dir = staged_dir_of(root, &job.record.id, plan, title);
                    if let Ok([file]) = mkv_files(&dir).as_deref() {
                        read.staged.insert(title.key.clone(), file.display().to_string());
                    }
                }
                let seconds = scanned.title(title.scan_title).ok().and_then(|t| t.seconds).map_or(0.0, f64::from);
                lines_of(job, &title.key, seconds, &mut tuning, &mut read);
            }
        }
    }
    collision_files(job, shares, &mut read);
    if job.record.state == State::Filed {
        // A rip deleted early is given its own day from the record, even once the retention has ended (T35-R24).
        if job.record.rip_deleted_unix.is_none() {
            read.retention_ended = retention_ended(&job.record, job.settings.retention_days, now_unix);
        }
        if read.retention_ended.is_none() {
            read.rip = Some(rip_state(job, &[], shares, now_unix));
        }
    }
    read
}

/// The file each title of a job held after its copy names to play (spec 6.3, T36-R19): of the stream files of the
/// title's segments, as the disc's scan lists them, the largest by the job folder's `files.json` (the disc's listing,
/// whose sizes the copy keeps, F7), as `<copy>\BDMV\STREAM\<clip>.m2ts`. Of two of the same size the first segment's
/// is taken. A title none of whose clips `files.json` lists, a title the scan lacks, and every title when the file
/// cannot be read, have none. Nothing on a share is read. Def: phase 3 pull request 6, Task 9.
fn clips_to_play(record: &JobRecord, scanned: &Disc, copy: &Path, job_dir: &Path) -> BTreeMap<String, String> {
    let listed: Vec<FilesEntry> = fs::read(job_dir.join("files.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let size_of = |clip: &str| listed.iter().find(|entry| entry.path == format!("BDMV/STREAM/{clip}")).map(|e| e.size);
    let mut paths = BTreeMap::new();
    for title in &record.titles {
        let Ok(scanned_title) = scanned.title(title.scan_title) else { continue };
        let mut largest: Option<(String, i64)> = None;
        for segment in &scanned_title.segments {
            let clip = format!("{segment:05}.m2ts");
            let Some(size) = size_of(&clip) else { continue };
            if largest.as_ref().is_none_or(|(_, most)| size > *most) {
                largest = Some((clip, size));
            }
        }
        if let Some((clip, _)) = largest {
            let path = copy.join("BDMV").join("STREAM").join(clip);
            paths.insert(title.key.clone(), path.display().to_string());
        }
    }
    paths
}

/// The tuning root of a job's own settings, asked once (phase 3 design, part 6.2: a job's dataset copy holds the
/// reading once the staged copy is gone).
struct TuningShare<'a> {
    root: Option<&'a str>,
    shares: &'a dyn ShareConnector,
    reach: Option<Reach>,
}

impl<'a> TuningShare<'a> {
    fn new(job: &'a JobContext, shares: &'a dyn ShareConnector) -> TuningShare<'a> {
        TuningShare { root: configured_root(job.settings.tuning_root.as_deref()), shares, reach: None }
    }

    /// `<tuning_root>\dataset\<job id>\<key>\subs-ocr\` when the root answers and it is a folder; Err with why the
    /// root did not answer.
    fn reading(&mut self, job: &JobContext, key: &str) -> Result<Option<PathBuf>, String> {
        let Some(root) = self.root else { return Ok(None) };
        let shares = self.shares;
        match self.reach.get_or_insert_with(|| shares.reach(root)) {
            Reach::Unreachable(why) => Err(why.clone()),
            Reach::Reachable => {
                let dir = Path::new(root).join(DATASET).join(&job.record.id).join(key).join(READING);
                Ok(Some(dir).filter(|dir| dir.is_dir()))
            }
        }
    }
}

/// The lines of the title `key` (phase 3 design, part 6.2; ruling T32-R5): the reading of `staged_text`, else the
/// dataset copy's; `subtitle_lines` over the job folder's `<key>` with the title's length `seconds`, each stream's
/// lines under (key, stream), and each stream the job folder's `subs-ocr/summary.json` records as not read
/// (`read_unread`) with that reason as `unread`. A title step 10 never read (no reading in either place) gets nothing;
/// a tuning share that does not answer, for a job whose dataset copy landed, gives each of the title's subtitle streams
/// `the tuning share did not answer: <why>`; a reading or job folder file that cannot be read gives each of them
/// `the subtitle reading could not be read: <error>`, whose error names the file and never holds the reading's text
/// (`subtitle_lines`).
fn lines_of(job: &JobContext, key: &str, seconds: f64, tuning: &mut TuningShare<'_>, read: &mut Read) {
    let streams: Vec<(String, u32)> = subtitle_streams(&job.record).into_iter().filter(|(at, _)| at == key).collect();
    let all_unread = |read: &mut Read, why: String| {
        for at in &streams {
            read.unread.entry(at.clone()).or_insert_with(|| why.clone());
        }
    };
    let text = match staged_text(job, key) {
        Some(text) => text,
        None => match tuning.reading(job, key) {
            Ok(Some(text)) => text,
            Ok(None) => return,
            Err(why) => {
                if job.record.tuning_copy == Some(TuningCopy::Done) {
                    all_unread(read, format!("the tuning share did not answer: {why}"));
                }
                return;
            }
        },
    };
    // No engine profile is named eng-only.mmcp.xml, so `scan_streams`' selection is Selection::All, as the decision's.
    match title_reading(&Ctx::from_process(), &job.job_dir, key, &text, seconds) {
        Ok((lines, skipped)) => {
            for (stream, shown) in lines {
                read.lines.insert((key.to_string(), stream), shown);
            }
            for (stream, why) in skipped {
                read.unread.insert((key.to_string(), stream), why);
            }
        }
        Err(error) => all_unread(read, format!("the subtitle reading could not be read: {error}")),
    }
}

/// The file at each of `record.collisions` and the paths with nothing at them (phase 3 design, parts 6.2, 6.7): under
/// the library root of the job's own settings (`movies_root` or `tv_root`) that holds it, once that root answers, a
/// path that is a file (or a link to one) gives `<bytes> bytes, <YYYY-MM-DD>` of its size and modification day (UTC),
/// and a path that `fs::symlink_metadata` says is not found goes in the set (a folder the share would not open has
/// opened since, and the title files there). A path that holds a folder or a link to anything else, is under no
/// configured root or under a root that does not answer, or whose read fails any other way is in neither. The roots
/// that answered are `read.answered`. Runs on the review worker's thread, never the owner's.
fn collision_files(job: &JobContext, shares: &dyn ShareConnector, read: &mut Read) {
    let roots: Vec<&str> =
        [&job.settings.movies_root, &job.settings.tv_root].into_iter().filter_map(|root| configured_root(root.as_deref())).collect();
    let mut answered: BTreeMap<&str, bool> = BTreeMap::new();
    for path in &job.record.collisions {
        let Some(root) = roots.iter().copied().find(|root| Path::new(path).starts_with(root)) else { continue };
        if !*answered.entry(root).or_insert_with(|| shares.reach(root) == Reach::Reachable) {
            continue;
        }
        // `symlink_metadata` first: a link is something at the path even when its target is gone.
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => {
                read.nothing_at.insert(path.clone());
                continue;
            }
            Err(_) => continue,
            Ok(_) => {}
        }
        let meta = match fs::metadata(path) {
            Ok(meta) if meta.is_file() => meta,
            _ => continue,
        };
        let (year, month, day) = civil_date(modified_unix(&meta).unwrap_or(0));
        read.collisions.insert(path.clone(), format!("{} bytes, {year:04}-{month:02}-{day:02}", meta.len()));
    }
    read.answered = answered.into_iter().filter(|(_, answers)| *answers).map(|(root, _)| root.to_string()).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_clients::{record_url, LookupBook, OfflineTransport, RecordedTransport};
    use lazymkv_core::decision::{decide, DecisionInputs};
    use lazymkv_core::folders::{FolderHow, FoundFolder, WORK_FOLDER_FORMAT};
    use lazymkv_core::lookup::tmdb::TmdbIdentity;
    use lazymkv_core::lookup::Kind;
    use lazymkv_core::plan::movie::LibraryFacts;
    use lazymkv_core::plan::{plan, PlanInputs, PlannedRole};
    use lazymkv_core::profile::JOB_PROFILE_FILE;
    use lazymkv_core::record::{TitleRecord, JOB_FORMAT};
    use lazymkv_core::testsupport::{scan_text, Scratch, ScratchExt};
    use lazymkv_core::tracks::audio::AudioFacts;
    use lazymkv_core::tracks::subtitle::SubtitleFacts;
    use lazymkv_platform::fakes::FakeShares;
    use std::sync::Mutex;

    const ID: &str = "0000000000000000000000000000000a-1";
    const STAGING: &str = "S:/made-up-staging";

    fn title(key: &str, scan_title: u32) -> TitleRecord {
        TitleRecord {
            key: key.to_string(), scan_title, rip_index: None, attempts: 0, verified: false, verify_failures: 0,
            read_errors: vec![], rip_reviews: vec![], decision: None, filed: None, in_library: None,
            rip_started_ms: None, copy_index: Some(scan_title), read_failures: 0, left_out: None,
        }
    }

    /// A job held after its copy, with titles 2 and 4, whose folder is `job_dir`.
    fn context(job_dir: &Path) -> JobContext {
        let record = JobRecord {
            format: JOB_FORMAT.to_string(), id: ID.to_string(), fingerprint: "0".repeat(31) + "A", disc_id: None,
            drive: "tok0".to_string(), created_unix: 1, updated_unix: 1,
            state: State::NeedsReview { held: Held::AfterCopy }, message: None, rip_again: false,
            profile: JOB_PROFILE_FILE.to_string(), plan: None,
            titles: vec![title("t02-00802", 2), title("t04-00804", 4)], filed_unix: None, collisions: vec![],
            notes: vec![], tuning_copy: None, rip_deleted_unix: None, copy_read_failures: 0,
            titles_read: 0, unread: false,
        };
        let settings = Settings { staging_root: Some(STAGING.to_string()), ..Settings::default() };
        JobContext {
            record, job_dir: job_dir.to_path_buf(), settings, drive_root: None,
            lookups: Arc::new(Mutex::new(LookupBook::default())), generation: 0,
        }
    }

    /// A scan of title 2 (three clips) and title 4 (one clip): a Blu-ray's, or with `dvd` a DVD's, whose titles name no
    /// playlist.
    fn scanned(dvd: bool) -> Disc {
        let (kind, first, second) =
            if dvd { ("DVD disc", "", "") } else { ("Blu-ray disc", "00802.mpls", "00804.mpls") };
        let source = |name: &'static str| if dvd { (2, "Made Up") } else { (16, name) };
        let text = scan_text(
            &[(1, kind)],
            &[
                (2, &[(9, "1:40:00"), source(first), (26, "5,7,9")], &[]),
                (4, &[(9, "0:20:00"), source(second), (26, "11")], &[]),
            ],
        );
        let typed = lazymkv_core::disc::disc(&parse(&text)).unwrap();
        assert_eq!(typed.is_dvd, dvd);
        typed
    }

    /// Spec 6.3, T36-R19: at a hold after the copy the path to play of each title is the largest stream file of its
    /// segments in the copy, sized from the job folder's `files.json`, with no share read (the staging share does not
    /// answer here). Title 4's one clip is not in `files.json`, so it has no path, and a DVD title has none.
    #[test]
    fn the_path_to_play_is_the_largest_clip_of_the_titles_segments() {
        let s = Scratch::new("copy-hold-clips");
        let files = r#"[{"path": "BDMV/STREAM/00005.m2ts", "size": 100},
            {"path": "BDMV/STREAM/00007.m2ts", "size": 300}, {"path": "BDMV/STREAM/00009.m2ts", "size": 200},
            {"path": "BDMV/PLAYLIST/00011.m2ts", "size": 900}]"#;
        s.write("files.json", files);
        let job = context(&s.0);
        let shares = FakeShares::new();
        shares.set_reach(STAGING, Reach::Unreachable("made-up cable out".to_string()));
        let read = read_evidence(&job, &scanned(false), &shares, 1);
        let largest = copy_dir(STAGING, ID).join("BDMV").join("STREAM").join("00007.m2ts");
        let expected = BTreeMap::from([("t02-00802".to_string(), largest.display().to_string())]);
        assert_eq!(read.staged, expected);
        assert!(read.unread.is_empty() && read.lines.is_empty(), "nothing is read at a hold after the copy");
        let dvd = read_evidence(&job, &scanned(true), &shares, 1);
        assert!(dvd.staged.is_empty(), "{:?}", dvd.staged);
    }

    /// PU-15: a sheet asked for with a first episode alone is built with the job's own record, as one asked for with
    /// nothing is; one asked for with a season asks TMDb.
    #[test]
    fn a_sheet_asked_with_a_first_episode_alone_fetches_nothing() {
        let show = TmdbIdentity { kind: TmdbKind::Tv, id: 900401 };
        let disc = scanned(false);
        let mut planned = plan(&PlanInputs {
            disc: &disc, fingerprint: None, disc_id: None, lookups: Default::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &Default::default(),
            settings: &Settings::default(),
        })
        .unwrap();
        planned.kind = Kind::Tv;
        planned.identity.tmdb = Some(show);
        let mut context = context(Path::new("made-up-job"));
        context.record.plan = Some(planned);
        let http = Arc::new(RecordedTransport::new());
        let mut job = ReviewJob {
            context, with: ReviewWith::default(), all: false, sessions: vec![], session_order: vec![], folders: vec![],
            now: Settings::default(), held: None, http: Arc::clone(&http) as Arc<dyn HttpTransport>, token: Some("t0k".to_string()),
            today: "2026-12-28".to_string(), stamp: String::new(),
        };
        for first in [None, Some(9)] {
            job.with.first = first;
            let sheet = sheet_record(&job, &disc, &Read::default());
            assert!(sheet.tmdb.is_none() && sheet.missing.is_none() && sheet.fetched.is_none(), "{first:?}");
            assert!(http.requests().is_empty(), "{first:?}: {:?}", http.requests());
        }
        job.with.season = Some(1);
        assert!(sheet_record(&job, &disc, &Read::default()).missing.is_some());
        assert_eq!(http.requests()[0].0, record_url(show));
    }

    /// TMDb's record of "Synthetic Movie" (2001) with the ID 900001, as a film or a show.
    fn synthetic(kind: TmdbKind) -> TmdbRecord {
        TmdbRecord {
            identity: TmdbIdentity { kind, id: 900001 },
            title: "Synthetic Movie".to_string(),
            original_title: "Synthetic Movie".to_string(),
            year: Some(2001),
            original_language: None,
            runtime: None,
            imdb_id: None,
            tvdb_id: None,
            seasons: vec![],
        }
    }

    /// LF-R8: another film or show than the job's own is looked for under the root of its own kind, with the marks of
    /// what is remembered, and only for a job whose answers can move it. The job's own is what its folder.json says.
    #[test]
    fn the_folder_of_another_film_or_show_is_looked_for() {
        let s = Scratch::new("review-library-folder");
        let root = |name: &str| s.0.join(name).to_str().unwrap().to_string();
        let (films, shows) = (root("films"), root("shows"));
        fs::create_dir_all(Path::new(&films).join("Synthetic Movie (2001)")).unwrap();
        fs::create_dir_all(Path::new(&shows).join("Synthetic Movie")).unwrap();
        let mut context = context(&s.0);
        context.settings.movies_root = Some(films.clone());
        context.settings.tv_root = Some(shows.clone());
        context.record.state = State::NeedsReview { held: Held::DispositionGate };
        let mut job = ReviewJob {
            context,
            with: ReviewWith::default(),
            all: false,
            sessions: vec![],
            session_order: vec![],
            folders: vec![StoredFolder {
                kind: TmdbKind::Movie,
                tmdb_id: 900002,
                title: "Another Synthetic Movie".to_string(),
                root: films.clone(),
                folder: Some("Synthetic Movie (2001)".to_string()),
                how: FolderHow::Answer,
                job: "abc-1".to_string(),
                time_unix: 7,
            }],
            now: Settings::default(),
            held: None,
            http: Arc::new(OfflineTransport),
            token: None,
            today: "2026-12-27".to_string(),
            stamp: String::new(),
        };
        let fake = Arc::new(FakeShares::new());
        let shares: Arc<dyn ShareConnector> = Arc::clone(&fake) as _;
        let own = WorkFolder {
            format: WORK_FOLDER_FORMAT.to_string(),
            identity: TmdbIdentity { kind: TmdbKind::Movie, id: 900003 },
            using: None,
            how: None,
            found: vec![],
            gone: None,
            open: false,
            seasons: BTreeMap::new(),
        };
        s.write("folder.json", &serde_json::to_string(&own).unwrap());
        let kept = RipCheck::Kept;
        assert_eq!(library_folder(&job, &shares, kept, Some(&synthetic(TmdbKind::Movie))), Some(own));
        assert_eq!((fake.reaches(&films), fake.listings(&films)), (0, 0), "its own needs no share");

        let found = |job: &ReviewJob, kind| {
            library_folder(job, &shares, kept, Some(&synthetic(kind))).map(|look| look.found)
        };
        let named = |name: &str, used_for: Option<&str>| {
            Some(vec![FoundFolder { name: name.to_string(), used_for: used_for.map(str::to_string) }])
        };
        job.with.identity = Some(synthetic(TmdbKind::Movie).identity);
        let marked = named("Synthetic Movie (2001)", Some("Another Synthetic Movie"));
        assert_eq!(found(&job, TmdbKind::Movie), marked);
        assert_eq!(found(&job, TmdbKind::Tv), None, "the record in hand is another one's");
        job.with.identity = Some(synthetic(TmdbKind::Tv).identity);
        assert_eq!(found(&job, TmdbKind::Tv), named("Synthetic Movie", None));
        assert_eq!((fake.listings(&films), fake.listings(&shows)), (1, 1));

        fake.set_reach(&shows, Reach::Unreachable("made-up cable out".to_string()));
        assert_eq!(found(&job, TmdbKind::Tv), None);
        fake.set_reach(&shows, Reach::Reachable);
        // A filed job whose rip is gone, or cannot be asked about, cannot be filed again, and its sheet says so.
        job.context.record.state = State::Filed;
        let cannot = [
            RipCheck::Gone { kept_until_unix: Some(7) },
            RipCheck::DeletedEarly { on_unix: 7 },
            RipCheck::Unanswered("made-up cable out"),
        ];
        for rip in cannot {
            assert_eq!(library_folder(&job, &shares, rip, Some(&synthetic(TmdbKind::Tv))), None, "{rip:?}");
        }
        assert_eq!(fake.listings(&shows), 1);
        assert_eq!(found(&job, TmdbKind::Tv), named("Synthetic Movie", None));
        job.context.record.state = State::NeedsReview { held: Held::AfterCopy };
        assert_eq!(found(&job, TmdbKind::Tv), None);
        assert_eq!(fake.listings(&shows), 2, "nothing more was listed");
    }

    const MOVIE: &str = "Seven Quiet Kettles";
    const NOW: u64 = 1_800_000_000;
    const DAY: u64 = 86_400;

    /// The scan text of a Blu-ray with one movie, title 2: a picture, two English sound tracks and three subtitle
    /// tracks, the last a French one.
    fn movie_scan() -> String {
        let picture: &[(u32, &str)] =
            &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, "Mpeg4 AVC High@L4.1"), (19, "1920x1080")];
        let sound: &[(u32, &str)] =
            &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "6")];
        let words = |language: &'static str| {
            [(1, "Subtitles"), (3, language), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")]
        };
        let (english, french) = (words("eng"), words("fra"));
        let streams: &[(u32, &[(u32, &str)])] =
            &[(0, picture), (1, sound), (2, sound), (3, &english), (4, &english), (5, &french)];
        let attrs: &[(u32, &str)] =
            &[(8, "20"), (9, "1:40:00"), (11, "30000000000"), (16, "00802.mpls"), (26, "5,7,9")];
        scan_text(&[(1, "Blu-ray disc")], &[(2, attrs, streams)])
    }

    /// The header of a staged file with `tracks`, each its kind and its language.
    fn staged_header(tracks: &[(&str, &str)]) -> String {
        let track = |(id, (kind, language)): (usize, &(&str, &str))| {
            let codec = match *kind {
                "video" => "AVC/H.264/MPEG-4p10",
                "audio" => "AC-3",
                _ => "HDMV PGS",
            };
            let mut properties = serde_json::json!({ "language": language });
            if *kind == "audio" {
                properties["audio_channels"] = serde_json::json!(6);
            }
            serde_json::json!({ "id": id, "type": kind, "codec": codec, "properties": properties })
        };
        let tracks: Vec<serde_json::Value> = tracks.iter().enumerate().map(track).collect();
        serde_json::json!({ "tracks": tracks }).to_string()
    }

    /// A job held for a file at its movie's path in `<s>/library`, whose job folder is `s`, and that path.
    fn held_for_a_file(s: &Scratch) -> (ReviewJob, String) {
        s.write("scan.txt", &movie_scan());
        let disc = lazymkv_core::disc::disc(&parse(&movie_scan())).unwrap();
        let film = TmdbRecord { title: MOVIE.to_string(), ..synthetic(TmdbKind::Movie) };
        let mut context = context(&s.0);
        context.settings.movies_root = Some(s.0.join("library").to_str().unwrap().to_string());
        context.settings.retention_days = 21;
        let mut planned = plan(&PlanInputs {
            disc: &disc, fingerprint: None, disc_id: None, lookups: Default::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &Default::default(), settings: &context.settings,
        })
        .unwrap();
        (planned.mode, planned.kind, planned.identity.tmdb) = (Mode::Direct, Kind::Movie, Some(film.identity));
        assert_eq!(planned.titles.len(), 1);
        planned.titles[0].role = PlannedRole::Feature { edition: None, theatrical: true };
        let library = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let decision = decide(&DecisionInputs {
            plan: &planned, disc: &disc, planned: &planned.titles[0], title: disc.title(2).unwrap(),
            audio: AudioFacts::default(), subtitles: SubtitleFacts::default(), record: Some(&film),
            library: &library, rip_reviews: vec![], read_errors: vec![], overrides: None,
            remembered_differs: false, missing: vec![], folder: None, settings: &context.settings,
        })
        .unwrap();
        let path = decision.path.clone().unwrap().path;
        let mut ripped = title(&planned.titles[0].key, 2);
        (ripped.rip_index, ripped.copy_index, ripped.verified, ripped.decision) = (Some(0), None, true, Some(decision));
        context.record.state = State::NeedsReview { held: Held::DispositionGate };
        context.record.titles = vec![ripped];
        context.record.collisions = vec![path.clone()];
        context.record.plan = Some(planned);
        context.lookups.lock().unwrap().answers.record = Some(film);
        fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
        fs::write(&path, b"12345").unwrap();
        let job = ReviewJob {
            context, with: ReviewWith::default(), all: false, sessions: vec![], session_order: vec![],
            folders: vec![], now: Settings::default(), held: None, http: Arc::new(OfflineTransport), token: None,
            today: "2027-01-15".to_string(), stamp: String::new(),
        };
        (job, path)
    }

    /// `path`, a movie file's, with the copy number `n`, as the default style names it.
    fn numbered(path: &str, n: u32) -> String {
        format!("{} {n}.mkv", path.strip_suffix(".mkv").unwrap())
    }

    /// The document of `job` and its one collision item.
    fn collision_of(job: &ReviewJob, shares: &Arc<dyn ShareConnector>) -> (ReviewDoc, Item) {
        let doc = build_review(job, shares, NOW).doc.unwrap();
        let items: Vec<Item> = doc.titles.iter().flat_map(|title| &title.items).cloned().collect();
        let item = items.into_iter().find(|item| item.kind == ItemKind::Collision).expect("a collision item");
        (doc, item)
    }

    /// RF-R12, RF-R13: a sheet with a file at the movie's path has the file there, the name of a second one with the
    /// first number that is free, and until when a file moved aside now is kept.
    #[test]
    fn the_first_free_number_is_taken() {
        let s = Scratch::new("review-second-file");
        let (mut job, path) = held_for_a_file(&s);
        let fake = Arc::new(FakeShares::new());
        let shares: Arc<dyn ShareConnector> = Arc::clone(&fake) as _;
        let second = |job: &ReviewJob| collision_of(job, &shares).1.second_path;
        let folder = Path::new(&path).parent().unwrap().to_str().unwrap().to_string();
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        let modified_unix = modified.duration_since(UNIX_EPOCH).unwrap().as_secs();

        let (doc, item) = collision_of(&job, &shares);
        assert_eq!(item.path.as_ref(), Some(&path));
        assert_eq!(item.file, Some(FileThere { bytes: 5, modified_unix }));
        assert_eq!(item.second_path, Some(numbered(&path, 2)));
        assert_eq!(doc.aside_until_unix, Some(NOW + 21 * DAY));
        assert_eq!(fake.listings(&folder), 1, "one bounded look");

        fs::write(numbered(&path, 2), b"another").unwrap();
        assert_eq!(second(&job), Some(numbered(&path, 3)));
        // A file that the job itself put there counts as free, as it does for Decide.
        job.context.record.titles[0].in_library = Some(FiledFile {
            path: numbered(&path, 2),
            size: 7,
            mtime_unix: fs::metadata(numbered(&path, 2)).unwrap().modified().unwrap()
                .duration_since(UNIX_EPOCH).unwrap().as_secs(),
        });
        assert_eq!(second(&job), Some(numbered(&path, 2)));
        job.context.record.titles[0].in_library = None;
        // A folder is something at a name too.
        fs::create_dir_all(numbered(&path, 3)).unwrap();
        assert_eq!(second(&job), Some(numbered(&path, 4)));
        for n in 4..COPY_LABEL_MAX {
            fs::write(numbered(&path, n), b"another").unwrap();
        }
        assert_eq!(second(&job), Some(numbered(&path, COPY_LABEL_MAX)));
        fs::write(numbered(&path, COPY_LABEL_MAX), b"another").unwrap();
        assert_eq!(second(&job), None, "no number is left");

        // What is at the path is no file.
        fs::remove_file(numbered(&path, 2)).unwrap();
        fs::remove_file(&path).unwrap();
        fs::create_dir_all(&path).unwrap();
        let (_, item) = collision_of(&job, &shares);
        assert_eq!((item.file, item.second_path), (None, Some(numbered(&path, 2))));
        // Nothing is there any more: no collision item, so no day either.
        fs::remove_dir_all(&path).unwrap();
        let doc = build_review(&job, &shares, NOW).doc.unwrap();
        assert!(doc.titles.iter().flat_map(|title| &title.items).all(|item| item.kind != ItemKind::Collision));
        assert_eq!(doc.aside_until_unix, None);
    }

    /// RF-R12: with a library that does not answer, or that answers and then hangs, the sheet is there without a name
    /// and without the file. The day needs no share.
    #[test]
    fn a_library_that_does_not_answer_gives_no_name() {
        let s = Scratch::new("review-silent-library");
        let (job, path) = held_for_a_file(&s);
        let library = job.context.settings.movies_root.clone().unwrap();
        let folder = Path::new(&path).parent().unwrap().to_str().unwrap().to_string();
        let fake = Arc::new(FakeShares::new());
        // Long enough for a library that answers, also on a busy computer.
        let limit = std::time::Duration::from_secs(1);
        let shares: Arc<dyn ShareConnector> = Arc::new(lazymkv_platform::Bounded::new(Arc::clone(&fake) as _, limit));
        let nothing = |shares: &Arc<dyn ShareConnector>| {
            let (doc, item) = collision_of(&job, shares);
            assert_eq!((item.file, item.second_path), (None, None));
            assert_eq!(doc.aside_until_unix, Some(NOW + 21 * DAY));
        };

        fake.set_reach(&library, Reach::Unreachable("made-up cable out".to_string()));
        nothing(&shares);
        assert_eq!(fake.listings(&folder), 0, "a library that does not answer is not looked at");
        fake.set_reach(&library, Reach::Reachable);
        let gate = fake.stall_listings(&library);
        nothing(&shares);
        gate.release();
        assert_eq!(fake.listings(&folder), 1, "the sheet waits once");
        assert_eq!(collision_of(&job, &shares).1.second_path, Some(numbered(&path, 2)));
    }

    /// RF-R11: a track's place is among the tracks of its kind in the staged file, from 1, and only of a finished rip
    /// that holds what the scan said. A track that MakeMKV left out of the file has none.
    #[test]
    fn a_track_has_its_place_only_when_all_matched() {
        let s = Scratch::new("review-places");
        let (mut job, _) = held_for_a_file(&s);
        let key = job.context.record.titles[0].key.clone();
        let shares: Arc<dyn ShareConnector> = Arc::new(FakeShares::new());
        let places = |job: &ReviewJob| -> Vec<(u32, Option<u32>)> {
            let doc = build_review(job, &shares, NOW).doc.unwrap();
            doc.titles[0].tracks.iter().map(|track| (track.stream, track.place)).collect()
        };
        let none = vec![(1, None), (2, None), (3, None), (4, None), (5, None)];
        assert_eq!(places(&job), none, "no header was read");

        let whole = [
            ("video", "eng"), ("audio", "eng"), ("audio", "eng"),
            ("subtitles", "eng"), ("subtitles", "eng"), ("subtitles", "fra"),
        ];
        let header = format!("{key}/mkvmerge.json");
        s.write(&header, &staged_header(&whole));
        let all = vec![(1, Some(1)), (2, Some(2)), (3, Some(1)), (4, Some(2)), (5, Some(3))];
        assert_eq!(places(&job), all);

        // MakeMKV removed the empty subtitle track 4 and says so in the log.
        let removed = "Forced subtitles track #4 turned out to be empty and was removed from output file";
        let line = format!(
            "MSG:4047,16,3,\"AV sync issue in stream 4 at 0:00:00 : {removed}\",\"AV sync issue in stream %1 at %2 : \
             %3\",\"4\",\"0:00:00\",\"{removed}\"\n"
        );
        let mut left = whole.to_vec();
        left.remove(4);
        s.write(&header, &staged_header(&left));
        assert_eq!(places(&job), none, "a track is missing, and nothing says why");
        s.write(&format!("{key}/rip.txt"), &line);
        assert_eq!(places(&job), [(1, Some(1)), (2, Some(2)), (3, Some(1)), (4, None), (5, Some(2))]);
        fs::remove_file(s.0.join(format!("{key}/rip.txt"))).unwrap();

        // One track is another one than the scan said.
        let mut other = whole;
        other[5] = ("subtitles", "spa");
        s.write(&header, &staged_header(&other));
        assert_eq!(places(&job), none);

        // A rip that is not finished, and a disc that was copied whole.
        s.write(&header, &staged_header(&whole));
        job.context.record.titles[0].verified = false;
        assert_eq!(places(&job), none);
        job.context.record.titles[0].verified = true;
        assert_eq!(places(&job), all);
        job.context.record.plan.as_mut().unwrap().mode = Mode::Copy;
        assert_eq!(places(&job), none);
    }
}
