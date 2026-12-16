//! The whole build (agent mode step 4, task 8): the inputs file a developer writes, and `build_all`, which runs the
//! stages that are already built over stored answers and session folders, in the order the trial's runner ran them:
//! explore, select, check, guard, confirm, replay (PF-6). Nothing is started here and nothing is printed: a person
//! or a later pull request calls it, and the printing is theirs (PF-10). No error text or line holds a label, a
//! reading, a heading, a recognised line or a path from the inputs; they name stages, ids, counts and fixed words.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use lazymkv_core::menu::answer::{
    parse_checker, parse_explorer, parse_reader, BadAnswer, CheckRow, ReadingRow, ANSWER_MAX_BYTES,
};
use lazymkv_core::menu::log::default_shot;
use lazymkv_core::menu::settle::{guard_roles, relevant, GuardLines, PLAY};
use lazymkv_core::menu::validate;
use lazymkv_core::menu::write::new_map;
use lazymkv_platform::{read_plain, PLAIN_TOO_LARGE};
use serde_json::{json, Map, Value};

use super::picture::read_png;
use super::{
    apply_replays, check_entries, confirm, create_map, disputed, fail, inside, load_map, merge_explorer, needs_guard,
    session_log, BuildError, CheckEntry, Checked, Checks, ReplayRun,
};

/// The form word the inputs file must carry.
pub const INPUTS_FORM: &str = "lazymkv menu build inputs v1";

/// The most bytes an inputs file may hold.
pub const INPUTS_MAX_BYTES: u64 = 1_048_576;

/// The longest session or folder name an inputs file may give, in bytes.
const NAME_MAX_BYTES: usize = 200;

/// The explorer's part of the inputs: its sessions' folder (below `sessions`) and its answer file. Def: MB-13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplorerInput {
    /// The folder below `sessions` that holds the explorer's sessions (`eNNN`).
    pub folder: String,
    /// The explorer's answer file (an absolute path).
    pub answer: PathBuf,
}

/// The checker's part of the inputs. Def: MB-13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckerInput {
    /// The checker's answer file (an absolute path); without it only Play can be checked.
    pub answer: Option<PathBuf>,
    /// The check session of each id (`play` or `cNNN`), a folder below `sessions`.
    pub sessions: BTreeMap<String, String>,
}

/// The inputs file below, read whole; its keys, strictly (MB-13; `made` is the caller's, MB-7).
#[derive(Clone, Debug, PartialEq)]
pub struct BuildInputs {
    /// The disc's slug for the new map.
    pub slug: String,
    /// The disc's ID hash for the new map, if known.
    pub disc_id_sha1: Option<String>,
    /// The disc's listing signature for the new map, if known.
    pub listing_sig: Option<String>,
    /// The map's `made` section, stored as given (an object).
    pub made: Value,
    /// The folder that holds every session folder (an absolute path).
    pub sessions: PathBuf,
    /// The explorer's folder and answer.
    pub explorer: ExplorerInput,
    /// The checker's answer and sessions; without it the build ends after the selection.
    pub checker: Option<CheckerInput>,
    /// The reader's answer file (an absolute path), for the third readings.
    pub reader: Option<PathBuf>,
    /// The lines text recognition read, by id (never `play`), for the guard.
    pub guard: BTreeMap<String, GuardLines>,
    /// The stored replay runs by id; without it the build ends after the confirm.
    pub replays: Option<BTreeMap<String, Vec<ReplayRun>>>,
}

/// Why the inputs are refused: one fixed sentence that names a part of the form and quotes nothing from the file.
fn bad(what: &str) -> BuildError {
    fail(format!("the inputs file: {what}"))
}

/// Why the file as a whole is refused: `the inputs file` and the fixed words.
fn bad_file(what: &str) -> BuildError {
    fail(format!("the inputs file {what}"))
}

/// The object `value` of `place` with exactly its `required` keys and any of the `optional` ones.
fn strict<'a>(
    value: &'a Value,
    place: &str,
    required: &[&str],
    optional: &[&str],
) -> Result<&'a Map<String, Value>, BuildError> {
    let Some(object) = value.as_object() else {
        return Err(bad(&format!("`{place}` is not an object")));
    };
    if object.keys().any(|key| !required.contains(&key.as_str()) && !optional.contains(&key.as_str())) {
        return Err(bad(&format!("`{place}` has a key the form does not have")));
    }
    if required.iter().any(|key| !object.contains_key(*key)) {
        return Err(bad(&format!("`{place}` is missing a key the form needs")));
    }
    Ok(object)
}

/// The text at `key` of `object`, which must be a string.
fn text<'a>(object: &'a Map<String, Value>, key: &str, place: &str) -> Result<&'a str, BuildError> {
    object[key].as_str().ok_or_else(|| bad(&format!("`{place}` is not a string")))
}

/// The text at `key` of `object` when it is there and not null, which must be a string.
fn text_or_null(object: &Map<String, Value>, key: &str, place: &str) -> Result<Option<String>, BuildError> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(bad(&format!("`{place}` is not a string or null"))),
    }
}

/// An absolute path.
fn absolute(text: &str, place: &str) -> Result<PathBuf, BuildError> {
    let path = Path::new(text);
    if text.is_empty() || !path.is_absolute() {
        return Err(bad(&format!("`{place}` is not an absolute path")));
    }
    Ok(path.to_path_buf())
}

/// A folder name below `sessions`: relative, plain parts only (no `..`), not empty.
fn session_name(text: &str, place: &str) -> Result<String, BuildError> {
    let path = Path::new(text);
    let plain = path.components().all(|part| matches!(part, Component::Normal(_)));
    if text.is_empty() || text.len() > NAME_MAX_BYTES || path.is_absolute() || !plain {
        return Err(bad(&format!("`{place}` is not a folder name below `sessions`")));
    }
    Ok(text.to_string())
}

/// `play` or `c` and three digits.
fn is_id(text: &str) -> bool {
    let b = text.as_bytes();
    text == PLAY || (b.len() == 4 && b[0] == b'c' && b[1..].iter().all(u8::is_ascii_digit))
}

/// An id key of the object `place`: `play` only when `play_ok`.
fn id_key(key: &str, place: &str, play_ok: bool) -> Result<(), BuildError> {
    if is_id(key) && (play_ok || key != PLAY) {
        Ok(())
    } else {
        Err(bad(&format!("a key of `{place}` is not an id")))
    }
}

/// The part of an object that may be null or missing, as an object.
fn part<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    object.get(key).filter(|v| !v.is_null())
}

fn lines_of(value: &Value, place: &str) -> Result<Vec<String>, BuildError> {
    let list = value.as_array().ok_or_else(|| bad(&format!("`{place}` is not a list of lines")))?;
    list.iter()
        .map(|line| line.as_str().map(str::to_string).ok_or_else(|| bad(&format!("`{place}` is not a list of lines"))))
        .collect()
}

fn read_checker(value: &Value) -> Result<CheckerInput, BuildError> {
    let object = strict(value, "checker", &["answer", "sessions"], &[])?;
    let answer = match &object["answer"] {
        Value::Null => None,
        Value::String(path) => Some(absolute(path, "checker.answer")?),
        _ => return Err(bad("`checker.answer` is not a string or null")),
    };
    let named = object["sessions"].as_object().ok_or_else(|| bad("`checker.sessions` is not an object"))?;
    let mut sessions = BTreeMap::new();
    for (id, name) in named {
        id_key(id, "checker.sessions", true)?;
        let name = name.as_str().ok_or_else(|| bad("a value of `checker.sessions` is not a string"))?;
        sessions.insert(id.clone(), session_name(name, "checker.sessions value")?);
    }
    Ok(CheckerInput { answer, sessions })
}

fn read_guard(value: &Value) -> Result<BTreeMap<String, GuardLines>, BuildError> {
    let named = value.as_object().ok_or_else(|| bad("`guard` is not an object"))?;
    let mut guard = BTreeMap::new();
    for (id, lines) in named {
        id_key(id, "guard", false)?;
        let object = strict(lines, "guard value", &["luma"], &["inverted"])?;
        let luma = lines_of(&object["luma"], "guard luma")?;
        let inverted = match object.get("inverted") {
            None | Some(Value::Null) => None,
            Some(value) => Some(lines_of(value, "guard inverted")?),
        };
        guard.insert(id.clone(), GuardLines { luma, inverted });
    }
    Ok(guard)
}

fn read_replays(value: &Value) -> Result<BTreeMap<String, Vec<ReplayRun>>, BuildError> {
    let named = value.as_object().ok_or_else(|| bad("`replays` is not an object"))?;
    let mut replays = BTreeMap::new();
    for (id, runs) in named {
        id_key(id, "replays", true)?;
        let list = runs.as_array().ok_or_else(|| bad("a value of `replays` is not a list"))?;
        let mut given = Vec::new();
        for run in list {
            let object = strict(run, "replays run", &["session", "exit"], &[])?;
            let session = session_name(text(object, "session", "replays session")?, "replays session")?;
            let exit = object["exit"]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| bad("a run's exit is not a whole number"))?;
            given.push(ReplayRun { session, exit });
        }
        replays.insert(id.clone(), given);
    }
    Ok(replays)
}

/// Reads the inputs file at `path`: at most `INPUTS_MAX_BYTES`, strict JSON, the form `lazymkv menu build inputs v1`,
/// unknown keys refused at every level. `checker`, `reader`, `guard` and `replays` may be null or missing; the
/// build then ends after the last stage it has inputs for. Every problem is one fixed sentence that quotes nothing
/// from the file. Def: MB-13.
pub fn read_inputs(path: &Path) -> Result<BuildInputs, BuildError> {
    let bytes = read_plain(path, INPUTS_MAX_BYTES).map_err(|e| {
        let too_large = e.kind() == io::ErrorKind::InvalidInput
            && e.get_ref().map(ToString::to_string).as_deref() == Some(PLAIN_TOO_LARGE);
        bad_file(if too_large { "is over the size limit" } else { "cannot be read" })
    })?;
    let text_of_file = std::str::from_utf8(&bytes).map_err(|_| bad_file("is not JSON"))?;
    let value: Value = serde_json::from_str(text_of_file).map_err(|_| bad_file("is not JSON"))?;
    let required = ["form", "slug", "made", "sessions", "explorer"];
    let optional = ["disc_id_sha1", "listing_sig", "checker", "reader", "guard", "replays"];
    let top = strict(&value, "the file", &required, &optional)?;
    if top["form"].as_str() != Some(INPUTS_FORM) {
        return Err(bad("`form` is not the form this lazymkv reads"));
    }
    let slug = text(top, "slug", "slug")?.to_string();
    let made = top["made"].clone();
    if !made.is_object() {
        return Err(bad("`made` is not an object"));
    }
    let sessions = absolute(text(top, "sessions", "sessions")?, "sessions")?;
    let explorer = strict(&top["explorer"], "explorer", &["folder", "answer"], &[])?;
    let explorer = ExplorerInput {
        folder: session_name(text(explorer, "folder", "explorer.folder")?, "explorer.folder")?,
        answer: absolute(text(explorer, "answer", "explorer.answer")?, "explorer.answer")?,
    };
    let checker = part(top, "checker").map(read_checker).transpose()?;
    let reader = match part(top, "reader") {
        None => None,
        Some(value) => {
            let object = strict(value, "reader", &["answer"], &[])?;
            Some(absolute(text(object, "answer", "reader.answer")?, "reader.answer")?)
        }
    };
    let guard = part(top, "guard").map(read_guard).transpose()?.unwrap_or_default();
    let replays = part(top, "replays").map(read_replays).transpose()?;
    let disc_id_sha1 = text_or_null(top, "disc_id_sha1", "disc_id_sha1")?;
    let listing_sig = text_or_null(top, "listing_sig", "listing_sig")?;
    // The new map's own validation, so that a value it refuses is the inputs file's fault (exit 2), not a build's.
    if !validate(&new_map(&slug, None, None, None, json!({}))).is_empty() {
        return Err(bad("`slug` is not a slug the map format takes"));
    }
    let whole = new_map(&slug, disc_id_sha1.as_deref(), listing_sig.as_deref(), None, made.clone());
    if !validate(&whole).is_empty() {
        return Err(bad("`disc_id_sha1`, `listing_sig` or `made` is not what the map format takes"));
    }
    Ok(BuildInputs {
        slug,
        disc_id_sha1,
        listing_sig,
        made,
        sessions,
        explorer,
        checker,
        reader,
        guard,
        replays,
    })
}

/// What a build did. `stage` is the last stage that ran, `reason` is set when the build ended because there was
/// nothing to confirm, and `lines` are the printed lines but the last, one for each stage that prints (PF-10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildOutcome {
    /// The last stage that ran: `explore`, `select`, `confirm` or `replay`.
    pub stage: &'static str,
    /// Why the build ended before the check: `no role choice` or `play has no effect`.
    pub reason: Option<&'static str>,
    /// The lines of the stages, in order, without the last line.
    pub lines: Vec<String>,
}

/// Why a build stopped: the stage that failed, the reason, and the lines of the stages that finished before it, so a
/// caller can print what was done and then the failure (FR-1). The reason is a fixed sentence that names ids, counts
/// and fixed words only; it quotes nothing from an answer or a session. Def: PF-10, FR-1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildFailure {
    /// The stage that failed: `explore`, `select`, `check`, `guard`, `confirm` or `replay`.
    pub stage: &'static str,
    /// Why it failed, in fixed words.
    pub reason: String,
    /// The lines of the stages that finished before the failure, in order.
    pub lines: Vec<String>,
}

impl std::fmt::Display for BuildFailure {
    /// `STAGE: REASON`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.stage, self.reason)
    }
}

/// The error of a stage as a failure of the build at `stage`, with the lines printed so far.
fn at(stage: &'static str, lines: &[String]) -> impl FnOnce(BuildError) -> BuildFailure {
    let lines = lines.to_vec();
    move |error| BuildFailure { stage, reason: error.0, lines }
}

/// The real path of a session `name` below `sessions`, when it is inside (see `inside`).
fn real_session(sessions: &Path, name: &str) -> Option<PathBuf> {
    inside(sessions, &sessions.join(name))
}

/// The answer file `path` read as a plain file of at most `ANSWER_MAX_BYTES` and parsed by `parse`; a problem is a
/// fixed sentence naming only the role (an answer's own words can quote the file). Def: MB-13.
fn read_answer<T>(
    path: &Path,
    role: &str,
    parse: fn(&[u8]) -> Result<T, BadAnswer>,
) -> Result<T, BuildError> {
    let bytes = read_plain(path, ANSWER_MAX_BYTES as u64)
        .map_err(|_| fail(format!("the {role}'s answer cannot be read")))?;
    parse(&bytes).map_err(|_| fail(format!("the {role}'s answer is not of its form")))
}

/// A shot name as the trial's tool takes it: one or two lower-case letters, then one to three digits.
fn is_shot(name: &str) -> bool {
    let b = name.as_bytes();
    let letters = b.iter().take_while(|c| c.is_ascii_lowercase()).count();
    let digits = b.len() - letters;
    (1..=2).contains(&letters) && (1..=3).contains(&digits) && b[letters..].iter().all(u8::is_ascii_digit)
}

/// The check session's label frame when it can be read, as the trial's `_frame` finds it: the session's folder is a
/// real folder inside `sessions` (not a link) whose log `session_log` reads; the shot is the check's `label_shot`, or
/// the log's default shot for Play or when there is none; the name fits the shot pattern; and the full-size
/// `<shot>.png` there reads as a picture. The path is built from `sessions` as it is spelled. Def: PF-6.
fn frame_png(sessions: &Path, id: &str, checked: &Checked) -> Option<PathBuf> {
    let dir = sessions.join(&checked.session);
    let is_folder = fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
    let real = inside(sessions, &dir).filter(|_| is_folder)?;
    let log = session_log(&real).ok()?;
    let shot = match (&checked.label_shot, id) {
        (Some(shot), id) if id != PLAY => Some(shot.clone()),
        _ => default_shot(&log),
    }
    .filter(|shot| is_shot(shot))?;
    let name = format!("{shot}.png");
    read_png(&real.join(&name))?;
    Some(dir.join(name))
}

/// Whether the check session's label frame can be read (see `frame_png`).
#[cfg(test)]
fn frame_readable(sessions: &Path, id: &str, checked: &Checked) -> bool {
    frame_png(sessions, id, checked).is_some()
}

/// The folders above `out` that do not exist yet, innermost first.
fn missing_parents(out: &Path) -> Vec<PathBuf> {
    let missing = |a: &&Path| !a.as_os_str().is_empty() && fs::symlink_metadata(a).is_err();
    out.parent().map(|p| p.ancestors().take_while(missing).map(Path::to_path_buf).collect()).unwrap_or_default()
}

/// Takes `out` away again, and the parent folders that were made for it when they are empty.
fn take_away(out: &Path, parents: &[PathBuf]) {
    let _ = fs::remove_dir_all(out);
    for folder in parents {
        if fs::remove_dir(folder).is_err() {
            break;
        }
    }
}

/// What `Build::explore` starts from: the new map's names and the folders the explorer worked in. Def: FR-1.
pub struct BuildStart<'a> {
    /// The disc's slug for the new map.
    pub slug: &'a str,
    /// The disc's ID hash for the new map, if known.
    pub disc_id_sha1: Option<&'a str>,
    /// The disc's listing signature for the new map, if known.
    pub listing_sig: Option<&'a str>,
    /// The map's `made` section, stored as given (an object).
    pub made: Value,
    /// The folder that holds every session folder.
    pub sessions: &'a Path,
    /// The explorer's folder (below `sessions`) and answer file.
    pub explorer: &'a ExplorerInput,
}

/// A check session's full-size picture of the label's frame: `<shot>.png` in that session's folder, as `sessions`
/// is spelled. Def: FR-1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The id the frame belongs to.
    pub id: String,
    /// The picture, which reads.
    pub png: PathBuf,
}

/// How far a build has come; the order the stages are taken in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Explored,
    Selected,
    Checked,
    Thirds,
    Confirmed,
    Replayed,
}

/// The sentence of a stage called out of its order.
const OUT_OF_ORDER: &str = "the stages are out of order";

/// A build in progress: `build_all`'s stages as calls that keep their state between them, so that a caller can do
/// something (start an agent program) between two of them. Taken in the order `explore`, `select`, `check`,
/// `third_readings`, `confirm`, `replay`; a call out of its order is refused and changes nothing. After a stage that
/// failed the build stays at the step before it, so the same stage may be called again: `confirm` writes all or
/// nothing, and `replay` refuses before it writes anything. Def: FR-1.
pub struct Build {
    out: PathBuf,
    sessions: PathBuf,
    explorer_folder: PathBuf,
    label_shots: BTreeMap<(String, String), String>,
    ids: Vec<String>,
    lines: Vec<String>,
    step: Step,
    /// Set when `select` ended the build well; no later stage runs.
    ended: bool,
    checks: Checks,
    not_checked: Vec<String>,
    check_folders: Vec<PathBuf>,
    in_dispute: Vec<Frame>,
    thirds: BTreeMap<String, ReadingRow>,
    checked: Vec<String>,
}

impl Build {
    /// Stage 1, explore: the explorer's answer is read first (a bad answer makes no folder), then the empty map is
    /// made in `out` (which must not exist) and the answer merged. A failure takes `out` away again. Def: FR-1.
    pub fn explore(start: BuildStart, out: &Path) -> Result<Build, BuildFailure> {
        let explorer = read_answer(&start.explorer.answer, "explorer", parse_explorer).map_err(at("explore", &[]))?;
        let sessions = start.sessions;
        if !fs::metadata(sessions).is_ok_and(|m| m.is_dir()) {
            return Err(at("explore", &[])(fail("the sessions folder is missing")));
        }
        let Some(explorer_folder) = real_session(sessions, &start.explorer.folder).filter(|real| real.is_dir()) else {
            return Err(at("explore", &[])(fail("the explorer's sessions folder is missing")));
        };
        let parents = missing_parents(out);
        create_map(out, start.slug, start.disc_id_sha1, start.listing_sig, start.made).map_err(at("explore", &[]))?;
        let explored = match merge_explorer(out, &explorer, sessions, &start.explorer.folder) {
            Ok(report) => report,
            Err(error) => {
                take_away(out, &parents);
                return Err(at("explore", &[])(error));
            }
        };
        let lines = vec![format!("explore choices={} dropped={}", explored.choices_found, explored.claims_dropped)];
        Ok(Build {
            out: out.to_path_buf(),
            sessions: sessions.to_path_buf(),
            explorer_folder,
            label_shots: explored.label_shots,
            ids: Vec::new(),
            lines,
            step: Step::Explored,
            ended: false,
            checks: Checks::new(),
            not_checked: Vec::new(),
            check_folders: Vec::new(),
            in_dispute: Vec::new(),
            thirds: BTreeMap::new(),
            checked: Vec::new(),
        })
    }

    /// The refusal of a call at `stage` unless the build is at one of `steps` and has not ended.
    fn ready(&self, stage: &'static str, steps: std::ops::RangeInclusive<Step>) -> Result<(), BuildFailure> {
        if self.ended || !steps.contains(&self.step) {
            return Err(at(stage, &self.lines)(fail(OUT_OF_ORDER)));
        }
        Ok(())
    }

    /// Stage 2, select: `Some("no role choice")` or `Some("play has no effect")` when the build ends well here.
    pub fn select(&mut self) -> Result<Option<&'static str>, BuildFailure> {
        self.ready("select", Step::Explored..=Step::Explored)?;
        let selection = relevant(&load_map(&self.out).map_err(at("select", &self.lines))?);
        self.lines.push(format!("select ids={} streams={}", selection.ids.len(), selection.numbers.len()));
        self.step = Step::Selected;
        let ids = selection.ids;
        let reason = if !ids.iter().any(|id| id != PLAY) {
            Some("no role choice")
        } else if !ids.iter().any(|id| id == PLAY) {
            Some("play has no effect")
        } else {
            None
        };
        self.ended = reason.is_some();
        self.ids = ids;
        Ok(reason)
    }

    /// What the checker is bound to: the selected ids but Play, each with its script and label shot.
    pub fn check_entries(&self) -> Result<Vec<CheckEntry>, BuildFailure> {
        self.ready("check", Step::Selected..=Step::Replayed)?;
        check_entries(&self.out, &self.label_shots, &self.ids).map_err(at("check", &self.lines))
    }

    /// Stage 3, check: binds the checker's answer and sessions to the ids; each selected id but Play is checked only
    /// when it has a script, a session and a row in the answer, Play when `checker.sessions` names a session. The
    /// others are kept as `not checked`. Refuses a check session inside the explorer's folder (FR-2).
    pub fn check(&mut self, checker: &CheckerInput) -> Result<(), BuildFailure> {
        self.ready("check", Step::Selected..=Step::Selected)?;
        let (lines, ids) = (&self.lines, &self.ids);
        let rows: BTreeMap<String, CheckRow> = match &checker.answer {
            Some(path) => read_answer(path, "checker", parse_checker)
                .map_err(at("check", lines))?
                .into_iter()
                .map(|row| (row.id.clone(), row))
                .collect(),
            None => BTreeMap::new(),
        };
        let entries = check_entries(&self.out, &self.label_shots, ids).map_err(at("check", lines))?;
        let mut checks = Checks::new();
        let mut not_checked: Vec<String> = Vec::new();
        for id in ids.iter().filter(|id| id.as_str() != PLAY) {
            let found = (entries.iter().find(|e| &e.id == id), checker.sessions.get(id), rows.get(id));
            match found {
                (Some(entry), Some(session), Some(row)) => {
                    let (session, row) = (session.clone(), Some(row.clone()));
                    checks.insert(id.clone(), Checked { session, row, label_shot: entry.label_shot.clone() });
                }
                _ => not_checked.push(id.clone()),
            }
        }
        match checker.sessions.get(PLAY) {
            Some(session) => {
                checks.insert(PLAY.to_string(), Checked { session: session.clone(), row: None, label_shot: None });
            }
            None => not_checked.push(PLAY.to_string()),
        }
        // The real paths of the check sessions: none may be the explorer's own (FR-2).
        let mut check_folders: Vec<PathBuf> = Vec::new();
        for (id, checked) in &checks {
            let Some(real) = real_session(&self.sessions, &checked.session) else { continue };
            if real.starts_with(&self.explorer_folder) {
                let reason = format!("the check session of {id} is inside the explorer's folder");
                return Err(at("check", lines)(fail(reason)));
            }
            check_folders.push(real);
        }
        let mut in_dispute = Vec::new();
        for id in disputed(&self.out, &checks).map_err(at("check", lines))? {
            if let Some(png) = frame_png(&self.sessions, &id, &checks[&id]) {
                in_dispute.push(Frame { id, png });
            }
        }
        self.checks = checks;
        self.not_checked = not_checked;
        self.check_folders = check_folders;
        self.in_dispute = in_dispute;
        self.step = Step::Checked;
        Ok(())
    }

    /// The ids in dispute whose frame reads, in the map's order.
    pub fn disputed(&self) -> Result<Vec<Frame>, BuildFailure> {
        self.ready("check", Step::Checked..=Step::Thirds)?;
        Ok(self.in_dispute.clone())
    }

    /// Stage 3b, the third readings: `reader` is read only when `disputed` is not empty; only the readings of ids in
    /// dispute are kept.
    pub fn third_readings(&mut self, reader: Option<&Path>) -> Result<(), BuildFailure> {
        self.ready("check", Step::Checked..=Step::Checked)?;
        let mut thirds: BTreeMap<String, ReadingRow> = BTreeMap::new();
        if let (Some(path), false) = (reader, self.in_dispute.is_empty()) {
            for reading in read_answer(path, "reader", parse_reader).map_err(at("check", &self.lines))? {
                if self.in_dispute.iter().any(|frame| frame.id == reading.id) {
                    thirds.insert(reading.id.clone(), reading);
                }
            }
        }
        self.thirds = thirds;
        self.step = Step::Thirds;
        Ok(())
    }

    /// The ids `needs_guard` gives, in the map's order.
    fn guarded(&self) -> Result<Vec<String>, BuildFailure> {
        needs_guard(&self.out, &self.checks, &self.thirds).map_err(at("guard", &self.lines))
    }

    /// The ids the guard must read whose frame reads. Never Play.
    pub fn guard_frames(&self) -> Result<Vec<Frame>, BuildFailure> {
        self.ready("guard", Step::Thirds..=Step::Thirds)?;
        Ok(self
            .guarded()?
            .into_iter()
            .filter(|id| id != PLAY)
            .filter_map(|id| {
                let png = frame_png(&self.sessions, &id, &self.checks[&id])?;
                Some(Frame { id, png })
            })
            .collect())
    }

    /// Stage 5 and 6, guard and confirm: each id `needs_guard` gives gets the roles of its guard lines when there are
    /// lines and a readable frame, else none (lines for other ids are ignored). Gives the checked ids, which are the
    /// ones to replay.
    pub fn confirm(&mut self, guard: &BTreeMap<String, GuardLines>) -> Result<Vec<String>, BuildFailure> {
        self.ready("confirm", Step::Thirds..=Step::Thirds)?;
        let mut roles = BTreeMap::new();
        for id in self.guarded()? {
            let found = match guard.get(&id) {
                Some(found) if frame_png(&self.sessions, &id, &self.checks[&id]).is_some() => guard_roles(found),
                _ => Vec::new(),
            };
            roles.insert(id, found);
        }
        let report = confirm(&self.out, &self.sessions, &self.checks, &self.thirds, &roles)
            .map_err(at("confirm", &self.lines))?;
        let mut kept: Vec<&str> = self.not_checked.iter().map(String::as_str).collect();
        kept.extend(report.kept.keys().map(String::as_str).filter(|id| !self.not_checked.iter().any(|n| n == id)));
        self.lines.push(format!(
            "confirm checked={} kept={} relabelled={} split={}",
            report.checked.len(),
            kept.len(),
            report.relabelled.len(),
            report.split.len()
        ));
        self.checked = report.checked;
        self.step = Step::Confirmed;
        Ok(self.checked.clone())
    }

    /// Stage 7, replay: only the ids `confirm` checked are replayed, each with its runs; an id without runs is left
    /// out. Refuses a replay session inside the explorer's folder, and one that is also a check session (FR-2).
    pub fn replay(&mut self, runs: &BTreeMap<String, Vec<ReplayRun>>) -> Result<(), BuildFailure> {
        self.ready("replay", Step::Confirmed..=Step::Confirmed)?;
        let runs: BTreeMap<String, Vec<ReplayRun>> = self
            .checked
            .iter()
            .filter_map(|id| runs.get(id).filter(|runs| !runs.is_empty()).map(|runs| (id.clone(), runs.clone())))
            .collect();
        for (id, given) in &runs {
            for run in given {
                let Some(real) = real_session(&self.sessions, &run.session) else { continue };
                let reason = if real.starts_with(&self.explorer_folder) {
                    format!("a replay session of {id} is inside the explorer's folder")
                } else if self.check_folders.contains(&real) {
                    format!("a replay session of {id} is also a check session")
                } else {
                    continue;
                };
                return Err(at("replay", &self.lines)(fail(reason)));
            }
        }
        let (replayed, failed) = if runs.is_empty() {
            (0, 0)
        } else {
            let done = apply_replays(&self.out, &self.sessions, &runs).map_err(at("replay", &self.lines))?;
            (done.replayed.len(), done.failed.len())
        };
        self.lines.push(format!("replay replayed={replayed} failed={failed}"));
        self.step = Step::Replayed;
        Ok(())
    }

    /// The last stage that ran: `explore`, `select`, `check`, `confirm` or `replay`.
    pub fn stage(&self) -> &'static str {
        match self.step {
            Step::Explored => "explore",
            Step::Selected => "select",
            Step::Checked | Step::Thirds => "check",
            Step::Confirmed => "confirm",
            Step::Replayed => "replay",
        }
    }

    /// The lines of the stages that ran, in order.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }
}

/// Runs every stage the inputs hold (as the stages of `Build`), in the order explore, select, check, guard, confirm,
/// replay, and leaves the map folder `out` (which must not exist). The wiring is the trial runner's (PF-6):
///
/// 1. explore: the explorer's answer is read first (a bad answer makes no folder), then the empty map is made and the
///    answer merged (`explore choices=N dropped=N`). A failure here takes `out` away again.
/// 2. select: `relevant` (`select ids=N streams=N`). With no id but Play the build ends (`no role choice`); without
///    Play among the ids it ends too (`play has no effect`).
/// 3. check: without `checker` the build ends here. Each selected id but Play is checked only when it has a script,
///    a session in `checker.sessions` and a row in the checker's answer; Play is checked when `checker.sessions`
///    names a session. The others are kept as `not checked`.
/// 4. third readings: only for an id `disputed` gives, whose check session's label frame can be read, and that the
///    reader's answer holds.
/// 5. guard: for each id `needs_guard` gives, the roles of the guard lines when there are lines and a readable
///    frame, else none (`guard` ids that `needs_guard` does not give are ignored).
/// 6. confirm (`confirm checked=N kept=N relabelled=N split=N`, `kept` counting the `not checked` ids and the ids
///    confirm kept, each once).
/// 7. replay: without `replays` the build ends. Only the ids confirm checked are replayed, each with its runs; an id
///    without runs is left out (`replay replayed=N failed=N`).
///
/// Refused before the stage that would use it, since a level may only be earned by separate sessions (FR-2): at
/// `check`, a check session inside the explorer's own folder (`sessions/<explorer.folder>`); at `replay`, a replay
/// session inside it, and a session that is both a check session and a replay session. Refused at `explore` before
/// any folder is made: a `sessions` folder or an explorer's folder that is not a folder (FR-3).
///
/// A failure leaves the folder as the last finished stage left it (a failure at the explore leaves none) and returns
/// the stage, the reason and the lines of the stages before it (`BuildFailure`). Nothing is printed. Def: PF-6,
/// PF-10, MB-13, FR-1.
pub fn build_all(inputs: &BuildInputs, out: &Path) -> Result<BuildOutcome, BuildFailure> {
    let start = BuildStart {
        slug: &inputs.slug,
        disc_id_sha1: inputs.disc_id_sha1.as_deref(),
        listing_sig: inputs.listing_sig.as_deref(),
        made: inputs.made.clone(),
        sessions: &inputs.sessions,
        explorer: &inputs.explorer,
    };
    let mut build = Build::explore(start, out)?;
    let ended = |build: &Build, reason| BuildOutcome {
        stage: build.stage(),
        reason,
        lines: build.lines().to_vec(),
    };
    let reason = build.select()?;
    let Some(checker) = inputs.checker.as_ref().filter(|_| reason.is_none()) else {
        return Ok(ended(&build, reason));
    };
    build.check(checker)?;
    build.third_readings(inputs.reader.as_deref())?;
    build.confirm(&inputs.guard)?;
    let Some(given) = &inputs.replays else {
        return Ok(ended(&build, None));
    };
    build.replay(given)?;
    Ok(ended(&build, None))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use lazymkv_core::menu::settle::GuardLines;
    use lazymkv_core::testsupport::{menu_log_text, Scratch};
    use serde_json::{json, Value};

    use super::*;
    use crate::menu_build::picture::{write_png_new, Picture};

    const SECTION: &str = "Made-up audio menu";
    const LABEL: &str = "Made-up commentary";
    const GUARD_LINE: &str = "Made-up guard commentary line";

    fn script(name: &str) -> String {
        format!("# made-up script {name}\nDOWN\nENTER\nwait 4000\nstate\nquit\n")
    }

    /// A lit frame of 40 x 20 pixels, its colour set by `seed`.
    fn frame(seed: u8) -> Picture {
        let rgb = (0..40 * 20).flat_map(|i| [seed, (i % 200) as u8 + 40, 90]).collect();
        Picture { width: 40, height: 20, rgb }
    }

    fn put(root: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn put_png(root: &Path, rel: &str, seed: u8) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_png_new(&path, &frame(seed)).unwrap();
    }

    fn session(sessions: &Path, rel: &str, script_of: &str, audio: i64) {
        put(sessions, &format!("{rel}/script.txt"), script(script_of));
        put(sessions, &format!("{rel}/log.txt"), menu_log_text("00800", audio, 4095, false, 4.25));
    }

    fn claim(label: &str, session: &str) -> Value {
        json!({"section": SECTION, "label": label, "kind": "audio", "surface": "main", "applies": "at-play",
               "session": session, "label_shot": "a1"})
    }

    fn answer_text(role: &str, key: &str, rows: Value, extra: Value) -> String {
        let mut answer = json!({"form": "lazymkv menu agent answer v1", "role": role, key: rows});
        if let (Some(into), Some(from)) = (answer.as_object_mut(), extra.as_object()) {
            into.extend(from.clone());
        }
        answer.to_string()
    }

    /// One made-up disc on disk: the explorer's play and two audio claims (the first has a role word), the check
    /// sessions of Play and c001, three replays of each, and an explorer, a checker and a reader answer.
    struct World {
        scratch: Scratch,
    }

    impl World {
        fn new(tag: &str) -> World {
            let world = World { scratch: Scratch::new(tag) };
            let sessions = world.sessions();
            put(&sessions, "explorer-1/e001/script.txt", script("e001"));
            for (name, audio) in [("e002", 1), ("e003", 2), ("e004", 3)] {
                session(&sessions, &format!("explorer-1/{name}"), name, audio);
            }
            put_png(&sessions, "explorer-1/e003/a1_half.png", 30);
            put_png(&sessions, "explorer-1/e004/a1_half.png", 60);
            session(&sessions, "play/v-play-1", "e002", 1);
            session(&sessions, "checker-1/v-c001-1", "e003", 2);
            put_png(&sessions, "checker-1/v-c001-1/a1_half.png", 90);
            put_png(&sessions, "checker-1/v-c001-1/a1.png", 90);
            for n in 1..=3 {
                session(&sessions, &format!("replay-play-{n}"), "e002", 1);
                session(&sessions, &format!("replay-c001-{n}"), "e003", 2);
            }
            let root = world.scratch.0.clone();
            let explorer = answer_text(
                "explorer",
                "choices",
                json!([claim(LABEL, "e003"), claim("Made-up stereo", "e004")]),
                json!({"start": {"session": "e001", "passed": [], "seconds_to_menu": null},
                       "play": {"label": "PLAY", "session": "e002"},
                       "not_mapped": [], "quirks": [], "blocker": ""}),
            );
            put(&root, "answers/explorer.json", explorer);
            world.write_checker("made-up  COMMENTARY");
            world.write_reader("something else entirely");
            world
        }

        fn write_checker(&self, reading: &str) {
            let row = json!({"id": "c001", "highlights": "one", "printed": "text", "heading": SECTION,
                             "reading": reading});
            put(&self.scratch.0, "answers/checker.json", answer_text("checker", "checks", json!([row]), json!({})));
        }

        fn write_reader(&self, reading: &str) {
            let row = json!({"id": "c001", "printed": "text", "heading": SECTION, "reading": reading});
            put(&self.scratch.0, "answers/reader.json", answer_text("reader", "readings", json!([row]), json!({})));
        }

        fn sessions(&self) -> PathBuf {
            self.scratch.0.join("sessions")
        }

        fn out(&self) -> PathBuf {
            self.scratch.0.join("out")
        }

        fn inputs(&self) -> BuildInputs {
            let runs = |name: &str| {
                (1..=3).map(|n| ReplayRun { session: format!("replay-{name}-{n}"), exit: 0 }).collect::<Vec<_>>()
            };
            BuildInputs {
                slug: "made-up-1".into(),
                disc_id_sha1: None,
                listing_sig: None,
                made: json!({"by": "agent-explorer", "date": "2026-12-10"}),
                sessions: self.sessions(),
                explorer: ExplorerInput {
                    folder: "explorer-1".into(),
                    answer: self.scratch.0.join("answers/explorer.json"),
                },
                checker: Some(CheckerInput {
                    answer: Some(self.scratch.0.join("answers/checker.json")),
                    sessions: BTreeMap::from([
                        ("play".to_string(), "play/v-play-1".to_string()),
                        ("c001".to_string(), "checker-1/v-c001-1".to_string()),
                    ]),
                }),
                reader: Some(self.scratch.0.join("answers/reader.json")),
                guard: BTreeMap::from([(
                    "c001".to_string(),
                    GuardLines { luma: vec![GUARD_LINE.to_string()], inverted: None },
                )]),
                replays: Some(BTreeMap::from([
                    ("play".to_string(), runs("play")),
                    ("c001".to_string(), runs("c001")),
                ])),
            }
        }

        fn map(&self) -> Value {
            load_map(&self.out()).unwrap()
        }
    }

    fn level(map: &Value, id: &str) -> String {
        let entry = lazymkv_core::menu::settle::entry_by_id(map, id).unwrap();
        entry["check"]["level"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_full_build_checks_and_replays_play_and_the_role_choice() {
        let world = World::new("build-all-full");
        let outcome = build_all(&world.inputs(), &world.out()).unwrap();
        assert_eq!(outcome.stage, "replay");
        assert_eq!(outcome.reason, None);
        assert_eq!(
            outcome.lines,
            [
                "explore choices=2 dropped=0",
                "select ids=2 streams=1",
                "confirm checked=2 kept=0 relabelled=0 split=0",
                "replay replayed=2 failed=0",
            ]
        );
        let map = world.map();
        let levels = [level(&map, "play"), level(&map, "c001"), level(&map, "c002")];
        assert_eq!(levels, ["replayed", "replayed", "read"]);
    }

    #[test]
    fn without_a_checker_the_build_ends_after_the_selection() {
        let world = World::new("build-all-no-checker");
        let mut inputs = world.inputs();
        inputs.checker = None;
        let outcome = build_all(&inputs, &world.out()).unwrap();
        assert_eq!((outcome.stage, outcome.reason), ("select", None));
        assert_eq!(outcome.lines.len(), 2);
        assert_eq!(level(&world.map(), "c001"), "read");
    }

    #[test]
    fn an_id_without_a_checker_session_is_kept_as_not_checked_and_stays_at_read() {
        let world = World::new("build-all-no-session");
        let mut inputs = world.inputs();
        inputs.checker.as_mut().unwrap().sessions.remove("c001");
        let outcome = build_all(&inputs, &world.out()).unwrap();
        assert_eq!(outcome.lines[2], "confirm checked=1 kept=1 relabelled=0 split=0");
        assert_eq!(outcome.lines[3], "replay replayed=1 failed=0", "c001 is not checked, so it is not replayed");
        let map = world.map();
        assert_eq!((level(&map, "play"), level(&map, "c001")), ("replayed".into(), "read".into()));
        assert_eq!(map["choices"][0]["check"]["replays"], 0);
    }

    #[test]
    fn a_null_checker_answer_checks_only_play() {
        let world = World::new("build-all-null-answer");
        let mut inputs = world.inputs();
        inputs.checker.as_mut().unwrap().answer = None;
        inputs.replays = None;
        let outcome = build_all(&inputs, &world.out()).unwrap();
        assert_eq!(outcome.stage, "confirm");
        assert_eq!(outcome.lines[2], "confirm checked=1 kept=1 relabelled=0 split=0");
        let map = world.map();
        assert_eq!((level(&map, "play"), level(&map, "c001")), ("checked".into(), "read".into()));
    }

    #[test]
    fn a_choice_without_a_row_in_the_checkers_answer_is_kept_as_not_checked() {
        let world = World::new("build-all-no-row");
        put(&world.scratch.0, "answers/checker.json", answer_text("checker", "checks", json!([]), json!({})));
        let outcome = build_all(&world.inputs(), &world.out()).unwrap();
        assert_eq!(outcome.lines[2], "confirm checked=1 kept=1 relabelled=0 split=0");
        assert_eq!(level(&world.map(), "c001"), "read");
    }

    #[test]
    fn replays_for_an_id_that_was_not_checked_are_ignored() {
        let world = World::new("build-all-replays-ignored");
        let mut inputs = world.inputs();
        inputs.checker.as_mut().unwrap().sessions.remove("c001");
        let runs = vec![ReplayRun { session: "replay-nowhere-1".into(), exit: 1 }];
        inputs.replays.as_mut().unwrap().insert("c001".into(), runs);
        inputs.replays.as_mut().unwrap().insert("c009".into(), vec![]);
        let outcome = build_all(&inputs, &world.out()).unwrap();
        assert_eq!(outcome.lines[3], "replay replayed=1 failed=0");
    }

    #[test]
    fn a_checked_id_without_runs_is_left_out_of_the_replays() {
        let world = World::new("build-all-no-runs");
        let mut inputs = world.inputs();
        inputs.replays.as_mut().unwrap().remove("c001");
        inputs.replays.as_mut().unwrap().insert("play".into(), vec![]);
        let outcome = build_all(&inputs, &world.out()).unwrap();
        assert_eq!(outcome.lines[3], "replay replayed=0 failed=0");
        assert_eq!(level(&world.map(), "c001"), "checked");
    }

    #[test]
    fn empty_replays_print_zeros_and_without_replays_the_build_ends_at_the_confirm() {
        let world = World::new("build-all-empty-replays");
        let mut inputs = world.inputs();
        inputs.replays = Some(BTreeMap::new());
        let outcome = build_all(&inputs, &world.out()).unwrap();
        assert_eq!((outcome.stage, outcome.lines[3].as_str()), ("replay", "replay replayed=0 failed=0"));
        let other = World::new("build-all-no-replays");
        let mut inputs = other.inputs();
        inputs.replays = None;
        let outcome = build_all(&inputs, &other.out()).unwrap();
        assert_eq!((outcome.stage, outcome.lines.len()), ("confirm", 3));
    }

    #[test]
    fn a_disputed_label_is_settled_by_the_readers_third_reading() {
        let world = World::new("build-all-third");
        world.write_checker("made-up other");
        let none = {
            let mut inputs = world.inputs();
            inputs.reader = None;
            build_all(&inputs, &world.out()).unwrap()
        };
        assert_eq!(none.lines[2], "confirm checked=1 kept=1 relabelled=0 split=0", "no reader: kept");
        let with = World::new("build-all-third-read");
        with.write_checker("made-up other");
        with.write_reader("made-up commentary");
        let outcome = build_all(&with.inputs(), &with.out()).unwrap();
        assert_eq!(outcome.lines[2], "confirm checked=2 kept=0 relabelled=0 split=0");
    }

    #[test]
    fn a_third_reading_for_an_id_that_is_not_disputed_is_ignored() {
        let world = World::new("build-all-third-ignored");
        world.write_reader("something that would fail the check if it were used");
        let outcome = build_all(&world.inputs(), &world.out()).unwrap();
        assert_eq!(outcome.lines[2], "confirm checked=2 kept=0 relabelled=0 split=0");
    }

    #[test]
    fn a_bad_reader_answer_is_only_read_when_an_id_is_disputed() {
        let world = World::new("build-all-bad-reader");
        put(&world.scratch.0, "answers/reader.json", "not json");
        assert!(build_all(&world.inputs(), &world.out()).is_ok(), "nothing is disputed, so it is never read");
        let disputed = World::new("build-all-bad-reader-2");
        disputed.write_checker("made-up other");
        put(&disputed.scratch.0, "answers/reader.json", "not json");
        let error = build_all(&disputed.inputs(), &disputed.out()).unwrap_err();
        assert_eq!(error.to_string(), "check: the reader's answer is not of its form");
        assert_eq!(error.lines, ["explore choices=2 dropped=0", "select ids=2 streams=1"]);
    }

    #[test]
    fn guard_lines_for_an_id_that_needs_no_guard_are_ignored() {
        let world = World::new("build-all-guard-ignored");
        let mut inputs = world.inputs();
        let lines = GuardLines { luma: vec![GUARD_LINE.to_string()], inverted: None };
        inputs.guard.insert("c002".into(), lines.clone());
        inputs.guard.insert("c077".into(), lines);
        let outcome = build_all(&inputs, &world.out()).unwrap();
        assert_eq!(outcome.lines[2], "confirm checked=2 kept=0 relabelled=0 split=0");
    }

    #[test]
    fn an_id_that_needs_a_guard_gets_no_roles_without_lines_or_without_a_readable_frame() {
        let world = World::new("build-all-guard-none");
        let mut inputs = world.inputs();
        inputs.guard.clear();
        let outcome = build_all(&inputs, &world.out()).unwrap();
        assert_eq!(outcome.lines[2], "confirm checked=1 kept=1 relabelled=0 split=0", "no lines: no role found");
        let other = World::new("build-all-guard-no-frame");
        fs::remove_file(other.sessions().join("checker-1/v-c001-1/a1.png")).unwrap();
        let outcome = build_all(&other.inputs(), &other.out()).unwrap();
        assert_eq!(outcome.lines[2], "confirm checked=1 kept=1 relabelled=0 split=0", "no frame: no role found");
    }

    #[test]
    fn a_failure_at_confirm_leaves_the_explored_map_whole_and_names_the_stage() {
        let world = World::new("build-all-confirm-fails");
        let mut inputs = world.inputs();
        inputs.checker.as_mut().unwrap().sessions.insert("c001".into(), "../outside/v-c001-1".into());
        let error = build_all(&inputs, &world.out()).unwrap_err();
        assert_eq!(error.stage, "confirm");
        assert_eq!(error.reason, "the check session of c001 is outside the sessions folder");
        assert_eq!(error.lines, ["explore choices=2 dropped=0", "select ids=2 streams=1"]);
        let map = world.map();
        assert_eq!((map["choices"].as_array().unwrap().len(), level(&map, "c001")), (2, "read".to_string()));
        assert_eq!(level(&map, "play"), "read");
        assert!(world.out().join("scripts/c001.txt").is_file());
    }

    #[test]
    fn a_failure_at_replay_leaves_the_confirmed_map_and_names_the_stage() {
        let world = World::new("build-all-replay-fails");
        let mut inputs = world.inputs();
        let runs = vec![ReplayRun { session: "../outside".into(), exit: 0 }];
        inputs.replays.as_mut().unwrap().insert("c001".into(), runs);
        let error = build_all(&inputs, &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "replay: a replay session of c001 is outside the sessions folder");
        assert_eq!(error.lines.len(), 3, "the lines of explore, select and confirm");
        assert_eq!(level(&world.map(), "c001"), "checked");
    }

    #[test]
    fn a_bad_explorer_answer_makes_no_folder_and_names_no_word_of_the_file() {
        let world = World::new("build-all-bad-explorer");
        put(&world.scratch.0, "answers/explorer.json", format!("{{\"form\": \"{LABEL}\"}}"));
        let error = build_all(&world.inputs(), &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "explore: the explorer's answer is not of its form");
        assert!(error.lines.is_empty());
        assert!(!world.out().exists());
        fs::remove_file(world.scratch.0.join("answers/explorer.json")).unwrap();
        let error = build_all(&world.inputs(), &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "explore: the explorer's answer cannot be read");
        assert!(!world.out().exists());
    }

    #[test]
    fn a_missing_sessions_folder_or_explorers_folder_fails_at_explore_and_makes_no_folder() {
        let world = World::new("build-all-no-sessions");
        let mut inputs = world.inputs();
        inputs.sessions = world.scratch.0.join("sessions-misspelt");
        let error = build_all(&inputs, &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "explore: the sessions folder is missing");
        assert!(error.lines.is_empty() && !world.out().exists());
        let mut inputs = world.inputs();
        inputs.explorer.folder = "explorer-9".into();
        let error = build_all(&inputs, &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "explore: the explorer's sessions folder is missing");
        assert!(!world.out().exists());
        put(&world.sessions(), "a-file", "made-up");
        inputs.explorer.folder = "a-file".into();
        let error = build_all(&inputs, &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "explore: the explorer's sessions folder is missing");
        assert!(!world.out().exists());
    }

    #[test]
    fn the_explorers_own_session_as_a_check_session_is_refused_at_the_check() {
        // e003 ran c001's script and gives its effect with a lit frame: alone it would pass conditions 1 to 3.
        let world = World::new("build-all-check-in-explorer");
        put_png(&world.sessions(), "explorer-1/e003/a1.png", 30);
        let mut inputs = world.inputs();
        inputs.checker.as_mut().unwrap().sessions.insert("c001".into(), "explorer-1/e003".into());
        let error = build_all(&inputs, &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "check: the check session of c001 is inside the explorer's folder");
        assert_eq!(error.lines.len(), 2);
        assert_eq!(level(&world.map(), "c001"), "read");
    }

    #[test]
    fn a_replay_session_inside_the_explorers_folder_or_that_is_a_check_session_is_refused_at_the_replay() {
        let world = World::new("build-all-replay-in-explorer");
        let mut inputs = world.inputs();
        let runs = inputs.replays.as_mut().unwrap().get_mut("c001").unwrap();
        runs[2] = ReplayRun { session: "explorer-1/e003".into(), exit: 0 };
        let error = build_all(&inputs, &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "replay: a replay session of c001 is inside the explorer's folder");
        assert_eq!(level(&world.map(), "c001"), "checked");

        let world = World::new("build-all-replay-is-check");
        let mut inputs = world.inputs();
        let runs = inputs.replays.as_mut().unwrap().get_mut("c001").unwrap();
        runs[0] = ReplayRun { session: "checker-1/v-c001-1".into(), exit: 0 };
        let error = build_all(&inputs, &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "replay: a replay session of c001 is also a check session");
        assert_eq!(error.lines.len(), 3);
        assert_eq!(level(&world.map(), "c001"), "checked");
    }

    #[test]
    fn a_play_session_without_an_effect_ends_the_build_at_the_selection() {
        let world = World::new("build-all-play-no-effect");
        put(&world.sessions(), "explorer-1/e002/log.txt", "");
        let outcome = build_all(&world.inputs(), &world.out()).unwrap();
        assert_eq!((outcome.stage, outcome.reason), ("select", Some("play has no effect")));
        assert_eq!(outcome.lines, ["explore choices=2 dropped=0", "select ids=1 streams=1"]);
        assert_eq!(level(&world.map(), "c001"), "read");
    }

    #[test]
    fn a_bad_checker_answer_fails_at_the_check_and_leaves_the_map_as_explored() {
        let world = World::new("build-all-bad-checker");
        put(&world.scratch.0, "answers/checker.json", format!("{{\"form\": \"{LABEL}\"}}"));
        let error = build_all(&world.inputs(), &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "check: the checker's answer is not of its form");
        assert!(!error.reason.contains(LABEL));
        assert_eq!(error.lines, ["explore choices=2 dropped=0", "select ids=2 streams=1"]);
        let map = world.map();
        assert_eq!((level(&map, "play"), level(&map, "c001")), ("read".into(), "read".into()));
        assert!(world.out().join("scripts/c001.txt").is_file());
    }

    #[test]
    fn a_disputed_id_whose_frame_cannot_be_read_gets_no_third_reading() {
        let world = World::new("build-all-third-no-frame");
        world.write_checker("made-up other");
        world.write_reader("made-up commentary");
        fs::remove_file(world.sessions().join("checker-1/v-c001-1/a1.png")).unwrap();
        let outcome = build_all(&world.inputs(), &world.out()).unwrap();
        assert_eq!(outcome.lines[2], "confirm checked=1 kept=1 relabelled=0 split=0");
        let map = world.map();
        assert_eq!(level(&map, "c001"), "read");
        assert_eq!(map["choices"][0]["check"]["label_reread"], "not read");
    }

    #[test]
    fn a_folder_that_exists_is_refused_and_left_as_it_was() {
        let world = World::new("build-all-out-exists");
        put(&world.out(), "keep.txt", "made-up");
        let error = build_all(&world.inputs(), &world.out()).unwrap_err();
        assert_eq!(error.to_string(), "explore: the map folder already exists");
        assert_eq!(fs::read_to_string(world.out().join("keep.txt")).unwrap(), "made-up");
    }

    #[test]
    fn taking_a_build_away_removes_the_folder_and_only_the_parents_that_were_made() {
        let scratch = Scratch::new("build-all-take-away");
        let out = scratch.0.join("kept/new-a/new-b/map");
        fs::create_dir_all(scratch.0.join("kept")).unwrap();
        let parents = missing_parents(&out);
        assert_eq!(parents, [scratch.0.join("kept/new-a/new-b"), scratch.0.join("kept/new-a")]);
        put(&out, "made-up.txt", "made-up");
        take_away(&out, &parents);
        assert!(!scratch.0.join("kept/new-a").exists());
        assert!(scratch.0.join("kept").is_dir(), "a folder that was there before stays");
        // A parent that holds something else is kept, and so is every one above it.
        put(&out, "made-up.txt", "made-up");
        put(&scratch.0, "kept/new-a/other.txt", "made-up");
        take_away(&out, &parents);
        assert!(!out.exists() && scratch.0.join("kept/new-a/other.txt").is_file());
    }

    /// A made-up check session for `frame_readable`.
    fn checked(session: &str, label_shot: Option<&str>) -> Checked {
        Checked { session: session.into(), row: None, label_shot: label_shot.map(str::to_string) }
    }

    #[test]
    fn a_frame_is_readable_at_the_label_shot_or_the_default_shot_of_play() {
        let world = World::new("build-frame");
        let sessions = world.sessions();
        assert!(frame_readable(&sessions, "c001", &checked("checker-1/v-c001-1", Some("a1"))));
        assert!(!frame_readable(&sessions, "c001", &checked("checker-1/v-c001-1", None)), "no default shot in the log");
        assert!(!frame_readable(&sessions, "c001", &checked("checker-1/v-c001-1", Some("b1"))), "no such picture");
        assert!(!frame_readable(&sessions, "c001", &checked("checker-1/v-c001-1", Some("A1"))), "not a shot name");
        assert!(!frame_readable(&sessions, "c001", &checked("checker-1/v-c001-9", Some("a1"))), "no such session");
        assert!(!frame_readable(&sessions, "c001", &checked("../sessions", Some("a1"))), "outside the sessions");
        let log = format!("[    0.500] SHOT a1.png 40x20 nonblack=1\n{}", menu_log_text("00800", 2, 4095, false, 4.25));
        put(&sessions, "play/v-play-1/log.txt", log);
        put_png(&sessions, "play/v-play-1/a1.png", 10);
        assert!(frame_readable(&sessions, "play", &checked("play/v-play-1", None)));
        let play = checked("play/v-play-1", Some("zz9"));
        assert!(frame_readable(&sessions, "play", &play), "Play takes the default shot");
    }

    #[test]
    fn a_session_folder_that_is_a_link_has_no_readable_frame() {
        let world = World::new("build-frame-link");
        let sessions = world.sessions();
        if !crate::testutil::link_dir(&sessions.join("checker-1/v-c001-1"), &sessions.join("linked")) {
            return;
        }
        assert!(!frame_readable(&sessions, "c001", &checked("linked", Some("a1"))));
    }

    /// The inputs file of a made-up disc, as JSON, with absolute paths under `root`.
    fn inputs_json(root: &Path) -> Value {
        let at = |rel: &str| root.join(rel).to_str().unwrap().to_string();
        json!({
            "form": INPUTS_FORM, "slug": "made-up-1", "disc_id_sha1": null, "listing_sig": "ab",
            "made": {"by": "agent-explorer", "checked_by": "agent-checker", "date": "2026-12-10"},
            "sessions": at("sessions"),
            "explorer": {"folder": "explorer-1", "answer": at("answers/explorer.json")},
            "checker": {"answer": null, "sessions": {"play": "play/v-play-1", "c001": "checker-1/v-c001-1"}},
            "reader": {"answer": at("answers/reader.json")},
            "guard": {"c001": {"luma": ["made-up line"], "inverted": null}},
            "replays": {"play": [{"session": "replay-play-1", "exit": 0}]},
        })
    }

    fn read_json_inputs(scratch: &Scratch, value: &Value) -> Result<BuildInputs, BuildError> {
        put(&scratch.0, "inputs.json", value.to_string());
        read_inputs(&scratch.0.join("inputs.json"))
    }

    #[test]
    fn the_inputs_file_is_read_whole() {
        let scratch = Scratch::new("build-inputs-ok");
        let inputs = read_json_inputs(&scratch, &inputs_json(&scratch.0)).unwrap();
        assert_eq!(inputs.slug, "made-up-1");
        assert_eq!((inputs.disc_id_sha1, inputs.listing_sig.as_deref()), (None, Some("ab")));
        assert_eq!(inputs.explorer.folder, "explorer-1");
        let checker = inputs.checker.unwrap();
        assert_eq!((checker.answer, checker.sessions["c001"].as_str()), (None, "checker-1/v-c001-1"));
        assert_eq!(inputs.reader, Some(scratch.0.join("answers/reader.json")));
        assert_eq!(inputs.guard["c001"], GuardLines { luma: vec!["made-up line".into()], inverted: None });
        assert_eq!(inputs.replays.unwrap()["play"], [ReplayRun { session: "replay-play-1".into(), exit: 0 }]);
        assert_eq!(inputs.made["checked_by"], "agent-checker");
        // The four optional parts may be null or missing, and `inverted` may be missing.
        let mut bare = inputs_json(&scratch.0);
        bare["checker"] = Value::Null;
        bare["reader"] = Value::Null;
        bare.as_object_mut().unwrap().remove("guard");
        bare.as_object_mut().unwrap().remove("replays");
        bare.as_object_mut().unwrap().remove("disc_id_sha1");
        let bare = read_json_inputs(&scratch, &bare).unwrap();
        assert_eq!((bare.checker, bare.reader, bare.guard, bare.replays), (None, None, BTreeMap::new(), None));
        let mut lines = inputs_json(&scratch.0);
        lines["guard"] = json!({"c002": {"luma": [], "inverted": ["made-up line"]}, "c003": {"luma": []}});
        let lines = read_json_inputs(&scratch, &lines).unwrap();
        assert_eq!(lines.guard["c002"].inverted, Some(vec!["made-up line".to_string()]));
        assert_eq!(lines.guard["c003"].inverted, None);
    }

    #[test]
    fn each_kind_of_bad_inputs_file_gives_its_fixed_sentence() {
        let scratch = Scratch::new("build-inputs-bad");
        let secret = "made-up-secret";
        // Each case edits a good inputs file and says what its refusal is, after `the inputs file: `.
        let check = |edit: &dyn Fn(&mut Value), tail: &str| {
            let mut value = inputs_json(&scratch.0);
            edit(&mut value);
            let got = read_json_inputs(&scratch, &value).unwrap_err().0;
            assert_eq!(got, format!("the inputs file: {tail}"));
            assert!(!got.contains(secret), "{got}");
        };
        let no_key = "has a key the form does not have";
        let no_folder = "is not a folder name below `sessions`";
        check(&|v| v[secret] = json!(1), &format!("`the file` {no_key}"));
        check(&|v| drop(v.as_object_mut().unwrap().remove("sessions")), "`the file` is missing a key the form needs");
        check(&|v| v["form"] = json!(secret), "`form` is not the form this lazymkv reads");
        check(&|v| v["slug"] = json!(7), "`slug` is not a string");
        check(&|v| v["disc_id_sha1"] = json!(7), "`disc_id_sha1` is not a string or null");
        check(&|v| v["made"] = json!([secret]), "`made` is not an object");
        check(&|v| v["sessions"] = json!(secret), "`sessions` is not an absolute path");
        check(&|v| v["explorer"] = json!(secret), "`explorer` is not an object");
        check(&|v| v["explorer"][secret] = json!(1), &format!("`explorer` {no_key}"));
        check(&|v| v["explorer"]["folder"] = json!("../up"), &format!("`explorer.folder` {no_folder}"));
        check(&|v| v["explorer"]["answer"] = json!(secret), "`explorer.answer` is not an absolute path");
        check(&|v| v["checker"]["answer"] = json!(secret), "`checker.answer` is not an absolute path");
        check(&|v| v["checker"]["answer"] = json!(5), "`checker.answer` is not a string or null");
        check(&|v| v["checker"]["sessions"] = json!([secret]), "`checker.sessions` is not an object");
        check(&|v| v["checker"]["sessions"][secret] = json!("a"), "a key of `checker.sessions` is not an id");
        check(&|v| v["checker"]["sessions"]["c001"] = json!(3), "a value of `checker.sessions` is not a string");
        check(&|v| v["checker"]["sessions"]["c001"] = json!("/abs"), &format!("`checker.sessions value` {no_folder}"));
        check(&|v| v["reader"][secret] = json!(1), &format!("`reader` {no_key}"));
        check(&|v| v["guard"]["play"] = json!({"luma": []}), "a key of `guard` is not an id");
        check(&|v| v["guard"]["c001"]["luma"] = json!([1]), "`guard luma` is not a list of lines");
        check(&|v| v["guard"]["c001"]["inverted"] = json!(secret), "`guard inverted` is not a list of lines");
        check(&|v| v["guard"]["c001"][secret] = json!(1), &format!("`guard value` {no_key}"));
        check(&|v| v["replays"]["c1"] = json!([]), "a key of `replays` is not an id");
        check(&|v| v["replays"]["play"] = json!(secret), "a value of `replays` is not a list");
        check(&|v| v["replays"]["play"][0]["exit"] = json!(secret), "a run's exit is not a whole number");
        check(&|v| v["replays"]["play"][0][secret] = json!(1), &format!("`replays run` {no_key}"));
        // The reader's limits on names, exits and paths.
        let long = "a".repeat(201);
        check(&|v| v["explorer"]["folder"] = json!(long), &format!("`explorer.folder` {no_folder}"));
        let checker_name = format!("`checker.sessions value` {no_folder}");
        for name in [".", "./a", "a/..", ""] {
            check(&|v| v["checker"]["sessions"]["c001"] = json!(name), &checker_name);
        }
        let absolute = if cfg!(windows) { "C:\\made-up\\replay" } else { "/made-up/replay" };
        check(&|v| v["replays"]["play"][0]["session"] = json!(absolute), &format!("`replays session` {no_folder}"));
        let no_exit = "a run's exit is not a whole number";
        for exit in [json!(2_147_483_648_i64), json!(-2_147_483_649_i64), json!(1.5), json!(u64::MAX)] {
            check(&|v| v["replays"]["play"][0]["exit"] = exit.clone(), no_exit);
        }
        // The new map's own validation (exit 2 through the verb, not a failed build).
        check(&|v| v["slug"] = json!("Not A Slug"), "`slug` is not a slug the map format takes");
        check(&|v| v["slug"] = json!(""), "`slug` is not a slug the map format takes");
    }

    #[test]
    fn a_name_of_exactly_200_bytes_and_an_exit_at_the_edge_of_i32_are_read() {
        let scratch = Scratch::new("build-inputs-edges");
        let mut value = inputs_json(&scratch.0);
        value["explorer"]["folder"] = json!("a".repeat(200));
        value["replays"]["play"][0]["exit"] = json!(i32::MIN);
        let inputs = read_json_inputs(&scratch, &value).unwrap();
        assert_eq!(inputs.explorer.folder.len(), 200);
        assert_eq!(inputs.replays.unwrap()["play"][0].exit, i32::MIN);
    }

    #[test]
    fn a_deeply_nested_inputs_file_is_not_json_and_does_not_panic() {
        let scratch = Scratch::new("build-inputs-deep");
        let path = scratch.0.join("inputs.json");
        fs::write(&path, format!("{}{}", "[".repeat(100_000), "]".repeat(100_000))).unwrap();
        assert_eq!(read_inputs(&path).unwrap_err().0, "the inputs file is not JSON");
        let deep = format!("{{\"form\": {}1{}}}", "{\"a\": ".repeat(100_000), "}".repeat(100_000));
        fs::write(&path, deep).unwrap();
        assert_eq!(read_inputs(&path).unwrap_err().0, "the inputs file is not JSON");
    }

    #[test]
    fn an_inputs_file_that_cannot_be_used_as_a_whole_gives_its_fixed_sentence() {
        let scratch = Scratch::new("build-inputs-whole");
        let path = scratch.0.join("inputs.json");
        assert_eq!(read_inputs(&path).unwrap_err().0, "the inputs file cannot be read");
        fs::write(&path, "{").unwrap();
        assert_eq!(read_inputs(&path).unwrap_err().0, "the inputs file is not JSON");
        fs::write(&path, [0xff, 0xfe]).unwrap();
        assert_eq!(read_inputs(&path).unwrap_err().0, "the inputs file is not JSON");
        fs::write(&path, "[1]").unwrap();
        assert_eq!(read_inputs(&path).unwrap_err().0, "the inputs file: `the file` is not an object");
        fs::File::create(&path).unwrap().set_len(INPUTS_MAX_BYTES + 1).unwrap();
        assert_eq!(read_inputs(&path).unwrap_err().0, "the inputs file is over the size limit");
    }

    fn start(inputs: &BuildInputs) -> BuildStart<'_> {
        BuildStart {
            slug: &inputs.slug,
            disc_id_sha1: inputs.disc_id_sha1.as_deref(),
            listing_sig: inputs.listing_sig.as_deref(),
            made: inputs.made.clone(),
            sessions: &inputs.sessions,
            explorer: &inputs.explorer,
        }
    }

    /// Every file below `dir`: its relative path and its bytes.
    fn listing(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(root: &Path, dir: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, into);
                } else {
                    let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                    into.insert(rel, fs::read(&path).unwrap());
                }
            }
        }
        let mut into = BTreeMap::new();
        walk(dir, dir, &mut into);
        into
    }

    #[test]
    fn the_stages_one_by_one_give_what_build_all_gives() {
        let world = World::new("stages-one-by-one");
        let inputs = world.inputs();
        let (a, b) = (world.scratch.0.join("a"), world.scratch.0.join("b"));
        let outcome = build_all(&inputs, &a).unwrap();
        let mut build = Build::explore(start(&inputs), &b).unwrap();
        assert_eq!(build.select().unwrap(), None);
        build.check(inputs.checker.as_ref().unwrap()).unwrap();
        build.third_readings(inputs.reader.as_deref()).unwrap();
        let checked = build.confirm(&inputs.guard).unwrap();
        assert!(checked.iter().any(|id| id == "play"));
        build.replay(inputs.replays.as_ref().unwrap()).unwrap();
        assert_eq!((build.stage(), build.lines()), (outcome.stage, &outcome.lines[..]));
        assert_eq!(fs::read(a.join("menu-map.json")).unwrap(), fs::read(b.join("menu-map.json")).unwrap());
        assert_eq!(listing(&a), listing(&b));
    }

    #[test]
    fn the_stages_one_by_one_give_what_build_all_gives_on_a_disputed_reading() {
        // The checker reads another label, the reader gives the third reading, and the guard has its lines.
        let world = World::new("stages-one-by-one-disputed");
        world.write_checker("made-up other");
        world.write_reader("made-up commentary");
        let inputs = world.inputs();
        let (a, b) = (world.scratch.0.join("a"), world.scratch.0.join("b"));
        let outcome = build_all(&inputs, &a).unwrap();
        let mut build = Build::explore(start(&inputs), &b).unwrap();
        assert_eq!(build.select().unwrap(), None);
        build.check(inputs.checker.as_ref().unwrap()).unwrap();
        let disputed: Vec<String> = build.disputed().unwrap().into_iter().map(|frame| frame.id).collect();
        assert_eq!(disputed, ["c001"]);
        build.third_readings(inputs.reader.as_deref()).unwrap();
        build.guard_frames().unwrap();
        build.confirm(&inputs.guard).unwrap();
        build.replay(inputs.replays.as_ref().unwrap()).unwrap();
        assert_eq!((build.stage(), build.lines()), (outcome.stage, &outcome.lines[..]));
        assert_eq!(outcome.lines[2], "confirm checked=2 kept=0 relabelled=0 split=0", "the reader's reading was used");
        assert_eq!(fs::read(a.join("menu-map.json")).unwrap(), fs::read(b.join("menu-map.json")).unwrap());
        assert_eq!(listing(&a), listing(&b));
    }

    #[test]
    fn a_stage_called_out_of_its_order_is_refused_and_changes_nothing() {
        let world = World::new("stages-out-of-order");
        let inputs = world.inputs();
        let mut build = Build::explore(start(&inputs), &world.out()).unwrap();
        let before = listing(&world.out());
        let error = build.check(inputs.checker.as_ref().unwrap()).unwrap_err();
        assert_eq!((error.stage, error.reason.as_str()), ("check", "the stages are out of order"));
        assert_eq!(error.lines, ["explore choices=2 dropped=0"]);
        assert!(build.confirm(&inputs.guard).is_err());
        assert!(build.replay(inputs.replays.as_ref().unwrap()).is_err());
        assert!(build.disputed().is_err());
        assert_eq!((build.stage(), build.lines().len()), ("explore", 1));
        assert_eq!(listing(&world.out()), before);
        assert_eq!(build.select().unwrap(), None, "the order was not moved");
        assert_eq!(build.select().unwrap_err().reason, "the stages are out of order");
    }

    #[test]
    fn select_ends_the_build_when_no_choice_names_a_role() {
        let world = World::new("stages-no-role");
        let explorer = answer_text(
            "explorer",
            "choices",
            json!([]),
            json!({"start": {"session": "e001", "passed": [], "seconds_to_menu": null},
                   "play": {"label": "PLAY", "session": "e002"}, "not_mapped": [], "quirks": [], "blocker": ""}),
        );
        put(&world.scratch.0, "answers/explorer.json", explorer);
        let inputs = world.inputs();
        let mut build = Build::explore(start(&inputs), &world.out()).unwrap();
        assert_eq!(build.select().unwrap(), Some("no role choice"));
        assert_eq!(build.stage(), "select");
        assert!(build.check(inputs.checker.as_ref().unwrap()).is_err());
    }

    #[test]
    fn select_ends_the_build_when_play_has_no_effect() {
        let world = World::new("stages-play-no-effect");
        put(&world.sessions(), "explorer-1/e002/log.txt", "");
        let inputs = world.inputs();
        let mut build = Build::explore(start(&inputs), &world.out()).unwrap();
        assert_eq!(build.select().unwrap(), Some("play has no effect"));
        assert_eq!(build.stage(), "select");
        assert_eq!(build.lines(), ["explore choices=2 dropped=0", "select ids=1 streams=1"]);
    }

    #[test]
    fn check_entries_carry_the_explorers_label_shot_and_never_play() {
        let world = World::new("stages-entries");
        let inputs = world.inputs();
        let mut build = Build::explore(start(&inputs), &world.out()).unwrap();
        assert_eq!(build.check_entries().unwrap_err().reason, "the stages are out of order");
        build.select().unwrap();
        let entries = build.check_entries().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "c001");
        assert_eq!(entries[0].label_shot.as_deref(), Some("a1"));
        assert_eq!(entries[0].script, world.out().join("scripts/c001.txt"));
        assert_eq!(build.stage(), "select", "asking does not move the order");
    }

    #[test]
    fn a_disputed_id_whose_frame_does_not_read_gets_no_frame() {
        let world = World::new("stages-dispute-no-frame");
        world.write_checker("made-up other");
        fs::remove_file(world.sessions().join("checker-1/v-c001-1/a1.png")).unwrap();
        let inputs = world.inputs();
        let mut build = Build::explore(start(&inputs), &world.out()).unwrap();
        build.select().unwrap();
        build.check(inputs.checker.as_ref().unwrap()).unwrap();
        assert!(build.disputed().unwrap().is_empty());
        assert!(build.guard_frames().is_err(), "the guard comes after the third readings");
        build.third_readings(inputs.reader.as_deref()).unwrap();
        assert!(build.guard_frames().unwrap().is_empty());
    }

    #[test]
    fn the_guards_frames_are_the_check_sessions_full_size_pictures() {
        let world = World::new("stages-guard-frames");
        let inputs = world.inputs();
        let mut build = Build::explore(start(&inputs), &world.out()).unwrap();
        build.select().unwrap();
        build.check(inputs.checker.as_ref().unwrap()).unwrap();
        build.third_readings(inputs.reader.as_deref()).unwrap();
        let frames = build.guard_frames().unwrap();
        assert_eq!(frames.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["c001"]);
        assert!(frames[0].png.ends_with("checker-1/v-c001-1/a1.png"));
        assert!(frames[0].png.starts_with(world.sessions()));
        assert!(frames[0].png.is_file());
    }

    #[test]
    fn third_readings_without_a_dispute_read_no_answer() {
        let world = World::new("stages-no-dispute-no-read");
        let inputs = world.inputs();
        let mut build = Build::explore(start(&inputs), &world.out()).unwrap();
        build.select().unwrap();
        build.check(inputs.checker.as_ref().unwrap()).unwrap();
        assert!(build.disputed().unwrap().is_empty());
        let missing = world.scratch.0.join("answers/no-such-reader.json");
        build.third_readings(Some(&missing)).unwrap();
    }
}
