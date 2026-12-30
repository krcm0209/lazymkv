//! How the app starts: what its arguments ask for, and what the process's token allows (design parts 7.1, 7.3).

use std::time::Duration;

use lazymkv_platform::security::{ElevationType, TokenFacts};

use crate::words;

/// How long a start waits for the app that the task starts. Task Scheduler says only that it took the request.
const TASK_STARTS: Duration = Duration::from_secs(15);

/// What the arguments ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--elevated`: this process was started again to get raised rights.
    pub elevated: bool,
    /// `--quiet`: start without opening the window. With a tasks argument it says where a refusal goes ([`Said`]).
    pub quiet: bool,
    /// `--install-tasks` or `--remove-tasks`.
    pub tasks: Option<TaskWish>,
}

/// What to do with the tasks that start lazymkv with Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskWish {
    /// Make the tasks.
    Install,
    /// Remove them.
    Remove,
}

impl TaskWish {
    /// The sentence for a wish that was not carried out; a detail follows it.
    pub fn not_done(self) -> &'static str {
        match self {
            TaskWish::Install => words::TASKS_NOT_MADE,
            TaskWish::Remove => words::TASKS_NOT_REMOVED,
        }
    }
}

/// Where a start says why it does not go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// In a box, which waits for a click.
    Box,
    /// On standard output.
    Written,
}

impl Said {
    /// For these arguments after the program's name. With `--quiet` a start that is to make or remove the tasks shows
    /// no box, since the installer waits for its end (TS-R9). That holds for every refusal, so it is told from the
    /// arguments as they came: one that `parse_args` refuses may be among them.
    pub fn of(args: &[String]) -> Said {
        let given = |name: &str| args.iter().any(|arg| arg == name);
        let for_tasks = given("--install-tasks") || given("--remove-tasks");
        if for_tasks && given("--quiet") { Said::Written } else { Said::Box }
    }
}

/// The arguments after the program's name. An unknown one, and a second tasks argument, give the sentence that
/// refuses it.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut found = Args::default();
    for arg in args {
        match arg.as_str() {
            "--elevated" => found.elevated = true,
            "--quiet" => found.quiet = true,
            "--install-tasks" if found.tasks.is_none() => found.tasks = Some(TaskWish::Install),
            "--remove-tasks" if found.tasks.is_none() => found.tasks = Some(TaskWish::Remove),
            _ => return Err(words::unknown_argument(&arg)),
        }
    }
    Ok(found)
}

/// What the app does when it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Run the app in this process, which has raised rights.
    RunApp { quiet: bool },
    /// Start the app again with raised rights.
    HandOver,
    /// Say that the rights are missing, and end.
    NeedsRights,
    /// Say that the account is not an administrator, and end.
    NotAdministrator,
    /// Make or remove the tasks.
    Tasks(TaskWish),
}

/// The decision for these arguments under this token. Only an app started with no `--elevated` and no tasks argument
/// hands over, so a start that brings no rights cannot repeat.
pub fn decide(args: &Args, token: &TokenFacts) -> Decision {
    if token.elevated {
        return match args.tasks {
            Some(wish) => Decision::Tasks(wish),
            None => Decision::RunApp { quiet: args.quiet },
        };
    }
    match token.elevation_type {
        ElevationType::Default => Decision::NotAdministrator,
        _ if args.elevated || args.tasks.is_some() => Decision::NeedsRights,
        _ => Decision::HandOver,
    }
}

/// Hands this start over to an app with raised rights: to the one that runs, else to one that the task starts, else to
/// one that Windows asks the user about, which is what `raise` does. `signal` asks an app to show its window, looks for
/// it for as long as it is told, and gives whether there was one. `run_task` gives whether Task Scheduler took the
/// request. None when an app showed its window, else what `raise` gave.
pub fn hand_over<T>(
    mut signal: impl FnMut(Duration) -> bool,
    run_task: impl FnOnce() -> bool,
    raise: impl FnOnce() -> T,
) -> Option<T> {
    if signal(Duration::ZERO) || (run_task() && signal(TASK_STARTS)) { None } else { Some(raise()) }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use lazymkv_platform::security::{ElevationType, TokenFacts};
    use lazymkv_platform::QUIET_APP;

    use super::*;
    use crate::words;

    fn token(elevated: bool, kind: ElevationType) -> TokenFacts {
        let linked = kind != ElevationType::Default;
        TokenFacts {
            user_sid: "S-1-5-21-1-2-3-1001".to_string(),
            elevated,
            elevation_type: kind,
            integrity_sid: if elevated { "S-1-16-12288" } else { "S-1-16-8192" }.to_string(),
            linked,
        }
    }

    fn args(list: &[&str]) -> Args {
        parse_args(list.iter().map(|arg| arg.to_string())).unwrap()
    }

    #[test]
    fn the_token_decides_and_the_argument_stops_a_loop() {
        let plain = parse_args([]).unwrap();
        let raised = parse_args(["--elevated".into()]).unwrap();
        let quiet = parse_args(["--elevated".into(), "--quiet".into()]).unwrap();
        use ElevationType::*;
        assert_eq!(decide(&plain, &token(false, Limited)), Decision::HandOver);
        assert_eq!(decide(&plain, &token(false, Default)), Decision::NotAdministrator);
        assert_eq!(decide(&plain, &token(true, Default)), Decision::RunApp { quiet: false }); // UAC switched off
        assert_eq!(decide(&quiet, &token(true, Full)), Decision::RunApp { quiet: true });
        // Asked for rights and still without them: say so, never ask again.
        assert_eq!(decide(&raised, &token(false, Limited)), Decision::NeedsRights);
    }

    /// TS-R9. An argument that is refused changes nothing about it.
    #[test]
    fn only_a_quiet_start_for_the_tasks_is_answered_in_writing() {
        let said = |list: &[&str]| Said::of(&list.iter().map(|word| word.to_string()).collect::<Vec<_>>());
        for list in [&["--install-tasks", "--quiet"][..], &["--quiet", "--remove-tasks"],
            &["--remove-tasks", "--quiet", "--nonsense"]] {
            assert_eq!(said(list), Said::Written, "{list:?}");
        }
        for list in [&[][..], &["--install-tasks"], &["--remove-tasks", "--nonsense"], &["--quiet"],
            &["--quiet", "--nonsense"], &QUIET_APP] {
            assert_eq!(said(list), Said::Box, "{list:?}");
        }
    }

    #[test]
    fn the_engines_start_is_a_quiet_one_with_raised_rights() {
        assert_eq!(args(&QUIET_APP), Args { elevated: true, quiet: true, tasks: None });
    }

    #[test]
    fn a_tasks_wish_needs_rights_and_never_asks_for_them() {
        use ElevationType::*;
        for (name, wish) in [("--install-tasks", TaskWish::Install), ("--remove-tasks", TaskWish::Remove)] {
            let asked = args(&[name]);
            assert_eq!(asked.tasks, Some(wish));
            assert_eq!(decide(&asked, &token(true, Full)), Decision::Tasks(wish));
            assert_eq!(decide(&asked, &token(true, Default)), Decision::Tasks(wish));
            assert_eq!(decide(&asked, &token(false, Limited)), Decision::NeedsRights);
            assert_eq!(decide(&asked, &token(false, Default)), Decision::NotAdministrator);
        }
    }

    /// What `hand_over` does when the first and the second signal and the task end like this, in its order.
    fn handed_over(signals: [bool; 2], task: bool) -> (Option<&'static str>, Vec<String>) {
        let done = RefCell::new(Vec::new());
        let mut answers = signals.into_iter();
        let signal = |wait: Duration| {
            done.borrow_mut().push(format!("signal within {} s", wait.as_secs()));
            answers.next().expect("two signals at most")
        };
        let run_task = || {
            done.borrow_mut().push("task".into());
            task
        };
        let raise = || {
            done.borrow_mut().push("question".into());
            "the answer"
        };
        (hand_over(signal, run_task, raise), done.into_inner())
    }

    #[test]
    fn a_start_without_rights_asks_only_when_nothing_else_helps() {
        let all = ["signal within 0 s", "task", "signal within 15 s", "question"].map(String::from);
        // An app runs already.
        assert_eq!(handed_over([true, false], true), (None, all[..1].to_vec()));
        // The task starts one.
        assert_eq!(handed_over([false, true], true), (None, all[..3].to_vec()));
        // Task Scheduler took the request, and no app came.
        assert_eq!(handed_over([false, false], true), (Some("the answer"), all.to_vec()));
        // There is no task: nothing to wait for.
        let without = [&all[..2], &all[3..]].concat();
        assert_eq!(handed_over([false, false], false), (Some("the answer"), without));
    }

    #[test]
    fn an_unknown_argument_is_refused() {
        assert_eq!(parse_args(["--data".into()]).unwrap_err(), words::unknown_argument("--data"));
        assert_eq!(words::unknown_argument("--data"), "lazymkv does not know \"--data\".");
    }

    #[test]
    fn a_second_tasks_argument_is_refused() {
        let found = parse_args(["--install-tasks".into(), "--remove-tasks".into()]);
        assert_eq!(found.unwrap_err(), words::unknown_argument("--remove-tasks"));
    }

    #[test]
    fn a_wish_that_was_not_carried_out_has_a_sentence_of_its_own() {
        assert_ne!(TaskWish::Install.not_done(), TaskWish::Remove.not_done());
    }
}
