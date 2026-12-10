//! The replayer (agent mode step 4, pull request 2, Task 6): plays every scripted entry of a menu map several times
//! through `run_session`, one run after the other, and says whether each entry's runs give the effect the map stores.
//! Applying the runs to the map is not done here: `replay_runs` gives them in the form `apply_replays` reads, and the
//! verdict judges "equal" with the same comparison `apply_replays` uses. A replay keeps no picture (ST-11), is never
//! lengthened or repeated to hide a failed run (ST-13), takes its player profile from the map (ST-10) and plays the
//! map's own script byte for byte (FR-9). No error text holds a label, a reading, a log line or a path.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use lazymkv_core::menu::log::{effect_of, parse};
use lazymkv_core::menu::merge::{effect_value, effects_equal_values};
use lazymkv_core::menu::settle;
use lazymkv_core::menu::Effect;
use lazymkv_platform::{read_plain, ProcessGuard};
use serde_json::Value;

use super::runtime::Runtime;
use super::session::{run_session, Pictures, SessionRefused, SessionRequest};
use super::{plain_name, Profile, SESSIONS_DIR};
use crate::menu_build::{load_map, script_problem, ReplayRun, SCRIPT_MAX_BYTES};

/// What to replay: the map folder, the disc tree's name, the job and the folder below `ROOT/run/JOB` that is to hold
/// the sessions (it must not exist), the ids to replay (`None` for every scripted entry), the runs of each entry and
/// the seconds each session is given (ST-7).
#[derive(Clone, Copy, Debug)]
pub struct ReplayPlan<'a> {
    /// The map folder.
    pub map_dir: &'a Path,
    /// The disc tree's plain name below `ROOT/disc`.
    pub disc: &'a str,
    /// The job's plain name below `ROOT/run`.
    pub job: &'a str,
    /// The replay's plain name below `ROOT/run/JOB`; it must not exist.
    pub folder: &'a str,
    /// The ids to replay; each must name a scripted entry of the map.
    pub only: Option<&'a [String]>,
    /// The runs of each entry.
    pub runs: u32,
    /// The seconds each session is given (the driver's `-maxsec`).
    pub maxsec: u32,
}

/// One run of an entry's script (ST-13: a run is never played again to make it agree).
#[derive(Clone, Debug, PartialEq)]
pub struct RunOutcome {
    /// The session's name below `ROOT/run/JOB`: `FOLDER/ID-K`, the name `apply_replays` is given.
    pub session: String,
    /// The session's result code; -1 for a session that was refused.
    pub exit: i32,
    /// Whether the session counts as run (ST-16); false for a session that was refused.
    pub ran: bool,
    /// The processes the session left behind (FR-14); 0 for a session that was refused.
    pub left: u32,
    /// The seconds the session took.
    pub seconds: f64,
    /// The effect the session's log gives, or the reason it gives none (the log's own fixed words, or the words of the
    /// refusal).
    pub effect: Result<Effect, String>,
}

/// The runs of one entry: its id (`play` or a choice's) and its runs in order.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryRuns {
    /// The entry's id.
    pub id: String,
    /// The entry's runs, the first one first.
    pub runs: Vec<RunOutcome>,
}

/// How an entry's runs compare with the map (the order of the words is the order of the checks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Every run gives the map's stored effect.
    Equal,
    /// The runs ran, gave effects and at least one is not the stored effect.
    Differs,
    /// A run that ran gives no effect.
    NoEffect,
    /// A run did not run (or there is none).
    NotRun,
    /// The map's entry has no stored effect to compare with.
    NoStoredEffect,
}

/// The reason a session's refusal gives as the run's failure (fixed words).
fn refusal_words(refused: SessionRefused) -> String {
    match refused {
        SessionRefused::Name(words) => words.to_string(),
        SessionRefused::Exists => "the session folder exists".to_string(),
        SessionRefused::NotStarted(words) => words,
        SessionRefused::RuntimeChanged(_) => "the runtime's files changed".to_string(),
    }
}

/// The scripted entries of `map`, in the trial's order (Play first when it has a script, then the choices that have
/// an id and a script, in map order), each with the script's bytes as the map folder holds them (FR-9). An entry
/// whose script the map format refuses, that leads out of the map folder or that cannot be read fails the whole call,
/// before any session is made.
fn scripted(map: &Value, map_dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut entries = Vec::new();
    for id in settle::ordered(map, |_| true) {
        let Some(entry) = settle::entry_by_id(map, &id) else { continue };
        let script = entry.get("script").and_then(Value::as_str);
        if entry.get("script").is_none_or(Value::is_null) {
            continue;
        }
        let unreadable = || "an entry's script is missing or not allowed".to_string();
        if script_problem(map_dir, script).is_some() {
            return Err(unreadable());
        }
        let bytes = read_plain(&map_dir.join(script.unwrap_or_default()), SCRIPT_MAX_BYTES).map_err(|_| unreadable())?;
        entries.push((id, bytes));
    }
    Ok(entries)
}

/// Plays the map's scripted entries `plan.runs` times each, one session after the other (ST-7: the session
/// `JOB/FOLDER/ID-K`, K from 1), and gives each entry's runs in the order `apply_replays` would process them. The
/// profile is the map's `made.profile` (ST-10) and each session is given the map's script byte for byte (FR-9) and
/// keeps no picture (ST-11). A session that is refused is a run that did not run, with the refusal's words as its
/// effect's error; a runtime whose files changed ends the replay. Err is a fixed sentence: the map does not read, it
/// names no player profile, a name is not plain, the folder exists, an entry's script cannot be read, an id of
/// `only` names no scripted entry, there is nothing to replay, or the runtime changed. Nothing is written to the map.
pub fn replay_map(
    rt: &Runtime,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    plan: &ReplayPlan,
) -> Result<Vec<EntryRuns>, String> {
    let map = load_map(plan.map_dir).map_err(|error| error.0)?;
    let profile = map.get("made").and_then(|made| made.get("profile")).map(Profile::from_value);
    let Some(Ok(profile)) = profile else {
        return Err("the map names no player profile".to_string());
    };
    if ![plan.disc, plan.job, plan.folder].into_iter().all(plain_name) {
        return Err("a name of the replay is not a plain name".to_string());
    }
    let sessions = rt.root.join(SESSIONS_DIR).join(plan.job).join(plan.folder);
    if fs::symlink_metadata(&sessions).is_ok() {
        return Err("the replay folder exists".to_string());
    }
    let mut entries = scripted(&map, plan.map_dir)?;
    if let Some(only) = plan.only {
        if let Some(unknown) = only.iter().find(|id| !entries.iter().any(|(entry, _)| entry == *id)) {
            return Err(format!("nothing to replay with id {unknown}"));
        }
        entries.retain(|(id, _)| only.iter().any(|named| named == id));
    }
    if entries.is_empty() {
        return Err("the map has nothing to replay".to_string());
    }
    let mut done = Vec::new();
    for (id, script) in &entries {
        let mut runs = Vec::new();
        for k in 1..=plan.runs {
            let name = format!("{id}-{k}");
            let session = format!("{}/{name}", plan.folder);
            let full = format!("{}/{session}", plan.job);
            let req = SessionRequest {
                disc: plan.disc,
                session: &full,
                script,
                profile: &profile,
                maxsec: plan.maxsec,
                pictures: Pictures::Drop,
            };
            runs.push(match run_session(rt, guard, cancel, &req) {
                Ok(end) => RunOutcome {
                    session,
                    exit: end.exit,
                    ran: end.ran,
                    left: end.left,
                    seconds: end.seconds,
                    effect: effect_of(&parse(&end.log)).map_err(str::to_string),
                },
                Err(SessionRefused::RuntimeChanged(_)) => return Err("the runtime's files changed".to_string()),
                Err(refused) => RunOutcome {
                    session,
                    exit: -1,
                    ran: false,
                    left: 0,
                    seconds: 0.0,
                    effect: Err(refusal_words(refused)),
                },
            });
        }
        done.push(EntryRuns { id: id.clone(), runs });
    }
    Ok(done)
}

/// How `entry`'s runs compare with the map's stored effect of the same id: `NotRun` when a run did not run (or there
/// is none), else `NoEffect` when a run gives no effect, else `NoStoredEffect` when the map's entry has none, else
/// `Equal` when every run's effect equals it by the comparison `apply_replays` uses, else `Differs`.
pub fn verdict(map: &Value, entry: &EntryRuns) -> Verdict {
    if entry.runs.is_empty() || entry.runs.iter().any(|run| !run.ran) {
        return Verdict::NotRun;
    }
    let effects: Option<Vec<Value>> =
        entry.runs.iter().map(|run| run.effect.as_ref().ok().map(effect_value)).collect();
    let Some(effects) = effects else {
        return Verdict::NoEffect;
    };
    let stored = settle::entry_by_id(map, &entry.id).and_then(|stored| stored.get("effect"));
    let Some(stored) = stored.filter(|stored| stored.is_object()) else {
        return Verdict::NoStoredEffect;
    };
    if effects.iter().all(|effect| effects_equal_values(effect, stored)) {
        Verdict::Equal
    } else {
        Verdict::Differs
    }
}

/// The runs in the form `apply_replays` reads: for each entry its sessions and exit codes (FR-14 is the caller's:
/// a replay with a process left is never applied).
pub fn replay_runs(entries: &[EntryRuns]) -> BTreeMap<String, Vec<ReplayRun>> {
    entries
        .iter()
        .map(|entry| {
            let runs = entry.runs.iter().map(|run| ReplayRun { session: run.session.clone(), exit: run.exit });
            (entry.id.clone(), runs.collect())
        })
        .collect()
}
