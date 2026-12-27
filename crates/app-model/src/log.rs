//! The app's small log: this run's `app.log` and the last run's `app.previous.log`, one line for each entry.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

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
        let log = AppLog { file: folder.join("app.log") };
        // Fails when there is no last log. If it fails for another reason, the entries follow the old ones.
        let _ = fs::rename(&log.file, folder.join("app.previous.log"));
        log.line(now, "started");
        log
    }

    /// Adds `now` and `text` as one line; line breaks in `text` become spaces.
    pub fn line(&self, now: &str, text: &str) {
        let text = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&self.file) {
            let _ = file.write_all(format!("{now} {text}\n").as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn one_entry_is_one_line() {
        let dir = folder("lines");
        fs::create_dir_all(&dir).unwrap();
        AppLog::start(&dir, "t1").line("t2", "a\r\nb\nc\rd\n");
        assert_eq!(fs::read_to_string(dir.join("app.log")).unwrap(), "t1 started\nt2 a b c d \n");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_that_does_not_exist_is_left_alone() {
        let dir = folder("missing");
        AppLog::start(&dir, "t1").line("t2", "a");
        assert!(!dir.exists());
    }
}
