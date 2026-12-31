//! In-memory fakes of the platform traits (design part 4.2), behind the `fakes` feature and in this crate's own tests:
//! a scripted drive watcher, a recording ejector, a counting keep-awake, a recording icon beside the clock, tasks that
//! start nothing, a desktop app that is none, fake shares, in-memory secrets, an in-memory pipe, a fake host and a PC
//! that Setup looks at. Every engine and client test builds its `Platform` from these (Tasks 22 to 29).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lazymkv_core::ipc::START_REFUSED_FILE;
use lazymkv_core::job::Tool;

use crate::localtime::format_local_time;
use crate::setup::{AccountName, HeldFolder, Running, SetupPc, TaskThere, WindowsKind};
use crate::{AppProgram, Autostart, ConnectError, DriveEvent, DriveWatcher, Ejector, Host, IpcConnector, IpcStream,
    IpcTransport, KeepAwake, KillHandle, NoReach, Reach, RunError, SecretStore, ShareConnector, TaskKind,
    TaskState, Tray, TrayMessage, TrayView};

/// Locks `mutex`, ignoring a poison left by a panicked test thread, so one failed test does not cascade into others.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The queue and the present set a `ScriptedDrives` and its `DriveScript` share.
#[derive(Default)]
struct DriveState {
    events: VecDeque<DriveEvent>,
    present: BTreeMap<String, PathBuf>,
}

type SharedDrives = Arc<(Mutex<DriveState>, Condvar)>;

/// A drive watcher that plays back what a test scripts (spec 4.3, design part 4.2, Rulings T8-b, T8-f). It is the
/// engine's end; the test keeps the `DriveScript`. Its `present` lists the drives sorted by drive id (Ruling T8-b).
/// Def: T8. Use: T22 to T29.
pub struct ScriptedDrives {
    shared: SharedDrives,
}

/// The test's end of a `ScriptedDrives`: what it writes, the watcher hands out in order (design part 4.2, Rulings
/// T8-b, T8-f). Clones share one queue. Def: T8. Use: T22 to T29.
#[derive(Clone)]
pub struct DriveScript {
    shared: SharedDrives,
}

impl ScriptedDrives {
    /// A watcher with nothing present, and the script that feeds it (design part 4.2). Def: T8. Use: T22 to T29.
    pub fn new() -> (ScriptedDrives, DriveScript) {
        let shared: SharedDrives = Arc::default();
        (ScriptedDrives { shared: Arc::clone(&shared) }, DriveScript { shared })
    }
}

impl DriveWatcher for ScriptedDrives {
    fn next(&mut self, timeout: Duration) -> Option<DriveEvent> {
        let (state, wake) = &*self.shared;
        let (mut state, _) = wake
            .wait_timeout_while(lock(state), timeout, |state| state.events.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        state.events.pop_front()
    }

    fn present(&self) -> Vec<(String, PathBuf)> {
        present_of(&self.shared)
    }
}

fn present_of(shared: &SharedDrives) -> Vec<(String, PathBuf)> {
    lock(&shared.0).present.iter().map(|(drive, root)| (drive.clone(), root.clone())).collect()
}

impl DriveScript {
    /// Puts a disc in `drive`: `present` shows it at once and an `Arrived` event is queued. A drive that already holds
    /// a disc gets the new root (Ruling T8-f). Def: T8. Use: T22 to T29.
    pub fn arrive(&self, drive: &str, root: &Path) {
        let (state, wake) = &*self.shared;
        let mut state = lock(state);
        state.present.insert(drive.to_string(), root.to_path_buf());
        state.events.push_back(DriveEvent::Arrived { drive: drive.to_string(), root: root.to_path_buf() });
        wake.notify_all();
    }

    /// Takes the disc out of `drive`: `present` drops it at once and a `Removed` event is queued, even for a drive that
    /// holds no disc (Ruling T8-f). Def: T8. Use: T22 to T29.
    pub fn remove(&self, drive: &str) {
        let (state, wake) = &*self.shared;
        let mut state = lock(state);
        state.present.remove(drive);
        state.events.push_back(DriveEvent::Removed { drive: drive.to_string() });
        wake.notify_all();
    }

    /// The drives holding a disc now, as (drive, root), sorted by drive id (Ruling T8-b). Def: T8. Use: T22 to T29.
    pub fn present(&self) -> Vec<(String, PathBuf)> {
        present_of(&self.shared)
    }
}

/// What a `RecordingEjector` has seen and what it will do next.
#[derive(Default)]
struct EjectorState {
    calls: Vec<String>,
    fail: Option<String>,
}

/// An ejector that records every call and fails when told to (spec 4.3, design part 4.2, Ruling T8-c).
/// Def: T8. Use: T22 to T29.
pub struct RecordingEjector {
    state: Mutex<EjectorState>,
    removals: Option<DriveScript>,
}

impl RecordingEjector {
    /// An ejector that succeeds and pushes no removal (design part 4.2). Def: T8. Use: T22 to T29.
    pub fn new() -> RecordingEjector {
        RecordingEjector { state: Mutex::default(), removals: None }
    }

    /// Every drive passed to `eject` so far, in order, failed calls included (design part 4.2).
    /// Def: T8. Use: T22 to T29.
    pub fn calls(&self) -> Vec<String> {
        lock(&self.state).calls.clone()
    }

    /// Makes the next `eject` fail with `message`. Later ones succeed again (design part 4.2).
    /// Def: T8. Use: T22 to T29.
    pub fn fail_next(&self, message: &str) {
        lock(&self.state).fail = Some(message.to_string());
    }

    /// Makes each successful eject push `Removed` for its drive onto `script` (Ruling T8-c). A failed eject leaves the
    /// disc in. Def: T8. Use: T22 to T29.
    pub fn with_removals(mut self, script: DriveScript) -> RecordingEjector {
        self.removals = Some(script);
        self
    }
}

impl Default for RecordingEjector {
    fn default() -> RecordingEjector {
        RecordingEjector::new()
    }
}

impl Ejector for RecordingEjector {
    fn eject(&self, drive: &str) -> Result<(), String> {
        {
            let mut state = lock(&self.state);
            state.calls.push(drive.to_string());
            if let Some(message) = state.fail.take() {
                return Err(message);
            }
        }
        if let Some(script) = &self.removals {
            script.remove(drive);
        }
        Ok(())
    }
}

/// A keep-awake that counts its holders (spec 4.3, design part 4.2, Ruling T8-g). Def: T8. Use: T22 to T29.
pub struct CountingKeepAwake {
    holders: Mutex<usize>,
}

impl CountingKeepAwake {
    /// A keep-awake with no holder (design part 4.2). Def: T8. Use: T22 to T29.
    pub fn new() -> CountingKeepAwake {
        CountingKeepAwake { holders: Mutex::new(0) }
    }

    /// How many `acquire` calls have no `release` yet (design part 4.2). Def: T8. Use: T22 to T29.
    pub fn holders(&self) -> usize {
        *lock(&self.holders)
    }
}

impl Default for CountingKeepAwake {
    fn default() -> CountingKeepAwake {
        CountingKeepAwake::new()
    }
}

impl KeepAwake for CountingKeepAwake {
    fn acquire(&self) {
        *lock(&self.holders) += 1;
    }

    fn release(&self) {
        // Stops at zero (Ruling T8-g).
        let mut holders = lock(&self.holders);
        *holders = holders.saturating_sub(1);
    }
}

/// What a `FakeTray` was given.
#[derive(Default)]
struct TrayState {
    views: Vec<TrayView>,
    messages: Vec<TrayMessage>,
}

/// An icon beside the clock that shows nothing and keeps every view and message it is given, in order. Clones share one
/// record, so a test hands one over and reads the other. Def: the desktop app's shell, task 3. Use: the same, task 9.
#[derive(Clone, Default)]
pub struct FakeTray {
    state: Arc<Mutex<TrayState>>,
}

impl FakeTray {
    /// An icon that was given nothing yet. Def: the desktop app's shell, task 3.
    pub fn new() -> FakeTray {
        FakeTray::default()
    }

    /// Every view passed to `show` so far. Def: the desktop app's shell, task 3.
    pub fn views(&self) -> Vec<TrayView> {
        lock(&self.state).views.clone()
    }

    /// Every message passed to `message` so far. Def: the desktop app's shell, task 3.
    pub fn messages(&self) -> Vec<TrayMessage> {
        lock(&self.state).messages.clone()
    }
}

impl Tray for FakeTray {
    fn show(&self, view: &TrayView) {
        lock(&self.state).views.push(view.clone());
    }

    fn message(&self, message: &TrayMessage) {
        lock(&self.state).messages.push(message.clone());
    }
}

/// One call of a `FakeAutostart`. Def: the desktop app's shell, task 5. Use: the same, task 9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutostartCall {
    /// `install`.
    Install,
    /// `remove`.
    Remove,
    /// `run` of this task.
    Run(TaskKind),
    /// `state` of this task.
    State(TaskKind),
}

/// Whether a `FakeAutostart` has its tasks, what it was asked and how its next call fails.
#[derive(Default)]
struct AutostartState {
    registered: bool,
    calls: Vec<AutostartCall>,
    fail: Option<String>,
    /// What `state` answers, in place of `Ready` or `Missing`.
    answer: Option<Result<TaskState, String>>,
}

/// Tasks that start nothing: they are there after `install` and gone after `remove`, and `run` and `state` say
/// `Missing` while they are not there. It keeps every call. Clones share one record, so a test hands one over and reads
/// the other. Def: the desktop app's shell, task 5. Use: the same, task 9.
#[derive(Clone, Default)]
pub struct FakeAutostart {
    state: Arc<Mutex<AutostartState>>,
}

impl FakeAutostart {
    /// An autostart with no task registered. Def: the desktop app's shell, task 5.
    pub fn new() -> FakeAutostart {
        FakeAutostart::default()
    }

    /// Every call so far, in order, failed ones included. Def: the desktop app's shell, task 5.
    pub fn calls(&self) -> Vec<AutostartCall> {
        lock(&self.state).calls.clone()
    }

    /// Makes the next call fail with `message` and change nothing. Later ones succeed again.
    /// Def: the desktop app's shell, task 5.
    pub fn fail_next(&self, message: &str) {
        lock(&self.state).fail = Some(message.to_string());
    }

    /// What `state` answers from now on, whether the tasks are registered or not.
    /// Def: the desktop app's engine part, task 10.
    pub fn set_state(&self, state: Result<TaskState, String>) {
        lock(&self.state).answer = Some(state);
    }

    /// Records `call`; the state after it, or the failure a test asked for.
    fn called(&self, call: AutostartCall) -> Result<MutexGuard<'_, AutostartState>, String> {
        let mut state = lock(&self.state);
        state.calls.push(call);
        match state.fail.take() {
            Some(message) => Err(message),
            None => Ok(state),
        }
    }
}

impl Autostart for FakeAutostart {
    fn install(&self) -> Result<(), String> {
        self.called(AutostartCall::Install)?.registered = true;
        Ok(())
    }

    fn remove(&self) -> Result<(), String> {
        self.called(AutostartCall::Remove)?.registered = false;
        Ok(())
    }

    fn run(&self, kind: TaskKind) -> Result<(), RunError> {
        let state = self.called(AutostartCall::Run(kind)).map_err(RunError::Failed)?;
        if state.registered {
            Ok(())
        } else {
            Err(RunError::Missing)
        }
    }

    fn state(&self, kind: TaskKind) -> Result<TaskState, String> {
        let state = self.called(AutostartCall::State(kind))?;
        let registered = if state.registered { TaskState::Ready } else { TaskState::Missing };
        state.answer.clone().unwrap_or(Ok(registered))
    }
}

/// Whether a `FakeApp` runs, how often it was started, and what its next starts do.
#[derive(Default)]
struct AppState {
    runs: bool,
    starts: usize,
    refusal: Option<String>,
    stays_down: bool,
    takes: Duration,
}

/// A desktop app that is no program: a start makes it run, unless a test says otherwise. Clones share one state, so a
/// test hands one over and keeps the other. Def: the desktop app's engine part, task 4. Use: the same, task 5.
#[derive(Clone, Default)]
pub struct FakeApp {
    state: Arc<Mutex<AppState>>,
}

impl FakeApp {
    /// An app that does not run yet. Def: the desktop app's engine part, task 4.
    pub fn new() -> FakeApp {
        FakeApp::default()
    }

    /// Makes the app run, or end, without a start. Def: the desktop app's engine part, task 4.
    pub fn set_runs(&self, runs: bool) {
        lock(&self.state).runs = runs;
    }

    /// How often `start` was called, failed calls included. Def: the desktop app's engine part, task 4.
    pub fn starts(&self) -> usize {
        lock(&self.state).starts
    }

    /// Makes every start fail with `text` and change nothing, until None makes them work again.
    /// Def: the desktop app's engine part, task 4.
    pub fn fail_start(&self, text: Option<&str>) {
        lock(&self.state).refusal = text.map(String::from);
    }

    /// Whether a start that works makes the app run; it does unless a test says otherwise.
    /// Def: the desktop app's engine part, task 4.
    pub fn comes_up(&self, comes: bool) {
        lock(&self.state).stays_down = !comes;
    }

    /// Makes every start last `takes` before it does anything, as a virus scan of the program can.
    /// Def: the desktop app's engine part, task 5.
    pub fn start_takes(&self, takes: Duration) {
        lock(&self.state).takes = takes;
    }
}

impl AppProgram for FakeApp {
    fn runs(&self) -> bool {
        lock(&self.state).runs
    }

    fn start(&self) -> Result<(), String> {
        let takes = {
            let mut state = lock(&self.state);
            state.starts += 1;
            state.takes
        };
        std::thread::sleep(takes);
        let mut state = lock(&self.state);
        if let Some(text) = &state.refusal {
            return Err(text.clone());
        }
        if !state.stays_down {
            state.runs = true;
        }
        Ok(())
    }
}

/// What a `FakeShares` has been told, keyed by the exact root string (Ruling T8-a): the free bytes, the reach, the
/// volumes, each stalled root's gate (the same `Arc` its `StallGate` holds), the access `access` reports and the free
/// space errors; and what it counted: the calls of `reach`, `free_bytes` and `before_listing`, and the delayed reach
/// answers.
#[derive(Default)]
struct SharesState {
    free: BTreeMap<String, u64>,
    reach: BTreeMap<String, Reach>,
    /// Why each root that `refuse` was told of is unreachable.
    refusals: BTreeMap<String, NoReach>,
    volumes: BTreeMap<String, String>,
    stalls: BTreeMap<String, Gate>,
    /// Each root whose bounded listings `stall_listings` holds, with its gate. Def: whole-branch review B1.
    listing_stalls: BTreeMap<String, Gate>,
    /// Each root whose bounded deletions `stall_deletions` holds, with its gate. Def: T35-R36.
    deletion_stalls: BTreeMap<String, Gate>,
    /// The `before_deleting` calls of each folder, counted at entry, before a stall. Def: T35-R36.
    deletions: BTreeMap<PathBuf, usize>,
    /// The `before_listing` calls of each folder, counted at entry, before a stall. Def: LF-T3.
    listings: BTreeMap<PathBuf, usize>,
    access: BTreeMap<String, &'static str>,
    free_errors: BTreeMap<String, String>,
    /// The `reach` calls of each root, counted at entry, before a stall. Def: PR #14 review round 1 (R33).
    /// Use: PR #14 review round 1 (R33, R34, R11).
    reaches: BTreeMap<String, usize>,
    /// The `ask_again` calls of each root.
    asked_again: BTreeMap<String, usize>,
    /// The `free_bytes` calls of each root, counted at entry, before a stall. Def: PR #14 review round 1 (R33).
    /// Use: PR #14 review round 1 (R33, R34, R11).
    free_reads: BTreeMap<String, usize>,
    /// Per root, `set_reach_after`'s countdown: how many more `reach` calls answer as before, and the answer that
    /// takes over after them. Def: PR #14 review round 1 (R28). Use: PR #14 review round 1 (R28).
    reach_after: BTreeMap<String, (usize, Reach, Option<NoReach>)>,
    /// Per root, `set_free_after`'s countdown: how many more `free_bytes` calls answer as before, and the free bytes
    /// that take over after them. Def: T35-5. Use: T35-5.
    free_after: BTreeMap<String, (usize, u64)>,
    /// The logins `accept_login` was told of, each as (share, name, password).
    accepted: Vec<[String; 3]>,
    /// The `try_login` calls, counted at entry, before a stall.
    logins: usize,
    /// Whether `reach`, `free_bytes` and `try_login` panic with what they were given.
    panics: bool,
}

impl SharesState {
    /// `reach(root)` answers `reach` from now on, for the reason `why` and for no earlier one.
    fn answer(&mut self, root: &str, reach: Reach, why: Option<NoReach>) {
        self.reach.insert(root.to_string(), reach);
        match why {
            Some(why) => self.refusals.insert(root.to_string(), why),
            None => self.refusals.remove(root),
        };
    }
}

/// One stall's state: whether it was released, and how many calls wait on it (engine.md:584).
#[derive(Default)]
struct GateState {
    open: bool,
    waiting: usize,
}

/// A stall's state and the condition its callers and `StallGate::wait_for_caller` wait on.
type Gate = Arc<(Mutex<GateState>, Condvar)>;

/// Fake shares (spec 4.3, design part 4.2, Ruling T8-a): every root is reachable, has `u64::MAX` free bytes, is its
/// own volume, reports no access and answers at once until a test says otherwise. Roots are matched by their exact
/// string, so no path rule runs. It counts each root's `reach` and `free_bytes` calls (`reaches`, `free_reads`), and
/// each folder's bounded listings (`listings`).
/// Def: T8, T3-17. Use: T22 to T29, T3-17.
pub struct FakeShares {
    state: Mutex<SharesState>,
}

impl FakeShares {
    /// Shares where everything is reachable, empty of data and on separate volumes (Ruling T8-a).
    /// Def: T8. Use: T22 to T29.
    pub fn new() -> FakeShares {
        FakeShares { state: Mutex::default() }
    }

    /// Sets the free bytes `free_bytes(root)` reports (Ruling T8-a), and clears a free space error `set_free_error`
    /// gave `root` (Ruling W21). Def: T8, T3-17. Use: T22 to T29, T3-17.
    pub fn set_free(&self, root: &str, bytes: u64) {
        let mut state = lock(&self.state);
        state.free.insert(root.to_string(), bytes);
        state.free_errors.remove(root);
    }

    /// Sets what `reach(root)` reports. While it is `Unreachable`, `free_bytes(root)` fails with the same text (Ruling
    /// T8-a).
    /// Def: T8. Use: T22 to T29.
    pub fn set_reach(&self, root: &str, reach: Reach) {
        lock(&self.state).answer(root, reach, None);
    }

    /// Makes `root` unreachable for the reason `why`, which `refusal(root)` then gives. A later `set_reach` of `root`
    /// ends both. Def: the desktop app's engine part, task 9. Use: the same.
    pub fn refuse(&self, root: &str, why: NoReach) {
        lock(&self.state).answer(root, refused(root, why), Some(why));
    }

    /// Gives `b` the volume `a` has at the time of the call, so `volume(b)` then returns what `volume(a)` returned
    /// (S11, Ruling T8-a). It is not a live link: a later call that moves `a` leaves `b` where it was.
    /// Def: T8. Use: T22 to T29.
    pub fn same_volume(&self, a: &str, b: &str) {
        let mut state = lock(&self.state);
        let volume = state.volumes.get(a).cloned().unwrap_or_else(|| a.to_string());
        state.volumes.insert(b.to_string(), volume);
    }

    /// Makes `reach` and `free_bytes` of `root` block until the returned gate is released or dropped (engine.md:584).
    /// No lock of the fake is held while a call waits, so other roots answer. A later `stall` of the same root puts a
    /// new gate in place. Def: T3-17. Use: T3-17.
    pub fn stall(&self, root: &str) -> StallGate {
        let gate = Gate::default();
        lock(&self.state).stalls.insert(root.to_string(), Arc::clone(&gate));
        StallGate { gate }
    }

    /// Makes every bounded listing of a folder under `root` (`before_listing`) block until the returned gate is
    /// released or dropped, while `reach` and `free_bytes` of `root` still answer (design part 9.3). A later
    /// `stall_listings` of the same root puts a new gate in place. Def: whole-branch review B1. Use: the same.
    pub fn stall_listings(&self, root: &str) -> StallGate {
        let gate = Gate::default();
        lock(&self.state).listing_stalls.insert(root.to_string(), Arc::clone(&gate));
        StallGate { gate }
    }

    /// Makes every bounded deletion of a folder under `root` (`before_deleting`) block until the returned gate is
    /// released or dropped, while everything else of `root` still answers, as a share does that holds one file. A
    /// later `stall_deletions` of the same root puts a new gate in place. Def: T35-R36. Use: the same.
    pub fn stall_deletions(&self, root: &str) -> StallGate {
        let gate = Gate::default();
        lock(&self.state).deletion_stalls.insert(root.to_string(), Arc::clone(&gate));
        StallGate { gate }
    }

    /// How many times `before_deleting(dir)` was called for exactly this folder, each counted as the call came in,
    /// before a stall held it. Def: T35-R36. Use: the same.
    pub fn deletions(&self, dir: &Path) -> usize {
        lock(&self.state).deletions.get(dir).copied().unwrap_or(0)
    }

    /// Sets what `access(root)` reports (design part 7.1's job.log line); while `set_reach(root, Unreachable(..))`
    /// holds, `access(root)` is None, as after a failed reach of the real connector. Def: T3-17. Use: T3-17.
    pub fn set_access(&self, root: &str, access: &'static str) {
        lock(&self.state).access.insert(root.to_string(), access);
    }

    /// Makes `free_bytes(root)` Err(io::Error::other(message)) while `reach` still answers (Ruling W21); a later
    /// `set_free(root, ..)` clears it. Def: T3-17. Use: T3-17.
    pub fn set_free_error(&self, root: &str, message: &str) {
        lock(&self.state).free_errors.insert(root.to_string(), message.to_string());
    }

    /// How many times `reach(root)` was called, each counted as the call came in, before a stall held it.
    /// Def: PR #14 review round 1 (R33). Use: PR #14 review round 1 (R33, R34, R11).
    pub fn reaches(&self, root: &str) -> usize {
        lock(&self.state).reaches.get(root).copied().unwrap_or(0)
    }

    /// How many times `free_bytes(root)` was called, answered or failed, each counted as the call came in, before a
    /// stall held it. Def: PR #14 review round 1 (R33). Use: PR #14 review round 1 (R33, R34, R11).
    pub fn free_reads(&self, root: &str) -> usize {
        lock(&self.state).free_reads.get(root).copied().unwrap_or(0)
    }

    /// How many times `before_listing(dir)` was called for exactly this folder, not for one below it, each counted as
    /// the call came in, before a stall held it. Def: LF-T3.
    pub fn listings(&self, dir: &str) -> usize {
        lock(&self.state).listings.get(Path::new(dir)).copied().unwrap_or(0)
    }

    /// Lets the next `calls` calls of `reach(root)` answer as before; the call after them, and every later one, answers
    /// `reach`, as if `set_reach(root, reach)` had run just before it, so `free_bytes` and `access` follow from then
    /// on. A later `set_reach_after` of the same root replaces the countdown. Def: PR #14 review round 1 (R28).
    /// Use: PR #14 review round 1 (R28).
    pub fn set_reach_after(&self, root: &str, calls: usize, reach: Reach) {
        lock(&self.state).reach_after.insert(root.to_string(), (calls, reach, None));
    }

    /// `set_reach_after` with what `refuse(root, why)` sets: the share answers `calls` more times, and is then gone.
    /// Def: the desktop app's engine part, task 9. Use: the same.
    pub fn refuse_after(&self, root: &str, calls: usize, why: NoReach) {
        lock(&self.state).reach_after.insert(root.to_string(), (calls, refused(root, why), Some(why)));
    }

    /// How many times `ask_again(root)` was called. Def: the desktop app's engine part, task 9. Use: the same.
    pub fn asked_again(&self, root: &str) -> usize {
        lock(&self.state).asked_again.get(root).copied().unwrap_or(0)
    }

    /// Makes `try_login` take this login at `share`; it refuses every other one with `LoginRefused`. A share that
    /// `refuse` was told of answers a login with that reason, and one that is stalled holds it. The text beside the
    /// reason is `the fake refused it: ` and the reason's name. Def: the desktop app's engine part, task 12. Use: the
    /// same.
    pub fn accept_login(&self, share: &str, user: &str, secret_half: &str) {
        lock(&self.state).accepted.push([share, user, secret_half].map(str::to_string));
    }

    /// How many times `try_login` was called. Def: the desktop app's engine part, task 12. Use: the same.
    pub fn logins(&self) -> usize {
        lock(&self.state).logins
    }

    /// Makes every later `reach`, `free_bytes` and `try_login` panic, with all that it was given in the panic's text.
    /// Def: the desktop app's engine part, task 12. Use: the same.
    pub fn panic_with_what_comes(&self) {
        lock(&self.state).panics = true;
    }

    /// Lets the next `reads` calls of `free_bytes(root)` answer as before; every later one answers `bytes`, as if
    /// `set_free(root, bytes)` had run just before it. A later `set_free_after` of the same root replaces the
    /// countdown. Def: T35-5. Use: T35-5.
    pub fn set_free_after(&self, root: &str, reads: usize, bytes: u64) {
        lock(&self.state).free_after.insert(root.to_string(), (reads, bytes));
    }

    /// Waits while `root`'s stall is closed, with no lock of the fake held, so other roots answer (engine.md:584).
    fn pass(&self, root: &str) {
        let gate = lock(&self.state).stalls.get(root).cloned();
        wait_open(gate);
    }

    /// Panics with `root` when `panic_with_what_comes` was called.
    fn may_panic(&self, root: &str) {
        let panics = lock(&self.state).panics;
        assert!(!panics, "the fake was made to panic at {root}");
    }
}

/// What `reach` answers for a root that is refused for the reason `why`.
fn refused(root: &str, why: NoReach) -> Reach {
    Reach::Unreachable(format!("{root} was refused: {why:?}"))
}

/// Waits while `gate` is closed, counted as one of its waiting calls; returns at once with no gate.
fn wait_open(gate: Option<Gate>) {
    let Some(gate) = gate else {
        return;
    };
    let (state, opened) = &*gate;
    let mut state = lock(state);
    if state.open {
        return;
    }
    state.waiting += 1;
    opened.notify_all();
    let mut state = opened.wait_while(state, |state| !state.open).unwrap_or_else(PoisonError::into_inner);
    state.waiting -= 1;
}

/// A stall `FakeShares::stall` made (engine.md:584). Dropping it releases it. Def: T3-17. Use: T3-17.
pub struct StallGate {
    gate: Gate,
}

impl StallGate {
    /// Lets every waiting and later call through. Def: T3-17. Use: T3-17.
    pub fn release(&self) {
        let (state, opened) = &*self.gate;
        lock(state).open = true;
        opened.notify_all();
    }

    /// Whether a call waits on the gate within `timeout`, so a test knows the step has reached the share.
    /// Def: T3-17. Use: T3-17.
    pub fn wait_for_caller(&self, timeout: Duration) -> bool {
        let (state, called) = &*self.gate;
        let state = lock(state);
        let waited = called.wait_timeout_while(state, timeout, |state| state.waiting == 0);
        let (state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        state.waiting > 0
    }
}

impl Drop for StallGate {
    fn drop(&mut self) {
        self.release();
    }
}

impl Default for FakeShares {
    fn default() -> FakeShares {
        FakeShares::new()
    }
}

impl ShareConnector for FakeShares {
    fn reach(&self, root: &str) -> Reach {
        *lock(&self.state).reaches.entry(root.to_string()).or_default() += 1;
        self.pass(root);
        self.may_panic(root);
        let mut state = lock(&self.state);
        // `set_reach_after`'s countdown: answer as before while calls are left, then take the new answer for good.
        match state.reach_after.remove(root) {
            Some((left, reach, why)) if left > 0 => {
                state.reach_after.insert(root.to_string(), (left - 1, reach, why));
            }
            Some((_, reach, why)) => state.answer(root, reach, why),
            None => {}
        }
        state.reach.get(root).cloned().unwrap_or(Reach::Reachable)
    }

    fn free_bytes(&self, root: &str) -> io::Result<u64> {
        *lock(&self.state).free_reads.entry(root.to_string()).or_default() += 1;
        self.pass(root);
        self.may_panic(root);
        let mut state = lock(&self.state);
        // `set_free_after`'s countdown: answer as before while reads are left, then take the new free bytes for good.
        match state.free_after.remove(root) {
            Some((left, bytes)) if left > 0 => {
                state.free_after.insert(root.to_string(), (left - 1, bytes));
            }
            Some((_, bytes)) => {
                state.free.insert(root.to_string(), bytes);
                state.free_errors.remove(root);
            }
            None => {}
        }
        if let Some(Reach::Unreachable(message)) = state.reach.get(root) {
            return Err(io::Error::other(message.clone()));
        }
        if let Some(message) = state.free_errors.get(root) {
            return Err(io::Error::other(message.clone()));
        }
        Ok(state.free.get(root).copied().unwrap_or(u64::MAX))
    }

    fn volume(&self, root: &str) -> Option<String> {
        Some(lock(&self.state).volumes.get(root).cloned().unwrap_or_else(|| root.to_string()))
    }

    fn access(&self, root: &str) -> Option<&'static str> {
        // A failed reach leaves no access, as ShareConnector::access says and Shares::reach does.
        let state = lock(&self.state);
        if let Some(Reach::Unreachable(_)) = state.reach.get(root) {
            return None;
        }
        state.access.get(root).copied()
    }

    fn refusal(&self, root: &str) -> Option<NoReach> {
        lock(&self.state).refusals.get(root).copied()
    }

    fn ask_again(&self, root: &str) {
        *lock(&self.state).asked_again.entry(root.to_string()).or_default() += 1;
    }

    fn try_login(&self, share: &str, user: &str, typed: &str) -> Result<(), (NoReach, String)> {
        lock(&self.state).logins += 1;
        self.pass(share);
        let state = lock(&self.state);
        let accepted = state.accepted.iter().any(|login| *login == [share, user, typed]);
        let (panics, refusal) = (state.panics, state.refusals.get(share).copied());
        drop(state);
        // The text holds the made-up password on purpose: a test looks for it in all that the engine writes. CodeQL
        // takes the same text in `assert!` for a leak.
        if panics {
            std::panic::panic_any(format!("the fake was made to panic at {share} with {user} and {typed}"));
        }
        let why = match refusal {
            Some(why) => why,
            None if accepted => return Ok(()),
            None => NoReach::LoginRefused,
        };
        Err((why, format!("the fake refused it: {why:?}")))
    }

    fn before_listing(&self, dir: &Path) {
        *lock(&self.state).listings.entry(dir.to_path_buf()).or_default() += 1;
        let gate = lock(&self.state).listing_stalls.iter().find(|(root, _)| dir.starts_with(root)).map(|(_, gate)| {
            Arc::clone(gate)
        });
        wait_open(gate);
    }

    fn before_deleting(&self, dir: &Path) {
        let gate = {
            let mut state = lock(&self.state);
            *state.deletions.entry(dir.to_path_buf()).or_default() += 1;
            state.deletion_stalls.iter().find(|(root, _)| dir.starts_with(root)).map(|(_, gate)| Arc::clone(gate))
        };
        wait_open(gate);
    }
}

/// A secret store that keeps its secrets in memory (spec 4.3, design part 4.2). Def: T8. Use: T22 to T29.
pub struct MemorySecrets {
    secrets: Mutex<BTreeMap<String, String>>,
    /// What every `set` fails with after `refuse_sets`; None until then.
    refusal: Mutex<Option<String>>,
    /// What every `remove` fails with after `refuse_removes`; None until then.
    removal_refusal: Mutex<Option<String>>,
}

impl MemorySecrets {
    /// An empty store (design part 4.2). Def: T8. Use: T22 to T29.
    pub fn new() -> MemorySecrets {
        MemorySecrets { secrets: Mutex::default(), refusal: Mutex::new(None), removal_refusal: Mutex::new(None) }
    }

    /// The store with `name` already set to `value` (design part 4.2). Def: T8. Use: T22 to T29.
    pub fn with(self, name: &str, value: &str) -> MemorySecrets {
        lock(&self.secrets).insert(name.to_string(), value.to_string());
        self
    }

    /// Makes every later `set` fail with Err(reason), storing nothing, as Credential Manager's `set` can: a value over
    /// 2560 bytes, or a logon session with no vault (Ruling W13). Def: PR #14 review round 1 (R24).
    /// Use: PR #14 review round 1 (R24).
    pub fn refuse_sets(&self, reason: &str) {
        *lock(&self.refusal) = Some(reason.to_string());
    }

    /// Makes every later `remove` fail with Err(reason), removing nothing, as Credential Manager's `remove` can.
    /// Def: phase 3 pull request 5, Task 14. Use: the same.
    pub fn refuse_removes(&self, reason: &str) {
        *lock(&self.removal_refusal) = Some(reason.to_string());
    }

    /// Removes `name`. A test double's removal, as the owner deleting a Credential Manager entry by hand; the engine
    /// never removes a secret (design part 4.2). Def: T4-9. Use: T4-9.
    pub fn forget(&self, name: &str) {
        lock(&self.secrets).remove(name);
    }
}

impl Default for MemorySecrets {
    fn default() -> MemorySecrets {
        MemorySecrets::new()
    }
}

impl SecretStore for MemorySecrets {
    fn get(&self, name: &str) -> Option<String> {
        lock(&self.secrets).get(name).cloned()
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        if let Some(reason) = lock(&self.refusal).as_ref() {
            return Err(reason.clone());
        }
        lock(&self.secrets).insert(name.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        if let Some(reason) = lock(&self.removal_refusal).as_ref() {
            return Err(reason.clone());
        }
        lock(&self.secrets).remove(name);
        Ok(())
    }
}

/// A reader over a channel of byte chunks: it ends when every sender is gone, as a pipe does (Ruling T8-e).
struct ChannelReader {
    chunks: Receiver<Vec<u8>>,
    current: Vec<u8>,
    taken: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        while self.taken == self.current.len() {
            match self.chunks.recv() {
                Ok(chunk) => {
                    self.current = chunk;
                    self.taken = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let count = buf.len().min(self.current.len() - self.taken);
        buf[..count].copy_from_slice(&self.current[self.taken..self.taken + count]);
        self.taken += count;
        Ok(count)
    }
}

/// A writer that sends each write as one chunk. It fails with BrokenPipe once the reader is gone (Ruling T8-e).
struct ChannelWriter {
    chunks: Sender<Vec<u8>>,
}

impl Write for ChannelWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.chunks
            .send(buf.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "the other end of the stream is closed"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// One end of an in-memory duplex stream over a pair of byte channels.
fn stream_end(incoming: Receiver<Vec<u8>>, outgoing: Sender<Vec<u8>>) -> IpcStream {
    IpcStream {
        reader: Box::new(BufReader::new(ChannelReader { chunks: incoming, current: Vec::new(), taken: 0 })),
        writer: Box::new(ChannelWriter { chunks: outgoing }),
    }
}

/// The engine's end of an in-memory pipe (spec 4.3, design part 4.2, Ruling T8-e). `accept` hands out the server end of
/// each connection a `MemoryConnector` makes. Def: T8. Use: T22 to T29.
pub struct MemoryIpc {
    incoming: Mutex<Receiver<IpcStream>>,
    /// Set by `close` (Ruling W10).
    closed: AtomicBool,
}

/// How often a waiting `MemoryIpc::accept` looks at `closed`.
const MEMORY_ACCEPT_POLL: Duration = Duration::from_millis(10);

/// The client's end of an in-memory pipe, or a connector that always fails (spec 4.3, design part 4.2, Ruling T8-e).
/// Clones connect to the same `MemoryIpc`. Def: T8. Use: T22 to T29.
#[derive(Clone)]
pub struct MemoryConnector {
    /// The way to the `MemoryIpc`; None for a connector built by `failing`.
    to_server: Option<Sender<IpcStream>>,
    /// What `connect` returns when there is no way through.
    error: ConnectError,
}

impl MemoryIpc {
    /// A pipe nobody has connected to, and the connector that connects to it (Ruling T8-e). Def: T8. Use: T22 to T29.
    pub fn new() -> (MemoryIpc, MemoryConnector) {
        let (to_server, incoming) = channel();
        let connector = MemoryConnector { to_server: Some(to_server), error: ConnectError::NotRunning };
        (MemoryIpc { incoming: Mutex::new(incoming), closed: AtomicBool::new(false) }, connector)
    }
}

impl IpcTransport for MemoryIpc {
    /// Waits for a client. Fails with BrokenPipe after `close`, which wakes a waiting accept within
    /// `MEMORY_ACCEPT_POLL`, and once every connector is dropped, which leaves no way in (Ruling T8-e; ctl's scripted
    /// peer relies on it, `crates/ctl/src/engine_cmds.rs:428-432`).
    fn accept(&self) -> io::Result<IpcStream> {
        let incoming = lock(&self.incoming);
        loop {
            // Read before each wait and after it, so no stream is handed out once `close` ran.
            if self.closed.load(Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "the transport is closed"));
            }
            match incoming.recv_timeout(MEMORY_ACCEPT_POLL) {
                // The stream drops, so its client reads end of file, as the real server drops its instance.
                Ok(_) if self.closed.load(Ordering::SeqCst) => {
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "the transport is closed"));
                }
                Ok(stream) => return Ok(stream),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "every connector to the pipe is gone"));
                }
            }
        }
    }

    /// Sets `closed` (Ruling W10).
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

impl MemoryConnector {
    /// A connector whose `connect` always returns `error` (design part 4.2). Def: T8. Use: T22 to T29.
    pub fn failing(error: ConnectError) -> MemoryConnector {
        MemoryConnector { to_server: None, error }
    }
}

impl IpcConnector for MemoryConnector {
    /// Connects to the `MemoryIpc`, or returns the error of `failing`. A `MemoryIpc` that is gone is `NotRunning`.
    fn connect(&self) -> Result<IpcStream, ConnectError> {
        let to_server = self.to_server.as_ref().ok_or(self.error)?;
        let (client_writes, server_reads) = channel();
        let (server_writes, client_reads) = channel();
        to_server.send(stream_end(server_reads, server_writes)).map_err(|_| ConnectError::NotRunning)?;
        Ok(stream_end(client_reads, client_writes))
    }
}

/// What a `FakeHost` has been told besides its date and its clock.
#[derive(Default)]
struct HostState {
    labels: BTreeMap<PathBuf, String>,
    running: Vec<String>,
    app_key: Option<String>,
    key_trouble: Option<String>,
    key_brought: usize,
    debug_log: Option<PathBuf>,
    writable: BTreeSet<PathBuf>,
    optical: Vec<String>,
    optical_asked: usize,
}

/// A host with a date and a clock fixed until a test moves the clock (`set_now_ms`), and no registration key, no debug
/// log, no running programs and no volume label until a test sets one (spec 4.3, design part 4.2). It knows no default
/// install path. Its clock in milliseconds starts at `now_unix` times 1000, its local time is a clock reading read as
/// UTC, no path is user-writable and it has no optical drive until a test sets one. The date is a setting: moving the
/// clock leaves it.
/// Def: T8. Use: T11, T13, T14, T22 to T29.
pub struct FakeHost {
    local_date: String,
    /// The clock, in milliseconds since the Unix epoch; only `set_now_ms` moves it.
    now_ms: AtomicU64,
    state: Mutex<HostState>,
}

impl FakeHost {
    /// A host whose clock reads `now_unix` and whose calendar date is `local_date` (`yyyy-MM-dd`) (design part 4.2).
    /// Def: T8. Use: T11, T13, T14, T22 to T29.
    pub fn new(local_date: &str, now_unix: u64) -> FakeHost {
        FakeHost { local_date: local_date.to_string(), now_ms: AtomicU64::new(now_unix * 1000), state: Mutex::default() }
    }

    /// Moves the clock to `unix_ms`, which `now_ms` then reads, and `now_unix` in whole seconds; nothing else changes,
    /// so a test can tell one clock read from another (W16, R23.4, R23.7). Def: PR #14 review round 1 (R20).
    /// Use: PR #14 review round 1 (R20).
    pub fn set_now_ms(&self, unix_ms: u64) {
        self.now_ms.store(unix_ms, Ordering::SeqCst);
    }

    /// Gives the disc at `root` the volume label `label` (design part 4.2). Def: T8. Use: T11, T13, T14, T22 to T29.
    pub fn set_label(&self, root: &Path, label: &str) {
        lock(&self.state).labels.insert(root.to_path_buf(), label.to_string());
    }

    /// Sets the image names `running_processes` reports (design part 4.2). Def: T8. Use: T11, T13, T14, T22 to T29.
    pub fn set_running(&self, names: Vec<String>) {
        lock(&self.state).running = names;
    }

    /// Sets the registration key `makemkv_app_key` reports (design part 4.2). Def: T8. Use: T11, T13, T14, T22 to T29.
    pub fn set_app_key(&self, key: &str) {
        lock(&self.state).app_key = Some(key.to_string());
    }

    /// Makes `bring_makemkv_key` fail with `reason`. Def: Administrator protection, task 5. Use: the same.
    pub fn set_key_trouble(&self, reason: &str) {
        lock(&self.state).key_trouble = Some(reason.to_string());
    }

    /// How often `bring_makemkv_key` has been called. Def: Administrator protection, task 5. Use: the same.
    pub fn key_brought(&self) -> usize {
        lock(&self.state).key_brought
    }

    /// Sets the path `makemkv_debug_log` reports (design part 4.2). Def: T8. Use: T11, T13, T14, T22 to T29.
    pub fn set_debug_log(&self, path: &Path) {
        lock(&self.state).debug_log = Some(path.to_path_buf());
    }

    /// Makes `user_writable` answer true for exactly `path` (design part 3.6). Def: T3-7. Use: T3-22.
    pub fn set_writable(&self, path: &Path) {
        lock(&self.state).writable.insert(path.to_path_buf());
    }

    /// Sets the drives `optical_drives` reports, in any order. Def: the desktop app's engine part, task 2. Use: the
    /// same.
    pub fn set_optical_drives(&self, drives: &[&str]) {
        lock(&self.state).optical = drives.iter().map(|drive| drive.to_string()).collect();
    }

    /// How often `optical_drives` has been asked, so a test can tell that a new list was read. Def: the desktop app's
    /// engine part, task 2. Use: the same.
    pub fn optical_asked(&self) -> usize {
        lock(&self.state).optical_asked
    }
}

impl Host for FakeHost {
    fn now_unix(&self) -> u64 {
        self.now_ms.load(Ordering::SeqCst) / 1000
    }

    fn now_ms(&self) -> u64 {
        self.now_ms.load(Ordering::SeqCst)
    }

    fn local_date(&self) -> String {
        self.local_date.clone()
    }

    fn local_time(&self, unix_ms: u64) -> String {
        format_local_time(unix_ms, 0)
    }

    fn makemkv_app_key(&self) -> Option<String> {
        lock(&self.state).app_key.clone()
    }

    fn bring_makemkv_key(&self) -> Result<(), String> {
        let mut state = lock(&self.state);
        state.key_brought += 1;
        state.key_trouble.clone().map_or(Ok(()), Err)
    }

    fn makemkv_debug_log(&self) -> Option<PathBuf> {
        lock(&self.state).debug_log.clone()
    }

    fn running_processes(&self) -> Vec<String> {
        lock(&self.state).running.clone()
    }

    fn volume_label(&self, root: &Path) -> Option<String> {
        lock(&self.state).labels.get(root).cloned()
    }

    fn default_install_path(&self, _tool: Tool) -> Option<PathBuf> {
        None
    }

    fn user_writable(&self, path: &Path) -> bool {
        lock(&self.state).writable.contains(path)
    }

    fn optical_drives(&self) -> Vec<String> {
        let mut state = lock(&self.state);
        state.optical_asked += 1;
        let mut drives = state.optical.clone();
        drives.sort();
        drives
    }
}

/// A `KillHandle` that calls `kill`, for a test's own `GuardedChild` that starts no process (Ruling T8-d keeps every
/// other `KillHandle` this crate's). Def: the engine step's task 7. Use: the engine's menu map step's tests.
pub fn kill_handle(kill: impl Fn() -> io::Result<()> + Send + Sync + 'static) -> KillHandle {
    KillHandle(Arc::new(kill))
}

/// A PC as a test describes it, for `lazymkvctl setup`. Each field is what the trait's function of a similar name
/// answers. Its clock begins at zero, `UNIX` in Unix time, and only `pause` moves it, but for `real_time`. A list with
/// moments says what is so from each of them on, in their order. Def: the installer's tasks, task 5. Use: lazymkv-ctl.
pub struct FakePc {
    pub raised: bool,
    pub windows: WindowsKind,
    pub own: Result<String, String>,
    /// The user of the program, whose account `own` is not with Administrator protection.
    pub user: Result<String, String>,
    pub signed_in: Option<String>,
    /// What Windows says of each SID. One that is missing here is `Unknown`.
    pub accounts: BTreeMap<String, AccountName>,
    pub tasks: Result<Vec<TaskThere>, String>,
    pub program_folder: Option<PathBuf>,
    pub data_folder: Option<PathBuf>,
    pub app_folder: Option<PathBuf>,
    pub user_folder: Option<PathBuf>,
    /// What an ordinary program can change.
    pub changeable: Vec<PathBuf>,
    /// What the look at the data folder says, also the one with which it is held.
    pub data_look: Result<(), String>,
    /// What every look but the first one says, when that is something else.
    pub later_look: Option<Result<(), String>>,
    /// How often it was looked.
    pub looks: Cell<u32>,
    /// The same for the app's folder.
    pub app_look: Result<(), String>,
    /// What an ordinary program does right before a folder is held, with true, and right after it, with false.
    pub around_hold: Option<Box<dyn Fn(bool)>>,
    /// Which programs of lazymkv run.
    pub at: Vec<(Duration, Running)>,
    /// Which run once the engine's task was started, the moments counted from there. Err when it does not start.
    pub start: Result<Vec<(Duration, Running)>, String>,
    /// How many of the first starts Windows takes and does nothing with, as for a task whose program still runs.
    pub ignored_starts: u32,
    /// How often the engine's task was started.
    pub engine_starts: Cell<u32>,
    /// Why Windows does not say what runs.
    pub no_list: Option<String>,
    /// What `close_app` answers.
    pub close: Vec<(Duration, Result<bool, String>)>,
    /// Whether the app ends once `close_app` has told it to.
    pub app_ends: bool,
    /// What `as_user` answers, one after the other. After the last one each program ends with 0.
    pub user_codes: Vec<Result<Option<i32>, String>>,
    /// The arguments of each program that `as_user` was asked to run.
    pub started: RefCell<Vec<Vec<String>>>,
    /// What `forget_passwords` answers.
    pub passwords: Result<(), String>,
    /// Whether it was asked to.
    pub forgotten: Cell<bool>,
    /// The numbers of other programs that run, as Setup's own.
    pub others: Vec<u32>,
    /// The ones among them that `when_ended` waits for. None of them ends.
    pub watched: RefCell<Vec<u32>>,
    /// Why Windows does not let one of them be watched.
    pub no_watch: Option<String>,
    /// How far `pause` has moved the clock.
    pub clock: Cell<Duration>,
    /// When the engine's task was started.
    pub engine_started: Cell<Option<Duration>>,
    /// Whether `close_app` has told the app to end.
    pub app_told: Cell<bool>,
    /// `real_time`'s part.
    pub real: Option<RealTime>,
}

/// The clock of `FakePc::real_time`, and what runs.
pub struct RealTime {
    pub since: Instant,
    pub running: Box<dyn Fn() -> Running>,
}

/// What holds at `now`: the last entry whose moment has come.
fn latest<T>(entries: &[(Duration, T)], now: Duration) -> Option<&T> {
    entries.iter().rev().find(|(from, _)| *from <= now).map(|(_, entry)| entry)
}

impl FakePc {
    /// The SID of the account "Ada".
    pub const ADA: &str = "S-1-5-21-1000-2000-3000-1001";
    /// The SID of the account "Jürgen".
    pub const JUERGEN: &str = "S-1-5-21-1000-2000-3000-1002";
    /// The SID of the hidden account that Windows makes for Ada's raised programs, named "ADMIN_Ada".
    pub const HIDDEN: &str = "S-1-5-21-1000-2000-3000-1009";
    /// The Unix time at which its clock begins.
    pub const UNIX: u64 = 1_800_000_000;

    /// An x64 PC with Windows 11 that never had lazymkv, with the administrator Ada at its desktop. Its accounts are
    /// Ada and Jürgen, and the hidden account of `protected`. lazymkv's folders would be below `folder`, and neither is
    /// made.
    pub fn fresh(folder: &Path) -> FakePc {
        let accounts = [(FakePc::ADA, "Ada"), (FakePc::JUERGEN, "Jürgen"), (FakePc::HIDDEN, "ADMIN_Ada")];
        FakePc {
            raised: true,
            windows: WindowsKind { build: Some(26_100), processor: Some("AMD64".into()) },
            own: Ok(FakePc::ADA.into()),
            user: Ok(FakePc::ADA.into()),
            signed_in: Some(FakePc::ADA.into()),
            accounts: accounts.map(|(sid, name)| (sid.to_string(), AccountName::Named(name.into()))).into(),
            tasks: Ok(Vec::new()),
            program_folder: Some(folder.join("Program Files").join("lazymkv")),
            data_folder: Some(folder.join("ProgramData").join("lazymkv")),
            app_folder: Some(folder.join("ProgramData").join("lazymkv-app")),
            user_folder: Some(folder.join("Local").join("lazymkv")),
            changeable: Vec::new(),
            data_look: Ok(()),
            later_look: None,
            looks: Cell::default(),
            app_look: Ok(()),
            around_hold: None,
            at: Vec::new(),
            start: Ok(Vec::new()),
            no_list: None,
            close: Vec::new(),
            app_ends: false,
            user_codes: Vec::new(),
            started: RefCell::default(),
            passwords: Ok(()),
            forgotten: Cell::default(),
            others: Vec::new(),
            watched: RefCell::default(),
            no_watch: None,
            clock: Cell::default(),
            ignored_starts: 0,
            engine_starts: Cell::default(),
            engine_started: Cell::default(),
            app_told: Cell::default(),
            real: None,
        }
    }

    /// A PC whose clock is the real one, on which `running` says what runs, for a test with a whole engine. `pause`
    /// sleeps. Def: the installer's tasks, task 6. Use: the same.
    pub fn real_time(running: impl Fn() -> Running + 'static) -> FakePc {
        let real = RealTime { since: Instant::now(), running: Box::new(running) };
        FakePc { real: Some(real), ..FakePc::fresh(Path::new("no-such-folder")) }
    }

    /// Windows' Administrator protection is on: the program runs as the hidden account, and its user is still `user`.
    /// Def: Administrator protection, task 2. Use: lazymkv-ctl.
    pub fn protected(self) -> FakePc {
        FakePc { own: Ok(FakePc::HIDDEN.into()), ..self }
    }

    /// From `moment` on, `running` is what runs.
    pub fn until(mut self, moment: Duration, running: Running) -> FakePc {
        self.at.push((moment, running));
        self
    }

    /// The app ends once it is told to.
    pub fn ends_when_told(self) -> FakePc {
        FakePc { app_ends: true, ..self }
    }

    /// No app listens for the event that ends it.
    pub fn without_event(self) -> FakePc {
        FakePc { close: vec![(Duration::ZERO, Ok(false))], ..self }
    }

    pub fn app_was_told(&self) -> bool {
        self.app_told.get()
    }

    /// The engine's task starts `running`, which stays.
    pub fn starts(self, running: Running) -> FakePc {
        FakePc { start: Ok(vec![(Duration::ZERO, running)]), ..self }
    }

    /// The engine's task starts the engine, which runs for `time`.
    pub fn starts_and_ends_after(self, time: Duration) -> FakePc {
        let engine = Running { engine: true, app: false };
        FakePc { start: Ok(vec![(Duration::ZERO, engine), (time, Running::default())]), ..self }
    }

    /// An engine left `message` in the data folder, at `time`, as the reason why it did not start. The message is one
    /// that JSON holds as it is.
    pub fn refused(self, time: u64, message: &str) -> FakePc {
        let folder = self.data_folder.as_ref().expect("a data folder");
        std::fs::create_dir_all(folder).unwrap();
        let text = format!(r#"{{"time":{time},"version":"0.2.0","message":"{message}"}}"#);
        std::fs::write(folder.join(START_REFUSED_FILE), text).unwrap();
        self
    }

    /// The arguments of each program that `as_user` was asked to run.
    pub fn started(&self) -> Vec<Vec<String>> {
        self.started.borrow().clone()
    }

    pub fn passwords_forgotten(&self) -> bool {
        self.forgotten.get()
    }

    /// The engine's log.
    pub fn log(&self) -> PathBuf {
        self.data_folder.as_ref().expect("a data folder").join("engine.log")
    }

    /// Holds the folder that is at `path` by then. What `look` says of it is asked only if there is one.
    fn hold(&self, path: &Path, look: impl Fn() -> Result<(), String>) -> Result<Option<HeldFolder>, String> {
        let others = |before| self.around_hold.iter().for_each(|act| act(before));
        others(true);
        let held = hold(path);
        others(false);
        let held = held?;
        if held.is_some() {
            look()?;
        }
        Ok(held)
    }
}

/// Holds the folder `path` as the real PC does, whoever it belongs to.
#[cfg(windows)]
fn hold(path: &Path) -> Result<Option<HeldFolder>, String> {
    crate::win::hold(path, "the stand-in")
}

/// Opens the folder `path`. Here that keeps nobody from anything, but a link is refused as on Windows.
#[cfg(not(windows))]
fn hold(path: &Path) -> Result<Option<HeldFolder>, String> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Err(format!("{} is a link or a file, not a folder", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    }
    let folder = std::fs::File::open(path).map_err(|error| error.to_string())?;
    Ok(Some(HeldFolder { _inside: None, _folder: folder }))
}

impl SetupPc for FakePc {
    fn raised(&self) -> bool {
        self.raised
    }

    fn windows(&self) -> WindowsKind {
        self.windows.clone()
    }

    fn own_sid(&self) -> Result<String, String> {
        self.own.clone()
    }

    fn user_sid(&self) -> Result<String, String> {
        self.user.clone()
    }

    fn signed_in_sid(&self) -> Option<String> {
        self.signed_in.clone()
    }

    fn account(&self, sid: &str) -> AccountName {
        self.accounts.get(sid).cloned().unwrap_or(AccountName::Unknown)
    }

    fn tasks(&self) -> Result<Vec<TaskThere>, String> {
        self.tasks.clone()
    }

    fn program_folder(&self) -> Option<PathBuf> {
        self.program_folder.clone()
    }

    fn data_folder(&self) -> Option<PathBuf> {
        self.data_folder.clone()
    }

    fn app_folder(&self) -> Option<PathBuf> {
        self.app_folder.clone()
    }

    fn user_folder(&self) -> Option<PathBuf> {
        self.user_folder.clone()
    }

    fn own_program(&self) -> Result<PathBuf, String> {
        Ok(PathBuf::from("lazymkvctl.exe"))
    }

    fn ordinary_may_change(&self, path: &Path) -> bool {
        self.changeable.iter().any(|changeable| changeable == path)
    }

    fn look_at_folder(&self, _path: &Path) -> Result<(), String> {
        self.looks.set(self.looks.get() + 1);
        self.later_look.as_ref().filter(|_| self.looks.get() > 1).unwrap_or(&self.data_look).clone()
    }

    fn look_at_app_folder(&self, _path: &Path) -> Result<(), String> {
        self.app_look.clone()
    }

    /// Its look counts as one, the first in `setup undo`.
    fn hold_folder(&self, path: &Path) -> Result<Option<HeldFolder>, String> {
        self.hold(path, || self.look_at_folder(path))
    }

    fn hold_app_folder(&self, path: &Path) -> Result<Option<HeldFolder>, String> {
        self.hold(path, || self.look_at_app_folder(path))
    }

    fn running(&self) -> Result<Running, String> {
        if let Some(detail) = &self.no_list {
            return Err(detail.clone());
        }
        if let Some(real) = &self.real {
            return Ok((real.running)());
        }
        let now = self.now();
        let started = self.engine_started.get().zip(self.start.as_ref().ok());
        let started = started.and_then(|(from, entries)| latest(entries, now.saturating_sub(from)));
        let mut running = started.or_else(|| latest(&self.at, now)).copied().unwrap_or_default();
        running.app &= !(self.app_ends && self.app_told.get());
        Ok(running)
    }

    fn close_app(&self) -> Result<bool, String> {
        let answer = latest(&self.close, self.now()).cloned().unwrap_or(Ok(true));
        self.app_told.set(self.app_told.get() || answer == Ok(true));
        answer
    }

    fn start_engine(&self) -> Result<(), String> {
        self.start.as_ref().map_err(String::clone)?;
        let earlier = self.engine_starts.replace(self.engine_starts.get() + 1);
        // A start of a task that already started does nothing.
        if earlier >= self.ignored_starts && self.engine_started.get().is_none() {
            self.engine_started.set(Some(self.now()));
        }
        Ok(())
    }

    /// It takes no time, but for a program that is ended.
    fn as_user(&self, program: &Path, args: &[&str], most: Duration) -> Result<Option<i32>, String> {
        assert_eq!(program, Path::new("lazymkvctl.exe"), "no other program is started as the user");
        let mut started = self.started.borrow_mut();
        let answer = self.user_codes.get(started.len()).cloned().unwrap_or(Ok(Some(0)));
        started.push(args.iter().map(|argument| argument.to_string()).collect());
        if answer == Ok(None) {
            self.pause(most);
        }
        answer
    }

    fn forget_passwords(&self) -> Result<(), String> {
        self.forgotten.set(true);
        self.passwords.clone()
    }

    fn when_ended(&self, pid: u32, _then: Box<dyn FnOnce() + Send>) -> Result<bool, String> {
        if !self.others.contains(&pid) {
            return Ok(false);
        }
        if let Some(detail) = &self.no_watch {
            return Err(detail.clone());
        }
        self.watched.borrow_mut().push(pid);
        Ok(true)
    }

    fn now(&self) -> Duration {
        self.real.as_ref().map_or(self.clock.get(), |real| real.since.elapsed())
    }

    fn unix(&self) -> u64 {
        FakePc::UNIX + self.now().as_secs()
    }

    fn pause(&self, time: Duration) {
        match &self.real {
            Some(_) => std::thread::sleep(time),
            None => {
                self.clock.set(self.clock.get() + time);
                // Nothing that a test describes takes so long, and a loop without an end would not fail.
                assert!(self.clock.get() < Duration::from_secs(86_400), "the clock of the stand-in ran for a day");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, BufRead, Write};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    use lazymkv_core::job::Tool;

    use super::*;
    use crate::{AppProgram, Autostart, ConnectError, DriveEvent, DriveWatcher, Ejector, GuardedChild, Host,
        IpcConnector, IpcTransport, KeepAwake, Platform, ProcessGuard, Reach, RunError, SecretStore, ShareConnector,
        Spawn, TaskKind, TaskState, Tray, TrayIcon, TrayMessage, TrayView};

    const SHORT: Duration = Duration::from_millis(10);

    fn arrived(drive: &str, root: &str) -> Option<DriveEvent> {
        Some(DriveEvent::Arrived { drive: drive.to_string(), root: PathBuf::from(root) })
    }

    #[test]
    fn scripted_drives_replay_arrivals_and_removals_in_order() {
        let (mut drives, script) = ScriptedDrives::new();
        script.arrive("tok0", Path::new("/discs/a"));
        assert_eq!(script.present(), vec![("tok0".to_string(), PathBuf::from("/discs/a"))]);
        assert_eq!(drives.present(), script.present());
        script.remove("tok0");
        assert!(drives.present().is_empty());
        assert_eq!(drives.next(SHORT), arrived("tok0", "/discs/a"));
        assert_eq!(drives.next(SHORT), Some(DriveEvent::Removed { drive: "tok0".to_string() }));
        assert_eq!(drives.next(SHORT), None);
    }

    #[test]
    fn a_fake_tray_keeps_what_it_was_given_for_the_test_to_read() {
        let tray = FakeTray::new();
        let handed_over: Box<dyn Tray> = Box::new(tray.clone());
        let view = |tooltip: &str| TrayView { icon: TrayIcon::Working, tooltip: tooltip.into(), lines: Vec::new() };
        let message = TrayMessage { title: "a title".into(), text: "a text".into(), tag: "job 1".into() };
        handed_over.show(&view("10%"));
        handed_over.message(&message);
        handed_over.show(&view("20%"));
        assert_eq!(tray.views(), vec![view("10%"), view("20%")]);
        assert_eq!(tray.messages(), vec![message]);
    }

    #[test]
    fn a_fake_app_runs_once_it_is_started_and_every_try_is_counted() {
        let app = FakeApp::new();
        let handed_over: Arc<dyn AppProgram> = Arc::new(app.clone());
        assert!(!handed_over.runs());
        assert_eq!(handed_over.start(), Ok(()));
        assert!(handed_over.runs());
        app.set_runs(false);
        assert!(!handed_over.runs());
        app.fail_start(Some("no such program"));
        for _ in 0..2 {
            assert_eq!(handed_over.start(), Err("no such program".to_string()));
        }
        assert!(!handed_over.runs());
        app.fail_start(None);
        assert_eq!(handed_over.start(), Ok(()));
        assert!(handed_over.runs());
        assert_eq!(app.starts(), 4);
    }

    #[test]
    fn a_fake_app_that_does_not_come_up_was_started_all_the_same() {
        let app = FakeApp::new();
        app.comes_up(false);
        assert_eq!(app.start(), Ok(()));
        assert!(!app.runs());
        app.comes_up(true);
        assert_eq!(app.start(), Ok(()));
        assert!(app.runs());
        assert_eq!(app.starts(), 2);
    }

    #[test]
    fn a_fake_autostart_has_no_tasks_until_they_are_registered() {
        let tasks = FakeAutostart::new();
        let handed_over: Box<dyn Autostart> = Box::new(tasks.clone());
        assert_eq!(handed_over.run(TaskKind::App), Err(RunError::Missing));
        assert_eq!(handed_over.install(), Ok(()));
        assert_eq!(handed_over.run(TaskKind::Engine), Ok(()));
        assert_eq!(handed_over.remove(), Ok(()));
        assert_eq!(handed_over.run(TaskKind::App), Err(RunError::Missing));
        let (app, engine) = (AutostartCall::Run(TaskKind::App), AutostartCall::Run(TaskKind::Engine));
        assert_eq!(tasks.calls(), [app, AutostartCall::Install, engine, AutostartCall::Remove, app]);
    }

    #[test]
    fn a_fake_autostart_fails_on_request_and_then_changes_nothing() {
        let tasks = FakeAutostart::new();
        tasks.fail_next("refused");
        assert_eq!(tasks.install(), Err("refused".to_string()));
        assert_eq!(tasks.run(TaskKind::App), Err(RunError::Missing));
        assert_eq!(tasks.install(), Ok(()));
        tasks.fail_next("stuck");
        assert_eq!(tasks.run(TaskKind::App), Err(RunError::Failed("stuck".to_string())));
        tasks.fail_next("kept");
        assert_eq!(tasks.remove(), Err("kept".to_string()));
        assert_eq!(tasks.run(TaskKind::App), Ok(()));
    }

    #[test]
    fn a_fake_autostart_says_how_its_tasks_stand() {
        let tasks = FakeAutostart::new();
        assert_eq!(tasks.state(TaskKind::Engine), Ok(TaskState::Missing));
        assert_eq!(tasks.install(), Ok(()));
        assert_eq!(tasks.state(TaskKind::Engine), Ok(TaskState::Ready));
        tasks.fail_next("no answer");
        assert_eq!(tasks.state(TaskKind::App), Err("no answer".to_string()));
        for answer in [Ok(TaskState::Off), Err("refused".to_string())] {
            tasks.set_state(answer.clone());
            assert_eq!(tasks.state(TaskKind::App), answer);
        }
        assert_eq!(tasks.calls()[..3], [AutostartCall::State(TaskKind::Engine), AutostartCall::Install,
            AutostartCall::State(TaskKind::Engine)]);
    }

    #[test]
    fn a_waiting_watcher_wakes_on_an_arrival() {
        let (mut drives, script) = ScriptedDrives::new();
        let later = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            script.arrive("tok1", Path::new("/discs/b"));
        });
        assert_eq!(drives.next(Duration::from_secs(5)), arrived("tok1", "/discs/b"));
        later.join().unwrap();
    }

    #[test]
    fn the_ejector_records_each_call_and_fails_on_request() {
        let ejector = RecordingEjector::new();
        assert_eq!(ejector.eject("tok0"), Ok(()));
        ejector.fail_next("stuck");
        assert_eq!(ejector.eject("tok0"), Err("stuck".to_string()));
        assert_eq!(ejector.eject("tok1"), Ok(()));
        assert_eq!(ejector.calls(), ["tok0", "tok0", "tok1"]);
    }

    #[test]
    fn an_ejector_with_removals_pushes_the_removal_it_causes() {
        let (mut drives, script) = ScriptedDrives::new();
        script.arrive("tok0", Path::new("/discs/a"));
        assert_eq!(drives.next(SHORT), arrived("tok0", "/discs/a"));
        let ejector = RecordingEjector::new().with_removals(script.clone());
        ejector.fail_next("stuck");
        assert_eq!(ejector.eject("tok0"), Err("stuck".to_string()));
        assert_eq!(drives.next(SHORT), None);
        assert_eq!(ejector.eject("tok0"), Ok(()));
        assert_eq!(drives.next(SHORT), Some(DriveEvent::Removed { drive: "tok0".to_string() }));
        assert!(script.present().is_empty());
    }

    #[test]
    fn keep_awake_counts_its_holders() {
        let awake = CountingKeepAwake::new();
        awake.acquire();
        awake.acquire();
        awake.release();
        assert_eq!(awake.holders(), 1);
        awake.release();
        awake.release();
        assert_eq!(awake.holders(), 0);
    }

    #[test]
    fn fake_shares_report_free_space_and_switchable_reach() {
        let shares = FakeShares::new();
        assert_eq!(shares.reach("/staging"), Reach::Reachable);
        assert_eq!(shares.free_bytes("/staging").unwrap(), u64::MAX);
        shares.set_free("/staging", 1_000);
        assert_eq!(shares.free_bytes("/staging").unwrap(), 1_000);
        assert_eq!(shares.free_bytes("/library").unwrap(), u64::MAX);
        shares.set_reach("/staging", Reach::Unreachable("cable out".to_string()));
        assert_eq!(shares.reach("/staging"), Reach::Unreachable("cable out".to_string()));
        assert_eq!(shares.free_bytes("/staging").unwrap_err().to_string(), "cable out");
        shares.set_reach("/staging", Reach::Reachable);
        assert_eq!(shares.free_bytes("/staging").unwrap(), 1_000);
    }

    #[test]
    fn a_stalled_root_blocks_reach_and_free_bytes_until_released() {
        let shares = Arc::new(FakeShares::new());
        let gate = shares.stall("/s");
        let (sent, got) = std::sync::mpsc::channel();
        let caller = Arc::clone(&shares);
        std::thread::spawn(move || sent.send((caller.reach("/s"), caller.free_bytes("/s").ok())).unwrap());
        assert!(gate.wait_for_caller(Duration::from_secs(5) * crate::testutil::ci_factor()));
        assert!(got.recv_timeout(Duration::from_millis(100)).is_err(), "reach went through a closed gate");
        assert_eq!(shares.reach("/m"), Reach::Reachable);
        gate.release();
        let answered = got.recv_timeout(Duration::from_secs(5) * crate::testutil::ci_factor()).unwrap();
        assert_eq!(answered, (Reach::Reachable, Some(u64::MAX)));
        drop(shares.stall("/s"));
        assert_eq!(shares.reach("/s"), Reach::Reachable);
    }

    #[test]
    fn a_stalled_listing_blocks_until_released_while_the_root_answers() {
        let shares = Arc::new(FakeShares::new());
        let gate = shares.stall_listings("/s");
        let (sent, got) = std::sync::mpsc::channel();
        let caller = Arc::clone(&shares);
        std::thread::spawn(move || {
            caller.before_listing(Path::new("/s/job/rip"));
            sent.send(()).unwrap();
        });
        assert!(gate.wait_for_caller(Duration::from_secs(5) * crate::testutil::ci_factor()));
        assert!(got.recv_timeout(Duration::from_millis(100)).is_err(), "a listing went through a closed gate");
        assert_eq!(shares.reach("/s"), Reach::Reachable);
        shares.before_listing(Path::new("/other/rip"));
        gate.release();
        got.recv_timeout(Duration::from_secs(5) * crate::testutil::ci_factor()).unwrap();
    }

    #[test]
    fn listings_are_counted_for_exactly_their_folder() {
        let shares = FakeShares::new();
        let (root, film) = (Path::new("/m"), Path::new("/m").join("film"));
        assert_eq!(shares.listings("/m"), 0);
        shares.before_listing(&film);
        assert_eq!(shares.listings("/m"), 0, "a folder below the root is not the root");
        shares.before_listing(root);
        shares.before_listing(root);
        assert_eq!((shares.listings("/m"), shares.listings(film.to_str().unwrap())), (2, 1));
    }

    #[test]
    fn free_space_changes_after_the_reads_it_was_given() {
        let shares = FakeShares::new();
        shares.set_free("/s", 500);
        shares.set_free_after("/s", 2, 7);
        assert_eq!(shares.free_bytes("/s").unwrap(), 500);
        assert_eq!(shares.free_bytes("/s").unwrap(), 500);
        assert_eq!(shares.free_bytes("/s").unwrap(), 7);
        assert_eq!(shares.free_bytes("/s").unwrap(), 7);
        assert_eq!(shares.free_bytes("/other").unwrap(), u64::MAX);
        shares.set_free_after("/s", 0, 9);
        assert_eq!(shares.free_bytes("/s").unwrap(), 9);
    }

    #[test]
    fn a_free_space_error_leaves_reach_and_set_free_clears_it() {
        let shares = FakeShares::new();
        shares.set_free_error("/s", "access is denied");
        assert_eq!(shares.reach("/s"), Reach::Reachable);
        assert_eq!(shares.free_bytes("/s").unwrap_err().to_string(), "access is denied");
        shares.set_free("/s", 7);
        assert_eq!(shares.free_bytes("/s").unwrap(), 7);
    }

    #[test]
    fn the_fake_reports_the_access_it_was_given() {
        let shares = FakeShares::new();
        assert_eq!(shares.access("/s"), None);
        shares.set_access("/s", "the session's access");
        assert_eq!(shares.access("/s"), Some("the session's access"));
        shares.set_access("/m", "lazymkv's stored credential");
        shares.set_reach("/s", Reach::Unreachable("cable out".to_string()));
        assert_eq!(shares.access("/s"), None);
        assert_eq!(shares.access("/m"), Some("lazymkv's stored credential"));
        shares.set_reach("/s", Reach::Reachable);
        assert_eq!(shares.access("/s"), Some("the session's access"));
    }

    /// A refused root gives its word until it is told otherwise; a root that is only unreachable gives none.
    #[test]
    fn the_fake_gives_the_reason_it_was_given() {
        let shares = FakeShares::new();
        assert_eq!(shares.refusal("/s"), None);
        shares.refuse("/s", NoReach::LoginRefused);
        assert!(matches!(shares.reach("/s"), Reach::Unreachable(_)));
        assert!(shares.free_bytes("/s").is_err());
        assert_eq!((shares.refusal("/s"), shares.refusal("/m")), (Some(NoReach::LoginRefused), None));
        shares.set_reach("/s", Reach::Unreachable("cable out".to_string()));
        assert_eq!(shares.refusal("/s"), None);
        shares.refuse("/s", NoReach::NoShare);
        shares.set_reach_after("/s", 0, Reach::Reachable);
        assert_eq!((shares.reach("/s"), shares.refusal("/s")), (Reach::Reachable, None));
        // A share that goes away has its reason only from then on.
        shares.refuse_after("/s", 1, NoReach::NoAnswer);
        assert_eq!((shares.reach("/s"), shares.refusal("/s")), (Reach::Reachable, None));
        assert!(matches!(shares.reach("/s"), Reach::Unreachable(_)));
        assert_eq!(shares.refusal("/s"), Some(NoReach::NoAnswer));
        shares.ask_again("/s");
        assert_eq!((shares.asked_again("/s"), shares.asked_again("/m")), (1, 0));
    }

    #[test]
    fn the_fake_counts_reaches_and_free_space_reads() {
        let shares = Arc::new(FakeShares::new());
        assert_eq!((shares.reaches("/s"), shares.free_reads("/s")), (0, 0));
        assert_eq!(shares.reach("/s"), Reach::Reachable);
        assert_eq!(shares.reach("/s"), Reach::Reachable);
        assert_eq!(shares.free_bytes("/s").unwrap(), u64::MAX);
        shares.set_reach("/m", Reach::Unreachable("cable out".to_string()));
        assert_eq!(shares.reach("/m"), Reach::Unreachable("cable out".to_string()));
        assert!(shares.free_bytes("/m").is_err());
        shares.set_free_error("/m", "access is denied");
        assert!(shares.free_bytes("/m").is_err());
        assert_eq!((shares.reaches("/s"), shares.free_reads("/s")), (2, 1));
        assert_eq!((shares.reaches("/m"), shares.free_reads("/m")), (1, 2));
        assert_eq!((shares.reaches("/t"), shares.free_reads("/t")), (0, 0));
        // A call is counted as it comes in, while a stall still holds it.
        let gate = shares.stall("/t");
        let caller = Arc::clone(&shares);
        let stalled = std::thread::spawn(move || caller.reach("/t"));
        assert!(gate.wait_for_caller(Duration::from_secs(5) * crate::testutil::ci_factor()));
        assert_eq!(shares.reaches("/t"), 1);
        gate.release();
        assert_eq!(stalled.join().unwrap(), Reach::Reachable);
        assert_eq!(shares.reaches("/t"), 1);
    }

    #[test]
    fn set_reach_after_answers_as_before_then_the_new_answer() {
        let shares = FakeShares::new();
        shares.set_free("/s", 7);
        shares.set_access("/s", "the session's access");
        shares.set_reach_after("/s", 2, Reach::Unreachable("cable out".to_string()));
        for _ in 0..2 {
            assert_eq!(shares.reach("/s"), Reach::Reachable);
            assert_eq!(shares.free_bytes("/s").unwrap(), 7);
            assert_eq!(shares.access("/s"), Some("the session's access"));
        }
        assert_eq!(shares.reach("/s"), Reach::Unreachable("cable out".to_string()));
        assert_eq!(shares.free_bytes("/s").unwrap_err().to_string(), "cable out");
        assert_eq!(shares.access("/s"), None);
        assert_eq!(shares.reach("/s"), Reach::Unreachable("cable out".to_string()));
        assert_eq!(shares.reach("/m"), Reach::Reachable);
        shares.set_reach("/s", Reach::Reachable);
        assert_eq!(shares.reach("/s"), Reach::Reachable);
        assert_eq!(shares.free_bytes("/s").unwrap(), 7);
    }

    #[test]
    fn roots_are_on_separate_volumes_until_joined() {
        let shares = FakeShares::new();
        assert_eq!(shares.volume("/staging"), Some("/staging".to_string()));
        assert_ne!(shares.volume("/staging"), shares.volume("/library"));
        shares.same_volume("/staging", "/library");
        assert_eq!(shares.volume("/library"), shares.volume("/staging"));
        assert_ne!(shares.volume("/tuning"), shares.volume("/staging"));
    }

    #[test]
    fn memory_secrets_round_trip() {
        let secrets = MemorySecrets::new().with("tmdb_token", "t0k");
        assert_eq!(secrets.get("tmdb_token"), Some("t0k".to_string()));
        assert_eq!(secrets.get("webhook_url"), None);
        secrets.set("webhook_url", "http://ha.local/api/webhook/x").unwrap();
        assert_eq!(secrets.get("webhook_url").as_deref(), Some("http://ha.local/api/webhook/x"));
    }

    #[test]
    fn memory_secrets_compare_names_exactly() {
        let secrets = MemorySecrets::new().with(r"share:\\server\share", "user-sentinel-7c1e\npass-sentinel-4b9d");
        assert_eq!(secrets.get(r"share:\\server\share").as_deref(), Some("user-sentinel-7c1e\npass-sentinel-4b9d"));
        assert_eq!(secrets.get(r"share:\\SERVER\Share"), None);
        secrets.set("tmdb_token", "token-sentinel-2f6a").unwrap();
        assert_eq!(secrets.get("TMDB_TOKEN"), None);
    }

    #[test]
    fn memory_secrets_can_refuse_every_set() {
        let secrets = MemorySecrets::new();
        secrets.refuse_sets("no vault");
        assert_eq!(secrets.set("tmdb_token", "token-sentinel-2f6a"), Err("no vault".to_string()));
        assert_eq!(secrets.get("tmdb_token"), None);
    }

    #[test]
    fn memory_ipc_is_a_duplex_line_stream() {
        let (ipc, connector) = MemoryIpc::new();
        let mut client = connector.connect().unwrap();
        let mut server = ipc.accept().unwrap();
        client.writer.write_all(b"{\"v\":1}\n").unwrap();
        client.writer.flush().unwrap();
        let mut line = String::new();
        server.reader.read_line(&mut line).unwrap();
        assert_eq!(line, "{\"v\":1}\n");
        server.writer.write_all(b"ok\n").unwrap();
        line.clear();
        client.reader.read_line(&mut line).unwrap();
        assert_eq!(line, "ok\n");
        drop(client);
        line.clear();
        assert_eq!(server.reader.read_line(&mut line).unwrap(), 0);
        assert_eq!(server.writer.write_all(b"late\n").unwrap_err().kind(), io::ErrorKind::BrokenPipe);
        drop(connector);
        assert_eq!(ipc.accept().err().map(|e| e.kind()), Some(io::ErrorKind::BrokenPipe));
    }

    #[test]
    fn a_closed_memory_ipc_wakes_a_waiting_accept_with_broken_pipe() {
        let (ipc, _connector) = MemoryIpc::new();
        let ipc = Arc::new(ipc);
        let waiting = Arc::clone(&ipc);
        let (done, result) = channel();
        std::thread::spawn(move || {
            let _ = done.send(waiting.accept().err().map(|error| error.kind()));
        });
        std::thread::sleep(Duration::from_millis(50));
        assert!(result.try_recv().is_err(), "accept returned while a connector lived and nothing closed the fake");
        ipc.close();
        assert_eq!(result.recv_timeout(Duration::from_secs(5)).unwrap(), Some(io::ErrorKind::BrokenPipe));
        assert_eq!(ipc.accept().err().map(|error| error.kind()), Some(io::ErrorKind::BrokenPipe));
    }

    #[test]
    fn a_stream_that_comes_while_close_runs_is_not_handed_out() {
        let (ipc, connector) = MemoryIpc::new();
        let ipc = Arc::new(ipc);
        let waiting = Arc::clone(&ipc);
        let (done, result) = channel();
        std::thread::spawn(move || {
            let _ = done.send(waiting.accept().err().map(|error| error.kind()));
        });
        std::thread::sleep(Duration::from_millis(50));
        ipc.close();
        let _client = connector.connect().unwrap();
        assert_eq!(result.recv_timeout(Duration::from_secs(5)).unwrap(), Some(io::ErrorKind::BrokenPipe));
    }

    #[test]
    fn a_failing_connector_returns_its_error() {
        for error in [ConnectError::NotRunning, ConnectError::Refused, ConnectError::NotElevated, ConnectError::NoTransport] {
            assert_eq!(MemoryConnector::failing(error).connect().err(), Some(error));
        }
    }

    #[test]
    fn fake_host_reports_no_gui_no_key_and_the_fake_label() {
        let host = FakeHost::new("2026-10-23", 1_800_000_000);
        assert_eq!(host.now_unix(), 1_800_000_000);
        assert!(host.running_processes().is_empty());
        assert_eq!(host.makemkv_app_key(), None);
        assert_eq!(host.makemkv_debug_log(), None);
        assert_eq!(host.default_install_path(Tool::Makemkvcon), None);
        assert_eq!(host.volume_label(Path::new("/discs/a")), None);
        host.set_label(Path::new("/discs/a"), "SYNTHETIC_MOVIE");
        assert_eq!(host.volume_label(Path::new("/discs/a")).as_deref(), Some("SYNTHETIC_MOVIE"));
        host.set_running(vec!["makemkvcon64.exe".to_string()]);
        assert_eq!(host.running_processes(), ["makemkvcon64.exe"]);
        host.set_app_key("T-KEY");
        assert_eq!(host.makemkv_app_key().as_deref(), Some("T-KEY"));
        host.set_debug_log(Path::new("/home/MakeMKV_log.txt"));
        assert_eq!(host.makemkv_debug_log(), Some(PathBuf::from("/home/MakeMKV_log.txt")));
    }

    #[test]
    fn the_fake_host_gives_a_fixed_local_date() {
        let host = FakeHost::new("2026-10-23", 1_800_000_000);
        assert_eq!(host.local_date(), "2026-10-23");
        assert_eq!(host.local_date(), "2026-10-23");
    }

    #[test]
    fn the_fake_hosts_local_time_is_utc_of_its_clock() {
        let host = FakeHost::new("2026-10-23", 1_792_800_000);
        assert_eq!(host.now_ms(), 1_792_800_000_000);
        assert_eq!(host.local_time(host.now_ms()), "2026-10-24 00:00:00.000");
        assert_eq!(host.local_time(1_792_800_000_123), "2026-10-24 00:00:00.123");
        // The date is a setting of the fake, so it differs from its clock's UTC date on purpose.
        assert_eq!(host.local_date(), "2026-10-23");
    }

    #[test]
    fn the_fake_hosts_clock_moves_only_when_set() {
        let host = FakeHost::new("2026-10-23", 1_792_800_000);
        assert_eq!(host.now_ms(), 1_792_800_000_000);
        host.set_now_ms(1_792_800_061_250);
        assert_eq!(host.now_ms(), 1_792_800_061_250);
        assert_eq!(host.now_unix(), 1_792_800_061);
        assert_eq!(host.local_time(host.now_ms()), "2026-10-24 00:01:01.250");
        assert_eq!(host.local_date(), "2026-10-23");
    }

    #[test]
    fn a_path_is_writable_only_when_set() {
        let host = FakeHost::new("2026-10-23", 1_800_000_000);
        assert!(!host.user_writable(Path::new("/tools")));
        host.set_writable(Path::new("/tools"));
        assert!(host.user_writable(Path::new("/tools")));
        assert!(!host.user_writable(Path::new("/tools/ffprobe")));
        assert!(!host.user_writable(Path::new("/other")));
    }

    struct NoProcesses;

    impl ProcessGuard for NoProcesses {
        fn spawn(&self, _: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
            Err(io::Error::new(io::ErrorKind::Unsupported, "no processes in this test"))
        }
    }

    #[test]
    fn a_removed_secret_reads_as_unset_and_removing_it_again_is_ok() {
        let secrets = MemorySecrets::new().with("tmdb_token", "token-sentinel-5d2e");
        assert_eq!(secrets.get("tmdb_token").as_deref(), Some("token-sentinel-5d2e"));
        assert_eq!(secrets.remove("tmdb_token"), Ok(()));
        assert_eq!(secrets.get("tmdb_token"), None);
        assert_eq!(secrets.remove("tmdb_token"), Ok(()));
        assert_eq!(secrets.remove("webhook_url"), Ok(()));
    }

    #[test]
    fn a_store_that_refuses_removes_keeps_the_secret_and_still_takes_sets() {
        let secrets = MemorySecrets::new().with("tmdb_token", "token-sentinel-5d2e");
        secrets.refuse_removes("Credential Manager refused the removal: test refusal");
        let refused = secrets.remove("tmdb_token").unwrap_err();
        assert_eq!(refused, "Credential Manager refused the removal: test refusal");
        assert_eq!(secrets.get("tmdb_token").as_deref(), Some("token-sentinel-5d2e"));
        assert_eq!(secrets.set("tmdb_token", "token-sentinel-9a1f"), Ok(()));
    }

    #[test]
    fn the_fakes_fill_a_platform_bundle() {
        let (drives, _script) = ScriptedDrives::new();
        let (ipc, _connector) = MemoryIpc::new();
        let platform = Platform { drives: Box::new(drives), ejector: Arc::new(RecordingEjector::new()),
            processes: Arc::new(NoProcesses), awake: Arc::new(CountingKeepAwake::new()), shares: Arc::new(FakeShares::new()),
            secrets: Arc::new(MemorySecrets::new()), ipc: Arc::new(ipc),
            host: Arc::new(FakeHost::new("2026-10-23", 1_800_000_000)), autostart: Arc::new(FakeAutostart::new()) };
        assert_eq!(platform.host.local_date(), "2026-10-23");
        assert!(platform.drives.present().is_empty());
    }
}
