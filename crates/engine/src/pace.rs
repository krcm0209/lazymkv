//! What the owner thread keeps of the jobs' work for the expected times: which passes are to come, what runs and since
//! when, and what is done. `lazymkv_core::pace` makes the times of it.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use lazymkv_core::codec::file_codec_names;
use lazymkv_core::disc::{disc, Disc, StreamKind, Title};
use lazymkv_core::job::State;
use lazymkv_core::keep::{FileTracks, PassesFile, TitleFacts};
use lazymkv_core::pace::{
    stage, to_come, Expected, JobLine, JobWork, Origin, Pace, PaceKind, Places, Running, Sample, Stage, TitleWork,
    ToCome, Wait, When, Work,
};
use lazymkv_core::plan::tv::{disc_format, DiscFormat};
use lazymkv_core::plan::{Mode, Plan, PlannedRole, PlannedTitle};
use lazymkv_core::record::JobRecord;
use lazymkv_core::robot::{parse, Scan};
use lazymkv_core::settings::Settings;
use lazymkv_core::subtitle::text::is_text_codec;
use lazymkv_core::tracks::audio::AudioFacts;
use lazymkv_core::unread::{is_done, is_given_up};
use lazymkv_dev::cmd::passes::nothing_due;
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::Host;
use lazymkv_tools::MENU_FILES_DIR;

use crate::file_phase::{job_passes, job_work};
use crate::menu_map::{has_mark, ready, AgentSeam};
use crate::passes::runs;
use crate::step10::read_language;
use crate::steps::{disc_bytes, exit_file, gets_decided, staged_titles, step10_due, COPY_SCAN};

#[cfg(test)]
pub(crate) mod tests;

/// How long a piece has to count without a fall before its fraction says anything. The driver does not pass on how far
/// the opening of the disc is, which it knows by MakeMKV's numbers for it. With other numbers MakeMKV still counts to
/// the end here while it opens the disc, and then again from nothing.
const SETTLE_MS: u64 = 120_000;

/// What the listing says of the titles of one plan, by title key: the tables that stand in for a passes.json.
type Listed = BTreeMap<String, PassesFile>;

/// What is to come of one title's file.
#[derive(Debug, PartialEq, Eq)]
struct TitlePasses {
    /// The passes that run over it, in their order.
    kinds: Vec<PaceKind>,
    /// Whether it needs the map of the disc's menu.
    menu: bool,
}

/// The passes that the measuring step will run over the file of `planned`, a title of `plan`, and whether the title
/// needs the menu map. This is the one place that knows it. The step fixes the passes in the title's passes.json before
/// its first run; until then, and when that file does not read, the disc's listing alone says them. What the listing
/// cannot say yet makes a pass due that is then skipped, and such a pass leaves at the end of its title. `listed` keeps
/// what the listing says of the titles of `plan`. Err says why nothing is known.
fn passes_to_come(
    job_dir: &Path,
    scan: &Scan,
    typed: &Disc,
    plan: &Plan,
    planned: &PlannedTitle,
    settings: &Settings,
    listed: &mut Listed,
) -> Result<TitlePasses, String> {
    let title = typed.title(planned.title)?;
    let decided = gets_decided(plan, planned);
    let table = table_of(job_dir, title, plan, planned, settings, listed)?;
    let audio = title.streams.iter().any(|stream| stream.kind == StreamKind::Audio);
    let evidence = table.as_ref().map_or(settings.keep_tuning_evidence, |table| table.evidence);
    let runs = runs(table.as_ref(), evidence, audio, step10_due(scan, typed, planned, None, None)?);
    let mut kinds = Vec::new();
    if runs.step10 {
        kinds.push(PaceKind::Subtitles);
        if has_pictures_to_read(title) {
            kinds.push(PaceKind::Reading);
        }
    }
    kinds.extend(runs.audio.pace_kind());
    Ok(TitlePasses { kinds, menu: decided && table.is_none_or(|table| table.menu_map.due) })
}

/// The title's passes.json, or what the listing gives in its place, with `evidence` as the step would write it. None
/// in a job from before the choices.
fn table_of(
    job_dir: &Path,
    title: &Title,
    plan: &Plan,
    planned: &PlannedTitle,
    settings: &Settings,
    listed: &mut Listed,
) -> Result<Option<PassesFile>, String> {
    let answers = settings.answers()?;
    if answers.before_choices {
        return Ok(None);
    }
    let evidence = settings.keep_tuning_evidence;
    if !gets_decided(plan, planned) {
        return Ok(Some(PassesFile { evidence, ..nothing_due("the title is not wanted") }));
    }
    if let Some(fixed) = job_passes(job_dir, &planned.key) {
        return Ok(Some(fixed));
    }
    let made = || {
        // This reads the whole job folder.
        let work = job_work(&Ctx::from_process(), job_dir, plan, &planned.key);
        let (nothing_said, no_file) = (AudioFacts::default(), FileTracks::new());
        let facts = TitleFacts::read(title, &work, &nothing_said, &BTreeSet::new(), &no_file, &answers);
        let table = PassesFile::of(&answers, &facts, &|stream| i64::from(stream));
        let table = if settings.menu_agent_command.is_off() { table.without_menu() } else { table };
        PassesFile { evidence, ..table }
    };
    Ok(Some(listed.entry(planned.key.clone()).or_insert_with(made).clone()))
}

/// Whether `title` has a subtitle track that the reader reads (`step10::ocr_streams`), as far as the listing says it.
fn has_pictures_to_read(title: &Title) -> bool {
    title.streams.iter().any(|stream| {
        stream.kind == StreamKind::Subtitles
            && read_language(stream.language.as_deref())
            && !file_codec_names(&stream.file_codec).iter().any(|name| is_text_codec(Some(name)))
    })
}

/// Whether the step would start a run for the menu map of the job in `job_dir`, if one of its titles needs it. It asks
/// what the step asks before it refuses, so a job that will get no map waits for no speed of maps. `is_ready` keeps
/// the answer of the checks that read programs and the runtime; the mode and the mark are looked at each time.
pub(crate) fn menu_to_come(
    is_ready: &OnceCell<bool>,
    agent: &AgentSeam,
    host: &dyn Host,
    job_dir: &Path,
    record: &JobRecord,
    settings: &Settings,
) -> bool {
    let checks = || job_dir.join(MENU_FILES_DIR).is_dir() && ready(agent, host, record, settings).is_ok();
    !settings.menu_agent_command.is_off() && !has_mark(job_dir) && *is_ready.get_or_init(checks)
}

/// Where a job stands. `disc_in`: its disc is in a drive and is noted. `in_line`: it waits for the drive, since it was
/// answered (`Owner::placed`) or its disc was put in again (`Owner::disc_in_line`). None for a job that is over. A job
/// that needs its disc and has it not waits for it, whatever else is known of it. One in line waits for the disc that
/// is in the drive until it goes on, which its state then says.
pub(crate) fn stage_of(state: &State, disc_in: bool, in_line: bool) -> Option<Stage> {
    let stands = stage(state);
    if state.is_disc_phase() && !disc_in {
        return Some(Stage::Waits(if in_line { Wait::Disc } else { Wait::OwnDisc }));
    }
    match stands {
        None | Some(Stage::Waits(_)) if in_line => Some(Stage::Waits(Wait::Disc)),
        stands => stands,
    }
}

/// Whether a job in `state` reads its disc title by title, so that a title can be given up.
fn reads_titles(state: &State) -> bool {
    matches!(state, State::Planned { mode: Mode::Direct } | State::Ripping | State::RipVerified { after_copy: false })
}

/// Whether a title of the job was given up for this disc. Such a job fails once the disc is out.
pub(crate) fn is_lost(record: &JobRecord, state: &State) -> bool {
    reads_titles(state) && record.titles.iter().any(|title| is_given_up(record, title))
}

/// Says in `expected` that nothing is known of the library time of `lost`, whose titles are not all read. `estimate`
/// has no word for it: it took the job for one whose user is asked first, which has no place in the file phase either.
pub(crate) fn say_lost(expected: &mut BTreeMap<String, Expected>, lost: &str) {
    if let Some(Expected::Times { library, .. }) = expected.get_mut(lost) {
        *library = Some(When::NotYet);
    }
}

/// `places` with `just_out` at the end of the line, as far as they are not in it: jobs whose disc is just out, which
/// are told of before they get their place there.
pub(crate) fn with_just_out(places: Places, just_out: impl Iterator<Item = String>) -> Places {
    let Places { count, holders, mut queue } = places;
    for id in just_out {
        if !holders.contains(&id) && !queue.contains(&id) {
            queue.push(id);
        }
    }
    Places { count, holders, queue }
}

/// How long a run of the job in `job_dir` took in milliseconds, by the name of its recording. None when it did not run.
fn run_ms(job_dir: &Path, name: &str) -> Option<u64> {
    exit_file(&job_dir.join(name)).map(|(_, ms)| ms)
}

/// How long MakeMKV takes to open what a piece of `kind` reads, in milliseconds: as long as the job's own scan of it,
/// which does nothing else (KP6-E26). So it is this disc's time on this PC. None for a kind that does not count it.
pub(crate) fn opening_ms(job_dir: &Path, kind: PaceKind) -> Option<u64> {
    match kind {
        PaceKind::RipExtra => run_ms(job_dir, "scan.txt"),
        PaceKind::ExtractExtra => run_ms(job_dir, COPY_SCAN),
        _ => None,
    }
}

/// The sample of `work` that took `ms`. Only of a rip and a disc copy it says where the disc was read.
pub(crate) fn sample_of(work: &Work, ms: u64, origin: impl FnOnce() -> Option<Origin>) -> Sample {
    let origin = if work.kind.reads_the_disc() { origin() } else { None };
    let (drive, disc) = origin.map(|origin| (origin.drive, origin.disc)).unzip();
    Sample { kind: work.kind, drive, disc, size: work.size, ms }
}

/// What the owner keeps for the expected times.
pub(crate) struct Paces {
    /// The speeds, as `pace.json` has them.
    pub pace: Pace,
    pub watch: Watch,
    /// What each job's last summary said.
    pub sent: BTreeMap<String, Expected>,
    /// Whether something happened that can move a time since the clients were told.
    pub due: bool,
}

impl Paces {
    pub(crate) fn new(pace: Pace, watch: Watch) -> Paces {
        Paces { pace, watch, sent: BTreeMap::new(), due: false }
    }
}

/// The work of each job as the engine sees it, in memory only: what runs, what is done, and what its files say.
pub(crate) struct Watch {
    agent: AgentSeam,
    host: Arc<dyn Host>,
    jobs: BTreeMap<String, Watched>,
}

/// One job.
#[derive(Default)]
struct Watched {
    running: Option<Piece>,
    /// The pieces that are done, or that are not to come any more.
    done: BTreeSet<Which>,
    facts: Option<Facts>,
}

/// Which piece it is: its kind, of an extra that of a movie, and its title. Of a reading that runs the size is another
/// one, and an extraction can go by a newer plan than the record's, which calls other titles extras.
type Which = (PaceKind, Option<String>);

fn which(work: &Work) -> Which {
    (work.kind.of_movie(), work.title.clone())
}

/// Whether MakeMKV does the work of `kind`. It opens the disc or its copy first, of which no fraction tells.
fn opens_first(kind: PaceKind) -> bool {
    matches!(kind.of_movie(), PaceKind::Rip | PaceKind::Copy | PaceKind::Extract)
}

/// A piece that runs.
struct Piece {
    work: Work,
    /// When it began.
    began_ms: u64,
    /// When the count of its time began.
    start_ms: u64,
    /// The fraction at which that was.
    from: f64,
    /// The newest fraction. None before the first.
    fraction: Option<f64>,
    /// The latest time that was seen, to notice a clock that was set back.
    seen_ms: u64,
}

/// What the job's files say, as long as its plan is `plan`.
struct Facts {
    plan: Plan,
    /// None when they could not be read.
    disc: Option<DiscFacts>,
}

struct DiscFacts {
    scan: Scan,
    typed: Disc,
    format: DiscFormat,
    bytes: Option<u64>,
    /// `menu_to_come` keeps its answer here.
    is_ready: OnceCell<bool>,
    /// Each title's table is made when it is first needed, and kept as long as the plan: the owner thread asks for the
    /// passes after each piece of news, and to make one takes a walk through the whole job folder.
    listed: Listed,
    /// None until they are asked for, and again after each piece of news.
    passes: Option<Result<JobPasses, String>>,
}

/// The passes to come over the files of a job.
struct JobPasses {
    /// By title key.
    titles: BTreeMap<String, Vec<PaceKind>>,
    /// Whether a menu map is to come.
    menu: bool,
    /// How long it takes before the rip of an extra begins to copy, in milliseconds: the listing of the drives, and
    /// `opening_ms`.
    before_a_rip_ms: u64,
    /// The same for an extraction, which needs no listing.
    before_an_extraction_ms: u64,
}

impl Watch {
    /// `agent` and `host` are for `menu_to_come`.
    pub(crate) fn new(agent: AgentSeam, host: Arc<dyn Host>) -> Watch {
        Watch { agent, host, jobs: BTreeMap::new() }
    }

    /// `work` of `job` begins now, for the first time or once more.
    pub(crate) fn began(&mut self, job: &str, work: Work, now_ms: u64) {
        let watched = self.jobs.entry(job.to_string()).or_default();
        watched.done.remove(&which(&work));
        let (began_ms, start_ms, seen_ms) = (now_ms, now_ms, now_ms);
        watched.running = Some(Piece { work, began_ms, start_ms, from: 0.0, fraction: None, seen_ms });
        watched.look_again();
    }

    /// The running piece of `job` is `fraction` done, which is held to 0 to 1. One that is no number says nothing.
    pub(crate) fn fraction(&mut self, job: &str, fraction: f64, now_ms: u64) {
        let running = self.jobs.get_mut(job).and_then(|watched| watched.running.as_mut());
        if let Some(piece) = running.filter(|_| fraction.is_finite()) {
            piece.count(Some(fraction.clamp(0.0, 1.0)), now_ms);
        }
    }

    /// `work` of `job` is done, or is not to come any more. It can be said more than once.
    pub(crate) fn ended(&mut self, job: &str, work: &Work) {
        let watched = self.jobs.entry(job.to_string()).or_default();
        watched.running.take_if(|piece| which(&piece.work) == which(work));
        watched.done.insert(which(work));
        watched.look_again();
    }

    /// Nothing of `job` runs any more. A piece that ran and did not end is to come again.
    pub(crate) fn stopped(&mut self, job: &str) {
        if let Some(watched) = self.jobs.get_mut(job) {
            watched.running = None;
            watched.look_again();
        }
    }

    /// `job` has nothing to come, or waits: what it does next is counted anew.
    pub(crate) fn forget(&mut self, job: &str) {
        self.jobs.remove(job);
    }

    /// The kind of the piece that runs.
    pub(crate) fn running(&self, job: &str) -> Option<PaceKind> {
        self.jobs.get(job)?.running.as_ref().map(|piece| piece.work.kind)
    }

    /// The rip of `job` that runs and has no fraction yet, because MakeMKV still opens the disc for it.
    pub(crate) fn opening(&self, job: &str) -> Option<&Work> {
        let piece = self.jobs.get(job)?.running.as_ref()?;
        let opens = piece.fraction.is_none() && piece.work.kind.of_movie() == PaceKind::Rip;
        opens.then_some(&piece.work)
    }

    /// The job of `record` as `estimate` takes it, at `now_ms` and in `state`, which can be a later one than the
    /// record's. None for a job that is over. The files in `job_dir` are read at the first line after a new plan, and
    /// those of the passes after each piece of news.
    pub(crate) fn line(
        &mut self,
        job_dir: &Path,
        record: &JobRecord,
        settings: &Settings,
        state: &State,
        now_ms: u64,
    ) -> Option<JobLine> {
        let stage = stage(state)?;
        let id = record.id.clone();
        let mut line = JobLine { id, origin: None, stage, running: None, to_come: None, opening_ms: 0 };
        if !matches!(stage, Stage::Disc | Stage::File) {
            return Some(line);
        }
        let watched = self.jobs.entry(record.id.clone()).or_default();
        line.running = watched.running.as_mut().map(|piece| piece.at(now_ms));
        let Some(facts) = watched.facts_of(job_dir, record) else {
            return Some(line);
        };
        line.origin = Some(Origin { drive: record.drive.clone(), disc: facts.format });
        let work = facts.work(&self.agent, self.host.as_ref(), job_dir, record, settings, state);
        line.opening_ms = facts.before_an_extra_ms(state);
        let whole = work.and_then(|work| to_come(state, &work));
        line.to_come = whole.map(|ToCome { disc, library }| ToCome {
            disc: disc.map(|pieces| watched.left_of(pieces)),
            library: library.filter(|_| !is_lost(record, state)).map(|pieces| watched.left_of(pieces)),
        });
        Some(line)
    }

    /// Where the disc of `record` is read. None when the job's files do not say it. Nothing is kept of a job that is
    /// not watched, since the last word of a job can come after it was forgotten.
    pub(crate) fn origin(&mut self, job_dir: &Path, record: &JobRecord) -> Option<Origin> {
        let mut unwatched = Watched::default();
        let watched = self.jobs.get_mut(&record.id).unwrap_or(&mut unwatched);
        let disc = watched.facts_of(job_dir, record)?.format;
        Some(Origin { drive: record.drive.clone(), disc })
    }
}

impl Watched {
    /// The passes and the menu are looked at again with the next line. A step writes passes.json, or its mark, between
    /// two pieces of news, never between two fractions.
    fn look_again(&mut self) {
        if let Some(disc) = self.facts.as_mut().and_then(|facts| facts.disc.as_mut()) {
            disc.passes = None;
        }
    }

    /// What the files in `job_dir` say, read once for each plan. Files that could not be read are not tried again
    /// before the plan is another one.
    fn facts_of(&mut self, job_dir: &Path, record: &JobRecord) -> Option<&mut DiscFacts> {
        let plan = record.plan.as_ref()?;
        if self.facts.as_ref().is_none_or(|facts| facts.plan != *plan) {
            self.facts = Some(Facts { plan: plan.clone(), disc: DiscFacts::read(job_dir) });
        }
        self.facts.as_mut()?.disc.as_mut()
    }

    /// `pieces` without the one that runs and those that are done.
    fn left_of(&self, pieces: Vec<Work>) -> Vec<Work> {
        let is_now = |work: &Work| self.running.as_ref().is_some_and(|piece| which(&piece.work) == which(work));
        let is_done = |work: &Work| self.done.contains(&which(work));
        pieces.into_iter().filter(|work| !is_now(work) && !is_done(work)).collect()
    }
}

impl Piece {
    /// Takes the time, and the fraction when there is a new one. A fraction that falls, a clock that was set back, and
    /// the first fraction of a piece that `opens_first` begin the count anew: now, at the newest fraction.
    fn count(&mut self, fraction: Option<f64>, now_ms: u64) {
        let last = self.fraction.unwrap_or(0.0);
        let newest = fraction.unwrap_or(last);
        let is_open = self.fraction.is_none() && fraction.is_some() && opens_first(self.work.kind);
        if is_open || newest < last || now_ms < self.seen_ms {
            (self.start_ms, self.from) = (now_ms, newest);
        }
        if now_ms < self.seen_ms {
            self.began_ms = now_ms;
        }
        self.seen_ms = now_ms;
        self.fraction = fraction.or(self.fraction);
    }

    /// The piece at `now_ms`, without its fraction until it has counted for `SETTLE_MS`.
    fn at(&mut self, now_ms: u64) -> Running {
        self.count(None, now_ms);
        let counted_ms = now_ms - self.start_ms;
        let fraction = self.fraction.filter(|_| counted_ms >= SETTLE_MS);
        let elapsed_ms = if fraction.is_some() { counted_ms } else { now_ms - self.began_ms };
        Running { work: self.work.clone(), fraction, from: self.from, elapsed_ms }
    }
}

impl DiscFacts {
    fn read(job_dir: &Path) -> Option<DiscFacts> {
        let scan = parse(&String::from_utf8_lossy(&fs::read(job_dir.join("scan.txt")).ok()?));
        let typed = disc(&scan).ok()?;
        let (format, bytes) = (disc_format(&typed), disc_bytes(job_dir));
        Some(DiscFacts { scan, typed, format, bytes, is_ready: OnceCell::new(), listed: Listed::new(), passes: None })
    }

    /// The job's work in `state`, in which a title that was given up is read no more, and of an extra that is left out
    /// nothing is to come (KP6-E24). A job with a title given up reads no extra either, since `next_title` takes one
    /// only when every main title is done. None when its passes are not known.
    fn work(
        &mut self,
        agent: &AgentSeam,
        host: &dyn Host,
        job_dir: &Path,
        record: &JobRecord,
        settings: &Settings,
        state: &State,
    ) -> Option<JobWork> {
        let plan = record.plan.as_ref()?;
        if self.passes.is_none() {
            self.passes = Some(self.read_passes(agent, host, job_dir, record, plan, settings));
        }
        let passes = self.passes.as_ref()?.as_ref().ok()?;
        let title_of = |key: &str| record.titles.iter().find(|title| title.key == key);
        let is_out = |key: &str| {
            title_of(key).is_some_and(|title| is_done(title) || (reads_titles(state) && is_given_up(record, title)))
        };
        let is_left_out = |key: &str| title_of(key).is_some_and(|title| title.left_out.is_some());
        let lost = is_lost(record, state);
        let titles = plan.titles.iter().map(|planned| TitleWork {
            key: planned.key.clone(),
            size: planned.size,
            out: is_out(&planned.key) || (lost && planned.role.is_extra()),
            wanted: planned.role != PlannedRole::NotWanted && !is_left_out(&planned.key),
            extra: planned.role.is_extra(),
            passes: passes.titles.get(&planned.key).cloned().unwrap_or_default(),
        });
        Some(JobWork { mode: plan.mode, disc_bytes: self.bytes, titles: titles.collect(), menu: passes.menu })
    }

    /// How long it takes in `state` before an extra begins to copy (KP6-E26), as far as `work` found it out.
    fn before_an_extra_ms(&self, state: &State) -> u64 {
        match &self.passes {
            Some(Ok(passes)) if *state == State::Extracting => passes.before_an_extraction_ms,
            Some(Ok(passes)) => passes.before_a_rip_ms,
            _ => 0,
        }
    }

    fn read_passes(
        &mut self,
        agent: &AgentSeam,
        host: &dyn Host,
        job_dir: &Path,
        record: &JobRecord,
        plan: &Plan,
        settings: &Settings,
    ) -> Result<JobPasses, String> {
        let (mut titles, mut needs_map) = (BTreeMap::new(), false);
        for planned in staged_titles(plan) {
            let (scan, typed, listed) = (&self.scan, &self.typed, &mut self.listed);
            let passes = passes_to_come(job_dir, scan, typed, plan, planned, settings, listed)?;
            titles.insert(planned.key.clone(), passes.kinds);
            needs_map |= passes.menu;
        }
        let menu = needs_map && menu_to_come(&self.is_ready, agent, host, job_dir, record, settings);
        let opening = |kind: PaceKind| opening_ms(job_dir, kind).unwrap_or(0);
        let listing_ms = run_ms(job_dir, "drive-list.txt").unwrap_or(0);
        let before_a_rip_ms = listing_ms.saturating_add(opening(PaceKind::RipExtra));
        Ok(JobPasses { titles, menu, before_a_rip_ms, before_an_extraction_ms: opening(PaceKind::ExtractExtra) })
    }
}
