//! Memory: private memory committed and touched, page-file-backed sections, and the system's free commit.
//!
//! What a verb takes is given back before it returns (the trial's kept it until the process ended): the line is
//! written after, and must not need memory that the verb itself has taken. A watcher has seen it by then; `mapalloc
//! notouch` holds what it made 5 s for that.

use std::ffi::c_void;
use std::ptr::null;

use windows_sys::Win32::Foundation::{ERROR_NOT_ENOUGH_MEMORY, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, VirtualAlloc, VirtualFree, FILE_MAP_WRITE,
    MEMORY_MAPPED_VIEW_ADDRESS, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::{last_error, or, sleep_ms, Handle};
use crate::probe::Report;

const MIB: usize = 1024 * 1024;
/// The step of both verbs: 16 MiB.
const STEP: usize = 16 * MIB;
const PAGE: usize = 4096;
/// How long `mapalloc notouch` holds what it made before it answers, on success and on failure alike.
const MAPALLOC_HOLD_MS: u32 = 5000;

/// A reserved range, released when dropped.
struct Reserved(*mut c_void);

impl Reserved {
    fn release(self) -> Result<(), u32> {
        let p = self.0;
        std::mem::forget(self);
        // SAFETY: `p` is the base of a range this value reserved, released once, here.
        if unsafe { VirtualFree(p, 0, MEM_RELEASE) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }
}

impl Drop for Reserved {
    fn drop(&mut self) {
        // SAFETY: as in `release`; a failure leaves nothing to undo.
        unsafe { VirtualFree(self.0, 0, MEM_RELEASE) };
    }
}

/// Writes one byte in each page of `len` bytes from `p`, so that the memory is really taken.
///
/// # Safety
/// `p` to `p + len` is committed, writable memory of this process.
unsafe fn touch(p: *mut u8, len: usize) {
    for i in (0..len).step_by(PAGE) {
        // SAFETY: the caller's promise covers every page of the range.
        unsafe { p.add(i).write_volatile(1) };
    }
}

/// `alloc MB`: reserve MB MiB, then commit and touch it 16 MiB at a time; `n=` the MiB committed and touched when it
/// stopped.
pub(crate) fn alloc(mb: u64) -> Report {
    let bytes = mb as usize * MIB;
    // SAFETY: a fresh range is asked for; nothing is passed but sizes and flags.
    let p = unsafe { VirtualAlloc(null(), bytes, MEM_RESERVE, PAGE_READWRITE) };
    if p.is_null() {
        return Report::fail_n(last_error(), 0);
    }
    let range = Reserved(p);
    let mut done = 0usize;
    while done < bytes {
        let len = (bytes - done).min(STEP);
        // SAFETY: `p + done` to `p + done + len` lies inside the range reserved above.
        let at = unsafe { range.0.cast::<u8>().add(done) };
        // SAFETY: the part asked for lies inside the reserved range.
        if unsafe { VirtualAlloc(at.cast(), len, MEM_COMMIT, PAGE_READWRITE) }.is_null() {
            let e = last_error();
            drop(range);
            return Report::fail_n(e, (done / MIB) as i64);
        }
        // SAFETY: the part was committed read-write just above.
        unsafe { touch(at, len) };
        done += len;
    }
    match range.release() {
        Ok(()) => Report::ok(Some(mb as i64)),
        Err(e) => Report::fail_n(e, mb as i64),
    }
}

/// A mapped view, unmapped when dropped.
struct View(MEMORY_MAPPED_VIEW_ADDRESS);

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: the view was mapped by this value and is unmapped once, here.
        unsafe { UnmapViewOfFile(self.0) };
    }
}

/// A section of 16 MiB backed by the page file, its handle owned; its whole commit is charged when it is made.
fn section() -> Result<Handle, u32> {
    // SAFETY: no file (INVALID_HANDLE_VALUE asks for the page file), no security attributes, no name.
    let raw = unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, null(), PAGE_READWRITE, 0, STEP as u32, null()) };
    // SAFETY: the section's handle is this function's alone (or null, which adopt refuses).
    unsafe { Handle::adopt(raw) }.ok_or_else(last_error)
}

/// `mapalloc MB [notouch]`: sections of 16 MiB backed by the page file, mapped and touched, until MB MiB; `n=` the MiB
/// reached. With notouch they are only made (their commit charged to the system), never mapped, and what was made is
/// held 5 s before the answer, on success and on failure alike.
pub(crate) fn mapalloc(mb: u64, notouch: bool) -> Report {
    let count = (mb / 16) as usize + 1;
    let mut kept: Vec<(Handle, Option<View>)> = Vec::new();
    if kept.try_reserve_exact(count).is_err() {
        return Report::fail(ERROR_NOT_ENOUGH_MEMORY);
    }
    let mut done = 0u64;
    if notouch {
        let mut e = 0;
        while done < mb {
            match section() {
                Ok(s) => kept.push((s, None)),
                Err(c) => {
                    e = c;
                    break;
                }
            }
            done += 16;
        }
        sleep_ms(MAPALLOC_HOLD_MS);
        drop(kept);
        if done < mb {
            return Report::fail_n(or(e, ERROR_NOT_ENOUGH_MEMORY), done as i64);
        }
        return Report::ok(Some(done as i64));
    }
    while done < mb {
        let s = match section() {
            Ok(s) => s,
            Err(e) => {
                drop(kept);
                return Report::fail_n(e, done as i64);
            }
        };
        // SAFETY: the section is open; the whole of it is mapped for writing.
        let view = unsafe { MapViewOfFile(s.raw(), FILE_MAP_WRITE, 0, 0, STEP) };
        if view.Value.is_null() {
            let e = last_error();
            drop(s);
            drop(kept);
            return Report::fail_n(e, done as i64);
        }
        let view = View(view);
        // SAFETY: the view is STEP bytes of the section, mapped for writing just above.
        unsafe { touch(view.0.Value.cast(), STEP) };
        kept.push((s, Some(view)));
        done += 16;
    }
    drop(kept);
    Report::ok(Some(done as i64))
}

/// `meminfo`: the system's free commit (what more the page file and memory can back), in MiB.
pub(crate) fn meminfo() -> Report {
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `status` is a MEMORYSTATUSEX with its length set.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return Report::error_only(last_error());
    }
    Report::ok(Some((status.ullAvailPageFile / MIB as u64) as i64))
}
