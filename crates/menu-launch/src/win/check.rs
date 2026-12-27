//! The read-back on the suspended process, before it runs an instruction of its own: its token, its job, its
//! mitigation policies, the container's profile, and its logon group, in the trial's order. The first mismatch is the
//! answer, under the trial's word for it; the caller then ends the process with nothing run.

use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HANDLE, LUID, UNICODE_STRING};
use windows_sys::Win32::Security::{
    GetTokenInformation, LookupPrivilegeValueW, TokenAppContainerSid, TokenCapabilities, TokenIntegrityLevel,
    TokenIsAppContainer, TokenIsLessPrivilegedAppContainer, TokenSecurityAttributes, WinBuiltinAdministratorsSid,
    SE_CHANGE_NOTIFY_NAME, SE_INC_WORKING_SET_NAME, TOKEN_ACCESS_MASK, TOKEN_APPCONTAINER_INFORMATION,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows_sys::Win32::System::JobObjects::IsProcessInJob;
use windows_sys::Win32::System::SystemServices::{
    SECURITY_MANDATORY_LOW_RID, SE_GROUP_ENABLED, SE_GROUP_LOGON_ID, SE_GROUP_USE_FOR_DENY_ONLY,
};
use windows_sys::Win32::System::Threading::{
    GetProcessMitigationPolicy, OpenProcessToken, ProcessChildProcessPolicy, ProcessExtensionPointDisablePolicy,
    ProcessImageLoadPolicy, PROCESS_MITIGATION_POLICY,
};

use super::job::{Job, JOB_FLAGS, UI_ALL};
use super::process::Suspended;
use super::sid::{self, Sid};
use super::{failed, profile, token, Handle};
use crate::args::Caps;
use crate::line::Failure;

const MIB: u64 = 1024 * 1024;

/// Every check, in the trial's order: the token, the job, the policies, the profile, the logon group (the last one
/// skipped only in the test build that leaves the station out).
pub(crate) fn all(p: &Suspended, job: &Job, caps: &Caps, container: &Sid) -> Result<(), Failure> {
    token(p, container)?;
    in_job(p, job, caps)?;
    policies(p)?;
    profile(p, container)?;
    if token::LOGON_DENIED {
        logon(p)?;
    }
    Ok(())
}

fn fail(call: &'static str, error: u32) -> Failure {
    Failure { call, error }
}

/// The process's token, opened with `access`.
pub(crate) fn open_token(p: &Suspended, access: TOKEN_ACCESS_MASK, call: &'static str) -> Result<Handle, Failure> {
    let mut raw = null_mut();
    // SAFETY: the process handle is open and holds PROCESS_QUERY_LIMITED_INFORMATION; the call writes a new token
    // handle to `raw`, owned below.
    if unsafe { OpenProcessToken(p.process().raw(), access, &mut raw) } == 0 {
        return Err(failed(call));
    }
    // SAFETY: OpenProcessToken succeeded, so `raw` is a new handle that nothing else owns.
    unsafe { Handle::adopt(raw) }.ok_or(fail(call, 0))
}

fn privilege(name: *const u16) -> Result<LUID, Failure> {
    let mut luid = LUID::default();
    // SAFETY: `name` is one of the NUL-terminated privilege-name constants; the call writes the identifier to `luid`.
    if unsafe { LookupPrivilegeValueW(null(), name, &mut luid) } == 0 {
        return Err(failed("LookupPrivilegeValueW"));
    }
    Ok(luid)
}

/// A four-byte answer of the token (a flag).
fn token_flag(token: HANDLE, class: i32) -> Option<u32> {
    let mut flag = 0u32;
    let mut got = 0u32;
    // SAFETY: `flag` is four bytes, the length passed; the call writes the flag to it.
    let ok = unsafe { GetTokenInformation(token, class, (&mut flag as *mut u32).cast(), 4, &mut got) };
    (ok != 0).then_some(flag)
}

/// The last sub-authority of a SID (its relative identifier), read from its bytes: revision, count, six bytes of
/// authority, then the sub-authorities, four bytes each, little-endian.
fn last_rid(s: &Sid) -> Option<u32> {
    let b = s.bytes();
    let n = usize::from(*b.get(1)?);
    let at = 8 + 4 * n.checked_sub(1)?;
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The token: a container token, of this container, with no capability, at low integrity, with Administrators not
/// enabled, no privilege but the traverse one and the working-set one (which a container's token gets back), and of
/// the less-privileged kind.
pub(crate) fn token(p: &Suspended, container: &Sid) -> Result<(), Failure> {
    let traverse = privilege(SE_CHANGE_NOTIFY_NAME)?;
    let working_set = privilege(SE_INC_WORKING_SET_NAME)?;
    let tok = open_token(p, TOKEN_QUERY, "OpenProcessToken_child")?;
    let t = tok.raw();
    let is_container = token_flag(t, TokenIsAppContainer).ok_or_else(|| failed("GetTokenInformation_appcontainer"))?;
    if is_container == 0 {
        return Err(fail("check_appcontainer", 0));
    }
    let ac = token::info(t, TokenAppContainerSid, "GetTokenInformation_sid")?;
    let ac = ac.head::<TOKEN_APPCONTAINER_INFORMATION>("GetTokenInformation_sid")?.TokenAppContainer;
    if ac.is_null() || Sid::copy_of(ac).map_or(true, |s| &s != container) {
        return Err(fail("check_container_sid", 0));
    }
    let caps = token::group_list(t, TokenCapabilities, "GetTokenInformation_caps")?;
    if !caps.is_empty() {
        return Err(fail("check_capabilities", caps.len() as u32));
    }
    let ml = token::info(t, TokenIntegrityLevel, "GetTokenInformation_integrity")?;
    let label = ml.head::<TOKEN_MANDATORY_LABEL>("GetTokenInformation_integrity")?.Label.Sid;
    let rid = Sid::copy_of(label).ok().and_then(|s| last_rid(&s));
    if rid != Some(SECURITY_MANDATORY_LOW_RID as u32) {
        return Err(fail("check_integrity", 0));
    }
    let admin = sid::well_known(WinBuiltinAdministratorsSid)?;
    let enabled = SE_GROUP_ENABLED as u32;
    for g in token::groups(t, "GetTokenInformation_groups")? {
        if g.sid == admin && g.attributes & enabled != 0 {
            return Err(fail("check_admin", 0));
        }
    }
    let privs = token::privileges(t, "GetTokenInformation_privileges")?;
    let allowed = |l: &LUID| [traverse, working_set].iter().any(|a| a.LowPart == l.LowPart && a.HighPart == l.HighPart);
    if privs.len() > 2 || !privs.iter().all(allowed) {
        return Err(fail("check_privileges", privs.len() as u32));
    }
    match is_lpac(t)? {
        Some(true) => {}
        Some(false) => return Err(fail("check_lpac", 0)),
        None => return Err(fail("check_lpac", 1)),
    }
    tok.close()
}

/// One attribute of a token's `TokenSecurityAttributes`, as Microsoft's ntseapi.h declares it
/// (`TOKEN_SECURITY_ATTRIBUTE_V1`); windows-sys 0.101.0 does not declare it.
#[repr(C)]
#[derive(Clone, Copy)]
struct SecurityAttributeV1 {
    name: UNICODE_STRING,
    value_type: u16,
    reserved: u16,
    flags: u32,
    value_count: u32,
    values: *mut core::ffi::c_void,
}

/// The head of a token's `TokenSecurityAttributes` (`TOKEN_SECURITY_ATTRIBUTES_INFORMATION` of ntseapi.h); not declared
/// by windows-sys 0.101.0.
#[repr(C)]
#[derive(Clone, Copy)]
struct SecurityAttributes {
    version: u16,
    reserved: u16,
    attribute_count: u32,
    attributes: *mut SecurityAttributeV1,
}

/// Whether the token is of the less-privileged kind: Some(answer), or None when it cannot be told. Windows answers the
/// question directly (`TokenIsLessPrivilegedAppContainer`); a Windows that does not know that class is read for the
/// token's attribute `WIN://NOALLAPPPKG` instead.
fn is_lpac(t: HANDLE) -> Result<Option<bool>, Failure> {
    if let Some(flag) = token_flag(t, TokenIsLessPrivilegedAppContainer) {
        return Ok(Some(flag != 0));
    }
    let buf = token::info(t, TokenSecurityAttributes, "GetTokenInformation_attrs")?;
    let head = buf.head::<SecurityAttributes>("GetTokenInformation_attrs")?;
    let (start, end) = (buf.as_ptr() as usize, buf.as_ptr() as usize + buf.len());
    let inside = |p: usize, n: usize| p >= start && p.checked_add(n).is_some_and(|e| e <= end);
    let count = head.attribute_count as usize;
    let list = head.attributes as usize;
    if count == 0 || list == 0 {
        return Ok(Some(false));
    }
    let Some(bytes) = count.checked_mul(size_of::<SecurityAttributeV1>()) else { return Ok(None) };
    if !inside(list, bytes) || list % align_of::<SecurityAttributeV1>() != 0 {
        return Ok(None);
    }
    let want: Vec<u16> = "WIN://NOALLAPPPKG".encode_utf16().collect();
    for i in 0..count {
        // SAFETY: the `count` attributes lie inside the information the call wrote and are aligned (checked above).
        let a = unsafe { std::ptr::read(head.attributes.add(i)) };
        let (p, n) = (a.name.Buffer as usize, usize::from(a.name.Length));
        if a.name.Buffer.is_null() || n != want.len() * 2 || !inside(p, n) || p % 2 != 0 {
            continue;
        }
        // SAFETY: the name's `n` bytes lie inside the information and are aligned for UTF-16 (checked above).
        let name = unsafe { std::slice::from_raw_parts(a.name.Buffer, n / 2) };
        let lower = |c: u16| if (u16::from(b'A')..=u16::from(b'Z')).contains(&c) { c + 32 } else { c };
        if name.iter().zip(&want).all(|(x, y)| lower(*x) == lower(*y)) {
            return Ok(Some(true));
        }
    }
    Ok(Some(false))
}

/// The job: the process is in it, its limits are exactly the launch's, and every user-interface restriction is on.
fn in_job(p: &Suspended, job: &Job, caps: &Caps) -> Result<(), Failure> {
    let mut inside = 0;
    // SAFETY: both handles are open (the process's with PROCESS_QUERY_LIMITED_INFORMATION, the job's with
    // JOB_OBJECT_QUERY); the call writes the answer to `inside`.
    if unsafe { IsProcessInJob(p.process().raw(), job.raw(), &mut inside) } == 0 {
        return Err(failed("IsProcessInJob"));
    }
    if inside == 0 {
        return Err(fail("check_job", 0));
    }
    let l = job.limits()?;
    if l.flags != JOB_FLAGS || l.active_processes != 1 || l.memory_bytes != caps.mem_mb * MIB {
        return Err(fail("check_job_limits", l.flags));
    }
    if l.ui & UI_ALL != UI_ALL {
        return Err(fail("check_job_ui", l.ui));
    }
    Ok(())
}

/// One mitigation policy of the process. Each of the three read here is one DWORD of bit fields in Microsoft's
/// winnt.h (`PROCESS_MITIGATION_*_POLICY`), so it is read as one.
fn policy(p: &Suspended, which: PROCESS_MITIGATION_POLICY, call: &'static str) -> Result<u32, Failure> {
    let mut flags = 0u32;
    // SAFETY: the process handle is open and holds PROCESS_QUERY_INFORMATION; `flags` is the policy's four bytes,
    // the length passed.
    if unsafe { GetProcessMitigationPolicy(p.process().raw(), which, (&mut flags as *mut u32).cast(), 4) } == 0 {
        return Err(failed(call));
    }
    Ok(flags)
}

/// The child-process ban, and the three mitigations (always on): extension points disabled
/// (`DisableExtensionPoints`, bit 0), no remote image (`NoRemoteImages`, bit 0) and no image of a low label
/// (`NoLowMandatoryLabelImages`, bit 1).
fn policies(p: &Suspended) -> Result<(), Failure> {
    let child = policy(p, ProcessChildProcessPolicy, "GetProcessMitigationPolicy_child")?;
    if child & 1 == 0 {
        return Err(fail("check_child_ban", child));
    }
    let ext = policy(p, ProcessExtensionPointDisablePolicy, "GetProcessMitigationPolicy_extension")?;
    if ext & 1 == 0 {
        return Err(fail("check_extension_points", ext));
    }
    let image = policy(p, ProcessImageLoadPolicy, "GetProcessMitigationPolicy_image")?;
    if image & 0b11 != 0b11 {
        return Err(fail("check_image_load", image));
    }
    Ok(())
}

/// The container's profile: its folders carry no entry of the container, and the container, asking for its own key
/// with write access, is refused.
pub(crate) fn profile(p: &Suspended, container: &Sid) -> Result<(), Failure> {
    let n = profile::folder_entries(container)?;
    if n > 0 {
        return Err(fail("check_profile_folder", n));
    }
    profile::key_refused(p)
}

/// The logon group and Administrators are deny-only (present only for deny, never enabled); the logon group the
/// token was made from is there; no group marked as a logon group is enabled. Administrators may be absent.
fn logon(p: &Suspended) -> Result<(), Failure> {
    let tok = open_token(p, TOKEN_QUERY, "OpenProcessToken_child")?;
    let admin = sid::well_known(WinBuiltinAdministratorsSid)?;
    let (enabled, deny) = (SE_GROUP_ENABLED as u32, SE_GROUP_USE_FOR_DENY_ONLY as u32);
    let marked = SE_GROUP_LOGON_ID as u32;
    let mut seen = false;
    for g in token::groups(tok.raw(), "GetTokenInformation_groups")? {
        let at = g.attributes;
        let deny_only = at & deny != 0 && at & enabled == 0;
        let is_logon = p.logon() == Some(&g.sid);
        if (is_logon || g.sid == admin) && !deny_only {
            return Err(fail(if is_logon { "check_logon" } else { "check_admin" }, at));
        }
        if at & marked == marked && at & enabled != 0 {
            return Err(fail("check_logon", at));
        }
        seen |= is_logon;
    }
    if !seen {
        return Err(fail("check_logon", 0));
    }
    tok.close()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_rid_is_read_from_the_bytes() {
        let low = sid::well_known(windows_sys::Win32::Security::WinLowLabelSid).unwrap();
        assert_eq!(last_rid(&low), Some(SECURITY_MANDATORY_LOW_RID as u32));
        let admin = sid::well_known(WinBuiltinAdministratorsSid).unwrap();
        assert_eq!(last_rid(&admin), Some(544));
    }
}
