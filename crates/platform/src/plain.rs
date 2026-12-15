//! The read of a file that something else may have written into (a disc's own program can put files in a session
//! folder): `read_plain` refuses a link, a folder, a file with a second link and a file over a size limit (MB-10).
//! The refusals are fixed words; none carries the content of the path.

use std::fs;
use std::io::{self, Read};
use std::path::Path;

/// The bytes of a plain file that has exactly one link, is not reached through a link or a reparse point as its last
/// part, and is at most `max` bytes. Anything else is an error; nothing is followed. A link in an earlier part of the
/// path is the caller's concern. Def: MB-10. Use: the menu map builder's reads of a session folder.
pub fn read_plain(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let file = open_plain(path, max)?;
    let mut bytes = Vec::new();
    // One byte more than `max` shows a file that grew after its size was looked at.
    file.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(too_large());
    }
    Ok(bytes)
}

/// Whether `path` is a plain file with exactly one link, not reached through a link or a reparse point as its last
/// part, by the same open and checks as `read_plain` and without reading its content or limiting its size. `Ok(false)`
/// for anything `read_plain` refuses by those checks; Err for a failed look or open, such as a missing file. Def:
/// T5-4. Use: `lazymkv-menu`'s check of its own program file.
pub fn is_plain_single(path: &Path) -> io::Result<bool> {
    match open_plain(path, u64::MAX) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
            let text = error.to_string();
            if text == PLAIN_NOT_A_PLAIN_FILE || text == PLAIN_MORE_THAN_ONE_LINK {
                Ok(false)
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}

/// The text of `read_plain`'s refusal of anything but a plain file (an `InvalidInput` error). Def: MB-10.
pub const PLAIN_NOT_A_PLAIN_FILE: &str = "not a plain file";
/// The text of `read_plain`'s refusal of a file with more than one link (an `InvalidInput` error). Def: MB-10.
pub const PLAIN_MORE_THAN_ONE_LINK: &str = "more than one link";
/// The text of `read_plain`'s refusal of a file over its limit (an `InvalidInput` error). Def: MB-10.
pub const PLAIN_TOO_LARGE: &str = "over the size limit";

fn refuse(text: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, text)
}

fn too_large() -> io::Error {
    refuse(PLAIN_TOO_LARGE)
}

/// The file opened, after its own handle has been checked: a plain file, one link, at most `max` bytes. Unix: the
/// path is looked at without following a link, refused unless it is a regular file, opened, and the opened file must
/// be the one looked at (a swap between the two is caught by its device and inode numbers). The open passes
/// `O_NONBLOCK`, so a path swapped for a FIFO in between is opened at once (and then refused as not a regular file)
/// instead of blocking until a writer comes.
#[cfg(unix)]
fn open_plain(path: &Path, max: u64) -> io::Result<fs::File> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    // The ABI value of O_NONBLOCK, since this crate has no libc edge. Any other Unix gets 0: its open can still block
    // on a swapped-in FIFO there.
    #[cfg(target_os = "macos")]
    const O_NONBLOCK: i32 = 0x0004;
    #[cfg(target_os = "linux")]
    const O_NONBLOCK: i32 = 0o4000;
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    const O_NONBLOCK: i32 = 0;
    let before = fs::symlink_metadata(path)?;
    if !before.file_type().is_file() {
        return Err(refuse(PLAIN_NOT_A_PLAIN_FILE));
    }
    let file = fs::OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(path)?;
    let opened = file.metadata()?;
    if !opened.file_type().is_file() || (opened.dev(), opened.ino()) != (before.dev(), before.ino()) {
        return Err(refuse(PLAIN_NOT_A_PLAIN_FILE));
    }
    if opened.nlink() != 1 {
        return Err(refuse(PLAIN_MORE_THAN_ONE_LINK));
    }
    if opened.len() > max {
        return Err(too_large());
    }
    Ok(file)
}

/// The file opened, after its own handle has been checked: the open passes `FILE_FLAG_OPEN_REPARSE_POINT`, so a
/// link or a junction is opened itself, and the handle's attributes then show it. A handle that is not a disk file
/// (`GetFileType`: a named pipe, a console or another device reached by its name) is refused as not a plain file, the
/// counterpart of the Unix side's FIFO guard (FR-12).
#[cfg(windows)]
fn open_plain(path: &Path, max: u64) -> io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, GetFileType, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_TYPE_DISK,
    };
    // winbase.h's FILE_FLAG_OPEN_REPARSE_POINT.
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let file = fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    // SAFETY: the handle belongs to `file`, which is open for the whole call; the call only reads it.
    if unsafe { GetFileType(file.as_raw_handle() as _) } != FILE_TYPE_DISK {
        return Err(refuse(PLAIN_NOT_A_PLAIN_FILE));
    }
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle belongs to `file`, which is open for the whole call, and `info` is a writable record of the
    // type the call fills in.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) != 0 {
        return Err(refuse(PLAIN_NOT_A_PLAIN_FILE));
    }
    if info.nNumberOfLinks != 1 {
        return Err(refuse(PLAIN_MORE_THAN_ONE_LINK));
    }
    if ((u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow)) > max {
        return Err(too_large());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::testsupport::Scratch;

    #[test]
    fn a_second_link_makes_a_file_unreadable() {
        let scratch = Scratch::new("plain-link");
        let dir = &scratch.0;
        let file = dir.join("log.txt");
        fs::write(&file, b"x").unwrap();
        assert_eq!(read_plain(&file, 10).unwrap(), b"x");
        fs::hard_link(&file, dir.join("other")).unwrap();
        assert!(read_plain(&file, 10).is_err());
    }

    #[test]
    fn a_link_as_the_last_part_is_not_followed() {
        let scratch = Scratch::new("plain-symlink");
        let dir = &scratch.0;
        let target = dir.join("target.txt");
        fs::write(&target, b"x").unwrap();
        let link = dir.join("link.txt");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, &link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&target, &link);
        if let Err(error) = made {
            crate::testutil::skip(&format!("a link could not be made ({:?})", error.kind()));
            return;
        }
        assert!(read_plain(&link, 10).is_err());
        assert_eq!(read_plain(&target, 10).unwrap(), b"x");
    }

    #[test]
    fn a_folder_is_not_a_plain_file() {
        let scratch = Scratch::new("plain-folder");
        assert!(read_plain(&scratch.0, 10).is_err());
    }

    #[test]
    fn one_byte_over_the_limit_is_refused() {
        let scratch = Scratch::new("plain-limit");
        let file = scratch.0.join("f");
        fs::write(&file, b"12345").unwrap();
        assert_eq!(read_plain(&file, 5).unwrap(), b"12345");
        assert!(read_plain(&file, 4).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_fifo_is_refused_at_once() {
        let scratch = Scratch::new("plain-fifo");
        let fifo = scratch.0.join("pipe");
        match std::process::Command::new("mkfifo").arg(&fifo).status() {
            Ok(status) if status.success() => {}
            _ => {
                crate::testutil::skip("mkfifo could not make a FIFO");
                return;
            }
        }
        // a FIFO is refused at the first look; the open's own flag is what the swap case relies on
        assert!(read_plain(&fifo, 10).is_err());
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
            assert!(fs::symlink_metadata(&fifo).unwrap().file_type().is_fifo());
            #[cfg(target_os = "macos")]
            let flag = 0x0004;
            #[cfg(target_os = "linux")]
            let flag = 0o4000;
            let file = fs::OpenOptions::new().read(true).custom_flags(flag).open(&fifo).unwrap();
            assert!(!file.metadata().unwrap().file_type().is_file());
        }
    }

    #[cfg(unix)]
    #[test]
    fn is_plain_single_takes_only_a_plain_file_with_one_link() {
        let scratch = Scratch::new("plain-single");
        let dir = &scratch.0;
        let file = dir.join("program");
        fs::write(&file, b"x").unwrap();
        assert!(is_plain_single(&file).unwrap());
        let link = dir.join("link");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert!(!is_plain_single(&link).unwrap());
        assert!(!is_plain_single(dir).unwrap());
        fs::hard_link(&file, dir.join("second")).unwrap();
        assert!(!is_plain_single(&file).unwrap());
        assert!(is_plain_single(&dir.join("absent")).is_err());
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let scratch = Scratch::new("plain-missing");
        assert!(read_plain(&scratch.0.join("none"), 10).is_err());
    }
}
