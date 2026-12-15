//! This module builds a menu map from an agent's answers (agent mode step 4): the map folder made new, the explorer
//! merge (`explore.rs`), the blind check (`confirm.rs`), the pictures of labels (`picture.rs`), and what the stages
//! share: the map's load and its save with the files staged for it (all or nothing, MB-14), and the reads of a session
//! folder (MB-10). `build.rs` runs the stages over an inputs file's names (`build_all`, MB-13). The decisions on
//! values are `lazymkv_core::menu::merge`'s and `lazymkv_core::menu::settle`'s. No
//! error text holds a label, a reading, a log line or a path under the sessions folder.

mod build;
mod confirm;
mod explore;
pub mod picture;
mod replays;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use lazymkv_core::menu::log::{effect_of, parse, SessionLog};
use lazymkv_core::menu::merge::{effect_value, NOT_TRUSTED};
use lazymkv_core::menu::write::{new_map, to_text};
use lazymkv_core::menu::{validate, FILE_NAME, MAP_MAX_BYTES};
use lazymkv_platform::{read_plain, PLAIN_MORE_THAN_ONE_LINK, PLAIN_NOT_A_PLAIN_FILE, PLAIN_TOO_LARGE};
use serde_json::Value;

pub use build::{
    build_all, read_inputs, Build, BuildFailure, BuildInputs, BuildOutcome, BuildStart, CheckerInput, ExplorerInput,
    Frame, INPUTS_FORM, INPUTS_MAX_BYTES,
};
pub use confirm::{check_entries, confirm, disputed, needs_guard, CheckEntry, Checked, Checks, ConfirmReport};
pub use explore::{merge_explorer, ExploreReport};
pub(crate) use replays::script_problem;
pub use replays::{apply_replays, ReplayReport, ReplayRun};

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

/// `1 problem` or `N problems`.
pub(crate) fn problem_count(count: usize) -> String {
    if count == 1 {
        "1 problem".to_string()
    } else {
        format!("{count} problems")
    }
}

/// Makes `map_dir` (it must not exist; its parent folders are made when missing, and taken away again when the call
/// fails) holding only the map file of an empty map that passes `validate`: no choices, Play not explored, the start
/// not scripted, `disc.format` null and `made` as given (MB-7). Nothing is made when the map would not validate.
/// Def: MB-14.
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
        return Err(fail(format!("the new map does not validate ({})", problem_count(problems.len()))));
    }
    let parent = map_dir.parent().filter(|p| !p.as_os_str().is_empty());
    // The parent folders this call makes, innermost first, so a failure takes them away again.
    let made: Vec<&Path> = parent
        .map(|p| {
            let missing = |a: &&Path| !a.as_os_str().is_empty() && fs::symlink_metadata(a).is_err();
            p.ancestors().take_while(missing).collect()
        })
        .unwrap_or_default();
    let undo_parents = || {
        for folder in &made {
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
    };
    if let Some(parent) = parent {
        if fs::create_dir_all(parent).is_err() {
            undo_parents();
            return Err(fail("the map folder could not be made"));
        }
    }
    match fs::create_dir(map_dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(fail("the map folder already exists")),
        Err(_) => {
            undo_parents();
            return Err(fail("the map folder could not be made"));
        }
        Ok(()) => {}
    }
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(map_dir.join(FILE_NAME))
        .and_then(|mut file| file.write_all(to_text(&map).as_bytes()));
    if written.is_err() {
        let _ = fs::remove_dir_all(map_dir);
        undo_parents();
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
        return Err(fail(format!("the map does not validate ({})", problem_count(problems.len()))));
    }
    Ok(map)
}

/// `path`'s real path when it lies inside `base`'s real path and is not that folder itself (the trial's `_inside`);
/// `None` otherwise. Both are resolved by the system (`fs::canonicalize`), which follows every link to its end or
/// refuses. A path that is simply missing (not a link) is its parent's real path with its own name, so a missing
/// session folder or script is still judged inside and then fails as missing. Anything else that does not resolve (a
/// link loop, too many links, a dangling link, a part without the right to look) is outside. Two answers differ from
/// the trial's on purpose, and both fail safe: a dangling link, and a session whose role folder is missing, are
/// outside here, where Python's `realpath` resolves them without looking; neither comes from a real run. Def: MB-10,
/// MB-E2.
pub(crate) fn inside(base: &Path, path: &Path) -> Option<PathBuf> {
    let base = fs::canonicalize(base).ok()?;
    let real = match fs::canonicalize(path) {
        Ok(real) => real,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let missing = matches!(fs::symlink_metadata(path), Err(e) if e.kind() == io::ErrorKind::NotFound);
            if !missing {
                return None;
            }
            let parent = path.parent().filter(|p| !p.as_os_str().is_empty())?;
            fs::canonicalize(parent).ok()?.join(path.file_name()?)
        }
        Err(_) => return None,
    };
    (real != base && real.starts_with(&base)).then_some(real)
}

#[cfg(test)]
thread_local! {
    /// How many times `session_log` ran on this thread (a test counts the reads of one stage with it).
    pub(crate) static LOG_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const NO_FOLDER: &str = "no session folder";
const UNREADABLE: &str = "session log unreadable";

/// The reason the trial gives for a log that `read_plain` refused: `session log not trusted: ` and `not a plain
/// file`, `more than one link` or `too large` (known by `read_plain`'s own refusal texts); a refused open (no right to
/// it) counts as not a plain file, as the trial's open does; any other failure is `session log unreadable`.
fn log_refusal(error: &io::Error) -> String {
    let words = match error.kind() {
        io::ErrorKind::InvalidInput => match error.get_ref().map(ToString::to_string).as_deref() {
            Some(PLAIN_NOT_A_PLAIN_FILE) => "not a plain file",
            Some(PLAIN_MORE_THAN_ONE_LINK) => "more than one link",
            Some(PLAIN_TOO_LARGE) => "too large",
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
    #[cfg(test)]
    LOG_READS.with(|n| n.set(n.get() + 1));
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

    /// Stages the label picture `img/<id>.png` cut from the session folder `session` at `place` (read from its log by
    /// `picture::label_place`; `whole`: the whole half-size frame) and returns that relative path; `None` when there is
    /// no log (`place` is `None`) or no picture.
    pub(crate) fn image(
        &mut self,
        session: &Path,
        place: Option<&picture::LabelPlace>,
        id: &str,
        whole: bool,
    ) -> Result<Option<String>, BuildError> {
        let Some(place) = place else {
            return Ok(None);
        };
        let rel = format!("img/{id}.png");
        let staged = self.path(&rel);
        match picture::label_image_at(session, place, &staged, whole) {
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

#[cfg(test)]
thread_local! {
    /// A test's failure put into the next save on this thread: the save fails when it has moved this many staged files
    /// into place (before the next move, or before the map's own rename).
    pub(crate) static FAIL_SAVE_AFTER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// The injected failure of `FAIL_SAVE_AFTER`, when it is due; never outside the tests.
fn injected_failure(_placed: usize) -> io::Result<()> {
    #[cfg(test)]
    if FAIL_SAVE_AFTER.with(|at| at.get() == Some(_placed)) {
        FAIL_SAVE_AFTER.with(|at| at.set(None));
        return Err(io::Error::other("a failure put in by a test"));
    }
    Ok(())
}

/// The temporary map file of a save: inside the save's own staging folder, so its name is never shared (FR-11).
fn temporary_map(staging: &Staging) -> PathBuf {
    staging.dir.join(format!("{FILE_NAME}.tmp"))
}

fn save_steps(map_dir: &Path, map: &Value, staging: &Staging, finals: &[PathBuf], done: &mut Done) -> io::Result<()> {
    let tmp = temporary_map(staging);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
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
        injected_failure(done.placed.len())?;
        fs::rename(staged, target)?;
        done.placed.push(target.clone());
    }
    injected_failure(done.placed.len())?;
    fs::rename(&tmp, map_dir.join(FILE_NAME))
}

/// Validates `map` and saves it with the staged files, all or nothing: the map's text goes to a temporary file in the
/// staging folder first (on the same volume, its name never shared with another save; FR-11); every file about to be
/// replaced is moved into the staging folder as a backup; the staged files are moved in; the temporary file is
/// renamed over the map. On any failure the backups are put back and the files and folders that
/// were new are removed, so the folder is as it was; when that too fails the error says so and the staging folder is
/// kept. A map that does not validate writes nothing (the error gives the count of problems). Def: MB-14.
pub(crate) fn save_with_staged(map_dir: &Path, map: &Value, staging: &mut Staging) -> Result<(), BuildError> {
    let problems = validate(map);
    if !problems.is_empty() {
        return Err(fail(format!("the merged map does not validate ({})", problem_count(problems.len()))));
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
    let tmp = temporary_map(staging);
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
        undo(fs::remove_file(&tmp));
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

    const AWAY_BYTES: &[u8] = b"# made-up script outside the sessions folder\nDOWN\n";

    /// A scratch with `sessions/f/e001` (a session with a script) and `away` (a folder outside with a script).
    struct Layout {
        scratch: Scratch,
        base: std::path::PathBuf,
        away: std::path::PathBuf,
    }

    fn layout(tag: &str) -> Layout {
        let scratch = Scratch::new(tag);
        let base = scratch.0.join("sessions");
        fs::create_dir_all(base.join("f/e001")).unwrap();
        fs::write(base.join("f/e001/script.txt"), "ENTER\n").unwrap();
        let away = scratch.0.join("away");
        fs::create_dir_all(&away).unwrap();
        fs::write(away.join("script.txt"), AWAY_BYTES).unwrap();
        fs::write(away.join("log.txt"), menu_log_text("00800", 2, 4095, false, 4.25)).unwrap();
        Layout { scratch, base, away }
    }

    use crate::testutil::link_dir as link;

    /// `sessions/f/<name>` made a link through 41 links in `sessions/f` to the folder outside, each target relative;
    /// `false` when links cannot be made here.
    fn chain(l: &Layout, name: &str) -> bool {
        use std::path::Path;
        let f = l.base.join("f");
        if !link(&Path::new("..").join("..").join("away"), &f.join("l41")) {
            return false;
        }
        for n in 1..41 {
            assert!(link(Path::new(&format!("l{}", n + 1)), &f.join(format!("l{n}"))));
        }
        assert!(link(Path::new("l1"), &f.join(name)));
        assert!(l.away.join("script.txt").is_file());
        true
    }

    #[test]
    fn a_chain_of_forty_one_links_out_of_the_sessions_folder_is_outside() {
        let l = layout("menu-inside-chain");
        if !chain(&l, "e002") {
            return;
        }
        assert_eq!(inside(&l.base, &l.base.join("f/e002/script.txt")), None);
        assert_eq!(inside(&l.base, &l.base.join("f/e002")), None);
        assert_eq!(read_script(&l.base, &l.base.join("f/e002/script.txt")), None);
    }

    /// Every file's bytes under `dir`.
    fn all_bytes(dir: &std::path::Path, out: &mut Vec<Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                all_bytes(&path, out);
            } else {
                out.push(fs::read(&path).unwrap());
            }
        }
    }

    #[test]
    fn a_merge_does_not_copy_a_script_reached_through_a_link_chain() {
        use lazymkv_core::menu::answer::{ChoiceClaim, ExplorerAnswer, StartClaim};
        use lazymkv_core::menu::{Applies, Kind, Surface};
        let l = layout("menu-merge-chain");
        if !chain(&l, "e002") {
            return;
        }
        let map_dir = l.scratch.0.join("map");
        create_map(&map_dir, "made-up-1", None, None, json!({})).unwrap();
        let answer = ExplorerAnswer {
            start: StartClaim { session: "e001".into(), passed: vec![], seconds_to_menu: None },
            play: None,
            choices: vec![ChoiceClaim {
                section: "Audio".into(),
                label: "Made-up".into(),
                kind: Kind::Audio,
                surface: Surface::Main,
                applies: Applies::AtPlay,
                session: "e002".into(),
                label_shot: "a1".into(),
            }],
            not_mapped: vec![],
            quirks: vec![],
            blocker: String::new(),
        };
        let report = merge_explorer(&map_dir, &answer, &l.base, "f").unwrap();
        assert_eq!((report.claims_dropped, report.choices_found), (1, 0));
        let mut files = Vec::new();
        all_bytes(&map_dir, &mut files);
        assert!(!files.iter().any(|bytes| bytes == AWAY_BYTES), "the outside script was copied");
    }

    #[test]
    fn a_link_to_another_session_inside_is_inside() {
        let l = layout("menu-inside-sibling");
        if !link(&l.base.join("f").join("e001"), &l.base.join("f").join("e003")) {
            return;
        }
        let real = inside(&l.base, &l.base.join("f/e003")).unwrap();
        assert_eq!(real.file_name().unwrap(), "e001");
        assert_eq!(read_script(&l.base, &l.base.join("f/e003/script.txt")).unwrap(), b"ENTER\n");
    }

    #[test]
    fn a_link_to_a_folder_outside_is_outside() {
        let l = layout("menu-inside-away");
        if !link(&l.away, &l.base.join("f").join("e002")) {
            return;
        }
        assert_eq!(inside(&l.base, &l.base.join("f/e002")), None);
        assert_eq!(read_script(&l.base, &l.base.join("f/e002/script.txt")), None);
    }

    #[test]
    fn a_dangling_link_is_outside() {
        let l = layout("menu-inside-dangling");
        if !link(&l.base.join("f").join("nowhere"), &l.base.join("f").join("e004")) {
            return;
        }
        assert_eq!(inside(&l.base, &l.base.join("f/e004")), None);
    }

    #[test]
    fn a_link_loop_is_outside() {
        let l = layout("menu-inside-loop");
        let f = l.base.join("f");
        if !link(&f.join("e006"), &f.join("e005")) {
            return;
        }
        assert!(link(&f.join("e005"), &f.join("e006")));
        assert_eq!(inside(&l.base, &l.base.join("f/e005")), None);
        assert_eq!(inside(&l.base, &l.base.join("f/e005/script.txt")), None);
    }

    /// A junction needs no right to make on Windows, so this runs on every Windows runner (FR-10).
    #[cfg(windows)]
    #[test]
    fn a_session_folder_that_is_a_junction_to_a_folder_outside_is_outside() {
        let l = layout("menu-inside-junction");
        let at = l.base.join("f").join("e002");
        let made = std::process::Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(&at).arg(&l.away).output();
        if !made.as_ref().is_ok_and(|out| out.status.success()) || !at.exists() {
            crate::testutil::skip("a junction could not be made");
            return;
        }
        assert_eq!(inside(&l.base, &at), None);
        assert_eq!(inside(&l.base, &at.join("script.txt")), None);
        assert_eq!(read_script(&l.base, &at.join("script.txt")), None);
    }

    #[test]
    fn a_missing_session_folder_is_inside_and_has_no_session_folder() {
        let l = layout("menu-inside-missing");
        let real = inside(&l.base, &l.base.join("f/e009")).unwrap();
        assert_eq!(real.file_name().unwrap(), "e009");
        assert_eq!(effect_with_reason(&session_log(&real)), (None, "no session folder".to_string()));
        assert_eq!(read_script(&l.base, &l.base.join("f/e009/script.txt")), None);
    }

    #[test]
    fn a_missing_script_is_inside_and_unreadable() {
        let l = layout("menu-inside-no-script");
        fs::remove_file(l.base.join("f/e001/script.txt")).unwrap();
        assert!(inside(&l.base, &l.base.join("f/e001/script.txt")).is_some());
        assert_eq!(read_script(&l.base, &l.base.join("f/e001/script.txt")), None);
    }

    #[test]
    fn the_sessions_folder_itself_is_not_inside() {
        let l = layout("menu-inside-self");
        assert_eq!(inside(&l.base, &l.base), None);
        assert_eq!(inside(&l.base, &l.base.join("f/..")), None);
        assert_eq!(inside(&l.base, &l.base.join("f/../..")), None);
    }

    #[test]
    fn a_path_that_leaves_and_comes_back_is_judged_by_where_it_ends() {
        let l = layout("menu-inside-dots");
        let back = l.base.join("f/../../sessions/f/e001");
        assert_eq!(inside(&l.base, &back).unwrap().file_name().unwrap(), "e001");
        assert_eq!(inside(&l.base, &l.base.join("f/../../away")), None);
        assert!(inside(&l.base, &l.base.join("../sessions/f/e009")).is_some());
        assert_eq!(read_script(&l.base, &back.join("script.txt")).unwrap(), b"ENTER\n");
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
