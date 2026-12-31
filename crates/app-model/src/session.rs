//! The app's side of its connection to the engine, as one plain value (Ruling SP-E46): what follows from each thing
//! that happens, for all of `Linker`, `Picture`, `Asks`, `Reviews` and `Messages` together. No thread, no clock and no
//! Windows call is here: the caller feeds the events with the time and carries out the commands, as with `Shell`.
//!
//! Three rules hold the parts together. What the engine tells counts only while the link is `Link::Live`. A press, and
//! a Yes to a question, count only while the page has their button (SP-E38). And every answer belongs to one request:
//! the numbers come from one source for the app's whole life, so one of an earlier connection fits nothing.
//!
//! Events and commands can hold titles, paths and what somebody typed, so none is written into a log.

use std::collections::BTreeMap;
use std::fmt;
use std::mem::discriminant;
use std::time::Duration;

use lazymkv_core::ipc::{ClientKind, JobSummary, StopReason};
use lazymkv_core::VERSION;
use lazymkv_platform::{RunError, TrayMessage, TrayView};
use serde_json::{json, Value};

use crate::asks::{Asks, Do};
use crate::icon::tray_view;
use crate::incoming::{Incoming, Refused};
use crate::link::{Heard, Link, LinkCommand, LinkEvent, Linker};
use crate::messages::{Messages, WAIT_MS};
use crate::pages::Page;
use crate::picture::{asks, Picture};
use crate::pipe::{Ids, Pipe, PipeEvent};
use crate::review::{Banner, Did, Ended, ReviewPage, Reviews, Wants};
use crate::starts::Starts;
use crate::status::{disc_of, key_of, status, NoTime, Press, Status};
use crate::times::Clock;

/// How long until the next tick while the link is not `Link::Live`, or somebody looks at the times on the page.
const SOON: Duration = Duration::from_secs(1);
/// How long otherwise.
const LATER: Duration = Duration::from_secs(5);
/// How long the end of the app waits for the engine's answer to `ui_quit` (SP-R6, SP-E64).
const LAST_ANSWER: Duration = Duration::from_secs(2);

/// What happened. Its `Debug` leaves out the job of [`Event::OpenReview`]; the other parts have texts of their own.
#[derive(Clone, PartialEq)]
pub enum Event {
    /// Something at the pipe.
    Pipe(PipeEvent),
    /// What came of a [`Command::Link`]: `EngineRun`, `Task`, `Repaired`, `Refusal` or `AppRun`. One must follow each
    /// of those commands, also when its work could not begin.
    Answered(LinkEvent),
    /// The user pressed a button of the status page.
    Pressed(Press),
    /// The way to the questions about the disc of this job, as for a click on a message about it. A movie's page opens,
    /// and the text window for a show. If the disc asks nothing at this moment, it is the status page. The window has
    /// to be there before this. "Answer" on the status page does the same.
    OpenReview(String),
    /// What the user did on the page about a disc, or what became of a [`Wants::OpenVideo`] or a
    /// [`Wants::ShowInFolder`]. One [`Did::Opened`] must follow each of those two.
    Review(Did),
    /// The window shows this page now (RP-R17). It may say the same again, but not of a page that it has left since
    /// then. Where there is no window for [`Page::Review`], [`Page::Status`] is told.
    PageShown(Page),
    /// The box with the question about this press is gone; true is a Yes. One must follow each [`Do::Ask`], with false
    /// when the box could not be shown.
    Confirmed(Press, bool),
    /// Whether the window is open now. It may say the same again.
    Window(bool),
    /// The user wants the app to end.
    Close,
    /// The time of [`Command::TimeUpIn`] is over.
    TimeUp,
    /// The time of [`Command::MessagesDueIn`] is over.
    MessagesDue,
    /// The time of [`Command::TickIn`] is over. The first event of all is one too: the app then looks for the engine.
    Tick,
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Pipe(event) => f.debug_tuple("Pipe").field(event).finish(),
            Event::Answered(answer) => f.debug_tuple("Answered").field(answer).finish(),
            Event::Pressed(press) => f.debug_tuple("Pressed").field(press).finish(),
            Event::OpenReview(_) => f.write_str("OpenReview"),
            Event::Review(did) => f.debug_tuple("Review").field(did).finish(),
            Event::PageShown(page) => f.debug_tuple("PageShown").field(page).finish(),
            Event::Confirmed(about, yes) => f.debug_tuple("Confirmed").field(about).field(yes).finish(),
            Event::Window(open) => f.debug_tuple("Window").field(open).finish(),
            Event::Close => f.write_str("Close"),
            Event::TimeUp => f.write_str("TimeUp"),
            Event::MessagesDue => f.write_str("MessagesDue"),
            Event::Tick => f.write_str("Tick"),
        }
    }
}

/// What the caller is to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Do what the connection needs. Never `SayHello`, `AskRestart` or `EndApp`: those come as [`Do::Send`] and
    /// [`Command::End`].
    Link(LinkCommand),
    /// Do what a press needs, or send a request of the connection. Never `CopiesAgain`, `TriesAgain` or `Checked`,
    /// which only the page needs.
    Do(Do),
    /// Do what the page about a disc wants. Never `Send`, `OpenSheet` or `Leave`: those come as [`Do::Send`],
    /// [`Do::Open`] and [`Command::ShowPage`].
    Review(Wants),
    /// Show this page in the window.
    ShowPage(Page),
    /// Take the app's names back, which `RunApp` let go (SP-E61).
    TakeNamesBack,
    /// Give [`Event::Tick`] after this time. There is one timer: this takes the place of the one that runs.
    TickIn(Duration),
    /// Give [`Event::TimeUp`] after this time. No tick is needed any more.
    TimeUpIn(Duration),
    /// Show this message from the icon.
    Message(TrayMessage),
    /// Give [`Event::MessagesDue`] after this time. This timer runs beside the one of the ticks, and it is over before
    /// there is another.
    MessagesDueIn(Duration),
    /// Write this into the log. It is the name of a state and nothing else.
    Log(&'static str),
    /// End the app now.
    End,
}

impl Command {
    /// Carries this out when it is for `pipe`. Any other command is given back.
    pub fn at_pipe(self, pipe: &Pipe) -> Option<Command> {
        match self {
            Command::Link(LinkCommand::Connect) => pipe.connect(),
            Command::Link(LinkCommand::Disconnect) => pipe.disconnect(),
            Command::Do(Do::Send { id, kind, payload }) => pipe.send(kind, id, payload),
            other => return Some(other),
        }
        None
    }
}

/// How far the end of the app is.
#[derive(Debug)]
enum End {
    /// Nobody wants it.
    NotAsked,
    /// The engine was told with the `ui_quit` of this number.
    Told(u64),
    /// [`Command::End`] was given.
    Over,
}

/// The connection to the engine, all that the page shows of it, and the messages that Windows is to show.
#[derive(Debug)]
pub struct Session {
    linker: Linker,
    picture: Picture,
    asks: Asks,
    /// The conversations about the discs.
    reviews: Reviews,
    /// The disc whose conversation is open and whose page is not: it looks like a show's, and only the document that is
    /// on its way says whether it is one (RP-E58). The status page stays until then.
    looks_at: Option<String>,
    /// The videos and folders that they had opened.
    starts: Starts,
    /// What the status page says at its top: until another page is shown, the window is closed, something else is to be
    /// said there, or its disc asks something again (RP-R17, RP-E56). No press on that page takes it away, or all below
    /// it would jump up under the mouse.
    ended: Option<Ended>,
    /// For all requests of the app's whole life.
    ids: Ids,
    /// The app has said `hello` on the pipe that is open, so the engine there can know of it.
    greeted: bool,
    /// The number of the last request that the engine restart.
    restart: Option<u64>,
    /// The boxes on the screen by the press that each is about, and the question that its answer counts for: the last
    /// one about that press, also when the box is older (SP-E59).
    boxes: BTreeMap<Press, u64>,
    window_open: bool,
    /// How long the timer of the next tick was told to wait. None once it is over.
    timer: Option<Duration>,
    messages: Messages,
    /// Whether the timer of the messages runs.
    messages_timer: bool,
    end: End,
}

impl Default for Session {
    fn default() -> Session {
        Session {
            linker: Linker::new(VERSION),
            picture: Picture::new(),
            asks: Asks::new(),
            reviews: Reviews::default(),
            looks_at: None,
            starts: Starts::default(),
            ended: None,
            ids: Ids::new(),
            greeted: false,
            restart: None,
            boxes: BTreeMap::new(),
            window_open: false,
            timer: None,
            messages: Messages::new(),
            messages_timer: false,
            end: End::NotAsked,
        }
    }
}

impl Session {
    /// A session that has not looked for the engine yet.
    pub fn new() -> Session {
        Session::default()
    }

    /// The status page as it is at `now_unix`.
    pub fn status(&self, clock: &dyn Clock, now_unix: u64) -> Status {
        let mut pending = self.asks.pending().clone();
        pending.extend(self.linker.waiting().map(Press::Link));
        pending.extend(self.looks_at.clone().map(Press::Answer));
        let status = status(self.linker.link(), &self.picture, &pending, clock, now_unix);
        Status { banner: self.banner(), ..status }
    }

    /// The banner as it is now. The next disc is looked up each time: somebody can answer one elsewhere, and without
    /// the engine nothing is known of any. Its button waits as the one in its card does.
    fn banner(&self) -> Option<Banner> {
        let Ended { job, text } = self.ended.clone()?;
        let is_live = *self.linker.link() == Link::Live;
        let mut next = if is_live { self.reviews.next_disc(&job, &jobs_of(&self.picture)) } else { None };
        if let Some(next) = &mut next {
            next.waits = self.looks_at.as_ref() == Some(&next.job);
        }
        Some(Banner { text, next })
    }

    /// The page about a disc as it is now. None while none is open.
    pub fn review(&self, clock: &dyn Clock) -> Option<ReviewPage> {
        self.reviews.page(self.linker.link(), clock).filter(|_| self.looks_at.is_none())
    }

    /// The icon beside the clock at that moment. Before the first event it says that the app looks for the engine.
    pub fn tray(&self, clock: &dyn Clock, now_unix: u64) -> TrayView {
        tray_view(self.linker.link(), &self.picture, clock, now_unix)
    }

    /// The key of what the page has of `job` at that moment, None when it has nothing of it.
    pub fn key_of(&self, job: &str, now_unix: u64) -> Option<String> {
        // No key depends on how a time is written.
        key_of(job, &self.status(&NoTime, now_unix), &self.picture)
    }

    /// What there is to do after `event`, which came at `now_unix`, in this order. Nothing after [`Command::End`].
    pub fn on(&mut self, event: Event, now_unix: u64) -> Vec<Command> {
        match self.end {
            End::NotAsked => {}
            End::Told(quit) => return if ends_the_wait(&event, quit) { self.over() } else { Vec::new() },
            End::Over => return Vec::new(),
        }
        let mut commands = match event {
            Event::Pipe(PipeEvent::Connected) => self.link(LinkEvent::Connected, now_unix),
            Event::Pipe(PipeEvent::NoConnection(error)) => self.link(LinkEvent::NoConnection(error), now_unix),
            Event::Pipe(PipeEvent::Came(incoming)) => self.came(incoming, now_unix),
            Event::Pipe(PipeEvent::Lost) => {
                self.greeted = false;
                self.picture.forget();
                self.asks.lost();
                self.link(LinkEvent::Lost, now_unix)
            }
            Event::Answered(answer) => {
                // The link does not listen in every state, and the names are needed in all of them.
                let back = matches!(answer, LinkEvent::AppRun(Err(_))).then_some(Command::TakeNamesBack);
                back.into_iter().chain(self.link(answer, now_unix)).collect()
            }
            Event::Pressed(press) => self.pressed(press, now_unix),
            Event::Confirmed(about, yes) => self.confirmed(about, yes, now_unix),
            Event::OpenReview(job) => self.open_review(&job, now_unix),
            Event::Review(did) => self.reviewed(did, now_unix),
            Event::PageShown(page) => self.page_shown(page),
            Event::Window(open) => {
                // It says so again and again, also while the window opens for a disc.
                if self.window_open && !open {
                    self.reviews.hide();
                    self.ended = None;
                }
                self.window_open = open;
                Vec::new()
            }
            Event::Close => self.close(),
            Event::TimeUp => Vec::new(),
            Event::MessagesDue => {
                self.messages_timer = false;
                self.messages.due(in_ms(now_unix)).into_iter().map(Command::Message).collect()
            }
            Event::Tick => {
                self.timer = None;
                let wants = self.reviews.tick(now_unix, &mut self.ids);
                self.for_review(wants, now_unix).into_iter().chain(self.link(LinkEvent::Tick, now_unix)).collect()
            }
        };
        if matches!(self.end, End::NotAsked) {
            commands.extend(self.ends_the_look());
            self.ends_the_line();
            commands.extend(self.next_message(now_unix));
            commands.extend(self.next_tick());
        }
        commands
    }

    /// Hands `event` to the link, and gives what follows from it.
    fn link(&mut self, event: LinkEvent, now_unix: u64) -> Vec<Command> {
        let before = self.linker.link().clone();
        let asked = self.linker.on(event, now_unix);
        // Whatever ended the connection: no answer comes any more.
        if before == Link::Live && *self.linker.link() != Link::Live {
            self.reviews.lost();
            if self.looks_at.is_some() {
                // Its document does not come any more, and no page is to open by itself with the next connection.
                self.reviews.hide();
            }
        }
        let changed = log_name(&before, self.linker.link()).map(Command::Log);
        changed.into_iter().chain(asked.into_iter().map(|command| self.for_link(command))).collect()
    }

    fn for_link(&mut self, command: LinkCommand) -> Command {
        match command {
            LinkCommand::SayHello => {
                self.greeted = true;
                self.request("hello", json!({ "client": ClientKind::App, "version": VERSION })).1
            }
            LinkCommand::Disconnect => {
                self.greeted = false;
                Command::Link(command)
            }
            LinkCommand::AskRestart => {
                let (id, request) = self.request("shutdown", json!({ "force": false, "reason": StopReason::Restart }));
                self.restart = Some(id);
                request
            }
            LinkCommand::EndApp => {
                self.end = End::Over;
                Command::End
            }
            other => Command::Link(other),
        }
    }

    /// A request of the connection itself, and its number.
    fn request(&mut self, kind: &'static str, payload: Value) -> (u64, Command) {
        let id = self.ids.next();
        (id, Command::Do(Do::Send { id, kind, payload }))
    }

    fn came(&mut self, incoming: Incoming, now_unix: u64) -> Vec<Command> {
        let heard = match incoming {
            Incoming::Answer { id, result } => return self.answered(id, result, now_unix),
            Incoming::Snapshot(_) => Some(Heard::Snapshot),
            Incoming::OtherVersion { ref version, same_protocol, working } => {
                Some(Heard::OtherVersion { version: version.clone(), same_protocol, working })
            }
            Incoming::Stopping(reason) => Some(Heard::Stopping(reason)),
            _ => None,
        };
        // The link first: a snapshot is what makes it live. The one of a connection that the link gave up does not.
        let mut commands = heard.map_or_else(Vec::new, |heard| self.link(LinkEvent::Came(heard), now_unix));
        if *self.linker.link() == Link::Live {
            match &incoming {
                Incoming::Notice(notice) => {
                    // The snapshot, with the settings in it, is what the engine sends first. So they are known here,
                    // also for the messages it kept for the app and sends after the answer to hello.
                    let overview = self.picture.overview();
                    let windows_on = overview.is_some_and(|overview| overview.settings.messages.windows);
                    let misses_disc = notice.job_id.as_deref().is_some_and(|job| self.picture.misses_disc(job));
                    self.messages.take(notice, windows_on, misses_disc, in_ms(now_unix));
                }
                Incoming::Job(update) if !asks(&update.summary) => self.messages.answered(&update.summary.id),
                Incoming::Snapshot(snapshot) => self.messages.compare(&snapshot.jobs),
                _ => {}
            }
            let wants = match &incoming {
                Incoming::Job(update) => self.reviews.told(&update.summary, &mut self.ids),
                // Not those of the picture, which does not keep a job whose copy is deleted.
                Incoming::Snapshot(snapshot) => {
                    self.reviews.connected(&snapshot.jobs.iter().collect::<Vec<_>>(), &mut self.ids)
                }
                _ => Vec::new(),
            };
            self.picture.take(incoming, now_unix);
            commands.extend(self.for_review(wants, now_unix));
        }
        commands
    }

    fn answered(&mut self, id: u64, result: Result<Value, Refused>, now_unix: u64) -> Vec<Command> {
        if self.restart == Some(id) {
            return self.link(LinkEvent::RestartAnswer(result.map(|_| ()).map_err(|refused| refused.message)), now_unix);
        }
        if let Some(wants) = self.reviews.answered(id, &result, now_unix, &mut self.ids) {
            return self.for_review(wants, now_unix);
        }
        let asked = self.asks.answered(id, result);
        self.for_page(asked)
    }

    fn pressed(&mut self, press: Press, now_unix: u64) -> Vec<Command> {
        if !self.offers(&press, now_unix) {
            return Vec::new();
        }
        match press {
            Press::Link(press) => return self.link(LinkEvent::Pressed(press), now_unix),
            Press::Answer(job) => return self.open_review(&job, now_unix),
            _ => {}
        }
        let disc = disc_of(&press, &self.picture);
        let asked = self.asks.press(press, &disc, &mut self.ids, now_unix);
        self.for_page(asked)
    }

    fn confirmed(&mut self, about: Press, yes: bool, now_unix: u64) -> Vec<Command> {
        let Some(id) = self.boxes.remove(&about) else { return Vec::new() };
        let yes = yes && self.offers(&about, now_unix);
        let asked = self.asks.confirmed(id, yes, &mut self.ids);
        self.for_page(asked)
    }

    fn open_review(&mut self, job: &str, now_unix: u64) -> Vec<Command> {
        if self.reviews.stays_open(job) {
            return vec![Command::ShowPage(self.page_of_the_disc())];
        }
        let is_live = *self.linker.link() == Link::Live;
        let Some(known) = self.picture.jobs().find(|known| is_live && known.summary.id == job) else {
            self.reviews.hide();
            // Without the engine nobody can be asked. What the app had of this disc is still there to be read.
            let opens = !is_live && self.reviews.opens_again(job);
            return vec![Command::ShowPage(if opens { Page::Review } else { Page::Status })];
        };
        let disc = disc_of(&Press::Answer(job.to_string()), &self.picture);
        let looks_like_a_show = disc.show;
        let wants = self.reviews.open(&known.summary, disc, &mut self.ids);
        if !self.reviews.is_shown() {
            // It asks nothing.
            return self.for_review(wants, now_unix);
        }
        self.looks_at = (looks_like_a_show && self.reviews.waits()).then(|| job.to_string());
        let mut commands = vec![Command::ShowPage(self.page_of_the_disc())];
        commands.extend(self.for_review(wants, now_unix));
        commands
    }

    /// The page that the window shows while the conversation that is open goes on.
    fn page_of_the_disc(&self) -> Page {
        if self.looks_at.is_some() { Page::Status } else { Page::Review }
    }

    /// Ends the look at a disc that looks like a show's. If its document says that it is none, or does not come, the
    /// page opens: it asks, or says what went wrong. For a show the text window is on its way already. And if the user
    /// went on to something else, nothing opens.
    fn ends_the_look(&mut self) -> Option<Command> {
        let is_open = self.reviews.is_about(self.looks_at.as_ref()?);
        if is_open && self.reviews.waits() {
            return None;
        }
        self.looks_at = None;
        is_open.then_some(Command::ShowPage(Page::Review))
    }

    fn reviewed(&mut self, did: Did, now_unix: u64) -> Vec<Command> {
        match &did {
            // As with the status page: a press that comes late can be for a button that is gone (RP-E3).
            Did::Pressed { press, .. } if !self.review(&NoTime).is_some_and(|page| page.offers(press)) => {
                return Vec::new();
            }
            Did::Opened { id, went, .. } if !self.starts.ended(*id, *went, now_unix) => return Vec::new(),
            _ => {}
        }
        let mut wants = self.reviews.on(did, &mut self.ids);
        wants.retain(|wants| self.starts.begins(wants, now_unix));
        self.for_review(wants, now_unix)
    }

    /// A conversation whose page is not shown goes on when its page is opened again (RP-R1), and changes no page.
    fn page_shown(&mut self, page: Page) -> Vec<Command> {
        let goes_on = self.reviews.is_shown() && page == self.page_of_the_disc();
        if page == Page::Review && !goes_on {
            // The conversation ended before the window had its page.
            return vec![Command::ShowPage(Page::Status)];
        }
        if !goes_on {
            self.reviews.hide();
        }
        if page != Page::Status {
            self.ended = None;
        }
        Vec::new()
    }

    /// Lets go of what the status page says at its top once the engine lists that disc with a question. That lazymkv
    /// goes on with it is not true then, and is over also when somebody answers that one elsewhere (RP-E56). The engine
    /// tells of a disc before it answers a request about it, so the line about answers that were just taken stays.
    fn ends_the_line(&mut self) {
        let is_listed = |job: &str| self.picture.jobs().any(|known| known.summary.id == job && asks(&known.summary));
        self.ended.take_if(|ended| is_listed(&ended.job));
    }

    /// Whether the page has a button for `press` at this moment (SP-E38). No button depends on how a time is written.
    fn offers(&self, press: &Press, now_unix: u64) -> bool {
        self.status(&NoTime, now_unix).offers(press)
    }

    /// What is left for the caller of what `Asks` wants.
    fn for_page(&mut self, asked: Vec<Do>) -> Vec<Command> {
        let mut commands = Vec::new();
        for todo in asked {
            match &todo {
                Do::CopiesAgain(job) => {
                    self.picture.copy_again_asked(job);
                    continue;
                }
                Do::TriesAgain(job) => {
                    self.picture.tries_again(job);
                    continue;
                }
                Do::Checked => {
                    self.picture.check_ended();
                    continue;
                }
                // The box that stands asks the same, and its answer counts for this question.
                Do::Ask { id, about, .. } if self.boxes.insert(about.clone(), *id).is_some() => continue,
                _ => {}
            }
            commands.push(Command::Do(todo));
        }
        commands
    }

    /// What is left for the caller of what the pages about the discs want.
    fn for_review(&mut self, wants: Vec<Wants>, now_unix: u64) -> Vec<Command> {
        let command = |want| match want {
            Wants::Send { id, kind, payload } => Some(Command::Do(Do::Send { id, kind, payload })),
            Wants::OpenSheet(job) => self.asks.opens_sheet(&job, now_unix).map(Command::Do),
            Wants::Leave(ended) => {
                // Without a word of its own it leaves the line about the disc before, if that is still there.
                if ended.is_some() {
                    self.ended = ended;
                }
                Some(Command::ShowPage(Page::Status))
            }
            other => Some(Command::Review(other)),
        };
        wants.into_iter().filter_map(command).collect()
    }

    /// An engine that has the app's hello starts it again when it goes without a word, so it hears that the user wants
    /// this end, whatever the link says (SP-E64). Without such an engine nobody has to know.
    fn close(&mut self) -> Vec<Command> {
        if !self.greeted {
            return self.over();
        }
        let (id, quit) = self.request("ui_quit", json!({}));
        self.end = End::Told(id);
        vec![quit, Command::TimeUpIn(LAST_ANSWER)]
    }

    fn over(&mut self) -> Vec<Command> {
        self.end = End::Over;
        vec![Command::End]
    }

    /// Sets the timer of the messages while one waits and none runs. The next message is then due when it is over, or
    /// later. No wait is longer than that of a message that has just come, whatever the PC's clock does.
    fn next_message(&mut self, now_unix: u64) -> Option<Command> {
        let due = self.messages.next_due().filter(|_| !self.messages_timer)?;
        self.messages_timer = true;
        let wait = due.saturating_sub(in_ms(now_unix)).min(WAIT_MS);
        Some(Command::MessagesDueIn(Duration::from_millis(wait)))
    }

    /// Sets the timer again when it is over, or when the next tick has to come sooner than it was told. One timer and
    /// one tick for each time it is over: so there is never a burst, whatever the PC's clock does.
    fn next_tick(&mut self) -> Option<Command> {
        let soon = *self.linker.link() != Link::Live || self.window_open;
        let wait = if soon { SOON } else { LATER };
        if self.timer.is_some_and(|timer| timer <= wait) {
            return None;
        }
        self.timer = Some(wait);
        Some(Command::TickIn(wait))
    }
}

/// What the engine told of its jobs last.
fn jobs_of(picture: &Picture) -> Vec<&JobSummary> {
    picture.jobs().map(|job| &job.summary).collect()
}

/// `unix` in milliseconds.
fn in_ms(unix: u64) -> u64 {
    unix.saturating_mul(1000)
}

/// Whether nothing more is to be waited for after the `ui_quit` of the number `quit`: its answer is there, whatever it
/// says, or none comes any more.
fn ends_the_wait(event: &Event, quit: u64) -> bool {
    match event {
        Event::Pipe(PipeEvent::Came(Incoming::Answer { id, .. })) => *id == quit,
        Event::Pipe(PipeEvent::Lost) | Event::TimeUp => true,
        _ => false,
    }
}

/// What the log calls the change of the link from `before` to `after`. None for one that the last line tells of
/// already, and for the few seconds before an update, after which the app ends.
fn log_name(before: &Link, after: &Link) -> Option<&'static str> {
    if discriminant(before) == discriminant(after) {
        return None;
    }
    match after {
        Link::Live => Some("connected"),
        Link::OtherVersion { .. } => Some("other version"),
        Link::NotRunning { .. } | Link::DidNotStart { .. } => Some("not running"),
        Link::Looking | Link::Starting if matches!(before, Link::Live | Link::OtherVersion { .. }) => Some("lost"),
        Link::Looking | Link::Starting | Link::Unreachable | Link::Updating => None,
    }
}

/// The answer to `command` when its work could not even begin, as without a thread. The empty reason in it is not
/// shown. None for a command that somebody else answers or nobody does.
pub fn answer_without_work(command: LinkCommand) -> Option<LinkEvent> {
    let not_run = || Err(RunError::Failed(String::new()));
    match command {
        LinkCommand::RunEngine => Some(LinkEvent::EngineRun(not_run())),
        LinkCommand::RunApp => Some(LinkEvent::AppRun(not_run())),
        LinkCommand::LookAtTask => Some(LinkEvent::Task(Err(String::new()))),
        LinkCommand::Repair => Some(LinkEvent::Repaired(Err(String::new()))),
        LinkCommand::ReadRefusal => Some(LinkEvent::Refusal(None)),
        LinkCommand::Connect
        | LinkCommand::Disconnect
        | LinkCommand::SayHello
        | LinkCommand::AskRestart
        | LinkCommand::EndApp => None,
    }
}

#[cfg(test)]
mod tests {
    use lazymkv_core::check_text::CheckCode;
    use lazymkv_core::ipc::{
        parse_request, DiscPlace, DiscWaiting, DriveState, Envelope, JobSummary, JobUpdate, Notification, Overview,
        Plain, Progress, Request, SelfTest, Snapshot, PROTOCOL_VERSION,
    };
    use lazymkv_core::job::{FailureClass, Held, NotifyEvent, State, WaitReason};
    use lazymkv_core::keep::Key;
    use lazymkv_core::refusal::RefusalCode;
    use lazymkv_core::review::ReviewReason;
    use lazymkv_core::review_doc::{ReviewDoc, ReviewWith, FOLDER_ID, IDENTITY_ID};
    use lazymkv_core::review_flow::DAMAGE_ID;
    use lazymkv_platform::{ConnectError, TaskState, TrayEvent, TrayIcon};

    use super::*;
    use crate::link::LinkPress;
    use crate::review::samples::{document, held, FILES};
    use crate::review::{self, NextDisc};
    use crate::samples::{
        self, all_well, at, drive, failed, filed, job, lighthouse, with_disc, SampleClock, E, HARBOUR, KETTLES, LABEL,
        LIGHTHOUSE,
    };
    use crate::shell::{self, Shell};
    use crate::status::{news, Body, Entry};
    use crate::words;

    /// A session and the time.
    struct App {
        session: Session,
        now: u64,
    }

    impl App {
        /// The app starts at 7:00 PM and looks for the engine.
        fn starts() -> App {
            let mut app = App { session: Session::new(), now: at(19, 0) };
            app.on(Event::Tick);
            app
        }

        /// The app is connected to an engine that knows of `jobs`.
        fn connected(overview: Overview, jobs: Vec<JobSummary>) -> App {
            let mut app = App::starts();
            app.connects(overview, jobs);
            app
        }

        /// The same, while the disc of the lighthouse is copied.
        fn copying() -> App {
            App::connected(with_the_disc_in(), vec![with_disc(lighthouse(at(18, 50), State::Ripping))])
        }

        /// The app is connected to an engine of another version, which has no work.
        fn beside(engine: Option<&str>) -> App {
            let mut app = App::starts();
            app.on(Event::Pipe(PipeEvent::Connected));
            app.came(other_version(engine));
            app
        }

        /// The window is open, and the engine holds a disc for each of `docs`. No page about a disc was opened.
        fn holding(docs: &[ReviewDoc]) -> App {
            let mut app = App::connected(all_well(), docs.iter().map(held).collect());
            assert_eq!(app.on(Event::Window(true)), []);
            app
        }

        /// The same with the page of the first one open, and its document there.
        fn reviewing(docs: &[ReviewDoc]) -> App {
            let mut app = App::holding(docs);
            app.opens(&docs[0]);
            app
        }

        /// Something happens a second after the last thing.
        fn on(&mut self, event: Event) -> Vec<Command> {
            self.now += 1;
            self.session.on(event, self.now)
        }

        fn came(&mut self, incoming: Incoming) -> Vec<Command> {
            self.on(Event::Pipe(PipeEvent::Came(incoming)))
        }

        fn connects(&mut self, overview: Overview, jobs: Vec<JobSummary>) -> Vec<Command> {
            self.on(Event::Pipe(PipeEvent::Connected));
            self.came(Incoming::Snapshot(Box::new(Snapshot { jobs, overview })))
        }

        fn job(&mut self, job: JobSummary) -> Vec<Command> {
            self.came(changed(job))
        }

        fn lost(&mut self) -> Vec<Command> {
            self.on(Event::Pipe(PipeEvent::Lost))
        }

        /// The engine says why it stops, and goes.
        fn stops(&mut self, reason: StopReason) -> Vec<Command> {
            self.came(Incoming::Stopping(reason));
            self.lost()
        }

        fn page(&self) -> Status {
            self.session.status(&SampleClock, self.now)
        }

        fn shows(&self, text: &str) -> bool {
            format!("{:?}", self.page()).contains(text)
        }

        /// The page about a disc.
        fn review(&self) -> Option<ReviewPage> {
            self.session.review(&SampleClock)
        }

        /// "Answer" for the disc of `doc`, and the engine sends that.
        fn opens(&mut self, doc: &ReviewDoc) {
            let commands = self.on(Event::OpenReview(doc.job.clone()));
            let [Command::ShowPage(Page::Review), request] = &commands[..] else { panic!("{commands:?}") };
            assert_eq!(self.on(Event::PageShown(Page::Review)), []);
            let (id, asked) = sent(request);
            assert!(matches!(asked, Request::Review { job, .. } if job == doc.job));
            assert_eq!(self.came(answer(id, Ok(json!(doc)))), []);
        }

        /// A press on the page about a disc as it is now.
        fn does(&mut self, press: review::Press) -> Vec<Command> {
            let page = self.review().expect("the page is open").number;
            self.on(Event::Review(Did::Pressed { page, press }))
        }

        /// The answers of the page about a disc go out, and the engine takes them. It tells of the disc before that.
        fn answers(&mut self) -> Vec<Command> {
            let commands = self.does(review::Press::Send);
            let [request] = &commands[..] else { panic!("one request, not {commands:?}") };
            let (id, request) = sent(request);
            let Request::ReviewAction { job, .. } = request else { panic!("the answers, not {request:?}") };
            let of_it = self.session.picture.jobs().find(|known| known.summary.id == job);
            let summary = of_it.expect("the engine lists it").summary.clone();
            assert_eq!(self.job(JobSummary { answered: true, ..summary }), []);
            self.came(answer(id, Ok(Value::Null)))
        }

        /// What the button for `press` says and whether it waits, when the page has it.
        fn button(&self, press: &Press) -> Option<(&'static str, bool)> {
            let page = self.page();
            let mut buttons = page.cards.iter().filter_map(|card| card.body.button());
            buttons.find(|button| button.press == *press).map(|button| (button.label, button.waits))
        }

        /// What waits for the user under this key.
        fn entry(&self, key: &str) -> Option<Entry> {
            let entries = self.page().cards.into_iter().flat_map(|card| match card.body {
                Body::Entries { entries, .. } => entries,
                _ => Vec::new(),
            });
            entries.into_iter().find(|entry| entry.key == key)
        }

        /// Presses a button that is on the page and sends one request, and gives its number.
        fn sends(&mut self, press: Press) -> u64 {
            assert!(self.page().offers(&press), "{press:?}");
            let commands = self.on(Event::Pressed(press));
            let [request] = &commands[..] else { panic!("one request, not {commands:?}") };
            sent(request).0
        }

        /// Presses a button that is on the page and asks a question.
        fn asks(&mut self, press: Press) -> String {
            assert!(self.page().offers(&press), "{press:?}");
            let commands = self.on(Event::Pressed(press));
            let [Command::Do(Do::Ask { question, .. })] = &commands[..] else { panic!("a question, not {commands:?}") };
            question.clone()
        }
    }

    /// An engine that is older than any app. One that does not name its version is (SP-R7).
    const OLDER: Option<&str> = None;
    const NEWER: Option<&str> = Some("99.0.0");

    fn with_the_disc_in() -> Overview {
        Overview { drives: vec![drive(E, DriveState::Disc, Some(LABEL))], ..all_well() }
    }

    fn changed(summary: JobSummary) -> Incoming {
        Incoming::Job(Box::new(JobUpdate { summary, plan: None, collisions: None }))
    }

    fn other_version(engine: Option<&str>) -> Incoming {
        Incoming::OtherVersion { version: engine.map(str::to_string), same_protocol: true, working: false }
    }

    /// An app at each moment in which an engine at the other end of the pipe has its hello.
    fn greeted() -> [(&'static str, App); 6] {
        let says_hello = || {
            let mut app = App::starts();
            app.on(Event::Pipe(PipeEvent::Connected));
            app
        };
        let mut other_protocol = says_hello();
        other_protocol.came(Incoming::OtherVersion { version: None, same_protocol: false, working: false });
        let mut updating = App::copying();
        updating.came(Incoming::Stopping(StopReason::Update));
        let mut again = App::copying();
        again.lost();
        again.on(Event::Pipe(PipeEvent::Connected));
        [
            ("live", App::copying()),
            ("another version", App::beside(OLDER)),
            ("another protocol", other_protocol),
            ("before the snapshot", says_hello()),
            ("before an update", updating),
            ("after a loss, before the next snapshot", again),
        ]
    }

    /// A message about the disc of the lighthouse, as the engine sends it.
    fn told(event: NotifyEvent, said: &str) -> Incoming {
        Incoming::Notice(Box::new(Notification {
            event,
            job_id: Some("lighthouse".into()),
            fingerprint: None,
            title: Some(LIGHTHOUSE.into()),
            drive: Some(E.into()),
            message: format!("{LIGHTHOUSE}: {said} Type: lazymkvctl"),
            time: at(19, 1),
            plain: Some(Plain { about: LIGHTHOUSE.into(), said: said.into(), details: None }),
        }))
    }

    fn disc_out() -> Incoming {
        told(NotifyEvent::DiscDone, "The disc is out.")
    }

    fn asked() -> Incoming {
        told(NotifyEvent::NeedsReview { reasons: Vec::new() }, "Which movie is it?")
    }

    /// The message about the lighthouse's disc that Windows shows.
    fn message(text: &str) -> Command {
        Command::Message(TrayMessage { title: LIGHTHOUSE.into(), text: text.into(), tag: "lighthouse".into() })
    }

    fn due_in(seconds: u64) -> Command {
        Command::MessagesDueIn(Duration::from_secs(seconds))
    }

    fn copied_before() -> Incoming {
        Incoming::Notice(Box::new(Notification {
            event: NotifyEvent::AlreadyRipped,
            job_id: Some("harbour".into()),
            fingerprint: None,
            title: Some(HARBOUR.into()),
            drive: Some(E.into()),
            message: "This disc was copied before, so it comes out again.".into(),
            time: at(19, 1),
            plain: None,
        }))
    }

    fn answer(id: u64, result: Result<Value, &str>) -> Incoming {
        let refused = |message: &str| Refused { message: message.to_string(), code: None, about: None };
        Incoming::Answer { id, result: result.map_err(refused) }
    }

    /// The number of a request and what the engine reads in it.
    fn sent(command: &Command) -> (u64, Request) {
        let Command::Do(Do::Send { id, kind, payload }) = command else { panic!("a request, not {command:?}") };
        let line = Envelope { v: PROTOCOL_VERSION, kind: kind.to_string(), id: Some(*id), payload: payload.clone() };
        let read = parse_request(&serde_json::to_string(&line).unwrap()).expect("the engine reads it");
        assert_eq!(read.0, Some(*id));
        (*id, read.1)
    }

    fn stop() -> Press {
        Press::Stop("lighthouse".into())
    }

    fn check() -> Press {
        Press::CheckAgain(None)
    }

    fn restart() -> Press {
        Press::Link(LinkPress::Restart)
    }

    /// The job of the second of [`two_discs`], as the engine makes them.
    const OTHER: &str = "0123456789abcdef0123456789abcdef-2";

    /// A disc that asks nothing more, and another one that waits after it.
    fn two_discs() -> [ReviewDoc; 2] {
        [document("nothing-asked"), ReviewDoc { job: OTHER.into(), ..document("unknown") }]
    }

    fn thanks(next: Option<NextDisc>) -> Option<Banner> {
        Some(Banner { text: "Thank you. lazymkv goes on with Seven Quiet Kettles.".into(), next })
    }

    /// What there is to do when the page about a disc opens and its document is not there: the window shows the page,
    /// and the engine is asked. Gives the number of the request, and the disc's job.
    fn asked_of(commands: &[Command]) -> (u64, String) {
        let [Command::ShowPage(Page::Review), request] = commands else { panic!("the page, not {commands:?}") };
        let (id, Request::Review { job, .. }) = sent(request) else { panic!("the document, not {request:?}") };
        (id, job)
    }

    /// The same for a disc that looks like a show's: the status page stays until its document is there.
    fn looks_at(commands: &[Command]) -> u64 {
        let [Command::ShowPage(Page::Status), request] = commands else { panic!("the status, not {commands:?}") };
        let (id, Request::Review { .. }) = sent(request) else { panic!("the document, not {request:?}") };
        id
    }

    /// The text window with the questions about `job`.
    fn text_window(job: &str) -> Command {
        Command::Do(Do::Open(vec!["review".into(), job.into()]))
    }

    /// The second of [`two_discs`].
    fn the_other() -> Option<NextDisc> {
        Some(NextDisc { job: OTHER.into(), title: "the disc \"KETTLES\"".into(), waits: false })
    }

    #[test]
    fn the_app_looks_for_the_engine_at_once() {
        let mut session = Session::new();
        // The tick reaches the connection before anything else follows from it.
        let looks = vec![Command::Link(LinkCommand::Connect), Command::TickIn(SOON)];
        assert_eq!(session.on(Event::Tick, at(19, 0)), looks);
    }

    /// The icon follows every event, also while the window is closed.
    #[test]
    fn the_icon_says_what_the_engine_told_last() {
        let icon = |app: &App| {
            let view = app.session.tray(&SampleClock, app.now);
            (view.icon, view.tooltip)
        };
        let checking = (TrayIcon::Ready, "lazymkv: Checking what your discs are doing".to_string());
        assert_eq!(icon(&App { session: Session::new(), now: 0 }), checking);
        let mut app = App::copying();
        assert_eq!(icon(&app), (TrayIcon::Working, "The Paper Lighthouse: 0%".into()));
        app.job(JobSummary { title: Some(KETTLES.into()), ..lighthouse(app.now, State::Ripping) });
        assert_eq!(icon(&app), (TrayIcon::NeedsYou, "Needs you: Seven Quiet Kettles".into()));
        app.stops(StopReason::Stop);
        assert_eq!(icon(&app), (TrayIcon::CannotWork, "Cannot work: open to see why".into()));
        app.connects(all_well(), Vec::new());
        assert_eq!(icon(&app), (TrayIcon::Ready, "Ready for a disc".into()));
        app.stops(StopReason::Update);
        assert_eq!(icon(&app), (TrayIcon::Ready, "lazymkv is being updated".into()));
    }

    #[test]
    fn it_says_hello_and_then_shows_what_the_engine_has() {
        let mut app = App::starts();
        let hello = app.on(Event::Pipe(PipeEvent::Connected));
        let [hello] = &hello[..] else { panic!("one request, not {hello:?}") };
        assert_eq!(sent(hello).1, Request::Hello { client: ClientKind::App, version: VERSION.into() });
        assert!(!app.page().sign.lit);
        // Hello has an answer like every request, and nothing follows from it.
        assert_eq!(app.came(answer(1, Ok(Value::Null))), []);

        let copied = with_disc(lighthouse(at(18, 50), State::Ripping));
        let snapshot = Snapshot { jobs: vec![copied], overview: with_the_disc_in() };
        assert_eq!(app.came(Incoming::Snapshot(Box::new(snapshot))), [Command::Log("connected")]);
        assert!(app.page().sign.lit && app.shows(LIGHTHOUSE));
    }

    /// Each of these is a line that a real engine sends after its snapshot.
    #[test]
    fn what_the_engine_tells_counts_only_while_the_app_is_connected() {
        let progress = Progress {
            job: "lighthouse".into(),
            step: "RipTitle".into(),
            title: None,
            fraction: 0.5,
            overall: Some(0.5),
            part: None,
            limit_s: None,
        };
        let messages = || {
            vec![
                Incoming::Overview(Box::new(with_the_disc_in())),
                changed(with_disc(lighthouse(at(19, 0), State::Ripping))),
                Incoming::Progress(progress.clone()),
                Incoming::SelfTest(SelfTest { checks: Vec::new(), finished_unix: Some(at(19, 0)) }),
                copied_before(),
            ]
        };
        // Before the snapshot, beside an engine of another version, after a loss, and after an update began.
        let mut early = App::starts();
        early.on(Event::Pipe(PipeEvent::Connected));
        let mut late = App::connected(all_well(), Vec::new());
        late.lost();
        let mut updating = App::connected(all_well(), Vec::new());
        updating.came(Incoming::Stopping(StopReason::Update));
        for mut app in [early, App::beside(NEWER), late, updating] {
            let before = app.session.picture.clone();
            for message in messages() {
                assert_eq!(app.came(message), []);
            }
            assert_eq!(app.session.picture, before);
        }
        let mut live = App::connected(all_well(), Vec::new());
        for message in messages() {
            let before = live.session.picture.clone();
            live.came(message.clone());
            assert_ne!(live.session.picture, before, "{message:?}");
        }
    }

    /// SP-R26: the question comes a second after the disc, and both are one message.
    #[test]
    fn a_message_of_the_engine_is_shown_after_five_seconds() {
        let mut app = App::connected(all_well(), Vec::new());
        assert_eq!(app.came(disc_out()), [due_in(5)]);
        assert_eq!(app.came(asked()), []); // one timer is enough
        app.now += 3;
        assert_eq!(app.on(Event::MessagesDue), [message("The disc is out. Which movie is it?")]);
        assert_eq!(app.on(Event::MessagesDue), []);
        // The next one has its own five seconds.
        assert_eq!(app.came(asked()), [due_in(5)]);
    }

    /// The app's clock has whole seconds, so what comes 4.1 seconds after the first can read as five.
    #[test]
    fn a_text_that_comes_just_before_the_message_is_shown_joins_it() {
        let mut app = App::connected(all_well(), Vec::new());
        app.came(disc_out());
        app.now += 4;
        assert_eq!(app.came(asked()), []);
        // The timer is over in the same second.
        assert_eq!(app.session.on(Event::MessagesDue, app.now), [message("The disc is out. Which movie is it?")]);
    }

    #[test]
    fn a_message_that_came_later_is_shown_later() {
        let mut app = App::connected(all_well(), Vec::new());
        app.came(copied_before());
        app.now += 1;
        assert_eq!(app.came(disc_out()), []);
        app.now += 2;
        let commands = app.on(Event::MessagesDue);
        let [Command::Message(first), next] = &commands[..] else { panic!("{commands:?}") };
        assert_eq!((first.title.as_str(), first.tag.as_str(), next), (HARBOUR, "harbour", &due_in(2)));
        // The timer is a moment early by the PC's clock.
        assert_eq!(app.on(Event::MessagesDue), [due_in(1)]);
        assert_eq!(app.on(Event::MessagesDue), [message("The disc is out.")]);
    }

    /// Whatever the clock says, nobody waits for a message longer than five seconds.
    #[test]
    fn a_clock_that_was_set_back_makes_no_long_wait() {
        let mut app = App::connected(all_well(), Vec::new());
        app.came(disc_out());
        app.now -= 3600;
        assert_eq!(app.on(Event::MessagesDue), [message("The disc is out.")]);
    }

    #[test]
    fn with_windows_messages_switched_off_none_is_shown() {
        let mut off = all_well();
        off.settings.messages.windows = false;
        let mut app = App::connected(off, Vec::new());
        assert_eq!(app.came(disc_out()), []);
        assert_eq!(app.on(Event::MessagesDue), []);
        // The engine says at once that the switch is on.
        app.came(Incoming::Overview(Box::new(all_well())));
        assert_eq!(app.came(asked()), [due_in(5)]);
    }

    /// Of a job that goes on nobody has to know, unless it needs its disc and that is in no drive (SP-E95). The engine
    /// tells of it before it sends the job's new state.
    #[test]
    fn a_job_that_goes_on_is_told_of_only_while_its_disc_is_missing() {
        let waits_for = |state| lighthouse(at(18, 50), State::AwaitingShare { return_to: Box::new(state) });
        let missing = waits_for(State::Ripping);
        let again = "I can go on. Put the disc in again.";
        for (what, job, said, shown) in [
            ("missing", missing.clone(), again, vec![message(again)]),
            ("in", with_disc(missing.clone()), "I am going on again.", vec![]),
            ("in line", JobSummary { disc: Some(DiscPlace::InLine), ..missing }, again, vec![]),
            ("not needed", waits_for(State::Remuxing), "I am going on again.", vec![]),
        ] {
            let mut app = App::connected(all_well(), vec![job]);
            // What the job waited for is no longer true, whatever comes in its place.
            app.came(told(NotifyEvent::Waiting { reason: WaitReason::Share }, "I cannot reach the network share."));
            app.came(told(NotifyEvent::Resumed, said));
            app.now += 5;
            assert_eq!(app.on(Event::MessagesDue), shown, "{what}");
        }
    }

    /// SP-E100: a message is shown some seconds after the engine asked, and would then call somebody to a question that
    /// has its answer.
    #[test]
    fn a_question_that_was_answered_is_not_shown_any_more() {
        let in_work = lighthouse(at(18, 50), State::Inspecting);
        let held = lighthouse(at(18, 50), State::NeedsReview { held: Held::DispositionGate });
        let answered = JobSummary { answered: true, ..held.clone() };
        let goes_on = lighthouse(at(18, 50), State::Remuxing);
        let (out, both) = ("The disc is out.", "The disc is out. Which movie is it?");
        for (what, then, shown) in [
            // The engine tells of the question before it sends the job's new state.
            ("just asked", vec![], both),
            ("still asked", vec![held.clone()], both),
            ("answered", vec![held.clone(), answered.clone()], out),
            ("it goes on", vec![held.clone(), answered.clone(), goes_on.clone()], out),
            ("it goes on at once", vec![held.clone(), goes_on], out),
            // Whoever answered is at the PC, and the page asks again.
            ("the answer could not be saved", vec![held.clone(), answered.clone(), held.clone()], out),
        ] {
            let mut app = App::connected(all_well(), vec![in_work.clone()]);
            app.came(disc_out());
            app.came(asked());
            for job in then {
                app.job(job);
            }
            app.now += 5;
            assert_eq!(app.on(Event::MessagesDue), [message(shown)], "{what}");
        }
        // With nothing else to say there is no message. A later question has one again.
        let mut app = App::connected(all_well(), vec![in_work]);
        app.came(asked());
        app.job(answered);
        app.now += 5;
        assert_eq!(app.on(Event::MessagesDue), []);
        app.came(asked());
        app.job(held);
        app.now += 5;
        assert_eq!(app.on(Event::MessagesDue), [message("Which movie is it?")]);
    }

    /// The app hears nothing of the jobs until it is connected again. The snapshot then says how they are.
    #[test]
    fn what_is_over_when_the_app_is_connected_again_is_not_shown() {
        let held = lighthouse(at(18, 50), State::NeedsReview { held: Held::DispositionGate });
        let answered = JobSummary { answered: true, ..held.clone() };
        let goes_on = || lighthouse(at(18, 50), State::Remuxing);
        let waits = lighthouse(at(18, 50), State::AwaitingSpace { return_to: Box::new(State::Remuxing) });
        let no_room = || told(NotifyEvent::Waiting { reason: WaitReason::Space }, "There is not enough free space.");
        let (out, question) = ("The disc is out.", "The disc is out. Which movie is it?");
        let wait = "The disc is out. There is not enough free space.";
        for (what, said, before, now, shown) in [
            ("still asked", asked(), held.clone(), vec![held.clone()], question),
            ("answered", asked(), held.clone(), vec![answered], out),
            ("the question is over", asked(), held.clone(), vec![goes_on()], out),
            ("its job is gone", asked(), held, vec![], out),
            ("still waits", no_room(), waits.clone(), vec![waits.clone()], wait),
            ("the wait is over", no_room(), waits.clone(), vec![goes_on()], out),
            ("the job that waited is gone", no_room(), waits, vec![], out),
        ] {
            let mut app = App::connected(all_well(), vec![goes_on()]);
            app.came(disc_out());
            app.came(said);
            app.job(before);
            app.lost();
            app.connects(all_well(), now);
            assert_eq!(app.on(Event::MessagesDue), [message(shown)], "{what}");
        }
    }

    /// The engine hands over what it kept for the app after the `ok` of its hello, and the snapshot is always before
    /// that: it is the first thing that the engine sends to anybody.
    #[test]
    fn a_message_that_the_engine_kept_for_the_app_is_shown() {
        let mut app = App::starts();
        app.on(Event::Pipe(PipeEvent::Connected));
        app.came(Incoming::Snapshot(Box::new(Snapshot { jobs: Vec::new(), overview: all_well() })));
        app.came(answer(1, Ok(Value::Null)));
        let said = "lazymkv stopped by itself and was started again.";
        let kept = Notification {
            event: NotifyEvent::EngineRestarted,
            job_id: None,
            fingerprint: None,
            title: None,
            drive: None,
            message: said.into(),
            time: at(19, 0),
            plain: Some(Plain { about: words::NAME.into(), said: said.into(), details: None }),
        };
        assert_eq!(app.came(Incoming::Notice(Box::new(kept))), [due_in(5)]);
        app.now += 4;
        let shown = TrayMessage { title: "lazymkv".into(), text: said.into(), tag: String::new() };
        assert_eq!(app.on(Event::MessagesDue), [Command::Message(shown)]);
    }

    /// What the engine said stays true when it goes.
    #[test]
    fn a_loss_takes_no_message_back() {
        let mut app = App::copying();
        app.came(disc_out());
        app.lost();
        app.now += 3;
        assert_eq!(app.on(Event::MessagesDue), [message("The disc is out.")]);
    }

    /// The user has closed the icon, and was told that the messages stop.
    #[test]
    fn an_app_that_ends_shows_no_message() {
        let mut app = App::copying();
        app.came(disc_out());
        app.on(Event::Close);
        assert_eq!((app.on(Event::MessagesDue), app.came(asked())), (vec![], vec![]));
        assert_eq!(app.on(Event::TimeUp), [Command::End]);
        assert_eq!(app.on(Event::MessagesDue), []);

        // The same before an update, where the app ends by itself.
        let mut app = App::copying();
        app.came(Incoming::Stopping(StopReason::Update));
        app.came(disc_out());
        app.lost();
        let commands: Vec<Command> = (0..4).flat_map(|_| app.on(Event::Tick)).collect();
        assert_eq!(commands.last(), Some(&Command::End));
        assert_eq!(app.on(Event::MessagesDue), []);
    }

    #[test]
    fn a_message_leads_to_what_the_page_has_of_its_job() {
        let held = lighthouse(at(18, 50), State::NeedsReview { held: Held::DispositionGate });
        let mut app = App::connected(all_well(), vec![held, filed("harbour", HARBOUR, None, at(16, 12))]);
        app.came(copied_before());
        let found = |app: &App| ["lighthouse", "harbour"].map(|job| app.session.key_of(job, app.now));
        assert_eq!(found(&app), [Some("lighthouse".into()), Some("disc E:".into())]);
        app.lost();
        assert_eq!(found(&app), [None, None]);
    }

    /// The app gave the connection up after half a minute, and its snapshot was in the channel already.
    #[test]
    fn a_snapshot_of_a_connection_that_was_given_up_changes_nothing() {
        let mut app = App::starts();
        app.on(Event::Pipe(PipeEvent::Connected));
        app.now += 30;
        assert!(app.on(Event::Tick).contains(&Command::Link(LinkCommand::Disconnect)));
        app.came(Incoming::Snapshot(Box::new(Snapshot { jobs: Vec::new(), overview: all_well() })));
        assert_eq!(app.page().sign.title, words::TITLE_UNREACHABLE);
        assert_eq!(app.session.picture, Picture::new());
    }

    #[test]
    fn after_a_loss_the_page_knows_what_was_copied() {
        let mut app = App::copying();
        let commands = app.stops(StopReason::Stop);
        assert!(commands.contains(&Command::Link(LinkCommand::LookAtTask)), "{commands:?}");
        assert_eq!(app.page().sign.title, words::TITLE_NOT_RUNNING);
        assert!(app.shows(&words::filled(words::IN_DRIVE, &[("title", LIGHTHOUSE)])));
        // Also when the user starts it, and it goes again before it has said anything.
        app.on(Event::Pressed(Press::Link(LinkPress::Start)));
        app.on(Event::Pipe(PipeEvent::Connected));
        app.lost();
        app.on(Event::Answered(LinkEvent::EngineRun(Err(RunError::Failed("no".into())))));
        assert_eq!(app.page().sign.title, words::TITLE_DID_NOT_START);
        assert!(app.shows(&words::filled(words::IN_DRIVE, &[("title", LIGHTHOUSE)])));
    }

    #[test]
    fn a_loss_frees_every_button() {
        let mut app = App::connected(all_well(), Vec::new());
        let first = app.sends(check());
        assert_eq!(app.on(Event::Pressed(check())), []);
        app.lost();
        app.connects(all_well(), Vec::new());
        assert!(app.sends(check()) > first);
    }

    #[test]
    fn an_answer_goes_to_the_press_it_belongs_to() {
        let mut app = App::connected(all_well(), Vec::new());
        let asked = app.sends(check());
        assert_eq!(app.came(answer(asked + 7, Err("no"))), []);
        let told = app.came(answer(asked, Err("no")));
        assert_eq!(told, [Command::Do(Do::Tell(words::with_detail(words::REFUSED, "no")))]);
        // The button works again.
        app.sends(check());
    }

    #[test]
    fn an_answer_of_an_earlier_connection_changes_nothing() {
        let mut app = App::connected(all_well(), Vec::new());
        let earlier = app.sends(check());
        app.lost();
        app.connects(all_well(), Vec::new());
        let later = app.sends(check());
        assert_eq!(app.came(answer(earlier, Err("no"))), []);
        assert_eq!(app.came(answer(later, Err("no"))).len(), 1);

        // The same for the restart: the engine that comes back is asked by nobody yet.
        let mut app = App::beside(OLDER);
        let earlier = app.sends(restart());
        app.lost();
        app.on(Event::Pipe(PipeEvent::Connected));
        app.came(other_version(OLDER));
        let before = app.page();
        assert_eq!(app.came(answer(earlier, Err("no"))), []);
        assert_eq!(app.page(), before);
    }

    #[test]
    fn a_press_about_the_connection_goes_to_the_link() {
        let mut app = App::starts();
        let commands = app.on(Event::Pipe(PipeEvent::NoConnection(ConnectError::NotRunning)));
        assert_eq!(commands, [Command::Log("not running"), Command::Link(LinkCommand::LookAtTask)]);
        app.on(Event::Answered(LinkEvent::Task(Ok(TaskState::Missing))));
        // The page offers one of the two.
        assert_eq!(app.on(Event::Pressed(Press::Link(LinkPress::Start))), []);
        let commands = app.on(Event::Pressed(Press::Link(LinkPress::Repair)));
        assert_eq!(commands, [Command::Link(LinkCommand::Repair)]);
        let commands = app.on(Event::Answered(LinkEvent::Repaired(Ok(()))));
        assert_eq!(commands, [Command::Link(LinkCommand::RunEngine)]);
        app.on(Event::Answered(LinkEvent::EngineRun(Ok(()))));
        assert_eq!(app.page().sign.title, words::TITLE_STARTING);
    }

    #[test]
    fn an_older_engine_is_asked_to_restart_and_its_answer_goes_to_the_link() {
        let mut app = App::beside(OLDER);
        let commands = app.on(Event::Pressed(restart()));
        let [asked] = &commands[..] else { panic!("one request, not {commands:?}") };
        let (id, request) = sent(asked);
        assert_eq!(request, Request::Shutdown { force: false, wait: false, reason: StopReason::Restart });
        // A disc is in work. The user is not told in a box, since the page says it.
        assert_eq!(app.came(answer(id, Err("a job is running"))), []);
        assert!(app.shows(words::UPDATE_BY_ITSELF));
        // It is asked again after a minute, and then it goes.
        app.now += 60;
        let commands = app.on(Event::Tick);
        let (again, _) = sent(&commands[0]);
        assert!(again > id);
        assert_eq!(app.came(answer(again, Ok(Value::Null))), []);
        assert_eq!(app.lost(), [Command::Log("lost"), Command::Link(LinkCommand::RunEngine)]);
    }

    /// SP-E67: else the page is the same before and after the press, and the button seems broken.
    #[test]
    fn a_press_about_the_connection_shows_that_it_waits() {
        let refused = || Event::Pipe(PipeEvent::NoConnection(ConnectError::Refused));
        let again = Press::Link(LinkPress::TryAgain);
        let (free, waits) = (Some((words::BUTTON_TRY_AGAIN, false)), Some((words::BUTTON_ONE_MOMENT, true)));
        let mut app = App::starts();
        app.on(refused());
        let before = app.page();
        assert_eq!(app.button(&again), free);
        assert_eq!(app.on(Event::Pressed(again.clone())), [Command::Link(LinkCommand::Connect)]);
        assert_ne!(app.page(), before);
        assert_eq!(app.button(&again), waits);
        assert_eq!(app.on(Event::Pressed(again.clone())), []);
        // The refusal, and the button is free again.
        app.on(refused());
        app.on(Event::Tick);
        assert_eq!(app.page(), before);
        assert_eq!(app.on(Event::Pressed(again.clone())), [Command::Link(LinkCommand::Connect)]);
        app.on(refused());

        // The app has just looked by itself.
        app.now += 5;
        assert!(app.on(Event::Tick).contains(&Command::Link(LinkCommand::Connect)));
        assert_eq!(app.button(&again), free);
        assert_eq!(app.on(Event::Pressed(again.clone())), []);
        assert_eq!(app.button(&again), waits);

        // The older engine is asked for its restart.
        let mut app = App::beside(OLDER);
        let before = app.page();
        assert_eq!(app.button(&restart()), Some((words::BUTTON_RESTART, false)));
        let asked = app.sends(restart());
        assert_ne!(app.page(), before);
        assert_eq!(app.button(&restart()), waits);
        app.came(answer(asked, Err("a job is running")));
        assert_eq!(app.button(&restart()), Some((words::BUTTON_RESTART_IDLE, true)));

        // The app is the older side, and its own start fails.
        let mut app = App::beside(NEWER);
        assert_eq!(app.on(Event::Pressed(restart())), [Command::Link(LinkCommand::RunApp)]);
        assert_eq!(app.button(&restart()), waits);
        app.on(Event::Answered(LinkEvent::AppRun(Err(RunError::Missing))));
        assert_eq!(app.button(&restart()), None);
        assert!(app.shows(words::UPDATE_RESTART_PC));
    }

    #[test]
    fn a_press_counts_only_while_the_page_has_its_button() {
        let mut app = App::connected(all_well(), Vec::new());
        for press in [stop(), Press::Link(LinkPress::Start), Press::TryAgain("lighthouse".into())] {
            assert_eq!(app.on(Event::Pressed(press.clone())), [], "{press:?}");
        }
        app.lost();
        assert_eq!(app.on(Event::Pressed(check())), []);
        // The press before did not wait for an answer that nobody gives.
        app.connects(all_well(), Vec::new());
        app.sends(check());
    }

    #[test]
    fn a_yes_counts_only_while_the_page_has_the_button() {
        let mut app = App::copying();
        let question = app.asks(stop());
        assert_eq!(question, words::filled(words::ASK_STOP, &[("title", LIGHTHOUSE)]));
        let commands = app.on(Event::Confirmed(stop(), true));
        let requests: Vec<Request> = commands.iter().map(|command| sent(command).1).collect();
        assert_eq!(requests, [Request::Cancel { job: "lighthouse".into() }]);

        // The copy ends while the question is on the screen.
        let mut app = App::copying();
        app.asks(stop());
        app.job(lighthouse(app.now, State::Ejected { after_copy: false }));
        assert_eq!(app.on(Event::Confirmed(stop(), true)), []);
    }

    /// As when its box could not be shown.
    #[test]
    fn a_no_does_nothing_and_frees_the_button() {
        let mut app = App::copying();
        app.asks(stop());
        assert_eq!(app.on(Event::Pressed(stop())), []);
        assert_eq!(app.on(Event::Confirmed(stop(), false)), []);
        app.asks(stop());
    }

    /// SP-E59.
    #[test]
    fn a_box_that_still_stands_answers_the_newer_question() {
        let again = |app: &mut App| {
            app.lost();
            app.connects(with_the_disc_in(), vec![with_disc(lighthouse(at(18, 50), State::Ripping))]);
        };
        let mut app = App::copying();
        app.asks(stop());
        again(&mut app);
        assert_eq!(app.on(Event::Pressed(stop())), []);
        assert_eq!(app.on(Event::Confirmed(stop(), true)).len(), 1);

        // Nobody asked since the loss, so the old answer is about nothing.
        let mut app = App::copying();
        app.asks(stop());
        again(&mut app);
        assert_eq!(app.on(Event::Confirmed(stop(), true)), []);
        // That box is gone, so the next press brings a new one.
        app.asks(stop());
    }

    #[test]
    fn a_deletion_is_asked_about_once_the_engine_said_how_much_it_is() {
        let delete = || Press::DeleteCopy("lighthouse".into());
        let broken = failed(FailureClass::Unknown, State::Inspecting);
        let mut app = App::connected(all_well(), vec![lighthouse(at(18, 50), broken)]);
        let preview = app.sends(delete());
        let commands = app.came(answer(preview, Ok(json!({ "bytes": 48_000_000_000_u64 }))));
        let [Command::Do(Do::Ask { question, about, .. })] = &commands[..] else { panic!("{commands:?}") };
        assert!(question.contains(LIGHTHOUSE) && *about == delete());
        let commands = app.on(Event::Confirmed(delete(), true));
        let requests: Vec<Request> = commands.iter().map(|command| sent(command).1).collect();
        assert_eq!(requests, [Request::Discard { job: "lighthouse".into(), remember: None, stamp: None }]);
    }

    /// SP-E3.
    #[test]
    fn the_page_says_that_a_disc_is_copied_once_more() {
        let mut app = App::connected(with_the_disc_in(), vec![filed("harbour", HARBOUR, None, at(16, 12))]);
        app.came(copied_before());
        let asked = app.sends(Press::CopyAgain("harbour".into()));
        assert!(!app.shows(words::WAITING_FOR_COPY));
        assert_eq!(app.came(answer(asked, Ok(Value::Null))), []);
        assert!(app.shows(words::WAITING_FOR_COPY));
    }

    /// SP-E68. The engine says yes at once, and tells nothing of a job that only joins the line at the files.
    #[test]
    fn a_failed_disc_whose_turn_comes_later_says_so() {
        let again = || Press::TryAgain("lighthouse".into());
        let delete = || Press::DeleteCopy("lighthouse".into());
        let broken = |updated| {
            let state = failed(FailureClass::Unknown, State::Remuxing);
            JobSummary { sentence: Some("It failed.".into()), ..lighthouse(updated, state) }
        };
        let queued = format!("It failed. {}", words::WAITING_FOR_TURN);
        let said = |app: &App| {
            let entry = app.entry("lighthouse").expect("its entry");
            (entry.said, entry.buttons.iter().map(|button| button.press.clone()).collect::<Vec<_>>())
        };
        let free = || ("It failed.".to_string(), vec![again(), delete()]);
        let waits_its_turn = || (queued.clone(), vec![delete()]);
        let pressed = || {
            let other = job("kettles", Some(KETTLES), at(18, 40), State::Remuxing);
            let mut app = App::connected(all_well(), vec![other, broken(at(18, 50))]);
            assert_eq!(said(&app), free());
            let asked = app.sends(again());
            assert_eq!(said(&app).1, [again(), delete()]);
            (app, asked)
        };
        let in_line = || {
            let (mut app, asked) = pressed();
            assert_eq!(app.came(answer(asked, Ok(Value::Null))), []);
            assert_eq!(said(&app), waits_its_turn());
            app
        };
        let mut app = in_line();
        assert_eq!(app.on(Event::Pressed(again())), []);
        // The engine tells a new time of it, and it still waits.
        app.job(JobSummary { expected_in_library_unix: Some(at(21, 0)), ..broken(at(18, 50)) });
        assert_eq!(said(&app), waits_its_turn());
        // Its turn comes, and it fails once more.
        app.job(lighthouse(app.now, State::Remuxing));
        assert_eq!(app.entry("lighthouse"), None);
        app.job(broken(app.now));
        assert_eq!(said(&app), free());

        // Nothing was before it: then it is at work before the engine has said yes.
        let (mut app, asked) = pressed();
        app.job(lighthouse(app.now, State::Remuxing));
        app.came(answer(asked, Ok(Value::Null)));
        app.job(broken(app.now));
        assert_eq!(said(&app), free());

        // The engine refuses, or is gone and comes back: a new engine has no such line.
        let (mut app, asked) = pressed();
        app.came(answer(asked, Err("no")));
        assert_eq!(said(&app), free());
        let mut app = in_line();
        app.lost();
        app.connects(all_well(), vec![broken(at(18, 50))]);
        assert_eq!(said(&app), free());
    }

    /// SP-E68: the same at the drive. Without its disc the engine lets it go when its turn comes.
    #[test]
    fn a_failed_disc_that_waits_for_the_drive_needs_to_stay_in() {
        let broken = JobSummary {
            sentence: Some("It failed.".into()),
            ..lighthouse(at(18, 50), failed(FailureClass::MediaReadError, State::Ripping))
        };
        let mut overview = with_the_disc_in();
        overview.drives.push(drive("F:", DriveState::Disc, None));
        let copied = JobSummary { drive: "F:".into(), ..job("kettles", Some(KETTLES), at(18, 40), State::Ripping) };
        let mut app = App::connected(overview.clone(), vec![with_disc(copied), with_disc(broken.clone())]);
        let asked = app.sends(Press::TryAgain("lighthouse".into()));
        app.came(answer(asked, Ok(Value::Null)));
        let said = |app: &App| app.entry("lighthouse").expect("its entry").said;
        assert_eq!(said(&app), "It failed. lazymkv tries this one again when the work before it is done.");
        app.job(broken);
        assert_eq!(said(&app), "It failed.");
        overview.drives[0] = drive(E, DriveState::Empty, None);
        app.came(Incoming::Overview(Box::new(overview)));
        assert_eq!(said(&app), "It failed.");
    }

    /// Of a disc that waits for something else the engine's own sentence says what it waits for (SP-E68).
    #[test]
    fn a_waiting_disc_that_is_tried_again_stays_as_it_is() {
        let waits = State::AwaitingShare { return_to: Box::new(State::Remuxing) };
        let mut app = App::connected(all_well(), vec![lighthouse(at(18, 50), waits)]);
        let before = app.page();
        let asked = app.sends(Press::TryAgain("lighthouse".into()));
        app.came(answer(asked, Ok(Value::Null)));
        assert_eq!(app.page(), before);
    }

    /// SP-E74. The engine tells what it found, and then says that it is done. The time of the last check does not tell
    /// that: it stays when only one row was checked.
    #[test]
    fn a_check_ends_with_the_answer_to_it() {
        let folder = || Press::CheckAgain(Some("movies_root".into()));
        let mut missing = all_well();
        let row = missing.selftest.checks.iter_mut().find(|check| check.name == "movies_root").expect("its row");
        (row.ok, row.code) = (false, CheckCode::Missing);
        let mut app = App::connected(missing.clone(), Vec::new());
        // The engine finds this, and answers so. What is said then of the page before the press, and of the one now.
        let mut says = |press: Press, found: &Overview, result: Result<Value, &str>| {
            let before = app.page();
            let asked = app.sends(press);
            app.came(Incoming::SelfTest(found.selftest.clone()));
            assert_eq!(news(&before, &app.page(), ""), None);
            app.came(answer(asked, result));
            news(&before, &app.page(), "")
        };
        assert_eq!(says(folder(), &missing, Ok(Value::Null)).as_deref(), Some("Last check: Problem"));
        assert_eq!(says(folder(), &missing, Err("no")), None);
        assert_eq!(says(folder(), &all_well(), Ok(Value::Null)).as_deref(), Some("Last check: OK"));
        assert_eq!(says(Press::CheckAgain(None), &all_well(), Ok(Value::Null)).as_deref(), Some("Last check: OK"));

        // The connection goes before the check is done.
        let before = app.page();
        app.sends(Press::CheckAgain(None));
        app.lost();
        app.connects(all_well(), Vec::new());
        assert_eq!(news(&before, &app.page(), ""), None);
    }

    /// SP-E61.
    #[test]
    fn the_names_are_taken_back_when_no_new_app_starts() {
        let failure = || Event::Answered(LinkEvent::AppRun(Err(RunError::Missing)));
        let restarts = || {
            let mut app = App::beside(NEWER);
            assert_eq!(app.on(Event::Pressed(restart())), [Command::Link(LinkCommand::RunApp)]);
            app
        };
        let mut app = restarts();
        assert_eq!(app.on(failure()), [Command::TakeNamesBack]);
        assert!(app.shows(words::UPDATE_RESTART_PC));

        // Whatever became of the connection in the meantime.
        let mut app = restarts();
        app.lost();
        assert_eq!(app.on(failure()), [Command::TakeNamesBack]);
        let mut app = restarts();
        app.came(Incoming::Stopping(StopReason::Update));
        assert_eq!(app.on(failure()), [Command::TakeNamesBack]);

        let mut app = restarts();
        assert_eq!(app.on(Event::Answered(LinkEvent::AppRun(Ok(())))), [Command::End]);
        assert_eq!(app.on(Event::Tick), []);
    }

    /// The page would else say until the end of the app that lazymkv is starting, or the app would run without its
    /// names.
    #[test]
    fn work_that_never_began_leaves_the_page_with_a_way_on() {
        let without_work = |command| Event::Answered(answer_without_work(command).expect("it has an answer"));
        let gone = || Event::Pipe(PipeEvent::NoConnection(ConnectError::NotRunning));
        let (start, repair) = (Press::Link(LinkPress::Start), Press::Link(LinkPress::Repair));

        let mut app = App::starts();
        app.on(gone());
        app.on(without_work(LinkCommand::LookAtTask));
        assert!(app.page().offers(&start));
        assert_eq!(app.on(Event::Pressed(start.clone())), [Command::Link(LinkCommand::RunEngine)]);
        assert!(!app.page().offers(&start));
        app.on(without_work(LinkCommand::RunEngine));
        app.on(without_work(LinkCommand::ReadRefusal));
        assert!(app.page().offers(&start) && !app.shows("It gave this reason"));

        let mut app = App::starts();
        app.on(gone());
        app.on(Event::Answered(LinkEvent::Task(Ok(TaskState::Missing))));
        assert_eq!(app.on(Event::Pressed(repair)), [Command::Link(LinkCommand::Repair)]);
        app.on(without_work(LinkCommand::Repair));
        assert!(app.page().offers(&start) && !app.shows("It gave this reason"));

        let mut app = App::beside(NEWER);
        app.on(Event::Pressed(restart()));
        assert_eq!(app.on(without_work(LinkCommand::RunApp)), [Command::TakeNamesBack]);

        for others in [LinkCommand::Connect, LinkCommand::Disconnect, LinkCommand::SayHello, LinkCommand::EndApp] {
            assert_eq!(answer_without_work(others), None);
        }
    }

    #[test]
    fn it_ticks_every_second_while_the_app_waits_or_is_looked_at() {
        let mut app = App::starts();
        assert_eq!(app.on(Event::Tick), [Command::TickIn(SOON)]);
        app.connects(all_well(), Vec::new());
        assert_eq!(app.on(Event::Tick), [Command::TickIn(LATER)]);
        // The window opens when the timer has just begun, and says once more that it is open.
        assert_eq!(app.on(Event::Window(true)), [Command::TickIn(SOON)]);
        assert_eq!(app.on(Event::Window(true)), []);
        assert_eq!(app.on(Event::Tick), [Command::TickIn(SOON)]);
        // The timer that runs is not made longer.
        assert_eq!(app.on(Event::Window(false)), []);
        assert_eq!(app.on(Event::Tick), [Command::TickIn(LATER)]);
        // The same after a loss.
        assert_eq!(app.lost(), [Command::Log("lost"), Command::TickIn(SOON)]);
        assert_eq!(app.came(Incoming::Unknown), []);
    }

    #[test]
    fn a_tick_brings_one_more_tick_whatever_the_clock_says() {
        let mut app = App::connected(all_well(), Vec::new());
        for now in [at(19, 1), at(23, 0) + 400 * 86_400, at(3, 0), 0, at(3, 0)] {
            assert_eq!(app.session.on(Event::Tick, now), [Command::TickIn(LATER)], "{now}");
        }
        let mut app = App::starts();
        app.on(Event::Pipe(PipeEvent::NoConnection(ConnectError::NotRunning)));
        for now in [at(23, 0), at(3, 0), at(23, 0)] {
            let commands = app.session.on(Event::Tick, now);
            let ticks = commands.iter().filter(|command| matches!(command, Command::TickIn(_))).count();
            assert_eq!(ticks, 1, "{commands:?}");
            app.session.on(Event::Pipe(PipeEvent::NoConnection(ConnectError::NotRunning)), now);
        }
    }

    /// SP-R6, SP-E64. An engine that hears nothing takes the end for a crash, and starts the app again.
    #[test]
    fn the_app_says_that_it_ends_and_waits_a_moment_for_the_answer() {
        let ends: [fn(u64) -> Event; 4] = [
            |id| Event::Pipe(PipeEvent::Came(answer(id, Ok(Value::Null)))),
            // Also from an engine that does not know the word.
            |id| Event::Pipe(PipeEvent::Came(answer(id, Err("unknown message type")))),
            |_| Event::Pipe(PipeEvent::Lost),
            |_| Event::TimeUp,
        ];
        for end in ends {
            for (moment, mut app) in greeted() {
                let commands = app.on(Event::Close);
                let [quit, Command::TimeUpIn(LAST_ANSWER)] = &commands[..] else { panic!("{moment}: {commands:?}") };
                let (id, request) = sent(quit);
                assert_eq!(request, Request::UiQuit, "{moment}");
                assert_eq!(app.on(end(id)), [Command::End], "{moment}: {:?}", end(id));
                assert_eq!(app.on(end(id)), [], "{moment}: {:?}", end(id));
            }
        }
    }

    #[test]
    fn while_the_app_ends_nothing_else_counts() {
        let mut app = App::copying();
        app.asks(stop());
        app.on(Event::Close);
        for event in [
            Event::Close,
            Event::Pressed(check()),
            Event::Confirmed(stop(), true),
            Event::Window(true),
            Event::Tick,
            // The answer to hello, which can be on its way.
            Event::Pipe(PipeEvent::Came(answer(1, Ok(Value::Null)))),
            Event::Pipe(PipeEvent::Came(Incoming::Stopping(StopReason::Update))),
        ] {
            assert_eq!(app.on(event.clone()), [], "{event:?}");
        }
        assert_eq!(app.on(Event::TimeUp), [Command::End]);
    }

    #[test]
    fn without_an_engine_that_has_its_hello_the_app_ends_at_once() {
        let lost = greeted().map(|(moment, mut app)| {
            app.lost();
            (moment, app)
        });
        // The app gave it up, since it said nothing for half a minute.
        let mut silent = App::starts();
        silent.on(Event::Pipe(PipeEvent::Connected));
        silent.now += 30;
        assert!(silent.on(Event::Tick).contains(&Command::Link(LinkCommand::Disconnect)));
        for (moment, mut app) in [("the first look", App::starts()), ("given up", silent)].into_iter().chain(lost) {
            assert_eq!(app.on(Event::Close), [Command::End], "{moment}");
            assert_eq!(app.on(Event::Close), [], "{moment}");
        }
        // Time is up only for an app that ends.
        assert_eq!(App::copying().on(Event::TimeUp), []);
    }

    /// SP-R5: the user did not close it.
    #[test]
    fn for_an_update_the_app_ends_by_itself_without_a_word() {
        let mut app = App::copying();
        assert_eq!(app.came(Incoming::Stopping(StopReason::Update)), []);
        assert_eq!(app.page().sign.title, words::TITLE_UPDATING);
        assert_eq!(app.lost(), []);
        let mut commands = Vec::new();
        for _ in 0..4 {
            commands.extend(app.on(Event::Tick));
        }
        let ticks = |command: &&Command| !matches!(command, Command::TickIn(_));
        assert_eq!(commands.iter().filter(ticks).collect::<Vec<_>>(), [&Command::End]);
    }

    /// Not a title, a path, a job or a word of the engine's: only the names of the states.
    #[test]
    fn the_log_has_the_name_of_each_change() {
        let mut app = App::starts();
        let mut lines = Vec::new();
        let mut on = |app: &mut App, event: Event| {
            let logged = |command| if let Command::Log(line) = command { Some(line) } else { None };
            lines.extend(app.on(event).into_iter().filter_map(logged));
        };
        let came = |incoming| Event::Pipe(PipeEvent::Came(incoming));
        let snapshot = || came(Incoming::Snapshot(Box::new(Snapshot { jobs: Vec::new(), overview: all_well() })));
        let nothing = || Event::Pipe(PipeEvent::NoConnection(ConnectError::NotRunning));

        on(&mut app, nothing());
        // It is still so, and the task's state is no change of the link.
        on(&mut app, nothing());
        on(&mut app, Event::Answered(LinkEvent::Task(Ok(TaskState::Off))));
        on(&mut app, Event::Pipe(PipeEvent::Connected));
        on(&mut app, snapshot());
        on(&mut app, Event::Pipe(PipeEvent::Lost));
        on(&mut app, Event::Pipe(PipeEvent::Connected));
        on(&mut app, came(other_version(OLDER)));
        on(&mut app, Event::Pressed(restart()));
        on(&mut app, Event::Pipe(PipeEvent::Lost));
        on(&mut app, Event::Answered(LinkEvent::EngineRun(Err(RunError::Failed(LIGHTHOUSE.into())))));
        on(&mut app, Event::Pipe(PipeEvent::Connected));
        on(&mut app, snapshot());
        on(&mut app, came(Incoming::Stopping(StopReason::Stop)));
        on(&mut app, Event::Pipe(PipeEvent::Lost));
        let expected = [
            "not running",
            "connected",
            "lost",
            "other version",
            "lost",
            "not running",
            "connected",
            "not running",
        ];
        assert_eq!(lines, expected);
    }

    /// From the start of the app to its end, as an evening goes.
    #[test]
    fn a_whole_evening() {
        let mut app = App::starts();
        assert_eq!(app.page().sign.line, words::LINE_LOOKING);
        app.on(Event::Window(true));
        app.connects(all_well(), vec![filed("harbour", HARBOUR, None, at(16, 12))]);
        assert_eq!(app.page().sign.title, words::TITLE_NO_DISC);

        // A disc comes in and is copied.
        app.came(Incoming::Overview(Box::new(with_the_disc_in())));
        app.job(with_disc(job("lighthouse", Some(LIGHTHOUSE), app.now, State::Ripping)));
        app.came(Incoming::Progress(Progress {
            job: "lighthouse".into(),
            step: "RipTitle".into(),
            title: None,
            fraction: 0.62,
            overall: Some(0.62),
            part: None,
            limit_s: None,
        }));
        let page = app.page();
        assert_eq!((page.sign.title.as_str(), page.digits.large.as_str()), (LIGHTHOUSE, "62%"));

        // The user looks what stopping it means, and leaves it.
        app.asks(stop());
        assert_eq!(app.on(Event::Confirmed(stop(), false)), []);

        // The engine crashes, and is back a few seconds later.
        assert_eq!(app.lost(), [Command::Log("lost")]);
        assert!(!app.page().sign.lit);
        app.now += 1;
        assert_eq!(app.on(Event::Tick), [Command::Link(LinkCommand::Connect), Command::TickIn(SOON)]);
        let copied = with_disc(lighthouse(at(18, 50), State::Ripping));
        assert_eq!(app.connects(with_the_disc_in(), vec![copied]), [Command::Log("connected")]);
        assert_eq!(app.page().sign.title, LIGHTHOUSE);

        // Now the user means it, and the engine agrees.
        app.asks(stop());
        let commands = app.on(Event::Confirmed(stop(), true));
        let (id, _) = sent(&commands[0]);
        assert!(app.shows(words::BUTTON_STOPPING));
        assert_eq!(app.came(answer(id, Ok(Value::Null))), []);
        app.job(with_disc(lighthouse(app.now, failed(FailureClass::Unknown, State::Ripping))));
        assert!(!app.page().offers(&stop()));

        // The end: the window goes, and the icon is closed.
        app.on(Event::Window(false));
        let commands = app.on(Event::Close);
        let (id, request) = sent(&commands[0]);
        assert_eq!(request, Request::UiQuit);
        assert_eq!(app.came(answer(id, Ok(Value::Null))), [Command::End]);
    }

    // ---- The page about a disc ----

    #[test]
    fn the_page_opens_with_its_document() {
        let doc = document("kettles");
        let mut app = App::holding(std::slice::from_ref(&doc));
        assert_eq!(app.review(), None);
        let commands = app.on(Event::OpenReview(doc.job.clone()));
        // The window has a page to show before anything else happens.
        let [Command::ShowPage(Page::Review), request] = &commands[..] else { panic!("{commands:?}") };
        let (id, request) = sent(request);
        assert!(matches!(request, Request::Review { job, .. } if job == doc.job));
        let page = app.review().expect("the page is open");
        assert_eq!((page.job, page.body), (doc.job.clone(), review::Body::Wait));
        assert_eq!(app.came(answer(id, Ok(json!(doc)))), []);
        assert!(matches!(app.review().expect("the page is open").body, review::Body::Question(_)));
        // The status page is as it was, with its button.
        assert!(app.page().offers(&Press::Answer(doc.job)));
    }

    /// The button of the status page. No text window opens for a movie, whatever is asked about it.
    #[test]
    fn answer_opens_the_page() {
        let doc = document("kettles");
        let answer_it = || Event::Pressed(Press::Answer(doc.job.clone()));
        let mut app = App::holding(std::slice::from_ref(&doc));
        let (id, job) = asked_of(&app.on(answer_it()));
        assert_eq!(job, doc.job);
        // The second click of a double click, which came before the window had the page.
        assert_eq!(app.on(answer_it()), [Command::ShowPage(Page::Review)]);
        assert_eq!(app.came(answer(id, Ok(json!(doc)))), []);
        assert!(matches!(app.review().expect("the page is open").body, review::Body::Question(_)));
        // Whoever leaves it can come back at once. Only a text window is held back for two seconds.
        assert_eq!(app.does(review::Press::Later), [Command::ShowPage(Page::Status)]);
        let now = app.now;
        assert_eq!(app.session.on(answer_it(), now).first(), Some(&Command::ShowPage(Page::Review)));
        // The button is gone.
        app.on(Event::PageShown(Page::Status));
        app.job(JobSummary { answered: true, ..held(&doc) });
        assert_eq!(app.on(answer_it()), []);

        for (name, _) in FILES.iter().filter(|(name, _)| *name != "a-show") {
            let doc = document(name);
            let mut app = App::holding(std::slice::from_ref(&doc));
            let mut commands = app.on(Event::Pressed(Press::Answer(doc.job.clone())));
            let (id, _) = sent(&commands[1]);
            commands.extend(app.came(answer(id, Ok(json!(doc)))));
            let pages = |command: &&Command| matches!(command, Command::ShowPage(_));
            assert_eq!(commands.iter().rfind(pages), Some(&Command::ShowPage(Page::Review)), "{name}");
            assert!(app.review().is_some_and(|page| page.body != review::Body::Wait), "{name}");
            let opens = |command: &Command| matches!(command, Command::Do(Do::Open(_) | Do::Tell(_)));
            assert!(!commands.iter().any(opens), "{name}");
        }
    }

    /// Somebody clicks on the message about `job`. The window comes first, and only once it is there the session hears
    /// of the click. Gives what is to be done then, None where no window opens.
    fn clicks(app: &mut App, shell: &mut Shell, job: &str, opens: bool) -> Option<Vec<Command>> {
        let click = shell::Event::of_icon(&TrayEvent::MessageClicked(job.into())).expect("it is about a disc");
        let mut todo = shell.on(click);
        if todo == [shell::Command::OpenWindow] {
            todo = shell.on(if opens { shell::Event::WindowOpened } else { shell::Event::OpenFailed });
        }
        match &todo[..] {
            [shell::Command::FrontWindow, shell::Command::LeadTo(job)] => {
                let commands = app.on(Event::OpenReview(job.clone()));
                app.on(Event::Window(shell.is_open()));
                Some(commands)
            }
            _ => None,
        }
    }

    /// Whatever the message said: what counts is whether the disc asks something at the moment of the click.
    #[test]
    fn a_message_of_a_disc_with_a_question_opens_it() {
        let [doc, other] = two_discs();
        let windows: [(&str, &[Event]); 5] = [
            ("no window", &[Event::Window(false)]),
            ("the status page", &[]),
            ("Help", &[Event::PageShown(Page::Help)]),
            ("another disc's page", &[Event::OpenReview(doc.job.clone()), Event::PageShown(Page::Review)]),
            ("a window that was closed at a disc's page", &[
                Event::OpenReview(doc.job.clone()),
                Event::PageShown(Page::Review),
                Event::Window(false),
            ]),
        ];
        for (name, before) in windows {
            let begins = || {
                let mut app = App::holding(&[doc.clone(), other.clone()]);
                app.job(lighthouse(app.now, failed(FailureClass::Unknown, State::Ripping)));
                app.job(filed("harbour", HARBOUR, None, app.now));
                before.iter().for_each(|event| drop(app.on(event.clone())));
                let mut shell = Shell::new(true);
                if before.last() != Some(&Event::Window(false)) {
                    shell.begin(false);
                    shell.on(shell::Event::WindowOpened);
                }
                (app, shell)
            };
            let (mut app, mut shell) = begins();
            let commands = clicks(&mut app, &mut shell, OTHER, true).expect("the window is there");
            assert_eq!(asked_of(&commands).1, OTHER, "{name}");
            assert_eq!(app.review().map(|page| page.job).as_deref(), Some(OTHER), "{name}");

            // One that failed asks nothing, and neither does a movie in the library, nor a disc that the engine does
            // not list any more.
            for job in ["lighthouse", "harbour", "gone"] {
                let (mut app, mut shell) = begins();
                let commands = clicks(&mut app, &mut shell, job, true);
                assert_eq!(commands.as_deref(), Some(&[Command::ShowPage(Page::Status)][..]), "{name}, {job}");
                assert_eq!(app.review(), None, "{name}, {job}");
            }
            // It was answered between the message and the click.
            let (mut app, mut shell) = begins();
            app.job(JobSummary { answered: true, ..held(&other) });
            let commands = clicks(&mut app, &mut shell, OTHER, true);
            assert_eq!(commands.as_deref(), Some(&[Command::ShowPage(Page::Status)][..]), "{name}");
            assert_eq!((app.review(), app.page().banner), (None, None), "{name}");
        }
        // No window opens, and nothing goes on as if somebody saw the page.
        let mut app = App::holding(&[doc, other]);
        app.on(Event::Window(false));
        assert_eq!(clicks(&mut app, &mut Shell::new(true), OTHER, false), None);
        assert_eq!(app.review(), None);
    }

    /// The user is there already. Where they are, what they typed and a second question stay as they are.
    #[test]
    fn a_click_leaves_the_page_of_its_disc_as_it_is() {
        let doc = document("file-there");
        let mut app = App::reviewing(std::slice::from_ref(&doc));
        app.does(review::Press::Delete);
        let before = app.review().expect("the page is open");
        assert!(matches!(before.body, review::Body::Sure(_)));
        let clicks = || Event::OpenReview(doc.job.clone());
        assert_eq!(app.on(clicks()), [Command::ShowPage(Page::Review)]);
        assert_eq!(app.review(), Some(before));
        // Also while the engine is away.
        app.lost();
        let away = app.review();
        assert_eq!(app.on(clicks()), [Command::ShowPage(Page::Review)]);
        assert_eq!(app.review(), away);
        assert!(away.is_some());
    }

    /// RP-E62. The app had asked by itself for a document. Whoever clicks on a message about that disc then waits for
    /// it too, though the page stays as it is.
    #[test]
    fn a_click_about_the_open_page_waits_for_its_document() {
        let doc = two_discs()[1].clone();
        let show = ReviewDoc { job: OTHER.into(), ..document("a-show") };
        let changed = || JobSummary { title: Some("Kettles".into()), ..held(&doc) };
        let mut app = App::reviewing(std::slice::from_ref(&doc));
        let id = asked_by_itself(&app.job(changed()));
        let before = app.review();
        assert_eq!(app.on(Event::OpenReview(OTHER.into())), [Command::ShowPage(Page::Review)]);
        assert_eq!(app.review(), before);
        let commands = app.came(answer(id, Ok(json!(show))));
        assert_eq!(commands, [text_window(OTHER), Command::ShowPage(Page::Status)]);
        // A click that has had its answer waits for nothing that comes later.
        let mut app = App::reviewing(std::slice::from_ref(&doc));
        assert_eq!(app.on(Event::OpenReview(OTHER.into())), [Command::ShowPage(Page::Review)]);
        let id = asked_by_itself(&app.job(changed()));
        leads_to_the_status(&mut app, id, &show, "news after the click");
    }

    /// RP-R1. The answers so far wait in the app, with what was typed.
    #[test]
    fn a_click_about_another_disc_keeps_the_answers() {
        let [_, typed_at] = two_discs();
        let doc = document("everything");
        let mut app = App::reviewing(&[typed_at.clone(), doc.clone()]);
        let page = app.review().expect("the page is open").number;
        let text = "Quiet harb".to_string();
        app.on(Event::Review(Did::Typed { page, field: review::SEARCH.into(), text: text.clone() }));
        let before = app.review().expect("the page is open").body;
        let (id, job) = asked_of(&app.on(Event::OpenReview(doc.job.clone())));
        assert_eq!((app.came(answer(id, Ok(json!(doc)))), job), (vec![], doc.job));
        // A letter that was still on its way goes to nobody.
        let other = app.review().expect("the other page is open");
        app.on(Event::Review(Did::Typed { page, field: review::SEARCH.into(), text: text + "our" }));
        assert_eq!(app.review(), Some(other));
        app.on(Event::OpenReview(typed_at.job.clone()));
        assert_eq!(app.review().expect("the first page is open again").body, before);
    }

    #[test]
    fn the_keep_questions_still_open_their_window() {
        let waits = DiscWaiting { drive: E.into(), label: Some("KETTLES".into()), reason: "It waits.".into() };
        let overview = Overview { keep_open: vec![Key::Cuts], discs_waiting: vec![waits], ..all_well() };
        let mut app = App::connected(overview, Vec::new());
        app.on(Event::Window(true));
        assert!(app.page().offers(&Press::AnswerKeep));
        let opens = Command::Do(Do::Open(vec!["keep".into(), "ask".into()]));
        assert_eq!(app.on(Event::Pressed(Press::AnswerKeep)), [opens.clone()]);
        // SP-E70, for a double click.
        assert_eq!(app.on(Event::Pressed(Press::AnswerKeep)), []);
        assert_eq!(app.on(Event::Pressed(Press::AnswerKeep)), [opens]);
    }

    /// RP-R9, RP-E58. What the engine tells of a disc does not say for sure whether it is a show. Its document does.
    #[test]
    fn the_text_window_opens_for_a_show_alone() {
        let show = ReviewDoc { job: OTHER.into(), ..document("a-show") };
        let press = || Press::Answer(OTHER.into());
        let to_the_window = [text_window(OTHER), Command::ShowPage(Page::Status)];
        let mut app = App::holding(std::slice::from_ref(&show));
        let button = |app: &App| app.entry(OTHER).expect("it waits").buttons[0].clone();
        assert_eq!((button(&app).label, button(&app).waits), (words::BUTTON_ANSWER, false));
        let id = looks_at(&app.on(Event::Pressed(press())));
        // No page opens for it. The button says that something happens, and another click asks for nothing more.
        assert_eq!(app.review(), None);
        assert_eq!((button(&app).label, button(&app).waits), (words::BUTTON_ONE_MOMENT, true));
        assert_eq!(app.on(Event::Pressed(press())), [Command::ShowPage(Page::Status)]);
        // The window says so, as after another page.
        assert_eq!(app.on(Event::PageShown(Page::Status)), []);
        assert_eq!(app.came(answer(id, Ok(json!(show)))), to_the_window);
        assert_eq!((app.review(), button(&app).waits), (None, false));
        // SP-E70: the same questions do not open twice within two seconds, whichever way leads there.
        for (event, opens) in [(Event::OpenReview(OTHER.into()), false), (Event::Pressed(press()), true)] {
            let now = app.now;
            let id = looks_at(&app.session.on(event, now));
            let commands = app.came(answer(id, Ok(json!(show))));
            assert_eq!(commands, to_the_window[usize::from(!opens)..]);
        }

        // It looks like a show and is a movie: the page opens as soon as that is known.
        let doc = document("copied-as-a-show");
        let mut app = App::holding(std::slice::from_ref(&doc));
        let id = looks_at(&app.on(Event::Pressed(Press::Answer(doc.job.clone()))));
        assert_eq!(app.came(answer(id, Ok(json!(doc)))), [Command::ShowPage(Page::Review)]);
        assert!(matches!(app.review().expect("the page is open").body, review::Body::Question(_)));
        // From then on it is known.
        assert_eq!(app.on(Event::PageShown(Page::Status)), []);
        let commands = app.on(Event::Pressed(Press::Answer(doc.job.clone())));
        assert_eq!(commands, [Command::ShowPage(Page::Review)]);

        // It does not look like a show and is one: an older engine does not name the episodes. The page has only
        // "One moment" until then.
        let nothing_known = JobSummary { review_reasons: vec![ReviewReason::IdentityUnknown], ..held(&show) };
        let mut app = App::holding(&[]);
        app.job(nothing_known);
        let (id, _) = asked_of(&app.on(Event::Pressed(press())));
        assert_eq!(app.review().expect("the page is open").body, review::Body::Wait);
        assert_eq!(app.came(answer(id, Ok(json!(show)))), to_the_window);
        assert_eq!(app.review(), None);
    }

    /// Nothing opens out of nowhere for somebody who went on to something else.
    #[test]
    fn a_disc_is_looked_at_only_while_somebody_waits_for_it() {
        let show = ReviewDoc { job: OTHER.into(), ..document("a-show") };
        let doc = document("kettles");
        let begins = || {
            let mut app = App::holding(&[doc.clone(), show.clone()]);
            let id = looks_at(&app.on(Event::Pressed(Press::Answer(OTHER.into()))));
            (app, id)
        };
        for goes_on in [Event::PageShown(Page::Help), Event::Window(false), Event::OpenReview(doc.job.clone())] {
            let (mut app, id) = begins();
            app.on(goes_on.clone());
            let page = app.review();
            assert_eq!(app.came(answer(id, Ok(json!(show)))), [], "{goes_on:?}");
            assert_eq!(app.review(), page, "{goes_on:?}");
            assert!(!app.entry(OTHER).expect("it still waits").buttons[0].waits, "{goes_on:?}");
        }
        // The engine goes, and comes back.
        let (mut app, _) = begins();
        let shows = |commands: &[Command]| commands.iter().any(|it| matches!(it, Command::ShowPage(_)));
        assert!(!shows(&app.lost()));
        assert_eq!(app.review(), None);
        assert_eq!(app.connects(all_well(), vec![held(&show)]), [Command::Log("connected")]);
        // Somebody answers it elsewhere, and the page says so.
        let (mut app, _) = begins();
        let is_answered = JobSummary { answered: true, ..held(&show) };
        assert_eq!(app.job(is_answered), [Command::ShowPage(Page::Status)]);
        assert!(app.review().is_none() && app.page().banner.is_some());
    }

    /// Without its document nobody knows whether it is a show. The page about it is what can say why there is none.
    #[test]
    fn why_a_disc_cannot_be_looked_at_is_said() {
        let show = ReviewDoc { job: OTHER.into(), ..document("a-show") };
        let mut app = App::holding(std::slice::from_ref(&show));
        let id = looks_at(&app.on(Event::Pressed(Press::Answer(OTHER.into()))));
        // It is too busy, and asked once more by itself.
        let busy = || Err(Refused {
            message: "busy".into(),
            code: Some(lazymkv_core::refusal::RefusalCode::Busy),
            about: None,
        });
        assert_eq!(app.came(Incoming::Answer { id, result: busy() }), []);
        assert_eq!(app.review(), None);
        let again = (0..5).flat_map(|_| app.on(Event::Tick)).filter(|command| !matches!(command, Command::TickIn(_)));
        let again: Vec<Command> = again.collect();
        let [request] = &again[..] else { panic!("one request, not {again:?}") };
        let refused = app.came(Incoming::Answer { id: sent(request).0, result: busy() });
        assert_eq!(refused, [Command::ShowPage(Page::Review)]);
        let page = app.review().expect("the page is open");
        assert!(page.notice.as_ref().is_some_and(|notice| notice.again), "{:?}", page.notice);
        // "Try again" goes through this time.
        let (id, _) = sent(&app.does(review::Press::Again)[0]);
        let commands = app.came(answer(id, Ok(json!(show))));
        assert_eq!(commands, [text_window(OTHER), Command::ShowPage(Page::Status)]);
    }

    /// The page about `show` with "Try again": its document was refused, also the second time.
    fn with_try_again(show: &ReviewDoc) -> App {
        let refused = || Refused { message: "busy".into(), code: Some(RefusalCode::Busy), about: None };
        let busy = |id| Incoming::Answer { id, result: Err(refused()) };
        let mut app = App::holding(std::slice::from_ref(show));
        let id = looks_at(&app.on(Event::Pressed(Press::Answer(show.job.clone()))));
        assert_eq!(app.came(busy(id)), []);
        let again: Vec<Command> = (0..3).flat_map(|_| app.on(Event::Tick)).collect();
        assert_eq!(app.came(busy(asked_by_itself(&again))), [Command::ShowPage(Page::Review)]);
        assert_eq!(app.on(Event::PageShown(Page::Review)), []);
        assert!(app.review().and_then(|page| page.notice).is_some_and(|notice| notice.again));
        app
    }

    /// The number of the one request among `commands`, which is for the job's own document, and the window shows no
    /// other page for it.
    fn asked_by_itself(commands: &[Command]) -> u64 {
        assert!(!commands.iter().any(|command| matches!(command, Command::ShowPage(_))), "{commands:?}");
        let mut requests = commands.iter().filter(|command| matches!(command, Command::Do(Do::Send { .. })));
        let one = requests.next().filter(|_| requests.next().is_none()).expect("one request");
        let (id, request) = sent(one);
        assert!(matches!(request, Request::Review { with, .. } if with == ReviewWith::default()));
        id
    }

    /// The document of `show` comes, which nobody waits for: the status page, and no text window. "Answer" stands there
    /// and opens it.
    fn leads_to_the_status(app: &mut App, id: u64, show: &ReviewDoc, name: &str) {
        assert_eq!(app.came(answer(id, Ok(json!(show)))), [Command::ShowPage(Page::Status)], "{name}");
        assert_eq!((app.review(), app.page().banner), (None, None), "{name}");
        assert_eq!(app.on(Event::PageShown(Page::Status)), [], "{name}");
        let press = Press::Answer(show.job.clone());
        assert!(app.page().offers(&press), "{name}");
        let commands = app.on(Event::Pressed(press));
        let (id, _) = sent(commands.last().expect("a request"));
        let commands = app.came(answer(id, Ok(json!(show))));
        assert_eq!(commands, [text_window(&show.job), Command::ShowPage(Page::Status)], "{name}");
    }

    /// RP-E62. The page stands there for hours, and the engine tells something of the disc.
    #[test]
    fn a_page_with_try_again_opens_no_text_window_by_itself() {
        let show = ReviewDoc { job: OTHER.into(), ..document("a-show") };
        // The disc is taken out, which changes nothing that the page would show.
        let mut app = with_try_again(&show);
        let id = asked_by_itself(&app.job(held(&show)));
        leads_to_the_status(&mut app, id, &show, "the disc was taken out");
        let mut app = with_try_again(&show);
        assert_eq!(asks_nothing(&app.lost()), []);
        let id = asked_by_itself(&app.connects(all_well(), vec![held(&show)]));
        leads_to_the_status(&mut app, id, &show, "a new connection");
    }

    /// RP-E62, for a disc that does not look like a show's.
    #[test]
    fn a_page_that_waited_for_the_engine_opens_no_text_window() {
        let show = ReviewDoc { job: OTHER.into(), ..document("a-show") };
        let nothing_known = JobSummary { review_reasons: vec![ReviewReason::IdentityUnknown], ..held(&show) };
        let mut app = App::holding(&[]);
        app.job(nothing_known.clone());
        asked_of(&app.on(Event::Pressed(Press::Answer(OTHER.into()))));
        assert_eq!(app.on(Event::PageShown(Page::Review)), []);
        assert_eq!(app.review().expect("the page is open").body, review::Body::Wait);
        assert_eq!(asks_nothing(&app.lost()), []);
        let id = asked_by_itself(&app.connects(all_well(), vec![nothing_known]));
        leads_to_the_status(&mut app, id, &show, "a new connection");
    }

    /// RP-E62. Next is what goes on with a show that is picked in the list.
    #[test]
    fn a_show_that_was_only_picked_stays_a_pick() {
        let doc = two_discs()[1].clone();
        let show = ReviewDoc { job: OTHER.into(), ..document("a-show") };
        let news: [(&str, fn(&mut App, JobSummary) -> Vec<Command>); 2] = [
            ("the job changed", |app, job| app.job(JobSummary { title: Some("Kettles".into()), ..job })),
            ("a new connection", |app, job| {
                assert_eq!(asks_nothing(&app.lost()), []);
                app.connects(all_well(), vec![job])
            }),
        ];
        for (name, comes) in news {
            let mut app = App::reviewing(std::slice::from_ref(&doc));
            let pick = review::Press::Choose { field: IDENTITY_ID.into(), word: "tv 900003".into() };
            assert_eq!(app.does(pick), [], "{name}");
            let before = app.review().expect("the page is open").body;
            let id = asked_by_itself(&comes(&mut app, held(&doc)));
            assert_eq!(app.came(answer(id, Ok(json!(doc)))), [], "{name}");
            assert_eq!(app.review().expect("the page is open").body, before, "{name}");
            let (id, request) = sent(&app.does(review::Press::Next)[0]);
            let Request::Review { with, .. } = request else { panic!("{name}: {request:?}") };
            assert_eq!(with.identity.map(|identity| identity.id), Some(900_003), "{name}");
            let commands = app.came(answer(id, Ok(json!(show))));
            assert_eq!(commands, [text_window(OTHER), Command::ShowPage(Page::Status)], "{name}");
        }
    }

    /// What there is to do besides the timer and the log.
    fn asks_nothing(commands: &[Command]) -> Vec<Command> {
        let other = |command: &&Command| !matches!(command, Command::TickIn(_) | Command::Log(_) | Command::Link(_));
        commands.iter().filter(other).cloned().collect()
    }

    /// RP-E58. The entry in the card below says it as well, and that can be out of view.
    #[test]
    fn the_way_to_the_next_disc_says_that_it_waits() {
        let doc = document("nothing-asked");
        let show = ReviewDoc { job: OTHER.into(), ..document("a-show") };
        let mut app = App::reviewing(&[doc, show.clone()]);
        assert_eq!(app.answers(), [Command::ShowPage(Page::Status)]);
        let next = |app: &App| app.page().banner.and_then(|banner| banner.next).expect("another disc waits");
        let before = next(&app);
        assert!(!before.waits && before.label().starts_with("Answer the next one: "), "{before:?}");
        let id = looks_at(&app.on(Event::Pressed(before.press())));
        let now = next(&app);
        assert_eq!((now.waits, now.label().as_str(), now.press()), (true, words::BUTTON_ONE_MOMENT, before.press()));
        // The window opens, and the line stays with its button.
        let commands = app.came(answer(id, Ok(json!(show))));
        assert_eq!(commands, [text_window(OTHER), Command::ShowPage(Page::Status)]);
        assert_eq!(next(&app), before);
        // Another disc that is looked at is none of its business.
        let third = ReviewDoc { job: "third".into(), ..show };
        app.job(JobSummary { created_unix: at(20, 10), ..held(&third) });
        looks_at(&app.on(Event::Pressed(Press::Answer(third.job))));
        assert_eq!(next(&app), before);
    }

    /// The window's own tests have this session, and nothing else shows them that it is right.
    #[test]
    fn the_session_of_the_samples_has_two_discs() {
        let mut app = App { session: samples::session(), now: samples::NOW };
        assert_eq!(app.session.key_of("lighthouse", app.now).as_deref(), Some("lighthouse"));
        assert_eq!(app.on(Event::OpenReview("lighthouse".into())), [Command::ShowPage(Page::Status)]);
        assert_eq!(app.session.key_of("kettles", app.now).as_deref(), Some("kettles"));
        assert_eq!(asked_of(&app.on(Event::OpenReview("kettles".into()))).1, "kettles");
    }

    #[test]
    fn a_disc_without_a_question_opens_the_status() {
        let [doc, other] = two_discs();
        let mut app = App::reviewing(&[doc, other.clone()]);
        app.job(JobSummary { answered: true, ..held(&other) });
        app.job(lighthouse(app.now, State::Remuxing));
        // Answered elsewhere, one that goes on, and one that the engine does not have any more.
        for job in [&other.job, "lighthouse", "gone"] {
            assert_eq!(app.on(Event::OpenReview(job.to_string())), [Command::ShowPage(Page::Status)], "{job}");
            assert_eq!((app.review(), app.page().banner), (None, None), "{job}");
        }
    }

    #[test]
    fn an_answer_goes_to_who_asked() {
        let doc = document("kettles");
        let mut app = App::holding(std::slice::from_ref(&doc));
        let commands = app.on(Event::OpenReview(doc.job.clone()));
        let of_the_page = sent(&commands[1]).0;
        let of_a_button = app.sends(check());
        let waits = |app: &App| (app.button(&check()).expect("the button").1, app.review().expect("the page").body);
        assert_eq!(waits(&app), (true, review::Body::Wait));
        assert_eq!(app.came(answer(of_a_button, Ok(Value::Null))), []);
        assert_eq!(waits(&app), (false, review::Body::Wait));
        assert_eq!(app.came(answer(of_the_page, Ok(json!(doc)))), []);
        assert!(matches!(waits(&app), (false, review::Body::Question(_))));

        // The next engine is an older one. The page stays open, and hears nothing of what the link asked.
        app.lost();
        app.on(Event::Pipe(PipeEvent::Connected));
        app.came(other_version(OLDER));
        let of_the_link = app.sends(restart());
        let shown = |app: &App| app.review().map(|page| (page.number, page.body)).expect("the page is open");
        let before = shown(&app);
        assert_eq!(app.came(answer(of_the_link, Err("a job is running"))), []);
        assert!(app.shows(words::UPDATE_BY_ITSELF));
        assert_eq!(shown(&app), before);
    }

    #[test]
    fn the_status_thanks_once() {
        let docs = two_discs();
        let mut app = App::reviewing(&docs);
        let before = app.page();
        assert_eq!(app.answers(), [Command::ShowPage(Page::Status)]);
        assert_eq!((app.review(), app.page().banner), (None, thanks(the_other())));
        // The window says that it shows the page, and the time goes on.
        assert_eq!(app.on(Event::PageShown(Page::Status)), []);
        app.on(Event::Tick);
        let now = app.page();
        assert_eq!(now.banner, thanks(the_other()));
        let said = news(&before, &now, "").expect("somebody who does not see it hears it");
        assert!(said.starts_with("Thank you. lazymkv goes on with Seven Quiet Kettles."), "{said}");
        assert_eq!(news(&now, &now, &said), None);
        // "Answer the next one", which is an "Answer" like the one in the list. The line goes with the page.
        let next = Press::Answer(OTHER.into());
        assert!(now.offers(&next));
        assert_eq!(asked_of(&app.on(Event::Pressed(next))).1, OTHER);
        assert_eq!(app.on(Event::PageShown(Page::Review)), []);
        assert_eq!((app.review().map(|page| page.job), app.page().banner), (Some(OTHER.into()), None));
    }

    /// RP-E56. All that stands below the line would jump up under the mouse of whoever presses something there.
    #[test]
    fn the_thanks_stay_while_the_status_page_is_shown() {
        let docs = [document("nothing-asked"), two_discs()[1].clone()];
        let mut app = App::reviewing(&docs);
        app.answers();
        // A button of the page, and one that is gone.
        for press in [check(), stop()] {
            app.on(Event::Pressed(press));
            assert_eq!(app.page().banner, thanks(the_other()));
        }
        // A message about the disc that was just answered leads to this very page.
        for job in [&docs[0].job, "gone"] {
            assert_eq!(app.on(Event::OpenReview(job.to_string())), [Command::ShowPage(Page::Status)], "{job}");
            assert_eq!(app.page().banner, thanks(the_other()));
        }
        // What becomes of the next disc takes its place, here before the window could show the page about it.
        app.on(Event::OpenReview(OTHER.into()));
        assert_eq!(app.page().banner, thanks(the_other()));
        let deleted = JobSummary { state: State::Discarded, ..held(&docs[1]) };
        assert_eq!(app.job(deleted), [Command::ShowPage(Page::Status)]);
        let banner = app.page().banner.expect("what became of it");
        assert!(banner.text.ends_with(" is deleted.") && banner.next.is_none(), "{banner:?}");
    }

    /// RP-E56. "lazymkv goes on with …" is not true above a card where that disc waits for an answer.
    #[test]
    fn the_thanks_go_when_their_disc_asks_again() {
        let docs = two_discs();
        let asks = || held(&docs[0]);
        let is_answered = || JobSummary { answered: true, ..asks() };
        let mut app = App::reviewing(&docs);
        assert_eq!(app.answers(), [Command::ShowPage(Page::Status)]);
        // For as long as it goes on, whatever else the engine tells of it.
        for goes_on in [is_answered(), JobSummary { state: State::Remuxing, ..asks() }] {
            app.job(goes_on);
            assert_eq!(app.page().banner, thanks(the_other()));
        }
        app.job(asks());
        assert_eq!(app.page().banner, None);
        // Somebody answers that elsewhere. The line was about the answers before, and is over.
        app.job(is_answered());
        assert_eq!(app.page().banner, None);

        // The engine could not save the answers. It has taken them all the same, and says nothing of the disc.
        let mut app = App::reviewing(&docs);
        let (id, _) = sent(&app.does(review::Press::Send)[0]);
        assert_eq!(app.came(answer(id, Ok(Value::Null))), [Command::ShowPage(Page::Status)]);
        assert_eq!((app.review(), app.page().banner), (None, None));

        // The next connection is what tells of it.
        let mut app = App::reviewing(&docs);
        app.answers();
        app.lost();
        assert_eq!(app.page().banner, thanks(None));
        app.connects(all_well(), docs.iter().map(held).collect());
        assert_eq!(app.page().banner, None);
    }

    /// The disc that is offered can be answered elsewhere, and nothing is known of it without the engine.
    #[test]
    fn the_next_disc_is_offered_while_it_asks() {
        let [doc, other] = two_discs();
        let mut app = App::reviewing(&[doc.clone(), other.clone()]);
        app.answers();
        app.job(JobSummary { answered: true, ..held(&other) });
        assert_eq!(app.page().banner, thanks(None));
        app.job(held(&other));
        assert_eq!(app.page().banner, thanks(the_other()));
        app.lost();
        assert_eq!(app.page().banner, thanks(None));
        app.connects(all_well(), vec![held(&other)]);
        assert_eq!(app.page().banner, thanks(the_other()));
    }

    /// It is looked up when the page is made, with its title of that moment, and not when the disc before it was left.
    #[test]
    fn the_next_disc_is_the_one_that_waits_now() {
        const THIRD: &str = "0123456789abcdef0123456789abcdef-3";
        let [doc, other] = two_discs();
        let third = ReviewDoc { job: THIRD.into(), ..document("kettles") };
        let mut app = App::reviewing(&[doc.clone(), other.clone(), third]);
        app.answers();
        assert_eq!(app.page().banner, thanks(the_other()));
        app.job(JobSummary { answered: true, ..held(&other) });
        let the_third = NextDisc { job: THIRD.into(), title: "Seven Quiet Kettles".into(), waits: false };
        assert_eq!(app.page().banner, thanks(Some(the_third)));
        // The title comes when the disc has one.
        app.job(JobSummary { title: Some("Winter at Tin Harbour".into()), review_reasons: Vec::new(), ..held(&other) });
        let titled = NextDisc { job: OTHER.into(), title: "Winter at Tin Harbour".into(), waits: false };
        assert_eq!(app.page().banner, thanks(Some(titled)));
        // Never the one that the line is about: where that asks something again, there is no line (RP-E56).
        app.job(held(&doc));
        assert_eq!(app.page().banner, None);
    }

    /// The engine may not have said yet that it has the answers of a disc whose page was left meanwhile.
    #[test]
    fn a_disc_whose_answers_are_on_their_way_is_not_offered() {
        let first = document("nothing-asked");
        let second = ReviewDoc { job: OTHER.into(), ..first.clone() };
        let mut app = App::reviewing(&[first.clone(), second.clone()]);
        let commands = app.does(review::Press::Send);
        let (on_its_way, _) = sent(&commands[0]);
        app.does(review::Press::Later);
        app.opens(&second);
        app.answers();
        assert_eq!(app.page().banner, thanks(None));
        // They were refused, so it waits again.
        app.came(answer(on_its_way, Err("a step is running")));
        let next = NextDisc { job: first.job, title: "Seven Quiet Kettles".into(), waits: false };
        assert_eq!(app.page().banner, thanks(Some(next)));
    }

    /// The bar of the window leads away from every page, so a second question holds nobody.
    #[test]
    fn a_second_question_holds_nobody_on_the_page() {
        for leaves in [review::Press::Later, review::Press::ToStatus] {
            let mut app = App::reviewing(&[document("nothing-asked")]);
            app.does(review::Press::Delete);
            assert!(matches!(app.review().expect("the page is open").body, review::Body::Sure(_)));
            assert_eq!(app.does(leaves.clone()), [Command::ShowPage(Page::Status)], "{leaves:?}");
            assert_eq!(app.review(), None);
        }
    }

    /// A log can have an event and a command by accident, and then no job's ID and nothing that somebody typed.
    #[test]
    fn a_debug_text_names_no_job() {
        let payload = json!({ "job": OTHER, "query": "Kettles" });
        let said = [
            format!("{:?}", Event::OpenReview(OTHER.into())),
            format!("{:?}", Command::Do(Do::Send { id: 7, kind: "identity_search", payload })),
            format!("{:?}", Do::Ask { id: 8, question: "Delete the copy of Kettles?".into(), about: stop() }),
            format!("{:?}", Do::Open(vec!["review".into(), OTHER.into()])),
            format!("{:?}", Do::Tell("Kettles".into())),
            format!("{:?}", [Do::CopiesAgain(OTHER.into()), Do::TriesAgain(OTHER.into()), Do::Checked]),
        ];
        for said in &said {
            assert!(!["Kettles", "0123", "lighthouse"].iter().any(|private| said.contains(private)), "{said}");
        }
        // What helps to find a fault is there.
        assert!(said[0].contains("OpenReview") && said[1].contains("identity_search") && said[1].contains('7'));
        assert!(said[2].contains("Ask") && said[2].contains('8'), "{}", said[2]);
        // The others are as before.
        assert_eq!(format!("{:?}", Event::Window(true)), "Window(true)");
        assert_eq!(format!("{:?}", Event::Confirmed(check(), true)), "Confirmed(CheckAgain(None), true)");
    }

    #[test]
    fn another_page_hides_it() {
        let docs = two_discs();
        let mut app = App::reviewing(&docs);
        app.answers();
        assert_eq!(app.on(Event::PageShown(Page::Help)), []);
        assert_eq!(app.page().banner, None);
        assert_eq!(app.on(Event::PageShown(Page::Status)), []);
        assert_eq!(app.page().banner, None);

        // A conversation that ends while another page is shown changes no page, and says nothing later.
        for hides in [Event::PageShown(Page::Help), Event::PageShown(Page::Status), Event::Window(false)] {
            let mut app = App::reviewing(&docs);
            assert_eq!(app.on(Event::PageShown(Page::Review)), []);
            assert!(app.review().is_some());
            assert_eq!(app.on(hides.clone()), [], "{hides:?}");
            assert_eq!(app.review(), None);
            assert_eq!(app.job(JobSummary { answered: true, ..held(&docs[0]) }), [], "{hides:?}");
            assert_eq!(app.page().banner, None);
        }
        // One that did not end goes on where it was.
        let doc = document("everything");
        let mut app = App::reviewing(std::slice::from_ref(&doc));
        app.does(review::Press::Choose { field: FOLDER_ID.into(), word: "new".into() });
        app.does(review::Press::Next);
        let before = app.review().expect("the page is open");
        app.on(Event::PageShown(Page::Help));
        app.opens(&doc);
        assert_eq!(app.review().expect("the page is open").body, before.body);
        // The window shows the page of a conversation that is over: there is nothing on it.
        let mut app = App::reviewing(&docs);
        app.on(Event::PageShown(Page::Help));
        assert_eq!(app.on(Event::PageShown(Page::Review)), [Command::ShowPage(Page::Status)]);
    }

    /// What was said when the window was closed is no news when it opens again.
    #[test]
    fn a_closed_window_thanks_nobody() {
        let mut app = App::reviewing(&two_discs());
        app.answers();
        app.on(Event::Window(true));
        assert!(app.page().banner.is_some());
        app.on(Event::Window(false));
        app.on(Event::Window(true));
        assert_eq!(app.page().banner, None);
    }

    /// RP-R9. The ID goes through a command line, as with the button of the status page (SP-R22).
    #[test]
    fn a_show_opens_the_text_window() {
        let opens = Do::Open(vec!["review".into(), OTHER.into()]);
        for (job, does) in [(OTHER, opens), ("a & b", Do::Tell(words::SHEET_NOT_OPENED.into()))] {
            let doc = ReviewDoc { job: job.into(), ..document("a-show") };
            let mut app = App::holding(std::slice::from_ref(&doc));
            let commands = app.on(Event::OpenReview(doc.job.clone()));
            let commands = app.came(answer(sent(&commands[1]).0, Ok(json!(doc))));
            assert_eq!(commands, [Command::Do(does), Command::ShowPage(Page::Status)]);
            assert_eq!((app.review(), app.page().banner), (None, None));
        }
    }

    /// RP-E3: a press that comes late can be for a button that is not there any more.
    #[test]
    fn a_press_that_the_page_does_not_have_counts_for_nothing() {
        let doc = document("unknown");
        let mut app = App::reviewing(std::slice::from_ref(&doc));
        let address = |app: &App| match app.review().expect("the page is open").body {
            review::Body::Question(asked) => {
                asked.open.iter().flat_map(|group| &group.answers).find_map(|answer| answer.look_up.clone())
            }
            _ => None,
        };
        let there = address(&app).expect("an answer to look up");
        let looks = |address: &str| review::Press::LookUp(address.to_string());
        assert_eq!(app.does(looks(&there)), [Command::Review(Wants::LookUp(there.clone()))]);
        assert_eq!(app.does(looks("https://example.org/")), []);
        // And none counts without a page.
        let page = app.review().expect("the page is open").number;
        app.on(Event::PageShown(Page::Help));
        assert_eq!(app.on(Event::Review(Did::Pressed { page, press: looks(&there) })), []);
    }

    /// The group of the open question that has the first video to be played.
    fn to_play(app: &App) -> review::Group {
        match app.review().expect("the page is open").body {
            review::Body::Question(asked) => {
                let mut groups = asked.open.into_iter().filter(|group| group.play.is_some());
                groups.next().expect("a video that can be played")
            }
            other => panic!("the question, not {other:?}"),
        }
    }

    /// Plays that video in this second after nine, or shows its folder. Gives the number of what is started.
    fn starts(app: &mut App, second: u64, in_folder: bool) -> Option<u64> {
        let group = to_play(app);
        let (field, play) = (group.field, group.play.expect("it can be played"));
        let press = match in_folder {
            true => review::Press::ShowFolder { field, path: play.path.expect("Play was pressed") },
            false => review::Press::Play { field, video: play.video },
        };
        app.now = at(21, 0) + second;
        match (&app.does(press)[..], in_folder) {
            ([Command::Review(Wants::ShowInFolder { id, .. })], true) => Some(*id),
            ([Command::Review(Wants::OpenVideo { id, .. })], false) => Some(*id),
            ([], _) => None,
            (other, _) => panic!("{other:?}"),
        }
    }

    /// The app hears what became of the start `id`. Gives what the page says at the video then.
    fn hears_of(app: &mut App, second: u64, id: u64, went: bool) -> Option<String> {
        app.now = at(21, 0) + second;
        let (job, field) = (app.review().expect("the page is open").job, to_play(app).field);
        assert_eq!(app.on(Event::Review(Did::Opened { id, job, field, went })), []);
        to_play(app).problem
    }

    const DID_NOT_GO: Option<&str> = Some(crate::words::review::VIDEO_NOT_OPENED);

    /// RP-E50. A press that comes too soon still leaves the line with the path on the page.
    #[test]
    fn a_second_press_of_play_starts_no_second_player() {
        let mut app = App::reviewing(&[document("kettles")]);
        let id = starts(&mut app, 1, false).expect("the first press plays it");
        // The share sleeps, so nothing is there for a while.
        assert_eq!(starts(&mut app, 20, false), None);
        assert_eq!(hears_of(&mut app, 30, id, true), None);
        assert_eq!([31, 32].map(|second| starts(&mut app, second, false)), [None, None]);
        let id = starts(&mut app, 33, false).expect("two seconds are over");
        // One that did not go is tried again at once.
        assert_eq!(hears_of(&mut app, 33, id, false).as_deref(), DID_NOT_GO);
        assert!(starts(&mut app, 33, false).is_some());
        // The folder is another button. Its answer is its own, also where it comes first.
        let folder = starts(&mut app, 34, true).expect("the folder");
        assert_eq!(starts(&mut app, 34, true), None);
        assert_eq!(hears_of(&mut app, 34, folder, false).as_deref(), DID_NOT_GO);
        assert_eq!(starts(&mut app, 34, false), None);
        assert!(starts(&mut app, 34, true).is_some());
        assert!(to_play(&app).play.is_some_and(|play| play.path.is_some()));
    }

    /// Windows can hold the look at a file on a share that is gone for minutes.
    #[test]
    fn a_start_that_hangs_can_be_tried_again() {
        let mut app = App::reviewing(&[document("kettles")]);
        let first = starts(&mut app, 0, false).expect("the first press plays it");
        assert_eq!(starts(&mut app, 59, false), None);
        let second = starts(&mut app, 60, false).expect("a minute is over");
        // The share is back, and only then the first look fails. The page waits for the second one.
        assert_eq!(hears_of(&mut app, 61, first, false), None);
        assert_eq!(starts(&mut app, 61, false), None);
        assert_eq!(hears_of(&mut app, 62, second, true), None);
        // Whoever did not press again still hears of the first one.
        let only = starts(&mut app, 70, false).expect("it plays once more");
        assert_eq!(hears_of(&mut app, 200, only, false).as_deref(), DID_NOT_GO);
    }

    /// The engine is gone, and somebody clicks on a message of its last minute.
    #[test]
    fn without_the_engine_a_page_opens_as_it_was() {
        let [doc, other] = two_discs();
        let mut app = App::reviewing(&[doc.clone(), other]);
        let before = app.review().expect("the page is open");
        app.on(Event::PageShown(Page::Status));
        app.lost();
        let opens = |app: &mut App, job: &str| app.on(Event::OpenReview(job.to_string()));
        assert_eq!(opens(&mut app, &doc.job), [Command::ShowPage(Page::Review)]);
        let away = app.review().expect("the page is open again");
        assert_eq!((&away.body, away.sign.lit), (&before.body, false));
        // Nothing is known of the other one, whose page was never open.
        assert_eq!(opens(&mut app, OTHER), [Command::ShowPage(Page::Status)]);
        assert_eq!(app.review(), None);
        // The engine is back, and the page that is shown goes on.
        opens(&mut app, &doc.job);
        app.on(Event::Pipe(PipeEvent::Connected));
        let snapshot = Snapshot { jobs: vec![held(&doc)], overview: all_well() };
        let commands = app.came(Incoming::Snapshot(Box::new(snapshot)));
        let [Command::Log("connected"), request] = &commands[..] else { panic!("{commands:?}") };
        assert!(matches!(sent(request).1, Request::Review { job, .. } if job == doc.job));
        // One that was left before its document came has nothing to show.
        let mut app = App::holding(std::slice::from_ref(&doc));
        opens(&mut app, &doc.job);
        app.on(Event::PageShown(Page::Status));
        app.lost();
        assert_eq!(opens(&mut app, &doc.job), [Command::ShowPage(Page::Status)]);
        assert_eq!(app.review(), None);
    }

    /// An engine that says that it stops is away too, though the app still has what it told.
    #[test]
    fn an_engine_that_stops_opens_no_page_that_was_never_open() {
        let docs = two_discs();
        let mut app = App::reviewing(&docs);
        app.on(Event::PageShown(Page::Status));
        app.came(Incoming::Stopping(StopReason::Update));
        assert_eq!(app.on(Event::OpenReview(OTHER.into())), [Command::ShowPage(Page::Status)]);
        assert_eq!(app.review(), None);
        assert_eq!(app.on(Event::OpenReview(docs[0].job.clone())), [Command::ShowPage(Page::Review)]);
        assert!(app.review().is_some_and(|page| !page.sign.lit));
    }

    /// The disc still stands under "Waiting for you" then, and its page says why when it opens.
    #[test]
    fn a_refusal_that_nobody_saw_is_said_when_the_page_opens() {
        let doc = document("nothing-asked");
        let mut app = App::reviewing(std::slice::from_ref(&doc));
        let (id, _) = sent(&app.does(review::Press::Send)[0]);
        app.does(review::Press::Later);
        let status = app.page();
        assert_eq!(app.came(answer(id, Err("a step is running"))), []);
        assert_eq!(app.page().cards, status.cards);
        assert!(app.page().offers(&Press::Answer(doc.job.clone())));
        assert_eq!(app.on(Event::OpenReview(doc.job.clone())), [Command::ShowPage(Page::Review)]);
        let page = app.review().expect("the page is open");
        let notice = page.notice.as_ref().expect("it says why");
        assert!(notice.text.contains("a step is running"), "{notice:?}");
        // The answers can go out again.
        assert!(page.offers(&review::Press::Send));
    }

    #[test]
    fn news_of_a_job_reaches_its_conversation() {
        let [doc, other] = [document("everything"), two_discs()[1].clone()];
        let mut app = App::reviewing(&[doc.clone(), other.clone()]);
        // Its questions are others now.
        let changed = JobSummary { review_reasons: vec![ReviewReason::SubtitleAmbiguous], ..held(&doc) };
        let commands = app.job(changed.clone());
        let [request] = &commands[..] else { panic!("one request, not {commands:?}") };
        assert!(matches!(sent(request).1, Request::Review { job, .. } if job == doc.job));
        assert_eq!(app.job(held(&other)), []);
        // It goes on, for example since somebody answered in the text window.
        let before = app.page();
        assert_eq!(app.job(JobSummary { state: State::Remuxing, ..changed }), [Command::ShowPage(Page::Status)]);
        let text = "Seven Quiet Kettles needs no answer any more.".to_string();
        assert_eq!(app.review(), None);
        assert_eq!(app.page().banner, Some(Banner { text: text.clone(), next: the_other() }));
        assert!(news(&before, &app.page(), "").expect("it is said").starts_with(&text));
    }

    #[test]
    fn the_page_outlives_the_engine() {
        let doc = document("everything");
        let mut app = App::reviewing(std::slice::from_ref(&doc));
        app.does(review::Press::Choose { field: FOLDER_ID.into(), word: "new".into() });
        app.does(review::Press::Next);
        let before = app.review().expect("the page is open");
        app.lost();
        let away = app.review().expect("the page is still open");
        assert_eq!((&away.body, away.number), (&before.body, before.number));
        assert!(before.sign.lit && !away.sign.lit);
        // Nothing goes out, and nothing is asked while the engine is not back.
        assert_eq!(app.does(review::Press::Next), []);
        app.on(Event::Tick);
        let hello = app.on(Event::Pipe(PipeEvent::Connected));
        assert!(matches!(sent(&hello[0]).1, Request::Hello { .. }));
        let snapshot = Snapshot { jobs: vec![held(&doc)], overview: all_well() };
        let commands = app.came(Incoming::Snapshot(Box::new(snapshot)));
        let [Command::Log("connected"), request] = &commands[..] else { panic!("{commands:?}") };
        let (id, request) = sent(request);
        assert!(matches!(request, Request::Review { job, .. } if job == doc.job));
        assert_eq!(app.came(answer(id, Ok(json!(doc)))), []);
        let after = app.review().expect("the page is still open");
        assert_eq!((after.body, after.list, after.sign), (before.body, before.list, before.sign));

        // The engine came back without the disc: somebody deleted its copy meanwhile.
        app.lost();
        app.on(Event::Pipe(PipeEvent::Connected));
        let snapshot = Snapshot { jobs: Vec::new(), overview: all_well() };
        let commands = app.came(Incoming::Snapshot(Box::new(snapshot)));
        assert_eq!(commands, [Command::Log("connected"), Command::ShowPage(Page::Status)]);
        assert!(app.review().is_none() && app.page().banner.is_some());
    }

    /// The link gives up a connection in other ways too, and then no answer comes either.
    #[test]
    fn a_page_waits_for_no_answer_of_an_engine_that_stops() {
        let doc = document("nothing-asked");
        let mut app = App::reviewing(std::slice::from_ref(&doc));
        let commands = app.does(review::Press::Send);
        let id = sent(&commands[0]).0;
        app.came(Incoming::Stopping(StopReason::Update));
        assert_eq!(app.came(answer(id, Ok(Value::Null))), []);
        assert!(app.review().is_some());
    }

    /// A request that the engine was too busy for goes out once more by itself.
    #[test]
    fn the_page_has_its_ticks() {
        let doc = document("damaged");
        let mut app = App::holding(std::slice::from_ref(&doc));
        let commands = app.on(Event::OpenReview(doc.job.clone()));
        let id = sent(&commands[1]).0;
        let busy = Refused {
            message: "busy".into(),
            code: Some(lazymkv_core::refusal::RefusalCode::Busy),
            about: None,
        };
        assert_eq!(app.came(Incoming::Answer { id, result: Err(busy) }), []);
        let again = (0..5).flat_map(|_| app.on(Event::Tick)).filter(|command| !matches!(command, Command::TickIn(_)));
        let again: Vec<Command> = again.collect();
        let [request] = &again[..] else { panic!("one request, not {again:?}") };
        assert!(matches!(sent(request).1, Request::Review { .. }));
        // What the user does beside its answers leaves as it is.
        assert_eq!(app.came(answer(sent(request).0, Ok(json!(doc)))), []);
        app.does(review::Press::Choose { field: DAMAGE_ID.into(), word: "use".into() });
        assert!(app.review().expect("the page is open").offers(&review::Press::Next));
    }
}
