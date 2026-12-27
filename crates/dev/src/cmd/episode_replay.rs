//! `lazymkv-dev episode-replay <dir>` (PU-15 of the design's section 16.1): it replays every release of TheDiscDB's
//! series records (`discNN.json`, each with its scan log `discNN.txt` beside it) disc by disc, as an owner would put
//! the discs in, and counts per disc format the titles and discs whose suggested episode numbers are the record's. The
//! suggestions are lazymkv's own (`tv::unmapped`, the function `plan::plan` calls). Each disc is counted three times:
//! with the release's earlier discs known (their episodes held by the season's session), with none known (from episode
//! 1), and with none known and its first episode asked. A second table counts what the disc's own number says about
//! where it starts. TMDb's running times are not in the data, so a title of two episodes is suggested as one, and the
//! running-time rule leaves nothing out. A report of counts only: no title, path or disc name. Exit 0; 2 for a usage
//! error or a folder that cannot be read.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use lazymkv_core::disc::Disc;
use lazymkv_core::lookup::discdb::{parse_dischash, DiscDbItem, DiscDbRecord, ItemType};
use lazymkv_core::lookup::name::disc_name;
use lazymkv_core::plan::kind::{candidate_filter, episode_length_groups, groups, Group};
use lazymkv_core::plan::tv::{
    assign, disc_format, in_order, parse_episode_numbers, suggest_by_runtime, suggest_order, unmapped,
    without_play_all, DiscFormat, SeasonSession,
};
use lazymkv_core::recording::Encoding;
use lazymkv_core::settings::Settings;

use crate::cmd::episode_order::{
    format_name, list_on_disk, named_format, read_disc, records, text_of, ReadDisc, Skipped,
};
use crate::evidence::Ctx;
use crate::{usage_error, Args};

/// The synopsis after "usage: lazymkv-dev ". Def: PU-15.
pub const USAGE: &str = "episode-replay <dir>";

/// One disc of a release as its files give it: the scan log's text and the record's text, None for a file that is
/// missing or cannot be read. Def: PU-15.
#[derive(Clone, Debug)]
pub struct Inserted {
    pub log: Option<String>,
    pub record: Option<String>,
}

/// How right the suggestions of one disc are. Def: PU-15.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Right {
    /// The titles labelled as episodes whose suggested season and numbers are the label's.
    pub titles: usize,
    /// Every such title is right and no other title is suggested a number: the sheet needs no correction.
    pub disc: bool,
    /// The labelled episodes alone, numbered in lazymkv's order, are all right: what is left to correct is only
    /// which titles are no episodes.
    pub order: bool,
}

/// One replayed disc. Def: PU-15.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replayed {
    /// The disc's format as its scan shows it.
    pub format: DiscFormat,
    /// An earlier disc of the release, in the same format, holds an episode of this disc's season.
    pub later: bool,
    /// An earlier disc of the release, in the same format, holds an episode of any season.
    pub show_known: bool,
    /// The disc number in the disc's own name.
    pub number: Option<u32>,
    /// The lowest episode number of the disc's season among its suggested titles; 0 when none is an episode.
    pub first_episode: u32,
    /// The suggested titles labelled as episodes.
    pub episodes: usize,
    /// The suggested titles that are not.
    pub others: usize,
    /// With the earlier discs known.
    pub known: Right,
    /// With none known: from episode 1.
    pub unknown: Right,
    /// With none known and `first_episode` given as the answer to the sheet's question.
    pub asked: Right,
}

/// The episode numbers of a record's episode text, sorted: `parse_episode_numbers`, and lists of it with commas or
/// ampersands (`1 & 2`, `22,24,23,25-28`); empty when any part cannot be read. Def: PU-15.
pub fn label_numbers(text: &str) -> Vec<u32> {
    let mut numbers = Vec::new();
    for part in text.split([',', '&']) {
        let read = parse_episode_numbers(part);
        if read.is_empty() {
            return Vec::new();
        }
        numbers.extend(read);
    }
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// An `Episode` item's season (0 when it gives none that can be read, as `episode-order` reads it) and its numbers;
/// None for any other item.
pub(crate) fn label(item: &DiscDbItem) -> Option<(u32, Vec<u32>)> {
    if item.item_type != ItemType::Episode {
        return None;
    }
    let season = item.season.as_deref().and_then(|text| parse_episode_numbers(text).first().copied());
    Some((season.unwrap_or(0), label_numbers(item.episode.as_deref().unwrap_or(""))))
}

/// The groups the planner suggests from: the candidate filter at the default settings, its groups, the play-all groups
/// dropped (not on a DVD).
fn suggested_groups(scanned: &Disc) -> Vec<Group> {
    let candidates = candidate_filter(scanned, &Settings::default());
    without_play_all(&groups(scanned, &candidates), scanned.is_dvd).0
}

/// lazymkv's suggestions for the disc as a disc of `season`, by first title: from `start` when it is given, else from
/// the session's next free episode, else from 1. A title suggested as not wanted has no numbers. Def: PU-15.
pub fn suggested_numbers(
    scanned: &Disc,
    season: u32,
    start: Option<u32>,
    session: Option<&SeasonSession>,
) -> Vec<(u32, Vec<u32>)> {
    let start = start.or(session.map(SeasonSession::next_unassigned)).unwrap_or(1);
    let order = suggest_order(disc_format(scanned));
    let found = unmapped(&suggested_groups(scanned), scanned, order, Some(season), start, None, session);
    found.episodes.into_iter().map(|suggested| (suggested.title, suggested.episode.episodes)).collect()
}

/// A suggested title's label, by the group's first title: its season and numbers, None for a title that is no episode.
type Labels = BTreeMap<u32, Option<(u32, Vec<u32>)>>;

/// The labels of the disc's suggested groups. A group's label is the first episode label among its titles, since
/// titles with one segment map are one title.
fn labels_of(read: &ReadDisc, suggested: &[&Group]) -> Labels {
    suggested
        .iter()
        .filter_map(|group| {
            let first = *group.titles.first()?;
            Some((first, group.titles.iter().find_map(|title| read.item_of(*title).and_then(label))))
        })
        .collect()
}

/// The season most of the labelled titles hold, the lower one on a tie; None with no labelled title.
fn season_of(labels: &Labels) -> Option<u32> {
    let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
    for (season, _) in labels.values().flatten() {
        *counts.entry(*season).or_default() += 1;
    }
    let most = counts.values().max().copied()?;
    counts.into_iter().find(|(_, count)| *count == most).map(|(season, _)| season)
}

/// How right the suggestions from `start` and `session` are for the disc as one of `season`.
fn rightness(
    scanned: &Disc,
    labels: &Labels,
    season: u32,
    start: Option<u32>,
    session: Option<&SeasonSession>,
) -> Right {
    let is_label = |title: &u32, numbers: &[u32]| {
        !numbers.is_empty()
            && matches!(labels.get(title), Some(Some((own, held))) if *own == season && held.as_slice() == numbers)
    };
    let suggestions = suggested_numbers(scanned, season, start, session);
    let titles = suggestions.iter().filter(|(title, numbers)| is_label(title, numbers)).count();
    let numbered_others = suggestions
        .iter()
        .filter(|(title, numbers)| !numbers.is_empty() && !matches!(labels.get(title), Some(Some(_))))
        .count();
    let episodes = labels.values().flatten().count();
    let kept = suggested_groups(scanned);
    let ordered = in_order(&episode_length_groups(&kept), scanned, suggest_order(disc_format(scanned)));
    let labelled: Vec<&Group> = ordered
        .into_iter()
        .filter(|group| group.titles.first().is_some_and(|first| matches!(labels.get(first), Some(Some(_)))))
        .collect();
    let from = start.or(session.map(SeasonSession::next_unassigned)).unwrap_or(1);
    let alone = suggest_by_runtime(&labelled, &[], from, session);
    Right {
        titles,
        disc: titles == episodes && numbered_others == 0,
        order: alone.iter().all(|(title, numbers)| is_label(title, numbers)),
    }
}

/// The discs of one release in the order they are put in, each replayed as `Replayed` says. A release that holds a
/// season in two formats is replayed once per format, since an owner reads one of them. What a disc holds is every
/// episode its record names, scanned or not, as the owner's answers would file them. Def: PU-15.
pub fn replay(discs: &[Inserted]) -> Vec<Result<Replayed, Skipped>> {
    let mut sessions: BTreeMap<(Option<DiscFormat>, u32), SeasonSession> = BTreeMap::new();
    discs
        .iter()
        .map(|inserted| {
            let json = inserted.record.as_deref().ok_or(Skipped::Unreadable)?;
            let Ok(Some(record)) = parse_dischash(json, "record") else {
                return Err(Skipped::Unreadable);
            };
            let set = record.format.as_deref().and_then(named_format);
            let read = match inserted.log.as_deref() {
                Some(log) => read_disc(log, json, "record"),
                None => Err(Skipped::NoLog),
            };
            let replayed = read.map(|read| one_disc(&read, set, &sessions));
            for (season, number) in held(&record) {
                let session = sessions.entry((set, season)).or_insert_with(|| SeasonSession::new(1, season, None));
                assign(session, "earlier", &[(number, 0)]);
            }
            replayed
        })
        .collect()
}

/// Every (season, episode number) the record's titles name.
fn held(record: &DiscDbRecord) -> BTreeSet<(u32, u32)> {
    let labels = record.titles.iter().filter_map(|title| title.item.as_ref()).filter_map(label);
    labels.flat_map(|(season, numbers)| numbers.into_iter().map(move |number| (season, number))).collect()
}

/// One disc replayed against the sessions of the discs before it, of the same `set` (the record's format).
fn one_disc(
    read: &ReadDisc,
    set: Option<DiscFormat>,
    sessions: &BTreeMap<(Option<DiscFormat>, u32), SeasonSession>,
) -> Replayed {
    let scanned = &read.scanned;
    let kept = suggested_groups(scanned);
    let labels = labels_of(read, &episode_length_groups(&kept));
    let episodes = labels.values().flatten().count();
    let season = season_of(&labels);
    let session = season.and_then(|season| sessions.get(&(set, season)));
    let own = labels.values().flatten().filter(|(own, _)| Some(*own) == season);
    let first_episode = own.flat_map(|(_, numbers)| numbers).min().copied().unwrap_or(0);
    let right = |start: Option<u32>, session: Option<&SeasonSession>| {
        season.map_or(Right::default(), |season| rightness(scanned, &labels, season, start, session))
    };
    Replayed {
        format: disc_format(scanned),
        later: session.is_some(),
        show_known: sessions.keys().any(|(of, _)| *of == set),
        number: disc_name(None, scanned.volume_label.as_deref()).and_then(|name| name.disc),
        first_episode,
        episodes,
        others: labels.len() - episodes,
        known: right(None, session),
        unknown: right(None, None),
        asked: right(Some(first_episode), None),
    }
}

/// One row of the first table.
#[derive(Clone, Copy, Default)]
struct Tally {
    discs: usize,
    titles: usize,
    known: [usize; 3],
    unknown: [usize; 3],
    asked: [usize; 3],
}

impl Tally {
    fn add(&mut self, disc: &Replayed) {
        self.discs += 1;
        self.titles += disc.episodes;
        for (sum, right) in
            [(&mut self.known, disc.known), (&mut self.unknown, disc.unknown), (&mut self.asked, disc.asked)]
        {
            sum[0] += right.titles;
            sum[1] += usize::from(right.disc);
            sum[2] += usize::from(right.order);
        }
    }

    fn line(&self, format: &str, which: &str) -> String {
        let three = |sum: &[usize; 3]| format!("{:>7} {:>6} {:>6}", sum[0], sum[1], sum[2]);
        format!(
            "{format:<8} {which:<6} {:>6} {:>7}   {}   {}   {}",
            self.discs,
            self.titles,
            three(&self.known),
            three(&self.unknown),
            three(&self.asked)
        )
    }
}

/// One row of the second table: the discs, those that start at episode 1 and those that start later; from episode 1 the
/// discs right and the discs right by order alone; and the discs right with the first episode asked.
#[derive(Clone, Copy, Default)]
struct Starts {
    discs: usize,
    at_one: usize,
    from_one: usize,
    order_from_one: usize,
    asked: usize,
}

impl Starts {
    fn add(&mut self, disc: &Replayed) {
        self.discs += 1;
        self.at_one += usize::from(disc.first_episode == 1);
        self.from_one += usize::from(disc.unknown.disc);
        self.order_from_one += usize::from(disc.unknown.order);
        self.asked += usize::from(disc.asked.disc);
    }

    fn line(&self, case: &str, format: &str, number: &str) -> String {
        format!(
            "{case:<8} {format:<8} {number:<6} {:>6} {:>8} {:>8} {:>8} {:>8} {:>8}",
            self.discs,
            self.at_one,
            self.discs - self.at_one,
            self.from_one,
            self.order_from_one,
            self.asked
        )
    }
}

/// The word of a disc's own number in the second table.
fn number_word(number: Option<u32>) -> &'static str {
    match number {
        None => "none",
        Some(0 | 1) => "1",
        Some(_) => "2+",
    }
}

const FORMATS: [DiscFormat; 3] = [DiscFormat::Dvd, DiscFormat::BluRay, DiscFormat::Uhd];

/// The report's lines, counts only. The first table has two rows per format, `first` for a disc with no earlier disc
/// of its season and `later` for the others: the discs, their titles labelled as episodes, and three times (the earlier
/// discs known, none known, none known and the first episode asked) the titles and discs right and the discs right by
/// order alone (`Right`). The second table groups by the number in the disc's own name, in three cases: `alone`, every
/// disc as if no other were known; `opening`, a set's first disc; `in-turn`, the discs of a season of which no disc is
/// known after an earlier disc of the show. Then the skipped discs. Def: PU-15.
pub fn report(rows: &[Result<Replayed, Skipped>]) -> Vec<String> {
    let discs: Vec<&Replayed> = rows.iter().flatten().filter(|disc| disc.episodes > 0).collect();
    let formats = || FORMATS.into_iter().map(Some).chain([None]);
    let word = |format: Option<DiscFormat>| format.map_or("all", format_name);
    let of = |format: Option<DiscFormat>| {
        discs.iter().filter(move |disc| format.is_none_or(|format| disc.format == format)).copied()
    };
    let mut lines = vec![
        format!("{:<33}{:<21}   {:<21}   {:<21}", "", "earlier known", "none known", "asked").trim_end().to_string(),
        format!(
            "{:<8} {:<6} {:>6} {:>7}   {right}   {right}   {right}",
            "format",
            "disc",
            "discs",
            "titles",
            right = format!("{:>7} {:>6} {:>6}", "titles", "discs", "order")
        ),
    ];
    for format in formats() {
        for (which, later) in [("first", false), ("later", true)] {
            let mut tally = Tally::default();
            of(format).filter(|disc| disc.later == later).for_each(|disc| tally.add(disc));
            lines.push(tally.line(word(format), which));
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "{:<8} {:<8} {:<6} {:>6} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "case", "format", "number", "discs", "at-1", "after-1", "right-1", "order-1", "asked"
    ));
    let in_case = |case: &str, disc: &Replayed| match case {
        "opening" => !disc.show_known,
        "in-turn" => disc.show_known && !disc.later,
        _ => true,
    };
    for case in ["alone", "opening", "in-turn"] {
        for format in formats() {
            for number in ["none", "1", "2+"] {
                let mut starts = Starts::default();
                of(format)
                    .filter(|disc| in_case(case, disc))
                    .filter(|disc| number_word(disc.number) == number)
                    .for_each(|disc| starts.add(disc));
                lines.push(starts.line(case, word(format), number));
            }
        }
    }
    let skipped = |why: Skipped| rows.iter().filter(|row| **row == Err(why)).count();
    lines.push(String::new());
    lines.push(format!(
        "skipped: {} no scan log, {} unreadable, {} no title matched, {} with no episode suggested",
        skipped(Skipped::NoLog),
        skipped(Skipped::Unreadable),
        skipped(Skipped::NoMatch),
        rows.iter().flatten().filter(|disc| disc.episodes == 0).count()
    ));
    lines
}

/// The number in a record's file name (`disc12.json`); a number too large to read sorts last.
fn file_number(record: &Path) -> u64 {
    let stem = record.file_stem().and_then(|stem| stem.to_str()).unwrap_or("");
    stem.strip_prefix("disc").and_then(|digits| digits.parse().ok()).unwrap_or(u64::MAX)
}

/// `lazymkv-dev episode-replay <dir>`: prints `report` of every release below `dir`. A release is a folder that holds
/// records; its discs go in by the number of their file name. Def: PU-15.
pub fn run(_ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let words = match Args::new(args, &[]).positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, "episode-replay", USAGE, &message),
    };
    let [dir] = words.as_slice() else {
        return usage_error(err, "episode-replay", USAGE, "expected one folder");
    };
    let mut found = Vec::new();
    let mut unreadable_folders = 0;
    if records(Path::new(dir), &list_on_disk, &mut found, &mut unreadable_folders).is_err() {
        let _ = writeln!(err, "episode-replay: cannot read the folder {dir}");
        return 2;
    }
    let mut releases: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for record in found {
        releases.entry(record.parent().map(Path::to_path_buf).unwrap_or_default()).or_default().push(record);
    }
    let mut rows: Vec<Result<Replayed, Skipped>> = Vec::new();
    for mut discs in releases.into_values() {
        discs.sort_by_key(|record| (file_number(record), record.clone()));
        let inserted: Vec<Inserted> = discs
            .iter()
            .map(|record| Inserted {
                log: text_of(&record.with_extension("txt"), Encoding::Utf8),
                record: text_of(record, Encoding::Utf8Sig),
            })
            .collect();
        rows.extend(replay(&inserted));
    }
    rows.extend((0..unreadable_folders).map(|_| Err(Skipped::Unreadable)));
    for line in report(&rows) {
        let _ = writeln!(out, "{line}");
    }
    0
}
