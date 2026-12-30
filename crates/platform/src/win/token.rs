//! A process's token and the security descriptors lazymkv builds (design parts 3.2 to 3.5): the facts of a token, a
//! SID's string form, and a descriptor built from SDDL (Security Descriptor Definition Language). For the tests, it
//! also reads an object's owner and access list back as strings.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
#[cfg(test)]
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::core::PWSTR;
use windows_sys::Win32::Foundation::{LocalFree, ERROR_INSUFFICIENT_BUFFER, HANDLE};
#[cfg(test)]
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
#[cfg(test)]
use windows_sys::Win32::Security::Authorization::{
    GetNamedSecurityInfoW, GetSecurityInfo, SE_FILE_OBJECT, SE_OBJECT_TYPE,
};
use windows_sys::Win32::Security::{
    GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation, TokenElevation, TokenElevationType,
    TokenIntegrityLevel, TokenLinkedToken, TokenSessionId, TokenUser, ACL, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_ACCESS_MASK, TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE, TOKEN_INFORMATION_CLASS,
    TOKEN_LINKED_TOKEN, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER,
};
#[cfg(test)]
use windows_sys::Win32::Security::{
    GetAce, GetSecurityDescriptorControl, ACCESS_ALLOWED_ACE, ACE_HEADER, DACL_SECURITY_INFORMATION,
    OWNER_SECURITY_INFORMATION, SE_DACL_PROTECTED,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::mutex::look_up_account;
use super::{wide, LocalMemory};
use crate::security::{user_behind, ElevationType, TokenFacts};

/// The facts of this process's token (design part 3.2): the engine's start check, and the confirmation that the mini
/// PC's SSH session is elevated. Def: T3-2. Use: T3-3, T3-11, T3-12, T3-23.
pub fn own_token() -> io::Result<TokenFacts> {
    // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle that needs no closing.
    facts_of_process(unsafe { GetCurrentProcess() })
}

/// The SID of the user behind this process, by `user_behind`: this process's own, unless it is a raised program under
/// Windows' Administrator protection. Err also when Windows does not give the linked token of a raised half: a task
/// made for this process's own account could then belong to the wrong one and never start (AP-R2).
/// Def: Administrator protection, task 1. Use: `SchTasks`, `AppInstance`, the engine's start and the app's.
pub fn real_user_sid() -> io::Result<String> {
    // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle that needs no closing.
    let token = open_token(unsafe { GetCurrentProcess() }, TOKEN_QUERY)?;
    let own = token_facts(token.as_raw_handle())?;
    let linked = if own.elevated && own.elevation_type == ElevationType::Full {
        let linked = linked_token(token.as_raw_handle())?;
        Some(token_facts(linked.as_raw_handle())?)
    } else {
        None
    };
    Ok(user_behind(&own, linked.as_ref()).to_string())
}

/// The names behind `account_names`: of the own token's user and of the linked token's, where there is one. Each is
/// read by itself, so a failure with one does not hide the other. Def: Administrator protection, task 6. Use:
/// `account_names`.
pub(crate) fn account_names() -> Vec<String> {
    // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle that needs no closing.
    let Ok(token) = open_token(unsafe { GetCurrentProcess() }, TOKEN_QUERY) else {
        return Vec::new();
    };
    let linked = linked_token(token.as_raw_handle()).ok();
    let mut names: Vec<String> = Vec::new();
    for token in std::iter::once(token).chain(linked) {
        let Some(name) = user_name(token.as_raw_handle()) else { continue };
        if !names.iter().any(|there| there.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    names
}

/// The name, without the domain, of the user of `token`, opened with `TOKEN_QUERY`; None when Windows gives none.
fn user_name(token: HANDLE) -> Option<String> {
    let user = variable(token, TokenUser).ok()?;
    // SAFETY: a TokenUser read starts with a TOKEN_USER, whose SID points into the same buffer, alive here.
    let (_, name) = look_up_account(unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid }).ok()?;
    Some(name).filter(|name| !name.is_empty())
}

/// This process's session (`TokenSessionId`), from its token, opened with `TOKEN_QUERY` and closed on every path.
/// Def: the engine step's task 6. Use: `process_session`.
pub(crate) fn own_session() -> io::Result<u32> {
    // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle that needs no closing.
    let token = open_token(unsafe { GetCurrentProcess() }, TOKEN_QUERY)?;
    fixed(token.as_raw_handle(), TokenSessionId)
}

/// The facts of `token`, opened with `TOKEN_QUERY` (design parts 3.2, 3.4). Def: T3-2. Use: T3-2.
pub(crate) fn token_facts(token: HANDLE) -> io::Result<TokenFacts> {
    let user = variable(token, TokenUser)?;
    // SAFETY: a TokenUser read starts with a TOKEN_USER, whose SID points into the same buffer, alive here.
    let user_sid = sid_string(unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid })?;
    let elevation: TOKEN_ELEVATION = fixed(token, TokenElevation)?;
    let elevation_type = elevation_type(token)?;
    let label = variable(token, TokenIntegrityLevel)?;
    // SAFETY: a TokenIntegrityLevel read starts with a TOKEN_MANDATORY_LABEL, whose SID points into the same buffer.
    let integrity_sid = sid_string(unsafe { (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid })?;
    // Ruling T3-2-c: linked when the call returns a token, which closes at once as the handle drops.
    let linked = linked_token(token).is_ok();
    Ok(TokenFacts { user_sid, elevated: elevation.TokenIsElevated != 0, elevation_type, integrity_sid, linked })
}

/// The elevation type of `token`, opened with `TOKEN_QUERY` (design parts 3.2, 3.6): Default for a token that is not
/// split, Full or Limited for the elevated or filtered half of a split token. Def: PR #14 review round 1 (R48).
/// Use: T3-2, T3-7.
pub(crate) fn elevation_type(token: HANDLE) -> io::Result<ElevationType> {
    // 1, 2 and 3 are TokenElevationTypeDefault, TokenElevationTypeFull and TokenElevationTypeLimited.
    match fixed::<TOKEN_ELEVATION_TYPE>(token, TokenElevationType)? {
        1 => Ok(ElevationType::Default),
        2 => Ok(ElevationType::Full),
        3 => Ok(ElevationType::Limited),
        other => {
            let text = format!("the token's elevation type is {other}, not 1, 2 or 3");
            Err(io::Error::new(io::ErrorKind::InvalidData, text))
        }
    }
}

/// The linked token of `token`, opened with `TOKEN_QUERY`: the other half of a split token, owned so that it closes on
/// drop (design parts 3.2, 3.6; Ruling T3-2-c). For the elevated half, Windows returns the filtered half as an
/// identification-level impersonation token at medium integrity. Err when the token has none; a Default token has
/// none. Def: PR #14 review round 1 (R48). Use: T3-2, T3-7.
pub(crate) fn linked_token(token: HANDLE) -> io::Result<OwnedHandle> {
    let link: TOKEN_LINKED_TOKEN = fixed(token, TokenLinkedToken)?;
    // The handle in a binding whose address is never taken, so that the code scanner sees the null check cover its
    // use.
    let linked = link.LinkedToken;
    if linked.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows returned no linked token"));
    }
    // SAFETY: the call opened the linked token for this process, and nothing else owns it.
    Ok(unsafe { OwnedHandle::from_raw_handle(linked) })
}

/// The facts of process `pid`'s token: the pipe's client (T3-11) and its server (T3-12) (design parts 3.3, 3.4).
/// Def: T3-2. Use: T3-11, T3-12.
pub(crate) fn token_of_process(pid: u32) -> io::Result<TokenFacts> {
    // SAFETY: OpenProcess takes no pointer; a null result is checked below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `process` is the open handle OpenProcess just returned, which nothing else owns; it closes as it drops.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    facts_of_process(process.as_raw_handle())
}

/// The facts of the token of `process`, a handle open with at least `PROCESS_QUERY_LIMITED_INFORMATION`; the token is
/// opened with `TOKEN_QUERY` and closed on every path.
fn facts_of_process(process: HANDLE) -> io::Result<TokenFacts> {
    let token = open_token(process, TOKEN_QUERY)?;
    token_facts(token.as_raw_handle())
}

/// The facts of the token of `process`, a handle open with at least `PROCESS_QUERY_LIMITED_INFORMATION`, and the
/// token's session (`TokenSessionId`), from one open of the token, closed on every path (SC-2). Def: the engine step's
/// task 3. Use: `win::user_start`.
pub(crate) fn facts_and_session(process: HANDLE) -> io::Result<(TokenFacts, u32)> {
    let token = open_token(process, TOKEN_QUERY)?;
    let facts = token_facts(token.as_raw_handle())?;
    let session: u32 = fixed(token.as_raw_handle(), TokenSessionId)?;
    Ok((facts, session))
}

/// The token of `process`, a handle open with at least `PROCESS_QUERY_LIMITED_INFORMATION`, opened with `rights` and
/// owned, so that it closes on drop.
pub(super) fn open_token(process: HANDLE, rights: TOKEN_ACCESS_MASK) -> io::Result<OwnedHandle> {
    let mut token: HANDLE = null_mut();
    // SAFETY: `process` is an open process handle, and the call writes the token's handle to `token`.
    if unsafe { OpenProcessToken(process, rights, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // The handle in a binding whose address is never taken, checked before it is owned.
    let token = token;
    if token.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows returned no token"));
    }
    // SAFETY: `token` is the token OpenProcessToken just opened, which nothing else owns; it closes as it drops.
    Ok(unsafe { OwnedHandle::from_raw_handle(token) })
}

/// The variable-size information `class` of `token`, read with two calls, the first for the size, into a buffer of
/// `u64`s so that the structure at its start is aligned.
fn variable(token: HANDLE, class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u64>> {
    let mut size = 0u32;
    // SAFETY: a null buffer of length 0 asks only for the size, which the call writes to `size`.
    if unsafe { GetTokenInformation(token, class, null_mut(), 0, &mut size) } == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
            return Err(error);
        }
    }
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: the buffer holds at least `size` bytes, the length passed.
    if unsafe { GetTokenInformation(token, class, buffer.as_mut_ptr().cast(), size, &mut size) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(buffer)
}

/// The fixed-size information `class` of `token`, read with one call into the `T` that class writes.
fn fixed<T: Default>(token: HANDLE, class: TOKEN_INFORMATION_CLASS) -> io::Result<T> {
    let mut value = T::default();
    let (pointer, length, mut size) = ((&mut value as *mut T).cast(), size_of::<T>() as u32, 0u32);
    // SAFETY: every caller names the `T` that `class` writes, and `length` is the size of `value`, which `pointer`
    // points at.
    if unsafe { GetTokenInformation(token, class, pointer, length, &mut size) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(value)
}

/// `sid` in its string form, `S-1-5-...` (design parts 3.3, 3.5). Def: T3-2. Use: T3-2, T3-3.
pub(crate) fn sid_string(sid: PSID) -> io::Result<String> {
    let mut text: PWSTR = null_mut();
    // SAFETY: `sid` points at a valid SID, as every caller passes; the call writes the address of the string it
    // allocates with LocalAlloc to `text`.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // The string in a binding whose address is never taken, checked before it is read. The call allocated it with
    // LocalAlloc; `_text` frees it once, as it drops at the end of this function, after the read below.
    let text = text;
    if text.is_null() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows returned no SID string"));
    }
    let _text = LocalMemory(text.cast());
    // SAFETY: `text` is the NUL-terminated string the call allocated, alive until `_text` drops; it is read up to its
    // NUL and copied.
    let string = unsafe {
        let length = (0..).take_while(|&index| *text.add(index) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
    };
    Ok(string)
}

/// A security descriptor built from an SDDL string, freed with `LocalFree` on drop (design parts 3.3 to 3.5).
/// Def: T3-2. Use: T3-2, T3-3, T3-11.
pub(crate) struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    /// The descriptor `sddl` describes, or Windows' refusal of the string (design parts 3.3 to 3.5).
    /// Def: T3-2. Use: T3-2, T3-3, T3-11.
    pub(crate) fn from_sddl(sddl: &str) -> io::Result<Descriptor> {
        let text = wide(sddl);
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: `text` is NUL-terminated and outlives the call; the call writes the descriptor it allocates with
        // LocalAlloc to `descriptor`, and the size pointer may be null.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Descriptor(descriptor))
    }

    /// The descriptor itself (design part 3.5). Def: T3-2. Use: T3-3, `win::open_up`.
    pub(crate) fn as_ptr(&self) -> PSECURITY_DESCRIPTOR {
        self.0
    }

    /// Security attributes that point at this descriptor, with a handle no child inherits; the descriptor must
    /// outlive the call they are passed to (design parts 3.3 to 3.5). Def: T3-2. Use: T3-2, T3-3, T3-11.
    pub(crate) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }

    /// The descriptor's access list, or null when it has none (design part 3.5). Def: T3-2. Use: T3-3.
    pub(crate) fn dacl(&self) -> *mut ACL {
        dacl_of(self.0)
    }

    /// The SID of the descriptor's owner in its string form, or "" when it has none.
    /// Def: the installer's tasks, task 1. Use: `win::task_service`.
    pub(crate) fn owner(&self) -> io::Result<String> {
        owner_of(self.0)
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: the descriptor came from ConvertStringSecurityDescriptorToSecurityDescriptorW, which allocated it
        // with LocalAlloc, and is freed once, here.
        unsafe { LocalFree(self.0) };
    }
}

// SAFETY: the descriptor is written only by the conversion that made it and is read-only after; LocalFree runs once,
// in Drop. PipeServer (an IpcTransport: Send + Sync) holds one (T3-11).
unsafe impl Send for Descriptor {}
// SAFETY: as for Send: no call through `&Descriptor` writes the descriptor.
unsafe impl Sync for Descriptor {}

/// The access list of `descriptor`, or null when it reports none.
fn dacl_of(descriptor: PSECURITY_DESCRIPTOR) -> *mut ACL {
    let (mut present, mut dacl, mut defaulted) = (0, null_mut(), 0);
    // SAFETY: `descriptor` is a valid descriptor, as every caller passes; the call writes the three values.
    let read = unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) };
    if read == 0 || present == 0 {
        null_mut()
    } else {
        dacl
    }
}

/// The SID of the owner of `descriptor` in its string form, or "" when it has none.
fn owner_of(descriptor: PSECURITY_DESCRIPTOR) -> io::Result<String> {
    let (mut owner, mut defaulted): (PSID, _) = (null_mut(), 0);
    // SAFETY: `descriptor` is a valid descriptor, as every caller passes; the call writes the two values.
    if unsafe { GetSecurityDescriptorOwner(descriptor, &mut owner, &mut defaulted) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // The owner in a binding whose address is never taken, so that the code scanner sees the null check cover its use.
    let owner = owner;
    if owner.is_null() {
        Ok(String::new())
    } else {
        sid_string(owner)
    }
}

/// One entry of an access list as a test reads it back (design parts 3.3 to 3.5). Def: T3-2.
/// Use: T3-2, T3-3, T3-11.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AclEntry {
    /// The entry's type: 0 allows, 1 denies.
    pub(crate) kind: u8,
    /// The entry's inheritance flags.
    pub(crate) flags: u8,
    /// The rights the entry allows or denies.
    pub(crate) mask: u32,
    /// The SID the entry names, in its string form.
    pub(crate) sid: String,
}

/// An object's owner and access list as a test reads them back (design parts 3.3 to 3.5). Def: T3-2.
/// Use: T3-2, T3-3, T3-11.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadBack {
    /// The owner's SID string, or "" when the descriptor has no owner.
    pub(crate) owner: String,
    /// Whether the access list is protected from the parent's.
    pub(crate) protected: bool,
    /// The access list's entries, in order.
    pub(crate) entries: Vec<AclEntry>,
}

/// The owner, the protection and the entries of `descriptor`; an absent owner reads "" (design parts 3.3 to 3.5).
/// It panics on an entry that neither allows nor denies, since no lazymkv list holds one. Def: T3-2. Use: T3-2, T3-3.
#[cfg(test)]
pub(crate) fn read_descriptor(descriptor: PSECURITY_DESCRIPTOR) -> ReadBack {
    // ACCESS_ALLOWED_ACE_TYPE and ACCESS_DENIED_ACE_TYPE, whose entries share ACCESS_ALLOWED_ACE's layout.
    const ALLOWED: u8 = 0;
    const DENIED: u8 = 1;
    let owner = owner_of(descriptor).expect("the owner's SID");
    let (mut control, mut revision) = (0u16, 0u32);
    // SAFETY: `descriptor` is a valid descriptor, as every caller passes; the call writes the control bits and the
    // revision.
    let read = unsafe { GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) };
    assert_ne!(read, 0, "GetSecurityDescriptorControl: {}", io::Error::last_os_error());
    let dacl = dacl_of(descriptor);
    let mut entries = Vec::new();
    // SAFETY: a non-null `dacl` points at the descriptor's access list, alive as long as the descriptor.
    let count = if dacl.is_null() { 0 } else { unsafe { (*dacl).AceCount } };
    for index in 0..u32::from(count) {
        let mut ace = null_mut();
        // SAFETY: `index` is below the list's AceCount; the call writes the entry's address to `ace`.
        assert_ne!(unsafe { GetAce(dacl, index, &mut ace) }, 0, "GetAce: {}", io::Error::last_os_error());
        // The entry as its header, in a binding whose address is never taken, so that the code scanner sees the
        // null check below cover both reads in its branch.
        let ace = ace.cast::<ACE_HEADER>();
        let (header, mask) = if ace.is_null() {
            panic!("GetAce wrote no entry")
        } else {
            // SAFETY: a non-null `ace` points at the entry GetAce found, and every entry starts with an ACE_HEADER.
            let header = unsafe { *ace };
            let kind = header.AceType;
            assert!(matches!(kind, ALLOWED | DENIED), "entry type {kind} is neither allow nor deny");
            // SAFETY: as above, and an allow or deny entry is an ACCESS_ALLOWED_ACE.
            (header, unsafe { (*ace.cast::<ACCESS_ALLOWED_ACE>()).Mask })
        };
        // An ACCESS_ALLOWED_ACE's SID starts at SidStart, inside the list.
        let sid = ace.cast::<u8>().wrapping_add(std::mem::offset_of!(ACCESS_ALLOWED_ACE, SidStart)).cast();
        let sid = sid_string(sid).expect("the entry's SID");
        entries.push(AclEntry { kind: header.AceType, flags: header.AceFlags, mask, sid });
    }
    ReadBack { owner, protected: control & SE_DACL_PROTECTED != 0, entries }
}

/// The owner and access list of the object `handle`, open with `READ_CONTROL`, of type `object` (design parts 3.3,
/// 3.4). Def: T3-2. Use: T3-2, T3-11.
#[cfg(test)]
pub(crate) fn read_handle(handle: HANDLE, object: SE_OBJECT_TYPE) -> io::Result<ReadBack> {
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `handle` is open with READ_CONTROL, as every caller passes; the owner, group and list pointers may be
    // null, since the descriptor holds them; the call writes the descriptor it allocates with LocalAlloc.
    let status = unsafe {
        GetSecurityInfo(
            handle,
            object,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    read_back(status, descriptor)
}

/// The owner and access list of the file or folder `path` (design part 3.5). Def: T3-2. Use: T3-3.
#[cfg(test)]
pub(crate) fn read_path(path: &Path) -> io::Result<ReadBack> {
    let name = wide(path);
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `name` is NUL-terminated and outlives the call; the rest is as in `read_handle`.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    read_back(status, descriptor)
}

/// The read-back of the descriptor that a security-information call returned with `status`, freed once it is read.
#[cfg(test)]
fn read_back(status: WIN32_ERROR, descriptor: PSECURITY_DESCRIPTOR) -> io::Result<ReadBack> {
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let read = read_descriptor(descriptor);
    // SAFETY: the call allocated the descriptor with LocalAlloc; it is freed once, here.
    unsafe { LocalFree(descriptor) };
    Ok(read)
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::windows::io::AsRawHandle;

    use super::*;
    use crate::setup::{AccountName, SetupPc};
    use crate::win::ThisPc;

    #[test]
    fn the_process_token_is_read_and_printed() {
        let facts = own_token().unwrap();
        let line = format!(
            "token facts: elevated={} type={:?} integrity={} linked={}\n",
            facts.elevated, facts.elevation_type, facts.integrity_sid, facts.linked
        );
        std::io::stderr().write_all(line.as_bytes()).unwrap(); // Ruling T3-2-d; the user SID is not printed
        assert!(facts.user_sid.starts_with("S-1-5-"), "the user SID is not an account SID");
        assert!(facts.integrity_sid.starts_with("S-1-16-"), "{}", facts.integrity_sid);
        if std::env::var_os("CI").is_some() || std::env::var_os("SSH_CONNECTION").is_some() {
            assert!(facts.elevated, "design part 3.2: the runner and the mini PC's SSH session run elevated");
        }
    }

    #[test]
    fn the_token_of_this_process_read_by_its_id_equals_the_process_token() {
        assert!(token_of_process(std::process::id()).unwrap() == own_token().unwrap());
    }

    /// Held against the name that Setup's check gives for the own SID. A failure prints no name.
    #[test]
    fn the_names_of_the_accounts_hold_the_own_one() {
        let AccountName::Named(own) = ThisPc::new().account(&own_token().unwrap().user_sid) else {
            panic!("Windows gave no name for the own SID");
        };
        let own = own.rsplit('\\').next().unwrap();
        assert!(account_names().iter().any(|name| name == own), "the own account's name is not among them");
    }

    /// AP-R1, where Administrator protection is off, as in CI. A failure does not print the SIDs.
    #[test]
    fn the_user_of_a_process_without_the_protection_is_its_own() {
        assert!(real_user_sid().unwrap() == own_token().unwrap().user_sid, "another account than the process's own");
    }

    /// Review round 1 of pull request 3 (R48): `linked_token` opens a token exactly when the token is one half of a
    /// split token, Full or Limited, and never for a Default token (Ruling T3-2-c).
    #[test]
    fn a_linked_token_exists_exactly_when_the_token_is_split() {
        let mut raw: HANDLE = null_mut();
        // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing; the call writes the token's handle
        // to `raw`.
        let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) };
        assert_ne!(opened, 0, "OpenProcessToken: {}", io::Error::last_os_error());
        // The handle in a binding whose address is never taken, checked before it is owned.
        let raw = raw;
        assert!(!raw.is_null(), "OpenProcessToken wrote no handle");
        // SAFETY: `raw` is the token OpenProcessToken just opened, and nothing else owns it.
        let token = unsafe { OwnedHandle::from_raw_handle(raw) };
        let split = elevation_type(token.as_raw_handle()).unwrap() != ElevationType::Default;
        assert_eq!(linked_token(token.as_raw_handle()).is_ok(), split);
    }
}
