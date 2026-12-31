//! What the app does on each event from the icon and the window (design part 6). No input and no output: the caller
//! feeds the events and carries out the commands, all on one thread.

use lazymkv_platform::TrayEvent;

use crate::words;

/// What happened at the icon or the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The user wants the window: a click on the icon, its menu, a message about no disc, or a second start.
    Open,
    /// The user clicked the message about this job, and wants to see it.
    OpenAt(String),
    /// The window asked for is there.
    WindowOpened,
    /// The window asked for could not be made.
    OpenFailed,
    /// The window was closed.
    WindowClosed,
    /// The user chose to close the icon.
    CloseAsked,
    /// The answer to [`Command::AskClose`]; true ends the app.
    CloseAnswered(bool),
    /// What [`Command::Tell`] said is no longer on screen.
    Told,
    /// Setup tells the app to end. It is not asked about.
    EndAsked,
}

impl Event {
    /// What an event of the icon is here: None for a new look of Windows, which changes only what is drawn. The tag of
    /// a message is its job, and is empty for one that is about none.
    pub fn of_icon(event: &TrayEvent) -> Option<Event> {
        match event {
            TrayEvent::MessageClicked(job) if !job.is_empty() => Some(Event::OpenAt(job.clone())),
            TrayEvent::Open | TrayEvent::MessageClicked(_) => Some(Event::Open),
            TrayEvent::CloseAsked => Some(Event::CloseAsked),
            TrayEvent::LookChanged => None,
        }
    }
}

/// What the caller is to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Make the window, and report [`Event::WindowOpened`] or [`Event::OpenFailed`].
    OpenWindow,
    /// Bring the window that is there to the front.
    FrontWindow,
    /// Lead the window that is there to this job: to its questions if it has some at this moment, else to what the
    /// status page shows of it.
    LeadTo(String),
    /// Ask [`words::CLOSE_QUESTION`], and report [`Event::CloseAnswered`].
    AskClose,
    /// End the app.
    Quit,
    /// Say this where the user must see it, and report [`Event::Told`] once it is gone.
    Tell(&'static str),
    /// Show this as a Windows message from the icon.
    Message(&'static str),
    /// Keep that the window was closed once, for the next [`Shell::new`].
    RememberClosed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Window {
    Closed,
    Opening,
    Open,
}

/// The window's state, and what goes with it.
#[derive(Debug)]
pub struct Shell {
    window: Window,
    /// The job of the message that was clicked last while the window opens.
    leads_to: Option<String>,
    /// The window was closed at least once, so the user was told that the app stays.
    closed_once: bool,
    /// The close question is on screen.
    asking: bool,
    /// What [`Command::Tell`] said is on screen.
    telling: bool,
    /// [`Command::Quit`] was given.
    quit: bool,
}

impl Shell {
    /// `closed_once`: the window was closed in an earlier run.
    pub fn new(closed_once: bool) -> Shell {
        Shell { window: Window::Closed, leads_to: None, closed_once, asking: false, telling: false, quit: false }
    }

    /// Whether the window is there, as far as the events tell.
    pub fn is_open(&self) -> bool {
        self.window == Window::Open
    }

    /// The start of the app; `quiet` shows only the icon.
    pub fn begin(&mut self, quiet: bool) -> Vec<Command> {
        if quiet { Vec::new() } else { self.on(Event::Open) }
    }

    /// An event that does not fit the state answers with nothing, and so does every event after [`Command::Quit`]:
    /// the window closing as the app ends must not say that lazymkv keeps working.
    pub fn on(&mut self, event: Event) -> Vec<Command> {
        if self.quit {
            return Vec::new();
        }
        match (event, self.window) {
            (Event::Open, Window::Closed) => {
                self.window = Window::Opening;
                vec![Command::OpenWindow]
            }
            // Lost on purpose: the window comes to the front as soon as it is there.
            (Event::Open, Window::Opening) => Vec::new(),
            (Event::Open, Window::Open) => vec![Command::FrontWindow],
            (Event::OpenAt(job), _) => {
                let mut commands = self.on(Event::Open);
                if self.is_open() {
                    commands.push(Command::LeadTo(job));
                } else {
                    self.leads_to = Some(job);
                }
                commands
            }
            // A window opens only because the user asked for one, so it belongs in front. By itself it may open behind:
            // Windows does not give the front to a program that Task Scheduler started.
            (Event::WindowOpened, Window::Opening) => {
                self.window = Window::Open;
                let leads = self.leads_to.take().map(Command::LeadTo);
                [Command::FrontWindow].into_iter().chain(leads).collect()
            }
            // Said once at a time: where no window can open, each click on the icon fails again.
            (Event::OpenFailed, Window::Opening) => {
                self.window = Window::Closed;
                self.leads_to = None;
                if std::mem::replace(&mut self.telling, true) {
                    Vec::new()
                } else {
                    vec![Command::Tell(words::NO_WINDOW)]
                }
            }
            (Event::EndAsked, _) => {
                self.quit = true;
                vec![Command::Quit]
            }
            (Event::Told, _) => {
                self.telling = false;
                Vec::new()
            }
            // Gone before it was reported open: nobody saw it, so nothing is said.
            (Event::WindowClosed, Window::Opening) => {
                self.window = Window::Closed;
                self.leads_to = None;
                Vec::new()
            }
            (Event::WindowClosed, Window::Open) => {
                self.window = Window::Closed;
                if std::mem::replace(&mut self.closed_once, true) {
                    Vec::new()
                } else {
                    vec![Command::Message(words::KEEPS_WORKING), Command::RememberClosed]
                }
            }
            (Event::CloseAsked, _) if !self.asking => {
                self.asking = true;
                vec![Command::AskClose]
            }
            (Event::CloseAnswered(yes), _) if self.asking => {
                self.asking = false;
                self.quit = yes;
                if yes { vec![Command::Quit] } else { Vec::new() }
            }
            // The event does not fit the state.
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_opens_and_closes_and_a_new_look_is_not_for_the_shell() {
        assert_eq!(Event::of_icon(&TrayEvent::Open), Some(Event::Open));
        assert_eq!(Event::of_icon(&TrayEvent::MessageClicked("a job".into())), Some(Event::OpenAt("a job".into())));
        // A message about no disc, or the app's own.
        assert_eq!(Event::of_icon(&TrayEvent::MessageClicked(String::new())), Some(Event::Open));
        assert_eq!(Event::of_icon(&TrayEvent::CloseAsked), Some(Event::CloseAsked));
        assert_eq!(Event::of_icon(&TrayEvent::LookChanged), None);
    }

    #[test]
    fn two_quick_clicks_open_one_window() {
        let mut shell = Shell::new(true);
        assert_eq!(shell.begin(true), []);
        assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
        assert_eq!(shell.on(Event::Open), []); // it is still opening
        assert_eq!(shell.on(Event::WindowOpened), [Command::FrontWindow]); // for both clicks
        assert_eq!(shell.on(Event::Open), [Command::FrontWindow]);
        assert_eq!(shell.on(Event::WindowClosed), []);
        assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
    }

    /// A click on the message about `job`.
    fn at(job: &str) -> Event {
        Event::OpenAt(job.into())
    }

    fn lead_to(job: &str) -> Command {
        Command::LeadTo(job.into())
    }

    #[test]
    fn a_click_on_a_message_leads_to_its_job() {
        let mut shell = Shell::new(true);
        shell.on(Event::Open);
        shell.on(Event::WindowOpened);
        assert_eq!(shell.on(at("kettles")), [Command::FrontWindow, lead_to("kettles")]);
        // Once: the next click on the icon only wants the window.
        assert_eq!(shell.on(Event::Open), [Command::FrontWindow]);
    }

    /// The place to lead to waits for the window.
    #[test]
    fn a_click_on_a_message_leads_there_also_when_the_window_is_made_first() {
        let mut shell = Shell::new(true);
        assert_eq!(shell.on(at("kettles")), [Command::OpenWindow]);
        assert_eq!(shell.on(Event::WindowOpened), [Command::FrontWindow, lead_to("kettles")]);
        shell.on(Event::WindowClosed);
        // It waits for one window and not for the next.
        assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
        assert_eq!(shell.on(Event::WindowOpened), [Command::FrontWindow]);
    }

    #[test]
    fn while_the_window_opens_the_last_message_counts() {
        let mut shell = Shell::new(true);
        assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
        assert_eq!(shell.on(at("kettles")), []);
        assert_eq!(shell.on(at("harbour")), []);
        // A click on the icon wants no other place.
        assert_eq!(shell.on(Event::Open), []);
        assert_eq!(shell.on(Event::WindowOpened), [Command::FrontWindow, lead_to("harbour")]);
    }

    /// The user would be led there out of nowhere, perhaps hours later.
    #[test]
    fn a_window_that_never_came_leaves_no_place_to_lead_to() {
        for never in [Event::OpenFailed, Event::WindowClosed] {
            let mut shell = Shell::new(true);
            shell.on(at("kettles"));
            shell.on(never.clone());
            assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
            assert_eq!(shell.on(Event::WindowOpened), [Command::FrontWindow], "{never:?}");
        }
    }

    #[test]
    fn it_knows_whether_there_is_a_window() {
        let mut shell = Shell::new(true);
        assert!(!shell.is_open());
        for (event, open) in [
            (Event::Open, false),
            (Event::WindowOpened, true),
            (Event::CloseAsked, true),
            (Event::WindowClosed, false),
            // It closes before it was reported open.
            (Event::Open, false),
            (Event::WindowClosed, false),
            (Event::WindowOpened, false),
        ] {
            shell.on(event.clone());
            assert_eq!(shell.is_open(), open, "{event:?}");
        }
    }

    /// Windows may open the window of a program that Task Scheduler started behind the window in front.
    #[test]
    fn a_window_that_opened_is_brought_to_the_front() {
        let mut shell = Shell::new(true);
        assert_eq!(shell.begin(false), [Command::OpenWindow]);
        assert_eq!(shell.on(Event::WindowOpened), [Command::FrontWindow]);
    }

    #[test]
    fn the_first_close_says_once_that_lazymkv_keeps_working() {
        let mut shell = Shell::new(false);
        assert_eq!(shell.begin(false), [Command::OpenWindow]);
        shell.on(Event::WindowOpened);
        assert_eq!(shell.on(Event::WindowClosed), [Command::Message(words::KEEPS_WORKING), Command::RememberClosed]);
        shell.on(Event::Open);
        shell.on(Event::WindowOpened);
        assert_eq!(shell.on(Event::WindowClosed), []);
    }

    #[test]
    fn a_window_that_cannot_open_is_said_and_can_be_tried_again() {
        let mut shell = Shell::new(true);
        shell.on(Event::Open);
        assert_eq!(shell.on(Event::OpenFailed), [Command::Tell(words::NO_WINDOW)]);
        assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
    }

    #[test]
    fn a_window_that_fails_again_is_not_said_twice_at_a_time() {
        let mut shell = Shell::new(true);
        shell.on(Event::Open);
        assert_eq!(shell.on(Event::OpenFailed), [Command::Tell(words::NO_WINDOW)]);
        for _ in 0..2 {
            assert_eq!(shell.on(Event::Open), [Command::OpenWindow]); // each click tries
            assert_eq!(shell.on(Event::OpenFailed), []); // the box is still there
        }
        assert_eq!(shell.on(Event::Told), []);
        shell.on(Event::Open);
        assert_eq!(shell.on(Event::OpenFailed), [Command::Tell(words::NO_WINDOW)]);
    }

    #[test]
    fn closing_the_icon_asks_once_and_only_yes_ends_the_app() {
        let mut shell = Shell::new(true);
        assert_eq!(shell.on(Event::CloseAsked), [Command::AskClose]);
        assert_eq!(shell.on(Event::CloseAsked), []); // the question is still open
        assert_eq!(shell.on(Event::CloseAnswered(false)), []);
        assert_eq!(shell.on(Event::CloseAsked), [Command::AskClose]);
        assert_eq!(shell.on(Event::CloseAnswered(true)), [Command::Quit]);
    }

    /// Setup asks nothing (TS-R13).
    #[test]
    fn setup_ends_the_app_in_every_state() {
        let states: [&[Event]; 4] = [
            &[],
            &[Event::Open],
            &[Event::Open, Event::WindowOpened],
            &[Event::Open, Event::WindowOpened, Event::CloseAsked],
        ];
        for before in states {
            let mut shell = Shell::new(false);
            for event in before {
                shell.on(event.clone());
            }
            assert_eq!(shell.on(Event::EndAsked), [Command::Quit], "{before:?}");
            for event in [Event::WindowClosed, Event::Open, Event::CloseAnswered(true), Event::EndAsked] {
                assert_eq!(shell.on(event.clone()), [], "{before:?} then {event:?}");
            }
        }
    }

    #[test]
    fn after_quit_nothing_more_happens() {
        let mut shell = Shell::new(false);
        shell.on(Event::Open);
        shell.on(Event::WindowOpened);
        shell.on(Event::CloseAsked);
        assert_eq!(shell.on(Event::CloseAnswered(true)), [Command::Quit]);
        // The window goes down with the app: it must not say that lazymkv keeps working.
        for event in [
            Event::WindowClosed,
            Event::Open,
            at("kettles"),
            Event::WindowOpened,
            Event::OpenFailed,
            Event::CloseAsked,
            Event::CloseAnswered(true),
        ] {
            assert_eq!(shell.on(event.clone()), [], "{event:?}");
        }
    }

    #[test]
    fn an_event_that_does_not_fit_changes_nothing() {
        let mut shell = Shell::new(false);
        assert_eq!(shell.on(Event::WindowOpened), []);
        assert_eq!(shell.on(Event::WindowClosed), []);
        assert_eq!(shell.on(Event::OpenFailed), []);
        assert_eq!(shell.on(Event::CloseAnswered(true)), []); // no question was asked
        assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
        shell.on(Event::WindowOpened);
        assert_eq!(shell.on(Event::OpenFailed), []);
        assert_eq!(shell.on(Event::Open), [Command::FrontWindow]);
        // The first close still says its message.
        assert_eq!(shell.on(Event::WindowClosed), [Command::Message(words::KEEPS_WORKING), Command::RememberClosed]);
    }

    /// Nobody saw it, so it does not count as the first close either.
    #[test]
    fn a_window_closed_before_it_was_reported_open_can_be_opened_again() {
        let mut shell = Shell::new(false);
        shell.on(Event::Open);
        assert_eq!(shell.on(Event::WindowClosed), []);
        assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
        shell.on(Event::WindowOpened);
        assert_eq!(shell.on(Event::WindowClosed), [Command::Message(words::KEEPS_WORKING), Command::RememberClosed]);
    }
}
