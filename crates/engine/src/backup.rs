//! The backup before a new version's first start (the installer's small protections): the settings and records as the
//! last version left them, in one tar file, so that a user can go back to that version.

use std::ffi::OsString;
use std::fmt::Display;
use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use lazymkv_core::review_doc::REVIEW_FILE;
use lazymkv_core::ustar::{ustar_append, ustar_end};
use lazymkv_platform::{write_atomic, TEMP_SUFFIX};

use crate::review_store::LABELS_FILE;
use crate::store::{
    DRIVES_FILE, FOLDERS_FILE, JOBS_DIR, REMEMBERED_DIR, SESSIONS_DIR, SETTINGS_FILE, STATE_FILE, TRANSITIONS_FILE,
};

/// The file in the data folder that names the version that used it last.
pub(crate) const LAST_VERSION_FILE: &str = "last-version.txt";
/// The folder in the data folder that holds the backups.
pub(crate) const BACKUPS_DIR: &str = "backups";
/// How many backups stay.
const BACKUPS_KEPT: usize = 3;
/// The version of a data folder without `LAST_VERSION_FILE`: every build that did not write one has this number.
const FIRST_VERSION: &str = "0.0.0";
/// The version of a data folder whose `LAST_VERSION_FILE` cannot be read or holds no version.
const UNKNOWN_VERSION: &str = "unknown";
/// The end of a backup's name.
const TAR: &str = ".tar";
/// The form of the date and time in a backup's name, each `0` a digit.
const TIME_FORM: &str = "0000-00-00-000000";
/// What is kept of each job: no recording, no log and no answer of TMDb or TheDiscDB.
const JOB_FILES: [&str; 5] = [SETTINGS_FILE, STATE_FILE, TRANSITIONS_FILE, REVIEW_FILE, LABELS_FILE];

/// Keeps the settings and records in `data` as they are, when `version` is not the one that used the folder last, and
/// then notes `version` as the last one. It is called before anything else writes to `data`. The backup is
/// `backups/<last version>-<yyyy-MM-dd>-<HHmmss>.tar`, with the time of `local_time` (`Host::local_time`); without any
/// settings and records there is none (SP-R10, SP-R11). The newest three stay (`remove_old`). Ok holds the lines for
/// engine.log, which also name each file that was left out. After an Err the engine must not start: the backup or the
/// note could not be written, and the settings and records are as they were (SP-R12). Def: the installer's small
/// protections. Use: owner.rs (`start_until`).
pub(crate) fn before_start(data: &Path, version: &str, local_time: &str) -> io::Result<Vec<String>> {
    let last = last_version(data);
    if last.as_deref() == Some(version) {
        return Ok(Vec::new());
    }
    let refused = |path: &Path, error: io::Error| {
        let said = format!(
            "the settings and records could not be backed up before the first start of version {version}, and nothing \
             was changed: {}: {error}",
            path.display()
        );
        io::Error::new(error.kind(), said)
    };
    let (archive, left_out) = archive_of(data);
    let mut lines = Vec::new();
    let mut made = None;
    if let Some(archive) = archive {
        let last = last.as_deref().unwrap_or(FIRST_VERSION);
        let name = format!("{last}-{}{TAR}", time_of_name(local_time));
        let dir = data.join(BACKUPS_DIR);
        let path = dir.join(&name);
        let written = fs::create_dir_all(&dir).and_then(|()| write_atomic(&path, &archive));
        written.map_err(|error| refused(&path, error))?;
        lines.push(format!("the settings and records of version {last} are kept in {BACKUPS_DIR}/{name}"));
        made = Some((dir, name));
    }
    lines.extend(left_out);
    let note = data.join(LAST_VERSION_FILE);
    let noted = fs::create_dir_all(data).and_then(|()| write_atomic(&note, format!("{version}\n").as_bytes()));
    if let Err(error) = noted {
        // The next try makes the backup again, so without this each try would add one.
        if let Some((dir, name)) = &made {
            let _ = fs::remove_file(dir.join(name));
        }
        return Err(refused(&note, error));
    }
    if let Some((dir, name)) = &made {
        lines.extend(remove_old(dir, name));
    }
    Ok(lines)
}

/// The version that used `data` last: None without a `LAST_VERSION_FILE`, `UNKNOWN_VERSION` for one that cannot be read
/// or whose text can be no version. A version becomes part of a file's name, so it is 1 to 40 of `0-9A-Za-z.+-`.
fn last_version(data: &Path) -> Option<String> {
    let fits = |byte: u8| byte.is_ascii_alphanumeric() || b".+-".contains(&byte);
    match fs::read_to_string(data.join(LAST_VERSION_FILE)) {
        Ok(text) if (1..=40).contains(&text.trim().len()) && text.trim().bytes().all(fits) => {
            Some(text.trim().to_string())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        _ => Some(UNKNOWN_VERSION.to_string()),
    }
}

/// `local_time`, `yyyy-MM-dd HH:mm:ss.fff`, in the form of `TIME_FORM`.
fn time_of_name(local_time: &str) -> String {
    local_time.split('.').next().unwrap_or_default().replace(' ', "-").replace(':', "")
}

/// The settings and records in `data` as a tar file, each under its path from `data` with `/`, in the order of these
/// names; None when there are none. With it one line for each file that cannot be read or added and for each folder
/// that cannot be listed (SP-R12). What is not there is no news. Only what is named here is taken, so a new kind of
/// record is to be added here too.
fn archive_of(data: &Path) -> (Option<Vec<u8>>, Vec<String>) {
    let left_out = |path: &Path, reason: &dyn Display| format!("left out of the backup: {}: {reason}", path.display());
    let mut lines = Vec::new();
    let mut list = |folder: &str| {
        let path = data.join(folder);
        let (names, error) = names_in(&path);
        lines.extend(error.map(|error| left_out(&path, &error)));
        names
    };
    let mut files = Vec::new();
    for file in [SETTINGS_FILE, DRIVES_FILE, FOLDERS_FILE] {
        files.push((file.to_string(), data.join(file)));
    }
    for folder in [REMEMBERED_DIR, SESSIONS_DIR] {
        for name in list(folder) {
            // In any case, as the store reads the sessions.
            if Path::new(&name).extension().is_some_and(|end| end.eq_ignore_ascii_case("json")) {
                files.push((format!("{folder}/{}", name.to_string_lossy()), data.join(folder).join(&name)));
            }
        }
    }
    for job in list(JOBS_DIR) {
        for file in JOB_FILES {
            let name = format!("{JOBS_DIR}/{}/{file}", job.to_string_lossy());
            files.push((name, data.join(JOBS_DIR).join(&job).join(file)));
        }
    }
    files.sort();
    let mut archive = Vec::new();
    for (name, path) in files {
        match fs::read(&path) {
            Ok(bytes) => {
                if let Err(reason) = ustar_append(&mut archive, &name, modified_unix(&path), &bytes) {
                    lines.push(left_out(&path, &reason));
                }
            }
            // The second is a file among the jobs' folders, on Unix; Windows gives the first for it too.
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {}
            Err(error) => lines.push(left_out(&path, &error)),
        }
    }
    if archive.is_empty() {
        return (None, lines);
    }
    ustar_end(&mut archive);
    (Some(archive), lines)
}

/// The names in `folder`, none when it is not there, and the error that ended the list early.
fn names_in(folder: &Path) -> (Vec<OsString>, Option<io::Error>) {
    let mut names = Vec::new();
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return (names, None),
        Err(error) => return (names, Some(error)),
    };
    for entry in entries {
        match entry {
            Ok(entry) => names.push(entry.file_name()),
            // The entry after an error can be the same error again, without end.
            Err(error) => return (names, Some(error)),
        }
    }
    (names, None)
}

/// When `path` was written last, in Unix seconds; 0 when that cannot be read or is before 1970.
fn modified_unix(path: &Path) -> u64 {
    let modified = fs::metadata(path).and_then(|found| found.modified());
    modified.ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map_or(0, |since| since.as_secs())
}

/// Deletes from `dir`, the folder of the backups, all but the newest `BACKUPS_KEPT` by the date in their names
/// (SP-R13), and each one that a crash left half written. The one just made, `made`, always stays: after the clock was
/// set back, its date is not the newest. A file with another name is never touched. Gives a line for each file that
/// could not be deleted.
fn remove_old(dir: &Path, made: &str) -> Vec<String> {
    let not_deleted = |path: &Path, error: io::Error| {
        format!("an old backup could not be deleted: {}: {error}", path.display())
    };
    let (names, error) = names_in(dir);
    let mut lines: Vec<String> = error.map(|error| not_deleted(dir, error)).into_iter().collect();
    let names: Vec<String> = names.into_iter().filter_map(|name| name.into_string().ok()).collect();
    let others = names.iter().filter(|name| *name != made);
    let mut whole: Vec<(&str, &str)> = others.filter_map(|name| Some((time_in(name)?, name.as_str()))).collect();
    whole.sort_by(|a, b| b.cmp(a));
    let old = whole.into_iter().skip(BACKUPS_KEPT - 1).map(|(_, name)| name);
    let half = names.iter().filter(|name| name.strip_suffix(TEMP_SUFFIX).and_then(time_in).is_some());
    for name in old.chain(half.map(String::as_str)) {
        let path = dir.join(name);
        if let Err(error) = fs::remove_file(&path) {
            lines.push(not_deleted(&path, error));
        }
    }
    lines
}

/// The date and time in a backup's name, `<anything>-yyyy-MM-dd-HHmmss.tar`, which sort as text; None for another name.
fn time_in(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(TAR)?;
    let (before, time) = stem.split_at_checked(stem.len().checked_sub(TIME_FORM.len())?)?;
    let fits = |(byte, form): (u8, u8)| if form == b'0' { byte.is_ascii_digit() } else { byte == form };
    (before.ends_with('-') && time.bytes().zip(TIME_FORM.bytes()).all(fits)).then_some(time)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::process::Command;

    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    use super::*;

    const AT: &str = "2026-12-29 14:15:03.120";
    const KEPT: [&str; 10] = ["drives.json", "folders.json", "jobs/a-1/review-labels.json", "jobs/a-1/review.json",
        "jobs/a-1/settings.json", "jobs/a-1/state.json", "jobs/a-1/transitions.jsonl", "remembered/A.json",
        "sessions/tv-1-s01.json", "settings.json"];
    const LEFT: [&str; 7] = ["engine.log", "start-refused.json", "jobs/a-1/scan.txt", "jobs/a-1/job.log",
        "jobs/a-1/tmdb-record.json", "jobs/a-1/state.json.lazymkv-tmp", "remembered/notes.txt"];

    /// A data folder with every file above, each holding its own name.
    fn data_folder(tag: &str) -> Scratch {
        let s = Scratch::new(tag);
        for file in KEPT.iter().chain(&LEFT) {
            s.write(file, file);
        }
        s
    }

    /// The names in `<data>/backups`, sorted; none when it is not there.
    fn backups(data: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(data.join("backups")) else { return Vec::new() };
        let mut names: Vec<String> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// What the system's own `tar` takes out of a copy of `archive` in a scratch folder of its own: each file's path
    /// with `/`, and its text.
    fn unpacked(archive: &Path) -> BTreeMap<String, String> {
        fn walk(dir: &Path, above: &str, found: &mut BTreeMap<String, String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let name = format!("{above}{}", entry.file_name().to_str().unwrap());
                if entry.path().is_dir() {
                    walk(&entry.path(), &format!("{name}/"), found);
                } else {
                    found.insert(name, fs::read_to_string(entry.path()).unwrap());
                }
            }
        }
        let s = Scratch::new("backup-unpacked");
        let copy = s.0.join("copy.tar");
        fs::copy(archive, &copy).unwrap();
        // Git's own `tar`, which can come first in `PATH` on Windows, takes `C:` for a computer.
        let tar = if cfg!(windows) {
            Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32").join("tar.exe").into_os_string()
        } else {
            OsString::from("tar")
        };
        let run = Command::new(tar).args(["-xf", "copy.tar"]).current_dir(&s.0).output().unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        fs::remove_file(copy).unwrap();
        let mut found = BTreeMap::new();
        walk(&s.0, "", &mut found);
        found
    }

    #[test]
    fn another_version_keeps_the_settings_and_records() {
        let s = data_folder("backup");
        fs::write(s.0.join("last-version.txt"), "0.1.0\r\n").unwrap();
        let lines = before_start(&s.0, "0.2.0", AT).unwrap();
        let name = "0.1.0-2026-12-29-141503.tar";
        assert_eq!(lines, [format!("the settings and records of version 0.1.0 are kept in backups/{name}")]);
        assert_eq!(backups(&s.0), [name]);
        let expected: BTreeMap<_, _> = KEPT.map(|file| (file.to_string(), file.to_string())).into();
        assert_eq!(unpacked(&s.0.join("backups").join(name)), expected);
        assert_eq!(fs::read_to_string(s.0.join("last-version.txt")).unwrap(), "0.2.0\n");
        assert_eq!(before_start(&s.0, "0.2.0", AT).unwrap(), Vec::<String>::new(), "once for each version");
        assert_eq!(backups(&s.0).len(), 1);
    }

    #[test]
    fn records_without_a_version_are_of_a_build_before_the_first_release() {
        let s = data_folder("backup-first");
        before_start(&s.0, "0.0.0", AT).unwrap();
        assert_eq!(backups(&s.0), ["0.0.0-2026-12-29-141503.tar"]);
        for text in ["..\\x", "", "1.0.0 beta", &"1".repeat(41)] {
            let _ = fs::remove_dir_all(s.0.join("backups"));
            fs::write(s.0.join("last-version.txt"), text).unwrap();
            before_start(&s.0, "0.0.0", AT).unwrap();
            assert_eq!(backups(&s.0), ["unknown-2026-12-29-141503.tar"], "{text}");
        }
    }

    #[test]
    fn an_empty_data_folder_gets_no_backup() {
        let s = Scratch::new("backup-empty");
        let data = s.0.join("data");
        assert_eq!(before_start(&data, "0.2.0", AT).unwrap(), Vec::<String>::new());
        assert!(!data.join("backups").exists());
        assert_eq!(fs::read_to_string(data.join("last-version.txt")).unwrap(), "0.2.0\n");
    }

    #[test]
    fn the_newest_three_stay_and_strangers_are_left_alone() {
        let s = data_folder("backup-three");
        let dir = s.0.join("backups");
        fs::create_dir(&dir).unwrap();
        let old = ["0.9.0-2026-10-01-080000.tar", "0.10.0-2026-10-02-080000.tar", "0.8.0-2026-10-03-080000.tar"];
        let half = "0.7.0-2026-10-04-080000.tar.lazymkv-tmp";
        for name in old.iter().copied().chain([half, "mine.tar", "0.9.0-old.tar"]) {
            fs::write(dir.join(name), "x").unwrap();
        }
        fs::write(s.0.join("last-version.txt"), "0.10.0").unwrap();
        before_start(&s.0, "0.11.0", AT).unwrap();
        let mut expected = vec!["0.10.0-2026-12-29-141503.tar", old[1], old[2], "mine.tar", "0.9.0-old.tar"];
        expected.sort();
        assert_eq!(backups(&s.0), expected);
    }

    /// A PC whose clock was set back would otherwise delete the one backup that this start needs.
    #[test]
    fn the_backup_just_made_stays_whatever_its_date() {
        let s = data_folder("backup-clock");
        let later = ["0.1.0-2027-01-01-080000.tar", "0.2.0-2027-01-02-080000.tar", "0.3.0-2027-01-03-080000.tar"];
        for name in later {
            s.write(&format!("backups/{name}"), "x");
        }
        fs::write(s.0.join("last-version.txt"), "0.4.0\n").unwrap();
        before_start(&s.0, "0.5.0", AT).unwrap();
        assert_eq!(backups(&s.0), [later[1], later[2], "0.4.0-2026-12-29-141503.tar"]);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_left_out_and_named() {
        let s = data_folder("backup-damaged");
        let damaged = s.0.join("jobs").join("a-1").join("review.json");
        fs::remove_file(&damaged).unwrap();
        fs::create_dir(&damaged).unwrap();
        let strange = s.0.join("remembered").join("Ä.json");
        fs::write(&strange, "x").unwrap();
        let lines = before_start(&s.0, "0.2.0", AT).unwrap();
        assert_eq!(lines.len(), 3, "{lines:?}");
        for (line, file) in lines[1..].iter().zip([damaged, strange]) {
            assert!(line.starts_with(&format!("left out of the backup: {}: ", file.display())), "{lines:?}");
        }
        assert_eq!(unpacked(&s.0.join("backups").join("0.0.0-2026-12-29-141503.tar")).len(), KEPT.len() - 1);
    }

    #[test]
    fn what_is_not_there_is_no_news_and_a_folder_that_cannot_be_listed_is() {
        let s = Scratch::new("backup-few");
        s.write("settings.json", "{}");
        s.write("jobs/notes.txt", "a file among the jobs");
        let lines = before_start(&s.0, "0.2.0", AT).unwrap();
        assert_eq!(lines.len(), 1, "{lines:?}");
        s.write("sessions", "a file in the way");
        let lines = before_start(&s.0, "0.3.0", AT).unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[1].starts_with(&format!("left out of the backup: {}: ", s.0.join("sessions").display())));
    }

    #[test]
    fn without_a_backup_nothing_else_is_written() {
        let s = data_folder("backup-refused");
        fs::write(s.0.join("last-version.txt"), "0.1.0\n").unwrap();
        fs::write(s.0.join("backups"), "a file in the way").unwrap();
        let error = before_start(&s.0, "0.2.0", AT).unwrap_err().to_string();
        let said = "the settings and records could not be backed up before the first start of version 0.2.0, and \
                    nothing was changed: ";
        assert!(error.starts_with(said) && error.contains("backups"), "{error}");
        assert_eq!(fs::read_to_string(s.0.join("last-version.txt")).unwrap(), "0.1.0\n");
    }

    /// Otherwise each try to start would add a whole backup.
    #[test]
    fn a_version_that_cannot_be_noted_leaves_no_backup() {
        let s = data_folder("backup-unnoted");
        fs::create_dir(s.0.join("last-version.txt")).unwrap();
        assert!(before_start(&s.0, "0.2.0", AT).is_err());
        assert_eq!(backups(&s.0), Vec::<String>::new());
        assert_eq!(fs::read_to_string(s.0.join("jobs/a-1/state.json")).unwrap(), "jobs/a-1/state.json");
    }
}
