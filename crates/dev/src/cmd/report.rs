//! `lazymkv-dev report open|replay`: the problem report of a job, in its full form (PU-11). `open` turns it back into
//! the folder of the job. `replay` opens it, has today's rules plan and decide the job again, and compares what they
//! give with what the report says. A replay proves the rules and not the measuring (PR-R9): it takes the `audio` and
//! `subtitles` parts of each recorded decision as they are.
//!
//! A report can come from anyone. So only the parts that lazymkv writes itself become files, their names are checked
//! before the first one is written, by the same rules on every system, and no control character of a report reaches the
//! terminal. A replay starts no program.
//!
//! TMDb's answers are in no report: `replay` asks TMDb for them again, with the token of `TMDB_TOKEN`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use lazymkv_clients::{
    reason_text, refetch_record, refetch_search, status_record, HttpTransport, OfflineTransport, PendingReason,
    SavedFile, Seasons,
};
use lazymkv_core::recording::header::{HEADER, OLD_HEADER};
use lazymkv_core::lang::wanted_languages;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind, TmdbRecord};
use lazymkv_core::plan::{Plan, PlannedRole};
use lazymkv_core::record::job_id_shaped;
use lazymkv_core::report::lines::packets_back;
use lazymkv_core::report::values::{clean, table, without_ruling, Shared};
use lazymkv_core::report::{file_of_part, private_values, read, Cuts, Form, JobFiles, Section, ThisPc};
use lazymkv_core::review::ReviewReason;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::cmd::compare_job::{compare, Mode};
use crate::cmd::decide::{decide_doc, recorded_decide_inputs};
use crate::cmd::plan::{plan_doc, read_sessions, PlanOptions, PlanSource};
use crate::evidence::{os_error_text, resolve_recording, Ctx};
use crate::runner::{Output, Runner};
use crate::stale::TMDB_TOKEN_VAR;
use crate::{usage_error, Args};

/// The command's name as typed.
const NAME: &str = "report";
/// The words after the command's name.
pub const SYNOPSIS: &str = "open FILE --out DIR | replay FILE [--out DIR]";
/// The synopsis after "usage: lazymkv-dev ".
const USAGE: &str = "report open FILE --out DIR | replay FILE [--out DIR]";
/// What -h prints after the usage line.
const HELP: &str = "
Opens the full form of a problem report, or has today's rules decide its job again.

positional arguments:
  open               write each part of the report to its file under DIR/<job ID>
  replay             plan and decide the job again, and compare with what the report says
  FILE               the report

optional arguments:
  -h, --help         show this help message and exit
  --out DIR          a new or an empty folder; without it, replay works in a temporary one

A report holds nothing that TMDb answered. With the environment variable TMDB_TOKEN, replay asks TMDb again.

exit status: 0 when the report was opened, or the replay gives the same; 1 when the replay gives something else, or a
title could not be decided again; 2 for an argument error, and for a file that cannot be read, is a small report, has a
part that lazymkv does not write, or lacks what a plan needs.
";

const SCAN: &str = "scan.txt";
const STATE: &str = "engine/state.json";
const TRANSITIONS: &str = "engine/transitions.jsonl";
const SETTINGS: &str = "engine/settings.json";
const REVIEW: &str = "engine/review.json";
const REMEMBERED: &str = "engine/remembered.json";
const SESSIONS: &str = "engine/sessions.json";
const STATUS: &str = "lookup-status.txt";
const SEARCH: &str = "tmdb-search.json";
const RECORD: &str = "tmdb-record.json";

/// The longest part of a name. Windows takes 255, and a whole path there has to stay short too.
const PART_MAX: usize = 200;

/// The most lookups at TMDb that a replay makes. How many there are comes from the file, and each is a request with the
/// maintainer's token. A job of lazymkv makes one for its film or show, three searches at most, and one for each season
/// of a show; the longest shows have some 70.
const LOOKUPS_MAX: usize = 100;

const IN_NO_REPORT: &str =
    "What TMDb answered is in no report. A replay asks TMDb again, with the token in TMDB_TOKEN.";
/// The last line of a replay that found no difference.
const SAME: &str = "The replay gives the same as the report.";
const NO_TOKEN: &str =
    "No TMDB_TOKEN: the film or show cannot be looked up, so the plan will differ where TMDb decided.";
/// What a replay proves, and what it has to do without (PR-R9).
const PROVES: &str = "A replay proves the rules and not the measuring: what was measured in the sound and the \
                      subtitles is taken from the report. What the library held and the map of the disc's menu are in \
                      no report. Names, paths, typed names and what a sentence quotes are cut on both sides, so they \
                      are not compared.";
const MET_LIBRARY: &str = "The engine found something in the library for this job. The replay decides without it, so a \
                           difference can come from there.";
const HAD_MAP: &str = "The engine read a map of the disc's menu for this job. The replay decides without it, so a \
                       difference can come from there.";

/// `fill` gives the season's count of episodes, and the engine can have planned without one.
const SEASONS_COUNT: &str = "The report does not say whether the engine knew how many episodes the season has. The \
                             replay took TMDb's number, so a difference in the session can come from there.";

/// `lazymkv-dev report` (PU-11).
pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if args.iter().take_while(|word| word.as_str() != "--").any(|word| word == "-h" || word == "--help") {
        let _ = writeln!(out, "usage: lazymkv-dev {USAGE}");
        let _ = write!(out, "{HELP}");
        return 0;
    }
    let (file, folder, replays) = match parse(args) {
        Ok(request) => request,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let result = Job::read(ctx, &file).and_then(|job| match (&folder, replays) {
        (Some(folder), false) => open(ctx, &job, folder, out),
        _ => replay(ctx, job, folder.as_deref(), out),
    });
    result.unwrap_or_else(|line| {
        print(err, &format!("lazymkv-dev {NAME}: error: {line}"));
        2
    })
}

/// Prints one line. What stands in a report can be an order for a terminal: to move the cursor, to hide a line, to
/// turn the text around. So each such character is shown by its number.
fn print(to: &mut dyn Write, line: &str) {
    let turns = |c: char| {
        matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}')
    };
    let mut shown = String::with_capacity(line.len());
    for c in line.chars() {
        if c.is_control() || turns(c) {
            shown.extend(c.escape_unicode());
        } else {
            shown.push(c);
        }
    }
    let _ = writeln!(to, "{shown}");
}

/// The report's file, the folder, and whether to replay; `open` always has a folder.
fn parse(args: &[String]) -> Result<(String, Option<String>, bool), String> {
    let mut args = Args::new(args, &["--out"]);
    let folder = args.flag("--out")?;
    let words = args.positionals()?;
    let [verb, file] = words.as_slice() else {
        return Err("give open or replay, and one file".to_string());
    };
    match (verb.as_str(), &folder) {
        ("open", None) => Err("open needs --out DIR".to_string()),
        ("open", _) => Ok((file.clone(), folder, false)),
        ("replay", _) => Ok((file.clone(), folder, true)),
        _ => Err(format!("{verb} is not open or replay")),
    }
}

// ---------------------------------------------------------------------- the report as files

/// How large the file of a report may be. The parts of a whole job come to a few megabytes.
const REPORT_MAX: u64 = 64 * 1024 * 1024;

/// The bytes of the report in `file`, or None when it is too large. The file's length can be wrong, as that of a pipe
/// is, so what is read of it has the same limit.
fn bytes_of(file: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = fs::File::open(file)?;
    if file.metadata()?.len() > REPORT_MAX {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    let read = file.take(REPORT_MAX + 1).read_to_end(&mut bytes)?;
    Ok((read as u64 <= REPORT_MAX).then_some(bytes))
}

/// A job as its report gives it: the ID, and each file with its text. The names are safe to write on every system.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Job {
    id: String,
    files: BTreeMap<String, String>,
}

impl Job {
    /// The job of the report in `file`. A small report has no files to give.
    fn read(ctx: &Ctx, file: &str) -> Result<Job, String> {
        let bytes = bytes_of(&ctx.abs(file)).map_err(|error| os_error_text(&error, file))?;
        let too_large = || format!("{file}: it is larger than 64 MB, so lazymkv does not read it.");
        let bytes = bytes.ok_or_else(too_large)?;
        let text = String::from_utf8(bytes).map_err(|_| format!("{file}: it is not UTF-8 text."))?;
        let report = read(&text).map_err(|fault| format!("{file}: {fault}"))?;
        if report.form == Form::Small {
            return Err("This is a small report: it holds no files of the job, so there is nothing to open or to \
                        replay."
                .to_string());
        }
        let unknown = report.sections.iter().map(|part| part.name.clone()).find(|name| file_of_part(name).is_none());
        let files: Vec<(String, String)> = report.sections.into_iter().map(file_of).collect();
        check_names(files.iter().map(|(name, _)| name.as_str()))?;
        if let Some(name) = unknown {
            return Err(format!("The report has a part `{name}`, and lazymkv writes no part of that name."));
        }
        let mut job = Job { id: String::new(), files: files.into_iter().collect() };
        job.id = job.own_id()?;
        Ok(job)
    }

    /// The ID that the job's record gives, else that of a decision, in the form that the engine gives it. A report
    /// without both opens under a fixed name.
    fn own_id(&self) -> Result<String, String> {
        let state = self.json(STATE);
        let decided = self.decisions().find_map(|(_, decision)| decision.get("slug").cloned());
        let Some(id) = state.get("id").cloned().or(decided) else {
            return Ok("job".to_string());
        };
        let id = id.as_str().unwrap_or_default();
        if !job_id_shaped(id) {
            return Err(format!("The report gives {id:?} as the ID of its job, and lazymkv makes no such ID."));
        }
        Ok(id.to_string())
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.files.get(name).map(String::as_str)
    }

    /// A part as JSON; null when it is not here or is none.
    fn json(&self, name: &str) -> Value {
        self.text(name).and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default()
    }

    /// Each title's key and decide.json.
    fn decisions(&self) -> impl Iterator<Item = (&str, Value)> {
        let keys = self.files.keys().filter_map(|name| name.strip_suffix("/decide.json"));
        keys.map(|key| (key, self.json(&format!("{key}/decide.json"))))
    }

    /// The lines of `transitions.jsonl`.
    fn steps(&self) -> Vec<Value> {
        let lines = self.text(TRANSITIONS).unwrap_or_default().lines();
        lines.filter_map(|line| serde_json::from_str(line).ok()).collect()
    }

    /// Writes every file into its folder in `place`. A file that is there already is never written over.
    fn write(&self, place: &Place) -> Result<(), String> {
        for (name, text) in &self.files {
            let name = format!("{}/{name}", self.id);
            let fault = |error| os_error_text(&error, &format!("{}{name}", place.shown));
            let path = name.split('/').fold(place.dir.clone(), |path, part| path.join(part));
            fs::create_dir_all(path.parent().unwrap_or(&place.dir)).map_err(fault)?;
            let mut file = fs::File::create_new(&path).map_err(fault)?;
            file.write_all(text.as_bytes()).map_err(fault)?;
        }
        Ok(())
    }
}

/// A part of the report as a file, its name and its text. A list of packets becomes JSON again; one that a hand has
/// changed too much stays as it is, and `lacks` says that the JSON is not here.
fn file_of(part: Section) -> (String, String) {
    let packets = part.name.strip_suffix(".packets.txt").map(|stream| (stream, packets_back(&part.text)));
    match packets {
        Some((stream, Ok(json))) => (format!("{stream}.packets.json"), json),
        _ => (part.name, part.text),
    }
}

/// Refuses names that Windows cannot hold, or that Windows and macOS take for one, and a file that would have to be a
/// folder too. `report::read` refused every name that leaves the folder. A `state.json` at the top would make the
/// folder the engine's own (PR-R13).
fn check_names<'a>(names: impl Iterator<Item = &'a str>) -> Result<(), String> {
    // Every file and folder, by its name in small letters: how it is written, and whether it is a file.
    let mut taken: BTreeMap<String, (String, bool)> = BTreeMap::new();
    for name in names {
        if name.eq_ignore_ascii_case("state.json") {
            return Err("The report has a part `state.json`: that of the engine is `engine/state.json`.".to_string());
        }
        if let Some(fault) = name.split('/').find_map(part_fault) {
            return Err(format!("The report has a part `{name}`, and no file is written for it: {fault}."));
        }
        let ends = name.match_indices('/').map(|(at, _)| at).chain([name.len()]);
        for end in ends {
            let (path, is_file) = (&name[..end], end == name.len());
            let now = (path.to_string(), is_file);
            let before = taken.insert(path.to_ascii_lowercase(), now.clone());
            if before.is_some_and(|before| before != now || is_file) {
                return Err(format!("The report has a part `{name}`, and another part has the same name or folder."));
            }
        }
    }
    Ok(())
}

/// Why Windows cannot hold a file or a folder of this name.
fn part_fault(part: &str) -> Option<&'static str> {
    let stem = part.split('.').next().unwrap_or_default().to_ascii_lowercase();
    let numbered = ["com", "lpt"].iter().filter_map(|device| stem.strip_prefix(device));
    let mut numbers = numbered.filter(|number| matches!(number.as_bytes(), [b'1'..=b'9']));
    if ["con", "prn", "aux", "nul"].contains(&stem.as_str()) || numbers.next().is_some() {
        return Some("Windows keeps this name for itself");
    }
    if part.ends_with(['.', ' ']) {
        return Some("a name cannot end in a dot or a space");
    }
    (part.len() > PART_MAX).then_some("the name is too long")
}

/// The folder that a report is written into: the one that a person named, or a temporary one, which goes away with
/// this value.
struct Place {
    dir: PathBuf,
    /// How a message shows the folder, with a `/` at its end; nothing for a temporary one.
    shown: String,
    temporary: bool,
}

impl Place {
    /// The folder `typed`, which has to be new or empty.
    fn named(ctx: &Ctx, typed: &str) -> Result<Place, String> {
        let dir = ctx.abs(typed);
        match fs::read_dir(&dir) {
            Ok(mut entries) => {
                if entries.next().is_some() {
                    return Err(format!("{typed}: the folder is not empty."));
                }
            }
            Err(_) if dir.symlink_metadata().is_ok_and(|found| !found.is_dir()) => {
                return Err(format!("{typed}: it is not a folder."));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(os_error_text(&error, typed)),
        }
        fs::create_dir_all(&dir).map_err(|error| os_error_text(&error, typed))?;
        Ok(Place { dir, shown: format!("{}/", typed.trim_end_matches(['/', '\\'])), temporary: false })
    }

    /// A new folder for one replay.
    fn temporary(ctx: &Ctx) -> Result<Place, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = ctx.temp_dir().join(format!("lazymkv-report-{}-{number}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Place { dir, shown: String::new(), temporary: true }),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(os_error_text(&error, "the folder for temporary files")),
            }
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if self.temporary {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

/// `report open`: writes the files, and says what a replay of them would lack.
fn open(ctx: &Ctx, job: &Job, folder: &str, out: &mut dyn Write) -> Result<i32, String> {
    let place = Place::named(ctx, folder)?;
    job.write(&place)?;
    print(out, &opened(job, &place));
    if !Asked::of(job).is_nothing() {
        print(out, IN_NO_REPORT);
    }
    let lacks = lacks(job);
    lacks.stop.iter().chain(&lacks.lines).for_each(|line| print(out, line));
    if lacks.stop.is_none() && lacks.lines.is_empty() {
        print(out, "It has all that a replay needs.");
    }
    Ok(0)
}

fn opened(job: &Job, place: &Place) -> String {
    format!("Opened in {}{}: {}.", place.shown, job.id, counted(job.files.len(), "file"))
}

/// `1 file`, `2 files`.
fn counted(number: usize, thing: &str) -> String {
    format!("{number} {thing}{}", if number == 1 { "" } else { "s" })
}

// ---------------------------------------------------------------------- what a report lacks

/// What a replay of a report has to do without: a person can have deleted any part, and lazymkv leaves out one that it
/// cannot clean.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Lacks {
    /// Why there is no plan to make or to compare with.
    stop: Option<String>,
    /// What is missing, one sentence each.
    lines: Vec<String>,
    /// The titles that cannot be decided again. `lines` says why.
    titles: BTreeSet<String>,
}

fn lacks(job: &Job) -> Lacks {
    let state = job.json(STATE);
    let steps = job.steps();
    let planned = state["plan"].is_object();
    let mut lacks = Lacks::default();
    if job.text(SCAN).is_none() {
        let scanned = planned || !state.is_object() || steps.iter().any(|step| step["new"]["state"] == "Scanned");
        let why = if scanned { "it was left out or deleted" } else { "the job failed before it" };
        lacks.stop = Some(format!("This report has no scan: {why}."));
    } else if !state.is_object() {
        lacks.stop = Some(format!("This report has no {STATE}, so there is no plan to compare with."));
    } else if !planned {
        lacks.stop = Some("This report has no plan: the job did not get that far.".to_string());
    }

    let status = job.text(STATUS).unwrap_or_default();
    let answered = |lookup: &str| answered_lines(status).any(|line| line.split_whitespace().next() == Some(lookup));
    // The engine writes no file for an approval without an answer.
    let is_answer = |value: &Value| !value.is_null() && value.as_array().is_none_or(|list| !list.is_empty());
    let mut answers = steps.iter().filter_map(|step| step["event"]["overrides"].as_object());
    let answered_for = answers.any(|answers| answers.values().any(is_answer));
    let remembers = state["plan"]["identity"]["step"] == "remembered";
    let other_discs = state["plan"]["session"]["discs"].as_array().is_some_and(|discs| discs.len() > 1);
    let searched = answered_lines(status).any(|line| line.starts_with("search"));
    for (needed, name, without) in [
        (true, SETTINGS, "the replay takes lazymkv's defaults, in which no question on what to keep is answered"),
        (answered_for, REVIEW, "the answers of the review are missing"),
        (remembers, REMEMBERED, "what was remembered of this disc is missing"),
        (other_discs, SESSIONS, "the other discs of the season are missing"),
        (planned, STATUS, "nothing says which lookups were made"),
        (answered("dischash"), "thediscdb-hash.json", "TheDiscDB's answer is missing"),
        (answered("discid"), "thediscdb-discid.json", "TheDiscDB's answer is missing"),
        (searched, SEARCH, "TMDb cannot be searched again"),
    ] {
        if needed && job.text(name).is_none() {
            lacks.lines.push(format!("{name} is not here: {without}."));
        }
    }

    let titles = state["titles"].as_array().map(Vec::as_slice).unwrap_or_default();
    let was_decided = titles.iter().filter(|title| !title["decision"].is_null());
    let mut keys: BTreeSet<&str> = was_decided.filter_map(|title| title["key"].as_str()).collect();
    keys.extend(job.decisions().map(|(key, _)| key));
    for key in keys {
        let here = |part: &str| job.text(&format!("{key}/{part}")).is_some();
        // Of the two names of a title's header either will do.
        let lacking = if !here("decide.json") {
            Some(format!("{key}/decide.json is not here"))
        } else if !here(HEADER) && !here(OLD_HEADER) {
            Some(format!("neither {key}/{HEADER} nor {key}/{OLD_HEADER} is here"))
        } else {
            (!here("rip-summary.json")).then(|| format!("{key}/rip-summary.json is not here"))
        };
        if let Some(lacking) = lacking {
            lacks.lines.push(format!("{key} cannot be decided again: {lacking}."));
            lacks.titles.insert(key.to_string());
            continue;
        }
        let decision = job.json(&format!("{key}/decide.json"));
        let facts = &decision["decision"]["facts"];
        let streams = |name: &str| facts[name].as_array().map(Vec::as_slice).unwrap_or_default();
        let mut used: Vec<(bool, String)> = vec![
            (decision["passes"].is_object(), "passes.json".to_string()),
            (!streams("md5_streams").is_empty(), "streamhash.txt".to_string()),
            (!streams("profile_streams").is_empty(), "ffprobe-streams.json".to_string()),
            (decision["reconcile"]["rip_log"].is_string() && !here("extract.txt"), "rip.txt".to_string()),
            (!streams("event_streams").is_empty(), "subs/index.json".to_string()),
        ];
        let listed = job.json(&format!("{key}/subs/index.json"));
        let listed = listed.as_array().into_iter().flatten();
        let packets: Vec<String> = listed.map(|entry| format!("subs/sub-{}.packets.json", entry["n"])).collect();
        // The engine goes on without a list of packets that it could not make.
        let too_few = packets.iter().filter(|part| here(part)).count() < streams("event_streams").len();
        used.extend(packets.into_iter().map(|part| (too_few, part)));
        for (_, part) in used.iter().filter(|(used, part)| *used && !here(part)) {
            lacks.lines.push(format!("{key}/{part} is not here: the decision used it."));
        }
    }
    lacks
}

// ---------------------------------------------------------------------- TMDb

/// Whether a line of `lookup-status.txt` is a lookup at TMDb that a replay can make again. The others are TheDiscDB's,
/// and `tmdb-replaced`, which is TMDb's too: it names a record that the job had put aside, so no plan reads it.
fn is_tmdbs(line: &str) -> bool {
    let lookup = line.split_whitespace().next().unwrap_or_default();
    ["tmdb", "search", "search-tagged", "search-entry"].contains(&lookup) || lookup.starts_with("season-")
}

/// The lookups that gave an answer.
fn answered_lines(status: &str) -> impl Iterator<Item = &str> {
    status.lines().filter(|line| line.split_whitespace().last() == Some("200"))
}

/// `lookup-status.txt` as if TMDb had not been asked for what it answered: an answer that is not here would read as one
/// that is still to come. A lookup that was still to come, or that found nothing, keeps its line.
fn without_tmdbs_answers(status: &str) -> String {
    let gone: BTreeSet<&str> = answered_lines(status).filter(|line| is_tmdbs(line)).collect();
    status.lines().filter(|line| !gone.contains(line)).map(|line| format!("{line}\n")).collect()
}

/// What TMDb answered when the job asked: the record, its seasons, and the searches. No report has the answers.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    record: Option<TmdbIdentity>,
    seasons: Vec<u32>,
    queries: Vec<String>,
}

impl Asked {
    fn of(job: &Job) -> Asked {
        let status = job.text(STATUS).unwrap_or_default();
        let answered: Vec<&str> = answered_lines(status).filter(|line| is_tmdbs(line)).collect();
        let seasons = answered.iter().filter_map(|line| line.split_whitespace().next()?.strip_prefix("season-"));
        let searched = answered.iter().any(|line| line.starts_with("search"));
        let queries = job.json(SEARCH)["queries"].as_array().cloned().unwrap_or_default();
        let queries = queries.iter().filter_map(|query| Some(query.as_str()?.to_string()));
        Asked {
            record: status_record(&answered.join("\n")),
            seasons: seasons.filter_map(|season| season.parse().ok()).collect(),
            queries: if searched { queries.collect() } else { Vec::new() },
        }
    }

    /// How many requests `again` makes at most: the record and its seasons, and the searches.
    fn lookups(&self) -> usize {
        self.record.map_or(0, |_| 1 + self.seasons.len()) + self.queries.len()
    }

    fn is_nothing(&self) -> bool {
        self.record.is_none() && self.queries.is_empty()
    }

    /// Asks TMDb again: the record and the files of a job's folder. It is all or nothing, since half of the answers
    /// would give a plan that neither the engine nor a replay without a token makes. The Err holds no token.
    fn again(&self, ctx: &Ctx, token: &str) -> Result<(Option<TmdbRecord>, Vec<SavedFile>), String> {
        let offline = OfflineTransport;
        let t: &dyn HttpTransport = match &ctx.http {
            Some(http) => http.as_ref(),
            None => &offline,
        };
        let reason = |reason: PendingReason| reason_text(&reason);
        let today = ctx.today();
        let (mut record, mut files) = (None, Vec::new());
        if let Some(id) = self.record {
            let seasons = Seasons::Named(self.seasons.clone());
            let found = refetch_record(t, Some(token), id, seasons, &today).map_err(reason)?;
            if let Some((season, why)) = found.seasons.pending {
                return Err(format!("season {season}: {}", reason_text(&why)));
            }
            if let Some(season) = found.seasons.missing.first() {
                return Err(format!("it no longer has season {season}"));
            }
            record = Some(found.record);
            files = found.files;
        }
        if !self.queries.is_empty() {
            files.push(refetch_search(t, Some(token), &self.queries, &today).map_err(reason)?.1);
        }
        Ok((record, files))
    }
}

/// Puts back what the report's plan and sessions had from TMDb, and what no report has: the names, the year, the
/// original language with the languages that lazymkv wants for it, and how many episodes a season has. It says whether
/// it gave the plan's session such a count: a report has none, also when the engine had none.
fn fill(state: &mut Value, sessions: &mut Value, record: &TmdbRecord) -> bool {
    let mut gave_count = false;
    let show = (record.identity.kind == TmdbKind::Tv).then_some(record.identity.id);
    let episodes = |season: u32| record.season(season).and_then(|season| season.episode_count);
    if let Ok(mut plan) = Plan::deserialize(&state["plan"]) {
        if plan.identity.tmdb == Some(record.identity) {
            plan.identity.title = Some(record.title.clone());
            plan.identity.year = record.year;
            plan.identity.original_language = record.original_language.clone();
            plan.wanted = wanted_languages(record.original_language.as_deref());
            for title in &mut plan.titles {
                let PlannedRole::Episode(episode) = &mut title.role else { continue };
                let (Some(season), [number]) = (episode.season, episode.episodes.as_slice()) else { continue };
                let listed = record.season(season).map(|season| season.episodes.as_slice()).unwrap_or_default();
                let named = listed.iter().find(|listed| listed.episode_number == *number);
                episode.name = episode.name.take().or_else(|| named?.name.clone());
            }
        }
        if let Some(session) = plan.session.as_mut().filter(|session| Some(session.show_id) == show) {
            gave_count = session.episode_count.is_none() && episodes(session.season).is_some();
            session.episode_count = session.episode_count.or_else(|| episodes(session.season));
        }
        state["plan"] = json!(plan);
    }
    let entries = sessions.get_mut("sessions").and_then(Value::as_array_mut);
    for entry in entries.into_iter().flatten().filter(|entry| entry["show_id"].as_i64() == show && show.is_some()) {
        let season = entry["season"].as_u64().and_then(|season| u32::try_from(season).ok());
        if let Some(count) = season.and_then(episodes).filter(|_| entry["episode_count"].is_null()) {
            entry["episode_count"] = json!(count);
        }
    }
    gave_count
}

// ---------------------------------------------------------------------- the replay

/// The files that a plan of an opened report is made with (PR-R9), as the engine's `replay_options` finds them in its
/// own folder of the job: `job` is the folder's name in `ctx.cwd`, and the engine's files lie in its `engine/`. The
/// report's own `tmdb-search.json` holds only what was searched for, so it counts once TMDb was asked again.
pub fn replay_options(ctx: &Ctx, job: &str) -> PlanOptions {
    let given = |name: &str| {
        let path = name.split('/').fold(PathBuf::from(job), |path, part| path.join(part));
        ctx.cwd.join(&path).is_file().then_some(path)
    };
    let holds = |path: &Path, key: &str| {
        let text = fs::read(ctx.cwd.join(path)).unwrap_or_default();
        serde_json::from_slice::<Value>(&text).is_ok_and(|value| !value[key].is_null())
    };
    PlanOptions {
        settings: given(SETTINGS),
        tmdb_search: given(SEARCH).filter(|path| holds(path, "results")),
        tmdb_record: given(RECORD),
        remembered: given(REMEMBERED),
        overrides: given(REVIEW),
        again: given(STATE),
        sessions: given(SESSIONS).filter(|path| read_sessions(ctx, path).is_ok()),
        planned: given(STATE).filter(|path| holds(path, "plan")),
    }
}

/// `report replay`: 0 when today's rules give what the report says, else 1.
fn replay(ctx: &Ctx, job: Job, folder: Option<&str>, out: &mut dyn Write) -> Result<i32, String> {
    let lacks = lacks(&job);
    if let Some(stop) = lacks.stop {
        return Err(stop);
    }
    let asked = Asked::of(&job);
    let token = ctx.env.get(TMDB_TOKEN_VAR).filter(|token| !token.is_empty());
    if token.is_some() && asked.lookups() > LOOKUPS_MAX {
        return Err(format!(
            "The report asks for {} lookups at TMDb. A replay makes at most {LOOKUPS_MAX}, since no job of lazymkv \
             needs more.",
            asked.lookups()
        ));
    }
    let place = match folder {
        Some(folder) => Place::named(ctx, folder)?,
        None => Place::temporary(ctx)?,
    };
    let mut say = |line: &str| print(out, line);
    lacks.lines.iter().for_each(|line| say(line));

    let mut again = job.clone();
    let mut gave_count = false;
    let answers = match token {
        _ if asked.is_nothing() => Ok((None, Vec::new())),
        Some(token) => asked.again(ctx, token).map_err(|why| {
            format!("TMDb could not be asked again ({why}), so the plan will differ where TMDb decided.")
        }),
        None => Err(NO_TOKEN.to_string()),
    };
    match answers {
        Ok((record, files)) => {
            let text = |file: SavedFile| (file.name, String::from_utf8_lossy(&file.bytes).into_owned());
            again.files.extend(files.into_iter().map(text));
            if let Some(record) = record {
                let (mut state, mut sessions) = (job.json(STATE), job.json(SESSIONS));
                gave_count = fill(&mut state, &mut sessions, &record);
                again.files.insert(STATE.to_string(), format!("{state:#}\n"));
                if sessions.is_object() {
                    again.files.insert(SESSIONS.to_string(), format!("{sessions:#}\n"));
                }
            }
        }
        Err(line) => {
            say(&line);
            let status = without_tmdbs_answers(job.text(STATUS).unwrap_or_default());
            again.files.insert(STATUS.to_string(), status);
        }
    }
    again.write(&place)?;
    if !place.temporary {
        say(&opened(&again, &place));
    }
    let compared = decide_again(&job, &again, &lacks.titles, &place, &mut say)?;

    if met_library(&job) {
        say(MET_LIBRARY);
    }
    if job.decisions().any(|(_, decision)| !decision["menu"].is_null()) {
        say(HAD_MAP);
    }
    if gave_count && compared.in_session {
        say(SEASONS_COUNT);
    }
    if let Some(line) = compared.no_ruling_line() {
        say(&line);
    }
    say(PROVES);
    let (code, last) = compared.verdict();
    say(&last);
    Ok(code)
}

/// What a replay compared, and what it could not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Compared {
    /// In how many places the two sides differ.
    differences: usize,
    /// Whether one of them is in the plan's session.
    in_session: bool,
    /// Whether only the identity was compared of the plan.
    identity_only: bool,
    /// How many decisions were compared.
    decisions: usize,
    /// How many titles have a decision in the report and could not be decided again.
    undecided: usize,
    /// How many titles have none, since nobody wanted them or the job did not get that far.
    without_decision: usize,
    /// How many fields of the replay's own results have no ruling, so that no report may hold them.
    no_ruling: usize,
}

impl Compared {
    /// What the replay's own results hold that no ruling lets into a report, so that no difference can show it.
    fn no_ruling_line(&self) -> Option<String> {
        let (have, were) = if self.no_ruling == 1 { ("has", "was") } else { ("have", "were") };
        let fields = counted(self.no_ruling, "field");
        let what = format!("{have} no ruling for a report and {were} not compared.");
        (self.no_ruling > 0).then(|| format!("{fields} of the replay's own results {what}"))
    }

    /// The exit code and the last line. The line says that all is the same only when all was compared. A title that
    /// today's code cannot decide any more is no success; a field without a ruling is no failure.
    fn verdict(&self) -> (i32, String) {
        let mut rest: Vec<String> = Vec::new();
        if self.identity_only {
            rest.push("The rest of the plan was not compared: the job was planned with a lookup pending.".to_string());
        }
        if self.decisions + self.undecided == 0 {
            rest.push("Nothing else was compared: the job has no decision.".to_string());
        } else if self.without_decision > 0 {
            let have = if self.without_decision == 1 { "has" } else { "have" };
            rest.push(format!("{} {have} no decision to compare.", counted(self.without_decision, "title")));
        }
        if self.undecided > 0 {
            rest.push(format!("{} could not be decided again.", counted(self.undecided, "title")));
        }
        if self.no_ruling > 0 {
            let were = if self.no_ruling == 1 { "was" } else { "were" };
            rest.push(format!("{} without a ruling {were} not compared.", counted(self.no_ruling, "field")));
        }
        let first = match (self.differences, self.decisions) {
            (0, _) if rest.is_empty() => SAME.to_string(),
            (0, decisions) => {
                let plan = if self.identity_only { "The plan's identity" } else { "The plan" };
                let what = match decisions {
                    0 => format!("{plan} is"),
                    _ => format!("{plan} and {} are", counted(decisions, "decision")),
                };
                format!("{what} the same as in the report.")
            }
            (places, _) => format!("The replay differs from the report in {}.", counted(places, "place")),
        };
        rest.insert(0, first);
        (i32::from(self.differences + self.undecided > 0), rest.join(" "))
    }
}

/// The runner of a replay, which decides over files alone: it starts no program, whatever a report holds.
struct NoProgram;

impl Runner for NoProgram {
    fn run(&self, program: &str, _: &[String], _: Option<&Path>) -> io::Result<Output> {
        Err(io::Error::new(ErrorKind::Unsupported, format!("{program}: a replay starts no program")))
    }
}

/// Plans and decides the opened job, and compares with what the report says. `again` is what lies in the folder, with
/// TMDb's answers. `left` are the titles that cannot be decided again.
fn decide_again(
    job: &Job,
    again: &Job,
    left: &BTreeSet<String>,
    place: &Place,
    say: &mut dyn FnMut(&str),
) -> Result<Compared, String> {
    // Every path is taken from the folder that holds the job's, so no message shows where that is.
    let ctx = Ctx {
        cwd: place.dir.clone(),
        env: BTreeMap::new(),
        runner: Box::new(NoProgram),
        clock: None,
        http: None,
    };
    let options = replay_options(&ctx, &job.id);
    let rec = resolve_recording(&ctx, None, &job.id).map_err(|refused| refused.line)?;
    let plan = plan_doc(&ctx, &PlanSource::Recording(&rec), &options).map_err(|refused| refused.line)?.plan;

    let mut state = job.json(STATE);
    let mut cleaner = Cleaner::new(again, state["fingerprint"].as_str().unwrap_or_default());
    let plan = cleaner.clean("state.json", &json!({ "plan": plan }));
    let mut left = left.clone();
    let (mut recorded, mut own) = (Vec::new(), Vec::new());
    for (key, mut decision) in job.decisions().filter(|(key, _)| !left.contains(*key)).collect::<Vec<_>>() {
        // The mark of a menu map, which the replay does not have.
        decision.as_object_mut().map(|decision| decision.remove("menu"));
        match recorded_decide_inputs(&ctx, &rec, key, &decision, &options) {
            Ok(inputs) => {
                own.push((key.to_string(), cleaner.clean("decide.json", &json!(decide_doc(&inputs)))));
                recorded.push((key.to_string(), decision));
            }
            Err(refused) => {
                say(&format!("{key} cannot be decided again: {}", refused.line));
                left.insert(key.to_string());
            }
        }
    }
    let mut without_decision = 0;
    if let Some(titles) = state["titles"].as_array_mut() {
        titles.retain(|title| title["key"].as_str().is_none_or(|key| !left.contains(key)));
        without_decision = titles.iter().filter(|title| !recorded.iter().any(|(key, _)| title["key"] == **key)).count();
    }
    let report = compare(&state, &recorded, &plan, &own, Mode::Whole)?;
    if report.differences > 0 {
        say("In each line below, what the report says stands first.");
    }
    // The last line is the verdict of `compare-job`.
    report.lines.iter().take(report.lines.len().saturating_sub(1)).for_each(|line| say(line));
    Ok(Compared {
        differences: report.differences,
        in_session: report.lines.iter().any(|line| line.starts_with("plan: /session")),
        identity_only: report.identity_only,
        decisions: recorded.len(),
        undecided: left.len(),
        without_decision,
        no_ruling: cleaner.no_ruling.len(),
    })
}

/// Whether the engine found something in the library: a file at the place of a title, or a folder that looks like the
/// film's or show's, which then held the job or was answered for, or a copy that had to have another name.
fn met_library(job: &Job) -> bool {
    let met = |reasons: &Value| {
        let reasons = reasons.as_array().map(Vec::as_slice).unwrap_or_default();
        let of_the_library = [ReviewReason::PathCollision, ReviewReason::FolderFound].map(ReviewReason::as_str);
        reasons.iter().filter_map(Value::as_str).any(|reason| of_the_library.contains(&reason))
    };
    let mut decisions = job.decisions().map(|(_, decision)| decision["decision"]["decision"].clone());
    let answers = job.json(REVIEW);
    // A decision after the answer has the reason no more, and the folder's name is cut from the answer.
    let mut reviews = answers["reviews"].as_array().into_iter().flatten();
    decisions.any(|decision| met(&decision["reviews"]) || !decision["copy"].is_null())
        || reviews.any(|review| met(&review["reasons"]))
        || answers["overrides"]["collision"].as_array().is_some_and(|answers| !answers.is_empty())
        || job.steps().iter().any(|step| step["event"]["event"] == "FileCollided")
}

/// Cleans what the replay made as the report was cleaned, so that both sides read the same.
struct Cleaner {
    shared: Shared,
    /// The fields so far that no row names, by their file. `Cuts` would not do: it counts the quotes of a sentence too.
    no_ruling: BTreeSet<(String, String)>,
}

impl Cleaner {
    /// `job` has TMDb's answers, so that its titles are cut from a sentence here too.
    fn new(job: &Job, fingerprint: &str) -> Cleaner {
        let own_name = |name: &str| name.strip_prefix("engine/").unwrap_or(name).to_string();
        let files = job.files.iter().map(|(name, text)| (own_name(name), text.clone().into_bytes())).collect();
        let private = private_values(&JobFiles { files, unreadable: Vec::new() }, &ThisPc::default());
        // No time stands in a plan or a decision.
        let mut shared = Shared::new(0, fingerprint, private.for_sentences().to_vec());
        for answer in ["thediscdb-hash.json", "thediscdb-discid.json"] {
            shared.take_discdb_cuts(&job.json(answer));
        }
        Cleaner { shared, no_ruling: BTreeSet::new() }
    }

    /// The value as the file `file` of a report would hold it.
    fn clean(&mut self, file: &str, value: &Value) -> Value {
        let Some(table) = table(file) else {
            return Value::Null;
        };
        self.no_ruling.extend(without_ruling(table, value).into_iter().map(|path| (file.to_string(), path)));
        clean(table, value, &mut self.shared, &mut Cuts::default())
    }
}

#[cfg(test)]
mod tests {
    use lazymkv_core::record::SESSIONS_FILE_FORMAT;

    use super::*;
    use crate::testutil::{call, Scratch, ScratchExt};

    /// The show. Each text that TMDb gives of it starts with `Zq`.
    const SHOW: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900201 };

    fn job(files: &[(&str, &str)]) -> Job {
        let files = files.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect();
        Job { id: "job".to_string(), files }
    }

    fn record() -> TmdbRecord {
        serde_json::from_value(json!({
            "identity": SHOW, "title": "Zq Vale", "original_title": "Zq Tal", "year": 2011, "original_language": "de",
            "runtime": null, "imdb_id": null, "tvdb_id": null,
            "seasons": [{"season_number": 1, "episode_count": 8, "episodes": [
                {"episode_number": 1, "name": "Zq River"}, {"episode_number": 2, "name": "Zq Stone"}]}],
        }))
        .unwrap()
    }

    /// The plan of a report: what TMDb gave is gone from it.
    fn plan(identity: TmdbIdentity) -> Value {
        let title = |number: u32, role: Value| {
            json!({"key": format!("t0{number}-0080{number}"), "title": number, "role": role, "seconds": 2640,
                "size": 1, "source_file": null, "suggested": false, "remembered": false})
        };
        let episode = |season: Option<u32>, episodes: &[u32]| {
            json!({"role": "episode", "season": season, "episodes": episodes})
        };
        json!({
            "identity": {"step": "tmdb_one", "confidence": 0.9, "tmdb": identity, "review": null, "plausible": [],
                "runtime_check": null, "lookup_pending": false, "evidence": []},
            "kind": "tv", "kind_source": "structure",
            "titles": [title(0, episode(Some(1), &[1])), title(1, episode(Some(1), &[2, 3])),
                title(2, episode(None, &[2])), title(3, episode(Some(4), &[1]))],
            "mode": "direct", "identity_confidence": 0.9, "title_confidence": 0.9, "reviews": [], "notes": [],
            "wanted": {"original": [], "original_is_english": false, "english": ["eng"]},
            "session": {"show_id": identity.id, "season": 1, "discs": [], "assigned": [], "closed": false},
            "evidence": {"name": null, "candidates": [], "groups": [], "rivals": [], "title_rule": null, "labels": [],
                "discdb_matches": [], "sentences": [],
                "runtime": {"feature_seconds": [], "longest_rival_seconds": null, "episode_group_seconds": []}},
        })
    }

    #[test]
    fn what_came_from_tmdb_is_put_back() {
        let session = |show: i64, season: u32| json!({"show_id": show, "season": season, "discs": [], "assigned": []});
        let mut state = json!({"id": "job", "plan": plan(SHOW)});
        let mut sessions = json!({"sessions": [session(900201, 1), session(900201, 2), session(7, 1)]});
        Plan::deserialize(&state["plan"]).unwrap();
        assert!(fill(&mut state, &mut sessions, &record()));
        let plan = &state["plan"];
        let identity = &plan["identity"];
        assert_eq!((&identity["title"], &identity["year"]), (&json!("Zq Vale"), &json!(2011)));
        assert_eq!(identity["original_language"], "de");
        assert_eq!(plan["wanted"], json!(wanted_languages(Some("de"))));
        assert_ne!(plan["wanted"], json!(wanted_languages(None)));
        let names: Vec<&Value> = (0..4).map(|title| &plan["titles"][title]["role"]["name"]).collect();
        assert_eq!(names, [&json!("Zq River"), &Value::Null, &Value::Null, &Value::Null]);
        assert_eq!(plan["session"]["episode_count"], 8);
        let counts: Vec<&Value> = (0..3).map(|at| &sessions["sessions"][at]["episode_count"]).collect();
        assert_eq!(counts, [&json!(8), &Value::Null, &Value::Null]);
    }

    /// The owner can have answered with another show, and then the record is that one's.
    #[test]
    fn the_plan_of_another_show_gets_no_name_from_this_one() {
        let other = TmdbIdentity { id: 7, ..SHOW };
        let mut state = json!({"plan": plan(other)});
        let before = json!(Plan::deserialize(&state["plan"]).unwrap());
        assert!(!fill(&mut state, &mut Value::Null, &record()));
        assert_eq!(state["plan"], before);
    }

    #[test]
    fn only_the_lookups_that_tmdb_answered_are_made_again() {
        let status = "dischash 200\ndiscid 404\nsearch 200\nsearch-entry 000\nseason-1 200\nseason-2 404\n\
                      season-3 000\ntmdb tv/900201 200\n";
        let searched = r#"{"queries": ["ZQ FILM", "Zq Film"]}"#;
        let asked = Asked::of(&job(&[(STATUS, status), (SEARCH, searched)]));
        let queries = vec!["ZQ FILM".to_string(), "Zq Film".to_string()];
        assert_eq!(asked, Asked { record: Some(SHOW), seasons: vec![1], queries });
        assert_eq!(
            without_tmdbs_answers(status),
            "dischash 200\ndiscid 404\nsearch-entry 000\nseason-2 404\nseason-3 000\n"
        );
        let pending = "dischash 200\nsearch 000\ntmdb tv/900201 500\n";
        assert!(Asked::of(&job(&[(STATUS, pending), (SEARCH, searched)])).is_nothing());
        assert_eq!(without_tmdbs_answers(pending), pending);
    }

    /// The report's own search file has the words that were searched for and no results. The plan would read it as a
    /// search that found nothing.
    #[test]
    fn a_file_that_cannot_help_the_plan_is_not_given_to_it() {
        let tmp = Scratch::new("report-options");
        let ctx = Ctx::for_test(&tmp.0);
        tmp.write("job/tmdb-search.json", r#"{"queries": ["ZQ FILM"]}"#);
        tmp.write("job/engine/state.json", r#"{"id": "job", "plan": null}"#);
        tmp.write("job/engine/sessions.json", "3");
        let options = replay_options(&ctx, "job");
        assert_eq!((options.tmdb_search, options.sessions, options.planned), (None, None, None));
        assert_eq!(options.again, Some(Path::new("job").join("engine").join("state.json")));
        tmp.write("job/tmdb-search.json", r#"{"queries": ["ZQ FILM"], "results": []}"#);
        tmp.write("job/engine/state.json", r#"{"id": "job", "plan": {}}"#);
        let sessions = json!({"format": SESSIONS_FILE_FORMAT, "sessions": []});
        tmp.write("job/engine/sessions.json", &sessions.to_string());
        let options = replay_options(&ctx, "job");
        assert!(options.tmdb_search.is_some() && options.sessions.is_some() && options.planned.is_some());
    }

    /// Most of these are refused as no part of a report too, so each one is tried here with its own reason.
    #[test]
    fn a_name_that_a_disk_cannot_hold_is_refused_with_the_reason() {
        let fault = |names: &[&str]| check_names(names.iter().copied()).err().unwrap_or_default();
        let taken = ["scan.txt", "console.txt", "com10", "com", "a.b/c", "nullx", "a/b", "a/c", "engine/state.json"];
        assert_eq!(fault(&taken), "");
        for name in ["NUL", "con", "CON.txt", "a/Aux.tar.gz", "com1", "LPT9.x", "prn/x"] {
            assert!(fault(&[name]).ends_with(": Windows keeps this name for itself."), "{name}: {}", fault(&[name]));
        }
        for name in ["a.", "a./x", "a/b...", "...", "a "] {
            assert!(fault(&[name]).ends_with(": a name cannot end in a dot or a space."), "{name}: {}", fault(&[name]));
        }
        assert!(fault(&[&"a".repeat(PART_MAX + 1)]).ends_with(": the name is too long."));
        assert_eq!(fault(&[&"a".repeat(PART_MAX)]), "");
        for names in [
            ["a", "a"], ["a", "A"], ["a/b", "a/B"], ["a/b", "A/c"], ["a", "a/b"], ["a/b", "a"], ["A", "a/b"],
        ] {
            let said = fault(&names);
            assert!(said.ends_with("another part has the same name or folder."), "{names:?}: {said}");
        }
        for name in ["state.json", "State.JSON"] {
            assert!(fault(&[name]).contains("that of the engine is `engine/state.json`"), "{name}: {}", fault(&[name]));
        }
    }

    /// Only a replay that compared all may say that all is the same, and only a title that could not be decided again
    /// or a difference fails it.
    #[test]
    fn the_last_line_says_what_was_compared() {
        let all = Compared { decisions: 2, ..Compared::default() };
        let none = Compared::default();
        for (compared, code, line) in [
            (all, 0, SAME),
            (
                Compared { no_ruling: 3, ..all },
                0,
                "The plan and 2 decisions are the same as in the report. 3 fields without a ruling were not compared.",
            ),
            (
                Compared { differences: 1, no_ruling: 1, ..all },
                1,
                "The replay differs from the report in 1 place. 1 field without a ruling was not compared.",
            ),
            (
                Compared { without_decision: 1, ..all },
                0,
                "The plan and 2 decisions are the same as in the report. 1 title has no decision to compare.",
            ),
            (
                Compared { without_decision: 2, ..none },
                0,
                "The plan is the same as in the report. Nothing else was compared: the job has no decision.",
            ),
            (
                Compared { identity_only: true, decisions: 1, ..none },
                0,
                "The plan's identity and 1 decision are the same as in the report. The rest of the plan was not \
                 compared: the job was planned with a lookup pending.",
            ),
            (
                Compared { undecided: 1, without_decision: 2, ..none },
                1,
                "The plan is the same as in the report. 2 titles have no decision to compare. 1 title could not be \
                 decided again.",
            ),
            (Compared { differences: 1, ..all }, 1, "The replay differs from the report in 1 place."),
            (
                Compared { differences: 3, undecided: 2, ..all },
                1,
                "The replay differs from the report in 3 places. 2 titles could not be decided again.",
            ),
        ] {
            assert_eq!(compared.verdict(), (code, line.to_string()), "{compared:?}");
        }
    }

    /// A field that the rules gain has no ruling at first. It is on the replay's side alone, so it is counted.
    #[test]
    fn a_field_of_the_replay_without_a_ruling_is_counted() {
        let mut cleaner = Cleaner::new(&job(&[]), "");
        let plan = json!({"plan": plan(SHOW)});
        cleaner.clean("state.json", &plan);
        // What a sentence quotes is cut by a ruling, so it does not count.
        let quote = json!({"decision": {"decision": {"notes": [{"detail": "stream 2 is kept (8.7 \"Zqtext\")"}]}}});
        let cut = cleaner.clean("decide.json", &quote);
        assert_eq!(cut["decision"]["decision"]["notes"][0]["detail"], "stream 2 is kept (8.7 [cut])");
        assert_eq!(cleaner.no_ruling.len(), 0);
        let mut newer = plan.clone();
        newer["plan"]["zqnew"] = json!({"zq": 1});
        assert_eq!(cleaner.clean("state.json", &newer), cleaner.clean("state.json", &plan));
        assert_eq!(cleaner.no_ruling.len(), 1);
        let line = |no_ruling| Compared { no_ruling, ..Compared::default() }.no_ruling_line();
        assert_eq!(line(0), None);
        let one = "1 field of the replay's own results has no ruling for a report and was not compared.";
        assert_eq!(line(1).as_deref(), Some(one));
        let two = "2 fields of the replay's own results have no ruling for a report and were not compared.";
        assert_eq!(line(2).as_deref(), Some(two));
    }

    #[test]
    fn a_line_holds_no_order_for_the_terminal() {
        let mut out = Vec::new();
        print(&mut out, "a\u{1b}[2J\u{7f}\u{9b}\r\nb\u{202e}\u{200b}\u{feff}\u{61c}\u{ad}\u{180e} é 映\t.");
        let line = "a\\u{1b}[2J\\u{7f}\\u{9b}\\u{d}\\u{a}\
                    b\\u{202e}\\u{200b}\\u{feff}\\u{61c}\\u{ad}\\u{180e} é 映\\u{9}.\n";
        assert_eq!(String::from_utf8(out).unwrap(), line);
    }

    /// Its length says so, and nothing of it is read.
    #[test]
    fn a_file_that_is_too_large_for_a_report_is_refused() {
        let tmp = Scratch::new("report-large");
        let ctx = Ctx::for_test(&tmp.0);
        let file = fs::File::create(tmp.0.join("large.txt")).unwrap();
        file.set_len(64 * 1024 * 1024 + 1).unwrap();
        let fault = Job::read(&ctx, "large.txt").unwrap_err();
        assert_eq!(fault, "large.txt: it is larger than 64 MB, so lazymkv does not read it.");
    }

    #[test]
    fn a_replay_starts_no_program() {
        let error = NoProgram.run("lazymkv-dev-report-test", &[], None).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Unsupported);
    }

    #[test]
    fn a_wrong_command_line_is_a_usage_error() {
        let ctx = Ctx::for_test(&std::env::temp_dir());
        for (words, fault) in [
            (&[][..], "give open or replay, and one file"),
            (&["open"], "give open or replay, and one file"),
            (&["replay", "a", "b"], "give open or replay, and one file"),
            (&["open", "a"], "open needs --out DIR"),
            (&["close", "a", "--out", "b"], "close is not open or replay"),
            (&["replay", "a", "--out"], "argument --out: expected one argument"),
            (&["replay", "a", "--fast"], "unrecognized arguments: --fast"),
        ] {
            let (code, out, err) = call(run, &ctx, words);
            assert_eq!((code, out.as_str()), (2, ""), "{words:?}");
            assert_eq!(err, format!("usage: lazymkv-dev {USAGE}\nlazymkv-dev report: error: {fault}\n"));
        }
        let (code, out, err) = call(run, &ctx, &["replay", "-h"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with(&format!("usage: lazymkv-dev {USAGE}\n")) && out.contains("exit status:"), "{out}");
    }
}
