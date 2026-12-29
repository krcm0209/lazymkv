//! The running app (its design, parts 6 and 7.1): the icon beside the clock, the window, and what goes between them.
//! What is to be done is decided in `Shell`; this only carries it out.
//!
//! Everything that happens goes through one channel into one task on GPUI's thread: what the icon and Windows tell on
//! threads of their own, a second start, a window that opened or closed, and the answers of message boxes. The other
//! threads only put something into the channel, which never waits, so this one can end them at any time.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui_kit::{AnyWindowHandle, App, AsyncApp, GraphicalEnvironment, QuitMode, Task, WindowingRequest};
use lazymkv_app_model::colors::look;
use lazymkv_app_model::log::{AppLog, crash, window_failed};
use lazymkv_app_model::shell::{Command, Event, Shell};
use lazymkv_app_model::status::Press;
use lazymkv_app_model::{kept, words};
use lazymkv_platform::win::{self, AppInstance, InstanceRefusal, TextSizeWatch, WinHost, WinTray};
use lazymkv_platform::{Host as _, Tray as _, TrayEvent, TrayIcon, TrayIcons, TrayMessage, TrayView, TrayWords, within};

use crate::build::{self, Probe};
use crate::skin::Skin;
use crate::start::{cannot_start, data_folder, refuse};

/// How long a second start waits for the app that has the names. It can have them and not listen yet.
const SECOND_START: Duration = Duration::from_secs(2);

/// How long the end of the app waits for the icon to go. Its thread may wait for an Explorer that does not answer.
const ICON_GOES: Duration = Duration::from_secs(3);

/// The icon's four pictures.
const ICONS: TrayIcons = TrayIcons {
    ready: include_bytes!("../assets/icons/ready.ico"),
    working: include_bytes!("../assets/icons/working.ico"),
    needs_you: include_bytes!("../assets/icons/needs-you.ico"),
    cannot_work: include_bytes!("../assets/icons/cannot-work.ico"),
};

/// What reaches the task that runs the app.
enum Happened {
    /// Something at the icon, or a change of Windows' look, which the icon's window hears of.
    Icon(TrayEvent),
    /// Windows' text size has changed.
    TextSize,
    /// The program was started once more and asks for the window.
    SecondStart,
    /// The window that was asked for is there, or GPUI's reason why it is not.
    Opened(Result<AnyWindowHandle, String>),
    /// The window was closed.
    Closed,
    /// What the user did with a message box.
    Answered(Event),
    /// A press on a button of the status page.
    Pressed(Press),
    /// Time to look whether the taskbar has the icon by now.
    #[cfg(feature = "demo")]
    LookForIcon,
    /// A button of the trial's card.
    #[cfg(feature = "demo")]
    Wish(crate::demo::Wish),
}

/// Runs the app until the user ends it, or hands over to the one that runs already, and gives the exit code. This
/// process has raised rights. `quiet` opens no window.
pub(crate) fn run(quiet: bool, user_sid: &str, probe: Probe) -> ExitCode {
    let (sender, happened) = async_channel::unbounded();
    let names = build::names();
    let instance = match AppInstance::take(&names, Box::new(telling(&sender, || Happened::SecondStart))) {
        Ok(instance) => instance,
        Err(InstanceRefusal::Running) => {
            if !quiet {
                win::signal_app(&names, SECOND_START);
            }
            return ExitCode::SUCCESS;
        }
        Err(InstanceRefusal::NameTaken) => return refuse(words::NAME_TAKEN),
        Err(InstanceRefusal::Os(error)) => return cannot_start(&error.to_string()),
    };
    let (records, no_log) = Records::open(user_sid, probe);
    // The app runs without a log too, so the box is on a thread of its own and nothing waits for it.
    if let Some(reason) = no_log.filter(|_| !quiet) {
        say(words::with_detail(words::NO_LOG, &reason), None);
    }
    let Ok(application) = std::panic::catch_unwind(gpui_kit::application) else {
        records.could_not_start();
        drop(instance);
        return refuse(words::CANNOT_START);
    };
    // Why the app could not start, when it could not.
    let refusal = Rc::new(RefCell::new(None));
    let refused = refusal.clone();
    application.with_quit_mode(QuitMode::Explicit).with_windowing(WindowingRequest::Headless).run(move |cx| {
        gpui_kit::init(cx);
        match Running::start(quiet, instance, records, sender, cx) {
            Ok(running) => running.listen(happened, cx),
            Err(detail) => {
                *refused.borrow_mut() = Some(detail);
                cx.quit();
            }
        }
    });
    // GPUI is done, so a box can come up on this thread again.
    match refusal.take() {
        Some(detail) => cannot_start(&detail),
        None => ExitCode::SUCCESS,
    }
}

/// A function for a thread of `platform`'s, which puts what `make` gives into the channel and never waits.
fn telling<F>(sender: &Sender<Happened>, make: F) -> impl Fn() + Send + 'static + use<F>
where
    F: Fn() -> Happened + Send + 'static,
{
    let sender = sender.clone();
    move || put(&sender, make())
}

/// Puts `happened` into the channel. It has no limit, so this fails only once nobody listens any more.
fn put(sender: &Sender<Happened>, happened: Happened) {
    let _ = sender.try_send(happened);
}

/// The time now as the log writes it.
fn now() -> String {
    let host = WinHost::new();
    host.local_time(host.now_ms())
}

/// What the app writes down, all of it in the folder it has of its own. It writes only while it holds the names, so
/// that two apps of one sign-in never write there at once. The names are for one sign-in and the folder is for the PC:
/// when two administrators are signed in, each has an app, and both write into the same log.
#[derive(Clone)]
struct Records {
    /// The folder, or None when it was refused. Then nothing at all is written (Ruling SH-R9).
    folder: Option<PathBuf>,
    log: Option<AppLog>,
    probe: Probe,
    /// Whether the end is written down.
    ended: Rc<Cell<bool>>,
}

impl Records {
    /// Begins the log, once the folder is one that no ordinary program can change, and has crashes written there. Also
    /// gives the reason when there is no such folder. Only an app that holds the names calls this.
    fn open(user_sid: &str, probe: Probe) -> (Records, Option<String>) {
        let protected = data_folder()
            .ok_or_else(|| words::NO_LOG_FOLDER.to_owned())
            .and_then(|folder| win::protect_app_folder(&folder, user_sid).map(|()| folder));
        let (folder, refusal) = match protected {
            Ok(folder) => (Some(folder), None),
            Err(reason) => (None, Some(reason)),
        };
        let log = folder.as_deref().map(|folder| AppLog::start(folder, &now()));
        if let Some(log) = log.clone() {
            std::panic::set_hook(Box::new(move |panic| {
                let place = panic.location().map(|place| (place.file(), place.line()));
                log.line(&now(), &crash(place));
            }));
        }
        let probe = if folder.is_some() { probe } else { Probe::default() };
        (Records { folder, log, probe, ended: Rc::default() }, refusal)
    }

    /// Adds a line to the log. No path, no title and no name of a user may be in it.
    fn line(&self, text: &str) {
        if let Some(log) = &self.log {
            log.line(&now(), text);
        }
    }

    /// The last line of an app that cannot start. The reason is only told, since it is not known to be free of paths.
    fn could_not_start(&self) {
        self.line("could not start");
    }

    /// The last line of an app that ran. The end is written down once, whichever way it comes.
    fn ended(&self) {
        if !self.ended.replace(true) {
            self.line("ended");
            self.probe.line("ended");
        }
    }
}

/// The app while it runs. All of it is on GPUI's thread.
struct Running {
    shell: Shell,
    sender: Sender<Happened>,
    records: Records,
    /// The window that opened last. `Shell` knows whether it is still there.
    window: Option<AnyWindowHandle>,
    tray: WinTray,
    /// None when Windows refuses the watch: a new text size then shows after the next start.
    text_size: Option<TextSizeWatch>,
    instance: AppInstance,
    /// The icon's state, which "Next icon" changes.
    #[cfg(feature = "demo")]
    icon: TrayIcon,
}

impl Running {
    /// Gives GPUI the fonts and Windows' look, adds the icon and, unless `quiet`, asks for the window. The Err is a
    /// technical detail; it is in the log that the app could not start before `instance` lets the names go.
    fn start(
        quiet: bool,
        instance: AppInstance,
        records: Records,
        sender: Sender<Happened>,
        cx: &mut App,
    ) -> Result<Running, String> {
        crate::register(cx).map_err(|error| {
            records.could_not_start();
            format!("{error:#}")
        })?;
        let words = TrayWords { open: words::MENU_OPEN.into(), close: words::MENU_CLOSE.into() };
        let icon_tells = sender.clone();
        let events = Box::new(move |event| put(&icon_tells, Happened::Icon(event)));
        let tray = WinTray::new(words, ICONS, view(TrayIcon::Ready), events).map_err(|error| {
            records.could_not_start();
            error.to_string()
        })?;
        // The look is read after both that tell of its changes are there, so that none is missed.
        let text_size = TextSizeWatch::new(Box::new(telling(&sender, || Happened::TextSize))).ok();
        if text_size.is_none() {
            records.line("changes of the text size are not told");
        }
        take_look(cx);
        let closed = telling(&sender, || Happened::Closed);
        cx.on_window_closed(move |_, _| closed()).detach();
        // When the user signs out, GPUI calls this and then ends the process, and nothing after it runs.
        let ending = records.clone();
        cx.on_app_quit(move |_| {
            ending.ended();
            std::future::ready(())
        })
        .detach();
        let shell = Shell::new(records.folder.as_deref().is_some_and(kept::closed_once));
        records.probe.line("started");
        let mut running = Running {
            shell,
            sender,
            records,
            window: None,
            tray,
            text_size,
            instance,
            #[cfg(feature = "demo")]
            icon: TrayIcon::Ready,
        };
        #[cfg(feature = "demo")]
        running.start_trial(cx);
        // Nothing here ends the app: `begin` asks for the window at most.
        let begin = running.shell.begin(quiet);
        running.carry_out(begin, cx);
        Ok(running)
    }

    /// Takes what comes through the channel until the app is to end, and then ends it.
    fn listen(mut self, happened: Receiver<Happened>, cx: &mut App) {
        cx.spawn(async move |cx| {
            while let Ok(happened) = happened.recv().await {
                if !cx.update(|cx| self.take(happened, cx)) {
                    break;
                }
            }
            self.end();
            cx.update(|cx| cx.quit());
        })
        .detach();
    }

    /// Does what one thing that happened asks for. False once the app is to end.
    fn take(&mut self, happened: Happened, cx: &mut App) -> bool {
        let event = match happened {
            Happened::Icon(event) => {
                match &event {
                    TrayEvent::LookChanged => take_look(cx),
                    TrayEvent::MessageClicked(_) => self.records.probe.line("message clicked"),
                    TrayEvent::Open | TrayEvent::CloseAsked => {}
                }
                match Event::of_icon(&event) {
                    Some(event) => event,
                    None => return true,
                }
            }
            Happened::TextSize => {
                take_look(cx);
                return true;
            }
            Happened::SecondStart => Event::Open,
            Happened::Opened(Ok(window)) => {
                self.window = Some(window);
                if !win::complete_top_bar() {
                    self.records.line("the window's top bar is left as GPUI has it");
                }
                self.records.probe.line("window open");
                Event::WindowOpened
            }
            Happened::Opened(Err(error)) => {
                let_graphics_go(cx);
                self.records.line(&window_failed(&error));
                self.records.probe.line("window failed");
                Event::OpenFailed
            }
            Happened::Closed => {
                let_graphics_go(cx);
                self.records.probe.line("window closed");
                Event::WindowClosed
            }
            Happened::Answered(event) => event,
            // The page shows no button yet that asks for something: it is not connected to the engine (SP-E48).
            Happened::Pressed(_press) => return true,
            #[cfg(feature = "demo")]
            Happened::LookForIcon => {
                self.look_for_icon(cx);
                return true;
            }
            #[cfg(feature = "demo")]
            Happened::Wish(wish) => return self.grant(wish),
        };
        let commands = self.shell.on(event);
        self.carry_out(commands, cx)
    }

    /// Carries out the shell's commands. False once the app is to end.
    fn carry_out(&mut self, commands: Vec<Command>, cx: &mut App) -> bool {
        for command in commands {
            match command {
                Command::OpenWindow => self.open_window(cx),
                Command::FrontWindow => {
                    if let Some(window) = self.window {
                        // An error means that it was closed in this moment, which the channel tells of next.
                        let _ = window.update(cx, |_, window, _| window.activate_window());
                    }
                }
                Command::AskClose => ask_close(Answer::no(&self.sender)),
                Command::Quit => return false,
                Command::Tell(sentence) => say(sentence.into(), Some(Answer::told(&self.sender))),
                Command::Message(text) => self.message(text),
                Command::RememberClosed => {
                    if let Some(folder) = &self.records.folder {
                        kept::remember_closed(folder);
                    }
                }
            }
        }
        true
    }

    /// Shows `text` as a message from the icon.
    fn message(&self, text: &str) {
        // No tag: a click on any message opens the window, so there is nothing yet to tell them apart for.
        self.tray.message(&TrayMessage { title: words::NAME.into(), text: text.into(), tag: String::new() });
    }

    /// Asks for graphics and opens the window; what became of it comes through the channel, whatever goes wrong.
    fn open_window(&self, cx: &mut App) {
        // Graphics that are there already are no error (Ruling SH-R8).
        let graphics = cx
            .graphical_environment()
            .is_none()
            .then(|| cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect())));
        let sender = self.sender.clone();
        cx.spawn(async move |cx| {
            let opened = opened(graphics, sender.clone(), cx).await.map_err(|error| format!("{error:#}"));
            put(&sender, Happened::Opened(opened));
        })
        .detach();
    }

    /// Takes the app apart, before GPUI ends.
    fn end(self) {
        let Running { instance, tray, text_size, records, .. } = self;
        // While the names are held: after that the log can be the next app's.
        records.ended();
        // Before all that takes time, so that a new start does not signal an app that ends, but becomes the app itself.
        drop(instance);
        // On a thread of its own, since a drop joins the icon's thread. When it takes too long the program ends all the
        // same, and Explorer removes the icon by itself later.
        let _ = within(ICON_GOES, move || drop((text_size, tray)));
    }
}

/// The window, once the graphics that were asked for are there. What is pressed in it goes to `sender`.
async fn opened(
    graphics: Option<Task<gpui_kit::Result<()>>>,
    sender: Sender<Happened>,
    cx: &mut AsyncApp,
) -> gpui_kit::Result<AnyWindowHandle> {
    if let Some(graphics) = graphics {
        graphics.await?;
    }
    let pressed = move |press| put(&sender, Happened::Pressed(press));
    let (window, _) = cx.update(|cx| crate::open_window(build::first_status(), pressed, cx)).await?;
    Ok(window)
}

/// Lets go of the graphics while there is no window (Ruling SH-R8), also after a window that could not be opened, so
/// that the next try starts clean.
fn let_graphics_go(cx: &mut App) {
    if cx.windows().is_empty() && cx.graphical_environment().is_some() {
        // It is done when the call returns, and after these two checks nothing is left that GPUI refuses it for.
        drop(cx.request_windowing(WindowingRequest::Headless));
    }
}

/// Takes over the colors and the text size that Windows has now. The app's own zoom stays, since `Skin` keeps it apart.
fn take_look(cx: &mut App) {
    let system = win::system_look();
    let skin = cx.global_mut::<Skin>();
    skin.look = look(system.contrast.as_ref());
    skin.set_text_percent(system.text_percent);
}

/// What the icon shows: `icon`, and the program's name when the mouse is over it.
fn view(icon: TrayIcon) -> TrayView {
    TrayView { icon, tooltip: words::NAME.into(), lines: Vec::new() }
}

/// Shows `text` in a box of Windows' on a thread of its own: on GPUI's, the box would call back into GPUI. Without a
/// thread there is no box, and nothing else would come up either. `answer` is sent when the box is gone.
fn say(text: String, answer: Option<Answer>) {
    let say = move || {
        let _sent_at_the_end = answer;
        win::tell(words::NAME, &text);
    };
    let _ = thread::Builder::new().name("lazymkv-box".into()).spawn(say);
}

/// Asks whether to close the icon, on a thread of its own as `say` does.
fn ask_close(answer: Answer) {
    let ask = move || {
        // The whole value moves in here. A closure that only sets its field would leave the rest of it behind, and that
        // would answer at once.
        let mut answer = answer;
        answer.event = Event::CloseAnswered(win::ask(words::NAME, words::CLOSE_QUESTION));
    };
    let _ = thread::Builder::new().name("lazymkv-question".into()).spawn(ask);
}

/// What the shell is told once a message box is gone. It is sent when this value is dropped, so it comes in every case,
/// also when the thread could not be started or its box failed.
struct Answer {
    event: Event,
    sender: Sender<Happened>,
}

impl Answer {
    /// To the question whether to close the icon: a No, until the user has said something else.
    fn no(sender: &Sender<Happened>) -> Answer {
        Answer { event: Event::CloseAnswered(false), sender: sender.clone() }
    }

    /// To a sentence that asks nothing.
    fn told(sender: &Sender<Happened>) -> Answer {
        Answer { event: Event::Told, sender: sender.clone() }
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        put(&self.sender, Happened::Answered(self.event));
    }
}

/// What the trial's card asks for, and the icon's line in the probe file.
#[cfg(feature = "demo")]
impl Running {
    /// Has the card's buttons put their wishes into the channel, and begins to look for the icon.
    fn start_trial(&self, cx: &mut App) {
        let sender = self.sender.clone();
        cx.set_global(crate::demo::Wishes(Box::new(move |wish| put(&sender, Happened::Wish(wish)))));
        self.look_for_icon(cx);
    }

    /// Writes down that the taskbar has the icon, or looks again in a second.
    fn look_for_icon(&self, cx: &mut App) {
        if self.tray.in_taskbar() {
            return self.records.probe.line("icon added");
        }
        let sender = self.sender.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            put(&sender, Happened::LookForIcon);
        })
        .detach();
    }

    /// Does what a button of the card asks for. False once the app is to end.
    fn grant(&mut self, wish: crate::demo::Wish) -> bool {
        use crate::demo::Wish;
        use lazymkv_app_model::words::trial;

        match wish {
            Wish::Message => self.message(trial::MESSAGE),
            Wish::NextIcon => {
                self.icon = crate::demo::icon_after(self.icon);
                self.tray.show(&view(self.icon));
            }
            // On a thread of its own: Windows starts a program for it, and a box may follow. An address that was not
            // opened, as with User Account Control switched off, is shown instead.
            Wish::WebPage => {
                let open = || {
                    if win::open_link(trial::PAGE).is_err() {
                        win::tell(words::NAME, &words::with_detail(words::LINK_NOT_OPENED, trial::PAGE));
                    }
                };
                let _ = thread::Builder::new().name("lazymkv-link".into()).spawn(open);
            }
            Wish::End => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As when the thread for a box cannot be started, or its box fails.
    #[test]
    fn an_answer_comes_also_when_there_was_no_box() {
        let (sender, happened) = async_channel::unbounded();
        drop(Answer::no(&sender));
        assert!(matches!(happened.try_recv(), Ok(Happened::Answered(Event::CloseAnswered(false)))));
        drop(Answer::told(&sender));
        assert!(matches!(happened.try_recv(), Ok(Happened::Answered(Event::Told))));
        assert!(happened.is_empty());
    }

    #[test]
    fn the_end_is_written_down_once() {
        let folder = std::env::temp_dir().join(format!("lazymkv-ui-ended-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let log = Some(AppLog::start(&folder, "now"));
        let records = Records { folder: None, log, probe: Probe::default(), ended: Rc::default() };
        records.ended();
        records.clone().ended();
        let written = std::fs::read_to_string(folder.join("app.log")).unwrap();
        assert_eq!(written.lines().filter(|line| line.ends_with(" ended")).count(), 1, "{written}");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
