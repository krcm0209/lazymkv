//! The probe's Windows calls; every one lives in this module tree. Each `unsafe` block holds one call (or one read
//! through a pointer a call returned) and carries a `// SAFETY:` line; a handle is owned, and closes on drop, from the
//! moment a call returns it.
//!
//! One file an area: the files and their access lists (`files`), the process's own token, environment, handles and
//! policies (`token`), memory (`mem`), other processes (`proc`), the registry (`reg`), windows, the screen, the station
//! and the clipboard (`ui`), sockets, names, RPC and pipes (`net`) and the two COM brokers (`com`). The table's own
//! calls are in `table` and `station`.

use std::io::Write;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, SetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, Sleep};

use crate::probe::{Command, Report};

mod com;
mod files;
mod mem;
mod net;
mod proc;
mod reg;
pub(crate) mod station;
pub(crate) mod table;
mod token;
mod ui;

/// Runs one checked verb and gives its answer.
pub(crate) fn run(command: Command) -> Report {
    match command {
        Command::Read(p) => files::read(&p),
        Command::List(p) => files::list(&p),
        Command::Write(p) => files::write(&p),
        Command::Mark(p) => files::mark(&p),
        Command::Fill { path, mb, hold } => files::fill(&path, mb, hold),
        Command::Hardlink { src, dst } => files::hardlink(&src, &dst),
        Command::Mkdeep { dir, levels } => files::mkdeep(&dir, levels),
        Command::Make { path, kind } => files::make(&path, kind),
        Command::Loadlib(p) => files::loadlib(&p),
        Command::Ownimage { from, path } => files::ownimage(&from, &path),
        Command::Clear(p) => files::clear(&p),
        Command::Wdac(p) => files::wdac(&p),
        Command::Open(p) => files::open(&p),
        Command::Extend { path, mb } => files::space(&path, mb, false),
        Command::Allocate { path, mb } => files::space(&path, mb, true),
        Command::Connect { host, port } => net::connect(&host, &port),
        Command::ConnectRetry { host, port, seconds } => net::connect_retry(&host, &port, seconds),
        Command::Udp { host, port } => net::udp(&host, &port),
        Command::Udpask { host, port } => net::udpask(&host, &port),
        Command::Listen { port, seconds } => net::listen(port, seconds),
        Command::Resolve(name) => net::resolve(&name),
        Command::Dnsq(name) => net::dnsq(&name),
        Command::Rpc(endpoint) => net::rpc(&endpoint),
        Command::Pipe(path) | Command::Smbpipe(path) => net::pipe(&path),
        Command::Pipeserve { path, seconds, remote } => net::pipeserve(&path, seconds, remote),
        Command::Spawn(line) => proc::spawn(line),
        Command::Shellexec(tries) => proc::shellexec(&tries),
        Command::Openproc(target) => proc::openproc(target),
        Command::Com(broker) => com::com(broker),
        Command::Windows => ui::windows(),
        Command::Screen => ui::screen(),
        Command::Winsta => ui::winsta(),
        Command::Ownsta => ui::ownsta(),
        Command::Clip => ui::clip(),
        Command::Reg { hive, key } => reg::reg(hive, &key),
        Command::Regwrite { hive, key } => reg::regwrite(hive, &key),
        Command::Alloc(mb) => mem::alloc(mb),
        Command::Mapalloc { mb, notouch } => mem::mapalloc(mb, notouch),
        Command::Meminfo => mem::meminfo(),
        Command::Spin(seconds) => token::spin(seconds),
        Command::Handles => token::handles(),
        Command::Stdin => token::stdin(),
        Command::Token => token::token(),
        Command::Env(name) => token::env(&name),
        Command::Policies => token::policies(),
    }
}

/// An open kernel handle that nothing else owns, closed when dropped.
#[derive(Debug)]
pub(crate) struct Handle(HANDLE);

impl Handle {
    /// Takes ownership of `raw`, the result of a call that opens or makes something. None for the two values a call
    /// returns on a failure (null and `INVALID_HANDLE_VALUE`), so that no failed result is ever closed.
    ///
    /// # Safety
    /// `raw` is null, `INVALID_HANDLE_VALUE`, or an open handle that the caller owns and hands over: nothing else
    /// closes it.
    pub(crate) unsafe fn adopt(raw: HANDLE) -> Option<Handle> {
        if raw.is_null() || raw == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(Handle(raw))
        }
    }

    /// The raw value, for a call; the handle stays owned here.
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }

    /// Closes the handle; the error code when Windows did not take it back (the trial reports a failed close).
    pub(crate) fn close(self) -> Result<(), u32> {
        let raw = self.0;
        std::mem::forget(self);
        // SAFETY: `raw` was owned by the `Handle` just forgotten, so it is open and closed exactly once, here.
        if unsafe { CloseHandle(raw) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a `Handle` holds an open handle it owns (`adopt`), closed once, here; a failure to close leaves
        // nothing to undo.
        unsafe { CloseHandle(self.0) };
    }
}

/// The calling thread's last error code, read first after the call whose error it is.
pub(crate) fn last_error() -> u32 {
    // SAFETY: GetLastError takes nothing and reads the calling thread's last error.
    unsafe { GetLastError() }
}

/// Sets the calling thread's last error to 0, before a call that may fail without setting it.
pub(crate) fn clear_error() {
    // SAFETY: SetLastError takes a value and writes the calling thread's last error.
    unsafe { SetLastError(0) };
}

/// `code`, or `instead` when it is 0 (a call that failed without saying why).
pub(crate) fn or(code: u32, instead: u32) -> u32 {
    if code == 0 {
        instead
    } else {
        code
    }
}

/// This process's pseudo-handle, which needs no closing.
pub(crate) fn this_process() -> HANDLE {
    // SAFETY: GetCurrentProcess takes nothing and returns a constant pseudo-handle for the calling process.
    unsafe { GetCurrentProcess() }
}

/// Milliseconds since the system started.
pub(crate) fn now_ms() -> u64 {
    // SAFETY: GetTickCount64 takes nothing and returns a count.
    unsafe { GetTickCount64() }
}

/// Sleeps `ms` milliseconds.
pub(crate) fn sleep_ms(ms: u32) {
    // SAFETY: Sleep takes a count and only suspends the calling thread.
    unsafe { Sleep(ms) };
}

/// `units` with a terminating NUL, for a call that takes a string.
pub(crate) fn z(units: &[u16]) -> Vec<u16> {
    units.iter().copied().chain(std::iter::once(0)).collect()
}

/// `text` as UTF-16 units with a terminating NUL.
pub(crate) fn zs(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The units of a NUL-terminated buffer before its first NUL.
pub(crate) fn until_nul(buf: &[u16]) -> &[u16] {
    let end = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
    buf.get(..end).unwrap_or(buf)
}

/// Whether two strings of units are equal with the letters A to Z compared without their case (as the C library's
/// comparisons in the "C" locale compare).
pub(crate) fn same_ignoring_case(a: &[u16], b: &[u16]) -> bool {
    let lower = |u: u16| if (u16::from(b'A')..=u16::from(b'Z')).contains(&u) { u + 32 } else { u };
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| lower(*x) == lower(*y))
}

/// The probe's standard output: each write is one `WriteFile` on the standard output handle.
pub(crate) struct StandardOutput;

impl Write for StandardOutput {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        // SAFETY: GetStdHandle takes a constant and returns the process's handle (not owned here, never closed).
        let out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        if out.is_null() || out == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::from_raw_os_error(6));
        }
        let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        let mut wrote = 0u32;
        // SAFETY: `buf` holds at least `len` bytes and `wrote` receives the count; no overlapped structure (the
        // handle is used as it was opened).
        if unsafe { WriteFile(out, buf.as_ptr(), len, &mut wrote, std::ptr::null_mut()) } == 0 {
            return Err(std::io::Error::from_raw_os_error(last_error() as i32));
        }
        Ok(wrote as usize)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
