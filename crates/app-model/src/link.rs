//! Whether the engine is there, and what the app does about it (design part 7.3; Rulings SP-R1 to SP-R8, SP-R32). No
//! input, no output and no thread: the caller feeds events with the time and carries out the commands.
//!
//! Three things are easy to get wrong here. Only a press starts an engine. An engine that ends goes on answering its
//! pipe for a while, so a start that the user asked for must outlast what the old one says. And a wait is measured on
//! a clock that only goes forward, so that a PC whose time is set back does not wait for hours.

use lazymkv_core::ipc::{StartRefused, StopReason};
use lazymkv_core::toolver::{standing, Standing};
use lazymkv_platform::{ConnectError, RunError, TaskState};

/// How long an open connection may go without a snapshot that this app can read; then it counts as refused (SP-R2).
/// An engine opens its pipe first and answers after MakeMKV's first look at the drives, which took 5 to 12 seconds in
/// 80 recorded starts. Told earlier, the user of a slow PC would read that somebody else runs it (SP-E69).
const SILENCE_S: u64 = 30;
/// How long an engine gets to come up, or to come back, before the page says that it did not. For as long the app looks
/// for it every second.
const COMES_UP_S: u64 = 30;
/// How often the app looks for the engine after that, and while the pipe refuses it, and how often it asks for a start
/// again: Task Scheduler ignores a start while the old engine's process is still ending (SP-R3).
const AGAIN_S: u64 = 5;
/// How often an engine of another version that has work is asked again to restart (SP-R6).
const ASK_RESTART_AGAIN_S: u64 = 60;
/// How long the page says that lazymkv is being updated before the app ends (SP-R5).
const UPDATING_S: u64 = 3;

/// The connection to the engine, as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// The app looks for an engine: it has just started, or the engine went away without a word.
    Looking,
    /// An engine was asked to start, or is restarting.
    Starting,
    /// The engine is there and has this app's version.
    Live,
    /// Nothing listens on the pipe.
    NotRunning {
        /// When the engine went, in Unix seconds; None when this app never saw one.
        stopped: Option<u64>,
        /// The engine's task. `Ready` until Task Scheduler has answered, and when it gives no answer: a press on
        /// "Start lazymkv" then finds out.
        task: TaskState,
        /// Why an engine that tried to start since then refused to.
        reason: Option<String>,
    },
    /// A start that the user asked for brought no engine.
    DidNotStart {
        /// Why, if it is known.
        reason: Option<String>,
    },
    /// Something holds the pipe, and does not let this app in or says nothing.
    Unreachable,
    /// The engine is being replaced; the app ends in a moment.
    Updating,
    /// The engine and the app are not of one version.
    OtherVersion {
        /// The engine has no work, as far as it said.
        idle: bool,
        /// The user wants the restart, and the engine has to finish its work first.
        asked: bool,
        /// The app can do nothing more: only a restart of the PC helps.
        hopeless: bool,
    },
}

/// A button that is about the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LinkPress {
    /// Start the engine, for the first time or again.
    Start,
    /// Register the tasks again, and then start the engine.
    Repair,
    /// Look for the engine now.
    TryAgain,
    /// Restart the older of engine and app.
    Restart,
}

/// What happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkEvent {
    /// The answer to [`LinkCommand::Connect`]: the pipe is open.
    Connected,
    /// The answer to [`LinkCommand::Connect`]: it is not.
    NoConnection(ConnectError),
    /// The open connection ended.
    Lost,
    /// The engine said something that concerns the connection.
    Came(Heard),
    /// The answer to [`LinkCommand::RunEngine`]. Ok says only that Task Scheduler took the request.
    EngineRun(Result<(), RunError>),
    /// The answer to [`LinkCommand::RunApp`].
    AppRun(Result<(), RunError>),
    /// The answer to [`LinkCommand::LookAtTask`].
    Task(Result<TaskState, String>),
    /// The answer to [`LinkCommand::Repair`].
    Repaired(Result<(), String>),
    /// The answer to [`LinkCommand::ReadRefusal`].
    Refusal(Option<StartRefused>),
    /// The engine's answer to [`LinkCommand::AskRestart`].
    RestartAnswer(Result<(), String>),
    /// The user pressed a button.
    Pressed(LinkPress),
    /// Time went by. It comes about once a second while the link is not [`Link::Live`]; nothing here counts them.
    Tick,
}

/// What the engine said, as far as it concerns the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// A snapshot of an engine of this app's version, which this app can read.
    Snapshot,
    /// A line of an engine of another version, as `Incoming::OtherVersion` has it.
    OtherVersion {
        /// The engine's version; None when it does not say.
        version: Option<String>,
        /// The engine speaks this app's protocol.
        same_protocol: bool,
        /// A job of the engine is in work.
        working: bool,
    },
    /// The engine stops on purpose.
    Stopping(StopReason),
}

/// What the caller is to do. Each command with an answer names the event that carries it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkCommand {
    /// Open the pipe: [`LinkEvent::Connected`] or [`LinkEvent::NoConnection`]. Never given while one is out.
    Connect,
    /// Close the pipe. Nothing of that connection may come any more.
    Disconnect,
    /// Send `hello`.
    SayHello,
    /// Send `shutdown` with the reason `restart`, never with `force`: [`LinkEvent::RestartAnswer`].
    AskRestart,
    /// Run the engine's task: [`LinkEvent::EngineRun`].
    RunEngine,
    /// Ask Task Scheduler for the engine's task: [`LinkEvent::Task`].
    LookAtTask,
    /// Register both tasks: [`LinkEvent::Repaired`].
    Repair,
    /// Read why the last start was refused: [`LinkEvent::Refusal`].
    ReadRefusal,
    /// Let the app's names go and run the app's task: [`LinkEvent::AppRun`]. After an error, take the names back.
    RunApp,
    /// End the app, without `ui_quit`.
    EndApp,
}

/// The pipe, as far as the commands and their answers tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pipe {
    Closed,
    /// A `Connect` is out. Its answer can take as long as a busy pipe is waited for.
    Asked,
    /// Since when on the clock, and whether the engine has said its version.
    Open { since: u64, known: bool },
}

/// What a `Link::Starting` waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Start {
    /// The engine said that it restarts; nobody here asked for that.
    ByItself,
    /// The user wants a start, and the tasks are being repaired first.
    AfterRepair,
    /// The user wants a start, and Task Scheduler was asked for it.
    Asked {
        /// When the task was last run.
        run_at: u64,
        /// Task Scheduler took a request since the press.
        taken: bool,
        /// Why the last request after that one failed. None when it was taken, or when no text says why.
        failure: Option<String>,
    },
}

/// The engine of another version behind the open pipe.
#[derive(Debug)]
struct Other {
    version: Option<String>,
    same_protocol: bool,
    /// The restart that the user wants of it.
    restart: Option<Restart>,
}

#[derive(Debug)]
struct Restart {
    /// When it was last asked for.
    asked_at: u64,
    answered: bool,
}

/// The connection's state and what the app waits for.
#[derive(Debug)]
pub struct Linker {
    own_version: &'static str,
    link: Link,
    pipe: Pipe,
    /// The time of the event before.
    before_unix: Option<u64>,
    /// The seconds that went by since the first event, without the steps back. Every wait is measured on it.
    clock: u64,
    /// When the present wait began: with the first event, a loss, a start or an update.
    since: u64,
    /// When the pipe was last looked for.
    looked_at: Option<u64>,
    /// The last look that failed found a pipe, which did not take this app or said nothing to it.
    refused: bool,
    /// The user pressed "Try again", and no tick has come yet that found the look for it answered. Only for a
    /// `Link::Unreachable`. A refusal comes within a moment, so without the tick nobody would see the button change.
    tries_again: bool,
    /// Only for a `Link::Starting`.
    start: Start,
    /// When the engine that this app saw last went, in Unix seconds.
    stopped: Option<u64>,
    /// When the user's last start was asked for, in Unix seconds.
    started_unix: u64,
    /// The engine behind the open pipe said that it stops, and why.
    stopping: Option<StopReason>,
    /// There while the link is `Link::OtherVersion`.
    other: Option<Other>,
    /// The engine was restarted for its version, so if the versions still differ, it is the app's turn.
    engine_had_its_turn: bool,
    /// A `RunApp` is out.
    app_asked: bool,
    /// `EndApp` was given.
    ended: bool,
}

impl Linker {
    /// `own_version`: the app's version.
    pub fn new(own_version: &'static str) -> Linker {
        Linker {
            own_version,
            link: Link::Looking,
            pipe: Pipe::Closed,
            before_unix: None,
            clock: 0,
            since: 0,
            looked_at: None,
            refused: false,
            tries_again: false,
            start: Start::ByItself,
            stopped: None,
            started_unix: 0,
            stopping: None,
            other: None,
            engine_had_its_turn: false,
            app_asked: false,
            ended: false,
        }
    }

    /// The connection as it is now.
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// The press whose button is still on the page and which is under way: the user has to see that it was taken
    /// (SP-E67). Every other press changes the link at once.
    pub fn waiting(&self) -> Option<LinkPress> {
        match (&self.link, &self.other) {
            (Link::Unreachable, _) => self.tries_again.then_some(LinkPress::TryAgain),
            // Once the engine has refused, the link itself says that the restart was asked for.
            (Link::OtherVersion { hopeless: false, .. }, Some(other)) => {
                let no_answer = other.restart.as_ref().is_some_and(|restart| !restart.answered);
                (no_answer || self.app_asked).then_some(LinkPress::Restart)
            }
            _ => None,
        }
    }

    /// What there is to do after `event`, which came at `now_unix`. An event that does not fit the state, such as an
    /// answer that comes late, changes nothing.
    pub fn on(&mut self, event: LinkEvent, now_unix: u64) -> Vec<LinkCommand> {
        self.clock += now_unix.saturating_sub(self.before_unix.unwrap_or(now_unix));
        self.before_unix = Some(now_unix);
        // An app that is about to end for an update lets nothing keep it.
        if self.ended || (self.link == Link::Updating && event != LinkEvent::Tick) {
            return Vec::new();
        }
        let commands = self.after(event, now_unix);
        self.tries_again &= self.link == Link::Unreachable;
        commands
    }

    fn after(&mut self, event: LinkEvent, now_unix: u64) -> Vec<LinkCommand> {
        match event {
            LinkEvent::Connected => {
                self.pipe = Pipe::Open { since: self.clock, known: false };
                self.stopping = None;
                vec![LinkCommand::SayHello]
            }
            LinkEvent::NoConnection(error) => self.no_connection(error),
            LinkEvent::Lost => self.lost(now_unix),
            LinkEvent::Came(heard) => {
                self.heard(heard);
                Vec::new()
            }
            LinkEvent::EngineRun(result) => {
                self.engine_run(result);
                Vec::new()
            }
            LinkEvent::AppRun(result) => self.app_run(result),
            LinkEvent::Task(state) => {
                if let Link::NotRunning { task, .. } = &mut self.link {
                    *task = state.unwrap_or(TaskState::Ready);
                }
                Vec::new()
            }
            LinkEvent::Repaired(result) => self.repaired(result, now_unix),
            LinkEvent::Refusal(refusal) => {
                self.refusal(refusal);
                Vec::new()
            }
            LinkEvent::RestartAnswer(result) => {
                self.restart_answer(result);
                Vec::new()
            }
            LinkEvent::Pressed(press) => self.pressed(press, now_unix),
            LinkEvent::Tick => self.tick(),
        }
    }

    fn no_connection(&mut self, error: ConnectError) -> Vec<LinkCommand> {
        if matches!(self.pipe, Pipe::Open { .. }) {
            return Vec::new();
        }
        self.pipe = Pipe::Closed;
        if error != ConnectError::NotRunning {
            self.not_let_in();
            return Vec::new();
        }
        self.refused = false;
        match self.link {
            Link::Unreachable => self.not_running(),
            // After a loss the engine gets its time to come back.
            Link::Looking if self.stopped.is_none() => self.not_running(),
            _ => Vec::new(),
        }
    }

    /// The pipe is there and is not this app's. While a start is waited for that says nothing: the engine that ends
    /// is still in the way, or its pipe is busy.
    fn not_let_in(&mut self) {
        self.refused = true;
        if self.link != Link::Starting {
            self.link = Link::Unreachable;
        }
    }

    /// The page says that nothing runs, from now on; the task's state and the reason follow.
    fn not_running(&mut self) -> Vec<LinkCommand> {
        self.link = Link::NotRunning { stopped: self.stopped, task: TaskState::Ready, reason: None };
        match self.stopped {
            Some(_) => vec![LinkCommand::LookAtTask, LinkCommand::ReadRefusal],
            // Without a loss or a start there is no time that a refusal could be newer than (SP-R8).
            None => vec![LinkCommand::LookAtTask],
        }
    }

    fn lost(&mut self, now_unix: u64) -> Vec<LinkCommand> {
        let Pipe::Open { known, .. } = self.pipe else { return Vec::new() };
        self.pipe = Pipe::Closed;
        let said = self.stopping.take();
        if !known {
            return self.turned_away(said, now_unix);
        }
        self.stopped = Some(now_unix);
        self.since = self.clock;
        let restart = self.other.take().and_then(|other| other.restart);
        match said {
            Some(StopReason::Stop) => self.not_running(),
            _ if restart.is_some() => {
                self.engine_had_its_turn = true;
                self.start(now_unix)
            }
            Some(StopReason::Restart) => {
                self.link = Link::Starting;
                self.start = Start::ByItself;
                Vec::new()
            }
            // `Update` has changed the link when it was said.
            Some(StopReason::Update) | None => {
                self.link = Link::Looking;
                Vec::new()
            }
        }
    }

    /// The connection ended before the engine said its version. An engine that ends does so with everybody who comes,
    /// and says only why it stops. That is news for an app that knows of no engine, and for no other: whoever waits for
    /// a start waits for the next engine.
    fn turned_away(&mut self, said: Option<StopReason>, now_unix: u64) -> Vec<LinkCommand> {
        self.refused = said.is_none();
        let Some(reason) = said else { return Vec::new() };
        if !matches!(self.link, Link::Looking | Link::Unreachable) {
            return Vec::new();
        }
        self.stopped.get_or_insert(now_unix);
        if reason != StopReason::Restart {
            return self.not_running();
        }
        self.since = self.clock;
        self.link = Link::Starting;
        self.start = Start::ByItself;
        Vec::new()
    }

    fn heard(&mut self, heard: Heard) {
        let Pipe::Open { known, .. } = &mut self.pipe else { return };
        match heard {
            Heard::Snapshot => {
                *known = true;
                self.link = Link::Live;
                self.stopped = None;
                self.other = None;
                self.engine_had_its_turn = false;
            }
            Heard::OtherVersion { version, same_protocol, working } => {
                *known = true;
                self.stopped = None;
                match &mut self.other {
                    None => {
                        self.other = Some(Other { version, same_protocol, restart: None });
                        self.link = Link::OtherVersion { idle: !working, asked: false, hopeless: false };
                    }
                    // Only the snapshot tells of the jobs, so nothing after the line with the version is news.
                    Some(other) if other.version.is_none() && version.is_some() => {
                        other.version = version;
                        if let Link::OtherVersion { idle, .. } = &mut self.link {
                            *idle = !working;
                        }
                    }
                    Some(_) => {}
                }
            }
            Heard::Stopping(StopReason::Update) => {
                self.link = Link::Updating;
                self.since = self.clock;
            }
            Heard::Stopping(reason) => self.stopping = Some(reason),
        }
    }

    /// Runs the engine's task because the user wants it: the only way to a `RunEngine` beside its repetition.
    fn start(&mut self, now_unix: u64) -> Vec<LinkCommand> {
        self.link = Link::Starting;
        self.start = Start::Asked { run_at: self.clock, taken: false, failure: None };
        self.since = self.clock;
        self.started_unix = now_unix;
        vec![LinkCommand::RunEngine]
    }

    /// The first answer to a press counts at once. Once a request was taken, a repeat that fails ends nothing: the
    /// program that the task started may be coming up. It is only kept as the reason (SP-E11).
    fn engine_run(&mut self, result: Result<(), RunError>) {
        let (Link::Starting, Start::Asked { taken, failure, .. }) = (&self.link, &mut self.start) else { return };
        match result {
            Ok(()) => {
                *taken = true;
                *failure = None;
            }
            Err(RunError::Missing) if *taken => *failure = None,
            Err(RunError::Failed(reason)) if *taken => *failure = Some(reason),
            Err(RunError::Missing) => {
                self.link = Link::NotRunning { stopped: self.stopped, task: TaskState::Missing, reason: None };
            }
            Err(RunError::Failed(reason)) => self.link = Link::DidNotStart { reason: Some(reason) },
        }
    }

    fn repaired(&mut self, result: Result<(), String>, now_unix: u64) -> Vec<LinkCommand> {
        if self.link != Link::Starting || self.start != Start::AfterRepair {
            return Vec::new();
        }
        match result {
            Ok(()) => self.start(now_unix),
            Err(reason) => {
                self.link = Link::DidNotStart { reason: Some(reason) };
                Vec::new()
            }
        }
    }

    /// Takes the reason of a refused start, unless it is older than what the page tells of (SP-R8). The engine's own
    /// words take the place of a repeat's failure, but not of the answer that ended a start or a repair at once.
    fn refusal(&mut self, refusal: Option<StartRefused>) {
        let (reason, since) = match &mut self.link {
            Link::NotRunning { stopped: Some(stopped), reason, .. } => (reason, *stopped),
            Link::DidNotStart { reason } => (reason, self.started_unix),
            _ => return,
        };
        let Some(refusal) = refusal.filter(|refusal| refusal.time >= since) else { return };
        if reason.is_none() || matches!(self.start, Start::Asked { taken: true, .. }) {
            *reason = Some(refusal.message);
        }
    }

    fn restart_answer(&mut self, result: Result<(), String>) {
        let (Link::OtherVersion { idle, asked, hopeless }, Some(other)) = (&mut self.link, &mut self.other) else {
            return;
        };
        let Some(restart) = &mut other.restart else { return };
        restart.answered = true;
        if result.is_ok() {
            return; // it ends in a moment
        }
        if other.same_protocol {
            // The engine refuses only while it works.
            *idle = false;
            *asked = true;
        } else {
            *hopeless = true;
            other.restart = None;
        }
    }

    /// The new app needs the names that this one let go, so this one ends, whatever the engine did in the meantime.
    fn app_run(&mut self, result: Result<(), RunError>) -> Vec<LinkCommand> {
        if !std::mem::take(&mut self.app_asked) {
            return Vec::new();
        }
        if result.is_ok() {
            self.ended = true;
            return vec![LinkCommand::EndApp];
        }
        if let Link::OtherVersion { hopeless, .. } = &mut self.link {
            *hopeless = true;
        }
        Vec::new()
    }

    fn pressed(&mut self, press: LinkPress, now_unix: u64) -> Vec<LinkCommand> {
        match (press, &self.link) {
            (LinkPress::Start, Link::NotRunning { .. } | Link::DidNotStart { .. }) => self.start(now_unix),
            (LinkPress::Repair, Link::NotRunning { .. } | Link::DidNotStart { .. }) => {
                self.link = Link::Starting;
                self.start = Start::AfterRepair;
                self.since = self.clock;
                vec![LinkCommand::Repair]
            }
            (LinkPress::TryAgain, Link::Unreachable) if !self.tries_again => {
                self.tries_again = true;
                // A look that is out, or a pipe that is open and has said nothing yet, answers this press too.
                if self.pipe == Pipe::Closed { self.look() } else { Vec::new() }
            }
            (LinkPress::Restart, Link::OtherVersion { hopeless: false, .. }) if !self.app_asked => self.restart(),
            _ => Vec::new(),
        }
    }

    /// Restarts the older side, and the other one if that did not help (SP-R6). An engine whose version is missing or
    /// cannot be compared counts as the older one.
    fn restart(&mut self) -> Vec<LinkCommand> {
        let Some(other) = &mut self.other else { return Vec::new() };
        let is_newer = |version: &str| standing(self.own_version, version) == Standing::Below;
        if self.engine_had_its_turn || other.version.as_deref().is_some_and(is_newer) {
            self.app_asked = true;
            return vec![LinkCommand::RunApp];
        }
        if other.restart.as_ref().is_some_and(|restart| !restart.answered) {
            return Vec::new();
        }
        other.restart = Some(Restart { asked_at: self.clock, answered: false });
        vec![LinkCommand::AskRestart]
    }

    fn look(&mut self) -> Vec<LinkCommand> {
        self.pipe = Pipe::Asked;
        self.looked_at = Some(self.clock);
        vec![LinkCommand::Connect]
    }

    fn tick(&mut self) -> Vec<LinkCommand> {
        if self.link == Link::Updating {
            self.ended = self.clock - self.since >= UPDATING_S;
            return if self.ended { vec![LinkCommand::EndApp] } else { Vec::new() };
        }
        let mut commands = Vec::new();
        if matches!(self.pipe, Pipe::Open { since, known: false } if self.clock - since >= SILENCE_S) {
            self.pipe = Pipe::Closed;
            // So that the next look is not at once.
            self.looked_at = Some(self.clock);
            self.not_let_in();
            commands.push(LinkCommand::Disconnect);
        }
        self.tries_again &= self.pipe != Pipe::Closed;
        // An engine that has just opened its pipe is about to say its first word.
        if self.clock - self.since >= COMES_UP_S && !matches!(self.pipe, Pipe::Open { .. }) {
            commands.extend(self.waited_enough());
        }
        commands.extend(self.ask_again());
        if self.pipe == Pipe::Closed && self.look_is_due() {
            commands.extend(self.look());
        }
        commands
    }

    /// The engine had its time to come up or to come back.
    fn waited_enough(&mut self) -> Vec<LinkCommand> {
        match (&self.link, &mut self.start) {
            // A repair ends by itself, and the start comes after it.
            (Link::Starting, Start::AfterRepair) => Vec::new(),
            (Link::Looking | Link::Starting, _) if self.refused => {
                self.link = Link::Unreachable;
                Vec::new()
            }
            (Link::Starting, Start::Asked { failure, .. }) => {
                self.link = Link::DidNotStart { reason: failure.take() };
                vec![LinkCommand::ReadRefusal]
            }
            (Link::Looking | Link::Starting, _) => self.not_running(),
            _ => Vec::new(),
        }
    }

    /// Repeats the start or the restart that the user asked for, while it has not come about.
    fn ask_again(&mut self) -> Option<LinkCommand> {
        match (&mut self.link, &mut self.start, &mut self.other) {
            (Link::Starting, Start::Asked { run_at, .. }, _)
                if self.clock - *run_at >= AGAIN_S && self.clock - self.since < COMES_UP_S =>
            {
                *run_at = self.clock;
                Some(LinkCommand::RunEngine)
            }
            (Link::OtherVersion { hopeless, .. }, _, Some(other)) => {
                let restart = other.restart.as_mut()?;
                if self.clock - restart.asked_at < ASK_RESTART_AGAIN_S {
                    return None;
                }
                if !other.same_protocol && !restart.answered {
                    // No answer at all is a refusal too.
                    *hopeless = true;
                    other.restart = None;
                    return None;
                }
                *restart = Restart { asked_at: self.clock, answered: false };
                Some(LinkCommand::AskRestart)
            }
            _ => None,
        }
    }

    /// Whether it is time to look for the pipe again (SP-R2).
    fn look_is_due(&self) -> bool {
        let Some(looked_at) = self.looked_at else { return true };
        // A look from before the present wait counts as its beginning.
        let looked_often = looked_at.saturating_sub(self.since) < COMES_UP_S;
        let every = if looked_often && self.link != Link::Unreachable { 1 } else { AGAIN_S };
        self.clock - looked_at >= every
    }
}

#[cfg(test)]
mod tests {
    use std::ops::RangeInclusive;

    use lazymkv_platform::ConnectError::{NoTransport, NotElevated, Refused};
    use lazymkv_platform::RunError::{Failed, Missing};

    use super::LinkCommand::*;
    use super::LinkEvent::*;
    use super::*;

    const OWN: &str = "0.2.0";
    const NEVER: [u64; 0] = [];

    /// An event and the second it comes at.
    type Step = (LinkEvent, u64);

    /// The commands that `steps` bring, each with its second, and the link after the last one.
    fn run(steps: &[Step]) -> (Vec<(LinkCommand, u64)>, Link) {
        let mut linker = Linker::new(OWN);
        let mut commands = Vec::new();
        for (event, second) in steps {
            commands.extend(linker.on(event.clone(), *second).into_iter().map(|command| (command, *second)));
        }
        (commands, linker.link().clone())
    }

    /// The link after `steps`.
    fn link(steps: &[Step]) -> Link {
        run(steps).1
    }

    /// The seconds at which `steps` bring `wanted`.
    fn seconds_of(wanted: LinkCommand, steps: &[Step]) -> Vec<u64> {
        run(steps).0.into_iter().filter(|(command, _)| *command == wanted).map(|(_, second)| second).collect()
    }

    fn all_at(second: u64, events: impl IntoIterator<Item = LinkEvent>) -> Vec<Step> {
        events.into_iter().map(|event| (event, second)).collect()
    }

    /// A tick in each second, and nothing answers a `Connect`.
    fn ticks(seconds: RangeInclusive<u64>) -> Vec<Step> {
        seconds.map(|second| (Tick, second)).collect()
    }

    /// A tick in each second, and every look at the pipe ends with `error`.
    fn no_connection(error: ConnectError, seconds: RangeInclusive<u64>) -> Vec<Step> {
        seconds.flat_map(|second| [(Tick, second), (NoConnection(error), second)]).collect()
    }

    /// A tick in each second, and nothing ever listens on the pipe.
    fn nobody(seconds: RangeInclusive<u64>) -> Vec<Step> {
        no_connection(ConnectError::NotRunning, seconds)
    }

    fn live(second: u64) -> Vec<Step> {
        all_at(second, [Connected, Came(Heard::Snapshot)])
    }

    /// An app that finds no engine at its start.
    fn none_there(second: u64) -> Vec<Step> {
        all_at(second, [Tick, NoConnection(ConnectError::NotRunning), Task(Ok(TaskState::Ready))])
    }

    fn other(version: Option<&str>, same_protocol: bool, working: bool) -> LinkEvent {
        Came(Heard::OtherVersion { version: version.map(str::to_string), same_protocol, working })
    }

    /// An open connection to an engine of another version that has no work.
    fn other_engine(version: &str, second: u64) -> Vec<Step> {
        all_at(second, [Connected, other(Some(version), true, false)])
    }

    fn stopping(reason: StopReason) -> LinkEvent {
        Came(Heard::Stopping(reason))
    }

    fn refusal(time: u64) -> LinkEvent {
        Refusal(Some(StartRefused { time, version: OWN.into(), message: "The folder is gone.".into() }))
    }

    fn not_running(stopped: Option<u64>, task: TaskState, reason: Option<&str>) -> Link {
        Link::NotRunning { stopped, task, reason: reason.map(str::to_string) }
    }

    fn did_not_start(reason: Option<&str>) -> Link {
        Link::DidNotStart { reason: reason.map(str::to_string) }
    }

    /// Ways to every `Link` that needs no press, all in second 0.
    fn without_a_press() -> Vec<Vec<Step>> {
        let after_live = |events: Vec<LinkEvent>| [live(0), all_at(0, events)].concat();
        vec![
            Vec::new(),
            after_live(vec![Lost]),
            after_live(vec![stopping(StopReason::Restart), Lost]),
            live(0),
            none_there(0),
            after_live(vec![stopping(StopReason::Stop), Lost]),
            all_at(0, [Tick, NoConnection(Refused)]),
            after_live(vec![stopping(StopReason::Update)]),
            other_engine("0.1.0", 0),
            other_engine("0.3.0", 0),
        ]
    }

    /// Everything that can happen, but a press.
    fn all_but_a_press() -> Vec<LinkEvent> {
        let failed = || Failed("no".to_string());
        vec![
            Connected,
            NoConnection(ConnectError::NotRunning),
            NoConnection(Refused),
            Lost,
            Came(Heard::Snapshot),
            other(Some("0.1.0"), true, false),
            other(Some("0.3.0"), true, true),
            other(None, false, false),
            stopping(StopReason::Stop),
            stopping(StopReason::Restart),
            stopping(StopReason::Update),
            EngineRun(Ok(())),
            EngineRun(Err(Missing)),
            EngineRun(Err(failed())),
            AppRun(Ok(())),
            AppRun(Err(failed())),
            Task(Ok(TaskState::Ready)),
            Task(Ok(TaskState::Missing)),
            Task(Err("no".into())),
            Repaired(Ok(())),
            Repaired(Err("no".into())),
            refusal(1),
            Refusal(None),
            RestartAnswer(Ok(())),
            RestartAnswer(Err("no".into())),
            Tick,
        ]
    }

    #[test]
    fn nothing_listens() {
        let steps = all_at(0, [Tick, NoConnection(ConnectError::NotRunning)]);
        assert_eq!(run(&steps).0, [(Connect, 0), (LookAtTask, 0)]);
        for (answer, task) in [
            (Ok(TaskState::Ready), TaskState::Ready),
            (Ok(TaskState::Off), TaskState::Off),
            (Ok(TaskState::Missing), TaskState::Missing),
            // It is not known, so that "Start lazymkv" is there.
            (Err("no answer".to_string()), TaskState::Ready),
        ] {
            let (commands, link) = run(&[steps.clone(), all_at(1, [Task(answer)])].concat());
            assert_eq!(link, not_running(None, task, None));
            assert_eq!(commands.len(), 2, "{commands:?}");
        }
        // The task is looked at once, however long nothing listens.
        assert_eq!(seconds_of(LookAtTask, &nobody(0..=100)), [0]);
    }

    #[test]
    fn a_start_that_task_scheduler_refuses() {
        let pressed = [none_there(0), all_at(1, [Pressed(LinkPress::Start)])].concat();
        let answered = |error: RunError| [pressed.clone(), all_at(2, [EngineRun(Err(error))]), nobody(3..=60)].concat();
        let off = || Failed("It is off.".into());
        for (error, expected) in [
            (Missing, not_running(None, TaskState::Missing, None)),
            (off(), did_not_start(Some("It is off."))),
        ] {
            let steps = answered(error);
            assert_eq!(link(&steps[..pressed.len() + 1]), expected); // at once
            assert_eq!(link(&steps), expected);
            assert_eq!(seconds_of(RunEngine, &steps), [1]); // and it is not asked for again
        }
    }

    #[test]
    fn a_pipe_that_says_nothing() {
        let steps = [all_at(0, [Tick, Connected]), ticks(1..=29)].concat();
        assert_eq!(run(&steps), (vec![(Connect, 0), (SayHello, 0)], Link::Looking));
        let steps = [steps, ticks(30..=35)].concat();
        let (commands, link) = run(&steps);
        assert_eq!(commands[2..], [(Disconnect, 30), (Connect, 35)]);
        assert_eq!(link, Link::Unreachable);
    }

    /// SP-E69: an engine opens its pipe before MakeMKV's first look at the drives, and answers after it. Until then the
    /// page says what it said before, and does not blame another Windows user.
    #[test]
    fn an_engine_that_starts_slowly_changes_nothing_until_it_speaks() {
        let started = [none_there(0), all_at(0, [Pressed(LinkPress::Start), EngineRun(Ok(()))])].concat();
        for (way, before) in [
            (Vec::new(), Link::Looking),
            ([live(0), all_at(0, [Lost])].concat(), Link::Looking),
            ([live(0), all_at(0, [stopping(StopReason::Restart), Lost])].concat(), Link::Starting),
            (started, Link::Starting),
            (none_there(0), not_running(None, TaskState::Ready, None)),
        ] {
            let opened = [way, all_at(1, [Tick, Connected])].concat();
            let slow = [opened, ticks(2..=30)].concat();
            for second in 2..=30 {
                let until = slow.iter().filter(|(_, at)| *at <= second).cloned().collect::<Vec<_>>();
                assert_eq!(link(&until), before, "second {second}");
            }
            assert_eq!(link(&[slow.clone(), all_at(30, [Came(Heard::Snapshot)])].concat()), Link::Live);
            assert_eq!(link(&[slow, ticks(31..=31)].concat()), Link::Unreachable);
        }
    }

    #[test]
    fn it_keeps_looking() {
        let seconds: Vec<u64> = (0..=30).chain([35, 40]).collect();
        assert_eq!(seconds_of(Connect, &nobody(0..=41)), seconds);
    }

    #[test]
    fn a_start_is_asked_for_again_until_it_is_there() {
        let pressed = all_at(0, [Pressed(LinkPress::Start), EngineRun(Ok(()))]);
        let waiting = [none_there(0), pressed, nobody(1..=26)].concat();
        assert_eq!(link(&waiting), Link::Starting);
        let steps = [waiting, live(27), ticks(28..=100)].concat();
        assert_eq!(seconds_of(RunEngine, &steps), [0, 5, 10, 15, 20, 25]);
        assert_eq!(link(&steps), Link::Live);
    }

    /// The ways to a `RunEngine`, all in second 0.
    fn starts() -> [Vec<Step>; 3] {
        [
            [none_there(0), all_at(0, [Pressed(LinkPress::Start)])].concat(),
            [none_there(0), all_at(0, [Pressed(LinkPress::Repair), Repaired(Ok(()))])].concat(),
            [other_engine("0.1.0", 0), all_at(0, [Pressed(LinkPress::Restart), RestartAnswer(Ok(())), Lost])].concat(),
        ]
    }

    /// Ruling SP-E11. The program that a taken request started still comes up, or the old one still ends.
    #[test]
    fn a_repeat_that_fails_does_not_end_the_start() {
        for way in starts() {
            for error in [Missing, Failed("It runs.".into())] {
                let repeated = [way.clone(), all_at(0, [EngineRun(Ok(()))]), nobody(1..=5)].concat();
                let failed = [repeated, all_at(6, [EngineRun(Err(error.clone()))])].concat();
                assert_eq!(link(&failed), Link::Starting, "{error:?} after {way:?}");
                let steps = [failed, nobody(6..=10), all_at(10, [EngineRun(Err(error))]), nobody(11..=26)].concat();
                assert_eq!(link(&steps), Link::Starting);
                assert_eq!(seconds_of(RunEngine, &steps), [0, 5, 10, 15, 20, 25]);
                assert_eq!(link(&[steps, live(27)].concat()), Link::Live);
            }
        }
    }

    /// Ruling SP-E11. The engine's own words (SP-R8) say more than Task Scheduler's.
    #[test]
    fn a_failed_repeat_is_the_reason_when_no_engine_came() {
        let failed = |reason: &str| EngineRun(Err(Failed(reason.into())));
        let waited = |way: &[Step], answers: &[LinkEvent]| {
            let mut steps = [way.to_vec(), all_at(0, [EngineRun(Ok(()))])].concat();
            for (answer, second) in answers.iter().zip([5, 10, 15]) {
                steps.extend([(Tick, second), (answer.clone(), second)]);
            }
            [steps, nobody(16..=30)].concat()
        };
        for way in starts() {
            let steps = waited(&way, &[failed("It runs.")]);
            assert_eq!(link(&steps), did_not_start(Some("It runs.")), "{way:?}");
            assert_eq!(seconds_of(ReadRefusal, &steps), [30]);
            for (answer, reason) in [(refusal(3), "The folder is gone."), (Refusal(None), "It runs.")] {
                assert_eq!(link(&[steps.clone(), all_at(31, [answer])].concat()), did_not_start(Some(reason)));
            }
        }
        let [way, ..] = starts();
        for (answers, reason) in [
            (vec![failed("It runs."), failed("No answer.")], Some("No answer.")),
            (vec![failed("It runs."), EngineRun(Ok(()))], None),
            (vec![failed("It runs."), EngineRun(Ok(())), failed("No answer.")], Some("No answer.")),
            // It has no text; "Start again" then finds out at once.
            (vec![failed("It runs."), EngineRun(Err(Missing))], None),
        ] {
            assert_eq!(link(&waited(&way, &answers)), did_not_start(reason), "{answers:?}");
        }
    }

    /// Every press begins anew, whatever the start before it brought.
    #[test]
    fn the_first_answer_to_the_next_press_counts_at_once() {
        let failed = |reason: &str| EngineRun(Err(Failed(reason.into())));
        let [way, ..] = starts();
        let before = [way, all_at(0, [EngineRun(Ok(())), failed("It runs.")]), nobody(1..=30)].concat();
        let pressed = |press, answer| [before.clone(), all_at(31, [Pressed(press), answer])].concat();
        let denied = Repaired(Err("Access is denied.".into()));
        for (steps, expected) in [
            (pressed(LinkPress::Start, failed("It is off.")), did_not_start(Some("It is off."))),
            (pressed(LinkPress::Start, EngineRun(Err(Missing))), not_running(None, TaskState::Missing, None)),
            (pressed(LinkPress::Repair, denied), did_not_start(Some("Access is denied."))),
        ] {
            assert_eq!(link(&steps), expected);
            // The answer to the `ReadRefusal` of the start before, which comes late.
            assert_eq!(link(&[steps, all_at(31, [refusal(3)])].concat()), expected);
        }
        let steps = [pressed(LinkPress::Start, EngineRun(Ok(()))), nobody(32..=61)].concat();
        assert_eq!(link(&steps), did_not_start(None));
    }

    /// An engine that opened its pipe in the last moment is waited for, and no other one is started.
    #[test]
    fn an_engine_that_comes_late_may_still_say_its_first_word() {
        let pressed = [none_there(0), all_at(0, [Pressed(LinkPress::Start)]), nobody(1..=27)].concat();
        let steps = [pressed, all_at(28, [Tick, Connected]), ticks(29..=57)].concat();
        assert_eq!(seconds_of(RunEngine, &steps), [0, 5, 10, 15, 20, 25]);
        assert_eq!(link(&steps), Link::Starting);
        assert_eq!(link(&[steps.clone(), all_at(57, [Came(Heard::Snapshot)])].concat()), Link::Live);
        assert_eq!(link(&[steps, ticks(58..=58)].concat()), Link::Unreachable);
    }

    #[test]
    fn it_did_not_start() {
        let pressed = [none_there(90), all_at(100, [Pressed(LinkPress::Start)])].concat();
        let steps = [pressed, nobody(101..=129)].concat();
        assert_eq!(link(&steps), Link::Starting);
        let steps = [steps, nobody(130..=130)].concat();
        assert_eq!(seconds_of(ReadRefusal, &steps), [130]);
        assert_eq!(seconds_of(RunEngine, &[steps.clone(), nobody(131..=600)].concat()), [100, 105, 110, 115, 120, 125]);
        for (answer, reason) in [
            (refusal(102), Some("The folder is gone.")),
            (refusal(100), Some("The folder is gone.")),
            (refusal(99), None), // from an earlier start
            (Refusal(None), None),
        ] {
            assert_eq!(link(&[steps.clone(), all_at(131, [answer])].concat()), did_not_start(reason));
        }
        // "Start again".
        let again = [steps, all_at(140, [Pressed(LinkPress::Start)])].concat();
        assert_eq!(run(&again).0.last(), Some(&(RunEngine, 140)));
        assert_eq!(link(&again), Link::Starting);
    }

    #[test]
    fn a_lost_engine_is_looked_for_and_never_started() {
        let lost = |second| [live(second), all_at(second, [Lost])].concat();
        let looking = [lost(0), nobody(0..=19)].concat();
        assert_eq!(link(&looking), Link::Looking);
        assert_eq!(seconds_of(Connect, &looking), (0..=19).collect::<Vec<_>>());
        assert_eq!(link(&[looking, live(20)].concat()), Link::Live);

        let gone = [lost(0), nobody(0..=30)].concat();
        assert_eq!(link(&gone[..gone.len() - 2]), Link::Looking); // without the last second
        let (commands, _) = run(&gone);
        let asked = commands.iter().filter(|(command, _)| *command != Connect).skip(1).copied().collect::<Vec<_>>();
        assert_eq!(asked, [(LookAtTask, 30), (ReadRefusal, 30)]);
        let answered = |answer| link(&[gone.clone(), all_at(31, [Task(Ok(TaskState::Off)), answer])].concat());
        assert_eq!(answered(refusal(0)), not_running(Some(0), TaskState::Off, Some("The folder is gone.")));
        assert_eq!(answered(Refusal(None)), not_running(Some(0), TaskState::Off, None));
        // A refusal that is older than the loss says nothing about it.
        let later = [lost(50), nobody(50..=80), all_at(81, [refusal(49)])].concat();
        assert_eq!(link(&later), not_running(Some(50), TaskState::Ready, None));

        assert_eq!(seconds_of(RunEngine, &[gone, nobody(31..=600)].concat()), NEVER);
    }

    #[test]
    fn only_a_press_starts_an_engine() {
        for way in without_a_press() {
            for event in all_but_a_press() {
                let steps = [way.clone(), all_at(1, [event.clone()]), nobody(2..=600)].concat();
                assert_eq!(seconds_of(RunEngine, &steps), NEVER, "{way:?}, then {event:?}");
                for next in all_but_a_press() {
                    let steps = [way.clone(), all_at(1, [event.clone(), next.clone()]), nobody(2..=40)].concat();
                    assert_eq!(seconds_of(RunEngine, &steps), NEVER, "{way:?}, then {event:?} and {next:?}");
                }
            }
        }
        for (way, events) in [
            (none_there(0), vec![Pressed(LinkPress::Start)]),
            (none_there(0), vec![Pressed(LinkPress::Repair), Repaired(Ok(()))]),
            (other_engine("0.1.0", 0), vec![Pressed(LinkPress::Restart), Lost]),
        ] {
            assert_eq!(seconds_of(RunEngine, &[way, all_at(1, events)].concat()), [1]);
        }
    }

    #[test]
    fn a_stop_on_purpose_starts_nothing() {
        let steps = [live(3), all_at(7, [stopping(StopReason::Stop), Lost])].concat();
        assert_eq!(link(&steps), not_running(Some(7), TaskState::Ready, None));
        let steps = [steps, nobody(8..=600)].concat();
        assert_eq!(link(&steps), not_running(Some(7), TaskState::Ready, None));
        assert_eq!(seconds_of(RunEngine, &steps), NEVER);
        // Not even when a restart was asked for and somebody then stops the engine.
        let asked = all_at(1, [Pressed(LinkPress::Restart), RestartAnswer(Err("1 job is running".into()))]);
        let steps = [other_engine("0.1.0", 0), asked, all_at(7, [stopping(StopReason::Stop), Lost])].concat();
        assert_eq!(link(&steps), not_running(Some(7), TaskState::Ready, None));
        assert_eq!(seconds_of(RunEngine, &[steps, nobody(8..=600)].concat()), NEVER);
    }

    #[test]
    fn a_restart_is_waited_for() {
        let steps = [live(0), all_at(5, [stopping(StopReason::Restart), Lost]), nobody(5..=34)].concat();
        assert_eq!(link(&steps), Link::Starting);
        assert_eq!(link(&[steps.clone(), live(35)].concat()), Link::Live);
        let steps = [steps, nobody(35..=600)].concat();
        assert_eq!(link(&steps), not_running(Some(5), TaskState::Ready, None));
        assert_eq!(seconds_of(ReadRefusal, &steps), [35]);
        assert_eq!(seconds_of(RunEngine, &steps), NEVER);
    }

    #[test]
    fn an_update_ends_the_app() {
        let steps = [live(0), all_at(5, [stopping(StopReason::Update), Lost]), nobody(5..=7)].concat();
        assert_eq!(run(&steps), (vec![(SayHello, 0)], Link::Updating));
        // The end is asked for once, and nothing comes after it.
        let steps = [steps, nobody(8..=100)].concat();
        assert_eq!(run(&steps), (vec![(SayHello, 0), (EndApp, 8)], Link::Updating));
    }

    #[test]
    fn the_older_side_is_restarted() {
        let of = |version: &str| [other_engine(version, 0), all_at(1, [Pressed(LinkPress::Restart)])].concat();
        // The engine is older.
        assert_eq!(run(&of("0.1.0")).0, [(SayHello, 0), (AskRestart, 1)]);
        let ended = [of("0.1.0"), all_at(2, [RestartAnswer(Ok(())), stopping(StopReason::Restart), Lost])].concat();
        assert_eq!(run(&ended).0[2..], [(RunEngine, 2)]);
        assert_eq!(link(&ended), Link::Starting);
        let there = [ended.clone(), nobody(3..=8), live(9)].concat();
        assert_eq!(link(&there), Link::Live);
        // The row comes again after that restart: now it is the app's turn.
        let still = [other_engine("0.1.0", 9), all_at(10, [Pressed(LinkPress::Restart)])].concat();
        let again = [ended, nobody(3..=8), still].concat();
        assert_eq!(run(&again).0.last(), Some(&(RunApp, 10)));
        assert_eq!(seconds_of(AskRestart, &again), [1]);

        // The app is older.
        let steps = [of("0.3.0"), ticks(2..=5)].concat();
        assert_eq!(run(&steps).0, [(SayHello, 0), (RunApp, 1)]);
        assert_eq!(run(&[steps, all_at(6, [AppRun(Ok(()))])].concat()).0[2..], [(EndApp, 6)]);
    }

    /// Both are older than any that names its version (SP-R7); for the second the next press takes the other side.
    #[test]
    fn an_engine_without_a_readable_version_is_the_older_side() {
        for version in [None, Some("")] {
            let steps = all_at(0, [Connected, other(version, true, false), Pressed(LinkPress::Restart)]);
            assert_eq!(run(&steps).0, [(SayHello, 0), (AskRestart, 0)], "{version:?}");
        }
    }

    #[test]
    fn an_app_that_cannot_be_started_again_stays() {
        for error in [Missing, Failed("no".into())] {
            let pressed = [other_engine("0.3.0", 0), all_at(1, [Pressed(LinkPress::Restart)])].concat();
            let steps = [pressed, all_at(2, [AppRun(Err(error))]), ticks(3..=600)].concat();
            let (commands, link) = run(&steps);
            assert_eq!(commands, [(SayHello, 0), (RunApp, 1)]);
            assert_eq!(link, Link::OtherVersion { idle: true, asked: false, hopeless: true });
        }
    }

    #[test]
    fn a_restart_waits_for_the_disc() {
        let busy = all_at(0, [Connected, other(Some("0.1.0"), true, true)]);
        assert_eq!(link(&busy), Link::OtherVersion { idle: false, asked: false, hopeless: false });
        let refused = || RestartAnswer(Err("1 job is running".into()));
        let steps = [busy, all_at(1, [Pressed(LinkPress::Restart), refused()]), ticks(2..=61)].concat();
        assert_eq!(link(&steps), Link::OtherVersion { idle: false, asked: true, hopeless: false });
        assert_eq!(seconds_of(AskRestart, &steps), [1, 61]);
        let steps = [steps, all_at(61, [refused()]), ticks(62..=121)].concat();
        assert_eq!(seconds_of(AskRestart, &steps), [1, 61, 121]);
        // The disc is done.
        let steps = [steps, all_at(121, [RestartAnswer(Ok(())), Lost])].concat();
        assert_eq!(run(&steps).0.last(), Some(&(RunEngine, 121)));
        // An answer that never comes does not stop the asking.
        let silent = [other_engine("0.1.0", 0), all_at(1, [Pressed(LinkPress::Restart)]), ticks(2..=121)].concat();
        assert_eq!(seconds_of(AskRestart, &silent), [1, 61, 121]);
    }

    /// The engine said that it has no work, and began some since.
    #[test]
    fn an_engine_that_refuses_a_restart_is_not_idle() {
        let refused = [Pressed(LinkPress::Restart), RestartAnswer(Err("1 job is running".into()))];
        let steps = [other_engine("0.1.0", 0), all_at(1, refused)].concat();
        assert_eq!(link(&steps), Link::OtherVersion { idle: false, asked: true, hopeless: false });
    }

    #[test]
    fn a_foreign_protocol() {
        let foreign = all_at(0, [Connected, other(None, false, false), Pressed(LinkPress::Restart)]);
        let hopeless = Link::OtherVersion { idle: true, asked: false, hopeless: true };
        let answer = RestartAnswer(Err("unknown message".into()));
        let refused = [foreign.clone(), all_at(1, [answer]), ticks(2..=600)].concat();
        assert_eq!(link(&refused), hopeless);
        assert_eq!(seconds_of(AskRestart, &refused), [0]);
        // An engine that does not even answer takes the request no more than one that refuses it.
        let silent = [foreign.clone(), ticks(1..=59)].concat();
        assert_ne!(link(&silent), hopeless);
        let silent = [silent, ticks(60..=600)].concat();
        assert_eq!(link(&silent), hopeless);
        assert_eq!(seconds_of(AskRestart, &silent), [0]);
        // One that does restart is started again.
        let steps = [foreign, all_at(1, [RestartAnswer(Ok(())), Lost])].concat();
        assert_eq!(run(&steps).0.last(), Some(&(RunEngine, 1)));
    }

    #[test]
    fn refused_and_not_elevated_read_the_same() {
        for error in [Refused, NotElevated, NoTransport] {
            let steps = no_connection(error, 0..=12);
            assert_eq!(link(&steps), Link::Unreachable);
            assert_eq!(seconds_of(Connect, &steps), [0, 5, 10]);
            let pressed = [steps.clone(), all_at(12, [Pressed(LinkPress::TryAgain)])].concat();
            assert_eq!(seconds_of(Connect, &pressed), [0, 5, 10, 12]);
            assert_eq!(link(&[pressed, live(13)].concat()), Link::Live);
            // Whoever held the pipe is gone.
            assert_eq!(link(&[steps, nobody(15..=15)].concat()), not_running(None, TaskState::Ready, None));
        }
    }

    #[test]
    fn no_state_is_a_dead_end() {
        let failed = Failed("no".to_string());
        let start = [none_there(0), all_at(0, [Pressed(LinkPress::Start)])].concat();
        let repair = [none_there(0), all_at(0, [Pressed(LinkPress::Repair)])].concat();
        let restart = [other_engine("0.1.0", 0), all_at(0, [Pressed(LinkPress::Restart)])].concat();
        let after_a_press = vec![
            start.clone(),
            repair,
            [start, all_at(0, [EngineRun(Err(failed))])].concat(),
            [restart.clone(), all_at(0, [RestartAnswer(Err("no".into()))])].concat(),
            [restart, all_at(0, [RestartAnswer(Ok(()))])].concat(),
        ];
        for way in [without_a_press(), after_a_press].concat() {
            let link = link(&way);
            // Here there is nothing to wait for.
            if link == Link::Live {
                continue;
            }
            let steps = [way.clone(), ticks(1..=120)].concat();
            let goes_on = run(&steps).0.iter().any(|(command, second)| {
                *second > 0 && matches!(command, Connect | AskRestart | EndApp)
            });
            let button = match link {
                Link::NotRunning { .. } | Link::DidNotStart { .. } => Some(LinkPress::Start),
                Link::Unreachable => Some(LinkPress::TryAgain),
                Link::OtherVersion { .. } => Some(LinkPress::Restart),
                _ => None,
            };
            let takes_a_press = button.is_some_and(|press| {
                let pressed = [way.clone(), all_at(1, [Pressed(press)])].concat();
                run(&pressed).0.last().is_some_and(|(_, second)| *second == 1)
            });
            assert!(goes_on || takes_a_press, "{link:?} after {way:?}");
        }
        // Only a restart of the PC helps, as the page says (SP-R6). An engine that goes all the same is looked for.
        let refused = all_at(0, [Pressed(LinkPress::Restart), AppRun(Err(Missing))]);
        let steps = [other_engine("0.3.0", 0), refused, all_at(1, [Lost, Tick])].concat();
        assert_eq!(run(&steps).0.last(), Some(&(Connect, 1)));
        assert_eq!(link(&steps), Link::Looking);
    }

    #[test]
    fn the_task_is_repaired_then_started() {
        let pressed = [none_there(0), all_at(1, [Task(Ok(TaskState::Missing)), Pressed(LinkPress::Repair)])].concat();
        assert_eq!(run(&pressed).0.last(), Some(&(Repair, 1)));
        assert_eq!(link(&pressed), Link::Starting);
        // The repair may take longer than an engine gets to come up. That time begins with the start.
        let slow = [pressed, nobody(2..=40)].concat();
        assert_eq!(seconds_of(RunEngine, &slow), NEVER);
        assert_eq!(link(&slow), Link::Starting);
        let done = [slow.clone(), all_at(41, [Repaired(Ok(()))])].concat();
        assert_eq!(run(&done).0.last(), Some(&(RunEngine, 41)));
        assert_eq!(link(&[done.clone(), nobody(42..=70)].concat()), Link::Starting);
        assert_eq!(link(&[done, nobody(42..=71)].concat()), did_not_start(None));
        let failed = [slow, all_at(41, [Repaired(Err("Access is denied.".into()))])].concat();
        assert_eq!(link(&failed), did_not_start(Some("Access is denied.")));
        assert_eq!(seconds_of(RunEngine, &[failed, nobody(42..=100)].concat()), NEVER);
    }

    /// Review Focus 1. The engine that was stopped still ends: it takes a connection, says `stopping` and closes it.
    /// None of that is an answer to the start that the user asked for since.
    #[test]
    fn an_old_engine_that_is_still_ending_does_not_end_the_start() {
        let stopped = [live(0), all_at(1, [stopping(StopReason::Stop), Lost])].concat();
        let pressed = [stopped, all_at(2, [Pressed(LinkPress::Start)])].concat();
        let said = |second| all_at(second, [Tick, Connected, stopping(StopReason::Stop), Lost]);
        let without_a_word = |second| all_at(second, [Tick, Connected, Lost]);
        let busy = |second| no_connection(Refused, second..=second);
        let ending: [&dyn Fn(u64) -> Vec<Step>; 3] = [&said, &without_a_word, &busy];
        for old in ending {
            let steps = [pressed.clone(), (3..=14).flat_map(old).collect()].concat();
            assert_eq!(link(&steps), Link::Starting);
            assert_eq!(seconds_of(RunEngine, &steps), [2, 7, 12]);
            assert_eq!(link(&[steps, nobody(15..=20), live(21)].concat()), Link::Live);
        }
        // What still holds the pipe after 30 seconds is not an engine that did not start.
        assert_eq!(link(&[pressed.clone(), no_connection(Refused, 3..=32)].concat()), Link::Unreachable);
        assert_eq!(link(&[pressed, (3..=32).flat_map(said).collect()].concat()), did_not_start(None));
    }

    /// The engine tells a client that comes while it ends only `stopping` (`turn_away` in the engine).
    #[test]
    fn an_app_that_comes_while_the_engine_ends_hears_why() {
        for way in [all_at(4, [Tick]), all_at(4, [Tick, NoConnection(Refused)])] {
            let heard = |reason| link(&[way.clone(), all_at(9, [Connected, stopping(reason), Lost])].concat());
            assert_eq!(heard(StopReason::Stop), not_running(Some(9), TaskState::Ready, None));
            assert_eq!(heard(StopReason::Restart), Link::Starting);
            assert_eq!(heard(StopReason::Update), Link::Updating);
        }
    }

    #[test]
    fn a_pipe_that_only_closes_counts_as_refused_after_half_a_minute() {
        let closes = |seconds: RangeInclusive<u64>| -> Vec<Step> {
            seconds.flat_map(|second| all_at(second, [Tick, Connected, Lost])).collect()
        };
        assert_eq!(link(&closes(0..=29)), Link::Looking);
        assert_eq!(link(&closes(0..=30)), Link::Unreachable);
    }

    #[test]
    fn a_connect_is_never_asked_for_while_one_is_out() {
        assert_eq!(seconds_of(Connect, &ticks(0..=600)), [0]);
        let steps = [all_at(0, [Tick, NoConnection(Refused)]), ticks(1..=5)].concat();
        let steps = [steps, all_at(6, [Pressed(LinkPress::TryAgain)])].concat();
        assert_eq!(seconds_of(Connect, &steps), [0, 5]);
        // An open connection that has said nothing yet is one too.
        let steps = [steps, all_at(7, [Connected, Pressed(LinkPress::TryAgain)]), ticks(8..=16)].concat();
        assert_eq!(seconds_of(Connect, &steps), [0, 5]);
    }

    #[test]
    fn an_answer_that_comes_late_changes_nothing_that_was_settled_since() {
        // The pipe's, after the user asked for a start.
        let start = [none_there(0), all_at(1, [Tick, Pressed(LinkPress::Start)])].concat();
        for error in [ConnectError::NotRunning, Refused] {
            assert_eq!(link(&[start.clone(), all_at(6, [NoConnection(error)])].concat()), Link::Starting);
        }
        // Task Scheduler's and the file's, after the engine is there.
        let repair = [none_there(0), all_at(1, [Pressed(LinkPress::Repair)])].concat();
        for way in [start, repair] {
            for event in [
                EngineRun(Err(Missing)),
                EngineRun(Err(Failed("no".into()))),
                Repaired(Ok(())),
                Repaired(Err("no".into())),
                Task(Ok(TaskState::Missing)),
                refusal(5),
                RestartAnswer(Err("no".into())),
                AppRun(Ok(())),
            ] {
                let steps = [way.clone(), live(4), all_at(5, [event.clone()])].concat();
                assert_eq!(link(&steps), Link::Live, "{event:?}");
                assert!(run(&steps).0.iter().all(|(_, second)| *second < 5), "{event:?}");
            }
        }
        // A connection's that was closed for its silence.
        let silent = [all_at(0, [Tick, Connected]), ticks(1..=30)].concat();
        for event in [Came(Heard::Snapshot), Lost, stopping(StopReason::Update)] {
            assert_eq!(link(&[silent.clone(), all_at(30, [event])].concat()), Link::Unreachable);
        }
    }

    /// The names are gone and the new app runs, so this one has to go, whatever the engine did in the meantime.
    #[test]
    fn an_app_that_was_started_again_ends_in_every_state() {
        let pressed = [other_engine("0.3.0", 0), all_at(1, [Pressed(LinkPress::Restart)])].concat();
        let steps = [pressed, all_at(2, [Lost, Tick]), live(3), all_at(4, [AppRun(Ok(()))])].concat();
        assert_eq!(run(&steps).0.last(), Some(&(EndApp, 4)));
        assert_eq!(run(&[steps.clone(), all_at(5, [Lost]), nobody(5..=60)].concat()).0, run(&steps).0);
    }

    #[test]
    fn a_second_press_waits_for_the_answer_to_the_first() {
        for (version, command) in [("0.1.0", AskRestart), ("0.3.0", RunApp)] {
            let twice = [Pressed(LinkPress::Restart), Pressed(LinkPress::Restart)];
            assert_eq!(seconds_of(command, &[other_engine(version, 0), all_at(1, twice)].concat()), [1]);
        }
        let twice = [Pressed(LinkPress::Start), Pressed(LinkPress::Start), Pressed(LinkPress::Repair)];
        assert_eq!(run(&[none_there(0), all_at(1, twice)].concat()).0[2..], [(RunEngine, 1)]);
        // After a refusal a press asks at once.
        let refused = || [Pressed(LinkPress::Restart), RestartAnswer(Err("no".into()))];
        let steps = [other_engine("0.1.0", 0), all_at(1, refused()), all_at(9, refused()), ticks(10..=69)].concat();
        assert_eq!(seconds_of(AskRestart, &steps), [1, 9, 69]);
    }

    /// The press that shows as waiting after `steps`.
    fn waiting(steps: &[Step]) -> Option<LinkPress> {
        let mut linker = Linker::new(OWN);
        for (event, second) in steps {
            linker.on(event.clone(), *second);
        }
        linker.waiting()
    }

    /// SP-E67.
    #[test]
    fn try_again_waits_until_the_look_is_answered_and_a_tick_has_come() {
        let again = Some(LinkPress::TryAgain);
        let refused = all_at(0, [Tick, NoConnection(Refused)]);
        assert_eq!(waiting(&refused), None);
        let pressed = [refused.clone(), all_at(1, [Pressed(LinkPress::TryAgain)])].concat();
        assert_eq!(waiting(&pressed), again);
        // A refusal comes within a moment, so the button would only flicker.
        let answered = [pressed.clone(), all_at(1, [NoConnection(Refused)])].concat();
        assert_eq!(waiting(&answered), again);
        assert_eq!(waiting(&[answered, all_at(2, [Tick])].concat()), None);
        // An answer that takes its time.
        let slow = [pressed, ticks(2..=9)].concat();
        assert_eq!(waiting(&slow), again);
        assert_eq!(waiting(&[slow, all_at(9, [NoConnection(Refused)]), all_at(10, [Tick])].concat()), None);

        // The app looks by itself, and nobody pressed anything.
        let looks = [refused, ticks(1..=5)].concat();
        assert_eq!((seconds_of(Connect, &looks), waiting(&looks)), (vec![0, 5], None));
        // A press then waits for the look that is out, also once the pipe is open and says nothing.
        let looks = [looks, all_at(6, [Pressed(LinkPress::TryAgain)])].concat();
        let open = [looks, all_at(7, [Tick, Connected]), ticks(8..=8)].concat();
        assert_eq!((seconds_of(Connect, &open), waiting(&open)), (vec![0, 5], again));
        let closed = [open.clone(), all_at(9, [Lost, Tick])].concat();
        assert_eq!((link(&closed), waiting(&closed)), (Link::Unreachable, None));
        let silent = [open, ticks(9..=7 + SILENCE_S)].concat();
        assert_eq!((seconds_of(Disconnect, &silent), waiting(&silent)), (vec![7 + SILENCE_S], None));
    }

    /// SP-E67: whatever the look found, a later "Try again" is not one that somebody has pressed.
    #[test]
    fn try_again_waits_no_more_once_the_page_is_another() {
        let pressed = all_at(0, [Tick, NoConnection(Refused), Pressed(LinkPress::TryAgain)]);
        for found in [
            vec![NoConnection(ConnectError::NotRunning)],
            vec![Connected, Came(Heard::Snapshot)],
            vec![Connected, other(Some("0.1.0"), true, false)],
            vec![Connected, stopping(StopReason::Stop), Lost],
            vec![Connected, stopping(StopReason::Restart), Lost],
        ] {
            let steps = [pressed.clone(), all_at(0, found)].concat();
            assert_ne!(link(&steps), Link::Unreachable);
            assert_eq!(waiting(&steps), None, "{steps:?}");
        }
        // The engine that was there is gone, another one is started, and it does not let the app in.
        let gone = [pressed, all_at(0, [NoConnection(ConnectError::NotRunning), Pressed(LinkPress::Start)])].concat();
        let steps = [gone, no_connection(Refused, 1..=29), all_at(30, [NoConnection(Refused), Tick])].concat();
        assert_eq!((link(&steps), waiting(&steps)), (Link::Unreachable, None));
    }

    /// SP-E67.
    #[test]
    fn a_restart_waits_for_its_answer() {
        let restart = Some(LinkPress::Restart);
        let of = |version: &str| [other_engine(version, 0), all_at(1, [Pressed(LinkPress::Restart)])].concat();
        assert_eq!(waiting(&other_engine("0.1.0", 0)), None);
        // The engine is older. Once it refused, the link says itself that the restart was asked for.
        assert_eq!(waiting(&of("0.1.0")), restart);
        let refused = [of("0.1.0"), all_at(2, [RestartAnswer(Err("1 job is running".into()))])].concat();
        assert_eq!(waiting(&refused), None);
        assert!(matches!(link(&refused), Link::OtherVersion { asked: true, .. }));
        assert_eq!(waiting(&[of("0.1.0"), all_at(2, [RestartAnswer(Ok(()))])].concat()), None);
        // The app is older, and its own task is started.
        assert_eq!(waiting(&of("0.3.0")), restart);
        assert_eq!(waiting(&[of("0.3.0"), ticks(2..=9)].concat()), restart);
        let failed = [of("0.3.0"), all_at(2, [AppRun(Err(Missing))])].concat();
        assert_eq!(waiting(&failed), None);
        assert!(matches!(link(&failed), Link::OtherVersion { hopeless: true, .. }));
    }

    /// Only a snapshot lists the jobs, so a later line would make every engine look idle.
    #[test]
    fn the_line_that_names_the_other_version_decides() {
        let busy = all_at(0, [Connected, other(Some("0.3.0"), false, true)]);
        let expected = Link::OtherVersion { idle: false, asked: false, hopeless: false };
        for later in [other(None, false, false), other(Some("0.3.0"), false, false)] {
            let steps = [busy.clone(), all_at(1, [later, Pressed(LinkPress::Restart)])].concat();
            assert_eq!(link(&steps), expected);
            assert_eq!(run(&steps).0.last(), Some(&(RunApp, 1)));
        }
        // A foreign protocol may begin with another line.
        let steps = [all_at(0, [Connected, other(None, false, false)]), busy[1..].to_vec()].concat();
        assert_eq!(link(&steps), expected);
        let pressed = [steps, all_at(1, [Pressed(LinkPress::Restart)])].concat();
        assert_eq!(run(&pressed).0.last(), Some(&(RunApp, 1)));
    }

    #[test]
    fn a_clock_that_jumps_hangs_nothing() {
        // Set back by hours: the event that shows it adds nothing, and the waits go on from there.
        let lost = [live(10_000), all_at(10_000, [Lost]), nobody(10_000..=10_010)].concat();
        let steps = [lost.clone(), nobody(100..=119)].concat();
        assert_eq!(link(&steps), Link::Looking);
        assert_eq!(seconds_of(Connect, &steps).len(), 11 + 19);
        assert_eq!(link(&[steps, nobody(120..=120)].concat()), not_running(Some(10_000), TaskState::Ready, None));
        let pressed = [none_there(10_000), all_at(10_000, [Pressed(LinkPress::Start)]), nobody(100..=106)].concat();
        assert_eq!(seconds_of(RunEngine, &pressed), [10_000, 105]);
        let updating = [live(10_000), all_at(10_000, [stopping(StopReason::Update)]), nobody(100..=110)].concat();
        assert_eq!(seconds_of(EndApp, &updating), [103]);
        // Forward by hours: the waits are over, and the app still looks.
        let steps = [lost, nobody(90_000..=90_010)].concat();
        assert_eq!(seconds_of(Connect, &steps)[11..], [90_000, 90_005, 90_010]);
        assert_eq!(link(&steps), not_running(Some(10_000), TaskState::Ready, None));
    }

    #[test]
    fn ticks_may_come_late_or_twice() {
        let twice = [nobody(0..=0), nobody(0..=0), nobody(1..=1), nobody(1..=1)].concat();
        assert_eq!(seconds_of(Connect, &twice), [0, 1]);
        let start = [none_there(0), all_at(0, [Pressed(LinkPress::Start)])].concat();
        let seconds = [4, 9, 9, 13, 14, 29, 33];
        let late: Vec<Step> = seconds.into_iter().flat_map(|second| nobody(second..=second)).collect();
        let steps = [start, late].concat();
        assert_eq!(seconds_of(RunEngine, &steps), [0, 9, 14, 29]);
        assert_eq!(link(&steps), did_not_start(None));
    }

    /// Whatever the page says, an engine that comes up by itself is shown (SP-R2).
    #[test]
    fn an_engine_that_comes_by_itself_is_shown() {
        let failed = all_at(0, [Pressed(LinkPress::Start), EngineRun(Err(Failed("no".into())))]);
        for way in [without_a_press(), vec![[none_there(0), failed].concat()]].concat() {
            // An open connection ends first, and an app that ends for an update stays at that.
            let steps = [way.clone(), all_at(1, [Lost]), nobody(1..=99), live(100)].concat();
            let expected = if link(&way) == Link::Updating { Link::Updating } else { Link::Live };
            assert_eq!(link(&steps), expected, "{way:?}");
        }
    }

    #[test]
    fn a_press_that_does_not_fit_does_nothing() {
        let presses = [LinkPress::Start, LinkPress::Repair, LinkPress::TryAgain, LinkPress::Restart];
        for way in without_a_press() {
            let before = link(&way);
            let fits = |press| match before {
                Link::NotRunning { .. } => matches!(press, LinkPress::Start | LinkPress::Repair),
                Link::Unreachable => press == LinkPress::TryAgain,
                Link::OtherVersion { .. } => press == LinkPress::Restart,
                _ => false,
            };
            for press in presses.into_iter().filter(|press| !fits(*press)) {
                let (commands, after) = run(&[way.clone(), all_at(1, [Pressed(press)])].concat());
                assert!(commands.iter().all(|(_, second)| *second == 0), "{press:?} in {before:?}: {commands:?}");
                assert_eq!(after, before, "{press:?}");
            }
        }
    }
}
