//! The table's own questions to Windows, asked before the first row: is its token raised, what is the short name of
//! a folder, is there a drive named `CdRom0`, and does the user hold a registry key.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::Storage::FileSystem::{GetShortPathNameW, QueryDosDeviceW};
use windows_sys::Win32::System::Threading::OpenProcessToken;

use windows_sys::Win32::System::Registry::{KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE};

use super::reg::Key;
use super::{this_process, until_nul, zs, Handle};
use crate::probe::Hive;

/// Whether the process's own token is raised (`TokenElevation`): the table's, and the probe's for `clear`. None when it
/// cannot be read.
pub(crate) fn elevated() -> Option<bool> {
    let mut raw: HANDLE = null_mut();
    // SAFETY: the process pseudo-handle needs no closing; `raw` receives a new token handle, owned at once below.
    if unsafe { OpenProcessToken(this_process(), TOKEN_QUERY, &mut raw) } == 0 {
        return None;
    }
    // SAFETY: OpenProcessToken succeeded, so `raw` is an open handle this process owns and nothing else closes.
    let token = unsafe { Handle::adopt(raw) }?;
    let mut info = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
    let into: *mut TOKEN_ELEVATION = &mut info;
    let mut got = 0u32;
    // SAFETY: the token is open with TOKEN_QUERY; `into` points at the class's structure, its size passed.
    let ok = unsafe { GetTokenInformation(token.raw(), TokenElevation, into.cast(), size, &mut got) };
    (ok != 0).then_some(info.TokenIsElevated != 0)
}

/// `path`'s short (8.3) form, as Windows gives it; None when it cannot be read.
pub(crate) fn short_path(path: &str) -> Option<String> {
    let long = zs(path);
    let mut buf = vec![0u16; 2048];
    // SAFETY: `long` is NUL-terminated; `buf` holds the length passed, in units.
    let n = unsafe { GetShortPathNameW(long.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize >= buf.len() {
        return None;
    }
    String::from_utf16(until_nul(&buf)).ok()
}

/// The last part of `path`'s short (8.3) name; None when it cannot be read.
pub(crate) fn short_last_part(path: &str) -> Option<String> {
    short_path(path)?.rsplit('\\').next().map(str::to_string)
}

/// Whether a device named `CdRom0` is there.
pub(crate) fn cd_drive() -> bool {
    let name = zs("CdRom0");
    let mut buf = vec![0u16; 1024];
    // SAFETY: `name` is NUL-terminated; `buf` holds the length passed, in units.
    unsafe { QueryDosDeviceW(name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) != 0 }
}

/// Whether `key` (a path below `HKEY_CURRENT_USER`) opens for the user who runs the table, with the access the `reg`
/// verb asks for, so that a control reading it can succeed. The key is closed at once.
pub(crate) fn user_key(key: &str) -> bool {
    let units: Vec<u16> = key.encode_utf16().collect();
    Key::open(Hive::CurrentUser, &units, KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS).is_ok_and(|k| k.close().is_ok())
}
