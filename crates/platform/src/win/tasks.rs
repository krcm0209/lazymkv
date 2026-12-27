//! The desktop app's tasks on Windows (its design, part 7.1): `SchTasks` checks the programs, protects the folder for
//! the XML files and runs Windows' own schtasks.exe. The steps and their order are in `crate::tasks`.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use super::folder::windows_folder;
use super::{own_token, protect_data_folder, JobProcessGuard};
use crate::tasks::{refuse_changeable, run_to_end, Ended};
use crate::{Autostart, Host, RunError, Spawn, TaskKind, TaskSet, TaskSpec};

/// How long one run of schtasks.exe may take.
const LIMIT: Duration = Duration::from_secs(30);

/// The tasks of `set` in Windows' Task Scheduler, for the user who runs this. `install` and `remove` need raised
/// rights, `run` does not. `install` first checks that each program is there and that no ordinary program could change
/// it (Ruling SH-R13), and changes nothing when one fails; then it makes `data` the protected folder that
/// `protect_data_folder` describes, writes the tasks' XML files there for as long as schtasks.exe reads them, and last
/// removes the earlier task. `remove` leaves the set's empty folder in Task Scheduler, since schtasks.exe cannot remove
/// one. Def: the desktop app's shell, task 5. Use: the same, task 9.
pub struct SchTasks {
    /// The names.
    pub set: TaskSet,
    /// The folder with the programs.
    pub programs: PathBuf,
    /// The app's or the engine's data folder.
    pub data: PathBuf,
    /// The arguments of the app's task, as the text of a command line.
    pub app_arguments: String,
    /// Says what an ordinary program could change.
    pub host: Arc<dyn Host>,
}

impl Autostart for SchTasks {
    fn install(&self) -> Result<(), String> {
        let own = own_token().map_err(|error| format!("this process's token could not be read: {error}"))?;
        let specs: Vec<TaskSpec> = self.set.kinds.iter().map(|&kind| self.spec(kind, &own.user_sid)).collect();
        if let Some(spec) = specs.iter().find(|spec| !spec.program.is_file()) {
            return Err(format!("{} is not there", spec.program.display()));
        }
        for spec in &specs {
            refuse_changeable(&spec.program, &*self.host)?;
        }
        // Until here nothing was changed.
        protect_data_folder(&self.data, &own.user_sid)?;
        self.set.register(&specs, &self.data, &schtasks)
    }

    fn remove(&self) -> Result<(), String> {
        self.set.unregister(&schtasks)
    }

    fn run(&self, kind: TaskKind) -> Result<(), RunError> {
        self.set.start(kind, &schtasks)
    }
}

impl SchTasks {
    /// What the task `kind` of the user `user_sid` starts.
    fn spec(&self, kind: TaskKind, user_sid: &str) -> TaskSpec {
        let arguments = match kind {
            TaskKind::Engine => "--no-window",
            TaskKind::App => &self.app_arguments,
        };
        TaskSpec {
            kind,
            program: self.programs.join(kind.program()),
            arguments: arguments.to_string(),
            user_sid: user_sid.to_string(),
        }
    }
}

/// Windows' folder of system programs, as Windows itself names it and not the environment.
fn system_folder() -> Result<PathBuf, String> {
    let folder = windows_folder().ok_or("the Windows folder is not known")?;
    Ok(PathBuf::from(OsString::from_wide(&folder)).join("System32"))
}

/// Runs schtasks.exe with `arguments` to its end, at most for `LIMIT`, as `JobProcessGuard` starts every program: with
/// only the variables of `CHILD_ENV_NAMES`, no window and no input, in a Job Object of its own, so that ending it ends
/// nothing else. A program that a task starts is not in that Job Object, since Task Scheduler starts it.
fn schtasks(arguments: &[&str]) -> Result<Ended, String> {
    let system = system_folder()?;
    let spawn = Spawn {
        program: system.join("schtasks.exe"),
        args: arguments.iter().map(|argument| argument.to_string()).collect(),
        cwd: Some(system),
        ..Spawn::default()
    };
    run_to_end(&JobProcessGuard, &spawn, LIMIT)
}

/// CI's Windows runner has raised rights and no desktop. So the tasks are really made, read and removed here, while
/// that one really starts its program, and that an ordinary program may ask for it, is left to the trial by hand.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::Foundation::{GENERIC_EXECUTE, GENERIC_READ};
    use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};

    use super::*;
    use crate::security::{owner_allowed, task_sddl, test_name};
    use crate::tasks::{task_xml, utf16_file};
    use crate::win::{read_descriptor, Descriptor, WinHost};

    /// Tasks, programs and a data folder of one test's own. A drop takes all of it away, whatever the test left.
    struct Trial {
        tasks: SchTasks,
        /// The folder that holds the programs' folder and the data folder.
        outer: PathBuf,
        user: String,
    }

    impl Trial {
        /// Both tasks, not registered yet, whose programs are in the folder `bin` of `outer`.
        fn new(outer: PathBuf) -> Trial {
            let set = TaskSet {
                folder: test_name("tasks"),
                kinds: vec![TaskKind::Engine, TaskKind::App],
                earlier: Some(test_name("tasks-earlier")),
            };
            let (programs, data) = (outer.join("bin"), outer.join("data"));
            let tasks =
                SchTasks { set, programs, data, app_arguments: "--elevated".into(), host: Arc::new(WinHost::new()) };
            Trial { tasks, outer, user: own_token().unwrap().user_sid }
        }

        /// A trial in a folder beside the Windows folder that only administrators can change, with a space, a letter
        /// outside ASCII and an `&` in its name.
        fn protected() -> Trial {
            let windows = PathBuf::from(OsString::from_wide(&windows_folder().unwrap()));
            let drive = windows.ancestors().last().unwrap();
            let trial = Trial::new(drive.join(format!("{} Zoé & Co", test_name("tasks"))));
            protect_data_folder(&trial.outer, &trial.user).unwrap();
            trial.put_programs();
            trial
        }

        /// Makes the programs' folder with two copies of `stand_in`.
        fn put_programs(&self) {
            fs::create_dir(&self.tasks.programs).unwrap();
            for kind in [TaskKind::Engine, TaskKind::App] {
                fs::copy(stand_in(), self.tasks.programs.join(kind.program())).unwrap();
            }
        }

        fn name(&self, kind: &str) -> String {
            format!(r"{}\{kind}", self.tasks.set.folder)
        }

        fn earlier(&self) -> &str {
            self.tasks.set.earlier.as_deref().unwrap()
        }

        /// Registers the earlier task, as an older version left it. Its program is Windows' own: a run that is cut off
        /// leaves no task with raised rights whose program anyone can change.
        fn make_earlier(&self) {
            let file = self.outer.join("earlier.xml");
            let spec = TaskSpec { program: stand_in(), ..self.tasks.spec(TaskKind::Engine, &self.user) };
            fs::write(&file, utf16_file(&task_xml(&spec))).unwrap();
            let made = schtasks(&["/Create", "/TN", self.earlier(), "/XML", file.to_str().unwrap(), "/F"]).unwrap();
            assert_eq!(made.code, Some(0), "{}", made.said);
            assert!(there(self.earlier()));
        }
    }

    impl Drop for Trial {
        fn drop(&mut self) {
            for task in [self.earlier(), &self.name("engine"), &self.name("app")] {
                let _ = schtasks(&["/Delete", "/TN", task, "/F"]);
            }
            let _ = task_service(&format!(r"$s.GetFolder('\').DeleteFolder('{}', 0)", self.tasks.set.folder));
            // A program that a task started may still hold its file for a moment.
            for _ in 0..50 {
                if fs::remove_dir_all(&self.outer).is_ok() || !self.outer.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }

    /// A program of Windows that ends at once.
    fn stand_in() -> PathBuf {
        system_folder().unwrap().join("hostname.exe")
    }

    /// Whether Task Scheduler has the task `name`.
    fn there(name: &str) -> bool {
        schtasks(&["/Query", "/TN", name]).unwrap().code == Some(0)
    }

    /// What a program of the system folder prints, errors included, read without the code under test.
    fn output_of(program: &str, arguments: &[&str]) -> String {
        let output = Command::new(system_folder().unwrap().join(program)).args(arguments).output().unwrap();
        String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned()
    }

    /// What `script` prints; its `$s` is Task Scheduler's own interface for scripts.
    fn task_service(script: &str) -> String {
        let script = format!("$s = New-Object -ComObject Schedule.Service; $s.Connect(); {script}");
        output_of(r"WindowsPowerShell\v1.0\powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", &script])
    }

    #[test]
    fn the_tasks_are_registered_run_and_removed() {
        let trial = Trial::protected();
        trial.make_earlier();
        assert_eq!(trial.tasks.run(TaskKind::App), Err(RunError::Missing));

        assert_eq!(trial.tasks.install(), Ok(()));
        for (name, program) in [("engine", "lazymkv-engine.exe"), ("app", "lazymkv.exe")] {
            // Only plain letters are compared: the others come in the letters of the console.
            let xml = output_of("schtasks.exe", &["/Query", "/TN", &trial.name(name), "/XML"]);
            let shown = xml.replace(&trial.user, "the user");
            assert!(xml.contains(&task_sddl(&trial.user)), "{shown}");
            assert!(xml.contains(&format!(r"\bin\{program}</Command>")), "{shown}");
        }
        assert!(!there(trial.earlier()), "the earlier task is still there");
        assert_eq!(fs::read_dir(&trial.tasks.data).unwrap().count(), 0, "an XML file is left");

        assert_eq!(trial.tasks.install(), Ok(()), "registering once more, as a repair does");
        assert_eq!(trial.tasks.run(TaskKind::App), Ok(()));

        assert_eq!(trial.tasks.remove(), Ok(()));
        assert_eq!(trial.tasks.run(TaskKind::App), Err(RunError::Missing));
        assert!(!there(&trial.name("engine")));
        assert_eq!(trial.tasks.remove(), Ok(()), "with nothing left to remove");
    }

    /// The descriptor that Task Scheduler really keeps, which may hold more than the XML asked for: whoever owns the
    /// task could change its list, and whoever can change the task has the highest rights.
    #[test]
    fn an_ordinary_program_can_change_neither_task() {
        const READ_AND_START: u32 = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE | GENERIC_READ | GENERIC_EXECUTE;
        let trial = Trial::protected();
        assert_eq!(trial.tasks.install(), Ok(()));
        for name in ["engine", "app"] {
            // 5 asks for the owner (1) and the list (4).
            let folder = &trial.tasks.set.folder;
            let script = format!(r"$s.GetFolder('\{folder}').GetTask('{name}').GetSecurityDescriptor(5)");
            let sddl = task_service(&script);
            let sddl = sddl.trim();
            let shown = sddl.replace(&trial.user, "the user");
            assert!(sddl.starts_with("O:"), "{name}: no descriptor came: {shown}");
            let kept = Descriptor::from_sddl(sddl).unwrap_or_else(|error| panic!("{name}: {error}: {shown}"));
            let kept = read_descriptor(kept.as_ptr());
            assert!(owner_allowed(&kept.owner), "{name} is owned by neither Administrators nor SYSTEM: {shown}");
            let others: Vec<_> = kept.entries.iter().filter(|entry| !owner_allowed(&entry.sid)).collect();
            assert!(!others.is_empty(), "{name} is not open to the user: {shown}");
            for entry in others {
                assert!(entry.sid == trial.user, "{name} is open to another account: {shown}");
                assert_eq!(entry.mask & !READ_AND_START, 0, "{name} can be changed: {shown}");
            }
        }
    }

    /// Ruling SH-R13: the folder for temporary files belongs to the user.
    #[test]
    fn programs_an_ordinary_program_can_change_are_refused() {
        let scratch = Scratch::new("tasks");
        let trial = Trial::new(scratch.0.clone());
        trial.put_programs();
        trial.make_earlier();
        let error = trial.tasks.install().unwrap_err();
        assert!(error.contains(&scratch.0.display().to_string()), "{error}");
        assert!(error.starts_with("an ordinary program could change "), "{error}");
        assert!(!there(&trial.name("engine")) && !there(&trial.name("app")), "a task was registered");
        assert!(there(trial.earlier()), "the earlier task was removed");
        assert!(!trial.tasks.data.exists(), "the data folder was made");
    }

    #[test]
    fn a_program_that_is_not_there_is_named() {
        let scratch = Scratch::new("tasks-missing");
        let trial = Trial::new(scratch.0.clone());
        trial.put_programs();
        let missing = trial.tasks.programs.join("lazymkv.exe");
        fs::remove_file(&missing).unwrap();
        assert_eq!(trial.tasks.install(), Err(format!("{} is not there", missing.display())));
        assert!(!there(&trial.name("engine")));
    }

    #[test]
    fn schtasks_is_the_one_of_windows() {
        assert!(system_folder().unwrap().join("schtasks.exe").is_file());
        let ended = schtasks(&["/Query", "/TN", &test_name("tasks-none")]).unwrap();
        assert_ne!(ended.code, Some(0));
        assert!(!ended.said.is_empty(), "its reason did not arrive");
    }
}
