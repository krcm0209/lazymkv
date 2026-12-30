//! `lazymkvctl menu-remove` (MR3-R22): takes agent mode's set-up away, with no engine and no pipe. The launcher beside
//! lazymkvctl removes the container's profile and its entries; then the work folder is deleted whole. The folder is one
//! the user can write, so the command refuses raised rights, and it starts only a launcher the user cannot change.
//! `--runs` deletes the runs' folders instead, and needs no launcher (TS-R25).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fs, io};

use lazymkv_dev::real_path;

use crate::{argument_error, Env};

/// The launcher's name, without `.exe`.
pub const LAUNCHER: &str = "lazymkv-menu-launch";

/// lazymkv's folder in the user's local application data folder.
pub const USER_DIR: &str = "lazymkv";

/// The work folder's name, in `USER_DIR`.
pub const WORK_DIR: &str = "menu-work";

/// The runs' folders' name, beside the work folder; `menu-remove` leaves them, `menu-remove --runs` deletes them.
pub const RUNS_DIR: &str = "menu-agent";

/// The name of the launcher's lock file for one user, in the user's local application data folder.
pub const USER_LOCK: &str = "lazymkv-menu-launch.lock";

/// What the command needs from the machine; `main.rs` builds it on Windows, the tests build their own.
pub struct Removal<'a> {
    /// Whether this program has raised rights.
    pub raised: bool,
    /// The folder `lazymkvctl` itself is in.
    pub exe_dir: Option<PathBuf>,
    /// The user's local application data folder, `%LOCALAPPDATA%`.
    pub local: Option<PathBuf>,
    /// Whether the user could write this path.
    pub writable: &'a dyn Fn(&Path) -> bool,
    /// Runs a program with these arguments to its end: its exit code and standard output.
    pub run: &'a dyn Fn(&Path, &[OsString]) -> io::Result<(i32, Vec<u8>)>,
}

/// The exit code when `LOCALAPPDATA` is not set. These codes are all that `setup undo` gets of a failure (TS-R24);
/// `why` has its words.
pub const NO_USER_FOLDER: i32 = 10;
/// The exit code when the launcher is not beside lazymkvctl.
pub const NO_LAUNCHER: i32 = 11;
/// The exit code when the user could change the launcher.
pub const LAUNCHER_CHANGEABLE: i32 = 12;
/// The exit code when the work folder cannot be made or has no real path.
pub const NO_WORK_FOLDER: i32 = 13;
/// The exit code when the launcher says that a menu session runs.
pub const SESSION_RUNS: i32 = 14;
/// The exit code when the launcher did not remove the container's profile.
pub const NOT_TAKEN_DOWN: i32 = 15;
/// The exit code when the work folder could not be deleted.
pub const WORK_FOLDER_LEFT: i32 = 16;
/// The exit code when the lock file is still there.
pub const LOCK_LEFT: i32 = 17;
/// The exit code of `--runs` when the runs' folders could not be deleted.
pub const RUNS_LEFT: i32 = 18;

/// The words for an exit code of `menu-remove`, to print after the thing that was not removed.
pub fn why(code: i32) -> String {
    let words = match code {
        NO_USER_FOLDER => "the user's own folder is not known",
        NO_LAUNCHER => "the program that does it is not there",
        LAUNCHER_CHANGEABLE => "an ordinary program could change the program that does it",
        NO_WORK_FOLDER => "its work folder cannot be used",
        SESSION_RUNS => "a menu session is running",
        NOT_TAKEN_DOWN => "Windows did not remove its container",
        WORK_FOLDER_LEFT => "its work folder could not be deleted",
        LOCK_LEFT => "its lock file could not be deleted",
        RUNS_LEFT => "a folder in it could not be deleted",
        _ => return format!("it ended with the code {code}"),
    };
    words.to_string()
}

/// The launcher's last line when the removal worked.
const DONE: &str = "SBRUN teardown ok";

/// The launcher's exit for a failure of its removal. A refusal, which comes before it does anything, has another one.
const LAUNCHER_FAILED: i32 = 70;

/// The most characters of the launcher's last line that a sentence repeats.
const SAID_MAX: usize = 200;

/// `menu-remove` (`argv[0]`); returns the exit code: 0 removed, 2 an argument error, 4 not on Windows or with raised
/// rights (MR3-R22), and from `NO_USER_FOLDER` on the step that failed (TS-R24). `removal` is None off Windows.
pub fn run(argv: &[String], env: Env, removal: Option<Removal>) -> i32 {
    let name = argv[0].as_str();
    let outcome = match removal {
        None => Err((4, "menu-remove works on Windows only".to_string())),
        Some(removal) => match &argv[1..] {
            [] => remove(&removal),
            [word] if word == "--runs" => remove_runs(&removal),
            rest => return argument_error(env.err, name, &format!("unrecognized arguments: {}", rest.join(" "))),
        },
    };
    match outcome {
        Ok(done) => {
            let _ = env.out.write_all(done.as_bytes());
            0
        }
        Err((code, sentence)) => {
            let _ = writeln!(env.err, "lazymkvctl: {sentence}");
            code
        }
    }
}

/// The removal's steps in their order. Ok holds the lines that say what went and what stays; Err the exit code and the
/// sentence of the step that failed, with nothing done after it.
fn remove(removal: &Removal) -> Result<String, (i32, String)> {
    let local = users_folder(removal)?;
    let (exe_dir, launcher) = removal
        .exe_dir
        .as_deref()
        .map(|dir| (dir, dir.join(format!("{LAUNCHER}{}", std::env::consts::EXE_SUFFIX))))
        .filter(|(_, launcher)| launcher.is_file())
        .ok_or_else(|| (NO_LAUNCHER, format!("{LAUNCHER} is not beside lazymkvctl")))?;
    if (removal.writable)(&launcher) || (removal.writable)(exe_dir) {
        return Err((LAUNCHER_CHANGEABLE, format!("{LAUNCHER} can be changed without administrator rights")));
    }
    let spelled = local.join(USER_DIR).join(WORK_DIR);
    // The launcher's removal needs the work folder.
    let made = make_work(&spelled)
        .ok_or_else(|| (NO_WORK_FOLDER, format!("the folder {} cannot be made", spelled.display())))?;
    let work = take_down(removal, &launcher, &spelled, made).inspect_err(|_| {
        // A folder that this run made does not stay behind a refusal; only an empty one goes.
        if made {
            let _ = fs::remove_dir(&spelled);
            drop_if_empty(local);
        }
    })?;

    // `remove_dir_all` follows no link below the folder; a link in the folder's own place is left as it is.
    if !is_folder(&work) || fs::remove_dir_all(&work).is_err() {
        let work = work.display();
        let sentence = format!(
            "the container profile is removed, but the folder {work} could not be deleted; \
             delete it as an administrator"
        );
        return Err((WORK_FOLDER_LEFT, sentence));
    }
    let lock = local.join(USER_LOCK);
    if !lock_is_gone(&lock) {
        drop_if_empty(local);
        return Err((LOCK_LEFT, format!("the lock file {} is still there", lock.display())));
    }
    drop_if_empty(local);
    Ok(format!(
        "removed: the container profile, the lock file and {}\n\
         left: the runs' folders in {}, and the access entry on the menu-runtime folder, which goes with that folder\n",
        work.display(),
        local.join(USER_DIR).join(RUNS_DIR).display()
    ))
}

/// The user's local application data folder, which both ways of the command work in; refused with raised rights,
/// before anything is looked at.
fn users_folder<'a>(removal: &'a Removal) -> Result<&'a Path, (i32, String)> {
    if removal.raised {
        let sentence = "menu-remove must be run without administrator rights; it works on your own account's folders";
        return Err((4, sentence.to_string()));
    }
    removal
        .local
        .as_deref()
        .filter(|local| local.is_absolute())
        .ok_or_else(|| (NO_USER_FOLDER, "the user's own folder is not known (LOCALAPPDATA is not set)".to_string()))
}

/// `menu-remove --runs`: deletes the runs' folders, and nothing through a link, in their own place or in that of
/// lazymkv's folder. Nothing there is fine, also behind such a link.
fn remove_runs(removal: &Removal) -> Result<String, (i32, String)> {
    let local = users_folder(removal)?;
    let user_dir = local.join(USER_DIR);
    let runs = user_dir.join(RUNS_DIR);
    let gone = |path: &Path| fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
    let deleted = || is_folder(&user_dir) && is_folder(&runs) && fs::remove_dir_all(&runs).is_ok();
    if !gone(&runs) && !deleted() {
        return Err((RUNS_LEFT, format!("the folder {} could not be deleted", runs.display())));
    }
    drop_if_empty(local);
    Ok(format!("removed: {}\n", runs.display()))
}

/// Takes lazymkv's folder in `local` away when nothing is in it; `menu-remove` itself makes it on a PC that never used
/// agent mode. A link in its place stays, and a failure is no news.
fn drop_if_empty(local: &Path) {
    let folder = local.join(USER_DIR);
    if is_folder(&folder) {
        let _ = fs::remove_dir(folder);
    }
}

/// Makes the work folder `work` when nothing is there: whether this run made it. None when it cannot be made, or when
/// a link or a file stands in its place.
fn make_work(work: &Path) -> Option<bool> {
    fs::create_dir_all(work.parent()?).ok()?;
    match fs::create_dir(work) {
        Ok(()) => Some(true),
        Err(error) => (error.kind() == io::ErrorKind::AlreadyExists && is_folder(work)).then_some(false),
    }
}

/// Whether `path` is a folder itself, not a link to one.
fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

/// Has the launcher remove the profile and its entries, over the work folder's real path, which the launcher compares
/// letter for letter (MR3-R8): that path, or the exit code and the sentence of the refusal. `made` says that this run
/// made the folder.
fn take_down(removal: &Removal, launcher: &Path, spelled: &Path, made: bool) -> Result<PathBuf, (i32, String)> {
    let work = real_path(spelled).map_err(|_| {
        let spelled = spelled.display();
        let sentence = format!("the folder {spelled} cannot be used: its path cannot be read, or it is on the network");
        (NO_WORK_FOLDER, sentence)
    })?;
    let args = ["--teardown".into(), "--work".into(), work.clone().into_os_string()];
    let (code, output) = (removal.run)(launcher, &args).map_err(|error| {
        let number = error.raw_os_error().unwrap_or(0);
        let sentence = format!("the set-up could not be removed: {LAUNCHER} could not be started (error {number})");
        (NOT_TAKEN_DOWN, sentence)
    })?;
    let output = String::from_utf8_lossy(&output);
    let last = output.lines().rfind(|line| !line.trim().is_empty());
    if code != 0 || last != Some(DONE) {
        // The way out helps only where the folder stays: not after a refusal, and not for a folder made just now.
        let way_out = code == LAUNCHER_FAILED && !made;
        return Err(refusal(last, way_out.then_some(work.as_path())));
    }
    Ok(work)
}

/// The exit code and the sentence for a removal that the launcher's last line, `None` when it gave none, does not call
/// done. A failure that the launcher reports can end every removal alike, as a session's folder that it cannot open
/// does, so the sentence for one names the way out: the work folder `in_the_way` deleted by an administrator. It is
/// `None` where that would help nobody.
fn refusal(last: Option<&str>, in_the_way: Option<&Path>) -> (i32, String) {
    let failed = last.filter(|line| line.starts_with("SBRUN teardown failed "));
    if failed.is_some_and(|line| line.split_whitespace().any(|word| word == "call=busy")) {
        return (SESSION_RUNS, "a menu session is running; run this again when it has ended".to_string());
    }
    let said: String = last.unwrap_or("no answer").chars().take(SAID_MAX).collect();
    let way_out = match failed.and(in_the_way) {
        Some(work) => format!("; delete the folder {} as an administrator, then run this again", work.display()),
        None => String::new(),
    };
    (NOT_TAKEN_DOWN, format!("the set-up could not be removed: {said}{way_out}"))
}

/// Whether nothing is left of the user's lock file: it was gone, or it was the empty plain file that the launcher
/// makes and is deleted here.
fn lock_is_gone(lock: &Path) -> bool {
    match fs::symlink_metadata(lock) {
        Ok(found) => found.is_file() && found.len() == 0 && fs::remove_file(lock).is_ok(),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::ffi::OsString;
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_dev::evidence::Ctx;

    use super::{take_down, why, Removal, LAUNCHER, USER_LOCK, WORK_DIR};
    use super::{LAUNCHER_CHANGEABLE, LOCK_LEFT, NOT_TAKEN_DOWN, NO_LAUNCHER, NO_USER_FOLDER, NO_WORK_FOLDER};
    use super::{RUNS_LEFT, SESSION_RUNS, WORK_FOLDER_LEFT};
    use crate::{run, run_with, Env, Parts};

    const OK: &str = "SBRUN teardown ok\n";

    /// A link at `at` to the folder `target`: on Windows a junction, which needs no right.
    fn link(target: &Path, at: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, at).unwrap();
        #[cfg(windows)]
        {
            let mut mklink = std::process::Command::new("cmd");
            let made = mklink.arg("/c").arg("mklink").arg("/J").arg(at).arg(target).output().unwrap();
            assert!(made.status.success(), "mklink /J failed");
        }
    }

    /// One made-up machine: a launcher that cannot be changed beside lazymkvctl in `bin`, the user's folder `local`,
    /// and what the launcher answers (None: it cannot be started).
    struct Machine {
        scratch: Scratch,
        /// The scratch folder's real path, under which the command's own paths are expected.
        top: PathBuf,
        /// The system's error number when the launcher cannot be started.
        start_error: Option<i32>,
        /// What the work folder is swapped for a link to while the launcher runs.
        swapped_for: Option<PathBuf>,
        raised: bool,
        exe_dir: Option<PathBuf>,
        local: Option<PathBuf>,
        writable: Vec<PathBuf>,
        answer: Option<(i32, String)>,
        calls: RefCell<Vec<(PathBuf, Vec<OsString>)>>,
    }

    /// What one run gave: its exit code, standard output and standard error.
    struct Ran {
        code: i32,
        out: String,
        err: String,
    }

    impl Machine {
        fn new(tag: &str) -> Machine {
            let scratch = Scratch::new(tag);
            let top = lazymkv_dev::real_path(&scratch.0).unwrap();
            let (bin, local) = (top.join("bin"), top.join("local"));
            fs::create_dir_all(&bin).unwrap();
            fs::create_dir_all(&local).unwrap();
            fs::write(bin.join(format!("{LAUNCHER}{}", std::env::consts::EXE_SUFFIX)), "program").unwrap();
            Machine {
                scratch,
                top,
                start_error: None,
                swapped_for: None,
                raised: false,
                exe_dir: Some(bin),
                local: Some(local),
                writable: Vec::new(),
                answer: Some((0, OK.to_string())),
                calls: RefCell::new(Vec::new()),
            }
        }

        fn launcher(&self) -> PathBuf {
            self.top.join("bin").join(format!("{LAUNCHER}{}", std::env::consts::EXE_SUFFIX))
        }

        fn work(&self) -> PathBuf {
            self.top.join("local").join("lazymkv").join(WORK_DIR)
        }

        fn lock(&self) -> PathBuf {
            self.top.join("local").join(USER_LOCK)
        }

        fn user_dir(&self) -> PathBuf {
            self.top.join("local").join("lazymkv")
        }

        /// Writes the file `file` among the runs' folders: the folder that holds them.
        fn runs(&self, file: &str) -> PathBuf {
            self.scratch.write(&format!("local/lazymkv/menu-agent/{file}"), "x");
            self.user_dir().join("menu-agent")
        }

        fn remove(&self) -> Ran {
            self.ran(&["menu-remove"])
        }

        fn ran(&self, argv: &[&str]) -> Ran {
            let writable = |path: &Path| self.writable.iter().any(|p| p == path);
            let start = |program: &Path, args: &[OsString]| -> io::Result<(i32, Vec<u8>)> {
                self.calls.borrow_mut().push((program.to_path_buf(), args.to_vec()));
                if let Some(target) = &self.swapped_for {
                    fs::remove_dir(self.work()).unwrap();
                    link(target, &self.work());
                }
                match &self.answer {
                    Some((code, output)) => Ok((*code, output.clone().into_bytes())),
                    None => Err(match self.start_error {
                        Some(number) => io::Error::from_raw_os_error(number),
                        None => io::ErrorKind::NotFound.into(),
                    }),
                }
            };
            let removal = Removal {
                raised: self.raised,
                exe_dir: self.exe_dir.clone(),
                local: self.local.clone(),
                writable: &writable,
                run: &start,
            };
            let ctx = Ctx::for_test(&self.scratch.0);
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let mut input: &[u8] = b"";
            let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
            let env = Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false };
            let code = run_with(&argv, env, Parts { removal: Some(removal), ..Parts::default() });
            Ran { code, out: String::from_utf8(out).unwrap(), err: String::from_utf8(err).unwrap() }
        }

        /// Asserts that the run refused with `code` and `sentence`, and printed nothing on standard output.
        fn refuses(&self, code: i32, sentence: &str) {
            let ran = self.remove();
            assert_eq!((ran.code, ran.err, ran.out), (code, format!("lazymkvctl: {sentence}\n"), String::new()));
        }
    }

    #[test]
    fn menu_remove_done_names_what_went_and_what_stays() {
        let machine = Machine::new("ctl-menu-remove-done");
        machine.scratch.write("local/lazymkv/menu-work/launch.lock", "");
        machine.scratch.write("local/lazymkv/menu-work/run/job/disc/file", "x");
        machine.scratch.write("local/lazymkv/menu-agent/job/kept", "x");
        fs::write(machine.lock(), "").unwrap();
        let ran = machine.remove();
        let runs = machine.top.join("local").join("lazymkv").join("menu-agent");
        assert_eq!((ran.code, ran.err.as_str()), (0, ""));
        assert_eq!(
            ran.out,
            format!(
                "removed: the container profile, the lock file and {}\nleft: the runs' folders in {}, and the access entry on the menu-runtime folder, which goes with that folder\n",
                machine.work().display(),
                runs.display()
            )
        );
        assert!(!machine.work().exists() && !machine.lock().exists());
        assert!(runs.join("job").join("kept").is_file(), "the runs' folders stay");
    }

    /// MR3-R22: off Windows there is nothing to remove, whatever follows the command.
    #[test]
    fn menu_remove_without_a_machine_to_work_on_exits_4() {
        let scratch = Scratch::new("ctl-menu-remove-none");
        let ctx = Ctx::for_test(&scratch.0);
        for argv in [&["menu-remove"][..], &["menu-remove", "--runs"][..], &["menu-remove", "more"][..]] {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let mut input: &[u8] = b"";
            let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
            let env = Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false };
            let code = run(&argv, env);
            assert_eq!(
                (code, String::from_utf8(err).unwrap(), out),
                (4, "lazymkvctl: menu-remove works on Windows only\n".to_string(), vec![])
            );
        }
    }

    #[test]
    fn menu_remove_takes_no_argument() {
        let mut machine = Machine::new("ctl-menu-remove-args");
        machine.raised = true;
        let ran = machine.ran(&["menu-remove", "--all", "now"]);
        assert_eq!(
            (ran.code, ran.err.as_str(), ran.out.as_str()),
            (2, "lazymkvctl menu-remove: error: unrecognized arguments: --all now\n", "")
        );
        assert!(machine.calls.borrow().is_empty());
        let ran = machine.ran(&["menu-remove", "--runs", "now"]);
        assert_eq!(
            (ran.code, ran.err.as_str()),
            (2, "lazymkvctl menu-remove: error: unrecognized arguments: --runs now\n")
        );
    }

    #[test]
    fn runs_deletes_the_runs_and_nothing_else() {
        let machine = Machine::new("ctl-menu-remove-runs");
        let runs = machine.runs("20261230-101500/log.txt");
        machine.scratch.write("local/lazymkv/menu-work/kept", "x");
        fs::write(machine.lock(), "").unwrap();
        let ran = machine.ran(&["menu-remove", "--runs"]);
        assert_eq!((ran.code, ran.out, ran.err), (0, format!("removed: {}\n", runs.display()), String::new()));
        assert!(!runs.exists() && machine.calls.borrow().is_empty());
        assert!(machine.work().join("kept").is_file() && machine.lock().is_file());
        // Nothing there is fine too.
        assert_eq!(machine.ran(&["menu-remove", "--runs"]).code, 0);
    }

    /// Needs no launcher, and takes lazymkv's folder away when nothing else is in it.
    #[test]
    fn runs_needs_no_launcher_and_leaves_no_empty_folder() {
        let mut machine = Machine::new("ctl-menu-remove-runs-alone");
        machine.exe_dir = None;
        machine.runs("job/log.txt");
        assert_eq!(machine.ran(&["menu-remove", "--runs"]).code, 0);
        assert!(!machine.user_dir().exists());
        assert_eq!(machine.ran(&["menu-remove", "--runs"]).code, 0);
        assert!(!machine.user_dir().exists());
    }

    #[test]
    fn runs_needs_the_users_folder() {
        let mut machine = Machine::new("ctl-menu-remove-runs-local");
        machine.local = None;
        let ran = machine.ran(&["menu-remove", "--runs"]);
        assert_eq!(
            (ran.code, ran.err.as_str()),
            (NO_USER_FOLDER, "lazymkvctl: the user's own folder is not known (LOCALAPPDATA is not set)\n")
        );
    }

    #[test]
    fn runs_follows_no_link() {
        let machine = Machine::new("ctl-menu-remove-runs-link");
        machine.scratch.write("outside/kept.txt", "x");
        let outside = machine.top.join("outside");
        let runs = machine.runs("run/log.txt");
        link(&outside, &runs.join("run").join("link"));
        assert_eq!(machine.ran(&["menu-remove", "--runs"]).code, 0);
        assert!(!runs.exists() && outside.join("kept.txt").is_file());

        // The runs' folder is itself a link: it stays.
        fs::create_dir_all(machine.user_dir()).unwrap();
        link(&outside, &runs);
        let ran = machine.ran(&["menu-remove", "--runs"]);
        let said = format!("lazymkvctl: the folder {} could not be deleted\n", runs.display());
        assert_eq!((ran.code, ran.err, ran.out), (RUNS_LEFT, said, String::new()));
        assert!(fs::symlink_metadata(&runs).is_ok() && outside.join("kept.txt").is_file());
    }

    /// A link in the place of lazymkv's folder leads elsewhere: nothing behind it is deleted, and it stays.
    #[test]
    fn a_link_in_the_place_of_lazymkvs_folder_stays() {
        let machine = Machine::new("ctl-menu-remove-runs-user-link");
        machine.scratch.write("elsewhere/menu-agent/kept.txt", "x");
        let elsewhere = machine.top.join("elsewhere");
        link(&elsewhere, &machine.user_dir());
        let ran = machine.ran(&["menu-remove", "--runs"]);
        let runs = machine.user_dir().join("menu-agent");
        let said = format!("lazymkvctl: the folder {} could not be deleted\n", runs.display());
        assert_eq!((ran.code, ran.err, ran.out), (RUNS_LEFT, said, String::new()));
        assert!(fs::symlink_metadata(machine.user_dir()).is_ok() && elsewhere.join("menu-agent/kept.txt").is_file());
    }

    /// Behind such a link there may be no runs at all, or nothing.
    #[test]
    fn a_link_without_runs_behind_it_leaves_nothing_to_delete() {
        let machine = Machine::new("ctl-menu-remove-runs-user-link-alone");
        machine.scratch.write("elsewhere/kept.txt", "x");
        let elsewhere = machine.top.join("elsewhere");
        link(&elsewhere, &machine.user_dir());
        assert_eq!(machine.ran(&["menu-remove", "--runs"]).code, 0);
        assert!(fs::symlink_metadata(machine.user_dir()).is_ok() && elsewhere.join("kept.txt").is_file());
        fs::remove_dir_all(&elsewhere).unwrap();
        assert_eq!(machine.ran(&["menu-remove", "--runs"]).code, 0);
        assert!(fs::symlink_metadata(machine.user_dir()).is_ok());
    }

    #[test]
    fn runs_leaves_a_file_in_the_place_of_the_runs_folder() {
        let machine = Machine::new("ctl-menu-remove-runs-file");
        machine.scratch.write("local/lazymkv/menu-agent", "a file");
        let runs = machine.user_dir().join("menu-agent");
        let ran = machine.ran(&["menu-remove", "--runs"]);
        let said = format!("lazymkvctl: the folder {} could not be deleted\n", runs.display());
        assert_eq!((ran.code, ran.err, ran.out), (RUNS_LEFT, said, String::new()));
        assert_eq!(fs::read_to_string(runs).unwrap(), "a file");
    }

    #[test]
    fn runs_with_raised_rights_is_refused() {
        let mut machine = Machine::new("ctl-menu-remove-runs-raised");
        let runs = machine.runs("job/log.txt");
        machine.raised = true;
        let ran = machine.ran(&["menu-remove", "--runs"]);
        let said = "lazymkvctl: menu-remove must be run without administrator rights; \
                    it works on your own account's folders\n";
        assert_eq!((ran.code, ran.err.as_str(), ran.out.as_str()), (4, said, ""));
        assert!(runs.join("job").join("log.txt").is_file());
    }

    #[test]
    fn every_number_has_its_words() {
        for (code, said) in [
            (NO_USER_FOLDER, "the user's own folder is not known"),
            (NO_LAUNCHER, "the program that does it is not there"),
            (LAUNCHER_CHANGEABLE, "an ordinary program could change the program that does it"),
            (NO_WORK_FOLDER, "its work folder cannot be used"),
            (SESSION_RUNS, "a menu session is running"),
            (NOT_TAKEN_DOWN, "Windows did not remove its container"),
            (WORK_FOLDER_LEFT, "its work folder could not be deleted"),
            (LOCK_LEFT, "its lock file could not be deleted"),
            (RUNS_LEFT, "a folder in it could not be deleted"),
            (1, "it ended with the code 1"),
        ] {
            assert_eq!(why(code), said);
        }
        assert_eq!(
            [NO_USER_FOLDER, NO_LAUNCHER, LAUNCHER_CHANGEABLE, NO_WORK_FOLDER, SESSION_RUNS],
            [10, 11, 12, 13, 14]
        );
        assert_eq!([NOT_TAKEN_DOWN, WORK_FOLDER_LEFT, LOCK_LEFT, RUNS_LEFT], [15, 16, 17, 18]);
    }

    /// The plain command leaves no empty folder of lazymkv's behind, as on a PC that never used agent mode.
    #[test]
    fn menu_remove_takes_the_empty_folder_of_lazymkv() {
        let machine = Machine::new("ctl-menu-remove-empty");
        assert_eq!(machine.remove().code, 0);
        assert!(!machine.user_dir().exists());
    }

    /// Review Focus 5: raised rights are refused before anything is looked at, made or started.
    #[test]
    fn a_raised_start_is_refused_and_nothing_is_touched() {
        let mut machine = Machine::new("ctl-menu-remove-raised");
        machine.scratch.write("local/lazymkv/menu-work/kept", "x");
        fs::write(machine.lock(), "").unwrap();
        machine.raised = true;
        machine.refuses(4, "menu-remove must be run without administrator rights; it works on your own account's folders");
        assert!(machine.calls.borrow().is_empty());
        assert!(machine.work().join("kept").is_file() && machine.lock().is_file());
    }

    /// Review Focus 5: the launcher's removal needs the work folder, so it is made when it is gone.
    #[test]
    fn a_missing_work_folder_is_made_and_the_removal_still_runs() {
        let machine = Machine::new("ctl-menu-remove-missing");
        assert!(!machine.work().exists());
        let ran = machine.remove();
        assert_eq!(ran.code, 0, "{}", ran.err);
        let args = vec!["--teardown".into(), "--work".into(), machine.work().into_os_string()];
        assert_eq!(*machine.calls.borrow(), [(machine.launcher(), args)]);
        assert!(!machine.work().exists());
    }

    /// Review Focus 5.
    #[test]
    fn a_second_removal_ends_well() {
        let machine = Machine::new("ctl-menu-remove-twice");
        let first = machine.remove();
        let second = machine.remove();
        assert_eq!((first.code, second.code), (0, 0), "{}{}", first.err, second.err);
        assert_eq!(first.out, second.out);
        assert_eq!(machine.calls.borrow().len(), 2);
    }

    #[test]
    fn menu_remove_needs_the_users_folder() {
        for local in [None, Some(PathBuf::new()), Some(PathBuf::from("local"))] {
            let mut machine = Machine::new("ctl-menu-remove-local");
            machine.local = local;
            machine.refuses(NO_USER_FOLDER, "the user's own folder is not known (LOCALAPPDATA is not set)");
            assert!(machine.calls.borrow().is_empty());
        }
    }

    #[test]
    fn menu_remove_needs_the_launcher_beside_it() {
        let mut machine = Machine::new("ctl-menu-remove-no-launcher");
        fs::remove_file(machine.launcher()).unwrap();
        machine.refuses(NO_LAUNCHER, "lazymkv-menu-launch is not beside lazymkvctl");
        fs::create_dir(machine.launcher()).unwrap();
        machine.refuses(NO_LAUNCHER, "lazymkv-menu-launch is not beside lazymkvctl");
        machine.exe_dir = None;
        machine.refuses(NO_LAUNCHER, "lazymkv-menu-launch is not beside lazymkvctl");
        assert!(machine.calls.borrow().is_empty());
        assert!(!machine.work().exists());
    }

    #[test]
    fn a_launcher_the_user_can_write_is_refused() {
        let mut machine = Machine::new("ctl-menu-remove-writable");
        for writable in [machine.launcher(), machine.top.join("bin")] {
            machine.writable = vec![writable];
            machine.refuses(LAUNCHER_CHANGEABLE, "lazymkv-menu-launch can be changed without administrator rights");
        }
        assert!(machine.calls.borrow().is_empty());
        assert!(!machine.work().exists());
    }

    #[test]
    fn menu_remove_says_when_the_work_folder_cannot_be_made() {
        let machine = Machine::new("ctl-menu-remove-unmade");
        machine.scratch.write("local/lazymkv", "a file");
        machine.refuses(NO_WORK_FOLDER, &format!("the folder {} cannot be made", machine.work().display()));
        assert!(machine.calls.borrow().is_empty());
    }

    #[test]
    fn a_busy_answer_says_a_session_is_running() {
        let mut machine = Machine::new("ctl-menu-remove-busy");
        machine.scratch.write("local/lazymkv/menu-work/kept", "x");
        machine.answer = Some((70, "SBRUN teardown failed call=busy error=32\n".to_string()));
        machine.refuses(SESSION_RUNS, "a menu session is running; run this again when it has ended");
        assert!(machine.work().join("kept").is_file());
    }

    /// A refusal (exit 64) comes before the launcher does anything, so deleting the folder would help nobody: an
    /// account folder with a letter outside ASCII would be refused the same way for ever.
    #[test]
    fn a_refused_teardown_names_no_way_out() {
        for there in [false, true] {
            let mut machine = Machine::new("ctl-menu-remove-refusal");
            if there {
                fs::create_dir_all(machine.work()).unwrap();
            }
            machine.answer = Some((64, "SBRUN teardown failed call=ascii error=0\n".to_string()));
            machine.refuses(
                NOT_TAKEN_DOWN,
                "the set-up could not be removed: SBRUN teardown failed call=ascii error=0",
            );
        }
    }

    /// A folder that this run made is gone again, so there is nothing to delete.
    #[test]
    fn a_failed_teardown_over_a_folder_this_run_made_names_no_way_out() {
        let mut machine = Machine::new("ctl-menu-remove-failed-made");
        machine.answer = Some((70, "SBRUN teardown failed call=walk_depth error=111\n".to_string()));
        machine.refuses(
            NOT_TAKEN_DOWN,
            "the set-up could not be removed: SBRUN teardown failed call=walk_depth error=111",
        );
        assert!(!machine.work().exists());
    }

    #[test]
    fn a_launcher_that_does_not_start_is_said_so_with_the_systems_number() {
        for (number, said) in [(Some(5), 5), (None, 0)] {
            let mut machine = Machine::new("ctl-menu-remove-no-start");
            machine.scratch.write("local/lazymkv/menu-work/kept", "x");
            (machine.answer, machine.start_error) = (None, number);
            machine.refuses(
                NOT_TAKEN_DOWN,
                &format!("the set-up could not be removed: lazymkv-menu-launch could not be started (error {said})"),
            );
            assert!(machine.work().join("kept").is_file());
        }
    }

    /// A path that leads to the network is the other way to have no real path; no test can make one here.
    #[test]
    fn a_work_folder_without_a_real_path_is_said_to_be_unreadable_or_on_the_network() {
        let machine = Machine::new("ctl-menu-remove-unreal");
        let gone = machine.top.join("gone");
        let never = |_: &Path, _: &[OsString]| -> io::Result<(i32, Vec<u8>)> { panic!("nothing is started") };
        let removal = Removal { raised: false, exe_dir: None, local: None, writable: &|_| false, run: &never };
        let said = format!(
            "the folder {} cannot be used: its path cannot be read, or it is on the network",
            gone.display()
        );
        assert_eq!(take_down(&removal, &machine.launcher(), &gone, false), Err((NO_WORK_FOLDER, said)));
    }

    /// What Windows' own `rmdir /s /q` does with links below the folder it deletes. The documents give that command for
    /// a work folder that must be deleted as an administrator, and rely on this: it must remove a link and never what
    /// the link points to.
    #[cfg(windows)]
    #[test]
    fn rmdir_removes_a_link_and_not_what_it_points_to() {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        use std::os::windows::process::CommandExt;

        let scratch = Scratch::new("ctl-rmdir-links");
        let top = lazymkv_dev::real_path(&scratch.0).unwrap();
        let (work, outside) = (top.join("work"), top.join("outside"));
        let held = b"the bytes outside\r\n\0";
        fs::create_dir_all(work.join("below")).unwrap();
        fs::create_dir_all(outside.join("deeper")).unwrap();
        fs::write(work.join("plain"), "x").unwrap();
        fs::write(work.join("below").join("plain"), "x").unwrap();
        fs::write(outside.join("file"), held).unwrap();
        fs::write(outside.join("deeper").join("file"), held).unwrap();
        link(&outside, &work.join("junction"));
        link(&outside, &work.join("below").join("junction"));
        // A symlink needs a right that not every account has; then that part is left out.
        if symlink_dir(&outside, work.join("folder-link")).is_err() {
            eprintln!("skipped: no folder symlink can be made here");
        }
        if symlink_file(outside.join("file"), work.join("file-link")).is_err() {
            eprintln!("skipped: no file symlink can be made here");
        }
        // The command's only target lies in the scratch folder, and its path needs no more than quotes.
        let target = work.to_str().unwrap();
        assert!(work.starts_with(&top) && work != top && !target.contains(['"', '%']), "{target}");
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(["/d", "/c", "rmdir", "/s", "/q"]).raw_arg(format!("\"{target}\""));
        let ran = cmd.output().unwrap();
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        assert!(fs::symlink_metadata(&work).is_err_and(|error| error.kind() == io::ErrorKind::NotFound));
        assert_eq!(fs::read(outside.join("file")).unwrap(), held);
        assert_eq!(fs::read(outside.join("deeper").join("file")).unwrap(), held);
    }

    #[test]
    fn every_line_but_teardown_ok_leaves_the_folder() {
        for (answer, said) in [
            (
                Some((70, "SBRUN teardown failed call=walk_depth error=111\n")),
                "SBRUN teardown failed call=walk_depth error=111",
            ),
            (
                Some((70, "SBRUN teardown failed call=busy_lock error=5\r\n\r\n")),
                "SBRUN teardown failed call=busy_lock error=5",
            ),
            (Some((0, "")), "no answer"),
            (Some((0, "\n  \n")), "no answer"),
            (Some((70, "SBRUN teardown ok\n")), "SBRUN teardown ok"),
            (Some((0, "SBRUN teardown ok left_out=x\n")), "SBRUN teardown ok left_out=x"),
            (Some((0, "SBRUN teardown ok\nmore\n")), "more"),
        ] {
            let mut machine = Machine::new("ctl-menu-remove-line");
            machine.scratch.write("local/lazymkv/menu-work/kept", "x");
            fs::write(machine.lock(), "").unwrap();
            machine.answer = answer.map(|(code, output)| (code, output.to_string()));
            let way_out = if said.starts_with("SBRUN teardown failed ") {
                format!("; delete the folder {} as an administrator, then run this again", machine.work().display())
            } else {
                String::new()
            };
            machine.refuses(NOT_TAKEN_DOWN, &format!("the set-up could not be removed: {said}{way_out}"));
            assert!(machine.work().join("kept").is_file() && machine.lock().is_file(), "{answer:?}");
        }
    }

    /// Ruling T11-4: a session's folder that the launcher cannot open ends every removal alike, so the sentence names
    /// the way out, and the run after it ends well.
    #[test]
    fn a_failed_teardown_names_the_folder_to_delete_and_the_next_run_ends_well() {
        let mut machine = Machine::new("ctl-menu-remove-way-out");
        machine.scratch.write("local/lazymkv/menu-work/run/job/held", "x");
        machine.answer = Some((70, "SBRUN teardown failed call=walk_depth error=111\n".to_string()));
        machine.refuses(
            NOT_TAKEN_DOWN,
            &format!(
                "the set-up could not be removed: SBRUN teardown failed call=walk_depth error=111; delete the folder {} as an administrator, then run this again",
                machine.work().display()
            ),
        );
        fs::remove_dir_all(machine.work()).unwrap();
        machine.answer = Some((0, OK.to_string()));
        let ran = machine.remove();
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert!(!machine.work().exists());
    }

    #[test]
    fn a_refused_removal_takes_away_only_the_empty_folder_it_made() {
        let busy = Some((70, "SBRUN teardown failed call=busy error=32\n"));
        let refused = [(false, busy, SESSION_RUNS), (false, None, NOT_TAKEN_DOWN), (true, None, NOT_TAKEN_DOWN)];
        for (there, answer, code) in refused {
            let mut machine = Machine::new("ctl-menu-remove-refused-folder");
            if there {
                fs::create_dir_all(machine.work()).unwrap();
            }
            machine.answer = answer.map(|(code, output)| (code, output.to_string()));
            assert_eq!(machine.remove().code, code);
            assert_eq!(machine.work().exists(), there, "{answer:?}");
            assert_eq!(machine.user_dir().exists(), there, "{answer:?}");
        }
    }

    #[test]
    fn menu_remove_cuts_a_long_answer() {
        let mut machine = Machine::new("ctl-menu-remove-long");
        machine.answer = Some((70, "é".repeat(201)));
        machine.refuses(NOT_TAKEN_DOWN, &format!("the set-up could not be removed: {}", "é".repeat(200)));
    }

    #[test]
    fn menu_remove_follows_no_link_below_the_work_folder() {
        let machine = Machine::new("ctl-menu-remove-link-inside");
        machine.scratch.write("outside/kept", "x");
        machine.scratch.write("local/lazymkv/menu-work/inside", "x");
        link(&machine.top.join("outside"), &machine.work().join("link"));
        let ran = machine.remove();
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert!(!machine.work().exists());
        assert!(machine.top.join("outside").join("kept").is_file());
    }

    /// MR3-R8: the launcher compares the work folder with Windows' own name of it, so a link in a part above is
    /// resolved before the call.
    #[test]
    fn menu_remove_hands_on_the_real_path_past_a_link_above() {
        let mut machine = Machine::new("ctl-menu-remove-link-above");
        link(&machine.top.join("local"), &machine.top.join("alias"));
        machine.local = Some(machine.top.join("alias"));
        let ran = machine.remove();
        assert_eq!(ran.code, 0, "{}", ran.err);
        let args = vec!["--teardown".into(), "--work".into(), machine.work().into_os_string()];
        assert_eq!(*machine.calls.borrow(), [(machine.launcher(), args)]);
        assert!(ran.out.starts_with(&format!(
            "removed: the container profile, the lock file and {}\n",
            machine.work().display()
        )));
        assert!(!machine.work().exists());
    }

    #[test]
    fn menu_remove_starts_nothing_over_a_work_folder_that_is_a_link_or_a_file() {
        for linked in [true, false] {
            let machine = Machine::new("ctl-menu-remove-link-work");
            machine.scratch.write("outside/kept", "x");
            fs::create_dir_all(machine.top.join("local").join("lazymkv")).unwrap();
            if linked {
                link(&machine.top.join("outside"), &machine.work());
            } else {
                fs::write(machine.work(), "a file").unwrap();
            }
            machine.refuses(NO_WORK_FOLDER, &format!("the folder {} cannot be made", machine.work().display()));
            assert!(machine.calls.borrow().is_empty());
            assert!(machine.top.join("outside").join("kept").is_file());
            assert!(fs::symlink_metadata(machine.work()).is_ok(), "what was there stays");
        }
    }

    /// The folder is one the user can write: what stands in its place after the launcher ran is looked at again.
    #[test]
    fn menu_remove_does_not_delete_through_a_link_put_in_the_work_folders_place() {
        let mut machine = Machine::new("ctl-menu-remove-swapped");
        machine.scratch.write("outside/kept", "x");
        machine.swapped_for = Some(machine.top.join("outside"));
        machine.refuses(
            WORK_FOLDER_LEFT,
            &format!(
                "the container profile is removed, but the folder {} could not be deleted; delete it as an administrator",
                machine.work().display()
            ),
        );
        assert!(machine.top.join("outside").join("kept").is_file());
        assert!(fs::symlink_metadata(machine.work()).is_ok(), "the link stays");
    }

    /// Only the empty plain file that the launcher leaves is deleted.
    #[test]
    fn menu_remove_leaves_a_lock_file_that_is_not_the_launchers() {
        for folder in [false, true] {
            let machine = Machine::new("ctl-menu-remove-lock");
            if folder {
                fs::create_dir(machine.lock()).unwrap();
            } else {
                fs::write(machine.lock(), "not empty").unwrap();
            }
            machine.refuses(LOCK_LEFT, &format!("the lock file {} is still there", machine.lock().display()));
            assert!(machine.lock().exists());
            assert!(!machine.user_dir().exists());
        }
    }
}
