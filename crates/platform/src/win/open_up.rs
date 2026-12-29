//! Opening up a menu session's folder tree (agent mode): a disc's program can give a folder it makes an access list
//! that keeps the user out, and the user who owns such a folder can give it another list and then remove it. Every
//! folder is opened by its one name relative to the open handle of the folder above, never through a link, so that no
//! change can reach anything outside the tree. A folder's names are read by its path, and only as names: what one
//! stands for is decided by the handle it opens.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{NtOpenFile, FILE_DIRECTORY_FILE, FILE_OPEN_REPARSE_POINT};
use windows_sys::Win32::Foundation::{
    RtlNtStatusToDosError, ERROR_ACCESS_DENIED, ERROR_DIRECTORY, ERROR_INVALID_NAME, HANDLE, OBJ_CASE_INSENSITIVE,
    UNICODE_STRING, WIN32_ERROR,
};
use windows_sys::Win32::Security::{SetKernelObjectSecurity, DACL_SECURITY_INFORMATION};
use windows_sys::Win32::Storage::FileSystem::{
    FileDispositionInfoEx, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_FLAG_DELETE,
    FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO_EX,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, WRITE_DAC,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

use super::folder::is_real_folder;
use super::host::owned;
use super::{own_token, Descriptor};

/// `crate::open_up_folders`.
pub(crate) fn open_up_folders(base: &Path, names: &[&str]) -> io::Result<()> {
    let (last, above) = names.split_last().ok_or_else(|| windows_error(ERROR_INVALID_NAME))?;
    // The user's own every right. The administrators and the system keep theirs, so that what cannot be removed here
    // can still be removed by a raised program of another account.
    let user = own_token()?.user_sid;
    let list = Descriptor::from_sddl(&format!("D:P(A;;FA;;;{user})(A;;FA;;;BA)(A;;FA;;;SY)"))?;
    let mut parent =
        OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(base)?;
    // The folders are listed by a path that starts with `\\?\`: in any other, Windows takes a dot or a space off the
    // end of a name, and the folder listed would not be the one opened.
    let mut path = fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    for name in above {
        parent = real_folder(&parent, OsStr::new(name), FILE_READ_ATTRIBUTES)?;
        path.push(name);
    }
    let top = opened_up(&parent, OsStr::new(last), &list)?;
    path.push(last);
    // The folders from the top down to the one at `path`, each with the names of those in it that are still to be
    // opened up. No function calls itself for them: a program decides how deep they go.
    let mut open = vec![(top, folders_in(&path))];
    while let Some((folder, below)) = open.last_mut() {
        let Some(name) = below.pop() else {
            open.pop();
            path.pop();
            continue;
        };
        // One that stays shut is left to the removal, which says so.
        if let Ok(child) = opened_up(folder, &name, &list) {
            path.push(&name);
            open.push((child, folders_in(&path)));
        }
    }
    Ok(())
}

/// The names of the folders in the folder at `path`, without the links; those that can be read.
fn folders_in(path: &Path) -> Vec<OsString> {
    let Ok(entries) = fs::read_dir(path) else { return Vec::new() };
    let entries = entries.map_while(Result::ok);
    entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())).map(|entry| entry.file_name()).collect()
}

/// The folder `name` of the folder `parent`, with the list `list` in place of its own. One whose list may not be
/// changed is removed if it is empty; the error is the refusal, also then.
fn opened_up(parent: &File, name: &OsStr, list: &Descriptor) -> io::Result<File> {
    let folder = match real_folder(parent, name, WRITE_DAC | FILE_READ_ATTRIBUTES) {
        Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
            // One that holds something stays.
            let _ = remove_empty(parent, name);
            return Err(error);
        }
        opened => opened?,
    };
    // SAFETY: the handle is open with WRITE_DAC; `list` holds a valid descriptor with a list, which outlives the call.
    // The call writes this one folder's list and passes nothing on to what is in it.
    if unsafe { SetKernelObjectSecurity(folder.as_raw_handle(), DACL_SECURITY_INFORMATION, list.as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(folder)
}

/// Removes the folder `name` of the folder `parent`, or the link of that name itself, when it is empty. The right to
/// delete comes from the folder above, whatever the folder's own list says.
fn remove_empty(parent: &File, name: &OsStr) -> io::Result<()> {
    let folder = open(parent, name, DELETE)?;
    let gone = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_FLAG_DELETE
            | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
            | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
    };
    // SAFETY: the handle is open with DELETE; `gone` is the structure that FileDispositionInfoEx reads, and the length
    // passed is its size.
    let done = unsafe {
        SetFileInformationByHandle(
            folder.as_raw_handle(),
            FileDispositionInfoEx,
            (&gone as *const FILE_DISPOSITION_INFO_EX).cast(),
            size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// `open`, refused with `ERROR_DIRECTORY` for a link or a junction. `access` holds `FILE_READ_ATTRIBUTES`.
fn real_folder(parent: &File, name: &OsStr, access: u32) -> io::Result<File> {
    let folder = open(parent, name, access)?;
    if !is_real_folder(&folder.metadata()?) {
        return Err(windows_error(ERROR_DIRECTORY));
    }
    Ok(folder)
}

/// Opens the folder `name` of the folder `parent` for `access` and nothing else. A link of that name is itself opened,
/// not what it leads to; a file is refused. `CreateFileW` would also ask for the right to wait for the folder, which a
/// list can deny while its owner may still change it.
fn open(parent: &File, name: &OsStr, access: u32) -> io::Result<File> {
    let mut units: Vec<u16> = name.encode_wide().collect();
    let bytes = u16::try_from(units.len() * 2).map_err(|_| windows_error(ERROR_INVALID_NAME))?;
    // One name: no path, no stream, and not the empty name, which would stand for `parent` itself.
    let separators = [0, u16::from(b'\\'), u16::from(b'/'), u16::from(b':')];
    if units.is_empty() || name == "." || name == ".." || units.iter().any(|unit| separators.contains(unit)) {
        return Err(windows_error(ERROR_INVALID_NAME));
    }
    let object = UNICODE_STRING { Length: bytes, MaximumLength: bytes, Buffer: units.as_mut_ptr() };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent.as_raw_handle(),
        ObjectName: &object,
        Attributes: OBJ_CASE_INSENSITIVE,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let mut answer = IO_STATUS_BLOCK::default();
    let mut raw: HANDLE = null_mut();
    // SAFETY: `attributes`, the counted string it points at and that string's units outlive the call; `parent` is an
    // open handle; the call writes the new handle to `raw` and its status to `answer`. The handle is not inherited.
    let status = unsafe {
        NtOpenFile(
            &mut raw,
            access,
            &attributes,
            &mut answer,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            FILE_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT,
        )
    };
    if status < 0 {
        // SAFETY: the call maps a status code to an error code and touches nothing else.
        return Err(windows_error(unsafe { RtlNtStatusToDosError(status) }));
    }
    Ok(File::from(owned(raw)?))
}

/// The error with the Windows error number `code`.
fn windows_error(code: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::process::Command;

    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    use super::*;
    use crate::win::read_path;
    use crate::win::resist::{as_ordinary_user, resist, Resists};

    /// A junction at `at` to the folder `target`. `mklink` reads a forward slash in a path as the start of a switch, so
    /// the path is put together again from its parts.
    fn junction(at: &Path, target: &Path) {
        let at: PathBuf = at.components().collect();
        let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(target).output().unwrap();
        assert!(made.status.success(), "mklink /J failed");
    }

    /// The Windows error number of a call that must have failed.
    fn number(result: io::Result<()>) -> u32 {
        result.expect_err("the call must fail").raw_os_error().expect("a Windows error number") as u32
    }

    /// A folder beside `run`, which holds the folder `e001` with one file.
    fn outside(scratch: &Scratch) -> PathBuf {
        scratch.write("outside/e001/x.txt", "outside");
        scratch.0.join("outside")
    }

    #[test]
    fn every_folder_that_the_user_owns_opens_up() {
        let scratch = Scratch::new("open-up");
        let run = scratch.0.join("run");
        as_ordinary_user(|| {
            for resists in [Resists::Listing, Resists::Everything] {
                scratch.write("run/j1/a/e001/outer/inner/f.txt", "left");
                let session = run.join("j1/a/e001");
                resist(&session.join("outer/inner"), resists);
                resist(&session.join("outer"), resists);
                let shut = fs::read_dir(session.join("outer")).map(|_| ()).expect_err("the list keeps the user out");
                assert_eq!(shut.raw_os_error(), Some(ERROR_ACCESS_DENIED as i32), "{resists:?}");
                open_up_folders(&run, &["j1", "a", "e001"]).unwrap();
                assert_eq!(fs::read(session.join("outer/inner/f.txt")).unwrap(), b"left", "{resists:?}");
                fs::remove_dir_all(&session).unwrap();
            }
        });
    }

    /// Windows takes a dot off the end of a name in an ordinary path, and not in one that starts with `\\?\`. So a
    /// program can make a folder that an ordinary path does not reach, here beside the one that it does reach.
    #[test]
    fn a_folder_below_a_name_that_ends_in_a_dot_opens_up_too() {
        let scratch = Scratch::new("open-up-dot");
        let run = scratch.0.join("run");
        scratch.write("run/e001/dots/f.txt", "left");
        let session = fs::canonicalize(&run).unwrap().join("e001");
        let shut = session.join("dots.").join("shut");
        as_ordinary_user(|| {
            fs::create_dir_all(&shut).unwrap();
            fs::write(shut.join("f.txt"), "left").unwrap();
            resist(&shut, Resists::Listing);
            fs::read_dir(&shut).map(|_| ()).expect_err("the list keeps the user out");
            open_up_folders(&run, &["e001"]).unwrap();
            assert_eq!(fs::read_dir(&shut).map(|entries| entries.count()).ok(), Some(1), "the folder is open");
            fs::remove_dir_all(&session).unwrap();
        });
    }

    #[test]
    fn a_folder_without_an_owner_goes_when_it_is_empty_and_else_stays() {
        let scratch = Scratch::new("open-up-ownerless");
        let run = scratch.0.join("run");
        as_ordinary_user(|| {
            for resists in [Resists::ListingOwnerless, Resists::EverythingOwnerless] {
                let session = run.join("e001");
                scratch.write("run/e001/full/f.txt", "left");
                fs::create_dir(session.join("empty")).unwrap();
                for name in ["full", "empty"] {
                    resist(&session.join(name), resists);
                }
                open_up_folders(&run, &["e001"]).unwrap();
                assert!(fs::symlink_metadata(session.join("empty")).is_err(), "{resists:?}: the empty folder is gone");
                assert!(fs::symlink_metadata(session.join("full")).is_ok(), "{resists:?}: the other is there");
                // What is in it can still be deleted by whoever knows its name.
                fs::remove_file(session.join("full/f.txt")).unwrap();
                open_up_folders(&run, &["e001"]).unwrap();
                fs::remove_dir(&session).unwrap();
            }
        });
    }

    #[test]
    fn a_link_or_a_file_in_the_folders_place_is_refused() {
        let scratch = Scratch::new("open-up-link");
        let (run, outside) = (scratch.0.join("run"), outside(&scratch));
        scratch.write("run/file", "a file");
        junction(&run.join("e001"), &outside);
        junction(&run.join("a"), &outside);
        let lists = || [&outside, &outside.join("e001"), &run.join("file")].map(|path| read_path(path).unwrap());
        let before = lists();
        as_ordinary_user(|| {
            assert_eq!(number(open_up_folders(&run, &["e001"])), ERROR_DIRECTORY);
            assert_eq!(number(open_up_folders(&run, &["file"])), ERROR_DIRECTORY);
            // A real folder, but behind a junction.
            assert_eq!(number(open_up_folders(&run, &["a", "e001"])), ERROR_DIRECTORY);
        });
        assert!(lists() == before, "no list was changed");
    }

    #[test]
    fn a_name_that_is_not_one_name_is_refused() {
        let scratch = Scratch::new("open-up-names");
        let run = scratch.0.join("run");
        scratch.write("run/j1/e001/f.txt", "left");
        let lists = || [&run, &run.join("j1"), &run.join("j1/e001")].map(|path| read_path(path).unwrap());
        let before = lists();
        let refused: [&[&str]; 8] =
            [&[], &[""], &["j1", ""], &["."], &["j1", ".."], &["j1\\e001"], &["j1/e001"], &["j1:e001"]];
        for names in refused {
            assert_eq!(number(open_up_folders(&run, names)), ERROR_INVALID_NAME, "{names:?}");
        }
        assert!(lists() == before, "no list was changed");
    }

    #[test]
    fn a_junction_below_the_folder_is_not_followed_and_a_file_keeps_its_list() {
        let scratch = Scratch::new("open-up-below");
        let (run, outside) = (scratch.0.join("run"), outside(&scratch));
        scratch.write("run/e001/shut/f.txt", "left");
        let shut = run.join("e001/shut");
        junction(&shut.join("link"), &outside);
        fs::hard_link(outside.join("e001/x.txt"), shut.join("second-name.txt")).unwrap();
        let of = |path: &Path| read_path(path).unwrap();
        let before = [&outside, &outside.join("e001"), &outside.join("e001/x.txt")].map(|path| of(path));
        as_ordinary_user(|| {
            resist(&shut, Resists::Listing);
            fs::read_dir(&shut).map(|_| ()).expect_err("the list keeps the user out");
            open_up_folders(&run, &["e001"]).unwrap();
            assert_eq!(fs::read_dir(&shut).unwrap().count(), 3, "the folder itself is open");
        });
        let after = [&outside, &outside.join("e001"), &outside.join("e001/x.txt")].map(|path| of(path));
        assert!(after == before, "nothing outside was changed");
    }
}
