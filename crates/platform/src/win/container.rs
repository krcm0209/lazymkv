//! The identity of the app container that plays a disc's menu, and the one entry that lets it read a folder (ruling
//! MR3-R10). The engine calls this with raised rights on the release's `menu-runtime`, so an entry is only ever added,
//! to one real folder: a link, a junction or a file in the folder's place is refused before anything is read or
//! changed. Every error is a Windows error number, which `raw_os_error` gives.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::mem::offset_of;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::core::HRESULT;
use windows_sys::Win32::Foundation::{
    ERROR_DIRECTORY, ERROR_INVALID_ACL, ERROR_INVALID_DATA, ERROR_INVALID_NAME, ERROR_INVALID_SID, ERROR_SUCCESS,
    WIN32_ERROR,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSidToSidW, GetNamedSecurityInfoW, SetEntriesInAclW, SetNamedSecurityInfoW, EXPLICIT_ACCESS_W,
    GRANT_ACCESS, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName;
use windows_sys::Win32::Security::{
    EqualSid, FreeSid, GetAce, ACCESS_ALLOWED_ACE, ACE_FLAGS, ACE_HEADER, ACL, CONTAINER_INHERIT_ACE,
    DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE, NO_PROPAGATE_INHERIT_ACE, OBJECT_INHERIT_ACE, PSECURITY_DESCRIPTOR,
    PSID, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};

use super::folder::is_real_folder;
use super::{sid_string, until_nul, wide, LocalMemory};
use crate::READ_EXECUTE;

/// winnt.h's `ACCESS_ALLOWED_ACE_TYPE`: an entry that allows, laid out as an `ACCESS_ALLOWED_ACE`.
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;

/// A SID that the derivation from a profile's name allocated, freed with `FreeSid` on drop.
struct DerivedSid(PSID);

impl Drop for DerivedSid {
    fn drop(&mut self) {
        // SAFETY: every `DerivedSid` holds a non-null SID that DeriveAppContainerSidFromAppContainerName allocated,
        // whose documentation names FreeSid; it is freed once, here.
        unsafe { FreeSid(self.0) };
    }
}

/// A folder's access list and the descriptor it lies in, which is freed on drop. The list is null when the folder has
/// none, which lets everyone do everything.
struct FolderList {
    dacl: *mut ACL,
    _descriptor: LocalMemory,
}

/// `crate::container_sid`.
pub(crate) fn container_sid(profile: &str) -> io::Result<String> {
    let name = whole(profile, ERROR_INVALID_NAME)?;
    let mut sid: PSID = null_mut();
    // SAFETY: `name` is NUL-terminated and outlives the call; the call writes the SID it allocates to `sid`.
    let result = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
    if result < 0 {
        return Err(hresult_error(result));
    }
    // The SID in a binding whose address is never taken, checked before it is owned.
    let sid = sid;
    if sid.is_null() {
        return Err(windows_error(ERROR_INVALID_DATA));
    }
    let sid = DerivedSid(sid);
    sid_string(sid.0).map_err(numbered)
}

/// `crate::folder_entry_present`.
pub(crate) fn folder_entry_present(folder: &Path, sid: &str) -> io::Result<bool> {
    let sid = sid_of(sid)?;
    let list = folder_list(&real_folder(folder)?)?;
    // The list in a binding whose address is never taken, so that the code scanner sees the null check cover its use.
    let dacl = list.dacl;
    if dacl.is_null() {
        return Ok(false);
    }
    // SAFETY: the non-null `dacl` points at the list in the descriptor that `list` owns, alive here.
    let count = unsafe { (*dacl).AceCount };
    for index in 0..u32::from(count) {
        let mut ace = null_mut();
        // SAFETY: `index` is below the list's AceCount; the call writes the entry's address, inside the list, to `ace`.
        if unsafe { GetAce(dacl, index, &mut ace) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // The entry in a binding whose address is never taken, so that the code scanner sees the null check cover its
        // use.
        let ace = ace.cast::<ACE_HEADER>();
        if ace.is_null() {
            return Err(windows_error(ERROR_INVALID_DATA));
        }
        // SAFETY: a non-null `ace` points at the entry GetAce found, and every entry starts with an ACE_HEADER.
        let header = unsafe { *ace };
        if header.AceType != ACCESS_ALLOWED_ACE_TYPE || !reaches_everything(header.AceFlags) {
            continue;
        }
        // SAFETY: as above, and an entry of this type is an ACCESS_ALLOWED_ACE.
        let mask = unsafe { (*ace.cast::<ACCESS_ALLOWED_ACE>()).Mask };
        // An ACCESS_ALLOWED_ACE's SID starts at SidStart, inside the list.
        let named: PSID = ace.cast::<u8>().wrapping_add(offset_of!(ACCESS_ALLOWED_ACE, SidStart)).cast();
        // SAFETY: `named` is the entry's SID and `sid` holds the one ConvertStringSidToSidW made; both are only read.
        if mask & READ_EXECUTE == READ_EXECUTE && unsafe { EqualSid(named, sid.0) } != 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `crate::add_folder_entry`.
pub(crate) fn add_folder_entry(folder: &Path, sid: &str) -> io::Result<()> {
    let sid = sid_of(sid)?;
    let name = real_folder(folder)?;
    let list = folder_list(&name)?;
    // A new list made from none would hold this one entry and keep everyone else out.
    if list.dacl.is_null() {
        return Err(windows_error(ERROR_INVALID_ACL));
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: READ_EXECUTE,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: sid.0.cast(), // with TRUSTEE_IS_SID, the SID itself
        },
    };
    let mut merged: *mut ACL = null_mut();
    // SAFETY: one entry is passed, whose SID `sid` owns, and the folder's list, which `list` owns; all outlive the
    // call, which writes the list it allocates with LocalAlloc to `merged`.
    let status = unsafe { SetEntriesInAclW(1, &entry, list.dacl, &mut merged) };
    if status != ERROR_SUCCESS {
        return Err(windows_error(status));
    }
    // The list in a binding whose address is never taken, checked before it is owned: setting a null list would let
    // everyone do everything.
    let merged = merged;
    if merged.is_null() {
        return Err(windows_error(ERROR_INVALID_DATA));
    }
    let _merged = LocalMemory(merged.cast());
    // Only the list is named, neither PROTECTED_ nor UNPROTECTED_DACL_SECURITY_INFORMATION, so a protected list stays
    // protected and any other goes on inheriting. Windows gives the inherited entries to everything below, except where
    // a list is protected.
    // SAFETY: `name` is NUL-terminated and `merged` is the non-null list `_merged` owns; both outlive the call. The
    // owner, group and system list are not set, so their pointers are null.
    let status = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            merged,
            null(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(windows_error(status));
    }
    Ok(())
}

/// Whether an entry with the inheritance flags `flags` applies to its folder and to everything below, at any depth.
fn reaches_everything(flags: u8) -> bool {
    let has = |flag: ACE_FLAGS| ACE_FLAGS::from(flags) & flag != 0;
    has(CONTAINER_INHERIT_ACE) && has(OBJECT_INHERIT_ACE) && !has(INHERIT_ONLY_ACE) && !has(NO_PROPAGATE_INHERIT_ACE)
}

/// The name of `folder` for a Windows call. A link, a junction or a file is refused with `ERROR_DIRECTORY`, since
/// SetNamedSecurityInfoW follows a link (Ruling T3-3-b).
fn real_folder(folder: &Path) -> io::Result<Vec<u16>> {
    let name = whole(folder, ERROR_INVALID_NAME)?;
    if !is_real_folder(&fs::symlink_metadata(folder)?) {
        return Err(windows_error(ERROR_DIRECTORY));
    }
    Ok(name)
}

/// The access list of the folder `name`, which `real_folder` gave.
fn folder_list(name: &[u16]) -> io::Result<FolderList> {
    let (mut dacl, mut descriptor): (*mut ACL, PSECURITY_DESCRIPTOR) = (null_mut(), null_mut());
    // SAFETY: `name` is NUL-terminated and outlives the call; the owner, group and system list pointers may be null;
    // the call writes the list's address, which points into the descriptor it allocates with LocalAlloc.
    let status = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut dacl,
            null_mut(),
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(windows_error(status));
    }
    // The descriptor in a binding whose address is never taken, checked before it is owned.
    let descriptor = descriptor;
    if descriptor.is_null() {
        return Err(windows_error(ERROR_INVALID_DATA));
    }
    Ok(FolderList { dacl, _descriptor: LocalMemory(descriptor) })
}

/// The SID whose string form is `text`, in memory that is freed on drop. Only that form is taken (`S-1-...`): Windows
/// also reads two-letter names, such as `WD` for Everyone, and those are refused.
fn sid_of(text: &str) -> io::Result<LocalMemory> {
    let units = whole(text, ERROR_INVALID_SID)?;
    let mut sid: PSID = null_mut();
    // SAFETY: `units` is NUL-terminated and outlives the call, which writes the SID it allocates with LocalAlloc to
    // `sid`.
    if unsafe { ConvertStringSidToSidW(units.as_ptr(), &mut sid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // The SID in a binding whose address is never taken, checked before it is owned.
    let sid = sid;
    if sid.is_null() {
        return Err(windows_error(ERROR_INVALID_DATA));
    }
    let sid = LocalMemory(sid);
    if sid_string(sid.0).map_err(numbered)? != text {
        return Err(windows_error(ERROR_INVALID_SID));
    }
    Ok(sid)
}

/// `text` as `wide` gives it, or the error `refusal` when it holds a NUL, where a Windows call would stop reading and
/// take the part before it for the whole.
fn whole(text: impl AsRef<OsStr>, refusal: WIN32_ERROR) -> io::Result<Vec<u16>> {
    let units = wide(text);
    if until_nul(&units).len() + 1 != units.len() {
        return Err(windows_error(refusal));
    }
    Ok(units)
}

/// The error with the Windows error number `code`.
fn windows_error(code: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

/// `error` itself when it has a Windows error number, else `ERROR_INVALID_DATA`: `sid_string` gives an error without
/// one when Windows reports success but returns no string.
fn numbered(error: io::Error) -> io::Error {
    if error.raw_os_error().is_some() {
        error
    } else {
        windows_error(ERROR_INVALID_DATA)
    }
}

/// The error of the failed `result`: the Windows error number it was made from (`HRESULT_FROM_WIN32`, 0x8007....), or
/// `result` itself when it holds none.
pub(super) fn hresult_error(result: HRESULT) -> io::Error {
    let bits = result as u32;
    if bits & 0xFFFF_0000 == 0x8007_0000 {
        windows_error(bits & 0xFFFF)
    } else {
        io::Error::from_raw_os_error(result)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::ptr::null;

    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, E_FAIL, E_INVALIDARG};
    use windows_sys::Win32::Security::PROTECTED_DACL_SECURITY_INFORMATION;

    use super::*;
    use crate::security::AclEntry;
    use crate::win::{own_token, read_path, Descriptor};

    /// The container profile's name (the launcher's `PROFILE_NAME`).
    const PROFILE: &str = "lazymkv.menu";
    /// The identity the launcher printed for that name on the Windows machine.
    const IDENTITY: &str = "S-1-15-2-1891080060-4276903923-656229085-3841198087-2423902025-831708893-409857602";
    /// Another container's identity, one number away from `IDENTITY`.
    const ANOTHER: &str = "S-1-15-2-1891080060-4276903923-656229085-3841198087-2423902025-831708893-409857603";

    /// The entries for `sid` on `path`, as the test-only reader finds them.
    fn entries_for(path: &Path, sid: &str) -> Vec<AclEntry> {
        read_path(path).unwrap().entries.into_iter().filter(|entry| entry.sid == sid).collect()
    }

    /// The entry `add_folder_entry` makes for `IDENTITY`, as it stands with the inheritance flags `flags`.
    fn entry(flags: u8) -> AclEntry {
        AclEntry { kind: 0, flags, mask: READ_EXECUTE, sid: IDENTITY.to_owned() }
    }

    /// Full control for the user who runs the tests, inherited by everything below, so that a scratch folder with a
    /// list of its own can still be written to and removed.
    fn own_entry() -> String {
        format!("(A;OICI;FA;;;{})", own_token().unwrap().user_sid)
    }

    /// Gives `path` the list of `sddl`, protected from its parent's; `D:NO_ACCESS_CONTROL` takes its list away.
    fn set_protected_list(path: &Path, sddl: &str) {
        let (descriptor, name) = (Descriptor::from_sddl(sddl).unwrap(), wide(path));
        // SAFETY: the name is NUL-terminated; the list is null or belongs to `descriptor`, which outlives the call.
        let code = unsafe {
            SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION, null_mut(), null_mut(),
                descriptor.dacl(), null())
        };
        assert_eq!(code, 0, "SetNamedSecurityInfoW(list): {}", io::Error::from_raw_os_error(code as i32));
    }

    /// The Windows error number of a call that must have failed.
    fn number<T: std::fmt::Debug>(result: io::Result<T>) -> u32 {
        let error = result.expect_err("the call must fail");
        error.raw_os_error().unwrap_or_else(|| panic!("{error:?} holds no Windows error number")) as u32
    }

    #[test]
    fn the_identity_of_the_profile_name_is_the_one_the_launcher_printed() {
        assert_eq!(container_sid(PROFILE).unwrap(), IDENTITY);
    }

    #[test]
    fn a_profile_name_with_a_nul_is_refused() {
        // Windows would read the name up to the NUL and give the identity of another name.
        assert_eq!(number(container_sid("lazymkv.menu\0x")), ERROR_INVALID_NAME);
    }

    #[test]
    fn an_entry_is_added_once_and_reaches_the_files() {
        let dir = Scratch::new("container-add");
        let folder = dir.0.join("menu-runtime");
        let below = folder.join("lib");
        fs::create_dir_all(&below).unwrap();
        let (file, deeper) = (folder.join("before.txt"), below.join("before.txt"));
        fs::write(&file, "").unwrap();
        fs::write(&deeper, "").unwrap();
        let before = read_path(&folder).unwrap();
        assert!(!folder_entry_present(&folder, IDENTITY).unwrap(), "before the add: {before:?}");

        add_folder_entry(&folder, IDENTITY).unwrap();
        let after = read_path(&folder).unwrap();
        assert!(folder_entry_present(&folder, IDENTITY).unwrap(), "after the add: {after:?}");
        assert!(!folder_entry_present(&folder, ANOTHER).unwrap(), "another identity has no entry: {after:?}");
        // 0x03 is inherited by sub-folders and files; 0x10 is an entry that was inherited.
        assert_eq!(entries_for(&folder, IDENTITY), [entry(0x03)], "the folder's own entry");
        assert_eq!(entries_for(&file, IDENTITY), [entry(0x10)], "the file that was there");
        assert_eq!(entries_for(&below, IDENTITY), [entry(0x13)], "the sub-folder that was there");
        assert_eq!(entries_for(&deeper, IDENTITY), [entry(0x10)], "the file in the sub-folder");
        assert!(folder_entry_present(&below, IDENTITY).unwrap(), "an inherited entry counts");
        let later = folder.join("after.txt");
        fs::write(&later, "").unwrap();
        assert_eq!(entries_for(&later, IDENTITY), [entry(0x10)], "a file made afterwards");

        add_folder_entry(&folder, IDENTITY).unwrap();
        let again = read_path(&folder).unwrap();
        assert_eq!(entries_for(&folder, IDENTITY), [entry(0x03)], "a second add leaves one entry");
        assert_eq!(entries_for(&file, IDENTITY), [entry(0x10)], "a second add leaves one entry on the file");
        for (when, read) in [("first", after), ("second", again)] {
            let others: Vec<AclEntry> = read.entries.into_iter().filter(|entry| entry.sid != IDENTITY).collect();
            assert_eq!(others, before.entries, "the other entries after the {when} add");
            assert!(read.owner == before.owner, "the {when} add changed the owner");
        }
    }

    #[test]
    fn a_protected_folder_stays_protected_and_an_inheriting_one_keeps_inheriting() {
        let dir = Scratch::new("container-protection");
        let (inheriting, protected) = (dir.0.join("inheriting"), dir.0.join("protected"));
        for folder in [&inheriting, &protected] {
            fs::create_dir(folder).unwrap();
        }
        set_protected_list(&protected, &format!("D:P{}(A;OICI;FR;;;BU)", own_entry())); // BU is Users
        for (folder, is_protected) in [(&inheriting, false), (&protected, true)] {
            let before = read_path(folder).unwrap();
            assert_eq!(before.protected, is_protected, "before the add: {before:?}");
            add_folder_entry(folder, IDENTITY).unwrap();
            let after = read_path(folder).unwrap();
            assert_eq!(after.protected, is_protected, "after the add: {after:?}");
            assert_eq!(entries_for(folder, IDENTITY), [entry(0x03)]);
            let others: Vec<AclEntry> = after.entries.into_iter().filter(|entry| entry.sid != IDENTITY).collect();
            assert_eq!(others, before.entries, "the other entries, protected: {is_protected}");
        }
        // An entry the parent gets now reaches the folder that inherits and not the protected one.
        add_folder_entry(&dir.0, ANOTHER).unwrap();
        assert!(folder_entry_present(&inheriting, ANOTHER).unwrap(), "{:?}", read_path(&inheriting).unwrap());
        assert!(!folder_entry_present(&protected, ANOTHER).unwrap(), "{:?}", read_path(&protected).unwrap());
    }

    #[test]
    fn only_an_allowed_entry_that_is_whole_and_reaches_everything_counts() {
        let dir = Scratch::new("container-present");
        let own = own_entry();
        let cases = [
            ("read and execute, inherited by all", format!("(A;OICI;0x1200a9;;;{IDENTITY})"), true),
            ("more than read and execute", format!("(A;OICI;FA;;;{IDENTITY})"), true),
            ("a denied entry beside the allowed one",
             format!("(D;OICI;0x2;;;{IDENTITY})(A;OICI;0x1200a9;;;{IDENTITY})"), true),
            ("no entry", String::new(), false),
            ("another identity", format!("(A;OICI;0x1200a9;;;{ANOTHER})"), false),
            ("denied", format!("(D;OICI;0x1200a9;;;{IDENTITY})"), false),
            ("read without execute", format!("(A;OICI;FR;;;{IDENTITY})"), false),
            ("not inherited", format!("(A;;0x1200a9;;;{IDENTITY})"), false),
            ("inherited by files only", format!("(A;OI;0x1200a9;;;{IDENTITY})"), false),
            ("inherited by sub-folders only", format!("(A;CI;0x1200a9;;;{IDENTITY})"), false),
            ("not on the folder itself", format!("(A;OICIIO;0x1200a9;;;{IDENTITY})"), false),
            ("one level deep only", format!("(A;OICINP;0x1200a9;;;{IDENTITY})"), false),
        ];
        for (index, (what, entries, expected)) in cases.iter().enumerate() {
            let folder = dir.0.join(index.to_string());
            fs::create_dir(&folder).unwrap();
            set_protected_list(&folder, &format!("D:P{entries}{own}"));
            let found = read_path(&folder).unwrap().entries;
            assert_eq!(folder_entry_present(&folder, IDENTITY).unwrap(), *expected, "{what}: {found:?}");
        }
    }

    #[test]
    fn an_entry_is_completed_where_a_lesser_one_stands() {
        let dir = Scratch::new("container-lesser");
        // BU is Users.
        let others = format!("(A;OICI;0x1200a9;;;{ANOTHER}){}(A;OICI;FR;;;BU)", own_entry());
        let cases = [
            ("read without execute", format!("(A;OICI;FR;;;{IDENTITY})")),
            ("not inherited", format!("(A;;0x1200a9;;;{IDENTITY})")),
            ("not on the folder itself", format!("(A;OICIIO;0x1200a9;;;{IDENTITY})")),
        ];
        for (index, (what, lesser)) in cases.iter().enumerate() {
            let folder = dir.0.join(index.to_string());
            fs::create_dir(&folder).unwrap();
            set_protected_list(&folder, &format!("D:P{lesser}{others}"));
            let before = read_path(&folder).unwrap().entries;
            assert!(!folder_entry_present(&folder, IDENTITY).unwrap(), "{what}, before the add: {before:?}");
            add_folder_entry(&folder, IDENTITY).unwrap();
            let after = read_path(&folder).unwrap().entries;
            assert!(folder_entry_present(&folder, IDENTITY).unwrap(), "{what}, after the add: {after:?}");
            let of_others = |entries: Vec<AclEntry>| -> Vec<AclEntry> {
                entries.into_iter().filter(|entry| entry.sid != IDENTITY).collect()
            };
            let (before, after) = (of_others(before), of_others(after));
            assert_eq!(before.len(), 3, "{what}: the three other entries were set");
            assert_eq!(after, before, "{what}: the other identities' entries");
        }
    }

    #[test]
    fn a_junction_a_file_or_an_absent_folder_is_refused_and_nothing_changes() {
        let dir = Scratch::new("container-link");
        let target = dir.0.join("target");
        fs::create_dir(&target).unwrap();
        let link = dir.0.join("menu-runtime");
        let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(&link).arg(&target)
            .output().unwrap();
        assert!(made.status.success(), "mklink /J failed");
        let file = dir.0.join("file");
        fs::write(&file, "").unwrap();
        let read = |path: &PathBuf| read_path(path).unwrap();
        let before = (read(&target), read(&file));
        for path in [&link, &file] {
            assert_eq!(number(folder_entry_present(path, IDENTITY)), ERROR_DIRECTORY, "{}", path.display());
            assert_eq!(number(add_folder_entry(path, IDENTITY)), ERROR_DIRECTORY, "{}", path.display());
        }
        assert!((read(&target), read(&file)) == before, "a refused path keeps its list, and a junction's target too");
        let absent = dir.0.join("absent");
        assert_eq!(number(folder_entry_present(&absent, IDENTITY)), ERROR_FILE_NOT_FOUND);
        assert_eq!(number(add_folder_entry(&absent, IDENTITY)), ERROR_FILE_NOT_FOUND);
        assert!(!absent.exists());
        let with_nul = dir.0.join("target\0x");
        assert_eq!(number(folder_entry_present(&with_nul, IDENTITY)), ERROR_INVALID_NAME);
        assert_eq!(number(add_folder_entry(&with_nul, IDENTITY)), ERROR_INVALID_NAME);
    }

    #[test]
    fn a_malformed_identity_is_refused_and_nothing_changes() {
        let dir = Scratch::new("container-identity");
        let before = read_path(&dir.0).unwrap();
        // WD is Windows' short name of Everyone: an identity, but not one in its own form.
        let (cut, spaced) = (format!("{IDENTITY}\0x"), format!(" {IDENTITY}"));
        for sid in ["", "WD", "S-1-", "S-1-15-2-x", "not an identity", &cut, &spaced] {
            let (present, added) = (folder_entry_present(&dir.0, sid), add_folder_entry(&dir.0, sid));
            println!("{sid:?}: {present:?}, {added:?}");
            assert_ne!(number(present), 0, "{sid:?}");
            assert_ne!(number(added), 0, "{sid:?}");
        }
        assert!(read_path(&dir.0).unwrap() == before, "a refused identity leaves the list as it was");
    }

    #[test]
    fn a_folder_without_a_list_is_refused_and_stays_open_to_all() {
        let dir = Scratch::new("container-no-list");
        let folder = dir.0.join("menu-runtime");
        fs::create_dir(&folder).unwrap();
        set_protected_list(&folder, "D:NO_ACCESS_CONTROL");
        assert!(!folder_entry_present(&folder, IDENTITY).unwrap(), "no list holds no entry");
        assert_eq!(number(add_folder_entry(&folder, IDENTITY)), ERROR_INVALID_ACL);
        assert_eq!(read_path(&folder).unwrap().entries, []);
        // An empty list would keep everyone out; no list lets everyone in.
        fs::write(folder.join("still-open.txt"), "").unwrap();
    }

    #[test]
    fn a_failed_hresult_gives_the_windows_code_it_holds() {
        assert_eq!(hresult_error(E_INVALIDARG).raw_os_error(), Some(ERROR_INVALID_PARAMETER as i32));
        assert_eq!(hresult_error(E_FAIL).raw_os_error(), Some(E_FAIL));
    }

    #[test]
    fn an_error_without_a_windows_number_gets_one() {
        let without = io::Error::new(io::ErrorKind::InvalidData, "Windows returned no SID string");
        assert_eq!(numbered(without).raw_os_error(), Some(ERROR_INVALID_DATA as i32));
        assert_eq!(numbered(windows_error(ERROR_INVALID_SID)).raw_os_error(), Some(ERROR_INVALID_SID as i32));
    }
}
