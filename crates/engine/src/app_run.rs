//! When the engine starts the desktop app (its design, parts 7.1 and 7.2; EP-R9 to EP-R11). Decisions only: the owner
//! thread asks whether an app runs, starts it and writes the log lines (`Owner::look_for_app`).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// The times of the desktop app's watch, and how often it is started again. Def: the desktop app's engine part, task 5.
#[derive(Clone, Copy, Debug)]
pub struct AppTimes {
    /// How long an app that runs, or was just started, has to say `hello` before the engine looks again.
    pub look: Duration,
    /// How long after the end of a connected app the engine looks for one.
    pub again: Duration,
    /// The time in which only `most` more starts are made.
    pub window: Duration,
    /// How often an app that did not stay open is started once more within `window`.
    pub most: usize,
}

impl Default for AppTimes {
    fn default() -> AppTimes {
        AppTimes {
            look: Duration::from_secs(10),
            again: Duration::from_secs(2),
            window: Duration::from_secs(600),
            most: 3,
        }
    }
}

/// What a look asks the owner thread to do. Def: the desktop app's engine part, task 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppStep {
    /// Start the app.
    Start,
    /// Say in the log that the app is not started any more.
    GiveUp,
    /// Say in the log that an app runs that has not said hello. Asked for once. It can also be an app whose connection
    /// ended while its process stays: that one did say hello before.
    Silent,
}

/// Keeps the desktop app open. An app is a client that said `hello` as the app, and the end of its connection is its
/// end (EP-R9). It has no clock and asks nothing: the owner thread calls `look` when `due` has come. Def: the desktop
/// app's engine part, task 5.
pub(crate) struct AppKeeper {
    times: AppTimes,
    /// The apps that are connected. There can be two for a moment: one the user opened, and a crashed one whose end is
    /// not seen yet.
    apps: BTreeSet<u64>,
    /// The next look.
    due: Option<Instant>,
    /// Whether the engine has started an app or one has said hello, so that each start from now on is one more.
    had_one: bool,
    /// When an app was started once more, as far as it still counts.
    more: Vec<Instant>,
    /// The user closed the icon, and no app has said hello since.
    closed: bool,
    /// `GiveUp` was said. This stays until the engine's next start, as the log says.
    given_up: bool,
    /// The last look found an app that runs and has not said hello.
    silent: bool,
    /// `Silent` was said, which is once in the engine's run.
    said_silent: bool,
}

impl AppKeeper {
    /// The first look is due at `now`.
    pub(crate) fn new(times: AppTimes, now: Instant) -> AppKeeper {
        AppKeeper {
            times,
            apps: BTreeSet::new(),
            due: Some(now),
            had_one: false,
            more: Vec::new(),
            closed: false,
            given_up: false,
            silent: false,
            said_silent: false,
        }
    }

    /// When to look next; None while an app is connected or none is wanted.
    pub(crate) fn due(&self) -> Option<Instant> {
        self.due
    }

    /// What to do at a look that is due, when an app `runs` that has not said hello, or none does. The next look is
    /// later than `now`, whatever comes of this one. The second look in a row that finds such an app says so, once.
    pub(crate) fn look(&mut self, runs: bool, now: Instant) -> Option<AppStep> {
        self.due = Some(now + self.times.look);
        let again = std::mem::replace(&mut self.silent, runs);
        if runs {
            if !again || self.said_silent {
                return None;
            }
            self.said_silent = true;
            return Some(AppStep::Silent);
        }
        if self.had_one {
            self.more.retain(|start| now.saturating_duration_since(*start) < self.times.window);
            if self.more.len() >= self.times.most {
                self.given_up = true;
                self.due = None;
                return Some(AppStep::GiveUp);
            }
            self.more.push(now);
        }
        self.had_one = true;
        Some(AppStep::Start)
    }

    /// In place of `look`, when a start of the app is still under way: only the next look is set. An app that is not
    /// there yet can say nothing.
    pub(crate) fn starting(&mut self, now: Instant) {
        self.due = Some(now + self.times.look);
        self.silent = false;
    }

    /// `client` says that it is the app. A second hello of the same client changes nothing.
    pub(crate) fn hello(&mut self, client: u64) {
        if self.apps.insert(client) {
            self.due = None;
            self.had_one = true;
            self.closed = false;
            self.silent = false;
        }
    }

    /// The user closed the icon: no app is started until one says hello that the user opened.
    pub(crate) fn quit(&mut self) {
        self.due = None;
        self.closed = true;
    }

    /// The connection of `client` ended at `now`. Only the end of the last app counts.
    pub(crate) fn gone(&mut self, client: u64, now: Instant) {
        if self.apps.remove(&client) && self.apps.is_empty() && !self.closed && !self.given_up {
            self.due = Some(now + self.times.again);
        }
    }

    /// Whether `client` said hello as the app.
    pub(crate) fn is_app(&self, client: u64) -> bool {
        self.apps.contains(&client)
    }

    /// Whether an app is connected.
    pub(crate) fn has_app(&self) -> bool {
        !self.apps.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::*;

    /// `seconds` after the start, which is the same instant for all tests.
    fn at(seconds: u64) -> Instant {
        static START: OnceLock<Instant> = OnceLock::new();
        *START.get_or_init(Instant::now) + Duration::from_secs(seconds)
    }

    /// The engine started the app at 0, and it said hello as client 1.
    fn started_and_connected() -> AppKeeper {
        let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
        assert_eq!(keeper.look(false, at(0)), Some(AppStep::Start));
        keeper.hello(1);
        keeper
    }

    /// The app of client 1 crashes at 10, 20 and 30, and each time the next one says hello. The last is client 4.
    fn started_three_more_times() -> AppKeeper {
        let mut keeper = started_and_connected();
        for (turn, client) in [(1, 1), (2, 2), (3, 3)] {
            keeper.gone(client, at(turn * 10));
            assert_eq!(keeper.due(), Some(at(turn * 10 + 2)));
            assert_eq!(keeper.look(false, at(turn * 10 + 2)), Some(AppStep::Start));
            keeper.hello(client + 1);
        }
        keeper
    }

    #[test]
    fn an_app_is_started_when_none_runs() {
        let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
        assert_eq!(keeper.due(), Some(at(0)));
        assert_eq!(keeper.look(false, at(0)), Some(AppStep::Start));
        assert!(!keeper.has_app(), "a start is no app yet");
        keeper.hello(4);
        assert_eq!(keeper.due(), None);
        assert!(keeper.is_app(4) && !keeper.is_app(5) && keeper.has_app());
        keeper.gone(4, at(1));
        assert!(!keeper.has_app());
    }

    #[test]
    fn a_running_app_gets_ten_seconds_and_never_a_second_one_beside_it() {
        let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
        assert_eq!(keeper.look(true, at(0)), None);
        assert_eq!(keeper.due(), Some(at(10)));
        assert_eq!(keeper.look(true, at(10)), Some(AppStep::Silent), "still no hello: say so, start nothing");
        assert_eq!(keeper.due(), Some(at(20)));
        assert_eq!(keeper.look(false, at(20)), Some(AppStep::Start), "the old one ended meanwhile");
    }

    #[test]
    fn an_app_that_says_no_hello_is_named_once() {
        let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
        assert_eq!(keeper.look(false, at(0)), Some(AppStep::Start));
        assert_eq!(keeper.look(true, at(10)), None, "it may still say hello");
        assert_eq!(keeper.look(true, at(20)), Some(AppStep::Silent));
        assert_eq!(keeper.look(true, at(30)), None, "it was said");
        assert_eq!(keeper.due(), Some(at(40)), "the looks go on");
        assert_eq!(keeper.look(false, at(40)), Some(AppStep::Start));
        assert_eq!(keeper.look(true, at(50)), None);
        assert_eq!(keeper.look(true, at(60)), None, "once in the engine's run, also for the next app");
    }

    /// Two looks in a row have to find an app. A hello, or no app, between them starts the count anew.
    #[test]
    fn an_app_that_says_hello_in_time_is_not_named() {
        let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
        assert_eq!(keeper.look(true, at(0)), None);
        keeper.hello(1);
        keeper.gone(1, at(5));
        assert_eq!(keeper.look(true, at(7)), None, "the first look after the hello");
        assert_eq!(keeper.look(false, at(17)), Some(AppStep::Start));
        assert_eq!(keeper.look(true, at(27)), None, "the first look after the start");
        assert_eq!(keeper.look(true, at(37)), Some(AppStep::Silent));
    }

    #[test]
    fn a_start_under_way_is_no_app_that_says_nothing() {
        let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
        assert_eq!(keeper.look(false, at(0)), Some(AppStep::Start));
        keeper.starting(at(10));
        assert_eq!(keeper.due(), Some(at(20)));
        keeper.starting(at(20));
        assert_eq!(keeper.look(true, at(30)), None, "the first look that finds the app");
        assert_eq!(keeper.look(true, at(40)), Some(AppStep::Silent));
    }

    #[test]
    fn an_app_that_crashes_is_started_three_more_times_and_then_no_more() {
        let mut keeper = started_three_more_times();
        keeper.gone(4, at(40));
        assert_eq!(keeper.look(false, at(42)), Some(AppStep::GiveUp));
        assert_eq!(keeper.due(), None);
    }

    /// The log says that there are no more tries until the engine's next start, so that has to stay true.
    #[test]
    fn an_app_the_user_opens_after_the_last_try_is_not_started_again() {
        let mut keeper = started_three_more_times();
        keeper.gone(4, at(40));
        assert_eq!(keeper.look(false, at(42)), Some(AppStep::GiveUp));
        keeper.hello(5);
        assert!(keeper.is_app(5), "it may close its icon all the same");
        keeper.gone(5, at(5000));
        assert_eq!(keeper.due(), None);
    }

    #[test]
    fn a_crash_after_ten_quiet_minutes_counts_anew() {
        let mut keeper = started_three_more_times();
        keeper.gone(4, at(700));
        assert_eq!(keeper.look(false, at(702)), Some(AppStep::Start));
    }

    /// The starts of the last ten minutes count, whenever the first of them was.
    #[test]
    fn a_start_counts_for_ten_minutes() {
        let mut keeper = started_three_more_times(); // at 12, 22 and 32
        keeper.gone(4, at(611));
        assert_eq!(keeper.look(false, at(613)), Some(AppStep::Start), "only two are left");
        keeper.hello(5);
        keeper.gone(5, at(614));
        assert_eq!(keeper.look(false, at(616)), Some(AppStep::GiveUp), "22, 32 and 613");
    }

    #[test]
    fn an_app_that_dies_before_its_hello_counts_as_a_crash() {
        let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
        assert_eq!(keeper.look(false, at(0)), Some(AppStep::Start));
        for turn in 1..=3 {
            assert_eq!(keeper.due(), Some(at(turn * 10)));
            assert_eq!(keeper.look(false, at(turn * 10)), Some(AppStep::Start), "{turn} of 3");
        }
        assert_eq!(keeper.look(false, at(40)), Some(AppStep::GiveUp));
    }

    /// It was open before the engine started, so its first start by the engine is one more time already.
    #[test]
    fn an_app_that_was_open_already_is_started_three_times() {
        let mut keeper = AppKeeper::new(AppTimes::default(), at(0));
        assert_eq!(keeper.look(true, at(0)), None);
        keeper.hello(1);
        keeper.gone(1, at(5));
        for start in [7, 17, 27] {
            assert_eq!(keeper.look(false, at(start)), Some(AppStep::Start));
        }
        assert_eq!(keeper.look(false, at(37)), Some(AppStep::GiveUp));
    }

    #[test]
    fn a_closed_icon_stays_closed_until_the_user_opens_the_app() {
        let mut keeper = started_and_connected();
        keeper.quit();
        keeper.gone(1, at(5));
        assert_eq!(keeper.due(), None);
        keeper.hello(7); // opened from the Start menu
        keeper.gone(7, at(50));
        assert_eq!(keeper.due(), Some(at(52)));
    }

    #[test]
    fn another_clients_end_means_nothing() {
        let mut keeper = started_and_connected();
        keeper.gone(9, at(5));
        assert_eq!(keeper.due(), None);
        assert!(keeper.is_app(1));
    }

    /// The end of a crashed app's connection can be seen after the hello of the one the user opened meanwhile.
    #[test]
    fn of_two_apps_the_end_of_the_last_one_counts() {
        let mut keeper = started_and_connected();
        keeper.hello(2);
        assert!(keeper.is_app(1) && keeper.is_app(2));
        keeper.gone(1, at(5));
        assert_eq!(keeper.due(), None, "the other one is still there");
        assert!(!keeper.is_app(1) && keeper.is_app(2));
        keeper.gone(2, at(20));
        assert_eq!(keeper.due(), Some(at(22)));
    }

    #[test]
    fn a_second_hello_of_a_client_changes_nothing() {
        let mut keeper = started_and_connected();
        keeper.hello(1);
        keeper.gone(1, at(5));
        assert_eq!(keeper.due(), Some(at(7)), "it was one app, and it is gone");
        let mut keeper = started_and_connected();
        keeper.quit();
        keeper.hello(1);
        keeper.gone(1, at(5));
        assert_eq!(keeper.due(), None, "its icon stays closed");
    }
}
