//! What the engine told, kept for the page (design parts 7.3 and 8; Rulings SP-R12, SP-R13, SP-R15, SP-R29, SP-E2,
//! SP-E3, SP-E13 to SP-E16, SP-E18, SP-E19, SP-E68, SP-E75). No clock: the caller gives the time.
//!
//! The engine never says whose disc a drive holds, so the app has to tell it from what came last
//! ([`Picture::disc_in`]). For that and the rest three things in the order of the engine's messages matter. The notice
//! of a job comes before the `job_update` of the same step. An `overview` comes last and up to a second later, so a job
//! can have its disc while the drive still counts as reading. And a drive shows `reading` for each disc that is put in,
//! but not when the engine looks once more at a disc that lies in it, as it does after a change of the settings.

use std::collections::BTreeMap;

use lazymkv_core::ipc::{
    DriveState, DriveSummary, JobSummary, JobUpdate, Notification, Overview, Plain, Progress, Snapshot,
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
    /// disc. Without the drives whose disc came or left before the app looked.
    since: BTreeMap<String, Since>,
    /// Kept over a loss, since the engine tells of such a disc only once.
    aside: Vec<Aside>,
    was_copying: Option<String>,
    checks_ended: u64,
}

/// Since when a drive is empty, or has the disc that is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Since {
    /// In Unix seconds.
    at: u64,
    /// The engine has told of that disc. It stays so when what it told is taken back, as when its job is deleted
    /// (SP-E75).
    told: bool,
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
    /// When the app saw its disc go, in Unix seconds: from then on [`Picture::disc_in`] is false. None before that, and
    /// while the disc is in (SP-E18).
    pub disc_left: Option<u64>,
    /// Since its disc went, the app saw its drive begin to read one: the user has taken this one out, and the sign no
    /// longer tells of it (SP-E28, SP-E33). It stays so when that disc leaves too, until the job has its disc again.
    pub next_disc_came: bool,
    /// The engine took "Try again" for this failed job and left it as it was: the work on another disc comes first.
    /// Until the job takes another state (SP-E68).
    pub waits_its_turn: bool,
    /// What [`Picture::disc_in`] said after the last message.
    disc_was_in: bool,
    /// When the app heard the last progress of its disc phase, in Unix seconds.
    last_progress: Option<u64>,
}

impl KnownJob {
    /// When the engine last said something of the job that tells whose disc is in the drive (SP-E16). An engine start
    /// writes every unfinished job again, also one whose disc is out; only the one that is being copied goes on.
    fn last_word(&self) -> u64 {
        self.last_progress.map_or(self.summary.updated_unix, |at| at.max(self.summary.updated_unix))
    }

    /// Of two jobs that need a disc, the one with the greater claim has the disc of their drive (SP-E16).
    fn claim(&self) -> (u64, u64, &str) {
        (self.last_word(), self.summary.created_unix, &self.summary.id)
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
            Incoming::Progress(progress) => self.take_progress(progress, now_unix),
            Incoming::SelfTest(selftest) => {
                if let Some(overview) = &mut self.overview {
                    overview.selftest = selftest;
                }
            }
            Incoming::Notice(notice) => self.take_notice(*notice),
            Incoming::Answer { .. } | Incoming::Stopping(_) | Incoming::OtherVersion { .. } | Incoming::Unknown => {}
        }
        self.note_discs(now_unix);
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
    /// waits or failed there. The disc is the one of the job, the message or the waiting disc that came last, and no
    /// job has a disc that came in after its last word (SP-E16, SP-E19).
    pub fn disc_in(&self, job: &KnownJob) -> bool {
        let JobSummary { id, drive, state, .. } = &job.summary;
        let holds_a_disc = self.drive(drive).is_some_and(|drive| drive.state != DriveState::Empty);
        let came_after_it = self.since.get(drive).is_some_and(|since| since.at > job.last_word());
        // SP-E14: the work on a disc that came out goes on while its drive has the next one, so such a job claims none.
        let of_another_job = |other: &KnownJob| {
            other.summary.id != *id
                && other.summary.drive == *drive
                && needs_disc(&other.summary.state)
                && other.claim() > job.claim()
        };
        let of_no_job = |aside: &Aside| {
            aside.drive == *drive && aside.job.as_ref() != Some(id) && aside.at > job.last_word()
        };
        holds_a_disc
            && needs_disc(state)
            && !came_after_it
            && !self.overview.as_ref().is_some_and(|overview| waits_in(overview, drive))
            && !self.jobs.iter().any(of_another_job)
            && !self.aside.iter().any(of_no_job)
    }

    /// When the app saw the last disc leave `drive`, in Unix seconds. None while a disc is in it, and when it was empty
    /// before the app looked.
    pub fn drive_empty_since(&self, drive: &str) -> Option<u64> {
        self.drive(drive).filter(|drive| drive.state == DriveState::Empty)?;
        self.since.get(drive).map(|since| since.at)
    }

    /// When the app saw `drive` begin to read the disc that is in it, in Unix seconds, for as long as that disc is in
    /// (SP-E2, SP-E19). None for an empty drive, and when the disc was read before the app looked.
    pub fn drive_reading_since(&self, drive: &str) -> Option<u64> {
        self.drive(drive).filter(|drive| drive.state != DriveState::Empty)?;
        self.since.get(drive).map(|since| since.at)
    }

    /// The drives with a disc that is read and that the engine has not told of, the one that was read first at the
    /// front (SP-E75). While another disc is in work the engine lets the next one wait without a word.
    pub fn untold(&self) -> Vec<&DriveSummary> {
        let drives = self.overview.iter().flat_map(|overview| &overview.drives);
        let read = drives.filter(|drive| drive.state == DriveState::Disc);
        let since = read.filter_map(|drive| Some((self.since.get(&drive.drive)?, drive)));
        let mut untold: Vec<_> = since.filter(|(since, _)| !since.told).collect();
        untold.sort_by_key(|(since, _)| since.at);
        untold.into_iter().map(|(_, drive)| drive).collect()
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
            let begins = Some(Since { at: now_unix, told: false });
            let seen = match (self.drive(drive).map(|before| before.state), state) {
                (Some(before), now) if before == *now => known,
                // It is the same disc still.
                (Some(DriveState::Reading), DriveState::Disc) => known,
                // SP-E2: also of a drive that the app sees for the first time.
                (_, DriveState::Reading) => begins,
                (Some(_), DriveState::Empty) => begins,
                (None, DriveState::Empty) | (_, DriveState::Disc) => None,
            };
            since.extend(seen.map(|since| (drive.clone(), since)));
        }
        self.since = since;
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
        let job = match before {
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
                    disc_was_in: before.is_some_and(|job| job.disc_was_in),
                    last_progress: before.and_then(|job| job.last_progress),
                    summary,
                }
            }
        };
        // A job that works with the disc of a drive tells of it from now on.
        self.aside.retain(|aside| {
            aside.drive != job.summary.drive || !job.summary.state.is_disc_phase() || job.last_word() < aside.at
        });
        let place = self.jobs.partition_point(|other| age(other) < age(&job));
        self.jobs.insert(place, job);
        if let Some(progress) = early {
            self.take_progress(progress, now_unix);
        }
    }

    fn take_progress(&mut self, progress: Progress, now_unix: u64) {
        let Some(job) = self.jobs.iter_mut().find(|job| job.summary.id == progress.job) else {
            self.early.insert(progress.job.clone(), progress);
            return;
        };
        if progress.overall.is_some() || job.action.as_ref() != Some(&progress.step) {
            job.overall = progress.overall;
        }
        job.action = Some(progress.step);
        if job.summary.state.is_disc_phase() {
            job.last_progress = Some(now_unix);
        }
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
        // SP-E15: another look at the disc of a job can fail while the job copies from it. The job still has it.
        let has_a_job = self.jobs.iter().any(|job| job.summary.drive == drive && self.disc_in(job));
        if kind == AsideKind::NotCopied && has_a_job {
            return;
        }
        let (about, said, details) = match notice.plain {
            Some(Plain { about, said, details }) => (Some(about), said, details),
            None => (None, notice.message, None),
        };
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

    /// Notes of each job when its disc went (SP-E18), and whether its drive has read another one since (SP-E28,
    /// SP-E33); and of each drive whether anything has told of its disc (SP-E75). After every message, since each kind
    /// of them can say so.
    fn note_discs(&mut self, now_unix: u64) {
        let of_job = |drive: &str| self.jobs.iter().any(|job| job.summary.drive == drive && self.disc_in(job));
        let of_no_job = |drive: &str| self.aside.iter().any(|aside| aside.drive == drive);
        let waits = |drive: &str| self.overview.as_ref().is_some_and(|overview| waits_in(overview, drive));
        let told = self.since.keys().map(|drive| of_job(drive) || of_no_job(drive) || waits(drive));
        let told: Vec<bool> = told.collect();
        for (since, told) in self.since.values_mut().zip(told) {
            since.told |= told;
        }
        let look = |job: &KnownJob| (self.disc_in(job), self.drive_reading_since(&job.summary.drive));
        let looks: Vec<_> = self.jobs.iter().map(look).collect();
        for (job, (in_now, reads_since)) in self.jobs.iter_mut().zip(looks) {
            if in_now {
                job.disc_left = None;
                job.next_disc_came = false;
            } else if job.disc_was_in {
                job.disc_left = Some(now_unix);
            }
            job.disc_was_in = in_now;
            // Within one second the disc went first: no drive reads the next one before that.
            job.next_disc_came |= job.disc_left.zip(reads_since).is_some_and(|(left, reads)| reads >= left);
        }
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

/// Whether the disc in `drive` waits without a job.
fn waits_in(overview: &Overview, drive: &str) -> bool {
    overview.discs_waiting.iter().any(|waiting| waiting.drive == drive)
}

/// Whether `aside` is still worth telling: no other disc came into its drive, and one to take out by hand is in there.
fn still_counts(aside: &Aside, overview: &Overview) -> bool {
    let drive = overview.drives.iter().find(|drive| drive.drive == aside.drive);
    let alone = match drive.map(|drive| drive.state) {
        Some(DriveState::Reading) => false,
        Some(DriveState::Disc) => true,
        Some(DriveState::Empty) | None => aside.kind != AsideKind::ByHand,
    };
    alone && !waits_in(overview, &aside.drive)
}

#[cfg(test)]
mod tests {
    use lazymkv_core::ipc::{DiscWaiting, DriveSummary, EngineInfo, SelfTest, StopReason};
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
            drives: vec![DriveSummary { drive: E.into(), name: None, state: drive, label }],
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
        }
    }

    /// The `job_update` of `summary`.
    fn told(summary: JobSummary) -> Incoming {
        Incoming::Job(Box::new(JobUpdate { summary, plan: None, collisions: None }))
    }

    fn drive(state: DriveState) -> Incoming {
        Incoming::Overview(Box::new(overview(state)))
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
        let mut picture = refused();
        picture.take(told(job("a", State::Detected, 70)), 70);
        assert_eq!(kinds(&picture), []);
        assert!(disc_in(&picture, "a"));

        let mut picture = refused();
        let waiting = DiscWaiting { drive: E.into(), label: None, reason: "a reason".into() };
        let waits = Overview { discs_waiting: vec![waiting], ..overview(Disc) };
        picture.take(Incoming::Overview(Box::new(waits)), 70);
        assert_eq!(kinds(&picture), []);

        // The drive did not let the disc go, and "Try again" copies from it once more.
        let mut picture = refused();
        picture.take(notice(NotifyEvent::EjectFailed, Some("a"), 80), 80);
        picture.take(told(job("a", failed(FailureClass::MediaReadError, State::Ripping), 80)), 80);
        assert_eq!(kinds(&picture), [AsideKind::ByHand]);
        picture.take(told(job("a", State::Ripping, 90)), 90);
        assert_eq!(kinds(&picture), []);
    }

    /// SP-E15: the same look at a disc that is being copied can fail. Its job goes on.
    #[test]
    fn a_failed_look_at_a_disc_in_work_changes_nothing() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        picture.take(notice(failed_event(), None, 60), 60);
        assert_eq!(kinds(&picture), []);
        assert!(disc_in(&picture, "a"));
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
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        assert_eq!(picture.was_copying(), None);
        picture.forget();
        assert_eq!((picture.overview(), ids(&picture)), (None, vec![]));
        assert_eq!(picture.was_copying(), Some(LIGHTHOUSE));
        picture.forget();
        assert_eq!(picture.was_copying(), Some(LIGHTHOUSE));
        picture.take(snapshot(overview(Disc), vec![job("a", State::Ripping, 40)]), 90);
        assert_eq!(picture.was_copying(), None);
        // This time the disc was out when the engine went.
        picture.take(told(job("a", State::Ejected { after_copy: false }, 100)), 100);
        picture.forget();
        assert_eq!(picture.was_copying(), None);
    }

    /// "Leave the disc in" is said only of a disc that is in, and by a name that is sure.
    #[test]
    fn a_disc_that_was_not_being_copied_leaves_no_title() {
        let lost = |state: DriveState, job: JobSummary| {
            let mut picture = picture(state, vec![job]);
            picture.forget();
            picture.was_copying().map(str::to_string)
        };
        let title = Some(LIGHTHOUSE.to_string());
        assert_eq!(lost(Disc, job("a", State::Planned { mode: Mode::Direct }, 40)), title);
        assert_eq!(lost(Disc, job("a", State::Copying, 40)), title);
        assert_eq!(lost(Disc, job("a", State::RipVerified { after_copy: true }, 40)), title);
        assert_eq!(lost(Empty, job("a", State::Ripping, 40)), None);
        assert_eq!(lost(Disc, job("a", State::Scanned, 40)), None);
        assert_eq!(lost(Disc, job("a", State::Inspecting, 40)), None);
        let label = Some("PAPER_LIGHTHOUSE".to_string());
        for reason in [ReviewReason::IdentityUnknown, ReviewReason::IdentityAmbiguous] {
            let doubtful = JobSummary { review_reasons: vec![reason], ..job("a", State::Ripping, 40) };
            assert_eq!(lost(Disc, doubtful), label, "{reason:?}");
        }
        assert_eq!(lost(Disc, JobSummary { title: None, ..job("a", State::Ripping, 40) }), label);
    }

    /// The engine does not tell again of a disc that no job has, so only the app can bring it back. What the app has to
    /// have seen itself does not come back: it did not look for a while.
    #[test]
    fn a_loss_keeps_only_what_the_engine_does_not_say_again() {
        let ejected = State::Ejected { after_copy: false };
        let mut before = picture(Disc, vec![job("a", State::RipVerified { after_copy: false }, 40)]);
        before.take(told(job("a", ejected.clone(), 55)), 55);
        before.take(progress("b", "CopyDisc", Some(0.5)), 56);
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
        let elsewhere = JobSummary { drive: "F:".into(), ..job("b", State::Copying, 60) };
        let same = after(Empty, vec![job("a", ejected.clone(), 55), elsewhere]);
        assert_eq!(kinds(&same), [AsideKind::CopiedBefore]);
        assert!(same.aside()[0].copy_again_asked);
        assert!(!known(&same, "a").saw_copy_end);
        assert_eq!(share(&same, "b"), (None, None));
        assert_eq!(same.drive_empty_since(E), None);

        // Another disc came meanwhile.
        assert_eq!(kinds(&after(Reading, Vec::new())), []);
        assert_eq!(kinds(&after(Disc, vec![job("d", State::Ripping, 66)])), []);
        // A job that waited for its disc before that message has not got it.
        assert_eq!(kinds(&after(Disc, vec![job("d", State::Ripping, 30)])), [AsideKind::CopiedBefore]);
    }

    #[test]
    fn a_disc_that_left_is_not_in_work() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        assert!(disc_in(&picture, "a"));
        picture.take(drive(Empty), 60);
        assert!(!disc_in(&picture, "a"));
        picture.take(drive(Disc), 70);
        assert!(disc_in(&picture, "a"));
        picture.take(told(job("b", State::Ripping, 80)), 80);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true));
        // The first disc is put in again.
        picture.take(told(job("a", State::Ripping, 90)), 90);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (true, false));

        // A drive that the engine does not list, and no engine at all.
        let elsewhere = JobSummary { drive: "F:".into(), ..job("c", State::Ripping, 95) };
        picture.take(told(elsewhere), 95);
        assert!(!disc_in(&picture, "c") && disc_in(&picture, "a"));
        let a = known(&picture, "a").clone();
        picture.forget();
        assert!(!picture.disc_in(&a));
    }

    /// SP-E14: the work on a disc that is out goes on while the next one is copied from the same drive.
    #[test]
    fn the_job_of_an_earlier_disc_does_not_claim_the_next_one() {
        let ripping = || job("b", State::Ripping, 40);
        for state in [
            State::Remuxing,
            State::Filed,
            State::NeedsReview { held: Held::DispositionGate },
            State::AwaitingShare { return_to: Box::new(State::Remuxing) },
            failed(FailureClass::Unknown, State::Verified),
        ] {
            let mut picture = picture(Disc, vec![ripping()]);
            picture.take(told(job("a", state.clone(), 60)), 60);
            assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true), "{state:?}");
        }
        // One that stopped with its disc in the drive has it still.
        for state in [
            State::AwaitingSpace { return_to: Box::new(State::Ripping) },
            failed(FailureClass::Unknown, State::Ripping),
        ] {
            let mut picture = picture(Disc, vec![ripping()]);
            picture.take(told(job("a", state.clone(), 60)), 60);
            assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (true, false), "{state:?}");
        }
    }

    /// SP-E16: an engine start writes every unfinished job again within a second or two, also one whose disc is out.
    #[test]
    fn after_an_engine_start_only_one_job_has_the_disc() {
        let claims = |picture: &Picture| (disc_in(picture, "old"), disc_in(picture, "young"));
        // The second job is the younger one by its creation, and with one creation by its ID.
        for (created, written) in [(30, 40), (20, 40), (30, 41)] {
            let young = JobSummary { created_unix: created, ..job("young", State::Ripping, written) };
            let started = picture(Disc, vec![job("old", State::Ripping, 40), young]);
            assert_eq!(claims(&started), (false, true), "{created} {written}");
            // The first progress tells which of the two is being copied.
            for (copied, expected) in [("old", (true, false)), ("young", (false, true))] {
                let mut picture = started.clone();
                picture.take(progress(copied, "RipTitle", Some(0.5)), 60);
                assert_eq!(claims(&picture), expected, "{created} {written} {copied}");
                // The copy ends. The engine can have written that in the second before the app heard the progress.
                let ended = State::RipVerified { after_copy: false };
                let created_unix = known(&picture, copied).summary.created_unix;
                picture.take(told(JobSummary { created_unix, ..job(copied, ended, 40) }), 61);
                assert_eq!(claims(&picture), expected, "{created} {written} {copied}");
            }
        }
    }

    /// SP-E16: a message about the disc in the drive is older than the copy that goes on after it.
    #[test]
    fn a_progress_is_newer_than_the_message_before_it() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        picture.take(notice(NotifyEvent::AlreadyRipped, Some("b"), 60), 60);
        assert!(!disc_in(&picture, "a"));
        picture.take(progress("a", "RipTitle", Some(0.5)), 70);
        assert!(disc_in(&picture, "a"));
        // The engine wrote this before the message, and the progress came after it.
        picture.take(told(job("a", State::Ripping, 50)), 71);
        assert_eq!((disc_in(&picture, "a"), kinds(&picture)), (true, vec![]));
    }

    /// SP-E19: the engine writes a job again when its disc comes back, so without that the disc is another one.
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
                picture.take(told(job("new", State::Ripping, 70)), 70);
                picture.take(drive(Disc), 70);
                picture
            };
            // The drive reports the disc of a finished copy gone only after the job.
            let mut ejected = copied();
            ejected.take(told(job("new", State::RipVerified { after_copy: false }, 80)), 80);
            ejected.take(told(job("new", State::Ejected { after_copy: false }, 90)), 90);
            assert!(!disc_in(&ejected, "old"), "after the eject: {state:?}");

            // It waits for its turn, which no message says.
            let mut queued = later_disc();
            queued.take(drive(Disc), 70);
            queued.take(drive(Disc), 80);
            assert!(!disc_in(&queued, "old"), "queued: {state:?}");

            let mut deleted = copied();
            deleted.take(told(job("new", failed(FailureClass::Unknown, State::Ripping), 80)), 80);
            deleted.take(told(job("new", State::Discarded, 90)), 90);
            assert!(!disc_in(&deleted, "old"), "deleted: {state:?}");

            // Its own disc comes in, and the engine writes the job.
            deleted.take(drive(Empty), 100);
            deleted.take(drive(Reading), 110);
            deleted.take(told(job("old", State::Ripping, 120)), 120);
            deleted.take(drive(Disc), 120);
            assert!(disc_in(&deleted, "old"), "back: {state:?}");
        }
    }

    /// SP-E18: the sign tells of a failed job for a while after its disc left, and not again after each later disc.
    #[test]
    fn a_job_knows_when_its_own_disc_left() {
        let left = |picture: &Picture| known(picture, "a").disc_left;
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        assert_eq!(left(&picture), None);
        // A read error: the job fails, and the drive reports the disc gone after that.
        picture.take(told(job("a", failed(FailureClass::MediaReadError, State::Ripping), 60)), 60);
        assert_eq!(left(&picture), None);
        picture.take(drive(Empty), 65);
        picture.take(drive(Empty), 66);
        assert_eq!(left(&picture), Some(65));

        // Another disc comes and goes.
        picture.take(drive(Reading), 70);
        picture.take(told(job("b", State::Ripping, 80)), 80);
        picture.take(drive(Disc), 80);
        picture.take(told(job("b", State::Ejected { after_copy: false }, 90)), 90);
        picture.take(drive(Empty), 95);
        assert_eq!((left(&picture), known(&picture, "b").disc_left), (Some(65), Some(90)));

        // Its own disc is put in again.
        picture.take(drive(Reading), 100);
        assert_eq!(left(&picture), Some(65));
        picture.take(told(job("a", State::Ripping, 110)), 110);
        assert_eq!(left(&picture), None);
        picture.take(drive(Empty), 120);
        assert_eq!(left(&picture), Some(120));

        // What the app did not see itself, it does not know.
        let again = vec![job("a", State::Ripping, 110)];
        picture.take(snapshot(overview(Empty), again), 130);
        assert_eq!(left(&picture), None);
    }

    #[test]
    fn a_finished_copy_has_lost_its_disc() {
        let mut picture = picture(Disc, vec![job("a", State::RipVerified { after_copy: false }, 40)]);
        picture.take(told(job("a", State::Ejected { after_copy: false }, 60)), 61);
        assert_eq!(known(&picture, "a").disc_left, Some(61));
        // The work goes on, and the time stays.
        picture.take(drive(Empty), 63);
        picture.take(told(job("a", State::Inspecting, 70)), 70);
        assert_eq!(known(&picture, "a").disc_left, Some(61));
    }

    /// Every kind of message can say that the disc in a drive is not the job's.
    #[test]
    fn each_message_that_takes_the_disc_away_is_noted() {
        let waiting = DiscWaiting { drive: E.into(), label: None, reason: "a reason".into() };
        let waits = Overview { discs_waiting: vec![waiting], ..overview(Disc) };
        let other = || job("b", State::Ripping, 30);
        for (what, message) in [
            ("the drive", drive(Empty)),
            ("a waiting disc", Incoming::Overview(Box::new(waits))),
            ("another job", told(job("c", State::Detected, 60))),
            ("a progress of another job", progress("b", "RipTitle", Some(0.5))),
            ("a message about another disc", notice(NotifyEvent::AlreadyRipped, Some("d"), 60)),
        ] {
            let mut picture = picture(Disc, vec![job("a", State::Ripping, 40), other()]);
            assert_eq!((disc_in(&picture, "a"), known(&picture, "a").disc_left), (true, None), "{what}");
            picture.take(message, 60);
            assert_eq!((disc_in(&picture, "a"), known(&picture, "a").disc_left), (false, Some(60)), "{what}");
        }
    }

    #[test]
    fn a_disc_that_no_job_has_is_not_in_work() {
        let a = || job("a", State::Ripping, 40);
        let mut told_later = picture(Disc, vec![a()]);
        told_later.take(drive(Reading), 50);
        told_later.take(notice(NotifyEvent::AlreadyRipped, Some("b"), 60), 60);
        told_later.take(drive(Disc), 60);
        assert!(!disc_in(&told_later, "a"));

        let waiting = DiscWaiting { drive: E.into(), label: None, reason: "a reason".into() };
        let waits = Overview { discs_waiting: vec![waiting], ..overview(Disc) };
        let mut waiting = Picture::new();
        waiting.take(snapshot(waits, vec![a()]), 60);
        assert!(!disc_in(&waiting, "a"));

        // The drive did not let go of the disc of the job that is asked for: it is in, so "Try again" works. The engine
        // writes the job before it sends the message, so the message can be a second younger.
        let mut by_hand = picture(Disc, vec![a()]);
        by_hand.take(notice(NotifyEvent::EjectFailed, Some("a"), 61), 61);
        by_hand.take(told(job("a", failed(FailureClass::MediaReadError, State::Ripping), 60)), 60);
        assert_eq!((kinds(&by_hand), disc_in(&by_hand, "a")), (vec![AsideKind::ByHand], true));
    }

    /// The engine says that a job has the disc a moment before it says that the drive has read it.
    #[test]
    fn a_job_has_its_disc_before_the_drive_says_so() {
        let mut picture = picture(Empty, vec![job("a", State::Ripping, 40)]);
        picture.take(drive(Reading), 60);
        assert!(!disc_in(&picture, "a"), "nobody knows yet which disc that is");
        picture.take(told(job("b", State::Detected, 70)), 70);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true));
        picture.take(drive(Disc), 71);
        assert_eq!((disc_in(&picture, "a"), disc_in(&picture, "b")), (false, true));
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
        let ejected = |updated| told(job("a", State::Ejected { after_copy: false }, updated));
        let came = |picture: &Picture| known(picture, "a").next_disc_came;
        // The next disc is read in the second in which the copy ended.
        let mut quick = picture(Disc, vec![job("a", State::Ripping, 40)]);
        quick.take(ejected(60), 60);
        assert_eq!((came(&quick), known(&quick, "a").disc_left), (false, Some(60)));
        quick.take(drive(Reading), 60);
        assert!(came(&quick));
        // It leaves too, and the first job goes on.
        quick.take(drive(Empty), 61);
        quick.take(told(job("a", State::Inspecting, 62)), 62);
        assert!(came(&quick));
        // It is read before the app hears that the copy ended.
        let mut late = picture(Disc, vec![job("a", State::Ripping, 40)]);
        late.take(drive(Reading), 60);
        late.take(ejected(60), 61);
        assert!(came(&late));
        // The app did not see the disc go, so it cannot tell which one the drive reads.
        let mut unseen = picture(Empty, vec![job("a", State::Ripping, 40)]);
        unseen.take(ejected(60), 60);
        unseen.take(drive(Reading), 70);
        assert_eq!((came(&unseen), known(&unseen, "a").disc_left), (false, None));
        // It was the job's own disc, and the copy goes on.
        let mut back = picture(Disc, vec![job("a", State::Ripping, 40)]);
        back.take(drive(Empty), 60);
        back.take(drive(Reading), 70);
        assert!(came(&back));
        back.take(progress("a", "RipTitle", Some(0.5)), 80);
        assert_eq!((came(&back), disc_in(&back, "a")), (false, true));
    }

    #[test]
    fn a_notice_before_its_job_update() {
        let mut picture = picture(Disc, vec![job("a", State::Ripping, 40)]);
        picture.take(notice(failed_event(), Some("a"), 60), 60);
        picture.take(notice(NotifyEvent::EjectFailed, Some("a"), 60), 60);
        picture.take(told(job("a", failed(FailureClass::MediaReadError, State::Ripping), 60)), 60);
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
