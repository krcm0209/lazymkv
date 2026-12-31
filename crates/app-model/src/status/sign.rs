//! The sign and what stands beside it: the title, the digits, the bulbs and the sentence below them (design 8.1 and
//! 8.2, SP-R11 and SP-R12). They tell of one thing, the first there is in the order of [`scene`].

use lazymkv_core::ipc::{DiscWaiting, DriveState, DriveSummary};
use lazymkv_core::job::{wait_reason, State, WaitReason};

use super::waiting::{key_of_aside, key_of_waiting};
use super::{
    copied_before, is_earlier_try, is_read, job_of, was_stopped, waits_for, Bulbs, Digits, Now, Running, SignText, Told,
    View, Work,
};
use crate::checks::free_space;
use crate::link::Link;
use crate::picture::{needs_disc, Aside, AsideKind, KnownJob};
use crate::times::in_minutes;
use crate::words::{self, filled};

/// How much later than the drive began to read a disc its job may come, when nothing kept it waiting. The engine's look
/// at a disc before it makes the job takes at most 130 seconds (SP-E31).
const JOB_COMES_WITHIN_S: u64 = 180;
/// How long a disc that was not copied keeps the sign after it left the drive (SP-R11). Then only its entry is left,
/// or "Put a disc in" would never come back.
const SHOWN_AFTER_IT_LEFT_S: u64 = 600;

/// The page without its cards.
pub(super) struct Front {
    pub(super) sign: SignText,
    pub(super) digits: Digits,
    pub(super) bulbs: Option<Bulbs>,
    pub(super) note: Option<String>,
    pub(super) running: Running,
    /// As [`super::Status::said`].
    pub(super) said: Told,
    /// As [`super::Status::about`].
    pub(super) about: Vec<String>,
    /// The sign names the first disc in work, so the first card need not.
    pub(super) shows_work: bool,
    /// The drive in which the disc on the sign waits in line, while the sign tells of such a one.
    pub(super) in_line: Option<String>,
}

impl Front {
    /// The sign `[small, title, line]` with the large digits, the lights on, and nothing else.
    fn of([small, title, line]: [&str; 3], digits: &str) -> Front {
        Front {
            sign: SignText { small: small.into(), title: title.into(), line: line.into(), lit: true },
            digits: Digits { large: digits.into(), rows: Vec::new(), lit: true },
            bulbs: None,
            note: None,
            running: Running::Yes,
            said: Told::of(title, line),
            about: Vec::new(),
            shows_work: false,
            in_line: None,
        }
    }

    /// Adds a row below the digits, unless there is nothing to say in it.
    fn row(mut self, name: &'static str, said: Option<String>) -> Front {
        self.digits.rows.extend(said.map(|said| (name, said)));
        self
    }

    /// Has a screen reader say something else than the sign's own lines.
    fn saying(mut self, title: &str, state: &str) -> Front {
        self.said = Told::of(title, state);
        self
    }

    /// Says that the drive reads badly. The times are left out then: nobody can tell how long that takes.
    fn in_trouble(mut self, title: &str) -> Front {
        self.note = Some(words::NOTE_TROUBLE.into());
        self.saying(title, words::NOTE_TROUBLE)
    }
}

/// The title and the line of the sign while the app is not connected. The review page says the same.
pub(crate) fn away_says(link: &Link) -> (&'static str, &'static str) {
    match link {
        Link::NotRunning { .. } => (words::TITLE_NOT_RUNNING, words::LINE_NOT_RUNNING),
        Link::DidNotStart { .. } => (words::TITLE_DID_NOT_START, words::LINE_NOT_RUNNING),
        Link::Unreachable => (words::TITLE_UNREACHABLE, words::LINE_UNREACHABLE),
        Link::Starting => (words::TITLE_STARTING, words::LINE_STARTING),
        Link::Looking | Link::Live => (words::NAME, words::LINE_LOOKING),
        Link::Updating => (words::TITLE_UPDATING, words::LINE_UPDATING),
        // As the card below it says (SP-E77).
        Link::OtherVersion { hopeless: true, .. } => (words::TITLE_UPDATED, words::UPDATE_RESTART_PC),
        Link::OtherVersion { asked: true, .. } => (words::TITLE_UPDATED, words::LINE_NO_DISC),
        Link::OtherVersion { .. } => (words::TITLE_UPDATED, words::LINE_UPDATED),
    }
}

/// The sign while the app is not connected. Its lights are off.
pub(super) fn away(link: &Link, now: Now) -> Front {
    let closed = |running| (running, words::SMALL_CLOSED, words::DIGITS_OFF);
    let moment = |running| (running, words::SMALL_MOMENT, words::DIGITS_SOON);
    let (running, small, digits) = match link {
        Link::NotRunning { .. } | Link::DidNotStart { .. } => closed(Running::No),
        Link::Unreachable => closed(Running::NotConnected),
        Link::Starting => moment(Running::Starting),
        Link::Looking | Link::Live | Link::Updating | Link::OtherVersion { .. } => moment(Running::NotConnected),
    };
    let (title, line) = away_says(link);
    let mut front = Front::of([small, title, line], digits);
    if let Link::NotRunning { stopped: Some(stopped), .. } = link {
        front = front.row(words::ROW_STOPPED, now.past(*stopped));
    }
    front.sign.lit = false;
    front.digits.lit = false;
    front.running = running;
    front
}

/// What the sign tells of while the app is connected.
enum Scene<'a> {
    SetUp,
    Work(Work<'a>),
    Aside(&'a Aside),
    Failed(&'a KnownJob),
    /// The disc of a job is copied and can be taken out.
    DiscOut(&'a KnownJob),
    Waits(&'a KnownJob, WaitReason),
    /// The copy of a job stopped since its disc went.
    DiscAgain(&'a KnownJob),
    /// A disc without a job waits for the user.
    DiscWaits(&'a DiscWaiting),
    /// The disc in this drive waits in line, and nothing else tells of it.
    InLine(&'a DriveSummary),
    /// Nothing tells of the disc in this drive.
    Nothing(&'a DriveSummary),
    NoDisc,
}

impl Scene<'_> {
    /// The keys that entries about its disc have.
    fn about(&self, view: &View) -> Vec<String> {
        let of_job = |job: &KnownJob| {
            let asides = view.picture.aside().iter().filter(|aside| aside.job.as_ref() == Some(&job.summary.id));
            asides.map(|aside| key_of_aside(&aside.drive)).chain([job.summary.id.clone()]).collect()
        };
        match self {
            Scene::Work(Work::Disc(job) | Work::Copy(job)) => of_job(job),
            Scene::Failed(job) | Scene::DiscOut(job) | Scene::Waits(job, _) | Scene::DiscAgain(job) => of_job(job),
            Scene::Aside(aside) => aside.job.iter().cloned().chain([key_of_aside(&aside.drive)]).collect(),
            Scene::DiscWaits(disc) => vec![key_of_waiting(&disc.drive)],
            // No entry tells of these discs yet.
            Scene::Work(Work::Reading(_)) | Scene::InLine(_) | Scene::Nothing(_) => Vec::new(),
            Scene::SetUp | Scene::NoDisc => Vec::new(),
        }
    }
}

/// The sign while the app is connected. `work` is [`View::in_work`].
pub(super) fn live<'a>(view: &View<'a>, work: &[Work<'a>]) -> Front {
    let scene = scene(view, work);
    let about = scene.about(view);
    Front { about, ..front(view, scene) }
}

/// What the icon says of the first of `work`, also while the sign tells of something else: how far it is, and the time
/// at which its disc comes out where the page has one. The percentage stands where the page has the large one.
pub(super) fn of_work<'a>(view: &View<'a>, work: &[Work<'a>]) -> Option<(Told, Option<String>)> {
    let first = *work.first()?;
    if let Work::Copy(job) = first {
        // Asked for by the job, since the sign can tell of a newer disc.
        let by_hand = |aside: &&Aside| aside.kind == AsideKind::ByHand && aside.job.as_ref() == Some(&job.summary.id);
        if let Some(aside) = view.picture.aside().iter().find(by_hand) {
            return Some((of_aside(view, aside).said, None));
        }
        return Some(match scene(view, work) {
            Scene::DiscOut(job) => (Told::of(view.title(job), words::TITLE_DISC_OUT), None),
            // Its disc has gone or comes out by itself, or nobody knows where it is, or the sign tells of another one.
            _ => (Told::of(view.title(job), words::LINE_NO_DISC), None),
        });
    }
    let Front { said, digits, bulbs, .. } = in_work(view, first);
    let Work::Disc(job) = first else { return Some((said, None)) };
    if bulbs.is_none() {
        return Some((said, None));
    }
    let disc_out = if job.summary.struggling { None } else { view.clock.ahead(job.summary.expected_disc_out_unix) };
    Some((Told { state: digits.large, ..said }, disc_out))
}

/// What the icon says while no disc is in work: what the sign tells of. None without a disc.
pub(super) fn of_no_work(view: &View) -> Option<Told> {
    match scene(view, &[]) {
        Scene::NoDisc => None,
        scene => Some(front(view, scene).said),
    }
}

fn front<'a>(view: &View<'a>, scene: Scene<'a>) -> Front {
    match scene {
        Scene::SetUp => {
            let front = Front::of([words::SMALL_SET_UP, words::TITLE_SET_UP, words::LINE_SET_UP], words::DIGITS_SET_UP);
            with_drive_and_space(view, front)
        }
        Scene::Work(work) => Front { shows_work: true, ..in_work(view, work) },
        Scene::Aside(aside) => of_aside(view, aside),
        Scene::Failed(job) => not_copied(view, job),
        Scene::DiscOut(job) => {
            let lines = [words::SMALL_COPIED, words::TITLE_DISC_OUT, words::LINE_DISC_OUT];
            let front = Front::of(lines, words::DIGITS_OUT).saying(view.title(job), words::TITLE_DISC_OUT);
            let in_library = view.clock.ahead(job.summary.expected_in_library_unix);
            front.row(words::ROW_LIBRARY, Some(or_no_estimate(in_library)))
        }
        Scene::Waits(job, reason) => {
            waits(view, view.title(job), &waiting_for(waits_for(job, reason)), Some(job.since))
        }
        Scene::DiscAgain(job) => {
            waits(view, view.title(job), words::LINE_DISC_AGAIN, Some(job.disc_left.unwrap_or(job.since)))
        }
        Scene::DiscWaits(disc) => {
            let label = disc.label.as_deref().filter(|label| !label.trim().is_empty());
            // Without an open question it is a setting that keeps the disc waiting.
            let open = !view.overview.keep_open.is_empty();
            let what = if open { words::WAITS_FOR_ANSWERS } else { words::WAITS_FOR_SETTING };
            let since = view.picture.drive_reading_since(&disc.drive);
            waits(view, label.unwrap_or(words::YOUR_DISC), &waiting_for(what), since)
        }
        Scene::InLine(drive) => {
            let front = only_in_its_drive(view, drive, words::LINE_IN_LINE);
            Front { in_line: Some(drive.drive.clone()), ..front }
        }
        Scene::Nothing(drive) => only_in_its_drive(view, drive, words::LINE_NOTHING),
        Scene::NoDisc => {
            let front = Front::of([words::SMALL_NEXT, words::TITLE_NO_DISC, words::LINE_NO_DISC], words::DIGITS_READY);
            with_drive_and_space(view, front)
        }
    }
}

/// What wins on the sign (SP-R11). Of several that are equal it is the one whose state is newest; the others are in the
/// cards.
fn scene<'a>(view: &View<'a>, work: &[Work<'a>]) -> Scene<'a> {
    if view.set_up_open() {
        return Scene::SetUp;
    }
    // The discs come before the copies there.
    if let Some(work @ (Work::Reading(_) | Work::Disc(_))) = work.first() {
        return Scene::Work(*work);
    }
    let picture = view.picture;
    let just_left = |left: Option<u64>| left.is_some_and(|left| view.clock.unix <= left + SHOWN_AFTER_IT_LEFT_S);
    let in_drive = |id: &str| view.drive(id).is_some_and(|drive| drive.state != DriveState::Empty);
    let still = |aside: &&Aside| in_drive(&aside.drive) || just_left(picture.drive_empty_since(&aside.drive));
    // One that failed after its copy was done is in the card only: nothing is wrong with its disc (SP-E72). So is an
    // earlier try, since the younger job tells of the disc (SP-E103).
    let failed = picture.jobs().filter(|job| failed_in_its_copy(job) && !is_earlier_try(job, picture));
    let failed = failed.filter(|job| picture.disc_in(job) || just_left(job.disc_left) && !job.next_disc_came);
    // A failed job whose disc has to be taken out by hand has both. Of equals the last one wins, the more useful here.
    let asides = picture.aside().iter().filter(still).map(|aside| (aside.at, Scene::Aside(aside)));
    if let Some(scene) = newest(failed.map(|job| (job.since, Scene::Failed(job))).chain(asides)) {
        return scene;
    }
    let out = picture.jobs().filter(|job| job.summary.state.is_file_phase() && job.saw_copy_end);
    let out = out.filter(|job| !job.next_disc_came);
    if let Some(scene) = newest(out.map(|job| (job.since, Scene::DiscOut(job)))) {
        return scene;
    }
    let waiting = picture.jobs().filter_map(|job| {
        if let Some(reason) = wait_reason(&job.summary.state) {
            return Some((job.since, Scene::Waits(job, reason)));
        }
        // No disc of a job in the disc phase is in its drive here, or it would be in work. One that waits in line needs
        // nobody.
        let without_disc = job.summary.state.is_disc_phase() && job.summary.disc.is_none();
        without_disc.then(|| (job.disc_left.unwrap_or(job.since), Scene::DiscAgain(job)))
    });
    let discs = view.overview.discs_waiting.iter().map(|disc| {
        (picture.drive_reading_since(&disc.drive).unwrap_or_default(), Scene::DiscWaits(disc))
    });
    if let Some(scene) = newest(waiting.chain(discs)) {
        return scene;
    }
    // Whatever else tells of a disc has won before.
    if let Some(drive) = picture.in_line().first() {
        return Scene::InLine(drive);
    }
    let nothing = view.overview.drives.iter().find(|drive| drive.state != DriveState::Empty);
    nothing.map_or(Scene::NoDisc, Scene::Nothing)
}

fn newest<'a>(scenes: impl Iterator<Item = (u64, Scene<'a>)>) -> Option<Scene<'a>> {
    scenes.max_by_key(|(since, _)| *since).map(|(_, scene)| scene)
}

/// A disc that is read or copied.
fn in_work<'a>(view: &View<'a>, work: Work<'a>) -> Front {
    let title = view.title_of_work(work);
    let (drive, job) = match work {
        Work::Reading(drive) => (&drive.drive, None),
        Work::Disc(job) | Work::Copy(job) => (&job.summary.drive, Some(job)),
    };
    if let Some(job) = job.filter(|job| !is_read(job)) {
        return copying(view, title, job);
    }
    // An app that starts while a disc is read has not seen the drive begin (SP-E24). A disc that waited, for an answer
    // or behind another copy, was looked at long before the reading that now goes on (SP-E31).
    let created = job.map(|job| job.summary.created_unix);
    let looked_at = view.picture.drive_reading_since(drive);
    let waited = looked_at.zip(created).is_some_and(|(looked, created)| created > looked + JOB_COMES_WITHIN_S);
    let began = looked_at.filter(|_| !waited).or(created);
    let minutes = began.map_or(0, |began| view.clock.unix.saturating_sub(began) / 60).max(1);
    let digits = filled(words::DIGITS_MINUTES, &[("minutes", &minutes.to_string())]);
    let front = Front::of([words::SMALL_NOW, title, words::LINE_READING], &digits);
    let front = front.row(words::ROW_STARTED, began.and_then(|began| view.clock.past(began)));
    if job.is_some_and(|job| job.summary.struggling) { front.in_trouble(title) } else { front }
}

fn copying(view: &View, title: &str, job: &KnownJob) -> Front {
    let copied = matches!(job.summary.state, State::RipVerified { .. });
    // The drive only opens now, and nothing is sent about that (SP-E17).
    let percent = if copied { 100 } else { job.overall.map_or(0, percent) };
    let share = percent.to_string();
    let digits = filled(words::DIGITS_PERCENT, &[("percent", &share)]);
    let mut front = Front::of([words::SMALL_NOW, title, words::LINE_COPYING], &digits);
    front.bulbs = Some(Bulbs { percent });
    if job.summary.struggling {
        return front.in_trouble(title);
    }
    let expected = job.summary.expected_disc_out_unix;
    let disc_out = view.clock.ahead(expected);
    let when = expected.filter(|_| disc_out.is_some()).and_then(|out| in_minutes(out, view.clock.unix));
    front.note = match when {
        Some(when) if copied || job.overall.is_some() => {
            Some(filled(words::NOTE_COPIED, &[("percent", &share), ("when", &when)]))
        }
        None if copied => None,
        None if job.overall.is_some() => Some(filled(words::NOTE_NO_ESTIMATE, &[("percent", &share)])),
        _ => Some(words::NOTE_JUST_STARTED.into()),
    };
    let in_library = view.clock.ahead(job.summary.expected_in_library_unix);
    let front = front.row(words::ROW_DISC_OUT, Some(or_no_estimate(disc_out)));
    front.row(words::ROW_LIBRARY, Some(or_no_estimate(in_library)))
}

/// A share as whole percent, rounded down: 100 is shown only when all is copied. 0.29 times 100 is a hair below 29, so
/// a hair is added first.
fn percent(share: f64) -> u8 {
    (share * 100.0 + 1e-6).clamp(0.0, 100.0) as u8
}

fn or_no_estimate(time: Option<String>) -> String {
    time.unwrap_or_else(|| words::NO_ESTIMATE.into())
}

/// Whether `job` failed, or was stopped, before its disc was copied.
fn failed_in_its_copy(job: &KnownJob) -> bool {
    matches!(job.summary.state, State::Failed { .. }) && needs_disc(&job.summary.state)
}

/// A disc whose copy failed, or was stopped by the user.
fn not_copied<'a>(view: &View<'a>, job: &'a KnownJob) -> Front {
    let (small, line) = if was_stopped(job) {
        (words::SMALL_STOPPED, words::LINE_STOPPED)
    } else {
        (words::SMALL_NO_SHOW, words::LINE_NOT_COPIED)
    };
    let front = Front::of([small, view.title(job), line], words::DIGITS_STOPPED);
    front.row(words::ROW_SINCE, view.clock.past(job.since))
}

/// A disc that is no job's, or that has to be taken out by hand.
fn of_aside<'a>(view: &View<'a>, aside: &'a Aside) -> Front {
    let title = view.title_of_aside(aside);
    let job = aside.job.as_ref().and_then(|id| job_of(view.picture, id));
    if let (AsideKind::CopiedBefore, Some(job)) = (aside.kind, job.filter(|job| failed_in_its_copy(job))) {
        // Nobody has a movie whose copy failed (SP-E30).
        return not_copied(view, job);
    }
    let front = match aside.kind {
        AsideKind::CopiedBefore => {
            let (line, digits) = copied_before(job);
            Front::of([words::SMALL_SEEN, title, line], digits)
        }
        AsideKind::NotCopied => Front::of([words::SMALL_NO_SHOW, title, words::LINE_NOT_TAKEN], words::DIGITS_STOPPED),
        AsideKind::ByHand if job.is_none_or(|job| matches!(job.summary.state, State::Failed { .. })) => {
            Front::of([words::SMALL_NO_SHOW, title, words::LINE_BY_HAND], words::DIGITS_OUT)
        }
        AsideKind::ByHand => {
            let lines = [words::SMALL_COPIED, words::TITLE_TAKE_OUT, words::LINE_DRIVE_SHUT];
            Front::of(lines, words::DIGITS_OUT).saying(title, words::LINE_DRIVE_SHUT)
        }
    };
    front.row(words::ROW_DRIVE, view.drive(&aside.drive).map(holds))
}

/// A disc of which only its drive tells, with `line` below its title.
fn only_in_its_drive(view: &View, drive: &DriveSummary, line: &str) -> Front {
    let front = Front::of([words::SMALL_WAITS, view.title_in_drive(&drive.drive), line], words::DIGITS_WAITS);
    with_drive_and_space(view, front)
}

/// Something waits, since `since` if that is known.
fn waits(view: &View, title: &str, line: &str, since: Option<u64>) -> Front {
    let front = Front::of([words::SMALL_WAITS, title, line], words::DIGITS_WAITS);
    front.row(words::ROW_SINCE, since.and_then(|since| view.clock.past(since)))
}

pub(super) fn waiting_for(what: &str) -> String {
    filled(words::LINE_WAITING, &[("what", what)])
}

fn holds(drive: &DriveSummary) -> String {
    let holds = if drive.state == DriveState::Empty { words::DRIVE_EMPTY } else { words::DRIVE_DISC };
    holds.into()
}

/// Of several drives the row tells of one with a disc.
fn with_drive_and_space(view: &View, front: Front) -> Front {
    let drives = &view.overview.drives;
    let drive = drives.iter().find(|drive| drive.state != DriveState::Empty).or(drives.first());
    let front = front.row(words::ROW_DRIVE, drive.map(holds));
    front.row(words::ROW_FREE_SPACE, free_space(&view.overview.selftest.checks))
}
