//! The engine's way to start the desktop app, and to see whether it runs (the desktop app's design, part 7.1).
//!
//! The tools end with the engine, each in a Job Object of its own (`job`). The app must outlive it: it tells the user
//! that the engine is gone and starts it again. So it is put in no Job Object, and it gets no handle of the engine.
//! std's `Command` cannot do the second: with it, a new program always gets every handle of this process that can be
//! inherited, and one that the engine itself inherited can be, such as a pipe for its output. That pipe would stay open
//! as long as the app runs. So `CreateProcessW` is called here.

use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::Arc;

use windows_sys::Win32::System::Threading::{
    CreateProcessW, CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, NORMAL_PRIORITY_CLASS, PROCESS_INFORMATION,
    STARTUPINFOW,
};

use super::instance::app_runs;
use super::user_start::environment_block;
use super::wide;
use crate::cmdline::windows_command_line;
use crate::security::AppNames;
use crate::tasks::refuse_changeable;
use crate::{AppProgram, Host};

/// The desktop app beside the engine. A start gives it the engine's raised rights, so it is refused when an ordinary
/// program could change the program's file or a folder above it (Ruling SH-R13, `tasks::refuse_changeable`), and the
/// app gets only the variables that the tools get too (`security::child_environment`). It starts in the program's own
/// folder and at normal priority, though the engine's task runs the engine below normal: a window has to answer at
/// once. Def: the desktop app's engine part, task 4. Use: the same, task 5.
pub struct DesktopApp {
    program: PathBuf,
    arguments: Vec<String>,
    names: AppNames,
    host: Arc<dyn Host>,
}

impl DesktopApp {
    /// The app `program`, a full path, which is started with `arguments` and holds the mutex of `names` while it runs.
    /// `host` says what an ordinary program could change. Def: the desktop app's engine part, task 4.
    pub fn new(program: PathBuf, arguments: &[&str], names: AppNames, host: Arc<dyn Host>) -> DesktopApp {
        DesktopApp { program, arguments: arguments.iter().map(|argument| argument.to_string()).collect(), names, host }
    }
}

impl AppProgram for DesktopApp {
    fn runs(&self) -> bool {
        app_runs(&self.names.mutex)
    }

    fn start(&self) -> Result<(), String> {
        refuse_changeable(&self.program, &*self.host)
            .map_err(|reason| format!("{reason}, so the desktop app is not started"))?;
        create(&self.program, &self.arguments)
    }
}

/// Starts `program` with `arguments` and leaves it to itself: this process keeps no handle of it, and it gets none of
/// this process's, nor a console window. Err names the program.
fn create(program: &Path, arguments: &[String]) -> Result<(), String> {
    let mut line = wide(windows_command_line(&program.to_string_lossy(), arguments)?);
    let block = environment_block(&[])?;
    let (file, folder) = (wide(program), wide(program.parent().unwrap_or(program)));
    let flags = NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT;
    let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut created = PROCESS_INFORMATION::default();
    // SAFETY: `file`, `line` and `folder` are NUL-terminated and outlive the call, `line` writable since the call may
    // write to it; `block` is an environment block ended by two NULs, in UTF-16 as the flag says; `info` is a
    // STARTUPINFOW with its own size and no other field set; no handle is inherited; the call writes the new process's
    // handles to `created`.
    let made = unsafe {
        CreateProcessW(
            file.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            flags,
            block.as_ptr().cast(),
            folder.as_ptr(),
            &info,
            &mut created,
        )
    };
    if made == 0 {
        let error = io::Error::last_os_error();
        return Err(format!("Windows did not start {}: {error}", program.display()));
    }
    // SAFETY: a successful call opened both handles for this process, and nothing else owns them. They close here,
    // which does not touch the new process.
    drop(unsafe { (OwnedHandle::from_raw_handle(created.hProcess), OwnedHandle::from_raw_handle(created.hThread)) });
    Ok(())
}

/// The app is played by a copy of this test program that runs only `app_stand_in`, and the engine by one that runs
/// only `starter_stand_in`. Both know what to do by their names and their folder, since the app gets no variable.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};

    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS};

    use super::*;
    use crate::fakes::FakeHost;
    use crate::security::CHILD_ENV_NAMES;
    use crate::testutil::{ci_factor, within};
    use crate::win::instance::tests::names;
    use crate::win::job::tests::{ended_within, open_process, read_limits};
    use crate::win::tasks::tests::Trial;
    use crate::win::AppInstance;
    use crate::{write_atomic, Autostart, TaskKind, APP_PROGRAM, QUIET_APP, TEMP_SUFFIX};

    /// The arguments that make a copy run only `app_stand_in`.
    const AS_APP: [&str; 4] = ["--exact", "win::app::tests::app_stand_in", "--ignored", "--nocapture"];
    /// The arguments that make a copy run only `starter_stand_in`.
    const AS_STARTER: [&str; 4] = ["--exact", "win::app::tests::starter_stand_in", "--ignored", "--nocapture"];
    /// The app's stand-in runs as long as this file is beside it.
    const STAY: &str = "stay";
    /// It also ends after this time, which is longer than all waits of a test together. It has no `CI` variable, so
    /// this does not scale.
    const STAYS_AT_MOST: Duration = Duration::from_secs(600);
    /// How long a drop waits for the stand-ins to end.
    const ENDS_WITHIN: Duration = Duration::from_secs(10);
    /// How often a wait looks.
    const LOOK: Duration = Duration::from_millis(50);

    /// The longest wait for something that must happen.
    fn limit() -> Duration {
        Duration::from_secs(20) * ci_factor()
    }

    /// The app `program` under names of its own, on a machine where an ordinary program can change only `writable`.
    fn app(program: PathBuf, writable: Option<&Path>) -> DesktopApp {
        let host = FakeHost::new("2026-12-28", 0);
        if let Some(path) = writable {
            host.set_writable(path);
        }
        DesktopApp::new(program, &AS_APP, names(), Arc::new(host))
    }

    /// The two programs of one test in its folder. A drop ends the app's stand-ins and waits until both files can be
    /// removed, so that the folder can go after it.
    struct Stand(PathBuf);

    impl Stand {
        fn new(folder: &Path) -> Stand {
            let own = std::env::current_exe().unwrap();
            fs::write(folder.join(STAY), "").unwrap();
            let stand = Stand(folder.to_path_buf());
            for program in stand.programs() {
                fs::copy(&own, program).unwrap();
            }
            stand
        }

        /// The starter, which has the name of the engine's program, and the app.
        fn programs(&self) -> [PathBuf; 2] {
            [TaskKind::Engine.program(), APP_PROGRAM].map(|name| self.0.join(name))
        }

        /// Runs the starter to its end, below normal as the engine's task runs the engine, and with a variable that no
        /// child of the engine may get. It has started the app then. Gives what it wrote. The starter waits for
        /// nothing, so it ends by itself whatever happens here.
        fn run_starter(&self, output: Stdio) -> String {
            let [starter, _] = self.programs();
            let mut command = Command::new(starter);
            command
                .args(AS_STARTER)
                .env("LAZYMKV_TEST_PLANTED", "1")
                .stdout(output)
                .stderr(Stdio::null())
                .creation_flags(BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW);
            let ended = within(limit(), move || command.output()).expect("the starter could not be started");
            assert!(ended.status.success(), "the starter: {}", ended.status);
            let said = self.first("starter-");
            assert_eq!(value(&said, "start "), "Ok(())");
            said
        }

        /// The texts of the files whose names begin with `start`. Each stand-in writes files of its own.
        fn written(&self, start: &str) -> Vec<String> {
            let whole = |path: &PathBuf| {
                let name = path.file_name().unwrap().to_string_lossy();
                name.starts_with(start) && !name.ends_with(TEMP_SUFFIX)
            };
            let files = fs::read_dir(&self.0).unwrap().map(|entry| entry.unwrap().path()).filter(whole);
            files.map(|path| fs::read_to_string(path).unwrap()).collect()
        }

        /// The text of the first such file, once it is there.
        fn first(&self, start: &str) -> String {
            let until = Instant::now() + limit();
            loop {
                if let Some(text) = self.written(start).pop() {
                    return text;
                }
                assert!(Instant::now() < until, "no file {start} came within {:?}", limit());
                std::thread::sleep(LOOK);
            }
        }

        /// Lets every app of this folder end.
        fn let_go(&self) {
            let _ = fs::remove_file(self.0.join(STAY));
        }
    }

    /// It ignores every error, since it also runs while a failed assertion unwinds.
    impl Drop for Stand {
        fn drop(&mut self) {
            self.let_go();
            let until = Instant::now() + ENDS_WITHIN;
            for program in self.programs() {
                // Windows does not remove the file of a program that runs.
                while fs::remove_file(&program).is_err() && program.exists() && Instant::now() < until {
                    std::thread::sleep(LOOK);
                }
            }
        }
    }

    /// The rest of the line of `report` that begins with `name`.
    fn value<'a>(report: &'a str, name: &str) -> &'a str {
        report.lines().find_map(|line| line.strip_prefix(name)).unwrap_or_else(|| panic!("no {name} in {report}"))
    }

    /// The folder of this process when it is one of a `Stand`'s programs. None in the test program itself, which comes
    /// to the stand-ins too when somebody runs its ignored tests.
    fn own_stand() -> Option<PathBuf> {
        let program = std::env::current_exe().unwrap();
        let name = program.file_name().unwrap();
        let copy = name == APP_PROGRAM || name == TaskKind::Engine.program();
        copy.then(|| program.parent().unwrap().to_path_buf())
    }

    /// Writes `report` to a file of this process alone, after what each stand-in says of itself. The job is only for
    /// the text of a test that fails: a limit of 0x800 or 0x1000 lets a child out of it.
    fn report(folder: &Path, start: &str, report: &str) {
        let own = std::process::id();
        // SAFETY: the pseudo handle of this process is always valid and needs no closing.
        let priority = unsafe { GetPriorityClass(GetCurrentProcess()) };
        let job = match read_limits(null_mut()) {
            Ok(limits) => format!("with the limits {:#x}", limits.BasicLimitInformation.LimitFlags),
            Err(error) => format!("none: {error}"),
        };
        let text = format!("pid {own}\npriority {priority}\njob {job}\n{report}\n");
        write_atomic(&folder.join(format!("{start}{own}")), text.as_bytes()).unwrap();
    }

    /// Plays the app: says where it runs and with which variables, by name only, since a value can hold the account's
    /// name. It stays until it is let go, and then says so.
    #[test]
    #[ignore]
    fn app_stand_in() {
        let Some(folder) = own_stand() else {
            return;
        };
        let names = std::env::vars_os().map(|(name, _)| format!("\nvariable {}", name.to_string_lossy()));
        let cwd = std::env::current_dir().unwrap();
        report(&folder, "app-", &format!("cwd {}{}", cwd.display(), names.collect::<String>()));
        let until = Instant::now() + STAYS_AT_MOST;
        while folder.join(STAY).try_exists().unwrap_or(true) {
            if Instant::now() > until {
                return;
            }
            std::thread::sleep(LOOK);
        }
        report(&folder, "ended-", "let go");
    }

    /// Plays the engine: starts the app beside it, says what came of it, and ends.
    #[test]
    #[ignore]
    fn starter_stand_in() {
        let Some(folder) = own_stand() else {
            return;
        };
        let started = app(folder.join(APP_PROGRAM), None).start();
        report(&folder, "starter-", &format!("start {started:?}"));
    }

    #[test]
    fn the_app_starts_at_normal_priority_with_a_clean_environment() {
        let scratch = Scratch::new("app-start");
        let stand = Stand::new(&scratch.0);
        let starter = stand.run_starter(Stdio::null());
        let below = BELOW_NORMAL_PRIORITY_CLASS.to_string();
        assert_eq!(value(&starter, "priority "), below, "proves nothing, the starter was not below normal");
        let app = stand.first("app-");
        assert_eq!(value(&app, "priority "), NORMAL_PRIORITY_CLASS.to_string());
        let folder = fs::canonicalize(value(&app, "cwd ")).unwrap();
        assert_eq!(folder, fs::canonicalize(&scratch.0).unwrap());
        let names: Vec<&str> = app.lines().filter_map(|line| line.strip_prefix("variable ")).collect();
        let among = |names: &[&str], wanted: &str| names.iter().any(|name| name.eq_ignore_ascii_case(wanted));
        assert!(among(&names, "SystemRoot") && among(&names, "PATH"), "{names:?}");
        let foreign: Vec<&&str> = names.iter().filter(|name| !among(&CHILD_ENV_NAMES, name)).collect();
        assert!(foreign.is_empty(), "{foreign:?}");
    }

    #[test]
    fn the_app_outlives_the_program_that_started_it() {
        let scratch = Scratch::new("app-outlives");
        let stand = Stand::new(&scratch.0);
        stand.run_starter(Stdio::null());
        // The starter has ended. The app writes its second file only when it is let go, so it still runs then.
        stand.first("app-");
        stand.let_go();
        stand.first("ended-");
    }

    /// The starter's output is read to its end, which comes only once no program holds the pipe any more. An app that
    /// had taken it over would hold it as long as it runs.
    #[test]
    fn the_app_takes_over_no_handle_of_the_program_that_started_it() {
        let scratch = Scratch::new("app-handles");
        let stand = Stand::new(&scratch.0);
        stand.run_starter(Stdio::piped());
        stand.first("app-");
        assert!(stand.written("ended-").is_empty(), "the app had ended, so this shows nothing");
    }

    #[test]
    fn a_program_that_others_can_change_is_not_started() {
        let scratch = Scratch::new("app-refused");
        let stand = Stand::new(&scratch.0);
        let [_, program] = stand.programs();
        let error = app(program.clone(), Some(&scratch.0)).start().unwrap_err();
        let folder = scratch.0.display();
        assert_eq!(error, format!("an ordinary program could change {folder}, so the desktop app is not started"));
        // The same program where nobody can change it: the one that runs now is the only one that ever did.
        assert_eq!(app(program, None).start(), Ok(()));
        stand.first("app-");
        assert_eq!(stand.written("app-").len(), 1);
    }

    #[test]
    fn a_program_that_is_not_there_is_an_error_with_its_name() {
        let scratch = Scratch::new("app-absent");
        let error = app(scratch.0.join("absent.exe"), None).start().unwrap_err();
        assert!(error.contains("absent.exe") && error.contains("os error 2"), "{error}");
    }

    #[test]
    fn a_running_app_is_seen_by_its_mutex() {
        let names = names();
        let host = Arc::new(FakeHost::new("2026-12-28", 0));
        let app = DesktopApp::new(PathBuf::from(r"C:\bin\lazymkv.exe"), &QUIET_APP, names.clone(), host);
        assert!(!app.runs());
        let instance = AppInstance::take(&names, Box::new(|| {})).expect("the names are free");
        assert!(app.runs());
        within(limit(), move || drop(instance));
        assert!(!app.runs());
    }

    /// The engine's task ignores a start while Task Scheduler sees an instance of it. If the app counted as a part of
    /// that, "Start lazymkv" would do nothing after a crash of the engine, as long as the app runs.
    #[test]
    fn a_task_can_start_again_while_the_app_its_program_started_still_runs() {
        let trial = Trial::protected();
        let stand = Stand::new(&trial.tasks.programs);
        trial.make_engine(AS_STARTER.join(" "));
        assert_eq!(trial.tasks.run(TaskKind::Engine), Ok(()));
        let until = Instant::now() + limit();
        while stand.written("starter-").is_empty() {
            assert!(Instant::now() < until, "the task did not start its program: {}", trial.state("engine"));
            std::thread::sleep(LOOK);
        }
        let first = stand.first("starter-");
        assert_eq!(value(&first, "start "), "Ok(())");
        let app = stand.first("app-");
        let process = open_process(value(&app, "pid ").parse().unwrap());

        // Task Scheduler sees the end of the program a moment late and ignores a start until then. So it is asked more
        // than once.
        let until = Instant::now() + limit();
        let mut asked = Ok(());
        while stand.written("starter-").len() < 2 && Instant::now() < until {
            asked = trial.tasks.run(TaskKind::Engine);
            std::thread::sleep(Duration::from_secs(2));
        }
        assert!(
            stand.written("starter-").len() >= 2,
            "the task did not start again ({asked:?}): {}\nits program: {first}\nthe app: {app}",
            trial.state("engine")
        );
        assert!(!ended_within(&process, Duration::ZERO), "the first app had ended, so this shows nothing");
    }
}
