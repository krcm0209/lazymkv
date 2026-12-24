//! One contained session, from the command line to the result line. The order is the containment's design, and the
//! code follows it step by step:
//!
//! 1. System libraries from Windows' folder only. The arguments' spelling (every folder and the program), where the
//!    disc tree and the session stand below the work folder, the environment and the command line. Nothing is made.
//! 2. The three folders opened and compared (MR2-R5, MR2-R6); the disc tree and the session reached from the work
//!    folder's handle, part by part; the program opened by its one name in the programs' folder and held, shared for
//!    reading only, until the end. A refusal here, or at any step before 4, makes nothing.
//! 3. The work folder's lock (`launch.lock`), then the user's (`lazymkv-menu-launch.lock` in the user's local
//!    application data folder: the container is one per user, whatever the work folder), each shared with nobody; busy
//!    is `call=busy error=32` for both. Held until the grants are taken away. The free space and the free
//!    commit against their floors (`reason=space`, `reason=memory`).
//! 4. The session folder when it is missing, then its folders, each made relative to its parent's handle.
//! 5. The sweep: every entry of the container is taken off everything under `WORK\disc` and `WORK\run`, whatever a
//!    killed launcher left. From here every way out takes the grants away. Then the two grants.
//! 6. `stdout.txt` made new in the session; the program's two handles on it may only append; its input is the null
//!    device.
//! 7. The job, the token, the window station (new, or the sign-in's when its name is taken; the line says which) and
//!    a new desktop in it; the process, suspended; the checks; the commit watcher; resume. A failure of any of them
//!    ends the process before it ran an instruction of its own.
//! 8. The loop, every 100 ms, in the trial's order: the commit floor's verdict; the job's written bytes; the free
//!    space; the session's size every 500 ms; the program's end; the time.
//! 9. The end, on every path, in this order: stop the watcher; end the job and the process and wait; read the peak;
//!    close the process, the job, the desktop and station, the token and the standard handles; take the grants away
//!    (a failure is always `rc=70 ... revoke=failed`); release the user's lock, its file deleted, then the work
//!    folder's, its file kept; close the folders; the line, last.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_BAD_PATHNAME, ERROR_INSUFFICIENT_BUFFER, ERROR_SHARING_VIOLATION,
};

use crate::args::{self, within, RunRequest};
use crate::env::{self, EnvRequest, COMMAND_LINE_LIMIT};
use crate::line::{Cause, Failure, Failures, Outcome, Reason, Stop, EXIT_FOLDERS, EXIT_MEMORY, EXIT_REFUSED};
use crate::line::{StationWord, EXIT_SETUP, EXIT_TIME, EXIT_WRITE};
use crate::win::acl::Op;
use crate::win::fs::{self, Fresh, Kind, Want};
use crate::win::job::{Ender, Job};
use crate::win::process::{self, Spec, Std, Suspended};
use crate::win::sid::{self, Sid, PROFILE_NAME};
use crate::win::walk::{self, Size, WALK_DEPTH};
use crate::win::{check, station, sys, token, Handle};

/// The deepest a disc tree or a session may stand below the work folder, in parts (`WORK\run\JOB\FOLDER\SESSION`).
pub(crate) const ARG_DEPTH: usize = 4;
/// The launcher's lock, in the work folder (MR2-R1).
pub(crate) const LOCK_NAME: &str = "launch.lock";
/// The user's lock, in their local application data folder (MR2-E74).
pub(crate) const USER_LOCK_NAME: &str = "lazymkv-menu-launch.lock";
/// The file the program's output and errors go to, in the session.
const OUTPUT_NAME: &str = "stdout.txt";
/// How often the loop looks, and how often the session's size is counted.
const TICK_MS: u32 = 100;
const SIZE_EVERY_MS: u64 = 500;
/// How often the commit watcher reads the system's free commit.
const COMMIT_LOOK_MS: u64 = 50;
const MIB: u64 = 1024 * 1024;

/// The text of `s`, as a call takes a name: UTF-16 without a terminating zero.
fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Opens the folder `part` of `parent` by its one name, never following it: `missing` when it is not there, `link`
/// for a link, `notfolder` for a file.
fn open_part(parent: &Handle, part: &str, want: Want) -> Result<Handle, Stop> {
    let child = fs::open_child(parent, &units(part), want)
        .map_err(|f| if fs::is_missing(f) { Stop::Refused(Reason::Missing) } else { Stop::Setup(f) })?;
    match child.kind {
        Kind::Folder => Ok(child.handle),
        Kind::Link => Err(Stop::Refused(Reason::Link)),
        Kind::File => Err(Stop::Refused(Reason::NotFolder)),
    }
}

/// Goes down `parts` (at least one) from `root`, part by part; the last part is opened for `last`.
fn down(root: &Handle, parts: &[&str], last: Want) -> Result<Handle, Stop> {
    let mut here: Option<Handle> = None;
    for (i, part) in parts.iter().enumerate() {
        let want = if i + 1 == parts.len() { last } else { Want::Look };
        here = Some(open_part(here.as_ref().unwrap_or(root), part, want)?);
    }
    here.ok_or(Stop::Setup(Failure { call: "descent", error: ERROR_BAD_PATHNAME }))
}

/// Windows' final name of `h` is `spelled`, character for character; else `spelling`.
fn spelled_as(h: &Handle, spelled: &str) -> Result<(), Stop> {
    if fs::final_path(h).map_err(Stop::Setup)? != spelled {
        return Err(Stop::Refused(Reason::Spelling));
    }
    Ok(())
}

fn same(a: &Handle, b: &Handle) -> Result<bool, Stop> {
    fs::same_file(a, b).map_err(Stop::Setup)
}

/// The session folder as step 2 found it: there, or missing in a parent that is there (made at step 4).
enum Leaf {
    There(Handle),
    Missing { parent: Handle, name: Vec<u16> },
}

/// Everything step 2 opened and checked. Nothing is made yet.
struct Placed {
    container: Sid,
    work: Handle,
    disc_root: Handle,
    run_root: Handle,
    disc: Handle,
    /// Taken by step 4.
    session: Option<Leaf>,
    environment: Vec<u16>,
    command_line: Vec<u16>,
    /// The programs' folder, Java's home and the program, held until the folders are closed (the program shared for
    /// reading only).
    _held: [Handle; 3],
}

/// Steps 1 and 2: the spelling, the three folders, the disc tree, the session and the program. A refusal makes
/// nothing.
fn place(req: &RunRequest) -> Result<Placed, Stop> {
    for path in [&req.programs, &req.work, &req.java_home, &req.disc, &req.session, &req.program] {
        args::spelled(path).map_err(Stop::Refused)?;
    }
    let disc_parts = args::below(&req.work, &req.disc, "disc", ARG_DEPTH).map_err(Stop::Refused)?;
    let session_parts = args::below(&req.work, &req.session, "run", ARG_DEPTH).map_err(Stop::Refused)?;
    let system_root = sys::windows_folder().map_err(Stop::Setup)?;
    let request = EnvRequest {
        session: req.session.clone(),
        programs: req.programs.clone(),
        java_home: req.java_home.clone(),
        system_root,
    };
    let environment = env::block(&request).map_err(Stop::Refused)?;
    let command_line = env::command_line(&req.program, &req.rest);
    if command_line.len() > COMMAND_LINE_LIMIT {
        return Err(Stop::Setup(Failure { call: "command_line", error: ERROR_INSUFFICIENT_BUFFER }));
    }
    let container = sid::container().map_err(Stop::Setup)?;

    let programs = fs::open_folder(&req.programs, 0)?;
    let work = fs::open_folder(&req.work, 0)?;
    let java = fs::open_folder(&req.java_home, 0)?;
    // What the programs' folder lets the container read and run must not reach a session's files.
    if within(&req.work, &req.programs) || same(&work, &programs)? {
        return Err(Stop::Refused(Reason::Overlap));
    }

    let disc_root = open_part(&work, disc_parts[0], Want::Root)?;
    let disc = down(&disc_root, &disc_parts[1..], Want::Root)?;
    spelled_as(&disc, &req.disc)?;

    let run_root = open_part(&work, session_parts[0], Want::Root)?;
    let n = session_parts.len();
    let parent = if n == 2 {
        open_part(&work, session_parts[0], Want::Look)?
    } else {
        down(&run_root, &session_parts[1..n - 1], Want::Look)?
    };
    let name = units(session_parts[n - 1]);
    let session = match fs::open_child(&parent, &name, Want::Root) {
        Ok(child) => match child.kind {
            Kind::Folder => {
                spelled_as(&child.handle, &req.session)?;
                Leaf::There(child.handle)
            }
            Kind::Link => return Err(Stop::Refused(Reason::Link)),
            Kind::File => return Err(Stop::Refused(Reason::NotFolder)),
        },
        Err(f) if fs::is_missing(f) => {
            let (parent_text, _) = req.session.rsplit_once('\\').ok_or(Stop::Refused(Reason::Absolute))?;
            spelled_as(&parent, parent_text)?;
            Leaf::Missing { parent, name }
        }
        Err(f) => return Err(Stop::Setup(f)),
    };

    // The sweep and the grants must not reach the programs or Java.
    let disc_text = format!("{}\\{}", req.work, disc_parts[0]);
    let run_text = format!("{}\\{}", req.work, session_parts[0]);
    if within(&req.programs, &disc_text)
        || within(&req.programs, &run_text)
        || same(&programs, &disc_root)?
        || same(&programs, &run_root)?
    {
        return Err(Stop::Refused(Reason::Overlap));
    }
    if within(&req.java_home, &disc_text)
        || within(&req.java_home, &run_text)
        || same(&java, &disc_root)?
        || same(&java, &run_root)?
    {
        return Err(Stop::Refused(Reason::Reserved));
    }

    // The program stands directly in the programs' folder, ends in .exe, and is opened there by its one name.
    let (folder, file) = req.program.rsplit_once('\\').ok_or(Stop::Refused(Reason::Program))?;
    if folder != req.programs || file.len() < 5 || !file.to_ascii_lowercase().ends_with(".exe") {
        return Err(Stop::Refused(Reason::Program));
    }
    let program = fs::open_program(&programs, &units(file))
        .map_err(|f| if fs::is_missing(f) { Stop::Refused(Reason::Program) } else { Stop::Setup(f) })?;
    if program.kind != Kind::File {
        return Err(Stop::Refused(Reason::Program));
    }
    spelled_as(&program.handle, &req.program)?;

    Ok(Placed {
        container,
        work,
        disc_root,
        run_root,
        disc,
        session: Some(session),
        environment,
        command_line,
        _held: [programs, java, program.handle],
    })
}

/// A lock held by another is `busy`, error 32; any other failure stays what it is.
fn busy(f: Failure) -> Failure {
    if f.error == ERROR_SHARING_VIOLATION {
        Failure { call: "busy", error: f.error }
    } else {
        f
    }
}

/// The launcher's lock in the work folder `work`, shared with nobody: one launch, set-up or removal at a time in one
/// work folder. Held by another: `busy`, error 32. It is taken first; `user_lock` directly after it.
pub(crate) fn lock(work: &Handle) -> Result<Handle, Failure> {
    let child = fs::open_lock(work, &units(LOCK_NAME)).map_err(busy)?;
    if child.kind != Kind::File {
        return Err(Failure { call: "lock_not_plain", error: ERROR_ALREADY_EXISTS });
    }
    Ok(child.handle)
}

/// The user's lock while it is held. Its file is deleted when it is released, on every way out: `close` says what
/// failed; a drop (an early way out, a panic) does the same and says nothing. A killed launcher leaves the empty file,
/// which the next one opens, and deletes at its own end.
pub(crate) struct UserLock(Option<Handle>);

/// What the release of the user's lock came to: the file's mark for deletion, and the close.
pub(crate) struct Released {
    pub(crate) marked: Result<(), Failure>,
    pub(crate) closed: Result<(), Failure>,
}

impl UserLock {
    /// Marks the file for deletion through the lock's own handle and closes that, whatever the mark answered. Never
    /// marked earlier: while the lock is held, a second launcher must meet a sharing violation.
    pub(crate) fn close(mut self) -> Released {
        match self.0.take() {
            Some(h) => {
                let marked = fs::delete_on_close(&h)
                    .map_err(|f| Failure { call: "SetFileInformationByHandle_lock", error: f.error });
                Released { marked, closed: h.close() }
            }
            None => Released { marked: Ok(()), closed: Ok(()) },
        }
    }
}

impl Drop for UserLock {
    fn drop(&mut self) {
        if let Some(h) = self.0.take() {
            let _ = fs::delete_on_close(&h);
        }
    }
}

/// The user's lock, `USER_LOCK_NAME` in the calling user's local application data folder, shared with nobody: one
/// launch, set-up or removal at a time for one user, whatever the work folder, since the container and its profile are
/// one per user. Taken directly after the work folder's lock and released directly before it. Held by another: `busy`,
/// error 32, as the work folder's. A thing of that name that is not a plain file of one name is
/// `user_lock_not_plain` and is left as it is; a folder the crate's own opening refuses is `user_lock_folder`.
pub(crate) fn user_lock() -> Result<UserLock, Failure> {
    let folder = fs::open_folder(&sys::local_app_data()?, 0).map_err(|stop| match stop {
        Stop::Setup(f) => f,
        Stop::Refused(_) | Stop::Folders(_) => Failure { call: "user_lock_folder", error: ERROR_BAD_PATHNAME },
    })?;
    let child = fs::open_user_lock(&folder, &units(USER_LOCK_NAME)).map_err(busy)?;
    if child.kind != Kind::File || child.names != 1 {
        return Err(Failure { call: "user_lock_not_plain", error: ERROR_ALREADY_EXISTS });
    }
    Ok(UserLock(Some(child.handle)))
}

/// Step 3's floors: room on the work folder's volume and free commit in the system.
fn floors(work: &Handle, req: &RunRequest) -> Result<(), Stop> {
    if sys::free_mb(work).map_err(Stop::Setup)? < req.caps.free_floor_mb {
        return Err(Stop::Folders(Reason::Space));
    }
    if sys::free_commit_mb().map_err(Stop::Setup)? < req.caps.commit_floor_mb {
        return Err(Stop::Folders(Reason::Memory));
    }
    Ok(())
}

/// Step 4: the session folder (made when missing, its parent there) and its folders, each relative to its parent's
/// handle. Windows points a container's own folders (`LOCALAPPDATA`, `TEMP`) into the profile's place under `home`.
fn make_session(leaf: Leaf, spelled: &str) -> Result<Handle, Failure> {
    let session = match leaf {
        Leaf::There(h) => h,
        Leaf::Missing { parent, name } => {
            drop(fs::make_folder(&parent, &name)?);
            let child = fs::open_child(&parent, &name, Want::Root)?;
            if child.kind != Kind::Folder {
                return Err(Failure { call: "session_entry_not_a_folder", error: ERROR_ALREADY_EXISTS });
            }
            if fs::final_path(&child.handle)? != spelled {
                return Err(Failure { call: "session_spelling", error: ERROR_BAD_PATHNAME });
            }
            child.handle
        }
    };
    let home = fs::make_folder(&session, &units("home"))?;
    for name in ["tmp", "persist", "cache"] {
        fs::make_folder(&session, &units(name))?;
    }
    let app_data = fs::make_folder(&home, &units("AppData"))?;
    fs::make_folder(&app_data, &units("Roaming"))?;
    let mut here = fs::make_folder(&app_data, &units("Local"))?;
    for name in ["Packages", PROFILE_NAME, "AC", "Temp"] {
        here = fs::make_folder(&here, &units(name))?;
    }
    Ok(session)
}

/// The levels a sweep that starts at `WORK\disc` or `WORK\run` may go down: as many as a removal from the deepest
/// session, and the parts above that session. This mirrors the trial's rule for every walk: its walk depth plus its
/// argument depth, minus the level the walk starts at (here 1).
const SWEEP_LEVELS: u32 = WALK_DEPTH + (ARG_DEPTH as u32 - 1);

/// Step 5's sweep: no entry of the container is left under `WORK\disc` and `WORK\run` (links and many-named files
/// included), whatever a killed launcher left.
fn sweep(p: &Placed) -> Result<(), Failure> {
    walk::apply_within(&p.disc_root, Op::Strip, &p.container, SWEEP_LEVELS)?;
    walk::apply_within(&p.run_root, Op::Strip, &p.container, SWEEP_LEVELS)?;
    Ok(())
}

/// The commit watcher's state, shared with the loop.
#[derive(Default)]
struct Watch {
    stop: AtomicBool,
    hit: AtomicBool,
    failed: AtomicBool,
    error: AtomicU32,
}

impl Watch {
    /// Reads the free commit every 50 ms until told to stop. Under the floor, or when the reading fails, it ends the
    /// job at once (73, or 70) and says so; the loop gives the verdict.
    fn run(&self, floor_mb: u64, ender: Ender) {
        while !self.stop.load(Ordering::SeqCst) {
            match sys::free_commit_mb() {
                Ok(mb) if mb < floor_mb => {
                    self.hit.store(true, Ordering::SeqCst);
                    ender.end_now(EXIT_MEMORY as u32);
                    return;
                }
                Ok(_) => {}
                Err(f) => {
                    self.error.store(f.error, Ordering::SeqCst);
                    self.failed.store(true, Ordering::SeqCst);
                    ender.end_now(EXIT_SETUP as u32);
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(COMMIT_LOOK_MS));
        }
    }
}

/// Tells the watcher to stop when dropped, also when the loop unwinds.
struct StopWatch<'a>(&'a Watch);

impl Drop for StopWatch<'_> {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::SeqCst);
    }
}

/// What a run has come to: the line's outcome, the first failure, and whether the program ran.
struct Run {
    o: Outcome,
    fails: Failures,
    ran: bool,
}

impl Run {
    /// A run that has come to nothing yet: a failure leaves it at `rc=70 cause=setup`.
    fn new() -> Run {
        Run { o: Outcome::new(EXIT_SETUP as u32, Cause::Setup), fails: Failures::default(), ran: false }
    }

    /// A run that ended before the program existed, at `rc` and `cause`, with its failure.
    fn failed(rc: i32, cause: Cause, f: Failure) -> Run {
        let mut r = Run { o: Outcome::new(rc as u32, cause), fails: Failures::default(), ran: false };
        r.note(f);
        r
    }

    fn verdict(&mut self, rc: u32, cause: Cause) {
        self.o.rc = rc;
        self.o.cause = cause;
    }

    fn note(&mut self, f: Failure) {
        self.fails.note(f.call, f.error);
    }

    /// A failure of the launcher's own (the removal of the grants, a panic): `rc=70 cause=setup` whatever came
    /// before, the program's result kept as `program_rc` when it ran.
    fn launcher_failed(&mut self) {
        self.o.launcher_failed(self.ran);
    }

    /// A failure in releasing the lock or after the run: the same, unless the result is already the launcher's.
    fn launcher_failed_unless_setup(&mut self) {
        self.o.launcher_failed_unless_setup(self.ran);
    }
}

/// `f`, with a panic in it caught and taken as the failure `panic`. The panic hook `crate::run` puts in place keeps
/// it silent. Used where a way out must still remove the grants.
fn caught<T>(f: impl FnOnce() -> Result<T, Failure>) -> Result<T, Failure> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(Err(PANIC))
}

/// The failure a caught panic is noted as.
const PANIC: Failure = Failure { call: "panic", error: 0 };

#[cfg(test)]
thread_local! {
    /// Test only: a panic forced right after the grants, on this thread's next launch.
    static PANIC_AFTER_GRANTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Steps 6 to 8 and the first part of step 9, once the grants are made: everything up to and with the program's end,
/// and the closes before the grants are taken away. Every early return is before the process exists (its handles
/// close on the way out) or goes through the end below.
fn contained(req: &RunRequest, p: &Placed, session: &Handle, r: &mut Run) {
    let output = match fs::fresh_file(session, &units(OUTPUT_NAME)) {
        Ok(h) => h,
        Err(Fresh::Taken(f)) => {
            r.verdict(EXIT_FOLDERS as u32, Cause::Folders);
            return r.note(f);
        }
        Err(Fresh::Failed(f)) => return r.note(f),
    };
    let input = match fs::null_device() {
        Ok(h) => h,
        Err(f) => return r.note(f),
    };
    let job = match Job::new(req.caps.mem_mb) {
        Ok(j) => j,
        Err(f) => return r.note(f),
    };
    let token = match token::restricted(true) {
        Ok(t) => t,
        Err(f) => return r.note(f),
    };
    let station = match sid::user().and_then(|user| station::own(&p.container, &user)) {
        Ok(s) => s,
        Err(f) => return r.note(f),
    };
    // The test build that leaves the station out made none, and its line says none.
    if station.desktop_name().is_some() {
        r.o.station = Some(if station.joined() { StationWord::Joined } else { StationWord::New });
    }
    let kept = [&p.disc, session];
    let spec = Spec {
        program: &req.program,
        command_line: &p.command_line,
        environment: &p.environment,
        folder: &req.session,
        token: &token,
        container: &p.container,
        job: &job,
        desktop: station.desktop_name(),
        std: Some(Std { input: &input, output: &output, error: &output }),
        kept: &kept,
    };
    let mut process = match process::start_suspended(&spec) {
        Ok(p) => p,
        Err(f) => return r.note(f),
    };
    let mut t0 = 0u64;
    let mut t1 = 0u64;
    let watch = Watch::default();
    // A panic from here to the program's end is caught here, so the end below still ends the job and the process and
    // waits for them before the grants are taken away.
    let looked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match check::all(&process, &job, &req.caps, &p.container) {
            Err(f) => r.note(f),
            Ok(()) => std::thread::scope(|s| {
                let (floor, ender, watch) = (req.caps.commit_floor_mb, job.ender(), &watch);
                let watcher = match std::thread::Builder::new().spawn_scoped(s, move || watch.run(floor, ender)) {
                    Ok(w) => w,
                    Err(e) => {
                        let error = e.raw_os_error().unwrap_or(0) as u32;
                        return r.note(Failure { call: "CreateThread", error });
                    }
                };
                let stop = StopWatch(watch);
                t0 = sys::ticks_ms();
                match process.resume() {
                    Ok(()) => {
                        r.ran = true;
                        watch_loop(req, &p.work, session, &process, &job, watch, t0, r);
                    }
                    Err(f) => r.note(f),
                }
                t1 = sys::ticks_ms();
                drop(stop);
                if watcher.join().is_err() {
                    r.note(Failure { call: "WaitForSingleObject_watcher", error: 0 });
                }
            }),
        }
    }));
    if looked.is_err() {
        r.note(PANIC);
        r.launcher_failed();
    }
    if r.ran {
        r.o.seconds = t1.saturating_sub(t0) as f64 / 1000.0;
    }
    end(&process, &job, r);
    drop(process);
    drop(job);
    if let Err(f) = station.close() {
        r.note(f);
    }
    drop(token);
    drop(input);
    drop(output);
}

/// Step 8: the loop, every 100 ms, until a verdict. Only a failure leaves `r.o` at `rc=70 cause=setup`.
#[allow(clippy::too_many_arguments)]
fn watch_loop(
    req: &RunRequest,
    work: &Handle,
    session: &Handle,
    process: &Suspended,
    job: &Job,
    watch: &Watch,
    t0: u64,
    r: &mut Run,
) {
    let cap = req.caps.write_mb.saturating_mul(MIB);
    let time_ms = req.caps.time_s.saturating_mul(1000);
    let mut sized = t0;
    let mut over = false;
    loop {
        let ended = match process.wait(TICK_MS) {
            Ok(e) => e,
            Err(f) => return r.note(f),
        };
        let now = sys::ticks_ms();
        if watch.failed.load(Ordering::SeqCst) {
            return r.note(Failure { call: "GlobalMemoryStatusEx", error: watch.error.load(Ordering::SeqCst) });
        }
        if watch.hit.load(Ordering::SeqCst) {
            // The floor's verdict stands, whatever the program's own end.
            return r.verdict(EXIT_MEMORY as u32, Cause::Memory);
        }
        // A count that cannot be read is taken as over the cap.
        if !matches!(job.write_bytes(), Ok(n) if n <= cap) {
            over = true;
        }
        match sys::free_mb(work) {
            Ok(mb) if mb < req.caps.free_floor_mb => {
                over = true;
                r.o.floor = true;
            }
            Ok(_) => {}
            Err(f) => return r.note(f),
        }
        if ended || over || now.saturating_sub(sized) >= SIZE_EVERY_MS {
            sized = now;
            match walk::size(session, cap) {
                Size::Bytes(_) => {}
                Size::Over => over = true,
                Size::TooDeep => {
                    over = true;
                    r.o.tree = true;
                }
            }
        }
        if ended {
            let code = match process.exit_code() {
                Ok(c) => c,
                Err(f) => return r.note(f),
            };
            if over {
                // It went past the cap and ended before a look caught it: the cap's verdict stands.
                r.verdict(EXIT_WRITE as u32, Cause::Write);
                r.o.program_rc = Some(code);
            } else {
                r.verdict(code, Cause::Exit);
            }
            if code >= 0xC000_0000 {
                r.o.status = Some(code);
            }
            return;
        }
        if over {
            return r.verdict(EXIT_WRITE as u32, Cause::Write);
        }
        if now.saturating_sub(t0) >= time_ms {
            return r.verdict(EXIT_TIME as u32, Cause::Time);
        }
    }
}

/// Step 9's first part: the job ended with the cap's code (70 for any other end) and waited for, then the process
/// itself, then the job's count of what is left and its peak.
fn end(process: &Suspended, job: &Job, r: &mut Run) {
    let code = match r.o.cause {
        Cause::Time | Cause::Write | Cause::Memory => r.o.rc,
        _ => EXIT_SETUP as u32,
    };
    if let Err(f) = job.end(code) {
        r.note(f);
    }
    if let Err(f) = process.end(code) {
        r.note(f);
    }
    match job.active() {
        Ok(0) => {}
        Ok(left) => {
            r.o.left = u64::from(left);
            r.note(Failure { call: "job_not_empty", error: left });
        }
        Err(f) => r.note(f),
    }
    match job.peak_mb() {
        Ok(mb) => r.o.peak_mb = mb,
        Err(f) => r.note(f),
    }
}

/// Steps 4 to 9 while the lock is held: the session's folders, the sweep, the grants, the run, and the grants taken
/// away again on every way out. The session's handle is left in `held`, for the caller to close after the lock.
fn locked(req: &RunRequest, p: &mut Placed, held: &mut Option<Handle>) -> Run {
    let Some(leaf) = p.session.take() else {
        return Run::failed(EXIT_SETUP, Cause::Setup, Failure { call: "session", error: ERROR_BAD_PATHNAME });
    };
    let session = match make_session(leaf, &req.session) {
        Ok(h) => held.insert(h),
        Err(f) => return Run::failed(EXIT_FOLDERS, Cause::Folders, f),
    };
    if let Err(f) = sweep(p) {
        return Run::failed(EXIT_SETUP, Cause::Setup, f);
    }
    // From here every way out takes the grants away, a panic's too: the grants and the run are caught as one. A panic
    // between the start and the program's end is caught inside `contained`, whose end then ends the job and the
    // process and waits for them. One that comes later (in the end itself, or in a close) reaches here after the
    // unwinding dropped the process (a never-resumed one is ended by its drop) and the job (its processes are killed
    // when its last handle closes), so the program is ended before the grants are taken away.
    let mut r = Run::new();
    let ran = caught(|| {
        walk::apply(&p.disc, Op::GrantDisc, &p.container)?;
        walk::apply(session, Op::GrantSession { root: true }, &p.container)?;
        #[cfg(test)]
        if PANIC_AFTER_GRANTS.with(|c| c.replace(false)) {
            panic!("forced after the grants");
        }
        contained(req, p, session, &mut r);
        Ok(())
    });
    if let Err(f) = ran {
        r.note(f);
        if f == PANIC {
            r.launcher_failed();
        }
    }
    // Both trees are walked, whatever the first answered; a strip that panics is a failed one.
    let disc = caught(|| walk::apply(&p.disc, Op::Strip, &p.container));
    let sess = caught(|| walk::apply(session, Op::Strip, &p.container));
    if let Some(f) = disc.err().or(sess.err()) {
        r.note(f);
        r.launcher_failed();
        r.o.revoke_failed = true;
    }
    r
}

fn setup_failed(f: Failure) -> Outcome {
    let mut o = Outcome::new(EXIT_SETUP as u32, Cause::Setup);
    o.failure = Some(f);
    o
}

/// The outcome of a way out before anything was made.
pub(crate) fn stopped(stop: Stop) -> Outcome {
    match stop {
        Stop::Refused(reason) => {
            let mut o = Outcome::new(EXIT_REFUSED as u32, Cause::Refused);
            o.reason = Some(reason);
            o
        }
        Stop::Folders(reason) => {
            let mut o = Outcome::new(EXIT_FOLDERS as u32, Cause::Folders);
            o.reason = Some(reason);
            o
        }
        Stop::Setup(f) => setup_failed(f),
    }
}

/// One session, from its checked request to its outcome.
pub(crate) fn run(req: &RunRequest) -> Outcome {
    let mut placed = match place(req) {
        Ok(p) => p,
        Err(stop) => return stopped(stop),
    };
    let lock = match lock(&placed.work) {
        Ok(h) => h,
        Err(f) => return setup_failed(f),
    };
    // Declared after the work folder's lock, so an early way out releases it first too.
    let user = match user_lock() {
        Ok(l) => l,
        Err(f) => return setup_failed(f),
    };
    if let Err(stop) = floors(&placed.work, req) {
        return stopped(stop);
    }
    let mut session = None;
    let mut r = locked(req, &mut placed, &mut session);
    // The locks are released only after the grants are taken away; a failure to release one is the launcher's.
    let Released { marked, closed } = user.close();
    for released in [closed, lock.close()] {
        if let Err(f) = released {
            r.note(f);
            r.launcher_failed_unless_setup();
        }
    }
    // The program ran, but ending it, checking the job afterwards or closing failed: say so.
    if r.ran && r.fails.first().is_some() {
        r.launcher_failed_unless_setup();
    }
    // A lock file left behind is said, after everything else, and changes no result: the lock itself is released.
    if let Err(f) = marked {
        r.note(f);
    }
    r.o.failure = r.fails.first();
    drop(session);
    drop(placed);
    r.o
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use super::*;
    use crate::win::acl::{self, entries};
    use crate::win::fs::{open_child, open_folder};
    use crate::win::scratch::Scratch;

    /// Held by every test here that launches: the user's lock is one for all of them, so two at once would meet as
    /// `busy`.
    static TURN: Mutex<()> = Mutex::new(());

    fn name_of(p: &Path) -> Vec<u16> {
        units(p.file_name().unwrap().to_str().unwrap())
    }

    /// Every path under `p`, not entering links (std's metadata of a junction is the junction's own).
    fn everything_under(p: &Path) -> Vec<PathBuf> {
        use std::os::windows::fs::MetadataExt;
        let mut out = Vec::new();
        for e in std::fs::read_dir(p).unwrap() {
            let path = e.unwrap().path();
            let meta = path.symlink_metadata().unwrap();
            out.push(path.clone());
            if meta.is_dir() && meta.file_attributes() & 0x400 == 0 {
                out.extend(everything_under(&path));
            }
        }
        out
    }

    /// The object at `p`, opened unfollowed by its one name in its folder, for `want`.
    fn open_at(p: &Path, want: Want) -> fs::Child {
        let parent = open_folder(p.parent().unwrap().to_str().unwrap(), 0).unwrap();
        open_child(&parent, &name_of(p), want).unwrap()
    }

    /// How many entries of `who` the object at `p` carries.
    fn entries_for(p: &Path, who: &Sid) -> usize {
        let child = open_at(p, Want::Read);
        entries(&child.handle).unwrap().map_or(0, |list| list.iter().filter(|a| a.is_for(who)).count())
    }

    /// A work folder under a scratch folder (`p` with the stand-in program, `j`, `w\disc\d`, `w\run\old\x` with a
    /// file, `w\run\new`), with the container's entry put by hand on `old\x` and its file as a killed launcher would
    /// have left it; then one launch, in this process, for the session `w\run\new\s`. Returns what the launch wrote
    /// and every place under `w` that still holds an entry of the container. `crate::run` puts a silent panic hook
    /// in place of the process's own while it runs, and puts the old one back.
    fn leftover_then_launch(name: &str, panic_after_grants: bool) -> (String, Vec<PathBuf>) {
        let s = Scratch::new(name);
        let programs = s.dir("p");
        let java = s.dir("j");
        let disc = s.dir(r"w\disc\d");
        s.file(r"w\disc\d\clip.bin", 3);
        let old = s.dir(r"w\run\old\x");
        let file = s.file(r"w\run\old\x\f.txt", 2);
        s.dir(r"w\run\new");
        let program = programs.join("prog.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        let container = sid::container().unwrap();
        for (p, kind) in [(&old, Kind::Folder), (&file, Kind::File)] {
            let child = open_at(p, Want::Change);
            acl::apply(&child.handle, kind, Op::GrantSession { root: false }, &container).unwrap();
            assert!(entries_for(p, &container) > 0, "the leftover was not put on {p:?}");
        }
        let text = |p: &Path| p.to_str().unwrap().to_string();
        let work = s.path().join("w");
        let args: Vec<String> = vec![
            "--time-cap".into(),
            "5".into(),
            "--free-floor-mb".into(),
            "1".into(),
            "--commit-floor-mb".into(),
            "1".into(),
            "--programs".into(),
            text(&programs),
            "--work".into(),
            text(&work),
            "--java-home".into(),
            text(&java),
            text(&disc),
            text(&s.at(r"w\run\new\s")),
            text(&program),
            "--list".into(),
        ];
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        PANIC_AFTER_GRANTS.with(|c| c.set(panic_after_grants));
        let mut out = Vec::new();
        crate::run(args.into_iter().map(OsString::from).collect(), &mut out);
        PANIC_AFTER_GRANTS.with(|c| c.set(false));
        let out = String::from_utf8(out).unwrap();
        assert!(out.starts_with("SBRUN rc=") && out.ends_with('\n') && out.lines().count() == 1, "{out:?}");
        let left = std::iter::once(work.clone())
            .chain(everything_under(&work))
            .filter(|p| entries_for(p, &container) > 0)
            .collect();
        (out, left)
    }

    /// Review Focus 2: the container's entries a killed launcher left on a folder and a file of an old session are
    /// gone after the next launch, whatever that launch then did (a hosted runner may not let a contained program
    /// start, and no profile is made here), and the line is the only thing the launch wrote. A test build that
    /// leaves a protection out says so in its line, so this runs in the real build only.
    #[cfg(not(any(
        lazymkv_menu_launch_leaves_out = "container",
        lazymkv_menu_launch_leaves_out = "handles",
        lazymkv_menu_launch_leaves_out = "job",
        lazymkv_menu_launch_leaves_out = "lpac",
        lazymkv_menu_launch_leaves_out = "mitigations",
        lazymkv_menu_launch_leaves_out = "station",
    )))]
    #[test]
    fn a_launch_sweeps_what_a_killed_one_left() {
        let (out, left) = leftover_then_launch("sweep", false);
        assert!(!out.contains("left_out="), "{out:?}");
        assert!(left.is_empty(), "entries of the container left on {left:?} after {out:?}");
    }

    /// A panic after the grants still takes them away before the lock is released, and the line says so.
    #[test]
    fn a_panic_after_the_grants_still_takes_them_away() {
        let (out, left) = leftover_then_launch("panic", true);
        assert!(out.starts_with("SBRUN rc=70 cause=setup call=panic error=0 "), "{out:?}");
        assert!(!out.contains("revoke=failed"), "{out:?}");
        assert!(left.is_empty(), "entries of the container left on {left:?} after {out:?}");
    }
}
