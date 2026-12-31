//! `lazymkv-dev plan <slug|recording dir|scan file> [--evidence DIR] [--settings FILE] [--tmdb-search FILE]
//! [--tmdb-record FILE] [--remembered FILE] [--overrides FILE] [--again FILE] [--sessions FILE] [--planned FILE]`
//! (ruling RP14 of the phase 1 plan; port spec 3.4): the disc phase of the design spec's 6.1 step 5 for one recording
//! or one pinned TheDiscDB scan log, printed as one JSON document, `PlanDoc`: the slug or path, the inputs found, the
//! settings in force (spec 14) with their problems, and the `Plan` of `lazymkv_core::plan::plan` (the identity of
//! 8.1, the kind of 8.2, the titles of 8.3 to 8.5, the mode of 6.2 and 6.3, the identity and title confidences and the
//! review reasons of 8.8). A recording is read from its scan.txt, meta.json, nav/BDMV/META/DL/bdmt_*.xml,
//! thediscdb-hash.json, thediscdb-discid.json, tmdb.json and lookup-status.txt (spec 15 "Recordings"); a file that is
//! absent means that lookup was not made, an answer file whose lookup-status.txt line is not 200 is not parsed (the
//! recorder keeps the error body of a 404 or a failed lookup), and only a file that exists and does not parse is
//! refused. A bare scan file
//! (a pinned log of corpus/thediscdb) takes its fingerprint from its HSH lines (spec 5) and its TheDiscDB answer from
//! corpus/thediscdb-api under the repository root, else from the discNN.json beside it, and has no TMDb answer. Exit 0
//! when the plan is printed, with or without review reasons or settings problems (a plan that needs review is still a
//! plan); 2 for an argument error, a scan that cannot be read, typed or planned, a lookup, settings, TMDb or remembered
//! file that exists and cannot be read or does not parse, or a remembered decision for another disc; 3 when a slug is
//! given and the evidence clone is absent; 3 when a TMDb copy of the folder is more than six months old and cannot be
//! fetched again (TMDB_TOKEN unset, or the fetch failed; design part 8.4, K15); an engine job folder is read as it is;
//! never 1 (ruling RP24). Defined by Task 15; `lazymkv-dev decide`'s `plan` section (Task 16) calls `plan_doc`.
//!
//! Phase 3 (phase 3 design, part 6.4; ruling T32-R9) adds `--overrides FILE`: a job folder's review.json, whose
//! `overrides` (the owner's answers) the plan is made with. It is read strictly (`replay_overrides`), and a file the
//! flag names that is missing, is not JSON, has another format or a misspelt answer key exits 2 naming the file.
//!
//! Pull request 4 of phase 3 (ruling T34-R6) adds `--again FILE`: a job folder's state.json. When the answers of
//! `--overrides` hold an identity, a season (phase 4, T43-R15) or a title role, the plan is made again from the job's
//! plan (`read_earlier`), so every ripped title keeps its key; otherwise the file is not read.
//!
//! Phase 4 (design part 7.3; Z4-18, T42-R10 and T42-R20) adds `--sessions FILE`: a job folder's sessions.json, the
//! season sessions the job was planned with, handed to the planner as `PlanInputs.sessions` (`read_sessions`). It is
//! read strictly, and a file that is missing, has another format or holds anything that is not a session exits 2
//! naming the file.
//!
//! Phase 4 pull request 4 (T44-R15 as amended by T44-E2, Z4-33) adds `--planned FILE`: a job's state.json, from whose
//! plan the record of the kind's TMDb match (`PlanEvidence::kind_match_record`: pending, fit or neither) is read
//! (`read_planned_record`) and handed to the planner as `LookupInputs.kind_match_record`, so a replay follows what the
//! job's plan did with the match instead of deciding afresh.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use lazymkv_core::disc::{bdmt_candidates, bdmt_name, disc, Disc};
use lazymkv_core::fingerprint::{content_hash, hashed_files};
use lazymkv_core::lookup::discdb::{parse_dischash, parse_discid, DiscDbRecord};
use lazymkv_core::lookup::name::disc_name;
use lazymkv_core::lookup::tmdb::{parse_movie, parse_recorded, parse_search, parse_tv, TmdbRecord, TmdbSearch};
use lazymkv_core::lookup::LookupInputs;
use lazymkv_core::plan::movie::LibraryFacts;
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::plan::{plan, KindMatchRecord, Plan, PlanInputs};
use lazymkv_core::record::SESSIONS_FILE_FORMAT;
use lazymkv_core::recording::files::Meta;
use lazymkv_core::recording::{pathlib_str_beside, read_json, read_text, text_mode, Encoding, Errors, PathKey, Tree};
use lazymkv_core::remembered::{overrides_from_value, Overrides, Remembered};
use lazymkv_core::review_doc::REVIEW_FORMAT;
use lazymkv_core::robot::parse;
use lazymkv_core::settings::{Settings, SettingsProblem};

use crate::cmd::hit_rate::{statuses, FAILED, HIT, MISS, NOT_MADE};
use crate::evidence::{pathlib_split, read_file_text, repo_root, resolve_recording, Ctx, Recording, Refused};
use crate::pyjson::{dumps, Style};
use crate::{usage_error, Args};

/// The recording's files the command reads (design spec section 15, "Recordings").
const SCAN_FILE: &str = "scan.txt";
const META_FILE: &str = "meta.json";
const STATUS_FILE: &str = "lookup-status.txt";
const DISCHASH_FILE: &str = "thediscdb-hash.json";
const DISCID_FILE: &str = "thediscdb-discid.json";
const TMDB_FILE: &str = "tmdb.json";
/// Where a recording's nav tree keeps the bdmt files (spec 6.1 step 2, 8.1).
const BDMT_DIR: &str = "nav/BDMV/META/DL";
/// TheDiscDB's live answers below the repository root, `dischash-<fingerprint>.json` (Open point 26), and how the
/// document names them whatever the root is.
const API_DIR: &str = "corpus/thediscdb-api";

/// One lookup file the command looked for (spec 15 "Recordings": thediscdb-hash.json, thediscdb-discid.json,
/// tmdb.json; for a pinned log its TheDiscDB answer): its displayed path when the answer file exists (None: no answer
/// file is on disk, because the lookup was not made or failed before the recorder wrote one; its line in
/// lookup-status.txt says which) and the answer word "hit", "miss", "failed" or "n/a". For a recording's TheDiscDB
/// answers the word comes from `discdb_answer`; for its tmdb.json it is `tmdb_answer`'s
/// (the same words over a TMDb record); for a pinned log "hit" when a record was read, else "n/a". RP14. Def: T15.
/// Use: T15, T16.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LookupFile {
    pub path: Option<String>,
    pub answer: String,
}

/// The inputs `plan_doc` found, as the document prints them (RP14). `lookup_status` is `hit_rate::statuses` (which
/// strips the byte-order mark) converted to a BTreeMap, empty for a pinned log. Field order is the output's key order.
/// Def: T15. Use: T15, T16.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlanInputsSummary {
    /// The scan read: `<recording>/scan.txt` as the tree displays it, or the scan file as given.
    pub scan: String,
    /// meta.json's fingerprint (spec 5), or for a pinned log `fingerprint::content_hash` of its HSH lines.
    pub fingerprint: Option<String>,
    /// meta.json's disc ID (spec 5); None for a pinned log.
    pub disc_id: Option<String>,
    /// The bdmt file read for the disc's name (the first of `disc::bdmt_candidates`), as displayed; None without one.
    pub bdmt: Option<String>,
    /// Whether the recording has a meta.json; false for a pinned log.
    pub meta: bool,
    pub discdb_hash: LookupFile,
    pub discdb_discid: LookupFile,
    pub tmdb: LookupFile,
    /// --tmdb-search FILE and --tmdb-record FILE as given.
    pub tmdb_search: Option<String>,
    pub tmdb_record: Option<String>,
    pub lookup_status: BTreeMap<String, String>,
    /// --remembered FILE as given.
    pub remembered: Option<String>,
}

/// `lazymkv-dev plan`'s document (RP14): the slug (a recording's folder name) or the scan file as given, the inputs
/// found, the settings in force (spec 14's defaults, or --settings FILE) with their problems (`Settings::validate`;
/// printed, and the plan is made with them), and the Plan of spec 6.1 step 5. --settings FILE is read with
/// `Settings::from_json`, which returns the settings with validate's problems, so a file whose only problems are
/// validate's still plans; only from_json's Err refuses the file. Field order is the output's key order. Def: T15.
/// Use: T15, T16, T19.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlanDoc {
    pub slug: String,
    pub inputs: PlanInputsSummary,
    pub settings: Settings,
    pub settings_problems: Vec<SettingsProblem>,
    pub plan: Plan,
}

/// The argument, borrowed: a resolved recording (a slug or a recording folder), or a bare scan file (a pinned log).
/// RP14. Def: T15. Use: T15, T16.
pub enum PlanSource<'a> {
    Recording(&'a Recording),
    ScanFile(&'a Path),
}

/// The optional files, each taken against `Ctx::cwd` when relative. RP14. Def: T15. Use: T15, T16.
#[derive(Clone, Debug, Default)]
pub struct PlanOptions {
    /// A settings file of spec 14's keys (absent keys take their defaults).
    pub settings: Option<PathBuf>,
    /// A TMDb `/search/multi` answer for the disc's name (8.1 steps 4 and 5; TMDb's documented shape).
    pub tmdb_search: Option<PathBuf>,
    /// A TMDb `/movie/{id}` or `/tv/{id}` answer (8.1); it replaces the recording's tmdb.json, and it clears the pending
    /// flag of a failed TMDb lookup only when it is the planned identity's record (SR8, narrowed by ruling G3; J14).
    pub tmdb_record: Option<PathBuf>,
    /// A remembered decision for this disc's fingerprint (spec 5, 8.1 step 1).
    pub remembered: Option<PathBuf>,
    /// A review.json whose `overrides` are the owner's answers (phase 3 design, part 6.4; ruling T32-R9), read by
    /// `replay_overrides`. Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
    pub overrides: Option<PathBuf>,
    /// A job's state.json: its `plan`, the plan the titles were ripped by, is the earlier plan when the answers of
    /// `overrides` change the plan (`Overrides::change_the_plan`; ruling T34-R6); otherwise it is not read and changes
    /// nothing. Def: phase 3 pull request 4. Use: Task 7.
    pub again: Option<PathBuf>,
    /// A job folder's sessions.json: the season sessions the plan is made with (phase 4 design, part 7.3; T42-R10,
    /// T42-R20), read by `read_sessions`. Without it the planner is given no session. Def: phase 4 pull request 2.
    pub sessions: Option<PathBuf>,
    /// A job's state.json: the record of the kind's TMDb match its plan carries (`PlanEvidence::kind_match_record`,
    /// T44-E2) is handed to the planner (`LookupInputs.kind_match_record`), which follows it: a match the plan could
    /// not read is not read and the mark is set again, a match that fit is read whatever is pending now, and any
    /// other plan's gives no match (T44-R15, Z4-33). A state.json without a plan changes nothing. Def: phase 4 pull
    /// request 4.
    pub planned: Option<PathBuf>,
}

/// What a recording or a pinned log gives before the option files: the document's inputs and the parsed answers.
struct Found {
    slug: String,
    scan: String,
    disc: Disc,
    fingerprint: Option<String>,
    disc_id: Option<String>,
    bdmt: Option<String>,
    /// The `<di:name>` of the bdmt file read.
    bdmt_name: Option<String>,
    meta: bool,
    discdb_hash: LookupFile,
    discdb_discid: LookupFile,
    tmdb: LookupFile,
    by_fingerprint: Option<DiscDbRecord>,
    /// The disc ID's answer: every record of the array, in order.
    by_disc_id: Vec<DiscDbRecord>,
    /// tmdb.json's record.
    recorded: Option<TmdbRecord>,
    lookup_status: BTreeMap<String, String>,
    discdb_pending: bool,
    tmdb_pending: bool,
    /// Whether another TMDb lookup than the record's (`search`, `search-tagged`, `search-entry`, `season-<n>`) has a
    /// lookup-status.txt word that is neither 200 nor 404 (Ruling T4-R1's keys; the book's `waiting`).
    other_tmdb_pending: bool,
}

/// The document for one recording or pinned log (RP14). A recording (slug or directory) is read from scan.txt (typed by
/// `disc::disc`), meta.json (fingerprint and disc ID), the first of `disc::bdmt_candidates` under nav/BDMV/META/DL
/// through `disc::bdmt_name`, thediscdb-hash.json (`parse_dischash`), thediscdb-discid.json (`parse_discid`; its first
/// record with titles is `discdb_by_disc_id`), tmdb.json (`parse_recorded`) and lookup-status.txt
/// (`hit_rate::statuses`), TheDiscDB's two files read by `discdb_answer` (S46: a 200 that names no disc is a miss), and
/// the other TMDb lookups' words (`search`, `search-tagged`, `search-entry`, `season-<n>`), each pending when present
/// and neither 200 nor 404, whatever file is given (Ruling T4-R17); an absent lookup file means that lookup was not
/// made, a lookup that failed is pending (8.1), an answer file whose status line is not 200 is not parsed (the recorder
/// keeps the error body of a 404 or a failed lookup), and only a file that exists and does not parse is
/// Refused { code: 2 }. A bare scan file `<dir>/discNN.txt` is a pinned log: its fingerprint is
/// `fingerprint::content_hash(&fingerprint::hashed_files(log))` of its HSH lines; `discdb_by_fingerprint` is
/// `corpus/thediscdb-api/dischash-<fingerprint>.json` under `repo_root(ctx.cwd)` when present (it carries media), else
/// `<dir>/discNN.json` with the same stem (no media: kind and TMDb ID then unknown); `discdb_by_disc_id` is None
/// (TheDiscDB's global_disc_id is not the disc ID, spec 5); no TMDb answer. Then --settings (defaults otherwise),
/// --tmdb-search, --tmdb-record (which replaces tmdb.json's record and so clears the pending flag a failed TMDb lookup
/// set, SR8; `inputs.tmdb` still says "failed", a failed TheDiscDB lookup stays pending, and --tmdb-search, a different
/// lookup, does not clear the flag), --remembered (refused when it remembers another fingerprint) and --overrides
/// (`replay_overrides`; phase 3 design, part 6.4); the disc name with
/// `lookup::name::disc_name(bdmt, disc.volume_label)`; PlanInputs with the sessions of --sessions (none without it),
/// the overrides of --overrides (none without it) and default LibraryFacts; `plan::plan` (its Err is
/// Refused { code: 2 }, prefixed by the scan's path). The flag stays cleared only when the given record is the planned
/// identity's (spec 8.1, ruling G3): when the plan's `identity.tmdb` is not the record's identity, `plan::plan` dropped
/// the record, so it runs a second time with the pending flag the lookups set. Def: T15. Use: T15, T16.
pub fn plan_doc(ctx: &Ctx, source: &PlanSource<'_>, options: &PlanOptions) -> Result<PlanDoc, Refused> {
    let found = match source {
        PlanSource::Recording(rec) => recording_inputs(rec)?,
        PlanSource::ScanFile(path) => scan_file_inputs(ctx, path)?,
    };
    let (settings, settings_problems) = match &options.settings {
        Some(path) => read_settings(ctx, path)?,
        None => {
            let settings = Settings::default();
            let problems = settings.validate();
            (settings, problems)
        }
    };
    let search: Option<(String, TmdbSearch)> = match &options.tmdb_search {
        Some(path) => {
            let (shown, text) = option_text(ctx, path)?;
            let search = parse_search(&text, &shown).map_err(refused)?;
            Some((shown, search))
        }
        None => None,
    };
    let given_record: Option<(String, TmdbRecord)> = match &options.tmdb_record {
        Some(path) => {
            let (shown, text) = option_text(ctx, path)?;
            let record = parse_record(&text, &shown).map_err(refused)?;
            Some((shown, record))
        }
        None => None,
    };
    let remembered: Option<(String, Remembered)> = match &options.remembered {
        Some(path) => Some(read_remembered(ctx, path, found.fingerprint.as_deref())?),
        None => None,
    };
    let overrides = replay_overrides(ctx, options)?;
    let earlier = match (&options.again, &overrides) {
        (Some(path), Some(answers)) if answers.change_the_plan() => Some(read_earlier(ctx, path)?),
        _ => None,
    };
    let sessions = match &options.sessions {
        Some(path) => read_sessions(ctx, path)?,
        None => Vec::new(),
    };
    let kind_match_record = match &options.planned {
        Some(path) => read_planned_record(ctx, path)?,
        None => None,
    };
    let name = disc_name(found.bdmt_name.as_deref(), found.disc.volume_label.as_deref());
    let record = given_record.as_ref().map(|(_, record)| record).or(found.recorded.as_ref());
    let library = LibraryFacts::default();
    let inputs = PlanInputs {
        disc: &found.disc,
        fingerprint: found.fingerprint.as_deref(),
        disc_id: found.disc_id.as_deref(),
        lookups: LookupInputs {
            name: name.as_ref(),
            discdb_by_disc_id: found.by_disc_id.iter().find(|answer| !answer.titles.is_empty()),
            discdb_by_fingerprint: found.by_fingerprint.as_ref(),
            discdb_pending: found.discdb_pending,
            search: search.as_ref().map(|(_, search)| search),
            record,
            // SR8: a record the owner gives replaces the lookup's answer, so a failed TMDb lookup no longer leaves the
            // job pending; --tmdb-search is a different lookup and does not clear the flag. G3: only a record of the
            // planned identity does, which the plan below checks. Ruling T4-R17: neither file clears another TMDb
            // lookup's pending word (a search or a season).
            tmdb_pending: (found.tmdb_pending && given_record.is_none()) || found.other_tmdb_pending,
            remembered: None,
            reviewed: None,
            kind_match_record,
        },
        remembered: remembered.as_ref().map(|(_, remembered)| remembered),
        overrides: overrides.as_ref(),
        earlier: earlier.as_ref(),
        sessions: &sessions,
        library: &library,
        settings: &settings,
    };
    let mut planned = plan(&inputs).map_err(|sentence| refused(format!("{}: {}", found.scan, sentence)))?;
    // G3: a given record of another identity than the planned one is dropped by `plan::plan`, so it answers nothing and
    // the failed lookup stays pending: plan again with the flag the lookups set.
    if let Some((_, given)) = &given_record {
        if planned.identity.tmdb != Some(given.identity) {
            let again = PlanInputs { lookups: LookupInputs { tmdb_pending: found.tmdb_pending || found.other_tmdb_pending, ..inputs.lookups }, ..inputs };
            planned = plan(&again).map_err(|sentence| refused(format!("{}: {}", found.scan, sentence)))?;
        }
    }
    Ok(PlanDoc {
        slug: found.slug,
        inputs: PlanInputsSummary {
            scan: found.scan,
            fingerprint: found.fingerprint,
            disc_id: found.disc_id,
            bdmt: found.bdmt,
            meta: found.meta,
            discdb_hash: found.discdb_hash,
            discdb_discid: found.discdb_discid,
            tmdb: found.tmdb,
            tmdb_search: search.map(|(shown, _)| shown),
            tmdb_record: given_record.map(|(shown, _)| shown),
            lookup_status: found.lookup_status,
            remembered: remembered.map(|(shown, _)| shown),
        },
        settings,
        settings_problems,
        plan: planned,
    })
}

/// A recording's parsed lookup answers exactly as `plan_doc` reads them (`recording_inputs`: an answer file whose
/// lookup-status.txt line is not 200 is left unparsed, since the recorder keeps the error body of a 404 or a failed
/// lookup), for decide's decision section (RP14, through `DecideInputs.answers`, K5), so the plan and the decision
/// never read the answers differently. Def: T15. Use: T15, T19, T24.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedAnswers {
    /// thediscdb-hash.json's record (`parse_dischash`).
    pub by_fingerprint: Option<DiscDbRecord>,
    /// thediscdb-discid.json's records, in order (`parse_discid`).
    pub by_disc_id: Vec<DiscDbRecord>,
    /// tmdb.json's record (`parse_recorded`).
    pub recorded: Option<TmdbRecord>,
}

/// The three answers of `recording_inputs(rec)?`, its refusal unchanged (spec 8.1, RP14). Def: T15. Use: T15, T19, T24.
pub fn recorded_answers(rec: &Recording) -> Result<RecordedAnswers, Refused> {
    let found = recording_inputs(rec)?;
    Ok(RecordedAnswers { by_fingerprint: found.by_fingerprint, by_disc_id: found.by_disc_id, recorded: found.recorded })
}

/// A recording's inputs (spec 15 "Recordings"), as `plan_doc`'s doc says.
fn recording_inputs(rec: &Recording) -> Result<Found, Refused> {
    let tree: &dyn Tree = &rec.tree;
    let dir = &rec.dir;
    let scan_key = dir.join(SCAN_FILE);
    let scan = tree.display(&scan_key);
    let text = read_text(tree, &scan_key, Encoding::Utf8, Errors::Replace).map_err(refused)?;
    let typed = typed_disc(&text, &scan)?;
    let status_key = dir.join(STATUS_FILE);
    let lookup_status: BTreeMap<String, String> = statuses(tree, dir)
        .map_err(|error| refused(format!("{}: {}", tree.display(&status_key), error)))?
        .iter()
        .map(|(lookup, status)| (lookup.to_string(), status.clone()))
        .collect();
    // An answer file is parsed only when its lookup answered 200 or has no status line: the recorder keeps the body of
    // every status (curl -o), so a 404 or a failed lookup leaves TMDb's or the server's error text on disk (8.1).
    let answered = |lookup: &str| matches!(lookup_status.get(lookup).map(String::as_str), None | Some("200"));
    let meta_key = dir.join(META_FILE);
    let meta: Option<Meta> = if tree.is_file(&meta_key) {
        let parsed = read_json(tree, &meta_key).map_err(|error| refused(format!("{}: {}", tree.display(&meta_key), error)))?;
        Some(parsed)
    } else {
        None
    };
    let fingerprint = meta.as_ref().and_then(|meta| present(meta.fingerprint.as_deref()));
    let disc_id = meta.as_ref().and_then(|meta| present(meta.disc_id.as_deref()));
    let (bdmt, bdmt_text_name) = read_bdmt(tree, dir)?;
    let hash_key = dir.join(DISCHASH_FILE);
    let hash = file_text(tree, &hash_key)?;
    let by_fingerprint = match &hash {
        Some((shown, text)) if answered("dischash") => parse_dischash(text, shown).map_err(refused)?,
        _ => None,
    };
    let discid_key = dir.join(DISCID_FILE);
    let discid = file_text(tree, &discid_key)?;
    let by_disc_id = match &discid {
        Some((shown, text)) if answered("discid") => parse_discid(text, shown).map_err(refused)?,
        _ => Vec::new(),
    };
    let tmdb_key = dir.join(TMDB_FILE);
    let tmdb_file = file_text(tree, &tmdb_key)?;
    let recorded = match &tmdb_file {
        Some((shown, text)) if answered("tmdb") => Some(parse_recorded(text, shown).map_err(refused)?),
        _ => None,
    };
    let status = |lookup: &str| lookup_status.get(lookup).map(String::as_str);
    let discdb_hash = LookupFile {
        path: hash.map(|(shown, _)| shown),
        answer: discdb_answer(tree, &hash_key, status("dischash"), false).to_string(),
    };
    let discdb_discid = LookupFile {
        path: discid.map(|(shown, _)| shown),
        answer: discdb_answer(tree, &discid_key, status("discid"), true).to_string(),
    };
    let tmdb = LookupFile {
        path: tmdb_file.map(|(shown, _)| shown),
        answer: tmdb_answer(status("tmdb"), recorded.is_some()).to_string(),
    };
    // 8.1: an unreachable service leaves its lookup pending; planning proceeds on what is in hand.
    let discdb_pending = discdb_hash.answer == FAILED || discdb_discid.answer == FAILED;
    let tmdb_pending = tmdb.answer == FAILED;
    let other_tmdb_pending = lookup_status.iter().any(|(key, word)| {
        (matches!(key.as_str(), "search" | "search-tagged" | "search-entry") || key.starts_with("season-"))
            && word != "200"
            && word != "404"
    });
    Ok(Found {
        slug: rec.slug.clone(),
        scan,
        disc: typed,
        fingerprint,
        disc_id,
        bdmt,
        bdmt_name: bdmt_text_name,
        meta: meta.is_some(),
        discdb_hash,
        discdb_discid,
        tmdb,
        by_fingerprint,
        by_disc_id,
        recorded,
        lookup_status,
        discdb_pending,
        tmdb_pending,
        other_tmdb_pending,
    })
}

/// A pinned log's inputs (Open point 26), as `plan_doc`'s doc says.
fn scan_file_inputs(ctx: &Ctx, path: &Path) -> Result<Found, Refused> {
    let shown = shown_path(path);
    let full = ctx.abs(&path.to_string_lossy());
    let text = read_file_text(&full, &shown, Encoding::Utf8, Errors::Replace).map_err(refused)?;
    let typed = typed_disc(&text, &shown)?;
    let fingerprint = content_hash(&hashed_files(&text));
    let (answer_path, record) = pinned_answer(ctx, &full, &shown, fingerprint.as_deref())?;
    let answer = if record.is_some() { HIT } else { NOT_MADE };
    Ok(Found {
        slug: shown.clone(),
        scan: shown,
        disc: typed,
        fingerprint,
        disc_id: None,
        bdmt: None,
        bdmt_name: None,
        meta: false,
        discdb_hash: LookupFile { path: answer_path, answer: answer.to_string() },
        discdb_discid: not_made(),
        tmdb: not_made(),
        by_fingerprint: record,
        by_disc_id: Vec::new(),
        recorded: None,
        lookup_status: BTreeMap::new(),
        discdb_pending: false,
        tmdb_pending: false,
        other_tmdb_pending: false,
    })
}

/// A pinned log's TheDiscDB answer and its shown path: the API answer of its fingerprint under the repository root
/// (`corpus/thediscdb-api/dischash-<fingerprint>.json`), else the `<stem>.json` beside the scan file, else none.
fn pinned_answer(
    ctx: &Ctx,
    full: &Path,
    shown: &str,
    fingerprint: Option<&str>,
) -> Result<(Option<String>, Option<DiscDbRecord>), Refused> {
    if let (Some(fingerprint), Some(root)) = (fingerprint, repo_root(&ctx.cwd)) {
        let name = format!("dischash-{fingerprint}.json");
        let api = root.join(API_DIR).join(&name);
        if api.is_file() {
            let api_shown = format!("{API_DIR}/{name}");
            let text = read_file_text(&api, &api_shown, Encoding::Utf8Sig, Errors::Strict)
                .map_err(|error| refused(format!("{api_shown}: {error}")))?;
            let record = parse_dischash(&text, &api_shown).map_err(refused)?;
            return Ok((Some(api_shown), record));
        }
    }
    let stem = full.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let name = format!("{stem}.json");
    let beside = full.with_file_name(&name);
    if !beside.is_file() {
        return Ok((None, None));
    }
    let beside_shown = pathlib_str_beside(shown, &name);
    let text = read_file_text(&beside, &beside_shown, Encoding::Utf8Sig, Errors::Strict)
        .map_err(|error| refused(format!("{beside_shown}: {error}")))?;
    let record = parse_dischash(&text, &beside_shown).map_err(refused)?;
    Ok((Some(beside_shown), record))
}

/// The bdmt file of a recording's nav tree (the first of `bdmt_candidates` among the files of nav/BDMV/META/DL) as
/// displayed, and the `<di:name>` it holds; (None, None) without one. Spec 6.1 step 2, 8.1.
fn read_bdmt(tree: &dyn Tree, dir: &PathKey) -> Result<(Option<String>, Option<String>), Refused> {
    let folder = dir.join(BDMT_DIR);
    if !tree.is_dir(&folder) {
        return Ok((None, None));
    }
    let names: Vec<String> =
        tree.list(&folder).into_iter().filter(|key| tree.is_file(key)).map(|key| key.name().to_string()).collect();
    let Some(first) = bdmt_candidates(&names).into_iter().next() else {
        return Ok((None, None));
    };
    let key = folder.join(&first);
    let shown = tree.display(&key);
    let text = read_text(tree, &key, Encoding::Utf8, Errors::Replace).map_err(|error| refused(format!("{shown}: {error}")))?;
    Ok((Some(shown), bdmt_name(&text)))
}

/// A JSON file of the recording as (shown path, text), read as utf-8-sig, strict; None when it is not a file there.
fn file_text(tree: &dyn Tree, key: &PathKey) -> Result<Option<(String, String)>, Refused> {
    if !tree.is_file(key) {
        return Ok(None);
    }
    let shown = tree.display(key);
    let text =
        read_text(tree, key, Encoding::Utf8Sig, Errors::Strict).map_err(|error| refused(format!("{shown}: {error}")))?;
    Ok(Some((shown, text)))
}

/// An option file as (shown path, text): taken against ctx.cwd, read as utf-8-sig, strict. A missing file is refused
/// with Python's OSError text, which names the path (`[Errno 2] No such file or directory: '<path>'`); a file that is
/// there but cannot be read or decoded with `<shown>: <error>` (choice 9: the decode error alone names no file).
/// Def: T15. Use: T15, T20.
pub(crate) fn option_text(ctx: &Ctx, path: &Path) -> Result<(String, String), Refused> {
    let shown = shown_path(path);
    let full = ctx.abs(&path.to_string_lossy());
    let text = read_file_text(&full, &shown, Encoding::Utf8Sig, Errors::Strict)
        .map_err(|error| refused(if full.is_file() { format!("{shown}: {error}") } else { error }))?;
    Ok((shown, text))
}

/// --settings FILE (spec 14, ruling RP22): read through `Settings::from_json`, which returns the settings with
/// validate's problems; only its Err refuses the file (`<file>: <sentence>`, for a bad key `<file>: <key>: <message>`),
/// and the plan is made with the problems printed.
fn read_settings(ctx: &Ctx, path: &Path) -> Result<(Settings, Vec<SettingsProblem>), Refused> {
    let (shown, text) = option_text(ctx, path)?;
    Settings::from_json(&text).map_err(|error| refused(format!("{shown}: {error}")))
}

/// --remembered FILE (spec 5): the remembered decision, refused when it remembers another disc than `fingerprint`
/// (ASCII case ignored); a disc without a fingerprint takes it as given.
fn read_remembered(ctx: &Ctx, path: &Path, fingerprint: Option<&str>) -> Result<(String, Remembered), Refused> {
    let (shown, text) = option_text(ctx, path)?;
    let remembered: Remembered = serde_json::from_str(&text).map_err(|error| refused(format!("{shown}: {error}")))?;
    if let Some(fingerprint) = fingerprint {
        if !remembered.fingerprint.eq_ignore_ascii_case(fingerprint) {
            return Err(refused(format!(
                "{shown}: it remembers the disc {}, not this disc ({fingerprint})",
                remembered.fingerprint
            )));
        }
    }
    Ok((shown, remembered))
}

/// The owner's answers of `--overrides FILE` (phase 3 design, part 6.4; ruling T32-R9): None without the flag; else
/// the file read with `option_text` (a missing file is refused naming it, exit 2, as --remembered's is), parsed as JSON
/// (`<file>: <error>`) and read by `review_overrides`. `plan_doc` and decide's readers fill the overrides with it, and
/// the engine with its job's own review.json, so the engine's documents and the relayed ones read one file one way.
/// Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
pub fn replay_overrides(ctx: &Ctx, options: &PlanOptions) -> Result<Option<Overrides>, Refused> {
    let Some(path) = &options.overrides else {
        return Ok(None);
    };
    let (shown, text) = option_text(ctx, path)?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| refused(format!("{shown}: {error}")))?;
    review_overrides(&value, &shown).map(Some).map_err(refused)
}

/// A review.json's answers (phase 3 design, part 6.4), the one reading of the file that `replay_overrides` and the
/// engine's store share: its `format` must be `REVIEW_FORMAT`, compared whole (`<shown>: the format is "<found>", not
/// "lazymkv review v1"`, an absent format found as ""), and its `overrides` are read by the strict
/// `remembered::overrides_from_value`, whose refusal is prefixed by `shown` (a misspelt key is refused, not ignored).
/// Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
pub fn review_overrides(value: &serde_json::Value, shown: &str) -> Result<Overrides, String> {
    let found = value.get("format").and_then(serde_json::Value::as_str).unwrap_or_default();
    if found != REVIEW_FORMAT {
        return Err(format!("{shown}: the format is \"{found}\", not \"{REVIEW_FORMAT}\""));
    }
    let answers = value.get("overrides").unwrap_or(&serde_json::Value::Null);
    overrides_from_value(answers).map_err(|error| format!("{shown}: {error}"))
}

/// The keys of a `SeasonSession` as serde writes them, and of one of its `assigned` entries.
const SESSION_KEYS: [&str; 6] = ["show_id", "season", "discs", "assigned", "episode_count", "closed"];
const ASSIGNED_KEYS: [&str; 3] = ["episode", "fingerprint", "title"];

/// The first key of the object `value` that is not in `known`, as a refusal line `<where>unknown key "<key>"`.
fn unknown_key(value: &serde_json::Value, known: &[&str], place: &str) -> Option<String> {
    let object = value.as_object()?;
    let key = object.keys().find(|key| !known.contains(&key.as_str()))?;
    Some(format!("{place}unknown key \"{key}\""))
}

/// `--sessions FILE` (phase 4 design, part 7.3; T42-R10 and T42-R20): a job folder's sessions.json, read strictly like
/// `--overrides`. The file is read with `option_text` (a missing file is refused naming it, exit 2) and must be
/// `{"format": "lazymkv sessions v1", "sessions": [...]}`, each entry a `SeasonSession` as serde writes it. Another
/// format string, an unknown key at the top level or in an entry (or in one of its assigned episodes), or an entry
/// that is not a session is refused as `<file>: <sentence>`. Def: phase 4 pull request 2, Task 6.
pub fn read_sessions(ctx: &Ctx, path: &Path) -> Result<Vec<SeasonSession>, Refused> {
    let (shown, text) = option_text(ctx, path)?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| refused(format!("{shown}: {error}")))?;
    let found = value.get("format").and_then(serde_json::Value::as_str).unwrap_or_default();
    if found != SESSIONS_FILE_FORMAT {
        return Err(refused(format!("{shown}: the format is \"{found}\", not \"{SESSIONS_FILE_FORMAT}\"")));
    }
    if let Some(line) = unknown_key(&value, &["format", "sessions"], "") {
        return Err(refused(format!("{shown}: {line}")));
    }
    let Some(entries) = value.get("sessions").and_then(serde_json::Value::as_array) else {
        return Err(refused(format!("{shown}: sessions is not a list")));
    };
    let mut sessions = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let place = format!("sessions[{index}]: ");
        let strict = unknown_key(entry, &SESSION_KEYS, &place).or_else(|| {
            let assigned = entry.get("assigned")?.as_array()?;
            assigned.iter().find_map(|episode| unknown_key(episode, &ASSIGNED_KEYS, &format!("{place}assigned: ")))
        });
        if let Some(line) = strict {
            return Err(refused(format!("{shown}: {line}")));
        }
        let session = serde_json::from_value(entry.clone())
            .map_err(|error| refused(format!("{shown}: {place}{error}")))?;
        sessions.push(session);
    }
    Ok(sessions)
}

/// `--again FILE` (ruling T34-R6): the `plan` of a job's state.json, read with `option_text`; refused as `<file>:
/// <error>` when it is not JSON or its plan does not parse, and as `<file>: the job has no plan to make again` when it
/// holds none. Only the plan is read: core stays pure, and the engine's record is not checked here.
fn read_earlier(ctx: &Ctx, path: &Path) -> Result<Plan, Refused> {
    let (shown, text) = option_text(ctx, path)?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| refused(format!("{shown}: {error}")))?;
    match value.get("plan") {
        None | Some(serde_json::Value::Null) => Err(refused(format!("{shown}: the job has no plan to make again"))),
        Some(plan) => serde_json::from_value(plan.clone()).map_err(|error| refused(format!("{shown}: plan: {error}"))),
    }
}

/// `--planned FILE` (T44-R15, T44-E2): the record of the kind's TMDb match the plan of a job's state.json carries:
/// `Pending` when its plan's evidence has `kind_lookup_pending` true, else `Fit` when it has `kind_match_fit` true,
/// else `No` (`PlanEvidence::kind_match_record`'s rule; a plan written before either key existed is `No`). None for a
/// state.json without a plan (no `plan`, or null). A file that is missing or does not parse exits 2 naming it, as
/// `--again`'s does. Def: phase 4 pull request 4.
fn read_planned_record(ctx: &Ctx, path: &Path) -> Result<Option<KindMatchRecord>, Refused> {
    let (shown, text) = option_text(ctx, path)?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| refused(format!("{shown}: {error}")))?;
    let Some(plan) = value.get("plan").filter(|plan| !plan.is_null()) else { return Ok(None) };
    let set = |key: &str| {
        plan.get("evidence").and_then(|evidence| evidence.get(key)) == Some(&serde_json::Value::Bool(true))
    };
    Ok(Some(if set("kind_lookup_pending") {
        KindMatchRecord::Pending
    } else if set("kind_match_fit") {
        KindMatchRecord::Fit
    } else {
        KindMatchRecord::No
    }))
}

/// A TMDb record answer (8.1): `/movie/{id}` when the object has a non-null `title`, else `/tv/{id}`. Err is the
/// parser's sentence, prefixed by `shown`. Def: T15. Use: T15, T20.
pub(crate) fn parse_record(text: &str, shown: &str) -> Result<TmdbRecord, String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|error| format!("{shown}: {error}"))?;
    if value.get("title").map_or(false, |title| !title.is_null()) {
        parse_movie(text, shown)
    } else {
        parse_tv(text, shown)
    }
}

/// tmdb.json's answer word from its lookup-status.txt line: none "n/a" (not made), 404 "miss", 200 "hit" when the
/// record was read, any other case "failed" (a 200 whose file is absent or unread, a network error, a rate limit).
fn tmdb_answer(status: Option<&str>, read: bool) -> &'static str {
    match status {
        None => NOT_MADE,
        Some("404") => MISS,
        Some("200") if read => HIT,
        Some(_) => FAILED,
    }
}

/// TheDiscDB's answer word for `path` as the engine's book reads it (S46; T16-r1; Ruling T4-R17): no status "n/a";
/// 404 "miss"; any status but 200 (`000`, `unparsed`, `429`, `503`) "failed"; 200 with the file unread "failed"; 200
/// read by `parse_discid` when `discid`, else by `parse_dischash`: a record (a non-empty disc ID list) "hit", none
/// (an empty body, `[]`, `{"errors": ..}`, `{"titles": []}`) "miss", a parse error "failed". Def: T4-15. Use: T4-15, T4-16.
pub fn discdb_answer(tree: &dyn Tree, path: &PathKey, status: Option<&str>, discid: bool) -> &'static str {
    match status {
        None => NOT_MADE,
        Some("404") => MISS,
        Some("200") => {
            let shown = tree.display(path);
            let Ok(text) = read_text(tree, path, Encoding::Utf8Sig, Errors::Strict) else {
                return FAILED;
            };
            let record = if discid {
                parse_discid(&text, &shown).map(|records| !records.is_empty())
            } else {
                parse_dischash(&text, &shown).map(|record| record.is_some())
            };
            match record {
                Ok(true) => HIT,
                Ok(false) => MISS,
                Err(_) => FAILED,
            }
        }
        Some(_) => FAILED,
    }
}

/// The typed disc of a scan's text (spec 9.4), read through text mode; `disc::disc`'s refusal is prefixed by `shown`.
fn typed_disc(text: &str, shown: &str) -> Result<Disc, Refused> {
    disc(&parse(&text_mode(text))).map_err(|sentence| refused(format!("{shown}: {sentence}")))
}

/// A meta.json text field trimmed; None when absent or blank.
fn present(text: Option<&str>) -> Option<String> {
    text.map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

/// A lookup that was not made.
fn not_made() -> LookupFile {
    LookupFile { path: None, answer: NOT_MADE.to_string() }
}

/// A path as pathlib prints it (Windows separators read as '/').
fn shown_path(path: &Path) -> String {
    pathlib_split(&path.to_string_lossy()).0
}

/// A refusal with exit code 2 (port spec 3.4: unreadable).
fn refused(line: String) -> Refused {
    Refused { code: 2, line }
}

/// The command's name as typed.
const NAME: &str = "plan";
/// The usage line under the command's name: the COMMANDS synopsis after "plan ", with the --evidence flag every slug
/// command takes (port spec 3.4).
const USAGE: &str = "plan <slug|recording dir|scan file> [--evidence DIR] [--settings FILE] [--tmdb-search FILE] \
                     [--tmdb-record FILE] [--remembered FILE] [--overrides FILE] [--again FILE] \
                     [--sessions FILE] [--planned FILE]";
/// plan's long flags, as parse_args declares them; lazymkvctl reads a relayed plan's words with them (V10's ruling).
/// `--overrides` is phase 3's (phase 3 design, part 6.4), `--again` pull request 4's (T34-R6) and `--sessions` phase
/// 4's (T42-R20), `--planned` phase 4 pull request 4's (T44-R15). Def: T15, PR #14 review round 1 (V10), P3-T7. Use:
/// T15, PR #14 review round 1 (V10), P3-T8, P3-T12, P3-T16.
pub const FLAGS: [&str; 9] = [
    "--evidence", "--settings", "--tmdb-search", "--tmdb-record", "--remembered", "--overrides", "--again", "--sessions",
    "--planned",
];
/// What -h prints after the usage line.
const HELP: &str = "
The disc phase's plan (design spec 6.1 step 5) as one JSON document: the identity (8.1), the kind (8.2), the titles
(8.3 to 8.5), the mode (6.2, 6.3), the identity and title confidences and the review reasons (8.8), with the inputs
found and the settings in force (14).

arguments:
  source                a recording (a slug under the evidence clone, or a recording folder's path), or a scan
                        file (a pinned log, such as corpus/thediscdb/movie/<film>/<release>/disc01.txt)
  --evidence DIR        the evidence clone (default: LAZYMKV_EVIDENCE, else corpus/owner)
  --settings FILE       a settings file of spec 14's keys (default: spec 14's defaults)
  --tmdb-search FILE    a TMDb /search/multi answer for the disc's name
  --tmdb-record FILE    a TMDb /movie/{id} or /tv/{id} answer (replaces the recording's tmdb.json)
  --remembered FILE     a remembered decision for the disc's fingerprint (spec 5)
  --overrides FILE      a job's review.json: the owner's answers the plan is made with (phase 3 design, 6.4)
  --again FILE          a job's state.json: when the answers give an identity, a season or a title role, the plan
                        is made again from its plan, and every ripped title keeps its key (phase 3 design, 6.5)
  --sessions FILE       a job's sessions.json: the season sessions the plan is made with (phase 4 design, 7.3)
  --planned FILE        a job's state.json: this plan follows that plan's record of the kind's TMDb match: planned
                        with a lookup pending, no match is read and the plan says so; planned with a match that
                        fit, the match is read whatever is pending now; neither, no match is read (phase 4 design,
                        part 10)

exit status: 0 when the plan is printed, with or without review reasons or settings problems; 2 for an argument
error, a scan that cannot be read, typed or planned, a lookup, settings, TMDb, remembered or review file that
cannot be read or does not parse (or is a review file of another format), a planned file that cannot be read
or does not parse, a sessions file that is missing, of
another format or holds anything but sessions, or a remembered decision for another disc; 3 when a TMDb copy of
the folder is more than six months old and cannot be fetched again (TMDB_TOKEN unset, or the fetch failed;
design part 8.4, K15); an engine job folder is read as it is; 3 when a slug is given and the evidence clone is
absent; never 1.
";

/// The words of one run: the source argument, --evidence and the optional files.
struct Parsed {
    source: String,
    evidence: Option<String>,
    options: PlanOptions,
}

/// The arguments as argparse reads them; Err is the message `usage_error` prints.
fn parse_args(args: &[String]) -> Result<Parsed, String> {
    let mut parsed = Args::new(args, &FLAGS);
    let evidence = parsed.flag("--evidence")?;
    let settings = parsed.flag("--settings")?.map(PathBuf::from);
    let tmdb_search = parsed.flag("--tmdb-search")?.map(PathBuf::from);
    let tmdb_record = parsed.flag("--tmdb-record")?.map(PathBuf::from);
    let remembered = parsed.flag("--remembered")?.map(PathBuf::from);
    let overrides = parsed.flag("--overrides")?.map(PathBuf::from);
    let again = parsed.flag("--again")?.map(PathBuf::from);
    let sessions = parsed.flag("--sessions")?.map(PathBuf::from);
    let planned = parsed.flag("--planned")?.map(PathBuf::from);
    let words = parsed.positionals()?;
    match words.as_slice() {
        [] => Err("the following arguments are required: source".to_string()),
        [source] => Ok(Parsed {
            source: source.clone(),
            evidence,
            options: PlanOptions {
                settings, tmdb_search, tmdb_record, remembered, overrides, again, sessions, planned,
            },
        }),
        [_, rest @ ..] => Err(format!("unrecognized arguments: {}", rest.join(" "))),
    }
}

/// `lazymkv-dev plan` (RP14, port spec 3.4): `ctx.abs(arg).is_file()` is tested first (a scan file), and only
/// otherwise `resolve_recording` (which refuses a path-shaped argument that is not a directory, so
/// `plan corpus/owner/x/scan.txt` for a missing file exits 2); its refusal is printed bare with its code (3 without
/// the clone), plan_doc's under the command's name; the document goes to stdout through `pyjson::dumps` with indent 1.
/// Exit 0 when the plan is printed, with or without review reasons or settings problems; 2 for an argument error or
/// any refusal of plan_doc (an unreadable scan, or a lookup, settings, TMDb or remembered file that does not parse, and
/// also a scan that cannot be typed or planned and a remembered file for another fingerprint); 3 when a slug is given
/// and the evidence clone is absent; never 1 (RP24). Def: T15. Use: T15.
pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        let _ = writeln!(out, "usage: lazymkv-dev {}", USAGE);
        let _ = write!(out, "{}", HELP);
        return 0;
    }
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let result = if ctx.abs(&parsed.source).is_file() {
        plan_doc(ctx, &PlanSource::ScanFile(Path::new(&parsed.source)), &parsed.options)
    } else {
        let rec = match resolve_recording(ctx, parsed.evidence.as_deref(), &parsed.source) {
            Ok(rec) => rec,
            Err(refused) => {
                let _ = writeln!(err, "{}", refused.line);
                return refused.code;
            }
        };
        if let Err(code) = crate::stale::gate_recording(ctx, &rec, NAME, err) {
            return code;
        }
        plan_doc(ctx, &PlanSource::Recording(&rec), &parsed.options)
    };
    let doc = match result {
        Ok(doc) => doc,
        Err(refused) => {
            let _ = writeln!(err, "lazymkv-dev {}: error: {}", NAME, refused.line);
            return refused.code;
        }
    };
    let value = match serde_json::to_value(&doc) {
        Ok(value) => value,
        Err(error) => {
            let _ = writeln!(err, "lazymkv-dev {}: error: {}", NAME, error);
            return 2;
        }
    };
    let _ = writeln!(out, "{}", dumps(&value, Style::INDENT1_ASCII));
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use lazymkv_core::lang::wanted_languages;
    use lazymkv_core::lookup::name::NameSource;
    use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
    use lazymkv_core::lookup::{IdentityStep, Kind};
    use lazymkv_core::plan::movie::TitleRule;
    use lazymkv_core::plan::tv::AssignedEpisode;
    use lazymkv_core::plan::{DiscDbMatch, KindSource, Mode, PlannedRole, PlannedTitle};
    use lazymkv_core::remembered::{RememberedTitle, TitleRole};
    use lazymkv_core::review::{Note, ReviewReason};
    use lazymkv_core::testsupport::{scan_text_with_messages, search_json, tmdb_movie_json, tmdb_tv_json};

    use lazymkv_clients::{
        dischash_url, discid_url, record_url, run_round, search_url, ChainInputs, LookupBook, RecordedTransport, SavedFile,
        TransportError,
    };

    use crate::evidence::resolve_recording;
    use crate::testutil::{Scratch, ScratchExt};

    /// The made-up film's disc: a Blu-ray named "Made Up Film" (CINFO 2) with the volume label MADE_UP_FILM (CINFO
    /// 32), scanned by MakeMKV 2.0.0 without Java (no MSG:3344).
    const FILM_DISC: &[(u32, &str)] = &[(1, "Blu-ray disc"), (2, "Made Up Film"), (32, "MADE_UP_FILM")];
    /// Its one title, 0: 16 chapters, 1:40:00 (6000 s), 30,000,000,000 bytes, playlist 00001.mpls, segment map "1".
    const FILM_TITLE: &[(u32, &str)] =
        &[(2, "Made Up Film"), (8, "16"), (9, "1:40:00"), (11, "30000000000"), (16, "00001.mpls"), (25, "1"), (26, "1")];
    /// A video stream and an English Dolby Digital 5.1 stream, as MakeMKV reports them (attributes 1, 3, 5, 6, 7, 14).
    const VIDEO: &[(u32, &str)] = &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, "Mpeg4 AVC High@L4.1")];
    const ENG_AC3: &[(u32, &str)] = &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "6")];
    /// The same audio stream with an attribute 22 that is not a number (never seen; `disc::disc` refuses it).
    const BAD_FLAGS: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "6"), (22, "x")];
    const FILM_STREAMS: &[(u32, &[(u32, &str)])] = &[(0, VIDEO), (1, ENG_AC3)];
    const BAD_STREAMS: &[(u32, &[(u32, &str)])] = &[(0, VIDEO), (1, BAD_FLAGS)];

    /// The made-up film's fingerprint and disc ID, as meta.json states them.
    const FINGERPRINT: &str = "0123456789ABCDEF0123456789ABCDEF";
    const DISC_ID: &str = "00112233445566778899AABBCCDDEEFF00112233";
    /// meta.json as crates/capture writes it.
    const META: &str = r#"{"volume_label": "MADE_UP_FILM", "format": "bluray", "fingerprint": "0123456789ABCDEF0123456789ABCDEF",
 "disc_id": "00112233445566778899AABBCCDDEEFF00112233", "file_count": 12, "total_bytes": 31000000000,
 "captured_unix": 1790000000}"#;
    /// TheDiscDB's `dischash` answer in the API's shape (spec 8.1, last bullet): a Movie with TMDb ID 6537 and one
    /// MainMovie title that matches scan title 0 by playlist, segment map, size and duration (8.3).
    const DISCHASH: &str = r#"{"content_hash": "0123456789ABCDEF0123456789ABCDEF", "format": "Blu-ray",
 "media": {"title": "Made Up Film", "full_title": "Made Up Film", "year": 2007, "type": "Movie",
           "external_ids": {"tmdb": "6537", "imdb": "tt0006537"}},
 "disc": {"index": 1, "name": "Blu-ray", "slug": "blu-ray"},
 "titles": [{"index": 0, "source_file": "00001.mpls", "segment_map": "1", "duration": "1:40:00", "size": 30000000000,
             "item": {"title": "Made Up Film", "type": "MainMovie"}}]}"#;
    /// The slim tmdb.json, with the keys of the recorded files: a Spanish film.
    const TMDB_SLIM: &str = r#"{"id": 6537, "imdb_id": "tt0006537", "title": "Made Up Film", "original_title": "Pelicula Inventada",
 "release_date": "2007-05-20", "original_language": "es", "external_ids": {"imdb_id": "tt0006537"},
 "fetched_at": "2026-10-05"}"#;
    /// lookup-status.txt as the recorder writes it: a byte-order mark, CRLF line ends, "<lookup> [<what>] <status>".
    const STATUS: &str = "\u{feff}dischash 200\r\ndiscid 404\r\ntmdb movie/6537 200\r\n";
    /// The pinned John Wick UHD log and its answers (corpus/thediscdb, corpus/thediscdb-api).
    const JOHN_WICK_UHD: &str = "thediscdb/movie/John Wick (2014)/4k-ultra-hd--blu-ray";
    const JOHN_WICK_UHD_API: &str = "76E63EBB5B66F73B0C37BFAB59B8ABA5";

    /// A bdmt file shaped like the recorded one (a byte-order mark, the disclib wrapper, one `<di:name>`).
    fn bdmt_xml(name: &str) -> String {
        format!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<disclib xmlns=\"urn:BDA:bdmv;disclib\">\r\n  \
             <di:discinfo xmlns:di=\"urn:BDA:bdmv;discinfo\">\r\n    <di:title>\r\n      <di:name>{name}</di:name>\r\n    \
             </di:title>\r\n  </di:discinfo>\r\n</disclib>"
        )
    }

    /// The made-up film's scan with these streams in title 0.
    fn film_scan(streams: &[(u32, &[(u32, &str)])]) -> String {
        scan_text_with_messages("2.0.0", false, FILM_DISC, &[(0, FILM_TITLE, streams)])
    }

    /// The made-up film's recording `name` under `tmp` with every file a recording holds.
    fn film_recording(tmp: &Scratch, name: &str) {
        tmp.write(&format!("{name}/scan.txt"), film_scan(FILM_STREAMS));
        tmp.write(&format!("{name}/meta.json"), META);
        tmp.write(&format!("{name}/{BDMT_DIR}/bdmt_eng.xml"), bdmt_xml("Made Up Film"));
        tmp.write(&format!("{name}/thediscdb-hash.json"), DISCHASH);
        tmp.write(&format!("{name}/thediscdb-discid.json"), "");
        tmp.write(&format!("{name}/tmdb.json"), TMDB_SLIM);
        tmp.write(&format!("{name}/lookup-status.txt"), STATUS);
    }

    /// The made-up film's recording `name` with its scan.txt only.
    fn scan_only(tmp: &Scratch, name: &str) {
        tmp.write(&format!("{name}/scan.txt"), film_scan(FILM_STREAMS));
    }

    /// plan_doc of the recording folder `name` under `tmp`, named as a path from `tmp`.
    fn doc_of(tmp: &Scratch, name: &str, options: &PlanOptions) -> Result<PlanDoc, Refused> {
        let ctx = Ctx::for_test(&tmp.0);
        let rec = resolve_recording(&ctx, None, name).expect("the recording folder is there");
        plan_doc(&ctx, &PlanSource::Recording(&rec), options)
    }

    /// The document of the recording `rec` under `tmp`, which must plan.
    fn planned(tmp: &Scratch, options: &PlanOptions) -> PlanDoc {
        doc_of(tmp, "rec", options).unwrap_or_else(|refused| panic!("{}", refused.line))
    }

    /// The refusal of the recording `rec` under `tmp`, which must not plan.
    fn refusal(tmp: &Scratch, options: &PlanOptions) -> Refused {
        match doc_of(tmp, "rec", options) {
            Ok(doc) => panic!("{} was planned", doc.slug),
            Err(refused) => refused,
        }
    }

    /// plan_doc of the scan file `path`, named from `tmp`.
    fn scan_file_doc(tmp: &Scratch, path: &str) -> PlanDoc {
        let ctx = Ctx::for_test(&tmp.0);
        plan_doc(&ctx, &PlanSource::ScanFile(Path::new(path)), &PlanOptions::default())
            .unwrap_or_else(|refused| panic!("{}", refused.line))
    }

    /// The made-up film's one planned title (spec 5's key `t00-00001`, the scan's attributes 9, 11 and 16).
    fn film_title(remembered: bool) -> PlannedTitle {
        PlannedTitle {
            key: "t00-00001".to_string(),
            title: 0,
            role: PlannedRole::Feature { edition: None, theatrical: true },
            seconds: Some(6000),
            size: Some(30_000_000_000),
            source_file: Some("00001.mpls".to_string()),
            suggested: false,
            remembered,
        }
    }

    /// The made-up film's TMDb identity.
    fn film_identity() -> TmdbIdentity {
        TmdbIdentity { kind: TmdbKind::Movie, id: 6537 }
    }

    /// A lookup file that is there, with its answer word.
    fn found(path: &str, answer: &str) -> LookupFile {
        LookupFile { path: Some(path.to_string()), answer: answer.to_string() }
    }

    /// lookup-status.txt's lines as the document's map.
    fn statuses_of(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(name, status)| (name.to_string(), status.to_string())).collect()
    }

    /// The notes of a plan, without their details.
    fn notes_of(plan: &Plan) -> Vec<Note> {
        plan.notes.iter().map(|noted| noted.note).collect()
    }

    /// A file of corpus/ by its path below it.
    fn corpus(relative: &str) -> Vec<u8> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus").join(relative);
        fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    const PENDING_TMDB: &str = "the TMDb lookup is pending";

    fn rec_key(tmp: &Scratch, file: &str) -> (Recording, PathKey) {
        let rec = resolve_recording(&Ctx::for_test(&tmp.0), None, "rec").unwrap();
        let key = rec.dir.join(file);
        (rec, key)
    }

    #[test]
    fn a_dischash_200_that_is_no_disc_is_a_miss_for_plan() {
        let tmp = Scratch::new("plan-s46-dischash");
        film_recording(&tmp, "rec");
        let cases: [(&str, Option<&str>, &str); 9] = [
            (r#"{"errors": "x"}"#, Some("200"), "miss"),
            (r#"{"titles": []}"#, Some("200"), "miss"),
            ("", Some("200"), "miss"),
            (DISCHASH, Some("200"), "hit"),
            ("not json", Some("200"), "failed"),
            (DISCHASH, Some("404"), "miss"),
            (DISCHASH, None, "n/a"),
            (DISCHASH, Some("000"), "failed"),
            (DISCHASH, Some("unparsed"), "failed"),
        ];
        for (body, status, word) in cases {
            tmp.write("rec/thediscdb-hash.json", body);
            let (rec, key) = rec_key(&tmp, "thediscdb-hash.json");
            assert_eq!(discdb_answer(&rec.tree, &key, status, false), word, "{body:?} {status:?}");
        }
        let (rec, absent) = rec_key(&tmp, "absent.json");
        assert_eq!(discdb_answer(&rec.tree, &absent, Some("200"), false), "failed");
        // Through plan: S46's miss leaves TheDiscDB answered, not pending.
        tmp.write("rec/thediscdb-hash.json", r#"{"errors": "x"}"#);
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.inputs.discdb_hash, found("rec/thediscdb-hash.json", "miss"));
        assert!(!doc.plan.identity.lookup_pending, "{:?}", doc.plan.identity.evidence);
    }

    #[test]
    fn an_empty_discid_200_is_a_miss_for_plan() {
        let tmp = Scratch::new("plan-s46-discid");
        film_recording(&tmp, "rec");
        for (body, word) in [("", "miss"), ("[]", "miss"), (r#"{"x": 1}"#, "failed")] {
            tmp.write("rec/thediscdb-discid.json", body);
            let (rec, key) = rec_key(&tmp, "thediscdb-discid.json");
            assert_eq!(discdb_answer(&rec.tree, &key, Some("200"), true), word, "{body:?}");
        }
        tmp.write("rec/thediscdb-discid.json", &format!("[{DISCHASH}]"));
        let (rec, key) = rec_key(&tmp, "thediscdb-discid.json");
        assert_eq!(discdb_answer(&rec.tree, &key, Some("200"), true), "hit");
        tmp.write("rec/thediscdb-discid.json", "");
        tmp.write("rec/lookup-status.txt", "dischash 200\ndiscid 200\ntmdb movie/6537 200\n");
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.inputs.discdb_discid, found("rec/thediscdb-discid.json", "miss"));
        assert!(!doc.plan.identity.lookup_pending, "{:?}", doc.plan.identity.evidence);
    }

    #[test]
    fn a_pending_search_word_makes_tmdb_pending_for_plan() {
        let tmp = Scratch::new("plan-search-words");
        film_recording(&tmp, "rec");
        for (line, pending) in [
            ("search 000", true),
            ("search-tagged 503", true),
            ("search-entry unparsed", true),
            ("search 429", true),
            ("search 404", false),
            ("search 200", false),
        ] {
            tmp.write("rec/lookup-status.txt", &format!("dischash 200\ndiscid 404\ntmdb movie/6537 200\n{line}\n"));
            let doc = planned(&tmp, &PlanOptions::default());
            assert_eq!(doc.inputs.tmdb, found("rec/tmdb.json", "hit"), "{line}");
            assert_eq!(doc.plan.identity.lookup_pending, pending, "{line}");
            assert_eq!(doc.plan.identity.evidence.iter().any(|s| s == PENDING_TMDB), pending, "{line}");
        }
    }

    #[test]
    fn a_pending_season_word_makes_tmdb_pending_for_plan() {
        let tmp = Scratch::new("plan-season-words");
        film_recording(&tmp, "rec");
        for (line, pending) in [("season-2 000", true), ("season-1 500", true), ("season-7 404", false), ("season-1 200", false)] {
            tmp.write("rec/lookup-status.txt", &format!("dischash 200\ndiscid 404\ntmdb movie/6537 200\n{line}\n"));
            assert_eq!(planned(&tmp, &PlanOptions::default()).plan.identity.lookup_pending, pending, "{line}");
        }
    }

    /// T42-R15: the `tmdb-replaced` line (sentence 16) is not the record's line, so it changes no pending flag and no
    /// answer: the plan is the one without it, whatever the line's word.
    #[test]
    fn a_replaced_record_line_changes_no_pending_flag() {
        let tmp = Scratch::new("plan-replaced-line");
        film_recording(&tmp, "rec");
        for (record_line, pending) in [("tmdb movie/6537 200", false), ("tmdb movie/6537 000", true)] {
            let status = format!("dischash 200\ndiscid 404\n{record_line}\n");
            tmp.write("rec/lookup-status.txt", &status);
            let without = planned(&tmp, &PlanOptions::default());
            for replaced in ["tmdb-replaced movie/900302 200", "tmdb-replaced tv/900301 000"] {
                tmp.write("rec/lookup-status.txt", &format!("{status}{replaced}\n"));
                let with = planned(&tmp, &PlanOptions::default());
                assert_eq!(with.plan.identity.lookup_pending, pending, "{record_line} {replaced}");
                assert_eq!(with.inputs.tmdb, without.inputs.tmdb, "{record_line} {replaced}");
                assert_eq!(with.plan, without.plan, "{record_line} {replaced}");
            }
        }
    }

    /// SR8 unchanged: a given search page or record answers its own lookup only, never another TMDb lookup's.
    #[test]
    fn a_given_tmdb_search_file_does_not_clear_a_pending_search() {
        let tmp = Scratch::new("plan-search-given");
        film_recording(&tmp, "rec");
        tmp.write("rec/lookup-status.txt", "dischash 200\ndiscid 404\ntmdb movie/6537 200\nsearch 000\n");
        tmp.write("search.json", search_json(&[("movie", 6537, "Made Up Film", "Pelicula Inventada", "2007-05-20")]));
        tmp.write("movie.json", tmdb_movie_json(6537, "Made Up Film", "Pelicula Inventada", "2007-05-20", "es", Some(100)));
        let search = PlanOptions { tmdb_search: Some(PathBuf::from("search.json")), ..PlanOptions::default() };
        assert!(planned(&tmp, &search).plan.identity.lookup_pending);
        let both = PlanOptions { tmdb_record: Some(PathBuf::from("movie.json")), ..search };
        let doc = planned(&tmp, &both);
        assert!(doc.plan.identity.lookup_pending);
        assert!(doc.plan.identity.evidence.iter().any(|s| s == PENDING_TMDB), "{:?}", doc.plan.identity.evidence);
    }

    enum Ans {
        Status(u16, String),
        Fail(TransportError),
    }

    /// Design part 7.1, T16-r1: dev reads a folder the chain wrote as the book reads itself.
    #[test]
    fn plan_over_an_engine_job_folder_flags_lookups_as_the_book_does() {
        let name = disc_name(Some("Made Up Film"), Some("MADE_UP_FILM")).unwrap();
        let record = tmdb_movie_json(6537, "Made Up Film", "Pelicula Inventada", "2007-05-20", "es", Some(100));
        let page = search_json(&[("movie", 6537, "Made Up Film", "Pelicula Inventada", "2007-05-20")]);
        let empty = search_json(&[]);
        let ok = |body: &str| Ans::Status(200, body.to_string());
        // (case, dischash, search, record, the book's pending)
        let cases = [
            ("all answered", ok(DISCHASH), ok(&page), ok(&record), (false, false)),
            ("S46 miss", ok(r#"{"errors": "x"}"#), ok(&empty), ok(&record), (false, false)),
            ("TheDiscDB 503", Ans::Status(503, String::new()), ok(&empty), ok(&record), (true, false)),
            ("search timeout", ok(DISCHASH), Ans::Fail(TransportError::Timeout), ok(&record), (false, true)),
            ("search 429", ok(DISCHASH), Ans::Status(429, String::new()), ok(&record), (false, true)),
            ("record 500", ok(DISCHASH), ok(&page), Ans::Status(500, String::new()), (false, true)),
        ];
        for (case, hash, search, rec_answer, expected) in cases {
            let tmp = Scratch::new("plan-book-equivalence");
            tmp.write("rec/scan.txt", film_scan(FILM_STREAMS));
            tmp.write("rec/meta.json", META);
            tmp.write(&format!("rec/{BDMT_DIR}/bdmt_eng.xml"), bdmt_xml("Made Up Film"));
            let http = RecordedTransport::new();
            let identity = TmdbIdentity { kind: TmdbKind::Movie, id: 6537 };
            for (url, answer) in
                [(dischash_url(FINGERPRINT), hash), (search_url(&name.cleaned), search), (record_url(identity), rec_answer)]
            {
                match answer {
                    Ans::Status(code, body) => http.answer(&url, code, body.as_bytes()),
                    Ans::Fail(error) => http.fail(&url, error),
                }
            }
            http.answer(&discid_url(DISC_ID), 404, b"");
            let mut book = LookupBook::default();
            let inputs = ChainInputs {
                fingerprint: FINGERPRINT.to_string(),
                disc_id: Some(DISC_ID.to_string()),
                name: Some(name.clone()),
                remembered: None,
                reviewed: None,
                kind: None,
                plan_seasons: Vec::new(),
            };
            let dir = tmp.0.join("rec");
            run_round(&http, Some("token-sentinel-5d2e"), &mut book, &inputs, "2026-10-13", &mut |file: SavedFile| {
                fs::write(dir.join(&file.name), &file.bytes).unwrap()
            });
            assert_eq!(book.pending(), expected, "{case}: the case's own premise");
            let (rec, _) = rec_key(&tmp, "scan.txt");
            let found = recording_inputs(&rec).unwrap_or_else(|refused| panic!("{case}: {}", refused.line));
            assert_eq!((found.discdb_pending, found.tmdb_pending || found.other_tmdb_pending), expected, "{case}");
            // The engine's replay (file_phase::replay_options): the folder's tmdb-search.json and tmdb-record.json given.
            let given = |file: &str| Some(dir.join(file)).filter(|path| path.is_file());
            let replay =
                PlanOptions { tmdb_search: given("tmdb-search.json"), tmdb_record: given("tmdb-record.json"), ..PlanOptions::default() };
            let doc = doc_of(&tmp, "rec", &replay).unwrap_or_else(|refused| panic!("{case}: {}", refused.line));
            assert_eq!(doc.plan.identity.lookup_pending, expected.0 || expected.1, "{case}");
        }
    }

    #[test]
    fn a_recording_with_every_lookup_file_is_planned_from_thediscdb_and_its_tmdb_record() {
        let tmp = Scratch::new("plan-full");
        film_recording(&tmp, "rec");
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.slug, "rec");
        assert_eq!(
            doc.inputs,
            PlanInputsSummary {
                scan: "rec/scan.txt".to_string(),
                fingerprint: Some(FINGERPRINT.to_string()),
                disc_id: Some(DISC_ID.to_string()),
                bdmt: Some("rec/nav/BDMV/META/DL/bdmt_eng.xml".to_string()),
                meta: true,
                discdb_hash: found("rec/thediscdb-hash.json", "hit"),
                discdb_discid: found("rec/thediscdb-discid.json", "miss"),
                tmdb: found("rec/tmdb.json", "hit"),
                tmdb_search: None,
                tmdb_record: None,
                lookup_status: statuses_of(&[("dischash", "200"), ("discid", "404"), ("tmdb", "200")]),
                remembered: None,
            }
        );
        assert_eq!(doc.settings, Settings::default());
        assert_eq!(doc.settings_problems, Settings::default().validate());
        let plan = &doc.plan;
        // 8.1 step 3: TheDiscDB knows the fingerprint (the disc ID answered 404); title, year and original language
        // come from tmdb.json, the record of the same TMDb ID.
        assert_eq!(
            (plan.identity.step, plan.identity.confidence, plan.identity_confidence),
            (IdentityStep::DiscdbOne, 0.95, 0.95)
        );
        assert_eq!(plan.identity.tmdb, Some(film_identity()));
        assert_eq!((plan.identity.title.as_deref(), plan.identity.year), (Some("Made Up Film"), Some(2007)));
        assert_eq!(plan.identity.original_language.as_deref(), Some("es"));
        assert_eq!((plan.identity.review, plan.identity.lookup_pending), (None, false));
        // 8.2: TheDiscDB states the kind; 8.3 rule 1: its MainMovie reconciles with scan title 0.
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        assert_eq!(plan.titles, vec![film_title(false)]);
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Database));
        assert_eq!(plan.evidence.discdb_matches, vec![DiscDbMatch { discdb_index: 0, title: 0 }]);
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!(notes_of(plan), Vec::<Note>::new());
        // R4: English and the original language, Spanish.
        assert_eq!(plan.wanted, wanted_languages(Some("es")));
        assert_eq!(plan.wanted.original, vec!["spa".to_string()]);
        assert_eq!(plan.session, None);
        let name = plan.evidence.name.as_ref().expect("the bdmt file names the disc");
        assert_eq!((name.raw.as_str(), name.source), ("Made Up Film", NameSource::Bdmt));
    }

    #[test]
    fn an_absent_lookup_file_is_not_an_error_and_its_lookup_was_not_made() {
        let tmp = Scratch::new("plan-bare");
        scan_only(&tmp, "rec");
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(
            doc.inputs,
            PlanInputsSummary {
                scan: "rec/scan.txt".to_string(),
                fingerprint: None,
                disc_id: None,
                bdmt: None,
                meta: false,
                discdb_hash: not_made(),
                discdb_discid: not_made(),
                tmdb: not_made(),
                tmdb_search: None,
                tmdb_record: None,
                lookup_status: BTreeMap::new(),
                remembered: None,
            }
        );
        let plan = &doc.plan;
        // 8.1 step 6: no answer and no search, so nothing is known (0, identity_unknown).
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Nothing, 0.0));
        assert_eq!((plan.identity.tmdb, plan.identity.review), (None, Some(ReviewReason::IdentityUnknown)));
        // 8.2's default kind and 8.3 rule 3.5's one rival at 0.85, which still rips directly (0.85 >= 0.85).
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!(plan.titles, vec![film_title(false)]);
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown]);
        // A Blu-ray that reached rule 2 without MSG:3344: the note records why the label rule did not apply (10.2).
        assert_eq!(notes_of(plan), vec![Note::LabelRuleUnavailable]);
        assert_eq!(plan.wanted, wanted_languages(None));
        let name = plan.evidence.name.as_ref().expect("the volume label names the disc");
        assert_eq!((name.raw.as_str(), name.source), ("MADE_UP_FILM", NameSource::VolumeLabel));
    }

    #[test]
    fn a_meta_json_that_does_not_parse_exits_2() {
        let tmp = Scratch::new("plan-bad-meta");
        film_recording(&tmp, "rec");
        tmp.write("rec/meta.json", "{\"fingerprint\": 7}");
        let refused = refusal(&tmp, &PlanOptions::default());
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("rec/meta.json: invalid type: integer `7`, expected a string"), "{}", refused.line);
    }

    #[test]
    fn a_dischash_answer_that_does_not_parse_exits_2() {
        let tmp = Scratch::new("plan-bad-hash");
        film_recording(&tmp, "rec");
        tmp.write("rec/thediscdb-hash.json", "{\"titles\": [");
        let refused = refusal(&tmp, &PlanOptions::default());
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("rec/thediscdb-hash.json: "), "{}", refused.line);
    }

    #[test]
    fn a_discid_answer_that_is_not_an_array_exits_2() {
        let tmp = Scratch::new("plan-bad-discid");
        film_recording(&tmp, "rec");
        tmp.write("rec/thediscdb-discid.json", DISCHASH);
        // The disc ID lookup answered 200, so its file is parsed (a 404's body is not).
        tmp.write("rec/lookup-status.txt", "dischash 200\ndiscid 200\ntmdb movie/6537 200\n");
        let refused = refusal(&tmp, &PlanOptions::default());
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("rec/thediscdb-discid.json: "), "{}", refused.line);
        assert!(refused.line.contains("expected a sequence"), "{}", refused.line);
    }

    #[test]
    fn a_tmdb_json_without_a_title_or_a_name_exits_2() {
        let tmp = Scratch::new("plan-bad-tmdb");
        film_recording(&tmp, "rec");
        tmp.write("rec/tmdb.json", r#"{"id": 6537, "fetched_at": "2026-10-05"}"#);
        assert_eq!(
            refusal(&tmp, &PlanOptions::default()),
            Refused {
                code: 2,
                line: "rec/tmdb.json: the record has neither a title (a movie) nor a name (a TV show)".to_string()
            }
        );
    }

    #[test]
    fn a_failed_lookup_is_planned_as_pending() {
        let tmp = Scratch::new("plan-pending");
        // TheDiscDB answered 503 and TMDb 500: neither answer is in (8.1 "the lookup is recorded as pending").
        scan_only(&tmp, "rec");
        tmp.write("rec/lookup-status.txt", "dischash 503\ntmdb movie/6537 500\n");
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.inputs.discdb_hash, LookupFile { path: None, answer: "failed".to_string() });
        assert_eq!(doc.inputs.discdb_discid, not_made());
        assert_eq!(doc.inputs.tmdb, LookupFile { path: None, answer: "failed".to_string() });
        assert!(doc.plan.identity.lookup_pending);
        assert_eq!(
            doc.plan.identity.evidence[..2],
            ["the TheDiscDB lookup is pending".to_string(), "the TMDb lookup is pending".to_string()]
        );
        // Planning proceeds on structure alone: the step is the one the answers in hand reach.
        assert_eq!(doc.plan.identity.step, IdentityStep::Nothing);
        assert_eq!((doc.plan.title_confidence, doc.plan.mode), (0.85, Mode::Direct));
        // A failed disc ID lookup leaves TheDiscDB pending too.
        scan_only(&tmp, "rec2");
        tmp.write("rec2/lookup-status.txt", "dischash 404\ndiscid 429\n");
        let doc = doc_of(&tmp, "rec2", &PlanOptions::default()).unwrap();
        assert_eq!(doc.inputs.discdb_hash, LookupFile { path: None, answer: "miss".to_string() });
        assert_eq!(doc.inputs.discdb_discid, LookupFile { path: None, answer: "failed".to_string() });
        assert!(doc.plan.identity.lookup_pending);
        // A recording whose lookups all answered is not pending.
        film_recording(&tmp, "rec3");
        assert!(!doc_of(&tmp, "rec3", &PlanOptions::default()).unwrap().plan.identity.lookup_pending);
    }

    #[test]
    fn a_tmdb_record_file_clears_the_pending_flag_of_a_failed_tmdb_lookup() {
        let tmp = Scratch::new("plan-record-clears-pending");
        // SR8: tmdb.json is there but TMDb answered 500, so the lookup failed and the job is pending.
        film_recording(&tmp, "rec");
        tmp.write("rec/lookup-status.txt", "dischash 200\ndiscid 404\ntmdb movie/6537 500\n");
        tmp.write("movie.json", tmdb_movie_json(6537, "Made Up Film", "Pelicula Inventada", "2007-05-20", "fr", Some(100)));
        let pending = planned(&tmp, &PlanOptions::default());
        assert_eq!(pending.inputs.tmdb, found("rec/tmdb.json", "failed"));
        assert!(pending.plan.identity.lookup_pending, "the regression guard: without the option the lookup is pending");
        assert!(pending.plan.identity.evidence.iter().any(|s| s == "the TMDb lookup is pending"), "{:?}", pending.plan.identity.evidence);
        // A record the owner gives replaces the lookup's answer, so the TMDb lookup is no longer pending; the answer
        // word of tmdb.json stays what the status line says.
        let doc = planned(&tmp, &PlanOptions { tmdb_record: Some(PathBuf::from("movie.json")), ..PlanOptions::default() });
        assert_eq!(doc.inputs.tmdb, found("rec/tmdb.json", "failed"));
        assert!(!doc.plan.identity.lookup_pending);
        assert!(!doc.plan.identity.evidence.iter().any(|s| s == "the TMDb lookup is pending"), "{:?}", doc.plan.identity.evidence);
        assert_eq!(doc.plan.identity.original_language.as_deref(), Some("fr"));
        // A failed TheDiscDB lookup keeps the job pending whatever record is given (SR8). Without TheDiscDB's answer the
        // plan has no TMDb identity, so the record is not the planned identity's and the TMDb lookup stays pending too
        // (G3).
        tmp.write("rec/lookup-status.txt", "dischash 500\ndiscid 404\ntmdb movie/6537 500\n");
        let doc = planned(&tmp, &PlanOptions { tmdb_record: Some(PathBuf::from("movie.json")), ..PlanOptions::default() });
        assert!(doc.plan.identity.lookup_pending);
        assert_eq!(doc.plan.identity.tmdb, None);
        assert!(doc.plan.identity.evidence.iter().any(|s| s == "the TheDiscDB lookup is pending"), "{:?}", doc.plan.identity.evidence);
        assert!(doc.plan.identity.evidence.iter().any(|s| s == "the TMDb lookup is pending"), "{:?}", doc.plan.identity.evidence);
    }

    #[test]
    fn a_tmdb_record_for_another_identity_leaves_the_failed_lookup_pending() {
        // G3: TheDiscDB names movie 6537 and its TMDb lookup failed. A record for movie 999 is not the planned
        // identity's, so `plan::plan` drops it, and the job stays pending until 6537's record is in hand.
        let tmp = Scratch::new("plan-other-record-pending");
        film_recording(&tmp, "rec");
        tmp.write("rec/lookup-status.txt", "dischash 200\ndiscid 404\ntmdb movie/6537 500\n");
        tmp.write("other.json", tmdb_movie_json(999, "Another Film", "Otro Film", "2001-01-01", "fr", Some(90)));
        let doc = planned(&tmp, &PlanOptions { tmdb_record: Some(PathBuf::from("other.json")), ..PlanOptions::default() });
        assert_eq!(doc.inputs.tmdb_record.as_deref(), Some("other.json"));
        assert!(doc.plan.identity.lookup_pending);
        assert!(doc.plan.identity.evidence.iter().any(|s| s == "the TMDb lookup is pending"), "{:?}", doc.plan.identity.evidence);
        // The planned identity is still TheDiscDB's movie 6537, and the other record lends it nothing (J14).
        assert_eq!(doc.plan.identity.tmdb, Some(film_identity()));
        assert_eq!(doc.plan.identity.original_language, None);
    }

    #[test]
    fn the_tmdb_answer_word_follows_the_lookup_status() {
        // No status line: the lookup was not made, whatever is on disk.
        assert_eq!(tmdb_answer(None, false), "n/a");
        assert_eq!(tmdb_answer(None, true), "n/a");
        // 404: TMDb has no such record.
        assert_eq!(tmdb_answer(Some("404"), false), "miss");
        // 200 with the record read; 200 without it, or any other status (a network error, a rate limit).
        assert_eq!(tmdb_answer(Some("200"), true), "hit");
        assert_eq!(tmdb_answer(Some("200"), false), "failed");
        assert_eq!(tmdb_answer(Some("500"), false), "failed");
        assert_eq!(tmdb_answer(Some("429"), true), "failed");
    }

    #[test]
    fn an_error_body_of_a_failed_or_missed_lookup_is_not_parsed() {
        let tmp = Scratch::new("plan-error-bodies");
        film_recording(&tmp, "rec");
        // The recorder keeps the body of every status (curl -o): a rate-limited disc ID lookup leaves the server's
        // text, and a TMDb 404 leaves TMDb's error object. Neither is parsed (8.1: a failed lookup is pending, a 404
        // is a miss), and planning goes on with TheDiscDB's fingerprint answer.
        tmp.write("rec/thediscdb-discid.json", "rate limited");
        tmp.write(
            "rec/tmdb.json",
            r#"{"success": false, "status_code": 34, "status_message": "The resource you requested could not be found."}"#,
        );
        tmp.write("rec/lookup-status.txt", "dischash 200\ndiscid 429\ntmdb movie/6537 404\n");
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.inputs.discdb_discid, found("rec/thediscdb-discid.json", "failed"));
        assert_eq!(doc.inputs.tmdb, found("rec/tmdb.json", "miss"));
        assert!(doc.plan.identity.lookup_pending);
        assert_eq!((doc.plan.identity.step, doc.plan.identity.original_language.clone()), (IdentityStep::DiscdbOne, None));
    }

    #[test]
    fn a_disc_id_answer_alone_identifies_the_disc_with_its_first_record_that_has_titles() {
        let tmp = Scratch::new("plan-discid");
        scan_only(&tmp, "rec");
        tmp.write("rec/thediscdb-discid.json", format!("[{{\"titles\": []}}, {DISCHASH}]"));
        tmp.write("rec/lookup-status.txt", "discid 200\n");
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.inputs.discdb_hash, not_made());
        assert_eq!(doc.inputs.discdb_discid, found("rec/thediscdb-discid.json", "hit"));
        let plan = &doc.plan;
        // 8.1 step 3 by disc ID: TheDiscDB's media gives the title and year; no TMDb record, so no original language.
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::DiscdbOne, 0.95));
        assert_eq!(plan.identity.tmdb, Some(film_identity()));
        assert_eq!((plan.identity.title.as_deref(), plan.identity.year), (Some("Made Up Film"), Some(2007)));
        assert_eq!(plan.identity.original_language, None);
        assert_eq!(plan.titles, vec![film_title(false)]);
        assert_eq!((plan.evidence.title_rule, plan.title_confidence), (Some(TitleRule::Database), 0.98));
        assert!(
            plan.evidence
                .sentences
                .contains(&"TheDiscDB's record by disc ID is matched against the scan: 1 titles match".to_string()),
            "{:?}",
            plan.evidence.sentences
        );
    }

    #[test]
    fn both_thediscdb_answers_identify_the_disc_at_0_99() {
        let tmp = Scratch::new("plan-both");
        film_recording(&tmp, "rec");
        tmp.write("rec/thediscdb-discid.json", format!("[{DISCHASH}]"));
        tmp.write("rec/lookup-status.txt", "dischash 200\ndiscid 200\ntmdb movie/6537 200\n");
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.inputs.discdb_discid, found("rec/thediscdb-discid.json", "hit"));
        // 8.1 step 2: both records, the same TMDb ID.
        assert_eq!(
            (doc.plan.identity.step, doc.plan.identity.confidence, doc.plan.identity_confidence),
            (IdentityStep::DiscdbBoth, 0.99, 0.99)
        );
        assert_eq!(doc.plan.identity.tmdb, Some(film_identity()));
        assert_eq!(doc.plan.reviews, Vec::<ReviewReason>::new());
    }

    #[test]
    fn the_english_bdmt_file_names_the_disc_before_the_volume_label() {
        let tmp = Scratch::new("plan-bdmt");
        // Spec 8.1: the bdmt disc name, English first.
        film_recording(&tmp, "rec");
        tmp.write(&format!("rec/{BDMT_DIR}/bdmt_fra.xml"), bdmt_xml("Film Invente"));
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.inputs.bdmt.as_deref(), Some("rec/nav/BDMV/META/DL/bdmt_eng.xml"));
        let name = doc.plan.evidence.name.expect("named");
        assert_eq!((name.raw.as_str(), name.source), ("Made Up Film", NameSource::Bdmt));
        // Without an English file, the first of the others in name order.
        film_recording(&tmp, "rec2");
        fs::remove_file(tmp.0.join("rec2").join(BDMT_DIR).join("bdmt_eng.xml")).unwrap();
        tmp.write(&format!("rec2/{BDMT_DIR}/bdmt_fra.xml"), bdmt_xml("Film Invente"));
        tmp.write(&format!("rec2/{BDMT_DIR}/bdmt_deu.xml"), bdmt_xml("Erfundener Film"));
        let doc = doc_of(&tmp, "rec2", &PlanOptions::default()).unwrap();
        assert_eq!(doc.inputs.bdmt.as_deref(), Some("rec2/nav/BDMV/META/DL/bdmt_deu.xml"));
        let name = doc.plan.evidence.name.expect("named");
        assert_eq!((name.raw.as_str(), name.source), ("Erfundener Film", NameSource::Bdmt));
        // A bdmt file without a name element is read, and the volume label names the disc.
        film_recording(&tmp, "rec3");
        tmp.write(&format!("rec3/{BDMT_DIR}/bdmt_eng.xml"), "<disclib></disclib>");
        let doc = doc_of(&tmp, "rec3", &PlanOptions::default()).unwrap();
        assert_eq!(doc.inputs.bdmt.as_deref(), Some("rec3/nav/BDMV/META/DL/bdmt_eng.xml"));
        let name = doc.plan.evidence.name.expect("named");
        assert_eq!((name.raw.as_str(), name.source), ("MADE_UP_FILM", NameSource::VolumeLabel));
        // A META/DL folder without a bdmt file: none read.
        scan_only(&tmp, "rec4");
        tmp.write(&format!("rec4/{BDMT_DIR}/notes.txt"), "not a bdmt file");
        let doc = doc_of(&tmp, "rec4", &PlanOptions::default()).unwrap();
        assert_eq!(doc.inputs.bdmt, None);
        assert_eq!(doc.plan.evidence.name.map(|name| name.source), Some(NameSource::VolumeLabel));
    }

    #[test]
    fn a_bare_scan_file_takes_its_thediscdb_answer_from_the_pinned_json_beside_it() {
        let tmp = Scratch::new("plan-pinned");
        // No repository root above the scratch folder: the API answers are out of reach.
        assert_eq!(repo_root(&tmp.0), None, "the scratch folder must not be inside a Cargo workspace");
        for name in ["disc01.txt", "disc01.json"] {
            tmp.write(name, corpus(&format!("{JOHN_WICK_UHD}/{name}")));
        }
        let doc = scan_file_doc(&tmp, "disc01.txt");
        assert_eq!(doc.slug, "disc01.txt");
        assert_eq!(
            doc.inputs,
            PlanInputsSummary {
                scan: "disc01.txt".to_string(),
                fingerprint: Some(JOHN_WICK_UHD_API.to_string()),
                disc_id: None,
                bdmt: None,
                meta: false,
                discdb_hash: found("disc01.json", "hit"),
                discdb_discid: not_made(),
                tmdb: not_made(),
                tmdb_search: None,
                tmdb_record: None,
                lookup_status: BTreeMap::new(),
                remembered: None,
            }
        );
        let plan = &doc.plan;
        // Open point 26: the pinned form has no media, so no TMDb ID and no kind: the identity stops at step 6, the
        // kind is 8.2's default, and rule 1 still plans the MainMovie item.
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Nothing, 0.0));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Database));
        assert_eq!(
            plan.titles,
            vec![PlannedTitle {
                key: "t00-00001".to_string(),
                title: 0,
                role: PlannedRole::Feature { edition: None, theatrical: true },
                seconds: Some(6073),
                size: Some(67_757_930_496),
                source_file: Some("00001.mpls".to_string()),
                suggested: false,
                remembered: false,
            }]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown]);
        assert_eq!(notes_of(plan), Vec::<Note>::new());
    }

    #[test]
    fn a_bare_scan_file_prefers_the_api_answer_of_its_fingerprint_under_the_repository_root() {
        let tmp = Scratch::new("plan-api");
        tmp.write("Cargo.toml", "[workspace]\nmembers = []\n");
        let api = format!("thediscdb-api/dischash-{JOHN_WICK_UHD_API}.json");
        tmp.write(&format!("corpus/{api}"), corpus(&api));
        for name in ["disc01.txt", "disc01.json"] {
            tmp.write(&format!("logs/{name}"), corpus(&format!("{JOHN_WICK_UHD}/{name}")));
        }
        let doc = scan_file_doc(&tmp, "logs/disc01.txt");
        assert_eq!(doc.inputs.scan, "logs/disc01.txt");
        assert_eq!(doc.inputs.fingerprint.as_deref(), Some(JOHN_WICK_UHD_API));
        assert_eq!(
            doc.inputs.discdb_hash,
            found(&format!("corpus/thediscdb-api/dischash-{JOHN_WICK_UHD_API}.json"), "hit")
        );
        // The API answer carries media: 8.1 step 3 with the movie 245891, and TheDiscDB states the kind.
        let plan = &doc.plan;
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::DiscdbOne, 0.95));
        assert_eq!(plan.identity.tmdb, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 245891 }));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
    }

    #[test]
    fn a_bare_scan_file_without_hsh_lines_reads_only_the_json_beside_it() {
        let tmp = Scratch::new("plan-film-file");
        tmp.write("film.txt", film_scan(FILM_STREAMS));
        // No HSH line: no fingerprint, and without film.json no answer.
        let doc = scan_file_doc(&tmp, "film.txt");
        assert_eq!((doc.inputs.fingerprint.clone(), doc.inputs.discdb_hash.clone()), (None, not_made()));
        assert_eq!((doc.plan.identity.step, doc.plan.title_confidence), (IdentityStep::Nothing, 0.85));
        // The answer beside it has the scan file's stem.
        tmp.write("film.json", DISCHASH);
        let doc = scan_file_doc(&tmp, "film.txt");
        assert_eq!(doc.inputs.discdb_hash, found("film.json", "hit"));
        assert_eq!((doc.plan.identity.step, doc.plan.identity.tmdb), (IdentityStep::DiscdbOne, Some(film_identity())));
        assert_eq!((doc.plan.kind_source, doc.plan.title_confidence), (KindSource::Discdb, 0.98));
        assert_eq!(doc.plan.titles, vec![film_title(false)]);
    }

    #[test]
    fn a_settings_file_replaces_the_defaults_and_its_problems_are_printed_with_the_plan() {
        let tmp = Scratch::new("plan-settings");
        film_recording(&tmp, "rec");
        // Spec 14's defaults: auto_threshold 0.85, so the 0.98 title confidence rips directly; keep_tuning_evidence is
        // off, so the defaults raise no problem.
        let doc = planned(&tmp, &PlanOptions::default());
        assert_eq!(doc.settings.auto_threshold, 0.85);
        assert_eq!(doc.settings_problems, Vec::<SettingsProblem>::new());
        assert_eq!((doc.plan.title_confidence, doc.plan.mode), (0.98, Mode::Direct));
        // A file naming two keys: every other key keeps its default, no problem is left, and 0.98 is below the bar, so
        // the film's one candidate is ripped directly (design part 8.1).
        tmp.write("valid.json", r#"{"auto_threshold": 0.99, "tuning_root": "D:\\lazymkv\\tuning"}"#);
        let doc = planned(&tmp, &PlanOptions { settings: Some(PathBuf::from("valid.json")), ..PlanOptions::default() });
        assert_eq!(
            doc.settings,
            Settings {
                auto_threshold: 0.99,
                tuning_root: Some("D:\\lazymkv\\tuning".to_string()),
                ..Settings::default()
            }
        );
        assert_eq!(doc.settings_problems, Vec::<SettingsProblem>::new());
        assert_eq!((doc.plan.title_confidence, doc.plan.mode), (0.98, Mode::Direct));
        // A file whose only problem is validate's: printed, and the plan is made with those settings.
        tmp.write("unset.json", r#"{"auto_threshold": 0.99, "keep_tuning_evidence": true}"#);
        let doc = planned(&tmp, &PlanOptions { settings: Some(PathBuf::from("unset.json")), ..PlanOptions::default() });
        assert_eq!(doc.settings.auto_threshold, 0.99);
        let keys: Vec<&str> = doc.settings_problems.iter().map(|problem| problem.key.as_str()).collect();
        assert_eq!(keys, vec!["tuning_root"]);
        assert_eq!(doc.plan.mode, Mode::Direct);
    }

    #[test]
    fn a_settings_file_with_an_unknown_key_or_a_wrong_type_exits_2() {
        let tmp = Scratch::new("plan-bad-settings");
        film_recording(&tmp, "rec");
        let with = |file: &str| PlanOptions { settings: Some(PathBuf::from(file)), ..PlanOptions::default() };
        tmp.write("unknown.json", r#"{"bogus_key": 1}"#);
        let refused = refusal(&tmp, &with("unknown.json"));
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("unknown.json: bogus_key: unknown field `bogus_key`"), "{}", refused.line);
        tmp.write("wrong.json", r#"{"auto_threshold": "high"}"#);
        let refused = refusal(&tmp, &with("wrong.json"));
        assert_eq!(refused.code, 2);
        assert!(
            refused.line.starts_with("wrong.json: auto_threshold: invalid type: string \"high\", expected f64"),
            "{}",
            refused.line
        );
        tmp.write("list.json", "[1]");
        assert_eq!(
            refusal(&tmp, &with("list.json")),
            Refused { code: 2, line: "list.json: a settings file is one JSON object of spec 14's keys".to_string() }
        );
        // serde alone would read [] as a sequence into the defaults; from_json refuses it.
        tmp.write("empty.json", "[]");
        assert_eq!(
            refusal(&tmp, &with("empty.json")),
            Refused { code: 2, line: "empty.json: a settings file is one JSON object of spec 14's keys".to_string() }
        );
    }

    #[test]
    fn tmdb_search_and_record_files_identify_a_disc_thediscdb_does_not_know() {
        let tmp = Scratch::new("plan-search");
        scan_only(&tmp, "rec");
        tmp.write("search.json", search_json(&[("movie", 6537, "Made Up Film", "Pelicula Inventada", "2007-05-20")]));
        tmp.write("movie.json", tmdb_movie_json(6537, "Made Up Film", "Pelicula Inventada", "2007-05-20", "es", Some(100)));
        let options = PlanOptions {
            tmdb_search: Some(PathBuf::from("search.json")),
            tmdb_record: Some(PathBuf::from("movie.json")),
            ..PlanOptions::default()
        };
        let doc = planned(&tmp, &options);
        assert_eq!(
            (doc.inputs.tmdb_search.as_deref(), doc.inputs.tmdb_record.as_deref()),
            (Some("search.json"), Some("movie.json"))
        );
        let plan = &doc.plan;
        // 8.1 step 4: one plausible result ("MADE UP FILM" folds to its title) whose 100 minutes are within 3% of
        // the 6000 s feature; tmdb_only_autofile is on by default (D9).
        assert!(doc.settings.tmdb_only_autofile);
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::TmdbOne, 0.90));
        assert_eq!(plan.identity.tmdb, Some(film_identity()));
        assert_eq!(plan.identity.runtime_check, Some(true));
        assert_eq!(plan.identity.original_language.as_deref(), Some("es"));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        // tmdb_only_autofile off: capped at 0.84 and held for review (8.1, D9).
        tmp.write("off.json", r#"{"tmdb_only_autofile": false}"#);
        let doc = planned(&tmp, &PlanOptions { settings: Some(PathBuf::from("off.json")), ..options.clone() });
        assert!(!doc.settings.tmdb_only_autofile);
        assert_eq!((doc.plan.identity.step, doc.plan.identity_confidence), (IdentityStep::TmdbOne, 0.84));
        assert_eq!(doc.plan.reviews, vec![ReviewReason::IdentityAmbiguous]);
    }

    /// The search and record of the made-up film, as the lookups answer, beside a scan only recording `rec`.
    fn film_with_its_match(tmp: &Scratch) -> PlanOptions {
        scan_only(tmp, "rec");
        tmp.write("search.json", search_json(&[("movie", 6537, "Made Up Film", "Pelicula Inventada", "2007-05-20")]));
        let film = tmdb_movie_json(6537, "Made Up Film", "Pelicula Inventada", "2007-05-20", "es", Some(100));
        tmp.write("movie.json", film);
        PlanOptions {
            tmdb_search: Some(PathBuf::from("search.json")),
            tmdb_record: Some(PathBuf::from("movie.json")),
            ..PlanOptions::default()
        }
    }

    /// A state.json whose plan is `plan`.
    fn state_of(tmp: &Scratch, name: &str, plan: &Plan) {
        tmp.write(name, serde_json::json!({"plan": plan}).to_string());
    }

    /// A state.json whose plan is the recording's plan (no TMDb answer: neither key) with the mark of a kind lookup
    /// that was pending, or without it.
    fn state_with_plan(tmp: &Scratch, name: &str, marked: bool) {
        let mut plan = planned(tmp, &PlanOptions::default()).plan;
        assert_eq!((plan.evidence.kind_lookup_pending, plan.evidence.kind_match_fit), (false, false));
        plan.evidence.kind_lookup_pending = marked;
        state_of(tmp, name, &plan);
    }

    /// T44-R15 as amended by T44-E2 (Z4-33): `--planned` hands the planner the record of the kind's match its plan
    /// carries, and the planner follows it: a plan with the mark reads no match and has the mark again; a plan with
    /// neither key reads no match either; a plan whose match fit reads it. A state.json without a plan changes nothing.
    #[test]
    fn planned_follows_the_plans_record_of_the_kinds_match() {
        let tmp = Scratch::new("plan-planned");
        let options = film_with_its_match(&tmp);
        state_with_plan(&tmp, "marked.json", true);
        state_with_plan(&tmp, "unmarked.json", false);
        tmp.write("empty.json", "{}");
        tmp.write("null.json", "{\"plan\": null}");
        let open = planned(&tmp, &options).plan;
        assert_eq!((open.kind_source, open.evidence.kind_lookup_pending), (KindSource::TmdbMatch, false));
        assert!(open.evidence.kind_match_fit);
        state_of(&tmp, "fit.json", &open);
        let with = |file: &str| {
            planned(&tmp, &PlanOptions { planned: Some(PathBuf::from(file)), ..options.clone() }).plan
        };
        let pending_sentence = lazymkv_core::plan::KIND_LOOKUP_PENDING.to_string();
        let closed = with("marked.json");
        assert_eq!((closed.kind, closed.kind_source), (Kind::Movie, KindSource::Default));
        assert!(closed.evidence.kind_lookup_pending);
        assert!(closed.evidence.sentences.contains(&pending_sentence));
        let none = with("unmarked.json");
        assert_eq!((none.kind, none.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!((none.evidence.kind_lookup_pending, none.evidence.kind_match_fit), (false, false));
        assert!(!none.evidence.sentences.contains(&pending_sentence));
        for file in ["fit.json", "empty.json", "null.json"] {
            assert_eq!(with(file), open, "{file}");
        }
    }

    /// T44-E2: a replay's own pending flag (here TheDiscDB's lookup failed in the job folder) does not change what
    /// `--planned` says: a plan whose match fit still reads it, with no mark; a plan with neither key reads none.
    /// Without `--planned` the replay decides afresh and the pending flag closes the match.
    #[test]
    fn planned_follows_the_plans_record_whatever_the_replay_finds_pending() {
        let tmp = Scratch::new("plan-planned-pending");
        let options = film_with_its_match(&tmp);
        state_with_plan(&tmp, "unmarked.json", false);
        let fit = planned(&tmp, &options).plan;
        state_of(&tmp, "fit.json", &fit);
        tmp.write("rec/lookup-status.txt", "dischash 503\n");
        let fresh = planned(&tmp, &options).plan;
        assert!(fresh.identity.lookup_pending);
        assert_eq!((fresh.kind_source, fresh.evidence.kind_lookup_pending), (KindSource::Default, true));
        let with = |file: &str| {
            planned(&tmp, &PlanOptions { planned: Some(PathBuf::from(file)), ..options.clone() }).plan
        };
        let followed = with("fit.json");
        assert_eq!((followed.kind, followed.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        assert_eq!((followed.evidence.kind_lookup_pending, followed.evidence.kind_match_fit), (false, true));
        let none = with("unmarked.json");
        assert_eq!((none.kind, none.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!((none.evidence.kind_lookup_pending, none.evidence.kind_match_fit), (false, false));
    }

    /// T44-R15: a `--planned` file that cannot be read or parsed is refused with exit 2, as `--again`'s is.
    #[test]
    fn a_planned_file_that_does_not_read_exits_2() {
        let tmp = Scratch::new("plan-planned-bad");
        let options = film_with_its_match(&tmp);
        let with = |file: &str| PlanOptions { planned: Some(PathBuf::from(file)), ..options.clone() };
        assert_eq!(
            refusal(&tmp, &with("missing.json")),
            Refused { code: 2, line: "[Errno 2] No such file or directory: 'missing.json'".to_string() }
        );
        tmp.write("bad.json", "not json");
        let refused = refusal(&tmp, &with("bad.json"));
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("bad.json: "), "{}", refused.line);
        // As the command: the usage text names the option, and the refusal is printed under the command's name.
        let ctx = Ctx::for_test(&tmp.0);
        let (code, out, err) = crate::testutil::call(run, &ctx, &["rec", "--planned", "missing.json"]);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (2, "", "lazymkv-dev plan: error: [Errno 2] No such file or directory: 'missing.json'\n")
        );
        let (code, out, _) = crate::testutil::call(run, &ctx, &["--help"]);
        assert_eq!(code, 0);
        assert!(out.contains("--planned FILE"), "{out}");
        assert!(USAGE.contains("[--planned FILE]") && FLAGS.contains(&"--planned"));
    }

    #[test]
    fn a_film_whose_name_a_tv_entry_shares_is_identified_at_step_4_by_its_record() {
        // Ruling A2 of 2026-11-23: the search holds the film and a TV entry of the disc's name; the structure says
        // movie, so the film is the only plausible result of that kind, and its record's runtime check passes.
        let tmp = Scratch::new("plan-search-film-and-show");
        scan_only(&tmp, "rec");
        tmp.write(
            "search.json",
            search_json(&[
                ("tv", 6538, "Made Up Film", "Made Up Film", "2015-02-01"),
                ("movie", 6537, "Made Up Film", "Pelicula Inventada", "2007-05-20"),
            ]),
        );
        tmp.write("movie.json", tmdb_movie_json(6537, "Made Up Film", "Pelicula Inventada", "2007-05-20", "es", Some(100)));
        let options = PlanOptions {
            tmdb_search: Some(PathBuf::from("search.json")),
            tmdb_record: Some(PathBuf::from("movie.json")),
            ..PlanOptions::default()
        };
        let plan = planned(&tmp, &options).plan;
        assert_eq!(
            (plan.identity.step, plan.identity_confidence, plan.identity.tmdb, plan.identity.runtime_check),
            (IdentityStep::TmdbOne, 0.90, Some(film_identity()), Some(true))
        );
        assert_eq!(plan.identity.plausible, vec![TmdbIdentity { kind: TmdbKind::Tv, id: 6538 }, film_identity()]);
        assert!(!plan.reviews.contains(&ReviewReason::IdentityAmbiguous), "{:?}", plan.reviews);
    }

    #[test]
    fn a_tmdb_record_file_is_read_as_a_movie_when_it_has_a_title_else_as_a_show() {
        let movie = tmdb_movie_json(6537, "Made Up Film", "Pelicula Inventada", "2007-05-20", "es", Some(100));
        let record = parse_record(&movie, "movie.json").unwrap();
        assert_eq!((record.identity, record.runtime), (film_identity(), Some(100)));
        let episodes: &[(u32, &str, Option<u32>)] = &[(1, "One", Some(22)), (2, "Two", Some(23))];
        let show = tmdb_tv_json(99, "Show", "2010-01-01", "en", &[(1, episodes)]);
        let record = parse_record(&show, "tv.json").unwrap();
        assert_eq!(record.identity, TmdbIdentity { kind: TmdbKind::Tv, id: 99 });
        assert_eq!(record.episode_runtimes(Some(1)), vec![22, 23]);
        // A null title is no title: the text is read as a show, which needs a name.
        assert_eq!(
            parse_record(r#"{"id": 5, "title": null}"#, "x.json"),
            Err("x.json: the TV record 5 has no name".to_string())
        );
        assert!(parse_record("not json", "x.json").unwrap_err().starts_with("x.json: "));
    }

    #[test]
    fn a_tmdb_record_file_replaces_tmdb_json_and_an_answer_without_a_status_line_is_read() {
        let tmp = Scratch::new("plan-override");
        // Choice 7: --tmdb-record replaces tmdb.json's record (the given record's French wins over the slim file's
        // Spanish), while tmdb.json is still read and keeps its answer word.
        film_recording(&tmp, "rec");
        tmp.write("movie.json", tmdb_movie_json(6537, "Made Up Film", "Pelicula Inventada", "2007-05-20", "fr", Some(100)));
        let doc = planned(&tmp, &PlanOptions { tmdb_record: Some(PathBuf::from("movie.json")), ..PlanOptions::default() });
        assert_eq!(doc.inputs.tmdb, found("rec/tmdb.json", "hit"));
        assert_eq!(doc.inputs.tmdb_record.as_deref(), Some("movie.json"));
        assert_eq!(doc.plan.identity.original_language.as_deref(), Some("fr"));
        // Without lookup-status.txt no lookup has a status line: every answer file there is parsed and used, and each
        // answer word is "n/a" (`discdb_answer` and `tmdb_answer` with no status).
        film_recording(&tmp, "rec2");
        fs::remove_file(tmp.0.join("rec2").join("lookup-status.txt")).unwrap();
        let doc = doc_of(&tmp, "rec2", &PlanOptions::default()).unwrap();
        assert_eq!(doc.inputs.discdb_hash, found("rec2/thediscdb-hash.json", "n/a"));
        assert_eq!(doc.inputs.tmdb, found("rec2/tmdb.json", "n/a"));
        assert_eq!(doc.inputs.lookup_status, BTreeMap::new());
        assert_eq!(doc.plan.identity.step, IdentityStep::DiscdbOne);
        assert_eq!(doc.plan.identity.original_language.as_deref(), Some("es"));
        assert!(!doc.plan.identity.lookup_pending);
    }

    /// The made-up film's remembered decision (spec 5): its TMDb identity and title 0 as the feature.
    fn remembered_film(fingerprint: &str) -> Remembered {
        Remembered {
            fingerprint: fingerprint.to_string(),
            tmdb: film_identity(),
            titles: vec![RememberedTitle {
                source_file: Some("00001.mpls".to_string()),
                dvd_title: None,
                segment_map: "1".to_string(),
                seconds: 6000,
                role: TitleRole::Feature,
                streams: None,
                audio: Vec::new(),
                subtitles: Vec::new(),
            }],
            by: None,
            keep: None,
        }
    }

    #[test]
    fn a_remembered_file_sets_the_identity_and_the_titles_to_1_00() {
        let tmp = Scratch::new("plan-remembered");
        film_recording(&tmp, "rec");
        tmp.write("remembered.json", serde_json::to_string(&remembered_film(FINGERPRINT)).unwrap());
        let options = PlanOptions { remembered: Some(PathBuf::from("remembered.json")), ..PlanOptions::default() };
        let doc = planned(&tmp, &options);
        assert_eq!(doc.inputs.remembered.as_deref(), Some("remembered.json"));
        let plan = &doc.plan;
        // Spec 5, 8.1 step 1 and 8.8: a remembered decision covers the identity and the titles, each at 1.00.
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Remembered, 1.0));
        assert_eq!(plan.identity.tmdb, Some(film_identity()));
        assert_eq!(plan.title_confidence, 1.0);
        assert_eq!(plan.titles, vec![film_title(true)]);
        assert_eq!((plan.mode, plan.reviews.clone()), (Mode::Direct, Vec::<ReviewReason>::new()));
    }

    #[test]
    fn a_remembered_file_for_another_fingerprint_exits_2() {
        let tmp = Scratch::new("plan-remembered-other");
        film_recording(&tmp, "rec");
        let options = PlanOptions { remembered: Some(PathBuf::from("remembered.json")), ..PlanOptions::default() };
        tmp.write("remembered.json", serde_json::to_string(&remembered_film("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF")).unwrap());
        assert_eq!(
            refusal(&tmp, &options),
            Refused {
                code: 2,
                line: "remembered.json: it remembers the disc FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF, not this disc \
                       (0123456789ABCDEF0123456789ABCDEF)"
                    .to_string()
            }
        );
        // The fingerprint compares ignoring ASCII case.
        let lower = FINGERPRINT.to_ascii_lowercase();
        tmp.write("remembered.json", serde_json::to_string(&remembered_film(&lower)).unwrap());
        assert_eq!(planned(&tmp, &options).plan.identity.step, IdentityStep::Remembered);
        // A disc without a fingerprint (no meta.json) takes any remembered file it is given.
        scan_only(&tmp, "rec2");
        tmp.write("remembered.json", serde_json::to_string(&remembered_film("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF")).unwrap());
        let doc = doc_of(&tmp, "rec2", &options).unwrap();
        assert_eq!((doc.plan.identity.step, doc.plan.title_confidence), (IdentityStep::Remembered, 1.0));
    }

    /// Phase 3 design, part 6.4 (T32-R9): `--overrides FILE` is a review.json, read strictly. No flag is no answers; the
    /// answers are its `overrides`; a file that is not JSON, of another format, or with a misspelt answer key is refused
    /// naming the file, and so is the plan; with only track answers the plan is the plan without them.
    #[test]
    fn a_review_file_is_read_strictly_for_its_overrides() {
        use lazymkv_core::remembered::{Overrides, SubtitleOverride, SubtitleTrackOverride};
        use lazymkv_core::review_doc::{REVIEW_FILE, REVIEW_FORMAT};
        let tmp = Scratch::new("plan-review-file");
        film_recording(&tmp, "rec");
        let ctx = Ctx::for_test(&tmp.0);
        assert_eq!(replay_overrides(&ctx, &PlanOptions::default()), Ok(None));
        let answers = Overrides {
            subtitles: vec![SubtitleTrackOverride { title: 0, stream: 3, action: SubtitleOverride::Drop }],
            ..Overrides::default()
        };
        let options = PlanOptions { overrides: Some(PathBuf::from(REVIEW_FILE)), ..PlanOptions::default() };
        tmp.write(REVIEW_FILE, serde_json::json!({"format": REVIEW_FORMAT, "overrides": answers, "reviews": []}).to_string());
        assert_eq!(replay_overrides(&ctx, &options), Ok(Some(answers)));
        assert_eq!(planned(&tmp, &options).plan, planned(&tmp, &PlanOptions::default()).plan);
        let refusals = [
            ("{".to_string(), "review.json: EOF while parsing an object at line 1 column 1".to_string()),
            (
                serde_json::json!({"format": "lazymkv review v9", "overrides": {}}).to_string(),
                "review.json: the format is \"lazymkv review v9\", not \"lazymkv review v1\"".to_string(),
            ),
            (
                serde_json::json!({"format": REVIEW_FORMAT, "overrides": {"subtitle": []}}).to_string(),
                "review.json: overrides: unknown key \"subtitle\" \
                 (identity, season, titles, audio, subtitles, collision, folder, stays)"
                    .to_string(),
            ),
        ];
        for (text, line) in refusals {
            tmp.write(REVIEW_FILE, &text);
            let refused = Refused { code: 2, line };
            assert_eq!(replay_overrides(&ctx, &options), Err(refused.clone()), "{text}");
            assert_eq!(refusal(&tmp, &options), refused, "{text}");
        }
    }

    /// Two made-up rival cuts of 1:40:00 without Java, titles 0 (00001.mpls) and 1 (00002.mpls), whose segment maps
    /// differ in one segment of eight: both are ripped (T34-R2).
    fn two_cuts_job(tmp: &Scratch, name: &str) {
        let cut = |playlist: &'static str, segments: &'static str| -> Vec<(u32, &'static str)> {
            let size = (11, "30000000000");
            vec![(2, "Made Up Film"), (8, "16"), (9, "1:40:00"), size, (16, playlist), (25, "8"), (26, segments)]
        };
        let first = cut("00001.mpls", "1,2,3,4,5,6,7,8");
        let second = cut("00002.mpls", "1,2,3,4,5,6,7,9");
        let titles = [(0, first.as_slice(), FILM_STREAMS), (1, second.as_slice(), FILM_STREAMS)];
        let scan = scan_text_with_messages("2.0.0", false, FILM_DISC, &titles);
        tmp.write(&format!("{name}/scan.txt"), scan);
    }

    /// The keys, scan titles and roles of a plan's titles.
    fn roles_of(plan: &Plan) -> Vec<(String, u32, PlannedRole)> {
        plan.titles.iter().map(|title| (title.key.clone(), title.title, title.role.clone())).collect()
    }

    /// A review.json holding these answers.
    fn review_file(tmp: &Scratch, path: &str, answers: serde_json::Value) {
        use lazymkv_core::review_doc::REVIEW_FORMAT;
        tmp.write(path, serde_json::json!({"format": REVIEW_FORMAT, "overrides": answers, "reviews": []}).to_string());
    }

    #[test]
    fn again_keeps_the_keys_of_a_job_whose_answers_ignore_its_first_title() {
        let tmp = Scratch::new("plan-again-keys");
        two_cuts_job(&tmp, "rec");
        let first = planned(&tmp, &PlanOptions::default()).plan;
        let keys: Vec<&str> = first.titles.iter().map(|title| title.key.as_str()).collect();
        assert_eq!(keys, vec!["t00-00001", "t01-00002"]);
        tmp.write("rec/state.json", serde_json::json!({"plan": first}).to_string());
        review_file(&tmp, "rec/review.json", serde_json::json!({"titles": [
            {"title": 0, "role": "ignored"}, {"title": 1, "role": "feature"}
        ]}));
        let answers = PlanOptions { overrides: Some(PathBuf::from("rec/review.json")), ..PlanOptions::default() };
        let feature = PlannedRole::Feature { edition: None, theatrical: true };
        // Without --again the plan is made anew, and title 1 is keyed by its new position.
        assert_eq!(roles_of(&planned(&tmp, &answers).plan), vec![("t00-00002".to_string(), 1, feature.clone())]);
        // With it every ripped title keeps its key (T34-R6), and title 0 is not wanted.
        let again = PlanOptions { again: Some(PathBuf::from("rec/state.json")), ..answers.clone() };
        assert_eq!(
            roles_of(&planned(&tmp, &again).plan),
            vec![("t00-00001".to_string(), 0, PlannedRole::NotWanted), ("t01-00002".to_string(), 1, feature)]
        );
        // A state.json without a plan cannot be planned again.
        tmp.write("rec/state.json", "{\"plan\": null}");
        assert_eq!(
            refusal(&tmp, &again),
            Refused { code: 2, line: "rec/state.json: the job has no plan to make again".to_string() }
        );
    }

    #[test]
    fn again_changes_nothing_for_answers_that_name_only_tracks() {
        use lazymkv_core::remembered::{SubtitleOverride, SubtitleTrackOverride};
        let tmp = Scratch::new("plan-again-tracks");
        two_cuts_job(&tmp, "rec");
        // A saved plan the usual work would not give: if it were read, the mode would show it.
        let mut saved = planned(&tmp, &PlanOptions::default()).plan;
        saved.mode = Mode::Copy;
        tmp.write("rec/state.json", serde_json::json!({"plan": saved}).to_string());
        let tracks = Overrides {
            subtitles: vec![SubtitleTrackOverride { title: 0, stream: 3, action: SubtitleOverride::Drop }],
            ..Overrides::default()
        };
        review_file(&tmp, "rec/review.json", serde_json::to_value(&tracks).unwrap());
        let answers = PlanOptions { overrides: Some(PathBuf::from("rec/review.json")), ..PlanOptions::default() };
        let without = planned(&tmp, &answers).plan;
        assert_eq!(without.mode, Mode::Direct);
        let again = PlanOptions { again: Some(PathBuf::from("rec/state.json")), ..answers.clone() };
        assert_eq!(planned(&tmp, &again).plan, without);
        // Nor is the file read: one that is not there changes nothing either.
        let missing = PlanOptions { again: Some(PathBuf::from("rec/missing.json")), ..answers };
        assert_eq!(planned(&tmp, &missing).plan, without);
    }

    #[test]
    fn an_option_file_that_cannot_be_read_or_parsed_exits_2() {
        let tmp = Scratch::new("plan-bad-options");
        film_recording(&tmp, "rec");
        let missing = Refused { code: 2, line: "[Errno 2] No such file or directory: 'missing.json'".to_string() };
        let file = || Some(PathBuf::from("missing.json"));
        for options in [
            PlanOptions { settings: file(), ..PlanOptions::default() },
            PlanOptions { tmdb_search: file(), ..PlanOptions::default() },
            PlanOptions { tmdb_record: file(), ..PlanOptions::default() },
            PlanOptions { remembered: file(), ..PlanOptions::default() },
        ] {
            assert_eq!(refusal(&tmp, &options), missing, "{options:?}");
        }
        tmp.write("search.json", r#"{"results": 5}"#);
        let refused = refusal(&tmp, &PlanOptions { tmdb_search: Some(PathBuf::from("search.json")), ..PlanOptions::default() });
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("search.json: "), "{}", refused.line);
        tmp.write("record.json", r#"{"title": "Made Up Film"}"#);
        let refused = refusal(&tmp, &PlanOptions { tmdb_record: Some(PathBuf::from("record.json")), ..PlanOptions::default() });
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("record.json: ") && refused.line.contains("missing field `id`"), "{}", refused.line);
        tmp.write("remembered.json", "{}");
        let refused = refusal(&tmp, &PlanOptions { remembered: Some(PathBuf::from("remembered.json")), ..PlanOptions::default() });
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("remembered.json: missing field `fingerprint`"), "{}", refused.line);
        // A file that is there but not UTF-8: the decode error under the file's name (choice 9).
        tmp.write("latin.json", b"{\"title\": \"\xe9\"}");
        assert_eq!(
            refusal(&tmp, &PlanOptions { tmdb_record: Some(PathBuf::from("latin.json")), ..PlanOptions::default() }),
            Refused {
                code: 2,
                line: "latin.json: 'utf-8' codec can't decode byte 0xe9 in position 11: invalid continuation byte".to_string()
            }
        );
    }

    #[test]
    fn a_scan_that_cannot_be_read_or_typed_or_has_no_title_exits_2() {
        let tmp = Scratch::new("plan-bad-scan");
        // A recording folder without scan.txt.
        tmp.write("rec/meta.json", META);
        assert_eq!(
            refusal(&tmp, &PlanOptions::default()),
            Refused { code: 2, line: "[Errno 2] No such file or directory: 'rec/scan.txt'".to_string() }
        );
        // Attribute 22 that is not a number: disc::disc refuses the scan, naming the title and the stream.
        tmp.write("bad/scan.txt", film_scan(BAD_STREAMS));
        let refused = doc_of(&tmp, "bad", &PlanOptions::default()).unwrap_err();
        assert_eq!(refused.code, 2);
        assert!(refused.line.starts_with("bad/scan.txt: title 0 stream 1: attribute 22 (flags): "), "{}", refused.line);
        // A scan with no title: plan::plan's one refusal.
        tmp.write("empty/scan.txt", scan_text_with_messages("2.0.0", false, FILM_DISC, &[]));
        assert_eq!(
            doc_of(&tmp, "empty", &PlanOptions::default()).unwrap_err(),
            Refused { code: 2, line: "empty/scan.txt: the scan lists no title, so there is nothing to plan".to_string() }
        );
    }

    /// The keys of a JSON object, in order.
    fn keys(value: &serde_json::Value) -> Vec<String> {
        value.as_object().expect("an object").keys().cloned().collect()
    }

    #[test]
    fn a_file_argument_is_a_scan_and_a_directory_argument_is_a_recording() {
        let tmp = Scratch::new("plan-forms");
        film_recording(&tmp, "rec");
        let ctx = Ctx::for_test(&tmp.0);
        // A file is a bare scan file, even beside a recording's meta.json (RP14; run tests is_file first).
        let (code, out, err) = crate::testutil::call(run, &ctx, &["rec/scan.txt"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let doc: PlanDoc = serde_json::from_str(&out).expect("one JSON document");
        assert_eq!(
            (doc.slug.as_str(), doc.inputs.scan.as_str(), doc.inputs.meta, doc.inputs.fingerprint.as_deref()),
            ("rec/scan.txt", "rec/scan.txt", false, None)
        );
        assert_eq!(doc.inputs.discdb_hash, not_made());
        // A directory is a recording.
        let (code, out, err) = crate::testutil::call(run, &ctx, &["rec"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let doc: PlanDoc = serde_json::from_str(&out).expect("one JSON document");
        assert_eq!(
            (doc.slug.as_str(), doc.inputs.scan.as_str(), doc.inputs.meta, doc.inputs.fingerprint.as_deref()),
            ("rec", "rec/scan.txt", true, Some(FINGERPRINT))
        );
        assert_eq!(doc.inputs.discdb_hash, found("rec/thediscdb-hash.json", "hit"));
        // A path-shaped argument that names nothing: resolve_recording's refusal, printed bare, exit 2.
        let (code, out, err) = crate::testutil::call(run, &ctx, &["no/such/dir"]);
        assert_eq!((code, out.as_str(), err.as_str()), (2, "", "no/such/dir: no such folder\n"));
    }

    #[test]
    fn a_slug_is_read_under_the_evidence_clone_or_exits_3_without_it() {
        let tmp = Scratch::new("plan-slug");
        film_recording(&tmp, "clone/made-up-film");
        let ctx = Ctx::for_test(&tmp.0);
        let (code, out, err) = crate::testutil::call(run, &ctx, &["--evidence", "clone", "made-up-film"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let doc: PlanDoc = serde_json::from_str(&out).expect("one JSON document");
        // Port spec 3.4: paths are printed under corpus/owner whatever --evidence says.
        assert_eq!(doc.slug, "made-up-film");
        assert_eq!(doc.inputs.scan, "corpus/owner/made-up-film/scan.txt");
        assert_eq!(doc.inputs.discdb_hash, found("corpus/owner/made-up-film/thediscdb-hash.json", "hit"));
        // LAZYMKV_EVIDENCE names the clone when --evidence does not.
        let mut env_ctx = Ctx::for_test(&tmp.0);
        env_ctx.env.insert("LAZYMKV_EVIDENCE".to_string(), "clone".to_string());
        let (code, out, _) = crate::testutil::call(run, &env_ctx, &["made-up-film"]);
        assert_eq!(code, 0);
        assert_eq!(serde_json::from_str::<PlanDoc>(&out).expect("one JSON document"), doc);
        // No clone: exit 3 with the line naming the evidence repository and where to clone it.
        let (code, out, err) = crate::testutil::call(run, &ctx, &["--evidence", "missing", "made-up-film"]);
        assert_eq!((code, out.as_str()), (3, ""));
        assert_eq!(
            err,
            "missing: no such folder; the evidence repository lazymkv-evidence is not cloned there \
             (git clone https://github.com/krcm0209/lazymkv-evidence missing)\n"
        );
        let (code, _, err) = crate::testutil::call(run, &ctx, &["made-up-film"]);
        assert_eq!(code, 3);
        assert_eq!(
            err,
            "corpus/owner: no such folder; the evidence repository lazymkv-evidence is not cloned there \
             (git clone https://github.com/krcm0209/lazymkv-evidence corpus/owner)\n"
        );
        // A slug the clone lacks: exit 2.
        let (code, _, err) = crate::testutil::call(run, &ctx, &["--evidence", "clone", "no-such-disc"]);
        assert_eq!(
            (code, err.as_str()),
            (2, "corpus/owner/no-such-disc: no such recording (neither a recording folder nor a slug under corpus/owner)\n")
        );
    }

    #[test]
    fn the_document_is_printed_as_json_with_indent_1_and_the_key_order_of_plan_doc() {
        let tmp = Scratch::new("plan-print");
        film_recording(&tmp, "rec");
        // Evidence on without a tuning_root, so that the document holds one settings problem.
        tmp.write("on.json", r#"{"keep_tuning_evidence": true}"#);
        let options = PlanOptions { settings: Some(PathBuf::from("on.json")), ..PlanOptions::default() };
        let ctx = Ctx::for_test(&tmp.0);
        let rec = resolve_recording(&ctx, None, "rec").unwrap();
        let doc = plan_doc(&ctx, &PlanSource::Recording(&rec), &options).unwrap();
        let (code, out, err) = crate::testutil::call(run, &ctx, &["rec", "--settings", "on.json"]);
        assert_eq!((code, err.as_str()), (0, ""));
        // pyjson::dumps with indent 1, as decide prints its document (port spec 3.4).
        assert_eq!(out, format!("{}\n", dumps(&serde_json::to_value(&doc).unwrap(), Style::INDENT1_ASCII)));
        assert!(out.contains("\n  \"identity_confidence\": 0.95,\n"), "{out}");
        assert!(out.contains("\n  \"title_confidence\": 0.98,\n"), "{out}");
        assert_eq!(serde_json::from_str::<PlanDoc>(&out).expect("the document reads back"), doc);
        let value: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(keys(&value), ["slug", "inputs", "settings", "settings_problems", "plan"]);
        assert_eq!(
            keys(&value["inputs"]),
            [
                "scan",
                "fingerprint",
                "disc_id",
                "bdmt",
                "meta",
                "discdb_hash",
                "discdb_discid",
                "tmdb",
                "tmdb_search",
                "tmdb_record",
                "lookup_status",
                "remembered"
            ]
        );
        assert_eq!(keys(&value["inputs"]["discdb_hash"]), ["path", "answer"]);
        assert_eq!(keys(&value["inputs"]["lookup_status"]), ["dischash", "discid", "tmdb"]);
        assert_eq!(
            keys(&value["plan"]),
            [
                "identity",
                "kind",
                "kind_source",
                "titles",
                "mode",
                "identity_confidence",
                "title_confidence",
                "reviews",
                "notes",
                "wanted",
                "session",
                "evidence"
            ]
        );
        let settings = keys(&value["settings"]);
        assert_eq!(settings, keys(&serde_json::to_value(Settings::default()).unwrap()));
        let ends = (settings.first().map(String::as_str), settings.last().map(String::as_str));
        assert_eq!(ends, (Some("staging_root"), Some("version_check")));
        assert_eq!(keys(&value["settings_problems"][0]), ["key", "problem"]);
        // Absent values are written as null, never left out.
        assert_eq!(value["inputs"]["tmdb_search"], serde_json::Value::Null);
        assert_eq!(value["plan"]["session"], serde_json::Value::Null);
    }

    #[test]
    fn argument_errors_are_reported_as_argparse_reports_them() {
        let tmp = Scratch::new("plan-args");
        film_recording(&tmp, "rec");
        let ctx = Ctx::for_test(&tmp.0);
        let usage = format!("usage: lazymkv-dev {USAGE}\n");
        for (args, message) in [
            (&[][..], "the following arguments are required: source"),
            (&["rec", "other"][..], "unrecognized arguments: other"),
            (&["rec", "--bogus"][..], "unrecognized arguments: --bogus"),
            (&["rec", "--settings"][..], "argument --settings: expected one argument"),
        ] {
            let (code, out, err) = crate::testutil::call(run, &ctx, args);
            assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
            assert_eq!(err, format!("{usage}lazymkv-dev plan: error: {message}\n"), "{args:?}");
        }
        // A refusal of plan_doc is printed under the command's name with its code.
        let (code, out, err) = crate::testutil::call(run, &ctx, &["rec", "--tmdb-search", "missing.json"]);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (2, "", "lazymkv-dev plan: error: [Errno 2] No such file or directory: 'missing.json'\n")
        );
    }

    #[test]
    fn help_prints_the_usage_and_exits_0() {
        let tmp = Scratch::new("plan-help");
        let ctx = Ctx::for_test(&tmp.0);
        for flag in ["--help", "-h"] {
            let (code, out, err) = crate::testutil::call(run, &ctx, &[flag]);
            assert_eq!((code, err.as_str()), (0, ""));
            assert_eq!(out, format!("usage: lazymkv-dev {USAGE}\n{HELP}"));
        }
        assert!(HELP.contains("exit status: 0 when the plan is printed, with or without review reasons"), "{HELP}");
        assert!(HELP.contains("3 when a slug is given and the evidence clone is\nabsent; never 1."), "{HELP}");
    }

    #[test]
    fn the_command_is_registered_after_decide_with_its_synopsis() {
        let names: Vec<&str> = crate::COMMANDS.iter().map(|(name, _, _)| *name).collect();
        let decide = names.iter().position(|name| *name == "decide").expect("decide is registered");
        assert_eq!(names.get(decide + 1), Some(&"plan"), "{names:?}");
        let (_, _, synopsis) = crate::COMMANDS[decide + 1];
        assert_eq!(
            synopsis,
            "<slug|recording dir|scan file> [--evidence DIR] [--settings FILE] [--tmdb-search FILE] [--tmdb-record FILE] \
             [--remembered FILE] [--overrides FILE] [--again FILE] [--sessions FILE] [--planned FILE]"
        );
        assert_eq!(USAGE.strip_prefix("plan "), Some(synopsis));
        // dispatch reaches the command by its name.
        let tmp = Scratch::new("plan-dispatch");
        film_recording(&tmp, "rec");
        let ctx = Ctx::for_test(&tmp.0);
        let argv = vec!["plan".to_string(), "rec".to_string()];
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(crate::dispatch(&ctx, &argv, &mut out, &mut err), 0);
        assert!(err.is_empty());
        assert!(String::from_utf8(out).unwrap().starts_with("{\n \"slug\": \"rec\",\n"));
    }

    /// The disc of a made-up show's season 2: three titles of 22:00, 22:30 and 23:00 under the volume label
    /// SHOW_S2_D1, which TMDb's search and a record of the show (99) with season 2 expanded name.
    fn show_recording(tmp: &Scratch, name: &str) {
        let title = |length: &'static str, size: &'static str, playlist: &'static str, map: &'static str| {
            vec![(8, "5"), (9, length), (11, size), (16, playlist), (25, "1"), (26, map)]
        };
        let titles = [
            title("0:22:00", "4000000000", "00001.mpls", "1"),
            title("0:22:30", "4100000000", "00002.mpls", "2"),
            title("0:23:00", "4200000000", "00003.mpls", "3"),
        ];
        let streams: &[(u32, &[(u32, &str)])] = &[(0, VIDEO), (1, ENG_AC3)];
        let scan = scan_text_with_messages(
            "2.0.0",
            false,
            &[(1, "Blu-ray disc"), (32, "SHOW_S2_D1")],
            &[(0, &titles[0], streams), (1, &titles[1], streams), (2, &titles[2], streams)],
        );
        tmp.write(&format!("{name}/scan.txt"), scan);
        tmp.write("search.json", search_json(&[("tv", 99, "Show", "Show", "2010-01-01")]));
        let episodes: &[(u32, &str, Option<u32>)] = &[
            (1, "One", Some(22)),
            (2, "Two", Some(22)),
            (3, "Three", Some(23)),
            (4, "Four", Some(22)),
            (5, "Five", Some(23)),
            (6, "Six", Some(22)),
        ];
        tmp.write("tv.json", tmdb_tv_json(99, "Show", "2010-01-01", "en", &[(2, episodes)]));
    }

    /// A sessions.json holding one session of show 99, season 2, with episodes 1 to 3 assigned from another disc.
    fn write_sessions(tmp: &Scratch, name: &str) {
        let session = SeasonSession {
            show_id: 99,
            season: 2,
            discs: vec!["EARLIER".to_string()],
            assigned: (1..=3)
                .map(|episode| AssignedEpisode { episode, fingerprint: "EARLIER".to_string(), title: episode + 6 })
                .collect(),
            episode_count: None,
            closed: false,
        };
        let file = serde_json::json!({"format": SESSIONS_FILE_FORMAT, "sessions": [session]});
        tmp.write(name, file.to_string());
    }

    /// The episode numbers of the plan's titles, in plan order.
    fn episode_numbers(plan: &Plan) -> Vec<Vec<u32>> {
        let numbers = plan.titles.iter().map(|title| match &title.role {
            PlannedRole::Episode(episode) => episode.episodes.clone(),
            other => panic!("{other:?}"),
        });
        numbers.collect()
    }

    fn show_options(sessions: Option<&str>) -> PlanOptions {
        PlanOptions {
            tmdb_search: Some(PathBuf::from("search.json")),
            tmdb_record: Some(PathBuf::from("tv.json")),
            sessions: sessions.map(PathBuf::from),
            ..PlanOptions::default()
        }
    }

    /// T42-R20: the sessions of --sessions reach the planner, so an unknown disc's suggestions start where the
    /// session's episodes end (as core's planner does it over `PlanInputs.sessions`).
    #[test]
    fn plan_with_sessions_starts_an_unknown_discs_suggestions_where_they_end() {
        let tmp = Scratch::new("plan-sessions");
        show_recording(&tmp, "rec");
        write_sessions(&tmp, "sessions.json");
        let plan = planned(&tmp, &show_options(Some("sessions.json"))).plan;
        assert_eq!(episode_numbers(&plan), vec![vec![4], vec![5], vec![6]]);
        assert!(plan.titles.iter().all(|title| title.suggested));
    }

    /// Without the flag the planner is given no session: the suggestions start at the first episode, as before.
    #[test]
    fn plan_without_the_flag_is_what_it_was() {
        let tmp = Scratch::new("plan-no-sessions");
        show_recording(&tmp, "rec");
        write_sessions(&tmp, "sessions.json");
        let plan = planned(&tmp, &show_options(None)).plan;
        assert_eq!(episode_numbers(&plan), vec![vec![1], vec![2], vec![3]]);
        // An empty list is no session either.
        tmp.write("none.json", format!(r#"{{"format": "{SESSIONS_FILE_FORMAT}", "sessions": []}}"#));
        assert_eq!(planned(&tmp, &show_options(Some("none.json"))).plan, plan);
    }

    /// T42-R20: the file is read strictly, and each refusal names the file and exits 2.
    #[test]
    fn a_sessions_file_is_read_strictly() {
        let tmp = Scratch::new("plan-sessions-strict");
        show_recording(&tmp, "rec");
        let refuse = |name: &str| refusal(&tmp, &show_options(Some(name)));
        // A missing file.
        let missing = refuse("missing.json");
        assert_eq!(missing.code, 2);
        assert!(missing.line.contains("missing.json"), "{}", missing.line);
        // Another format string, and none.
        tmp.write("other.json", r#"{"format": "lazymkv sessions v2", "sessions": []}"#);
        assert_eq!(
            refuse("other.json"),
            Refused {
                code: 2,
                line: "other.json: the format is \"lazymkv sessions v2\", not \"lazymkv sessions v1\"".to_string()
            }
        );
        tmp.write("bare.json", r#"{"sessions": []}"#);
        assert!(refuse("bare.json").line.starts_with("bare.json: the format is \"\""));
        // An unknown key at the top level, in an entry, and in an assigned episode.
        tmp.write("top.json", format!(r#"{{"format": "{SESSIONS_FILE_FORMAT}", "sessions": [], "extra": 1}}"#));
        assert_eq!(refuse("top.json"), Refused { code: 2, line: "top.json: unknown key \"extra\"".to_string() });
        let entry = r#"{"show_id": 99, "season": 2, "discs": [], "assigned": [], "episode_count": null, "closed": false"#;
        tmp.write("entry.json", format!(r#"{{"format": "{SESSIONS_FILE_FORMAT}", "sessions": [{entry}, "extra": 1}}]}}"#));
        assert_eq!(
            refuse("entry.json"),
            Refused { code: 2, line: "entry.json: sessions[0]: unknown key \"extra\"".to_string() }
        );
        let assigned = r#"{"show_id": 99, "season": 2, "discs": [], "episode_count": null, "closed": false,
            "assigned": [{"episode": 1, "fingerprint": "A", "title": 0, "extra": 1}]}"#;
        tmp.write("assigned.json", format!(r#"{{"format": "{SESSIONS_FILE_FORMAT}", "sessions": [{assigned}]}}"#));
        assert_eq!(
            refuse("assigned.json").line,
            "assigned.json: sessions[0]: assigned: unknown key \"extra\""
        );
        // An entry that is not a session, and a list that is not a list.
        tmp.write("string.json", format!(r#"{{"format": "{SESSIONS_FILE_FORMAT}", "sessions": ["x"]}}"#));
        assert!(refuse("string.json").line.starts_with("string.json: sessions[0]: "), "{}", refuse("string.json").line);
        tmp.write("short.json", format!(r#"{{"format": "{SESSIONS_FILE_FORMAT}", "sessions": [{{"show_id": 99}}]}}"#));
        let short = refuse("short.json");
        assert!(short.line.starts_with("short.json: sessions[0]: missing field"), "{}", short.line);
        tmp.write("map.json", format!(r#"{{"format": "{SESSIONS_FILE_FORMAT}", "sessions": {{}}}}"#));
        assert_eq!(refuse("map.json").line, "map.json: sessions is not a list");
        tmp.write("text.json", "not json");
        assert!(refuse("text.json").line.starts_with("text.json: "));
    }
}
