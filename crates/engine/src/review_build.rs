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

use lazymkv_core::disc::Disc;
use lazymkv_core::folders::WorkFolder;
use lazymkv_core::job::{Held, State};
use lazymkv_clients::{reason_text, tmdb_search, HttpTransport, Lookup, LookupState, Outcome, Seasons};
use lazymkv_core::lookup::name::label_to_search;
use lazymkv_core::lookup::tmdb::{TmdbKind, TmdbRecord, TmdbSearch};
use lazymkv_core::lookup::stale::civil_date;
use lazymkv_core::plan::season::plan_seasons;
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::record::{JobRecord, TuningCopy};
use lazymkv_core::recording::files::FilesEntry;
use lazymkv_core::refusal::Refusal;
use lazymkv_core::review_doc::{self, DocInputs, PointKind, ReviewDoc, ReviewWith, RipCheck};
use lazymkv_core::settings::{configured_root, Settings};
use lazymkv_core::subtitle::text::READING;
use lazymkv_dev::cmd::sheet::{job_record, job_scan, job_search, job_work_folder, title_reading};
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::{Reach, ShareConnector};

use crate::file_phase::staged_text;
use crate::folders::{look, Ask};
use crate::identity::{fetch_or_missed, Fetched};
use crate::owner::{panic_text, JobContext};
use crate::refile::{retention_ended, rip_state, RipState};
use crate::steps::{copy_dir, has_staged_file, mkv_files, staged_dir_of};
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
/// (`suggest_by_label`), which can take up to the request's 10 s. Changed: phase 4 pull request 3, Task 7; PU-14; the
/// library folders plan, Task 4.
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
    (read.collisions, read.nothing_at) = collision_files(job, shares);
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
/// configured root or under a root that does not answer, or whose read fails any other way is in neither. Runs on the
/// review worker's thread, never the owner's.
fn collision_files(job: &JobContext, shares: &dyn ShareConnector) -> (BTreeMap<String, String>, BTreeSet<String>) {
    let roots: Vec<&str> =
        [&job.settings.movies_root, &job.settings.tv_root].into_iter().filter_map(|root| configured_root(root.as_deref())).collect();
    let mut answered: BTreeMap<&str, bool> = BTreeMap::new();
    let mut files = BTreeMap::new();
    let mut nothing_at = BTreeSet::new();
    for path in &job.record.collisions {
        let Some(root) = roots.iter().copied().find(|root| Path::new(path).starts_with(root)) else { continue };
        if !*answered.entry(root).or_insert_with(|| shares.reach(root) == Reach::Reachable) {
            continue;
        }
        // `symlink_metadata` first: a link is something at the path even when its target is gone.
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => {
                nothing_at.insert(path.clone());
                continue;
            }
            Err(_) => continue,
            Ok(_) => {}
        }
        let meta = match fs::metadata(path) {
            Ok(meta) if meta.is_file() => meta,
            _ => continue,
        };
        let secs = meta.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let (year, month, day) = civil_date(secs);
        files.insert(path.clone(), format!("{} bytes, {year:04}-{month:02}-{day:02}", meta.len()));
    }
    (files, nothing_at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_clients::{record_url, LookupBook, OfflineTransport, RecordedTransport};
    use lazymkv_core::folders::{FolderHow, FoundFolder, WORK_FOLDER_FORMAT};
    use lazymkv_core::lookup::tmdb::TmdbIdentity;
    use lazymkv_core::lookup::Kind;
    use lazymkv_core::plan::{plan, PlanInputs};
    use lazymkv_core::profile::JOB_PROFILE_FILE;
    use lazymkv_core::record::{TitleRecord, JOB_FORMAT};
    use lazymkv_core::robot::parse;
    use lazymkv_core::settings::Settings;
    use lazymkv_core::testsupport::{scan_text, Scratch, ScratchExt};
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
}
