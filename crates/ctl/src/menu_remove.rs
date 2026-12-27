//! `lazymkvctl menu-remove` (MR3-R22): takes agent mode's set-up away, with no engine and no pipe. The launcher beside
//! lazymkvctl removes the container's profile and its entries; then the work folder is deleted whole. The folder is one
//! the user can write, so the command refuses raised rights, and it starts only a launcher the user cannot change.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::{argument_error, Env};

/// The launcher's name, without `.exe`.
pub const LAUNCHER: &str = "lazymkv-menu-launch";

/// The work folder's name, in `lazymkv` in the user's local application data folder.
pub const WORK_DIR: &str = "menu-work";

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

/// The runs' folders' name, beside the work folder; `menu-remove` leaves them.
const RUNS_DIR: &str = "menu-agent";

/// The launcher's last line when the removal worked.
const DONE: &str = "SBRUN teardown ok";

/// The most characters of the launcher's last line that a sentence repeats.
const SAID_MAX: usize = 200;

/// `menu-remove` (`argv[0]`); returns the exit code: 0 removed, 1 a step failed, 2 an argument error, 4 not on Windows
/// or with raised rights (MR3-R22). `removal` is None off Windows.
pub fn run(argv: &[String], env: Env, removal: Option<Removal>) -> i32 {
    let name = argv[0].as_str();
    let outcome = match removal {
        None => Err((4, "menu-remove works on Windows only".to_string())),
        Some(_) if argv.len() > 1 => {
            return argument_error(env.err, name, &format!("unrecognized arguments: {}", argv[1..].join(" ")));
        }
        Some(removal) => remove(&removal),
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
    let failed = |sentence: String| (1, sentence);
    if removal.raised {
        let sentence = "menu-remove must be run without administrator rights; it works on your own account's folders";
        return Err((4, sentence.to_string()));
    }
    let local = removal
        .local
        .as_deref()
        .filter(|local| local.is_absolute())
        .ok_or_else(|| failed("the user's own folder is not known (LOCALAPPDATA is not set)".to_string()))?;
    let (exe_dir, launcher) = removal
        .exe_dir
        .as_deref()
        .map(|dir| (dir, dir.join(format!("{LAUNCHER}{}", std::env::consts::EXE_SUFFIX))))
        .filter(|(_, launcher)| launcher.is_file())
        .ok_or_else(|| failed(format!("{LAUNCHER} is not beside lazymkvctl")))?;
    if (removal.writable)(&launcher) || (removal.writable)(exe_dir) {
        return Err(failed(format!("{LAUNCHER} can be changed without administrator rights")));
    }
    let work = local.join("lazymkv").join(WORK_DIR);
    // The launcher's removal needs the work folder.
    fs::create_dir_all(&work).map_err(|_| failed(format!("the folder {} cannot be made", work.display())))?;

    let args = ["--teardown".into(), "--work".into(), work.clone().into_os_string()];
    let (code, output) = (removal.run)(&launcher, &args).unwrap_or((-1, Vec::new()));
    let output = String::from_utf8_lossy(&output);
    let last = output.lines().rfind(|line| !line.trim().is_empty());
    if code != 0 || last != Some(DONE) {
        return Err(failed(refusal(last)));
    }

    // `remove_dir_all` follows no link below the folder; a link in the folder's own place is left as it is.
    let is_folder = fs::symlink_metadata(&work).is_ok_and(|found| found.is_dir());
    if !is_folder || fs::remove_dir_all(&work).is_err() {
        return Err(failed(format!(
            "the container profile is removed, but the folder {} could not be deleted; delete it as an administrator",
            work.display()
        )));
    }
    let lock = local.join(USER_LOCK);
    if !lock_is_gone(&lock) {
        return Err(failed(format!("the lock file {} is still there", lock.display())));
    }
    Ok(format!(
        "removed: the container profile, the lock file and {}\n\
         left: the runs' folders in {}, and the access entry on the menu-runtime folder, which goes with that folder\n",
        work.display(),
        local.join("lazymkv").join(RUNS_DIR).display()
    ))
}

/// The sentence for a removal that the launcher's last line, `None` when it gave none, does not call done.
fn refusal(last: Option<&str>) -> String {
    let busy = last.is_some_and(|line| {
        line.starts_with("SBRUN teardown failed ") && line.split_whitespace().any(|word| word == "call=busy")
    });
    if busy {
        return "a menu session is running; run this again when it has ended".to_string();
    }
    let said: String = last.unwrap_or("no answer").chars().take(SAID_MAX).collect();
    format!("the set-up could not be removed: {said}")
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

    use super::{Removal, LAUNCHER, USER_LOCK, WORK_DIR};
    use crate::{run, run_with, Env};

    const OK: &str = "SBRUN teardown ok\n";

    /// One made-up machine: a launcher that cannot be changed beside lazymkvctl in `bin`, the user's folder `local`,
    /// and what the launcher answers (None: it cannot be started).
    struct Machine {
        scratch: Scratch,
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
            let (bin, local) = (scratch.0.join("bin"), scratch.0.join("local"));
            fs::create_dir_all(&bin).unwrap();
            fs::create_dir_all(&local).unwrap();
            fs::write(bin.join(format!("{LAUNCHER}{}", std::env::consts::EXE_SUFFIX)), "program").unwrap();
            Machine {
                scratch,
                raised: false,
                exe_dir: Some(bin),
                local: Some(local),
                writable: Vec::new(),
                answer: Some((0, OK.to_string())),
                calls: RefCell::new(Vec::new()),
            }
        }

        fn launcher(&self) -> PathBuf {
            self.scratch.0.join("bin").join(format!("{LAUNCHER}{}", std::env::consts::EXE_SUFFIX))
        }

        fn work(&self) -> PathBuf {
            self.scratch.0.join("local").join("lazymkv").join(WORK_DIR)
        }

        fn lock(&self) -> PathBuf {
            self.scratch.0.join("local").join(USER_LOCK)
        }

        fn remove(&self) -> Ran {
            self.ran(&["menu-remove"])
        }

        fn ran(&self, argv: &[&str]) -> Ran {
            let writable = |path: &Path| self.writable.iter().any(|p| p == path);
            let start = |program: &Path, args: &[OsString]| -> io::Result<(i32, Vec<u8>)> {
                self.calls.borrow_mut().push((program.to_path_buf(), args.to_vec()));
                match &self.answer {
                    Some((code, output)) => Ok((*code, output.clone().into_bytes())),
                    None => Err(io::Error::from(io::ErrorKind::NotFound)),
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
            let code = run_with(&argv, env, None, Some(removal));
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
        let runs = machine.scratch.0.join("local").join("lazymkv").join("menu-agent");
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
        for argv in [&["menu-remove"][..], &["menu-remove", "more"][..]] {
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
            machine.refuses(1, "the user's own folder is not known (LOCALAPPDATA is not set)");
            assert!(machine.calls.borrow().is_empty());
        }
    }

    #[test]
    fn menu_remove_needs_the_launcher_beside_it() {
        let mut machine = Machine::new("ctl-menu-remove-no-launcher");
        fs::remove_file(machine.launcher()).unwrap();
        machine.refuses(1, "lazymkv-menu-launch is not beside lazymkvctl");
        fs::create_dir(machine.launcher()).unwrap();
        machine.refuses(1, "lazymkv-menu-launch is not beside lazymkvctl");
        machine.exe_dir = None;
        machine.refuses(1, "lazymkv-menu-launch is not beside lazymkvctl");
        assert!(machine.calls.borrow().is_empty());
        assert!(!machine.work().exists());
    }

    #[test]
    fn a_launcher_the_user_can_write_is_refused() {
        let mut machine = Machine::new("ctl-menu-remove-writable");
        for writable in [machine.launcher(), machine.scratch.0.join("bin")] {
            machine.writable = vec![writable];
            machine.refuses(1, "lazymkv-menu-launch can be changed without administrator rights");
        }
        assert!(machine.calls.borrow().is_empty());
        assert!(!machine.work().exists());
    }

    #[test]
    fn menu_remove_says_when_the_work_folder_cannot_be_made() {
        let machine = Machine::new("ctl-menu-remove-unmade");
        machine.scratch.write("local/lazymkv", "a file");
        machine.refuses(1, &format!("the folder {} cannot be made", machine.work().display()));
        assert!(machine.calls.borrow().is_empty());
    }

    #[test]
    fn a_busy_answer_says_a_session_is_running() {
        let mut machine = Machine::new("ctl-menu-remove-busy");
        machine.scratch.write("local/lazymkv/menu-work/kept", "x");
        machine.answer = Some((70, "SBRUN teardown failed call=busy error=32\n".to_string()));
        machine.refuses(1, "a menu session is running; run this again when it has ended");
        assert!(machine.work().join("kept").is_file());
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
            (None, "no answer"),
            (Some((70, "SBRUN teardown ok\n")), "SBRUN teardown ok"),
            (Some((0, "SBRUN teardown ok left_out=x\n")), "SBRUN teardown ok left_out=x"),
            (Some((0, "SBRUN teardown ok\nmore\n")), "more"),
        ] {
            let mut machine = Machine::new("ctl-menu-remove-line");
            machine.scratch.write("local/lazymkv/menu-work/kept", "x");
            fs::write(machine.lock(), "").unwrap();
            machine.answer = answer.map(|(code, output)| (code, output.to_string()));
            machine.refuses(1, &format!("the set-up could not be removed: {said}"));
            assert!(machine.work().join("kept").is_file() && machine.lock().is_file(), "{answer:?}");
        }
    }

    #[test]
    fn menu_remove_cuts_a_long_answer() {
        let mut machine = Machine::new("ctl-menu-remove-long");
        machine.answer = Some((70, "é".repeat(201)));
        machine.refuses(1, &format!("the set-up could not be removed: {}", "é".repeat(200)));
    }

    #[cfg(unix)]
    #[test]
    fn menu_remove_follows_no_link_below_the_work_folder() {
        let machine = Machine::new("ctl-menu-remove-link-inside");
        machine.scratch.write("outside/kept", "x");
        machine.scratch.write("local/lazymkv/menu-work/inside", "x");
        std::os::unix::fs::symlink(machine.scratch.0.join("outside"), machine.work().join("link")).unwrap();
        let ran = machine.remove();
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert!(!machine.work().exists());
        assert!(machine.scratch.0.join("outside").join("kept").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn menu_remove_does_not_delete_through_a_work_folder_that_is_a_link() {
        let machine = Machine::new("ctl-menu-remove-link-work");
        machine.scratch.write("outside/kept", "x");
        fs::create_dir_all(machine.scratch.0.join("local").join("lazymkv")).unwrap();
        std::os::unix::fs::symlink(machine.scratch.0.join("outside"), machine.work()).unwrap();
        machine.refuses(
            1,
            &format!(
                "the container profile is removed, but the folder {} could not be deleted; delete it as an administrator",
                machine.work().display()
            ),
        );
        assert!(machine.scratch.0.join("outside").join("kept").is_file());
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
            machine.refuses(1, &format!("the lock file {} is still there", machine.lock().display()));
            assert!(machine.lock().exists());
        }
    }
}
