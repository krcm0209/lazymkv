//! Files and folders by handle. The three folders a run is given are opened by their spelled path, once
//! (`open_folder`), and the user's own folder, for the user's lock, as Windows names it
//! (`open_users_folder`); everything inside a tree is opened by its one name relative to its parent's open handle
//! (`open_child`, `make_folder`), never following a link, and a folder is listed through its own handle (`list`). No
//! path is ever built to open something inside a tree (MR2-R9).

use std::mem::{offset_of, size_of};
use std::ptr::{null, null_mut};

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    NtCreateFile, FILE_CREATE, FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_FOR_BACKUP_INTENT,
    FILE_OPEN_IF, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT,
};
use windows_sys::Win32::Foundation::{
    RtlNtStatusToDosError, ERROR_ALREADY_EXISTS, ERROR_BAD_PATHNAME, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER,
    ERROR_INVALID_DATA, ERROR_INVALID_NAME, ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION,
    GENERIC_READ, HANDLE, NTSTATUS, OBJ_CASE_INSENSITIVE, STATUS_DELETE_PENDING, STATUS_OBJECT_NAME_COLLISION,
    STATUS_UNSUCCESSFUL, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FileDispositionInfo, FileFullDirectoryInfo, FileFullDirectoryRestartInfo, FileIdInfo,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetFinalPathNameByHandleW, SetFileInformationByHandle,
    BY_HANDLE_FILE_INFORMATION, DELETE, FILE_APPEND_DATA, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_FULL_DIR_INFO, FILE_ID_INFO, FILE_LIST_DIRECTORY, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_READ_DATA,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, READ_CONTROL, SYNCHRONIZE, VOLUME_NAME_DOS,
    WRITE_DAC, WRITE_OWNER,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

use super::{failed, last_error, wide, Handle};
use crate::line::{Failure, Reason, Stop};

/// Every open shares reading, writing and deleting, as the trial's did: the launcher never locks a user's files, and
/// a folder it holds can still be renamed (the walk follows the handle, not the name).
pub(crate) const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
/// The access a walk's starting folder is opened with: its list read and written, its owner written.
pub(crate) const ROOT_ACCESS: u32 = READ_CONTROL | WRITE_DAC | WRITE_OWNER | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
/// The longest final path read back (the trial's PMAX), in UTF-16 units with the NUL.
const PATH_UNITS: usize = 32768;
/// The bytes one listing call may fill. Test builds use a small buffer, so that a folder of a few dozen names takes
/// many calls; it still holds one record of the longest name (68 bytes and 255 units).
#[cfg(not(test))]
const LIST_BYTES: usize = 64 * 1024;
#[cfg(test)]
const LIST_BYTES: usize = 1024;

/// What an opened object is, read from its own handle: a reparse point of any kind (a junction, a symbolic link, a
/// mount point) is a `Link`, whatever else its attributes say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Folder,
    File,
    Link,
}

/// What an opened object is and how many names (hard links) it has, both read from its handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Info {
    pub(crate) kind: Kind,
    pub(crate) names: u32,
}

/// A child opened by its one name relative to its parent's handle, never followed.
#[derive(Debug)]
pub(crate) struct Child {
    pub(crate) handle: Handle,
    pub(crate) kind: Kind,
    pub(crate) names: u32,
}

/// What a child is opened for. Every choice reads attributes and synchronizes (the handle's calls are synchronous).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    /// To read what it is, and to list it or open children relative to it.
    Look,
    /// To read its access list only (the profile's read-back).
    Read,
    /// To read and write its access list (the walks).
    Change,
    /// To start a walk at it: its list read and written and its owner written (`ROOT_ACCESS`; Task 5's descent).
    Root,
}

impl Want {
    fn access(self) -> u32 {
        match self {
            Want::Look => FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            Want::Read => READ_CONTROL | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            Want::Change => READ_CONTROL | WRITE_DAC | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            Want::Root => ROOT_ACCESS,
        }
    }
}

/// One name a folder's listing holds (never `.` or `..`), with the attributes and the size the listing gives. The
/// listing is a look at one moment: what the name is when it is opened is read again from its handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) name: Vec<u16>,
    pub(crate) attributes: u32,
    /// The unnamed stream's size in bytes (0 for a folder).
    pub(crate) size: u64,
}

impl Entry {
    pub(crate) fn is_link(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    pub(crate) fn is_folder(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
    }
}

/// The errors by which an open says the name is not there (the trial's `missing_error`).
fn missing(error: u32) -> bool {
    matches!(error, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_INVALID_NAME | ERROR_BAD_PATHNAME)
}

/// Whether a failed open of a listed child means the child is gone since it was listed (the trial's walk takes that
/// as done for that child).
pub(crate) fn is_gone(f: Failure) -> bool {
    matches!(f.error, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
}

/// Opens the folder `spelled` (an absolute `X:\...` path that passed the spelling rules) without following a link,
/// with `access` and the right to read its attributes. Refused: `missing` when it is not there, `link` when it is a
/// reparse point, `notfolder` when it is a file, `spelling` when Windows' final name for it is not `spelled`
/// character for character (another letter case, a short name, a link in a part above it). Any other failure is a
/// setup failure.
pub(crate) fn open_folder(spelled: &str, access: u32) -> Result<Handle, Stop> {
    let path = wide(&format!(r"\\?\{spelled}"));
    // SAFETY: `path` is NUL-terminated and outlives the call; a null security-attributes pointer makes the handle
    // not inheritable; no template is given.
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
    let Some(h) = (unsafe { Handle::adopt(raw) }) else {
        if missing(error) {
            return Err(Stop::Refused(Reason::Missing));
        }
        return Err(Stop::Setup(Failure { call: "CreateFileW", error }));
    };
    match info(&h).map_err(Stop::Setup)?.kind {
        Kind::Link => return Err(Stop::Refused(Reason::Link)),
        Kind::File => return Err(Stop::Refused(Reason::NotFolder)),
        Kind::Folder => {}
    }
    if final_path(&h).map_err(Stop::Setup)? != spelled {
        return Err(Stop::Refused(Reason::Spelling));
    }
    Ok(h)
}

/// Opens the user's local application data folder `path`, as the system named it, for the user's lock: a link at its
/// own name is followed, and its spelling is not compared with Windows' final name (MR2-E76). The arguments' rules
/// (`open_folder`) do not apply: the path comes from Windows, the folder is the user's own, and the contained program
/// can change nothing about it. Only a path on a drive opens, since `\\?\` is put before it: a folder on a share fails
/// closed (`CreateFileW`). Anything but a folder is `user_lock_folder`.
pub(crate) fn open_users_folder(path: &str) -> Result<Handle, Failure> {
    let path = wide(&format!(r"\\?\{path}"));
    // SAFETY: `path` is NUL-terminated and outlives the call; a null security-attributes pointer makes the handle not
    // inheritable; no template is given.
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            FILE_READ_ATTRIBUTES | SYNCHRONIZE,
            SHARE_ALL,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            null_mut(),
        )
    };
    let error = last_error();
    // SAFETY: `raw` is what CreateFileW just returned: INVALID_HANDLE_VALUE or a new handle nothing else owns.
    let h = unsafe { Handle::adopt(raw) }.ok_or(Failure { call: "CreateFileW", error })?;
    if info(&h)?.kind != Kind::Folder {
        return Err(Failure { call: "user_lock_folder", error: ERROR_BAD_PATHNAME });
    }
    Ok(h)
}

/// What the object `h` is and how many names it has (`GetFileInformationByHandle`; the handle needs the right to read
/// attributes).
pub(crate) fn info(h: &Handle) -> Result<Info, Failure> {
    let mut fi = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `h` is an open handle; `fi` is a properly sized and aligned structure the call fills.
    if unsafe { GetFileInformationByHandle(h.raw(), &mut fi) } == 0 {
        return Err(failed("GetFileInformationByHandle"));
    }
    let kind = if fi.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        Kind::Link
    } else if fi.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        Kind::Folder
    } else {
        Kind::File
    };
    Ok(Info { kind, names: fi.nNumberOfLinks })
}

/// Windows' final name of the object `h`, in the DOS form without its `\\?\` (the trial's `final_path`). A name on a
/// network share (`\\?\UNC\`) or in any form but `\\?\X:\...` is `final_path_form`.
pub(crate) fn final_path(h: &Handle) -> Result<String, Failure> {
    let mut buf = vec![0u16; PATH_UNITS];
    // SAFETY: `h` is an open handle; `buf` holds PATH_UNITS units, the count passed, and the call writes at most that
    // many.
    let n = unsafe {
        GetFinalPathNameByHandleW(h.raw(), buf.as_mut_ptr(), PATH_UNITS as u32, FILE_NAME_NORMALIZED | VOLUME_NAME_DOS)
    } as usize;
    if n == 0 {
        return Err(failed("GetFinalPathNameByHandleW"));
    }
    if n >= PATH_UNITS {
        return Err(Failure { call: "GetFinalPathNameByHandleW", error: ERROR_INSUFFICIENT_BUFFER });
    }
    let form = Failure { call: "final_path_form", error: ERROR_BAD_PATHNAME };
    let text = String::from_utf16(&buf[..n]).map_err(|_| form)?;
    if text.starts_with(r"\\?\UNC\") {
        return Err(form);
    }
    let dos = text.strip_prefix(r"\\?\").ok_or(form)?;
    let b = dos.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return Err(form);
    }
    Ok(dos.to_string())
}

/// Whether `name` is one name, and nothing that could reach outside its parent: not empty, not `.` or `..`, no
/// separator (`\` or `/`), no colon (a stream or a drive), no NUL, and short enough for a counted string.
fn one_name(name: &[u16]) -> bool {
    const DOT: u16 = b'.' as u16;
    !name.is_empty()
        && name.len() <= usize::from(u16::MAX / 2)
        && name != [DOT]
        && name != [DOT, DOT]
        && !name.iter().any(|&u| u == 0 || u == u16::from(b'\\') || u == u16::from(b'/') || u == u16::from(b':'))
}

/// `NtCreateFile` relative to `root` by `name` (one name, or none to open `root`'s own object again), never
/// following a reparse point, case-insensitively, shared with everyone, synchronous. The NTSTATUS on a failure.
fn nt_open(
    root: HANDLE,
    name: &[u16],
    access: u32,
    attributes: u32,
    disposition: u32,
    options: u32,
) -> Result<Handle, NTSTATUS> {
    nt_open_shared(root, name, access, attributes, disposition, options, SHARE_ALL)
}

/// As `nt_open`, shared only as `share` says.
fn nt_open_shared(
    root: HANDLE,
    name: &[u16],
    access: u32,
    attributes: u32,
    disposition: u32,
    options: u32,
    share: u32,
) -> Result<Handle, NTSTATUS> {
    // An empty name still points at a valid unit, so the counted string is never a null buffer.
    let empty = [0u16; 1];
    let units: &[u16] = if name.is_empty() { &empty } else { name };
    let bytes = (name.len() * 2) as u16;
    let object = UNICODE_STRING { Length: bytes, MaximumLength: bytes, Buffer: units.as_ptr() as *mut u16 };
    let oa = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: root,
        ObjectName: &object,
        Attributes: OBJ_CASE_INSENSITIVE,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let mut io = IO_STATUS_BLOCK::default();
    let mut raw: HANDLE = null_mut();
    // SAFETY: `oa` and the counted string it points at, and the name's units that string points at, outlive the
    // call; `root` is an open handle the caller holds; the call writes the new handle to `raw` and its status to `io`;
    // no allocation size and no extended attributes are given. OBJ_INHERIT is not set, so the handle is not
    // inheritable.
    let status = unsafe {
        NtCreateFile(
            &mut raw,
            access,
            &oa,
            &mut io,
            null(),
            attributes,
            share,
            disposition,
            options | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_FOR_BACKUP_INTENT,
            null(),
            0,
        )
    };
    if status < 0 {
        return Err(status);
    }
    // SAFETY: the call succeeded, so `raw` is the new handle it made, which nothing else owns.
    unsafe { Handle::adopt(raw) }.ok_or(STATUS_UNSUCCESSFUL)
}

/// The Win32 error of an NTSTATUS.
fn dos_error(status: NTSTATUS) -> u32 {
    // SAFETY: the call maps a status code to an error code and touches nothing else.
    unsafe { RtlNtStatusToDosError(status) }
}

/// Opens the child `name` of the folder `parent` by that one name, relative to `parent`'s handle and never following
/// it if it is a link, for `want`; says what it is and how many names it has, read from the opened handle. A name
/// that is not one name is refused before any call (`child_name`).
pub(crate) fn open_child(parent: &Handle, name: &[u16], want: Want) -> Result<Child, Failure> {
    if !one_name(name) {
        return Err(Failure { call: "child_name", error: ERROR_INVALID_NAME });
    }
    let handle = nt_open(parent.raw(), name, want.access(), 0, FILE_OPEN, 0)
        .map_err(|s| Failure { call: "NtCreateFile", error: dos_error(s) })?;
    let Info { kind, names } = info(&handle)?;
    Ok(Child { handle, kind, names })
}

/// Makes the folder `name` in `parent`, relative to its handle, with the list it inherits; a name already taken by a
/// plain folder is that folder, by anything else (a file, a link) `session_entry_not_a_folder`. The folder's handle
/// may be read and listed, and children opened or made relative to it.
pub(crate) fn make_folder(parent: &Handle, name: &[u16]) -> Result<Handle, Failure> {
    if !one_name(name) {
        return Err(Failure { call: "child_name", error: ERROR_INVALID_NAME });
    }
    let access = Want::Look.access();
    match nt_open(parent.raw(), name, access, FILE_ATTRIBUTE_NORMAL, FILE_CREATE, FILE_DIRECTORY_FILE) {
        Ok(h) => Ok(h),
        Err(s) if s == STATUS_OBJECT_NAME_COLLISION => {
            let child = open_child(parent, name, Want::Look)?;
            if child.kind != Kind::Folder {
                return Err(Failure { call: "session_entry_not_a_folder", error: ERROR_ALREADY_EXISTS });
            }
            Ok(child.handle)
        }
        Err(s) => Err(Failure { call: "NtCreateFile", error: dos_error(s) }),
    }
}

/// Opens the program `name` in the programs' folder `parent`, by that one name relative to its handle and never
/// following a link, and holds it: the handle may read the file's data, so its sharing counts, and it shares reading
/// only, so that nobody writes, renames or deletes the program while the launcher holds it (Windows records no
/// sharing for a handle that may only read attributes). What it is is the caller's to check.
pub(crate) fn open_program(parent: &Handle, name: &[u16]) -> Result<Child, Failure> {
    if !one_name(name) {
        return Err(Failure { call: "child_name", error: ERROR_INVALID_NAME });
    }
    let access = FILE_READ_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
    let handle = nt_open_shared(parent.raw(), name, access, 0, FILE_OPEN, 0, FILE_SHARE_READ)
        .map_err(|s| Failure { call: "NtCreateFile_program", error: dos_error(s) })?;
    let Info { kind, names } = info(&handle)?;
    Ok(Child { handle, kind, names })
}

/// Opens the lock file `name` in the work folder `folder`, made when missing, and shared with nobody: while the handle
/// is open, another launch's open fails with a sharing violation (error 32). The handle reads data, so its sharing
/// counts. What it is is the caller's to check.
pub(crate) fn open_lock(folder: &Handle, name: &[u16]) -> Result<Child, Failure> {
    lock_child(folder, name, 0, dos_error)
}

/// As `open_lock`, for the user's lock, whose file stays between launches and goes with the removal: the handle may
/// also mark the file for deletion (`delete_on_close`), which only the removal does. An open that meets the file
/// between that mark and the close is told `STATUS_DELETE_PENDING`: the lock is still held, so that is a sharing
/// violation (error 32) too.
pub(crate) fn open_user_lock(folder: &Handle, name: &[u16]) -> Result<Child, Failure> {
    lock_child(folder, name, DELETE, |s| match s {
        STATUS_DELETE_PENDING => ERROR_SHARING_VIOLATION,
        _ => dos_error(s),
    })
}

/// The open of both locks, with the rights `more` besides a lock's own; `error_of` gives the error of a failed one.
fn lock_child(
    folder: &Handle,
    name: &[u16],
    more: u32,
    error_of: impl FnOnce(NTSTATUS) -> u32,
) -> Result<Child, Failure> {
    if !one_name(name) {
        return Err(Failure { call: "child_name", error: ERROR_INVALID_NAME });
    }
    let access = FILE_READ_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE | more;
    let handle = nt_open_shared(folder.raw(), name, access, FILE_ATTRIBUTE_NORMAL, FILE_OPEN_IF, 0, 0)
        .map_err(|s| Failure { call: "NtCreateFile_lock", error: error_of(s) })?;
    let Info { kind, names } = info(&handle)?;
    Ok(Child { handle, kind, names })
}

/// Marks the file `h` (open with DELETE) for deletion: it goes when its last handle closes.
pub(crate) fn delete_on_close(h: &Handle) -> Result<(), Failure> {
    let gone = FILE_DISPOSITION_INFO { DeleteFile: true };
    let (p, n) = ((&gone as *const FILE_DISPOSITION_INFO).cast(), size_of::<FILE_DISPOSITION_INFO>() as u32);
    // SAFETY: `h` is an open handle; `p` points at the structure of the class given, its size passed.
    if unsafe { SetFileInformationByHandle(h.raw(), FileDispositionInfo, p, n) } == 0 {
        return Err(failed("SetFileInformationByHandle"));
    }
    Ok(())
}

/// Why `fresh_file` made no file: `Taken` when the name holds something that is not a plain file of one name, or is
/// taken again before the new file could be made (the session's folders' fault, exit 65); `Failed` for any other
/// failure (exit 70).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fresh {
    Taken(Failure),
    Failed(Failure),
}

/// Makes the file `name` new in `folder`, relative to its handle, with the list it inherits: a plain file of one name
/// that is there already is deleted first (through its own handle, opened unfollowed); a link, a folder or a file with
/// more names is refused (`stdout_txt_not_plain`). The handle may append and wait, nothing more, and shares reading
/// only.
pub(crate) fn fresh_file(folder: &Handle, name: &[u16]) -> Result<Handle, Fresh> {
    if !one_name(name) {
        return Err(Fresh::Failed(Failure { call: "child_name", error: ERROR_INVALID_NAME }));
    }
    let look = DELETE | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
    match nt_open(folder.raw(), name, look, 0, FILE_OPEN, 0) {
        Ok(old) => {
            let Info { kind, names } = info(&old).map_err(Fresh::Failed)?;
            if kind != Kind::File || names != 1 {
                return Err(Fresh::Taken(Failure { call: "stdout_txt_not_plain", error: ERROR_ALREADY_EXISTS }));
            }
            delete_on_close(&old).map_err(Fresh::Failed)?;
            // The file goes when its last handle closes, here.
            drop(old);
        }
        Err(s) => {
            let error = dos_error(s);
            if error != ERROR_FILE_NOT_FOUND {
                return Err(Fresh::Failed(Failure { call: "NtCreateFile_stdout", error }));
            }
        }
    }
    let access = FILE_APPEND_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
    let options = FILE_NON_DIRECTORY_FILE;
    match nt_open_shared(folder.raw(), name, access, FILE_ATTRIBUTE_NORMAL, FILE_CREATE, options, FILE_SHARE_READ) {
        Ok(h) => Ok(h),
        Err(s) if s == STATUS_OBJECT_NAME_COLLISION || s == STATUS_DELETE_PENDING => {
            Err(Fresh::Taken(Failure { call: "CreateFileW_stdout", error: dos_error(s) }))
        }
        Err(s) => Err(Fresh::Failed(Failure { call: "NtCreateFile_stdout", error: dos_error(s) })),
    }
}

/// The null device, for reading only (the program's input; `process::start_suspended` copies it, inheritable).
pub(crate) fn null_device() -> Result<Handle, Failure> {
    let path = wide(r"\\.\NUL");
    // SAFETY: `path` is NUL-terminated and outlives the call; a null security-attributes pointer makes the handle not
    // inheritable; no template is given.
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    let error = last_error();
    // SAFETY: `raw` is what CreateFileW just returned: INVALID_HANDLE_VALUE or a new handle nothing else owns.
    unsafe { Handle::adopt(raw) }.ok_or(Failure { call: "CreateFileW_nul", error })
}

/// Whether a failed open of a part of a path means the part is not there (the trial's `missing` refusal).
pub(crate) fn is_missing(f: Failure) -> bool {
    missing(f.error)
}

/// A folder's listing, read one buffer at a time through a handle opened again on the same object (relative to the
/// folder's handle, with no name), so that a rename or a link put at the folder's old name changes nothing. Its
/// caller never holds more than one buffer's names of a folder: the launcher's memory stays bounded whatever the
/// contained program made. A listing is never restarted: each call goes on from where the last one stopped.
pub(crate) struct Lister {
    handle: Handle,
    words: Vec<u64>,
    started: bool,
    done: bool,
}

impl Lister {
    pub(crate) fn open(folder: &Handle) -> Result<Lister, Failure> {
        let handle = nt_open(folder.raw(), &[], FILE_LIST_DIRECTORY | SYNCHRONIZE, 0, FILE_OPEN, FILE_DIRECTORY_FILE)
            .map_err(|s| Failure { call: "NtCreateFile_list", error: dos_error(s) })?;
        Ok(Lister { handle, words: vec![0u64; LIST_BYTES / 8], started: false, done: false })
    }

    /// The next buffer's names (`.` and `..` left out, so it may be empty), or None at the end of the folder.
    pub(crate) fn next_batch(&mut self) -> Result<Option<Vec<Entry>>, Failure> {
        if self.done {
            return Ok(None);
        }
        let class = if self.started { FileFullDirectoryInfo } else { FileFullDirectoryRestartInfo };
        let into = self.words.as_mut_ptr().cast();
        // SAFETY: the handle is an open, synchronous folder handle with the right to list; `into` points at `words`,
        // LIST_BYTES bytes, the size passed, aligned to 8 as the structure needs; the call writes at most that many.
        let ok = unsafe { GetFileInformationByHandleEx(self.handle.raw(), class, into, LIST_BYTES as u32) };
        if ok == 0 {
            let error = last_error();
            if error == ERROR_NO_MORE_FILES {
                self.done = true;
                return Ok(None);
            }
            return Err(Failure { call: "GetFileInformationByHandleEx", error });
        }
        self.started = true;
        let bytes: Vec<u8> = self.words.iter().flat_map(|w| w.to_ne_bytes()).collect();
        parse_listing(&bytes).map(Some)
    }
}

/// Every name in the folder `folder`, for the tests (a walk reads a folder one buffer at a time, `Lister`).
#[cfg(test)]
pub(crate) fn list_all(folder: &Handle) -> Result<Vec<Entry>, Failure> {
    let mut lister = Lister::open(folder)?;
    let mut all = Vec::new();
    while let Some(batch) = lister.next_batch()? {
        all.extend(batch);
    }
    Ok(all)
}

/// Reads the `FILE_FULL_DIR_INFO` records of one listing call out of `bytes`, every offset and length checked
/// against the buffer, `.` and `..` left out.
fn parse_listing(bytes: &[u8]) -> Result<Vec<Entry>, Failure> {
    let mut entries = Vec::new();
    let bad = Failure { call: "GetFileInformationByHandleEx", error: ERROR_INVALID_DATA };
    let u32_at = |at: usize| -> Result<u32, Failure> {
        let b = bytes.get(at..at + 4).ok_or(bad)?;
        Ok(u32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
    };
    let i64_at = |at: usize| -> Result<i64, Failure> {
        let b = bytes.get(at..at + 8).ok_or(bad)?;
        Ok(i64::from_ne_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    };
    let mut at = 0usize;
    loop {
        let next = u32_at(at + offset_of!(FILE_FULL_DIR_INFO, NextEntryOffset))? as usize;
        let size = i64_at(at + offset_of!(FILE_FULL_DIR_INFO, EndOfFile))?;
        let attributes = u32_at(at + offset_of!(FILE_FULL_DIR_INFO, FileAttributes))?;
        let name_bytes = u32_at(at + offset_of!(FILE_FULL_DIR_INFO, FileNameLength))? as usize;
        let start = at + offset_of!(FILE_FULL_DIR_INFO, FileName);
        let raw = bytes.get(start..start.checked_add(name_bytes).ok_or(bad)?).ok_or(bad)?;
        if name_bytes % 2 != 0 {
            return Err(bad);
        }
        let name: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_ne_bytes([c[0], c[1]])).collect();
        let dot = u16::from(b'.');
        if name != [dot] && name != [dot, dot] {
            entries.push(Entry { name, attributes, size: u64::try_from(size).unwrap_or(0) });
        }
        if next == 0 {
            return Ok(entries);
        }
        at = at.checked_add(next).ok_or(bad)?;
        if at >= bytes.len() {
            return Err(bad);
        }
    }
}

/// The volume and the file id of `h` (`FileIdInfo`, 128-bit ids, so ReFS's too).
fn file_id(h: &Handle) -> Result<(u64, [u8; 16]), Failure> {
    let mut id = FILE_ID_INFO::default();
    let (into, bytes) = ((&mut id as *mut FILE_ID_INFO).cast(), size_of::<FILE_ID_INFO>() as u32);
    // SAFETY: `h` is an open handle; `into` points at `id`, a properly sized and aligned structure, its size passed,
    // which the call fills.
    if unsafe { GetFileInformationByHandleEx(h.raw(), FileIdInfo, into, bytes) } == 0 {
        return Err(failed("GetFileInformationByHandleEx_id"));
    }
    Ok((id.VolumeSerialNumber, id.FileId.Identifier))
}

/// Whether `a` and `b` are one object (same volume, same file id). A failed read is a failure, never a "no".
pub(crate) fn same_file(a: &Handle, b: &Handle) -> Result<bool, Failure> {
    Ok(file_id(a)? == file_id(b)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::scratch::Scratch;
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn a_child_name_must_be_one_name() {
        for bad in ["", ".", "..", r"a\b", "a/b", "a:b", "C:", "a\0b"] {
            assert!(!one_name(&w(bad)), "{bad:?} was taken as one name");
        }
        for good in ["a", "a.b", "...", "a b", "stdout.txt"] {
            assert!(one_name(&w(good)), "{good:?} was refused");
        }
    }

    #[test]
    fn open_folder_refuses() {
        let s = Scratch::new("open-refuses");
        let target = s.dir("target");
        s.file("plain.txt", 3);
        let case = s.dir("CaseTest");
        let ok = open_folder(&s.text(), ROOT_ACCESS);
        assert!(ok.is_ok(), "the test's own folder was refused: {ok:?}");
        assert!(open_folder(case.to_str().unwrap(), ROOT_ACCESS).is_ok());
        let lower = s.at("casetest");
        assert_eq!(open_folder(lower.to_str().unwrap(), ROOT_ACCESS).err(), Some(Stop::Refused(Reason::Spelling)));
        let file = s.at("plain.txt");
        assert_eq!(open_folder(file.to_str().unwrap(), ROOT_ACCESS).err(), Some(Stop::Refused(Reason::NotFolder)));
        let gone = s.at("not-there");
        assert_eq!(open_folder(gone.to_str().unwrap(), ROOT_ACCESS).err(), Some(Stop::Refused(Reason::Missing)));
        let deeper = s.at(r"not-there\below");
        assert_eq!(open_folder(deeper.to_str().unwrap(), ROOT_ACCESS).err(), Some(Stop::Refused(Reason::Missing)));
        let Some(link) = s.junction("link", &target) else {
            println!("skipped: junction: mklink /J made no junction on this machine");
            return;
        };
        assert_eq!(open_folder(link.to_str().unwrap(), ROOT_ACCESS).err(), Some(Stop::Refused(Reason::Link)));
        // A folder below a junction: the open goes through it, and the final name gives it away.
        std::fs::create_dir(target.join("inner")).unwrap();
        let through = link.join("inner");
        assert_eq!(open_folder(through.to_str().unwrap(), ROOT_ACCESS).err(), Some(Stop::Refused(Reason::Spelling)));
    }

    #[test]
    fn open_folder_refuses_a_short_name() {
        let s = Scratch::new("open-short");
        let long = s.dir("a folder with a long name");
        let text = wide(long.to_str().unwrap());
        let mut buf = vec![0u16; PATH_UNITS];
        // SAFETY: `text` is NUL-terminated; `buf` holds PATH_UNITS units, the count passed.
        let n = unsafe { GetShortPathNameW(text.as_ptr(), buf.as_mut_ptr(), PATH_UNITS as u32) } as usize;
        assert!(n > 0 && n < PATH_UNITS, "GetShortPathNameW failed: {}", last_error());
        let short = String::from_utf16(&buf[..n]).unwrap();
        if short == long.to_str().unwrap() {
            println!("skipped: short name: this volume makes no 8.3 names");
            return;
        }
        assert_eq!(open_folder(&short, ROOT_ACCESS).err(), Some(Stop::Refused(Reason::Spelling)));
    }

    #[test]
    fn a_child_is_opened_by_its_name_and_never_followed() {
        let s = Scratch::new("open-child");
        let target = s.dir("target");
        s.file("one.txt", 1);
        std::fs::hard_link(s.at("one.txt"), s.at("two.txt")).unwrap();
        s.dir("sub");
        let root = open_folder(&s.text(), ROOT_ACCESS).unwrap();
        let file = open_child(&root, &w("one.txt"), Want::Look).unwrap();
        assert_eq!((file.kind, file.names), (Kind::File, 2));
        let sub = open_child(&root, &w("SUB"), Want::Change).unwrap();
        assert_eq!(sub.kind, Kind::Folder);
        assert!(!same_file(&root, &sub.handle).unwrap());
        let again = open_child(&root, &w("sub"), Want::Look).unwrap();
        assert!(same_file(&sub.handle, &again.handle).unwrap());
        let gone = open_child(&root, &w("not-there"), Want::Look).unwrap_err();
        assert!(is_gone(gone), "{gone:?}");
        assert_eq!(open_child(&root, &w(r"sub\x"), Want::Look).unwrap_err().call, "child_name");
        let listed = list_all(&root).unwrap();
        let names: Vec<String> = listed.iter().map(|e| String::from_utf16(&e.name).unwrap()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(sorted, ["one.txt", "sub", "target", "two.txt"]);
        if s.junction("link", &target).is_none() {
            println!("skipped: junction: mklink /J made no junction on this machine");
            return;
        }
        let link = open_child(&root, &w("link"), Want::Change).unwrap();
        assert_eq!(link.kind, Kind::Link);
        let into = open_child(&root, &w("target"), Want::Look).unwrap();
        assert!(!same_file(&link.handle, &into.handle).unwrap(), "the junction was followed");
    }

    /// A file that cannot be marked (a read-only one) is a failure of the mark alone: the lock's handle still closes,
    /// and the file stays and can be locked again.
    #[test]
    #[allow(clippy::permissions_set_readonly_false)]
    fn a_failed_mark_leaves_the_users_lock_file_usable() {
        let s = Scratch::new("user-lock-mark");
        let root = open_folder(&s.text(), 0).unwrap();
        let path = s.file("a.lock", 0);
        let read_only = |on: bool| {
            let mut p = std::fs::metadata(&path).unwrap().permissions();
            p.set_readonly(on);
            std::fs::set_permissions(&path, p).unwrap();
        };
        read_only(true);
        let held = open_user_lock(&root, &w("a.lock")).map(|c| c.handle);
        let marked = held.as_ref().map(delete_on_close);
        let marked = marked.map_err(|f| *f);
        let closed = held.and_then(Handle::close);
        let there = path.exists();
        let again = open_user_lock(&root, &w("a.lock")).map(|c| (c.kind, c.names));
        if there {
            read_only(false);
        }
        assert!(matches!(marked, Ok(Err(_))), "the open or the mark: {marked:?}");
        assert_eq!(closed, Ok(()));
        assert!(there, "the file is gone though the mark failed");
        assert_eq!(again, Ok((Kind::File, 1)));
    }

    /// The user's lock while it is held, and in the moment between its mark and its close, is a sharing violation to a
    /// second opener; after the close the file is gone and the name is free.
    #[test]
    fn a_users_lock_is_busy_until_it_is_closed_and_then_gone() {
        let s = Scratch::new("user-lock");
        let root = open_folder(&s.text(), 0).unwrap();
        let busy = Some(Failure { call: "NtCreateFile_lock", error: ERROR_SHARING_VIOLATION });
        let held = open_user_lock(&root, &w("a.lock")).unwrap();
        assert_eq!((held.kind, held.names), (Kind::File, 1));
        assert_eq!(open_user_lock(&root, &w("a.lock")).err(), busy, "while it is held");
        delete_on_close(&held.handle).unwrap();
        assert_eq!(open_user_lock(&root, &w("a.lock")).err(), busy, "while its deletion is pending");
        held.handle.close().unwrap();
        assert!(!s.at("a.lock").exists(), "the lock file was left");
        assert!(open_user_lock(&root, &w("a.lock")).is_ok(), "the name is not free after the close");
    }

    #[test]
    fn make_folder_makes_or_takes_a_plain_folder_only() {
        let s = Scratch::new("make-folder");
        let target = s.dir("target");
        s.file("file", 1);
        let root = open_folder(&s.text(), ROOT_ACCESS).unwrap();
        let made = make_folder(&root, &w("home")).unwrap();
        assert!(s.at("home").is_dir());
        let below = make_folder(&made, &w("AppData")).unwrap();
        drop(below);
        assert!(s.at(r"home\AppData").is_dir());
        assert!(make_folder(&root, &w("home")).is_ok(), "an existing plain folder was refused");
        assert_eq!(make_folder(&root, &w("file")).unwrap_err().call, "session_entry_not_a_folder");
        if s.junction("link", &target).is_none() {
            println!("skipped: junction: mklink /J made no junction on this machine");
            return;
        }
        assert_eq!(make_folder(&root, &w("link")).unwrap_err().call, "session_entry_not_a_folder");
    }
}
