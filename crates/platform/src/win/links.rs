//! Web addresses the desktop app opens (its design, parts 6 and 7.1). The app has raised rights and the browser must
//! not get them, so explorer.exe opens the address, started with the user's ordinary rights.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use super::folder::windows_folder;
use super::pass_front_on;
use super::user_start::{invalid, start_lowered};
use crate::links::link_allowed;
use crate::{UserSpawn, UserStartError};

/// Opens the web address `url` in the user's browser. Nothing but what `link_allowed` allows is opened; the refusal is
/// an `Os` error of kind `InvalidInput`. explorer.exe is the one of the Windows folder, as Windows itself names it. It
/// is started as `DesktopStarter` starts a program, but in no Job Object, so the browser stays when the app ends. It
/// returns once explorer.exe runs; whether a page came up is not known. It first passes the front on
/// (`pass_front_on`), or the browser would open behind this program's window. That works while this program has the
/// front, as after a click in its window.
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub fn open_link(url: &str) -> Result<(), UserStartError> {
    if !link_allowed(url) {
        return Err(invalid("not a plain web address"));
    }
    let folder = windows_folder().ok_or_else(|| invalid("the Windows folder is not known"))?;
    let folder = PathBuf::from(OsString::from_wide(&folder));
    let spawn = UserSpawn {
        program: folder.join("explorer.exe"),
        args: vec![url.to_string()],
        env: Vec::new(),
        cwd: folder,
    };
    pass_front_on();
    start_lowered(&spawn, |_| Ok(())).map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    /// An address that is allowed is not tried here: it would open a browser on a PC with a desktop.
    #[test]
    fn an_address_that_is_not_allowed_starts_nothing() {
        for bad in ["http://a.b", "file:///C:/Windows/notepad.exe", r"C:\Windows\notepad.exe"] {
            match open_link(bad) {
                Err(UserStartError::Os(error)) => assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{bad}"),
                other => panic!("{bad}: {other:?}"),
            }
        }
    }

    #[test]
    fn the_windows_folder_holds_the_explorer() {
        let folder = PathBuf::from(OsString::from_wide(&windows_folder().expect("Windows names its folder")));
        assert!(folder.join("explorer.exe").is_file(), "{}", folder.display());
    }
}
