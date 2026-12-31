//! The engine binary on Windows (design parts 3.1 to 3.8, 4.2; S28; Rulings W1 to W5, W19, W26, W27): the start-up
//! sequence, the native `Platform`, and the wait for a stop. Ruling W26's offline transport and undelivering sink are
//! replaced by the live transport (design part 8.1) and the webhook notifier (design part 8.6).
//!
//! The start-up texts, each one line on standard error with exit 1 (Rulings W2 to W4, T3-23-d, PF3-S23-24-2):
//! `NOT_ELEVATED`; no `--data` and no ProgramData folder in the registry, `NO_PROGRAM_DATA`; no `--data` and a
//! `ProgramData` variable that names another folder, `lazymkv-engine: the ProgramData variable (<variable>) differs
//! from the registry's ProgramData (<registry>); give --data DIR (design part 3.5)` (whole-branch review F2);
//! `ENGINE_RUNNING`; a squatter, `lazymkv-engine: <mutex> is held by <account>, which is not an engine (design part
//! 3.3)`; a mutex error, `lazymkv-engine: <mutex> could not be taken: <error>`; a refused data folder,
//! `lazymkv-engine: ` and `protect_data_folder`'s text; a held pipe, `lazymkv-engine: another process holds the pipe
//! <pipe> (design part 3.3)`; any other start failure, `lazymkv-engine: the engine could not start: <error>`; a stop
//! that failed, `lazymkv-engine: the engine did not stop cleanly: <error>`, whose exit code is `ENDED_BY_ITSELF` when
//! nobody asked for the stop (WR-R7); and `STOPPED_STARTING` when the console stops a start.
//!
//! With `--no-window` this program is first the watcher, `run_watched`, which starts itself once more as the engine and
//! again after a crash (the installer design, part 6.2). When it cannot start it, it says `lazymkv-engine: the engine
//! could not be started: <error>`.
//!
//! A start that fails once the data folder is known to be safe also leaves its text there, in `START_REFUSED_FILE`,
//! since the console window of an engine in the background is hidden; the next start that succeeds removes the file.

use std::ffi::OsString;
use std::fmt::Display;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use lazymkv_clients::{HttpTransport, UreqTransport};
use lazymkv_core::ipc::{StartRefused, START_REFUSED_FILE};
use lazymkv_core::VERSION;
use lazymkv_platform::security::{AppNames, TokenFacts};
use lazymkv_platform::win::{
    fail_critical_errors, hide_console_window, hide_crash_window, on_console_stop, own_token, program_data,
    protect_data_folder, real_user_sid, set_windows_folder_variables, share_connector, CredentialStore, DesktopApp,
    EngineMutex, MutexRefusal, PipeServer, SchTasks, WinDrives, WinEjector, WinHost, WinKeepAwake,
};
use lazymkv_platform::{
    native_guard, write_atomic, AppProgram, Bounded, DriveWatcher, Ejector, Host, Platform, ProcessGuard, SecretStore,
    TaskSet, APP_PROGRAM, MUTEX_NAME, PIPE_NAME, QUIET_APP, SHARE_CALL_LIMIT,
};

use crate::own_folders::own_folders;
use crate::store::log_failed_parts;
use crate::watcher::{self, Watched, GIVEN_UP};
use crate::{
    start, start_args, AppTimes, EngineConfig, EngineHandle, NotifySink, Services, ShutdownHandle, StartArgs, StdTimers,
    WebhookSink, CLEANUP_MINUTES, LAUNCHER_NAME, USAGE,
};

/// A start whose token is not elevated (design part 3.2; Ruling W3). Def: T3-23. Use: T3-23.
pub const NOT_ELEVATED: &str = "lazymkv-engine: run lazymkv-engine elevated (design part 3.2)";
/// A start that met another engine's mutex (design part 3.3). Def: T3-23. Use: T3-23.
pub const ENGINE_RUNNING: &str = "lazymkv-engine: an engine is already running (design part 3.3)";
/// The console's stop event before `start` returned (design part 3.8; Ruling W19). Def: T3-23. Use: T3-23.
pub const STOPPED_STARTING: &str = "lazymkv-engine: stopped by the console while starting (design part 3.8)";
/// The exit code of an engine that ended with a part of it failed and no stop asked for, which the watcher starts again
/// (WR-R7). Def: the installer's watcher, task 2. Use: `run`.
const ENDED_BY_ITSELF: i32 = 3;

/// A start with no `--data` whose registry gives no ProgramData folder (design part 3.1; Ruling W1, amended after the
/// whole-branch review (F2)).
const NO_PROGRAM_DATA: &str = "lazymkv-engine: the registry's ProgramData could not be read; give --data DIR";
/// The line of engine.log of an engine in the background that has no desktop app to start. Def: the desktop app's
/// engine part, task 5.
const NO_APP: &str = "the desktop app is not beside the engine";

/// What `run_with` builds the engine from; each None takes the production part (Rulings W26, W27; design parts 8.1,
/// 8.6). Def: T3-23; T4-17 adds notify and cleanup_minutes. Use: T3-23, T4-17.
pub struct NativeOptions {
    /// The mutex's name: `MUTEX_NAME`, or a test's own.
    pub mutex: String,
    /// The pipe's name: `PIPE_NAME`, or a test's own.
    pub pipe: String,
    /// None: `WinDrives::new()`.
    pub drives: Option<Box<dyn DriveWatcher>>,
    /// None: `WinEjector`.
    pub ejector: Option<Arc<dyn Ejector>>,
    /// None: `native_guard()`, the Job Object runner (Ruling T3-23-a).
    pub processes: Option<Arc<dyn ProcessGuard>>,
    /// None: `CredentialStore::new()`.
    pub secrets: Option<Arc<dyn SecretStore>>,
    /// None: `UreqTransport::new()` (design part 8.1).
    pub http: Option<Arc<dyn HttpTransport>>,
    /// None: `WebhookSink::new(Arc::clone(&http), Arc::clone(&secrets))` over this run's transport and store (design
    /// part 8.6).
    pub notify: Option<Box<dyn NotifySink>>,
    /// None: standard error, written through the engine's console mirror (design part 3.5; Ruling W26; review round 1
    /// of pull request 3, V5).
    pub console: Option<Box<dyn Write + Send>>,
    /// None: `win::on_console_stop`.
    pub console_stop: Option<Box<dyn FnOnce(Box<dyn Fn() + Send + Sync>) -> io::Result<()> + Send>>,
    /// None: `win::own_token()` (design part 3.2), and `win::real_user_sid()` names who may read the data folder. With
    /// a token given here, that is the token's own user.
    pub token: Option<TokenFacts>,
    /// The `ProgramData` variable compared with the registry's folder when no `--data` is given (design part 3.5;
    /// whole-branch review F2). None: the process's own variable.
    pub program_data_var: Option<OsString>,
    /// The cleanup's period in minutes (design part 5.9; Ruling T4-R11); None runs no cleanup.
    pub cleanup_minutes: Option<u32>,
    /// What `--no-window` calls first (OR-10). None: `win::hide_console_window`, its answer ignored (a process with no
    /// console window has nothing to hide).
    pub hide_window: Option<Box<dyn FnOnce() + Send>>,
    /// The desktop app an engine with `--no-window` starts and keeps open. None: `win::DesktopApp` beside the engine.
    /// Def: the desktop app's engine part, task 5.
    pub app: Option<Arc<dyn AppProgram>>,
}

impl NativeOptions {
    /// `MUTEX_NAME`, `PIPE_NAME`, `cleanup_minutes` `CLEANUP_MINUTES`, and every other field None, so the binary
    /// builds the live transport and the webhook notifier (design parts 3.3, 4.2, 5.9, 8.1, 8.6). Def: T3-23; T4-17.
    /// Use: T3-23, T4-17.
    pub fn production() -> NativeOptions {
        NativeOptions {
            mutex: MUTEX_NAME.to_string(),
            pipe: PIPE_NAME.to_string(),
            drives: None,
            ejector: None,
            processes: None,
            secrets: None,
            http: None,
            notify: None,
            console: None,
            console_stop: None,
            token: None,
            program_data_var: None,
            cleanup_minutes: Some(CLEANUP_MINUTES),
            hide_window: None,
            app: None,
        }
    }
}

/// Runs the engine on Windows until a `shutdown` request or the console's stop event stops it (design parts 3.1 to 3.8,
/// and design parts 8.1 and 8.6 (T4-17); Rulings W1 to W5, W19, W26; OR-10): the Windows folder's two variables
/// (`set_windows_folder_variables`, design part 3.5), the arguments, with `--no-window` the console window hidden
/// (`NativeOptions::hide_window`), the elevation check, the default data folder's place when no `--data` is given
/// (whole-branch review F2), the mutex, the data folder, the first pipe instance, the console handler, the process's
/// critical-error mode (`fail_critical_errors`, review round 1 of pull request 3, V6), then `start`, with `--no-window`
/// also of the desktop app (`desktop_app`). Returns 0 after a clean stop, 1 for a refusal, a failed start or a stop
/// that was asked for and did not end cleanly, 2 for a usage error, and `ENDED_BY_ITSELF`; every refusal's text goes to
/// `err` (Step 3 lists them). Def: T3-23; T4-17; the installer's watcher, task 2. Use: T3-23, T4-17.
pub fn run_with(args: &[String], err: &mut dyn Write, mut options: NativeOptions) -> i32 {
    // Design part 3.5: first of all, while no other thread of the engine runs and no Windows call that would follow a
    // foreign folder was made. Every tool the engine starts inherits the two.
    set_windows_folder_variables();
    let parsed = match start_args(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            let _ = writeln!(err, "{USAGE}\nlazymkv-engine: error: {message}");
            return 2;
        }
    };
    // OR-10: right after the arguments, so that no console window shows on the desktop to be closed; a refusal after
    // this still goes to standard error, into the hidden window or wherever standard error is redirected.
    let hide_window = options.hide_window.take();
    if parsed.no_window {
        match hide_window {
            Some(hide) => hide(),
            None => {
                hide_console_window();
            }
        }
    }
    match run(parsed, options) {
        Ok(()) => 0,
        Err(Failed { text, code }) => {
            let _ = writeln!(err, "{text}");
            code
        }
    }
}

/// The watcher (WR-R1): runs the engine that `args` ask for as a process of its own, this program with one word more,
/// and starts it again after a crash (`watcher::watch`). `parsed` is what `args` say. It begins as `run_with` does: the
/// Windows folder's two variables, which its engine inherits, then the console window, which its engine shares and so
/// leaves alone (WR-R5). Returns the code of the last engine, having left the reason in the data folder when it gave up
/// (`leave_given_up`); 1, with a line on `err`, when the engine could not be started. Def: the installer's watcher,
/// task 2. Use: `main_with`.
pub(crate) fn run_watched(args: &[String], parsed: &StartArgs, err: &mut dyn Write) -> i32 {
    set_windows_folder_variables();
    hide_console_window();
    let begun = Instant::now();
    let watched = std::env::current_exe().and_then(|program| {
        let mut run = |crashed: Option<String>| watcher::run_once(&program, args, crashed.as_deref());
        watcher::watch(&mut run, &|| begun.elapsed(), &thread::sleep)
    });
    match watched {
        Ok(Watched::Ended(code)) => code,
        Ok(Watched::GaveUp(code)) => {
            if let (Ok(data), Ok(user)) = (data_folder(parsed.data.as_deref(), None), real_user_sid()) {
                leave_given_up(&data, &user);
            }
            code
        }
        Err(error) => {
            let _ = writeln!(err, "lazymkv-engine: the engine could not be started: {error}");
            1
        }
    }
}

/// Leaves in the data folder `data` that the watcher gave up. The folder's check is the engine's own, made again, since
/// the engine that made it has ended: a folder that fails it gets nothing (WR-R4).
fn leave_given_up(data: &Path, user_sid: &str) {
    if protect_data_folder(data, user_sid).is_ok() {
        leave_reason(data, GIVEN_UP);
    }
}

/// Why `run` ended badly: the text for standard error, and the exit code.
struct Failed {
    text: String,
    code: i32,
}

/// The text of a refusal or a failed start.
impl From<String> for Failed {
    fn from(text: String) -> Failed {
        Failed { text, code: 1 }
    }
}

/// `run_with` after the arguments (Ruling W3's order). The mutex is held until this returns, on every path, so the
/// engine releases it on exit (design part 3.8). Once the data folder is known to be safe, a watched engine notes there
/// where a thread failed (`log_failed_parts`), a start that fails leaves its text there (`leave_reason`) and a start
/// that succeeds removes what an earlier one left. What goes wrong after `start` has returned leaves nothing. A watched
/// engine also turns off the window of a crash, which can hold it once it is dead (`hide_crash_window`).
fn run(args: StartArgs, mut options: NativeOptions) -> Result<(), Failed> {
    let StartArgs { data, no_window, watched, restarted_after } = args;
    // Design part 3.2; Ruling W3: the check only reads the token, so it comes before the mutex, the first step with an
    // effect.
    let (elevated, user_sid) = match options.token.take() {
        Some(token) => (token.elevated, token.user_sid),
        None => {
            let token = own_token().map_err(|error| could_not_start(&error))?;
            (token.elevated, real_user_sid().map_err(|error| could_not_start(&error))?)
        }
    };
    if !elevated {
        return Err(NOT_ELEVATED.to_string().into());
    }
    // Whole-branch review F2: the default folder's check, like the elevation check, only reads the process's own
    // inputs, so it too comes before the mutex.
    let data = data_folder(data.as_deref(), options.program_data_var.take())?;
    let _mutex =
        EngineMutex::take(&options.mutex).map_err(|refusal| mutex_refusal_text(&options.mutex, &refusal))?;
    protect_data_folder(&data, &user_sid).map_err(|text| format!("lazymkv-engine: {text}"))?;
    let mut not_hidden = None;
    if watched {
        log_failed_parts(&data);
        not_hidden = hide_crash_window().err();
    }
    let engine = start_engine(data.clone(), no_window, restarted_after, options)
        .inspect_err(|text| leave_reason(&data, text))?;
    if let Some(error) = not_hidden {
        engine.log(&format!("Windows' window for a crash could not be turned off: {error}"));
    }
    // A file that cannot be removed stays: its time says which start it speaks of.
    let _ = fs::remove_file(data.join(START_REFUSED_FILE));
    engine.wait_for_exit(None);
    let code = if engine.stop_asked() { 1 } else { ENDED_BY_ITSELF };
    engine.stop().map_err(|error| {
        let text = format!("lazymkv-engine: the engine did not stop cleanly: {error}");
        Failed { text, code }
    })
}

/// The start in the data folder `data`, which `protect_data_folder` has checked, up to the return of `start`: the
/// running engine, or the text of what was refused. `run` calls it once it holds the mutex.
fn start_engine(
    data: PathBuf,
    no_window: bool,
    restarted_after: Option<String>,
    options: NativeOptions,
) -> Result<EngineHandle, String> {
    let NativeOptions {
        pipe,
        drives,
        ejector,
        processes,
        secrets,
        http,
        notify,
        console,
        console_stop,
        cleanup_minutes,
        app,
        mutex: _,
        token: _,
        program_data_var: _,
        hide_window: _,
    } = options;
    let ipc = PipeServer::bind(&pipe).map_err(|error| match error.kind() {
        io::ErrorKind::AddrInUse => {
            format!("lazymkv-engine: another process holds the pipe {pipe} (design part 3.3)")
        }
        _ => could_not_start(&error),
    })?;
    // Ruling W19: installed before `start`, whose MakeMKV check a stop event then ends with the process.
    let slot: Arc<Mutex<Option<ShutdownHandle>>> = Arc::default();
    let handler = console_handler(Arc::clone(&slot));
    let installed = match console_stop {
        Some(install) => install(handler),
        None => on_console_stop(handler),
    };
    installed.map_err(|error| could_not_start(&error))?;
    // Review round 1 of pull request 3 (V6): after every start-up refusal, so W3's order is untouched, and before the
    // drive watcher, start's MakeMKV check and the present discs' arrivals, so no thread or child of the engine meets
    // Windows' "No Disk" box.
    fail_critical_errors();
    let drives: Box<dyn DriveWatcher> = match drives {
        Some(drives) => drives,
        None => Box::new(WinDrives::new().map_err(|error| could_not_start(&error))?),
    };
    let ejector: Arc<dyn Ejector> = ejector.unwrap_or_else(|| Arc::new(WinEjector));
    let processes = processes.unwrap_or_else(native_guard);
    let awake = WinKeepAwake::new().map_err(|error| could_not_start(&error))?;
    let secrets: Arc<dyn SecretStore> = secrets.unwrap_or_else(|| Arc::new(CredentialStore::new()));
    let http: Arc<dyn HttpTransport> = http.unwrap_or_else(|| Arc::new(UreqTransport::new()));
    let notify: Box<dyn NotifySink> =
        notify.unwrap_or_else(|| Box::new(WebhookSink::new(Arc::clone(&http), Arc::clone(&secrets))));
    // The one share connector of this run: its memory of refused credentials is its own (Review Focus 5), so every
    // consumer, the steps, the checks and the self-test, reads it through `Platform.shares`. Each of its calls answers
    // within 30 s, or counts as unreachable (T35-R16).
    let shares = Arc::new(Bounded::new(share_connector(Arc::clone(&secrets)), SHARE_CALL_LIMIT));
    let host: Arc<dyn Host> = Arc::new(WinHost::new());
    let exe = std::env::current_exe().ok();
    let paths = exe.as_deref().map(binary_paths);
    let beside = |path: fn(&BinaryPaths) -> &PathBuf| paths.as_ref().map(|paths| path(paths).clone());
    let (app, no_app) = match desktop_app(no_window, app, beside(|paths| &paths.app), Arc::clone(&host)) {
        Ok(app) => (app, None),
        Err(line) => (None, Some(line)),
    };
    let platform = Platform {
        drives,
        ejector,
        processes,
        awake: Arc::new(awake),
        shares,
        secrets,
        ipc: Arc::new(ipc),
        autostart: Arc::new(scheduler(Arc::clone(&host))),
        host,
    };
    let app = app.map(|app| (app, AppTimes::default()));
    let services = Services { platform, http, notify, timers: Arc::new(StdTimers), steps: None, app };
    let console: Box<dyn Write + Send> = match console {
        Some(console) => console,
        None => Box::new(io::stderr()),
    };
    // The desktop app keeps its own files beside the default data folder, whatever `--data` says.
    let app_folder = program_data().map(|data| data.with_file_name("lazymkv-app"));
    // A folder is compared by its full name, and `--data` can be a relative one.
    let full_data = std::path::absolute(&data).unwrap_or_else(|_| data.clone());
    let config = EngineConfig {
        own_folders: own_folders(exe.as_deref(), &full_data, app_folder),
        data,
        resources: beside(|paths| &paths.resources),
        limits_override: None,
        path_var: std::env::var_os("PATH"),
        ctl: beside(|paths| &paths.ctl),
        console: Some(console),
        cleanup_minutes,
        ocr: beside(|paths| &paths.ocr),
        ocr_cap_override: None,
        menu_run: beside(|paths| &paths.menu_run),
        menu: beside(|paths| &paths.menu),
        menu_launch: beside(|paths| &paths.menu_launch),
        menu_runtime: beside(|paths| &paths.menu_runtime),
        folders_at_start: true,
        restarted_after,
        own_version: Some(lazymkv_core::VERSION.to_string()),
    };
    let engine = start(config, services).map_err(|error| could_not_start(&error))?;
    if let Some(line) = no_app {
        engine.log(line);
    }
    *lock(&slot) = Some(engine.shutdown_handle());
    Ok(engine)
}

/// Windows' Task Scheduler, as the desktop app asks it (`start.rs` there). The engine makes, starts and removes no
/// task: it only asks how the released app's stand, which needs no more than their names. Def: the desktop app's engine
/// part, task 10. Use: the same.
fn scheduler(host: Arc<dyn Host>) -> SchTasks {
    let program = std::env::current_exe().unwrap_or_default();
    SchTasks {
        set: TaskSet::release(),
        programs: program.parent().map(Path::to_path_buf).unwrap_or_default(),
        app_arguments: "--elevated".to_string(),
        host,
    }
}

/// Leaves why this start failed in the data folder `data`, which `protect_data_folder` has checked, for a client that
/// then meets no engine. `write_atomic` puts it there, so that a reader never sees half of it. A write that fails is
/// ignored: the start has failed already, and `run` returns its own text.
fn leave_reason(data: &Path, text: &str) {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let refused = StartRefused { time, version: VERSION.to_string(), message: text.to_string() };
    let Ok(bytes) = serde_json::to_vec(&refused) else {
        return;
    };
    let _ = write_atomic(&data.join(START_REFUSED_FILE), &bytes);
}

/// The desktop app this engine starts and keeps open: none without `no_window`, since an engine in a window was started
/// by hand; else `given`, a test's own; else the program at `beside`. Err is the line for engine.log when that is not
/// there. Def: the desktop app's engine part, task 5.
fn desktop_app(
    no_window: bool,
    given: Option<Arc<dyn AppProgram>>,
    beside: Option<PathBuf>,
    host: Arc<dyn Host>,
) -> Result<Option<Arc<dyn AppProgram>>, &'static str> {
    if !no_window {
        return Ok(None);
    }
    if given.is_some() {
        return Ok(given);
    }
    let program = beside.filter(|program| program.is_file()).ok_or(NO_APP)?;
    Ok(Some(Arc::new(DesktopApp::new(program, &QUIET_APP, AppNames::release(), host))))
}

/// The data folder of a start: `given`, `--data`'s value, else `default_data` for `variable`, a test's own, or for the
/// process's `ProgramData` variable.
fn data_folder(given: Option<&str>, variable: Option<OsString>) -> Result<PathBuf, String> {
    match given {
        Some(data) => Ok(PathBuf::from(data)),
        None => default_data(variable.or_else(|| std::env::var_os("ProgramData"))),
    }
}

/// The data folder of a start with no `--data` (design part 3.1; Ruling W1, amended after the whole-branch review
/// (F2)): `program_data()`, the registry's ProgramData folder joined with `lazymkv`. Err is `NO_PROGRAM_DATA` when the
/// registry gives none, and the refusal naming both folders when `variable`, the `ProgramData` variable, is set and
/// is not the registry's folder (`same_folder`): a non-elevated process of the user can set the variable, and the
/// engine would otherwise trust a folder it chose (design part 3.5).
fn default_data(variable: Option<OsString>) -> Result<PathBuf, String> {
    let data = program_data().ok_or(NO_PROGRAM_DATA)?;
    let registry = data.parent().ok_or(NO_PROGRAM_DATA)?;
    match variable {
        Some(variable) if !same_folder(Path::new(&variable), registry) => Err(format!(
            "lazymkv-engine: the ProgramData variable ({}) differs from the registry's ProgramData ({}); give --data \
             DIR (design part 3.5)",
            Path::new(&variable).display(),
            registry.display()
        )),
        _ => Ok(data),
    }
}

/// Whether `a` and `b` name the same folder, compared part by part and case-insensitively, as Windows compares names,
/// so a trailing separator or a forward slash makes no difference.
fn same_folder(a: &Path, b: &Path) -> bool {
    let parts = |path: &Path| -> Vec<String> {
        path.components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).collect()
    };
    parts(a) == parts(b)
}

/// A start failure's text (Ruling T3-23-d).
fn could_not_start(error: &dyn Display) -> String {
    format!("lazymkv-engine: the engine could not start: {error}")
}

/// The console's stop handler (design part 3.8; Ruling W19): a forced shutdown through the handle in `slot` once
/// `start` has returned; before that, `STOPPED_STARTING` on the process's standard error and exit 1 at once, the Job
/// Objects ending the MakeMKV check's listing. Ctrl+C and Ctrl+Break let the forced shutdown run to its end; after the
/// window's close Windows ends the process 5 s later, so a forced shutdown that cancelled a tool step, whose S56 pause
/// is 10 s, is cut off, and the next start resumes what it left, as after a logoff (design part 3.8; W19 amended at
/// review round 1 of pull request 3, V4 and V8).
fn console_handler(slot: Arc<Mutex<Option<ShutdownHandle>>>) -> Box<dyn Fn() + Send + Sync> {
    Box::new(move || {
        let handle = lock(&slot).clone();
        match handle {
            Some(handle) => handle.shutdown(true),
            None => {
                let _ = writeln!(io::stderr(), "{STOPPED_STARTING}");
                std::process::exit(1);
            }
        }
    })
}

/// The handle's slot, taken through a poisoned state.
fn lock(slot: &Mutex<Option<ShutdownHandle>>) -> MutexGuard<'_, Option<ShutdownHandle>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The start-up text of a mutex refusal (design part 3.3; Rulings W4, W5): `EngineRunning` is `ENGINE_RUNNING`;
/// `Squatter` is `lazymkv-engine: <mutex> is held by <account>, which is not an engine (design part 3.3)`; `Os` is
/// `lazymkv-engine: <mutex> could not be taken: <error>`. Def: T3-23. Use: T3-23 (`run_with` step 3).
pub(crate) fn mutex_refusal_text(mutex: &str, refusal: &MutexRefusal) -> String {
    match refusal {
        MutexRefusal::EngineRunning => ENGINE_RUNNING.to_string(),
        MutexRefusal::Squatter { account } => {
            format!("lazymkv-engine: {mutex} is held by {account}, which is not an engine (design part 3.3)")
        }
        MutexRefusal::Os(error) => format!("lazymkv-engine: {mutex} could not be taken: {error}"),
    }
}

/// Where a release's files stand, from the path of the running executable (`binary_paths`); none is looked for.
/// Def: menu runtime step 3, Task 9.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BinaryPaths {
    /// The `resources` folder beside the executable's folder.
    pub resources: PathBuf,
    /// `lazymkvctl` beside the executable, as the four programs after it.
    pub ctl: PathBuf,
    /// `lazymkv-ocr`.
    pub ocr: PathBuf,
    /// `lazymkv-menu-run`.
    pub menu_run: PathBuf,
    /// `lazymkv-menu`.
    pub menu: PathBuf,
    /// The launcher, `LAUNCHER_NAME`.
    pub menu_launch: PathBuf,
    /// The runtime file in the folder `menu-runtime` beside the executable's folder (MR3-R1).
    pub menu_runtime: PathBuf,
    /// The desktop app, `APP_PROGRAM`, beside the executable. Def: the desktop app's engine part, task 5.
    pub app: PathBuf,
}

/// The release's files around the running executable `exe` (design parts 9.5, 10.7, 11.5; Ruling W26; SC-1; MR3-R4):
/// each program in the executable's own folder with `EXE_SUFFIX`, and `resources` and `menu-runtime` as
/// `<exe folder>\..\<name>`. Def: T3-23, T5-15, the engine step's task 7. Use: T3-23, T5-15.
pub(crate) fn binary_paths(exe: &Path) -> BinaryPaths {
    let folder = exe.parent().unwrap_or(Path::new(""));
    let sibling = |name: &str| folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    BinaryPaths {
        resources: folder.join("..").join("resources"),
        ctl: sibling("lazymkvctl"),
        ocr: sibling("lazymkv-ocr"),
        menu_run: sibling("lazymkv-menu-run"),
        menu: sibling("lazymkv-menu"),
        menu_launch: sibling(LAUNCHER_NAME),
        menu_runtime: folder.join("..").join("menu-runtime").join("runtime.json"),
        app: folder.join(APP_PROGRAM),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Receiver};
    use std::thread;
    use std::time::{Duration, Instant};

    use lazymkv_clients::OfflineTransport;
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::{FakeApp, FakeHost, MemorySecrets, RecordingEjector, ScriptedDrives};
    use lazymkv_platform::security::test_name;
    use lazymkv_platform::win::MutexRefusal;
    use lazymkv_platform::{read_start_refused, DriveEvent, GuardedChild, Spawn, TEMP_SUFFIX};

    use super::*;
    use crate::testkit::{ci_factor, MemorySink};

    #[test]
    fn each_mutex_refusal_has_its_start_up_text() {
        assert_eq!(mutex_refusal_text(r"Global\x", &MutexRefusal::EngineRunning), ENGINE_RUNNING);
        let squatter = MutexRefusal::Squatter { account: r"HOST\account".to_string() };
        assert_eq!(mutex_refusal_text(r"Global\x", &squatter),
                   r"lazymkv-engine: Global\x is held by HOST\account, which is not an engine (design part 3.3)");
        let error = io::Error::from_raw_os_error(5);
        let expected = format!(r"lazymkv-engine: Global\x could not be taken: {error}");
        assert_eq!(mutex_refusal_text(r"Global\x", &MutexRefusal::Os(error)), expected);
    }

    #[test]
    fn a_program_data_variable_is_the_registrys_folder_whatever_its_case_or_separators() {
        let registry = Path::new(r"C:\ProgramData");
        for same in [r"C:\ProgramData", r"c:\programdata", r"C:\PROGRAMDATA\", "C:/ProgramData"] {
            assert!(same_folder(Path::new(same), registry), "{same}");
        }
        for other in [r"D:\ProgramData", r"C:\ProgramData\lazymkv", r"C:\Data\ProgramData", r"C:\", "ProgramData", ""] {
            assert!(!same_folder(Path::new(other), registry), "{other}");
        }
    }

    /// The process the next test starts: this test binary running only this test. It starts the engine with a usage
    /// error, which ends the start before the mutex and the pipe, then writes the exit code and the two variables of
    /// the Windows folder. Without LAZYMKV_TEST_HELPER it returns at once.
    #[test]
    #[ignore]
    fn starting_child() {
        if std::env::var_os("LAZYMKV_TEST_HELPER").is_none() {
            return;
        }
        let code = run_with(&["extra".to_string()], &mut io::sink(), NativeOptions::production());
        println!("\nexit {code}");
        for name in ["SystemRoot", "windir"] {
            println!("{name} {}", std::env::var(name).unwrap_or_default());
        }
    }

    /// Design part 3.5: whatever the engine's environment says, the Windows folder is Windows' own, before the engine
    /// so much as reads its arguments. That the folder is the right one is `win::job`'s test in lazymkv-platform: other
    /// tests of this binary call `run_with` too, so this process's own `SystemRoot` may already come from it.
    #[test]
    fn a_start_first_takes_the_windows_folder_from_windows() {
        const FOREIGN: &str = r"C:\lazymkv-not-windows";
        let windows = std::env::var("SystemRoot").expect("Windows sets SystemRoot");
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "native::tests::starting_child", "--ignored", "--nocapture"])
            .env("LAZYMKV_TEST_HELPER", "start")
            .envs([("SystemRoot", FOREIGN), ("windir", FOREIGN)])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{text}\n{}", String::from_utf8_lossy(&output.stderr));
        assert!(text.lines().any(|line| line == "exit 2"), "{text}");
        for name in ["SystemRoot ", "windir "] {
            let value = text.lines().find_map(|line| line.strip_prefix(name));
            assert!(value.is_some_and(|value| value.eq_ignore_ascii_case(&windows)), "{name}: {value:?}");
        }
    }

    #[test]
    fn production_options_leave_http_and_notify_to_the_binary() {
        let options = NativeOptions::production();
        assert!(options.http.is_none() && options.notify.is_none());
        assert_eq!(options.cleanup_minutes, Some(CLEANUP_MINUTES));
        assert_eq!(CLEANUP_MINUTES, 60);
    }

    /// It only looks for the file and starts nothing.
    #[test]
    fn only_a_background_engine_starts_an_app_and_only_one_that_is_there() {
        let scratch = Scratch::new("native-app");
        let program = scratch.0.join(APP_PROGRAM);
        let host = || Arc::new(FakeHost::new("2026-12-28", 0));
        let beside = |no_window| desktop_app(no_window, None, Some(program.clone()), host()).map(|app| app.is_some());
        assert_eq!(beside(true), Err("the desktop app is not beside the engine"));
        assert_eq!(beside(false), Ok(false), "an engine in a window says nothing of the app");
        fs::write(&program, "").unwrap();
        assert_eq!(beside(true), Ok(true));
        assert_eq!(beside(false), Ok(false));
        let unknown = desktop_app(true, None, None, host());
        assert_eq!(unknown.err(), Some("the desktop app is not beside the engine"));
        let fake = || Some(Arc::new(FakeApp::new()) as Arc<dyn AppProgram>);
        assert!(desktop_app(true, fake(), None, host()).unwrap().is_some(), "a test's own needs no file");
        assert!(desktop_app(false, fake(), None, host()).unwrap().is_none());
    }

    /// No engine of these tests starts a program, so none meets a MakeMKV that is installed here.
    struct NoProcesses;

    impl ProcessGuard for NoProcesses {
        fn spawn(&self, _: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
            Err(io::Error::new(io::ErrorKind::Unsupported, "no processes in this test"))
        }
    }

    /// A drive watcher whose thread waits for the flag and then panics, so the engine runs and does not stop cleanly.
    struct PanickingDrives(Arc<AtomicBool>);

    impl DriveWatcher for PanickingDrives {
        fn next(&mut self, _: Duration) -> Option<DriveEvent> {
            while !self.0.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(5));
            }
            panic!("the drive watcher of a test panics")
        }

        fn present(&self) -> Vec<(String, PathBuf)> {
            Vec::new()
        }
    }

    /// A test's own mutex and pipe, and test parts for every service.
    fn test_options(tag: &str) -> NativeOptions {
        let name = test_name(tag);
        NativeOptions {
            mutex: format!(r"Global\{name}"),
            pipe: format!(r"\\.\pipe\{name}"),
            drives: Some(Box::new(ScriptedDrives::new().0)),
            ejector: Some(Arc::new(RecordingEjector::new())),
            processes: Some(Arc::new(NoProcesses)),
            secrets: Some(Arc::new(MemorySecrets::new())),
            http: Some(Arc::new(OfflineTransport)),
            notify: Some(Box::new(MemorySink::new().0)),
            console: Some(Box::new(io::sink())),
            console_stop: Some(Box::new(|_| Ok(()))),
            cleanup_minutes: None,
            ..NativeOptions::production()
        }
    }

    /// `data` made and protected as an engine makes it, holding the reason an earlier start left.
    fn with_old_reason(data: &Path) -> PathBuf {
        protect_data_folder(data, &own_token().unwrap().user_sid).unwrap();
        let file = data.join(START_REFUSED_FILE);
        fs::write(&file, r#"{"time":1,"version":"0.0.0","message":"an earlier refusal"}"#).unwrap();
        file
    }

    fn cap() -> Duration {
        Duration::from_secs(30) * ci_factor()
    }

    /// `run_with(["--data", data])` on a thread; the receiver gets its exit code and standard error.
    fn running(data: &Path, options: NativeOptions) -> Receiver<(i32, String)> {
        running_with(vec!["--data".to_string(), data.display().to_string()], options)
    }

    fn running_with(args: Vec<String>, options: NativeOptions) -> Receiver<(i32, String)> {
        let (send, got) = channel();
        thread::spawn(move || {
            let mut err = Vec::new();
            let code = run_with(&args, &mut err, options);
            let _ = send.send((code, String::from_utf8(err).unwrap()));
        });
        got
    }

    fn ended(run: Receiver<(i32, String)>) -> (i32, String) {
        run.recv_timeout(cap()).unwrap_or_else(|_| panic!("run_with did not return within {:?}", cap()))
    }

    /// An engine over `data`, which holds an earlier start's reason, asked to stop by the console once that file is
    /// gone. `ended` gives what `run_with` then returns.
    fn started_and_asked_to_stop(data: &Path, mut options: NativeOptions) -> Receiver<(i32, String)> {
        let file = with_old_reason(data);
        let (send, handlers) = channel();
        options.console_stop = Some(Box::new(move |handler| {
            let _ = send.send(handler);
            Ok(())
        }));
        let run = running(data, options);
        let handler = handlers.recv_timeout(cap()).expect("the console handler");
        let deadline = Instant::now() + cap();
        // The file goes after `start` returned and the handle is in its slot, so from here the handler asks for a
        // shutdown. Called before that, it would end this process.
        while file.exists() {
            if let Ok(ended) = run.try_recv() {
                panic!("the engine did not start: {ended:?}");
            }
            assert!(Instant::now() < deadline, "a start left the old reason in place for {:?}", cap());
            thread::sleep(Duration::from_millis(20));
        }
        handler();
        run
    }

    /// Makes the folder `data` owned by the user of this process, which no engine uses.
    fn make_theirs(data: &Path) {
        fs::create_dir_all(data).unwrap();
        let sid = own_token().unwrap().user_sid;
        let set = Command::new("icacls").arg(data).args(["/setowner", &format!("*{sid}")]).output().unwrap();
        assert!(set.status.success(), "icacls /setowner: {}", String::from_utf8_lossy(&set.stdout));
    }

    /// Makes the folder `data` owned by Administrators, with a list that lets ordinary accounts write in it.
    fn make_changeable(data: &Path) {
        fs::create_dir_all(data).unwrap();
        for args in [["/setowner", "*S-1-5-32-544"], ["/grant", "*S-1-5-32-545:(W)"]] {
            let set = Command::new("icacls").arg(data).args(args).output().unwrap();
            assert!(set.status.success(), "icacls {}: {}", args[0], String::from_utf8_lossy(&set.stdout));
        }
    }

    fn unix_now() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
    }

    #[test]
    fn a_start_refused_after_the_folder_was_checked_leaves_its_reason() {
        let scratch = Scratch::new("native-refused");
        let data = scratch.0.join("data");
        let options = test_options("native-refused");
        let held = PipeServer::bind(&options.pipe).expect("another process's pipe");
        let before = unix_now();
        let (code, err) = ended(running(&data, options));
        drop(held);
        assert_eq!(code, 1, "{err}");
        let refused = read_start_refused(&data).expect("the reason");
        assert_eq!((refused.version.as_str(), format!("{}\n", refused.message)), (VERSION, err));
        assert!((before..=unix_now()).contains(&refused.time), "{}", refused.time);
        assert!(!data.join(format!("{START_REFUSED_FILE}{TEMP_SUFFIX}")).exists());
    }

    /// An error of `start` itself, before the engine has written a line (SP-R12).
    #[test]
    fn a_failed_backup_leaves_its_reason() {
        let scratch = Scratch::new("native-no-backup");
        let data = scratch.0.join("data");
        with_old_reason(&data);
        fs::write(data.join("settings.json"), "{}").unwrap();
        fs::write(data.join("backups"), "a file in the way").unwrap();
        let (code, err) = ended(running(&data, test_options("native-no-backup")));
        assert_eq!(code, 1, "{err}");
        assert!(err.contains("could not be backed up"), "{err}");
        let refused = read_start_refused(&data).expect("the reason");
        assert_eq!(format!("{}\n", refused.message), err);
        assert!(!data.join("engine.log").exists());
    }

    #[test]
    fn a_start_leaves_no_old_reason() {
        let scratch = Scratch::new("native-started");
        let data = scratch.0.join("data");
        let run = started_and_asked_to_stop(&data, test_options("native-started"));
        assert_eq!(ended(run), (0, String::new()));
        assert!(!data.join(START_REFUSED_FILE).exists());
    }

    #[test]
    fn a_second_engine_writes_no_reason() {
        let scratch = Scratch::new("native-second-reason");
        let data = scratch.0.join("data");
        // The first engine's folder, so that a write would succeed.
        protect_data_folder(&data, &own_token().unwrap().user_sid).unwrap();
        let options = test_options("native-second-reason");
        let first = EngineMutex::take(&options.mutex).expect("the first engine's mutex");
        let ended = ended(running(&data, options));
        drop(first);
        assert_eq!(ended, (1, format!("{ENGINE_RUNNING}\n")));
        assert!(!data.join(START_REFUSED_FILE).exists());
    }

    #[test]
    fn a_folder_that_others_can_change_gets_no_file() {
        let scratch = Scratch::new("native-unsafe");
        let make: [(&str, fn(&Path)); 2] = [("theirs", make_theirs), ("changeable", make_changeable)];
        for (name, make) in make {
            let data = scratch.0.join(name);
            make(&data);
            let (code, err) = ended(running(&data, test_options(&format!("native-unsafe-{name}"))));
            assert_eq!(code, 1, "{name}: {err}");
            assert!(err.contains("the engine will not use it"), "{name}: {err}");
            assert_eq!(fs::read_dir(&data).unwrap().count(), 0, "{name}: nothing was written");
        }
    }

    #[test]
    fn an_engine_that_ran_and_stopped_badly_leaves_no_reason() {
        let scratch = Scratch::new("native-bad-stop");
        let data = scratch.0.join("data");
        let fails = Arc::new(AtomicBool::new(false));
        let drives = PanickingDrives(Arc::clone(&fails));
        let options = NativeOptions { drives: Some(Box::new(drives)), ..test_options("native-bad-stop") };
        let run = started_and_asked_to_stop(&data, options);
        // Only now, so that the stop was asked for before the thread fails.
        fails.store(true, Ordering::SeqCst);
        let (code, err) = ended(run);
        assert_eq!(code, 1, "{err}");
        assert!(err.starts_with("lazymkv-engine: the engine did not stop cleanly: "), "{err}");
        assert!(!data.join(START_REFUSED_FILE).exists());
    }

    /// WR-R7: the code by which the watcher knows an end that nobody asked for.
    #[test]
    fn an_engine_that_ends_by_itself_gives_3() {
        let scratch = Scratch::new("native-by-itself");
        let data = scratch.0.join("data");
        let drives = PanickingDrives(Arc::new(AtomicBool::new(true)));
        let options = NativeOptions { drives: Some(Box::new(drives)), ..test_options("native-by-itself") };
        let (code, err) = ended(running(&data, options));
        assert_eq!(code, 3, "{err}");
        assert!(err.starts_with("lazymkv-engine: the engine did not stop cleanly: "), "{err}");
        assert!(!data.join(START_REFUSED_FILE).exists());
        let log = fs::read_to_string(data.join("engine.log")).unwrap();
        assert!(log.contains("the drives' thread failed, so the engine ends"), "{log}");
    }

    /// What the next test runs as a program of its own, since a watched engine changes its whole process. Without
    /// LAZYMKV_TEST_DATA it returns at once.
    #[test]
    #[ignore = "a_watched_engine_notes_where_a_part_failed starts it"]
    fn watched_child() {
        let Ok(data) = std::env::var("LAZYMKV_TEST_DATA") else {
            return;
        };
        let drives = PanickingDrives(Arc::new(AtomicBool::new(true)));
        let options = NativeOptions { drives: Some(Box::new(drives)), ..test_options("native-watched") };
        let (code, err) = ended(running_with(vec!["--data".to_string(), data, watcher::WATCHED.to_string()], options));
        println!("\nexit {code}\n{err}");
    }

    /// WR-R9.
    #[test]
    fn a_watched_engine_notes_where_a_part_failed() {
        let scratch = Scratch::new("native-watched");
        let data = scratch.0.join("data");
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "native::tests::watched_child", "--ignored", "--nocapture"])
            .env("LAZYMKV_TEST_DATA", &data)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{text}\n{}", String::from_utf8_lossy(&output.stderr));
        assert!(text.lines().any(|line| line == "exit 3"), "{text}");
        let log = fs::read_to_string(data.join("engine.log")).unwrap();
        assert!(log.contains(" a part of lazymkv failed at native.rs:"), "{log}");
        assert!(!log.contains("could not be turned off"), "{log}");
    }

    #[test]
    fn a_watcher_that_gave_up_leaves_the_reason() {
        let scratch = Scratch::new("native-given-up");
        let sid = own_token().unwrap().user_sid;
        let data = scratch.0.join("data");
        leave_given_up(&data, &sid);
        assert_eq!(read_start_refused(&data).expect("the reason").message, GIVEN_UP);
        let make: [(&str, fn(&Path)); 2] = [("theirs", make_theirs), ("changeable", make_changeable)];
        for (name, make) in make {
            let unsafe_one = scratch.0.join(name);
            make(&unsafe_one);
            leave_given_up(&unsafe_one, &sid);
            assert_eq!(fs::read_dir(&unsafe_one).unwrap().count(), 0, "{name}: nothing was written");
        }
    }

    #[test]
    fn binary_paths_gives_the_siblings_and_the_two_folders() {
        let expected = BinaryPaths {
            resources: PathBuf::from(r"C:\lazymkv\bin\..\resources"),
            ctl: PathBuf::from(r"C:\lazymkv\bin\lazymkvctl.exe"),
            ocr: PathBuf::from(r"C:\lazymkv\bin\lazymkv-ocr.exe"),
            menu_run: PathBuf::from(r"C:\lazymkv\bin\lazymkv-menu-run.exe"),
            menu: PathBuf::from(r"C:\lazymkv\bin\lazymkv-menu.exe"),
            menu_launch: PathBuf::from(r"C:\lazymkv\bin\lazymkv-menu-launch.exe"),
            menu_runtime: PathBuf::from(r"C:\lazymkv\bin\..\menu-runtime\runtime.json"),
            app: PathBuf::from(r"C:\lazymkv\bin\lazymkv.exe"),
        };
        assert_eq!(binary_paths(Path::new(r"C:\lazymkv\bin\lazymkv-engine.exe")), expected);
    }
}
