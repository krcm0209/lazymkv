//! The IPC (inter-process communication) server (design parts 9.1 to 9.4): the serve thread that accepts each client
//! from the platform's `IpcTransport`, each client's reader thread and its writer thread behind a bounded queue
//! (design part 4.4, S52), the capped line reader, the snapshot's job list and the history pages, the host a webhook
//! secret shows, the progress gate and the engine's refusal texts (Ruling S76). The owner thread answers every request
//! (owner.rs); nothing here touches a job.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use lazymkv_core::ipc::{
    error_line, job_summary, parse_request, JobSummary, SecretState, CHECKED_VALUES, HISTORY_PAGE, LINE_TOO_LONG,
    MAX_LINE_BYTES, SECRET_NAMES,
};
use lazymkv_core::job::{reduce, Event, Failure, FailureClass, State};
use lazymkv_core::lookup::stale::civil_date;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::record::JobRecord;
use lazymkv_core::refusal::{Refusal, RefusalCode};
use lazymkv_core::review_doc::IDENTITY_ID;
use lazymkv_core::settings::{Settings, SettingsProblem};
use lazymkv_platform::{IpcTransport, SecretStore};
use serde_json::{json, Value};

use crate::owner::{spawn_part, Msg, NO_EVENT_ACTIONS};
use crate::store::{StoredFolder, StoredSessions};

/// One client's queue length; a full queue drops the client (design part 4.4, S52). Def: T26. Use: T26.
pub(crate) const CLIENT_QUEUE: usize = 256;
/// The places of a client's queue that `send_waiting` leaves free, so that a push, or the command's own reply, that
/// comes while a command's lines wait for the client still finds room (S52 as amended by W10; Ruling T3-22-a).
/// Def: T3-22. Use: T3-22.
pub(crate) const COMMAND_HEADROOM: usize = 64;
/// How often a waiting `send_waiting` looks again.
const SEND_POLL: Duration = Duration::from_millis(10);
/// How long `EngineHandle::stop` waits for the clients' writers to write what was queued, such as `shutdown`'s `ok`,
/// before it returns anyway (design parts 3.8, 9.4; Ruling W10). Def: T3-10. Use: T3-10.
pub(crate) const CLIENT_DRAIN: Duration = Duration::from_secs(2);
/// The serve thread's pause after a failed accept, before it tries again (engine.md:581 (d); Ruling W10).
/// Def: T3-10. Use: T3-10.
pub(crate) const ACCEPT_PAUSE: Duration = Duration::from_millis(100);
/// The client number of a request no connection sent; `Clients` numbers from 1, so its replies go nowhere (design part
/// 3.8). Def: T3-10. Use: T3-10.
pub(crate) const NO_CLIENT: u64 = 0;

/// How often a job may push progress (design part 9.2).
const PROGRESS_EVERY: Duration = Duration::from_secs(1);

/// `ui_quit`'s refusal to a client that is not the app (Ruling S76). Def: T26. Use: T26. Changed: the desktop app's
/// engine part, task 5.
pub(crate) const UI_QUIT_REFUSED: &str = "ui_quit is for the desktop app, after its hello";
/// The reply to a request that comes while a forced shutdown waits for its steps (design part 3.8). Def: T26.
/// Use: T26.
pub(crate) const STOPPING: &str = "the engine is stopping (design part 3.8)";

/// An `identity_search` whose name is empty or blank (sentence 21). Def: phase 3 pull request 4, Task 10.
pub(crate) fn search_needs_a_name() -> Refusal {
    Refusal::new(RefusalCode::NeedsAName, "identity_search needs a name to search for").about(IDENTITY_ID)
}

/// Sentence 4 of the failures plan: a request that would start a review worker while `most` of them still run
/// (T35-R28). Def: T35-15.
pub(crate) fn reviews_busy(most: usize) -> Refusal {
    let message = format!("the engine is working on {most} review requests already; ask again in a moment");
    Refusal::new(RefusalCode::Busy, message)
}

/// `no job <id>` (Ruling S76). Def: T26. Use: T26.
pub(crate) fn no_job(id: &str) -> Refusal {
    Refusal::new(RefusalCode::NoJob, format!("no job {id}"))
}

/// Sentence 8: a `session_action` of an ID that is not a stored session, whatever its text (phase 4 design, part 12;
/// T42-R13). Def: phase 4 pull request 2, Task 9.
pub(crate) fn no_session(id: &str) -> String {
    format!("no session {id}")
}

/// Sentence 9: a `session_action` whose action is neither `close` nor `forget`. Def: phase 4 pull request 2, Task 9.
pub(crate) fn session_action_unknown(action: &str) -> String {
    format!("session_action takes close or forget, not {action}")
}

/// Sentence 7 of the library folders plan: a `folder_action` of an ID that no entry has, whatever its text (LF-R14).
pub(crate) fn no_folder(id: &str) -> String {
    format!("no folder is remembered as {id}")
}

/// A `folder_action` whose action is not `forget`, in sentence 9's pattern (LF-R14).
pub(crate) fn folder_action_unknown(action: &str) -> String {
    format!("folder_action takes forget, not {action}")
}

/// A `cancel` of a job with no running step names its state (Ruling S76). Def: T26. Use: T26.
pub(crate) fn no_running_step(id: &str, state: &State) -> String {
    format!("job {id} has no running step: it is {}", state.as_str())
}

/// A `discard` of a job with a step running names `cancel`, which fails the job so that it can then be discarded
/// (phase 3 design, part 6.8). Def: P3-T10. Use: P3-T15, P3-T16.
pub(crate) fn discard_running(id: &str) -> Refusal {
    Refusal::new(RefusalCode::StepRunning, format!("job {id} has a step running: cancel it first"))
}

/// A `discard` whose transition could not be persisted: the job is not discarded (phase 3 design, part 6.8; design
/// part 7.3). A held or failed job keeps its state; a waiting job may end Failed, since the owner's `unpersisted`
/// feeds a waiting job whose transition was lost its failure event. Def: P3-T10. Use: P3-T15, P3-T16.
pub(crate) fn discard_not_persisted(id: &str) -> Refusal {
    Refusal::new(RefusalCode::NotSaved, format!("job {id} was not discarded: its transition could not be persisted"))
}

/// A `discard` of a job the reducer does not discard names its state (phase 3 design, part 6.8). Def: P3-T10.
/// Use: P3-T15, P3-T16.
pub(crate) fn no_discard(id: &str, state: &State) -> Refusal {
    let message = format!("job {id} is {}: only a held, failed or waiting job can be discarded", state.as_str());
    Refusal::new(RefusalCode::NotWaiting, message)
}

/// Sentence 29's refusal: a `discard` with an identity to remember, of a job that is not held (phase 4 design, part
/// 12; T43-R17). It names the job's state as `no_discard` does. Def: phase 4 pull request 3, Task 8.
pub(crate) fn not_held_to_remember(id: &str, state: &State) -> Refusal {
    let message =
        format!("job {id} is {}: only a held job can be discarded with an identity to remember", state.as_str());
    Refusal::new(RefusalCode::NothingToRemember, message)
}

/// A `discard` with an identity to remember, of a held job that has no disc fingerprint to name the remembered file
/// by. Not a numbered sentence of the plan. Def: phase 4 pull request 3, Task 8.
pub(crate) fn no_identity_to_remember(id: &str) -> Refusal {
    let message = format!("job {id} has no disc fingerprint, so nothing can be remembered for it");
    Refusal::new(RefusalCode::NothingToRemember, message)
}

/// A `cancel` during CheckSpace or Eject is refused (Ruling S76, design part 9.4). Def: T26. Use: T26.
pub(crate) fn not_cancellable(id: &str, tag: &str) -> String {
    format!("job {id} is running {tag}, which cancel does not stop (design part 9.4)")
}

/// An `approve` outside the disposition gate names the job's state (Ruling S76). Def: T26. Use: T26.
pub(crate) fn not_held(id: &str, state: &State) -> Refusal {
    Refusal::new(RefusalCode::NotWaiting, format!("job {id} is {}, not held at the disposition gate", state.as_str()))
}

/// A `review_action` whose action this version does not take (phase 3 design, part 11): `approve` and `refinalise`
/// only. Def: P3-T8, its second action T33-12. Use: P3-T12, P3-T14, P3-T16.
pub(crate) fn not_a_review_action(action: &str) -> String {
    format!("\"{action}\" is not a review action (approve, refinalise)")
}

/// A `refinalise` of a job that is not filed names its state (phase 3 design, part 7). Def: T33-12.
pub(crate) fn not_filed(id: &str, state: &State) -> Refusal {
    let message = format!("job {id} is {}: only a filed job can be filed again", state.as_str());
    Refusal::new(RefusalCode::NotWaiting, message)
}

/// A `refinalise` of a job whose rip is being checked for a re-filing, or that is queued to file again (ruling
/// T33-R15). Def: T33-12.
pub(crate) fn already_refiling(id: &str) -> Refusal {
    Refusal::new(RefusalCode::AnsweredAlready, format!("job {id} is already queued to file again"))
}

/// Sentence 21's second half: a `review_action` for a job whose approval waits while TMDb is asked for its identity's
/// record (ruling T34-R11). Def: phase 3 pull request 4, Task 11.
pub(crate) fn already_answered(id: &str) -> Refusal {
    Refusal::new(RefusalCode::AnsweredAlready, format!("job {id} is already being answered"))
}

/// A `refinalise` of a job whose retention ended on `kept_until_unix`, named as its day in UTC (ruling T33-R3).
/// Def: T33-12.
pub(crate) fn rip_deleted(id: &str, kept_until_unix: u64) -> Refusal {
    let (year, month, day) = civil_date(kept_until_unix);
    let message = format!(
        "job {id}'s rip was kept until {year:04}-{month:02}-{day:02} and is deleted: to change the job, rip the disc \
         again (rip-again)"
    );
    Refusal::new(RefusalCode::CopyGone, message)
}

/// Sentence 3 of the failures plan: a `refinalise` of a job whose rip was deleted early to make room, on `on_unix`,
/// named as its day in UTC (T35-R24). Def: T35-4.
pub(crate) fn rip_deleted_early(id: &str, on_unix: u64) -> Refusal {
    let (year, month, day) = civil_date(on_unix);
    let message = format!(
        "job {id}'s rip was deleted on {year:04}-{month:02}-{day:02} to make room for another job: to change the job, \
         rip the disc again (rip-again)"
    );
    Refusal::new(RefusalCode::CopyGone, message)
}

/// A `refinalise` of a job whose title folder `folder` holds no ripped file (ruling T33-R3). Def: T33-12.
pub(crate) fn rip_missing(id: &str, folder: &str) -> Refusal {
    let message = format!(
        "job {id}'s rip is not on the staging share ({folder} holds no ripped file): to change the job, rip the disc \
         again (rip-again)"
    );
    Refusal::new(RefusalCode::CopyGone, message)
}

/// A `refinalise` whose staging share did not answer the check, with why (ruling T33-R3). Def: T33-12.
pub(crate) fn rip_unchecked(id: &str, why: &str) -> Refusal {
    let message = format!(
        "the staging share did not answer ({why}), so the rip of job {id} could not be checked; nothing was changed"
    );
    Refusal::new(RefusalCode::FolderSilent, message)
}

/// A `refinalise` with no answer and no label (ruling T33-R2). Def: T33-12.
pub(crate) fn nothing_to_refile(id: &str) -> Refusal {
    let message = format!("job {id}: no answer was given, so there is nothing to file again");
    Refusal::new(RefusalCode::NothingChanged, message)
}

/// A `shutdown` without `force` while steps run names their jobs (Ruling S76, design part 3.8), and both ways on, the
/// one that loses no work first. Def: T26; the installer's watcher (the two ways). Use: T26.
pub(crate) fn steps_running(ids: &[String]) -> String {
    let (running, them) = if ids.len() == 1 { ("a step is", "it") } else { ("steps are", "them") };
    let ids = ids.join(", ");
    let ways = format!("stop --wait stops after {them}, stop --force cancels {them}");
    format!("{running} running for {ids}; {ways} (design part 3.8)")
}

/// A `secret_set` of a name `is_secret_name` refuses (Ruling S76). Def: T26. Use: T26.
pub(crate) fn not_a_secret(name: &str) -> String {
    format!("{name} is not a secret name (design part 9.4)")
}

/// A `check_value` of a name `is_checked_value` refuses. The name is not said again: somebody may have put the value in
/// its place. Def: the desktop app's engine part, task 12. Use: the same.
pub(crate) fn not_a_checked_value() -> String {
    let names = CHECKED_VALUES.join(", ");
    format!(r"no value of that name can be checked; the names are {names} and share:\\server\share")
}

/// The answer to a `cancel` whose failure transition could not be persisted (S78 as amended at review round 1, V1,
/// RR1-4): the job keeps its persisted state until a restart resumes it. Def: PR #6 review (V1). Use: owner.rs.
pub(crate) fn cancel_not_persisted(id: &str) -> String {
    format!("the step of {id} was cancelled, but its failure could not be persisted; a restart resumes it")
}

/// A `settings_set` whose result has problems (Ruling S76). Def: T26. Use: T26.
pub(crate) fn settings_refused(count: usize) -> String {
    format!("settings_set refused: {count} problems")
}

/// A `retry` of a job that is neither failed with a class Retry takes nor waiting (design part 9.4). Def: T26.
/// Use: T26.
pub(crate) fn no_retry(id: &str, state: &State) -> String {
    format!("job {id} is {}; retry takes a failed or waiting job that can run again (design part 9.4)", state.as_str())
}

/// A `retry` of a job that failed on a read error in its disc phase while its disc is in no drive (PU5-R12): the disc
/// put in again resumes the job, so there is nothing to retry before that. It answers the request, and job.log gets it
/// for a Retry that waited for the token until the disc was out. Def: PU5-T7. Use: owner.rs.
pub(crate) fn waits_for_its_disc(id: &str) -> String {
    format!("job {id} waits for its disc; put it in again and it goes on by itself")
}

/// A `rip_again` of a job still in its disc phase (design part 9.4). Def: T26. Use: T26.
pub(crate) fn no_rip_again(id: &str, state: &State) -> Refusal {
    let message =
        format!("job {id} is {}; rip_again takes a job past its disc phase (design part 9.4)", state.as_str());
    Refusal::new(RefusalCode::StepRunning, message)
}

/// An approval whose job cannot take the library folder it began without, for `made`, the problem that the folder makes
/// (`Owner::take_missing_folder`). Def: the review page's answers, task 1.
pub(crate) fn folder_not_taken(made: SettingsProblem) -> Refusal {
    Refusal::new(RefusalCode::LibraryFolder, made.problem)
}

/// The problem the snapshot adds while `staging_root` is unset (Ruling S77). Def: T26. Use: T26.
pub(crate) fn staging_unset() -> SettingsProblem {
    SettingsProblem {
        key: "staging_root".to_string(),
        problem: "staging_root is unset: the engine starts no job until it is set (design part 9.4)".to_string(),
    }
}

/// The tag of the action a worker's list runs as the job's step: the last that reports an event, else the last
/// (design part 5.2, PF-6). Def: T26. Use: T26.
pub(crate) fn main_tag(tags: &[String]) -> String {
    tags.iter()
        .rev()
        .find(|tag| !NO_EVENT_ACTIONS.contains(&tag.as_str()))
        .or_else(|| tags.last())
        .cloned()
        .unwrap_or_default()
}

/// The failure `cancel` feeds for the step `tag` running in `state`, class Unknown (design part 9.4's table, R-A7):
/// Fingerprint, RunScan, Plan, RipTitle, VerifyFile in Ripping (as TitleRipFailed), Probe, Decide with its subtitle
/// evidence, Remux, VerifyFile in Remuxing and File each give their step's failure; any other action the failure of
/// the step its state runs. CopyDisc, EmptyCopyDirectory and any step in Copying give CopyFailed, never as a second
/// read failure, so a cancelled copy fails with the disc left in (T36-R22). Any step in Extracting (ExtractTitle,
/// VerifyFile, EmptyTitleDirectory, CheckSpace) gives ExtractFailed, the only failure Extracting takes (T36-R22).
/// Def: T26; T36-10 adds Extracting. Use: T26.
pub(crate) fn cancel_event(tag: &str, state: &State) -> Event {
    let failure = Failure { class: FailureClass::Unknown, output: None };
    match (tag, state) {
        ("Fingerprint", _) | (_, State::Detected) => Event::FingerprintFailed { failure },
        ("RunScan", _) | (_, State::Fingerprinted) => Event::ScanFailed { failure },
        ("Plan", _) | (_, State::Scanned) => Event::PlanFailed { failure },
        ("RipTitle" | "EmptyTitleDirectory" | "VerifyFile", State::Ripping) => Event::TitleRipFailed { failure },
        ("CopyDisc" | "EmptyCopyDirectory", _) | (_, State::Copying) => Event::CopyFailed { failure, second: false },
        (_, State::Extracting) => Event::ExtractFailed { failure },
        ("Probe", _) => Event::ProbeFailed { failure },
        ("ExtractSubtitleEvidence" | "Decide", _) | (_, State::Inspecting | State::Decided { .. }) => {
            Event::DecisionFailed { failure }
        }
        ("VerifyFile", State::Remuxing) => Event::FileVerifyFailed { failure },
        ("Remux" | "DeletePartialFile", _) | (_, State::Remuxing) => Event::RemuxFailed { failure },
        (_, State::Ripping) => Event::TitleRipFailed { failure },
        _ => Event::FileFailed { failure },
    }
}

/// The failure a step `tag` that ended with no event of its own feeds in `state`, so its job leaves the working state
/// it would otherwise keep with no step (design part 5.2; the final review's I2, amended at review round 1, V11,
/// RR1-12): EjectFailed for an Eject, else `cancel_event`'s row, when the reducer takes it in `state`; otherwise
/// ShareLost for a CheckSpace whose state takes no failure row (Planned); None when the state takes neither. A
/// CheckSpace in Decided gets `cancel_event`'s DecisionFailed, so it fails as Unknown and frees the file-phase slot.
/// With the tag "" it is the failure row of the state itself, which a transition that could not be persisted feeds
/// (review round 1, V1). Def: PR #6 review (V11). Use: owner.rs.
pub(crate) fn failure_event(tag: &str, state: &State) -> Option<Event> {
    let failed = if tag == "Eject" { Event::EjectFailed } else { cancel_event(tag, state) };
    if reduce(state, &failed).is_ok() {
        return Some(failed);
    }
    (tag == "CheckSpace" && reduce(state, &Event::ShareLost).is_ok()).then_some(Event::ShareLost)
}

/// Locks `mutex`, ignoring a poison a panicked thread left.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every connected client's writer thread (design part 9.2): each client's lines go through a queue of
/// `CLIENT_QUEUE` lines that its own thread drains into its writer, so a slow client never slows the engine. A client
/// whose queue is full, or whose writer failed, is dropped (design part 4.4, S52), except that the `command` relay's
/// lines wait for room (`send_waiting`, Rulings W10, T3-22-a). Def: T26. Use: T26.
pub(crate) struct Clients {
    /// Each client's queue, by client number.
    queues: Mutex<BTreeMap<u64, Queue>>,
    /// The next client number.
    next: AtomicU64,
    /// How many writer threads `add` started that have not yet ended and dropped their writer, and the signal each
    /// gives as it ends (`drain`).
    writers: Arc<(Mutex<usize>, Condvar)>,
}

/// One client's queue: the sender its writer thread drains, and how many lines the client holds, queued or being
/// written (Ruling T3-22-a). One is added before every `try_send` and taken back when it fails; the writer thread takes
/// one after each write and stores 0 when it ends, so a `send_waiting` waiting on a writer that ended tries again and
/// finds it gone.
struct Queue {
    sender: SyncSender<String>,
    queued: Arc<AtomicUsize>,
}

impl Queue {
    /// `try_send` of `line`, counted in `queued`.
    fn try_send(&self, line: String) -> Result<(), TrySendError<String>> {
        self.queued.fetch_add(1, Ordering::SeqCst);
        let sent = self.sender.try_send(line);
        if sent.is_err() {
            take_one(&self.queued);
        }
        sent
    }
}

/// Takes one from `queued`, never below 0: the writer's `store(0)` at its end may come between a sender's add and its
/// take-back.
fn take_one(queued: &AtomicUsize) {
    let _ = queued.try_update(Ordering::SeqCst, Ordering::SeqCst, |count| count.checked_sub(1));
}

/// A writer thread's first local: dropped last, after the writer, it counts the thread out of `Clients::writers` and
/// wakes `drain`.
struct WriterDone(Arc<(Mutex<usize>, Condvar)>);

impl Drop for WriterDone {
    fn drop(&mut self) {
        let (count, ended) = &*self.0;
        *lock(count) -= 1;
        ended.notify_all();
    }
}

impl Clients {
    /// No client (design part 9.2). Def: T26. Use: T26.
    pub(crate) fn new() -> Clients {
        Clients {
            queues: Mutex::new(BTreeMap::new()),
            next: AtomicU64::new(1),
            writers: Arc::new((Mutex::new(0), Condvar::new())),
        }
    }

    /// Adds a client writing to `writer`, with a thread that drains its queue (`sync_channel(CLIENT_QUEUE)`), each
    /// line written with its newline in one write. The thread ends when the writer fails or the client is closed and
    /// its queue drained; `drain` counts it until then. The client's count of queued lines starts at 0 (Ruling
    /// T3-22-a). Def: T26, T3-22. Use: T26, T3-22.
    pub(crate) fn add(&self, writer: Box<dyn Write + Send>) -> u64 {
        let (sender, lines) = sync_channel::<String>(CLIENT_QUEUE);
        let queued = Arc::new(AtomicUsize::new(0));
        let client = self.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.queues).insert(client, Queue { sender, queued: Arc::clone(&queued) });
        *lock(&self.writers.0) += 1;
        let writers = Arc::clone(&self.writers);
        thread::spawn(move || {
            // Declared before `writer`, so it drops after it: the count falls once the connection is closed.
            let _done = WriterDone(writers);
            let mut writer = writer;
            for line in lines {
                let written = writer.write_all(format!("{line}\n").as_bytes()).and_then(|()| writer.flush());
                take_one(&queued);
                if written.is_err() {
                    break;
                }
            }
            queued.store(0, Ordering::SeqCst);
        });
        client
    }

    /// Queues `line` for `client` with `try_send`; a full queue, or a writer that ended, drops the client (S52).
    /// Def: T26. Use: T26.
    pub(crate) fn send(&self, client: u64, line: String) {
        let mut queues = lock(&self.queues);
        if queues.get(&client).is_some_and(|queue| queue.try_send(line).is_err()) {
            queues.remove(&client);
        }
    }

    /// Queues `line` for `client` once its queue holds fewer than `CLIENT_QUEUE - COMMAND_HEADROOM` lines, waiting
    /// for that outside the lock; false once the client is gone (closed, dropped by S52, or its writer ended). Only
    /// the relay's `command_output` lines take this path; every other line keeps S52's drop (Rulings W10, T3-22-a).
    /// Def: T3-22. Use: T3-22.
    pub(crate) fn send_waiting(&self, client: u64, line: String) -> bool {
        let mut line = line;
        loop {
            {
                let mut queues = lock(&self.queues);
                let Some(queue) = queues.get(&client) else {
                    return false;
                };
                if queue.queued.load(Ordering::SeqCst) < CLIENT_QUEUE - COMMAND_HEADROOM {
                    match queue.try_send(line) {
                        Ok(()) => return true,
                        Err(TrySendError::Full(back)) => line = back,
                        Err(TrySendError::Disconnected(_)) => {
                            queues.remove(&client);
                            return false;
                        }
                    }
                }
            }
            thread::sleep(SEND_POLL);
        }
    }

    /// `send` of `line` to every client (design part 9.2). Def: T26. Use: T26.
    pub(crate) fn broadcast(&self, line: &str) {
        lock(&self.queues).retain(|_, queue| queue.try_send(line.to_string()).is_ok());
    }

    /// The clients connected now (design part 9.2). Def: T26. Use: T26.
    pub(crate) fn count(&self) -> usize {
        lock(&self.queues).len()
    }

    /// Whether `client` is still connected. One that was dropped because it takes no lines is not, although the owner
    /// gets its `Msg::Gone` only when it lets go of the connection itself. Def and use: the installer's watcher, task
    /// 4.
    pub(crate) fn has(&self, client: u64) -> bool {
        lock(&self.queues).contains_key(&client)
    }

    /// Closes `client`: its thread writes what is queued, then ends and drops its writer, which ends the connection
    /// (design part 9.1). Def: T26. Use: T26.
    pub(crate) fn close(&self, client: u64) {
        lock(&self.queues).remove(&client);
    }

    /// Queues `last` for `client` and closes it under one lock, so no other thread's line comes after it. A full queue
    /// loses the line, as `send` does. Def: the desktop app's engine part, task 3. Use: the same.
    pub(crate) fn close_after(&self, client: u64, last: String) {
        if let Some(queue) = lock(&self.queues).remove(&client) {
            let _ = queue.try_send(last);
        }
    }

    /// `close` of every client, at shutdown (design part 3.8). Def: T26. Use: T26.
    pub(crate) fn close_all(&self) {
        lock(&self.queues).clear();
    }

    /// `close_after` of every client, all under one lock. Def: the desktop app's engine part, task 3. Use: the same.
    pub(crate) fn close_all_after(&self, last: &str) {
        for queue in std::mem::take(&mut *lock(&self.queues)).into_values() {
            let _ = queue.try_send(last.to_string());
        }
    }

    /// Waits until every writer thread `add` started has ended and dropped its writer, at most `bound`; true when all
    /// have (design parts 3.8, 9.1). Def: T3-10. Use: T3-10.
    pub(crate) fn drain(&self, bound: Duration) -> bool {
        let (count, ended) = &*self.writers;
        let (count, _) = ended
            .wait_timeout_while(lock(count), bound, |count| *count > 0)
            .unwrap_or_else(PoisonError::into_inner);
        *count == 0
    }
}

/// At most one progress push a second per job (design part 9.2). Def: T26. Use: T26.
pub(crate) struct ProgressGate {
    /// When each job's last progress push was let through.
    last: BTreeMap<String, Instant>,
}

impl ProgressGate {
    /// No job pushed yet (design part 9.2). Def: T26. Use: T26.
    pub(crate) fn new() -> ProgressGate {
        ProgressGate { last: BTreeMap::new() }
    }

    /// True, and remembered, when `job` pushed no progress in the second before `now` (design part 9.2). Def: T26.
    /// Use: T26.
    pub(crate) fn admit(&mut self, job: &str, now: Instant) -> bool {
        let quiet = self.last.get(job).is_none_or(|last| now.saturating_duration_since(*last) >= PROGRESS_EVERY);
        if quiet {
            self.last.insert(job.to_string(), now);
        }
        quiet
    }
}

/// Reads one line of at most `cap` bytes before its newline; Ok(None) at end of stream, Ok(Some(Err(()))) when longer.
/// A longer line is reported once `cap + 1` bytes of it are read, without reading the rest (design part 9.1). The
/// newline, and a carriage return before it, are not part of the line; bytes that are not UTF-8 are replaced. A last
/// line without a newline is still a line. Def: T26. Use: T26.
pub(crate) fn read_line_capped(reader: &mut dyn BufRead, cap: usize) -> io::Result<Option<Result<String, ()>>> {
    let mut line = Vec::new();
    loop {
        let available = match reader.fill_buf() {
            Ok(available) => available,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if available.is_empty() {
            if line.is_empty() {
                return Ok(None);
            }
            return Ok(Some(Ok(text_of(line))));
        }
        let end = available.iter().position(|&byte| byte == b'\n');
        let take = end.unwrap_or(available.len());
        if line.len() + take > cap {
            let room = cap + 1 - line.len();
            reader.consume(room);
            return Ok(Some(Err(())));
        }
        line.extend_from_slice(&available[..take]);
        match end {
            Some(end) => {
                reader.consume(end + 1);
                return Ok(Some(Ok(text_of(line))));
            }
            None => reader.consume(take),
        }
    }
}

/// A line's text without a trailing carriage return, with any byte that is not UTF-8 replaced.
fn text_of(mut line: Vec<u8>) -> String {
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    String::from_utf8_lossy(&line).into_owned()
}

/// The host of a webhook URL, without scheme, user, port or path (design part 9.2). None for a value that is not an
/// http or https URL with a host (`webhook_target`'s reading). Def: T26. Use: T26.
pub(crate) fn secret_host(url: &str) -> Option<String> {
    lazymkv_clients::webhook_target(url).map(|target| target.host)
}

/// Whether a job is finished: filed, failed or discarded (design part 9.2).
fn finished(record: &JobRecord) -> bool {
    matches!(record.state, State::Filed | State::Failed { .. } | State::Discarded)
}

/// The finished jobs, most recently updated first, by (updated_unix, id) descending.
fn finished_newest_first(jobs: &[JobRecord]) -> Vec<&JobRecord> {
    let mut done: Vec<&JobRecord> = jobs.iter().filter(|record| finished(record)).collect();
    done.sort_by(|a, b| (b.updated_unix, &b.id).cmp(&(a.updated_unix, &a.id)));
    done
}

/// `job_summary` of `record`, marked `struggling` when its job is among `struggling`, the owner thread's marks
/// (T35-R12). Def: T35-9. Use: T35-9.
fn summary_of(record: &JobRecord, struggling: &BTreeSet<String>) -> JobSummary {
    JobSummary { struggling: struggling.contains(&record.id), ..job_summary(record) }
}

/// The `sessions` answer (phase 4 design, part 12; T42-R12): one row for each session that read, by show and season,
/// then one row `{"id", "error"}` for each file that did not (T42-R11), sorted by ID. A row's keys are `id`,
/// `show_id`, `show`, `season`, `episodes` (the numbers taken, in order), `count` (TMDb's episode count, or null),
/// `discs` (how many) and `closed`; no fingerprint is in it. `show` is the title of the newest job, by (updated_unix,
/// id) as `history` orders them, whose plan names the TV show, or null: no title is stored in a session file.
/// Def: phase 4 pull request 2, Task 9. Use: `Owner::sessions`.
pub(crate) fn session_rows(stored: &StoredSessions, jobs: &[JobRecord]) -> Value {
    let show_of = |show_id: i64| -> Value {
        let show = Some(TmdbIdentity { kind: TmdbKind::Tv, id: show_id });
        let newest = jobs
            .iter()
            .filter(|record| record.plan.as_ref().is_some_and(|plan| plan.identity.tmdb == show))
            .max_by(|a, b| (a.updated_unix, &a.id).cmp(&(b.updated_unix, &b.id)));
        newest.and_then(|record| record.plan.as_ref()?.identity.title.clone()).map_or(Value::Null, Value::from)
    };
    let mut rows: Vec<Value> = stored
        .sessions
        .iter()
        .map(|session| {
            let episodes: Vec<u32> = session.assigned.iter().map(|entry| entry.episode).collect();
            json!({
                "id": session.file_name().trim_end_matches(".json"),
                "show_id": session.show_id,
                "show": show_of(session.show_id),
                "season": session.season,
                "episodes": episodes,
                "count": session.episode_count,
                "discs": session.discs.len(),
                "closed": session.closed,
            })
        })
        .collect();
    let mut unreadable: Vec<&(String, String)> = stored.unreadable.iter().collect();
    unreadable.sort();
    rows.extend(unreadable.into_iter().map(|(id, error)| json!({"id": id, "error": error})));
    Value::Array(rows)
}

/// The `folders` answer (LF-R14): one row for each entry that counts under `settings`, by title, then ID. A row's keys
/// are `id`, `kind`, `title` and `folder`, which is null for the namer's own.
pub(crate) fn folder_rows(entries: &[StoredFolder], settings: &Settings) -> Value {
    let mut counting: Vec<&StoredFolder> = entries.iter().filter(|entry| entry.counts(settings)).collect();
    counting.sort_by_key(|entry| (entry.title.as_str(), entry.id()));
    let row = |entry: &StoredFolder| {
        json!({"id": entry.id(), "kind": entry.kind, "title": entry.title, "folder": entry.folder})
    };
    counting.into_iter().map(row).collect()
}

/// The snapshot's jobs: every unfinished job by (created_unix, id), then the 50 most recently finished by
/// (updated_unix, id) descending (design part 9.2), each marked when it is among `struggling` (T35-R12). Def: T26.
/// Use: T26, T35-9.
pub(crate) fn snapshot_jobs(jobs: &[JobRecord], struggling: &BTreeSet<String>) -> Vec<JobSummary> {
    let mut open: Vec<&JobRecord> = jobs.iter().filter(|record| !finished(record)).collect();
    open.sort_by(|a, b| (a.created_unix, &a.id).cmp(&(b.created_unix, &b.id)));
    let done = finished_newest_first(jobs);
    open.into_iter().chain(done.into_iter().take(HISTORY_PAGE)).map(|record| summary_of(record, struggling)).collect()
}

/// The finished jobs after `before` in that descending order, at most HISTORY_PAGE, each marked when it is among
/// `struggling` (T35-R12); Err("no job <id>"). Def: T26. Use: T26, T35-9.
pub(crate) fn history_page(
    jobs: &[JobRecord],
    struggling: &BTreeSet<String>,
    before: Option<&str>,
) -> Result<Vec<JobSummary>, Refusal> {
    let after = match before {
        None => None,
        Some(id) => {
            let record = jobs.iter().find(|record| record.id == id).ok_or_else(|| no_job(id))?;
            Some((record.updated_unix, record.id.as_str()))
        }
    };
    let page = finished_newest_first(jobs)
        .into_iter()
        .filter(|record| after.is_none_or(|after| (record.updated_unix, record.id.as_str()) < after))
        .take(HISTORY_PAGE)
        .map(|record| summary_of(record, struggling))
        .collect();
    Ok(page)
}

/// The snapshot's secrets (Ruling S77): every `SECRET_NAMES` entry, set or not, and each share name in `shares`; a
/// webhook URL that is set shows only its host, and no value is ever read out. Def: T26. Use: T26.
pub(crate) fn secret_states(secrets: &dyn SecretStore, shares: &BTreeSet<String>) -> BTreeMap<String, SecretState> {
    let names = SECRET_NAMES.iter().map(|name| name.to_string()).chain(shares.iter().cloned());
    names
        .map(|name| {
            let value = secrets.get(&name);
            let host = value.as_deref().filter(|_| lazymkv_core::ipc::WEBHOOK_SECRETS.contains(&name.as_str())).and_then(secret_host);
            (name, SecretState { set: value.is_some(), host })
        })
        .collect()
}

/// The serve thread (design part 4.4; engine.md:581 (d); Ruling W10): each stream `transport` accepts goes to the
/// owner as `Msg::Connect`. A failed accept is read by its kind: `BrokenPipe`, a closed transport, ends the thread;
/// `ConnectionAborted`, a client gone before its check, is passed over at once with no line; `PermissionDenied`, a
/// refused client, is logged as `refused a pipe client: <error>` and the next accept follows at once; any other kind
/// is logged as `the pipe could not accept a client: <error>` and the next accept follows after `ACCEPT_PAUSE`. The
/// thread also ends when the owner is gone, or when a stream comes after `stop` was raised: `EngineHandle::stop` raises
/// it, then closes the transport. When it panics the engine ends (`spawn_part`). Def: T26, T3-10. Use: T26, T3-10.
pub(crate) fn spawn_serve(
    transport: Arc<dyn IpcTransport>,
    stop: Arc<AtomicBool>,
    owner: Sender<Msg>,
) -> JoinHandle<()> {
    spawn_part("the clients' thread", owner.clone(), move || loop {
        match transport.accept() {
            Ok(stream) => {
                if stop.load(Ordering::SeqCst) || owner.send(Msg::Connect(stream)).is_err() {
                    break;
                }
            }
            Err(error) => {
                let (line, pause) = match error.kind() {
                    io::ErrorKind::BrokenPipe => break,
                    io::ErrorKind::ConnectionAborted => continue,
                    io::ErrorKind::PermissionDenied => (format!("refused a pipe client: {error}"), None),
                    _ => (format!("the pipe could not accept a client: {error}"), Some(ACCEPT_PAUSE)),
                };
                if owner.send(Msg::Log(line)).is_err() {
                    break;
                }
                if let Some(pause) = pause {
                    thread::sleep(pause);
                }
            }
        }
    })
}

/// A client's reader thread (design part 9.1): each line of at most `MAX_LINE_BYTES` that `parse_request` reads goes
/// to the owner as `Msg::Request`; a line it refuses gets its error reply at once. A longer line gets the error reply
/// `LINE_TOO_LONG` with no id, and the client is dropped. An empty line is skipped. When the client goes away, its
/// connection is closed and the owner gets `Msg::Gone`, so a command the client runs is killed (Ruling T3-22-c).
/// Def: T26, T3-22. Use: T26, T3-22.
pub(crate) fn spawn_reader(client: u64, reader: Box<dyn BufRead + Send>, clients: Arc<Clients>, owner: Sender<Msg>) {
    thread::spawn(move || {
        let mut reader = reader;
        loop {
            match read_line_capped(&mut *reader, MAX_LINE_BYTES) {
                Ok(None) | Err(_) => break,
                Ok(Some(Err(()))) => {
                    clients.send(client, error_line(None, LINE_TOO_LONG));
                    break;
                }
                Ok(Some(Ok(line))) if line.trim().is_empty() => {}
                Ok(Some(Ok(line))) => match parse_request(&line) {
                    Err(reply) => clients.send(client, reply),
                    Ok((id, request)) => {
                        if owner.send(Msg::Request { client, id, request }).is_err() {
                            break;
                        }
                    }
                },
            }
        }
        clients.close(client);
        // An owner that is gone runs no command.
        let _ = owner.send(Msg::Gone { client });
    });
}

/// The held client writer that this module's tests and relay.rs's share (PR #14 review round 1 (R19)).
#[cfg(test)]
pub(crate) mod held_writer {
    use std::io::{self, Write};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    use crate::testkit::ci_factor;

    /// A writer that blocks until its gate opens, then keeps every byte.
    pub(crate) struct Held(pub(crate) Arc<(Mutex<bool>, Condvar)>, pub(crate) Arc<Mutex<Vec<u8>>>);
    impl Write for Held {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let (lock, cv) = &*self.0;
            let mut open = lock.lock().unwrap();
            while !*open { open = cv.wait(open).unwrap(); }
            self.1.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }

    /// Opens `gate`, so every `Held` on it writes.
    pub(crate) fn open(gate: &Arc<(Mutex<bool>, Condvar)>) {
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
    }

    /// The first `count` lines `kept` holds once it holds them (10 s cap, times `ci_factor`; Ruling PF3-S21-22-1).
    pub(crate) fn lines_of(kept: &Arc<Mutex<Vec<u8>>>, count: usize) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(10) * ci_factor();
        loop {
            let text = String::from_utf8(kept.lock().unwrap().clone()).unwrap();
            if text.lines().count() >= count { return text.lines().take(count).map(str::to_string).collect(); }
            assert!(Instant::now() < deadline, "the writer holds {} lines", text.lines().count());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::held_writer::{lines_of, open, Held};
    use super::*;
    use crate::owner::Msg;
    use crate::testkit::ci_factor;
    use lazymkv_core::plan::tv::{AssignedEpisode, SeasonSession};
    use lazymkv_platform::fakes::MemoryIpc;
    use lazymkv_platform::{IpcStream, IpcTransport};
    use std::collections::VecDeque;
    use std::io::{self, Write};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    /// The refusal of a plain stop names both ways on, and speaks of one step or of several.
    #[test]
    fn a_refused_stop_names_the_way_that_loses_no_work_first() {
        assert_eq!(
            steps_running(&["a-1".to_string()]),
            "a step is running for a-1; stop --wait stops after it, stop --force cancels it (design part 3.8)"
        );
        assert_eq!(
            steps_running(&["a-1".to_string(), "b-1".to_string()]),
            "steps are running for a-1, b-1; stop --wait stops after them, stop --force cancels them (design part 3.8)"
        );
    }

    /// A writer that blocks on its first write until released.
    struct Stuck(Arc<(Mutex<bool>, Condvar)>);
    impl Write for Stuck {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let (lock, cv) = &*self.0;
            let mut open = lock.lock().unwrap();
            while !*open { open = cv.wait(open).unwrap(); }
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }

    /// A writer that counts the lines it takes, by their newline bytes (PF-9).
    struct Counting(Arc<AtomicUsize>);
    impl Write for Counting {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.fetch_add(buf.iter().filter(|&&byte| byte == b'\n').count(), Ordering::SeqCst);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }

    /// A writer that takes 100 ms per write and counts the lines it took.
    struct Slow(Arc<AtomicUsize>);
    impl Write for Slow {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            std::thread::sleep(Duration::from_millis(100));
            self.0.fetch_add(buf.iter().filter(|&&byte| byte == b'\n').count(), Ordering::SeqCst);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }

    /// A transport that returns its scripted results in order, then BrokenPipe as a closed transport does, and notes
    /// when each accept ran.
    struct Scripted { results: Mutex<VecDeque<io::Result<IpcStream>>>, calls: Mutex<Vec<Instant>> }
    impl IpcTransport for Scripted {
        fn accept(&self) -> io::Result<IpcStream> {
            self.calls.lock().unwrap().push(Instant::now());
            let next = self.results.lock().unwrap().pop_front();
            next.unwrap_or_else(|| Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed")))
        }
        fn close(&self) {}
    }

    fn stream() -> io::Result<IpcStream> {
        Ok(IpcStream { reader: Box::new(io::Cursor::new(Vec::new())), writer: Box::new(io::sink()) })
    }

    /// Runs the serve thread over `results` to its end; returns what it sent the owner and when each accept ran.
    fn serve(results: Vec<io::Result<IpcStream>>) -> (Vec<Msg>, Vec<Instant>) {
        let transport = Arc::new(Scripted { results: Mutex::new(results.into()), calls: Mutex::new(Vec::new()) });
        let (owner, inbox) = channel();
        spawn_serve(Arc::clone(&transport) as _, Arc::new(AtomicBool::new(false)), owner).join().unwrap();
        let calls = transport.calls.lock().unwrap().clone();
        (inbox.try_iter().collect(), calls)
    }

    #[test]
    fn a_refused_client_is_logged_and_the_serve_thread_goes_on() {
        let refused = io::Error::new(io::ErrorKind::PermissionDenied, "process 4242: its token is not elevated");
        let (sent, _) = serve(vec![Err(refused), stream()]);
        let expected = "refused a pipe client: process 4242: its token is not elevated";
        assert!(matches!(&sent[..], [Msg::Log(line), Msg::Connect(_)] if line == expected));
    }

    #[test]
    fn a_failed_accept_is_logged_paused_and_retried() {
        let (sent, calls) = serve(vec![Err(io::Error::other("the pipe broke")), stream()]);
        let expected = "the pipe could not accept a client: the pipe broke";
        assert!(matches!(&sent[..], [Msg::Log(line), Msg::Connect(_)] if line == expected));
        assert!(calls[1] - calls[0] >= ACCEPT_PAUSE);
    }

    /// Ruling PF3-S10-12-4: ten clients gone before their check, then one that stays. A paused retry would take at
    /// least ten `ACCEPT_PAUSE`s; the bound of five leaves room for a loaded runner's hiccup.
    #[test]
    fn a_client_gone_before_its_check_is_passed_over_without_a_line() {
        let gone = || Err(io::Error::new(io::ErrorKind::ConnectionAborted, "the client left before its check"));
        let mut results: Vec<io::Result<IpcStream>> = (0..10).map(|_| gone()).collect();
        results.push(stream());
        let (sent, calls) = serve(results);
        assert!(!sent.iter().any(|message| matches!(message, Msg::Log(_))));
        assert!(matches!(&sent[..], [Msg::Connect(_)]));
        assert!(calls[10] - calls[0] < ACCEPT_PAUSE * 5, "{:?}", calls[10] - calls[0]);
    }

    #[test]
    fn a_closed_transport_ends_the_serve_thread() {
        let (ipc, _connector) = MemoryIpc::new();
        let ipc = Arc::new(ipc);
        let (owner, _inbox) = channel();
        let serve = spawn_serve(Arc::clone(&ipc) as _, Arc::new(AtomicBool::new(false)), owner);
        std::thread::sleep(Duration::from_millis(50));
        ipc.close();
        let (done, ended) = channel();
        std::thread::spawn(move || {
            let _ = done.send(serve.join().is_ok());
        });
        assert_eq!(ended.recv_timeout(Duration::from_secs(5)), Ok(true));
    }

    /// WR-R8: the engine would run on and let nobody in.
    #[test]
    fn a_serve_thread_that_fails_tells_the_owner() {
        struct Failing;
        impl IpcTransport for Failing {
            fn accept(&self) -> io::Result<IpcStream> {
                panic!("the transport of a test fails")
            }
            fn close(&self) {}
        }
        let (owner, inbox) = channel();
        let serve = spawn_serve(Arc::new(Failing), Arc::new(AtomicBool::new(false)), owner);
        assert!(serve.join().is_err());
        let sent: Vec<Msg> = inbox.try_iter().collect();
        assert!(matches!(&sent[..], [Msg::PartFailed("the clients' thread")]));
    }

    /// PR #14 review round 1 (R54): `take_one` takes one while the count is above 0 and leaves 0 alone.
    #[test]
    fn take_one_takes_one_and_never_goes_below_zero() {
        let queued = AtomicUsize::new(2);
        let reads: Vec<usize> = (0..3)
            .map(|_| {
                take_one(&queued);
                queued.load(Ordering::SeqCst)
            })
            .collect();
        assert_eq!(reads, [1, 0, 0]);
    }

    #[test]
    fn drain_returns_once_every_closed_clients_queued_lines_are_written() {
        let taken = Arc::new(AtomicUsize::new(0));
        let clients = Clients::new();
        let client = clients.add(Box::new(Slow(taken.clone())));
        for n in 0..3 { clients.send(client, format!("{{\"n\":{n}}}")); }
        clients.close_all();
        assert!(clients.drain(Duration::from_secs(5)));
        assert_eq!(taken.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn drain_gives_up_at_its_bound_for_a_client_that_never_reads() {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let clients = Clients::new();
        let client = clients.add(Box::new(Stuck(gate.clone())));
        clients.send(client, "{}".to_string());
        clients.close_all();
        let started = Instant::now();
        assert!(!clients.drain(Duration::from_millis(300)));
        let spent = started.elapsed();
        assert!(spent >= Duration::from_millis(300) && spent < Duration::from_secs(2), "{spent:?}");
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
    }

    #[test]
    fn a_client_that_falls_behind_is_dropped_without_slowing_the_engine() {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let taken = Arc::new(AtomicUsize::new(0));
        let clients = Clients::new();
        clients.add(Box::new(Stuck(gate.clone())));
        clients.add(Box::new(Counting(taken.clone())));
        let mut spent = Duration::ZERO;
        let mut broadcast = |n: usize| {
            let started = Instant::now();
            clients.broadcast(&format!("{{\"n\":{n}}}"));
            spent += started.elapsed();
        };
        for n in 0..CLIENT_QUEUE { broadcast(n); }
        let deadline = Instant::now() + Duration::from_secs(10);
        while taken.load(Ordering::SeqCst) < CLIENT_QUEUE {
            assert!(Instant::now() < deadline, "the counting client took {} lines", taken.load(Ordering::SeqCst));
            std::thread::sleep(Duration::from_millis(5));
        }
        for n in CLIENT_QUEUE..(CLIENT_QUEUE + 10) { broadcast(n); }
        assert!(spent < Duration::from_secs(1));
        assert_eq!(clients.count(), 1);
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
    }

    /// How many lines `client`'s queue holds by `Clients`' count (Ruling T3-22-a); 0 for a client that is gone.
    fn queued(clients: &Clients, client: u64) -> usize {
        lock(&clients.queues).get(&client).map_or(0, |queue| queue.queued.load(Ordering::SeqCst))
    }

    /// A client whose writer is held, and a thread sending it 300 numbered lines through `send_waiting`; the thread
    /// gives true when every send did. It returns once the client's queue holds `CLIENT_QUEUE - COMMAND_HEADROOM`
    /// lines, where `send_waiting` waits (10 s cap, times `ci_factor`; Ruling PF3-S21-22-1).
    fn burst() -> (Arc<Clients>, u64, Arc<(Mutex<bool>, Condvar)>, Arc<Mutex<Vec<u8>>>, std::thread::JoinHandle<bool>) {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let kept = Arc::new(Mutex::new(Vec::new()));
        let clients = Arc::new(Clients::new());
        let client = clients.add(Box::new(Held(gate.clone(), kept.clone())));
        let sender = {
            let clients = Arc::clone(&clients);
            std::thread::spawn(move || (0..300).all(|n| clients.send_waiting(client, format!("{{\"n\":{n}}}"))))
        };
        let mark = CLIENT_QUEUE - COMMAND_HEADROOM;
        let deadline = Instant::now() + Duration::from_secs(10) * ci_factor();
        while queued(&clients, client) != mark {
            let held = queued(&clients, client);
            assert!(Instant::now() < deadline, "the client's queue holds {held} lines, not {mark}");
            std::thread::sleep(Duration::from_millis(5));
        }
        (clients, client, gate, kept, sender)
    }

    #[test]
    fn send_waiting_waits_for_room_and_keeps_every_line_in_order() {
        let (clients, _, gate, kept, sender) = burst();
        assert!(!sender.is_finished(), "send_waiting returned while the client's queue had no room");
        assert_eq!(clients.count(), 1);
        open(&gate);
        assert!(sender.join().unwrap());
        assert_eq!(lines_of(&kept, 300), (0..300).map(|n| format!("{{\"n\":{n}}}")).collect::<Vec<_>>());
    }

    #[test]
    fn a_broadcast_during_a_command_burst_keeps_the_requesting_client() {
        let (clients, _, gate, kept, sender) = burst();
        clients.broadcast("{\"push\":1}");
        assert_eq!(clients.count(), 1, "the broadcast dropped the client whose command waits");
        open(&gate);
        assert!(sender.join().unwrap());
        assert!(lines_of(&kept, 301).contains(&"{\"push\":1}".to_string()));
    }

    #[test]
    fn send_waiting_gives_false_once_the_client_is_closed() {
        let (clients, client, gate, _, sender) = burst();
        let closed = Instant::now();
        clients.close(client);
        assert!(!sender.join().unwrap());
        assert!(closed.elapsed() < Duration::from_secs(5));
        open(&gate);
    }

    #[test]
    fn progress_is_pushed_at_most_once_a_second_per_job() {
        let mut gate = ProgressGate::new();
        let t0 = Instant::now();
        assert!(gate.admit("a-1", t0));
        assert!(!gate.admit("a-1", t0 + Duration::from_millis(500)));
        assert!(gate.admit("b-1", t0 + Duration::from_millis(500)));
        assert!(gate.admit("a-1", t0 + Duration::from_millis(1000)));
    }

    #[test]
    fn a_line_longer_than_the_cap_is_reported_without_reading_past_it() {
        let mut long = vec![b'x'; 11];
        long.extend_from_slice(b"\nnext\n");
        let mut reader = io::Cursor::new(long);
        assert_eq!(read_line_capped(&mut reader, 10).unwrap(), Some(Err(())));
        let mut short = io::Cursor::new(b"{\"v\":1}\n".to_vec());
        assert_eq!(read_line_capped(&mut short, 10).unwrap(), Some(Ok("{\"v\":1}".to_string())));
        assert_eq!(read_line_capped(&mut short, 10).unwrap(), None);
    }

    #[test]
    fn a_webhook_secret_shows_only_its_host() {
        assert_eq!(secret_host("http://ha.local:8123/api/webhook/abc123").as_deref(), Some("ha.local"));
        assert_eq!(secret_host("https://user:pw@hooks.example.org/x").as_deref(), Some("hooks.example.org"));
        assert_eq!(secret_host("not a url"), None);
        assert_eq!(secret_host("ftp://h/"), None);
    }

    /// Sentence 3 of the failures plan: the day the rip went, in UTC (1_800_576_000 is 2027-01-22 00:00 UTC).
    #[test]
    fn a_rip_deleted_early_is_refused_naming_the_day() {
        assert_eq!(
            rip_deleted_early("a-1", 1_800_576_000 + 86_399).message,
            "job a-1's rip was deleted on 2027-01-22 to make room for another job: to change the job, rip the disc \
             again (rip-again)"
        );
    }

    /// RF-R6: what is wrong, beside today's sentence, for each refusal of a request that has a code. None speaks of a
    /// place on the sheet, but the search's, which speaks of the identity.
    #[test]
    fn each_refusal_of_a_request_has_its_code() {
        let ripping = State::Ripping;
        let rows = [
            (reviews_busy(8), RefusalCode::Busy, "the engine is working on 8 review requests already; ask again in a \
                moment"),
            (no_job("a-1"), RefusalCode::NoJob, "no job a-1"),
            (discard_running("a-1"), RefusalCode::StepRunning, "job a-1 has a step running: cancel it first"),
            (no_rip_again("a-1", &ripping), RefusalCode::StepRunning, "job a-1 is Ripping; rip_again takes a job past \
                its disc phase (design part 9.4)"),
            (discard_not_persisted("a-1"), RefusalCode::NotSaved, "job a-1 was not discarded: its transition could not \
                be persisted"),
            (no_discard("a-1", &ripping), RefusalCode::NotWaiting, "job a-1 is Ripping: only a held, failed or waiting \
                job can be discarded"),
            (not_held("a-1", &ripping), RefusalCode::NotWaiting, "job a-1 is Ripping, not held at the disposition \
                gate"),
            (not_filed("a-1", &ripping), RefusalCode::NotWaiting, "job a-1 is Ripping: only a filed job can be filed \
                again"),
            (not_held_to_remember("a-1", &ripping), RefusalCode::NothingToRemember, "job a-1 is Ripping: only a held \
                job can be discarded with an identity to remember"),
            (no_identity_to_remember("a-1"), RefusalCode::NothingToRemember, "job a-1 has no disc fingerprint, so \
                nothing can be remembered for it"),
            (already_refiling("a-1"), RefusalCode::AnsweredAlready, "job a-1 is already queued to file again"),
            (already_answered("a-1"), RefusalCode::AnsweredAlready, "job a-1 is already being answered"),
            (rip_deleted("a-1", 1_800_576_000), RefusalCode::CopyGone, "job a-1's rip was kept until 2027-01-22 and is \
                deleted: to change the job, rip the disc again (rip-again)"),
            (rip_deleted_early("a-1", 1_800_576_000), RefusalCode::CopyGone, "job a-1's rip was deleted on 2027-01-22 \
                to make room for another job: to change the job, rip the disc again (rip-again)"),
            (rip_missing("a-1", "S:/a-1"), RefusalCode::CopyGone, "job a-1's rip is not on the staging share (S:/a-1 \
                holds no ripped file): to change the job, rip the disc again (rip-again)"),
            (rip_unchecked("a-1", "timed out"), RefusalCode::FolderSilent, "the staging share did not answer (timed \
                out), so the rip of job a-1 could not be checked; nothing was changed"),
            (nothing_to_refile("a-1"), RefusalCode::NothingChanged, "job a-1: no answer was given, so there is nothing \
                to file again"),
        ];
        for (refusal, code, message) in rows {
            assert_eq!(refusal, Refusal { message: message.to_string(), code: Some(code), about: None });
        }
        let made = SettingsProblem { key: "movies_root".to_string(), problem: "two folders are one".to_string() };
        assert_eq!(folder_not_taken(made), Refusal::new(RefusalCode::LibraryFolder, "two folders are one"));
        let nameless = search_needs_a_name();
        assert_eq!(nameless.message, "identity_search needs a name to search for");
        assert_eq!((nameless.code, nameless.about.as_deref()), (Some(RefusalCode::NeedsAName), Some("identity")));
    }

    fn record(n: u64, state: lazymkv_core::job::State) -> lazymkv_core::record::JobRecord {
        let fp = format!("{n:032X}");
        lazymkv_core::record::JobRecord {
            format: lazymkv_core::record::JOB_FORMAT.to_string(), id: format!("{}-1", fp.to_ascii_lowercase()),
            fingerprint: fp, disc_id: None, drive: "tok0".to_string(), created_unix: n, updated_unix: n, state,
            message: None, rip_again: false, profile: "job.mmcp.xml".to_string(), plan: None, titles: vec![],
            filed_unix: None, collisions: vec![], notes: vec![], tuning_copy: None, rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    /// A session of `show_id` and `season` that holds `taken` as episodes of disc `fp`.
    fn session(show_id: i64, season: u32, taken: &[u32], count: Option<u32>) -> SeasonSession {
        let mut session = SeasonSession::new(show_id, season, count);
        session.discs.push("FP-A".to_string());
        session.discs.push("FP-B".to_string());
        for (title, &episode) in (1..).zip(taken) {
            session.assigned.push(AssignedEpisode { episode, fingerprint: "FP-A".to_string(), title });
        }
        session
    }

    /// movie-direct's plan, which a test then gives another identity.
    fn some_plan() -> lazymkv_core::plan::Plan {
        let scan = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/scenarios/movie-direct/scan.txt");
        let text = std::fs::read_to_string(scan).unwrap();
        let typed = lazymkv_core::disc::disc(&lazymkv_core::robot::parse(&text)).unwrap();
        lazymkv_core::plan::plan(&lazymkv_core::plan::PlanInputs {
            disc: &typed, fingerprint: Some("AAA"), disc_id: None, lookups: Default::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &Default::default(),
            settings: &lazymkv_core::settings::Settings::default(),
        })
        .unwrap()
    }

    /// A job whose plan names the TV show `show_id` with `title` (None: the plan has no title yet).
    fn show_job(n: u64, show_id: i64, title: Option<&str>) -> JobRecord {
        let mut record = record(n, State::Filed);
        let mut plan = some_plan();
        plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Tv, id: show_id });
        plan.identity.title = title.map(str::to_string);
        record.plan = Some(plan);
        record
    }

    /// T42-R12: the eight keys of a row, in this order, and no fingerprint anywhere in the answer.
    #[test]
    fn a_session_row_has_its_eight_keys_and_no_fingerprint() {
        let stored = StoredSessions { sessions: vec![session(900201, 1, &[1, 2, 4], Some(8))], unreadable: vec![] };
        let rows = session_rows(&stored, &[show_job(1, 900201, Some("Stand-in Show"))]);
        assert_eq!(
            serde_json::to_string(&rows).unwrap(),
            concat!(
                r#"[{"id":"900201-s01","show_id":900201,"show":"Stand-in Show","season":1,"episodes":[1,2,4],"#,
                r#""count":8,"discs":2,"closed":false}]"#
            )
        );
        assert!(!rows.to_string().contains("FP-A"));
        let no_count = StoredSessions { sessions: vec![session(900201, 0, &[], None)], unreadable: vec![] };
        let row = &session_rows(&no_count, &[])[0];
        assert_eq!((&row["id"], &row["season"], &row["count"], &row["episodes"]), (
            &json!("900201-s00"), &json!(0), &Value::Null, &json!([])
        ));
    }

    /// T42-R12: `show` is the title of the newest job whose plan names the show, or null.
    #[test]
    fn a_rows_show_is_the_newest_jobs_title_or_null() {
        let stored = StoredSessions {
            sessions: vec![
                session(900201, 1, &[1], None),
                session(900202, 1, &[1], None),
                session(900203, 1, &[1], None),
            ],
            unreadable: vec![],
        };
        let jobs = vec![
            show_job(1, 900201, Some("Older Name")),
            show_job(2, 900201, Some("Newer Name")),
            show_job(3, 900202, None),
            record(4, State::Filed),
            show_job(5, 999999, Some("Another Show")),
        ];
        let rows = session_rows(&stored, &jobs);
        let shows: Vec<Value> = rows.as_array().unwrap().iter().map(|row| row["show"].clone()).collect();
        assert_eq!(shows, [json!("Newer Name"), Value::Null, Value::Null]);
    }

    /// T42-R11: a file that does not read is a row of its ID and its error, after the sessions, sorted by ID.
    #[test]
    fn an_unreadable_file_is_a_row_with_its_error() {
        let stored = StoredSessions {
            sessions: vec![session(900201, 1, &[1], None)],
            unreadable: vec![
                ("900300-s01".to_string(), "bad: not JSON".to_string()),
                ("900101-s01".to_string(), "bad: another show".to_string()),
            ],
        };
        let rows = session_rows(&stored, &[]);
        assert_eq!(rows.as_array().unwrap().len(), 3);
        assert_eq!(rows[1], json!({"id": "900101-s01", "error": "bad: another show"}));
        assert_eq!(rows[2], json!({"id": "900300-s01", "error": "bad: not JSON"}));
    }

    /// LF-R14: the four keys of a row in this order, by title and then ID as text, and only of the current roots.
    #[test]
    fn a_folder_row_says_where_the_next_disc_goes() {
        use lazymkv_core::folders::FolderHow;
        let entry = |kind, tmdb_id, title: &str, root: &str, folder: Option<&str>| StoredFolder {
            kind,
            tmdb_id,
            title: title.to_string(),
            root: root.to_string(),
            folder: folder.map(str::to_string),
            how: FolderHow::Answer,
            job: "abc-1".to_string(),
            time_unix: 7,
        };
        let (movies, shows) = ("/srv/media/Movies", "/srv/media/Shows");
        let settings = Settings { movies_root: Some(movies.to_string()), tv_root: None, ..Settings::default() };
        let entries = [
            entry(TmdbKind::Movie, 900002, "Beta", movies, Some("Beta by Hand")),
            entry(TmdbKind::Tv, 900001, "Alpha", shows, None),
            entry(TmdbKind::Movie, 900001, "Beta", "/srv/media/movies/", None),
            entry(TmdbKind::Movie, 900003, "Alpha", "/srv/old", None),
        ];
        assert_eq!(
            serde_json::to_string(&folder_rows(&entries, &settings)).unwrap(),
            concat!(
                r#"[{"id":"movie-900001","kind":"movie","title":"Beta","folder":null},"#,
                r#"{"id":"movie-900002","kind":"movie","title":"Beta","folder":"Beta by Hand"}]"#
            ),
            "a show does not count without a root for shows"
        );
        assert_eq!(folder_rows(&entries, &Settings::default()), json!([]));
    }

    #[test]
    fn the_snapshot_holds_every_unfinished_job_and_the_50_most_recently_finished() {
        use lazymkv_core::job::State;
        let mut jobs: Vec<_> = (1..=60).map(|n| record(n, State::Filed)).collect();
        jobs.push(record(61, State::Ejected { after_copy: false }));
        jobs.push(record(0, State::Ripping));
        let summaries = snapshot_jobs(&jobs, &BTreeSet::new());
        assert_eq!(summaries.len(), 52);
        assert_eq!(summaries[0].created_unix, 0);
        assert_eq!(summaries[1].created_unix, 61);
        assert_eq!(summaries[2].updated_unix, 60);
        assert_eq!(summaries[51].updated_unix, 11);
    }

    #[test]
    fn history_pages_at_most_50_before_a_job() {
        use lazymkv_core::job::State;
        let jobs: Vec<_> = (1..=60).map(|n| record(n, State::Filed)).collect();
        let none = BTreeSet::new();
        let first = history_page(&jobs, &none, None).unwrap();
        assert_eq!(first.len(), 50);
        assert_eq!((first[0].updated_unix, first[49].updated_unix), (60, 11));
        let next = history_page(&jobs, &none, Some(&first[49].id)).unwrap();
        assert_eq!(next.iter().map(|s| s.updated_unix).collect::<Vec<_>>(), (1..=10).rev().collect::<Vec<_>>());
        assert_eq!(history_page(&jobs, &none, Some("nope-1")), Err(no_job("nope-1")));
    }

    /// T35-R12: a summary is marked struggling only when the owner's marks name its job.
    #[test]
    fn the_snapshot_and_a_history_page_mark_only_the_jobs_the_owner_marked() {
        use lazymkv_core::job::State;
        let jobs = vec![record(1, State::Ripping), record(2, State::Ripping), record(3, State::Filed)];
        let marked = BTreeSet::from([jobs[1].id.clone(), jobs[2].id.clone()]);
        let shown: Vec<bool> = snapshot_jobs(&jobs, &marked).iter().map(|summary| summary.struggling).collect();
        assert_eq!(shown, [false, true, true]);
        let page = history_page(&jobs, &marked, None).unwrap();
        assert_eq!(page.iter().map(|summary| summary.struggling).collect::<Vec<_>>(), [true]);
        assert!(snapshot_jobs(&jobs, &BTreeSet::new()).iter().all(|summary| !summary.struggling));
    }

    /// Review round 1 (V11, RR1-12; V1): a step that ended with no event feeds its state's own failure row; ShareLost
    /// only for a CheckSpace whose state takes no failure (Planned); with no tag, the state's row or nothing.
    #[test]
    fn a_failure_event_is_the_states_failure_row_and_share_lost_only_for_a_space_check_in_planned() {
        use lazymkv_core::plan::Mode;
        let unknown = Failure { class: FailureClass::Unknown, output: None };
        let decision_failed = Some(Event::DecisionFailed { failure: unknown });
        assert_eq!(failure_event("CheckSpace", &State::Decided { approved: None }), decision_failed);
        assert_eq!(failure_event("CheckSpace", &State::Decided { approved: Some(vec![]) }), decision_failed);
        assert_eq!(failure_event("CheckSpace", &State::Planned { mode: Mode::Direct }), Some(Event::ShareLost));
        assert_eq!(failure_event("Eject", &State::RipVerified { after_copy: false }), Some(Event::EjectFailed));
        assert_eq!(failure_event("Remux", &State::Remuxing), Some(Event::RemuxFailed { failure: unknown }));
        assert_eq!(failure_event("RunScan", &State::Fingerprinted), Some(Event::ScanFailed { failure: unknown }));
        assert_eq!(failure_event("CheckSpace", &State::Filed), None);
        assert_eq!(failure_event("", &State::Remuxing), Some(Event::RemuxFailed { failure: unknown }));
        assert_eq!(failure_event("", &State::Ripping), Some(Event::TitleRipFailed { failure: unknown }));
        assert_eq!(failure_event("", &State::Planned { mode: Mode::Direct }), None);
        assert_eq!(failure_event("", &State::Ejected { after_copy: false }), None);
        let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) };
        assert_eq!(failure_event("", &failed), None);
    }

    /// T36-R22: a cancel in Copying, of CopyDisc, of EmptyCopyDirectory or of any other step there, fails the copy as
    /// Unknown and never as a second read failure, so the reducer takes it and the disc is left in. A cancel in
    /// Extracting, of any of its steps, fails the extraction as Unknown with ExtractFailed (Task 10).
    #[test]
    fn cancel_event_covers_copying_and_extracting() {
        let unknown = Failure { class: FailureClass::Unknown, output: None };
        let copy_failed = Event::CopyFailed { failure: unknown, second: false };
        for tag in ["CopyDisc", "EmptyCopyDirectory", "CheckSpace", ""] {
            assert_eq!(cancel_event(tag, &State::Copying), copy_failed, "{tag}");
            assert_eq!(failure_event(tag, &State::Copying), Some(copy_failed.clone()), "{tag}");
        }
        let extract_failed = Event::ExtractFailed { failure: unknown };
        for tag in ["ExtractTitle", "VerifyFile", "EmptyTitleDirectory", "CheckSpace", ""] {
            assert_eq!(cancel_event(tag, &State::Extracting), extract_failed, "{tag}");
            assert_eq!(failure_event(tag, &State::Extracting), Some(extract_failed.clone()), "{tag}");
        }
    }
}
