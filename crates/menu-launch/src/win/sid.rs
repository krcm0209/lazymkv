//! The two identities the launcher works with: the container's, derived from the profile's name, and the calling
//! user's, read from the process's token.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{LocalFree, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_SID};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName;
use windows_sys::Win32::Security::{
    CopySid, CreateWellKnownSid, FreeSid, GetLengthSid, GetTokenInformation, IsValidSid, TokenUser, PSID,
    SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, WELL_KNOWN_SID_TYPE,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::{failed, last_error, wide, Handle};
use crate::line::Failure;

/// The container profile's name (MR2-R1). Its identity follows from the name alone; the profile need not exist.
pub(crate) const PROFILE_NAME: &str = "lazymkv.menu";

/// A security identifier the launcher owns: a copy in memory of its own, aligned as a SID must be, so it lives as
/// long as the value and is freed with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sid {
    words: Vec<u32>,
    len: usize,
}

impl Sid {
    /// Copies the SID at `p`, which a call returned and which stays valid for the duration of this function.
    pub(crate) fn copy_of(p: PSID) -> Result<Sid, Failure> {
        // SAFETY: `p` points at a SID a call just returned; IsValidSid reads it only.
        if unsafe { IsValidSid(p) } == 0 {
            return Err(Failure { call: "IsValidSid", error: ERROR_INVALID_SID });
        }
        // SAFETY: `p` points at a valid SID (checked above); the call reads its length.
        let len = unsafe { GetLengthSid(p) } as usize;
        let mut words = vec![0u32; len.div_ceil(4)];
        // SAFETY: `words` holds at least `len` bytes, the length passed, aligned to 4 as a SID needs; `p` is valid.
        if unsafe { CopySid(len as u32, words.as_mut_ptr().cast(), p) } == 0 {
            return Err(failed("CopySid"));
        }
        Ok(Sid { words, len })
    }

    /// The pointer a call takes. The SID is only read through it; it stays valid while `self` lives.
    pub(crate) fn as_psid(&self) -> PSID {
        self.words.as_ptr() as PSID
    }

    /// The SID's bytes, exactly its length.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        self.words.iter().flat_map(|w| w.to_ne_bytes()).take(self.len).collect()
    }
}

/// The container's identity, derived from `PROFILE_NAME`.
pub(crate) fn container() -> Result<Sid, Failure> {
    let name = wide(PROFILE_NAME);
    let mut p: PSID = null_mut();
    // SAFETY: `name` is NUL-terminated and outlives the call; the call writes a SID it allocated to `p`, which is
    // freed below with FreeSid, as the call's documentation requires.
    let hr = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut p) };
    if hr < 0 || p.is_null() {
        return Err(Failure { call: "DeriveAppContainerSidFromAppContainerName", error: hr as u32 });
    }
    let sid = Sid::copy_of(p);
    // SAFETY: `p` is the SID the derivation allocated, freed once, here, after its copy is taken.
    unsafe { FreeSid(p) };
    sid
}

/// A well-known identity of the machine's own (Administrators, SYSTEM), with no domain.
pub(crate) fn well_known(kind: WELL_KNOWN_SID_TYPE) -> Result<Sid, Failure> {
    let mut words = vec![0u32; (SECURITY_MAX_SID_SIZE as usize).div_ceil(4)];
    let mut len = SECURITY_MAX_SID_SIZE;
    // SAFETY: `words` holds SECURITY_MAX_SID_SIZE bytes, the length passed in `len`, aligned to 4 as a SID needs; no
    // domain is given; the call writes the SID and its length.
    if unsafe { CreateWellKnownSid(kind, null_mut(), words.as_mut_ptr().cast(), &mut len) } == 0 {
        return Err(failed("CreateWellKnownSid"));
    }
    Sid::copy_of(words.as_ptr() as PSID)
}

/// The calling user's identity, from the process's token.
pub(crate) fn user() -> Result<Sid, Failure> {
    let mut raw = null_mut();
    // SAFETY: GetCurrentProcess returns a pseudo-handle that needs no closing; the call writes a new token handle to
    // `raw`, owned below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
        return Err(failed("OpenProcessToken"));
    }
    // SAFETY: OpenProcessToken succeeded, so `raw` is a new token handle that nothing else owns.
    let token = unsafe { Handle::adopt(raw) }.ok_or(Failure { call: "OpenProcessToken", error: 0 })?;
    let mut size = 0u32;
    // SAFETY: with no buffer and a length of 0, the call writes only the size it needs to `size`; it must fail.
    if unsafe { GetTokenInformation(token.raw(), TokenUser, null_mut(), 0, &mut size) } != 0 {
        return Err(Failure { call: "GetTokenInformation_size", error: ERROR_INSUFFICIENT_BUFFER });
    }
    let error = last_error();
    if error != ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return Err(Failure { call: "GetTokenInformation_size", error });
    }
    // Eight-byte words: TOKEN_USER holds a pointer.
    let mut buf = vec![0u64; (size as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `size` bytes, the length passed, aligned to 8; the call writes a TOKEN_USER and the
    // SID it points at into it.
    if unsafe { GetTokenInformation(token.raw(), TokenUser, buf.as_mut_ptr().cast(), size, &mut size) } == 0 {
        return Err(failed("GetTokenInformation"));
    }
    // SAFETY: the call wrote a TOKEN_USER at the start of `buf`, which is aligned for it and at least its size.
    let user = unsafe { std::ptr::read(buf.as_ptr().cast::<TOKEN_USER>()) };
    // The SID points into `buf`, which lives until the copy is taken.
    Sid::copy_of(user.User.Sid)
}

/// The SID's text, `S-1-...`.
pub(crate) fn text(sid: &Sid) -> Result<String, Failure> {
    let mut p = null_mut();
    // SAFETY: `sid` is a valid SID; the call writes a string it allocated with LocalAlloc to `p`, freed below.
    if unsafe { ConvertSidToStringSidW(sid.as_psid(), &mut p) } == 0 {
        return Err(failed("ConvertSidToStringSidW"));
    }
    let mut n = 0usize;
    // SAFETY: the call wrote a NUL-terminated string to `p`; each read stays at or before its NUL.
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    // SAFETY: `p` holds `n` units before its NUL (counted above).
    let units = unsafe { std::slice::from_raw_parts(p, n) }.to_vec();
    // SAFETY: `p` was allocated by the call with LocalAlloc and is freed once, here, after its copy is taken.
    unsafe { LocalFree(p.cast()) };
    String::from_utf16(&units).map_err(|_| Failure { call: "ConvertSidToStringSidW", error: ERROR_INVALID_SID })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_is_an_app_container_identity_and_the_same_each_time() {
        let a = container().unwrap();
        let b = container().unwrap();
        assert_eq!(a, b);
        let t = text(&a).unwrap();
        assert!(t.starts_with("S-1-15-2-"), "{t}");
        let u = user().unwrap();
        assert_ne!(a, u);
        assert!(text(&u).unwrap().starts_with("S-1-5-"));
        assert_eq!(a.bytes().len(), a.len);
    }
}
