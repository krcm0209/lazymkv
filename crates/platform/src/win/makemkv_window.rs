//! MakeMKV's window, which the desktop app opens for its user. The app has raised rights and the window must not get
//! them: a key typed there is to be the user's own.

use std::io;
use std::path::Path;

use super::user_start::{invalid, open_lowered};
use crate::makemkv_window::WINDOW;
use crate::UserStartError;

/// Opens MakeMKV's window. `program` is the full path of its makemkv.exe, as `window_beside` gives it. Any other file
/// name is refused with an `Os` error of kind `InvalidInput`, and a file that is not there with `NotFound`. The window
/// stays when the app ends. Def: the app's set-up, task 4. Use: the same, task 15.
pub fn open_makemkv(program: &Path) -> Result<(), UserStartError> {
    check(program)?;
    open_lowered(program, Vec::new())
}

/// The two refusals of `open_makemkv`.
fn check(program: &Path) -> Result<(), UserStartError> {
    if !program.file_name().is_some_and(|name| name.eq_ignore_ascii_case(WINDOW)) {
        return Err(invalid("not the program with MakeMKV's window"));
    }
    if !program.is_file() {
        return Err(UserStartError::Os(io::ErrorKind::NotFound.into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    use super::*;

    /// What `open_makemkv` answers for a program that it refuses. One that is allowed is not tried here: it would open
    /// a window on a PC with a desktop.
    fn refusal(program: &Path) -> io::ErrorKind {
        match open_makemkv(program) {
            Err(UserStartError::Os(error)) => error.kind(),
            other => panic!("{}: {other:?}", program.display()),
        }
    }

    #[test]
    fn another_program_is_not_started() {
        let scratch = Scratch::new("makemkv-window");
        for name in ["makemkvcon64.exe", "makemkv.exe.cmd", "makemkv"] {
            assert_eq!(refusal(&scratch.write_path(name, "")), io::ErrorKind::InvalidInput, "{name}");
        }
        assert_eq!(refusal(Path::new("")), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_window_that_is_not_there_is_not_started() {
        let scratch = Scratch::new("makemkv-window");
        let program = scratch.0.join("makemkv.exe");
        assert_eq!(refusal(&program), io::ErrorKind::NotFound);
        std::fs::create_dir(&program).unwrap();
        assert_eq!(refusal(&program), io::ErrorKind::NotFound, "a folder of that name");
    }

    #[test]
    fn makemkvs_window_is_known_in_any_case() {
        let scratch = Scratch::new("makemkv-window");
        for name in ["makemkv.exe", "MakeMKV.EXE"] {
            let checked = check(&scratch.write_path(name, ""));
            assert!(checked.is_ok(), "{name}: {checked:?}");
        }
    }
}
