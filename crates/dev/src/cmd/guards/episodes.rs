//! `guards episodes`: the TV discs PU-2 would hold. For each disc whose episodes TheDiscDB maps, every title's name and
//! length beside TMDb's episodes of the season, and the discs each candidate rule holds. A disc whose every name is
//! the listed episode's own is right, so a rule that holds it holds it needlessly.

use std::io::Write;
use std::path::Path;

use lazymkv_core::disc::disc;
use lazymkv_core::lookup::discdb::{match_titles, parse_dischash, DiscDbMedia};
use lazymkv_core::lookup::tmdb::{parse_tv, TmdbEpisode, TmdbRecord};
use lazymkv_core::lookup::LookupInputs;
use lazymkv_core::plan::guards::{name_verdict, off_length, NameVerdict};
use lazymkv_core::plan::tv::fits;
use lazymkv_core::plan::PlannedRole;
use lazymkv_core::recording::text_mode;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::robot::parse;

use super::{asks_nothing, plan_today, read_all};
use crate::cmd::episode_order::Skipped;

/// How far off a length may be before a candidate length rule holds the disc, in percent.
pub const LENGTH_BANDS: [u32; 6] = [15, 25, 33, 50, 75, 100];
/// The band whose discs `--list` shows, to read why a right disc's length is far off and what the name rule misses.
const LISTED_BAND: u32 = 50;

/// The minutes TMDb gives each of `numbers`.
fn minutes_of(numbers: &[u32], listed: &[TmdbEpisode]) -> Vec<Option<u32>> {
    let minutes = |number: &u32| listed.iter().find(|one| one.episode_number == *number).and_then(|one| one.runtime);
    numbers.iter().map(minutes).collect()
}

/// A title's running time as a share of the sum of its episodes' minutes; None when one is not known.
pub fn length_ratio(seconds: Option<u32>, numbers: &[u32], listed: &[TmdbEpisode]) -> Option<f64> {
    let minutes: u32 = minutes_of(numbers, listed).into_iter().sum::<Option<u32>>().filter(|sum| *sum > 0)?;
    Some(f64::from(seconds?) / (f64::from(minutes) * 60.0))
}

/// One title of a mapped disc.
#[derive(Clone, Debug, PartialEq)]
pub struct EpisodeCheck {
    pub season: Option<u32>,
    pub numbers: Vec<u32>,
    pub seconds: Option<u32>,
    pub name: NameVerdict,
    /// `length_ratio` against its own episodes.
    pub ratio: Option<f64>,
    /// TMDb's entries for its numbers, which the length rule measures it against.
    pub listed: Vec<TmdbEpisode>,
    /// Its length is off its own episodes' and fits exactly one other episode of the season (Z4-5's 15%).
    pub fits_another: bool,
}

impl EpisodeCheck {
    /// PU-2's length rule (`off_length`) at `band` percent.
    pub fn held_by_length(&self, band: u32) -> bool {
        off_length(self.season.unwrap_or(0), &self.numbers, self.seconds, &self.listed, band).is_some()
    }
}

/// What one TV disc says.
#[derive(Clone, Debug, PartialEq)]
pub struct TvDisc {
    /// TheDiscDB's Episode items gave the titles.
    pub mapped: bool,
    /// TMDb's episodes of every season the disc names are in hand.
    pub answered: bool,
    /// The plan asks nothing and TMDb lists every number (no `episode_unlisted`), so without PU-2's name and length
    /// checks the disc is filed by itself.
    pub files_today: bool,
    pub episodes: Vec<EpisodeCheck>,
}

impl TvDisc {
    /// PU-2's name rule: some title has another episode's name.
    pub fn held_by_name(&self) -> bool {
        self.episodes.iter().any(|episode| matches!(episode.name, NameVerdict::Another(_)))
    }

    /// Every title's name is its own episode's.
    pub fn names_right(&self) -> bool {
        !self.episodes.is_empty() && self.episodes.iter().all(|episode| episode.name == NameVerdict::Own)
    }

    /// A length rule: some title runs more than `band` percent off its episodes' minutes.
    pub fn held_by_length(&self, band: u32) -> bool {
        self.episodes.iter().any(|episode| episode.held_by_length(band))
    }

    /// The same against the disc's own measure: the median of its titles' shares counts as 100%.
    pub fn held_by_length_beside_the_others(&self, band: u32) -> bool {
        let mut ratios = self.ratios();
        ratios.sort_by(f64::total_cmp);
        let middle = ratios.len() / 2;
        let median = match ratios.len() {
            0 => return false,
            count if count % 2 == 1 => ratios[middle],
            _ => (ratios[middle - 1] + ratios[middle]) / 2.0,
        };
        median > 0.0 && ratios.iter().any(|ratio| off(ratio / median, band))
    }

    /// The narrow length rule: some title's length is not its own episode's and is exactly one other's.
    pub fn held_by_length_that_fits_another(&self) -> bool {
        self.episodes.iter().any(|episode| episode.fits_another)
    }

    fn ratios(&self) -> Vec<f64> {
        self.episodes.iter().filter_map(|episode| episode.ratio).collect()
    }
}

/// `ratio` is more than `band` percent away from 1.
fn off(ratio: f64, band: u32) -> bool {
    (ratio - 1.0).abs() * 100.0 > f64::from(band)
}

/// TMDb's episodes of a season; None when the answer does not hold them.
fn season_of(record: Option<&TmdbRecord>, season: Option<u32>) -> Option<&[TmdbEpisode]> {
    let episodes = &record?.season(season?)?.episodes;
    Some(episodes.as_slice()).filter(|episodes| !episodes.is_empty())
}

/// One TV disc from its scan log, its record, its show's media and the answer `guards fetch` kept.
pub fn tv_disc(
    log: &str,
    json: &str,
    media: &DiscDbMedia,
    answer: Option<&str>,
    shown: &str,
) -> Result<TvDisc, Skipped> {
    let scanned = disc(&parse(&text_mode(log))).map_err(|_| Skipped::Unreadable)?;
    let Ok(Some(mut record)) = parse_dischash(json, shown) else {
        return Err(Skipped::Unreadable);
    };
    if match_titles(&record, &scanned).is_empty() {
        return Err(Skipped::NoMatch);
    }
    record.media = Some(media.clone());
    let tmdb = answer.and_then(|text| parse_tv(text, "answer").ok());
    let lookups = LookupInputs {
        discdb_by_fingerprint: Some(&record),
        record: tmdb.as_ref(),
        tmdb_pending: tmdb.is_none(),
        ..LookupInputs::default()
    };
    let plan = plan_today(&scanned, lookups).ok_or(Skipped::Unreadable)?;
    let mapped = !plan.titles.is_empty()
        && !plan.reviews.contains(&ReviewReason::TvUnmapped)
        && plan.titles.iter().all(|title| matches!(title.role, PlannedRole::Episode(_)) && !title.suggested);
    let files_today = mapped && asks_nothing(&plan);
    let mut disc = TvDisc { mapped, answered: mapped, files_today, episodes: Vec::new() };
    if !mapped {
        return Ok(disc);
    }
    for title in &plan.titles {
        let PlannedRole::Episode(episode) = &title.role else { continue };
        let season = season_of(tmdb.as_ref(), episode.season);
        disc.answered &= season.is_some();
        let listed = season.unwrap_or_default();
        let numbers = episode.episodes.clone();
        disc.files_today &= numbers.iter().all(|number| listed.iter().any(|one| one.episode_number == *number));
        let fitting = |numbers: &[u32]| title.seconds.and_then(|seconds| fits(seconds, &minutes_of(numbers, listed)));
        let others = listed.iter().filter(|one| {
            !numbers.contains(&one.episode_number) && fitting(&[one.episode_number]) == Some(true)
        });
        disc.episodes.push(EpisodeCheck {
            season: episode.season,
            seconds: title.seconds,
            name: name_verdict(episode.name.as_deref(), &numbers, listed),
            ratio: length_ratio(title.seconds, &numbers, listed),
            listed: listed.iter().filter(|one| numbers.contains(&one.episode_number)).cloned().collect(),
            fits_another: fitting(&numbers) == Some(false) && others.count() == 1,
            numbers,
        });
    }
    Ok(disc)
}

/// `part` of `whole` as a percentage with one decimal.
fn share(part: usize, whole: usize) -> String {
    format!("{:.1}%", if whole == 0 { 0.0 } else { part as f64 * 100.0 / whole as f64 })
}

/// `S01E01`, or `S01E01-E02`.
fn code(season: Option<u32>, numbers: &[u32]) -> String {
    let numbers: Vec<String> = numbers.iter().map(|number| format!("E{number:02}")).collect();
    format!("S{:02}{}", season.unwrap_or(0), numbers.join("-"))
}

/// The report over every TV disc below `dir`, with TMDb's answers in `answers`.
pub(super) fn report(dir: &Path, answers: &Path, list: bool, out: &mut dyn Write) -> std::io::Result<i32> {
    let (discs, left_out) = read_all(dir, |log, json, media, _| {
        let id = media.external_ids.tmdb.as_deref().and_then(|id| id.trim().parse::<i64>().ok());
        let answer = id.and_then(|id| std::fs::read_to_string(answers.join(format!("{id}.json"))).ok());
        tv_disc(log, json, media, answer.as_deref(), "record")
    })?;
    let count = |what: &dyn Fn(&TvDisc) -> bool| discs.iter().filter(|(_, disc)| what(disc)).count();
    let right = |disc: &TvDisc| disc.files_today && disc.names_right();
    let nobody = |disc: &TvDisc| disc.episodes.iter().any(|episode| episode.name == NameVerdict::Nobody);
    let rights = count(&right);
    let _ = writeln!(out, "TV discs read: {}", discs.len());
    let _ = writeln!(out, "of them mapped (TheDiscDB numbers the episodes): {}", count(&|disc| disc.mapped));
    let _ = writeln!(out, "of them without TMDb's episodes: {}", count(&|disc| disc.mapped && !disc.answered));
    let _ = writeln!(out, "filed today without a question: {}", count(&|disc| disc.files_today));
    let _ = writeln!(out, "right discs (every name is the listed episode's own): {rights}");
    let _ = writeln!(out, "with a name that is no episode's: {}", count(&|disc| disc.files_today && nobody(disc)));
    let _ = writeln!(out);
    let _ = writeln!(out, "of the discs filed today, what each rule would hold:");
    let missed = |disc: &TvDisc| disc.files_today && !disc.names_right() && !disc.held_by_name();
    let columns = ["held", "right discs", "of all right", "no name holds"];
    let _ =
        writeln!(out, "{:<62} {:>5} {:>12} {:>13} {:>14}", "rule", columns[0], columns[1], columns[2], columns[3]);
    let mut row = |name: String, rule: &dyn Fn(&TvDisc) -> bool| {
        let held = count(&|disc| disc.files_today && rule(disc));
        let needless = count(&|disc| right(disc) && rule(disc));
        let beyond = count(&|disc| missed(disc) && rule(disc));
        let _ = writeln!(out, "{name:<62} {held:>5} {needless:>12} {:>13} {beyond:>14}", share(needless, rights));
    };
    row("name of another episode".to_string(), &|disc| disc.held_by_name());
    for band in LENGTH_BANDS {
        row(format!("length off by more than {band}%"), &|disc| disc.held_by_length(band));
    }
    for band in LENGTH_BANDS {
        let name = format!("length off by more than {band}% beside the disc's other titles");
        row(name, &|disc| disc.held_by_length_beside_the_others(band));
    }
    row("length of exactly one other episode".to_string(), &|disc| disc.held_by_length_that_fits_another());
    let _ = writeln!(out);
    let _ = writeln!(out, "{}", left_out.line());
    if list {
        let minutes = |episode: &EpisodeCheck| episode.seconds.unwrap_or(0) / 60;
        let percent = |episode: &EpisodeCheck| {
            episode.ratio.map_or("no length at TMDb".to_string(), |ratio| format!("{:.0}% of TMDb's", ratio * 100.0))
        };
        let _ = writeln!(out);
        let _ = writeln!(out, "held by a name:");
        for (entry, disc) in discs.iter().filter(|(_, disc)| disc.files_today && disc.held_by_name()) {
            let titles: Vec<String> = disc
                .episodes
                .iter()
                .filter_map(|episode| match &episode.name {
                    NameVerdict::Another(others) => Some(format!(
                        "{} is named as {} ({} min, {})",
                        code(episode.season, &episode.numbers),
                        others.iter().map(|other| format!("E{other:02}")).collect::<Vec<_>>().join("-"),
                        minutes(episode),
                        percent(episode)
                    )),
                    _ => None,
                })
                .collect();
            let _ = writeln!(out, "  {}: {}", entry.shown(dir), titles.join("; "));
        }
        let mut far_off = |heading: String, which: &dyn Fn(&TvDisc) -> bool| {
            let _ = writeln!(out, "{heading}");
            for (entry, disc) in discs.iter().filter(|(_, disc)| which(disc) && disc.held_by_length(LISTED_BAND)) {
                let titles: Vec<String> = disc
                    .episodes
                    .iter()
                    .filter(|episode| episode.held_by_length(LISTED_BAND))
                    .map(|e| format!("{} ({} min, {})", code(e.season, &e.numbers), minutes(e), percent(e)))
                    .collect();
                let _ = writeln!(out, "  {}: {}", entry.shown(dir), titles.join("; "));
            }
        };
        far_off(format!("right discs with a length more than {LISTED_BAND}% off:"), &right);
        far_off(format!("discs that no name holds, with a length more than {LISTED_BAND}% off:"), &missed);
    }
    Ok(0)
}
