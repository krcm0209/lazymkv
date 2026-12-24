//! The few system settings and readings a run needs: where libraries are loaded from, the free space of a folder's
//! volume, the system's free commit, the user's local application data folder, and the clock.

use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_LocalAppData, SHGetKnownFolderPath};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, SetDllDirectoryW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_NAME};
use windows_sys::Win32::System::SystemInformation::{
    GetSystemWindowsDirectoryW, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};

use super::{failed, fs, hr_error, wide, Handle};
use crate::args::PATH_LIMIT;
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

/// The calling user's local application data folder, as the system names it (never read from the environment).
pub(crate) fn local_app_data() -> Result<String, Failure> {
    let mut p = null_mut();
    // SAFETY: the folder's id is a constant; a null token names the calling user; the call writes a path it allocated
    // with CoTaskMemAlloc to `p` (null on a failure), freed below.
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, 0, null_mut(), &mut p) };
    if hr < 0 || p.is_null() {
        // SAFETY: `p` is null or was allocated by the call, and is freed once, here; the call takes null.
        unsafe { CoTaskMemFree(p.cast()) };
        return Err(Failure { call: "SHGetKnownFolderPath", error: hr_error(hr) });
    }
    let mut n = 0usize;
    // SAFETY: the call wrote a NUL-terminated path to `p`; each read stays at or before its NUL, and the count stops
    // past the longest path accepted.
    while n <= PATH_LIMIT && unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    // SAFETY: `p` holds `n` readable units (counted above).
    let units = unsafe { std::slice::from_raw_parts(p, n) }.to_vec();
    // SAFETY: `p` was allocated by the call with CoTaskMemAlloc and is freed once, here, after its copy is taken.
    unsafe { CoTaskMemFree(p.cast()) };
    if n > PATH_LIMIT {
        return Err(Failure { call: "SHGetKnownFolderPath", error: ERROR_INSUFFICIENT_BUFFER });
    }
    String::from_utf16(&units).map_err(|_| Failure { call: "SHGetKnownFolderPath", error: ERROR_INVALID_NAME })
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
        let local = local_app_data().unwrap();
        assert!(fs::open_users_folder(&local).is_ok(), "the user's own folder was refused");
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
