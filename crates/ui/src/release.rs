//! The names the release goes by. A trial program has its own in their place (`demo.rs`), and this file is not built
//! into it, so that it can never touch what belongs to the release.

use std::path::{Path, PathBuf};

use lazymkv_platform::TaskSet;
use lazymkv_platform::security::AppNames;
use lazymkv_platform::win;

/// The names that let one app run at a time.
pub fn names() -> AppNames {
    AppNames::release()
}

/// The two tasks in Task Scheduler.
pub fn tasks() -> TaskSet {
    TaskSet::release()
}

/// The data folder, which the engine has as well. Windows' registry names it, so the program's place does not matter.
pub fn data_folder(_program: &Path) -> Option<PathBuf> {
    win::program_data()
}

/// What the task starts the app with, as the text of a command line.
pub fn app_arguments(_data: Option<&Path>) -> String {
    "--elevated".into()
}

/// The release has no `--probe`: every argument stays.
pub fn take_probe(arguments: Vec<String>) -> (Probe, Vec<String>) {
    (Probe, arguments)
}

/// In the trial program a file that gets a line for each thing that happened; here nothing is written.
#[derive(Clone, Debug, Default)]
pub struct Probe;

impl Probe {
    /// Does nothing.
    pub fn line(&self, _happened: &str) {}
}
