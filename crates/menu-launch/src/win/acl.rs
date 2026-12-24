//! The container's entries on one object's access list, set on its opened handle, and the few entries a joined window
//! station is given (`add_allowed`). Nothing propagates by itself: `SetKernelObjectSecurity` writes this one object's
//! list and never walks into children, so every object of a tree is changed by the walk explicitly, and the
//! inheritance flags matter only for what a program makes later.

use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{LocalFree, ERROR_INVALID_ACL, ERROR_INVALID_PARAMETER, ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SE_FILE_OBJECT, SE_OBJECT_TYPE, SE_REGISTRY_KEY, SE_WINDOW_OBJECT,
};
use windows_sys::Win32::Security::{
    AddAccessAllowedAceEx, AddAce, EqualSid, GetAce, GetAclInformation, GetLengthSid, GetSecurityDescriptorControl,
    InitializeAcl, InitializeSecurityDescriptor, IsValidSid, SetKernelObjectSecurity, SetSecurityDescriptorControl,
    SetSecurityDescriptorDacl, SetUserObjectSecurity, AclSizeInformation, ACCESS_ALLOWED_ACE, ACE_HEADER, ACL,
    ACL_SIZE_INFORMATION, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, INHERITED_ACE, INHERIT_ONLY_ACE,
    OBJECT_INHERIT_ACE, PSID, PSECURITY_DESCRIPTOR, SECURITY_DESCRIPTOR, SECURITY_MAX_SID_SIZE,
    SE_DACL_AUTO_INHERITED, SE_DACL_PROTECTED,
};
use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_TRAVERSE};
use windows_sys::Win32::System::Registry::{RegSetKeySecurity, HKEY};
use windows_sys::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, ACCESS_ALLOWED_CALLBACK_ACE_TYPE, ACCESS_DENIED_ACE_TYPE, ACCESS_DENIED_CALLBACK_ACE_TYPE,
    MAXDWORD, SECURITY_DESCRIPTOR_REVISION, SYSTEM_ALARM_ACE_TYPE, SYSTEM_AUDIT_ACE_TYPE,
};

use super::fs::Kind;
use super::sid::Sid;
use super::{failed, Handle};
use crate::line::Failure;

/// The disc's files: read only, never execute (no image is mapped from the disc).
pub(crate) const DISC_FILE_MASK: u32 = FILE_GENERIC_READ;
/// The disc's folders: read and traverse.
pub(crate) const DISC_DIR_MASK: u32 = FILE_GENERIC_READ | FILE_TRAVERSE;
/// The session's files: read, write and delete, never execute.
pub(crate) const SESS_FILE_MASK: u32 = FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE;
/// The session's subfolders: the same and traverse.
pub(crate) const SESS_DIR_MASK: u32 = FILE_GENERIC_READ | FILE_GENERIC_WRITE | FILE_TRAVERSE | DELETE;
/// The session folder itself: as a subfolder, but it may not be deleted.
pub(crate) const SESS_ROOT_MASK: u32 = FILE_GENERIC_READ | FILE_GENERIC_WRITE | FILE_TRAVERSE;

const OI: u8 = OBJECT_INHERIT_ACE as u8;
const CI: u8 = CONTAINER_INHERIT_ACE as u8;
const IO: u8 = INHERIT_ONLY_ACE as u8;

/// What is done to the container's entries on one object. Every operation first takes all of the container's entries
/// off (inherited ones too); a grant then adds its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    /// The disc tree: files read, folders read and traverse.
    GrantDisc,
    /// The session tree: read, write and delete, traverse on folders; `root` is the session folder itself, which
    /// gets no delete. A walk (`walk::apply`) decides `root` by depth, true at the folder it starts at and false
    /// below, and ignores the value its caller passed; only a direct `acl::apply` on one object uses it.
    GrantSession { root: bool },
    /// Only removes, links and many-named files included (their own entries, never a target's).
    Strip,
}

/// The (mask, inheritance flags) entries a grant puts on an object of `kind`. A folder gets one entry for itself and
/// its subfolders and an inherit-only one for its files, so that files never inherit traverse, which on a file is
/// execute. A link is never granted: None.
fn grant_entries(op: Op, kind: Kind) -> Option<Vec<(u32, u8)>> {
    match (op, kind) {
        (Op::Strip, _) | (_, Kind::Link) => None,
        (Op::GrantDisc, Kind::File) => Some(vec![(DISC_FILE_MASK, 0)]),
        (Op::GrantDisc, Kind::Folder) => Some(vec![(DISC_DIR_MASK, CI), (DISC_FILE_MASK, OI | IO)]),
        (Op::GrantSession { .. }, Kind::File) => Some(vec![(SESS_FILE_MASK, 0)]),
        (Op::GrantSession { root: true }, Kind::Folder) => {
            Some(vec![(SESS_ROOT_MASK, 0), (SESS_DIR_MASK, CI | IO), (SESS_FILE_MASK, OI | IO)])
        }
        (Op::GrantSession { root: false }, Kind::Folder) => Some(vec![(SESS_DIR_MASK, CI), (SESS_FILE_MASK, OI | IO)]),
    }
}

/// One entry of an access list, as read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ace {
    pub(crate) kind: u8,
    pub(crate) flags: u8,
    pub(crate) mask: u32,
    /// The entry's SID, for the six kinds that hold one where an allowed entry does; None for any other kind.
    pub(crate) sid: Option<Vec<u8>>,
}

impl Ace {
    pub(crate) fn is_for(&self, who: &Sid) -> bool {
        self.sid.as_deref() == Some(who.bytes().as_slice())
    }

    /// Whether the entry applies to the object itself (not inherit-only).
    #[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
    pub(crate) fn applies_here(&self) -> bool {
        self.flags & IO == 0
    }
}

/// The DACL of an object, read with `GetSecurityInfo` and freed when dropped. `dacl` is null for a missing list
/// (everyone may do anything).
struct Read {
    descriptor: PSECURITY_DESCRIPTOR,
    dacl: *mut ACL,
}

impl Drop for Read {
    fn drop(&mut self) {
        // SAFETY: `descriptor` was allocated by GetSecurityInfo with LocalAlloc and is freed once, here; `dacl` points
        // into it and is not used after.
        unsafe { LocalFree(self.descriptor) };
    }
}

fn read(object: HANDLE, kind: SE_OBJECT_TYPE) -> Result<Read, Failure> {
    let mut dacl: *mut ACL = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `object` is an open handle (or key) of `kind` with READ_CONTROL; the owner, group and SACL pointers may
    // be null; the call writes the DACL, which points into the descriptor it allocates with LocalAlloc, owned by
    // `Read`.
    let e = unsafe {
        GetSecurityInfo(
            object,
            kind,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut dacl,
            null_mut(),
            &mut descriptor,
        )
    };
    if e != ERROR_SUCCESS {
        return Err(Failure { call: "GetSecurityInfo", error: e });
    }
    if descriptor.is_null() {
        return Err(Failure { call: "GetSecurityInfo", error: ERROR_INVALID_ACL });
    }
    Ok(Read { descriptor, dacl })
}

/// The SID inside an entry, for the six kinds laid out as an allowed entry (header, mask, SID), when it fits inside
/// the entry; None for any other kind, which is copied as it is.
///
/// # Safety
/// `ace` points at an entry of a valid access list, `AceSize` bytes long.
unsafe fn ace_sid(ace: *const ACE_HEADER) -> Option<PSID> {
    // SAFETY: `ace` points at a valid entry (the caller's contract), whose header is readable.
    let header = unsafe { *ace };
    let kind = u32::from(header.AceType);
    let laid_out = [
        ACCESS_ALLOWED_ACE_TYPE,
        ACCESS_DENIED_ACE_TYPE,
        SYSTEM_AUDIT_ACE_TYPE,
        SYSTEM_ALARM_ACE_TYPE,
        ACCESS_ALLOWED_CALLBACK_ACE_TYPE,
        ACCESS_DENIED_CALLBACK_ACE_TYPE,
    ];
    let start = std::mem::offset_of!(ACCESS_ALLOWED_ACE, SidStart);
    // The smallest SID is eight bytes: revision, count, authority.
    if !laid_out.contains(&kind) || usize::from(header.AceSize) < start + 8 {
        return None;
    }
    let sid = (ace as *const u8).wrapping_add(start) as PSID;
    // SAFETY: at least eight bytes of the entry follow `start` (checked above); IsValidSid reads the SID's header and
    // the count of sub-authorities it states.
    if unsafe { IsValidSid(sid) } == 0 {
        return None;
    }
    // SAFETY: `sid` is a valid SID (checked above); the call reads its length.
    let len = unsafe { GetLengthSid(sid) } as usize;
    (start + len <= usize::from(header.AceSize)).then_some(sid)
}

/// The entries of the file's or folder's access list; None when it has no list at all.
pub(crate) fn entries(object: &Handle) -> Result<Option<Vec<Ace>>, Failure> {
    entries_of(object.raw(), SE_FILE_OBJECT)
}

/// The entries of the access list of `object`, an open handle (or key) of `kind` with READ_CONTROL: a window station,
/// a desktop or a registry key as well as a file. None when it has no list at all.
pub(crate) fn entries_of(object: HANDLE, kind: SE_OBJECT_TYPE) -> Result<Option<Vec<Ace>>, Failure> {
    let r = read(object, kind)?;
    if r.dacl.is_null() {
        return Ok(None);
    }
    let mut out = Vec::new();
    for ace in aces(r.dacl)? {
        // SAFETY: `ace` points at an entry of the list `r` holds, which lives until the end of this function.
        let header = unsafe { *ace };
        // SAFETY: as above; the entry is a valid entry of a valid list.
        let sid = unsafe { ace_sid(ace) }.map(|p| {
            // SAFETY: `p` is a valid SID inside the entry (`ace_sid` checked its length against the entry).
            let len = unsafe { GetLengthSid(p) } as usize;
            // SAFETY: `p` holds `len` readable bytes (as above).
            unsafe { std::slice::from_raw_parts(p as *const u8, len) }.to_vec()
        });
        let mask = if sid.is_some() {
            let at = (ace as *const u8).wrapping_add(std::mem::offset_of!(ACCESS_ALLOWED_ACE, Mask)) as *const u32;
            // SAFETY: an entry laid out as an allowed entry holds its four-byte mask right after the header, inside
            // the entry (`ace_sid` checked the entry is long enough for the header, the mask and a SID).
            unsafe { at.read_unaligned() }
        } else {
            0
        };
        out.push(Ace { kind: header.AceType, flags: header.AceFlags, mask, sid });
    }
    Ok(Some(out))
}

/// The count of entries and the bytes in use of the valid list `dacl`.
fn size_info(dacl: *mut ACL) -> Result<ACL_SIZE_INFORMATION, Failure> {
    let mut info = ACL_SIZE_INFORMATION::default();
    let (into, bytes) = ((&mut info as *mut ACL_SIZE_INFORMATION).cast(), size_of::<ACL_SIZE_INFORMATION>() as u32);
    // SAFETY: `dacl` is a valid list; `into` points at `info`, the structure of the class asked for, its size passed.
    if unsafe { GetAclInformation(dacl, into, bytes, AclSizeInformation) } == 0 {
        return Err(failed("GetAclInformation"));
    }
    Ok(info)
}

/// Pointers to the entries of the valid list `dacl`, in order.
fn aces(dacl: *mut ACL) -> Result<Vec<*const ACE_HEADER>, Failure> {
    let info = size_info(dacl)?;
    let mut out = Vec::with_capacity(info.AceCount as usize);
    for i in 0..info.AceCount {
        let mut p = null_mut();
        // SAFETY: `dacl` is a valid list and `i` is below its count; the call writes a pointer into the list to `p`.
        if unsafe { GetAce(dacl, i, &mut p) } == 0 || p.is_null() {
            return Err(failed("GetAce"));
        }
        out.push(p as *const ACE_HEADER);
    }
    Ok(out)
}

/// Applies `op` to the object `object` (opened with READ_CONTROL and WRITE_DAC), whose kind the caller read from its
/// handle: takes every entry of `who` off it (inherited ones too), then, for a grant, adds the grant's entries after
/// the explicit deny entries. A strip that finds nothing writes nothing; a list that is missing is never granted into
/// (`null_dacl`), and a link is never granted (`grant_op`). Returns how many entries were taken off.
pub(crate) fn apply(object: &Handle, kind: Kind, op: Op, who: &Sid) -> Result<u32, Failure> {
    change(object.raw(), SE_FILE_OBJECT, kind, op, who)
}

/// Takes every entry of `who` off the registry key `key` (opened with READ_CONTROL and WRITE_DAC), inherited ones too,
/// and off nothing below it (`RegSetKeySecurity` writes this one key's list). Returns how many were taken off.
pub(crate) fn strip_key(key: HKEY, who: &Sid) -> Result<u32, Failure> {
    change(key, SE_REGISTRY_KEY, Kind::Folder, Op::Strip, who)
}

/// Adds one allowed entry for each identity and mask of `grants` to the access list of `object` (an open handle of
/// `kind` with READ_CONTROL and WRITE_DAC), with no inheritance flags, after the explicit deny entries. Removes and
/// changes nothing, whoever an entry names: also not the entries the identity has already. A missing list is never
/// granted into (`null_dacl`). This is not atomic: the list is read and then written whole, so an entry another program
/// adds between the two is lost. Windows offers no call that adds one entry in place.
#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
pub(crate) fn add_allowed(object: HANDLE, kind: SE_OBJECT_TYPE, grants: &[(&Sid, u32)]) -> Result<(), Failure> {
    let grants: Vec<(&Sid, u32, u8)> = grants.iter().map(|&(who, mask)| (who, mask, 0)).collect();
    rewrite(object, kind, None, &grants).map(|_| ())
}

/// `apply` on an object of the security kind `object_kind`: a file or folder, or a registry key (strips only).
fn change(object: HANDLE, object_kind: SE_OBJECT_TYPE, kind: Kind, op: Op, who: &Sid) -> Result<u32, Failure> {
    let grants = match op {
        Op::Strip => Vec::new(),
        _ => grant_entries(op, kind).ok_or(Failure { call: "grant_op", error: ERROR_INVALID_PARAMETER })?,
    };
    let grants: Vec<(&Sid, u32, u8)> = grants.into_iter().map(|(mask, flags)| (who, mask, flags)).collect();
    rewrite(object, object_kind, Some(who), &grants)
}

/// Writes the list of `object` anew: without the entries of `strip` (none is taken off when it is None), and with an
/// allowed entry for each (identity, mask, inheritance flags) of `grants` after the explicit deny entries; every other
/// entry is copied as it is, in its order. Returns how many were taken off. Writes nothing when nothing changes.
fn rewrite(
    object: HANDLE,
    object_kind: SE_OBJECT_TYPE,
    strip: Option<&Sid>,
    grants: &[(&Sid, u32, u8)],
) -> Result<u32, Failure> {
    let r = read(object, object_kind)?;
    let mut control = 0u16;
    let mut revision = 0u32;
    // SAFETY: `r.descriptor` is the valid descriptor GetSecurityInfo returned; the call writes its control bits and
    // revision.
    if unsafe { GetSecurityDescriptorControl(r.descriptor, &mut control, &mut revision) } == 0 {
        return Err(failed("GetSecurityDescriptorControl"));
    }
    // SAFETY: GetSecurityInfo wrote `r.dacl` as null or as a pointer to the valid list inside `r.descriptor`, which
    // `r` keeps allocated until the end of this function.
    let Some(dacl) = (unsafe { r.dacl.as_ref() }) else {
        // No access list at all: everyone may do anything. Nothing to take off; never grant into that.
        return if grants.is_empty() {
            Ok(0)
        } else {
            Err(Failure { call: "null_dacl", error: ERROR_INVALID_ACL })
        };
    };
    let info = size_info(r.dacl)?;
    let room = grants.len().max(3) * (size_of::<ACCESS_ALLOWED_ACE>() + SECURITY_MAX_SID_SIZE as usize);
    // An access list's size is counted in 16 bits and its entries are DWORD-aligned.
    let size = (info.AclBytesInUse as usize + room).div_ceil(4) * 4;
    let size = if grants.is_empty() { size.min(0xFFFC) } else { size };
    if size > 0xFFFC {
        return Err(Failure { call: "InitializeAcl", error: ERROR_INVALID_ACL });
    }
    let mut words = vec![0u32; size / 4];
    let acl = words.as_mut_ptr() as *mut ACL;
    let acl_revision = u32::from(dacl.AclRevision);
    // SAFETY: `words` holds `size` bytes, the length passed, aligned to 4 as a list needs.
    if unsafe { InitializeAcl(acl, size as u32, acl_revision) } == 0 {
        return Err(failed("InitializeAcl"));
    }
    let mut removed = 0u32;
    let mut added = grants.is_empty();
    let add = |acl: *mut ACL| -> Result<(), Failure> {
        for &(who, mask, flags) in grants {
            // SAFETY: `acl` is the list initialised above, in `words`, with room for every grant's entry with any SID;
            // `who` is a valid SID that outlives the call.
            if unsafe { AddAccessAllowedAceEx(acl, acl_revision, u32::from(flags), mask, who.as_psid()) } == 0 {
                return Err(failed("AddAccessAllowedAceEx"));
            }
        }
        Ok(())
    };
    for ace in aces(r.dacl)? {
        // SAFETY: `ace` points at an entry of the list `r` holds, alive until the end of this function.
        let header = unsafe { *ace };
        let explicit_deny =
            u32::from(header.AceType) == ACCESS_DENIED_ACE_TYPE && header.AceFlags & INHERITED_ACE as u8 == 0;
        if !added && !explicit_deny {
            add(acl)?;
            added = true;
        }
        if let Some(who) = strip {
            // SAFETY: as above; the entry is a valid entry of a valid list.
            if let Some(sid) = unsafe { ace_sid(ace) } {
                // SAFETY: both are valid SIDs (`ace_sid` checked the entry's; `who` is owned).
                if unsafe { EqualSid(sid, who.as_psid()) } != 0 {
                    removed += 1;
                    continue;
                }
            }
        }
        // SAFETY: `acl` is the list initialised above; `ace` is a valid entry of `AceSize` bytes, copied as it is to
        // the end (MAXDWORD). The new list was sized for every old entry and the grants.
        if unsafe { AddAce(acl, acl_revision, MAXDWORD, ace.cast(), u32::from(header.AceSize)) } == 0 {
            return Err(failed("AddAce"));
        }
    }
    if !added {
        add(acl)?;
    }
    if grants.is_empty() && removed == 0 {
        return Ok(0);
    }
    // SAFETY: SECURITY_DESCRIPTOR is plain data (a revision, flags and pointers), for which all zeroes is a valid
    // value; InitializeSecurityDescriptor sets it below.
    let mut sd: SECURITY_DESCRIPTOR = unsafe { std::mem::zeroed() };
    let psd: PSECURITY_DESCRIPTOR = (&mut sd as *mut SECURITY_DESCRIPTOR).cast();
    // SAFETY: `sd` is a SECURITY_DESCRIPTOR the call initialises in place.
    if unsafe { InitializeSecurityDescriptor(psd, SECURITY_DESCRIPTOR_REVISION) } == 0 {
        return Err(failed("InitializeSecurityDescriptor"));
    }
    // SAFETY: `sd` is initialised; `acl` (in `words`) outlives every use of `sd` below.
    if unsafe { SetSecurityDescriptorDacl(psd, 1, acl, 0) } == 0 {
        return Err(failed("SetSecurityDescriptorDacl"));
    }
    let kept = SE_DACL_AUTO_INHERITED | SE_DACL_PROTECTED;
    // SAFETY: `sd` is initialised; only the two bits of interest are set, as the old descriptor had them.
    if unsafe { SetSecurityDescriptorControl(psd, kept, control & kept) } == 0 {
        return Err(failed("SetSecurityDescriptorControl"));
    }
    if object_kind == SE_REGISTRY_KEY {
        // SAFETY: `object` is an open key with WRITE_DAC; `sd` and the list it points at outlive the call, which
        // writes this one key's list and nothing below it.
        let e = unsafe { RegSetKeySecurity(object, DACL_SECURITY_INFORMATION, psd) };
        if e != ERROR_SUCCESS {
            return Err(Failure { call: "RegSetKeySecurity", error: e });
        }
        return Ok(removed);
    }
    if object_kind == SE_WINDOW_OBJECT {
        // A window station is a user object, which has a call of its own.
        // SAFETY: `object` is an open window station (or desktop) with WRITE_DAC; the call reads the one flag word
        // given; `sd` and the list it points at outlive the call, which writes this one object's list.
        if unsafe { SetUserObjectSecurity(object, &DACL_SECURITY_INFORMATION, psd) } == 0 {
            return Err(failed("SetUserObjectSecurity"));
        }
        return Ok(removed);
    }
    // SAFETY: `object` is an open handle with WRITE_DAC; `sd` and the list it points at outlive the call, which
    // writes this one object's list and nothing below it.
    if unsafe { SetKernelObjectSecurity(object, DACL_SECURITY_INFORMATION, psd) } == 0 {
        return Err(failed("SetKernelObjectSecurity"));
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::fs::{self, open_child, open_folder, Want, ROOT_ACCESS};
    use crate::win::scratch::Scratch;
    use crate::win::sid;
    use windows_sys::Win32::Security::WinBuiltinGuestsSid;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn mine(object: &Handle, who: &Sid) -> Vec<Ace> {
        entries(object).unwrap().expect("no access list").into_iter().filter(|a| a.is_for(who)).collect()
    }

    #[test]
    fn a_grant_puts_the_trials_entries_and_a_strip_takes_them_all_off() {
        let s = Scratch::new("acl-apply");
        s.dir("sub");
        s.file("f", 1);
        let who = sid::container().unwrap();
        let root = open_folder(&s.text(), ROOT_ACCESS).unwrap();
        let sub = open_child(&root, &w("sub"), Want::Change).unwrap();
        let file = open_child(&root, &w("f"), Want::Change).unwrap();
        assert_eq!(apply(&root, fs::Kind::Folder, Op::GrantSession { root: true }, &who).unwrap(), 0);
        let got: Vec<(u32, u8)> = mine(&root, &who).iter().map(|a| (a.mask, a.flags)).collect();
        assert_eq!(got, [(SESS_ROOT_MASK, 0), (SESS_DIR_MASK, CI | IO), (SESS_FILE_MASK, OI | IO)]);
        // A second grant replaces, it does not add.
        assert_eq!(apply(&root, fs::Kind::Folder, Op::GrantSession { root: true }, &who).unwrap(), 3);
        assert_eq!(mine(&root, &who).len(), 3);
        apply(&sub.handle, fs::Kind::Folder, Op::GrantDisc, &who).unwrap();
        let got: Vec<(u32, u8)> = mine(&sub.handle, &who).iter().map(|a| (a.mask, a.flags)).collect();
        assert_eq!(got, [(DISC_DIR_MASK, CI), (DISC_FILE_MASK, OI | IO)]);
        apply(&file.handle, fs::Kind::File, Op::GrantDisc, &who).unwrap();
        let got: Vec<(u32, u8)> = mine(&file.handle, &who).iter().map(|a| (a.mask, a.flags)).collect();
        assert_eq!(got, [(DISC_FILE_MASK, 0)]);
        assert_eq!(apply(&root, fs::Kind::Folder, Op::Strip, &who).unwrap(), 3);
        assert_eq!(apply(&root, fs::Kind::Folder, Op::Strip, &who).unwrap(), 0);
        assert!(mine(&root, &who).is_empty());
        assert_eq!(
            apply(&root, fs::Kind::Link, Op::GrantDisc, &who).unwrap_err(),
            Failure { call: "grant_op", error: ERROR_INVALID_PARAMETER }
        );
    }

    /// `add_allowed` adds and does nothing else: every entry that was there stays, in its order, also the ones of an
    /// identity that is given one more. The new ones stand after the explicit deny entry (put on for the Guests group,
    /// which the test's user is not in) and before the first allowed one, without flags.
    #[test]
    fn an_added_entry_leaves_every_other_alone() {
        let s = Scratch::new("acl-add");
        let (who, user) = (sid::container().unwrap(), sid::user().unwrap());
        let guests = sid::well_known(WinBuiltinGuestsSid).unwrap();
        let deny = format!("*{}:(R)", sid::text(&guests).unwrap());
        let out = std::process::Command::new("icacls").arg(s.path()).arg("/deny").arg(deny).output().unwrap();
        assert!(out.status.success(), "icacls: {}", String::from_utf8_lossy(&out.stdout));
        let root = open_folder(&s.text(), ROOT_ACCESS).unwrap();
        apply(&root, fs::Kind::Folder, Op::GrantSession { root: true }, &who).unwrap();
        let before = entries(&root).unwrap().expect("no access list");
        assert_eq!(before.iter().filter(|a| a.is_for(&who)).count(), 3, "{before:?}");
        let grants = [(&user, DISC_FILE_MASK), (&who, DISC_DIR_MASK)];
        add_allowed(root.raw(), SE_FILE_OBJECT, &grants).unwrap();
        let denies = |a: &&Ace| u32::from(a.kind) == ACCESS_DENIED_ACE_TYPE && a.flags & INHERITED_ACE as u8 == 0;
        let at = before.iter().take_while(denies).count();
        assert_eq!(at, 1, "not one explicit deny entry at the front: {before:?}");
        assert!(before[0].is_for(&guests), "{before:?}");
        assert_eq!(u32::from(before[1].kind), ACCESS_ALLOWED_ACE_TYPE, "{before:?}");
        let mut want = before.clone();
        for (i, (sid, mask)) in grants.iter().enumerate() {
            let kind = ACCESS_ALLOWED_ACE_TYPE as u8;
            want.insert(at + i, Ace { kind, flags: 0, mask: *mask, sid: Some(sid.bytes()) });
        }
        assert_eq!(entries(&root).unwrap().expect("no access list"), want);
    }

    #[test]
    fn the_masks_are_the_trials() {
        assert_eq!(FILE_TRAVERSE, 0x20);
        for m in [DISC_FILE_MASK, SESS_FILE_MASK] {
            assert_eq!(m & FILE_TRAVERSE, 0, "a file's mask holds execute: {m:#x}");
        }
        assert_eq!(SESS_ROOT_MASK & DELETE, 0);
        assert_ne!(SESS_DIR_MASK & DELETE, 0);
    }
}
