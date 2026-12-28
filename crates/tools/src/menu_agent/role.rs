//! One role of the agent (agent mode step 5, Task 6): everything about one start of the user's agent program, from
//! its bind to its accepted answer, in an order that does not change. A bound role (the explorer, the checker) is
//! bound in `dir/cmd`; the program is started in `dir/work` with the bound copy's folder first on its search path; its
//! two output streams go to `dir/output.txt` and `dir/output.err.txt`; after it ended its state is closed and, when a
//! session may still run, waited out; the work folder and the role's session folders are looked at; and the answer
//! is read as a plain file of bounded size, parsed, and copied new to `dir/answer.json`. Nothing is printed, and no
//! error text holds a path, a label or anything the agent wrote.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lazymkv_core::menu::answer::{parse_checker, parse_explorer, parse_reader, ANSWER_MAX_BYTES};
use lazymkv_platform::{read_plain, ProcessGuard, Spawn};

use super::command::fill;
use super::ROLE_OUTPUT_MAX;
use crate::menu_build::CheckEntry;
use crate::menu_run::bind::{bind_role, BindPlan};
use crate::menu_run::briefs::BriefRole;
use crate::menu_run::command::{
    close_read_state_within, close_state, Binding, Role, StateView, COMMAND, STATE_FILE,
};
use crate::menu_run::launch::{launch_recorded, Stopped};
use crate::menu_run::runtime::Runtime;
use crate::menu_run::{mark_grace, SESSIONS_DIR};

/// The agent's current folder in a role's folder.
const WORK_DIR: &str = "work";
/// The bound copy's folder in a role's folder (not for the reader).
const CMD_DIR: &str = "cmd";
/// The role's standard output, in its folder (SA-7).
const OUTPUT_FILE: &str = "output.txt";
/// The role's standard error, in its folder (SA-7).
const OUTPUT_ERR_FILE: &str = "output.err.txt";
/// The brief in the work folder.
const BRIEF_FILE: &str = "BRIEF.md";
/// The agent's answer in the work folder, and the accepted copy's name in the role's folder.
const ANSWER_FILE: &str = "answer.json";
/// The fault a state keeps for a session that ran and left a process behind (T5-1).
const FAULT_LEFT: &str = "process left";

/// A role whose program could not be started.
const NOT_STARTED: &str = "not started";
/// A role ended at its time stop.
const TIME_STOP: &str = "ended at the time stop";
/// A role ended by the cancel.
const CANCELLED: &str = "cancelled";
/// A state that could not be closed or read after the role.
const STATE_UNREAD: &str = "the state cannot be read";
/// A state whose last fault is `process left`.
const PROCESS_LEFT: &str = "a session left a process running";
/// A work folder that holds an entry named like the command, or that cannot be listed (SA-9).
const WORK_NAMED: &str = "the work folder holds a program named as the command";
/// A session folder that holds an entry of another name or kind, or that cannot be listed (SA-10).
const SESSIONS_OTHER: &str = "the session folder holds something else";
/// More explorer sessions than its limit (SA-10).
const SESSIONS_MORE: &str = "more sessions than the limit";
/// An answer that does not read or does not parse.
const BAD_ANSWER: &str = "bad answer";
/// A role's folder that is not a full path.
const DIR_RELATIVE: &str = "the role's folder is not a full path";
/// A role whose plan has a bind it must not have, or lacks one it needs.
const BIND_DISAGREES: &str = "the role and its bind do not agree";
/// A command folder whose path cannot be one entry of a search path (not a full path, not plain text, or holding the
/// search path's separator).
const NOT_ON_PATH: &str = "the command folder cannot be put on the search path";

/// What a bound role (the explorer, the checker) is bound with (SA-1, SA-10).
pub struct Bound<'a> {
    /// The file copied into the command folder as `lazymkv-menu`.
    pub program: &'a Path,
    /// What the role's sessions are played with; its `work` is replaced by the role's `dir/work`.
    pub binding: Binding,
    /// The explorer's sessions, or the checker's runs for each id.
    pub limit: u32,
    /// The checker's map folder.
    pub map: Option<&'a Path>,
    /// The checker's entries.
    pub entries: &'a [CheckEntry],
}

/// One start of the agent program for one role (SA-6, SA-7).
pub struct RolePlan<'a> {
    /// The role.
    pub role: BriefRole,
    /// The role's folder, a full path: it exists; `dir/work` exists already only for the reader, with its brief in it.
    pub dir: &'a Path,
    /// The user's command for the role, with its placeholders.
    pub command: &'a [String],
    /// The role's time stop.
    pub cap: Duration,
    /// The bind of the explorer and of the checker; `None` for the reader.
    pub bound: Option<Bound<'a>>,
    /// Variables handed to the agent on top of `agent_env`'s. A pair whose name equals one of `agent_env`'s
    /// without regard to ASCII case is left out.
    pub env: &'a [(String, String)],
}

/// How a role ended (AD-5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleEnd {
    /// The accepted copy of the answer, `dir/answer.json`.
    Answer(PathBuf),
    /// The role is void, with its fixed sentence.
    Void(&'static str),
}

/// What one role left (SA-7, SA-10, SA-11).
#[derive(Debug)]
pub struct RoleReport {
    /// The program's exit code, recorded only; `None` when it had none or was not started.
    pub exit: Option<i32>,
    /// Whether, and why, the program was ended.
    pub stopped: Stopped,
    /// The seconds from the start to the reaping; 0 when it was not started.
    pub seconds: f64,
    /// True when an output stream had more than `ROLE_OUTPUT_MAX` bytes.
    pub cut: bool,
    /// True when an output stream was still open after the settle time.
    pub streams_open: bool,
    /// The seconds of the wait after the role.
    pub waited: f64,
    /// The session folders counted.
    pub sessions: u32,
    /// The state's own count of sessions, recorded only.
    pub used: Option<u32>,
    /// The checker: id to `FOLDER/v-ID-K`, the last run of each id.
    pub checks: BTreeMap<String, String>,
    /// True when a session of the role may still be running and writing its folder, whatever sentence ended the role
    /// (`unsettled_of`). The caller keeps the session folders then (SB-21, SB-24).
    pub unsettled: bool,
    /// The accepted answer, or why the role is void.
    pub end: RoleEnd,
}

/// Runs one role (SA-6 to SA-11): `run_role_with` with `std::thread::sleep` as the wait after the role. Err is a
/// refusal before the start (the bind's, the command's) or an accepted copy that cannot be written new; a role that
/// was started and gave no answer is `RoleEnd::Void`.
pub fn run_role(
    rt: &Runtime,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    plan: &RolePlan,
) -> io::Result<RoleReport> {
    run_role_with(rt, guard, cancel, plan, &std::thread::sleep)
}

/// `run_role` with the wait after the role done by `sleep`, so that a test can record it. The steps, in this order:
/// the bind (a bound role), the command filled, the program started with `agent_env` in the work folder, the wait
/// after the role (a bound role), the checks that make a role void, the session folders, and the answer. A refusal
/// of the command after a bind leaves what the bind made, its state closed, and is Err (SA-6 to SA-11).
#[doc(hidden)]
pub fn run_role_with(
    rt: &Runtime,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    plan: &RolePlan,
    sleep: &dyn Fn(Duration),
) -> io::Result<RoleReport> {
    // Before anything is made: a relative command folder on the search path would be looked up from the work folder.
    if !plan.dir.is_absolute() {
        return Err(io::Error::other(DIR_RELATIVE));
    }
    let work = plan.dir.join(WORK_DIR);
    let cmd_dir = plan.dir.join(CMD_DIR);
    let state = cmd_dir.join(STATE_FILE);
    let bound = match (plan.role, &plan.bound) {
        (BriefRole::Reader, None) => None,
        (BriefRole::Explorer, Some(bound)) => Some((Role::Explorer, bound)),
        (BriefRole::Checker, Some(bound)) => Some((Role::Checker, bound)),
        _ => return Err(io::Error::other(BIND_DISAGREES)),
    };
    let binding = bound.map(|(_, b)| Binding { work: work.clone(), ..b.binding.clone() });

    // Step 1: the bind.
    if let (Some((role, b)), Some(binding)) = (bound, &binding) {
        let (program, cap, map, entries) = (b.program, b.limit, b.map, b.entries);
        bind_role(&BindPlan { role, dir: &cmd_dir, program, binding, cap, map, entries }).map_err(io::Error::other)?;
    }

    // Steps 2 and 3: the command and the agent's environment.
    let command_dir = bound.map(|_| cmd_dir.as_path());
    let filled = fill(plan.command, &work.join(BRIEF_FILE), &work).and_then(|filled| match command_dir {
        Some(dir) if !one_path_entry(dir) => Err(NOT_ON_PATH.to_string()),
        _ => Ok(filled),
    });
    let (program, args) = match filled {
        Ok(filled) => filled,
        Err(reason) => {
            // Nothing was started; the bound copy is made of no use before the refusal is given.
            if bound.is_some() {
                let _ = close_state(&state);
            }
            return Err(io::Error::other(reason));
        }
    };
    let spawn = Spawn {
        program,
        args,
        env: merge_env(agent_env(command_dir), plan.env),
        below_normal: false,
        cwd: Some(work.clone()),
        memory_limit: None,
        bare_env: false,
    };

    // Step 4: the program.
    let (out, err) = (plan.dir.join(OUTPUT_FILE), plan.dir.join(OUTPUT_ERR_FILE));
    let recorded = launch_recorded(guard, &spawn, plan.cap, cancel, &out, &err, ROLE_OUTPUT_MAX).ok();

    // Step 5: the wait after the role. Nothing cuts it short.
    let wait_start = Instant::now();
    let view = binding.as_ref().map(|binding| wait_after(&state, binding.maxsec, mark_grace(rt.layout), sleep));
    let waited = wait_start.elapsed().as_secs_f64();

    // Steps 6 and 7: what makes the role void.
    let listing = match (bound, &binding) {
        (Some((role, b)), Some(binding)) => list_sessions(rt, binding, role, b),
        _ => Listing::default(),
    };
    let seen = Seen {
        started: recorded.is_some(),
        stopped: recorded.as_ref().map_or(Stopped::No, |recorded| recorded.stopped),
        state: view.as_ref().map(Option::as_ref),
        work_named: work_holds_command(&work),
        sessions: listing.void,
    };

    // Step 8: the answer, only when nothing made the role void.
    let end = match void_of(&seen) {
        Some(reason) => RoleEnd::Void(reason),
        None => accept(plan.role, &work, plan.dir)?,
    };
    let stopped = seen.stopped;
    let unsettled = unsettled_of(seen.state);
    let used = view.flatten().map(|view| view.used);
    Ok(RoleReport {
        exit: recorded.as_ref().and_then(|recorded| recorded.exit),
        stopped,
        seconds: recorded.as_ref().map_or(0.0, |recorded| recorded.seconds),
        cut: recorded.as_ref().is_some_and(|recorded| recorded.cut),
        streams_open: recorded.as_ref().is_some_and(|recorded| recorded.streams_open),
        waited,
        sessions: listing.count,
        used,
        checks: listing.checks,
        unsettled,
        end,
    })
}

/// `base` with the pairs of `extra` after it, leaving out any pair of `extra` whose name equals a name of `base`
/// without regard to ASCII case, so that `PATH` cannot be replaced by another spelling.
pub fn merge_env(mut base: Vec<(String, String)>, extra: &[(String, String)]) -> Vec<(String, String)> {
    let fixed = base.len();
    for (name, value) in extra {
        if !base[..fixed].iter().any(|(own, _)| own.eq_ignore_ascii_case(name)) {
            base.push((name.clone(), value.clone()));
        }
    }
    base
}

/// The variables the agent gets beside the system's usual environment (SA-8, SA-9): `PATH`, the command folder first
/// when there is one, then every entry of this process's own search path that is an absolute path (an entry that is
/// not a full path, cannot be written into a search path, or is not plain text, is left out, a relative command
/// folder included; `run_role` refuses such a command folder before the start); on Windows also
/// `NoDefaultCurrentDirectoryInExePath` = `1`, so that a bare name is not looked up in the current folder.
pub fn agent_env(command_dir: Option<&Path>) -> Vec<(String, String)> {
    let mut entries: Vec<PathBuf> = command_dir.map(Path::to_path_buf).into_iter().collect();
    if let Some(own) = std::env::var_os("PATH") {
        entries.extend(std::env::split_paths(&own).filter(|entry| entry.is_absolute()));
    }
    entries.retain(|entry| one_path_entry(entry));
    let path = std::env::join_paths(&entries).ok().and_then(|path| path.into_string().ok()).unwrap_or_default();
    #[allow(unused_mut)]
    let mut env = vec![("PATH".to_string(), path)];
    #[cfg(windows)]
    env.push(("NoDefaultCurrentDirectoryInExePath".to_string(), "1".to_string()));
    env
}

/// True when `entry` is a full path, plain text, and can stand as one entry of a search path (on Windows it holds no
/// `;`). A relative entry would be looked up from the agent's current folder, which the agent writes.
fn one_path_entry(entry: &Path) -> bool {
    let Some(text) = entry.to_str() else { return false };
    // On Windows `join_paths` quotes an entry that holds `;` instead of refusing it (A3-5).
    entry.is_absolute() && !(cfg!(windows) && text.contains(';')) && std::env::join_paths([entry]).is_ok()
}

/// The wait after a bound role (SA-11): the state is closed (which waits for a command still running) and read, both
/// under one lock that is tried for at most `maxsec` plus `grace` seconds (A3-1), the tries' pauses given to `sleep`;
/// when the lock was not got in that time, nothing more is waited, since the pauses were the wait. When the state could
/// not be closed or read otherwise, or it still marks a session, `sleep` is then called once with what is left of
/// `maxsec` plus `grace` seconds. `None` when the state could not be closed or read, its lock not got in time included.
fn wait_after(state: &Path, maxsec: u32, grace: u64, sleep: &dyn Fn(Duration)) -> Option<StateView> {
    let bound = Duration::from_secs(u64::from(maxsec) + grace);
    let (view, slept) = close_read_state_within(state, bound, sleep);
    let view = view.ok();
    if slept < bound && view.as_ref().is_none_or(|view| view.running) {
        sleep(bound - slept);
    }
    view
}

/// What the checks of step 6 look at.
struct Seen<'a> {
    /// The program was started.
    started: bool,
    /// Whether, and why, it was ended.
    stopped: Stopped,
    /// A bound role's state after the wait (`Some(None)`: it could not be closed or read); `None` for the reader.
    state: Option<Option<&'a StateView>>,
    /// The work folder holds an entry named like the command, or cannot be listed.
    work_named: bool,
    /// The session folders' sentence, when they make the role void.
    sessions: Option<&'static str>,
}

/// True when a session of a bound role may still be running after the wait (SB-24): its state could not be closed or
/// read, the lock not got in time included (the lock's holder may be a command in the middle of a session), or its
/// last fault is `process left`. The reader has no state and no session. It does not depend on what ended the role: a
/// time stop or a cancel comes first among the role's sentences and hides neither. A state that still marks a session
/// after the wait is not unsettled: the wait is as long as the mark, so that session's time is over.
fn unsettled_of(state: Option<Option<&StateView>>) -> bool {
    match state {
        None => false,
        Some(None) => true,
        Some(Some(view)) => view.fault.as_deref() == Some(FAULT_LEFT),
    }
}

/// The first reason that makes the role void, in the brief's order (SA-9, SA-10, SA-11).
fn void_of(seen: &Seen) -> Option<&'static str> {
    if !seen.started {
        return Some(NOT_STARTED);
    }
    match seen.stopped {
        Stopped::Time => return Some(TIME_STOP),
        Stopped::Cancel => return Some(CANCELLED),
        Stopped::No => {}
    }
    match seen.state {
        Some(None) => return Some(STATE_UNREAD),
        Some(Some(view)) if view.fault.as_deref() == Some(FAULT_LEFT) => return Some(PROCESS_LEFT),
        _ => {}
    }
    if seen.work_named {
        return Some(WORK_NAMED);
    }
    seen.sessions
}

/// True when an entry of the top level of `work` is named like the command (its name up to its first dot, letters
/// folded, is `lazymkv-menu`), or when `work` is not a real folder or cannot be listed (SA-9).
fn work_holds_command(work: &Path) -> bool {
    if !fs::symlink_metadata(work).is_ok_and(|meta| meta.is_dir()) {
        return true;
    }
    let Ok(entries) = fs::read_dir(work) else { return true };
    entries.into_iter().any(|entry| {
        entry.map_or(true, |entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.split('.').next() == Some(COMMAND)
        })
    })
}

/// What the role's session folders held (SA-10).
#[derive(Default)]
struct Listing {
    /// The session folders counted.
    count: u32,
    /// The checker: id to `FOLDER/v-ID-K`, the highest `K` of each id.
    checks: BTreeMap<String, String>,
    /// The sentence that makes the role void, if any.
    void: Option<&'static str>,
}

/// Lists `ROOT/run/JOB/FOLDER`, when it exists (SA-10): every entry must be a real folder named `eNNN` (the
/// explorer) or `v-ID-K` with `ID` among the entries and `K` from 1 to the limit (the checker); anything else, or a
/// folder that is not a real folder or cannot be listed, is `the session folder holds something else`. More explorer
/// folders than the limit is `more sessions than the limit`.
fn list_sessions(rt: &Runtime, binding: &Binding, role: Role, bound: &Bound) -> Listing {
    let folder = rt.work.join(SESSIONS_DIR).join(&binding.job).join(&binding.folder);
    let mut listing = Listing::default();
    let entries = match fs::symlink_metadata(&folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return listing,
        Ok(meta) if meta.is_dir() => fs::read_dir(&folder),
        _ => Err(io::Error::other(SESSIONS_OTHER)),
    };
    let Ok(entries) = entries else {
        listing.void = Some(SESSIONS_OTHER);
        return listing;
    };
    let mut last: BTreeMap<String, u32> = BTreeMap::new();
    for entry in entries {
        let named = entry.ok().filter(|entry| fs::symlink_metadata(entry.path()).is_ok_and(|meta| meta.is_dir()));
        let name = named.and_then(|entry| entry.file_name().into_string().ok());
        let fits = match (role, name.as_deref()) {
            (Role::Explorer, Some(name)) => explorer_name(name),
            (Role::Checker, Some(name)) => match checker_name(name, bound) {
                Some((id, run)) => {
                    let highest = last.entry(id.to_string()).or_insert(run);
                    *highest = (*highest).max(run);
                    true
                }
                None => false,
            },
            (_, None) => false,
        };
        if !fits {
            listing.void = Some(SESSIONS_OTHER);
            continue;
        }
        listing.count = listing.count.saturating_add(1);
    }
    if listing.void.is_none() && role == Role::Explorer && listing.count > bound.limit {
        listing.void = Some(SESSIONS_MORE);
    }
    let folder = &binding.folder;
    listing.checks = last.into_iter().map(|(id, run)| (id.clone(), format!("{folder}/v-{id}-{run}"))).collect();
    listing
}

/// True for `e` and three digits.
fn explorer_name(name: &str) -> bool {
    name.len() == 4 && name.starts_with('e') && name[1..].bytes().all(|byte| byte.is_ascii_digit())
}

/// The id and the run of `v-ID-K`, with `ID` among the bound entries and `K` a number from 1 to the limit, written
/// without a leading zero.
fn checker_name<'n>(name: &'n str, bound: &Bound) -> Option<(&'n str, u32)> {
    let (id, run) = name.strip_prefix("v-")?.rsplit_once('-')?;
    if !bound.entries.iter().any(|entry| entry.id == id) {
        return None;
    }
    if run.is_empty() || run.starts_with('0') || !run.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let run: u32 = run.parse().ok()?;
    (1..=bound.limit).contains(&run).then_some((id, run))
}

/// Step 8 (AD-5): `work/answer.json` read as a plain file of at most `ANSWER_MAX_BYTES` and parsed as `role`'s form;
/// anything else is `bad answer`. The bytes that parsed are written to the new file `dir/answer.json`, which the
/// answer names. Err is a copy that exists already or cannot be written (a copy this call made is removed again).
fn accept(role: BriefRole, work: &Path, dir: &Path) -> io::Result<RoleEnd> {
    let Ok(bytes) = read_plain(&work.join(ANSWER_FILE), ANSWER_MAX_BYTES as u64) else {
        return Ok(RoleEnd::Void(BAD_ANSWER));
    };
    let parsed = match role {
        BriefRole::Explorer => parse_explorer(&bytes).is_ok(),
        BriefRole::Checker => parse_checker(&bytes).is_ok(),
        BriefRole::Reader => parse_reader(&bytes).is_ok(),
    };
    if !parsed {
        return Ok(RoleEnd::Void(BAD_ANSWER));
    }
    let copy = dir.join(ANSWER_FILE);
    let mut file = OpenOptions::new().write(true).create_new(true).open(&copy)?;
    if let Err(error) = file.write_all(&bytes).and_then(|()| file.flush()) {
        drop(file);
        let _ = fs::remove_file(&copy);
        return Err(error);
    }
    Ok(RoleEnd::Answer(copy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_env_appends_the_extra_pairs_and_leaves_out_a_name_of_the_base_in_any_case() {
        let pair = |name: &str, value: &str| (name.to_string(), value.to_string());
        let base = vec![pair("PATH", "a"), pair("NoDefaultCurrentDirectoryInExePath", "1")];
        let extra = [
            pair("AGENT_KEY", "made-up"),
            pair("Path", "x"),
            pair("path", "y"),
            pair("NODEFAULTCURRENTDIRECTORYINEXEPATH", "0"),
        ];
        let merged = merge_env(base.clone(), &extra);
        assert_eq!(merged, [base[0].clone(), base[1].clone(), pair("AGENT_KEY", "made-up")]);
        assert_eq!(merge_env(base.clone(), &[]), base);
    }
    use crate::menu_run::command::{bind_explorer, read_state};
    use crate::menu_run::Profile;
    use lazymkv_core::testsupport::Scratch;
    use serde_json::{json, Value};
    use std::cell::RefCell;

    /// A state bound for an explorer in `scratch/cmd`, with a made-up runtime file and `maxsec` 300.
    fn bound_state(scratch: &Scratch) -> PathBuf {
        fs::write(scratch.0.join("runtime.json"), b"{}").unwrap();
        let binding = Binding {
            runtime: scratch.0.join("runtime.json"),
            disc: "d01".to_string(),
            job: "job".to_string(),
            folder: "explorer-1".to_string(),
            work: scratch.0.join("work"),
            profile: Profile {
                region: "A".to_string(),
                country: "us".to_string(),
                menu_lang: "eng".to_string(),
                audio_lang: "eng".to_string(),
                pg_lang: "eng".to_string(),
            },
            maxsec: 300,
            places: None,
        };
        fs::create_dir_all(scratch.0.join("cmd")).unwrap();
        let state = scratch.0.join("cmd").join(STATE_FILE);
        bind_explorer(&state, &binding, 3).unwrap();
        state
    }

    /// Calls the wait with a `sleep` that only records, and gives what it was called with.
    fn wait_recorded(state: &Path) -> (Option<StateView>, Vec<Duration>) {
        let slept = RefCell::new(Vec::new());
        let view = wait_after(state, 300, 120, &|time| slept.borrow_mut().push(time));
        (view, slept.into_inner())
    }

    fn seen(state: Option<Option<&StateView>>) -> Seen<'_> {
        Seen { started: true, stopped: Stopped::No, state, work_named: false, sessions: None }
    }

    #[test]
    fn a_state_without_a_mark_waits_for_nothing() {
        let scratch = Scratch::new("role-wait-none");
        let state = bound_state(&scratch);
        let (view, slept) = wait_recorded(&state);
        assert_eq!(slept, []);
        let view = view.unwrap();
        assert!(view.closed && !view.running);
        assert_eq!(void_of(&seen(Some(Some(&view)))), None);
    }

    #[test]
    fn a_state_that_marks_a_session_waits_the_sessions_seconds_and_120() {
        let scratch = Scratch::new("role-wait-mark");
        let state = bound_state(&scratch);
        let mut value: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        value["running"] = json!({"session": "e001", "until": 1});
        fs::write(&state, serde_json::to_vec(&value).unwrap()).unwrap();
        let (view, slept) = wait_recorded(&state);
        assert_eq!(slept, [Duration::from_secs(420)]);
        let view = view.unwrap();
        assert!(view.closed && view.running);
    }

    #[test]
    fn a_state_that_does_not_read_waits_the_same_and_makes_the_role_void() {
        let scratch = Scratch::new("role-wait-unread");
        let state = bound_state(&scratch);
        fs::write(&state, b"not the form").unwrap();
        let (view, slept) = wait_recorded(&state);
        assert_eq!(slept, [Duration::from_secs(420)]);
        assert_eq!(view, None);
        assert_eq!(void_of(&seen(Some(None))), Some("the state cannot be read"));
        // A missing state is the same.
        fs::remove_file(&state).unwrap();
        assert_eq!(wait_recorded(&state), (None, vec![Duration::from_secs(420)]));
    }

    #[test]
    fn a_state_whose_lock_another_holds_is_given_up_after_the_sessions_seconds_and_120() {
        let scratch = Scratch::new("role-wait-locked");
        let state = bound_state(&scratch);
        let holder = fs::File::open(&state).unwrap();
        holder.lock().unwrap();
        // The holder lets go after a while, so that a wait without a bound ends too and the test does not hang.
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            drop(holder);
        });
        let started = Instant::now();
        let (view, slept) = wait_recorded(&state);
        let real = started.elapsed();
        release.join().unwrap();
        assert_eq!(view, None, "not got in time: the state cannot be read");
        assert_eq!(void_of(&seen(Some(view.as_ref()))), Some("the state cannot be read"));
        // The tries' pauses add up to the session's seconds and 120, and no second wait of that length follows.
        assert_eq!(slept.iter().sum::<Duration>(), Duration::from_secs(420));
        assert!(slept.iter().all(|pause| *pause <= Duration::from_secs(1)), "{:?}", slept.iter().max());
        assert!(real < Duration::from_secs(3), "{real:?}");
        // The state was not closed by the wait that gave up.
        assert!(!read_state(&state).unwrap().closed);
    }

    #[test]
    fn a_state_whose_lock_is_let_go_during_the_wait_is_read_and_the_rest_is_waited() {
        let scratch = Scratch::new("role-wait-late-lock");
        let state = bound_state(&scratch);
        let mut value: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        value["running"] = json!({"session": "e001", "until": 1});
        fs::write(&state, serde_json::to_vec(&value).unwrap()).unwrap();
        let holder = RefCell::new(Some(fs::File::open(&state).unwrap()));
        holder.borrow().as_ref().unwrap().lock().unwrap();
        // The lock is let go at the third pause.
        let slept = RefCell::new(Vec::new());
        let view = wait_after(&state, 300, 120, &|time| {
            slept.borrow_mut().push(time);
            if slept.borrow().len() == 3 {
                holder.borrow_mut().take();
            }
        });
        let slept = slept.into_inner();
        let view = view.unwrap();
        assert!(view.closed && view.running);
        assert_eq!(slept.iter().sum::<Duration>(), Duration::from_secs(420), "{slept:?}");
        assert_eq!(slept.len(), 4, "three pauses, then the rest at once: {slept:?}");
    }

    #[test]
    fn a_search_path_entry_with_the_windows_separator_is_refused_there() {
        let entry = std::env::temp_dir().join("lazymkv;role-cmd");
        assert_eq!(one_path_entry(&entry), !cfg!(windows));
    }

    #[test]
    fn the_agents_search_path_starts_with_the_command_folder_and_holds_no_relative_entry() {
        let command_dir = std::env::temp_dir().join("lazymkv-role-cmd");
        for given in [Some(command_dir.as_path()), None] {
            let env = agent_env(given);
            let path = env.iter().find(|(name, _)| name == "PATH").map(|(_, value)| value.clone()).unwrap();
            let entries: Vec<PathBuf> = std::env::split_paths(&path).collect();
            if given.is_some() {
                assert_eq!(entries.first(), Some(&command_dir));
            }
            assert!(entries.iter().all(|entry| entry.is_absolute()), "{entries:?}");
            let named = |(name, value): &(String, String)| name == "NoDefaultCurrentDirectoryInExePath" && value == "1";
            assert_eq!(env.iter().any(named), cfg!(windows));
        }
    }

    #[test]
    fn a_relative_role_folder_is_refused_and_nothing_is_made() {
        let dir = PathBuf::from("lazymkv-role-relative-made-up");
        let root = std::env::temp_dir().join("lazymkv-role-relative-root");
        let rt = Runtime {
            layout: crate::menu_run::runtime::Layout::V1,
            programs: root.clone(),
            work: root.clone(),
            launcher: root.join("bin").join("l"),
            java_home: None,
            result: crate::menu_run::runtime::ResultForm::ExitCode,
            launcher_options: Vec::new(),
            driver: "bin/d".to_string(),
            files: BTreeMap::new(),
            libbluray: None,
        };
        let program = std::env::temp_dir().join("lazymkv-made-up-agent").to_string_lossy().into_owned();
        let command = [program, "{brief}".to_string()];
        let cap = Duration::from_secs(1);
        let plan = RolePlan { role: BriefRole::Reader, dir: &dir, command: &command, cap, bound: None, env: &[] };
        let slept = RefCell::new(Vec::new());
        let guard = lazymkv_platform::native_guard();
        let refused = run_role_with(&rt, &*guard, &|| false, &plan, &|time| slept.borrow_mut().push(time)).unwrap_err();
        assert_eq!(refused.to_string(), "the role's folder is not a full path");
        assert!(!dir.exists() && !dir.join("cmd").exists() && !dir.join("work").exists());
        assert!(slept.into_inner().is_empty());
    }

    #[test]
    fn a_relative_command_folder_is_never_put_on_the_search_path() {
        let relative = Path::new("relative").join("cmd");
        let env = agent_env(Some(&relative));
        let path = env.iter().find(|(name, _)| name == "PATH").map(|(_, value)| value.clone()).unwrap();
        let entries: Vec<PathBuf> = std::env::split_paths(&path).collect();
        assert_ne!(entries.first(), Some(&relative));
        assert!(entries.iter().all(|entry| entry.is_absolute()), "{entries:?}");
        assert!(!one_path_entry(&relative), "run_role refuses it as the command folder that cannot be on the path");
    }

    #[test]
    fn session_names_are_read_strictly() {
        assert!(explorer_name("e001") && explorer_name("e999"));
        for name in ["e01", "e0001", "E001", "f001", "e00a", "v-c001-1"] {
            assert!(!explorer_name(name), "{name}");
        }
        let entry = |id: &str| CheckEntry { id: id.to_string(), script: PathBuf::from("/map/s.txt"), label_shot: None };
        let entries = [entry("c001"), entry("c002")];
        let binding = Binding {
            runtime: PathBuf::from("/r.json"),
            disc: "d01".to_string(),
            job: "job".to_string(),
            folder: "checker-1".to_string(),
            work: PathBuf::from("/w"),
            profile: Profile {
                region: "A".to_string(),
                country: "us".to_string(),
                menu_lang: "eng".to_string(),
                audio_lang: "eng".to_string(),
                pg_lang: "eng".to_string(),
            },
            maxsec: 60,
            places: None,
        };
        let bound = Bound { program: Path::new("/p"), binding, limit: 2, map: None, entries: &entries };
        assert_eq!(checker_name("v-c001-1", &bound), Some(("c001", 1)));
        assert_eq!(checker_name("v-c002-2", &bound), Some(("c002", 2)));
        for name in ["v-c001-3", "v-c001-0", "v-c001-01", "v-c003-1", "v-play-1", "v-c001-", "c001-1", "v-c001-1x"] {
            assert_eq!(checker_name(name, &bound), None, "{name}");
        }
    }

    #[test]
    fn a_state_not_read_or_with_a_process_left_is_unsettled_whatever_ended_the_role() {
        // The reader has no state.
        assert!(!unsettled_of(None));
        // A state that could not be closed or read, its lock not got in time included.
        assert!(unsettled_of(Some(None)));
        let mut view = StateView {
            role: Role::Explorer,
            used: 1,
            checks: BTreeMap::new(),
            running: false,
            closed: true,
            fault: None,
        };
        assert!(!unsettled_of(Some(Some(&view))));
        view.fault = Some("setup 70".to_string());
        assert!(!unsettled_of(Some(Some(&view))));
        view.fault = Some("process left".to_string());
        assert!(unsettled_of(Some(Some(&view))));
        // The time stop and the cancel come first among the sentences, and hide neither.
        for stopped in [Stopped::Time, Stopped::Cancel] {
            for state in [Some(None), Some(Some(&view))] {
                let cut = Seen { stopped, ..seen(state) };
                assert!(matches!(void_of(&cut), Some("ended at the time stop" | "cancelled")));
                assert!(unsettled_of(cut.state));
            }
        }
    }

    #[test]
    fn the_first_reason_decides() {
        let left = StateView {
            role: Role::Explorer,
            used: 1,
            checks: BTreeMap::new(),
            running: false,
            closed: true,
            fault: Some("process left".to_string()),
        };
        let mut all = Seen {
            started: true,
            stopped: Stopped::Time,
            state: Some(Some(&left)),
            work_named: true,
            sessions: Some(SESSIONS_MORE),
        };
        assert_eq!(void_of(&all), Some("ended at the time stop"));
        all.stopped = Stopped::Cancel;
        assert_eq!(void_of(&all), Some("cancelled"));
        all.stopped = Stopped::No;
        assert_eq!(void_of(&all), Some("a session left a process running"));
        all.state = None;
        assert_eq!(void_of(&all), Some("the work folder holds a program named as the command"));
        all.work_named = false;
        assert_eq!(void_of(&all), Some("more sessions than the limit"));
        all.started = false;
        assert_eq!(void_of(&all), Some("not started"));
    }
}
