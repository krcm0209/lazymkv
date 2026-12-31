//! The status page as one plain value (SP-R10; design part 8): what stands on the sign, beside it and in the cards, in
//! words. Nothing is drawn here, and nothing here knows a window. The page is drawn again only when the value differs
//! from the last one, so all that is in it is what somebody can see or hear.
//!
//! The sign tells of one thing, the first of a fixed order ([`sign`]). All the rest is in the cards ([`cards`],
//! [`waiting`]), so nothing is lost. [`news`] is what a screen reader says when one page takes the place of another.

mod cards;
mod news;
mod sign;
mod waiting;

pub(crate) use cards::with_a_large_letter;
pub use news::{news, Shown};
pub(crate) use sign::away_says;
pub(crate) use waiting::followed_by;

use std::cmp::Reverse;
use std::collections::BTreeSet;

use lazymkv_core::ipc::{waits_for_makemkv_to_end, DriveState, DriveSummary, Overview, CANCELLED};
use lazymkv_core::job::{State, WaitReason};

use crate::checks::{title_of_problem, Verdict};
use crate::link::{Link, LinkPress};
use crate::picture::{sure_title, Aside, AsideKind, KnownJob, Picture};
use crate::review::Banner;
use crate::times::{expected, Clock};
use crate::words;

/// The whole status page.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// The sign.
    pub sign: SignText,
    /// The digits beside it.
    pub digits: Digits,
    /// The row of bulbs, only while a disc is copied.
    pub bulbs: Option<Bulbs>,
    /// The sentence under the bulbs.
    pub note: Option<String>,
    /// What happened to the disc whose page was open last, above the cards (RP-R17). [`status`] leaves it out: the
    /// session adds it.
    pub banner: Option<Banner>,
    /// The cards, from the left.
    pub cards: Vec<Card>,
    /// What the window's bar says of the engine.
    pub running: Running,
    /// What a screen reader says once when it changes: the title and the state, never the percentage (SP-R24).
    /// [`news`] adds what else is new.
    pub said: String,
    /// The keys that entries about the sign's disc have, so that [`news`] does not tell of one disc twice.
    pub about: Vec<String>,
    /// The checks that the user asked for.
    pub checked: Checked,
}

/// The checks that the user asked for in this app, and what came of the last check, for [`news`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checked {
    /// How many of them have ended. The last check's time does not tell that: it stays when only one row was checked.
    pub times: u64,
    /// [`Verdict::Problem`] while a row needs somebody, else [`Verdict::Ok`].
    pub verdict: Verdict,
}

impl Status {
    /// Whether the page has a button for `press`, also one that waits for its answer (SP-E38).
    ///
    /// The app asks this of a page made at that moment, before it takes a press and before it takes a Yes to a
    /// question. The engine's `cancel` stops whatever runs for a job, so a Yes that comes after the copy ended would
    /// stop the work on it; and a press that comes after the connection was lost would wait for its answer for ever.
    pub fn offers(&self, press: &Press) -> bool {
        let of_press = |button: &PageButton| button.press == *press;
        let next = self.banner.as_ref().and_then(|banner| banner.next.as_ref());
        if next.is_some_and(|next| next.press() == *press) {
            return true;
        }
        self.cards.iter().any(|card| match &card.body {
            Body::Entries { entries, .. } => entries.iter().flat_map(|entry| &entry.buttons).any(of_press),
            body => body.button().is_some_and(of_press),
        })
    }
}

/// The three lines on the sign, as they are written; the sign draws them in capitals.
#[derive(Clone, Debug, PartialEq)]
pub struct SignText {
    /// The small line at the top.
    pub small: String,
    /// The title.
    pub title: String,
    /// The line below it.
    pub line: String,
    /// The lights are on: the app is connected to a running engine.
    pub lit: bool,
}

/// The digits beside the sign.
#[derive(Clone, Debug, PartialEq)]
pub struct Digits {
    /// The large ones, or a word in their place.
    pub large: String,
    /// The rows below, each with its name and what it says.
    pub rows: Vec<(&'static str, String)>,
    /// As [`SignText::lit`].
    pub lit: bool,
}

/// The row of bulbs, which is the progress bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Bulbs {
    /// How much of the disc is copied, from 0 to 100.
    pub percent: u8,
}

impl Bulbs {
    /// How many bulbs are lit in a row of `count`: the nearest number to the share. But the first one is lit as soon as
    /// something is copied, and the last one only when all is (SP-E43).
    pub fn lit(&self, count: usize) -> usize {
        match self.percent {
            0 => 0,
            100.. => count,
            percent => ((count * usize::from(percent) + 50) / 100).max(1).min(count.saturating_sub(1)),
        }
    }
}

/// What the window's bar says of the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running {
    /// It runs, and the app is connected to it.
    Yes,
    /// It does not run.
    No,
    /// It was asked to start, or starts again.
    Starting,
    /// The app cannot say what it does.
    NotConnected,
}

impl Running {
    /// The words in the bar.
    pub fn words(self) -> &'static str {
        match self {
            Running::Yes => words::BAR_RUNNING,
            Running::No => words::BAR_NOT_RUNNING,
            Running::Starting => words::BAR_STARTING,
            Running::NotConnected => words::BAR_NOT_CONNECTED,
        }
    }
}

/// A card below the sign.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// Which card it is, the same from one value to the next. It is never shown.
    pub id: &'static str,
    /// The heading.
    pub heading: String,
    /// The card has the pink frame: one of its entries [calls](Entry::calls) (SP-E102).
    pub calls: bool,
    /// What is in it.
    pub body: Body,
}

/// What is in a card.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Sentences.
    Text {
        /// Each on its own.
        paragraphs: Vec<String>,
        /// The button below them.
        button: Option<PageButton>,
    },
    /// The four steps of a disc.
    Steps {
        /// The steps in their order.
        rows: [StepRow; 4],
        /// A line for each other disc in work, then one for each disc that waits in its drive until that is done. Not
        /// for the one that came into the drive of a copied disc, while the sign tells of it.
        also: Vec<String>,
        /// The button that stops the copy.
        button: Option<PageButton>,
    },
    /// The last check.
    Checks {
        /// Its lines, each with its name.
        rows: Vec<(Verdict, &'static str)>,
        /// The button that checks again.
        button: Option<PageButton>,
    },
    /// What waits for the user.
    Entries {
        /// The jobs and discs, the oldest first, then the settings, then the checks, then a new question. Never empty.
        entries: Vec<Entry>,
        /// The line below them.
        below: Option<String>,
    },
    /// What was filed. Never empty.
    Tickets(Vec<Ticket>),
}

impl Body {
    /// The card's own button. Those of its entries are not among it.
    pub fn button(&self) -> Option<&PageButton> {
        match self {
            Body::Text { button, .. } | Body::Steps { button, .. } | Body::Checks { button, .. } => button.as_ref(),
            Body::Entries { .. } | Body::Tickets(_) => None,
        }
    }
}

/// A step of a disc.
#[derive(Clone, Debug, PartialEq)]
pub struct StepRow {
    /// Its name.
    pub label: &'static str,
    /// How far it is.
    pub state: StepState,
    /// The same in words, or when the disc is in the library.
    pub right: String,
}

/// How far a step is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// It is over.
    Done,
    /// It runs.
    Now,
    /// It comes after the one that runs.
    Next,
    /// It comes after that.
    Later,
}

/// Something that waits for the user.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// What it is about, the same from one value to the next: a job's ID, or the kind and the name of something else,
    /// as `disc E:`. No two entries have the same. It is never shown.
    pub key: String,
    /// The movie, the show, or what else it is about.
    pub title: String,
    /// What there is to say.
    pub said: String,
    /// The technical part, for whoever wants to know more.
    pub details: Option<String>,
    /// What the user can do.
    pub buttons: Vec<PageButton>,
    /// The user is called to it. Not to a disc that was answered (SP-E85), and not to an earlier try of a disc that was
    /// put in again (SP-E103). `said` tells of either.
    pub calls: bool,
}

/// A movie or a show's episodes that lazymkv filed.
#[derive(Clone, Debug, PartialEq)]
pub struct Ticket {
    /// The job's ID. It is never shown.
    pub key: String,
    /// The movie or the show.
    pub title: String,
    /// What was filed, and when.
    pub line: String,
    /// It is a show's, and has the other color.
    pub show: bool,
}

/// A button of the page.
#[derive(Clone, Debug, PartialEq)]
pub struct PageButton {
    /// What it says.
    pub label: &'static str,
    /// What a press on it is.
    pub press: Press,
    /// It is the card's or the entry's main button.
    pub main: bool,
    /// The press was taken and has no answer yet: another one does nothing.
    pub waits: bool,
}

/// A press on a button of the page. A job is named by its ID.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Press {
    /// Open the questions about a held job.
    Answer(String),
    /// Open the questions on what to keep.
    AnswerKeep,
    /// Go on with a job that waits or failed.
    TryAgain(String),
    /// Delete what was copied for a failed job.
    DeleteCopy(String),
    /// Copy the disc of a job once more.
    CopyAgain(String),
    /// Stop the copy of a job.
    Stop(String),
    /// Make the whole check again, or only the row of this name.
    CheckAgain(Option<String>),
    /// A press that is about the connection.
    Link(LinkPress),
}

/// The page: `link` is the connection, `picture` what the engine told, `pending` the presses that wait for an answer,
/// and `now_unix` the time in Unix seconds. The same arguments always give the same value.
pub fn status(link: &Link, picture: &Picture, pending: &BTreeSet<Press>, clock: &dyn Clock, now_unix: u64) -> Status {
    let pending = Pending(pending);
    let clock = Now { clock, unix: now_unix };
    let (front, cards) = match (link, picture.overview()) {
        (Link::Live, Some(overview)) => {
            let view = View { picture, overview, pending, clock };
            let work = view.in_work();
            let front = sign::live(&view, &work);
            let cards = vec![cards::first(&view, &work, &front), waiting::card(&view), cards::done(&view)];
            (front, cards)
        }
        // Between the connection and the first snapshot nothing is known yet.
        (Link::Live, None) => (sign::away(&Link::Looking, clock), Vec::new()),
        _ => (sign::away(link, clock), cards::away(link, picture, pending)),
    };
    let rows = picture.overview().map_or(&[][..], |overview| &overview.selftest.checks);
    let problem = rows.iter().any(|check| title_of_problem(check).is_some());
    let verdict = if problem { Verdict::Problem } else { Verdict::Ok };
    let checked = Checked { times: picture.checks_ended(), verdict };
    let sign::Front { sign, digits, bulbs, note, running, said, about, shows_work: _, in_line: _ } = front;
    Status { sign, digits, bulbs, note, banner: None, cards, running, said: said.in_words(), about, checked }
}

/// A title, and what there is to say of it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    pub(crate) title: String,
    pub(crate) state: String,
}

impl Told {
    pub(crate) fn of(title: &str, state: &str) -> Told {
        Told { title: title.into(), state: state.into() }
    }

    fn in_words(&self) -> String {
        words::filled(words::NEW_STATE, &[("title", &self.title), ("state", &self.state)])
    }
}

/// The page in one look, for the icon beside the clock ([`crate::icon`]).
pub(crate) struct Glance {
    /// The first disc in work. It is left out where it is the one that needs somebody.
    pub(crate) work: Option<Told>,
    /// When the disc of `work` comes out.
    pub(crate) disc_out: Option<String>,
    /// The title of the first thing in "Waiting for you" that a person has to act on.
    pub(crate) needs_you: Option<String>,
    /// What the sign tells of while no disc is in work; None without a disc.
    pub(crate) sign: Option<Told>,
    /// The set-up is not finished, so no disc starts.
    pub(crate) set_up_open: bool,
}

/// What the icon has to know of the page of a connected app; None until the engine has told what it has.
pub(crate) fn glance(picture: &Picture, clock: &dyn Clock, now_unix: u64) -> Option<Glance> {
    // The icon has no button.
    let pending = BTreeSet::new();
    let clock = Now { clock, unix: now_unix };
    let view = View { picture, overview: picture.overview()?, pending: Pending(&pending), clock };
    let (needs_you, calls) = waiting::needs_you(&view).unzip();
    let mut work = view.in_work();
    work.retain(|work| match (work, calls.flatten()) {
        (Work::Disc(job) | Work::Copy(job), Some(calls)) => job.summary.id != calls.summary.id,
        _ => true,
    });
    let (work, disc_out) = sign::of_work(&view, &work).unzip();
    let sign = sign::of_no_work(&view).filter(|_| work.is_none());
    Some(Glance { work, disc_out: disc_out.flatten(), needs_you, sign, set_up_open: view.set_up_open() })
}

/// What a question before a press says about its disc.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PressedDisc {
    /// What the question calls it: the same as the entry with the button (SP-E56). Within a sentence a disc without a
    /// title is "your disc" (SP-E39), or "the disc …" where the engine has a name for it.
    pub title: String,
    /// It is a show's, so the question speaks of episodes and not of a movie (SP-E34).
    pub show: bool,
    /// The movie or the episodes are in the library already, from an earlier copy of the disc or an earlier filing of
    /// this one. The library keeps them when this copy is deleted (SP-E40).
    pub in_library: bool,
}

/// The key of what the page `status`, which was made of `picture`, has of `job`: its entry, or the entry of its disc
/// where no job's state tells of that one, else its ticket. None when it has none of them, as of a disc that is copied:
/// the sign tells of that.
pub fn key_of(job: &str, status: &Status, picture: &Picture) -> Option<String> {
    let bodies = || status.cards.iter().map(|card| &card.body);
    let is_entry = |key: &String| {
        bodies().any(|body| matches!(body, Body::Entries { entries, .. } if entries.iter().any(|it| it.key == *key)))
    };
    let is_ticket = |key: &String| {
        bodies().any(|body| matches!(body, Body::Tickets(tickets) if tickets.iter().any(|it| it.key == *key)))
    };
    let asides = picture.aside().iter().filter(|aside| aside.job.as_deref() == Some(job));
    let of_its_disc = asides.map(|aside| waiting::key_of_aside(&aside.drive));
    let own = || Some(job.to_string());
    own().into_iter().chain(of_its_disc).find(is_entry).or_else(|| own().filter(is_ticket))
}

/// The disc that `press` is about, for [`crate::asks::Asks::press`]. All empty for a press that is about no job.
pub fn disc_of(press: &Press, picture: &Picture) -> PressedDisc {
    let id = match press {
        Press::Answer(id) | Press::TryAgain(id) | Press::DeleteCopy(id) | Press::CopyAgain(id) | Press::Stop(id) => id,
        Press::AnswerKeep | Press::CheckAgain(_) | Press::Link(_) => return PressedDisc::default(),
    };
    let job = job_of(picture, id);
    // The engine tells of its last jobs only, so the job that copied a disc before may not be among them.
    let aside = || picture.aside().iter().find(|aside| aside.job.as_ref() == Some(id));
    let title = match job {
        Some(job) => title_of(picture, job),
        None => aside().and_then(|aside| title_of_aside(picture, aside)),
    };
    let filed = job.and_then(|job| picture.jobs().find(|other| was_filed(other) && of_one_disc(job, other)));
    // Only the engine's own name of a disc without a sure title can change its first letter.
    let named = match job {
        Some(job) => engines_name(job).filter(|_| own_title(job).is_none()),
        None => aside().filter(|aside| visible(aside.title.as_deref()).is_none()).and_then(engines_name_of_aside),
    };
    let title = title.map(|short| waiting::title_beside(press, picture).unwrap_or_else(|| short.into()));
    let within = |title: String| if named == Some(title.as_str()) { within_a_sentence(title) } else { title };
    PressedDisc {
        title: title.map_or_else(|| words::ASK_YOUR_DISC.into(), within),
        // A new copy can fail before lazymkv knows its episodes; the job that filed the disc knows them.
        show: job.into_iter().chain(filed).any(|job| cards::is_show(&job.summary)),
        in_library: filed.is_some(),
    }
}

/// `name`, by which the engine calls a disc without a sure title, within a sentence: "The disc …" has a small letter
/// there.
pub(crate) fn within_a_sentence(name: String) -> String {
    match name.strip_prefix("The disc ") {
        Some(rest) => format!("the disc {rest}"),
        None => name,
    }
}

/// What the page of a connected app is made from.
struct View<'a> {
    picture: &'a Picture,
    overview: &'a Overview,
    pending: Pending<'a>,
    clock: Now<'a>,
}

/// A disc in work.
#[derive(Clone, Copy)]
enum Work<'a> {
    /// A drive reads it, and it has no job yet.
    Reading(&'a DriveSummary),
    /// It is in its drive.
    Disc(&'a KnownJob),
    /// It is out, and the work on its copy goes on.
    Copy(&'a KnownJob),
}

impl<'a> View<'a> {
    /// The discs in work: those in a drive with a job first (SP-R29), then those that a drive only reads, or each new
    /// disc would take the percentage away for some minutes (SP-E32). Among equals the newest state comes first.
    fn in_work(&self) -> Vec<Work<'a>> {
        let picture = self.picture;
        let since = |job: &KnownJob| (job.since, job.summary.created_unix);
        let with_disc = |job: &&KnownJob| job.summary.state.is_disc_phase() && picture.disc_in(job);
        // The last overview can still call a drive reading whose disc has its place by now.
        let told_of = |drive: &DriveSummary| {
            picture.jobs().filter(with_disc).any(|job| job.summary.drive == drive.drive)
                || picture.aside().iter().any(|aside| aside.drive == drive.drive)
                || picture.in_line().iter().any(|waits| waits.drive == drive.drive)
        };
        let reading = self.overview.drives.iter().filter(|drive| drive.state == DriveState::Reading);
        let mut reading: Vec<&DriveSummary> = reading.filter(|drive| !told_of(drive)).collect();
        let mut discs: Vec<&KnownJob> = picture.jobs().filter(with_disc).collect();
        let mut copies: Vec<&KnownJob> = picture.jobs().filter(|job| job.summary.state.is_file_phase()).collect();
        reading.sort_by_key(|drive| Reverse(picture.drive_reading_since(&drive.drive)));
        discs.sort_by_key(|job| Reverse(since(job)));
        copies.sort_by_key(|job| Reverse(since(job)));
        let discs = discs.into_iter().map(Work::Disc).chain(reading.into_iter().map(Work::Reading));
        discs.chain(copies.into_iter().map(Work::Copy)).collect()
    }

    /// Whether the set-up is not finished, so that no disc starts (SP-E23).
    fn set_up_open(&self) -> bool {
        self.overview.settings.setup_done != Some(true)
    }

    fn drive(&self, id: &str) -> Option<&'a DriveSummary> {
        self.overview.drives.iter().find(|drive| drive.drive == id)
    }

    fn label(&self, id: &str) -> Option<&'a str> {
        label_in(self.picture, id)
    }

    /// What the page calls the disc of `job`.
    fn title(&self, job: &'a KnownJob) -> &'a str {
        title_of(self.picture, job).unwrap_or(words::YOUR_DISC)
    }

    /// What the page calls the disc in `drive`. One that waits in line can have a job already, and then its title.
    fn title_in_drive(&self, drive: &str) -> &'a str {
        let of_job = self.picture.job_in_line(drive).and_then(own_title);
        of_job.or_else(|| self.label(drive)).unwrap_or(words::YOUR_DISC)
    }

    /// What the page calls the disc that `aside` tells of.
    fn title_of_aside(&self, aside: &'a Aside) -> &'a str {
        let own = if aside.kind == AsideKind::NotCopied { words::THIS_DISC } else { words::YOUR_DISC };
        title_of_aside(self.picture, aside).unwrap_or(own)
    }

    /// What the page calls the disc of `work`. While it is read it goes by its own name: lazymkv looks for its title
    /// only then.
    fn title_of_work(&self, work: Work<'a>) -> &'a str {
        let drive = match work {
            Work::Reading(drive) => &drive.drive,
            Work::Disc(job) if is_read(job) => &job.summary.drive,
            Work::Disc(job) | Work::Copy(job) => return self.title(job),
        };
        self.label(drive).unwrap_or(words::YOUR_DISC)
    }
}

/// The job `id`, None for one that the engine did not tell of.
fn job_of<'a>(picture: &'a Picture, id: &str) -> Option<&'a KnownJob> {
    picture.jobs().find(|job| job.summary.id == id)
}

/// Whether `job` has put something in the library, also when it is worked on again since then.
fn was_filed(job: &KnownJob) -> bool {
    job.summary.filed_unix.is_some() || matches!(job.summary.state, State::Filed)
}

/// Whether the two are one job, or two of the same disc. A job without a fingerprint may be of any disc.
fn of_one_disc(job: &KnownJob, other: &KnownJob) -> bool {
    let (job, other) = (&job.summary, &other.summary);
    job.id == other.id || !job.fingerprint.is_empty() && job.fingerprint == other.fingerprint
}

/// Whether the disc of `job`, which failed or was stopped, was put in again after it: the engine made a younger job for
/// it then, and leaves this one as it is (SP-E103).
fn is_earlier_try(job: &KnownJob, picture: &Picture) -> bool {
    let failed = matches!(job.summary.state, State::Failed { .. });
    let mut younger = picture.jobs().skip_while(|other| other.summary.id != job.summary.id).skip(1);
    failed && younger.any(|other| of_one_disc(job, other))
}

/// The name of the disc in the drive `id`.
fn label_in<'a>(picture: &'a Picture, id: &str) -> Option<&'a str> {
    let drive = picture.overview()?.drives.iter().find(|drive| drive.drive == id)?;
    visible(drive.label.as_deref())
}

/// `text`, None when there is nothing to see in it.
fn visible(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.trim().is_empty())
}

/// The title of the disc of `job`. One that lazymkv is not sure of is not shown: what the engine calls the disc in its
/// message stands in its place, or without a message the disc's own name, and there is None when that is not known
/// either. Of a filed job it is the title it was filed under.
fn title_of<'a>(picture: &'a Picture, job: &'a KnownJob) -> Option<&'a str> {
    called_by_engine(job).or_else(|| label_of(picture, job))
}

/// The title of `job`, or what the engine calls its disc in the message on its state.
fn called_by_engine(job: &KnownJob) -> Option<&str> {
    own_title(job).or_else(|| engines_name(job))
}

/// What the message on the state of `job` is about: the title, or without a sure one what the engine calls the disc.
fn engines_name(job: &KnownJob) -> Option<&str> {
    visible(job.summary.plain.as_ref().map(|plain| plain.about.as_str()))
}

/// The own name of the disc of `job`, while it is in its drive.
fn label_of<'a>(picture: &'a Picture, job: &KnownJob) -> Option<&'a str> {
    label_in(picture, &job.summary.drive).filter(|_| picture.disc_in(job))
}

/// The title that the engine gave `job`, None while it is not sure of it.
fn own_title(job: &KnownJob) -> Option<&str> {
    let filed = matches!(job.summary.state, State::Filed);
    visible(if filed { job.summary.title.as_deref() } else { sure_title(&job.summary) })
}

/// The show of `job` with the episodes on its disc, None where the page does not show the show's title either.
fn title_with_episodes(job: &KnownJob) -> Option<&str> {
    own_title(job).and(visible(job.summary.episodes.as_deref()))
}

/// The same for the disc that `aside` tells of: the title of its job, or what the engine's message says. A disc that
/// lazymkv does not take has only its own name: the engine's message calls it by its drive.
fn title_of_aside<'a>(picture: &'a Picture, aside: &'a Aside) -> Option<&'a str> {
    let job = aside.job.as_ref().and_then(|id| job_of(picture, id));
    let title = job.map_or(visible(aside.title.as_deref()), called_by_engine);
    let label = || job.map_or_else(|| label_in(picture, &aside.drive), |job| label_of(picture, job));
    title.or_else(|| engines_name_of_aside(aside)).or_else(label)
}

/// What the message behind `aside` is about, None for a disc that lazymkv does not take.
fn engines_name_of_aside(aside: &Aside) -> Option<&str> {
    visible(aside.about.as_deref()).filter(|_| aside.kind != AsideKind::NotCopied)
}

/// Whether the disc of `job` is still read, and not copied yet.
fn is_read(job: &KnownJob) -> bool {
    matches!(job.summary.state, State::Detected | State::Fingerprinted | State::Scanned)
}

/// The user stopped the copy (the engine keeps no state of its own for it).
fn was_stopped(job: &KnownJob) -> bool {
    job.summary.message.as_deref() == Some(CANCELLED)
}

/// The line and the large digits for a disc that was copied before, by `job`. Only a filed one is in the library
/// (SP-E73). The engine lists its unfinished jobs and the last ones that it finished, so one that is not among them was
/// filed long ago.
fn copied_before(job: Option<&KnownJob>) -> (&'static str, &'static str) {
    if job.is_none_or(|job| matches!(job.summary.state, State::Filed)) {
        (words::LINE_COPIED_BEFORE, words::DIGITS_DONE)
    } else {
        (words::LINE_SEEN_BEFORE, words::DIGITS_OUT)
    }
}

/// What `job` waits for, by the reason of its state. A MakeMKV that has not ended is no missing program (T35-R33).
fn waits_for(job: &KnownJob, reason: WaitReason) -> &'static str {
    match reason {
        WaitReason::Tool if waits_for_makemkv_to_end(job.summary.message.as_deref()) => words::WAITS_FOR_MAKEMKV,
        WaitReason::Space => words::WAITS_FOR_SPACE,
        WaitReason::Share => words::WAITS_FOR_SHARE,
        WaitReason::Makemkv => words::WAITS_FOR_MAKEMKV,
        WaitReason::Network => words::WAITS_FOR_INTERNET,
        WaitReason::Lookup => words::WAITS_FOR_NAME,
        WaitReason::Tool => words::WAITS_FOR_PROGRAM,
        WaitReason::Answers => words::WAITS_FOR_ANSWERS,
    }
}

/// The time, and the clock that writes it. Windows may give no text for a time; then there is None, and nothing on the
/// page ends in an empty place (SP-E9).
#[derive(Clone, Copy)]
struct Now<'a> {
    clock: &'a dyn Clock,
    unix: u64,
}

impl Now<'_> {
    /// Something that is over: the time of day, or the date when that was another day.
    fn past(&self, unix: u64) -> Option<String> {
        self.time_today(unix).or_else(|| Some(self.clock.date(unix)).filter(|text| !text.is_empty()))
    }

    /// The time of day of something of today; None for another day.
    fn time_today(&self, unix: u64) -> Option<String> {
        self.is_today(unix).then(|| self.clock.time(unix)).filter(|text| !text.is_empty())
    }

    /// Whether `unix` is of the user's own day.
    fn is_today(&self, unix: u64) -> bool {
        let day = self.clock.day(unix);
        !day.is_empty() && day == self.clock.day(self.unix)
    }

    /// The time of day of something that the engine expects.
    fn ahead(&self, until: Option<u64>) -> Option<String> {
        let time = expected(until?, self.unix)?;
        Some(self.clock.time(time)).filter(|text| !text.is_empty())
    }
}

/// The clock for what does not depend on the time.
pub(crate) struct NoTime;

impl Clock for NoTime {
    fn time(&self, _: u64) -> String {
        String::new()
    }

    fn date(&self, _: u64) -> String {
        String::new()
    }

    fn day(&self, _: u64) -> String {
        String::new()
    }
}

/// The presses that wait for an answer.
#[derive(Clone, Copy)]
struct Pending<'a>(&'a BTreeSet<Press>);

impl Pending<'_> {
    /// The button for `press`, which says something else while the press waits for its answer.
    fn button(self, label: &'static str, press: Press, main: bool) -> PageButton {
        let waits = self.0.contains(&press);
        let label = match &press {
            _ if !waits => label,
            Press::Stop(_) => words::BUTTON_STOPPING,
            Press::CheckAgain(_) => words::BUTTON_CHECKING,
            Press::Answer(_)
            | Press::AnswerKeep
            | Press::TryAgain(_)
            | Press::DeleteCopy(_)
            | Press::CopyAgain(_)
            | Press::Link(_) => words::BUTTON_ONE_MOMENT,
        };
        PageButton { label, press, main, waits }
    }
}

#[cfg(test)]
mod tests;
