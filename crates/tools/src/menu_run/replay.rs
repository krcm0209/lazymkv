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

use super::launch::LastLine;
use super::runtime::Runtime;
use super::session::{run_session, Pictures, SessionRefused, SessionRequest};
use super::{plain_name, Profile, SESSIONS_DIR};
use crate::menu_build::{load_map, script_problem, ReplayRun, SCRIPT_MAX_BYTES};

/// The words a replay ends with when a session left a process running (FW-6, FR-14).
pub const LEFT_RUNNING: &str = "a session left a process running";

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
    /// The session's result code.
    pub exit: i32,
    /// Whether the session counts as run (ST-16).
    pub ran: bool,
    /// The processes the session left behind (FR-14); always 0, since a run that left one ends the replay (FW-6).
    pub left: u32,
    /// The seconds the session took.
    pub seconds: f64,
    /// The effect the session's log gives, or the reason it gives none (the log's own fixed words, or `another
    /// script`).
    pub effect: Result<Effect, String>,
    /// The launcher's whole last line, as `SessionEnd::line` has it.
    pub line: Option<LastLine>,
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

/// The words a session's refusal ends the replay with (fixed words, no path; FW-5), and that the end record of a job
/// holds for a first session that was refused.
pub(crate) fn refusal_words(refused: SessionRefused) -> String {
    match refused {
        SessionRefused::Name(words) => words.to_string(),
        SessionRefused::Exists => "the session folder exists".to_string(),
        SessionRefused::NotStarted(words) => words,
        SessionRefused::RuntimeChanged(_) => "the runtime's files changed".to_string(),
        SessionRefused::TestBuild => "the launcher is a test build".to_string(),
        SessionRefused::Unclean => "a session's folder could not be removed".to_string(),
    }
}

/// The ids of `map`'s entries that have a script, in the trial's order (Play first, then the choices in map order).
fn scripted_ids(map: &Value) -> Vec<String> {
    let has_script = |id: &String| {
        settle::entry_by_id(map, id).is_some_and(|entry| entry.get("script").is_some_and(|script| !script.is_null()))
    };
    settle::ordered(map, |_| true).into_iter().filter(has_script).collect()
}

/// The script of entry `id`, as the map folder holds it (FR-9). An entry whose script the map format refuses, that
/// leads out of the map folder or that cannot be read gives the fixed sentence.
fn script_of(map: &Value, map_dir: &Path, id: &str) -> Result<Vec<u8>, String> {
    let unreadable = || "an entry's script is missing or not allowed".to_string();
    let script = settle::entry_by_id(map, id).and_then(|entry| entry.get("script")).and_then(Value::as_str);
    if script_problem(map_dir, script).is_some() {
        return Err(unreadable());
    }
    read_plain(&map_dir.join(script.unwrap_or_default()), SCRIPT_MAX_BYTES).map_err(|_| unreadable())
}

/// Whether the session folder's `script.txt` is `script` byte for byte, read as the builder reads it (a plain file of
/// at most `SCRIPT_MAX_BYTES`; FR-9). A missing, linked or changed file is not.
fn script_kept(folder: &Path, script: &[u8]) -> bool {
    read_plain(&folder.join("script.txt"), SCRIPT_MAX_BYTES).is_ok_and(|read| read == script)
}

/// Plays the map's scripted entries `plan.runs` times each, one session after the other (ST-7: the session
/// `JOB/FOLDER/ID-K`, K from 1), and gives each entry's runs in the order `apply_replays` would process them. The
/// profile is the map's `made.profile` (ST-10) and each session is given the map's script byte for byte (FR-9) and
/// keeps no picture (ST-11). A session that started and did not run is a run that did not run (ST-16). Err is a fixed
/// sentence: the map does not read, it names no player profile, a name is not plain, the folder exists, the script of
/// a replayed entry cannot be read, an id of `only` names no scripted entry, there is nothing to replay, `cancel` says
/// so before a run (`cancelled`), `run_session` refused a session (its own fixed words, such as `the disc is not a
/// folder of the runtime` or `the runtime's files changed`; FW-5), a session folder was replaced while its run went on
/// (C-M1), or a session left a process running (`LEFT_RUNNING`, FW-6). Each of these ends the replay at once. A run
/// whose session folder no longer holds the map's script byte for byte gives no effect (`another script`, FR-9).
/// Nothing is written to the map.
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
    let sessions = rt.work.join(SESSIONS_DIR).join(plan.job).join(plan.folder);
    if fs::symlink_metadata(&sessions).is_ok() {
        return Err("the replay folder exists".to_string());
    }
    let mut ids = scripted_ids(&map);
    if let Some(only) = plan.only {
        if let Some(unknown) = only.iter().find(|id| !ids.contains(id)) {
            return Err(format!("nothing to replay with id {unknown}"));
        }
        ids.retain(|id| only.contains(id));
    }
    if ids.is_empty() {
        return Err("the map has nothing to replay".to_string());
    }
    let entries: Vec<(String, Vec<u8>)> = ids
        .into_iter()
        .map(|id| script_of(&map, plan.map_dir, &id).map(|script| (id, script)))
        .collect::<Result<_, _>>()?;
    let mut done = Vec::new();
    for (id, script) in &entries {
        let mut runs = Vec::new();
        for k in 1..=plan.runs {
            if cancel() {
                return Err("cancelled".to_string());
            }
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
            let end = run_session(rt, guard, cancel, &req).map_err(refusal_words)?;
            if end.replaced {
                return Err("a session folder was replaced".to_string());
            }
            // FW-6: no later session may overlap a process the disc's program left in this root.
            if end.left >= 1 {
                return Err(LEFT_RUNNING.to_string());
            }
            runs.push(RunOutcome {
                session,
                exit: end.exit,
                ran: end.ran,
                left: end.left,
                seconds: end.seconds,
                effect: if script_kept(&end.folder, script) {
                    effect_of(&parse(&end.log)).map_err(str::to_string)
                } else {
                    Err("another script".to_string())
                },
                line: end.line,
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

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::testsupport::Scratch;

    #[test]
    fn a_session_script_is_kept_only_when_it_is_the_maps_script_byte_for_byte() {
        let scratch = Scratch::new("replay-script-kept");
        let folder = scratch.0.join("session");
        fs::create_dir(&folder).unwrap();
        assert!(!script_kept(&folder, b"key ENTER\n"), "missing");
        fs::write(folder.join("script.txt"), b"key ENTER\n").unwrap();
        assert!(script_kept(&folder, b"key ENTER\n"));
        fs::write(folder.join("script.txt"), b"key ENTER\r\n").unwrap();
        assert!(!script_kept(&folder, b"key ENTER\n"), "changed");
        fs::remove_file(folder.join("script.txt")).unwrap();
        fs::write(scratch.0.join("other.txt"), b"key ENTER\n").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(scratch.0.join("other.txt"), folder.join("script.txt")).unwrap();
            assert!(!script_kept(&folder, b"key ENTER\n"), "a link");
        }
    }
}
