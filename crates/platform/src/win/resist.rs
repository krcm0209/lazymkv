//! Test help for this crate and the crates above it: a folder with one of the access lists that a disc's program can
//! give what it makes in its session folder, and a piece of work done with a user's ordinary rights. A continuous
//! integration runner's account has raised rights, for which such a list means little, so a test of a removal has to
//! give them up first.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
use windows_sys::Win32::Security::{
    RevertToSelf, SecurityImpersonation, SetFileSecurityW, SetTokenInformation, TokenOwner, DACL_SECURITY_INFORMATION,
    OWNER_SECURITY_INFORMATION, PSID, TOKEN_OWNER,
};
use windows_sys::Win32::System::Threading::SetThreadToken;

use super::host::{limited_token, process_token};
use super::{own_token, wide, Descriptor, LocalMemory};

/// The access lists of a folder that resists its removal. The entries for the program's own container are left out:
/// nothing here runs in one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resists {
    /// The user may not list the folder, and may do everything else.
    Listing,
    /// Nobody may do anything. The user still owns the folder, and an owner may change its list.
    Everything,
    /// The user may not list the folder, and the owner's right to change its list is taken away.
    ListingOwnerless,
    /// Nobody may do anything, and the owner's right to change the list is taken away.
    EverythingOwnerless,
}

impl Resists {
    /// The entries, for the user with the identity `user`. `OW` is the owner's own rights: with an entry for them an
    /// owner has these and not the ones every owner has.
    fn entries(self, user: &str) -> String {
        match self {
            Resists::Listing => format!("(D;;0x1;;;{user})(A;;FA;;;{user})"),
            Resists::Everything => "(D;;FA;;;WD)".to_owned(),
            Resists::ListingOwnerless => format!("(D;;0x1;;;{user})(A;;0x120089;;;OW)(A;;0xa2;;;{user})"),
            Resists::EverythingOwnerless => "(D;;FA;;;WD)(A;;RC;;;OW)".to_owned(),
        }
    }
}

/// Gives the file or folder `path` the list `resists`, and the user of this process as its owner. Only `path` is
/// changed, nothing below it.
pub fn resist(path: &Path, resists: Resists) {
    let user = own_token().expect("the process's token").user_sid;
    let sddl = format!("O:{user}D:P{}", resists.entries(&user));
    let descriptor = Descriptor::from_sddl(&sddl).unwrap_or_else(|error| panic!("{sddl}: {error}"));
    let name = wide(path);
    let parts = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    // SAFETY: `name` is NUL-terminated; the descriptor holds an owner and a list, and both outlive the call.
    let set = unsafe { SetFileSecurityW(name.as_ptr(), parts, descriptor.as_ptr()) };
    assert_ne!(set, 0, "SetFileSecurityW({resists:?}): {}", io::Error::last_os_error());
}

/// Ends the calling thread's impersonation when dropped.
struct Revert;

impl Drop for Revert {
    fn drop(&mut self) {
        // SAFETY: RevertToSelf takes nothing; it ends the calling thread's impersonation, if any.
        unsafe { RevertToSelf() };
    }
}

/// Runs `work` on the calling thread with the user's ordinary rights: the Administrators group and the privileges are
/// taken away, and what it makes belongs to the user. A thread or a program that `work` starts has the process's own
/// rights again.
pub fn as_ordinary_user<T>(work: impl FnOnce() -> T) -> T {
    let own = process_token().expect("the process's token");
    let token = limited_token(&own, SecurityImpersonation).expect("a limited copy of the token");
    let user = wide(own_token().expect("the process's token").user_sid);
    let mut sid: PSID = null_mut();
    // SAFETY: `user` is NUL-terminated and outlives the call; the call writes the SID it allocates with LocalAlloc to
    // `sid`.
    let read = unsafe { ConvertStringSidToSidW(user.as_ptr(), &mut sid) };
    assert_ne!(read, 0, "ConvertStringSidToSidW: {}", io::Error::last_os_error());
    let sid = LocalMemory(sid);
    let owner = TOKEN_OWNER { Owner: sid.0 };
    // SAFETY: the token is open with TOKEN_ADJUST_DEFAULT; `owner` is the TOKEN_OWNER that TokenOwner reads, the length
    // passed is its size, and the SID it points at lives in `sid` until after the call.
    let set = unsafe {
        SetTokenInformation(
            token.as_raw_handle(),
            TokenOwner,
            (&owner as *const TOKEN_OWNER).cast(),
            size_of::<TOKEN_OWNER>() as u32,
        )
    };
    assert_ne!(set, 0, "SetTokenInformation(TokenOwner): {}", io::Error::last_os_error());
    // SAFETY: a null thread pointer names the calling thread; the copy is an impersonation token open with
    // TOKEN_IMPERSONATE, and the thread keeps its own reference to it.
    let given = unsafe { SetThreadToken(null(), token.as_raw_handle()) };
    assert_ne!(given, 0, "SetThreadToken: {}", io::Error::last_os_error());
    let _revert = Revert;
    work()
}
