//! A session's folder after a launch of the second form (agent mode's runtime, step 3, Task 4; MR3-R15, MR3-R16). A
//! disc's program may write in its session folder, so what it left there must be gone before the next contained program
//! starts: the few files lazymkv keeps are copied into a folder of its own below `WORK/kept`, the session folder is
//! deleted whole, and the copy takes its name. `WORK/uncleaned.txt` names the sessions whose folder is not known to be
//! free of a program's files: a session stands there from before its folder is made until its rebuild has worked, so
//! one whose runner was ended in between is found too. Everything here runs under the session lock. Nothing follows a
//! link, and nothing outside `WORK/run`, `WORK/kept` and the list is changed, whatever the list or a session holds. On
//! Windows a folder whose access list keeps the user out is opened up first, where the user may do so.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use lazymkv_platform::{
    open_up_folders, read_plain, write_atomic, PLAIN_MORE_THAN_ONE_LINK, PLAIN_NOT_A_PLAIN_FILE, PLAIN_TOO_LARGE,
};

use super::session::{real_folder, LOG_NAME, SCRIPT_NAME, STDOUT_NAME};
use super::{plain_name, LAUNCH_NAME, SESSIONS_DIR};
use crate::menu_files::is_held;

/// The folder of the work folder in which a rebuilt session folder is made.
pub const KEPT_DIR: &str = "kept";
/// The list of the sessions whose folder may still hold what a disc's program made, in the work folder: one a line, its
/// two or three names under `run` joined with `/`.
pub const UNCLEAN_FILE: &str = "uncleaned.txt";
/// The file of a rebuilt session folder that names the kept files which were there but could not be kept, one a line.
pub const LEFT_OUT_FILE: &str = "left-out.txt";
/// The end of the name of a copy that is not whole yet; no plain name holds it.
const PART_END: &str = "~";
/// The one failure of `rebuild_session` after which the session folder is untouched and there is no copy.
pub(super) const COPY_FAILED: &str = "the session's files could not be copied";
/// The session folder could not be deleted whole; the copy stays.
const DELETE_FAILED: &str = "the session's folder could not be deleted";
/// The session folder went, but the copy could not take its name and stays where it is.
const MOVE_FAILED: &str = "the session's files could not be put back";
/// The most bytes of one kept file.
const KEPT_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// The most bytes of the list that are read.
const LIST_MAX_BYTES: u64 = 1024 * 1024;
/// How often a deletion, a move or a read is tried after an error, and the pause between two tries.
const TRIES: u32 = 10;
const TRY_PAUSE: Duration = Duration::from_millis(10);
/// The time that one rebuild, or one clearing of the list, waits in all for files and folders that the system holds
/// (KF-E7's rule: another program, a virus scanner say, may hold a fresh file open for a moment).
pub const HELD_LIMIT: Duration = Duration::from_secs(5);
/// The pause between two tries of what the system holds.
const HELD_PAUSE: Duration = Duration::from_millis(100);

/// The names of a session, two or three plain names joined with `/`; `None` for any other text.
pub(super) fn session_parts(names: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = names.split('/').collect();
    ((2..=3).contains(&parts.len()) && parts.iter().all(|part| plain_name(part))).then_some(parts)
}

/// The names of the session folder `session` of the work folder `work`, joined with `/`.
fn names_of(work: &Path, session: &Path) -> Option<String> {
    let below = session.strip_prefix(work.join(SESSIONS_DIR)).ok()?;
    let parts: Option<Vec<&str>> = below.components().map(|part| part.as_os_str().to_str()).collect();
    let names = parts?.join("/");
    session_parts(&names).is_some().then_some(names)
}

/// Where the copy of the session `names` is made: one folder below `WORK/kept`, its name the session's names joined
/// with `+`, which no plain name holds.
pub(super) fn kept_folder(work: &Path, names: &str) -> PathBuf {
    work.join(KEPT_DIR).join(names.replace('/', "+"))
}

/// The tries of one rebuild, or of one clearing of the list. An error that says the system holds the file or folder
/// (`is_held`, KF-E7's test: a virus scanner has it open, say) is tried again every `HELD_PAUSE`, and all such pauses
/// of one `Patience` come out of one limit. Any other error is tried `TRIES` times, `TRY_PAUSE` apart.
struct Patience<'a> {
    /// What is left of the limit for held files.
    left: Cell<Duration>,
    is_held: &'a dyn Fn(&io::Error) -> bool,
}

impl<'a> Patience<'a> {
    fn new(held_limit: Duration, is_held: &'a dyn Fn(&io::Error) -> bool) -> Patience<'a> {
        Patience { left: Cell::new(held_limit), is_held }
    }

    /// The system's own rule, with `held_limit` in all for what it holds.
    fn of(held_limit: Duration) -> Patience<'static> {
        Patience::new(held_limit, &is_held)
    }

    /// Does `work` until it is done: true then, false when its tries or the time for held files are used up.
    fn tried(&self, mut work: impl FnMut() -> io::Result<()>) -> bool {
        let mut tries = 0;
        loop {
            let Err(error) = work() else { return true };
            let pause = if (self.is_held)(&error) {
                let left = self.left.get();
                let pause = left.min(HELD_PAUSE);
                self.left.set(left - pause);
                if pause.is_zero() {
                    return false;
                }
                pause
            } else {
                tries += 1;
                if tries == TRIES {
                    return false;
                }
                TRY_PAUSE
            };
            std::thread::sleep(pause);
        }
    }
}

/// Removes what is at `path`: a folder whole, and a file or a link itself, never what a link points to. `Ok` when
/// nothing is there any more; else the error that says why it is, as the system gave it.
fn removed(path: &Path) -> io::Result<()> {
    let done = match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        // A link to a folder is removed as a folder on Windows; `remove_dir` takes nothing that holds an entry. Its
        // error says more than the first only when it says that the thing is held.
        Ok(_) => fs::remove_file(path).or_else(|first| {
            fs::remove_dir(path).map_err(|second| if is_held(&second) { second } else { first })
        }),
    };
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => done.and(Err(error)),
        Ok(_) => done.and(Err(io::ErrorKind::Other.into())),
    }
}

/// Removes the folder of the session `names`: true when it is not there any more. A text that is no session's names, or
/// a folder above the session that is a link or a file, removes nothing (false). A held file is waited for, at most
/// `held_limit` in all.
pub(super) fn remove_session(work: &Path, names: &str, held_limit: Duration) -> bool {
    removed_session(work, names, &Patience::of(held_limit))
}

/// `remove_session` with the tries of a rebuild or a clearing that goes on after it. A disc's program can give a
/// folder it makes an access list that denies the user its removal. So at the first such error the session's folders
/// are opened up, once, as far as the user may, and the removal is tried again.
fn removed_session(work: &Path, names: &str, patience: &Patience) -> bool {
    let Some(parts) = session_parts(names) else { return false };
    let run = work.join(SESSIONS_DIR);
    let mut path = run.clone();
    for part in &parts {
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => path.push(part),
            // Nothing below a missing folder can exist.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
            _ => return false,
        }
    }
    let mut opened_up = false;
    patience.tried(|| match removed(&path) {
        Err(error) if !opened_up && is_denied(&error) => {
            opened_up = true;
            // What stays shut, the removal meets again.
            let _ = open_up_folders(&run, &parts);
            removed(&path)
        }
        done => done,
    })
}

/// Whether Windows denied the access: the thing's list does not allow it, or, for a moment, another program holds it.
fn is_denied(error: &io::Error) -> bool {
    cfg!(windows) && error.raw_os_error() == Some(5)
}

/// Copies the kept files into a new folder under WORK/kept, deletes `session` whole, and moves the new folder to its
/// name. `Err` when the old folder could not be deleted; then nothing of it was changed back.
///
/// The kept files are `script.txt`, `log.txt`, `stdout.txt`, `pictures` (the names of the files that the runner's own
/// conversion wrote in this session; one that is not a plain name is not copied) and `launch.txt`, which holds `line`
/// and is not made without one. Each is read as a plain file with one link, of at most 64 MiB. One that is missing is
/// left out; one that is there but refused is left out and named in `left-out.txt`, and so are the three texts of a
/// `session` that is itself no real folder, of which nothing is read. Any other error of a read is tried again and then
/// fails the copy. After `Err` the whole copy stays under WORK/kept, except when it was the copy that failed
/// (`COPY_FAILED`): then there is none, and the session folder was not touched. The deletions and the two renames
/// together wait at most `held_limit` for what the system holds.
pub fn rebuild_session(
    work: &Path,
    session: &Path,
    line: Option<&str>,
    pictures: &[String],
    held_limit: Duration,
) -> Result<(), &'static str> {
    let names = names_of(work, session).ok_or(COPY_FAILED)?;
    let kept = kept_folder(work, &names);
    let patience = Patience::of(held_limit);
    copy_kept(session, &kept, line, pictures, &patience).map_err(|_| COPY_FAILED)?;
    if !removed_session(work, &names, &patience) {
        return Err(DELETE_FAILED);
    }
    if !patience.tried(|| fs::rename(&kept, session)) {
        return Err(MOVE_FAILED);
    }
    // It goes only when it is empty.
    let _ = fs::remove_dir(work.join(KEPT_DIR));
    Ok(())
}

/// Makes the folder `kept` with the kept files of `session`. It is written under its name and `PART_END` and takes its
/// own name last, so that a folder of that name is always whole, also when the runner is ended in between.
fn copy_kept(
    session: &Path,
    kept: &Path,
    line: Option<&str>,
    pictures: &[String],
    patience: &Patience,
) -> io::Result<()> {
    let parent = kept.parent().ok_or(io::ErrorKind::InvalidInput)?;
    match fs::create_dir(parent) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let mut part = kept.as_os_str().to_os_string();
    part.push(PART_END);
    let part = PathBuf::from(part);
    // The copy of an earlier session of the same name is of no more use.
    let gone = |path: &Path| patience.tried(|| removed(path));
    if !real_folder(parent) || !gone(kept) || !gone(&part) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::create_dir(&part)?;
    let written = write_kept(session, &part, line, pictures);
    if written.is_ok() && patience.tried(|| fs::rename(&part, kept)) {
        return Ok(());
    }
    gone(&part);
    written.and(Err(io::ErrorKind::PermissionDenied.into()))
}

/// Writes the kept files of `session` into the new folder `to`.
fn write_kept(session: &Path, to: &Path, line: Option<&str>, pictures: &[String]) -> io::Result<()> {
    let write = |name: &str, bytes: &[u8]| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(to.join(name))?;
        file.write_all(bytes)
    };
    let texts = [SCRIPT_NAME, LOG_NAME, STDOUT_NAME];
    let mut left_out = String::new();
    if real_folder(session) {
        let pictures = pictures.iter().map(String::as_str).filter(|name| plain_name(name));
        for name in texts.into_iter().chain(pictures) {
            match read_kept(&session.join(name))? {
                Kept::Bytes(bytes) => write(name, &bytes)?,
                Kept::Missing => {}
                Kept::Refused => left_out.push_str(&format!("{name}\n")),
            }
        }
    } else {
        left_out = texts.map(|name| format!("{name}\n")).concat();
    }
    if !left_out.is_empty() {
        write(LEFT_OUT_FILE, left_out.as_bytes())?;
    }
    line.map_or(Ok(()), |line| write(LAUNCH_NAME, line.as_bytes()))
}

/// What a kept file's place holds.
enum Kept {
    /// The file's bytes.
    Bytes(Vec<u8>),
    /// Nothing.
    Missing,
    /// Something that is not a plain file with one link of at most 64 MiB.
    Refused,
}

/// Reads one kept file. An error that says nothing of what is there (another program holds the file, say) is tried
/// again before it is given.
fn read_kept(path: &Path) -> io::Result<Kept> {
    let mut tries = 1;
    loop {
        let error = match read_plain(path, KEPT_MAX_BYTES) {
            Ok(bytes) => return Ok(Kept::Bytes(bytes)),
            Err(error) => error,
        };
        if error.kind() == io::ErrorKind::NotFound {
            return Ok(Kept::Missing);
        }
        // Windows gives a folder, or a link to one, as an error of the open.
        let not_a_file = fs::symlink_metadata(path).is_ok_and(|meta| !meta.is_file());
        let text = error.to_string();
        if not_a_file || [PLAIN_NOT_A_PLAIN_FILE, PLAIN_MORE_THAN_ONE_LINK, PLAIN_TOO_LARGE].contains(&text.as_str()) {
            return Ok(Kept::Refused);
        }
        if tries == TRIES {
            return Err(error);
        }
        tries += 1;
        std::thread::sleep(TRY_PAUSE);
    }
}

/// The whole copies under `WORK/kept` of the sessions `JOB/FOLDER/SESSION` of `job`, by folder and session: those of
/// the sessions whose folder could not be rebuilt. Nothing is followed through a link. An error when `WORK/kept` is a
/// real folder that cannot be listed, since copies may then be there unseen.
pub(crate) fn kept_copies(work: &Path, job: &str) -> io::Result<BTreeMap<(String, String), PathBuf>> {
    let kept = work.join(KEPT_DIR);
    let mut copies = BTreeMap::new();
    if !real_folder(&kept) {
        return Ok(copies);
    }
    for entry in fs::read_dir(&kept)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        let parts: Vec<&str> = name.split('+').collect();
        if let [of, folder, session] = parts[..] {
            if of == job && plain_name(folder) && plain_name(session) && real_folder(&entry.path()) {
                copies.insert((folder.to_string(), session.to_string()), entry.path());
            }
        }
    }
    Ok(copies)
}

/// The text of the list; `None` when there is none. A list that is not a plain file of text is an error.
fn read_list(work: &Path) -> io::Result<Option<String>> {
    match read_plain(&work.join(UNCLEAN_FILE), LIST_MAX_BYTES) {
        Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|_| io::ErrorKind::InvalidData.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The sessions the list names, each as its names joined with `/`: those whose folder is not known to be free of a
/// program's files. No list is none. An error when the list cannot be read.
pub(crate) fn uncleaned_sessions(work: &Path) -> io::Result<BTreeSet<String>> {
    Ok(read_list(work)?.unwrap_or_default().lines().map(str::to_string).collect())
}

/// Writes the session `session_names` into the list, once. An error when it is no session's names or the list cannot be
/// read or written.
pub fn note_uncleaned(work: &Path, session_names: &str) -> io::Result<()> {
    session_parts(session_names).ok_or(io::ErrorKind::InvalidInput)?;
    let text = read_list(work)?.unwrap_or_default();
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.contains(&session_names) {
        return Ok(());
    }
    lines.push(session_names);
    write_atomic(&work.join(UNCLEAN_FILE), (lines.join("\n") + "\n").as_bytes())
}

/// Takes one session's line out again; the file goes with its last line.
pub fn forget_uncleaned(work: &Path, session_names: &str) -> io::Result<()> {
    let Some(text) = read_list(work)? else { return Ok(()) };
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty() && *line != session_names).collect();
    if lines.is_empty() {
        return fs::remove_file(work.join(UNCLEAN_FILE));
    }
    write_atomic(&work.join(UNCLEAN_FILE), (lines.join("\n") + "\n").as_bytes())
}

/// Tries to delete every session `uncleaned.txt` names; true when none is left (and the file is gone). A line that is
/// not two or three plain names, or whose path goes through a link, deletes nothing and counts as a session that is
/// left, so the list then stays until its owner has looked at it; an empty line names nothing. While one session is
/// left the list stays as it is. All the deletions together wait at most `held_limit` for what the system holds.
pub fn clear_uncleaned(work: &Path, held_limit: Duration) -> bool {
    let text = match read_list(work) {
        Ok(Some(text)) => text,
        Ok(None) => return true,
        Err(_) => return false,
    };
    let lines = text.lines().filter(|line| !line.is_empty());
    let patience = Patience::of(held_limit);
    let all_gone = lines.fold(true, |all, names| removed_session(work, names, &patience) && all);
    all_gone && fs::remove_file(work.join(UNCLEAN_FILE)).is_ok()
}

#[cfg(test)]
mod tests {
    /// An error as the system gives it for a held file; the rule's tests name it held on every system.
    fn held() -> io::Error {
        io::Error::from_raw_os_error(5)
    }

    fn five_is_held(error: &io::Error) -> bool {
        error.raw_os_error() == Some(5)
    }

    fn patience(limit_ms: u64) -> Patience<'static> {
        Patience::new(Duration::from_millis(limit_ms), &five_is_held)
    }

    /// How often `tried` called an operation that fails `failures` times with `error`, and what it answered.
    fn tries_of(patience: &Patience, failures: u32, error: fn() -> io::Error) -> (u32, bool) {
        let mut calls = 0;
        let done = patience.tried(|| {
            calls += 1;
            if calls <= failures {
                Err(error())
            } else {
                Ok(())
            }
        });
        (calls, done)
    }

    #[test]
    fn a_held_file_is_waited_for_past_the_ten_tries() {
        assert_eq!(tries_of(&patience(2000), 12, held), (13, true));
    }

    #[test]
    fn the_time_for_held_files_ends_and_is_one_for_all_operations() {
        let patience = patience(250);
        // Pauses of 100, 100 and the 50 that are left.
        assert_eq!(tries_of(&patience, u32::MAX, held), (4, false));
        // The next operation of the same rebuild has no time of its own.
        assert_eq!(tries_of(&patience, u32::MAX, held), (1, false));
    }

    #[test]
    fn an_error_that_is_not_held_is_tried_ten_times_and_takes_none_of_the_time() {
        let patience = patience(100);
        let other = || io::Error::from_raw_os_error(2);
        assert_eq!(tries_of(&patience, u32::MAX, other), (10, false));
        assert_eq!(tries_of(&patience, u32::MAX, held), (2, false));
    }

    /// Opens `path` as a scanner holds a file: others may read it, and nobody may delete or rename it.
    #[cfg(windows)]
    fn hold(path: &Path, time: Duration) -> std::thread::JoinHandle<()> {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(time);
            drop(file);
        })
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_does_not_stop_a_rebuild() {
        let scratch = Scratch::new("rebuild-held");
        let work = scratch.0.join("work");
        let session = work.join("run/j1/a/e001");
        let log = scratch.write_path("work/run/j1/a/e001/log.txt", "log");
        let holder = hold(&log, Duration::from_millis(300));
        assert_eq!(rebuild_session(&work, &session, None, &[], HELD_LIMIT), Ok(()));
        holder.join().unwrap();
        assert_eq!(names_in(&session), ["log.txt"]);
        // With no time for it, the same hold stops the rebuild: the file really was held.
        let holder = hold(&log, Duration::from_millis(300));
        assert_eq!(rebuild_session(&work, &session, None, &[], Duration::ZERO), Err(DELETE_FAILED));
        holder.join().unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_for_a_moment_does_not_stop_the_clearing() {
        let scratch = Scratch::new("rebuild-held-clear");
        let work = scratch.0.join("work");
        let left = scratch.write_path("work/run/j1/a/e001/state/left", "left");
        note_uncleaned(&work, "j1/a/e001").unwrap();
        let holder = hold(&left, Duration::from_millis(300));
        assert!(clear_uncleaned(&work, HELD_LIMIT));
        holder.join().unwrap();
        assert!(!work.join("run/j1/a/e001").exists() && !work.join(UNCLEAN_FILE).exists());
    }


    /// The session `names` of `work`, in whose folder a disc's program left three folders, one in the other, that keep
    /// the user out, each with a file that does so too. Called with a user's ordinary rights.
    #[cfg(windows)]
    fn leave_shut_folders(work: &Path, names: &str) -> PathBuf {
        let session = work.join(SESSIONS_DIR).join(names);
        let mut folder = session.join("state");
        let mut made = Vec::new();
        for (name, resists) in
            [("first", Resists::Listing), ("second", Resists::Everything), ("third", Resists::Listing)]
        {
            folder.push(name);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("left"), "left").unwrap();
            resist(&folder.join("left"), Resists::Everything);
            made.push((folder.clone(), resists));
        }
        fs::write(session.join("log.txt"), "log").unwrap();
        for (folder, resists) in made.iter().rev() {
            resist(folder, *resists);
        }
        session
    }

    /// Asserts that the ordinary removal of `folder` fails with "access denied", so that the test's other removals
    /// meet a folder that does resist.
    #[cfg(windows)]
    fn assert_resists(folder: &Path) {
        assert_eq!(fs::remove_dir_all(folder).unwrap_err().raw_os_error(), Some(5), "the ordinary removal");
    }

    #[cfg(windows)]
    #[test]
    fn folders_that_deny_the_user_do_not_stop_a_rebuild() {
        let scratch = Scratch::new("rebuild-shut");
        let work = scratch.0.join("work");
        as_ordinary_user(|| {
            assert_resists(&leave_shut_folders(&work, "j1/a/e009"));
            let session = leave_shut_folders(&work, "j1/a/e001");
            assert_eq!(rebuild_session(&work, &session, None, &[], HELD_LIMIT), Ok(()));
            assert_eq!(names_in(&session), ["log.txt"]);
            assert!(remove_session(&work, "j1/a/e009", HELD_LIMIT));
        });
    }

    #[cfg(windows)]
    #[test]
    fn folders_that_deny_the_user_do_not_stop_the_clearing() {
        let scratch = Scratch::new("rebuild-shut-clear");
        let work = scratch.0.join("work");
        as_ordinary_user(|| {
            assert_resists(&leave_shut_folders(&work, "j1/a/e009"));
            for names in ["j1/a/e001", "j1.first/s1"] {
                leave_shut_folders(&work, names);
                note_uncleaned(&work, names).unwrap();
            }
            assert!(clear_uncleaned(&work, HELD_LIMIT));
            assert!(!work.join("run/j1/a/e001").exists() && !work.join("run/j1.first/s1").exists());
            assert!(!work.join(UNCLEAN_FILE).exists());
            assert!(remove_session(&work, "j1/a/e009", HELD_LIMIT));
        });
    }

    #[cfg(windows)]
    #[test]
    fn an_empty_folder_without_an_owner_is_removed_and_a_full_one_stays_noted() {
        let scratch = Scratch::new("rebuild-ownerless");
        let work = scratch.0.join("work");
        let session = work.join("run/j1/a/e001");
        as_ordinary_user(|| {
            for resists in [Resists::ListingOwnerless, Resists::EverythingOwnerless] {
                for names in ["e001", "e009"] {
                    let shut = work.join("run/j1/a").join(names).join("shut");
                    fs::create_dir_all(&shut).unwrap();
                    resist(&shut, resists);
                }
                assert_resists(&work.join("run/j1/a/e009"));
                note_uncleaned(&work, "j1/a/e001").unwrap();
                assert!(clear_uncleaned(&work, HELD_LIMIT), "{resists:?}");
                assert!(!session.exists() && !work.join(UNCLEAN_FILE).exists(), "{resists:?}");
                // What such a folder holds cannot be listed, so nobody but its maker knows what to delete.
                scratch.write("work/run/j1/a/e001/shut/left", "left");
                resist(&session.join("shut"), resists);
                note_uncleaned(&work, "j1/a/e001").unwrap();
                assert!(!clear_uncleaned(&work, Duration::from_millis(300)), "{resists:?}");
                assert_eq!(fs::read_to_string(work.join(UNCLEAN_FILE)).unwrap(), "j1/a/e001\n", "{resists:?}");
                fs::remove_file(session.join("shut/left")).unwrap();
                assert!(clear_uncleaned(&work, HELD_LIMIT), "{resists:?}: the emptied folder goes");
                assert!(remove_session(&work, "j1/a/e009", HELD_LIMIT), "{resists:?}");
            }
        });
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_in_a_folder_that_denies_the_user_is_removed_and_not_followed() {
        let scratch = Scratch::new("rebuild-shut-junction");
        let work = scratch.0.join("work");
        let outside = scratch.write_path("outside/deep/x.txt", "outside");
        for names in ["e001", "e009"] {
            let shut = work.join("run/j1/a").join(names).join("shut");
            fs::create_dir_all(&shut).unwrap();
            // Put together from its parts: `mklink` reads a forward slash in the link's path as the start of a switch.
            let link: PathBuf = shut.join("link").components().collect();
            let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link)
                .arg(scratch.0.join("outside")).output().unwrap();
            assert!(made.status.success(), "mklink /J failed");
            resist(&shut, Resists::Listing);
        }
        as_ordinary_user(|| {
            assert_resists(&work.join("run/j1/a/e009"));
            assert!(remove_session(&work, "j1/a/e001", HELD_LIMIT));
            assert!(remove_session(&work, "j1/a/e009", HELD_LIMIT));
        });
        assert!(!work.join("run/j1/a/e001").exists());
        assert_eq!(fs::read(outside).unwrap(), b"outside");
    }

    use super::*;
    use crate::testutil::{link_dir, link_file};
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    #[cfg(windows)]
    use lazymkv_platform::win::resist::{as_ordinary_user, resist, Resists};

    fn names_in(dir: &Path) -> Vec<String> {
        let entries = fs::read_dir(dir).unwrap();
        let mut names: Vec<String> =
            entries.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_rebuilt_session_holds_only_the_runners_files() {
        let scratch = Scratch::new("rebuild-files");
        let work = scratch.0.join("work");
        let session = work.join("run/j1/a/e001");
        let kept = ["a1.png", "a1_half.png", "log.txt", "script.txt", "stdout.txt"];
        for name in kept {
            scratch.write(&format!("work/run/j1/a/e001/{name}"), format!("\0\r\nbytes of {name}"));
        }
        scratch.write("work/run/j1/a/e001/b1.ppm", "P6");
        scratch.write("work/run/j1/a/e001/launch.txt", "a disc's own words");
        scratch.write("work/run/j1/a/e001/state/deep/file", "left");
        scratch.write("work/run/j1/a/e002/log.txt", "another session");
        scratch.write("outside/x.png", "outside");
        let outside = scratch.0.join("outside");
        link_file(&outside.join("x.png"), &session.join("x.png"));
        link_dir(&outside, &session.join("state/linked"));
        // A picture the runner did not convert, and names that are not one plain name.
        scratch.write("work/run/j1/a/e001/c1.png", "a disc's own picture");
        let pictures = ["a1.png", "a1_half.png", "gone.png", "state/deep/file", "../e002/log.txt"].map(String::from);
        assert_eq!(rebuild_session(&work, &session, Some("SBRUN rc=0 cause=exit"), &pictures, HELD_LIMIT), Ok(()));
        assert_eq!(
            names_in(&session),
            ["a1.png", "a1_half.png", "launch.txt", "log.txt", "script.txt", "stdout.txt"]
        );
        for name in kept {
            assert_eq!(fs::read(session.join(name)).unwrap(), format!("\0\r\nbytes of {name}").into_bytes());
        }
        assert_eq!(fs::read_to_string(session.join("launch.txt")).unwrap(), "SBRUN rc=0 cause=exit");
        assert_eq!(names_in(&outside), ["x.png"]);
        assert_eq!(fs::read(outside.join("x.png")).unwrap(), b"outside");
        assert!(work.join("run/j1/a/e002/log.txt").is_file());
        assert!(!work.join(KEPT_DIR).exists(), "the empty folder goes again");
        // Without a line there is no `launch.txt`.
        assert_eq!(rebuild_session(&work, &session, None, &pictures, HELD_LIMIT), Ok(()));
        assert_eq!(names_in(&session), ["a1.png", "a1_half.png", "log.txt", "script.txt", "stdout.txt"]);
    }

    #[test]
    fn a_session_folder_that_became_a_link_is_not_followed() {
        let scratch = Scratch::new("rebuild-link");
        let work = scratch.0.join("work");
        scratch.write("outside/log.txt", "outside");
        fs::create_dir_all(work.join("run/j1/a")).unwrap();
        let session = work.join("run/j1/a/e001");
        if !link_dir(&scratch.0.join("outside"), &session) {
            return;
        }
        assert_eq!(rebuild_session(&work, &session, Some("SBRUN rc=0"), &[], HELD_LIMIT), Ok(()));
        assert!(fs::symlink_metadata(&session).unwrap().is_dir());
        // Its own files could not be read, and that is said.
        assert_eq!(names_in(&session), ["launch.txt", "left-out.txt"]);
        assert_eq!(fs::read_to_string(session.join(LEFT_OUT_FILE)).unwrap(), "script.txt\nlog.txt\nstdout.txt\n");
        assert_eq!(names_in(&scratch.0.join("outside")), ["log.txt"]);
    }

    #[test]
    fn a_copy_that_fails_leaves_the_session_as_it_is() {
        let scratch = Scratch::new("rebuild-no-copy");
        let work = scratch.0.join("work");
        scratch.write("work/run/j1/a/e001/log.txt", "log");
        scratch.write("work/run/j1/a/e001/left", "left");
        scratch.write("work/kept", "a file where the folder would be");
        let session = work.join("run/j1/a/e001");
        assert_eq!(rebuild_session(&work, &session, None, &[], HELD_LIMIT), Err(COPY_FAILED));
        assert_eq!(names_in(&session), ["left", "log.txt"]);
        // Nothing outside `run` is a session.
        scratch.write("work/disc/d01/x/log.txt", "disc");
        for other in ["disc/d01/x", "run/j1", "run", "run/j1/../../disc/d01"] {
            assert_eq!(rebuild_session(&work, &work.join(other), None, &[], HELD_LIMIT), Err(COPY_FAILED), "{other}");
        }
        assert!(work.join("disc/d01/x/log.txt").is_file() && session.join("left").is_file());
    }

    #[test]
    fn a_kept_file_that_is_not_plain_is_named_in_left_out() {
        let scratch = Scratch::new("rebuild-left-out");
        let work = scratch.0.join("work");
        let session = work.join("run/j1/a/e001");
        scratch.write("outside/log.txt", "outside");
        scratch.write("work/run/j1/a/e001/script.txt", "key ENTER\n");
        scratch.write("work/run/j1/a/e001/stdout.txt/file", "a folder of a kept name");
        scratch.write("work/run/j1/a/e001/left-out.txt", "a disc's own words");
        fs::hard_link(scratch.0.join("outside/log.txt"), session.join("log.txt")).unwrap();
        let large = fs::File::create(session.join("a1.png")).unwrap();
        large.set_len(KEPT_MAX_BYTES + 1).unwrap();
        drop(large);
        let pictures = ["a1.png".to_string(), "gone.png".to_string()];
        assert_eq!(rebuild_session(&work, &session, None, &pictures, HELD_LIMIT), Ok(()));
        assert_eq!(names_in(&session), ["left-out.txt", "script.txt"]);
        assert_eq!(fs::read_to_string(session.join(LEFT_OUT_FILE)).unwrap(), "log.txt\nstdout.txt\na1.png\n");
        assert_eq!(fs::read(scratch.0.join("outside/log.txt")).unwrap(), b"outside");
    }

    #[cfg(unix)]
    #[test]
    fn a_read_error_fails_the_copy_and_keeps_the_old_folder() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("rebuild-read-error");
        let work = scratch.0.join("work");
        let session = work.join("run/j1/a/e001");
        scratch.write("work/run/j1/a/e001/script.txt", "key ENTER\n");
        let log = scratch.write_path("work/run/j1/a/e001/log.txt", "log");
        fs::set_permissions(&log, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&log).is_ok() {
            crate::testutil::skip("this account can read a file without permissions");
            return;
        }
        assert_eq!(rebuild_session(&work, &session, Some("SBRUN rc=0"), &[], HELD_LIMIT), Err(COPY_FAILED));
        assert_eq!(names_in(&session), ["log.txt", "script.txt"]);
        assert!(names_in(&work.join(KEPT_DIR)).is_empty(), "no part of a copy stays");
        fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(fs::read(&log).unwrap(), b"log");
    }

    #[test]
    fn only_a_whole_copy_of_the_jobs_own_is_found() {
        let scratch = Scratch::new("rebuild-copies");
        let work = scratch.0.join("work");
        assert!(kept_copies(&work, "j1").unwrap().is_empty());
        // A copy that was cut short has `~` after its name; the others are another job's, a first session's and a file.
        for name in ["j1+a+e001", "j1+a+e002~", "j2+a+e001", "j1+s1", "j1+a+b+c"] {
            scratch.write(&format!("work/kept/{name}/log.txt"), "log");
        }
        scratch.write("work/kept/j1+a+e003", "a file");
        link_dir(&work.join("kept/j2+a+e001"), &work.join("kept/j1+a+e004"));
        let found: Vec<_> = kept_copies(&work, "j1").unwrap().into_iter().collect();
        let own = ("a".to_string(), "e001".to_string());
        assert_eq!(found, [(own, work.join("kept/j1+a+e001"))]);
    }

    #[test]
    fn a_noted_session_is_cleared_when_it_can_be_deleted() {
        let scratch = Scratch::new("rebuild-noted");
        let work = scratch.0.join("work");
        let list = work.join(UNCLEAN_FILE);
        fs::create_dir_all(&work).unwrap();
        assert!(clear_uncleaned(&work, HELD_LIMIT), "nothing is noted");
        scratch.write("work/run/j1/a/e001/state/file", "left");
        scratch.write("work/run/j1/a/e002/log.txt", "not noted");
        scratch.write("work/run/j1.first/s1/log.txt", "left");
        for names in ["j1/a/e001", "j1.first/s1", "j1/a/e001", "gone/a/e009"] {
            note_uncleaned(&work, names).unwrap();
        }
        assert_eq!(fs::read_to_string(&list).unwrap(), "j1/a/e001\nj1.first/s1\ngone/a/e009\n");
        assert!(clear_uncleaned(&work, HELD_LIMIT));
        assert!(!list.exists());
        assert!(!work.join("run/j1/a/e001").exists() && !work.join("run/j1.first/s1").exists());
        assert!(work.join("run/j1/a/e002/log.txt").is_file());
    }

    #[test]
    fn a_forgotten_session_leaves_the_list_and_the_last_takes_the_file() {
        let scratch = Scratch::new("rebuild-forget");
        let list = scratch.0.join(UNCLEAN_FILE);
        forget_uncleaned(&scratch.0, "j1/a/e001").unwrap();
        note_uncleaned(&scratch.0, "j1/a/e001").unwrap();
        note_uncleaned(&scratch.0, "j1/a/e002").unwrap();
        forget_uncleaned(&scratch.0, "j1/a/e001").unwrap();
        assert_eq!(fs::read_to_string(&list).unwrap(), "j1/a/e002\n");
        forget_uncleaned(&scratch.0, "j1/a/e002").unwrap();
        assert!(!list.exists());
        for names in ["", "j1", "j1/../e001", "j1/a/e001/x", "j1/a/e001\nj1/a/e002"] {
            assert!(note_uncleaned(&scratch.0, names).is_err(), "{names:?}");
        }
        assert!(!list.exists());
    }

    #[test]
    fn a_line_that_names_no_session_deletes_nothing_and_stays() {
        let scratch = Scratch::new("rebuild-bad-lines");
        let work = scratch.0.join("work");
        let list = work.join(UNCLEAN_FILE);
        scratch.write("outside/e001/log.txt", "outside");
        scratch.write("work/disc/d01/log.txt", "disc");
        scratch.write("work/run/j1/a/e001/x/log.txt", "kept");
        scratch.write("work/run/session.lock", "");
        let outside = scratch.0.join("outside").to_str().unwrap().to_string();
        let mut lines: Vec<String> = [
            "j1", "..", "../disc/d01", "j1/../../disc/d01", "j1/a/e001/x", "/j1/a", "j1//a", "j1/a/", "j1\\a\\e001",
            "C:/a/b", " j1/a/e001", "session.lock/a",
        ]
        .map(String::from)
        .to_vec();
        lines.push(outside.clone());
        if link_dir(&scratch.0.join("outside"), &work.join("run/linked")) {
            lines.push("linked/e001".to_string());
        }
        if link_dir(&scratch.0.join("outside"), &work.join("run/j1/linked")) {
            lines.push("j1/linked/e001".to_string());
        }
        for line in lines {
            fs::write(&list, format!("{line}\n")).unwrap();
            assert!(!clear_uncleaned(&work, HELD_LIMIT), "{line:?}");
            assert_eq!(fs::read_to_string(&list).unwrap(), format!("{line}\n"));
        }
        assert!(scratch.0.join("outside/e001/log.txt").is_file());
        assert!(work.join("disc/d01/log.txt").is_file() && work.join("run/j1/a/e001/x/log.txt").is_file());
        // An empty line names nothing; bytes that are not text name nothing that is known.
        fs::write(&list, "\r\n\n").unwrap();
        assert!(clear_uncleaned(&work, HELD_LIMIT) && !list.exists());
        fs::write(&list, b"\xff\n").unwrap();
        assert!(!clear_uncleaned(&work, HELD_LIMIT));
    }
}
