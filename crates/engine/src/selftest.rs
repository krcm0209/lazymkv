//! The self-test (design parts 3.7, 9.4; Rulings S53, S79 to S81, RP-9): the MakeMKV check with the (version,
//! licence code) it records across restarts, each tool's path, version and where it was found, with mkvmerge, ffprobe
//! and ffmpeg judged against their minimum versions (S80 as amended by call 9 of pull request 6's notes, decision E1,
//! Rulings T6-R4, T6-R5) and a tool whose version run did not complete failing its check (the review of pull request
//! #21 (X3)), the write, rename and delete probe of the three roots and of `tv_root` when it is set (T42-R16), the
//! TMDb token's check, the two webhooks' connection checks (Ruling T4-R14), and what a `retry` re-checks for a
//! waiting job, and, last, the four rows about agent mode's menu runtime (`selftest_menu`). Every run is recorded
//! capture-style under `<data>/selftest/` (design part 7.2). The owner thread runs none of this itself: it hands each
//! self-test and re-check to a thread of its own (design part 4.4).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use lazymkv_clients::{authentication_url, user_agent, webhook_target, HttpTransport, TransportError, WebhookTarget};
use lazymkv_core::ipc::{OutputStream, SelfTest, SelfTestCheck, WEBHOOK_SECRETS};
use lazymkv_core::job::{Event, State, Tool};
use lazymkv_core::plan::{Kind, Mode};
use lazymkv_core::record::JobRecord;
use lazymkv_core::settings::{version_triple, Settings};
use lazymkv_core::toolver::{self, Standing};
use lazymkv_platform::{rename_no_replace, write_atomic, Host, ProcessGuard, Reach, SecretStore, ShareConnector};
use lazymkv_tools::makemkv::{Kill, EXIT_WAIT_PASSED, LISTING_PAST_LIMIT, LISTING_SILENT};
use lazymkv_tools::{
    find_tool, list_drives, run_recorded, save_debug_log, with_suffix, CancelToken, Found, LineAction, Limits, ToolCtx,
    ToolLocation,
};
use serde_json::{json, Value};

use crate::file_phase::PARTIAL_FOLDER;
use crate::menu_map::AgentSeam;
use crate::room::{with_room, RoomDesk};
use crate::selftest_menu::{menu_checks, MENU_CHECKS};
use crate::space::{
    extract_check, make_root, planned_check, planned_remux_promise, rip_check, rip_promise, staged_bytes,
    staged_remux_check, unreachable, volume_of, Promises, SpaceCheck,
};
use crate::steps::version_of;

/// The folder of the data folder the self-test records into (design part 7.2, S79).
const SELFTEST_DIR: &str = "selftest";
/// The file the recorded (version, licence code) lives in (RP-9).
const RECORDED_FILE: &str = "makemkv-check.json";
/// The MakeMKV check's run file outside a job (S79).
const DRIVE_LIST_FILE: &str = "drive-list.txt";
/// The root probe's file, and its name after the rename (spec 7).
const PROBE_FILE: &str = "lazymkv-selftest.probe";
const PROBE_RENAMED: &str = "lazymkv-selftest.probe.renamed";
/// The detail of a check that has not run since the engine started (S80).
const NOT_CHECKED: &str = "not checked since the engine started";

/// Locks `mutex`, ignoring a poison a panicked thread left.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// MakeMKV's last check and the (version, licence code) it recorded (design part 3.7), kept in `file` across restarts
/// (RP-9). Def: T26. Use: T26.
pub(crate) struct MakeMkvState {
    /// The last MakeMKV check outside a job, None until one ran.
    pub last: Option<SelfTestCheck>,
    /// The (version, licence code) the last listing recorded, None before the first.
    pub recorded: Option<(Option<String>, Option<u32>)>,
    /// `<data>/selftest/makemkv-check.json`, or None to keep `recorded` in memory only.
    pub file: Option<PathBuf>,
}

impl MakeMkvState {
    /// `file` is `<data>/selftest/makemkv-check.json`; `recorded` is read from it, `{"version":..,"licence":..}`,
    /// and stays None when it is absent or unreadable. Def: T26. Use: T26.
    pub(crate) fn open(data: &Path) -> MakeMkvState {
        let file = data.join(SELFTEST_DIR).join(RECORDED_FILE);
        let recorded = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).and_then(
            |value| {
                let version = match &value["version"] {
                    Value::String(version) => Some(version.clone()),
                    Value::Null => None,
                    _ => return None,
                };
                let licence = match &value["licence"] {
                    Value::Null => None,
                    other => Some(u32::try_from(other.as_u64()?).ok()?),
                };
                Some((version, licence))
            },
        );
        MakeMkvState { last: None, recorded, file: Some(file) }
    }

    /// True when (version, licence) differs from a recorded one; records it, and rewrites `file` with write_atomic
    /// whenever `recorded` changes. A file that cannot be written keeps the new state in memory. Def: T26. Use: T26.
    pub(crate) fn observe(&mut self, version: Option<String>, licence: Option<u32>) -> bool {
        let seen = (version, licence);
        if self.recorded.as_ref() == Some(&seen) {
            return false;
        }
        let changed = self.recorded.is_some();
        if let Some(file) = &self.file {
            let bytes = serde_json::to_vec(&json!({"version": seen.0, "licence": seen.1}));
            let parent = file.parent().unwrap_or_else(|| Path::new(""));
            let _ = bytes.map_err(io::Error::from).and_then(|bytes| {
                fs::create_dir_all(parent)?;
                write_atomic(file, &bytes)
            });
        }
        self.recorded = Some(seen);
        changed
    }
}

/// The engine's one `MakeMkvState` (S79), shared by the owner, the checks and every job's drive listing, with the flag
/// a changed (version, licence code) raises until the owner takes it and delivers MakeMkvChanged (design part 3.7).
/// Def: T26. Use: T26.
pub(crate) struct MakeMkv {
    state: Mutex<MakeMkvState>,
    changed: AtomicBool,
}

impl MakeMkv {
    /// The shared state over `state` (S79). Def: T26. Use: T26.
    pub(crate) fn new(state: MakeMkvState) -> MakeMkv {
        MakeMkv { state: Mutex::new(state), changed: AtomicBool::new(false) }
    }

    /// `MakeMkvState::observe` of a listing that printed a version; a change raises the flag (design part 3.7, S79). A
    /// listing with no version (a `makemkvcon` that started and died) says nothing about MakeMKV and is not observed,
    /// so it raises no change and leaves the recorded check alone (ruling at the final review). Def: T26. Use: T26
    /// (with every job's drive listing in steps.rs).
    pub(crate) fn observe(&self, version: Option<String>, licence: Option<u32>) {
        if version.is_some() && lock(&self.state).observe(version, licence) {
            self.changed.store(true, Ordering::SeqCst);
        }
    }

    /// Whether a change was observed since the last call, lowering the flag (design part 3.7). Def: T26. Use: T26.
    pub(crate) fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::SeqCst)
    }

    /// The last check marked busy, for a check that comes while a `makemkvcon` runs (design part 3.7, S80); without
    /// one, a busy check that is not ok, with `why`.
    fn busy(&self, why: &str) -> SelfTestCheck {
        let last = lock(&self.state).last.clone();
        let mut check = last.unwrap_or_else(|| check(Tool::Makemkvcon.as_str(), false, why.to_string()));
        check.busy = true;
        check
    }

    /// Keeps `check` as the last MakeMKV check.
    fn set_last(&self, check: &SelfTestCheck) {
        lock(&self.state).last = Some(check.clone());
    }
}

/// A check with no path, version or place, not busy.
pub(crate) fn check(name: &str, ok: bool, detail: String) -> SelfTestCheck {
    SelfTestCheck { name: name.to_string(), ok, detail, path: None, version: None, found: None, busy: false }
}

/// The check of `name` before it ran (S80): not ok, not busy, every optional field None. Def: T26. Use: T26.
pub(crate) fn not_checked(name: &str) -> SelfTestCheck {
    check(name, false, NOT_CHECKED.to_string())
}

/// The self-test a start shows until the first `run_selftest` (S80): `makemkv`, the check at start, then the other
/// fifteen checks `not_checked`, in S80's order: the nine of S80 with `tv_root` after `movies_root` (T42-R16), then one
/// per webhook secret (Ruling T4-R14), then the four of agent mode's menu runtime (MR3-R21). Def: T26. Use: T26.
/// Changed: phase 4 pull request 2 (`tv_root`), menu runtime step 3 (the last four).
pub(crate) fn first_selftest(makemkv: SelfTestCheck) -> SelfTest {
    let roots = ["staging_root", "tuning_root", "movies_root", "tv_root"];
    let others = ["mkvmerge", "ffprobe", "ffmpeg", "java"].into_iter().chain(roots).chain(["tmdb_token"]);
    let names = others.chain(WEBHOOK_SECRETS).chain(MENU_CHECKS);
    SelfTest { checks: std::iter::once(makemkv).chain(names.map(not_checked)).collect() }
}

/// The serde spelling of `found`, as the check's `found` shows it (design part 9.2).
pub(crate) fn found_text(found: Found) -> Option<String> {
    serde_json::to_value(found).ok().and_then(|value| value.as_str().map(str::to_string))
}

/// Whether a MSG:1005 version is below `minimum` (design part 3.7, spec 9.1); an unreadable one is not. Def: T26.
/// Use: T26.
pub(crate) fn below_minimum(version: &str, minimum: &str) -> bool {
    matches!((version_of(version), version_triple(minimum)), (Some(have), Some(need)) if have < need)
}

/// A found tool's `ok` and detail (S80 as amended by call 9, decision E1, Ruling T6-R5): `<tool> <version>` at or
/// above `minimum` or with no minimum; `<tool> is version <version>, below the minimum <minimum>`, not ok; and, ok,
/// `<tool> <version>; the version could not be judged against the minimum <minimum>` for a version
/// `toolver::release_number` cannot read, `<tool> printed no version; it could not be judged against the minimum
/// <minimum>` for no version, or `<tool> printed no version` for no version and no minimum. Def: T6-2. Use: T6-2.
pub(crate) fn judged(name: &str, version: Option<&str>, minimum: Option<&str>) -> (bool, String) {
    let Some(minimum) = minimum else {
        return match version {
            Some(version) => (true, format!("{name} {version}")),
            None => (true, format!("{name} printed no version")),
        };
    };
    let Some(version) = version else {
        return (true, format!("{name} printed no version; it could not be judged against the minimum {minimum}"));
    };
    match toolver::standing(version, minimum) {
        Standing::AtLeast => (true, format!("{name} {version}")),
        Standing::Below => (false, format!("{name} is version {version}, below the minimum {minimum}")),
        Standing::Unreadable => {
            (true, format!("{name} {version}; the version could not be judged against the minimum {minimum}"))
        }
    }
}

/// The version a tool prints (design part 9.2): the word after "mkvmerge v", "ffprobe version " or "ffmpeg version "
/// on stdout's first line, or for java the text between the first two `"` of stderr's first line; None otherwise.
/// Def: T26. Use: T26.
pub(crate) fn version_in(tool: Tool, stdout: &str, stderr: &str) -> Option<String> {
    let first = |text: &str| text.lines().next().unwrap_or_default().to_string();
    let after = |line: String, marker: &str| {
        let rest = &line[line.find(marker)? + marker.len()..];
        let word = rest.split_whitespace().next()?;
        Some(word.to_string())
    };
    match tool {
        Tool::Mkvmerge => after(first(stdout), "mkvmerge v"),
        Tool::Ffprobe => after(first(stdout), "ffprobe version "),
        Tool::Ffmpeg => after(first(stdout), "ffmpeg version "),
        Tool::Java => {
            let line = first(stderr);
            let mut parts = line.split('"').skip(1);
            let inside = parts.next()?;
            parts.next().map(|_| inside.to_string())
        }
        Tool::Makemkvcon => None,
    }
}

/// How a tool's version run ended (design part 9.2; the review of pull request #21 (X3)). Def: T26, the review of
/// pull request #21 (X3). Use: T26.
#[derive(Debug, PartialEq)]
pub(crate) enum VersionRun {
    /// The run completed, whatever its exit code, and `version_in` read this version from it, or none.
    Completed(Option<String>),
    /// The run could not be recorded or the program could not start: the error's text.
    NotRun(String),
    /// `limits.header` passed and the run was killed.
    PastLimit,
    /// The check's cancel token ended the run.
    Cancelled,
}

/// The arguments of `tool`'s version run: `--version` for mkvmerge, `-version` for the others. Def: T35-12.
/// Use: T35-12.
pub(crate) fn version_args(tool: Tool) -> Vec<String> {
    let flag = if tool == Tool::Mkvmerge { "--version" } else { "-version" };
    vec![flag.to_string()]
}

/// Runs `<program> --version` (mkvmerge) or `-version` (ffprobe, ffmpeg, java) under `limits.header`, recorded at
/// `out` (`<data>/selftest/<tool>-version.txt`, design part 7.2): a run that completed, whatever its exit code, is
/// read with `version_in`; a run that could not be recorded or started, one the header limit killed and one the
/// cancel token ended are each told apart, with no version (the review of pull request #21 (X3)). Def: T26.
/// Use: T26.
pub(crate) fn tool_version(ctx: &ToolCtx, tool: Tool, program: &Path, out: &Path) -> VersionRun {
    let ran = run_recorded(ctx, program, &version_args(tool), out, Some(ctx.limits.header), false, &mut |_| {
        LineAction::Continue
    });
    let run = match ran {
        Ok(run) => run,
        Err(error) => return VersionRun::NotRun(error.to_string()),
    };
    if run.cancelled {
        return VersionRun::Cancelled;
    }
    if run.timed_out {
        return VersionRun::PastLimit;
    }
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = fs::read(with_suffix(out, ".stderr")).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    VersionRun::Completed(version_in(tool, &stdout, &stderr.unwrap_or_default()))
}

/// A found tool's `ok`, detail and version from its version run (S80 as amended by call 9, Ruling T6-R5; the review
/// of pull request #21 (X3)): a completed run is `judged` against `minimum` and keeps the version it printed; a run
/// that did not complete is not ok and has no version, with `<tool> could not run: <error>` when it could not be
/// recorded or started, `<tool> did not finish its version run within the header limit and was killed` when
/// `limits.header` killed it, and `the version run was cancelled` when the check's cancel token ended it, as the
/// MakeMKV check words its listing's. Def: T26, the review of pull request #21 (X3). Use: T26.
pub(crate) fn version_check(name: &str, run: VersionRun, minimum: Option<&str>) -> (bool, String, Option<String>) {
    match run {
        VersionRun::Completed(version) => {
            let (ok, detail) = judged(name, version.as_deref(), minimum);
            (ok, detail, version)
        }
        VersionRun::NotRun(error) => (false, format!("{name} could not run: {error}"), None),
        VersionRun::PastLimit => {
            (false, format!("{name} did not finish its version run within the header limit and was killed"), None)
        }
        VersionRun::Cancelled => (false, "the version run was cancelled".to_string(), None),
    }
}

/// Sentence 16 when `run` read a version of `tool` below its minimum (T35-R20): `<tool> is version <version>, below
/// the minimum <minimum>`, the self-test's words (`judged`). No version, one that cannot be read, a run that did not
/// complete and a tool with no minimum (makemkvcon, java) give None. Def: T35-12. Use: T35-12.
pub(crate) fn below_its_minimum(tool: Tool, run: &VersionRun) -> Option<String> {
    let VersionRun::Completed(Some(version)) = run else {
        return None;
    };
    let minimum = toolver::minimum(tool)?;
    let (ok, detail) = judged(tool.as_str(), Some(version), Some(minimum));
    (!ok).then_some(detail)
}

/// A tool file's size and modification time, which say whether it changed since it was judged.
type Stamp = (u64, Option<SystemTime>);

/// The stamp of the file at `path`, None when it cannot be read.
fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// The engine's memory of judged tool files (T35-R20, ruling T35-E11): for each file of mkvmerge, ffprobe or ffmpeg
/// whose version ran in this engine run, its stamp then and sentence 16 when the version was below the minimum. One
/// value is made where the engine starts and shared by the steps (`RealSteps`) and the checks (`CheckEnv`), so a file
/// is judged once per engine run, and again when its size or time changes. A check of a waiting job runs the version
/// again and replaces the entry. Def: T35-12. Use: T35-12.
#[derive(Default)]
pub(crate) struct JudgedTools {
    files: Mutex<BTreeMap<PathBuf, (Stamp, Option<String>)>>,
}

impl JudgedTools {
    /// What the memory holds of the file at `path` while its stamp is unchanged: Some(sentence 16) for a version below
    /// the minimum, Some(None) for one that holds nothing; None when the file was not judged or changed since. Reads
    /// the file's stamp and runs nothing, so the owner thread may ask it. Def: T35-12. Use: T35-12.
    pub(crate) fn remembered(&self, path: &Path) -> Option<Option<String>> {
        let now = stamp(path)?;
        let files = lock(&self.files);
        let (then, below) = files.get(path)?;
        (*then == now).then(|| below.clone())
    }

    /// Judges `tool`'s file at `path` by `run`, its version run, and returns the run. The stamp is read before the run.
    /// A run that completed or that the header limit killed replaces the memory's entry. A run that could not run
    /// removes the entry, since a failed run holds nothing (T35-R20), so an earlier "below" no longer holds the job.
    /// A cancelled run says nothing of the file and leaves the entry, and a tool with no minimum is never kept.
    /// Def: T35-12. Use: T35-12.
    pub(crate) fn judge(&self, tool: Tool, path: &Path, run: impl FnOnce() -> VersionRun) -> VersionRun {
        let before = stamp(path);
        let run = run();
        match (&run, before, toolver::minimum(tool)) {
            (_, _, None) | (VersionRun::Cancelled, _, _) => {}
            (VersionRun::NotRun(_), _, _) | (_, None, _) => {
                lock(&self.files).remove(path);
            }
            (_, Some(before), Some(_)) => {
                lock(&self.files).insert(path.to_path_buf(), (before, below_its_minimum(tool, &run)));
            }
        }
        run
    }
}

/// The write, rename and delete probe of spec 7 in `dir`: `lazymkv-selftest.probe` written, renamed with
/// `rename_no_replace` and deleted; Err is the sentence of the step that failed.
fn probe(dir: &Path) -> Result<(), String> {
    let at = |path: &Path, error: io::Error| format!("{}: {error}", path.display());
    let (probe, renamed) = (dir.join(PROBE_FILE), dir.join(PROBE_RENAMED));
    let _ = fs::remove_file(&renamed);
    fs::write(&probe, b"lazymkv self-test\n").map_err(|error| at(&probe, error))?;
    if let Err(error) = rename_no_replace(&probe, &renamed) {
        let _ = fs::remove_file(&probe);
        return Err(at(&renamed, error));
    }
    fs::remove_file(&renamed).map_err(|error| at(&renamed, error))
}

/// The write, rename and delete probe of spec 7 in `root` (in `<root>/.lazymkv-partial` when `library`). Changed:
/// `reach` first (spec 13, "each root reachable"; Ruling W15), then `make_root` for staging and tuning, then the probe.
/// `down` maps a volume key to why its share did not answer earlier in the same self-test: a root on a volume that
/// already did not answer takes that answer without asking again (review round 1 of pull request 3, R36), and a
/// root whose share does not answer adds its volume. Only failures are kept, so a volume that answered is asked again
/// for each root and a share that drops between two checks is still seen; a root with no volume is always asked.
/// A root that does not answer fails with `<root> is unreachable: <why>`, `space.rs`' wording. A staging or tuning
/// root is made when only its last folder is missing (design part 6.2), and fails with `make_root`'s text otherwise.
/// A library root that is not a folder fails with `<root> is not a folder`, and only the partial folder inside an
/// existing root is made, so a mistyped or unmounted root never passes or leaves a folder behind (ruling at the final
/// review). Def: T26, T3-17, its `down` PR #14 review round 1 (R36). Use: T26, T3-17.
pub(crate) fn root_check(
    name: &str,
    root: Option<&str>,
    library: bool,
    shares: &dyn ShareConnector,
    down: &mut BTreeMap<String, String>,
) -> SelfTestCheck {
    let Some(root) = root else {
        return check(name, false, format!("{name} is unset"));
    };
    let dir = if library { Path::new(root).join(PARTIAL_FOLDER) } else { PathBuf::from(root) };
    let volume = shares.volume(root);
    let reach = match volume.as_ref().and_then(|key| down.get(key)) {
        Some(why) => Reach::Unreachable(why.clone()),
        None => shares.reach(root),
    };
    if let (Reach::Unreachable(why), Some(key)) = (&reach, volume) {
        down.entry(key).or_insert_with(|| why.clone());
    }
    let made = if let Reach::Unreachable(why) = reach {
        Err(format!("{root} is unreachable: {why}"))
    } else if !library {
        make_root(root)
    } else if !Path::new(root).is_dir() {
        Err(format!("{root} is not a folder"))
    } else {
        match fs::create_dir(&dir) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(format!("{}: {error}", dir.display())),
            _ => Ok(()),
        }
    };
    let (ok, detail) = match made.and_then(|()| probe(&dir)) {
        Ok(()) => (true, format!("{} takes a write, a rename and a delete", dir.display())),
        Err(error) => (false, error),
    };
    SelfTestCheck { path: Some(root.to_string()), ..check(name, ok, detail) }
}

/// The detail of the `tv_root` check when `tv_root` is not set: the check passes, as an unset webhook does, because a
/// TV disc is held until it is set (T42-R16, sentence 7). Def: phase 4 pull request 2.
pub(crate) const TV_ROOT_NOT_SET: &str = "tv_root is not set; a TV disc is held until it is";

/// The self-test's check of `tv_root` (T42-R16): set, `root_check` probes it as a library root, inside its
/// `.lazymkv-partial` (sentence 6); unset, it passes with `TV_ROOT_NOT_SET` and asks nothing of a share.
/// Def: phase 4 pull request 2.
pub(crate) fn tv_root_check(
    root: Option<&str>,
    shares: &dyn ShareConnector,
    down: &mut BTreeMap<String, String>,
) -> SelfTestCheck {
    match root {
        Some(_) => root_check("tv_root", root, true, shares, down),
        None => check("tv_root", true, TV_ROOT_NOT_SET.to_string()),
    }
}

/// The words of a transport error, for a check's detail.
fn transport_text(error: &TransportError) -> String {
    match error {
        TransportError::Timeout => "no answer came in time".to_string(),
        TransportError::Unreachable(why) => why.clone(),
        TransportError::Unrecorded(url) => format!("no answer is recorded for {url}"),
    }
}

/// GET authentication_url() with the bearer token; ok on 200 (design part 9.4, S53). Def: T26. Use: T26.
pub(crate) fn token_check(http: &dyn HttpTransport, token: Option<&str>) -> SelfTestCheck {
    const NAME: &str = "tmdb_token";
    let Some(token) = token else {
        return check(NAME, false, "no tmdb_token is set".to_string());
    };
    let (bearer, agent) = (format!("Bearer {token}"), user_agent());
    match http.get(&authentication_url(), &[("Authorization", &bearer), ("User-Agent", &agent)]) {
        Ok(response) if response.status == 200 => check(NAME, true, "TMDb answered 200 to the token".to_string()),
        Ok(response) => check(NAME, false, format!("TMDb answered {} to the token", response.status)),
        Err(error) => check(NAME, false, format!("TMDb could not be asked: {}", transport_text(&error))),
    }
}

/// The detail of a webhook check whose URL is not set: the check passes, because design part 12.7 makes the generic
/// webhook optional and part 8.6 skips an unset channel (Ruling T4-R14). Def: T4-13. Use: T4-13.
pub(crate) const WEBHOOK_NOT_SET: &str = "not set; its notifications are skipped";
/// The detail of a webhook check whose stored value `webhook_target` does not read (Ruling T4-R14). Def: T4-13.
/// Use: T4-13.
pub(crate) const NOT_A_WEBHOOK_URL: &str = "the value is not an http or https URL";

/// `<host>:<port>` of a target, the host in brackets when it holds a `:` (an IPv6 address), so `[::1]:8123`.
fn host_port(target: &WebhookTarget) -> String {
    if target.host.contains(':') {
        format!("[{}]:{}", target.host, target.port)
    } else {
        format!("{}:{}", target.host, target.port)
    }
}

/// The self-test's check of webhook secret `name` (design part 8.6, spec 13, S53; Ruling T4-R14): None passes with
/// WEBHOOK_NOT_SET; a value `webhook_target` does not read fails with NOT_A_WEBHOOK_URL; otherwise one
/// `http.connect(host, port)`, no request and no TLS handshake, so the owner's automation never fires: Ok passes with
/// `<host>:<port> accepted a connection`, Err fails with `<host>:<port> could not be reached: <transport_text>`.
/// `path` is always None and no text holds the URL, its path, its query or its userinfo (the URL is a secret,
/// ENG-17). Def: T4-13. Use: T4-13.
pub(crate) fn webhook_check(http: &dyn HttpTransport, name: &str, url: Option<&str>) -> SelfTestCheck {
    let Some(url) = url else {
        return check(name, true, WEBHOOK_NOT_SET.to_string());
    };
    let Some(target) = webhook_target(url) else {
        return check(name, false, NOT_A_WEBHOOK_URL.to_string());
    };
    let place = host_port(&target);
    match http.connect(&target.host, target.port) {
        Ok(()) => check(name, true, format!("{place} accepted a connection")),
        Err(error) => check(name, false, format!("{place} could not be reached: {}", transport_text(&error))),
    }
}

/// A waiting job as a `retry` re-checks it (Ruling S81): its record, its own settings (ENG-19) and its folder.
/// Def: T26. Use: T26.
pub(crate) struct RecheckJob {
    /// The job's record when the retry came.
    pub(crate) record: JobRecord,
    /// The settings the job started with.
    pub(crate) settings: Settings,
    /// `<data>/jobs/<id>`.
    pub(crate) job_dir: PathBuf,
}

/// What the self-test and the re-checks run with (design parts 3.6, 3.7, 9.4): the tool lookup's places, the limits,
/// the platform parts, the transport, the secrets, the last scan's Java use, the shared MakeMKV state and the shares
/// (Ruling W15). Def: T26, T3-17. Use: T26, T3-17.
#[derive(Clone)]
pub(crate) struct CheckEnv {
    /// The data folder; the self-test records into `<data>/selftest/`.
    pub(crate) data: PathBuf,
    /// The resources folder the tool lookup reads second (design part 3.6).
    pub(crate) resources: Option<PathBuf>,
    /// The `PATH` the tool lookup reads last (design part 3.6).
    pub(crate) path_var: Option<OsString>,
    /// Limits that replace `Limits::from_settings`, for tests only.
    pub(crate) limits_override: Option<Limits>,
    /// Starts the tools the checks run.
    pub(crate) processes: Arc<dyn ProcessGuard>,
    /// The machine, for the tool lookup and the runs' clock.
    pub(crate) host: Arc<dyn Host>,
    /// The transport the token check asks TMDb over (S53).
    pub(crate) http: Arc<dyn HttpTransport>,
    /// The secrets, for the `tmdb_token` the token check sends.
    pub(crate) secrets: Arc<dyn SecretStore>,
    /// The last scan's MSG:3344 verdict, None before the first scan (design part 9.4).
    pub(crate) java_in_use: Arc<Mutex<Option<bool>>>,
    /// The shared MakeMKV state (S79).
    pub(crate) makemkv: Arc<MakeMkv>,
    /// Stops the check's tool runs: the owner gives each check a token of its own and raises it at a stop or a forced
    /// shutdown (design parts 3.8, 5.3). The drive listing is also bounded by `limits.header` (Ruling W20).
    pub(crate) cancel: CancelToken,
    /// The shares: each root check asks `reach` before its probe (spec 13, Ruling W15), and a retry's re-check
    /// (`recheck`: share_back, space_freed) reads them (review round 1 of pull request 3, R53).
    pub(crate) shares: Arc<dyn ShareConnector>,
    /// The engine's memory of judged tool files, shared with the steps (T35-R20, ruling T35-E11): the self-test's
    /// version runs fill it, and `tool_found` reads it or, in a re-check, runs the version again.
    pub(crate) judged: Arc<JudgedTools>,
    /// Where AwaitingSpace's re-check asks for room, the desk the steps share (design part 9.5, T35-R25).
    pub(crate) room: Arc<dyn RoomDesk>,
    /// Where that re-check writes sentences 18 and 19: a job's `job.log`, or `engine.log` for None (T35-R25).
    pub(crate) room_log: RoomLog,
    /// Agent mode's seam, shared with the steps: the self-test's last four rows look for the menu runtime through it.
    pub(crate) agent: AgentSeam,
}

/// What `with_room` writes through, from a thread that is not the owner's: a line for the job's `job.log`, or for
/// `engine.log` when no job is given. Def: T35-13. Use: T35-13.
pub(crate) type RoomLog = Arc<dyn Fn(Option<&str>, String) + Send + Sync>;

impl CheckEnv {
    /// `find_tool` of `tool` (design part 3.6), when its path is a file: a tool named in the settings but not there
    /// counts as not found (design part 3.7). Def: T26. Use: T26.
    pub(crate) fn locate(&self, tool: Tool, settings: &Settings) -> Option<ToolLocation> {
        let (resources, path_var) = (self.resources.as_deref(), self.path_var.as_deref());
        find_tool(tool, settings, resources, self.host.as_ref(), path_var).filter(|found| found.path.is_file())
    }

    /// Runs `call` with a ToolCtx over the guard and host, the limits, the check's cancel token and no callbacks.
    fn with_ctx<R>(&self, settings: &Settings, call: impl FnOnce(&ToolCtx) -> R) -> R {
        let limits = self.limits_override.unwrap_or_else(|| Limits::from_settings(settings));
        let on_output = |_: OutputStream, _: &str| {};
        let on_progress = |_: f64| {};
        let ctx = ToolCtx {
            guard: self.processes.as_ref(),
            host: self.host.as_ref(),
            limits: &limits,
            cancel: self.cancel.clone(),
            on_output: &on_output,
            on_progress: &on_progress,
        };
        call(&ctx)
    }

    /// `<data>/selftest/<name>`, its folder made.
    fn record_path(&self, name: &str) -> io::Result<PathBuf> {
        let dir = self.data.join(SELFTEST_DIR);
        fs::create_dir_all(&dir)?;
        Ok(dir.join(name))
    }

    /// The MakeMKV check (design part 3.7, S79, S80): while a `makemkvcon` runs (`busy`, or another MakeMKV the
    /// listing finds running) the last check marked busy, with no run; otherwise the drive listing recorded at
    /// `<data>/selftest/drive-list.txt`, its (version, licence code) observed. It is ok when `makemkvcon` is found,
    /// prints a version of at least `makemkv_min_version` and no licence message. The check becomes the last one. A
    /// listing the check's cancel token ended is not observed and does not become the last check. The listing runs
    /// under `limits.header` (Ruling W20): one that limit killed is not ok with `LISTING_PAST_LIMIT`, reports no
    /// version and is not observed; one that printed no line for `limits.no_line` is the same with `LISTING_SILENT`
    /// (T35-E8); one the exit wait killed is not ok with `EXIT_WAIT_PASSED` (M2), with its version reported and
    /// observed (S79). Def: T26. Use: T26.
    pub(crate) fn makemkv_check(&self, settings: &Settings, busy: bool) -> SelfTestCheck {
        let name = Tool::Makemkvcon.as_str();
        if busy {
            return self.makemkv.busy("a makemkvcon runs for a job and no check ran before it");
        }
        let Some(location) = self.locate(Tool::Makemkvcon, settings) else {
            let missing = check(name, false, format!("{name} was not found"));
            self.makemkv.set_last(&missing);
            return missing;
        };
        let debug = settings.keep_tuning_evidence;
        let listed = self.record_path(DRIVE_LIST_FILE).and_then(|out| {
            let listing = self.with_ctx(settings, |ctx| {
                list_drives(ctx, &location.path, debug, "", &out, Some(ctx.limits.header))
            })?;
            if debug {
                let _ = save_debug_log(self.host.as_ref(), listing.run.started_unix, &out);
            }
            Ok(listing)
        });
        let (ok, detail, version) = match listed {
            Err(error) if error.kind() == io::ErrorKind::ResourceBusy => return self.makemkv.busy(&error.to_string()),
            Err(error) => (false, format!("the drive listing could not run: {error}"), None),
            Ok(listing) if listing.run.cancelled => {
                let cancelled = check(name, false, "the drive listing was cancelled".to_string());
                return SelfTestCheck { path: Some(location.path.display().to_string()), ..cancelled };
            }
            // A listing the header limit killed is partial and may have stopped before a licence message (Ruling W20).
            Ok(listing) if listing.kill == Kill::Limit => (false, LISTING_PAST_LIMIT.to_string(), None),
            Ok(listing) if listing.kill == Kill::NoLine => (false, LISTING_SILENT.to_string(), None),
            Ok(listing) => {
                let summary = listing.summary;
                self.makemkv.observe(summary.version.clone(), summary.licence.as_ref().map(|message| message.code));
                let minimum = &settings.makemkv_min_version;
                let (ok, detail) = match (&summary.version, &summary.licence) {
                    // The listing printed its final message, so its summary is whole (M2; as steps.rs reads a job's).
                    _ if listing.kill == Kill::ExitWait => (false, EXIT_WAIT_PASSED.to_string()),
                    (_, Some(message)) => {
                        (false, format!("MakeMKV printed licence message {}: {}", message.code, message.text))
                    }
                    (None, None) => (false, format!("{name} printed no version")),
                    (Some(version), None) if below_minimum(version, minimum) => {
                        (false, format!("{name} is version {version}, below makemkv_min_version {minimum}"))
                    }
                    (Some(version), None) => (true, format!("MakeMKV {version}")),
                };
                (ok, detail, summary.version)
            }
        };
        let found = SelfTestCheck {
            path: Some(location.path.display().to_string()),
            version,
            found: found_text(location.found),
            ..check(name, ok, detail)
        };
        self.makemkv.set_last(&found);
        found
    }

    /// One of the other four tools' checks (S80 as amended by call 9 of pull request 6's notes): its path, the version
    /// `tool_version` reads, recorded at `<data>/selftest/<tool>-version.txt`, and where it was found; ok, the detail
    /// and the version come from `version_check`: a version run that completed is `judged` against `toolver::minimum`
    /// (Ruling T6-R5), so the tool is ok unless its version is below its minimum, and a run that could not be recorded
    /// or started, that the header limit killed or that the check's cancel token ended is not ok, with no version (the
    /// review of pull request #21 (X3)). The java check's detail also says Java use at the last scan, or that no scan
    /// ran yet. Once the check's cancel token is raised, no tool runs. Each run is judged into the engine's memory of
    /// judged tools, on the self-test's thread (T35-R20).
    fn tool_check(&self, settings: &Settings, tool: Tool) -> SelfTestCheck {
        let name = tool.as_str();
        if self.cancel.is_cancelled() {
            return check(name, false, "the self-test was cancelled before this check ran".to_string());
        }
        let mut found = match self.locate(tool, settings) {
            None => check(name, false, format!("{name} was not found")),
            Some(location) => {
                let run = match self.record_path(&format!("{name}-version.txt")) {
                    Ok(out) => self.judged.judge(tool, &location.path, || {
                        self.with_ctx(settings, |ctx| tool_version(ctx, tool, &location.path, &out))
                    }),
                    Err(error) => VersionRun::NotRun(error.to_string()),
                };
                let (ok, detail, version) = version_check(name, run, toolver::minimum(tool));
                SelfTestCheck {
                    path: Some(location.path.display().to_string()),
                    version,
                    found: found_text(location.found),
                    ..check(name, ok, detail)
                }
            }
        };
        if tool == Tool::Java {
            match *lock(&self.java_in_use) {
                Some(java) => found.detail.push_str(&format!("; java in use at the last scan: {java}")),
                None => found.detail.push_str("; no scan yet"),
            }
        }
        found
    }

    /// Every check of spec 13's self-test that needs no disc, in S80's order: the MakeMKV check (`busy` while a
    /// `makemkvcon` runs), mkvmerge, ffprobe, ffmpeg, java, the three roots, `tv_root` (`tv_root_check`, T42-R16), the
    /// TMDb token and the two webhooks (design part 9.4, S53; design part 8.6, Ruling T4-R14), then the four of agent
    /// mode's menu runtime (`menu_checks`, MR3-R21).
    /// `listed` runs once the MakeMKV check has ended, so the owner can free the disc-phase token the check holds
    /// (Ruling R26.c1). The root checks share one `down` map, made here, so a share that did not answer is asked
    /// once in this self-test; nothing is kept across self-tests or shared with jobs and re-checks (review round 1 of
    /// pull request 3, R36). Def: T26. Use: T26.
    pub(crate) fn selftest(&self, settings: &Settings, busy: bool, listed: &dyn Fn()) -> SelfTest {
        let mut checks = vec![self.makemkv_check(settings, busy)];
        listed();
        let tools = [Tool::Mkvmerge, Tool::Ffprobe, Tool::Ffmpeg, Tool::Java];
        checks.extend(tools.map(|tool| self.tool_check(settings, tool)));
        let shares = self.shares.as_ref();
        let mut down = BTreeMap::new();
        checks.push(root_check("staging_root", settings.staging_root.as_deref(), false, shares, &mut down));
        checks.push(root_check("tuning_root", settings.tuning_root.as_deref(), false, shares, &mut down));
        checks.push(root_check("movies_root", settings.movies_root.as_deref(), true, shares, &mut down));
        checks.push(tv_root_check(settings.tv_root.as_deref(), shares, &mut down));
        checks.push(token_check(self.http.as_ref(), self.secrets.get("tmdb_token").as_deref()));
        for name in WEBHOOK_SECRETS {
            checks.push(webhook_check(self.http.as_ref(), name, self.secrets.get(name).as_deref()));
        }
        checks.extend(menu_checks(&self.agent, self.host.as_ref(), settings));
        SelfTest { checks }
    }

    /// AwaitingTool's re-check (Ruling S81): for a disc-phase return (or an extraction), `makemkvcon` and `mkvmerge`
    /// found and `makemkv`'s check showing a usable `makemkvcon` (found, and a version of at least
    /// `makemkv_min_version`, or running for a job) give ToolFound { Makemkvcon }; for a file-phase return, the tools
    /// its steps use found give ToolFound { Mkvmerge }: `mkvmerge`, `ffprobe` and `ffmpeg` for Inspecting (Probe, then
    /// ExtractSubtitleEvidence with step 10's mkvmerge) and Ejected (Inspecting's steps come next), none for Verified
    /// (File runs no tool), and `mkvmerge` for any other (Remux and VerifyFile in Remuxing) (`needed_tools`). A
    /// needed tool below its minimum gives None too (T35-R20): with `job_dir`, a re-check on its own thread, its
    /// version runs again, recorded at `<job_dir>/<tool>-version.txt`, and replaces the memory's entry, and a run the
    /// check's cancel token ended gives None; without, on the owner thread after a self-test, the memory alone is
    /// read, so no tool runs there and a file not judged since it changed holds nothing. `makemkv` runs only once
    /// every needed tool is found and none is below its minimum.
    /// Def: T26, T35-12. Use: T26, T35-12.
    pub(crate) fn tool_found(
        &self,
        settings: &Settings,
        return_to: &State,
        job_dir: Option<&Path>,
        makemkv: impl FnOnce() -> SelfTestCheck,
    ) -> Option<Event> {
        let disc = return_to.is_disc_phase() || matches!(return_to, State::Extracting);
        for &tool in needed_tools(return_to) {
            let location = self.locate(tool, settings)?;
            let holds = match job_dir {
                Some(job_dir) => self.holds_again(settings, tool, &location.path, job_dir),
                None => self.judged.remembered(&location.path).flatten().is_some(),
            };
            if holds {
                return None;
            }
        }
        if !disc {
            return Some(Event::ToolFound { tool: Tool::Mkvmerge });
        }
        let check = makemkv();
        let minimum = &settings.makemkv_min_version;
        let version_ok = check.version.as_deref().is_some_and(|version| !below_minimum(version, minimum));
        (check.found.is_some() && (check.busy || version_ok)).then_some(Event::ToolFound { tool: Tool::Makemkvcon })
    }

    /// Whether `tool`'s file at `path` still holds the job, its version run again in a re-check, recorded at
    /// `<job_dir>/<tool>-version.txt` and judged into the memory (T35-R20): true when it is below its minimum, or when
    /// the check's cancel token ended the run, so a stopped check returns no job. A tool with no minimum does not run.
    fn holds_again(&self, settings: &Settings, tool: Tool, path: &Path, job_dir: &Path) -> bool {
        if toolver::minimum(tool).is_none() {
            return false;
        }
        let out = job_dir.join(format!("{}-version.txt", tool.as_str()));
        let run = self.judged.judge(tool, path, || self.with_ctx(settings, |ctx| tool_version(ctx, tool, path, &out)));
        run == VersionRun::Cancelled || below_its_minimum(tool, &run).is_some()
    }

    /// What a `retry` in a waiting state re-checks (Ruling S81), as the event its cleared condition gives, or None:
    /// AwaitingShare reaches the roots the return uses (ShareBack); AwaitingSpace runs the CheckSpace computation
    /// (SpaceFreed); AwaitingMakeMkv runs a fresh MakeMKV check, whose observed change the owner delivers (None here);
    /// AwaitingTool runs `tool_found` with a fresh MakeMKV check. `busy` says a `makemkvcon` runs for a job. The shares
    /// are the environment's own (review round 1 of pull request 3, R53). Def: T26. Use: T26.
    pub(crate) fn recheck(&self, job: &RecheckJob, busy: bool, promises: &Mutex<Promises>) -> Option<Event> {
        let settings = &job.settings;
        let shares = self.shares.as_ref();
        match &job.record.state {
            State::AwaitingShare { .. } => share_back(&job.record, settings, shares),
            State::AwaitingSpace { return_to } => {
                let cancelled = || self.cancel.is_cancelled();
                space_freed(job, return_to, shares, promises, self.room.as_ref(), self.room_log.as_ref(), &cancelled)
            }
            State::AwaitingMakeMkv { .. } => {
                self.makemkv_check(settings, busy);
                None
            }
            State::AwaitingTool { return_to } => {
                self.tool_found(settings, return_to, Some(&job.job_dir), || self.makemkv_check(settings, busy))
            }
            _ => None,
        }
    }
}

/// The tools a job returning to `return_to` from AwaitingTool needs, those its steps use (Ruling S81, T35-R20): a
/// disc-phase return (RunScan, RipTitle, VerifyFile in Ripping) and an extraction need `makemkvcon` and `mkvmerge`;
/// Inspecting (Probe, ExtractSubtitleEvidence) and Ejected, whose next steps are Inspecting's, need `mkvmerge`,
/// `ffprobe` and `ffmpeg`; Verified (File) needs none; any other file-phase return (Remux and VerifyFile in Remuxing,
/// and Decided, which goes on to Remuxing) needs `mkvmerge`.
fn needed_tools(return_to: &State) -> &'static [Tool] {
    match return_to {
        _ if return_to.is_disc_phase() => &[Tool::Makemkvcon, Tool::Mkvmerge],
        State::Extracting => &[Tool::Makemkvcon, Tool::Mkvmerge],
        State::Inspecting | State::Ejected { .. } => &[Tool::Mkvmerge, Tool::Ffprobe, Tool::Ffmpeg],
        State::Verified => &[],
        _ => &[Tool::Mkvmerge],
    }
}

/// The library root of a job's plan kind, `movies_root` without a plan.
fn library_root<'a>(record: &JobRecord, settings: &'a Settings) -> Option<&'a str> {
    match record.plan.as_ref().map(|plan| plan.kind) {
        Some(Kind::Tv) => settings.tv_root.as_deref(),
        _ => settings.movies_root.as_deref(),
    }
}

/// AwaitingShare's re-check (Ruling S81, amended by Ruling W21): ShareBack when each root the return state uses
/// answers `reach` and then `free_bytes`, and `staging_root` passes `make_root`, which makes a missing last folder as
/// CheckSpace would next (Ruling W15 as amended; review round 1 of pull request 3, R26), so a share whose free space
/// cannot be read, or a staging root that is not a folder or cannot be made, keeps the job waiting instead of cycling
/// through ShareBack (engine.md:589). `make_root` runs only once every root answered. A Planned return's CheckSpace
/// reads staging and the plan kind's library root, so it waits on both (review round 1, V15: a library that does not
/// answer no longer sends the job back to a CheckSpace that feeds ShareLost again); any other disc-phase return, a
/// rip or a copy, uses staging alone (the final review's Minor 5), and so do an extraction and the CheckSpace before a
/// copy, which read staging alone (T36-R14, T36-R23); any other file-phase return uses staging and the plan kind's
/// library root. Changed: phase 3 pull request 6, Task 11 (Extracting, Planned in copy mode).
fn share_back(record: &JobRecord, settings: &Settings, shares: &dyn ShareConnector) -> Option<Event> {
    let staging = settings.staging_root.as_deref()?;
    let staging_only = matches!(
        &record.state,
        State::AwaitingShare { return_to } if match &**return_to {
            State::Planned { mode } => *mode == Mode::Copy,
            State::Extracting => true,
            other => other.is_disc_phase(),
        }
    );
    let library = if staging_only { None } else { library_root(record, settings) };
    let mut roots = std::iter::once(staging).chain(library);
    let answer = roots.all(|root| shares.reach(root) == Reach::Reachable && shares.free_bytes(root).is_ok());
    (answer && make_root(staging).is_ok()).then_some(Event::ShareBack)
}

/// AwaitingSpace's re-check (Ruling S81): the CheckSpace computation of the return, `rip_check` before a rip,
/// `planned_check` before a copy, a return to Planned in copy mode or to Copying (staging alone, for the disc's size
/// plus 2 percent, T36-R14, as the CheckSpace before the copy checks it), `extract_check` before an extraction
/// (staging alone, for the wanted titles, T36-R14) and `staged_remux_check` of the
/// staged files' sizes before a remux (the plan's estimate when they cannot be read; review round 1, V3), giving
/// SpaceFreed where it gives SpaceOk. The computation runs through `with_room`, so while it is
/// short on the staging volume the rips of filed jobs go first, oldest filing first, and `log` writes sentences 18 and
/// 19 (design parts 9.4, 9.5; T35-R25); `cancelled`, the check's cancel token, is read before each ask (ruling
/// T35-E26). Its event is not fed, so a condition not cleared feeds nothing, ShareLost
/// included. It takes no lock of its own: the job folder and staging are read first, and each check reads the shares
/// before it locks the `Promises` (engine.md:584).
fn space_freed(
    job: &RecheckJob,
    return_to: &State,
    shares: &dyn ShareConnector,
    promises: &Mutex<Promises>,
    room: &dyn RoomDesk,
    log: &dyn Fn(Option<&str>, String),
    cancelled: &dyn Fn() -> bool,
) -> Option<Event> {
    let (record, settings) = (&job.record, &job.settings);
    let plan = record.plan.as_ref()?;
    let staging = settings.staging_root.as_deref()?;
    let library = library_root(record, settings);
    let staging_volume = volume_of(shares, staging);
    let checked = if return_to.is_disc_phase() {
        let meta = fs::read(job.job_dir.join("meta.json")).ok();
        let meta = meta.and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        let disc_size = meta.and_then(|meta| meta["total_bytes"].as_u64()).unwrap_or(0);
        let copying = matches!(return_to, State::Planned { mode: Mode::Copy } | State::Copying);
        let mut check = || {
            if copying {
                // Task 7's check: staging reached, then the disc's size plus 2 percent there; the library is not read.
                if let Reach::Unreachable(why) = shares.reach(staging) {
                    return SpaceCheck::lost(unreachable(staging, &why));
                }
                return planned_check(plan, disc_size, staging, None, shares, promises, &record.id);
            }
            let (rip, remux) = (rip_promise(plan, disc_size), planned_remux_promise(plan));
            rip_check(rip, remux, staging, library, shares, promises, &record.id)
        };
        with_room(room, &record.id, &staging_volume, &mut check, log, cancelled)
    } else if *return_to == State::Extracting {
        let mut check = || extract_check(plan, staging, shares, promises, &record.id);
        with_room(room, &record.id, &staging_volume, &mut check, log, cancelled)
    } else {
        let library = library?;
        let mut check = || {
            let staged = staged_bytes(staging, &record.id, plan, &record.titles);
            staged_remux_check(staged, plan, staging, library, shares, promises, &record.id)
        };
        with_room(room, &record.id, &staging_volume, &mut check, log, cancelled)
    };
    (checked.event == Event::SpaceOk).then_some(Event::SpaceFreed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_clients::RecordedTransport;
    use lazymkv_core::settings::AgentCommandSetting;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_platform::fakes::{FakeHost, FakeShares};
    use lazymkv_platform::{GuardedChild, Spawn};
    use lazymkv_tools::menu_run::places::real_path;
    use lazymkv_tools::menu_run::runtime::{sha256_hex, RUNTIME_FORM, RUNTIME_FORM_V2};
    use std::sync::atomic::AtomicUsize;

    use crate::menu_map::AgentSeam;
    use crate::menu_runtime::testparts::{bare_seam, java, registry_of, release, Access, X64};

    const HOOK: &str = "http://ha.local:8123/api/webhook/hook-sentinel-7f3a";

    fn webhook_ok(name: &str, detail: &str, ok: bool) -> SelfTestCheck {
        SelfTestCheck { name: name.to_string(), ok, detail: detail.to_string(), path: None, version: None, found: None, busy: false }
    }

    #[test]
    fn the_webhook_check_connects_to_host_and_port_and_posts_nothing() {
        let http = RecordedTransport::new();
        http.connect_answer("ha.local", 8123, Ok(()));
        let check = webhook_check(&http, "ha_webhook_url", Some(HOOK));
        assert_eq!(check, webhook_ok("ha_webhook_url", "ha.local:8123 accepted a connection", true));
        assert_eq!(http.connects(), [("ha.local".to_string(), 8123)]);
        assert!(http.posts().is_empty());
        assert!(http.requests().is_empty());
    }

    #[test]
    fn an_unset_webhook_passes_and_says_its_notifications_are_skipped() {
        let http = RecordedTransport::new();
        assert_eq!(webhook_check(&http, "webhook_url", None), webhook_ok("webhook_url", WEBHOOK_NOT_SET, true));
        assert_eq!(WEBHOOK_NOT_SET, "not set; its notifications are skipped");
        assert!(http.connects().is_empty());
    }

    /// Review Focus 3.
    #[test]
    fn the_webhook_check_shows_only_host_and_port() {
        let http = RecordedTransport::new();
        http.connect_answer("ha.local", 8123, Ok(()));
        http.connect_answer("hooks.example.org", 443, Ok(()));
        http.connect_answer("::1", 8123, Ok(()));
        let full = "http://user-sentinel-7c1e:pass-sentinel-4b9d@ha.local:8123/api/webhook/hook-sentinel-7f3a?x=1#f";
        let check = webhook_check(&http, "ha_webhook_url", Some(full));
        assert_eq!(check, webhook_ok("ha_webhook_url", "ha.local:8123 accepted a connection", true));
        let text = serde_json::to_string(&check).unwrap();
        // Named `needle`, not `secret`: CodeQL reads a `secret` variable in a panic message as cleartext logging.
        for needle in ["user-sentinel-7c1e", "pass-sentinel-4b9d", "hook-sentinel-7f3a", "x=1", "/api/webhook", "#f"] {
            assert!(!text.contains(needle), "{needle} reached the check: {text}");
        }
        assert_eq!(webhook_check(&http, "webhook_url", Some("https://hooks.example.org/x")).detail,
                   "hooks.example.org:443 accepted a connection");
        assert_eq!(webhook_check(&http, "webhook_url", Some("http://[::1]:8123/")).detail, "[::1]:8123 accepted a connection");
        assert_eq!(http.connects(), [
            ("ha.local".to_string(), 8123), ("hooks.example.org".to_string(), 443), ("::1".to_string(), 8123),
        ]);
    }

    #[test]
    fn an_unreachable_webhook_fails_with_its_host_and_port() {
        let http = RecordedTransport::new();
        http.connect_answer("ha.local", 8123, Err(TransportError::Unreachable("the connection was refused".to_string())));
        let refused = webhook_check(&http, "ha_webhook_url", Some(HOOK));
        assert_eq!(refused, webhook_ok("ha_webhook_url", "ha.local:8123 could not be reached: the connection was refused", false));
        let slow = RecordedTransport::new();
        slow.connect_answer("ha.local", 8123, Err(TransportError::Timeout));
        assert_eq!(webhook_check(&slow, "ha_webhook_url", Some(HOOK)).detail,
                   "ha.local:8123 could not be reached: no answer came in time");
        // Task 6: an unrecorded connect names only host and port, so the URL's path cannot reach the detail.
        let unrecorded = webhook_check(&RecordedTransport::new(), "ha_webhook_url", Some(HOOK));
        assert_eq!(unrecorded.detail, "ha.local:8123 could not be reached: no answer is recorded for ha.local:8123");
        assert!(!unrecorded.ok);
    }

    #[test]
    fn a_webhook_value_that_is_not_a_url_fails_without_echoing_it_or_connecting() {
        let http = RecordedTransport::new();
        for value in ["ftp://hook-sentinel-1c4b/x", "hook-sentinel-1c4b", "http:///hook-sentinel-1c4b", "http://h:0/hook-sentinel-1c4b"] {
            let check = webhook_check(&http, "webhook_url", Some(value));
            assert_eq!(check, webhook_ok("webhook_url", NOT_A_WEBHOOK_URL, false), "{value}");
        }
        assert_eq!(NOT_A_WEBHOOK_URL, "the value is not an http or https URL");
        assert!(http.connects().is_empty());
    }

    /// T42-R16: `tv_root` is the ninth check, after `movies_root`; agent mode's four stand last.
    #[test]
    fn a_start_lists_the_sixteen_checks_as_not_checked() {
        let first = first_selftest(not_checked("makemkvcon"));
        let names: Vec<&str> = first.checks.iter().map(|check| check.name.as_str()).collect();
        assert_eq!(names, ["makemkvcon", "mkvmerge", "ffprobe", "ffmpeg", "java", "staging_root", "tuning_root",
                           "movies_root", "tv_root", "tmdb_token", "ha_webhook_url", "webhook_url", "menu_runtime",
                           "menu_launcher", "menu_access", "menu_java"]);
        for check in &first.checks[1..] {
            assert_eq!((check.ok, check.detail.as_str()), (false, "not checked since the engine started"), "{}", check.name);
        }
    }

    /// T42-R16: an unset `tv_root` passes with sentence 7, as an unset webhook passes.
    #[test]
    fn an_unset_tv_root_passes_and_says_so() {
        let check = tv_root_check(None, &FakeShares::new(), &mut BTreeMap::new());
        assert_eq!(check, super::check("tv_root", true, TV_ROOT_NOT_SET.to_string()));
        assert_eq!(TV_ROOT_NOT_SET, "tv_root is not set; a TV disc is held until it is");
    }

    /// T42-R16, sentence 6: a set `tv_root` is probed as `movies_root` is, inside its `.lazymkv-partial`, which is
    /// left empty and is the only thing made.
    #[test]
    fn a_set_tv_root_is_probed_inside_lazymkv_partial() {
        let s = Scratch::new("probe-tv");
        let root = s.0.to_str().unwrap();
        let check = tv_root_check(Some(root), &FakeShares::new(), &mut BTreeMap::new());
        let partial = s.0.join(".lazymkv-partial");
        assert_eq!(check.name, "tv_root");
        assert!(check.ok, "{}", check.detail);
        assert_eq!(check.detail, format!("{} takes a write, a rename and a delete", partial.display()));
        assert_eq!(check.path.as_deref(), Some(root));
        assert!(partial.is_dir());
        assert_eq!(std::fs::read_dir(&partial).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&s.0).unwrap().count(), 1);
    }

    /// A job waiting in AwaitingShare to return to `return_to`, with no plan (Ruling S81).
    fn waiting_for_share(return_to: State) -> JobRecord {
        JobRecord {
            format: lazymkv_core::record::JOB_FORMAT.to_string(), id: "abc-1".to_string(),
            fingerprint: "ABC".to_string(), disc_id: None, drive: "tok0".to_string(), created_unix: 1, updated_unix: 1,
            state: State::AwaitingShare { return_to: Box::new(return_to) }, message: None, rip_again: false,
            profile: "job.mmcp.xml".to_string(), plan: None, titles: vec![], filed_unix: None, collisions: vec![],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
        }
    }

    #[test]
    fn a_library_root_is_probed_inside_lazymkv_partial_and_left_clean() {
        let s = Scratch::new("probe");
        let root = Some(s.0.to_str().unwrap());
        let check = root_check("movies_root", root, true, &FakeShares::new(), &mut BTreeMap::new());
        assert!(check.ok, "{}", check.detail);
        assert_eq!(check.name, "movies_root");
        let partial = s.0.join(".lazymkv-partial");
        assert!(partial.is_dir());
        assert_eq!(std::fs::read_dir(&partial).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&s.0).unwrap().count(), 1);
    }

    /// A library root that is not a folder (mistyped, or not mounted) fails its check, and the check creates nothing
    /// (ruling at the final review).
    #[test]
    fn a_missing_library_root_fails_its_check_and_is_not_created() {
        let s = Scratch::new("probe-missing");
        let missing = s.0.join("Moives");
        let root = Some(missing.to_str().unwrap());
        let check = root_check("movies_root", root, true, &FakeShares::new(), &mut BTreeMap::new());
        assert!(!check.ok);
        assert_eq!(check.detail, format!("{} is not a folder", missing.display()));
        assert_eq!(check.path.as_deref(), missing.to_str());
        assert!(!missing.exists());
    }

    #[test]
    fn an_unset_root_fails_its_check() {
        assert!(!root_check("tuning_root", None, false, &FakeShares::new(), &mut BTreeMap::new()).ok);
    }

    /// Review round 1 of pull request 3 (R36): within one self-test, a root on a volume whose share did not answer
    /// takes that answer without asking again, and nothing is made for it.
    #[test]
    fn a_share_that_does_not_answer_is_asked_once_per_selftest() {
        let s = Scratch::new("down-once");
        let (staging, tuning) = (s.0.join("staging"), s.0.join("tuning"));
        let (staging, tuning) = (staging.to_str().unwrap(), tuning.to_str().unwrap());
        let shares = FakeShares::new();
        shares.same_volume(staging, tuning);
        shares.set_reach(staging, Reach::Unreachable("share down".to_string()));
        let mut down = BTreeMap::new();
        assert!(!root_check("staging_root", Some(staging), false, &shares, &mut down).ok);
        let check = root_check("tuning_root", Some(tuning), false, &shares, &mut down);
        assert!(!check.ok);
        assert_eq!(check.detail, format!("{tuning} is unreachable: share down"));
        assert_eq!(shares.reaches(tuning), 0);
        assert!(!Path::new(tuning).exists());
    }

    /// Review round 1 of pull request 3 (R36): a volume that answered is asked again for each root, so a share that
    /// drops between two checks is still seen.
    #[test]
    fn a_share_that_answers_is_asked_again_for_each_root() {
        let s = Scratch::new("answered-again");
        let (staging, tuning) = (s.0.join("staging"), s.0.join("tuning"));
        let (staging, tuning) = (staging.to_str().unwrap(), tuning.to_str().unwrap());
        let shares = FakeShares::new();
        shares.same_volume(staging, tuning);
        shares.set_reach(tuning, Reach::Unreachable("dropped".to_string()));
        let mut down = BTreeMap::new();
        let first = root_check("staging_root", Some(staging), false, &shares, &mut down);
        assert!(first.ok, "{}", first.detail);
        let check = root_check("tuning_root", Some(tuning), false, &shares, &mut down);
        assert!(!check.ok);
        assert_eq!(check.detail, format!("{tuning} is unreachable: dropped"));
    }

    /// Review round 1 of pull request 3 (R36): a root on another volume is still asked after one did not answer.
    #[test]
    fn another_volume_is_still_asked_after_one_did_not_answer() {
        let s = Scratch::new("other-volume");
        let staging = s.0.join("staging");
        let staging = staging.to_str().unwrap();
        let movies = s.0.join("movies");
        fs::create_dir(&movies).unwrap();
        let movies = movies.to_str().unwrap();
        let shares = FakeShares::new();
        shares.set_reach(staging, Reach::Unreachable("share down".to_string()));
        let mut down = BTreeMap::new();
        assert!(!root_check("staging_root", Some(staging), false, &shares, &mut down).ok);
        let check = root_check("movies_root", Some(movies), true, &shares, &mut down);
        assert!(check.ok, "{}", check.detail);
        assert_eq!(shares.reaches(movies), 1);
    }

    #[test]
    fn the_token_check_is_get_3_authentication() {
        let http = RecordedTransport::new();
        http.answer(&lazymkv_clients::authentication_url(), 200, b"{\"success\":true}");
        let check = token_check(&http, Some("test-token"));
        assert!(check.ok);
        let (url, headers) = http.requests().pop().unwrap();
        assert_eq!(url, "https://api.themoviedb.org/3/authentication");
        assert!(headers.contains(&("Authorization".to_string(), "Bearer test-token".to_string())));
        let refused = RecordedTransport::new();
        refused.answer(&lazymkv_clients::authentication_url(), 401, b"");
        let check = token_check(&refused, Some("test-token"));
        assert!(!check.ok && check.detail.contains("401"));
        assert!(!token_check(&RecordedTransport::new(), None).ok);
    }

    #[test]
    fn a_found_tool_is_judged_against_its_minimum() {
        let judged = |v: Option<&str>, m: Option<&str>| judged("ffmpeg", v, m);
        assert_eq!(judged(Some("9.0.2"), Some("7.0")), (true, "ffmpeg 9.0.2".to_string()));
        assert_eq!(judged(Some("6.1.1-3ubuntu5"), Some("7.0")),
                   (false, "ffmpeg is version 6.1.1-3ubuntu5, below the minimum 7.0".to_string()));
        assert_eq!(judged(Some("N-121000-g5d8a9d5e3b"), Some("7.0")),
                   (true, "ffmpeg N-121000-g5d8a9d5e3b; the version could not be judged against the minimum 7.0"
                       .to_string()));
        assert_eq!(judged(None, Some("7.0")),
                   (true, "ffmpeg printed no version; it could not be judged against the minimum 7.0".to_string()));
        assert_eq!(judged(Some("21.0.2"), None), (true, "ffmpeg 21.0.2".to_string()));
        assert_eq!(judged(None, None), (true, "ffmpeg printed no version".to_string()));
    }

    /// The review of pull request #21 (X3): a version run that completed is judged as before, whatever its exit code,
    /// and keeps its version; one that could not run, that the header limit killed or that was cancelled fails the
    /// check with no version.
    #[test]
    fn a_version_run_that_did_not_complete_fails_the_check() {
        let text =
            |ok: bool, detail: &str, version: Option<&str>| (ok, detail.to_string(), version.map(str::to_string));
        let minimum = Some("7.0");
        assert_eq!(version_check("ffmpeg", VersionRun::Completed(Some("7.1".to_string())), minimum),
                   text(true, "ffmpeg 7.1", Some("7.1")));
        assert_eq!(version_check("ffmpeg", VersionRun::Completed(Some("6.1.1".to_string())), minimum),
                   text(false, "ffmpeg is version 6.1.1, below the minimum 7.0", Some("6.1.1")));
        assert_eq!(version_check("ffmpeg", VersionRun::Completed(None), minimum),
                   text(true, "ffmpeg printed no version; it could not be judged against the minimum 7.0", None));
        assert_eq!(version_check("java", VersionRun::Completed(None), None),
                   text(true, "java printed no version", None));
        assert_eq!(version_check("ffmpeg", VersionRun::NotRun("access is denied".to_string()), minimum),
                   text(false, "ffmpeg could not run: access is denied", None));
        assert_eq!(version_check("mkvmerge", VersionRun::PastLimit, Some("65.0")),
                   text(false, "mkvmerge did not finish its version run within the header limit and was killed", None));
        assert_eq!(version_check("java", VersionRun::Cancelled, None),
                   text(false, "the version run was cancelled", None));
    }

    /// The review of pull request #21 (X3): a program that cannot start gives `VersionRun::NotRun`, not a completed run
    /// that printed no version.
    #[test]
    fn a_program_that_cannot_start_is_a_version_run_that_did_not_run() {
        use std::time::Duration;
        let s = Scratch::new("version-not-run");
        let host = lazymkv_platform::fakes::FakeHost::new("2026-10-23", 1_792_800_000);
        let guard = lazymkv_platform::native_guard();
        let second = Duration::from_secs(1);
        let limits = Limits { header: second * 10, scan: second, exit_wait: second, after_kill: Duration::ZERO,
            stall: second, no_line: second, read_error_rate: 20 };
        let on_output = |_: OutputStream, _: &str| {};
        let on_progress = |_: f64| {};
        let ctx = ToolCtx {
            guard: guard.as_ref(),
            host: &host,
            limits: &limits,
            cancel: CancelToken::default(),
            on_output: &on_output,
            on_progress: &on_progress,
        };
        let out = s.0.join("selftest").join("ffmpeg-version.txt");
        let run = tool_version(&ctx, Tool::Ffmpeg, &s.0.join("no-such-tool"), &out);
        assert!(matches!(run, VersionRun::NotRun(_)), "{run:?}");
    }

    #[test]
    fn version_lines_are_read_per_tool() {
        use lazymkv_core::job::Tool;
        assert_eq!(version_in(Tool::Mkvmerge, "mkvmerge v88.0 ('Synthetic') 64-bit\n", "").as_deref(), Some("88.0"));
        assert_eq!(version_in(Tool::Ffprobe, "ffprobe version 7.1 Copyright\n", "").as_deref(), Some("7.1"));
        assert_eq!(version_in(Tool::Ffmpeg, "ffmpeg version 7.1 Copyright\n", "").as_deref(), Some("7.1"));
        assert_eq!(version_in(Tool::Java, "", "openjdk version \"21.0.2\" 2024-01-16\n").as_deref(), Some("21.0.2"));
        assert_eq!(version_in(Tool::Mkvmerge, "something else\n", ""), None);
    }

    #[test]
    fn the_recorded_check_survives_a_reopen() {
        let s = Scratch::new("makemkv-check");
        let mut state = MakeMkvState::open(&s.0);
        assert!(!state.observe(Some("2.0.0".to_string()), None));
        let reopened = MakeMkvState::open(&s.0);
        assert_eq!(reopened.recorded, Some((Some("2.0.0".to_string()), None)));
        assert!(s.0.join("selftest/makemkv-check.json").is_file());
    }

    #[test]
    fn a_share_recheck_reaches_the_roots_its_return_uses() {
        use lazymkv_core::job::State;
        use lazymkv_platform::fakes::FakeShares;
        // A real folder: the re-check makes the staging root (review round 1 of pull request 3, R26).
        let s = Scratch::new("recheck-roots");
        let settings = Settings {
            staging_root: Some(s.0.to_str().unwrap().to_string()),
            movies_root: Some("/movies".to_string()),
            ..Settings::default()
        };
        let shares = FakeShares::new();
        shares.set_reach("/movies", Reach::Unreachable("cable out".to_string()));
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
        assert_eq!(share_back(&waiting_for_share(State::Remuxing), &settings, &shares), None);
        // Review round 1, V15: a Planned return's CheckSpace reads the library root too.
        let planned = || waiting_for_share(State::Planned { mode: lazymkv_core::plan::Mode::Direct });
        assert_eq!(share_back(&planned(), &settings, &shares), None);
        shares.set_reach("/movies", Reach::Reachable);
        assert_eq!(share_back(&waiting_for_share(State::Remuxing), &settings, &shares), Some(Event::ShareBack));
        assert_eq!(share_back(&planned(), &settings, &shares), Some(Event::ShareBack));
    }

    /// T36-R14, T36-R23: a copy, the CheckSpace before it and an extraction read staging alone, so a job waiting for
    /// the share to return to Copying, to Extracting or to Planned in copy mode is checked on staging alone, and a
    /// library that does not answer keeps none of them waiting. A Direct plan's return still waits for the library.
    #[test]
    fn a_share_recheck_of_a_copy_or_an_extraction_reaches_staging_alone() {
        use lazymkv_core::job::State;
        use lazymkv_core::plan::Mode;
        let s = Scratch::new("recheck-copy");
        let settings = Settings {
            staging_root: Some(s.0.to_str().unwrap().to_string()),
            movies_root: Some("/movies".to_string()),
            ..Settings::default()
        };
        let shares = FakeShares::new();
        shares.set_reach("/movies", Reach::Unreachable("cable out".to_string()));
        for state in [State::Copying, State::Extracting, State::Planned { mode: Mode::Copy }] {
            let name = state.as_str();
            assert_eq!(share_back(&waiting_for_share(state), &settings, &shares), Some(Event::ShareBack), "{name}");
        }
        assert_eq!(shares.reaches("/movies"), 0, "the library was asked");
        assert_eq!(share_back(&waiting_for_share(State::Planned { mode: Mode::Direct }), &settings, &shares), None);
    }

    /// A job `abc-1` in AwaitingSpace returning to `return_to`, with movie-direct-copy-plan's plan made with
    /// `direct_candidates_max` 0 (copy mode), in `job_dir` with a meta.json of 1,000,000 bytes.
    fn waiting_for_space_in_copy_mode(return_to: State, job_dir: &Path, settings: &Settings) -> RecheckJob {
        use lazymkv_core::disc::disc;
        use lazymkv_core::lookup::LookupInputs;
        use lazymkv_core::plan::movie::LibraryFacts;
        use lazymkv_core::plan::{plan as make_plan, Mode, PlanInputs};
        use lazymkv_core::robot::parse;
        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy-plan/scan.txt");
        let typed = disc(&parse(&fs::read_to_string(scan).unwrap())).unwrap();
        let planning = Settings { direct_candidates_max: 0, ..settings.clone() };
        let plan = make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("ABC"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &planning,
        })
        .unwrap();
        assert_eq!(plan.mode, Mode::Copy);
        fs::write(job_dir.join("meta.json"), r#"{"total_bytes": 1000000}"#).unwrap();
        let mut record = waiting_for_share(return_to.clone());
        record.state = State::AwaitingSpace { return_to: Box::new(return_to) };
        record.plan = Some(plan);
        RecheckJob { record, settings: settings.clone(), job_dir: job_dir.to_path_buf() }
    }

    /// T36-R14, T36-R23: a job waiting for space to return to Planned in copy mode, or to Copying, is checked as the
    /// CheckSpace before the copy checks it (Task 7): staging alone, for the disc's size plus 2 percent, promised as
    /// Rip. A library with no room keeps it waiting no longer, and nothing is promised on the library.
    #[test]
    fn a_space_recheck_before_a_copy_runs_the_copys_check() {
        use crate::room::NoRoom;
        use crate::space::{Promises, PromisedStep};
        use lazymkv_core::job::State;
        use lazymkv_core::plan::{staging_bytes_needed, Mode};
        let s = Scratch::new("recheck-copy-space");
        let settings = Settings {
            staging_root: Some("/s".to_string()),
            movies_root: Some("/m".to_string()),
            ..Settings::default()
        };
        let shares = FakeShares::new();
        shares.set_free("/m", 0);
        for return_to in [State::Planned { mode: Mode::Copy }, State::Copying] {
            let name = return_to.as_str();
            let job = waiting_for_space_in_copy_mode(return_to.clone(), &s.0, &settings);
            let needed = staging_bytes_needed(job.record.plan.as_ref().unwrap(), 1_000_000);
            shares.set_free("/s", needed - 1);
            let promises = Mutex::new(Promises::default());
            let freed = |promises: &Mutex<Promises>| {
                space_freed(&job, &return_to, &shares, promises, &NoRoom, &|_, _| {}, &|| false)
            };
            assert_eq!(freed(&promises), None, "{name}: staging is short");
            shares.set_free("/s", needed);
            assert_eq!(freed(&promises), Some(Event::SpaceFreed), "{name}");
            let promised = promises.lock().unwrap();
            assert_eq!(promised.promised(&volume_of(&shares, "/s"), "other-1"), needed, "{name}");
            assert_eq!(promised.promised(&volume_of(&shares, "/m"), "other-1"), 0, "{name}");
            drop(promised);
            promises.lock().unwrap().release("abc-1", PromisedStep::Rip);
        }
        assert_eq!(shares.free_reads("/m"), 0, "the library was read");
    }

    /// Ruling W21 (S81 amended): AwaitingShare's re-check also reads free space, and an error there keeps the job
    /// waiting.
    #[test]
    fn a_share_recheck_waits_while_the_free_space_cannot_be_read() {
        use lazymkv_core::job::State;
        use lazymkv_platform::fakes::FakeShares;
        // A real folder: the re-check makes the staging root (review round 1 of pull request 3, R26).
        let s = Scratch::new("recheck-free");
        let staging = s.0.to_str().unwrap().to_string();
        let settings = Settings { staging_root: Some(staging.clone()), ..Settings::default() };
        let shares = FakeShares::new();
        shares.set_free_error(&staging, "access is denied");
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), None);
        shares.set_free(&staging, 1);
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
    }

    /// engine.md:589, Ruling W21: a staging root `make_root` could not make keeps the job waiting; once its parent
    /// exists, the re-check makes it as CheckSpace would next (review round 1 of pull request 3, R26).
    #[test]
    fn a_share_recheck_waits_while_the_staging_root_cannot_be_made() {
        use lazymkv_core::job::State;
        use lazymkv_platform::fakes::FakeShares;
        let s = Scratch::new("recheck-root");
        let engine = s.0.join("absent").join("engine");
        let settings = Settings { staging_root: Some(engine.to_str().unwrap().to_string()), ..Settings::default() };
        let shares = FakeShares::new();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), None);
        std::fs::create_dir(s.0.join("absent")).unwrap();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
        assert!(engine.is_dir(), "the re-check did not make the root");
    }

    /// Review round 1 of pull request 3 (R26): a staging root whose parent is a folder but which cannot be created
    /// keeps the job waiting, and the re-check makes it once it can. Unix only (mode 0o555 on the parent); skipped as
    /// root, which the mode does not stop, with a `skipped:` line written past the test capture (a direct stderr write,
    /// not `eprintln!`, which the harness captures; the round's final review, W16). Not on Windows: a deny entry on the
    /// parent is not reliable against the elevated runners.
    #[cfg(unix)]
    #[test]
    fn a_share_recheck_waits_while_the_staging_root_cannot_be_created() {
        use lazymkv_core::job::State;
        use std::os::unix::fs::PermissionsExt;
        /// Restores the parent's mode when the test ends, so the scratch folder can be removed.
        struct RestoreMode(PathBuf);
        impl Drop for RestoreMode {
            fn drop(&mut self) {
                let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
            }
        }
        let s = Scratch::new("recheck-root-mode");
        let parent = s.0.join("parent");
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o555)).unwrap();
        let restore = RestoreMode(parent.clone());
        let probe = parent.join("probe");
        if fs::create_dir(&probe).is_ok() {
            let _ = fs::remove_dir(&probe);
            // Root writes through mode 0o555: say so past the test capture, so a pass without R26 checked is visible.
            let line = "skipped: the process writes through mode 0o555 (root), so \
                        a_share_recheck_waits_while_the_staging_root_cannot_be_created did not run\n";
            let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
            return;
        }
        let engine = parent.join("engine");
        let settings = Settings { staging_root: Some(engine.to_str().unwrap().to_string()), ..Settings::default() };
        let shares = FakeShares::new();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), None);
        assert!(!engine.exists());
        drop(restore);
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
        assert!(engine.is_dir());
    }

    /// Review round 1 of pull request 3 (V11): a staging root that exists and is not a folder keeps the job waiting.
    #[test]
    fn a_share_recheck_waits_while_the_staging_root_is_a_file() {
        use lazymkv_core::job::State;
        use lazymkv_core::testsupport::ScratchExt;
        let s = Scratch::new("recheck-root-file");
        let engine = s.write_path("engine", "x");
        let settings = Settings { staging_root: Some(engine.to_str().unwrap().to_string()), ..Settings::default() };
        let shares = FakeShares::new();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), None);
        std::fs::remove_file(&engine).unwrap();
        assert_eq!(share_back(&waiting_for_share(State::Ripping), &settings, &shares), Some(Event::ShareBack));
        assert!(engine.is_dir(), "the re-check did not make the root (R26)");
    }

    /// A listing that printed no version says nothing about MakeMKV's version (a makemkvcon that started and died),
    /// so it is not observed: no change is raised and the recorded check stays (ruling at the final review).
    #[test]
    fn a_listing_with_no_version_is_not_observed() {
        let s = Scratch::new("makemkv-no-version");
        let makemkv = MakeMkv::new(MakeMkvState::open(&s.0));
        makemkv.observe(Some("2.0.0".to_string()), None);
        assert!(!makemkv.take_changed());
        makemkv.observe(None, None);
        assert!(!makemkv.take_changed());
        assert_eq!(MakeMkvState::open(&s.0).recorded, Some((Some("2.0.0".to_string()), None)));
        makemkv.observe(Some("2.0.0".to_string()), None);
        assert!(!makemkv.take_changed());
    }

    /// A CheckEnv over fakes and `data`, with a memory of judged tools of its own.
    fn fake_env(data: &Path) -> CheckEnv {
        CheckEnv {
            data: data.to_path_buf(),
            resources: None,
            path_var: None,
            limits_override: None,
            processes: lazymkv_platform::native_guard(),
            host: Arc::new(lazymkv_platform::fakes::FakeHost::new("2026-10-23", 1_792_800_000)),
            http: Arc::new(RecordedTransport::new()),
            secrets: Arc::new(lazymkv_platform::fakes::MemorySecrets::new()),
            java_in_use: Arc::new(Mutex::new(None)),
            makemkv: Arc::new(MakeMkv::new(MakeMkvState { last: None, recorded: None, file: None })),
            cancel: CancelToken::default(),
            shares: Arc::new(FakeShares::new()),
            judged: Arc::new(JudgedTools::default()),
            room: Arc::new(crate::room::NoRoom),
            room_log: Arc::new(|_, _| {}),
            agent: bare_seam(&Arc::default()),
        }
    }

    /// A guard that counts the programs it is asked to start, and starts none.
    #[derive(Default)]
    struct CountedStarts(AtomicUsize);

    impl ProcessGuard for CountedStarts {
        fn spawn(&self, _: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// A release tree that the four rows of agent mode pass: a runtime of the second form whose files have the hashes
    /// its file says, the launcher beside the engine, a Java 8 in the registry and the access entry in place.
    struct Release {
        scratch: Scratch,
        /// The release's runtime file, as the engine spells it.
        file: PathBuf,
        launcher: PathBuf,
        /// Java's home, a real path.
        java_home: PathBuf,
        access: Arc<Access>,
        seam: AgentSeam,
        starts: Arc<CountedStarts>,
    }

    impl Release {
        fn new(name: &str) -> Release {
            let scratch = Scratch::new(name);
            let file = release(&scratch, "release");
            let hash = sha256_hex(b"made up");
            let value = json!({
                "form": RUNTIME_FORM_V2, "result": "last-line", "driver": "menu-drive.exe", "libbluray": "1.5.0",
                "files": {"menu-drive.exe": hash, "java/player.jar": hash},
            });
            fs::write(&file, value.to_string()).unwrap();
            let launcher = scratch.write_path("release/bin/lazymkv-menu-launch", "program");
            let home = java(&scratch, "java", "1.8.0_471", X64);
            let access = Arc::new(Access::default());
            *access.there.lock().unwrap() = true;
            let seam = AgentSeam {
                release_runtime: Some(file.clone()),
                launcher: Some(launcher.clone()),
                registry: registry_of(&home),
                ..bare_seam(&access)
            };
            let java_home = real_path(&home).unwrap();
            Release { scratch, file, launcher, java_home, access, seam, starts: Arc::default() }
        }

        /// The four rows of a self-test on `host` with `settings`.
        fn rows_on(&self, host: FakeHost, settings: &Settings) -> Vec<SelfTestCheck> {
            let env = CheckEnv {
                host: Arc::new(host),
                processes: Arc::clone(&self.starts) as _,
                agent: self.seam.clone(),
                ..fake_env(&self.scratch.0)
            };
            let mut checks = env.selftest(settings, false, &|| {}).checks;
            checks.split_off(checks.len() - 4)
        }

        fn rows(&self, settings: &Settings) -> Vec<SelfTestCheck> {
            self.rows_on(host(), settings)
        }
    }

    fn host() -> FakeHost {
        FakeHost::new("2026-12-27", 1_800_000_000)
    }

    fn mode_on() -> Settings {
        let command = AgentCommandSetting::One(vec!["agent".to_string()]);
        Settings { menu_agent_command: command, ..Settings::default() }
    }

    /// `settings`, which now names `file` as its runtime.
    fn naming(mut settings: Settings, file: &Path) -> Settings {
        settings.tool_paths.menu_runtime = Some(file.display().to_string());
        settings
    }

    /// Each row's `ok` and detail.
    fn said(rows: &[SelfTestCheck]) -> Vec<(bool, &str)> {
        rows.iter().map(|row| (row.ok, row.detail.as_str())).collect()
    }

    fn shown(path: &Path) -> Option<String> {
        Some(path.display().to_string())
    }

    const MISSING: &str = "missing; the next job with the mode on sets it, and so does a restart of the engine";
    const FIRST_FORM: &str = "not needed by a runtime file of the first form";

    #[test]
    fn the_four_rows_pass_for_a_release_tree_with_the_mode_on() {
        let release = Release::new("selftest-menu-on");
        let rows = release.rows(&mode_on());
        let row = |name: &str, detail: &str| super::check(name, true, detail.to_string());
        let runtime = SelfTestCheck {
            path: shown(&release.file),
            found: Some("resources".to_string()),
            ..row("menu_runtime", "found, files unchanged")
        };
        let launcher = SelfTestCheck { path: shown(&release.launcher), ..row("menu_launcher", "beside the engine") };
        let java = SelfTestCheck {
            path: shown(&release.java_home),
            version: Some("1.8.0_471".to_string()),
            ..row("menu_java", "Java 1.8.0_471")
        };
        assert_eq!(rows, [runtime, launcher, row("menu_access", "the entry is there"), java]);
        let folder = real_path(&release.scratch.0.join("release").join("menu-runtime")).unwrap();
        assert_eq!(*release.access.looks.lock().unwrap(), [folder]);
    }

    #[test]
    fn the_four_rows_pass_with_the_mode_off_and_say_what_they_found() {
        let release = Release::new("selftest-menu-off");
        let on = release.rows(&mode_on());
        *release.access.there.lock().unwrap() = false;
        let off = release.rows(&Settings::default());
        let missing = format!("agent mode is off; {MISSING}");
        assert_eq!(said(&off), [
            (true, "agent mode is off; found, files unchanged"),
            (true, "agent mode is off; beside the engine"),
            (true, missing.as_str()),
            (true, "agent mode is off; Java 1.8.0_471"),
        ]);
        for (off, on) in off.iter().zip(&on) {
            assert_eq!((&off.name, &off.path, &off.version, &off.found), (&on.name, &on.path, &on.version, &on.found));
        }
        fs::remove_file(&release.file).unwrap();
        let none = "agent mode is off; no menu runtime was found";
        assert_eq!(said(&release.rows(&Settings::default())), [(true, none); 4]);
        assert_eq!(said(&release.rows(&mode_on())), [(false, "no menu runtime was found"); 4]);
    }

    #[test]
    fn a_runtime_that_is_refused_leaves_the_other_rows_without_one() {
        let release = Release::new("selftest-menu-refused");
        let host = host();
        host.set_writable(&release.file);
        assert_eq!(said(&release.rows_on(host, &mode_on())), [
            (false, "the menu runtime beside the engine can be changed without administrator rights"),
            (false, "no menu runtime was found"),
            (false, "no menu runtime was found"),
            (false, "no menu runtime was found"),
        ]);
    }

    #[test]
    fn a_changed_file_fails_the_runtime_row() {
        let release = Release::new("selftest-menu-changed");
        release.scratch.write("release/menu-runtime/java/player.jar", "other");
        let rows = release.rows(&mode_on());
        assert_eq!((rows[0].ok, rows[0].detail.as_str()), (false, "the runtime's files changed"));
        assert_eq!((rows[0].path.clone(), rows[0].found.as_deref()), (shown(&release.file), Some("resources")));
        assert!(rows[1..].iter().all(|row| row.ok), "{rows:?}");
    }

    #[test]
    fn a_missing_entry_fails_the_access_row_and_is_not_added() {
        let release = Release::new("selftest-menu-no-entry");
        *release.access.there.lock().unwrap() = false;
        let rows = release.rows(&mode_on());
        assert_eq!((rows[2].ok, rows[2].detail.as_str()), (false, MISSING));
        assert_eq!(release.access.calls(), (1, 0));
    }

    /// The system's refusal keeps its number; off Windows there is no entry to look at.
    #[test]
    fn the_access_row_says_when_it_cannot_look() {
        let release = Release::new("selftest-menu-look");
        let faults = [
            (io::Error::from(io::ErrorKind::Unsupported), true, "not checked on this system"),
            (io::Error::from_raw_os_error(5), false, "cannot be read (Windows error 5)"),
            (io::Error::other("no number"), false, "cannot be read (Windows error 0)"),
        ];
        for (fault, ok, detail) in faults {
            *release.access.look_fault.lock().unwrap() = Some(fault);
            let rows = release.rows(&mode_on());
            assert_eq!((rows[2].ok, rows[2].detail.as_str()), (ok, detail));
        }
        assert_eq!(release.access.calls(), (3, 0));
    }

    #[test]
    fn a_missing_launcher_or_java_fails_its_own_row() {
        let release = Release::new("selftest-menu-no-programs");
        fs::remove_file(&release.launcher).unwrap();
        fs::remove_dir_all(&release.java_home).unwrap();
        assert_eq!(said(&release.rows(&mode_on())), [
            (true, "found, files unchanged"),
            (false, "lazymkv-menu-launch is not beside the engine"),
            (true, "the entry is there"),
            (false, "no Java 8 was found: no Java was found"),
        ]);
    }

    /// A runtime that a setting names is the owner's own, and one of the first form names its own launcher and Java:
    /// neither has the entry looked for.
    #[test]
    fn a_named_runtime_and_one_of_the_first_form_need_less() {
        let release = Release::new("selftest-menu-v1");
        let scratch = &release.scratch;
        scratch.write("root/launch", "launcher");
        scratch.write("root/drive", "driver");
        let value = json!({
            "form": RUNTIME_FORM, "root": scratch.0.join("root"), "launcher": "launch", "result": "last-line",
            "launcher_options": [], "driver": "drive",
            "files": {"launch": sha256_hex(b"launcher"), "drive": sha256_hex(b"driver")},
        });
        let own = scratch.write_path("own/runtime.json", value.to_string());
        let not_set = "not set by lazymkv for a runtime named in settings";
        let rows = release.rows(&naming(mode_on(), &own));
        assert_eq!(said(&rows), [(true, "found, files unchanged"), (true, FIRST_FORM), (true, not_set),
                                 (true, FIRST_FORM)]);
        assert_eq!((rows[0].path.clone(), rows[0].found.as_deref()), (shown(&own), Some("settings")));
        let rows = release.rows(&naming(mode_on(), &release.file));
        assert_eq!((rows[2].ok, rows[2].detail.as_str()), (true, not_set), "a named file of the second form");
        fs::write(&release.file, value.to_string()).unwrap();
        assert_eq!(said(&release.rows(&mode_on())), [(true, "found, files unchanged"), (true, FIRST_FORM),
                                                     (true, FIRST_FORM), (true, FIRST_FORM)]);
        assert_eq!(release.access.calls(), (0, 0));
    }

    #[test]
    fn no_row_starts_a_program() {
        let release = Release::new("selftest-menu-starts");
        for settings in [mode_on(), Settings::default()] {
            let names: Vec<String> = release.rows(&settings).into_iter().map(|row| row.name).collect();
            assert_eq!(names, ["menu_runtime", "menu_launcher", "menu_access", "menu_java"]);
        }
        // The seam's own starter panics when it is called.
        assert_eq!(release.starts.0.load(Ordering::SeqCst), 0);
    }

    /// T35-R20: on the owner thread `tool_found` reads the memory of judged tools only. A needed tool remembered below
    /// its minimum gives None; one never judged, one remembered at its minimum, or one whose file changed since it was
    /// judged gives ToolFound.
    #[test]
    fn tool_found_is_none_while_a_needed_tool_is_below_its_minimum() {
        let s = Scratch::new("tool-found-below");
        let (mkvmerge, ffprobe, ffmpeg) = (s.0.join("mkvmerge"), s.0.join("ffprobe"), s.0.join("ffmpeg"));
        for tool in [&mkvmerge, &ffprobe, &ffmpeg] {
            fs::write(tool, "a made-up tool\n").unwrap();
        }
        let mut settings = Settings::default();
        settings.tool_paths.mkvmerge = Some(mkvmerge.display().to_string());
        settings.tool_paths.ffprobe = Some(ffprobe.display().to_string());
        settings.tool_paths.ffmpeg = Some(ffmpeg.display().to_string());
        let env = fake_env(&s.0);
        let found = Some(Event::ToolFound { tool: Tool::Mkvmerge });
        let tool_found = || env.tool_found(&settings, &State::Inspecting, None, || not_checked("makemkvcon"));
        assert_eq!(tool_found(), found, "a tool never judged");
        let completed = |version: &str| VersionRun::Completed(Some(version.to_string()));
        env.judged.judge(Tool::Mkvmerge, &mkvmerge, || completed("64.0"));
        assert_eq!(tool_found(), None);
        env.judged.judge(Tool::Mkvmerge, &mkvmerge, || completed("65.0"));
        assert_eq!(tool_found(), found);
        env.judged.judge(Tool::Ffprobe, &ffprobe, || completed("6.1"));
        assert_eq!(tool_found(), None);
        // A file whose size changed since it was judged is judged again at its next use; until then it holds nothing.
        fs::write(&ffprobe, "a made-up tool, replaced\n").unwrap();
        assert_eq!(tool_found(), found);
        // A version that cannot be read, or a run that did not complete, holds nothing either.
        env.judged.judge(Tool::Ffprobe, &ffprobe, || completed("N-121000-g0a1b2c3d4e"));
        assert_eq!(tool_found(), found);
        env.judged.judge(Tool::Ffprobe, &ffprobe, || VersionRun::PastLimit);
        assert_eq!(tool_found(), found);
        // Fix round 1: ffmpeg holds a job that returns to Inspecting, whose ExtractSubtitleEvidence runs it, and not
        // one that returns to Remuxing, which never runs it.
        env.judged.judge(Tool::Ffmpeg, &ffmpeg, || completed("6.1.1"));
        assert_eq!(tool_found(), None);
        let remuxing = env.tool_found(&settings, &State::Remuxing, None, || not_checked("makemkvcon"));
        assert_eq!(remuxing, found);
    }

    /// The tools of each return state (fix round 1): those its steps use.
    #[test]
    fn each_return_state_needs_the_tools_its_steps_use() {
        let disc = [Tool::Makemkvcon, Tool::Mkvmerge];
        for state in [State::Fingerprinted, State::Ripping, State::Extracting] {
            assert_eq!(needed_tools(&state), disc, "{state:?}");
        }
        let inspecting = [Tool::Mkvmerge, Tool::Ffprobe, Tool::Ffmpeg];
        for state in [State::Inspecting, State::Ejected { after_copy: false }] {
            assert_eq!(needed_tools(&state), inspecting, "{state:?}");
        }
        let decided = State::Decided { approved: None };
        for state in [State::Remuxing, decided] {
            assert_eq!(needed_tools(&state), [Tool::Mkvmerge], "{state:?}");
        }
        assert_eq!(needed_tools(&State::Verified), []);
    }

    /// Fix round 1 (T35-R20): a re-check whose version run cannot start drops the memory's earlier "below", so the
    /// tool holds no job afterwards, and a re-check whose run the check's cancel token ended returns no job.
    #[cfg(unix)]
    #[test]
    fn a_recheck_that_cannot_run_the_tool_drops_its_entry_and_a_cancelled_one_returns_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let s = Scratch::new("recheck-not-run");
        let job_dir = s.0.join("job");
        fs::create_dir(&job_dir).unwrap();
        // Not executable: its version run cannot start.
        let mkvmerge = s.0.join("mkvmerge");
        fs::write(&mkvmerge, "a made-up tool\n").unwrap();
        let mut settings = Settings::default();
        settings.tool_paths.mkvmerge = Some(mkvmerge.display().to_string());
        let env = fake_env(&s.0);
        let found = Some(Event::ToolFound { tool: Tool::Mkvmerge });
        let remuxing = |job_dir: Option<&Path>| {
            env.tool_found(&settings, &State::Remuxing, job_dir, || not_checked("makemkvcon"))
        };
        env.judged.judge(Tool::Mkvmerge, &mkvmerge, || VersionRun::Completed(Some("64.0".to_string())));
        assert_eq!(remuxing(None), None);
        assert_eq!(remuxing(Some(&job_dir)), found);
        assert_eq!(env.judged.remembered(&mkvmerge), None, "the earlier entry was kept");
        assert_eq!(remuxing(None), found);
        // A program that runs until killed, its check already cancelled.
        let slow = s.0.join("slow-mkvmerge");
        fs::write(&slow, "#!/bin/sh\nsleep 30\n").unwrap();
        fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
        settings.tool_paths.mkvmerge = Some(slow.display().to_string());
        let cancel = CancelToken::default();
        cancel.cancel();
        // Rulings R29.c3, R29.c4: on Linux the script just written may be refused with ETXTBSY while another test
        // thread's fork holds its write handle, so the spawn is tried again; a refusal would read as NotRun.
        let processes = Arc::new(crate::testkit::BusyRetry(lazymkv_platform::StdProcessGuard));
        let stopped = CheckEnv { cancel, processes, ..fake_env(&s.0) };
        let checked = stopped.tool_found(&settings, &State::Remuxing, Some(&job_dir), || not_checked("makemkvcon"));
        assert_eq!(checked, None);
    }

    #[test]
    fn a_changed_version_or_licence_state_is_reported_once() {
        let mut state = MakeMkvState { last: None, recorded: None, file: None };
        assert!(!state.observe(Some("2.0.0".to_string()), None));
        assert!(!state.observe(Some("2.0.0".to_string()), None));
        assert!(state.observe(Some("2.0.1".to_string()), None));
        assert!(state.observe(Some("2.0.1".to_string()), Some(5050)));
        assert!(!state.observe(Some("2.0.1".to_string()), Some(5050)));
    }
}
