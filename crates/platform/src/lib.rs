//! lazymkv-platform: the operating-system seams of spec 4.3 as traits (design parts 4.1, 4.2), their Windows
//! implementations in `win` on `windows-sys` (`cfg(windows)`), the pure helpers they use, which every system tests, and
//! in-memory fakes behind the `fakes` feature (and in this crate's own tests).

use std::fmt;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lazymkv_core::ipc::{StartRefused, START_REFUSED_FILE};
use lazymkv_core::job::Tool;

/// The in-memory fakes of every platform trait, for the tests of the crates above this one and for this crate's own
/// tests (design part 4.2). Def: T8. Use: T22 to T29.
#[cfg(any(test, feature = "fakes"))]
pub mod fakes;

/// The Windows implementations of the platform traits and helpers; every `windows-sys` call of the workspace sits
/// here (design parts 4.2, 4.3). Compiled only on Windows. Def: T3-1. Use: T3-2 to T3-16, T3-23.
#[cfg(windows)]
pub mod win;

/// Phase 0's local-time text, from Unix milliseconds and an offset from Coordinated Universal Time (UTC), with no
/// date-time crate (design part 4.6, R23.7). Compiled and tested on every system. Def: T3-7. Use: T3-7.
pub mod localtime;

/// The parts of design part 6.1 that need no Windows call, compiled and tested on every system (design part 4.2):
/// the Credential Manager target of a secret (Ruling W13), the share and the volume of a root (S11), and the share
/// connector's order of attempts (P7; Ruling W14). Def: T3-13; T3-14 adds the share connector. Use: T3-13, T3-14.
pub mod shares;

/// The parts of the `Ejector` that need no Windows call, compiled and tested on every system (design parts 4.2, 5.6
/// step 8): the letter of a drive id and phase 0's eject report. `win::eject` makes the Windows calls.
/// Def: T3-15. Use: T3-15.
pub mod eject;

/// The pure half of design part 4.2's drive watcher, compiled and tested on every system (Ruling W8): the drive id,
/// the scan's filter, whether a volume answers, and the queue of arrivals and removals. `win::drives` makes the
/// Windows calls. Def: T3-16. Use: T3-16.
pub mod drives;

/// The icon beside the clock (the desktop app's design, parts 4, 6 and 10): what it shows, what comes back from it, and
/// the parts that need no Windows call, compiled and tested on every system. `win::WinTray` makes the Windows calls.
/// Def: the desktop app's shell, task 3. Use: the same, task 9.
pub mod tray;
pub use tray::{Tray, TrayEvent, TrayIcon, TrayIcons, TrayMessage, TrayView, TrayWords};

/// The look of Windows that the desktop app follows (its design, part 5.2): the colors of a contrast theme and the size
/// of text. `win::system_look` and `win::TextSizeWatch` read them. Def: the desktop app's shell, task 4. Use: the
/// app's model, and the same, task 9.
pub mod look;

/// What the desktop app's window needs beside GPUI, since the app draws its top bar itself (its design, part 5.2): the
/// parts that need no Windows call, compiled and tested on every system. `win::top_bar` makes the Windows calls.
/// Def: the desktop app's shell, task 10b. Use: the same.
#[cfg_attr(not(windows), allow(dead_code))]
mod top_bar;

/// Which web addresses the desktop app opens. `win::open_link` opens them. Def: the desktop app's shell, task 4. Use:
/// the same, task 9.
pub mod links;

/// Which paths of videos the desktop app opens in the user's own player (RP-R20). `explorer_line` writes what opens
/// them. Def: the review page of a movie, task 3. Use: the same, tasks 5 and 8.
pub mod videos;
pub use videos::video_path;

/// The app's two tasks in Task Scheduler (its design, part 7.1; Ruling SH-R13): what is written into them, the order of
/// the steps that make, remove, start and look them up, and the check of the programs they start, compiled and tested
/// on every system. `win::SchTasks` does it with Task Scheduler's own interface and Windows' schtasks.exe. Def: the
/// desktop app's shell, task 5. Use: the same, task 9.
pub mod tasks;
pub use tasks::{RunError, TaskKind, TaskSet, TaskSpec, TaskState};

/// The PC as `lazymkvctl setup` sees it (the installer's design, part 5.6). `win::ThisPc` is the real one. Def: the
/// installer's tasks, task 5. Use: lazymkv-ctl.
pub mod setup;

/// The command line and the environment block of a Windows process start, compiled and tested on every system (SC-2).
/// `win::user_start` passes them to `CreateProcessW`. Def: the engine step's task 3.
pub mod cmdline;
pub use cmdline::{explorer_line, windows_command_line, windows_env_block, InExplorer};

/// The command line that opens lazymkvctl in a console window of its own (SP-R22), compiled and tested on every
/// system. `win::open_in_console` starts it. Def: the desktop app's status page, task 1.
#[cfg_attr(not(windows), allow(dead_code))]
mod console;

mod plain;
pub use plain::{is_plain_single, read_plain, PLAIN_MORE_THAN_ONE_LINK, PLAIN_NOT_A_PLAIN_FILE, PLAIN_TOO_LARGE};

mod process;
pub use process::StdProcessGuard;

/// Work whose panics write nothing to standard error, because it holds a value that must not get there. Def: the
/// desktop app's engine part, task 12. Use: the same.
mod hush;
pub use hush::{hushed, hushed_alike};

/// The bound on every share call: `Bounded` around the share connector, and `within` for the two listings a step's
/// verdict rests on (design part 9.3; T35-R16, T35-R17). Def: T35-6. Use: T35-6.
mod bounded;
pub use bounded::{did_not_answer, seconds_text, within, Bounded, SHARE_CALL_LIMIT};

/// The process runner the engine uses on this system (spec 4.3, design part 4.2; Ruling W7): `win::JobProcessGuard`
/// on Windows, `StdProcessGuard` elsewhere. Def: T3-5. Use: T3-5 (testkit), T3-23.
pub fn native_guard() -> Arc<dyn ProcessGuard> {
    #[cfg(windows)]
    {
        Arc::new(win::JobProcessGuard)
    }
    #[cfg(not(windows))]
    {
        Arc::new(StdProcessGuard)
    }
}

/// The pure security rules of design parts 3.2 to 3.5: the descriptor strings, the token verdict and the names.
/// Def: T3-2. Use: T3-2, T3-3, T3-4, T3-11 to T3-14, T3-23, T3-24.
pub mod security;
pub use security::{MUTEX_NAME, PIPE_NAME};

/// A change in the set of optical drives the machine holds (spec 4.3, design part 4.2): a disc arrived in `drive`,
/// whose contents are readable under `root`, or the drive's disc went away. Def: T8. Use: T22, T25.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DriveEvent {
    /// A disc is readable in `drive`, under `root`.
    Arrived {
        /// The drive's identifier in MakeMKV's `D:` form, the seventh field of its `DRV` line (design part 5.4);
        /// `Ejector::eject` takes it too.
        drive: String,
        /// The folder or drive root the disc's files are read from.
        root: PathBuf,
    },
    /// The disc in `drive` is gone, ejected or pulled.
    Removed {
        /// The drive's identifier.
        drive: String,
    },
}

/// Delivers disc arrivals and removals to the engine's drive thread (spec 4.3, design parts 4.2, 5.4). Drive ids are
/// MakeMKV's `D:` form, the letter in upper case and a colon (engine.md:575). A disc counts as present once its volume
/// answers: a disc whose volume does not answer is not listed and arrives through `next` once it answers, so it gets
/// `drive_settle_s` and the readiness wait like any arrival, while a disc `present` lists is read at once (Ruling W8,
/// engine.md:582). `ScriptedDrives` replays what a test scripts (Rulings T8-b, T8-f): an event a test queued before
/// the engine started is reported although `present` lists its outcome. Def: T8, its promises T3-16. Use: T22, T25,
/// T3-23.
pub trait DriveWatcher: Send {
    /// Waits up to `timeout` for the next event and returns it, or None when none came in that time. It never reports
    /// as `Arrived` a disc the last `present` listed until that drive's `Removed` (L1a).
    fn next(&mut self, timeout: Duration) -> Option<DriveEvent>;
    /// The drives holding a disc at the moment of the call, as (drive, root). Every event queued before the call is
    /// dropped, since the list holds its outcome (L1a). The engine reads this at start (design part 4.2, L1), before it
    /// drains any event, and does not rely on the order.
    fn present(&self) -> Vec<(String, PathBuf)>;
}

/// Ejects the disc in a drive (spec 4.3, design part 4.2). Def: T8. Use: T23.
pub trait Ejector: Send + Sync {
    /// Opens the tray of `drive`. Err holds the reason in words for the job's notes.
    fn eject(&self, drive: &str) -> Result<(), String>;
}

/// What to start: one program with its arguments (spec 4.3, design part 4.2). `Default` is the empty spawn (no
/// program, no argument, no variable, normal priority, no memory limit), so a literal can end with `..Spawn::default()`
/// and a field added later leaves it unchanged (T5-R54). Def: T8, T5-9. Use: T11, T5-9, T5-13.
#[derive(Clone, Debug, Default)]
pub struct Spawn {
    /// The program to run, as a full path.
    pub program: PathBuf,
    /// The arguments, one string each.
    pub args: Vec<String>,
    /// Extra environment variables for the child, added after what the runner keeps of the inherited environment
    /// (on Windows only the names of `security::CHILD_ENV_NAMES`, V1, so a variable reaches a guarded child only
    /// through this list). The engine leaves this empty for every child but the OCR worker, whose one variable is
    /// `RTEN_NUM_THREADS=3` (S43; design part 10.7, K2; T5-R37).
    pub env: Vec<(String, String)>,
    /// Whether to start the child at below-normal priority. A no-op where the platform has no such class.
    pub below_normal: bool,
    /// The folder the child starts in; None keeps the engine's own. Only step 10a sets it: its ffmpeg and ffprobe calls
    /// run in the title's work folder `<data>\work\levels-<job id>-<title key>\`, as phase 0's `audio-levels.ps1` ran
    /// them in its level folder, so every file name in the filter graph is relative (a drive colon cannot be written in
    /// a filter argument; design part 5.7 step 10a; T5-R37, T5-R39). Def: T5-13. Use: T5-17.
    pub cwd: Option<PathBuf>,
    /// The most memory, in bytes, that the child and every process it starts may commit together; None sets no limit
    /// (design part 5.3; notes A1 and call 10; T6-R1). The engine sets it for the optical character recognition (OCR)
    /// worker only, through `MemoryLimited`, as `lazymkv-dev ocr-trial read` does (T6-R2). `win::JobProcessGuard`
    /// applies it as the Job Object's job-wide limit, `JOB_OBJECT_LIMIT_JOB_MEMORY`, so it covers the child's whole
    /// tree. A no-op where the platform has no such limit: `StdProcessGuard` ignores it, as it does `below_normal`.
    /// `MemoryLimited` never raises a limit a spawn already carries (the review of pull request #21 (X10)).
    /// Def: T6-1. Use: T6-1.
    pub memory_limit: Option<u64>,
    /// True: on Unix the child gets nothing of this process's environment but `PATH` set to `BARE_PATH`, and then
    /// `env`. On Windows the field changes nothing: the guard's own rule (`security::CHILD_ENV_NAMES`) applies as it
    /// does to every spawn. False, the default, keeps what every spawn got before. Only the menu session's launcher
    /// sets it, so that no variable of the agent's reaches the launcher or what it contains (FW-2). Def: FW-2.
    pub bare_env: bool,
}

/// The one variable a spawn with `Spawn::bare_env` gets on Unix: `PATH`, set to this (FW-2).
pub const BARE_PATH: &str = "/usr/bin:/bin";

/// A process runner that starts every spawn through another with `Spawn::memory_limit` held to one limit at most, and
/// changes no other field: a spawn with no limit gets it, and a spawn that carries a lower one keeps it, since the
/// wrapper never raises a limit (design part 5.3; notes A1 and call 10; T6-R2; the review of pull request #21 (X10)).
/// Step 10 and `lazymkv-dev ocr-trial read` wrap their runner in it for the OCR worker alone, through
/// `lazymkv_tools::run_worker_limited`, so the frozen worker driver is untouched (T5-R54). Def: T6-1. Use: T6-1.
pub struct MemoryLimited<'a> {
    inner: &'a dyn ProcessGuard,
    limit: u64,
}

impl<'a> MemoryLimited<'a> {
    /// `inner`, with `limit` bytes as the most `memory_limit` of every spawn it is given: a spawn with a lower limit of
    /// its own keeps it (design part 5.3; notes A1 and call 10; T6-R2; the review of pull request #21 (X10)).
    /// Def: T6-1. Use: T6-1.
    pub fn new(inner: &'a dyn ProcessGuard, limit: u64) -> MemoryLimited<'a> {
        MemoryLimited { inner, limit }
    }
}

impl ProcessGuard for MemoryLimited<'_> {
    /// `inner`'s spawn of a copy of `spawn` whose `memory_limit` is the smaller of its own, when it has one, and
    /// `limit`; the wrapper never raises a lower limit (the review of pull request #21 (X10)).
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        let limit = spawn.memory_limit.map_or(self.limit, |own| own.min(self.limit));
        self.inner.spawn(&Spawn { memory_limit: Some(limit), ..spawn.clone() })
    }
}

/// Starts child programs so that closing the engine cannot leave them running (spec 4.3, design part 4.2).
/// Def: T8. Use: T11.
pub trait ProcessGuard: Send + Sync {
    /// Starts `spawn` with piped standard output and error. Err is the operating system's refusal, such as a program
    /// that is not there.
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>>;
}

/// A started child program (spec 4.3, design part 4.2). Def: T8. Use: T11.
pub trait GuardedChild: Send {
    /// The child's standard output, handed over once.
    fn take_stdout(&mut self) -> Box<dyn Read + Send>;
    /// The child's standard error, handed over once.
    fn take_stderr(&mut self) -> Box<dyn Read + Send>;
    /// A handle another thread can use to kill the child while this thread waits on it.
    fn killer(&self) -> KillHandle;
    /// Waits for the child to end. The exit code, or None when the child ended without one.
    fn wait(&mut self) -> io::Result<Option<i32>>;
}

/// A cloneable way to kill one child from another thread (spec 4.3, design part 4.2). Only this crate builds one
/// (Ruling T8-d), so the field is `pub(crate)`. Def: T8. Use: T11.
#[derive(Clone)]
pub struct KillHandle(pub(crate) Arc<dyn Fn() -> io::Result<()> + Send + Sync>);

impl KillHandle {
    /// Kills the child it was made for (spec 4.3, design part 4.2). Def: T8. Use: T11.
    pub fn kill(&self) -> io::Result<()> {
        (self.0)()
    }
}

/// One start with the logged-on user's own rights (SC-2): the program, its arguments, the variables added to what the
/// start keeps of the user's (`security::child_environment`), and the folder it starts in. No stream of the new
/// process is given back. Def: the engine step's task 3. Use: the engine's menu map step.
#[derive(Clone, Debug)]
pub struct UserSpawn {
    /// The program to run, as a full path.
    pub program: PathBuf,
    /// The arguments, one string each.
    pub args: Vec<String>,
    /// Variables added after the kept ones.
    pub env: Vec<(String, String)>,
    /// The folder the program starts in.
    pub cwd: PathBuf,
}

/// Why a start with the user's own rights did not happen (SC-2). `Display` gives the sentence the engine writes to
/// `job.log`; `Os` names only the error's kind, never the system's own words. Def: the engine step's task 3.
#[derive(Debug)]
pub enum UserStartError {
    /// No desktop shell runs, so there is no logged-on user to start the program as.
    NoDesktop,
    /// The desktop shell's process is of another user than the one behind the engine, or of another session than the
    /// engine's, or the engine may not open it.
    NotTheUser,
    /// The desktop shell's process has raised rights.
    Raised,
    /// The new process did not get the user's ordinary rights (another user, another session or raised rights), so it
    /// was ended before it ran.
    NotLowered,
    /// A call of the system failed.
    Os(io::Error),
}

impl fmt::Display for UserStartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UserStartError::NoDesktop => f.write_str("no desktop of the user was found"),
            UserStartError::NotTheUser => f.write_str("the desktop belongs to another user or session"),
            UserStartError::Raised => f.write_str("the desktop's own program has raised rights"),
            UserStartError::NotLowered => {
                f.write_str("the started program did not get the user's ordinary rights and was ended")
            }
            UserStartError::Os(error) => write!(f, "the start failed: {}", error.kind()),
        }
    }
}

/// Starts a program with the logged-on user's own rights (SC-2). Def: the engine step's task 3. Use: the engine's menu
/// map step.
pub trait UserStarter: Send + Sync {
    /// Starts `spawn`. The child's `take_stdout` and `take_stderr` give empty readers; `killer` and `wait` are its own.
    fn start(&self, spawn: &UserSpawn) -> Result<Box<dyn GuardedChild>, UserStartError>;
}

/// The start of SC-2 on Windows: `win::DesktopStarter`, with the desktop shell's process as the parent. Elsewhere,
/// where the engine is not raised, `plain_user_starter(native_guard())`. Def: the engine step's task 3. Use: the
/// engine's menu map step.
pub fn native_user_starter() -> Arc<dyn UserStarter> {
    #[cfg(windows)]
    {
        Arc::new(win::DesktopStarter)
    }
    #[cfg(not(windows))]
    {
        plain_user_starter(native_guard())
    }
}

/// A start through `guard` with the caller's own rights (SC-2): for systems where the engine is not raised, and for
/// tests. The spawn has the same program, arguments, variables and folder, normal priority, no memory limit and the
/// inherited environment. The starter takes the child's two streams and reads them to nowhere on threads of its own,
/// so a program that prints is neither held on a full pipe nor broken by a closed one. Def: the engine step's task 3.
/// Use: the engine's tests, `native_user_starter` elsewhere than Windows.
pub fn plain_user_starter(guard: Arc<dyn ProcessGuard>) -> Arc<dyn UserStarter> {
    Arc::new(PlainUserStarter(guard))
}

/// The starter `plain_user_starter` gives.
struct PlainUserStarter(Arc<dyn ProcessGuard>);

impl UserStarter for PlainUserStarter {
    fn start(&self, spawn: &UserSpawn) -> Result<Box<dyn GuardedChild>, UserStartError> {
        let spawn = Spawn { program: spawn.program.clone(), args: spawn.args.clone(), env: spawn.env.clone(),
            below_normal: false, cwd: Some(spawn.cwd.clone()), memory_limit: None, bare_env: false };
        let mut child = self.0.spawn(&spawn).map_err(UserStartError::Os)?;
        for mut stream in [child.take_stdout(), child.take_stderr()] {
            std::thread::spawn(move || {
                let _ = io::copy(&mut stream, &mut io::sink());
            });
        }
        Ok(Box::new(Unread(child)))
    }
}

/// A child whose streams its starter reads to nowhere: it hands out empty readers.
struct Unread(Box<dyn GuardedChild>);

impl GuardedChild for Unread {
    fn take_stdout(&mut self) -> Box<dyn Read + Send> {
        Box::new(io::empty())
    }

    fn take_stderr(&mut self) -> Box<dyn Read + Send> {
        Box::new(io::empty())
    }

    fn killer(&self) -> KillHandle {
        self.0.killer()
    }

    fn wait(&mut self) -> io::Result<Option<i32>> {
        self.0.wait()
    }
}

/// Whether this process has raised rights (SC-1, SC-2): on Windows, whether its token is elevated, the check the
/// engine's start makes; true when the token cannot be read, so a caller never takes an unknown for ordinary rights.
/// Elsewhere false. Def: the engine step's task 3. Use: `lazymkv-menu-run`.
pub fn process_is_raised() -> bool {
    #[cfg(windows)]
    {
        win::own_token().map_or(true, |token| token.elevated)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// This process's session number (SC-2): on Windows, its token's session; `None` when the token cannot be read, and
/// elsewhere than Windows. Def: the engine step's task 6. Use: `lazymkv-menu-run rights`.
pub fn process_session() -> Option<u32> {
    #[cfg(windows)]
    {
        win::own_session().ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// The names, without the domain, of this process's account and of the account of its linked token, each once. Under
/// Windows' Administrator protection a raised program's two are the hidden account and the user. A name that Windows
/// does not give is left out, and elsewhere than Windows there is none. Def: Administrator protection, task 6. Use:
/// `lazymkvctl report`.
pub fn account_names() -> Vec<String> {
    #[cfg(windows)]
    {
        win::account_names()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// A text value of the machine's registry, 64-bit view: the value `value` of the key `key` below
/// `HKEY_LOCAL_MACHINE`; `None` when it is not there or is not text (`REG_SZ`), and always elsewhere than Windows.
/// Def: menu runtime step 3, Task 7. Use: `menu_java::find_menu_java`.
pub fn machine_registry_text(key: &str, value: &str) -> Option<String> {
    #[cfg(windows)]
    {
        win::machine_registry_text(key, value)
    }
    #[cfg(not(windows))]
    {
        let _ = (key, value);
        None
    }
}

/// The rights the access entry of ruling MR3-R10 gives: read and execute, as Windows writes them for a file or a
/// folder (`FILE_GENERIC_READ | FILE_GENERIC_EXECUTE`). Def: menu runtime step 3, Task 8.
pub const READ_EXECUTE: u32 = 0x0012_00A9;

/// The identity that follows from a container profile's name, as text (`S-1-15-2-...`); the profile need not exist.
/// Elsewhere than Windows an error of kind `Unsupported`. Def: menu runtime step 3, Task 8.
pub fn container_sid(profile: &str) -> io::Result<String> {
    #[cfg(windows)]
    {
        win::container_sid(profile)
    }
    #[cfg(not(windows))]
    {
        let _ = profile;
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// True when `folder`'s own list has an allowed entry for `sid` that holds `READ_EXECUTE`, applies to the folder and is
/// inherited by folders and files at any depth. An entry the folder itself inherited counts; a denied entry is not
/// looked at. It says nothing about what lies below `folder`, where a file or folder whose own list is protected
/// inherits nothing. A link, a junction or a file in place of `folder` is an error. Elsewhere than Windows always true,
/// since nothing is missing there. Def: menu runtime step 3, Task 8.
pub fn folder_entry_present(folder: &Path, sid: &str) -> io::Result<bool> {
    #[cfg(windows)]
    {
        win::folder_entry_present(folder, sid)
    }
    #[cfg(not(windows))]
    {
        let _ = (folder, sid);
        Ok(true)
    }
}

/// Adds that entry. Windows combines it with the entries `sid` already has on the folder, a denied one included; the
/// entries of every other identity, and what the folder inherits, stay as they are. Everything below gets it too,
/// except a file or folder whose own list is protected, and what lies below such a folder. Windows passes the entry on
/// through a link below `folder` to what it points to, so the caller has to make sure that there is none. A link, a
/// junction or a file in place of `folder` is refused,
/// and so is a folder with no list at all, since a list of this one entry would keep everyone else out. Elsewhere than
/// Windows an error of kind `Unsupported`. Def: menu runtime step 3, Task 8.
pub fn add_folder_entry(folder: &Path, sid: &str) -> io::Result<()> {
    #[cfg(windows)]
    {
        win::add_folder_entry(folder, sid)
    }
    #[cfg(not(windows))]
    {
        let _ = (folder, sid);
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Opens up the folder `names`, one name for each folder below `base`, and every folder below it, so that this user can
/// remove them: each gets a list with every right for this user, the administrators and the system. A folder whose list
/// this user may not change is removed instead, by its name, which works when it is empty; else it stays as it is.
/// `base` is the caller's own folder and is not changed. Nothing is reached through a link or a junction, neither one
/// below `base` on the way nor one below the folder, and no file's list is changed, since a file can have a second name
/// somewhere else. An error when the folder itself is none, or lies behind a link. What stays shut below it is no
/// error: the removal that follows says so. Elsewhere than Windows an error of kind `Unsupported`.
pub fn open_up_folders(base: &Path, names: &[&str]) -> io::Result<()> {
    #[cfg(windows)]
    {
        win::open_up_folders(base, names)
    }
    #[cfg(not(windows))]
    {
        let _ = (base, names);
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Keeps the machine from sleeping while a job runs (spec 4.3, design part 4.2). Calls nest: the machine may sleep
/// again once every `acquire` has had its `release`. Def: T8. Use: T22.
pub trait KeepAwake: Send + Sync {
    /// Adds one holder.
    fn acquire(&self);
    /// Removes one holder.
    fn release(&self);
}

/// Whether a share answered (spec 4.3, design part 4.2). Def: T8. Use: T23, T24.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// The share answered.
    Reachable,
    /// The share did not answer; the text says why, for the job's notes.
    Unreachable(String),
}

/// Why a share or a drive did not open, in one word (EP-R16). Def: the desktop app's engine part, task 9. Use: the
/// same, task 12.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoReach {
    /// The computer, the share or the drive does not answer.
    NoAnswer,
    /// The computer answers, and nothing is shared there under this name.
    NoShare,
    /// The share asks for a login, and lazymkv can read none for it.
    AsksLogin,
    /// Windows refused lazymkv's stored login: its name or its password.
    LoginRefused,
    /// The computer knows the login's name, and its account may not be used now: it is locked, switched off or expired,
    /// or it needs a new password.
    LoginBlocked,
    /// Windows is already connected to the computer under another name.
    OtherLogin,
    /// The login was taken, and the share still does not let it in.
    NoAccess,
    /// Windows could not use the login for another reason, which only its own text says.
    Other,
}

/// Reaches the network shares the staging and library folders live on (spec 4.3, design part 4.2). Roots are the
/// strings the owner's settings hold. Def: T8. Use: T23, T24.
pub trait ShareConnector: Send + Sync {
    /// Whether the share holding `root` answers now, connecting with the stored credential when it needs one.
    fn reach(&self, root: &str) -> Reach;
    /// The free bytes on the volume holding `root`.
    fn free_bytes(&self, root: &str) -> io::Result<u64>;
    /// An identifier of the volume holding `root`, equal for two roots on one volume (S11), or None when unknown. It answers
    /// from the text of `root` alone, with no input or output, so the owner thread may call it (design part 6.1's rule,
    /// engine.md:585).
    fn volume(&self, root: &str) -> Option<String>;
    /// How the last successful `reach` of the share holding `root` got in: "local folder", "the session's access" or
    /// "lazymkv's stored credential"; None before any, after a failed one, and for a connector that does not say.
    /// For job.log's share access line (design parts 6.1, 7.1). Def: T3-14. Use: T3-17.
    fn access(&self, _root: &str) -> Option<&'static str> {
        None
    }
    /// Why the last `reach` of the share holding `root` failed (EP-R16); None after one that got in, and for a
    /// connector that does not say. It answers from what that `reach` left behind and never asks the share. Def: the
    /// desktop app's engine part, task 9. Use: the same.
    fn refusal(&self, _root: &str) -> Option<NoReach> {
        None
    }
    /// Lets the next `reach` of the share holding `root` try the stored credential again where Windows refused the
    /// account access or the account may not be used: someone may have put that right since. A name or a password that
    /// Windows refused is not tried again. It asks no share. Def: the desktop app's engine part, task 9. Use: the
    /// self-test's folder rows.
    fn ask_again(&self, _root: &str) {}
    /// One try of a login that is stored nowhere, at `share`, `\\server\share`. Err: why not, and the system's text for
    /// it, which holds neither the name nor the password. The stored login, the memory of refused ones and what
    /// `access` and `refusal` say stay as they are. Windows keeps a login that it took until the restart (EP-R22). Def:
    /// the desktop app's engine part, task 12. Use: the same.
    // `secret_half` is the password: CodeQL takes a parameter called `password` with a test's made-up value for a leak.
    fn try_login(&self, share: &str, user: &str, secret_half: &str) -> Result<(), (NoReach, String)>;
    /// The bound of the two listings a step's verdict rests on (design part 9.3; T35-R17): `SHARE_CALL_LIMIT`, or
    /// the limit `Bounded` was given. Def: whole-branch review B1. Use: the engine's bounded listings.
    fn listing_limit(&self) -> Duration {
        SHARE_CALL_LIMIT
    }
    /// Called on the own thread of bounded file calls just before their first one: a listing of `dir`, or the writes of
    /// a check in it. It does nothing here; a fake share may hold the calls there, as a share that does not answer
    /// would. Def: whole-branch review B1. Use: the engine's bounded listings, the self-test's folder rows.
    fn before_listing(&self, _dir: &Path) {}
    /// Called on the own thread of a bounded deletion of the staging folder `dir` just before it begins. It does
    /// nothing here; a fake share may hold the deletion there, as a share does that holds a file in the folder. Def:
    /// T35-R36. Use: the engine's bounded deletions.
    fn before_deleting(&self, _dir: &Path) {}
}

/// Holds the owner's secrets outside the settings files (spec 4.3, design part 4.2). Def: T8. Use: T26.
pub trait SecretStore: Send + Sync {
    /// The secret called `name`, or None when none is stored.
    fn get(&self, name: &str) -> Option<String>;
    /// Stores `value` under `name`. Err holds the reason in words.
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    /// Removes the secret called `name`. Ok also when none is stored. Err holds the reason in words.
    fn remove(&self, name: &str) -> Result<(), String>;
}

/// One accepted connection of the engine's pipe: a line reader and a writer (spec 4.3, design part 4.2).
/// Def: T8. Use: T26, T28.
pub struct IpcStream {
    /// Reads the peer's lines.
    pub reader: Box<dyn BufRead + Send>,
    /// Writes to the peer.
    pub writer: Box<dyn Write + Send>,
}

/// The engine's end of the pipe: hands out one stream per client that connects (spec 4.3, design parts 4.2, 4.4;
/// Ruling W10). Def: T8, T3-10. Use: T26, T3-10, T3-11, T3-23.
pub trait IpcTransport: Send + Sync {
    /// Waits for the next client (engine.md:581 (d); Ruling W10). Err by kind: `BrokenPipe` only once `close` ran, or
    /// once no client can ever connect again (`MemoryIpc` with every connector dropped, Ruling T8-e), and it ends the
    /// serve thread; `PermissionDenied` a refused client, its text `process <pid>: <verdict>`; `ConnectionAborted` a
    /// client gone before its check; any other kind one failed accept, which the serve thread logs and retries after
    /// `ACCEPT_PAUSE`. Only the transport's own client check returns `PermissionDenied` or `ConnectionAborted`: an
    /// operating-system error of kind BrokenPipe, PermissionDenied or ConnectionAborted is returned as Other, with its
    /// text kept, so it never reads as closed, refused or gone (Ruling PF3-S10-12-2).
    fn accept(&self) -> io::Result<IpcStream>;
    /// Closes the transport: an `accept` waiting now and every later one return `BrokenPipe` (design part 3.8: on exit
    /// the engine closes the pipe). Streams already handed out are not touched.
    fn close(&self);
}

/// Why a client could not reach the engine (spec 4.3, design part 4.2). Def: T8. Use: T28.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectError {
    /// Nothing listens on the pipe.
    NotRunning,
    /// Something listens and turned the client away, or it is not an elevated process of the client's user and the
    /// client turned it away (design part 3.3; Ruling W11).
    Refused,
    /// The pipe exists but only an elevated client may open it.
    NotElevated,
    /// This build has no transport to the engine.
    NoTransport,
}

/// The most of `START_REFUSED_FILE` that is read: far more than any refusal, which is one sentence.
const START_REFUSED_MOST: u64 = 64 * 1024;

/// Why the last start was refused, from `START_REFUSED_FILE` in the data folder `data`. None when there is no file,
/// it cannot be read, it is larger than `START_REFUSED_MOST`, or `StartRefused::read` takes it for something else.
/// Def: the desktop app's engine part, task 6. Use: the same, `win::PipeConnector`.
pub fn read_start_refused(data: &Path) -> Option<StartRefused> {
    let file = std::fs::File::open(data.join(START_REFUSED_FILE)).ok()?;
    let mut bytes = Vec::new();
    file.take(START_REFUSED_MOST + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > START_REFUSED_MOST {
        return None;
    }
    StartRefused::read(&bytes)
}

/// The client's end of the pipe (spec 4.3, design part 4.2). Def: T8. Use: T28.
pub trait IpcConnector {
    /// Opens a connection to the engine.
    fn connect(&self) -> Result<IpcStream, ConnectError>;
    /// Why the last start of the engine behind this pipe was refused, for a client that no engine answers; None when
    /// none is known. Its texts hold no control character. Def: the desktop app's engine part, task 6. Use: the same.
    fn last_refusal(&self) -> Option<StartRefused> {
        None
    }
}

/// The tasks that start the engine at sign-in and the desktop app with raised rights (spec 4.3, design part 4.2; the
/// desktop app's design, part 7.1). `win::SchTasks` is the real one, `fakes::FakeAutostart` keeps what it was asked.
/// The texts of its errors are technical details; the app puts its own sentence before them.
/// Def: T8; the desktop app's shell, task 5. Use: the same, task 9.
pub trait Autostart {
    /// Registers the tasks in a folder of their own, in place of those that are there and of the older one, which needs
    /// raised rights. Each one is removed first, so after an error one may be missing until the next installation. An
    /// older one with a data folder of its own is an error, and stays.
    fn install(&self) -> Result<(), String>;
    /// Removes the tasks, the older one too, and their folder unless it holds something else. It needs raised rights.
    /// Ok also when they are not there.
    fn remove(&self) -> Result<(), String>;
    /// Starts the task `kind` now; for the engine's, the older task that the set replaces when its own is not there.
    /// The app's any program of the user may start; the engine's needs raised rights, and `Failed` comes without them.
    /// Ok says that the start was accepted, not that the program runs.
    fn run(&self, kind: TaskKind) -> Result<(), RunError>;
    /// Whether the task `kind` is there and switched on; the older task that the set replaces does not count (IN-R25).
    /// It changes nothing. It may take as long as a few runs of a program, so no thread that must answer calls it.
    /// An error says that it is not known, never that the task is missing.
    /// Def: the desktop app's engine part, task 10. Use: the self-test's `start_at_sign_in`.
    fn state(&self, kind: TaskKind) -> Result<TaskState, String>;
}

/// The desktop app as the engine sees it (its design, part 7.1). `win::DesktopApp` is the real one, `fakes::FakeApp` a
/// test's. Def: the desktop app's engine part, task 4. Use: the same, task 5.
pub trait AppProgram: Send + Sync {
    /// Whether an app runs in this session.
    fn runs(&self) -> bool;
    /// Starts it with raised rights and only its icon. Ok says that it was started, not that it came up. The text of an
    /// error is the bare reason, a technical detail for the log: the caller puts before it that the app was not
    /// started.
    fn start(&self) -> Result<(), String>;
}

/// The file name of the desktop app's program, which is beside the engine's.
/// Def: the desktop app's engine part, task 4. Use: `TaskKind::App`; the same, task 5.
pub const APP_PROGRAM: &str = "lazymkv.exe";
/// The arguments with which the engine starts the app: it has raised rights already, and only its icon is wanted
/// (Ruling SH-R3). Def: the desktop app's engine part, task 4. Use: the same, task 5.
pub const QUIET_APP: [&str; 2] = ["--elevated", "--quiet"];

/// What the engine asks of the machine it runs on (spec 4.3, design part 4.2): the clock, the calendar date and the
/// local time, MakeMKV's registration key and debug log, the running programs, a disc's label, where each tool is
/// installed by default, whether a non-elevated process of the user could write a path, and the optical drives.
/// Def: T8; T3-7 adds now_ms, local_time and user_writable; the desktop app's engine part, task 2, adds optical_drives.
/// Use: T11, T22, T3-8, T3-9, T3-22, T3-23.
pub trait Host: Send + Sync {
    /// The current time, in seconds since the Unix epoch.
    fn now_unix(&self) -> u64;
    /// The current time in milliseconds since the Unix epoch (R23.7, Ruling W16).
    fn now_ms(&self) -> u64;
    /// Today's local date as `yyyy-MM-dd`, the form phase 0's files keep (design part 4.6).
    fn local_date(&self) -> String;
    /// The instant `unix_ms` as local time, `yyyy-MM-dd HH:mm:ss.fff`, under that instant's daylight-saving rule: the
    /// form phase 0 wrote `started` in (design part 4.6, R23.7; scripts/phase0/rip-title.ps1:103).
    fn local_time(&self, unix_ms: u64) -> String;
    /// MakeMKV's registration key, or None when none is set.
    fn makemkv_app_key(&self) -> Option<String>;
    /// Copies MakeMKV's key to where MakeMKV looks when lazymkv runs it, if that is not where the user's own MakeMKV
    /// keeps it: with Windows' Administrator protection on, lazymkv runs as a hidden account. It is called before each
    /// run of MakeMKV, since the user may have typed a new key. Ok also when there is nothing to copy. An error is the
    /// bare reason, without the key. Only the self-test shows it; the call before a run ignores it, since MakeMKV's own
    /// message says what is missing. Ok here, for a host that has one account.
    /// Def: Administrator protection, task 5. Use: `lazymkv_tools::makemkv`, the self-test's MakeMKV check.
    fn bring_makemkv_key(&self) -> Result<(), String> {
        Ok(())
    }
    /// MakeMKV's debug log, or None when the machine has none.
    fn makemkv_debug_log(&self) -> Option<PathBuf>;
    /// The image names of the programs running now, such as `makemkvcon64.exe`.
    fn running_processes(&self) -> Vec<String>;
    /// The volume label of the disc at `root`, or None when it cannot be read.
    fn volume_label(&self, root: &Path) -> Option<String>;
    /// Where `tool` is installed by default on this machine, or None when it has no such place.
    fn default_install_path(&self, tool: Tool) -> Option<PathBuf>;
    /// Whether a non-elevated process of the user could write `path` (design part 3.6, Ruling W17): for a folder, add a
    /// file or a folder, delete a child, delete it, or change its access list or owner; for a file, write, append,
    /// delete it, or change its access list or owner. True when it cannot be told.
    fn user_writable(&self, path: &Path) -> bool;
    /// The IDs of the optical drives, with a disc or without (`drive_id`'s form), sorted. It asks no drive, so an empty
    /// or a busy one answers at once. None here, for a host that does not know its drives.
    /// Def: the desktop app's engine part, task 2. Use: the same, the engine's drive thread.
    fn optical_drives(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Everything the engine takes from the operating system, in one bundle (spec 4.3, design part 4.2). On Windows
/// `engine::native` fills it from `win`; the fakes fill it in tests. Def: T8. Use: T22, T3-23.
pub struct Platform {
    /// Disc arrivals and removals.
    pub drives: Box<dyn DriveWatcher>,
    /// The tray opener.
    pub ejector: Arc<dyn Ejector>,
    /// Child programs.
    pub processes: Arc<dyn ProcessGuard>,
    /// The sleep inhibitor.
    pub awake: Arc<dyn KeepAwake>,
    /// Network shares.
    pub shares: Arc<dyn ShareConnector>,
    /// The secret store.
    pub secrets: Arc<dyn SecretStore>,
    /// The engine's end of the pipe.
    pub ipc: Arc<dyn IpcTransport>,
    /// The machine itself.
    pub host: Arc<dyn Host>,
    /// The tasks that start the engine and the desktop app. The engine only asks how they stand.
    pub autostart: Arc<dyn Autostart + Send + Sync>,
}

/// The suffix `write_atomic` adds to a file's name for the temporary file it writes beside it (design part 7.4, S13).
/// Def: T9. Use: T9, T21.
pub const TEMP_SUFFIX: &str = ".lazymkv-tmp";

/// Writes `bytes` to `path` so that a reader sees the old file or the new one whole, never a part (design part 7.4,
/// S13). It writes `<file name>.lazymkv-tmp` beside `path`, after removing one a crash left there, flushes it with
/// `sync_all` (`FlushFileBuffers` on Windows), and puts it in place of `path`. On Windows that is
/// `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`, tried again while the target is held open
/// (os errors 5, 32 and 33; 10 tries, 10 ms apart, Ruling T3-4-a), and the last error comes back with its raw code,
/// which the store's state.json retry reads (RR1-2); elsewhere it is `std::fs::rename`. It creates no folders: a
/// missing parent gives `ErrorKind::NotFound`, because each caller owns its folder layout (Ruling T9-c). A path with no
/// file name gives `ErrorKind::InvalidInput`. A failure after the temporary file was made (the write, the flush or the
/// move) removes it, best effort, and returns that failure's error (PR #14 review round 1 (R17)). Def: T9; T3-4 swaps
/// in `MoveFileExW` on Windows. Use: T21 to T26.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path has no file name"))?;
    let mut temp_name = name.to_os_string();
    temp_name.push(TEMP_SUFFIX);
    let temp = path.parent().unwrap_or_else(|| Path::new("")).join(temp_name);
    match std::fs::remove_file(&temp) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = std::fs::File::create(&temp)?;
    let flushed = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    #[cfg(windows)]
    let placed = flushed.and_then(|()| win::move_replacing(&temp, path));
    #[cfg(not(windows))]
    let placed = flushed.and_then(|()| std::fs::rename(&temp, path));
    if placed.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    placed
}

/// Moves `from` to `to` and fails with `ErrorKind::AlreadyExists` when `to` is there, so a finished file is never
/// overwritten (design part 6.5, LIB-8, S13). On Windows it is one `MoveFileExW(from, to, 0)`: without
/// `MOVEFILE_REPLACE_EXISTING` an existing `to` fails with os error 80 or 183, and without `MOVEFILE_COPY_ALLOWED` a
/// move to another volume fails with os error 17 instead of copying, so within a share it is the server's rename.
/// Elsewhere, where only the Linux and macOS CI runs use it, it is `hard_link` then `remove_file`, which is not atomic:
/// a stop between the two leaves both names on one file, which File then finishes (design part 6.5).
/// Def: T9; T3-4 swaps in `MoveFileExW` on Windows. Use: T24, T26, T3-14.
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        win::move_no_replace(from, to)
    }
    #[cfg(not(windows))]
    {
        std::fs::hard_link(from, to)?;
        std::fs::remove_file(from)
    }
}

/// Puts `from` in place of `to`, replacing a file that is there (ruling T33-R5). On Windows it is
/// `MoveFileExW(from, to, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`, tried again while the target is held
/// open, as `write_atomic` does; elsewhere it is `std::fs::rename`. Unlike `rename_no_replace` it never fails because
/// `to` exists, so the caller checks first that the file at `to` is one it may replace. A target that is a folder, and
/// `from` on another volume, fail. Def: T33-8.
pub fn rename_replacing(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        win::move_replacing(from, to)
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(from, to)
    }
}

/// Appends `text` to the log `file` in one write. A file that already has `limit` bytes or more is first renamed over
/// `previous`, so a file can be over the limit by the one text that took it there (SP-R8). When the size cannot be read
/// or the rename fails, the text is appended all the same, and the next call tries again. It takes no lock and keeps no
/// handle, so a panic hook can use it. So callers that have no lock of their own and meet at the turn-over can lose the
/// file at `previous`: the second renames the new, short log over the one that was just put there. It creates no
/// folders. Def: the installer's small protections. Use: the engine's engine.log, the desktop app's app.log.
pub fn append_rotated(file: &Path, previous: &Path, limit: u64, text: &[u8]) -> io::Result<()> {
    if std::fs::metadata(file).is_ok_and(|found| found.len() >= limit) {
        let _ = std::fs::rename(file, previous);
    }
    std::fs::OpenOptions::new().create(true).append(true).open(file)?.write_all(text)
}

/// Makes the file `path` new, of length `len`, taking no space for its bytes where the system allows it (ruling ST-18).
/// It never opens an existing file: one that is there is `ErrorKind::AlreadyExists`. On Windows the file is first
/// marked sparse with `DeviceIoControl(FSCTL_SET_SPARSE)`, and a refused mark is the error. Elsewhere nothing is
/// marked: a file whose length is set past its end is sparse on a file system that has sparse files (APFS, ext4,
/// XFS, Btrfs), while one without them (HFS+, exFAT, FAT) takes the full size or fails, and nothing here refuses it
/// (A-M7). Then the length is set. A failure after the file was made removes
/// it, best effort, and returns that failure's error. Def: ST-18. Use: the disc tree's stand-ins for clips.
pub fn make_sparse_file(path: &Path, len: u64) -> io::Result<()> {
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let made = mark_sparse(&file).and_then(|()| file.set_len(len));
    drop(file);
    if made.is_err() {
        let _ = std::fs::remove_file(path);
    }
    made
}

#[cfg(windows)]
fn mark_sparse(file: &std::fs::File) -> io::Result<()> {
    win::mark_sparse(file)
}

#[cfg(not(windows))]
fn mark_sparse(_file: &std::fs::File) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[allow(dead_code)] // ci_factor, skip and cue serve the Windows tests, so the other systems never call them
mod testutil;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;
    use std::sync::Mutex;

    use super::*;
    use lazymkv_core::testsupport::Scratch;

    #[test]
    fn a_refused_start_is_read_from_the_data_folder_and_anything_else_gives_none() {
        let scratch = Scratch::new("refused-read");
        let file = scratch.0.join("start-refused.json");
        assert_eq!(read_start_refused(&scratch.0), None, "no file");
        fs::write(&file, "half of a li").unwrap();
        assert_eq!(read_start_refused(&scratch.0), None, "not JSON");
        let text = r#"{"time":7,"version":"0.1.0","message":"no\nway"}"#;
        fs::write(&file, text).unwrap();
        let read = StartRefused { time: 7, version: "0.1.0".to_string(), message: "no way".to_string() };
        assert_eq!(read_start_refused(&scratch.0), Some(read));
        // Still JSON with the three keys, and far longer than any refusal.
        fs::write(&file, format!("{text}{}", " ".repeat(100_000))).unwrap();
        assert_eq!(read_start_refused(&scratch.0), None, "very large");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert_eq!(read_start_refused(&scratch.0), None, "a folder");
    }

    #[test]
    fn a_full_log_becomes_the_previous_one() {
        let scratch = Scratch::new("rotated");
        let (file, previous) = (scratch.0.join("a.log"), scratch.0.join("a.previous.log"));
        let add = |text: &str| append_rotated(&file, &previous, 4, text.as_bytes()).unwrap();
        let read = |path: &Path| fs::read_to_string(path).unwrap_or_default();
        add("ab\n");
        add("cd\n");
        assert_eq!((read(&file), read(&previous)), ("ab\ncd\n".to_string(), String::new()), "one line over is fine");
        add("ef\n");
        assert_eq!((read(&file), read(&previous)), ("ef\n".to_string(), "ab\ncd\n".to_string()));
        add("gh\n");
        add("ij\n");
        assert_eq!((read(&file), read(&previous)), ("ij\n".to_string(), "ef\ngh\n".to_string()), "the older one goes");
    }

    /// A folder in the place of the previous log lets nothing be moved there.
    #[test]
    fn a_log_that_cannot_be_turned_over_goes_on_until_it_can() {
        let scratch = Scratch::new("rotated-later");
        let (file, previous) = (scratch.0.join("a.log"), scratch.0.join("a.previous.log"));
        let add = |text: &str| append_rotated(&file, &previous, 4, text.as_bytes()).unwrap();
        fs::create_dir_all(previous.join("in the way")).unwrap();
        add("abcd\n");
        add("ef\n");
        assert_eq!(fs::read_to_string(&file).unwrap(), "abcd\nef\n");
        fs::remove_dir_all(&previous).unwrap();
        add("gh\n");
        assert_eq!(fs::read_to_string(&file).unwrap(), "gh\n");
        assert_eq!(fs::read_to_string(&previous).unwrap(), "abcd\nef\n");
    }

    #[test]
    fn make_sparse_file_sets_the_length_and_refuses_an_existing_file() {
        let scratch = Scratch::new("sparse");
        let dir = &scratch.0;
        let path = dir.join("clip.m2ts");
        make_sparse_file(&path, 3_000_000_000).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), 3_000_000_000);
        let empty = dir.join("empty.m2ts");
        make_sparse_file(&empty, 0).unwrap();
        assert_eq!(fs::metadata(&empty).unwrap().len(), 0);
        let taken = dir.join("taken.m2ts");
        fs::write(&taken, "old").unwrap();
        let error = make_sparse_file(&taken, 10).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&taken).unwrap(), b"old");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert!(fs::metadata(&path).unwrap().blocks() * 512 < 1024 * 1024, "the stand-in holds blocks");
        }
    }

    #[test]
    fn write_atomic_replaces_the_file_whole() {
        let scratch = Scratch::new("atomic");
        let dir = &scratch.0;
        let path = dir.join("state.json");
        write_atomic(&path, b"{\"format\":\"lazymkv job v1\",\"longer\":true}").unwrap();
        write_atomic(&path, b"{}").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn a_temporary_file_a_crash_left_is_removed_at_the_next_write() {
        let scratch = Scratch::new("atomic-left");
        let dir = &scratch.0;
        fs::write(dir.join("state.json.lazymkv-tmp"), "junk").unwrap();
        write_atomic(&dir.join("state.json"), b"{}").unwrap();
        assert!(!dir.join(format!("state.json{TEMP_SUFFIX}")).exists());
        assert_eq!(fs::read_to_string(dir.join("state.json")).unwrap(), "{}");
    }

    /// PR #14 review round 1 (R17): a write whose move fails removes the temporary file it made. The target is a
    /// folder, which no move replaces on any system, and the folder and its file stay as they were.
    #[test]
    fn a_write_whose_move_fails_leaves_no_temporary_file() {
        let scratch = Scratch::new("atomic-move-fails");
        let dir = &scratch.0;
        let target = dir.join("state.json");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("inside.txt"), "kept").unwrap();
        assert!(write_atomic(&target, b"{}").is_err());
        assert!(!dir.join(format!("state.json{TEMP_SUFFIX}")).exists());
        assert!(target.is_dir());
        assert_eq!(fs::read_to_string(target.join("inside.txt")).unwrap(), "kept");
        assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn write_atomic_into_a_missing_folder_fails_with_not_found() {
        let scratch = Scratch::new("atomic-missing");
        let dir = &scratch.0;
        let error = write_atomic(&dir.join("absent").join("state.json"), b"{}").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(!dir.join("absent").exists());
    }

    #[test]
    fn rename_replacing_puts_the_file_in_place_of_an_existing_one() {
        let scratch = Scratch::new("rename-replacing");
        let dir = &scratch.0;
        let (from, to) = (dir.join("a.mkv.partial"), dir.join("a.mkv"));
        fs::write(&from, "new").unwrap();
        fs::write(&to, "old").unwrap();
        rename_replacing(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");
        assert!(!from.exists());
    }

    #[test]
    fn rename_replacing_moves_when_the_target_is_free() {
        let scratch = Scratch::new("rename-replacing-free");
        let dir = &scratch.0;
        let (from, to) = (dir.join("a.mkv.partial"), dir.join("a.mkv"));
        fs::write(&from, "new").unwrap();
        rename_replacing(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(&to).unwrap(), "new");
        assert!(!from.exists());
    }

    #[test]
    fn rename_no_replace_refuses_an_existing_target() {
        let scratch = Scratch::new("rename-taken");
        let dir = &scratch.0;
        let (from, to) = (dir.join("a.mkv.partial"), dir.join("a.mkv"));
        fs::write(&from, "new").unwrap();
        fs::write(&to, "old").unwrap();
        assert_eq!(rename_no_replace(&from, &to).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&from).unwrap(), "new");
        assert_eq!(fs::read_to_string(&to).unwrap(), "old");
    }

    #[test]
    fn rename_no_replace_moves_when_the_target_is_free() {
        let scratch = Scratch::new("rename-free");
        let dir = &scratch.0;
        let (from, to) = (dir.join("a.mkv.partial"), dir.join("a.mkv"));
        fs::write(&from, "placeholder").unwrap();
        rename_no_replace(&from, &to).unwrap();
        assert!(!from.exists());
        assert_eq!(fs::read_to_string(&to).unwrap(), "placeholder");
    }

    /// Keeps a copy of each spawn and starts nothing.
    struct Seen(Mutex<Vec<Spawn>>);

    impl ProcessGuard for Seen {
        fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
            self.0.lock().unwrap().push(spawn.clone());
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// Notes A1 and call 10, T6-R2: the wrapper gives a spawn with no limit its own and keeps every other field. The
    /// review of pull request #21 (X10): it never raises a lower limit a spawn already carries.
    #[test]
    fn a_memory_limited_guard_sets_the_limit_and_changes_nothing_else() {
        let seen = Seen(Mutex::new(Vec::new()));
        let spawn = Spawn { program: "p".into(), args: vec!["a".into()], env: vec![("K".into(), "V".into())],
            below_normal: true, cwd: Some("d".into()), memory_limit: None, bare_env: false };
        assert!(MemoryLimited::new(&seen, 4096).spawn(&spawn).is_err());
        let got = seen.0.lock().unwrap().remove(0);
        assert_eq!(got.memory_limit, Some(4096));
        assert_eq!((got.program, got.args, got.env, got.below_normal, got.cwd),
                   (spawn.program, spawn.args, spawn.env, spawn.below_normal, spawn.cwd));
        assert_eq!(Spawn::default().memory_limit, None);
        for (own, passed) in [(Some(1024), 1024), (Some(4096), 4096), (Some(8192), 4096)] {
            let limited = Spawn { memory_limit: own, ..Spawn::default() };
            assert!(MemoryLimited::new(&seen, 4096).spawn(&limited).is_err());
            let got = seen.0.lock().unwrap().remove(0);
            assert_eq!(got.memory_limit, Some(passed), "a spawn carrying {own:?} through a 4096 wrapper");
        }
    }

    /// SC-2: each refusal reads as its fixed sentence, and a failed call names only its kind, never the system's words.
    #[test]
    fn a_user_start_error_reads_as_its_sentence() {
        assert_eq!(UserStartError::NoDesktop.to_string(), "no desktop of the user was found");
        assert_eq!(UserStartError::NotTheUser.to_string(), "the desktop belongs to another user or session");
        assert_eq!(UserStartError::Raised.to_string(), "the desktop's own program has raised rights");
        let not_lowered = "the started program did not get the user's ordinary rights and was ended";
        assert_eq!(UserStartError::NotLowered.to_string(), not_lowered);
        let os = UserStartError::Os(io::Error::new(io::ErrorKind::NotFound, "a private path"));
        assert_eq!(os.to_string(), format!("the start failed: {}", io::ErrorKind::NotFound));
        assert!(!os.to_string().contains("private"));
    }

    /// SC-1: elsewhere than Windows the engine is never raised.
    #[cfg(not(windows))]
    #[test]
    fn this_process_is_not_raised_elsewhere_than_windows() {
        assert!(!process_is_raised());
    }

    /// MR3-R10: elsewhere than Windows no container exists, so no entry is ever missing and none can be added.
    #[cfg(not(windows))]
    #[test]
    fn elsewhere_than_windows_no_access_entry_is_missing_and_none_is_added() {
        let sid = "S-1-15-2-1";
        assert_eq!(container_sid("lazymkv.menu").unwrap_err().kind(), io::ErrorKind::Unsupported);
        let scratch = Scratch::new("container-elsewhere");
        assert!(folder_entry_present(&scratch.0, sid).unwrap());
        assert_eq!(add_folder_entry(&scratch.0, sid).unwrap_err().kind(), io::ErrorKind::Unsupported);
    }

    /// T5-R54: a literal that ends with `..Spawn::default()` adds nothing of its own.
    #[test]
    fn a_default_spawn_is_empty() {
        let spawn = Spawn::default();
        assert_eq!(spawn.program, PathBuf::new());
        assert!(spawn.args.is_empty());
        assert!(spawn.env.is_empty());
        assert!(!spawn.below_normal);
        assert!(!spawn.bare_env);
    }
}
