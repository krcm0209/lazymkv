//! The self-test in plain words: one word for each result of a check (`CheckCode`) and the sentence the desktop app
//! and `lazymkvctl` show for it (`check_text`). Pure (no I/O).

use crate::ipc::SelfTestCheck;

/// The self-test's rows in its order. Def: the desktop app's engine part, task 8. Use: the desktop app's engine part,
/// tasks 10 and 11.
pub const CHECK_ROWS: [&str; 19] = [
    "makemkvcon",
    "makemkv_key",
    "drive",
    "mkvmerge",
    "ffprobe",
    "ffmpeg",
    "java",
    "staging_root",
    "tuning_root",
    "movies_root",
    "tv_root",
    "tmdb_token",
    "ha_webhook_url",
    "webhook_url",
    "menu_runtime",
    "menu_launcher",
    "menu_access",
    "menu_java",
    "start_at_sign_in",
];

/// The free bytes below which the work folder warns of little room (`CheckCode::LittleRoom`): what a 4K disc can need.
/// Def: the desktop app's engine part, task 8. Use: the desktop app's engine part, task 9.
pub const ROOM_FOR_A_DISC: u64 = 100_000_000_000;

/// The result of a check in one word (EP-R14). The list is closed: a word of a newer engine reads as `Other`. Def: the
/// desktop app's engine part, task 8. Use: the desktop app's engine part, tasks 9 to 13.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckCode {
    /// All is well.
    Ok,
    /// The check has not run since the engine started.
    NotChecked,
    /// The check was stopped before its end.
    Cancelled,
    /// The program is not there.
    NotFound,
    /// The program is there and did not run to its end.
    NotRun,
    /// The program is older than the version lazymkv needs.
    BelowMinimum,
    /// MakeMKV's window is open.
    MakemkvOpen,
    /// Somebody else runs MakeMKV's command line.
    MakemkvBusy,
    /// MakeMKV does not accept its key, or it printed message 5095, whose meaning is not known, also without a key.
    LicenceRefused,
    /// The setting or the secret has no value.
    NotSet,
    /// The message channel is switched off.
    SwitchedOff,
    /// Agent mode is off.
    ModeOff,
    /// The folder does not exist, or nothing is shared under its name.
    Missing,
    /// The value is not a folder's full name.
    NotAPath,
    /// The computer, the drive or the service does not answer.
    NoAnswer,
    /// The share asks for a login, and none is stored.
    AsksLogin,
    /// The share did not accept the login.
    LoginRefused,
    /// The computer knows the login's name, and its account may not be used now: it is locked, switched off or expired,
    /// or it needs a new password.
    LoginBlocked,
    /// Windows is connected to that computer under another name.
    OtherLogin,
    /// The folder opens, but only until the next restart: not with lazymkv's own login.
    SessionLogin,
    /// The login is right, but may not open the folder.
    NoAccess,
    /// The folder opens, but nothing can be saved in it.
    NoWrite,
    /// The folder is fine and has little room.
    LittleRoom,
    /// The folder is lazymkv's own or lies in it.
    InsideLazymkv,
    /// lazymkv's own folder lies in the folder.
    HoldsLazymkv,
    /// One of the settings' folders lies in another, where it may not.
    Overlaps,
    /// TMDb does not accept the key.
    KeyRefused,
    /// The key is TMDb's short one.
    ShortKey,
    /// The value is not a web address.
    NotAnAddress,
    /// Windows has no optical drive.
    NoDrive,
    /// Windows has an optical drive that MakeMKV does not list.
    DriveUnseen,
    /// Task Scheduler has no task that starts lazymkv.
    NoTask,
    /// The task that starts lazymkv is switched off.
    TaskOff,
    /// MakeMKV has no key, and its free trial has not begun as far as it says.
    NoKey,
    /// MakeMKV runs in its free trial.
    Trial,
    /// MakeMKV's free trial is over, and it has no key.
    TrialOver,
    /// This version of MakeMKV has passed its time limit and does nothing any more.
    Outdated,
    /// Anything else that went wrong; `detail` says what.
    Failed,
    /// No word, from an older engine, or one this program does not know; `detail` says what.
    #[default]
    #[serde(other)]
    Other,
}

impl CheckCode {
    /// Every word, in the order of the enum.
    pub const ALL: [CheckCode; 39] = [
        CheckCode::Ok,
        CheckCode::NotChecked,
        CheckCode::Cancelled,
        CheckCode::NotFound,
        CheckCode::NotRun,
        CheckCode::BelowMinimum,
        CheckCode::MakemkvOpen,
        CheckCode::MakemkvBusy,
        CheckCode::LicenceRefused,
        CheckCode::NotSet,
        CheckCode::SwitchedOff,
        CheckCode::ModeOff,
        CheckCode::Missing,
        CheckCode::NotAPath,
        CheckCode::NoAnswer,
        CheckCode::AsksLogin,
        CheckCode::LoginRefused,
        CheckCode::LoginBlocked,
        CheckCode::OtherLogin,
        CheckCode::SessionLogin,
        CheckCode::NoAccess,
        CheckCode::NoWrite,
        CheckCode::LittleRoom,
        CheckCode::InsideLazymkv,
        CheckCode::HoldsLazymkv,
        CheckCode::Overlaps,
        CheckCode::KeyRefused,
        CheckCode::ShortKey,
        CheckCode::NotAnAddress,
        CheckCode::NoDrive,
        CheckCode::DriveUnseen,
        CheckCode::NoTask,
        CheckCode::TaskOff,
        CheckCode::NoKey,
        CheckCode::Trial,
        CheckCode::TrialOver,
        CheckCode::Outdated,
        CheckCode::Failed,
        CheckCode::Other,
    ];
}

/// The sentence the user reads for `check`. A row and a word that have none show the engine's own text, `detail`, and
/// so does a sentence whose host, version or number the check does not name. Def: the desktop app's engine part,
/// task 8. Use: the desktop app's engine part, tasks 11 to 13, and the desktop app.
pub fn check_text(check: &SelfTestCheck) -> String {
    sentence(check).unwrap_or_else(|| check.detail.clone())
}

/// The sentence of a check's row and word, or None.
fn sentence(check: &SelfTestCheck) -> Option<String> {
    match (check.name.as_str(), check.code) {
        (_, CheckCode::NotChecked) => said("Not checked yet."),
        (_, CheckCode::Cancelled) => said("The check was stopped. Choose Check again."),
        ("makemkvcon", _) => makemkv_text(check),
        ("makemkv_key", code) => makemkvs_key_text(code),
        ("drive", _) => drive_text(check),
        ("mkvmerge" | "ffprobe" | "ffmpeg", code) => part_text(code),
        ("java", _) => java_text(check),
        ("folder", CheckCode::Ok) => said("The folder is there now."),
        ("folder", CheckCode::Missing) => said("The folder above it does not exist either. Choose another one."),
        ("staging_root" | "tuning_root" | "movies_root" | "tv_root" | "folder", _) => folder_text(check),
        ("tmdb_token", code) => key_text(code),
        ("ha_webhook_url" | "webhook_url", _) => address_text(check),
        ("menu_runtime" | "menu_launcher" | "menu_access" | "menu_java", code) => agent_text(code),
        ("start_at_sign_in", code) => start_text(code),
        (name, _) if name.starts_with("share:") => login_text(check),
        _ => None,
    }
}

/// A sentence that takes nothing from the check.
fn said(text: &str) -> Option<String> {
    Some(text.to_string())
}

/// What the check names, None also for an empty text, which would leave a hole in the sentence.
fn named(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

fn makemkv_text(check: &SelfTestCheck) -> Option<String> {
    match check.code {
        CheckCode::Ok => Some(format!("Version {} is installed.", named(&check.version)?)),
        CheckCode::NotFound => {
            said("MakeMKV is not installed. Open its website, download it and install it. Then choose Check again.")
        }
        CheckCode::BelowMinimum => {
            let (version, minimum) = (named(&check.version)?, named(&check.minimum)?);
            Some(format!(
                "Version {version} is too old. lazymkv needs {minimum} or newer. Install the new one over it."
            ))
        }
        CheckCode::MakemkvOpen => said("MakeMKV is open. Close its window, then choose Check again."),
        CheckCode::MakemkvBusy => {
            said("Another program is using MakeMKV. Wait until it is done, then choose Check again.")
        }
        CheckCode::Outdated => said(
            "This version of MakeMKV has stopped working. Install the newest one over it, then choose Check again.",
        ),
        // From an engine that has no row for the key yet.
        CheckCode::LicenceRefused => makemkvs_key_text(check.code),
        CheckCode::NotRun => said("MakeMKV did not answer. Restart the PC, then choose Check again."),
        _ => None,
    }
}

/// MakeMKV's key. Whether MakeMKV accepts it is not known before a Blu-ray is opened, so nothing here says that it
/// does (the set-up's plan, SU-R2).
fn makemkvs_key_text(code: CheckCode) -> Option<String> {
    match code {
        CheckCode::Ok => said("MakeMKV has a key."),
        CheckCode::Trial => said("MakeMKV is in its free trial. It needs a key when that ends."),
        CheckCode::NoKey => said(
            "MakeMKV has no key yet. DVDs work without one. A Blu-ray needs a key or MakeMKV's free trial. The trial \
             lasts 30 days. MakeMKV offers it once, when you open a Blu-ray in its window.",
        ),
        CheckCode::TrialOver => said(
            "MakeMKV's free trial is over. Get a key. Then open MakeMKV, choose Help, then Register, and paste it. \
             Then close MakeMKV.",
        ),
        CheckCode::LicenceRefused => said(
            "MakeMKV does not accept its key. Open MakeMKV, choose Help, then Register, and paste a new key. \
             Then close MakeMKV.",
        ),
        _ => None,
    }
}

/// `found` holds the drives' letters, as `D:, E:`.
fn drive_text(check: &SelfTestCheck) -> Option<String> {
    match check.code {
        CheckCode::Ok => match named(&check.found)?.split(',').filter(|drive| !drive.trim().is_empty()).count() {
            0 => None,
            1 => said("One drive found."),
            drives => Some(format!("{drives} drives found.")),
        },
        CheckCode::NoDrive => said("No disc drive found. Plug it in, wait a moment, then choose Check again."),
        CheckCode::DriveUnseen => {
            said("Windows sees the drive, but MakeMKV does not. Restart the PC, then choose Check again.")
        }
        _ => None,
    }
}

/// The programs that come with lazymkv.
fn part_text(code: CheckCode) -> Option<String> {
    match code {
        CheckCode::Ok => said("Ready."),
        CheckCode::NotFound | CheckCode::NotRun | CheckCode::BelowMinimum => {
            said("A part of lazymkv is missing. Install lazymkv again. Your settings stay.")
        }
        _ => None,
    }
}

fn java_text(check: &SelfTestCheck) -> Option<String> {
    match check.code {
        CheckCode::Ok => Some(format!("Java {} is installed.", java_number(named(&check.version)?)?)),
        CheckCode::NotFound => {
            said("Not installed. On some discs MakeMKV uses it to tell the real movie from copies made to mislead.")
        }
        CheckCode::NotRun => said(
            "Java is installed, but it does not start. On some discs MakeMKV uses it to tell the real movie from \
             copies made to mislead.",
        ),
        _ => None,
    }
}

/// The number people know a Java by: 8 for `1.8.0_471`, since Java called itself 1.N up to 8, and 21 for `21.0.2`.
fn java_number(version: &str) -> Option<&str> {
    let version = version.strip_prefix("1.").unwrap_or(version);
    version.split(|letter: char| !letter.is_ascii_digit()).next().filter(|number| !number.is_empty())
}

/// The folders of the settings, and what a folder that is made has in common with them.
fn folder_text(check: &SelfTestCheck) -> Option<String> {
    let host = named(&check.host);
    // A share whose computer is not named: what is said of a folder of this PC would be wrong.
    let unnamed_share = named(&check.path).is_some_and(|path| path.starts_with(r"\\") || path.starts_with("//"));
    match check.code {
        CheckCode::Ok => Some(match check.free_bytes {
            Some(free) if free < 2 * GB => "lazymkv can save here, but less than 2 GB are free.".to_string(),
            Some(free) => format!("lazymkv can save here. {} free.", room(free)),
            None => "lazymkv can save here.".to_string(),
        }),
        CheckCode::NotSet => match check.name.as_str() {
            "tv_root" => said("No folder for TV shows yet. A disc with episodes waits until there is one."),
            // It passes while no tuning evidence is kept (EP-R27).
            "tuning_root" if check.ok => said("Not needed."),
            _ => said("Choose a folder first."),
        },
        CheckCode::Missing => said("This folder does not exist. Choose another one, or make it first."),
        CheckCode::NotAPath => said(
            r"This is not a full name of a folder. A full name looks like D:\Movies or \\homeserver\media\Movies.",
        ),
        CheckCode::NoAnswer => match host {
            Some(host) => Some(format!("The computer {host} does not answer. Is it switched on?")),
            None if unnamed_share => None,
            None => said("This drive is not there. Is it plugged in?"),
        },
        CheckCode::AsksLogin => said("This folder asks for a name and a password."),
        CheckCode::LoginRefused => Some(format!("{} did not accept this name and password.", host?)),
        CheckCode::LoginBlocked => Some(format!(
            "{} knows this name, but its account can't be used now. It may be locked, switched off, or in need of a \
             new password. Look at it on that computer, then check again.",
            host?
        )),
        CheckCode::OtherLogin => Some(format!(
            "Windows is already connected to {} under another name. Restart the PC, then enter the name and \
             password here.",
            host?
        )),
        CheckCode::SessionLogin => Some(format!(
            "lazymkv gets in now. To make sure it still does after a restart, enter the name and password you use \
             for {}.",
            host?
        )),
        CheckCode::NoAccess => match host {
            Some(host) => Some(format!(
                "{host} knows this name, but does not let it open this folder. On that computer, let your account in. \
                 Then check again."
            )),
            None if unnamed_share => None,
            None => said("Windows does not let lazymkv open this folder. Choose another one."),
        },
        CheckCode::NoWrite => said(
            "lazymkv can open this folder but can't save in it. On the computer that holds the folder, let your \
             account change files there. Then check again.",
        ),
        CheckCode::LittleRoom => {
            let free = check.free_bytes?;
            let left = if free < 2 * GB { "Less than 2 GB".to_string() } else { format!("Only {}", room(free)) };
            Some(format!("{left} are free. A 4K disc can need about 100 GB."))
        }
        CheckCode::InsideLazymkv => said("Please choose a folder outside lazymkv's own folder."),
        CheckCode::HoldsLazymkv => said("lazymkv itself is inside this folder. Please choose another one."),
        CheckCode::Overlaps => said(
            "One of lazymkv's folders is inside another. The work in progress needs a folder of its own, outside the \
             movies and the TV shows.",
        ),
        _ => None,
    }
}

/// One GB as `ROOM_FOR_A_DISC` counts it.
const GB: u64 = 1_000_000_000;

/// Free room in words, rounded down: whole GB, and from 1 TB on TB with one decimal.
fn room(free: u64) -> String {
    if free < 1_000 * GB {
        return format!("{} GB", free / GB);
    }
    let tenths = free / (100 * GB);
    format!("{}.{} TB", tenths / 10, tenths % 10)
}

/// A share's name and password that were tried. The sentence of a drive that is not there would be wrong here, so a
/// check without a host shows the engine's own text.
fn login_text(check: &SelfTestCheck) -> Option<String> {
    let host = named(&check.host)?;
    match check.code {
        CheckCode::Ok => Some(format!("{host} accepts this name and password.")),
        CheckCode::LoginRefused
        | CheckCode::LoginBlocked
        | CheckCode::OtherLogin
        | CheckCode::NoAnswer
        | CheckCode::Missing
        | CheckCode::NoAccess => folder_text(check),
        _ => None,
    }
}

/// TMDb's key.
fn key_text(code: CheckCode) -> Option<String> {
    match code {
        CheckCode::Ok => said("TMDb accepts this key."),
        CheckCode::NotSet => said("Paste your key here first."),
        CheckCode::ShortKey => said(
            "This is the short key. lazymkv needs the long one, called API Read Access Token. It is on the same page.",
        ),
        CheckCode::KeyRefused => said("TMDb does not accept this key. Copy it again, the whole text."),
        CheckCode::NoAnswer => said("TMDb does not answer. Is this PC online?"),
        // It answered, but with neither a yes nor a no to the key.
        CheckCode::Failed => said("TMDb has a problem right now. Try again later."),
        _ => None,
    }
}

/// The two addresses messages go to.
fn address_text(check: &SelfTestCheck) -> Option<String> {
    match check.code {
        CheckCode::Ok => Some(format!("{} answers at this address.", named(&check.host)?)),
        CheckCode::NotSet => said("It sends nothing: no address yet."),
        CheckCode::SwitchedOff => said("Switched off."),
        CheckCode::NotAnAddress => said("This is not a web address. It starts with http:// or https://."),
        CheckCode::NoAnswer => Some(format!("{} does not answer at this address.", named(&check.host)?)),
        _ => None,
    }
}

/// The four parts of agent mode.
fn agent_text(code: CheckCode) -> Option<String> {
    match code {
        CheckCode::Ok => said("Ready."),
        CheckCode::ModeOff => said("Agent mode is off."),
        _ => None,
    }
}

fn start_text(code: CheckCode) -> Option<String> {
    match code {
        CheckCode::Ok => said("lazymkv starts by itself when you sign in to Windows."),
        CheckCode::NoTask => {
            said("Windows does not start lazymkv by itself. Install lazymkv again. Your settings stay.")
        }
        CheckCode::TaskOff => {
            said("The start at sign-in is switched off in Windows' Task Scheduler. Switch it on there.")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SHARE: &str = r"share:\\homeserver\media";
    const MAKEMKV: &[&str] = &["makemkvcon"];
    const MAKEMKVS_KEY: &[&str] = &["makemkv_key"];
    const DRIVE: &[&str] = &["drive"];
    const PARTS: &[&str] = &["mkvmerge", "ffprobe", "ffmpeg"];
    const JAVA: &[&str] = &["java"];
    const ROOTS: &[&str] = &["staging_root", "tuning_root", "movies_root", "tv_root"];
    const ROOTS_AND_LOGIN: &[&str] = &["staging_root", "tuning_root", "movies_root", "tv_root", SHARE];
    /// The four folders of the settings and the one that is made: most sentences are the same for all five.
    const FOLDERS: &[&str] = &["staging_root", "tuning_root", "movies_root", "tv_root", "folder"];
    /// The folders and a share's login.
    const REACHED: &[&str] = &["staging_root", "tuning_root", "movies_root", "tv_root", "folder", SHARE];
    const KEY: &[&str] = &["tmdb_token"];
    const ADDRESSES: &[&str] = &["ha_webhook_url", "webhook_url"];
    const AGENT: &[&str] = &["menu_runtime", "menu_launcher", "menu_access", "menu_java"];
    const START: &[&str] = &["start_at_sign_in"];

    /// Every line of the plan's table (Task 8) but the two that are for any row: the rows, the word, and the sentence
    /// of a check that `full` makes. With them the lines on MakeMKV's key and `Outdated` (the set-up's plan, task 1).
    const SENTENCES: &[(&[&str], CheckCode, &str)] = &[
        (MAKEMKV, CheckCode::Ok, "Version 1.17 is installed."),
        (MAKEMKV, CheckCode::NotFound,
            "MakeMKV is not installed. Open its website, download it and install it. Then choose Check again."),
        (MAKEMKV, CheckCode::BelowMinimum,
            "Version 1.17 is too old. lazymkv needs 2.0.0 or newer. Install the new one over it."),
        (MAKEMKV, CheckCode::MakemkvOpen, "MakeMKV is open. Close its window, then choose Check again."),
        (MAKEMKV, CheckCode::MakemkvBusy,
            "Another program is using MakeMKV. Wait until it is done, then choose Check again."),
        (MAKEMKV, CheckCode::LicenceRefused,
            "MakeMKV does not accept its key. Open MakeMKV, choose Help, then Register, and paste a new key. \
             Then close MakeMKV."),
        (MAKEMKV, CheckCode::Outdated,
            "This version of MakeMKV has stopped working. Install the newest one over it, then choose Check again."),
        (MAKEMKV, CheckCode::NotRun, "MakeMKV did not answer. Restart the PC, then choose Check again."),
        (MAKEMKVS_KEY, CheckCode::Ok, "MakeMKV has a key."),
        (MAKEMKVS_KEY, CheckCode::Trial, "MakeMKV is in its free trial. It needs a key when that ends."),
        (MAKEMKVS_KEY, CheckCode::NoKey,
            "MakeMKV has no key yet. DVDs work without one. A Blu-ray needs a key or MakeMKV's free trial. The trial \
             lasts 30 days. MakeMKV offers it once, when you open a Blu-ray in its window."),
        (MAKEMKVS_KEY, CheckCode::TrialOver,
            "MakeMKV's free trial is over. Get a key. Then open MakeMKV, choose Help, then Register, and paste it. \
             Then close MakeMKV."),
        (MAKEMKVS_KEY, CheckCode::LicenceRefused,
            "MakeMKV does not accept its key. Open MakeMKV, choose Help, then Register, and paste a new key. \
             Then close MakeMKV."),
        (DRIVE, CheckCode::Ok, "One drive found."),
        (DRIVE, CheckCode::NoDrive, "No disc drive found. Plug it in, wait a moment, then choose Check again."),
        (DRIVE, CheckCode::DriveUnseen,
            "Windows sees the drive, but MakeMKV does not. Restart the PC, then choose Check again."),
        (PARTS, CheckCode::Ok, "Ready."),
        (PARTS, CheckCode::NotFound,
            "A part of lazymkv is missing. Install lazymkv again. Your settings stay."),
        (PARTS, CheckCode::NotRun,
            "A part of lazymkv is missing. Install lazymkv again. Your settings stay."),
        (PARTS, CheckCode::BelowMinimum,
            "A part of lazymkv is missing. Install lazymkv again. Your settings stay."),
        (JAVA, CheckCode::Ok, "Java 17 is installed."),
        (JAVA, CheckCode::NotFound,
            "Not installed. On some discs MakeMKV uses it to tell the real movie from copies made to mislead."),
        (JAVA, CheckCode::NotRun,
            "Java is installed, but it does not start. On some discs MakeMKV uses it to tell the real movie from \
             copies made to mislead."),
        (ROOTS, CheckCode::Ok, "lazymkv can save here. 40 GB free."),
        (&["staging_root", "tuning_root", "movies_root", "folder"], CheckCode::NotSet, "Choose a folder first."),
        (&["tv_root"], CheckCode::NotSet,
            "No folder for TV shows yet. A disc with episodes waits until there is one."),
        (ROOTS_AND_LOGIN, CheckCode::Missing, "This folder does not exist. Choose another one, or make it first."),
        (FOLDERS, CheckCode::NotAPath,
            "This is not a full name of a folder. A full name looks like D:\\Movies or \\\\homeserver\\media\\Movies."),
        (REACHED, CheckCode::NoAnswer, "The computer homeserver does not answer. Is it switched on?"),
        (FOLDERS, CheckCode::AsksLogin, "This folder asks for a name and a password."),
        (REACHED, CheckCode::LoginRefused, "homeserver did not accept this name and password."),
        (REACHED, CheckCode::LoginBlocked,
            "homeserver knows this name, but its account can't be used now. It may be locked, switched off, or in need \
             of a new password. Look at it on that computer, then check again."),
        (REACHED, CheckCode::OtherLogin,
            "Windows is already connected to homeserver under another name. Restart the PC, then enter the name and \
             password here."),
        (FOLDERS, CheckCode::SessionLogin,
            "lazymkv gets in now. To make sure it still does after a restart, enter the name and password you use \
             for homeserver."),
        (REACHED, CheckCode::NoAccess,
            "homeserver knows this name, but does not let it open this folder. On that computer, let your account \
             in. Then check again."),
        (FOLDERS, CheckCode::NoWrite,
            "lazymkv can open this folder but can't save in it. On the computer that holds the folder, let your \
             account change files there. Then check again."),
        (FOLDERS, CheckCode::LittleRoom, "Only 40 GB are free. A 4K disc can need about 100 GB."),
        (FOLDERS, CheckCode::InsideLazymkv, "Please choose a folder outside lazymkv's own folder."),
        (FOLDERS, CheckCode::HoldsLazymkv, "lazymkv itself is inside this folder. Please choose another one."),
        (FOLDERS, CheckCode::Overlaps,
            "One of lazymkv's folders is inside another. The work in progress needs a folder of its own, outside the \
             movies and the TV shows."),
        (KEY, CheckCode::Ok, "TMDb accepts this key."),
        (KEY, CheckCode::NotSet, "Paste your key here first."),
        (KEY, CheckCode::ShortKey,
            "This is the short key. lazymkv needs the long one, called API Read Access Token. It is on the same \
             page."),
        (KEY, CheckCode::KeyRefused, "TMDb does not accept this key. Copy it again, the whole text."),
        (KEY, CheckCode::NoAnswer, "TMDb does not answer. Is this PC online?"),
        (KEY, CheckCode::Failed, "TMDb has a problem right now. Try again later."),
        (ADDRESSES, CheckCode::Ok, "homeserver answers at this address."),
        (ADDRESSES, CheckCode::NotSet, "It sends nothing: no address yet."),
        (ADDRESSES, CheckCode::SwitchedOff, "Switched off."),
        (ADDRESSES, CheckCode::NotAnAddress, "This is not a web address. It starts with http:// or https://."),
        (ADDRESSES, CheckCode::NoAnswer, "homeserver does not answer at this address."),
        (&[SHARE], CheckCode::Ok, "homeserver accepts this name and password."),
        (&["folder"], CheckCode::Ok, "The folder is there now."),
        (&["folder"], CheckCode::Missing, "The folder above it does not exist either. Choose another one."),
        (AGENT, CheckCode::Ok, "Ready."),
        (AGENT, CheckCode::ModeOff, "Agent mode is off."),
        (START, CheckCode::Ok, "lazymkv starts by itself when you sign in to Windows."),
        (START, CheckCode::NoTask,
            "Windows does not start lazymkv by itself. Install lazymkv again. Your settings stay."),
        (START, CheckCode::TaskOff,
            "The start at sign-in is switched off in Windows' Task Scheduler. Switch it on there."),
    ];

    /// The self-test's rows, a share's login and a folder that is made.
    fn rows() -> impl Iterator<Item = &'static str> {
        CHECK_ROWS.into_iter().chain([SHARE, "folder"])
    }

    /// The table's sentence for `row` and `code`, None where it has none.
    fn listed(row: &str, code: CheckCode) -> Option<&'static str> {
        match code {
            CheckCode::NotChecked => Some("Not checked yet."),
            CheckCode::Cancelled => Some("The check was stopped. Choose Check again."),
            _ => SENTENCES.iter().find(|(rows, word, _)| rows.contains(&row) && *word == code).map(|line| line.2),
        }
    }

    /// A check of `row` with everything a sentence can need. It passed only with the word `Ok`.
    fn full(row: &str, code: CheckCode) -> SelfTestCheck {
        SelfTestCheck {
            name: row.to_string(),
            ok: code == CheckCode::Ok,
            detail: "engine text".to_string(),
            path: None,
            version: Some("1.17".to_string()),
            found: Some("D:".to_string()),
            busy: false,
            code,
            host: Some("homeserver".to_string()),
            minimum: Some("2.0.0".to_string()),
            free_bytes: Some(40_000_000_000),
        }
    }

    /// The place of a word in `CheckCode::ALL`. No arm for all the others: a new word does not compile until it has a
    /// line here, and then it belongs in `ALL` too.
    fn place(code: CheckCode) -> usize {
        match code {
            CheckCode::Ok => 0,
            CheckCode::NotChecked => 1,
            CheckCode::Cancelled => 2,
            CheckCode::NotFound => 3,
            CheckCode::NotRun => 4,
            CheckCode::BelowMinimum => 5,
            CheckCode::MakemkvOpen => 6,
            CheckCode::MakemkvBusy => 7,
            CheckCode::LicenceRefused => 8,
            CheckCode::NotSet => 9,
            CheckCode::SwitchedOff => 10,
            CheckCode::ModeOff => 11,
            CheckCode::Missing => 12,
            CheckCode::NotAPath => 13,
            CheckCode::NoAnswer => 14,
            CheckCode::AsksLogin => 15,
            CheckCode::LoginRefused => 16,
            CheckCode::LoginBlocked => 17,
            CheckCode::OtherLogin => 18,
            CheckCode::SessionLogin => 19,
            CheckCode::NoAccess => 20,
            CheckCode::NoWrite => 21,
            CheckCode::LittleRoom => 22,
            CheckCode::InsideLazymkv => 23,
            CheckCode::HoldsLazymkv => 24,
            CheckCode::Overlaps => 25,
            CheckCode::KeyRefused => 26,
            CheckCode::ShortKey => 27,
            CheckCode::NotAnAddress => 28,
            CheckCode::NoDrive => 29,
            CheckCode::DriveUnseen => 30,
            CheckCode::NoTask => 31,
            CheckCode::TaskOff => 32,
            CheckCode::NoKey => 33,
            CheckCode::Trial => 34,
            CheckCode::TrialOver => 35,
            CheckCode::Outdated => 36,
            CheckCode::Failed => 37,
            CheckCode::Other => 38,
        }
    }

    #[test]
    fn every_word_has_a_sentence_in_every_row() {
        assert_eq!(CheckCode::ALL.map(place), std::array::from_fn(|at| at));
        for row in rows() {
            for code in CheckCode::ALL {
                let text = check_text(&full(row, code));
                assert!(text.ends_with(['.', '?']) || text == "engine text", "{row} {code:?}: {text}");
                assert!(!text.contains("None") && !text.contains("film"), "{row} {code:?}: {text}");
            }
        }
    }

    #[test]
    fn the_sentences_are_the_designs() {
        for (rows, code, sentence) in SENTENCES {
            for row in *rows {
                assert_eq!(check_text(&full(row, *code)), *sentence, "{row} {code:?}");
            }
        }
        for row in rows().chain(["a_row_of_tomorrow"]) {
            assert_eq!(check_text(&full(row, CheckCode::NotChecked)), "Not checked yet.", "{row}");
            let stopped = "The check was stopped. Choose Check again.";
            assert_eq!(check_text(&full(row, CheckCode::Cancelled)), stopped, "{row}");
        }
    }

    #[test]
    fn a_pair_without_a_sentence_shows_the_engines_own_text() {
        for row in rows().chain(["a_row_of_tomorrow"]) {
            for code in CheckCode::ALL {
                assert_eq!(check_text(&full(row, code)), listed(row, code).unwrap_or("engine text"), "{row} {code:?}");
            }
        }
    }

    /// A sentence that lacks its host, version or number is not said: the engine's own text stands there. Three have
    /// another sentence instead: a folder without a host that does not answer is on a drive that is not there, one that
    /// may not be opened is on this PC, and a folder that is fine can leave its room out.
    #[test]
    fn a_sentence_never_has_a_hole() {
        let unplugged = "This drive is not there. Is it plugged in?";
        for empty in [None, Some(String::new())] {
            for row in rows() {
                for code in CheckCode::ALL {
                    let bare = SelfTestCheck { version: empty.clone(), found: empty.clone(), host: empty.clone(),
                        minimum: empty.clone(), free_bytes: None, ..full(row, code) };
                    let text = check_text(&bare);
                    // The example of a folder's full name is the same for everybody.
                    let shown = text.replace(r"\\homeserver\media\Movies", "");
                    if FOLDERS.contains(&row) && code == CheckCode::NoAnswer {
                        assert_eq!(text, unplugged, "{row}");
                    } else if FOLDERS.contains(&row) && code == CheckCode::NoAccess {
                        assert_eq!(text, CLOSED_HERE, "{row}");
                    } else if ROOTS.contains(&row) && code == CheckCode::Ok {
                        assert_eq!(text, "lazymkv can save here.", "{row}");
                    } else {
                        let whole = check_text(&full(row, code));
                        assert!(text == "engine text" || text == whole, "{row} {code:?}: {text}");
                        let taken = ["homeserver", "1.17", "2.0.0", "40 GB", "17", "One drive"];
                        assert!(!taken.iter().any(|value| shown.contains(value)), "{row} {code:?}: {text}");
                    }
                }
            }
        }
        // One of two is not enough.
        let no_minimum = SelfTestCheck { minimum: None, ..full("makemkvcon", CheckCode::BelowMinimum) };
        assert_eq!(check_text(&no_minimum), "engine text");
    }

    /// What is said of a folder of this PC that may not be opened.
    const CLOSED_HERE: &str = "Windows does not let lazymkv open this folder. Choose another one.";

    /// Without the computer's name, only a folder on a drive has the sentences on a folder of this PC.
    #[test]
    fn a_folder_on_a_share_is_never_called_one_of_this_pc() {
        let unplugged = "This drive is not there. Is it plugged in?";
        for (code, here) in [(CheckCode::NoAnswer, unplugged), (CheckCode::NoAccess, CLOSED_HERE)] {
            for (path, sentence) in [(r"\\homeserver\media", "engine text"), ("//homeserver/media", "engine text"),
                (r"D:\movies", here)] {
                for row in FOLDERS {
                    let unnamed = SelfTestCheck { path: Some(path.to_string()), host: None, ..full(row, code) };
                    assert_eq!(check_text(&unnamed), sentence, "{row} {code:?} {path}");
                }
            }
        }
    }

    #[test]
    fn a_tuning_folder_that_nothing_needs_says_so() {
        let not_needed = SelfTestCheck { ok: true, ..full("tuning_root", CheckCode::NotSet) };
        assert_eq!(check_text(&not_needed), "Not needed.");
        // Only that folder: a work folder that is not set is asked for, whatever its check says.
        let staging = SelfTestCheck { ok: true, ..full("staging_root", CheckCode::NotSet) };
        assert_eq!(check_text(&staging), "Choose a folder first.");
    }

    #[test]
    fn the_drives_are_counted() {
        for (found, sentence) in [("D:", "One drive found."), ("D:, E:", "2 drives found."),
            ("D:, E:, F:", "3 drives found."), (", ", "engine text")] {
            let drive = SelfTestCheck { found: Some(found.to_string()), ..full("drive", CheckCode::Ok) };
            assert_eq!(check_text(&drive), sentence, "{found}");
        }
    }

    /// Java called itself 1.N up to 8, and N since 9.
    #[test]
    fn java_has_the_number_people_know() {
        for (version, sentence) in [("1.8.0_471", "Java 8 is installed."), ("1.7.0_80", "Java 7 is installed."),
            ("9", "Java 9 is installed."), ("21.0.2", "Java 21 is installed."), ("25-ea", "Java 25 is installed."),
            ("unknown", "engine text")] {
            let java = SelfTestCheck { version: Some(version.to_string()), ..full("java", CheckCode::Ok) };
            assert_eq!(check_text(&java), sentence, "{version}");
        }
    }

    /// Whole GB, never rounded up: "only 100 GB" beside "about 100 GB" would puzzle the reader.
    #[test]
    fn the_free_room_is_not_rounded_up() {
        for (free, sentence) in [(ROOM_FOR_A_DISC - 1, "Only 99 GB are free. A 4K disc can need about 100 GB."),
            (40_900_000_000, "Only 40 GB are free. A 4K disc can need about 100 GB."),
            (2_000_000_000, "Only 2 GB are free. A 4K disc can need about 100 GB."),
            (1_999_999_999, "Less than 2 GB are free. A 4K disc can need about 100 GB."),
            (0, "Less than 2 GB are free. A 4K disc can need about 100 GB.")] {
            let room = SelfTestCheck { free_bytes: Some(free), ..full("staging_root", CheckCode::LittleRoom) };
            assert_eq!(check_text(&room), sentence, "{free}");
        }
        for (free, room) in [(3_190_000_000_000, "3.1 TB"), (1_000_000_000_000, "1.0 TB"), (999_999_999_999, "999 GB"),
            (40_900_000_000, "40 GB")] {
            let folder = SelfTestCheck { free_bytes: Some(free), ..full("movies_root", CheckCode::Ok) };
            assert_eq!(check_text(&folder), format!("lazymkv can save here. {room} free."), "{free}");
        }
        for (free, sentence) in [(2_000_000_000, "lazymkv can save here. 2 GB free."),
            (1_999_999_999, "lazymkv can save here, but less than 2 GB are free."),
            (0, "lazymkv can save here, but less than 2 GB are free.")] {
            for row in ROOTS {
                let folder = SelfTestCheck { free_bytes: Some(free), ..full(row, CheckCode::Ok) };
                assert_eq!(check_text(&folder), sentence, "{row} {free}");
            }
        }
    }

    #[test]
    fn each_word_is_written_as_the_design_names_it() {
        let words = ["ok", "not_checked", "cancelled", "not_found", "not_run", "below_minimum", "makemkv_open",
            "makemkv_busy", "licence_refused", "not_set", "switched_off", "mode_off", "missing", "not_a_path",
            "no_answer", "asks_login", "login_refused", "login_blocked", "other_login", "session_login", "no_access",
            "no_write", "little_room", "inside_lazymkv", "holds_lazymkv",
            "overlaps", "key_refused", "short_key", "not_an_address",
            "no_drive", "drive_unseen", "no_task", "task_off", "no_key", "trial", "trial_over", "outdated",
            "failed", "other"];
        assert_eq!(json!(CheckCode::ALL.as_slice()), json!(words.as_slice()));
        assert_eq!(serde_json::from_value::<Vec<CheckCode>>(json!(words.as_slice())).unwrap(), CheckCode::ALL);
        assert_eq!(CheckCode::default(), CheckCode::Other);
    }

    #[test]
    fn a_word_of_a_newer_engine_shows_the_engines_own_text() {
        let read: SelfTestCheck = serde_json::from_value(json!({"name": "tmdb_token", "ok": false,
            "detail": "engine text", "path": null, "version": null, "found": null, "busy": false,
            "code": "moon_phase"})).unwrap();
        assert_eq!((read.code, check_text(&read)), (CheckCode::Other, "engine text".to_string()));
    }

    #[test]
    fn a_check_of_an_older_engine_reads() {
        let read: SelfTestCheck = serde_json::from_value(json!({"name": "tmdb_token", "ok": true,
            "detail": "engine text", "path": null, "version": null, "found": null, "busy": false})).unwrap();
        assert_eq!((read.code, &read.host, &read.minimum, read.free_bytes), (CheckCode::Other, &None, &None, None));
        assert_eq!(check_text(&read), "engine text");
    }
}
