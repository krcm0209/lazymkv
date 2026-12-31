//! What the app does on threads of its own: Windows' boxes, Task Scheduler, the reason of a refused start, the sheet
//! with the questions, and the programs that the page about a disc starts. GPUI's thread waits for none of them. What
//! comes of one goes through the app's channel, and an answer that somebody waits for comes in every case.

use std::path::Path;
use std::thread;

use async_channel::Sender;
use lazymkv_app_model::link::{LinkCommand, LinkEvent};
use lazymkv_app_model::review::Did;
use lazymkv_app_model::session::{self, answer_without_work};
use lazymkv_app_model::status::Press;
use lazymkv_app_model::{shell, words};
use lazymkv_platform::win;
use lazymkv_platform::{Autostart as _, RunError, TaskKind, UserStartError};

use crate::app::{Happened, put};
use crate::build;
use crate::start::scheduler;

/// What the app is told once something is over. It is sent when this value is dropped, so it comes in every case, also
/// when the thread could not be started or its box failed.
struct Answer {
    /// Always there; it is taken out only to be sent.
    happened: Option<Happened>,
    sender: Sender<Happened>,
}

impl Answer {
    /// Sends `unless`, unless something else is given first.
    fn unless(unless: Happened, sender: &Sender<Happened>) -> Answer {
        Answer { happened: Some(unless), sender: sender.clone() }
    }

    fn give(mut self, happened: Happened) {
        self.happened = Some(happened);
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        if let Some(happened) = self.happened.take() {
            put(&self.sender, happened);
        }
    }
}

/// Does `work` on a thread of its own. Without a thread nothing is done, and `work` is dropped with the answer in it.
fn begin(name: &str, work: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new().name(name.into()).spawn(work);
}

/// Shows `text` in a box of Windows', which would call back into GPUI on GPUI's thread.
pub(crate) fn say(text: String) {
    begin("lazymkv-box", move || win::tell(words::NAME, &text));
}

/// The same for the shell, which is told once the box is gone.
pub(crate) fn say_for_shell(text: &'static str, sender: &Sender<Happened>) {
    let answer = Answer::unless(Happened::Shell(shell::Event::Told), sender);
    begin("lazymkv-box", move || {
        let _sent_at_the_end = answer;
        win::tell(words::NAME, text);
    });
}

/// Asks whether to close the icon. No answer is a No.
pub(crate) fn ask_close(sender: &Sender<Happened>) {
    let closes = |yes| Happened::Shell(shell::Event::CloseAnswered(yes));
    ask(words::CLOSE_QUESTION.into(), closes(true), Answer::unless(closes(false), sender));
}

/// Asks the question before the press `about`. No answer is a No.
pub(crate) fn ask_about(about: Press, question: String, sender: &Sender<Happened>) {
    let no = Happened::Session(session::Event::Confirmed(about.clone(), false));
    ask(question, Happened::Session(session::Event::Confirmed(about, true)), Answer::unless(no, sender));
}

fn ask(question: String, yes: Happened, answer: Answer) {
    begin("lazymkv-question", move || {
        if win::ask(words::NAME, &question) {
            answer.give(yes);
        }
    });
}

/// Opens `lazymkvctl` with `arguments` in a console, from the folder of this program, and says when it does not open.
pub(crate) fn open_sheet(arguments: Vec<String>) {
    begin("lazymkv-sheet", move || {
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let program = std::env::current_exe().ok();
        let folder = program.as_deref().and_then(Path::parent);
        if !folder.is_some_and(|folder| win::open_in_console(folder, &arguments).is_ok()) {
            win::tell(words::NAME, words::SHEET_NOT_OPENED);
        }
    });
}

/// Opens `address` in the browser. When that does not go, as with User Account Control switched off, a box has the
/// address, and the user can type it.
pub(crate) fn open_address(address: String) {
    begin("lazymkv-link", move || {
        if win::open_link(&address).is_err() {
            win::tell(words::NAME, &words::with_detail(words::LINK_NOT_OPENED, &address));
        }
    });
}

/// Starts what `start` starts for the video at `path`, and tells the page about `job` whether Windows took it, for the
/// place `field` where it was asked for.
pub(crate) fn start_video(
    start: fn(&str) -> Result<(), UserStartError>,
    job: String,
    field: String,
    path: String,
    sender: &Sender<Happened>,
) {
    begin("lazymkv-video", video_work(start, job, field, path, sender));
}

/// The work of that. `start` first looks at the file, for which a share that sleeps can take half a minute.
fn video_work(
    start: fn(&str) -> Result<(), UserStartError>,
    job: String,
    field: String,
    path: String,
    sender: &Sender<Happened>,
) -> impl FnOnce() + Send + 'static + use<> {
    let opened = |job, field, went| Happened::Session(session::Event::Review(Did::Opened { job, field, went }));
    let answer = Answer::unless(opened(job.clone(), field.clone(), false), sender);
    move || {
        if start(&path).is_ok() {
            answer.give(opened(job, field, true));
        }
    }
}

/// Does what the connection to the engine needs beside the pipe, and tells the session what came of it.
pub(crate) fn work_for_link(command: LinkCommand, sender: &Sender<Happened>) {
    if let (Some(work), Some(unless)) = (work_of(command), answer_without_work(command)) {
        let told = |answer| Happened::Session(session::Event::Answered(answer));
        let answer = Answer::unless(told(unless), sender);
        begin("lazymkv-link-work", move || answer.give(told(work())));
    }
}

/// The work of `command`. None for one that the session or the pipe has carried out already.
fn work_of(command: LinkCommand) -> Option<fn() -> LinkEvent> {
    match command {
        LinkCommand::RunEngine => Some(|| LinkEvent::EngineRun(run(TaskKind::Engine))),
        LinkCommand::RunApp => Some(|| LinkEvent::AppRun(run(TaskKind::App))),
        LinkCommand::LookAtTask => Some(|| {
            let tasks = scheduler().map_err(|error| error.to_string());
            LinkEvent::Task(tasks.and_then(|tasks| tasks.state(TaskKind::Engine)))
        }),
        LinkCommand::Repair => Some(|| {
            let tasks = scheduler().map_err(|error| error.to_string());
            LinkEvent::Repaired(tasks.and_then(|tasks| tasks.install()))
        }),
        LinkCommand::ReadRefusal => Some(build::read_refusal),
        LinkCommand::Connect
        | LinkCommand::Disconnect
        | LinkCommand::SayHello
        | LinkCommand::AskRestart
        | LinkCommand::EndApp => None,
    }
}

fn run(kind: TaskKind) -> Result<(), RunError> {
    scheduler().map_err(|error| RunError::Failed(error.to_string()))?.run(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [LinkCommand; 10] = [
        LinkCommand::Connect,
        LinkCommand::Disconnect,
        LinkCommand::SayHello,
        LinkCommand::AskRestart,
        LinkCommand::RunEngine,
        LinkCommand::LookAtTask,
        LinkCommand::Repair,
        LinkCommand::ReadRefusal,
        LinkCommand::RunApp,
        LinkCommand::EndApp,
    ];

    #[test]
    fn all_work_for_the_link_has_an_answer_for_when_it_never_began() {
        for command in ALL {
            assert_eq!(work_of(command).is_some(), answer_without_work(command).is_some(), "{command:?}");
        }
    }

    /// As when the thread for a box cannot be started, or its box fails.
    #[test]
    fn an_answer_comes_also_when_there_was_no_thread() {
        let (sender, happened) = async_channel::unbounded();
        let shell = |event| Happened::Shell(event);
        let answer = Answer::unless(shell(shell::Event::CloseAnswered(false)), &sender);
        let work = move || answer.give(shell(shell::Event::CloseAnswered(true)));
        drop(work);
        assert!(matches!(happened.try_recv(), Ok(Happened::Shell(shell::Event::CloseAnswered(false)))));
        assert!(happened.is_empty());
    }

    /// The page would wait for the word on its video, and a second press of Play would do nothing.
    #[test]
    fn a_video_whose_thread_never_began_did_not_go() {
        let (sender, happened) = async_channel::unbounded();
        let never: fn(&str) -> Result<(), UserStartError> = |_| panic!("it is not to run");
        drop(video_work(never, "job-1".into(), "a track".into(), r"D:\a.mkv".into(), &sender));
        let Ok(Happened::Session(session::Event::Review(did))) = happened.try_recv() else { panic!("no answer") };
        assert!(did == Did::Opened { job: "job-1".into(), field: "a track".into(), went: false });
        assert!(happened.is_empty());
    }

    #[test]
    fn an_answer_that_was_given_comes_alone() {
        let (sender, happened) = async_channel::unbounded();
        let told = |answer| Happened::Session(session::Event::Answered(answer));
        let unless = answer_without_work(LinkCommand::Repair).expect("it has one");
        Answer::unless(told(unless), &sender).give(told(LinkEvent::Repaired(Ok(()))));
        let first = happened.try_recv();
        let expected = session::Event::Answered(LinkEvent::Repaired(Ok(())));
        assert!(matches!(first, Ok(Happened::Session(event)) if event == expected));
        assert!(happened.is_empty());
    }
}
