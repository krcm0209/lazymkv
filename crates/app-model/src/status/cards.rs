//! The cards beside "Waiting for you": the disc in work with its four steps, the last check, what was filed, and what
//! to do when the app is not connected (design 8.1).

use lazymkv_core::ipc::{DriveSummary, JobSummary};
use lazymkv_core::job::State;
use lazymkv_core::review::ReviewReason;
use lazymkv_platform::TaskState;

use super::sign::Front;
use super::{Body, Card, PageButton, Pending, Press, StepRow, StepState, Ticket, View, Work};
use crate::checks::{verdict, Group, Verdict};
use crate::link::{Link, LinkPress};
use crate::picture::{KnownJob, Picture};
use crate::steps::{step, Step};
use crate::times::kept_together;
use crate::words::{self, filled};

/// How many tickets "Done today" shows when fewer were filed today.
const AT_LEAST: usize = 2;

/// A card of sentences.
pub(super) fn text(id: &'static str, heading: &str, paragraphs: &[&str], button: Option<PageButton>) -> Card {
    let paragraphs = paragraphs.iter().map(|paragraph| paragraph.to_string()).collect();
    Card { id, heading: heading.into(), calls: false, body: Body::Text { paragraphs, button } }
}

/// The first card: the disc in work, without one the set-up, and else the last check. What the sign of `front` tells of
/// a disc, the card need not.
pub(super) fn first<'a>(view: &View<'a>, work: &[Work<'a>], front: &Front) -> Card {
    match work.split_first() {
        Some((first, others)) => {
            let heading = if front.shows_work { words::CARD_THIS_DISC } else { view.title_of_work(*first) };
            let body = steps(view, *first, others, front);
            Card { id: "disc", heading: heading.into(), calls: false, body }
        }
        None if view.set_up_open() => text("set-up", words::CARD_SET_UP, &[words::SET_UP_COMES], None),
        None => last_check(view),
    }
}

fn steps<'a>(view: &View<'a>, work: Work<'a>, others: &[Work<'a>], front: &Front) -> Body {
    let job = match work {
        Work::Reading(_) => None,
        Work::Disc(job) | Work::Copy(job) => Some(job),
    };
    let now = job.and_then(|job| step(&job.summary.state, job.action.as_deref())).unwrap_or(Step::Read);
    let show = job.is_some_and(|job| is_show(&job.summary));
    let smooth = job.filter(|job| !job.summary.struggling);
    let in_library = smooth.and_then(|job| view.clock.ahead(job.summary.expected_in_library_unix));
    let row = |step: Step| {
        let state = match (step as usize).checked_sub(now as usize) {
            None => StepState::Done,
            Some(0) => StepState::Now,
            Some(1) => StepState::Next,
            Some(_) => StepState::Later,
        };
        let about = in_library.as_ref().filter(|_| step == Step::Library);
        let right = match (state, about) {
            (StepState::Next | StepState::Later, Some(time)) => {
                filled(words::STEP_ABOUT, &[("time", &kept_together(time))])
            }
            (StepState::Done, _) => words::STEP_DONE.into(),
            (StepState::Now, _) => words::STEP_NOW.into(),
            (StepState::Next, None) => words::STEP_NEXT.into(),
            (StepState::Later, None) => words::STEP_LATER.into(),
        };
        StepRow { label: step.label(show), state, right }
    };
    let also = |work: &Work<'a>| filled(words::ALSO_IN_WORK, &[("title", view.title_of_work(*work))]);
    // SP-E75, SP-E80: the disc in work is in its own drive. Once it has gone, the next one can be there, and mostly the
    // sign tells of that. While it tells of something else, that one is named here like any other.
    let is_told = |drive: &DriveSummary| match work {
        Work::Reading(own) => drive.drive == own.drive,
        Work::Disc(job) => drive.drive == job.summary.drive,
        Work::Copy(job) => drive.drive == job.summary.drive && front.in_line.as_ref() == Some(&drive.drive),
    };
    let behind = view.picture.in_line().into_iter().filter(|drive| !is_told(drive));
    let next = |drive: &DriveSummary| filled(words::NEXT_DISC, &[("title", view.title_in_drive(&drive.drive))]);
    let copies = |job: &&KnownJob| matches!(job.summary.state, State::Ripping | State::Copying);
    let stop = |job: &KnownJob| view.pending.button(words::BUTTON_STOP, Press::Stop(job.summary.id.clone()), false);
    Body::Steps {
        rows: Step::ALL.map(row),
        also: others.iter().map(also).chain(behind.map(next)).collect(),
        button: job.filter(copies).map(stop),
    }
}

/// Whether `job` is a show's: it names its episodes, or lazymkv could not find out which ones they are.
pub(super) fn is_show(job: &JobSummary) -> bool {
    job.episodes.is_some() || job.review_reasons.contains(&ReviewReason::TvUnmapped)
}

/// The engine makes no whole check when it starts, so its lines would mostly say "Not checked yet" then.
fn last_check(view: &View) -> Card {
    let selftest = &view.overview.selftest;
    let button = Some(view.pending.button(words::BUTTON_CHECK_AGAIN, Press::CheckAgain(None), false));
    let Some(finished) = selftest.finished_unix else {
        return text("check", words::CARD_NO_CHECK, &[words::NO_CHECK_YET], button);
    };
    let heading = match view.clock.past(finished) {
        Some(time) => filled(words::CARD_LAST_CHECK, &[("time", &kept_together(&time))]),
        None => words::CARD_NO_CHECK.into(),
    };
    let rows = Group::ALL.map(|group| (group, verdict(&selftest.checks, group)));
    let shown = rows.into_iter().filter(|(group, verdict)| *group != Group::Parts || *verdict == Verdict::Problem);
    let rows = shown.map(|(group, verdict)| (verdict, group.name())).collect();
    Card { id: "check", heading, calls: false, body: Body::Checks { rows, button } }
}

/// What was filed today, the newest last, and always the last two.
pub(super) fn done(view: &View) -> Card {
    let filed_at = |job: &KnownJob| job.summary.filed_unix.unwrap_or(job.summary.updated_unix);
    let mut filed: Vec<&KnownJob> =
        view.picture.jobs().filter(|job| matches!(job.summary.state, State::Filed)).collect();
    filed.sort_by_key(|job| filed_at(job));
    let today = filed.iter().filter(|job| view.clock.is_today(filed_at(job))).count();
    let shown = &filed[filed.len().saturating_sub(today.max(AT_LEAST))..];
    if shown.is_empty() {
        return text("done", words::CARD_DONE, &[words::DONE_NONE], None);
    }
    let tickets = shown.iter().map(|job| ticket(view, job)).collect();
    Card { id: "done", heading: words::CARD_DONE.into(), calls: false, body: Body::Tickets(tickets) }
}

fn ticket<'a>(view: &View<'a>, job: &'a KnownJob) -> Ticket {
    let JobSummary { id, title, episodes, filed_unix, .. } = &job.summary;
    let show = is_show(&job.summary);
    let what = match episodes.as_deref().map(|episodes| only_episodes(episodes, title.as_deref().unwrap_or(""))) {
        Some(episodes) if !episodes.is_empty() => episodes,
        _ if show => words::TICKET_SHOW.into(),
        _ => words::TICKET_MOVIE.into(),
    };
    let line = |sentence: &str, name: &str, when: &str| {
        filled(sentence, &[("what", &what), (name, &kept_together(when))])
    };
    let time = filed_unix.and_then(|filed| view.clock.time_today(filed));
    let line = match (time, filed_unix.and_then(|filed| view.clock.past(filed))) {
        (Some(time), _) => line(words::ADDED_AT, "time", &time),
        (None, Some(date)) => line(words::ADDED_ON, "date", &date),
        (None, None) => what,
    };
    Ticket { key: id.clone(), title: view.title(job).into(), line, show }
}

/// `Season 1, episodes 1 to 3` of `Marmalade Station (2019), season 1, episodes 1 to 3`: the title stands above it. A
/// title can hold commas and brackets, so it is taken off as a whole.
fn only_episodes(episodes: &str, title: &str) -> String {
    let rest = episodes.strip_prefix(title).unwrap_or(episodes);
    let year = rest.strip_prefix(" (").and_then(|rest| rest.split_once(')'));
    let year = year.filter(|(year, _)| year.len() == 4 && year.bytes().all(|digit| digit.is_ascii_digit()));
    let rest = year.map_or(rest, |(_, rest)| rest);
    with_a_large_letter(rest.strip_prefix(", ").unwrap_or(rest))
}

pub(crate) fn with_a_large_letter(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// The cards while the app is not connected.
pub(super) fn away(link: &Link, picture: &Picture, pending: Pending) -> Vec<Card> {
    let button = |label, press| pending.button(label, Press::Link(press), true);
    let update = |said, button| vec![text("update", words::CARD_UPDATE, &[said], button)];
    match link {
        Link::NotRunning { task: TaskState::Ready, reason, .. } => {
            let start = button(words::BUTTON_START, LinkPress::Start);
            not_running(&[words::START_SAFE], reason.as_deref(), start, picture)
        }
        Link::NotRunning { task: TaskState::Missing | TaskState::Off, reason, .. } => {
            let repair = button(words::BUTTON_REPAIR, LinkPress::Repair);
            not_running(&[words::START_SAFE, words::START_NOT_BY_ITSELF], reason.as_deref(), repair, picture)
        }
        Link::DidNotStart { reason } => {
            let again = button(words::BUTTON_START_AGAIN, LinkPress::Start);
            not_running(&[words::START_SAFE], reason.as_deref(), again, picture)
        }
        Link::Unreachable => {
            let again = button(words::BUTTON_TRY_AGAIN, LinkPress::TryAgain);
            vec![text("try-again", words::CARD_TRY_AGAIN, &[words::ANOTHER_USER], Some(again))]
        }
        Link::OtherVersion { hopeless: true, .. } => update(words::UPDATE_RESTART_PC, None),
        Link::OtherVersion { asked: true, .. } => {
            // The app goes on asking by itself, so the button waits until the engine has no work.
            let restart = button(words::BUTTON_RESTART_IDLE, LinkPress::Restart);
            let restart = PageButton { label: words::BUTTON_RESTART_IDLE, waits: true, ..restart };
            update(words::UPDATE_BY_ITSELF, Some(restart))
        }
        Link::OtherVersion { idle, .. } => {
            let label = if *idle { words::BUTTON_RESTART } else { words::BUTTON_RESTART_IDLE };
            update(words::UPDATE_START_AGAIN, Some(button(label, LinkPress::Restart)))
        }
        Link::Looking | Link::Starting | Link::Updating | Link::Live => Vec::new(),
    }
}

/// The cards while no engine is there. The first one starts it with `button`, and says why it stopped if it said so.
fn not_running(said: &[&str], reason: Option<&str>, button: PageButton, picture: &Picture) -> Vec<Card> {
    let reason = reason.map(str::trim).filter(|reason| !reason.is_empty());
    let reason = reason.map(|reason| filled(words::START_REASON, &[("reason", reason)]));
    let said: Vec<&str> = said.iter().copied().chain(reason.as_deref()).collect();
    let mut cards = vec![text("start", words::CARD_START, &said, Some(button))];
    if let Some(title) = picture.was_copying() {
        let said = filled(words::IN_DRIVE, &[("title", title)]);
        cards.push(text("in-drive", words::CARD_IN_DRIVE, &[&said], None));
    }
    cards.push(text("stops-again", words::CARD_STOPS_AGAIN, &[words::STOPS_AGAIN], None));
    cards
}
