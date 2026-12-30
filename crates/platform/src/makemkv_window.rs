//! Two things the app's guided set-up reads from a path's text alone: where MakeMKV's window is, and what a path on a
//! network drive is called on its share. Compiled and tested on every system, where `Path` may not know `\`.
//! `win::open_makemkv` opens the window, and `win::network_drive` looks up the share.

use std::path::PathBuf;

use lazymkv_core::naming::join;
use lazymkv_core::settings::is_absolute_root;

use crate::shares::root_letter;

/// The file names of MakeMKV's command-line program.
const CONSOLES: [&str; 2] = ["makemkvcon64.exe", "makemkvcon.exe"];
/// The file name of MakeMKV's program with the window.
pub(crate) const WINDOW: &str = "makemkv.exe";

/// The program with MakeMKV's window that belongs to `console`, the full path of its command-line program: both are in
/// one folder. None when `console` is another program or no full path. Whether the file is there is not looked at.
/// Def: the app's set-up, task 4. Use: the same, task 9.
pub fn window_beside(console: &str) -> Option<PathBuf> {
    let (folder, name) = console.split_at(console.rfind(['\\', '/'])? + 1);
    let known = CONSOLES.iter().any(|known| name.eq_ignore_ascii_case(known));
    (known && is_absolute_root(console)).then(|| PathBuf::from(format!("{folder}{WINDOW}")))
}

/// The upper-case letter of the drive that `path` is on, also for a path that is only the drive (`Z:`). None for a
/// share, for a path that begins at the drive's current folder (`Z:Movies`), and for any other text.
/// Def: the app's set-up, task 4. Use: the same, task 9.
pub fn drive_letter(path: &str) -> Option<char> {
    root_letter(&format!(r"{path}\"))
}

/// `path`, which is on a drive (`drive_letter`), as a path below `share`, the name that the drive stands for. A path
/// that is only the drive gives `share` itself. Def: the app's set-up, task 4. Use: the same, task 9.
pub fn on_share(path: &str, share: &str) -> String {
    let below = path.split_once(':').map_or(path, |(_, below)| below);
    let parts: Vec<String> = below.split(['\\', '/']).filter(|part| !part.is_empty()).map(String::from).collect();
    join(share, &parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_beside_the_program() {
        for (console, window) in [
            (r"C:\Program Files (x86)\MakeMKV\makemkvcon64.exe", r"C:\Program Files (x86)\MakeMKV\makemkv.exe"),
            (r"D:\Tools\MakeMKVCon.EXE", r"D:\Tools\makemkv.exe"),
            (r"\\homeserver\tools\MAKEMKVCON64.EXE", r"\\homeserver\tools\makemkv.exe"),
            ("C:/Tools/makemkvcon.exe", "C:/Tools/makemkv.exe"),
            (r"C:\makemkvcon.exe", r"C:\makemkv.exe"),
        ] {
            assert_eq!(window_beside(console), Some(PathBuf::from(window)), "{console}");
        }
        for other in [
            "makemkvcon64.exe",
            "",
            r"Tools\makemkvcon64.exe",
            "C:makemkvcon64.exe",
            r"C:\Tools\",
            r"C:\Tools\makemkvcon64",
            r"C:\Tools\makemkv.exe",
            r"C:\Tools\my makemkvcon64.exe",
            r"C:\makemkvcon64.exe\other.exe",
        ] {
            assert_eq!(window_beside(other), None, "{other}");
        }
    }

    #[test]
    fn a_drive_letter_is_read_from_a_path() {
        for path in [r"Z:\Movies", r"z:\Movies", "Z:/Movies", r"Z:\", "Z:/", "Z:", "z:"] {
            assert_eq!(drive_letter(path), Some('Z'), "{path}");
        }
        for other in [
            "Z",
            "",
            ":",
            "Z:Movies",
            "ZZ:",
            r"1:\Movies",
            r"É:\Movies",
            r" Z:\Movies",
            r"\\homeserver\media\Movies",
            "//homeserver/media",
            r"\\?\Z:\Movies",
            "/srv/media",
        ] {
            assert_eq!(drive_letter(other), None, "{other}");
        }
    }

    #[test]
    fn a_path_on_a_drive_becomes_one_on_its_share() {
        let share = r"\\homeserver\media";
        for (path, full) in [
            (r"Z:\Movies", r"\\homeserver\media\Movies"),
            (r"z:\Movies\New ones", r"\\homeserver\media\Movies\New ones"),
            ("Z:/Movies/New ones", r"\\homeserver\media\Movies\New ones"),
            (r"Z:\Movies\", r"\\homeserver\media\Movies"),
            (r"Z:\Ä: 1", r"\\homeserver\media\Ä: 1"),
            (r"Z:\", share),
            ("Z:/", share),
            ("Z:", share),
        ] {
            assert_eq!(on_share(path, share), full, "{path}");
        }
        // A drive can stand for a folder of the share too, and its name can end in a separator.
        assert_eq!(on_share(r"Z:\Movies", r"\\homeserver\media\films"), r"\\homeserver\media\films\Movies");
        assert_eq!(on_share(r"Z:\Movies", r"\\homeserver\media\"), r"\\homeserver\media\Movies");
    }
}
