//! How the app starts: what its arguments ask for, and what the process's token allows (design parts 7.1, 7.3).

use lazymkv_platform::security::{ElevationType, TokenFacts};

use crate::words;

/// What the arguments ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// `--elevated`: this process was started again to get raised rights.
    pub elevated: bool,
    /// `--quiet`: start without opening the window.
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

#[cfg(test)]
mod tests {
    use lazymkv_platform::security::{ElevationType, TokenFacts};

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
}
