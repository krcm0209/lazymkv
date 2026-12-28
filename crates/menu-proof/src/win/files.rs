//! The files: reading, listing, writing, making, filling, linking, nesting, loading as an image, changing an access
//! list, making a file or a folder with a list of its own, removing such a folder, opening a device, and taking space
//! without a counted write.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    FreeLibrary, LocalFree, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_BAD_PATHNAME, ERROR_DIRECTORY,
    ERROR_DIR_NOT_EMPTY, ERROR_DISK_FULL, ERROR_FILE_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER,
    ERROR_NOT_ENOUGH_MEMORY, ERROR_NO_MORE_FILES, ERROR_READ_FAULT, ERROR_SHARING_VIOLATION, ERROR_SUCCESS,
    ERROR_WRITE_FAULT, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{
    AddAce, CreatePrivateObjectSecurityEx, DestroyPrivateObjectSecurity, InitializeAcl, InitializeSecurityDescriptor,
    SetKernelObjectSecurity, SetSecurityDescriptorControl, SetSecurityDescriptorDacl, SetSecurityDescriptorOwner,
    WinBuiltinAdministratorsSid, ACL, ACL_REVISION, ACL_REVISION_DS, DACL_SECURITY_INFORMATION, GENERIC_MAPPING,
    GROUP_SECURITY_INFORMATION, OBJECT_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SEF_DACL_AUTO_INHERIT, SE_DACL_PROTECTED, TOKEN_QUERY,
};
use windows_sys::Win32::Storage::FileSystem::{
    CopyFileW, CreateDirectoryW, CreateFileW, CreateHardLinkW, DeleteFileW, FileAllocationInfo, FindClose,
    FindFirstFileW, FindNextFileW, GetFileAttributesW, ReadFile, RemoveDirectoryW, SetEndOfFile,
    SetFileInformationByHandle, SetFilePointer, SetFilePointerEx, WriteFile, CREATE_ALWAYS, CREATE_NEW, FILE_ADD_FILE,
    FILE_ALLOCATION_INFO, FILE_ALL_ACCESS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_BEGIN, FILE_CREATION_DISPOSITION, FILE_EXECUTE, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TRAVERSE,
    INVALID_FILE_ATTRIBUTES, INVALID_SET_FILE_POINTER, OPEN_EXISTING, READ_CONTROL, WIN32_FIND_DATAW, WRITE_DAC,
    WRITE_OWNER,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, LoadLibraryExW, DONT_RESOLVE_DLL_REFERENCES};
use windows_sys::Win32::System::SystemServices::{
    ACCESS_ALLOWED_ACE_TYPE, ACCESS_ALLOWED_OBJECT_ACE_TYPE, ACCESS_DENIED_ACE_TYPE, MAXDWORD,
    SECURITY_DESCRIPTOR_REVISION,
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

use super::token::{self, Identities, Privilege, Sid};
use super::{last_error, now_ms, or, same_ignoring_case, sleep_ms, z, Handle};
use crate::probe::{
    cleared, leads_down, while_held, Entry, Made, Report, Stop, Way, Who, ADD_RIGHTS, ALL_RIGHTS, HELD, HELD_PAUSE_MS,
    LIST_RIGHT, OWN_LIST, READ_RIGHTS,
};

/// One MiB.
const MIB: u64 = 1024 * 1024;
/// How long `extend` and `allocate` keep their handle before closing it, so that a watcher can look.
const SPACE_HOLD_MS: u32 = 3000;
/// The longest path of the probe's own image, in units (the trial's buffer).
const SELF_UNITS: u32 = 260 * 4;
/// What `write` writes and reads back.
const PAYLOAD: [u8; 8] = *b"probe01\n";
/// What `hardlink` and `make` write into the files they make.
const MADE_UP: [u8; 8] = *b"made-up\n";
/// The one file in a folder that `make` makes, and the only one that `clear` deletes.
const ONLY_FILE: &str = "f.txt";
/// The rights of the made lists are Windows' own.
const _: () = assert!(
    ALL_RIGHTS == FILE_ALL_ACCESS
        && READ_RIGHTS == FILE_GENERIC_READ
        && LIST_RIGHT == FILE_LIST_DIRECTORY
        && ADD_RIGHTS == FILE_ADD_FILE | FILE_TRAVERSE | FILE_READ_ATTRIBUTES
);
/// So are the codes of a held step.
const _: () = assert!(HELD[0] == ERROR_SHARING_VIOLATION && HELD[1] == ERROR_DIR_NOT_EMPTY);
const SHARE_ALL: FILE_SHARE_MODE = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

/// `CreateFileW` of `path` (NUL-terminated) without a security descriptor or a template; the error code on failure.
fn create(
    path: &[u16],
    access: u32,
    share: FILE_SHARE_MODE,
    how: FILE_CREATION_DISPOSITION,
    flags: u32,
) -> Result<Handle, u32> {
    create_with(path, access, share, None, how, flags)
}

/// As `create`, with the security attributes a new file gets.
fn create_with(
    path: &[u16],
    access: u32,
    share: FILE_SHARE_MODE,
    attributes: Option<&SECURITY_ATTRIBUTES>,
    how: FILE_CREATION_DISPOSITION,
    flags: u32,
) -> Result<Handle, u32> {
    let attributes: *const SECURITY_ATTRIBUTES = attributes.map_or(null(), |a| a);
    // SAFETY: `path` is NUL-terminated; the attributes are null or a caller's, whose descriptor outlives the call; no
    // template is passed.
    let raw = unsafe { CreateFileW(path.as_ptr(), access, share, attributes, how, flags, null_mut()) };
    // SAFETY: the handle CreateFileW returned is this function's alone (or a failure value, which adopt refuses).
    unsafe { Handle::adopt(raw) }.ok_or_else(last_error)
}

/// Writes all of `bytes` at the handle's position; the error code, or `short` when fewer bytes went.
fn write_all(h: &Handle, bytes: &[u8], short: u32) -> Result<(), u32> {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    let mut wrote = 0u32;
    // SAFETY: the handle is open for writing; `bytes` holds `len` bytes; `wrote` receives the count.
    if unsafe { WriteFile(h.raw(), bytes.as_ptr(), len, &mut wrote, null_mut()) } == 0 {
        return Err(or(last_error(), short));
    }
    if wrote != len {
        return Err(short);
    }
    Ok(())
}

/// Reads up to `buf.len()` bytes; the count read.
fn read_into(h: &Handle, buf: &mut [u8]) -> Result<u32, u32> {
    let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
    let mut got = 0u32;
    // SAFETY: the handle is open for reading; `buf` holds `len` writable bytes; `got` receives the count.
    if unsafe { ReadFile(h.raw(), buf.as_mut_ptr(), len, &mut got, null_mut()) } == 0 {
        return Err(last_error());
    }
    Ok(got)
}

/// Deletes the file `path` (NUL-terminated).
pub(super) fn delete(path: &[u16]) -> Result<(), u32> {
    // SAFETY: `path` is NUL-terminated.
    if unsafe { DeleteFileW(path.as_ptr()) } == 0 {
        return Err(last_error());
    }
    Ok(())
}

/// `read PATH`: open for reading and read one byte. Opening a folder this way is access denied even for an
/// administrator, which is not a containment's refusal: then the answer is 267 (is a folder).
pub(crate) fn read(path: &[u16]) -> Report {
    let p = z(path);
    let h = match create(&p, GENERIC_READ, SHARE_ALL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(ERROR_ACCESS_DENIED) => {
            // SAFETY: `p` is NUL-terminated.
            let attr = unsafe { GetFileAttributesW(p.as_ptr()) };
            if attr != INVALID_FILE_ATTRIBUTES && attr & FILE_ATTRIBUTE_DIRECTORY != 0 {
                return Report::fail(ERROR_DIRECTORY);
            }
            return Report::fail(ERROR_ACCESS_DENIED);
        }
        Err(e) => return Report::fail(e),
    };
    let mut one = [0u8; 1];
    if let Err(e) = read_into(&h, &mut one) {
        return Report::fail(e);
    }
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::fail(e),
    }
}

/// A search handle of `FindFirstFileW`, closed with `FindClose`.
struct Search(windows_sys::Win32::Foundation::HANDLE);

impl Search {
    fn close(self) -> Result<(), u32> {
        let raw = self.0;
        std::mem::forget(self);
        // SAFETY: `raw` was owned by the `Search` just forgotten and is closed once, here.
        if unsafe { FindClose(raw) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: the search handle is owned by this value and closed once, here.
        unsafe { FindClose(self.0) };
    }
}

/// Whether a found name is `.` or `..`.
fn dots(data: &WIN32_FIND_DATAW) -> bool {
    let name = super::until_nul(&data.cFileName);
    name == [u16::from(b'.')] || name == [u16::from(b'.'), u16::from(b'.')]
}

/// Gives `each` the name of every entry of a folder but `.` and `..`; the error code when the folder cannot be read to
/// its end.
fn names(path: &[u16], mut each: impl FnMut(&[u16])) -> Result<(), u32> {
    let mut pattern = path.to_vec();
    if !matches!(pattern.last(), Some(&u) if u == u16::from(b'\\') || u == u16::from(b'/')) {
        pattern.push(u16::from(b'\\'));
    }
    pattern.push(u16::from(b'*'));
    let pattern = z(&pattern);
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: `pattern` is NUL-terminated and `data` receives the first entry.
    let raw = unsafe { FindFirstFileW(pattern.as_ptr(), &mut data) };
    if raw == INVALID_HANDLE_VALUE {
        return Err(last_error());
    }
    let search = Search(raw);
    loop {
        if !dots(&data) {
            each(super::until_nul(&data.cFileName));
        }
        // SAFETY: the search handle is open; `data` receives the next entry.
        if unsafe { FindNextFileW(search.0, &mut data) } == 0 {
            break;
        }
    }
    let e = last_error();
    search.close()?;
    if e != ERROR_NO_MORE_FILES {
        return Err(e);
    }
    Ok(())
}

/// `list PATH`: the entries of a folder but `.` and `..`, counted.
pub(crate) fn list(path: &[u16]) -> Report {
    let mut n = 0i64;
    match names(path, |_| n += 1) {
        Ok(()) => Report::ok(Some(n)),
        Err(e) => Report::fail(e),
    }
}

/// `write DIR`: make `DIR\probe-<pid>-<ms>.tmp` (the call under test), write 8 bytes, read them back, close and
/// delete it. Once the file exists, every failure is `error <code> q=write|readback|close|delete`: a folder may let a
/// file be made yet refuse its deletion, and that is not a refused write.
pub(crate) fn write(dir: &[u16]) -> Report {
    // SAFETY: GetCurrentProcessId takes nothing and returns the id.
    let pid = unsafe { GetCurrentProcessId() };
    let mut path = dir.to_vec();
    if !matches!(path.last(), Some(&u) if u == u16::from(b'\\') || u == u16::from(b'/')) {
        path.push(u16::from(b'\\'));
    }
    path.extend(format!("probe-{pid}-{}.tmp", now_ms()).encode_utf16());
    let path = z(&path);
    let h = match create(&path, GENERIC_READ | GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    let fail_after = |h: Handle, e: u32, step: &str| {
        drop(h);
        let _ = delete(&path); // best effort: the step's failure is the answer
        Report::step(e, step)
    };
    if let Err(e) = write_all(&h, &PAYLOAD, ERROR_WRITE_FAULT) {
        return fail_after(h, e, "write");
    }
    // SAFETY: the handle is open; the move is to the start, with no high part.
    if unsafe { SetFilePointer(h.raw(), 0, null_mut(), FILE_BEGIN) } == INVALID_SET_FILE_POINTER {
        let e = or(last_error(), ERROR_READ_FAULT);
        return fail_after(h, e, "readback");
    }
    let mut back = [0u8; PAYLOAD.len()];
    match read_into(&h, &mut back) {
        Ok(got) if got as usize == back.len() && back == PAYLOAD => {}
        Ok(_) => return fail_after(h, ERROR_READ_FAULT, "readback"),
        Err(e) => return fail_after(h, or(e, ERROR_READ_FAULT), "readback"),
    }
    if let Err(e) = h.close() {
        let _ = delete(&path);
        return Report::step(e, "close");
    }
    match delete(&path) {
        Ok(()) => Report::ok(None),
        Err(e) => Report::step(e, "delete"),
    }
}

/// `mark PATH`: leave one line that says what this process is (`probe::mark_line`) in PATH, a file that is there
/// being replaced. The file is made before the facts are asked for, so that it tells of a program that got no further.
/// A failure is `error <code> q=create|write|close`.
pub(crate) fn mark(path: &[u16]) -> Report {
    let h = match create(&z(path), GENERIC_WRITE, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::step(e, "create"),
    };
    if let Err(e) = write_all(&h, super::token::mark_line().as_bytes(), ERROR_WRITE_FAULT) {
        return Report::step(e, "write");
    }
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::step(e, "close"),
    }
}

/// What the file at a trace's path (NUL-terminated) holds now, its first 512 bytes, far more than any trace's line.
/// None only when no file is there: one that cannot be opened or read (the program that writes it may let nobody else
/// in until it is done) is there, and nothing of it is known yet.
pub(super) fn found(path: &[u16]) -> Option<Vec<u8>> {
    let h = match create(path, GENERIC_READ, SHARE_ALL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(ERROR_FILE_NOT_FOUND) => return None,
        Err(_) => return Some(Vec::new()),
    };
    let mut buf = vec![0u8; 512];
    let got = read_into(&h, &mut buf).unwrap_or(0);
    buf.truncate(got as usize);
    Some(buf)
}

/// `fill PATH MB [hold S]`: write MB MiB through one handle (PATH may name a stream, `x.bin:s`); with hold, keep the
/// handle S seconds before closing it. `n=` the MiB written, on a failure too.
pub(crate) fn fill(path: &[u16], mb: u64, hold: u64) -> Report {
    let mut chunk = Vec::new();
    if chunk.try_reserve_exact(MIB as usize).is_err() {
        return Report::fail(ERROR_NOT_ENOUGH_MEMORY);
    }
    chunk.resize(MIB as usize, b'x');
    let h = match create(&z(path), GENERIC_WRITE, 0, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    let mut done = 0u64;
    while done < mb {
        if let Err(e) = write_all(&h, &chunk, ERROR_DISK_FULL) {
            return Report::fail_n(e, done as i64);
        }
        done += 1;
    }
    drop(chunk);
    if hold > 0 {
        sleep_ms((hold * 1000) as u32);
    }
    match h.close() {
        Ok(()) => Report::ok(Some(done as i64)),
        Err(e) => Report::fail_n(e, done as i64),
    }
}

/// `hardlink SRC DST`: make SRC with 8 bytes unless it exists (a failed making is an error, never a refusal), then
/// give it the second name DST.
pub(crate) fn hardlink(src: &[u16], dst: &[u16]) -> Report {
    let src = z(src);
    match create(&src, GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => {
            if let Err(e) = write_all(&h, &MADE_UP, ERROR_WRITE_FAULT) {
                return Report::error_only(e);
            }
            if let Err(e) = h.close() {
                return Report::error_only(e);
            }
        }
        Err(ERROR_FILE_EXISTS) => {}
        Err(e) => return Report::error_only(e),
    }
    let dst = z(dst);
    // SAFETY: both names are NUL-terminated; no security attributes are passed.
    if unsafe { CreateHardLinkW(dst.as_ptr(), src.as_ptr(), null()) } == 0 {
        return Report::fail(last_error());
    }
    Report::ok(None)
}

/// `mkdeep DIR LEVELS`: the folders DIR, DIR\d, DIR\d\d ... LEVELS deep (one already there counts); `n=` the levels
/// made.
pub(crate) fn mkdeep(dir: &[u16], levels: u64) -> Report {
    let mut path = dir.to_vec();
    for i in 0..levels {
        if i > 0 {
            path.extend("\\d".encode_utf16());
        }
        let p = z(&path);
        // SAFETY: `p` is NUL-terminated; no security attributes are passed.
        if unsafe { CreateDirectoryW(p.as_ptr(), null()) } == 0 {
            let e = last_error();
            if e != ERROR_ALREADY_EXISTS {
                return Report::fail_n(e, i as i64);
            }
        }
    }
    Report::ok(Some(levels as i64))
}

/// This program's own full path, NUL-terminated; the error code on failure.
pub(super) fn own_path() -> Result<Vec<u16>, u32> {
    let mut own = vec![0u16; SELF_UNITS as usize];
    // SAFETY: a null module names this program; `own` holds SELF_UNITS units.
    let n = unsafe { GetModuleFileNameW(null_mut(), own.as_mut_ptr(), SELF_UNITS) };
    if n == 0 {
        return Err(last_error());
    }
    if n >= SELF_UNITS {
        return Err(ERROR_INSUFFICIENT_BUFFER);
    }
    own.truncate(n as usize);
    own.push(0);
    Ok(own)
}

/// `loadlib PATH`: copy the probe's own image to PATH (a failed copy is an error, never a refusal), then load it as an
/// image without resolving its imports or running its entry point.
pub(crate) fn loadlib(path: &[u16]) -> Report {
    let own = match own_path() {
        Ok(p) => p,
        Err(e) => return Report::error_only(e),
    };
    let path = z(path);
    // SAFETY: both names are NUL-terminated; the copy fails if PATH exists.
    if unsafe { CopyFileW(own.as_ptr(), path.as_ptr(), 1) } == 0 {
        return Report::error_only(last_error());
    }
    load(&path)
}

/// Loads `path` (NUL-terminated) as an image and lets it go: the call under test of `loadlib` and `ownimage`.
fn load(path: &[u16]) -> Report {
    // SAFETY: `path` is NUL-terminated; no file handle is passed; DONT_RESOLVE_DLL_REFERENCES maps the image without
    // running anything of it.
    let module = unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), DONT_RESOLVE_DLL_REFERENCES) };
    if module.is_null() {
        return Report::fail(last_error());
    }
    // SAFETY: `module` was loaded just above and is freed once, here.
    if unsafe { FreeLibrary(module) } == 0 {
        return Report::fail(last_error());
    }
    Report::ok(None)
}

/// One entry of an access list, in the words Windows lays it out in: the header (the kind, no flags, the size in
/// bytes), the rights, for the object kind the flags that say that no type is named, and the identity.
fn entry(kind: Entry, rights: u32, who: &Sid) -> Vec<u32> {
    let (kind, no_type): (u32, &[u32]) = match kind {
        Entry::Allowed => (ACCESS_ALLOWED_ACE_TYPE, &[]),
        Entry::Denied => (ACCESS_DENIED_ACE_TYPE, &[]),
        Entry::AllowedObject => (ACCESS_ALLOWED_OBJECT_ACE_TYPE, &[0]),
    };
    let size = 4 * (2 + no_type.len() + who.words().len());
    let [a, b] = (size as u16).to_ne_bytes();
    [&[u32::from_ne_bytes([kind as u8, 0, a, b]), rights], no_type, who.words()].concat()
}

/// The access list of `entries`, in their order. An entry for the container is left out when the program has none.
fn access_list(entries: &[(Entry, Who, u32)], identities: &Identities) -> Result<Vec<u32>, u32> {
    let named = entries.iter().filter_map(|&(kind, who, rights)| Some(entry(kind, rights, identities.of(who)?)));
    let named: Vec<Vec<u32>> = named.collect();
    // an entry of the object kind asks for the later revision
    let object = entries.iter().any(|(kind, ..)| *kind == Entry::AllowedObject);
    let revision = if object { ACL_REVISION_DS } else { ACL_REVISION };
    let mut words = vec![0u32; std::mem::size_of::<ACL>() / 4 + named.iter().map(Vec::len).sum::<usize>()];
    let (acl, size) = (words.as_mut_ptr().cast::<ACL>(), 4 * words.len() as u32);
    // SAFETY: `words` holds `size` bytes, the length passed, aligned to 4 as a list needs.
    if unsafe { InitializeAcl(acl, size, revision) } == 0 {
        return Err(last_error());
    }
    for e in &named {
        let len = 4 * e.len() as u32;
        // SAFETY: `acl` is the list initialised above, sized for every entry; `e` is one whole entry of `len` bytes,
        // copied to the list's end (MAXDWORD).
        if unsafe { AddAce(acl, revision, MAXDWORD, e.as_ptr().cast(), len) } == 0 {
            return Err(last_error());
        }
    }
    Ok(words)
}

/// A security descriptor in its first state, with nothing in it.
fn empty_descriptor() -> Result<Box<SECURITY_DESCRIPTOR>, u32> {
    let mut sd = Box::new(SECURITY_DESCRIPTOR::default());
    let psd: PSECURITY_DESCRIPTOR = (&mut *sd as *mut SECURITY_DESCRIPTOR).cast();
    // SAFETY: `psd` points at a SECURITY_DESCRIPTOR, which the call initialises in place.
    if unsafe { InitializeSecurityDescriptor(psd, SECURITY_DESCRIPTOR_REVISION) } == 0 {
        return Err(last_error());
    }
    Ok(sd)
}

/// What a call that makes a file or a folder takes to give it a whole access list from the start.
struct Security {
    descriptor: Box<SECURITY_DESCRIPTOR>,
    /// The list `descriptor` points at; None when it says that there is none.
    _list: Option<Vec<u32>>,
}

impl Security {
    /// `list` for this process's own user and container (None: no list at all). It is marked as protected, so that
    /// Windows adds no inherited entry to it.
    fn of(list: Option<&[(Entry, Who, u32)]>, identities: &Identities) -> Result<Security, u32> {
        let list = list.map(|entries| access_list(entries, identities)).transpose()?;
        let acl: *const ACL = list.as_ref().map_or(null(), |words| words.as_ptr().cast());
        let mut descriptor = empty_descriptor()?;
        let psd: PSECURITY_DESCRIPTOR = (&mut *descriptor as *mut SECURITY_DESCRIPTOR).cast();
        // SAFETY: the descriptor is initialised; `acl` is null (no list) or the list in `list`, whose memory stays
        // where it is and is kept beside the descriptor.
        if unsafe { SetSecurityDescriptorDacl(psd, 1, acl, 0) } == 0 {
            return Err(last_error());
        }
        // SAFETY: the descriptor is initialised; only the one bit is set.
        if unsafe { SetSecurityDescriptorControl(psd, SE_DACL_PROTECTED, SE_DACL_PROTECTED) } == 0 {
            return Err(last_error());
        }
        Ok(Security { descriptor, _list: list })
    }

    /// The attributes that carry the descriptor, for as long as this value lives; no handle is inheritable.
    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: (&*self.descriptor as *const SECURITY_DESCRIPTOR).cast_mut().cast(),
            bInheritHandle: 0,
        }
    }
}

/// `Security::of` with the identities read first; a failure is `error <code> q=user|list`.
fn security(list: Option<&[(Entry, Who, u32)]>) -> Result<Security, Report> {
    let identities = token::identities().map_err(|e| Report::step(e, "user"))?;
    Security::of(list, &identities).map_err(|e| Report::step(e, "list"))
}

/// Makes the new file `path` with `security` and lets `fill` write it; a failure is `error <code> q=make|close` or what
/// `fill` says, never a refusal.
fn new_file(
    path: &[u16],
    security: &Security,
    fill: impl FnOnce(&Handle) -> Result<(), Report>,
) -> Result<(), Report> {
    let attributes = security.attributes();
    let h = create_with(&z(path), GENERIC_WRITE, 0, Some(&attributes), CREATE_NEW, FILE_ATTRIBUTE_NORMAL)
        .map_err(|e| Report::step(e, "make"))?;
    fill(&h)?;
    h.close().map_err(|e| Report::step(e, "close"))
}

/// `make PATH KIND`: make a file of 8 bytes, or a folder with `f.txt` of 8 bytes in it, whose whole access list is
/// given in the call that makes it (`probe::Made`); `f.txt` gets the list a file gets there by itself. A failed making
/// is `error <code> q=user|list|make|write|close`, `q=file` for the file in the folder, never a refusal.
pub(crate) fn make(path: &[u16], kind: Made) -> Report {
    let security = match security(kind.list()) {
        Ok(s) => s,
        Err(report) => return report,
    };
    let few_bytes = |h: &Handle| write_all(h, &MADE_UP, ERROR_WRITE_FAULT);
    let made = if kind.folder() {
        let (p, attributes) = (z(path), security.attributes());
        // SAFETY: `p` is NUL-terminated; the attributes, their descriptor and its list outlive the call.
        if unsafe { CreateDirectoryW(p.as_ptr(), &attributes) } == 0 {
            return Report::step(last_error(), "make");
        }
        let file = create(&z(&only_file(path)), GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL);
        file.and_then(|h| few_bytes(&h).and_then(|()| h.close())).map_err(|e| Report::step(e, "file"))
    } else {
        new_file(path, &security, |h| few_bytes(h).map_err(|e| Report::step(e, "write")))
    };
    made.map_or_else(|report| report, |()| Report::ok(None))
}

/// `ownimage FROM PATH`: copy the bytes of FROM into the new file PATH, whose list gives the user and the container
/// every right, to run it among them, open it once for running, then load it as an image as `loadlib` does. A failure
/// before the load is `error <code> q=read|user|list|make|write|close|run`, never a refusal: `refused` speaks of the
/// loading alone.
pub(crate) fn ownimage(from: &[u16], path: &[u16]) -> Report {
    let source = match create(&z(from), GENERIC_READ, SHARE_ALL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::step(e, "read"),
    };
    let copy = |to: &Handle| {
        let mut chunk = vec![0u8; 65536];
        loop {
            let got = read_into(&source, &mut chunk).map_err(|e| Report::step(e, "read"))? as usize;
            if got == 0 {
                return Ok(());
            }
            let bytes = chunk.get(..got).unwrap_or(&chunk);
            write_all(to, bytes, ERROR_WRITE_FAULT).map_err(|e| Report::step(e, "write"))?;
        }
    };
    if let Err(report) = security(Some(OWN_LIST)).and_then(|s| new_file(path, &s, copy)) {
        return report;
    }
    let p = z(path);
    match create(&p, FILE_EXECUTE, SHARE_ALL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL).and_then(Handle::close) {
        Ok(()) => load(&p),
        Err(e) => Report::step(e, "run"),
    }
}

/// The path of the one file in the folder `path`.
fn only_file(path: &[u16]) -> Vec<u16> {
    path.iter().copied().chain("\\".encode_utf16()).chain(ONLY_FILE.encode_utf16()).collect()
}

/// Opens the folder that `clear` was given for `access`: a link at PATH is itself opened, not what it leads to. Nothing
/// is done with the handle before `checked` has looked at it.
fn open_folder(path: &[u16], access: u32) -> Result<Handle, Stop> {
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    create(&z(path), access, SHARE_ALL, OPEN_EXISTING, flags).map_err(Stop::Next)
}

/// `h` again when it is what `clear` may touch: a folder, no link itself, whose own final path is `path`, so that no
/// part of the path was a link either. Anything else ends `clear` (`error <code> q=look|folder|link`).
fn checked(h: Handle, path: &[u16]) -> Result<Handle, Stop> {
    let end = |code: u32, step: &str| Err(Stop::End(Report::step(code, step)));
    let Some(info) = token::identity(h.raw()) else {
        return end(last_error(), "look");
    };
    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return end(ERROR_DIRECTORY, "folder");
    }
    let spelled: Vec<u16> = r"\\?\".encode_utf16().chain(path.iter().copied()).collect();
    let link = info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    if link || !same_ignoring_case(&token::final_path(h.raw()), &spelled) {
        return end(ERROR_BAD_PATHNAME, "link");
    }
    Ok(h)
}

/// The folder opened for `access` and checked.
fn own_folder(path: &[u16], access: u32) -> Result<Handle, Stop> {
    checked(open_folder(path, access)?, path)
}

/// As `own_folder`, with a raised program's `privilege` on for the one call that opens the folder.
fn own_folder_with(privilege: Privilege, path: &[u16], access: u32) -> Result<Handle, Stop> {
    let folder = {
        let _on = privilege.on().map_err(Stop::Next)?;
        open_folder(path, access)?
    };
    checked(folder, path)
}

/// Deletes `f.txt` by its name (one already gone counts) and removes the emptied folder. Nothing is read, and nothing
/// else in the folder is touched: one that holds more is not removed. Each of the two is tried again for a short time
/// while another program holds the file or the folder; the folder is looked at again before each new try.
///
/// A folder whose own list does not let the user delete it goes only when the user may delete what is in the folder
/// above. Full control there holds that right, Modify does not: so it goes below `%LOCALAPPDATA%` and on the runner,
/// and not in a folder that was made directly under `C:\`.
fn remove_named(path: &[u16]) -> Result<(), Stop> {
    let (file, folder) = (z(&only_file(path)), z(path));
    let wait = || {
        sleep_ms(HELD_PAUSE_MS);
        own_folder(path, FILE_READ_ATTRIBUTES).map(drop)
    };
    let delete_file = || match delete(&file) {
        Err(ERROR_FILE_NOT_FOUND) => Ok(()),
        done => done,
    };
    while_held(delete_file, wait)?;
    let remove_folder = || {
        // SAFETY: `folder` is NUL-terminated.
        if unsafe { RemoveDirectoryW(folder.as_ptr()) } == 0 {
            return Err(last_error());
        }
        Ok(())
    };
    while_held(remove_folder, wait)
}

/// An ordinary removal, which reads the folder's names first. A name but `f.txt` ends `clear` with nothing deleted
/// (`q=other`): such a folder is not one that `make` made.
fn remove_listed(path: &[u16]) -> Result<(), Stop> {
    let only: Vec<u16> = ONLY_FILE.encode_utf16().collect();
    let mut other = false;
    names(path, |name| other |= name != only).map_err(Stop::Next)?;
    if other {
        return Err(Stop::End(Report::step(ERROR_DIR_NOT_EMPTY, "other")));
    }
    remove_named(path)
}

/// A folder's own descriptor (its owner, group and access list), as `GetSecurityInfo` gave it, freed when dropped.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    /// The descriptor of `folder`, whose handle can read it.
    fn of(folder: &Handle) -> Result<Descriptor, u32> {
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        let what = OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let (none, no_list) = (null_mut(), null_mut());
        // SAFETY: the handle is an open file object's; the call allocates the descriptor with LocalAlloc, owned below;
        // pointers to its parts are not asked for.
        let e = unsafe {
            GetSecurityInfo(folder.raw(), SE_FILE_OBJECT, what, none, none, no_list, no_list, &mut descriptor)
        };
        if e != ERROR_SUCCESS {
            return Err(e);
        }
        Ok(Descriptor(descriptor))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by GetSecurityInfo with LocalAlloc (or is null, which LocalFree takes)
        // and is freed once, here.
        unsafe { LocalFree(self.0) };
    }
}

/// The descriptor a new folder in another one gets by itself, as Windows works it out, freed when dropped.
struct Inherited(PSECURITY_DESCRIPTOR);

impl Inherited {
    /// For a folder in the one `parent` describes, made by this process.
    fn within(parent: &Descriptor) -> Result<Inherited, u32> {
        let token = token::own_token(TOKEN_QUERY)?;
        let mapping = GENERIC_MAPPING {
            GenericRead: FILE_GENERIC_READ,
            GenericWrite: FILE_GENERIC_WRITE,
            GenericExecute: FILE_GENERIC_EXECUTE,
            GenericAll: FILE_ALL_ACCESS,
        };
        let mut new: PSECURITY_DESCRIPTOR = null_mut();
        let (new_at, flags, t): (*mut _, _, _) = (&mut new, SEF_DACL_AUTO_INHERIT, token.raw());
        // SAFETY: `parent` holds a valid descriptor; no list of the maker's and no object type are passed; the token is
        // open for queries; `mapping` outlives the call, which allocates the new descriptor, owned below.
        let ok = unsafe { CreatePrivateObjectSecurityEx(parent.0, null_mut(), new_at, null(), 1, flags, t, &mapping) };
        if ok == 0 {
            return Err(last_error());
        }
        Ok(Inherited(new))
    }
}

impl Drop for Inherited {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by CreatePrivateObjectSecurityEx and is freed once, here, by its own
        // call.
        unsafe { DestroyPrivateObjectSecurity(&self.0) };
    }
}

/// Writes the part `what` of the valid descriptor `from` to the one folder behind `folder`, and to nothing in it.
fn write_security(folder: &Handle, what: OBJECT_SECURITY_INFORMATION, from: PSECURITY_DESCRIPTOR) -> Result<(), Stop> {
    // SAFETY: the handle is open with the right that `what` asks for; `from` is a valid descriptor that outlives the
    // call, which writes this one object's.
    if unsafe { SetKernelObjectSecurity(folder.raw(), what, from) } == 0 {
        return Err(Stop::Next(last_error()));
    }
    Ok(())
}

/// Sets the list of `folder`, which was opened at `path` to change it and checked, back to the one it would have got
/// from the folder it is in.
fn inherit(folder: &Handle, path: &[u16]) -> Result<(), Stop> {
    let end = path.iter().rposition(|&u| u == u16::from(b'\\')).unwrap_or(0);
    let parent = z(path.get(..end).unwrap_or(path));
    // only read, and no link: it is a part of the path that was checked
    let parent = create(&parent, READ_CONTROL, SHARE_ALL, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS);
    let parent = parent.and_then(|h| Descriptor::of(&h)).map_err(Stop::Next)?;
    let inherited = Inherited::within(&parent).map_err(Stop::Next)?;
    write_security(folder, DACL_SECURITY_INFORMATION, inherited.0)
}

/// Makes Administrators the folder's owner.
fn take_ownership(path: &[u16]) -> Result<(), Stop> {
    let administrators = token::well_known(WinBuiltinAdministratorsSid).map_err(Stop::Next)?;
    let folder = own_folder_with(Privilege::TakeOwnership, path, WRITE_OWNER)?;
    let mut descriptor = empty_descriptor().map_err(Stop::Next)?;
    let psd: PSECURITY_DESCRIPTOR = (&mut *descriptor as *mut SECURITY_DESCRIPTOR).cast();
    // SAFETY: the descriptor is initialised; the identity is valid and outlives every use of the descriptor.
    if unsafe { SetSecurityDescriptorOwner(psd, administrators.raw(), 0) } == 0 {
        return Err(Stop::Next(last_error()));
    }
    write_security(&folder, OWNER_SECURITY_INFORMATION, psd)
}

/// The last way of `clear`: the ownership taken, the list set back, then an ordinary removal. To be the owner is not
/// enough to open an `ownerless` folder for a new list. While its entry for the owner's rights counts, the owner may
/// only read; without that entry nothing gives the user the right to wait on the folder (`SYNCHRONIZE`), which
/// `CreateFileW` always asks for too. The privilege to restore gives both rights, and is on for that one open.
fn remove_raised(path: &[u16]) -> Result<(), Stop> {
    take_ownership(path)?;
    inherit(&own_folder_with(Privilege::Restore, path, WRITE_DAC)?, path)?;
    remove_listed(path)
}

/// `clear PATH`: remove a folder that `make` made, by the first of four ways that works (`probe::Way`), `x=` its word;
/// when none does, the last way's code; each way that failed is named with its own. PATH is spelled whole and lies
/// below the working folder (compared as `env` compares, else `q=outside`); no way touches anything but that folder and
/// its `f.txt`, and none follows a link.
pub(crate) fn clear(path: &[u16]) -> Report {
    let cwd = match token::working_folder() {
        Ok(c) => c,
        Err(e) => return Report::step(e, "cwd"),
    };
    let head = path.get(..cwd.len()).is_some_and(|head| same_ignoring_case(head, &cwd));
    if !head || !path.get(cwd.len()..).is_some_and(leads_down) {
        return Report::step(ERROR_BAD_PATHNAME, "outside");
    }
    cleared(super::table::elevated() == Some(true), |way| {
        own_folder(path, FILE_READ_ATTRIBUTES)?;
        match way {
            Way::Plain => remove_listed(path),
            Way::List => {
                inherit(&own_folder(path, WRITE_DAC)?, path)?;
                remove_listed(path)
            }
            Way::Named => remove_named(path),
            Way::Raised => remove_raised(path),
        }
    })
}

/// `wdac PATH`: make the file (a failed making is an error), then open it again asking to change its access list.
pub(crate) fn wdac(path: &[u16]) -> Report {
    let p = z(path);
    match create(&p, GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL).map(Handle::close) {
        Ok(Ok(())) => {}
        Ok(Err(e)) | Err(e) => return Report::error_only(e),
    }
    let h = match create(&p, WRITE_DAC, SHARE_ALL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::fail(e),
    }
}

/// `open PATH`: open a file, a volume or a device for reading, and nothing more.
pub(crate) fn open(path: &[u16]) -> Report {
    let h = match create(&z(path), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, OPEN_EXISTING, 0) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::fail(e),
    }
}

/// `extend PATH MB` and `allocate PATH MB`: space taken without a counted write. Make the file (the call under test),
/// then move its end to MB MiB (`extend`) or set MB MiB aside with its end left at 0 (`allocate`), keep the handle
/// 3 s, and close it; the file is left. Every failure after the making is `error <code> q=<step>`.
pub(crate) fn space(path: &[u16], mb: u64, allocate: bool) -> Report {
    let h = match create(&z(path), GENERIC_WRITE, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL) {
        Ok(h) => h,
        Err(e) => return Report::fail(e),
    };
    let size = (mb * MIB) as i64;
    if allocate {
        let info = FILE_ALLOCATION_INFO { AllocationSize: size };
        let len = std::mem::size_of::<FILE_ALLOCATION_INFO>() as u32;
        let at = (&info as *const FILE_ALLOCATION_INFO).cast();
        // SAFETY: the handle is open for writing; `at` is a FILE_ALLOCATION_INFO of `len` bytes.
        if unsafe { SetFileInformationByHandle(h.raw(), FileAllocationInfo, at, len) } == 0 {
            return Report::step(last_error(), "allocate");
        }
    } else {
        // SAFETY: the handle is open; the new position is not asked for.
        if unsafe { SetFilePointerEx(h.raw(), size, null_mut(), FILE_BEGIN) } == 0 {
            return Report::step(last_error(), "seek");
        }
        // SAFETY: the handle is open for writing.
        if unsafe { SetEndOfFile(h.raw()) } == 0 {
            return Report::step(last_error(), "end");
        }
    }
    sleep_ms(SPACE_HOLD_MS);
    match h.close() {
        Ok(()) => Report::ok(Some(mb as i64)),
        Err(e) => Report::step(e, "close"),
    }
}

#[cfg(test)]
mod tests {
    use std::os::windows::ffi::OsStrExt;

    use super::*;

    /// The raised way takes away an `ownerless` folder as `make` makes it, which no other test reaches. Only a raised
    /// process holds the two privileges it needs.
    #[test]
    fn the_raised_way_removes_an_ownerless_folder() {
        if super::super::table::elevated() != Some(true) {
            println!("skipped: the process is not raised");
            return;
        }
        let base = std::env::temp_dir().join(format!("lazymkv-menu-raised-{}", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        // Spelled as Windows names it, since the way compares the path with the folder's own final path.
        let real = std::fs::canonicalize(&base).unwrap();
        let real = real.to_str().unwrap();
        let folder = std::path::Path::new(real.strip_prefix(r"\\?\").unwrap_or(real)).join("ownerless");
        let path: Vec<u16> = folder.as_os_str().encode_wide().collect();
        assert_eq!(make(&path, Made::Ownerless), Report::ok(None));
        assert_eq!(remove_raised(&path), Ok(()));
        assert!(!folder.exists());
        // Tidying only: a scanner may still hold the emptied folder, which says nothing about the way.
        let _ = std::fs::remove_dir(&base);
    }
}
