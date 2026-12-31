//! The start of a program with the logged-on user's own rights (SC-2): the desktop shell's process becomes the new
//! process's parent, so the new process gets the shell's token, the user's ordinary logon, and not this process's
//! raised one. The shell's token and then the new process's own are checked to be this process's user, in its session,
//! not raised, before the new process runs. `start_lowered_line` does that for the app's `start_explorer`, and
//! `start_lowered`, which writes the command line itself, for the engine's `DesktopStarter` and for the app's
//! `open_lowered` and `hand_over`. `DesktopStarter` puts the new process in a Job Object, which ends it when the engine
//! ends, before its own token is checked; the app puts it in none. A process that was created and then fails a step is
//! ended before the error is returned: through `TerminateProcess`, and once it is in a Job Object through the Job's
//! end too.

use std::io::{self, Read};
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::Arc;

use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetCurrentProcess, GetExitCodeProcess,
    InitializeProcThreadAttributeList, OpenProcess, ResumeThread, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT,
    INFINITE, PROCESS_CREATE_PROCESS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
    PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, STARTUPINFOEXW, STARTUPINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

use super::job::Job;
use super::token::facts_and_session;
use super::{pass_front_on, wide};
use crate::cmdline::{windows_command_line, windows_env_block};
use crate::security::{child_environment, lowered_verdict};
use crate::{GuardedChild, KillHandle, UserSpawn, UserStartError, UserStarter};

/// The Windows start of SC-2, in this order: the desktop shell's window gives its process (none is `NoDesktop`); the
/// process is opened for creating a process (a shell the engine may not open is `NotTheUser`) and its token checked
/// (`security::lowered_verdict`); the program is created suspended with the shell's process as its parent, no handle
/// inherited, a console of its own with no window, the command line of `windows_command_line` and the block of
/// `windows_env_block` over `child_environment` of the engine's own variables and `UserSpawn::env`, in
/// `UserSpawn::cwd`; it is put in a Job Object of its own (`job::Job`: ended when its last handle closes, and with no
/// fault dialog); its own token is checked the same way (a failed verdict is `NotLowered`); and it is resumed.
/// The child's streams are empty readers, its `killer` ends the Job Object, and its `wait` gives the exit code.
/// Def: the engine step's task 3. Use: `native_user_starter`.
pub struct DesktopStarter;

impl UserStarter for DesktopStarter {
    fn start(&self, spawn: &UserSpawn) -> Result<Box<dyn GuardedChild>, UserStartError> {
        // In its Job from here: a later failure also ends it as the Job drops (kill on close).
        let in_job = |process: &OwnedHandle| Job::new(None).and_then(|job| job.assign(process).map(|()| job));
        let (process, job) = start_lowered(spawn, in_job)?;
        Ok(Box::new(LoweredChild { process, job: Arc::new(job) }))
    }
}

/// Starts `spawn` as `start_lowered_line` does, with the command line that `windows_command_line` writes for it.
/// Def: the engine step's task 3; the desktop app's shell, task 4. Use: `DesktopStarter`, `open_lowered`,
/// `win::hand_over`.
pub(super) fn start_lowered<T>(
    spawn: &UserSpawn,
    hold: impl FnOnce(&OwnedHandle) -> io::Result<T>,
) -> Result<(OwnedHandle, T), UserStartError> {
    let program = spawn.program.to_str().ok_or_else(|| invalid("the program's path is not Unicode"))?;
    start_lowered_line(spawn, &windows_command_line(program, &spawn.args).map_err(invalid)?, hold)
}

/// Starts `spawn` with the logged-on user's own rights, in the order `DesktopStarter` describes, and returns the
/// running process and what `hold` made for it. `line` is the whole command line, the program in it too, for one that
/// a list of arguments cannot give; `spawn.args` is not looked at. `hold` gets the new process while it is suspended,
/// before its token is checked, and may put it in a Job Object. On an error the process is ended before what `hold`
/// made drops.
/// Def: the app's review page, task 13. Use: `start_lowered`, `win::start_explorer`.
pub(super) fn start_lowered_line<T>(
    spawn: &UserSpawn,
    line: &str,
    hold: impl FnOnce(&OwnedHandle) -> io::Result<T>,
) -> Result<(OwnedHandle, T), UserStartError> {
    // It would end the line there, and the program would get only what stands before it.
    if line.contains('\0') {
        return Err(invalid("a NUL in a command line"));
    }
    let mut line: Vec<u16> = line.encode_utf16().collect();
    line.push(0);
    let block = environment_block(&spawn.env).map_err(invalid)?;
    // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle that needs no closing.
    let (own, own_session) = facts_and_session(unsafe { GetCurrentProcess() }).map_err(UserStartError::Os)?;
    let check = |process: HANDLE| -> Result<(), UserStartError> {
        let (facts, session) = facts_and_session(process).map_err(UserStartError::Os)?;
        lowered_verdict(&facts, session, &own.user_sid, own_session)
    };
    let shell = open_shell()?;
    check(shell.as_raw_handle())?;
    let (process, thread) = create(&shell, &wide(&spawn.program), &mut line, &block, &wide(&spawn.cwd))?;
    drop(shell);
    // From here the process exists, suspended: every failure ends it before the error is returned.
    let end = |process: &OwnedHandle| {
        // SAFETY: the process handle is open, with every right, for the whole call.
        unsafe { TerminateProcess(process.as_raw_handle(), 1) };
    };
    let held = match hold(&process) {
        Ok(held) => held,
        Err(error) => {
            end(&process);
            return Err(UserStartError::Os(error));
        }
    };
    let started = check(process.as_raw_handle()).map_err(not_lowered).and_then(|()| {
        // SAFETY: the thread handle is open, with every right, for the whole call.
        if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
            return Err(UserStartError::Os(io::Error::last_os_error()));
        }
        Ok(())
    });
    match started {
        Ok(()) => Ok((process, held)),
        Err(error) => {
            end(&process);
            drop(held);
            Err(error)
        }
    }
}

/// Starts `program`, a full path, in its own folder with the logged-on user's own rights, so that it can show a window.
/// It is started as `DesktopStarter` starts a program, but in no Job Object, so it stays when this program ends. This
/// returns once it runs. It first passes the front on (`pass_front_on`), or the window would open behind this
/// program's. That works while this program has the front, as after a click in its window.
/// Def: the desktop app's shell, task 4; the app's set-up, task 4. Use: `open_link`, `open_makemkv`.
pub(super) fn open_lowered(program: &Path, args: Vec<String>) -> Result<(), UserStartError> {
    let cwd = program.parent().map(Path::to_path_buf).unwrap_or_default();
    let spawn = UserSpawn { program: program.to_path_buf(), args, env: Vec::new(), cwd };
    pass_front_on();
    start_lowered(&spawn, |_| Ok(())).map(|_| ())
}

/// The new process's failed verdict as `NotLowered`; the shell's verdicts keep their own, and `Os` stays `Os`.
fn not_lowered(error: UserStartError) -> UserStartError {
    match error {
        UserStartError::NotTheUser | UserStartError::Raised => UserStartError::NotLowered,
        other => other,
    }
}

/// An `Os` error of kind `InvalidInput` with `text`.
pub(super) fn invalid(text: &'static str) -> UserStartError {
    UserStartError::Os(io::Error::new(io::ErrorKind::InvalidInput, text))
}

/// The variables of a new process as the block CreateProcessW takes: `child_environment` of this process's own and
/// `extra`, with only the last of names equal without regard to ASCII case kept, so a name of `extra` replaces a kept
/// one. Def: the engine step's task 3. Use: `start_lowered_line`, `DesktopApp`.
pub(super) fn environment_block(extra: &[(String, String)]) -> Result<Vec<u16>, &'static str> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (name, value) in child_environment(std::env::vars_os(), extra) {
        let (Some(name), Some(value)) = (name.to_str(), value.to_str()) else {
            return Err("a variable that is not Unicode");
        };
        pairs.retain(|(kept, _)| !kept.eq_ignore_ascii_case(name));
        pairs.push((name.to_string(), value.to_string()));
    }
    windows_env_block(&pairs)
}

/// The desktop shell's process, opened for creating a process and reading its token; `NoDesktop` when no shell window
/// is there or it names no process, `NotTheUser` when the engine may not open it (another account's shell).
fn open_shell() -> Result<OwnedHandle, UserStartError> {
    // SAFETY: GetShellWindow takes nothing; a null result is checked below.
    let window = unsafe { GetShellWindow() };
    if window.is_null() {
        return Err(UserStartError::NoDesktop);
    }
    let mut pid = 0u32;
    // SAFETY: a window that has gone since gives 0, checked below; the call writes the process id to `pid`.
    if unsafe { GetWindowThreadProcessId(window, &mut pid) } == 0 || pid == 0 {
        return Err(UserStartError::NoDesktop);
    }
    // SAFETY: OpenProcess takes no pointer; a null result is checked below.
    let raw = unsafe { OpenProcess(PROCESS_CREATE_PROCESS | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::PermissionDenied {
            return Err(UserStartError::NotTheUser);
        }
        return Err(UserStartError::Os(error));
    }
    // SAFETY: raw is an open process handle that nothing else owns; it closes as it drops.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

/// The program created suspended with `parent` as its parent, as (process, thread), both owned. `program`, `cwd` and
/// `line` are NUL-terminated; `block` is an environment block.
fn create(
    parent: &OwnedHandle,
    program: &[u16],
    line: &mut [u16],
    block: &[u16],
    cwd: &[u16],
) -> Result<(OwnedHandle, OwnedHandle), UserStartError> {
    let parent_handle: HANDLE = parent.as_raw_handle();
    let mut list = AttributeList::new()?;
    // SAFETY: the list was initialized for one attribute; `parent_handle` is the HANDLE the attribute reads, and it
    // outlives the list's use in CreateProcessW below.
    let updated = unsafe {
        UpdateProcThreadAttribute(
            list.pointer(),
            0,
            PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize,
            (&parent_handle as *const HANDLE).cast(),
            size_of::<HANDLE>(),
            null_mut(),
            null(),
        )
    };
    if updated == 0 {
        return Err(UserStartError::Os(io::Error::last_os_error()));
    }
    let mut info = STARTUPINFOEXW::default();
    info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    info.lpAttributeList = list.pointer();
    let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT;
    let mut created = PROCESS_INFORMATION::default();
    // SAFETY: `program`, `line` and `cwd` are NUL-terminated and outlive the call, `line` writable as the call may
    // write to it; `block` is an environment block ended by two NULs; `info` is a STARTUPINFOEXW whose `cb` says so,
    // with an initialized attribute list, as EXTENDED_STARTUPINFO_PRESENT says; no handle is inherited; the call writes
    // the new process's handles to `created`.
    let made = unsafe {
        CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            flags,
            block.as_ptr().cast(),
            cwd.as_ptr(),
            (&info as *const STARTUPINFOEXW).cast::<STARTUPINFOW>(),
            &mut created,
        )
    };
    if made == 0 {
        return Err(UserStartError::Os(io::Error::last_os_error()));
    }
    // SAFETY: a successful call opened both handles for this process, and nothing else owns them; they close as they
    // drop.
    Ok(unsafe { (OwnedHandle::from_raw_handle(created.hProcess), OwnedHandle::from_raw_handle(created.hThread)) })
}

/// An attribute list for one attribute, deleted on drop. The buffer is of `u64`s, so the list is aligned.
struct AttributeList(Vec<u64>);

impl AttributeList {
    /// A list initialized for one attribute.
    fn new() -> Result<AttributeList, UserStartError> {
        let mut size = 0usize;
        // SAFETY: a null list asks only for the size, which the call writes to `size`; it fails as it does so.
        unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size) };
        if size == 0 {
            return Err(UserStartError::Os(io::Error::last_os_error()));
        }
        let mut buffer = vec![0u64; size.div_ceil(8)];
        // SAFETY: the buffer holds at least `size` bytes, the size passed.
        if unsafe { InitializeProcThreadAttributeList(buffer.as_mut_ptr().cast(), 1, 0, &mut size) } == 0 {
            return Err(UserStartError::Os(io::Error::last_os_error()));
        }
        Ok(AttributeList(buffer))
    }

    /// The list, for the calls that take it.
    fn pointer(&mut self) -> *mut std::ffi::c_void {
        self.0.as_mut_ptr().cast()
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        // SAFETY: the list was initialized in `new` and is deleted once, here; its buffer is still alive.
        unsafe { DeleteProcThreadAttributeList(self.pointer()) };
    }
}

/// One process `DesktopStarter` started; its `KillHandle`s hold the same `Arc<Job>`.
struct LoweredChild {
    process: OwnedHandle,
    job: Arc<Job>,
}

impl GuardedChild for LoweredChild {
    fn take_stdout(&mut self) -> Box<dyn Read + Send> {
        Box::new(io::empty())
    }

    fn take_stderr(&mut self) -> Box<dyn Read + Send> {
        Box::new(io::empty())
    }

    fn killer(&self) -> KillHandle {
        let job = Arc::clone(&self.job);
        KillHandle(Arc::new(move || job.terminate()))
    }

    fn wait(&mut self) -> io::Result<Option<i32>> {
        // SAFETY: the process handle is open, with every right, for the whole call.
        if unsafe { WaitForSingleObject(self.process.as_raw_handle(), INFINITE) } != WAIT_OBJECT_0 {
            return Err(io::Error::last_os_error());
        }
        let mut code = 0u32;
        // SAFETY: as above; the call writes the exit code to `code`.
        if unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Some(code as i32))
    }
}
