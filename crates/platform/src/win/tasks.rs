//! The desktop app's tasks on Windows (its design, part 7.1): `SchTasks` checks the programs, makes and removes the
//! tasks and their folder through Task Scheduler's own interface (`task_service`), and starts the tasks and looks how
//! they stand with Windows' schtasks.exe. When that finds no task, the interface says whether Task Scheduler answers at
//! all. The steps and their order are in `crate::tasks`.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use super::folder::windows_folder;
use super::task_service::{reach, Service};
use super::{real_user_sid, JobProcessGuard};
use crate::tasks::{refuse_changeable, run_to_end, Ended};
use crate::{did_not_answer, within, Autostart, Host, RunError, Spawn, TaskKind, TaskSet, TaskSpec, TaskState};

/// How long one call to Task Scheduler itself may take, and one run of schtasks.exe.
pub(super) const LIMIT: Duration = Duration::from_secs(30);

/// The tasks of `set` in Windows' Task Scheduler, for the user behind this process (`real_user_sid`). `install` and
/// `remove` need raised rights, and so does `run` for the engine's task, but not for the app's; `state` needs only the
/// names of the set. `install` first checks that each program is there and that no ordinary program could change it
/// (Ruling SH-R13), and changes nothing when one fails. Then it makes the tasks and their folder in Task Scheduler
/// (`TaskSet::install`), so that content, owner and access list are ours, whoever made something of that name before.
/// `remove` takes away the tasks, the earlier one too, and the folder (`TaskSet::uninstall`).
/// Def: the desktop app's shell, task 5. Use: the same, task 9.
pub struct SchTasks {
    /// The names.
    pub set: TaskSet,
    /// The folder with the programs.
    pub programs: PathBuf,
    /// The arguments of the app's task, as the text of a command line.
    pub app_arguments: String,
    /// Says what an ordinary program could change.
    pub host: Arc<dyn Host>,
}

impl Autostart for SchTasks {
    fn install(&self) -> Result<(), String> {
        let user = real_user_sid().map_err(|error| format!("this process's token could not be read: {error}"))?;
        let specs: Vec<TaskSpec> = self.set.kinds.iter().map(|&kind| self.spec(kind, &user)).collect();
        if let Some(spec) = specs.iter().find(|spec| !spec.program.is_file()) {
            return Err(format!("{} is not there", spec.program.display()));
        }
        for spec in &specs {
            refuse_changeable(&spec.program, &*self.host)
                .map_err(|reason| format!("{reason}, so no task is made for it (SH-R13)"))?;
        }
        self.set.install(&specs, &Service)
    }

    fn remove(&self) -> Result<(), String> {
        self.set.uninstall(&Service)
    }

    fn run(&self, kind: TaskKind) -> Result<(), RunError> {
        self.set.start(kind, &schtasks)
    }

    fn state(&self, kind: TaskKind) -> Result<TaskState, String> {
        self.set.state(kind, &schtasks, &look)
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

/// Whether Task Scheduler itself answers, asked as `Service` does it. Err names the step that failed, or the limit.
fn look() -> Result<(), String> {
    within(LIMIT, reach).unwrap_or_else(|| Err(did_not_answer("Task Scheduler", LIMIT)))
}

/// Windows' folder of system programs, as Windows itself names it and not the environment.
pub(super) fn system_folder() -> Result<PathBuf, String> {
    let folder = windows_folder().ok_or("the Windows folder is not known")?;
    Ok(PathBuf::from(OsString::from_wide(&folder)).join("System32"))
}

/// Runs schtasks.exe with `arguments` to its end, at most for `LIMIT`, as `JobProcessGuard` starts every program: with
/// only the variables of `CHILD_ENV_NAMES`, no window and no input, in a Job Object of its own, so that ending it ends
/// nothing else. A program that a task starts is not in that Job Object, since Task Scheduler starts it.
pub(super) fn schtasks(arguments: &[&str]) -> Result<Ended, String> {
    let system = system_folder()?;
    let spawn = Spawn {
        program: system.join("schtasks.exe"),
        args: arguments.iter().map(|argument| argument.to_string()).collect(),
        cwd: Some(system),
        ..Spawn::default()
    };
    run_to_end(&JobProcessGuard, &spawn, LIMIT)
}

/// CI's Windows runner has raised rights from the start. So the tasks are really made, read and removed here. That one
/// really starts its program is shown in `win::app`; that an ordinary program may ask for it is left to the trial by
/// hand.
#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::process::Command;
    use std::time::Instant;

    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::Foundation::{GENERIC_ALL, GENERIC_EXECUTE, GENERIC_READ};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ALL_ACCESS, FILE_EXECUTE, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, WRITE_DAC,
    };

    use super::*;
    use crate::security::{owner_allowed, task_sddl, test_name, ADMINISTRATORS_SID, SYSTEM_SID};
    use crate::tasks::{task_xml, TaskService, TasksFolder, DATA_OF_ITS_OWN};
    use crate::win::app::tests::{limit, value, Stand, AS_APP};
    use crate::win::job::tests::{ended_within, open_process};
    use crate::win::{protect_data_folder, read_descriptor, Descriptor, ReadBack, WinHost};

    /// Both tasks and their names in Task Scheduler.
    const TASKS: [(TaskKind, &str); 2] = [(TaskKind::Engine, "engine"), (TaskKind::App, "app")];

    /// Tasks and programs of one test's own. A drop takes all of it away, whatever the test left.
    pub(crate) struct Trial {
        pub(crate) tasks: SchTasks,
        /// The folder that holds the programs' folder.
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
            let (programs, host) = (outer.join("bin"), Arc::new(WinHost::new()));
            let tasks = SchTasks { set, programs, app_arguments: "--elevated".into(), host };
            Trial { tasks, outer, user: real_user_sid().unwrap() }
        }

        /// A trial in a folder beside the Windows folder that only administrators can change, with a space, a letter
        /// outside ASCII and an `&` in its name.
        pub(crate) fn protected() -> Trial {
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
            for (kind, _) in TASKS {
                fs::copy(stand_in(), self.tasks.programs.join(kind.program())).unwrap();
            }
        }

        fn name(&self, kind: &str) -> String {
            format!(r"{}\{kind}", self.tasks.set.folder)
        }

        fn earlier(&self) -> &str {
            self.tasks.set.earlier.as_deref().unwrap()
        }

        /// Registers the task `task` as `xml` says, with schtasks.exe, as another program would. It reads a file in
        /// UTF-16 that begins with the byte order mark.
        fn register(&self, task: &str, xml: &str) {
            let file = self.outer.join("before.xml");
            let units = std::iter::once(0xFEFF).chain(xml.encode_utf16());
            fs::write(&file, units.flat_map(u16::to_le_bytes).collect::<Vec<u8>>()).unwrap();
            let made = schtasks(&["/Create", "/TN", task, "/XML", file.to_str().unwrap(), "/F"]).unwrap();
            assert_eq!(made.code, Some(0), "{}", made.said);
            assert!(there(task));
        }

        /// Registers the earlier task, as an older version left it.
        fn make_earlier(&self) {
            self.make_earlier_with("--no-window");
        }

        /// The same with these arguments. Its program is Windows' own: a run that is cut off leaves no task with raised
        /// rights whose program anyone can change.
        fn make_earlier_with(&self, arguments: &str) {
            let arguments = arguments.to_string();
            let spec = TaskSpec { program: stand_in(), arguments, ..self.tasks.spec(TaskKind::Engine, &self.user) };
            self.register(self.earlier(), &task_xml(&spec));
        }

        /// The same for this process's account under the name `user`, where the task usually has its number.
        pub(crate) fn make_earlier_of(&self, user: &str) {
            let spec = TaskSpec { program: stand_in(), ..self.tasks.spec(TaskKind::Engine, &self.user) };
            let id = |user: &str| format!("<UserId>{user}</UserId>");
            self.register(self.earlier(), &task_xml(&spec).replace(&id(&self.user), &id(user)));
        }

        /// What Task Scheduler says of the tasks' folder; None when it is not there.
        fn folder(&self) -> Option<TasksFolder> {
            Service.folder(&self.tasks.set.folder).unwrap()
        }

        /// Registers both tasks as a program of the user could: the user owns them and may do everything with them.
        /// They ask for no raised rights, so a run that is cut off leaves no task that could be changed into something
        /// harmful.
        fn make_theirs(&self) {
            let user = &self.user;
            for (kind, name) in TASKS {
                let theirs = format!("O:{user}D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{user})");
                let spec = TaskSpec { program: stand_in(), ..self.tasks.spec(kind, user) };
                let xml = task_xml(&spec).replace(&task_sddl(kind, user), &theirs);
                self.register(&self.name(name), &xml.replace("HighestAvailable", "LeastPrivilege"));
                let (kept, shown) = self.descriptor(name);
                let changeable = kept.entries.iter().any(|entry| entry.sid == *user && entry.mask & WRITE_DAC != 0);
                assert!(kept.owner == *user && changeable, "proves nothing, the old {name} is not the user's: {shown}");
            }
        }

        /// Makes only the engine's task, whose program gets `arguments` in place of the engine's.
        pub(crate) fn make_engine(&self, arguments: String) {
            let spec = TaskSpec { arguments, ..self.tasks.spec(TaskKind::Engine, &self.user) };
            let sddl = task_sddl(TaskKind::Engine, &self.user);
            let made = Service.register(&self.name("engine"), &task_xml(&spec), &sddl);
            assert_eq!(made, Ok(()));
        }

        /// What Task Scheduler says of the task `name`, for the text of a test that fails: its state (3 is ready, 4 is
        /// running), how many of it run, and the result of its last run.
        pub(crate) fn state(&self, name: &str) -> String {
            let task = format!(r"$t = $s.GetFolder('\{}').GetTask('{name}')", self.tasks.set.folder);
            let text = "'state {0}, {1} running, last result 0x{2:x}'";
            let values = "$t.State, $t.GetInstances(0).Count, $t.LastTaskResult";
            task_service(&format!("{task}; {text} -f {values}")).unwrap_or_else(|error| error)
        }

        /// The content that Task Scheduler keeps for the task `name`, and the same without the user. Only its plain
        /// letters are sure: the others come in the letters of the console.
        fn content(&self, name: &str) -> (String, String) {
            let xml = output_of("schtasks.exe", &["/Query", "/TN", &self.name(name), "/XML"]).unwrap();
            let shown = xml.replace(&self.user, "the user");
            (xml, shown)
        }

        /// The owner and the access list that Task Scheduler really keeps for the task `name`, which may hold more than
        /// it was given; and the same as text, without the user.
        fn descriptor(&self, name: &str) -> (ReadBack, String) {
            // 5 asks for the owner (1) and the list (4).
            let folder = &self.tasks.set.folder;
            let script = format!(r"$s.GetFolder('\{folder}').GetTask('{name}').GetSecurityDescriptor(5)");
            let sddl = task_service(&script).unwrap();
            let sddl = sddl.trim();
            let shown = sddl.replace(&self.user, "the user");
            assert!(sddl.starts_with("O:"), "{name}: no descriptor came: {shown}");
            let kept = Descriptor::from_sddl(sddl).unwrap_or_else(|error| panic!("{name}: {error}: {shown}"));
            (read_descriptor(kept.as_ptr()), shown)
        }

        /// Checks that an ordinary program can change neither task, and can start, and so end, only the app's: whoever
        /// can change a task has the highest rights, and its owner can change its list. SYSTEM, as which Task Scheduler
        /// runs, and Administrators can do everything with both. An entry of kind 0 allows.
        fn check_descriptors(&self) {
            const READ: u32 = FILE_GENERIC_READ | GENERIC_READ;
            for (kind, name) in TASKS {
                let (kept, shown) = self.descriptor(name);
                assert!(owner_allowed(&kept.owner), "{name} is owned by neither Administrators nor SYSTEM: {shown}");
                assert_eq!(kept.entries.len(), 3, "{name} has not the three entries it was given: {shown}");
                for sid in [SYSTEM_SID, ADMINISTRATORS_SID] {
                    let full = |mask| mask == FILE_ALL_ACCESS || mask == GENERIC_ALL;
                    let mut entries = kept.entries.iter();
                    let allowed = entries.any(|entry| entry.kind == 0 && entry.sid == sid && full(entry.mask));
                    assert!(allowed, "{name} gives {sid} no full access: {shown}");
                }
                let mut granted = 0;
                for entry in kept.entries.iter().filter(|entry| !owner_allowed(&entry.sid)) {
                    assert!(entry.kind == 0 && entry.sid == self.user, "{name} is open to another account: {shown}");
                    granted |= entry.mask;
                }
                let starts = granted & (FILE_EXECUTE | GENERIC_EXECUTE) != 0;
                assert_eq!(starts, kind == TaskKind::App, "{name}: who can start it: {shown}");
                let allowed = if starts { READ | FILE_GENERIC_EXECUTE | GENERIC_EXECUTE } else { READ };
                assert_eq!(granted & !allowed, 0, "{name} can be changed: {shown}");
                assert_ne!(granted & READ, 0, "{name} cannot be read: {shown}");
            }
        }
    }

    /// It ignores every error: it also runs while a failed assertion unwinds, when a panic would end all tests.
    impl Drop for Trial {
        fn drop(&mut self) {
            for task in [self.name("engine"), self.name("app")].iter().chain(&self.tasks.set.earlier) {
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
    fn output_of(program: &str, arguments: &[&str]) -> Result<String, String> {
        let mut command = Command::new(system_folder()?.join(program));
        let output = command.args(arguments).output().map_err(|error| format!("{program}: {error}"))?;
        Ok(String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned())
    }

    /// What `script` prints; its `$s` is Task Scheduler's own interface for scripts.
    fn task_service(script: &str) -> Result<String, String> {
        let script = format!("$s = New-Object -ComObject Schedule.Service; $s.Connect(); {script}");
        output_of(r"WindowsPowerShell\v1.0\powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", &script])
    }

    #[test]
    fn the_tasks_are_registered_run_and_removed() {
        let trial = Trial::protected();
        trial.make_earlier();
        assert_eq!(trial.tasks.run(TaskKind::App), Err(RunError::Missing));

        assert_eq!(trial.tasks.install(), Ok(()));
        for ((kind, name), program) in TASKS.into_iter().zip(["lazymkv-engine.exe", "lazymkv.exe"]) {
            let (xml, shown) = trial.content(name);
            assert!(xml.contains(&task_sddl(kind, &trial.user)), "{shown}");
            assert!(xml.contains(&format!(r"\bin\{program}</Command>")), "{shown}");
        }
        assert!(!there(trial.earlier()), "the earlier task is still there");
        assert_eq!(trial.tasks.run(TaskKind::App), Ok(()));

        assert_eq!(trial.tasks.remove(), Ok(()));
        assert_eq!(trial.tasks.run(TaskKind::App), Err(RunError::Missing));
        assert!(!there(&trial.name("engine")));
        assert_eq!(trial.tasks.remove(), Ok(()), "with nothing left to remove");
    }

    /// Ruling SP-E12. The app asks for a start while the old engine still ends, and again while the new one comes up.
    /// Task Scheduler ignores that; were it an error too, the first of these would end the start at once. The engine is
    /// played by the stand-in of `win::app` that stays until its `Stand` is dropped.
    #[test]
    fn a_start_of_a_task_that_still_runs_is_no_error() {
        let trial = Trial::protected();
        let stand = Stand::new(&trial.tasks.programs);
        trial.make_engine(AS_APP.join(" "));
        assert_eq!(trial.tasks.run(TaskKind::Engine), Ok(()));
        let started = stand.came("app-", 1, limit());
        assert!(started, "the task did not start its program: {}", trial.state("engine"));
        let process = open_process(value(&stand.first("app-"), "pid ").parse().unwrap());

        let again = trial.tasks.run(TaskKind::Engine);
        assert!(!ended_within(&process, Duration::ZERO), "proves nothing, the program had ended: {again:?}");
        assert_eq!(again, Ok(()), "{}", trial.state("engine"));
    }

    #[test]
    fn an_ordinary_program_can_change_neither_task_and_start_only_the_app() {
        let trial = Trial::protected();
        assert_eq!(trial.tasks.install(), Ok(()));
        trial.check_descriptors();
    }

    #[test]
    fn a_repair_keeps_the_descriptors() {
        let trial = Trial::protected();
        assert_eq!(trial.tasks.install(), Ok(()));
        assert_eq!(trial.tasks.install(), Ok(()));
        trial.check_descriptors();
    }

    /// Rulings SH-E15 and SH-E23: who owned the tasks that were there before has no hold on the new ones. Their folder
    /// is one that schtasks.exe made, to which every user may write.
    #[test]
    fn tasks_that_the_user_owns_are_taken_over() {
        let trial = Trial::protected();
        trial.make_theirs();
        assert!(!trial.folder().unwrap().ours, "proves nothing: the folder is ours already");
        assert_eq!(trial.tasks.install(), Ok(()));
        trial.check_descriptors();
        assert!(trial.folder().unwrap().ours);
    }

    /// The app's own repair does this while the app and the engine run, which the old tasks started.
    #[test]
    fn a_folder_is_made_anew_while_a_program_of_its_task_runs() {
        let trial = Trial::protected();
        trial.make_theirs();
        assert_eq!(Service.delete(&trial.name("engine")), Ok(()));
        let pair = Pair::start(&trial, 4322);
        assert!(!trial.folder().unwrap().ours, "proves nothing: the folder is ours already");
        let before = pair.running().unwrap();

        assert_eq!(trial.tasks.install(), Ok(()));
        assert!(trial.folder().unwrap().ours);
        for (_, name) in TASKS {
            assert!(there(&trial.name(name)), "{name} is not there");
        }
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(pair.running().unwrap(), before, "the programs of the old task did not go on");
    }

    /// The content comes from Task Scheduler, which writes it in its own way.
    #[test]
    fn an_earlier_task_with_a_data_folder_is_refused_and_stays() {
        let trial = Trial::protected();
        trial.make_earlier_with(r#"--no-window "--data" "D:\Zoé & Co""#);
        assert_eq!(trial.tasks.install(), Err(DATA_OF_ITS_OWN.to_string()));
        assert!(there(trial.earlier()), "the earlier task was removed");
        assert_eq!(trial.folder(), None);
    }

    #[test]
    fn the_removal_takes_the_earlier_task_and_the_folder() {
        let trial = Trial::protected();
        assert_eq!(trial.tasks.install(), Ok(()));
        trial.make_earlier();
        assert_eq!(trial.tasks.remove(), Ok(()));
        assert!(!there(trial.earlier()), "the earlier task is still there");
        for (_, name) in TASKS {
            assert!(!there(&trial.name(name)), "{name} is still there");
        }
        assert_eq!(trial.folder(), None);
    }

    #[test]
    fn the_content_of_a_task_that_is_taken_over_is_replaced() {
        let trial = Trial::protected();
        trial.make_theirs();
        assert_eq!(trial.tasks.install(), Ok(()));
        for ((_, name), program) in TASKS.into_iter().zip(["lazymkv-engine.exe", "lazymkv.exe"]) {
            let (xml, shown) = trial.content(name);
            assert!(xml.contains(&format!(r"\bin\{program}</Command>")), "{shown}");
            assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"), "{shown}");
            assert!(!xml.contains("hostname.exe") && !xml.contains("LeastPrivilege"), "{shown}");
        }
    }

    /// Ruling SH-E23: a task that is there has an owner of its own, and Windows would leave it that owner.
    #[test]
    fn a_name_that_is_taken_is_refused_and_its_task_stays_as_it_was() {
        let trial = Trial::protected();
        trial.make_theirs();
        let kept = || (trial.descriptor("app").1, trial.content("app").1);
        let before = kept();
        let xml = task_xml(&trial.tasks.spec(TaskKind::App, &trial.user));
        let done = Service.register(&trial.name("app"), &xml, &task_sddl(TaskKind::App, &trial.user));
        assert_eq!(done, Err("RegisterTask failed with 0x800700b7".into()));
        assert_eq!(kept(), before);
    }

    /// Task Scheduler, which is given a content that is no XML.
    struct NoXml;

    impl TaskService for NoXml {
        fn xml(&self, task: &str) -> Result<Option<String>, String> {
            Service.xml(task)
        }

        fn register(&self, task: &str, _: &str, sddl: &str) -> Result<(), String> {
            Service.register(task, "no XML", sddl)
        }

        fn delete(&self, task: &str) -> Result<(), String> {
            Service.delete(task)
        }

        fn folder(&self, name: &str) -> Result<Option<TasksFolder>, String> {
            Service.folder(name)
        }

        fn make_folder(&self, name: &str, sddl: &str) -> Result<(), String> {
            Service.make_folder(name, sddl)
        }

        fn delete_folder(&self, name: &str) -> Result<bool, String> {
            Service.delete_folder(name)
        }
    }

    #[test]
    fn a_content_that_task_scheduler_refuses_is_an_error_with_its_step_and_code() {
        let trial = Trial::protected();
        let specs = [trial.tasks.spec(TaskKind::App, &trial.user)];
        let error = trial.tasks.set.install(&specs, &NoXml).unwrap_err();
        let start = format!("registering the task {}: RegisterTask failed with 0x8", trial.name("app"));
        let digits = error.strip_prefix(&start).and_then(|rest| rest.split(';').next()).unwrap_or_default();
        assert!(digits.len() == 7 && digits.chars().all(|digit| digit.is_ascii_hexdigit()), "{error}");
        assert!(!there(&trial.name("app")));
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
        assert!(error.ends_with(", so no task is made for it (SH-R13)"), "{error}");
        assert!(!there(&trial.name("engine")) && !there(&trial.name("app")), "a task was registered");
        assert!(there(trial.earlier()), "the earlier task was removed");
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
    fn a_registered_task_is_ready() {
        let trial = Trial::protected();
        assert_eq!(trial.tasks.install(), Ok(()));
        for (kind, name) in TASKS {
            assert_eq!(trial.tasks.state(kind), Ok(TaskState::Ready), "{}", trial.content(name).1);
        }
    }

    /// As a user does it in Task Scheduler's window: the task itself, or its trigger.
    #[test]
    fn a_task_that_was_switched_off_is_off() {
        let trial = Trial::protected();
        assert_eq!(trial.tasks.install(), Ok(()));
        let engine = trial.name("engine");
        for (switch, expected) in [("/DISABLE", TaskState::Off), ("/ENABLE", TaskState::Ready)] {
            let changed = schtasks(&["/Change", "/TN", &engine, switch]).unwrap();
            assert_eq!(changed.code, Some(0), "{switch}: {}", changed.said);
            assert_eq!(trial.tasks.state(TaskKind::Engine), Ok(expected), "{}", trial.content("engine").1);
            assert_eq!(trial.tasks.state(TaskKind::App), Ok(TaskState::Ready), "the other task");
        }
        let spec = TaskSpec { program: stand_in(), ..trial.tasks.spec(TaskKind::Engine, &trial.user) };
        let (on, off) = ("<LogonTrigger><Enabled>true</Enabled>", "<LogonTrigger><Enabled>false</Enabled>");
        trial.register(&engine, &task_xml(&spec).replace(on, off));
        assert_eq!(trial.tasks.state(TaskKind::Engine), Ok(TaskState::Off), "{}", trial.content("engine").1);
    }

    /// IN-R25: a removal of the installer's own task has to show, whatever an old script left.
    #[test]
    fn an_older_task_does_not_count() {
        let trial = Trial::protected();
        trial.make_earlier();
        assert_eq!(trial.tasks.state(TaskKind::Engine), Ok(TaskState::Missing));
        assert_eq!(trial.tasks.state(TaskKind::App), Ok(TaskState::Missing));
    }

    /// Neither the tasks nor their folder in Task Scheduler are there, and Task Scheduler itself says that it answers.
    #[test]
    fn no_task_is_missing() {
        let scratch = Scratch::new("tasks-none");
        let trial = Trial::new(scratch.0.clone());
        for (kind, name) in TASKS {
            assert_eq!(trial.tasks.state(kind), Ok(TaskState::Missing), "{name}");
        }
    }

    /// Two programs of Windows in the place of the watcher and its engine: cmd.exe, which a task starts, waits for
    /// ping.exe.
    struct Pair {
        /// The count of pings, which tells the two from every other program. Each test has its own, since tests run
        /// at the same time.
        pings: u32,
    }

    impl Pair {
        /// Registers an engine's task that starts them, starts it, and waits until both run.
        fn start(trial: &Trial, pings: u32) -> Pair {
            let spec = TaskSpec {
                program: system_folder().unwrap().join("cmd.exe"),
                arguments: format!("/d /c ping.exe -n {pings} 127.0.0.1"),
                ..trial.tasks.spec(TaskKind::Engine, &trial.user)
            };
            let sddl = task_sddl(TaskKind::Engine, &trial.user);
            assert_eq!(Service.register(&trial.name("engine"), &task_xml(&spec), &sddl), Ok(()));
            let pair = Pair { pings };
            assert_eq!(trial.tasks.run(TaskKind::Engine), Ok(()));
            let begun = Instant::now();
            loop {
                let running = pair.running().unwrap();
                if running.len() == 2 {
                    return pair;
                }
                assert!(begun.elapsed() < Duration::from_secs(60), "{running:?} runs: {}", trial.state("engine"));
                std::thread::sleep(Duration::from_millis(200));
            }
        }

        /// What runs of the two, one `<program> <process id>` for each, in small letters and in order. The question
        /// needs no module of PowerShell, whose folders the program that runs the tests may have changed.
        fn running(&self) -> Result<Vec<String>, String> {
            let query = format!(
                "SELECT Name, ProcessId FROM Win32_Process WHERE CommandLine LIKE ''%-n {} %'' \
                 AND (Name = ''cmd.exe'' OR Name = ''ping.exe'')",
                self.pings
            );
            let each = "ForEach-Object { '{0} {1}' -f $_.Name, $_.ProcessId }";
            let script = format!("([wmisearcher]'{query}').Get() | {each}");
            let powershell = r"WindowsPowerShell\v1.0\powershell.exe";
            let said = output_of(powershell, &["-NoProfile", "-NonInteractive", "-Command", &script])?.to_lowercase();
            let mut found: Vec<String> = said.lines().map(|line| line.trim().to_string()).collect();
            found.sort();
            let known = |line: &String| line.starts_with("cmd.exe ") || line.starts_with("ping.exe ");
            if found.iter().all(known) { Ok(found) } else { Err(said) }
        }
    }

    /// Ends what is left of the two. It ignores every error, as `Trial`'s drop does.
    impl Drop for Pair {
        fn drop(&mut self) {
            for program in self.running().unwrap_or_default() {
                if let Some((_, id)) = program.split_once(' ') {
                    let _ = output_of("taskkill.exe", &["/F", "/PID", id]);
                }
            }
        }
    }

    /// "End" in Task Scheduler ends only the program that the task started, the watcher, and the engine that it waits
    /// for goes on without one: found on Windows on 2026-12-29 (the installer design, part 16, had left it open), and
    /// shown here with two programs of Windows.
    #[test]
    fn the_end_of_a_task_leaves_the_engine_running() {
        let trial = Trial::protected();
        let pair = Pair::start(&trial, 4321);

        let ended = schtasks(&["/End", "/TN", &trial.name("engine")]).unwrap();
        assert_eq!(ended.code, Some(0), "{}", ended.said);
        let begun = Instant::now();
        let left = loop {
            let left = pair.running().unwrap();
            if !left.iter().any(|line| line.starts_with("cmd.exe ")) {
                break left;
            }
            assert!(begun.elapsed() < Duration::from_secs(10), "the started program was not ended: {left:?}");
            std::thread::sleep(Duration::from_millis(200));
        };
        assert!(matches!(&left[..], [line] if line.starts_with("ping.exe ")), "{left:?}");
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(pair.running().unwrap(), left, "the program that it waits for did not go on");
    }

    #[test]
    fn schtasks_is_the_one_of_windows() {
        assert!(system_folder().unwrap().join("schtasks.exe").is_file());
        let ended = schtasks(&["/Query", "/TN", &test_name("tasks-none")]).unwrap();
        assert_ne!(ended.code, Some(0));
        assert!(!ended.said.is_empty(), "its reason did not arrive");
    }
}
