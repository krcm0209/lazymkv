//! The engine's data folder (design part 3.5, MISS-ARCH-18; Rulings W6, T3-3-a to T3-3-c): created, when absent,
//! owned by Administrators with the protected access list from its first moment; then, created or found, refused if it
//! is a link, a junction, a file or a folder of another owner, or one that any account but Administrators and SYSTEM
//! may change (`security::list_fault`, the folder safety design), or if any entry below it, at any depth and without
//! following links, is a link or a junction or has such an owner or such a list (review round 1 of pull request 3
//! (V3)); and otherwise given the protected access list. Setting the list replaces only the inherited entries below:
//! each entry keeps its owner, its explicit entries and any protected list as they were, which is why every entry is
//! checked before any change. Nothing is repaired (FS-3). Its default place comes from the registry, not the
//! environment (Ruling W1, amended after the whole-branch review (F2)), as does an account's profile folder, where
//! MakeMKV writes its debug log (review round 1 of pull request 3 (V14)). It also sets the process's own variables for
//! the Windows folder from Windows itself (design part 3.5). For Setup the same checks can be made without a change,
//! also while the engine writes in the folder (the installer's tasks, task 5; TS-R17), and on a folder that is held for
//! a deletion in it (TS-E14).

use std::ffi::OsString;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::thread;
use std::time::Duration;

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    NtCreateFile, FILE_DELETE_ON_CLOSE, FILE_NON_DIRECTORY_FILE, FILE_OPEN_IF, FILE_OPEN_REPARSE_POINT,
};
use windows_sys::Win32::Foundation::{
    RtlNtStatusToDosError, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, HANDLE, OBJ_CASE_INSENSITIVE, OBJ_DONT_REPARSE,
    UNICODE_STRING,
};
use windows_sys::Win32::Security::Authorization::{SetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, DELETE, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, READ_CONTROL,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ};
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

use super::host::owned;
use super::token::owner_and_list;
use super::{registry_text, wide, Descriptor};
use crate::security::{folder_sddl, list_fault, owner_allowed, AclEntry};
use crate::setup::HeldFolder;

/// The key below `HKEY_LOCAL_MACHINE` whose value `ProgramData` names the machine's ProgramData folder, as
/// `%SystemDrive%\ProgramData` (whole-branch review F2), and below which the key named by an account's SID holds the
/// account's profile folder as `ProfileImagePath` (review round 1 of pull request 3 (V14)).
const PROFILE_LIST_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
/// The variable a registry folder value may start with; it is replaced by the Windows folder's drive, never read from
/// the environment.
const SYSTEM_DRIVE: &str = "%SystemDrive%";
/// The two variables that name the Windows folder.
pub(super) const WINDOWS_FOLDER: [&str; 2] = ["SystemRoot", "windir"];
/// How often `Gone::IsFine` reads what cannot be read, and the pause between two times. Windows refuses to open a file
/// that was deleted until every other program has closed it, and only then is it gone.
const LOOKS: u32 = 20;
const LOOK_PAUSE: Duration = Duration::from_millis(50);
/// The file that is in a folder for as long as it is held. One that a PC without power left there is taken again.
const HOLDS: &str = "lazymkv-removal";

/// What is at a path, read through one open handle that follows no link, so that all of it is about the same file or
/// folder (FS-2, FS-5). Def: the folder safety design.
struct Seen {
    metadata: Metadata,
    /// The owner's SID.
    owner: String,
    /// The access list; None when there is none at all.
    list: Option<Vec<AclEntry>>,
}

impl Seen {
    /// What is at `path`. The open asks for no right that another program's sharing can refuse.
    fn at(path: &Path) -> io::Result<Seen> {
        let mut options = OpenOptions::new();
        options.access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES);
        let file = options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
        let (owner, list) = owner_and_list(file.as_raw_handle())?;
        if owner.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Windows returned no owner"));
        }
        Ok(Seen { metadata: file.metadata()?, owner, list })
    }

    /// Why lazymkv can't trust it, by its owner and then by its list, as the words that follow its path.
    fn fault(&self) -> Option<String> {
        if !owner_allowed(&self.owner) {
            return Some(format!("is owned by {}, neither Administrators nor SYSTEM", self.owner));
        }
        list_fault(self.list.as_deref())
    }
}

/// What it means that a file or folder is gone, or can't be read for a moment, after its name was read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gone {
    /// Nobody else should write there, so it is a reason to refuse the folder.
    IsRefused,
    /// The engine may be writing there (TS-R17).
    IsFine,
}

impl Gone {
    /// What `read` gives. None when it is gone and that is fine.
    fn read<T>(self, read: impl Fn() -> io::Result<T>) -> io::Result<Option<T>> {
        let mut looks = if self == Gone::IsFine { LOOKS } else { 1 };
        loop {
            looks -= 1;
            match read() {
                Ok(value) => return Ok(Some(value)),
                Err(error) if self == Gone::IsFine && error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(error) if looks == 0 => return Err(error),
                Err(_) => thread::sleep(LOOK_PAUSE),
            }
        }
    }
}

/// Makes `path` the engine's data folder (design part 3.5, MISS-ARCH-18; Rulings W6, T3-3-a to T3-3-c). An absent
/// folder is created owned by Administrators. A link, a junction, a file, or a folder that any account but
/// Administrators or SYSTEM owns or may change is refused. So is a folder holding, at any depth below it, an entry that
/// is a link or a junction or that such an account owns or may change, found without following links and named in the
/// refusal (review round 1 of pull request 3 (V3); the folder safety design). Every refusal comes before any change,
/// and nothing is repaired: a list set now does not show whether something was changed before (FS-3). Then the
/// protected access list `folder_sddl(reader_sid)` is set, and the entries below inherit it: the set replaces only
/// their inherited entries and leaves each entry's owner, its explicit entries and any protected list as they were.
/// `reader_sid` is the owner's account, the engine's own token user. Err is a sentence for standard error, with SIDs,
/// never account names. Def: T3-3. Use: T3-23.
pub fn protect_data_folder(path: &Path, reader_sid: &str) -> Result<(), String> {
    protect_folder(path, reader_sid, "the engine")
}

/// `protect_data_folder` for the small folder the desktop app has of its own, so that a refusal says that the app will
/// not use it (Ruling SH-E32). `reader_sid` is the app's own token user.
/// Def: the desktop app's shell, task 9. Use: the same.
pub fn protect_app_folder(path: &Path, reader_sid: &str) -> Result<(), String> {
    protect_folder(path, reader_sid, "the app")
}

/// Whether `protect_data_folder` would refuse the folder `path`, for the same reasons and in the same words. It changes
/// nothing and makes nothing: a folder that is not there is Ok. The engine may be writing in the folder meanwhile, so
/// what is gone between two looks is no reason to refuse (TS-R17).
/// Def: the installer's tasks, task 5. Use: `win::ThisPc`.
pub fn look_at_data_folder(path: &Path) -> Result<(), String> {
    look_at_folder(path, "the engine")
}

/// `look_at_data_folder` for the folder of the desktop app. Def: the installer's tasks, task 5. Use: the same, task 7.
pub fn look_at_app_folder(path: &Path) -> Result<(), String> {
    look_at_folder(path, "the app")
}

/// Holds the data folder `path` for a deletion in it, once it has passed every check of `look_at_data_folder`, here
/// also without anything that goes meanwhile. None when nothing is there. The checks go by the path, which can lead
/// nowhere else by then (`hold`).
/// Def: the installer's tasks, the final review (TS-E14). Use: `win::ThisPc`.
pub fn hold_data_folder(path: &Path) -> Result<Option<HeldFolder>, String> {
    hold_folder(path, "the engine")
}

/// `hold_data_folder` for the folder of the desktop app. Def: the installer's tasks, the final review. Use: the same.
pub fn hold_app_folder(path: &Path) -> Result<Option<HeldFolder>, String> {
    hold_folder(path, "the app")
}

/// Both of them. `whose` is as in `protect_folder`.
fn hold_folder(path: &Path, whose: &str) -> Result<Option<HeldFolder>, String> {
    let Some(held) = hold(path, whose)? else { return Ok(None) };
    let seen = Seen::at(path).map_err(|error| unreadable(path, error))?;
    check_folder(path, &seen, whose, Gone::IsRefused)?;
    Ok(Some(held))
}

/// Holds whatever folder is at `path`, and refuses a link, a junction or a file. None when nothing is there.
///
/// The open shares reading alone. So it fails when another program has the folder open with the right to delete it or
/// to add to it, and while it lasts no program can open it with one of them. A rename needs the right to delete. The
/// right to list is asked for since Windows notes no sharing for an open that can do less.
///
/// For the same reason it stays hidden when a program has the folder open for its attributes alone. That is enough to
/// make a junction of it, but only while it is empty (MS-FSA, FSCTL_SET_REPARSE_POINT). So a file is made in it that
/// stays as long as the folder is held. From then on `path` leads to this folder and nowhere else.
/// Def: the installer's tasks, the final review (TS-E14). Use: `hold_folder`, `fakes::FakePc`.
pub(crate) fn hold(path: &Path, whose: &str) -> Result<Option<HeldFolder>, String> {
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    let mut options = OpenOptions::new();
    options.access_mode(FILE_LIST_DIRECTORY).share_mode(FILE_SHARE_READ).custom_flags(flags);
    let folder = match options.open(path) {
        Ok(folder) => folder,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{} could not be opened: {error}", path.display())),
    };
    let is_real = || {
        let metadata = folder.metadata().map_err(|error| unreadable(path, error))?;
        refuse_link(path, &metadata, whose)
    };
    // Before a file is made in it, and once more when nobody can make a link of it any longer.
    is_real()?;
    let inside = file_in(&folder).map_err(|error| format!("{} could not be held: {error}", path.display()))?;
    is_real()?;
    Ok(Some(HeldFolder { _inside: Some(inside), _folder: folder }))
}

/// The file `HOLDS` in the open folder `folder`, made if it is not there. While it is open no other program can delete
/// or rename it, and Windows deletes it when it is closed, also at the end of this process. It is found by its one
/// name in the folder itself and not by a path, and a link of that name is itself opened. Until the file is there the
/// folder can still become a junction, and `OBJ_DONT_REPARSE` has Windows refuse to follow it. So this never reaches a
/// file elsewhere.
fn file_in(folder: &File) -> io::Result<File> {
    let mut name: Vec<u16> = HOLDS.encode_utf16().collect();
    let bytes = (name.len() * size_of::<u16>()) as u16;
    let object = UNICODE_STRING { Length: bytes, MaximumLength: bytes, Buffer: name.as_mut_ptr() };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: folder.as_raw_handle(),
        ObjectName: &object,
        Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let mut answer = IO_STATUS_BLOCK::default();
    let mut raw: HANDLE = null_mut();
    // SAFETY: `attributes`, the counted string it points at and that string's units outlive the call; `folder` is an
    // open handle; no size and no extended attributes are given. The call writes the new handle to `raw` and its status
    // to `answer`. The handle is not inherited.
    let status = unsafe {
        NtCreateFile(
            &mut raw,
            DELETE,
            &attributes,
            &mut answer,
            null(),
            FILE_ATTRIBUTE_NORMAL,
            0,
            FILE_OPEN_IF,
            FILE_NON_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT | FILE_DELETE_ON_CLOSE,
            null(),
            0,
        )
    };
    if status < 0 {
        // SAFETY: the call maps a status code to an error code and touches nothing else.
        return Err(io::Error::from_raw_os_error(unsafe { RtlNtStatusToDosError(status) } as i32));
    }
    Ok(File::from(owned(raw)?))
}

/// Both looks. `whose` is as in `protect_folder`.
fn look_at_folder(path: &Path, whose: &str) -> Result<(), String> {
    match Gone::IsFine.read(|| Seen::at(path)) {
        Ok(Some(seen)) => check_folder(path, &seen, whose, Gone::IsFine),
        Ok(None) => Ok(()),
        Err(error) => Err(unreadable(path, error)),
    }
}

/// Both of them. `whose` is the program that the folder is for, as the refusals name it.
fn protect_folder(path: &Path, reader_sid: &str, whose: &str) -> Result<(), String> {
    let seen = match Seen::at(path) {
        Ok(seen) => seen,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // Ruling T3-3-a. The path is read again whether it was made here or, error 183, by another process
            // meanwhile, and goes on as an existing folder: a volume that keeps no access lists ignores the creation's
            // descriptor without an error, so only the check and the list set below confirm the protection.
            if let Err(error) = create(path, reader_sid) {
                if error.raw_os_error() != Some(ERROR_ALREADY_EXISTS as i32) {
                    return Err(format!("{} could not be created: {error}", path.display()));
                }
            }
            Seen::at(path).map_err(|error| unreadable(path, error))?
        }
        Err(error) => return Err(unreadable(path, error)),
    };
    check_folder(path, &seen, whose, Gone::IsRefused)?;
    set_list(path, reader_sid).map_err(|error| format!("{}'s access list could not be set: {error}", path.display()))
}

/// The refusal of a data folder in which `path` cannot be read.
fn unreadable(path: &Path, error: io::Error) -> String {
    format!("{} could not be read: {error}", path.display())
}

/// Every reason to refuse the data folder `path`, at which `seen` was. It changes nothing. `gone` says what an entry
/// that is gone means. A folder is judged before what is in it is listed (FS-2): once it has passed, no program without
/// raised rights can newly open anything in it for a change.
fn check_folder(path: &Path, seen: &Seen, whose: &str, gone: Gone) -> Result<(), String> {
    // Ruling T3-3-b: SetNamedSecurityInfoW follows a link, so a link, a junction or a file is refused before any
    // change.
    refuse_link(path, &seen.metadata, whose)?;
    // Ruling T3-3-c: the owner is checked before the list is set, so a refused folder keeps its list.
    if let Some(fault) = seen.fault() {
        return Err(format!("{} {fault}; {whose} will not use it (design part 3.5)", path.display()));
    }
    // Rulings T3-3-b and T3-3-c, widened to every entry below (review round 1 of pull request 3 (V3)): the set would
    // follow a link below, and an entry another account owns could change its own list after the set, so either is
    // refused here, before any change.
    check_below(path, whose, gone)
}

/// The refusal of a data folder `path` that is none, by its `metadata`, read without following a link.
fn refuse_link(path: &Path, metadata: &Metadata, whose: &str) -> Result<(), String> {
    if is_real_folder(metadata) {
        return Ok(());
    }
    Err(format!(
        "{} is a link, a junction or a file, not a folder; {whose} will not use it (design part 3.5)",
        path.display()
    ))
}

/// Whether `metadata`, read without following a link, is a reparse point: a symbolic link, a junction or any other.
fn is_link(metadata: &Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// Whether `metadata`, read without following a link, is that of a real folder: not a link, a junction or a file
/// (Ruling T3-3-b). Use: T3-3, `win::container`.
pub(super) fn is_real_folder(metadata: &Metadata) -> bool {
    !is_link(metadata) && metadata.is_dir()
}

/// Refuses the data folder `folder` when any entry below it, at any depth, is a link or a junction, or is one that any
/// account but Administrators or SYSTEM owns or may change (design part 3.5; review round 1 of pull request 3 (V3); the
/// folder safety design). The walk reads each entry with `Seen::at`, so it never follows a link and never descends into
/// one. An entry or a folder that cannot be read refuses the folder too; one that is gone does so unless `gone` says
/// that this is fine. Err is a sentence for standard error naming the entry and `whose` folder it is, with SIDs only.
fn check_below(folder: &Path, whose: &str, gone: Gone) -> Result<(), String> {
    let mut folders = vec![folder.to_path_buf()];
    while let Some(listed) = folders.pop() {
        let names = || fs::read_dir(&listed)?.map(|entry| Ok(entry?.path())).collect::<io::Result<Vec<PathBuf>>>();
        for entry in gone.read(names).map_err(|error| unreadable(&listed, error))?.unwrap_or_default() {
            let seen = gone.read(|| Seen::at(&entry)).map_err(|error| unreadable(&entry, error))?;
            let Some(seen) = seen else { continue };
            let is_link = is_link(&seen.metadata).then(|| "is a link or a junction".to_string());
            if let Some(fault) = is_link.or_else(|| seen.fault()) {
                return Err(format!(
                    "{} {fault}; {whose} will not use the data folder {} (design part 3.5)",
                    entry.display(),
                    folder.display()
                ));
            }
            if seen.metadata.is_dir() {
                folders.push(entry);
            }
        }
    }
    Ok(())
}

/// The engine's default data folder (design part 3.1; Ruling W1, amended after the whole-branch review (F2)): the value
/// `ProgramData` under `HKEY_LOCAL_MACHINE`'s `PROFILE_LIST_KEY`, read as `registry_folder` reads it, joined with
/// `lazymkv`. No environment variable is read, since a non-elevated process of the user can set `ProgramData` and
/// `SystemDrive` for the elevated engine. None when `registry_folder` gives none. Def: T3-3. Use: T3-23.
pub fn program_data() -> Option<PathBuf> {
    registry_folder(PROFILE_LIST_KEY, "ProgramData").map(|folder| folder.join("lazymkv"))
}

/// The profile folder of the account whose SID is `sid`: the value `ProfileImagePath` under `HKEY_LOCAL_MACHINE`'s
/// `PROFILE_LIST_KEY\<sid>`, read as `registry_folder` reads it (design part 7.2), never `USERPROFILE`, which a
/// non-elevated process of the user can set for the elevated engine. None when `registry_folder` gives none.
/// Def: PR #14 review round 1 (V14). Use: T3-7.
pub(crate) fn profile_folder(sid: &str) -> Option<PathBuf> {
    registry_folder(&format!(r"{PROFILE_LIST_KEY}\{sid}"), "ProfileImagePath")
}

/// The folder the value `value` of the key `key` below `HKEY_LOCAL_MACHINE` names (design parts 3.1, 7.2; whole-branch
/// review F2): read as `REG_SZ` or `REG_EXPAND_SZ` with `RRF_NOEXPAND`, its leading `%SystemDrive%` replaced by the
/// drive of the Windows folder (`GetSystemWindowsDirectoryW`), and no environment variable read. None when the value
/// cannot be read, still holds a `%` after the replacement, or is not an absolute path.
/// Def: PR #14 review round 1 (V14), from F2's `program_data`. Use: T3-3, T3-7.
pub(crate) fn registry_folder(key: &str, value: &str) -> Option<PathBuf> {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let value = registry_text(HKEY_LOCAL_MACHINE, key, value, flags)?;
    let variable: Vec<u16> = SYSTEM_DRIVE.encode_utf16().collect();
    let units = match value.get(..variable.len()) {
        Some(head) if String::from_utf16_lossy(head).eq_ignore_ascii_case(SYSTEM_DRIVE) => {
            let mut units = system_drive()?;
            units.extend_from_slice(&value[variable.len()..]);
            units
        }
        _ => value,
    };
    if units.contains(&u16::from(b'%')) {
        return None;
    }
    let folder = PathBuf::from(OsString::from_wide(&units));
    // An empty value gives an empty path, which is not absolute either.
    folder.is_absolute().then_some(folder)
}

/// The drive of the Windows folder, such as `C:`, as UTF-16 units; None when the folder cannot be read or does not
/// start with a drive letter and a colon.
fn system_drive() -> Option<Vec<u16>> {
    let is_letter = |unit: u16| u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphabetic());
    match windows_folder()?[..] {
        [letter, colon, ..] if is_letter(letter) && colon == u16::from(b':') => Some(vec![letter, colon]),
        _ => None,
    }
}

/// Sets `SystemRoot` and `windir` of this process to the folder that Windows itself names (design part 3.5). Windows
/// builds a raised program's environment over HKCU's Environment, which a program without raised rights can write, and
/// Windows, COM and other programs look for parts of Windows below the folder these two name. Should Windows name
/// none, both are removed, since a foreign folder is worse than none. What this process starts afterwards inherits the
/// two (`security::child_environment`). A program with raised rights should call it first, before another thread or a
/// Windows call can read a foreign value. Use: `native::run_with`; the desktop app's shell, task 4; lazymkvctl.
pub fn set_windows_folder_variables() {
    let folder = windows_folder().map(|folder| OsString::from_wide(&folder));
    for name in WINDOWS_FOLDER {
        match &folder {
            Some(folder) => std::env::set_var(name, folder),
            None => std::env::remove_var(name),
        }
    }
}

/// The Windows folder, such as `C:\Windows`, as UTF-16 units, from Windows itself and not from the environment; None
/// when it cannot be read. Def: T3-3. Use: T3-3, `set_windows_folder_variables`; the desktop app's shell, tasks 4 and
/// 5.
pub(super) fn windows_folder() -> Option<Vec<u16>> {
    // SAFETY: with no buffer and a size of 0, the call writes nothing and returns the size it needs, NUL included.
    let needed = unsafe { GetSystemWindowsDirectoryW(null_mut(), 0) };
    if needed == 0 {
        return None;
    }
    let mut folder = vec![0u16; needed as usize];
    // SAFETY: `folder` holds the `needed` units passed, and the call writes at most that many to it.
    let length = unsafe { GetSystemWindowsDirectoryW(folder.as_mut_ptr(), needed) };
    // The length in a binding whose address is never taken, checked non-zero and below the buffer's size, which a
    // successful call returns, before it bounds the read.
    let length = length as usize;
    if length == 0 || length >= folder.len() {
        return None;
    }
    folder.truncate(length);
    Some(folder)
}

/// Creates the last component of `path` with a descriptor that makes it owned by Administrators and protected from its
/// first moment on a volume that keeps access lists (Ruling T3-3-a); a missing parent is not created (Ruling W15).
fn create(path: &Path, reader_sid: &str) -> io::Result<()> {
    let descriptor = Descriptor::from_sddl(&format!("O:BA{}", folder_sddl(reader_sid)))?;
    let attributes = descriptor.attributes();
    let name = wide(path);
    // SAFETY: `name` is NUL-terminated and outlives the call; the attributes point at `descriptor`, which outlives it
    // too.
    if unsafe { CreateDirectoryW(name.as_ptr(), &attributes) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Sets `folder_sddl(reader_sid)` on `path` as a protected list, which Windows propagates to everything below. The
/// propagation replaces only each entry's inherited entries and leaves its owner, its explicit entries and any
/// protected list as they were, so `check_below` must first have passed every entry below (review round 1 of pull
/// request 3 (V3)).
fn set_list(path: &Path, reader_sid: &str) -> io::Result<()> {
    let descriptor = Descriptor::from_sddl(&folder_sddl(reader_sid))?;
    let dacl = descriptor.dacl();
    // A null list would grant everyone full control. A descriptor from folder_sddl always holds one, so this guards
    // against a failed read of it rather than choosing a branch.
    assert!(!dacl.is_null(), "the descriptor of folder_sddl holds no access list");
    let name = wide(path);
    // SAFETY: `name` is NUL-terminated and outlives the call; `dacl` is the non-null list of `descriptor`, which
    // outlives the call; the owner, group and system list are not set, so their pointers are null.
    let status = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            dacl,
            null(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Instant;

    use lazymkv_core::data_folder::APP_FILES;
    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::Foundation::{LocalFree, ERROR_DIR_NOT_EMPTY};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSidToSidW, GetNamedSecurityInfoW, SetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        UNPROTECTED_DACL_SECURITY_INFORMATION,
    };
    use windows_sys::Win32::Storage::FileSystem::{FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_WRITE_ATTRIBUTES};
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
    use windows_sys::Win32::System::IO::DeviceIoControl;

    use super::*;
    use crate::security::{folder_sddl, AclEntry, ADMINISTRATORS_SID};
    use crate::testutil::reg_query;
    use crate::win::{own_token, read_descriptor, read_path, sid_string, wide, Descriptor, LocalMemory, ReadBack};

    /// Not lazymkv's own list, but one it accepts: Everyone may read and run.
    const EVERYONE_READS: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;WD)";
    /// SDDL's `WD`, Everyone.
    const EVERYONE: &str = "S-1-1-0";
    /// SDDL's `BU`, the Users group.
    const USERS: &str = "S-1-5-32-545";

    /// The entries `folder_sddl(sid)` holds, read with the reader the folder is read with.
    fn folder_entries(sid: &str) -> Vec<AclEntry> {
        read_descriptor(Descriptor::from_sddl(&folder_sddl(sid)).unwrap().as_ptr()).entries
    }

    /// The entries a file below gets from the folder's: the same rights, flagged only INHERITED_ACE (0x10).
    fn inherited(folder: &[AclEntry]) -> Vec<AclEntry> {
        folder.iter().map(|entry| AclEntry { flags: 0x10, ..entry.clone() }).collect()
    }

    /// Sets `path`'s owner to `sid`, as another process or an earlier run would have left it.
    fn set_owner(path: &Path, sid: &str) {
        let (sid_text, name) = (wide(sid), wide(path));
        let mut owner: PSID = std::ptr::null_mut();
        // SAFETY: the SID text is NUL-terminated; `owner` receives a SID that LocalFree frees below.
        assert_ne!(unsafe { ConvertStringSidToSidW(sid_text.as_ptr(), &mut owner) }, 0, "ConvertStringSidToSidW");
        // SAFETY: the name is NUL-terminated, `owner` is a valid SID, and no other part is passed.
        let code = unsafe {
            SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, owner,
                std::ptr::null_mut(), std::ptr::null(), std::ptr::null())
        };
        // SAFETY: `owner` came from ConvertStringSidToSidW and is freed once.
        unsafe { LocalFree(owner) };
        assert_eq!(code, 0, "SetNamedSecurityInfoW(owner): {}", std::io::Error::from_raw_os_error(code as i32));
    }

    /// Replaces `path`'s list with `sddl`'s, not protected, as an earlier tool might have left it.
    fn set_open_list(path: &Path, sddl: &str) {
        replace_list(path, sddl, UNPROTECTED_DACL_SECURITY_INFORMATION);
    }

    /// Replaces `path`'s list with `sddl`'s, protected from its parent's.
    fn set_own_list(path: &Path, sddl: &str) {
        replace_list(path, sddl, PROTECTED_DACL_SECURITY_INFORMATION);
    }

    /// Adds `entry` to the list of `path`, which goes on inheriting.
    fn add_entry(path: &Path, entry: &str) {
        replace_list(path, &format!("D:AI{entry}"), UNPROTECTED_DACL_SECURITY_INFORMATION);
    }

    /// Replaces `path`'s list with `sddl`'s. `protection` says whether it still inherits.
    fn replace_list(path: &Path, sddl: &str, protection: u32) {
        let (descriptor, name) = (Descriptor::from_sddl(sddl).unwrap(), wide(path));
        // SAFETY: the name is NUL-terminated and the list belongs to `descriptor`, which outlives the call.
        let code = unsafe {
            SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION | protection,
                std::ptr::null_mut(), std::ptr::null_mut(), descriptor.dacl(), std::ptr::null())
        };
        assert_eq!(code, 0, "SetNamedSecurityInfoW(list): {}", std::io::Error::from_raw_os_error(code as i32));
    }

    /// A junction at `link` to the folder `target`.
    fn junction(link: &Path, target: &Path) {
        let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(link).arg(target)
            .output().unwrap();
        assert!(made.status.success(), "mklink /J failed");
    }

    /// The names in the folder `path`, sorted.
    fn names(path: &Path) -> Vec<OsString> {
        let mut names: Vec<_> = fs::read_dir(path).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    }

    /// Opens the folder `path` for `access` and shares everything.
    fn open_for(path: &Path, access: u32) -> io::Result<File> {
        let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
        OpenOptions::new().access_mode(access).custom_flags(flags).open(path)
    }

    /// Makes a junction to `target` of the open folder `folder`.
    fn turn_into_junction(folder: &File, target: &Path) -> io::Result<()> {
        let target: Vec<u16> = format!(r"\??\{}", target.display()).encode_utf16().collect();
        let bytes = (target.len() * 2) as u16;
        // A REPARSE_DATA_BUFFER: the tag of a junction, the length of all after the 0, and for each of two names where
        // it begins and its length. The names follow, each with its NUL. The second one is only for show, and empty.
        let mut data = vec![0x0003, 0xA000, bytes + 12, 0, 0, bytes, bytes + 2, 0];
        data.extend(target);
        data.extend([0, 0]);
        let (size, mut written) = ((data.len() * 2) as u32, 0);
        // SAFETY: `folder` is an open handle, and `data` holds the `size` bytes that the call reads; no answer is asked
        // for, and the call writes its length, 0, to `written`.
        let made = unsafe {
            DeviceIoControl(folder.as_raw_handle(), FSCTL_SET_REPARSE_POINT, data.as_ptr().cast(), size,
                null_mut(), 0, &mut written, null_mut())
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[test]
    fn an_absent_folder_is_created_owned_by_administrators_with_the_protected_list() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-new");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own.user_sid).unwrap();
        let read = read_path(&path).unwrap();
        assert_eq!(read.owner, ADMINISTRATORS_SID);
        assert!(read.protected, "the folder still inherits from its parent");
        assert_eq!(read.entries, folder_entries(&own.user_sid));
    }

    #[test]
    fn an_existing_folder_owned_by_administrators_gets_the_list_again() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-again");
        let path = dir.0.join("data");
        fs::create_dir(&path).unwrap();
        set_owner(&path, ADMINISTRATORS_SID);
        set_own_list(&path, EVERYONE_READS);
        fs::write(path.join("settings.json"), "{}").unwrap();
        // An administrator's file, as the folder's: review round 1 of pull request 3 (V3) refuses any other owner.
        set_owner(&path.join("settings.json"), ADMINISTRATORS_SID);
        protect_data_folder(&path, &own.user_sid).unwrap();
        let read = read_path(&path).unwrap();
        assert_eq!(read.owner, ADMINISTRATORS_SID);
        assert!(read.protected);
        assert_eq!(read.entries, folder_entries(&own.user_sid));
        let file = read_path(&path.join("settings.json")).unwrap();
        assert_eq!(file.entries, inherited(&folder_entries(&own.user_sid)), "the new list reached the file below");
    }

    #[test]
    fn a_folder_owned_by_the_user_is_refused_by_sid() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-user");
        let path = dir.0.join("data");
        fs::create_dir(&path).unwrap();
        set_owner(&path, &own.user_sid);
        let before = read_path(&path).unwrap();
        assert_eq!(
            protect_data_folder(&path, &own.user_sid),
            Err(format!(
                "{} is owned by {}, neither Administrators nor SYSTEM; the engine will not use it (design part 3.5)",
                path.display(),
                own.user_sid
            ))
        );
        assert!(read_path(&path).unwrap() == before, "a refused folder keeps its owner and list");
    }

    /// The app's folder is protected as the engine's is, and each refusal names the program it is for.
    #[test]
    fn the_apps_folder_gets_the_same_list_and_is_refused_for_the_app() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-app");
        let path = dir.0.join("app");
        protect_app_folder(&path, &own.user_sid).unwrap();
        let read = read_path(&path).unwrap();
        assert_eq!((read.owner.as_str(), read.protected), (ADMINISTRATORS_SID, true));
        assert_eq!(read.entries, folder_entries(&own.user_sid));
        let kept = path.join("kept");
        fs::write(&kept, "").unwrap();
        for (refused, end) in [
            (&kept, format!("will not use the data folder {} (design part 3.5)", path.display())),
            (&path, "will not use it (design part 3.5)".to_string()),
        ] {
            set_owner(refused, &own.user_sid);
            let reason = format!(
                "{} is owned by {}, neither Administrators nor SYSTEM; the app {end}",
                refused.display(),
                own.user_sid
            );
            assert_eq!(protect_app_folder(&path, &own.user_sid), Err(reason));
        }
        let file = dir.0.join("file");
        fs::write(&file, "").unwrap();
        let reason = format!(
            "{} is a link, a junction or a file, not a folder; the app will not use it (design part 3.5)",
            file.display()
        );
        assert_eq!(protect_app_folder(&file, &own.user_sid), Err(reason));
    }

    #[test]
    fn a_file_created_below_inherits_the_list() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-below");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own.user_sid).unwrap();
        fs::write(path.join("engine.log"), "").unwrap();
        let file = read_path(&path.join("engine.log")).unwrap();
        assert!(!file.protected);
        assert_eq!(file.entries, inherited(&folder_entries(&own.user_sid)));
    }

    #[test]
    fn a_junction_or_a_file_in_place_of_the_folder_is_refused() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-link");
        let target = dir.0.join("target");
        fs::create_dir(&target).unwrap();
        set_owner(&target, ADMINISTRATORS_SID); // so only Ruling T3-3-b can refuse it
        let before = read_path(&target).unwrap();
        let link = dir.0.join("data");
        let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(&link).arg(&target)
            .output().unwrap();
        assert!(made.status.success(), "mklink /J failed");
        let refusal = |path: &Path| {
            format!("{} is a link, a junction or a file, not a folder; the engine will not use it (design part 3.5)",
                path.display())
        };
        assert_eq!(protect_data_folder(&link, &own.user_sid), Err(refusal(&link)));
        assert!(read_path(&target).unwrap() == before, "the junction's target kept its list");
        let file = dir.0.join("file");
        fs::write(&file, "").unwrap();
        assert_eq!(protect_data_folder(&file, &own.user_sid), Err(refusal(&file)));
    }

    /// The refusal of `entry`, below the data folder `folder`, owned by `owner` (review round 1 of pull request 3
    /// (V3)).
    fn owner_refusal(entry: &Path, owner: &str, folder: &Path) -> String {
        format!(
            "{} is owned by {owner}, neither Administrators nor SYSTEM; the engine will not use the data folder {} \
             (design part 3.5)",
            entry.display(),
            folder.display()
        )
    }

    /// Review round 1 of pull request 3 (V3): a settings.json the user owns keeps its owner's implicit right to change
    /// its list after the protected list propagates, so the folder is refused, naming the file, before any change.
    #[test]
    fn a_file_below_owned_by_another_account_is_refused_and_the_folder_keeps_its_list() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-below-owner");
        let path = dir.0.join("data");
        fs::create_dir(&path).unwrap();
        set_owner(&path, ADMINISTRATORS_SID);
        set_own_list(&path, EVERYONE_READS);
        let settings = path.join("settings.json");
        fs::write(&settings, "{}").unwrap();
        set_owner(&settings, &own.user_sid);
        let (folder_before, file_before) = (read_path(&path).unwrap(), read_path(&settings).unwrap());
        assert_eq!(protect_data_folder(&path, &own.user_sid), Err(owner_refusal(&settings, &own.user_sid, &path)));
        assert!(read_path(&path).unwrap() == folder_before, "a refused folder keeps its owner and list");
        assert!(read_path(&settings).unwrap() == file_before, "the refused file keeps its owner and list");
    }

    /// Review round 1 of pull request 3 (V3): the walk goes to any depth.
    #[test]
    fn an_entry_owned_by_another_account_deeper_down_is_refused() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-deep-owner");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own.user_sid).unwrap();
        let job = path.join("jobs").join("abc-1");
        fs::create_dir_all(&job).unwrap();
        for folder in [&path, &path.join("jobs"), &job] {
            set_owner(folder, ADMINISTRATORS_SID);
        }
        let state = job.join("state.json");
        fs::write(&state, "{}").unwrap();
        set_owner(&state, &own.user_sid);
        assert_eq!(protect_data_folder(&path, &own.user_sid), Err(owner_refusal(&state, &own.user_sid, &path)));
    }

    /// Review round 1 of pull request 3 (V3): a junction below the folder is refused before the list is set, so the
    /// propagation never reaches its target (Ruling T3-3-b, widened).
    #[test]
    fn a_junction_below_the_folder_is_refused_and_its_target_keeps_its_list() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-below-link");
        let (path, target) = (dir.0.join("data"), dir.0.join("target"));
        for folder in [&path, &target] {
            fs::create_dir(folder).unwrap();
            set_owner(folder, ADMINISTRATORS_SID);
        }
        set_own_list(&path, EVERYONE_READS);
        set_open_list(&target, "D:AI(A;OICI;FA;;;WD)"); // WD is Everyone
        let link = path.join("inner");
        let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(&link).arg(&target)
            .output().unwrap();
        assert!(made.status.success(), "mklink /J failed");
        let (folder_before, target_before) = (read_path(&path).unwrap(), read_path(&target).unwrap());
        assert_eq!(
            protect_data_folder(&path, &own.user_sid),
            Err(format!(
                "{} is a link or a junction; the engine will not use the data folder {} (design part 3.5)",
                link.display(),
                path.display()
            ))
        );
        assert!(read_path(&target).unwrap() == target_before, "the junction's target kept its list");
        assert!(read_path(&path).unwrap() == folder_before, "a refused folder keeps its owner and list");
    }

    /// Review round 1 of pull request 3 (V3): the canary that this elevated token's default owner is Administrators.
    /// The engine's own files below, written between two starts, must not refuse the second start. A failure naming an
    /// `S-1-5-21-` owner means the token's default owner is its user, which needs a ruling of its own, not a weaker
    /// walk.
    #[test]
    fn a_restart_accepts_the_entries_its_own_token_wrote_below() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-restart");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own.user_sid).unwrap();
        fs::write(path.join("engine.log"), "").unwrap();
        let job = path.join("jobs").join("abc-1");
        fs::create_dir_all(&job).unwrap();
        fs::write(job.join("state.json"), "{}").unwrap();
        assert_eq!(protect_data_folder(&path, &own.user_sid), Ok(()));
    }

    #[test]
    fn a_missing_parent_is_not_created() {
        let own = own_token().unwrap();
        let dir = Scratch::new("folder-parent");
        let path = dir.0.join("absent").join("data");
        let error = protect_data_folder(&path, &own.user_sid).unwrap_err();
        assert!(error.starts_with(&format!("{} could not be created: ", path.display())), "{error}");
        assert!(!dir.0.join("absent").exists());
    }

    /// One path for each reason to refuse a folder, in `dir`, each with the words its refusal begins with. But for the
    /// one thing that is wrong, each is as the engine leaves it.
    fn refused(dir: &Path, own: &str) -> Vec<(PathBuf, String)> {
        let folder = |name: &str| {
            let path = dir.join(name);
            protect_data_folder(&path, own).unwrap();
            path
        };
        let with_file = |name: &str| {
            let path = folder(name);
            fs::write(path.join("settings.json"), "{}").unwrap();
            path
        };
        let at = |path: &Path, fault: &str| format!("{} {fault}; ", path.display());
        let their_own = format!("is owned by {own}, neither Administrators nor SYSTEM");
        let changed_by = |sid: &str| format!("can be changed by {sid}, which is neither Administrators nor SYSTEM");
        let (no_list, no_verdict) =
            ("has no access list, so every program can change it", "has an access list that can't be judged");
        let mut all = Vec::new();
        let mut refuse = |path: PathBuf, begins: String| all.push((path, begins));

        let target = folder("target");
        let link = dir.join("link");
        junction(&link, &target);
        let no_folder = "is a link, a junction or a file, not a folder";
        refuse(link.clone(), at(&link, no_folder));
        let file = dir.join("file");
        fs::write(&file, "").unwrap();
        refuse(file.clone(), at(&file, no_folder));
        let link_below = folder("link-below");
        junction(&link_below.join("inner"), &target);
        refuse(link_below.clone(), at(&link_below.join("inner"), "is a link or a junction"));
        // It leads nowhere.
        let gone_below = folder("gone-below");
        let nothing = folder("nothing");
        junction(&gone_below.join("inner"), &nothing);
        fs::remove_dir(&nothing).unwrap();
        refuse(gone_below.clone(), at(&gone_below.join("inner"), "is a link or a junction"));

        // The owner is named also where the list is wrong too.
        let users = folder("users");
        set_own_list(&users, "D:P(A;OICI;FA;;;WD)");
        set_owner(&users, own);
        refuse(users.clone(), at(&users, &their_own));
        let users_below = with_file("users-below");
        set_owner(&users_below.join("settings.json"), own);
        refuse(users_below.clone(), at(&users_below.join("settings.json"), &their_own));

        let open = folder("open");
        set_own_list(&open, "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;;FA;;;WD)");
        refuse(open.clone(), at(&open, &changed_by(EVERYONE)));
        let open_below = with_file("open-below");
        add_entry(&open_below.join("settings.json"), "(A;;FA;;;BU)");
        refuse(open_below.clone(), at(&open_below.join("settings.json"), &changed_by(USERS)));
        let no_list_there = folder("no-list");
        set_own_list(&no_list_there, "D:NO_ACCESS_CONTROL");
        refuse(no_list_there.clone(), at(&no_list_there, no_list));
        let no_list_below = with_file("no-list-below");
        set_own_list(&no_list_below.join("settings.json"), "D:NO_ACCESS_CONTROL");
        refuse(no_list_below.clone(), at(&no_list_below.join("settings.json"), no_list));
        // An entry with a condition.
        let unknown = folder("unknown");
        set_own_list(&unknown, r#"D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(XA;;FR;;;WD;(@User.Title=="x"))"#);
        refuse(unknown.clone(), at(&unknown, no_verdict));
        all
    }

    /// The look refuses each folder in the words in which `protect_data_folder` does, which is compared here.
    #[test]
    fn the_look_refuses_what_the_engine_refuses() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-look");
        for (path, begins) in refused(&dir.0, &own) {
            for (look, protect) in [
                (look_at_data_folder(&path), protect_data_folder(&path, &own)),
                (look_at_app_folder(&path), protect_app_folder(&path, &own)),
            ] {
                let reason = look.clone().unwrap_err();
                assert!(reason.starts_with(&begins), "{reason}\nnot: {begins}");
                assert_eq!(look, protect);
            }
        }
    }

    /// Every account but the two, and every right but those to read and to run (the folder safety design, part 2).
    #[test]
    fn a_folder_that_others_can_change_is_refused_and_keeps_its_list() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-open");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own).unwrap();
        let safe = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)";
        // To do all; to add a file; to change the attributes; to delete the folder; to change its list. The last two
        // are only for what is made in it.
        for (entry, sid) in [
            (format!("(A;OICI;FA;;;{own})"), own.as_str()),
            ("(A;;0x2;;;WD)".to_string(), EVERYONE),
            ("(A;;0x100;;;BU)".to_string(), USERS),
            ("(A;;SD;;;BU)".to_string(), USERS),
            ("(A;;WD;;;BU)".to_string(), USERS),
            ("(A;OICIIO;GA;;;CO)".to_string(), "S-1-3-0"),
            ("(A;OICIIO;GW;;;BU)".to_string(), USERS),
        ] {
            set_own_list(&path, &format!("{safe}{entry}"));
            let before = read_path(&path).unwrap();
            let reason = |whose: &str| {
                Err(format!(
                    "{} can be changed by {sid}, which is neither Administrators nor SYSTEM; {whose} will not use it \
                     (design part 3.5)",
                    path.display()
                ))
            };
            assert_eq!(protect_data_folder(&path, &own), reason("the engine"), "{entry}");
            assert_eq!(protect_app_folder(&path, &own), reason("the app"), "{entry}");
            assert_eq!(hold_data_folder(&path).map(drop), reason("the engine"), "{entry}");
            assert!(read_path(&path).unwrap() == before, "{entry}: a refused folder keeps its owner and list");
        }
        for harmless in ["(A;OICI;FRFX;;;WD)", "(A;OICIIO;GRGX;;;CO)", "(D;;FA;;;BG)"] {
            set_own_list(&path, &format!("{safe}{harmless}"));
            assert_eq!(look_at_data_folder(&path), Ok(()), "{harmless}");
            assert!(hold_data_folder(&path).unwrap().is_some(), "{harmless}");
            assert_eq!(protect_data_folder(&path, &own), Ok(()), "{harmless}");
        }
    }

    #[test]
    fn an_entry_that_others_can_change_is_refused_at_any_depth() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-open-below");
        for (n, below) in ["settings.json", "jobs", "jobs/abc-1/state.json"].iter().enumerate() {
            let path = dir.0.join(format!("data-{n}"));
            protect_data_folder(&path, &own).unwrap();
            let job = path.join("jobs").join("abc-1");
            fs::create_dir_all(&job).unwrap();
            for file in [path.join("settings.json"), job.join("state.json")] {
                fs::write(file, "{}").unwrap();
            }
            let entry = below.split('/').fold(path.clone(), |path, name| path.join(name));
            add_entry(&entry, "(A;;0x2;;;BU)");
            let lists = || -> Vec<ReadBack> {
                [&path, &path.join("settings.json"), &path.join("jobs"), &job, &job.join("state.json")]
                    .map(|path| read_path(path).unwrap())
                    .into()
            };
            let before = lists();
            let reason = format!(
                "{} can be changed by {USERS}, which is neither Administrators nor SYSTEM; the engine will not use \
                 the data folder {} (design part 3.5)",
                entry.display(),
                path.display()
            );
            assert_eq!(protect_data_folder(&path, &own), Err(reason));
            assert!(lists() == before, "{below}: every entry keeps its owner and list");
        }
    }

    /// What the desktop app writes in its folder must not refuse the folder to it at its next start.
    #[test]
    fn an_app_folder_with_the_apps_files_passes_again() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-app-again");
        let path = dir.0.join("app");
        protect_app_folder(&path, &own).unwrap();
        for file in APP_FILES {
            fs::write(path.join(file), "").unwrap();
        }
        assert_eq!(look_at_app_folder(&path), Ok(()));
        assert_eq!(protect_app_folder(&path, &own), Ok(()));
    }

    /// No limit, since runners differ: the notes have the numbers (the folder safety design, part 6). Beside it stand
    /// the two calls that each entry took before the access list was read, a look at it and one for its owner.
    #[test]
    fn the_look_is_timed_over_5000_files() {
        fn owner_by_path(path: &Path) -> String {
            let name = wide(path);
            let (mut owner, mut descriptor): (PSID, PSECURITY_DESCRIPTOR) = (null_mut(), null_mut());
            // SAFETY: `name` is NUL-terminated and outlives the call, which writes the owner; it points into the
            // descriptor that the call allocates with LocalAlloc and `_descriptor` frees.
            let status = unsafe {
                GetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, &mut owner,
                    null_mut(), null_mut(), null_mut(), &mut descriptor)
            };
            assert_eq!(status, ERROR_SUCCESS);
            let _descriptor = LocalMemory(descriptor);
            sid_string(owner).unwrap()
        }
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-timed");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own).unwrap();
        for n in 0..50 {
            let job = path.join(format!("job-{n}"));
            fs::create_dir(&job).unwrap();
            for n in 0..100 {
                fs::write(job.join(format!("{n}.json")), "{}").unwrap();
            }
        }
        let before = || {
            let mut folders = vec![path.clone()];
            while let Some(listed) = folders.pop() {
                for entry in fs::read_dir(&listed).unwrap() {
                    let entry = entry.unwrap().path();
                    let metadata = fs::symlink_metadata(&entry).unwrap();
                    assert!(owner_allowed(&owner_by_path(&entry)));
                    if metadata.is_dir() {
                        folders.push(entry);
                    }
                }
            }
        };
        let (mut least_before, mut least_now) = (Duration::MAX, Duration::MAX);
        // In turn, and the least of three each, so that one slow moment of the PC counts for neither.
        for _ in 0..3 {
            let begun = Instant::now();
            before();
            least_before = least_before.min(begun.elapsed());
            let begun = Instant::now();
            assert_eq!(look_at_data_folder(&path), Ok(()));
            least_now = least_now.min(begun.elapsed());
        }
        let line = format!(
            "the look at 5,000 files: {} ms; the calls before the access list was read: {} ms\n",
            least_now.as_millis(),
            least_before.as_millis()
        );
        io::Write::write_all(&mut io::stderr(), line.as_bytes()).unwrap(); // past the test harness's own capture
    }

    #[test]
    fn the_look_makes_and_changes_nothing() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-look-only");
        let path = dir.0.join("data");
        assert_eq!(look_at_data_folder(&path), Ok(()));
        assert_eq!(look_at_data_folder(&path.join("below")), Ok(()));
        assert!(!path.exists(), "the look made the folder");
        fs::create_dir(&path).unwrap();
        set_owner(&path, ADMINISTRATORS_SID);
        set_own_list(&path, EVERYONE_READS);
        let before = read_path(&path).unwrap();
        assert_eq!(look_at_data_folder(&path), Ok(()));
        assert!(read_path(&path).unwrap() == before, "the look changed the folder's owner or list");
        assert_eq!(protect_data_folder(&path, &own), Ok(()));
        assert_eq!(look_at_data_folder(&path), Ok(()));
    }

    /// TS-R17: files and folders come and go in the folder as in that of a working engine.
    #[test]
    fn the_look_passes_while_the_engine_writes() {
        /// Windows may refuse a step for a moment, while the look still has something open that was deleted.
        fn surely(step: impl Fn() -> io::Result<()>) {
            let begun = Instant::now();
            while let Err(error) = step() {
                assert!(begun.elapsed() < Duration::from_secs(20), "{error}");
            }
        }
        /// A removal that Windows refused at first may have gone through before the next one.
        fn gone(removed: io::Result<()>) -> io::Result<()> {
            removed.or_else(|error| if error.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(error) })
        }
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-look-busy");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own).unwrap();
        let (done, rounds) = (AtomicBool::new(false), AtomicUsize::new(0));
        let mut looks = Vec::new();
        thread::scope(|scope| {
            let writer = scope.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    for n in 0..20 {
                        let work = path.join(format!("job-{n}")).join("work");
                        surely(|| fs::create_dir_all(&work));
                        surely(|| fs::write(work.join("state.json"), "{}"));
                        surely(|| fs::write(path.join(format!("file-{n}")), "x"));
                    }
                    for n in 0..20 {
                        surely(|| gone(fs::remove_dir_all(path.join(format!("job-{n}")))));
                        surely(|| gone(fs::remove_file(path.join(format!("file-{n}")))));
                    }
                    rounds.fetch_add(1, Ordering::SeqCst);
                }
            });
            while !writer.is_finished() && (looks.len() < 100 || rounds.load(Ordering::SeqCst) < 3) {
                looks.push(look_at_data_folder(&path));
            }
            done.store(true, Ordering::SeqCst);
        });
        assert_eq!(looks.iter().find(|look| look.is_err()), None);
    }

    /// No access right is in the way here, since this process has them all.
    #[test]
    fn a_held_folder_stays_where_it_is_until_it_is_let_go() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-held");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own).unwrap();
        let job = path.join("jobs").join("a");
        fs::create_dir_all(&job).unwrap();
        for file in [path.join("settings.json"), job.join("state.json")] {
            fs::write(file, "{}").unwrap();
        }
        let held = hold_data_folder(&path).unwrap().expect("the folder is there");
        for (what, done) in [
            ("a rename", fs::rename(&path, dir.0.join("away"))),
            ("a removal", fs::remove_dir(&path)),
            ("an open to delete it", open_for(&path, DELETE).map(drop)),
            ("an open to add a file", open_for(&path, FILE_ADD_FILE).map(drop)),
            ("a removal of the file in it", fs::remove_file(path.join(HOLDS))),
        ] {
            // Access denied, or a sharing violation.
            let code = done.err().and_then(|error| error.raw_os_error());
            assert!(matches!(code, Some(5 | 32)), "{what}: {code:?}");
        }
        // All that a removal does in it goes on.
        assert_eq!(look_at_data_folder(&path), Ok(()));
        assert!(fs::canonicalize(&path).is_ok());
        assert_eq!(fs::read_to_string(path.join("settings.json")).unwrap(), "{}");
        fs::remove_dir_all(path.join("jobs")).unwrap();
        fs::remove_file(path.join("settings.json")).unwrap();
        assert_eq!(names(&path), [HOLDS]);
        drop(held);
        assert_eq!(names(&path), [""; 0]);
        fs::remove_dir(&path).unwrap();
        assert!(is_gone(&path));
    }

    /// Whether nothing is at `path`, not even a link.
    fn is_gone(path: &Path) -> bool {
        fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    }

    #[test]
    fn nothing_is_held_where_nothing_is() {
        let dir = Scratch::new("folder-held-none");
        for path in [dir.0.join("data"), dir.0.join("absent").join("data")] {
            assert!(hold_data_folder(&path).unwrap().is_none());
            assert!(hold_app_folder(&path).unwrap().is_none());
            assert!(is_gone(&path));
        }
    }

    /// A power cut can leave the file that holds the folder.
    #[test]
    fn a_folder_with_the_file_of_an_earlier_time_is_held() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-held-again");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own).unwrap();
        fs::write(path.join(HOLDS), "").unwrap();
        drop(hold_data_folder(&path).unwrap().expect("the folder is there"));
        assert_eq!(names(&path), [""; 0]);
    }

    /// In the words of the look.
    #[test]
    fn what_the_look_refuses_is_not_held() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-held-look");
        for (path, _) in refused(&dir.0, &own) {
            for (held, look) in [
                (hold_data_folder(&path), look_at_data_folder(&path)),
                (hold_app_folder(&path), look_at_app_folder(&path)),
            ] {
                assert!(look.is_err(), "{}", path.display());
                assert_eq!(held.map(drop), look);
            }
        }
        let left = |name: &str| names(&dir.0.join(name));
        for empty in ["target", "users", "open", "no-list", "unknown"] {
            assert_eq!(left(empty), [""; 0], "a refusal left something in {empty}");
        }
        for (name, inside) in [("link-below", "inner"), ("users-below", "settings.json")] {
            assert_eq!(left(name), [inside], "{name}");
        }
    }

    /// It can have opened the folder while it still had the right.
    #[test]
    fn a_folder_that_a_program_has_open_to_change_it_is_not_held() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-held-open");
        let path = dir.0.join("data");
        protect_data_folder(&path, &own).unwrap();
        for access in [DELETE, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY] {
            let theirs = open_for(&path, access).unwrap();
            let reason = hold_data_folder(&path).unwrap_err();
            assert!(reason.starts_with(&format!("{} could not be opened: ", path.display())), "{access}: {reason}");
            drop(theirs);
            assert!(hold_data_folder(&path).unwrap().is_some(), "{access}");
        }
    }

    /// TS-E14: Windows' sharing does not show that a program has the folder open for its attributes alone, and it can
    /// have taken its own rights away since, so that every check passes.
    #[test]
    fn no_junction_can_be_made_of_a_held_folder() {
        let own = own_token().unwrap().user_sid;
        let dir = Scratch::new("folder-held-attributes");
        let (path, target) = (dir.0.join("data"), dir.0.join("target"));
        fs::create_dir(&target).unwrap();
        fs::write(target.join("settings.json"), "theirs").unwrap();
        protect_data_folder(&path, &own).unwrap();
        let theirs = open_for(&path, FILE_WRITE_ATTRIBUTES).unwrap();
        let held = hold_data_folder(&path).unwrap().expect("the folder is there");
        let refused = turn_into_junction(&theirs, &target).unwrap_err();
        assert_eq!(refused.raw_os_error(), Some(ERROR_DIR_NOT_EMPTY as i32), "{refused}");
        assert!(is_gone(&path.join("settings.json")));
        drop(held);
        // Nothing else was in its way.
        turn_into_junction(&theirs, &target).unwrap();
        assert!(path.join("settings.json").exists(), "it leads elsewhere");
        let link = format!("{} is a link, a junction or a file, not a folder; ", path.display());
        let reason = hold_data_folder(&path).unwrap_err();
        assert!(reason.starts_with(&link), "{reason}");
        // What `setup undo` does last takes the junction away and nothing of what it leads to.
        drop(theirs);
        fs::remove_dir(&path).unwrap();
        assert!(is_gone(&path));
        assert_eq!(fs::read_to_string(target.join("settings.json")).unwrap(), "theirs");
    }

    /// The moment before that file is there: the folder that is open has just become a junction. The file would be made
    /// and deleted where it leads, or one of its name deleted there.
    #[test]
    fn the_file_that_holds_is_never_made_behind_a_junction() {
        let dir = Scratch::new("folder-held-behind");
        let (path, target) = (dir.0.join("data"), dir.0.join("target"));
        for there in [false, true] {
            fs::create_dir(&target).unwrap();
            fs::create_dir(&path).unwrap();
            if there {
                fs::write(target.join(HOLDS), "theirs").unwrap();
            }
            let folder = open_for(&path, FILE_LIST_DIRECTORY).unwrap();
            let theirs = open_for(&path, FILE_WRITE_ATTRIBUTES).unwrap();
            turn_into_junction(&theirs, &target).unwrap();
            // Closed at once if it was made, as `hold` does when its second look finds the junction.
            assert!(file_in(&folder).map(drop).is_err(), "{there}");
            assert_eq!(names(&target), if there { vec![OsString::from(HOLDS)] } else { Vec::new() });
            drop((folder, theirs));
            fs::remove_dir(&path).unwrap();
            fs::remove_dir_all(&target).unwrap();
        }
    }

    /// Whole-branch review F2: the folder is the HKLM value, read here by `reg query` in a child process, with its
    /// `%SystemDrive%` replaced by the system drive, joined with `lazymkv`. The test's own `SystemDrive` stands in for
    /// the drive, since nothing here sets it.
    #[test]
    fn program_data_is_derived_from_the_registry() {
        let key = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
        let value = reg_query(key, "ProgramData").expect("the registry names ProgramData");
        let drive = std::env::var("SystemDrive").expect("Windows sets SystemDrive");
        let expected = PathBuf::from(value.replacen("%SystemDrive%", &drive, 1)).join("lazymkv");
        assert!(expected.is_absolute(), "{}", expected.display());
        assert_eq!(program_data(), Some(expected));
    }
}
