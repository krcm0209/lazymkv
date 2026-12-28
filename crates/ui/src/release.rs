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

/// The app's own small folder, beside the engine's (Ruling SH-E32): the engine makes and renames files in its folder
/// all the time, and one that cannot be read in that moment would refuse the whole folder to the app. Windows' registry
/// names the place, so the program's does not matter.
pub fn data_folder(_program: &Path) -> Option<PathBuf> {
    win::program_data().map(|engines| engines.with_file_name("lazymkv-app"))
}

/// What the task starts the app with, as the text of a command line.
pub fn app_arguments(_data: Option<&Path>) -> String {
    "--elevated".into()
}

/// The release has no `--probe`: every argument stays, and `parse_args` refuses that one like any it does not know.
pub fn take_probe(arguments: Vec<String>, _data: Option<&Path>) -> (Probe, Vec<String>) {
    (Probe, arguments)
}

/// In the trial program a file that gets a line for each thing that happened; here nothing is written.
#[derive(Clone, Debug, Default)]
pub struct Probe;

impl Probe {
    /// Does nothing.
    pub fn line(&self, _happened: &str) {}
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use lazymkv_app_model::start::parse_args;
    use lazymkv_app_model::words;

    use super::*;

    #[test]
    fn the_app_has_a_folder_of_its_own_beside_the_engines() {
        let engines = win::program_data().expect("Windows names its ProgramData");
        let own = data_folder(Path::new("lazymkv.exe")).expect("the app's folder is beside it");
        assert_ne!(own, engines);
        assert_eq!((own.parent(), own.file_name()), (engines.parent(), Some(OsStr::new("lazymkv-app"))));
    }

    #[test]
    fn the_release_does_not_know_the_trials_probe() {
        let asked = ["--elevated", "--probe", "a file"].map(String::from).to_vec();
        let (_, left) = take_probe(asked, Some(Path::new("a folder")));
        assert_eq!(parse_args(left), Err(words::unknown_argument("--probe")));
    }
}
