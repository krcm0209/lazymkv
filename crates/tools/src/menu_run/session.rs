//! One session (agent mode step 4, pull request 2, Task 4): one key script played through the runtime's launcher on
//! one disc tree, and what the session left read back. The session folder is where the contained program may write
//! (FR-14), so once the launcher has started everything in it is untrusted: it is looked at without following a
//! link, read only through `read_plain`, and nothing is made or read outside the runtime's root. Paths given to the
//! launcher are the root as the runtime file spells it, joined with the platform's separator; nothing is
//! canonicalized. No refusal holds a path of the machine or the content of a file.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use lazymkv_platform::{read_plain, ProcessGuard, Spawn, PLAIN_MORE_THAN_ONE_LINK, PLAIN_TOO_LARGE};

use super::launch::{last_line, launch, Cause, Launched};
use super::ppm::convert_pictures;
use super::runtime::{check_files, ResultForm, Runtime};
use super::{plain_name, Profile, DISCS_DIR, GRACE_SECONDS, SESSIONS_DIR};
use crate::menu_build::{LOG_MAX_BYTES, SCRIPT_MAX_BYTES};

/// The most seconds a session may be given.
const MAXSEC_MAX: u32 = 3600;
/// The exit with which the driver says it could not prepare Java (ST-16).
const JAVA_NOT_STARTED: i32 = 66;
/// The exit given to a process the tool ended, in the `exit-code` form.
const KILLED_EXIT: i32 = -9;
/// The lock file of a runtime's sessions, in `ROOT/run`.
const LOCK_NAME: &str = "session.lock";
/// The session's copy of the script (FR-9).
const SCRIPT_NAME: &str = "script.txt";
/// The driver's log in the session folder.
const LOG_NAME: &str = "log.txt";
/// Where the launcher's kept output is written in the `exit-code` form.
const STDOUT_NAME: &str = "stdout.txt";
/// The driver's persistent storage in the session folder.
const STATE_NAME: &str = "state";
/// The skipped entry's reason of a session folder that is no longer a real folder (`SessionEnd::replaced`).
pub const FOLDER_REPLACED: &str = "session folder replaced";
/// The refusal of a disc tree, or a `ROOT/disc`, that is not a real folder; `menu bind` refuses with it too (FW-7).
pub const DISC_NOT_A_FOLDER: &str = "the disc is not a folder of the runtime";

/// Whether a session's pictures are converted and kept, or removed unconverted (ST-11: a replay keeps none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictures {
    /// Each picture becomes a PNG in full and in half size.
    Keep,
    /// Every `.ppm` of the session folder, whatever its name, is removed without being converted (ST-11).
    Drop,
}

/// One session to play (ST-7): the disc tree `ROOT/disc/DISC`, the session folder `ROOT/run/JOB[/FOLDER]/SESSION`
/// as names joined by `/`, the script's bytes (copied byte for byte, FR-9), the player's profile (ST-10), the
/// seconds the driver gets (1 to 3,600) and what becomes of the pictures.
#[derive(Clone, Copy, Debug)]
pub struct SessionRequest<'a> {
    /// The disc tree's plain name.
    pub disc: &'a str,
    /// Two or three plain names joined by `/`: the job, an optional folder and the session.
    pub session: &'a str,
    /// The script, at most `SCRIPT_MAX_BYTES`.
    pub script: &'a [u8],
    /// The player's profile.
    pub profile: &'a Profile,
    /// The driver's `-maxsec`.
    pub maxsec: u32,
    /// Whether the pictures are kept.
    pub pictures: Pictures,
}

/// What a session left (ST-16 for `ran`).
#[derive(Clone, Debug, PartialEq)]
pub struct SessionEnd {
    /// Whether the session counts as run (ST-16).
    pub ran: bool,
    /// The result code: the last line's `rc`, or the launcher's exit (-9 when the tool ended it in the `exit-code`
    /// form, -1 when there is none).
    pub exit: i32,
    /// Why the launcher ended.
    pub cause: Cause,
    /// The processes left behind: the last line's `left`; at least 1 when an output stream outlived the launcher
    /// (a process it started holds it). A replay with a process left is never applied (FR-14).
    pub left: u32,
    /// The seconds from the start of the launcher to its reaping.
    pub seconds: f64,
    /// The session folder, under the root as spelled.
    pub folder: PathBuf,
    /// The driver's log, at most `LOG_MAX_BYTES`; empty when there is none or it could not be read.
    pub log: Vec<u8>,
    /// The stems of the pictures converted; empty with `Pictures::Drop` (ST-11).
    pub pictures: Vec<String>,
    /// Every entry left as it was, with a fixed reason.
    pub skipped: Vec<(String, &'static str)>,
    /// True when the session folder was no longer a real folder after the launch (a link or nothing stood there):
    /// nothing was read back. A replay ends on it (C-M1); a folder that could not be listed is not this.
    pub replaced: bool,
}

/// Why a session was not played. Nothing was made, except with `NotStarted`, after which the session folder is
/// removed again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionRefused {
    /// A name, a time, a script or a folder of the request is refused; fixed words.
    Name(&'static str),
    /// The session folder exists already.
    Exists,
    /// A file of the runtime differs from its hash; its relative name (ST-6).
    RuntimeChanged(String),
    /// The session folder, its script or the launcher could not be made or started; fixed words, or an
    /// `io::ErrorKind`'s words.
    NotStarted(String),
}

/// Plays one session with the grace of `GRACE_SECONDS`; see `run_session_with_grace`.
pub fn run_session(
    rt: &Runtime,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    req: &SessionRequest,
) -> Result<SessionEnd, SessionRefused> {
    run_session_with_grace(rt, guard, cancel, req, Duration::from_secs(u64::from(GRACE_SECONDS)))
}

/// Plays one session through the runtime's launcher, in this order: the names are checked; the folders (the disc
/// tree must be a real folder, no existing part of the session's path below `ROOT/run` may be a link or lie in
/// another session, and the session folder must not exist); `ROOT/run/session.lock` is taken for the whole launch,
/// so the sessions of one root never overlap while the launcher runs (a process it left can outlive the lock; A-M4);
/// the folders are looked at again and the runtime's files are checked against their hashes (A-M3); the session
/// folder is made with `script.txt` as a byte copy (FR-9); the launcher runs at normal priority (ST-14) in the root,
/// on Unix with no variable but `PATH=/usr/bin:/bin` (FW-2; on Windows the guard's own rule), with `--time-cap` of
/// `maxsec` plus `grace` (whole seconds, rounded up) for a last-line launcher, and is ended after `maxsec + grace`
/// (`exit-code`) or `maxsec + 2 grace` (`last-line`), or at once when `cancel` says so. Then the end is read and the
/// folder, if it is still a real folder, read back (ST-11 for the pictures, ST-16 for `ran`); one that is not is
/// `replaced`. The tests shorten `grace`; everything else calls `run_session`.
#[doc(hidden)]
pub fn run_session_with_grace(
    rt: &Runtime,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    req: &SessionRequest,
    grace: Duration,
) -> Result<SessionEnd, SessionRefused> {
    // 1. The names.
    let parts = check_names(req)?;
    // 2. The folders.
    let disc_dir = rt.root.join(DISCS_DIR).join(req.disc);
    let folder = parts.iter().fold(rt.root.join(SESSIONS_DIR), |path, part| path.join(part));
    check_folders(rt, &disc_dir, &parts)?;
    // 3. The lock, held until the launch has ended.
    let lock = take_lock(&rt.root.join(SESSIONS_DIR))?;
    // 4. The folder, looked at again (one that appeared meanwhile is found), and the runtime, checked after the wait
    // for the lock so that the check and the start are close together (A-M3). A refusal here drops the lock and has
    // made no session folder.
    check_folders(rt, &disc_dir, &parts)?;
    check_files(rt).map_err(SessionRefused::RuntimeChanged)?;
    // 5. The session folder.
    make_session(&rt.root.join(SESSIONS_DIR), &parts, req.script)?;
    // 6. The launch, with nothing of this process's environment on Unix (FW-2).
    let spawn = Spawn {
        program: rt.path_of(&rt.launcher),
        args: launcher_args(rt, req, &disc_dir, &folder, grace),
        env: Vec::new(),
        below_normal: false,
        cwd: Some(rt.root.clone()),
        memory_limit: None,
        bare_env: true,
    };
    let maxsec = Duration::from_secs(u64::from(req.maxsec));
    let cap = match rt.result {
        ResultForm::ExitCode => maxsec + grace,
        ResultForm::LastLine => maxsec + grace * 2,
    };
    let launched = match launch(guard, &spawn, cap, cancel) {
        Ok(launched) => launched,
        Err(error) => {
            let _ = fs::remove_dir_all(&folder);
            return Err(SessionRefused::NotStarted(format!("the launcher cannot be started: {}", error.kind())));
        }
    };
    drop(lock);
    // 7. The end.
    let (exit, cause, left) = end_of(rt.result, &launched);
    // 9. What is read back, and 8. whether it ran.
    let mut end = SessionEnd {
        ran: false,
        exit,
        cause,
        left,
        seconds: launched.seconds,
        folder,
        log: Vec::new(),
        pictures: Vec::new(),
        skipped: Vec::new(),
        replaced: false,
    };
    if !real_folder(&end.folder) {
        end.ran = rt.result == ResultForm::LastLine && ran_by_line(cause, exit);
        end.replaced = true;
        end.skipped.push((".".to_string(), FOLDER_REPLACED));
        return Ok(end);
    }
    if rt.result == ResultForm::ExitCode {
        keep_output(&end.folder, &launched);
    }
    end.ran = match rt.result {
        ResultForm::LastLine => ran_by_line(cause, exit),
        ResultForm::ExitCode => fs::symlink_metadata(end.folder.join(LOG_NAME)).is_ok(),
    };
    match read_plain(&end.folder.join(LOG_NAME), LOG_MAX_BYTES) {
        Ok(log) => end.log = log,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => end.skipped.push((LOG_NAME.to_string(), read_reason(&error))),
    }
    let (done, skipped) = convert_pictures(&end.folder, req.pictures == Pictures::Keep);
    if req.pictures == Pictures::Keep {
        end.pictures = done;
    }
    end.skipped.extend(skipped);
    Ok(end)
}

/// Rule 1: the disc is one plain name, the session two or three, the time 1 to 3,600 seconds and the script at most
/// `SCRIPT_MAX_BYTES` (ST-7). Gives the session's names.
fn check_names<'a>(req: &SessionRequest<'a>) -> Result<Vec<&'a str>, SessionRefused> {
    if !plain_name(req.disc) {
        return Err(SessionRefused::Name("the disc is not a plain name"));
    }
    let parts: Vec<&str> = req.session.split('/').collect();
    if !(2..=3).contains(&parts.len()) || !parts.iter().all(|part| plain_name(part)) {
        return Err(SessionRefused::Name("the session is not two or three plain names"));
    }
    if !(1..=MAXSEC_MAX).contains(&req.maxsec) {
        return Err(SessionRefused::Name("the session's time is not 1 to 3,600 seconds"));
    }
    if req.script.len() as u64 > SCRIPT_MAX_BYTES {
        return Err(SessionRefused::Name("the script is too large"));
    }
    Ok(parts)
}

/// True when `path` is a folder and not a link to one.
fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// True when anything at all, even a broken link, is at `path`.
fn present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Rule 2 (ST-7): `ROOT/disc` and the disc tree are real folders; going down from `ROOT/run`, no existing part of
/// the session's path is a link or anything but a folder, no folder above the session holds `log.txt` or
/// `script.txt` (a session inside a session), and the session folder does not exist (`Exists`).
fn check_folders(rt: &Runtime, disc_dir: &Path, parts: &[&str]) -> Result<(), SessionRefused> {
    if !real_folder(&rt.root.join(DISCS_DIR)) || !real_folder(disc_dir) {
        return Err(SessionRefused::Name(DISC_NOT_A_FOLDER));
    }
    let mut path = rt.root.join(SESSIONS_DIR);
    for depth in 0..=parts.len() {
        if depth > 0 {
            path.push(parts[depth - 1]);
        }
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            // Nothing below a missing part can exist.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(_) => return Err(SessionRefused::Name("a part of the session's path cannot be looked at")),
        };
        if meta.file_type().is_symlink() {
            return Err(SessionRefused::Name("the session's path goes through a link"));
        }
        if depth == parts.len() {
            return Err(SessionRefused::Exists);
        }
        if !meta.is_dir() {
            return Err(SessionRefused::Name("a part of the session's path is not a folder"));
        }
        if present(&path.join(LOG_NAME)) || present(&path.join(SCRIPT_NAME)) {
            return Err(SessionRefused::Name("the session is inside another session"));
        }
    }
    Ok(())
}

/// The words of a failure to make or start something: the error's kind only, never a path.
fn not_started(what: &str, error: &io::Error) -> SessionRefused {
    SessionRefused::NotStarted(format!("{what}: {}", error.kind()))
}

/// Rule 3: `ROOT/run` (made when missing; the root itself must exist) and its lock file, locked with the standard
/// library's file lock; waits while another session of the same root holds it. The lock ends when the file is
/// dropped, so the sessions of one root never overlap while the launcher runs; on Unix a process the launcher started
/// may live on after the lock is dropped (A-M4).
fn take_lock(run: &Path) -> Result<File, SessionRefused> {
    match fs::create_dir(run) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            return Err(not_started("the sessions folder cannot be made", &error));
        }
        _ => {}
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(run.join(LOCK_NAME))
        .map_err(|error| not_started("the session lock cannot be opened", &error))?;
    file.lock().map_err(|error| not_started("the session lock cannot be taken", &error))?;
    Ok(file)
}

/// Rule 5: the session's parents and the session folder are made, and `script.txt` is written new with the script's
/// bytes (FR-9). A session folder that exists is `Exists`; any other failure removes the session folder and is
/// `NotStarted`.
fn make_session(run: &Path, parts: &[&str], script: &[u8]) -> Result<(), SessionRefused> {
    let (session, parents) = parts.split_last().expect("check_names gives two or three names");
    let mut path = run.to_path_buf();
    for part in parents {
        path.push(part);
        match fs::create_dir(&path) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                return Err(not_started("a folder of the session cannot be made", &error));
            }
            _ => {}
        }
    }
    path.push(session);
    match fs::create_dir(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Err(SessionRefused::Exists),
        Err(error) => return Err(not_started("the session folder cannot be made", &error)),
    }
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path.join(SCRIPT_NAME))
        .and_then(|mut file| file.write_all(script).and_then(|()| file.flush()));
    if let Err(error) = written {
        let _ = fs::remove_dir_all(&path);
        return Err(not_started("the script cannot be written", &error));
    }
    Ok(())
}

/// Rule 6: `[--time-cap T] OPTIONS DISC_DIR SESSION_DIR DRIVER DISC_DIR SESSION_DIR SESSION_DIR/script.txt -maxsec M
/// -persist SESSION_DIR/state` and the profile's five options (ST-10). `T` is `maxsec` plus `grace` in whole seconds
/// rounded up, passed only to a last-line launcher. The runtime file's root is UTF-8, as JSON is, so the paths are
/// written whole.
fn launcher_args(rt: &Runtime, req: &SessionRequest, disc_dir: &Path, folder: &Path, grace: Duration) -> Vec<String> {
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let mut args = Vec::new();
    if rt.result == ResultForm::LastLine {
        let grace_seconds = grace.as_secs() + u64::from(grace.subsec_nanos() > 0);
        args.push("--time-cap".to_string());
        args.push((u64::from(req.maxsec) + grace_seconds).to_string());
    }
    args.extend(rt.launcher_options.iter().cloned());
    let (disc, session) = (text(disc_dir), text(folder));
    args.extend([disc.clone(), session.clone(), text(&rt.path_of(&rt.driver)), disc, session]);
    args.push(text(&folder.join(SCRIPT_NAME)));
    args.extend(["-maxsec".to_string(), req.maxsec.to_string(), "-persist".to_string()]);
    args.push(text(&folder.join(STATE_NAME)));
    args.extend(req.profile.driver_options());
    args
}

/// Rule 7: the exit, the cause and the processes left. With `last-line` they come from the last line; without one the
/// cause is `Killed` when the tool ended the launcher and `Setup` otherwise, and the exit is the launcher's own or -1.
/// With `exit-code` the exit is the process's (-9 and `Killed` when the tool ended it) and the cause `Exit`. An output
/// stream that outlived the launcher counts as at least one process left.
fn end_of(form: ResultForm, launched: &Launched) -> (i32, Cause, u32) {
    let open = u32::from(launched.streams_open);
    match form {
        ResultForm::LastLine => match last_line(&launched.stdout) {
            Some(line) => (line.rc, line.cause, line.left.max(open)),
            None => {
                let cause = if launched.killed { Cause::Killed } else { Cause::Setup };
                (launched.exit.unwrap_or(-1), cause, open)
            }
        },
        ResultForm::ExitCode if launched.killed => (KILLED_EXIT, Cause::Killed, open),
        ResultForm::ExitCode => (launched.exit.unwrap_or(-1), Cause::Exit, open),
    }
}

/// Rule 8 for a last-line launcher (ST-16): not run when the cause is `Refused`, `Folders` or `Setup`, or the exit 66.
fn ran_by_line(cause: Cause, exit: i32) -> bool {
    !matches!(cause, Cause::Refused | Cause::Folders | Cause::Setup) && exit != JAVA_NOT_STARTED
}

/// Rule 7 for an `exit-code` launcher: its kept standard output, then its kept standard error, written new as
/// `stdout.txt` when no such entry exists. A failure leaves the folder as it is.
fn keep_output(folder: &Path, launched: &Launched) {
    let path = folder.join(STDOUT_NAME);
    if present(&path) {
        return;
    }
    // `create_new` neither follows nor replaces anything at the path.
    if let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(&path) {
        let _ = file.write_all(&launched.stdout).and_then(|()| file.write_all(&launched.stderr));
    }
}

/// The fixed reason for a refused read of the log.
fn read_reason(error: &io::Error) -> &'static str {
    if error.kind() != io::ErrorKind::InvalidInput {
        return "cannot read";
    }
    match error.to_string().as_str() {
        PLAIN_MORE_THAN_ONE_LINK => "more than one link",
        PLAIN_TOO_LARGE => "too large",
        _ => "not a plain file",
    }
}
