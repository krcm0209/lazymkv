//! The container's profile. Windows starts a container process only when its container has a profile: a folder tree
//! under the user's local application data (`...\Packages\<name>`, made with entries that let the container write)
//! and a registry key under the user's hive (also writable by it). The set-up makes the profile and takes every entry
//! of the container off both, so that the profile gives a contained program nowhere to write; every launch reads back
//! that the folder's root, `AC` and `AC\Temp` carry none and that the container, asking for its own key with write
//! access, is refused. The profile's paths are the user's and are never printed.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_BAD_PATHNAME, ERROR_BUFFER_OVERFLOW, ERROR_ENVVAR_NOT_FOUND,
    ERROR_FILENAME_EXCED_RANGE, ERROR_FILE_NOT_FOUND, ERROR_INVALID_NAME, ERROR_NOT_FOUND, ERROR_NO_MORE_ITEMS,
    ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, GetAppContainerFolderPath, GetAppContainerRegistryLocation,
};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, FreeSid, RevertToSelf, SecurityImpersonation, TokenImpersonation, PSID, TOKEN_DUPLICATE,
    TOKEN_IMPERSONATE, TOKEN_QUERY,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, OPEN_EXISTING,
    READ_CONTROL, SYNCHRONIZE, WRITE_DAC,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_CREATE_SUB_KEY, KEY_ENUMERATE_SUB_KEYS,
    KEY_SET_VALUE, REG_OPTION_OPEN_LINK,
};
use windows_sys::Win32::System::Threading::SetThreadToken;

use super::acl::{self, Op};
use super::check;
use super::fs::{self, Kind, Want, SHARE_ALL};
use super::job::Job;
use super::process::{self, Spec, Suspended};
use super::sid::{self, Sid, PROFILE_NAME};
use super::walk::{self, WALK_DEPTH};
use super::{failed, hr_error, hr_from, last_error, token, wide, Handle};
use crate::args::{Caps, PATH_LIMIT};
use crate::env::{command_line, COMMAND_LINE_LIMIT};
use crate::line::{Failure, EXIT_SETUP};

/// The profile's name as Windows shows it, and its description: plain product words.
const DISPLAY_NAME: &str = "lazymkv menu maps";
const DESCRIPTION: &str = "Reads disc menus for lazymkv, contained";

/// What the set-up took off: the container's entries on the profile's folder tree and on its key tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stripped {
    pub(crate) removed_folder: u32,
    pub(crate) removed_key: u32,
}

/// An open registry key, closed when dropped.
struct Key(HKEY);

impl Key {
    fn close(self) -> Result<(), Failure> {
        let raw = self.0;
        std::mem::forget(self);
        // SAFETY: `raw` was owned by the `Key` just forgotten, so it is open and closed exactly once, here.
        let e = unsafe { RegCloseKey(raw) };
        if e != ERROR_SUCCESS {
            return Err(Failure { call: "RegCloseKey", error: e });
        }
        Ok(())
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key is owned by this value and closed once, here; a failure leaves nothing to undo.
        unsafe { RegCloseKey(self.0) };
    }
}

/// The profile's key by its path under the user's hive (named for the container): used by the set-up only, when the
/// container itself can no longer ask for it (its entries are gone, as after an earlier set-up).
fn key_path() -> String {
    format!(
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Storage\{PROFILE_NAME}"
    )
}

/// Checks the form of the folder Windows names for the profile (`...\Packages\<name>\AC`, or the root itself) and
/// returns the root: a folder named for the container inside `Packages`, on a drive.
fn root_of(path: &str) -> Result<String, Failure> {
    if path.len() >= PATH_LIMIT {
        return Err(Failure { call: "profile_folder_form", error: ERROR_FILENAME_EXCED_RANGE });
    }
    let form = Failure { call: "profile_folder_form", error: ERROR_BAD_PATHNAME };
    let mut root = path.trim_end_matches('\\');
    if let Some((parent, last)) = root.rsplit_once('\\') {
        if last.eq_ignore_ascii_case("AC") {
            root = parent;
        }
    }
    let b = root.as_bytes();
    if b.len() < 4 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return Err(form);
    }
    let mut parts = root.rsplit('\\');
    let (name, packages) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if !name.eq_ignore_ascii_case(PROFILE_NAME) || !packages.eq_ignore_ascii_case("Packages") {
        return Err(form);
    }
    Ok(root.to_string())
}

/// The profile folder's root, from `GetAppContainerFolderPath`.
fn root_path(container: &Sid) -> Result<String, Failure> {
    let text = wide(&sid::text(container)?);
    let mut p = null_mut();
    // SAFETY: `text` is NUL-terminated and outlives the call; the call writes a path it allocated with CoTaskMemAlloc
    // to `p`, freed below.
    let hr = unsafe { GetAppContainerFolderPath(text.as_ptr(), &mut p) };
    if hr < 0 || p.is_null() {
        return Err(Failure { call: "GetAppContainerFolderPath", error: hr_error(hr) });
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
    let path =
        String::from_utf16(&units).map_err(|_| Failure { call: "profile_folder_form", error: ERROR_INVALID_NAME })?;
    root_of(&path)
}

/// The profile folder's root, opened without following it, with `access`; it must be a plain folder.
fn open_root(container: &Sid, access: u32) -> Result<Handle, Failure> {
    let path = wide(&format!(r"\\?\{}", root_path(container)?));
    // SAFETY: `path` is NUL-terminated and outlives the call; a null security-attributes pointer makes the handle not
    // inheritable; no template is given.
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            access | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            SHARE_ALL,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    let error = last_error();
    // SAFETY: `raw` is what CreateFileW just returned: INVALID_HANDLE_VALUE or a new handle nothing else owns.
    let h = unsafe { Handle::adopt(raw) }.ok_or(Failure { call: "CreateFileW_profile", error })?;
    if fs::info(&h)?.kind != Kind::Folder {
        return Err(Failure { call: "profile_folder_form", error: ERROR_BAD_PATHNAME });
    }
    Ok(h)
}

/// How many entries of the container one object's list holds; no list at all lets everyone in, the container too,
/// and counts as one.
fn count(object: &Handle, container: &Sid) -> Result<u32, Failure> {
    let entries = acl::entries(object).map_err(|f| match f.call {
        "GetSecurityInfo" => Failure { call: "GetSecurityInfo_check", error: f.error },
        _ => f,
    })?;
    Ok(entries.map_or(1, |list| list.iter().filter(|a| a.is_for(container)).count() as u32))
}

/// The container's entries on the profile's root, `AC` and `AC\Temp` (the last two when they exist; a link is refused),
/// read as the launcher. Each folder below the root is opened by its one name relative to its parent's handle.
pub(crate) fn folder_entries(container: &Sid) -> Result<u32, Failure> {
    let root = open_root(container, READ_CONTROL)?;
    let mut total = count(&root, container)?;
    let mut parent = root;
    for name in ["AC", "Temp"] {
        let units: Vec<u16> = name.encode_utf16().collect();
        let child = match fs::open_child(&parent, &units, Want::Read) {
            Ok(c) => c,
            Err(f) if fs::is_gone(f) => break,
            Err(f) => return Err(Failure { call: "CreateFileW_profile", error: f.error }),
        };
        if child.kind != Kind::Folder {
            return Err(Failure { call: "profile_folder_form", error: ERROR_BAD_PATHNAME });
        }
        total += count(&child.handle, container)?;
        parent = child.handle;
    }
    Ok(total)
}

/// Asks `GetAppContainerRegistryLocation` for the profile's key with `ask`, as the container: the call names the key
/// of the container the calling thread runs as, so this thread impersonates the token of `p` (a contained process
/// held suspended: it has run nothing) for that one call. The answer, and a key when one was handed out.
fn ask_key(p: &Suspended, ask: u32) -> Result<(i32, Option<Key>), Failure> {
    let tok = check::open_token(p, TOKEN_DUPLICATE | TOKEN_QUERY, "OpenProcessToken_profile")?;
    let mut raw = null_mut();
    let (access, level, kind) = (TOKEN_IMPERSONATE | TOKEN_QUERY, SecurityImpersonation, TokenImpersonation);
    // SAFETY: `tok` is open with TOKEN_DUPLICATE; no security attributes are given; the call writes a new
    // impersonation token's handle to `raw`, owned below.
    let made = unsafe { DuplicateTokenEx(tok.raw(), access, null(), level, kind, &mut raw) };
    if made == 0 {
        return Err(failed("DuplicateTokenEx"));
    }
    // SAFETY: DuplicateTokenEx succeeded, so `raw` is a new handle that nothing else owns.
    let imp = unsafe { Handle::adopt(raw) }.ok_or(Failure { call: "DuplicateTokenEx", error: 0 })?;
    drop(tok);
    // SAFETY: a null thread pointer names the calling thread; `imp` is an impersonation token with TOKEN_IMPERSONATE.
    // Nothing else runs on this thread until RevertToSelf below.
    if unsafe { SetThreadToken(null(), imp.raw()) } == 0 {
        return Err(failed("SetThreadToken"));
    }
    let mut k: HKEY = null_mut();
    // SAFETY: the call writes a key it opened to `k` (null when it opened none); the key is owned below.
    let hr = unsafe { GetAppContainerRegistryLocation(ask, &mut k) };
    let key = (!k.is_null()).then_some(Key(k));
    // SAFETY: the call takes nothing and ends this thread's impersonation.
    if unsafe { RevertToSelf() } == 0 {
        // Still the container: nothing more may happen here; the walks that take the grants away then fail loudly.
        return Err(failed("RevertToSelf"));
    }
    drop(imp);
    Ok((hr, if hr < 0 { None } else { key }))
}

/// The container, asking for its own key with each write right alone, must be refused with access denied exactly. A
/// key handed out is `check_profile_key` (its error the right asked); any other answer is the call's own failure.
pub(crate) fn key_refused(p: &Suspended) -> Result<(), Failure> {
    for ask in [KEY_SET_VALUE, KEY_CREATE_SUB_KEY] {
        let (hr, key) = ask_key(p, ask)?;
        if hr >= 0 || key.is_some() {
            return Err(Failure { call: "check_profile_key", error: ask });
        }
        if hr != hr_from(ERROR_ACCESS_DENIED) {
            return Err(Failure { call: "GetAppContainerRegistryLocation", error: hr_error(hr) });
        }
    }
    Ok(())
}

/// The profile's key, opened as the launcher with `want`. The container is asked first (with no access, then
/// READ_CONTROL) and the key it names is opened again; when it is refused (its entries are gone, as after an earlier
/// set-up), the key is opened by its path.
fn profile_key(p: &Suspended, want: u32) -> Result<Key, Failure> {
    let mut last = 0;
    for ask in [0, READ_CONTROL] {
        let (hr, key) = ask_key(p, ask)?;
        last = hr;
        if let (true, Some(k0)) = (hr >= 0, key) {
            let mut k: HKEY = null_mut();
            let empty = wide("");
            // SAFETY: `k0` is an open key; the empty name opens the same key again with `want`; the call writes the
            // new key to `k`, owned below.
            let e = unsafe { RegOpenKeyExW(k0.0, empty.as_ptr(), 0, want, &mut k) };
            if e != ERROR_SUCCESS {
                return Err(Failure { call: "RegOpenKeyExW_profile", error: e });
            }
            return Ok(Key(k));
        }
    }
    if last != hr_from(ERROR_ACCESS_DENIED) {
        return Err(Failure { call: "GetAppContainerRegistryLocation", error: hr_error(last) });
    }
    let path = wide(&key_path());
    let mut k: HKEY = null_mut();
    // SAFETY: `path` is NUL-terminated and outlives the call; the call writes the opened key to `k`, owned below.
    let e = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, want, &mut k) };
    if e != ERROR_SUCCESS {
        return Err(Failure { call: "profile_key_path", error: e });
    }
    Ok(Key(k))
}

/// Takes the container's entries off `key` and every key below it, at most `WALK_DEPTH` levels down. Subkeys are
/// opened as links where they are links (`REG_OPTION_OPEN_LINK`), so a link's own entries go and its target is never
/// reached. A subkey gone since it was listed is passed over.
fn strip_keys(key: &Key, container: &Sid, depth: u32, removed: &mut u32) -> Result<(), Failure> {
    *removed += acl::strip_key(key.0, container)?;
    for i in 0.. {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: `key` is open with KEY_ENUMERATE_SUB_KEYS; `name` holds `len` units; the call writes the `i`th
        // subkey's NUL-terminated name and its length; no class or time is asked for.
        let e = unsafe {
            RegEnumKeyExW(key.0, i, name.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut())
        };
        if e == ERROR_NO_MORE_ITEMS {
            break;
        }
        if e != ERROR_SUCCESS {
            return Err(Failure { call: "RegEnumKeyExW", error: e });
        }
        if depth >= WALK_DEPTH {
            return Err(Failure { call: "reg_walk_depth", error: ERROR_BUFFER_OVERFLOW });
        }
        let mut sub: HKEY = null_mut();
        let access = READ_CONTROL | WRITE_DAC | KEY_ENUMERATE_SUB_KEYS;
        // SAFETY: `key` is open; `name` is the NUL-terminated name just listed; the call writes the subkey, opened as
        // the link itself where it is one, to `sub`, owned below.
        let e = unsafe { RegOpenKeyExW(key.0, name.as_ptr(), REG_OPTION_OPEN_LINK, access, &mut sub) };
        if e == ERROR_FILE_NOT_FOUND {
            continue;
        }
        if e != ERROR_SUCCESS {
            return Err(Failure { call: "RegOpenKeyExW", error: e });
        }
        let sub = Key(sub);
        strip_keys(&sub, container, depth + 1, removed)?;
        sub.close()?;
    }
    Ok(())
}

/// The held process's environment: the launcher's own four profile variables. It never runs; they only let Windows
/// make it (a container process is refused without them).
fn held_environment() -> Result<Vec<u16>, Failure> {
    use std::os::windows::ffi::OsStrExt;
    let mut block = Vec::new();
    // Sorted without regard to case, as an environment block must be.
    for name in ["APPDATA", "LOCALAPPDATA", "SystemRoot", "USERPROFILE"] {
        let value = std::env::var_os(name).filter(|v| !v.is_empty());
        let value = value.ok_or(Failure { call: "setup_env", error: ERROR_ENVVAR_NOT_FOUND })?;
        block.extend(name.encode_utf16());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// The set-up's held process: a suspended contained copy of the launcher's own program, made through the same start
/// as a launch's program, in a job that ends it when closed, from the restricted token. It is never resumed.
struct Held {
    process: Suspended,
    job: Job,
    _token: token::Token,
}

impl Held {
    fn start(container: &Sid) -> Result<Held, Failure> {
        let exe = std::env::current_exe()
            .map_err(|e| Failure { call: "GetModuleFileNameW", error: e.raw_os_error().unwrap_or(0) as u32 })?;
        let bad = Failure { call: "GetModuleFileNameW", error: ERROR_INVALID_NAME };
        let program = exe.to_str().ok_or(bad)?;
        let folder = exe.parent().and_then(|f| f.to_str()).ok_or(bad)?;
        let cmd = command_line(program, &[]);
        if cmd.len() > COMMAND_LINE_LIMIT {
            return Err(Failure { call: "command_line", error: ERROR_FILENAME_EXCED_RANGE });
        }
        let env = held_environment()?;
        let job = Job::new(Caps::default().mem_mb)?;
        // It never runs: a caller without a logon group may still set up.
        let tok = token::restricted(false)?;
        let spec = Spec {
            program,
            command_line: &cmd,
            environment: &env,
            folder,
            token: &tok,
            container,
            job: &job,
            desktop: None,
            std: None,
            kept: &[],
        };
        let process = process::start_suspended(&spec)?;
        Ok(Held { process, job, _token: tok })
    }

    /// Ends the held process by its job, then by itself (in case the job's end did not reach it), and waits for it at
    /// most ten seconds. The job must then hold no process; a failure of either end is reported, the job's first.
    fn end(self) -> Result<(), Failure> {
        let by_job = self.job.end(EXIT_SETUP as u32);
        let by_itself = self.process.end(EXIT_SETUP as u32).map_err(|f| match f.call {
            "WaitForSingleObject_end" => Failure { call: "WaitForSingleObject_held", error: f.error },
            _ => f,
        });
        by_job?;
        by_itself?;
        // The job's count of processes lags their end a little; its end waits for it again.
        let left = self.job.end(EXIT_SETUP as u32)?;
        if left != 0 {
            return Err(Failure { call: "TerminateJobObject", error: left });
        }
        Ok(())
    }
}

/// Makes the container's profile for the calling user (one that exists already is taken as it is) and takes every
/// entry of the container off its folder tree and its key tree, then reads back, through a held contained process,
/// that the container is refused on the profile's folders and key. Touches no other folder and needs no raised
/// rights. Safe to repeat.
pub(crate) fn make_and_strip() -> Result<Stripped, Failure> {
    let container = sid::container()?;
    let (name, display, description) = (wide(PROFILE_NAME), wide(DISPLAY_NAME), wide(DESCRIPTION));
    let mut psid: PSID = null_mut();
    // SAFETY: the three strings are NUL-terminated and outlive the call; no capability is given; on success the call
    // writes a SID it allocated to `psid`, freed below.
    let hr = unsafe {
        CreateAppContainerProfile(name.as_ptr(), display.as_ptr(), description.as_ptr(), null(), 0, &mut psid)
    };
    if hr >= 0 && !psid.is_null() {
        // SAFETY: `psid` is the SID the call allocated, freed once, here (the container's identity is derived anew).
        unsafe { FreeSid(psid) };
    } else if hr != hr_from(ERROR_ALREADY_EXISTS) {
        return Err(Failure { call: "CreateAppContainerProfile", error: hr_error(hr) });
    }
    let held = Held::start(&container)?;
    check::token(&held.process, &container)?;
    let key = profile_key(&held.process, READ_CONTROL | WRITE_DAC | KEY_ENUMERATE_SUB_KEYS)?;
    let root = open_root(&container, READ_CONTROL | WRITE_DAC)?;
    let removed_folder = walk::apply(&root, Op::Strip, &container)?;
    drop(root);
    let mut removed_key = 0;
    strip_keys(&key, &container, 0, &mut removed_key)?;
    key.close()?;
    check::profile(&held.process, &container)?;
    held.end()?;
    Ok(Stripped { removed_folder, removed_key })
}

/// Deletes the container's profile, its folder tree and its key; one that is not there is no failure.
pub(crate) fn delete() -> Result<(), Failure> {
    let name = wide(PROFILE_NAME);
    // SAFETY: `name` is NUL-terminated and outlives the call.
    let hr = unsafe { DeleteAppContainerProfile(name.as_ptr()) };
    let gone = [ERROR_NOT_FOUND, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].map(hr_from);
    if hr < 0 && !gone.contains(&hr) {
        return Err(Failure { call: "DeleteAppContainerProfile", error: hr_error(hr) });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_folder_must_be_the_containers_own() {
        let ok = format!(r"C:\Users\u\AppData\Local\Packages\{PROFILE_NAME}");
        assert_eq!(root_of(&format!(r"{ok}\AC")).unwrap(), ok);
        assert_eq!(root_of(&format!(r"{ok}\ac\")).unwrap(), ok);
        assert_eq!(root_of(&ok).unwrap(), ok);
        for bad in [
            r"C:\Users\u\AppData\Local\Packages\other\AC".to_string(),
            format!(r"C:\Users\u\AppData\Local\NotPackages\{PROFILE_NAME}\AC"),
            format!(r"\\host\share\Packages\{PROFILE_NAME}\AC"),
            format!(r"Packages\{PROFILE_NAME}"),
        ] {
            assert_eq!(root_of(&bad).unwrap_err().call, "profile_folder_form", "{bad}");
        }
        assert!(key_path().ends_with(&format!(r"\AppContainer\Storage\{PROFILE_NAME}")));
    }

    #[test]
    fn the_error_codes_are_windows() {
        assert_eq!(hr_from(ERROR_ACCESS_DENIED) as u32, 0x8007_0005);
        assert_eq!(hr_error(hr_from(ERROR_ACCESS_DENIED)), ERROR_ACCESS_DENIED);
        assert_eq!(hr_error(0x8000_4005u32 as i32), 0x8000_4005);
    }
}
