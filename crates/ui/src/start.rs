//! What `lazymkv.exe` does before it is an app (its design, parts 7.1 and 7.3): it reads its arguments and its own
//! rights, and then runs the app, hands over to one with raised rights, makes the tasks, or says why it cannot.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use lazymkv_app_model::start::{Decision, Said, TaskWish, decide, hand_over, parse_args};
use lazymkv_app_model::words;
use lazymkv_platform::win::{self, Raise, SchTasks, WinHost};
use lazymkv_platform::{Autostart as _, TaskKind};

use crate::{app, build};

/// Runs the program with these arguments, the program's own name left out, and gives its exit code: 2 for an argument
/// that it does not know, 1 for everything else that it cannot do, else 0. `win::prepare_process` ran before.
///
/// The boxes come up on this thread, since GPUI does not run on it yet.
pub fn start(arguments: impl IntoIterator<Item = String>) -> ExitCode {
    let arguments: Vec<String> = arguments.into_iter().collect();
    let said = Said::of(&arguments);
    let (probe, arguments) = build::take_probe(arguments, data_folder().as_deref());
    let args = match parse_args(arguments) {
        Ok(args) => args,
        Err(refusal) => {
            tell(said, &refusal);
            return ExitCode::from(2);
        }
    };
    let token = match win::own_token() {
        Ok(token) => token,
        Err(error) => return cannot_start(said, &error.to_string()),
    };
    match decide(&args, &token) {
        Decision::RunApp { quiet } => match win::real_user_sid() {
            Ok(user_sid) => app::run(quiet, &user_sid, probe),
            Err(error) => cannot_start(said, &error.to_string()),
        },
        Decision::HandOver => ask_for_rights(said),
        Decision::NeedsRights => refuse(said, words::NEEDS_RIGHTS),
        Decision::NotAdministrator => refuse(said, words::NOT_ADMINISTRATOR),
        Decision::Tasks(wish) => change_tasks(wish, said),
    }
}

/// Says why the program ends, and gives the exit code for it.
pub(crate) fn refuse(said: Said, sentence: &str) -> ExitCode {
    tell(said, sentence);
    ExitCode::FAILURE
}

/// `refuse`, for a reason that is only a technical detail.
fn cannot_start(said: Said, detail: &str) -> ExitCode {
    refuse(said, &words::with_detail(words::CANNOT_START, detail))
}

/// Shows `text` in a box, or writes it in UTF-8 with one line end after it.
fn tell(said: Said, text: &str) {
    match said {
        Said::Box => win::tell(words::NAME, text),
        Said::Written => {
            // A program with a window may have been given no standard output. The exit code speaks for itself then.
            let _ = io::stdout().write_all(format!("{text}\n").as_bytes());
        }
    }
}

/// Hands over to an app with raised rights (`hand_over`). A "No" to Windows' question is an answer, not an error.
fn ask_for_rights(said: Said) -> ExitCode {
    // The user's double-click gave this process the right to the front, and the app that the task starts has none.
    win::pass_front_on();
    let names = build::names();
    let run_task = || scheduler().is_ok_and(|tasks| tasks.run(TaskKind::App).is_ok());
    let raise = || match scheduler() {
        // With the same arguments as the task's.
        Ok(tasks) => win::raise_self(&tasks.app_arguments),
        Err(error) => Raise::Failed(error),
    };
    match hand_over(|wait| win::signal_app(&names, wait), run_task, raise) {
        None | Some(Raise::Started | Raise::Declined) => ExitCode::SUCCESS,
        Some(Raise::Failed(error)) => refuse(said, &words::with_detail(words::NEEDS_RIGHTS, &error.to_string())),
    }
}

/// Makes the tasks or removes them, for the installer, which reads the exit code and what was written.
fn change_tasks(wish: TaskWish, said: Said) -> ExitCode {
    let done = scheduler().map_err(|error| error.to_string()).and_then(|tasks| match wish {
        TaskWish::Install => tasks.install(),
        TaskWish::Remove => tasks.remove(),
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(detail) => refuse(said, &words::with_detail(wish.not_done(), &detail)),
    }
}

/// The folder for what the app keeps, whether it is there or not. None when its place is not known.
pub(crate) fn data_folder() -> Option<PathBuf> {
    build::data_folder(&std::env::current_exe().ok()?)
}

/// This program's tasks in Task Scheduler, for the programs in its own folder.
pub(crate) fn scheduler() -> io::Result<SchTasks> {
    let program = std::env::current_exe()?;
    Ok(SchTasks {
        set: build::tasks(),
        programs: program.parent().map(Path::to_path_buf).unwrap_or_default(),
        app_arguments: build::app_arguments(data_folder().as_deref()),
        host: Arc::new(WinHost::new()),
    })
}
