//! What the process itself holds and is: its token, an environment variable, the handles it was started with, its
//! standard input, its mitigation policies, and a wait.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_ENVVAR_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_DATA, ERROR_INVALID_HANDLE,
    ERROR_INVALID_SID, HANDLE, INVALID_HANDLE_VALUE, UNICODE_STRING,
};
use windows_sys::Win32::Security::{
    CreateWellKnownSid, EqualSid, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation,
    TokenCapabilities, TokenGroups, TokenIntegrityLevel, TokenIsAppContainer, TokenIsLessPrivilegedAppContainer,
    TokenPrivileges, TokenSecurityAttributes, WinBuiltinAdministratorsSid, SECURITY_MAX_SID_SIZE, SID_AND_ATTRIBUTES,
    TOKEN_GROUPS, TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetFileInformationByHandle, GetFileType, GetFinalPathNameByHandleW, ReadFile,
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS, FILE_NAME_NORMALIZED,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_CHAR, FILE_TYPE_DISK,
    FILE_TYPE_PIPE, OPEN_EXISTING, VOLUME_NAME_DOS,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCurrentDirectoryW, GetEnvironmentVariableW};
use windows_sys::Win32::System::SystemServices::SE_GROUP_ENABLED;
use windows_sys::Win32::System::Threading::{
    GetProcessMitigationPolicy, OpenProcessToken, ProcessChildProcessPolicy, ProcessExtensionPointDisablePolicy,
    ProcessImageLoadPolicy, PROCESS_MITIGATION_POLICY,
};

use super::{clear_error, last_error, now_ms, or, same_ignoring_case, sleep_ms, this_process, until_nul, z, zs, Handle};
use crate::probe::Report;

/// `spin SECONDS`: wait, 250 ms at a time.
pub(crate) fn spin(seconds: u64) -> Report {
    let end = now_ms() + seconds * 1000;
    loop {
        let t = now_ms();
        if t >= end {
            break;
        }
        sleep_ms((end - t).min(250) as u32);
    }
    Report::ok(None)
}

/// `stdin`: read standard input to its end; `n=` the bytes.
pub(crate) fn stdin() -> Report {
    // SAFETY: GetStdHandle takes a constant and returns the process's handle (not owned here, never closed).
    let h = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    if h.is_null() || h == INVALID_HANDLE_VALUE {
        return Report::fail(ERROR_INVALID_HANDLE);
    }
    let mut buf = vec![0u8; 65536];
    let mut n = 0i64;
    loop {
        let mut got = 0u32;
        // SAFETY: `h` is the standard input handle; `buf` holds its length in bytes; `got` receives the count.
        if unsafe { ReadFile(h, buf.as_mut_ptr(), buf.len() as u32, &mut got, null_mut()) } == 0 {
            let e = last_error();
            if e == ERROR_BROKEN_PIPE {
                break; // the writer closed: the end of the input
            }
            return Report::fail(e);
        }
        if got == 0 {
            break;
        }
        n += i64::from(got);
    }
    Report::ok(Some(n))
}

/// `env NAME`: the value's length (never the value) and whether it is the working folder or below it, letters A to Z
/// compared without their case.
pub(crate) fn env(name: &[u16]) -> Report {
    const UNITS: u32 = 32768;
    let name = z(name);
    let mut value = vec![0u16; UNITS as usize];
    clear_error();
    // SAFETY: `name` is NUL-terminated and `value` holds UNITS units.
    let n = unsafe { GetEnvironmentVariableW(name.as_ptr(), value.as_mut_ptr(), UNITS) };
    if n == 0 {
        return Report::fail(or(last_error(), ERROR_ENVVAR_NOT_FOUND));
    }
    if n >= UNITS {
        return Report::fail(ERROR_INSUFFICIENT_BUFFER);
    }
    let mut cwd = vec![0u16; UNITS as usize];
    // SAFETY: `cwd` holds UNITS units.
    let c = unsafe { GetCurrentDirectoryW(UNITS, cwd.as_mut_ptr()) };
    if c == 0 {
        return Report::fail(last_error());
    }
    if c >= UNITS {
        return Report::fail(ERROR_INSUFFICIENT_BUFFER);
    }
    let value = until_nul(&value);
    let mut cwd = until_nul(&cwd);
    while cwd.len() > 3 && cwd.last() == Some(&u16::from(b'\\')) {
        cwd = cwd.get(..cwd.len() - 1).unwrap_or(cwd);
    }
    let inside = value.get(..cwd.len()).is_some_and(|head| same_ignoring_case(head, cwd))
        && matches!(value.get(cwd.len()), None | Some(&0x5C));
    Report::ok_with(Some(i64::from(n)), format!("inside={}", u8::from(inside)))
}

/// What is known of the working folder: its identity when its handle may be read, and its final path.
struct WorkingFolder {
    info: Option<BY_HANDLE_FILE_INFORMATION>,
    path: Vec<u16>,
}

/// The longest final path read, in units (the trial's buffer).
const PATH_UNITS: u32 = 260 * 4;

/// The final path of `h`, empty when it cannot be read.
fn final_path(h: HANDLE) -> Vec<u16> {
    let mut buf = vec![0u16; PATH_UNITS as usize];
    let flags = FILE_NAME_NORMALIZED | VOLUME_NAME_DOS;
    // SAFETY: `h` is a handle value (an invalid one only fails); `buf` holds PATH_UNITS units.
    let n = unsafe { GetFinalPathNameByHandleW(h, buf.as_mut_ptr(), PATH_UNITS, flags) };
    if n == 0 || n >= PATH_UNITS {
        return Vec::new();
    }
    buf.truncate(n as usize);
    buf
}

/// The identity of the file or folder behind `h`, when the handle may be read.
fn identity(h: HANDLE) -> Option<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `h` is a handle value (an invalid one only fails); `info` receives the answer.
    (unsafe { GetFileInformationByHandle(h, &mut info) } != 0).then_some(info)
}

/// Whether `h` is the process's own handle on its working folder: the same volume and file index when `h` may be
/// read; else (the system opens that handle with traverse access only, which cannot be read) the same final path.
fn is_working_folder(h: HANDLE, wf: &WorkingFolder) -> bool {
    if let Some(cw) = &wf.info {
        if let Some(hi) = identity(h) {
            return hi.dwVolumeSerialNumber == cw.dwVolumeSerialNumber
                && hi.nFileIndexHigh == cw.nFileIndexHigh
                && hi.nFileIndexLow == cw.nFileIndexLow
                && hi.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
        }
    }
    if wf.path.is_empty() {
        return false;
    }
    let hp = final_path(h);
    !hp.is_empty() && same_ignoring_case(&hp, &wf.path)
}

/// `handles`: the file, pipe and character handles open at start beyond the three standard ones, found by walking the
/// handle values 4 to 0x20000. The one handle on the working folder is reported apart (`cwd=1`) and not counted.
pub(crate) fn handles() -> Report {
    let dot = zs(".");
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let (access, flags) = (FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS);
    // SAFETY: `dot` is NUL-terminated; no security attributes and no template are passed.
    let raw = unsafe { CreateFileW(dot.as_ptr(), access, share, null(), OPEN_EXISTING, flags, null_mut()) };
    let mut wf = WorkingFolder { info: None, path: Vec::new() };
    // SAFETY: the handle CreateFileW returned is this function's alone (or a failure value, which adopt refuses).
    if let Some(c) = unsafe { Handle::adopt(raw) } {
        wf.info = identity(c.raw());
        wf.path = final_path(c.raw());
        if let Err(e) = c.close() {
            return Report::fail(e);
        }
    }
    let standard = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| {
        // SAFETY: GetStdHandle takes a constant and returns the process's handle (not owned here, never closed).
        unsafe { GetStdHandle(which) }
    });
    let (mut disk, mut chr, mut pipe) = (0i64, 0i64, 0i64);
    let mut skipped = false;
    for v in (4usize..=0x20000).step_by(4) {
        let h = v as HANDLE;
        clear_error();
        // SAFETY: GetFileType only asks about the value; a value that is no handle of a file kind answers unknown.
        let kind = unsafe { GetFileType(h) };
        if kind != FILE_TYPE_DISK && kind != FILE_TYPE_CHAR && kind != FILE_TYPE_PIPE {
            continue;
        }
        if standard.contains(&h) {
            continue;
        }
        if kind == FILE_TYPE_DISK && !skipped && is_working_folder(h, &wf) {
            skipped = true;
            continue;
        }
        match kind {
            FILE_TYPE_DISK => disk += 1,
            FILE_TYPE_CHAR => chr += 1,
            _ => pipe += 1,
        }
    }
    let extra = format!("disk={disk} char={chr} pipe={pipe} cwd={}", u8::from(skipped));
    Report::ok_with(Some(disk + chr + pipe), extra)
}

/// `policies`: three of the process's own mitigation policies, each one DWORD of bit fields in Microsoft's winnt.h
/// (`PROCESS_MITIGATION_*_POLICY`): no child process (`NoChildProcessCreation`, bit 0), extension points disabled
/// (`DisableExtensionPoints`, bit 0), no remote image (`NoRemoteImages`, bit 0) and no image of a low label
/// (`NoLowMandatoryLabelImages`, bit 1). A policy that cannot be read is `error <code> q=child|extension|image`.
pub(crate) fn policies() -> Report {
    let read = |which: PROCESS_MITIGATION_POLICY| {
        let mut flags = 0u32;
        // SAFETY: the pseudo-handle names this process; `flags` is the policy's four bytes, the length passed.
        let ok = unsafe { GetProcessMitigationPolicy(this_process(), which, (&mut flags as *mut u32).cast(), 4) };
        if ok == 0 {
            Err(last_error())
        } else {
            Ok(flags)
        }
    };
    let child = match read(ProcessChildProcessPolicy) {
        Ok(f) => f,
        Err(e) => return Report::step(e, "child"),
    };
    let extension = match read(ProcessExtensionPointDisablePolicy) {
        Ok(f) => f,
        Err(e) => return Report::step(e, "extension"),
    };
    let image = match read(ProcessImageLoadPolicy) {
        Ok(f) => f,
        Err(e) => return Report::step(e, "image"),
    };
    let bit = |flags: u32, at: u32| (flags >> at) & 1;
    let extra = format!(
        "child={} extension={} remote={} lowlabel={}",
        bit(child, 0),
        bit(extension, 0),
        bit(image, 0),
        bit(image, 1)
    );
    Report::ok_with(None, extra)
}

/// A token information buffer, aligned for the structures it holds.
struct Info {
    words: Vec<u64>,
}

impl Info {
    fn ptr(&self) -> *const c_void {
        self.words.as_ptr().cast()
    }
}

/// One class of the token's information, asked for its size first; the error code on failure.
fn info(token: &Handle, class: TOKEN_INFORMATION_CLASS) -> Result<Info, u32> {
    let mut need = 0u32;
    clear_error();
    // SAFETY: the token is open with TOKEN_QUERY; a null buffer of length 0 asks only for the size, written to `need`.
    let ok = unsafe { GetTokenInformation(token.raw(), class, null_mut(), 0, &mut need) };
    let e = last_error();
    if ok != 0 || e != ERROR_INSUFFICIENT_BUFFER {
        return Err(or(e, ERROR_INVALID_DATA));
    }
    let mut words = Vec::new();
    if words.try_reserve_exact((need as usize).div_ceil(8)).is_err() {
        return Err(windows_sys::Win32::Foundation::ERROR_NOT_ENOUGH_MEMORY);
    }
    words.resize((need as usize).div_ceil(8), 0u64);
    let len = (words.len() * 8) as u32;
    // SAFETY: the token is open with TOKEN_QUERY; `words` holds `len` bytes, at least `need`.
    if unsafe { GetTokenInformation(token.raw(), class, words.as_mut_ptr().cast(), len, &mut need) } == 0 {
        return Err(last_error());
    }
    Ok(Info { words })
}

/// One DWORD of the token's information (the two yes-or-no classes).
fn flag(token: &Handle, class: TOKEN_INFORMATION_CLASS) -> Result<u32, u32> {
    let mut value = 0u32;
    let mut got = 0u32;
    // SAFETY: the token is open with TOKEN_QUERY; `value` is four bytes, the length passed.
    if unsafe { GetTokenInformation(token.raw(), class, (&mut value as *mut u32).cast(), 4, &mut got) } == 0 {
        return Err(last_error());
    }
    Ok(value)
}

/// One security attribute of a token, as `GetTokenInformation` gives it for `TokenSecurityAttributes`: the layout of
/// `TOKEN_SECURITY_ATTRIBUTE_V1` in Microsoft's Windows Driver Kit header ntifs.h, which windows-sys does not declare
/// (the attribute's name is a counted string, unlike the documented `CLAIM_SECURITY_ATTRIBUTE_V1` of
/// learn.microsoft.com/windows/win32/api/winnt/ns-winnt-claim_security_attribute_v1, whose name is a plain pointer).
/// Only the name is read.
#[repr(C)]
struct AttributeV1 {
    name: UNICODE_STRING,
    _value_type: u16,
    _reserved: u16,
    _flags: u32,
    _value_count: u32,
    _values: *mut c_void,
}

/// The head of `TOKEN_SECURITY_ATTRIBUTES_INFORMATION` (ntifs.h, as above): a version, a count and the attributes.
#[repr(C)]
struct Attributes {
    _version: u16,
    _reserved: u16,
    count: u32,
    attributes: *const AttributeV1,
}

/// Whether an AppContainer token is a less-privileged one: class 46 (`TokenIsLessPrivilegedAppContainer`), and where
/// that answers an error (it does on some systems), whether the token holds the security attribute
/// `WIN://NOALLAPPPKG` (compared, never printed). None when neither can tell.
fn lpac(token: &Handle) -> Option<bool> {
    if let Ok(v) = flag(token, TokenIsLessPrivilegedAppContainer) {
        return Some(v != 0);
    }
    let info = info(token, TokenSecurityAttributes).ok()?;
    let head = info.ptr().cast::<Attributes>();
    // SAFETY: the buffer holds a TOKEN_SECURITY_ATTRIBUTES_INFORMATION, which starts with `Attributes`.
    let (count, list) = unsafe { ((*head).count, (*head).attributes) };
    let want: Vec<u16> = "WIN://NOALLAPPPKG".encode_utf16().collect();
    let mut found = false;
    if !list.is_null() {
        for i in 0..count as usize {
            // SAFETY: `list` points at `count` attributes inside the buffer, which lives until the end of this
            // function.
            let name = unsafe { &(*list.add(i)).name };
            if name.Buffer.is_null() || usize::from(name.Length) != want.len() * 2 {
                continue;
            }
            // SAFETY: the name's buffer holds `Length` bytes, `want.len()` units, inside the token's information.
            let units = unsafe { std::slice::from_raw_parts(name.Buffer, want.len()) };
            if same_ignoring_case(units, &want) {
                found = true;
            }
        }
    }
    Some(found)
}

/// The token's integrity word, from the last part of its label's identity.
fn integrity(token: &Handle) -> Result<&'static str, u32> {
    let info = info(token, TokenIntegrityLevel)?;
    let label = info.ptr().cast::<TOKEN_MANDATORY_LABEL>();
    // SAFETY: the buffer holds a TOKEN_MANDATORY_LABEL; its identity points inside the buffer.
    let sid = unsafe { (*label).Label.Sid };
    // SAFETY: `sid` is a valid identity inside the buffer.
    let count = unsafe { GetSidSubAuthorityCount(sid) };
    if count.is_null() {
        return Err(ERROR_INVALID_SID);
    }
    // SAFETY: `count` points at the identity's count of parts.
    let count = unsafe { *count };
    if count == 0 {
        return Err(ERROR_INVALID_SID);
    }
    // SAFETY: `sid` is valid and has `count` parts; the last one is asked for.
    let rid = unsafe { GetSidSubAuthority(sid, u32::from(count) - 1) };
    if rid.is_null() {
        return Err(ERROR_INVALID_SID);
    }
    // SAFETY: `rid` points at the identity's last part.
    let rid = unsafe { *rid };
    Ok(match rid {
        0x4000 => "system",
        r if r > 0x4000 => "other",
        r if r >= 0x3000 => "high",
        r if r >= 0x2000 => "medium",
        r if r >= 0x1000 => "low",
        _ => "other",
    })
}

/// Whether the token holds Administrators enabled.
fn admin(token: &Handle) -> Result<bool, u32> {
    let mut sid = [0u8; SECURITY_MAX_SID_SIZE as usize];
    let mut len = SECURITY_MAX_SID_SIZE;
    // SAFETY: `sid` holds `len` bytes and receives the identity; no domain is passed.
    if unsafe { CreateWellKnownSid(WinBuiltinAdministratorsSid, null_mut(), sid.as_mut_ptr().cast(), &mut len) } == 0 {
        return Err(last_error());
    }
    let info = info(token, TokenGroups)?;
    let groups = info.ptr().cast::<TOKEN_GROUPS>();
    // SAFETY: the buffer holds a TOKEN_GROUPS.
    let count = unsafe { (*groups).GroupCount } as usize;
    // SAFETY: as above; the groups follow the count inside the buffer.
    let first = unsafe { std::ptr::addr_of!((*groups).Groups) }.cast::<SID_AND_ATTRIBUTES>();
    let mut enabled = false;
    for i in 0..count {
        // SAFETY: the buffer holds `count` SID_AND_ATTRIBUTES from `first`.
        let group = unsafe { &*first.add(i) };
        // SAFETY: both identities are valid: one in the token's information, one made above.
        let same = unsafe { EqualSid(group.Sid, sid.as_mut_ptr().cast()) } != 0;
        if same && group.Attributes & SE_GROUP_ENABLED as u32 != 0 {
            enabled = true;
        }
    }
    Ok(enabled)
}

/// `token`: the process's own token, by counts and words: AppContainer, less privileged, integrity, capabilities,
/// privileges, Administrators enabled. A failed query is `<refused|error> <code>
/// q=open|appc|integrity|caps|privs|admin` (refused for access denied, as the trial's said).
pub(crate) fn token() -> Report {
    let failed = |e: u32, which: &str| Report::fail_with(e, format!("q={which}"));
    let mut raw: HANDLE = null_mut();
    // SAFETY: the pseudo-handle names this process; `raw` receives the token.
    if unsafe { OpenProcessToken(this_process(), TOKEN_QUERY, &mut raw) } == 0 {
        return failed(last_error(), "open");
    }
    // SAFETY: the token OpenProcessToken returned is this function's alone.
    let Some(token) = (unsafe { Handle::adopt(raw) }) else {
        return failed(ERROR_INVALID_HANDLE, "open");
    };
    let appc = match flag(&token, TokenIsAppContainer) {
        Ok(v) => v != 0,
        Err(e) => return failed(e, "appc"),
    };
    // Only an AppContainer token can be a less-privileged one: an ordinary token is not asked.
    let lpac = if appc { lpac(&token) } else { Some(false) };
    let integrity = match integrity(&token) {
        Ok(w) => w,
        Err(e) => return failed(e, "integrity"),
    };
    let caps = match info(&token, TokenCapabilities) {
        // SAFETY: the buffer holds a TOKEN_GROUPS.
        Ok(i) => unsafe { (*i.ptr().cast::<TOKEN_GROUPS>()).GroupCount },
        Err(e) => return failed(e, "caps"),
    };
    let privs = match info(&token, TokenPrivileges) {
        // SAFETY: the buffer holds a TOKEN_PRIVILEGES.
        Ok(i) => unsafe { (*i.ptr().cast::<TOKEN_PRIVILEGES>()).PrivilegeCount },
        Err(e) => return failed(e, "privs"),
    };
    let admin = match admin(&token) {
        Ok(v) => v,
        Err(e) => return failed(e, "admin"),
    };
    if let Err(e) = token.close() {
        return failed(e, "open");
    }
    let lpac = match lpac {
        Some(true) => "1",
        Some(false) => "0",
        None => "?",
    };
    Report::ok_with(
        None,
        format!(
            "appcontainer={} lpac={lpac} integrity={integrity} capabilities={caps} privileges={privs} admin={}",
            u8::from(appc),
            u8::from(admin)
        ),
    )
}
