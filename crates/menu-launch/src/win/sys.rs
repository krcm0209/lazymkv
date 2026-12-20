//! The few system settings and readings a run needs: where libraries are loaded from, the free space of a folder's
//! volume, the system's free commit, and the clock.

use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, SetDllDirectoryW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows_sys::Win32::System::SystemInformation::{
    GetSystemWindowsDirectoryW, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};

use super::{failed, fs, wide, Handle};
use crate::line::Failure;

const MIB: u64 = 1024 * 1024;

/// The first thing a run does: no library is ever looked for in the current folder or along PATH, only in
/// System32 (the trial's two calls, in its order).
pub(crate) fn system_dlls_only() -> Result<(), Failure> {
    let empty = wide("");
    // SAFETY: `empty` is a NUL-terminated empty string that outlives the call; an empty string takes the current
    // folder out of the search order.
    if unsafe { SetDllDirectoryW(empty.as_ptr()) } == 0 {
        return Err(failed("SetDllDirectoryW"));
    }
    // SAFETY: the call takes flags only.
    if unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } == 0 {
        return Err(failed("SetDefaultDllDirectories"));
    }
    Ok(())
}

/// The free space, in MiB, that the caller may use on the volume of the open folder `folder` (the trial's figure:
/// the bytes free to the caller, read on the folder's final name).
pub(crate) fn free_mb(folder: &Handle) -> Result<u64, Failure> {
    let path = wide(&format!(r"\\?\{}\", fs::final_path(folder)?.trim_end_matches('\\')));
    let mut free = 0u64;
    // SAFETY: `path` is NUL-terminated, ends in a backslash as the call needs, and outlives it; the call writes the
    // caller's free bytes to `free`; the two other figures are not asked for.
    if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, null_mut(), null_mut()) } == 0 {
        return Err(failed("GetDiskFreeSpaceExW"));
    }
    Ok(free / MIB)
}

/// The system's free commit (the page file's available bytes), in MiB.
pub(crate) fn free_commit_mb() -> Result<u64, Failure> {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `status` is the structure the call fills, its length set as the call requires.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return Err(failed("GlobalMemoryStatusEx"));
    }
    Ok(status.ullAvailPageFile / MIB)
}

/// Windows' own folder (`SystemRoot`), as the system names it.
pub(crate) fn windows_folder() -> Result<String, Failure> {
    const UNITS: usize = 261;
    let mut buf = [0u16; UNITS];
    // SAFETY: `buf` holds UNITS units, the count passed; the call writes at most that many.
    let n = unsafe { GetSystemWindowsDirectoryW(buf.as_mut_ptr(), UNITS as u32) } as usize;
    if n == 0 {
        return Err(failed("GetSystemWindowsDirectoryW"));
    }
    if n >= UNITS {
        return Err(Failure { call: "GetSystemWindowsDirectoryW", error: ERROR_INSUFFICIENT_BUFFER });
    }
    String::from_utf16(&buf[..n])
        .map_err(|_| Failure { call: "GetSystemWindowsDirectoryW", error: ERROR_INSUFFICIENT_BUFFER })
}

/// Milliseconds since the system started.
pub(crate) fn ticks_ms() -> u64 {
    // SAFETY: the call takes nothing and returns a count.
    unsafe { GetTickCount64() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::fs::{open_folder, ROOT_ACCESS};
    use crate::win::scratch::Scratch;

    #[test]
    fn the_readings_answer() {
        let s = Scratch::new("sys");
        let folder = open_folder(&s.text(), ROOT_ACCESS).unwrap();
        assert!(free_mb(&folder).unwrap() > 0);
        assert!(free_commit_mb().unwrap() > 0);
        let windows = windows_folder().unwrap();
        assert!(windows.len() > 3 && windows.as_bytes()[1..3] == *b":\\", "{windows}");
        let a = ticks_ms();
        assert!(ticks_ms() >= a);
    }

    /// A smoke test of the two calls' success only: the search order they set is not observable from here.
    #[test]
    fn libraries_come_from_system32_only() {
        system_dlls_only().unwrap();
        system_dlls_only().unwrap();
    }
}
