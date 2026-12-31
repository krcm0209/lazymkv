//! The engine's IPC (inter-process communication) messages and the notification payload: the envelope every line of
//! the engine's pipe carries (design part 9.1), the requests a client sends and the replies and pushes the engine
//! sends back (design part 9.3), the self-test (spec 4.5) and the notification of spec 12. Pure serde types and
//! string functions with no I/O (RP19): the engine's server (Task 26) and `lazymkvctl` (Task 28) share them, so both
//! read and write one JSON shape.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{json, Map, Value};

use crate::check_text::CheckCode;
use crate::job::{FailureClass, NotifyEvent, State};
use crate::keep::Key;
use crate::lookup::tmdb::TmdbIdentity;
use crate::pace::PaceKind;
use crate::plan::season::episodes_sentence;
use crate::plan::Plan;
use crate::record::JobRecord;
use crate::refusal::{Refusal, RefusalCode};
use crate::review::{sorted_unique, Note, Noted, ReviewReason};
use crate::review_doc::ReviewWith;
use crate::settings::{Settings, SettingsProblem};

/// The protocol version every envelope carries in `v` (design part 9.1). Def: T7. Use: T26, T28.
pub const PROTOCOL_VERSION: u32 = 1;
/// The longest line the engine reads, newline excluded (design part 9.1). Def: T7. Use: T26.
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
/// The error text for a line over MAX_LINE_BYTES, from parse_request and from the engine's capped reader (design part
/// 9.1). Def: T7. Use: T7, T26.
pub const LINE_TOO_LONG: &str = "the line is longer than 4 MiB";
/// How many finished jobs one `history` reply holds, and how many the snapshot lists after the unfinished ones (design
/// parts 9.2, 9.3). Def: T7. Use: T26.
pub const HISTORY_PAGE: usize = 50;
/// The message of a job the owner cancelled (design part 9.3), also the drivers' message for a run the cancel killed.
/// Def: T7. Use: T13, T14, T22, T23, T26.
pub const CANCELLED: &str = "cancelled by the owner";
/// How the refusal of a MakeMKV run begins while another MakeMKV is there (S55); the name of its process follows. A
/// job's message holds it while the job waits for that process to end, and the engine's and the app's words know the
/// case by it (T35-R32, T35-R33).
pub const MAKEMKV_RUNS: &str = "another MakeMKV process is running";
/// What the message of a MakeMKV run ends in whose `makemkvcon` was killed and is still there (T35-R31): Windows cannot
/// end a process while one of its threads is stuck in a write to a share that is gone or in a call to a drive. The
/// engine's words know the case by it.
pub const MAKEMKV_STAYS: &str = "makemkvcon could not be ended and still runs";
/// What the message of a step ends in that could not empty a folder on staging, though the share answers (T35-R36): the
/// share holds a file in it, as after a rip that was cut off. The engine's words know the case by it.
pub const SHARE_HOLDS_A_FILE: &str = "the share answers, but holds a file in that folder";

/// Whether `message`, of a job in AwaitingTool, says that the job waits for a `makemkvcon` to end, and not for a
/// program that is missing or too old (T35-R32). Def: T35-R32. Use: the engine's words and timed checks, the app's
/// words.
pub fn waits_for_makemkv_to_end(message: Option<&str>) -> bool {
    message.is_some_and(|message| message.contains(MAKEMKV_RUNS) || message.contains(MAKEMKV_STAYS))
}
/// The reply to a request that comes while a forced shutdown waits for its steps (design part 3.8). Def: T26. Use: T26,
/// `lazymkvctl setup stop`, which knows the answer by these words. A new version's Setup asks the engine that is
/// installed, so they must stay as they are.
pub const STOPPING: &str = "the engine is stopping (design part 3.8)";
/// The names `secret_set` takes besides a share's (design part 9.4). Def: T7. Use: T26.
pub const SECRET_NAMES: [&str; 3] = ["tmdb_token", "ha_webhook_url", "webhook_url"];
/// The file in the data folder that says why an engine did not start (a `StartRefused`). Def: the desktop app's
/// engine part, task 1. Use: the desktop app's engine part, task 6.
pub const START_REFUSED_FILE: &str = "start-refused.json";

/// The two secrets that hold a webhook URL, in the order the notifier delivers and the self-test checks them (design
/// part 8.6, S77). Def: T4-6. Use: T4-6, T4-12, T4-13.
pub const WEBHOOK_SECRETS: [&str; 2] = ["ha_webhook_url", "webhook_url"];

/// Whether `name` is a secret `secret_set` takes: one of SECRET_NAMES, or a share's `share:\\<server>\<share>`, with
/// both parts non-empty and no further backslash, because design part 9.4 names a share and not a folder (Ruling
/// T7-f). Def: T7. Use: T26.
pub fn is_secret_name(name: &str) -> bool {
    if SECRET_NAMES.contains(&name) {
        return true;
    }
    name.strip_prefix(r"share:\\")
        .and_then(|rest| rest.split_once('\\'))
        .is_some_and(|(server, share)| !server.is_empty() && !share.is_empty() && !share.contains('\\'))
}

/// The values `check_value` tries, by the names of their settings and secrets: the four folders, then `SECRET_NAMES`. A
/// share's name and password count too, under their secret's name (`is_checked_value`). Def: the desktop app's engine
/// part, task 12. Use: the same.
pub const CHECKED_VALUES: [&str; 7] =
    ["staging_root", "tuning_root", "movies_root", "tv_root", "tmdb_token", "ha_webhook_url", "webhook_url"];

/// Whether `check_value` knows how to try the value called `name`: one of `CHECKED_VALUES`, or a share's secret
/// (`is_secret_name`). Def: the desktop app's engine part, task 12. Use: the same.
pub fn is_checked_value(name: &str) -> bool {
    CHECKED_VALUES.contains(&name) || is_secret_name(name)
}

/// A value that a client sends to be tried or stored: a key, an address, a login or a folder. Its `Debug` prints `…`,
/// and a payload that holds something else in its place is refused without it, so that no log, no error and no panic
/// text gets it by the way. Def: the desktop app's engine part, task 12. Use: the same.
#[derive(Clone, PartialEq, Eq)]
pub struct Tried(String);

impl Tried {
    /// `value`, held back from now on.
    pub fn new(value: impl Into<String>) -> Tried {
        Tried(value.into())
    }

    /// The value itself, for the one place that tries or stores it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Tried {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("…")
    }
}

impl<'de> serde::Deserialize<'de> for Tried {
    /// serde's own error would print a number or a yes that stands where the text belongs.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Tried, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(value) => Ok(Tried(value)),
            _ => Err(serde::de::Error::custom("the value is not a text")),
        }
    }
}

/// The text `secret_set` refuses a share credential's value with when it is not two lines (design parts 6.1, 9.4;
/// Ruling W12). It never holds the value. Def: T3-13. Use: T3-13.
pub const SHARE_VALUE_SHAPE: &str = "the value must be a user name and a password on two lines";

/// A share credential's value as (user name, password) (design parts 6.1, 9.4; Ruling W12): the text before the first
/// `\n`, with one `\r` before that `\n` dropped (a Windows console's line end, Review Focus 4), and the text after it.
/// Err(SHARE_VALUE_SHAPE) when there is no `\n`, a second `\n`, or an empty half. Pure (RP19). Def: T3-13.
/// Use: T3-13, T3-14.
pub fn share_credential(value: &str) -> Result<(&str, &str), String> {
    let refused = || SHARE_VALUE_SHAPE.to_string();
    let (user, password) = value.split_once('\n').ok_or_else(refused)?;
    let user = user.strip_suffix('\r').unwrap_or(user);
    if user.is_empty() || password.is_empty() || password.contains('\n') {
        return Err(refused());
    }
    Ok((user, password))
}

/// One line of the pipe (design part 9.1): the protocol version, the message type, the request's id (None for a push
/// that answers no request) and the payload. A missing `id` or `payload` reads as None or `null`; unknown keys are
/// ignored. Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Envelope {
    /// The protocol version.
    pub v: u32,
    /// The message type, in snake case (`type` on the wire).
    #[serde(rename = "type")]
    pub kind: String,
    /// The id of the request this line answers, or None.
    #[serde(default)]
    pub id: Option<u64>,
    /// The message's payload.
    #[serde(default)]
    pub payload: Value,
}

/// A request a client sends (design part 9.3). `type` is the variant in snake case. `SettingsSet`'s `changes` is the
/// whole payload object, with no `changes` key on the wire. Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// `settings_set`: change settings keys; the engine validates them and refuses all of them on a problem.
    SettingsSet {
        /// The changed keys.
        changes: Map<String, Value>,
    },
    /// `secret_set`: store a secret (a name accepted by `is_secret_name`).
    SecretSet {
        /// The secret's name.
        name: String,
        /// The secret's value.
        value: Tried,
    },
    /// `secret_unset`: remove a stored secret (a name accepted by `is_secret_name`). It carries no value.
    SecretUnset {
        /// The secret's name.
        name: String,
    },
    /// `secret_stored`: a helper program with ordinary rights stored the secret, so the engine reads it and lists it
    /// (the desktop app's design, part 9.9). It carries no value. Def: the desktop app's engine part, task 12.
    SecretStored {
        /// The secret's name.
        name: String,
    },
    /// `check_value`: try a folder, a key, an address or a share's login before it is saved. Def: the desktop app's
    /// engine part, task 12.
    CheckValue {
        /// The value's name (a name accepted by `is_checked_value`).
        name: String,
        /// The value.
        value: Tried,
    },
    /// `make_folder`: make one folder, if the folder above it is there. Def: the desktop app's engine part, task 12.
    MakeFolder {
        /// The folder's full name.
        path: String,
    },
    /// `retry`: run a failed or waiting job again.
    Retry {
        /// The job's ID.
        job: String,
    },
    /// `cancel`: cancel a job.
    Cancel {
        /// The job's ID.
        job: String,
    },
    /// `discard`: discard a job. With `remember`, the identity is stored for the job's disc with no title, so that
    /// the disc is planned as that show or film when it is put in again (phase 4 design, parts 8.4 and 12; Z4-9,
    /// Z4-35, T43-R18). Changed: phase 4 pull request 3, Task 8.
    Discard {
        /// The job's ID.
        job: String,
        /// The identity to remember for the job's disc, from the optional payload key `remember`; None for a
        /// discard as before.
        remember: Option<TmdbIdentity>,
        /// The stamp of the sheet that the discard was chosen on, from the optional payload key `stamp`; None for a
        /// discard without a sheet. Def: the review page's answers, task 2.
        stamp: Option<String>,
    },
    /// `rip_again`: arm Rip again on a job.
    RipAgain {
        /// The job's ID.
        job: String,
    },
    /// `run_selftest`: run the self-test again, or only some of its rows (EP-R19). Changed: the desktop app's engine
    /// part, task 11.
    RunSelftest {
        /// The rows to check, each a name of `CHECK_ROWS`, which the engine looks at; empty for all.
        names: Vec<String>,
    },
    /// `history`: one page of finished jobs, newest first.
    History {
        /// The ID of the oldest job of the page before, or None for the first page.
        before: Option<String>,
    },
    /// `shutdown`: stop the engine.
    Shutdown {
        /// Whether to stop with a job still running.
        force: bool,
        /// Whether to stop once the running steps have ended, from the optional payload key `wait`; false without it.
        /// `force` counts before it. Def and use: the installer's watcher, task 4.
        wait: bool,
        /// Why the engine is stopped, from the optional payload key `reason`; `stop` without it. Def: the desktop
        /// app's engine part, task 1. Use: the desktop app's engine part, task 3.
        reason: StopReason,
    },
    /// `command`: run an ordinary `lazymkvctl` command in the engine.
    Command {
        /// The command's words.
        words: Vec<String>,
    },
    /// `review_action`: the owner's answer to a held job, or the `refinalise` of a filed job.
    ReviewAction {
        /// The job's ID.
        job: String,
        /// The action's name.
        action: String,
        /// The owner's overrides, or None.
        overrides: Option<Value>,
        /// The owner's answers to the review sheet's labels (phase 3 design, part 11), or None.
        labels: Option<Value>,
        /// Every ID of the review sheet that the user gave a word for, with the word, also when it changes nothing
        /// (the what-to-keep design, plan 3, KP3-R9). Empty without the key, as in an older `lazymkvctl`'s request.
        named: BTreeMap<String, String>,
        /// The stamp of the sheet that was answered, from the optional payload key `stamp`. The answer to a sheet that
        /// is no longer the job's is refused (RF-R3); one without the key, as in an older `lazymkvctl`'s request, is
        /// not. Def: the review page's answers, task 2.
        stamp: Option<String>,
    },
    /// `review`: asks for a job's review document (phase 3 design, part 11). Def: P3-T6. Use: P3-T8, P3-T9, P3-T10,
    /// P3-T14.
    Review {
        /// The job's ID.
        job: String,
        /// Whether the document lists every item, not only those awaiting an answer (phase 3 design, part 11).
        all: bool,
        /// The identity, the season and the disc's first episode to build the sheet for, from the optional payload
        /// keys `identity`, `season` (phase 4 design, part 8.2, Z4-31) and `first` (PU-15); each absent stands as the
        /// job has it. Def: phase 4 pull request 3, Task 7.
        with: ReviewWith,
    },
    /// `discard_preview`: asks how much data a discard would delete (phase 3 design, part 11). Def: P3-T6. Use:
    /// P3-T8, P3-T9, P3-T10, P3-T14.
    DiscardPreview {
        /// The job's ID.
        job: String,
    },
    /// `identity_search`: asks TMDb for a name and saves nothing (ruling T34-R13). Def: phase 3 pull request 4,
    /// Task 10.
    IdentitySearch {
        /// The job's ID.
        job: String,
        /// The name to search for; the engine refuses one that is empty or blank.
        query: String,
    },
    /// `sessions`: the stored season sessions, as rows (phase 4 design, part 12; T42-R12).
    Sessions,
    /// `score`: how many discs were filed without a question, after one and after a failure, and why lazymkv asked
    /// (PU-7, design 16.1; LF-R21).
    Score,
    /// `session_action`: close or forget one stored season session (phase 4 design, part 12; T42-R13).
    SessionAction {
        /// The session's ID: its file name without `.json`.
        id: String,
        /// `close` or `forget`; the engine refuses any other word.
        action: String,
    },
    /// `folders`: the library folders that the next disc of a film or show goes into, as rows (LF-R14).
    Folders,
    /// `folder_action`: forget one remembered library folder (LF-R14).
    FolderAction {
        /// The entry's ID, `movie-<TMDb ID>` or `tv-<TMDb ID>`.
        id: String,
        /// `forget`; the engine refuses any other word.
        action: String,
    },
    /// `ui_quit`: the UI closed its window.
    UiQuit,
    /// `hello`: a client says what it is, and its version. Def: the desktop app's engine part, task 1. Use: the
    /// desktop app's engine part, task 5.
    Hello {
        /// The kind of client.
        client: ClientKind,
        /// The client's version.
        version: String,
    },
    /// `test_message`: sends one test message to each webhook that is set and switched on, and answers what each
    /// channel did (PU-3, design 16.1).
    TestMessage,
}

/// Why a `shutdown` stops the engine, so that the app knows a stop on purpose from a crash. Def: the desktop app's
/// engine part, task 1. Use: the desktop app's engine part, task 3.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StopReason {
    /// The engine is to stay stopped.
    #[default]
    Stop,
    /// The engine starts again.
    Restart,
    /// The engine is replaced by another version.
    Update,
}

/// What a client of `hello` is. A word this engine does not know is `Other`. Def: the desktop app's engine part,
/// task 1. Use: the desktop app's engine part, task 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClientKind {
    /// The desktop app.
    App,
    /// Any other client.
    #[serde(other)]
    Other,
}

/// The payload of `retry`, `cancel`, `discard_preview` and `rip_again`.
#[derive(serde::Deserialize)]
struct JobPayload {
    job: String,
}

/// The payload of `discard`: `remember` (phase 4 design, part 12) and `stamp` (RF-R3) are optional.
#[derive(serde::Deserialize)]
struct DiscardPayload {
    job: String,
    #[serde(default)]
    remember: Option<TmdbIdentity>,
    #[serde(default)]
    stamp: Option<String>,
}

/// The payload of `session_action` and `folder_action`.
#[derive(serde::Deserialize)]
struct EntryActionPayload {
    id: String,
    action: String,
}

/// The payload of `secret_set` and `check_value`.
#[derive(serde::Deserialize)]
struct NamedValuePayload {
    name: String,
    value: Tried,
}

/// The payload of `secret_unset` and `secret_stored`.
#[derive(serde::Deserialize)]
struct SecretNamePayload {
    name: String,
}

/// The payload of `make_folder`.
#[derive(serde::Deserialize)]
struct FolderPayload {
    path: String,
}

/// The payload of `history`.
#[derive(serde::Deserialize)]
struct HistoryPayload {
    #[serde(default)]
    before: Option<String>,
}

/// The payload of `run_selftest` when there is one: `names` is required, so that a misspelt key does not run it all.
#[derive(serde::Deserialize)]
struct RowsPayload {
    names: Vec<String>,
}

/// The payload of `shutdown`: `force` is required (Ruling T7-i), `wait` and `reason` are optional.
#[derive(serde::Deserialize)]
struct ShutdownPayload {
    force: bool,
    #[serde(default)]
    wait: bool,
    #[serde(default)]
    reason: StopReason,
}

/// The payload of `hello`: both keys are required.
#[derive(serde::Deserialize)]
struct HelloPayload {
    client: ClientKind,
    version: String,
}

/// The payload of `command`.
#[derive(serde::Deserialize)]
struct CommandPayload {
    words: Vec<String>,
}

/// The payload of `review_action`: `overrides`, `labels`, `named` and `stamp` are optional.
#[derive(serde::Deserialize)]
struct ReviewPayload {
    job: String,
    action: String,
    #[serde(default)]
    overrides: Option<Value>,
    #[serde(default)]
    labels: Option<Value>,
    #[serde(default)]
    named: Option<BTreeMap<String, String>>,
    #[serde(default)]
    stamp: Option<String>,
}

/// The payload of `review`: `all` is optional and reads as false (phase 3 design, part 11); `identity` and `season`
/// are optional (phase 4 design, part 8.2), and so is `first`, a number from 1 (PU-15).
#[derive(serde::Deserialize)]
struct ReviewDocPayload {
    job: String,
    #[serde(default)]
    all: bool,
    #[serde(flatten)]
    with: ReviewWith,
}

/// The payload of `identity_search`: both keys are required.
#[derive(serde::Deserialize)]
struct IdentitySearchPayload {
    job: String,
    query: String,
}

/// Decodes `payload` as the request type `kind`'s payload `T`; Err is the refusal text.
fn decode<T: serde::de::DeserializeOwned>(kind: &str, payload: Value) -> Result<T, String> {
    serde_json::from_value(payload).map_err(|e| format!("the {kind} payload does not fit: {e}"))
}

/// Reads one request line (design parts 9.1, 9.3). Err is the error reply's line (without its newline), carrying the
/// request's id when the line has a readable one. The checks run in this order: the length, JSON and an object, the
/// id, the version, the type, then the payload. A `null` or absent payload reads as `{}` (Ruling T7-e), except for
/// `settings_set`, whose payload is the object of changed keys, and for `run_selftest`, where it means every row.
/// Unknown keys are ignored. Def: T7. Use: T26.
pub fn parse_request(line: &str) -> Result<(Option<u64>, Request), String> {
    if line.len() > MAX_LINE_BYTES {
        return Err(error_line(None, LINE_TOO_LONG));
    }
    let value: Value = serde_json::from_str(line)
        .map_err(|e| error_line(None, &format!("the line is not a JSON message: {e}")))?;
    let Value::Object(mut message) = value else {
        return Err(error_line(None, "the line is not a JSON message: it is not an object"));
    };
    let id = message.get("id").and_then(Value::as_u64);
    let refuse = |text: &str| error_line(id, text);
    let Some(v) = message.get("v").and_then(Value::as_u64) else {
        return Err(refuse("the message has no protocol version"));
    };
    if v != u64::from(PROTOCOL_VERSION) {
        return Err(refuse(&format!(
            "protocol version {v} is not supported; this engine speaks version {PROTOCOL_VERSION}"
        )));
    }
    let Some(kind) = message.get("type").and_then(Value::as_str).map(str::to_string) else {
        return Err(refuse("the message has no type"));
    };
    let payload = message.remove("payload").unwrap_or(Value::Null);
    let request = match kind.as_str() {
        "run_selftest" if payload.is_null() => Request::RunSelftest { names: Vec::new() },
        "ui_quit" => Request::UiQuit,
        "sessions" => Request::Sessions,
        "score" => Request::Score,
        "folders" => Request::Folders,
        "test_message" => Request::TestMessage,
        "settings_set" | "secret_set" | "secret_unset" | "secret_stored" | "check_value" | "make_folder" | "retry"
        | "cancel" | "discard" | "rip_again" | "history" | "run_selftest" | "shutdown" | "command" | "review_action"
        | "review" | "discard_preview" | "identity_search" | "session_action" | "folder_action" | "hello" => {
            let payload = match payload {
                Value::Null if kind != "settings_set" => Value::Object(Map::new()),
                other => other,
            };
            if !payload.is_object() {
                return Err(refuse(&format!("the {kind} payload is not an object")));
            }
            decode_request(&kind, payload).map_err(|text| refuse(&text))?
        }
        _ => return Err(refuse(&format!("unknown message type \"{kind}\""))),
    };
    Ok((id, request))
}

/// The request of a payload-carrying type `kind`, from its object `payload`; Err is the refusal text.
fn decode_request(kind: &str, payload: Value) -> Result<Request, String> {
    Ok(match kind {
        "settings_set" => match payload {
            Value::Object(changes) => Request::SettingsSet { changes },
            _ => return Err(format!("the {kind} payload is not an object")),
        },
        "secret_set" => {
            let NamedValuePayload { name, value } = decode(kind, payload)?;
            Request::SecretSet { name, value }
        }
        "secret_unset" => Request::SecretUnset { name: decode::<SecretNamePayload>(kind, payload)?.name },
        "secret_stored" => Request::SecretStored { name: decode::<SecretNamePayload>(kind, payload)?.name },
        "check_value" => {
            let NamedValuePayload { name, value } = decode(kind, payload)?;
            Request::CheckValue { name, value }
        }
        "make_folder" => Request::MakeFolder { path: decode::<FolderPayload>(kind, payload)?.path },
        "retry" => Request::Retry { job: decode::<JobPayload>(kind, payload)?.job },
        "cancel" => Request::Cancel { job: decode::<JobPayload>(kind, payload)?.job },
        "discard" => {
            let DiscardPayload { job, remember, stamp } = decode(kind, payload)?;
            Request::Discard { job, remember, stamp }
        }
        "rip_again" => Request::RipAgain { job: decode::<JobPayload>(kind, payload)?.job },
        "run_selftest" => Request::RunSelftest { names: decode::<RowsPayload>(kind, payload)?.names },
        "history" => Request::History { before: decode::<HistoryPayload>(kind, payload)?.before },
        "shutdown" => {
            let ShutdownPayload { force, wait, reason } = decode(kind, payload)?;
            Request::Shutdown { force, wait, reason }
        }
        "hello" => {
            let HelloPayload { client, version } = decode(kind, payload)?;
            Request::Hello { client, version }
        }
        "command" => Request::Command { words: decode::<CommandPayload>(kind, payload)?.words },
        "review_action" => {
            let ReviewPayload { job, action, overrides, labels, named, stamp } = decode(kind, payload)?;
            Request::ReviewAction { job, action, overrides, labels, named: named.unwrap_or_default(), stamp }
        }
        "review" => {
            let ReviewDocPayload { job, all, with } = decode(kind, payload)?;
            if with.first == Some(0) {
                return Err("a first episode is a number from 1".to_string());
            }
            Request::Review { job, all, with }
        }
        "discard_preview" => Request::DiscardPreview { job: decode::<JobPayload>(kind, payload)?.job },
        "identity_search" => {
            let IdentitySearchPayload { job, query } = decode(kind, payload)?;
            Request::IdentitySearch { job, query }
        }
        "session_action" => {
            let EntryActionPayload { id, action } = decode(kind, payload)?;
            Request::SessionAction { id, action }
        }
        "folder_action" => {
            let EntryActionPayload { id, action } = decode(kind, payload)?;
            Request::FolderAction { id, action }
        }
        _ => return Err(format!("unknown message type \"{kind}\"")),
    })
}

/// The line of an envelope (without its newline, Ruling T7-h). Its keys are in the order v, type, id, payload.
fn envelope_line(kind: &str, id: Option<u64>, payload: Value) -> String {
    let envelope = json!({"v": PROTOCOL_VERSION, "type": kind, "id": id, "payload": payload});
    serde_json::to_string(&envelope).expect("an envelope of JSON values serialises")
}

/// The `ok` reply to request `id`: `{"result": result}` (design part 9.3), without its newline (Ruling T7-h).
/// Def: T7. Use: T26.
pub fn reply_ok(id: Option<u64>, result: Value) -> String {
    envelope_line("ok", id, json!({"result": result}))
}

/// The `error` reply to request `id` (design part 9.3), without its newline (Ruling T7-h). `problems` is always
/// present, an empty list unless a `settings_set` was refused (Ruling T7-b). `code` and `about` are left out when the
/// refusal has none, so that its line is the one from before them (RF-R6). Def: T7. Use: T26.
pub fn reply_error(id: Option<u64>, refusal: &Refusal, problems: &[SettingsProblem]) -> String {
    let mut payload = json!({"message": refusal.message, "problems": problems});
    if let Some(code) = refusal.code {
        payload["code"] = json!(code);
    }
    if let Some(about) = &refusal.about {
        payload["about"] = json!(about);
    }
    envelope_line("error", id, payload)
}

/// `reply_error` for a sentence that has no code, no place and no settings beside it. Def: the review page's answers,
/// task 1. Use: `parse_request`, the engine.
pub fn error_line(id: Option<u64>, message: &str) -> String {
    reply_error(id, &Refusal::from(message.to_string()), &[])
}

/// Which stream a `command_output` line came from (design part 9.3). Def: T7. Use: T26, T28.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputStream {
    /// The command's standard output.
    Stdout,
    /// The command's standard error.
    Stderr,
}

/// A message the engine sends without being asked (design part 9.3). Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)] // built, written and dropped at once; the sheet fixes the unboxed variants
pub enum Push {
    /// `snapshot`: everything a client shows, sent when it connects.
    Snapshot(Snapshot),
    /// `job_update`: a job changed.
    JobUpdate(JobUpdate),
    /// `progress`: a running step's progress.
    Progress(Progress),
    /// `selftest_result`: the self-test finished.
    SelftestResult(SelfTest),
    /// `command_output`: one line of a `command` request's output, tagged with that request's id.
    CommandOutput {
        /// The stream the line came from.
        stream: OutputStream,
        /// The line, without its newline.
        line: String,
    },
    /// `overview`: the snapshot without its jobs, sent when any of it changed. Def: the desktop app's engine part,
    /// task 1. Use: the desktop app's engine part, task 2.
    Overview(Overview),
    /// `notice`: a notification, the object the webhooks get. Def: the desktop app's engine part, task 1. Use: the
    /// desktop app's engine part, task 3.
    Notice(Notification),
    /// `stopping`: the engine stops on purpose. Def: the desktop app's engine part, task 1. Use: the desktop app's
    /// engine part, task 3.
    Stopping(Stopping),
}

/// The line of `push`, without its newline (Ruling T7-h). `id` is the request's id for `CommandOutput` and is ignored
/// for every other push, which carries `null` (design part 9.3). Def: T7. Use: T26.
pub fn push_line(push: &Push, id: Option<u64>) -> String {
    fn payload<T: serde::Serialize>(value: &T) -> Value {
        serde_json::to_value(value).expect("a push payload serialises")
    }
    match push {
        Push::Snapshot(snapshot) => envelope_line("snapshot", None, payload(snapshot)),
        Push::JobUpdate(update) => envelope_line("job_update", None, payload(update)),
        Push::Progress(progress) => envelope_line("progress", None, payload(progress)),
        Push::SelftestResult(selftest) => envelope_line("selftest_result", None, payload(selftest)),
        Push::CommandOutput { stream, line } => {
            envelope_line("command_output", id, json!({"stream": stream, "line": line}))
        }
        Push::Overview(overview) => envelope_line("overview", None, payload(overview)),
        Push::Notice(notification) => envelope_line("notice", None, payload(notification)),
        Push::Stopping(stopping) => envelope_line("stopping", None, payload(stopping)),
    }
}

/// A line the engine sent, as a client reads it (design part 9.3). Def: T7. Use: T28.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// An `ok` reply to request `id`.
    Ok {
        /// The request's id.
        id: Option<u64>,
        /// The reply's `result`, `null` when it has none.
        result: Value,
    },
    /// An `error` reply to request `id`.
    Error {
        /// The request's id.
        id: Option<u64>,
        /// The error text.
        message: String,
        /// The refused settings, empty unless a `settings_set` was refused.
        problems: Vec<SettingsProblem>,
        /// What is wrong, when the engine says it (RF-R6). `Other` for one that this client does not know.
        code: Option<RefusalCode>,
        /// The answer's ID or the title's key that the refusal speaks of, when it speaks of one.
        about: Option<String>,
    },
    /// Any other type: a push, left as its envelope.
    Push(Envelope),
}

/// Reads one line of the engine as a `Reply` (design part 9.3). Err is a plain sentence: the line is not an
/// envelope, the engine speaks another protocol version, or an `error` reply is malformed. Def: T7. Use: T28.
pub fn read_reply(line: &str) -> Result<Reply, String> {
    let mut envelope: Envelope =
        serde_json::from_str(line).map_err(|e| format!("the engine's line is not a message: {e}"))?;
    if envelope.v != PROTOCOL_VERSION {
        return Err(format!(
            "the engine speaks protocol version {}; this client speaks version {PROTOCOL_VERSION}",
            envelope.v
        ));
    }
    match envelope.kind.as_str() {
        "ok" => {
            let result = envelope.payload.get_mut("result").map(Value::take).unwrap_or(Value::Null);
            Ok(Reply::Ok { id: envelope.id, result })
        }
        "error" => {
            let Some(message) = envelope.payload.get("message").and_then(Value::as_str) else {
                return Err("the engine's error reply has no message".to_string());
            };
            let problems = match envelope.payload.get("problems") {
                None | Some(Value::Null) => Vec::new(),
                Some(list) => serde_json::from_value(list.clone())
                    .map_err(|e| format!("the engine's error reply has a problems list that does not fit: {e}"))?,
            };
            // Neither keeps the sentence from the reader: a code that does not read is one it does not know.
            let code = envelope
                .payload
                .get("code")
                .filter(|code| !code.is_null())
                .map(|code| serde_json::from_value(code.clone()).unwrap_or(RefusalCode::Other));
            let about = envelope.payload.get("about").and_then(Value::as_str).map(str::to_string);
            Ok(Reply::Error { id: envelope.id, message: message.to_string(), problems, code, about })
        }
        _ => Ok(Reply::Push(envelope)),
    }
}

/// A job as the job list shows it (design part 9.3). `state` nests as `State` serialises, a `{"state": ...}` object.
/// Every `Option` serialises as `null` and is never omitted (Ruling T7-a), except `episodes` (T42-R18),
/// `expected_disc_out_unix`, `expected_in_library_unix`, `expected`, `plain` and `disc`. `answered` is left out when
/// false.
/// Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct JobSummary {
    /// The job's ID.
    pub id: String,
    /// The job's state.
    pub state: State,
    /// The plan's identity title, None without a plan (Ruling T7-d).
    pub title: Option<String>,
    /// The show and the episodes of a TV plan (T42-R18, sentence 3), e.g. `Stand-in Show (2011), season 1, episodes 1
    /// to 4`. Written only for a TV plan that names an episode, so a film's summary is what it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episodes: Option<String>,
    /// The disc's fingerprint.
    pub fingerprint: String,
    /// The drive's ID the job runs on. While its disc waits in line (`DiscPlace::InLine`) it is the drive which that
    /// is in, and on which the job goes on.
    pub drive: String,
    /// When the job was created, in Unix seconds.
    pub created_unix: u64,
    /// When the record was last written, in Unix seconds.
    pub updated_unix: u64,
    /// The review reasons of the plan and the titles, sorted and unique (Ruling T7-c).
    pub review_reasons: Vec<ReviewReason>,
    /// The record's notes, then the plan's on its titles (`notes_on_titles`).
    pub notes: Vec<Noted>,
    /// The failure class, Some only for a `Failed` job (Ruling T7-c).
    pub class: Option<FailureClass>,
    /// The state's message, Some only for a `Failed` job (Ruling T7-c).
    pub message: Option<String>,
    /// Whether the drive of the job's running step is struggling (T35-R12). It is kept in the owner thread's memory,
    /// never in the record, so `job_summary` gives false. Always written. Def: T35-4. Use: T35-9.
    pub struggling: bool,
    /// When the job was filed, in Unix seconds, or None. Def: the desktop app's engine part, task 1. Use: the
    /// desktop app.
    pub filed_unix: Option<u64>,
    /// What a job that waits, is held or failed needs, in the words of its notification; None in every other state. It
    /// is made from the record as it is now, so in three cases it can differ from the notification that was sent (S84 in
    /// `docs/phase2/engine.md`). The words are the engine's, so `job_summary` gives None. Always written. Def: the
    /// desktop app's engine part, task 14. Use: the desktop app.
    pub sentence: Option<String>,
    /// When the disc is expected to be out, in Unix seconds. Absent when that cannot be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_disc_out_unix: Option<u64>,
    /// When the film is expected to be in the library, in Unix seconds. Absent when that cannot be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_in_library_unix: Option<u64>,
    /// The expected times as one sentence in the engine's local time, or why there are none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// `sentence` in its parts. Absent where that is None, and from an engine that is older than the parts. Def and
    /// use: the desktop app's status page, task 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain: Option<Plain>,
    /// Where the job's disc is. Absent while it is in no drive, and from an engine that does not say. The record does
    /// not hold it, so `job_summary` gives None. It can change without anything else of the job: a `job_update` says so
    /// then too. Def and use: the desktop app's status page, task 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc: Option<DiscPlace>,
    /// Whether an answer to the job's sheet was taken and waits for its turn: the job is still held or filed and goes
    /// on by itself (RF-R5). Also true of a job that nobody answered, once the folder that a user named for another
    /// disc of its film or show set it free (RF-E8). It is kept in the owner thread's memory, never in the record, so
    /// `job_summary` gives false. Left out when false. Def: the review page's answers, task 2. Use: the desktop app.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answered: bool,
}

/// Where the disc of a job is, while it is in a drive. Def and use: the desktop app's status page, task 10.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscPlace {
    /// The engine has it for the job, which can go on with it.
    In,
    /// It was put in again and waits for its turn: behind the disc in work or a check of MakeMKV, or because the engine
    /// is about to stop. The job goes on by itself when its turn comes.
    InLine,
}

/// What the plan's notes say of titles: each title it left out (`title_left_out`), each label that names a cut
/// TheDiscDB does not list (`unlisted_label_cut`; the what-to-keep design, plan 3, Task 7), and the titles that are no
/// extras since they are a loop (`extra_left_out`; plan 6, Task 3). Where a review or a remembered file assigned the
/// titles, the plan's own choice is not said. Use: `job_summary`, `review_doc::build`.
pub(crate) fn notes_on_titles(plan: &Plan) -> Vec<Noted> {
    let assigned = plan.titles.iter().any(|title| title.remembered);
    let said = |noted: &&Noted| match noted.note {
        Note::TitleLeftOut => !assigned,
        Note::UnlistedLabelCut | Note::ExtraLeftOut => true,
        _ => false,
    };
    plan.notes.iter().filter(said).cloned().collect()
}

/// The summary of `record` (design part 9.3). `review_reasons` is `sorted_unique` over the plan's `reviews`, each
/// title's `rip_reviews` and each title's `decision.reviews`, but not an extra's, which never holds a job; `class` and
/// `message` are Some only when the state is `Failed` (Ruling T7-c); `title` is the plan's identity title (Ruling
/// T7-d). `struggling` is false: the record does not hold the mark (T35-R12). `sentence` is None: its words are the
/// engine's, and so are those of `plain`. So are the three expected keys, which take the measured speeds and a clock,
/// and `disc`, since only the engine knows what its drives hold.
/// `notes` are the record's, then `notes_on_titles`. Def: T7. Use: T26. Changed: T35-4; the what-to-keep design's
/// plan 3, Task 7.
pub fn job_summary(record: &JobRecord) -> JobSummary {
    let mut reasons: Vec<ReviewReason> = record.plan.iter().flat_map(|plan| plan.reviews.iter().copied()).collect();
    let is_extra = |key: &str| record.plan.as_ref().is_some_and(|plan| plan.is_extra(key));
    for title in record.titles.iter().filter(|title| !is_extra(&title.key)) {
        reasons.extend(title.rip_reviews.iter().copied());
        reasons.extend(title.decision.iter().flat_map(|decision| decision.reviews.iter().copied()));
    }
    let (class, message) = match &record.state {
        State::Failed { class, .. } => (Some(*class), record.message.clone()),
        _ => (None, None),
    };
    JobSummary {
        id: record.id.clone(),
        state: record.state.clone(),
        title: record.plan.as_ref().and_then(|plan| plan.identity.title.clone()),
        episodes: record.plan.as_ref().and_then(episodes_sentence),
        fingerprint: record.fingerprint.clone(),
        drive: record.drive.clone(),
        created_unix: record.created_unix,
        updated_unix: record.updated_unix,
        review_reasons: sorted_unique(reasons),
        notes: record.notes.iter().cloned().chain(record.plan.iter().flat_map(notes_on_titles)).collect(),
        class,
        message,
        struggling: false,
        filed_unix: record.filed_unix,
        sentence: None,
        expected_disc_out_unix: None,
        expected_in_library_unix: None,
        expected: None,
        plain: None,
        disc: None,
        answered: false,
    }
}

/// The `job_update` push (design part 9.3): the job's summary flattened beside its plan and the collisions found at
/// filing, None when it has none. Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct JobUpdate {
    /// The job's summary, whose keys sit at the top level.
    #[serde(flatten)]
    pub summary: JobSummary,
    /// The plan, once planned.
    pub plan: Option<Plan>,
    /// The collisions found at filing, if any were looked for.
    pub collisions: Option<Vec<String>>,
}

/// The `snapshot` push (design part 9.3): everything a client shows when it connects. What changes later in all but its
/// jobs, `keep_open` and `discs_waiting` too, goes to every client as `overview`. Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    /// The jobs, as summaries.
    pub jobs: Vec<JobSummary>,
    /// Everything else, whose keys sit at the top level.
    #[serde(flatten)]
    pub overview: Overview,
}

/// The snapshot without its jobs, and the `overview` push. Unknown keys are ignored, so that a client reads what a
/// newer engine adds here. Def: the desktop app's engine part, task 1. Use: the desktop app's engine part, task 2.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Overview {
    /// The settings in force.
    pub settings: Settings,
    /// The problems `Settings::validate` finds in them, then the engine's own when `staging_root` is unset (design
    /// part 9.4: the engine starts no job until it is set).
    pub problems: Vec<SettingsProblem>,
    /// Which secrets are set, by name; a value is never sent.
    pub secrets: BTreeMap<String, SecretState>,
    /// The last self-test.
    pub selftest: SelfTest,
    /// The questions on what to keep that are open (`Keep::open`; the what-to-keep design, part 8).
    #[serde(default)]
    pub keep_open: Vec<Key>,
    /// What an update changed about what is kept (`keep::News::text`), for as long as it holds; not written otherwise.
    /// Def: what-to-keep plan 6, Task 8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_news: Option<String>,
    /// The discs that wait in a drive without a job, by drive (the what-to-keep design, part 8).
    #[serde(default)]
    pub discs_waiting: Vec<DiscWaiting>,
    /// The engine itself; empty from an engine that does not say.
    #[serde(default)]
    pub engine: EngineInfo,
    /// The optical drives; empty from an engine that does not say.
    #[serde(default)]
    pub drives: Vec<DriveSummary>,
    /// The newest version of lazymkv, when it is newer than the engine. None when there is none or none is known, while
    /// `version_check` is off, and from an engine that does not say. Def: the notice about new versions, task 3.
    #[serde(default)]
    pub new_version: Option<String>,
}

/// The engine that answers. Def: the desktop app's engine part, task 1. Use: the desktop app's engine part, task 2.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EngineInfo {
    /// The engine's version.
    pub version: String,
    /// When the engine started, in Unix seconds.
    pub started_unix: u64,
}

/// `engine.version` of a `snapshot` or `overview` payload, read before anything else of it: the rest of a newer
/// engine's payload may not fit this program's types. None from an engine that does not say. Def: the desktop app's
/// engine part, task 1. Use: the desktop app.
pub fn engine_version(payload: &Value) -> Option<&str> {
    payload.get("engine")?.get("version")?.as_str()
}

/// What an optical drive holds. Def: the desktop app's engine part, task 1. Use: the desktop app's engine part,
/// task 2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriveState {
    /// No disc.
    #[default]
    Empty,
    /// A disc that is being read, with no job yet.
    Reading,
    /// A disc.
    Disc,
}

/// One optical drive. Def: the desktop app's engine part, task 1. Use: the desktop app's engine part, task 2.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DriveSummary {
    /// The drive's ID, as a job's `drive`.
    pub drive: String,
    /// The drive's name, or None.
    pub name: Option<String>,
    /// What the drive holds.
    pub state: DriveState,
    /// The disc's label, or None.
    pub label: Option<String>,
    /// Its disc waits for its turn (`DiscPlace::InLine`), with a job or without one. Absent when it does not, and from
    /// an engine that does not say. Def and use: the desktop app's status page, task 10.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_line: bool,
}

/// A disc that is in a drive and starts no job (the what-to-keep design, part 8).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DiscWaiting {
    /// The drive the disc is in.
    pub drive: String,
    /// The disc's volume label, None when it has none.
    pub label: Option<String>,
    /// Why it waits, a sentence for the user.
    pub reason: String,
}

/// The `stopping` push. Def: the desktop app's engine part, task 1. Use: the desktop app's engine part, task 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stopping {
    /// Why the engine stops. A word this program does not know reads as `Stop` (EP-E14).
    #[serde(deserialize_with = "reason_or_stop")]
    pub reason: StopReason,
}

/// Reads the reason of `Stopping`. The engine can be newer than the program that hears it, and a stop on purpose must
/// not look like a crash. A `shutdown` with an unknown reason is still refused. Def: the desktop app's engine part, the
/// final fixes. Use: `Stopping`.
fn reason_or_stop<'de, D: serde::Deserializer<'de>>(reader: D) -> Result<StopReason, D::Error> {
    let word = <String as serde::Deserialize>::deserialize(reader)?;
    Ok(serde_json::from_value(Value::String(word)).unwrap_or_default())
}

/// Why an engine did not start, as `START_REFUSED_FILE` holds it. Def: the desktop app's engine part, task 1. Use:
/// the desktop app's engine part, task 6.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartRefused {
    /// When the start was refused, in Unix seconds.
    pub time: u64,
    /// The version of the engine that did not start.
    pub version: String,
    /// The refusal's text.
    pub message: String,
}

impl StartRefused {
    /// `bytes` as `START_REFUSED_FILE` holds them, or None when they are not that. The two texts come from a file, so
    /// each control character becomes a space, and they are safe to show on one line. Def: the desktop app's engine
    /// part, task 6. Use: the same, `platform::read_start_refused`.
    pub fn read(bytes: &[u8]) -> Option<StartRefused> {
        let one_line = |text: String| text.replace(char::is_control, " ");
        let StartRefused { time, version, message } = serde_json::from_slice(bytes).ok()?;
        Some(StartRefused { time, version: one_line(version), message: one_line(message) })
    }
}

/// Whether a secret is set, and for a webhook URL its host, never the secret itself (design parts 9.3, 9.4).
/// Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SecretState {
    /// Whether a value is stored.
    pub set: bool,
    /// The host of a stored URL, or None.
    pub host: Option<String>,
}

/// The `progress` push (design part 9.3). `step` is the name of the running `Action`, as its serde tag spells it
/// (Ruling S7). Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Progress {
    /// The job's ID.
    pub job: String,
    /// The running step.
    pub step: String,
    /// The title key the step concerns, or None.
    pub title: Option<String>,
    /// How far the step is, from 0.0 to 1.0.
    pub fraction: f64,
    /// How far the whole disc is, from 0.0 to 1.0, when it can be told (`progress::overall`); absent when not. Def:
    /// the desktop app's engine part, task 1. Use: the desktop app's engine part, task 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overall: Option<f64>,
    /// The piece of the step that runs, in a step that has several; `fraction` is then that piece's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<PaceKind>,
    /// The step's time limit in seconds, in a step that reports no fraction of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_s: Option<u64>,
}

/// The self-test's result (spec 4.5; design part 9.3; Ruling S8): one check per required program and place. Def: T7.
/// Use: T26, T28.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SelfTest {
    /// The checks, in the order of `CHECK_ROWS`; each is of the last self-test that had its row (EP-R19).
    pub checks: Vec<SelfTestCheck>,
    /// When the last whole self-test ended, in Unix seconds; None before the first one, and from an engine that does
    /// not say (EP-R19). Def: the desktop app's engine part, task 8. Use: the desktop app's engine part, task 11.
    #[serde(default)]
    pub finished_unix: Option<u64>,
}

/// One check of the self-test (spec 4.5). Def: T7. Use: T26, T28.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SelfTestCheck {
    /// What was checked.
    pub name: String,
    /// Whether it passed.
    pub ok: bool,
    /// One plain sentence of detail.
    pub detail: String,
    /// The path the check used, or None.
    pub path: Option<String>,
    /// The version found, or None.
    pub version: Option<String>,
    /// Where the tool was found: `settings`, `resources`, `install_folder` or `path` (design parts 3.6, 9.2). For the
    /// row `drive` the letters of the drives, as `D:, E:` (EP-R18). None for a tool or a drive that was not found, and
    /// for every other check.
    pub found: Option<String>,
    /// Whether the check could not run because a job was using the resource.
    pub busy: bool,
    /// The result in one word, `Other` from an engine that does not say; `check_text` makes the sentence. Def: the
    /// desktop app's engine part, task 8. Use: the desktop app's engine part, task 9.
    #[serde(default)]
    pub code: CheckCode,
    /// The computer the check is about, or None (EP-R15). Def and use: as `code`.
    #[serde(default)]
    pub host: Option<String>,
    /// The version asked for, or None (EP-R15). Def and use: as `code`.
    #[serde(default)]
    pub minimum: Option<String>,
    /// The free bytes of a checked folder, or None. Def and use: as `code`.
    #[serde(default)]
    pub free_bytes: Option<u64>,
}

/// A message in its parts, for a program that has buttons in place of commands: neither `about` nor `said` holds one.
/// Def: the desktop app's status page, task 10. Use: the engine's notifications and job summaries, the desktop app.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Plain {
    /// What it is about, for a title: the movie or show, the disc's own name, its drive, or `lazymkv` for a message
    /// about no disc.
    pub about: String,
    /// What happened and what to do, in whole sentences.
    pub said: String,
    /// The technical sentence, for whoever wants to know more. Absent when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

/// Spec 12's notification: the event flattened (its `event` tag and fields) beside the job, the message and the time
/// the engine adds. Every `Option` serialises as `null` (Ruling T7-a), except `plain`; `time` is Unix seconds (Ruling
/// S42).
/// Def: T7. Use: T22.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Notification {
    /// The event.
    #[serde(flatten)]
    pub event: NotifyEvent,
    /// The job's ID, or None for an event of no job.
    pub job_id: Option<String>,
    /// The disc's fingerprint, or None.
    pub fingerprint: Option<String>,
    /// The title the job is filed under, or None.
    pub title: Option<String>,
    /// The drive's ID, or None.
    pub drive: Option<String>,
    /// One plain sentence for the owner.
    pub message: String,
    /// When the event happened, in Unix seconds.
    pub time: u64,
    /// `message` in its parts. The engine always gives them; one that is older than the parts sent none. Def and use:
    /// the desktop app's status page, task 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain: Option<Plain>,
}

/// What one channel did with a notification: one row of `test_message`'s answer, `{"channels": [..]}` (PU-3).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChannelResult {
    /// The channel's secret, one of `WEBHOOK_SECRETS`.
    pub name: String,
    /// The outcome, its `result` tag and fields written beside `name`.
    #[serde(flatten)]
    pub result: Delivery,
}

/// Whether a notification arrived at one channel.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "result")]
pub enum Delivery {
    /// A 2xx answered.
    Delivered,
    /// The channel's URL is not set, so nothing was sent.
    NotSet,
    /// The setting `messages` has the channel switched off, so nothing was sent.
    Off,
    /// No attempt was answered with a 2xx.
    Failed {
        /// Why, naming the channel and never its URL.
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;
    use crate::job::{FailureClass, Held, NotifyEvent, State, WaitReason};
    use crate::plan::extras::ExtraKind;
    use crate::plan::{season, PlannedRole};
    use crate::record::{JobRecord, TitleRecord, JOB_FORMAT};
    use crate::review::ReviewReason;
    use crate::settings::{Settings, SettingsProblem};

    #[test]
    fn a_refused_start_has_three_keys() {
        let refused = StartRefused { time: 1_767_225_600, version: "0.1.0".to_string(), message: "no".to_string() };
        let text = r#"{"time":1767225600,"version":"0.1.0","message":"no"}"#;
        assert_eq!(serde_json::to_string(&refused).unwrap(), text);
    }

    #[test]
    fn a_refused_start_is_read_back_as_one_line_without_control_characters() {
        let bytes = br#"{"time":1,"version":"0.1.0\n","message":"first\r\nsecond\u001b[31m\ttext\u009b"}"#;
        let read = StartRefused::read(bytes).expect("a refused start");
        let seen = (read.time, read.version.as_str(), read.message.as_str());
        assert_eq!(seen, (1, "0.1.0 ", "first  second [31m text "));
        for other in [&b""[..], b"not json", b"[]", br#"{"time":1,"version":"0.1.0"}"#] {
            assert_eq!(StartRefused::read(other), None);
        }
    }

    #[test]
    fn the_webhook_secrets_are_secret_names_in_channel_order() {
        assert_eq!(WEBHOOK_SECRETS, ["ha_webhook_url", "webhook_url"]);
        assert!(WEBHOOK_SECRETS.iter().all(|name| SECRET_NAMES.contains(name) && is_secret_name(name)));
    }

    /// `test_message`'s answer: each channel's name and result, and the reason only of one that failed.
    #[test]
    fn a_channels_result_is_written_beside_its_name() {
        let cases = [
            (Delivery::Delivered, json!({"name": "webhook_url", "result": "delivered"})),
            (Delivery::NotSet, json!({"name": "webhook_url", "result": "not_set"})),
            (Delivery::Off, json!({"name": "webhook_url", "result": "off"})),
            (Delivery::Failed { reason: "why".to_string() },
                json!({"name": "webhook_url", "result": "failed", "reason": "why"})),
        ];
        for (result, written) in cases {
            let channel = ChannelResult { name: "webhook_url".to_string(), result };
            assert_eq!(serde_json::to_value(&channel).unwrap(), written);
            assert_eq!(serde_json::from_value::<ChannelResult>(written).unwrap(), channel);
        }
    }

    fn record(state: State, message: Option<&str>) -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(),
            id: "abc-1".to_string(),
            fingerprint: "ABC".to_string(),
            disc_id: None,
            drive: "tok0".to_string(),
            created_unix: 1_800_000_000,
            updated_unix: 1_800_000_060,
            state,
            message: message.map(str::to_string),
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan: None,
            titles: vec![],
            filed_unix: None,
            collisions: vec![],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    fn title(key: &str, rip_reviews: Vec<ReviewReason>) -> TitleRecord {
        TitleRecord { key: key.to_string(), scan_title: 0, rip_index: Some(0), attempts: 2, verified: true,
            verify_failures: 0, read_errors: vec![], rip_reviews, decision: None, filed: None,
            in_library: None, rip_started_ms: None,
            copy_index: None, read_failures: 0, left_out: None }
    }

    /// The error reply `parse_request` refused `line` with, read back.
    fn refusal(line: &str) -> Reply {
        read_reply(&parse_request(line).unwrap_err()).unwrap()
    }

    fn error(id: Option<u64>, message: &str) -> Reply {
        Reply::Error { id, message: message.to_string(), problems: vec![], code: None, about: None }
    }

    #[test]
    fn a_request_with_v_2_is_an_error_reply_with_its_id() {
        assert_eq!(refusal(r#"{"v":2,"type":"retry","id":7,"payload":{"job":"a-1"}}"#),
            error(Some(7), "protocol version 2 is not supported; this engine speaks version 1"));
        assert_eq!(refusal(r#"{"type":"retry","id":8,"payload":{"job":"a-1"}}"#),
            error(Some(8), "the message has no protocol version"));
    }

    #[test]
    fn an_unknown_type_is_an_error_reply() {
        assert_eq!(refusal(r#"{"v":1,"type":"frobnicate","id":5,"payload":null}"#),
            error(Some(5), "unknown message type \"frobnicate\""));
        assert_eq!(refusal(r#"{"v":1,"id":6,"payload":null}"#), error(Some(6), "the message has no type"));
    }

    #[test]
    fn a_line_over_4_mib_is_refused_before_parsing() {
        let long = format!(r#"{{"v":1,"type":"retry","id":9,"payload":{{"job":"{}"}}}}"#, "a".repeat(MAX_LINE_BYTES));
        assert_eq!(refusal(&long), error(None, LINE_TOO_LONG));
        assert_eq!(LINE_TOO_LONG, "the line is longer than 4 MiB");
        let short = r#"{"v":1,"type":"run_selftest","id":1,"payload":null}"#;
        let exact = format!("{short}{}", " ".repeat(MAX_LINE_BYTES - short.len()));
        assert_eq!(exact.len(), MAX_LINE_BYTES);
        assert_eq!(parse_request(&exact), Ok((Some(1), Request::RunSelftest { names: Vec::new() })));
    }

    #[test]
    fn a_line_that_is_not_json_is_an_error_reply_with_no_id() {
        let Reply::Error { id, message, problems, .. } = refusal("not json") else { panic!("not an error reply") };
        assert_eq!(id, None);
        assert!(message.starts_with("the line is not a JSON message: "), "{message}");
        assert!(problems.is_empty());
    }

    #[test]
    fn unknown_payload_fields_are_ignored() {
        assert_eq!(parse_request(r#"{"v":1,"type":"retry","id":3,"payload":{"job":"a-1","extra":1},"later":true}"#),
            Ok((Some(3), Request::Retry { job: "a-1".to_string() })));
    }

    #[test]
    fn a_payload_missing_a_field_is_an_error_reply_naming_the_type() {
        assert_eq!(refusal(r#"{"v":1,"type":"retry","id":4,"payload":{}}"#),
            error(Some(4), "the retry payload does not fit: missing field `job`"));
        assert_eq!(refusal(r#"{"v":1,"type":"retry","id":4,"payload":null}"#),
            error(Some(4), "the retry payload does not fit: missing field `job`"));
        assert_eq!(refusal(r#"{"v":1,"type":"settings_set","id":2,"payload":[1]}"#),
            error(Some(2), "the settings_set payload is not an object"));
    }

    #[test]
    fn a_folder_action_missing_a_key_is_an_error_reply_naming_the_type() {
        let (no_id, no_action) = (r#"{"action":"forget"}"#, r#"{"id":"movie-900001"}"#);
        for (payload, missing) in [(no_id, "id"), (no_action, "action"), ("null", "id")] {
            let line = format!(r#"{{"v":1,"type":"folder_action","id":4,"payload":{payload}}}"#);
            let said = format!("the folder_action payload does not fit: missing field `{missing}`");
            assert_eq!(refusal(&line), error(Some(4), &said));
        }
    }

    #[test]
    fn a_session_action_missing_its_id_is_an_error_reply_naming_the_type() {
        assert_eq!(refusal(r#"{"v":1,"type":"session_action","id":4,"payload":{"action":"close"}}"#),
            error(Some(4), "the session_action payload does not fit: missing field `id`"));
        assert_eq!(refusal(r#"{"v":1,"type":"session_action","id":4,"payload":{"id":"900201-s01"}}"#),
            error(Some(4), "the session_action payload does not fit: missing field `action`"));
        assert_eq!(refusal(r#"{"v":1,"type":"session_action","id":4,"payload":null}"#),
            error(Some(4), "the session_action payload does not fit: missing field `id`"));
    }

    #[test]
    fn identity_search_is_parsed_with_its_job_and_query() {
        let line = r#"{"v":1,"type":"identity_search","id":5,"payload":{"job":"a-1","query":"made up film"}}"#;
        let expected = Request::IdentitySearch { job: "a-1".to_string(), query: "made up film".to_string() };
        assert_eq!(parse_request(line), Ok((Some(5), expected)));
    }

    #[test]
    fn identity_search_without_a_query_is_refused() {
        assert_eq!(refusal(r#"{"v":1,"type":"identity_search","id":5,"payload":{"job":"a-1"}}"#),
            error(Some(5), "the identity_search payload does not fit: missing field `query`"));
        assert_eq!(refusal(r#"{"v":1,"type":"identity_search","id":5,"payload":{"query":"made up film"}}"#),
            error(Some(5), "the identity_search payload does not fit: missing field `job`"));
        assert_eq!(refusal(r#"{"v":1,"type":"identity_search","id":5,"payload":null}"#),
            error(Some(5), "the identity_search payload does not fit: missing field `job`"));
    }

    #[test]
    fn a_settings_set_payload_is_the_changed_keys_themselves() {
        let (id, request) = parse_request(r#"{"v":1,"type":"settings_set","id":1,"payload":{"cache_mb":512}}"#).unwrap();
        assert_eq!(id, Some(1));
        let Request::SettingsSet { changes } = request else { panic!("not settings_set") };
        assert_eq!(serde_json::Value::Object(changes), json!({"cache_mb": 512}));
    }

    #[test]
    fn every_request_type_of_design_part_9_3_parses() {
        let job = || "a-1".to_string();
        let approve = |overrides, labels, named: &[(&str, &str)]| Request::ReviewAction {
            job: job(),
            action: "approve".to_string(),
            overrides,
            labels,
            named: named.iter().map(|(id, word)| (id.to_string(), word.to_string())).collect(),
            stamp: None,
        };
        let cases: Vec<(&str, Request)> = vec![
            (r#"{"v":1,"type":"secret_set","id":2,"payload":{"name":"tmdb_token","value":"t0k"}}"#,
                Request::SecretSet { name: "tmdb_token".to_string(), value: Tried::new("t0k") }),
            (r#"{"v":1,"type":"check_value","id":2,"payload":{"name":"movies_root","value":"D:\\Movies"}}"#,
                Request::CheckValue { name: "movies_root".to_string(), value: Tried::new(r"D:\Movies") }),
            (r#"{"v":1,"type":"make_folder","id":2,"payload":{"path":"D:\\Movies"}}"#,
                Request::MakeFolder { path: r"D:\Movies".to_string() }),
            (r#"{"v":1,"type":"secret_stored","id":2,"payload":{"name":"tmdb_token"}}"#,
                Request::SecretStored { name: "tmdb_token".to_string() }),
            (r#"{"v":1,"type":"secret_unset","id":2,"payload":{"name":"tmdb_token"}}"#,
                Request::SecretUnset { name: "tmdb_token".to_string() }),
            (r#"{"v":1,"type":"retry","id":2,"payload":{"job":"a-1"}}"#, Request::Retry { job: job() }),
            (r#"{"v":1,"type":"cancel","id":2,"payload":{"job":"a-1"}}"#, Request::Cancel { job: job() }),
            (r#"{"v":1,"type":"discard","id":2,"payload":{"job":"a-1"}}"#,
                Request::Discard { job: job(), remember: None, stamp: None }),
            (r#"{"v":1,"type":"rip_again","id":2,"payload":{"job":"a-1"}}"#, Request::RipAgain { job: job() }),
            (r#"{"v":1,"type":"run_selftest","id":2,"payload":null}"#, Request::RunSelftest { names: Vec::new() }),
            (r#"{"v":1,"type":"history","id":2,"payload":{"before":"a-1"}}"#, Request::History { before: Some(job()) }),
            (r#"{"v":1,"type":"history","id":2,"payload":{}}"#, Request::History { before: None }),
            (r#"{"v":1,"type":"shutdown","id":2,"payload":{"force":true}}"#,
                Request::Shutdown { force: true, wait: false, reason: StopReason::Stop }),
            (r#"{"v":1,"type":"command","id":2,"payload":{"words":["plan","--job","a-1"]}}"#,
                Request::Command { words: vec!["plan".to_string(), "--job".to_string(), job()] }),
            (r#"{"v":1,"type":"review_action","id":2,"payload":{"job":"a-1","action":"approve"}}"#,
                approve(None, None, &[])),
            (r#"{"v":1,"type":"review_action","id":2,"payload":{"job":"a-1","action":"approve","overrides":{}}}"#,
                approve(Some(json!({})), None, &[])),
            (r#"{"v":1,"type":"review","id":2,"payload":{"job":"a-1"}}"#,
                Request::Review { job: job(), all: false, with: ReviewWith::default() }),
            (r#"{"v":1,"type":"review","id":2,"payload":{"job":"a-1","all":true}}"#,
                Request::Review { job: job(), all: true, with: ReviewWith::default() }),
            (r#"{"v":1,"type":"discard_preview","id":2,"payload":{"job":"a-1"}}"#, Request::DiscardPreview { job: job() }),
            (r#"{"v":1,"type":"review_action","id":2,"payload":{"job":"a-1","action":"approve","labels":[]}}"#,
                approve(None, Some(json!([])), &[])),
            (r#"{"v":1,"type":"review_action","id":2,"payload":{"job":"a-1","action":"approve","named":{"a":"keep"}}}"#,
                approve(None, None, &[("a", "keep")])),
            (r#"{"v":1,"type":"review_action","id":2,"payload":{"job":"a-1","action":"approve","named":null}}"#,
                approve(None, None, &[])),
            (r#"{"v":1,"type":"sessions","id":2,"payload":null}"#, Request::Sessions),
            (r#"{"v":1,"type":"score","id":2,"payload":null}"#, Request::Score),
            (r#"{"v":1,"type":"session_action","id":2,"payload":{"id":"900201-s01","action":"close"}}"#,
                Request::SessionAction { id: "900201-s01".to_string(), action: "close".to_string() }),
            (r#"{"v":1,"type":"folders","id":2,"payload":null}"#, Request::Folders),
            (r#"{"v":1,"type":"folder_action","id":2,"payload":{"id":"movie-900001","action":"forget"}}"#,
                Request::FolderAction { id: "movie-900001".to_string(), action: "forget".to_string() }),
            (r#"{"v":1,"type":"ui_quit","id":2,"payload":null}"#, Request::UiQuit),
            (r#"{"v":1,"type":"test_message","id":2,"payload":null}"#, Request::TestMessage),
        ];
        for (line, expected) in cases {
            assert_eq!(parse_request(line), Ok((Some(2), expected)), "{line}");
        }
        assert_eq!(parse_request(r#"{"v":1,"type":"ui_quit"}"#), Ok((None, Request::UiQuit)));
    }

    /// Phase 4 design, part 8.2 (Z4-31): `review` takes an optional identity and season to build the sheet for.
    #[test]
    fn review_takes_an_identity_and_a_season() {
        use crate::lookup::tmdb::TmdbKind;
        let line =
            r#"{"v":1,"type":"review","id":2,"payload":{"job":"j","identity":{"kind":"tv","id":900401},"season":3}}"#;
        let show = TmdbIdentity { kind: TmdbKind::Tv, id: 900401 };
        let with = ReviewWith { identity: Some(show), season: Some(3), ..ReviewWith::default() };
        assert_eq!(parse_request(line), Ok((Some(2), Request::Review { job: "j".to_string(), all: false, with })));
        let line = r#"{"v":1,"type":"review","id":2,"payload":{"job":"j"}}"#;
        let with = ReviewWith::default();
        assert_eq!(parse_request(line), Ok((Some(2), Request::Review { job: "j".to_string(), all: false, with })));
        let line = r#"{"v":1,"type":"review","id":2,"payload":{"job":"j","identity":"x"}}"#;
        let refused = parse_request(line).unwrap_err();
        assert!(refused.contains("the review payload does not fit: "), "{refused}");
    }

    /// RF-R3: an approval and a discard bring back the stamp of the sheet they answer. A program from before the stamp
    /// sends none, and its request is what it was.
    #[test]
    fn a_request_without_a_stamp_reads_as_today() {
        let stamps = [("", None), (r#","stamp":null"#, None), (r#","stamp":"0a-1b""#, Some("0a-1b".to_string()))];
        for (key, stamp) in stamps {
            let line = format!(
                r#"{{"v":1,"type":"review_action","id":2,"payload":{{"job":"j","action":"approve"{key}}}}}"#
            );
            let approval = Request::ReviewAction {
                job: "j".to_string(),
                action: "approve".to_string(),
                overrides: None,
                labels: None,
                named: BTreeMap::new(),
                stamp: stamp.clone(),
            };
            assert_eq!(parse_request(&line), Ok((Some(2), approval)), "{line}");
            let line = format!(r#"{{"v":1,"type":"discard","id":2,"payload":{{"job":"j"{key}}}}}"#);
            let discard = Request::Discard { job: "j".to_string(), remember: None, stamp };
            assert_eq!(parse_request(&line), Ok((Some(2), discard)), "{line}");
        }
    }

    /// PU-15: `review` takes an optional first episode of the disc, a number from 1.
    #[test]
    fn review_takes_a_first_episode() {
        let line = |first: &str| format!(r#"{{"v":1,"type":"review","id":2,"payload":{{"job":"j","first":{first}}}}}"#);
        let review = |with: ReviewWith| Ok((Some(2), Request::Review { job: "j".to_string(), all: false, with }));
        let given = ReviewWith { first: Some(9), ..ReviewWith::default() };
        assert_eq!(parse_request(&line("9")), review(given));
        assert_eq!(parse_request(&line("null")), review(ReviewWith::default()));
        let refused = parse_request(&line("0"));
        assert_eq!(refused, Err(error_line(Some(2), "a first episode is a number from 1")));
        let refused = parse_request(&line("-1")).unwrap_err();
        assert!(refused.contains("the review payload does not fit: "), "{refused}");
    }

    /// EP-R19: `run_selftest` takes the names of rows. No payload and an empty list mean all of them; a payload that
    /// means neither is refused, so that a misspelt key does not run the whole self-test.
    #[test]
    fn run_selftest_takes_names() {
        let line = |payload: &str| format!(r#"{{"v":1,"type":"run_selftest","id":2,"payload":{payload}}}"#);
        let rows = |names: &[&str]| {
            Ok((Some(2), Request::RunSelftest { names: names.iter().map(|name| name.to_string()).collect() }))
        };
        assert_eq!(parse_request(&line("null")), rows(&[]));
        assert_eq!(parse_request(r#"{"v":1,"type":"run_selftest","id":2}"#), rows(&[]));
        assert_eq!(parse_request(&line(r#"{"names":[]}"#)), rows(&[]));
        assert_eq!(parse_request(&line(r#"{"names":["drive","moon"]}"#)), rows(&["drive", "moon"]));
        for payload in ["[]", "7", r#""drive""#] {
            let refused = error(Some(2), "the run_selftest payload is not an object");
            assert_eq!(refusal(&line(payload)), refused, "{payload}");
        }
        for payload in ["{}", r#"{"name":["drive"]}"#] {
            let refused = error(Some(2), "the run_selftest payload does not fit: missing field `names`");
            assert_eq!(refusal(&line(payload)), refused, "{payload}");
        }
        for payload in [r#"{"names":"drive"}"#, r#"{"names":null}"#, r#"{"names":["drive",7]}"#] {
            let Reply::Error { id, message, .. } = refusal(&line(payload)) else { panic!("not an error reply") };
            assert_eq!(id, Some(2));
            assert!(message.starts_with("the run_selftest payload does not fit: "), "{payload}: {message}");
        }
    }

    #[test]
    fn the_values_that_can_be_tried_are_the_folders_and_the_secrets() {
        assert_eq!(CHECKED_VALUES[..4], ["staging_root", "tuning_root", "movies_root", "tv_root"]);
        assert_eq!(CHECKED_VALUES[4..], SECRET_NAMES);
        assert!(CHECKED_VALUES.iter().all(|name| crate::check_text::CHECK_ROWS.contains(name)));
        assert!(CHECKED_VALUES.into_iter().chain([r"share:\\homeserver\media"]).all(is_checked_value));
        for other in ["", "moon", "cache_mb", "folder", "share:homeserver", r"share:\\homeserver\media\Movies"] {
            assert!(!is_checked_value(other), "{other}");
        }
    }

    /// A value that is tried or stored is not in the text of its request, which a log or a panic could print.
    #[test]
    fn a_request_does_not_print_its_value() {
        for kind in ["secret_set", "check_value"] {
            let line = format!(
                r#"{{"v":1,"type":"{kind}","id":2,"payload":{{"name":"tmdb_token","value":"sentinel-5d1e"}}}}"#
            );
            let (_, request) = parse_request(&line).unwrap();
            let shown = format!("{request:?}");
            assert!(shown.contains("tmdb_token") && shown.contains('…'), "{shown}");
            assert!(!shown.contains("5d1e"), "{shown}");
        }
    }

    /// serde's own error would print a number or a yes that stands where a text belongs.
    #[test]
    fn a_value_that_is_no_text_is_refused_without_it() {
        for kind in ["secret_set", "check_value"] {
            for value in ["50115011", "true", r#"["50115011"]"#, r#"{"50115011":1}"#, "null"] {
                let payload = format!(r#"{{"name":"tmdb_token","value":{value}}}"#);
                let line = format!(r#"{{"v":1,"type":"{kind}","id":2,"payload":{payload}}}"#);
                let refused = format!("the {kind} payload does not fit: the value is not a text");
                assert_eq!(refusal(&line), error(Some(2), &refused), "{value}");
            }
            let line = format!(r#"{{"v":1,"type":"{kind}","id":2,"payload":{{"name":"tmdb_token"}}}}"#);
            let refused = format!("the {kind} payload does not fit: missing field `value`");
            assert_eq!(refusal(&line), error(Some(2), &refused));
        }
    }

    /// Phase 4 design, part 12 (T43-R18): `discard` takes an optional identity to remember; without it, it reads as
    /// before, and an identity that is not an object is refused.
    #[test]
    fn discard_takes_an_identity_to_remember() {
        use crate::lookup::tmdb::TmdbKind;
        let discard = |remember| Request::Discard { job: "j".to_string(), remember, stamp: None };
        let line = r#"{"v":1,"type":"discard","id":2,"payload":{"job":"j","remember":{"kind":"tv","id":900401}}}"#;
        let show = TmdbIdentity { kind: TmdbKind::Tv, id: 900401 };
        assert_eq!(parse_request(line), Ok((Some(2), discard(Some(show)))));
        let line = r#"{"v":1,"type":"discard","id":2,"payload":{"job":"j","remember":null}}"#;
        assert_eq!(parse_request(line), Ok((Some(2), discard(None))));
        let line = r#"{"v":1,"type":"discard","id":2,"payload":{"job":"j","remember":"tv 900401"}}"#;
        let refused = parse_request(line).unwrap_err();
        assert!(refused.contains("the discard payload does not fit: "), "{refused}");
    }

    #[test]
    fn ok_and_error_replies_read_back() {
        let ok = reply_ok(Some(3), json!({"exit_code": 0}));
        assert_eq!(ok, r#"{"v":1,"type":"ok","id":3,"payload":{"result":{"exit_code":0}}}"#);
        assert_eq!(read_reply(&ok), Ok(Reply::Ok { id: Some(3), result: json!({"exit_code": 0}) }));
        assert_eq!(read_reply(&reply_ok(Some(4), serde_json::Value::Null)),
            Ok(Reply::Ok { id: Some(4), result: serde_json::Value::Null }));
        assert_eq!(read_reply(r#"{"v":2,"type":"ok","id":3,"payload":{"result":null}}"#),
            Err("the engine speaks protocol version 2; this client speaks version 1".to_string()));
    }

    #[test]
    fn pushes_carry_a_null_id_except_command_output() {
        let progress = Push::Progress(Progress { job: "abc-1".to_string(), step: "RipTitle".to_string(),
            title: Some("t00-00800".to_string()), fraction: 0.5, overall: None, part: None,
            limit_s: None });
        assert_eq!(push_line(&progress, Some(9)),
            r#"{"v":1,"type":"progress","id":null,"payload":{"job":"abc-1","step":"RipTitle","title":"t00-00800","fraction":0.5}}"#);
        let output = Push::CommandOutput { stream: OutputStream::Stderr, line: "plan: refused".to_string() };
        let line = push_line(&output, Some(9));
        assert_eq!(line, r#"{"v":1,"type":"command_output","id":9,"payload":{"stream":"stderr","line":"plan: refused"}}"#);
        let Ok(Reply::Push(envelope)) = read_reply(&line) else { panic!("not a push") };
        assert_eq!((envelope.kind.as_str(), envelope.id), ("command_output", Some(9)));
        assert_eq!(push_line(&Push::SelftestResult(SelfTest::default()), Some(9)),
            r#"{"v":1,"type":"selftest_result","id":null,"payload":{"checks":[],"finished_unix":null}}"#);
    }

    #[test]
    fn a_check_writes_its_word_after_the_keys_of_before() {
        let read: SelfTestCheck = serde_json::from_value(json!({"name": "staging_root", "ok": true, "detail": "fine",
            "path": null, "version": null, "found": null, "busy": false})).unwrap();
        let checked = SelfTestCheck { code: CheckCode::LittleRoom, host: Some("homeserver".to_string()),
            free_bytes: Some(7), ..read };
        let line = serde_json::to_string(&checked).unwrap();
        assert!(line.ends_with(
            r#""busy":false,"code":"little_room","host":"homeserver","minimum":null,"free_bytes":7}"#), "{line}");
        assert_eq!(serde_json::from_str::<SelfTestCheck>(&line).unwrap(), checked);
    }

    #[test]
    fn a_summary_nests_the_state_as_it_serialises() {
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Scanned) };
        let summary = job_summary(&record(failed, Some(CANCELLED)));
        assert_eq!(serde_json::to_string(&summary).unwrap(), concat!(
            r#"{"id":"abc-1","state":{"state":"Failed","class":"Unknown","from":{"state":"Scanned"}},"title":null,"#,
            r#""fingerprint":"ABC","drive":"tok0","created_unix":1800000000,"updated_unix":1800000060,"#,
            r#""review_reasons":[],"notes":[],"class":"Unknown","message":"cancelled by the owner","#,
            r#""struggling":false,"filed_unix":null,"sentence":null}"#));
        let running = job_summary(&record(State::Ripping, Some("ripping t00-00800")));
        assert_eq!((running.class, running.message), (None, None));
    }

    #[test]
    fn a_summary_without_an_estimate_is_what_it_was() {
        let text = concat!(
            r#"{"id":"abc-1","state":{"state":"Failed","class":"Unknown","from":{"state":"Scanned"}},"title":null,"#,
            r#""fingerprint":"ABC","drive":"tok0","created_unix":1800000000,"updated_unix":1800000060,"#,
            r#""review_reasons":[],"notes":[],"class":"Unknown","message":"cancelled by the owner","#,
            r#""struggling":false,"filed_unix":null,"sentence":null}"#);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Scanned) };
        let summary = job_summary(&record(failed, Some(CANCELLED)));
        assert_eq!(serde_json::to_string(&summary).unwrap(), text);
        let read: JobSummary = serde_json::from_str(text).unwrap();
        assert_eq!((read.expected_disc_out_unix, read.expected_in_library_unix, read.expected), (None, None, None));
    }

    #[test]
    fn a_summary_with_an_estimate_carries_three_keys() {
        let mut summary = job_summary(&record(State::Ripping, None));
        summary.expected_disc_out_unix = Some(1_800_003_600);
        summary.expected_in_library_unix = Some(1_800_006_600);
        summary.expected = Some("No estimate yet.".to_string());
        let text = serde_json::to_string(&summary).unwrap();
        assert!(text.ends_with(concat!(
            r#""struggling":false,"filed_unix":null,"sentence":null,"expected_disc_out_unix":1800003600,"#,
            r#""expected_in_library_unix":1800006600,"expected":"No estimate yet."}"#)), "{text}");
        assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), summary);
    }

    /// RF-R5: only a job whose answer waits for its turn has the key, the last one, so the line of every other job is
    /// what it was, and a line from before the key reads.
    #[test]
    fn a_summary_without_an_answer_writes_the_line_of_today() {
        let mut summary = job_summary(&record(State::NeedsReview { held: Held::DispositionGate }, None));
        let text = serde_json::to_string(&summary).unwrap();
        assert!(!summary.answered && text.ends_with(r#""filed_unix":null,"sentence":null}"#), "{text}");
        assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), summary);
        summary.answered = true;
        summary.expected = Some("No estimate yet.".to_string());
        let text = serde_json::to_string(&summary).unwrap();
        assert!(text.ends_with(r#""sentence":null,"expected":"No estimate yet.","answered":true}"#), "{text}");
        assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), summary);
    }

    /// T42-R18: a TV plan that names an episode adds the key `episodes` after `title`; `title` stays the show's.
    #[test]
    fn the_summary_names_the_show_and_the_episodes() {
        let mut rec = record(State::Filed, None);
        rec.plan = Some(crate::plan::season::tests::named(
            Some("Stand-in Show"),
            Some(2011),
            &[(1, &[1]), (1, &[2, 3]), (1, &[4])],
        ));
        let summary = job_summary(&rec);
        assert_eq!(summary.title.as_deref(), Some("Stand-in Show"));
        assert_eq!(summary.episodes.as_deref(), Some("Stand-in Show (2011), season 1, episodes 1 to 4"));
        assert_eq!(serde_json::to_string(&summary).unwrap(), concat!(
            r#"{"id":"abc-1","state":{"state":"Filed"},"title":"Stand-in Show","#,
            r#""episodes":"Stand-in Show (2011), season 1, episodes 1 to 4","#,
            r#""fingerprint":"ABC","drive":"tok0","created_unix":1800000000,"updated_unix":1800000060,"#,
            r#""review_reasons":[],"notes":[],"class":null,"message":null,"struggling":false,"filed_unix":null,"#,
            r#""sentence":null}"#));
        assert_eq!(serde_json::from_str::<JobSummary>(&serde_json::to_string(&summary).unwrap()).unwrap(), summary);
    }

    /// T42-R18: a film's summary has no `episodes` key, so it is byte for byte what it was (the exact-JSON test
    /// above), and a summary written before the key existed reads as None.
    #[test]
    fn a_films_summary_is_what_it_was() {
        let summary = job_summary(&record(State::Filed, None));
        assert_eq!(summary.episodes, None);
        let text = serde_json::to_string(&summary).unwrap();
        assert!(!text.contains("episodes"), "{text}");
        assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), summary);
    }

    /// T35-R12: the mark is kept in the owner thread's memory, never in the record, so a summary built from the
    /// record alone is never struggling, whatever the record holds.
    #[test]
    fn the_summary_of_a_record_is_never_struggling() {
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) };
        let mut rec = record(State::Ripping, Some("ripping t00-00800"));
        rec.titles = vec![title("t00-00800", vec![ReviewReason::ReadErrors])];
        for record in [rec, record(failed, Some(CANCELLED)), record(State::Filed, None)] {
            assert!(!job_summary(&record).struggling, "{record:?}");
        }
    }

    /// T35-R12: `struggling` is always written, after `message`, and reads back.
    #[test]
    fn the_summary_writes_struggling_after_message() {
        let mut summary = job_summary(&record(State::Ripping, None));
        for struggling in [false, true] {
            summary.struggling = struggling;
            let value = serde_json::to_value(&summary).unwrap();
            let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
            assert_eq!(keys[keys.len() - 3..], ["struggling", "filed_unix", "sentence"], "{value}");
            let text = serde_json::to_string(&summary).unwrap();
            let end = format!(r#""message":null,"struggling":{struggling},"filed_unix":null,"sentence":null}}"#);
            assert!(text.ends_with(&end), "{text}");
            assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), summary);
        }
    }

    #[test]
    fn a_summary_gathers_the_review_reasons_sorted_and_unique() {
        let mut rec = record(State::Ripping, None);
        rec.titles = vec![
            title("t00-00800", vec![ReviewReason::ReadErrors, ReviewReason::VerifyFailed]),
            title("t01-00801", vec![ReviewReason::VerifyFailed]),
        ];
        assert_eq!(job_summary(&rec).review_reasons, vec![ReviewReason::VerifyFailed, ReviewReason::ReadErrors]);
    }

    /// An extra never holds a job (the what-to-keep design, part 9.5).
    #[test]
    fn an_extra_gives_the_job_no_reason() {
        let mut plan = season::tests::named(Some("Stand-in Show"), Some(2011), &[(1, &[1]), (1, &[2])]);
        plan.titles[0].key = "t00-00800".to_string();
        plan.titles[1].key = "t01-00801".to_string();
        let mut rec = record(State::Ripping, None);
        rec.titles = vec![
            title("t00-00800", vec![ReviewReason::ReadErrors]),
            title("t01-00801", vec![ReviewReason::VerifyFailed]),
        ];
        rec.plan = Some(plan.clone());
        assert_eq!(job_summary(&rec).review_reasons, vec![ReviewReason::VerifyFailed, ReviewReason::ReadErrors]);
        plan.titles[1].role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
        rec.plan = Some(plan);
        assert_eq!(job_summary(&rec).review_reasons, vec![ReviewReason::ReadErrors]);
    }

    /// The note about the loops is a fact of the disc, so it is said also where a review assigned the titles.
    #[test]
    fn the_note_of_the_loops_is_said_beside_assigned_titles() {
        let mut plan = season::tests::named(Some("Stand-in Show"), Some(2011), &[(1, &[1])]);
        plan.titles[0].remembered = true;
        let noted = |note| Noted { note, stream: None, detail: "why".to_string() };
        plan.notes = vec![noted(Note::TitleLeftOut), noted(Note::ExtraLeftOut)];
        assert_eq!(notes_on_titles(&plan), vec![noted(Note::ExtraLeftOut)]);
    }

    #[test]
    fn a_job_update_flattens_its_summary_beside_plan_and_collisions() {
        let update = JobUpdate { summary: job_summary(&record(State::Verified, None)), plan: None,
            collisions: Some(vec!["/lib/Movies/A (2001)/A (2001).mkv".to_string()]) };
        let value = serde_json::to_value(&update).unwrap();
        let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["id", "state", "title", "fingerprint", "drive", "created_unix", "updated_unix",
            "review_reasons", "notes", "class", "message", "struggling", "filed_unix", "sentence", "plan",
            "collisions"]);
        assert_eq!(serde_json::from_value::<JobUpdate>(value).unwrap(), update);
    }

    /// Settings and the rest as a client is told them, with a drive that reads and an empty one.
    fn overview() -> Overview {
        let drive = |drive: &str, name: Option<&str>, state, label: Option<&str>| DriveSummary {
            drive: drive.to_string(),
            name: name.map(str::to_string),
            state,
            label: label.map(str::to_string),
            in_line: false,
        };
        Overview {
            settings: Settings::default(),
            problems: Settings::default().validate(),
            secrets: BTreeMap::from([("tmdb_token".to_string(), SecretState { set: false, host: None })]),
            selftest: SelfTest::default(),
            keep_open: vec![Key::Cuts],
            keep_news: Some("what is new".to_string()),
            discs_waiting: vec![DiscWaiting { drive: "D:".to_string(), label: None, reason: "why".to_string() }],
            engine: EngineInfo { version: "0.1.0".to_string(), started_unix: 1_800_000_000 },
            drives: vec![
                drive("D:", Some("Made-up Drive"), DriveState::Disc, Some("MADE_UP_FILM")),
                drive("E:", None, DriveState::Empty, None),
            ],
            new_version: Some("0.2.0".to_string()),
        }
    }

    #[test]
    fn the_overview_is_the_snapshot_without_its_jobs() {
        let snapshot = Snapshot { jobs: vec![], overview: overview() };
        let mut whole = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(serde_json::from_value::<Snapshot>(whole.clone()).unwrap(), snapshot);
        assert_eq!(whole.as_object_mut().unwrap().remove("jobs"), Some(json!([])));
        assert_eq!(whole, serde_json::to_value(overview()).unwrap());
    }

    #[test]
    fn the_snapshot_keeps_its_keys_in_order() {
        let line = push_line(&Push::Snapshot(Snapshot { jobs: vec![], overview: overview() }), None);
        let Ok(Reply::Push(envelope)) = read_reply(&line) else { panic!("not a push: {line}") };
        let keys: Vec<&str> = envelope.payload.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["jobs", "settings", "problems", "secrets", "selftest", "keep_open", "keep_news",
            "discs_waiting", "engine", "drives", "new_version"]);
        // Without news there is no key.
        let without = serde_json::to_value(Overview { keep_news: None, ..overview() }).unwrap();
        assert_eq!(without.get("keep_news"), None);
    }

    #[test]
    fn a_snapshot_of_an_older_engine_reads_with_no_version() {
        let mut old = serde_json::to_value(Snapshot { jobs: vec![], overview: overview() }).unwrap();
        for key in ["keep_open", "keep_news", "discs_waiting", "engine", "drives", "new_version"] {
            old.as_object_mut().unwrap().remove(key);
        }
        let Overview { keep_open, keep_news, discs_waiting, engine, drives, new_version, .. } =
            serde_json::from_value::<Snapshot>(old).unwrap().overview;
        assert_eq!((keep_open, keep_news, discs_waiting), (vec![], None, vec![]));
        assert_eq!((engine, drives, new_version), (EngineInfo::default(), vec![], None));
    }

    #[test]
    fn the_version_of_a_newer_engine_is_read_although_its_settings_are_not() {
        let mut new = serde_json::to_value(Snapshot { jobs: vec![], overview: overview() }).unwrap();
        new["settings"]["a_key_of_tomorrow"] = json!(1);
        new["engine"]["version"] = json!("9.0.0");
        // `Settings` refuses unknown keys, as today.
        assert!(serde_json::from_value::<Snapshot>(new.clone()).is_err());
        assert_eq!(engine_version(&new), Some("9.0.0"));
        assert_eq!(engine_version(&json!({"jobs": []})), None);
    }

    #[test]
    fn hello_and_the_reason_of_a_stop_are_read() {
        let read = |line: &str| parse_request(line).unwrap().1;
        assert_eq!(read(r#"{"v":1,"type":"hello","id":1,"payload":{"client":"app","version":"0.1.0"}}"#),
            Request::Hello { client: ClientKind::App, version: "0.1.0".into() });
        assert_eq!(read(r#"{"v":1,"type":"hello","id":1,"payload":{"client":"else","version":""}}"#),
            Request::Hello { client: ClientKind::Other, version: "".into() });
        assert_eq!(read(r#"{"v":1,"type":"shutdown","id":2,"payload":{"force":false}}"#),
            Request::Shutdown { force: false, wait: false, reason: StopReason::Stop });
        assert_eq!(read(r#"{"v":1,"type":"shutdown","id":2,"payload":{"force":false,"reason":"update"}}"#),
            Request::Shutdown { force: false, wait: false, reason: StopReason::Update });
        // An unknown reason is an error, as an unknown value is everywhere else.
        let lunch = r#"{"v":1,"type":"shutdown","id":2,"payload":{"force":false,"reason":"lunch"}}"#;
        assert!(parse_request(lunch).is_err());
    }

    #[test]
    fn a_shutdown_waits_only_when_it_says_so() {
        let read = |payload: &str| {
            parse_request(&format!(r#"{{"v":1,"type":"shutdown","id":2,"payload":{payload}}}"#)).map(|(_, read)| read)
        };
        let update = |wait| Request::Shutdown { force: false, wait, reason: StopReason::Update };
        assert_eq!(read(r#"{"force":false,"reason":"update"}"#).unwrap(), update(false));
        assert_eq!(read(r#"{"force":false,"wait":false,"reason":"update"}"#).unwrap(), update(false));
        assert_eq!(read(r#"{"force":false,"wait":true,"reason":"update"}"#).unwrap(), update(true));
        // Taken for a plain one, it would be refused where it was to wait.
        assert!(read(r#"{"force":false,"wait":"yes","reason":"update"}"#).is_err());
        assert!(read(r#"{"force":false,"wait":null,"reason":"update"}"#).is_err());
    }

    #[test]
    fn the_overview_the_notice_and_stopping_are_pushed_with_a_null_id() {
        let pushed = |push: Push| {
            let Ok(Reply::Push(envelope)) = read_reply(&push_line(&push, Some(9))) else { panic!("not a push") };
            assert_eq!(envelope.id, None, "{}", envelope.kind);
            (envelope.kind, envelope.payload)
        };
        let (kind, payload) = pushed(Push::Overview(overview()));
        let read: Overview = serde_json::from_value(payload.clone()).unwrap();
        assert_eq!((kind.as_str(), read), ("overview", overview()));
        assert_eq!(engine_version(&payload), Some("0.1.0"));
        assert_eq!(payload["drives"][0]["state"], json!("disc"));
        assert_eq!(payload["drives"][1], json!({"drive": "E:", "name": null, "state": "empty", "label": null}));
        assert_eq!(serde_json::to_value(DriveState::Reading).unwrap(), json!("reading"));
        let notice = Notification { event: NotifyEvent::Failed { class: FailureClass::Unknown }, job_id: None,
            fingerprint: None, title: None, drive: None, message: "made up".to_string(), time: 1, plain: None };
        assert_eq!(pushed(Push::Notice(notice.clone())),
            ("notice".to_string(), serde_json::to_value(&notice).unwrap()));
        let reasons = [(StopReason::Stop, "stop"), (StopReason::Restart, "restart"), (StopReason::Update, "update")];
        for (reason, word) in reasons {
            assert_eq!(pushed(Push::Stopping(Stopping { reason })), ("stopping".to_string(), json!({"reason": word})));
        }
    }

    /// The app can be older than the engine that says why it stops (EP-E14).
    #[test]
    fn a_stop_for_a_reason_of_tomorrow_reads_as_a_stop() {
        let read = |payload: Value| serde_json::from_value::<Stopping>(payload).map(|stopping| stopping.reason);
        for (word, reason) in [("stop", StopReason::Stop), ("restart", StopReason::Restart),
            ("update", StopReason::Update), ("lunch", StopReason::Stop)] {
            assert_eq!(read(json!({"reason": word})).unwrap(), reason, "{word}");
        }
        // Only a word can be one of tomorrow.
        assert!(read(json!({"reason": 7})).is_err());
        assert!(read(json!({})).is_err());
    }

    #[test]
    fn a_snapshot_with_a_job_is_pushed_with_a_null_id_and_reads_back_equal() {
        let sent = Snapshot { jobs: vec![job_summary(&record(State::Ripping, None))], overview: overview() };
        let line = push_line(&Push::Snapshot(sent.clone()), Some(9));
        let Ok(Reply::Push(envelope)) = read_reply(&line) else { panic!("not a push: {line}") };
        assert_eq!((envelope.kind.as_str(), envelope.id), ("snapshot", None));
        assert_eq!(serde_json::from_value::<Snapshot>(envelope.payload).unwrap(), sent);
    }

    #[test]
    fn progress_writes_the_whole_discs_part_after_the_steps() {
        let progress = Progress { job: "abc-1".to_string(), step: "CopyDisc".to_string(), title: None, fraction: 0.5,
            overall: Some(0.5), part: None, limit_s: None };
        let line = push_line(&Push::Progress(progress), None);
        assert!(line.ends_with(r#""title":null,"fraction":0.5,"overall":0.5}}"#), "{line}");
    }

    #[test]
    fn progress_names_its_part_and_its_limit() {
        let plain = Progress { job: "abc-1".to_string(), step: "ExtractSubtitleEvidence".to_string(), title: None,
            fraction: 0.5, overall: None, part: Some(PaceKind::Reading), limit_s: None };
        let text = serde_json::to_string(&plain).unwrap();
        assert!(text.ends_with(r#""fraction":0.5,"part":"reading"}"#), "{text}");
        assert_eq!(serde_json::from_str::<Progress>(&text).unwrap(), plain);
        let limited = Progress { step: "MakeMenuMap".to_string(), fraction: 0.0, part: None, limit_s: Some(14_400),
            ..plain };
        let text = serde_json::to_string(&limited).unwrap();
        assert!(text.ends_with(r#""fraction":0.0,"limit_s":14400}"#), "{text}");
        assert_eq!(serde_json::from_str::<Progress>(&text).unwrap(), limited);
    }

    #[test]
    fn a_filed_job_says_when() {
        let mut filed = record(State::Filed, None);
        filed.filed_unix = Some(7);
        assert_eq!(job_summary(&filed).filed_unix, Some(7));
        let value = serde_json::to_value(job_summary(&record(State::Ripping, None))).unwrap();
        assert_eq!(value.get("filed_unix"), Some(&serde_json::Value::Null));
    }

    /// The words of the messages are the engine's, so a summary made here has none, whatever the job's state.
    #[test]
    fn a_summary_of_core_has_no_sentence_and_one_from_an_older_engine_reads() {
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Scanned) };
        let summary = job_summary(&record(failed, Some(CANCELLED)));
        let mut value = serde_json::to_value(&summary).unwrap();
        assert_eq!(value.as_object_mut().unwrap().remove("sentence"), Some(serde_json::Value::Null));
        assert_eq!(serde_json::from_value::<JobSummary>(value).unwrap(), summary);
    }

    /// An engine from before the parts leaves them out, and a summary or a notification without them has today's line.
    #[test]
    fn an_older_summary_reads_without_its_parts() {
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Scanned) };
        let older = job_summary(&record(failed, Some("made up")));
        assert_eq!(older.plain, None);
        let text = serde_json::to_string(&older).unwrap();
        assert!(text.ends_with(r#""filed_unix":null,"sentence":null}"#), "{text}");
        assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), older);
        let plain = |details: Option<&str>| Plain { about: "Marmalade Station".to_string(),
            said: "Something went wrong.".to_string(), details: details.map(str::to_string) };
        let newer = JobSummary { plain: Some(plain(Some("made up"))), ..older };
        let text = serde_json::to_string(&newer).unwrap();
        let last = concat!(r#""sentence":null,"plain":{"about":"Marmalade Station","said":"Something went wrong.","#,
            r#""details":"made up"}}"#);
        assert!(text.ends_with(last), "{text}");
        assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), newer);

        let notice = Notification { event: NotifyEvent::Test, job_id: None, fingerprint: None, title: None, drive: None,
            message: "made up".to_string(), time: 1, plain: Some(plain(None)) };
        let text = serde_json::to_string(&notice).unwrap();
        let last = r#""time":1,"plain":{"about":"Marmalade Station","said":"Something went wrong."}}"#;
        assert!(text.ends_with(last), "{text}");
        assert_eq!(serde_json::from_str::<Notification>(&text).unwrap(), notice);
        let older = Notification { plain: None, ..notice };
        let text = serde_json::to_string(&older).unwrap();
        assert!(text.ends_with(r#""message":"made up","time":1}"#), "{text}");
        assert_eq!(serde_json::from_str::<Notification>(&text).unwrap(), older);
    }

    /// SP-E80. An older engine says nothing of a disc's place, and a job whose disc is in no drive has today's line.
    /// The record does not hold the place, so a summary made here has none.
    #[test]
    fn an_older_summary_reads_without_its_disc() {
        let older = job_summary(&record(State::Ripping, None));
        assert_eq!(older.disc, None);
        let text = serde_json::to_string(&older).unwrap();
        assert!(text.ends_with(r#""filed_unix":null,"sentence":null}"#), "{text}");
        assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), older);
        for (place, said) in [(DiscPlace::In, "in"), (DiscPlace::InLine, "in_line")] {
            let newer = JobSummary { disc: Some(place), ..older.clone() };
            let text = serde_json::to_string(&newer).unwrap();
            assert!(text.ends_with(&format!(r#""sentence":null,"disc":"{said}"}}"#)), "{text}");
            assert_eq!(serde_json::from_str::<JobSummary>(&text).unwrap(), newer);
        }
    }

    /// The same for a drive: the key is there only while its disc waits in line.
    #[test]
    fn a_drive_says_only_of_a_disc_in_line_that_it_waits() {
        let drive = |in_line| DriveSummary { drive: "E:".to_string(), name: None, state: DriveState::Disc, label: None,
            in_line };
        let older = r#"{"drive":"E:","name":null,"state":"disc","label":null}"#;
        let newer = r#"{"drive":"E:","name":null,"state":"disc","label":null,"in_line":true}"#;
        for (in_line, text) in [(false, older), (true, newer)] {
            assert_eq!(serde_json::to_string(&drive(in_line)).unwrap(), text);
            assert_eq!(serde_json::from_str::<DriveSummary>(text).unwrap(), drive(in_line));
        }
    }

    /// The what-to-keep design, part 8. An engine from before it sends neither key.
    #[test]
    fn a_snapshot_names_the_open_questions_and_the_discs_that_wait() {
        let mut value = json!({"jobs": [], "settings": Settings::default(), "problems": [], "secrets": {},
            "selftest": {"checks": []}});
        let older: Snapshot = serde_json::from_value(value.clone()).unwrap();
        value["keep_open"] = json!([]);
        value["discs_waiting"] = json!([]);
        value["engine"] = json!(EngineInfo::default());
        value["drives"] = json!([]);
        value["new_version"] = json!(null);
        value["selftest"]["finished_unix"] = json!(null);
        assert_eq!(serde_json::to_value(&older).unwrap(), value);
        value["keep_open"] = json!(Key::ALL.map(Key::as_str));
        value["discs_waiting"] = json!([
            {"drive": "tok0", "label": "A_DISC", "reason": "lazymkv has to know first what to keep."},
            {"drive": "tok1", "label": null, "reason": "staging_root is not set."}
        ]);
        let read: Snapshot = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap(), value);
    }

    #[test]
    fn a_refused_settings_set_lists_key_and_problem() {
        let problems = [SettingsProblem { key: "tuning_root".to_string(), problem: "tuning_root is not set".to_string() }];
        let refused = Refusal::from("the settings were refused".to_string());
        let line = reply_error(Some(4), &refused, &problems);
        assert_eq!(line, concat!(r#"{"v":1,"type":"error","id":4,"payload":{"message":"the settings were refused","#,
            r#""problems":[{"key":"tuning_root","problem":"tuning_root is not set"}]}}"#));
        assert_eq!(read_reply(&line), Ok(Reply::Error { id: Some(4), message: "the settings were refused".to_string(),
            problems: problems.to_vec(), code: None, about: None }));
    }

    /// RF-R6: a refusal without a code is today's line, byte for byte.
    #[test]
    fn a_refusal_without_a_code_writes_the_line_of_today() {
        let refusal = Refusal::from("x".to_string());
        let line = reply_error(None, &refusal, &[]);
        assert_eq!(line, r#"{"v":1,"type":"error","id":null,"payload":{"message":"x","problems":[]}}"#);
        assert_eq!(read_reply(&line), Ok(error(None, "x")));
    }

    /// RF-R6: the code and the place stand after what the line holds today, and read back.
    #[test]
    fn a_refusal_with_a_code_writes_it_after_the_problems() {
        let refusal = Refusal::new(RefusalCode::NoSound, "no sound").about("t00-00801");
        let line = reply_error(Some(3), &refusal, &[]);
        assert!(line.ends_with(
            r#""payload":{"message":"no sound","problems":[],"code":"no_sound","about":"t00-00801"}}"#));
        let read = |code: Option<RefusalCode>, about: Option<&str>| Ok(Reply::Error { id: Some(3),
            message: "no sound".to_string(), problems: vec![], code, about: about.map(str::to_string) });
        assert_eq!(read_reply(&line), read(Some(RefusalCode::NoSound), Some("t00-00801")));

        // A refusal may have a code and no place.
        let line = reply_error(Some(3), &Refusal::new(RefusalCode::NoSound, "no sound"), &[]);
        assert!(line.ends_with(r#""problems":[],"code":"no_sound"}}"#), "{line}");
        assert_eq!(read_reply(&line), read(Some(RefusalCode::NoSound), None));
    }

    /// The sentence of a refusal is never lost to a code that this client cannot read.
    #[test]
    fn a_code_this_client_does_not_know_reads_as_other() {
        for (code, about) in [(r#""a_newer_word""#, "null"), ("7", "7"), ("{}", "[]")] {
            let line = format!(
                r#"{{"v":1,"type":"error","id":3,"payload":{{"message":"no","code":{code},"about":{about}}}}}"#);
            assert_eq!(read_reply(&line), Ok(Reply::Error { id: Some(3), message: "no".to_string(),
                problems: vec![], code: Some(RefusalCode::Other), about: None }), "{code}");
        }
        let line = r#"{"v":1,"type":"error","id":3,"payload":{"message":"no","code":null,"about":null}}"#;
        assert_eq!(read_reply(line), Ok(error(Some(3), "no")));
    }

    #[test]
    fn a_notification_flattens_its_event() {
        let failed = Notification { event: NotifyEvent::Failed { class: FailureClass::Unknown }, job_id: None,
            fingerprint: None, title: None, drive: Some("tok0".to_string()),
            message: "the volume could not be read".to_string(), time: 1_800_000_000, plain: None };
        let text = serde_json::to_string(&failed).unwrap();
        assert_eq!(text, concat!(r#"{"event":"failed","class":"Unknown","job_id":null,"fingerprint":null,"title":null,"#,
            r#""drive":"tok0","message":"the volume could not be read","time":1800000000}"#));
        assert_eq!(serde_json::from_str::<Notification>(&text).unwrap(), failed);
        let waiting = Notification { event: NotifyEvent::Waiting { reason: WaitReason::Lookup },
            job_id: Some("abc-1".to_string()), fingerprint: Some("ABC".to_string()), title: None,
            drive: Some("tok0".to_string()), message: "a lookup is pending".to_string(), time: 1, plain: None };
        let text = serde_json::to_string(&waiting).unwrap();
        assert!(text.starts_with(r#"{"event":"waiting","reason":"lookup","job_id":"abc-1""#), "{text}");
        assert_eq!(serde_json::from_str::<Notification>(&text).unwrap(), waiting);
    }

    #[test]
    fn share_secret_names_are_accepted() {
        for name in SECRET_NAMES {
            assert!(is_secret_name(name), "{name}");
        }
        assert!(is_secret_name(r"share:\\nas\media"));
        for name in ["tmdb", "", r"share:\\nas", r"share:\\\media", r"share:\\nas\", r"share:\\nas\media\films", r"share:nas\media"] {
            assert!(!is_secret_name(name), "{name}");
        }
    }

    #[test]
    fn a_credential_typed_in_a_windows_console_splits_into_user_and_password() {
        let parts = Ok(("user-sentinel-7c1e", "pass-sentinel-4b9d"));
        assert_eq!(share_credential("user-sentinel-7c1e\r\npass-sentinel-4b9d"), parts);
        assert_eq!(share_credential("user-sentinel-7c1e\npass-sentinel-4b9d"), parts);
    }

    #[test]
    fn one_line_three_lines_and_an_empty_half_are_refused_without_the_value() {
        for value in [
            "",
            "user-sentinel-7c1e",
            "user-sentinel-7c1e\npass-sentinel-4b9d\nthird",
            "user-sentinel-7c1e\r\npass-sentinel-4b9d\r\n",
            "\npass-sentinel-4b9d",
            "\r\npass-sentinel-4b9d",
            "user-sentinel-7c1e\n",
            "user-sentinel-7c1e\r\n",
        ] {
            let refused = share_credential(value).unwrap_err();
            assert_eq!(refused, SHARE_VALUE_SHAPE, "{value:?}");
            assert!(!refused.contains("sentinel"), "{value:?}");
        }
    }
}
