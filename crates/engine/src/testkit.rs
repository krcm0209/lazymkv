//! The engine test harness (design part 12.1): a sink that keeps notifications, timers a test fires by hand, a step
//! runner that plays a script, and `Harness`, which runs a real engine over a scratch data folder with the platform
//! fakes. It is compiled under the engine's own `cfg(test)` and under the `testkit` feature (Task 1), so a plain
//! `cargo test -p lazymkv-engine` builds it.
//!
//! The scratch root is `<temp>/engine-harness-<pid>-<n>`, removed on drop. Its name holds neither `mkv` nor `lazymkv`
//! (PF-2): the stand-in tools match their needles by substring, so a root holding `mkv` would make the rip needle match
//! every scan's `--profile=<root>/.../job.mmcp.xml` argument, and a second scan in one tools folder would replay the
//! rip's response.
//!
//! `Harness::new` runs the real step runner on stand-in tools (Task 23): it copies a scenario of `corpus/scenarios`
//! and the stand-in into `<root>/tools`, never running a stand-in inside `corpus/` (S12), builds the scenario's disc
//! from its `disc.json`, and replays its `http.json`. When the scenarios hold `lazymkvctl.json`, it also copies the
//! stand-in as `<root>/tools/lazymkvctl`, which the engine's `command` relay runs (design part 9.5, Task T3-22).
//! When the merged scenarios hold `lazymkv-ocr.json`, it copies `fake_tool` as `lazymkv-ocr` into `<root>/tools`, which
//! every engine gets as `EngineConfig.ocr` (design part 10.7); when they hold `ocr-cap-s.txt`, its whole seconds times
//! `ci_factor()` become `EngineConfig.ocr_cap_override` (T5-R58).
//!
//! On Windows, `Harness::new_native` runs the same stand-ins under the binary's own start, `native::run_with`, behind
//! a real mutex and pipe of the test's own names (Task T3-23).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use lazymkv_clients::{
    dischash_url, discid_url, record_url, search_url, season_url, HttpTransport, OfflineTransport, RecordedTransport,
    DISCDB, TMDB,
};
use lazymkv_core::data_folder::{DATA_FILES, DATA_FOLDERS};
use lazymkv_core::disc::bdmt_name;
use lazymkv_core::fingerprint::content_hash;
use lazymkv_core::ipc::Notification;
use lazymkv_core::job::{Action, Event, Tool};
use lazymkv_core::keep::todays_answers;
use lazymkv_core::lookup::discdb::parse_dischash;
use lazymkv_core::lookup::name::disc_name;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::new_version::LAST_VERSION_FILE;
use lazymkv_core::pace::Work;
use lazymkv_core::record::{JobRecord, Transition, TuningCopy};
use lazymkv_core::settings::Messages;
use lazymkv_core::snapshot::{disc_meta, unit_key_file};
use lazymkv_core::testsupport::{default_profile_xml, ustar_build};
use lazymkv_core::VERSION;
use lazymkv_platform::fakes::{
    kill_handle, CountingKeepAwake, DriveScript, FakeApp, FakeAutostart, FakeHost, FakeShares, MemoryConnector,
    MemoryIpc, MemorySecrets, RecordingEjector, ScriptedDrives,
};
use lazymkv_platform::{
    native_guard, rename_no_replace, rename_replacing, Bounded, DriveEvent, DriveWatcher, GuardedChild, KillHandle,
    Platform, ProcessGuard, ShareConnector, Spawn, TaskState, TEMP_SUFFIX,
};
use lazymkv_tools::{exe_name, list_files, CancelToken, Limits};
use serde_json::{json, Value};

#[cfg(windows)]
use std::io::BufRead;
#[cfg(windows)]
use std::panic;
#[cfg(windows)]
use std::thread::JoinHandle;

#[cfg(windows)]
use lazymkv_core::ipc::PROTOCOL_VERSION;
#[cfg(windows)]
use lazymkv_platform::win::{look_at_data_folder, own_token, protect_data_folder, PipeConnector};
#[cfg(windows)]
use lazymkv_platform::{ConnectError, IpcConnector};

use crate::file_phase::RenameFn;
#[cfg(windows)]
use crate::native::{run_with, NativeOptions};
#[cfg(windows)]
use crate::owner::panic_text;
use crate::owner::{action_tag, start_until, EngineHandle, StopAfter, TestHooks, NO_EVENT_ACTIONS};
use crate::room::{Ask, RoomEnd};
use crate::space::volume_of;
use crate::steps::{News, NewsSeenFn, RoundWait};
use crate::store::{PersistFault, PersistFaults};
use crate::tuning::CopyFn;
use crate::{
    AgentSeam, AppTimes, EngineConfig, JobContext, NotifySink, RuntimeAccess, Services, ShutdownHandle, StepResult,
    StepRunner, Timers, WebhookSink,
};

/// A rename `Harness::file_rename_with` or `Harness::file_replace_with` armed: Some is the rename's result, None leaves
/// it to `rename_no_replace` or `rename_replacing`.
type ArmedRename = Arc<dyn Fn(&Path, &Path) -> Option<io::Result<()>> + Send + Sync>;

/// How often the harness looks again while it waits.
const POLL: Duration = Duration::from_millis(20);
/// How often a hanging scripted step looks at its cancel token.
const HANG_POLL: Duration = Duration::from_millis(5);
/// How long `wait` goes on while nothing it watches changes, times `ci_factor`, and the cap of the harness's other
/// short waits.
const WAIT_CAP: Duration = Duration::from_secs(10);
/// `run_until`'s cap, `wait`'s longest time and a scan's longest wait for its lookup round, times `ci_factor`.
const RUN_UNTIL_CAP: Duration = Duration::from_secs(60);
/// How long `settle` needs everything unchanged.
const QUIET: Duration = Duration::from_millis(300);
/// How long `settle` needs everything unchanged while a step or lookup round is outstanding (Ruling R24.c1).
const BUSY_QUIET: Duration = Duration::from_secs(2);
/// `settle`'s cap.
const SETTLE_CAP: Duration = Duration::from_secs(10);
/// How long a scan waits in `TestGuard` for the recorded lookups' files (R23.2), counted in looks `POLL` apart
/// (`looked_for`) and not by the clock, so that a runner that stands still does not use it up. It is not scaled by
/// `ci_factor` (Ruling R29.c2b): the recorder starts its time-limit clock before the spawn, so this wait counts against
/// the scan limit. A scan that RunScan held until its lookup round had ended (`TestHooks::round_wait`, Ruling R29.c2c)
/// has none of it: nothing the round left unanswered, as a second synthetic disc's lookups are, comes afterwards. A
/// later scan of the job has it, and a native harness, which takes no hooks, has this wait alone.
const LOOKUP_WAIT_CAP: Duration = Duration::from_secs(5);

/// What the harness's waiting bounds are multiplied by: 4 when the `CI` environment variable is set, as GitHub Actions
/// sets it, else 1 (Rulings R29.c2, R29.c2a, R29.c2b). A shared CI runner can be several times slower than the mini
/// PC, so `wait`'s, `run_until`'s and `fire_timers`' caps, the harness's limits (`patient_limits`) and the IPC tests'
/// line wait stretch there; `settle`'s quiet windows and cap do not, nor does a scan's wait for the recorded lookups
/// (`LOOKUP_WAIT_CAP`), which counts looks in place of clock time. Def: T29. Use: T29.
pub fn ci_factor() -> u32 {
    if std::env::var_os("CI").is_some() {
        4
    } else {
        1
    }
}

/// How many times `retry_busy` tries in all, and how long it pauses between tries (Ruling R29.c4).
const BUSY_TRIES: u32 = 20;
const BUSY_PAUSE: Duration = Duration::from_millis(50);

/// Runs `attempt` again while it fails with `ExecutableFileBusy`, up to 20 tries 50 ms apart, and then returns its last
/// result (Rulings R29.c3, R29.c4). On Linux, executing a freshly copied stand-in can fail with ETXTBSY: while the
/// copy's write handle is open, another test thread may fork for its own process, and that child holds the handle
/// until its own exec closes it. Def: T29. Use: T29 tests.
pub fn retry_busy<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 1;
    loop {
        match attempt() {
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy && tries < BUSY_TRIES => {
                tries += 1;
                thread::sleep(BUSY_PAUSE);
            }
            result => return result,
        }
    }
}

/// A process guard that starts its inner guard's spawn again, through `retry_busy`, while the operating system refuses
/// it with `ExecutableFileBusy` (Linux ETXTBSY: a freshly copied stand-in executed while another test thread's fork
/// still holds the copy's write handle), and otherwise hands over the inner guard's own child, so its pipes, kill
/// handle and wait are unchanged (Ruling R29.c4). Def: T29. Use: T29 tests.
pub struct BusyRetry<G: ProcessGuard>(pub G);

impl<G: ProcessGuard> ProcessGuard for BusyRetry<G> {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        retry_busy(|| self.0.spawn(spawn))
    }
}

/// A tool that cannot be ended, as Windows leaves one whose last thread is stuck in a write to a share that is gone:
/// the kill succeeds, but the process does not end, so `wait` does not return and its two pipes stay open. Until the
/// kill, `guard`'s child is the inner guard's own. `free` lets the process end after all, as a restart of the PC does;
/// the real child is dead since the kill. Every clone is about the same tool. Def: T35-R31. Use: the same.
#[derive(Clone, Default)]
pub struct Stuck {
    killed: Arc<AtomicBool>,
    freed: Arc<AtomicBool>,
}

impl Stuck {
    /// `inner`, whose children cannot be ended.
    pub fn guard<G: ProcessGuard>(&self, inner: G) -> impl ProcessGuard {
        StuckGuard { inner, stuck: self.clone() }
    }

    /// `child`, which cannot be ended.
    fn child(&self, child: Box<dyn GuardedChild>) -> Box<dyn GuardedChild> {
        Box::new(StuckChild { inner: child, stuck: self.clone() })
    }

    /// Whether the tool was killed.
    pub fn killed(&self) -> bool {
        self.killed.load(Ordering::SeqCst)
    }

    /// Lets the tool end.
    pub fn free(&self) {
        self.freed.store(true, Ordering::SeqCst);
    }

    /// Returns at once before the kill, and after it once the tool may end.
    fn hold(&self) {
        while self.killed() && !self.freed.load(Ordering::SeqCst) {
            thread::sleep(POLL);
        }
    }
}

/// `Harness::cannot_end`'s tools, each with the needles of its spawn, which are taken out when that spawn comes.
type StuckTools = Arc<Mutex<Vec<(Option<Vec<String>>, Stuck)>>>;

/// Whether `spawn`'s arguments hold every one of `needles`, each as a substring of some argument.
fn asked_for(needles: &[String], spawn: &Spawn) -> bool {
    needles.iter().all(|needle| spawn.args.iter().any(|arg| arg.contains(needle.as_str())))
}

/// The guard of `Stuck::guard`.
struct StuckGuard<G: ProcessGuard> {
    inner: G,
    stuck: Stuck,
}

impl<G: ProcessGuard> ProcessGuard for StuckGuard<G> {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        Ok(self.stuck.child(self.inner.spawn(spawn)?))
    }
}

/// The child of `Stuck::child`.
struct StuckChild {
    inner: Box<dyn GuardedChild>,
    stuck: Stuck,
}

impl GuardedChild for StuckChild {
    fn take_stdout(&mut self) -> Box<dyn Read + Send> {
        Box::new(StuckPipe { inner: self.inner.take_stdout(), stuck: self.stuck.clone() })
    }

    fn take_stderr(&mut self) -> Box<dyn Read + Send> {
        Box::new(StuckPipe { inner: self.inner.take_stderr(), stuck: self.stuck.clone() })
    }

    fn killer(&self) -> KillHandle {
        let (inner, killed) = (self.inner.killer(), Arc::clone(&self.stuck.killed));
        kill_handle(move || {
            // Before the kill, so that whoever sees the end that it brings holds.
            killed.store(true, Ordering::SeqCst);
            inner.kill()
        })
    }

    fn wait(&mut self) -> io::Result<Option<i32>> {
        let status = self.inner.wait();
        self.stuck.hold();
        status
    }
}

/// A pipe of `StuckChild`: its end does not come while the tool is stuck.
struct StuckPipe {
    inner: Box<dyn Read + Send>,
    stuck: Stuck,
}

impl Read for StuckPipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buffer);
        if !matches!(read, Ok(1..)) {
            self.stuck.hold();
        }
        read
    }
}

/// `Harness::on_spawn`'s actions, each with its needles; an action is taken out when it runs.
type SpawnHooks = Arc<Mutex<Vec<(Vec<String>, Option<Box<dyn Fn() + Send + Sync>>)>>>;

/// The console handler a native run installed through `NativeOptions.console_stop` (`Harness::new_native`).
#[cfg(windows)]
type ConsoleHandler = Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>;

/// Whether a native harness of this test process is alive, and the wait for it to go (`NativeSlot`).
#[cfg(windows)]
static NATIVE_SLOT: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// The one native harness alive in a test process at a time (`Harness::new_native`). A native engine runs on the real
/// `WinHost`, whose process list S55 reads before every `makemkvcon` call, so another native harness's stand-in
/// `makemkvcon64` would refuse this one's calls with `another MakeMKV process is running`. `take` waits until the slot
/// is free; the drop frees it.
#[cfg(windows)]
struct NativeSlot;

#[cfg(windows)]
impl NativeSlot {
    /// Waits until no other native harness of this process is alive, then holds the slot.
    fn take() -> NativeSlot {
        let (taken, freed) = &NATIVE_SLOT;
        let mut taken = lock(taken);
        while *taken {
            taken = freed.wait(taken).unwrap_or_else(PoisonError::into_inner);
        }
        *taken = true;
        NativeSlot
    }
}

#[cfg(windows)]
impl Drop for NativeSlot {
    fn drop(&mut self) {
        let (taken, freed) = &NATIVE_SLOT;
        *lock(taken) = false;
        freed.notify_one();
    }
}

/// Locks `mutex`, ignoring a poison a panicked thread left, so one failed assertion does not cascade.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A notification sink that keeps every notification in a shared list (design part 8.6). Def: T22; T3-21 returns Ok.
/// Use: T22 to T29, T3-21.
pub struct MemorySink {
    list: Arc<Mutex<Vec<Notification>>>,
}

impl MemorySink {
    /// A sink and the list it pushes a clone of each notification to (design part 8.6). Def: T22. Use: T22 to T29.
    pub fn new() -> (MemorySink, Arc<Mutex<Vec<Notification>>>) {
        let list = Arc::new(Mutex::new(Vec::new()));
        (MemorySink { list: Arc::clone(&list) }, list)
    }
}

impl NotifySink for MemorySink {
    fn deliver(&mut self, notification: &Notification, _: &Messages) -> Result<(), String> {
        lock(&self.list).push(notification.clone());
        Ok(())
    }
}

/// The access entry of a test's `AgentSeam` (`set_agent_seam`): it is there on every folder, so none is added and no
/// access list of the machine is touched. Def: menu runtime step 3, Task 9.
pub struct EntryThere;

impl RuntimeAccess for EntryThere {
    fn present(&self, _: &Path) -> io::Result<bool> {
        Ok(true)
    }

    fn add(&self, _: &Path) -> io::Result<()> {
        Ok(())
    }
}

/// Whether a harness's console takes no output, as a conhost selection or Pause makes it (`Harness::hold_console`),
/// and the Condvar its writers wait on (review round 1 of pull request 3, V5).
type ConsoleHold = Arc<(Mutex<bool>, Condvar)>;

/// The console writer every engine of a harness gets (`EngineConfig.console`, design part 3.5): it keeps what it is
/// given in the harness's buffer. While `hold` is raised its `write` waits, without holding the buffer's lock, as a
/// console that takes no output does (review round 1 of pull request 3, V5).
struct ConsoleBuffer {
    buffer: Arc<Mutex<Vec<u8>>>,
    hold: ConsoleHold,
}

impl Write for ConsoleBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let (held, released) = &*self.hold;
        drop(released.wait_while(lock(held), |held| *held).unwrap_or_else(PoisonError::into_inner));
        lock(&self.buffer).extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// StartTimer's timers held until a test fires them (design part 5.2). Def: T22. Use: T22 to T29.
#[derive(Default)]
pub struct ManualTimers {
    pending: Mutex<Vec<(u32, Box<dyn FnOnce() + Send>)>>,
}

impl ManualTimers {
    /// No timer pending (design part 5.2). Def: T22. Use: T22 to T29.
    pub fn new() -> ManualTimers {
        ManualTimers::default()
    }

    /// Runs and drops every pending timer, oldest first (design part 5.2). Def: T22. Use: T22 to T29.
    pub fn fire_all(&self) {
        let pending = std::mem::take(&mut *lock(&self.pending));
        for (_, fire) in pending {
            fire();
        }
    }

    /// Runs and drops every pending timer of `minutes`, oldest first, and leaves the others pending, as the minute that
    /// runs out a refeed timer leaves an hourly StartTimer timer running (design part 5.2; Ruling T3-20-a). Def: T3-20.
    /// Use: T3-20.
    pub fn fire_lasting(&self, minutes: u32) {
        let fired: Vec<_> = {
            let mut pending = lock(&self.pending);
            let (fired, kept) = std::mem::take(&mut *pending).into_iter().partition(|(lasting, _)| *lasting == minutes);
            *pending = kept;
            fired
        };
        for (_, fire) in fired {
            fire();
        }
    }

    /// The minutes of each pending timer, oldest first (design part 5.2). Def: T22. Use: T22 to T29.
    pub fn pending(&self) -> Vec<u32> {
        lock(&self.pending).iter().map(|(minutes, _)| *minutes).collect()
    }

    /// Drops every pending timer without running it, as a real restart loses its sleeping threads.
    fn drop_pending(&self) {
        lock(&self.pending).clear();
    }
}

impl Timers for ManualTimers {
    fn start(&self, minutes: u32, fire: Box<dyn FnOnce() + Send>) {
        lock(&self.pending).push((minutes, fire));
    }
}

/// What a scripted step does (design part 5.2). Def: T22. Use: T22 to T29.
pub enum StepScript {
    /// Returns this result at once.
    Result(StepResult),
    /// Returns `StepResult { event: None, message: Some("cancelled") }` once its cancel token is raised.
    Hang,
    /// Panics with this text, as a step with a bug would.
    Panic(&'static str),
    /// Sleeps for the duration, then returns the result whether or not the step was cancelled: a CheckSpace or Eject
    /// that `cancel` does not stop (design parts 3.8, 9.4; Task 26).
    After(Duration, StepResult),
    /// Reports its progress every 10 ms until the duration has passed or its cancel token is raised, then returns the
    /// result: a rip's stream of messages to the owner thread. Def: the desktop app's engine part, task 2.
    Reporting(Duration, StepResult),
    /// Does what the test says, so that a step can wait for the test or report a fraction of its choice.
    Does(StepDoes),
}

/// The work of a `StepScript::Does` step: it gets the step's cancel token and its progress.
pub type StepDoes = Box<dyn FnOnce(&CancelToken, &(dyn Fn(Option<&str>, f64) + Sync)) -> StepResult + Send>;

/// One piece of news of a step, for the expected times.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewsSeen {
    /// The job's ID.
    pub job: String,
    /// The piece of work.
    pub work: Work,
    /// Whether the piece ended; else it began.
    pub done: bool,
    /// How long it took, when it ended and was measured.
    pub ms: Option<u64>,
    /// How many lines the job's job.log had by then.
    pub log_lines: usize,
}

/// How often a `StepScript::Reporting` step reports.
const REPORT_EVERY: Duration = Duration::from_millis(10);

/// One call of a scripted step (R22.2): the action's tag, state.json's state at the call and the number of
/// transitions.jsonl lines then. Def: T22. Use: T22.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepSeen {
    /// The action's serde tag.
    pub action: String,
    /// state.json's state, as `State::as_str`, or "" when unreadable.
    pub state: String,
    /// The lines of transitions.jsonl.
    pub lines: usize,
}

/// A step runner that plays a script (design part 5.2): each call takes the first unused entry of its action's tag.
/// With no entry left, the actions of `NO_EVENT_ACTIONS` (EmptyTitleDirectory, DeletePartialFile,
/// ExtractSubtitleEvidence, EmptyCopyDirectory and MakeMenuMap) return no event and no message, and any other action
/// returns no event with the message `no scripted result for <tag>`. Def: T22. Use: T22 to T29.
pub struct ScriptedSteps {
    script: Mutex<Vec<(&'static str, Option<StepScript>)>>,
    calls: Mutex<Vec<String>>,
    seen: Mutex<Vec<StepSeen>>,
}

impl ScriptedSteps {
    /// A runner over `script`, a list of (Action tag, what that call does) (design part 5.2). Def: T22. Use: T22 to
    /// T29.
    pub fn new(script: Vec<(&'static str, StepScript)>) -> ScriptedSteps {
        let script = script.into_iter().map(|(tag, step)| (tag, Some(step))).collect();
        ScriptedSteps { script: Mutex::new(script), calls: Mutex::default(), seen: Mutex::default() }
    }

    /// The tag of every call so far, in order (design part 5.2). Def: T22. Use: T22 to T29.
    pub fn calls(&self) -> Vec<String> {
        lock(&self.calls).clone()
    }

    /// What every call so far saw of its job's files (R22.2). Def: T22. Use: T22.
    pub fn seen(&self) -> Vec<StepSeen> {
        lock(&self.seen).clone()
    }
}

impl StepRunner for ScriptedSteps {
    fn run(
        &self,
        job: &JobContext,
        action: &Action,
        cancel: CancelToken,
        progress: &(dyn Fn(Option<&str>, f64) + Sync),
    ) -> StepResult {
        let tag = action_tag(action);
        let state = read_record(&job.job_dir).map(|record| record.state.as_str().to_string()).unwrap_or_default();
        let lines = fs::read(job.job_dir.join("transitions.jsonl"))
            .map(|bytes| bytes.iter().filter(|&&byte| byte == b'\n').count())
            .unwrap_or(0);
        lock(&self.seen).push(StepSeen { action: tag.clone(), state, lines });
        lock(&self.calls).push(tag.clone());
        let entry = lock(&self.script)
            .iter_mut()
            .find(|(entry, step)| *entry == tag && step.is_some())
            .and_then(|(_, step)| step.take());
        match entry {
            Some(StepScript::Result(result)) => result,
            Some(StepScript::Hang) => {
                while !cancel.is_cancelled() {
                    thread::sleep(HANG_POLL);
                }
                StepResult { event: None, message: Some("cancelled".to_string()) }
            }
            Some(StepScript::Panic(text)) => panic!("{text}"),
            Some(StepScript::After(pause, result)) => {
                thread::sleep(pause);
                result
            }
            Some(StepScript::Reporting(lasting, result)) => {
                let start = Instant::now();
                while start.elapsed() < lasting && !cancel.is_cancelled() {
                    progress(None, (start.elapsed().as_secs_f64() / lasting.as_secs_f64()).min(1.0));
                    thread::sleep(REPORT_EVERY);
                }
                result
            }
            Some(StepScript::Does(work)) => work(&cancel, progress),
            None if NO_EVENT_ACTIONS.contains(&tag.as_str()) => StepResult { event: None, message: None },
            None => StepResult { event: None, message: Some(format!("no scripted result for {tag}")) },
        }
    }
}

/// `<job_dir>/state.json`, when it reads as a job record.
fn read_record(job_dir: &Path) -> Option<JobRecord> {
    serde_json::from_slice(&fs::read(job_dir.join("state.json")).ok()?).ok()
}

/// The engine's drive watcher over the harness's `ScriptedDrives`, so every engine the harness starts reads the same
/// drive queue; `present` is the `DriveScript`'s.
struct SharedDrives {
    drives: Arc<Mutex<ScriptedDrives>>,
    script: DriveScript,
    /// `Harness::fail_drives`: the next look panics, once.
    fail: Arc<AtomicBool>,
}

impl DriveWatcher for SharedDrives {
    fn next(&mut self, timeout: Duration) -> Option<DriveEvent> {
        if self.fail.swap(false, Ordering::SeqCst) {
            panic!("the test makes the drives' thread fail");
        }
        lock(&self.drives).next(timeout)
    }

    fn present(&self) -> Vec<(String, PathBuf)> {
        self.script.present()
    }
}

/// What the stop hook stops after: the first transition into a state (`run_until`), or the first whose event a test's
/// predicate accepts (`run_until_event`).
enum StopAt {
    State(String),
    Event(Box<dyn Fn(&Event) -> bool + Send + Sync>),
}

/// A test's choice of the persists that meet a fault (`Harness::refuse_persists`, `Harness::lose_log_lines`).
type PersistChoice = Box<dyn Fn(&JobRecord, &Transition) -> bool + Send + Sync>;

/// The fault a test armed, with the persists it applies to; None while every persist works.
type ArmedFault = Option<(PersistFault, PersistChoice)>;

/// A drive event a test asked for, held until the next Harness call (R22.1).
enum Queued {
    Arrive(String, PathBuf),
    Remove(String),
}

/// The transport and sink the harness's `start` passes (Ruling T4-R16).
#[derive(Clone, Copy)]
enum ServicesMode {
    /// The harness's `RecordedTransport` and `MemorySink`.
    Recorded,
    /// `OfflineTransport` and a `WebhookSink` over it (`use_offline_services`).
    Offline,
    /// The harness's `RecordedTransport` and a `WebhookSink` over it (`use_webhook_sink`).
    Webhook,
}

/// A real engine over a scratch folder `<root>/{data, staging, library/Movies, tuning, volumes}`, with the platform
/// fakes, scripted steps (or, from `new`, the real step runner on stand-in tools in `<root>/tools`), a memory sink and
/// manual timers (design parts 12.1, 12.2, the interface sheet's helper list). Every
/// method takes `&self`. `insert`, `insert_root` and `remove` only queue their drive event; every other method first
/// hands the queued events to the `DriveScript`, in order (R22.1), except `restart`, which hands them over once the
/// old engine has stopped, so the new engine reads them (R22.9). The data-folder readers work while the engine is
/// stopped. Dropping the harness stops a running engine and removes the scratch folder. Def: T22. Use: T22 to T29.
pub struct Harness {
    root: PathBuf,
    data: PathBuf,
    staging: PathBuf,
    library: PathBuf,
    /// `<root>/library/shows`, the `tv_root` of `with_shows`, which alone makes it (phase 4 design part 7.1).
    shows: PathBuf,
    /// `<root>/tuning`, every engine's `tuning_root` (spec 7, design part 7.5).
    tuning: PathBuf,
    volumes: PathBuf,
    /// `<root>/tools`: the merged scenario folder, holding the tool copies (`Harness::new`).
    tools: PathBuf,
    /// The first scenario's name and its `disc.json`, which `insert` of that name builds (`Harness::new`).
    disc: Option<(String, Value)>,
    /// Whether a scan waits for its lookup round (R29.c2c) and for the recorded lookups' files (R23.2), shared with
    /// `start`'s `round_wait` and the `TestGuard`.
    lookups_wait: Arc<AtomicBool>,
    /// The lookup URLs a scan waits for, shared with the `TestGuard`; `answer_disc` adds a disc's own.
    lookup_urls: SharedUrls,
    /// `on_spawn`'s actions, shared with the `TestGuard`.
    spawn_hooks: SpawnHooks,
    /// `cannot_end`'s tools, shared with the `TestGuard`.
    stuck: StuckTools,
    /// Every `Spawn` the `TestGuard` saw, in order; empty for `new_scripted`.
    spawns: Arc<Mutex<Vec<Spawn>>>,
    /// The stand-in `lazymkvctl` every engine gets as `EngineConfig.ctl`; None when no scenario holds
    /// `lazymkvctl.json`, and for `new_scripted`.
    ctl: Option<PathBuf>,
    /// The stand-in `lazymkv-ocr` every engine gets as `EngineConfig.ocr`; None when no scenario holds
    /// `lazymkv-ocr.json`.
    ocr: Option<PathBuf>,
    /// The cap every engine gets as `EngineConfig.ocr_cap_override`, from `ocr-cap-s.txt` (T5-R58).
    ocr_cap: Option<Duration>,
    /// True for `new_scripted`: the engine runs `steps`; false for `new`: the real runner.
    scripted: bool,
    script: DriveScript,
    drives: Arc<Mutex<ScriptedDrives>>,
    /// Raised by `fail_drives`, taken back by the look that fails.
    drives_fail: Arc<AtomicBool>,
    queued: Mutex<Vec<Queued>>,
    ejector: Arc<RecordingEjector>,
    processes: Arc<dyn ProcessGuard>,
    awake: Arc<CountingKeepAwake>,
    shares: Arc<FakeShares>,
    secrets: Arc<MemorySecrets>,
    /// The running engine's in-memory pipe and its client end, kept so the engine's end never sees every connector
    /// gone; `client` hands out clones (Task 26). `start` makes a fresh pair, because the engine's stop closes its
    /// transport (Ruling W10).
    ipc: Mutex<(Arc<MemoryIpc>, MemoryConnector)>,
    /// Everything every engine of this harness wrote to its console writer (`EngineConfig.console`).
    console: Arc<Mutex<Vec<u8>>>,
    /// Raised by `hold_console`: the console writer of every engine of this harness then waits (review round 1 of
    /// pull request 3, V5).
    console_hold: ConsoleHold,
    host: Arc<FakeHost>,
    http: Arc<RecordedTransport>,
    timers: Arc<ManualTimers>,
    steps: Arc<ScriptedSteps>,
    sent: Arc<Mutex<Vec<Notification>>>,
    /// The stop hook's target and the states it saw since the last `restart`, `run_until` or `run_until_event`.
    hook: Arc<Mutex<(Option<StopAt>, Vec<String>)>>,
    /// The persist fault a test armed, shared with every engine the harness starts (review round 1, V1).
    faults: Arc<Mutex<ArmedFault>>,
    engine: Mutex<Option<EngineHandle>>,
    /// The transport and sink `start` passes: the recorded ones by default, or a `WebhookSink` over the offline or
    /// the recorded transport (`use_offline_services`, `use_webhook_sink`); a native harness passes its own
    /// (`new_native`, `new_native_with_webhook_sink`).
    services: Mutex<ServicesMode>,
    /// The `EngineConfig.limits_override` the next `start` passes (`set_limits`, T35-E5).
    limits: Mutex<Limits>,
    /// The limit of the `Bounded` the next `start` wraps the fake shares in; None passes them bare
    /// (`set_share_limit`, T35-R16).
    share_limit: Mutex<Option<Duration>>,
    /// The `EngineConfig.cleanup_minutes` the next `start` passes; None until `schedule_cleanup` (design part 5.9).
    cleanup_minutes: Mutex<Option<u32>>,
    /// The `EngineConfig.folders_at_start` the next `start` passes; false until `check_folders_at_start`.
    folders_at_start: AtomicBool,
    /// The `EngineConfig.restarted_after` the next `start` passes and takes (`restarted_after`).
    restarted_after: Mutex<Option<String>>,
    /// The `EngineConfig.own_version` every next `start` passes; None until `own_version`.
    own_version: Mutex<Option<String>>,
    /// The `TestHooks::cleanup_period` the next `start` passes (design part 5.9).
    cleanup_period: Mutex<Option<Duration>>,
    /// The running engine's cleanup ends, one `()` per pass (`TestHooks::cleanup_done`).
    cleanup_done: Mutex<Option<Receiver<()>>>,
    /// The running engine's copy ends, one job id per attempt (`TestHooks::copy_done`).
    copy_done: Mutex<Option<Receiver<String>>>,
    /// The running engine's refresh ends, one job id per refresh (`TestHooks::refresh_done`).
    refresh_done: Mutex<Option<Receiver<String>>>,
    /// The refresh ends received so far over every engine this harness started, counted per job (design part 7.5).
    refreshed: Mutex<BTreeMap<String, usize>>,
    /// The copy step `copy_with` armed, shared with every engine the harness starts (Review Focus 1).
    copy_fault: Arc<Mutex<Option<CopyFn>>>,
    /// The rename `file_rename_with` armed, shared with every engine the harness starts (ruling T32-E22).
    rename_fault: Arc<Mutex<Option<ArmedRename>>>,
    /// The replace `file_replace_with` armed, shared with every engine the harness starts (ruling T33-R5).
    replace_fault: Arc<Mutex<Option<ArmedRename>>>,
    /// The seam MakeMenuMap uses in every engine the next `start` makes (`set_agent_seam`); None leaves the native
    /// seam, whose programs the harness does not give, so with the mode off nothing of the step shows.
    agent_seam: Mutex<Option<AgentSeam>>,
    /// The desktop app every engine gets from the next `start` on, with its times; None until `use_app`.
    app: Mutex<Option<(FakeApp, AppTimes)>>,
    /// The tasks in Task Scheduler, shared by every engine the harness starts.
    autostart: FakeAutostart,
    /// The news of the steps of every engine the harness started (`TestHooks::news_seen`).
    news: Arc<Mutex<Vec<NewsSeen>>>,
    /// What the test itself puts right below the data folder (`puts`).
    put: Mutex<Vec<String>>,
    /// The native run's thread, which returns `run_with`'s exit code (`new_native`); None for every other harness and
    /// once `native_exit`, `stop` or the drop took it.
    #[cfg(windows)]
    native: Mutex<Option<JoinHandle<i32>>>,
    /// The native run's pipe (`new_native`); None for every other harness.
    #[cfg(windows)]
    pipe: Option<String>,
    /// The console handler the native run installed (`new_native`).
    #[cfg(windows)]
    console_handler: ConsoleHandler,
    /// The process's one native slot, held by a native harness until its drop has stopped its run (`new_native`).
    #[cfg(windows)]
    native_slot: Option<NativeSlot>,
}

impl Harness {
    /// A harness whose steps play `script` (design part 12.1). `data/settings.json` holds the harness defaults
    /// (`staging_root`, `movies_root` and `tuning_root` as the scratch folders, `keep_tuning_evidence` false,
    /// `drive_settle_s` 0, `drive_ready_timeout_s` 1, `keep` as `todays_answers`, `setup_done` true), each key of
    /// `settings` replacing its default, and each key inside `tool_paths` or `keep` replacing that one (R22.5; KP3-E2).
    /// The host is `FakeHost::new("2026-10-23", 1_792_800_000)`, whose clock starts there and moves only through
    /// `host().set_now_ms`, the ejector pushes the removal its eject causes (R22.6), and the secrets hold `tmdb_token`.
    /// The engine starts at once. Def: T22. Use: T22 to T29.
    pub fn new_scripted(script: Vec<(&'static str, StepScript)>, settings: Value) -> Harness {
        let folders = Folders::make();
        let defaults = folders.defaults();
        let runner = Runner::scripted(ScriptedSteps::new(script), folders.root.join("tools"));
        let harness = folders.harness(defaults, settings, runner);
        harness.start();
        harness
    }

    /// A harness whose engine runs the real step runner on stand-in tools (design part 12.2, Task 23).
    /// - It copies `corpus/scenarios/<first>` into `<root>/tools`, then each later folder over it, and copies
    ///   `fake_tool` there as `exe_name(tool)` for every Tool, with an `appdata.tar` holding
    ///   `default_profile_xml()` as `data/default.mmcp.xml`. `tool_paths` names the copies; each key of
    ///   `settings.tool_paths` replaces one (R22.5).
    /// - `insert` of the first scenario's name builds `<root>/volumes/<name>/` from its `disc.json` (`text`,
    ///   hex-decoded `hex`, or `size` zero bytes) and labels it with the file's `label`; any other name gets
    ///   `new_scripted`'s synthetic volume, whose lookups are unrecorded and stay pending.
    /// - The transport is the merged `http.json` through `RecordedTransport::from_file`, with the vars `fingerprint`
    ///   and `disc_id` of the built volume, `search`, the search URL of its disc name's cleaned form, and
    ///   `search_tagged`, the search URL of its tagged form (J8's second search).
    /// - RunScan waits for the end of the lookup round it started (R29.c2c).
    /// - Its process guard is `TestGuard` (R23.2): a scan waits up to 5 s for the recorded lookups' files,
    ///   `on_spawn`'s actions run before the spawns they name, and every spawn is kept for `spawns`.
    /// - When the merged scenarios hold `lazymkvctl.json`, it copies `fake_tool` as `lazymkvctl` (with the system's
    ///   executable suffix) into `<root>/tools`, and every engine gets that copy as `EngineConfig.ctl`, which the
    ///   `command` relay runs (design part 9.5, Task T3-22); otherwise `ctl` is None.
    /// - When the merged scenarios hold `lazymkv-ocr.json`, it copies `fake_tool` as `lazymkv-ocr` into `<root>/tools`,
    ///   which every engine gets as `EngineConfig.ocr` (design part 10.7); when they hold `ocr-cap-s.txt`, its whole
    ///   seconds times `ci_factor()` become `EngineConfig.ocr_cap_override` (T5-R58).
    ///
    /// Everything else is as `new_scripted`. Def: T23. Use: T23 to T29.
    pub fn new(fake_tool: &Path, scenarios: &[&str], settings: Value) -> Harness {
        let harness = Harness::prepared(fake_tool, scenarios, settings, false);
        harness.start();
        harness
    }

    /// As `new`, with the Shows folder `shows()` made and set as `tv_root` among the harness defaults, so a key
    /// `tv_root` of `settings` still replaces it (phase 4 design part 7.1, T42-R19). Def: phase 4 pull request 2.
    pub fn with_shows(fake_tool: &Path, scenarios: &[&str], settings: Value) -> Harness {
        let harness = Harness::prepared(fake_tool, scenarios, settings, true);
        harness.start();
        harness
    }

    /// `new`'s harness before its engine starts: the scratch folders, the scenario and stand-in copies, the recorded
    /// transport and the `TestGuard` (`new`, `with_shows`, `new_native`); with `shows`, the Shows folder made and set
    /// as `tv_root` among the defaults.
    fn prepared(fake_tool: &Path, scenarios: &[&str], settings: Value, shows: bool) -> Harness {
        let folders = Folders::make();
        let tools = folders.root.join("tools");
        let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("corpus").join("scenarios");
        for name in scenarios {
            copy_folder(&corpus.join(name), &tools)
                .unwrap_or_else(|error| panic!("the harness copies the scenario {name}: {error}"));
        }
        let ctl = tools.join("lazymkvctl.json").is_file().then(|| {
            let copy = tools.join(format!("lazymkvctl{}", std::env::consts::EXE_SUFFIX));
            fs::copy(fake_tool, &copy).unwrap_or_else(|error| panic!("{}: {error}", copy.display()));
            copy
        });
        let ocr = tools.join("lazymkv-ocr.json").is_file().then(|| {
            let copy = tools.join(format!("lazymkv-ocr{}", std::env::consts::EXE_SUFFIX));
            fs::copy(fake_tool, &copy).unwrap_or_else(|error| panic!("{}: {error}", copy.display()));
            copy
        });
        let ocr_cap = fs::read_to_string(tools.join("ocr-cap-s.txt")).ok().map(|text| {
            let seconds: u64 = text.trim().parse().unwrap_or_else(|error| panic!("ocr-cap-s.txt: {error}"));
            Duration::from_secs(seconds) * ci_factor()
        });
        let mut tool_paths = serde_json::Map::new();
        for tool in Tool::ALL {
            let copy = tools.join(exe_name(tool));
            fs::copy(fake_tool, &copy).unwrap_or_else(|error| panic!("{}: {error}", copy.display()));
            tool_paths.insert(tool.as_str().to_string(), Value::String(copy.display().to_string()));
        }
        let appdata = ustar_build(&[("data/default.mmcp.xml", default_profile_xml().as_bytes())]);
        fs::write(tools.join("appdata.tar"), appdata).expect("the harness writes appdata.tar");
        let disc = scenarios.first().and_then(|first| {
            let text = fs::read(tools.join("disc.json")).ok()?;
            let spec: Value = serde_json::from_slice(&text).expect("the scenario's disc.json is JSON");
            Some((first.to_string(), spec))
        });
        let http_file = tools.join("http.json");
        let (http, urls) = match (&disc, http_file.is_file()) {
            (Some((name, spec)), true) => recorded_http(&http_file, &folders.volumes.join(name), spec),
            (None, true) => {
                (RecordedTransport::from_file(&http_file, &[]).expect("the scenario's http.json"), LookupUrls::default())
            }
            (_, false) => (RecordedTransport::new(), LookupUrls::default()),
        };
        let mut defaults = folders.defaults();
        defaults["tool_paths"] = Value::Object(tool_paths);
        if shows {
            fs::create_dir_all(&folders.shows).expect("the harness makes its Shows folder");
            defaults["tv_root"] = Value::String(folders.shows.display().to_string());
        }
        let lookups_wait = Arc::new(AtomicBool::new(true));
        let waited = WaitedUrls { scenario: urls, ..WaitedUrls::default() };
        let lookup_urls: SharedUrls = Arc::new(Mutex::new(waited));
        let spawn_hooks = SpawnHooks::default();
        let stuck = StuckTools::default();
        let spawns = Arc::new(Mutex::new(Vec::new()));
        let guard = TestGuard {
            wait: Arc::clone(&lookups_wait),
            urls: Arc::clone(&lookup_urls),
            hooks: Arc::clone(&spawn_hooks),
            stuck: Arc::clone(&stuck),
            spawns: Arc::clone(&spawns),
            inner: native_guard(),
        };
        let runner = Runner {
            steps: ScriptedSteps::new(Vec::new()),
            scripted: false,
            processes: Arc::new(guard),
            http,
            tools,
            disc,
            lookups_wait,
            lookup_urls,
            spawn_hooks,
            stuck,
            spawns,
            ctl,
            ocr,
            ocr_cap,
        };
        folders.harness(defaults, settings, runner)
    }

    /// The drive watcher every engine of this harness gets.
    fn shared_drives(&self) -> SharedDrives {
        SharedDrives {
            drives: Arc::clone(&self.drives),
            script: self.script.clone(),
            fail: Arc::clone(&self.drives_fail),
        }
    }

    /// Starts an engine with `start_until` and the stop hook over the harness's data folder and fakes, on a fresh
    /// `MemoryIpc`, so a restarted engine never meets the transport its predecessor's stop closed.
    fn start(&self) {
        let (ipc, connector) = MemoryIpc::new();
        let ipc = Arc::new(ipc);
        *lock(&self.ipc) = (Arc::clone(&ipc), connector);
        let platform = Platform {
            drives: Box::new(self.shared_drives()),
            ejector: Arc::clone(&self.ejector) as _,
            processes: Arc::clone(&self.processes),
            awake: Arc::clone(&self.awake) as _,
            shares: self.engine_shares(),
            secrets: Arc::clone(&self.secrets) as _,
            ipc: ipc as _,
            host: Arc::clone(&self.host) as _,
            autostart: Arc::new(self.autostart.clone()),
        };
        let mode = *lock(&self.services);
        let http: Arc<dyn HttpTransport> = match mode {
            ServicesMode::Offline => Arc::new(OfflineTransport),
            ServicesMode::Recorded | ServicesMode::Webhook => Arc::clone(&self.http) as _,
        };
        let notify: Box<dyn NotifySink> = match mode {
            ServicesMode::Recorded => Box::new(MemorySink { list: Arc::clone(&self.sent) }),
            ServicesMode::Offline | ServicesMode::Webhook => Box::new(
                WebhookSink::new(Arc::clone(&http), Arc::clone(&self.secrets) as _).with_pause(Arc::new(|_| {})),
            ),
        };
        let services = Services {
            platform,
            http,
            notify,
            timers: Arc::clone(&self.timers) as _,
            steps: self.scripted.then(|| Arc::clone(&self.steps) as _),
            app: lock(&self.app).clone().map(|(app, times)| (Arc::new(app) as _, times)),
        };
        let config = EngineConfig {
            data: self.data.clone(),
            own_folders: vec![self.data.clone(), self.root.join(PROGRAM_FOLDER)],
            resources: None,
            limits_override: Some(*lock(&self.limits)),
            path_var: Some(OsString::new()),
            ctl: self.ctl.clone(),
            console: Some(Box::new(self.console_buffer())),
            cleanup_minutes: *lock(&self.cleanup_minutes),
            ocr: self.ocr.clone(),
            ocr_cap_override: self.ocr_cap,
            menu_run: None,
            menu: None,
            menu_launch: None,
            menu_runtime: None,
            folders_at_start: self.folders_at_start.load(Ordering::SeqCst),
            restarted_after: lock(&self.restarted_after).take(),
            own_version: lock(&self.own_version).clone(),
        };
        let hook = Arc::clone(&self.hook);
        let stop_after: StopAfter = Arc::new(move |transition: &Transition| {
            let mut hook = lock(&hook);
            let state = transition.new.as_str();
            hook.1.push(state.to_string());
            let stop = match &hook.0 {
                Some(StopAt::State(target)) => target == state,
                Some(StopAt::Event(accepts)) => transition.event.as_ref().is_some_and(accepts),
                None => false,
            };
            if stop {
                hook.0 = None;
            }
            stop
        });
        let armed = Arc::clone(&self.faults);
        let persist_faults: PersistFaults = Arc::new(move |record: &JobRecord, transition: &Transition| {
            let armed = lock(&armed);
            armed.as_ref().filter(|(_, applies)| applies(record, transition)).map(|(fault, _)| *fault)
        });
        let (cleanup_done, cleanup_ends) = channel::<()>();
        *lock(&self.cleanup_done) = Some(cleanup_ends);
        let (copy_done, copy_ends) = channel::<String>();
        *lock(&self.copy_done) = Some(copy_ends);
        // A restart loses no refresh end: the old engine's are counted before its receiver goes.
        self.count_refreshes();
        let (refresh_done, refresh_ends) = channel::<String>();
        *lock(&self.refresh_done) = Some(refresh_ends);
        let armed_copy = Arc::clone(&self.copy_fault);
        let copy_with: CopyFn = Arc::new(move |from: &Path, to: &Path| match lock(&armed_copy).clone() {
            Some(copy) => copy(from, to),
            None => fs::copy(from, to),
        });
        let armed_rename = Arc::clone(&self.rename_fault);
        let file_rename: RenameFn = Arc::new(move |from: &Path, to: &Path| {
            let armed = lock(&armed_rename).clone();
            armed.and_then(|rename| rename(from, to)).unwrap_or_else(|| rename_no_replace(from, to))
        });
        let armed_replace = Arc::clone(&self.replace_fault);
        let file_replace: RenameFn = Arc::new(move |from: &Path, to: &Path| {
            let armed = lock(&armed_replace).clone();
            armed.and_then(|replace| replace(from, to)).unwrap_or_else(|| rename_replacing(from, to))
        });
        // Ruling R29.c2c: a lookup round flushes about a dozen files, and where a flush is slow the looks of
        // `TestGuard` run out before the round ends, so a scan waits for the round itself to end. No tool's limit runs
        // yet, so the cap is the harness's longest; a test in `wait` gives up sooner on a round that stands still.
        let waits = Arc::clone(&self.lookups_wait);
        let urls = Arc::clone(&self.lookup_urls);
        let round_wait: RoundWait = Arc::new(move |folder: &Path, end: &Receiver<()>| {
            if waits.load(Ordering::SeqCst) && end.recv_timeout(RUN_UNTIL_CAP * ci_factor()).is_ok() {
                lock(&urls).ended.insert(folder.to_path_buf());
            }
        });
        let (news, jobs) = (Arc::clone(&self.news), self.data.join("jobs"));
        let news_seen: NewsSeenFn = Arc::new(move |job: &str, told: &News| {
            let (work, done, ms) = match told {
                News::Began(work) => (work.clone(), false, None),
                News::Done { work, ms } => (work.clone(), true, *ms),
            };
            let log = fs::read_to_string(jobs.join(job).join("job.log")).unwrap_or_default();
            lock(&news).push(NewsSeen { job: job.to_string(), work, done, ms, log_lines: log.lines().count() });
        });
        let hooks = TestHooks {
            stop_after: Some(stop_after),
            persist_faults: Some(persist_faults),
            cleanup_done: Some(cleanup_done),
            cleanup_period: *lock(&self.cleanup_period),
            copy_done: Some(copy_done),
            copy_with: Some(copy_with),
            file_rename: Some(file_rename),
            file_replace: Some(file_replace),
            round_wait: Some(round_wait),
            look_every: Some(POLL),
            refresh_done: Some(refresh_done),
            news_seen: Some(news_seen),
            agent_seam: lock(&self.agent_seam).clone(),
        };
        let engine = start_until(config, services, hooks).expect("the harness's engine starts");
        *lock(&self.engine) = Some(engine);
    }

    /// Stops the running engine, if any, and joins its threads; a native run still going is stopped as the drop stops
    /// it (Ruling T3-23-c).
    pub(crate) fn stop(&self) {
        #[cfg(windows)]
        if let Some(outcome) = self.stop_native() {
            assert_eq!(outcome, Ok(0), "the harness's native engine stops");
        }
        let engine = lock(&self.engine).take();
        if let Some(engine) = engine {
            engine.stop().expect("the harness's engine stops");
        }
    }

    /// Hands the queued drive events to the `DriveScript`, in order (R22.1). Every other method does this first; a test
    /// that inserts or removes a disc and then waits only through an IPC client calls it itself (PF-1). Def: T22.
    /// Use: T22 to T29.
    pub fn deliver(&self) {
        let queued = std::mem::take(&mut *lock(&self.queued));
        for event in queued {
            match event {
                Queued::Arrive(drive, root) => self.script.arrive(&drive, &root),
                Queued::Remove(drive) => self.script.remove(&drive),
            }
        }
    }

    /// `<root>/volumes/<disc>`, built on first use. The first scenario's name is built from its `disc.json` and
    /// labelled with its `label` (`Harness::new`). Any other name gets `BDMV/index.bdmv` "INDX0200",
    /// `BDMV/PLAYLIST/00800.mpls` "MPLS0200", `BDMV/STREAM/00001.m2ts` of 1000 plus the sum of the name's bytes zero
    /// bytes and `AACS/Unit_Key_RO.inf` the name's bytes, labelled with the name in upper case.
    fn volume(&self, disc: &str) -> PathBuf {
        let root = self.volumes.join(disc);
        if let Some((_, spec)) = self.disc.as_ref().filter(|(name, _)| name == disc) {
            build_volume(&root, spec).unwrap_or_else(|error| panic!("{}: {error}", root.display()));
            self.host.set_label(&root, &label_of(spec));
            return root;
        }
        if !root.join("BDMV").is_dir() {
            let stream = vec![0u8; 1000 + disc.bytes().map(usize::from).sum::<usize>()];
            let files: [(&str, &[u8]); 4] = [
                ("BDMV/index.bdmv", &b"INDX0200"[..]),
                ("BDMV/PLAYLIST/00800.mpls", &b"MPLS0200"[..]),
                ("BDMV/STREAM/00001.m2ts", &stream[..]),
                ("AACS/Unit_Key_RO.inf", disc.as_bytes()),
            ];
            for (path, bytes) in files {
                let path = root.join(path);
                fs::create_dir_all(path.parent().expect("a volume file has a folder")).expect("the volume's folder");
                fs::write(&path, bytes).expect("the volume's file");
            }
        }
        self.host.set_label(&root, &disc.to_ascii_uppercase());
        root
    }

    /// `<root>/volumes/<disc>`, built and labelled as `insert` builds it, so a test can change the disc's files before
    /// it is inserted (review round 1, V10: read-only files, as a disc's are). Def: PR #6 review (V10). Use:
    /// engine_restart.rs.
    pub fn volume_root(&self, disc: &str) -> PathBuf {
        self.volume(disc)
    }

    /// Queues the arrival of the synthetic disc `disc` in `drive`, building `<root>/volumes/<disc>/` and its label on
    /// first use (R22.1). Def: T22. Use: T22 to T29.
    pub fn insert(&self, drive: &str, disc: &str) {
        let root = self.volume(disc);
        lock(&self.queued).push(Queued::Arrive(drive.to_string(), root));
    }

    /// Queues an arrival in `drive` with `root` as given (R22.1). Def: T22. Use: T22 to T29.
    pub fn insert_root(&self, drive: &str, root: &Path) {
        lock(&self.queued).push(Queued::Arrive(drive.to_string(), root.to_path_buf()));
    }

    /// Queues the removal of `drive`'s disc (R22.1). Def: T22. Use: T22 to T29.
    pub fn remove(&self, drive: &str) {
        lock(&self.queued).push(Queued::Remove(drive.to_string()));
    }

    /// Makes every persist that `refused` accepts, asked with the record and the transition about to be written, write
    /// nothing and fail with `PermissionDenied`, "refused by the test", until `allow_persists`, as a refused rename or
    /// a full data volume would (review round 1, V1). It replaces any fault armed before, and holds across `restart`,
    /// so it can be armed for a restart's EngineRestart lines. Def: PR #6 review (V1). Use: owner/tests.rs,
    /// engine_ipc.rs.
    pub fn refuse_persists(&self, refused: impl Fn(&JobRecord, &Transition) -> bool + Send + Sync + 'static) {
        self.deliver();
        *lock(&self.faults) = Some((PersistFault::Refuse, Box::new(refused)));
    }

    /// Makes every persist that `lost` accepts replace state.json and append no transitions line, as a failed append
    /// would, until `allow_persists` (review round 1, V1, RR1-3). It replaces any fault armed before. Def: PR #6 review
    /// (V1). Use: owner/tests.rs.
    pub fn lose_log_lines(&self, lost: impl Fn(&JobRecord, &Transition) -> bool + Send + Sync + 'static) {
        self.deliver();
        *lock(&self.faults) = Some((PersistFault::LoseLogLine, Box::new(lost)));
    }

    /// Lets every persist work again (review round 1, V1). Def: PR #6 review (V1). Use: owner/tests.rs, engine_ipc.rs.
    pub fn allow_persists(&self) {
        self.deliver();
        *lock(&self.faults) = None;
    }

    /// Arms the stop hook for the first transition into `state`, hands the queued drive events to the engine, waits
    /// (60 s cap, 240 s under CI as `ci_factor` says, then panics naming `state` and the states persisted so far) until
    /// the owner stopped after persisting that transition and before running any of its actions, and joins the
    /// engine's threads. The hook also logs every state it sees; when that log, kept since the last `restart` or
    /// `run_until`, already holds `state` (possible only right after `restart`, whose resumed actions start at once),
    /// it stops the engine at once instead. Def: T22. Use: T22 to T29.
    pub fn run_until(&self, state: &str) {
        let passed = {
            let mut hook = lock(&self.hook);
            let passed = hook.1.iter().any(|seen| seen == state);
            if !passed {
                hook.0 = Some(StopAt::State(state.to_string()));
            }
            hook.1.clear();
            passed
        };
        if !passed {
            self.deliver();
            self.wait_for_stop(&format!("run_until({state})"), &format!("into {state}"));
        }
        self.stop();
    }

    /// Arms the stop hook for the first persisted transition whose event `stop` accepts, hands the queued drive events
    /// to the engine, waits as `run_until` does (60 s cap, 240 s under CI, then panics naming `what` and the states
    /// persisted so far) until the owner stopped after persisting that transition and before running any of its
    /// actions, and joins the engine's threads. It has no shortcut for an event seen before it was armed, so a test arms
    /// it before the event can happen. A transition that keeps its state, as a TitleVerifyFailed in Ripping does, can be
    /// stopped at only this way (review round 1, V12). Def: PR #6 review (V12); split into `stop_at_event` and
    /// `stopped_at_event` in phase 3 pull request 6, Task 10. Use: engine_restart.rs.
    pub fn run_until_event(&self, what: &str, stop: impl Fn(&Event) -> bool + Send + Sync + 'static) {
        self.stop_at_event(stop);
        self.stopped_at_event(what);
    }

    /// `run_until_event`'s first half: arms the stop hook for the first persisted transition whose event `stop`
    /// accepts and returns at once, so a test can then send the request that causes the event and wait with
    /// `stopped_at_event`. Def: phase 3 pull request 6, Task 10.
    pub fn stop_at_event(&self, stop: impl Fn(&Event) -> bool + Send + Sync + 'static) {
        let mut hook = lock(&self.hook);
        hook.0 = Some(StopAt::Event(Box::new(stop)));
        hook.1.clear();
    }

    /// `run_until_event`'s second half: hands the queued drive events to the engine, waits as `run_until` does until
    /// the hook `stop_at_event` armed has stopped the owner (panicking naming `what` past the cap), and joins the
    /// engine's threads. Def: phase 3 pull request 6, Task 10.
    pub fn stopped_at_event(&self, what: &str) {
        self.deliver();
        self.wait_for_stop(&format!("run_until_event({what})"), &format!("with {what}"));
        self.stop();
    }

    /// Waits until the armed stop hook has fired (60 s cap, 240 s under CI), then returns; past the cap it disarms the
    /// hook and panics with `<call>: no transition <which> within <cap>; persisted: <states>`.
    fn wait_for_stop(&self, call: &str, which: &str) {
        let cap = RUN_UNTIL_CAP * ci_factor();
        let deadline = Instant::now() + cap;
        loop {
            let (armed, seen) = {
                let hook = lock(&self.hook);
                (hook.0.is_some(), hook.1.clone())
            };
            if !armed {
                return;
            }
            if Instant::now() >= deadline {
                lock(&self.hook).0 = None;
                panic!("{call}: no transition {which} within {cap:?}; persisted: {seen:?}");
            }
            thread::sleep(POLL);
        }
    }

    /// Stops a running engine (`EngineHandle::stop`), drops every pending ManualTimers timer, as a real restart loses
    /// its sleeping threads, and starts a new engine (`start_until`) over the same data folder with the same drive
    /// script, ejector, keep-awake, shares, secrets, a new MemoryIpc, host, RecordedTransport, ScriptedSteps (used
    /// entries stay used) and MemorySink list. The queued drive events are handed over once the old engine has stopped,
    /// so the new engine reads them (R22.9). A native harness's restart panics (Ruling T3-23-c). Def: T22. Use: T22 to
    /// T29.
    pub fn restart(&self) {
        #[cfg(windows)]
        if self.pipe.is_some() {
            panic!("restart is not for a native harness");
        }
        self.stop();
        self.timers.drop_pending();
        {
            let mut hook = lock(&self.hook);
            hook.0 = None;
            hook.1.clear();
        }
        self.deliver();
        self.start();
    }

    /// The content hash of the built volume of `disc`, upper case (spec 5). Def: T22. Use: T22 to T29.
    pub fn fingerprint(&self, disc: &str) -> String {
        self.deliver();
        let files = list_files(&self.volume(disc)).expect("the harness lists its volume");
        content_hash(&files).expect("a synthetic volume has a fingerprint")
    }

    /// Records the lookup answers of `disc`, built as `insert` builds it (T42-R19): its fingerprint URL answers
    /// `discdb_body` with 200, its disc ID URL 404, and each search of its name (the cleaned name, and the tagged one
    /// when the two differ once folded) the merged scenarios' `tmdb-search-empty.json` with 200. A synthetic disc's
    /// lookups are otherwise unrecorded, so this is how a test gives the season's second disc its own TheDiscDB answer.
    /// A scan of `disc` then waits for the status lines of these lookups in place of the scenarios' (Ruling T4-R1):
    /// `dischash`, `discid` when the disc has an ID, its searches, the record `discdb_body` names, and for a show the
    /// season of the disc's name, or the scenarios' seasons when the name gives none. The record and its seasons are
    /// for the test to answer. Def: phase 4 pull request 2.
    pub fn answer_disc(&self, disc: &str, discdb_body: &str) {
        let empty = self.tools.join("tmdb-search-empty.json");
        let empty = fs::read(&empty).unwrap_or_else(|error| panic!("{}: {error}", empty.display()));
        let (fingerprint, mut urls, season) = self.record_disc(disc, (200, discdb_body.as_bytes()), &empty);
        let mut waited = lock(&self.lookup_urls);
        let record = parse_dischash(discdb_body, disc).ok().flatten().and_then(|record| record.tmdb_identity());
        if let Some(record) = record {
            urls.keys.insert(format!("tmdb {}/{}", record.kind.as_str(), record.id));
            if record.kind == TmdbKind::Tv {
                match season {
                    Some(n) => {
                        urls.keys.insert(format!("season-{n}"));
                    }
                    None => {
                        let seasons = waited.scenario.keys.iter().filter(|key| key.starts_with("season-")).cloned();
                        urls.keys.extend(seasons.collect::<Vec<_>>());
                    }
                }
            }
        }
        waited.discs.insert(fingerprint, urls);
    }

    /// Records a TheDiscDB miss for a synthetic disc, built as `insert` builds it: its fingerprint and disc ID URLs
    /// answer 404 and each search of its name (the cleaned name, and the tagged one when the two differ once folded)
    /// answers `search_body` with 200. A scan of `disc` then waits for the status lines of these lookups in place of
    /// the scenarios' (Ruling T4-R1). The record and seasons of what the search finds are for the test to answer, and
    /// unlike `answer_disc`'s the `TestGuard` does not wait for their status lines (`tmdb <kind>/<id>`, `season-<n>`):
    /// in a native harness, where a scan does not wait for the whole round (R29.c2c), a test that reads a part of the
    /// plan made from them must wait for it itself, or answer the record the first round asks with `answer_record`.
    /// Def: phase 4 pull request 3.
    pub fn miss_disc(&self, disc: &str, search_body: &str) {
        let (fingerprint, urls, _) = self.record_disc(disc, (404, b""), search_body.as_bytes());
        lock(&self.lookup_urls).discs.insert(fingerprint, urls);
    }

    /// Records `body` as the 200 answer of `record`'s URL (`record_url`), and from then on every scan waits for that
    /// record's status line, `tmdb <kind>/<id>`, as well (Ruling T4-R1). It is for a record a job's first round asks
    /// that no scenario's `http.json` holds, such as the film a search lists before the show. Answered through `http()`
    /// alone, and with no wait for the whole round (R29.c2c, which a native harness does not have), the scan could
    /// start between the search's line and the record's `000` line, with the round still holding the book; Plan then
    /// counts the book empty (R23.1), names no show and writes no sessions.json, which the Windows runs met (phase 4
    /// pull request 5). A scan of a job whose round never asks `record` waits out the cap. Def: phase 4 pull request 5.
    pub fn answer_record(&self, record: TmdbIdentity, body: &[u8]) {
        self.deliver();
        self.http.answer(&record_url(record), 200, body);
        lock(&self.lookup_urls).records.insert(format!("tmdb {}/{}", record.kind.as_str(), record.id));
    }

    /// `answer_record` for a season: records `body` as the 200 answer of `show`'s season `season` (`season_url`), and
    /// from then on every scan waits for that season's status line, `season-<season>`, as well (Ruling T4-R1). A show's
    /// record alone does not end the round: the seasons it lists are asked next, and without the wait for the whole
    /// round (R29.c2c) a scan started between the record's line and the season's `000` line is planned with the book
    /// counted empty, as `answer_record` tells. Def: phase 4, finding F16.
    pub fn answer_season(&self, show: i64, season: u32, body: &[u8]) {
        self.deliver();
        self.http.answer(&season_url(show, season), 200, body);
        lock(&self.lookup_urls).records.insert(format!("season-{season}"));
    }

    /// `answer_disc`'s and `miss_disc`'s recording: `disc`'s fingerprint URL answers `dischash`, its disc ID URL 404
    /// and each search of its name `search_body`. Gives the fingerprint, the lookups a scan waits for (`dischash`,
    /// `discid` when the disc has an ID, and the searches) and the season its name gives.
    fn record_disc(&self, disc: &str, dischash: (u16, &[u8]), search_body: &[u8]) -> (String, LookupUrls, Option<u32>) {
        self.deliver();
        let root = self.volume(disc);
        let files = list_files(&root).expect("the harness lists its volume");
        let unit_key = unit_key_file(&files).and_then(|key| fs::read(root.join(&key.path)).ok());
        let label = match self.disc.as_ref().filter(|(name, _)| name == disc) {
            Some((_, spec)) => label_of(spec),
            None => disc.to_ascii_uppercase(),
        };
        let meta = disc_meta(&files, &label, unit_key.as_deref(), 0);
        let bdmt = fs::read_to_string(root.join("BDMV/META/DL/bdmt_eng.xml")).ok().and_then(|text| bdmt_name(&text));
        let name = disc_name(bdmt.as_deref(), Some(&label)).expect("the disc has a name");
        let fingerprint = meta.fingerprint.expect("the disc has a fingerprint");
        self.http.answer(&dischash_url(&fingerprint), dischash.0, dischash.1);
        let mut keys = BTreeSet::from(["dischash".to_string()]);
        if let Some(disc_id) = &meta.disc_id {
            self.http.answer(&discid_url(disc_id), 404, b"");
            keys.insert("discid".to_string());
        }
        self.http.answer(&search_url(&name.cleaned), 200, search_body);
        if name.has_tagged_form() {
            self.http.answer(&search_url(&name.tagged), 200, search_body);
        }
        let searches = if name.has_tagged_form() { 2 } else { 1 };
        (fingerprint, LookupUrls { keys, searches }, name.season)
    }

    /// The job folders holding a state.json, sorted (design part 7.3). Def: T22. Use: T22 to T29.
    pub fn job_ids(&self) -> Vec<String> {
        self.deliver();
        let mut ids: Vec<String> = fs::read_dir(self.data.join("jobs"))
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .filter(|entry| entry.path().join("state.json").is_file())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        ids.sort();
        ids
    }

    /// state.json's state as `State::as_str`; "" when no such job (design part 7.3). Def: T22. Use: T22 to T29.
    pub fn state_of(&self, id: &str) -> String {
        self.deliver();
        read_record(&self.job_dir(id)).map(|record| record.state.as_str().to_string()).unwrap_or_default()
    }

    /// The job's state.json (design part 7.3). Def: T22. Use: T22 to T29.
    pub fn record(&self, id: &str) -> JobRecord {
        self.deliver();
        read_record(&self.job_dir(id)).unwrap_or_else(|| panic!("job {id} has no readable state.json"))
    }

    /// The job's transitions.jsonl, every whole line (design part 7.3). Def: T22. Use: T22 to T29.
    pub fn transitions(&self, id: &str) -> Vec<Transition> {
        self.deliver();
        let text = fs::read_to_string(self.job_dir(id).join("transitions.jsonl")).unwrap_or_default();
        let whole = &text[..text.rfind('\n').map_or(0, |end| end + 1)];
        whole
            .lines()
            .map(|line| serde_json::from_str(line).unwrap_or_else(|error| panic!("{line}: {error}")))
            .collect()
    }

    /// Every notification the sink received, in order (design part 8.6). Def: T22. Use: T22 to T29.
    pub fn notifications(&self) -> Vec<Notification> {
        self.deliver();
        lock(&self.sent).clone()
    }

    /// engine.log, or "" when absent (design part 3.5). Def: T22. Use: T22 to T29.
    pub fn engine_log(&self) -> String {
        self.deliver();
        fs::read_to_string(self.data.join("engine.log")).unwrap_or_default()
    }

    /// drives.json as JSON, or Null when absent or unreadable (design part 7.4). Def: T22. Use: T22 to T29.
    pub fn drives_json(&self) -> Value {
        self.deliver();
        fs::read(self.data.join("drives.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(Value::Null)
    }

    /// The scripted step runner (design part 5.2). Def: T22. Use: T22 to T29.
    pub fn steps(&self) -> &ScriptedSteps {
        self.deliver();
        &self.steps
    }

    /// Polls every 20 ms until `done` holds; panics naming `what` once nothing `settle` watches has changed for 10 s,
    /// 40 s under CI (`ci_factor`), and after 60 s, 240 s under CI, in any case. The short cap is not one for the
    /// whole wait: a TV job makes some 50 to 90 tool runs one after another, which at the second a tool can take to
    /// start on a Windows CI runner is more than 40 s for a healthy job. Def: T22. Use: T22 to T29.
    pub fn wait(&self, what: &str, done: impl Fn(&Harness) -> bool) {
        self.deliver();
        let (quiet, most) = (WAIT_CAP * ci_factor(), RUN_UNTIL_CAP * ci_factor());
        if let Err(waited) = waited_for(quiet, most, || thread::sleep(POLL), || self.quiet_marks(), || done(self)) {
            panic!("waited {waited} for {what}");
        }
    }

    /// Returns once the job files, lookup-status.txt among them, notifications, engine.log, drives.json, ejects, step
    /// calls and keep-awake holders are unchanged for 300 ms, or for 2 s while the running engine has a step or lookup
    /// round outstanding (10 s cap). A step can pass 300 ms with no file changing, as a stand-in's first launch does,
    /// and a step that hangs on purpose ends the wait after 2 s (Ruling R24.c1). A running dataset copy or recordings
    /// refresh counts as busy, but what it writes is not watched (design part 7.5), so a test that reads the tuning
    /// root or `tuning_copy` waits with `refreshes(id)` and `!busy()`, on the record's `tuning_copy`, or with
    /// `run_copies`, never on `settle` alone. Def: T22. Use: T22 to T29.
    pub fn settle(&self) {
        self.deliver();
        let cap = Instant::now() + SETTLE_CAP;
        let mut last = self.quiet_marks();
        let mut since = Instant::now();
        while Instant::now() < cap {
            thread::sleep(POLL);
            let marks = self.quiet_marks();
            if marks != last {
                last = marks;
                since = Instant::now();
            } else if since.elapsed() >= QUIET {
                let busy = lock(&self.engine).as_ref().is_some_and(EngineHandle::busy);
                if !busy || since.elapsed() >= BUSY_QUIET {
                    return;
                }
            }
        }
    }

    /// What `settle` watches, as sizes and counts.
    fn quiet_marks(&self) -> Vec<String> {
        let size = |path: PathBuf| fs::metadata(path).map_or(0, |meta| meta.len());
        let mut marks: Vec<String> = fs::read_dir(self.data.join("jobs"))
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .map(|entry| {
                        let dir = entry.path();
                        let name = entry.file_name().to_string_lossy().into_owned();
                        let state = size(dir.join("state.json"));
                        let (lines, log) = (size(dir.join("transitions.jsonl")), size(dir.join("job.log")));
                        // A line more for each lookup asked: all that changes while a scan waits for its round.
                        let lookups = size(dir.join("lookup-status.txt"));
                        format!("{name} {state} {lines} {log} {lookups}")
                    })
                    .collect()
            })
            .unwrap_or_default();
        marks.sort();
        marks.push(format!(
            "{} {} {} {} {} {}",
            lock(&self.sent).len(),
            size(self.data.join("engine.log")),
            size(self.data.join("drives.json")),
            self.ejector.calls().len(),
            self.steps.calls().len(),
            self.awake.holders()
        ));
        marks
    }

    /// The data folder (design part 3.5). Def: T22. Use: T22 to T29.
    pub fn data(&self) -> &Path {
        self.deliver();
        &self.data
    }

    /// The staging root (spec 7). Def: T22. Use: T22 to T29.
    pub fn staging(&self) -> &Path {
        self.deliver();
        &self.staging
    }

    /// The movies root, `<root>/library/Movies` (spec 7). Def: T22. Use: T22 to T29.
    pub fn library(&self) -> &Path {
        self.deliver();
        &self.library
    }

    /// The Shows folder, `<root>/library/shows`: `tv_root` and made for a harness of `with_shows`, never made
    /// otherwise (phase 4 design part 7.1, T42-R19). Def: phase 4 pull request 2.
    pub fn shows(&self) -> PathBuf {
        self.deliver();
        self.shows.clone()
    }

    /// `<data>/jobs/<id>` (design part 7.1). Def: T22. Use: T22 to T29.
    pub fn job_dir(&self, id: &str) -> PathBuf {
        self.deliver();
        self.data.join("jobs").join(id)
    }

    /// The ejector, shared by every engine the harness starts (design part 4.2). Def: T22. Use: T22 to T29.
    pub fn ejector(&self) -> &RecordingEjector {
        self.deliver();
        &self.ejector
    }

    /// The keep-awake (design part 4.2). Def: T22. Use: T22 to T29.
    pub fn awake(&self) -> &CountingKeepAwake {
        self.deliver();
        &self.awake
    }

    /// The shares (design part 4.2). Def: T22. Use: T22 to T29.
    pub fn shares(&self) -> &FakeShares {
        self.deliver();
        &self.shares
    }

    /// The secrets, shared by every engine the harness starts (design part 4.2). Def: PR #14 review round 1 (R24).
    /// Use: PR #14 review round 1 (R24).
    pub fn secrets(&self) -> &MemorySecrets {
        self.deliver();
        &self.secrets
    }

    /// The host, shared by every engine the harness starts (design part 4.2). It comes as its `Arc`, so an `on_spawn`
    /// action can hold it and move its clock (PR #14 review round 1, R20). Def: T22. Use: T22 to T29.
    pub fn host(&self) -> &Arc<FakeHost> {
        self.deliver();
        &self.host
    }

    /// The tasks in Task Scheduler, of which the engine's is there and switched on until a test says otherwise.
    /// Def: the desktop app's engine part, task 10. Use: the same.
    pub fn autostart(&self) -> &FakeAutostart {
        &self.autostart
    }

    /// The lookups' recorded transport (design part 8.1). Def: T22. Use: T22 to T29.
    pub fn http(&self) -> &RecordedTransport {
        self.deliver();
        &self.http
    }

    /// The manual timers (design part 5.2). Def: T22. Use: T22 to T29.
    pub fn timers(&self) -> &ManualTimers {
        self.deliver();
        &self.timers
    }

    /// One cleanup pass through `Msg::Cleanup`; returns when the pass ends, and panics after 10 s times `ci_factor()`
    /// (design part 5.9). Def: T4-11. Use: T4-11.
    pub fn run_cleanup(&self) {
        self.deliver();
        let ends = lock(&self.cleanup_done);
        let ends = ends.as_ref().expect("an engine has started");
        while ends.try_recv().is_ok() {}
        lock(&self.engine).as_ref().expect("an engine runs").cleanup_now();
        let cap = WAIT_CAP * ci_factor();
        if ends.recv_timeout(cap).is_err() {
            panic!("run_cleanup: the pass did not end within {} s", cap.as_secs());
        }
    }

    /// One ask for room straight to the owner thread, as a short job's thread asks (design part 9.5): `for_job` asks on
    /// the volume of the harness's staging root. With `abandoned`, the ask was given up before the owner saw it, as an
    /// asker does at a stop or after its limit. The ask's free room is the highest there is, so no `NoGain` hold
    /// refuses it. Gives the job the owner granted, None for no grant; panics when no answer comes within 10 s times
    /// `ci_factor()`. Def: T35-13 fix round 1. Use: T35-13. Changed: T35-E32.
    pub fn ask_room(&self, for_job: &str, abandoned: bool) -> Option<String> {
        self.ask_room_reading(for_job, abandoned, u64::MAX)
    }

    /// `ask_room` for an asker whose short check read `free` bytes free (ruling T35-E32). Def: T35-E32.
    /// Use: T35-E32.
    pub fn ask_room_reading(&self, for_job: &str, abandoned: bool, free: u64) -> Option<String> {
        let volume = self.staging_volume();
        self.ask_room_on(for_job, abandoned, free, &volume)
    }

    /// `ask_room_reading` on the volume of the staging root `root`, which the fake shares may count as a volume of its
    /// own (ruling T35-E32). Def: T35-E32. Use: T35-E32.
    pub fn ask_room_at(&self, for_job: &str, root: &str) -> Option<String> {
        let volume = volume_of(self.shares.as_ref(), root);
        self.ask_room_on(for_job, false, u64::MAX, &volume)
    }

    fn ask_room_on(&self, for_job: &str, abandoned: bool, free: u64, volume: &str) -> Option<String> {
        self.deliver();
        let ask = Ask::new();
        if abandoned {
            assert!(ask.abandon());
        }
        let answer = lock(&self.engine).as_ref().expect("an engine runs").ask_room(for_job, volume, free, ask);
        let cap = WAIT_CAP * ci_factor();
        answer.recv_timeout(cap).expect("the owner answers an ask for room").map(|grant| grant.job)
    }

    /// What the steps said of their long work so far, in order, for the expected times.
    pub fn news(&self) -> Vec<NewsSeen> {
        self.deliver();
        lock(&self.news).clone()
    }

    /// Tells the owner thread `news` of `job`, as its step handed at `generation` would.
    #[cfg(test)]
    pub(crate) fn pace_news(&self, job: &str, generation: u64, news: News) {
        self.deliver();
        lock(&self.engine).as_ref().expect("an engine runs").pace_news(job, generation, news);
    }

    /// Tells the owner, as an asker does, how the early deletion of `job`'s rip on the harness's staging volume ended
    /// (ruling T35-E32): with `no_gain` Some(free) a deletion that freed nothing and left `free` bytes, otherwise a
    /// deletion that succeeded. Def: T35-E32. Use: T35-E32.
    pub fn room_done(&self, job: &str, no_gain: Option<u64>) {
        self.deliver();
        let end = no_gain.map_or(RoomEnd::Deleted, |free| RoomEnd::NoGain { free });
        let volume = self.staging_volume();
        lock(&self.engine).as_ref().expect("an engine runs").room_done(&volume, job, end);
    }

    /// The volume of the harness's staging root.
    fn staging_volume(&self) -> String {
        volume_of(self.shares.as_ref(), &self.staging.display().to_string())
    }

    /// The tuning root, `<root>/tuning` (spec 7, design part 7.5). Def: T5-19. Use: T5-19, T5-20, T5-22.
    pub fn tuning(&self) -> &Path {
        self.deliver();
        &self.tuning
    }

    /// Starts a copy for every job whose state.json holds `tuning_copy: pending` (`Msg::TuningCopy`) and returns once
    /// that many copy attempts have ended, the ids in the order they ended; panics after 10 s times `ci_factor()` per
    /// attempt (design part 7.5). Def: T5-19. Use: T5-19, T5-20.
    pub fn run_copies(&self) -> Vec<String> {
        self.deliver();
        let ids = self.job_ids();
        let count = ids.iter().filter(|id| self.record(id).tuning_copy == Some(TuningCopy::Pending)).count();
        let ends = lock(&self.copy_done);
        let ends = ends.as_ref().expect("an engine has started");
        while ends.try_recv().is_ok() {}
        lock(&self.engine).as_ref().expect("an engine runs").copy_now();
        let cap = WAIT_CAP * ci_factor();
        (0..count)
            .map(|_| match ends.recv_timeout(cap) {
                Ok(id) => id,
                Err(_) => panic!("run_copies: no copy ended within {} s", cap.as_secs()),
            })
            .collect()
    }

    /// The id of the next copy attempt to end, which may be one that ended before the call (every attempt's end is
    /// queued, a failed one's too); panics after 10 s times `ci_factor()`. Def: T5-19. Use: T5-19, T5-20.
    pub fn wait_copy(&self) -> String {
        self.deliver();
        let ends = lock(&self.copy_done);
        let ends = ends.as_ref().expect("an engine has started");
        let cap = WAIT_CAP * ci_factor();
        match ends.recv_timeout(cap) {
            Ok(id) => id,
            Err(_) => panic!("wait_copy: no copy ended within {} s", cap.as_secs()),
        }
    }

    /// How many refreshes of the job `id`'s tuning recordings have ended over every engine this harness started
    /// (`TestHooks::refresh_done`; design part 7.5). Def: T5-20. Use: T5-20, T5-22.
    pub fn refreshes(&self, id: &str) -> usize {
        self.deliver();
        self.count_refreshes();
        lock(&self.refreshed).get(id).copied().unwrap_or(0)
    }

    /// Counts into `refreshed` every refresh end the running engine's receiver holds.
    fn count_refreshes(&self) {
        let ends = lock(&self.refresh_done);
        let Some(ends) = ends.as_ref() else { return };
        let mut refreshed = lock(&self.refreshed);
        while let Ok(id) = ends.try_recv() {
            *refreshed.entry(id).or_insert(0) += 1;
        }
    }

    /// Puts `copy` in place of `fs::copy` in every copy of this harness's engines, from the next copy on (Review Focus
    /// 1). Def: T5-19. Use: T5-19.
    pub fn copy_with(&self, copy: impl Fn(&Path, &Path) -> io::Result<u64> + Send + Sync + 'static) {
        *lock(&self.copy_fault) = Some(Arc::new(copy));
    }

    /// Puts `rename` before every rename File makes into a title's final path (the partial file's, and a library file
    /// put back), from the next rename on (ruling T32-E22): Some is that rename's result, and None renames with
    /// `rename_no_replace`. Def: T32-E22. Use: T32-E22.
    pub fn file_rename_with(&self, rename: impl Fn(&Path, &Path) -> Option<io::Result<()>> + Send + Sync + 'static) {
        *lock(&self.rename_fault) = Some(Arc::new(rename));
    }

    /// Puts `replace` before every replacing rename File makes over the job's own file at a title's final path, from
    /// the next one on (ruling T33-R5): Some is that rename's result, and None renames with `rename_replacing`.
    /// Def: T33-10.
    pub fn file_replace_with(&self, replace: impl Fn(&Path, &Path) -> Option<io::Result<()>> + Send + Sync + 'static) {
        *lock(&self.replace_fault) = Some(Arc::new(replace));
    }

    /// The limits the next `start` passes as `EngineConfig.limits_override`, so a test calls it and then `restart()`
    /// before it inserts a disc. A limit a healthy run must stay under (`no_line`, `exit_wait`, `header`, `scan`) is
    /// never set below 2 s times `ci_factor()` (T35-E5). Def: T35-E5. Use: T35-E5.
    pub fn set_limits(&self, limits: Limits) {
        *lock(&self.limits) = limits;
    }

    /// The seam the next `start` gives MakeMenuMap in place of the native one (agent mode's engine step), so a test
    /// calls it and then `restart()` before it inserts a disc; for example `plain_user_starter` with stand-in programs
    /// and a HOME under the test's own folder. Def: the engine step's task 7.
    pub fn set_agent_seam(&self, seam: AgentSeam) {
        *lock(&self.agent_seam) = Some(seam);
    }

    /// From the next `start`, an engine that starts the desktop app and keeps it open with `times`: the app is the fake
    /// returned here, which does not run yet, so a test calls this and then `restart()`. Without it an engine starts
    /// none. Def: the desktop app's engine part, task 5.
    pub fn use_app(&self, times: AppTimes) -> FakeApp {
        let app = FakeApp::new();
        *lock(&self.app) = Some((app.clone(), times));
        app
    }

    /// Makes the next `start` wrap the fake shares in `Bounded::new(.., limit)`, as the native engine wraps its
    /// connector with `SHARE_CALL_LIMIT`, so a test calls it and then `restart()` before it inserts a disc. A test
    /// gives a short limit, never the real 30 s. `shares` still gives the fake (T35-R16). Def: T35-6. Use: T35-6.
    pub fn set_share_limit(&self, limit: Duration) {
        *lock(&self.share_limit) = Some(limit);
    }

    /// The share connector `start` gives the engine: the fake shares, in a `Bounded` when `set_share_limit` gave one.
    fn engine_shares(&self) -> Arc<dyn ShareConnector> {
        let shares: Arc<dyn ShareConnector> = Arc::clone(&self.shares) as _;
        match *lock(&self.share_limit) {
            Some(limit) => Arc::new(Bounded::new(shares, limit)),
            None => shares,
        }
    }

    /// From the next `start`, `cleanup_minutes: Some(1)` with its period replaced by `period` (design part 5.9).
    /// Def: T4-11. Use: T4-11.
    pub fn schedule_cleanup(&self, period: Duration) {
        *lock(&self.cleanup_minutes) = Some(1);
        *lock(&self.cleanup_period) = Some(period);
    }

    /// From the next `start`, `folders_at_start: true` (EP-R24): each engine looks at its folders after its start, as a
    /// native one does. Def: the desktop app's engine part, task 13. Use: the same.
    pub fn check_folders_at_start(&self) {
        self.folders_at_start.store(true, Ordering::SeqCst);
    }

    /// The running engine's busy flag (Ruling R24.c1; a running cleanup pass, dataset copy or recordings refresh
    /// counts, design parts 5.9 and 7.5); false when no engine runs. Def: T4-11. Use: T4-11.
    pub fn busy(&self) -> bool {
        lock(&self.engine).as_ref().is_some_and(EngineHandle::busy)
    }

    /// Waits until at least one timer is pending, then runs and drops every pending timer (design part 5.2). A
    /// transition is persisted before its actions run and StartTimer is one of them, so a test that fires as soon as
    /// it sees the state could otherwise find no timer and leave the job waiting for good (Ruling R29.c2a). Panics
    /// when no timer becomes pending within 10 s, 40 s under CI (`ci_factor`). Def: T22. Use: T22 to T29.
    pub fn fire_timers(&self) {
        self.fire_timers_within(WAIT_CAP * ci_factor());
    }

    /// `fire_timers` with its own time limit.
    pub(crate) fn fire_timers_within(&self, cap: Duration) {
        self.deliver();
        let deadline = Instant::now() + cap;
        while self.timers.pending().is_empty() {
            if Instant::now() >= deadline {
                panic!("fire_timers: no timer became pending within {cap:?}");
            }
            thread::sleep(POLL);
        }
        self.timers.fire_all();
    }

    /// The merged scenario folder, `<root>/tools`, holding the tool copies (design part 12.2). Def: T23. Use: T23 to
    /// T29.
    pub fn tools(&self) -> &Path {
        self.deliver();
        &self.tools
    }

    /// Whether a scan waits for the end of the job's first lookup round and for the recorded lookups' files, true by
    /// default (R23.2, R29.c2c). Def: T23. Use: T23 to T29.
    pub fn scan_waits_for_lookups(&self, wait: bool) {
        self.deliver();
        self.lookups_wait.store(wait, Ordering::SeqCst);
    }

    /// From the next `start`: `OfflineTransport` and a `WebhookSink` over the harness's secrets with a no-op pause
    /// (Ruling T4-R16). Def: T4-12. Use: T4-12.
    pub fn use_offline_services(&self) {
        self.deliver();
        *lock(&self.services) = ServicesMode::Offline;
    }

    /// From the next `start`: the harness's `RecordedTransport` and a `WebhookSink` over its secrets with a no-op
    /// pause, so `http().posts()` holds the deliveries and `notifications()` stays empty. Def: T4-12. Use: T4-12, T4-18.
    pub fn use_webhook_sink(&self) {
        self.deliver();
        *lock(&self.services) = ServicesMode::Webhook;
    }

    /// A clone of the harness's `MemoryConnector`, which connects an IPC client to the running engine (design part
    /// 9.1). Def: T26. Use: T26, T28.
    pub fn client(&self) -> MemoryConnector {
        self.deliver();
        lock(&self.ipc).1.clone()
    }

    /// Everything the engines of this harness wrote to their console writer (`EngineConfig.console`), as text (design
    /// part 3.5). Def: T3-10. Use: T3-10, T3-23.
    pub fn console_text(&self) -> String {
        self.deliver();
        String::from_utf8_lossy(&lock(&self.console)).into_owned()
    }

    /// Makes the console writer of every engine of this harness, the running one's included, take no output until
    /// `release_console`: each `write` waits, as on a conhost console with a selection, a mark or Pause (review round
    /// 1 of pull request 3, V5). Def: PR #14 review round 1 (V5). Use: PR #14 review round 1 (V5).
    pub fn hold_console(&self) {
        self.deliver();
        *lock(&self.console_hold.0) = true;
    }

    /// Lets every console writer `hold_console` stopped write again (review round 1 of pull request 3, V5). The drop
    /// calls it before it stops the engine. Def: PR #14 review round 1 (V5). Use: PR #14 review round 1 (V5).
    pub fn release_console(&self) {
        self.deliver();
        self.unhold_console();
    }

    /// `release_console` without its `deliver`, for the drop.
    fn unhold_console(&self) {
        let (held, released) = &*self.console_hold;
        *lock(held) = false;
        released.notify_all();
    }

    /// A console writer over this harness's console buffer and hold (`EngineConfig.console`).
    fn console_buffer(&self) -> ConsoleBuffer {
        ConsoleBuffer { buffer: Arc::clone(&self.console), hold: Arc::clone(&self.console_hold) }
    }

    /// The running engine's `EngineHandle::shutdown_handle`. Def: T3-10. Use: T3-10.
    pub fn shutdown_handle(&self) -> ShutdownHandle {
        self.deliver();
        lock(&self.engine).as_ref().expect("an engine runs").shutdown_handle()
    }

    /// The running engine's `EngineHandle::wait_for_exit(Some(timeout))`; true when no engine runs. Def: T3-10.
    /// Use: T3-10.
    pub fn wait_for_exit(&self, timeout: Duration) -> bool {
        self.deliver();
        lock(&self.engine).as_ref().is_none_or(|engine| engine.wait_for_exit(Some(timeout)))
    }

    /// Makes the next `start`, and that one only, an engine that follows a crash with `code`
    /// (`EngineConfig.restarted_after`). Def: the installer's watcher, task 3. Use: the same.
    pub fn restarted_after(&self, code: &str) {
        self.deliver();
        *lock(&self.restarted_after) = Some(code.to_string());
    }

    /// From the next `start`, the engine takes `version` for its own when it looks for a new one
    /// (`EngineConfig.own_version`). Def: the notice about new versions, task 3. Use: the same.
    pub fn own_version(&self, version: Option<&str>) {
        *lock(&self.own_version) = version.map(str::to_string);
    }

    /// Makes the running engine's drives' thread panic at its next look, once. After it the engine ends by itself, so a
    /// test then calls `ended`, since `restart` and the drop take the panic for a failed test. Def: the installer's
    /// watcher, task 2. Use: the same, task 4.
    pub fn fail_drives(&self) {
        self.deliver();
        self.drives_fail.store(true, Ordering::SeqCst);
    }

    /// Tells the running engine that its clients' thread failed, as that thread does; it goes on all the same. Def: the
    /// installer's watcher, task 2. Use: the same.
    pub fn clients_failed(&self) {
        lock(&self.engine).as_ref().expect("an engine runs").part_failed("the clients' thread");
    }

    /// Waits until the running engine has ended without `EngineHandle::stop` (20 s cap, 80 s under CI), then gives its
    /// `stop_asked` and what `stop` gave. No engine runs after it. Def: the installer's watcher, task 2. Use: the same,
    /// task 4.
    pub fn ended(&self) -> (bool, Result<(), String>) {
        let cap = 2 * WAIT_CAP * ci_factor();
        assert!(self.wait_for_exit(cap), "the engine did not end within {cap:?}");
        let engine = lock(&self.engine).take().expect("an engine ran");
        let asked = engine.stop_asked();
        (asked, engine.stop().map_err(|error| error.to_string()))
    }

    /// Registers `action` to run once, before the first spawn whose arguments hold every one of `needles`, each as a
    /// substring of some argument (as the stand-ins match theirs), and then lets that spawn go ahead (design part
    /// 12.2). Only `new`'s `TestGuard` runs the actions. Def: T24. Use: T24.
    pub fn on_spawn(&self, needles: &[&str], action: impl Fn() + Send + Sync + 'static) {
        self.deliver();
        let needles = needles.iter().map(|needle| needle.to_string()).collect();
        lock(&self.spawn_hooks).push((needles, Some(Box::new(action))));
    }

    /// Makes the tool of the next spawn whose arguments hold every one of `needles` one that cannot be ended (`Stuck`).
    /// Whether a `makemkvcon` is listed as running stays the test's own to say (`host().set_running`). The harness's
    /// end lets the tool go. Only `new`'s `TestGuard` does it. Def: T35-R31. Use: the same.
    pub fn cannot_end(&self, needles: &[&str]) -> Stuck {
        self.deliver();
        let stuck = Stuck::default();
        let needles = needles.iter().map(|needle| needle.to_string()).collect();
        lock(&self.stuck).push((Some(needles), stuck.clone()));
        stuck
    }

    /// Every `Spawn` the harness's `TestGuard` saw, in order (design part 12.2): the stand-in tools' and the relay's
    /// `lazymkvctl`. Empty for `new_scripted`, whose guard is not a `TestGuard`. Def: T3-22. Use: T3-22.
    pub fn spawns(&self) -> Vec<Spawn> {
        self.deliver();
        lock(&self.spawns).clone()
    }
}

#[cfg(windows)]
impl Harness {
    /// A harness whose engine is the Windows binary's own start, `native::run_with`, on a thread (design parts 3.1
    /// to 3.8; Ruling W27). The stand-ins, scenarios and settings are `new`'s; the data folder is made again through
    /// `protect_data_folder` with the same settings.json and last-version.txt (Ruling T3-23-b). `run_with` gets
    /// `["--data", <data>]`, a buffer of its own for standard error, and `NativeOptions { mutex: Global\<the pipe's
    /// name after \\.\pipe\>, pipe, drives: the harness's SharedDrives, ejector: its RecordingEjector with removals,
    /// processes: its TestGuard, secrets: its MemorySecrets, http: its recorded transport, console: its console buffer,
    /// console_stop: a closure that keeps the handler, token: None, program_data_var: None, .. }`; `notify`: a
    /// `MemorySink` over the harness's list, so `notifications()` reads it; `cleanup_minutes`: None. It looks at its
    /// folders after the start, as the binary does. The real WinHost, WinKeepAwake and share connector run, and
    /// Windows' Task Scheduler is asked, so `host()`, `awake()`, `shares()` and `autostart()` are not this engine's. It
    /// returns once a client through `pipe_client()` has read its snapshot line (60 s cap, 240 s under continuous
    /// integration, CI), and panics with `run_with`'s standard error when `run_with` returned first. `restart`,
    /// `run_until` and `run_until_event` are not for it. Native harnesses of one test process run one at a time
    /// (`NativeSlot`): the real WinHost shows S55 every running `makemkvcon64`, another native harness's stand-in
    /// included, so it first waits until no other is alive.
    /// Def: T3-23; T4-17. Use: T3-23, T4-17.
    pub fn new_native(fake_tool: &Path, scenarios: &[&str], settings: Value, pipe: &str) -> Harness {
        Harness::native_with(fake_tool, scenarios, settings, pipe, |_, _| {})
    }

    /// `new_native`, except that `NativeOptions.notify` is None, so the binary builds its own `WebhookSink` over the
    /// harness's `MemorySecrets` and recorded transport (design part 8.6; W26 replaced); its waits are real, so a test
    /// answers the webhook 2xx. Def: T4-17. Use: T4-17.
    pub fn new_native_with_webhook_sink(fake_tool: &Path, scenarios: &[&str], settings: Value, pipe: &str) -> Harness {
        Harness::native_with(fake_tool, scenarios, settings, pipe, |_, options| options.notify = None)
    }

    /// `new_native` with a fake desktop app, returned beside it, as `NativeOptions.app`. With `background` the engine
    /// gets `--no-window` too, which hides no window here. Def: the desktop app's engine part, task 5.
    pub fn new_native_with_app(
        fake_tool: &Path,
        scenarios: &[&str],
        settings: Value,
        pipe: &str,
        background: bool,
    ) -> (Harness, FakeApp) {
        let app = FakeApp::new();
        let given = app.clone();
        let harness = Harness::native_with(fake_tool, scenarios, settings, pipe, move |args, options| {
            options.app = Some(Arc::new(given));
            options.hide_window = Some(Box::new(|| {}));
            if background {
                args.push("--no-window".to_string());
            }
        });
        (harness, app)
    }

    /// `new_native`'s body; `change` may change the arguments and the options before the start.
    fn native_with(
        fake_tool: &Path,
        scenarios: &[&str],
        settings: Value,
        pipe: &str,
        change: impl FnOnce(&mut Vec<String>, &mut NativeOptions),
    ) -> Harness {
        let slot = NativeSlot::take();
        let mut harness = Harness::prepared(fake_tool, scenarios, settings, false);
        harness.native_slot = Some(slot);
        let name = pipe.strip_prefix(r"\\.\pipe\").unwrap_or_else(|| panic!("{pipe} is not a pipe's name"));
        let mutex = format!(r"Global\{name}");
        harness.pipe = Some(pipe.to_string());
        // Ruling T3-23-b: a folder the test process made need not be owned by Administrators, which
        // `protect_data_folder` requires, so it makes the folder itself.
        let settings_file = harness.data.join("settings.json");
        let written = fs::read(&settings_file).expect("the harness reads data/settings.json");
        fs::remove_dir_all(&harness.data).expect("the harness removes the data folder it made");
        let sid = own_token().expect("the harness reads its own token").user_sid;
        protect_data_folder(&harness.data, &sid).unwrap_or_else(|text| panic!("the harness's data folder: {text}"));
        fs::write(&settings_file, written).expect("the harness writes data/settings.json again");
        note_version(&harness.data);
        let drives = harness.shared_drives();
        let kept = Arc::clone(&harness.console_handler);
        let console_stop = move |handler: Box<dyn Fn() + Send + Sync>| -> io::Result<()> {
            *lock(&kept) = Some(handler);
            Ok(())
        };
        let mut options = NativeOptions {
            mutex,
            pipe: pipe.to_string(),
            drives: Some(Box::new(drives)),
            ejector: Some(Arc::clone(&harness.ejector) as _),
            processes: Some(Arc::clone(&harness.processes)),
            secrets: Some(Arc::clone(&harness.secrets) as _),
            http: Some(Arc::clone(&harness.http) as _),
            notify: Some(Box::new(MemorySink { list: Arc::clone(&harness.sent) })),
            console: Some(Box::new(harness.console_buffer())),
            console_stop: Some(Box::new(console_stop)),
            token: None,
            program_data_var: None,
            cleanup_minutes: None,
            hide_window: None,
            app: None,
        };
        let mut args = vec!["--data".to_string(), harness.data.display().to_string()];
        change(&mut args, &mut options);
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let mut err = ConsoleBuffer { buffer: Arc::clone(&stderr), hold: ConsoleHold::default() };
        let run = thread::spawn(move || run_with(&args, &mut err, options));
        *lock(&harness.native) = Some(run);
        harness.wait_for_snapshot(&stderr);
        harness
    }

    /// The real pipe client of this harness's pipe (design part 3.3). Def: T3-23. Use: T3-23.
    pub fn pipe_client(&self) -> PipeConnector {
        self.deliver();
        PipeConnector::new(self.pipe.as_deref().expect("pipe_client is for a native harness"))
    }

    /// Calls the console handler `run_with` installed, as Ctrl+C would (design part 3.8; Ruling W19); panics when
    /// none was installed. Def: T3-23. Use: T3-23.
    pub fn console_stop_event(&self) {
        self.deliver();
        let handler = lock(&self.console_handler);
        let handler = handler.as_ref().expect("run_with installed a console handler");
        handler();
    }

    /// Waits for `run_with` to return (60 s cap, 240 s under CI) and gives its exit code; the drop then has nothing
    /// to stop (Ruling T3-23-c). Def: T3-23. Use: T3-23.
    pub fn native_exit(&self) -> i32 {
        self.deliver();
        let run = lock(&self.native).take().expect("a native run is left to wait for");
        match join_native(run) {
            Ok(Ok(code)) => code,
            Ok(Err(payload)) => panic::resume_unwind(payload),
            Err(run) => {
                *lock(&self.native) = Some(run);
                panic!("native_exit: run_with did not return within {:?}", RUN_UNTIL_CAP * ci_factor());
            }
        }
    }

    /// `new_native`'s wait: a helper thread connects through `pipe_client()`, sleeping 20 ms after each `NotRunning`,
    /// and sends the first line it reads; a snapshot ends the wait (60 s cap, 240 s under CI). When `run_with` returns
    /// first it panics with `stderr`, what `run_with` wrote to its standard error.
    fn wait_for_snapshot(&self, stderr: &Mutex<Vec<u8>>) {
        let cap = RUN_UNTIL_CAP * ci_factor();
        let deadline = Instant::now() + cap;
        let connector = self.pipe_client();
        let (send, first) = channel();
        thread::spawn(move || {
            let line = loop {
                match connector.connect() {
                    Ok(mut stream) => {
                        let mut line = String::new();
                        break stream.reader.read_line(&mut line).map(|_| line).map_err(|error| error.to_string());
                    }
                    Err(ConnectError::NotRunning) if Instant::now() < deadline => thread::sleep(POLL),
                    Err(error) => break Err(format!("the client could not connect: {error:?}")),
                }
            };
            let _ = send.send(line);
        });
        loop {
            if let Ok(line) = first.try_recv() {
                match line {
                    Ok(line) if line.contains(r#""type":"snapshot""#) => return,
                    other => panic!("new_native: the pipe's first line is not a snapshot: {other:?}"),
                }
            }
            let returned = lock(&self.native).take_if(|run| run.is_finished());
            if let Some(run) = returned {
                let code = run.join().map_err(|payload| panic_text(payload.as_ref()));
                let text = String::from_utf8_lossy(&lock(stderr)).into_owned();
                panic!("new_native: run_with returned {code:?} before the pipe answered; its standard error: {text}");
            }
            assert!(Instant::now() < deadline, "new_native: no snapshot through the pipe within {cap:?}");
            thread::sleep(POLL);
        }
    }

    /// Ruling T3-23-c: a native run still going gets a forced `shutdown` through the pipe (a connect that finds no
    /// engine skips it), held open until the run ends, and its thread is joined (60 s cap, 240 s under CI). Its exit
    /// code, or why there is none; None when no native run is left.
    fn stop_native(&self) -> Option<Result<i32, String>> {
        let run = lock(&self.native).take()?;
        let mut client = None;
        if !run.is_finished() {
            if let Ok(mut stream) = self.pipe_client().connect() {
                let request = json!({"v": PROTOCOL_VERSION, "type": "shutdown", "id": 1, "payload": {"force": true}});
                let _ = writeln!(stream.writer, "{request}");
                let _ = stream.writer.flush();
                client = Some(stream);
            }
        }
        let outcome = match join_native(run) {
            Ok(Ok(code)) => Ok(code),
            Ok(Err(payload)) => Err(format!("run_with panicked: {}", panic_text(payload.as_ref()))),
            Err(_) => Err(format!("run_with did not return within {:?}", RUN_UNTIL_CAP * ci_factor())),
        };
        drop(client);
        Some(outcome)
    }
}

/// Polls `run` every 20 ms until it has finished (60 s cap, 240 s under CI) and joins it; past the cap, Err hands it
/// back unjoined.
#[cfg(windows)]
fn join_native(run: JoinHandle<i32>) -> Result<thread::Result<i32>, JoinHandle<i32>> {
    let deadline = Instant::now() + RUN_UNTIL_CAP * ci_factor();
    while !run.is_finished() {
        if Instant::now() >= deadline {
            return Err(run);
        }
        thread::sleep(POLL);
    }
    Ok(run.join())
}

/// The limits a harness starts with (`set_limits` gives others): none may end a healthy run. 10 s, four times that
/// under CI (`ci_factor`), because the clocks of a run go on while a shared runner stands still, which one did for 22 s
/// on 2026-12-27. A test that waits until a limit ends a run sets a shorter one.
pub fn patient_limits() -> Limits {
    let patient = Duration::from_secs(10) * ci_factor();
    Limits {
        header: patient,
        scan: patient,
        exit_wait: patient,
        after_kill: Duration::from_millis(50),
        kill_wait: patient,
        stall: patient,
        no_line: patient,
        read_error_rate: 20,
        read_errors: patient,
    }
}

impl Harness {
    /// Each job's state and message, and what its tools wrote on standard error (`<out>.stderr` in the job folder),
    /// one file at a time with its path in that folder. `drop` prints it when the test failed, as the job folders go
    /// with the harness. It reads files only and never panics, since a panic in `drop` would end the whole test program.
    pub fn failure_report(&self) -> String {
        let mut report = String::new();
        for job in entries(&self.data.join("jobs")) {
            let id = job.file_name().unwrap_or_default().to_string_lossy().into_owned();
            match read_record(&job) {
                Some(record) => report += &format!("{id}: {}, {:?}\n", record.state.as_str(), record.message),
                None => report += &format!("{id}: no readable state.json\n"),
            }
            let mut folders = vec![job.clone()];
            while let Some(folder) = folders.pop() {
                for path in entries(&folder) {
                    if path.is_dir() {
                        folders.push(path);
                    } else if path.extension().is_some_and(|extension| extension == "stderr") {
                        let said = String::from_utf8_lossy(&fs::read(&path).unwrap_or_default()).into_owned();
                        let name = path.strip_prefix(&job).unwrap_or(&path).display();
                        if !said.trim().is_empty() {
                            report += &format!("  {name}: {}\n", said.trim_end());
                        }
                    }
                }
            }
        }
        report
    }

    /// Says that this test itself puts `name` right below the data folder, so that `drop` does not take it for the
    /// engine's (TS-R27). Def: the installer's tasks, task 7. Use: the same.
    pub fn puts(&self, name: &str) {
        lock(&self.put).push(name.to_string());
    }
}

/// The names right below the engine's data folder `data` that the uninstaller does not know (TS-R27): neither in
/// `DATA_FILES` or `DATA_FOLDERS`, nor a half-written copy of one of those files. Outside Windows agent mode has its
/// two folders there too, which are in the user's own folder on Windows. Def: the installer's tasks, task 7. Use: the
/// same.
pub fn not_on_the_list(data: &Path) -> Vec<String> {
    let known = |name: &str| {
        DATA_FILES.contains(&name.strip_suffix(TEMP_SUFFIX).unwrap_or(name))
            || DATA_FOLDERS.contains(&name)
            || (!cfg!(windows) && ["menu-agent", "menu-work"].contains(&name))
    };
    let names = entries(data).into_iter().filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()));
    names.filter(|name| !known(name)).collect()
}

/// The paths in `folder`, sorted; none when it cannot be read.
fn entries(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> =
        fs::read_dir(folder).map(|found| found.flatten().map(|entry| entry.path()).collect()).unwrap_or_default();
    paths.sort();
    paths
}

impl Drop for Harness {
    /// Stops a running engine and removes the scratch folder. An engine thread that panicked fails the test here, as
    /// `run_until` and `restart` do, unless the test is already panicking (ruling at the final review). A native run
    /// still going is stopped first with a forced `shutdown` through its pipe, and an exit code other than 0 fails the
    /// test the same way (Ruling T3-23-c). A held console is released first (`release_console`), so no console mirror
    /// is left waiting (review round 1 of pull request 3, V5). A test that is already panicking prints `failure_report`
    /// before its job folders go. Any other one fails when the engine left something in the data folder that the
    /// uninstaller does not know (`not_on_the_list`), or when a native run left something there that its next start
    /// would refuse (the folder safety design, part 5).
    fn drop(&mut self) {
        self.unhold_console();
        for (_, stuck) in lock(&self.stuck).iter() {
            stuck.free();
        }
        #[cfg(windows)]
        let native = self.stop_native();
        let engine = lock(&self.engine).take();
        let stopped = engine.map(EngineHandle::stop);
        if thread::panicking() {
            eprintln!("the harness's jobs at the failure:\n{}", self.failure_report());
        }
        let mut unknown = not_on_the_list(&self.data);
        unknown.retain(|name| !lock(&self.put).contains(name));
        #[cfg(windows)]
        let look = if self.native_slot.is_some() { look_at_data_folder(&self.data) } else { Ok(()) };
        let _ = fs::remove_dir_all(&self.root);
        if let Some(Err(error)) = stopped {
            if !thread::panicking() {
                panic!("the harness's engine stops: {error}");
            }
        }
        #[cfg(windows)]
        if let Some(outcome) = native.filter(|_| !thread::panicking()) {
            assert_eq!(outcome, Ok(0), "the harness's native engine stops");
        }
        #[cfg(windows)]
        if !thread::panicking() {
            assert_eq!(look, Ok(()), "the next start in the harness's data folder");
        }
        if !thread::panicking() {
            assert!(
                unknown.is_empty(),
                "the engine wrote {unknown:?} in its data folder: name it in lazymkv_core::data_folder, or call `puts` \
                 if the test wrote it"
            );
        }
    }
}

/// The folder under the harness's root that stands for the one of lazymkv's program (`EngineConfig.own_folders`).
const PROGRAM_FOLDER: &str = "program";

/// Notes this version in `data` as the last one, so that the harness's engine makes no backup at its start.
fn note_version(data: &Path) {
    fs::write(data.join(LAST_VERSION_FILE), VERSION).expect("the harness writes data/last-version.txt");
}

/// The harness's scratch folders, `<temp>/engine-harness-<pid>-<n>/{data, program, staging, library/Movies, tuning,
/// volumes}`, made empty (PF-2 names the root), and the path of the Shows folder `library/shows`, made only by
/// `with_shows`.
struct Folders {
    root: PathBuf,
    data: PathBuf,
    staging: PathBuf,
    library: PathBuf,
    shows: PathBuf,
    tuning: PathBuf,
    volumes: PathBuf,
}

impl Folders {
    fn make() -> Folders {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("engine-harness-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folders = Folders {
            data: root.join("data"),
            staging: root.join("staging"),
            library: root.join("library").join("Movies"),
            shows: root.join("library").join("shows"),
            tuning: root.join("tuning"),
            volumes: root.join("volumes"),
            root,
        };
        let program = folders.root.join(PROGRAM_FOLDER);
        for dir in [&folders.data, &program, &folders.staging, &folders.library, &folders.tuning, &folders.volumes] {
            fs::create_dir_all(dir).expect("the harness makes its scratch folders");
        }
        folders
    }

    /// The harness's settings defaults (R22.5): the scratch folders as `staging_root`, `movies_root` and
    /// `tuning_root`, `keep_tuning_evidence` false, `drive_settle_s` 0 and `drive_ready_timeout_s` 1; and, so that a
    /// disc starts a job, every question on what to keep answered as the rules were before (`todays_answers`) and the
    /// set-up finished (KP3-E2).
    fn defaults(&self) -> Value {
        let text = |path: &Path| Value::String(path.display().to_string());
        json!({
            "staging_root": text(&self.staging), "movies_root": text(&self.library), "tuning_root": text(&self.tuning),
            "keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1,
            "keep": todays_answers(), "setup_done": true,
        })
    }

    /// The harness over these folders, its `data/settings.json` holding `defaults` with `settings` merged in (R22.5)
    /// and its `data/last-version.txt` this version.
    fn harness(self, defaults: Value, settings: Value, runner: Runner) -> Harness {
        let mut merged = defaults;
        merge_settings(&mut merged, settings);
        let written = serde_json::to_vec_pretty(&merged).expect("the harness settings serialise");
        fs::write(self.data.join("settings.json"), written).expect("the harness writes data/settings.json");
        note_version(&self.data);
        let (drives, script_end) = ScriptedDrives::new();
        let (ipc, connector) = MemoryIpc::new();
        let autostart = FakeAutostart::new();
        autostart.set_state(Ok(TaskState::Ready));
        Harness {
            root: self.root,
            data: self.data,
            staging: self.staging,
            library: self.library,
            shows: self.shows,
            tuning: self.tuning,
            volumes: self.volumes,
            tools: runner.tools,
            disc: runner.disc,
            lookups_wait: runner.lookups_wait,
            lookup_urls: runner.lookup_urls,
            spawn_hooks: runner.spawn_hooks,
            stuck: runner.stuck,
            spawns: runner.spawns,
            ctl: runner.ctl,
            ocr: runner.ocr,
            ocr_cap: runner.ocr_cap,
            scripted: runner.scripted,
            ejector: Arc::new(RecordingEjector::new().with_removals(script_end.clone())),
            script: script_end,
            drives: Arc::new(Mutex::new(drives)),
            drives_fail: Arc::default(),
            queued: Mutex::default(),
            processes: runner.processes,
            awake: Arc::new(CountingKeepAwake::new()),
            shares: Arc::new(FakeShares::new()),
            secrets: Arc::new(MemorySecrets::new().with("tmdb_token", "test-token")),
            ipc: Mutex::new((Arc::new(ipc), connector)),
            console: Arc::default(),
            console_hold: ConsoleHold::default(),
            host: Arc::new(FakeHost::new("2026-10-23", 1_792_800_000)),
            http: Arc::new(runner.http),
            timers: Arc::new(ManualTimers::new()),
            steps: Arc::new(runner.steps),
            sent: Arc::default(),
            hook: Arc::default(),
            faults: Arc::default(),
            engine: Mutex::default(),
            services: Mutex::new(ServicesMode::Recorded),
            limits: Mutex::new(patient_limits()),
            share_limit: Mutex::default(),
            cleanup_minutes: Mutex::default(),
            folders_at_start: AtomicBool::new(false),
            restarted_after: Mutex::new(None),
            own_version: Mutex::new(None),
            cleanup_period: Mutex::default(),
            cleanup_done: Mutex::default(),
            copy_done: Mutex::default(),
            refresh_done: Mutex::default(),
            refreshed: Mutex::default(),
            copy_fault: Arc::default(),
            rename_fault: Arc::default(),
            replace_fault: Arc::default(),
            agent_seam: Mutex::default(),
            app: Mutex::default(),
            autostart,
            news: Arc::default(),
            put: Mutex::default(),
            #[cfg(windows)]
            native: Mutex::default(),
            #[cfg(windows)]
            pipe: None,
            #[cfg(windows)]
            console_handler: Arc::default(),
            #[cfg(windows)]
            native_slot: None,
        }
    }
}

/// What `new_scripted` and `new` set differently.
struct Runner {
    steps: ScriptedSteps,
    scripted: bool,
    processes: Arc<dyn ProcessGuard>,
    http: RecordedTransport,
    tools: PathBuf,
    disc: Option<(String, Value)>,
    lookups_wait: Arc<AtomicBool>,
    /// The `TestGuard`'s lookup URLs.
    lookup_urls: SharedUrls,
    spawn_hooks: SpawnHooks,
    stuck: StuckTools,
    /// The `TestGuard`'s list of spawns.
    spawns: Arc<Mutex<Vec<Spawn>>>,
    /// The stand-in `lazymkvctl`, when a scenario holds `lazymkvctl.json`.
    ctl: Option<PathBuf>,
    /// The stand-in `lazymkv-ocr`, when a scenario holds `lazymkv-ocr.json`.
    ocr: Option<PathBuf>,
    /// The cap override of `ocr-cap-s.txt`, already times `ci_factor()`.
    ocr_cap: Option<Duration>,
}

impl Runner {
    /// `new_scripted`'s: the script, `native_guard()`, a transport with no answers, no scenario, no spawn list and no
    /// `lazymkvctl`.
    fn scripted(steps: ScriptedSteps, tools: PathBuf) -> Runner {
        Runner {
            steps,
            scripted: true,
            processes: native_guard(),
            http: RecordedTransport::new(),
            tools,
            disc: None,
            lookups_wait: Arc::new(AtomicBool::new(true)),
            lookup_urls: SharedUrls::default(),
            spawn_hooks: SpawnHooks::default(),
            stuck: StuckTools::default(),
            spawns: Arc::default(),
            ctl: None,
            ocr: None,
            ocr_cap: None,
        }
    }
}

/// Ruling R23.2: stand-in runs are faster than the recorded lookups' file writes. Before it spawns a scan (arguments
/// holding `info` and a `--profile=` argument), this guard waits, at most 5 s and not at all for a scan whose lookup
/// round has ended already (`WaitedUrls::ended`), until `<the profile's folder>/lookup-status.txt` holds a status line
/// of each kind the merged `http.json` asks for and no line ends in `000` (Ruling T4-R1). Each `url` of its `answers`
/// is read after the same variable substitution `RecordedTransport::from_file` applies; every distinct URL under
/// `DISCDB` or `TMDB` then needs a line of its kind: a dischash URL a `dischash` line, a discid URL a `discid` line, a
/// record URL (`/3/movie/<id>` or `/3/tv/<id>` with `append_to_response=external_ids`) its `tmdb <kind>/<id>` line, a
/// season URL (`/3/tv/<id>/season/<n>`) its `season-<n>` line, and the search family (URLs under `/3/search/`, and any
/// URL that still starts with `{` after the substitution, which is a search URL) at least as many lines whose key is
/// `search`, `search-tagged` or `search-entry` as there are distinct search URLs. A URL under neither root (a webhook)
/// needs no line, nor does a URL of none of those kinds. The engine's planning still never waits, and the whole-job
/// tests are deterministic. It relies on `run_round` applying each outcome to the book before it saves the status file.
/// Before any spawn it runs the first `on_spawn` action not yet run whose needles the arguments hold (Task 24). Every
/// spawn then goes to `native_guard()` through `retry_busy` (Ruling R29.c4): the Job Object runner on Windows, so every
/// Windows whole fake job runs it (Ruling W7), and `StdProcessGuard` elsewhere. Before all of that it keeps a copy of
/// the spawn for `Harness::spawns` (Task T3-22).
struct TestGuard {
    /// `scan_waits_for_lookups`.
    wait: Arc<AtomicBool>,
    /// The lookup URLs of the merged `http.json` by kind, and those `answer_disc` gave a disc; empty waits for nothing.
    urls: SharedUrls,
    /// `Harness::on_spawn`'s actions.
    hooks: SpawnHooks,
    /// `Harness::cannot_end`'s tools.
    stuck: StuckTools,
    /// Every spawn asked for, in order (`Harness::spawns`).
    spawns: Arc<Mutex<Vec<Spawn>>>,
    /// `native_guard()`, which starts every spawn.
    inner: Arc<dyn ProcessGuard>,
}

impl ProcessGuard for TestGuard {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        lock(&self.spawns).push(spawn.clone());
        let action = lock(&self.hooks)
            .iter_mut()
            .find(|(needles, action)| action.is_some() && asked_for(needles, spawn))
            .and_then(|(_, action)| action.take());
        if let Some(action) = action {
            action();
        }
        let scan = spawn.args.iter().any(|arg| arg == "info");
        let profile = spawn.args.iter().find_map(|arg| arg.strip_prefix("--profile="));
        let folder = profile.and_then(|profile| Path::new(profile).parent());
        if let (true, Some(folder)) = (scan && self.wait.load(Ordering::SeqCst), folder) {
            let (urls, ended) = {
                let mut urls = lock(&self.urls);
                (urls.of_job(folder), urls.ended.remove(folder))
            };
            let cap = if ended { Duration::ZERO } else { LOOKUP_WAIT_CAP };
            let status = folder.join("lookup-status.txt");
            if !looked_for(cap, || thread::sleep(POLL), || urls.is_empty() || answered(&status, &urls)) {
                // Shown only when the test fails. The disc may now be planned as one no lookup knows.
                eprintln!("the scan for {} went on without the answers to its lookups", folder.display());
            }
        }
        let stuck = lock(&self.stuck)
            .iter_mut()
            .find(|(needles, _)| needles.as_ref().is_some_and(|needles| asked_for(needles, spawn)))
            .map(|(needles, stuck)| {
                *needles = None;
                stuck.clone()
            });
        let child = retry_busy(|| self.inner.spawn(spawn))?;
        Ok(match stuck {
            Some(stuck) => stuck.child(child),
            None => child,
        })
    }
}

/// `Harness::wait`'s rule: Ok once `found` holds, Err with how long it waited once `marks` stayed the same for `quiet`,
/// or once `most` has passed in all. Both are counted in looks, one per `POLL`, as in `looked_for`.
fn waited_for<M: PartialEq>(
    quiet: Duration,
    most: Duration,
    pause: impl Fn(),
    marks: impl Fn() -> M,
    found: impl Fn() -> bool,
) -> Result<(), String> {
    let looks = |time: Duration| time.as_millis() / POLL.as_millis();
    let (mut last, mut unchanged) = (marks(), 0);
    for _ in 0..looks(most) {
        if found() {
            return Ok(());
        }
        if unchanged >= looks(quiet) {
            return Err(format!("{quiet:?} without progress"));
        }
        pause();
        let now = marks();
        unchanged = if now == last { unchanged + 1 } else { 0 };
        last = now;
    }
    if found() {
        Ok(())
    } else {
        Err(format!("{most:?}"))
    }
}

/// Whether `found` came true in the looks that fit in `cap` at one per `POLL`, with `pause` between two looks. It
/// counts the looks and reads no clock: a runner that stands still, even for longer than `cap`, costs one look.
fn looked_for(cap: Duration, pause: impl Fn(), found: impl Fn() -> bool) -> bool {
    for _ in 0..cap.as_millis() / POLL.as_millis() {
        if found() {
            return true;
        }
        pause();
    }
    found()
}

/// The lookup URLs a scan waits for (Ruling T4-R1): the merged `http.json`'s, and, by fingerprint, those
/// `Harness::answer_disc` gave a disc, which a scan of that disc waits for instead.
#[derive(Debug, Default)]
struct WaitedUrls {
    /// The merged `http.json`'s.
    scenario: LookupUrls,
    /// A disc's own, by its fingerprint.
    discs: BTreeMap<String, LookupUrls>,
    /// The status keys of the records `Harness::answer_record` answered (`tmdb <kind>/<id>`) and of the seasons
    /// `Harness::answer_season` did (`season-<n>`), which every scan waits for as well.
    records: BTreeSet<String>,
    /// The folder of each job whose next scan RunScan held until its lookup round had ended, so that scan's lookups
    /// have all the answers they will get. The scan takes its folder out, so a later one waits for a later round.
    ended: BTreeSet<PathBuf>,
}

/// The `WaitedUrls` the harness and its `TestGuard` share.
type SharedUrls = Arc<Mutex<WaitedUrls>>;

impl WaitedUrls {
    /// The URLs a scan in the job folder `folder` waits for: the disc's own when its `meta.json` names a fingerprint
    /// `answer_disc` gave, else the scenarios', and with either the `records` a test answered itself.
    fn of_job(&self, folder: &Path) -> LookupUrls {
        let meta = fs::read(folder.join("meta.json")).ok();
        let meta: Option<Value> = meta.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let fingerprint = meta.as_ref().and_then(|meta| meta["fingerprint"].as_str());
        let own = fingerprint.and_then(|fingerprint| self.discs.get(fingerprint));
        let mut urls = own.unwrap_or(&self.scenario).clone();
        urls.keys.extend(self.records.iter().cloned());
        urls
    }
}

/// The lookup URLs of a merged `http.json` by the status line each needs (Ruling T4-R1): the keys that need a line
/// of their own, and the number of distinct search URLs, each needing one line of the search family.
#[derive(Clone, Debug, Default, PartialEq)]
struct LookupUrls {
    /// `dischash`, `discid`, `tmdb <kind>/<id>` and `season-<n>`.
    keys: BTreeSet<String>,
    /// The distinct search URLs.
    searches: usize,
}

impl LookupUrls {
    /// Whether no URL needs a line, so the guard waits for nothing.
    fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.searches == 0
    }
}

/// The status keys of a search line (Ruling T4-R1).
const SEARCH_KEYS: [&str; 3] = ["search", "search-tagged", "search-entry"];

/// Sorts the distinct `url`s of `document`'s `answers`, each with every `{name}` replaced from `vars` as
/// `RecordedTransport::from_file` does, into `LookupUrls` (Ruling T4-R1): a URL that still starts with `{` or lies
/// under `{TMDB}/search/` is a search URL; one under `DISCDB` needs `dischash` or `discid` by its path's first
/// segment; one under `TMDB` needs `tmdb <kind>/<id>` for `/movie/<id>` or `/tv/<id>` with the query
/// `append_to_response=external_ids`, and `season-<n>` for `/tv/<id>/season/<n>`; any other URL needs nothing.
fn lookup_urls_by_kind(document: &Value, vars: &[(&str, &str)]) -> LookupUrls {
    let urls: BTreeSet<String> = document["answers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|answer| answer["url"].as_str())
        .map(|url| vars.iter().fold(url.to_string(), |url, (name, value)| url.replace(&format!("{{{name}}}"), value)))
        .collect();
    let mut found = LookupUrls::default();
    for url in &urls {
        if url.starts_with('{') || url.starts_with(&format!("{TMDB}/search/")) {
            found.searches += 1;
        } else if let Some(path) = url.strip_prefix(&format!("{DISCDB}/")) {
            if let Some(kind @ ("dischash" | "discid")) = path.split('/').next() {
                found.keys.insert(kind.to_string());
            }
        } else if let Some(path) = url.strip_prefix(&format!("{TMDB}/")) {
            let (path, query) = path.split_once('?').unwrap_or((path, ""));
            let segments: Vec<&str> = path.split('/').collect();
            match segments.as_slice() {
                [kind @ ("movie" | "tv"), id] if query == "append_to_response=external_ids" => {
                    found.keys.insert(format!("tmdb {kind}/{id}"));
                }
                ["tv", _, "season", season] if query.is_empty() => {
                    found.keys.insert(format!("season-{season}"));
                }
                _ => {}
            }
        }
    }
    found
}

/// Whether `status` holds a line of each kind `urls` needs and no line ends in `000` (Rulings R23.2, T4-R1): every
/// key of `urls.keys` is a line's key (the text before its last space), and at least `urls.searches` lines have a
/// search key.
fn answered(status: &Path, urls: &LookupUrls) -> bool {
    fs::read_to_string(status).is_ok_and(|text| {
        let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|line| !line.trim().is_empty()).collect();
        if lines.iter().any(|line| line.ends_with("000")) {
            return false;
        }
        let keys: Vec<&str> = lines.iter().map(|line| line.rsplit_once(' ').map_or(*line, |(key, _)| key)).collect();
        let searches = keys.iter().filter(|key| SEARCH_KEYS.contains(*key)).count();
        urls.keys.iter().all(|key| keys.contains(&key.as_str())) && searches >= urls.searches
    })
}

/// Copies every file under `from` into `to`, keeping relative paths and replacing files already there.
fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// A scenario `disc.json`'s `label`, "" when absent.
fn label_of(spec: &Value) -> String {
    spec["label"].as_str().unwrap_or_default().to_string()
}

/// `text` as bytes, two hex digits each.
fn decode_hex(text: &str) -> io::Result<Vec<u8>> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, format!("{text:?} is not hex"));
    if !text.is_ascii() || text.len() % 2 != 0 {
        return Err(invalid());
    }
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).map_err(|_| invalid())).collect()
}

/// Builds the volume at `root` from a scenario's `disc.json` (`files`, each a `path` and one of `text`, `hex` or
/// `size` zero bytes), unless `root` is already there.
fn build_volume(root: &Path, spec: &Value) -> io::Result<()> {
    if root.is_dir() {
        return Ok(());
    }
    for file in spec["files"].as_array().into_iter().flatten() {
        let relative = file["path"].as_str().ok_or_else(|| io::Error::other("a disc.json file has no path"))?;
        let bytes = match (file["text"].as_str(), file["hex"].as_str()) {
            (Some(text), _) => text.as_bytes().to_vec(),
            (None, Some(hex)) => decode_hex(hex)?,
            (None, None) => vec![0u8; usize::try_from(file["size"].as_u64().unwrap_or(0)).unwrap_or(0)],
        };
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap_or(root))?;
        fs::write(&path, bytes)?;
    }
    Ok(())
}

/// The merged `http.json` with the vars of the scenario's disc, built at `root` (S31): `fingerprint` and `disc_id` in
/// upper-case hex, `search`, `search_url` of the cleaned disc name from `bdmt_eng.xml` and the label, and
/// `search_tagged`, `search_url` of its tagged form (J8's second search); with the file's lookup URLs by kind
/// (`lookup_urls_by_kind`).
fn recorded_http(file: &Path, root: &Path, spec: &Value) -> (RecordedTransport, LookupUrls) {
    build_volume(root, spec).unwrap_or_else(|error| panic!("{}: {error}", root.display()));
    let files = list_files(root).expect("the harness lists the scenario's volume");
    let unit_key = unit_key_file(&files).and_then(|key| fs::read(root.join(&key.path)).ok());
    let label = label_of(spec);
    let meta = disc_meta(&files, &label, unit_key.as_deref(), 0);
    let bdmt = spec["files"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|file| file["path"].as_str().is_some_and(|path| path.ends_with("bdmt_eng.xml")))
        .and_then(|file| file["text"].as_str())
        .and_then(bdmt_name);
    let name = disc_name(bdmt.as_deref(), Some(&label)).expect("the scenario's disc has a name");
    let search = search_url(&name.cleaned);
    let search_tagged = search_url(&name.tagged);
    let fingerprint = meta.fingerprint.unwrap_or_default();
    let disc_id = meta.disc_id.unwrap_or_default();
    let vars = [
        ("fingerprint", fingerprint.as_str()),
        ("disc_id", disc_id.as_str()),
        ("search", search.as_str()),
        ("search_tagged", search_tagged.as_str()),
    ];
    let transport =
        RecordedTransport::from_file(file, &vars).unwrap_or_else(|error| panic!("the scenario's http.json: {error}"));
    let text = fs::read_to_string(file).expect("the scenario's http.json");
    let document: Value = serde_json::from_str(&text).expect("the scenario's http.json is JSON");
    (transport, lookup_urls_by_kind(&document, &vars))
}

/// Puts each key of `given` into `defaults`, and each key inside `tool_paths` or `keep` into the default one (R22.5:
/// one level deep, so a test can unset one tool or change one answer). A `keep` of null stands there as null, a fresh
/// group with every question open (KP3-E2).
fn merge_settings(defaults: &mut Value, given: Value) {
    let (Some(defaults), Value::Object(given)) = (defaults.as_object_mut(), given) else {
        return;
    };
    for (key, value) in given {
        if key == "tool_paths" || key == "keep" {
            if let (Some(Value::Object(group)), Value::Object(changes)) = (defaults.get_mut(&key), &value) {
                group.extend(changes.clone());
                continue;
            }
        }
        defaults.insert(key, value);
    }
}

#[cfg(test)]
mod tests {
    use super::{answered, looked_for, lookup_urls_by_kind, not_on_the_list, waited_for, LookupUrls, WaitedUrls, POLL};
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use std::cell::Cell;
    use std::collections::{BTreeMap, BTreeSet};

    /// TS-R27.
    #[test]
    fn a_name_that_the_uninstaller_does_not_know_is_told() {
        let scratch = Scratch::new("testkit-names");
        for name in ["settings.json", "settings.json.lazymkv-tmp", "start-refused.json", "work/new.json"] {
            scratch.write(name, "");
        }
        assert_eq!(not_on_the_list(&scratch.0), [""; 0]);
        for name in ["new.json", "new.json.lazymkv-tmp", "jobs.lazymkv-tmp/x", "menu-work/x"] {
            scratch.write(name, "");
        }
        let mut unknown = not_on_the_list(&scratch.0);
        // The user's own folder has it on Windows.
        assert_eq!(unknown.iter().any(|name| name == "menu-work"), cfg!(windows));
        unknown.retain(|name| name != "menu-work");
        assert_eq!(unknown, ["jobs.lazymkv-tmp", "new.json", "new.json.lazymkv-tmp"]);
        assert_eq!(not_on_the_list(&scratch.0.join("not-there")), [""; 0]);
    }

    /// A slow job can need longer than `wait`'s short cap in all, as a TV job did on Windows CI on 2026-12-27. The wait
    /// goes on for as long as the job's files change.
    #[test]
    fn a_wait_goes_on_while_the_job_makes_progress() {
        let looks = Cell::new(0);
        let found = || {
            looks.set(looks.get() + 1);
            looks.get() == 30
        };
        let ended = waited_for(POLL * 5, POLL * 100, || (), || looks.get() / 4, found);
        assert_eq!((ended, looks.get()), (Ok(()), 30));
    }

    #[test]
    fn a_wait_ends_without_progress_and_at_its_longest_time() {
        let looks = Cell::new(0);
        let never = || {
            looks.set(looks.get() + 1);
            false
        };
        // The files change up to the third look only, and then at every look.
        let ended = waited_for(POLL * 5, POLL * 100, || (), || looks.get().min(3), never);
        assert_eq!((ended, looks.replace(0)), (Err("100ms without progress".to_string()), 9));
        let ended = waited_for(POLL * 5, POLL * 100, || (), || looks.get(), never);
        assert_eq!((ended, looks.get()), (Err("2s".to_string()), 101));
    }

    /// A runner that stands still for longer than a scan's whole wait for its lookups takes one look of it, not all, so
    /// lookups that go on after the pause are still waited for. Without them the disc is planned as unmapped, and a rip
    /// then asks for a title its scenario has no answer for (a Windows CI job of 2026-12-27).
    #[test]
    fn a_pause_longer_than_the_wait_for_lookups_does_not_end_it() {
        let cap = POLL * 5;
        let looks = Cell::new(0);
        let pause = || {
            if looks.get() == 1 {
                std::thread::sleep(cap * 2);
            }
        };
        let found_at = |look| {
            looks.set(0);
            looked_for(cap, pause, || {
                looks.set(looks.get() + 1);
                looks.get() == look
            })
        };
        assert!(found_at(3), "the wait ended with the pause, at look {}", looks.get());
        assert!(!found_at(100), "a wait for lookups that never answer ends");
        assert_eq!(looks.get(), 6);
    }

    /// A record a test answered itself (`Harness::answer_record`) is in no scenario's `http.json`, and the round asks
    /// it after the search. A scan waits for its line too, with the scenarios' lookups and with a disc's own, so it
    /// does not start in the gap between the search's line and the record's `000` line while the round still holds
    /// the book (phase 4 pull request 5).
    #[test]
    fn a_scan_waits_for_the_line_of_a_record_a_test_answered_itself() {
        let keys = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect();
        let lookups = |named: &[&str]| LookupUrls { keys: keys(named), searches: 1 };
        let waited = WaitedUrls {
            scenario: lookups(&["dischash"]),
            discs: BTreeMap::from([("AB12".to_string(), lookups(&["dischash", "discid"]))]),
            records: BTreeSet::from(["tmdb movie/900209".to_string()]),
            ended: BTreeSet::new(),
        };
        let scratch = Scratch::new("guard-record");
        let status = scratch.0.join("lookup-status.txt");
        let case = |urls: &LookupUrls, text: &str| {
            std::fs::write(&status, text).unwrap();
            answered(&status, urls)
        };
        let scenario = waited.of_job(&scratch.0);
        assert_eq!(scenario.keys.iter().map(String::as_str).collect::<Vec<_>>(), ["dischash", "tmdb movie/900209"]);
        assert!(!case(&scenario, "dischash 404\nsearch 200\n"), "the search is answered and the record not yet asked");
        assert!(!case(&scenario, "dischash 404\nsearch 200\ntmdb movie/900209 000\n"));
        assert!(case(&scenario, "dischash 404\nsearch 200\ntmdb movie/900209 200\n"));
        std::fs::write(scratch.0.join("meta.json"), r#"{"fingerprint": "AB12"}"#).unwrap();
        let disc = waited.of_job(&scratch.0);
        let wanted: Vec<&str> = disc.keys.iter().map(String::as_str).collect();
        assert_eq!(wanted, ["dischash", "discid", "tmdb movie/900209"]);
        assert!(!case(&disc, "dischash 404\ndiscid 404\nsearch 200\n"));
        assert!(case(&disc, "dischash 404\ndiscid 404\nsearch 200\ntmdb movie/900209 200\n"));
    }

    #[test]
    fn the_guard_wants_a_line_of_each_lookup_urls_kind_and_ignores_webhooks() {
        let http = serde_json::json!({"answers": [
            {"url": "https://thediscdb.com/api/dischash/{fingerprint}", "status": 404, "body": ""},
            {"url": "https://thediscdb.com/api/discid/{disc_id}", "status": 404, "body": ""},
            {"url": "{search}", "status": 200, "body": ""},
            {"url": "{search}", "status": 200, "body": ""},
            {"url": "{search_tagged}", "status": 200, "body": ""},
            {"url": "https://api.themoviedb.org/3/movie/900001?append_to_response=external_ids",
             "status": 200, "body": ""},
            {"url": "http://127.0.0.1:9/api/webhook/hook-sentinel-7f3a", "status": 200, "body": ""}]});
        // `{search}` is substituted to a TMDb search URL; `{search_tagged}` is given no var, so it still starts
        // with `{` and is a search URL too. One distinct `{search}` URL plus the tagged one: two search URLs.
        let search = lazymkv_clients::search_url("Synthetic Movie");
        let vars = [("fingerprint", "AB12"), ("disc_id", "CD34"), ("search", search.as_str())];
        let urls = lookup_urls_by_kind(&http, &vars);
        assert_eq!(urls.searches, 2, "{urls:?}");
        assert_eq!(
            urls.keys.iter().map(String::as_str).collect::<Vec<_>>(),
            ["dischash", "discid", "tmdb movie/900001"],
            "the webhook URL needs no line"
        );
        let scratch = Scratch::new("guard");
        let status = scratch.0.join("lookup-status.txt");
        let case = |text: &str| {
            std::fs::write(&status, text).unwrap();
            answered(&status, &urls)
        };
        assert!(case("dischash 404\ndiscid 404\nsearch 200\nsearch-tagged 200\ntmdb movie/900001 200\n"));
        // An entry title equal to the cleaned name: one more search line than search URLs passes.
        assert!(case(
            "dischash 404\ndiscid 404\nsearch 200\nsearch-tagged 200\nsearch-entry 200\ntmdb movie/900001 200\n"
        ));
        // The record URL needs its own line: neither the search lines nor another record's line stands in for it.
        assert!(!case("dischash 404\ndiscid 404\nsearch 200\nsearch-tagged 200\nsearch-entry 200\n"));
        assert!(!case("dischash 404\ndiscid 404\nsearch 200\nsearch-tagged 200\ntmdb movie/900002 200\n"));
        // Two search URLs want two search lines.
        assert!(!case("dischash 404\ndiscid 404\nsearch 200\ntmdb movie/900001 200\n"));
        assert!(!case("dischash 404\ndiscid 404\nsearch 200\nsearch-tagged 000\ntmdb movie/900001 200\n"));
        // A season URL wants its season line.
        let tv = serde_json::json!({"answers": [
            {"url": "https://api.themoviedb.org/3/tv/900101?append_to_response=external_ids", "status": 200, "body": ""},
            {"url": "https://api.themoviedb.org/3/tv/900101/season/1", "status": 200, "body": ""}]});
        let tv_urls = lookup_urls_by_kind(&tv, &[]);
        assert_eq!(tv_urls.keys.iter().map(String::as_str).collect::<Vec<_>>(), ["season-1", "tmdb tv/900101"]);
        std::fs::write(&status, "tmdb tv/900101 200\n").unwrap();
        assert!(!answered(&status, &tv_urls));
        std::fs::write(&status, "season-1 200\ntmdb tv/900101 200\n").unwrap();
        assert!(answered(&status, &tv_urls));
    }
}
