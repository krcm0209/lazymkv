//! The start of a program with the logged-on user's own rights (SC-2): the desktop shell's process becomes the new
//! process's parent, so the new process gets the shell's token, the user's ordinary logon, and not this process's
//! raised one. The shell's token and then the new process's own are checked to be of the user behind this process
//! (`real_user_sid`), in its session, not raised, before the new process runs. `start_lowered_line` does that for the
//! desktop app, and `start_lowered`, which writes the command line itself, for the engine's `DesktopStarter` and for
//! the app's `open_link`. `DesktopStarter` puts the new process in a Job Object, which ends it when the engine ends,
//! before its own token is checked; the app puts it in none. A process that was created and then fails a step is ended
//! before the error is returned: through `TerminateProcess`, and once it is in a Job Object through the Job's end too.
//!
//! Under Windows' Administrator protection this process runs as a hidden account, whose variables name folders of its
//! own. The new process then gets the variables that Windows makes for the shell's token instead (AP-R6).

use std::ffi::{c_void, OsString};
use std::io::{self, Read};
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::Arc;

use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::Security::{TOKEN_DUPLICATE, TOKEN_QUERY};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetCurrentProcess, GetExitCodeProcess,
    InitializeProcThreadAttributeList, OpenProcess, ResumeThread, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT,
    INFINITE, PROCESS_CREATE_PROCESS, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
    PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, STARTUPINFOEXW, STARTUPINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

use super::job::Job;
use super::token::{facts_and_session, open_token};
use super::{real_user_sid, wide};
use crate::cmdline::{read_env_block, windows_command_line, windows_env_block};
use crate::security::{child_environment, lowered_verdict};
use crate::{GuardedChild, KillHandle, UserSpawn, UserStartError, UserStarter};

/// The Windows start of SC-2, in this order: the desktop shell's window gives its process (none is `NoDesktop`); the
/// process is opened for creating a process (a shell the engine may not open is `NotTheUser`) and its token checked
/// (`security::lowered_verdict`); the program is created suspended with the shell's process as its parent, no handle
/// inherited, a console of its own with no window, the command line of `windows_command_line` and the block of
/// `windows_env_block` over `child_environment` of the user's variables (the engine's own, unless Administrator
/// protection gives the engine another account) and `UserSpawn::env`, in `UserSpawn::cwd`; it is put in a Job Object
/// of its own (`job::Job`: ended when its last handle closes, and with no fault dialog); its own token is checked the
/// same way (a failed verdict is `NotLowered`); and it is resumed. The child's streams are empty readers, its `killer`
/// ends the Job Object, and its `wait` gives the exit code.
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
/// Def: the engine step's task 3; the desktop app's shell, task 4. Use: `DesktopStarter`, `win::open_link`.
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
    let user = User::behind_this_process().map_err(UserStartError::Os)?;
    let shell = user.shell()?;
    let base: Vec<(OsString, OsString)> = if user.has_own_account {
        std::env::vars_os().collect()
    } else {
        let variables = variables_of(shell.as_raw_handle()).map_err(UserStartError::Os)?;
        variables.into_iter().map(|(name, value)| (name.into(), value.into())).collect()
    };
    let block = environment_block(base, &spawn.env).map_err(invalid)?;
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
    let started = user.check(process.as_raw_handle()).map_err(not_lowered).and_then(|()| {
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

/// The variables of a new process as the block CreateProcessW takes: `child_environment` of `base` and `extra`, with
/// only the last of names equal without regard to ASCII case kept, so a name of `extra` replaces a kept one.
/// Def: the engine step's task 3. Use: `start_lowered_line`, `DesktopApp`.
pub(super) fn environment_block(
    base: impl IntoIterator<Item = (OsString, OsString)>,
    extra: &[(String, String)],
) -> Result<Vec<u16>, &'static str> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (name, value) in child_environment(base, extra) {
        let (Some(name), Some(value)) = (name.to_str(), value.to_str()) else {
            return Err("a variable that is not Unicode");
        };
        pairs.retain(|(kept, _)| !kept.eq_ignore_ascii_case(name));
        pairs.push((name.to_string(), value.to_string()));
    }
    windows_env_block(&pairs)
}

/// The user behind this process, as whom a program is started.
struct User {
    sid: String,
    session: u32,
    /// Whether this process has the user's own account, as always but for a raised program under Administrator
    /// protection.
    has_own_account: bool,
}

impl User {
    fn behind_this_process() -> io::Result<User> {
        // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle that needs no closing.
        let (own, session) = facts_and_session(unsafe { GetCurrentProcess() })?;
        let sid = real_user_sid()?;
        Ok(User { has_own_account: sid == own.user_sid, sid, session })
    }

    /// `lowered_verdict` on `process`: it is this user's, in this process's session, and not raised.
    fn check(&self, process: HANDLE) -> Result<(), UserStartError> {
        let (facts, session) = facts_and_session(process).map_err(UserStartError::Os)?;
        lowered_verdict(&facts, session, &self.sid, self.session)
    }

    /// The desktop shell's process, by `open_shell`, once it has passed the check.
    fn shell(&self) -> Result<OwnedHandle, UserStartError> {
        let shell = open_shell()?;
        self.check(shell.as_raw_handle())?;
        Ok(shell)
    }
}

/// The variables that Windows gives a new program of the user at the desktop. None without a desktop of the user behind
/// this process, and when Windows does not give them. They name the user's own folders also where this process's own
/// name those of the hidden account. Def: Administrator protection, task 3. Use: `ThisPc::user_folder`.
pub(super) fn user_variables() -> Option<Vec<(String, String)>> {
    let shell = User::behind_this_process().ok()?.shell().ok()?;
    variables_of(shell.as_raw_handle()).ok()
}

/// The variables that Windows makes for the token of `process`, a handle open with at least
/// `PROCESS_QUERY_LIMITED_INFORMATION`. None of this process's own is among them.
fn variables_of(process: HANDLE) -> io::Result<Vec<(String, String)>> {
    let token = open_token(process, TOKEN_QUERY | TOKEN_DUPLICATE)?;
    let mut block: *mut c_void = null_mut();
    // SAFETY: the token is open with the two rights the call needs, for the whole call, which writes the address of the
    // block it allocates to `block`.
    if unsafe { CreateEnvironmentBlock(&mut block, token.as_raw_handle(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // The block in a binding whose address is never taken, checked before it is owned.
    let block = block;
    if block.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows returned no variables"));
    }
    let block = EnvironmentBlock(block);
    let start = block.0.cast::<u16>().cast_const();
    // SAFETY: the block is UTF-16 text that ends with an empty entry: a NUL at its start or right after another NUL.
    // Nothing after that one is read, and the block lives until `block` drops at the end of this function.
    let units = unsafe {
        let goes_on = |&at: &usize| *start.add(at) != 0 || (at > 0 && *start.add(at - 1) != 0);
        std::slice::from_raw_parts(start, (0..).take_while(goes_on).count())
    };
    Ok(read_env_block(units))
}

/// A block that `CreateEnvironmentBlock` allocated, freed with `DestroyEnvironmentBlock` on drop.
struct EnvironmentBlock(*mut c_void);

impl Drop for EnvironmentBlock {
    fn drop(&mut self) {
        // SAFETY: the value holds the non-null pointer that the call allocated; it is freed once, here.
        unsafe { DestroyEnvironmentBlock(self.0) };
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// CI has no desktop, so this process stands in for the shell. No message shows a value, since it may hold the
    /// account's name.
    #[test]
    fn the_variables_of_a_process_are_made_by_windows() {
        // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle that needs no closing.
        let variables = variables_of(unsafe { GetCurrentProcess() }).unwrap();
        let value = |name: &str| {
            let found = variables.iter().find(|(there, _)| there.eq_ignore_ascii_case(name));
            found.map(|(_, value)| value.clone()).unwrap_or_else(|| panic!("{name} is missing"))
        };
        for name in ["USERPROFILE", "LOCALAPPDATA"] {
            assert!(std::path::Path::new(&value(name)).is_absolute(), "{name} is no full path");
        }
        assert!(value("SystemRoot").eq_ignore_ascii_case(&std::env::var("SystemRoot").unwrap()));
        // cargo gives these to the tests it runs.
        assert!(!variables.iter().any(|(name, _)| name.starts_with("CARGO_PKG_")), "a variable was inherited");
    }
}
