//! The proof over recorded titles that a skip is safe (the what-to-keep design, part 10.4). Every recorded title is
//! decided with everything that was measured of it and again with only what `title_passes` calls due, for each of the
//! 96 answers for the sound and of the 96 for the subtitles. `testsupport::skips` gives the answers and says what must
//! be equal. A job's evidence has no level series: there the measures of its decide.json stand in for them. The
//! recordings are private: no output names a title or a folder, only a title's place in the list.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use lazymkv_core::audio::levels::{frame_ms_of, parse_levels};
use lazymkv_core::audio::measures::{Constants, Measures};
use lazymkv_core::audio::pass::{manifest_text, parse_layouts, pass_streams, LEVEL_PREFIX};
use lazymkv_core::audio::report::FolderJson;
use lazymkv_core::audio::rule::{AnalyseFn, Measured, Plain, Verdict, Veto, RULE_VERSION};
use lazymkv_core::codec::Family;
use lazymkv_core::keep::{todays_answers, Answers, FirstTrack, Language, Sound, TitleFacts};
use lazymkv_core::lang::wanted_languages;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::menu::FILE_NAME as MENU_MAP;
use lazymkv_core::plan::{Plan, PlannedRole, PlannedTitle};
use lazymkv_core::recording::files::{rip_label, FfprobeStreams, MkvTrack, MkvmergeIdent, Selection};
use lazymkv_core::recording::{read_text, Encoding, Errors};
use lazymkv_core::remembered::AudioOverride;
use lazymkv_core::review_doc::REVIEW_FILE;
use lazymkv_core::subtitle::text::Role;
use lazymkv_core::testsupport::skips::{
    is_elsewhere, sound_answers, sound_differs, subtitle_answers, Change, Difference, Exception, SubtitlePair, Tally,
};
use lazymkv_core::tracks::audio::{decide_audio, AudioFacts};
use lazymkv_core::tracks::subtitle::{decide_subtitles, SubtitleDecision, SubtitleFacts, FORCED_MAX_EVENTS};
use serde_json::{json, Value};

use super::tests::{digest, english, measured, Rip, FILM, QUIET, TALK};
use super::*;
use crate::cmd::decide::{audio_section_by, menu_input, read_menu_pair, read_without_sections, rec_folder};
use crate::cmd::plan::{read_sessions, PlanDoc, PlanOptions};
use crate::evidence::{resolve_recording, skip, Ctx};
use crate::testutil::{write, Scratch};

/// Why a title is not compared.
const NO_SCAN: &str = "no scan.txt lies beside its folder";
const NO_SUMMARY: &str = "no summary says that its file is whole and which title it is";
const JOB_NOT_READ: &str = "the settings or the plan of its job do not read";
const NOT_READ: &str = "its folder, its scan or the listing of its file does not read";
const NO_PLAN_MADE: &str = "no plan can be made for its disc";
const NOT_KNOWN: &str = "what is known of its tracks does not read";
const NOT_MEASURED: &str = "a file with what was measured does not read";

/// Why a title that is compared has no results of the levels.
const NO_DOCUMENT: &str = "no decide.json lies in its folder";
const DOCUMENT_NOT_READ: &str = "its decide.json does not read";
const NO_VERDICT: &str = "its decide.json holds no verdict";
const NO_STREAMS: &str = "nothing lists the file's tracks beside its decide.json";
const DOCUMENT_NOT_WHOLE: &str = "its decide.json lacks what a verdict was made from";

/// What a decide.json says of the levels and a decision of today would not hear.
const COPY: &str = "a copy is only a duplicate there, and has its twin's verdict today, which keeps it (KP4-E16)";
const COPY_AGAINST: &str = "a copy is only a duplicate there, and has its twin's verdict today, which is against it \
                            (KP4-E16)";
const OTHER_VERDICT: &str = "another verdict or veto stands there than today's rule gives for the same measures";
const OTHER_RULE: &str = "another version of the rule made it";

/// Why a folder of a document gives no verdicts: another one of the asked tracks would be the first of its language,
/// and the document has no measure against that one.
const NOT_RECORDED: &str = "the document does not hold a measure that is asked for";

/// The places of titles, by what is said of them.
type Places = BTreeMap<&'static str, BTreeSet<usize>>;

/// One recorded title.
#[derive(Debug, PartialEq)]
struct Place {
    /// The recording's folder: the one of a disc, or of a job.
    recording: PathBuf,
    /// The title's folder in it, which has the `mkvmerge.json` of its file.
    label: String,
    /// Where the text that was read from its subtitles lies.
    text: Option<PathBuf>,
}

/// Every title in the recordings under `root`, at any depth, by the paths of their folders: each folder with a
/// `mkvmerge.json` is one. `text` is a tree with the text of subtitles, which goes before the text under `root`.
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
                is_title |= name == "mkvmerge.json";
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
        Some(PlannedRole::NotWanted) | None => Kind::NotPlanned,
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

/// Where the results of a title's levels are from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Series,
    /// The engine's evidence keeps no series, only what the rule made of them.
    Document,
}

/// What the two sides of a sound pair hear of the levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Hearing {
    Same,
    Fewer,
    Skipped,
    Partly,
    Without,
    OtherMain,
    NotRecorded,
}

impl Hearing {
    const ALL: [Hearing; 7] = [
        Hearing::Same,
        Hearing::Fewer,
        Hearing::Skipped,
        Hearing::Partly,
        Hearing::Without,
        Hearing::OtherMain,
        Hearing::NotRecorded,
    ];

    fn words(self) -> &'static str {
        match self {
            Hearing::Same => "with the same verdicts on both sides",
            Hearing::Fewer => "with fewer verdicts on the side with what is due",
            Hearing::Skipped => "with verdicts on the side with everything only",
            Hearing::Partly => "asking for a track that was never measured",
            Hearing::Without => "with no verdict on either side, since they are against another main track and not due",
            Hearing::OtherMain => "left out, since the verdicts are due and are against another main track",
            Hearing::NotRecorded => "left out for want of a measure in the document",
        }
    }

    /// Whether the sound of the pair is compared.
    fn is_compared(self) -> bool {
        !matches!(self, Hearing::OtherMain | Hearing::NotRecorded)
    }
}

/// The titles whose levels are from one source.
#[derive(Clone, Debug, Default, PartialEq)]
struct Heard {
    titles: BTreeSet<usize>,
    /// Those in which a pair is compared with verdicts.
    speak: BTreeSet<usize>,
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
    /// The places of those whose file does not have the tracks of the listing (KP4-R8). They are compared all the same.
    other_tracks: BTreeSet<usize>,
    tally: Tally,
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
        self.tally = self.tally.and(other.tally);
        self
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
        format!(
            "{} titles compared, of these {checksums} with checksums, {times} with timed subtitles, {text} with their \
             text and {maps} with a menu map; {}; levels: {} titles with series {}, {} titles with the verdicts of \
             their decide.json {}, {no_levels} titles with neither: {:?}; of the documents a decision of today would \
             not hear all: {:?}; due by today's answers: {due}; {halved} PGS tracks have half as many lines by their \
             count as by the measure, and {renamed} of them change between (Forced) and (Other); of {elsewhere} kept \
             subtitle tracks in another language than English {both} are counted and measured, {uncounted} have no \
             count, {by_count} are short by the count and not by the measure, {by_measure} by the measure and not by \
             the count; titles with other tracks than the listing: {:?}; {} folders with a mkvmerge.json found = {} \
             compared + {} not compared: {:?}",
            self.titles,
            self.tally.line(),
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

/// What tells the file of a title from others: the kind, the language and the size of each track.
fn file_of(ident: &MkvmergeIdent) -> String {
    let track = |track: &MkvTrack| {
        format!("{} {:?} {:?}\n", track.r#type, track.properties.get("language"), track.counts())
    };
    ident.tracks.iter().map(track).collect()
}

/// Changes a table before it is followed, to see that the proof finds a wrong one.
type Fault = fn(PassesFile) -> PassesFile;

/// Compares every title, spread over the machine's processors. What it gives does not depend on how many there are.
fn prove(places: &[Place], fault: Fault) -> Found {
    let folder = Scratch::new("recorded-titles");
    let (next, measures) = (AtomicUsize::new(0), Known::default());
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
            let one = compare_title(place_in_list, place, &settings, &measures, fault).unwrap_or_else(|why| Found {
                not_compared: BTreeMap::from([(why, BTreeSet::from([place_in_list]))]),
                ..Found::default()
            });
            println!("title {place_in_list} of {}: {} pairs", places.len(), one.tally.pairs);
            found = found.and(one);
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let found = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads.into_iter().fold(Found::default(), |found, thread| found.and(thread.join().unwrap()))
    });
    assert_eq!(found.found(), places.len() as u64, "a title is neither compared nor named as left out");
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
    table: PassesFile,
    /// The file's number of the main track.
    main: Option<i64>,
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
        Asked { answers: known.answers.clone(), facts, table: fault(table_of(&known, no_map)), main }
    };
    let todays = asked(plan.settings.answers().map_err(|_| NOT_KNOWN)?);
    assert!(title_passes(&inputs).is_ok_and(|table| table.map(fault) == Some(todays.table.clone())), "title {at}");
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
    let both = |one: &Asked| [everything(one.main), Reads::due(&one.table, no_map)];
    let reads: BTreeSet<Reads> = every.flat_map(both).chain([everything(None)]).collect();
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
        let Asked { answers, facts, table, main } = one;
        let sides = [everything(*main), Reads::due(table, no_map)];
        let is_unrecorded = |entry: &AudioEntry| {
            matches!(entry, AudioEntry::Skipped { skipped, .. } if skipped == NOT_RECORDED)
        };
        let is_unrecorded = sides.iter().any(|reads| measured[reads].audio.iter().any(is_unrecorded));
        let [all, few] = [&found_with[&sides[0]], &found_with[&sides[1]]];
        let (all_facts, few_facts) = (all.audio(), few.audio());
        if let Some(heard) = levels.source.ok().and_then(|source| found.levels.get_mut(&source)) {
            let against = main.and_then(|main| recorded.get(&main));
            let hearing = match (against, all_facts.verdicts.len(), few_facts.verdicts.len()) {
                (None, ..) if table.levels.due => Hearing::OtherMain,
                _ if is_unrecorded => Hearing::NotRecorded,
                (None, ..) | (_, 0, _) => Hearing::Without,
                (_, _, 0) if !table.levels.due => Hearing::Skipped,
                (Some(against), ..) if table.levels.candidates.iter().any(|asked| !against.contains(asked)) => {
                    Hearing::Partly
                }
                (_, all, few) if few < all => Hearing::Fewer,
                _ => Hearing::Same,
            };
            *heard.pairs.entry(hearing).or_default() += 1;
            if !hearing.is_compared() {
                continue;
            }
            heard.speak.extend((hearing != Hearing::Without).then_some(at));
        }
        let but = Exception::of_sound(facts, answers, &all_facts, &few_facts);
        found.tally.add(&but);
        let decided = |facts: &AudioFacts<'_>| decide_audio(&all.title, &all.wanted, facts, answers);
        if let Some(Difference { part, how }) = sound_differs(&decided(&all_facts), &decided(&few_facts), &but) {
            let text = || format!("title {at}: {how}\n{}\n  {}", sound_text(one, [all, few]), known_of(whole, &but));
            found.tally.differs(part.to_string(), at, text);
        }
    }

    let halved = halved_tracks(whole);
    let (mut renamed, mut kept): (BTreeSet<u32>, BTreeSet<u32>) = Default::default();
    for one in &subtitles {
        let Asked { answers, facts, table, .. } = one;
        let few = &found_with[&Reads::due(table, no_map)];
        let (all_facts, few_facts) = (whole.subtitles(), few.subtitles());
        let decided = |facts| decide_subtitles(&whole.title, &whole.wanted, facts, answers, &plan.settings);
        let (all, few) = (decided(&all_facts), decided(&few_facts));
        renamed.extend(halved.iter().filter(|stream| is_renamed(**stream, &all, &few)));
        kept.extend(all.kept.iter().map(|track| track.stream));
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
        if let (Some(Difference { part, how }), but) = pair.compare(at, &mut found.tally) {
            let text = || format!("title {at}: {how}\n{}\n  {}", subtitle_text(one, whole), known_of(whole, &but));
            found.tally.differs(part.to_string(), at, text);
        }
    }
    found.elsewhere = counted_elsewhere(whole, &kept);
    found.halved = [halved.len() as u64, renamed.len() as u64];
    Ok(found)
}

/// What was measured of the pairs of series: a main track, a candidate, and the main track's centre channel. Each
/// series is given by a hash of its file, so that a rip that was recorded twice is measured once.
type Known = Mutex<BTreeMap<[Option<u64>; 3], Measured>>;

/// The level folders of a title. Each set of candidates makes the content rule read them again, and a film has long
/// series. So the rule gets folders in which each series is one level that says which one it is, and `measure` gives
/// it what the whole series are measured as. The levels of a job without series are such folders too: the measures are
/// those of its decide.json.
struct Levels<'a> {
    /// The recording with the short series.
    short: Recording,
    label: String,
    /// The recorded ones, each after the hash of its file. None for one that the evidence lacks.
    series: Vec<(u64, Option<Vec<f64>>)>,
    measures: &'a Known,
    /// Where the results are from, or why there are none.
    source: Result<Source, &'static str>,
    /// What the document says that a decision of today would not hear.
    outdated: BTreeSet<&'static str>,
    /// The tracks of a document that knows two of them as the same sound, each with what stands for its checksum.
    copies: Vec<(Option<i64>, Option<String>)>,
}

/// `frame_ms_of` reads no more lines than these.
const FIRST_LINES: usize = 201;

impl Levels<'_> {
    /// Writes the short series into `scratch`.
    fn read<'a>(rec: &Recording, label: &str, scratch: &Path, measures: &'a Known) -> Result<Levels<'a>, String> {
        let short = scratch.join("levels").join(&rec.slug);
        let short_title = short.join(label);
        std::fs::create_dir_all(&short_title).unwrap();
        let mut series = Vec::new();
        for folder in level_folders(rec, label) {
            let to = short_title.join(folder.name());
            std::fs::create_dir_all(&to).unwrap();
            for file in rec.tree.list(&folder) {
                let is_series = file.name().starts_with("cand-") || file.name().starts_with("main-");
                let is_series = is_series && file.name().ends_with(".txt");
                if !is_series && !["manifest.txt", "streams.json"].contains(&file.name()) {
                    continue;
                }
                let mut text = read_text(&rec.tree, &file, Encoding::Utf8Sig, Errors::Replace)?;
                if is_series {
                    let mut hasher = DefaultHasher::new();
                    hasher.write(text.as_bytes());
                    let levels = parse_levels(&text)?;
                    // The first lines say how long a frame is.
                    let start: String = text.split_inclusive('\n').take(FIRST_LINES).collect();
                    let frame = frame_ms_of(&start).map(|ms| format!("# frame_ms={ms}\n"));
                    let level = short_level(series.len(), &levels).map(|level| format!("{level:.3}\n"));
                    text = frame.unwrap_or_default() + &level.unwrap_or_default();
                    series.push((hasher.finish(), Some(levels)));
                }
                write(&to.join(file.name()), text);
            }
        }
        let mut levels = Levels {
            short: opened(&short)?,
            label: label.to_string(),
            series,
            measures,
            source: Ok(Source::Series),
            outdated: BTreeSet::new(),
            copies: Vec::new(),
        };
        if !levels.section(None).iter().any(|entry| matches!(entry, AudioEntry::Results(_))) {
            levels.source = levels.read_document(rec, &short).map(|()| Source::Document);
            if levels.source.is_err() {
                // Half a document says nothing: its folders go, and what was noted of it.
                let folders = (0..).map(|at| short_title.join(document_folder(at)));
                for folder in folders.take_while(|folder| folder.is_dir()) {
                    std::fs::remove_dir_all(folder).unwrap();
                }
                levels.short = opened(&short)?;
                levels.outdated.clear();
                levels.copies.clear();
            }
        }
        Ok(levels)
    }

    /// Takes what the levels found from the title's decide.json: each folder of its `audio` part becomes one with short
    /// series, whose measures are the recorded ones. So today's rule makes the verdicts, of the asked tracks alone, and
    /// what the document says otherwise is noted. The file's tracks are those of the level folder's streams.json, or of
    /// the ffprobe-streams.json that it is a copy of. `short` is the folder of the short recording. Err says why the
    /// document gives nothing.
    fn read_document(&mut self, rec: &Recording, short: &Path) -> Result<(), &'static str> {
        let title = rec.dir.join(&self.label);
        let path = title.join("decide.json");
        if !rec.tree.is_file(&path) {
            return Err(NO_DOCUMENT);
        }
        let document: Value = read_json(&rec.tree, &path).map_err(|_| DOCUMENT_NOT_READ)?;
        let audio: Vec<AudioEntry> =
            serde_json::from_value(document["audio"].clone()).map_err(|_| DOCUMENT_NOT_READ)?;
        let judged = audio.into_iter().filter_map(|entry| match entry {
            AudioEntry::Results(folder) if !folder.candidates.is_empty() => Some(folder),
            _ => None,
        });
        let judged: Vec<FolderJson> = judged.collect();
        if judged.is_empty() {
            return Err(NO_VERDICT);
        }
        for (at, folder) in judged.iter().enumerate() {
            let streams = [title.join(&folder.folder).join("streams.json"), title.join("ffprobe-streams.json")];
            let streams = streams.iter().find(|path| rec.tree.is_file(path)).ok_or(NO_STREAMS)?;
            let streams = read_text(&rec.tree, streams, Encoding::Utf8Sig, Errors::Strict).map_err(|_| NO_STREAMS)?;
            self.add_folder(folder, &streams, &short.join(&self.label).join(document_folder(at)))?;
        }
        self.short = opened(short).map_err(|_| DOCUMENT_NOT_READ)?;

        // What today's rule makes of all that was measured: as `results` gives it, where a copy is a duplicate, and as
        // it is given when all of it was asked for.
        for (at, folder) in judged.iter().enumerate() {
            let name = document_folder(at);
            let now = |only: Option<&Only>| {
                self.section(only).into_iter().find_map(|entry| match entry {
                    AudioEntry::Results(now) if now.folder == name => Some(now),
                    _ => None,
                })
            };
            let cands = folder.candidates.iter().filter_map(|one| track_of(&one.stream)).collect();
            let main = folder.main.get("main").and_then(|text| track_of(text)).ok_or(DOCUMENT_NOT_WHOLE)?;
            let whole = now(None).ok_or(DOCUMENT_NOT_WHOLE)?;
            let asked = now(Some(&Only { main, cands, md5: true })).ok_or(DOCUMENT_NOT_WHOLE)?;
            let verdict_of = |of: &FolderJson, stream: &str| {
                of.candidates.iter().find(|one| one.stream == stream).map(|one| one.verdict)
            };
            let mut said = BTreeSet::new();
            let is_vetoed = |veto: &Veto| veto.holds == Some(true);
            said.extend((is_vetoed(&whole.veto) != is_vetoed(&folder.veto)).then_some(OTHER_VERDICT));
            for one in &folder.candidates {
                let [whole, asked] = [&whole, &asked].map(|now| verdict_of(now, &one.stream));
                said.extend(match (one.verdict, asked) {
                    (verdict, Some(asked)) if verdict == asked => None,
                    (Verdict::Duplicate, Some(Verdict::Keep)) if one.duplicate_of.is_some() => Some(COPY),
                    (Verdict::Duplicate, Some(_)) if one.duplicate_of.is_some() => Some(COPY_AGAINST),
                    (verdict, _) if Some(verdict) == whole => None,
                    _ => Some(OTHER_VERDICT),
                });
            }
            self.outdated.extend(said);
        }
        if document["audio_rule_version"] != json!(RULE_VERSION) {
            self.outdated.insert(OTHER_RULE);
        }
        Ok(())
    }

    /// Writes one folder of the document to `to`, whose tracks `streams` lists, and notes its measures. Two tracks that
    /// the document knows as the same sound share one series: a copy has no measure of its own.
    fn add_folder(&mut self, folder: &FolderJson, streams: &str, to: &Path) -> Result<(), &'static str> {
        let streams_read: FfprobeStreams = serde_json::from_str(streams).map_err(|_| NO_STREAMS)?;
        let tracks = pass_streams(&streams_read.streams);
        let track = |number: i64| tracks.iter().find(|track| track.index == number).cloned().ok_or(NO_STREAMS);
        let main = folder.main.get("main").and_then(|text| track_of(text)).ok_or(DOCUMENT_NOT_WHOLE)?;
        // Each candidate with the track that it is the same sound as, itself where it is no copy.
        let mut sounds = BTreeMap::from([(main, main)]);
        for one in &folder.candidates {
            let number = track_of(&one.stream).ok_or(DOCUMENT_NOT_WHOLE)?;
            let first = one.duplicate_of.as_ref().map_or(Some(number), |first| track_of(first));
            sounds.insert(number, first.ok_or(DOCUMENT_NOT_WHOLE)?);
        }
        let series_of = |number: i64| {
            let mut hasher = DefaultHasher::new();
            (to, sounds.get(&number).unwrap_or(&number)).hash(&mut hasher);
            hasher.finish()
        };

        let mut measures = self.measures.lock().unwrap();
        let mut note = |against: i64, number: i64, found: &Measures| {
            let measured = Measured { measures: found.clone(), key: None };
            measures.insert([Some(series_of(against)), Some(series_of(number)), None], measured);
        };
        for one in &folder.candidates {
            let number = track_of(&one.stream).ok_or(DOCUMENT_NOT_WHOLE)?;
            if one.duplicate_of.is_none() {
                note(main, number, one.measures.as_ref().ok_or(DOCUMENT_NOT_WHOLE)?);
            }
            if let Some(peer) = &one.peer {
                note(track_of(&peer.stream).ok_or(DOCUMENT_NOT_WHOLE)?, number, &peer.measures);
            }
        }
        for number in sounds.keys() {
            note(*number, *number, &AGAINST_ITSELF);
        }

        let same: Vec<(i64, String)> =
            sounds.iter().map(|(number, first)| (*number, format!("the-sound-of-{first}"))).collect();
        if sounds.iter().any(|(number, first)| number != first) {
            self.copies.extend(same.iter().map(|(number, sum)| (Some(*number), Some(sum.clone()))));
        }
        let mut names = vec![(main, "main-mix.txt".to_string())];
        let mut candidates = Vec::new();
        for one in &folder.candidates {
            let number = track_of(&one.stream).ok_or(DOCUMENT_NOT_WHOLE)?;
            names.push((number, format!("cand-{number}.txt")));
            candidates.push(track(number)?);
        }
        for (number, name) in names {
            let level = short_level(self.series.len(), &[0.0]).unwrap_or_default();
            write(&to.join(name), format!("# frame_ms=20\n{level:.3}\n"));
            self.series.push((series_of(number), None));
        }
        // The centre channel is not needed: no pair is measured any more.
        let layouts = parse_layouts("NAME DECOMPOSITION\nmono FC\n").unwrap();
        let manifest = manifest_text("title", 0, 0.0, &track(main)?, &candidates, &layouts, &[], &same);
        write(&to.join("manifest.txt"), manifest);
        // The rule judges the place of the main track by this list. Without a word on it in the document it had none.
        if folder.veto.holds.is_some() {
            write(&to.join("streams.json"), streams);
        }
        Ok(())
    }

    /// `audio_section` of the title.
    fn section(&self, only: Option<&Only>) -> Vec<AudioEntry> {
        audio_section_by(&self.short, &self.label, only, &mut Whole(self))
    }
}

/// The name of the folder that stands for the one at `at` in a document.
fn document_folder(at: usize) -> String {
    format!("{LEVEL_PREFIX}document-{at}")
}

/// A recording's folder as it is now: what is written into it later is not seen.
fn opened(folder: &Path) -> Result<Recording, String> {
    let shown = folder.display().to_string();
    resolve_recording(&Ctx::for_test(folder), None, &shown).map_err(|refused| refused.line)
}

/// What the rule measures of a track against the same sound. A document has none of a copy: there its twin's verdict is
/// its own.
static AGAINST_ITSELF: LazyLock<Measures> = LazyLock::new(|| {
    let consts = Constants::default();
    Plain { consts: &consts }.measure(&FILM.0, &FILM.0, Some(&FILM.1)).unwrap().measures
});

/// The level that stands for the series `at`: a silent one where all of it is silent, since the rule leaves out a
/// silent centre channel. None for an empty series.
fn short_level(at: usize, levels: &[f64]) -> Option<f64> {
    assert!(at < 1_000, "too many series");
    let silent = Constants::default().SILENT_DB;
    let loudest = levels.iter().copied().reduce(f64::max)?;
    Some(if loudest <= silent { silent - 1.0 } else { -1.0 } - at as f64 / 1_000.0)
}

/// Gives the measures of the whole series in the place of the short ones.
struct Whole<'a>(&'a Levels<'a>);

impl AnalyseFn for Whole<'_> {
    fn measure(&mut self, main: &[f64], cand: &[f64], dialogue: Option<&[f64]>) -> Result<Measured, String> {
        let Levels { series, measures, .. } = self.0;
        let whole = |short: &[f64]| {
            let level = short.first()?;
            series.get((level.abs().fract() * 1_000.0).round() as usize)
        };
        let asked = [whole(main), whole(cand), dialogue.and_then(whole)];
        let key = asked.map(|series| series.map(|(hash, _)| *hash));
        if let Some(measured) = measures.lock().unwrap().get(&key) {
            return Ok(measured.clone());
        }
        if asked.iter().flatten().any(|(_, levels)| levels.is_none()) {
            return Err(NOT_RECORDED.to_string());
        }
        let whole = |series: Option<&(u64, Option<Vec<f64>>)>| series.and_then(|(_, levels)| levels.clone());
        let [main, cand, centre] = asked.map(|series| whole(series).unwrap_or_default());
        let centre = dialogue.map(|_| centre.as_slice());
        let measured = Plain { consts: &Constants::default() }.measure(&main, &cand, centre)?;
        measures.lock().unwrap().insert(key, measured.clone());
        Ok(measured)
    }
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
    let places = recorded_titles(&root, folder("LAZYMKV_OCR_TEXT").as_deref());
    let found = prove(&places, |table| table);
    println!("recorded titles: {}", found.line());
    assert!(found.titles > 0, "no title was compared");
    assert!(found.tally.differences.is_empty(), "{}\n{}", found.line(), found.tally.failures().join("\n"));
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
    let found = prove(&places, |table| table);
    assert_eq!(found.tally.failures(), [""; 0], "{}", found.line());
    assert_eq!((found.titles, found.with), (3, [3, 1, 1, 0]), "{}", found.line());
    assert_eq!((found.not_compared.len(), found.other_tracks.len()), (0, 0));
    // The third title's levels were recorded against another main track than the asked one.
    let heard = found.heard(Source::Series);
    assert_eq!((&heard.titles, &heard.speak), (&BTreeSet::from([1, 3]), &BTreeSet::from([1])), "{}", found.line());
    assert!(heard.pairs(Hearing::OtherMain) > 0 && heard.pairs(Hearing::Without) > 0, "{}", found.line());
    assert_eq!(heard.pairs.values().sum::<u64>(), 2 * 96);
    assert_eq!(found.tally.pairs + heard.pairs(Hearing::OtherMain), 3 * (96 + 96));
    assert_eq!(found.no_levels, BTreeMap::from([(NO_DOCUMENT, BTreeSet::from([2]))]));
    // The first and the third title have the same tracks.
    assert_eq!(found.due_of(Kind::Movie), [[3, 2, 3, 1], [2, 1, 2, 1]], "{}", found.line());
    assert_eq!((found.halved, found.elsewhere), ([0, 0], [0; 5]));
}

/// `Levels` gives what the rule makes of the whole series, whichever tracks are asked for.
#[test]
fn the_levels_are_measured_once_and_as_they_are() {
    let rip = Rip::new("recorded-levels", &[("eng", "DTS", 300), ("eng", "DD", 200), ("fra", "DD", 100)], &[], false);
    let silence = vec![-95.0; FILM.0.len()];
    rip.levels(1, &[(2, &TALK[0]), (3, &TALK[1])]);
    rip.levels_against(2, [&FILM.0, &silence], &[(1, &QUIET), (3, &silence)]);
    let (rec, label) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
    let measures = Known::default();
    let levels = Levels::read(&rec, &label, rip.root(), &measures).unwrap();
    // The short series have one frame each. Some measures of silence are no number, which equals nothing.
    let whole = |mut section: Vec<AudioEntry>| {
        for entry in &mut section {
            if let AudioEntry::Results(folder) = entry {
                folder.frames = 1;
            }
        }
        format!("{section:?}")
    };
    let asked = |main, cands: &[i64], md5| Some(Only { main, cands: cands.to_vec(), md5 });
    for only in [None, asked(1, &[2, 3], true), asked(1, &[3], false), asked(2, &[1, 3], true), asked(3, &[1], true)] {
        let given = levels.section(only.as_ref());
        assert_eq!(whole(given), whole(audio_section(&rec, &label, only.as_ref())), "{only:?}");
    }
    assert_eq!(levels.section(None).len(), 2);
    // Two candidates against each of the two main tracks, whatever was asked for.
    assert_eq!(measures.lock().unwrap().len(), 4);
}

/// A rip with every shape that the rule can meet: 1 is the film, 2 the film again in French, 3 and 6 French talks over
/// it, 4 the same sound as 1, and 5 the same as 3. Its level folder lists the file's tracks.
fn with_copies(tag: &str) -> Rip {
    let sound =
        [("eng", "DTS", 900), ("fra", "DD", 800), ("fra", "DD", 700), ("eng", "DTS", 900), ("fra", "DD", 700)];
    let rip = Rip::new(tag, &[&sound[..], &[("fra", "DD", 600)]].concat(), &[], false);
    rip.levels(1, &[(2, &QUIET), (3, &TALK[0]), (4, &FILM.0), (5, &TALK[0]), (6, &TALK[1])]);
    let folder = rip.root().join("recs/made-up/all-tracks/audio-levels-20ms-1-2-3-4-5-6");
    let twin = |track: usize| [1, 2, 3, 1, 3, 6][track - 1];
    let manifest = std::fs::read_to_string(folder.join("manifest.txt")).unwrap();
    let manifest = (1..=6).fold(manifest, |text, track| text.replace(&digest(track), &digest(twin(track))));
    write(&folder.join("manifest.txt"), manifest);
    let track = |n: usize| {
        let language = if [1, 4].contains(&n) { "eng" } else { "fra" };
        json!({"index": n, "codec_type": "audio", "codec_name": "made-up", "channels": 6,
               "tags": {"language": language}})
    };
    write(&folder.join("streams.json"), json!({"streams": (1..=6).map(track).collect::<Vec<_>>()}).to_string());
    let sums = (1..=6).map(|track| format!("{},a,MD5={}\n", track - 1, digest(twin(track))));
    rip.write("streamhash.txt", sums.collect::<String>());
    rip
}

/// Makes the rip what the engine's evidence keeps of a job: its level folders have no series, and its decide.json says
/// what the rule made of them. `change` alters the document.
fn without_series(rip: &Rip, change: impl FnOnce(&mut Value)) {
    let (rec, label) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
    let mut document = json!({"audio": audio_section(&rec, &label, None), "audio_rule_version": RULE_VERSION});
    change(&mut document);
    rip.write("decide.json", document.to_string());
    for folder in level_folders(&rec, &label) {
        let folder = rip.root().join("recs/made-up/all-tracks").join(folder.name());
        for file in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if file.extension().is_some_and(|kind| kind == "txt") {
                std::fs::remove_file(file).unwrap();
            }
        }
    }
}

/// The verdicts of a decide.json are those of the series that it was made from, whichever tracks are asked for: that of
/// a copy, which has no measure of its own, and that of a commentary in another language, which hangs on the first
/// asked track of its language.
#[test]
fn the_verdicts_of_a_document_are_those_of_its_series() {
    let rip = with_copies("recorded-document");
    // A second folder measures against a track that is not the first one of its language: there the veto holds.
    rip.levels(3, &[(2, &QUIET), (6, &TALK[1])]);
    let [streams, second] = ["1-2-3-4-5-6", "3-2-6"].map(|name| format!("audio-levels-20ms-{name}/streams.json"));
    rip.write(&second, std::fs::read(rip.root().join("recs/made-up/all-tracks").join(streams)).unwrap());
    let (rec, label) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
    let asked = |cands: &[i64], md5| Some(Only { main: 1, cands: cands.to_vec(), md5 });
    let every = [2, 3, 4, 5, 6];
    let onlys = [
        None,
        asked(&every, true),
        asked(&every, false),
        asked(&[3], true),
        asked(&[5, 4], false),
        asked(&[3, 5], false),
        asked(&[2, 5], true),
        Some(Only { main: 2, cands: vec![3], md5: true }),
        Some(Only { main: 3, cands: vec![2, 6], md5: true }),
    ];
    let heard = |section: Vec<AudioEntry>| -> Vec<Result<(Option<bool>, Vec<(String, Verdict)>), String>> {
        let of = |entry| match entry {
            AudioEntry::Results(FolderJson { veto, candidates, .. }) => {
                Ok((veto.holds, candidates.into_iter().map(|one| (one.stream, one.verdict)).collect()))
            }
            AudioEntry::Skipped { skipped, .. } => Err(skipped),
        };
        section.into_iter().map(of).collect()
    };
    let by_series = onlys.each_ref().map(|only| heard(audio_section(&rec, &label, only.as_ref())));
    let verdicts = |at: usize| -> Vec<Verdict> {
        by_series[at][0].as_ref().unwrap().1.iter().map(|(_, verdict)| *verdict).collect()
    };
    use Verdict::{CommentaryCrossLanguage as Talk, Duplicate, Keep, NoteCommentary};
    assert_eq!(verdicts(0), [Keep, Talk, Duplicate, Duplicate, Talk]);
    assert_eq!(verdicts(1), [Keep, Talk, Keep, Talk, Talk]);
    let vetoed = ["2", "6"].map(|stream| (stream.to_string(), Verdict::ReferenceUnclear)).to_vec();
    assert_eq!(by_series[8][1], Ok((Some(true), vetoed)));
    // Without its checksum the second copy of a talk is measured against the first one.
    assert_eq!(verdicts(5), [Talk, NoteCommentary]);

    without_series(&rip, |_| ());
    let (rec, _) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
    let scratch = Scratch::new("recorded-document-levels");
    let measures = Known::default();
    let levels = Levels::read(&rec, &label, &scratch.0, &measures).unwrap();
    assert_eq!(levels.source, Ok(Source::Document));
    for (only, by_series) in onlys.iter().zip(by_series) {
        // The two level folders of the recording stay, and have nothing to say.
        let given: Vec<_> = heard(levels.section(only.as_ref())).into_iter().skip(2).collect();
        assert_eq!(given, by_series, "{only:?}");
    }
    // Without 2 the track 6 would be measured against 3, which the rule never did here.
    let unknown = heard(levels.section(asked(&[3, 6], true).as_ref()));
    assert_eq!(unknown[2], Err(NOT_RECORDED.to_string()));
    assert_eq!(levels.outdated, BTreeSet::from([COPY, COPY_AGAINST]));
}

/// Where one folder of a document lacks what its verdicts were made from, nothing of the document is read: the title
/// has no results of the levels, and the last line says so.
#[test]
fn a_document_that_is_not_whole_says_nothing() {
    // The talk in track 3 was measured against track 2 as well, and the second folder measured track 6.
    let lacks_a_peer: fn(&mut Value) = |document| document["audio"][0]["candidates"][1]["peer"] = Value::Null;
    let lacks_a_measure: fn(&mut Value) = |document| document["audio"][1]["candidates"][1]["measures"] = Value::Null;
    for change in [lacks_a_peer, lacks_a_measure] {
        let rip = with_copies("recorded-half");
        rip.levels(3, &[(2, &QUIET), (6, &TALK[1])]);
        without_series(&rip, change);
        let (rec, label) = rec_folder(&Ctx::for_test(rip.root()), "recs/made-up/all-tracks").unwrap();
        let scratch = Scratch::new("recorded-half-levels");
        let measures = Known::default();
        let levels = Levels::read(&rec, &label, &scratch.0, &measures).unwrap();
        assert_eq!(levels.source, Err(DOCUMENT_NOT_WHOLE));
        let said = levels.section(None);
        assert!(said.iter().all(|entry| matches!(entry, AudioEntry::Skipped { .. })), "{said:?}");
        assert_eq!((&levels.outdated, &levels.copies), (&BTreeSet::new(), &Vec::new()));
    }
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
    let without_levels: Fault = |mut table| {
        table.levels.due = false;
        table
    };
    let compared = || [prove(&places, |table| table), prove(&places, without_levels)];
    let by_series = compared();
    rips.iter().for_each(|rip| without_series(rip, |_| ()));
    let by_document = compared();
    for document in &by_document {
        assert_eq!(document.heard(Source::Series), Heard::default(), "{}", document.line());
        assert_eq!(document.heard(Source::Document).titles, BTreeSet::from([1, 2, 3]), "{}", document.line());
    }
    let [right, wrong] = by_document;
    assert_eq!(right.tally.failures(), [""; 0], "{}", right.line());
    let heard = right.heard(Source::Document);
    assert_eq!((&right.tally, &heard), (&by_series[0].tally, &by_series[0].heard(Source::Series)));
    assert_eq!(heard.speak, BTreeSet::from([1, 3]), "{}", right.line());
    for hearing in [Hearing::Same, Hearing::Fewer, Hearing::Skipped, Hearing::Without, Hearing::OtherMain] {
        assert!(heard.pairs(hearing) > 0, "{hearing:?} in {}", right.line());
    }

    // The planted fault.
    let part = "sound: what is asked, and of which tracks";
    assert_eq!(wrong.tally.differences.get(part).map(|(_, first, _)| *first), Some(1), "{}", wrong.line());
    assert_eq!(wrong.tally, by_series[1].tally);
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
    let found = prove(&places, |table| table);
    let heard = found.heard(Source::Document);
    let left_out = heard.pairs(Hearing::NotRecorded);
    assert!(left_out > 0 && heard.pairs(Hearing::Skipped) > 0, "{}", found.line());
    assert_eq!(found.tally.pairs + left_out + heard.pairs(Hearing::OtherMain), 96 + 96);
    assert_eq!(found.tally.failures(), [""; 0]);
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
    let found = prove(&places, |table| table);
    let named = |of: &[(&'static str, &[usize])]| -> Places {
        of.iter().map(|(why, places)| (*why, places.iter().copied().collect())).collect()
    };
    assert_eq!((found.titles, found.with[0]), (9, 1), "{}", found.line());
    let heard = found.heard(Source::Document);
    assert_eq!(heard.titles, BTreeSet::from([1, 2, 3, 4, 8, 9]), "{}", found.line());
    // The levels of the third track are asked for, and the ninth document does not have them.
    assert!(heard.pairs(Hearing::Partly) > 0, "{}", found.line());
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
    let without_levels: Fault = |mut table| {
        table.levels.due = false;
        table
    };
    let without_checksums: Fault = |mut table| {
        table.checksums.due = false;
        table
    };
    let without_subtitles: Fault = |mut table| {
        table.subtitles.due = false;
        table
    };
    let of_sound = "sound: what is asked, and of which tracks";
    let of_twins = "sound: which tracks are kept";
    let of_subtitles = "subtitles: what is asked, and of which tracks";
    for (fault, part, place) in
        [(without_levels, of_sound, 1), (without_checksums, of_twins, 2), (without_subtitles, of_subtitles, 1)]
    {
        let found = prove(&places, fault);
        let (_, first, _) = found.tally.differences.get(part).unwrap_or_else(|| panic!("{}", found.line()));
        assert_eq!(*first, place, "{part}");
        let text = found.tally.failures().join("\n");
        assert!(text.contains(&format!("title {place}: ")) && text.contains("answers: languages"), "{text}");
        for private in ["made-up", "Made Up", "all-tracks", &digest(1), "recorded-"] {
            assert!(!text.contains(private) && !found.line().contains(private), "{private} in {text}");
        }
    }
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
    assert!(forwards.tally.different() > 0);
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
    let compared = || prove(&recorded_titles(&recordings, None), |table| table);
    let english = compared();
    assert_eq!((english.titles, english.halved, english.elsewhere), (1, [1, 1], [0; 5]), "{}", english.line());
    // The names of English tracks that were not timed are not compared (KP4-R4).
    assert_eq!(english.tally.failures(), [""; 0]);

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
    let parts: Vec<&str> = german.tally.differences.keys().map(String::as_str).collect();
    assert_eq!(parts, ["subtitles: which one shows by itself"]);
    let changes: Vec<_> = german.tally.changes.iter().map(|(change, (_, places))| (*change, places.len())).collect();
    assert_eq!(changes, [(Change::ForcedByCount, 1), (Change::Default, 1)]);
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

    let found = prove(&places, |table| table);
    assert_eq!(found.tally.failures(), [""; 0], "{}", found.line());
    let left_out =
        [(JOB_NOT_READ, BTreeSet::from([5])), (NO_SCAN, BTreeSet::from([6, 7])), (NO_SUMMARY, BTreeSet::from([8]))];
    assert_eq!((found.titles, &found.not_compared), (4, &BTreeMap::from(left_out)));
    // The four compared titles are one file. The second job's plan leaves it out.
    let planned = [found.due_of(Kind::Movie), found.due_of(Kind::Episode), found.due_of(Kind::NotPlanned)];
    assert_eq!(planned.map(|[titles, files]| [titles[0], files[0]]), [[3, 1], [0, 0], [1, 1]]);
    let line = found.line();
    assert!(line.contains("; 8 folders with a mkvmerge.json found = 4 compared + 4 not compared: {"), "{line}");
    let root = tree.0.display().to_string();
    for private in ["a-disc", "b-run", "job-", "t00", "x1", "Made Up", "4242", root.as_str()] {
        assert!(!line.contains(private), "{private} in {line}");
    }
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
    let without_map: Fault = |mut table| {
        table.menu_map.due = false;
        table
    };
    agent_mode(json!(["agent"]));
    let found = prove(&places, |table| table);
    assert_eq!((found.titles, found.with[3]), (1, 1), "{}", found.line());
    assert_eq!(found.tally.failures(), [""; 0]);
    let wrong = prove(&places, without_map);
    assert!(wrong.tally.differences.contains_key("sound: which tracks are kept"), "{}", wrong.line());
    // With agent mode off no pass makes a map. One that is there is read all the same.
    agent_mode(json!([]));
    assert_eq!(prove(&places, without_map).tally.different(), 0);
}
