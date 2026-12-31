//! One session (agent mode step 4, pull request 2, Task 4): one key script played through the runtime's launcher on
//! one disc tree, and what the session left read back. The session folder is where the contained program may write
//! (FR-14), so once the launcher has started everything in it is untrusted: it is looked at without following a
//! link, read only through `read_plain`, and nothing is made or read outside the runtime's work folder and its
//! programs' folder (one folder, the root, in the first form). Paths given to the launcher are those two folders as the
//! runtime has them, joined with the platform's separator; nothing is canonicalized here. No refusal holds a path of
//! the machine or the content of a file.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lazymkv_platform::{read_plain, ProcessGuard, Spawn, PLAIN_MORE_THAN_ONE_LINK, PLAIN_TOO_LARGE};

use super::launch::{last_line, launch, Cause, LastLine, Launched, POLL};
use super::ppm::convert_pictures;
use super::rebuild::{
    clear_uncleaned, forget_uncleaned, kept_folder, note_uncleaned, rebuild_session, remove_session, session_parts,
    COPY_FAILED, HELD_LIMIT,
};
use super::runtime::{check_files, Layout, ResultForm, Runtime};
use super::{
    plain_name, Profile, BUSY_TRIES, DISCS_DIR, GRACE_SECONDS, OUTSIDE_SECONDS_V2, SESSIONS_DIR, SESSION_PATH_MAX,
};
use crate::menu_build::{LOG_MAX_BYTES, SCRIPT_MAX_BYTES};

/// The most seconds a session may be given.
const MAXSEC_MAX: u32 = 3600;
/// The exit with which the driver says it could not prepare Java (ST-16).
const JAVA_NOT_STARTED: i32 = 66;
/// The exit given to a process the tool ended, in the `exit-code` form.
const KILLED_EXIT: i32 = -9;
/// The lock file of a runtime's sessions, in the work folder's `run`.
const LOCK_NAME: &str = "session.lock";
/// The session's copy of the script (FR-9).
pub(super) const SCRIPT_NAME: &str = "script.txt";
/// The driver's log in the session folder.
pub(super) const LOG_NAME: &str = "log.txt";
/// Where the launcher's kept output is written in the `exit-code` form.
pub(super) const STDOUT_NAME: &str = "stdout.txt";
/// The driver's persistent storage in the session folder.
const STATE_NAME: &str = "state";
/// The skipped entry's reason of a session folder that is no longer a real folder (`SessionEnd::replaced`).
pub const FOLDER_REPLACED: &str = "session folder replaced";
/// The refusal of a disc tree, or a `WORK/disc`, that is not a real folder; `menu bind` refuses with it too (FW-7).
pub const DISC_NOT_A_FOLDER: &str = "the disc is not a folder of the runtime";

/// Whether a session's pictures are converted and kept, or removed unconverted (ST-11: a replay keeps none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pictures {
    /// Each picture becomes a PNG in full and in half size.
    Keep,
    /// Every `.ppm` of the session folder, whatever its name, is removed without being converted (ST-11).
    Drop,
}

/// One session to play (ST-7): the disc tree `WORK/disc/DISC`, the session folder `WORK/run/JOB[/FOLDER]/SESSION`
/// (WORK is the runtime's work folder) as names joined by `/`, the script's bytes (copied byte for byte, FR-9), the
/// player's profile (ST-10), the seconds the driver gets (1 to 3,600) and what becomes of the pictures.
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
    /// The session folder, under the work folder as the runtime has it; after a rebuild that failed the runner's own
    /// copy of its files under `WORK/kept`, when that was made.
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
    /// The launcher's whole last line; `None` when it printed none, and in the `exit-code` form.
    pub line: Option<LastLine>,
    /// True when the session still stands in the list `WORK/uncleaned.txt` (second form only): its folder could not be
    /// rebuilt, it left a process, or its line could not be taken out. The next session deletes its folder first.
    pub uncleaned: bool,
}

/// The times a session's launcher gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waits {
    /// Added to the session's seconds for the launcher's own time cap.
    pub grace: Duration,
    /// What the launcher gets outside that cap before it is ended.
    pub outside: Duration,
    /// The pause between two tries of a busy launcher.
    pub busy_pause: Duration,
    /// How long after the first launch a busy launcher may still be tried again.
    pub busy_limit: Duration,
    /// How long one clearing of `uncleaned.txt`, and one rebuild of the session folder, wait for a held file.
    pub held_limit: Duration,
}

impl Waits {
    /// The times for a session of `rt`: a grace of `GRACE_SECONDS`, the same again outside the cap for a last-line
    /// launcher of the first form and nothing for an `exit-code` one, `OUTSIDE_SECONDS_V2` in the second form, a second
    /// between two tries and as many seconds for all of them as there are tries (MR3-R14), and `HELD_LIMIT` for what
    /// the system holds.
    pub fn of(rt: &Runtime) -> Waits {
        let grace = Duration::from_secs(u64::from(GRACE_SECONDS));
        let outside = match (rt.layout, rt.result) {
            (Layout::V2, _) => Duration::from_secs(u64::from(OUTSIDE_SECONDS_V2)),
            (Layout::V1, ResultForm::LastLine) => grace,
            (Layout::V1, ResultForm::ExitCode) => Duration::ZERO,
        };
        let busy_pause = Duration::from_secs(1);
        Waits { grace, outside, busy_pause, busy_limit: busy_pause * BUSY_TRIES, held_limit: HELD_LIMIT }
    }
}

/// Why a session was not played. Nothing was made, except with `NotStarted` and `TestBuild`, after which the
/// session folder is removed again.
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
    /// The launcher is a test build, which leaves a part of the containment out: what it played does not count.
    TestBuild,
    /// The folder of an earlier session could not be removed.
    Unclean,
}

/// Plays one session with the times of `Waits::of`; see `run_session_with`.
pub fn run_session(
    rt: &Runtime,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    req: &SessionRequest,
) -> Result<SessionEnd, SessionRefused> {
    run_session_with(rt, guard, cancel, req, &Waits::of(rt))
}

/// `run_session` with another grace, which is also what a last-line launcher of the first form gets outside its cap.
/// Only tests, which shorten it, call this.
#[doc(hidden)]
pub fn run_session_with_grace(
    rt: &Runtime,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    req: &SessionRequest,
    grace: Duration,
) -> Result<SessionEnd, SessionRefused> {
    let mut waits = Waits { grace, ..Waits::of(rt) };
    if rt.layout == Layout::V1 && rt.result == ResultForm::LastLine {
        waits.outside = grace;
    }
    run_session_with(rt, guard, cancel, req, &waits)
}

/// Plays one session through the runtime's launcher, in this order: the names are checked, and in the second form the
/// paths (each must be plain text, and the session folder's at most `SESSION_PATH_MAX` characters); the folders (the
/// disc tree must be a real folder, no existing part of the session's path below `WORK/run` may be a link or lie in
/// another session, and the session folder must not exist); `WORK/run/session.lock` is taken for the whole launch, so
/// the sessions of one work folder never overlap while the launcher runs (a process it left can outlive the lock;
/// A-M4); the folders are looked at again and the runtime's files are checked against their hashes (A-M3); the session
/// folder is made with `script.txt` as a byte copy (FR-9); the launcher runs at normal priority (ST-14) in the work
/// folder, on Unix with no variable but `PATH=/usr/bin:/bin` (FW-2; on Windows the guard's own rule), with `--time-cap`
/// of `maxsec` plus the grace (whole seconds, rounded up) for a last-line launcher, and is ended after `maxsec`, the
/// grace and the time outside the cap, or at once when `cancel` says so. A launcher of the second form that answers
/// that it is busy is started again with the same session folder, `BUSY_TRIES` times in all and not past `busy_limit`
/// after the first start, and one whose line is a test build's is refused (MR3-R13, MR3-R14). Then the end is read and
/// the folder, if it is still a real folder, read back (ST-11 for the pictures, ST-16 for `ran`); one that is not is
/// `replaced`. In the second form the lock is held to the end: under it the folders of the sessions in
/// `WORK/uncleaned.txt` are deleted first (`Unclean` when one stays), the session is written there before its folder is
/// made, and after the read-back its folder is rebuilt and its line taken out (MR3-R15; `rebuild.rs`). The tests give
/// their own `waits`; everything else calls `run_session`.
pub fn run_session_with(
    rt: &Runtime,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    req: &SessionRequest,
    waits: &Waits,
) -> Result<SessionEnd, SessionRefused> {
    let v2 = rt.layout == Layout::V2;
    // 1. The names, and the paths of the second form.
    let parts = check_names(req)?;
    let disc_dir = rt.work.join(DISCS_DIR).join(req.disc);
    let folder = parts.iter().fold(rt.work.join(SESSIONS_DIR), |path, part| path.join(part));
    let args = match rt.layout {
        Layout::V1 => launcher_args(rt, req, &disc_dir, &folder, waits.grace),
        Layout::V2 => launcher_args_v2(rt, req, &disc_dir, &folder, waits.grace)
            .ok_or(SessionRefused::Name("a path of the runtime is not plain text"))?,
    };
    if v2 && folder.to_string_lossy().chars().count() > SESSION_PATH_MAX {
        return Err(SessionRefused::Name("the session's path is too long"));
    }
    // 2. The folders.
    check_folders(rt, &disc_dir, &parts)?;
    // 3. The lock, held until the launch has ended, and in the second form until the folder is rebuilt; there no
    // earlier session's folder may be left with what its program made.
    let lock = take_lock(&rt.work.join(SESSIONS_DIR))?;
    if v2 && !clear_uncleaned(&rt.work, waits.held_limit) {
        return Err(SessionRefused::Unclean);
    }
    // 4. The folder, looked at again (one that appeared meanwhile is found), and the runtime, checked after the wait
    // for the lock so that the check and the start are close together (A-M3). A refusal here drops the lock and has
    // made no session folder.
    check_folders(rt, &disc_dir, &parts)?;
    check_files(rt).map_err(SessionRefused::RuntimeChanged)?;
    // 5. The session folder, in the second form noted before it is made.
    if v2 && note_uncleaned(&rt.work, req.session).is_err() {
        return Err(SessionRefused::Name("the work folder could not be written"));
    }
    if let Err(refused) = make_session(&rt.work.join(SESSIONS_DIR), &parts, req.script) {
        // A folder that was there already is not this session's to delete.
        if v2 && (refused == SessionRefused::Exists || !present(&folder)) {
            let _ = forget_uncleaned(&rt.work, req.session);
        }
        return Err(refused);
    }
    // 6. The launch, with nothing of this process's environment on Unix (FW-2).
    let spawn = Spawn {
        program: rt.launcher.clone(),
        args,
        env: Vec::new(),
        below_normal: false,
        cwd: Some(rt.work.clone()),
        memory_limit: None,
        bare_env: true,
    };
    let maxsec = Duration::from_secs(u64::from(req.maxsec));
    let cap = maxsec + waits.grace + waits.outside;
    let first = Instant::now();
    let mut tries = 1;
    let (launched, line) = loop {
        let launched = match launch(guard, &spawn, cap, cancel) {
            Ok(launched) => launched,
            Err(error) => {
                drop_session(rt, req.session, &folder, waits.held_limit);
                return Err(SessionRefused::NotStarted(format!("the launcher cannot be started: {}", error.kind())));
            }
        };
        let line = match rt.result {
            ResultForm::LastLine => last_line(&launched.stdout),
            ResultForm::ExitCode => None,
        };
        // A busy launcher of the second form started nothing in the session folder, so the same one is used again.
        let busy = v2 && line.as_ref().is_some_and(LastLine::busy);
        // The next try would come past the limit: the wait for it would be for nothing.
        let late = first.elapsed() + waits.busy_pause >= waits.busy_limit;
        if !busy || tries >= BUSY_TRIES || late || !paused(waits.busy_pause, cancel) {
            break (launched, line);
        }
        tries += 1;
    };
    if v2 && line.as_ref().is_some_and(|line| line.left_out.is_some()) {
        drop_session(rt, req.session, &folder, waits.held_limit);
        return Err(SessionRefused::TestBuild);
    }
    // The first form lets go of the lock here, the second when this function returns.
    let _lock = v2.then_some(lock);
    // 7. The end.
    let (exit, cause, left) = end_of(rt.result, &launched, line.as_ref());
    let ran = match &line {
        Some(line) if v2 => ran_of(line),
        _ => ran_by_line(cause, exit),
    };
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
        line,
        uncleaned: false,
    };
    if !real_folder(&end.folder) {
        end.ran = rt.result == ResultForm::LastLine && ran;
        end.replaced = true;
        end.skipped.push((".".to_string(), FOLDER_REPLACED));
        if v2 {
            clean_up(&rt.work, req.session, waits.held_limit, &mut end);
        }
        return Ok(end);
    }
    if rt.result == ResultForm::ExitCode {
        keep_output(&end.folder, &launched);
    }
    end.ran = match rt.result {
        ResultForm::LastLine => ran,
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
    if v2 {
        clean_up(&rt.work, req.session, waits.held_limit, &mut end);
    }
    Ok(end)
}

/// Removes the folder of a session that is refused after it was made. In the second form its line is taken out too,
/// unless the folder could not be removed.
fn drop_session(rt: &Runtime, names: &str, folder: &Path, held_limit: Duration) {
    match rt.layout {
        Layout::V1 => drop(fs::remove_dir_all(folder)),
        Layout::V2 => {
            if remove_session(&rt.work, names, held_limit) {
                let _ = forget_uncleaned(&rt.work, names);
            }
        }
    }
}

/// The last step in the second form (MR3-R15): the session's folder is rebuilt and its line taken out of the list. One
/// that left a process is not rebuilt, since that process may still hold the folder. When the line stays, `uncleaned`
/// is set; after a rebuild that failed the end names the runner's copy, if there is one.
fn clean_up(work: &Path, names: &str, held_limit: Duration, end: &mut SessionEnd) {
    end.uncleaned = true;
    if end.left > 0 {
        return;
    }
    // The files `convert_pictures` wrote for each stem; with `Pictures::Drop` there is none.
    let pictures: Vec<String> =
        end.pictures.iter().flat_map(|stem| [format!("{stem}.png"), format!("{stem}_half.png")]).collect();
    let line = end.line.as_ref().map(|line| line.text.as_str());
    match rebuild_session(work, &end.folder, line, &pictures, held_limit) {
        Ok(()) => end.uncleaned = forget_uncleaned(work, names).is_err(),
        // There is no copy, and the session folder is as the launch left it.
        Err(COPY_FAILED) => {}
        Err(_) => end.folder = kept_folder(work, names),
    }
}

/// Rule 1: the disc is one plain name, the session two or three, the time 1 to 3,600 seconds and the script at most
/// `SCRIPT_MAX_BYTES` (ST-7). Gives the session's names.
fn check_names<'a>(req: &SessionRequest<'a>) -> Result<Vec<&'a str>, SessionRefused> {
    if !plain_name(req.disc) {
        return Err(SessionRefused::Name("the disc is not a plain name"));
    }
    let parts =
        session_parts(req.session).ok_or(SessionRefused::Name("the session is not two or three plain names"))?;
    if !(1..=MAXSEC_MAX).contains(&req.maxsec) {
        return Err(SessionRefused::Name("the session's time is not 1 to 3,600 seconds"));
    }
    if req.script.len() as u64 > SCRIPT_MAX_BYTES {
        return Err(SessionRefused::Name("the script is too large"));
    }
    Ok(parts)
}

/// True when `path` is a folder and not a link to one.
pub(super) fn real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// True when anything at all, even a broken link, is at `path`.
fn present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Rule 2 (ST-7): `WORK/disc` and the disc tree are real folders; going down from `WORK/run`, no existing part of
/// the session's path is a link or anything but a folder, no folder above the session holds `log.txt` or
/// `script.txt` (a session inside a session), and the session folder does not exist (`Exists`).
fn check_folders(rt: &Runtime, disc_dir: &Path, parts: &[&str]) -> Result<(), SessionRefused> {
    if !real_folder(&rt.work.join(DISCS_DIR)) || !real_folder(disc_dir) {
        return Err(SessionRefused::Name(DISC_NOT_A_FOLDER));
    }
    let mut path = rt.work.join(SESSIONS_DIR);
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

/// The held session lock; the lock ends when this is dropped. Closing the file would not do: on Unix a program that
/// another thread starts at that moment has a copy of it until its start is through, and the lock lives as long as the
/// last copy.
pub(crate) struct SessionLock(File);

impl Drop for SessionLock {
    fn drop(&mut self) {
        // A failure leaves the lock to the closing of the file.
        let _ = self.0.unlock();
    }
}

/// Rule 3: `WORK/run` (made when missing; the work folder itself must exist) and its lock file, locked with the
/// standard library's file lock; waits while another session of the same work folder holds it. The lock ends when what
/// this gives is dropped, so the sessions of one work folder never overlap while the launcher runs; on Unix a process
/// the launcher started may live on after the lock is dropped (A-M4).
pub(crate) fn take_lock(run: &Path) -> Result<SessionLock, SessionRefused> {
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
    Ok(SessionLock(file))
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

/// The pause before a busy launcher is tried again: true when `pause` has passed, false at once when `cancel` says so.
pub(super) fn paused(pause: Duration, cancel: &dyn Fn() -> bool) -> bool {
    let started = Instant::now();
    loop {
        if cancel() {
            return false;
        }
        let left = pause.saturating_sub(started.elapsed());
        if left.is_zero() {
            return true;
        }
        std::thread::sleep(left.min(POLL));
    }
}

/// The launcher's own time cap: `maxsec` plus `grace`, in whole seconds rounded up.
fn time_cap(maxsec: u32, grace: Duration) -> String {
    let grace_seconds = grace.as_secs() + u64::from(grace.subsec_nanos() > 0);
    (u64::from(maxsec) + grace_seconds).to_string()
}

/// Rule 6 in the first form: `[--time-cap T] OPTIONS DISC_DIR SESSION_DIR DRIVER DISC_DIR SESSION_DIR
/// SESSION_DIR/script.txt -maxsec M -persist SESSION_DIR/state` and the profile's five options (ST-10). `T`
/// (`time_cap`) is passed only to a last-line launcher. The first form's one root is UTF-8, as the JSON it comes from
/// is, so the paths are written whole.
fn launcher_args(rt: &Runtime, req: &SessionRequest, disc_dir: &Path, folder: &Path, grace: Duration) -> Vec<String> {
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let mut args = Vec::new();
    if rt.result == ResultForm::LastLine {
        args.push("--time-cap".to_string());
        args.push(time_cap(req.maxsec, grace));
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

/// Rule 6 in the second form (MR3-R12): `--time-cap T --programs P --work W --java-home J DISC_DIR SESSION_DIR
/// P/DRIVER DISC_DIR SESSION_DIR SESSION_DIR/script.txt -maxsec M -persist SESSION_DIR/state` and the profile's five
/// options. The folders come from the caller, not from JSON: `None` when a path is not valid Unicode, so that none is
/// changed on its way.
fn launcher_args_v2(
    rt: &Runtime,
    req: &SessionRequest,
    disc_dir: &Path,
    folder: &Path,
    grace: Duration,
) -> Option<Vec<String>> {
    let text = |path: &Path| path.to_str().map(str::to_string);
    let mut args = vec!["--time-cap".to_string(), time_cap(req.maxsec, grace)];
    args.extend(["--programs".to_string(), text(&rt.programs)?, "--work".to_string(), text(&rt.work)?]);
    // A runtime of the second form always has Java's home (`RuntimeFile::with`).
    args.extend(["--java-home".to_string(), text(rt.java_home.as_deref()?)?]);
    let (disc, session) = (text(disc_dir)?, text(folder)?);
    args.extend([disc.clone(), session.clone(), text(&rt.path_of(&rt.driver))?, disc, session]);
    args.push(text(&folder.join(SCRIPT_NAME))?);
    args.extend(["-maxsec".to_string(), req.maxsec.to_string(), "-persist".to_string()]);
    args.push(text(&folder.join(STATE_NAME))?);
    args.extend(req.profile.driver_options());
    Some(args)
}

/// Rule 7: the exit, the cause and the processes left. With `last-line` they come from the last line; without one the
/// cause is `Killed` when the tool ended the launcher and `Setup` otherwise, and the exit is the launcher's own or -1.
/// With `exit-code` the exit is the process's (-9 and `Killed` when the tool ended it) and the cause `Exit`. An output
/// stream that outlived the launcher counts as at least one process left.
fn end_of(form: ResultForm, launched: &Launched, line: Option<&LastLine>) -> (i32, Cause, u32) {
    let open = u32::from(launched.streams_open);
    match form {
        ResultForm::LastLine => match line {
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

/// Whether a line's session ran: never with `left_out=`. With `ran=1` the launcher failed only after the program had
/// ended, and `program_rc=` is the result it had before that; without `ran=1` a `program_rc=` is the program's own
/// code, kept under a `write` verdict. With either the session ran unless that number is 66, a Java that did not start
/// (MR3-R13). With neither it did not run for `refused`, `folders` or `setup`, nor for `rc=66`.
pub fn ran_of(line: &LastLine) -> bool {
    if line.left_out.is_some() {
        return false;
    }
    if line.ran || line.program_rc.is_some() {
        return line.program_rc != Some(JAVA_NOT_STARTED);
    }
    ran_by_line(line.cause, line.rc)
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

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::testsupport::Scratch;

    #[test]
    fn a_dropped_session_lock_is_free_while_a_copy_of_its_file_is_open() {
        let scratch = Scratch::new("session-lock-copy");
        let run = scratch.0.join("run");
        let lock = take_lock(&run).unwrap();
        let other = OpenOptions::new().write(true).open(run.join(LOCK_NAME)).unwrap();
        assert!(other.try_lock().is_err(), "the lock is held");
        let copy = lock.0.try_clone().unwrap();
        drop(lock);
        assert!(other.try_lock().is_ok(), "the lock lived on in the copy");
        drop(copy);
    }

    #[test]
    fn the_waits_of_a_runtime_are_its_layouts() {
        let of = |layout, result| {
            Waits::of(&Runtime {
                layout,
                programs: PathBuf::new(),
                work: PathBuf::new(),
                launcher: PathBuf::new(),
                java_home: None,
                result,
                launcher_options: Vec::new(),
                driver: String::new(),
                files: Default::default(),
                libbluray: None,
            })
        };
        let seconds = Duration::from_secs;
        let waits = |outside| Waits {
            grace: seconds(60),
            outside: seconds(outside),
            busy_pause: seconds(1),
            busy_limit: seconds(30),
            held_limit: seconds(5),
        };
        assert_eq!(of(Layout::V1, ResultForm::LastLine), waits(60));
        assert_eq!(of(Layout::V1, ResultForm::ExitCode), waits(0));
        assert_eq!(of(Layout::V2, ResultForm::LastLine), waits(180));
    }

    #[test]
    fn a_line_with_ran_1_ran_whatever_its_cause() {
        let ran = |rest: &str| ran_of(&last_line(format!("SBRUN rc={rest}").as_bytes()).unwrap());
        assert!(ran("70 cause=setup call=job_not_empty error=1 left=1 program_rc=0 ran=1"));
        assert!(ran("70 cause=setup call=job_not_empty error=1 left=1 program_rc=71 ran=1"));
        // Java never started, and then the launcher failed too.
        assert!(!ran("70 cause=setup call=job_not_empty error=1 left=1 program_rc=66 ran=1"));
        // `program_rc=` without `ran=1` is the program's own code, kept when the cause became `setup` after a write
        // verdict: the program ran, unless its code says that Java did not start.
        assert!(ran("70 cause=setup left=0 program_rc=0 tree=1 revoke=failed"));
        assert!(!ran("70 cause=setup left=0 program_rc=66 tree=1 revoke=failed"));
        assert!(!ran("70 cause=setup call=CreateProcessAsUserW error=267 left=0"));
        assert!(!ran("66 cause=exit left=0"));
        assert!(!ran("64 cause=refused reason=option") && !ran("65 cause=folders reason=space"));
        assert!(ran("0 cause=exit left=0") && ran("71 cause=time") && ran("72 cause=write") && ran("73 cause=memory"));
        assert!(!ran("0 cause=exit left=0 left_out=job"));
        assert!(!ran("70 cause=setup call=job_not_empty error=1 left=1 left_out=job program_rc=0 ran=1"));
    }
}
