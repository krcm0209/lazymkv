//! A made-up page for every state, for the tests, the trial program and the pictures of `crates/ui`. Each is made by
//! [`status`] from messages of the kinds and in the order in which an engine sends them, so a sample cannot show a
//! state that the app never would. The engine's sentences in them are those of its messages in parts, letter for letter
//! as `words.rs` of the engine has them. All titles, names and times are made up.

use std::collections::{BTreeMap, BTreeSet};

use lazymkv_core::check_text::{CheckCode, CHECK_ROWS};
use lazymkv_core::ipc::{
    DiscPlace, DiscWaiting, DriveState, DriveSummary, EngineInfo, JobSummary, JobUpdate, Notification, Overview, Plain,
    Progress, SelfTest, SelfTestCheck, Snapshot, CANCELLED,
};
use lazymkv_core::job::{FailureClass, Held, NotifyEvent, State};
use lazymkv_core::keep::{
    Cuts, FirstTrack, Keep, KeepOrLeave, Key, Language, News, Scope, SoundLanguages, SoundTracks, SubtitleLanguages,
};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::settings::{Settings, SettingsProblem};
use lazymkv_platform::TaskState;

use crate::incoming::Incoming;
use crate::link::Link;
use crate::picture::{KnownJob, Picture};
use crate::pipe::PipeEvent;
use crate::review::{Banner, NextDisc};
use crate::session::{Event, Session};
use crate::status::{status, Status};
use crate::times::Clock;
use crate::words;

pub(crate) const LIGHTHOUSE: &str = "The Paper Lighthouse";
pub(crate) const KETTLES: &str = "Seven Quiet Kettles";
pub(crate) const HARBOUR: &str = "Winter at Tin Harbour";
pub(crate) const STATION: &str = "Marmalade Station";
/// The name of the lighthouse's disc.
pub(crate) const LABEL: &str = "PAPER_LIGHTHOUSE";
pub(crate) const E: &str = "E:";

/// December 29, 2026, the day of all samples, in days since 1970.
const TODAY: u64 = 20_816;
/// The days from 1970 to the last one before December 2026.
const BEFORE_DECEMBER: u64 = TODAY - 29;

/// The Unix time of `hour`:`minute` on the samples' day.
pub(crate) const fn at(hour: u64, minute: u64) -> u64 {
    TODAY * 86_400 + hour * 3_600 + minute * 60
}

/// The time at which every sample is looked at: 8:18 PM.
pub const NOW: u64 = at(20, 18);

/// The clock of the samples, as Windows shows it in the United States, for a PC in London and for December 2026 only.
#[derive(Clone, Copy, Debug)]
pub struct SampleClock;

impl Clock for SampleClock {
    fn time(&self, unix: u64) -> String {
        let (hour, minute) = (unix / 3_600 % 24, unix / 60 % 60);
        let half = if hour < 12 { "AM" } else { "PM" };
        format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
    }

    fn date(&self, unix: u64) -> String {
        format!("12/{}/2026", (unix / 86_400).saturating_sub(BEFORE_DECEMBER))
    }

    fn day(&self, unix: u64) -> String {
        self.date(unix)
    }
}

/// When the engine expects a job's disc to be out and its movie to be in the library, in Unix seconds.
#[derive(Clone, Copy, Default)]
pub(crate) struct Times {
    pub(crate) disc_out: Option<u64>,
    pub(crate) in_library: Option<u64>,
}

/// An engine that tells a story, and the app's picture of it.
#[derive(Clone)]
pub(crate) struct Story {
    pub(crate) picture: Picture,
    pub(crate) overview: Overview,
}

impl Story {
    /// The app connects at 7:00 PM to an engine that knows of `jobs`.
    pub(crate) fn begins(overview: Overview, jobs: Vec<JobSummary>) -> Story {
        let mut picture = Picture::new();
        let snapshot = Snapshot { jobs, overview: overview.clone() };
        picture.take(Incoming::Snapshot(Box::new(snapshot)), at(19, 0));
        Story { picture, overview }
    }

    /// Something beside the jobs changes.
    pub(crate) fn then(mut self, now: u64, change: impl FnOnce(&mut Overview)) -> Story {
        change(&mut self.overview);
        self.picture.take(Incoming::Overview(Box::new(self.overview.clone())), now);
        self
    }

    /// The drive `id` holds something else, or its disc says its name. Before the engine says that a drive is empty, it
    /// says so of the job that had its disc there.
    pub(crate) fn drive(self, now: u64, id: &str, state: DriveState, label: Option<&str>) -> Story {
        let had_it = |job: &&KnownJob| job.summary.drive == id && job.summary.disc.is_some();
        let left = self.picture.jobs().filter(had_it).filter(|_| state == DriveState::Empty);
        let left: Vec<String> = left.map(|job| job.summary.id.clone()).collect();
        left.iter().fold(self, |story, job| story.place(now, job, None)).holds(now, drive(id, state, label))
    }

    /// The disc in the drive `id` is read, and waits for the one in work.
    pub(crate) fn in_line(self, now: u64, id: &str, label: Option<&str>) -> Story {
        self.holds(now, DriveSummary { in_line: true, ..drive(id, DriveState::Disc, label) })
    }

    /// The engine says what a drive holds.
    pub(crate) fn holds(self, now: u64, drive: DriveSummary) -> Story {
        self.then(now, |overview| {
            overview.drives.retain(|other| other.drive != drive.drive);
            overview.drives.push(drive);
        })
    }

    /// The answers on what to keep are these, and the engine tells what is open and what is new of them.
    pub(crate) fn keeps(self, now: u64, keep: Keep) -> Story {
        self.then(now, |overview| {
            overview.keep_open = keep.open();
            overview.keep_news = keep.news().map(News::text);
            overview.settings.keep = Some(keep);
        })
    }

    /// A disc comes into drive E: and is read, and `job` begins a minute later.
    pub(crate) fn disc(self, now: u64, label: Option<&str>, job: JobSummary) -> Story {
        let job = JobSummary { created_unix: now + 60, updated_unix: now + 60, state: State::Detected, ..job };
        self.drive(now, E, DriveState::Reading, None).job(with_disc(job)).drive(now + 60, E, DriveState::Disc, label)
    }

    /// A job changes, at the time its record was written. Its disc is where it was, unless `job` says where it is.
    pub(crate) fn job(self, job: JobSummary) -> Story {
        let known = self.picture.jobs().find(|known| known.summary.id == job.id);
        let disc = job.disc.or(known.and_then(|known| known.summary.disc));
        self.told(job.updated_unix, JobSummary { disc, ..job })
    }

    /// The disc of the job `id` comes, goes or waits, and nothing else of the job changes.
    pub(crate) fn place(self, now: u64, id: &str, disc: Option<DiscPlace>) -> Story {
        let known = self.picture.jobs().find(|job| job.summary.id == id).expect("a job that the app knows");
        let summary = JobSummary { disc, ..known.summary.clone() };
        self.told(now, summary)
    }

    /// The engine sends `summary`.
    pub(crate) fn told(mut self, now: u64, summary: JobSummary) -> Story {
        let update = JobUpdate { summary, plan: None, collisions: None };
        self.picture.take(Incoming::Job(Box::new(update)), now);
        self
    }

    /// The same, with the times that the engine expects.
    pub(crate) fn job_expected(self, job: JobSummary, Times { disc_out, in_library }: Times) -> Story {
        self.job(JobSummary { expected_disc_out_unix: disc_out, expected_in_library_unix: in_library, ..job })
    }

    /// The copy of the job `id` moves on.
    pub(crate) fn copied(mut self, now: u64, id: &str, share: f64) -> Story {
        let progress = Progress {
            job: id.into(),
            step: "RipTitle".into(),
            title: None,
            fraction: share,
            overall: Some(share),
            part: None,
            limit_s: None,
        };
        self.picture.take(Incoming::Progress(progress), now);
        self
    }

    /// A message about the disc in `drive`, and the job it names. It has no details.
    pub(crate) fn notice(
        self,
        now: u64,
        drive: &str,
        event: NotifyEvent,
        job: Option<&JobSummary>,
        said: &str,
    ) -> Story {
        let title = job.and_then(|job| job.title.clone());
        let about = title.unwrap_or_else(|| format!("The disc in drive {}", drive.trim_end_matches(':')));
        self.notice_in_parts(now, drive, event, job, Plain { about, said: said.into(), details: None })
    }

    /// The same with all its parts.
    pub(crate) fn notice_in_parts(
        mut self,
        now: u64,
        drive: &str,
        event: NotifyEvent,
        job: Option<&JobSummary>,
        plain: Plain,
    ) -> Story {
        let notice = Notification {
            event,
            job_id: job.map(|job| job.id.clone()),
            fingerprint: None,
            title: job.and_then(|job| job.title.clone()),
            drive: Some(drive.into()),
            message: whole(&plain),
            time: now,
            plain: Some(plain),
        };
        self.picture.take(Incoming::Notice(Box::new(notice)), now);
        self
    }

    /// The page while the app is connected.
    pub(crate) fn page(&self) -> Status {
        self.page_at(NOW)
    }

    pub(crate) fn page_at(&self, now: u64) -> Status {
        status(&Link::Live, &self.picture, &BTreeSet::new(), &SampleClock, now)
    }

    /// The page after the connection was lost.
    fn page_without(mut self, link: &Link) -> Status {
        self.picture.forget();
        status(link, &self.picture, &BTreeSet::new(), &SampleClock, NOW)
    }
}

pub(crate) fn drive(id: &str, state: DriveState, label: Option<&str>) -> DriveSummary {
    DriveSummary { drive: id.into(), name: None, state, label: label.map(str::to_string), in_line: false }
}

/// A row of the last check.
pub(crate) fn check(name: &str, code: CheckCode, ok: bool) -> SelfTestCheck {
    SelfTestCheck {
        name: name.into(),
        ok,
        detail: "A sentence of the engine.".into(),
        path: None,
        version: None,
        found: None,
        busy: false,
        code,
        host: None,
        minimum: None,
        free_bytes: None,
    }
}

/// An engine that is set up, whose last check found nothing wrong, and whose one drive is empty.
pub(crate) fn all_well() -> Overview {
    let free = |name: &str| name.ends_with("_root").then_some(3_140_000_000_000);
    let row = |name: &&str| SelfTestCheck { free_bytes: free(name), ..check(name, CheckCode::Ok, true) };
    Overview {
        settings: Settings { setup_done: Some(true), ..Settings::default() },
        problems: Vec::new(),
        secrets: BTreeMap::new(),
        selftest: SelfTest { checks: CHECK_ROWS.iter().map(row).collect(), finished_unix: Some(at(18, 0)) },
        keep_open: Vec::new(),
        keep_news: None,
        discs_waiting: Vec::new(),
        engine: EngineInfo { version: "0.1.0".into(), started_unix: at(9, 0) },
        drives: vec![drive(E, DriveState::Empty, None)],
        new_version: None,
    }
}

/// The answers of a user who had answered every question before the one on extras was there: movies in English, and
/// nothing beside them.
pub(crate) fn answered_before_the_extras() -> Keep {
    let left_out = Some(KeepOrLeave::LeaveOut);
    Keep {
        scope: Some(Scope::Choose),
        sound_languages: Some(SoundLanguages::List(vec![Language::Code("eng".into())])),
        sound_tracks: Some(SoundTracks::First),
        commentaries: left_out,
        sound_for_blind: left_out,
        music_only: left_out,
        picture_in_picture: left_out,
        first_track: Some(FirstTrack::Speakers),
        subtitle_languages: Some(SubtitleLanguages::None),
        cuts: Some(Cuts::Every),
        asked: Some(1),
        ..Keep::default()
    }
}

/// A job whose record was last written at `updated`.
pub(crate) fn job(id: &str, title: Option<&str>, updated: u64, state: State) -> JobSummary {
    JobSummary {
        id: id.into(),
        state,
        title: title.map(str::to_string),
        episodes: None,
        fingerprint: id.into(),
        drive: E.into(),
        created_unix: updated,
        updated_unix: updated,
        review_reasons: Vec::new(),
        notes: Vec::new(),
        class: None,
        message: None,
        struggling: false,
        filed_unix: None,
        sentence: None,
        expected_disc_out_unix: None,
        expected_in_library_unix: None,
        expected: None,
        plain: None,
        disc: None,
        answered: false,
    }
}

/// `job` while its disc is in its drive.
pub(crate) fn with_disc(job: JobSummary) -> JobSummary {
    JobSummary { disc: Some(DiscPlace::In), ..job }
}

/// The job of "The Paper Lighthouse", which most of the samples are about. It began at 8:07 PM.
pub(crate) fn lighthouse(updated: u64, state: State) -> JobSummary {
    JobSummary { created_unix: at(20, 7), ..job("lighthouse", Some(LIGHTHOUSE), updated, state) }
}

/// A movie or, with `episodes`, a show that was filed at `filed`.
pub(crate) fn filed(id: &str, title: &str, episodes: Option<&str>, filed: u64) -> JobSummary {
    let episodes = episodes.map(str::to_string);
    JobSummary { episodes, filed_unix: Some(filed), ..job(id, Some(title), filed, State::Filed) }
}

/// The job with the engine's message on it, which is about the job's title.
fn says(said: &str, details: Option<&str>, job: JobSummary) -> JobSummary {
    let about = job.title.clone().unwrap_or_default();
    let plain = Plain { about, said: said.into(), details: details.map(str::to_string) };
    JobSummary { sentence: Some(whole(&plain)), plain: Some(plain), ..job }
}

/// The whole text that comes with `plain`. The engine's own also has a command to type; the page shows neither.
fn whole(Plain { about, said, details }: &Plain) -> String {
    let details = details.as_ref().map(|details| format!(" Details: {details}"));
    format!("{about}: {said}{}", details.unwrap_or_default())
}

pub(crate) fn failed(class: FailureClass, from: State) -> State {
    State::Failed { class, from: Box::new(from) }
}

/// What was filed on the samples' day.
fn filed_today() -> Vec<JobSummary> {
    let episodes = "Marmalade Station (2019), season 1, episodes 1 to 3";
    vec![filed("harbour", HARBOUR, None, at(16, 12)), filed("station", STATION, Some(episodes), at(18, 31))]
}

/// An evening on which all is well.
fn evening() -> Story {
    Story::begins(all_well(), filed_today())
}

/// A job that is held with a question.
fn question() -> JobSummary {
    let held = job("kettles", Some(KETTLES), at(19, 40), State::NeedsReview { held: Held::DispositionGate });
    let held = JobSummary { review_reasons: vec![ReviewReason::MultipleFeatures], ..held };
    says("More than one title on the disc could be the movie.", None, held)
}

/// When the disc that is copied comes out and is in the library.
const EXPECTED: Times = Times { disc_out: Some(at(20, 40)), in_library: Some(at(21, 5)) };

/// The disc of `job` is copied since 8:08 PM.
fn copying(label: Option<&str>, job: JobSummary, times: Times) -> Story {
    let ripping = JobSummary { created_unix: at(20, 7), updated_unix: at(20, 8), state: State::Ripping, ..job };
    evening().job(question()).disc(at(20, 6), label, ripping.clone()).job_expected(ripping, times)
}

/// The same for the lighthouse, which is copied to `share`.
fn copied_to(share: f64, times: Times) -> Story {
    copying(Some(LABEL), lighthouse(at(20, 8), State::Ripping), times).copied(NOW, "lighthouse", share)
}

/// The disc is out, and the work on its copy goes on.
fn disc_out() -> Story {
    copied_to(1.0, EXPECTED)
        .job_expected(lighthouse(at(20, 16), State::Ejected { after_copy: false }), EXPECTED)
        .drive(at(20, 16), E, DriveState::Empty, None)
        .job_expected(lighthouse(at(20, 17), State::Inspecting), EXPECTED)
}

/// The copy of the lighthouse ends in a failure of `class`, and its disc stays in the drive.
fn ended(class: FailureClass, message: &str, said: &str, details: Option<&str>) -> Story {
    let ended = lighthouse(at(20, 15), failed(class, State::Ripping));
    let ended = JobSummary { class: Some(class), message: Some(message.into()), ..ended };
    copied_to(0.31, Times::default()).job(says(said, details, ended))
}

/// The drive could not read the disc of the lighthouse.
fn unreadable() -> Story {
    let message = "title 0 (118 min) could not be read; the disc could not be ejected; take it out by hand, clean it \
                   and put it in again";
    ended(
        FailureClass::MediaReadError,
        message,
        "The drive could not read the whole disc. Clean the disc and put it in again, and I go on where I stopped. If \
         that does not help, try the other drive.",
        Some(message),
    )
}

/// The job that the disc of the lighthouse gets in the drive F:, where the user puts it after the first drive failed.
pub(crate) fn second_try(updated: u64, state: State) -> JobSummary {
    let second = JobSummary { created_unix: at(19, 7), drive: "F:".into(), ..job("second", None, updated, state) };
    let filed_unix = matches!(second.state, State::Filed).then_some(updated);
    JobSummary { title: Some(LIGHTHOUSE.into()), fingerprint: "lighthouse".into(), filed_unix, ..second }
}

/// The drive E: cannot read the disc of the lighthouse.
pub(crate) fn first_try() -> Story {
    let state = failed(FailureClass::DriveIncapable, State::Fingerprinted);
    let message = "the drive cannot read this kind of disc";
    let first = JobSummary { created_unix: at(19, 3), ..lighthouse(at(19, 4), state) };
    let first = JobSummary { class: Some(FailureClass::DriveIncapable), message: Some(message.into()), ..first };
    let said = "This drive cannot read this kind of disc. Try the other drive.";
    let first = says(said, Some(message), first);
    evening().disc(at(19, 2), Some(LABEL), first.clone()).job(first)
}

/// Then the user puts it into the other drive, and it is copied there.
pub(crate) fn in_the_other_drive() -> Story {
    let story = first_try().drive(at(19, 5), E, DriveState::Empty, None);
    let story = story.drive(at(19, 6), "F:", DriveState::Reading, None);
    let story = story.job(with_disc(second_try(at(19, 7), State::Detected)));
    story.drive(at(19, 7), "F:", DriveState::Disc, Some(LABEL)).job(second_try(at(19, 8), State::Ripping))
}

/// And there it is copied and filed, while the first try is still there.
fn an_earlier_try() -> Story {
    let story = in_the_other_drive().job(second_try(at(19, 50), State::Ejected { after_copy: false }));
    let story = story.drive(at(19, 50), "F:", DriveState::Empty, None);
    story.job(second_try(at(19, 51), State::Inspecting)).job(second_try(at(20, 14), State::Filed))
}

fn not_running(reason: Option<&str>, task: TaskState) -> Link {
    Link::NotRunning { stopped: Some(NOW), task, reason: reason.map(str::to_string) }
}

fn other_version(idle: bool, asked: bool, hopeless: bool) -> Link {
    Link::OtherVersion { idle, asked, hopeless }
}

/// The page while the disc is copied and `percent` of it is done.
pub fn copying_at(percent: u8) -> Status {
    copied_to(f64::from(percent) / 100.0, EXPECTED).page()
}

/// Every state of the page under a short name. `copying` and `copying_goes_on` differ in the percentage only.
pub fn samples() -> Vec<(&'static str, Status)> {
    let mut samples = in_the_drive();
    samples.extend(waiting());
    samples.extend(not_connected());
    samples
}

/// The states of a disc in a drive, and of none.
fn in_the_drive() -> Vec<(&'static str, Status)> {
    let no_times = Times::default();
    let long = "The Paper Lighthouse, the Seven Quiet Kettles and the Long Winter at Tin Harbour, Part Two";
    let named = |id: &str, title: &str| job(id, Some(title), at(20, 8), State::Ripping);
    let struggling = JobSummary { struggling: true, ..lighthouse(at(20, 12), State::Ripping) };
    let show = |updated: u64| JobSummary {
        episodes: Some("Marmalade Station (2019), season 2, episodes 1 to 4".into()),
        ..job("station-2", Some(STATION), updated, State::Ripping)
    };
    let refused = NotifyEvent::Failed { class: FailureClass::Unknown };
    vec![
        ("no_disc", evening().page()),
        ("no_check_yet", evening().then(at(20, 0), |overview| overview.selftest.finished_unix = None).page()),
        ("nothing_filed", Story::begins(all_well(), Vec::new()).page()),
        ("reading", evening().drive(at(20, 6), E, DriveState::Reading, None).page()),
        ("just_started", copying(Some(LABEL), lighthouse(at(20, 8), State::Ripping), no_times).page()),
        ("copying", copied_to(0.62, EXPECTED).page()),
        ("copying_goes_on", copied_to(0.63, EXPECTED).page()),
        ("copying_without_times", copied_to(0.03, no_times).page()),
        ("copying_with_trouble", copied_to(0.44, EXPECTED).job_expected(struggling, EXPECTED).page()),
        (
            "copying_a_show",
            copying(Some("MARMALADE_S2"), show(at(20, 8)), EXPECTED).copied(NOW, "station-2", 0.2).page(),
        ),
        ("copying_a_long_title", copying(None, named("long", long), EXPECTED).copied(NOW, "long", 0.5).page()),
        (
            "copying_a_foreign_title",
            copying(None, named("foreign", words::trial::TITLE), EXPECTED).copied(NOW, "foreign", 0.5).page(),
        ),
        (
            "copying_without_a_name",
            copying(None, job("unnamed", None, at(20, 8), State::Ripping), no_times).copied(NOW, "unnamed", 0.5).page(),
        ),
        ("disc_out", disc_out().page()),
        (
            "two_in_work",
            disc_out().disc(at(20, 16), Some("MARMALADE_S2"), show(at(20, 16))).job(show(at(20, 16))).page(),
        ),
        (
            "take_out_by_hand",
            copied_to(1.0, no_times)
                .job(lighthouse(at(20, 16), State::Inspecting))
                .notice(
                    at(20, 16),
                    E,
                    NotifyEvent::EjectFailed,
                    Some(&lighthouse(at(20, 16), State::Inspecting)),
                    "I am done with the disc, but the drive did not let it go. Take it out by hand.",
                )
                .page(),
        ),
        (
            "take_out_by_hand_not_copied",
            unreadable()
                .notice(
                    at(20, 16),
                    E,
                    NotifyEvent::EjectFailed,
                    Some(&lighthouse(at(20, 15), failed(FailureClass::MediaReadError, State::Ripping))),
                    "The drive did not let the disc go. Take it out by hand.",
                )
                .page(),
        ),
        (
            "copied_before",
            evening()
                .drive(at(20, 16), E, DriveState::Reading, None)
                .notice(
                    at(20, 17),
                    E,
                    NotifyEvent::AlreadyRipped,
                    Some(&filed("harbour", HARBOUR, None, at(16, 12))),
                    "This disc was copied before, so it comes out again.",
                )
                .drive(at(20, 17), E, DriveState::Disc, Some("TIN_HARBOUR"))
                .page(),
        ),
        (
            "copied_before_and_not_in_the_library",
            evening()
                .job(question())
                .drive(at(20, 16), E, DriveState::Reading, None)
                .notice(
                    at(20, 17),
                    E,
                    NotifyEvent::AlreadyRipped,
                    Some(&question()),
                    "This disc was copied before, so it comes out again.",
                )
                .drive(at(20, 17), E, DriveState::Disc, Some("SEVEN_KETTLES"))
                .page(),
        ),
        ("could_not_be_copied", unreadable().page()),
        (
            "stopped",
            ended(
                FailureClass::Unknown,
                CANCELLED,
                "Stopped, as you asked.",
                None,
            )
            .page(),
        ),
        (
            "not_copied",
            evening()
                .drive(at(20, 16), E, DriveState::Reading, None)
                .notice(at(20, 17), E, refused, None, "This is no Blu-ray or DVD movie disc, so I leave it alone.")
                .drive(at(20, 17), E, DriveState::Disc, Some("HOLIDAY_PHOTOS"))
                .page(),
        ),
        (
            // lazymkv still reads from the whole copy of the disc before.
            "waits_for_its_turn",
            copied_to(1.0, EXPECTED)
                .job_expected(lighthouse(at(20, 16), State::Extracting), EXPECTED)
                .drive(at(20, 16), E, DriveState::Empty, None)
                .drive(at(20, 17), E, DriveState::Reading, None)
                .in_line(NOW, E, Some("MARMALADE_S2"))
                .page(),
        ),
        ("nothing_happens", evening().drive(at(20, 10), E, DriveState::Disc, Some(LABEL)).page()),
    ]
}

/// The question was answered, and lazymkv goes on with that disc when the one in work is done.
fn answered() -> Story {
    copied_to(0.62, EXPECTED).job(JobSummary { answered: true, ..question() })
}

/// The page about a disc was left with its answers, and another disc waits. [`status`] knows nothing of the banner, so
/// it is put in here as `Session` does it.
fn thanked() -> Status {
    let text = words::filled(words::review::THANKS, &[("title", LIGHTHOUSE)]);
    let next = Some(NextDisc { job: question().id, title: KETTLES.into(), waits: false });
    let goes_on = lighthouse(at(20, 17), State::Remuxing);
    Status { banner: Some(Banner { text, next }), ..evening().job(question()).job(goes_on).page() }
}

/// The session of an app with an open window that is connected to an engine. The engine holds the disc of "Seven Quiet
/// Kettles" with a question, which is the job `kettles`, and could not copy that of "The Paper Lighthouse", the job
/// `lighthouse`.
pub fn session() -> Session {
    let jobs = vec![question(), lighthouse(at(20, 15), failed(FailureClass::Unknown, State::Ripping))];
    let snapshot = Incoming::Snapshot(Box::new(Snapshot { jobs, overview: all_well() }));
    let mut session = Session::new();
    for event in [
        Event::Tick,
        Event::Pipe(PipeEvent::Connected),
        Event::Pipe(PipeEvent::Came(snapshot)),
        Event::Window(true),
    ] {
        session.on(event, NOW);
    }
    session
}

/// The states in which something waits.
fn waiting() -> Vec<(&'static str, Status)> {
    let waits = State::AwaitingSpace { return_to: Box::new(State::Remuxing) };
    let waits = says(
        "There is not enough free space. Free some, and I go on by myself.",
        Some(r"D:\lazymkv needs 2.3 GB more room (4.3 GB needed, 2 GB free)"),
        job("kettles", Some(KETTLES), at(19, 40), waits),
    );
    let in_drive = |reason: &str| {
        let waiting = DiscWaiting { drive: E.into(), label: Some(LABEL.into()), reason: reason.into() };
        evening().drive(at(20, 9), E, DriveState::Reading, None).then(at(20, 10), |overview| {
            overview.drives = vec![drive(E, DriveState::Disc, Some(LABEL))];
            overview.discs_waiting = vec![waiting];
        })
    };
    let wrong = SettingsProblem {
        key: "staging_root".into(),
        problem: "the work in progress needs a folder of its own, outside the movies and the TV shows".into(),
    };
    let no_answer =
        SelfTestCheck { host: Some("homeserver".into()), ..check("movies_root", CheckCode::NoAnswer, false) };
    vec![
        ("waiting", evening().job(waits).page()),
        ("answered_and_waits", answered().page()),
        ("thanks_for_the_answers", thanked()),
        ("an_earlier_try", an_earlier_try().page()),
        ("waits_for_its_disc", copied_to(0.31, Times::default()).drive(NOW - 60, E, DriveState::Empty, None).page()),
        (
            "waits_for_answers",
            in_drive("lazymkv has to know first what to keep.")
                .then(at(20, 10), |overview| overview.keep_open = vec![Key::Cuts])
                .page(),
        ),
        (
            "waits_for_a_setting",
            in_drive("no folder for work in progress is set.")
                .then(at(20, 10), |overview| overview.problems = vec![wrong])
                .page(),
        ),
        (
            "a_check_failed",
            evening()
                .then(at(20, 10), |overview| {
                    overview.selftest.checks.retain(|check| check.name != "movies_root");
                    overview.selftest.checks.push(no_answer);
                })
                .page(),
        ),
        ("a_new_question_after_an_update", evening().keeps(at(20, 0), answered_before_the_extras()).page()),
        ("set_up_open", evening().then(at(20, 0), |overview| overview.settings.setup_done = Some(false)).page()),
    ]
}

/// The states without a connection to a running engine of this version.
fn not_connected() -> Vec<(&'static str, Status)> {
    let reason = "Another program holds the name of lazymkv's pipe.";
    let story = copied_to(0.62, EXPECTED);
    let away = |link: Link| story.clone().page_without(&link);
    vec![
        ("not_running", away(not_running(None, TaskState::Ready))),
        ("not_running_and_no_task", away(not_running(None, TaskState::Missing))),
        ("not_running_with_a_reason", evening().page_without(&not_running(Some(reason), TaskState::Ready))),
        ("did_not_start", away(Link::DidNotStart { reason: Some(reason.into()) })),
        ("starting", away(Link::Starting)),
        ("looking", away(Link::Looking)),
        ("unreachable", away(Link::Unreachable)),
        ("updating", away(Link::Updating)),
        ("other_version", away(other_version(true, false, false))),
        ("other_version_in_work", away(other_version(false, false, false))),
        ("other_version_asked", away(other_version(false, true, false))),
        ("other_version_restart_the_pc", away(other_version(true, false, true))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::Body;

    #[test]
    fn every_sample_has_a_name_of_its_own() {
        let samples = samples();
        let names: BTreeSet<&str> = samples.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), samples.len());
    }

    #[test]
    fn a_copy_can_be_at_every_percentage() {
        for percent in 0..=100 {
            let page = copying_at(percent);
            assert_eq!(page.bulbs.map(|bulbs| bulbs.percent), Some(percent));
            assert_eq!(page.digits.large, format!("{percent}%"));
        }
        let samples = samples();
        assert!(samples.contains(&("copying", copying_at(62))));
        assert!(samples.contains(&("copying_goes_on", copying_at(63))));
    }

    /// In a picture that would read like a fault (SP-E55).
    #[test]
    fn no_movie_is_copied_and_waits_in_one_sample() {
        for (name, page) in samples().into_iter().filter(|(_, page)| page.bulbs.is_some()) {
            for body in page.cards.iter().map(|card| &card.body) {
                let Body::Entries { entries, .. } = body else { continue };
                assert!(entries.iter().all(|entry| entry.title != page.sign.title), "{name}: {}", page.sign.title);
            }
        }
    }

    #[test]
    fn the_samples_clock_is_that_of_the_pictures() {
        assert_eq!((SampleClock.time(NOW), SampleClock.date(NOW)), ("8:18 PM".into(), "12/29/2026".into()));
        assert_eq!((SampleClock.time(at(0, 5)), SampleClock.time(at(12, 0))), ("12:05 AM".into(), "12:00 PM".into()));
    }
}
