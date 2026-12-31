//! The running app (its design, parts 6 and 7): the icon beside the clock, the window, the connection to the engine,
//! and what goes between them. What is to be done is decided in `Shell`, for the icon and the window, and in `Session`,
//! for the engine and the page; this only carries it out.
//!
//! Everything that happens goes through one channel into one task on GPUI's thread: what the icon, Windows and the
//! engine's pipe tell on threads of their own, a second start, a window that opened or closed, a press on the page, a
//! timer that is over, and what comes of the work in `threads`. The other threads only put something into the channel,
//! which never waits, so this one can end them at any time.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, ClipboardItem, GraphicalEnvironment, QuitMode, Task, WeakEntity, WindowingRequest,
};
use lazymkv_app_model::asks::Do;
use lazymkv_app_model::colors::look;
use lazymkv_app_model::link::LinkCommand;
use lazymkv_app_model::log::{AppLog, crash, window_failed};
use lazymkv_app_model::pages::Page;
use lazymkv_app_model::review::{Did, Wants};
use lazymkv_app_model::shell::{Command, Event, Shell};
use lazymkv_app_model::start::Said;
use lazymkv_app_model::status::Status;
use lazymkv_app_model::{kept, session, words};
use lazymkv_platform::win::{self, AppInstance, InstanceRefusal, TextSizeWatch, WinHost, WinTray};
use lazymkv_platform::{
    Host as _, InExplorer, Tray as _, TrayEvent, TrayIcons, TrayMessage, TrayView, TrayWords, UserStartError, within,
};

use crate::build::{self, Connection, Probe};
use crate::skin::Skin;
use crate::start::{data_folder, refuse};
use crate::{MainPage, threads};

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

/// The app's window, with its page.
type AppWindow = (AnyWindowHandle, WeakEntity<MainPage>);

/// What reaches the task that runs the app.
pub(crate) enum Happened {
    /// Something at the icon, or a change of Windows' look, which the icon's window hears of.
    Icon(TrayEvent),
    /// Windows' text size has changed.
    TextSize,
    /// The program was started once more and asks for the window.
    SecondStart,
    /// Setup tells the app to end.
    EndAsked,
    /// The window that was asked for is there, with its page, or GPUI's reason why it is not.
    Opened(Result<AppWindow, String>),
    /// The window was closed.
    Closed,
    /// What the user did with a box of the shell's.
    Shell(Event),
    /// Something of the page or of the connection to the engine.
    Session(session::Event),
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
    let instance = match take_names(&sender).map_err(why_not) {
        Ok(instance) => instance,
        Err(Some(sentence)) => return refuse(Said::Box, &sentence),
        Err(None) => {
            if !quiet {
                win::signal_app(&build::names(), SECOND_START);
            }
            return ExitCode::SUCCESS;
        }
    };
    let (records, no_log) = Records::open(user_sid, probe);
    note_if_it_cannot_be_ended(&instance, &records);
    // The app runs without a log too, so nothing waits for the box.
    if let Some(reason) = no_log.filter(|_| !quiet) {
        threads::say(words::with_detail(words::NO_LOG, &reason));
    }
    let Ok(application) = std::panic::catch_unwind(gpui_kit::application) else {
        records.could_not_start();
        drop(instance);
        return refuse(Said::Box, words::CANNOT_START);
    };
    // Why the app could not start or go on, when it could not.
    let refusal = Refusal::default();
    let refused = refusal.clone();
    application.with_quit_mode(QuitMode::Explicit).with_windowing(WindowingRequest::Headless).run(move |cx| {
        gpui_kit::init(cx);
        match Running::start(quiet, instance, records, sender, refused.clone(), cx) {
            Ok(running) => running.listen(happened, cx),
            Err(detail) => {
                *refused.borrow_mut() = Some(words::with_detail(words::CANNOT_START, &detail));
                cx.quit();
            }
        }
    });
    // GPUI is done, so a box can come up on this thread again.
    match refusal.take() {
        Some(sentence) => refuse(Said::Box, &sentence),
        None => ExitCode::SUCCESS,
    }
}

/// The sentence that is said after GPUI has ended, None for an end that the user knows of.
type Refusal = Rc<RefCell<Option<String>>>;

/// Takes the names that let one app run at a time. From then on a second start, and Setup, put what they want into the
/// channel.
fn take_names(sender: &Sender<Happened>) -> Result<AppInstance, InstanceRefusal> {
    let shows = telling(sender, || Happened::SecondStart);
    AppInstance::take(&build::names(), Box::new(shows), Box::new(telling(sender, || Happened::EndAsked)))
}

/// Why this app cannot run without the names. None when another one has them, which runs in its place.
fn why_not(refusal: InstanceRefusal) -> Option<String> {
    match refusal {
        InstanceRefusal::Running => None,
        InstanceRefusal::NameTaken => Some(words::NAME_TAKEN.into()),
        InstanceRefusal::Os(error) => Some(words::with_detail(words::CANNOT_START, &error.to_string())),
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
pub(crate) fn put(sender: &Sender<Happened>, happened: Happened) {
    let _ = sender.try_send(happened);
}

/// Writes down that Setup will not be able to end this app (TS-R12).
fn note_if_it_cannot_be_ended(instance: &AppInstance, records: &Records) {
    if !instance.can_be_closed() {
        records.line("Setup cannot end lazymkv: another program holds the name for that, or Windows refused it");
    }
}

/// The time now as the log writes it.
fn now() -> String {
    let host = WinHost::new();
    host.local_time(host.now_ms())
}

/// What the app writes down, all of it in the folder it has of its own. It writes only while it holds the names, so
/// that two apps of one sign-in never write there at once (SP-E61). The names are for one sign-in and the folder is for
/// the PC: when two administrators are signed in, each has an app, and both write into the same log.
#[derive(Clone)]
struct Records {
    /// The folder, or None when it was refused. Then nothing at all is written (Ruling SH-R9).
    folder: Option<PathBuf>,
    log: Option<AppLog>,
    probe: Probe,
    /// Whether the app holds its names. A crash on another thread asks too.
    names_held: Arc<AtomicBool>,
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
        let names_held = Arc::new(AtomicBool::new(true));
        if let Some(log) = log.clone() {
            let names_held = Arc::clone(&names_held);
            std::panic::set_hook(Box::new(move |panic| {
                if names_held.load(Ordering::SeqCst) {
                    let place = panic.location().map(|place| (place.file(), place.line()));
                    log.line(&now(), &crash(place));
                }
            }));
        }
        let probe = if folder.is_some() { probe } else { Probe::default() };
        (Records { folder, log, probe, names_held, ended: Rc::default() }, refusal)
    }

    fn may_write(&self) -> bool {
        self.names_held.load(Ordering::SeqCst)
    }

    /// The folder for what the app keeps; None while nothing may be written there.
    fn folder(&self) -> Option<&Path> {
        self.folder.as_deref().filter(|_| self.may_write())
    }

    /// Adds a line to the log. No path, no title and no name of a user may be in it.
    fn line(&self, text: &str) {
        if let Some(log) = self.log.as_ref().filter(|_| self.may_write()) {
            log.line(&now(), text);
        }
    }

    /// Adds a line to the probe file, which only the trial program has.
    fn happened(&self, what: &str) {
        if self.may_write() {
            self.probe.line(what);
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
            self.happened("ended");
        }
    }
}

/// The app while it runs. All of it is on GPUI's thread.
struct Running {
    shell: Shell,
    connection: Connection,
    sender: Sender<Happened>,
    records: Records,
    /// The window that opened last, with its page. `Shell` knows whether it is still there.
    window: Option<AppWindow>,
    tray: WinTray,
    /// What the icon shows.
    shown: TrayView,
    /// None when Windows refuses the watch: a new text size then shows after the next start.
    text_size: Option<TextSizeWatch>,
    /// None while a new app is started in place of this one, which needs the names.
    instance: Option<AppInstance>,
    refusal: Refusal,
    /// The timer of the session's next tick or of its end. A new one takes its place, and ends it by that.
    timer: Option<Task<()>>,
    /// The timer of the messages that wait, beside the other.
    messages_timer: Option<Task<()>>,
    /// The picture that "Next icon" chose last, which counts over what the session says.
    #[cfg(feature = "demo")]
    icon: Option<lazymkv_platform::TrayIcon>,
}

impl Running {
    /// Gives GPUI the fonts and Windows' look, adds the icon, looks for the engine and, unless `quiet`, asks for the
    /// window. The Err is a technical detail; it is in the log that the app could not start before `instance` lets the
    /// names go.
    fn start(
        quiet: bool,
        instance: AppInstance,
        records: Records,
        sender: Sender<Happened>,
        refusal: Refusal,
        cx: &mut App,
    ) -> Result<Running, String> {
        crate::register(cx).map_err(|error| {
            records.could_not_start();
            format!("{error:#}")
        })?;
        let pipe_tells = sender.clone();
        let connection = Connection::new(move |event| {
            put(&pipe_tells, Happened::Session(session::Event::Pipe(event)));
        });
        let words = TrayWords { open: words::MENU_OPEN.into(), close: words::MENU_CLOSE.into() };
        let icon_tells = sender.clone();
        let events = Box::new(move |event| put(&icon_tells, Happened::Icon(event)));
        let shown = connection.tray();
        let tray = WinTray::new(words, ICONS, shown.clone(), events).map_err(|error| {
            records.could_not_start();
            error.to_string()
        })?;
        // The look is read after both that tell of its changes are there, so that none is missed.
        let text_size = TextSizeWatch::new(Box::new(telling(&sender, || Happened::TextSize))).ok();
        if text_size.is_none() {
            records.line("changes of the text size are not told");
        }
        take_look(cx);
        if let Some(zoom) = records.folder().and_then(kept::zoom) {
            cx.global_mut::<Skin>().set_zoom(zoom);
        }
        keep_zoom(records.clone(), cx);
        let closed = telling(&sender, || Happened::Closed);
        cx.on_window_closed(move |_, _| closed()).detach();
        // When the user signs out, GPUI calls this and then ends the process, and nothing after it runs.
        let ending = records.clone();
        cx.on_app_quit(move |_| {
            ending.ended();
            std::future::ready(())
        })
        .detach();
        let shell = Shell::new(records.folder().is_some_and(kept::closed_once));
        records.happened("started");
        let mut running = Running {
            shell,
            connection,
            sender,
            records,
            window: None,
            tray,
            shown,
            text_size,
            instance: Some(instance),
            refusal,
            timer: None,
            messages_timer: None,
            #[cfg(feature = "demo")]
            icon: None,
        };
        #[cfg(feature = "demo")]
        running.start_trial(cx);
        // Neither of these ends the app: the first look for the engine and, at most, a window.
        running.tell_session(session::Event::Tick, cx);
        let begin = running.shell.begin(quiet);
        running.carry_out(begin, cx);
        Ok(running)
    }

    /// Takes what comes through the channel until the app is to end, and then ends it.
    fn listen(mut self, happened: Receiver<Happened>, cx: &mut App) {
        cx.spawn(async move |cx| {
            while let Ok(happened) = happened.recv().await {
                let goes_on = cx.update(|cx| {
                    let goes_on = self.take(happened, cx);
                    self.show(cx);
                    goes_on
                });
                if !goes_on {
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
                    TrayEvent::MessageClicked(_) => self.records.happened("message clicked"),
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
            Happened::EndAsked => {
                self.records.line("Setup ended lazymkv");
                Event::EndAsked
            }
            Happened::Opened(Ok(window)) => {
                self.window = Some(window);
                if !win::complete_top_bar() {
                    self.records.line("the window's top bar is left as GPUI has it");
                }
                self.records.happened("window open");
                Event::WindowOpened
            }
            Happened::Opened(Err(error)) => {
                let_graphics_go(cx);
                self.records.line(&window_failed(&error));
                self.records.happened("window failed");
                Event::OpenFailed
            }
            Happened::Closed => {
                let_graphics_go(cx);
                self.records.happened("window closed");
                Event::WindowClosed
            }
            Happened::Shell(event) => event,
            // The window went on to another page before this came, and tells of that one too.
            Happened::Session(session::Event::PageShown(page)) if !is_still_shown(page, self.window(), cx) => {
                return true;
            }
            Happened::Session(event) => return self.tell_session(event, cx),
            #[cfg(feature = "demo")]
            Happened::LookForIcon => {
                self.look_for_icon(cx);
                return true;
            }
            #[cfg(feature = "demo")]
            Happened::Wish(wish) => return self.grant(wish),
        };
        let commands = self.shell.on(event);
        self.carry_out(commands, cx) && self.tell_session(session::Event::Window(self.shell.is_open()), cx)
    }

    /// Has the icon and the page show what the session makes of them now. Equal ones draw nothing.
    fn show(&mut self, cx: &mut App) {
        let view = self.connection.tray();
        #[cfg(feature = "demo")]
        let view = TrayView { icon: self.icon.unwrap_or(view.icon), ..view };
        if view != self.shown {
            self.tray.show(&view);
            self.shown = view;
        }
        self.show_pages(cx);
    }

    /// Carries out the shell's commands. False once the app is to end.
    fn carry_out(&mut self, commands: Vec<Command>, cx: &mut App) -> bool {
        for command in commands {
            match command {
                Command::OpenWindow => self.open_window(cx),
                Command::FrontWindow => {
                    if let Some((window, _)) = &self.window {
                        // An error means that it was closed in this moment, which the channel tells of next.
                        let _ = window.update(cx, |_, window, _| window.activate_window());
                    }
                }
                // The shell has the window opened first.
                Command::LeadTo(job) => {
                    if !lead_to_the_disc(job, self, cx) {
                        return false;
                    }
                }
                Command::AskClose => threads::ask_close(&self.sender),
                // The shell does nothing more from here on, also while the engine is told.
                Command::Quit => return self.tell_session(session::Event::Close, cx),
                Command::Tell(sentence) => threads::say_for_shell(sentence, &self.sender),
                Command::Message(text) => self.message(text),
                Command::RememberClosed => {
                    if let Some(folder) = self.records.folder() {
                        kept::remember_closed(folder);
                    }
                }
            }
        }
        true
    }

    /// Tells the session what happened, and carries out what it wants. False once the app is to end.
    fn tell_session(&mut self, event: session::Event, cx: &mut App) -> bool {
        for command in self.connection.on(event) {
            match command {
                session::Command::Link(command) => {
                    if command == LinkCommand::RunApp {
                        // The user's press gave this app the right to the front, and the app that the task starts has
                        // none: its window could open behind the others (SP-E71).
                        win::pass_front_on();
                        self.let_names_go();
                    }
                    threads::work_for_link(command, &self.sender);
                }
                session::Command::Do(Do::Ask { question, about, .. }) => {
                    threads::ask_about(about, question, &self.sender);
                }
                session::Command::Do(Do::Open(arguments)) => threads::open_sheet(arguments),
                session::Command::Do(Do::Tell(text)) => threads::say(text),
                // The pipe has carried out the first, and the session keeps the others.
                session::Command::Do(Do::Send { .. } | Do::CopiesAgain(_) | Do::TriesAgain(_) | Do::Checked) => {}
                session::Command::Review(wants) => fulfill(wants, &WINDOWS, &self.sender, cx),
                session::Command::ShowPage(page) => show_page(page, self.window(), &self.sender, cx),
                session::Command::TakeNamesBack => {
                    if !self.take_names_back() {
                        return false;
                    }
                }
                session::Command::TickIn(wait) => self.timer = Some(self.after(wait, session::Event::Tick, cx)),
                session::Command::TimeUpIn(wait) => self.timer = Some(self.after(wait, session::Event::TimeUp, cx)),
                session::Command::Message(message) => self.tray.message(&message),
                session::Command::MessagesDueIn(wait) => {
                    self.messages_timer = Some(self.after(wait, session::Event::MessagesDue, cx));
                }
                session::Command::Log(state) => self.records.line(state),
                session::Command::End => return false,
            }
        }
        true
    }

    /// The window with its page, None while there is none.
    fn window(&self) -> Option<&AppWindow> {
        self.window.as_ref().filter(|_| self.shell.is_open())
    }

    /// Tells the session `event` after `wait`, unless the task is dropped before that.
    fn after(&self, wait: Duration, event: session::Event, cx: &App) -> Task<()> {
        let sender = self.sender.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            put(&sender, Happened::Session(event));
        })
    }

    /// Makes room for a new app. The log is that app's as soon as it has the names, so nothing is written from here on.
    fn let_names_go(&mut self) {
        self.records.names_held.store(false, Ordering::SeqCst);
        self.instance = None;
    }

    /// Takes the names again. False when they are not to be had: this app then ends, in silence when another one runs.
    fn take_names_back(&mut self) -> bool {
        match take_names(&self.sender) {
            Ok(instance) => {
                self.records.names_held.store(true, Ordering::SeqCst);
                note_if_it_cannot_be_ended(&instance, &self.records);
                self.instance = Some(instance);
                true
            }
            Err(refusal) => {
                *self.refusal.borrow_mut() = why_not(refusal);
                false
            }
        }
    }

    /// Shows `text`, which is the app's own, as a message from the icon.
    fn message(&self, text: &str) {
        // It is about no job, so a click on it only opens the window.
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
        let status = self.connection.status();
        cx.spawn(async move |cx| {
            let opened = opened(graphics, status, sender.clone(), cx).await.map_err(|error| format!("{error:#}"));
            put(&sender, Happened::Opened(opened));
        })
        .detach();
    }

    /// Takes the app apart, before GPUI ends.
    fn end(self) {
        let Running { instance, tray, text_size, records, .. } = self;
        // While the names are held: after that the log can be the next app's.
        records.ended();
        // They were kept while the engine was told of the end, so a start in that time only signals this app and brings
        // no window: an engine that reads `ui_quit` after the hello of a new app would not watch that one (SP-E66).
        // From here on a start becomes the app itself, so they go before all that takes time.
        drop(instance);
        // On a thread of its own, since a drop joins the icon's thread. When it takes too long the program ends all the
        // same, and Explorer removes the icon by itself later.
        let _ = within(ICON_GOES, move || drop((text_size, tray)));
    }
}

/// What the click on a message about a disc needs of the app.
trait Leads {
    /// Tells the session what happened, and carries out what it wants. False once the app is to end.
    fn tell(&mut self, event: session::Event, cx: &mut App) -> bool;
    /// Has the window show its pages as the session makes them now.
    fn show_pages(&self, cx: &mut App);
    /// The key of what the status page has of `job` now, None when it has nothing of it.
    fn key_of(&self, job: &str) -> Option<String>;
    /// The window with its page, None while there is none.
    fn its_window(&self) -> Option<&AppWindow>;
}

impl Leads for Running {
    fn tell(&mut self, event: session::Event, cx: &mut App) -> bool {
        self.tell_session(event, cx)
    }

    fn show_pages(&self, cx: &mut App) {
        if let Some((_, page)) = self.window() {
            self.connection.show(page, cx);
        }
    }

    fn key_of(&self, job: &str) -> Option<String> {
        self.connection.key_of(job)
    }

    fn its_window(&self) -> Option<&AppWindow> {
        self.window()
    }
}

/// Leads to the disc of `job` in the window, for a click on the message about it. A disc that asks something now has
/// its page, whatever the message said, and the session knows. False once the app is to end.
fn lead_to_the_disc(job: String, app: &mut impl Leads, cx: &mut App) -> bool {
    if !app.tell(session::Event::OpenReview(job.clone()), cx) {
        return false;
    }
    // The page may be older than the message, and only the newest one tells where the job is.
    app.show_pages(cx);
    // A key that the page does not have shows it from its top.
    let key = app.key_of(&job).unwrap_or(job);
    lead_to(&key, app.its_window(), cx);
    true
}

/// The page that the window shows, None without a window.
fn page_shown(window: Option<&AppWindow>, cx: &mut App) -> Option<Page> {
    window?.1.update(cx, |page, _| page.shown_page()).ok()
}

/// Whether the window still shows the page `told`, of which it told. That can be another one: a message about a disc
/// can open its page while the word of the page before is still on its way, and the session would take that for the end
/// of the new one. Without a window there is none.
fn is_still_shown(told: Page, window: Option<&AppWindow>, cx: &mut App) -> bool {
    page_shown(window, cx).is_none_or(|shown| shown == told)
}

/// Has the window show this page. What stands on it comes after this, as after everything that happens.
fn show_page(page: Page, window: Option<&AppWindow>, sender: &Sender<Happened>, cx: &mut App) {
    let is_shown = window.is_some_and(|(window, main)| {
        let shows = window.update(cx, |_, window, cx| main.update(cx, |main, cx| main.show_page(page, window, cx)));
        shows.is_ok_and(|shows| shows.is_ok())
    });
    if !is_shown && page == Page::Review {
        // Nobody sees the disc's page, so its conversation is not to go on as if somebody did.
        put(sender, Happened::Session(session::Event::PageShown(Page::Status)));
    }
}

/// Shows the status page at what it has under `key`, for a click on the message about that disc. Where the click opened
/// the page about the disc, or it was open, the window stays there.
fn lead_to(key: &str, window: Option<&AppWindow>, cx: &mut App) {
    if let Some((window, main)) = window.filter(|_| page_shown(window, cx) != Some(Page::Review)) {
        // An error means that it was closed in this moment, which the channel tells of next.
        let _ = window.update(cx, |_, window, cx| main.update(cx, |main, cx| main.lead_to(key, window, cx)));
    }
}

/// What the page about a disc reaches outside of the app. A test has others, which start nothing.
struct Outside {
    explorer: fn(&str, InExplorer) -> Result<(), UserStartError>,
    browser: fn(String),
    /// Whether the clipboard has the text now.
    clipboard: fn(String, &App) -> bool,
}

const WINDOWS: Outside = Outside {
    explorer: win::start_explorer,
    browser: threads::open_address,
    clipboard: |text, cx| copy(text, win::clipboard_changes, cx),
};

/// Copies `text`. False when it can't be read back: another program can have the clipboard open in this moment, and
/// GPUI does not say that it failed (RP-E57). `changes` counts how often the clipboard has changed. Where it did not,
/// what stands there is another program's, and the app does not read that.
fn copy(text: String, changes: fn() -> u32, cx: &App) -> bool {
    let before = changes();
    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
    changes() != before && cx.read_from_clipboard().and_then(|item| item.text()) == Some(text)
}

/// Does what the page about a disc wants done. Whatever starts a program has a thread of its own, and tells `sender`
/// whether it went where the page says so.
fn fulfill(wants: Wants, outside: &Outside, sender: &Sender<Happened>, cx: &App) {
    let explorer = outside.explorer;
    let starts = |how, id, job: String, field: String, path: String| {
        let opened = |went| Did::Opened { id, job: job.clone(), field: field.clone(), went };
        threads::start_video(move || explorer(&path, how), opened, sender);
    };
    match wants {
        Wants::OpenVideo { id, job, field, path } => starts(InExplorer::Open, id, job, field, path),
        Wants::ShowInFolder { id, job, field, path } => starts(InExplorer::ShowInFolder, id, job, field, path),
        Wants::CopyText { page, field, text } => {
            if (outside.clipboard)(text, cx) {
                put(sender, Happened::Session(session::Event::Review(Did::Copied { page, field })));
            }
        }
        Wants::LookUp(address) => (outside.browser)(address),
        // The set-up's folder step, which is not there yet. Until it is, no button leads to it (RP-R23).
        Wants::ToFolders => {}
        // The session has made other commands of these.
        Wants::Send { .. } | Wants::OpenSheet(_) | Wants::Leave(_) => {}
    }
}

/// The window with its page, once the graphics that were asked for are there. It shows `status` first, and what the
/// user does in it goes to `sender`.
async fn opened(
    graphics: Option<Task<gpui_kit::Result<()>>>,
    status: Status,
    sender: Sender<Happened>,
    cx: &mut AsyncApp,
) -> gpui_kit::Result<AppWindow> {
    if let Some(graphics) = graphics {
        graphics.await?;
    }
    let (of_the_disc, of_the_page) = (sender.clone(), sender.clone());
    let pressed = move |press| put(&sender, Happened::Session(session::Event::Pressed(press)));
    let reviewed = move |did| put(&of_the_disc, Happened::Session(session::Event::Review(did)));
    let shown = move |page| put(&of_the_page, Happened::Session(session::Event::PageShown(page)));
    let (window, page) = cx.update(|cx| crate::open_window(status, pressed, reviewed, shown, cx)).await?;
    Ok((window, page.downgrade()))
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

/// Writes the app's own zoom down each time it changes, for the next run (SP-R23, SP-E63).
fn keep_zoom(records: Records, cx: &mut App) {
    let mut kept = cx.global::<Skin>().zoom();
    let keep = move |cx: &mut App| {
        // The colors and the text size change the skin too.
        let zoom = cx.global::<Skin>().zoom();
        if let Some(folder) = records.folder().filter(|_| zoom != kept) {
            kept::remember_zoom(folder, zoom);
            kept = zoom;
        }
    };
    cx.observe_global::<Skin>(keep).detach();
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
            return self.records.happened("icon added");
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
            // It is shown after this, as after everything that happens.
            Wish::NextIcon => self.icon = Some(crate::demo::icon_after(self.shown.icon)),
            Wish::WebPage => threads::open_address(trial::PAGE.into()),
            Wish::End => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicU32;
    use std::{fs, mem, thread};

    use gpui_kit::private::serde_json::{self, Value};
    use gpui_kit::{TestAppContext, VisualTestContext};
    use lazymkv_app_model::review::rehearsal::Rehearsal;
    use lazymkv_app_model::review::{Body, Group, Press};
    use lazymkv_app_model::samples::{self, NOW, SampleClock, samples};
    use lazymkv_app_model::scale::Zoom;
    use lazymkv_app_model::session::Session;
    use lazymkv_app_model::words::review as review_words;

    use super::*;

    /// Records in an empty folder of the test's own.
    fn records(test: &str) -> (PathBuf, Records) {
        let folder = std::env::temp_dir().join(format!("lazymkv-ui-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let log = Some(AppLog::start(&folder, "now"));
        let names_held = Arc::new(AtomicBool::new(true));
        let records =
            Records { folder: Some(folder.clone()), log, probe: Probe::default(), names_held, ended: Rc::default() };
        (folder, records)
    }

    #[test]
    fn the_end_is_written_down_once() {
        let (folder, records) = records("ended");
        records.ended();
        records.clone().ended();
        let written = fs::read_to_string(folder.join("app.log")).unwrap();
        assert_eq!(written.lines().filter(|line| line.ends_with(" ended")).count(), 1, "{written}");
        fs::remove_dir_all(&folder).unwrap();
    }

    /// SP-E61: the log is that of the app that has the names.
    #[test]
    fn nothing_is_written_without_the_names() {
        let (folder, records) = records("names");
        let written = || fs::read_to_string(folder.join("app.log")).unwrap();
        let before = written();
        records.names_held.store(false, Ordering::SeqCst);
        records.line("lost");
        records.clone().ended();
        assert_eq!((written(), records.folder()), (before, None));
        records.names_held.store(true, Ordering::SeqCst);
        records.line("lost");
        assert!(written().ends_with(" lost\n") && records.folder() == Some(&folder));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[gpui_kit::test]
    fn only_a_new_zoom_is_written_down(cx: &mut TestAppContext) {
        let (folder, records) = records("zoom");
        cx.update(|cx| {
            cx.set_global(Skin::new(look(None), 100));
            keep_zoom(records.clone(), cx);
        });
        cx.update(|cx| cx.global_mut::<Skin>().set_text_percent(150));
        assert_eq!(kept::zoom(&folder), None);
        cx.update(|cx| cx.global_mut::<Skin>().set_zoom(Zoom::MAX));
        assert_eq!(kept::zoom(&folder), Some(Zoom::MAX));
        cx.update(|cx| cx.global_mut::<Skin>().set_zoom(Zoom::default()));
        assert_eq!(kept::zoom(&folder), Some(Zoom::default()));
        fs::remove_dir_all(&folder).unwrap();
    }

    /// What the page is told next. The thread that tells it is given ten seconds.
    fn told(happened: &Receiver<Happened>) -> Option<Did> {
        for _ in 0..1000 {
            match happened.try_recv() {
                Ok(Happened::Session(session::Event::Review(did))) => return Some(did),
                Ok(_) => panic!("something else happened"),
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        }
        None
    }

    /// The groups of the question that is open.
    fn groups(played: &Rehearsal) -> Vec<Group> {
        match played.page().expect("the page is open").body {
            Body::Question(asked) => asked.open,
            _ => panic!("no question is open"),
        }
    }

    /// Presses Play at the first track that has it. Gives its field, the path, and what there is to do.
    fn plays(played: &mut Rehearsal) -> (String, String, Wants) {
        let mut offered = groups(played).into_iter().filter_map(|group| Some((group.field, group.play?.video)));
        let (field, video) = offered.next().expect("a video that can be played");
        let mut wants = played.press(Press::Play { field: field.clone(), video });
        let play = wants.pop().filter(|_| wants.is_empty()).expect("one thing to do");
        match &play {
            Wants::OpenVideo { field: at, path, .. } if *at == field => (field, path.clone(), play),
            _ => panic!("the video is to be opened"),
        }
    }

    /// Nothing leaves this test: Explorer, the browser and the clipboard are its own.
    #[gpui_kit::test]
    fn each_want_is_carried_out_or_answered(cx: &mut TestAppContext) {
        static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
        fn asks(what: String) {
            ASKED.lock().unwrap().push(what);
        }
        const TEST: Outside = Outside {
            explorer: |path, how| {
                asks(format!("{how:?} {path}"));
                if how == InExplorer::Open { Ok(()) } else { Err(UserStartError::NoDesktop) }
            },
            browser: asks,
            clipboard: |text, _| {
                let has_it = text == "a text";
                asks(text);
                has_it
            },
        };
        let (sender, happened) = async_channel::unbounded();
        let (job, field) = (|| "job-1".to_owned(), || "a track".to_owned());
        let play = Wants::OpenVideo { id: 1, job: job(), field: field(), path: r"D:\a.mkv".into() };
        let show = Wants::ShowInFolder { id: 2, job: job(), field: field(), path: r"D:\b.mkv".into() };
        for (wants, id, went) in [(play, 1, true), (show, 2, false)] {
            cx.update(|cx| fulfill(wants, &TEST, &sender, cx));
            let did = told(&happened).expect("an answer");
            assert!(did == Did::Opened { id, job: job(), field: field(), went }, "{id}: {did:?}");
        }
        let copies = |text: &str| Wants::CopyText { page: 3, field: field(), text: text.into() };
        cx.update(|cx| fulfill(copies("a text"), &TEST, &sender, cx));
        assert!(told(&happened) == Some(Did::Copied { page: 3, field: field() }));
        // The set-up has no page yet, and the browser says nothing.
        for wants in [copies("not taken"), Wants::LookUp("https://a.b/c".into()), Wants::ToFolders] {
            cx.update(|cx| fulfill(wants, &TEST, &sender, cx));
            assert!(happened.is_empty());
        }
        let asked = mem::take(&mut *ASKED.lock().unwrap());
        assert_eq!(asked, [r"Open D:\a.mkv", r"ShowInFolder D:\b.mkv", "a text", "not taken", "https://a.b/c"]);
        // The app's own Explorer refuses what is no video's path before it starts anything. The page hears of that too.
        let path = || "https://a.b/c.mkv".to_owned();
        let play = Wants::OpenVideo { id: 4, job: job(), field: field(), path: path() };
        let show = Wants::ShowInFolder { id: 5, job: job(), field: field(), path: path() };
        for (wants, id) in [(play, 4), (show, 5)] {
            cx.update(|cx| fulfill(wants, &WINDOWS, &sender, cx));
            assert!(told(&happened) == Some(Did::Opened { id, job: job(), field: field(), went: false }), "{id}");
        }
    }

    #[gpui_kit::test]
    fn a_failed_play_says_so_at_its_line(cx: &mut TestAppContext) {
        const FAILS: Outside = Outside { explorer: |_, _| Err(UserStartError::NoDesktop), ..WINDOWS };
        const GOES: Outside = Outside { explorer: |_, _| Ok(()), ..WINDOWS };
        let mut played = Rehearsal::of("kettles");
        let (sender, happened) = async_channel::unbounded();
        let (field, _, play) = plays(&mut played);
        cx.update(|cx| fulfill(play, &FAILS, &sender, cx));
        assert!(played.does(told(&happened).expect("an answer")).is_empty());
        for group in groups(&played) {
            let expected = (group.field == field).then_some(review_words::VIDEO_NOT_OPENED);
            assert_eq!(group.problem.as_deref(), expected, "{}", group.name);
        }
        // The next one goes, and nothing is said any more.
        let (_, _, play) = plays(&mut played);
        cx.update(|cx| fulfill(play, &GOES, &sender, cx));
        assert!(played.does(told(&happened).expect("an answer")).is_empty());
        assert!(groups(&played).iter().all(|group| group.problem.is_none()));
    }

    /// How often the clipboard has changed, as if each text came to it. Windows would count the real clipboard, and
    /// GPUI's test window has one of its own.
    fn changes() -> u32 {
        static CHANGES: AtomicU32 = AtomicU32::new(0);
        CHANGES.fetch_add(1, Ordering::SeqCst)
    }

    /// Where the text did not come to the clipboard, another program's stands there, and that is not read. GPUI's test
    /// clipboard takes every text, so here only the count can say that this one was not taken.
    #[gpui_kit::test]
    fn a_copy_that_changed_nothing_is_not_read_back(cx: &mut TestAppContext) {
        let copies = |count: fn() -> u32| cx.update(|cx| copy("a text".to_owned(), count, cx));
        assert!(copies(changes));
        assert!(!copies(|| 7), "the count says that nothing changed");
    }

    #[gpui_kit::test]
    fn copy_says_copied(cx: &mut TestAppContext) {
        const TAKEN: Outside = Outside { clipboard: |text, cx| copy(text, changes, cx), ..WINDOWS };
        // Another program has the clipboard open.
        const HELD: Outside = Outside { clipboard: |_, _| false, ..WINDOWS };
        let mut played = Rehearsal::of("kettles");
        let (sender, happened) = async_channel::unbounded();
        let (field, path, _) = plays(&mut played);
        for (outside, is_there) in [(&HELD, false), (&TAKEN, true), (&HELD, false)] {
            let mut wants = played.press(Press::CopyPath { field: field.clone(), path: path.clone() });
            let copy = wants.pop().filter(|_| wants.is_empty()).expect("one thing to do");
            cx.update(|cx| fulfill(copy, outside, &sender, cx));
            assert_eq!(happened.is_empty(), !is_there);
            if is_there {
                assert!(played.does(told(&happened).expect("the word of the clipboard")).is_empty());
            }
            for group in groups(&played) {
                let says = group.play.is_some_and(|play| play.copied);
                assert_eq!(says, is_there && group.field == field, "{}", group.name);
            }
        }
        assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()), Some(path));
    }

    /// The app's window with the status page in it. What it says of its pages goes to `sender`.
    async fn window(sender: &Sender<Happened>, cx: &mut TestAppContext) -> AppWindow {
        cx.update(gpui_kit::init);
        cx.update(crate::register).expect("the fonts are taken");
        let (_, status) = samples().remove(0);
        let sender = sender.clone();
        let shown = move |page| put(&sender, Happened::Session(session::Event::PageShown(page)));
        let opened = cx.update(|cx| crate::open_window(status, |_| (), |_| (), shown, cx)).await;
        let (window, page) = opened.expect("the window opens");
        (window, page.downgrade())
    }

    /// The page of which the window told, or the app in its place.
    fn page_told(happened: &Receiver<Happened>) -> Option<Page> {
        match happened.try_recv() {
            Ok(Happened::Session(session::Event::PageShown(page))) => Some(page),
            Ok(_) => panic!("something else happened"),
            Err(_) => None,
        }
    }

    #[gpui_kit::test]
    async fn a_page_that_no_window_shows_is_told_as_the_status(cx: &mut TestAppContext) {
        let (sender, happened) = async_channel::unbounded();
        let window = window(&sender, cx).await;
        for page in [Page::Review, Page::Status] {
            cx.update(|cx| show_page(page, Some(&window), &sender, cx));
            assert_eq!(cx.update(|cx| page_shown(Some(&window), cx)), Some(page));
            assert_eq!((page_told(&happened), page_told(&happened)), (Some(page), None));
        }
        // The window closes, and the app has not heard of it yet. Then it has.
        let closes = cx.update(|cx| window.0.update(cx, |_, window, _| window.remove_window()));
        closes.expect("the window is there");
        for window in [Some(&window), None] {
            cx.update(|cx| show_page(Page::Review, window, &sender, cx));
            assert_eq!((page_told(&happened), page_told(&happened)), (Some(Page::Status), None));
            cx.update(|cx| show_page(Page::Status, window, &sender, cx));
            assert_eq!(page_told(&happened), None);
        }
    }

    /// The click on a message about a disc, once the session has said which page is to be shown.
    #[gpui_kit::test]
    async fn a_message_leads_to_the_page_of_its_disc_or_to_its_entry(cx: &mut TestAppContext) {
        let (sender, happened) = async_channel::unbounded();
        let window = window(&sender, cx).await;
        let (_, status) = samples().into_iter().find(|(name, _)| *name == "waiting").expect("the made-up state");
        let entries = status.cards.iter().find_map(|card| match &card.body {
            lazymkv_app_model::status::Body::Entries { entries, .. } => entries.first(),
            _ => None,
        });
        let key = entries.expect("a disc that waits").key.clone();
        let asks = Rehearsal::of("kettles").page();
        let clicks = |before, opens| {
            cx.update(|cx| show_page(before, Some(&window), &sender, cx));
            while page_told(&happened).is_some() {}
            cx.update(|cx| {
                show_page(opens, Some(&window), &sender, cx);
                let shows = window.1.update(cx, |main, cx| {
                    main.show_status(status.clone(), cx);
                    main.show_review(asks.clone().filter(|_| opens == Page::Review), cx);
                });
                shows.expect("the window is there");
                lead_to(&key, Some(&window), cx);
            });
            let told = (page_told(&happened), page_told(&happened));
            (cx.update(|cx| page_shown(Some(&window), cx)), told)
        };
        // It asks something, and its page stays open. Else the status page has it.
        for opens in [Page::Review, Page::Status] {
            for before in [Page::Status, Page::Help, Page::Review] {
                let told = (before != opens).then_some(opens);
                assert_eq!(clicks(before, opens), (Some(opens), (told, None)), "{before:?}, {opens:?}");
            }
        }
        cx.update(|cx| lead_to(&key, None, cx));
        assert!(happened.is_empty());
    }

    /// The app around a click on a message: a session with an engine, and a window that shows an older status.
    struct Clicked {
        session: Session,
        window: AppWindow,
        sender: Sender<Happened>,
        /// The app is to end, whatever it is told.
        ends: bool,
        /// What was asked of the app, in this order.
        asked: RefCell<Vec<&'static str>>,
    }

    impl Leads for Clicked {
        fn tell(&mut self, event: session::Event, cx: &mut App) -> bool {
            self.asked.borrow_mut().push("tell");
            for command in self.session.on(event, NOW) {
                if let session::Command::ShowPage(page) = command {
                    show_page(page, Some(&self.window), &self.sender, cx);
                }
            }
            !self.ends
        }

        fn show_pages(&self, cx: &mut App) {
            self.asked.borrow_mut().push("show_pages");
            let (status, review) = (self.session.status(&SampleClock, NOW), self.session.review(&SampleClock));
            let shows = self.window.1.update(cx, |page, cx| {
                page.show_status(status, cx);
                page.show_review(review, cx);
            });
            shows.expect("the window is there");
        }

        fn key_of(&self, job: &str) -> Option<String> {
            self.asked.borrow_mut().push("key_of");
            self.session.key_of(job, NOW)
        }

        fn its_window(&self) -> Option<&AppWindow> {
            Some(&self.window)
        }
    }

    /// The name and the description of what a screen reader is told has the focus.
    fn in_focus(window: &AppWindow, cx: &mut TestAppContext) -> [String; 2] {
        let mut cx = VisualTestContext::from_window(window.0, cx);
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let tree = cx.update(|window, _| window.debug_a11y_tree_json()).expect("the tree a screen reader is given");
        let tree: Value = serde_json::from_str(&tree).expect("the tree as JSON");
        let aria = &tree["nodes"][tree["gpui_focus"].as_str().expect("something has the focus")]["aria"];
        ["label", "description"].map(|name| aria[name].as_str().unwrap_or_default().to_owned())
    }

    /// Somebody clicks on the message about `job` while the window shows Help, so that it tells of each page that it
    /// shows on the way. Gives whether the app goes on, what was asked of it, and the pages.
    fn clicks(
        job: &str,
        app: &mut Clicked,
        happened: &Receiver<Happened>,
        cx: &mut TestAppContext,
    ) -> (bool, Vec<&'static str>, [Option<Page>; 2]) {
        cx.update(|cx| show_page(Page::Help, Some(&app.window), &app.sender, cx));
        while page_told(happened).is_some() {}
        let goes_on = cx.update(|cx| lead_to_the_disc(job.into(), app, cx));
        (goes_on, app.asked.take(), [page_told(happened), page_told(happened)])
    }

    /// The session hears of the click first and says which page is to be shown. Only then the page is made anew, since
    /// the entry can be one that the window has not shown yet, and at last the window leads there.
    #[gpui_kit::test]
    async fn a_click_goes_where_the_session_says(cx: &mut TestAppContext) {
        let (sender, happened) = async_channel::unbounded();
        let window = window(&sender, cx).await;
        let mut app = Clicked { session: samples::session(), window, sender, ends: false, asked: RefCell::default() };
        let entries = app.session.status(&SampleClock, NOW).cards.into_iter().flat_map(|card| match card.body {
            lazymkv_app_model::status::Body::Entries { entries, .. } => entries,
            _ => Vec::new(),
        });
        let failed = entries.into_iter().find(|entry| entry.key == "lighthouse").expect("a disc that failed");
        let in_order = vec!["tell", "show_pages", "key_of"];
        // It could not be copied and asks nothing. The window has not heard of that yet.
        let told = clicks("lighthouse", &mut app, &happened, cx);
        assert_eq!(told, (true, in_order.clone(), [Some(Page::Status), None]));
        assert_eq!(in_focus(&app.window, cx), [failed.title, failed.said]);
        // It waits with a question. The status page, which has an entry for it too, is not shown on the way.
        let told = clicks("kettles", &mut app, &happened, cx);
        assert_eq!(told, (true, in_order, [Some(Page::Review), None]));
        // The app ends, and nothing is led anywhere.
        app.ends = true;
        for job in ["lighthouse", "kettles"] {
            let (goes_on, asked, _) = clicks(job, &mut app, &happened, cx);
            assert_eq!((goes_on, asked), (false, vec!["tell"]), "{job}");
        }
    }

    /// The word of the status page comes when a message has opened a disc's page already.
    #[gpui_kit::test]
    async fn the_word_of_a_page_that_is_gone_is_not_told(cx: &mut TestAppContext) {
        let (sender, _happened) = async_channel::unbounded();
        let window = window(&sender, cx).await;
        let counts = |told| cx.update(|cx| is_still_shown(told, Some(&window), cx));
        assert!(counts(Page::Status) && !counts(Page::Review));
        cx.update(|cx| show_page(Page::Review, Some(&window), &sender, cx));
        assert!(counts(Page::Review) && !counts(Page::Status));
        // The window is gone, and with it the page.
        assert!(cx.update(|cx| is_still_shown(Page::Status, None, cx)));
    }

    /// Another app that has the names is no failure, so nothing is said.
    #[test]
    fn only_a_failure_to_take_the_names_is_said() {
        assert_eq!(why_not(InstanceRefusal::Running), None);
        assert_eq!(why_not(InstanceRefusal::NameTaken).as_deref(), Some(words::NAME_TAKEN));
        let refused = why_not(InstanceRefusal::Os(std::io::Error::other("a reason"))).expect("a sentence");
        assert_eq!(refused, words::with_detail(words::CANNOT_START, "a reason"));
    }
}
