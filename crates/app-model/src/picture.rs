//! What the engine told, kept for the page (design parts 7.3 and 8; Rulings SP-R12, SP-R13, SP-R15, SP-R29, SP-E2,
//! SP-E3, SP-E13, SP-E15, SP-E18, SP-E68, SP-E75, SP-E80). No clock: the caller gives the time.
//!
//! The engine says of each job where its disc is, and of each drive whether its disc waits in line. Three things in the
//! order of its messages matter. The notice of a job comes before the `job_update` of the same step. An `overview`
//! comes last and up to a second later, so until then what a job says of its drive counts. And a drive shows `reading`
//! for each disc that is put in, but not when the engine looks once more at a disc that lies in it, as it does after a
//! change of the settings.

use std::collections::BTreeMap;

use lazymkv_core::ipc::{
    DiscPlace, DriveState, DriveSummary, JobSummary, JobUpdate, Notification, Overview, Plain, Progress, Snapshot,
};
use lazymkv_core::job::{waiting_return, NotifyEvent, State};
use lazymkv_core::review::ReviewReason;

use crate::incoming::Incoming;

/// What the app knows of the engine, its drives and its jobs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    /// None without a connection.
    overview: Option<Overview>,
    /// By `created_unix`, then by ID.
    jobs: Vec<KnownJob>,
    /// The last progress of each job that the engine has not told of yet.
    early: BTreeMap<String, Progress>,
    /// Of an empty drive: when the app saw it become empty. Of one with a disc: when the app saw it begin to read that
    /// disc. In Unix seconds, and without the drives whose disc came or left before the app looked.
    since: BTreeMap<String, u64>,
    /// Whether the disc in a drive waits in line, where a job or a message has told it since the last overview.
    line_news: BTreeMap<String, bool>,
    /// Kept over a loss, since the engine tells of such a disc only once.
    aside: Vec<Aside>,
    was_copying: Option<String>,
    checks_ended: u64,
}

/// A job, and what the messages about it add up to.
#[derive(Clone, Debug, PartialEq)]
pub struct KnownJob {
    /// The job as the engine told it last.
    pub summary: JobSummary,
    /// How far the whole disc is, from 0.0 to 1.0; None before the first share of the running step (SP-R15).
    pub overall: Option<f64>,
    /// The action that sent the last progress, by its name on the pipe; None before the first one in this state.
    pub action: Option<String>,
    /// When the job took its present state, in Unix seconds, as far as the app can tell (SP-E13).
    pub since: u64,
    /// The app saw the copy end, and the work without the disc goes on since then (SP-R12).
    pub saw_copy_end: bool,
    /// When the app heard that its disc is in no drive any more, or that the job needs it no longer, in Unix seconds.
    /// None before that, and while the disc is in or waits in line (SP-E18).
    pub disc_left: Option<u64>,
    /// The app saw its drive begin to read another disc than the job's: the user has taken this one out, and the sign
    /// no longer tells of it (SP-E28, SP-E33). It stays so when that disc leaves too, until the job has its disc again.
    pub next_disc_came: bool,
    /// The engine took "Try again" for this failed job and left it as it was: the work on another disc comes first.
    /// Until the job takes another state (SP-E68).
    pub waits_its_turn: bool,
}

impl KnownJob {
    /// Whether its disc is in a drive or waits in line, for a job that needs it.
    fn has_its_disc(&self) -> bool {
        needs_disc(&self.summary.state) && self.summary.disc.is_some()
    }

    /// Whether the engine has its disc in `drive`, also when the job needs it no longer.
    fn lies_in(&self, drive: &str) -> bool {
        self.summary.disc == Some(DiscPlace::In) && self.summary.drive == drive
    }
}

/// A disc that no job's state tells of. The engine only sends a message about it (SP-R13).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aside {
    /// The drive the disc is in, or came out of.
    pub drive: String,
    /// What is the matter with it.
    pub kind: AsideKind,
    /// The job of the message: the one that copied the disc.
    pub job: Option<String>,
    /// That job's title.
    pub title: Option<String>,
    /// What the engine calls the disc in its message. None from an engine that sends no parts.
    pub about: Option<String>,
    /// The engine's words, without the command where it sends them in parts.
    pub said: String,
    /// The technical sentence, where the engine sends it apart.
    pub details: Option<String>,
    /// When the engine said it, in Unix seconds.
    pub at: u64,
    /// The user chose "Copy it again", so the disc has to be put in once more (SP-E3).
    pub copy_again_asked: bool,
}

/// What is the matter with an [`Aside`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsideKind {
    /// It was copied before, and comes out again.
    CopiedBefore,
    /// lazymkv could not read it, so it has no job.
    NotCopied,
    /// The drive did not let it go.
    ByHand,
}

impl Picture {
    /// The picture of an app that has heard nothing yet.
    pub fn new() -> Picture {
        Picture::default()
    }

    /// Adds what the engine says. A message of another version is not for here: the caller keeps it away.
    pub fn take(&mut self, incoming: Incoming, now_unix: u64) {
        match incoming {
            Incoming::Snapshot(snapshot) => self.take_snapshot(*snapshot, now_unix),
            Incoming::Overview(overview) => self.take_overview(*overview, now_unix),
            Incoming::Job(update) => {
                let JobUpdate { summary, .. } = *update;
                self.take_job(summary, now_unix);
            }
            Incoming::Progress(progress) => self.take_progress(progress),
            Incoming::SelfTest(selftest) => {
                if let Some(overview) = &mut self.overview {
                    overview.selftest = selftest;
                }
            }
            Incoming::Notice(notice) => self.take_notice(*notice),
            Incoming::Answer { .. } | Incoming::Stopping(_) | Incoming::OtherVersion { .. } | Incoming::Unknown => {}
        }
    }

    /// The connection was lost. Only [`Picture::was_copying`] still answers, until the next snapshot.
    pub fn forget(&mut self) {
        // A second loss without a snapshot between them knows of no job.
        if let Some(title) = self.title_being_copied() {
            self.was_copying = Some(title);
        }
        self.overview = None;
        self.jobs.clear();
        self.early.clear();
        self.since.clear();
        self.line_news.clear();
    }

    /// What the engine told last beside its jobs; None without a connection.
    pub fn overview(&self) -> Option<&Overview> {
        self.overview.as_ref()
    }

    /// The jobs, the oldest first.
    pub fn jobs(&self) -> impl Iterator<Item = &KnownJob> {
        self.jobs.iter()
    }

    /// Whether the disc of `job` is in its drive (SP-R29), for a job that needs it: one in the disc phase, or one that
    /// waits or failed there. The engine says so (SP-E80). A disc that waits in line is not in for its job yet.
    pub fn disc_in(&self, job: &KnownJob) -> bool {
        needs_disc(&job.summary.state) && job.summary.disc == Some(DiscPlace::In)
    }

    /// Whether the job `id` goes on only with its disc and that is in no drive.
    pub fn misses_disc(&self, id: &str) -> bool {
        let misses = |job: &KnownJob| needs_disc(&job.summary.state) && job.summary.disc.is_none();
        self.jobs.iter().any(|job| job.summary.id == id && misses(job))
    }

    /// When the app saw the last disc leave `drive`, in Unix seconds. None while a disc is in it, and when it was empty
    /// before the app looked.
    pub fn drive_empty_since(&self, drive: &str) -> Option<u64> {
        self.drive(drive).filter(|drive| drive.state == DriveState::Empty)?;
        self.since.get(drive).copied()
    }

    /// When the app saw `drive` begin to read the disc that is in it, in Unix seconds, for as long as that disc is in
    /// (SP-E2). None for an empty drive, and when the disc was read before the app looked.
    pub fn drive_reading_since(&self, drive: &str) -> Option<u64> {
        self.drive(drive).filter(|drive| drive.state != DriveState::Empty)?;
        self.since.get(drive).copied()
    }

    /// The drives whose disc waits for its turn (SP-E80), the one that was read first at the front. Those that the app
    /// did not see begin to read come last.
    pub fn in_line(&self) -> Vec<&DriveSummary> {
        let drives = self.overview.iter().flat_map(|overview| &overview.drives);
        let waits = |drive: &&DriveSummary| self.line_news.get(&drive.drive).copied().unwrap_or(drive.in_line);
        let mut in_line: Vec<&DriveSummary> = drives.filter(waits).collect();
        in_line.sort_by_key(|drive| self.since.get(&drive.drive).copied().unwrap_or(u64::MAX));
        in_line
    }

    /// The job whose disc waits in line in `drive`. None for a disc that gets its job only when its turn comes.
    pub fn job_in_line(&self, drive: &str) -> Option<&KnownJob> {
        let waits = |job: &&KnownJob| job.summary.disc == Some(DiscPlace::InLine) && job.summary.drive == drive;
        self.jobs.iter().find(waits)
    }

    /// The discs that no job's state tells of, at most one for each drive.
    pub fn aside(&self) -> &[Aside] {
        if self.overview.is_some() { &self.aside } else { &[] }
    }

    /// The engine agreed to copy the disc of `job` again (SP-E3).
    pub fn copy_again_asked(&mut self, job: &str) {
        for aside in self.aside.iter_mut().filter(|aside| aside.job.as_deref() == Some(job)) {
            aside.copy_again_asked = true;
        }
    }

    /// The engine agreed to try `job` again. It says so at once, and tells nothing of a job that only joins a line. One
    /// that it started has told of its new state before this answer (SP-E68).
    pub fn tries_again(&mut self, job: &str) {
        for known in self.jobs.iter_mut().filter(|known| known.summary.id == job) {
            known.waits_its_turn = matches!(known.summary.state, State::Failed { .. });
        }
    }

    /// The engine has made a check that the user asked for. It told what it found before that answer (SP-E74).
    pub fn check_ended(&mut self) {
        self.checks_ended += 1;
    }

    /// How many checks that the user asked for have ended since the app started.
    pub fn checks_ended(&self) -> u64 {
        self.checks_ended
    }

    /// The title that was being copied when the connection was lost, if its disc was in the drive; None again from the
    /// next snapshot on. Without a sure title it is the disc's own name.
    pub fn was_copying(&self) -> Option<&str> {
        self.was_copying.as_deref()
    }

    /// A connection begins. What the app has to have seen itself, such as the end of a copy, is not in a snapshot.
    fn take_snapshot(&mut self, snapshot: Snapshot, now_unix: u64) {
        self.forget();
        self.was_copying = None;
        let Snapshot { jobs, overview } = snapshot;
        self.aside.retain(|aside| aside.at >= overview.engine.started_unix);
        self.take_overview(overview, now_unix);
        for summary in jobs {
            self.take_job(summary, now_unix);
        }
    }

    fn take_overview(&mut self, overview: Overview, now_unix: u64) {
        let mut since = BTreeMap::new();
        for DriveSummary { drive, state, .. } in &overview.drives {
            let known = self.since.get(drive).copied();
            let begins = Some(now_unix);
            let before = self.drive(drive).map(|before| before.state);
            let seen = match (before, state) {
                (Some(before), now) if before == *now => known,
                // It is the same disc still.
                (Some(DriveState::Reading), DriveState::Disc) => known,
                // SP-E2: also of a drive that the app sees for the first time.
                (_, DriveState::Reading) => begins,
                (Some(_), DriveState::Empty) => begins,
                (None, DriveState::Empty) | (_, DriveState::Disc) => None,
            };
            if *state == DriveState::Reading && before != Some(DriveState::Reading) {
                // A job can still say that it has its disc: its own last step opens the drive, and is not done yet.
                let of_drive = self.jobs.iter_mut().filter(|job| job.summary.drive == *drive);
                of_drive.for_each(|job| job.next_disc_came |= job.has_its_disc() || job.disc_left.is_some());
            }
            since.extend(seen.map(|since| (drive.clone(), since)));
        }
        self.since = since;
        self.line_news.clear();
        self.aside.retain(|aside| still_counts(aside, &overview));
        self.overview = Some(overview);
    }

    fn take_job(&mut self, summary: JobSummary, now_unix: u64) {
        let early = self.early.remove(&summary.id);
        let known = self.jobs.iter().position(|job| job.summary.id == summary.id);
        let before = known.map(|at| self.jobs.remove(at));
        if summary.state == State::Discarded {
            // SP-E30: the engine copies no disc again for a deleted job.
            let id = Some(&summary.id);
            self.aside.retain(|aside| aside.kind != AsideKind::CopiedBefore || aside.job.as_ref() != id);
            return;
        }
        let had_its_disc = before.as_ref().is_some_and(KnownJob::has_its_disc);
        if let Some(KnownJob { summary: JobSummary { drive, disc: Some(DiscPlace::InLine), .. }, .. }) = &before {
            self.line_news.insert(drive.clone(), false);
        }
        if let Some(place) = summary.disc {
            self.line_news.insert(summary.drive.clone(), place == DiscPlace::InLine);
        }
        let mut job = match before {
            Some(before) if before.summary.state == summary.state => KnownJob { summary, ..before },
            before => {
                let before = before.as_ref();
                let copy_ended = before.is_some_and(|job| job.summary.state.is_disc_phase() || job.saw_copy_end);
                KnownJob {
                    overall: None,
                    action: None,
                    since: summary.updated_unix,
                    saw_copy_end: copy_ended && summary.state.is_file_phase(),
                    disc_left: before.and_then(|job| job.disc_left),
                    next_disc_came: before.is_some_and(|job| job.next_disc_came),
                    waits_its_turn: false,
                    summary,
                }
            }
        };
        match (had_its_disc, job.has_its_disc()) {
            (false, true) => (job.disc_left, job.next_disc_came) = (None, false),
            (true, false) => job.disc_left = Some(now_unix),
            (true, true) | (false, false) => {}
        }
        // A job that has the disc of a drive, or waits in line with it, tells of it from now on. But one that failed
        // does not say that its disc has to be taken out by hand.
        let has_it = job.has_its_disc();
        let failed = matches!(job.summary.state, State::Failed { .. });
        self.aside.retain(|aside| {
            let says_more = failed && aside.job.as_ref() == Some(&job.summary.id);
            aside.drive != job.summary.drive || !has_it || says_more
        });
        let place = self.jobs.partition_point(|other| age(other) < age(&job));
        self.jobs.insert(place, job);
        if let Some(progress) = early {
            self.take_progress(progress);
        }
    }

    fn take_progress(&mut self, progress: Progress) {
        let Some(job) = self.jobs.iter_mut().find(|job| job.summary.id == progress.job) else {
            self.early.insert(progress.job.clone(), progress);
            return;
        };
        if progress.overall.is_some() || job.action.as_ref() != Some(&progress.step) {
            job.overall = progress.overall;
        }
        job.action = Some(progress.step);
    }

    fn take_notice(&mut self, notice: Notification) {
        let kind = match notice.event {
            NotifyEvent::AlreadyRipped => AsideKind::CopiedBefore,
            NotifyEvent::Failed { .. } if notice.job_id.is_none() => AsideKind::NotCopied,
            NotifyEvent::EjectFailed => AsideKind::ByHand,
            // The state of a job tells of these, or they are about no disc.
            NotifyEvent::DiscDone
            | NotifyEvent::Filed
            | NotifyEvent::NeedsReview { .. }
            | NotifyEvent::Waiting { .. }
            | NotifyEvent::Resumed
            | NotifyEvent::Failed { .. }
            | NotifyEvent::FoldersClosed { .. }
            | NotifyEvent::EngineRestarted
            | NotifyEvent::NewQuestion
            | NotifyEvent::NewVersion { .. }
            | NotifyEvent::Test => return,
        };
        let Some(drive) = notice.drive else { return };
        // SP-E15: another look at the disc of a job can fail, while the job copies from it or once it has.
        if kind == AsideKind::NotCopied && self.jobs.iter().any(|job| job.lies_in(&drive)) {
            return;
        }
        let (about, said, details) = match notice.plain {
            Some(Plain { about, said, details }) => (Some(about), said, details),
            None => (None, notice.message, None),
        };
        self.line_news.insert(drive.clone(), false);
        self.aside.retain(|aside| aside.drive != drive);
        self.aside.push(Aside {
            drive,
            kind,
            job: notice.job_id,
            title: notice.title,
            about,
            said,
            details,
            at: notice.time,
            copy_again_asked: false,
        });
    }

    fn drive(&self, drive: &str) -> Option<&DriveSummary> {
        self.overview.as_ref()?.drives.iter().find(|summary| summary.drive == drive)
    }

    /// What [`Picture::was_copying`] keeps. The engine copies one disc at a time.
    fn title_being_copied(&self) -> Option<String> {
        let copies = |state: &State| {
            matches!(state, State::Planned { .. } | State::Ripping | State::Copying | State::RipVerified { .. })
        };
        let job = self.jobs.iter().find(|job| copies(&job.summary.state) && self.disc_in(job))?;
        let sure = sure_title(&job.summary).map(str::to_string);
        sure.or_else(|| self.drive(&job.summary.drive)?.label.clone())
    }
}

/// The title of `job` as far as the engine is sure of it (SP-E26); None without one, and while its reasons say that it
/// may be another movie or show.
pub fn sure_title(job: &JobSummary) -> Option<&str> {
    let doubtful = [ReviewReason::IdentityUnknown, ReviewReason::IdentityAmbiguous];
    let title = job.title.as_deref().filter(|title| !title.trim().is_empty())?;
    (!job.review_reasons.iter().any(|reason| doubtful.contains(reason))).then_some(title)
}

/// Whether `job` is held with a question that nobody has answered yet. The engine says when it has the answer (SP-E85).
pub fn asks(job: &JobSummary) -> bool {
    matches!(job.state, State::NeedsReview { .. }) && !job.answered
}

/// What the jobs are sorted by.
fn age(job: &KnownJob) -> (u64, &str) {
    (job.summary.created_unix, &job.summary.id)
}

/// Whether a job in `state` goes on only with its disc.
pub fn needs_disc(state: &State) -> bool {
    match state {
        State::Failed { from, .. } => needs_disc(from),
        _ => waiting_return(state).map_or(state.is_disc_phase(), needs_disc),
    }
}

/// Whether `aside` is still worth telling: no other disc came into its drive, one to take out by hand is in there, and
/// the disc waits neither for the user nor for its turn.
fn still_counts(aside: &Aside, overview: &Overview) -> bool {
    let drive = overview.drives.iter().find(|drive| drive.drive == aside.drive);
    let alone = match drive.map(|drive| drive.state) {
        Some(DriveState::Reading) => false,
        Some(DriveState::Disc) => true,
        Some(DriveState::Empty) | None => aside.kind != AsideKind::ByHand,
    };
    let waits = overview.discs_waiting.iter().any(|waiting| waiting.drive == aside.drive);
    alone && !waits && !drive.is_some_and(|drive| drive.in_line)
}

#[cfg(test)]
mod tests {
    use lazymkv_core::ipc::{DiscPlace, DiscWaiting, DriveSummary, EngineInfo, SelfTest, StopReason};
    use lazymkv_core::job::{FailureClass, Held, WaitReason};
    use lazymkv_core::pace::PaceKind;
    use lazymkv_core::plan::Mode;
    use lazymkv_core::settings::Settings;
    use serde_json::Value;

    use super::DriveState::{Disc, Empty, Reading};
    use super::*;
    use crate::steps::{step, Step};

    /// When the engine of these tests started.
    const STARTED: u64 = 10;
    const E: &str = "E:";
    const LIGHTHOUSE: &str = "The Paper Lighthouse";

    /// An overview of an engine whose drive E: holds `drive`.
    fn overview(drive: DriveState) -> Overview {
        let label = (drive == Disc).then(|| "PAPER_LIGHTHOUSE".to_string());
        Overview {
            settings: Settings::default(),
            problems: Vec::new(),
            secrets: BTreeMap::new(),
            selftest: SelfTest::default(),
            keep_open: Vec::new(),
            keep_news: None,
            discs_waiting: Vec::new(),
            engine: EngineInfo { version: "0.2.0".into(), started_unix: STARTED },
            drives: vec![DriveSummary { drive: E.into(), name: None, state: drive, label, in_line: false }],
            new_version: None,
        }
    }

    /// The job `id` on drive E:, whose record was last written at `updated`.
    fn job(id: &str, state: State, updated: u64) -> JobSummary {
        JobSummary {
            id: id.into(),
            state,
            title: Some(LIGHTHOUSE.into()),
            episodes: None,
            fingerprint: "f".into(),
            drive: E.into(),
            created_unix: 20,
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
    fn here(job: JobSummary) -> JobSummary {
        JobSummary { disc: Some(DiscPlace::In), ..job }
    }

    /// `job` while its disc waits for the one in work.
    fn queued(job: JobSummary) -> JobSummary {
        JobSummary { disc: Some(DiscPlace::InLine), ..job }
    }

    /// The `job_update` of `summary`.
    fn told(summary: JobSummary) -> Incoming {
        Incoming::Job(Box::new(JobUpdate { summary, plan: None, collisions: None }))
    }

    fn drive(state: DriveState) -> Incoming {
        Incoming::Overview(Box::new(overview(state)))
    }

    /// The disc in drive E: waits for the one in work.
    fn in_line() -> Incoming {
        let mut overview = overview(Disc);
        overview.drives[0].in_line = true;
        Incoming::Overview(Box::new(overview))
    }

    fn snapshot(overview: Overview, jobs: Vec<JobSummary>) -> Incoming {
        Incoming::Snapshot(Box::new(Snapshot { jobs, overview }))
    }

    fn progress(id: &str, step: &str, overall: Option<f64>) -> Incoming {
        Incoming::Progress(Progress {
            job: id.into(),
            step: step.into(),
            title: None,
            fraction: 0.5,
            overall,
            part: None,
            limit_s: None,
        })
    }

    /// A message of the engine about the disc in drive E:.
    fn notice(event: NotifyEvent, job: Option<&str>, time: u64) -> Incoming {
        Incoming::Notice(Box::new(Notification {
            event,
            job_id: job.map(str::to_string),
            fingerprint: None,
            title: job.map(|_| LIGHTHOUSE.to_string()),
            drive: Some(E.into()),
            message: "What the engine says.".into(),
            time,
            plain: None,
        }))
    }

    fn failed(class: FailureClass, from: State) -> State {
        State::Failed { class, from: Box::new(from) }
    }

    fn failed_event() -> NotifyEvent {
        NotifyEvent::Failed { class: FailureClass::Unknown }
    }

    /// A picture of an engine whose drive E: holds `state` at 50, with `jobs`.
    fn picture(state: DriveState, jobs: Vec<JobSummary>) -> Picture {
        let mut picture = Picture::new();
        picture.take(snapshot(overview(state), jobs), 50);
        picture
    }

    fn known<'a>(picture: &'a Picture, id: &str) -> &'a KnownJob {
        picture.jobs().find(|job| job.summary.id == id).unwrap_or_else(|| panic!("no job {id}"))
    }

    fn ids(picture: &Picture) -> Vec<&str> {
        picture.jobs().map(|job| job.summary.id.as_str()).collect()
    }

    fn disc_in(picture: &Picture, id: &str) -> bool {
        picture.disc_in(known(picture, id))
    }

    fn kinds(picture: &Picture) -> Vec<AsideKind> {
        picture.aside().iter().map(|aside| aside.kind).collect()
    }

    /// How far a job is, as (overall, action).
    fn share<'a>(picture: &'a Picture, id: &str) -> (Option<f64>, Option<&'a str>) {
        let job = known(picture, id);
        (job.overall, job.action.as_deref())
    }

    #[test]
    fn a_snapshot_replaces_everything() {
        let mut picture = picture(Disc, vec![job("a", State::Filed, 30), job("b", State::Ripping, 40)]);
        picture.take(notice(NotifyEvent::AlreadyRipped, Some("a"), 60), 60);
        let fresh = JobSummary { expected_disc_out_unix: Some(900), ..job("b", State::Ripping, 40) };
        picture.take(snapshot(overview(Disc), vec![fresh.clone()]), 70);
        assert_eq!(ids(&picture), ["b"]);
        assert_eq!(known(&picture, "b").summary, fresh);
        assert_eq!(kinds(&picture), [AsideKind::CopiedBefore]);

        // An engine that started after the message knows nothing of that disc.
        let mut later = overview(Disc);
        later.engine.started_unix = 61;
        picture.take(snapshot(later.clone(), Vec::new()), 80);
        assert_eq!(picture.overview(), Some(&later));
        assert_eq!((ids(&picture), picture.aside()), (vec![], &[][..]));
    }

    #[test]
    fn the_jobs_come_oldest_first() {
        let created = |id: &str, created_unix| JobSummary { created_unix, ..job(id, State::Filed, 40) };
        let mut picture = picture(Empty, vec![created("c", 30), created("b", 30), created("d", 10)]);
        picture.take(told(created("a", 20)), 50);
        picture.take(told(created("d", 10)), 60);
        assert_eq!(ids(&picture), ["d", "a", "b", "c"]);
    }

    #[test]
    fn a_progress_belongs_to_its_step() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        assert_eq!(share(&picture, "a"), (None, None));
        picture.take(progress("a", "RipTitle", Some(0.62)), 60);
        assert_eq!(share(&picture, "a"), (Some(0.62), Some("RipTitle")));
        picture.take(progress("a", "RipTitle", None), 61);
        assert_eq!(share(&picture, "a"), (Some(0.62), Some("RipTitle")));
        // The job is written again, and still copies.
        picture.take(told(job("a", State::Ripping, 62)), 62);
        assert_eq!(share(&picture, "a"), (Some(0.62), Some("RipTitle")));
        picture.take(progress("a", "VerifyFile", None), 63);
        assert_eq!(share(&picture, "a"), (None, Some("VerifyFile")));

        picture.take(progress("a", "RipTitle", Some(1.0)), 64);
        picture.take(told(job("a", State::RipVerified { after_copy: false }, 65)), 65);
        assert_eq!(share(&picture, "a"), (None, None));
    }

    /// The steps after the copy tell of their own pieces, which are no part of the disc's percentage.
    #[test]
    fn the_progress_of_a_measuring_step_is_the_check_and_no_percentage() {
        let shown = |picture: &Picture| {
            let job = known(picture, "a");
            (step(&job.summary.state, job.action.as_deref()), job.overall)
        };
        let of_step = |step: &str, part: Option<PaceKind>, limit_s: Option<u64>| {
            Incoming::Progress(Progress {
                job: "a".into(),
                step: step.into(),
                title: None,
                fraction: 0.5,
                overall: None,
                part,
                limit_s,
            })
        };
        let copied = || {
            let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
            picture.take(progress("a", "RipTitle", Some(1.0)), 60);
            assert_eq!(shown(&picture), (Some(Step::Copy), Some(1.0)));
            picture
        };
        for part in [PaceKind::Subtitles, PaceKind::Reading, PaceKind::Levels, PaceKind::Checksums] {
            let mut picture = copied();
            picture.take(of_step("ExtractSubtitleEvidence", Some(part), None), 70);
            assert_eq!(shown(&picture), (Some(Step::Check), None), "{part:?}");
        }
        let mut picture = copied();
        picture.take(of_step("MakeMenuMap", None, Some(14_400)), 70);
        assert_eq!(shown(&picture), (Some(Step::Check), None));
    }

    #[test]
    fn a_progress_before_its_job_is_kept() {
        let mut picture = picture(Disc, Vec::new());
        picture.take(progress("a", "CopyDisc", Some(0.25)), 60);
        assert_eq!(ids(&picture), [""; 0]);
        picture.take(told(job("a", State::Copying, 60)), 61);
        assert_eq!(share(&picture, "a"), (Some(0.25), Some("CopyDisc")));
    }

    #[test]
    fn the_times_are_those_of_the_last_message() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        let times = |picture: &Picture| {
            let JobSummary { expected_disc_out_unix, expected_in_library_unix, .. } = known(picture, "a").summary;
            (expected_disc_out_unix, expected_in_library_unix)
        };
        // The engine writes no record for a new time.
        let expected_disc_out_unix = Some(900);
        picture.take(told(JobSummary { expected_disc_out_unix, ..job("a", State::Ripping, 40) }), 60);
        assert_eq!(times(&picture), (Some(900), None));
        picture.take(told(job("a", State::Ripping, 40)), 70);
        assert_eq!(times(&picture), (None, None));
    }

    #[test]
    fn a_job_is_in_its_state_since_it_took_it() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        assert_eq!(known(&picture, "a").since, 40);
        picture.take(told(job("a", State::Ripping, 60)), 61);
        assert_eq!((known(&picture, "a").since, known(&picture, "a").summary.updated_unix), (40, 60));
        picture.take(told(job("a", State::RipVerified { after_copy: false }, 70)), 71);
        assert_eq!(known(&picture, "a").since, 70);
    }

    #[test]
    fn a_discarded_job_is_gone() {
        let held = State::NeedsReview { held: Held::DispositionGate };
        let mut picture = picture(Empty, vec![job("a", held, 40), job("b", State::Discarded, 40)]);
        assert_eq!(ids(&picture), ["a"]);
        picture.take(told(job("a", State::Discarded, 60)), 60);
        assert_eq!(ids(&picture), [""; 0]);
    }

    #[test]
    fn a_disc_copied_before_is_held_from_the_notice() {
        let mut picture = picture(Reading, vec![job("a", State::Filed, 40)]);
        picture.take(notice(NotifyEvent::AlreadyRipped, Some("a"), 60), 61);
        let aside = Aside {
            drive: E.into(),
            kind: AsideKind::CopiedBefore,
            job: Some("a".into()),
            title: Some(LIGHTHOUSE.into()),
            about: None,
            said: "What the engine says.".into(),
            details: None,
            at: 60,
            copy_again_asked: false,
        };
        assert_eq!(picture.aside(), [aside.clone()]);
        // The engine tells of the drive after the notice, and then the disc comes out.
        for state in [Disc, Empty] {
            picture.take(drive(state), 62);
            assert_eq!(picture.aside(), [aside.clone()], "{state:?}");
        }
        picture.take(drive(Reading), 90);
        assert_eq!(picture.aside(), []);
    }

    /// SP-R25. An engine that is older than the parts sends the whole text, as in the other tests here.
    #[test]
    fn a_notice_in_parts_is_kept_in_its_parts() {
        let mut picture = picture(Reading, Vec::new());
        let Incoming::Notice(told) = notice(failed_event(), None, 60) else { panic!("no notice") };
        let plain = Plain {
            about: "The disc in drive E".into(),
            said: "What the engine says to a program.".into(),
            details: Some("A technical sentence.".into()),
        };
        picture.take(Incoming::Notice(Box::new(Notification { plain: Some(plain.clone()), ..*told })), 60);
        let Aside { about, said, details, .. } = picture.aside()[0].clone();
        assert_eq!((about, said, details), (Some(plain.about), plain.said, plain.details));
    }

    /// SP-E3: nothing of the engine tells it.
    #[test]
    fn a_disc_to_be_copied_again_is_marked() {
        let mut picture = picture(Disc, vec![job("a", State::Filed, 40)]);
        picture.take(notice(NotifyEvent::AlreadyRipped, Some("a"), 60), 60);
        picture.copy_again_asked("b");
        assert!(!picture.aside()[0].copy_again_asked);
        picture.copy_again_asked("a");
        assert!(picture.aside()[0].copy_again_asked);
        // It goes with the disc: the next one is another matter.
        picture.take(drive(Reading), 70);
        picture.take(notice(NotifyEvent::AlreadyRipped, Some("a"), 80), 80);
        assert!(!picture.aside()[0].copy_again_asked);
    }

    #[test]
    fn a_disc_that_no_job_takes() {
        let mut picture = picture(Reading, Vec::new());
        picture.take(notice(failed_event(), None, 60), 60);
        picture.take(drive(Disc), 60);
        let aside = &picture.aside()[0];
        assert_eq!((aside.kind, aside.said.as_str()), (AsideKind::NotCopied, "What the engine says."));
        assert_eq!((aside.job.as_deref(), aside.title.as_deref()), (None, None));

        // One more look at the disc says the same again: there is still one disc in the drive.
        picture.take(notice(failed_event(), None, 70), 70);
        assert_eq!(picture.aside().iter().map(|aside| aside.at).collect::<Vec<_>>(), [70]);

        picture.take(drive(Reading), 80);
        picture.take(drive(Disc), 80);
        picture.take(notice(NotifyEvent::EjectFailed, Some("a"), 90), 90);
        assert_eq!(kinds(&picture), [AsideKind::ByHand]);
        picture.take(drive(Disc), 95);
        assert_eq!(kinds(&picture), [AsideKind::ByHand]);
        picture.take(drive(Empty), 100);
        assert_eq!(kinds(&picture), []);
    }

    /// After changed settings the engine looks at a disc again that lies in its drive, and the drive never shows
    /// `reading` for that.
    #[test]
    fn a_disc_that_is_taken_after_all_is_no_aside() {
        let refused = || {
            let mut picture = picture(Reading, Vec::new());
            picture.take(notice(failed_event(), None, 60), 60);
            picture.take(drive(Disc), 60);
            assert_eq!(kinds(&picture), [AsideKind::NotCopied]);
            picture
        };
        // By a new job, and by one that waited and is not written again for it.
        let waits = State::AwaitingSpace { return_to: Box::new(State::Ripping) };
        for has_it in [job("a", State::Detected, 70), job("a", waits.clone(), 40)] {
            let mut picture = refused();
            picture.take(told(here(has_it.clone())), 70);
            assert_eq!((kinds(&picture), disc_in(&picture, "a")), (vec![], true), "{has_it:?}");
        }
        // Its old job goes on with it when its turn comes. Else the page would tell of it twice, as "Next" too.
        let mut picture = refused();
        picture.take(told(JobSummary { disc: Some(DiscPlace::InLine), ..job("a", waits.clone(), 40) }), 70);
        assert_eq!(kinds(&picture), [], "it waits in line for its job");
        // It waits for the user, or for the disc in work.
        let waiting = DiscWaiting { drive: E.into(), label: None, reason: "a reason".into() };
        let asks = Overview { discs_waiting: vec![waiting], ..overview(Disc) };
        for (what, waits) in [("the user", Incoming::Overview(Box::new(asks))), ("its turn", in_line())] {
            let mut picture = refused();
            picture.take(waits, 70);
            assert_eq!(kinds(&picture), [], "{what}");
        }

        // The drive did not let the disc go. "Try again" copies from it once more, or waits with it.
        for goes_on in [State::Ripping, waits] {
            let mut picture = refused();
            picture.take(notice(NotifyEvent::EjectFailed, Some("a"), 80), 80);
            let stopped = || here(job("a", failed(FailureClass::MediaReadError, State::Ripping), 80));
            picture.take(told(stopped()), 80);
            picture.take(told(stopped()), 85);
            assert_eq!(kinds(&picture), [AsideKind::ByHand]);
            picture.take(told(here(job("a", goes_on.clone(), 90))), 90);
            assert_eq!(kinds(&picture), [], "{goes_on:?}");
        }
    }

    /// SP-E15: the same look at a disc that is being copied can fail. Its job goes on. So does "Take it out by hand" of
    /// one that sticks in its drive: the disc is still the job's.
    #[test]
    fn a_failed_look_at_a_disc_in_work_changes_nothing() {
        let mut copied = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        copied.take(notice(failed_event(), None, 60), 60);
        assert_eq!((kinds(&copied), disc_in(&copied, "a")), (vec![], true));

        let mut sticks = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        sticks.take(notice(NotifyEvent::EjectFailed, Some("a"), 50), 50);
        sticks.take(told(here(job("a", State::Inspecting, 50))), 50);
        sticks.take(notice(failed_event(), None, 60), 60);
        assert_eq!(kinds(&sticks), [AsideKind::ByHand]);

        // Once its disc is out, the message is about the next one.
        sticks.take(told(job("a", State::Inspecting, 50)), 70);
        sticks.take(notice(failed_event(), None, 80), 80);
        assert_eq!(kinds(&sticks), [AsideKind::NotCopied]);
    }

    #[test]
    fn only_a_disc_outside_the_jobs_is_an_aside() {
        let mut picture = picture(Disc, vec![job("a", State::Inspecting, 40)]);
        for event in [
            NotifyEvent::DiscDone,
            NotifyEvent::Filed,
            NotifyEvent::NeedsReview { reasons: Vec::new() },
            NotifyEvent::Waiting { reason: WaitReason::Space },
            NotifyEvent::Resumed,
            failed_event(),
        ] {
            picture.take(notice(event, Some("a"), 60), 60);
        }
        for event in [
            NotifyEvent::Waiting { reason: WaitReason::Answers },
            NotifyEvent::FoldersClosed { folders: Vec::new() },
            NotifyEvent::EngineRestarted,
            NotifyEvent::NewQuestion,
            NotifyEvent::NewVersion { version: "0.3.0".into() },
            NotifyEvent::Test,
        ] {
            picture.take(notice(event, None, 60), 60);
        }
        assert_eq!(kinds(&picture), []);
    }

    #[test]
    fn the_title_survives_a_loss() {
        let mut picture = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        assert_eq!(picture.was_copying(), None);
        picture.forget();
        assert_eq!((picture.overview(), ids(&picture)), (None, vec![]));
        assert_eq!(picture.was_copying(), Some(LIGHTHOUSE));
        picture.forget();
        assert_eq!(picture.was_copying(), Some(LIGHTHOUSE));
        picture.take(snapshot(overview(Disc), vec![here(job("a", State::Ripping, 40))]), 90);
        assert_eq!(picture.was_copying(), None);
        // This time the copy was done when the engine went.
        picture.take(told(here(job("a", State::Ejected { after_copy: false }, 100))), 100);
        picture.forget();
        assert_eq!(picture.was_copying(), None);
    }

    /// "Leave the disc in" is said only of a disc that is in, and by a name that is sure.
    #[test]
    fn a_disc_that_was_not_being_copied_leaves_no_title() {
        let lost = |job: JobSummary| {
            let mut picture = picture(Disc, vec![job]);
            picture.forget();
            picture.was_copying().map(str::to_string)
        };
        let of_state = |state: State| lost(here(job("a", state, 40)));
        let title = Some(LIGHTHOUSE.to_string());
        assert_eq!(of_state(State::Planned { mode: Mode::Direct }), title);
        assert_eq!(of_state(State::Copying), title);
        assert_eq!(of_state(State::RipVerified { after_copy: true }), title);
        // Its disc is out, or waits for its turn. The one in the drive is another one.
        assert_eq!(lost(job("a", State::Ripping, 40)), None);
        assert_eq!(lost(queued(job("a", State::Ripping, 40))), None);
        assert_eq!(of_state(State::Scanned), None);
        assert_eq!(of_state(State::Inspecting), None);
        let label = Some("PAPER_LIGHTHOUSE".to_string());
        for reason in [ReviewReason::IdentityUnknown, ReviewReason::IdentityAmbiguous] {
            let doubtful = JobSummary { review_reasons: vec![reason], ..job("a", State::Ripping, 40) };
            assert_eq!(lost(here(doubtful)), label, "{reason:?}");
        }
        assert_eq!(lost(here(JobSummary { title: None, ..job("a", State::Ripping, 40) })), label);
    }

    /// The engine does not tell again of a disc that no job has, so only the app can bring it back. What the app has to
    /// have seen itself does not come back: it did not look for a while.
    #[test]
    fn a_loss_keeps_only_what_the_engine_does_not_say_again() {
        let ejected = State::Ejected { after_copy: false };
        let mut before = picture(Disc, vec![here(job("a", State::RipVerified { after_copy: false }, 40))]);
        before.take(told(here(job("a", ejected.clone(), 55))), 55);
        before.take(progress("b", "CopyDisc", Some(0.5)), 56);
        before.take(told(job("a", ejected.clone(), 55)), 57);
        before.take(drive(Empty), 57);
        before.take(drive(Reading), 58);
        before.take(notice(NotifyEvent::AlreadyRipped, Some("c"), 60), 60);
        before.take(drive(Disc), 60);
        before.take(drive(Empty), 65);
        before.copy_again_asked("c");
        before.forget();
        assert_eq!((before.aside(), before.drive_empty_since(E)), (&[][..], None));

        let after = |state: DriveState, jobs: Vec<JobSummary>| {
            let mut picture = before.clone();
            picture.take(snapshot(overview(state), jobs), 70);
            picture
        };
        let elsewhere = JobSummary { drive: "F:".into(), ..here(job("b", State::Copying, 60)) };
        let same = after(Empty, vec![job("a", ejected.clone(), 55), elsewhere]);
        assert_eq!(kinds(&same), [AsideKind::CopiedBefore]);
        assert!(same.aside()[0].copy_again_asked);
        assert!(!known(&same, "a").saw_copy_end);
        assert_eq!(share(&same, "b"), (None, None));
        assert_eq!(same.drive_empty_since(E), None);

        // Another disc came meanwhile.
        assert_eq!(kinds(&after(Reading, Vec::new())), []);
        assert_eq!(kinds(&after(Disc, vec![here(job("d", State::Ripping, 66))])), []);
        // A job that waits for its disc has not got it.
        assert_eq!(kinds(&after(Disc, vec![job("d", State::Ripping, 66)])), [AsideKind::CopiedBefore]);
    }

    /// SP-E80: the engine says it of the job, whatever the last overview says of the drive.
    #[test]
    fn a_disc_that_left_is_not_in_work() {
        let mut picture = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        assert!(disc_in(&picture, "a"));
        picture.take(told(job("a", State::Ripping, 40)), 60);
        assert!(!disc_in(&picture, "a"));
        picture.take(drive(Empty), 61);
        assert!(!disc_in(&picture, "a"));
        picture.take(told(here(job("b", State::Ripping, 80))), 80);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true));
        // The first disc is put in again, and has to wait for the second one.
        picture.take(told(queued(job("a", State::Ripping, 40))), 85);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true));
        picture.take(told(job("b", State::Ripping, 80)), 90);
        picture.take(told(here(job("a", State::Ripping, 90))), 90);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (true, false));

        // The job's own last step opens the drive, and the drive can say so before the step is done.
        picture.take(drive(Empty), 95);
        assert!(disc_in(&picture, "a"));
        // A drive that the engine does not list.
        let elsewhere = JobSummary { drive: "F:".into(), ..job("c", State::Ripping, 95) };
        picture.take(told(elsewhere), 95);
        assert!(!disc_in(&picture, "c") && disc_in(&picture, "a"));
    }

    /// SP-E14: the work on a disc that is out goes on while the next one is copied from the same drive.
    #[test]
    fn the_job_of_an_earlier_disc_does_not_claim_the_next_one() {
        for state in [
            State::Remuxing,
            State::Filed,
            State::NeedsReview { held: Held::DispositionGate },
            State::AwaitingShare { return_to: Box::new(State::Remuxing) },
            failed(FailureClass::Unknown, State::Verified),
        ] {
            let mut picture = picture(Disc, vec![here(job("b", State::Ripping, 40))]);
            picture.take(told(job("a", state.clone(), 60)), 60);
            assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true), "{state:?}");
            // Such a job needs no disc, also while its own one is still in the drive.
            picture.take(told(here(job("a", state.clone(), 60))), 61);
            assert!(!disc_in(&picture, "a"), "{state:?}");
        }
        // One that stopped with its disc in the drive has it still.
        for state in [
            State::AwaitingSpace { return_to: Box::new(State::Ripping) },
            failed(FailureClass::Unknown, State::Ripping),
        ] {
            let mut picture = picture(Disc, vec![job("b", State::Ripping, 40)]);
            picture.take(told(here(job("a", state.clone(), 60))), 60);
            assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (true, false), "{state:?}");
        }
    }

    /// SP-E80: an engine start writes every unfinished job again within a second or two, also one whose disc is out. So
    /// neither the times nor the order of the jobs say whose disc it is. The snapshot does.
    #[test]
    fn after_an_engine_start_only_one_job_has_the_disc() {
        let claims = |picture: &Picture| (disc_in(picture, "old"), disc_in(picture, "young"));
        for (has_it, expected) in [("old", (true, false)), ("young", (false, true))] {
            // The second job is the younger one by its creation, and with one creation by its ID.
            for (created, written) in [(30, 40), (20, 40), (30, 41)] {
                let with_its_disc = |job: JobSummary| if job.id == has_it { here(job) } else { job };
                let young = |state| JobSummary { created_unix: created, ..job("young", state, written) };
                let jobs = |state: State| [job("old", state.clone(), 40), young(state)].map(with_its_disc);
                let mut picture = picture(Disc, jobs(State::Ripping).into());
                assert_eq!(claims(&picture), expected, "{has_it} {created} {written}");
                picture.take(progress(has_it, "RipTitle", Some(0.5)), 60);
                assert_eq!(claims(&picture), expected, "{has_it} {created} {written}");
                // The copy ends.
                let ended = jobs(State::RipVerified { after_copy: false });
                picture.take(told(ended.into_iter().find(|job| job.id == has_it).unwrap()), 61);
                assert_eq!(claims(&picture), expected, "{has_it} {created} {written}");
            }
        }
    }

    /// A message about the disc in a drive counts until a job has its own disc there, however old the job's record is.
    #[test]
    fn a_message_about_a_disc_ends_when_a_job_has_its_own() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        picture.take(notice(NotifyEvent::AlreadyRipped, Some("b"), 60), 60);
        // The job is sent again with another expected time.
        picture.take(told(job("a", State::Ripping, 40)), 65);
        assert_eq!((disc_in(&picture, "a"), kinds(&picture)), (false, vec![AsideKind::CopiedBefore]));
        picture.take(told(here(job("a", State::Ripping, 50))), 71);
        assert_eq!((disc_in(&picture, "a"), kinds(&picture)), (true, vec![]));
        picture.take(progress("a", "RipTitle", Some(0.5)), 72);
        assert_eq!((disc_in(&picture, "a"), kinds(&picture)), (true, vec![]));
    }

    /// SP-E19: an old job that is not over has none of the discs that come into its drive but its own.
    #[test]
    fn a_job_does_not_claim_a_disc_that_came_in_after_it() {
        for state in [State::Ripping, failed(FailureClass::MediaReadError, State::Ripping)] {
            let later_disc = || {
                let mut picture = picture(Empty, vec![job("old", state.clone(), 40)]);
                picture.take(drive(Reading), 60);
                picture
            };
            let copied = || {
                let mut picture = later_disc();
                picture.take(told(here(job("new", State::Ripping, 70))), 70);
                picture.take(drive(Disc), 70);
                picture
            };
            // The drive reports the disc of a finished copy gone only after the job.
            let mut ejected = copied();
            ejected.take(told(here(job("new", State::RipVerified { after_copy: false }, 80))), 80);
            ejected.take(told(here(job("new", State::Ejected { after_copy: false }, 90))), 90);
            assert!(!disc_in(&ejected, "old"), "after the eject: {state:?}");

            // It waits for its turn.
            let mut queued = later_disc();
            queued.take(in_line(), 70);
            queued.take(in_line(), 80);
            assert!(!disc_in(&queued, "old"), "queued: {state:?}");

            let mut deleted = copied();
            deleted.take(told(here(job("new", failed(FailureClass::Unknown, State::Ripping), 80))), 80);
            deleted.take(told(job("new", State::Discarded, 90)), 90);
            assert!(!disc_in(&deleted, "old"), "deleted: {state:?}");

            // Its own disc comes in.
            deleted.take(drive(Empty), 100);
            deleted.take(drive(Reading), 110);
            deleted.take(told(here(job("old", State::Ripping, 120))), 120);
            deleted.take(drive(Disc), 120);
            assert!(disc_in(&deleted, "old"), "back: {state:?}");
        }
    }

    /// SP-E18: the sign tells of a failed job for a while after its disc left, and not again after each later disc.
    #[test]
    fn a_job_knows_when_its_own_disc_left() {
        let left = |picture: &Picture| known(picture, "a").disc_left;
        let unread = |updated| job("a", failed(FailureClass::MediaReadError, State::Ripping), updated);
        let mut picture = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        assert_eq!(left(&picture), None);
        // A read error: the disc is out, and the drive says so a moment later.
        picture.take(told(unread(60)), 60);
        picture.take(drive(Empty), 61);
        picture.take(drive(Empty), 66);
        assert_eq!(left(&picture), Some(60));

        // Another disc comes and goes.
        let ejected = || job("b", State::Ejected { after_copy: false }, 90);
        picture.take(drive(Reading), 70);
        picture.take(told(here(job("b", State::Ripping, 80))), 80);
        picture.take(drive(Disc), 80);
        picture.take(told(here(ejected())), 90);
        picture.take(told(ejected()), 95);
        picture.take(drive(Empty), 95);
        assert_eq!((left(&picture), known(&picture, "b").disc_left), (Some(60), Some(90)));

        // Its own disc is put in again, and taken out while it waits for its turn.
        picture.take(drive(Reading), 100);
        assert_eq!(left(&picture), Some(60));
        picture.take(told(queued(unread(60))), 104);
        assert_eq!(left(&picture), None);
        picture.take(told(unread(60)), 106);
        assert_eq!(left(&picture), Some(106));
        picture.take(told(here(job("a", State::Ripping, 110))), 110);
        assert_eq!(left(&picture), None);
        picture.take(told(job("a", State::Ripping, 110)), 120);
        assert_eq!(left(&picture), Some(120));

        // What the app did not see itself, it does not know.
        let again = vec![job("a", State::Ripping, 110)];
        picture.take(snapshot(overview(Empty), again), 130);
        assert_eq!(left(&picture), None);
    }

    #[test]
    fn a_finished_copy_has_lost_its_disc() {
        let ejected = || job("a", State::Ejected { after_copy: false }, 60);
        let mut picture = picture(Disc, vec![here(job("a", State::RipVerified { after_copy: false }, 40))]);
        picture.take(told(here(ejected())), 61);
        assert_eq!(known(&picture, "a").disc_left, Some(61));
        // The work goes on, and the time stays.
        picture.take(told(ejected()), 63);
        picture.take(drive(Empty), 63);
        picture.take(told(job("a", State::Inspecting, 70)), 70);
        assert_eq!(known(&picture, "a").disc_left, Some(61));
    }

    /// No other message says that the disc in a drive is not the job's (SP-E80).
    #[test]
    fn only_the_jobs_own_message_takes_its_disc_away() {
        let noted = |picture: &Picture| (disc_in(picture, "a"), known(picture, "a").disc_left);
        let elsewhere = JobSummary { drive: "F:".into(), ..job("b", State::Ripping, 30) };
        for (what, message) in [
            ("the drive", drive(Empty)),
            ("the drive reads the next disc", drive(Reading)),
            ("another job", told(job("c", State::Ripping, 60))),
            ("a progress of another job", progress("b", "RipTitle", Some(0.5))),
            ("a message about its drive", notice(failed_event(), None, 60)),
        ] {
            let mut picture = picture(Disc, vec![here(job("a", State::Ripping, 40)), elsewhere.clone()]);
            picture.take(message, 60);
            assert_eq!(noted(&picture), (true, None), "{what}");
            picture.take(told(job("a", State::Ripping, 40)), 61);
            assert_eq!(noted(&picture), (false, Some(61)), "{what}");
        }
    }

    #[test]
    fn a_disc_that_no_job_has_is_not_in_work() {
        let a = || job("a", State::Ripping, 40);
        let mut told_later = picture(Empty, vec![a()]);
        told_later.take(drive(Reading), 50);
        told_later.take(notice(NotifyEvent::AlreadyRipped, Some("b"), 60), 60);
        told_later.take(drive(Disc), 60);
        assert_eq!((kinds(&told_later), disc_in(&told_later, "a")), (vec![AsideKind::CopiedBefore], false));

        let waiting = DiscWaiting { drive: E.into(), label: None, reason: "a reason".into() };
        let waits = Overview { discs_waiting: vec![waiting], ..overview(Disc) };
        let mut waiting = Picture::new();
        waiting.take(snapshot(waits, vec![a()]), 60);
        assert!(!disc_in(&waiting, "a"));

        // The drive did not let go of the disc of the job that is asked for: it is in, so "Try again" works. The engine
        // writes the job before it sends the message, so the message can be a second younger.
        let mut by_hand = picture(Disc, vec![here(a())]);
        by_hand.take(notice(NotifyEvent::EjectFailed, Some("a"), 61), 61);
        by_hand.take(told(here(job("a", failed(FailureClass::MediaReadError, State::Ripping), 60))), 60);
        assert_eq!((kinds(&by_hand), disc_in(&by_hand, "a")), (vec![AsideKind::ByHand], true));
    }

    /// The engine says that a job has the disc a moment before it says that the drive has read it.
    #[test]
    fn a_job_has_its_disc_before_the_drive_says_so() {
        let mut picture = picture(Empty, vec![job("a", State::Ripping, 40)]);
        picture.take(drive(Reading), 60);
        assert!(!disc_in(&picture, "a"), "nobody knows yet which disc that is");
        picture.take(told(here(job("b", State::Detected, 70))), 70);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true));
        picture.take(drive(Disc), 71);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true));
    }

    /// SP-E80: the engine names the discs that wait for the one in work, but not since when.
    #[test]
    fn the_discs_in_line_are_in_the_order_in_which_they_came() {
        let shows = |drives: &[(&str, DriveState, bool)]| Overview {
            drives: drives
                .iter()
                .map(|(id, state, in_line)| DriveSummary {
                    drive: id.to_string(),
                    name: None,
                    state: *state,
                    label: None,
                    in_line: *in_line,
                })
                .collect(),
            ..overview(Disc)
        };
        let next = |picture: &Picture| -> Vec<String> {
            picture.in_line().into_iter().map(|drive| drive.drive.clone()).collect()
        };
        // The first of them was there before the app looked, and "E:" holds the one in work.
        let mut picture = Picture::new();
        let before = [("D:", Disc, true), (E, Disc, false), ("F:", Empty, false), ("G:", Empty, false)];
        picture.take(snapshot(shows(&before), vec![here(job("a", State::Ripping, 40))]), 50);
        assert_eq!(next(&picture), ["D:"]);
        for (at, drives) in [
            (60, [("D:", Disc, true), (E, Disc, false), ("F:", Empty, false), ("G:", Reading, false)]),
            (70, [("D:", Disc, true), (E, Disc, false), ("F:", Reading, false), ("G:", Disc, true)]),
            (80, [("D:", Disc, true), (E, Disc, false), ("F:", Disc, true), ("G:", Disc, true)]),
        ] {
            picture.take(Incoming::Overview(Box::new(shows(&drives))), at);
        }
        assert_eq!(next(&picture), ["G:", "F:", "D:"]);
        picture.forget();
        assert_eq!(next(&picture), [""; 0]);
    }

    #[test]
    fn the_end_of_a_copy_is_seen_once() {
        let held = || State::NeedsReview { held: Held::DispositionGate };
        let decided = || State::Decided { approved: None };
        // Whether the app says so after each of the states, the first of them in a snapshot.
        let seen = |states: Vec<State>| {
            let mut states = states.into_iter().map(|state| job("a", state, 40));
            let mut picture = picture(Disc, vec![states.next().unwrap()]);
            let mut seen = vec![known(&picture, "a").saw_copy_end];
            for state in states {
                picture.take(told(state), 60);
                seen.push(known(&picture, "a").saw_copy_end);
            }
            seen
        };
        let verified = || State::RipVerified { after_copy: false };
        let ejected = || State::Ejected { after_copy: false };
        assert_eq!(
            seen(vec![verified(), ejected(), ejected(), State::Inspecting, held(), decided(), State::Remuxing]),
            [false, true, true, true, false, false, false]
        );
        assert_eq!(seen(vec![State::Inspecting, decided()]), [false, false]);
        assert_eq!(seen(vec![decided(), held(), decided()]), [false, false, false]);
        assert_eq!(seen(vec![verified(), ejected(), State::Filed]), [false, true, false]);
        assert_eq!(seen(vec![State::Ripping, failed(FailureClass::Unknown, State::Ripping)]), [false, false]);
    }

    /// SP-E30: the engine copies nothing again for a job that is deleted.
    #[test]
    fn a_deleted_job_takes_its_copied_before_with_it() {
        let after = |event: NotifyEvent, deleted: &str| {
            let states = [State::Filed, failed(FailureClass::Unknown, State::Remuxing)];
            let jobs = ["b", "a"].into_iter().zip(states).map(|(id, state)| job(id, state, 40)).collect();
            let mut picture = picture(Disc, jobs);
            picture.take(notice(event, Some("a"), 60), 60);
            picture.take(told(job(deleted, State::Discarded, 70)), 70);
            kinds(&picture)
        };
        assert_eq!(after(NotifyEvent::AlreadyRipped, "a"), []);
        assert_eq!(after(NotifyEvent::AlreadyRipped, "b"), [AsideKind::CopiedBefore]);
        assert_eq!(after(NotifyEvent::EjectFailed, "a"), [AsideKind::ByHand]);
    }

    /// SP-E28 and SP-E33.
    #[test]
    fn the_next_disc_is_noted_with_the_job_before_it() {
        let ejected = |updated| job("a", State::Ejected { after_copy: false }, updated);
        let came = |picture: &Picture| known(picture, "a").next_disc_came;
        // The next disc is read in the second in which the copy ended.
        let mut quick = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        quick.take(told(here(ejected(60))), 60);
        quick.take(told(ejected(60)), 60);
        assert_eq!((came(&quick), known(&quick, "a").disc_left), (false, Some(60)));
        quick.take(drive(Reading), 60);
        assert!(came(&quick));
        // It leaves too, and the first job goes on.
        quick.take(drive(Empty), 61);
        quick.take(told(job("a", State::Inspecting, 62)), 62);
        assert!(came(&quick));
        // It is read before the app hears that the copy ended.
        let mut late = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        late.take(drive(Reading), 60);
        late.take(told(ejected(60)), 61);
        assert!(came(&late));
        // The app did not see the disc go, so it cannot tell which one the drive reads.
        let mut unseen = picture(Empty, vec![job("a", State::Ripping, 40)]);
        unseen.take(told(ejected(60)), 60);
        unseen.take(drive(Reading), 70);
        assert_eq!((came(&unseen), known(&unseen, "a").disc_left), (false, None));
        // It was the job's own disc, and the copy goes on.
        let mut back = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        back.take(told(job("a", State::Ripping, 40)), 60);
        back.take(drive(Empty), 60);
        back.take(drive(Reading), 70);
        assert!(came(&back));
        back.take(told(here(job("a", State::Ripping, 80))), 80);
        assert_eq!((came(&back), disc_in(&back, "a")), (false, true));
    }

    #[test]
    fn a_notice_before_its_job_update() {
        let mut picture = picture(Disc, vec![here(job("a", State::Ripping, 40))]);
        picture.take(notice(failed_event(), Some("a"), 60), 60);
        picture.take(notice(NotifyEvent::EjectFailed, Some("a"), 60), 60);
        picture.take(told(here(job("a", failed(FailureClass::MediaReadError, State::Ripping), 60))), 60);
        assert_eq!((ids(&picture), kinds(&picture)), (vec!["a"], vec![AsideKind::ByHand]));
        assert_eq!(picture.aside()[0].job.as_deref(), Some("a"));
    }

    #[test]
    fn a_drive_that_empties_is_remembered() {
        let mut picture = picture(Empty, Vec::new());
        assert_eq!(picture.drive_empty_since(E), None);
        picture.take(drive(Disc), 90);
        assert_eq!(picture.drive_empty_since(E), None);
        picture.take(drive(Empty), 100);
        picture.take(drive(Empty), 110);
        assert_eq!(picture.drive_empty_since(E), Some(100));
        assert_eq!(picture.drive_empty_since("F:"), None);
        // A drive that is gone and comes back without a disc.
        picture.take(Incoming::Overview(Box::new(Overview { drives: Vec::new(), ..overview(Empty) })), 120);
        assert_eq!(picture.drive_empty_since(E), None);
        picture.take(drive(Empty), 130);
        assert_eq!(picture.drive_empty_since(E), None);
    }

    /// SP-E2, SP-E19: the engine sends no time for it. The time stays while the job reads on.
    #[test]
    fn a_drive_reads_since_the_app_saw_it_begin() {
        let mut picture = picture(Empty, Vec::new());
        assert_eq!(picture.drive_reading_since(E), None);
        picture.take(drive(Reading), 60);
        picture.take(drive(Reading), 65);
        assert_eq!((picture.drive_reading_since(E), picture.drive_empty_since(E)), (Some(60), None));
        for at in [80, 85] {
            picture.take(drive(Disc), at);
            assert_eq!((picture.drive_reading_since(E), picture.drive_empty_since(E)), (Some(60), None));
        }
        picture.take(drive(Empty), 90);
        assert_eq!((picture.drive_reading_since(E), picture.drive_empty_since(E)), (None, Some(90)));
        picture.take(drive(Reading), 100);
        assert_eq!(picture.drive_reading_since(E), Some(100));

        // A snapshot does not say when. An app that starts in the middle of the reading counts from its own start.
        picture.take(snapshot(overview(Disc), Vec::new()), 110);
        assert_eq!(picture.drive_reading_since(E), None);
        picture.take(snapshot(overview(Reading), Vec::new()), 120);
        assert_eq!(picture.drive_reading_since(E), Some(120));
    }

    #[test]
    fn a_check_that_ended_is_the_last_one() {
        let selftest = SelfTest { checks: Vec::new(), finished_unix: Some(60) };
        let mut picture = Picture::new();
        picture.take(Incoming::SelfTest(selftest.clone()), 40);
        assert_eq!(picture.overview(), None);
        picture.take(snapshot(overview(Empty), Vec::new()), 50);
        picture.take(Incoming::SelfTest(selftest.clone()), 60);
        assert_eq!(picture.overview(), Some(&Overview { selftest, ..overview(Empty) }));
    }

    #[test]
    fn what_concerns_the_connection_changes_nothing() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        let before = picture.clone();
        for incoming in [
            Incoming::Answer { id: 1, result: Ok(Value::Null) },
            Incoming::Stopping(StopReason::Restart),
            Incoming::OtherVersion { version: None, same_protocol: true, working: true },
            Incoming::Unknown,
        ] {
            picture.take(incoming, 60);
        }
        assert_eq!(picture, before);
    }

    #[test]
    fn a_clock_that_is_set_back_stops_nothing() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        picture.take(progress("a", "RipTitle", Some(0.5)), 3);
        picture.take(notice(NotifyEvent::EjectFailed, Some("a"), 2), 2);
        picture.take(told(job("a", State::Ejected { after_copy: false }, 1)), 1);
        picture.take(drive(Empty), 0);
        assert_eq!((picture.drive_empty_since(E), known(&picture, "a").since), (Some(0), 1));
        assert!(known(&picture, "a").saw_copy_end);
    }
}
