//! What lies in lazymkv's two folders in `C:\ProgramData` (the installer's design, part 5.7): the lists by which
//! `lazymkvctl setup undo` deletes there.

/// Every file and every folder that the engine writes right below its data folder. The uninstaller deletes these and
/// nothing else there, so a new one belongs here too; the test kit says so at the end of each test (TS-R27).
/// Def: the installer's tasks, task 7. Use: lazymkv-ctl, the engine's test kit.
pub const DATA_FILES: [&str; 10] = [
    "drives.json",
    "engine.log",
    "engine.previous.log",
    "folders.json",
    "kept-answers.json",
    "last-version.txt",
    "pace.json",
    "settings.json",
    "start-refused.json",
    "version-check.json",
];
pub const DATA_FOLDERS: [&str; 6] = ["backups", "jobs", "remembered", "selftest", "sessions", "work"];
/// The same for the desktop app's folder. A test beside each name holds it against this list.
/// Def: the installer's tasks, task 7. Use: lazymkv-ctl, lazymkv-app-model.
pub const APP_FILES: [&str; 4] = ["app-closed-once", "app-zoom", "app.log", "app.previous.log"];

#[cfg(test)]
mod tests {
    use super::*;

    /// Each is joined to a folder and then deleted, so none may name the folder itself or a place outside it.
    #[test]
    fn every_name_is_a_plain_one() {
        for name in DATA_FILES.iter().chain(&DATA_FOLDERS).chain(&APP_FILES) {
            let plain = |letter: char| letter.is_ascii_lowercase() || letter == '-' || letter == '.';
            assert!(name.starts_with(|first: char| first.is_ascii_lowercase()) && name.chars().all(plain), "{name:?}");
        }
    }
}
