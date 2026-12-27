//! A session's folder after a launch of the second form (agent mode's runtime, step 3, Task 4; MR3-R15, MR3-R16). A
//! disc's program may write in its session folder, so what it left there must be gone before the next contained program
//! starts: the few files lazymkv keeps are copied into a folder of its own below `WORK/kept`, the session folder is
//! deleted whole, and the copy takes its name. `WORK/uncleaned.txt` names the sessions whose folder is not known to be
//! free of a program's files: a session stands there from before its folder is made until its rebuild has worked, so
//! one whose runner was ended in between is found too. Everything here runs under the session lock. Nothing follows a
//! link, and nothing outside `WORK/run`, `WORK/kept` and the list is changed, whatever the list or a session holds.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use lazymkv_platform::{
    read_plain, write_atomic, PLAIN_MORE_THAN_ONE_LINK, PLAIN_NOT_A_PLAIN_FILE, PLAIN_TOO_LARGE,
};

use super::session::{real_folder, LOG_NAME, SCRIPT_NAME, STDOUT_NAME};
use super::{plain_name, LAUNCH_NAME, SESSIONS_DIR};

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
/// How often a deletion, a move or a read is tried, and the pause between two tries: another program (a virus scanner,
/// say) may hold a fresh file open for a moment.
const TRIES: u32 = 10;
const TRY_PAUSE: Duration = Duration::from_millis(10);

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

/// Does `work` until it is done, at most `TRIES` times.
fn tried(work: impl Fn() -> bool) -> bool {
    (0..TRIES).any(|n| {
        if n > 0 {
            std::thread::sleep(TRY_PAUSE);
        }
        work()
    })
}

/// Removes what is at `path`: a folder whole, and a file or a link itself, never what a link points to. True when
/// nothing is there any more.
fn removed(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Err(error) => return error.kind() == io::ErrorKind::NotFound,
        Ok(meta) if meta.is_dir() => drop(fs::remove_dir_all(path)),
        // A link to a folder is removed as a folder on Windows; `remove_dir` takes nothing that holds an entry.
        Ok(_) => drop(fs::remove_file(path).or_else(|_| fs::remove_dir(path))),
    }
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

/// Removes the folder of the session `names`: true when it is not there any more. A text that is no session's names, or
/// a folder above the session that is a link or a file, removes nothing (false).
pub(super) fn remove_session(work: &Path, names: &str) -> bool {
    let Some(parts) = session_parts(names) else { return false };
    let mut path = work.join(SESSIONS_DIR);
    for part in parts {
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => path.push(part),
            // Nothing below a missing folder can exist.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
            _ => return false,
        }
    }
    tried(|| removed(&path))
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
/// (`COPY_FAILED`): then there is none, and the session folder was not touched.
pub fn rebuild_session(
    work: &Path,
    session: &Path,
    line: Option<&str>,
    pictures: &[String],
) -> Result<(), &'static str> {
    let names = names_of(work, session).ok_or(COPY_FAILED)?;
    let kept = kept_folder(work, &names);
    copy_kept(session, &kept, line, pictures).map_err(|_| COPY_FAILED)?;
    if !remove_session(work, &names) {
        return Err(DELETE_FAILED);
    }
    if !tried(|| fs::rename(&kept, session).is_ok()) {
        return Err(MOVE_FAILED);
    }
    // It goes only when it is empty.
    let _ = fs::remove_dir(work.join(KEPT_DIR));
    Ok(())
}

/// Makes the folder `kept` with the kept files of `session`. It is written under its name and `PART_END` and takes its
/// own name last, so that a folder of that name is always whole, also when the runner is ended in between.
fn copy_kept(session: &Path, kept: &Path, line: Option<&str>, pictures: &[String]) -> io::Result<()> {
    let parent = kept.parent().ok_or(io::ErrorKind::InvalidInput)?;
    match fs::create_dir(parent) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let mut part = kept.as_os_str().to_os_string();
    part.push(PART_END);
    let part = PathBuf::from(part);
    // The copy of an earlier session of the same name is of no more use.
    if !real_folder(parent) || !removed(kept) || !removed(&part) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::create_dir(&part)?;
    let written = write_kept(session, &part, line, pictures);
    if written.is_ok() && tried(|| fs::rename(&part, kept).is_ok()) {
        return Ok(());
    }
    removed(&part);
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
/// left the list stays as it is.
pub fn clear_uncleaned(work: &Path) -> bool {
    let text = match read_list(work) {
        Ok(Some(text)) => text,
        Ok(None) => return true,
        Err(_) => return false,
    };
    let lines = text.lines().filter(|line| !line.is_empty());
    let all_gone = lines.fold(true, |all, names| remove_session(work, names) && all);
    all_gone && fs::remove_file(work.join(UNCLEAN_FILE)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{link_dir, link_file};
    use lazymkv_core::testsupport::{Scratch, ScratchExt};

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
        assert_eq!(rebuild_session(&work, &session, Some("SBRUN rc=0 cause=exit"), &pictures), Ok(()));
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
        assert_eq!(rebuild_session(&work, &session, None, &pictures), Ok(()));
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
        assert_eq!(rebuild_session(&work, &session, Some("SBRUN rc=0"), &[]), Ok(()));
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
        assert_eq!(rebuild_session(&work, &session, None, &[]), Err(COPY_FAILED));
        assert_eq!(names_in(&session), ["left", "log.txt"]);
        // Nothing outside `run` is a session.
        scratch.write("work/disc/d01/x/log.txt", "disc");
        for other in ["disc/d01/x", "run/j1", "run", "run/j1/../../disc/d01"] {
            assert_eq!(rebuild_session(&work, &work.join(other), None, &[]), Err(COPY_FAILED), "{other}");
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
        assert_eq!(rebuild_session(&work, &session, None, &pictures), Ok(()));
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
        assert_eq!(rebuild_session(&work, &session, Some("SBRUN rc=0"), &[]), Err(COPY_FAILED));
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
        assert!(clear_uncleaned(&work), "nothing is noted");
        scratch.write("work/run/j1/a/e001/state/file", "left");
        scratch.write("work/run/j1/a/e002/log.txt", "not noted");
        scratch.write("work/run/j1.first/s1/log.txt", "left");
        for names in ["j1/a/e001", "j1.first/s1", "j1/a/e001", "gone/a/e009"] {
            note_uncleaned(&work, names).unwrap();
        }
        assert_eq!(fs::read_to_string(&list).unwrap(), "j1/a/e001\nj1.first/s1\ngone/a/e009\n");
        assert!(clear_uncleaned(&work));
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
            assert!(!clear_uncleaned(&work), "{line:?}");
            assert_eq!(fs::read_to_string(&list).unwrap(), format!("{line}\n"));
        }
        assert!(scratch.0.join("outside/e001/log.txt").is_file());
        assert!(work.join("disc/d01/log.txt").is_file() && work.join("run/j1/a/e001/x/log.txt").is_file());
        // An empty line names nothing; bytes that are not text name nothing that is known.
        fs::write(&list, "\r\n\n").unwrap();
        assert!(clear_uncleaned(&work) && !list.exists());
        fs::write(&list, b"\xff\n").unwrap();
        assert!(!clear_uncleaned(&work));
    }
}
