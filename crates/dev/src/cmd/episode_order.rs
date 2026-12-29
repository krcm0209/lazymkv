//! `lazymkv-dev episode-order <dir>`: over TheDiscDB's disc records (`discNN.json`, each with its scan log `discNN.txt`
//! beside it) it counts, per disc format, how often a disc's episodes fall in order when suggestions follow the titles
//! by title number and when they follow the source (phase 4 design part 8; plan rulings T43-R1 to T43-R5), and then
//! how often a disc is wholly right under each form of the picture rule that suggests titles as not wanted (phase 4
//! design part 8.3; plan rulings LO-R2 and LO-R3). Three more tables count forms of the play-all rule by length of
//! PU-16 in the design's section 16.1, of which `core` has the one of 3 seconds with parts alike: the discs that become
//! wholly right or are lost with the titles caught, and the discs whose own structure and name make them TV (8.2, 8.3
//! rule 3.1), once over the discs of episodes and once over the film discs. A report of counts only. Exit 0; 2 for a
//! usage error or a folder that cannot be read.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use lazymkv_core::disc::{disc, Disc};
use lazymkv_core::lookup::discdb::{match_titles, parse_dischash, DiscDbItem, DiscDbRecord, ItemType};
use lazymkv_core::lookup::name::{disc_name, DiscName};
use lazymkv_core::plan::kind::{
    self, candidate_filter, disc_kind, episode_length_groups, groups, is_episode_length, play_all_of_episodes, Group,
    Kind, PLAY_ALL_SLACK_S, TV_SPREAD_PERCENT,
};
use lazymkv_core::plan::tv::{
    disc_format, in_order, leave_out, left_out_by_picture, parse_episode_numbers, suggest_order, without_play_all,
    DiscFormat, LeaveOut, SuggestOrder,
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
pub(crate) fn named_format(text: &str) -> Option<DiscFormat> {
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

/// A disc's scan, its record and the record's titles matched to the scan's. Def: PU-15. Use: `episode-replay` too.
pub(crate) struct ReadDisc {
    pub(crate) scanned: Disc,
    pub(crate) record: DiscDbRecord,
    /// `match_titles`: the record's title index to the scan's title number.
    pub(crate) matches: BTreeMap<u32, u32>,
}

impl ReadDisc {
    /// The item of the record title matched to the scan title, if it has one.
    pub(crate) fn item_of(&self, title: u32) -> Option<&DiscDbItem> {
        let (index, _) = self.matches.iter().find(|(_, scan)| **scan == title)?;
        self.record.titles.iter().find(|db| db.index == *index)?.item.as_ref()
    }

    /// A scan title's episode: the season (0 when it gives none) and the first number of the record title matched to
    /// it, when that is an `Episode` item with a number.
    fn episode_of(&self, title: u32) -> Option<(u32, u32)> {
        let item = self.item_of(title)?;
        if item.item_type != ItemType::Episode {
            return None;
        }
        let number = *parse_episode_numbers(item.episode.as_deref()?).first()?;
        let season = item.season.as_deref().and_then(|text| parse_episode_numbers(text).first().copied());
        Some((season.unwrap_or(0), number))
    }

    /// Whether the disc is wholly right when the titles `left` are left out of `suggested` (LO-R3): they are no
    /// episodes, or are among `repeats`, and the others are episodes whose numbers rise strictly in the order of the
    /// disc's format.
    fn wholly_right(&self, suggested: &[&Group], left: &[u32], repeats: &[u32]) -> bool {
        let mut kept = Vec::new();
        for group in in_order(suggested, &self.scanned, suggest_order(disc_format(&self.scanned))) {
            let Some(&first) = group.titles.first() else { continue };
            match (left.contains(&first), self.episode_of(first)) {
                (true, None) => {}
                (true, Some(_)) if repeats.contains(&first) => {}
                (false, Some(pair)) => kept.push(pair),
                _ => return false,
            }
        }
        rising(&kept)
    }
}

/// Reads a scan log's text and a record's text; `shown` is the record's name in a refusal. A record none of whose
/// titles match the scan is skipped.
pub(crate) fn parse_disc(log: &str, json: &str, shown: &str) -> Result<ReadDisc, Skipped> {
    let scanned = disc(&parse(&text_mode(log))).map_err(|_| Skipped::Unreadable)?;
    let record = match parse_dischash(json, shown) {
        Ok(Some(record)) => record,
        Ok(None) | Err(_) => return Err(Skipped::Unreadable),
    };
    let matches = match_titles(&record, &scanned);
    if matches.is_empty() {
        return Err(Skipped::NoMatch);
    }
    Ok(ReadDisc { scanned, record, matches })
}

/// One disc's counts from its scan log's text, its record's text and the name to show in a refusal. The groups are
/// those `plan::plan` hands to `tv::unmapped`: the candidate filter at the default settings, its groups, the play-all
/// groups dropped (not on a DVD), then the episode-length groups. A group is an episode when the record title matched
/// to its first title is an `Episode` item whose episode text gives at least one number. Def: P4-PR3-T1.
pub fn disc_order(log: &str, json: &str, shown: &str) -> Result<DiscOrder, Skipped> {
    parse_disc(log, json, shown).map(|read| order_of(&read))
}

/// `disc_order` of a disc already read.
fn order_of(read: &ReadDisc) -> DiscOrder {
    let scanned = &read.scanned;
    let format = disc_format(scanned);
    let candidates = candidate_filter(scanned, &Settings::default());
    let (kept, _) = without_play_all(&groups(scanned, &candidates), scanned.is_dvd);
    let suggested = episode_length_groups(&kept);
    let counted = |order: SuggestOrder| -> Vec<(u32, u32)> {
        in_order(&suggested, scanned, order)
            .iter()
            .filter_map(|group| group.titles.first().and_then(|first| read.episode_of(*first)))
            .collect()
    };
    let right_under = |rule: LeaveOut| -> bool {
        let left: Vec<u32> = left_out_by_picture(&suggested, scanned, rule).iter().map(|(title, _)| *title).collect();
        read.wholly_right(&suggested, &left, &[])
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
    let format_differs = read.record.format.as_deref().is_some_and(|text| named_format(text) != Some(format));
    DiscOrder {
        format,
        episodes,
        by_title: rising(&by_title_pairs),
        by_source: rising(&by_source_pairs),
        other_titles: suggested.len() - episodes,
        format_differs,
        wholly,
    }
}

/// A format's word in the reports.
pub(crate) fn format_name(format: DiscFormat) -> &'static str {
    match format {
        DiscFormat::Dvd => "dvd",
        DiscFormat::BluRay => "blu-ray",
        DiscFormat::Uhd => "uhd",
    }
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
        lines.push(tally.line(format_name(*format)));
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
        lines.push(row.line(format_name(*format)));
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

/// One form of the play-all rule by length. Def: PU-16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayAllRule {
    /// The seconds a play-all may be longer or shorter than its parts together; `core`'s rule takes PLAY_ALL_SLACK_S.
    pub slack: u32,
    /// The parts must be of about one length: the longest at most 15% longer than the shortest, as 8.2 asks of a disc's
    /// episodes (`kind::TV_SPREAD_PERCENT`). `core`'s rule asks it.
    pub alike: bool,
}

/// The slack the design proposes, which the report's last two tables use.
const PROPOSED_SLACK: u32 = PLAY_ALL_SLACK_S;

/// The form that is `core`'s rule.
const CHOSEN: PlayAllRule = PlayAllRule { slack: PLAY_ALL_SLACK_S, alike: true };

/// The forms the report counts.
const PLAY_ALL_RULES: [PlayAllRule; 6] = [
    PlayAllRule { slack: 1, alike: false },
    PlayAllRule { slack: PROPOSED_SLACK, alike: false },
    PlayAllRule { slack: 5, alike: false },
    PlayAllRule { slack: 1, alike: true },
    PlayAllRule { slack: PROPOSED_SLACK, alike: true },
    PlayAllRule { slack: 5, alike: true },
];

/// The titles that are a play-all by length in the form `rule`: the chosen form is `core`'s own function
/// (`kind::play_all_by_length`), here for a disc of any format; the others are `play_all_by_form`. Def: PU-16.
pub fn play_all_by_length(ordered: &[&Group], rule: PlayAllRule) -> Vec<u32> {
    if rule == CHOSEN {
        let owned: Vec<Group> = ordered.iter().map(|group| (*group).clone()).collect();
        return kind::play_all_by_length(&owned, true);
    }
    play_all_by_form(ordered, rule)
}

/// The search for any form of the rule: a group of `ordered` whose length is within the rule's
/// slack of the sum of two or more other groups that follow one another among the episode-length ones. Found again
/// without the ones found until none is, as `tv::without_play_all` does, so that a play-all between two parts does not
/// part them; the ones found still count as parts of a longer one where they lie. `ordered` is in the order of the
/// suggestions; the groups' first titles are returned in that order. Def: PU-16.
pub fn play_all_by_form(ordered: &[&Group], rule: PlayAllRule) -> Vec<u32> {
    let all: Vec<&Group> = ordered.iter().copied().filter(|group| !group.titles.is_empty()).collect();
    let (whole, mut rest): (Vec<_>, Vec<_>) =
        all.iter().copied().enumerate().partition(|(index, _)| is_sum_of_a_run(&all, *index, rule));
    let mut found: Vec<u32> = whole.iter().map(|(_, group)| group.titles[0]).collect();
    loop {
        let left: Vec<&Group> = rest.iter().map(|(_, group)| *group).collect();
        let Some(index) = (0..left.len()).find(|&index| is_sum_of_a_run(&left, index, rule)) else { break };
        found.push(rest.remove(index).1.titles[0]);
    }
    let place = |title: &u32| ordered.iter().position(|group| group.titles.first() == Some(title));
    found.sort_by_key(place);
    found
}

/// Whether the group at `whole` is as long, within the rule's slack, as two or more others in a row, only the
/// episode-length ones counted.
fn is_sum_of_a_run(groups: &[&Group], whole: usize, rule: PlayAllRule) -> bool {
    let parts: Vec<u32> = groups
        .iter()
        .enumerate()
        .filter(|(index, group)| *index != whole && is_episode_length(group))
        .map(|(_, group)| group.seconds)
        .collect();
    let seconds = groups[whole].seconds;
    (0..parts.len()).any(|from| {
        let (mut sum, mut shortest, mut longest) = (parts[from], parts[from], parts[from]);
        parts[from + 1..].iter().any(|part| {
            sum = sum.saturating_add(*part);
            (shortest, longest) = (shortest.min(*part), longest.max(*part));
            let alike = u64::from(longest) * 100 <= u64::from(shortest) * (100 + TV_SPREAD_PERCENT);
            sum.abs_diff(seconds) <= rule.slack && (alike || !rule.alike)
        })
    })
}

/// The suggested titles the play-all rule catches on one disc, by what the record says they are. Def: PU-16.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Caught {
    /// No episode, or an `Episode` item whose numbers cannot be read: rightly caught.
    pub others: usize,
    /// Labelled with episodes that the titles not caught hold as well: rightly caught.
    pub repeats: usize,
    /// Labelled with an episode no other title holds: wrongly caught.
    pub episodes: usize,
}

/// Whether a disc is TV by 8.2's source 4 and 8.3's rule 3.1, the sources left when no database, no TMDb match and no
/// owner gives the kind. Def: PU-16.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaysTv {
    /// By the rules without PU-16: 8.2's test over all groups, and rule 3.1 by segments, which a DVD never has. The
    /// label rule, which the plan tries on a film before rule 3.1, is not asked: a disc with Java labels may be counted
    /// TV by its play-all where the plan keeps it a film.
    pub today: bool,
    /// With the play-all titles by length left out of 8.2's test.
    pub with: bool,
    /// The same, and a play-all title by length makes the disc TV as rule 3.1's does.
    pub with_rule_3_1: bool,
}

/// What the play-all rule by length does to one disc. Def: PU-16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayAllDisc {
    pub format: DiscFormat,
    /// The record labels a title as the main movie and none as an episode.
    pub film: bool,
    /// Suggested groups that TheDiscDB labels as episodes with a number.
    pub episodes: usize,
    /// Wholly right with today's rules: the picture rule in the form of the disc's format (`tv::leave_out`).
    pub right_today: bool,
    /// Wholly right with the play-all titles by length left out first; never when one of them is an episode, also one
    /// whose label `right_today` cannot read (`4 & 5`).
    pub right_with: bool,
    pub caught: Caught,
    /// By the titles alone.
    pub structure: SaysTv,
    /// With the season marker of the disc's own name.
    pub with_name: SaysTv,
}

/// The counts of this form of the play-all rule for one disc, from its scan log's text and its record's text. Def:
/// PU-16.
pub fn play_all_disc(log: &str, json: &str, shown: &str, rule: PlayAllRule) -> Result<PlayAllDisc, Skipped> {
    parse_disc(log, json, shown).map(|read| play_all_of(&read, rule))
}

/// `play_all_disc` of a disc already read.
fn play_all_of(read: &ReadDisc, rule: PlayAllRule) -> PlayAllDisc {
    let scanned = &read.scanned;
    let format = disc_format(scanned);
    let order = suggest_order(format);
    let all = groups(scanned, &candidate_filter(scanned, &Settings::default()));
    let (kept, _) = without_play_all(&all, scanned.is_dvd);
    let suggested = episode_length_groups(&kept);

    // The suggestions: the play-all titles go first, then the picture rule over the rest.
    let caught = play_all_by_length(&in_order(&suggested, scanned, order), rule);
    let (out, rest): (Vec<&Group>, Vec<&Group>) =
        suggested.iter().copied().partition(|group| caught.contains(&group.titles[0]));
    let numbers = |group: &Group| -> Vec<(u32, u32)> {
        let label = read.item_of(group.titles[0]).and_then(label);
        label.map_or_else(Vec::new, |(season, numbers)| numbers.into_iter().map(|number| (season, number)).collect())
    };
    let held: BTreeSet<(u32, u32)> = rest.iter().flat_map(|group| numbers(group)).collect();
    let mut tally = Caught::default();
    let mut repeats = Vec::new();
    for group in out {
        let own = numbers(group);
        if own.is_empty() {
            tally.others += 1;
        } else if own.iter().all(|pair| held.contains(pair)) {
            tally.repeats += 1;
            repeats.push(group.titles[0]);
        } else {
            tally.episodes += 1;
        }
    }
    let by_picture = |groups: &[&Group]| -> Vec<u32> {
        left_out_by_picture(groups, scanned, leave_out(format)).iter().map(|(title, _)| *title).collect()
    };
    let left: Vec<u32> = caught.iter().copied().chain(by_picture(&rest)).collect();

    // The kind: every candidate group, as `plan::plan` hands them to `kind::disc_kind`.
    let whole = play_all_by_length(&in_order(&all.iter().collect::<Vec<&Group>>(), scanned, order), rule);
    let parts: Vec<Group> = all.iter().filter(|group| !whole.contains(&group.titles[0])).cloned().collect();
    let name = disc_name(None, scanned.volume_label.as_deref());
    let says = |name: Option<&DiscName>| {
        let tv = |groups: &[Group]| disc_kind(None, None, None, groups, false, name).0 == Kind::Tv;
        // `disc_kind` and `play_all_of_episodes` are asked as for no DVD, or they would apply PU-16's rule.
        let by_segments = !scanned.is_dvd && play_all_of_episodes(&all, false).is_some();
        let with = tv(&parts) || by_segments;
        SaysTv { today: tv(&all) || by_segments, with, with_rule_3_1: with || !whole.is_empty() }
    };
    let labelled = |kind: ItemType| {
        read.record.titles.iter().filter_map(|title| title.item.as_ref()).any(|item| item.item_type == kind)
    };
    PlayAllDisc {
        format,
        film: labelled(ItemType::MainMovie) && !labelled(ItemType::Episode),
        episodes: suggested.iter().filter(|group| read.episode_of(group.titles[0]).is_some()).count(),
        right_today: read.wholly_right(&suggested, &by_picture(&suggested), &[]),
        right_with: tally.episodes == 0 && read.wholly_right(&suggested, &left, &repeats),
        caught: tally,
        structure: says(None),
        with_name: says(name.as_ref()),
    }
}

/// One row of the play-all rule's table.
#[derive(Clone, Default)]
struct PlayAllRow<'a> {
    discs: usize,
    today: usize,
    with: FormCounts,
    caught: Caught,
    discs_caught: usize,
    shows: BTreeSet<&'a Path>,
}

impl<'a> PlayAllRow<'a> {
    fn add(&mut self, show: &'a Path, disc: &PlayAllDisc) {
        self.discs += 1;
        self.today += usize::from(disc.right_today);
        self.with.add(disc.right_today, disc.right_with);
        self.caught.others += disc.caught.others;
        self.caught.repeats += disc.caught.repeats;
        self.caught.episodes += disc.caught.episodes;
        if disc.caught != Caught::default() {
            self.discs_caught += 1;
            self.shows.insert(show);
        }
    }

    fn line(&self, format: &str, rule: PlayAllRule) -> String {
        format!(
            "{format:<8} {:>5} {:<5} {:>5} {:>5} {:>5} {:>6} {:>5} {:>7} {:>7} {:>8} {:>6} {:>5}",
            rule.slack,
            parts_word(rule.alike),
            self.discs,
            self.today,
            self.with.right,
            self.with.gained,
            self.with.lost,
            self.caught.others,
            self.caught.repeats,
            self.caught.episodes,
            self.discs_caught,
            self.shows.len()
        )
    }
}

/// The word of the parts a form allows: of any length, or of about one length.
fn parts_word(alike: bool) -> &'static str {
    if alike {
        "alike"
    } else {
        "any"
    }
}

/// One disc's show folder and its counts with each form of `PLAY_ALL_RULES`, in that order.
type PlayAllCounts = (PathBuf, Vec<PlayAllDisc>);

/// The formats of a table's rows, then None for all of them together.
pub(crate) fn row_formats() -> impl Iterator<Item = Option<DiscFormat>> {
    [Some(DiscFormat::Dvd), Some(DiscFormat::BluRay), Some(DiscFormat::Uhd), None].into_iter()
}

/// The word of a row: its format's name, or "all".
pub(crate) fn row_word(format: Option<DiscFormat>) -> &'static str {
    format.map_or("all", format_name)
}

/// The tables of the play-all rule by length. The first is over the discs with one or more episodes among the
/// suggested groups and has one row per form and format: the discs, those wholly right today and with the rule, gained
/// and lost; the titles caught that are no episode, that repeat episodes other titles hold, and that are episodes; the
/// discs and the shows with a title caught. Then `kind_table` over the same discs and over the film discs. Counts
/// only: a show is counted, never named. Def: PU-16.
fn play_all_tables(rows: &[PlayAllCounts]) -> Vec<String> {
    let mut lines = vec![format!(
        "{:<8} {:>5} {:<5} {:>5} {:>5} {:>5} {:>6} {:>5} {:>7} {:>7} {:>8} {:>6} {:>5}",
        "play-all",
        "slack",
        "parts",
        "discs",
        "today",
        "right",
        "gained",
        "lost",
        "extras",
        "repeats",
        "episodes",
        "caught",
        "shows"
    )];
    for (at, rule) in PLAY_ALL_RULES.into_iter().enumerate() {
        for format in row_formats() {
            let mut row = PlayAllRow::default();
            rows.iter()
                .filter_map(|(show, counts)| Some((show, counts.get(at)?)))
                .filter(|(_, disc)| disc.episodes > 0 && format.is_none_or(|format| disc.format == format))
                .for_each(|(show, disc)| row.add(show, disc));
            lines.push(row.line(row_word(format), rule));
        }
    }
    lines.push(String::new());
    lines.extend(kind_table("tv by", rows, |disc| disc.episodes > 0));
    lines.push(String::new());
    lines.extend(kind_table("films", rows, |disc| disc.film));
    lines
}

/// The discs that pass `of`, and how many of them the code calls TV when no database, no TMDb match and no owner gives
/// the kind: today, with the rule in 8.2, and with it in 8.3's rule 3.1 too, by the titles alone and then with the
/// name's season marker. One row per format for each form of the proposed slack. Over discs of episodes a higher count
/// is better, over film discs a lower one. Def: PU-16.
fn kind_table(heading: &str, rows: &[PlayAllCounts], of: fn(&PlayAllDisc) -> bool) -> Vec<String> {
    let mut lines = vec![format!(
        "{heading:<8} {:<5} {:>5}   {:>6} {:>6} {:>6}   {:>6} {:>6} {:>6}",
        "parts", "discs", "titles", "8.2", "3.1", "name", "8.2", "3.1"
    )];
    for (at, rule) in PLAY_ALL_RULES.into_iter().enumerate().filter(|(_, rule)| rule.slack == PROPOSED_SLACK) {
        for format in row_formats() {
            let mut discs = 0;
            let mut sums = [0usize; 6];
            let counted = rows.iter().filter_map(|(_, counts)| counts.get(at));
            for disc in counted.filter(|disc| of(disc) && format.is_none_or(|format| disc.format == format)) {
                discs += 1;
                let (titles, name) = (disc.structure, disc.with_name);
                let flags =
                    [titles.today, titles.with, titles.with_rule_3_1, name.today, name.with, name.with_rule_3_1];
                sums.iter_mut().zip(flags).for_each(|(sum, flag)| *sum += usize::from(flag));
            }
            let [a, b, c, d, e, f] = sums;
            lines.push(format!(
                "{:<8} {:<5} {discs:>5}   {a:>6} {b:>6} {c:>6}   {d:>6} {e:>6} {f:>6}",
                row_word(format),
                parts_word(rule.alike)
            ));
        }
    }
    lines
}

/// What a folder holds: each entry's path and whether it is a folder; Err when the folder cannot be listed.
pub(crate) type Lister = dyn Fn(&Path) -> std::io::Result<Vec<(PathBuf, bool)>>;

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
fn records(
    dir: &Path,
    list: &Lister,
    found: &mut Vec<PathBuf>,
    unreadable: &mut usize,
) -> std::io::Result<()> {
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
pub(crate) fn text_of(path: &Path, encoding: Encoding) -> Option<String> {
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

/// One record's order and its play-all counts, one per form of the rule.
fn row_of(record: &Path) -> Result<(DiscOrder, Vec<PlayAllDisc>), Skipped> {
    let shown = record.file_name().and_then(|name| name.to_str()).unwrap_or("record");
    let (log, json) = read_disc(record)?;
    let read = parse_disc(&log, &json, shown)?;
    Ok((order_of(&read), PLAY_ALL_RULES.map(|rule| play_all_of(&read, rule)).to_vec()))
}

/// `lazymkv-dev episode-order <dir>`: prints `report` of every record below `dir`, then the play-all rule's tables. A
/// record's show is the folder above its release's. Def: P4-PR3-T1. Changed: PU-16.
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
    let mut rows: Vec<Result<DiscOrder, Skipped>> = Vec::with_capacity(found.len());
    let mut play_all: Vec<PlayAllCounts> = Vec::new();
    for record in &found {
        rows.push(row_of(record).map(|(order, counts)| {
            let show = record.parent().and_then(Path::parent).unwrap_or(Path::new(""));
            play_all.push((show.to_path_buf(), counts));
            order
        }));
    }
    rows.extend((0..unreadable_folders).map(|_| Err(Skipped::Unreadable)));
    let mut lines = report(&rows);
    lines.push(String::new());
    lines.extend(play_all_tables(&play_all));
    for line in lines {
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
