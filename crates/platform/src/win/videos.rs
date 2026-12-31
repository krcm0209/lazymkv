//! The videos that the desktop app opens (the review page's design, part 8.2; RP-R20): in the user's own player, or
//! shown in their folder. The app has raised rights and the player must not get them, so explorer.exe does both,
//! started with the user's ordinary rights as in `links`.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::{fs, io};

use super::folder::windows_folder;
use super::pass_front_on;
use super::user_start::{invalid, start_lowered_line};
use crate::cmdline::{explorer_line, InExplorer};
use crate::videos::video_path;
use crate::{UserSpawn, UserStartError};

/// Opens the video at `path` in the program that the user has for its kind. A path that `video_path` does not give is
/// refused with an `Os` error of kind `InvalidInput`, and a file that is not there with one of kind `NotFound`; then
/// nothing is started. It waits for the drive or the share to say whether the file is there, which takes a share that
/// sleeps half a minute. It returns once explorer.exe runs: whether a player came up is not known.
/// Def: the review page of a movie, task 13. Use: the same.
pub fn open_video(path: &str) -> Result<(), UserStartError> {
    in_explorer(path, InExplorer::Open)
}

/// Shows the video at `path` in its folder, in a window of Explorer. The refusals and the wait are those of
/// `open_video`. Explorer marks the file there, but not in a folder that it shows for the first time.
/// Def: the review page of a movie, task 13. Use: the same.
pub fn show_in_folder(path: &str) -> Result<(), UserStartError> {
    in_explorer(path, InExplorer::ShowInFolder)
}

fn in_explorer(path: &str, how: InExplorer) -> Result<(), UserStartError> {
    let (spawn, line) = ready(path, how)?;
    pass_front_on();
    start_lowered_line(&spawn, &line, |_| Ok(())).map(|_| ())
}

/// What `start_lowered_line` takes for `path`: the explorer.exe of the Windows folder, as Windows itself names that,
/// and its whole command line. The path in it is the one that `video_path` gave.
fn ready(path: &str, how: InExplorer) -> Result<(UserSpawn, String), UserStartError> {
    let path = video_path(path).ok_or_else(|| invalid("not the whole path of a video"))?;
    // Without its file Explorer opens some other folder and says nothing. Only this answer stops it: this program may
    // lack the sign-in to a share that the user has, and then Explorer can open what is refused here.
    match fs::metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(UserStartError::Os(error)),
        _ => {}
    }
    let folder = windows_folder().ok_or_else(|| invalid("the Windows folder is not known"))?;
    let folder = PathBuf::from(OsString::from_wide(&folder));
    let explorer = folder.join("explorer.exe");
    let program = explorer.to_str().ok_or_else(|| invalid("the Windows folder is not Unicode"))?;
    let line = explorer_line(program, &path, how).map_err(invalid)?;
    Ok((UserSpawn { program: explorer, args: Vec::new(), env: Vec::new(), cwd: folder }, line))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kind of the error with which `path` is refused, for playing and for showing it. Nothing was started then.
    /// No test gives a path that is not refused: it would open a window on a PC with a desktop.
    fn refusals(path: &str) -> [io::ErrorKind; 2] {
        [open_video as fn(&str) -> _, show_in_folder].map(|starts| match starts(path) {
            Err(UserStartError::Os(error)) => error.kind(),
            other => panic!("{path}: {other:?}"),
        })
    }

    /// A folder of the test's own.
    fn folder(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("lazymkv-videos-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_refused_path_starts_nothing() {
        for bad in [
            "",
            r"C:\Windows",
            r"C:\Windows\notepad.exe",
            r"C:\Windows\..\a.mkv",
            "C:\\a.mkv\" \"C:\\Windows\\notepad.exe",
            "https://a.b/c.mkv",
            r"\\.\C:\a.mkv",
        ] {
            assert_eq!(refusals(bad), [io::ErrorKind::InvalidInput; 2], "{bad}");
        }
    }

    /// With either kind of slash, and where the folder is gone too.
    #[test]
    fn a_video_that_is_gone_starts_nothing() {
        let folder = folder("gone");
        let gone = folder.join("a.mkv").to_str().unwrap().to_string();
        assert_eq!(refusals(&gone), [io::ErrorKind::NotFound; 2]);
        assert_eq!(refusals(&gone.replace('\\', "/")), [io::ErrorKind::NotFound; 2]);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(refusals(&gone), [io::ErrorKind::NotFound; 2]);
    }

    /// Explorer takes a slash for the start of a switch, so it gets what `video_path` made of the path.
    #[test]
    fn explorer_gets_the_path_that_was_checked() {
        let folder = folder("a, b & é");
        let video = folder.join("Paper Lighthouse, 1 & 2.mkv");
        fs::write(&video, "").unwrap();
        let path = video.to_str().unwrap();
        for given in [path.to_string(), path.replace('\\', "/")] {
            for (how, before) in [(InExplorer::Open, ""), (InExplorer::ShowInFolder, "/select,")] {
                let (spawn, line) = ready(&given, how).unwrap();
                assert!(spawn.program.is_file(), "{}", spawn.program.display());
                assert_eq!(line, format!("\"{}\" {before}\"{path}\"", spawn.program.display()));
            }
        }
        fs::remove_dir_all(&folder).unwrap();
    }
}
