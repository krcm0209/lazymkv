//! The app's own words, in one place (design part 6). What lazymkv says about a job or a check comes from the engine
//! and from `core`.

/// The program's name.
pub const NAME: &str = "lazymkv";
/// All the program says when it is built for another system.
pub const ONLY_WINDOWS: &str = "The lazymkv app runs on Windows only.";

/// The title of the status page.
pub const PAGE_STATUS: &str = "Status";
/// The title of the Help page.
pub const PAGE_HELP: &str = "Help";
/// What a screen reader says after the name of the button of the page that is shown.
pub const CURRENT_PAGE: &str = "Current page";

/// The window's own buttons, which show signs. These are their names for a screen reader, as Windows has them.
pub const MINIMIZE: &str = "Minimize";
/// Shown while the window does not fill the screen.
pub const MAXIMIZE: &str = "Maximize";
/// In the place of [`MAXIMIZE`] while it does.
pub const RESTORE: &str = "Restore";
/// The window closes and the app stays, see [`KEEPS_WORKING`].
pub const CLOSE: &str = "Close";

/// The icon's menu: show the window.
pub const MENU_OPEN: &str = "Open lazymkv";
/// The icon's menu: end the app, not the engine.
pub const MENU_CLOSE: &str = "Close this icon (discs still work)";
/// Asked before the icon is closed.
pub const CLOSE_QUESTION: &str =
    "Discs still work. Windows messages stop until you open lazymkv again or sign in again. Close the icon?";
/// Said when the window is closed and the app stays.
pub const KEEPS_WORKING: &str = "lazymkv keeps working. You find it beside the clock.";

/// The account is not an administrator.
pub const NOT_ADMINISTRATOR: &str = "lazymkv needs a Windows account that is an administrator. This one is not.";
/// The start with raised rights did not give them.
pub const NEEDS_RIGHTS: &str =
    "lazymkv could not start with the rights it needs. Start it again and choose Yes when Windows asks.";
/// The window cannot be opened.
pub const NO_WINDOW: &str = "lazymkv can't open its window. The icon still works. Restarting the PC often helps.";
/// The app cannot start, for a reason that no other sentence names; a detail follows it.
pub const CANNOT_START: &str = "lazymkv could not start. Restarting the PC often helps.";
/// The app has no folder for its log; a detail follows it. The app runs all the same.
pub const NO_LOG: &str = "lazymkv can't keep its log, which helps to find faults. Everything else works.";
/// The detail of [`NO_LOG`] when Windows does not name the place for that folder.
pub const NO_LOG_FOLDER: &str = "Windows does not say where the log's folder belongs.";
/// The name the app holds to run once is held by another program.
pub const NAME_TAKEN: &str = "Another program uses lazymkv's name. Restart the PC and start lazymkv again.";

/// The small line on the status page's sign.
pub const SIGN_SMALL: &str = "Coming soon";
/// The large line on the status page's sign.
pub const SIGN_TITLE: &str = "What your discs are doing";
/// The heading of the status page's card.
pub const CARD_HEADING: &str = "What works today";
/// The text of the status page's card.
pub const CARD_TEXT: &str = "The icon beside the clock. The rest comes with the next version.";
/// The text of the Help page.
pub const HELP_TEXT: &str = "Help comes with a later version.";
/// The tasks that start lazymkv with Windows were not made.
pub const TASKS_NOT_MADE: &str = "lazymkv could not set itself up to start with Windows.";
/// They were not removed.
pub const TASKS_NOT_REMOVED: &str = "lazymkv could not turn off its start with Windows.";

/// The browser cannot be opened; the address follows it.
pub const LINK_NOT_OPENED: &str = "lazymkv could not open your browser. This is the address:";

/// The lines of the last check.
pub const GROUP_MAKEMKV: &str = "MakeMKV";
pub const GROUP_FOLDERS: &str = "Folders";
pub const GROUP_MOVIE_NAMES: &str = "Movie names";
pub const GROUP_MESSAGES: &str = "Messages";
pub const GROUP_PARTS: &str = "Parts of lazymkv";

/// How long something still takes; `{minutes}` is a multiple of five.
pub const IN_ABOUT_MINUTES: &str = "in about {minutes} minutes";
/// In its place when less than five minutes are left.
pub const IN_A_FEW_MINUTES: &str = "in a few minutes";

/// A size, as `850 GB`.
pub const GIGABYTES: &str = "{size} GB";
/// A size from 1,000 GB on, as `3.1 TB`.
pub const TERABYTES: &str = "{size} TB";
/// In the place of a size below one.
pub const UNDER_A_GIGABYTE: &str = "less than 1 GB";

/// `sentence` with `value` in the place that it names `{place}` (SP-E6).
pub fn filled(sentence: &str, place: &str, value: &str) -> String {
    sentence.replace(&format!("{{{place}}}"), value)
}

/// A sentence, and below it a detail that is not the app's own: Windows' reason, or an address.
pub fn with_detail(sentence: &str, detail: &str) -> String {
    format!("{sentence}\n\n{detail}")
}

/// The refusal of an argument.
pub fn unknown_argument(argument: &str) -> String {
    format!("lazymkv does not know \"{argument}\".")
}

/// What only the trial program says, a build of `crates/ui` that is never in a release.
pub mod trial {
    /// The heading of its card.
    pub const HEADING: &str = "Trial";
    /// A made-up title in Cyrillic and Japanese letters, which the app's own fonts lack.
    pub const TITLE: &str = "Синий чайник на Луне・月の青いやかん";
    /// Its buttons.
    pub const SEND_MESSAGE: &str = "Send a test message";
    pub const NEXT_ICON: &str = "Next icon";
    pub const OPEN_PAGE: &str = "Open a web page";
    pub const CHANGE: &str = "Change every second";
    pub const END: &str = "End this app";
    /// The text of the test message.
    pub const MESSAGE: &str = "This is a test message.";
    /// The web page that it opens.
    pub const PAGE: &str = "https://github.com/krcm0209/lazymkv";

    /// The line that changes every second.
    pub fn changes(count: u32) -> String {
        format!("Changes so far: {count}")
    }
}
