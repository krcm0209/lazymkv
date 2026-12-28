//! `guards films`: the films PU-1 would hold. For each film disc, the plan lazymkv makes of it today from TheDiscDB's
//! record and TMDb's saved answer, the running time of what it would file, and whether that is far too short.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use lazymkv_core::disc::disc;
use lazymkv_core::lookup::discdb::{match_titles, parse_dischash, DiscDbMedia};
use lazymkv_core::lookup::tmdb::parse_movie;
use lazymkv_core::lookup::LookupInputs;
use lazymkv_core::plan::guards::{letters_and_digits, short_film};
use lazymkv_core::plan::movie::TitleRule;
use lazymkv_core::plan::PlannedRole;
use lazymkv_core::recording::text_mode;
use lazymkv_core::robot::parse;

use super::{asks_nothing, plan_today, read_all};
use crate::cmd::episode_order::Skipped;

/// The floors counted, in percent of TMDb's running time.
pub const FLOORS: [u32; 9] = [50, 60, 65, 70, 75, 80, 85, 90, 95];
/// The floor design 16.1 proposes (PU-1).
pub const PROPOSED_FLOOR: u32 = 75;
/// Two discs are the halves of a film when neither holds this share of it alone and they hold it together. It is not
/// the floor, so the halves are known without the rule that is counted.
const WHOLE: u32 = 90;

/// What one film disc says.
#[derive(Clone, Debug, PartialEq)]
pub struct FilmDisc {
    /// The rule of 8.3 that chose the titles; None when the plan has none.
    pub rule: Option<TitleRule>,
    /// The running time of each title the plan would file.
    pub planned_seconds: Vec<Option<u32>>,
    /// TMDb's running time in minutes; None when it is not known.
    pub runtime_min: Option<u32>,
    /// The plan asks nothing, so without PU-1, which the decision applies after it, the disc is filed by itself.
    pub files_today: bool,
    /// Main movies TheDiscDB names whose name lazymkv takes for a cut's.
    pub named_cuts: usize,
    /// Those of them that are the film's own title with other punctuation.
    pub punctuation_cuts: usize,
    format: Option<String>,
    content_hash: Option<String>,
}

impl FilmDisc {
    /// The longest planned title; None when one has no running time, or when there is none.
    fn longest(&self) -> Option<u32> {
        self.planned_seconds.iter().copied().collect::<Option<Vec<u32>>>()?.into_iter().max()
    }
}

/// `seconds` is under `percent` of `minutes`; what is exactly at it is not under.
fn under(seconds: u32, minutes: u32, percent: u32) -> bool {
    u64::from(seconds) * 100 < u64::from(minutes) * 60 * u64::from(percent)
}

/// PU-1's rule (`short_film`) at any floor: every planned title runs under `floor` percent of the film. False without
/// TMDb's running time and when a title has none.
pub fn too_short(film: &FilmDisc, floor: u32) -> bool {
    short_film(&film.planned_seconds, film.runtime_min, floor).is_some()
}

/// Which discs of one release are halves of the film: the different discs of one format whose main movie TheDiscDB
/// names, none of which holds the film alone (`WHOLE`), when there are two or more and together they hold it.
pub fn halves(release: &[&FilmDisc]) -> Vec<bool> {
    let part = |film: &FilmDisc| film.rule == Some(TitleRule::Database) && too_short(film, WHOLE);
    release
        .iter()
        .map(|film| {
            let parts: BTreeMap<_, u32> = release
                .iter()
                .filter(|other| part(other) && other.format == film.format)
                .filter_map(|other| Some((other.content_hash.as_deref(), other.longest()?)))
                .collect();
            let together: u32 = parts.values().sum();
            part(film) && parts.len() >= 2 && film.runtime_min.is_some_and(|minutes| !under(together, minutes, WHOLE))
        })
        .collect()
}

/// One film disc from its scan log, its record, its film's media and TMDb's saved answer.
pub fn film_disc(
    log: &str,
    json: &str,
    media: &DiscDbMedia,
    answer: Option<&str>,
    shown: &str,
) -> Result<FilmDisc, Skipped> {
    let scanned = disc(&parse(&text_mode(log))).map_err(|_| Skipped::Unreadable)?;
    let Ok(Some(mut record)) = parse_dischash(json, shown) else {
        return Err(Skipped::Unreadable);
    };
    if match_titles(&record, &scanned).is_empty() {
        return Err(Skipped::NoMatch);
    }
    record.media = Some(media.clone());
    let tmdb = answer.and_then(|text| parse_movie(text, "tmdb.json").ok());
    let lookups = LookupInputs {
        discdb_by_fingerprint: Some(&record),
        record: tmdb.as_ref(),
        tmdb_pending: tmdb.is_none(),
        ..LookupInputs::default()
    };
    let plan = plan_today(&scanned, lookups).ok_or(Skipped::Unreadable)?;
    let rule = plan.evidence.title_rule;
    let titles = [media.title.as_deref(), media.full_title.as_deref()];
    let own = titles.map(|title| letters_and_digits(title.unwrap_or("")));
    // The names TheDiscDB gives its main movies, as far as the plan took them for cuts' names.
    let items: BTreeSet<&str> =
        record.main_movies().iter().filter_map(|title| title.item.as_ref()).map(|item| item.title.trim()).collect();
    let mut named = Vec::new();
    for title in plan.wanted_titles() {
        if let PlannedRole::Feature { edition: Some(edition), .. } = &title.role {
            if rule == Some(TitleRule::Database) && items.iter().any(|item| item.contains(edition.as_str())) {
                named.push(letters_and_digits(edition));
            }
        }
    }
    Ok(FilmDisc {
        rule,
        planned_seconds: plan.wanted_titles().map(|title| title.seconds).collect(),
        runtime_min: tmdb.as_ref().and_then(|record| record.runtime),
        files_today: asks_nothing(&plan),
        named_cuts: named.len(),
        punctuation_cuts: named.iter().filter(|name| own.contains(name)).count(),
        format: record.format.map(|format| format.to_lowercase()),
        content_hash: record.content_hash,
    })
}

/// The report over every film disc below `dir`.
pub(super) fn report(dir: &Path, list: bool, out: &mut dyn Write) -> std::io::Result<i32> {
    let (discs, left_out) = read_all(dir, |log, json, media, entry| {
        let answer = std::fs::read_to_string(entry.work.join("tmdb.json")).ok();
        film_disc(log, json, media, answer.as_deref(), "record")
    })?;
    let mut releases: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
    for (at, (entry, _)) in discs.iter().enumerate() {
        releases.entry(entry.release.clone()).or_default().push(at);
    }
    let mut half = vec![false; discs.len()];
    for places in releases.values() {
        let release: Vec<&FilmDisc> = places.iter().map(|&at| &discs[at].1).collect();
        for (&at, is_half) in places.iter().zip(halves(&release)) {
            half[at] = is_half;
        }
    }
    let count = |what: &dyn Fn(&FilmDisc) -> bool| discs.iter().filter(|(_, film)| what(film)).count();
    let listed = |film: &FilmDisc| film.rule == Some(TitleRule::Database);
    let _ = writeln!(out, "film discs read: {}", discs.len());
    let _ = writeln!(out, "of them listed (TheDiscDB names the main movie): {}", count(&listed));
    let _ = writeln!(out, "of them without TMDb's running time: {}", count(&|film| film.runtime_min.is_none()));
    let _ = writeln!(out, "filed today without a question: {}", count(&|film| film.files_today));
    let _ = writeln!(out, "known halves: {}", half.iter().filter(|half| **half).count());
    let _ = writeln!(out);
    let _ = writeln!(out, "every planned title under a share of TMDb's running time:");
    let _ = writeln!(
        out,
        "{:>5} {:>6} {:>8} {:>14} {:>14} {:>15}",
        "share", "held", "listed", "filed today", "known halves", "no known half"
    );
    for floor in FLOORS {
        let held: Vec<usize> = (0..discs.len()).filter(|&at| too_short(&discs[at].1, floor)).collect();
        let of = |what: &dyn Fn(usize) -> bool| held.iter().filter(|&&at| what(at)).count();
        let halves = of(&|at| half[at]);
        let _ = writeln!(
            out,
            "{:>5} {:>6} {:>8} {:>14} {:>14} {:>15}",
            format!("{floor}%"),
            held.len(),
            of(&|at| listed(&discs[at].1)),
            of(&|at| discs[at].1.files_today),
            halves,
            held.len() - halves
        );
    }
    let _ = writeln!(out);
    let sum = |what: &dyn Fn(&FilmDisc) -> usize| discs.iter().map(|(_, film)| what(film)).sum::<usize>();
    let _ = writeln!(out, "main movies whose TheDiscDB name is taken for a cut's: {}", sum(&|film| film.named_cuts));
    let punctuation = sum(&|film| film.punctuation_cuts);
    let _ = writeln!(out, "of them the film's own title with other punctuation: {punctuation}");
    let _ = writeln!(out, "{}", left_out.line());
    if list {
        let _ = writeln!(out);
        let _ = writeln!(out, "held at {PROPOSED_FLOOR}%:");
        for (at, (entry, film)) in discs.iter().enumerate().filter(|(_, (_, film))| too_short(film, PROPOSED_FLOOR)) {
            let _ = writeln!(
                out,
                "  {}: {} of {} min, {}, {}",
                entry.shown(dir),
                film.longest().unwrap_or(0) / 60,
                film.runtime_min.unwrap_or(0),
                if half[at] { "a known half" } else { "no known half" },
                if film.files_today { "filed today" } else { "held today" }
            );
        }
        let _ = writeln!(out, "a cut named as the film itself:");
        for (entry, _) in discs.iter().filter(|(_, film)| film.punctuation_cuts > 0) {
            let _ = writeln!(out, "  {}", entry.shown(dir));
        }
    }
    Ok(0)
}
