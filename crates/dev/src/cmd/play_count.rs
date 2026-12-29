//! `lazymkv-dev play-count --maps DIR ... --scans DIR ...`: over the menu maps below the `--maps` folders and the
//! recorded scans below the `--scans` folders it counts how often the disc's own Play button would decide which title
//! is the film (PU-17's first step; the rule is `docs/menu-agent/play-button-count.md`). A report only: it prints
//! counts and never a name, a path below the given folders, a disc ID or a playlist; it fetches nothing and never
//! refuses a stale TMDb copy, as `census` does. Exit 0; 2 for a usage error or a folder that cannot be read.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use lazymkv_core::disc::{disc, equal_titles, Disc};
use lazymkv_core::lookup::Kind;
use lazymkv_core::menu::{self, Level, MenuMap};
use lazymkv_core::plan::{KindSource, Mode, Plan};
use lazymkv_core::recording::{decode_text, text_mode, Encoding, Errors};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::robot::parse;
use lazymkv_core::settings::Settings;

use crate::cmd::hit_rate::{FAILED, HIT, MISS, NOT_MADE};
use crate::cmd::plan::{plan_doc, PlanOptions, PlanSource};
use crate::evidence::{resolve_recording, Ctx};
use crate::{usage_error, Args};

/// The synopsis after "usage: lazymkv-dev ".
pub const USAGE: &str = "play-count --maps DIR [--maps DIR ...] --scans DIR [--scans DIR ...]";

/// What the planner did with a film's titles (the rule, "What the planner did").
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Planner {
    /// The title confidence is at or above `auto_threshold` and no title reason is raised.
    Settled,
    /// Not settled, with two or more titles listed.
    Open,
    /// Not settled, with one title listed or none.
    Held,
}

/// Where Play's playlist points, the first that fits (the rule, "Where Play points").
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PointsAt {
    Planned,
    SameContent,
    FilmLength,
    Shorter,
    NotInScan,
}

/// One film's Play against its plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilmPlay {
    pub planner: Planner,
    pub points_at: PointsAt,
    /// Play's playlist is two or more of the listed titles (one file, scanned as several titles), so Play cannot tell
    /// them apart.
    pub several_listed: bool,
    /// How far Play's own check is confirmed.
    pub level: Level,
    /// Another choice of the menu starts another listed title than Play does.
    pub offers_another: bool,
    /// The plan's mode is a whole-disc copy.
    pub copied: bool,
}

impl FilmPlay {
    /// The rule's "Would decide": the planner left two or more titles open, and Play starts exactly one of them.
    pub fn would_decide(&self) -> bool {
        self.planner == Planner::Open && self.points_at == PointsAt::Planned && !self.several_listed
    }

    /// The rule's "agrees": the planner settled the film, and Play starts it or a title of the same content.
    pub fn agrees(&self) -> bool {
        self.planner == Planner::Settled && matches!(self.points_at, PointsAt::Planned | PointsAt::SameContent)
    }

    /// Play starts something that is not the film: a shorter title, or none of the scan.
    pub fn not_the_film(&self) -> bool {
        matches!(self.points_at, PointsAt::Shorter | PointsAt::NotInScan)
    }
}

/// What a disc with a map gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscPlay {
    /// No scan of the disc is recorded.
    NoScan,
    /// The scan or a recorded answer could not be read or planned.
    NotPlanned,
    /// The plan's kind is TV.
    Tv,
    /// The map's Play has no effect.
    NoPlay,
    Film(FilmPlay),
}

/// The planner's state for a film's plan.
pub fn planner(plan: &Plan, settings: &Settings) -> Planner {
    let title_reason = plan.reviews.iter().any(|reason| {
        matches!(reason, ReviewReason::TitleAmbiguous | ReviewReason::MultipleFeatures | ReviewReason::UnnamedCut)
    });
    if plan.title_confidence >= settings.auto_threshold && !title_reason {
        Planner::Settled
    } else if plan.main_titles().count() >= 2 {
        Planner::Open
    } else {
        Planner::Held
    }
}

/// The shortest title that counts as a film's in `film_in_versions`: no usual episode is this long.
const FILM_SECONDS: u32 = 75 * 60;

/// A plan that is TV by the scan's structure alone (8.2, or 8.3's play-all rule) and lists no title shorter than
/// `FILM_SECONDS`: a film in three or more versions, or one listed whole and in its halves, looks so when no lookup says
/// what the disc is (the rule, PBC-3).
fn film_in_versions(plan: &Plan) -> bool {
    plan.kind == Kind::Tv
        && matches!(plan.kind_source, KindSource::Structure | KindSource::PlayAll)
        && plan.main_titles().next().is_some()
        && plan.main_titles().all(|title| title.seconds.is_some_and(|seconds| seconds >= FILM_SECONDS))
}

/// The scan titles `playlist` names: every title whose source file is `<playlist>.mpls`, ASCII case ignored; when there
/// is none, the titles of the files the scan kept in its place (`MSG:3309`).
fn titles_of(playlist: &str, disc: &Disc, equal: &[(String, String)]) -> BTreeSet<u32> {
    let of_file = |file: &str| -> BTreeSet<u32> {
        disc.titles
            .values()
            .filter(|title| title.source_file.as_deref().is_some_and(|source| source.eq_ignore_ascii_case(file)))
            .map(|title| title.number)
            .collect()
    };
    let file = format!("{playlist}.mpls");
    let own = of_file(&file);
    if !own.is_empty() {
        return own;
    }
    equal.iter().filter(|(skipped, _)| skipped.eq_ignore_ascii_case(&file)).flat_map(|(_, kept)| of_file(kept)).collect()
}

/// `map`'s Play against the plan of its disc. `equal` is `disc::equal_titles` of the scan.
pub fn disc_play(map: &MenuMap, disc: &Disc, equal: &[(String, String)], plan: &Plan, settings: &Settings) -> DiscPlay {
    if plan.kind == Kind::Tv {
        return DiscPlay::Tv;
    }
    let Some(effect) = &map.play.effect else {
        return DiscPlay::NoPlay;
    };
    let listed: BTreeSet<u32> = plan.main_titles().map(|planned| planned.title).collect();
    let started = titles_of(&effect.playlist, disc, equal);
    let same_content = |title: u32| {
        plan.evidence
            .groups
            .iter()
            .any(|group| !group.truncated && group.titles.contains(&title) && group.titles.iter().any(|one| listed.contains(one)))
    };
    let film_length = |title: u32| {
        let seconds = disc.titles.get(&title).and_then(|title| title.seconds).unwrap_or(0);
        plan.evidence.candidates.contains(&title) && u64::from(seconds) >= u64::from(settings.feature_min_minutes) * 60
    };
    let points_at = started
        .iter()
        .map(|&title| {
            if listed.contains(&title) {
                PointsAt::Planned
            } else if same_content(title) {
                PointsAt::SameContent
            } else if film_length(title) {
                PointsAt::FilmLength
            } else {
                PointsAt::Shorter
            }
        })
        .min()
        .unwrap_or(PointsAt::NotInScan);
    let offers_another = map
        .choices
        .iter()
        .filter_map(|choice| choice.effect.as_ref())
        .flat_map(|effect| titles_of(&effect.playlist, disc, equal))
        .any(|title| listed.contains(&title) && !started.contains(&title));
    DiscPlay::Film(FilmPlay {
        planner: planner(plan, settings),
        points_at,
        several_listed: started.iter().filter(|title| listed.contains(title)).count() >= 2,
        level: map.play.check.level,
        offers_another,
        copied: plan.mode == Mode::Copy,
    })
}

/// The folders a recording or a map folder keeps other files in: the disc's own files, a rip, pictures and scripts.
/// They are not walked, and neither is a folder whose name starts with a dot.
const NOT_WALKED: [&str; 7] = ["nav", "files", "backup", "all-tracks", "STREAM", "img", "scripts"];

/// Every folder at or below `dir` that holds a file `name`, in path order, pushed to `found`. A folder below `dir` that
/// cannot be listed is counted in `closed`; Err only when `dir` itself cannot be listed.
fn folders_with(dir: &Path, name: &str, found: &mut Vec<PathBuf>, closed: &mut usize) -> std::io::Result<()> {
    let mut entries = std::fs::read_dir(dir)?.map(|entry| entry.map(|entry| entry.path())).collect::<Result<Vec<_>, _>>()?;
    entries.sort();
    if entries.iter().any(|path| path.file_name().is_some_and(|file| file == name) && path.is_file()) {
        found.push(dir.to_path_buf());
    }
    for path in entries.iter().filter(|path| path.is_dir()) {
        let folder = path.file_name().and_then(|name| name.to_str()).unwrap_or(".");
        if !folder.starts_with('.') && !NOT_WALKED.contains(&folder) {
            *closed += usize::from(folders_with(path, name, found, closed).is_err());
        }
    }
    Ok(())
}

/// The text of a file, a leading byte-order mark dropped and bad bytes replaced; None when it cannot be read.
fn text_of(path: &Path) -> Option<String> {
    decode_text(&std::fs::read(path).ok()?, Encoding::Utf8Sig, Errors::Replace).ok()
}

/// A disc ID as the counts compare it; None when it is empty.
fn id_key(id: &str) -> Option<String> {
    let id = id.trim();
    (!id.is_empty()).then(|| id.to_ascii_uppercase())
}

/// What a fingerprint used as a disc's identity starts with.
const BY_FINGERPRINT: &str = "fingerprint ";

/// Which disc a scan folder is of: `disc_id` of its meta.json, else `disc_id_sha1` of its manifest.json (a capture),
/// else the fingerprint of its meta.json, marked as one (a DVD has no disc ID); None when none is there.
fn disc_of(folder: &Path) -> Option<String> {
    let value = |file: &str, key: &str| -> Option<String> {
        let read: serde_json::Value = serde_json::from_str(&text_of(&folder.join(file))?).ok()?;
        id_key(read.get(key)?.as_str()?)
    };
    value("meta.json", "disc_id")
        .or_else(|| value("manifest.json", "disc_id_sha1"))
        .or_else(|| value("meta.json", "fingerprint").map(|print| format!("{BY_FINGERPRINT}{print}")))
}

/// Whether a scan folder holds an answer file of TheDiscDB.
fn has_discdb_file(folder: &Path) -> bool {
    ["thediscdb-hash.json", "thediscdb-discid.json"].iter().any(|file| folder.join(file).is_file())
}

/// How much a scan folder says of its disc, best first: one with recorded lookup answers, then one with a meta.json,
/// then any other.
fn rank(folder: &Path) -> u8 {
    if folder.join("lookup-status.txt").is_file() || has_discdb_file(folder) {
        0
    } else if folder.join("meta.json").is_file() {
        1
    } else {
        2
    }
}

/// A recorded disc as planned: its scan and its plan at the default settings with the recorded answers.
struct Planned {
    disc: Disc,
    equal: Vec<(String, String)>,
    plan: Plan,
    settings: Settings,
    /// TheDiscDB's answer in one word of `hit_rate`'s, a hit of either lookup first.
    discdb: &'static str,
}

/// A recorded disc: the plan of its best folder that can be planned.
struct Recorded {
    planned: Option<Planned>,
    /// How many better folders were refused before it, and whether one of them holds an answer file of TheDiscDB.
    refused: usize,
    refused_answer: bool,
}

/// The disc whose scan folders are `folders`, planned from the best one that can be planned (the rule, PBC-2).
fn recorded(ctx: &Ctx, mut folders: Vec<PathBuf>) -> Recorded {
    // A stable sort: of two folders of one rank, the one found first stays first.
    folders.sort_by_key(|folder| rank(folder));
    let mut disc = Recorded { planned: None, refused: 0, refused_answer: false };
    for folder in &folders {
        disc.planned = planned(ctx, folder);
        if disc.planned.is_some() {
            break;
        }
        disc.refused += 1;
        disc.refused_answer |= has_discdb_file(folder);
    }
    disc
}

/// The disc of the scan folder `folder`, planned; None when its scan or a recorded answer cannot be read or planned.
fn planned(ctx: &Ctx, folder: &Path) -> Option<Planned> {
    let rec = resolve_recording(ctx, None, &folder.to_string_lossy()).ok()?;
    let doc = plan_doc(ctx, &PlanSource::Recording(&rec), &PlanOptions::default()).ok()?;
    let scan = parse(&text_mode(&text_of(&folder.join("scan.txt"))?));
    let answers = [doc.inputs.discdb_hash.answer.as_str(), doc.inputs.discdb_discid.answer.as_str()];
    // An answer file without a recorded status is planned with, and its word is still "not made".
    let unstated = if doc.plan.kind_source == KindSource::Discdb { HIT } else { NOT_MADE };
    let discdb = [HIT, FAILED, MISS].into_iter().find(|word| answers.contains(word)).unwrap_or(unstated);
    Some(Planned { disc: disc(&scan).ok()?, equal: equal_titles(&scan), plan: doc.plan, settings: doc.settings, discdb })
}

/// The maps found, one per disc.
#[derive(Default)]
struct Maps {
    /// The first map of each disc.
    discs: BTreeMap<String, MenuMap>,
    further: usize,
    /// Further maps whose Play names another playlist than the first map's, or none.
    another_play: usize,
    without_id: usize,
    unreadable: usize,
}

impl Maps {
    fn add(&mut self, folder: &Path) {
        let Some(map) = text_of(&folder.join(menu::FILE_NAME)).and_then(|text| menu::read(&text).ok()) else {
            self.unreadable += 1;
            return;
        };
        let Some(id) = map.disc.disc_id_sha1.as_deref().and_then(id_key) else {
            self.without_id += 1;
            return;
        };
        let playlist = |map: &MenuMap| map.play.effect.as_ref().map(|effect| effect.playlist.clone());
        match self.discs.get(&id) {
            Some(first) => {
                self.further += 1;
                self.another_play += usize::from(playlist(first) != playlist(&map));
            }
            None => {
                self.discs.insert(id, map);
            }
        }
    }
}

/// The report's lines. `scans` holds every recorded disc by its identity (`disc_of`); `closed` is the folders that could
/// not be listed.
fn report(maps: &Maps, scans: &BTreeMap<String, Recorded>, without_identity: usize, closed: usize) -> Vec<String> {
    let found: Vec<DiscPlay> = maps
        .discs
        .iter()
        .map(|(id, map)| match scans.get(id).map(|disc| disc.planned.as_ref()) {
            None => DiscPlay::NoScan,
            Some(None) => DiscPlay::NotPlanned,
            Some(Some(of)) => disc_play(map, &of.disc, &of.equal, &of.plan, &of.settings),
        })
        .collect();
    let films: Vec<FilmPlay> =
        found.iter().filter_map(|one| if let DiscPlay::Film(film) = one { Some(*film) } else { None }).collect();
    let discs = |what: DiscPlay| found.iter().filter(|one| **one == what).count();
    let count = |what: &dyn Fn(&FilmPlay) -> bool| films.iter().filter(|film| what(film)).count();
    let mut lines = vec![
        format!(
            "maps: discs={} further_maps={} further_maps_with_another_play={} without_disc_id={} unreadable={}",
            maps.discs.len(),
            maps.further,
            maps.another_play,
            maps.without_id,
            maps.unreadable
        ),
        format!(
            "discs with a map: film={} tv={} no_play={} no_scan={} not_planned={}",
            films.len(),
            discs(DiscPlay::Tv),
            discs(DiscPlay::NoPlay),
            discs(DiscPlay::NoScan),
            discs(DiscPlay::NotPlanned)
        ),
        "films by planner and by where Play points:".to_string(),
        "            planned  same_content  film_length  shorter  not_in_scan".to_string(),
    ];
    for (name, state) in [("settled", Planner::Settled), ("open", Planner::Open), ("held", Planner::Held)] {
        let at = |points_at: PointsAt| count(&|film| film.planner == state && film.points_at == points_at);
        lines.push(format!(
            "  {name:<8}{:>9}{:>14}{:>13}{:>9}{:>13}",
            at(PointsAt::Planned),
            at(PointsAt::SameContent),
            at(PointsAt::FilmLength),
            at(PointsAt::Shorter),
            at(PointsAt::NotInScan)
        ));
    }
    lines.push(format!("not the film: {}", count(&FilmPlay::not_the_film)));
    lines.push(format!("agrees: {}", count(&FilmPlay::agrees)));
    lines.push(format!(
        "would decide: {} (replayed={} menu_offers_another={} copied_whole={})",
        count(&FilmPlay::would_decide),
        count(&|film| film.would_decide() && film.level == Level::Replayed),
        count(&|film| film.would_decide() && film.offers_another),
        count(&|film| film.would_decide() && film.copied)
    ));
    lines.push(format!(
        "open, but Play's playlist is several of the listed titles: {}",
        count(&|film| film.planner == Planner::Open && film.several_listed)
    ));

    let planned: Vec<(&String, &Planned)> = scans.iter().filter_map(|(id, one)| Some((id, one.planned.as_ref()?))).collect();
    let film_plans: Vec<(&String, &Planned)> = planned.iter().filter(|(_, one)| one.plan.kind == Kind::Movie).copied().collect();
    lines.push(format!(
        "recorded discs: {} film={} tv={} not_planned={} by_fingerprint_only={}",
        scans.len(),
        film_plans.len(),
        planned.len() - film_plans.len(),
        scans.len() - planned.len(),
        scans.keys().filter(|id| id.starts_with(BY_FINGERPRINT)).count()
    ));
    lines.push(format!(
        "scan folders without a disc's identity: {without_identity}; folders that could not be listed: {closed}"
    ));
    let further = || scans.values().filter(|one| one.planned.is_some() && one.refused > 0);
    lines.push(format!(
        "planned from a further folder: {} (a refused folder has a TheDiscDB answer: {})",
        further().count(),
        further().filter(|one| one.refused_answer).count()
    ));
    lines.push(format!(
        "films planned without a TheDiscDB answer: {}",
        film_plans.iter().filter(|(_, one)| one.discdb == NOT_MADE).count()
    ));
    let versions = || planned.iter().filter(|(_, one)| film_in_versions(&one.plan));
    let over_limit =
        |one: &Planned| one.plan.main_titles().count() as u64 > u64::from(one.settings.direct_candidates_max);
    lines.push(format!(
        "tv by structure alone with every title of a film's length: {} (over_direct_candidates_max={})",
        versions().count(),
        versions().filter(|(_, one)| over_limit(one)).count()
    ));
    let open: Vec<(&String, &Planned)> =
        film_plans.iter().filter(|(_, one)| planner(&one.plan, &one.settings) == Planner::Open).copied().collect();
    let answered = |word: &str| open.iter().filter(|(_, one)| one.discdb == word).count();
    lines.push(format!(
        "films left open: {} (copied_whole={} with_a_map={}); TheDiscDB answer: hit={} miss={} failed={} not_looked_up={}",
        open.len(),
        open.iter().filter(|(_, one)| one.plan.mode == Mode::Copy).count(),
        open.iter().filter(|(id, _)| maps.discs.contains_key(*id)).count(),
        answered(HIT),
        answered(MISS),
        answered(FAILED),
        answered(NOT_MADE)
    ));
    lines
}

/// `lazymkv-dev play-count`: prints `report` over the maps and scans below the given folders.
pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    const NAME: &str = "play-count";
    let mut parsed = Args::new(args, &["--maps", "--scans"]);
    let (map_roots, scan_roots) = match (parsed.flags("--maps"), parsed.flags("--scans")) {
        (Ok(maps), Ok(scans)) => (maps, scans),
        (Err(message), _) | (_, Err(message)) => return usage_error(err, NAME, USAGE, &message),
    };
    match parsed.positionals() {
        Ok(words) if words.is_empty() => {}
        Ok(words) => return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words.join(" "))),
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    }
    if map_roots.is_empty() || scan_roots.is_empty() {
        return usage_error(err, NAME, USAGE, "the following arguments are required: --maps, --scans");
    }
    let (mut map_folders, mut scan_folders, mut closed) = (Vec::new(), Vec::new(), 0);
    for (roots, name, found) in [(&map_roots, menu::FILE_NAME, &mut map_folders), (&scan_roots, "scan.txt", &mut scan_folders)] {
        for root in roots {
            if folders_with(&ctx.abs(root), name, found, &mut closed).is_err() {
                let _ = writeln!(err, "{NAME}: cannot read the folder {root}");
                return 2;
            }
        }
    }
    let mut maps = Maps::default();
    map_folders.iter().for_each(|folder| maps.add(folder));
    let mut of_disc: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let mut without_identity = 0;
    for folder in scan_folders {
        match disc_of(&folder) {
            Some(id) => of_disc.entry(id).or_default().push(folder),
            None => without_identity += 1,
        }
    }
    let scans: BTreeMap<String, Recorded> =
        of_disc.into_iter().map(|(id, folders)| (id, recorded(ctx, folders))).collect();
    for line in report(&maps, &scans, without_identity, closed) {
        let _ = writeln!(out, "{line}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::plan::{plan_doc, PlanOptions, PlanSource};
    use crate::evidence::resolve_recording;
    use crate::testutil::{call, printed, Scratch, ScratchExt};
    use lazymkv_core::plan::{extras::ExtraKind, PlannedRole};
    use lazymkv_core::recording::text_mode;
    use lazymkv_core::robot::parse;
    use lazymkv_core::testsupport::scan_text;

    /// A made-up title: (number, playlist, length, segment map). Every one has a video and an English audio stream.
    type MadeUp = (u32, &'static str, &'static str, &'static str);

    /// One film of 1:40:00 beside a 5-minute extra: the planner settles it.
    const ONE_FILM: &[MadeUp] = &[(0, "00800", "1:40:00", "1"), (1, "00900", "0:05:00", "2")];
    /// Two titles of one length with largely different segments, and an extra: the planner cannot tell them apart.
    const TWO_FILMS: &[MadeUp] =
        &[(0, "00800", "1:40:00", "1,2,3,4,5"), (1, "00801", "1:40:00", "1,2,3,4,6"), (2, "00900", "0:05:00", "9")];
    /// Six such titles: more than `direct_candidates_max`, so the disc is copied whole. They are longer than 8.2's
    /// episode-length titles, six of which would make the disc TV.
    const SIX_FILMS: &[MadeUp] = &[
        (0, "00800", "2:10:00", "1,2,3,4,5"),
        (1, "00801", "2:10:00", "1,2,3,5,4"),
        (2, "00802", "2:10:00", "1,2,4,3,5"),
        (3, "00803", "2:10:00", "1,3,2,4,5"),
        (4, "00804", "2:10:00", "2,1,3,4,5"),
        (5, "00805", "2:10:00", "5,4,3,2,1"),
    ];
    const ID_A: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const ID_B: &str = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
    const ID_C: &str = "CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC";

    fn scan_of(titles: &[MadeUp]) -> String {
        let mut out = String::new();
        for (number, playlist, length, segments) in titles {
            let file = format!("{playlist}.mpls");
            let attrs = [(8, "4"), (9, *length), (11, "30000000000"), (16, file.as_str()), (26, *segments)];
            let streams: [(u32, &[(u32, &str)]); 2] =
                [(0, &[(1, "Video"), (19, "1920x1080")]), (1, &[(1, "Audio"), (3, "eng"), (14, "6")])];
            out.push_str(&scan_text(&[], &[(*number, &attrs, &streams)]));
        }
        format!("{}{out}", scan_text(&[(1, "Blu-ray disc")], &[]))
    }

    /// The fixture map with its choices left out, of the disc `id`, whose Play starts `playlist`.
    fn map_value(id: &str, playlist: &str) -> serde_json::Value {
        let mut value: serde_json::Value = serde_json::from_str(menu::FIXTURE).unwrap();
        value["disc"]["disc_id_sha1"] = id.into();
        value["play"]["effect"]["playlist"] = playlist.into();
        value["choices"] = serde_json::json!([]);
        value
    }

    /// `value` with one more choice, labelled `label`, that starts `playlist`.
    fn with_choice(mut value: serde_json::Value, label: &str, playlist: &str) -> serde_json::Value {
        let fixture: serde_json::Value = serde_json::from_str(menu::FIXTURE).unwrap();
        let mut choice = fixture["choices"][0].clone();
        let count = value["choices"].as_array().unwrap().len();
        choice["id"] = format!("c{:03}", count + 1).into();
        choice["label"] = label.into();
        choice["kind"] = "version".into();
        let mut effect = fixture["play"]["effect"].clone();
        effect["playlist"] = playlist.into();
        choice["differs_from_play"] = (effect != value["play"]["effect"]).into();
        choice["effect"] = effect;
        value["choices"].as_array_mut().unwrap().push(choice);
        value
    }

    /// `value` with a Play that has no effect.
    fn without_play(mut value: serde_json::Value) -> serde_json::Value {
        value["play"]["effect"] = serde_json::Value::Null;
        value["play"]["check"] = serde_json::json!({"label_reread": "same", "level": "read", "replays": 0,
            "replays_equal": null, "player": false, "note": "Play gave no film"});
        value
    }

    fn read(value: &serde_json::Value) -> MenuMap {
        menu::read(&value.to_string()).unwrap_or_else(|errors| panic!("{errors:?}"))
    }

    /// `disc_play` of `value` on a recording whose scan is `scan`.
    fn placed(scan: &str, value: &serde_json::Value) -> DiscPlay {
        let tmp = Scratch::new("play-count");
        tmp.write("rec/scan.txt", scan);
        let ctx = Ctx::for_test(&tmp.0);
        let rec = resolve_recording(&ctx, None, "rec").unwrap();
        let doc = plan_doc(&ctx, &PlanSource::Recording(&rec), &PlanOptions::default()).unwrap_or_else(|r| panic!("{}", r.line));
        let parsed = parse(&text_mode(scan));
        disc_play(&read(value), &disc(&parsed).unwrap(), &equal_titles(&parsed), &doc.plan, &doc.settings)
    }

    fn film(scan: &str, value: &serde_json::Value) -> FilmPlay {
        match placed(scan, value) {
            DiscPlay::Film(found) => found,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn play_agrees_with_a_settled_plan() {
        let found = film(&scan_of(ONE_FILM), &map_value(ID_A, "00800"));
        assert_eq!((found.planner, found.points_at, found.would_decide()), (Planner::Settled, PointsAt::Planned, false));
        assert_eq!((found.level, found.copied, found.offers_another), (Level::Replayed, false, false));
    }

    #[test]
    fn play_would_decide_between_two_titles_the_planner_left_open() {
        let found = film(&scan_of(TWO_FILMS), &map_value(ID_A, "00801"));
        assert_eq!((found.planner, found.points_at, found.would_decide()), (Planner::Open, PointsAt::Planned, true));
        assert!(!found.copied && !found.offers_another);
    }

    #[test]
    fn play_that_starts_no_listed_title_decides_nothing() {
        let open = scan_of(TWO_FILMS);
        for (playlist, points_at) in [("00900", PointsAt::Shorter), ("01234", PointsAt::NotInScan)] {
            let found = film(&open, &map_value(ID_A, playlist));
            assert_eq!((found.planner, found.points_at, found.would_decide()), (Planner::Open, points_at, false));
        }
    }

    #[test]
    fn another_film_length_title_is_told_from_a_shorter_one() {
        // 50 minutes: past feature_min_minutes, and not within 10% of the longest.
        let scan = scan_of(&[(0, "00800", "1:40:00", "1"), (1, "00801", "0:50:00", "2"), (2, "00802", "0:44:00", "3")]);
        assert_eq!(film(&scan, &map_value(ID_A, "00801")).points_at, PointsAt::FilmLength);
        assert_eq!(film(&scan, &map_value(ID_A, "00802")).points_at, PointsAt::Shorter);
    }

    #[test]
    fn a_title_of_the_same_segments_is_the_same_content_unless_they_are_truncated() {
        let twin = |segments: &'static str| scan_of(&[(0, "00800", "1:40:00", segments), (1, "00801", "1:40:00", segments)]);
        let found = film(&twin("1,2,3"), &map_value(ID_A, "00801"));
        assert_eq!((found.planner, found.points_at), (Planner::Settled, PointsAt::SameContent));
        assert_eq!(film(&twin("1,2,3..."), &map_value(ID_A, "00801")).points_at, PointsAt::FilmLength);
    }

    #[test]
    fn a_playlist_the_scan_skipped_as_equal_is_the_kept_title() {
        let skipped = "MSG:3309,0,2,\"Title 00801.mpls is equal to title 00800.mpls and was skipped\",\"Title %1 is equal \
                       to title %2 and was skipped\",\"00801.mpls\",\"00800.mpls\"\n";
        let scan = format!("{skipped}{}", scan_of(ONE_FILM));
        assert_eq!(film(&scan, &map_value(ID_A, "00801")).points_at, PointsAt::Planned);
        assert_eq!(film(&scan_of(ONE_FILM), &map_value(ID_A, "00801")).points_at, PointsAt::NotInScan);
    }

    #[test]
    fn a_choice_labelled_play_is_not_the_maps_play() {
        let value = with_choice(without_play(map_value(ID_A, "00800")), "PLAY", "00801");
        assert_eq!(placed(&scan_of(TWO_FILMS), &value), DiscPlay::NoPlay);
    }

    #[test]
    fn a_menu_that_starts_another_listed_title_is_marked() {
        let scan = scan_of(TWO_FILMS);
        let two = with_choice(map_value(ID_A, "00800"), "OTHER CUT", "00801");
        assert!(film(&scan, &two).offers_another);
        // Another way to Play's own title, and an extra, offer no other film.
        let one = with_choice(with_choice(map_value(ID_A, "00800"), "THIS CUT", "00800"), "EXTRA", "00900");
        assert!(!film(&scan, &one).offers_another);
    }

    #[test]
    fn more_titles_than_the_limit_are_copied_whole() {
        let found = film(&scan_of(SIX_FILMS), &map_value(ID_A, "00803"));
        assert_eq!((found.would_decide(), found.copied), (true, true));
    }

    #[test]
    fn a_tv_disc_is_left_out() {
        let scan = scan_of(&[
            (0, "00801", "0:43:00", "1"),
            (1, "00802", "0:43:10", "2"),
            (2, "00803", "0:42:50", "3"),
            (3, "00804", "0:43:20", "4"),
        ]);
        assert_eq!(placed(&scan, &map_value(ID_A, "00801")), DiscPlay::Tv);
    }

    #[test]
    fn one_unsettled_title_is_held_and_not_open() {
        // A film whose only title is doubted: the plan of a settled film with its confidence lowered.
        let tmp = Scratch::new("play-count-held");
        tmp.write("rec/scan.txt", scan_of(ONE_FILM));
        let ctx = Ctx::for_test(&tmp.0);
        let rec = resolve_recording(&ctx, None, "rec").unwrap();
        let mut doc = plan_doc(&ctx, &PlanSource::Recording(&rec), &PlanOptions::default()).unwrap();
        assert_eq!(planner(&doc.plan, &doc.settings), Planner::Settled);
        doc.plan.title_confidence = 0.60;
        assert_eq!(planner(&doc.plan, &doc.settings), Planner::Held);
        // A title reason holds a plan whatever its confidence says.
        doc.plan.title_confidence = 0.98;
        doc.plan.reviews = vec![lazymkv_core::review::ReviewReason::UnnamedCut];
        assert_eq!(planner(&doc.plan, &doc.settings), Planner::Held);
        // A reason that is not about the titles does not.
        doc.plan.reviews = vec![lazymkv_core::review::ReviewReason::IdentityUnknown];
        assert_eq!(planner(&doc.plan, &doc.settings), Planner::Settled);
    }

    #[test]
    fn an_extra_is_no_version_of_a_film() {
        let tmp = Scratch::new("play-count-versions");
        tmp.write("rec/scan.txt", scan_of(ONE_FILM));
        let ctx = Ctx::for_test(&tmp.0);
        let rec = resolve_recording(&ctx, None, "rec").unwrap();
        let mut plan = plan_doc(&ctx, &PlanSource::Recording(&rec), &PlanOptions::default()).unwrap().plan;
        (plan.kind, plan.kind_source) = (Kind::Tv, KindSource::Structure);
        assert!(film_in_versions(&plan));
        let mut extra = plan.titles[0].clone();
        (extra.title, extra.seconds) = (1, Some(300));
        extra.role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
        plan.titles.push(extra);
        assert!(film_in_versions(&plan));
        plan.titles.remove(0);
        assert!(!film_in_versions(&plan));
    }

    /// The plan of a disc whose extras are kept lists them too. Play that starts one does not start the film.
    #[test]
    fn play_that_starts_an_extra_does_not_start_the_film() {
        let tmp = Scratch::new("play-count-extra");
        let scan = scan_of(ONE_FILM);
        tmp.write("rec/scan.txt", &scan);
        let ctx = Ctx::for_test(&tmp.0);
        let rec = resolve_recording(&ctx, None, "rec").unwrap();
        let mut doc = plan_doc(&ctx, &PlanSource::Recording(&rec), &PlanOptions::default()).unwrap();
        let mut extra = doc.plan.titles[0].clone();
        (extra.title, extra.seconds) = (1, Some(300));
        extra.role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
        doc.plan.titles.push(extra);
        let typed = disc(&parse(&text_mode(&scan))).unwrap();
        for (playlist, points_at) in [("00800", PointsAt::Planned), ("00900", PointsAt::Shorter)] {
            let map = read(&map_value(ID_A, playlist));
            let DiscPlay::Film(found) = disc_play(&map, &typed, &[], &doc.plan, &doc.settings) else {
                panic!("{playlist}: no film");
            };
            assert_eq!(found.points_at, points_at, "{playlist}");
        }
    }

    fn meta(id: &str) -> String {
        format!(r#"{{"disc_id": "{id}", "fingerprint": "F{id}", "format": "bluray"}}"#)
    }

    /// The disc's answer from TheDiscDB: the second of `TWO_FILMS` is the main movie.
    const SECOND_IS_THE_FILM: &str = r#"{"media": {"title": "Made Up Film", "full_title": "Made Up Film", "year": 2007,
        "type": "Movie", "external_ids": {"tmdb": "6537"}}, "disc": {"index": 1, "name": "Blu-ray", "slug": "blu-ray"},
        "titles": [{"index": 1, "source_file": "00801.mpls", "segment_map": "1,2,3,4,6", "duration": "1:40:00",
        "size": 30000000000, "item": {"title": "Made Up Film", "type": "MainMovie"}}]}"#;

    #[test]
    fn the_report_counts_discs_and_prints_no_name() {
        let tmp = Scratch::new("play-count-run");
        // Disc A is settled, disc B open (a capture: its ID in manifest.json), disc C has no scan.
        tmp.write("checked/secret-a/menu-map.json", map_value(ID_A, "00800").to_string());
        tmp.write("checked/secret-b/menu-map.json", map_value(ID_B, "00801").to_string());
        // The agent's maps: A's names the same Play, B's another; C's is C's only one; one is no map.
        tmp.write("made/secret-a/map/menu-map.json", map_value(&ID_A.to_lowercase(), "00800").to_string());
        tmp.write("made/secret-b/map/menu-map.json", map_value(ID_B, "00900").to_string());
        tmp.write("made/secret-c/map/menu-map.json", map_value(ID_C, "00800").to_string());
        tmp.write("made/secret-d/map/menu-map.json", "not a map");
        tmp.write("scans/secret-a/scan.txt", scan_of(ONE_FILM));
        tmp.write("scans/secret-a/meta.json", meta(ID_A));
        tmp.write("scans/secret-b/scan.txt", scan_of(TWO_FILMS));
        tmp.write("scans/secret-b/manifest.json", format!(r#"{{"disc_id_sha1": "{ID_B}"}}"#));
        // A disc without a map that is copied whole, and a scan that says nothing of its disc.
        tmp.write("scans/secret-e/scan.txt", scan_of(SIX_FILMS));
        tmp.write("scans/secret-e/meta.json", meta("E"));
        tmp.write("scans/secret-f/scan.txt", scan_of(ONE_FILM));
        let (code, out, err) =
            call(run, &Ctx::for_test(&tmp.0), &["--maps", "checked", "--maps", "made", "--scans", "scans"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(
            out,
            printed(&[
                "maps: discs=3 further_maps=2 further_maps_with_another_play=1 without_disc_id=0 unreadable=1",
                "discs with a map: film=2 tv=0 no_play=0 no_scan=1 not_planned=0",
                "films by planner and by where Play points:",
                "            planned  same_content  film_length  shorter  not_in_scan",
                "  settled         1             0            0        0            0",
                "  open            1             0            0        0            0",
                "  held            0             0            0        0            0",
                "not the film: 0",
                "agrees: 1",
                "would decide: 1 (replayed=1 menu_offers_another=0 copied_whole=0)",
                "open, but Play's playlist is several of the listed titles: 0",
                "recorded discs: 3 film=3 tv=0 not_planned=0 by_fingerprint_only=0",
                "scan folders without a disc's identity: 1; folders that could not be listed: 0",
                "planned from a further folder: 0 (a refused folder has a TheDiscDB answer: 0)",
                "films planned without a TheDiscDB answer: 3",
                "tv by structure alone with every title of a film's length: 0 (over_direct_candidates_max=0)",
                "films left open: 2 (copied_whole=1 with_a_map=1); TheDiscDB answer: hit=0 miss=0 failed=0 not_looked_up=2",
            ])
        );
        assert!(!out.contains("secret") && !out.contains("008"));
    }

    #[test]
    fn a_disc_scanned_twice_counts_once_by_the_folder_with_the_lookup_answers() {
        let tmp = Scratch::new("play-count-twice");
        tmp.write("maps/b/menu-map.json", map_value(ID_B, "00801").to_string());
        tmp.write("scans/a-capture/scan.txt", scan_of(TWO_FILMS));
        tmp.write("scans/a-capture/manifest.json", format!(r#"{{"disc_id_sha1": "{ID_B}"}}"#));
        tmp.write("scans/b-job/scan.txt", scan_of(TWO_FILMS));
        tmp.write("scans/b-job/meta.json", meta(ID_B));
        tmp.write("scans/b-job/thediscdb-hash.json", SECOND_IS_THE_FILM);
        tmp.write("scans/b-job/lookup-status.txt", "dischash 200\n");
        let (code, out, err) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.contains("recorded discs: 1 film=1"), "{out}");
        assert!(out.contains("agrees: 1\nwould decide: 0 "), "{out}");
    }

    #[test]
    fn a_scan_that_cannot_be_planned_is_counted_and_not_named() {
        let tmp = Scratch::new("play-count-unplanned");
        tmp.write("maps/a/menu-map.json", map_value(ID_A, "00800").to_string());
        tmp.write("scans/secret/scan.txt", scan_of(ONE_FILM));
        tmp.write("scans/secret/meta.json", meta(ID_A));
        tmp.write("scans/secret/tmdb.json", "not json");
        let (code, out, err) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.contains("no_scan=0 not_planned=1"), "{out}");
        assert!(!out.contains("secret"));
    }

    #[test]
    fn a_disc_whose_best_folder_cannot_be_planned_is_planned_from_the_next() {
        let tmp = Scratch::new("play-count-next");
        tmp.write("maps/a/menu-map.json", map_value(ID_A, "00800").to_string());
        // The recording's tmdb.json holds the original language only, which the planner refuses.
        tmp.write("scans/a-recording/scan.txt", scan_of(ONE_FILM));
        tmp.write("scans/a-recording/meta.json", meta(ID_A));
        tmp.write("scans/a-recording/tmdb.json", r#"{"original_language": "en"}"#);
        tmp.write("scans/b-capture/scan.txt", scan_of(ONE_FILM));
        tmp.write("scans/b-capture/manifest.json", format!(r#"{{"disc_id_sha1": "{ID_A}"}}"#));
        let (code, out, err) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.contains("film=1 tv=0 no_play=0 no_scan=0 not_planned=0"), "{out}");
        assert!(out.contains("agrees: 1"), "{out}");
        assert!(out.contains("planned from a further folder: 1 (a refused folder has a TheDiscDB answer: 0)\n"), "{out}");
        // A refused folder that holds an answer the plan then lacks is told.
        tmp.write("scans/a-recording/thediscdb-hash.json", SECOND_IS_THE_FILM);
        tmp.write("scans/a-recording/lookup-status.txt", "dischash 200\ntmdb 200\n");
        let (_, out, _) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert!(out.contains("planned from a further folder: 1 (a refused folder has a TheDiscDB answer: 1)\n"), "{out}");
    }

    #[test]
    fn folders_that_hold_a_discs_own_files_are_not_walked() {
        let tmp = Scratch::new("play-count-skip");
        tmp.write("maps/a/menu-map.json", map_value(ID_A, "00800").to_string());
        tmp.write("scans/rec/scan.txt", scan_of(ONE_FILM));
        tmp.write("scans/rec/meta.json", meta(ID_A));
        for inner in ["nav", "files", "backup", "all-tracks", ".hidden"] {
            tmp.write(&format!("scans/rec/{inner}/scan.txt"), scan_of(ONE_FILM));
        }
        let (_, out, _) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert!(out.contains("recorded discs: 1 film=1 tv=0 not_planned=0 by_fingerprint_only=0\nscan folders without a disc's identity: 0;"), "{out}");
    }

    #[test]
    fn a_film_in_three_versions_that_the_scan_alone_calls_tv_is_counted_beside_the_open_films() {
        // Three versions of a 95-minute film, and three 45-minute episodes: both are TV by structure alone.
        let disc_of_three = |length: &'static str| {
            scan_of(&[(0, "00800", length, "1,2,3"), (1, "00801", length, "1,4,3"), (2, "00802", length, "1,5,3")])
        };
        let tmp = Scratch::new("play-count-versions");
        tmp.write("maps/a/menu-map.json", map_value(ID_A, "00800").to_string());
        tmp.write("scans/film/scan.txt", disc_of_three("1:35:00"));
        tmp.write("scans/film/meta.json", meta(ID_A));
        tmp.write("scans/show/scan.txt", disc_of_three("0:45:00"));
        tmp.write("scans/show/meta.json", meta(ID_B));
        let (_, out, _) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert!(out.contains("recorded discs: 2 film=0 tv=2"), "{out}");
        let line = "tv by structure alone with every title of a film's length:";
        assert!(out.contains(&format!("{line} 1 (over_direct_candidates_max=0)\n")), "{out}");
        // Six versions: as a film the disc would be copied whole.
        let six: Vec<MadeUp> = SIX_FILMS.iter().map(|&(n, playlist, _, segments)| (n, playlist, "1:35:00", segments)).collect();
        tmp.write("scans/many/scan.txt", scan_of(&six));
        tmp.write("scans/many/meta.json", meta(ID_C));
        // A film listed whole and in its two halves: TV by the play-all rule.
        tmp.write("scans/halves/scan.txt", scan_of(&[(0, "00800", "3:00:00", "1,2"), (1, "00801", "1:30:00", "1"), (2, "00802", "1:30:00", "2")]));
        tmp.write("scans/halves/meta.json", meta(&"D".repeat(40)));
        let (_, out, _) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert!(out.contains("recorded discs: 4 film=0 tv=4"), "{out}");
        assert!(out.contains(&format!("{line} 3 (over_direct_candidates_max=1)\n")), "{out}");
    }

    #[test]
    fn two_listed_titles_on_plays_playlist_are_not_told_apart() {
        let scan = scan_of(&[(0, "00800", "1:40:00", "1,2,3,4,5"), (1, "00800", "1:40:00", "1,2,3,4,6")]);
        let found = film(&scan, &map_value(ID_A, "00800"));
        assert_eq!((found.planner, found.points_at, found.would_decide()), (Planner::Open, PointsAt::Planned, false));
    }

    #[test]
    fn a_long_title_the_candidate_filter_drops_is_no_film_length_title() {
        // Its segment map repeats one clip: a menu loop (8.2).
        let scan = scan_of(&[(0, "00800", "1:40:00", "1"), (1, "00801", "1:10:00", "2,2,2")]);
        assert_eq!(film(&scan, &map_value(ID_A, "00801")).points_at, PointsAt::Shorter);
    }

    #[test]
    fn an_answer_file_without_a_recorded_status_is_an_answer() {
        let tmp = Scratch::new("play-count-no-status");
        tmp.write("maps/b/menu-map.json", map_value(ID_B, "00801").to_string());
        tmp.write("scans/a/scan.txt", scan_of(TWO_FILMS));
        tmp.write("scans/a/meta.json", meta(ID_B));
        tmp.write("scans/b/scan.txt", scan_of(TWO_FILMS));
        tmp.write("scans/b/meta.json", meta(ID_B));
        tmp.write("scans/b/thediscdb-hash.json", SECOND_IS_THE_FILM);
        let (_, out, _) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert!(out.contains("agrees: 1\n"), "{out}");
        assert!(out.contains("films planned without a TheDiscDB answer: 0\n"), "{out}");
    }

    #[test]
    fn a_disc_known_by_its_fingerprint_only_is_told() {
        let tmp = Scratch::new("play-count-fingerprint");
        tmp.write("maps/a/menu-map.json", map_value(ID_A, "00800").to_string());
        tmp.write("scans/dvd/scan.txt", scan_of(ONE_FILM));
        tmp.write("scans/dvd/meta.json", r#"{"disc_id": null, "fingerprint": "F1", "format": "dvd"}"#);
        let (_, out, _) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert!(out.contains("recorded discs: 1 film=1 tv=0 not_planned=0 by_fingerprint_only=1\n"), "{out}");
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_listed_is_counted() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = Scratch::new("play-count-closed");
        tmp.write("maps/a/menu-map.json", map_value(ID_A, "00800").to_string());
        tmp.write("scans/closed/scan.txt", scan_of(ONE_FILM));
        let closed = tmp.0.join("scans/closed");
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
        let (code, out, _) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(code, 0);
        assert!(out.contains("folders that could not be listed: 1\n"), "{out}");
    }

    /// Both of `TWO_FILMS` are the main movie to TheDiscDB, as when it knows one cut twice.
    const BOTH_ARE_THE_FILM: &str = r#"{"media": {"title": "Made Up Film", "full_title": "Made Up Film", "year": 2007,
        "type": "Movie", "external_ids": {"tmdb": "6537"}}, "disc": {"index": 1, "name": "Blu-ray", "slug": "blu-ray"},
        "titles": [{"index": 0, "source_file": "00800.mpls", "segment_map": "1,2,3,4,5", "duration": "1:40:00",
        "size": 30000000000, "item": {"title": "Made Up Film", "type": "MainMovie"}},
        {"index": 1, "source_file": "00801.mpls", "segment_map": "1,2,3,4,6", "duration": "1:40:00",
        "size": 30000000000, "item": {"title": "Made Up Film", "type": "MainMovie"}}]}"#;

    #[test]
    fn every_number_of_the_report_follows_its_own_discs() {
        let tmp = Scratch::new("play-count-each");
        let id = |digit: char| digit.to_string().repeat(40);
        let record = |digit: char, titles: &[MadeUp], map: Option<serde_json::Value>, status: &str, answer: &str| {
            tmp.write(&format!("scans/{digit}/scan.txt"), scan_of(titles));
            tmp.write(&format!("scans/{digit}/meta.json"), meta(&id(digit)));
            if let Some(map) = map {
                tmp.write(&format!("maps/{digit}/menu-map.json"), map.to_string());
            }
            if !status.is_empty() {
                tmp.write(&format!("scans/{digit}/lookup-status.txt"), format!("dischash {status}\n"));
            }
            if !answer.is_empty() {
                tmp.write(&format!("scans/{digit}/thediscdb-hash.json"), answer);
            }
        };
        // Settled, and Play starts the extra.
        record('1', ONE_FILM, Some(map_value(&id('1'), "00900")), "", "");
        // Open after a hit; Play was only read off the menu.
        let mut unproven = map_value(&id('2'), "00801");
        unproven["play"]["check"] = serde_json::json!({"label_reread": "same", "level": "read", "replays": 0,
            "replays_equal": null, "player": false, "note": "read only"});
        record('2', TWO_FILMS, Some(unproven), "200", BOTH_ARE_THE_FILM);
        // Open after a miss; the menu offers the other title too.
        record('3', TWO_FILMS, Some(with_choice(map_value(&id('3'), "00800"), "OTHER CUT", "00801")), "404", "");
        // Open after a failed lookup, and copied whole.
        record('4', SIX_FILMS, Some(map_value(&id('4'), "00803")), "000", "");
        // Open; Play's playlist is not in the scan.
        record('5', TWO_FILMS, Some(map_value(&id('5'), "01234")), "", "");
        // No map: settled by a hit.
        record('6', TWO_FILMS, None, "200", SECOND_IS_THE_FILM);
        let (code, out, err) = call(run, &Ctx::for_test(&tmp.0), &["--maps", "maps", "--scans", "scans"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(
            out,
            printed(&[
                "maps: discs=5 further_maps=0 further_maps_with_another_play=0 without_disc_id=0 unreadable=0",
                "discs with a map: film=5 tv=0 no_play=0 no_scan=0 not_planned=0",
                "films by planner and by where Play points:",
                "            planned  same_content  film_length  shorter  not_in_scan",
                "  settled         0             0            0        1            0",
                "  open            3             0            0        0            1",
                "  held            0             0            0        0            0",
                "not the film: 2",
                "agrees: 0",
                "would decide: 3 (replayed=2 menu_offers_another=1 copied_whole=1)",
                "open, but Play's playlist is several of the listed titles: 0",
                "recorded discs: 6 film=6 tv=0 not_planned=0 by_fingerprint_only=0",
                "scan folders without a disc's identity: 0; folders that could not be listed: 0",
                "planned from a further folder: 0 (a refused folder has a TheDiscDB answer: 0)",
                "films planned without a TheDiscDB answer: 2",
                "tv by structure alone with every title of a film's length: 0 (over_direct_candidates_max=0)",
                "films left open: 4 (copied_whole=1 with_a_map=4); TheDiscDB answer: hit=1 miss=1 failed=1 not_looked_up=1",
            ])
        );
    }

    #[test]
    fn a_missing_flag_or_folder_is_refused() {
        let tmp = Scratch::new("play-count-usage");
        tmp.write("maps/a/menu-map.json", map_value(ID_A, "00800").to_string());
        let ctx = Ctx::for_test(&tmp.0);
        let (code, out, err) = call(run, &ctx, &["--maps", "maps"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("--scans"), "{err}");
        let (code, _, err) = call(run, &ctx, &["--maps", "maps", "--scans", "gone"]);
        assert_eq!((code, err.as_str()), (2, "play-count: cannot read the folder gone\n"));
        let (code, _, err) = call(run, &ctx, &["--maps", "maps", "--scans", "maps", "more"]);
        assert_eq!(code, 2);
        assert!(err.contains("unrecognized arguments: more"), "{err}");
    }
}
