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

/// The refusal of an argument.
pub fn unknown_argument(argument: &str) -> String {
    format!("lazymkv does not know \"{argument}\".")
}
