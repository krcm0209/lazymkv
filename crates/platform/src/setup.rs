//! What `lazymkvctl setup` asks of the PC (the installer's design, part 5.6). The decisions are lazymkv-ctl's, plain
//! Rust over `SetupPc`, so that every system tests them.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{TaskKind, APP_PROGRAM};

/// What Windows says of the account with a SID (security identifier; TS-R15). Def: the installer's tasks, task 5.
/// Use: `SetupPc::account`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountName {
    /// Its name.
    Named(String),
    /// Windows says that there is no such account. Now and then it says the same of an account of a domain that can't
    /// be reached.
    Gone,
    /// Windows can't tell, as with a domain that is away.
    Unknown,
}

/// One of lazymkv's tasks, the earlier one too. Def: the installer's tasks, task 5. Use: `SetupPc::tasks`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskThere {
    /// Its full name.
    pub name: String,
    /// The SID of the account that it runs as, or the name that the task has for it when Windows can't tell whose it
    /// is. None when it names no account, or one that is no longer there.
    pub user_sid: Option<String>,
    /// Whether it is the earlier task and starts the engine with a data folder of its own.
    pub other_data_folder: bool,
}

/// Which Windows it is, each part None where Windows did not say. Def: the installer's tasks, task 5.
/// Use: `SetupPc::windows`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowsKind {
    /// The build number, such as 26100.
    pub build: Option<u32>,
    /// The processor in Windows' own word, `AMD64` for x64.
    pub processor: Option<String>,
}

/// Which of lazymkv's programs run, in any session of Windows (TS-R19). Def: the installer's tasks, task 6.
/// Use: `SetupPc::running`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Running {
    /// The engine, or the watcher that starts it again, which is the same program.
    pub engine: bool,
    /// The desktop app.
    pub app: bool,
}

/// A folder that is held open for a deletion in it. Until this value drops, its path leads to that one folder: nobody
/// can rename or delete it, or put a link in its place (TS-E14). Def: the installer's tasks, the final review.
/// Use: `SetupPc::hold_folder`.
#[derive(Debug)]
pub struct HeldFolder {
    // Closed in this order.
    /// On Windows a file that is in the folder for as long as it is held.
    pub(crate) _inside: Option<File>,
    pub(crate) _folder: File,
}

/// What of lazymkv runs, by the file names of all programs that run, among them this program's, `own`. Err for a list
/// without that one, since the list is empty when Windows did not give it.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn running_among(names: &[String], own: &str) -> Result<Running, String> {
    let runs = |program: &str| names.iter().any(|name| name.eq_ignore_ascii_case(program));
    if !runs(own) {
        return Err(format!("its list does not have {own}, which runs"));
    }
    Ok(Running { engine: runs(TaskKind::Engine.program()), app: runs(APP_PROGRAM) })
}

/// The PC, as `lazymkvctl setup` sees it. `win::ThisPc` is the real one, `fakes::FakePc` the stand-in.
/// Def: the installer's tasks, task 5. Use: lazymkv-ctl.
pub trait SetupPc {
    /// Whether this program has administrator rights; false when that is not known.
    fn raised(&self) -> bool;
    fn windows(&self) -> WindowsKind;
    /// The account that this program runs as.
    fn own_sid(&self) -> Result<String, String>;
    /// The user of this program: its own account, or with Administrator protection the one behind it.
    fn user_sid(&self) -> Result<String, String>;
    /// The account that is signed in in this program's session of Windows. None when there is none, as over SSH, and
    /// when Windows does not say (TS-R14).
    fn signed_in_sid(&self) -> Option<String>;
    fn account(&self, sid: &str) -> AccountName;
    /// lazymkv's tasks that are there. Err when one of them can't be read whole.
    fn tasks(&self) -> Result<Vec<TaskThere>, String>;
    /// Where Setup puts lazymkv, such as `C:\Program Files\lazymkv`. None when Windows does not name the place.
    fn program_folder(&self) -> Option<PathBuf>;
    /// The engine's usual data folder. None when Windows does not name the place.
    fn data_folder(&self) -> Option<PathBuf>;
    /// The desktop app's folder, beside the engine's. None when Windows does not name the place.
    fn app_folder(&self) -> Option<PathBuf>;
    /// lazymkv's folder in the user's own local application data, `%LOCALAPPDATA%\lazymkv`. A variable of this program,
    /// or of the user under Administrator protection, names it, so it is only looked at and named, and nothing is
    /// deleted there. None when it does not.
    fn user_folder(&self) -> Option<PathBuf>;
    /// The program that runs.
    fn own_program(&self) -> Result<PathBuf, String>;
    /// Whether a program of the user without administrator rights could change `path`. False when nothing is there,
    /// unlike `Host::user_writable`.
    fn ordinary_may_change(&self, path: &Path) -> bool;
    /// Whether the engine would refuse this folder, as `protect_data_folder` words it. Changes nothing; Ok when there
    /// is none.
    fn look_at_folder(&self, path: &Path) -> Result<(), String>;
    /// `look_at_folder` for the desktop app's folder.
    fn look_at_app_folder(&self, path: &Path) -> Result<(), String>;
    /// Holds the engine's data folder `path`, so that what is deleted in it by its path is in this folder and no other.
    /// None when nothing is there. Err says why nothing may be deleted there: `look_at_folder` would refuse the folder,
    /// something in it goes meanwhile, a program of the user without administrator rights could change it, or Windows
    /// does not let it be held. Windows does not delete the folder itself while it is held.
    fn hold_folder(&self, path: &Path) -> Result<Option<HeldFolder>, String>;
    /// `hold_folder` for the desktop app's folder.
    fn hold_app_folder(&self, path: &Path) -> Result<Option<HeldFolder>, String>;
    /// Which programs of lazymkv run now.
    fn running(&self) -> Result<Running, String>;
    /// Tells the desktop app to end. False when no app listens for that.
    fn close_app(&self) -> Result<bool, String>;
    /// Starts the engine's task. Ok says that Windows took the request, not that the engine runs.
    fn start_engine(&self) -> Result<(), String>;
    /// Runs `program` with the ordinary rights of the user at the desktop: its exit code, or None when it did not end
    /// within `most` and was ended. Err when it did not start or its end is not known.
    fn as_user(&self, program: &Path, args: &[&str], most: Duration) -> Result<Option<i32>, String>;
    /// Deletes every password that lazymkv stored in the store of the account that this program runs as. With
    /// Administrator protection that is not the user's store.
    fn forget_passwords(&self) -> Result<(), String>;
    /// Calls `then`, on a thread of its own, once the program with the number `pid` has ended. False when there is no
    /// such program, and Err when it can't be watched; `then` is not called for either.
    fn when_ended(&self, pid: u32, then: Box<dyn FnOnce() + Send>) -> Result<bool, String>;
    /// The time since a fixed moment, on a clock that nobody sets.
    fn now(&self) -> Duration;
    /// The time in Unix seconds, as the engine notes it.
    fn unix(&self) -> u64;
    /// Waits for `time`.
    fn pause(&self, time: Duration);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_is_told_by_the_names_of_the_programs() {
        let among = |names: &[&str]| {
            running_among(&names.iter().map(|name| name.to_string()).collect::<Vec<_>>(), "lazymkvctl.exe")
        };
        assert_eq!(among(&["System", "LAZYMKVCTL.EXE"]), Ok(Running::default()));
        assert_eq!(among(&["lazymkvctl.exe", "Lazymkv-Engine.exe"]), Ok(Running { engine: true, app: false }));
        assert_eq!(among(&["lazymkv.exe", "lazymkvctl.exe"]), Ok(Running { engine: false, app: true }));
        assert_eq!(among(&["lazymkvctl.exe", "lazymkv-ocr.exe", "lazymkv"]), Ok(Running::default()), "other programs");
        // An empty list is how the look at the programs fails.
        for names in [&[][..], &["lazymkv-engine.exe"]] {
            assert_eq!(among(names), Err("its list does not have lazymkvctl.exe, which runs".to_string()));
        }
    }
}
