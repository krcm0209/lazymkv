//! The restricted token a contained program starts from, and the reading of a token's groups and privileges (here
//! for the token made, in `check` for the suspended program's own).

use std::mem::{offset_of, size_of};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_DATA, ERROR_NOT_FOUND, GENERIC_ALL, HANDLE, LUID,
};
use windows_sys::Win32::Security::{
    AddAccessAllowedAce, CreateRestrictedToken, GetTokenInformation, InitializeAcl, SetTokenInformation, TokenGroups,
    TokenOwner, TokenPrivileges, TokenUser, WinBuiltinAdministratorsSid, WinLocalSystemSid, ACCESS_ALLOWED_ACE, ACL,
    ACL_REVISION, DISABLE_MAX_PRIVILEGE, LUID_AND_ATTRIBUTES, SECURITY_MAX_SID_SIZE, SID_AND_ATTRIBUTES,
    TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY, TOKEN_DEFAULT_DACL, TOKEN_DUPLICATE, TOKEN_GROUPS,
    TOKEN_INFORMATION_CLASS, TOKEN_OWNER, TOKEN_PRIVILEGES, TOKEN_QUERY, TOKEN_USER, TokenDefaultDacl,
};
use windows_sys::Win32::System::SystemServices::SE_GROUP_LOGON_ID;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::sid::{self, Sid};
use super::{failed, last_error, Handle};
use crate::line::Failure;

/// Whether the logon group is in the restricted token for deny only, and whether the check reads that back. Always,
/// but in the test build that leaves the window station out: there the program gets the caller's station, which only
/// the logon group may open, so the group stays as it is and its check is skipped (as the trial's build 5 did).
#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
pub(crate) const LOGON_DENIED: bool = true;
#[cfg(lazymkv_menu_launch_leaves_out = "station")]
pub(crate) const LOGON_DENIED: bool = false;

/// The restricted primary token a contained program is started from, and the caller's logon group it was made from
/// (None only for the set-up's held process, which never runs).
#[derive(Debug)]
pub(crate) struct Token {
    handle: Handle,
    logon: Option<Sid>,
}

impl Token {
    pub(crate) fn raw(&self) -> HANDLE {
        self.handle.raw()
    }

    /// The caller's logon group, which the token holds for deny only.
    pub(crate) fn logon(&self) -> Option<&Sid> {
        self.logon.as_ref()
    }
}

/// A token's information of one class, in memory of its own aligned to 8 (the structures hold pointers into it).
pub(crate) struct TokenInfo {
    words: Vec<u64>,
    len: usize,
}

impl TokenInfo {
    /// The structure `T` at the start of the information, when the information is at least that long.
    pub(crate) fn head<T: Copy>(&self, call: &'static str) -> Result<T, Failure> {
        if self.len < size_of::<T>() {
            return Err(Failure { call, error: ERROR_INVALID_DATA });
        }
        // SAFETY: the buffer holds at least size_of::<T>() bytes written by the call, aligned to 8, which suffices
        // for every token structure read here (none needs more than pointer alignment).
        Ok(unsafe { std::ptr::read(self.words.as_ptr().cast::<T>()) })
    }

    /// `count` items of `T` at `offset` bytes, when they lie inside the information.
    fn items<T: Copy>(&self, offset: usize, count: usize, call: &'static str) -> Result<Vec<T>, Failure> {
        let end = count.checked_mul(size_of::<T>()).and_then(|n| n.checked_add(offset));
        if end.is_none_or(|e| e > self.len) {
            return Err(Failure { call, error: ERROR_INVALID_DATA });
        }
        let base = (self.words.as_ptr() as *const u8).wrapping_add(offset).cast::<T>();
        // SAFETY: the `count` items lie inside the bytes the call wrote (checked above); `offset` is the field's offset
        // in a structure at the 8-aligned start, so each item is aligned for `T`.
        Ok((0..count).map(|i| unsafe { std::ptr::read(base.add(i)) }).collect())
    }

    pub(crate) fn as_ptr(&self) -> *const u8 {
        self.words.as_ptr().cast()
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }
}

/// The information of `class` of the token `token` (opened with TOKEN_QUERY); every failure, the size probe's too,
/// is `call`.
pub(crate) fn info(token: HANDLE, class: TOKEN_INFORMATION_CLASS, call: &'static str) -> Result<TokenInfo, Failure> {
    let mut size = 0u32;
    // SAFETY: with no buffer and a length of 0, the call writes only the size it needs to `size`; it must fail.
    if unsafe { GetTokenInformation(token, class, null_mut(), 0, &mut size) } != 0 {
        return Err(Failure { call, error: ERROR_INVALID_DATA });
    }
    let error = last_error();
    if error != ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return Err(Failure { call, error });
    }
    let mut words = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: `words` holds at least `size` bytes, the length passed, aligned to 8; the call writes the information
    // and what it points at into it.
    if unsafe { GetTokenInformation(token, class, words.as_mut_ptr().cast(), size, &mut size) } == 0 {
        return Err(failed(call));
    }
    Ok(TokenInfo { words, len: size as usize })
}

/// One group of a token: its identity and its attributes (`SE_GROUP_*`).
#[derive(Clone, Debug)]
pub(crate) struct Group {
    pub(crate) sid: Sid,
    pub(crate) attributes: u32,
}

/// The groups of a `TOKEN_GROUPS` of `class` (the groups, or the capabilities).
pub(crate) fn group_list(
    token: HANDLE,
    class: TOKEN_INFORMATION_CLASS,
    call: &'static str,
) -> Result<Vec<Group>, Failure> {
    let buf = info(token, class, call)?;
    let count = buf.head::<u32>(call)? as usize;
    let items: Vec<SID_AND_ATTRIBUTES> = buf.items(offset_of!(TOKEN_GROUPS, Groups), count, call)?;
    let mut out = Vec::with_capacity(count);
    for g in items {
        let sid = Sid::copy_of(g.Sid).map_err(|f| Failure { call, error: f.error })?;
        out.push(Group { sid, attributes: g.Attributes });
    }
    Ok(out)
}

/// The token's groups.
pub(crate) fn groups(token: HANDLE, call: &'static str) -> Result<Vec<Group>, Failure> {
    group_list(token, TokenGroups, call)
}

/// The identifiers of the token's privileges.
pub(crate) fn privileges(token: HANDLE, call: &'static str) -> Result<Vec<LUID>, Failure> {
    let buf = info(token, TokenPrivileges, call)?;
    let count = buf.head::<u32>(call)? as usize;
    let items: Vec<LUID_AND_ATTRIBUTES> = buf.items(offset_of!(TOKEN_PRIVILEGES, Privileges), count, call)?;
    Ok(items.into_iter().map(|p| p.Luid).collect())
}

/// The logon group of a token: the group marked `SE_GROUP_LOGON_ID`.
fn logon_group(token: HANDLE) -> Result<Option<Sid>, Failure> {
    let marked = SE_GROUP_LOGON_ID as u32;
    let all = groups(token, "GetTokenInformation_groups")?;
    Ok(all.into_iter().find(|g| g.attributes & marked == marked).map(|g| g.sid))
}

/// A restricted copy of the caller's token: the Administrators group and the caller's logon group for deny only (the
/// logon group is what the interactive window station and its desktops, and the logon session's named objects,
/// grant access to), no privilege but the traverse one, the user as the owner of what the program makes, and a
/// default access list naming SYSTEM, Administrators, the user and the container. `need_logon`: a caller without a
/// logon group is a failure (always for a launch; the set-up's held process, which never runs, goes without).
pub(crate) fn restricted(need_logon: bool) -> Result<Token, Failure> {
    let mut raw = null_mut();
    let access = TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT;
    // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no closing; the call writes a new token handle to
    // `raw`, owned below. The restricted copy gets this handle's access, so it is opened with TOKEN_ADJUST_DEFAULT too
    // (the owner and the default list are set on the copy).
    if unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut raw) } == 0 {
        return Err(failed("OpenProcessToken"));
    }
    // SAFETY: OpenProcessToken succeeded, so `raw` is a new token handle that nothing else owns.
    let source = unsafe { Handle::adopt(raw) }.ok_or(Failure { call: "OpenProcessToken", error: 0 })?;
    let user_info = info(source.raw(), TokenUser, "GetTokenInformation_user")?;
    let user = Sid::copy_of(user_info.head::<TOKEN_USER>("GetTokenInformation_user")?.User.Sid)?;
    let logon = logon_group(source.raw())?;
    if logon.is_none() && need_logon {
        return Err(Failure { call: "logon_sid", error: ERROR_NOT_FOUND });
    }
    let admin = sid::well_known(WinBuiltinAdministratorsSid)?;
    let system = sid::well_known(WinLocalSystemSid)?;
    let container = sid::container()?;
    let mut deny = vec![SID_AND_ATTRIBUTES { Sid: admin.as_psid(), Attributes: 0 }];
    if LOGON_DENIED {
        if let Some(l) = &logon {
            deny.push(SID_AND_ATTRIBUTES { Sid: l.as_psid(), Attributes: 0 });
        }
    }
    let mut r = null_mut();
    // SAFETY: `source` is an open token with TOKEN_DUPLICATE; `deny` holds `deny.len()` entries whose SIDs outlive the
    // call; no privilege is named for deletion (DISABLE_MAX_PRIVILEGE deletes all but the traverse one) and no
    // restricting SID is given; the call writes a new token handle to `r`, owned below.
    let made = unsafe {
        CreateRestrictedToken(
            source.raw(),
            DISABLE_MAX_PRIVILEGE,
            deny.len() as u32,
            deny.as_ptr(),
            0,
            null(),
            0,
            null(),
            &mut r,
        )
    };
    if made == 0 {
        return Err(failed("CreateRestrictedToken"));
    }
    // SAFETY: CreateRestrictedToken succeeded, so `r` is a new token handle that nothing else owns.
    let handle = unsafe { Handle::adopt(r) }.ok_or(Failure { call: "CreateRestrictedToken", error: 0 })?;
    let owner = TOKEN_OWNER { Owner: user.as_psid() };
    let (p, n) = ((&owner as *const TOKEN_OWNER).cast(), size_of::<TOKEN_OWNER>() as u32);
    // SAFETY: `handle` is the new token, with TOKEN_ADJUST_DEFAULT; `owner` points at the user's SID, which outlives
    // the call and is a group of the token (its user).
    if unsafe { SetTokenInformation(handle.raw(), TokenOwner, p, n) } == 0 {
        return Err(failed("SetTokenInformation_owner"));
    }
    set_default_list(&handle, &[&system, &admin, &user, &container])?;
    drop(source);
    Ok(Token { handle, logon })
}

/// The token's default access list: all access for each of `who`. What the program makes without an inherited list
/// (its process, thread and token objects, its named objects) gets it. An elevated token's own default list names only
/// SYSTEM and Administrators, and Administrators is deny-only here: the program could not open its own token; the
/// Administrators entry lets the launcher, elevated or not, open the program's token for the check.
fn set_default_list(token: &Handle, who: &[&Sid]) -> Result<(), Failure> {
    let size = size_of::<ACL>() + who.len() * (size_of::<ACCESS_ALLOWED_ACE>() + SECURITY_MAX_SID_SIZE as usize);
    let mut words = vec![0u32; size.div_ceil(4)];
    let acl = words.as_mut_ptr() as *mut ACL;
    // SAFETY: `words` holds at least `size` bytes, the length passed, aligned to 4 as a list needs.
    if unsafe { InitializeAcl(acl, size as u32, ACL_REVISION) } == 0 {
        return Err(failed("AddAccessAllowedAce_default"));
    }
    for s in who {
        // SAFETY: `acl` is the list initialised above with room for every entry of `who`; the SID outlives the call.
        if unsafe { AddAccessAllowedAce(acl, ACL_REVISION, GENERIC_ALL, s.as_psid()) } == 0 {
            return Err(failed("AddAccessAllowedAce_default"));
        }
    }
    let dacl = TOKEN_DEFAULT_DACL { DefaultDacl: acl };
    let (p, n) = ((&dacl as *const TOKEN_DEFAULT_DACL).cast(), size_of::<TOKEN_DEFAULT_DACL>() as u32);
    // SAFETY: `token` has TOKEN_ADJUST_DEFAULT; `dacl` points at the list in `words`, which outlives the call (the
    // call copies it into the token).
    if unsafe { SetTokenInformation(token.raw(), TokenDefaultDacl, p, n) } == 0 {
        return Err(failed("SetTokenInformation_dacl"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::{LookupPrivilegeValueW, SE_CHANGE_NOTIFY_NAME};
    use windows_sys::Win32::System::SystemServices::{SE_GROUP_ENABLED, SE_GROUP_USE_FOR_DENY_ONLY};

    fn deny_only(attributes: u32) -> bool {
        attributes & SE_GROUP_USE_FOR_DENY_ONLY as u32 != 0 && attributes & SE_GROUP_ENABLED as u32 == 0
    }

    #[test]
    fn the_restricted_token_has_no_enabled_administrators_group() {
        let t = restricted(false).unwrap();
        let admin = sid::well_known(WinBuiltinAdministratorsSid).unwrap();
        let groups = groups(t.raw(), "test").unwrap();
        for g in groups.iter().filter(|g| g.sid == admin) {
            assert!(deny_only(g.attributes), "Administrators is not deny-only: {:#x}", g.attributes);
        }
        let marked = SE_GROUP_LOGON_ID as u32;
        for g in groups.iter().filter(|g| LOGON_DENIED && g.attributes & marked == marked) {
            assert!(deny_only(g.attributes), "the logon group is not deny-only: {:#x}", g.attributes);
        }
        if let Some(l) = t.logon() {
            assert!(groups.iter().any(|g| &g.sid == l), "the logon group is missing");
        }
        let mut traverse = LUID::default();
        // SAFETY: the name is a NUL-terminated constant; the call writes the identifier to `traverse`.
        assert_ne!(unsafe { LookupPrivilegeValueW(null(), SE_CHANGE_NOTIFY_NAME, &mut traverse) }, 0);
        let privs = privileges(t.raw(), "test").unwrap();
        assert!(privs.len() <= 1, "{} privileges left", privs.len());
        for p in privs {
            assert_eq!((p.LowPart, p.HighPart), (traverse.LowPart, traverse.HighPart));
        }
        let owner = info(t.raw(), TokenOwner, "test").unwrap();
        let owner = Sid::copy_of(owner.head::<TOKEN_OWNER>("test").unwrap().Owner).unwrap();
        assert_eq!(owner, sid::user().unwrap());
    }
}
