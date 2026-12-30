//! The engine's `Host` on Windows (design part 4.2's helpers outside the traits; parts 3.6, 4.6, 7.2; Rulings W17,
//! W18): the clock and the local time, MakeMKV's registration key and its copy to lazymkv's hidden account under
//! Administrator protection, MakeMKV's debug log in the profile folder the registry names for this process's account,
//! a Toolhelp process snapshot, the volume label, the Program Files install paths from the registry, and the writable
//! test with the user's filtered token.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use lazymkv_core::job::Tool;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, FILETIME, HANDLE, INVALID_HANDLE_VALUE, SYSTEMTIME};
use windows_sys::Win32::Security::Authorization::{ConvertStringSidToSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{
    AccessCheck, CreateRestrictedToken, DuplicateTokenEx, MapGenericMask, SecurityIdentification, SetTokenInformation,
    TokenImpersonation, TokenIntegrityLevel, DACL_SECURITY_INFORMATION, GENERIC_MAPPING, GROUP_SECURITY_INFORMATION,
    LABEL_SECURITY_INFORMATION, LUA_TOKEN, OWNER_SECURITY_INFORMATION, PRIVILEGE_SET, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_IMPERSONATION_LEVEL, SID_AND_ATTRIBUTES, TOKEN_ADJUST_DEFAULT, TOKEN_DUPLICATE, TOKEN_IMPERSONATE,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetVolumeInformationW, DELETE, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_ALL_ACCESS, FILE_APPEND_DATA,
    FILE_DELETE_CHILD, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_WRITE_ATTRIBUTES,
    FILE_WRITE_DATA, WRITE_DAC, WRITE_OWNER,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    RegSetKeyValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HKEY_USERS, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};

use super::drives::optical_drives;
use super::{
    elevation_type, linked_token, own_token, profile_folder, real_user_sid, registry_text, until_nul, wide,
    LocalMemory, MAXIMUM_ALLOWED, SE_GROUP_INTEGRITY,
};
use crate::localtime::format_local_time;
use crate::security::{is_key_text, ElevationType};
use crate::Host;

/// Milliseconds from 1601-01-01, where `FILETIME` counts from, to the Unix epoch.
const FILETIME_EPOCH_MS: u64 = 11_644_473_600_000;
/// `FILETIME` ticks, of 100 nanoseconds each, in a millisecond.
const TICKS_PER_MS: u64 = 10_000;
/// `FILETIME` ticks in a minute.
const TICKS_PER_MINUTE: i128 = 600_000_000;
/// The SID (security identifier) of the medium mandatory integrity level, a non-elevated process's level.
const MEDIUM_INTEGRITY_SID: &str = "S-1-16-8192";
/// The rights that make a folder writable (Ruling W17): add a file or a folder, delete a child, delete it, or change
/// its access list or owner.
pub(super) const FOLDER_WRITE_RIGHTS: u32 =
    FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY | FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER;
/// The rights that make a file writable (Ruling W17): write, append, delete it, or change its access list or owner.
const FILE_WRITE_RIGHTS: u32 = FILE_WRITE_DATA | FILE_APPEND_DATA | DELETE | WRITE_DAC | WRITE_OWNER;
/// The `u32`s of the privilege-set buffer `AccessCheck` writes: 256 bytes, as `u32`s so that the `PRIVILEGE_SET` at
/// its start is aligned.
const PRIVILEGE_UNITS: usize = 64;
/// The key below a user's part of the registry that holds MakeMKV's settings.
const MAKEMKV_KEY: &str = r"Software\MakeMKV";
/// The value of `MAKEMKV_KEY` that holds MakeMKV's registration key.
const APP_KEY_VALUE: &str = "app_Key";
/// The units of a volume-name buffer: `MAX_PATH` and its NUL.
const LABEL_UNITS: usize = 261;
/// The key below `HKEY_LOCAL_MACHINE` whose values `ProgramFilesDir (x86)` and `ProgramFilesDir` name the Program Files
/// folders (design part 3.6; Ruling W18, amended after the whole-branch review (F1)).
pub(super) const CURRENT_VERSION_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion";

/// The engine's `Host` on Windows (design part 4.2's helpers outside the traits; parts 3.6, 4.6, 7.2; Rulings W17,
/// W18): the system clock, the local time from the time-zone rules, MakeMKV's key from the registry, MakeMKV's debug
/// log in the registry's profile folder of this process's account, a Toolhelp process snapshot, the volume label, the
/// Program Files install paths from the registry, the folders never from the environment, and the writable test with
/// the user's filtered token. It holds no handle between calls. Def: T3-7. Use: T3-23.
pub struct WinHost;

impl WinHost {
    /// A host over this machine (design part 4.2). Def: T3-7. Use: T3-23.
    pub fn new() -> WinHost {
        WinHost
    }
}

impl Host for WinHost {
    fn now_unix(&self) -> u64 {
        self.now_ms() / 1000
    }

    /// The system clock; a clock set before 1970 reads 0, since the trait has no error.
    fn now_ms(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
    }

    fn local_date(&self) -> String {
        let mut text = self.local_time(self.now_ms());
        text.truncate(10);
        text
    }

    /// One formatter serves every host: Windows gives only the offset at `unix_ms`, 0 when it cannot.
    fn local_time(&self, unix_ms: u64) -> String {
        format_local_time(unix_ms, offset_minutes(unix_ms).unwrap_or(0))
    }

    fn makemkv_app_key(&self) -> Option<String> {
        app_key()
    }

    fn bring_makemkv_key(&self) -> Result<(), String> {
        bring_app_key()
    }

    /// `MakeMKV_log.txt` in the profile folder, where MakeMKV 2.0.0 writes its debug log (design part 7.2; review
    /// round 1 of pull request 3 (V14)): the registry's profile of this process's account (`profile_folder` of its
    /// token's SID), never `%USERPROFILE%`, which a non-elevated process of the user can set. None when the token or
    /// the value cannot be read, and `save_debug_log` then logs "MakeMKV's debug log path is not known"; the job never
    /// fails on it.
    fn makemkv_debug_log(&self) -> Option<PathBuf> {
        let facts = own_token().ok()?;
        profile_folder(&facts.user_sid).map(|profile| profile.join("MakeMKV_log.txt"))
    }

    /// An empty list when the snapshot fails, since the trait has no error (S55's check then finds no MakeMKV
    /// process).
    fn running_processes(&self) -> Vec<String> {
        process_names()
    }

    fn volume_label(&self, root: &Path) -> Option<String> {
        label_of(root)
    }

    /// Design part 3.6; Ruling W18, amended after the whole-branch review (F1): the Program Files folder is the value
    /// `ProgramFilesDir (x86)` (MakeMKV) or `ProgramFilesDir` (MKVToolNix) under `HKEY_LOCAL_MACHINE`'s
    /// `CURRENT_VERSION_KEY`, read as `REG_SZ` with `RRF_NOEXPAND`, and never the `ProgramFiles(x86)` or
    /// `ProgramFiles` variable, which a non-elevated process of the user can set for the elevated engine. None for a
    /// value that cannot be read, is empty, still holds a `%` or is not absolute, since the folder must not come back
    /// from the environment through an expansion.
    fn default_install_path(&self, tool: Tool) -> Option<PathBuf> {
        let (value, below) = match tool {
            Tool::Makemkvcon => ("ProgramFilesDir (x86)", r"MakeMKV\makemkvcon64.exe"),
            Tool::Mkvmerge => ("ProgramFilesDir", r"MKVToolNix\mkvmerge.exe"),
            Tool::Ffprobe | Tool::Ffmpeg | Tool::Java => return None,
        };
        let folder = registry_text(HKEY_LOCAL_MACHINE, CURRENT_VERSION_KEY, value, RRF_RT_REG_SZ | RRF_NOEXPAND)?;
        if folder.contains(&u16::from(b'%')) {
            return None;
        }
        let folder = PathBuf::from(OsString::from_wide(&folder));
        // An empty value gives an empty path, which is not absolute either.
        folder.is_absolute().then(|| folder.join(below))
    }

    /// Ruling W17: true at the first call that fails, so a lookup never trusts what it could not judge.
    fn user_writable(&self, path: &Path) -> bool {
        writable(path).unwrap_or(true)
    }

    /// The drive watcher's list without its question whether a volume answers.
    fn optical_drives(&self) -> Vec<String> {
        optical_drives(|_| true).into_keys().collect()
    }
}

/// The local time's offset from UTC (Coordinated Universal Time) in minutes at `unix_ms`, under the time zone's rule
/// for that instant (design part 4.6); None when the instant is beyond `FILETIME` or a call fails.
fn offset_minutes(unix_ms: u64) -> Option<i32> {
    let local = local_system_time(unix_ms)?;
    let mut local_file = FILETIME::default();
    // SAFETY: the call reads and writes live locals of the types it declares.
    if unsafe { SystemTimeToFileTime(&local, &mut local_file) } == 0 {
        return None;
    }
    let ticks = utc_ticks(unix_ms)?;
    let local_ticks = (u64::from(local_file.dwHighDateTime) << 32) | u64::from(local_file.dwLowDateTime);
    i32::try_from((i128::from(local_ticks) - i128::from(ticks)) / TICKS_PER_MINUTE).ok()
}

/// `unix_ms` as `FILETIME` ticks; None beyond what they hold.
fn utc_ticks(unix_ms: u64) -> Option<u64> {
    unix_ms.checked_add(FILETIME_EPOCH_MS)?.checked_mul(TICKS_PER_MS)
}

/// The local date and time at `unix_ms`, under the time zone's rule for that instant; None as for `offset_minutes`.
/// Def: the desktop app's status page, task 1, out of `offset_minutes`. Use: the same and `win::clock`.
pub(super) fn local_system_time(unix_ms: u64) -> Option<SYSTEMTIME> {
    let ticks = utc_ticks(unix_ms)?;
    let utc_file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: each call reads and writes live locals of the types it declares; the null zone pointer selects the
    // current time zone.
    let converted = unsafe {
        FileTimeToSystemTime(&utc_file, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(null(), &utc, &mut local) != 0
    };
    converted.then_some(local)
}

/// MakeMKV's registration key, `app_Key` under `HKCU\Software\MakeMKV` (design part 7.2), or None when it is unset,
/// empty or cannot be read. The value is never formatted into a log line, an error or a message (S61).
fn app_key() -> Option<String> {
    let text = registry_text(HKEY_CURRENT_USER, MAKEMKV_KEY, APP_KEY_VALUE, RRF_RT_REG_SZ)?;
    (!text.is_empty()).then(|| String::from_utf16_lossy(&text))
}

/// `Host::bring_makemkv_key` (AP-R10, AP-R11). Nothing to do when the user behind this process is its own account, as
/// without Administrator protection. Else the key is read from the user's part of the registry, which is loaded below
/// `HKEY_USERS` while they are signed in, and written to this account's own if it differs. A user without a key leaves
/// the copy as it is. No error holds the key (S61).
/// Def: Administrator protection, task 5. Use: `WinHost`.
fn bring_app_key() -> Result<(), String> {
    let user = real_user_sid().map_err(|error| error.to_string())?;
    if user == own_token().map_err(|error| error.to_string())?.user_sid {
        return Ok(());
    }
    let users_key = format!(r"{user}\{MAKEMKV_KEY}");
    let Some(text) = registry_text(HKEY_USERS, &users_key, APP_KEY_VALUE, RRF_RT_REG_SZ | RRF_NOEXPAND) else {
        return Ok(());
    };
    // An empty value is no key, as for `app_key`.
    if text.is_empty() {
        return Ok(());
    }
    let text = String::from_utf16_lossy(&text);
    if !is_key_text(&text) {
        return Err("MakeMKV's key has an unusual form".to_string());
    }
    if app_key().as_ref() == Some(&text) {
        return Ok(());
    }
    let (key, value, data) = (wide(MAKEMKV_KEY), wide(APP_KEY_VALUE), wide(&text));
    // `is_key_text` bounds the length, so the count of bytes fits.
    let bytes = (data.len() * 2) as u32;
    // SAFETY: both names and the data are NUL-terminated and outlive the call, and `bytes` is the size of `data` with
    // its NUL, the most the call reads.
    let status = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, data.as_ptr().cast(), bytes)
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32).to_string());
    }
    Ok(())
}

/// The image names of the running processes from a Toolhelp snapshot (design part 5.3), or an empty list when the
/// snapshot cannot be taken.
fn process_names() -> Vec<String> {
    // SAFETY: CreateToolhelp32Snapshot takes no pointer; an INVALID_HANDLE_VALUE result is checked below.
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    // SAFETY: raw is an open snapshot handle that nothing else owns.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..PROCESSENTRY32W::default() };
    let mut names = Vec::new();
    // SAFETY: the snapshot is open, and `entry` is a PROCESSENTRY32W whose dwSize says its size; it is read only after
    // a call that returned non-zero filled it.
    let mut filled = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while filled != 0 {
        names.push(String::from_utf16_lossy(until_nul(&entry.szExeFile)));
        // SAFETY: as for Process32FirstW.
        filled = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    names
}

/// The volume label of the volume whose root is `root`, with a `\` appended when it has none; Some(the label,
/// possibly empty) when Windows answers, None when it does not. No drive serial is read.
fn label_of(root: &Path) -> Option<String> {
    let mut text = root.as_os_str().to_os_string();
    if text.encode_wide().last() != Some(u16::from(b'\\')) {
        text.push(r"\");
    }
    let name = wide(text);
    let mut label = [0u16; LABEL_UNITS];
    // SAFETY: `name` is NUL-terminated and outlives the call; `label` holds the LABEL_UNITS units passed; the serial,
    // component-length and flag pointers are null and the file-system name has no buffer and a size of 0, so the call
    // writes the label only.
    let read = unsafe {
        GetVolumeInformationW(
            name.as_ptr(),
            label.as_mut_ptr(),
            LABEL_UNITS as u32,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            0,
        )
    };
    (read != 0).then(|| String::from_utf16_lossy(until_nul(&label)))
}

/// `raw`, a handle a call just wrote, owned so that it closes on drop; an error when the call wrote none. Def: T3-7.
/// Use: T3-7, PR #14 review round 1 (R43).
pub(crate) fn owned(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows returned no handle"));
    }
    // SAFETY: `raw` is an open handle that nothing else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

/// Ruling W17's test (design part 3.6): whether the user's filtered token is granted any write right on `path`; Err
/// at the first call that fails.
fn writable(path: &Path) -> io::Result<bool> {
    let descriptor = descriptor_of(path)?;
    let rights = if path.is_dir() { FOLDER_WRITE_RIGHTS } else { FILE_WRITE_RIGHTS };
    descriptor_writable(descriptor.0, &filtered_token()?, rights)
}

/// `writable` for the folder `path`, which counts the right to change its attributes too: that one is enough to make a
/// junction of an empty folder. Def: the installer's tasks, the final review (TS-E14). Use: `win::folder`.
pub(super) fn folder_changeable(path: &Path) -> io::Result<bool> {
    let descriptor = descriptor_of(path)?;
    descriptor_writable(descriptor.0, &filtered_token()?, FOLDER_WRITE_RIGHTS | FILE_WRITE_ATTRIBUTES)
}

/// Whether `descriptor` grants `token`, which is `filtered_token`'s, any of `rights`; Err when it cannot be judged. It
/// is the valid descriptor of a file or a folder, or of a folder in Task Scheduler, whose rights are the same, and has
/// an owner and a group. Def: the installer's tasks, task 1, out of `writable`. Use: the same and `win::task_service`.
pub(super) fn descriptor_writable(
    descriptor: PSECURITY_DESCRIPTOR,
    token: &OwnedHandle,
    rights: u32,
) -> io::Result<bool> {
    Ok(granted_access(descriptor, token)? & rights != 0)
}

/// The owner, group, access list and mandatory label of `path`: `AccessCheck` needs the owner and the group, and the
/// label makes it apply the no-write-up rule.
fn descriptor_of(path: &Path) -> io::Result<LocalMemory> {
    let name = wide(path);
    let parts = OWNER_SECURITY_INFORMATION
        | GROUP_SECURITY_INFORMATION
        | DACL_SECURITY_INFORMATION
        | LABEL_SECURITY_INFORMATION;
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `name` is NUL-terminated and outlives the call; the owner, group and list pointers may be null, since the
    // descriptor holds them; the call writes the descriptor it allocates with LocalAlloc to `descriptor`.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            parts,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    // The descriptor in a binding whose address is never taken, checked before it is owned.
    let descriptor = descriptor;
    if descriptor.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows returned no security descriptor"));
    }
    Ok(LocalMemory(descriptor))
}

/// The user's filtered token, the token a non-elevated process of the user gets (design part 3.6, Ruling W17), as an
/// identification-level impersonation token at medium integrity: the linked token when this process's token is the
/// elevated half of a split token, else a limited copy of this process's token.
pub(super) fn filtered_token() -> io::Result<OwnedHandle> {
    let own = process_token()?;
    if elevation_type(own.as_raw_handle())? == ElevationType::Full {
        linked_token(own.as_raw_handle())
    } else {
        limited_token(&own, SecurityIdentification)
    }
}

/// This process's token, open with `TOKEN_QUERY` and `TOKEN_DUPLICATE`.
pub(super) fn process_token() -> io::Result<OwnedHandle> {
    let mut raw: HANDLE = null_mut();
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing; the call writes the token's handle to
    // `raw`.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    owned(raw)
}

/// A limited copy of `token`, open with `TOKEN_DUPLICATE`: `CreateRestrictedToken(LUA_TOKEN)` (LUA: limited user
/// account) makes the Administrators group deny-only, `DuplicateTokenEx` makes it an impersonation token of the level
/// `level` (identification is enough for `AccessCheck`), and its integrity level is set to medium.
pub(super) fn limited_token(token: &OwnedHandle, level: SECURITY_IMPERSONATION_LEVEL) -> io::Result<OwnedHandle> {
    let mut raw: HANDLE = null_mut();
    // SAFETY: the token is open with TOKEN_DUPLICATE; no SID or privilege list is passed, so each count is 0 and each
    // pointer null; the call writes the new token's handle to `raw`.
    let made = unsafe {
        CreateRestrictedToken(token.as_raw_handle(), LUA_TOKEN, 0, null(), 0, null(), 0, null(), &mut raw)
    };
    if made == 0 {
        return Err(io::Error::last_os_error());
    }
    let restricted = owned(raw)?;
    let mut raw: HANDLE = null_mut();
    let access = TOKEN_QUERY | TOKEN_ADJUST_DEFAULT | TOKEN_IMPERSONATE;
    // SAFETY: the restricted token has the access of the token it came from, TOKEN_DUPLICATE among it; the attributes
    // pointer may be null, for a default descriptor and a handle no child inherits; the call writes the copy's handle
    // to `raw`.
    let copied = unsafe {
        DuplicateTokenEx(
            restricted.as_raw_handle(),
            access,
            null(),
            level,
            TokenImpersonation,
            &mut raw,
        )
    };
    if copied == 0 {
        return Err(io::Error::last_os_error());
    }
    let limited = owned(raw)?;
    set_medium_integrity(&limited)?;
    Ok(limited)
}

/// Sets `token`'s integrity level, open with `TOKEN_ADJUST_DEFAULT`, to medium. Def: T3-7. Use: T3-7, PR #14 review
/// round 1 (R43).
pub(crate) fn set_medium_integrity(token: &OwnedHandle) -> io::Result<()> {
    let text = wide(MEDIUM_INTEGRITY_SID);
    let mut sid: PSID = null_mut();
    // SAFETY: `text` is NUL-terminated and outlives the call; the call writes the SID it allocates with LocalAlloc to
    // `sid`.
    if unsafe { ConvertStringSidToSidW(text.as_ptr(), &mut sid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // The SID in a binding whose address is never taken, checked before it is owned.
    let sid = sid;
    if sid.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows returned no SID"));
    }
    let sid = LocalMemory(sid);
    let label = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: sid.0, Attributes: SE_GROUP_INTEGRITY } };
    // SAFETY: the token is open with TOKEN_ADJUST_DEFAULT; `label` is the TOKEN_MANDATORY_LABEL that
    // TokenIntegrityLevel reads, the length passed is its size, and the SID it points at lives in `sid` until after
    // the call.
    let set = unsafe {
        SetTokenInformation(
            token.as_raw_handle(),
            TokenIntegrityLevel,
            (&label as *const TOKEN_MANDATORY_LABEL).cast(),
            size_of::<TOKEN_MANDATORY_LABEL>() as u32,
        )
    };
    if set == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The rights `token` is granted on the object `descriptor` describes; 0 when the check denies every right.
/// `MAXIMUM_ALLOWED` returns every right granted, so the caller's answer is "any write right", not "every write
/// right". A general right, such as GENERIC_ALL, counts as the rights of a file that it stands for: Windows writes
/// those into the list of a file, and may leave a general one in a list that came as a text.
fn granted_access(descriptor: PSECURITY_DESCRIPTOR, token: &OwnedHandle) -> io::Result<u32> {
    let mapping = GENERIC_MAPPING {
        GenericRead: FILE_GENERIC_READ,
        GenericWrite: FILE_GENERIC_WRITE,
        GenericExecute: FILE_GENERIC_EXECUTE,
        GenericAll: FILE_ALL_ACCESS,
    };
    let mut privileges = [0u32; PRIVILEGE_UNITS];
    let mut length = size_of_val(&privileges) as u32;
    let (mut granted, mut status) = (0u32, 0);
    // SAFETY: the descriptor is valid and outlives the call, as every caller passes it (one that lacks a part
    // AccessCheck needs fails the call, it is not read out of bounds); the token handle is open while `token` lives;
    // `mapping` outlives the call; `privileges` is `length` bytes of `u32`s, aligned for the PRIVILEGE_SET the call
    // writes to it; the call writes the rights and the status to `granted` and `status`.
    let checked = unsafe {
        AccessCheck(
            descriptor,
            token.as_raw_handle(),
            MAXIMUM_ALLOWED,
            &mapping,
            privileges.as_mut_ptr().cast::<PRIVILEGE_SET>(),
            &mut length,
            &mut granted,
            &mut status,
        )
    };
    if checked == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both pointers are to live locals; the call rewrites `granted` in place.
    unsafe { MapGenericMask(&mut granted, &mapping) };
    Ok(if status != 0 { granted } else { 0 })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use lazymkv_core::job::Tool;
    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::System::Time::SystemTimeToFileTime;

    use super::WinHost;
    use crate::testutil::reg_query;
    use crate::win::{own_token, wide};
    use crate::Host;

    /// The key `reg query` reads the Program Files folders from.
    const CURRENT_VERSION: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion";
    /// The key `reg query` reads an account's profile folder from, below it under the account's SID.
    const PROFILE_LIST: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
    /// The LAZYMKV_TEST_HELPER value that makes `install_paths_child` write its install paths and its debug log.
    const INSTALL_PATHS_CHILD: &str = "print-install-paths";

    /// The machine may have no optical drive, so only the call and the form of its answer are tested.
    #[test]
    fn the_optical_drives_are_a_list_without_a_disc_too() {
        let drives = WinHost::new().optical_drives();
        assert!(drives.is_sorted(), "{drives:?}");
        for drive in &drives {
            assert!(matches!(drive.as_bytes(), [b'A'..=b'Z', b':']), "{drives:?}");
        }
    }

    /// `local_time`'s text back into its fields.
    fn fields(text: &str) -> SYSTEMTIME {
        let at = |from: usize, to: usize| text[from..to].parse::<u16>().unwrap();
        SYSTEMTIME { wYear: at(0, 4), wMonth: at(5, 7), wDayOfWeek: 0, wDay: at(8, 10), wHour: at(11, 13),
            wMinute: at(14, 16), wSecond: at(17, 19), wMilliseconds: at(20, 23) }
    }

    /// A local SYSTEMTIME as 100-nanosecond ticks, so two local readings can be subtracted.
    fn ticks(time: &SYSTEMTIME) -> i64 {
        let mut file = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        // SAFETY: both pointers are to live locals of the declared types.
        assert_ne!(unsafe { SystemTimeToFileTime(time, &mut file) }, 0);
        (i64::from(file.dwHighDateTime) << 32) | i64::from(file.dwLowDateTime)
    }

    fn local_now() -> SYSTEMTIME {
        let mut time = fields("1601-01-01 00:00:00.000");
        // SAFETY: GetLocalTime writes the struct it is given.
        unsafe { GetLocalTime(&mut time) };
        time
    }

    /// The byte count of `HKCU\Software\MakeMKV\app_Key`, read without its data.
    fn app_key_bytes() -> Option<u32> {
        let (key, value) = (wide(r"Software\MakeMKV"), wide("app_Key"));
        let mut bytes = 0u32;
        // SAFETY: a size query: no type or data pointer; `bytes` receives the count.
        let status = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(),
                std::ptr::null_mut(), &mut bytes)
        };
        (status == 0).then_some(bytes)
    }

    #[test]
    fn local_time_matches_get_local_time_within_a_second() {
        let host = WinHost::new();
        let ours = host.local_time(host.now_ms());
        let windows = local_now();
        assert_eq!(ours.len(), 23, "{ours}");
        // GetLocalTime moves at the timer tick and now_ms at the precise clock, so they are compared by distance.
        let apart_ms = (ticks(&fields(&ours)) - ticks(&windows)).abs() / 10_000;
        assert!(apart_ms < 1_000, "{ours} is {apart_ms} ms from GetLocalTime");
    }

    #[test]
    fn local_date_is_the_first_ten_characters_of_local_time() {
        let host = WinHost::new();
        let (first, time, last) = (host.local_date(), host.local_time(host.now_ms()), host.local_date());
        assert_eq!(first.len(), 10, "{first}");
        // Equal dates around the read mean no midnight passed between them.
        if first == last {
            assert_eq!(&time[..10], first);
        }
    }

    #[test]
    fn the_process_list_holds_this_test_binary() {
        let exe = std::env::current_exe().unwrap();
        let own = exe.file_stem().unwrap().to_string_lossy().to_lowercase();
        let names: Vec<String> = WinHost::new()
            .running_processes()
            .iter()
            .map(|name| name.to_lowercase().trim_end_matches(".exe").to_string())
            .collect();
        // Only the count is printed: the list is the machine's.
        assert!(names.contains(&own), "{own} is not among {} names", names.len());
    }

    #[test]
    fn the_system_drive_has_a_label_or_none_without_error() {
        let host = WinHost::new();
        let drive = std::env::var("SystemDrive").unwrap();
        // Some: the volume answered (its label may be empty). None: the path is not a volume root.
        assert!(host.volume_label(&PathBuf::from(format!(r"{drive}\"))).is_some());
        assert!(host.volume_label(&PathBuf::from(&drive)).is_some());
        assert_eq!(host.volume_label(&Scratch::new("host-label").0.join("absent")), None);
    }

    /// Review round 1 of pull request 3 (V14): the debug log is MakeMKV_log.txt in the folder that `ProfileImagePath`
    /// under HKLM's ProfileList names for this process's SID, read here by `reg query` in a child process, with its
    /// `%SystemDrive%` replaced by the system drive as `program_data_is_derived_from_the_registry` does. In this
    /// process, whose USERPROFILE nothing planted, it is also where MakeMKV writes its log.
    #[test]
    fn the_debug_log_is_makemkv_log_txt_in_the_registrys_profile() {
        let sid = own_token().unwrap().user_sid;
        let value = reg_query(&format!(r"{PROFILE_LIST}\{sid}"), "ProfileImagePath");
        assert!(value.is_some(), "the registry names no profile folder for this process's account");
        let drive = std::env::var("SystemDrive").expect("Windows sets SystemDrive");
        let expected = PathBuf::from(value.unwrap().replacen("%SystemDrive%", &drive, 1)).join("MakeMKV_log.txt");
        let log = WinHost::new().makemkv_debug_log();
        // assert!, not assert_eq!: a failure would print the profile path, which holds the account name.
        assert!(log.as_ref() == Some(&expected), "the debug log is not MakeMKV_log.txt in the registry's profile");
        let profile = PathBuf::from(std::env::var_os("USERPROFILE").expect("Windows sets USERPROFILE"));
        assert!(log == Some(profile.join("MakeMKV_log.txt")), "the registry's profile is not USERPROFILE here");
    }

    #[test]
    fn the_app_key_is_read_without_being_printed() {
        // More than the terminating NUL means a key is set. Only the two booleans meet the assertion, so a failure
        // prints no key (S61, design part 7.2).
        let set = app_key_bytes().is_some_and(|bytes| bytes > 2);
        assert_eq!(WinHost::new().makemkv_app_key().is_some(), set);
    }

    #[test]
    fn default_install_paths_are_the_registrys_program_files_folders_and_none_for_ffprobe() {
        // Whole-branch review F1: the folders are the HKLM values, read here by `reg query` in a child process.
        let folder = |value: &str| PathBuf::from(reg_query(CURRENT_VERSION, value).expect("a Program Files value"));
        let host = WinHost::new();
        let makemkvcon = folder("ProgramFilesDir (x86)").join(r"MakeMKV\makemkvcon64.exe");
        assert_eq!(host.default_install_path(Tool::Makemkvcon), Some(makemkvcon));
        let mkvmerge = folder("ProgramFilesDir").join(r"MKVToolNix\mkvmerge.exe");
        assert_eq!(host.default_install_path(Tool::Mkvmerge), Some(mkvmerge));
        for tool in [Tool::Ffprobe, Tool::Ffmpeg, Tool::Java] {
            assert_eq!(host.default_install_path(tool), None, "{tool:?}");
        }
    }

    /// Whole-branch review F1: a child whose `ProgramFiles` and `ProgramFiles(x86)` name a temporary folder, as a user
    /// variable a non-elevated process set would, finds the same install paths as this process. A child process, since
    /// `set_var` here would race the other tests.
    #[test]
    fn the_program_files_variables_do_not_move_the_install_paths() {
        let planted = Scratch::new("host-program-files");
        let text = child_lines(&[("ProgramFiles", planted.0.as_path()), ("ProgramFiles(x86)", planted.0.as_path())]);
        let host = WinHost::new();
        for (tool, name) in [(Tool::Makemkvcon, "makemkvcon"), (Tool::Mkvmerge, "mkvmerge")] {
            let ours = host.default_install_path(tool);
            assert!(ours.is_some(), "this process has no {name} install path");
            let expected = install_path_line(name, ours.as_deref());
            let theirs = text.lines().find(|line| line.starts_with(&format!("install-path {name} ")));
            // Only booleans reach the message: a moved path names the temporary folder, which holds the account name.
            assert!(
                theirs == Some(expected.as_str()),
                "the child's {name} path differs from this process's; it lies under the planted folder: {}",
                theirs.is_some_and(|line| line.contains(&*planted.0.to_string_lossy()))
            );
        }
    }

    /// Review round 1 of pull request 3 (V14): a child whose USERPROFILE names a temporary folder, as a user variable
    /// a non-elevated process set would, finds the same debug log as this process. A child process, as above.
    #[test]
    fn the_profile_variable_does_not_move_the_debug_log() {
        let planted = Scratch::new("host-profile");
        let text = child_lines(&[("USERPROFILE", planted.0.as_path())]);
        let ours = WinHost::new().makemkv_debug_log();
        assert!(ours.is_some(), "this process has no debug log path");
        let expected = debug_log_line(ours.as_deref());
        let theirs = text.lines().find(|line| line.starts_with("debug-log "));
        // Only booleans reach the message: a moved path names the temporary folder, which holds the account name.
        assert!(
            theirs == Some(expected.as_str()),
            "the child's debug log differs from this process's; it lies under the planted folder: {}",
            theirs.is_some_and(|line| line.contains(&*planted.0.to_string_lossy()))
        );
    }

    /// The standard output of `install_paths_child`, run with each of `variables` set as a user variable a
    /// non-elevated process set would be; the calling test fails when the child does.
    fn child_lines(variables: &[(&str, &Path)]) -> String {
        let mut child = Command::new(std::env::current_exe().unwrap());
        child.args(["--exact", "win::host::tests::install_paths_child", "--ignored", "--nocapture"]);
        child.env("LAZYMKV_TEST_HELPER", INSTALL_PATHS_CHILD);
        for (name, value) in variables {
            child.env(name, value);
        }
        let output = child.output().unwrap();
        assert!(output.status.success(), "the child failed: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// The line `install_paths_child` writes for one tool's install path.
    fn install_path_line(name: &str, path: Option<&Path>) -> String {
        format!("install-path {name} {}", path.map_or("none".to_string(), |path| path.display().to_string()))
    }

    /// The line `install_paths_child` writes for the debug log's path.
    fn debug_log_line(path: Option<&Path>) -> String {
        format!("debug-log {}", path.map_or("none".to_string(), |path| path.display().to_string()))
    }

    /// The child `the_program_files_variables_do_not_move_the_install_paths` and
    /// `the_profile_variable_does_not_move_the_debug_log` start: this test binary running only this test, which writes
    /// one `install_path_line` per tool and the `debug_log_line` when LAZYMKV_TEST_HELPER names `INSTALL_PATHS_CHILD`,
    /// and does nothing otherwise.
    #[test]
    #[ignore]
    fn install_paths_child() {
        if std::env::var("LAZYMKV_TEST_HELPER").as_deref() != Ok(INSTALL_PATHS_CHILD) {
            return;
        }
        let host = WinHost::new();
        let mut out = std::io::stdout();
        let mut lines: Vec<String> = [(Tool::Makemkvcon, "makemkvcon"), (Tool::Mkvmerge, "mkvmerge")]
            .into_iter()
            .map(|(tool, name)| install_path_line(name, host.default_install_path(tool).as_deref()))
            .collect();
        lines.push(debug_log_line(host.makemkv_debug_log().as_deref()));
        for line in lines {
            // A line of its own, apart from the test harness's progress text.
            out.write_all(format!("\n{line}\n").as_bytes()).unwrap();
        }
        out.flush().unwrap();
    }

    #[test]
    fn a_fresh_temp_folder_is_user_writable() {
        let scratch = Scratch::new("host-writable");
        let dir = &scratch.0;
        let file = dir.join("tool.exe");
        fs::write(&file, b"x").unwrap();
        let host = WinHost::new();
        assert!(host.user_writable(dir));
        assert!(host.user_writable(&file));
    }

    #[test]
    fn the_windows_folder_is_not_user_writable() {
        let system32 = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let host = WinHost::new();
        assert!(!host.user_writable(&system32));
        assert!(!host.user_writable(&system32.join("cmd.exe")));
    }

    #[test]
    fn a_path_that_cannot_be_read_counts_as_writable() {
        // Ruling W17: any failure answers true, so a lookup never trusts what it could not judge.
        assert!(WinHost::new().user_writable(&Scratch::new("host-absent").0.join("absent")));
    }
}
