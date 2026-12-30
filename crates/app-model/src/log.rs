//! The app's small log: this run's `app.log` and the last run's `app.previous.log`, one line for each entry. A run
//! whose `app.log` reaches 2 MB turns it over into `app.previous.log` and goes on in a new one.

use std::fs;
use std::path::{Path, PathBuf};

use lazymkv_platform::append_rotated;

/// The log that is being written.
const LOG: &str = "app.log";
/// The one before it.
const PREVIOUS: &str = "app.previous.log";
/// The size at which `app.log` is turned over.
const LIMIT: u64 = 2_000_000;

/// The app's log in one folder. Each entry opens the file, appends and closes it, with no lock and no kept handle, so
/// that a panic hook can use it.
///
/// Every failure is swallowed on purpose: a log must never stop the app. Callers put no title and no path into it.
#[derive(Debug, Clone)]
pub struct AppLog {
    file: PathBuf,
}

impl AppLog {
    /// Keeps the last run's log and begins a new one in `folder`, which is not made here. `now` is the caller's time,
    /// written as it is.
    pub fn start(folder: &Path, now: &str) -> AppLog {
        let log = AppLog { file: folder.join(LOG) };
        // Fails when there is no last log. If it fails for another reason, the entries follow the old ones.
        let _ = fs::rename(&log.file, folder.join(PREVIOUS));
        log.line(now, "started");
        log
    }

    /// Adds `now` and `text` as one line; line breaks in `text` become spaces. A log of 2 MB or more becomes
    /// `app.previous.log` first.
    pub fn line(&self, now: &str, text: &str) {
        let text = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
        let entry = format!("{now} {text}\n");
        let _ = append_rotated(&self.file, &self.file.with_file_name(PREVIOUS), LIMIT, entry.as_bytes());
    }
}

/// The entry for a crash at this file and line of the source: without the file's folder, which can name the user of the
/// PC that built the program, and without the crash's own text, which can hold anything.
pub fn crash(place: Option<(&str, u32)>) -> String {
    match place {
        Some((file, line)) => format!("crashed at {}:{line}", file.rsplit(['/', '\\']).next().unwrap_or(file)),
        None => "crashed".to_string(),
    }
}

/// The entry for a window that did not open, with GPUI's reason for it. Of the reason only Windows' error code is kept,
/// `0x` and eight more digits. The rest can hold anything, also a path (Ruling SH-E45).
pub fn window_failed(reason: &str) -> String {
    let code = reason.split("0x").skip(1).find_map(|rest| {
        let digits = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
        (digits == 8).then(|| &rest[..digits])
    });
    match code {
        Some(code) => format!("window failed: 0x{code}"),
        None => "window failed".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;

    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lazymkv-app-model-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_new_log_keeps_the_last_one() {
        let dir = folder("keeps");
        fs::create_dir_all(&dir).unwrap();
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();

        AppLog::start(&dir, "t1").line("t2", "a");
        AppLog::start(&dir, "t3").line("t4", "b");
        assert_eq!(read("app.log"), "t3 started\nt4 b\n");
        assert_eq!(read("app.previous.log"), "t1 started\nt2 a\n");

        AppLog::start(&dir, "t5");
        assert_eq!(read("app.previous.log"), "t3 started\nt4 b\n", "the older one is replaced");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A folder in the place of the last run's log lets nothing be moved there.
    #[test]
    fn a_log_that_cannot_be_kept_aside_is_continued() {
        let dir = folder("continued");
        fs::create_dir_all(dir.join("app.previous.log").join("in the way")).unwrap();
        AppLog::start(&dir, "t1").line("t2", "a");
        AppLog::start(&dir, "t3").line("t4", "b");
        assert_eq!(fs::read_to_string(dir.join("app.log")).unwrap(), "t1 started\nt2 a\nt3 started\nt4 b\n");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_full_log_is_kept_aside() {
        let dir = folder("full");
        fs::create_dir_all(&dir).unwrap();
        let log = AppLog::start(&dir, "t1");
        let file = OpenOptions::new().write(true).open(dir.join("app.log")).unwrap();
        file.set_len(1_999_999).unwrap();
        log.line("t2", "fits");
        assert!(!dir.join("app.previous.log").exists());
        log.line("t3", "new");
        assert_eq!(fs::read_to_string(dir.join("app.log")).unwrap(), "t3 new\n");
        let kept = fs::metadata(dir.join("app.previous.log")).unwrap().len();
        assert_eq!(kept, 1_999_999 + "t2 fits\n".len() as u64);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_entry_is_one_line() {
        let dir = folder("lines");
        fs::create_dir_all(&dir).unwrap();
        AppLog::start(&dir, "t1").line("t2", "a\r\nb\nc\rd\n");
        assert_eq!(fs::read_to_string(dir.join("app.log")).unwrap(), "t1 started\nt2 a b c d \n");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_crash_is_told_without_the_folder_of_its_file() {
        let far = r"C:\Users\someone\.cargo\registry\src\index\gpui-0.3.0\src\app.rs";
        assert_eq!(crash(Some((far, 12))), "crashed at app.rs:12");
        assert_eq!(crash(Some(("crates/ui/src/page.rs", 7))), "crashed at page.rs:7");
        assert_eq!(crash(Some(("page.rs", 7))), "crashed at page.rs:7");
        assert_eq!(crash(None), "crashed");
    }

    #[test]
    fn of_the_reason_for_a_missing_window_only_the_code_is_told() {
        let far = r"Creating DXGI factory: C:\Users\someone\d3d11.dll is not there (0x887A0004)";
        assert_eq!(window_failed(far), "window failed: 0x887A0004");
        for reason in ["", r"no such file: C:\Users\someone\0x12", "at 0x7FF6123456789", "0x887A000", "0x887A000é"] {
            assert_eq!(window_failed(reason), "window failed", "{reason}");
        }
    }

    #[test]
    fn a_folder_that_does_not_exist_is_left_alone() {
        let dir = folder("missing");
        AppLog::start(&dir, "t1").line("t2", "a");
        assert!(!dir.exists());
    }

    /// The uninstaller deletes the app's files by this list (TS-R27).
    #[test]
    fn the_uninstaller_knows_both_logs() {
        for name in [LOG, PREVIOUS] {
            assert!(lazymkv_core::data_folder::APP_FILES.contains(&name), "{name}");
        }
    }
}
