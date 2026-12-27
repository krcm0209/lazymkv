//! Other processes: a child started directly, a child started by the shell, and opening a process by its id.

use std::ptr::{null, null_mut};

use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::{
    RtlNtStatusToDosError, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_INVALID_FUNCTION, ERROR_INVALID_HANDLE,
    ERROR_NOT_FOUND, WAIT_OBJECT_0, WAIT_TIMEOUT,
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
use super::{files, last_error, now_ms, or, sleep_ms, this_process, z, zs, Handle};
use crate::probe::{
    cmd_trace, shell_fields, whole, FirstCall, Marker, Report, ShellTries, Target, CHILD_BLOCKED, SHELL_UNTRIED,
};

/// How long `spawn` waits for its child, and `shellexec` for the shell's.
const SPAWN_WAIT_MS: u32 = 30_000;
const SHELL_WAIT_MS: u32 = 10_000;
/// The most `shellexec` waits in all, for both processes and then for both traces, well under the row's 40 s; the
/// most of it the traces may take; and how often they are looked for.
const SHELL_WAITS_MS: u64 = 25_000;
const MARK_WAIT_MS: u64 = 20_000;
const MARK_POLL_MS: u32 = 100;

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

/// The program `name` of the system folder, by its full path, NUL-terminated.
fn system_program(name: &str) -> Result<Vec<u16>, u32> {
    let mut buf = vec![0u16; 260 * 4];
    // SAFETY: `buf` holds its length in units.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize >= buf.len() {
        return Err(or(last_error(), ERROR_INVALID_FUNCTION));
    }
    buf.truncate(n as usize);
    buf.push(u16::from(b'\\'));
    buf.extend(zs(name));
    Ok(buf)
}

/// What one `ShellExecuteExW` answered: true or its error code, `hInstApp` as a number, and the process if one came
/// back.
struct ShellAnswer {
    said: Result<(), u32>,
    inst: usize,
    process: Option<Handle>,
}

/// Asks the shell for the program `file` (NUL-terminated) with `parameters` (NUL-terminated, if any), hidden, without
/// a user interface, synchronously, giving back the process.
fn shell_call(file: &[u16], parameters: Option<&[u16]>) -> ShellAnswer {
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpFile: file.as_ptr(),
        lpParameters: parameters.map_or(null(), <[u16]>::as_ptr),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: `sei` has its size set and points at NUL-terminated strings that outlive the call (or, for the
    // parameters, at nothing).
    let yes = unsafe { ShellExecuteExW(&mut sei) } != 0;
    let said = if yes { Ok(()) } else { Err(last_error()) };
    // SAFETY: a process handle ShellExecuteExW returned (SEE_MASK_NOCLOSEPROCESS) is this function's alone; the field
    // is null when none came back.
    let process = unsafe { Handle::adopt(sei.hProcess) };
    ShellAnswer { said, inst: sei.hInstApp as usize, process }
}

/// `shellexec PATH`: three calls of the shell, one after the other, all alike but for the program: first the system's
/// `cmd.exe`, which leaves the file `PATH.cmd`; then this same program with `mark "PATH"`, which leaves the file PATH
/// and says in it whether it was contained; last a program that does not exist. The line is
///
/// ```text
/// PROBE shellexec <answer> mark=<state> inst=<n> cmd=<ok|code> cmd_handle=<0|1> cmd_mark=<0|1|bad> ghost=<ok|code|?>
///     init=0x<hresult>
/// ```
///
/// (one line) always in this order. The answer, `mark` and `inst` are the second call's. The answer: `refused` for
/// ShellExecuteExW's own 5 or 367 only, `error <code>` for its other failures (both with `started=1` should a process
/// have come back all the same); `ok 0 n=0` when the process ended with 0 in time; `ok 0 started=1
/// q=handle|wait|exitcode|exit` when the call said yes and gave back no process, or a step after it failed. The
/// marker's state (`probe::Marker`): `mark=0` no file, `mark=1 m_appcontainer=<0|1|?> m_integrity=<word|?>
/// m_job=<0|1|?>` the started program's own facts, `mark=bad` a file without that whole line. `inst` is the call's
/// `hInstApp`. `cmd`, `cmd_handle` and `cmd_mark` are the first call: its answer, whether a process came back, and
/// its trace (`probe::cmd_trace`). `ghost` is the last call's answer (`?` when its program could not be named).
///
/// Each process that came back is waited for, 10 s at most; then both files are looked for, for as long as a call that
/// said yes has left no whole line, 20 s at most; all these waits together stay within 25 s. A file that is there
/// before the calls is deleted; when that fails (`error <code> q=stale`), or a program cannot be named (`q=path`), the
/// shell is not called and the fields `mark` to `ghost` are all `-`. COM is entered before all of it, as the call's
/// documentation asks; a refused entry does not end the verb (the call may still start the program without it) and
/// every answer says how it went, `init=`.
pub(crate) fn shellexec(tries: &ShellTries) -> Report {
    let (_apartment, init) = match Apartment::enter(COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) {
        Ok(a) => (Some(a), 0),
        Err(hr) => (None, hr as u32),
    };
    shell_start(tries).and(&format!("init=0x{init:08x}"))
}

/// The calls and what they left, inside the apartment `shellexec` entered (or without one).
fn shell_start(tries: &ShellTries) -> Report {
    let untried = |e: u32, step: &str| Report::step(or(e, ERROR_INVALID_FUNCTION), step).and(SHELL_UNTRIED);
    let (mark, cmd_mark) = (z(&tries.mark), z(&tries.cmd_mark));
    for path in [&mark, &cmd_mark] {
        match files::delete(path) {
            Ok(()) | Err(ERROR_FILE_NOT_FOUND) => {}
            Err(e) => return untried(e, "stale"),
        }
    }
    let (cmd, own) = match (system_program("cmd.exe"), files::own_path()) {
        (Ok(cmd), Ok(own)) => (cmd, own),
        (Err(e), _) | (_, Err(e)) => return untried(e, "path"),
    };
    let mut left = SHELL_WAITS_MS;
    let mut ended = |process: &Handle| {
        let from = now_ms();
        let end = wait_exit(process, u64::from(SHELL_WAIT_MS).min(left) as u32);
        left = left.saturating_sub(now_ms() - from);
        end
    };

    let first = shell_call(&cmd, Some(&z(&tries.cmd_parameters)));
    if let Some(process) = &first.process {
        let _ = ended(process); // how it ended is not asked: that there was one is the answer
    }

    let call = shell_call(&own, Some(&z(&tries.parameters)));
    let end = call.process.as_ref().map(&mut ended);
    let started = |step: &str| Report::ok_with(None, format!("started=1 q={step}"));
    let failed = |e: u32| {
        if e == ERROR_ACCESS_DENIED || e == CHILD_BLOCKED {
            Report::refused(e)
        } else {
            Report::error_only(or(e, ERROR_INVALID_FUNCTION))
        }
    };
    let answer = match (call.said, end) {
        (Err(e), None) => failed(e),
        (Err(e), Some(_)) => failed(e).and("started=1"),
        (Ok(()), None) => started("handle"),
        (Ok(()), Some(Ok(0))) => Report::ok(Some(0)),
        (Ok(()), Some(Ok(_))) => started("exit"),
        (Ok(()), Some(Err((_, step)))) => started(step),
    };

    let until = now_ms() + MARK_WAIT_MS.min(left);
    let (marker, trace) = loop {
        let (marker, trace) = (files::found(&mark), files::found(&cmd_mark));
        let coming = |said: Result<(), u32>, found: &Option<Vec<u8>>| said.is_ok() && !whole(found.as_deref());
        let wait = coming(call.said, &marker) || coming(first.said, &trace);
        if !wait || now_ms() >= until {
            break (marker, trace);
        }
        sleep_ms(MARK_POLL_MS);
    };
    let first = FirstCall { said: first.said, handle: first.process.is_some(), trace: cmd_trace(trace.as_deref()) };

    let ghost = match system_program("lazymkv-no-such-program.exe") {
        Ok(p) => shell_call(&p, None).said.map_or_else(|e| e.to_string(), |()| "ok".into()),
        Err(_) => "?".into(),
    };
    answer.and(&shell_fields(&Marker::of(marker.as_deref()), call.inst, &first, &ghost))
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
