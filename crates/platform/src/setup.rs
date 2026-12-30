//! What `lazymkvctl setup` asks of the PC (the installer's design, part 5.6). The decisions are lazymkv-ctl's, plain
//! Rust over `SetupPc`, so that every system tests them.

use std::path::{Path, PathBuf};

/// What Windows says of the account with a SID (security identifier; TS-R15). Def: the installer's tasks, task 5.
/// Use: `SetupPc::account`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountName {
    /// Its name.
    Named(String),
    /// There is no such account.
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

/// The PC, as `lazymkvctl setup` sees it. `win::ThisPc` is the real one, `fakes::FakePc` the stand-in.
/// Def: the installer's tasks, task 5. Use: lazymkv-ctl.
pub trait SetupPc {
    /// Whether this program has administrator rights; false when that is not known.
    fn raised(&self) -> bool;
    fn windows(&self) -> WindowsKind;
    /// The account that this program runs as.
    fn own_sid(&self) -> Result<String, String>;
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
    /// Whether a program of the user without administrator rights could change `path`. False when nothing is there,
    /// unlike `Host::user_writable`.
    fn ordinary_may_change(&self, path: &Path) -> bool;
    /// Whether the engine would refuse this folder, as `protect_data_folder` words it. Changes nothing; Ok when there
    /// is none.
    fn look_at_folder(&self, path: &Path) -> Result<(), String>;
}
