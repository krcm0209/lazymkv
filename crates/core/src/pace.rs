//! The speeds the engine measured itself, from which it says when a disc is out and when its film is in the library.
//! The engine keeps them in `pace.json`. Pure: nothing here reads a file or a clock.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::job::State;
use crate::plan::tv::DiscFormat;
use crate::plan::Mode;
use crate::record::check_format;

/// How many samples of each kind are kept. For a rip and a disc copy it is this many of each drive and kind of disc.
pub const PACE_KEPT: usize = 10;
/// The format of `pace.json`.
pub const PACE_FORMAT: &str = "lazymkv pace v1";
/// How much of a piece has to be done before its own speed counts.
const OWN_SPEED_FROM: f64 = 0.05;
/// Five minutes in seconds: the times of a sentence are rounded to it, and a time has moved when it moved by it.
const FIVE_MINUTES: u64 = 300;
/// A time this many seconds ahead or more is said with its date.
const DAY: u64 = 86_400;

/// A kind of work that is timed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaceKind {
    /// A title from the disc.
    Rip,
    /// An extra from the disc, without the time in which MakeMKV opens the disc (KP6-E26).
    RipExtra,
    /// The whole disc.
    Copy,
    /// A title out of the disc copy.
    Extract,
    /// An extra out of the disc copy, without the time in which MakeMKV opens the copy (KP6-E26).
    ExtractExtra,
    /// The subtitle tracks taken out of a title's file.
    Subtitles,
    /// The text of picture subtitles.
    Reading,
    /// The sound levels.
    Levels,
    /// The sound tracks' checksums.
    Checksums,
    /// The agent's map of the disc's menu.
    MenuMap,
    /// The final file.
    Remux,
}

impl PaceKind {
    /// Whether the speed depends on the drive and the kind of disc: the work reads the disc.
    pub fn reads_the_disc(self) -> bool {
        matches!(self, PaceKind::Rip | PaceKind::RipExtra | PaceKind::Copy)
    }

    /// The kind of the same work on an extra. Only a rip and an extraction have one of their own.
    pub fn of_extra(self) -> PaceKind {
        match self {
            PaceKind::Rip => PaceKind::RipExtra,
            PaceKind::Extract => PaceKind::ExtractExtra,
            other => other,
        }
    }

    /// The kind of the same work on a movie.
    pub fn of_movie(self) -> PaceKind {
        match self {
            PaceKind::RipExtra => PaceKind::Rip,
            PaceKind::ExtractExtra => PaceKind::Extract,
            other => other,
        }
    }
}

/// One piece of work that is to be timed or is to come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub kind: PaceKind,
    /// The title key, or None for work on the whole disc.
    pub title: Option<String>,
    /// How much there is to do, when it is known: the title's bytes as the scan gives them. For a disc copy the disc's
    /// bytes, for a reading its events (one is one subtitle on the screen). A menu map has none.
    pub size: Option<u64>,
}

/// Where a disc is read: the drive's ID and the kind of disc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub drive: String,
    pub disc: DiscFormat,
}

/// How long one run took.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub kind: PaceKind,
    /// The drive's ID, for a rip and a disc copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<String>,
    /// The kind of disc, for a rip and a disc copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc: Option<DiscFormat>,
    /// How much was done: the title's bytes as the scan gives them. For a disc copy the disc's bytes, for a reading its
    /// events (one is one subtitle on the screen). Only a menu map has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// The run's time in milliseconds.
    pub ms: u64,
}

/// The samples that are kept, as `pace.json` holds them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pace {
    pub format: String,
    /// Oldest first.
    pub samples: Vec<Sample>,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace { format: PACE_FORMAT.to_string(), samples: Vec::new() }
    }
}

impl Pace {
    /// Reads `pace.json`. Err says why it does not read: bytes that are not JSON of this shape, another format, or a
    /// sample that `add` refuses.
    pub fn read(document: &[u8]) -> Result<Pace, String> {
        let value: serde_json::Value = serde_json::from_slice(document).map_err(|e| e.to_string())?;
        check_format(&value, PACE_FORMAT)?;
        let file: Pace = serde_json::from_value(value).map_err(|e| e.to_string())?;
        let mut pace = Pace::default();
        for sample in file.samples {
            let kind = sample.kind;
            if !pace.add(sample) {
                return Err(format!("a sample of {kind:?} has no size, drive or kind of disc"));
            }
        }
        Ok(pace)
    }

    /// Keeps `sample` and drops the oldest of its sort over `PACE_KEPT`. False when it tells nothing and was not kept:
    /// it has no size (a menu map needs none), or it read the disc and does not say in which drive or from what disc.
    pub fn add(&mut self, sample: Sample) -> bool {
        let kind = sample.kind;
        if kind != PaceKind::MenuMap && sample.size.unwrap_or(0) == 0 {
            return false;
        }
        if kind.reads_the_disc() && (sample.drive.is_none() || sample.disc.is_none()) {
            return false;
        }
        let (drive, disc) = (sample.drive.clone(), sample.disc);
        let alike = |kept: &Sample| {
            kept.kind == kind && (!kind.reads_the_disc() || (kept.drive == drive && kept.disc == disc))
        };
        self.samples.push(sample);
        while self.samples.iter().filter(|kept| alike(kept)).count() > PACE_KEPT {
            if let Some(oldest) = self.samples.iter().position(alike) {
                self.samples.remove(oldest);
            }
        }
        true
    }

    /// The median time in milliseconds that `work` takes by the samples of its kind, each scaled to the work's size.
    /// Without a size, the median of the plain times. A rip and a disc copy count only the samples of `origin`. For an
    /// extra's rip or extraction without a sample the movies' count. None when no sample counts.
    pub fn middle(&self, work: &Work, origin: Option<&Origin>) -> Option<u64> {
        let counts = |sample: &&Sample| {
            sample.kind == work.kind
                && (!work.kind.reads_the_disc()
                    || origin.is_some_and(|origin| {
                        sample.drive.as_deref() == Some(origin.drive.as_str()) && sample.disc == Some(origin.disc)
                    }))
        };
        let scaled = |sample: &Sample| match (work.size, sample.size) {
            (Some(size), Some(of)) if of > 0 => {
                let ms = u128::from(sample.ms) * u128::from(size) / u128::from(of);
                u64::try_from(ms).unwrap_or(u64::MAX)
            }
            _ => sample.ms,
        };
        let mut times: Vec<u64> = self.samples.iter().filter(counts).map(scaled).collect();
        times.sort_unstable();
        if times.is_empty() && work.kind != work.kind.of_movie() {
            return self.middle(&Work { kind: work.kind.of_movie(), ..work.clone() }, origin);
        }
        let upper = *times.get(times.len() / 2)?;
        let lower = times[(times.len() - 1) / 2];
        Some(lower + (upper - lower) / 2)
    }
}

/// What the estimate needs to know of one title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleWork {
    /// The title key.
    pub key: String,
    /// The title's bytes as the scan gives them.
    pub size: Option<u64>,
    /// Whether the title's rip or extraction is done.
    pub out: bool,
    /// Whether the title goes into the library.
    pub wanted: bool,
    /// Whether the title is an extra, which is filed by itself after the movie (KP6-E24): it has a rip, an extraction
    /// and a final file, no pass and no share in the menu map.
    pub extra: bool,
    /// The passes that run over the title's file: any of `Subtitles`, `Reading`, `Levels` and `Checksums`.
    pub passes: Vec<PaceKind>,
}

/// What the estimate needs to know of a job's work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobWork {
    pub mode: Mode,
    pub disc_bytes: Option<u64>,
    pub titles: Vec<TitleWork>,
    /// Whether an agent makes a map of the disc's menu.
    pub menu: bool,
}

/// The pieces of work a job still has to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToCome {
    /// Until the disc is out. None when it is out.
    pub disc: Option<Vec<Work>>,
    /// From then until the film is in the library. None when the user is asked first.
    pub library: Option<Vec<Work>>,
}

/// What a job waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// A share that does not answer.
    Share,
    /// Free space.
    Space,
    /// MakeMKV's licence or version.
    Makemkv,
    /// The internet, for a key of the disc.
    Network,
    /// An answer about the title.
    Lookup,
    /// A program that is missing, or a `makemkvcon` that has not ended.
    Tool,
    /// The user's answers.
    Answers,
    /// The drive, until it has done with another disc. No `State` says it, so `stage` never gives it.
    Disc,
    /// The job's own disc, which was taken out of the drive: the job goes on when it is put in again. No `State` says
    /// it, so `stage` never gives it.
    OwnDisc,
}

/// Where a job stands, as far as its times go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The plan is not made yet.
    Planning,
    /// The disc is still needed, or was just copied.
    Disc,
    /// The disc is out and the file phase is next or runs.
    File,
    Waits(Wait),
}

/// The stage of `state`. None for a job that is over: filed, failed or discarded.
pub fn stage(state: &State) -> Option<Stage> {
    let stage = match state {
        State::Detected | State::Fingerprinted | State::Scanned => Stage::Planning,
        State::Planned { .. }
        | State::Ripping
        | State::Copying
        | State::RipVerified { .. }
        | State::Ejected { after_copy: true } => Stage::Disc,
        State::Ejected { after_copy: false }
        | State::Inspecting
        | State::Extracting
        | State::Decided { .. }
        | State::Remuxing
        | State::Verified => Stage::File,
        State::NeedsReview { .. } => Stage::Waits(Wait::Answers),
        State::AwaitingShare { .. } => Stage::Waits(Wait::Share),
        State::AwaitingSpace { .. } => Stage::Waits(Wait::Space),
        State::AwaitingMakeMkv { .. } => Stage::Waits(Wait::Makemkv),
        State::AwaitingNetwork { .. } => Stage::Waits(Wait::Network),
        State::AwaitingLookup { .. } => Stage::Waits(Wait::Lookup),
        State::AwaitingTool { .. } => Stage::Waits(Wait::Tool),
        State::Filed | State::Failed { .. } | State::Discarded => return None,
    };
    Some(stage)
}

/// The whole pieces that a job in `state` still has to do; the caller takes out what is done or runs. None unless its
/// stage is `Disc` or `File`.
pub fn to_come(state: &State, work: &JobWork) -> Option<ToCome> {
    let (disc, library) = match state {
        State::Planned { mode: Mode::Direct } | State::Ripping | State::RipVerified { after_copy: false } => {
            let rips = work.titles.iter().filter(|title| !title.out).map(|title| title.piece(PaceKind::Rip));
            (Some(rips.collect()), Some(work.file_pieces()))
        }
        State::Planned { mode: Mode::Copy } | State::Copying => {
            (Some(vec![Work { kind: PaceKind::Copy, title: None, size: work.disc_bytes }]), None)
        }
        State::RipVerified { after_copy: true } | State::Ejected { after_copy: true } => (None, None),
        State::Ejected { after_copy: false } | State::Inspecting => (None, Some(work.file_pieces())),
        State::Extracting => {
            let extracts = work.wanted().filter(|title| !title.out).map(|title| title.piece(PaceKind::Extract));
            (None, Some(extracts.chain(work.file_pieces()).collect()))
        }
        State::Decided { .. } | State::Remuxing => (None, Some(work.remuxes().collect())),
        // The filing step is next or runs. What is left are the final files of the extras (KP6-E24).
        State::Verified => (None, Some(work.wanted().filter(|title| title.extra).map(TitleWork::remux).collect())),
        State::Detected
        | State::Fingerprinted
        | State::Scanned
        | State::Filed
        | State::NeedsReview { .. }
        | State::AwaitingShare { .. }
        | State::AwaitingSpace { .. }
        | State::AwaitingMakeMkv { .. }
        | State::AwaitingNetwork { .. }
        | State::AwaitingLookup { .. }
        | State::AwaitingTool { .. }
        | State::Failed { .. }
        | State::Discarded => return None,
    };
    Some(ToCome { disc, library })
}

impl TitleWork {
    /// The piece of `kind` for this title, of an extra by the extra's kind. A reading has no size: its events are not
    /// counted before it runs.
    fn piece(&self, kind: PaceKind) -> Work {
        let kind = if self.extra { kind.of_extra() } else { kind };
        let size = if kind == PaceKind::Reading { None } else { self.size };
        Work { kind, title: Some(self.key.clone()), size }
    }

    /// The final file of this title.
    fn remux(&self) -> Work {
        self.piece(PaceKind::Remux)
    }
}

impl JobWork {
    fn wanted(&self) -> impl Iterator<Item = &TitleWork> {
        self.titles.iter().filter(|title| title.wanted)
    }

    fn remuxes(&self) -> impl Iterator<Item = Work> + '_ {
        self.wanted().map(TitleWork::remux)
    }

    /// The pieces of the file phase: the passes of each title that is there (of a disc copy only the wanted ones are),
    /// the menu map, and the remuxes.
    fn file_pieces(&self) -> Vec<Work> {
        let there = self.titles.iter().filter(|title| self.mode == Mode::Direct || title.wanted);
        let passes = there.flat_map(|title| title.passes.iter().map(|kind| title.piece(*kind)));
        let menu = self.menu.then_some(Work { kind: PaceKind::MenuMap, title: None, size: None });
        passes.chain(menu).chain(self.remuxes()).collect()
    }
}

/// The piece of work that a job does now.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub work: Work,
    /// How much of it is done, from 0 to 1, when that is known.
    pub fraction: Option<f64>,
    /// The fraction at which the count of its time began.
    pub from: f64,
    /// The time since the count began. Without a fraction, the time since the piece began.
    pub elapsed_ms: u64,
}

impl Running {
    /// The time in milliseconds that is left: at the piece's own speed after a twentieth, else by `expected_ms`, the
    /// time that such a piece takes. None when neither is there.
    fn left(&self, expected_ms: Option<u64>) -> Option<u64> {
        if let Some(fraction) = self.fraction {
            let done = fraction - self.from;
            // The margin is for a twentieth that a subtraction of floats gives as a little less.
            if done >= OWN_SPEED_FROM - 1e-9 && self.elapsed_ms > 0 {
                return Some((self.elapsed_ms as f64 * (1.0 - fraction) / done).round() as u64);
            }
        }
        let expected_ms = expected_ms?;
        Some(match self.fraction {
            Some(fraction) => (expected_ms as f64 * (1.0 - fraction)).round() as u64,
            None => expected_ms.saturating_sub(self.elapsed_ms),
        })
    }
}

/// One job, as `estimate` takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct JobLine {
    pub id: String,
    /// Where its disc is read, for a rip and a disc copy.
    pub origin: Option<Origin>,
    pub stage: Stage,
    pub running: Option<Running>,
    /// What it has to do after the running piece. None when that is not known.
    pub to_come: Option<ToCome>,
    /// How long it takes before each rip or extraction of an extra begins to copy, in milliseconds: MakeMKV starts
    /// anew for each and opens the disc or the copy again (KP6-E26).
    pub opening_ms: u64,
}

impl JobLine {
    /// When the disc is out: now when it is out already.
    fn disc_end(&self, now_ms: u64, pace: &Pace) -> End {
        let now = End::At(now_ms);
        match &self.to_come {
            Some(ToCome { disc: None, .. }) => now,
            Some(ToCome { disc: Some(pieces), .. }) => now.after(self.sum(pace, self.running.as_ref(), Some(pieces))),
            None => End::NotYet,
        }
    }

    /// The time in milliseconds that the file phase still takes. The running piece is part of it once the disc is out.
    fn library_ms(&self, pace: &Pace) -> Option<u64> {
        let pieces = self.to_come.as_ref().and_then(|to_come| to_come.library.as_deref());
        self.sum(pace, self.running.as_ref().filter(|_| self.stage != Stage::Disc), pieces)
    }

    /// The time in milliseconds of `running` and `pieces` together. None when that of any one is not known.
    fn sum(&self, pace: &Pace, running: Option<&Running>, pieces: Option<&[Work]>) -> Option<u64> {
        let left = running.map(|running| running.left(self.time(pace, &running.work)));
        let later = pieces?.iter().map(|work| self.time(pace, work));
        left.into_iter().chain(later).try_fold(0u64, |sum, ms| Some(sum.saturating_add(ms?)))
    }

    /// The time in milliseconds that the whole of `work` takes by the samples, with the opening before an extra. None
    /// when no sample counts.
    fn time(&self, pace: &Pace, work: &Work) -> Option<u64> {
        let opening_ms = if work.kind == work.kind.of_movie() { 0 } else { self.opening_ms };
        Some(pace.middle(work, self.origin.as_ref())?.saturating_add(opening_ms))
    }

    /// Whether the user is asked before the file phase, so that the job takes no place in it now.
    fn asks_first(&self) -> bool {
        self.to_come.as_ref().is_some_and(|to_come| to_come.library.is_none())
    }
}

/// The places of the file phase. A job keeps its place while it waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    /// How many there are. 0 counts as 1.
    pub count: usize,
    /// The IDs of the jobs that have one. There can be more of them than places.
    pub holders: Vec<String>,
    /// The IDs of the jobs that wait for one, the first in line first.
    pub queue: Vec<String>,
}

/// One expected time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Unix seconds.
    At(u64),
    /// Something that counts is not known yet.
    NotYet,
    /// A job ahead of this one waits.
    Behind,
}

/// What is expected of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expected {
    Times {
        /// When the disc is out. None when it is out.
        disc: Option<When>,
        /// When the film is in the library. None when the user is asked first.
        library: Option<When>,
    },
    /// The job itself waits.
    Waits(Wait),
}

/// When something ends. The order is that in which places come free: a time, then one that is not known, then never as
/// long as a job waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    /// Unix milliseconds.
    At(u64),
    NotYet,
    Waits,
}

impl End {
    /// The end of what begins here and takes `ms`.
    fn after(self, ms: Option<u64>) -> End {
        match (self, ms) {
            (End::At(start), Some(ms)) => End::At(start.saturating_add(ms)),
            (End::At(_), None) => End::NotYet,
            (End::NotYet | End::Waits, _) => self,
        }
    }

    fn when(self) -> When {
        match self {
            End::At(ms) => When::At(ms / 1000),
            End::NotYet => When::NotYet,
            End::Waits => When::Behind,
        }
    }
}

/// What is expected of each of `jobs`, by its ID. The file phase goes first come, first served: a job whose disc is
/// still in joins the end of the line when its disc is out, in the order of `jobs`.
pub fn estimate(now_ms: u64, pace: &Pace, jobs: &[JobLine], places: &Places) -> BTreeMap<String, Expected> {
    let library = library_ends(now_ms, pace, jobs, places);
    let expected = |job: &JobLine| match (job.stage, &job.to_come) {
        (Stage::Waits(wait), _) => Expected::Waits(wait),
        (Stage::Planning, _) | (Stage::Disc, None) => {
            Expected::Times { disc: Some(When::NotYet), library: Some(When::NotYet) }
        }
        (Stage::File, None) => Expected::Times { disc: None, library: Some(When::NotYet) },
        (Stage::Disc | Stage::File, Some(to_come)) => Expected::Times {
            disc: to_come.disc.as_ref().map(|_| job.disc_end(now_ms, pace).when()),
            library: to_come
                .library
                .as_ref()
                .map(|_| library.get(job.id.as_str()).map_or(When::NotYet, |end| end.when())),
        },
    };
    jobs.iter().map(|job| (job.id.clone(), expected(job))).collect()
}

/// When each job that has or will have a place in the file phase leaves it. An ID that `jobs` does not hold counts as a
/// job of which nothing is known.
fn library_ends<'a>(now_ms: u64, pace: &Pace, jobs: &'a [JobLine], places: &'a Places) -> BTreeMap<&'a str, End> {
    let count = places.count.max(1);
    let now = End::At(now_ms);
    let find = |id: &String| jobs.iter().find(|job| job.id == *id);
    let mut by_id = BTreeMap::new();
    let mut ends = Vec::new();
    for id in &places.holders {
        let end = match find(id) {
            Some(JobLine { stage: Stage::Waits(_), .. }) => End::Waits,
            job => now.after(job.and_then(|job| job.library_ms(pace))),
        };
        ends.push(end);
        by_id.insert(id.as_str(), end);
    }
    let queued = places.queue.iter().map(|id| (id.as_str(), find(id), now));
    let on_disc = jobs.iter().filter(|job| job.stage == Stage::Disc);
    let on_disc = on_disc.map(|job| (job.id.as_str(), Some(job), job.disc_end(now_ms, pace)));
    for (id, job, ready) in queued.chain(on_disc) {
        if job.is_some_and(JobLine::asks_first) {
            continue;
        }
        // Without a free place it begins when so many of those ahead have left that one is free.
        ends.sort_unstable();
        let start = ends.len().checked_sub(count).map_or(ready, |taken| ready.max(ends[taken]));
        let end = start.after(job.and_then(|job| job.library_ms(pace)));
        ends.push(end);
        by_id.insert(id, end);
    }
    by_id
}

/// Whether `now` tells a client something else than `sent` did: a time that moved by five minutes or more, or any other
/// change.
pub fn moved(sent: &Expected, now: &Expected) -> bool {
    let differs = |sent: Option<When>, now: Option<When>| match (sent, now) {
        (Some(When::At(sent)), Some(When::At(now))) => sent.abs_diff(now) >= FIVE_MINUTES,
        _ => sent != now,
    };
    match (*sent, *now) {
        (Expected::Times { disc, library }, Expected::Times { disc: disc_now, library: library_now }) => {
            differs(disc, disc_now) || differs(library, library_now)
        }
        _ => sent != now,
    }
}

/// `unix` to the nearest five minutes.
pub fn five_minutes(unix: u64) -> u64 {
    unix.saturating_add(FIVE_MINUTES / 2) / FIVE_MINUTES * FIVE_MINUTES
}

/// `expected` in words. `local` gives a Unix time as local time, `yyyy-MM-dd HH:mm`.
pub fn sentence(expected: &Expected, now_unix: u64, local: &dyn Fn(u64) -> String) -> String {
    let time = |unix: u64| {
        let text = local(five_minutes(unix));
        let clock = text.get(text.len().saturating_sub(5)..).unwrap_or(&text);
        match text.get(..10) {
            Some(day) if unix.saturating_sub(now_unix) >= DAY => format!("{clock} on {day}"),
            _ => clock.to_string(),
        }
    };
    let in_library = |unix: u64| format!("In the library at about {}, if nothing has to be asked.", time(unix));
    match *expected {
        Expected::Times { disc: Some(When::At(disc)), library } => {
            let library = match library {
                Some(When::At(library)) => in_library(library),
                Some(When::NotYet) => "No estimate yet for the library.".to_string(),
                Some(When::Behind) => "No time yet for the library: a job ahead of this one waits.".to_string(),
                None => "Then lazymkv needs your answers.".to_string(),
            };
            format!("Disc out at about {}. {library}", time(disc))
        }
        Expected::Times { disc: None, library: Some(When::At(library)) } => in_library(library),
        Expected::Times { disc: None, library: Some(When::Behind) } => {
            "No time yet: a job ahead of this one waits.".to_string()
        }
        Expected::Times { disc: None, library: None } => "lazymkv needs your answers next.".to_string(),
        Expected::Times { .. } => "No estimate yet.".to_string(),
        Expected::Waits(wait) => {
            let what = match wait {
                Wait::Share => "a share that does not answer.",
                Wait::Space => "free space.",
                Wait::Makemkv => "MakeMKV: its licence or its version.",
                Wait::Network => "the internet: the disc needs a key.",
                Wait::Lookup => "an answer about its title.",
                Wait::Tool => "a program that is missing or still busy.",
                Wait::Answers => "your answers.",
                Wait::Disc => "the disc in the drive.",
                Wait::OwnDisc => "its disc: put it in again.",
            };
            format!("No time while it waits for {what}")
        }
    }
}

#[cfg(test)]
mod tests;
