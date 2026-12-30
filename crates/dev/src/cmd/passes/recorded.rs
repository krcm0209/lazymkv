//! The proof over recorded titles that a skip is safe (the what-to-keep design, part 10.4). Every recorded title is
//! decided with everything that was measured of it and again with only what `title_passes` calls due, for each of the
//! 97 answers for the sound and of the 97 for the subtitles. `testsupport::skips` gives the answers and says what must
//! be equal, and what is not compared.
//!
//! Only a pair whose two sides read different facts says something, so the others are counted apart. So are those for
//! which a due pass has no whole result (`Found::apart`): Decide then asks, and no decision of this proof does. How
//! much the recordings can show is measured too: the same titles again with a pass called not due that is due.
//!
//! `levels.rs` reads what the levels found. The recordings are private: no output names a title or a folder, only a
//! title's place in the list.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use lazymkv_core::audio::rule::{Verdict, RULE_VERSION};
use lazymkv_core::codec::Family;
use lazymkv_core::keep::{todays_answers, Answers, FirstTrack, Language, Sound, TitleFacts};
use lazymkv_core::lang::wanted_languages;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::menu::FILE_NAME as MENU_MAP;
use lazymkv_core::plan::{Plan, PlannedRole, PlannedTitle};
use lazymkv_core::recording::files::{rip_label, MkvTrack, MkvmergeIdent, Selection};
use lazymkv_core::recording::header::{HEADER, OLD_HEADER};
use lazymkv_core::remembered::AudioOverride;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::REVIEW_FILE;
use lazymkv_core::subtitle::text::Role;
use lazymkv_core::testsupport::skips::{
    is_elsewhere, sound_answers, sound_differs, subtitle_answers, Change, Difference, Exception, SubtitlePair, Tally,
};
use lazymkv_core::tracks::audio::{decide_audio, AudioDecision, AudioDrop, AudioFacts};
use lazymkv_core::tracks::subtitle::{decide_subtitles, SubtitleDecision, SubtitleFacts, FORCED_MAX_EVENTS};
use lazymkv_core::verify::failure_reviews;
use serde_json::{json, Value};

use self::levels::{
    with_copies, without_series, Known, Levels, Source, COPY, COPY_AGAINST, DOCUMENT_NOT_READ, DOCUMENT_NOT_WHOLE,
    NOT_RECORDED, NO_DOCUMENT, NO_VERDICT, OTHER_RULE, OTHER_VERDICT,
};
use super::tests::{digest, english, measured, Rip, FILM, QUIET, TALK};
use super::*;
use crate::cmd::decide::{menu_input, read_menu_pair, read_without_sections, rec_folder};
use crate::cmd::plan::{read_sessions, PlanDoc, PlanOptions};
use crate::evidence::{skip, Ctx};
use crate::testutil::{write, Scratch};

mod levels;

/// Why a title is not compared.
const NO_SCAN: &str = "no scan.txt lies beside its folder";
const NO_SUMMARY: &str = "no summary says that its file is whole and which title it is";
const JOB_NOT_READ: &str = "the settings or the plan of its job do not read";
const NOT_READ: &str = "its folder, its scan or the listing of its file does not read";
const NO_PLAN_MADE: &str = "no plan can be made for its disc";
const NOT_KNOWN: &str = "what is known of its tracks does not read";
const NOT_MEASURED: &str = "a file with what was measured does not read";

/// Why a pair is not compared. Decide asks about a due pass that has no whole result, so what it then keeps is no
/// outcome of the table.
const OTHER_MAIN: &str = "since the levels are due, and were recorded against another main track";
const NOT_IN_DOCUMENT: &str = "for want of a measure in the document";
const LEVELS_NOT_WHOLE: &str = "since the levels are due, and not recorded in full";
const CHECKSUMS_NOT_WHOLE: &str = "since the checksums are due, and not recorded in full";
const SUBTITLES_NOT_WHOLE: &str = "since the subtitles are due, and not recorded in full";

/// What was taken away from the side with what is due.
const VERDICT: &str = "a verdict other than keep";
const EQUAL_CHECKSUMS: &str = "equal checksums";
const MENU_WORD: &str = "a word of the menu";
const TIMES: &str = "the times of subtitles";
const TEXT: &str = "the text of subtitles";
/// The rest: what is lacking tells no track from another.
const NOTHING_SAID: &str = "only verdicts of keep, or checksums of which no two are equal,";

/// The places of titles, by what is said of them.
type Places = BTreeMap<&'static str, BTreeSet<usize>>;

/// Pairs, and the places of their titles.
type Pairs = (u64, BTreeSet<usize>);

fn count_pair(pairs: &mut Pairs, at: usize) {
    pairs.0 += 1;
    pairs.1.insert(at);
}

/// One recorded title.
#[derive(Debug, PartialEq)]
struct Place {
    /// The recording's folder: the one of a disc, or of a job.
    recording: PathBuf,
    /// The title's folder in it, which has the header of its file.
    label: String,
    /// Where the text that was read from its subtitles lies.
    text: Option<PathBuf>,
}

/// Every title in the recordings under `root`, at any depth, by the paths of their folders: each folder with a
/// header, header.json or mkvmerge.json, is one. `text` is a tree with the text of subtitles, which goes before the
/// text under `root`.
fn recorded_titles(root: &Path, text: Option<&Path>) -> Vec<Place> {
    let unreadable = "a folder of the recordings does not read";
    let (mut titles, mut texts) = (Vec::new(), Vec::new());
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let (mut is_title, mut is_text) = (false, false);
        for entry in std::fs::read_dir(&folder).expect(unreadable) {
            let entry = entry.expect(unreadable);
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().expect(unreadable).is_dir() {
                folders.extend((name != ".git" && name != "golden").then(|| entry.path()));
            } else {
                is_title |= name == HEADER || name == OLD_HEADER;
                is_text |= name.ends_with(".ocr.jsonl");
            }
        }
        if is_text && folder.ends_with("subs-ocr") {
            texts.push(folder.clone());
        }
        if is_title {
            titles.push(folder);
        }
    }
    titles.sort();
    texts.sort();
    let place = |folder: PathBuf| {
        let (recording, label) = (folder.parent()?, folder.file_name()?.to_string_lossy().into_owned());
        let slug = recording.file_name().unwrap_or_default();
        let given = text.map(|tree| tree.join(slug).join(&label).join("subs-ocr")).filter(|given| given.is_dir());
        let text = given.or_else(|| text_among(&texts, recording, &label));
        Some(Place { recording: recording.to_path_buf(), label, text })
    };
    titles.into_iter().filter_map(place).collect()
}

/// The folder of `texts` with the text of a title's subtitles, of several the one that lies nearest: in the title's own
/// folder, in the job's `tuning/<label>` as the engine writes it, or in another tree with the recording's name.
fn text_among(texts: &[PathBuf], recording: &Path, label: &str) -> Option<PathBuf> {
    let slug = Path::new(recording.file_name()?);
    let ends = [slug.join(label), slug.join("tuning").join(label)].map(|end| end.join("subs-ocr"));
    let shared = |text: &Path| {
        let both = text.components().zip(recording.components());
        both.take_while(|(one, other)| one == other).count()
    };
    let of_title = texts.iter().filter(|text| ends.iter().any(|end| text.ends_with(end)));
    of_title.min_by_key(|text| (std::cmp::Reverse(shared(text)), text.components().count())).cloned()
}

/// What is read of a recorded title before anything is compared.
struct Opened {
    rec: Recording,
    /// With the plan that the title is decided with.
    inputs: DecideInputs,
    plan: PlanDoc,
    kind: Kind,
}

/// What the plan makes of a title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Movie,
    Episode,
    /// The plan leaves it out: an extra, or a title that nobody has named.
    NotPlanned,
}

impl Kind {
    fn words(self) -> &'static str {
        match self {
            Kind::Movie => "movies",
            Kind::Episode => "episodes",
            Kind::NotPlanned => "outside the plan",
        }
    }
}

/// Reads a title for today's answers, whose settings it writes into `scratch`. A folder with a `state.json` is a job's,
/// and there the title is read as the engine's Decide reads it back (`file_phase::read_back_inputs`, which this crate
/// cannot call): with the job's settings and lookups, the user's words, the plan that the job has, and its menu map.
fn open(place: &Place, scratch: &Path) -> Result<Opened, &'static str> {
    let file = |name: &str| place.recording.join(name);
    if !file("scan.txt").is_file() {
        return Err(NO_SCAN);
    }
    let ctx = Ctx::for_test(&place.recording);
    let (rec, label) = rec_folder(&ctx, &file(&place.label).display().to_string()).map_err(|_| NOT_READ)?;
    rip_label(&rec.tree, &rec.dir, &label).map_err(|_| NO_SUMMARY)?;
    let is_job = file("state.json").is_file();
    let job_value = |name: &str| -> Result<Value, &'static str> {
        let text = std::fs::read(file(name)).map_err(|_| JOB_NOT_READ)?;
        serde_json::from_slice(&text).map_err(|_| JOB_NOT_READ)
    };

    let mut settings = if is_job { job_value("settings.json")? } else { json!({}) };
    let keys = settings.as_object_mut().ok_or(JOB_NOT_READ)?;
    keys.insert("keep".to_string(), json!(todays_answers()));
    // They are the answers from before the questions.
    keys.retain(|key, _| key != "prefer_most_channels" && key != "original_language_first");
    let settings_file = scratch.join("settings.json");
    write(&settings_file, settings.to_string());
    let state = if is_job { job_value("state.json")? } else { Value::Null };
    let own_plan = state.get("plan").cloned().unwrap_or_default();
    let own_plan: Option<Plan> = serde_json::from_value(own_plan).map_err(|_| JOB_NOT_READ)?;

    let given = |name: &str| Some(file(name)).filter(|path| is_job && path.is_file());
    let options = PlanOptions {
        settings: Some(settings_file),
        tmdb_search: given("tmdb-search.json"),
        tmdb_record: given("tmdb-record.json"),
        remembered: given("remembered.json"),
        overrides: given(REVIEW_FILE),
        again: given("state.json"),
        sessions: given("sessions.json").filter(|path| read_sessions(&ctx, path).is_ok()),
        planned: given("state.json").filter(|_| own_plan.is_some()),
    };
    let selection = is_job.then_some(Selection::All);
    let mut inputs = read_without_sections(&ctx, &rec, &label, selection, &options).map_err(|_| NOT_READ)?;
    let PlanEntry::Results(mut plan) = inputs.plan.clone() else {
        return Err(NO_PLAN_MADE);
    };
    plan.plan = own_plan.unwrap_or(plan.plan);
    let number = inputs.reconcile.title;
    let planned = plan.plan.titles.iter().find(|planned| planned.title == number);
    let kind = match planned.map(|planned| &planned.role) {
        Some(PlannedRole::Feature { .. }) => Kind::Movie,
        Some(PlannedRole::Episode(_)) => Kind::Episode,
        Some(PlannedRole::NotWanted | PlannedRole::Extra { .. }) | None => Kind::NotPlanned,
    };
    if planned.is_none() {
        // It has tracks to decide on all the same.
        plan.plan.titles.push(PlannedTitle {
            key: String::new(),
            title: number,
            role: PlannedRole::Feature { edition: None, theatrical: false },
            seconds: None,
            size: None,
            source_file: None,
            suggested: false,
            remembered: false,
        });
    }
    inputs.plan = PlanEntry::Results(plan.clone());
    if let Some(map) = given(MENU_MAP) {
        let (map, off) = read_menu_pair(&ctx, &map.display().to_string()).map_err(|_| NOT_MEASURED)?;
        inputs.menu = Some(menu_input(&rec, map, off, &inputs));
    }
    Ok(Opened { rec, inputs, plan, kind })
}

/// What the two sides of a sound pair hear of the levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Hearing {
    Same,
    Fewer,
    Skipped,
    Without,
}

impl Hearing {
    const ALL: [Hearing; 4] = [Hearing::Same, Hearing::Fewer, Hearing::Skipped, Hearing::Without];

    fn words(self) -> &'static str {
        match self {
            Hearing::Same => "with the same verdicts on both sides",
            Hearing::Fewer => "with fewer verdicts on the side with what is due",
            Hearing::Skipped => "with verdicts on the side with everything only",
            Hearing::Without => "with no verdict on either side, since they are against another main track and not due",
        }
    }
}

/// The titles whose levels are from one source.
#[derive(Clone, Debug, Default, PartialEq)]
struct Heard {
    titles: BTreeSet<usize>,
    /// Those with a verdict in a pair that is not left out.
    speak: BTreeSet<usize>,
    /// Those that are not left out.
    pairs: BTreeMap<Hearing, u64>,
}

impl Heard {
    fn pairs(&self, hearing: Hearing) -> u64 {
        self.pairs.get(&hearing).copied().unwrap_or(0)
    }

    fn line(&self) -> String {
        let pairs = Hearing::ALL.map(|hearing| format!("{} {}", self.pairs(hearing), hearing.words()));
        let silent: BTreeSet<&usize> = self.titles.difference(&self.speak).collect();
        format!("({} where they speak, not in {silent:?}; sound pairs: {})", self.speak.len(), pairs.join(", "))
    }
}

/// The pairs in which a pass is due and `Fault` took it away: how much a wrong skip of it would show.
#[derive(Clone, Debug, Default, PartialEq)]
struct TakenAway {
    pairs: Pairs,
    /// Those in which what the pass found says something by itself (`says`). It can also decide without that: a verdict
    /// leaves a commentary out and asks nothing.
    speak: Pairs,
    differ: Pairs,
}

/// What the comparison of some titles gave.
#[derive(Clone, Debug, Default, PartialEq)]
struct Found {
    /// How many were compared.
    titles: u64,
    /// How many of these have the checksums, the times of the subtitles, their text and a menu map.
    with: [u64; 4],
    levels: BTreeMap<Source, Heard>,
    /// Those without results of the levels, by the reason.
    no_levels: Places,
    /// What the documents say that a decision of today would not hear.
    outdated: Places,
    /// Those that were not compared, by the reason.
    not_compared: Places,
    /// The places of those whose file does not have the tracks of the listing (KP4-R8).
    other_tracks: BTreeSet<usize>,
    /// The pairs that are not compared and in no tally, by the reason.
    apart: BTreeMap<&'static str, u64>,
    sound: Tally,
    subtitles: Tally,
    /// The compared pairs by what of the facts one side lacks.
    lacks: BTreeMap<&'static str, Pairs>,
    /// By the pass, where a fault says that a due one is not.
    taken_away: BTreeMap<&'static str, TakenAway>,
    /// The titles of each kind: what tells the file of each from others, and whether today's answers call the subtitles
    /// (step 10), the levels and the checksums due.
    due: BTreeMap<Kind, Vec<(String, [bool; 3])>>,
    /// PGS tracks without clear packets, which have half as many lines by their count as by the measure, and for how
    /// many of them the name changes between "(Forced)" and "(Other)".
    halved: [u64; 2],
    /// The subtitle tracks in another language than English that any answer keeps: all, those with a count and a
    /// measure, those without a count, and those with less than 150 lines only by the count and only by the measure.
    elsewhere: [u64; 5],
}

impl Found {
    /// The counts of both, whichever comes first.
    fn and(mut self, other: Found) -> Found {
        self.titles += other.titles;
        let counts = [
            (&mut self.with[..], &other.with[..]),
            (&mut self.halved, &other.halved),
            (&mut self.elsewhere, &other.elsewhere),
        ];
        for (own, other) in counts {
            own.iter_mut().zip(other).for_each(|(own, other)| *own += other);
        }
        for (kind, titles) in other.due {
            let own = self.due.entry(kind).or_default();
            own.extend(titles);
            own.sort();
        }
        for (source, heard) in other.levels {
            let own = self.levels.entry(source).or_default();
            own.titles.extend(heard.titles);
            own.speak.extend(heard.speak);
            for (hearing, pairs) in heard.pairs {
                *own.pairs.entry(hearing).or_default() += pairs;
            }
        }
        let places = [
            (&mut self.no_levels, other.no_levels),
            (&mut self.outdated, other.outdated),
            (&mut self.not_compared, other.not_compared),
        ];
        for (own, other) in places {
            for (why, places) in other {
                own.entry(why).or_default().extend(places);
            }
        }
        self.other_tracks.extend(other.other_tracks);
        for (why, pairs) in other.apart {
            *self.apart.entry(why).or_default() += pairs;
        }
        let add = |own: &mut Pairs, other: Pairs| {
            own.0 += other.0;
            own.1.extend(other.1);
        };
        for (what, pairs) in other.lacks {
            add(self.lacks.entry(what).or_default(), pairs);
        }
        for (pass, other) in other.taken_away {
            let own = self.taken_away.entry(pass).or_default();
            add(&mut own.pairs, other.pairs);
            add(&mut own.speak, other.speak);
            add(&mut own.differ, other.differ);
        }
        self.sound = self.sound.and(other.sound);
        self.subtitles = self.subtitles.and(other.subtitles);
        self
    }

    /// The pairs of the sound and those of the subtitles.
    fn tally(&self) -> Tally {
        self.sound.clone().and(self.subtitles.clone())
    }

    /// Counts a pair in which `pass` was taken away: whether what it found says something by itself (`says`), and
    /// whether the decision differs without it.
    fn take_away(&mut self, pass: Pass, at: usize, speaks: bool, differs: bool) {
        let own = self.taken_away.entry(pass.name()).or_default();
        for (pairs, is_one) in [(&mut own.pairs, true), (&mut own.speak, speaks), (&mut own.differ, differs)] {
            if is_one {
                count_pair(pairs, at);
            }
        }
    }

    fn apart(&self, why: &str) -> u64 {
        self.apart.get(why).copied().unwrap_or(0)
    }

    /// How many pairs lack this on the side with what is due.
    fn lack(&self, what: &str) -> u64 {
        self.lacks.get(what).map_or(0, |(pairs, _)| *pairs)
    }

    /// Whether the pass that `called_off` took away was missed anywhere: only then could a wrong skip of it be seen.
    fn shows(&self, pass: Pass) -> bool {
        self.taken_away.get(pass.name()).is_some_and(|own| own.differ.0 > 0)
    }

    /// The line on a pass that `called_off` took away.
    fn shown_by(&self, pass: Pass) -> String {
        let TakenAway { pairs, speak, differ } = self.taken_away.get(pass.name()).cloned().unwrap_or_default();
        let shown = |(pairs, titles): Pairs| format!("{pairs} pairs of {} titles", titles.len());
        let cannot = if differ.0 > 0 {
            String::new()
        } else {
            format!("; the recordings cannot show a wrong skip of the {}", pass.name())
        };
        format!(
            "without the {}: due and recorded in full in {}, {} in {}, differs in {}{cannot}",
            pass.name(),
            shown(pairs),
            says(pass),
            shown(speak),
            shown(differ)
        )
    }

    /// The titles whose levels are from this source.
    fn heard(&self, source: Source) -> Heard {
        self.levels.get(&source).cloned().unwrap_or_default()
    }

    /// How many titles were found: each is compared, or has a reason why not.
    fn found(&self) -> u64 {
        self.titles + self.not_compared.values().map(|places| places.len() as u64).sum::<u64>()
    }

    /// How many titles of a kind there are and for how many of them each pass of `due` is due; and the same for their
    /// different files, since one can be recorded twice.
    fn due_of(&self, kind: Kind) -> [[usize; 4]; 2] {
        let titles = self.due.get(&kind).map(Vec::as_slice).unwrap_or_default();
        let mut files: BTreeMap<&str, [bool; 3]> = BTreeMap::new();
        for (file, due) in titles {
            files.entry(file).or_default().iter_mut().zip(due).for_each(|(own, due)| *own |= *due);
        }
        let count = |dues: Vec<[bool; 3]>| {
            let [step_10, levels, checksums] = [0, 1, 2].map(|pass| dues.iter().filter(|due| due[pass]).count());
            [dues.len(), step_10, levels, checksums]
        };
        [count(titles.iter().map(|(_, due)| *due).collect()), count(files.into_values().collect())]
    }

    fn line(&self) -> String {
        let [checksums, times, text, maps] = self.with;
        let [series, documents] = [Source::Series, Source::Document].map(|source| self.heard(source));
        let no_levels = self.titles - (series.titles.len() + documents.titles.len()) as u64;
        let [halved, renamed] = self.halved;
        let [elsewhere, both, uncounted, by_count, by_measure] = self.elsewhere;
        let of_kind = |kind: &Kind| {
            let said = |[count, step_10, levels, checksums]: [usize; 4], of: &str| {
                format!("{count} {of} (step 10 {step_10}, levels {levels}, checksums {checksums})")
            };
            let [titles, files] = self.due_of(*kind);
            format!("{}: {}, {}", kind.words(), said(titles, "titles"), said(files, "different files"))
        };
        let due = self.due.keys().map(of_kind).collect::<Vec<_>>().join(", ");
        let lacks: Vec<String> = self
            .lacks
            .iter()
            .map(|(what, (pairs, titles))| format!("{what} in {pairs} of {} titles", titles.len()))
            .collect();
        let apart: Vec<String> = self.apart.iter().map(|(why, pairs)| format!("{pairs} {why}")).collect();
        format!(
            "{} titles compared, of these {checksums} with checksums, {times} with timed subtitles, {text} with their \
             text and {maps} with a menu map; sound: {}; subtitles: {}; the side with what is due lacks: {}; pairs \
             left out: {}; levels: {} titles with series {}, {} titles with the verdicts of \
             their decide.json {}, {no_levels} titles with neither: {:?}; of the documents a decision of today would \
             not hear all: {:?}; due by today's answers: {due}; {halved} PGS tracks have half as many lines by their \
             count as by the measure, and {renamed} of them change between (Forced) and (Other); of {elsewhere} kept \
             subtitle tracks in another language than English {both} are counted and measured, {uncounted} have no \
             count, {by_count} are short by the count and not by the measure, {by_measure} by the measure and not by \
             the count; titles with other tracks than the listing: {:?}; {} folders with a header.json or \
             mkvmerge.json found = {} compared + {} not compared: {:?}",
            self.titles,
            self.sound.line(),
            self.subtitles.line(),
            listed(lacks),
            listed(apart),
            series.titles.len(),
            series.line(),
            documents.titles.len(),
            documents.line(),
            self.no_levels,
            self.outdated,
            self.other_tracks,
            self.found(),
            self.titles,
            self.found() - self.titles,
            self.not_compared
        )
    }
}

fn listed(texts: Vec<String>) -> String {
    if texts.is_empty() { "nothing".to_string() } else { texts.join(", ") }
}

/// What tells the file of a title from others: the kind, the language and the size of each track.
fn file_of(ident: &MkvmergeIdent) -> String {
    let track = |track: &MkvTrack| {
        format!("{} {:?} {:?}\n", track.r#type, track.properties.get("language"), track.counts())
    };
    ident.tracks.iter().map(track).collect()
}

/// Changes a table before it is followed, to see that the proof finds a wrong one.
type Fault = fn(PassesFile) -> PassesFile;

/// The table as it is.
fn right(table: PassesFile) -> PassesFile {
    table
}

/// A table that is wrong about one pass: it is never due.
fn called_off(pass: Pass) -> Fault {
    match pass {
        Pass::Levels => |table| PassesFile { levels: nothing_due("").levels, ..table },
        Pass::Checksums => |table| PassesFile { checksums: nothing_due("").checksums, ..table },
        Pass::Subtitles => |table| PassesFile { subtitles: nothing_due("").subtitles, ..table },
        Pass::MenuMap => |table| PassesFile { menu_map: nothing_due("").menu_map, ..table },
    }
}

/// `prove_with` for one run that shares no measures.
fn prove(places: &[Place], fault: Fault) -> Found {
    prove_with(places, fault, &Known::default())
}

/// Compares every title, spread over the machine's processors. What it gives does not depend on how many there are.
/// `measures` spares a second run the levels.
fn prove_with(places: &[Place], fault: Fault, measures: &Known) -> Found {
    let folder = Scratch::new("recorded-titles");
    let next = AtomicUsize::new(0);
    let work = || {
        let mut found = Found::default();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(place) = places.get(at) else {
                return found;
            };
            let place_in_list = at + 1;
            let settings = folder.0.join(at.to_string());
            std::fs::create_dir_all(&settings).unwrap();
            let one = compare_title(place_in_list, place, &settings, measures, fault).unwrap_or_else(|why| Found {
                not_compared: BTreeMap::from([(why, BTreeSet::from([place_in_list]))]),
                ..Found::default()
            });
            let [sound, subtitles] = [&one.sound, &one.subtitles].map(|tally| tally.pairs);
            println!("title {place_in_list} of {}: {sound} and {subtitles} pairs", places.len());
            found = found.and(one);
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let found = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads.into_iter().fold(Found::default(), |found, thread| found.and(thread.join().unwrap()))
    });
    assert_eq!(found.found(), places.len() as u64, "a title is neither compared nor named as left out");
    let Tally { pairs, equal, .. } = found.tally();
    let answers = sound_answers(&Language::Own, FirstTrack::Speakers).len() + subtitle_answers().len();
    let apart: u64 = found.apart.values().sum();
    assert_eq!(pairs + equal + apart, answers as u64 * found.titles, "a pair is in no count: {}", found.line());
    found
}

/// What one side of a comparison reads of what was measured.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Reads {
    /// The main track and the candidates, by the file's numbers.
    levels: Option<(i64, Vec<i64>)>,
    checksums: bool,
    subtitles: bool,
    menu: bool,
}

impl Reads {
    /// What the table calls due. With agent mode off no pass makes the menu map, so one that is there is read as it is.
    fn due(table: &PassesFile, makes_no_map: bool) -> Reads {
        let levels = table.levels.main.filter(|_| table.levels.due);
        Reads {
            levels: levels.map(|main| (main, table.levels.candidates.clone())),
            checksums: table.checksums.due,
            subtitles: table.subtitles.due,
            menu: table.menu_map.due || makes_no_map,
        }
    }

    /// A table in which just this is due, for `due_facts`.
    fn table(&self) -> PassesFile {
        let mut table = nothing_due("");
        table.checksums.due = self.checksums;
        table.subtitles.due = self.subtitles;
        table
    }
}

/// An answer with the title's facts and its table.
struct Asked {
    answers: Answers,
    facts: TitleFacts,
    /// The title's own table.
    right: PassesFile,
    /// The one that is followed.
    table: PassesFile,
    /// The file's number of the main track.
    main: Option<i64>,
}

impl Asked {
    /// Whether the pass is due, and the table that is followed says that it is not.
    fn is_taken_away(&self, pass: Pass) -> bool {
        self.right.due(pass) && !self.table.due(pass)
    }
}

/// What `TakenAway.speak` counts of a pass.
fn says(pass: Pass) -> &'static str {
    match pass {
        Pass::Levels => "raises a question",
        Pass::Checksums => "leaves out a copy",
        Pass::Subtitles | Pass::MenuMap => "finds two groups or a doubt",
    }
}

/// Whether what the levels found raises a question about the sound.
fn asks_by_the_levels(decision: &AudioDecision) -> bool {
    let is_doubted = decision.reviews.contains(&ReviewReason::AudioReferenceUnclear) && !decision.doubted_by_menu;
    is_doubted || !decision.in_doubt.is_empty()
}

/// Whether two tracks of the sound have the same packets, and one of them is left out for it.
fn copies_by_the_checksums(decision: &AudioDecision) -> bool {
    decision.dropped.iter().any(|(_, why)| matches!(why, AudioDrop::Duplicate { .. }))
}

/// Whether the times of the subtitles tell two tracks apart, or a doubt is left about them.
fn told_by_the_subtitles(decision: &SubtitleDecision) -> bool {
    decision.groups.len() > 1 || !decision.in_doubt.is_empty()
}

/// The due pass of these that has no whole result in `inputs`, the first one, as `Decide` sees it.
fn not_whole(passes: &[Pass], inputs: &DecideInputs, table: &PassesFile) -> Option<&'static str> {
    let missing = passes.iter().find(|pass| outcome(**pass, inputs, table) == Outcome::Missing)?;
    Some(match missing {
        Pass::Levels => LEVELS_NOT_WHOLE,
        Pass::Checksums => CHECKSUMS_NOT_WHOLE,
        Pass::Subtitles | Pass::MenuMap => SUBTITLES_NOT_WHOLE,
    })
}

/// Compares one title with every answer. `at` is its place in the list, from 1, and `scratch` an empty folder of its
/// own. Err says why it cannot be compared, and never with an error's own text, which names the recording.
fn compare_title(
    at: usize,
    place: &Place,
    scratch: &Path,
    measures: &Known,
    fault: Fault,
) -> Result<Found, &'static str> {
    let Opened { rec, mut inputs, plan, kind } = open(place, scratch)?;
    let no_map = makes_no_map(&inputs, &plan.settings);
    let unmeasured = as_unmeasured(&inputs);
    let mut known = gathered(&unmeasured, &plan, &undecided(&unmeasured)).map_err(|_| NOT_KNOWN)?;
    let mut asked = |answers: Answers| {
        known.answers = answers;
        let facts = known.table();
        let main = facts.main.map(|(main, _)| file_track(&known, main));
        let right = table_of(&known, no_map);
        Asked { answers: known.answers.clone(), facts, table: fault(right.clone()), right, main }
    };
    let todays = asked(plan.settings.answers().map_err(|_| NOT_KNOWN)?);
    assert!(title_passes(&inputs).is_ok_and(|table| table.as_ref() == Some(&todays.right)), "title {at}");
    let sound: Vec<Asked> = sound_answers(&Language::Own, FirstTrack::Speakers).into_iter().map(&mut asked).collect();
    let subtitles: Vec<Asked> = subtitle_answers().into_iter().map(&mut asked).collect();

    let levels = Levels::read(&rec, &place.label, scratch, measures).map_err(|_| NOT_MEASURED)?;
    // The recorded main tracks, each with every track that was measured against it.
    let mut recorded: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for entry in levels.section(None) {
        let AudioEntry::Results(folder) = entry else {
            continue;
        };
        let main = folder.main.get("main").and_then(|text| track_of(text)).ok_or(NOT_MEASURED)?;
        let measured = folder.candidates.iter().filter_map(|candidate| track_of(&candidate.stream));
        recorded.entry(main).or_default().extend(measured);
    }
    if !levels.copies.is_empty() && !inputs.file.level_md5.as_ref().is_ok_and(|read| read.iter().any(is_checksum)) {
        inputs.file.level_md5 = Ok(levels.copies.clone());
    }
    let everything = |main: Option<i64>| Reads {
        levels: main.and_then(|main| Some((main, recorded.get(&main)?.clone()))),
        checksums: true,
        subtitles: true,
        menu: true,
    };

    // Each set of results is read once, whatever the number of answers that ask for it.
    let every = sound.iter().chain(&subtitles);
    let sides = |one: &Asked| {
        [everything(one.main), Reads::due(&one.table, no_map), Reads::due(&one.right, no_map)]
    };
    let reads: BTreeSet<Reads> = every.flat_map(sides).chain([everything(None)]).collect();
    let text = subtitle_section(&rec, &place.label, place.text.as_deref(), plan.settings.sub_clear_max_bytes);
    let mut measured: BTreeMap<Reads, DecideInputs> = BTreeMap::new();
    for reads in reads {
        let audio = reads.levels.as_ref().map_or(Vec::new(), |(main, cands)| {
            let only = Only { main: *main, cands: cands.clone(), md5: reads.checksums };
            levels.section(Some(&only))
        });
        let inputs = DecideInputs {
            audio,
            subtitles: if reads.subtitles { text.clone() } else { no_text_entry() },
            file: due_facts(inputs.file.clone(), Some(&reads.table())),
            now: None,
            menu: inputs.menu.clone().filter(|_| reads.menu),
            ..inputs.clone()
        };
        measured.insert(reads, inputs);
    }
    let mut found_with: BTreeMap<&Reads, Gathered<'_>> = BTreeMap::new();
    for (reads, inputs) in &measured {
        found_with.insert(reads, gathered(inputs, &plan, &undecided(inputs)).map_err(|_| NOT_MEASURED)?);
    }

    let whole = &found_with[&everything(None)];
    let has_text = matches!(text, SubtitleEntry::Results(_));
    let has = [!whole.md5.is_empty(), !whole.events.is_empty(), has_text, inputs.menu.is_some()];
    let due = [todays.table.subtitles.due, todays.table.levels.due, todays.table.checksums.due];
    let mut found = Found {
        titles: 1,
        with: has.map(u64::from),
        due: BTreeMap::from([(kind, vec![(file_of(&inputs.ident), due)])]),
        ..Found::default()
    };
    if !whole.report.tracks_ok {
        found.other_tracks.insert(at);
        let held = failure_reviews(&whole.report, !whole.report.ok);
        assert!(held.contains(&ReviewReason::VerifyFailed), "title {at} is not held for its file (KP4-R8)");
    }
    found.outdated = levels.outdated.iter().map(|why| (*why, BTreeSet::from([at]))).collect();
    match levels.source {
        Ok(source) => {
            let titles = BTreeSet::from([at]);
            found.levels.insert(source, Heard { titles, ..Heard::default() });
        }
        Err(why) => {
            found.no_levels.insert(why, BTreeSet::from([at]));
        }
    }

    for one in &sound {
        let Asked { answers, facts, right, main, .. } = one;
        let sides = sides(one);
        let is_unrecorded = |entry: &AudioEntry| {
            matches!(entry, AudioEntry::Skipped { skipped, .. } if skipped == NOT_RECORDED)
        };
        let is_unrecorded = sides.iter().any(|reads| measured[reads].audio.iter().any(is_unrecorded));
        let against = main.and_then(|main| recorded.get(&main));
        let apart = if right.levels.due && against.is_none() && !recorded.is_empty() {
            Some(OTHER_MAIN)
        } else if is_unrecorded {
            Some(NOT_IN_DOCUMENT)
        } else {
            not_whole(&[Pass::Levels, Pass::Checksums], &measured[&sides[2]], right)
        };
        if let Some(why) = apart {
            *found.apart.entry(why).or_default() += 1;
            continue;
        }
        let [all, few] = [&found_with[&sides[0]], &found_with[&sides[1]]];
        let (all_facts, few_facts) = (all.audio(), few.audio());
        if let Some(heard) = levels.source.ok().and_then(|source| found.levels.get_mut(&source)) {
            let hearing = match (all_facts.verdicts.len(), few_facts.verdicts.len()) {
                (0, _) => Hearing::Without,
                (_, 0) => Hearing::Skipped,
                (all, few) if few < all => Hearing::Fewer,
                _ => Hearing::Same,
            };
            *heard.pairs.entry(hearing).or_default() += 1;
            heard.speak.extend((hearing != Hearing::Without).then_some(at));
        }
        if all_facts == few_facts {
            found.sound.equal += 1;
            for pass in [Pass::Levels, Pass::Checksums].into_iter().filter(|pass| one.is_taken_away(*pass)) {
                found.take_away(pass, at, false, false);
            }
            continue;
        }
        let is_against = |(stream, verdict): (&u32, &Verdict)| {
            *verdict != Verdict::Keep && few_facts.verdicts.get(stream) != Some(verdict)
        };
        let lacks = [
            (VERDICT, all_facts.verdicts.iter().any(is_against)),
            (EQUAL_CHECKSUMS, few_facts.md5.is_empty() && !alike(&all_facts.md5).is_empty()),
            (MENU_WORD, all_facts.menu != few_facts.menu),
        ];
        if lacks.iter().all(|(_, lacks)| !lacks) {
            count_pair(found.lacks.entry(NOTHING_SAID).or_default(), at);
        }
        for (what, _) in lacks.into_iter().filter(|(_, lacks)| *lacks) {
            count_pair(found.lacks.entry(what).or_default(), at);
        }
        let but = Exception::of_sound(facts, answers, &all_facts, &few_facts);
        found.sound.add(&but);
        let decided = |facts: &AudioFacts<'_>| decide_audio(&all.title, &all.wanted, facts, answers);
        let decision = decided(&all_facts);
        let difference = sound_differs(&decision, &decided(&few_facts), &but);
        for (pass, speaks) in [
            (Pass::Levels, asks_by_the_levels(&decision)),
            (Pass::Checksums, copies_by_the_checksums(&decision)),
        ] {
            if one.is_taken_away(pass) {
                found.take_away(pass, at, speaks, difference.is_some());
            }
        }
        if let Some(Difference { part, how }) = difference {
            let text = || format!("title {at}: {how}\n{}\n  {}", sound_text(one, [all, few]), known_of(whole, &but));
            found.sound.differs(part.to_string(), at, text);
        }
    }

    let halved = halved_tracks(whole);
    let (mut renamed, mut kept): (BTreeSet<u32>, BTreeSet<u32>) = Default::default();
    for one in &subtitles {
        let Asked { answers, facts, right, table, .. } = one;
        let [_, few, whole_due] = sides(one);
        let decided = |facts| decide_subtitles(&whole.title, &whole.wanted, facts, answers, &plan.settings);
        let all_facts = whole.subtitles();
        let all = decided(&all_facts);
        // Of every answer, also where the pair has nothing to compare.
        kept.extend(all.kept.iter().map(|track| track.stream));
        if let Some(why) = not_whole(&[Pass::Subtitles], &measured[&whole_due], right) {
            *found.apart.entry(why).or_default() += 1;
            continue;
        }
        let few_facts = found_with[&few].subtitles();
        if all_facts == few_facts {
            found.subtitles.equal += 1;
            if one.is_taken_away(Pass::Subtitles) {
                found.take_away(Pass::Subtitles, at, false, false);
            }
            continue;
        }
        for (what, _) in [
            (TIMES, all_facts.events != few_facts.events),
            (TEXT, all_facts.text.is_some_and(|text| !text.is_empty()) && all_facts.text != few_facts.text),
        ]
        .into_iter()
        .filter(|(_, lacks)| *lacks)
        {
            count_pair(found.lacks.entry(what).or_default(), at);
        }
        let few = decided(&few_facts);
        renamed.extend(halved.iter().filter(|stream| is_renamed(**stream, &all, &few)));
        let pair = SubtitlePair {
            title: &whole.title,
            work: &whole.wanted,
            answers,
            facts,
            is_due: table.subtitles.due,
            measured: &all_facts,
            all: &all,
            few: &few,
        };
        let (difference, but) = pair.compare(at, &mut found.subtitles);
        if one.is_taken_away(Pass::Subtitles) {
            found.take_away(Pass::Subtitles, at, told_by_the_subtitles(&all), difference.is_some());
        }
        if let Some(Difference { part, how }) = difference {
            let text = || format!("title {at}: {how}\n{}\n  {}", subtitle_text(one, whole), known_of(whole, &but));
            found.subtitles.differs(part.to_string(), at, text);
        }
    }
    found.elsewhere = counted_elsewhere(whole, &kept);
    found.halved = [halved.len() as u64, renamed.len() as u64];
    Ok(found)
}

/// What a sound pair that differs is about: the answers, the tracks, the table, and what each side heard. No text here
/// holds anything that tells whose title it is, a checksum included.
fn sound_text(Asked { answers, facts, table, .. }: &Asked, sides: [&Gathered<'_>; 2]) -> String {
    let [all, few] = sides.map(|found| {
        let AudioFacts { verdicts, verdict_reference, veto_holds, md5, .. } = found.audio();
        format!("{verdicts:?} against {verdict_reference:?}, veto {veto_holds}, the same sound {:?}", alike(&md5))
    });
    format!(
        "  answers: languages {:?}, tracks {:?}, commentaries {:?}, for blind viewers {:?}, the same track twice \
         {:?}\n  main track {:?}, tracks {}\n  {}\n  with everything: {all}\n  with what is due: {few}",
        answers.sound_languages,
        answers.sound_tracks,
        answers.commentaries,
        answers.sound_for_blind,
        answers.same_track_twice,
        facts.main,
        tracks_in(facts),
        said_of(table)
    )
}

/// The same of a subtitle pair. `all` is the title with everything that was measured.
fn subtitle_text(Asked { answers, facts, table, .. }: &Asked, all: &Gathered<'_>) -> String {
    let SubtitleFacts { events, counts, text, .. } = all.subtitles();
    let lines: BTreeMap<u32, usize> = events.iter().map(|(stream, times)| (*stream, times.len())).collect();
    let roles: BTreeMap<u32, Role> = text.into_iter().flatten().map(|(stream, read)| (*stream, read.role)).collect();
    format!(
        "  answers: languages {:?}, for the deaf {:?}, foreign parts {:?}, special {:?}, further {:?}\n  English \
         chosen {}, two to tell apart {}, one without a language {}\n  {}\n  lines by count {counts:?}, by the \
         measure {lines:?}, half as many by count {:?}, by the text {roles:?}",
        answers.subtitle_languages,
        answers.subtitles_for_deaf,
        answers.foreign_parts,
        answers.special_subtitles,
        answers.further_subtitles,
        facts.english,
        facts.timed,
        facts.nameless,
        said_of(table),
        halved_tracks(all)
    )
}

/// What else can explain a difference.
fn known_of(found: &Gathered<'_>, but: &[Exception]) -> String {
    let (known, as_listed) = (found.discdb.is_some(), found.report.tracks_ok);
    format!("exceptions {but:?}, TheDiscDB knows the title: {known}, the file has the listing's tracks: {as_listed}")
}

/// The sound tracks of a title, with what the table reads of them.
fn tracks_in(facts: &TitleFacts) -> String {
    let of = |sound: &Sound| {
        let language = sound.language.as_deref().unwrap_or("no language");
        format!("{} {language} {:?}{}", sound.stream, sound.standing, if sound.judged { "" } else { " not judged" })
    };
    facts.sound.iter().map(of).collect::<Vec<_>>().join(", ")
}

/// What the table says of the three passes, with the tracks by the file's numbers.
fn said_of(table: &PassesFile) -> String {
    let said = |pass: Pass| {
        let is_due = if table.due(pass) { "due" } else { "not due" };
        format!("{pass:?} {is_due}: {}", table.why(pass))
    };
    let asked = format!("asked {:?} against {:?}", table.levels.candidates, table.levels.main);
    format!("{}; {asked}", MEASURED.map(said).join("; "))
}

/// The groups of tracks with the same checksum, for a text that must not hold one.
fn alike(md5: &BTreeMap<u32, String>) -> Vec<Vec<u32>> {
    let mut groups: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for (stream, digest) in md5 {
        groups.entry(digest).or_default().push(*stream);
    }
    groups.into_values().filter(|group| group.len() > 1).collect()
}

/// The PGS tracks of which every frame is a line, since the disc has no packets that clear one. Their count, half the
/// frames (KP4-R3), is half the measure.
fn halved_tracks(found: &Gathered<'_>) -> BTreeSet<u32> {
    let is_halved = |stream: u32| {
        let counted = found.counts.get(&stream).copied().flatten();
        let measured = found.events.get(&stream).map(Vec::len);
        counted.zip(measured).is_some_and(|(counted, lines)| lines > counted && lines.div_ceil(2) == counted)
    };
    let pgs = found.title.streams.iter().filter(|stream| stream.file_codec.family == Family::Pgs);
    pgs.map(|stream| stream.number).filter(|stream| is_halved(*stream)).collect()
}

/// `Found::elsewhere` of one title, of whose subtitle tracks any answer keeps `kept`.
fn counted_elsewhere(found: &Gathered<'_>, kept: &BTreeSet<u32>) -> [u64; 5] {
    let mut counts = [0; 5];
    for stream in found.title.streams.iter().filter(|stream| kept.contains(&stream.number)) {
        if !is_elsewhere(stream.language.as_deref()) {
            continue;
        }
        let counted = found.counts.get(&stream.number).copied().flatten();
        let measured = found.events.get(&stream.number).map(Vec::len);
        let is_short = |lines: usize| lines < FORCED_MAX_EVENTS;
        let short = counted.zip(measured).map(|(counted, measured)| (is_short(counted), is_short(measured)));
        let holds =
            [true, short.is_some(), counted.is_none(), short == Some((true, false)), short == Some((false, true))];
        counts.iter_mut().zip(holds).for_each(|(count, holds)| *count += u64::from(holds));
    }
    counts
}

/// Whether a track is "(Forced)" in one of the decisions and "(Other)" in the other one.
fn is_renamed(stream: u32, all: &SubtitleDecision, few: &SubtitleDecision) -> bool {
    let ends = |decision: &SubtitleDecision, end: &str| {
        decision.kept.iter().any(|track| track.stream == stream && track.name.ends_with(end))
    };
    [(all, few), (few, all)].iter().any(|(one, other)| ends(one, "(Forced)") && ends(other, "(Other)"))
}

/// Run on the Mac, where the clone is: `LAZYMKV_EVIDENCE=<the clone> cargo test -p lazymkv-dev --locked --offline
/// recorded_titles_decide -- --nocapture`. `LAZYMKV_OCR_TEXT` names the folder with the text that was read from the
/// subtitles; without it the text is looked for in the clone.
#[test]
fn recorded_titles_decide_the_same_without_what_is_not_due() {
    let folder = |name: &str| {
        let given = std::env::var_os(name).filter(|value| !value.is_empty())?;
        Some(std::path::absolute(given).unwrap())
    };
    let clone = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/owner");
    let root = folder("LAZYMKV_EVIDENCE").unwrap_or(clone);
    if !root.is_dir() {
        skip("no evidence clone, which LAZYMKV_EVIDENCE names");
        return;
    }
    prove_all(&recorded_titles(&root, folder("LAZYMKV_OCR_TEXT").as_deref()));
}

/// Fails where a title is decided otherwise with what is due, and says how much a wrong skip of each pass would show.
/// It also fails where one would show nowhere: then the titles prove nothing of that pass.
fn prove_all(places: &[Place]) {
    let measures = Known::default();
    let found = prove_with(places, right, &measures);
    println!("recorded titles: {}", found.line());
    assert!(found.titles > 0, "no title was compared");
    let tally = found.tally();
    assert!(tally.differences.is_empty(), "{}\n{}", found.line(), tally.failures().join("\n"));
    let shown = MEASURED.map(|pass| (pass, prove_with(places, called_off(pass), &measures)));
    for (pass, found) in &shown {
        println!("recorded titles {}", found.shown_by(*pass));
    }
    for (pass, found) in &shown {
        assert!(found.shows(*pass), "{}", found.shown_by(*pass));
    }
}

/// Three made-up recordings, as `recorded_titles` lists them. The first has a commentary, two subtitle tracks that do
/// not say the same at the same times, and their text. The second has its main track twice, and its levels are not
/// there. The levels of the third were recorded against its second track.
fn made_up() -> ([Rip; 3], Vec<Place>) {
    let commentary = english("recorded-commentary");
    measured(&commentary, &TALK[0]);
    let packet = |time: f64, size: &str| json!({"pts_time": format!("{time:.6}"), "size": size});
    let between: Vec<_> = (0..800)
        .flat_map(|k| [packet(11.6 + 3.0 * f64::from(k), "3000"), packet(12.5 + 3.0 * f64::from(k), "30")])
        .collect();
    commentary.write("subs/sub-1.packets.json", json!({ "packets": between }).to_string());
    for (n, lines) in [600, 800].into_iter().enumerate() {
        let read = |k: i32| {
            let time = 10.0 + 3.0 * f64::from(k) + 1.6 * n as f64;
            json!({"frame": k, "t": time, "pts": time, "lines": ["You know that is not what I said."]}).to_string()
        };
        let text: Vec<String> = (0..lines).map(read).collect();
        commentary.write(&format!("subs-ocr/sub-{n}.ocr.jsonl"), text.join("\n") + "\n");
    }
    let twice = Rip::new("recorded-twice", &[("eng", "DTS", 300), ("eng", "DTS", 300), ("spa", "DD", 200)], &[], false);
    let sums = [1, 1, 3].into_iter().enumerate().map(|(k, track)| format!("{k},a,MD5={}\n", digest(track)));
    twice.write("streamhash.txt", sums.collect::<String>());
    let another = english("recorded-another");
    another.levels(2, &[(1, &QUIET), (3, &TALK[1])]);

    let rips = [commentary, twice, another];
    let places = rips.iter().flat_map(|rip| recorded_titles(&rip.root().join("recs"), None)).collect();
    (rips, places)
}

#[test]
fn made_up_recordings_are_compared_as_the_recorded_ones_are() {
    let (_rips, places) = made_up();
    let found = prove(&places, right);
    assert_eq!(found.tally().failures(), [""; 0], "{}", found.line());
    assert_eq!((found.titles, found.with), (3, [3, 1, 1, 0]), "{}", found.line());
    assert_eq!((found.not_compared.len(), found.other_tracks.len()), (0, 0));
    // The third title's levels were recorded against another main track than the asked one.
    let heard = found.heard(Source::Series);
    assert_eq!((&heard.titles, &heard.speak), (&BTreeSet::from([1, 3]), &BTreeSet::from([1])), "{}", found.line());
    assert!(found.apart(OTHER_MAIN) > 0 && heard.pairs(Hearing::Without) > 0, "{}", found.line());
    // Of the second title nothing says how loud its tracks are.
    assert!(found.apart(LEVELS_NOT_WHOLE) > 0, "{}", found.line());
    assert_eq!(heard.pairs.values().sum::<u64>() + found.apart(OTHER_MAIN), 2 * 97);
    // What was measured and is not due is all that a pair can show.
    for tally in [&found.sound, &found.subtitles] {
        assert!(tally.pairs > 0 && tally.equal > 0, "{}", found.line());
    }
    for what in [VERDICT, EQUAL_CHECKSUMS, TIMES, TEXT] {
        assert!(found.lack(what) > 0, "{what}: {}", found.line());
    }
    assert_eq!((found.lack(MENU_WORD), &found.taken_away), (0, &BTreeMap::new()), "{}", found.line());
    assert_eq!(found.no_levels, BTreeMap::from([(NO_DOCUMENT, BTreeSet::from([2]))]));
    // The first and the third title have the same tracks.
    assert_eq!(found.due_of(Kind::Movie), [[3, 2, 3, 1], [2, 1, 2, 1]], "{}", found.line());
    assert_eq!((found.halved, found.elsewhere), ([0, 0], [0; 5]));
}

/// A job without series is compared as it is with them, and a table that is wrong about its levels is found.
#[test]
fn a_job_without_series_is_compared_by_its_document() {
    let ([commentary, _, another], _) = made_up();
    let rips = [commentary, another, with_copies("recorded-job-copies")];
    for rip in &rips {
        rip.write("../state.json", "{}");
        rip.write("../settings.json", "{}");
    }
    let places: Vec<Place> = rips.iter().flat_map(|rip| recorded_titles(&rip.root().join("recs"), None)).collect();
    // The third film is known to be English, so an answer can leave the French tracks out.
    let (plan, film) = named(&places[2], "en");
    rips[2].write("../state.json", json!({ "plan": plan }).to_string());
    rips[2].write("../tmdb-record.json", film.to_string());
    let compared = || [prove(&places, right), prove(&places, called_off(Pass::Levels))];
    let by_series = compared();
    rips.iter().for_each(|rip| without_series(rip, |_| ()));
    let by_document = compared();
    for document in &by_document {
        assert_eq!(document.heard(Source::Series), Heard::default(), "{}", document.line());
        assert_eq!(document.heard(Source::Document).titles, BTreeSet::from([1, 2, 3]), "{}", document.line());
    }
    let [right, wrong] = by_document;
    assert_eq!(right.tally().failures(), [""; 0], "{}", right.line());
    let heard = right.heard(Source::Document);
    // The checksums of the made-up manifests are gone with the series, so more pairs have nothing to compare.
    let told = |found: &Found| {
        let Tally { pairs, equal, exceptions, differences, .. } = found.tally();
        (pairs + equal, exceptions, differences, found.apart.clone(), found.lack(VERDICT))
    };
    assert_eq!((told(&right), &heard), (told(&by_series[0]), &by_series[0].heard(Source::Series)));
    assert_eq!(heard.speak, BTreeSet::from([1, 3]), "{}", right.line());
    for hearing in Hearing::ALL {
        assert!(heard.pairs(hearing) > 0, "{hearing:?} in {}", right.line());
    }
    assert!(right.apart(OTHER_MAIN) > 0, "{}", right.line());

    // The planted fault.
    let part = "sound: what is asked, and of which tracks";
    assert_eq!(wrong.tally().differences.get(part).map(|(_, first, _)| *first), Some(1), "{}", wrong.line());
    assert_eq!(told(&wrong), told(&by_series[1]));
    assert_eq!(wrong.taken_away, by_series[1].taken_away);
}

/// The user dropped the track that the rule measured the others of its language against. Without it another one would
/// be the first, and the document knows no measure against that: such a pair is left out and counted, not taken as
/// equal.
#[test]
fn a_measure_that_a_document_lacks_leaves_its_pair_out() {
    let rip = with_copies("recorded-dropped");
    without_series(&rip, |_| ());
    let places = recorded_titles(&rip.root().join("recs"), None);
    let (plan, film) = named(&places[0], "en");
    rip.named("en", &[(2, AudioOverride::Drop)]);
    rip.write("../review.json", std::fs::read(rip.root().join(REVIEW_FILE)).unwrap());
    rip.write("../settings.json", "{}");
    rip.write("../state.json", json!({ "plan": plan }).to_string());
    rip.write("../tmdb-record.json", film.to_string());
    let found = prove(&places, right);
    let heard = found.heard(Source::Document);
    let left_out = found.apart(NOT_IN_DOCUMENT);
    assert!(left_out > 0 && heard.pairs(Hearing::Skipped) > 0, "{}", found.line());
    assert_eq!(found.tally().failures(), [""; 0]);
}

/// The last line gives the place of a title whose document cannot be true today, or that has no results at all.
#[test]
fn a_document_that_says_too_little_or_another_thing_is_named() {
    let of = |tag: &str, change: &dyn Fn(&mut Value)| {
        let rip = english(tag);
        rip.levels(1, &[(2, &TALK[0]), (3, &QUIET)]);
        without_series(&rip, change);
        rip
    };
    let rips = [
        of("recorded-true", &|_| ()),
        of("recorded-verdict", &|document| document["audio"][0]["candidates"][0]["verdict"] = json!("keep")),
        of("recorded-veto", &|document| document["audio"][0]["veto"]["holds"] = json!(true)),
        of("recorded-rule", &|document| document["audio_rule_version"] = json!(RULE_VERSION - 1)),
        of("recorded-none", &|document| document["audio"] = json!([{"folder": "f", "skipped": "not due"}])),
        of("recorded-unread", &|document| document["audio"] = json!("no list")),
        of("recorded-torn", &|document| document["audio"][0]["candidates"][0]["measures"] = Value::Null),
        with_copies("recorded-copies"),
        of("recorded-lacking", &|document| {
            document["audio"][0]["candidates"].as_array_mut().unwrap().pop();
        }),
    ];
    without_series(&rips[7], |_| ());
    // Its document knows the copies too.
    std::fs::remove_file(rips[7].root().join("recs/made-up/all-tracks/streamhash.txt")).unwrap();
    let places: Vec<Place> = rips.iter().flat_map(|rip| recorded_titles(&rip.root().join("recs"), None)).collect();
    let found = prove(&places, right);
    let named = |of: &[(&'static str, &[usize])]| -> Places {
        of.iter().map(|(why, places)| (*why, places.iter().copied().collect())).collect()
    };
    assert_eq!((found.titles, found.with[0]), (9, 1), "{}", found.line());
    let heard = found.heard(Source::Document);
    assert_eq!(heard.titles, BTreeSet::from([1, 2, 3, 4, 8, 9]), "{}", found.line());
    // The levels of the third track are asked for, and the ninth document does not have them.
    assert!(found.apart(LEVELS_NOT_WHOLE) > 0, "{}", found.line());
    assert_eq!(found.no_levels, named(&[(NO_VERDICT, &[5]), (DOCUMENT_NOT_READ, &[6]), (DOCUMENT_NOT_WHOLE, &[7])]));
    let outdated = named(&[(OTHER_VERDICT, &[2, 3]), (OTHER_RULE, &[4]), (COPY, &[8]), (COPY_AGAINST, &[8])]);
    assert_eq!(found.outdated, outdated, "{}", found.line());
    let line = found.line();
    let documents = "6 titles with the verdicts of their decide.json (6 where they speak, not in {}; ";
    assert!(line.contains(documents), "{line}");
    assert!(line.contains("3 titles with neither: {"), "{line}");
}

/// A table that calls a pass not due where it is due is found, and the text says enough without a name.
#[test]
fn a_wrong_table_is_found_in_a_recording() {
    let (_rips, places) = made_up();
    let of_sound = "sound: what is asked, and of which tracks";
    let of_twins = "sound: which tracks are kept";
    let of_subtitles = "subtitles: what is asked, and of which tracks";
    for (pass, part, place, counted) in [
        (Pass::Levels, of_sound, 1, ", raises a question in "),
        (Pass::Checksums, of_twins, 2, ", leaves out a copy in "),
        (Pass::Subtitles, of_subtitles, 1, ", finds two groups or a doubt in "),
    ] {
        let found = prove(&places, called_off(pass));
        assert!(found.shown_by(pass).contains(counted), "{}", found.shown_by(pass));
        let tally = found.tally();
        let (_, first, _) = tally.differences.get(part).unwrap_or_else(|| panic!("{}", found.line()));
        assert_eq!(*first, place, "{part}");
        let text = tally.failures().join("\n");
        assert!(text.contains(&format!("title {place}: ")) && text.contains("answers: languages"), "{text}");
        for private in ["made-up", "Made Up", "all-tracks", &digest(1), "recorded-"] {
            assert!(!text.contains(private) && !found.line().contains(private), "{private} in {text}");
        }
        // Nothing else was taken away, and the line says how much the recordings show.
        assert_eq!(found.taken_away.keys().copied().collect::<Vec<_>>(), [pass.name()]);
        let TakenAway { pairs, speak, differ } = &found.taken_away[pass.name()];
        assert!(pairs.0 >= speak.0 && speak.0 > 0 && differ.0 == found.tally().different(), "{}", found.line());
        assert!(found.shows(pass) && !found.shown_by(pass).contains("cannot show"), "{pass:?}");
    }
}

/// The run over the recordings, over the made-up ones.
#[test]
fn the_whole_run_passes_over_made_up_recordings() {
    let (_rips, places) = made_up();
    prove_all(&places);
}

/// The second title alone has checksums and nothing else, so it says nothing of a wrong skip of the levels.
#[test]
#[should_panic(expected = "; the recordings cannot show a wrong skip of the sound levels")]
fn a_run_that_cannot_show_a_wrong_skip_fails() {
    let (_rips, places) = made_up();
    prove_all(&places[1..2]);
}

/// Recordings that hold nothing of a pass cannot show that a table is wrong about it, and the line says so. The same
/// holds where a pass found something and nothing differs without it.
#[test]
fn what_the_recordings_cannot_show_is_said() {
    let (_rips, places) = made_up();
    // The second title has checksums alone.
    let found = prove(&places[1..2], called_off(Pass::Subtitles));
    assert_eq!((found.titles, found.taken_away.len()), (1, 0), "{}", found.line());
    let line = found.shown_by(Pass::Subtitles);
    assert!(line.ends_with("; the recordings cannot show a wrong skip of the subtitle timing and reading"), "{line}");
    assert!(!found.shows(Pass::Subtitles));
    let seen = |speaks: bool, differs: bool| {
        let mut found = Found::default();
        found.take_away(Pass::Levels, 1, speaks, differs);
        found.shows(Pass::Levels)
    };
    assert_eq!([seen(false, false), seen(true, false), seen(false, true)], [false, false, true]);
}

/// A pair for which a due pass has no whole result is in no tally: Decide asks there, and the proof does not.
#[test]
fn a_due_pass_that_is_not_recorded_in_full_leaves_its_pair_out() {
    // Of two candidates one was measured, of two tracks one has a checksum, and no subtitles were timed.
    let sound = [("eng", "DTS", 300), ("eng", "DD", 200), ("eng", "DD", 100)];
    let half = Rip::new("recorded-half-levels", &sound, &[], false);
    half.levels(1, &[(2, &TALK[0])]);
    let twins = Rip::new("recorded-half-sums", &[("eng", "DTS", 300), ("eng", "DTS", 300)], &[], false);
    twins.levels(1, &[(2, &FILM.0)]);
    let manifest = twins.root().join("recs/made-up/all-tracks/audio-levels-20ms-1-2/manifest.txt");
    let text = std::fs::read_to_string(&manifest).unwrap();
    assert!(text.contains(&digest(2)), "{text}");
    write(&manifest, text.replace(&digest(2), "-"));
    let untimed = Rip::new("recorded-untimed", &[("eng", "DTS", 300)], &[600, 800], false);
    for (rip, why) in [(&half, LEVELS_NOT_WHOLE), (&twins, CHECKSUMS_NOT_WHOLE), (&untimed, SUBTITLES_NOT_WHOLE)] {
        let found = prove(&recorded_titles(&rip.root().join("recs"), None), right);
        assert_eq!(found.apart.keys().copied().collect::<Vec<_>>(), [why], "{}", found.line());
        assert_eq!(found.tally().failures(), [""; 0]);
        assert!(found.line().contains(&format!("; pairs left out: {} {why}; ", found.apart(why))), "{}", found.line());
    }
}

/// KP4-R8: nothing that was measured of a file can be told of the listing's tracks when the two do not match, so both
/// sides read the same, and the title is held for its file.
#[test]
fn a_file_that_does_not_match_the_listing_has_nothing_to_compare() {
    let ([rip, ..], places) = made_up();
    let path = rip.root().join("recs/made-up/all-tracks/mkvmerge.json");
    let ident = std::fs::read_to_string(&path).unwrap().replacen("AC-3", "Opus", 1);
    write(&path, ident);
    let found = prove(&places[..1], right);
    assert_eq!((found.titles, &found.other_tracks), (1, &BTreeSet::from([1])), "{}", found.line());
    assert_eq!((found.tally().pairs, found.tally().equal, found.apart.len()), (0, 2 * 97, 0), "{}", found.line());
}

/// The same recordings give the same counts and the same first pair, whichever thread takes which title.
#[test]
fn the_counts_add_up_in_any_order() {
    let (_rips, places) = made_up();
    let without_anything: Fault = |_| nothing_due("a made-up fault");
    let one = |at: usize| {
        let folder = Scratch::new("recorded-order");
        compare_title(at + 1, &places[at], &folder.0, &Known::default(), without_anything).unwrap()
    };
    let forwards = one(0).and(one(1)).and(one(2));
    assert_eq!(one(2).and(one(0)).and(one(1)), forwards);
    assert_eq!(prove(&places, without_anything), forwards);
    assert!(forwards.tally().different() > 0);
}

/// A PGS track without packets that clear one has half as many lines by its count as by the measure. So a short one in
/// another language can be "(Other)" by the measure and "(Forced)" by its count, which alone is read where no pass is
/// due (KP4-R5). With the flag it shows by itself beside German sound, which the proof finds.
#[test]
fn a_track_without_clear_packets_is_counted() {
    let rip = Rip::new("recorded-halved", &[("eng", "DTS", 300)], &[3000, 100], false);
    rip.timed(&[3000, 100]);
    let packet = |k: i32| json!({"pts_time": format!("{:.6}", 10.0 + 1.5 * f64::from(k)), "size": "3000"});
    let packets: Vec<_> = (0..200).map(packet).collect();
    rip.write("subs/sub-1.packets.json", json!({ "packets": packets }).to_string());
    let recordings = rip.root().join("recs");
    let compared = || prove(&recorded_titles(&recordings, None), right);
    let english = compared();
    assert_eq!((english.titles, english.halved, english.elsewhere), (1, [1, 1], [0; 5]), "{}", english.line());
    // The names of English tracks that were not timed are not compared (KP4-R4).
    assert_eq!(english.tally().failures(), [""; 0]);

    let rewrite = |name: &str, german: &dyn Fn(String) -> String| {
        let text = std::fs::read_to_string(recordings.join("made-up/all-tracks").join(name)).unwrap();
        rip.write(name, german(text));
    };
    rewrite("../scan.txt", &|scan| {
        let of = |stream: u32, language: &str| format!("SINFO:0,{stream},3,0,\"{language}\"");
        [2, 3].iter().fold(scan, |scan, stream| {
            assert!(scan.contains(&of(*stream, "eng")), "{scan}");
            scan.replace(&of(*stream, "eng"), &of(*stream, "deu"))
        })
    });
    rewrite("mkvmerge.json", &|ident| {
        let mut ident: serde_json::Value = serde_json::from_str(&ident).unwrap();
        for track in [2, 3] {
            ident["tracks"][track]["properties"]["language"] = json!("deu");
        }
        ident.to_string()
    });
    let german = compared();
    assert_eq!((german.titles, german.halved, german.elsewhere), (1, [1, 1], [2, 2, 0, 1, 0]), "{}", german.line());
    let parts: Vec<&str> = german.subtitles.differences.keys().map(String::as_str).collect();
    assert_eq!(parts, ["subtitles: which one shows by itself"]);
    let changes = german.subtitles.changes.iter();
    let changes: Vec<_> = changes.map(|(change, (_, places))| (*change, places.len())).collect();
    assert_eq!(changes, [(Change::ForcedByCount, 1), (Change::Default, 1)]);
    // Without the times both sides read the same, and the kept tracks are counted all the same.
    rip.remove("subs/index.json");
    let untimed = compared();
    assert_eq!((untimed.subtitles.pairs, untimed.elsewhere), (0, [2, 0, 0, 0, 0]), "{}", untimed.line());
}

/// Copies a folder of a made-up recording.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), to).unwrap();
        }
    }
}

/// The plan of a title's disc once its film is named, and TMDb's record of that film, whose own language is `language`.
fn named(place: &Place, language: &str) -> (Plan, Value) {
    let mut plan = open(place, &Scratch::new("recorded-named").0).unwrap().plan.plan;
    plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 4242 });
    let film = json!({"id": 4242, "title": "Made Up Film", "original_title": "Made Up Film",
                      "release_date": "2001-05-04", "original_language": language,
                      "external_ids": {"imdb_id": "tt0004242"}, "fetched_at": "2026-10-16"});
    (plan, film)
}

/// A tree with every shape of folder that the recordings have. Its titles by the order of their paths: 1 is a disc's
/// recording right under the root, 2 to 5 are from three jobs of a run of the engine, 6 and 7 have no scan beside them,
/// and 8 is a rip that did not end well.
fn tree() -> Scratch {
    let tree = Scratch::new("recorded-tree");
    let at = |path: &str| tree.0.join(path);
    let ([rip, ..], _) = made_up();
    let disc = rip.root().join("recs/made-up");
    copy(&disc, &at("a-disc"));

    let (mut plan, film) = named(&recorded_titles(&at("a-disc"), None)[0], "es");
    let job = |name: &str, titles: &[&str], plan: &Plan| {
        let job = at("b-run/evidence/jobs").join(name);
        for title in titles {
            copy(&disc.join("all-tracks"), &job.join(title));
        }
        write(&job.join("scan.txt"), std::fs::read(disc.join("scan.txt")).unwrap());
        write(&job.join("settings.json"), json!({"prefer_most_channels": true}).to_string());
        write(&job.join("state.json"), json!({ "plan": plan }).to_string());
        write(&job.join("tmdb-record.json"), film.to_string());
        job
    };
    // The first job's text lies where the engine writes it, and in the tree where the evidence keeps it.
    let first = job("job-1", &["01-t00", "02-t00"], &plan);
    std::fs::create_dir_all(first.join("tuning/01-t00")).unwrap();
    std::fs::rename(first.join("01-t00/subs-ocr"), first.join("tuning/01-t00/subs-ocr")).unwrap();
    std::fs::create_dir_all(at("b-run/dataset/job-1/02-t00")).unwrap();
    std::fs::rename(first.join("02-t00/subs-ocr"), at("b-run/dataset/job-1/02-t00/subs-ocr")).unwrap();
    // The second job's plan leaves its title out, and the third one's settings do not read.
    plan.titles.clear();
    job("job-2", &["01-t00"], &plan);
    write(&job("job-3", &["01-t00"], &plan).join("settings.json"), "{");

    for (folder, summary) in [("c-extracts/older/x1", "extract-summary.json"), ("d/e/f/g/x2", "rip-summary.json")] {
        for (from, to) in [("mkvmerge.json", "mkvmerge.json"), ("rip-summary.json", summary)] {
            write(&at(folder).join(to), std::fs::read(disc.join("all-tracks").join(from)).unwrap());
        }
    }
    copy(&disc, &at("h-broken"));
    write(&at("h-broken/all-tracks/rip-summary.json"), json!({"ok": false, "title": 0}).to_string());
    // These are no recordings.
    copy(&disc, &at("golden/a-disc"));
    copy(&disc, &at(".git/a-disc"));
    tree
}

/// Every folder with a `mkvmerge.json` is found at any depth, and the last line says of each whether it was compared.
#[test]
fn every_shape_of_recording_is_found_and_accounted_for() {
    let tree = tree();
    let places = recorded_titles(&tree.0, None);
    let folders: Vec<PathBuf> =
        places.iter().map(|place| place.recording.join(&place.label).strip_prefix(&tree.0).unwrap().into()).collect();
    let jobs = "b-run/evidence/jobs";
    let expected = [
        "a-disc/all-tracks".to_string(),
        format!("{jobs}/job-1/01-t00"),
        format!("{jobs}/job-1/02-t00"),
        format!("{jobs}/job-2/01-t00"),
        format!("{jobs}/job-3/01-t00"),
        "c-extracts/older/x1".to_string(),
        "d/e/f/g/x2".to_string(),
        "h-broken/all-tracks".to_string(),
    ];
    assert_eq!(folders, expected.map(PathBuf::from));

    let found = prove(&places, right);
    assert_eq!(found.tally().failures(), [""; 0], "{}", found.line());
    let left_out =
        [(JOB_NOT_READ, BTreeSet::from([5])), (NO_SCAN, BTreeSet::from([6, 7])), (NO_SUMMARY, BTreeSet::from([8]))];
    assert_eq!((found.titles, &found.not_compared), (4, &BTreeMap::from(left_out)));
    // The four compared titles are one file. The second job's plan leaves it out.
    let planned = [found.due_of(Kind::Movie), found.due_of(Kind::Episode), found.due_of(Kind::NotPlanned)];
    assert_eq!(planned.map(|[titles, files]| [titles[0], files[0]]), [[3, 1], [0, 0], [1, 1]]);
    let line = found.line();
    let found = "; 8 folders with a header.json or mkvmerge.json found = 4 compared + 4 not compared: {";
    assert!(line.contains(found), "{line}");
    let root = tree.0.display().to_string();
    for private in ["a-disc", "b-run", "job-", "t00", "x1", "Made Up", "4242", root.as_str()] {
        assert!(!line.contains(private), "{private} in {line}");
    }
}

/// A title's folder is found by either header, and one with `ffprobe`'s is compared like any other (FM-9).
#[test]
fn a_title_with_ffprobes_header_is_found_and_compared() {
    let tree = tree();
    let folder = tree.0.join("a-disc/all-tracks");
    let old = std::fs::read_to_string(folder.join("mkvmerge.json")).unwrap();
    write(&folder.join("header.json"), lazymkv_core::testsupport::header_json(&old));
    std::fs::remove_file(folder.join("mkvmerge.json")).unwrap();
    let found = prove(&recorded_titles(&tree.0, None), right);
    assert_eq!(found.tally().failures(), [""; 0], "{}", found.line());
    assert_eq!(found.titles, 4, "{}", found.line());
}

/// A job's title is read with what its job has: the film's own language, the plan, the settings and the text of its
/// subtitles. A title of a disc's recording knows none of that.
#[test]
fn a_job_s_title_is_read_as_its_job_has_it() {
    let tree = tree();
    let places = recorded_titles(&tree.0, None);
    let scratch = Scratch::new("recorded-job");
    let read = |at: usize| {
        let Opened { inputs, plan, .. } = open(&places[at - 1], &scratch.0).unwrap();
        let wanted = gathered(&inputs, &plan, &undecided(&inputs)).unwrap().wanted;
        (wanted, plan.plan.identity.tmdb.is_some(), plan.settings.answers().unwrap())
    };
    let answers = todays_answers().answers().unwrap();
    assert_eq!(read(1), (wanted_languages(None), false, answers.clone()));
    assert_eq!(read(2), (wanted_languages(Some("es")), true, answers));
    let texts: Vec<Option<PathBuf>> = places.iter().map(|place| place.text.clone()).collect();
    let text = |path: &str| Some(tree.0.join(path).join("subs-ocr"));
    assert_eq!(texts[0], text("a-disc/all-tracks"));
    assert_eq!(texts[1], text("b-run/evidence/jobs/job-1/tuning/01-t00"));
    assert_eq!(texts[2], text("b-run/dataset/job-1/02-t00"));
    assert_eq!((&texts[3], &texts[5]), (&text("b-run/evidence/jobs/job-2/01-t00"), &None));
    // A tree that is named goes before all of them.
    let given = Scratch::new("recorded-text");
    let own = given.0.join("job-1/01-t00/subs-ocr");
    std::fs::create_dir_all(&own).unwrap();
    assert_eq!(recorded_titles(&tree.0, Some(&given.0))[1].text, Some(own));
}

/// The menu map that lies in a job's folder is one of the things that a pass finds.
#[test]
fn a_job_s_menu_map_is_compared_too() {
    let rip = Rip::new("recorded-menu", &[("eng", "DTS", 300), ("eng", "DTS", 200)], &[], false);
    rip.levels(1, &[(2, &QUIET)]);
    rip.checksums();
    rip.write("../menu-map.json", rip.menu_map("Director's Commentary"));
    rip.write("../state.json", "{}");
    let agent_mode = |command: Value| rip.write("../settings.json", json!({"menu_agent_command": command}).to_string());
    let places = recorded_titles(&rip.root().join("recs"), None);
    let without_map = called_off(Pass::MenuMap);
    agent_mode(json!(["agent"]));
    let found = prove(&places, right);
    assert_eq!((found.titles, found.with[3]), (1, 1), "{}", found.line());
    assert_eq!(found.tally().failures(), [""; 0]);
    let wrong = prove(&places, without_map);
    assert!(wrong.tally().differences.contains_key("sound: which tracks are kept"), "{}", wrong.line());
    // With agent mode off no pass makes a map. One that is there is read all the same.
    agent_mode(json!([]));
    assert_eq!(prove(&places, without_map).tally().different(), 0);
}
