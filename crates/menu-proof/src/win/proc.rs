//! Other processes: a child started directly, a child started by the shell, and opening a process by its id.

use std::ptr::{null, null_mut};

use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::{
    RtlNtStatusToDosError, ERROR_ACCESS_DENIED, ERROR_INVALID_FUNCTION, ERROR_INVALID_HANDLE, ERROR_NOT_FOUND,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_BASIC_INFORMATION,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW,
};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

use super::com::Apartment;
use super::{last_error, or, this_process, zs, Handle};
use crate::probe::{Report, Target, CHILD_BLOCKED};

/// How long `spawn` waits for its child, and `shellexec` for the shell's.
const SPAWN_WAIT_MS: u32 = 30_000;
const SHELL_WAIT_MS: u32 = 10_000;

/// Waits for `process` up to `ms`, ending it if it outlives the wait; its exit code, or the wait's error code
/// (`WAIT_TIMEOUT`, 258, when it outlived the wait) with the step that failed.
fn wait_exit(process: &Handle, ms: u32) -> Result<u32, (u32, &'static str)> {
    // SAFETY: the process handle is open with SYNCHRONIZE.
    let w = unsafe { WaitForSingleObject(process.raw(), ms) };
    if w != WAIT_OBJECT_0 {
        let e = if w == WAIT_TIMEOUT { WAIT_TIMEOUT } else { last_error() };
        // SAFETY: the process handle is open; ending a child that outlived its limit (the timeout is the answer).
        unsafe { TerminateProcess(process.raw(), 1) };
        return Err((e, "wait"));
    }
    let mut code = 0u32;
    // SAFETY: the process handle is open with query access; `code` receives the exit code.
    if unsafe { GetExitCodeProcess(process.raw(), &mut code) } == 0 {
        return Err((last_error(), "exitcode"));
    }
    Ok(code)
}

/// `spawn PROGRAM`: start PROGRAM with the command line made for it (`probe::spawn_line`) and wait 30 s. The
/// child-process ban's 367 reads refused; a child that ran but did not exit 0 is an error with its exit code.
///
/// The child is given no standard handles (`STARTF_USESTDHANDLES` with all three null): without that flag a console
/// child is given this process's own standard handles even though nothing is inherited, and a child probe's own line
/// (`spin`) would follow this one on the same standard output. A child probe whose line cannot be written still
/// exits 0, so a child that really ran still answers ok.
pub(crate) fn spawn(mut line: Vec<u16>) -> Report {
    line.push(0);
    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESTDHANDLES,
        hStdInput: null_mut(),
        hStdOutput: null_mut(),
        hStdError: null_mut(),
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: the command line is NUL-terminated and writable, as CreateProcessW needs; nothing is inherited; the
    // start-up information has its size set and three null standard handles; `pi` receives the handles.
    let ok = unsafe {
        CreateProcessW(null(), line.as_mut_ptr(), null(), null(), 0, 0, null(), null(), &si, &mut pi)
    };
    if ok == 0 {
        let e = last_error();
        if e == CHILD_BLOCKED {
            return Report::refused(e);
        }
        return Report::fail(e);
    }
    // SAFETY: both handles CreateProcessW returned are this function's alone.
    let (process, _thread) = unsafe { (Handle::adopt(pi.hProcess), Handle::adopt(pi.hThread)) };
    let Some(process) = process else {
        return Report::fail(ERROR_INVALID_HANDLE);
    };
    match wait_exit(&process, SPAWN_WAIT_MS) {
        Ok(0) => Report::ok(None),
        Ok(code) => Report::error_only(code),
        // the child had started: a failed wait is never the ban's (or an access denied's) refusal
        Err((e, step)) => Report::step(e, step),
    }
}

/// The system folder's `cmd.exe`, NUL-terminated (the trial's named the usual one by its drive).
fn system_cmd() -> Result<Vec<u16>, u32> {
    let mut buf = vec![0u16; 260 * 4];
    // SAFETY: `buf` holds its length in units.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize >= buf.len() {
        return Err(or(last_error(), ERROR_INVALID_FUNCTION));
    }
    buf.truncate(n as usize);
    buf.extend("\\cmd.exe".encode_utf16());
    buf.push(0);
    Ok(buf)
}

/// `shellexec`: the shell starts the system's `cmd.exe /c exit 0`, hidden, without a user interface, synchronously,
/// giving back the process. Only ShellExecuteExW's own 5 or 367 reads refused; ok `n=0` when the process ended with
/// 0 within 10 s. Once the call returned true the program was started, so the answer is ok whatever came after:
/// `ok 0 started=1 q=handle|wait|exitcode|exit` when a later step failed. A failure to name `cmd.exe` is
/// `error <code> q=path`. COM is entered first, as the call's documentation asks; a refused entry does not end the
/// verb (the call may still start the program without it) and every answer says how it went, `init=0x<hresult>`.
pub(crate) fn shellexec() -> Report {
    let (_apartment, init) = match Apartment::enter(COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) {
        Ok(a) => (Some(a), 0),
        Err(hr) => (None, hr as u32),
    };
    shell_start().and(&format!("init=0x{init:08x}"))
}

/// The start itself, inside the apartment `shellexec` entered (or without one).
fn shell_start() -> Report {
    let started = |step: &str| Report::ok_with(None, format!("started=1 q={step}"));
    let file = match system_cmd() {
        Ok(f) => f,
        Err(e) => return Report::step(e, "path"),
    };
    let parameters = zs("/c exit 0");
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpFile: file.as_ptr(),
        lpParameters: parameters.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: `sei` has its size set and points at two NUL-terminated strings that outlive the call.
    if unsafe { ShellExecuteExW(&mut sei) } == 0 {
        let e = last_error();
        if e == ERROR_ACCESS_DENIED || e == CHILD_BLOCKED {
            return Report::refused(e);
        }
        return Report::error_only(or(e, ERROR_INVALID_FUNCTION));
    }
    // SAFETY: the process handle ShellExecuteExW returned (SEE_MASK_NOCLOSEPROCESS) is this function's alone.
    let Some(process) = (unsafe { Handle::adopt(sei.hProcess) }) else {
        return started("handle");
    };
    match wait_exit(&process, SHELL_WAIT_MS) {
        Ok(0) => Report::ok(Some(0)),
        Ok(_) => started("exit"),
        Err((_, step)) => started(step),
    }
}

/// `openproc PID|parent`: open a process for the least query access. `parent` takes the parent's id from this
/// process's own basic information (no list of other processes); failing to find it is `error <code> q=parent`.
pub(crate) fn openproc(target: Target) -> Report {
    let pid = match target {
        Target::Id(pid) => pid,
        Target::Parent => {
            let mut pbi = PROCESS_BASIC_INFORMATION::default();
            let mut got = 0u32;
            let len = std::mem::size_of::<PROCESS_BASIC_INFORMATION>() as u32;
            let at = (&mut pbi as *mut PROCESS_BASIC_INFORMATION).cast();
            // SAFETY: the pseudo-handle names this process; `at` receives `len` bytes of basic information.
            let st = unsafe { NtQueryInformationProcess(this_process(), ProcessBasicInformation, at, len, &mut got) };
            if st < 0 {
                // SAFETY: RtlNtStatusToDosError takes a status and returns a code.
                return Report::step(unsafe { RtlNtStatusToDosError(st) }, "parent");
            }
            if pbi.InheritedFromUniqueProcessId == 0 {
                return Report::step(ERROR_NOT_FOUND, "parent");
            }
            pbi.InheritedFromUniqueProcessId as u32
        }
    };
    // SAFETY: OpenProcess takes an access, no inheritance and an id; it returns a handle or null.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    // SAFETY: the handle OpenProcess returned is this function's alone (or null, which adopt refuses).
    let Some(h) = (unsafe { Handle::adopt(raw) }) else {
        return Report::fail(last_error());
    };
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::fail(e),
    }
}
