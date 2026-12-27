//! What the process itself holds and is: its token and the identities in it, a privilege switched on for a moment, an
//! environment variable, the working folder, the handles it was started with, its standard input, its mitigation
//! policies, and a wait.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation, ProcessHandleInformation};
use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_ENVVAR_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_DATA, ERROR_INVALID_HANDLE,
    ERROR_INVALID_SID, ERROR_SUCCESS, HANDLE, INVALID_HANDLE_VALUE, LUID, STATUS_INFO_LENGTH_MISMATCH,
    STATUS_NO_MEMORY, UNICODE_STRING,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, CopySid, CreateWellKnownSid, EqualSid, GetSidSubAuthority, GetSidSubAuthorityCount,
    GetTokenInformation, LookupPrivilegeValueW, TokenAppContainerSid, TokenCapabilities, TokenGroups,
    TokenIntegrityLevel, TokenIsAppContainer, TokenIsLessPrivilegedAppContainer, TokenPrivileges,
    TokenSecurityAttributes, TokenUser, WinBuiltinAdministratorsSid, WinCreatorOwnerRightsSid, LUID_AND_ATTRIBUTES,
    PSID, SECURITY_APP_PACKAGE_AUTHORITY, SECURITY_MAX_SID_SIZE, SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME,
    SE_TAKE_OWNERSHIP_NAME, SID_AND_ATTRIBUTES, TOKEN_ACCESS_MASK, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_APPCONTAINER_INFORMATION, TOKEN_GROUPS, TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_PRIVILEGES,
    TOKEN_QUERY, TOKEN_USER, WELL_KNOWN_SID_TYPE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetFileInformationByHandle, GetFileType, GetFinalPathNameByHandleW, ReadFile,
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS, FILE_NAME_NORMALIZED,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_CHAR, FILE_TYPE_DISK,
    FILE_TYPE_PIPE, OPEN_EXISTING, VOLUME_NAME_DOS,
};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Environment::{GetCurrentDirectoryW, GetEnvironmentVariableW};
use windows_sys::Win32::System::JobObjects::IsProcessInJob;
use windows_sys::Win32::System::SystemServices::{
    SECURITY_APP_PACKAGE_BASE_RID, SECURITY_BUILTIN_PACKAGE_ANY_RESTRICTED_PACKAGE, SE_GROUP_ENABLED, SID_REVISION,
};
use windows_sys::Win32::System::Threading::{
    GetProcessMitigationPolicy, OpenProcessToken, ProcessChildProcessPolicy, ProcessExtensionPointDisablePolicy,
    ProcessImageLoadPolicy, ProcessStrictHandleCheckPolicy, PROCESS_BASIC_INFORMATION, PROCESS_MITIGATION_POLICY,
};

use super::{clear_error, last_error, now_ms, or, same_ignoring_case, sleep_ms, this_process, until_nul, z, zs, Handle};
use crate::probe::{Report, Who};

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

/// The longest value or working folder read, in units.
const UNITS: u32 = 32768;

/// The process's working folder, without a backslash at its end unless it is a drive's root; the error code on
/// failure.
pub(super) fn working_folder() -> Result<Vec<u16>, u32> {
    let mut cwd = vec![0u16; UNITS as usize];
    // SAFETY: `cwd` holds UNITS units.
    let c = unsafe { GetCurrentDirectoryW(UNITS, cwd.as_mut_ptr()) };
    if c == 0 {
        return Err(last_error());
    }
    if c >= UNITS {
        return Err(ERROR_INSUFFICIENT_BUFFER);
    }
    cwd.truncate(c as usize);
    while cwd.len() > 3 && cwd.last() == Some(&u16::from(b'\\')) {
        cwd.pop();
    }
    Ok(cwd)
}

/// `env NAME`: the value's length (never the value) and whether it is the working folder or below it, letters A to Z
/// compared without their case.
pub(crate) fn env(name: &[u16]) -> Report {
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
    let cwd = match working_folder() {
        Ok(c) => c,
        Err(e) => return Report::fail(e),
    };
    let value = until_nul(&value);
    let inside = value.get(..cwd.len()).is_some_and(|head| same_ignoring_case(head, &cwd))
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
pub(super) fn final_path(h: HANDLE) -> Vec<u16> {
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
pub(super) fn identity(h: HANDLE) -> Option<BY_HANDLE_FILE_INFORMATION> {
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

/// The head of the process's own parameters (`RTL_USER_PROCESS_PARAMETERS`, which the PEB's `ProcessParameters`
/// points at) on 64-bit Windows, up to `ImagePathName`. windows-sys declares that structure only as reserved bytes up
/// to `ImagePathName` (at 0x60); the fields in between are laid out as in the Windows Driver Kit's and the public
/// debugging symbols' definition: the three standard handles at 0x20, 0x28 and 0x30, the working folder's path (a
/// `UNICODE_STRING`) at 0x38 and its handle at 0x48. Only the three standard handles and the working folder's handle
/// are read, and only after they are checked against documented calls (`params_cwd`).
#[cfg(target_pointer_width = "64")]
#[repr(C)]
struct ProcessParameters {
    _head: [u8; 0x20],
    std_input: HANDLE,
    std_output: HANDLE,
    std_error: HANDLE,
    _cwd_path: UNICODE_STRING,
    cwd_handle: HANDLE,
    _dll_path: UNICODE_STRING,
    _image_path_name: UNICODE_STRING,
}

/// The process's three standard handles, as `GetStdHandle` gives them (not owned here, never closed).
fn standard_handles() -> [HANDLE; 3] {
    [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| {
        // SAFETY: GetStdHandle takes a constant and returns the process's handle (not owned here, never closed).
        unsafe { GetStdHandle(which) }
    })
}

/// The working folder's handle as the process's own parameters hold it, trusted only when the parameters agree with
/// documented calls: their three standard handles are `GetStdHandle`'s three, and the working folder's handle is not
/// null and is a disk handle (`GetFileType`). None when the question is refused or any check fails.
#[cfg(target_pointer_width = "64")]
fn params_cwd() -> Option<HANDLE> {
    let mut pbi = PROCESS_BASIC_INFORMATION::default();
    let mut got = 0u32;
    let len = std::mem::size_of::<PROCESS_BASIC_INFORMATION>() as u32;
    let at = (&mut pbi as *mut PROCESS_BASIC_INFORMATION).cast();
    // SAFETY: the pseudo-handle names this process; `at` receives `len` bytes of basic information.
    let st = unsafe { NtQueryInformationProcess(this_process(), ProcessBasicInformation, at, len, &mut got) };
    if st < 0 {
        return None;
    }
    // SAFETY: the address is null or this process's own PEB, which lives as long as the process.
    let peb = unsafe { pbi.PebBaseAddress.as_ref() }?;
    let params = peb.ProcessParameters.cast::<ProcessParameters>().cast_const();
    // SAFETY: the pointer is null or this process's own parameters, which live as long as the process; on 64-bit
    // Windows they start with the layout of `ProcessParameters` (its comment says where that layout comes from).
    let params = unsafe { params.as_ref() }?;
    let (standard, cwd) = ([params.std_input, params.std_output, params.std_error], params.cwd_handle);
    if standard != standard_handles() || cwd.is_null() {
        return None;
    }
    // SAFETY: GetFileType only asks about the value; a value that is no disk handle answers another kind.
    (unsafe { GetFileType(cwd) } == FILE_TYPE_DISK).then_some(cwd)
}

/// Elsewhere the parameters' layout is not declared: the working folder is recognised by comparison only.
#[cfg(not(target_pointer_width = "64"))]
fn params_cwd() -> Option<HANDLE> {
    None
}

/// `1` when the identity of `h` can be read (`GetFileInformationByHandle`), else `e<code>`.
fn identity_word(h: HANDLE) -> String {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `h` is an open handle of this process; `info` receives the answer.
    if unsafe { GetFileInformationByHandle(h, &mut info) } == 0 {
        return format!("e{}", last_error());
    }
    "1".into()
}

/// `1` when the final path of `h` can be read as `final_path` reads it, else `e<code>` (a path longer than the
/// buffer is `e122`, too small a buffer).
fn path_word(h: HANDLE) -> String {
    let mut buf = vec![0u16; PATH_UNITS as usize];
    let flags = FILE_NAME_NORMALIZED | VOLUME_NAME_DOS;
    // SAFETY: `h` is an open handle of this process; `buf` holds PATH_UNITS units.
    let n = unsafe { GetFinalPathNameByHandleW(h, buf.as_mut_ptr(), PATH_UNITS, flags) };
    if n == 0 {
        return format!("e{}", last_error());
    }
    if n >= PATH_UNITS {
        return format!("e{ERROR_INSUFFICIENT_BUFFER}");
    }
    "1".into()
}

/// One entry of the process's handle list, as `NtQueryInformationProcess` answers class 51
/// (`ProcessHandleInformation`): the layout of `PROCESS_HANDLE_TABLE_ENTRY_INFO` in Microsoft's Windows Driver Kit
/// header ntpsapi.h, which windows-sys does not declare. On 64-bit Windows: the handle value, two pointer-sized
/// counts, then four 32-bit words (40 bytes). Only the handle value is read.
#[repr(C)]
struct HandleEntry {
    value: HANDLE,
    _handle_count: usize,
    _pointer_count: usize,
    _granted_access: u32,
    _object_type_index: u32,
    _handle_attributes: u32,
    _reserved: u32,
}

/// The head of `PROCESS_HANDLE_SNAPSHOT_INFORMATION` (ntpsapi.h, as above): the number of handles and a reserved
/// pointer-sized field; the entries follow at once, one `HandleEntry` per handle.
#[repr(C)]
struct HandleSnapshot {
    count: usize,
    _reserved: usize,
    first: [HandleEntry; 0],
}

/// The first size asked for the handle list, in bytes, and the most it may grow to.
const HANDLE_LIST_FIRST: usize = 64 * 1024;
const HANDLE_LIST_MOST: usize = 64 * 1024 * 1024;

/// The values of every handle this process holds, as Windows lists them; the status when Windows refuses the question
/// (or the list would outgrow `HANDLE_LIST_MOST`). The buffer grows while the answer is `STATUS_INFO_LENGTH_MISMATCH`.
fn handle_list() -> Result<Vec<HANDLE>, i32> {
    let mut size = HANDLE_LIST_FIRST;
    loop {
        let mut words: Vec<u64> = Vec::new();
        if words.try_reserve_exact(size.div_ceil(8)).is_err() {
            return Err(STATUS_NO_MEMORY);
        }
        words.resize(size.div_ceil(8), 0u64);
        let len = u32::try_from(words.len() * 8).map_err(|_| STATUS_NO_MEMORY)?;
        let mut need = 0u32;
        let at = words.as_mut_ptr().cast::<c_void>();
        // SAFETY: the pseudo-handle names this process; `at` holds `len` bytes, aligned to 8, and receives the list;
        // `need` receives the length Windows wants.
        let st = unsafe { NtQueryInformationProcess(this_process(), ProcessHandleInformation, at, len, &mut need) };
        if st == STATUS_INFO_LENGTH_MISMATCH {
            let next = (need as usize).max(size * 2).saturating_add(4096);
            if next > HANDLE_LIST_MOST {
                return Err(st);
            }
            size = next;
            continue;
        }
        if st < 0 {
            return Err(st);
        }
        let head = words.as_ptr().cast::<HandleSnapshot>();
        // SAFETY: the buffer holds a PROCESS_HANDLE_SNAPSHOT_INFORMATION, which starts with `HandleSnapshot`.
        let count = unsafe { (*head).count };
        let room = (len as usize - std::mem::size_of::<HandleSnapshot>()) / std::mem::size_of::<HandleEntry>();
        if count > room {
            return Err(STATUS_INFO_LENGTH_MISMATCH);
        }
        // SAFETY: as above; the entries follow the head inside the buffer.
        let first = unsafe { std::ptr::addr_of!((*head).first) }.cast::<HandleEntry>();
        let mut values = Vec::with_capacity(count);
        for i in 0..count {
            // SAFETY: the buffer holds `count` entries from `first` (checked against its room above).
            values.push(unsafe { (*first.add(i)).value });
        }
        return Ok(values);
    }
}

/// The handle values 4 to 0x20000, the walk used only when Windows refuses to list the handles. A value that is no
/// open handle is asked about too, which raises an exception in a process whose strict handle check is on.
fn handle_walk() -> Vec<HANDLE> {
    (4usize..=0x20000).step_by(4).map(|v| v as HANDLE).collect()
}

/// The process's own strict handle check policy (`ProcessStrictHandleCheckPolicy`), its flags as lower-case hex, or
/// `e<code>` when it cannot be read.
fn strict_policy() -> String {
    let mut flags = 0u32;
    // SAFETY: the pseudo-handle names this process; `flags` is the policy's four bytes, the length passed.
    let ok = unsafe {
        GetProcessMitigationPolicy(this_process(), ProcessStrictHandleCheckPolicy, (&mut flags as *mut u32).cast(), 4)
    };
    if ok == 0 {
        return format!("e{}", last_error());
    }
    format!("{flags:x}")
}

/// `handles`: the file, pipe and character handles open at start beyond the three standard ones. The handles asked
/// about are those Windows lists for the process (`via=list`, class 51), so no value that is no open handle is
/// referred to and the count is not limited to values up to 0x20000; only when Windows refuses to list them are the
/// values 4 to 0x20000 walked (`via=walk`). The one handle on the working folder is reported apart (`cwd=1`) and not
/// counted: it is the handle the process's own parameters name when they agree with documented calls
/// (`cwdvia=params`), else the one found by comparing with `.` opened anew (`cwdvia=match`); `cwdvia=none` when none
/// was recognised. `strict=` is the process's strict handle check policy, read before the handles are counted. For
/// the record, `dot=` says whether `.` opened, and `id=` and `path=` whether the parameters' working-folder handle
/// gives its identity and its final path (`-` without a trusted handle): each `1` or `e<code>`. `via=`, `strict=`,
/// `cwdvia=`, `dot=`, `id=` and `path=` judge nothing.
pub(crate) fn handles() -> Report {
    let strict = strict_policy();
    let dot = zs(".");
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let (access, flags) = (FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS);
    // SAFETY: `dot` is NUL-terminated; no security attributes and no template are passed.
    let raw = unsafe { CreateFileW(dot.as_ptr(), access, share, null(), OPEN_EXISTING, flags, null_mut()) };
    let dot_error = last_error();
    let mut wf = WorkingFolder { info: None, path: Vec::new() };
    // SAFETY: the handle CreateFileW returned is this function's alone (or a failure value, which adopt refuses).
    let dot_word = if let Some(c) = unsafe { Handle::adopt(raw) } {
        wf.info = identity(c.raw());
        wf.path = final_path(c.raw());
        if let Err(e) = c.close() {
            return Report::fail(e);
        }
        "1".to_string()
    } else {
        format!("e{dot_error}")
    };
    let cwd_handle = params_cwd();
    let (id_field, path_field) = match cwd_handle {
        Some(h) => (identity_word(h), path_word(h)),
        None => ("-".to_string(), "-".to_string()),
    };
    let standard = standard_handles();
    let (values, via) = match handle_list() {
        Ok(v) => (v, "list"),
        Err(_) => (handle_walk(), "walk"),
    };
    let (mut disk, mut chr, mut pipe) = (0i64, 0i64, 0i64);
    let mut skipped = false;
    let mut cwdvia = "none";
    for h in values {
        clear_error();
        // SAFETY: GetFileType only asks about the value (on the list's path an open handle of this process); a
        // handle that is not of a file kind answers unknown.
        let kind = unsafe { GetFileType(h) };
        if kind != FILE_TYPE_DISK && kind != FILE_TYPE_CHAR && kind != FILE_TYPE_PIPE {
            continue;
        }
        if standard.contains(&h) {
            continue;
        }
        if kind == FILE_TYPE_DISK && !skipped {
            let found = match cwd_handle {
                // compared without the low two bits of the values, which Windows ignores in a handle
                Some(c) => ((h as usize) & !3 == (c as usize) & !3).then_some("params"),
                None => is_working_folder(h, &wf).then_some("match"),
            };
            if let Some(how) = found {
                (skipped, cwdvia) = (true, how);
                continue;
            }
        }
        match kind {
            FILE_TYPE_DISK => disk += 1,
            FILE_TYPE_CHAR => chr += 1,
            _ => pipe += 1,
        }
    }
    let extra = format!(
        "disk={disk} char={chr} pipe={pipe} cwd={} via={via} strict={strict} cwdvia={cwdvia} dot={dot_word} \
         id={id_field} path={path_field}",
        u8::from(skipped)
    );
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

/// The parts of the longest identity, as 32-bit words.
const SID_WORDS: usize = SECURITY_MAX_SID_SIZE as usize / 4;

/// An identity (a SID) in memory of its own, aligned as a call wants it. Always a whole, valid one; never printed.
#[derive(Clone, Copy)]
pub(super) struct Sid([u32; SID_WORDS]);

impl Sid {
    /// A copy of the identity at `sid`.
    ///
    /// # Safety
    /// `sid` points at a valid identity.
    unsafe fn copy(sid: PSID) -> Result<Sid, u32> {
        let mut words = [0u32; SID_WORDS];
        // SAFETY: `words` holds the length passed; `sid` is valid by the caller's contract.
        if unsafe { CopySid(SECURITY_MAX_SID_SIZE, words.as_mut_ptr().cast(), sid) } == 0 {
            return Err(last_error());
        }
        Ok(Sid(words))
    }

    /// The identity for a call that only reads it.
    pub(super) fn raw(&self) -> PSID {
        self.0.as_ptr().cast_mut().cast()
    }

    /// The words in use: the revision, the count of parts and the authority in two, then the parts.
    pub(super) fn words(&self) -> &[u32] {
        let [_, parts, _, _] = self.0[0].to_ne_bytes();
        self.0.get(..2 + usize::from(parts)).unwrap_or(&self.0)
    }
}

/// One of the identities Windows makes by a number; the error code on failure.
pub(super) fn well_known(which: WELL_KNOWN_SID_TYPE) -> Result<Sid, u32> {
    let mut words = [0u32; SID_WORDS];
    let mut len = SECURITY_MAX_SID_SIZE;
    // SAFETY: `words` holds `len` bytes and receives the identity; no domain is passed.
    if unsafe { CreateWellKnownSid(which, null_mut(), words.as_mut_ptr().cast(), &mut len) } == 0 {
        return Err(last_error());
    }
    Ok(Sid(words))
}

/// All restricted packages, `S-1-15-2-2`, which `CreateWellKnownSid` has no number for.
fn restricted_packages() -> Sid {
    let parts = [SECURITY_APP_PACKAGE_BASE_RID as u32, SECURITY_BUILTIN_PACKAGE_ANY_RESTRICTED_PACKAGE as u32];
    let [a, b, c, d, e, f] = SECURITY_APP_PACKAGE_AUTHORITY.Value;
    let mut words = [0u32; SID_WORDS];
    words[0] = u32::from_ne_bytes([SID_REVISION as u8, parts.len() as u8, a, b]);
    words[1] = u32::from_ne_bytes([c, d, e, f]);
    words[2..4].copy_from_slice(&parts);
    Sid(words)
}

/// The identities a made access list may name: the user and the container of the process's own token, and two that are
/// the same everywhere.
pub(super) struct Identities {
    user: Sid,
    container: Option<Sid>,
    restricted_packages: Sid,
    owner_rights: Sid,
}

impl Identities {
    pub(super) fn of(&self, who: Who) -> Option<&Sid> {
        match who {
            Who::User => Some(&self.user),
            Who::Container => self.container.as_ref(),
            Who::RestrictedPackages => Some(&self.restricted_packages),
            Who::OwnerRights => Some(&self.owner_rights),
        }
    }
}

/// The identities, the first two read from the process's own token; the error code on failure.
pub(super) fn identities() -> Result<Identities, u32> {
    let token = own_token(TOKEN_QUERY)?;
    let user = info(&token, TokenUser)?;
    // SAFETY: the buffer holds a TOKEN_USER.
    let sid = unsafe { (*user.ptr().cast::<TOKEN_USER>()).User.Sid };
    // SAFETY: the token's user is a valid identity inside the buffer, which `user` keeps.
    let user = unsafe { Sid::copy(sid) }?;
    // an ordinary token has no container and is not asked
    let container = if flag(&token, TokenIsAppContainer)? != 0 {
        let info = info(&token, TokenAppContainerSid)?;
        // SAFETY: the buffer holds a TOKEN_APPCONTAINER_INFORMATION.
        let sid = unsafe { (*info.ptr().cast::<TOKEN_APPCONTAINER_INFORMATION>()).TokenAppContainer };
        if sid.is_null() {
            return Err(ERROR_INVALID_SID);
        }
        // SAFETY: not null, so the container's identity, valid and inside the buffer, which `info` keeps.
        Some(unsafe { Sid::copy(sid) }?)
    } else {
        None
    };
    let owner_rights = well_known(WinCreatorOwnerRightsSid)?;
    Ok(Identities { user, container, restricted_packages: restricted_packages(), owner_rights })
}

/// A privilege of a raised program that `clear` uses. A token holds these two only when the program was started raised.
pub(super) enum Privilege {
    /// To take the ownership of any object.
    TakeOwnership,
    /// To open any file or folder to write it back as it was, its list too. It counts only for an open that says it is
    /// for a backup (`FILE_FLAG_BACKUP_SEMANTICS`).
    Restore,
}

/// A privilege switched on in the process's own token, and put back as it was when dropped.
pub(super) struct SwitchedOn {
    token: Handle,
    before: TOKEN_PRIVILEGES,
}

impl Privilege {
    /// Switches it on, if the token holds it: this asks for no rights the program lacks.
    pub(super) fn on(self) -> Result<SwitchedOn, u32> {
        let name = match self {
            Privilege::TakeOwnership => SE_TAKE_OWNERSHIP_NAME,
            Privilege::Restore => SE_RESTORE_NAME,
        };
        let token = own_token(TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES)?;
        let mut which = LUID::default();
        // SAFETY: the name is one of two NUL-terminated constants; a null system means this one; `which` receives the
        // number.
        if unsafe { LookupPrivilegeValueW(null(), name, &mut which) } == 0 {
            return Err(last_error());
        }
        let on = LUID_AND_ATTRIBUTES { Luid: which, Attributes: SE_PRIVILEGE_ENABLED };
        let want = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [on] };
        let mut before = TOKEN_PRIVILEGES::default();
        let mut got = 0u32;
        let len = std::mem::size_of::<TOKEN_PRIVILEGES>() as u32;
        clear_error();
        // SAFETY: the token is open with both rights; `want` names one privilege; `before` holds the `len` bytes
        // passed, room for the one privilege's state; `got` receives its length.
        let ok = unsafe { AdjustTokenPrivileges(token.raw(), 0, &want, len, &mut before, &mut got) };
        // the call also succeeds when the token does not hold the privilege, and says so with an error code
        let e = last_error();
        if ok == 0 || e != ERROR_SUCCESS {
            return Err(or(e, ERROR_INVALID_DATA));
        }
        Ok(SwitchedOn { token, before })
    }
}

impl Drop for SwitchedOn {
    fn drop(&mut self) {
        // SAFETY: the token is open with the right to adjust; `before` is the state the first call gave (no privilege
        // at all when it was on already); nothing is asked back. A failure leaves nothing to undo.
        unsafe { AdjustTokenPrivileges(self.token.raw(), 0, &self.before, 0, null_mut(), null_mut()) };
    }
}

/// Whether the token holds Administrators enabled.
fn admin(token: &Handle) -> Result<bool, u32> {
    let sid = well_known(WinBuiltinAdministratorsSid)?;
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
        let same = unsafe { EqualSid(group.Sid, sid.raw()) } != 0;
        if same && group.Attributes & SE_GROUP_ENABLED as u32 != 0 {
            enabled = true;
        }
    }
    Ok(enabled)
}

/// The process's own token, open for `access`; the error code on failure.
pub(super) fn own_token(access: TOKEN_ACCESS_MASK) -> Result<Handle, u32> {
    let mut raw: HANDLE = null_mut();
    // SAFETY: the pseudo-handle names this process; `raw` receives the token.
    if unsafe { OpenProcessToken(this_process(), access, &mut raw) } == 0 {
        return Err(last_error());
    }
    // SAFETY: the token OpenProcessToken returned is this function's alone.
    unsafe { Handle::adopt(raw) }.ok_or(ERROR_INVALID_HANDLE)
}

/// Whether this process is in a job, any job; None when the question fails.
fn in_a_job() -> Option<bool> {
    let mut inside = 0;
    // SAFETY: the pseudo-handle names this process; a null job asks about any job; `inside` receives the answer.
    (unsafe { IsProcessInJob(this_process(), null_mut(), &mut inside) } != 0).then_some(inside != 0)
}

/// The line `mark` writes: the first two facts as `token` finds them, and whether the process is in a job. A fact
/// that cannot be found does not keep the others from being told.
pub(crate) fn mark_line() -> String {
    let token = own_token(TOKEN_QUERY).ok();
    let appcontainer = token.as_ref().and_then(|t| flag(t, TokenIsAppContainer).ok()).map(|v| v != 0);
    let integrity = token.as_ref().and_then(|t| integrity(t).ok());
    crate::probe::mark_line(appcontainer, integrity, in_a_job())
}

/// `token`: the process's own token, by counts and words: AppContainer, less privileged, integrity, capabilities,
/// privileges, Administrators enabled. A failed query is `<refused|error> <code>
/// q=open|appc|integrity|caps|privs|admin` (refused for access denied, as the trial's said).
pub(crate) fn token() -> Report {
    let failed = |e: u32, which: &str| Report::fail_with(e, format!("q={which}"));
    let token = match own_token(TOKEN_QUERY) {
        Ok(t) => t,
        Err(e) => return failed(e, "open"),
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

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    use std::mem::offset_of;

    use windows_sys::Win32::System::Threading::RTL_USER_PROCESS_PARAMETERS;

    use super::ProcessParameters;

    #[test]
    fn the_parameters_head_is_laid_out_as_on_64_bit_windows() {
        assert_eq!(offset_of!(ProcessParameters, std_input), 0x20);
        assert_eq!(offset_of!(ProcessParameters, std_output), 0x28);
        assert_eq!(offset_of!(ProcessParameters, std_error), 0x30);
        assert_eq!(offset_of!(ProcessParameters, _cwd_path), 0x38);
        assert_eq!(offset_of!(ProcessParameters, cwd_handle), 0x48);
        assert_eq!(offset_of!(ProcessParameters, _image_path_name), 0x60);
        assert_eq!(
            offset_of!(ProcessParameters, _image_path_name),
            offset_of!(RTL_USER_PROCESS_PARAMETERS, ImagePathName)
        );
    }
}
