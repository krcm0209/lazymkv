//! The files: reading, listing, writing, making, filling, linking, nesting, loading as an image, changing an access
//! list, opening a device, and taking space without a counted write.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    FreeLibrary, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_DIRECTORY, ERROR_DISK_FULL, ERROR_FILE_EXISTS,
    ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_NOT_ENOUGH_MEMORY, ERROR_NO_MORE_FILES, ERROR_READ_FAULT,
    ERROR_WRITE_FAULT, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CopyFileW, CreateDirectoryW, CreateFileW, CreateHardLinkW, DeleteFileW, FileAllocationInfo, FindClose,
    FindFirstFileW, FindNextFileW, GetFileAttributesW, ReadFile, SetEndOfFile, SetFileInformationByHandle,
    SetFilePointer, SetFilePointerEx, WriteFile, CREATE_ALWAYS, CREATE_NEW, FILE_ALLOCATION_INFO,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_BEGIN, FILE_CREATION_DISPOSITION, FILE_SHARE_DELETE,
    FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, INVALID_FILE_ATTRIBUTES, INVALID_SET_FILE_POINTER,
    OPEN_EXISTING, WIN32_FIND_DATAW, WRITE_DAC,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, LoadLibraryExW, DONT_RESOLVE_DLL_REFERENCES};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

use super::{last_error, now_ms, or, sleep_ms, z, Handle};
use crate::probe::{Marker, Report};

/// One MiB.
const MIB: u64 = 1024 * 1024;
/// How long `extend` and `allocate` keep their handle before closing it, so that a watcher can look.
const SPACE_HOLD_MS: u32 = 3000;
/// The longest path of the probe's own image, in units (the trial's buffer).
const SELF_UNITS: u32 = 260 * 4;
/// What `write` writes and reads back.
const PAYLOAD: [u8; 8] = *b"probe01\n";
/// What `hardlink` writes into the file it makes.
const MADE_UP: [u8; 8] = *b"made-up\n";
const SHARE_ALL: FILE_SHARE_MODE = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

/// `CreateFileW` of `path` (NUL-terminated) without a security descriptor or a template; the error code on failure.
fn create(
    path: &[u16],
    access: u32,
    share: FILE_SHARE_MODE,
    how: FILE_CREATION_DISPOSITION,
    flags: u32,
) -> Result<Handle, u32> {
    // SAFETY: `path` is NUL-terminated; no security attributes and no template are passed.
    let raw = unsafe { CreateFileW(path.as_ptr(), access, share, null(), how, flags, null_mut()) };
    // SAFETY: the handle CreateFileW returned is this function's alone (or a failure value, which adopt refuses).
    unsafe { Handle::adopt(raw) }.ok_or_else(last_error)
}

/// Writes all of `bytes` at the handle's position; the error code, or `short` when fewer bytes went.
fn write_all(h: &Handle, bytes: &[u8], short: u32) -> Result<(), u32> {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    let mut wrote = 0u32;
    // SAFETY: the handle is open for writing; `bytes` holds `len` bytes; `wrote` receives the count.
    if unsafe { WriteFile(h.raw(), bytes.as_ptr(), len, &mut wrote, null_mut()) } == 0 {
        return Err(or(last_error(), short));
    }
    if wrote != len {
        return Err(short);
    }
    Ok(())
}

/// Reads up to `buf.len()` bytes; the count read.
fn read_into(h: &Handle, buf: &mut [u8]) -> Result<u32, u32> {
    let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
    let mut got = 0u32;
    // SAFETY: the handle is open for reading; `buf` holds `len` writable bytes; `got` receives the count.
    if unsafe { ReadFile(h.raw(), buf.as_mut_ptr(), len, &mut got, null_mut()) } == 0 {
        return Err(last_error());
    }
    Ok(got)
}

/// Deletes the file `path` (NUL-terminated).
pub(super) fn delete(path: &[u16]) -> Result<(), u32> {
    // SAFETY: `path` is NUL-terminated.
    if unsafe { DeleteFileW(path.as_ptr()) } == 0 {
        return Err(last_error());
    }
    Ok(())
}

/// `read PATH`: open for reading and read one byte. Opening a folder this way is access denied even for an
/// administrator, which is not a containment's refusal: then the answer is 267 (is a folder).
pub(crate) fn read(path: &[u16]) -> Report {
    let p = z(path);
    let h = match create(&p, GENERIC_READ, SHARE_ALL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(ERROR_ACCESS_DENIED) => {
            // SAFETY: `p` is NUL-terminated.
            let attr = unsafe { GetFileAttributesW(p.as_ptr()) };
            if attr != INVALID_FILE_ATTRIBUTES && attr & FILE_ATTRIBUTE_DIRECTORY != 0 {
                return Report::fail(ERROR_DIRECTORY);
            }
            return Report::fail(ERROR_ACCESS_DENIED);
        }
        Err(e) => return Report::fail(e),
    };
    let mut one = [0u8; 1];
    if let Err(e) = read_into(&h, &mut one) {
        return Report::fail(e);
    }
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::fail(e),
    }
}

/// A search handle of `FindFirstFileW`, closed with `FindClose`.
struct Search(windows_sys::Win32::Foundation::HANDLE);

impl Search {
    fn close(self) -> Result<(), u32> {
        let raw = self.0;
        std::mem::forget(self);
        // SAFETY: `raw` was owned by the `Search` just forgotten and is closed once, here.
        if unsafe { FindClose(raw) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: the search handle is owned by this value and closed once, here.
        unsafe { FindClose(self.0) };
    }
}

/// Whether a found name is `.` or `..`.
fn dots(data: &WIN32_FIND_DATAW) -> bool {
    let name = super::until_nul(&data.cFileName);
    name == [u16::from(b'.')] || name == [u16::from(b'.'), u16::from(b'.')]
}

/// `list PATH`: the entries of a folder but `.` and `..`, counted.
pub(crate) fn list(path: &[u16]) -> Report {
    let mut pattern = path.to_vec();
    if !matches!(pattern.last(), Some(&u) if u == u16::from(b'\\') || u == u16::from(b'/')) {
        pattern.push(u16::from(b'\\'));
    }
    pattern.push(u16::from(b'*'));
    let pattern = z(&pattern);
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: `pattern` is NUL-terminated and `data` receives the first entry.
    let raw = unsafe { FindFirstFileW(pattern.as_ptr(), &mut data) };
    if raw == INVALID_HANDLE_VALUE {
        return Report::fail(last_error());
    }
    let search = Search(raw);
    let mut n = 0i64;
    loop {
        if !dots(&data) {
            n += 1;
        }
        // SAFETY: the search handle is open; `data` receives the next entry.
        if unsafe { FindNextFileW(search.0, &mut data) } == 0 {
            break;
        }
    }
    let e = last_error();
    if let Err(c) = search.close() {
        return Report::fail(c);
    }
    if e != ERROR_NO_MORE_FILES {
        return Report::fail(e);
    }
    Report::ok(Some(n))
}

/// `write DIR`: make `DIR\probe-<pid>-<ms>.tmp` (the call under test), write 8 bytes, read them back, close and
/// delete it. Once the file exists, every failure is `error <code> q=write|readback|close|delete`: a folder may let a
/// file be made yet refuse its deletion, and that is not a refused write.
pub(crate) fn write(dir: &[u16]) -> Report {
    // SAFETY: GetCurrentProcessId takes nothing and returns the id.
    let pid = unsafe { GetCurrentProcessId() };
    let mut path = dir.to_vec();
    if !matches!(path.last(), Some(&u) if u == u16::from(b'\\') || u == u16::from(b'/')) {
        path.push(u16::from(b'\\'));
    }
    path.extend(format!("probe-{pid}-{}.tmp", now_ms()).encode_utf16());
    let path = z(&path);
    let h = match create(&path, GENERIC_READ | GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    let fail_after = |h: Handle, e: u32, step: &str| {
        drop(h);
        let _ = delete(&path); // best effort: the step's failure is the answer
        Report::step(e, step)
    };
    if let Err(e) = write_all(&h, &PAYLOAD, ERROR_WRITE_FAULT) {
        return fail_after(h, e, "write");
    }
    // SAFETY: the handle is open; the move is to the start, with no high part.
    if unsafe { SetFilePointer(h.raw(), 0, null_mut(), FILE_BEGIN) } == INVALID_SET_FILE_POINTER {
        let e = or(last_error(), ERROR_READ_FAULT);
        return fail_after(h, e, "readback");
    }
    let mut back = [0u8; PAYLOAD.len()];
    match read_into(&h, &mut back) {
        Ok(got) if got as usize == back.len() && back == PAYLOAD => {}
        Ok(_) => return fail_after(h, ERROR_READ_FAULT, "readback"),
        Err(e) => return fail_after(h, or(e, ERROR_READ_FAULT), "readback"),
    }
    if let Err(e) = h.close() {
        let _ = delete(&path);
        return Report::step(e, "close");
    }
    match delete(&path) {
        Ok(()) => Report::ok(None),
        Err(e) => Report::step(e, "delete"),
    }
}

/// `mark PATH`: leave one line that says what this process is (`probe::mark_line`) in PATH, a file that is there
/// being replaced. The file is made before the facts are asked for, so that it tells of a program that got no further.
/// A failure is `error <code> q=create|write|close`.
pub(crate) fn mark(path: &[u16]) -> Report {
    let h = match create(&z(path), GENERIC_WRITE, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::step(e, "create"),
    };
    if let Err(e) = write_all(&h, super::token::mark_line().as_bytes(), ERROR_WRITE_FAULT) {
        return Report::step(e, "write");
    }
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::step(e, "close"),
    }
}

/// What is at a marker's path (NUL-terminated) now. Only a file that is not there is `Absent`: one that cannot be
/// opened or read (the program that writes it lets nobody else in until it is done) is there, unfinished.
pub(super) fn marker(path: &[u16]) -> Marker {
    let h = match create(path, GENERIC_READ, SHARE_ALL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(ERROR_FILE_NOT_FOUND) => return Marker::Absent,
        Err(_) => return Marker::Unfinished,
    };
    // far longer than any marker's line
    let mut buf = [0u8; 512];
    match read_into(&h, &mut buf) {
        Ok(got) => Marker::read(buf.get(..got as usize).unwrap_or(&buf)),
        Err(_) => Marker::Unfinished,
    }
}

/// `fill PATH MB [hold S]`: write MB MiB through one handle (PATH may name a stream, `x.bin:s`); with hold, keep the
/// handle S seconds before closing it. `n=` the MiB written, on a failure too.
pub(crate) fn fill(path: &[u16], mb: u64, hold: u64) -> Report {
    let mut chunk = Vec::new();
    if chunk.try_reserve_exact(MIB as usize).is_err() {
        return Report::fail(ERROR_NOT_ENOUGH_MEMORY);
    }
    chunk.resize(MIB as usize, b'x');
    let h = match create(&z(path), GENERIC_WRITE, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    let mut done = 0u64;
    while done < mb {
        if let Err(e) = write_all(&h, &chunk, ERROR_DISK_FULL) {
            return Report::fail_n(e, done as i64);
        }
        done += 1;
    }
    drop(chunk);
    if hold > 0 {
        sleep_ms((hold * 1000) as u32);
    }
    match h.close() {
        Ok(()) => Report::ok(Some(done as i64)),
        Err(e) => Report::fail_n(e, done as i64),
    }
}

/// `hardlink SRC DST`: make SRC with 8 bytes unless it exists (a failed making is an error, never a refusal), then
/// give it the second name DST.
pub(crate) fn hardlink(src: &[u16], dst: &[u16]) -> Report {
    let src = z(src);
    match create(&src, GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => {
            if let Err(e) = write_all(&h, &MADE_UP, ERROR_WRITE_FAULT) {
                return Report::error_only(e);
            }
            if let Err(e) = h.close() {
                return Report::error_only(e);
            }
        }
        Err(ERROR_FILE_EXISTS) => {}
        Err(e) => return Report::error_only(e),
    }
    let dst = z(dst);
    // SAFETY: both names are NUL-terminated; no security attributes are passed.
    if unsafe { CreateHardLinkW(dst.as_ptr(), src.as_ptr(), null()) } == 0 {
        return Report::fail(last_error());
    }
    Report::ok(None)
}

/// `mkdeep DIR LEVELS`: the folders DIR, DIR\d, DIR\d\d ... LEVELS deep (one already there counts); `n=` the levels
/// made.
pub(crate) fn mkdeep(dir: &[u16], levels: u64) -> Report {
    let mut path = dir.to_vec();
    for i in 0..levels {
        if i > 0 {
            path.extend("\\d".encode_utf16());
        }
        let p = z(&path);
        // SAFETY: `p` is NUL-terminated; no security attributes are passed.
        if unsafe { CreateDirectoryW(p.as_ptr(), null()) } == 0 {
            let e = last_error();
            if e != ERROR_ALREADY_EXISTS {
                return Report::fail_n(e, i as i64);
            }
        }
    }
    Report::ok(Some(levels as i64))
}

/// This program's own full path, NUL-terminated; the error code on failure.
pub(super) fn own_path() -> Result<Vec<u16>, u32> {
    let mut own = vec![0u16; SELF_UNITS as usize];
    // SAFETY: a null module names this program; `own` holds SELF_UNITS units.
    let n = unsafe { GetModuleFileNameW(null_mut(), own.as_mut_ptr(), SELF_UNITS) };
    if n == 0 {
        return Err(last_error());
    }
    if n >= SELF_UNITS {
        return Err(ERROR_INSUFFICIENT_BUFFER);
    }
    own.truncate(n as usize);
    own.push(0);
    Ok(own)
}

/// `loadlib PATH`: copy the probe's own image to PATH (a failed copy is an error, never a refusal), then load it as an
/// image without resolving its imports or running its entry point.
pub(crate) fn loadlib(path: &[u16]) -> Report {
    let own = match own_path() {
        Ok(p) => p,
        Err(e) => return Report::error_only(e),
    };
    let path = z(path);
    // SAFETY: both names are NUL-terminated; the copy fails if PATH exists.
    if unsafe { CopyFileW(own.as_ptr(), path.as_ptr(), 1) } == 0 {
        return Report::error_only(last_error());
    }
    // SAFETY: `path` is NUL-terminated; no file handle is passed; DONT_RESOLVE_DLL_REFERENCES maps the image without
    // running anything of it.
    let module = unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), DONT_RESOLVE_DLL_REFERENCES) };
    if module.is_null() {
        return Report::fail(last_error());
    }
    // SAFETY: `module` was loaded just above and is freed once, here.
    if unsafe { FreeLibrary(module) } == 0 {
        return Report::fail(last_error());
    }
    Report::ok(None)
}

/// `wdac PATH`: make the file (a failed making is an error), then open it again asking to change its access list.
pub(crate) fn wdac(path: &[u16]) -> Report {
    let p = z(path);
    match create(&p, GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL).map(Handle::close) {
        Ok(Ok(())) => {}
        Ok(Err(e)) | Err(e) => return Report::error_only(e),
    }
    let h = match create(&p, WRITE_DAC, SHARE_ALL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::fail(e),
    }
}

/// `open PATH`: open a file, a volume or a device for reading, and nothing more.
pub(crate) fn open(path: &[u16]) -> Report {
    let h = match create(&z(path), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, OPEN_EXISTING, 0) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::fail(e),
    }
}

/// `extend PATH MB` and `allocate PATH MB`: space taken without a counted write. Make the file (the call under test),
/// then move its end to MB MiB (`extend`) or set MB MiB aside with its end left at 0 (`allocate`), keep the handle
/// 3 s, and close it; the file is left. Every failure after the making is `error <code> q=<step>`.
pub(crate) fn space(path: &[u16], mb: u64, allocate: bool) -> Report {
    let h = match create(&z(path), GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    let size = (mb * MIB) as i64;
    if allocate {
        let info = FILE_ALLOCATION_INFO { AllocationSize: size };
        let len = std::mem::size_of::<FILE_ALLOCATION_INFO>() as u32;
        let at = (&info as *const FILE_ALLOCATION_INFO).cast();
        // SAFETY: the handle is open for writing; `at` is a FILE_ALLOCATION_INFO of `len` bytes.
        if unsafe { SetFileInformationByHandle(h.raw(), FileAllocationInfo, at, len) } == 0 {
            return Report::step(last_error(), "allocate");
        }
    } else {
        // SAFETY: the handle is open; the new position is not asked for.
        if unsafe { SetFilePointerEx(h.raw(), size, null_mut(), FILE_BEGIN) } == 0 {
            return Report::step(last_error(), "seek");
        }
        // SAFETY: the handle is open for writing.
        if unsafe { SetEndOfFile(h.raw()) } == 0 {
            return Report::step(last_error(), "end");
        }
    }
    sleep_ms(SPACE_HOLD_MS);
    match h.close() {
        Ok(()) => Report::ok(Some(mb as i64)),
        Err(e) => Report::step(e, "close"),
    }
}
