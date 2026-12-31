//! The names the release goes by. A trial program has its own in their place (`demo.rs`), and this file is not built
//! into it, so that it can never touch what belongs to the release.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui_kit::{App, WeakEntity};
use lazymkv_app_model::link::LinkEvent;
use lazymkv_app_model::pipe::{Pipe, PipeEvent};
use lazymkv_app_model::session::{Command, Event, Session};
use lazymkv_app_model::status::Status;
use lazymkv_app_model::times::Clock;
use lazymkv_platform::security::AppNames;
use lazymkv_platform::win::{self, PipeConnector};
use lazymkv_platform::{PIPE_NAME, TaskSet, TrayView};

use crate::MainPage;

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

/// The connection to the engine: what `Session` decides, over the engine's pipe.
pub struct Connection {
    session: Session,
    pipe: Pipe,
}

impl Connection {
    /// One that looks for nothing before its first event. `tell` is as [`Pipe::new`] takes it.
    pub fn new(tell: impl Fn(PipeEvent) + Send + Clone + 'static) -> Connection {
        Connection { session: Session::new(), pipe: Pipe::new(Box::new(PipeConnector::new(PIPE_NAME)), tell) }
    }

    /// What there is to do after `event`. What is for the pipe is done already, which never waits.
    pub fn on(&mut self, event: Event) -> Vec<Command> {
        let commands = self.session.on(event, unix_now());
        commands.into_iter().filter_map(|command| command.at_pipe(&self.pipe)).collect()
    }

    /// The status page as it is now.
    pub fn status(&self) -> Status {
        self.session.status(&WindowsClock, unix_now())
    }

    /// The icon beside the clock as it is now.
    pub fn tray(&self) -> TrayView {
        self.session.tray(&WindowsClock, unix_now())
    }

    /// The key of what the page has of `job` now, for [`MainPage::lead_to`]; None when it has nothing of it.
    pub fn key_of(&self, job: &str) -> Option<String> {
        self.session.key_of(job, unix_now())
    }

    /// Has `page` show the status page and the page about a disc as they are now.
    pub fn show(&self, page: &WeakEntity<MainPage>, cx: &mut App) {
        let (status, review) = (self.status(), self.session.review(&WindowsClock));
        // An error means that the window was closed in this moment, which the channel tells of next.
        let _ = page.update(cx, |page, cx| {
            page.show_status(status, cx);
            page.show_review(review, cx);
        });
    }
}

/// Why the last start of the engine was refused: it writes that into a file, unless it is the data folder that it
/// refuses, which the app then sees for itself.
pub fn read_refusal() -> LinkEvent {
    LinkEvent::Refusal(win::why_no_engine(unix_now()))
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Times as Windows writes them for the user.
struct WindowsClock;

impl Clock for WindowsClock {
    fn time(&self, unix: u64) -> String {
        win::clock_time(unix)
    }

    fn date(&self, unix: u64) -> String {
        win::short_date(unix)
    }

    fn day(&self, unix: u64) -> String {
        win::short_date(unix)
    }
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
    use lazymkv_platform::TrayIcon;

    use super::*;

    #[test]
    fn the_app_has_a_folder_of_its_own_beside_the_engines() {
        let engines = win::program_data().expect("Windows names its ProgramData");
        let own = data_folder(Path::new("lazymkv.exe")).expect("the app's folder is beside it");
        assert_ne!(own, engines);
        assert_eq!((own.parent(), own.file_name()), (engines.parent(), Some(OsStr::new("lazymkv-app"))));
    }

    #[test]
    fn the_app_first_says_that_it_looks_for_the_engine() {
        let connection = Connection::new(|_| ());
        let said = format!("{}: {}", words::NAME, words::LINE_LOOKING);
        assert_eq!(connection.tray(), TrayView { icon: TrayIcon::Ready, tooltip: said, lines: Vec::new() });
        let first = connection.status();
        assert_eq!((first.sign.title.as_str(), first.sign.line.as_str()), (words::NAME, words::LINE_LOOKING));
        assert!(!first.sign.lit && first.cards.is_empty());
    }

    #[test]
    fn the_release_does_not_know_the_trials_probe() {
        let asked = ["--elevated", "--probe", "a file"].map(String::from).to_vec();
        let (_, left) = take_probe(asked, Some(Path::new("a folder")));
        assert_eq!(parse_args(left), Err(words::unknown_argument("--probe")));
    }
}
