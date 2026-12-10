//! This module builds a menu map from an agent's answers (agent mode step 4): the map folder made new, the explorer
//! merge (`explore.rs`), the pictures of labels (`picture.rs`), and what the stages share: the map's load and its save
//! with the files staged for it (all or nothing, MB-14), and the reads of a session folder (MB-10). The decisions on
//! values are `lazymkv_core::menu::merge`'s. No error text holds a label, a reading, a log line or a path under the
//! sessions folder.

mod explore;
pub mod picture;

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use lazymkv_core::menu::log::{effect_of, parse, SessionLog};
use lazymkv_core::menu::merge::effect_value;
use lazymkv_core::menu::write::{new_map, to_text};
use lazymkv_core::menu::{validate, FILE_NAME, MAP_MAX_BYTES};
use lazymkv_platform::read_plain;
use serde_json::Value;

pub use explore::{merge_explorer, ExploreReport};

/// The most bytes a session's `script.txt` may hold to be copied into a map (the trial's limit).
pub const SCRIPT_MAX_BYTES: u64 = 1_048_576;

/// The most bytes a session's `log.txt` may hold to be read (the trial's limit).
pub const LOG_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Why a stage of the builder wrote nothing: one sentence in fixed words, with ids and counts only. Def: MB-14.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildError(pub String);

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BuildError {}

pub(crate) fn fail(text: impl Into<String>) -> BuildError {
    BuildError(text.into())
}

/// Makes `map_dir` (it must not exist; its parent folders are made when missing) holding only the map file of an
/// empty map that passes `validate`: no choices, Play not explored, the start not scripted, `disc.format` null and
/// `made` as given (MB-7). Nothing is made when the map would not validate. Def: MB-14.
pub fn create_map(
    map_dir: &Path,
    slug: &str,
    disc_id_sha1: Option<&str>,
    listing_sig: Option<&str>,
    made: Value,
) -> Result<(), BuildError> {
    let map = new_map(slug, disc_id_sha1, listing_sig, None, made);
    let problems = validate(&map);
    if !problems.is_empty() {
        return Err(fail(format!("the new map does not validate ({} problems)", problems.len())));
    }
    if let Some(parent) = map_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|_| fail("the map folder could not be made"))?;
    }
    match fs::create_dir(map_dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(fail("the map folder already exists")),
        Err(_) => return Err(fail("the map folder could not be made")),
        Ok(()) => {}
    }
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(map_dir.join(FILE_NAME))
        .and_then(|mut file| file.write_all(to_text(&map).as_bytes()));
    if written.is_err() {
        let _ = fs::remove_dir_all(map_dir);
        return Err(fail("the map file could not be written"));
    }
    Ok(())
}

/// The map of `map_dir`, read as a plain file of at most `MAP_MAX_BYTES` (MB-10) and refused unless it passes
/// `validate` (the error gives the count of problems, never their words, which can quote the map). Def: MB-6.
pub fn load_map(map_dir: &Path) -> Result<Value, BuildError> {
    let bytes =
        read_plain(&map_dir.join(FILE_NAME), MAP_MAX_BYTES).map_err(|_| fail("the map file cannot be read"))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| fail("the map file is not JSON"))?;
    let map: Value = serde_json::from_str(text).map_err(|_| fail("the map file is not JSON"))?;
    let problems = validate(&map);
    if !problems.is_empty() {
        return Err(fail(format!("the map does not validate ({} problems)", problems.len())));
    }
    Ok(map)
}

/// The path with every link resolved, as Python's `os.path.realpath` gives it: made absolute, each part that is a
/// link replaced by its target (at most 40 links), `.` dropped and `..` taking off the part before it; a part that
/// does not exist is kept as written. Def: MB-10.
pub(crate) fn real_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|dir| dir.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    let push_all = |rest: &mut Vec<PathBuf>, path: &Path| {
        rest.extend(path.components().rev().map(|c| PathBuf::from(c.as_os_str())));
    };
    let mut rest = Vec::new();
    push_all(&mut rest, &absolute);
    let (mut done, mut links) = (PathBuf::new(), 0);
    while let Some(part) = rest.pop() {
        match part.components().next() {
            Some(Component::CurDir) | None => {}
            Some(Component::ParentDir) => {
                done.pop();
            }
            Some(Component::Prefix(_)) | Some(Component::RootDir) => done.push(&part),
            Some(Component::Normal(_)) => {
                let next = done.join(&part);
                let link = fs::symlink_metadata(&next).is_ok_and(|m| m.file_type().is_symlink());
                match fs::read_link(&next) {
                    Ok(target) if link && links < 40 => {
                        links += 1;
                        if target.is_absolute() {
                            done = PathBuf::new();
                        }
                        push_all(&mut rest, &target);
                    }
                    _ => done = next,
                }
            }
        }
    }
    done
}

/// `path`'s real path when it lies inside `base`'s real path and is not that folder itself (the trial's `_inside`);
/// `None` otherwise. Def: MB-10.
pub(crate) fn inside(base: &Path, path: &Path) -> Option<PathBuf> {
    let base = real_path(base);
    let real = real_path(path);
    (real != base && real.starts_with(&base)).then_some(real)
}

const NO_FOLDER: &str = "no session folder";
const UNREADABLE: &str = "session log unreadable";
const NOT_TRUSTED: &str = "session log not trusted: ";

/// The reason the trial gives for a log that `read_plain` refused: `session log not trusted: ` and `not a plain
/// file`, `more than one link` or `too large`; a refused open (no right to it) counts as not a plain file, as the
/// trial's open does; any other failure is `session log unreadable`.
fn log_refusal(error: &io::Error) -> String {
    let words = match error.kind() {
        io::ErrorKind::InvalidInput => match error.get_ref().map(ToString::to_string).as_deref() {
            Some("not a plain file") => "not a plain file",
            Some("more than one link") => "more than one link",
            Some("over the size limit") => "too large",
            _ => return UNREADABLE.to_string(),
        },
        io::ErrorKind::PermissionDenied => "not a plain file",
        _ => return UNREADABLE.to_string(),
    };
    format!("{NOT_TRUSTED}{words}")
}

/// The log of the session folder `folder` (a real path), or the trial's reason there is none: `no session folder`
/// (missing, or not a folder), `session log unreadable` (the folder cannot be listed, or the read failed), or
/// `session log not trusted: <why>` (see `log_refusal`). A folder without a `log.txt` has an empty log. The log is
/// read only through `read_plain` with `LOG_MAX_BYTES` (MB-10).
pub(crate) fn session_log(folder: &Path) -> Result<SessionLog, String> {
    match fs::symlink_metadata(folder) {
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
            return Err(NO_FOLDER.to_string())
        }
        Err(_) => return Err(UNREADABLE.to_string()),
        Ok(m) if m.file_type().is_symlink() => return Err(UNREADABLE.to_string()),
        Ok(m) if !m.is_dir() => return Err(NO_FOLDER.to_string()),
        Ok(_) => {}
    }
    if fs::read_dir(folder).is_err() {
        return Err(UNREADABLE.to_string());
    }
    match read_plain(&folder.join("log.txt"), LOG_MAX_BYTES) {
        Ok(bytes) => Ok(parse(&bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(parse(b"")),
        Err(e) => Err(log_refusal(&e)),
    }
}

/// The effect a session's log gives, as the map stores it, with an empty reason; or no effect and the reason (the
/// log's own, or the reason there is no log).
pub(crate) fn effect_with_reason(read: &Result<SessionLog, String>) -> (Option<Value>, String) {
    match read {
        Ok(log) => match effect_of(log) {
            Ok(effect) => (Some(effect_value(&effect)), String::new()),
            Err(reason) => (None, reason.to_string()),
        },
        Err(reason) => (None, reason.clone()),
    }
}

/// The bytes of the script at `path` when its real path is inside `sessions` and it reads through `read_plain` within
/// `SCRIPT_MAX_BYTES`; `None` otherwise. Def: MB-10.
pub(crate) fn read_script(sessions: &Path, path: &Path) -> Option<Vec<u8>> {
    read_plain(&inside(sessions, path)?, SCRIPT_MAX_BYTES).ok()
}

/// Files to put into a map folder: written first into a hidden `.merge-` folder inside it and moved into place only
/// with the map, by `save_with_staged`. The hidden folder is removed when this is dropped, unless a failed save could
/// not put the folder back as it was. Def: MB-14.
pub(crate) struct Staging {
    map_dir: PathBuf,
    dir: PathBuf,
    /// (staged file, final path), in the order they were staged.
    moves: Vec<(PathBuf, PathBuf)>,
    /// Never goes back, so a staged name is never used twice.
    count: usize,
    keep: bool,
}

impl Staging {
    /// A new hidden staging folder in `map_dir`.
    pub(crate) fn new(map_dir: &Path) -> Result<Staging, BuildError> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        for _ in 0..100 {
            let n = COUNT.fetch_add(1, Ordering::SeqCst);
            let dir = map_dir.join(format!(".merge-{}-{n}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => {
                    return Ok(Staging { map_dir: map_dir.to_path_buf(), dir, moves: Vec::new(), count: 0, keep: false })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(_) => break,
            }
        }
        Err(fail("a staging folder could not be made"))
    }

    /// A new staged file's path for the map folder's `rel` (a `/`-separated relative path).
    fn path(&mut self, rel: &str) -> PathBuf {
        let staged = self.dir.join(self.count.to_string());
        self.count += 1;
        self.moves.push((staged.clone(), self.map_dir.join(rel)));
        staged
    }

    /// Stages `bytes` as `scripts/<name>.txt` and returns that relative path.
    pub(crate) fn script(&mut self, bytes: &[u8], name: &str) -> Result<String, BuildError> {
        let rel = format!("scripts/{name}.txt");
        let staged = self.path(&rel);
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(staged)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(|_| fail(format!("the script of {name} could not be staged")))?;
        Ok(rel)
    }

    /// Stages the label picture `img/<id>.png` cut from the session folder `session` at `shot` (`whole`: the whole
    /// half-size frame) and returns that relative path; `None` when there is no log or no picture.
    pub(crate) fn image(
        &mut self,
        session: &Path,
        log: Option<&SessionLog>,
        id: &str,
        shot: Option<&str>,
        whole: bool,
    ) -> Result<Option<String>, BuildError> {
        let Some(log) = log else {
            return Ok(None);
        };
        let rel = format!("img/{id}.png");
        let staged = self.path(&rel);
        match picture::label_image(session, log, &staged, shot, whole) {
            Ok(true) => Ok(Some(rel)),
            Ok(false) => {
                self.moves.pop();
                Ok(None)
            }
            Err(_) => Err(fail(format!("the label picture of {id} could not be made"))),
        }
    }

    /// Forgets every file staged for `rel` (a picture of a session whose script is no longer the one kept).
    pub(crate) fn forget(&mut self, rel: &str) {
        let target = self.map_dir.join(rel);
        self.moves.retain(|(_, f)| *f != target);
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

/// What a save has changed so far, to undo it.
#[derive(Default)]
struct Done {
    wrote_tmp: bool,
    made_dirs: Vec<PathBuf>,
    backups: Vec<(PathBuf, PathBuf)>,
    placed: Vec<PathBuf>,
}

fn save_steps(map_dir: &Path, map: &Value, staging: &Staging, finals: &[PathBuf], done: &mut Done) -> io::Result<()> {
    let tmp = map_dir.join(format!("{FILE_NAME}.tmp"));
    let mut file = fs::File::create(&tmp)?;
    done.wrote_tmp = true;
    file.write_all(to_text(map).as_bytes())?;
    drop(file);
    for target in finals {
        let folder = target.parent().unwrap_or(map_dir);
        if !folder.is_dir() {
            fs::create_dir_all(folder)?;
            done.made_dirs.push(folder.to_path_buf());
        }
        if fs::symlink_metadata(target).is_ok() {
            let backup = staging.dir.join(format!("old-{}", done.backups.len()));
            fs::rename(target, &backup)?;
            done.backups.push((target.clone(), backup));
        }
    }
    for (staged, target) in &staging.moves {
        fs::rename(staged, target)?;
        done.placed.push(target.clone());
    }
    fs::rename(&tmp, map_dir.join(FILE_NAME))
}

/// Validates `map` and saves it with the staged files, all or nothing: the map's text goes to a temporary file first;
/// every file about to be replaced is moved into the staging folder as a backup; the staged files are moved in; the
/// temporary file is renamed over the map. On any failure the backups are put back and the files and folders that
/// were new are removed, so the folder is as it was; when that too fails the error says so and the staging folder is
/// kept. A map that does not validate writes nothing (the error gives the count of problems). Def: MB-14.
pub(crate) fn save_with_staged(map_dir: &Path, map: &Value, staging: &mut Staging) -> Result<(), BuildError> {
    let problems = validate(map);
    if !problems.is_empty() {
        return Err(fail(format!("the merged map does not validate ({} problems)", problems.len())));
    }
    let mut finals: Vec<PathBuf> = Vec::new();
    for (_, target) in &staging.moves {
        if !finals.contains(target) {
            finals.push(target.clone());
        }
    }
    let mut done = Done::default();
    let Err(error) = save_steps(map_dir, map, staging, &finals, &mut done) else {
        return Ok(());
    };
    let mut undo = |result: io::Result<()>| {
        if result.is_err_and(|e| e.kind() != io::ErrorKind::NotFound) {
            staging.keep = true;
        }
    };
    for target in &finals {
        if let Some((_, backup)) = done.backups.iter().find(|(t, _)| t == target) {
            undo(fs::rename(backup, target));
        } else if done.placed.contains(target) {
            undo(fs::remove_file(target));
        }
    }
    for folder in done.made_dirs.iter().rev() {
        undo(fs::remove_dir(folder));
    }
    if done.wrote_tmp {
        undo(fs::remove_file(map_dir.join(format!("{FILE_NAME}.tmp"))));
    }
    let mut text = format!("the map could not be saved ({:?})", error.kind());
    if staging.keep {
        let name = staging.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        text.push_str(&format!("; the map folder was not fully restored, what could not be put back is in {name}"));
    }
    Err(fail(text))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lazymkv_core::menu::write::to_text;
    use lazymkv_core::menu::FILE_NAME;
    use lazymkv_core::testsupport::{menu_log_text, Scratch};
    use serde_json::json;

    use super::*;

    fn reason(folder: &std::path::Path) -> String {
        session_log(folder).unwrap_err()
    }

    #[test]
    fn each_log_failure_has_the_references_reason() {
        let scratch = Scratch::new("menu-session-log");
        let root = &scratch.0;
        assert_eq!(reason(&root.join("missing")), "no session folder");
        fs::write(root.join("a-file"), "x").unwrap();
        assert_eq!(reason(&root.join("a-file")), "no session folder");

        let twice = root.join("twice");
        fs::create_dir(&twice).unwrap();
        fs::write(twice.join("log.txt"), menu_log_text("00800", 2, 4095, false, 4.25)).unwrap();
        assert!(session_log(&twice).is_ok());
        fs::hard_link(twice.join("log.txt"), root.join("second-name")).unwrap();
        assert_eq!(reason(&twice), "session log not trusted: more than one link");

        let folder_log = root.join("folder-log");
        fs::create_dir_all(folder_log.join("log.txt")).unwrap();
        assert_eq!(reason(&folder_log), "session log not trusted: not a plain file");

        let big = root.join("big");
        fs::create_dir(&big).unwrap();
        let file = fs::File::create(big.join("log.txt")).unwrap();
        file.set_len(LOG_MAX_BYTES + 1).unwrap();
        assert_eq!(reason(&big), "session log not trusted: too large");

        // No log at all is an empty log: the effect's own reason follows.
        let empty = root.join("empty");
        fs::create_dir(&empty).unwrap();
        assert_eq!(effect_with_reason(&session_log(&empty)), (None, "no final state".to_string()));
        assert_eq!(effect_with_reason(&session_log(&root.join("missing"))), (None, "no session folder".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn a_session_folder_that_cannot_be_listed_is_unreadable() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("menu-session-closed");
        let closed = scratch.0.join("closed");
        fs::create_dir(&closed).unwrap();
        fs::write(closed.join("log.txt"), "x").unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        let got = session_log(&closed);
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
        if fs::read_dir("/").is_ok() && got.is_ok() {
            // Running with every right (as root): the folder is listed anyway.
            return;
        }
        assert_eq!(got.unwrap_err(), "session log unreadable");
    }

    #[cfg(unix)]
    #[test]
    fn a_path_is_inside_only_when_its_real_path_is_below_the_folder() {
        let scratch = Scratch::new("menu-inside");
        let base = scratch.0.join("sessions");
        fs::create_dir_all(base.join("f/e001")).unwrap();
        fs::create_dir_all(scratch.0.join("away")).unwrap();
        std::os::unix::fs::symlink(scratch.0.join("away"), base.join("f/e002")).unwrap();
        std::os::unix::fs::symlink(base.join("f/e001"), base.join("f/e003")).unwrap();
        std::os::unix::fs::symlink(scratch.0.join("nowhere"), base.join("f/e004")).unwrap();
        assert!(inside(&base, &base.join("f/e001")).is_some());
        assert!(inside(&base, &base.join("f/e009")).is_some(), "a missing folder may be inside");
        assert!(inside(&base, &base.join("f/e002")).is_none());
        assert_eq!(inside(&base, &base.join("f/e003")).unwrap().file_name().unwrap(), "e001");
        assert!(inside(&base, &base.join("f/e004")).is_none(), "a dangling link is followed as Python does");
        assert!(inside(&base, &base.join("f/../..")).is_none());
        assert!(inside(&base, &base).is_none());
        assert!(inside(&base, &base.join("f/..")).is_none());
    }

    #[test]
    fn create_map_writes_an_empty_valid_map_and_load_map_reads_it() {
        let scratch = Scratch::new("menu-create");
        let dir = scratch.0.join("maps/made-up-1");
        create_map(&dir, "made-up-1", Some("ab"), None, json!({"by": "agent-explorer"})).unwrap();
        let names: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, [FILE_NAME]);
        let map = load_map(&dir).unwrap();
        let disc = json!({"slug": "made-up-1", "disc_id_sha1": "ab", "listing_sig": null, "format": null});
        assert_eq!(map["disc"], disc);
        assert_eq!(fs::read_to_string(dir.join(FILE_NAME)).unwrap(), to_text(&map));
    }

    #[test]
    fn load_map_refuses_a_map_that_does_not_validate() {
        let scratch = Scratch::new("menu-load");
        let dir = scratch.0.join("map");
        create_map(&dir, "made-up-1", None, None, json!({})).unwrap();
        let mut map = load_map(&dir).unwrap();
        map["choices"] = json!([{"id": "made-up label"}]);
        fs::write(dir.join(FILE_NAME), to_text(&map)).unwrap();
        let error = load_map(&dir).unwrap_err();
        assert!(error.0.starts_with("the map does not validate ("), "{}", error.0);
        assert!(!error.0.contains("made-up"), "no value of the map in the error");
        fs::write(dir.join(FILE_NAME), "{").unwrap();
        assert_eq!(load_map(&dir).unwrap_err().0, "the map file is not JSON");
        fs::remove_file(dir.join(FILE_NAME)).unwrap();
        assert_eq!(load_map(&dir).unwrap_err().0, "the map file cannot be read");
    }

    #[test]
    fn a_bad_slug_makes_no_folder() {
        let scratch = Scratch::new("menu-create-bad");
        let dir = scratch.0.join("map");
        let error = create_map(&dir, "Not A Slug", None, None, json!({})).unwrap_err();
        assert!(error.0.starts_with("the new map does not validate ("), "{}", error.0);
        assert!(!dir.exists());
    }
}
