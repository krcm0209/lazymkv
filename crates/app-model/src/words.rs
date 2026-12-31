//! The app's own words, in one place (design part 6). What lazymkv says about a job or a check comes from the engine
//! and from `core`.

pub mod review;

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
/// The icon's tooltip while no disc is in a drive and nothing needs the user. For a disc it is [`NEW_STATE`].
pub const ICON_READY: &str = "Ready for a disc";
/// A row of the tooltip: what is first in "Waiting for you" and goes on only when somebody does something.
pub const ICON_NEEDS_YOU: &str = "Needs you: {title}";
/// The tooltip while the engine does not run or cannot be reached, and until the set-up is finished.
pub const ICON_CANNOT_WORK: &str = "Cannot work: open to see why";
/// A plain line in the icon's menu, below the disc that is copied.
pub const MENU_DISC_OUT: &str = "Disc comes out at about {time}";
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

/// The text of the Help page.
pub const HELP_TEXT: &str = "Help comes with a later version.";
/// The tasks that start lazymkv with Windows were not made.
pub const TASKS_NOT_MADE: &str = "lazymkv could not set itself up to start with Windows.";
/// They were not removed.
pub const TASKS_NOT_REMOVED: &str = "lazymkv could not turn off its start with Windows.";

/// The browser cannot be opened; the address follows it.
pub const LINK_NOT_OPENED: &str = "lazymkv could not open your browser. This is the address:";

/// The window's bar, while the app is connected to a running engine.
pub const BAR_RUNNING: &str = "Running";
/// In its place while no engine is there.
pub const BAR_NOT_RUNNING: &str = "Not running";
/// While an engine was asked to start, or starts again.
pub const BAR_STARTING: &str = "Starting";
/// While the app cannot say what the engine does.
pub const BAR_NOT_CONNECTED: &str = "Not connected";

/// The small line on the status page's sign: no disc is in a drive.
pub const SMALL_NEXT: &str = "Next show";
/// A disc is read or copied.
pub const SMALL_NOW: &str = "Now showing";
/// A disc is copied, and has to be taken out.
pub const SMALL_COPIED: &str = "All copied";
/// A disc was not copied.
pub const SMALL_NO_SHOW: &str = "No show";
/// Something waits.
pub const SMALL_WAITS: &str = "Intermission";
/// The disc was copied before.
pub const SMALL_SEEN: &str = "Seen before";
/// The user stopped the copy.
pub const SMALL_STOPPED: &str = "Stopped";
/// The set-up is not finished.
pub const SMALL_SET_UP: &str = "Before the first show";
/// The engine does not run, or cannot be reached.
pub const SMALL_CLOSED: &str = "Closed";
/// The app waits for the engine.
pub const SMALL_MOMENT: &str = "One moment";

/// The title on the sign: no disc is in a drive.
pub const TITLE_NO_DISC: &str = "Put a disc in";
/// A disc is copied and has come out. It stays true once the disc was taken, which no program can know of every drive.
pub const TITLE_DISC_OUT: &str = "The disc is out";
/// A disc is copied, and the drive did not let it go.
pub const TITLE_TAKE_OUT: &str = "Take the disc out";
/// The set-up is not finished.
pub const TITLE_SET_UP: &str = "Finish the set-up first";
/// No engine is there.
pub const TITLE_NOT_RUNNING: &str = "lazymkv is not running";
/// The user asked for a start, and no engine came.
pub const TITLE_DID_NOT_START: &str = "lazymkv did not start";
/// An engine was asked to start, or starts again.
pub const TITLE_STARTING: &str = "lazymkv is starting";
/// Something holds the engine's pipe and does not let the app in.
pub const TITLE_UNREACHABLE: &str = "lazymkv can't be reached";
/// The engine is being replaced.
pub const TITLE_UPDATING: &str = "lazymkv is being updated";
/// The engine and the app are not of one version.
pub const TITLE_UPDATED: &str = "lazymkv was updated";
/// In the place of a title that lazymkv is not sure of, when the disc has no name either.
pub const YOUR_DISC: &str = "Your disc";
/// The same for a disc that lazymkv does not copy.
pub const THIS_DISC: &str = "This disc";

/// The line below the title: no disc is in a drive.
pub const LINE_NO_DISC: &str = "lazymkv does the rest";
/// The disc is read.
pub const LINE_READING: &str = "Reading the disc";
/// The disc is copied.
pub const LINE_COPYING: &str = "Copying from the disc";
/// The disc is out, and the work on its copy goes on.
pub const LINE_DISC_OUT: &str = "You can put the next one in";
/// The disc is copied, and the drive did not open.
pub const LINE_DRIVE_SHUT: &str = "The drive did not let it go";
/// The same for a disc that was not copied.
pub const LINE_BY_HAND: &str = "Take it out by hand";
/// A disc waits; `{what}` is one of the words below.
pub const LINE_WAITING: &str = "Waiting for {what}";
/// What [`LINE_WAITING`] names: a folder is full.
pub const WAITS_FOR_SPACE: &str = "free space";
/// A folder on the network does not open.
pub const WAITS_FOR_SHARE: &str = "the network folder";
/// MakeMKV needs a new key or a new version, or one that runs has not ended.
pub const WAITS_FOR_MAKEMKV: &str = "MakeMKV";
/// MakeMKV needs the internet for this disc.
pub const WAITS_FOR_INTERNET: &str = "the internet";
/// The databases of movies and shows do not answer.
pub const WAITS_FOR_NAME: &str = "its name";
/// A program is missing or too old.
pub const WAITS_FOR_PROGRAM: &str = "a missing program";
/// The questions on what to keep are open.
pub const WAITS_FOR_ANSWERS: &str = "your answers";
/// Something else has to be set first.
pub const WAITS_FOR_SETTING: &str = "a setting";
/// The disc of a copy that is not finished is not in the drive.
pub const LINE_DISC_AGAIN: &str = "Put the disc in again";
/// The disc was copied before, and is in the library.
pub const LINE_COPIED_BEFORE: &str = "You already have this one. The disc comes out.";
/// The disc was copied before, and is not in the library yet: its copy waits, is worked on, or could not be filed
/// (SP-E73).
pub const LINE_SEEN_BEFORE: &str = "This one was copied before. The disc comes out.";
/// The work on the disc failed.
pub const LINE_NOT_COPIED: &str = "Could not be copied";
/// The user stopped the copy.
pub const LINE_STOPPED: &str = "You stopped this copy";
/// lazymkv could not read the disc, or does not know its kind.
pub const LINE_NOT_TAKEN: &str = "lazymkv does not copy this disc";
/// The disc is in a drive and waits there until the engine comes to it, and nothing else tells of it (SP-E88).
pub const LINE_IN_LINE: &str = "This disc waits for its turn";
/// The disc is in a drive, and nothing tells of it.
pub const LINE_NOTHING: &str = "Nothing happens with this disc right now";
/// The set-up is not finished.
pub const LINE_SET_UP: &str = "No disc starts before that";
/// The engine does not run, or did not start.
pub const LINE_NOT_RUNNING: &str = "A disc you put in now is not copied";
/// An engine was asked to start.
pub const LINE_STARTING: &str = "This takes up to half a minute";
/// The app looks for the engine; the title above it is [`NAME`].
pub const LINE_LOOKING: &str = "Checking what your discs are doing";
/// Something holds the engine's pipe.
pub const LINE_UNREACHABLE: &str = "Another Windows user may be running it";
/// The engine is being replaced.
pub const LINE_UPDATING: &str = "This takes about a minute";
/// The engine and the app are not of one version.
pub const LINE_UPDATED: &str = "Start it again to finish";

/// What a screen reader says once when the state changes (SP-R24). No part of it is seen.
pub const NEW_STATE: &str = "{title}: {state}";
/// The name of the row of bulbs for a screen reader. Its value is [`DIGITS_PERCENT`].
pub const BULBS: &str = "Copied";
/// A step as a screen reader says it: its name, and the words at the right of its row.
pub const STEP_NAME: &str = "{step}, {state}";
/// The name of a button of something that waits for the user, for a screen reader: what is on the button, and the title
/// of what it is about. Several buttons can have the same on them.
pub const BUTTON_NAME: &str = "{button}, {title}";

/// The large digits beside the sign: how much of the disc is copied.
pub const DIGITS_PERCENT: &str = "{percent}%";
/// How long the disc has been read.
pub const DIGITS_MINUTES: &str = "{minutes} min";
/// No disc is in a drive.
pub const DIGITS_READY: &str = "Ready";
/// The disc can be taken out.
pub const DIGITS_OUT: &str = "Out";
/// Something waits.
pub const DIGITS_WAITS: &str = "Waits";
/// The disc was copied before, and is in the library.
pub const DIGITS_DONE: &str = "Done";
/// The disc was not copied.
pub const DIGITS_STOPPED: &str = "Stopped";
/// The set-up is not finished.
pub const DIGITS_SET_UP: &str = "Set-up";
/// The engine does not run, or cannot be reached.
pub const DIGITS_OFF: &str = "Off";
/// The app waits for the engine.
pub const DIGITS_SOON: &str = "Soon";

/// A row below the digits: when the disc comes out.
pub const ROW_DISC_OUT: &str = "Disc out";
/// When the disc's files are in the library.
pub const ROW_LIBRARY: &str = "In your library";
/// What a drive holds: [`DRIVE_EMPTY`] or [`DRIVE_DISC`].
pub const ROW_DRIVE: &str = "Drive";
pub const DRIVE_EMPTY: &str = "Empty";
pub const DRIVE_DISC: &str = "Disc";
/// The free space of the fullest folder.
pub const ROW_FREE_SPACE: &str = "Free space";
/// When the engine stopped.
pub const ROW_STOPPED: &str = "Stopped";
/// When the reading of the disc began.
pub const ROW_STARTED: &str = "Started";
/// Since when a disc waits, or since when its work has stopped.
pub const ROW_SINCE: &str = "Since";
/// In the place of a time that the engine does not know.
pub const NO_ESTIMATE: &str = "no estimate yet";

/// Under the bulbs, before the first share of the copy.
pub const NOTE_JUST_STARTED: &str = "The copy has just started.";
/// Under the bulbs; `{when}` is [`IN_ABOUT_MINUTES`] or [`IN_A_FEW_MINUTES`].
pub const NOTE_COPIED: &str = "{percent}% copied. The disc comes out {when}.";
/// Under the bulbs, while the engine has no time for the disc.
pub const NOTE_NO_ESTIMATE: &str = "{percent}% copied. There is no estimate yet for the disc.";
/// Under the bulbs, while the drive reads badly.
pub const NOTE_TROUBLE: &str = "The drive has trouble with this disc. lazymkv keeps trying.";

/// The heading of the card with the four steps. While the sign names another disc, its title stands there instead.
pub const CARD_THIS_DISC: &str = "This disc";
/// The four steps of a movie's disc.
pub const STEP_READ: &str = "Read the disc";
pub const STEP_COPY: &str = "Copy the movie";
pub const STEP_CHECK: &str = "Check the copy";
pub const STEP_LIBRARY: &str = "Put it in your library";
/// The second and the fourth step of a show's disc.
pub const STEP_COPY_SHOW: &str = "Copy the episodes";
pub const STEP_LIBRARY_SHOW: &str = "Put them in your library";
/// Beside a step: how far it is.
pub const STEP_DONE: &str = "Done";
pub const STEP_NOW: &str = "Now";
pub const STEP_NEXT: &str = "Next";
pub const STEP_LATER: &str = "Later";
/// Beside the last step, when the engine knows the time.
pub const STEP_ABOUT: &str = "About {time}";
/// Below the steps, a line for each other disc in work.
pub const ALSO_IN_WORK: &str = "Also in work: {title}";
/// The same for each disc in another drive of which nothing has told yet: the one in work comes first (SP-E75).
pub const NEXT_DISC: &str = "Next: {title}";

/// The heading of the last check's card.
pub const CARD_LAST_CHECK: &str = "Last check, {time}";
/// The same without a time.
pub const CARD_NO_CHECK: &str = "Last check";
/// In the place of the check's lines, until the engine has made a whole one.
pub const NO_CHECK_YET: &str = "No check yet";
/// Beside each line of the check.
pub const CHECK_OK: &str = "OK";
pub const CHECK_PROBLEM: &str = "Problem";
pub const CHECK_NOT_YET: &str = "Not checked yet";
pub const CHECK_NOT_NEEDED: &str = "Not needed";

/// The heading of the card of what waits for the user.
pub const CARD_WAITING: &str = "Waiting for you";
/// In that card, when nothing waits.
pub const WAITING_NONE: &str = "Nothing. If lazymkv is not sure about a disc, it asks you here.";
/// Below what waits, when it is a question and stops no other disc.
pub const WAITING_BELOW: &str = "Other discs go on while this one waits.";
/// Beside a title, in the place of its question, from the user's answer until lazymkv goes on with that disc (SP-E85).
pub const ANSWERED: &str = "Answered. It goes on in a moment.";
/// Beside a title whose copy failed or was stopped, once a younger copy of the same disc is there (SP-E103).
pub const EARLIER_TRY: &str = "This is an earlier try. The disc was put in again after it.";
/// Beside a title whose copy stopped since its disc is not in the drive.
pub const WAITING_FOR_DISC: &str = "Put the disc in again. lazymkv goes on with it.";
/// After the engine's sentence on a failed copy, in the place of [`BUTTON_TRY_AGAIN`], once that was pressed and the
/// work on another disc comes first (SP-E68).
pub const WAITING_FOR_TURN: &str = "lazymkv tries this one again when the work before it is done.";
/// Beside a disc that was copied before, once the user chose [`BUTTON_COPY_AGAIN`].
pub const WAITING_FOR_COPY: &str = "Put the disc in again. lazymkv then copies it once more.";
/// The title of a new question on what to keep that came with an update; what is new stands beside it (SP-E81).
pub const KEEP_NEWS_TITLE: &str = "What to keep";
/// The title of a setting that is wrong; the engine's reason stands beside it.
pub const A_SETTING: &str = "A setting";
/// The titles of the folders in which the last check found a problem.
pub const FOLDER_FOR_MOVIES: &str = "Folder for movies";
pub const FOLDER_FOR_SHOWS: &str = "Folder for TV shows";
pub const FOLDER_FOR_WORK: &str = "Folder for work in progress";

/// The heading of the card of what was filed today.
pub const CARD_DONE: &str = "Done today";
/// In that card, when nothing was filed yet.
pub const DONE_NONE: &str = "Nothing yet. What lazymkv puts in your library shows here.";
/// The line of a ticket; `{what}` is [`TICKET_MOVIE`], or a show's episodes.
pub const ADDED_AT: &str = "{what}, added at {time}";
/// The same for another day.
pub const ADDED_ON: &str = "{what}, added on {date}";
/// What a movie's ticket says it is.
pub const TICKET_MOVIE: &str = "Movie";
/// A show whose episodes the engine does not name.
pub const TICKET_SHOW: &str = "TV show";

/// The heading of the card that stands in the place of the last check until the set-up is finished.
pub const CARD_SET_UP: &str = "Set-up";
/// Its text.
pub const SET_UP_COMES: &str = "The set-up comes with the next version of this app.";

/// The heading of the first card when the engine does not run or did not start.
pub const CARD_START: &str = "Start it again";
/// Its text.
pub const START_SAFE: &str = "Your library is safe. Nothing in it was changed.";
/// Below it, when the task that starts lazymkv is missing or switched off.
pub const START_NOT_BY_ITSELF: &str = "Windows no longer starts it by itself.";
/// Below it, when the engine said why it did not start.
pub const START_REASON: &str = "It gave this reason: {reason}";
/// The heading of the second card, when a disc was being copied.
pub const CARD_IN_DRIVE: &str = "The disc in the drive";
/// Its text.
pub const IN_DRIVE: &str = "{title} was being copied. Leave the disc in. lazymkv goes on with it after it starts.";
/// The heading of the last card.
pub const CARD_STOPS_AGAIN: &str = "If it stops again";
/// Its text.
pub const STOPS_AGAIN: &str =
    "Restart the PC. If that does not help, choose Help at the top. It shows what went wrong.";
/// The heading of the card when lazymkv can't be reached.
pub const CARD_TRY_AGAIN: &str = "Try again";
/// Its text.
pub const ANOTHER_USER: &str = "Perhaps another Windows user on this PC is running it.";
/// The heading of the card when the engine and the app are not of one version.
pub const CARD_UPDATE: &str = "Finish the update";
/// Its text.
pub const UPDATE_START_AGAIN: &str = "lazymkv was updated. Start it again to finish.";
/// Its text once the user asked for the restart while a disc is in work.
pub const UPDATE_BY_ITSELF: &str = "It restarts by itself when the disc in work is done.";
/// Its text when the app can do nothing more.
pub const UPDATE_RESTART_PC: &str = "Restart the PC to finish the update.";

/// The page's buttons: open the questions about a disc, or about what to keep.
pub const BUTTON_ANSWER: &str = "Answer";
/// Go on with a disc that waits or failed; look for the engine again.
pub const BUTTON_TRY_AGAIN: &str = "Try again";
/// Delete what was copied of a disc whose copy failed.
pub const BUTTON_DELETE_COPY: &str = "Delete this copy";
/// Stop the copy that runs.
pub const BUTTON_STOP: &str = "Stop this copy";
/// Copy a disc once more that was copied before.
pub const BUTTON_COPY_AGAIN: &str = "Copy it again";
/// Make the last check again, or one line of it.
pub const BUTTON_CHECK_AGAIN: &str = "Check again";
/// Start the engine.
pub const BUTTON_START: &str = "Start lazymkv";
/// Make Windows start lazymkv by itself again, and start it.
pub const BUTTON_REPAIR: &str = "Repair";
/// Start the engine after a start that failed.
pub const BUTTON_START_AGAIN: &str = "Start again";
/// Restart lazymkv after an update.
pub const BUTTON_RESTART: &str = "Restart lazymkv";
/// The same while a disc is in work.
pub const BUTTON_RESTART_IDLE: &str = "Restart when lazymkv is idle";
/// In the place of [`BUTTON_STOP`] until the engine answers.
pub const BUTTON_STOPPING: &str = "Stopping…";
/// In the place of [`BUTTON_CHECK_AGAIN`].
pub const BUTTON_CHECKING: &str = "Checking…";
/// In the place of every other button.
pub const BUTTON_ONE_MOMENT: &str = "One moment…";

/// Asked before the copy of a disc is stopped.
pub const ASK_STOP: &str = "Stop copying {title}? You can start it again later.";
/// In the place of `{title}` in these questions, for a disc that the page calls [`YOUR_DISC`] (SP-E39).
pub const ASK_YOUR_DISC: &str = "your disc";
/// Asked before what was copied of a disc is deleted. The next sentences follow it, as far as each is true.
pub const ASK_DELETE: &str = "Delete the copy of {title}?";
/// How much that is, when the engine could count it.
pub const DELETE_FREES: &str = "This frees {size}.";
/// What it means for a movie that is not in the library.
pub const DELETE_COSTS: &str = "To have the movie, you need to put the disc in again and copy it once more.";
/// The same for a show.
pub const DELETE_COSTS_SHOW: &str = "To have the episodes, you need to put the disc in again and copy it once more.";
/// In the place of [`DELETE_COSTS`] for a movie that is in the library already (SP-E40).
pub const DELETE_LEAVES: &str = "The movie in your library stays.";
/// The same for a show.
pub const DELETE_LEAVES_SHOW: &str = "The episodes in your library stay.";
/// The library's files that this copy replaced are kept for some days, and are not deleted with it.
pub const DELETE_KEEPS: &str = "{count} older files that lazymkv moved aside stay for now.";
/// The same for one file.
pub const DELETE_KEEPS_ONE: &str = "1 older file that lazymkv moved aside stays for now.";
/// In the place of [`DELETE_KEEPS`] where the user keeps replaced files for 0 days.
pub const DELETE_TAKES: &str = "{count} older files that lazymkv moved aside are deleted too.";
/// The same for one file.
pub const DELETE_TAKES_ONE: &str = "1 older file that lazymkv moved aside is deleted too.";
/// The engine refused what a button asked for; its reason stands below.
pub const REFUSED: &str = "lazymkv could not do that.";
/// The window with the questions about a disc, or about what to keep, did not open.
pub const SHEET_NOT_OPENED: &str = "lazymkv could not open the questions.";

/// The lines of the last check, and the titles of a problem that one of them found. The last one shows only then.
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

/// `sentence` with its places filled: `("title", "Marmalade Station")` goes where it says `{title}` (SP-E6). All of
/// them are filled in one pass that never looks into what it put in, since a title can hold braces of its own
/// (SP-E27). A place that `places` does not name stays as it is.
pub fn filled(sentence: &str, places: &[(&str, &str)]) -> String {
    let mut said = String::with_capacity(sentence.len());
    let mut rest = sentence;
    while let Some((before, after)) = rest.split_once('{') {
        said.push_str(before);
        let place = after.split_once('}').and_then(|(name, left)| {
            let (_, value) = places.iter().find(|(place, _)| *place == name)?;
            Some((*value, left))
        });
        rest = match place {
            Some((value, left)) => {
                said.push_str(value);
                left
            }
            None => {
                said.push('{');
                after
            }
        };
    }
    said + rest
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
    pub const NEXT_STATE: &str = "Next state";
    pub const OPEN_PAGE: &str = "Open a web page";
    pub const CHANGE: &str = "Change every second";
    pub const END: &str = "End this app";
    /// The text of the test message.
    pub const MESSAGE: &str = "This is a test message.";
    /// The web page that it opens.
    pub const PAGE: &str = "https://github.com/krcm0209/lazymkv";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_is_filled_in_one_pass() {
        let places = [("percent", "62"), ("when", "in a few minutes")];
        assert_eq!(filled(NOTE_COPIED, &places), "62% copied. The disc comes out in a few minutes.");
        // A title is somebody else's text: what looks like a place in it is none (SP-E27).
        let places = [("title", "{state} {title} {"), ("state", "Copying")];
        assert_eq!(filled(NEW_STATE, &places), "{state} {title} {: Copying");
        assert_eq!(filled("{one} and {two", &[("one", "1"), ("two", "2")]), "1 and {two");
        assert_eq!(filled(NEW_STATE, &[("state", "Copying")]), "{title}: Copying");
    }
}
