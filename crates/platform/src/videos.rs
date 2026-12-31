//! Which paths of videos are opened in the user's own player (RP-R20). The path comes from the engine's document and is
//! read as text by Windows' rules on every system: `std::path` follows the rules of the system it runs on.

/// What a video's file name ends in, in lower case. Windows looks at the ending to pick the program, so nothing else
/// is opened.
const ENDINGS: [&str; 2] = [".mkv", ".m2ts"];
/// What Windows allows in no file name, besides the two slashes and the control characters.
const NOT_IN_A_NAME: [char; 7] = ['<', '>', ':', '"', '|', '?', '*'];

/// `path` as Windows writes it, with backslashes; None for one that is not opened. Opened is a whole path, from a
/// drive's letter or from a server and its share, to a file that ends as a video does, in either case of letters. A
/// path holding a control character, or a part that Windows would not take as the name it is, is not: nothing is
/// trimmed or resolved, so what is opened is what was read.
pub fn video_path(path: &str) -> Option<String> {
    if path.chars().any(char::is_control) {
        return None;
    }
    let path = path.replace('/', "\\");
    // The names after what says where the path starts, and how many of them a whole path has at the least.
    let (names, least) = match path.as_bytes() {
        [b'\\', b'\\', ..] => (&path[2..], 3),
        [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic() => (&path[3..], 1),
        _ => return None,
    };
    let names: Vec<&str> = names.split('\\').collect();
    if names.len() < least || !names.iter().all(|name| is_a_name(name)) {
        return None;
    }
    let file = names.last()?.to_ascii_lowercase();
    ENDINGS.iter().any(|ending| file.ends_with(ending)).then_some(path)
}

/// Whether Windows takes `name` as it stands. One that ends in a space or a dot loses it, which covers `.` and `..`
/// too; `?` and `.` as a server are how a path to a device begins.
fn is_a_name(name: &str) -> bool {
    !name.is_empty() && !name.ends_with([' ', '.']) && !name.contains(NOT_IN_A_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_path_of_a_video_is_opened() {
        let taken = [
            (r"D:\a\b.mkv", r"D:\a\b.mkv"),
            (r"\\homeserver\media\x, y & é.MKV", r"\\homeserver\media\x, y & é.MKV"),
            ("//homeserver/media/a/00003.m2ts", r"\\homeserver\media\a\00003.m2ts"),
            (
                r"d:/Paper Lighthouse (2001)/100% ^ [x] {y};='~!$.M2TS",
                r"d:\Paper Lighthouse (2001)\100% ^ [x] {y};='~!$.M2TS",
            ),
            (r"\\homeserver\media$\Бумажный маяк\灯台 🎬.mkv", r"\\homeserver\media$\Бумажный маяк\灯台 🎬.mkv"),
            (r"D:\b.mkv", r"D:\b.mkv"),
            (r"\\homeserver\media\b.mkv", r"\\homeserver\media\b.mkv"),
        ];
        for (path, written) in taken {
            assert_eq!(video_path(path).as_deref(), Some(written), "{path:?}");
        }
        let refused = [
            // Not whole.
            "",
            "b.mkv",
            r"a\b.mkv",
            r"\a\b.mkv",
            "D:b.mkv",
            "1:\\b.mkv",
            "é:\\b.mkv",
            r"\\homeserver\b.mkv",
            r"\\b.mkv",
            r"\\\media\b.mkv",
            r"\\homeserver\\b.mkv",
            r"\\\homeserver\media\b.mkv",
            "https://a.b/c.mkv",
            "file:///D:/a.mkv",
            // Parts that are not a name.
            r"D:\a\..\b.mkv",
            r"D:\a\.\b.mkv",
            r"D:\a\\b.mkv",
            "D:\\a\\b.mkv\\",
            r"D:\a \b.mkv",
            r"D:\a.\b.mkv",
            r"\\homeserver.\media\b.mkv",
            r"\\homeserver\media \b.mkv",
            "D:\\a\\b.mkv ",
            "D:\\a\\b.mkv.",
            // Not a video.
            r"D:\a\b.exe",
            r"D:\a\b.mkv.exe",
            r"D:\a\bmkv",
            r"D:\a.mkv\b",
            // What no file name holds.
            r"D:\a\b.mkv:x",
            r"D:\a\b.exe:x.mkv",
            r"D:\a:b\c.mkv",
            r"\\homeserver:80\media\b.mkv",
            r"\\?\D:\a.mkv",
            r"\\.\C:\a.mkv",
            "D:\\a\\\"b.mkv",
            "\"D:\\a\\b.mkv\"",
            r"D:\a\<b.mkv",
            r"D:\a\>b.mkv",
            r"D:\a\|b.mkv",
            r"D:\a\?.mkv",
            r"D:\a\*.mkv",
            "D:\\a\n\\b.mkv",
            "D:\\a\\b\r.mkv",
            "D:\\a\\b\t.mkv",
            "D:\\a\\b\0.mkv",
            "D:\\a\\b.mkv\0",
            "D:\\a\\b\u{7f}.mkv",
            "D:\\a\\b\u{85}.mkv",
        ];
        for path in refused {
            assert_eq!(video_path(path), None, "{path:?}");
        }
    }
}
