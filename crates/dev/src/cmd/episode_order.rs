//! `lazymkv-dev episode-order <dir>`: over TheDiscDB's disc records (`discNN.json`, each with its scan log `discNN.txt`
//! beside it) it counts, per disc format, how often a disc's episodes fall in order when suggestions follow the titles
//! by title number and when they follow the source (phase 4 design part 8; plan rulings T43-R1 to T43-R5), and then
//! how often a disc is wholly right under each form of the picture rule that suggests titles as not wanted (phase 4
//! design part 8.3; plan rulings LO-R2 and LO-R3). A report only. Exit 0; 2 for a usage error or a folder that cannot
//! be read.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use lazymkv_core::disc::disc;
use lazymkv_core::lookup::discdb::{match_titles, parse_dischash, ItemType};
use lazymkv_core::plan::kind::{candidate_filter, episode_length_groups, groups};
use lazymkv_core::plan::tv::{
    disc_format, in_order, left_out_by_picture, parse_episode_numbers, suggest_order, without_play_all, DiscFormat,
    LeaveOut, SuggestOrder,
};
use lazymkv_core::recording::{decode_text, text_mode, Encoding, Errors};
use lazymkv_core::robot::parse;
use lazymkv_core::settings::Settings;

use crate::evidence::Ctx;
use crate::{usage_error, Args};

/// The synopsis after "usage: lazymkv-dev ". Def: P4-PR3-T1.
pub const USAGE: &str = "episode-order <dir>";

/// Whether a disc is wholly right under each form of the picture rule (plan ruling LO-R3): no group the form leaves
/// out is an episode in TheDiscDB's record, every group it keeps is an episode with a number, and the kept groups'
/// (season, first number) pairs rise strictly in the order `suggest_order` gives the disc's format. Def: P4-LO-T1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wholly {
    /// Under `LeaveOut::None`: nothing is left out.
    pub none: bool,
    /// Under `LeaveOut::Height`.
    pub height: bool,
    /// Under `LeaveOut::Rate`.
    pub rate: bool,
    /// Under `LeaveOut::HeightOrRate`.
    pub height_or_rate: bool,
}

/// What one disc says about the two orders. Def: P4-PR3-T1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscOrder {
    /// The disc's format as its scan shows it.
    pub format: DiscFormat,
    /// Suggested groups that TheDiscDB labels as episodes with a number.
    pub episodes: usize,
    /// The episodes' (season, first number) pairs rise strictly with the groups in title number order.
    pub by_title: bool,
    /// The same with the groups in source order.
    pub by_source: bool,
    /// Suggested groups that are not such episodes.
    pub other_titles: usize,
    /// TheDiscDB's `Format` names another format than `format`.
    pub format_differs: bool,
    /// Whether the disc is wholly right under each form of the picture rule, in the order of its format.
    pub wholly: Wholly,
}

/// Why a record is left out of the counts. Def: P4-PR3-T1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// The record has no scan log beside it.
    NoLog,
    /// The log or the record cannot be read.
    Unreadable,
    /// None of the record's titles match a title of the scan.
    NoMatch,
}

/// The format TheDiscDB's `Format` text names; None for a text that names none of the three.
fn named_format(text: &str) -> Option<DiscFormat> {
    match text.trim().to_ascii_lowercase().as_str() {
        "dvd" => Some(DiscFormat::Dvd),
        "blu-ray" | "bluray" | "blu ray" => Some(DiscFormat::BluRay),
        "uhd" | "4k" => Some(DiscFormat::Uhd),
        _ => None,
    }
}

/// True when the pairs rise strictly.
fn rising(pairs: &[(u32, u32)]) -> bool {
    pairs.windows(2).all(|two| two[0] < two[1])
}

/// One disc's counts from its scan log's text, its record's text and the name to show in a refusal. The groups are
/// those `plan::plan` hands to `tv::unmapped`: the candidate filter at the default settings, its groups, the play-all
/// groups dropped (not on a DVD), then the episode-length groups. A group is an episode when the record title matched
/// to its first title is an `Episode` item whose episode text gives at least one number. Def: P4-PR3-T1.
pub fn disc_order(log: &str, json: &str, shown: &str) -> Result<DiscOrder, Skipped> {
    let scanned = disc(&parse(&text_mode(log))).map_err(|_| Skipped::Unreadable)?;
    let record = match parse_dischash(json, shown) {
        Ok(Some(record)) => record,
        Ok(None) | Err(_) => return Err(Skipped::Unreadable),
    };
    let matches = match_titles(&record, &scanned);
    if matches.is_empty() {
        return Err(Skipped::NoMatch);
    }
    let format = disc_format(&scanned);
    let candidates = candidate_filter(&scanned, &Settings::default());
    let (kept, _) = without_play_all(&groups(&scanned, &candidates), scanned.is_dvd);
    let suggested = episode_length_groups(&kept);
    // A scan title's episode: the record title matched to it, when that is an episode with a number.
    let episode_of = |title: u32| -> Option<(u32, u32)> {
        let (index, _) = matches.iter().find(|(_, scan)| **scan == title)?;
        let item = record.titles.iter().find(|db| db.index == *index)?.item.as_ref()?;
        if item.item_type != ItemType::Episode {
            return None;
        }
        let number = *parse_episode_numbers(item.episode.as_deref()?).first()?;
        let season = item.season.as_deref().and_then(|text| parse_episode_numbers(text).first().copied());
        Some((season.unwrap_or(0), number))
    };
    let counted = |order: SuggestOrder| -> Vec<(u32, u32)> {
        in_order(&suggested, &scanned, order)
            .iter()
            .filter_map(|group| group.titles.first().and_then(|first| episode_of(*first)))
            .collect()
    };
    // Wholly right under a form: the groups the form leaves out are no episodes, the others are episodes with numbers
    // that rise in the order of the disc's format.
    let right_under = |rule: LeaveOut| -> bool {
        let left: Vec<u32> = left_out_by_picture(&suggested, &scanned, rule).iter().map(|(title, _)| *title).collect();
        let mut kept = Vec::new();
        for group in in_order(&suggested, &scanned, suggest_order(format)) {
            let Some(&first) = group.titles.first() else { continue };
            match (left.contains(&first), episode_of(first)) {
                (true, None) => {}
                (false, Some(pair)) => kept.push(pair),
                _ => return false,
            }
        }
        rising(&kept)
    };
    let wholly = Wholly {
        none: right_under(LeaveOut::None),
        height: right_under(LeaveOut::Height),
        rate: right_under(LeaveOut::Rate),
        height_or_rate: right_under(LeaveOut::HeightOrRate),
    };
    let by_title_pairs = counted(SuggestOrder::TitleNumber);
    let by_source_pairs = counted(SuggestOrder::Source);
    let episodes = by_title_pairs.len();
    let format_differs = record.format.as_deref().is_some_and(|text| named_format(text) != Some(format));
    Ok(DiscOrder {
        format,
        episodes,
        by_title: rising(&by_title_pairs),
        by_source: rising(&by_source_pairs),
        other_titles: suggested.len() - episodes,
        format_differs,
        wholly,
    })
}

/// The tallies of one row of the report.
#[derive(Clone, Copy, Default)]
struct Tally {
    discs: usize,
    two_or_more: usize,
    title: usize,
    source: usize,
    both: usize,
    neither: usize,
    with_other: usize,
}

impl Tally {
    fn add(&mut self, disc: &DiscOrder) {
        self.discs += 1;
        if disc.episodes >= 2 {
            self.two_or_more += 1;
            self.title += usize::from(disc.by_title);
            self.source += usize::from(disc.by_source);
            self.both += usize::from(disc.by_title && disc.by_source);
            self.neither += usize::from(!disc.by_title && !disc.by_source);
        }
        if disc.episodes >= 1 && disc.other_titles >= 1 {
            self.with_other += 1;
        }
    }

    fn line(&self, name: &str) -> String {
        format!(
            "{:<8} {:>5} {:>12} {:>11} {:>12} {:>5} {:>8} {:>31}",
            name, self.discs, self.two_or_more, self.title, self.source, self.both, self.neither, self.with_other
        )
    }
}

/// The report's lines: a heading and one row per format and one for all of them (the discs read, those with two or more
/// episodes, and of those how many are in order by title, by source, by both and by neither; the discs with episodes
/// that also hold a suggested group that is no episode), then the skipped counts and the format disagreements.
/// Def: P4-PR3-T1.
pub fn report(rows: &[Result<DiscOrder, Skipped>]) -> Vec<String> {
    let mut per_format: BTreeMap<DiscFormat, Tally> = BTreeMap::new();
    for format in [DiscFormat::Dvd, DiscFormat::BluRay, DiscFormat::Uhd] {
        per_format.insert(format, Tally::default());
    }
    let mut all = Tally::default();
    let mut skipped = [0usize; 3];
    let mut differing = 0usize;
    for row in rows {
        match row {
            Ok(disc) => {
                all.add(disc);
                per_format.entry(disc.format).or_default().add(disc);
                differing += usize::from(disc.format_differs);
            }
            Err(Skipped::NoLog) => skipped[0] += 1,
            Err(Skipped::Unreadable) => skipped[1] += 1,
            Err(Skipped::NoMatch) => skipped[2] += 1,
        }
    }
    let mut lines = vec![format!(
        "{:<8} {:>5} {:>12} {:>11} {:>12} {:>5} {:>8} {:>31}",
        "format",
        "discs",
        "2+ episodes",
        "title order",
        "source order",
        "both",
        "neither",
        "with a title that is no episode"
    )];
    for (format, tally) in &per_format {
        let name = match format {
            DiscFormat::Dvd => "dvd",
            DiscFormat::BluRay => "blu-ray",
            DiscFormat::Uhd => "uhd",
        };
        lines.push(tally.line(name));
    }
    lines.push(all.line("all"));
    lines.push(format!(
        "skipped: {} no scan log, {} unreadable, {} no title matched",
        skipped[0], skipped[1], skipped[2]
    ));
    lines.push(format!("TheDiscDB names another format than the scan on {differing} discs"));
    lines.push(String::new());
    lines.extend(leave_out_table(rows));
    lines
}

/// The counts of one form of the picture rule over the discs with episodes: discs wholly right, the discs right
/// under the form and not without a rule (gained) and right without a rule and not under the form (lost).
/// Def: P4-LO-T1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormCounts {
    pub right: usize,
    pub gained: usize,
    pub lost: usize,
}

impl FormCounts {
    fn add(&mut self, none: bool, form: bool) {
        self.right += usize::from(form);
        self.gained += usize::from(form && !none);
        self.lost += usize::from(none && !form);
    }
}

/// One row of the second table: the discs with one or more episodes among the suggested groups, those wholly right
/// without a rule, and the counts of each form. Def: P4-LO-T1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeaveOutRow {
    pub discs: usize,
    pub none_right: usize,
    pub height: FormCounts,
    pub rate: FormCounts,
    pub height_or_rate: FormCounts,
}

impl LeaveOutRow {
    fn add(&mut self, disc: &DiscOrder) {
        if disc.episodes == 0 {
            return;
        }
        let wholly = disc.wholly;
        self.discs += 1;
        self.none_right += usize::from(wholly.none);
        self.height.add(wholly.none, wholly.height);
        self.rate.add(wholly.none, wholly.rate);
        self.height_or_rate.add(wholly.none, wholly.height_or_rate);
    }

    fn line(&self, name: &str) -> String {
        let form = |counts: &FormCounts| format!("{:>9} {:>6} {:>5}", counts.right, counts.gained, counts.lost);
        format!(
            "{:<8} {:>5} {:>8}  {}  {}  {}",
            name,
            self.discs,
            self.none_right,
            form(&self.height),
            form(&self.rate),
            form(&self.height_or_rate)
        )
    }
}

/// The counts of the second table per format and over all discs, from the rows of the report. Def: P4-LO-T1.
pub fn leave_out_rows(rows: &[Result<DiscOrder, Skipped>]) -> (BTreeMap<DiscFormat, LeaveOutRow>, LeaveOutRow) {
    let mut per_format: BTreeMap<DiscFormat, LeaveOutRow> = BTreeMap::new();
    for format in [DiscFormat::Dvd, DiscFormat::BluRay, DiscFormat::Uhd] {
        per_format.insert(format, LeaveOutRow::default());
    }
    let mut all = LeaveOutRow::default();
    for disc in rows.iter().flatten() {
        all.add(disc);
        per_format.entry(disc.format).or_default().add(disc);
    }
    (per_format, all)
}

/// The second table: a heading and one row per format and one for all of them. Each row gives the discs with one or
/// more episodes among the suggested groups, those wholly right with no rule, and for the forms height, rate and
/// height or rate the discs wholly right, gained and lost. Counts only. Def: P4-LO-T1.
pub fn leave_out_table(rows: &[Result<DiscOrder, Skipped>]) -> Vec<String> {
    let (per_format, all) = leave_out_rows(rows);
    let form = |name: &str| format!("{:>9} {:>6} {:>5}", format!("{name}-ok"), "gained", "lost");
    let mut lines = vec![format!(
        "{:<8} {:>5} {:>8}  {}  {}  {}",
        "format",
        "discs",
        "no-rule",
        form("height"),
        form("rate"),
        form("both")
    )];
    for (format, row) in &per_format {
        let name = match format {
            DiscFormat::Dvd => "dvd",
            DiscFormat::BluRay => "blu-ray",
            DiscFormat::Uhd => "uhd",
        };
        lines.push(row.line(name));
    }
    lines.push(all.line("all"));
    lines
}

/// The form LO-R3 sets for a row: the form with the most wholly right discs, if the discs it loses are at most a
/// tenth of those it gains (`lost * 10 <= gained`); a tie takes the earlier of `None`, `Height`, `Rate`,
/// `HeightOrRate`. It reads the rule as: among the forms whose lost discs are at most a tenth of their gained ones,
/// the one with the most wholly right discs. Def: P4-LO-T1.
pub fn chosen_form(row: &LeaveOutRow) -> LeaveOut {
    let mut best = (LeaveOut::None, row.none_right);
    for (form, counts) in
        [(LeaveOut::Height, &row.height), (LeaveOut::Rate, &row.rate), (LeaveOut::HeightOrRate, &row.height_or_rate)]
    {
        if counts.lost * 10 <= counts.gained && counts.right > best.1 {
            best = (form, counts.right);
        }
    }
    best.0
}

/// What a folder holds: each entry's path and whether it is a folder; Err when the folder cannot be listed.
type Lister = dyn Fn(&Path) -> std::io::Result<Vec<(PathBuf, bool)>>;

/// The listing of a folder on disk.
fn list_on_disk(dir: &Path) -> std::io::Result<Vec<(PathBuf, bool)>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let is_dir = path.is_dir();
        entries.push((path, is_dir));
    }
    Ok(entries)
}

/// Every `discNN.json` below `dir`, pushed to `found`. A folder below `dir` that cannot be listed adds one to
/// `unreadable` and the walk goes on, so no path below `dir` is ever reported; Err only when `dir` itself cannot be
/// listed.
fn records(dir: &Path, list: &Lister, found: &mut Vec<PathBuf>, unreadable: &mut usize) -> std::io::Result<()> {
    for (path, is_dir) in list(dir)? {
        if is_dir {
            if records(&path, list, found, unreadable).is_err() {
                *unreadable += 1;
            }
        } else if is_record(&path) {
            found.push(path);
        }
    }
    Ok(())
}

/// A file named `disc` and digits, then `.json`.
fn is_record(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
    name.strip_prefix("disc")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The text of a file read as `Encoding` with replacement; None when it cannot be read.
fn text_of(path: &Path, encoding: Encoding) -> Option<String> {
    decode_text(&std::fs::read(path).ok()?, encoding, Errors::Replace).ok()
}

/// Every record below `dir`, sorted, and how many folders below it could not be listed; Err when `dir` itself cannot
/// be listed.
pub(crate) fn records_below(dir: &Path) -> std::io::Result<(Vec<PathBuf>, usize)> {
    let (mut found, mut unreadable) = (Vec::new(), 0);
    records(dir, &list_on_disk, &mut found, &mut unreadable)?;
    found.sort();
    Ok((found, unreadable))
}

/// A record's scan log, which is the `.txt` of the same name beside it, and its own text.
pub(crate) fn read_disc(record: &Path) -> Result<(String, String), Skipped> {
    let log = record.with_extension("txt");
    if !log.is_file() {
        return Err(Skipped::NoLog);
    }
    match (text_of(&log, Encoding::Utf8), text_of(record, Encoding::Utf8Sig)) {
        (Some(log), Some(json)) => Ok((log, json)),
        _ => Err(Skipped::Unreadable),
    }
}

/// One record's row.
fn row_of(record: &Path) -> Result<DiscOrder, Skipped> {
    let shown = record.file_name().and_then(|name| name.to_str()).unwrap_or("record");
    let (log, json) = read_disc(record)?;
    disc_order(&log, &json, shown)
}

/// `lazymkv-dev episode-order <dir>`: prints `report` of every record below `dir`. Def: P4-PR3-T1.
pub fn run(_ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let words = match Args::new(args, &[]).positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, "episode-order", USAGE, &message),
    };
    let [dir] = words.as_slice() else {
        return usage_error(err, "episode-order", USAGE, "expected one folder");
    };
    let Ok((found, unreadable_folders)) = records_below(Path::new(dir)) else {
        let _ = writeln!(err, "episode-order: cannot read the folder {dir}");
        return 2;
    };
    let mut rows: Vec<Result<DiscOrder, Skipped>> = found.iter().map(|record| row_of(record)).collect();
    rows.extend((0..unreadable_folders).map(|_| Err(Skipped::Unreadable)));
    for line in report(&rows) {
        let _ = writeln!(out, "{line}");
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder below the top one that cannot be listed counts as unreadable and the walk goes on without naming it.
    #[test]
    fn an_unreadable_subfolder_is_counted_and_the_walk_goes_on() {
        let list = |dir: &Path| -> std::io::Result<Vec<(PathBuf, bool)>> {
            match dir.to_str().unwrap() {
                "top" => Ok(vec![
                    (PathBuf::from("top/bad"), true),
                    (PathBuf::from("top/good"), true),
                    (PathBuf::from("top/disc01.json"), false),
                ]),
                "top/good" => Ok(vec![(PathBuf::from("top/good/disc02.json"), false)]),
                _ => Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "refused")),
            }
        };
        let (mut found, mut unreadable) = (Vec::new(), 0);
        assert!(records(Path::new("top"), &list, &mut found, &mut unreadable).is_ok());
        found.sort();
        assert_eq!(found, [PathBuf::from("top/disc01.json"), PathBuf::from("top/good/disc02.json")]);
        assert_eq!(unreadable, 1);
        assert!(records(Path::new("elsewhere"), &list, &mut found, &mut unreadable).is_err());
    }
}
