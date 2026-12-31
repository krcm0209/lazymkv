//! The job-owner thread (design parts 4.4, 5.2, 5.4, 5.7, 7.3, 8.3, 9.1 to 9.4; K8, L2): it holds every job, runs
//! `core::job::reduce` on each event, persists the transition before any of its actions run, performs the actions that
//! only touch the record or the notifier itself and hands every other action to a `StepRunner` worker. It also routes
//! arrivals, keeps the one disc-phase token with its queue and the file-phase slot with its queue, runs the lookup
//! rounds of design part 8.3, holds KeepAwake while a job is active, broadcasts `job_update` and `progress` to the IPC
//! clients and answers their requests (Task 26).

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use lazymkv_clients::{
    latest_release, reason_text, webhook_target, HttpTransport, Lookup, LookupBook, LookupState, PendingReason, Seasons,
};
use lazymkv_core::check_text::CHECK_ROWS;
use lazymkv_core::decision::{disposition, Disposition, FileDecision};
use lazymkv_core::disc::{disc, Disc};
use lazymkv_core::ipc::{
    error_line, is_checked_value, is_secret_name, job_summary, push_line, reply_error, reply_ok, share_credential,
    waits_for_makemkv_to_end, ChannelResult, ClientKind, DiscPlace, DiscWaiting, DriveState, DriveSummary, EngineInfo,
    JobSummary, JobUpdate, Notification, OutputStream, Overview, Plain, Progress, Push, Request, SelfTest,
    SelfTestCheck, Snapshot, StopReason, Stopping, Tried, CANCELLED, SECRET_NAMES, SHARE_HOLDS_A_FILE, STOPPING,
    WEBHOOK_SECRETS,
};
use lazymkv_core::job::{
    job_id, job_lookup, new_job, reduce, Action, Event, FailureClass, Held, JobLookup, NotifyEvent, State, Tool,
    WaitReason,
};
use lazymkv_core::keep::{Keep, Key, News as KeepNews, SET};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind, TmdbRecord};
use lazymkv_core::new_version::{OwnVersion, VersionCheck};
use lazymkv_core::pace::{estimate, moved, sentence, stage, Expected, JobLine, Pace, Stage, When};
use lazymkv_core::plan::season::{episode_numbers_text, plan_seasons, sessions_in_force};
use lazymkv_core::plan::tv::{self, SeasonSession};
use lazymkv_core::plan::{Kind, Plan};
use lazymkv_core::profile::JOB_PROFILE_FILE;
use lazymkv_core::progress;
use lazymkv_core::record::{
    job_id_shaped, DriveRecord, DrivesFile, JobRecord, Transition, TuningCopy, DRIVES_FORMAT, JOB_FORMAT,
};
use lazymkv_core::refusal::Refusal;
use lazymkv_core::remembered::{overrides_from_value, Overrides, Remembered, TitleRole};
use lazymkv_core::review::{Note, Noted, ReviewReason};
use lazymkv_core::review_cuts;
use lazymkv_core::review_doc::{self, DocInputs, ReviewDoc, ReviewLabel, ReviewWith, RipCheck};
use lazymkv_core::review_stamp;
use lazymkv_core::review_tv;
use lazymkv_core::robot::parse;
use lazymkv_core::settings::{
    configured_root, is_absolute_root, own_folder, own_folder_problems, ChangeRefused, Messages, OwnFolder, Settings,
    SettingsProblem,
};
use lazymkv_core::snapshot::DiscMeta;
use lazymkv_core::subtitle::text::READING;
use lazymkv_core::unread::{next_title, start_count_again};
use lazymkv_dev::cmd::sheet::{job_record, job_search, job_work_folder};
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::{
    AppProgram, DriveEvent, DriveWatcher, Ejector, Host, IpcStream, IpcTransport, KeepAwake, Platform, Reach,
    SecretStore, ShareConnector, Spawn,
};
use lazymkv_tools::CancelToken;
use serde_json::{json, Map, Value};

use crate::app_run::{AppKeeper, AppStep, AppTimes};
use crate::arrival::{
    chain_inputs, read_arrival, spawn_arrival, spawn_recording, Arrival, FailedArrival, MenuKeeping,
};
use crate::backup;
use crate::check_value::{caught, MADE_FOLDER};
use crate::cleanup::{aside_until, run_pass, without_roots, CleanupJob, PassDone};
use crate::discard::spawn_preview;
use crate::extras::{leave_out, left_out_line, open_extras, stopped_lines, DISC_OUT};
use crate::file_phase::{refreshed_plan, waiting_message, RenameFn, SlotQueue, PARTIAL_FOLDER};
use crate::identity::{spawn_fetch, spawn_search, take_record, Fetched};
use crate::ipc_server::{
    already_answered, already_refiling, cancel_event, cancel_not_persisted, discard_not_persisted, discard_running,
    failure_event, folder_action_unknown, folder_not_taken, folder_rows, history_page, main_tag, no_discard, no_folder,
    no_identity_to_remember, no_job, no_retry, no_rip_again, no_running_step, no_session, not_a_checked_value,
    not_a_review_action, not_a_secret, not_cancellable, not_filed, not_held, not_held_to_remember, nothing_to_refile,
    reviews_busy, rip_deleted, rip_deleted_early, rip_missing, rip_unchecked, search_needs_a_name, secret_states,
    session_action_unknown, session_rows, settings_refused, snapshot_jobs, spawn_reader, spawn_serve, staging_unset,
    steps_running, waits_for_its_disc, Clients, ProgressGate, CLIENT_DRAIN, NO_CLIENT, UI_QUIT_REFUSED,
};
use crate::menu_map::{set_access_at_start, AgentSeam, RUNNER_SECONDS};
use crate::notify::{spawn_notifier, spawn_test, NotifySink, NOTIFY_DRAIN_S};
use crate::pace::{is_lost, sample_of, say_lost, stage_of, with_just_out, Paces, Watch};
use crate::relay::{
    child_words, command_answer, command_job, not_started, spawn_command_refetch, spawn_relay, spawn_retune_refetch,
    CommandJob, CommandRefetch, RetuneRefetch, RunningCommand, COMMAND_BUSY, COMMAND_FORMS, COMMAND_NO_CTL,
    COMMAND_WRITABLE, STALE_EXIT,
};
use crate::refile::{checked_rip, named_main, retention_ended, spawn_check, RipState};
use crate::restart::{holds_slot, plan_restart, reads_drive, rebuild_book};
use crate::review_build::{spawn_review, Built, ReviewJob};
use crate::review_store::{self, label_entries, labelled_item, LabelEntry, Reviewed};
use crate::room::{deleted_early, Ask, EngineDesk, RoomDesk, RoomEnd, RoomGrant};
use crate::score::{spawn_score, HeldJob};
use crate::selftest::{
    first_selftest, folder_closed, not_checked, rows_ask_makemkv, rows_list_drives, set_folders, CheckEnv, JudgedTools,
    MakeMkv, MakeMkvState, RecheckJob, RoomLog,
};
use crate::space::{rebuild_promises, released_steps, volume_of, Promises, PromisedStep};
use crate::staged;
use crate::steps::{spawn_round, staged_keys, News, NewsSeenFn, RealSteps, RoundWait};
#[cfg(any(test, feature = "testkit"))]
use crate::store::PersistFaults;
use crate::store::{console_mirror, KeptAnswer, MirrorDrain, Persisted, Store, CONSOLE_DRAIN, CONSOLE_QUEUE};
use crate::timers::Timers;
use crate::tuning::{
    copy_dataset, pending_line, refresh_recordings, CopyEnd, CopyFn, TuningJob, COPIED, RECORDINGS,
};
use crate::words;
use crate::{
    EngineConfig, SECOND_LOOK_MINUTES, SHARE_CHECK_MINUTES, SPACE_CHECK_MINUTES, TOOL_CHECK_MINUTES,
    VERSION_FIRST_LOOK_MINUTES, VERSION_LOOK_MINUTES, WAIT_CHECK_MOST_MINUTES,
};

/// How long the drive thread waits for each drive event before it looks at its stop flag again.
const DRIVE_POLL: Duration = Duration::from_millis(50);
/// How often the drive thread asks for the list of optical drives, as `DRIVE_POLL_EVERY` for the discs in them. Def:
/// the desktop app's engine part, task 2.
const OPTICAL_EVERY: Duration = Duration::from_secs(2);
/// The least time between two `overview` pushes. A new client and a stop do not wait for it (`on_connect`,
/// `push_overview`). Def: the desktop app's engine part, task 2.
const OVERVIEW_EVERY: Duration = Duration::from_secs(1);
/// How often `EngineHandle::wait_until` looks at the jobs.
const WAIT_POLL: Duration = Duration::from_millis(20);
/// The minutes after which an event `unpersisted` kept is fed again (Ruling W23).
const REFEED_MINUTES: u32 = 1;
/// The refusal of a webhook value that is not an http or https URL with a host (Ruling T4-R15), after `<name> could
/// not be stored: `, as SHARE_VALUE_SHAPE is for a share. Def: T4-13. Use: T4-13.
const WEBHOOK_VALUE_SHAPE: &str = "the value must be an http or https URL with a host";

/// The most review workers that run at a time (T35-R28): `review`, `identity_search`, `discard_preview`, a
/// `refinalise`'s check of the rip and an approval's fetch of its identity's record. A `score`'s worker and a
/// `test_message`'s are counted with them (LF-T8, PU-3). Another such request is refused with sentence 4 while that
/// many still run. Def: T35-15. Use: T35-15.
pub(crate) const REVIEW_WORKERS_MOST: usize = 8;

/// The actions whose step returns no event, so their result writes no `returned no event` line (design part 5.2, PF-6:
/// `ExtractSubtitleEvidence` and `MakeMenuMap` run with `Decide` as one unit; `EmptyCopyDirectory` runs before
/// `CopyDisc`). Def: T22; T36-7 adds `EmptyCopyDirectory`; SC-8 adds `MakeMenuMap`. Use: T22, T24.
pub(crate) const NO_EVENT_ACTIONS: [&str; 5] =
    ["EmptyTitleDirectory", "DeletePartialFile", "ExtractSubtitleEvidence", "EmptyCopyDirectory", "MakeMenuMap"];

/// The disc-phase token's holder while a MakeMKV check's listing runs (Ruling R26.c1, design part 3.7): it is never a
/// job ID, which is a lower-case fingerprint, a dash and a number (K3). Def: T26. Use: T26.
pub(crate) const CHECK_HOLDER: &str = "the MakeMKV check";

/// The disc-phase token's holder from the removal of a disc whose `makemkvcon` step was killed until that stale step
/// has reported (design part 5.3: "After any kill the engine waits 10 s before the next `makemkvcon` call"; the pause
/// runs inside the killed step): never a job ID, as `CHECK_HOLDER`. Def: T22. Use: T22.
pub(crate) const KILLED_HOLDER: &str = "the killed MakeMKV step";

/// Why a new disc waits (`new_disc_waits`), in the words of the snapshot, which the user reads, and in those of
/// engine.log after `<drive>: no job starts: `. Both stand together, so that no reason is without its words for the
/// log.
#[derive(Clone, Copy)]
struct WhyItWaits {
    said: &'static str,
    logged: &'static str,
}

/// A question on what to keep is open (the what-to-keep design, part 8).
const ANSWERS_OPEN: WhyItWaits = WhyItWaits {
    said: "lazymkv has to know first what to keep.",
    logged: "the questions on what to keep are open",
};
/// `staging_root` is unset (design part 5.4 step 3).
const STAGING_UNSET: WhyItWaits = WhyItWaits {
    said: "staging_root is not set.",
    logged: "staging_root is unset",
};
/// `setup_done` is not on (KP3-R16). The log names the key, since that is what is missing (KP3-E33).
const SETUP_OPEN: WhyItWaits = WhyItWaits {
    said: "the set-up is not finished yet.",
    logged: "the set-up is not finished (setup_done is not on)",
};

/// The line of engine.log after the last try to keep the desktop app open. Def: the desktop app's engine part, task 5.
const APP_GIVEN_UP: &str = "the desktop app did not stay open; no more tries until the engine's next start";

/// The line of engine.log for an app that two looks in a row found and that has not said hello. Without it such an app
/// would leave no trace. Def: the desktop app's engine part, the final fixes.
const APP_SILENT: &str = "the desktop app runs, but it has not reported to the engine";

/// How much of the version the app's `hello` gives goes into engine.log. Def: the desktop app's engine part, task 6.
const HELLO_VERSION_CHARS: usize = 40;

/// The line of `stopping` with `reason`.
fn stopping_line(reason: StopReason) -> String {
    push_line(&Push::Stopping(Stopping { reason }), None)
}

/// The start of the message of a step, recording or eject that panicked (R22.11): the owner writes an engine.log line
/// naming the job for every result whose message holds it. Def: T22. Use: T22.
pub(crate) const PANICKED: &str = "the step panicked: ";

/// Before the text of a panic in the thread that opens the menu runtime's folder to the container (MR3-R10).
const ENTRY_PANICKED: &str = "agent mode: opening the menu runtime's folder to the container panicked: ";

/// The text a caught panic carries: its `&str` or `String` payload, else a fixed sentence (R22.11). Def: T22. Use: T22.
pub(crate) fn panic_text(payload: &(dyn Any + Send)) -> String {
    match (payload.downcast_ref::<&str>(), payload.downcast_ref::<String>()) {
        (Some(text), _) => text.to_string(),
        (None, Some(text)) => text.clone(),
        (None, None) => "a panic with no message".to_string(),
    }
}

/// A step's outcome (design part 5.2): the event to feed, if any, and the sentence for the job record and notification.
/// Def: T22. Use: T23, T24, T26.
#[derive(Clone, Debug, PartialEq)]
pub struct StepResult {
    /// The event the owner feeds to the reducer; None for a step that reports none (design part 5.2).
    pub event: Option<Event>,
    /// One plain sentence: the job's message when the event leads to Failed or a waiting state.
    pub message: Option<String>,
}

/// What a step sees of its job: a copy of the record, the job folder, the job's own settings (ENG-19), the drive's
/// volume root while its disc is in, and the lookup book (empty until the job's first RunScan, Task 23). Def: T22.
/// Use: T23, T24.
pub struct JobContext {
    /// The job's record as the owner held it when it handed the step.
    pub record: JobRecord,
    /// `<data>/jobs/<id>` (design part 7.1).
    pub job_dir: PathBuf,
    /// The job's own settings (ENG-19; `Job.settings`).
    pub settings: Settings,
    /// The volume root of the drive holding the job's disc, None while the disc is out.
    pub drive_root: Option<PathBuf>,
    /// The job's lookups (design part 8.2).
    pub lookups: Arc<Mutex<LookupBook>>,
    /// The job's generation when the step was handed, which `Msg::Struggling` carries back so that a late mark of an
    /// ended step is dropped (T35-E9). Def: T35-9. Use: T35-9.
    pub generation: u64,
}

/// Runs every action the owner thread does not perform itself (design part 5.2, the sheet's owner/runner split): all
/// but Notify, StartTimer, RecordNote, ArmRipAgain, WaitForDisc, RefreshIdentity and a new job's Fingerprint.
/// `progress` takes a title key and a fraction. A step stops soon after `cancel` is raised. Def: T22. Use: T23, T24.
pub trait StepRunner: Send + Sync {
    /// Runs `action` for `job` and returns its outcome.
    fn run(
        &self,
        job: &JobContext,
        action: &Action,
        cancel: CancelToken,
        progress: &(dyn Fn(Option<&str>, f64) + Sync),
    ) -> StepResult;
}

/// The engine's outside world (design part 4.2). `steps: None` means the real runner (Task 23). Def: T22. Use: T22 to
/// T29.
pub struct Services {
    /// The operating system's seams.
    pub platform: Platform,
    /// The lookups' transport (design part 8.1).
    pub http: Arc<dyn HttpTransport>,
    /// Where notifications go (design part 8.6).
    pub notify: Box<dyn NotifySink>,
    /// StartTimer's timers (design part 5.2).
    pub timers: Arc<dyn Timers>,
    /// The step runner; None for the real one (Task 23).
    pub steps: Option<Arc<dyn StepRunner>>,
    /// The desktop app this engine starts and keeps open, and its times; None for an engine that starts none. Def: the
    /// desktop app's engine part, task 5.
    pub app: Option<(Arc<dyn AppProgram>, AppTimes)>,
}

/// Called by the owner after each persisted transition, before its actions run; true makes the owner run none of
/// them and stop as `EngineHandle::stop` does. Only the testkit passes one (`Harness::run_until`). Def: T22. Use: T22.
pub(crate) type StopAfter = Arc<dyn Fn(&Transition) -> bool + Send + Sync>;

/// The testkit's hooks on an engine (`Harness`, design part 12.1): the stop hook, and under the testkit the faults the
/// store's `persist` meets (review round 1, V1). `start` passes none. Def: T22, PR #6 review (V1). Use: T22, testkit.
#[derive(Default)]
pub(crate) struct TestHooks {
    /// The stop hook.
    pub(crate) stop_after: Option<StopAfter>,
    /// The persists that meet a fault (`Store::with_faults`).
    #[cfg(any(test, feature = "testkit"))]
    pub(crate) persist_faults: Option<PersistFaults>,
    /// Sent once at the end of each cleanup pass (design part 5.9). Def: T4-11. Use: T4-11.
    pub(crate) cleanup_done: Option<Sender<()>>,
    /// Replaces the period `EngineConfig.cleanup_minutes` gives, tests only (design part 5.9). Def: T4-11. Use: T4-11.
    pub(crate) cleanup_period: Option<Duration>,
    /// Sent the job's id at the end of each copy attempt the owner handled (design part 7.5). Def: T5-19. Use: T5-19,
    /// T5-20.
    pub(crate) copy_done: Option<Sender<String>>,
    /// The copy step every copy thread passes to `copy_dataset`; None copies with `staged::copy_checked`. Def: T5-19.
    /// Use: T5-19.
    pub(crate) copy_with: Option<CopyFn>,
    /// The rename File makes into a title's final path; None renames with `rename_no_replace` (ruling T32-E22).
    /// Def: T32-E22. Use: T32-E22.
    pub(crate) file_rename: Option<RenameFn>,
    /// The replacing rename File makes over the job's own file at a title's final path; None renames with
    /// `rename_replacing` (ruling T33-R5). Def: T33-10.
    pub(crate) file_replace: Option<RenameFn>,
    /// Called by RunScan with the end of the lookup round it started, before it goes on; None starts the round beside
    /// the scan (`RealSteps::with_round_wait`, Ruling R29.c2c). Def: R29.c2c.
    pub(crate) round_wait: Option<RoundWait>,
    /// How often a step looks at how far its program is (`RealSteps::with_look_every`); None is `look::LOOK_EVERY`.
    pub(crate) look_every: Option<Duration>,
    /// Sent the job's id once at the end of each refresh of its tuning recordings, whatever its end (design part 7.5).
    /// Def: T5-20. Use: T5-20.
    pub(crate) refresh_done: Option<Sender<String>>,
    /// Called with the news of the steps on their own thread, before the owner thread gets them.
    pub(crate) news_seen: Option<NewsSeenFn>,
    /// The seam MakeMenuMap and the start use in place of `AgentSeam::native`. Def: the engine step's task 7.
    pub(crate) agent_seam: Option<AgentSeam>,
}

/// Everything that reaches the owner thread, on its one channel (design part 4.4). Def: T22. Use: T22, T24, T26.
pub(crate) enum Msg {
    /// A drive event from the drive thread.
    Drive(DriveEvent),
    /// A fingerprinted arrival, or a failed one.
    Arrival(Result<Arrival, FailedArrival>),
    /// The optical drives there are, disc or not, from the drive thread: at its start and at each change. Def: the
    /// desktop app's engine part, task 2.
    Optical(Vec<String>),
    /// A worker's result, for the job's `generation` when it was handed.
    StepDone { job: String, generation: u64, result: StepResult },
    /// A running step's progress: the running action's serde tag, the title key and the fraction (S7), for the job's
    /// `generation` when it was handed.
    Progress { job: String, generation: u64, step: String, title: Option<String>, fraction: f64 },
    /// The drive of the job's step handed at `generation` is struggling (design part 9.3; T35-R12, T35-E9).
    /// Def: T35-9. Use: T35-9.
    Struggling { job: String, generation: u64 },
    /// News of a long step of the job, handed at `generation`, for the expected times (`Owner::on_pace`).
    Pace { job: String, generation: u64, news: News },
    /// A StartTimer timer of the job ran out; a refeed timer sends `Refeed` instead (Ruling T3-20-a).
    Timer { job: String },
    /// A refeed timer of the job ran out: its kept event, if it still has one, is fed again (Rulings W23, T3-20-a).
    Refeed { job: String },
    /// A waiting job's timed check is due (design part 9.4; T35-R18): its timer of `round`, which does nothing unless
    /// it is the job's current round. Def: T35-11. Use: T35-11.
    WaitCheck { job: String, round: u64 },
    /// A lookup round of the job ended (design part 8.3): `book.pending()`, or why the round could not run.
    RoundDone { job: String, pending: Result<(bool, bool), String> },
    /// The eject of an already-ripped disc returned. `stuck` is the job that ripped the disc, when the drive did not
    /// let it go.
    Ejected { drive: String, stuck: Option<String> },
    /// A client the serve thread accepted (design part 9.2).
    Connect(IpcStream),
    /// A client's request, with the request's id (design part 9.3).
    Request { client: u64, id: Option<u64>, request: Request },
    /// A self-test or a retry's re-check ended, for the request `id` of `client` (design part 9.4, S81).
    Checked { client: u64, id: Option<u64>, outcome: CheckOutcome },
    /// The running self-test's MakeMKV check ended, so the disc-phase token it holds is free again (Ruling R26.c1).
    CheckListed,
    /// `EngineHandle::stop`.
    Stop,
    /// A thread that the engine is of no use without panicked (WR-R8): "the drives' thread" or "the clients' thread",
    /// as `spawn_part` was told. Def: the installer's watcher, task 2. Use: the same.
    PartFailed(&'static str),
    /// A line for engine.log from a thread that holds no store: the serve thread's refusals and failed accepts (design
    /// part 3.5; Ruling W10).
    Log(String),
    /// The relay's child ended (design part 9.5): its `wait`, for the `command` request `id` of `client`.
    CommandDone { client: u64, id: Option<u64>, exit: io::Result<Option<i32>> },
    /// The relay's refetch of the job's stale TMDb copies ended (design part 9.5; Ruling T4-R9), for the `command`
    /// request `id` of `client` with its `words`: Ok, or the sentences of the copies not fetched again, and the
    /// standard-error lines sent before anything else, an orphan's refetch (call 25). Def: T4-9 (`warnings`: T5-22).
    /// Use: T4-9, T5-22.
    CommandRefetched {
        client: u64,
        id: Option<u64>,
        words: Vec<String>,
        refetched: Result<(), String>,
        warnings: Vec<String>,
    },
    /// A client's reader thread saw its connection end (design part 9.2), so a command it runs is killed (Ruling W24).
    Gone { client: u64 },
    /// Runs one cleanup pass on a thread of its own unless one runs (design part 5.9; Ruling T4-R11): the schedule
    /// thread's and `EngineHandle::cleanup_now`'s message. Def: T4-11. Use: T4-11.
    Cleanup,
    /// The running cleanup pass ended (design part 5.9). Def: T4-11. Use: T4-11.
    CleanupDone,
    /// Starts a copy, as a retry, for every job whose copy is pending and not running (`EngineHandle::copy_now`).
    /// Def: T5-19. Use: T5-19.
    #[cfg_attr(not(any(test, feature = "testkit")), allow(dead_code))]
    TuningCopy,
    /// A copy thread ended (design part 7.5): the job, whether it was a retry, and how it ended. Def: T5-19.
    /// Use: T5-19, T5-20.
    TuningCopied { job: String, retry: bool, end: CopyEnd },
    /// Refresh the job's tuning recordings (design part 7.5): the cleanup pass's message for a job whose TMDb copy it
    /// deleted. Def: T5-20. Use: T5-20.
    Refresh { job: String },
    /// A refresh of the job's tuning recordings ended (design part 7.5): the job, and whether `tuning_root` was not
    /// reached or `refresh_recordings` failed. Def: T5-20. Use: T5-20.
    Refreshed { job: String, failed: bool },
    /// A `review` worker ended (phase 3 design, part 6.2): the answer to the `review` request `id` of `client`, the
    /// serialised document or the refusal. It holds subtitle lines, so it goes to that client only, never to a log.
    /// `fetched` is the record the worker fetched for `job`'s sheet, kept in memory for the approval that follows
    /// (T43-R14). Def: P3-T9. Use: P3-T13, P3-T14, P3-T16. Changed: phase 4 pull request 3, Task 7.
    ReviewBuilt { client: u64, id: Option<u64>, job: String, answer: Result<Value, Refusal>, fetched: Option<Fetched> },
    /// A `score` worker ended (LF-R21): the answer to the request `id` of `client`, the counts or why there are none.
    /// Def: LF-T8. Use: `Owner::score`.
    Scored { client: u64, id: Option<u64>, answer: Result<Value, String> },
    /// A `discard_preview` worker ended (phase 3 design, part 6.8; ruling T32-R7): the answer to the request `id` of
    /// `client`, `{"bytes": n, "files": n}` or `{"unknown": "<reason>"}`. Def: P3-T10. Use: P3-T15, P3-T16.
    DiscardPreviewed { client: u64, id: Option<u64>, answer: Value },
    /// A `refinalise`'s check of the rip ended (phase 3 design, part 7; ruling T33-R3): what `rip_state` found of
    /// `job`'s rip, for the `review_action` request `id` of `client`, which is answered only now. With an identity
    /// answer the worker fetched the record first when it was not in hand (ruling T34-R11, T43-R13): Ok holds the
    /// rip's state and the record to save, none when nothing is to be saved; Err is the fetch's refusal, and the rip
    /// was not checked. Def: T33-12. Changed: phase 3 pull request 4, Task 11; phase 4 pull request 3, Task 7.
    RefileChecked { client: u64, id: Option<u64>, job: String, checked: Result<(RipState, Option<Fetched>), Refusal> },
    /// An `identity_search` worker ended (ruling T34-R13): the answer to the request `id` of `client`,
    /// `{"results": [..]}` or the refusal. Def: phase 3 pull request 4, Task 10.
    IdentitySearched { client: u64, id: Option<u64>, answer: Result<Value, Refusal> },
    /// An approval's fetch of its identity's record and seasons ended (ruling T34-R11, T43-R13): the record or the
    /// refusal, for the `review_action` request `id` of `client`, which is answered only now. Def: phase 3 pull request
    /// 4, Task 11. Changed: phase 4 pull request 3, Task 7.
    IdentityFetched { client: u64, id: Option<u64>, job: String, fetched: Result<Fetched, Refusal> },
    /// A job short of room on `volume` asks for a filed job's rip (design part 9.5; T35-R22, T35-R23): `reply` gets the
    /// job whose record now says its rip went early, or None. `ask` is the handshake the owner claims before it writes
    /// a mark, so no mark is written for an asker that gave up. `free` is the free room of the short check that made
    /// the job ask (ruling T35-E32). Def: T35-13. Use: T35-13. Changed: T35-E32.
    RoomAsk { for_job: String, volume: String, free: u64, ask: Ask, reply: Sender<Option<RoomGrant>> },
    /// How the early deletion of `job`'s rip, granted on `volume`, ended (ruling T35-E32): one report per deletion,
    /// made with the reading of the asker's next check, sent before its next ask and answered by
    /// nothing. Def: T35-E32. Use: T35-E32.
    RoomDone { volume: String, job: String, end: RoomEnd },
    /// A cleanup pass found the rip of each of `jobs`, marked as gone early, gone (`PassDone::rip_gone`; ruling
    /// T35-E32). Def: T35-E32. Use: T35-E32.
    RipsGone { jobs: Vec<String> },
    /// A cleanup pass found every root of the discarded job reached and nothing of the job left on it (T35-R29), so
    /// the later passes of this engine run ask no share for it. Def: T35-15. Use: T35-15.
    DiscardCleaned { job: String },
    /// A `test_message` worker ended (PU-3): the answer to the request `id` of `client`, what each channel did with the
    /// message, or why it could not be sent.
    TestMessageSent { client: u64, id: Option<u64>, answer: Result<Value, String> },
    /// The second look at the folders that were closed at the first one after the start is due (EP-R24). Def: the
    /// desktop app's engine part, task 13. Use: the same.
    FoldersAgain,
    /// The next look whether GitHub is to be asked for a new version is due (VN-R1). Def: the notice about new
    /// versions, task 3. Use: the same.
    VersionLook,
    /// GitHub's answer to the question for the newest release: its version, or why there is none. Def: the notice about
    /// new versions, task 3. Use: the same.
    VersionAnswer(Result<String, String>),
}

/// How a self-test, a re-check, a look at the folders or the check of a value ended (design part 9.4, S81). Def: T26.
/// Use: T26.
pub(crate) enum CheckOutcome {
    /// The self-test's results, and the rows it was asked for (`CheckWork::Selftest`).
    Selftest { names: Vec<String>, selftest: SelfTest },
    /// A waiting job's re-check, with the event its cleared condition gives.
    Recheck { job: String, event: Option<Event> },
    /// A waiting job's timed check, which answers no client (T35-R18), with the event its cleared condition gives, or
    /// the text of the panic that ended it. Def: T35-11. Use: T35-11.
    Timed { job: String, event: Result<Option<Event>, String> },
    /// A look at `folders` (`set_folders`) after the start, which answers no client (`CheckWork::Folders`). Def: the
    /// desktop app's engine part, task 13. Use: the same.
    Folders { second: bool, folders: Vec<(String, String)>, selftest: SelfTest },
    /// The row of a value that was tried or of a folder that was made, or the fixed text of a check that panicked. Def:
    /// the desktop app's engine part, task 12. Use: the same.
    Tried(Result<SelfTestCheck, String>),
    /// The check's thread panicked, with the panic's text.
    Panicked(String),
}

/// Starts the drive, owner and notifier threads over `config.data` (design part 4.4); `start_until(config, services,
/// TestHooks::default())`. Def: T22. Use: T22 to T29.
pub fn start(config: EngineConfig, services: Services) -> io::Result<EngineHandle> {
    start_until(config, services, TestHooks::default())
}

/// `start` with the testkit's hooks: the stop hook, and the persist faults the store meets. At a new version's first
/// start it keeps the settings and records before anything else writes to the data folder (`backup::before_start`),
/// and gives back that call's Err. It writes the engine.log line `engine started (lazymkv <version>)` with the backup's
/// lines after it and deletes `<data>\work\` (`remove_work_folder`), runs the MakeMKV check to its end (design part
/// 3.7, S79, PF-28) and then the restart sequence (design part 5.10, Ruling S70; `Owner::load`) before it returns, so a
/// restart's EngineRestart lines are persisted by then (design part 3.5); the IPC server's serve thread starts last
/// (Task 26). With agent mode on, a thread of its own opens the release's menu runtime to the container (MR3-R10). With
/// `services.steps` None it runs the real runner, `RealSteps` (Task 23), over the owner's Outbox, the space promises,
/// the last scan's Java use and the MakeMKV state, which the owner keeps for the self-test. Def: T22. Use: T22.
pub(crate) fn start_until(mut config: EngineConfig, services: Services, hooks: TestHooks) -> io::Result<EngineHandle> {
    let Services { platform, http, notify, timers, steps, app } = services;
    let clock = Arc::clone(&platform.host);
    // Before the console's mirror and the store, so that nothing has written to the data folder yet.
    let backup_lines = backup::before_start(&config.data, lazymkv_core::VERSION, &clock.local_time(clock.now_ms()))?;
    // Review round 1 of pull request 3 (V5): the console is written by a mirror thread of its own, so no engine
    // thread waits on a console that takes no output.
    let (console, mirror) = match config.console.take() {
        Some(writer) => {
            let (mirror, drain) = console_mirror(writer, CONSOLE_QUEUE);
            (Some(Box::new(mirror) as Box<dyn io::Write + Send>), Some(drain))
        }
        None => (None, None),
    };
    let store = Store::new(config.data.clone(), Arc::new(move || clock.now_unix()), console)
        .with_own(&config.own_folders);
    #[cfg(any(test, feature = "testkit"))]
    let store = match hooks.persist_faults {
        Some(faults) => store.with_faults(faults),
        None => store,
    };
    let store = Arc::new(store);
    let stop_after = hooks.stop_after;
    let cleanup_done = hooks.cleanup_done;
    let (copy_done, copy_with) = (hooks.copy_done, hooks.copy_with);
    let refresh_done = hooks.refresh_done;
    let (file_rename, file_replace) = (hooks.file_rename, hooks.file_replace);
    let (round_wait, look_every) = (hooks.round_wait, hooks.look_every);
    let news_seen = hooks.news_seen;
    store.log(&format!("engine started (lazymkv {})", lazymkv_core::VERSION));
    if let Some(code) = &config.restarted_after {
        store.log(&format!("the engine before this one ended by itself with the code {code}"));
    }
    for line in backup_lines {
        store.log(&line);
    }
    remove_work_folder(&store, &config.data);
    let outbox = Outbox::default();
    let promises = Arc::new(Mutex::new(Promises::default()));
    let java_in_use = Arc::new(Mutex::new(None));
    let makemkv = Arc::new(MakeMkv::new(MakeMkvState::open(&config.data)));
    // T35-R20, T35-E11: one memory of judged tools, shared by the checks and the steps.
    let judged = Arc::new(JudgedTools::default());
    let (sender, inbox) = channel::<Msg>();
    let drive_stop = Arc::new(AtomicBool::new(false));
    // T35-R25: one desk where the steps and the checks ask the owner thread for room, which a stop closes.
    let room: Arc<dyn RoomDesk> = Arc::new(EngineDesk::new(sender.clone(), Arc::clone(&drive_stop)));
    let room_store = Arc::clone(&store);
    let room_log: RoomLog = Arc::new(move |job: Option<&str>, line: String| match job {
        Some(id) => room_store.job_log(id, &line),
        None => room_store.log(&line),
    });
    let agent = hooks.agent_seam.unwrap_or_else(|| AgentSeam::native(&config));
    let env = CheckEnv {
        data: config.data.clone(),
        resources: config.resources.clone(),
        path_var: config.path_var.clone(),
        limits_override: config.limits_override,
        processes: Arc::clone(&platform.processes),
        host: Arc::clone(&platform.host),
        http: Arc::clone(&http),
        secrets: Arc::clone(&platform.secrets),
        java_in_use: Arc::clone(&java_in_use),
        makemkv: Arc::clone(&makemkv),
        cancel: CancelToken::default(),
        shares: Arc::clone(&platform.shares),
        own: store.own().into(),
        folders: Arc::default(),
        judged: Arc::clone(&judged),
        room: Arc::clone(&room),
        room_log,
        agent: agent.clone(),
        autostart: Arc::clone(&platform.autostart),
    };
    let settings = store.settings().0;
    // MR3-R10: on a thread of its own, so the start neither waits for the access entry nor fails with it. A panic is
    // caught and logged, as an eject's is.
    let (seam, host, own, log) = (agent.clone(), Arc::clone(&platform.host), settings.clone(), Arc::clone(&store));
    let access_entry = thread::spawn(move || {
        let set = || set_access_at_start(&seam, &*host, &own, &mut |line| log.log(line));
        if let Err(payload) = panic::catch_unwind(AssertUnwindSafe(set)) {
            log.log(&format!("{ENTRY_PANICKED}{}", panic_text(&*payload)));
        }
    });
    // PF-28: the MakeMKV check at start runs to its end before any step runs or any client is accepted (S79).
    let selftest = first_selftest(env.makemkv_rows(&settings, false));
    let steps = steps.unwrap_or_else(|| {
        let (store, outbox, promises) = (Arc::clone(&store), outbox.clone(), Arc::clone(&promises));
        let (http, java_in_use, makemkv) = (Arc::clone(&http), Arc::clone(&java_in_use), Arc::clone(&makemkv));
        let real = RealSteps::new(
            &config,
            &platform,
            http,
            store,
            outbox,
            promises,
            java_in_use,
            makemkv,
            judged,
            room,
            agent,
        );
        // T35-R12: a rip's struggling drive reaches the owner thread as `Msg::Struggling`.
        let marks = sender.clone();
        let struggling = move |job: &str, generation: u64| {
            let _ = marks.send(Msg::Struggling { job: job.to_string(), generation });
        };
        let real = real.with_file_rename(file_rename).with_file_replace(file_replace).with_round_wait(round_wait);
        // The news of the long steps reach it as `Msg::Pace`.
        let told = sender.clone();
        let pace = move |job: &str, generation: u64, news: News| {
            if let Some(seen) = &news_seen {
                seen(job, &news);
            }
            let _ = told.send(Msg::Pace { job: job.to_string(), generation, news });
        };
        Arc::new(real.with_look_every(look_every).with_struggling(Arc::new(struggling)).with_pace(Arc::new(pace)))
    });
    let Platform { drives, ejector, awake, host, secrets, shares, ipc, .. } = platform;
    let started_unix = host.now_unix();
    let drive_host = Arc::clone(&host);
    let notify_stop = notify.stop_flag();
    let (delivered, notifier_done) = channel::<()>();
    let notifications = spawn_notifier(Box::new(Delivered { sink: notify, _done: delivered }), Arc::clone(&store));
    let shown = Arc::new(Mutex::new(BTreeMap::new()));
    let busy = Arc::new(AtomicBool::new(false));
    let asked = Arc::new(AtomicBool::new(false));
    let clients = Arc::new(Clients::new());
    let parts = Parts {
        host,
        ejector,
        awake,
        timers,
        steps,
        outbox,
        promises,
        http,
        secrets,
        shares,
        busy: Arc::clone(&busy),
        asked: Arc::clone(&asked),
        env,
        clients: Arc::clone(&clients),
        ctl: config.ctl.clone(),
        folders_at_start: config.folders_at_start,
        restarted: config.restarted_after.is_some(),
        own_version: config.own_version.as_deref().and_then(OwnVersion::read),
        app,
        started_unix,
    };
    // L1: the discs already in a drive, read before the drive thread drains any event (design part 4.2).
    let present = drives.present();
    let owner = Owner::load(
        Arc::clone(&store),
        parts,
        sender.clone(),
        notifications,
        stop_after,
        Arc::clone(&shown),
        Arc::clone(&drive_stop),
        present,
        selftest,
        cleanup_done,
        copy_done,
        copy_with,
        refresh_done,
    );
    // Review round 1 of pull request 3 (R35): the thread's end, a panic included, drops `owner_exit`.
    let (owner_exit, owner_done) = channel::<()>();
    let owner = thread::spawn(move || {
        let _exit = owner_exit;
        owner.run(inbox)
    });
    let drive = spawn_drive_thread(drives, drive_host, sender.clone(), Arc::clone(&drive_stop));
    // Design part 5.9: the cleanup's schedule, a pass at start and then each period, when the configuration asks.
    let (cleanup_stop, cleanup_schedule) = match config.cleanup_minutes {
        Some(minutes) => {
            let period = hooks.cleanup_period.unwrap_or(Duration::from_secs(u64::from(minutes) * 60));
            let (stop, stopped) = channel::<()>();
            (Some(stop), Some(spawn_cleanup_schedule(sender.clone(), stopped, period)))
        }
        None => (None, None),
    };
    let serve_stop = Arc::new(AtomicBool::new(false));
    let transport = Arc::clone(&ipc);
    let serve = spawn_serve(ipc, Arc::clone(&serve_stop), sender.clone());
    Ok(EngineHandle {
        sender,
        owner,
        owner_done,
        drive,
        drive_stop,
        cleanup_stop,
        cleanup_schedule,
        access_entry,
        notifier_done,
        notify_stop,
        #[cfg(any(test, feature = "testkit"))]
        busy,
        asked,
        store,
        jobs: shown,
        serve,
        serve_stop,
        ipc: transport,
        clients,
        mirror,
    })
}

/// A running engine (design part 4.4). Def: T22. Use: T22 to T29.
pub struct EngineHandle {
    /// The owner thread's channel.
    sender: Sender<Msg>,
    /// The owner thread.
    owner: JoinHandle<()>,
    /// Closes when the owner thread has left its loop, a panic included (review round 1 of pull request 3, R35).
    owner_done: Receiver<()>,
    /// The drive thread.
    drive: JoinHandle<()>,
    /// Raised to end the drive thread.
    drive_stop: Arc<AtomicBool>,
    /// Dropped to end the cleanup's schedule thread (design part 5.9); None when no schedule runs.
    cleanup_stop: Option<Sender<()>>,
    /// The cleanup's schedule thread (design part 5.9); None when `EngineConfig.cleanup_minutes` is None.
    cleanup_schedule: Option<JoinHandle<()>>,
    /// The thread that opens the release's menu runtime to the container (MR3-R10), which ends by itself.
    access_entry: JoinHandle<()>,
    /// Closes when the notifier thread has delivered its last notification and ended.
    notifier_done: Receiver<()>,
    /// The sink's stop flag, raised first by `stop` so the sink skips its waits (design part 8.6; Ruling T4-R13);
    /// None for a sink that never waits.
    notify_stop: Option<Arc<AtomicBool>>,
    /// The owner's `busy`, set after each message it handles.
    #[cfg(any(test, feature = "testkit"))]
    busy: Arc<AtomicBool>,
    /// The owner's `Parts::asked`.
    asked: Arc<AtomicBool>,
    /// The data folder's store, for the `engine stopped` line.
    store: Arc<Store>,
    /// The owner's records, replaced after each persisted transition.
    jobs: Arc<Mutex<BTreeMap<String, JobRecord>>>,
    /// The IPC server's serve thread (design part 4.4).
    serve: JoinHandle<()>,
    /// Raised to end the serve thread.
    serve_stop: Arc<AtomicBool>,
    /// The transport the serve thread accepts from; `stop` closes it.
    ipc: Arc<dyn IpcTransport>,
    /// The owner's clients; `stop` drains their writers.
    clients: Arc<Clients>,
    /// The console mirror's drain, when the engine has a console; `stop` waits for it (review round 1 of pull request
    /// 3, V5).
    mirror: Option<MirrorDrain>,
}

impl EngineHandle {
    /// Writes `line` to engine.log. Def: the desktop app's engine part, task 5. Use: `native::start_engine`,
    /// `native::run`.
    #[cfg(windows)]
    pub(crate) fn log(&self, line: &str) {
        self.store.log(line);
    }

    /// `job_summary` of each job's record, by id (design part 9.3). Def: T22. Use: T22 to T29.
    pub fn jobs(&self) -> Vec<JobSummary> {
        lock(&self.jobs).values().map(job_summary).collect()
    }

    /// Whether the owner, after the last message it handled, had a step, a lookup round, a cleanup pass (design part
    /// 5.9), a dataset copy or a recordings refresh (design part 7.5) outstanding; false once it has shut down. While
    /// it is busy the testkit's `settle` asks for 2 s of quiet instead of 300 ms, and waits no longer than that for it
    /// to clear (Ruling R24.c1); what a copy or a refresh writes, under the tuning root and the staging level markers,
    /// is not among `settle`'s marks. Def: T24, T4-11. Use: T24 to T29, T4-11.
    #[cfg(any(test, feature = "testkit"))]
    pub(crate) fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    /// Asks the owner for one cleanup pass (design part 5.9): it sends `Msg::Cleanup`, which a running pass drops.
    /// Def: T4-11. Use: T4-11.
    #[cfg(any(test, feature = "testkit"))]
    pub(crate) fn cleanup_now(&self) {
        let _ = self.sender.send(Msg::Cleanup);
    }

    /// Sends `Msg::RoomAsk` for `for_job` on `volume` with `ask` and gives the channel of its answer (design part 9.5).
    /// Def: T35-13 fix round 1. Use: T35-13.
    #[cfg(any(test, feature = "testkit"))]
    pub(crate) fn ask_room(&self, for_job: &str, volume: &str, free: u64, ask: Ask) -> Receiver<Option<RoomGrant>> {
        let (reply, answer) = channel();
        let (for_job, volume) = (for_job.to_string(), volume.to_string());
        let _ = self.sender.send(Msg::RoomAsk { for_job, volume, free, ask, reply });
        answer
    }

    /// Sends `Msg::RoomDone` as an asker does (ruling T35-E32). Def: T35-E32. Use: T35-E32.
    #[cfg(any(test, feature = "testkit"))]
    pub(crate) fn room_done(&self, volume: &str, job: &str, end: RoomEnd) {
        let _ = self.sender.send(Msg::RoomDone { volume: volume.to_string(), job: job.to_string(), end });
    }

    /// Sends `Msg::PartFailed` as the thread of `part` does. Def: the installer's watcher, task 2. Use: the same.
    #[cfg(any(test, feature = "testkit"))]
    pub(crate) fn part_failed(&self, part: &'static str) {
        let _ = self.sender.send(Msg::PartFailed(part));
    }

    /// Sends `Msg::Pace` as a step does.
    #[cfg(test)]
    pub(crate) fn pace_news(&self, job: &str, generation: u64, news: News) {
        let _ = self.sender.send(Msg::Pace { job: job.to_string(), generation, news });
    }

    /// Sends `Msg::TuningCopy` (design part 7.5). Def: T5-19. Use: T5-19.
    #[cfg(any(test, feature = "testkit"))]
    pub(crate) fn copy_now(&self) {
        let _ = self.sender.send(Msg::TuningCopy);
    }

    /// Polls `jobs` every 20 ms until `done` holds, and gives true; false once `timeout` has passed. Def: T22. Use: T22
    /// to T29.
    pub fn wait_until(&self, timeout: Duration, done: &dyn Fn(&[JobSummary]) -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if done(&self.jobs()) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(WAIT_POLL);
        }
    }

    /// A handle that asks this engine's owner for a shutdown from any thread (design part 3.8; engine.md:581 (a)).
    /// Def: T3-10. Use: T3-10, T3-23.
    pub fn shutdown_handle(&self) -> ShutdownHandle {
        ShutdownHandle { sender: self.sender.clone() }
    }

    /// True once the owner thread has left its loop, after a `shutdown` request, a stop or a part that failed
    /// (`Msg::PartFailed`); false when `timeout` passed first; None waits without a limit (engine.md:581 (b)). It waits
    /// on `owner_done`, which the owner thread's end closes, a panic included, so it wakes once, when the thread ends,
    /// and never polls (review round 1 of pull request 3, R35). Def: T3-10, PR #14 review round 1 (R35). Use: T3-10,
    /// T3-23.
    pub fn wait_for_exit(&self, timeout: Option<Duration>) -> bool {
        match timeout {
            None => {
                let _ = self.owner_done.recv();
                true
            }
            Some(timeout) => !matches!(self.owner_done.recv_timeout(timeout), Err(RecvTimeoutError::Timeout)),
        }
    }

    /// Whether the owner took a stop that somebody asked for (WR-R7): a `shutdown` request, or `ShutdownHandle`'s. Read
    /// it once `wait_for_exit` has returned. False then means that the engine ended by itself. Def: the installer's
    /// watcher, task 2. Use: `native::run_with`.
    pub fn stop_asked(&self) -> bool {
        self.asked.load(Ordering::SeqCst)
    }

    /// Cancels every running step's CancelToken (CheckSpace and Eject included), drops their results, writes the
    /// engine.log line `engine stopped` and joins every thread it started but an arrival's walk, a client's reader and
    /// writer, which end with the client (design part 3.5, R22.10), and a notifier still delivering after
    /// `NOTIFY_DRAIN_S`. First `stop` raises the sink's stop flag, so the sink skips its waits and gives each
    /// notification still queued one attempt per channel (design part 8.6; Ruling T4-R13). The serve thread ends next:
    /// `stop` closes the transport, which ends its waiting `accept` (engine.md:581 (a); Ruling W10), so no client
    /// connects while the engine stops; then the drive thread, so every drive event it handed over is handled before
    /// the owner stops; then the cleanup's schedule thread (design part 5.9), so it sends no more; the owner then waits
    /// for every step, recording, eject, check and cleanup pass it started, and without a bound for a start of the
    /// desktop app that is under way, so that none comes after `stop` has returned, closes every client, and the
    /// notifier delivers what was raised, waited for at most `NOTIFY_DRAIN_S` (spec 12: a restart loses a
    /// notification still being retried). Last, `stop` waits at most `CLIENT_DRAIN` for the closed clients' writers to
    /// write what was queued, such as `shutdown`'s `ok` (design parts 3.8, 9.4), and without a bound for the thread
    /// that opens the menu runtime's folder to the container (MR3-R10), since a process that ends while Windows hands
    /// the entry on would leave files without it that no later look finds; it writes `engine stopped`, then waits at
    /// most CONSOLE_DRAIN for the console mirror (review round 1 of pull request 3, V5). An arrival still waiting for
    /// its volume is not waited for: it only reads, and its late result goes nowhere. The relay's refetch thread is not
    /// waited for either (PR #15 review round 1, R1), nor a `review` worker, which only reads (phase 3 design, part
    /// 6.2). A step, recording or eject that panics still reports (R22.11), so stop never waits on one. A panic at that
    /// access entry is a line of the engine's log, as an eject's is, and no `Err` here. A notifier still retrying when
    /// the drain bound passes may append its `was not delivered` lines after `engine stopped`. Err when the serve,
    /// drive or owner thread panicked.
    /// Def: T22, T3-10, PR #14 review round 1 (V5), T4-11, T4-12, P3-T9. Use: T22 to T29, T3-23, T4-11, T4-12.
    pub fn stop(self) -> io::Result<()> {
        let EngineHandle {
            sender,
            owner,
            drive,
            drive_stop,
            cleanup_stop,
            cleanup_schedule,
            access_entry,
            notifier_done,
            notify_stop,
            store,
            serve,
            serve_stop,
            ipc,
            clients,
            mirror,
            ..
        } = self;
        if let Some(notify_stop) = &notify_stop {
            notify_stop.store(true, Ordering::SeqCst);
        }
        serve_stop.store(true, Ordering::SeqCst);
        ipc.close();
        let served = serve.join();
        drive_stop.store(true, Ordering::SeqCst);
        let drive = drive.join();
        drop(cleanup_stop);
        let schedule = cleanup_schedule.map(JoinHandle::join);
        let _ = sender.send(Msg::Stop);
        drop(sender);
        let owner = owner.join();
        let _ = notifier_done.recv_timeout(Duration::from_secs(NOTIFY_DRAIN_S));
        clients.drain(CLIENT_DRAIN);
        let _ = access_entry.join();
        store.log("engine stopped");
        if let Some(mirror) = &mirror {
            let _ = mirror.drain(CONSOLE_DRAIN);
        }
        if served.is_err() || drive.is_err() || owner.is_err() || schedule.is_some_and(|joined| joined.is_err()) {
            return Err(io::Error::other("lazymkv-engine: an engine thread panicked"));
        }
        Ok(())
    }
}

/// Asks the owner for a shutdown as a `shutdown` request with no client does (design part 3.8: Ctrl+C in a console
/// run is a forced shutdown). It sends `Msg::Request` with `client: NO_CLIENT`, `id: None` and
/// `request: Request::Shutdown { force, .. }` with the reason `stop` and no wait, so the reply goes nowhere; a send to
/// an owner that has stopped does nothing. Def: T3-10. Use: T3-10, T3-23.
#[derive(Clone)]
pub struct ShutdownHandle {
    /// The owner thread's channel.
    sender: Sender<Msg>,
}

impl ShutdownHandle {
    /// See the struct. Def: T3-10. Use: T3-10, T3-23.
    pub fn shutdown(&self, force: bool) {
        let request = Request::Shutdown { force, wait: false, reason: StopReason::Stop };
        let _ = self.sender.send(Msg::Request { client: NO_CLIENT, id: None, request });
    }
}

/// A step's changes to its job's record and the events it feeds before its own result, taken by the owner with the
/// step's result (design part 5.2). The edits are persisted in the first transition the report feeds, a posted event's
/// or else the result's, and only there: a transition that cannot be persisted drops them (R22.3; the final review of
/// review round 1, S1, RR1-16). Def: T22. Use: T23, T24.
#[derive(Clone, Default)]
pub(crate) struct Outbox(Arc<Mutex<BTreeMap<String, Posted>>>);

/// One edit of a job's record that a step posted (design part 5.2). Def: PR #6 review (RR1-16). Use: owner.rs.
pub(crate) type RecordEdit = Box<dyn FnOnce(&mut JobRecord) + Send>;

/// What a step posted for its job (design part 5.2). Def: T22. Use: T23, T24.
#[derive(Default)]
pub(crate) struct Posted {
    /// Edits of the job's record, applied in order.
    pub(crate) edits: Vec<RecordEdit>,
    /// Events fed, in order, before the step's own result.
    pub(crate) first: Vec<Event>,
}

impl Outbox {
    /// Posts an edit of `job`'s record (design part 5.2). Def: T22. Use: T23, T24.
    pub(crate) fn edit(&self, job: &str, edit: impl FnOnce(&mut JobRecord) + Send + 'static) {
        lock(&self.0).entry(job.to_string()).or_default().edits.push(Box::new(edit));
    }

    /// `edit` for a step with the token `cancel`: posts nothing and gives false once it is cancelled (R22.11). The
    /// token is read under the outbox's lock, so after a cancel one `take` has every edit that the step ever posts
    /// through here. `edit` and `feed_first` do not ask for the token, so what they post can come after that `take`.
    /// Def: what-to-keep plan 6, T5. Use: steps.rs.
    pub(crate) fn edit_unless(
        &self,
        cancel: &CancelToken,
        job: &str,
        edit: impl FnOnce(&mut JobRecord) + Send + 'static,
    ) -> bool {
        let mut posted = lock(&self.0);
        if cancel.is_cancelled() {
            return false;
        }
        posted.entry(job.to_string()).or_default().edits.push(Box::new(edit));
        true
    }

    /// Posts an event fed before the step's result (design part 5.2). Def: T22. Use: T23, T24.
    pub(crate) fn feed_first(&self, job: &str, event: Event) {
        lock(&self.0).entry(job.to_string()).or_default().first.push(event);
    }

    /// Everything posted for `job`, in order; empties the job's entry (design part 5.2). Def: T22. Use: T22, T23, T24.
    pub(crate) fn take(&self, job: &str) -> Posted {
        lock(&self.0).remove(job).unwrap_or_default()
    }
}

/// The disc-phase token and its one FIFO queue (design part 5.4, L2). Def: T22. Use: T22, T25, T26.
#[derive(Default)]
pub(crate) struct DiscToken {
    /// The job that may run a disc-phase step, if any.
    holder: Option<String>,
    /// What waits for the token, in the order it came.
    queue: VecDeque<Waiting>,
    /// Whether no job gets the token (`pause`).
    paused: bool,
}

/// What waits for the disc-phase token, in one queue (design part 5.4, way (d)). Def: T22. Use: T22, T25, T26.
pub(crate) enum Waiting {
    /// A fingerprinted arrival whose routing needs the token: a new job, or a disc routed with MediaArrived.
    Arrival(Arrival),
    /// A Retry of the failed job, whose failed step is a disc-phase step (design part 9.4, L3).
    Retry(String),
    /// An event that takes the job into a state that keeps the token (`needs_token`), with the event: the return of a
    /// waiting job to a disc-phase state or to Extracting (design parts 3.7, 5.10; T36-R23), or an approval or Retry
    /// into Extracting that the file-phase slot has granted (T36-R16).
    Return(String, Event),
}

impl DiscToken {
    /// The job holding the token (design part 5.4). Def: T22. Use: T22, T25, T26.
    pub(crate) fn holder(&self) -> Option<&str> {
        self.holder.as_deref()
    }

    /// While `paused`, a job that has no token gets none, and the queue gives nothing: a new disc waits as it does
    /// behind another disc. A job or a check that has the token keeps it and gives it back as ever, and a MakeMKV check
    /// may still take it (`CHECK_HOLDER`), since `lazymkvctl selftest` is to answer as usual (WR-R14). Def: the
    /// installer's watcher, task 4. Use: the same, and `shutdown` with `force`.
    pub(crate) fn pause(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Takes the token for `job`: true when it was free, or is already held by `job` (design part 5.4); a free one is
    /// not given while `pause` says so. Def: T22. Use: T22, T25, T26.
    pub(crate) fn take(&mut self, job: &str) -> bool {
        match &self.holder {
            Some(holder) => holder == job,
            None if self.paused && job != CHECK_HOLDER => false,
            None => {
                self.holder = Some(job.to_string());
                true
            }
        }
    }

    /// Hands the token to `holder`, a sentinel that is never a job ID, so that a job's release leaves it held
    /// (`KILLED_HOLDER`, design part 5.3). Def: T22. Use: T22.
    pub(crate) fn hold_for(&mut self, holder: &str) {
        self.holder = Some(holder.to_string());
    }

    /// Queues `waiting` behind everything already waiting (design part 5.4). Def: T22. Use: T22, T25, T26.
    pub(crate) fn wait(&mut self, waiting: Waiting) {
        self.queue.push_back(waiting);
    }

    /// Takes every queued arrival of `drive` out of the queue: a queued disc that is removed leaves it (design part
    /// 5.4). True when one was queued. Def: T22. Use: T22, T25, T26.
    pub(crate) fn remove_drive(&mut self, drive: &str) -> bool {
        let before = self.queue.len();
        self.queue.retain(|waiting| match waiting {
            Waiting::Arrival(arrival) => arrival.drive != drive,
            Waiting::Retry(_) | Waiting::Return(..) => true,
        });
        self.queue.len() != before
    }

    /// Takes every queued Retry or return of `job` out of the queue, so none is delivered later (phase 3 design, part
    /// 6.8: a discarded job leaves the queue); an arrival stays. Def: P3-T10. Use: P3-T15, P3-T16.
    pub(crate) fn forget(&mut self, job: &str) {
        self.queue.retain(|waiting| match waiting {
            Waiting::Retry(id) | Waiting::Return(id, _) => id != job,
            Waiting::Arrival(_) => true,
        });
    }

    /// Takes every Retry and return out of the queue, in its order, each as its job and the event the job is to be fed;
    /// an arrival stays. Def and use: the installer's watcher, task 5.
    pub(crate) fn take_events(&mut self) -> Vec<(String, Event)> {
        let mut events = Vec::new();
        for waiting in std::mem::take(&mut self.queue) {
            match waiting {
                Waiting::Retry(id) => events.push((id, Event::Retry)),
                Waiting::Return(id, event) => events.push((id, event)),
                arrival => self.queue.push_back(arrival),
            }
        }
        events
    }

    /// The arrivals that wait in the queue. Use: `Owner::disc_in_line`.
    fn arrivals(&self) -> impl Iterator<Item = &Arrival> {
        self.queue.iter().filter_map(|waiting| match waiting {
            Waiting::Arrival(arrival) => Some(arrival),
            Waiting::Retry(_) | Waiting::Return(..) => None,
        })
    }

    /// Whether a Retry or return of `job` waits in the queue (design part 5.4). Def: T26. Use: T26.
    pub(crate) fn queued_job(&self, job: &str) -> bool {
        self.queue.iter().any(|waiting| match waiting {
            Waiting::Retry(id) | Waiting::Return(id, _) => id == job,
            Waiting::Arrival(_) => false,
        })
    }

    /// Whether an arrival of `drive` waits in the queue (design part 5.4). Def: T26. Use: T26.
    pub(crate) fn queued_arrival(&self, drive: &str) -> bool {
        self.queue.iter().any(|waiting| matches!(waiting, Waiting::Arrival(arrival) if arrival.drive == drive))
    }

    /// After a transition of `job`: releases the token when `job` holds it and `keeps_token` is false, then, while the
    /// token is free, pops the next in the queue (design part 5.4, L2). Def: T22. Use: T22, T25, T26.
    pub(crate) fn after(&mut self, job: &str, state: &State, actions: &[Action]) -> Option<Waiting> {
        if self.holder.as_deref() == Some(job) && !keeps_token(state, actions) {
            self.holder = None;
        }
        self.next_free()
    }

    /// The next in the queue while the token is free and not paused, else None.
    fn next_free(&mut self) -> Option<Waiting> {
        if self.holder.is_none() && !self.paused {
            self.queue.pop_front()
        } else {
            None
        }
    }
}

/// True while the job may still run a `makemkvcon`: a state that `needs_token` whose actions do not include
/// WaitForDisc (design part 5.4, L2: the token is released on any wait, on WaitForDisc, and when the disc phase ends
/// or fails; T36-R16: an extraction keeps it until it leaves Extracting or waits). Def: T22. Use: T22, T25, T26.
/// Changed: phase 3 pull request 6, Task 11 (Extracting).
pub(crate) fn keeps_token(state: &State, actions: &[Action]) -> bool {
    needs_token(state) && !actions.contains(&Action::WaitForDisc)
}

/// Whether `event` takes a job in `state` into a state that `needs_token`. Def: phase 3 pull request 6, Task 11.
/// Use: `Owner::grant_next`.
fn into_token_state(state: &State, event: &Event) -> bool {
    reduce(state, event).is_ok_and(|(new, _)| needs_token(&new))
}

/// The states whose steps run `makemkvcon`, which spec 10.4 runs one at a time, so a job enters them only holding the
/// disc phase's token: the disc-phase states and Extracting, whose extraction reads the copy with `makemkvcon`
/// (T36-R16). Def: phase 3 pull request 6, Task 11. Use: `keeps_token`, `Owner::deliver`, `Owner::grant_next`.
pub(crate) fn needs_token(state: &State) -> bool {
    state.is_disc_phase() || *state == State::Extracting
}

/// Whether a job in `state` has passed the disposition gate and is on its way to filing, or filed (T42-E21): Decided,
/// Remuxing, Verified or Filed, or a waiting state that returns to one of them. A held, failed or discarded job is
/// not. Def: phase 4 pull request 2, fix wave. Use: `sessions_at_a_discard`.
fn past_the_gate(state: &State) -> bool {
    match state {
        State::Decided { .. } | State::Remuxing | State::Verified | State::Filed => true,
        State::AwaitingShare { return_to }
        | State::AwaitingSpace { return_to }
        | State::AwaitingMakeMkv { return_to }
        | State::AwaitingNetwork { return_to }
        | State::AwaitingLookup { return_to }
        | State::AwaitingTool { return_to } => past_the_gate(return_to),
        _ => false,
    }
}

/// Whether an event whose transition from `state` could not be persisted is kept and fed again at the refeed timer
/// (Rulings W23, T3-20-b; review round 1 of pull request 3, R27): any event of Planned or RipVerified; a FilePhaseSlot;
/// an Ejected job's LookupPending; an AwaitingLookup job's LookupPending, LookupAnswered or EngineRestart, whose loss
/// ends the hourly timer chain; an AwaitingMakeMkv job's MakeMkvChanged, whose change MakeMKV's state has already
/// recorded, so neither the next timed check nor a restart sees it again (the one that a retry gives for a check that
/// passed is kept with it); the HoldForReview of a job Ejected after its copy, which nothing but a restart feeds again
/// (T36-R24). Not kept: another return a `retry` re-check gives (ShareBack, SpaceFreed, ToolFound), which the next
/// retry checks afresh; a Retry or approval delivered with the slot, which `grant_next` (or `deliver`, for one that
/// waited for the token) undoes (V1 of pull request 2's round); a RipAgain, which would replace a kept LookupPending in
/// `refeed`'s one entry per job.
fn kept_on_refusal(state: &State, event: &Event) -> bool {
    match (state, event) {
        (State::Planned { .. } | State::RipVerified { .. }, _) | (_, Event::FilePhaseSlot) => true,
        (State::Ejected { after_copy: false }, Event::LookupPending) => true,
        (State::Ejected { after_copy: true }, Event::HoldForReview { .. }) => true,
        (State::AwaitingLookup { .. }, Event::LookupPending | Event::LookupAnswered | Event::EngineRestart { .. }) => {
            true
        }
        (State::AwaitingMakeMkv { .. }, Event::MakeMkvChanged) => true,
        _ => false,
    }
}

/// The serde tag of `action`, the name `transitions.jsonl` writes (design part 7.3). Def: T22. Use: T22, T26.
pub(crate) fn action_tag(action: &Action) -> String {
    serde_json::to_value(action)
        .ok()
        .and_then(|value| value["action"].as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The serde tag of `event`, the name `transitions.jsonl` writes (design part 7.3).
fn event_tag(event: &Event) -> String {
    serde_json::to_value(event).ok().and_then(|value| value["event"].as_str().map(str::to_string)).unwrap_or_default()
}

/// Whether `event` is a user's answer to a job's sheet: an approval, or a change of a filed job. A Retry waits for the
/// slot as they do and is none (RF-R5). Def: the review page's answers, task 2.
fn is_answer(event: &Event) -> bool {
    matches!(event, Event::ReviewApproved { .. } | Event::ReFinalise { .. })
}

/// The detail of a note a RecordNote action adds (spec 10.2, 6.3).
fn note_detail(note: Note) -> String {
    match note {
        Note::LabelRuleUnavailable => {
            "no Java runtime was found, so label rule 8.3.2 does not apply (spec 10.2)".to_string()
        }
        // Sentence 10: a copy's scan that fails or matches nothing, a second read failure and a DVD all fall back.
        Note::DirectModeFallback => "the whole-disc copy could not be used, so the job switched to direct mode for its \
                                     most likely titles (spec 6.3); job.log says why"
            .to_string(),
        Note::TuningEvidencePending => {
            "tuning_root was unreachable or short of space, so the tuning evidence is copied once it answers (spec 7)"
                .to_string()
        }
        other => other.as_str().to_string(),
    }
}

/// Adds `note` with its detail unless the job already holds it, keeping the notes sorted by note (S41).
fn add_note(notes: &mut Vec<Noted>, note: Note) {
    if !notes.iter().any(|noted| noted.note == note) {
        notes.push(Noted { note, stream: None, detail: note_detail(note) });
    }
    notes.sort_by_key(|noted| noted.note);
}

/// A new job's record (design part 7.3): no plan, no titles, no notes, created and updated `now`.
fn new_record(id: &str, meta: &DiscMeta, drive: &str, now: u64) -> JobRecord {
    JobRecord {
        format: JOB_FORMAT.to_string(),
        id: id.to_string(),
        fingerprint: meta.fingerprint.clone().unwrap_or_default(),
        disc_id: meta.disc_id.clone(),
        drive: drive.to_string(),
        created_unix: now,
        updated_unix: now,
        state: State::Detected,
        message: None,
        rip_again: false,
        profile: JOB_PROFILE_FILE.to_string(),
        plan: None,
        titles: Vec::new(),
        filed_unix: None,
        collisions: Vec::new(),
        notes: Vec::new(),
        tuning_copy: None,
        rip_deleted_unix: None,
        copy_read_failures: 0,
        titles_read: 0,
        unread: false,
    }
}

/// Whether a `review_action` field gives nothing: absent, null, or an empty object or array (design part 9.4, as phase
/// 2 read `overrides`). Def: P3-T8. Use: P3-T12, P3-T14, P3-T16.
fn is_empty_value(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Object(fields)) => fields.is_empty(),
        Some(Value::Array(items)) => items.is_empty(),
        Some(_) => false,
    }
}

/// What the owner thread hands `local_doc` besides the job's local files (phase 4 design, parts 8.2, 8.6): the job's
/// settings (`Owner::with_missing_folder`'s for a held job without its folder), the identity and season the document is
/// built for, the record in hand for that identity (`Owner::record_in_hand`), and the stored season sessions and show
/// order, read from the engine's own data folder. Def: phase 4 pull request 3, Task 7.
struct DocFacts {
    settings: Settings,
    with: ReviewWith,
    tmdb: Option<TmdbRecord>,
    sessions: Vec<SeasonSession>,
    session_order: Vec<i64>,
}

/// An approval's answers and labels checked against the held job's review document (phase 3 design, parts 6.2, 6.4,
/// 6.6), giving that document and the labels' entries at `time_unix`. It is also the check of a `refinalise` on a filed
/// job. The document is built from local files only (`local_doc`) with `facts`, which the caller builds for the
/// answers' identity and season (phase 4 design, part 8.6), so a show's answers are checked against that show's sheet.
/// Err is `build`'s, `check_after`'s or `label_entries`' refusal, or `<scan.txt>: <reason>`. Def: P3-T8. Use: P3-T12,
/// P3-T14, P3-T16. Changed: phase 4 pull request 3, Task 7; the what-to-keep design's plan 3.
fn review_answers(
    record: &JobRecord,
    job_dir: &Path,
    facts: &DocFacts,
    answers: &Overrides,
    labels: &[ReviewLabel],
    time_unix: u64,
) -> Result<(ReviewDoc, Vec<LabelEntry>), Refusal> {
    let doc = local_doc(record, job_dir, facts)?;
    review_doc::check_after(&doc, &answers_before(record, job_dir, &facts.settings)?, answers)?;
    let entries = label_entries(&doc, labels, time_unix)?;
    Ok((doc, entries))
}

/// The answers that a held job's earlier approvals gave, from its `review.json`, for `review_doc::check_after`: while
/// the job waits for its place it can be approved again, and `review_store::record` merges the new answers with these.
/// None for a job without the answers on what to keep, whose sound is not judged, and for a filed job, whose sheet
/// shows what its earlier answers made of it. Err is the reader's sentence for a file that does not read: `record` and
/// the job's next decision would stop at it too. The what-to-keep design, plan 3, KC-9.
fn answers_before(record: &JobRecord, job_dir: &Path, settings: &Settings) -> Result<Overrides, String> {
    let held = matches!(record.state, State::NeedsReview { .. });
    if !held || !has_answers_on_what_to_keep(settings) {
        return Ok(Overrides::default());
    }
    review_store::saved(job_dir)
}

/// Whether a job's own settings have the answers on what to keep. Only such a job's reviews record what was asked and
/// what the user named (the what-to-keep design, plan 3, KP3-R1 and KP3-R9).
fn has_answers_on_what_to_keep(settings: &Settings) -> bool {
    settings.keep.is_some()
}

/// What a review of `doc` records beside its answers (the what-to-keep design, plan 3, KP3-R9): the IDs that the sheet
/// asked about (`review_doc::asked_items`), and `named` as the request gave it. `answers_of` reads `named` against the
/// sheet and its refusal is the Err; the overrides it gives are not used, since a group's answer is repeated there also
/// for a title that Enter answered. The owner has no folder list for a film or show that is not the job's own, since it
/// reads no share: the word for the folder is then checked for its shape alone (`review_doc::check_folder_word`), and
/// Decide looks whether the folder that the answers name is there. `named` says who decided, not what (KP3-E12): a
/// word in it that contradicts the request's answers changes nothing, and of the words only "default" is read later
/// (`decision::Made`). Both are empty for a job whose own settings have no answers on what to keep.
fn asked_and_named(
    doc: &ReviewDoc,
    settings: &Settings,
    named: BTreeMap<String, String>,
) -> Result<(Vec<String>, BTreeMap<String, String>), Refusal> {
    if !has_answers_on_what_to_keep(settings) {
        return Ok(Default::default());
    }
    let mut words = named.clone();
    if doc.folder.is_none() {
        words.remove(review_doc::FOLDER_ID).map_or(Ok(()), |word| review_doc::check_folder_word(&word))?;
    }
    review_doc::answers_of(doc, &Vec::from_iter(words))?;
    Ok((review_doc::asked_items(doc).into_iter().collect(), named))
}

/// The refusal of a request with nothing in it (`left_as_it_stands`), for a re-filing.
fn kept_or_discarded(store: &Store, record: &JobRecord, job_dir: &Path, facts: &DocFacts) -> Result<(), Refusal> {
    left_as_it_stands(store, record, job_dir, facts).map(|_| ())
}

/// The document of a request with no answer and no label, or its refusal: `check_after`'s refusal of no answer beside
/// those of `answers_before` on the job's document, which on a show's sheet with an episode still waiting for a number
/// is sentence 24 (T43-R12). The document is built as `review_answers` builds it, with `facts`; one that cannot be
/// built refuses nothing here, as such a request checks no answer against it (phase 2 took an empty approval with no
/// document; T34-E14): the answer is None then, so what it would have asked is not known, and `store`'s engine.log gets
/// the line `<id>: the review document could not be built to check the request: <error>`. But a plan held for
/// `tv_unmapped` holds suggested numbers, which approving as it stands would file with no word from the owner (design
/// part 8.3), and a job held for `episode_misnumbered` holds TheDiscDB's wrong ones (PU-2): while the job is held, its
/// request is refused with the build's error (T43-E58); a filed job's is not, so `refinalise` still says
/// `nothing_to_refile` (T43-E62). Def: phase 3 pull request 4, Task 7. Changed: phase 4 pull request 3, Task 7, and the
/// final review's fix wave and its correction round; phase 4b, PU-2.
fn left_as_it_stands(
    store: &Store,
    record: &JobRecord,
    job_dir: &Path,
    facts: &DocFacts,
) -> Result<Option<ReviewDoc>, Refusal> {
    match local_doc(record, job_dir, facts) {
        Ok(doc) => {
            let earlier = answers_before(record, job_dir, &facts.settings)?;
            review_doc::check_after(&doc, &earlier, &Overrides::default()).map(|()| Some(doc))
        }
        Err(error) if held_for_its_numbers(record) => Err(error),
        Err(error) => {
            store.log(&format!("{}: the review document could not be built to check the request: {error}", record.id));
            Ok(None)
        }
    }
}

/// Whether `record` is held for review with a plan held for `tv_unmapped` (T43-E58, T43-E62) or a title held for
/// `episode_misnumbered` (PU-2).
fn held_for_its_numbers(record: &JobRecord) -> bool {
    let unmapped = record.plan.as_ref().is_some_and(|plan| plan.reviews.contains(&ReviewReason::TvUnmapped));
    let mut decisions = record.titles.iter().filter_map(|title| title.decision.as_ref());
    let misnumbered = decisions.any(|decision| decision.misnumbered.is_some());
    (unmapped || misnumbered) && matches!(record.state, State::NeedsReview { .. })
}

/// The disc of the job folder's `scan.txt`, read as `Step::planned_scan` reads it.
fn job_scan(job_dir: &Path) -> Result<Disc, String> {
    let path = job_dir.join("scan.txt");
    let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    disc(&parse(&String::from_utf8_lossy(&bytes))).map_err(|error| format!("{}: {error}", path.display()))
}

/// The line a `film_too_short` hold's message says of the film's length, as the sheet says it; None when no decision
/// has the lengths or scan.txt cannot be read.
fn short_film_line(record: &JobRecord, settings: &Settings, job_dir: &Path) -> Option<String> {
    let short = record.titles.iter().find_map(|title| title.decision.as_ref()?.short)?;
    let scanned = job_scan(job_dir).ok()?;
    Some(review_cuts::held_short_line(record.plan.as_ref()?, &scanned, settings, short))
}

/// Whether the job's folder.json says that a library folder that was picked for its film or show is gone; not when it
/// does not read (`job_work_folder`).
fn picked_folder_gone(job_dir: &Path) -> bool {
    job_work_folder(&Ctx::from_process(), job_dir).is_some_and(|folder| folder.gone.is_some())
}

/// The job's review document from local files only: the record and the job folder's `scan.txt` (`job_scan`), saved
/// search (`job_search`; T34-R12) and folder.json (`job_work_folder`, which says nothing on a document for another film
/// or show than the job's own), with `facts`, and no staged paths,
/// subtitle lines, unread reasons, colliding files or empty paths, since the owner thread never reads a share; a
/// collision item needs only the decision's path and its `path_collision` reason. It is the document to check answers
/// against (`review_doc::build_to_check`), since the request does not say whether the sheet was asked for with `--all`.
/// Def: P3-T8 (from `review_answers`). Use: phase 3 pull request 4, Task 7. Changed: phase 4 pull request 3, Tasks 4
/// and 7.
fn local_doc(record: &JobRecord, job_dir: &Path, facts: &DocFacts) -> Result<ReviewDoc, Refusal> {
    let scanned = job_scan(job_dir)?;
    let (staged, collisions) = (BTreeMap::new(), BTreeMap::new());
    let (lines, unread) = (BTreeMap::new(), BTreeMap::new());
    let nothing_at = BTreeSet::new();
    let search = job_search(job_dir);
    let folder = job_work_folder(&Ctx::from_process(), job_dir);
    let inputs = DocInputs {
        record,
        disc: &scanned,
        staged: &staged,
        lines: &lines,
        unread: &unread,
        collisions: &collisions,
        nothing_at: &nothing_at,
        all: false,
        rip: RipCheck::Kept,
        search: search.as_ref(),
        with: facts.with.clone(),
        tmdb: facts.tmdb.as_ref(),
        tmdb_missing: None,
        folder: folder.as_ref(),
        sessions: &facts.sessions,
        session_order: &facts.session_order,
        settings: &facts.settings,
    };
    review_doc::build_to_check(&inputs)
}

/// The identity and season a document checked against `answers` is built for (phase 4 design, part 8.6): the
/// answers' own, each None standing as the job has it. The disc's first episode is no answer: the answers give each
/// title its numbers (PU-15). Def: phase 4 pull request 3, Task 7.
fn answered_with(answers: &Overrides) -> ReviewWith {
    ReviewWith { identity: answers.identity, season: answers.season, first: None }
}

/// The reasons an approval or a re-filing approves (PU-1, PU-2): `shown`, the reasons of the sheet it answers, without
/// `film_too_short` and `episode_length_off` when `answers` name another film or show than `planned`, the plan's, since
/// those reasons were given for lengths measured against the plan's film or its show's episodes. The plan's own named
/// again keeps them. `episode_misnumbered` needs no place in the list: under another show the plan holds no names from
/// TheDiscDB, so the reason cannot be raised again. `answers` are the job's merged ones, as `review.json` holds or will
/// hold them, not the request's alone: Decide plans from those, and an earlier approval may have saved another film or
/// show and still wait for the slot, or be lost. No job is held for ever by it: Decide posts the plan it makes from
/// those answers, so after its hold the plan's film or show is the saved one and the next approval keeps the reason.
/// Def: phase 4b, Tasks 5 and 8b.
fn approved_with(planned: Option<TmdbIdentity>, answers: &Overrides, shown: &[ReviewReason]) -> Vec<ReviewReason> {
    let another = answers.identity.is_some() && answers.identity != planned;
    let measured = [ReviewReason::FilmTooShort, ReviewReason::EpisodeLengthOff];
    shown.iter().copied().filter(|reason| !another || !measured.contains(reason)).collect()
}

/// The kind the job `record` files as with `identity` answered (`review_tv::sheet_kind`): the answer's, else its
/// plan's. None with neither, for a job that is not planned.
fn files_as(record: &JobRecord, identity: Option<TmdbIdentity>) -> Option<Kind> {
    let with = ReviewWith { identity, ..ReviewWith::default() };
    record.plan.as_ref().map(|plan| review_tv::sheet_kind(plan, &with))
}

/// What job.log says of a job that is decided again since the folder of its film or show is known (LF-R13).
const FOLDER_KNOWN: &str =
    "library folder: the folder of this film or show is known now, so the job is decided again";

/// Whether `job` is held after its decisions for the library folder and for nothing else (LF-R13): that is its one
/// review reason, and without it every title would have been filed (`decision::disposition`). A reason that the user
/// approved while the folder was open is still in the decisions, so such a job waits for its own answer.
fn waits_for_the_folder_alone(job: &Job) -> bool {
    let is_held = matches!(job.record.state, State::NeedsReview { held: Held::DispositionGate });
    let mut decisions = job.record.titles.iter().filter_map(|title| title.decision.as_ref());
    let would_file =
        |decision: &FileDecision| disposition(&decision.confidences, &[], &job.settings) == Disposition::AutoFile;
    is_held && job_summary(&job.record).review_reasons == [ReviewReason::FolderFound] && decisions.all(would_file)
}

/// The film or show the job's plan names, as `approved_with` takes it. Def: phase 4b, Task 5.
fn planned_film(record: &JobRecord) -> Option<TmdbIdentity> {
    record.plan.as_ref().and_then(|plan| plan.identity.tmdb)
}

/// The show or film an approval's answers need the record of, with the seasons they name (T43-R13): the answered
/// identity, else, when the answers name a season, the plan's show. The seasons are the answered season first, then
/// each season an episode answer names, sorted and once each; none for a film. None when there is no such identity.
/// Def: phase 4 pull request 3, Task 7.
fn answers_need(plan: Option<&Plan>, answers: &Overrides) -> Option<(TmdbIdentity, Vec<u32>)> {
    let mut named: Vec<u32> = answers
        .titles
        .iter()
        .filter_map(|entry| match &entry.role {
            TitleRole::Episodes { season, .. } => Some(*season),
            _ => None,
        })
        .collect();
    named.sort_unstable();
    named.dedup();
    let mut seasons: Vec<u32> = answers.season.into_iter().collect();
    seasons.extend(named.into_iter().filter(|season| Some(*season) != answers.season));
    let plans_show = || plan.and_then(|plan| plan.identity.tmdb).filter(|identity| identity.kind == TmdbKind::Tv);
    let identity = match answers.identity {
        Some(identity) => identity,
        None if !seasons.is_empty() => plans_show()?,
        None => return None,
    };
    if identity.kind == TmdbKind::Movie {
        seasons.clear();
    }
    Some((identity, seasons))
}

/// The seasons a fetch for an approval asks (T43-R13): none for a film; for a show, each season the answers name and,
/// when the show is the plan's, then each of the plan's (`plan_seasons`), once each, whether the record lists it or
/// not (`Seasons::Named`), or none when there is none. Another show's approval never asks the plan's season numbers,
/// which are not its own. Def: phase 4 pull request 3, Task 7.
fn seasons_to_ask(identity: TmdbIdentity, seasons: &[u32], plan: Option<&Plan>) -> Seasons {
    if identity.kind == TmdbKind::Movie {
        return Seasons::None;
    }
    let mut asked: Vec<u32> = seasons.to_vec();
    let plans_show = plan.filter(|plan| plan.identity.tmdb == Some(identity));
    for season in plans_show.map(plan_seasons).unwrap_or_default() {
        if !asked.contains(&season) {
            asked.push(season);
        }
    }
    if asked.is_empty() { Seasons::None } else { Seasons::Named(asked) }
}

/// A `review_action`'s answers and labels (phase 3 design, parts 6.4, 6.6; ruling T32-R1, and T33-R1 for
/// `refinalise`): each absent, null or empty field gives nothing; otherwise the answers are read strictly and the
/// labels are read. A titles, identity or season answer is taken here and checked against the job's document
/// (`review_answers`; T34-R8, T34-R11, design part 8.6). Def: T33-12, from P3-T8's `review_action`. Changed: phase 3
/// pull request 4, Tasks 7 and 11; phase 4 pull request 3, Task 7.
fn read_answers(overrides: Option<&Value>, labels: Option<&Value>) -> Result<(Overrides, Vec<ReviewLabel>), String> {
    let answers = if is_empty_value(overrides) { None } else { overrides.map(overrides_from_value).transpose()? };
    let labels: Vec<ReviewLabel> = match labels {
        Some(given) if !is_empty_value(Some(given)) => {
            serde_json::from_value(given.clone()).map_err(|error| format!("labels: {error}"))?
        }
        _ => Vec::new(),
    };
    Ok((answers.unwrap_or_default(), labels))
}

/// The item that the first of a request's `labels` names, as the sheet of the job with `plan` has it: the place of the
/// refusal of a label at a hold after the copy, which comes before the labels are read. None when they do not read.
/// Def: the review page's answers, task 1.
fn first_labelled(plan: Option<&Plan>, labels: Option<&Value>) -> Option<String> {
    let labels: Vec<ReviewLabel> = serde_json::from_value(labels?.clone()).ok()?;
    let first = labels.first()?;
    let planned = plan.and_then(|plan| plan.titles.iter().find(|title| title.title == first.title));
    Some(labelled_item(first, planned.map(|title| title.key.as_str())))
}

/// Whether a cleanup pass leaves a job out (`Owner::start_cleanup`): a Discarded job whose dataset copy thread runs
/// (`copy_runs`; P3-T10), and a job being filed again (`refiling`: its rip is checked or it is queued with ReFinalise),
/// so its rip is never deleted under the re-filing (ruling T33-R15). Def: T33-12.
fn left_out_of_cleanup(state: &State, copy_runs: bool, refiling: bool) -> bool {
    (*state == State::Discarded && copy_runs) || refiling
}

/// Why no new disc may start, None when one may: one line for each condition, the first that holds speaks (the
/// what-to-keep design, part 8). Only a new job asks it.
fn new_disc_waits(settings: &Settings) -> Option<WhyItWaits> {
    [answers_open(settings), setup_open(settings)].into_iter().flatten().next()
}

/// Whether a disc that is listed with `reason` still waits for it under `settings`, which were just saved, so they read
/// and have no problem. Def: the merge of the what-to-keep design's plan 3 with the desktop app's engine part, whose
/// `overview` shows changed settings before the discs are walked again.
fn still_waits_for(reason: &str, settings: &Settings) -> bool {
    let unset = settings.staging_root.is_none().then_some(STAGING_UNSET);
    [unset, answers_open(settings), setup_open(settings)].into_iter().flatten().any(|why| why.said == reason)
}

/// `ANSWERS_OPEN` while a question on what to keep is open.
fn answers_open(settings: &Settings) -> Option<WhyItWaits> {
    (!open_questions(settings).is_empty()).then_some(ANSWERS_OPEN)
}

/// `SETUP_OPEN` while `setup_done` is not on.
fn setup_open(settings: &Settings) -> Option<WhyItWaits> {
    (settings.setup_done != Some(true)).then_some(SETUP_OPEN)
}

/// The open questions of an installation's settings: every one that a fresh installation has when there is no group.
fn open_questions(settings: &Settings) -> Vec<Key> {
    settings.keep.clone().unwrap_or_default().open()
}

/// What an update changed about what is kept under these settings (`Keep::news`); None without a group.
fn news_of(settings: &Settings) -> Option<KeepNews> {
    settings.keep.as_ref().and_then(Keep::news)
}

/// The plan's identity title, the `title` of a job's notifications (S42).
fn title_of(record: &JobRecord) -> Option<String> {
    record.plan.as_ref().and_then(|plan| plan.identity.title.clone())
}

/// B1 (the worker's folder), T5-R4: the work folder a stopped or crashed run left, deleted before any step runs;
/// NotFound is no error, and any other error writes the engine.log line `the work folder <path> could not be removed:
/// <error>` and the engine starts as usual (no step reads a work folder it did not make in this run).
///
/// A folder that the user chose is never deleted, as `lazymkvctl setup undo` promises for this one too. So the work
/// folder stays, with a line that says why, when a folder of the settings is it or lies in it, by name, and when the
/// settings do not say where such a folder is.
fn remove_work_folder(store: &Store, data: &Path) {
    let work = data.join(staged::WORK);
    if fs::symlink_metadata(&work).is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
        return;
    }
    let stays = match store.settings_file() {
        Ok((settings, _)) => chosen_in(&settings, &work),
        Err(_) => Some("the settings could not be read".to_string()),
    };
    if let Some(why) = stays {
        store.log(&format!("the work folder {} stays, because {why}", work.display()));
        return;
    }
    match fs::remove_dir_all(&work) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            store.log(&format!("the work folder {} could not be removed: {error}", work.display()));
        }
        _ => {}
    }
}

/// The first folder of `settings` that is `folder` or lies in it, by name (`own_folder`), or can be, since its path is
/// no whole one: its key and its path, and which of the two it is.
fn chosen_in(settings: &Settings, folder: &Path) -> Option<String> {
    // The data folder of a developer's engine can be a relative path.
    let folder = [std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf()).display().to_string()];
    let roots = [
        ("staging_root", &settings.staging_root),
        ("movies_root", &settings.movies_root),
        ("tv_root", &settings.tv_root),
        ("tuning_root", &settings.tuning_root),
    ];
    roots.into_iter().find_map(|(key, root)| {
        let root = configured_root(root.as_deref())?;
        // `/films` has no drive on Windows.
        if !is_absolute_root(root) || (cfg!(windows) && !Path::new(root).is_absolute()) {
            return Some(format!("{key} {root} is no whole path"));
        }
        matches!(own_folder(root, &folder), Some(OwnFolder::Inside(_))).then(|| format!("{key} {root} lies in it"))
    })
}

/// The settings a loaded job keeps, from its own settings.json (ENG-19), else the engine's, and with them its answers
/// on what to keep (KP3-R15).
fn job_settings(store: &Store, job_dir: &Path) -> Settings {
    fs::read_to_string(job_dir.join("settings.json"))
        .ok()
        .and_then(|text| Settings::from_json(&text).ok())
        .map(|(settings, _)| settings)
        .unwrap_or_else(|| store.settings().0)
}

/// What a change of the stored sessions left (`Owner::change_sessions`). Def: phase 4 pull request 2, Task 8.
struct SessionsChanged {
    /// The sessions after the change, sorted by show and season.
    sessions: Vec<SeasonSession>,
    /// Whether an entry of the disc was among the stored sessions and is not among these.
    released: bool,
}

/// T42-R8: a transition by which a job leaves the gate towards filing. Its event is DecisionDone and its actions hold
/// CheckSpace: the first pass, an approval, a fix-after and the re-decide after a restart.
fn leaves_the_gate(transition: &Transition) -> bool {
    matches!(transition.event, Some(Event::DecisionDone { .. }))
        && transition.actions.iter().any(|action| matches!(action, Action::CheckSpace))
}

/// A session's ID, its file name without `.json` (`<show>-s<NN>`).
fn session_id(session: &SeasonSession) -> String {
    session.file_name().trim_end_matches(".json").to_string()
}

/// The IDs of the sessions `after` writes or deletes against `stored`, sorted.
fn changed_ids(stored: &[SeasonSession], after: &[SeasonSession]) -> Vec<String> {
    let written = after.iter().filter(|session| !stored.contains(session));
    let deleted = stored.iter().filter(|old| !after.iter().any(|new| new.file_name() == old.file_name()));
    let mut ids: Vec<String> = written.chain(deleted).map(session_id).collect();
    ids.sort();
    ids.dedup();
    ids
}

/// Whether an entry of the disc `fingerprint` among `stored` is not among `after`.
fn released_any(stored: &[SeasonSession], after: &[SeasonSession], fingerprint: &str) -> bool {
    let entries = |sessions: &[SeasonSession]| -> Vec<(i64, u32, u32, u32)> {
        let held = sessions.iter().flat_map(|session| {
            let of_disc = session.assigned.iter().filter(|entry| entry.fingerprint == fingerprint);
            of_disc.map(|entry| (session.show_id, session.season, entry.episode, entry.title))
        });
        held.collect()
    };
    let kept = entries(after);
    entries(stored).iter().any(|entry| !kept.contains(entry))
}

/// Locks `mutex`, ignoring a poison a panicked thread left, so one failed step never stops the owner.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The cleanup's schedule thread (design part 5.9; Ruling T4-R11): it sends `Msg::Cleanup`, then waits `period` on
/// `stop`, and again, until `stop` is dropped or the owner has stopped.
fn spawn_cleanup_schedule(sender: Sender<Msg>, stop: Receiver<()>, period: Duration) -> JoinHandle<()> {
    thread::spawn(move || loop {
        if sender.send(Msg::Cleanup).is_err() {
            break;
        }
        if !matches!(stop.recv_timeout(period), Err(RecvTimeoutError::Timeout)) {
            break;
        }
    })
}

/// Runs `run` on a thread of its own, for a part that the engine is of no use without: when it panics, `owner` gets
/// `Msg::PartFailed` with `part` (WR-R8). A thread that ends by itself sends nothing. Def: the installer's watcher,
/// task 2. Use: `spawn_drive_thread`, `ipc_server::spawn_serve`.
pub(crate) fn spawn_part(
    part: &'static str,
    owner: Sender<Msg>,
    run: impl FnOnce() + Send + 'static,
) -> JoinHandle<()> {
    struct Told {
        part: &'static str,
        owner: Sender<Msg>,
    }
    impl Drop for Told {
        fn drop(&mut self) {
            if thread::panicking() {
                let _ = self.owner.send(Msg::PartFailed(self.part));
            }
        }
    }
    let told = Told { part, owner };
    thread::spawn(move || {
        let _told = told;
        run()
    })
}

/// The drive thread (design part 4.4): it hands each drive event to the owner until `stop` is raised, and the list of
/// optical drives at its start and whenever it has changed since, asked for every `OPTICAL_EVERY`. Def: T22. Changed:
/// the desktop app's engine part, task 2 (the list).
fn spawn_drive_thread(
    mut drives: Box<dyn DriveWatcher>,
    host: Arc<dyn Host>,
    sender: Sender<Msg>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    spawn_part("the drives' thread", sender.clone(), move || {
        let mut told: Option<Vec<String>> = None;
        let mut asked: Option<Instant> = None;
        while !stop.load(Ordering::SeqCst) {
            if asked.is_none_or(|asked| asked.elapsed() >= OPTICAL_EVERY) {
                asked = Some(Instant::now());
                let list = host.optical_drives();
                if told.as_ref() != Some(&list) {
                    if sender.send(Msg::Optical(list.clone())).is_err() {
                        break;
                    }
                    told = Some(list);
                }
            }
            if let Some(event) = drives.next(DRIVE_POLL) {
                if sender.send(Msg::Drive(event)).is_err() {
                    break;
                }
            }
        }
    })
}

/// The notifier's sink with a channel that closes when the notifier thread ends, so `stop` can wait for it.
struct Delivered {
    sink: Box<dyn NotifySink>,
    _done: Sender<()>,
}

impl NotifySink for Delivered {
    fn deliver(&mut self, notification: &Notification, messages: &Messages) -> Result<(), String> {
        self.sink.deliver(notification, messages)
    }

    fn stop_flag(&self) -> Option<Arc<AtomicBool>> {
        self.sink.stop_flag()
    }
}

/// The platform parts and services the owner thread uses, and what it shares with the step runner.
struct Parts {
    host: Arc<dyn Host>,
    ejector: Arc<dyn Ejector>,
    awake: Arc<dyn KeepAwake>,
    timers: Arc<dyn Timers>,
    steps: Arc<dyn StepRunner>,
    /// The steps' posts, taken with each result (design part 5.2).
    outbox: Outbox,
    /// The space promised to unfinished steps (design part 5.8), released here as steps finish.
    promises: Arc<Mutex<Promises>>,
    /// The lookups' transport, for the owner's lookup rounds (design part 8.3).
    http: Arc<dyn HttpTransport>,
    /// The secrets, for the rounds' `tmdb_token` (design part 8.1).
    secrets: Arc<dyn SecretStore>,
    /// The shares, for the space promises rebuilt at a restart or a return (design part 5.8, S75).
    shares: Arc<dyn ShareConnector>,
    /// Whether a step, a lookup round or a check is outstanding, set after each message and cleared at shutdown
    /// (`EngineHandle::busy`, Ruling R24.c1).
    busy: Arc<AtomicBool>,
    /// Whether a stop that somebody asked for was taken (WR-R7), set by `Owner::shutdown` and read through
    /// `EngineHandle::stop_asked`. A stop that waits counts from its first asker on, until it is taken back
    /// (`Owner::askers_gone`). Def: the installer's watcher, task 2. Use: the same, task 4.
    asked: Arc<AtomicBool>,
    /// What the self-test and the re-checks run with, the last scan's Java use and the MakeMKV state among it (design
    /// part 9.4).
    env: CheckEnv,
    /// The IPC clients (design part 9.2).
    clients: Arc<Clients>,
    /// The `lazymkvctl` the `command` relay runs (`EngineConfig.ctl`, design part 9.5); None refuses `command`.
    ctl: Option<PathBuf>,
    /// The desktop app and its times (`Services.app`); None starts none. Def: the desktop app's engine part, task 5.
    app: Option<(Arc<dyn AppProgram>, AppTimes)>,
    /// Whether the engine looks at its folders after the start (`EngineConfig.folders_at_start`). Def: the desktop
    /// app's engine part, task 13. Use: the same.
    folders_at_start: bool,
    /// Whether this engine follows one that ended by itself (`EngineConfig.restarted_after`). Def: the installer's
    /// watcher, task 3. Use: the same.
    restarted: bool,
    /// The version that a new release is compared with (`EngineConfig.own_version`); None when it is no release's. Def:
    /// the notice about new versions, task 3. Use: the same.
    own_version: Option<OwnVersion>,
    /// When the engine started, by the host's clock, which the overview shows (the desktop app's engine part, task 2).
    started_unix: u64,
}

/// One job as the owner holds it.
struct Job {
    record: JobRecord,
    /// The settings the job started with (ENG-19), and the library folder an approval took (`take_missing_folder`).
    settings: Settings,
    /// Bumped when the engine stops the job's running step, so its result is dropped (R-A7).
    generation: u64,
    /// The drive holding the job's disc, None while it is out. It is also None from a successful eject that ends in
    /// Failed until the drive reports the disc again (PU5-R12).
    disc: Option<String>,
    lookups: Arc<Mutex<LookupBook>>,
    /// The record edits the job's last step posted, held for the write of the transition they came with: the next
    /// `persist_transition` takes them, a successful persist installs them and a failed one drops them, and
    /// `step_done` drops what no transition took (R22.3; the final review of review round 1, S1, RR1-16). A waiting
    /// job, which has no step, holds here what `start_or_wait` adds when its disc arrives, the count of tries started
    /// again, until the job's next transition, its return, takes it (PU5-R5).
    edits: Vec<RecordEdit>,
}

impl Job {
    /// Notes the job's disc in `drive`, which becomes its record's drive, written with its next transition (I3; review
    /// round 1, V2): the drive listing that picks `makemkvcon`'s `disc:` index, the Eject and the ejecting mark read
    /// the record's drive, so a disc moved to another drive is listed, ripped and ejected there.
    fn note_disc(&mut self, drive: &str) {
        self.disc = Some(drive.to_string());
        self.record.drive = drive.to_string();
    }

    /// Whether the job failed on a read error in its disc phase and its disc is in no drive, so it waits for the disc,
    /// which resumes it when it is put in again. A Retry could only put it into that disc-phase state with no disc,
    /// which loses its message and leaves a job that cannot be discarded (PU5-R12). Def: PU5-T7. Use: `retry`,
    /// `deliver`.
    fn failed_with_its_disc_out(&self) -> bool {
        self.disc.is_none()
            && matches!(&self.record.state, State::Failed { class: FailureClass::MediaReadError, from }
                if from.is_disc_phase())
    }
}

/// One drive as the owner knows it.
#[derive(Default)]
struct Drive {
    /// Bumped at each arrival and removal, so a stale arrival is dropped.
    number: u64,
    /// The volume root while a disc is in.
    root: Option<PathBuf>,
    /// Set while an eject of this drive runs: its removal is not fed (design part 5.2's Eject row).
    ejecting: bool,
    /// What the overview shows of it: `Reading` from an arrival to the end of its walk, then `Disc`, also after a walk
    /// that failed (EP-R5). Def: the desktop app's engine part, task 2.
    state: DriveState,
    /// The disc's label, once a walk has read one. Def: the desktop app's engine part, task 2.
    label: Option<String>,
    /// The disc in it when no job starts for it, with the reason (the what-to-keep design, part 8).
    waits: Option<DiscWaiting>,
    /// Whether the notification of a disc that waits for the answers was sent for this insertion (KP3-R6): cleared by
    /// `on_arrived` and `on_removed` alone.
    told: bool,
}

/// A step or recording thread the owner started and has not heard back from.
struct Worker {
    job: String,
    generation: u64,
    /// The tags of the actions it runs, in order.
    tags: Vec<String>,
    /// The drive it ejects, when its actions include Eject.
    eject_drive: Option<String>,
    cancel: CancelToken,
    /// Set when the owner cancelled it (`cancel`, or a forced shutdown).
    cancelled: Option<Cancelled>,
}

impl Worker {
    /// Whether the worker runs a `makemkvcon`: a RunScan, RipTitle, CopyDisc or ExtractTitle, whose drive listing is
    /// part of it (design parts 3.7, 5.3, S80; spec 10.4). Def: T22; T36-7 adds CopyDisc and ExtractTitle.
    fn runs_makemkv(&self) -> bool {
        self.tags.iter().any(|tag| matches!(tag.as_str(), "RunScan" | "RipTitle" | "CopyDisc" | "ExtractTitle"))
    }
}

/// The jobs whose running step's drive is struggling (design part 9.3; T35-R12). Kept in the owner thread's memory
/// only, never in a record, so a restart starts with no job marked. A mark is taken only from the job's running step,
/// the worker of its current generation (T35-E9). Def: T35-9. Use: T35-9.
#[derive(Default)]
struct Struggling(BTreeSet<String>);

impl Struggling {
    /// Marks `job` for a mark sent by its step of `generation`, when `running`, the generation of the job's running
    /// step, is that one; a late mark of an ended or cancelled step is dropped. True when the job was not marked.
    fn mark(&mut self, job: &str, generation: u64, running: Option<u64>) -> bool {
        running == Some(generation) && self.0.insert(job.to_string())
    }

    /// Clears `job`'s mark; true when it had one.
    fn clear(&mut self, job: &str) -> bool {
        self.0.remove(job)
    }

    /// Whether `job` is marked.
    fn has(&self, job: &str) -> bool {
        self.0.contains(job)
    }

    /// The marked jobs.
    fn jobs(&self) -> &BTreeSet<String> {
        &self.0
    }
}

/// The discarded jobs whose data a cleanup pass found gone on every root (T35-R29): set by `Msg::DiscardCleaned` and
/// never cleared, since a Discarded job stays so. Kept in the owner thread's memory only, so the first pass after a
/// restart checks each discarded job once more. Def: T35-15. Use: T35-15.
#[derive(Default)]
struct Cleaned(BTreeSet<String>);

impl Cleaned {
    /// Notes that a pass found `job`'s data gone.
    fn note(&mut self, job: String) {
        self.0.insert(job);
    }

    /// Whether a pass found `job`'s data gone.
    fn has(&self, job: &str) -> bool {
        self.0.contains(job)
    }
}

/// Why nothing more is granted on a volume (ruling T35-E32; the owner's rulings OR-1 and OR-3). Either fact holds the
/// volume, and the two are independent: one asker's report never clears the other's fact. Def: T35-E32.
/// Use: `Owner::room_for`.
#[derive(Debug, Default, PartialEq, Eq)]
struct RoomHold {
    /// The job whose early deletion was granted and is not known to have finished.
    unfinished: Option<String>,
    /// The free room read after a deletion that freed nothing: nothing is granted until an ask reads more.
    floor: Option<u64>,
}

impl RoomHold {
    /// Whether the volume is held for an ask that read `free`; a fact that ended is cleared. `unfinished_stands` says
    /// whether the job of `unfinished` is still `Filed` with its mark. Def: T35-E32. Use: `Owner::room_held`.
    fn held(&mut self, free: u64, unfinished_stands: &dyn Fn(&str) -> bool) -> bool {
        if self.unfinished.as_deref().is_some_and(|job| !unfinished_stands(job)) {
            self.unfinished = None;
        }
        if self.floor.is_some_and(|floor| free > floor) {
            self.floor = None;
        }
        self.unfinished.is_some() || self.floor.is_some()
    }

    /// A report of how `job`'s deletion ended: `unfinished` is cleared when it is that job, never another; `NoGain`
    /// raises the floor to its free room when that is higher than the floor there is (the larger floor is kept, so a
    /// late report of a smaller reading lowers nothing). Def: T35-E32. Use: `Owner::room_done`.
    fn done(&mut self, job: &str, end: RoomEnd) {
        if self.unfinished.as_deref() == Some(job) {
            self.unfinished = None;
        }
        if let RoomEnd::NoGain { free } = end {
            self.floor = Some(self.floor.map_or(free, |floor| floor.max(free)));
        }
    }

    /// A pass found the rips of `jobs` gone: `unfinished` is cleared when it is one of them; the floor stays.
    fn rips_gone(&mut self, jobs: &[String]) {
        if self.unfinished.as_ref().is_some_and(|job| jobs.contains(job)) {
            self.unfinished = None;
        }
    }
}

/// `Owner::room_held` over the owner's holds and jobs (ruling T35-E32): the real predicate of the `unfinished` fact is
/// that its job is still among `jobs`, `Filed`, with `rip_deleted_unix` set. A volume left with neither fact is
/// removed. Def: T35-E32. Use: `Owner::room_held`.
fn room_held_in(holds: &mut BTreeMap<String, RoomHold>, jobs: &BTreeMap<String, Job>, volume: &str, free: u64) -> bool {
    let Some(hold) = holds.get_mut(volume) else {
        return false;
    };
    let stands = |job: &str| {
        jobs.get(job).is_some_and(|job| job.record.state == State::Filed && job.record.rip_deleted_unix.is_some())
    };
    let held = hold.held(free, &stands);
    if !held {
        holds.remove(volume);
    }
    held
}

/// The timed checks of the waiting jobs (design part 9.4; T35-R18, T35-R19, T35-E30). Kept in the owner thread's
/// memory only, so a restart starts every count again and arms a timer for each loaded job that waits.
/// Def: T35-11. Use: T35-11.
#[derive(Default)]
struct WaitChecks {
    /// Each job's running timer's round, none when no timer of it may run a check, its count of returns, whether a
    /// timed check's return is on its way, whether a step of it succeeded since its last timed wait, and the state
    /// of that wait.
    jobs: BTreeMap<String, WaitCheck>,
    /// The round the next timer gets.
    next: u64,
}

/// One job's entry in `WaitChecks`. The count of returns starts again only when a step of the job succeeded and the
/// job then waits in another state than at its last timed wait (T35-E30, amends T35-R19).
#[derive(Default)]
struct WaitCheck {
    round: Option<u64>,
    /// How often a timed check returned the job since its count last started again.
    returns: u32,
    /// A timed check delivered an event that returns the job, which may wait in the disc-phase token's queue; the
    /// return is counted when the job really leaves its waiting state (`left`).
    returning: bool,
    /// A step of the job succeeded since its last timed wait (`stepped`). Def: T35-E30.
    stepped: bool,
    /// The state of the job's last timed wait, the same `State` value with its `return_to`. Def: T35-E30.
    last_wait: Option<State>,
}

impl WaitChecks {
    /// A new round for `job`'s next timer, which replaces any other of its timers; returns it with the job's count of
    /// returns.
    fn arm(&mut self, job: &str) -> (u64, u32) {
        self.next += 1;
        let entry = self.jobs.entry(job.to_string()).or_default();
        entry.round = Some(self.next);
        (self.next, entry.returns)
    }

    /// Whether `round` is `job`'s current round; if it is, the round is used up, so its timer runs one check.
    fn take(&mut self, job: &str, round: u64) -> bool {
        match self.jobs.get_mut(job) {
            Some(entry) if entry.round == Some(round) => {
                entry.round = None;
                true
            }
            _ => false,
        }
    }

    /// Whether `job` has a timer that may still run a check.
    fn armed(&self, job: &str) -> bool {
        self.jobs.get(job).is_some_and(|entry| entry.round.is_some())
    }

    /// A timed check delivered an event that returns `job`, at once or once it holds the disc-phase token.
    fn returning(&mut self, job: &str) {
        self.jobs.entry(job.to_string()).or_default().returning = true;
    }

    /// `job` is in no waiting state the engine checks: no timer of it runs a check any more, and when it has just
    /// left a waiting state (`from_waiting`) on a timed check's return, that return is counted, once.
    fn left(&mut self, job: &str, from_waiting: bool) {
        if let Some(entry) = self.jobs.get_mut(job) {
            entry.round = None;
            if from_waiting && entry.returning {
                entry.returns += 1;
            }
            entry.returning = false;
        }
    }

    /// `job` has ended (Filed, NeedsReview, Failed or Discarded): its entry is removed, so its count starts again and
    /// a timer of it that fires later runs no check (`take`), as for a job with no entry (T35-E34).
    fn ended(&mut self, job: &str) {
        self.jobs.remove(job);
    }

    /// A step of `job` succeeded: marked, so its count may start again at its next timed wait (`entered`, T35-E30).
    fn stepped(&mut self, job: &str) {
        if let Some(entry) = self.jobs.get_mut(job) {
            entry.stepped = true;
        }
    }

    /// `job` enters the timed wait `state`. Its count starts again when a step of it succeeded since its last timed
    /// wait and `state` differs from that wait's state; a job back in the same wait keeps its count (T35-E30). In
    /// every case the mark of a step is cleared and `state` is kept as the last timed wait.
    fn entered(&mut self, job: &str, state: &State) {
        let entry = self.jobs.entry(job.to_string()).or_default();
        if entry.stepped && entry.last_wait.as_ref() != Some(state) {
            entry.returns = 0;
        }
        entry.stepped = false;
        entry.last_wait = Some(state.clone());
    }
}

/// The period of a timed check in `state`, before it is doubled (T35-R18); none for a state the engine does not check
/// by itself. Def: T35-11. Use: T35-11.
fn wait_check_minutes(state: &State) -> Option<u32> {
    match state {
        State::AwaitingShare { .. } => Some(SHARE_CHECK_MINUTES),
        State::AwaitingSpace { .. } => Some(SPACE_CHECK_MINUTES),
        State::AwaitingTool { .. } | State::AwaitingMakeMkv { .. } => Some(TOOL_CHECK_MINUTES),
        _ => None,
    }
}

/// Whether `record` waits because something hung, so that its sentence may say to restart the PC or the storage. Def:
/// T35-R33.
fn asks_for_a_restart(record: &JobRecord) -> bool {
    let message = record.message.as_deref();
    let held = message.is_some_and(|message| message.contains(SHARE_HOLDS_A_FILE));
    record.state.is_waiting() && (held || waits_for_makemkv_to_end(message))
}

/// The period of `record`'s timed check: its state's, but a job that waits for a `makemkvcon` to end is looked at as
/// often as one that waits for the share (T35-R32). It mostly ends soon after the share is back, and while it runs the
/// check starts no MakeMKV.
fn record_check_minutes(record: &JobRecord) -> Option<u32> {
    match record.state {
        State::AwaitingTool { .. } if waits_for_makemkv_to_end(record.message.as_deref()) => Some(SHARE_CHECK_MINUTES),
        _ => wait_check_minutes(&record.state),
    }
}

/// `minutes` doubled once for each of `returns`, never above `WAIT_CHECK_MOST_MINUTES` (T35-R19). Def: T35-11.
/// Use: T35-11.
fn doubled_minutes(minutes: u32, returns: u32) -> u32 {
    let doubled = u64::from(minutes) << returns.min(16);
    u32::try_from(doubled).unwrap_or(u32::MAX).min(WAIT_CHECK_MOST_MINUTES)
}

/// A running step the owner cancelled (design part 9.4, R-A7): the failure fed once the step has ended, in place of
/// its own result, and the `cancel` requests answered then (S78).
struct Cancelled {
    event: Event,
    replies: Vec<(u64, Option<u64>)>,
}

/// A self-test, a retry's re-check or a value to try waiting for its turn: they run one at a time.
struct PendingCheck {
    client: u64,
    id: Option<u64>,
    work: CheckWork,
}

/// What a check runs (design part 9.4, S81).
enum CheckWork {
    /// `run_selftest`, of the rows `names`, or of all when there are none.
    Selftest { names: Vec<String> },
    /// A `retry` of the waiting job.
    Recheck(String),
    /// A timed check of the waiting job, the re-check `retry` runs with no client to answer (T35-R18). Def: T35-11.
    /// Use: T35-11.
    Timed(String),
    /// `check_value`: the value `name`, tried and stored nowhere. Def: the desktop app's engine part, task 12. Use: the
    /// same.
    Value { name: String, value: Tried },
    /// `make_folder`: the folder of this name. Def and use: as `Value`.
    Folder(String),
    /// A look at the three folders after the start (EP-R24), answering no client: the first at all that are set, the
    /// `second` at those of `Owner::closed_folders` that are set still. Def: the desktop app's engine part, task 13.
    /// Use: the same.
    Folders { second: bool },
}

/// A `shutdown` request that gets its `ok` when the engine stops, and why it asked. Def and use: the installer's
/// watcher, task 4.
struct Asker {
    client: u64,
    id: Option<u64>,
    reason: StopReason,
}

/// A stop that waits for the running steps to end (WR-R12 to WR-R17). Meanwhile no step starts, but for those that
/// belong to the step before them (`ends_a_step`), and all else goes on. Def and use: the installer's watcher, task 4.
struct Leaving {
    /// Who asked and is still there, in their order (`Owner::askers_gone`): the engine stops for the first one.
    askers: Vec<Asker>,
    /// The step each job would run now, by job, for when the stop is taken back. A stop needs none of it: the
    /// transition that gave it is saved, and a restart finds the same step from the saved state (WR-R13).
    held: BTreeMap<String, HeldStep>,
}

/// The actions `Owner::hand` did not start, and the job's generation then: a disc that leaves changes it, and they are
/// not started any more. Def and use: the installer's watcher, task 4.
struct HeldStep {
    generation: u64,
    actions: Vec<Action>,
}

/// Whether `actions` belong to the step before them, so that they run although a stop waits (WR-R12): a restart would
/// make a title or a film again that was made and not checked, would copy a disc again that could not be read and is
/// still in, and would leave the partial file of a film that was not filed. Def and use: the installer's watcher, task
/// 4.
fn ends_a_step(actions: &[Action]) -> bool {
    actions.iter().all(|action| matches!(action, Action::VerifyFile | Action::Eject | Action::DeletePartialFile))
}

/// A forced shutdown waiting for its steps to end (design part 3.8, S83): the `shutdown` requests to answer, those of a
/// waiting stop it took over among them (WR-R16), why, and the jobs whose step it cancelled, each with that step's main
/// action tag.
struct Quiet {
    askers: Vec<Asker>,
    /// Why the engine stops, for `stopping`. Def: the desktop app's engine part, task 3.
    reason: StopReason,
    cancelled: Vec<(String, String)>,
}

/// What a `review_action` request holds beside its job and action, as it came: `overrides` and `labels`, which
/// `read_answers` reads, what the user named (`asked_and_named` checks it) and the stamp of the sheet that was answered
/// (`check_stamp`). Def: the what-to-keep design, plan 3. Changed: the review page's answers, task 2.
struct Given<'a> {
    overrides: Option<&'a Value>,
    labels: Option<&'a Value>,
    named: BTreeMap<String, String>,
    stamp: Option<&'a str>,
}

/// A `refinalise` whose rip is being checked (ruling T33-R3), or that waits for the file-phase slot once the check
/// found the rip kept: its answers and label entries, checked against the filed job's document, what the user named
/// (`asked_and_named`), the filed decision's reasons and the request's time. They are saved only when the slot is
/// granted (`save_refile`, ruling T33-E19). Def: T33-12.
struct PendingRefile {
    answers: Overrides,
    entries: Vec<LabelEntry>,
    named: BTreeMap<String, String>,
    reasons: Vec<ReviewReason>,
    time_unix: u64,
    /// The record to save when the answers need one that is not saved yet (ruling T34-R11, T43-R13): fetched, or the
    /// one an earlier sheet fetched; set once the check found the rip kept and written at the grant before the labels
    /// and `review.json`; None otherwise. Def: phase 3 pull request 4, Task 11.
    /// Changed: phase 4 pull request 3, Task 7.
    fetched: Option<Fetched>,
}

/// Where the record an approval's answers need comes from (T43-R13, T43-R14): the job's lookup book, which holds it
/// and is saved already; the record an earlier sheet of the job fetched, saved when the approval is taken; or TMDb,
/// asked for the identity with these seasons. Def: phase 4 pull request 3, Task 7.
enum RecordSource {
    Saved,
    Held(Box<Fetched>),
    Fetch(TmdbIdentity, Seasons),
}

/// An approval with an identity answer that waits while TMDb is asked for the film's record (ruling T34-R11): its
/// answers and label entries, checked against the held job's document, the reasons the sheet showed and the
/// request's time. Nothing of it is written before the record is in hand (`identity_fetched`). `after_copy`: the job
/// is held after its copy, so the answers name every title and the approval approves no reason (T36-R9, T36-R10).
/// `asked` and `named`: what the job's document asked and what the user named (`asked_and_named`). `stamp`: the
/// sheet's, looked at again when the approval is taken, since an earlier answer can be fed while TMDb is asked.
/// Def: phase 3 pull request 4, Task 11. Changed: phase 3 pull request 6, Task 9; the review page's answers, task 2.
struct PendingApproval {
    answers: Overrides,
    entries: Vec<LabelEntry>,
    asked: Vec<String>,
    named: BTreeMap<String, String>,
    reasons: Vec<ReviewReason>,
    time_unix: u64,
    after_copy: bool,
    stamp: Option<String>,
}

/// What `feed` did with an event (review round 1, V1, RR1-16; Ruling W23). Def: T3-20. Use: T3-20.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fed {
    /// The reducer refused it in the job's state, or there is no such job: nothing changed, and a refusal wrote its
    /// job.log line `rejected <event> in <state>`.
    Rejected,
    /// Its transition was persisted, the stop hook's case included (`commit`).
    Persisted,
    /// The reducer took it but its transition could not be persisted: the job keeps its persisted state
    /// (`unpersisted`).
    NotPersisted,
}

/// The job-owner thread's state (design part 4.4).
struct Owner {
    store: Arc<Store>,
    parts: Parts,
    sender: Sender<Msg>,
    notifications: Sender<Notification>,
    stop_after: Option<StopAfter>,
    shown: Arc<Mutex<BTreeMap<String, JobRecord>>>,
    drive_stop: Arc<AtomicBool>,
    jobs: BTreeMap<String, Job>,
    /// The IDs of the job folders the store refused at the start, which the score counts as gaps (LF-R16). Def: LF-T8.
    refused: Vec<String>,
    /// The jobs folder itself could not be read at the start, so no job is known and `score` is refused. Def: LF-T8.
    jobs_unread: bool,
    drives: BTreeMap<String, Drive>,
    drive_records: DrivesFile,
    /// False when drives.json was refused: the records are then kept in memory only (design part 7.4).
    drives_writable: bool,
    token: DiscToken,
    /// The file-phase slot and its queue (design part 5.7).
    slots: SlotQueue,
    /// What the expected times are made of.
    paces: Paces,
    /// Where the clients were last told that the disc of a job is, and its drive; nothing of a job whose disc is in no
    /// drive. It is kept without a client too: the snapshot tells the next one all of it.
    told_places: BTreeMap<String, (DiscPlace, String)>,
    /// The jobs whose lookup round for their current Ejected entry has run and left nothing pending (R24.1).
    rounds_done: BTreeSet<String>,
    /// The jobs with a lookup round running (design part 8.3).
    rounds_running: BTreeSet<String>,
    workers: Vec<Worker>,
    /// Ejects of already-ripped discs not yet returned.
    ejects: usize,
    threads: Vec<JoinHandle<()>>,
    awake_held: bool,
    stopping: bool,
    /// The reason the clients have been told with `stopping` (`say_stopping_and_close`); None before that. Def: the
    /// desktop app's engine part, task 3.
    said_stopping: Option<StopReason>,
    /// At most one progress push a second per job (design part 9.2).
    gate: ProgressGate,
    /// The jobs whose running step's drive is struggling (T35-R12): set by `Msg::Struggling`, cleared when that step
    /// ends, is cancelled or is dropped. Def: T35-9. Use: T35-9.
    struggling: Struggling,
    /// The timed checks of the waiting jobs (T35-R18, T35-R19). Def: T35-11. Use: T35-11.
    wait_checks: WaitChecks,
    /// The last self-test, which every snapshot shows (design part 9.2, S80).
    selftest: SelfTest,
    /// The share names a `secret_set` of this run stored, which the snapshot lists (Ruling S77).
    share_secrets: BTreeSet<String>,
    /// The self-tests and re-checks waiting for their turn.
    checks: VecDeque<PendingCheck>,
    /// Whether a self-test or re-check runs.
    checking: bool,
    /// The running check's CancelToken, raised at a stop or a forced shutdown (design parts 3.8, 5.3).
    check_cancel: Option<CancelToken>,
    /// The Retry or ReviewApproved a job waiting in the slot's queue is fed with its place (design part 5.7).
    slot_events: BTreeMap<String, Event>,
    /// The jobs granted a place in the slot for an event into Extracting that is not yet delivered, as it waits for the
    /// disc phase's token or is being delivered (T36-R16). Such a job keeps its place while it waits; `deliver` gives
    /// the place back when the event is at last refused or its transition cannot be persisted. Def: phase 3 pull
    /// request 6, Task 11.
    placed: BTreeSet<String>,
    /// The jobs whose running lookup round a `retry` started (Ruling S81).
    retry_rounds: BTreeSet<String>,
    /// The (drive, arrival number) of each walk a `settings_set` started (design part 9.4, L1a).
    rescans: BTreeSet<(String, u64)>,
    /// A forced shutdown waiting for its steps (design part 3.8).
    quiet: Option<Quiet>,
    /// A stop that waits for the running steps; never beside `quiet`, which takes it over. Def and use: the
    /// installer's watcher, task 4.
    leaving: Option<Leaving>,
    /// The jobs that keep their persisted state with no step because a transition and then its failure could not be
    /// persisted (review round 1, V1, RR1-1): each left its file-phase place, so the restart sequence seeds none of
    /// them as a holder. A later persisted transition of the job takes it out.
    kept: BTreeSet<String>,
    /// The event, with its message, that each job in Planned or RipVerified, an Ejected job's FilePhaseSlot or
    /// LookupPending, an AwaitingLookup job's LookupPending, LookupAnswered or EngineRestart, or an AwaitingMakeMkv
    /// job's MakeMkvChanged (`kept_on_refusal`), was fed when its transition could not be persisted, fed again at its
    /// `REFEED_MINUTES` timer until it persists (review round 1, V1; Rulings W23, T3-20-b; review round 1 of pull
    /// request 3, R27). A persisted transition of the job takes its entry out, except one that leaves the state as it
    /// was and runs only ArmRipAgain or a RecordNote, which leaves it to its refeed timer (review round 1 of pull
    /// request 3, V7).
    refeed: BTreeMap<String, (Event, Option<String>)>,
    /// The jobs whose refeed timer is pending (Ruling T3-20-a): a job gets a new refeed timer only when it has none, so
    /// its kept events are fed again by one chain of timers whatever entries `refeed` gains or loses meanwhile.
    refeed_armed: BTreeSet<String>,
    /// The `command` that runs, one at a time (design part 9.5): taken by its `Msg::CommandDone` or by a stop.
    command: Option<RunningCommand>,
    /// Whether a cleanup pass runs (design part 5.9): set by `Msg::Cleanup`, cleared by `Msg::CleanupDone`.
    cleanup_running: bool,
    /// Set when a discard asked for a pass while one ran, or when a discarded job's running copy ended (phase 3 design,
    /// part 6.8): the running pass read the record before the discard, so another pass starts at its end. Def: P3-T10.
    /// Use: P3-T15, P3-T16.
    cleanup_again: bool,
    /// Sent once at the end of each cleanup pass, for the testkit (`TestHooks::cleanup_done`).
    cleanup_done: Option<Sender<()>>,
    /// The discarded jobs whose data a pass found gone on every root (T35-R29), handed to later passes
    /// `without_roots`. Def: T35-15. Use: T35-15.
    cleaned: Cleaned,
    /// Why nothing more is granted on each volume (ruling T35-E32), in memory only: a restart forgets them, as it
    /// forgets `cleaned`. Def: T35-E32. Use: `room_for`.
    room_holds: BTreeMap<String, RoomHold>,
    /// The jobs with a dataset copy thread running (design part 7.5).
    copies: BTreeSet<String>,
    /// Sent the job's id at the end of each copy attempt, for the testkit (`TestHooks::copy_done`).
    copy_done: Option<Sender<String>>,
    /// The copy step of every copy thread, for the testkit (`TestHooks::copy_with`).
    copy_with: Option<CopyFn>,
    /// The jobs whose refresh runs, one at a time per job (design part 7.5).
    refreshing: BTreeSet<String>,
    /// The jobs asked for a refresh while theirs ran, refreshed once more at its end.
    refresh_again: BTreeSet<String>,
    /// The jobs whose last refresh failed, refreshed again at the next cleanup pass (design part 7.5); kept in memory
    /// only, so a restart forgets them.
    refresh_failed: BTreeSet<String>,
    /// Sent the job's id at the end of each refresh, for the testkit (`TestHooks::refresh_done`).
    refresh_done: Option<Sender<String>>,
    /// The running `review` workers (phase 3 design, part 6.2), dropped when they end and left running by a stop,
    /// which does not wait for them: they only read, and a share can stall a read (design part 4.4). A `score`'s
    /// worker is kept here too (LF-T8). Def: P3-T9. Use: P3-T13, P3-T14, P3-T16.
    reviews: Vec<JoinHandle<()>>,
    /// The `refinalise` requests whose rip check runs, by job (ruling T33-R3), each taken by its `Msg::RefileChecked`.
    /// Kept in memory only: a restart loses them, and nothing of them was saved (ruling T33-R15). Def: T33-12.
    refiles: BTreeMap<String, PendingRefile>,
    /// The approvals whose identity's record is being fetched, by job (ruling T34-R11), each taken by its
    /// `Msg::IdentityFetched`. While one waits, another `review_action` for the job is refused (`already_answered`).
    answering: BTreeMap<String, PendingApproval>,
    /// The record each job's last sheet fetched from TMDb (Z4-31, T43-R14), by job: kept in memory only until an
    /// approval or a re-filing of the job is saved, the job is discarded or the engine restarts; never saved by itself.
    /// Named apart from `shown`, which holds the job records the snapshot shows. Def: phase 4 pull request 3, Task 7.
    sheet_records: BTreeMap<String, Fetched>,
    /// The accepted `refinalise` requests that wait for the file-phase slot with ReFinalise, by job (ruling T33-E19):
    /// each is saved and taken at its grant (`grant_next`) or when the engine stops (`keep_waiting_answers`), or taken
    /// when the wait ends otherwise. Kept in memory only: a crash or a forced shutdown loses the ReFinalise and the
    /// answers together, and nothing of them was saved.
    refile_saves: BTreeMap<String, PendingRefile>,
    /// The optical drives, disc or not, as the drive thread last listed them. Def: the desktop app's engine part, task
    /// 2.
    optical: Vec<String>,
    /// When the overview may next go out; None while nothing it shows has changed (`mark_overview`). Def: the desktop
    /// app's engine part, task 2.
    overview_due: Option<Instant>,
    /// When the last `overview` was pushed. Def: the desktop app's engine part, task 2.
    overview_sent: Option<Instant>,
    /// The line of the overview that went out last, pushed or in a new client's snapshot. Def: the desktop app's engine
    /// part, task 2.
    overview_line: Option<String>,
    /// Which clients are the desktop app, and when to look for one. An engine that starts none (`Parts::app`) still
    /// knows by it who may send `ui_quit`. Def: the desktop app's engine part, task 5.
    keeper: AppKeeper,
    /// The thread of the last start of the desktop app. Def: the desktop app's engine part, task 5.
    app_start: Option<JoinHandle<()>>,
    /// The rows of the folders that were closed at the first look after the start, until the second begins. Kept in
    /// memory only: a stop between the two ends it. Def: the desktop app's engine part, task 13.
    closed_folders: Vec<String>,
    /// The messages kept until a desktop app of the engine's own version says `hello`, in their order (WR-R10, WR-R11,
    /// SP-E96), in memory only. Def: the installer's watcher, task 3. Use: the same.
    for_app: Vec<Notification>,
    /// The connected apps that show what the engine tells: those of its own version (SP-E96). One of another version
    /// passes over all of it, as an old one that is still open after an update by hand. Def and use: the desktop app's
    /// status page, task 12.
    apps_of_this_version: BTreeSet<u64>,
    /// What version-check.json holds, as far as it could be written; left as it is while `Parts::own_version` is None.
    /// Def: the notice about new versions, task 3. Use: the same.
    version_check: VersionCheck,
}

impl Owner {
    /// The owner over the store's jobs and drives.json (design parts 5.10, 7.4), after the restart sequence over the
    /// discs `present` in the drives (`Owner::restart`), showing `selftest` until the first `run_selftest`. Each loaded
    /// job but a Filed or Discarded one has its lookup book rebuilt from its folder (`rebuild_book`, S73). A refused
    /// job is logged and left alone; a refused drives.json is logged and the drives are kept in memory only. Each
    /// cleanup pass's end is sent on `cleanup_done` when it is Some (design part 5.9), and each copy attempt's job on
    /// `copy_done`, every copy thread copying with `copy_with` when it is Some (design part 7.5), and each refresh's job
    /// on `refresh_done` (design part 7.5).
    #[allow(clippy::too_many_arguments)]
    fn load(
        store: Arc<Store>,
        parts: Parts,
        sender: Sender<Msg>,
        notifications: Sender<Notification>,
        stop_after: Option<StopAfter>,
        shown: Arc<Mutex<BTreeMap<String, JobRecord>>>,
        drive_stop: Arc<AtomicBool>,
        present: Vec<(String, PathBuf)>,
        selftest: SelfTest,
        cleanup_done: Option<Sender<()>>,
        copy_done: Option<Sender<String>>,
        copy_with: Option<CopyFn>,
        refresh_done: Option<Sender<String>>,
    ) -> Owner {
        let mut jobs = BTreeMap::new();
        let mut refused = Vec::new();
        let mut jobs_unread = false;
        for loaded in store.load_jobs() {
            match loaded {
                Ok(record) => {
                    let job_dir = store.job_dir(&record.id);
                    let settings = job_settings(&store, &job_dir);
                    // S73, widened at the final review: every job that can still run a step, a failed or held one
                    // included, has its book rebuilt from its folder, so a Retry's Plan or Decide reads the saved
                    // answers (design part 8.4). A filed or discarded job runs no step.
                    let book = match record.state {
                        State::Filed | State::Discarded => LookupBook::default(),
                        _ => rebuild_book(&job_dir, &parts.host.local_date()),
                    };
                    // Ruling T4-R8: a stale copy is read as pending, and engine.log names each such file once.
                    let mut stale_files: Vec<&str> = Vec::new();
                    for state in book.states.values() {
                        if let LookupState::Pending { reason: PendingReason::Stale(file) } = state {
                            if !stale_files.contains(&file.as_str()) {
                                stale_files.push(file);
                            }
                        }
                    }
                    for file in stale_files {
                        let reason = reason_text(&PendingReason::Stale(file.to_string()));
                        store.log(&format!("{}: {reason}", record.id));
                    }
                    lock(&shown).insert(record.id.clone(), record.clone());
                    let lookups = Arc::new(Mutex::new(book));
                    let job = Job { record, settings, generation: 0, disc: None, lookups, edits: Vec::new() };
                    jobs.insert(job.record.id.clone(), job);
                }
                Err(job) => {
                    store.log(&format!("a job is refused and left alone: {}", job.reason));
                    match job.id {
                        Some(id) => refused.push(id),
                        None => jobs_unread = true,
                    }
                }
            }
        }
        let slots = SlotQueue::new(store.settings().0.file_phase_concurrency as usize);
        let (drive_records, drives_writable) = match store.drives() {
            Ok(drives) => (drives, true),
            Err(error) => {
                store.log(&format!("drives.json is refused, so the drives are kept in memory only: {error}"));
                let format = DRIVES_FORMAT.to_string();
                let (drives, drive_incapable) = (BTreeMap::new(), Vec::new());
                (DrivesFile { format, drives, drive_incapable, told_questions: None }, false)
            }
        };
        let speeds = store.pace().unwrap_or_else(|error| {
            store.log(&format!("pace.json is dropped, so the expected times begin anew: {error}"));
            Pace::default()
        });
        let paces = Paces::new(speeds, Watch::new(parts.env.agent.clone(), Arc::clone(&parts.host)));
        let read = parts.own_version.as_ref().map_or_else(|| Ok(VersionCheck::default()), |_| store.version_check());
        let version_check = read.unwrap_or_else(|error| {
            store.log(&format!("version-check.json is dropped, so GitHub is asked anew: {error}"));
            VersionCheck::default()
        });
        let times = parts.app.as_ref().map(|(_, times)| *times).unwrap_or_default();
        let mut owner = Owner {
            store,
            parts,
            sender,
            notifications,
            stop_after,
            shown,
            drive_stop,
            jobs,
            refused,
            jobs_unread,
            drives: BTreeMap::new(),
            drive_records,
            drives_writable,
            token: DiscToken::default(),
            slots,
            paces,
            told_places: BTreeMap::new(),
            rounds_done: BTreeSet::new(),
            rounds_running: BTreeSet::new(),
            workers: Vec::new(),
            ejects: 0,
            threads: Vec::new(),
            awake_held: false,
            stopping: false,
            said_stopping: None,
            gate: ProgressGate::new(),
            struggling: Struggling::default(),
            wait_checks: WaitChecks::default(),
            selftest,
            share_secrets: BTreeSet::new(),
            checks: VecDeque::new(),
            checking: false,
            check_cancel: None,
            slot_events: BTreeMap::new(),
            placed: BTreeSet::new(),
            retry_rounds: BTreeSet::new(),
            rescans: BTreeSet::new(),
            quiet: None,
            leaving: None,
            kept: BTreeSet::new(),
            refeed: BTreeMap::new(),
            refeed_armed: BTreeSet::new(),
            command: None,
            cleanup_running: false,
            cleanup_again: false,
            cleanup_done,
            cleaned: Cleaned::default(),
            room_holds: BTreeMap::new(),
            copies: BTreeSet::new(),
            copy_done,
            copy_with,
            refreshing: BTreeSet::new(),
            refresh_again: BTreeSet::new(),
            refresh_failed: BTreeSet::new(),
            refresh_done,
            reviews: Vec::new(),
            refiles: BTreeMap::new(),
            answering: BTreeMap::new(),
            sheet_records: BTreeMap::new(),
            refile_saves: BTreeMap::new(),
            optical: Vec::new(),
            overview_due: None,
            overview_sent: None,
            overview_line: None,
            keeper: AppKeeper::new(times, Instant::now()),
            app_start: None,
            closed_folders: Vec::new(),
            for_app: Vec::new(),
            apps_of_this_version: BTreeSet::new(),
            version_check,
        };
        owner.tell_news();
        owner.restart(present);
        owner
    }

    /// The restart sequence (design part 5.10, L1, L1a, Rulings S70 to S75), run before `start` returns:
    /// 1. each disc in a drive is fingerprinted as an arrival's walk would be (`read_arrival`), and a drive record
    ///    whose drive holds no disc now is emptied, as a removal would;
    /// 2. `plan_restart` over the loaded jobs, those discs and drives.json;
    /// 3. each fed job has its disc noted, and each fed job that may still run a disc-phase step (`reads_drive`) has
    ///    that drive become its record's drive (review round 1, V2), and its EngineRestart transition is persisted
    ///    through the stop hook, whose true answer stops the engine before any resume action runs; an EngineRestart
    ///    that cannot be persisted feeds the state's failure row (`unpersisted`, V1); then, in each noted drive no fed
    ///    job holds, the disc of the latest job of its fingerprint is noted when that job failed in its disc phase, and
    ///    the drive becomes its record's drive, so a Retry uses the disc (spec 10.3);
    /// 4. the space promises of the resumed jobs (`rebuild_promises`, which reads no share and no staged file, so a
    ///    share that stalls never holds the restart up; engine.md:585), the token and the slot are rebuilt, the slot
    ///    seeded only with the planned holders whose state still holds a place and that `unpersisted` did not leave
    ///    with their persisted state (RR1-1, RR1-5), and the noted drives are recorded handled;
    /// 5. the resume actions are performed, each job left Ejected after its copy is fed the hold after the copy
    ///    (`hold_after_copy`, T36-R24), each job whose disc is out goes on when only extras still need it
    ///    (`extras_without_disc`), the slot is granted, then the arrivals are routed as fresh insertions;
    /// 6. the answers that waited when the engine stopped are given again (`give_kept_answers`, WR-R18).
    fn restart(&mut self, present: Vec<(String, PathBuf)>) {
        let host = Arc::clone(&self.parts.host);
        let mut present = present;
        present.sort();
        let mut walked = Vec::new();
        for (drive, root) in present {
            let slot = self.drive(&drive);
            slot.number += 1;
            slot.root = Some(root.clone());
            let number = slot.number;
            let outcome = read_arrival(&drive, &root, number, host.as_ref());
            self.note_walk(&outcome);
            walked.push(outcome);
        }
        let discs: Vec<(String, Option<String>)> = walked
            .iter()
            .map(|walk| match walk {
                Ok(arrival) => (arrival.drive.clone(), arrival.meta.fingerprint.clone()),
                Err(failed) => (failed.drive.clone(), None),
            })
            .collect();
        let emptied: Vec<String> = self
            .drive_records
            .drives
            .iter()
            .filter(|(drive, record)| record.fingerprint.is_some() && !discs.iter().any(|(id, _)| id == *drive))
            .map(|(drive, _)| drive.clone())
            .collect();
        for drive in emptied {
            self.record_drive(&drive, None, false);
        }
        let records: Vec<JobRecord> = self.jobs.values().map(|job| job.record.clone()).collect();
        let plan = plan_restart(&records, &discs, &self.drive_records);
        let mut resumed = Vec::new();
        for (id, disc_present) in &plan.feeds {
            let Some(job) = self.jobs.get_mut(id) else {
                continue;
            };
            let fingerprint = Some(job.record.fingerprint.as_str());
            let carrier = discs.iter().find(|(_, found)| found.as_deref() == fingerprint);
            let drive = carrier.map(|(drive, _)| drive.clone()).filter(|_| *disc_present);
            let token = plan.token.as_deref() == Some(id.as_str());
            match &drive {
                // V2: written with the EngineRestart line below; a file-phase job's drive, the one it ripped in, stays.
                Some(found) if reads_drive(&job.record.state) => job.note_disc(found),
                _ => job.disc = drive.clone(),
            }
            let event = Event::EngineRestart { disc_present: *disc_present };
            let (new, actions) = match reduce(&job.record.state, &event) {
                Ok(next) => next,
                Err(rejected) => {
                    let line = format!("rejected {} in {}", event_tag(&event), rejected.state.as_str());
                    self.store.job_log(id, &line);
                    continue;
                }
            };
            let Some(transition) = self.persist_transition(id, Some(event), new, actions, None) else {
                if self.stopping {
                    return;
                }
                continue;
            };
            if token {
                self.token.take(id);
            }
            self.publish(id);
            resumed.push((id.clone(), transition.actions));
        }
        self.note_failed_discs(&plan.noted, &discs);
        // engine.md:585: `rebuild_promises` reads no share, so this lock is never held across share input and output.
        {
            let mut promises = lock(&self.parts.promises);
            for (id, _) in &resumed {
                let Some(job) = self.jobs.get(id) else {
                    continue;
                };
                let (shares, job_dir) = (self.parts.shares.as_ref(), self.store.job_dir(id));
                rebuild_promises(&mut promises, shares, &job.record, &job.settings, &job_dir);
            }
        }
        // RR1-5: a job whose EngineRestart could not be persisted was failed, and holds no place; one whose failure
        // could not be persisted either keeps its persisted state with no step and left its place (RR1-1).
        let holders: Vec<String> = plan
            .slot_holders
            .iter()
            .filter(|id| !self.kept.contains(*id))
            .filter(|id| self.jobs.get(*id).is_some_and(|job| holds_slot(&job.record.state)))
            .cloned()
            .collect();
        self.slots.seed(&holders, &plan.slot_queue);
        for drive in &plan.noted {
            let fingerprint = discs.iter().find(|(id, _)| id == drive).and_then(|(_, found)| found.clone());
            let record = DriveRecord { fingerprint: fingerprint.clone(), handled: true };
            if self.drive_records.drives.get(drive) != Some(&record) {
                self.record_drive(drive, fingerprint, true);
            }
        }
        for (id, actions) in &resumed {
            self.perform(id, actions, None);
        }
        // T36-R24: a job left Ejected after its copy is fed the hold its EngineRestart does not give.
        for id in &plan.held_after_copy {
            if self.stopping {
                return;
            }
            if !self.kept.contains(id) {
                self.hold_after_copy(id);
            }
        }
        // The same for a job whose disc is out while only extras still need it.
        for (id, actions) in &resumed {
            if self.stopping {
                return;
            }
            if !self.kept.contains(id) {
                self.extras_without_disc(id, actions);
            }
        }
        // T35-R18: a restart loses every timer, so each loaded job that waits in one of the four states gets its timed
        // check again, its count of returns started again.
        let waiting: Vec<String> = self
            .jobs
            .values()
            .filter(|job| wait_check_minutes(&job.record.state).is_some())
            .map(|job| job.record.id.clone())
            .collect();
        for id in waiting {
            if !self.stopping && !self.wait_checks.armed(&id) {
                self.arm_wait_check(&id);
            }
        }
        self.grant_next();
        // Design part 7.5, call 10: a pending dataset copy is retried at engine start.
        self.start_copies();
        let arrivals = walked.into_iter().filter(|walk| {
            let drive = match walk {
                Ok(arrival) => &arrival.drive,
                Err(failed) => &failed.drive,
            };
            plan.arrivals.contains(drive)
        });
        for outcome in arrivals.collect::<Vec<_>>() {
            if self.stopping {
                return;
            }
            self.on_arrival(outcome);
        }
        self.give_kept_answers(&records);
    }

    /// Writes what waits for its turn, in the file phase's queue or for the disc phase's token, to `kept-answers.json`,
    /// for the next engine to give it again (WR-R18), and empties the queues, so that this one never does. First come
    /// the jobs that have their place in the file phase already, then the file phase's queue, then the token's. The
    /// answers of a filing again are saved with its job before that, as at its grant. When the file cannot be written,
    /// the job.log of each job says that its answer is lost. Known and left so: a sign-out or a restart of Windows ends
    /// the engine without a stop (`lazymkv_platform`'s `win::console`), so the file is not written there at all, and
    /// the answers are lost, as at a crash. Def: the installer's watcher, task 5. Use: `close_and_stop`, and `run` when
    /// a part failed.
    fn keep_waiting_answers(&mut self) {
        for (id, pending) in std::mem::take(&mut self.refile_saves) {
            if let Err(error) = self.save_refile(&id, pending) {
                self.slot_events.remove(&id);
                self.refile_not_saved(&id, &error);
            }
        }
        let placed = std::mem::take(&mut self.placed);
        let (mut waiting, for_token): (Vec<_>, Vec<_>) =
            self.token.take_events().into_iter().partition(|(id, _)| placed.contains(id));
        let mut for_slot = std::mem::take(&mut self.slot_events);
        waiting.extend(self.slots.queued().filter_map(|id| for_slot.remove_entry(id)));
        waiting.extend(for_token);
        let answers: Vec<KeptAnswer> = waiting
            .into_iter()
            .map(|(job, event)| {
                let updated_unix = self.jobs.get(&job).map_or(0, |held| held.record.updated_unix);
                KeptAnswer { job, updated_unix, event }
            })
            .collect();
        if let Err(error) = self.store.keep_answers(&answers) {
            self.store.log(&format!("the answers that wait for their turn could not be kept: {error}"));
            for KeptAnswer { job, event, .. } in &answers {
                let tag = event_tag(event);
                self.store.job_log(job, &format!("the {tag} that waited for its turn is lost at this stop: {error}"));
            }
        }
    }

    /// Gives the answers that the last stop kept (`keep_waiting_answers`) again, in their order, each as it was given
    /// first. One that its job no longer takes is dropped with `deliver`'s line, and one of a job that is not there
    /// with a line in engine.log. So is one whose job has another `updated_unix` in `loaded`, the records as the start
    /// found them, with a line in job.log: a start that could not delete the file gave nothing, and the job's record
    /// has changed since the file was written. No start changes that time of a held, failed or filed job. It does of
    /// a waiting one (EngineRestart), hence `loaded`; its return is then lost after a start that could not delete the
    /// file, and the job waits on. Def: the installer's watcher, task 5. Use: `restart`.
    fn give_kept_answers(&mut self, loaded: &[JobRecord]) {
        if self.stopping {
            return;
        }
        let kept = match self.store.take_kept_answers() {
            Ok(kept) => kept,
            Err(error) => return self.store.log(&format!("the answers of the last stop are not given: {error}")),
        };
        for KeptAnswer { job: id, updated_unix, event } in kept {
            let tag = event_tag(&event);
            let Some(job) = self.jobs.get(&id) else {
                self.store.log(&format!("an answer of the last stop, {tag}, is not given: {}", no_job(&id)));
                continue;
            };
            let state = &job.record.state;
            if reduce(state, &event).is_err() {
                self.store.job_log(&id, &format!("rejected {tag} in {}", state.as_str()));
                continue;
            }
            if !loaded.iter().any(|record| record.id == id && record.updated_unix == updated_unix) {
                let line = format!("the {tag} kept at the last stop is not given: the job has changed since");
                self.store.job_log(&id, &line);
                continue;
            }
            let for_slot = match &event {
                Event::ReviewApproved { .. } | Event::ReFinalise { .. } => true,
                Event::Retry => !matches!(state, State::Failed { from, .. } if from.is_disc_phase()),
                _ => false,
            };
            if for_slot {
                self.wait_for_slot(&id, event);
            } else {
                self.deliver(&id, event);
            }
            if self.stopping {
                return;
            }
        }
    }

    /// Step 3's second half (spec 10.3, L1a): in each of the `noted` drives that no job's disc is in, the disc's
    /// latest job, by (`created_unix`, `id`), has its disc noted there when it is `Failed` from a disc-phase state, and
    /// that drive becomes its record's drive (written with its next transition). A Retry then plans or rips with the
    /// disc, as it would have before the restart, instead of waiting for a removal and a reinsertion.
    fn note_failed_discs(&mut self, noted: &[String], discs: &[(String, Option<String>)]) {
        for drive in noted {
            let Some(fingerprint) = discs.iter().find(|(id, _)| id == drive).and_then(|(_, found)| found.clone()) else {
                continue;
            };
            if self.jobs.values().any(|job| job.disc.as_deref() == Some(drive.as_str())) {
                continue;
            }
            let latest = self
                .jobs
                .values_mut()
                .filter(|job| job.record.fingerprint == fingerprint)
                .max_by(|a, b| (a.record.created_unix, &a.record.id).cmp(&(b.record.created_unix, &b.record.id)));
            let Some(job) = latest else {
                continue;
            };
            if job.disc.is_none() && matches!(&job.record.state, State::Failed { from, .. } if from.is_disc_phase()) {
                job.note_disc(drive);
            }
        }
    }

    /// The loop: one message at a time, until `Msg::Stop`, the stop hook, which may already have stopped the restart
    /// sequence (`Owner::restart`), or a `shutdown` request. After the restart sequence and after each message, a
    /// changed MakeMKV version or key state is delivered (design part 3.7), and before a step's end, so that a job does
    /// not wait yet for news that its own step brought (SU-R4). While a forced shutdown waits for its steps, only
    /// `quiet_message` runs, and the shutdown ends once no step runs (design part 3.8). What is due at a time
    /// (`next_due`) runs when that time comes with no message, and after the first message that ends past it, so a
    /// stream of messages never holds it up (EP-R3). Where the configuration says so, the first look at the folders
    /// begins before the first message (EP-R24). A part that failed also ends the loop, once the answers that wait for
    /// their turn are kept (WR-R18), and the clients then hear that the engine starts again (WR-R8), or why a stop that
    /// waits was asked for. Such a stop ends the loop after the message with which the last running step ended
    /// (`steps_ended`), or is taken back after the one with which its last asker went (`askers_gone`). An engine that
    /// follows one that ended by itself says so before the first message, so before any client is let in (WR-R10).
    fn run(mut self, inbox: Receiver<Msg>) {
        let mut reason = StopReason::Stop;
        if self.parts.restarted {
            self.send_and_keep(self.of_no_disc(NotifyEvent::EngineRestarted, &words::About::default()));
        }
        self.start_version_look(VERSION_FIRST_LOOK_MINUTES);
        self.makemkv_changed();
        // No client is there yet, so this only notes where the discs are.
        self.tell_moved();
        if self.parts.folders_at_start && !self.stopping {
            self.queue_check(NO_CLIENT, None, CheckWork::Folders { second: false });
        }
        self.after_message();
        while !self.stopping {
            let received = match self.next_due() {
                Some(due) => inbox.recv_timeout(due.saturating_duration_since(Instant::now())),
                None => inbox.recv().map_err(RecvTimeoutError::from),
            };
            let message = match received {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Msg::PartFailed(part)) if self.quiet.is_none() => {
                    self.store.log(&format!("{part} failed, so the engine ends"));
                    self.keep_waiting_answers();
                    reason = StopReason::Restart;
                    break;
                }
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => {
                    self.on_due(Instant::now());
                    continue;
                }
            };
            if self.quiet.is_some() {
                self.quiet_message(message);
            } else {
                // All news, before the step's end is handled: what its own listing saw first, such as a new key, its
                // scan or rip ran with. When MakeMKV refused that, the job waits only from here on, and the news must
                // not send it back to a second try. The jobs that wait already get it (SU-R4).
                if matches!(message, Msg::StepDone { .. }) {
                    self.makemkv_changed();
                }
                self.on_message(message);
            }
            if self.quiet.is_some() && self.workers.is_empty() {
                self.finish_shutdown();
            }
            self.askers_gone();
            self.steps_ended();
            self.makemkv_changed();
            if self.parts.env.makemkv.take_named() {
                self.mark_overview();
            }
            self.tell_moved();
            self.after_message();
            let now = Instant::now();
            if self.next_due().is_some_and(|due| due <= now) {
                self.on_due(now);
            }
        }
        self.shut_down(&inbox, reason);
    }

    /// When `on_due` has something to do next; None while nothing waits for a time, and while the engine stops, so the
    /// loop then waits for messages only. Each thing that waits for a time adds its own here. Def: the desktop app's
    /// engine part, task 2.
    fn next_due(&self) -> Option<Instant> {
        if self.quiet.is_some() || self.stopping {
            return None;
        }
        let overview = self.overview_due.filter(|_| self.parts.clients.count() > 0);
        let app = self.parts.app.as_ref().and(self.keeper.due());
        overview.into_iter().chain(app).min()
    }

    /// Does what is due at `now`, and leaves nothing due at or before it, so the loop never spins. Def: the desktop
    /// app's engine part, task 2.
    fn on_due(&mut self, now: Instant) {
        if self.overview_due.is_some_and(|due| due <= now) {
            self.push_overview();
        }
        if self.keeper.due().is_some_and(|due| due <= now) {
            self.look_for_app(now);
        }
    }

    /// A look for the desktop app that is due at `now`: starts one when none runs, on a thread of its own, since
    /// Windows can take long to start a program. As long as it takes, that start counts as an app that runs, so there
    /// is never a second one beside it. Def: the desktop app's engine part, task 5.
    fn look_for_app(&mut self, now: Instant) {
        let Some((app, _)) = &self.parts.app else {
            return;
        };
        if self.app_start.as_ref().is_some_and(|start| !start.is_finished()) {
            return self.keeper.starting(now);
        }
        match self.keeper.look(app.runs(), now) {
            Some(AppStep::Start) => {
                let (app, store) = (Arc::clone(app), Arc::clone(&self.store));
                // The thread writes its line itself: a stop may no longer read messages, but it joins the thread.
                self.app_start = Some(thread::spawn(move || match app.start() {
                    Ok(()) => store.log("the desktop app was started"),
                    Err(error) => store.log(&format!("the desktop app could not be started: {error}")),
                }));
            }
            Some(AppStep::GiveUp) => self.store.log(APP_GIVEN_UP),
            Some(AppStep::Silent) => self.store.log(APP_SILENT),
            None => {}
        }
    }

    /// Something the overview shows may have changed: it is due `OVERVIEW_EVERY` after the last push, or now. Nothing
    /// is built here, since that reads settings.json and the store of secrets (EP-R2). With no client nobody is owed
    /// anything: the next one's snapshot has it all. Def: the desktop app's engine part, task 2.
    fn mark_overview(&mut self) {
        if self.overview_due.is_none() && self.parts.clients.count() > 0 {
            let now = Instant::now();
            self.overview_due = Some(self.overview_sent.map_or(now, |sent| (sent + OVERVIEW_EVERY).max(now)));
        }
    }

    /// Pushes the overview a client is still owed; nothing when none is owed. Called when it is due, and at once before
    /// a stop, after which nothing is due any more: a client's last word is then never an old state. Def: the desktop
    /// app's engine part, task 2.
    fn push_overview(&mut self) {
        if self.overview_due.is_some() && self.parts.clients.count() > 0 {
            let overview = self.overview();
            self.tell_overview(&overview);
        }
    }

    /// `overview` is what every client knows from here on: it is pushed to those there are, unless it is the one that
    /// went out last. Def: the desktop app's engine part, task 2.
    fn tell_overview(&mut self, overview: &Overview) {
        self.overview_due = None;
        let line = push_line(&Push::Overview(overview.clone()), None);
        if self.overview_line.as_ref() == Some(&line) {
            return;
        }
        if self.parts.clients.count() > 0 {
            self.parts.clients.broadcast(&line);
            self.overview_sent = Some(Instant::now());
        }
        self.overview_line = Some(line);
    }

    /// One message, outside a forced shutdown.
    fn on_message(&mut self, message: Msg) {
        match message {
            // `run` takes both.
            Msg::Stop | Msg::PartFailed(_) => {}
            Msg::Drive(DriveEvent::Arrived { drive, root }) => self.on_arrived(drive, root),
            Msg::Drive(DriveEvent::Removed { drive }) => self.on_removed(&drive),
            Msg::Arrival(outcome) => self.on_arrival(outcome),
            Msg::Optical(drives) => {
                self.optical = drives;
                self.mark_overview();
            }
            Msg::StepDone { job, generation, result } => self.on_step_done(&job, generation, result),
            Msg::Progress { job, generation, step, title, fraction } => {
                self.on_progress(job, generation, step, title, fraction)
            }
            Msg::Struggling { job, generation } => self.on_struggling(&job, generation),
            Msg::Pace { job, generation, news } => self.on_pace(&job, generation, news),
            Msg::Timer { job } => self.on_timer(&job),
            Msg::Refeed { job } => self.on_refeed(&job),
            Msg::WaitCheck { job, round } => self.on_wait_check(&job, round),
            Msg::RoundDone { job, pending } => self.on_round_done(&job, pending),
            Msg::Ejected { drive, stuck } => self.on_ejected(&drive, stuck.as_deref()),
            Msg::Connect(stream) => self.on_connect(stream),
            Msg::Request { client, id, request } => self.on_request(client, id, request),
            Msg::Checked { client, id, outcome } => self.on_checked(client, id, outcome),
            Msg::CheckListed => self.release_check_token(),
            Msg::Log(line) => self.store.log(&line),
            Msg::CommandDone { client, id, exit } => {
                self.command = None;
                self.reply(client, id, command_answer(exit).map_err(Refusal::from));
            }
            Msg::CommandRefetched { client, id, words, refetched, warnings } => {
                self.on_command_refetched(client, id, words, refetched, warnings)
            }
            Msg::Gone { client } => {
                self.kill_command_of(client);
                self.keeper.gone(client, Instant::now());
                self.apps_of_this_version.remove(&client);
            }
            Msg::Cleanup => self.start_cleanup(),
            Msg::CleanupDone => self.cleanup_ended(),
            Msg::TuningCopy => self.start_copies(),
            Msg::TuningCopied { job, retry, end } => self.copy_ended(&job, retry, end),
            Msg::Refresh { job } => self.request_refresh(&job),
            Msg::Refreshed { job, failed } => self.refresh_ended(&job, failed),
            Msg::ReviewBuilt { client, id, job, answer, fetched } => {
                self.review_built(client, id, &job, answer, fetched)
            }
            Msg::DiscardPreviewed { client, id, answer } => self.reply(client, id, Ok(answer)),
            Msg::RefileChecked { client, id, job, checked } => self.refile_checked(client, id, &job, checked),
            Msg::IdentitySearched { client, id, answer } => self.reply(client, id, answer),
            Msg::Scored { client, id, answer } => self.reply(client, id, answer.map_err(Refusal::from)),
            Msg::IdentityFetched { client, id, job, fetched } => self.identity_fetched(client, id, &job, fetched),
            Msg::RoomAsk { for_job, volume, free, ask, reply } => {
                let _ = reply.send(self.room_for(&for_job, &volume, free, &ask));
            }
            Msg::RoomDone { volume, job, end } => self.room_done(volume, &job, end),
            Msg::RipsGone { jobs } => self.rips_gone(&jobs),
            Msg::DiscardCleaned { job } => self.cleaned.note(job),
            Msg::TestMessageSent { client, id, answer } => self.reply(client, id, answer.map_err(Refusal::from)),
            Msg::FoldersAgain => self.queue_check(NO_CLIENT, None, CheckWork::Folders { second: true }),
            Msg::VersionLook => self.look_for_version(),
            Msg::VersionAnswer(answer) => self.on_version_answer(answer),
        }
    }

    /// One message while a forced shutdown waits for its steps (design part 3.8, PF-29): a step's end is fed, with
    /// only its notifications performed, the progress of a step that was not cancelled still goes out, and nothing new
    /// starts: the shutdown bumped the generation of each step it cancelled, so the progress of those stops too, and of
    /// their news only the speed of a piece that ended well is kept. Drive events, arrivals,
    /// timers and lookup rounds are dropped, a new client is told `stopping` with the shutdown's reason and closed
    /// (`turn_away`), and every request is refused. The shutdown stopped and answered a running command already
    /// (`stop_command`), so its end is dropped; a client that leaves still kills a command it runs (Ruling T3-22-c). A
    /// cleanup pass's end is handled as outside one, so `busy` never stays set, and a new pass is not started (design
    /// part 5.9); a copy's end and a refresh's end likewise, and no copy or refresh starts (design part 7.5).
    fn quiet_message(&mut self, message: Msg) {
        match message {
            Msg::StepDone { job, generation, result } => self.on_step_done(&job, generation, result),
            Msg::Progress { job, generation, step, title, fraction } => {
                self.on_progress(job, generation, step, title, fraction)
            }
            Msg::Pace { job, news, .. } => self.keep_speed(&job, &news),
            Msg::Ejected { drive, stuck } => self.on_ejected(&drive, stuck.as_deref()),
            Msg::RoundDone { job, .. } => {
                self.rounds_running.remove(&job);
                self.retry_rounds.remove(&job);
            }
            Msg::Request { client, id, .. } => self.parts.clients.send(client, error_line(id, STOPPING)),
            Msg::Checked { client, id, outcome } => {
                self.checking = false;
                self.check_cancel = None;
                self.release_check_token();
                // T35-R18, EP-R24: a timed check and a look at the folders answer no client.
                if !matches!(outcome, CheckOutcome::Timed { .. } | CheckOutcome::Folders { .. }) {
                    self.parts.clients.send(client, error_line(id, STOPPING));
                }
            }
            Msg::CheckListed => self.release_check_token(),
            Msg::Connect(stream) => {
                let reason = self.quiet.as_ref().map(|quiet| quiet.reason).unwrap_or_default();
                self.turn_away(stream, reason);
            }
            Msg::Log(line) => self.store.log(&line),
            Msg::PartFailed(part) => self.failed_while_stopping(part),
            Msg::Gone { client } => self.kill_command_of(client),
            Msg::CommandDone { .. } | Msg::CommandRefetched { .. } => {}
            Msg::CleanupDone => self.cleanup_ended(),
            Msg::TuningCopied { job, retry, end } => self.copy_ended(&job, retry, end),
            Msg::Refreshed { job, failed } => self.refresh_ended(&job, failed),
            // A document built before the shutdown began still answers its request (phase 3 design, part 6.2).
            Msg::ReviewBuilt { client, id, answer, .. } => self.reply(client, id, answer),
            // A preview counted before the shutdown began still answers its request, as a review does.
            Msg::DiscardPreviewed { client, id, answer } => self.reply(client, id, Ok(answer)),
            // A search sent before the shutdown began still answers its request, as a review does: it saved nothing.
            Msg::IdentitySearched { client, id, answer } => self.reply(client, id, answer),
            // So does a score counted before the shutdown began: it changed nothing.
            Msg::Scored { client, id, answer } => self.reply(client, id, answer.map_err(Refusal::from)),
            // A re-filing checked during a forced shutdown is refused: nothing of it was saved (ruling T33-R3).
            Msg::RefileChecked { client, id, job, .. } => {
                self.refiles.remove(&job);
                self.parts.clients.send(client, error_line(id, STOPPING));
            }
            // An approval whose record arrives during a forced shutdown is refused, as a re-filing is: nothing of it
            // was saved (ruling T34-R11).
            Msg::IdentityFetched { client, id, job, .. } => {
                self.answering.remove(&job);
                self.parts.clients.send(client, error_line(id, STOPPING));
            }
            // Nothing is deleted for room while a forced shutdown waits: the asking job waits for space.
            Msg::RoomAsk { reply, .. } => {
                let _ = reply.send(None);
            }
            // A pass that ran on during the forced shutdown found the job's data gone, as outside one.
            Msg::DiscardCleaned { job } => self.cleaned.note(job),
            // The reports of the rooms are dropped like the asks, not the holds: a stop or a forced shutdown grants
            // nothing, and a restart forgets the holds (ruling T35-E32).
            Msg::RoomDone { .. } | Msg::RipsGone { .. } => {}
            // A test message asked for before the shutdown began still answers its request.
            Msg::TestMessageSent { client, id, answer } => self.reply(client, id, answer.map_err(Refusal::from)),
            // The forced shutdown cancelled every running rip and bumped its generation, so no mark is taken.
            Msg::Drive(_)
            | Msg::Struggling { .. }
            | Msg::Arrival(_)
            | Msg::Optical(_)
            | Msg::Timer { .. }
            | Msg::Refeed { .. }
            | Msg::WaitCheck { .. }
            | Msg::Cleanup
            | Msg::TuningCopy
            | Msg::Refresh { .. }
            | Msg::FoldersAgain
            | Msg::VersionLook
            | Msg::VersionAnswer(_)
            | Msg::Stop => {}
        }
    }

    /// `Msg::Cleanup` (design part 5.9, S40; Ruling T4-R11): unless a pass runs, one `CleanupJob` per job, in id order
    /// and whatever its state, from its record, its own settings (ENG-19) and its lookup book, handed to a pass on a
    /// thread of its own, which `shut_down` joins. The pass writes engine.log through the store, reads the stop flag
    /// `shut_down` raises before each job (Ruling FR-1), and sends `Msg::Refresh` for each job whose TMDb copy it
    /// deleted (design part 7.5), then `Msg::CleanupDone` at its end. First, whether a pass runs or not, every pending
    /// dataset copy is retried (`start_copies`, call 10), and every failed recordings refresh (design part 7.5), so on
    /// an idle engine a copy waits for `tuning_root` at most a cleanup period; the pass reads each record as it is when
    /// it starts, so a copy that lands during it frees the staging data at the next pass (C2). Each job's
    /// `library_roots` are its own settings' `movies_root` and `tv_root` that are set (phase 3 design, part 6.8), and
    /// its `tuning_root` its own settings' (ruling T33-R11). A job `left_out_of_cleanup` names is left out of the pass:
    /// a Discarded job whose dataset copy thread still runs, so its staging folder and its dataset copy are never
    /// deleted under a running copy, and `copy_ended` starts another pass for it (P3-T10); and a job whose re-filing is
    /// checked or queued (`refiling`), so its rip is never deleted under it (ruling T33-R15). A Discarded job that an
    /// earlier pass of this engine run found cleaned (`cleaned`) is handed `without_roots`, so no share is asked for it
    /// and no root's line counts it as skipped; its TMDb copies still go (T35-R29). The pass sends `Msg::Refresh` for
    /// each job whose TMDb copy it deleted, `Msg::DiscardCleaned` for each discarded job it found cleaned and one
    /// `Msg::RipsGone` for the marked jobs whose rip it found gone (T35-E32), all before `Msg::CleanupDone`. A pass
    /// that panics, as a call of a share can, writes the engine.log line `cleanup: the pass panicked: <text>` and ends
    /// as one that found nothing (the desktop app's engine part, task 12).
    fn start_cleanup(&mut self) {
        self.start_copies();
        for id in std::mem::take(&mut self.refresh_failed) {
            self.request_refresh(&id);
        }
        if self.cleanup_running {
            return;
        }
        let jobs: Vec<CleanupJob> = self
            .jobs
            .values()
            .filter(|job| {
                let id = &job.record.id;
                !left_out_of_cleanup(&job.record.state, self.copies.contains(id), self.refiling(id))
            })
            .map(|job| {
                let handed = CleanupJob {
                    id: job.record.id.clone(),
                    record: job.record.clone(),
                    staging_root: job.settings.staging_root.clone(),
                    library_roots: [&job.settings.movies_root, &job.settings.tv_root]
                        .into_iter()
                        .filter_map(|root| configured_root(root.as_deref()).map(str::to_string))
                        .collect(),
                    tuning_root: job.settings.tuning_root.clone(),
                    retention_days: job.settings.retention_days,
                    lookups: Arc::clone(&job.lookups),
                };
                let cleaned = job.record.state == State::Discarded && self.cleaned.has(&job.record.id);
                if cleaned {
                    without_roots(handed)
                } else {
                    handed
                }
            })
            .collect();
        self.cleanup_running = true;
        let store = Arc::clone(&self.store);
        let shares = Arc::clone(&self.parts.shares);
        let data = self.parts.env.data.clone();
        let (today, now) = (self.parts.host.local_date(), self.parts.host.now_unix());
        let sender = self.sender.clone();
        let stop = Arc::clone(&self.drive_stop);
        self.threads.push(thread::spawn(move || {
            let pass = || run_pass(jobs, &data, shares.as_ref(), &today, now, &stop, &|line| store.log(&line));
            let done = panic::catch_unwind(AssertUnwindSafe(pass)).unwrap_or_else(|payload| {
                store.log(&format!("cleanup: the pass panicked: {}", panic_text(&*payload)));
                PassDone::default()
            });
            // Design part 7.5: the owner reads every Refresh before the pass's end.
            for job in done.refreshed {
                let _ = sender.send(Msg::Refresh { job });
            }
            // T35-R29: so is every discarded job the pass found cleaned.
            for job in done.cleaned {
                let _ = sender.send(Msg::DiscardCleaned { job });
            }
            // T35-E32: so are the marked jobs whose rip the pass found gone.
            if !done.rip_gone.is_empty() {
                let _ = sender.send(Msg::RipsGone { jobs: done.rip_gone });
            }
            let _ = sender.send(Msg::CleanupDone);
        }));
    }

    /// `Msg::CleanupDone` (design part 5.9): no pass runs any more, and the testkit hears of it. When `cleanup_again`
    /// is set, another pass starts at once, except during a stop or a forced shutdown (phase 3 design, part 6.8;
    /// P3-T10). Outside those, every job in AwaitingSpace gets a timed check first, since the pass may have freed room
    /// (design part 9.4; T35-R18).
    fn cleanup_ended(&mut self) {
        self.cleanup_running = false;
        if let Some(done) = &self.cleanup_done {
            let _ = done.send(());
        }
        if self.stopping || self.quiet.is_some() {
            return;
        }
        // Design part 9.4: a pass may have freed room, so every job in AwaitingSpace is checked at once.
        let short: Vec<String> = self
            .jobs
            .values()
            .filter(|job| matches!(job.record.state, State::AwaitingSpace { .. }))
            .map(|job| job.record.id.clone())
            .collect();
        for id in short {
            self.queue_timed(&id);
        }
        if self.cleanup_again {
            self.cleanup_again = false;
            self.start_cleanup();
        }
    }

    /// A pass for a discarded job's data (phase 3 design, part 6.8: the first runs at once): started now, or, while a
    /// pass runs that read the records before the discard, at its end (`cleanup_again`). Nothing starts during a stop
    /// or a forced shutdown. Def: P3-T10. Use: P3-T15, P3-T16.
    fn cleanup_for_discard(&mut self) {
        if self.stopping || self.quiet.is_some() {
            return;
        }
        if self.cleanup_running {
            self.cleanup_again = true;
        } else {
            self.start_cleanup();
        }
    }

    /// Starts a refresh of `id`'s recordings on a thread of its own (design part 7.5), or marks one to run again when
    /// one runs. Nothing starts while the engine stops or a forced shutdown waits, for an unknown job, or for a job
    /// whose own settings do not keep tuning evidence or name no `tuning_root`. The thread, which `shut_down` joins,
    /// asks the share of `tuning_root` and runs `refresh_recordings` into `<tuning_root>\recordings\<id>\`: a root not
    /// reached or a failed refresh writes its job.log line, each deleted copy its engine.log line, and whatever the
    /// end, a panic included, it sends `Msg::Refreshed`, saying whether it failed; a failed refresh is retried at the
    /// next cleanup pass (`refresh_failed`). `refreshing` keeps one owner refresh per job; `refresh_recordings`' claim
    /// on its target also orders it after a relayed retune's refresh of the same folder (T5-R67). Def: T5-20.
    /// Use: T5-20, T5-22.
    fn request_refresh(&mut self, id: &str) {
        if self.stopping || self.quiet.is_some() {
            return;
        }
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        if !job.settings.keep_tuning_evidence {
            return;
        }
        let Some(root) = job.settings.tuning_root.clone().filter(|root| !root.trim().is_empty()) else {
            return;
        };
        if self.refreshing.contains(id) {
            self.refresh_again.insert(id.to_string());
            return;
        }
        self.refreshing.insert(id.to_string());
        let store = Arc::clone(&self.store);
        let shares = Arc::clone(&self.parts.shares);
        let sender = self.sender.clone();
        let job_dir = self.store.job_dir(id);
        let target = Path::new(&root).join(RECORDINGS).join(id);
        let job = id.to_string();
        self.threads.push(thread::spawn(move || {
            let refresh = || match shares.reach(&root) {
                Reach::Unreachable(why) => {
                    let line = format!("tuning recordings refresh failed: tuning_root was not reached: {why}");
                    store.job_log(&job, &line);
                    true
                }
                Reach::Reachable => match refresh_recordings(&job_dir, &target) {
                    Ok(end) => {
                        for path in &end.deleted {
                            store.log(&format!(
                                "{job}: tuning recordings: deleted {path}, which the job folder no longer holds"
                            ));
                        }
                        false
                    }
                    Err(error) => {
                        store.job_log(&job, &format!("tuning recordings refresh failed: {error}"));
                        true
                    }
                },
            };
            let failed = panic::catch_unwind(AssertUnwindSafe(refresh)).unwrap_or_else(|payload| {
                let text = panic_text(&*payload);
                store.job_log(&job, &format!("tuning recordings refresh failed: it panicked: {text}"));
                true
            });
            let _ = sender.send(Msg::Refreshed { job, failed });
        }));
    }

    /// `Msg::Refreshed`: the job leaves `refreshing`, enters `refresh_failed` when its refresh failed and leaves it
    /// otherwise, the testkit hears of it, and a marked job is refreshed again. Def: T5-20. Use: T5-20.
    fn refresh_ended(&mut self, id: &str, failed: bool) {
        self.refreshing.remove(id);
        if failed {
            self.refresh_failed.insert(id.to_string());
        } else {
            self.refresh_failed.remove(id);
        }
        if let Some(done) = &self.refresh_done {
            let _ = done.send(id.to_string());
        }
        if self.refresh_again.remove(id) {
            self.request_refresh(id);
        }
    }

    /// Starts the dataset copy of `id` on a thread of its own (design part 7.5, EVID-4; call 10), `retry` for every
    /// attempt but the one after the unit's DecisionDone. Nothing starts while the engine stops or a forced shutdown
    /// waits, for an unknown job, for a job whose `tuning_copy` is not pending, or for one whose copy runs. A job whose
    /// own settings name no `staging_root` or `tuning_root`, or a blank one (`configured_root`, as `Settings::validate`
    /// reads it), gets the job.log line `pending_line(retry, "<name> is unset")` and no thread. The thread, which
    /// `shut_down` joins, runs `copy_dataset` with the engine's stop flag and the testkit's `copy_with`, and sends
    /// `Msg::TuningCopied`, for a copy that panicked too, which failed with the panic's text; it asks the shares, so
    /// the owner thread does not. The copy takes only the titles whose record has a staged file (`staged_keys`, by
    /// `has_staged_file`, T36-E21), so a copy-mode title that is not wanted and was never extracted keeps no copy
    /// pending (phase 3 pull request 7, Task 1b).
    fn start_copy(&mut self, id: &str, retry: bool) {
        if self.stopping || self.quiet.is_some() || self.copies.contains(id) {
            return;
        }
        let Some(job) = self.jobs.get(id).filter(|job| job.record.tuning_copy == Some(TuningCopy::Pending)) else {
            return;
        };
        let staging = configured_root(job.settings.staging_root.as_deref());
        let tuning = configured_root(job.settings.tuning_root.as_deref());
        let (staging_root, tuning_root) = match (staging, tuning) {
            (Some(staging), Some(tuning)) => (staging.to_string(), tuning.to_string()),
            (None, _) => return self.store.job_log(id, &pending_line(retry, "staging_root is unset")),
            (_, None) => return self.store.job_log(id, &pending_line(retry, "tuning_root is unset")),
        };
        let keys = staged_keys(&job.record);
        let job_dir = self.store.job_dir(id);
        let copy_job = TuningJob { id: id.to_string(), job_dir, staging_root, tuning_root, keys };
        self.copies.insert(id.to_string());
        let shares = Arc::clone(&self.parts.shares);
        let stop = Arc::clone(&self.drive_stop);
        let copy = self.copy_with.clone();
        let sender = self.sender.clone();
        self.threads.push(thread::spawn(move || {
            let step = copy.as_ref().map(|copy| copy.as_ref() as &dyn Fn(&Path, &Path) -> io::Result<u64>);
            let end = panic::catch_unwind(AssertUnwindSafe(|| copy_dataset(&copy_job, shares.as_ref(), &stop, step)))
                .unwrap_or_else(|payload| CopyEnd::Failed(panic_text(&*payload)));
            let _ = sender.send(Msg::TuningCopied { job: copy_job.id, retry, end });
        }));
    }

    /// Retries every pending dataset copy that does not run, in id order (design part 7.5; call 10): at engine start,
    /// before another step is handed, at each cleanup pass and at `Msg::TuningCopy`. A retry only copies.
    fn start_copies(&mut self) {
        let ids: Vec<String> = self.jobs.keys().cloned().collect();
        for id in ids {
            self.start_copy(&id, true);
        }
    }

    /// A copy thread ended (design part 7.5; call 10, T5-R14). `Landed` writes the job.log line `COPIED` and makes
    /// `tuning_copy` done; `Nothing` writes `tuning copy: no staged tuning
    /// folder, so nothing is owed (C2)` and takes `tuning_copy` out, so the cleanup deletes the staging data once the
    /// job's retention has passed; `Waiting` writes `pending_line` and adds the note `tuning_evidence_pending` unless
    /// the job holds it; `Failed` writes `pending_line` and changes no record; `Stopped` writes nothing. A changed
    /// record, with `updated_unix` now, is written with `Store::write_record` (no transition) and then becomes the
    /// job's record and is published; one that cannot be written leaves the record in memory as it was, with the
    /// engine.log line `<id>: state.json could not be written after the tuning copy: <error>`, so the copy stays
    /// pending and runs again at the next trigger. Once a `Landed` record, or any record of a job in Filed,
    /// NeedsReview or Failed, is written, the job's recordings are refreshed (design part 7.5). Last, the testkit hears
    /// of the attempt.
    /// A copy of a job discarded while it ran changes no record, since its `tuning_copy` says dropped: its end
    /// writes `tuning copy: ended after the discard, so the record keeps dropped` and starts a pass for the job's data,
    /// which `start_cleanup` held back while the copy ran (phase 3 design, part 6.8; P3-T10).
    fn copy_ended(&mut self, id: &str, retry: bool, end: CopyEnd) {
        self.copies.remove(id);
        let landed = end == CopyEnd::Landed;
        let dropped = self.jobs.get(id).is_some_and(|job| job.record.tuning_copy == Some(TuningCopy::Dropped));
        if dropped {
            self.store.job_log(id, "tuning copy: ended after the discard, so the record keeps dropped");
            self.cleanup_for_discard();
        }
        if let Some(job) = self.jobs.get(id).filter(|_| !dropped) {
            let mut record = job.record.clone();
            let changed = match end {
                CopyEnd::Landed => {
                    self.store.job_log(id, COPIED);
                    record.tuning_copy = Some(TuningCopy::Done);
                    true
                }
                CopyEnd::Nothing => {
                    self.store.job_log(id, "tuning copy: no staged tuning folder, so nothing is owed (C2)");
                    record.tuning_copy = None;
                    true
                }
                CopyEnd::Waiting(why) => {
                    self.store.job_log(id, &pending_line(retry, &why));
                    let held = record.notes.iter().any(|noted| noted.note == Note::TuningEvidencePending);
                    add_note(&mut record.notes, Note::TuningEvidencePending);
                    !held
                }
                CopyEnd::Failed(why) => {
                    self.store.job_log(id, &pending_line(retry, &why));
                    false
                }
                CopyEnd::Stopped => false,
            };
            if changed {
                record.updated_unix = self.parts.host.now_unix();
                match self.store.write_record(&record) {
                    Ok(()) => {
                        lock(&self.shown).insert(id.to_string(), record.clone());
                        if let Some(job) = self.jobs.get_mut(id) {
                            job.record = record;
                        }
                        self.publish(id);
                        // Design part 7.5: a landed copy refreshes the recordings, and so does any record written
                        // for a job already in a stop state, whose refresh at the stop mirrored the older state.json.
                        if landed || self.jobs.get(id).is_some_and(|job| stop_state(&job.record.state)) {
                            self.request_refresh(id);
                        }
                    }
                    Err(error) => {
                        self.store.log(&format!("{id}: state.json could not be written after the tuning copy: {error}"))
                    }
                }
            }
        }
        if let Some(done) = &self.copy_done {
            let _ = done.send(id.to_string());
        }
    }

    /// The eject of an already-ripped disc returned. One that the drive did not let go is told of like one that was
    /// just ripped: `already_ripped` has said that the disc comes out (SP-E106).
    fn on_ejected(&mut self, drive: &str, stuck: Option<&str>) {
        self.ejects = self.ejects.saturating_sub(1);
        self.drive(drive).ejecting = false;
        if let Some(id) = stuck {
            self.notify_of_disc(id, &NotifyEvent::EjectFailed, drive);
        }
    }

    /// After the restart sequence and after each message: finished threads dropped, KeepAwake held or released, and
    /// the busy flag set (Ruling R24.c1), a running cleanup pass (design part 5.9), a running copy and a running refresh
    /// (design part 7.5) counting.
    fn after_message(&mut self) {
        self.threads.retain(|thread| !thread.is_finished());
        self.reviews.retain(|thread| !thread.is_finished());
        self.keep_awake();
        let busy = !self.workers.is_empty()
            || !self.rounds_running.is_empty()
            || self.checking
            || self.cleanup_running
            || !self.copies.is_empty()
            || !self.refreshing.is_empty();
        self.parts.busy.store(busy, Ordering::SeqCst);
    }

    /// Stops a running command (`stop_command`, Ruling T3-22-d), cancels every running step and the running check,
    /// drops their results and waits for every step, recording, eject and check the owner started (design part 3.5),
    /// and for a start of the desktop app, writing the engine.log lines that come while a step or an eject still runs,
    /// then releases KeepAwake and closes every client. An overview that is still owed goes out first, and `stopping`
    /// last, unless `close_and_stop` sent both. A client that connects while all this lasts is told `stopping` too
    /// (`turn_away`), and a part that fails gets its line (`failed_while_stopping`), but not after the last look at
    /// `inbox`. `reason` is what the clients are told when no `shutdown` gave one. A stop that still waits for the
    /// running steps is carried out by it: its askers get their `ok`, and the first one's reason is told.
    fn shut_down(&mut self, inbox: &Receiver<Msg>, reason: StopReason) {
        let askers = self.leaving.take().map(|leaving| leaving.askers).unwrap_or_default();
        // The reason the clients were told stays, and a stop while another shutdown waits keeps that shutdown's.
        let waiting = self.quiet.as_ref().map(|quiet| quiet.reason).or(askers.first().map(|asker| asker.reason));
        let reason = self.said_stopping.or(waiting).unwrap_or(reason);
        self.push_overview();
        // Before the next line, which closes the client of a running command, and that can be one of them.
        self.answer(&askers);
        self.stop_command(&[], reason);
        self.drive_stop.store(true, Ordering::SeqCst);
        for worker in &self.workers {
            worker.cancel.cancel();
        }
        if let Some(cancel) = &self.check_cancel {
            cancel.cancel();
        }
        while !self.workers.is_empty() || self.ejects > 0 {
            match inbox.recv() {
                Ok(Msg::StepDone { job, generation, result }) => {
                    self.log_panic(&job, &result);
                    self.finish_worker(&job, generation);
                    drop(self.parts.outbox.take(&job));
                }
                Ok(Msg::Ejected { .. }) => self.ejects = self.ejects.saturating_sub(1),
                Ok(Msg::Log(line)) => self.store.log(&line),
                Ok(Msg::PartFailed(part)) => self.failed_while_stopping(part),
                // A stop grants no room: the asking step was cancelled.
                Ok(Msg::RoomAsk { reply, .. }) => {
                    let _ = reply.send(None);
                }
                Ok(Msg::Connect(stream)) => self.turn_away(stream, reason),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        for thread in self.threads.drain(..).chain(self.app_start.take()) {
            let _ = thread.join();
        }
        // A review worker only reads, so it is not waited for: a stalled share would hold the stop (phase 3 design,
        // part 6.2). Its late answer goes nowhere, as a lookup round's does.
        self.reviews.clear();
        if self.awake_held {
            self.parts.awake.release();
            self.awake_held = false;
        }
        self.say_stopping_and_close(reason);
        // The threads joined above can take long, and nobody read the inbox meanwhile.
        for message in inbox.try_iter() {
            match message {
                Msg::Connect(stream) => self.turn_away(stream, reason),
                Msg::PartFailed(part) => self.failed_while_stopping(part),
                _ => {}
            }
        }
        // No step runs any more, and a lookup round's late end goes nowhere: a stopped engine is not busy (R24.c1).
        self.parts.busy.store(false, Ordering::SeqCst);
    }

    /// Notes that `part` failed. The engine ends anyway.
    fn failed_while_stopping(&self, part: &str) {
        self.store.log(&format!("{part} failed while the engine stops"));
    }

    /// The owner's record of `drive`.
    fn drive(&mut self, drive: &str) -> &mut Drive {
        self.drives.entry(drive.to_string()).or_default()
    }

    /// Rewrites `drive`'s record in drives.json (design part 7.4, L1a), unless drives.json was refused.
    fn record_drive(&mut self, drive: &str, fingerprint: Option<String>, handled: bool) {
        self.drive_records.drives.insert(drive.to_string(), DriveRecord { fingerprint, handled });
        self.write_drives();
    }

    /// Rewrites drives.json from the records, unless it was refused.
    fn write_drives(&self) {
        if self.drives_writable {
            if let Err(error) = self.store.write_drives(&self.drive_records) {
                self.store.log(&format!("drives.json could not be written: {error}"));
            }
        }
    }

    /// Tells of what an update changed about what is kept, once (the what-to-keep design, part 9.7): a notification of
    /// no job while `Keep::news` has something to say and drives.json does not yet hold this set of questions as told,
    /// which it is then made to. Where drives.json was refused that cannot be written, so the snapshot alone says it
    /// (`Overview::keep_news`). The engine mostly tells it as it starts, before the desktop app is there, so it is kept
    /// for that one. Def: what-to-keep plan 6, Task 8.
    fn tell_news(&mut self) {
        let told = self.drive_records.told_questions.is_some_and(|set| set >= SET);
        if told || !self.drives_writable {
            return;
        }
        let Some(news) = news_of(&self.store.settings().0) else {
            return;
        };
        let about = words::About { news: Some(news), ..words::About::default() };
        let notification = self.of_no_disc(NotifyEvent::NewQuestion, &about);
        if !self.apps_of_this_version.is_empty() {
            self.send(notification);
        } else {
            self.send_and_keep(notification);
        }
        self.drive_records.told_questions = Some(SET);
        self.write_drives();
    }

    /// Design part 5.4's arrival: a new arrival number, a stale queued arrival of the drive dropped, and the
    /// fingerprint walk on its own thread after `drive_settle_s`, waiting up to `drive_ready_timeout_s`.
    fn on_arrived(&mut self, drive: String, root: PathBuf) {
        self.rescans.retain(|(rescanned, _)| *rescanned != drive);
        let slot = self.drive(&drive);
        slot.number += 1;
        slot.told = false;
        slot.root = Some(root.clone());
        (slot.state, slot.label) = (DriveState::Reading, None);
        let number = slot.number;
        self.mark_overview();
        self.drop_queued(&drive);
        let (settings, _) = self.store.settings();
        let settle = Duration::from_secs(u64::from(settings.drive_settle_s));
        let ready = Duration::from_secs(u64::from(settings.drive_ready_timeout_s));
        spawn_arrival(drive, root, number, settle, ready, Arc::clone(&self.parts.host), self.sender.clone());
    }

    /// Takes the arrival of a disc that is not in `drive` any more out of the token's queue. Its job then waits for its
    /// disc again, which no transition says.
    fn drop_queued(&mut self, drive: &str) {
        if self.token.remove_drive(drive) {
            self.paces.due = true;
        }
    }

    /// Notes in its drive that the walk `outcome` has ended, with the label it read. The walk of a disc that is gone,
    /// or of one that another walk has begun for since, changes nothing. Def: the desktop app's engine part, task 2.
    fn note_walk(&mut self, outcome: &Result<Arrival, FailedArrival>) {
        let (drive, number, label) = match outcome {
            Ok(arrival) => (&arrival.drive, arrival.number, arrival.label.as_str()),
            Err(failed) => (&failed.drive, failed.number, ""),
        };
        if let Some(slot) = self.drives.get_mut(drive).filter(|slot| slot.number == number && slot.root.is_some()) {
            slot.state = DriveState::Disc;
            slot.label = Some(label.to_string()).filter(|label| !label.is_empty());
            self.mark_overview();
        }
    }

    /// Whether `arrival` is still the disc in its drive.
    fn is_current(&self, arrival: &Arrival) -> bool {
        self.drives.get(&arrival.drive).is_some_and(|drive| drive.number == arrival.number && drive.root.is_some())
    }

    /// A walked arrival (design part 5.4 steps 2 and 3). A failure is never dropped: it is logged and sends `failed`
    /// with no job, and the disc in the drive is listed as waiting no more, unless the walk was one of an earlier
    /// arrival, which says nothing of this disc. A stale success is dropped with a log line; a current one is recorded
    /// in drives.json and routed, except that the walk a `settings_set` started only notes a disc whose drive record
    /// holds its fingerprint with `handled` true (design part 9.4, L1a).
    fn on_arrival(&mut self, outcome: Result<Arrival, FailedArrival>) {
        self.note_walk(&outcome);
        match outcome {
            Err(FailedArrival { drive, number, failure }) => {
                self.store.log(&format!("{drive}: {}", failure.sentence));
                let slot = self.drive(&drive);
                if slot.number == number {
                    slot.waits = None;
                }
                let failed = NotifyEvent::Failed { class: FailureClass::Unknown };
                let (message, plain) = words::arrival(&drive, &failure);
                self.send(Notification {
                    event: failed,
                    job_id: None,
                    fingerprint: None,
                    title: None,
                    drive: Some(drive),
                    message,
                    time: self.parts.host.now_unix(),
                    plain: Some(plain),
                });
            }
            Ok(arrival) if !self.is_current(&arrival) => {
                self.store.log(&format!("{}: the disc was removed before its arrival was handled", arrival.drive));
            }
            Ok(arrival) => {
                let rescan = self.rescans.remove(&(arrival.drive.clone(), arrival.number));
                let handled = DriveRecord { fingerprint: arrival.meta.fingerprint.clone(), handled: true };
                if rescan && self.drive_records.drives.get(&arrival.drive) == Some(&handled) {
                    return;
                }
                self.record_drive(&arrival.drive, arrival.meta.fingerprint.clone(), false);
                self.route(arrival);
            }
        }
    }

    /// Design part 5.4 step 3 (`start_or_wait`), and what it leaves of the disc (the what-to-keep design, part 8): one
    /// for which no job starts is listed with its reason, and any other is listed no more. A disc that waits for the
    /// answers on what to keep sends one notification for each insertion, however often it is routed (KP3-R6).
    fn route(&mut self, arrival: Arrival) {
        let (drive, fingerprint) = (arrival.drive.clone(), arrival.meta.fingerprint.clone());
        let label = Some(arrival.label.clone()).filter(|label| !label.is_empty());
        self.drive(&drive).waits = None;
        if let Some(reason) = self.start_or_wait(arrival) {
            let slot = self.drive(&drive);
            let tell = reason == ANSWERS_OPEN.said && !slot.told;
            slot.told |= tell;
            slot.waits = Some(DiscWaiting { drive: drive.clone(), label, reason });
            if tell {
                let (message, plain) = words::answers_wait(&drive);
                self.send(Notification {
                    event: NotifyEvent::Waiting { reason: WaitReason::Answers },
                    job_id: None,
                    fingerprint,
                    title: None,
                    drive: Some(drive),
                    message,
                    time: self.parts.host.now_unix(),
                    plain: Some(plain),
                });
            }
        }
        // The disc can also come from the token's queue, long after its walk.
        self.mark_overview();
        // It can wait in that queue from now on, or not any more, and no transition says so.
        self.paces.due = true;
    }

    /// The settings gate, then `job_lookup` over the jobs of the fingerprint; a disc that would start a new job asks
    /// `new_disc_waits` first, and asks it again when it comes from the token's queue. Some is why no job starts, for
    /// `Drive.waits`. A settings.json that cannot be read is named before the unset `staging_root` of its stand-in
    /// defaults, as the snapshot names it (review round 1, V13). A job that waits gets no event for its disc, but its
    /// count of tries starts again with its return (PU5-R5).
    fn start_or_wait(&mut self, arrival: Arrival) -> Option<String> {
        let drive = arrival.drive.clone();
        let (settings, problems) = match self.store.settings_file() {
            Ok(read) => read,
            Err(unreadable) => return Some(self.no_job_starts(&drive, &unreadable)),
        };
        if settings.staging_root.is_none() {
            self.store.log(&format!("{drive}: no job starts: {}", STAGING_UNSET.logged));
            return Some(STAGING_UNSET.said.to_string());
        }
        if let Some(problem) = problems.first() {
            return Some(self.no_job_starts(&drive, problem));
        }
        let fingerprint = arrival.meta.fingerprint.clone().unwrap_or_default();
        match self.job_of_disc(&fingerprint) {
            JobLookup::AlreadyRipped(id) => self.already_ripped(&id, &drive, fingerprint),
            JobLookup::Resume(id) if self.jobs.get(&id).is_some_and(|job| job.record.state.is_waiting()) => {
                // A waiting job is fed nothing: the reducer takes MediaArrived in no waiting state. Its disc is noted,
                // and the drive becomes its record's drive, which its return lists, rips and ejects (review round 1,
                // V2). The count of tries starts again in the write of its return (PU5-R5). `job_lookup` resumes only a
                // wait that returns to the disc phase, so no job waiting in its file phase comes here.
                if let Some(job) = self.jobs.get_mut(&id) {
                    job.note_disc(&drive);
                    job.edits.push(Box::new(start_count_again));
                }
                self.record_drive(&drive, Some(fingerprint), true);
            }
            JobLookup::Resume(id) if self.present_drive(&id).is_some() => {
                // R22.7: only a job that waits for its disc gets MediaArrived (design part 5.4 step 3), so a repeat
                // arrival, or a second copy of the disc, starts nothing beside the steps that run.
                let old = self.present_drive(&id).unwrap_or_default();
                self.store.log(&format!("{drive}: the disc of job {id} is already in {old}"));
                self.record_drive(&drive, Some(fingerprint), true);
            }
            JobLookup::Resume(id) => {
                if !self.token.take(&id) {
                    self.token.wait(Waiting::Arrival(arrival));
                    return None;
                }
                if let Some(job) = self.jobs.get_mut(&id) {
                    job.note_disc(&drive);
                }
                self.record_drive(&drive, Some(fingerprint), true);
                self.feed(&id, Event::MediaArrived, None);
            }
            JobLookup::NewJob => {
                if let Some(why) = new_disc_waits(&settings) {
                    self.store.log(&format!("{drive}: no job starts: {}", why.logged));
                    return Some(why.said.to_string());
                }
                let id = job_id(&fingerprint, &self.known_ids().iter().map(String::as_str).collect::<Vec<_>>());
                if self.token.take(&id) {
                    self.create_job(id, arrival, settings);
                } else {
                    self.token.wait(Waiting::Arrival(arrival));
                }
            }
        }
        None
    }

    /// `job_lookup` over the jobs of the disc with `fingerprint`.
    fn job_of_disc(&self, fingerprint: &str) -> JobLookup {
        let earlier: Vec<(String, State, bool)> = self
            .jobs
            .values()
            .filter(|job| job.record.fingerprint == fingerprint)
            .map(|job| (job.record.id.clone(), job.record.state.clone(), job.record.rip_again))
            .collect();
        job_lookup(&earlier)
    }

    /// The engine.log line `<drive>: no job starts: the settings have a problem: <key>: <problem>` (design part 9.4),
    /// and the reason the disc is listed with.
    fn no_job_starts(&self, drive: &str, problem: &SettingsProblem) -> String {
        let (key, text) = (&problem.key, &problem.problem);
        self.store.log(&format!("{drive}: no job starts: the settings have a problem: {key}: {text}"));
        format!("a setting has a problem: {key}: {text}")
    }

    /// The discs that wait without a job, by drive.
    fn discs_waiting(&self) -> Vec<DiscWaiting> {
        self.drives.values().filter_map(|slot| slot.waits.clone()).collect()
    }

    /// The drive holding the disc of `id` when it is a disc-phase job with its disc in a drive: such a job is not
    /// waiting for its disc (R22.7). A job that failed with MediaReadError is routed its disc whatever this says.
    fn present_drive(&self, id: &str) -> Option<String> {
        self.jobs.get(id).filter(|job| job.record.state.is_disc_phase()).and_then(|job| job.disc.clone())
    }

    /// Every job ID in use: the owner's jobs and every job folder, since a folder the store refused keeps its ID
    /// (design part 7.4: it is never overwritten).
    fn known_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.jobs.keys().cloned().collect();
        let folders = self.store.job_dir("-").parent().map(Path::to_path_buf);
        if let Some(Ok(entries)) = folders.map(fs::read_dir) {
            let names = entries.filter_map(|entry| entry.ok()).map(|entry| entry.file_name());
            ids.extend(names.map(|name| name.to_string_lossy().into_owned()));
        }
        ids
    }

    /// `already_ripped` with the job's fields, and the eject on its own thread, outside the reducer (design part 5.4
    /// step 3). An eject error is logged, and `on_ejected` tells of it.
    fn already_ripped(&mut self, id: &str, drive: &str, fingerprint: String) {
        self.notify_of_disc(id, &NotifyEvent::AlreadyRipped, drive);
        self.drive(drive).ejecting = true;
        self.ejects += 1;
        let (ejector, store, sender) = (Arc::clone(&self.parts.ejector), Arc::clone(&self.store), self.sender.clone());
        let (drive_id, job) = (drive.to_string(), id.to_string());
        self.threads.push(thread::spawn(move || {
            let failed = match panic::catch_unwind(AssertUnwindSafe(|| ejector.eject(&drive_id))) {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(format!("the eject of an already ripped disc failed: {error}")),
                Err(payload) => {
                    Some(format!("the eject of the disc of job {job} panicked: {}", panic_text(&*payload)))
                }
            };
            if let Some(failed) = &failed {
                store.log(&format!("{drive_id}: {failed}"));
            }
            let _ = sender.send(Msg::Ejected { drive: drive_id, stuck: failed.map(|_| job) });
        }));
        self.record_drive(drive, Some(fingerprint), true);
    }

    /// A new job (design part 5.4 step 3, S29): its folder with the settings it keeps, its record and its first
    /// transition, `{ event: None, old: None, new: Detected, actions: [Fingerprint] }`, whose Fingerprint is the
    /// recording of `spawn_recording`.
    fn create_job(&mut self, id: String, arrival: Arrival, settings: Settings) {
        let drive = arrival.drive.clone();
        let job_dir = match self.store.create_job(&id, &settings) {
            Ok(dir) => dir,
            Err(error) => {
                self.store.log(&format!("{drive}: the job {id} could not be created: {error}"));
                self.give_back(&id);
                return;
            }
        };
        let record = new_record(&id, &arrival.meta, &drive, self.parts.host.now_unix());
        let disc = Some(drive.clone());
        let job = Job { record, settings, generation: 0, disc, lookups: Arc::default(), edits: Vec::new() };
        self.jobs.insert(id.clone(), job);
        self.record_drive(&drive, arrival.meta.fingerprint.clone(), true);
        let (state, actions) = new_job();
        self.commit(&id, None, state, actions, None, Some((arrival, job_dir)));
    }

    /// Feeds `event` to `id`'s reducer and says what came of it (`Fed`): a refused event writes the job.log line
    /// `rejected <event> in <state>` and changes nothing. A persisted transition tends the job's timed checks
    /// (`waited`).
    fn feed(&mut self, id: &str, event: Event, message: Option<String>) -> Fed {
        let Some(job) = self.jobs.get(id) else {
            return Fed::Rejected;
        };
        let old = job.record.state.clone();
        match reduce(&old, &event) {
            Ok((new, actions)) => {
                if self.commit(id, Some(event), new.clone(), actions, message, None) {
                    self.waited(id, &old, &new);
                    Fed::Persisted
                } else {
                    Fed::NotPersisted
                }
            }
            Err(rejected) => {
                let line = format!("rejected {} in {}", event_tag(&event), rejected.state.as_str());
                self.store.job_log(id, &line);
                Fed::Rejected
            }
        }
    }

    /// One transition (design part 7.3, R22.3, R24.2): `persist_transition`, then the actions, the `job_update`
    /// push (S84), the token and the file-phase slot. During a forced shutdown only the transition's notifications
    /// are performed and nothing new starts (PF-29). True when the transition was persisted, the case of the stop hook
    /// included, which persists it and then stops the engine (review round 1, V1: `grant_next` undoes a grant, and
    /// `step_done` answers a cancel, by it).
    fn commit(
        &mut self,
        id: &str,
        event: Option<Event>,
        new: State,
        actions: Vec<Action>,
        message: Option<String>,
        recording: Option<(Arrival, PathBuf)>,
    ) -> bool {
        let stopping = self.stopping;
        let Some(transition) = self.persist_transition(id, event, new, actions, message) else {
            return self.stopping && !stopping;
        };
        if self.quiet.is_some() {
            self.notify_only(id, &transition.actions);
            self.publish(id);
            return true;
        }
        // Design part 7.5, call 10: the first copy attempt starts before any step the transition hands.
        if matches!(transition.event, Some(Event::DecisionDone { .. })) {
            self.start_copy(id, false);
        }
        self.perform(id, &transition.actions, recording);
        self.publish(id);
        // Design part 7.5: every persisted transition into a stop state refreshes the job's recordings.
        if stop_state(&transition.new) {
            self.request_refresh(id);
        }
        if self.stopping {
            return true;
        }
        let next = self.token.after(id, &transition.new, &transition.actions);
        self.route_queue(next);
        if self.stopping {
            return true;
        }
        self.file_slot(id, &transition);
        // T36-R24: a transition into Ejected after the copy is followed by the hold, fed once it is persisted.
        let copied = State::Ejected { after_copy: true };
        if transition.new == copied && transition.old.as_ref() != Some(&copied) {
            self.hold_after_copy(id);
        }
        self.extras_without_disc(id, &transition.actions);
        if transition.new == State::Filed && transition.old.as_ref() != Some(&State::Filed) {
            self.free_the_waiting_for_a_folder(id);
        }
        true
    }

    /// LF-R13: once `filed` is filed, the other jobs of its film or show that wait only for the answer about the
    /// library folder are decided again when folders.json has that answer, whichever job wrote it. Each gets an
    /// approval through the slot's queue, with the answers of its own review.json and no approved reason, so whatever
    /// is left holds it again, a folder that is gone among it. Nobody reviewed the job, so review.json gets no line,
    /// and job.log says why it goes on. A job that waits for the slot already has its own answer, and so has one whose
    /// review.json names a folder or `new`: that answer counts before folders.json, whose entry can then not settle
    /// the job's question, so the job would be held and announced once more. It waits for its own next answer. This
    /// runs once for each filing, so a job that is held again waits for the next one. A folders.json or review.json
    /// that does not read is one engine.log line and frees nothing. Use: `commit`.
    fn free_the_waiting_for_a_folder(&mut self, filed: &str) {
        let Some(work) = self.jobs.get(filed).and_then(|job| planned_film(&job.record)) else { return };
        let waits = |id: &String, job: &Job| id != filed && planned_film(&job.record) == Some(work);
        let waiting: Vec<String> = self
            .jobs
            .iter()
            .filter(|(id, job)| waits(id, job) && waits_for_the_folder_alone(job))
            .map(|(id, _)| id.clone())
            .collect();
        if waiting.is_empty() {
            return;
        }
        let entry = match self.store.folders() {
            Ok(file) => file.folders.into_iter().find(|entry| entry.work() == work),
            Err(error) => return self.store.log(&format!("folders: {error}")),
        };
        let Some(entry) = entry else { return };
        for id in waiting {
            // An approval fed for the job before can have run others, up to a stop of the engine.
            let Some(job) = self.jobs.get(&id).filter(|job| !self.stopping && waits_for_the_folder_alone(job)) else {
                continue;
            };
            let answered = self.slot_events.contains_key(&id)
                || self.placed.contains(&id)
                || self.answering.contains_key(&id);
            // Decide goes by the job's own settings.
            if answered || !entry.counts(&job.settings) {
                continue;
            }
            let overrides = match review_store::saved(&self.store.job_dir(&id)) {
                Ok(overrides) => overrides,
                Err(error) => {
                    self.store.log(&format!("{id}: {error}"));
                    continue;
                }
            };
            if overrides.folder.is_some() {
                continue;
            }
            self.store.job_log(&id, FOLDER_KNOWN);
            self.wait_for_slot(&id, Event::ReviewApproved { overrides, approved_reasons: Vec::new() });
        }
    }

    /// The hold after the copy (T36-R24; spec 6.3 step 7): HoldForReview fed to `id` when it is Ejected after its copy,
    /// with `words::reasons_after_copy`. A hold whose transition cannot be persisted is kept and fed again
    /// (`kept_on_refusal`). Def: phase 3 pull request 6, Task 9. Use: `commit`, `restart`.
    fn hold_after_copy(&mut self, id: &str) {
        let Some(job) = self.jobs.get(id).filter(|job| job.record.state == State::Ejected { after_copy: true }) else {
            return;
        };
        let reasons = words::reasons_after_copy(&job.record);
        self.feed(id, Event::HoldForReview { reasons }, None);
    }

    /// The job goes on without its disc when only extras still need it (the what-to-keep design, part 9.5): no job
    /// waits for a disc because of an extra. It acts when `actions`, those of the transition just persisted, tell the
    /// job to wait for its disc, and the disc is out:
    /// - In Ripping, with extras as the only titles still open, those are left out, each with its line in job.log, and
    ///   TitleVerified { last: true } is fed, whose Eject finds no disc (`Step::eject`). What the step stopped by the
    ///   removal had posted is dropped first: its own report comes while the Eject runs, which would take it over
    ///   (`step_done`). So an extra is left out, and its file deleted, even when its check passed at that moment.
    /// - In RipVerified after a direct rip, with an extra left out, there is nothing more to read, so Ejected is fed.
    ///
    /// Def: what-to-keep plan 6, T5. Use: `commit`, `restart`.
    fn extras_without_disc(&mut self, id: &str, actions: &[Action]) {
        let waits = |job: &&mut Job| job.disc.is_none() && actions.contains(&Action::WaitForDisc);
        let Some(job) = self.jobs.get_mut(id).filter(waits) else {
            return;
        };
        let record = &job.record;
        match (&record.state, &record.plan) {
            (State::Ripping, Some(plan)) => {
                // `next_title` gives an extra only when every main title is done.
                if !next_title(record).is_some_and(|at| plan.is_extra(&record.titles[at].key)) {
                    return;
                }
                let open = open_extras(plan, &record.titles);
                let lines: Vec<String> = open.iter().map(|key| left_out_line(key, DISC_OUT)).collect();
                drop(self.parts.outbox.take(id));
                job.edits.push(Box::new(leave_out(open, DISC_OUT)));
                for line in lines {
                    self.store.job_log(id, &line);
                }
                self.feed(id, Event::TitleVerified { last: true }, None);
            }
            (State::RipVerified { after_copy: false }, _)
                if record.titles.iter().any(|title| title.left_out.is_some()) =>
            {
                self.feed(id, Event::Ejected, None);
            }
            _ => {}
        }
    }

    /// A transition persisted before any of its actions runs (design part 7.3, R22.3, R24.2): the edits the job's step
    /// posted with it applied in order (`Job::edits`), then, for MediaArrived and for a Retry of a job that failed on a
    /// read error, the count of tries started again while the record still holds its old state (`start_count_again`,
    /// PU5-R5), then the record actions (RefreshIdentity's refreshed plan among them, and DeleteJobData's pending
    /// dataset copy made `TuningCopy::Dropped`, phase 3 design, part 6.8), for ReFinalise each title's `in_library`
    /// taken from its `filed` when it has none (ruling T33-R4), `filed_unix` on entering Filed, `updated_unix`, the
    /// message, then `Store::persist`; then, when a successful eject ends in Failed, the job's disc noted as out, as
    /// the drive reports it only later (PU5-R12); then a gate's sessions written (T42-R8), the promises released or
    /// rebuilt and the stop hook. None when it could not be persisted, or when the stop hook stopped the engine. All of
    /// it is applied to a copy of the record, which becomes the job's record only once persisted, so a transition that
    /// could not be persisted takes its posted edits with it (RR1-16). A transition whose state.json was replaced but
    /// whose transitions line was lost counts as persisted, with the engine.log line `<id>: the transitions line of
    /// <event> into <state> was lost: <error>` (review round 1, V1, RR1-3). One that could not be persisted writes its
    /// engine.log line and gives the token back; a new job is then removed (S29), and an existing one goes to
    /// `unpersisted`. A persisted transition takes the job's kept event out of `refeed`, unless it leaves the state as
    /// it was and runs only ArmRipAgain or a RecordNote (review round 1 of pull request 3, V7): a `rip_again` on an
    /// Ejected job whose FilePhaseSlot or LookupPending is kept leaves that event to its timer. In the same way it
    /// takes out the step that a waiting stop holds back for the job (`Leaving::held`), since the job has moved on.
    fn persist_transition(
        &mut self,
        id: &str,
        event: Option<Event>,
        new: State,
        actions: Vec<Action>,
        message: Option<String>,
    ) -> Option<Transition> {
        let edits = std::mem::take(&mut self.jobs.get_mut(id)?.edits);
        let job = self.jobs.get(id)?;
        let now = self.parts.host.now_unix();
        let mut record = job.record.clone();
        let keeps_evidence = job.settings.keep_tuning_evidence;
        let old = event.as_ref().map(|_| record.state.clone());
        for edit in edits {
            edit(&mut record);
        }
        // PU5-R5: read before the new state is set, since the mark `unread` can come from the old one.
        let disc_tried_again = match event {
            Some(Event::MediaArrived) => true,
            Some(Event::Retry) => matches!(record.state, State::Failed { class: FailureClass::MediaReadError, .. }),
            _ => false,
        };
        if disc_tried_again {
            start_count_again(&mut record);
        }
        for action in &actions {
            match action {
                Action::RecordNote { note } => add_note(&mut record.notes, *note),
                Action::ArmRipAgain => record.rip_again = true,
                Action::RefreshIdentity => self.refresh_identity(id, &mut record),
                // Phase 3 design, part 6.8: a discard drops a pending dataset copy in the write of its transition.
                Action::DeleteJobData if record.tuning_copy == Some(TuningCopy::Pending) => {
                    record.tuning_copy = Some(TuningCopy::Dropped)
                }
                _ => {}
            }
        }
        // Call 10 (T5-R14): the unit's Decide owes a dataset copy when the job's own settings keep tuning evidence.
        if matches!(event, Some(Event::DecisionDone { .. }))
            && keeps_evidence
            && record.tuning_copy.is_none()
        {
            record.tuning_copy = Some(TuningCopy::Pending);
        }
        // Ruling T33-R4: a record written before `in_library` existed takes it from `filed` when it is filed again.
        if matches!(event, Some(Event::ReFinalise { .. })) {
            for title in record.titles.iter_mut().filter(|title| title.in_library.is_none()) {
                title.in_library = title.filed.clone();
            }
        }
        if new == State::Filed && record.state != State::Filed {
            record.filed_unix = Some(now);
        }
        // Ruling W23: `unpersisted` keeps the message with an event it feeds again.
        let given = message.clone();
        if new.is_waiting() || matches!(new, State::Failed { .. }) {
            // R22.8: an event that leaves the state as it was and brings no sentence keeps the state's message.
            if message.is_some() || record.state != new {
                record.message = message;
            }
        } else {
            record.message = None;
        }
        record.state = new.clone();
        record.updated_unix = now;
        let transition = Transition { time_unix: now, event, old, new, actions };
        match self.store.persist(&record, &transition) {
            Ok(Persisted::Whole) => {}
            Ok(Persisted::LogLineLost(error)) => {
                // RR1-3: state.json holds the new state, so its actions run (design part 7.3: a lost line, never a
                // state).
                let what = transition.event.as_ref().map_or_else(|| "the first transition".to_string(), event_tag);
                let into = transition.new.as_str();
                self.store.log(&format!("{id}: the transitions line of {what} into {into} was lost: {error}"));
            }
            Err(error) => {
                self.store.log(&format!(
                    "{id}: the transition into {} could not be persisted, so none of its actions ran: {error}",
                    transition.new.as_str()
                ));
                if transition.old.is_none() {
                    // A new job whose first line could not be written does not exist (S29): the arrival is unhandled.
                    self.jobs.remove(id);
                    lock(&self.shown).remove(id);
                    self.record_drive(&record.drive, Some(record.fingerprint.clone()), false);
                }
                self.give_back(id);
                if transition.old.is_some() {
                    self.unpersisted(id, &transition, given, &error);
                }
                return None;
            }
        }
        self.kept.remove(id);
        // V7 (review round 1 of pull request 3): a transition that leaves the state as it was and starts nothing,
        // RipAgain's ArmRipAgain or a RecordNote, leaves the kept event to its refeed timer; any other takes it out.
        let record_only = transition.old.as_ref() == Some(&transition.new)
            && transition
                .actions
                .iter()
                .all(|action| matches!(action, Action::ArmRipAgain | Action::RecordNote { .. }));
        if !record_only {
            self.refeed.remove(id);
            if let Some(leaving) = &mut self.leaving {
                leaving.held.remove(id);
            }
        }
        lock(&self.shown).insert(id.to_string(), record.clone());
        if let Some(job) = self.jobs.get_mut(id) {
            job.record = record;
            // PU5-R12: the disc is out before its drive reports it, so a `retry` in between is refused as one after it.
            if transition.event == Some(Event::Ejected) && matches!(transition.new, State::Failed { .. }) {
                job.disc = None;
            }
        }
        // T42-R8 (phase 4 design, part 7.3, Z4-1): a job that leaves the gate towards filing writes its sessions
        // here, after its transition is persisted and before the stop hook or any of its actions.
        if leaves_the_gate(&transition) {
            self.sessions_at_the_gate(id);
        }
        self.pace_after(id, &transition.new);
        self.release_promises(id, &transition);
        self.promise_on_return(id, &transition);
        if self.stop_after.as_ref().is_some_and(|stop| stop(&transition)) {
            self.stopping = true;
            self.drive_stop.store(true, Ordering::SeqCst);
            return None;
        }
        Some(transition)
    }

    /// A transition of the existing job `id` that could not be persisted, so none of its actions ran and the job holds
    /// its persisted state with no step (design parts 5.2, 7.3; review round 1, V1). Nothing is done during a forced
    /// shutdown or a stop (PF-29), nor while a step of the job's current generation runs, which a posted event handed
    /// out and which reports for itself (Task 22's escalated minor), or is held back by a waiting stop (`holds_step`).
    /// - A transition not into Failed: when the job's state has a failure row (`failure_event` with no tag), it is fed
    ///   with the message `the <event> transition into <state> could not be persisted: <error>` and persisted as usual,
    ///   so the job fails as Unknown, releases its promises, the token and its file-phase place, is notified, and can
    ///   be retried. The failure is written over the job's persisted record, since the lost transition's posted edits
    ///   went with it (RR1-16): a Retry resumes from what state.json held, so a title whose verification was lost is
    ///   ripped again. In a state with no failure row, the events `kept_on_refusal` names are kept in `refeed`:
    ///   Planned's and RipVerified's, an Ejected job's FilePhaseSlot, whose grant `grant_next` also undoes, and its
    ///   LookupPending, fed after a lookup round's end took the job out of the slot's queue (Ruling T3-20-b); each is
    ///   fed again at its refeed timer (`on_refeed`) after `REFEED_MINUTES` until it persists (Ruling W23), and a job
    ///   whose refeed timer is pending (`refeed_armed`) gets no second one (Ruling T3-20-a). A waiting, failed or held
    ///   job gets nothing, since it can be retried or approved again, except an AwaitingLookup job's LookupPending,
    ///   LookupAnswered or EngineRestart, whose loss would end its hourly timer chain, and an AwaitingMakeMkv job's
    ///   MakeMkvChanged, whose change MakeMKV's state has already recorded (review round 1 of pull request 3, R27):
    ///   those are kept as well. A job whose sentence was hidden while it waited for its turn is published (T35-R33).
    /// - A transition into Failed, the failure itself (also the guard against feeding again), follows RR1-1: no state
    ///   is changed in memory and nothing is notified or published; the job keeps its persisted state, its promises are
    ///   released, it leaves its file-phase place, which is granted again, and engine.log says `<id>: keeps its
    ///   persisted state <state> until a restart resumes it`.
    fn unpersisted(&mut self, id: &str, transition: &Transition, message: Option<String>, error: &io::Error) {
        if self.quiet.is_some() || self.stopping {
            return;
        }
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        let generation = job.generation;
        if self.workers.iter().any(|worker| worker.job == id && worker.generation == generation) || self.holds_step(id)
        {
            return;
        }
        let state = job.record.state.clone();
        if !matches!(transition.new, State::Failed { .. }) {
            if let Some(failure) = failure_event("", &state) {
                let what = transition.event.as_ref().map(event_tag).unwrap_or_default();
                let into = transition.new.as_str();
                let message = format!("the {what} transition into {into} could not be persisted: {error}");
                self.feed(id, failure, Some(message));
                return;
            }
            // Its turn has passed, so its sentence is there again (T35-R33).
            if asks_for_a_restart(&job.record) {
                self.publish(id);
            }
            let Some(event) = transition.event.clone() else {
                return;
            };
            if kept_on_refusal(&state, &event) {
                // Ruling W23: the timer before the line, so a test that sees the line finds the timer.
                let tag = event_tag(&event);
                self.refeed.insert(id.to_string(), (event, message));
                if self.refeed_armed.insert(id.to_string()) {
                    self.start_refeed(id);
                }
                let state = state.as_str();
                self.store.log(&format!("{id}: keeps its persisted state {state}; {tag} is fed again in 1 minute"));
            }
            return;
        }
        {
            let mut promises = lock(&self.parts.promises);
            promises.release(id, PromisedStep::Rip);
            promises.release(id, PromisedStep::Remux);
        }
        self.kept.insert(id.to_string());
        self.slots.leave(id);
        self.store.log(&format!("{id}: keeps its persisted state {} until a restart resumes it", state.as_str()));
        self.grant_next();
    }

    /// RefreshIdentity (design part 8.4, R24.2): the record's plan replaced by `refreshed_plan` over the job's book and
    /// settings. A plan that cannot be refreshed stays, with a job.log line.
    fn refresh_identity(&self, id: &str, record: &mut JobRecord) {
        let (Some(job), Some(plan)) = (self.jobs.get(id), record.plan.as_ref()) else {
            return;
        };
        match refreshed_plan(plan, record, &self.store.job_dir(id), &job.lookups, &job.settings) {
            Ok(refreshed) => record.plan = Some(refreshed),
            Err(error) => self.store.job_log(id, &format!("the identity was not refreshed: {error}")),
        }
    }

    /// The file-phase slot after a transition (design part 5.7): a job entering `Ejected { after_copy: false }` joins
    /// the queue with no lookup round run for this entry; a holder reaching Filed, NeedsReview, Failed or Discarded
    /// frees its place, unless it waits in the queue for a Retry or an approval, or holds a place for one that waits
    /// for the token (`placed`): a request that leaves it in NeedsReview or Failed, such as `rip_again`, does not stop
    /// that event, which still takes it into Extracting. Either way the slot is granted again.
    fn file_slot(&mut self, id: &str, transition: &Transition) {
        let ejected = State::Ejected { after_copy: false };
        if transition.new == ejected && transition.old.as_ref() != Some(&ejected) {
            self.rounds_done.remove(id);
            self.slots.join(id);
            self.grant_next();
        } else if !self.slot_events.contains_key(id)
            && !self.placed.contains(id)
            && self.slots.after(id, &transition.new)
        {
            self.grant_next();
        }
    }

    /// Grants the file-phase slot while a place is free (design part 5.7, R24.1): a head that waits with a Retry or an
    /// approval is granted its place and fed it (Task 26); a head whose persisted plan is lookup-pending gets one
    /// lookup round first (design part 8.3), and nothing is granted while that round runs; any other head is granted
    /// its place and fed FilePhaseSlot. A head whose waiting event leads to Extracting is granted its place and handed
    /// to `deliver`, which waits for the disc phase's token while the job keeps its place (`placed`, T36-R16). A head
    /// that is no longer an Ejected job, or whose waiting event its state no
    /// longer takes, leaves the queue. A head that waits with ReFinalise has its answers saved first (`save_refile`,
    /// ruling T33-E19); when they cannot be saved, nothing is fed, it leaves the queue, stays Filed and job.log says
    /// `refinalise: <error>; the job stays as it is filed`. Nothing is granted during a forced shutdown (PF-29), nor
    /// while a stop waits for the running steps (WR-R12); `askers_gone` grants again when that stop is taken back. A
    /// grant whose transition could not be persisted is undone (review round 1, V1): a Retry or approval leaves the
    /// queue, with the job.log line `<event> was not delivered: its transition could not be persisted`, so a later
    /// `retry` or approval queues it again; a FilePhaseSlot goes to the back of the queue and is tried again at the
    /// next grant. A head already tried in this pass ends it, so a refused grant is never tried in a loop.
    fn grant_next(&mut self) {
        if self.quiet.is_some() || self.leaving.is_some() {
            return;
        }
        let mut tried = BTreeSet::new();
        while let Some(head) = self.slots.next() {
            if !tried.insert(head.clone()) {
                return;
            }
            if let Some(event) = self.slot_events.remove(&head) {
                let refile = self.refile_saves.remove(&head);
                let state = self.jobs.get(&head).map(|job| job.record.state.clone());
                if state.as_ref().is_some_and(|state| reduce(state, &event).is_ok()) {
                    if let Some(Err(error)) = refile.map(|pending| self.save_refile(&head, pending)) {
                        self.refile_not_saved(&head, &error);
                        continue;
                    }
                    self.slots.grant(&head);
                    // T36-R16: an event into Extracting waits for the token too, with the place granted.
                    if state.as_ref().is_some_and(|state| into_token_state(state, &event)) {
                        self.placed.insert(head.clone());
                        self.deliver(&head, event);
                        if self.stopping {
                            return;
                        }
                        continue;
                    }
                    let tag = event_tag(&event);
                    let was_answer = is_answer(&event);
                    let delivered = self.feed(&head, event, None) == Fed::Persisted;
                    if self.stopping {
                        return;
                    }
                    if !delivered {
                        self.slots.leave(&head);
                        let line = format!("{tag} was not delivered: its transition could not be persisted");
                        self.store.job_log(&head, &line);
                        // The job is held or filed as before and no answer waits any more (RF-R5).
                        if was_answer {
                            self.publish(&head);
                        }
                    }
                } else {
                    self.slots.leave(&head);
                    let state = state.as_ref().map_or("no state", State::as_str);
                    self.store.job_log(&head, &format!("{} left the slot's queue: it is {state}", event_tag(&event)));
                }
                continue;
            }
            let Some(job) = self.jobs.get(&head).filter(|job| job.record.state == State::Ejected { after_copy: false })
            else {
                self.slots.leave(&head);
                continue;
            };
            let pending = job.record.plan.as_ref().is_some_and(|plan| plan.identity.lookup_pending);
            if pending && !self.rounds_done.contains(&head) {
                if !self.rounds_running.contains(&head) {
                    self.start_round(&head);
                }
                return;
            }
            self.slots.grant(&head);
            let granted = self.feed(&head, Event::FilePhaseSlot, None) == Fed::Persisted;
            if self.stopping {
                return;
            }
            if !granted {
                self.slots.leave(&head);
                self.slots.join(&head);
            }
        }
    }

    /// A lookup round for `id` on its own thread (design part 8.3), with the `tmdb_token` secret and the host's date;
    /// its end comes back as `Msg::RoundDone`.
    fn start_round(&mut self, id: &str) {
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        self.rounds_running.insert(id.to_string());
        let (sender, job_id) = (self.sender.clone(), id.to_string());
        spawn_round(
            self.store.job_dir(id),
            Arc::clone(&job.lookups),
            Arc::clone(&self.parts.http),
            self.parts.secrets.get("tmdb_token"),
            self.parts.host.local_date(),
            Arc::clone(&self.store),
            Box::new(move |pending| {
                let _ = sender.send(Msg::RoundDone { job: job_id, pending });
            }),
        );
    }

    /// The waiting message of `id`'s pending lookups, the book locked only to read it (design part 8.3, R24.6).
    fn lookup_message(&self, id: &str) -> Option<String> {
        self.jobs.get(id).map(|job| waiting_message(&lock(&job.lookups)))
    }

    /// A lookup round ended (design part 8.3). A round that could not run writes `the lookup round could not run:
    /// <error>` to job.log. In `Ejected`, a lookup still pending takes the job out of the slot's queue and feeds
    /// LookupPending with the waiting message, or with that sentence when the round could not run; otherwise the round
    /// is marked done. A round that could not run is judged by the book's own `pending()` (Ruling R24.c3). In
    /// AwaitingLookup, a lookup still pending feeds LookupPending, which restarts the timer, and none feeds
    /// LookupAnswered; a round that could not run feeds LookupPending with its sentence. A round a `retry` started
    /// feeds only LookupAnswered: its lookup still pending, or the round not run, feeds nothing (Ruling S81). The slot
    /// is granted again afterwards.
    fn on_round_done(&mut self, id: &str, pending: Result<(bool, bool), String>) {
        self.rounds_running.remove(id);
        let by_retry = self.retry_rounds.remove(id);
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        let state = job.record.state.clone();
        let (discdb, tmdb) = match &pending {
            Ok(found) => *found,
            Err(_) => lock(&job.lookups).pending(),
        };
        let waiting = discdb || tmdb;
        if let Err(error) = &pending {
            self.store.job_log(id, &format!("the lookup round could not run: {error}"));
        }
        match state {
            State::Ejected { after_copy: false } if waiting => {
                self.slots.leave(id);
                let message = match &pending {
                    Ok(_) => self.lookup_message(id),
                    Err(error) => Some(format!("the lookup round could not run: {error}")),
                };
                self.feed(id, Event::LookupPending, message);
            }
            State::Ejected { after_copy: false } => {
                self.rounds_done.insert(id.to_string());
            }
            State::AwaitingLookup { .. } => match pending {
                Ok(_) if waiting && by_retry => {}
                Ok(_) if waiting => {
                    let message = self.lookup_message(id);
                    self.feed(id, Event::LookupPending, message);
                }
                Ok(_) => {
                    self.feed(id, Event::LookupAnswered, None);
                }
                Err(_) if by_retry => {}
                Err(error) => {
                    let message = format!("the lookup round could not run: {error}");
                    self.feed(id, Event::LookupPending, Some(message));
                }
            },
            _ => {}
        }
        if !self.stopping {
            self.grant_next();
        }
    }

    /// Design part 5.8's promises released as steps finish: leaving Ripping releases the job's Rip promise, leaving
    /// Remuxing its Remux promise, and a new Failed or waiting state releases both of its promises. The releases are
    /// computed from the transition first (`released_steps`), and the promises are locked only when there is one, a
    /// lock no check holds across share input and output (engine.md:584).
    fn release_promises(&self, id: &str, transition: &Transition) {
        let released = released_steps(transition);
        if released.is_empty() {
            return;
        }
        let mut promises = lock(&self.parts.promises);
        for step in released {
            promises.release(id, step);
        }
    }

    /// A return from a wait, or a Retry, runs no space check, so the promises of the state it returns to are rebuilt
    /// as at a restart (design parts 5.8, 5.10, Rulings S75, R25.c2: `rebuild_promises`), after `release_promises`
    /// released what the job held when it started to wait or failed. `rebuild_promises` reads no share and no staged
    /// file, so a stalled share never holds the owner thread here; a Remuxing job's Remux step replaces the estimate it
    /// gives (engine.md:585, Ruling T3-17-a).
    fn promise_on_return(&self, id: &str, transition: &Transition) {
        let back = transition.old.as_ref().is_some_and(|old| old.is_waiting() || matches!(old, State::Failed { .. }));
        let (true, Some(job)) = (back, self.jobs.get(id)) else {
            return;
        };
        let mut promises = lock(&self.parts.promises);
        let (shares, job_dir) = (self.parts.shares.as_ref(), self.store.job_dir(id));
        rebuild_promises(&mut promises, shares, &job.record, &job.settings, &job_dir);
    }

    /// Releases the token `id` holds although it cannot go on (its folder or a transition could not be written, or its
    /// Retry was dropped because its disc is out, PU5-R12), so it never holds every later disc behind it, and routes
    /// what waited.
    fn give_back(&mut self, id: &str) {
        let next = self.token.after(id, &State::Discarded, &[]);
        self.route_queue(next);
    }

    /// Routes what the token's queue gives while the token is free (design part 5.4): an arrival is routed, a Retry or
    /// return delivered. Nothing is routed during a forced shutdown (PF-29).
    fn route_queue(&mut self, next: Option<Waiting>) {
        if self.quiet.is_some() {
            return;
        }
        let mut next = next;
        while let Some(waiting) = next {
            match waiting {
                Waiting::Arrival(arrival) if !self.is_current(&arrival) => {
                    self.store.log(&format!("{}: the disc was removed before its arrival was handled", arrival.drive));
                }
                Waiting::Arrival(arrival) => self.route(arrival),
                Waiting::Retry(id) => self.deliver(&id, Event::Retry),
                Waiting::Return(id, event) => self.deliver(&id, event),
            }
            if self.stopping {
                return;
            }
            next = self.token.next_free();
        }
    }

    /// Design part 5.2: Notify, StartTimer and WaitForDisc here (RecordNote, ArmRipAgain and RefreshIdentity were
    /// applied before the persist), and DeleteJobData (`delete_job_data`; phase 3 design, part 6.8); a new job's
    /// Fingerprint is its recording; every other action goes, in list order, to one worker.
    fn perform(&mut self, id: &str, actions: &[Action], recording: Option<(Arrival, PathBuf)>) {
        let mut recording = recording;
        let mut handed = Vec::new();
        for action in actions {
            match action {
                Action::Notify { event } => self.notify_job(id, event),
                Action::StartTimer { minutes } => self.start_timer(id, *minutes),
                Action::WaitForDisc => {
                    if let Some(job) = self.jobs.get_mut(id) {
                        job.disc = None;
                    }
                }
                Action::RecordNote { .. } | Action::ArmRipAgain | Action::RefreshIdentity => {}
                Action::DeleteJobData => self.delete_job_data(id),
                Action::Fingerprint => match recording.take() {
                    Some((arrival, job_dir)) => self.start_recording(id, arrival, job_dir),
                    None => handed.push(Action::Fingerprint),
                },
                other => handed.push(other.clone()),
            }
        }
        if !handed.is_empty() {
            self.hand(id, handed);
        }
    }

    /// A job's notification (design part 8.6, S42).
    fn notify_job(&self, id: &str, event: &NotifyEvent) {
        if let Some(job) = self.jobs.get(id) {
            self.notify_of_disc(id, event, &job.record.drive);
        }
    }

    /// The same about the disc of `id` in `drive`, which can be another one than the record's.
    fn notify_of_disc(&self, id: &str, event: &NotifyEvent, drive: &str) {
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        let (message, plain) = self.job_message(event, job, drive);
        self.send(Notification {
            event: event.clone(),
            job_id: Some(id.to_string()),
            fingerprint: Some(job.record.fingerprint.clone()),
            title: title_of(&job.record),
            drive: Some(drive.to_string()),
            message,
            time: self.parts.host.now_unix(),
            plain: Some(plain),
        });
    }

    /// A notification of no job and no drive, with the message and the parts that `about` gives. Def: the desktop
    /// app's status page, task 10. Use: `run`, `tell_news`, `on_version_answer`, `test_message`, `folders_looked_at`.
    fn of_no_disc(&self, event: NotifyEvent, about: &words::About<'_>) -> Notification {
        let (message, plain) = (words::message(&event, about), Some(words::plain(&event, about)));
        let time = self.parts.host.now_unix();
        Notification { event, job_id: None, fingerprint: None, title: None, drive: None, message, time, plain }
    }

    /// The words of a job's notification about the disc in `drive`, whole and in their parts, with what they need from
    /// the job folder: for a `folder_found` hold, from its folder.json, whether a library folder that was picked is
    /// gone, and from its local files: the disc's own name when the plan gives no sure title, and the line on the
    /// film's length for a `film_too_short` hold. And from the job: whether its disc is in no drive, and, at the
    /// disposition gate, whether its settings have no library folder for its kind and the engine's have one by now.
    fn job_message(&self, event: &NotifyEvent, job: &Job, drive: &str) -> (String, Plain) {
        let record = &job.record;
        let job_dir = self.store.job_dir(&record.id);
        let unsure = words::sure_title(record).is_none();
        let name = unsure.then(|| chain_inputs(&job_dir).ok()?.name).flatten();
        let folder_gone = matches!(event, NotifyEvent::NeedsReview { reasons }
            if reasons.contains(&ReviewReason::FolderFound))
            && picked_folder_gone(&job_dir);
        let too_short = matches!(event, NotifyEvent::NeedsReview { reasons }
            if reasons.contains(&ReviewReason::FilmTooShort));
        let short_film = too_short.then(|| short_film_line(record, &job.settings, &job_dir)).flatten();
        let at_the_gate = record.state == (State::NeedsReview { held: Held::DispositionGate });
        let no_folder = files_as(record, None)
            .filter(|kind| at_the_gate && job.settings.library_root(*kind).is_none())
            .map(|kind| words::NoFolder { kind, set_now: self.store.settings().0.library_root(kind).is_some() });
        let about = words::About {
            record: Some(record),
            disc_name: name.as_ref().map(|name| name.raw.as_str()),
            drive: Some(drive),
            short_film: short_film.as_deref(),
            folder_gone,
            disc_out: job.disc.is_none(),
            no_folder,
            folders: &[],
            news: None,
            own_version: None,
        };
        (words::message(event, &about), words::plain(event, &about))
    }

    /// Tells every client of a notification, whatever the settings say, since only the desktop app shows Windows'
    /// messages and it decides for itself; then hands it to the notifier thread. Def: T22; the desktop app's engine
    /// part, task 3.
    fn send(&self, notification: Notification) {
        self.parts.clients.broadcast(&push_line(&Push::Notice(notification.clone()), None));
        let _ = self.notifications.send(notification);
    }

    /// Hands a notification to the notifier thread at once and keeps it for the desktop app (`send_kept`), and sends it
    /// to no client now (WR-R10, WR-R11). An app that is already connected therefore does not get it. Def: the
    /// installer's watcher, task 3. Use: the same; the notice about new versions, task 3; `tell_news`.
    fn send_and_keep(&mut self, notification: Notification) {
        let _ = self.notifications.send(notification.clone());
        self.for_app.push(notification);
    }

    /// Sends `client`, when it is an app of the engine's own version (SP-E96), the kept messages, each once. One about
    /// a new version goes only while the overview names that version: the release may be taken back or the notice
    /// switched off by now (VN-E2). One about what is new in what to keep goes only while the overview has the same
    /// news. Def: the installer's watcher, task 3. Use: `on_request`, after the `ok` of a `hello`.
    fn send_kept(&mut self, client: u64) {
        if !self.apps_of_this_version.contains(&client) {
            return;
        }
        let settings = self.store.settings().0;
        let (out, news) = (self.version_out(&settings), news_of(&settings).map(KeepNews::text));
        for notification in std::mem::take(&mut self.for_app) {
            let still_true = match &notification.event {
                NotifyEvent::NewVersion { version } => out.as_ref() == Some(version),
                NotifyEvent::NewQuestion => news.as_ref() == Some(&notification.message),
                _ => true,
            };
            if still_true {
                self.parts.clients.send(client, push_line(&Push::Notice(notification), None));
            }
        }
    }

    /// The version that is out and newer than this engine, for a user who wants to hear of it. Def: the notice about
    /// new versions, task 3. Use: `overview`; `send_kept`.
    fn version_out(&self, settings: &Settings) -> Option<String> {
        let own = self.parts.own_version.as_ref().filter(|_| settings.version_check)?;
        self.version_check.out(own).map(str::to_string)
    }

    /// Starts the timer of the next look for a new version; none in an engine whose own version is no release's. Def:
    /// the notice about new versions, task 3. Use: the same.
    fn start_version_look(&self, minutes: u32) {
        if self.parts.own_version.is_none() {
            return;
        }
        let sender = self.sender.clone();
        self.parts.timers.start(
            minutes,
            Box::new(move || {
                let _ = sender.send(Msg::VersionLook);
            }),
        );
    }

    /// Whether the user wants to hear of new versions, and has finished the set-up, before which nothing is asked. A
    /// settings.json that does not read has no finished set-up (KP3-R16), so what it says of the switch is not
    /// overruled (VN-R6).
    fn wants_versions(&self) -> bool {
        let (settings, _) = self.store.settings();
        settings.version_check && settings.setup_done == Some(true)
    }

    /// `Msg::VersionLook`: asks GitHub for the newest release when the last time is a day ago. The time is written
    /// before, whatever will come of it, so that nothing makes this engine or the next one ask more often; when it
    /// can't be written, nothing is asked (VN-R2, VN-R3). The question has a thread of its own, which nobody waits
    /// for: an answer that comes after the engine's end goes nowhere. Def: the notice about new versions, task 3.
    fn look_for_version(&mut self) {
        self.start_version_look(VERSION_LOOK_MINUTES);
        let now = self.parts.host.now_unix();
        if !self.version_check.due(now) || !self.wants_versions() {
            return;
        }
        self.version_check.asked_unix = now;
        if let Err(error) = self.store.write_version_check(&self.version_check) {
            let line = format!("version-check.json could not be written, so GitHub is not asked: {error}");
            return self.store.log(&line);
        }
        let (http, sender) = (Arc::clone(&self.parts.http), self.sender.clone());
        thread::spawn(move || {
            let answer = latest_release(http.as_ref()).map_err(|reason| reason_text(&reason));
            let _ = sender.send(Msg::VersionAnswer(answer));
        });
    }

    /// `Msg::VersionAnswer`: notes the version, and tells of one that is newer than this engine and was not told
    /// before. A desktop app of the engine's own version gets the message now when it is connected, else once it says
    /// hello, and then only the one about the newest version (VN-R13). An answer that comes after the user switched the
    /// notice off is dropped. Def: the notice about new versions, task 3.
    fn on_version_answer(&mut self, answer: Result<String, String>) {
        let Some(own) = self.parts.own_version.as_ref().filter(|_| self.wants_versions()) else {
            return;
        };
        let version = match answer {
            Ok(version) => version,
            Err(reason) => return self.store.log(&format!("GitHub gave no version number: {reason}")),
        };
        let tell = self.version_check.answered(&version, own);
        let about = words::About { own_version: Some(own.text()), ..words::About::default() };
        let notification = self.of_no_disc(NotifyEvent::NewVersion { version }, &about);
        if let Err(error) = self.store.write_version_check(&self.version_check) {
            self.store.log(&format!("version-check.json could not be written: {error}"));
        }
        self.mark_overview();
        if !tell {
            return;
        }
        if !self.apps_of_this_version.is_empty() {
            return self.send(notification);
        }
        self.for_app.retain(|kept| !matches!(kept.event, NotifyEvent::NewVersion { .. }));
        self.send_and_keep(notification);
    }

    /// StartTimer (design part 5.2): the timer sends `Msg::Timer` for the job. A refeed timer is `start_refeed`'s.
    fn start_timer(&self, id: &str, minutes: u32) {
        let (sender, job) = (self.sender.clone(), id.to_string());
        self.parts.timers.start(
            minutes,
            Box::new(move || {
                let _ = sender.send(Msg::Timer { job });
            }),
        );
    }

    /// A refeed timer (Rulings W23, T3-20-a): after `REFEED_MINUTES` it sends `Msg::Refeed` for the job, never
    /// `Msg::Timer`, so a refeed timer and a StartTimer timer are never taken for each other.
    fn start_refeed(&self, id: &str) {
        let (sender, job) = (self.sender.clone(), id.to_string());
        self.parts.timers.start(
            REFEED_MINUTES,
            Box::new(move || {
                let _ = sender.send(Msg::Refeed { job });
            }),
        );
    }

    /// A new job's recording (design part 5.4 step 3), counted as the job's running step. The recording thread gets the
    /// job's settings, the worker's cancel token, the store and the outbox, so it keeps the menu files as the
    /// Fingerprint step does (plan: agent mode step 3, KF-10, KF-14). It is never held back as `hand` holds a step
    /// back: while a stop waits, no new job is made, since none gets the disc phase's token (`DiscToken::pause`).
    fn start_recording(&mut self, id: &str, arrival: Arrival, job_dir: PathBuf) {
        let generation = self.jobs.get(id).map_or(0, |job| job.generation);
        let cancel = CancelToken::default();
        self.workers.push(Worker {
            job: id.to_string(),
            generation,
            tags: vec![action_tag(&Action::Fingerprint)],
            eject_drive: None,
            cancel: cancel.clone(),
            cancelled: None,
        });
        let now = self.parts.host.now_unix();
        // KF-10, KF-14: the job's own settings and the worker's token go to the recording thread by value.
        let settings = self.jobs.get(id).map(|job| job.settings.clone()).unwrap_or_default();
        let store = Arc::clone(&self.store);
        let menu = MenuKeeping { settings, cancel, store, outbox: self.parts.outbox.clone() };
        spawn_recording(id.to_string(), generation, arrival, job_dir, now, menu, self.sender.clone());
    }

    /// One worker runs `actions` one after another and returns the first result whose event is Some, which ends the
    /// list, else the last result (design part 5.2; PF-6: an ExtractSubtitleEvidence that feeds an event, step 10's
    /// failure or ToolMissing, ends its unit before Decide runs, T5-14). Each action's progress goes to the owner with
    /// its tag (S7). Handing Eject marks the job's drive as ejecting. First every pending dataset copy is retried
    /// (`start_copies`, design part 7.5: "before another step"). While a stop waits for the running steps, nothing of
    /// this is done: the actions are kept for the job (`Leaving::held`), unless they belong to the step before them
    /// (`ends_a_step`, WR-R12).
    fn hand(&mut self, id: &str, actions: Vec<Action>) {
        if let (Some(leaving), Some(job)) = (&mut self.leaving, self.jobs.get(id)) {
            if !ends_a_step(&actions) {
                leaving.held.insert(id.to_string(), HeldStep { generation: job.generation, actions });
                return;
            }
        }
        // Design part 7.5: a pending dataset copy is retried before another step, any job's step.
        self.start_copies();
        let (Some(job), Some(context)) = (self.jobs.get(id), self.context(id)) else {
            return;
        };
        let generation = job.generation;
        let eject_drive = actions.contains(&Action::Eject).then(|| job.record.drive.clone());
        if let Some(drive) = &eject_drive {
            self.drive(drive).ejecting = true;
        }
        let cancel = CancelToken::default();
        self.workers.push(Worker {
            job: id.to_string(),
            generation,
            tags: actions.iter().map(action_tag).collect(),
            eject_drive,
            cancel: cancel.clone(),
            cancelled: None,
        });
        let (steps, sender, job) = (Arc::clone(&self.parts.steps), self.sender.clone(), id.to_string());
        self.threads.push(thread::spawn(move || {
            let run = panic::catch_unwind(AssertUnwindSafe(|| {
                let mut kept: Option<StepResult> = None;
                for action in &actions {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let (progress_to, progress_job, step) = (sender.clone(), job.clone(), action_tag(action));
                    let progress = move |title: Option<&str>, fraction: f64| {
                        let (job, step, title) = (progress_job.clone(), step.clone(), title.map(str::to_string));
                        let _ = progress_to.send(Msg::Progress { job, generation, step, title, fraction });
                    };
                    let result = steps.run(&context, action, cancel.clone(), &progress);
                    let ended = result.event.is_some();
                    kept = Some(result);
                    if ended {
                        break;
                    }
                }
                kept.unwrap_or(StepResult { event: None, message: None })
            }));
            // R22.11: a panic is reported as a result with no event, so the owner never waits for it.
            let result = run.unwrap_or_else(|payload| StepResult {
                event: None,
                message: Some(format!("{PANICKED}{}", panic_text(&*payload))),
            });
            let _ = sender.send(Msg::StepDone { job, generation, result });
        }));
    }

    /// What a step or worker of `id` sees of its job (`JobContext`): a copy of its record, its folder, its own settings,
    /// its drive's root while its disc is in, and its lookup book; None for a job the owner does not hold. Def: T22
    /// (`hand`), P3-T9. Use: P3-T9, P3-T13, P3-T14, P3-T16.
    fn context(&self, id: &str) -> Option<JobContext> {
        let job = self.jobs.get(id)?;
        let drive_root =
            job.disc.as_ref().and_then(|drive| self.drives.get(drive)).and_then(|drive| drive.root.clone());
        Some(JobContext {
            record: job.record.clone(),
            job_dir: self.store.job_dir(id),
            settings: job.settings.clone(),
            drive_root,
            lookups: Arc::clone(&job.lookups),
            generation: job.generation,
        })
    }

    /// `review` (phase 3 design, parts 6.2, 11; phase 4 design, part 8.2): `no_job` for a job the owner does not hold;
    /// otherwise the job's document is built by `spawn_review` on a thread of its own, since its reads touch shares the
    /// owner thread never reads and it may ask TMDb, kept in `reviews`, which a stop does not wait for. The worker is
    /// given the identity and season the sheet is built for (`with`, Z4-31), the stored season sessions, show order and
    /// remembered folders read here from the engine's own data folder (one that cannot be read gives none), and the
    /// record the job's last sheet fetched (`sheet_records`), and the document's stamp (`stamp_of`, whose refusal
    /// refuses the request). Its answer, serialised there, comes back as
    /// `Msg::ReviewBuilt` and goes to `client` only (a client that has gone gets nothing). A job with nothing to
    /// review gets `review_doc::build`'s refusal. Def: P3-T9. Use: P3-T13, P3-T14, P3-T16. Changed: phase 4 pull
    /// request 3, Task 7.
    fn review(&mut self, client: u64, id: Option<u64>, job_id: &str, all: bool, with: ReviewWith) {
        let Some(mut context) = self.context(job_id) else {
            return self.reply(client, id, Err(no_job(job_id)));
        };
        if let Some(settings) = self.with_missing_folder(job_id, with.identity) {
            context.settings = settings;
        }
        if let Err(busy) = self.review_room() {
            return self.reply(client, id, Err(busy));
        }
        let stamp = match self.stamp_of(job_id) {
            Ok(stamp) => stamp,
            Err(refusal) => return self.reply(client, id, Err(refusal)),
        };
        let sender = self.sender.clone();
        let job = job_id.to_string();
        let answer = move |built: Built| {
            let as_json = |doc| serde_json::to_value(doc).map_err(|error| Refusal::from(error.to_string()));
            let answer = built.doc.and_then(as_json);
            let _ = sender.send(Msg::ReviewBuilt { client, id, job, answer, fetched: built.fetched });
        };
        let work = ReviewJob {
            context,
            with,
            all,
            sessions: self.store.sessions().sessions,
            session_order: self.store.session_order(),
            folders: self.store.folders().map(|file| file.folders).unwrap_or_default(),
            now: self.store.settings().0,
            held: self.sheet_records.get(job_id).cloned(),
            http: Arc::clone(&self.parts.http),
            token: self.parts.secrets.get("tmdb_token"),
            today: self.parts.host.local_date(),
            stamp,
        };
        let now = self.parts.host.now_unix();
        self.reviews.push(spawn_review(work, Arc::clone(&self.parts.shares), now, answer));
    }

    /// The stamp of the job's sheet as it would be now (`review_stamp::stamp`), of its record, its local job folder's
    /// `review.json` and whether an answer waits. The document and the check of an answer both have it from here
    /// (RF-R4). Refused for a job the owner does not hold (`no_job`), and when `review.json` is there and cannot be
    /// read: nobody can tell then whether the job was answered. Def: the review page's answers, task 2.
    fn stamp_of(&self, id: &str) -> Result<String, Refusal> {
        let job = self.jobs.get(id).ok_or_else(|| no_job(id))?;
        let review = review_store::bytes(&self.store.job_dir(id))?.unwrap_or_default();
        Ok(review_stamp::stamp(&job.record, &review, self.waits_with_answer(id)))
    }

    /// Refuses an answer that brings back another stamp than the job's own (RF-R3), before anything of it is looked at
    /// or saved. One without a stamp comes from an older program or from a command that shows no sheet, and goes on as
    /// before there was one. Def: the review page's answers, task 2. Use: `on_request`, `discard`, `take_approval`.
    fn check_stamp(&self, id: &str, given: Option<&str>) -> Result<(), Refusal> {
        // `refused` would give none here too. Asked first, so that review.json is not read for nothing, and one that
        // cannot be read refuses no answer that has no stamp.
        if given.is_none() {
            return Ok(());
        }
        review_stamp::refused(id, given, &self.stamp_of(id)?).map_or(Ok(()), Err)
    }

    /// Whether an answer to the held or filed job was taken and waits for its turn, in the slot's queue or, with its
    /// place in the slot, for the disc phase's token (`placed`): the job goes on by itself (RF-R5). A Retry waits in
    /// the same places, but its job has failed. Def: the review page's answers, task 2. Use: `stamp_of`,
    /// `with_sentence`, `wait_for_slot`.
    fn waits_with_answer(&self, id: &str) -> bool {
        let is_open = |job: &Job| matches!(job.record.state, State::NeedsReview { .. } | State::Filed);
        self.jobs.get(id).is_some_and(is_open)
            && (self.slot_events.get(id).is_some_and(is_answer) || self.placed.contains(id))
    }

    /// `Msg::ReviewBuilt`: the answer goes to `client`, and a record the worker fetched for the sheet replaces the
    /// job's earlier one in `sheet_records` while the job is still held or filed and no approval or re-filing of it
    /// waits for the slot or holds its place (`slot_events`, `placed`; T43-R14): a job whose approval or `refinalise`
    /// was taken while the worker ran keeps no entry. Nothing is written. Def: phase 4 pull request 3, Task 7.
    fn review_built(
        &mut self,
        client: u64,
        id: Option<u64>,
        job_id: &str,
        answer: Result<Value, Refusal>,
        fetched: Option<Fetched>,
    ) {
        let open = |job: &Job| matches!(job.record.state, State::NeedsReview { .. } | State::Filed);
        let taken = self.slot_events.contains_key(job_id) || self.placed.contains(job_id);
        let kept = !taken && self.jobs.get(job_id).is_some_and(open);
        if let Some(fetched) = fetched.filter(|_| kept) {
            self.sheet_records.insert(job_id.to_string(), fetched);
        }
        self.reply(client, id, answer);
    }

    /// The record in hand for `identity` of the job `job_id` (T43-R14): of its lookup book's record, the record its
    /// last sheet fetched and its folder's `tmdb-record.json`, the first that is `identity`'s; with no identity, the
    /// book's, else the folder's. Only the job folder, which is local, is read. Def: phase 4 pull request 3, Task 7.
    fn record_in_hand(&self, job_id: &str, identity: Option<TmdbIdentity>) -> Option<TmdbRecord> {
        let job = self.jobs.get(job_id)?;
        let booked = lock(&job.lookups).answers.record.clone();
        let folder = || job_record(&self.store.job_dir(job_id));
        let Some(identity) = identity else {
            return booked.or_else(folder);
        };
        let held = self.sheet_records.get(job_id).map(|fetched| fetched.record.clone());
        let mine = |record: &TmdbRecord| record.identity == identity;
        booked.filter(mine).or_else(|| held.filter(mine)).or_else(|| folder().filter(mine))
    }

    /// The settings of the job `job_id` with the library folder an approval of it takes (spec 4.5,
    /// `Settings::with_missing_folder`): the engine's, for the kind the job files as with `identity` answered
    /// (`files_as`). None when it takes none, and for a job that is not held: filing a filed job again keeps the job's
    /// own settings. The job's sheet and the check of its answers are built with them, so both show what the approval
    /// files.
    fn with_missing_folder(&self, job_id: &str, identity: Option<TmdbIdentity>) -> Option<Settings> {
        let job = self.jobs.get(job_id).filter(|job| matches!(job.record.state, State::NeedsReview { .. }))?;
        job.settings.with_missing_folder(files_as(&job.record, identity)?, &self.store.settings().0)
    }

    /// An approval of the job `job_id` with `identity` answered, none for the plan's own, takes the library folder the
    /// job began without (spec 4.5): its own `settings.json` first, so that a decision after a restart has it, then the
    /// settings in hand, and a line in its job.log. A job that has its folder, or for whose kind none is set, is left
    /// as it is. Err, with nothing changed, is the problem the folder makes for a folder of the job's own (its staging
    /// folder inside a library folder; `Settings::validate`) or for one of lazymkv's own (SP-R7;
    /// `own_folder_problems`), or the write's.
    fn take_missing_folder(&mut self, job_id: &str, identity: Option<TmdbIdentity>) -> Result<(), Refusal> {
        let taken = self.with_missing_folder(job_id, identity);
        let (Some(settings), Some(job)) = (taken, self.jobs.get_mut(job_id)) else {
            return Ok(());
        };
        let own = self.store.own();
        let problems = |settings: &Settings| [settings.validate(), own_folder_problems(settings, own)].concat();
        let before = problems(&job.settings);
        if let Some(made) = problems(&settings).into_iter().find(|problem| !before.contains(problem)) {
            return Err(folder_not_taken(made));
        }
        self.store.write_job_settings(job_id, &settings)?;
        for (key, had, has) in [
            ("movies_root", &job.settings.movies_root, &settings.movies_root),
            ("tv_root", &job.settings.tv_root, &settings.tv_root),
        ] {
            if let Some(folder) = has.as_ref().filter(|_| had != has) {
                let line = format!("{key} was not set when the job began; it files under {folder} now");
                self.store.job_log(job_id, &line);
            }
        }
        job.settings = settings;
        Ok(())
    }

    /// What `local_doc` is given for the job `job_id` with `with` (phase 4 design, parts 8.2, 8.6): the job's settings,
    /// with the folder an approval would take (`with_missing_folder`), the record in hand for the sheet's identity
    /// (`with`'s, else the plan's; `record_in_hand`), or `tmdb` when given, and the stored sessions and show order of
    /// the engine's own data folder. None for a job the owner does not hold. Def: phase 4 pull request 3, Task 7.
    fn doc_facts(&self, job_id: &str, with: ReviewWith, tmdb: Option<TmdbRecord>) -> Option<DocFacts> {
        let job = self.jobs.get(job_id)?;
        let identity = with.identity.or_else(|| job.record.plan.as_ref().and_then(|plan| plan.identity.tmdb));
        let tmdb = tmdb.or_else(|| self.record_in_hand(job_id, identity));
        let settings = self.with_missing_folder(job_id, with.identity).unwrap_or_else(|| job.settings.clone());
        Some(DocFacts {
            settings,
            with,
            tmdb,
            sessions: self.store.sessions().sessions,
            session_order: self.store.session_order(),
        })
    }

    /// Where the record `answers` need comes from (`answers_need`; T43-R13, T43-R14): nothing for answers that need
    /// none; for a film identity a fetch, each time (T34-R11, ruling T43-E32), but for the plan's own film whose record
    /// the job's lookup book holds, which is saved already (`Saved`, ruling RF-E40); for a show, that book when it
    /// holds the show's record and every named season, answered or not there (`Saved`), else the record of the job's
    /// last sheet when it holds them (`Held`), else a fetch of the show with `seasons_to_ask`. Def: phase 4 pull
    /// request 3, Task 7. Changed: the review page's answers, the review of its second half.
    fn record_source(&self, job_id: &str, answers: &Overrides) -> Option<RecordSource> {
        let job = self.jobs.get(job_id)?;
        let plan = job.record.plan.as_ref();
        let (identity, seasons) = answers_need(plan, answers)?;
        // A film identity answer is fetched each time before it is taken (T34-R11, ruling T43-E32). The job's own film
        // says nothing new, and a user who only pressed Enter after a copy of the whole disc sends it too (RF-R16), so
        // that one does not wait for TMDb (RF-E40). A record that only the job folder has does not count.
        if identity.kind == TmdbKind::Movie {
            let is_own = plan.is_some_and(|plan| plan.identity.tmdb == Some(identity));
            let is_booked = lock(&job.lookups).answers.record.as_ref().is_some_and(|held| held.identity == identity);
            return Some(match is_own && is_booked {
                true => RecordSource::Saved,
                false => RecordSource::Fetch(identity, Seasons::None),
            });
        }
        let book_holds = {
            let book = lock(&job.lookups);
            let answered =
                |n: &u32| matches!(book.states.get(&Lookup::Season(*n)), Some(LookupState::Answered { .. }));
            let shown = book.answers.record.as_ref().is_some_and(|record| record.identity == identity);
            shown && seasons.iter().all(answered)
        };
        if book_holds {
            return Some(RecordSource::Saved);
        }
        if let Some(held) = self.sheet_records.get(job_id).filter(|held| held.holds(identity, &seasons)) {
            return Some(RecordSource::Held(Box::new(held.clone())));
        }
        Some(RecordSource::Fetch(identity, seasons_to_ask(identity, &seasons, plan)))
    }

    /// `identity_search` (ruling T34-R13): `no_job` for a job the owner does not hold, and `search_needs_a_name` for
    /// an empty or blank `query`, both at once; otherwise TMDb is asked by `spawn_search` on a thread of its own, since
    /// the owner thread never asks the network, kept in `reviews`, which a stop does not wait for; its answer,
    /// `{"results": [..]}` or the refusal, comes back as `Msg::IdentitySearched` and goes to `client` only. Nothing is
    /// saved or logged. Def: phase 3 pull request 4, Task 10.
    fn identity_search(&mut self, client: u64, id: Option<u64>, job_id: &str, query: String) {
        if !self.jobs.contains_key(job_id) {
            return self.reply(client, id, Err(no_job(job_id)));
        }
        if query.trim().is_empty() {
            return self.reply(client, id, Err(search_needs_a_name()));
        }
        if let Err(busy) = self.review_room() {
            return self.reply(client, id, Err(busy));
        }
        let sender = self.sender.clone();
        let answer = move |found: Result<Vec<review_doc::IdentityCandidate>, Refusal>| {
            let answer = found.map(|results| json!({ "results": results }));
            let _ = sender.send(Msg::IdentitySearched { client, id, answer });
        };
        let (http, token) = (Arc::clone(&self.parts.http), self.parts.secrets.get("tmdb_token"));
        self.reviews.push(spawn_search(http, token, query, answer));
    }

    /// `test_message` (PU-3): `spawn_test` sends one message of event `test`, of no job and no drive, on a thread of
    /// its own, since a channel that does not answer takes its attempts and waits, kept in `reviews`, which a stop does
    /// not wait for. Its answer, `{"channels": [..]}`, comes back as `Msg::TestMessageSent` and goes to `client` only.
    fn test_message(&mut self, client: u64, id: Option<u64>) {
        if let Err(busy) = self.review_room() {
            return self.reply(client, id, Err(busy));
        }
        let message = self.of_no_disc(NotifyEvent::Test, &words::About::default());
        let sender = self.sender.clone();
        let answer = move |sent: Result<Vec<ChannelResult>, String>| {
            let answer = sent.map(|channels| json!({ "channels": channels }));
            let _ = sender.send(Msg::TestMessageSent { client, id, answer });
        };
        let (http, secrets) = (Arc::clone(&self.parts.http), Arc::clone(&self.parts.secrets));
        self.reviews.push(spawn_test(http, secrets, message, Arc::clone(&self.store), answer));
    }

    /// `discard_preview` (phase 3 design, parts 6.8, 11; ruling T32-R7): `no_job` for a job the owner does not hold;
    /// otherwise the job's staging folder is counted by `spawn_preview` on a thread of its own, since it reads the
    /// staging share the owner thread never reads, kept in `reviews` with the review workers, which a stop does not
    /// wait for; its answer comes back as `Msg::DiscardPreviewed` and goes to `client` only. Until when the files that
    /// the job moved aside are kept is counted here, from the record and the clock (`aside_until`). It changes nothing.
    /// Def: P3-T10. Use: P3-T15, P3-T16.
    fn discard_preview(&mut self, client: u64, id: Option<u64>, job_id: &str) {
        let Some(job) = self.jobs.get(job_id) else {
            return self.reply(client, id, Err(no_job(job_id)));
        };
        let (staging_root, shares) = (job.settings.staging_root.clone(), Arc::clone(&self.parts.shares));
        let until = aside_until(&job.record, job.settings.retention_days, self.parts.host.now_unix());
        if let Err(busy) = self.review_room() {
            return self.reply(client, id, Err(busy));
        }
        let sender = self.sender.clone();
        let answer = move |answer: Value| {
            let _ = sender.send(Msg::DiscardPreviewed { client, id, answer });
        };
        self.reviews.push(spawn_preview(job_id.to_string(), staging_root, until, shares, answer));
    }

    /// `score` (PU-7; LF-R20, LF-R21): a settings.json that cannot be read refuses the request with its problem, since
    /// the defaults would put every disc under other library folders. So does a jobs folder that could not be read at
    /// the start, since the counts would say nothing was filed. Else the owner gives what it holds of each job
    /// under the settings now and the refused jobs' IDs, and `spawn_score` reads the job folders on a thread of its
    /// own, kept in `reviews` with the review workers, which a stop does not wait for. Its answer comes back as
    /// `Msg::Scored` and goes to `client` only. It changes nothing. Def: LF-T8.
    fn score(&mut self, client: u64, id: Option<u64>) {
        let now = match self.store.settings_file() {
            Ok((now, _)) => now,
            Err(unreadable) => {
                let message = "the score cannot be counted: the settings file cannot be read";
                let line = reply_error(id, &Refusal::from(message.to_string()), &[unreadable]);
                return self.parts.clients.send(client, line);
            }
        };
        if self.jobs_unread {
            // The reason holds a path, so it stays in engine.log.
            let message = "the score cannot be counted: the job folders could not be read when the engine started";
            return self.reply(client, id, Err(message.to_string().into()));
        }
        if let Err(busy) = self.review_room() {
            return self.reply(client, id, Err(busy));
        }
        let jobs = self.jobs.values().map(|job| HeldJob::of(&job.record, &job.settings, &now)).collect();
        let sender = self.sender.clone();
        let answer = move |answer| {
            let _ = sender.send(Msg::Scored { client, id, answer });
        };
        self.reviews.push(spawn_score(jobs, self.refused.clone(), Arc::clone(&self.store), answer));
    }

    /// Room for one more review worker (T35-R28): the ended workers are dropped from `reviews` first, then
    /// `REVIEW_WORKERS_MOST` that still run refuse the request with sentence 4. Called before a request that starts a
    /// review worker keeps anything of it, after its own refusals. Def: T35-15. Use: T35-15.
    fn review_room(&mut self) -> Result<(), Refusal> {
        self.reviews.retain(|thread| !thread.is_finished());
        if self.reviews.len() >= REVIEW_WORKERS_MOST {
            return Err(reviews_busy(REVIEW_WORKERS_MOST));
        }
        Ok(())
    }

    /// Takes the worker of (`id`, `generation`) off the list, clearing the ejecting mark of the drive it ejected.
    fn finish_worker(&mut self, id: &str, generation: u64) -> Option<Worker> {
        let at = self.workers.iter().position(|worker| worker.job == id && worker.generation == generation)?;
        let worker = self.workers.remove(at);
        if let Some(drive) = &worker.eject_drive {
            self.drive(drive).ejecting = false;
        }
        Some(worker)
    }

    /// A worker's result (design part 5.2): the job's struggling mark is cleared first when the worker was its running
    /// step (T35-R12), then `step_done`; then, once no `makemkvcon` step is listed, the token
    /// `KILLED_HOLDER` held for a pulled disc's killed step is freed and what waited is routed (design part 5.3). The
    /// release follows every result, a cancelled step's included, and comes after the job's own result is handled, so
    /// a queued reinsertion of the same disc never resumes the job before its step's failure is fed.
    fn on_step_done(&mut self, id: &str, generation: u64, result: StepResult) {
        // T35-R12: the running step ended, so its mark goes; a stale step's went when its generation was bumped.
        if self.jobs.get(id).is_some_and(|job| job.generation == generation) {
            self.unmark(id);
        }
        self.step_done(id, generation, result);
        if !self.stopping {
            self.release_killed_token();
        }
    }

    /// One worker's result. The result of a step the owner cancelled is dropped with what it posted, and the cancel's
    /// failure is fed with the message `cancelled by the owner`, then each waiting `cancel` gets its `ok` (design part
    /// 9.4, R-A7, S78), or, when that failure could not be persisted, the error `cancel_not_persisted` (review round 1,
    /// V1, RR1-4). A filing that had the film in the library and only left out extras is not dropped (KP6-R7,
    /// `ends_filed`): its edits and its FileDone are fed in place of the failure, and once they are persisted job.log
    /// gets a line for each extra that was stopped. A stale one is dropped with what its step posted (R-A7), unless a
    /// newer step of the job runs, whose posts it must not take. Otherwise each posted event is fed, then the result's
    /// event; a posted event whose transition was accepted but could not be persisted ends the report there, and
    /// neither a later posted event nor the result's event is fed (RR1-16; Ruling W23). The posted edits travel with
    /// them in `Job::edits` and land in the write of the first transition the report feeds, the one they came with:
    /// `persist_transition` applies them to its copy of the record, so they reach the job's record only with a
    /// persisted transition, and a transition that could not be persisted drops them before `unpersisted` feeds the
    /// failure row (R22.3; the final review of review round 1, S1, RR1-16). Edits no transition took, because every
    /// event was rejected or the step reported none, are dropped, so a panic's failure carries none; an edit found
    /// after an event that was not rejected is not the step's, but `start_or_wait`'s for a job that now waits (PU5-R5),
    /// and stays. A result with no event, from an action other than those that report none, writes `<tag> returned no
    /// event` to job.log, followed by `: <message>` when it has one; then, unless another step of the job's current
    /// generation runs or is held back (`holds_step`), one a posted event handed out (a stale step does not count), a
    /// step that panicked fails its job (`panic_failure`, design part 5.2) and any other gives the token back, since no
    /// step of the job runs any more (L2).
    fn step_done(&mut self, id: &str, generation: u64, result: StepResult) {
        self.log_panic(id, &result);
        let mut worker = self.finish_worker(id, generation);
        if let Some(cancelled) = worker.as_mut().and_then(|worker| worker.cancelled.take()) {
            let alone = !self.workers.iter().any(|worker| worker.job == id);
            let posted = if alone { self.parts.outbox.take(id) } else { Posted::default() };
            // Without what the step posted the record would not say where the film is.
            let persisted = if alone && self.ends_filed(id, &result) {
                self.feed_filed(id, posted)
            } else {
                self.feed(id, cancelled.event, Some(CANCELLED.to_string())) == Fed::Persisted
            };
            for (client, request) in cancelled.replies {
                let line = if persisted {
                    reply_ok(request, Value::Null)
                } else {
                    error_line(request, &cancel_not_persisted(id))
                };
                self.parts.clients.send(client, line);
            }
            return;
        }
        if self.jobs.get(id).map(|job| job.generation) != Some(generation) {
            if !self.workers.iter().any(|worker| worker.job == id) {
                drop(self.parts.outbox.take(id));
            }
            return;
        }
        let posted = self.parts.outbox.take(id);
        if let Some(job) = self.jobs.get_mut(id) {
            job.edits = posted.edits;
        }
        for event in posted.first {
            let fed = self.feed(id, event, None);
            if self.stopping || fed == Fed::NotPersisted {
                self.drop_edits(id);
                return;
            }
        }
        match result.event {
            Some(event) => {
                // Any answer but Rejected took the step's edits. What is there now came from `start_or_wait`: the
                // transition freed the token, and the disc of this job, which now waits, was next in its queue
                // (PU5-R5).
                if self.feed(id, event, result.message) == Fed::Rejected {
                    self.drop_edits(id);
                }
            }
            None => {
                self.drop_edits(id);
                let tags = worker.map(|worker| worker.tags).unwrap_or_default();
                let tag = tags.last().cloned().unwrap_or_default();
                if NO_EVENT_ACTIONS.contains(&tag.as_str()) {
                    return;
                }
                let line = match &result.message {
                    Some(message) => format!("{tag} returned no event: {message}"),
                    None => format!("{tag} returned no event"),
                };
                self.store.job_log(id, &line);
                // This result's generation is the job's current one (the stale branch returned above).
                if self.workers.iter().any(|worker| worker.job == id && worker.generation == generation)
                    || self.holds_step(id)
                {
                    // A posted event handed the job a new step, which holds what the job holds and reports for itself.
                    return;
                }
                let panicked = result.message.as_deref().is_some_and(|message| message.contains(PANICKED));
                match self.panic_failure(id, &tags).filter(|_| panicked) {
                    Some(event) => {
                        self.feed(id, event, result.message);
                    }
                    None if self.quiet.is_none() => self.give_back(id),
                    None => {}
                }
            }
        }
    }

    /// Whether the cancelled step of `id` ended with `result` once the film was in the library, so that the cancel only
    /// left out extras (KP6-R7). A forced stop of the engine is no word about the extras: its step counts as cancelled.
    fn ends_filed(&self, id: &str, result: &StepResult) -> bool {
        let plan = self.jobs.get(id).and_then(|job| job.record.plan.as_ref());
        let has_extras = plan.is_some_and(|plan| plan.extras().next().is_some());
        self.quiet.is_none() && has_extras && result.event == Some(Event::FileDone)
    }

    /// Feeds FileDone of a cancelled filing with what it `posted`. True once it is persisted: then each extra that was
    /// stopped gets its line in job.log.
    fn feed_filed(&mut self, id: &str, posted: Posted) -> bool {
        if let Some(job) = self.jobs.get_mut(id) {
            job.edits = posted.edits;
        }
        let fed = self.feed(id, Event::FileDone, None);
        if fed == Fed::Rejected {
            self.drop_edits(id);
        }
        if fed == Fed::Persisted {
            for line in self.jobs.get(id).map(|job| stopped_lines(&job.record)).unwrap_or_default() {
                self.store.job_log(id, &line);
            }
        }
        fed == Fed::Persisted
    }

    /// Drops the posted edits of `id` that no transition took (RR1-16): a step's edit lands only in the write of the
    /// transition it came with, never in a later one. Not called once a transition took them, when an edit
    /// `start_or_wait` left for a waiting job may be there (PU5-R5).
    fn drop_edits(&mut self, id: &str) {
        if let Some(job) = self.jobs.get_mut(id) {
            job.edits.clear();
        }
    }

    /// The failure a step that panicked feeds, so its job leaves the working state it would otherwise keep with no
    /// step, the token and the file-phase slot with it (design part 5.2; the final review's I2, amended at review round
    /// 1, V11, RR1-12): `failure_event` of the worker's main action, the state's own failure row, `cancel_event`'s,
    /// with EjectFailed for an Eject. A CheckSpace in Decided gets DecisionFailed, so it fails as Unknown and frees the
    /// slot; only a CheckSpace in Planned, whose state takes no failure row, gets ShareLost. None when the job's state
    /// takes neither.
    fn panic_failure(&self, id: &str, tags: &[String]) -> Option<Event> {
        failure_event(&main_tag(tags), &self.jobs.get(id)?.record.state)
    }

    /// Frees the token `KILLED_HOLDER` holds once no `makemkvcon` step is listed any more, and routes what waited
    /// (design part 5.3: the killed step's after-kill pause has then passed).
    fn release_killed_token(&mut self) {
        if self.token.holder() == Some(KILLED_HOLDER) && !self.makemkv_busy() {
            self.give_back(KILLED_HOLDER);
        }
    }

    /// The engine.log line `<id>: <message>` of a step or recording that panicked (R22.11).
    fn log_panic(&self, id: &str, result: &StepResult) {
        if let Some(message) = result.message.as_deref().filter(|message| message.contains(PANICKED)) {
            self.store.log(&format!("{id}: {message}"));
        }
    }

    /// Design part 5.4's removal: the drive leaves the queue, its record empties and its disc waits no more. An
    /// ejecting drive is not fed. The token holder whose disc it held, in a disc-phase state, has its running step
    /// cancelled and dropped and is fed MediaRemoved; any other job whose disc was in the drive only has it marked
    /// absent. When the cancelled step runs a `makemkvcon`, the token passes to `KILLED_HOLDER` until that step has
    /// reported, so the next `makemkvcon` call waits for the killed one's after-kill pause (design part 5.3).
    fn on_removed(&mut self, drive: &str) {
        self.rescans.retain(|(rescanned, _)| rescanned != drive);
        let slot = self.drive(drive);
        slot.number += 1;
        slot.root = None;
        (slot.state, slot.label) = (DriveState::Empty, None);
        slot.waits = None;
        slot.told = false;
        let ejecting = slot.ejecting;
        self.mark_overview();
        self.drop_queued(drive);
        self.record_drive(drive, None, false);
        let holder = self.token.holder().map(str::to_string);
        let held: Vec<String> = self
            .jobs
            .values()
            .filter(|job| job.disc.as_deref() == Some(drive))
            .map(|job| job.record.id.clone())
            .collect();
        for id in held {
            let Some(job) = self.jobs.get_mut(&id) else {
                continue;
            };
            job.disc = None;
            if ejecting || holder.as_deref() != Some(id.as_str()) || !job.record.state.is_disc_phase() {
                continue;
            }
            job.generation += 1;
            let mut killed = false;
            for worker in self.workers.iter().filter(|worker| worker.job == id) {
                worker.cancel.cancel();
                killed |= worker.runs_makemkv();
            }
            if killed {
                self.token.hold_for(KILLED_HOLDER);
            }
            self.unmark(&id);
            self.feed(&id, Event::MediaRemoved, None);
            if self.stopping {
                return;
            }
        }
    }

    /// A StartTimer timer ran out (design part 5.2). AwaitingLookup gets a lookup round, unless one runs (design part
    /// 8.3); a running round a `retry` started becomes the timer's, so its end starts the timer again. AwaitingNetwork
    /// gets NetworkRetry through `deliver`: a return to a disc-phase state waits for the token in its queue (design
    /// part 5.4, way (d), L2). A refeed timer sends `Msg::Refeed` instead and never comes here (Ruling T3-20-a).
    fn on_timer(&mut self, id: &str) {
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        match job.record.state {
            State::AwaitingLookup { .. } if self.rounds_running.contains(id) => {
                self.retry_rounds.remove(id);
            }
            State::AwaitingLookup { .. } => self.start_round(id),
            State::AwaitingNetwork { .. } => self.deliver(id, Event::NetworkRetry),
            _ => {}
        }
    }

    /// A refeed timer ran out (Rulings W23, T3-20-a): the job's timer is no longer pending (`refeed_armed`), and its
    /// kept event, if it still has one, is fed again (`feed_again`). An entry a persisted transition took out leaves
    /// nothing to do, whatever state the job is in now; a transition that left the state as it was and ran only
    /// ArmRipAgain or a RecordNote left the entry in place (review round 1 of pull request 3, V7).
    fn on_refeed(&mut self, id: &str) {
        self.refeed_armed.remove(id);
        if let Some((event, message)) = self.refeed.remove(id) {
            self.feed_again(id, event, message);
        }
    }

    /// Tends `id`'s timed checks after its persisted transition from `old` into `new` (T35-R18, T35-R19). A job that
    /// entered AwaitingShare, AwaitingSpace, AwaitingTool or AwaitingMakeMkv, moved from one to another, or stays in
    /// one with no timer that may run a check, gets its timer (`arm_wait_check`). A job in no such state runs no check
    /// of an earlier timer; when it has just left a waiting state on a timed check's event, delivered at once or from
    /// the disc-phase token's queue, that return is counted, once (T35-R19). A transition that neither enters nor
    /// leaves a waiting state marks that a step succeeded. On entering a waiting state other than `old`, before the
    /// timer is armed, the count starts again only when a step succeeded since the last timed wait and `new` differs
    /// from that wait's state; a job back in the same wait keeps its count (T35-E30). Nothing is done when a
    /// transition fed meanwhile has moved the job on, since that one tended it, nor during a stop or a forced
    /// shutdown. A job whose new state is none of the disc phase, the file phase and a waiting state has ended: its
    /// entry is removed, so its next wait starts at one period (T35-E34). Def: T35-11. Use: T35-11.
    fn waited(&mut self, id: &str, old: &State, new: &State) {
        if self.stopping || self.quiet.is_some() {
            return;
        }
        if self.jobs.get(id).map(|job| &job.record.state) != Some(new) {
            return;
        }
        if wait_check_minutes(new).is_some() {
            if old != new {
                self.wait_checks.entered(id, new);
            }
            if old != new || !self.wait_checks.armed(id) {
                self.arm_wait_check(id);
            }
            return;
        }
        if !new.is_disc_phase() && !new.is_file_phase() && !new.is_waiting() {
            self.wait_checks.ended(id);
            return;
        }
        self.wait_checks.left(id, old.is_waiting());
        if !old.is_waiting() && !new.is_waiting() {
            self.wait_checks.stepped(id);
        }
    }

    /// Starts the timer of `id`'s next timed check when it waits in AwaitingShare, AwaitingSpace, AwaitingTool or
    /// AwaitingMakeMkv: its minutes (`record_check_minutes`), doubled once for each time a timed check returned
    /// the job since its count last started again, and never above `WAIT_CHECK_MOST_MINUTES` (T35-R18, T35-R19). The
    /// count starts again only when a step succeeded and the job then waits in another state than at its last timed
    /// wait (T35-E30). The timer gets a new round, so any earlier timer of the job does nothing. Def: T35-11.
    /// Use: T35-11.
    fn arm_wait_check(&mut self, id: &str) {
        let Some(minutes) = self.jobs.get(id).and_then(|job| record_check_minutes(&job.record)) else {
            return;
        };
        let (round, returns) = self.wait_checks.arm(id);
        let (sender, job) = (self.sender.clone(), id.to_string());
        self.parts.timers.start(
            doubled_minutes(minutes, returns),
            Box::new(move || {
                let _ = sender.send(Msg::WaitCheck { job, round });
            }),
        );
    }

    /// `Msg::WaitCheck` (T35-R18): a timer of the job's current round queues the job's timed check while it still waits
    /// in one of the four states; any other timer does nothing. Def: T35-11. Use: T35-11.
    fn on_wait_check(&mut self, id: &str, round: u64) {
        if !self.wait_checks.take(id, round) {
            return;
        }
        if self.jobs.get(id).is_some_and(|job| wait_check_minutes(&job.record.state).is_some()) {
            self.queue_timed(id);
        }
    }

    /// A kept event's timer ran out (Ruling W23). A FilePhaseSlot asks for the slot again, so the queue's order holds;
    /// an event whose transition keeps the disc-phase token, SpaceOk into Ripping or Copying, goes through `deliver`,
    /// which waits for the token (L2) and carries no message, as SpaceOk has none, and so does an AwaitingMakeMkv job's
    /// MakeMkvChanged, whose return is a disc-phase state (review round 1 of pull request 3, R27); any other event is
    /// fed with its message, an Ejected job's LookupPending among them, a plain event and no slot grant (Ruling
    /// T3-20-b), and an AwaitingLookup job's LookupPending, LookupAnswered or EngineRestart, which never keep the
    /// token, as AwaitingLookup's return is Ejected or Inspecting (R27). A refusal again keeps it for another timer
    /// through `unpersisted`.
    fn feed_again(&mut self, id: &str, event: Event, message: Option<String>) {
        if event == Event::FilePhaseSlot {
            return self.grant_next();
        }
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        match reduce(&job.record.state, &event) {
            Ok((new, actions)) if keeps_token(&new, &actions) => self.deliver(id, event),
            _ => {
                self.feed(id, event, message);
            }
        }
    }

    /// KeepAwake is held while a step runs, the token is held or a file-phase slot is held (design parts 4.2, 5.7,
    /// R22.4).
    fn keep_awake(&mut self) {
        let active = !self.workers.is_empty() || self.token.holder().is_some() || self.slots.held();
        if active != self.awake_held {
            if active {
                self.parts.awake.acquire();
            } else {
                self.parts.awake.release();
            }
            self.awake_held = active;
        }
    }
}

/// The expected times: what the steps say of their work goes into `Paces`, and the clients are told of the times that
/// come out of it. A time that nothing happens to is told to nobody.
impl Owner {
    /// `Msg::Pace`: a measured piece gives its speed (`keep_speed`). All else counts only from the step that runs, as
    /// a struggling mark does (`on_struggling`).
    fn on_pace(&mut self, id: &str, generation: u64, news: News) {
        self.keep_speed(id, &news);
        if !self.runs_at(id, generation) {
            return;
        }
        match news {
            News::Began(work) => {
                self.paces.watch.began(id, work, self.parts.host.now_ms());
                if let Some(line) = self.copied_before(id) {
                    self.parts.clients.broadcast(&line);
                }
            }
            News::Done { work, .. } => self.paces.watch.ended(id, &work),
        }
        self.paces.due = true;
    }

    /// Keeps the speed of a piece that ended well and was measured, from whatever step it comes, and writes pace.json
    /// at once. When that fails, engine.log says so and the engine goes on with what it holds.
    fn keep_speed(&mut self, id: &str, news: &News) {
        let News::Done { work, ms: Some(ms) } = news else {
            return;
        };
        let (job, job_dir, watch) = (self.jobs.get(id), self.store.job_dir(id), &mut self.paces.watch);
        let sample = sample_of(work, *ms, || watch.origin(&job_dir, &job?.record));
        if self.paces.pace.add(sample) {
            if let Err(error) = self.store.write_pace(&self.paces.pace) {
                self.store.log(&format!("pace.json could not be written: {error}"));
            }
        }
    }

    /// Whether a step of the job that was handed at `generation` runs and is its current one.
    fn runs_at(&self, id: &str, generation: u64) -> bool {
        self.jobs.get(id).is_some_and(|job| job.generation == generation)
            && self.workers.iter().any(|worker| worker.job == id && worker.generation == generation)
    }

    /// After a persisted transition of the job into `new`: a job that is over or waits has no work to come.
    fn pace_after(&mut self, id: &str, new: &State) {
        let stands = stage(new);
        if !matches!(stands, Some(Stage::Disc | Stage::File)) {
            self.paces.watch.forget(id);
        }
        if stands.is_none() {
            self.paces.sent.remove(id);
        }
        self.paces.due = true;
    }

    /// What is expected of each job that is not over. This is the one place that works it out. A job that waits for
    /// its place in the file phase with an answer counts as in the state it goes on in.
    fn expected(&mut self) -> BTreeMap<String, Expected> {
        let now_ms = self.parts.host.now_ms();
        let (mut lines, mut lost, mut just_out) = (Vec::new(), Vec::new(), Vec::new());
        let mut jobs: Vec<&Job> = self.jobs.values().collect();
        jobs.sort_by_key(|job| (job.record.created_unix, &job.record.id));
        for job in jobs {
            let (record, id) = (&job.record, &job.record.id);
            let answered = self.slot_events.get(id).and_then(|event| reduce(&record.state, event).ok());
            let state = answered.map_or_else(|| record.state.clone(), |(state, _)| state);
            let in_line = self.placed.contains(id) || self.disc_in_line(record).is_some();
            let waits = match stage_of(&state, self.has_disc(job), in_line) {
                None => continue,
                Some(stage) => matches!(stage, Stage::Waits(_)).then_some(stage),
            };
            if let Some(stage) = waits {
                let id = id.clone();
                lines.push(JobLine { id, origin: None, stage, running: None, to_come: None, opening_ms: 0 });
                continue;
            }
            lines.extend(self.paces.watch.line(&self.store.job_dir(id), record, &job.settings, &state, now_ms));
            if is_lost(record, &state) {
                lost.push(id.clone());
            }
            if state == (State::Ejected { after_copy: false }) && !self.kept.contains(id) {
                just_out.push(id.clone());
            }
        }
        // `commit` sends the update of a job whose disc is out before `file_slot` puts it into the line.
        let places = with_just_out(self.slots.places(), just_out.into_iter());
        let mut expected = estimate(now_ms, &self.paces.pace, &lines, &places);
        for id in &lost {
            say_lost(&mut expected, id);
        }
        expected
    }

    /// Whether the disc of `job` is in a drive. One that the job's own Eject step gives out counts as in until the step
    /// is done, whatever the drive says before: the job does not wait for it.
    fn has_disc(&self, job: &Job) -> bool {
        let ejects = |worker: &Worker| worker.job == job.record.id && worker.eject_drive.is_some();
        job.disc.is_some() || self.workers.iter().any(ejects)
    }

    /// The drive in which the disc of a job was put in again and waits in the token's queue, with an arrival that will
    /// resume the job when its turn comes: the disc is still in its drive (`route_queue`), and no newer job of the disc
    /// takes it (`start_or_wait`). So does the disc of a job that failed because it could not be read.
    fn disc_in_line(&self, record: &JobRecord) -> Option<&str> {
        let is_its = |arrival: &&Arrival| {
            arrival.meta.fingerprint.as_deref().unwrap_or_default() == record.fingerprint && self.is_current(arrival)
        };
        let arrival = self.token.arrivals().find(is_its)?;
        let resumes = self.job_of_disc(&record.fingerprint) == JobLookup::Resume(record.id.clone());
        resumes.then_some(arrival.drive.as_str())
    }

    /// Where the disc of `job` is, and its drive: the one that holds it, or the one in which it waits in line, on which
    /// the job goes on. After an engine start a disc whose copy is done can be in another drive than its record's. None
    /// while it is in no drive.
    fn place_of(&self, job: &Job) -> Option<(DiscPlace, String)> {
        if self.has_disc(job) {
            // Without a drive the disc comes out of the record's right now (`has_disc`).
            let drive = job.disc.as_ref().unwrap_or(&job.record.drive);
            return Some((DiscPlace::In, drive.clone()));
        }
        self.disc_in_line(&job.record).map(|drive| (DiscPlace::InLine, drive.to_string()))
    }

    /// The jobs whose disc is somewhere else than the clients were told last, which from now on count as told. A disc
    /// comes, goes, and joins or leaves the token's queue without a transition of its job, and a job can be over or
    /// new: whatever it was, this one look after each message finds it.
    fn moved_discs(&mut self) -> BTreeSet<String> {
        let places: BTreeMap<String, (DiscPlace, String)> =
            self.jobs.iter().filter_map(|(id, job)| Some((id.clone(), self.place_of(job)?))).collect();
        let moved = self.jobs.keys().filter(|id| places.get(*id) != self.told_places.get(*id)).cloned().collect();
        self.told_places = places;
        moved
    }

    /// `expected` for the snapshot of a client that is new. What it shows is kept as sent only of a job of which
    /// nothing was sent to the clients there are; with no client there, all that was sent is forgotten.
    fn expected_shown(&mut self) -> BTreeMap<String, Expected> {
        if self.parts.clients.count() == 0 {
            self.paces.sent.clear();
        }
        let expected = self.expected();
        for (id, expected) in &expected {
            self.paces.sent.entry(id.clone()).or_insert(*expected);
        }
        expected
    }

    /// `summary` with what `expected` holds for its job: the two times, and the sentence over them.
    fn with_expected(&self, summary: JobSummary, expected: &BTreeMap<String, Expected>) -> JobSummary {
        let Some(expected) = expected.get(&summary.id) else {
            return summary;
        };
        let host = &self.parts.host;
        let local = |unix: u64| host.local_time(unix.saturating_mul(1000)).chars().take(16).collect::<String>();
        let (disc, library) = match *expected {
            Expected::Times { disc, library } => (disc, library),
            Expected::Waits(_) => (None, None),
        };
        let unix = |when: Option<When>| match when {
            Some(When::At(unix)) => Some(unix),
            _ => None,
        };
        JobSummary {
            expected_disc_out_unix: unix(disc),
            expected_in_library_unix: unix(library),
            expected: Some(sentence(expected, host.now_unix(), &local)),
            ..summary
        }
    }

    /// Broadcasts `job_update` of `id` with the times as they are now (`publish_with`), if a client is there.
    fn publish(&mut self, id: &str) {
        if self.parts.clients.count() > 0 && self.jobs.contains_key(id) {
            let expected = self.expected();
            self.publish_with(id, &expected);
        }
    }

    /// Sends a `job_update` of each job whose disc is somewhere else than the clients were told (`moved_discs`), and,
    /// when something happened that can move a time, of each of which they were told something else than what is
    /// expected now. It runs once at the end of a message, since the places of the file phase are settled only then:
    /// `commit` sends the update of a job that is filed or held before `file_slot` frees its place, and the times of
    /// the jobs behind it are wrong until that is done.
    fn tell_moved(&mut self) {
        let is_due = std::mem::take(&mut self.paces.due);
        let discs = self.moved_discs();
        if !is_due && discs.is_empty() || self.stopping || self.parts.clients.count() == 0 {
            return;
        }
        let expected = self.expected();
        let has_other_times = |id: &String| match (self.paces.sent.get(id), expected.get(id)) {
            (Some(sent), Some(now)) => moved(sent, now),
            (sent, now) => sent.is_some() != now.is_some(),
        };
        let tells = |id: &&String| discs.contains(*id) || is_due && has_other_times(id);
        let told: Vec<String> = self.jobs.keys().filter(tells).cloned().collect();
        for id in told {
            self.publish_with(&id, &expected);
        }
    }
}

/// The IPC clients' side of the owner (design parts 3.7, 3.8, 9.1 to 9.4; Rulings S76 to S84; Task 26): the
/// pushes, the snapshot, each request's answer, the deliveries a Retry, a return or an approval waits for, the checks
/// and the shutdown.
impl Owner {
    /// Broadcasts `job_update` of `id`'s record after its persisted transition (design part 9.2, S84): the summary, the
    /// plan, and `collisions` only in NeedsReview with a list that is not empty. The summary has the times that
    /// `expected` holds for the job, and `Paces::sent` keeps them.
    fn publish_with(&mut self, id: &str, expected: &BTreeMap<String, Expected>) {
        let clients = &self.parts.clients;
        let Some(job) = self.jobs.get(id).filter(|_| clients.count() > 0) else {
            return;
        };
        let record = &job.record;
        let held = matches!(record.state, State::NeedsReview { .. }) && !record.collisions.is_empty();
        let collisions = held.then(|| record.collisions.clone());
        let summary = JobSummary { struggling: self.struggling.has(id), ..job_summary(record) };
        let summary = self.with_expected(self.with_sentence(summary), expected);
        let place = summary.disc.map(|disc| (disc, summary.drive.clone()));
        let update = JobUpdate { summary, plan: record.plan.clone(), collisions };
        clients.broadcast(&push_line(&Push::JobUpdate(update), None));
        match place {
            Some(place) => self.told_places.insert(id.to_string(), place),
            None => self.told_places.remove(id),
        };
        match expected.get(id) {
            Some(expected) => self.paces.sent.insert(id.to_string(), *expected),
            None => self.paces.sent.remove(id),
        };
    }

    /// `summary` with the `sentence` of its job and its parts (`plain`): the message of the notification that tells of
    /// the job's state (`words::event_of`), made by the same function from the record as it is now. So it can differ
    /// from the message that was sent in three cases (S84): a file that was there already, or a library folder that was
    /// gone, at filing; a lookup that is still pending an hour later for another reason; and a library folder that was
    /// set after the message. And the parts of a failed copy ask for its disc only while that is out (SP-E87). Where
    /// the disc is (`place_of`) comes with them, since the record does not hold that either; a message that calls the
    /// disc by its drive then has the summary's. Every summary that goes to a client passes here. Def: the desktop
    /// app's engine part, task 14. Use: `publish`, the snapshot and `history`.
    fn with_sentence(&self, summary: JobSummary) -> JobSummary {
        let Some(job) = self.jobs.get(&summary.id) else {
            return summary;
        };
        let (disc, drive) = self.place_of(job).unzip();
        let drive = drive.unwrap_or(summary.drive);
        let event = words::event_of(&job.record.state, &job.record).filter(|_| !self.waits_its_turn(job));
        let (sentence, plain) = event.map(|event| self.job_message(&event, job, &drive)).unzip();
        let answered = self.waits_with_answer(&job.record.id);
        JobSummary { sentence, plain, disc, answered, drive, ..summary }
    }

    /// Whether `job` waited because something hung and now waits in the token's queue behind another job. Its sentence
    /// would still say to restart the PC or the storage, which would end the other job's rip (T35-R33). Def: T35-R33.
    fn waits_its_turn(&self, job: &Job) -> bool {
        asks_for_a_restart(&job.record) && self.token.queued_job(&job.record.id)
    }

    /// `Msg::Struggling` (design part 9.3; T35-R12, T35-E9): the job is marked when the mark comes from its running
    /// step, the worker of its current generation, and a `job_update` goes out when the mark is new. A mark of an
    /// ended or cancelled step is dropped. Def: T35-9. Use: T35-9.
    fn on_struggling(&mut self, id: &str, generation: u64) {
        let running = self.jobs.get(id).map(|job| job.generation).filter(|current| {
            self.workers.iter().any(|worker| worker.job == id && worker.generation == *current)
        });
        if self.struggling.mark(id, generation, running) {
            self.publish(id);
        }
    }

    /// Clears the job's struggling mark, with a `job_update` when it had one (T35-R12): its step ended or is being
    /// stopped, so no piece of it runs any more. Def: T35-9. Use: T35-9.
    fn unmark(&mut self, id: &str) {
        self.paces.watch.stopped(id);
        if self.struggling.clear(id) {
            self.publish(id);
        }
    }

    /// Performs only the Notify actions of `actions`: a transition during a forced shutdown (PF-29), or a delivery
    /// that runs no disc-phase action without its disc (design part 5.4).
    fn notify_only(&self, id: &str, actions: &[Action]) {
        for action in actions {
            if let Action::Notify { event } = action {
                self.notify_job(id, event);
            }
        }
    }

    /// A running step's progress, pushed as `progress` when the job pushed none in the last second (design part 9.2,
    /// S7). That of a step that was cancelled, or whose disc was taken out, is dropped. The expected times get every
    /// fraction, with a client or without one. The menu step has none: it says 0 once, so that goes out at any time,
    /// with the step's limit, and says nothing of how far the step is.
    fn on_progress(&mut self, job: String, generation: u64, step: String, title: Option<String>, fraction: f64) {
        if !fraction.is_finite() || !self.runs_at(&job, generation) {
            return;
        }
        let fraction = fraction.clamp(0.0, 1.0);
        let is_menu = step == "MakeMenuMap";
        if !is_menu {
            self.paces.watch.fraction(&job, fraction, self.parts.host.now_ms());
        }
        if self.parts.clients.count() == 0 || !(is_menu || self.gate.admit(&job, Instant::now())) {
            return;
        }
        self.paces.due = true;
        let part = self.paces.watch.running(&job).filter(|_| step == "ExtractSubtitleEvidence");
        let limit_s = is_menu.then_some(RUNNER_SECONDS);
        let record = self.jobs.get(&job).map(|held| &held.record);
        let overall = record.and_then(|record| progress::overall(record, &step, title.as_deref(), fraction));
        let progress = Progress { job, step, title, fraction, overall, part, limit_s };
        self.parts.clients.broadcast(&push_line(&Push::Progress(progress), None));
    }

    /// The `progress` of a job whose disc MakeMKV opens for a later title: the share of the disc that the titles before
    /// it make. The opening itself is not told on and can take more than a minute, so a client without a share would
    /// say meanwhile that the copy has just started (SP-E111). None when nothing is copied yet, since that is true
    /// then. It is no fraction of MakeMKV's: the expected times do not count it, and it goes past the gate of
    /// `on_progress`, which would hold back the first share of the copy.
    fn copied_before(&self, id: &str) -> Option<String> {
        let title = self.paces.watch.opening(id)?.title.clone();
        let (step, fraction) = ("RipTitle".to_string(), 0.0);
        let overall = progress::overall(&self.jobs.get(id)?.record, &step, title.as_deref(), fraction);
        let overall = Some(overall.filter(|share| *share > 0.0)?);
        let progress = Progress { job: id.to_string(), step, title, fraction, overall, part: None, limit_s: None };
        Some(push_line(&Push::Progress(progress), None))
    }

    /// A client the serve thread accepted (design part 9.2): added to the clients and sent the snapshot before
    /// anything else, with what is copied of a disc that is being opened again (`copied_before`), then read by its own
    /// reader thread. The clients already there get the snapshot's overview first, if it is news to them: it counts as
    /// the one that went out last, so they would not hear of it later (EP-R2).
    fn on_connect(&mut self, stream: IpcStream) {
        let IpcStream { reader, writer } = stream;
        let clients = Arc::clone(&self.parts.clients);
        let overview = self.overview();
        self.tell_overview(&overview);
        let jobs = snapshot_jobs(&self.records(), self.struggling.jobs());
        let expected = self.expected_shown();
        let jobs = jobs.into_iter().map(|summary| self.with_expected(self.with_sentence(summary), &expected)).collect();
        let client = clients.add(writer);
        clients.send(client, push_line(&Push::Snapshot(Snapshot { jobs, overview }), None));
        for line in self.jobs.keys().filter_map(|id| self.copied_before(id)) {
            clients.send(client, line);
        }
        spawn_reader(client, reader, clients, self.sender.clone());
    }

    /// Every job's record, as the owner holds it.
    fn records(&self) -> Vec<JobRecord> {
        self.jobs.values().map(|job| job.record.clone()).collect()
    }

    /// What a snapshot holds beside its jobs (design part 9.2, S77): the settings in force, their problems
    /// (`Store::settings`) and the unset `staging_root`'s, the secrets' states, the last self-test, the open questions
    /// on what to keep and the discs that wait, the engine's version and start, the drives, and the newest version of
    /// lazymkv while the user wants to hear of it. Def: T26, as the snapshot's; the desktop app's engine part, task 2.
    fn overview(&self) -> Overview {
        let (settings, mut problems) = self.store.settings();
        if settings.staging_root.is_none() {
            problems.push(staging_unset());
        }
        let secrets = secret_states(self.parts.secrets.as_ref(), &self.share_secrets);
        let (keep_open, discs_waiting) = (open_questions(&settings), self.discs_waiting());
        let (selftest, engine, drives) = (self.selftest.clone(), self.engine_info(), self.drive_summaries());
        let keep_news = news_of(&settings).map(KeepNews::text);
        let new_version = self.version_out(&settings);
        Overview {
            settings,
            problems,
            secrets,
            selftest,
            keep_open,
            keep_news,
            discs_waiting,
            engine,
            drives,
            new_version,
        }
    }

    /// The engine's version and start, for the overview and the answer to `hello`.
    fn engine_info(&self) -> EngineInfo {
        EngineInfo { version: lazymkv_core::VERSION.to_string(), started_unix: self.parts.started_unix }
    }

    /// `hello`: every client gets the engine's version and start. One that says it is the desktop app is believed
    /// (EP-R9). Def: the desktop app's engine part, task 5.
    fn hello(&mut self, client: u64, kind: ClientKind, version: &str) -> Value {
        if kind == ClientKind::App && !self.keeper.is_app(client) {
            self.keeper.hello(client);
            // The version is the client's own word: it stays on its line of the log, and short.
            let version: String = version.chars().filter(|c| !c.is_control()).take(HELLO_VERSION_CHARS).collect();
            self.store.log(&format!("the desktop app said hello ({version})"));
        }
        if kind == ClientKind::App && version == lazymkv_core::VERSION {
            self.apps_of_this_version.insert(client);
        }
        serde_json::to_value(self.engine_info()).unwrap_or(Value::Null)
    }

    /// `ui_quit`: the user closed the desktop app's icon, so the engine does not open it again. Only the app may say
    /// so. Def: the desktop app's engine part, task 5.
    fn ui_quit(&mut self, client: u64) -> Result<Value, String> {
        if !self.keeper.is_app(client) {
            return Err(UI_QUIT_REFUSED.to_string());
        }
        self.keeper.quit();
        self.store.log("the desktop app was closed by the user");
        Ok(Value::Null)
    }

    /// Every optical drive the host lists and every drive a disc is in, sorted by ID (EP-R4). A disc's drive that the
    /// host does not list is shown all the same. Whether its disc waits in the token's queue changes only where a disc
    /// comes, goes or is routed, and each of them marks the overview. Def: the desktop app's engine part, task 2.
    fn drive_summaries(&self) -> Vec<DriveSummary> {
        let with_disc = self.drives.iter().filter(|(_, slot)| slot.root.is_some()).map(|(drive, _)| drive);
        let ids: BTreeSet<&String> = self.optical.iter().chain(with_disc).collect();
        ids.into_iter()
            .map(|id| {
                let (state, label) = match self.drives.get(id) {
                    Some(slot) => (slot.state, slot.label.clone()),
                    None => (DriveState::Empty, None),
                };
                let name = self.parts.env.makemkv.drive_name(id);
                let in_line = self.token.arrivals().any(|arrival| arrival.drive == *id && self.is_current(arrival));
                DriveSummary { drive: id.clone(), name, state, label, in_line }
            })
            .collect()
    }

    /// Sends `client` the `ok` of `answer`'s result, or its `error` with the refusal's code and place and no problems.
    fn reply(&self, client: u64, id: Option<u64>, answer: Result<Value, Refusal>) {
        let line = match answer {
            Ok(result) => reply_ok(id, result),
            Err(refusal) => reply_error(id, &refusal, &[]),
        };
        self.parts.clients.send(client, line);
    }

    /// One request (design part 9.4): answered here, or later by the step, check, command or shutdown it waits for
    /// (S78).
    fn on_request(&mut self, client: u64, id: Option<u64>, request: Request) {
        let answer = match request {
            Request::SettingsSet { changes } => return self.settings_set(client, id, changes),
            Request::SecretSet { name, value } => self.secret_set(&name, value.as_str()).map_err(Refusal::from),
            Request::SecretUnset { name } => self.secret_unset(&name).map_err(Refusal::from),
            Request::SecretStored { name } => self.secret_stored(&name).map_err(Refusal::from),
            Request::CheckValue { name, value } => {
                if is_checked_value(&name) {
                    return self.queue_value(client, id, CheckWork::Value { name, value });
                }
                Err(not_a_checked_value().into())
            }
            Request::MakeFolder { path } => return self.queue_value(client, id, CheckWork::Folder(path)),
            Request::Retry { job } => return self.retry(client, id, &job),
            Request::Cancel { job } => return self.cancel(client, id, &job),
            Request::Discard { job, remember, stamp } => self.discard(&job, remember, stamp.as_deref()),
            Request::RipAgain { job } => self.rip_again(&job),
            Request::RunSelftest { names } => match names.iter().find(|name| !CHECK_ROWS.contains(&name.as_str())) {
                Some(name) => Err(format!("the self-test has no row \"{name}\"").into()),
                None => return self.queue_check(client, id, CheckWork::Selftest { names }),
            },
            Request::History { before } => history_page(&self.records(), self.struggling.jobs(), before.as_deref())
                .map(|page| page.into_iter().map(|summary| self.with_sentence(summary)).collect::<Vec<_>>())
                .map(|page| serde_json::to_value(page).unwrap_or(Value::Null)),
            Request::Shutdown { force, wait, reason } => {
                return self.shutdown(Asker { client, id, reason }, force, wait);
            }
            Request::Command { words } => return self.command(client, id, words),
            Request::ReviewAction { job, action, overrides, labels, named, stamp } => {
                // T36-R16: an approval that waits for the token with its place in the slot is being answered too.
                let is_answering = self.answering.contains_key(&job) || self.placed.contains(&job);
                match self.check_stamp(&job, stamp.as_deref()) {
                    Err(refusal) => Err(refusal),
                    Ok(()) if is_answering => Err(already_answered(&job)),
                    Ok(()) => {
                        let (overrides, labels, stamp) = (overrides.as_ref(), labels.as_ref(), stamp.as_deref());
                        let given = Given { overrides, labels, named, stamp };
                        if action == "refinalise" {
                            return self.refinalise(client, id, &job, given);
                        }
                        return self.review_action(client, id, &job, &action, given);
                    }
                }
            }
            Request::Review { job, all, with } => return self.review(client, id, &job, all, with),
            Request::DiscardPreview { job } => return self.discard_preview(client, id, &job),
            Request::IdentitySearch { job, query } => return self.identity_search(client, id, &job, query),
            Request::Sessions => self.sessions().map_err(Refusal::from),
            Request::Score => return self.score(client, id),
            Request::SessionAction { id: session, action } => {
                self.session_action(&session, &action).map_err(Refusal::from)
            }
            Request::Folders => self.folders().map_err(Refusal::from),
            Request::FolderAction { id: entry, action } => self.folder_action(&entry, &action).map_err(Refusal::from),
            Request::UiQuit => self.ui_quit(client).map_err(Refusal::from),
            Request::Hello { client: kind, version } => {
                let answer = Ok(self.hello(client, kind, &version));
                self.reply(client, id, answer);
                return self.send_kept(client);
            }
            Request::TestMessage => return self.test_message(client, id),
        };
        self.reply(client, id, answer);
    }

    /// `command` (design part 9.5; Rulings W24, W25): refused, in Ruling T3-22-b's order, while a command runs, when
    /// the engine has no `lazymkvctl`, when a non-elevated process could write `lazymkvctl` or its folder, for words
    /// `child_words` refuses and when the child cannot be started. Words `child_words` accepts make the command run,
    /// with no child yet: the job's stale TMDb copies are fetched again first, on a thread of its own
    /// (`spawn_command_refetch`, Ruling T4-R9), whose `Msg::CommandRefetched` goes on (`on_command_refetched`). A
    /// stop does not wait for that thread, as it does not wait for a lookup round (PR #15 review round 1, R1). Words
    /// with no job are `retune --jobs` (the only such form `child_words` accepts), whose refetch covers the tuning
    /// recordings (`retune_jobs`).
    fn command(&mut self, client: u64, id: Option<u64>, words: Vec<String>) {
        if self.command.is_some() {
            return self.reply(client, id, Err(COMMAND_BUSY.to_string().into()));
        }
        let Some(ctl) = self.parts.ctl.clone() else {
            return self.reply(client, id, Err(COMMAND_NO_CTL.to_string().into()));
        };
        // A path with no folder is refused as one whose folder could be written. lazymkvctl itself is judged as
        // find_tool judges a program file (review round 1 of pull request 3, V2, R15), but only when it is a file:
        // WinHost calls a path it cannot read writable (W17), and a missing lazymkvctl stays the spawn's refusal
        // (Ruling T3-22-b). A protected folder lets no non-elevated process add one between this check and the spawn.
        let host = self.parts.host.as_ref();
        if ctl.parent().is_none_or(|folder| host.user_writable(folder)) || (ctl.is_file() && host.user_writable(&ctl)) {
            return self.reply(client, id, Err(COMMAND_WRITABLE.to_string().into()));
        }
        if let Err(refusal) = self.command_words(&words) {
            return self.reply(client, id, Err(refusal));
        }
        // `child_words` accepted the words, so they name a job the owner holds, or are `retune --jobs`.
        let Some(job_id) = command_job(&words) else {
            return self.retune_jobs(client, id, words);
        };
        let Some(job) = self.jobs.get(&job_id) else {
            return self.reply(client, id, Err(COMMAND_FORMS.to_string().into()));
        };
        let work = CommandRefetch {
            job_dir: self.store.job_dir(&job.record.id),
            plan: job.record.plan.clone(),
            lookups: Arc::clone(&job.lookups),
            http: Arc::clone(&self.parts.http),
            token: self.parts.secrets.get("tmdb_token"),
            today: self.parts.host.local_date(),
            store: Arc::clone(&self.store),
        };
        self.command = Some(RunningCommand { client, id, kill: None });
        spawn_command_refetch(work, client, id, words, self.sender.clone());
    }

    /// `retune --jobs` (design part 9.5; G3, call 25): `child_words` accepted it, so the engine's settings hold a
    /// `tuning_root`; every job the owner holds goes to `spawn_retune_refetch` with its refetch, which lists
    /// `<tuning_root>\recordings` on its own thread, and the command runs with no child until its
    /// `Msg::CommandRefetched`. Def: T5-22. Use: T5-22.
    fn retune_jobs(&mut self, client: u64, id: Option<u64>, words: Vec<String>) {
        let root = self.store.settings().0.tuning_root.unwrap_or_default();
        let jobs: Vec<(String, CommandRefetch)> = self
            .jobs
            .iter()
            .map(|(job_id, job)| {
                let work = CommandRefetch {
                    job_dir: self.store.job_dir(job_id),
                    plan: job.record.plan.clone(),
                    lookups: Arc::clone(&job.lookups),
                    http: Arc::clone(&self.parts.http),
                    token: self.parts.secrets.get("tmdb_token"),
                    today: self.parts.host.local_date(),
                    store: Arc::clone(&self.store),
                };
                (job_id.clone(), work)
            })
            .collect();
        let work = RetuneRefetch {
            recordings: Path::new(&root).join(RECORDINGS),
            jobs,
            http: Arc::clone(&self.parts.http),
            token: self.parts.secrets.get("tmdb_token"),
            today: self.parts.host.local_date(),
        };
        self.command = Some(RunningCommand { client, id, kill: None });
        spawn_retune_refetch(work, client, id, words, self.sender.clone());
    }

    /// `child_words` over the jobs the owner holds, each with its own settings' `tuning_root` for decide's `--text`
    /// (given only to the titles whose step 10 ran), and the engine's `tuning_root` for `retune --jobs` (design part
    /// 9.5; ENG-19; T5-R14).
    fn command_words(&self, words: &[String]) -> Result<Vec<String>, Refusal> {
        let (settings, _) = self.store.settings();
        let job = |job_id: &str| {
            let job = self.jobs.get(job_id)?;
            let keys: Vec<String> = job.record.titles.iter().map(|title| title.key.clone()).collect();
            // Pull request 7's notes, call 9: step 10 ran for a title whose subtitle reading left its summary.
            let folder = self.store.job_dir(job_id);
            let text_keys: Vec<String> =
                keys.iter().filter(|key| folder.join(key).join(READING).join("summary.json").is_file()).cloned().collect();
            let dataset_done = job.record.tuning_copy == Some(TuningCopy::Done);
            let tuning_root = job.settings.tuning_root.clone();
            Some(CommandJob { folder, keys, text_keys, dataset_done, tuning_root })
        };
        child_words(words, &job, settings.tuning_root.as_deref())
    }

    /// The relay's refetch ended (design part 9.5; Ruling T4-R9; K15). One for a command that no longer runs (its
    /// client left, or a stop answered it) is dropped. Err ends the command with no child and no job transition: the
    /// client gets the stderr line `lazymkvctl: <reason>` and the reply `{"exit_code": 3}`. Before either, each of
    /// `warnings` (an orphan's refetch, call 25) goes to the client as the stderr line `lazymkvctl: <warning>`, with
    /// the command's `id`. Ok checks the words again with `child_words`, as the flags follow the files as they now
    /// stand (a refusal is the reply), and starts the child through `ProcessGuard::spawn`, which only creates the
    /// process (Ruling T3-22-e), at below-normal priority with no extra environment (S43), keeps its kill handle, and
    /// hands it to the relay thread, whose `Msg::CommandDone` replies (`on_message`). Def: T4-9 (`warnings`: T5-22). Use: T4-9, T5-22.
    fn on_command_refetched(
        &mut self,
        client: u64,
        id: Option<u64>,
        words: Vec<String>,
        refetched: Result<(), String>,
        warnings: Vec<String>,
    ) {
        let waiting = self.command.as_ref().is_some_and(|command| {
            command.client == client && command.id == id && command.kill.is_none()
        });
        if !waiting {
            return;
        }
        for warning in warnings {
            let push = Push::CommandOutput { stream: OutputStream::Stderr, line: format!("lazymkvctl: {warning}") };
            self.parts.clients.send(client, push_line(&push, id));
        }
        // Design part 7.5: a refetch changed the job folder, so its recordings are refreshed.
        if refetched.is_ok() {
            if let Some(job) = command_job(&words) {
                self.request_refresh(&job);
            }
        }
        if let Err(reason) = refetched {
            let push = Push::CommandOutput { stream: OutputStream::Stderr, line: format!("lazymkvctl: {reason}") };
            self.parts.clients.send(client, push_line(&push, id));
            self.command = None;
            return self.reply(client, id, Ok(json!({ "exit_code": STALE_EXIT })));
        }
        let args = match self.command_words(&words) {
            Ok(args) => args,
            Err(refusal) => {
                self.command = None;
                return self.reply(client, id, Err(refusal));
            }
        };
        let Some(ctl) = self.parts.ctl.clone() else {
            self.command = None;
            return self.reply(client, id, Err(COMMAND_NO_CTL.to_string().into()));
        };
        let spawn = Spawn { program: ctl, args, below_normal: true, ..Spawn::default() };
        match self.parts.env.processes.spawn(&spawn) {
            Err(error) => {
                self.command = None;
                self.reply(client, id, Err(not_started(&error).into()));
            }
            Ok(child) => {
                self.command = Some(RunningCommand { client, id, kill: Some(child.killer()) });
                let clients = Arc::clone(&self.parts.clients);
                self.threads.push(spawn_relay(child, client, id, clients, self.sender.clone()));
            }
        }
    }

    /// Ends the running command when `client` runs it, as its client left (Ruling T3-22-c): a child is killed, and the
    /// relay then reports its end; a command still fetching its stale copies, with no child, simply ends, and its
    /// `Msg::CommandRefetched` is dropped. A kill that fails is logged.
    fn kill_command_of(&mut self, client: u64) {
        match self.command.as_ref().filter(|command| command.client == client) {
            Some(command) if command.kill.is_none() => self.command = None,
            Some(command) => self.kill_command(command),
            None => {}
        }
    }

    /// Kills `command`'s child, when it has one; a kill that fails is logged (engine.log).
    fn kill_command(&self, command: &RunningCommand) {
        let Some(kill) = &command.kill else {
            return;
        };
        if let Err(error) = kill.kill() {
            self.store.log(&format!("the command's lazymkvctl could not be killed: {error}"));
        }
    }

    /// `settings_set` (design part 9.4, ENG-19): the settings in force with `changes` (`Settings::changed`). An
    /// unreadable result is refused with its error, one with problems or a key that has left section 14 with
    /// `settings_set refused: <n> problems` and the problems; then nothing changes. With none of these, a folder in one
    /// of lazymkv's own or around one is refused in the same way (SP-R6). Otherwise settings.json is written,
    /// the slot takes the new `file_phase_concurrency`, the reply carries the new settings, and every disc already in a
    /// drive is an arrival, but one whose drive record says it was handled (L1, L1a). A disc that waited for something
    /// that is settled now is listed no more, so the clients hear of that and of the changed settings in one `overview`
    /// (the what-to-keep design, part 8); its walk then says whether it waits for something else. Each job keeps its
    /// own settings (`take_missing_folder` is the one exception). A settings.json that cannot be read is refused with
    /// `settings_set refused: 1 problems` and the store's `settings.json` problem, and is left as it is: nothing is
    /// merged or written, the slot keeps its capacity and no disc becomes an arrival (review round 1, V13; design part
    /// 7.4: reported, never overwritten). The owner fixes or removes the file by hand; an absent file is the defaults.
    fn settings_set(&mut self, client: u64, id: Option<u64>, changes: Map<String, Value>) {
        let current = match self.store.settings_file() {
            Ok((current, _)) => current,
            Err(unreadable) => {
                let line = reply_error(id, &settings_refused(1).into(), &[unreadable]);
                return self.parts.clients.send(client, line);
            }
        };
        let changed = current.changed(changes).and_then(|settings| {
            let problems = own_folder_problems(&settings, self.store.own());
            if problems.is_empty() { Ok(settings) } else { Err(ChangeRefused::Problems(problems)) }
        });
        let line = match changed {
            Err(ChangeRefused::Unreadable(error)) => error_line(id, &error),
            Err(ChangeRefused::Problems(problems)) => {
                reply_error(id, &settings_refused(problems.len()).into(), &problems)
            }
            Ok(settings) => match self.store.write_settings(&settings) {
                Err(error) => error_line(id, &format!("settings.json could not be written: {error}")),
                Ok(()) => {
                    self.slots.set_capacity(settings.file_phase_concurrency as usize);
                    // Nobody may go on by it, but it moves the times of the jobs in line.
                    self.paces.due = true;
                    let result = serde_json::to_value(&settings).unwrap_or(Value::Null);
                    self.parts.clients.send(client, reply_ok(id, result));
                    for slot in self.drives.values_mut() {
                        slot.waits.take_if(|waits| !still_waits_for(&waits.reason, &settings));
                    }
                    self.grant_next();
                    self.present_discs_arrive(&settings);
                    self.tell_news();
                    self.mark_overview();
                    return;
                }
            },
        };
        self.parts.clients.send(client, line);
    }

    /// Design part 9.4's arrival rule after a `settings_set`: each drive with a disc in, not ejecting and not queued
    /// already, gets a new arrival number and a fingerprint walk at once; its result is routed as a fresh insertion
    /// unless the drive record holds its fingerprint with `handled` true (`on_arrival`, L1a).
    fn present_discs_arrive(&mut self, settings: &Settings) {
        let ready = Duration::from_secs(u64::from(settings.drive_ready_timeout_s));
        let present: Vec<(String, PathBuf)> = self
            .drives
            .iter()
            .filter(|(drive, slot)| !slot.ejecting && !self.token.queued_arrival(drive))
            .filter_map(|(drive, slot)| slot.root.clone().map(|root| (drive.clone(), root)))
            .collect();
        for (drive, root) in present {
            let slot = self.drive(&drive);
            slot.number += 1;
            let number = slot.number;
            self.rescans.insert((drive.clone(), number));
            let (host, sender) = (Arc::clone(&self.parts.host), self.sender.clone());
            spawn_arrival(drive, root, number, Duration::ZERO, ready, host, sender);
        }
    }

    /// `secret_set` (design part 9.4, S77; Ruling W12): a name `is_secret_name` takes is stored through `SecretStore`,
    /// a share name's value only when `share_credential` reads it as a user name and a password on two lines, and a
    /// share name joins the names the snapshot lists, and a webhook name's value only when `webhook_target` reads it
    /// (Ruling T4-R15); the value is never echoed or logged. One that the store refuses with 1312 is answered with the
    /// command that stores it: `lazymkvctl share-login` for a share's login (OR-3), `store-secret` for any other.
    fn secret_set(&mut self, name: &str, value: &str) -> Result<Value, String> {
        if !is_secret_name(name) {
            return Err(not_a_secret(name));
        }
        if WEBHOOK_SECRETS.contains(&name) && webhook_target(value).is_none() {
            return Err(format!("{name} could not be stored: {WEBHOOK_VALUE_SHAPE}"));
        }
        if !SECRET_NAMES.contains(&name) {
            share_credential(value).map_err(|shape| format!("{name} could not be stored: {shape}"))?;
        }
        self.parts.secrets.set(name, value).map_err(|error| {
            // OR-3: after a restart or a sign-out the elevated half of the mini PC's logon cannot store an entry
            // (Windows error 1312) but reads one by name, so it is stored from a prompt that is not elevated.
            match name.strip_prefix("share:") {
                _ if !error.contains("(os error 1312)") => format!("{name} could not be stored: {error}"),
                Some(share) => format!(
                    "{name} could not be stored: {error}; an elevated program cannot store a login in this Windows \
                     session: run lazymkvctl share-login {share} in a Command Prompt that is not elevated"
                ),
                None => format!(
                    "{name} could not be stored: {error}; an elevated program cannot store it in this Windows \
                     session: run lazymkvctl store-secret {name} in a Command Prompt that is not elevated"
                ),
            }
        })?;
        if !SECRET_NAMES.contains(&name) {
            self.share_secrets.insert(name.to_string());
        }
        self.mark_overview();
        Ok(Value::Null)
    }

    /// `secret_unset` (T35-R27): a name `is_secret_name` takes is removed through `SecretStore`, which is Ok when
    /// nothing was stored; a share name leaves the names the snapshot lists. It handles the name only.
    fn secret_unset(&mut self, name: &str) -> Result<Value, String> {
        if !is_secret_name(name) {
            return Err(not_a_secret(name));
        }
        self.parts.secrets.remove(name).map_err(|error| format!("{name} could not be removed: {error}"))?;
        self.share_secrets.remove(name);
        self.mark_overview();
        Ok(Value::Null)
    }

    /// `secret_stored`: a helper program with ordinary rights has stored the secret `name` (the desktop app's design,
    /// part 9.9), so the overview lists it as set, as after `secret_set`. A webhook's address is looked at as
    /// `secret_set` looks at it, and no answer holds the value. Def: the desktop app's engine part, task 12. Use: the
    /// same.
    fn secret_stored(&mut self, name: &str) -> Result<Value, String> {
        if !is_secret_name(name) {
            return Err(not_a_secret(name));
        }
        let Some(value) = self.parts.secrets.get(name) else {
            return Err(format!("nothing is stored under the name {name}"));
        };
        if WEBHOOK_SECRETS.contains(&name) && webhook_target(&value).is_none() {
            return Err(format!("{name} is stored, but {WEBHOOK_VALUE_SHAPE}"));
        }
        if !SECRET_NAMES.contains(&name) {
            self.share_secrets.insert(name.to_string());
        }
        self.mark_overview();
        Ok(Value::Null)
    }

    /// `retry` (design part 9.4, L3, S81). A failed job gets Retry: through the token's queue when its failed step is a
    /// disc-phase step, through the slot's queue otherwise. A job that waits for its disc
    /// (`Job::failed_with_its_disc_out`) is refused with that sentence, and nothing of it changes (PU5-R12). A waiting
    /// job's condition is checked again: a lookup round in AwaitingLookup, NetworkRetry in AwaitingNetwork, and a
    /// re-check (`CheckEnv::recheck`) for the others, whose reply waits for it. Every other state is refused.
    fn retry(&mut self, client: u64, id: Option<u64>, job_id: &str) {
        let Some(job) = self.jobs.get(job_id) else {
            return self.reply(client, id, Err(no_job(job_id)));
        };
        let state = job.record.state.clone();
        match &state {
            State::Failed { .. } if job.failed_with_its_disc_out() => {
                self.reply(client, id, Err(waits_for_its_disc(job_id).into()))
            }
            State::Failed { from, .. } if reduce(&state, &Event::Retry).is_ok() => {
                if from.is_disc_phase() {
                    self.deliver(job_id, Event::Retry);
                } else {
                    self.wait_for_slot(job_id, Event::Retry);
                }
                self.reply(client, id, Ok(Value::Null));
            }
            State::AwaitingLookup { .. } => {
                if !self.rounds_running.contains(job_id) {
                    self.start_round(job_id);
                    self.retry_rounds.insert(job_id.to_string());
                }
                self.reply(client, id, Ok(Value::Null));
            }
            State::AwaitingNetwork { .. } => {
                self.deliver(job_id, Event::NetworkRetry);
                self.reply(client, id, Ok(Value::Null));
            }
            waiting if waiting.is_waiting() => self.queue_check(client, id, CheckWork::Recheck(job_id.to_string())),
            other => self.reply(client, id, Err(no_retry(job_id, other).into())),
        }
    }

    /// Delivers `event`, a Retry, a waiting state's return, or an approval or Retry the slot granted, to `id` (design
    /// part 5.4, way (d), L3). An event into a state that `needs_token`, a disc-phase state or Extracting (T36-R16),
    /// needs the disc phase's token: while another job holds it, it waits in the token's queue (once per job); with
    /// the token, a job whose disc is in no drive runs no disc-phase action (`without_disc`), and an event into
    /// Extracting is fed, as an extraction reads the copy, not the disc. A Retry whose job waits for its disc by now
    /// (`Job::failed_with_its_disc_out`: the disc was taken out while the Retry waited in the queue) is dropped:
    /// job.log gets the sentence that refuses a `retry`, the job stays as it is, and the token goes to what waits next
    /// (PU5-R12). Any other event is fed at once. A job that holds a place in the slot only for this event (`placed`)
    /// gives it back when the event is at last refused or its transition cannot be persisted: it leaves the slot,
    /// job.log gets the line `grant_next` writes for such an event (`<event> left the slot's queue: it is <state>`, or
    /// `<event> was not delivered: its transition could not be persisted`), and the slot is granted again, so no place
    /// is held with nothing left to free it. Changed: phase 3 pull request 6, Task 11; PU5-T7.
    fn deliver(&mut self, id: &str, event: Event) {
        let Some(job) = self.jobs.get(id) else {
            self.placed.remove(id);
            return;
        };
        let tag = event_tag(&event);
        let new = match reduce(&job.record.state, &event) {
            Ok((new, _)) => new,
            Err(rejected) => {
                let state = rejected.state.as_str();
                self.store.job_log(id, &format!("rejected {tag} in {state}"));
                return self.give_place_back(id, &format!("{tag} left the slot's queue: it is {state}"));
            }
        };
        if !needs_token(&new) {
            self.feed(id, event, None);
            return;
        }
        if !self.token.take(id) {
            if !self.token.queued_job(id) {
                let waiting = match event {
                    Event::Retry => Waiting::Retry(id.to_string()),
                    other => Waiting::Return(id.to_string(), other),
                };
                self.token.wait(waiting);
                if self.jobs.get(id).is_some_and(|job| self.waits_its_turn(job)) {
                    self.publish(id);
                }
            }
            return;
        }
        if event == Event::Retry && job.failed_with_its_disc_out() {
            self.store.job_log(id, &waits_for_its_disc(id));
            return self.give_back(id);
        }
        if new.is_disc_phase() && job.disc.is_none() {
            return self.without_disc(id, event);
        }
        if self.feed(id, event, None) != Fed::Persisted {
            self.give_place_back(id, &format!("{tag} was not delivered: its transition could not be persisted"));
        }
        self.placed.remove(id);
    }

    /// The place `id` holds in the slot only for an event `deliver` could not deliver (`placed`, T36-R16): it leaves
    /// the slot, job.log gets `line`, and the slot is granted again. Nothing is done for a job that holds no such
    /// place, a waiting job's included, which keeps its place through the wait, nor during a stop. Def: phase 3 pull
    /// request 6, Task 11.
    fn give_place_back(&mut self, id: &str, line: &str) {
        if !self.placed.remove(id) || self.stopping {
            return;
        }
        self.slots.leave(id);
        self.store.job_log(id, line);
        // An answer that waited is gone, and its job is held as before (RF-R5). A Retry's job has failed.
        if self.jobs.get(id).is_some_and(|job| matches!(job.record.state, State::NeedsReview { .. })) {
            self.publish(id);
        }
        self.grant_next();
    }

    /// A Retry or return delivered while the job's disc is in no drive (design part 5.4): its transition is persisted
    /// with only its notifications performed, then MediaRemoved is fed, whose WaitForDisc frees the token. The Retry of
    /// a job that failed on a read error never comes here, since `deliver` drops it (PU5-R12).
    fn without_disc(&mut self, id: &str, event: Event) {
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        let Ok((new, actions)) = reduce(&job.record.state, &event) else {
            return;
        };
        let Some(transition) = self.persist_transition(id, Some(event), new, actions, None) else {
            return;
        };
        self.notify_only(id, &transition.actions);
        self.publish(id);
        self.feed(id, Event::MediaRemoved, None);
    }

    /// Queues `id` for the file-phase slot with `event`, a Retry of a file-phase failure or an approval, fed when the
    /// slot is free for it (design part 5.7); the job then holds the slot.
    fn wait_for_slot(&mut self, id: &str, event: Event) {
        // T36-R16: a job granted its place for an event that waits for the token already waits; a second Retry adds
        // nothing. An approval is refused before it comes here (`already_answered`), by `on_request`, or by
        // `take_approval` when TMDb was asked for it.
        if self.placed.contains(id) {
            return;
        }
        self.slot_events.insert(id.to_string(), event);
        self.slots.join(id);
        self.paces.due = true;
        self.grant_next();
        // RF-R5: no transition tells the clients that an answer was taken and waits.
        if self.waits_with_answer(id) {
            self.publish(id);
        }
    }

    /// `cancel` (design part 9.4, R-A7, S78): refused for a job with no running step, naming its state, and for a
    /// CheckSpace or Eject. The running step is the worker of the job's current generation, or one an earlier `cancel`
    /// is stopping; a stale step left by a removal is not one. Otherwise the step's CancelToken is raised, the job's
    /// generation bumped so the step's own result is stale, its struggling mark cleared (T35-R12), and the `ok` waits
    /// until the step has ended and its failure is persisted (`on_step_done`).
    fn cancel(&mut self, client: u64, id: Option<u64>, job_id: &str) {
        let Some(job) = self.jobs.get_mut(job_id) else {
            return self.reply(client, id, Err(no_job(job_id)));
        };
        let generation = job.generation;
        let live = self.workers.iter().position(|worker| worker.job == job_id && worker.generation == generation);
        let stopping = || self.workers.iter().position(|worker| worker.job == job_id && worker.cancelled.is_some());
        let at = live.or_else(stopping);
        let Some(worker) = at.map(|at| &mut self.workers[at]) else {
            let refusal = no_running_step(job_id, &job.record.state);
            return self.reply(client, id, Err(refusal.into()));
        };
        let tag = main_tag(&worker.tags);
        if tag == "CheckSpace" || tag == "Eject" {
            return self.reply(client, id, Err(not_cancellable(job_id, &tag).into()));
        }
        match &mut worker.cancelled {
            Some(cancelled) => cancelled.replies.push((client, id)),
            None => {
                let event = cancel_event(&tag, &job.record.state);
                worker.cancelled = Some(Cancelled { event, replies: vec![(client, id)] });
                worker.cancel.cancel();
                job.generation += 1;
            }
        }
        self.unmark(job_id);
    }

    /// `discard` (phase 3 design, part 6.8): refused, in this order, for a job the owner does not hold (`no_job`), for
    /// a `stamp` of a sheet that is no longer the job's (`check_stamp`, RF-R3), for a job with a step running, the
    /// worker of its current generation or one a `cancel` is stopping, as `cancel` finds it (`discard_running`, which
    /// names `cancel`), and for a job whose state the reducer does not discard (`no_discard`: only a held, a failed or
    /// a waiting job). Otherwise ReviewDiscarded is fed through `feed`, so Discarded is persisted before anything else
    /// happens, and the reply is `ok` once it is; its DeleteJobData is answered on this thread (`delete_job_data`). A
    /// transition that could not be persisted is answered with `discard_not_persisted` and the job keeps its state.
    /// Def: P3-T10. Use: P3-T15, P3-T16.
    ///
    /// With `remember` (phase 4 design, parts 8.4 and 12; T43-R17, T43-R18) a job that is not held is refused with
    /// `not_held_to_remember`, after the first three refusals. Otherwise the file `Remembered { fingerprint, tmdb,
    /// titles: [] }` replaces the disc's remembered file before anything else happens, with no TMDb request, and a
    /// write that fails refuses the discard with its error: the job stays held and nothing of it is deleted. Since the
    /// file is written first, a transition that is then not persisted (`discard_not_persisted`, or a stop between the
    /// two) leaves the job held with the disc's remembered file already replaced by the identity alone; a retry writes
    /// the same file, and a later filing of the disc replaces it again. Changed: phase 4 pull request 3, Task 8.
    fn discard(
        &mut self,
        job_id: &str,
        remember: Option<TmdbIdentity>,
        stamp: Option<&str>,
    ) -> Result<Value, Refusal> {
        let job = self.jobs.get(job_id).ok_or_else(|| no_job(job_id))?;
        self.check_stamp(job_id, stamp)?;
        let generation = job.generation;
        let running =
            |worker: &Worker| worker.job == job_id && (worker.generation == generation || worker.cancelled.is_some());
        if self.workers.iter().any(running) {
            return Err(discard_running(job_id));
        }
        if remember.is_some() && !matches!(job.record.state, State::NeedsReview { .. }) {
            return Err(not_held_to_remember(job_id, &job.record.state));
        }
        if reduce(&job.record.state, &Event::ReviewDiscarded).is_err() {
            return Err(no_discard(job_id, &job.record.state));
        }
        if let Some(tmdb) = remember {
            let fingerprint = job.record.fingerprint.clone();
            if fingerprint.is_empty() {
                return Err(no_identity_to_remember(job_id));
            }
            let remembered = Remembered { fingerprint, tmdb, titles: Vec::new(), by: None, keep: None };
            self.store.write_remembered(&remembered).map_err(|error| error.to_string())?;
        }
        match self.feed(job_id, Event::ReviewDiscarded, None) {
            Fed::Persisted => Ok(Value::Null),
            Fed::NotPersisted | Fed::Rejected => Err(discard_not_persisted(job_id)),
        }
    }

    /// DeleteJobData (phase 3 design, part 6.8), on the owner thread with no share read: the discarded job leaves the
    /// disc-phase token's queue (`DiscToken::forget`), the show record its sheet fetched (`sheet_records`), the pending
    /// slot events and `placed`, so no queued Retry, return or approval of it is delivered later; its space promises
    /// are released; and a cleanup pass, which deletes its staging folder and partial files, starts at once
    /// (`cleanup_for_discard`). Its place in the file-phase slot, held or queued, is freed by `file_slot`, which the
    /// transition's `commit` runs next: Discarded leaves the slot (`SlotQueue::after`) and the slot is granted again. A
    /// pending dataset copy was dropped in the transition's own write (`persist_transition`). Def: P3-T10. Use: P3-T15,
    /// P3-T16. Changed: phase 4 pull request 3, Task 7.
    fn delete_job_data(&mut self, id: &str) {
        self.token.forget(id);
        self.sheet_records.remove(id);
        self.slot_events.remove(id);
        self.placed.remove(id);
        self.refile_saves.remove(id);
        self.rounds_done.remove(id);
        {
            let mut promises = lock(&self.parts.promises);
            promises.release(id, PromisedStep::Rip);
            promises.release(id, PromisedStep::Remux);
        }
        self.sessions_at_a_discard(id);
        self.cleanup_for_discard();
    }

    /// The season sessions of a job that leaves the gate towards filing (phase 4 design, part 7.3; T42-R6, T42-R8):
    /// `sessions_in_force` of the plan the job's persisted record holds, for its disc, with the job's book's TMDb
    /// record when that is the plan's show's (the book locked only to copy it). A film plan only releases the disc.
    /// A job with no plan or no fingerprint writes nothing. Def: phase 4 pull request 2, Task 8. Use:
    /// `persist_transition`.
    fn sessions_at_the_gate(&self, id: &str) {
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        let Some(plan) = job.record.plan.clone() else {
            return;
        };
        let fingerprint = job.record.fingerprint.clone();
        if fingerprint.is_empty() {
            return;
        }
        let show = plan.identity.tmdb.filter(|tmdb| tmdb.kind == TmdbKind::Tv);
        let record = {
            let book = lock(&job.lookups);
            book.answers.record.as_ref().filter(|record| Some(record.identity) == show).cloned()
        };
        let change = |stored: &[SeasonSession]| sessions_in_force(&plan, &fingerprint, stored, record.as_ref());
        let Some(after) = self.change_sessions(id, &fingerprint, &change) else {
            return;
        };
        for session in &after.sessions {
            let held: Vec<u32> = session
                .assigned
                .iter()
                .filter(|entry| entry.fingerprint == fingerprint)
                .map(|entry| entry.episode)
                .collect();
            if !held.is_empty() {
                let line = format!("sessions: {} holds this disc's {}", session_id(session), episode_numbers_text(&held));
                self.store.job_log(id, &line);
            }
        }
    }

    /// The release of a discarded job's disc (phase 4 design, part 7.3; T42-R9, T42-E21): `tv::release` of the stored
    /// sessions, or, when another job of the same disc with a TV plan has passed the gate and is on its way to filing
    /// or filed (`past_the_gate`), `sessions_in_force` of the plan of the newest such job by (`created_unix`, `id`),
    /// with no record, so its episodes stay assigned. job.log gets sentence 13's second form when an entry of the disc
    /// was released. Def: phase 4 pull request 2, Task 8. Use: `delete_job_data`.
    fn sessions_at_a_discard(&self, id: &str) {
        let Some(job) = self.jobs.get(id) else {
            return;
        };
        let fingerprint = job.record.fingerprint.clone();
        if fingerprint.is_empty() {
            return;
        }
        let filed = self
            .jobs
            .values()
            .filter(|other| other.record.id != id && other.record.fingerprint == fingerprint)
            .filter(|other| past_the_gate(&other.record.state))
            .filter(|other| other.record.plan.as_ref().is_some_and(|plan| plan.kind == Kind::Tv))
            .max_by(|a, b| (a.record.created_unix, &a.record.id).cmp(&(b.record.created_unix, &b.record.id)))
            .and_then(|other| other.record.plan.clone());
        let change = |stored: &[SeasonSession]| match &filed {
            Some(plan) => sessions_in_force(plan, &fingerprint, stored, None),
            None => tv::release(stored, &fingerprint),
        };
        if self.change_sessions(id, &fingerprint, &change).is_some_and(|after| after.released) {
            self.store.job_log(id, "sessions: this disc's episodes were released");
        }
    }

    /// `Store::update_sessions` with `change`, which must not call the store, for the job `id` of the disc
    /// `fingerprint`. A session is advice only (Z4-2): an Err is sentence 12 in job.log and engine.log, once for each
    /// session the change would write or delete (`*` when the folder could not be listed), and the job goes on. None
    /// when the change left every session as it was, or failed; then nothing more is logged. Def: phase 4 pull
    /// request 2, Task 8. Use: `sessions_at_the_gate`, `sessions_at_a_discard`.
    fn change_sessions(
        &self,
        id: &str,
        fingerprint: &str,
        change: &dyn Fn(&[SeasonSession]) -> Vec<SeasonSession>,
    ) -> Option<SessionsChanged> {
        let seen: RefCell<(Vec<String>, bool)> = RefCell::default();
        let watched = |stored: &[SeasonSession]| {
            let after = change(stored);
            *seen.borrow_mut() = (changed_ids(stored, &after), released_any(stored, &after, fingerprint));
            after
        };
        let result = self.store.update_sessions(&watched);
        let (changed, released) = seen.take();
        match result {
            Ok(_) if changed.is_empty() => None,
            Ok(sessions) => Some(SessionsChanged { sessions, released }),
            Err(error) => {
                let ids = if changed.is_empty() { vec!["*".to_string()] } else { changed };
                for session in ids {
                    let line = format!("sessions: {session} could not be written: {error}");
                    self.store.job_log(id, &line);
                    self.store.log(&line);
                }
                None
            }
        }
    }

    /// `sessions` (phase 4 design, part 12; T42-R12): `session_rows` of the stored sessions and the owner's jobs. The
    /// data folder is local, so it is read here. Def: phase 4 pull request 2, Task 9.
    fn sessions(&self) -> Result<Value, String> {
        Ok(session_rows(&self.store.sessions(), &self.records()))
    }

    /// `session_action` (phase 4 design, parts 7.3 and 12; T42-R13). An action other than `close` or `forget` is
    /// refused with sentence 9 before the ID is looked at. `close` closes the stored session whose file is named
    /// `<id>.json`, and `forget` deletes that file whether it reads or not (`Store::forget_session`, which checks the
    /// ID's form): no path is built from the request's text. An ID that is no such session is refused with sentence 8.
    /// Neither action touches a job: a session is advice only (Z4-2). Def: phase 4 pull request 2, Task 9.
    fn session_action(&mut self, id: &str, action: &str) -> Result<Value, String> {
        match action {
            "close" => {
                let file = format!("{id}.json");
                if !self.store.sessions().sessions.iter().any(|session| session.file_name() == file) {
                    return Err(no_session(id));
                }
                let close = |stored: &[SeasonSession]| {
                    let mut after = stored.to_vec();
                    after.iter_mut().filter(|session| session.file_name() == file).for_each(tv::close);
                    after
                };
                match self.store.update_sessions(&close) {
                    Ok(_) => Ok(Value::Null),
                    Err(error) => {
                        let line = format!("sessions: {id} could not be written: {error}");
                        self.store.log(&line);
                        Err(line)
                    }
                }
            }
            "forget" => match self.store.forget_session(id) {
                Ok(true) => Ok(Value::Null),
                Ok(false) => Err(no_session(id)),
                Err(error) => {
                    self.store.log(&format!("sessions: {id} could not be forgotten: {error}"));
                    Err(error)
                }
            },
            other => Err(session_action_unknown(other)),
        }
    }

    /// `folders` (LF-R14): `folder_rows` of folders.json under the current settings. The data folder is local, so it is
    /// read here. Err is the file's path and what is wrong with it.
    fn folders(&self) -> Result<Value, String> {
        Ok(folder_rows(&self.store.folders()?.folders, &self.store.settings().0))
    }

    /// `folder_action` (LF-R14). An action other than `forget` is refused before the ID is looked at. `forget` removes
    /// the entry with this ID, also one that `folders` leaves out, and touches no file in the library and no job. No
    /// path is built from the request's text, so an ID of any other form is one that no entry has.
    fn folder_action(&mut self, id: &str, action: &str) -> Result<Value, String> {
        if action != "forget" {
            return Err(folder_action_unknown(action));
        }
        let mut forgotten = false;
        let written = self.store.update_folders(|entries| {
            let before = entries.len();
            entries.retain(|entry| entry.id() != id);
            forgotten = entries.len() < before;
        });
        match written {
            Ok(()) if forgotten => Ok(Value::Null),
            Ok(()) => Err(no_folder(id)),
            Err(error) => {
                self.store.log(&format!("folders: {error}"));
                Err(error.to_string())
            }
        }
    }

    /// `rip_again` (design part 9.4): RipAgain for a job past its disc phase, which arms it; refused otherwise.
    fn rip_again(&mut self, job_id: &str) -> Result<Value, Refusal> {
        let job = self.jobs.get(job_id).ok_or_else(|| no_job(job_id))?;
        if reduce(&job.record.state, &Event::RipAgain).is_err() {
            return Err(no_rip_again(job_id, &job.record.state));
        }
        self.feed(job_id, Event::RipAgain, None);
        Ok(Value::Null)
    }

    /// `review_action` (design part 9.4, P25, S82; phase 3 design, parts 6.4 to 6.6; rulings T32-R1, T34-R11;
    /// phase 4 design, part 8.6): `approve` here, `refinalise` in `refinalise` (`on_request`, which first refuses the
    /// stamp of a sheet that is no longer the job's, `check_stamp`, and then a job whose approval waits for TMDb or for
    /// the token, `already_answered`), any other action refused (`not_a_review_action`). The
    /// checks run on the owner thread (`approval`). An approval with nothing in it, of a job that was asked nothing,
    /// waits for the slot at once and is answered `ok`. An approval whose answers need a record that is not in hand
    /// (`record_source`: the identity's record, or a season the answers name, T43-R13) waits in `answering` while
    /// `spawn_fetch` asks TMDb on a thread of its own, kept in `reviews`, which a stop does not wait for; the request
    /// is answered when the fetch ends (`identity_fetched`). Any other approval is taken at once (`take_approval`),
    /// with the record of the job's last sheet when that is the one it needs. Def: T26, P3-T8. Use: P3-T12, P3-T14,
    /// P3-T16. Changed: phase 3 pull request 4, Task 11; phase 4 pull request 3, Task 7.
    fn review_action(
        &mut self,
        client: u64,
        id: Option<u64>,
        job_id: &str,
        action: &str,
        given: Given<'_>,
    ) {
        let answer = match self.approval(job_id, action, given) {
            Err(refusal) => Err(refusal),
            Ok(None) => Ok(Value::Null),
            Ok(Some(pending)) => match self.record_source(job_id, &pending.answers) {
                Some(RecordSource::Fetch(identity, seasons)) => {
                    return self.fetch_identity(client, id, job_id, identity, seasons, pending);
                }
                Some(RecordSource::Held(held)) => self.take_approval(job_id, pending, Some(*held)),
                Some(RecordSource::Saved) | None => self.take_approval(job_id, pending, None),
            },
        };
        self.reply(client, id, answer);
    }

    /// An approval's checks on the owner thread, in this order, before anything is asked or written: the action
    /// (`not_a_review_action`); a job the owner does not hold (`no_job`); a job not held at the disposition gate or
    /// after its copy (`not_held`); the answers read strictly and the labels read (`read_answers`). What the user named
    /// is read only for a job whose own settings have the answers on what to keep. With no answers, no labels (each
    /// absent, null or empty) and nothing named, `check`'s refusal of no answer is given (`left_as_it_stands`: on a
    /// show's sheet with an episode still waiting for a number, sentence 24, T43-R12). Then, when such a job's document
    /// asked about an item, or a reason is about tracks (`review_store::ask_about_tracks`), the approval is Some with
    /// what was asked, to be taken and recorded (the what-to-keep design, plan 3, KP3-R9); otherwise it waits for the
    /// slot with `ReviewApproved`, default overrides and the job's summary's review reasons, without those
    /// `approved_with` takes out when the saved answers name another film or show than the plan's (PU-1, PU-2; a
    /// `review.json` that does not read is refused), no file is written, as in phase 2, and the answer is None. Any
    /// other approval is checked against the job's review document built for the answers' identity and season with the
    /// record in hand (`review_answers`, `doc_facts`; design part 8.6), and a labels file that does not read is
    /// refused; then the approval is Some, to be taken. A job held after its copy is held too (T36-R10): right after
    /// the hold, a label is refused with sentence 15; then the answers are read as above and checked by
    /// `review_doc::check` against the job's document built, as at the gate, for the answers' identity and season with
    /// the record in hand: a film's copy sheet, or a show's (T44-R16), whose episode answers are checked as on the
    /// show's sheet at the gate (T44-R20). It refuses no title answer (sentence 11), a track answer (sentence 15),
    /// answers that want no title (sentence 12) and every refusal of a title answer, and the approval is Some, with no
    /// label entry. After this, as at the gate, `review_action` asks `record_source` where the record the answers need
    /// comes from: a film's identity is fetched each time, but for the job's own film whose record its lookup book
    /// holds (RF-E40), and a show's when its record is not in hand. The answers kept are named for every title by
    /// `take_approval` (`named_answers`): every title they do not name is not wanted (T44-R19). Def: phase 3 pull
    /// request 4, Task 11 (from `review_action`, T26, P3-T8). Changed: phase 3 pull request 6, Task 9; phase 4 pull
    /// request 3, Task 7; phase 4 pull request 4, Task 8; phase 4b, Tasks 5 and 8b.
    fn approval(
        &mut self,
        job_id: &str,
        action: &str,
        given: Given<'_>,
    ) -> Result<Option<PendingApproval>, Refusal> {
        if action != "approve" {
            return Err(not_a_review_action(action).into());
        }
        let job = self.jobs.get(job_id).ok_or_else(|| no_job(job_id))?;
        let after_copy = match job.record.state {
            State::NeedsReview { held: Held::DispositionGate } => false,
            State::NeedsReview { held: Held::AfterCopy } => true,
            _ => return Err(not_held(job_id, &job.record.state)),
        };
        // T36-R10: no title is extracted yet at a hold after the copy, so a label is refused before anything else.
        if after_copy && !is_empty_value(given.labels) {
            let about = first_labelled(job.record.plan.as_ref(), given.labels);
            return Err(Refusal { about, ..review_doc::tracks_after_copy(job_id) });
        }
        let reasons = job_summary(&job.record).review_reasons;
        let record = job.record.clone();
        let stamp = given.stamp.map(str::to_string);
        let (answers, labels) = read_answers(given.overrides, given.labels)?;
        let job_dir = self.store.job_dir(job_id);
        let facts = self.doc_facts(job_id, answered_with(&answers), None).ok_or_else(|| no_job(job_id))?;
        if after_copy {
            // `check` refuses no title answer (sentence 11), a track answer (15) and answers that want no title (12).
            let doc = local_doc(&record, &job_dir, &facts)?;
            review_doc::check(&doc, &answers)?;
            let (asked, named) = asked_and_named(&doc, &facts.settings, given.named)?;
            let time_unix = self.parts.host.now_unix();
            let entries = Vec::new();
            return Ok(Some(PendingApproval { answers, entries, asked, named, reasons, time_unix, after_copy, stamp }));
        }
        let recorded = has_answers_on_what_to_keep(&facts.settings);
        let named_nothing = given.named.is_empty() || !recorded;
        let time_unix = self.parts.host.now_unix();
        let (doc, entries) = if answers.is_empty() && labels.is_empty() && named_nothing {
            // `check`'s refusal of no answer: sentence 24 while an episode waits for a number.
            let doc = left_as_it_stands(&self.store, &record, &job_dir, &facts)?;
            let about_tracks = review_store::ask_about_tracks(&reasons);
            let asked = |doc: &ReviewDoc| recorded && (about_tracks || !review_doc::asked_items(doc).is_empty());
            let Some(doc) = doc.filter(asked) else {
                let saved = review_store::saved(&job_dir)?;
                self.take_missing_folder(job_id, saved.identity)?;
                let approved_reasons = approved_with(planned_film(&record), &saved, &reasons);
                self.wait_for_slot(job_id, Event::ReviewApproved { overrides: Overrides::default(), approved_reasons });
                return Ok(None);
            };
            (doc, Vec::new())
        } else {
            review_answers(&record, &job_dir, &facts, &answers, &labels, time_unix)?
        };
        let (asked, named) = asked_and_named(&doc, &facts.settings, given.named)?;
        // A labels file that does not read is refused before TMDb is asked or anything is written.
        review_store::read_labels(&job_dir)?;
        Ok(Some(PendingApproval { answers, entries, asked, named, reasons, time_unix, after_copy, stamp }))
    }

    /// An approval whose answers need a record that is not in hand waits in `answering` while `spawn_fetch` fetches the
    /// identity's record and `seasons`, dated today, on a thread of its own (ruling T34-R11, T43-R13); its end comes
    /// back as `Msg::IdentityFetched`. Def: phase 3 pull request 4, Task 11. Changed: phase 4 pull request 3, Task 7.
    fn fetch_identity(
        &mut self,
        client: u64,
        id: Option<u64>,
        job_id: &str,
        identity: TmdbIdentity,
        seasons: Seasons,
        pending: PendingApproval,
    ) {
        if let Err(busy) = self.review_room() {
            return self.reply(client, id, Err(busy));
        }
        self.answering.insert(job_id.to_string(), pending);
        let sender = self.sender.clone();
        let job = job_id.to_string();
        let reply = move |fetched: Result<Fetched, Refusal>| {
            let _ = sender.send(Msg::IdentityFetched { client, id, job, fetched });
        };
        let (http, token) = (Arc::clone(&self.parts.http), self.parts.secrets.get("tmdb_token"));
        let today = self.parts.host.local_date();
        self.reviews.push(spawn_fetch(http, token, identity, seasons, today, reply));
    }

    /// `Msg::IdentityFetched` (ruling T34-R11, T43-R13): the waiting approval is taken out of `answering` and the
    /// request answered. A fetch that was refused (sentence 18, or 27 for a season) refuses the request and nothing is
    /// saved; a fetched record is taken with the approval (`take_approval`). Def: phase 3 pull request 4, Task 11.
    /// Changed: phase 4 pull request 3, Task 7.
    fn identity_fetched(&mut self, client: u64, id: Option<u64>, job_id: &str, fetched: Result<Fetched, Refusal>) {
        let answer = match (self.answering.remove(job_id), fetched) {
            (None, _) => Err(no_job(job_id)),
            (Some(_), Err(refusal)) => Err(refusal),
            (Some(pending), Ok(fetched)) => self.take_approval(job_id, pending, Some(fetched)),
        };
        self.reply(client, id, answer);
    }

    /// `answers` as they are saved (phase 4 design, part 8.6; T43-R11): checked again against the job's document built
    /// for their identity and season with `tmdb` (a record fetched for them) or the record in hand, then named for
    /// every title (`review_doc::naming_every_title`): on a show's sheet, every ripped title they leave out takes the
    /// line the sheet shows; at a hold after the copy, a film's or a show's, every title they leave out is not wanted
    /// (T36-R9, T44-R19). On a film's sheet held at the gate, or filed, they are kept as given, since `check` refuses
    /// answers that leave out one of its titles. Err is `local_doc`'s or `check_after`'s refusal: a title is not to be
    /// left without sound by these answers and those of an approval before them together. Every request that carries
    /// title answers is saved through it: an approval (`take_approval`) and a re-filing (`refile_kept`, F1). Def: phase
    /// 4 pull request 3, Task 7 (from phase 3 pull request 6, Task 9's `approval`). Changed: phase 4 pull request 4,
    /// Task 8 (words only).
    fn named_answers(&self, job_id: &str, answers: Overrides, tmdb: Option<TmdbRecord>) -> Result<Overrides, Refusal> {
        let job = self.jobs.get(job_id).ok_or_else(|| no_job(job_id))?;
        let facts = self.doc_facts(job_id, answered_with(&answers), tmdb).ok_or_else(|| no_job(job_id))?;
        let job_dir = self.store.job_dir(job_id);
        let doc = local_doc(&job.record, &job_dir, &facts)?;
        review_doc::check_after(&doc, &answers_before(&job.record, &job_dir, &facts.settings)?, &answers)?;
        Ok(review_doc::naming_every_title(&doc, answers))
    }

    /// An approval taken (phase 3 design, part 6.4; ruling T34-R11; phase 4 design, part 8.6). Everything that can
    /// still refuse runs first: a job the owner no longer holds (`no_job`), an approval of a sheet that is no longer
    /// the job's (`check_stamp`, RF-R3: while TMDb was asked an earlier answer went on, or the job was discarded), one
    /// of a job whose earlier answer got its place in the slot meanwhile and waits for the token (`already_answered`,
    /// RF-E22, as `on_request` refuses it: the stamp is the same, and that answer is the one the job goes on with), a
    /// job no longer held as it was (`not_held`: one that was discarded or went on, when the approval has no stamp), a
    /// labels file that does not read, and the answers checked again and named for every title with the record they
    /// need (`named_answers`), so an approval that answers one title of a show's sheet files every wanted title. Then
    /// the job takes the library folder it began without, at either hold (`take_missing_folder`, which can refuse too).
    /// Then a record to save (`fetched`: one TMDb was asked for now, or the one the job's last sheet fetched) is saved,
    /// its files and its lines in `lookup-status.txt` written and the job's lookup book made again from the job folder
    /// (`take_record`, T34-E22), and the job's sheet record is dropped; then the review is recorded in `review.json`
    /// with what was asked and what the user named, also when there is no answer beside them (`review_store::record`),
    /// the labels appended to `review-labels.json`, and the job waits for the slot with `ReviewApproved`, the merged
    /// answers and the approved reasons: those the sheet showed, without those `approved_with` takes out when the
    /// merged answers name another film or show (PU-1, PU-2), while `review.json` keeps all of them. A write that fails
    /// refuses the request. One window stays (the notes' known limits): when `review.json` cannot be written after the
    /// record's files were, those files name an identity the plan does not until an identity is answered again. An
    /// approval after the copy needs the job still held after its copy, reads no labels file, appends no label, and its
    /// ReviewApproved carries no approved reason (T36-R10), so a decision that still has a reason is held at the gate.
    /// Def: phase 3 pull request 4, Task 11 (from `review_action`, T26, P3-T8). Changed: phase 3 pull request 6, Task
    /// 9; phase 4 pull request 3, Task 7; phase 4b, Task 5; the review page's answers, task 2.
    fn take_approval(
        &mut self,
        job_id: &str,
        pending: PendingApproval,
        fetched: Option<Fetched>,
    ) -> Result<Value, Refusal> {
        let job = self.jobs.get(job_id).ok_or_else(|| no_job(job_id))?;
        self.check_stamp(job_id, pending.stamp.as_deref())?;
        if self.placed.contains(job_id) {
            return Err(already_answered(job_id));
        }
        let held = if pending.after_copy { Held::AfterCopy } else { Held::DispositionGate };
        if job.record.state != (State::NeedsReview { held }) {
            return Err(not_held(job_id, &job.record.state));
        }
        let lookups = Arc::clone(&job.lookups);
        let planned = planned_film(&job.record);
        let job_dir = self.store.job_dir(job_id);
        if !pending.after_copy {
            review_store::read_labels(&job_dir)?;
        }
        let PendingApproval { answers, entries, asked, named, reasons, time_unix, after_copy, stamp: _ } = pending;
        let answers = self.named_answers(job_id, answers, fetched.as_ref().map(|fetched| fetched.record.clone()))?;
        let saved = review_store::saved(&job_dir)?;
        self.take_missing_folder(job_id, answers.identity.or(saved.identity))?;
        if let Some(fetched) = &fetched {
            take_record(&job_dir, fetched, &lookups, &self.parts.host.local_date())?;
        }
        self.sheet_records.remove(job_id);
        let reviewed = Reviewed { time_unix, action: "approve".to_string(), reasons: reasons.clone(), asked, named };
        let file = review_store::record(&job_dir, &answers, reviewed)?;
        if !entries.is_empty() {
            review_store::append_labels(&job_dir, &entries)?;
        }
        // T36-R10: an approval after the copy approves no reason, so a decision that still has one is held at the gate.
        let approved_reasons =
            if after_copy { Vec::new() } else { approved_with(planned, &file.overrides, &reasons) };
        self.wait_for_slot(job_id, Event::ReviewApproved { overrides: file.overrides, approved_reasons });
        Ok(Value::Null)
    }

    /// `refinalise` (phase 3 design, parts 7, 11; rulings T33-R1 to T33-R3, T33-R15), on the owner thread with no share
    /// read, refused in this order: a job the owner does not hold (`no_job`); a job that is not Filed (`not_filed`); a
    /// job whose rip is being checked for a re-filing or that is queued for the slot with ReFinalise
    /// (`already_refiling`); a job whose rip was deleted early to make room for another job (`rip_deleted_early`,
    /// sentence 3, naming the day of its record's `rip_deleted_unix` even once its retention has ended too: T35-R24,
    /// ruling T35-E16); a job whose retention has ended, the cleanup's own test (`retention_ended`, `rip_deleted`);
    /// answers read as `approve` reads them (`read_answers`, a season answer refused); no answer and no
    /// label, also when something is named (`kept_or_discarded`'s sentence 19 for a job that can only be kept or
    /// discarded, T34-R10, else `nothing_to_refile`); answers or labels that do not fit the filed job's document
    /// (`review_answers`, a TV identity refused with sentence 17), or a named word that does not (`asked_and_named`);
    /// and a labels file that does not read. Then the re-filing is kept in `refiles` and its rip is checked on a thread
    /// of its own, kept in `reviews`, which a stop does not wait for: by `spawn_check`, or, when the answers hold an
    /// identity that has to be fetched (`record_source`), by the worker of `spawn_fetch`, which fetches the film's
    /// record first and checks the rip (`checked_rip`) only when the fetch succeeded (ruling T34-R11). Either asks also
    /// for the rip of an extra that the answers make a main title (`named_main`). The request is answered when the
    /// worker ends (`refile_checked`).
    /// Nothing is written before the file-phase slot is granted to the job (`save_refile`, ruling T33-E19): the fetched
    /// record waits in the pending re-filing. The reasons are the filed job's summary's, which its filed decision
    /// approved; `refile_kept` takes the reasons about lengths out of what is approved when another film or show is
    /// named (`approved_with`, PU-1, PU-2). Def: T33-12. Changed: phase 3 pull request 4, Task 11.
    fn refinalise(
        &mut self,
        client: u64,
        id: Option<u64>,
        job_id: &str,
        given: Given<'_>,
    ) {
        let now = self.parts.host.now_unix();
        let checked = self.refile_answers(job_id, given, now);
        let (pending, context) = match checked {
            Ok(checked) => checked,
            Err(refusal) => return self.reply(client, id, Err(refusal)),
        };
        if let Err(busy) = self.review_room() {
            return self.reply(client, id, Err(busy));
        }
        let source = self.record_source(job_id, &pending.answers);
        let main = named_main(&pending.answers);
        self.refiles.insert(job_id.to_string(), pending);
        let sender = self.sender.clone();
        let job = job_id.to_string();
        let shares = Arc::clone(&self.parts.shares);
        let (identity, seasons) = match source {
            Some(RecordSource::Fetch(identity, seasons)) => (identity, seasons),
            other => {
                let held = match other {
                    Some(RecordSource::Held(held)) => Some(*held),
                    _ => None,
                };
                let reply = move |rip: RipState| {
                    let _ = sender.send(Msg::RefileChecked { client, id, job, checked: Ok((rip, held)) });
                };
                return self.reviews.push(spawn_check(context, main, shares, now, reply));
            }
        };
        let reply = move |fetched: Result<Fetched, Refusal>| {
            let checked = fetched.map(|fetched| (checked_rip(&context, &main, shares.as_ref(), now), Some(fetched)));
            let _ = sender.send(Msg::RefileChecked { client, id, job, checked });
        };
        let (http, token) = (Arc::clone(&self.parts.http), self.parts.secrets.get("tmdb_token"));
        let today = self.parts.host.local_date();
        self.reviews.push(spawn_fetch(http, token, identity, seasons, today, reply));
    }

    /// `refinalise`'s refusals on the owner thread, in its order, else the pending re-filing and the job's context for
    /// its check: no such job, not Filed, already being filed again, then a rip deleted early to make room
    /// (`rip_deleted_early`, sentence 3), which comes before a retention that has ended (`rip_deleted`) and names its
    /// own day even when both hold (T35-R24, ruling T35-E16), then the answers. Def: T33-12. Changed: T35-4, T35-13.
    fn refile_answers(
        &self,
        job_id: &str,
        given: Given<'_>,
        now: u64,
    ) -> Result<(PendingRefile, JobContext), Refusal> {
        let job = self.jobs.get(job_id).ok_or_else(|| no_job(job_id))?;
        if job.record.state != State::Filed {
            return Err(not_filed(job_id, &job.record.state));
        }
        if self.refiling(job_id) {
            return Err(already_refiling(job_id));
        }
        // A rip deleted early says its own day, even once the retention has ended too (T35-R24).
        if let Some(on_unix) = job.record.rip_deleted_unix {
            return Err(rip_deleted_early(job_id, on_unix));
        }
        if let Some(until) = retention_ended(&job.record, job.settings.retention_days, now) {
            return Err(rip_deleted(job_id, until));
        }
        let (answers, labels) = read_answers(given.overrides, given.labels)?;
        let job_dir = self.store.job_dir(job_id);
        let facts = self.doc_facts(job_id, answered_with(&answers), None).ok_or_else(|| no_job(job_id))?;
        if answers.is_empty() && labels.is_empty() {
            // `check`'s refusal of no answer, which refuses nothing on a filed job's document now.
            kept_or_discarded(&self.store, &job.record, &job_dir, &facts)?;
            return Err(nothing_to_refile(job_id));
        }
        let (doc, entries) = review_answers(&job.record, &job_dir, &facts, &answers, &labels, now)?;
        // Nothing is asked of a filed job.
        let (_, named) = asked_and_named(&doc, &facts.settings, given.named)?;
        // A labels file that does not read is refused before anything is checked or written.
        review_store::read_labels(&job_dir)?;
        let reasons = job_summary(&job.record).review_reasons;
        let context = self.context(job_id).ok_or_else(|| no_job(job_id))?;
        Ok((PendingRefile { answers, entries, named, reasons, time_unix: now, fetched: None }, context))
    }

    /// `Msg::RefileChecked` (rulings T33-R3, T33-R15): the pending re-filing is taken and the request answered. A job
    /// the owner no longer holds gets `no_job`, one that is no longer Filed `not_filed`; a record fetch that was
    /// refused gives its refusal (sentence 18, ruling T34-R11); a staging share that did not answer gives
    /// `rip_unchecked`, a rip past its retention `rip_deleted`, a rip deleted early to make room `rip_deleted_early`
    /// (T35-R24) and a title folder with no ripped file `rip_missing`, and nothing is written. With the rip kept, the
    /// answers are checked again and named for every title with the record they need (`named_answers`, as an approval's
    /// are: finding F1 of phase 4's acceptance), whose refusal refuses the request; then they, the labels, the
    /// reasons, the time and the fetched record are kept in `refile_saves`, the job waits for the file-phase
    /// slot with ReFinalise (`wait_for_slot`) and the answer is `ok`. ReFinalise approves the reasons without those
    /// `approved_with` takes out when the answers, merged with the saved ones as the grant will merge them, name
    /// another film or show; a `review.json` that does not read refuses the request. Nothing is written yet: the grant
    /// saves them (`save_refile`, ruling T33-E19), in the same code path whether the slot is free at once or granted
    /// later.
    /// Def: T33-12. Changed: phase 3 pull request 4, Task 11; T35-4; F1; phase 4b, Task 5.
    fn refile_checked(
        &mut self,
        client: u64,
        id: Option<u64>,
        job_id: &str,
        checked: Result<(RipState, Option<Fetched>), Refusal>,
    ) {
        let answer = self.refile_kept(job_id, checked);
        self.reply(client, id, answer);
    }

    /// `refile_checked`'s answer, the re-filing queued when it is Ok. Def: T33-12. Changed: phase 3 pull request 4,
    /// Task 11.
    fn refile_kept(
        &mut self,
        job_id: &str,
        checked: Result<(RipState, Option<Fetched>), Refusal>,
    ) -> Result<Value, Refusal> {
        let pending = self.refiles.remove(job_id);
        let job = self.jobs.get(job_id).ok_or_else(|| no_job(job_id))?;
        let mut pending = pending.ok_or_else(|| no_job(job_id))?;
        if job.record.state != State::Filed {
            return Err(not_filed(job_id, &job.record.state));
        }
        let (rip, fetched) = checked?;
        match rip {
            RipState::Unanswered(why) => return Err(rip_unchecked(job_id, &why)),
            RipState::Gone { kept_until_unix: Some(until), .. } => return Err(rip_deleted(job_id, until)),
            RipState::Gone { folder, kept_until_unix: None } => return Err(rip_missing(job_id, &folder)),
            RipState::DeletedEarly { on_unix } => return Err(rip_deleted_early(job_id, on_unix)),
            RipState::Kept => {}
        }
        // F1: a show's titles that the answers leave out are named as they stand, as `take_approval` names them; the
        // plan is made again from review.json, which must then name every title.
        pending.answers = self.named_answers(job_id, pending.answers, fetched.as_ref().map(|held| held.record.clone()))?;
        pending.fetched = fetched;
        let merged = review_store::saved(&self.store.job_dir(job_id))?.merged(&pending.answers);
        let approved_reasons = approved_with(planned_film(&job.record), &merged, &pending.reasons);
        self.refile_saves.insert(job_id.to_string(), pending);
        self.wait_for_slot(job_id, Event::ReFinalise { approved_reasons });
        Ok(Value::Null)
    }

    /// An accepted `refinalise` saved at its grant, just before ReFinalise is fed (ruling T33-E19): an identity's
    /// fetched record first, its two files and its line in `lookup-status.txt`, the job's lookup book then made again
    /// from the job folder (`take_record`, ruling T34-R11, T34-E22), and the job's sheet record dropped in any case
    /// (T43-R14), then its labels appended to `review-labels.json`, then its review recorded in `review.json` with the
    /// action `refinalise`, the filed decision's reasons and what the user named (`review_store::record`). Every file
    /// is in the engine's local job folder. Def: T33-E19. Changed: phase 3 pull request 4, Task 11; phase 4 pull
    /// request 3, Task 7.
    fn save_refile(&mut self, id: &str, pending: PendingRefile) -> Result<(), String> {
        let job_dir = self.store.job_dir(id);
        let PendingRefile { answers, entries, named, reasons, time_unix, fetched } = pending;
        if let Some(fetched) = &fetched {
            let job = self.jobs.get(id).ok_or_else(|| no_job(id).message)?;
            take_record(&job_dir, fetched, &job.lookups, &self.parts.host.local_date())?;
        }
        // The re-filing is taken, so the job's sheet record is dropped whether or not one was saved (T43-R14).
        self.sheet_records.remove(id);
        if !entries.is_empty() {
            review_store::append_labels(&job_dir, &entries)?;
        }
        let reviewed = Reviewed { time_unix, action: "refinalise".to_string(), reasons, asked: Vec::new(), named };
        review_store::record(&job_dir, &answers, reviewed)?;
        Ok(())
    }

    /// The re-filing of `id`, whose answers `save_refile` could not save, leaves the slot's queue, and job.log says so.
    fn refile_not_saved(&mut self, id: &str, error: &str) {
        self.slots.leave(id);
        self.store.job_log(id, &format!("refinalise: {error}; the job stays as it is filed"));
        // RF-R5: no answer waits any more.
        self.publish(id);
    }

    /// A forced shutdown drops every re-filing that waits for the slot, with its unsaved answers (ruling T33-E19): it
    /// leaves the queue and `refile_saves`, so nothing of it is saved or fed. Def: T33-E19.
    fn drop_queued_refiles(&mut self) {
        for id in std::mem::take(&mut self.refile_saves).into_keys() {
            self.slot_events.remove(&id);
            self.slots.leave(&id);
            self.publish(&id);
        }
    }

    /// Whether `id` is being filed again before its ReFinalise is delivered (ruling T33-R15): its rip is being checked
    /// (`refiles`), or it waits for the file-phase slot with ReFinalise and its unsaved answers (`refile_saves`).
    /// Def: T33-12.
    fn refiling(&self, id: &str) -> bool {
        self.refiles.contains_key(id) || matches!(self.slot_events.get(id), Some(Event::ReFinalise { .. }))
    }

    /// `Msg::RoomAsk` (design part 9.5; T35-R22 to T35-R24), on the owner thread with no share read: the job whose rip
    /// may go to make room for `for_job` on `volume`, its record marked first. A job may give its rip when it is not
    /// `for_job`, its name is shaped like a job ID, it is `Filed` with a filing day, the staging root of its own
    /// settings is set and on `volume` (`ShareConnector::volume`, which reads no share), its dataset copy is not
    /// pending and does not run, it is not being filed again (`refiling`), its rip did not go early before, and its
    /// retention has not ended (the cleanup's own test, `retention_ended`, at one `now`; ruling T35-E24: such a rip is
    /// the cleanup pass's, and is most often gone already). The oldest filing goes first; of two filed in one second,
    /// the lower job ID. Nothing is granted once the engine's stop flag is raised. The owner then claims `ask`
    /// (`Ask::claim`) and grants nothing when the asker gave up. Its record gets `rip_deleted_unix` and `updated_unix`
    /// now and is written (`Store::write_record`) before anything else; then it becomes the job's record and is
    /// published, engine.log gets sentence 18, and the grant names the job and its staging root. A record that cannot
    /// be written grants nothing: engine.log gets `<id>: state.json could not be written for the early deletion:
    /// <error>`, the record stays as it was and the answer is None (T35-R23). Before it picks a job it looks at the
    /// hold of `volume` (ruling T35-E32; the owner's rulings OR-1 and OR-3, the asker's `free` is the free room of its
    /// short check). While the volume is held (`room_held`) the answer is None. After a grant the volume's
    /// `unfinished` is the job, which stays until its asker reports on the deletion with the reading of its next
    /// check (`room_done`), a pass finds the rip gone (`rips_gone`), or the job is gone or no longer `Filed` with its
    /// mark (`room_held`); so no other asker is granted in between. An asker that gave up and a record that could not
    /// be written set no hold. A hold on one volume says nothing of another. Def: T35-13. Use: T35-13.
    /// Changed: T35-E32.
    fn room_for(&mut self, for_job: &str, volume: &str, free: u64, ask: &Ask) -> Option<RoomGrant> {
        if self.drive_stop.load(Ordering::SeqCst) {
            return None;
        }
        if self.room_held(volume, free) {
            return None;
        }
        let shares = self.parts.shares.as_ref();
        let now = self.parts.host.now_unix();
        let (id, staging_root) = self
            .jobs
            .values()
            .filter(|job| {
                let (record, id) = (&job.record, job.record.id.as_str());
                id != for_job
                    && job_id_shaped(id)
                    && record.state == State::Filed
                    && record.filed_unix.is_some()
                    && record.rip_deleted_unix.is_none()
                    && record.tuning_copy != Some(TuningCopy::Pending)
                    && !self.copies.contains(id)
                    && !self.refiling(id)
                    && retention_ended(record, job.settings.retention_days, now).is_none()
            })
            .filter_map(|job| {
                let root = configured_root(job.settings.staging_root.as_deref())?;
                (volume_of(shares, root) == volume).then(|| (job.record.filed_unix, job.record.id.clone(), root))
            })
            .min()
            .map(|(_, id, root)| (id, root.to_string()))?;
        if !ask.claim() {
            return None;
        }
        let mut record = self.jobs.get(&id)?.record.clone();
        record.rip_deleted_unix = Some(now);
        record.updated_unix = now;
        if let Err(error) = self.store.write_record(&record) {
            self.store.log(&format!("{id}: state.json could not be written for the early deletion: {error}"));
            return None;
        }
        lock(&self.shown).insert(id.clone(), record.clone());
        if let Some(job) = self.jobs.get_mut(&id) {
            job.record = record;
        }
        self.publish(&id);
        self.store.log(&deleted_early(&id, for_job));
        self.room_holds.entry(volume.to_string()).or_default().unfinished = Some(id.clone());
        Some(RoomGrant { job: id, staging_root })
    }

    /// Whether `volume` is held for an ask that read `free` (ruling T35-E32): its `unfinished` job is still `Filed`
    /// with `rip_deleted_unix` set, or its `floor` is not below `free`. A fact that ended is cleared, and an entry with
    /// neither is removed. An ask whose reading was taken before another asker's deletion can pass a floor set after
    /// it: the window is the time between a check and its ask. Def: T35-E32. Use: `room_for`.
    fn room_held(&mut self, volume: &str, free: u64) -> bool {
        room_held_in(&mut self.room_holds, &self.jobs, volume, free)
    }

    /// `Msg::RoomDone` (ruling T35-E32): the one report of `job`'s deletion, made with the next check's reading.
    /// `unfinished` is cleared when it is `job`, never another job; `NoGain { free }` raises the volume's floor to
    /// `free` when that is higher than the floor there is. Def: T35-E32. Use: T35-E32.
    fn room_done(&mut self, volume: String, job: &str, end: RoomEnd) {
        let hold = self.room_holds.entry(volume.clone()).or_default();
        hold.done(job, end);
        if *hold == RoomHold::default() {
            self.room_holds.remove(&volume);
        }
    }

    /// `Msg::RipsGone` (ruling T35-E32): each volume's `unfinished` that is one of `jobs` ends, since a pass found that
    /// job's rip gone; floors stay. A waiting job's check after the pass asks again. Def: T35-E32. Use: T35-E32.
    fn rips_gone(&mut self, jobs: &[String]) {
        for hold in self.room_holds.values_mut() {
            hold.rips_gone(jobs);
        }
        self.room_holds.retain(|_, hold| *hold != RoomHold::default());
    }

    /// Queues a self-test or a re-check; they run one at a time, each on its own thread (design part 4.4).
    fn queue_check(&mut self, client: u64, id: Option<u64>, work: CheckWork) {
        self.checks.push_back(PendingCheck { client, id, work });
        self.start_check();
    }

    /// Queues a value that is tried or a folder that is made before the self-tests and re-checks that wait, since
    /// somebody waits for its answer in front of a form, and after the others of its kind. Def: the desktop app's
    /// engine part, task 12. Use: the same.
    fn queue_value(&mut self, client: u64, id: Option<u64>, work: CheckWork) {
        let tried = |check: &&PendingCheck| matches!(check.work, CheckWork::Value { .. } | CheckWork::Folder(_));
        let ahead = self.checks.iter().take_while(tried).count();
        self.checks.insert(ahead, PendingCheck { client, id, work });
        self.start_check();
    }

    /// Whether a `makemkvcon` runs for a job: a RunScan or RipTitle worker, whose listing is part of it (design part
    /// 3.7, S80).
    fn makemkv_busy(&self) -> bool {
        self.workers.iter().any(Worker::runs_makemkv)
    }

    /// Whether `work` runs the MakeMKV check's drive listing: a self-test with a row that needs it, or the re-check of
    /// a job in AwaitingMakeMkv or in AwaitingTool returning to the disc phase or an extraction (Ruling S81).
    fn lists_drives(&self, work: &CheckWork) -> bool {
        let job = match work {
            CheckWork::Selftest { names } => return rows_list_drives(names),
            CheckWork::Value { .. } | CheckWork::Folder(_) | CheckWork::Folders { .. } => return false,
            CheckWork::Recheck(job) | CheckWork::Timed(job) => job,
        };
        match self.jobs.get(job).map(|job| &job.record.state) {
            Some(State::AwaitingMakeMkv { .. }) => true,
            Some(State::AwaitingTool { return_to }) => {
                return_to.is_disc_phase() || matches!(**return_to, State::Extracting)
            }
            _ => false,
        }
    }

    /// Starts the next queued check on its own thread, unless one runs: a self-test over the engine's settings, or a
    /// re-check of the job with its own settings; its end comes back as `Msg::Checked`. A check that lists the drives
    /// takes the disc-phase token for its MakeMKV check, so no step runs a `makemkvcon` beside it; while a job holds
    /// the token, or a `makemkvcon` runs for a job, it takes nothing and its MakeMKV check reports the last one marked
    /// busy (Ruling R26.c1, design part 3.7, S79). A self-test frees the token once its MakeMKV check has ended
    /// (`Msg::CheckListed`); a re-check, when it ends. Any other check takes no token, so no disc waits for it. The
    /// check gets a CancelToken of its own (design part 5.3).
    fn start_check(&mut self) {
        if self.checking || self.quiet.is_some() {
            return;
        }
        let Some(PendingCheck { client, id, work }) = self.checks.pop_front() else {
            return;
        };
        let busy = self.lists_drives(&work) && (self.makemkv_busy() || !self.token.take(CHECK_HOLDER));
        let cancel = CancelToken::default();
        let env = CheckEnv { cancel: cancel.clone(), ..self.parts.env.clone() };
        let run: Box<dyn FnOnce() -> CheckOutcome + Send> = match work {
            CheckWork::Selftest { names } => {
                let (settings, last) = (self.store.settings().0, self.selftest.clone());
                let sender = self.sender.clone();
                Box::new(move || {
                    let listed = move || {
                        let _ = sender.send(Msg::CheckListed);
                    };
                    let selftest = env.selftest(&settings, busy, &listed, &names, &last);
                    CheckOutcome::Selftest { names, selftest }
                })
            }
            CheckWork::Recheck(job) => {
                let Some(input) = self.recheck_input(&job) else {
                    self.release_check_token();
                    self.reply(client, id, Err(no_job(&job)));
                    return self.start_check();
                };
                let promises = Arc::clone(&self.parts.promises);
                Box::new(move || {
                    let event = env.recheck(&input, busy, &promises, true);
                    CheckOutcome::Recheck { job, event }
                })
            }
            // T35-R18: the re-check for a job that still waits in one of the four states; it answers no client. A job
            // that waits for MakeMKV goes on only after a change, not as after a `retry` (`CheckEnv::recheck`).
            CheckWork::Timed(job) => {
                let waits = self.jobs.get(&job).is_some_and(|held| wait_check_minutes(&held.record.state).is_some());
                let Some(input) = self.recheck_input(&job).filter(|_| waits) else {
                    self.release_check_token();
                    return self.start_check();
                };
                let promises = Arc::clone(&self.parts.promises);
                // A panic is caught here, with the job, so its next timer is still armed (`timed_checked`).
                Box::new(move || {
                    let checked = panic::catch_unwind(AssertUnwindSafe(|| env.recheck(&input, busy, &promises, false)));
                    CheckOutcome::Timed { job, event: checked.map_err(|payload| panic_text(&*payload)) }
                })
            }
            // `caught`, not the catch below: a panic's text can hold the value.
            CheckWork::Value { name, value } => {
                let settings = self.store.settings().0;
                Box::new(move || CheckOutcome::Tried(caught(&name, || env.check_value(&settings, &name, &value))))
            }
            CheckWork::Folder(path) => {
                Box::new(move || CheckOutcome::Tried(caught(MADE_FOLDER, || env.make_folder(&path))))
            }
            CheckWork::Folders { second } => {
                let (settings, last) = (self.store.settings().0, self.selftest.clone());
                let mut folders = set_folders(&settings);
                if second {
                    let closed = std::mem::take(&mut self.closed_folders);
                    folders.retain(|(name, _)| closed.contains(name));
                }
                let names: Vec<String> = folders.iter().map(|(name, _)| name.clone()).collect();
                // A self-test of no named row would be one of all.
                if names.is_empty() {
                    return self.start_check();
                }
                Box::new(move || {
                    let selftest = env.selftest(&settings, busy, &|| (), &names, &last);
                    CheckOutcome::Folders { second, folders, selftest }
                })
            }
        };
        self.checking = true;
        self.check_cancel = Some(cancel);
        let sender = self.sender.clone();
        self.threads.push(thread::spawn(move || {
            let outcome = panic::catch_unwind(AssertUnwindSafe(run))
                .unwrap_or_else(|payload| CheckOutcome::Panicked(panic_text(&*payload)));
            let _ = sender.send(Msg::Checked { client, id, outcome });
        }));
    }

    /// What a re-check of the job `job` reads: its record, its own settings and its folder. None when there is no such
    /// job.
    fn recheck_input(&self, job: &str) -> Option<RecheckJob> {
        let held = self.jobs.get(job)?;
        Some(RecheckJob {
            record: held.record.clone(),
            settings: held.settings.clone(),
            job_dir: self.store.job_dir(job),
        })
    }

    /// Queues a timed check of `id` (T35-R18) unless one is queued for it already.
    fn queue_timed(&mut self, id: &str) {
        let queued = self.checks.iter().any(|check| matches!(&check.work, CheckWork::Timed(job) if job == id));
        if !queued {
            self.queue_check(NO_CLIENT, None, CheckWork::Timed(id.to_string()));
        }
    }

    /// A check ended (design part 9.4, S78, S81). The disc-phase token it may still hold is freed first. A self-test
    /// becomes the last one, is pushed to every client as `selftest_result`, then answers its request with itself, and
    /// after one that made MakeMKV's rows every AwaitingTool job whose re-check passes gets ToolFound. A re-check's
    /// event is delivered, then its `retry` gets `ok`. A timed check answers no client (`timed_checked`). A value that
    /// was tried and a folder that was made answer their request with their row, and nobody else hears of them. A look
    /// at the folders after the start becomes the last self-test as one that a client asked for does, and answers no
    /// client (`folders_looked_at`). The next check starts.
    fn on_checked(&mut self, client: u64, id: Option<u64>, outcome: CheckOutcome) {
        self.checking = false;
        self.check_cancel = None;
        self.release_check_token();
        match outcome {
            CheckOutcome::Selftest { names, selftest } => {
                self.keep_selftest(&selftest);
                self.reply(client, id, Ok(serde_json::to_value(&selftest).unwrap_or(Value::Null)));
                if rows_ask_makemkv(&names) {
                    self.deliver_tool_found(&selftest);
                }
            }
            CheckOutcome::Recheck { job, event } => {
                if let Some(event) = event {
                    self.deliver(&job, event);
                }
                self.reply(client, id, Ok(Value::Null));
            }
            CheckOutcome::Timed { job, event } => self.timed_checked(&job, event),
            CheckOutcome::Tried(answer) => {
                if let Err(text) = &answer {
                    self.store.log(text);
                }
                let answer = answer.map(|row| serde_json::to_value(row).unwrap_or(Value::Null));
                self.reply(client, id, answer.map_err(Refusal::from));
            }
            CheckOutcome::Folders { second, folders, selftest } => {
                self.keep_selftest(&selftest);
                self.folders_looked_at(second, folders);
            }
            CheckOutcome::Panicked(text) => {
                self.store.log(&format!("a check panicked: {text}"));
                self.reply(client, id, Err(format!("the check panicked: {text}").into()));
            }
        }
        if !self.stopping {
            self.start_check();
        }
    }

    /// Makes `selftest` the last one and tells every client, as `selftest_result` and in the next overview.
    fn keep_selftest(&mut self, selftest: &SelfTest) {
        self.selftest = selftest.clone();
        self.parts.clients.broadcast(&push_line(&Push::SelftestResult(selftest.clone()), None));
        self.mark_overview();
    }

    /// A look at `folders` after the start ended, and its rows are in the last self-test (EP-R24). When one of them is
    /// closed, the first look has a second one follow after `SECOND_LOOK_MINUTES`, and the second sends the one message
    /// about all that are closed still, without one that was changed meanwhile. There is no third. Def: the desktop
    /// app's engine part, task 13. Use: the same.
    fn folders_looked_at(&mut self, second: bool, mut folders: Vec<(String, String)>) {
        if second {
            let set = set_folders(&self.store.settings().0);
            folders.retain(|folder| set.contains(folder));
        }
        let row = |(name, _): &(String, String)| self.selftest.checks.iter().find(|row| row.name == *name);
        let rows: Vec<SelfTestCheck> =
            folders.iter().filter_map(row).filter(|row| folder_closed(row)).cloned().collect();
        if rows.is_empty() {
            return;
        }
        let folders: Vec<String> = rows.iter().map(|row| row.name.clone()).collect();
        if !second {
            self.closed_folders = folders;
            let sender = self.sender.clone();
            self.parts.timers.start(
                SECOND_LOOK_MINUTES,
                Box::new(move || {
                    let _ = sender.send(Msg::FoldersAgain);
                }),
            );
            return;
        }
        let about = words::About { folders: &rows, ..words::About::default() };
        self.send(self.of_no_disc(NotifyEvent::FoldersClosed { folders }, &about));
    }

    /// A timed check of `id` ended (T35-R18, T35-R19). A check that panicked writes the engine.log line `a check
    /// panicked: <text>` and is taken as one that found nothing. While the job still waits in one of the four states,
    /// the check's event is delivered, as a `retry`'s is, and marked as a return when it takes the job out of waiting;
    /// the return is counted only when the job leaves (`waited`), so an event that waits in the disc-phase token's
    /// queue, which later checks find again, is counted once. Then a job that still waits with no timer that may run a
    /// check gets its next one (`arm_wait_check`), at the period its count gives: so while its return waits for the
    /// token it keeps a timer. A job that left its waiting state meanwhile is left alone. Def: T35-11. Use: T35-11.
    fn timed_checked(&mut self, id: &str, event: Result<Option<Event>, String>) {
        let event = event.unwrap_or_else(|text| {
            self.store.log(&format!("a check panicked: {text}"));
            None
        });
        let Some(state) = self.jobs.get(id).map(|job| job.record.state.clone()) else {
            return;
        };
        if wait_check_minutes(&state).is_none() {
            return;
        }
        if let Some(event) = event {
            if reduce(&state, &event).is_ok_and(|(new, _)| !new.is_waiting()) {
                self.wait_checks.returning(id);
            }
            self.deliver(id, event);
        }
        if self.stopping || self.quiet.is_some() {
            return;
        }
        let waits = self.jobs.get(id).is_some_and(|job| wait_check_minutes(&job.record.state).is_some());
        if waits && !self.wait_checks.armed(id) {
            self.arm_wait_check(id);
        }
    }

    /// Frees the disc-phase token when a check holds it, through the token's normal path, so what waits in its queue
    /// is routed (Ruling R26.c1).
    fn release_check_token(&mut self) {
        if self.token.holder() == Some(CHECK_HOLDER) {
            self.give_back(CHECK_HOLDER);
        }
    }

    /// After a self-test that made MakeMKV's rows, each AwaitingTool job whose re-check passes gets ToolFound (Ruling
    /// S81, design part 9.4): its tools found with its own settings (the tools its return state's steps use, ffmpeg
    /// included for Inspecting), none of them remembered below its minimum (T35-R20; no tool runs on this thread), and
    /// the self-test's MakeMKV check for a disc-phase return.
    fn deliver_tool_found(&mut self, selftest: &SelfTest) {
        let makemkv = selftest.checks.iter().find(|check| check.name == Tool::Makemkvcon.as_str()).cloned();
        let waiting: Vec<(String, State, Settings)> = self
            .jobs
            .values()
            .filter_map(|job| match &job.record.state {
                State::AwaitingTool { return_to } => {
                    Some((job.record.id.clone(), (**return_to).clone(), job.settings.clone()))
                }
                _ => None,
            })
            .collect();
        for (id, return_to, settings) in waiting {
            let check = makemkv.clone().unwrap_or_else(|| not_checked(Tool::Makemkvcon.as_str()));
            if let Some(event) = self.parts.env.tool_found(&settings, &return_to, None, || check) {
                self.deliver(&id, event);
                if self.stopping {
                    return;
                }
            }
        }
    }

    /// When a MakeMKV check or listing found the version or licence state changed, a new key, or the trial begun
    /// (`MakeMkvState::observe`), every AwaitingMakeMkv job gets MakeMkvChanged, delivered once the token is free
    /// (design part 3.7, S79). A job that a `retry` of this moment sent on already waits no longer, or waits in the
    /// token's queue, where it stands once.
    fn makemkv_changed(&mut self) {
        if self.stopping || self.quiet.is_some() || !self.parts.env.makemkv.take_changed() {
            return;
        }
        let waiting: Vec<String> = self
            .jobs
            .values()
            .filter(|job| matches!(job.record.state, State::AwaitingMakeMkv { .. }))
            .map(|job| job.record.id.clone())
            .collect();
        for id in waiting {
            self.deliver(&id, Event::MakeMkvChanged);
            if self.stopping {
                return;
            }
        }
    }

    /// `shutdown` (design part 3.8, S83). With no step running it replies `ok`, stops a running command
    /// (`stop_command`, Ruling T3-22-d, after the `ok` as Ruling PF3-S21-22-4 says), closes every client and stops.
    /// With a step running and no `force`, it is refused naming the jobs, and a running command goes on; with `wait` it
    /// is not refused, but waits for the running steps (`wait_to_stop`, WR-R16). With `force`, a running command is
    /// stopped first, each running step is cancelled as `cancel` does, but a CheckSpace or Eject is let finish, and a
    /// running check is cancelled; the owner then waits for every step (`quiet_message`) and ends in `finish_shutdown`.
    /// The token is paused, so that what waits for it stays in its queue when the check gives it back (WR-R18). It
    /// takes over a stop that waits: that one's askers get their `ok` with its own, and what was held back is not
    /// started. A pulled disc's killed step is not a running step (M3, `is_running_step`; review round 1, V4, RR1-10):
    /// it is neither counted nor cancelled, so its job keeps waiting for its disc, and the owner still waits for it and
    /// drops its result (`step_done`, `shut_down`). A stop that is taken is noted as asked for (WR-R7).
    fn shutdown(&mut self, asker: Asker, force: bool, wait: bool) {
        // Read before the loop below bumps the generations, which would make a second worker of a job look stale.
        let running_step: Vec<bool> = self.workers.iter().map(|worker| self.is_running_step(worker)).collect();
        let mut running: Vec<String> = self
            .workers
            .iter()
            .zip(&running_step)
            .filter(|(_, live)| **live)
            .map(|(worker, _)| worker.job.clone())
            .collect();
        running.sort();
        running.dedup();
        if !running.is_empty() && !force {
            if wait {
                return self.wait_to_stop(asker, &running);
            }
            return self.reply(asker.client, asker.id, Err(steps_running(&running).into()));
        }
        self.parts.asked.store(true, Ordering::SeqCst);
        let reason = asker.reason;
        let mut askers = self.leaving.take().map(|leaving| leaving.askers).unwrap_or_default();
        askers.push(asker);
        if running.is_empty() {
            return self.close_and_stop(&askers, reason);
        }
        self.push_overview();
        self.stop_command(&askers, reason);
        if let Some(cancel) = &self.check_cancel {
            cancel.cancel();
        }
        let mut cancelled = Vec::new();
        for (worker, live) in self.workers.iter_mut().zip(running_step) {
            let tag = main_tag(&worker.tags);
            if !live || tag == "CheckSpace" || tag == "Eject" {
                continue;
            }
            cancelled.push((worker.job.clone(), tag.clone()));
            if worker.cancelled.is_none() {
                let state = self.jobs.get(&worker.job).map_or(State::Discarded, |job| job.record.state.clone());
                worker.cancelled = Some(Cancelled { event: cancel_event(&tag, &state), replies: Vec::new() });
                worker.cancel.cancel();
                if let Some(job) = self.jobs.get_mut(&worker.job) {
                    job.generation += 1;
                }
            }
        }
        for (job, _) in &cancelled {
            self.unmark(job);
        }
        self.drop_queued_refiles();
        self.token.pause(true);
        self.quiet = Some(Quiet { askers, reason, cancelled });
    }

    /// `asker` waits until the steps of the jobs `running` have ended (WR-R12 to WR-R16). The first one begins the
    /// wait: from here on `hand` starts a step only when it belongs to the one before it, no job gets the disc phase's
    /// token and none the file phase's slot, and the stop counts as asked for (WR-R7). `steps_ended` ends the wait,
    /// `askers_gone` takes it back. Def and use: the installer's watcher, task 4.
    fn wait_to_stop(&mut self, asker: Asker, running: &[String]) {
        if let Some(leaving) = &mut self.leaving {
            return leaving.askers.push(asker);
        }
        self.leaving = Some(Leaving { askers: vec![asker], held: BTreeMap::new() });
        self.token.pause(true);
        self.parts.asked.store(true, Ordering::SeqCst);
        self.store.log(&format!("a stop waits for the running steps of {}", running.join(", ")));
    }

    /// Carries a waiting stop out once no step runs any more, for the first of its askers. A step that a pulled disc
    /// left behind is no running step, as for any other `shutdown`; `shut_down` waits for it. Def: the installer's
    /// watcher, task 4. Use: `run`, after each message.
    fn steps_ended(&mut self) {
        if self.stopping || self.workers.iter().any(|worker| self.is_running_step(worker)) {
            return;
        }
        let Some(Leaving { askers, .. }) = self.leaving.take() else {
            return;
        };
        let reason = askers.first().map(|asker| asker.reason).unwrap_or_default();
        self.close_and_stop(&askers, reason);
    }

    /// Takes a waiting stop back once none of its askers is connected any more (WR-R16): those that went, and those the
    /// engine closed because they did not read their lines (WR-R17), of which no `Msg::Gone` tells (`Clients::has`).
    /// Each step held back is started, unless its job has moved on (`persist_transition` took it out) or its disc has
    /// left (its generation is another); then what waits for the token is routed and the file phase's slot is granted.
    /// Def: the installer's watcher, task 4. Use: `run`, after each message, before `steps_ended`, so that the engine
    /// stops for nobody who is gone.
    fn askers_gone(&mut self) {
        let Some(leaving) = self.leaving.as_mut().filter(|_| !self.stopping) else {
            return;
        };
        leaving.askers.retain(|asker| self.parts.clients.has(asker.client));
        if !leaving.askers.is_empty() {
            return;
        }
        let held = self.leaving.take().map(|leaving| leaving.held).unwrap_or_default();
        self.store.log("the stop was taken back: nobody waits for it any more");
        self.parts.asked.store(false, Ordering::SeqCst);
        self.token.pause(false);
        for (id, HeldStep { generation, actions }) in held {
            if self.jobs.get(&id).is_some_and(|job| job.generation == generation) {
                self.hand(&id, actions);
            }
        }
        let next = self.token.next_free();
        self.route_queue(next);
        if !self.stopping {
            self.grant_next();
        }
    }

    /// Whether a waiting stop holds a step of `id` back that is still to run. The job then has all that a job with a
    /// running step has, its token or its place in the slot among it. Def and use: the installer's watcher, task 4.
    fn holds_step(&self, id: &str) -> bool {
        let held = self.leaving.as_ref().and_then(|leaving| leaving.held.get(id));
        held.is_some_and(|held| self.jobs.get(id).is_some_and(|job| job.generation == held.generation))
    }

    /// Each of `askers` gets its `ok`: the engine stops. Def and use: the installer's watcher, task 4.
    fn answer(&self, askers: &[Asker]) {
        for asker in askers {
            self.reply(asker.client, asker.id, Ok(Value::Null));
        }
    }

    /// Whether `worker` is its job's running step as `cancel` counts it (M3; review round 1, V4): the worker of the
    /// job's current generation, or one a `cancel` or a forced shutdown is stopping. A pulled disc's killed step, left
    /// stale by the removal, is not one.
    fn is_running_step(&self, worker: &Worker) -> bool {
        worker.cancelled.is_some() || self.jobs.get(&worker.job).is_none_or(|job| job.generation == worker.generation)
    }

    /// The end of a forced shutdown, once no step runs (S83, narrowed at the final review): the partial files of each
    /// cancelled job are deleted, but not those of a job whose cancelled step was File, whose partial files are the
    /// verified remuxes its Retry renames (design part 3.8: what stays is for Retry); then each `shutdown` gets its
    /// `ok`, every client is closed and the owner stops.
    fn finish_shutdown(&mut self) {
        let Some(quiet) = self.quiet.take() else {
            return;
        };
        for (job, tag) in &quiet.cancelled {
            if tag != "File" {
                self.delete_partials(job);
            }
        }
        self.close_and_stop(&quiet.askers, quiet.reason);
    }

    /// The end of every stop that a `shutdown` asked for: keeps the answers that wait for their turn
    /// (`keep_waiting_answers`), gives each of `askers` its `ok`, stops a running command that `shutdown` has not
    /// stopped (`stop_command`, which gets `askers`), refuses every queued check, closes every client after what is
    /// queued for it, an overview that is still owed and then `stopping` among it, and stops the owner (design part
    /// 3.8). The overview goes first: `stop_command` closes the command's client.
    fn close_and_stop(&mut self, askers: &[Asker], reason: StopReason) {
        self.keep_waiting_answers();
        self.answer(askers);
        self.push_overview();
        self.stop_command(askers, reason);
        for PendingCheck { client, id, .. } in std::mem::take(&mut self.checks) {
            self.reply(client, id, Err(STOPPING.to_string().into()));
        }
        self.say_stopping_and_close(reason);
        self.stopping = true;
        self.drive_stop.store(true, Ordering::SeqCst);
    }

    /// Closes every client, and tells each one first that the engine stops on purpose and why: the last line before
    /// its connection ends, said once however many ways the stop goes through. Def: the desktop app's engine part,
    /// task 3.
    fn say_stopping_and_close(&mut self, reason: StopReason) {
        if self.said_stopping.replace(reason).is_some() {
            self.parts.clients.close_all();
        } else {
            self.parts.clients.close_all_after(&stopping_line(reason));
        }
    }

    /// The answer to a client that connects while the engine stops: one line, `stopping` with `reason`, and the end of
    /// the connection. Without the line the desktop app would take the stop for a crash and start the engine again. Its
    /// requests are not read. The client's own thread writes the line, so a client that never reads holds the stop no
    /// longer than `CLIENT_DRAIN`. A stream closes only when both its halves are gone, and that thread drops the writer
    /// after the line, so dropping the reader here loses nothing. Def: the desktop app's engine part, the final fixes.
    fn turn_away(&self, stream: IpcStream, reason: StopReason) {
        let client = self.parts.clients.add(stream.writer);
        self.parts.clients.close_after(client, stopping_line(reason));
    }

    /// A stop of the running command (Ruling T3-22-d): its child is killed, its `command` gets ipc_server's
    /// `STOPPING`, and its client is told `stopping` with `reason`, since `say_stopping_and_close` comes too late for
    /// it, and closed, so a relay thread waiting on a client that never reads cannot hold the stop. A client of the
    /// `shutdown`s being answered, `askers`, is not closed here, since that would lose the `shutdown`'s `ok`;
    /// `close_and_stop` closes it after that `ok` (Ruling PF3-S21-22-4). With no `askers` the command's client is
    /// closed whoever it is. Nothing when no command runs.
    fn stop_command(&mut self, askers: &[Asker], reason: StopReason) {
        let Some(command) = self.command.take() else {
            return;
        };
        self.kill_command(&command);
        self.reply(command.client, command.id, Err(STOPPING.to_string().into()));
        if askers.iter().all(|asker| asker.client != command.client) {
            self.parts.clients.close_after(command.client, stopping_line(reason));
        }
    }

    /// Deletes `<root>/.lazymkv-partial/<id>-*.mkv.partial` in every library root of the engine's and the job's
    /// settings (S83); a file that cannot be deleted is logged.
    fn delete_partials(&self, id: &str) {
        let (engine, _) = self.store.settings();
        let mut roots: BTreeSet<String> = [engine.movies_root, engine.tv_root].into_iter().flatten().collect();
        if let Some(job) = self.jobs.get(id) {
            roots.extend([job.settings.movies_root.clone(), job.settings.tv_root.clone()].into_iter().flatten());
        }
        let prefix = format!("{id}-");
        for root in roots {
            let Ok(entries) = fs::read_dir(Path::new(&root).join(PARTIAL_FOLDER)) else {
                continue;
            };
            for entry in entries.filter_map(|entry| entry.ok()) {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with(&prefix) && name.ends_with(".mkv.partial") {
                    if let Err(error) = fs::remove_file(entry.path()) {
                        let shown = entry.path().display().to_string();
                        self.store.log(&format!("{shown}: the partial file was not deleted: {error}"));
                    }
                }
            }
        }
    }
}

/// Whether `state` is one of the three states a job stops in, each of which refreshes its tuning recordings (design
/// part 7.5).
fn stop_state(state: &State) -> bool {
    matches!(state, State::Filed | State::NeedsReview { .. } | State::Failed { .. })
}

#[cfg(test)]
mod tests;
