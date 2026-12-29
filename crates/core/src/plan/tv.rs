//! Spec 8.5 (TV) and spec 5's season sessions (`<tmdb show id>-s<NN>.json`), RP17: the episode titles TheDiscDB maps
//! (`by_discdb`: title confidence 0.98, play-all titles dropped, multi-episode titles kept as TheDiscDB describes them),
//! the suggestions by runtime when it does not (`unmapped`: 0.60 with `tv_unmapped`, so the job is held for review;
//! its planned titles are still ripped directly, design part 8.1), and the season session record with its pure
//! functions `find`, `suggest`, `assign` and `close` (persistence is phase 2). Task 7's planner calls `by_discdb`,
//! `unmapped`, `find`, `SeasonSession::next_unassigned` and `assign`; `suggest` and `close` serve phase 2's review
//! (Assign titles, the owner's close); Tasks 11 and 13 read `Episode` through the plan. No setting is read here.

use std::collections::{BTreeMap, BTreeSet};

use crate::disc::{Disc, Title, TitleSource};
use crate::keep::{Governs, Key};
use crate::lookup::discdb::{DiscDbItem, DiscDbRecord, ItemType};
use crate::lookup::tmdb::{TmdbEpisode, TmdbSeason};
use crate::lookup::{within, TV_RUNTIME_TOLERANCE};
use crate::plan::extras;
use crate::plan::kind::{episode_length_groups, play_all, play_all_by_length, Group};
use crate::review::{sorted_unique, ReviewReason};

/// An episode assignment: season and one or more episode numbers (multi-episode titles, 8.5). `season` None means not
/// known (no season parsed and no session found): review asks for it (8.5); never 0, which is the specials season (8.9
/// `Season 00`). Def: T6. Use: T7, T11, T13.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Episode {
    /// The season number (0 is the specials season); None when not known.
    pub season: Option<u32>,
    /// The episode numbers in TMDb's aired order (8.5): one, or two or more for a multi-episode title.
    pub episodes: Vec<u32>,
    /// TheDiscDB's item title (trimmed), or TMDb's episode names for a suggestion; None when neither gives one.
    pub name: Option<String>,
}

/// The widest range `parse_episode_numbers` reads as one title's episodes. TheDiscDB's answers are network data: a
/// wider range is a malformed answer, and reading it would allocate without bound.
const MAX_EPISODE_SPAN: u32 = 100;

/// A whole number of ASCII digits, surrounding whitespace ignored ("01" is 1); None for anything else or a number
/// above u32::MAX.
fn whole_number(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// "12-13" gives [12, 13], "4" gives [4], "01" gives [1]; empty for anything else. A range `a-b` with `a <= b` gives
/// every number from a to b (TheDiscDB's multi-episode form), at most MAX_EPISODE_SPAN of them. Spec 8.5. Def: T6. Use: T6.
pub fn parse_episode_numbers(text: &str) -> Vec<u32> {
    match text.split_once('-') {
        None => whole_number(text).map(|number| vec![number]).unwrap_or_default(),
        Some((first, last)) => match (whole_number(first), whole_number(last)) {
            (Some(first), Some(last)) if first <= last && last - first < MAX_EPISODE_SPAN => (first..=last).collect(),
            _ => Vec::new(),
        },
    }
}

/// The episode as 8.9 codes it ("S03E12-E13"; "E05 (season unknown)" without a season), with its name in double
/// quotes when it has one: the form of every evidence sentence here.
fn describe(episode: &Episode) -> String {
    let numbers: Vec<String> = episode.episodes.iter().map(|number| format!("E{number:02}")).collect();
    let code = match episode.season {
        Some(season) => format!("S{season:02}{}", numbers.join("-")),
        None => format!("{} (season unknown)", numbers.join("-")),
    };
    match &episode.name {
        Some(name) => format!("{code} \"{name}\""),
        None => code,
    }
}

/// One title assigned or suggested. Spec 8.5. Def: T6. Use: T7.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EpisodeTitle {
    /// The scan's title number.
    pub title: u32,
    pub episode: Episode,
    /// True for 8.5's runtime suggestions (review confirms them); false for TheDiscDB's map.
    pub suggested: bool,
    /// True for a suggestion that the other titles fit without (LO-R7): it has no numbers, and it is suggested as not
    /// wanted or, with the extras kept, as an extra (KP6-R12). A title without numbers whose number is only not known
    /// (PU-15) is none. Not written when false. Def: what-to-keep plan 6, T3. Use: `plan::plan_with`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left_out: bool,
}

/// Spec 8.5: the title confidence when TheDiscDB maps the disc. Def: T6. Use: T7.
pub const MAPPED_TV_CONFIDENCE: f64 = 0.98;
/// Spec 8.5: the title confidence otherwise, with tv_unmapped. Def: T6. Use: T7.
pub const UNMAPPED_TV_CONFIDENCE: f64 = 0.60;

/// The TV titles of 8.5 with their confidence and review reasons. Def: T6. Use: T7.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TvPlan {
    /// True when TheDiscDB's Episode items gave the titles (`by_discdb`); false for suggestions (`unmapped`).
    pub mapped: bool,
    /// `by_discdb`: in database index order; `unmapped`: in the order of its suggestions. plan::plan orders the planned
    /// titles.
    pub episodes: Vec<EpisodeTitle>,
    /// MAPPED_TV_CONFIDENCE or UNMAPPED_TV_CONFIDENCE.
    pub confidence: f64,
    /// Empty, or [TvUnmapped] (8.5, 8.8).
    pub reviews: Vec<ReviewReason>,
    /// Play-all titles dropped (8.5 "play all titles are dropped").
    pub dropped_play_all: Vec<u32>,
    /// The plan's sentences: by_discdb one per mapped title in database index order, then one per dropped play-all title;
    /// unmapped the confidence and suggestion-method sentences, "season unknown" when it is, then one per suggested title
    /// in the order of its suggestions. With no first episode (PU-15) it has no suggestion-method sentence.
    pub evidence: Vec<String>,
}

/// 8.5 first bullet: every Episode item that `matches` reconciles becomes an EpisodeTitle (season from `item.season` parsed as
/// a number, None when absent, which plan::plan fills from the disc name's season; episodes from
/// `parse_episode_numbers(item.episode)`; name from `item.title`); every play-all group's titles are dropped (`kind::play_all`
/// applied again until it finds none); 0.98. None when the record has no reconciled Episode item, when any Episode item
/// matches no scan title (as Open point 4 for MainMovies), or when a reconciled Episode item on a title that is not
/// play-all names no episode number (D1); plan::plan then plans the disc as unmapped. A Direct job holds only its planned
/// titles (8.8 "Limits of D1"), so mapping the rest would file the disc without that episode. An Episode item whose
/// episode text gives no number makes `by_discdb` return None (D1), as an unmatched one does. A title of a group
/// `kind::play_all` finds is dropped even when TheDiscDB labels it an Episode item, unless that item names an episode
/// no other kept Episode item maps: then the title is the episode (a multi-clip episode playlist whose clips MakeMKV also
/// lists, and TheDiscDB describes with no item, is play-all shaped), it is kept and left out of `dropped_play_all`. The
/// play-all titles' items are taken fewest episodes first, each kept one's episodes then counting as mapped; one that
/// names no number is never kept. `play_all` is never applied on a DVD. Def: T6. Use: T7.
pub fn by_discdb(record: &DiscDbRecord, matches: &BTreeMap<u32, u32>, groups: &[Group], dvd: bool) -> Option<TvPlan> {
    // D1 ("When unsure, ... queue the disc for review"): an episode TheDiscDB describes but the scan does not show leaves
    // the disc unmapped, as 8.3 rule 1 needs every MainMovie to reconcile (Open point 4).
    if record.episodes().iter().any(|db| !matches.contains_key(&db.index)) {
        return None;
    }
    // 8.5 "play all titles are dropped": every play-all group (8.5's reading, OR15: `kind::play_all`, parts of any
    // length), found again until none is, as plan::plan does.
    let (_, mut dropped_play_all) = without_play_all(groups, dvd);
    let item_of = |index: u32| {
        record
            .titles
            .iter()
            .find(|db| db.index == index)
            .and_then(|db| db.item.as_ref())
            .filter(|item| item.item_type == ItemType::Episode)
    };
    let kept_play_all = kept_play_all_episodes(matches, &dropped_play_all, item_of);
    dropped_play_all.retain(|title| !kept_play_all.contains(title));
    let mut episodes = Vec::new();
    let mut evidence = Vec::new();
    for (&index, &title) in matches {
        let Some(item) = item_of(index) else {
            continue;
        };
        if dropped_play_all.contains(&title) {
            continue;
        }
        let numbers = parse_episode_numbers(item.episode.as_deref().unwrap_or(""));
        if numbers.is_empty() {
            // D1: an episode title TheDiscDB cannot number would be left off a Direct job; plan the disc as unmapped.
            return None;
        }
        let name = item.title.trim();
        let episode = Episode {
            season: item.season.as_deref().and_then(whole_number),
            episodes: numbers,
            name: if name.is_empty() { None } else { Some(name.to_string()) },
        };
        evidence.push(format!("TheDiscDB maps title {title} to {}", describe(&episode)));
        episodes.push(EpisodeTitle { title, episode, suggested: false, left_out: false });
    }
    if episodes.is_empty() {
        return None;
    }
    for title in &dropped_play_all {
        evidence.push(format!(
            "play-all title {title} dropped (8.5): its segment map is the concatenation of other groups' maps"
        ));
    }
    for title in &kept_play_all {
        evidence.push(format!(
            "title {title} is play-all shaped but kept: its Episode item names an episode no other title maps"
        ));
    }
    Some(TvPlan { mapped: true, episodes, confidence: MAPPED_TV_CONFIDENCE, reviews: Vec::new(), dropped_play_all, evidence })
}

/// The (season, episode) pairs an Episode item names: its season parsed as a number (None when absent) with each of
/// `parse_episode_numbers(item.episode)`.
fn named_episodes(item: &DiscDbItem) -> Vec<(Option<u32>, u32)> {
    let season = item.season.as_deref().and_then(whole_number);
    parse_episode_numbers(item.episode.as_deref().unwrap_or("")).into_iter().map(|number| (season, number)).collect()
}

/// The play-all titles (`dropped_play_all`) whose Episode item `by_discdb` keeps, sorted: the items of the other matched
/// titles map their episodes first; then the play-all titles' items, fewest episodes first (then by database index),
/// each kept when it names an episode not yet mapped, its episodes then counting as mapped. Spec 8.5, D1.
fn kept_play_all_episodes<'a>(
    matches: &BTreeMap<u32, u32>,
    dropped_play_all: &[u32],
    item_of: impl Fn(u32) -> Option<&'a DiscDbItem>,
) -> Vec<u32> {
    let mut mapped: BTreeSet<(Option<u32>, u32)> = matches
        .iter()
        .filter(|(_, title)| !dropped_play_all.contains(title))
        .filter_map(|(&index, _)| item_of(index))
        .flat_map(named_episodes)
        .collect();
    let mut candidates: Vec<(usize, u32, u32, Vec<(Option<u32>, u32)>)> = matches
        .iter()
        .filter(|(_, title)| dropped_play_all.contains(title))
        .filter_map(|(&index, &title)| item_of(index).map(|item| (index, title, named_episodes(item))))
        .map(|(index, title, named)| (named.len(), index, title, named))
        .collect();
    candidates.sort_by_key(|(count, index, _, _)| (*count, *index));
    let mut kept = Vec::new();
    for (_, _, title, named) in candidates {
        if named.iter().any(|pair| !mapped.contains(pair)) {
            mapped.extend(named);
            kept.push(title);
        }
    }
    kept.sort_unstable();
    kept.dedup();
    kept
}

/// 8.5 "play all titles are dropped": every play-all group (`kind::play_all`, parts of any length under OR15, found again
/// until none is; never on a DVD) is removed. Returns the remaining groups and the dropped titles, sorted. Def: T6. Use: T6, T7.
pub fn without_play_all(groups: &[Group], dvd: bool) -> (Vec<Group>, Vec<u32>) {
    let mut rest: Vec<Group> = groups.to_vec();
    let mut dropped: Vec<u32> = Vec::new();
    while let Some(index) = play_all(&rest, dvd) {
        dropped.extend(rest.remove(index).titles);
    }
    dropped.sort_unstable();
    (rest, dropped)
}

/// Spec 8.5 "pre-assigned to episodes by runtime as a suggestion": the groups' representatives in the order given (the
/// caller orders them, `in_order`), assigned from episode `start`: each takes the next episode, or the next two when
/// its duration is within TV_RUNTIME_TOLERANCE of the sum of the next two episodes' runtimes and not within it of the
/// next one's; an episode without a runtime takes one title. Returns (title, episode numbers) pairs. An episode is
/// looked up in `episodes` by its `episode_number`; one TMDb does not list counts as an episode without a runtime. The
/// episodes `session` already assigned are skipped, as `suggest` skips them (8.5 "Suggestions start at the session's
/// next unassigned episode"): a title takes the next free episode, and two only when the episode after it is free too
/// (a two-episode title holds two episodes in a row). Def: T6. Use: T6.
pub fn suggest_by_runtime(
    groups: &[&Group],
    episodes: &[TmdbEpisode],
    start: u32,
    session: Option<&SeasonSession>,
) -> Vec<(u32, Vec<u32>)> {
    let ordered: Vec<&Group> = groups.iter().copied().filter(|group| !group.titles.is_empty()).collect();
    let mut next = free(session, start);
    let mut out = Vec::with_capacity(ordered.len());
    for group in ordered {
        let (numbers, after) = take_episodes(group.seconds, next, episodes, session);
        out.push((group.titles[0], numbers));
        next = after;
    }
    out
}

/// The first free episode at or after `episode` (u32::MAX when none is: the numbers saturate).
fn free(session: Option<&SeasonSession>, episode: u32) -> u32 {
    free_from(session, episode).unwrap_or(u32::MAX)
}

/// TMDb's running time of episode `number` in minutes, if it lists one.
fn runtime_minutes(episodes: &[TmdbEpisode], number: u32) -> Option<u32> {
    episodes.iter().find(|episode| episode.episode_number == number).and_then(|episode| episode.runtime)
}

/// `suggest_by_runtime`'s step for one title of `seconds` from the free episode `next`: the episodes it takes (the
/// next one, or the next two when its length fits their sum, not the first alone, and both are free), and the next
/// free episode after them.
fn take_episodes(
    seconds: u32,
    next: u32,
    episodes: &[TmdbEpisode],
    session: Option<&SeasonSession>,
) -> (Vec<u32>, u32) {
    let runtime_s = |number: u32| runtime_minutes(episodes, number).map(|minutes| f64::from(minutes) * 60.0);
    let seconds = f64::from(seconds);
    let after = next.saturating_add(1);
    let two = free(session, after) == after
        && match (runtime_s(next), runtime_s(after)) {
            (Some(first), Some(second)) => {
                within(seconds, first + second, TV_RUNTIME_TOLERANCE) && !within(seconds, first, TV_RUNTIME_TOLERANCE)
            }
            _ => false,
        };
    if two {
        (vec![next, after], free(session, after.saturating_add(1)))
    } else {
        (vec![next], free(session, after))
    }
}

/// One title's suggestion (plan rulings LO-R5 and LO-R7): the episodes it is suggested as, or none with the reason it
/// is suggested as not wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggested {
    /// The group's first title.
    pub title: u32,
    /// The suggested episode numbers; empty when the title is left out, or when the first episode is not known (PU-15).
    pub episodes: Vec<u32>,
    /// Why the title is suggested as not wanted; None when it is suggested as an episode.
    pub left_out: Option<LeftOut>,
}

/// The words of a reason a title is suggested as not wanted, for the plan's evidence and the sheet's row (PF-2).
pub fn left_out_words(why: LeftOut) -> &'static str {
    match why {
        LeftOut::PlayAll => "a play-all: as long as other titles in a row",
        LeftOut::Picture => "smaller picture than the other titles",
        LeftOut::Rate => "far less data per minute than the other titles",
        LeftOut::Lengths => "the other titles fit TMDb's running times without it",
    }
}

/// The episode suggestions of a TV disc no database maps (plan rulings LO-R4 to LO-R6), one per group with a title,
/// in the order given. First a DVD's play-alls by length are left out (PU-16), but for a title that one free episode
/// fits by itself (`one_episode_fits`). `play_alls` holds their first titles, as `kind::play_all_by_length` finds them
/// among all candidates of the scan, so that a part that was not ripped, or whose number stands, still counts; only
/// those among `ordered` are looked at. Then the picture rule `rule` (`left_out_by_picture`) leaves its titles out of
/// the rest; then, when TMDb lists the season's episodes, the running-time rule picks over the titles that remain which
/// to keep. A kept title takes its episodes as `suggest_by_runtime` gives them. Of every choice of titles to leave out,
/// the one taken has the least cost (one per title left out, one per kept title whose length does not fit, `fits`; an
/// unknown running time costs nothing), then the fewest titles left out, then the earlier titles kept. So a title is
/// left out only when that removes more misfits than it leaves titles out, and the rule never leaves every title out.
/// With no `start` the first episode is not known (`first_unknown`, PU-15): the play-all and picture rules still act,
/// the running-time rule does not, and every kept title has no episodes.
pub fn suggest_titles(
    ordered: &[&Group],
    disc: &Disc,
    rule: LeaveOut,
    play_alls: &[u32],
    episodes: &[TmdbEpisode],
    start: Option<u32>,
    session: Option<&SeasonSession>,
) -> Vec<Suggested> {
    let groups: Vec<&Group> = ordered.iter().copied().filter(|group| !group.titles.is_empty()).collect();
    let mut marked: Vec<(u32, LeftOut)> = groups
        .iter()
        .filter(|group| play_alls.contains(&group.titles[0]))
        .filter(|group| !one_episode_fits(group.seconds, episodes, session))
        .map(|group| (group.titles[0], LeftOut::PlayAll))
        .collect();
    let others: Vec<&Group> =
        groups.iter().copied().filter(|group| marked.iter().all(|(title, _)| *title != group.titles[0])).collect();
    marked.extend(left_out_by_picture(&others, disc, rule));
    let marked_as = |group: &Group| marked.iter().find(|(title, _)| *title == group.titles[0]).map(|(_, why)| *why);
    let rest: Vec<&Group> = groups.iter().copied().filter(|group| marked_as(group).is_none()).collect();
    let keep = match start {
        Some(start) if !episodes.is_empty() => kept_by_lengths(&rest, episodes, start, session),
        _ => vec![true; rest.len()],
    };
    let kept: Vec<&Group> = rest.iter().zip(&keep).filter(|(_, keep)| **keep).map(|(group, _)| *group).collect();
    let pairs = match start {
        Some(start) => suggest_by_runtime(&kept, episodes, start, session),
        None => kept.iter().map(|group| (group.titles[0], Vec::new())).collect(),
    };
    groups
        .iter()
        .map(|group| {
            let title = group.titles[0];
            let numbers = pairs.iter().find(|(number, _)| *number == title).map(|(_, numbers)| numbers.clone());
            match (marked_as(group), numbers) {
                (Some(why), _) => Suggested { title, episodes: Vec::new(), left_out: Some(why) },
                (None, Some(episodes)) => Suggested { title, episodes, left_out: None },
                (None, None) => Suggested { title, episodes: Vec::new(), left_out: Some(LeftOut::Lengths) },
            }
        })
        .collect()
}

/// Of `suggestions`, the titles to suggest as extras while the user keeps them (KP6-R12): the ones left out that do not
/// only repeat the others (`extras::suggested`), with the titles suggested as episodes and the `episodes` that stand
/// already as what is filed. A play-all by length (PU-16) is never one (KP6-E16). For the plan's evidence and the
/// review sheet. Def: what-to-keep plan 6, T7.
pub fn suggested_as_extras(disc: &Disc, suggestions: &[Suggested], episodes: &[u32]) -> BTreeSet<u32> {
    let kept = suggestions.iter().filter(|one| one.left_out.is_none()).map(|one| one.title);
    // A title held for its number is in both, and `extras::suggested` adds up the lengths.
    let numbered: BTreeSet<u32> = episodes.iter().copied().chain(kept).collect();
    let numbered: Vec<u32> = numbered.into_iter().collect();
    let is_open = |one: &&Suggested| one.left_out.is_some_and(|why| why != LeftOut::PlayAll);
    let open: Vec<u32> = suggestions.iter().filter(is_open).map(|one| one.title).collect();
    extras::suggested(disc, &numbered, &open)
}

/// Whether one episode of `episodes` that `session` does not hold fits a title of `seconds` by itself (`fits`): such a
/// title is not suggested as a play-all (PU-16). An episode without a running time fits nothing.
fn one_episode_fits(seconds: u32, episodes: &[TmdbEpisode], session: Option<&SeasonSession>) -> bool {
    episodes.iter().any(|episode| {
        let held = session.is_some_and(|session| session.get(episode.episode_number).is_some());
        !held && fits(seconds, &[episode.runtime]) == Some(true)
    })
}

/// The running-time rule's choice (LO-R5): for each of `groups`, whether it is kept. A search over (title, next free
/// episode), from the last title back, so that a tie keeps the earlier title.
fn kept_by_lengths(
    groups: &[&Group],
    episodes: &[TmdbEpisode],
    start: u32,
    session: Option<&SeasonSession>,
) -> Vec<bool> {
    let mut best = Choices::new();
    let first = free(session, start);
    cheapest(0, first, groups, episodes, session, &mut best);
    let mut next = first;
    let mut keep = Vec::with_capacity(groups.len());
    for (at, group) in groups.iter().enumerate() {
        let kept = best.get(&(at, next)).is_some_and(|(_, _, keep)| *keep);
        if kept {
            next = take_episodes(group.seconds, next, episodes, session).1;
        }
        keep.push(kept);
    }
    keep
}

/// `kept_by_lengths`'s choices: (title index, next free episode) to (cost, titles left out, whether the title is kept).
type Choices = BTreeMap<(usize, u32), (u32, u32, bool)>;

/// The least (cost, titles left out) of the titles from `at` on, with `next` the next free episode, each title's
/// choice recorded in `best`. Of equal answers the title is kept.
fn cheapest(
    at: usize,
    next: u32,
    groups: &[&Group],
    episodes: &[TmdbEpisode],
    session: Option<&SeasonSession>,
    best: &mut Choices,
) -> (u32, u32) {
    let Some(group) = groups.get(at) else { return (0, 0) };
    if let Some(&(cost, left, _)) = best.get(&(at, next)) {
        return (cost, left);
    }
    let (numbers, after) = take_episodes(group.seconds, next, episodes, session);
    let minutes: Vec<Option<u32>> = numbers.iter().map(|number| runtime_minutes(episodes, *number)).collect();
    let misfit = u32::from(fits(group.seconds, &minutes) == Some(false));
    let (cost, left) = cheapest(at + 1, after, groups, episodes, session, best);
    let kept = (cost + misfit, left);
    let (cost, left) = cheapest(at + 1, next, groups, episodes, session, best);
    let dropped = (cost + 1, left + 1);
    let keep = kept <= dropped;
    let chosen = if keep { kept } else { dropped };
    best.insert((at, next), (chosen.0, chosen.1, keep));
    chosen
}

/// The order in which episode suggestions follow a disc's titles (phase 4 design part 8, T43-R3): `TitleNumber` is
/// MakeMKV's title number, `Source` the playlist's file name on a Blu-ray or UHD and the DVD's own title number on a
/// DVD.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestOrder {
    TitleNumber,
    Source,
}

/// A disc's format as the scan shows it (T43-R5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscFormat {
    Dvd,
    BluRay,
    Uhd,
}

/// The video height from which a Blu-ray counts as UHD.
const UHD_HEIGHT: u32 = 2000;

/// The disc's format from its scan (T43-R5): the rule `census` used for its column. A DVD is a DVD; a Blu-ray whose
/// main title (the longest, the lower number on a tie) has a video height of 2000 or more is UHD; any other is Blu-ray.
pub fn disc_format(disc: &Disc) -> DiscFormat {
    if disc.is_dvd {
        return DiscFormat::Dvd;
    }
    let mut main: Option<&Title> = None;
    // The titles come in number order, so a later title replaces the one kept only when it is strictly longer.
    for title in disc.titles.values() {
        if main.map_or(true, |kept| title.seconds > kept.seconds) {
            main = Some(title);
        }
    }
    match main.and_then(Title::video_height) {
        Some(height) if height >= UHD_HEIGHT => DiscFormat::Uhd,
        _ => DiscFormat::BluRay,
    }
}

/// The sort key of a group under `Source`: a title with a playlist file name first, then one with a DVD title number,
/// then one with neither; ties by title number.
fn source_key(group: &Group, disc: &Disc) -> (u8, String, u32, u32) {
    let first = group.titles.first().copied().unwrap_or(u32::MAX);
    match disc.titles.get(&first).map(Title::source) {
        Some(TitleSource::File { name }) => (0, name, 0, first),
        Some(TitleSource::DvdTitle { number }) => (1, String::new(), number, first),
        _ => (2, String::new(), 0, first),
    }
}

/// `groups` in `order` (T43-R3). A group is placed by its first title; a title without the value `Source` needs sorts
/// after the others, by title number.
pub fn in_order<'a>(groups: &[&'a Group], disc: &Disc, order: SuggestOrder) -> Vec<&'a Group> {
    let mut ordered: Vec<&'a Group> = groups.to_vec();
    match order {
        SuggestOrder::TitleNumber => ordered.sort_by_key(|group| group.titles.first().copied().unwrap_or(u32::MAX)),
        SuggestOrder::Source => ordered.sort_by_cached_key(|group| source_key(group, disc)),
    }
    ordered
}

/// The order per format, set from the measurement of `lazymkv-dev episode-order` (T43-R4). On DVDs the two orders
/// were right equally often, and a tie keeps the title number. The counts are in `docs/phase4/tv-on-the-sheet.md`.
pub const SUGGEST_ORDER: [(DiscFormat, SuggestOrder); 3] = [
    (DiscFormat::Dvd, SuggestOrder::TitleNumber),
    (DiscFormat::BluRay, SuggestOrder::Source),
    (DiscFormat::Uhd, SuggestOrder::Source),
];

/// The order of suggestions for a disc of `format`.
pub fn suggest_order(format: DiscFormat) -> SuggestOrder {
    SUGGEST_ORDER
        .iter()
        .find(|(of, _)| *of == format)
        .map_or(SuggestOrder::TitleNumber, |(_, order)| *order)
}

/// How the picture rule picks the titles of a TV disc that are not episodes (phase 4 design part 8.3, plan ruling
/// LO-R2): `None` picks none; `Height` a title whose video height is lower than the greatest among the titles being
/// suggested; `Rate` a title whose bytes per second are below half the median of those titles; `HeightOrRate` a title
/// either one picks. A title without the value a form needs is never picked by that form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaveOut {
    None,
    Height,
    Rate,
    HeightOrRate,
}

/// Why a title is suggested as not wanted (plan ruling LO-R7): it is a DVD's play-all by length (PU-16), its picture
/// is smaller than the other titles' (also when its data rate is far lower too), its data rate alone is far lower, or
/// the other titles fit TMDb's running times without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftOut {
    PlayAll,
    Picture,
    Rate,
    Lengths,
}

impl LeftOut {
    /// The user's choices behind this reason. The what-to-keep design, part 5.3.
    pub fn choice(&self) -> Governs {
        match self {
            LeftOut::PlayAll => Governs::Fact("it repeats them"),
            LeftOut::Picture | LeftOut::Rate | LeftOut::Lengths => Governs::Choice(&[Key::Extras]),
        }
    }
}

/// The data rate of a group in bytes per second: its first title's scan size over the group's seconds (PF-3); None
/// when the title is not on the disc, has no size, or the group has no length.
fn bytes_per_second(group: &Group, disc: &Disc) -> Option<u64> {
    let title = disc.titles.get(group.titles.first()?)?;
    title.size?.checked_div(u64::from(group.seconds))
}

/// The groups' first titles that `rule` picks as not episodes, with the reason, in the order of `groups` (plan
/// rulings LO-R2 and LO-R7). A title that both forms of `HeightOrRate` pick reads `Picture`. No form picks every
/// title: `Height` and `Rate` keep the greatest, and `HeightOrRate` picks none when its two kinds together would pick
/// them all, so that a disc keeps its episode.
pub fn left_out_by_picture(groups: &[&Group], disc: &Disc, rule: LeaveOut) -> Vec<(u32, LeftOut)> {
    let by_height = matches!(rule, LeaveOut::Height | LeaveOut::HeightOrRate);
    let by_rate = matches!(rule, LeaveOut::Rate | LeaveOut::HeightOrRate);
    let heights: Vec<Option<u32>> = groups
        .iter()
        .map(|group| group.titles.first().and_then(|first| disc.titles.get(first)).and_then(Title::video_height))
        .collect();
    let greatest = heights.iter().flatten().max().copied();
    let rates: Vec<Option<u64>> = groups.iter().map(|group| bytes_per_second(group, disc)).collect();
    let mut known: Vec<u64> = rates.iter().flatten().copied().collect();
    known.sort_unstable();
    // Twice the median, so that the mean of two middle rates stays an integer.
    let twice_median: u128 = match known.len() {
        0 => 0,
        count if count % 2 == 1 => 2 * u128::from(known[count / 2]),
        count => u128::from(known[count / 2 - 1]) + u128::from(known[count / 2]),
    };
    let mut marked = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let Some(&first) = group.titles.first() else { continue };
        let low_picture = by_height && matches!((heights[index], greatest), (Some(height), Some(top)) if height < top);
        // Below half the median: four times the rate under twice the median.
        let low_rate = by_rate && rates[index].is_some_and(|rate| 4 * u128::from(rate) < twice_median);
        if low_picture {
            marked.push((first, LeftOut::Picture));
        } else if low_rate {
            marked.push((first, LeftOut::Rate));
        }
    }
    if marked.len() == groups.len() {
        marked.clear();
    }
    marked
}

/// The form of the picture rule per format, set from the measurement of `lazymkv-dev episode-order` by plan ruling
/// LO-R3: the form that makes the most discs wholly right, if the discs it loses are at most a tenth of those it
/// gains, a tie taking the earlier of `None`, `Height`, `Rate`, `HeightOrRate`. On DVDs no form changes the count of
/// wholly right discs (464 of 601 with every form, none gained, none lost), so the form is `None`. On Blu-rays
/// `HeightOrRate` made 1263 of 1839 discs wholly right against 1111 with no rule (154 gained, 2 lost). On UHDs
/// `Height` and `HeightOrRate` tied at 150 of 182 against 124 (26 gained, 0 lost), and the tie takes `Height`. The
/// counts are in `docs/phase4/titles-left-out.md`; a test of `lazymkv-dev` pins this table against them.
pub const LEAVE_OUT: [(DiscFormat, LeaveOut); 3] = [
    (DiscFormat::Dvd, LeaveOut::None),
    (DiscFormat::BluRay, LeaveOut::HeightOrRate),
    (DiscFormat::Uhd, LeaveOut::Height),
];

/// The form of the picture rule for a disc of `format`.
pub fn leave_out(format: DiscFormat) -> LeaveOut {
    LEAVE_OUT.iter().find(|(of, _)| *of == format).map_or(LeaveOut::None, |(_, form)| *form)
}

/// The first episode at or after `episode` that `session` has not assigned (`episode` itself without a session); None
/// when every one up to u32::MAX is assigned. The one copy of 8.5's skip, which `suggest` and `suggest_by_runtime` share.
fn free_from(session: Option<&SeasonSession>, episode: u32) -> Option<u32> {
    (episode..=u32::MAX).find(|&candidate| !session.is_some_and(|session| session.get(candidate).is_some()))
}

/// The disc's number when its first episode has to be asked for (PU-15): the disc's name gives 2 or higher and
/// `session`, without the disc's own entries, does not hold episode 1 (no session, or one with no episode, holds none).
/// The episodes of another disc without episode 1 do not say where this one starts. None otherwise.
pub fn first_unknown(disc_number: Option<u32>, session: Option<&SeasonSession>) -> Option<u32> {
    let holds_first = session.is_some_and(|session| session.get(1).is_some());
    disc_number.filter(|number| *number >= 2 && !holds_first)
}

/// 8.5 second bullet: 0.60 with tv_unmapped; the episode-length groups' representatives, taken in `order` over `disc`
/// (`in_order`, T43-R3), are suggested from `start` (the session's next unassigned episode, or 1), through
/// `suggest_titles` with a DVD's play-alls by length among all of `groups` (PU-16), the picture rule of the disc's
/// format (`leave_out`, LO-R6), by TMDb's running times when `episodes` (the season's TMDb episodes) are given, else
/// one episode each. A title left out is an episode with no numbers and the sentence `title <n> suggested as not
/// wanted: <reason>` (LO-R7); `suggested: true`; in `season` (None when no season was parsed and no session was found).
/// Episode numbers run on from `start`, skipping the episodes `session` (the season session found for the disc, or
/// None) already assigned, as `suggest` does (8.5 "Suggestions start at the session's next unassigned episode"), so a
/// suggestion never names an episode another disc holds; review confirms every suggestion (0.60, tv_unmapped). A
/// suggestion's name is TMDb's episode name, a two-episode suggestion's names joined with " / ". With no `start`
/// (`first_unknown`, PU-15) every title is an episode with no numbers, and the caller says why. With `extras` (the user
/// keeps them) a title left out that is no repeat of the others (`suggested_as_extras`) is `suggested as an extra` in
/// its sentence, and nothing else changes: the review asks for it as before (KP6-R12).
/// The caller passes the groups to suggest: a play-all group (8.5, OR15: `kind::play_all`, parts of any length) is left
/// out by plan::plan (`without_play_all`) before this is called; a DVD's play-all by length is passed in, and one of
/// episode length is suggested as not wanted unless one free episode fits it by itself (PU-16; a longer one is no
/// candidate, whatever the rule says). Def: T6. Use: T7.
#[allow(clippy::too_many_arguments)]
pub fn unmapped(
    groups: &[Group],
    disc: &Disc,
    order: SuggestOrder,
    season: Option<u32>,
    start: Option<u32>,
    episodes: Option<&TmdbSeason>,
    session: Option<&SeasonSession>,
    extras: bool,
) -> TvPlan {
    let tmdb: &[TmdbEpisode] = match episodes {
        Some(listed) => &listed.episodes,
        None => &[],
    };
    let ordered = in_order(&episode_length_groups(groups), disc, order);
    let play_alls = play_all_by_length(groups, disc.is_dvd);
    let rule = leave_out(disc_format(disc));
    let suggestions = suggest_titles(&ordered, disc, rule, &play_alls, tmdb, start, session);
    let how = if tmdb.is_empty() {
        "one episode each (no TMDb episodes for the season)"
    } else {
        "by TMDb's episode runtimes"
    };
    let order_words = match order {
        SuggestOrder::TitleNumber => "title order",
        SuggestOrder::Source => "source order",
    };
    let count = suggestions.len();
    let mut evidence = vec!["no TheDiscDB episode map: title confidence 0.60 with tv_unmapped (8.5)".to_string()];
    evidence.extend(start.map(|start| {
        format!("episode-length titles suggested from episode {start} in {order_words}: {count}, {how}")
    }));
    if season.is_none() {
        evidence.push("season unknown: review asks for it (8.5)".to_string());
    }
    let as_extras = if extras { suggested_as_extras(disc, &suggestions, &[]) } else { BTreeSet::new() };
    let mut titles = Vec::with_capacity(suggestions.len());
    for Suggested { title, episodes: numbers, left_out } in suggestions {
        if let Some(why) = left_out {
            // LO-R7: an episode role with no numbers, still a suggestion, so review asks for it.
            let what = if as_extras.contains(&title) { "an extra" } else { "not wanted" };
            evidence.push(format!("title {title} suggested as {what}: {}", left_out_words(why)));
            let episode = Episode { season, episodes: Vec::new(), name: None };
            titles.push(EpisodeTitle { title, episode, suggested: true, left_out: true });
            continue;
        }
        let names: Vec<&str> = numbers
            .iter()
            .filter_map(|number| tmdb.iter().find(|episode| episode.episode_number == *number))
            .filter_map(|episode| episode.name.as_deref())
            .filter(|name| !name.trim().is_empty())
            .collect();
        let name = if names.is_empty() { None } else { Some(names.join(" / ")) };
        let episode = Episode { season, episodes: numbers, name };
        evidence.push(match episode.episodes.is_empty() {
            true => format!("title {title} gets its episode number in review"),
            false => format!("title {title} suggested as {}", describe(&episode)),
        });
        titles.push(EpisodeTitle { title, episode, suggested: true, left_out: false });
    }
    TvPlan {
        mapped: false,
        episodes: titles,
        confidence: UNMAPPED_TV_CONFIDENCE,
        reviews: sorted_unique(vec![ReviewReason::TvUnmapped]),
        dropped_play_all: Vec::new(),
        evidence,
    }
}

/// Z4-5: whether `seconds` is within TV_RUNTIME_TOLERANCE of the sum of `minutes` (TMDb's runtimes of the episodes a
/// title is suggested as); None when one is not known, or when no episode is given. A mark on the sheet, and a cost in
/// `suggest_titles`'s choice of the titles to leave out.
pub fn fits(seconds: u32, minutes: &[Option<u32>]) -> Option<bool> {
    if minutes.is_empty() {
        return None;
    }
    let total = minutes.iter().try_fold(0u32, |sum, runtime| runtime.map(|runtime| sum.saturating_add(runtime)))?;
    Some(within(f64::from(seconds), f64::from(total) * 60.0, TV_RUNTIME_TOLERANCE))
}

/// One assigned episode of a season session: the episode number and the disc fingerprint and scan title it was assigned
/// from. Spec 8.5. Def: T6. Use: T6, T7.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AssignedEpisode {
    /// The episode number (the key: one entry per episode).
    pub episode: u32,
    /// The fingerprint of the disc it was assigned from.
    pub fingerprint: String,
    /// The scan title number on that disc.
    pub title: u32,
}

/// A season session (8.5, spec 5's `<tmdb show id>-s<NN>.json`); persistence is phase 2 (RP17). Def: T6. Use: T7, T15.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SeasonSession {
    /// TMDb's show ID (the TV half of a TmdbIdentity).
    pub show_id: i64,
    /// The season number (0 is specials).
    pub season: u32,
    /// Fingerprints of the discs seen, in order.
    pub discs: Vec<String>,
    /// The assigned episodes, one entry per episode, sorted by episode number (`assign` keeps the order). A list of
    /// entries, not a map keyed by the episode number: the session is part of the plan document, which serde reads back
    /// inside buffered content that cannot give an integer map key (the interfaces' "Keyed collections").
    pub assigned: Vec<AssignedEpisode>,
    /// TMDb's episode count for the season; None when TMDb gave none (the session then closes only by `close`).
    pub episode_count: Option<u32>,
    /// Closed when every episode is assigned or the owner closed it (8.5).
    pub closed: bool,
}

impl SeasonSession {
    /// An open session with no disc and no episode assigned. Spec 8.5. Def: T6. Use: T6, T7.
    pub fn new(show_id: i64, season: u32, episode_count: Option<u32>) -> SeasonSession {
        SeasonSession { show_id, season, discs: Vec::new(), assigned: Vec::new(), episode_count, closed: false }
    }

    /// The assignment of `episode`, if any. Spec 8.5. Def: T6. Use: T6.
    pub fn get(&self, episode: u32) -> Option<&AssignedEpisode> {
        self.assigned.iter().find(|entry| entry.episode == episode)
    }

    /// The lowest episode number from 1 that is not assigned. Spec 8.5. Def: T6. Use: T6, T7.
    pub fn next_unassigned(&self) -> u32 {
        (1..=u32::MAX).find(|&episode| self.get(episode).is_none()).unwrap_or(u32::MAX)
    }

    /// `<show_id>-s<NN>.json` (spec 5). Def: T6. Use: phase 2.
    pub fn file_name(&self) -> String {
        format!("{}-s{:02}.json", self.show_id, self.season)
    }
}

/// What `find` found. Spec 8.5. Def: T6. Use: T7.
#[derive(Debug, PartialEq)]
pub enum Found<'a> {
    /// The show's session for the parsed season (open or closed).
    Session(&'a SeasonSession),
    /// Without a parsed season: the show's only open session.
    SingleOpen(&'a SeasonSession),
    /// No session for the show (and parsed season): suggestions start at the first episode; without a parsed season
    /// review asks for it (8.5).
    None,
    /// Without a parsed season, the show has several open sessions: review asks for the season.
    Ambiguous,
}

/// By show ID and the parsed season; without a parsed season the show's single open session; Ambiguous when several are
/// open. With a parsed season the first session of that show and season is returned whether open or closed. Spec 8.5.
/// Def: T6. Use: T7.
pub fn find<'a>(sessions: &'a [SeasonSession], show_id: i64, season: Option<u32>) -> Found<'a> {
    match season {
        Some(season) => sessions
            .iter()
            .find(|session| session.show_id == show_id && session.season == season)
            .map_or(Found::None, Found::Session),
        None => {
            let open: Vec<&SeasonSession> =
                sessions.iter().filter(|session| session.show_id == show_id && !session.closed).collect();
            match open.as_slice() {
                [] => Found::None,
                [only] => Found::SingleOpen(*only),
                _ => Found::Ambiguous,
            }
        }
    }
}

/// `n` episode numbers from the session's next unassigned episode (from 1 without a session), skipping assigned ones.
/// Spec 8.5 "Suggestions start at the session's next unassigned episode". Def: T6. Use: phase 2 (review's Assign titles).
pub fn suggest(session: Option<&SeasonSession>, n: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(n);
    let mut from = Some(session.map_or(1, SeasonSession::next_unassigned));
    while out.len() < n {
        let Some(episode) = from.and_then(|from| free_from(session, from)) else {
            break;
        };
        out.push(episode);
        from = episode.checked_add(1);
    }
    out
}

/// Records the disc and its episodes; `episodes` are (episode number, scan title number) pairs; closes the session when
/// every episode of `episode_count` is assigned. The fingerprint is recorded once; an episode assigned again takes the
/// new disc and title (the owner's latest assignment); a closed session stays closed. Spec 8.5. Def: T6. Use: T7, phase 2.
pub fn assign(session: &mut SeasonSession, fingerprint: &str, episodes: &[(u32, u32)]) {
    if !session.discs.iter().any(|seen| seen == fingerprint) {
        session.discs.push(fingerprint.to_string());
    }
    for &(episode, title) in episodes {
        let entry = AssignedEpisode { episode, fingerprint: fingerprint.to_string(), title };
        // Kept sorted by episode number; an episode assigned again is replaced in place.
        match session.assigned.iter().position(|seen| seen.episode >= episode) {
            Some(index) if session.assigned[index].episode == episode => session.assigned[index] = entry,
            Some(index) => session.assigned.insert(index, entry),
            None => session.assigned.push(entry),
        }
    }
    if let Some(count) = session.episode_count {
        if (1..=count).all(|episode| session.get(episode).is_some()) {
            session.closed = true;
        }
    }
}

/// T42-R4, T42-R5: every session without the disc `fingerprint`, in the order given. The fingerprint leaves `discs` and
/// the entries it assigned leave `assigned`; a session left with no disc and no entry is left out. A session that was
/// closed holding every episode of TMDb's count opens again when it is left short; one closed while short (the owner's
/// close) stays closed. A session that never held the disc is returned as it was. Pure. Def: phase 4 pull request 2.
/// Use: `season::sessions_in_force`, `plan`.
pub fn release(sessions: &[SeasonSession], fingerprint: &str) -> Vec<SeasonSession> {
    let complete = |session: &SeasonSession| {
        session.episode_count.is_some_and(|count| (1..=count).all(|episode| session.get(episode).is_some()))
    };
    sessions
        .iter()
        .filter_map(|session| {
            let held = session.discs.iter().any(|seen| seen == fingerprint)
                || session.assigned.iter().any(|entry| entry.fingerprint == fingerprint);
            if !held {
                return Some(session.clone());
            }
            let was_full_and_closed = session.closed && complete(session);
            let mut released = session.clone();
            released.discs.retain(|seen| seen != fingerprint);
            released.assigned.retain(|entry| entry.fingerprint != fingerprint);
            if released.discs.is_empty() && released.assigned.is_empty() {
                return None;
            }
            if was_full_and_closed {
                released.closed = complete(&released);
            }
            Some(released)
        })
        .collect()
}

/// The owner's close (8.5 "or when the owner closes it"). Def: T6. Use: phase 2.
pub fn close(session: &mut SeasonSession) {
    session.closed = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::{json, Value};

    use crate::disc::disc;
    use crate::lookup::discdb::{match_titles, parse_dischash};
    use crate::lookup::tmdb::parse_tv;
    use crate::plan::fixtures::{
        api_record, disc_of, pinned, CHERNOBYL_1, CHERNOBYL_1_API, CHERNOBYL_2, CHERNOBYL_2_API, DVD, DVD_VIDEO,
        ENG_AC3, ENG_AC3_2CH, FIREFLY_1, FIREFLY_1_API, FIREFLY_2, FIREFLY_2_API,
    };
    use crate::plan::kind::{candidate_filter, groups};
    use crate::robot::parse;
    use crate::settings::Settings;
    use crate::testsupport::{scan_text, tmdb_tv_json};

    /// The groups the planner builds: 8.2's candidate filter at the default settings, then grouping.
    fn planner_groups(scanned: &Disc) -> Vec<Group> {
        groups(scanned, &candidate_filter(scanned, &Settings::default()))
    }

    /// `by_discdb` over a pinned log and its API answer, as the planner calls it.
    fn mapped(log: &str, hash: &str) -> TvPlan {
        let scanned = pinned(log);
        let record = api_record(hash);
        by_discdb(&record, &match_titles(&record, &scanned), &planner_groups(&scanned), scanned.is_dvd).unwrap()
    }

    fn episode_title(title: u32, season: Option<u32>, episodes: &[u32], name: Option<&str>, suggested: bool) -> EpisodeTitle {
        EpisodeTitle {
            title,
            episode: Episode { season, episodes: episodes.to_vec(), name: name.map(str::to_string) },
            suggested,
            left_out: false,
        }
    }

    /// A one-title group with this segment list and duration.
    fn group(title: u32, segments: &[i64], seconds: u32) -> Group {
        let map = segments.iter().map(|segment| segment.to_string()).collect::<Vec<_>>().join(",");
        Group { key: map.clone(), segment_map: map, segments: segments.to_vec(), titles: vec![title], seconds, truncated: false }
    }

    /// The groups of a disc with two play-all titles (4: extras, 5: episodes), in group order.
    fn two_play_all_groups() -> Vec<Group> {
        vec![
            group(0, &[12], 1320),
            group(1, &[13], 1320),
            group(4, &[10, 11], 600),
            group(5, &[12, 13], 2640),
            group(6, &[10], 300),
            group(7, &[11], 300),
        ]
    }

    /// A TheDiscDB record holding only these titles (the API's snake_case keys).
    fn record(titles: Value) -> DiscDbRecord {
        serde_json::from_value(json!({ "titles": titles })).unwrap()
    }

    fn play_all_sentence(title: u32) -> String {
        format!("play-all title {title} dropped (8.5): its segment map is the concatenation of other groups' maps")
    }

    /// A made-up season 2 disc 3 shaped like the-office-2005-s3d3-bluray (RP21: no value is copied from the clone):
    /// number, playlist (attribute 16), segment map (26), duration (9), size (11) and chapters (8).
    const SHOW_TITLES: [(u32, &str, &str, &str, u64, &str); 11] = [
        (0, "00021.mpls", "31", "0:22:10", 4_100_000_000, "5"),
        (1, "00022.mpls", "32", "0:22:40", 4_200_000_000, "5"),
        (2, "00023.mpls", "33", "0:21:55", 4_300_000_000, "5"),
        (3, "00024.mpls", "34", "0:43:20", 8_400_000_000, "5"),
        (4, "00027.mpls", "37,38", "0:25:10", 4_500_000_000, "2"),
        (5, "00026.mpls", "36", "0:28:05", 6_600_000_000, "5"),
        (6, "00025.mpls", "35", "0:22:25", 4_700_000_000, "5"),
        (7, "00031.m2ts", "41", "0:04:10", 800_000_000, "0"),
        (8, "00032.m2ts", "42", "0:05:40", 1_000_000_000, "0"),
        (9, "00033.m2ts", "43", "0:10:15", 1_900_000_000, "0"),
        (10, "00034.m2ts", "44", "0:07:20", 1_400_000_000, "0"),
    ];

    /// TheDiscDB's answer for that made-up disc in the API's shape: fourteen titles in database order (index 4 and the
    /// last two are titles the scan does not list), with the sizes of SHOW_TITLES.
    const SHOW_RECORD: &str = r#"{
  "format": "Blu-Ray",
  "media": {"title": "Example Show", "year": 2001, "type": "Series", "external_ids": {"tmdb": "9001", "imdb": "tt0009001"}},
  "disc": {"index": 8, "name": "Season Two Disc Three", "slug": "season-2-disc-3"},
  "titles": [
    {"index": 0, "source_file": "00021.mpls", "segment_map": "31", "duration": "0:22:10", "size": 4100000000,
     "item": {"title": "Pilot Light", "type": "Episode", "season": "2", "episode": "6"}},
    {"index": 1, "source_file": "00022.mpls", "segment_map": "32", "duration": "0:22:40", "size": 4200000000,
     "item": {"title": "Second Wind", "type": "Episode", "season": "2", "episode": "5"}},
    {"index": 2, "source_file": "00023.mpls", "segment_map": "33", "duration": "0:21:55", "size": 4300000000,
     "item": {"title": "Third Rail", "type": "Episode", "season": "2", "episode": "4"}},
    {"index": 3, "source_file": "00024.mpls", "segment_map": "34", "duration": "0:43:20", "size": 8400000000,
     "item": {"title": "Double Shift", "type": "Episode", "season": "2", "episode": "2-3"}},
    {"index": 4, "source_file": "00020.mpls(1)", "segment_map": "30,39", "duration": "0:00:20", "size": 40000000, "item": null},
    {"index": 5, "source_file": "00027.mpls", "segment_map": "37,38", "duration": "0:25:10", "size": 4500000000,
     "item": {"title": "Double Shift Deleted Scenes", "type": "DeletedScene", "season": "2", "episode": "2-3"}},
    {"index": 6, "source_file": "00026.mpls", "segment_map": "36", "duration": "0:28:05", "size": 6600000000,
     "item": {"title": "Night Watch", "type": "Episode", "season": "2", "episode": "8"}},
    {"index": 7, "source_file": "00025.mpls", "segment_map": "35", "duration": "0:22:25", "size": 4700000000,
     "item": {"title": "Open House", "type": "Episode", "season": "2", "episode": "7"}},
    {"index": 8, "source_file": "00031.m2ts", "segment_map": "41", "duration": "0:04:10", "size": 800000000,
     "item": {"title": "Open House Deleted Scenes", "type": "DeletedScene", "season": "2", "episode": "7"}},
    {"index": 9, "source_file": "00032.m2ts", "segment_map": "42", "duration": "0:05:40", "size": 1000000000,
     "item": {"title": "Pilot Light Deleted Scenes", "type": "DeletedScene", "season": "2", "episode": "6"}},
    {"index": 10, "source_file": "00033.m2ts", "segment_map": "43", "duration": "0:10:15", "size": 1900000000,
     "item": {"title": "Second Wind Deleted Scenes", "type": "DeletedScene", "season": "2", "episode": "5"}},
    {"index": 11, "source_file": "00034.m2ts", "segment_map": "44", "duration": "0:07:20", "size": 1400000000,
     "item": {"title": "Third Rail Deleted Scenes", "type": "DeletedScene", "season": "2", "episode": "4"}},
    {"index": 12, "source_file": "00040.m2ts", "segment_map": "40", "duration": "0:00:50", "size": 250000000, "item": null},
    {"index": 13, "source_file": "00030.m2ts", "segment_map": "29", "duration": "0:00:25", "size": 110000000, "item": null}
  ]
}"#;

    /// The made-up disc's scan: SHOW_TITLES, each with one English stereo audio stream.
    fn show_disc() -> Disc {
        let sizes: Vec<String> = SHOW_TITLES.iter().map(|row| row.4.to_string()).collect();
        let attrs: Vec<Vec<(u32, &str)>> = SHOW_TITLES
            .iter()
            .zip(&sizes)
            .map(|(row, size)| vec![(8, row.5), (9, row.3), (11, size.as_str()), (16, row.1), (26, row.2)])
            .collect();
        let streams: &[(u32, &[(u32, &str)])] = &[(0, ENG_AC3_2CH)];
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            SHOW_TITLES.iter().zip(&attrs).map(|(row, attrs)| (row.0, attrs.as_slice(), streams)).collect();
        let text = scan_text(&[(1, "Blu-ray disc"), (2, "EXAMPLE SHOW S2D3"), (32, "EXAMPLE SHOW S2D3")], &titles);
        disc(&parse(&text)).unwrap()
    }

    /// A made-up disc whose titles are (number, playlist file, DVD title number); each has a video stream.
    fn sourced_disc(rows: &[(u32, Option<&str>, Option<&str>)], height: &str) -> Disc {
        let owned: Vec<Vec<(u32, &str)>> = rows
            .iter()
            .map(|(_, file, dvd)| {
                let mut attrs = vec![(9, "0:43:00")];
                if let Some(file) = file {
                    attrs.push((16, *file));
                }
                if let Some(dvd) = dvd {
                    attrs.push((24, *dvd));
                }
                attrs
            })
            .collect();
        let video: &[(u32, &[(u32, &str)])] = &[(0, &[(1, "Video"), (5, "V_MPEG2"), (19, height)])];
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            rows.iter().zip(&owned).map(|(row, attrs)| (row.0, attrs.as_slice(), video)).collect();
        let cinfo: &[(u32, &str)] = if rows.iter().any(|row| row.1.is_some()) { &[(1, "Blu-ray disc")] } else { &[] };
        disc(&parse(&scan_text(cinfo, &titles))).unwrap()
    }

    /// The first titles of `in_order`'s groups.
    fn firsts(groups: &[&Group]) -> Vec<u32> {
        groups.iter().map(|group| group.titles[0]).collect()
    }

    #[test]
    fn title_number_order_is_by_the_first_title() {
        let scanned = sourced_disc(&[(0, Some("00801.mpls"), None)], "1920x1080");
        let (three, zero, two) = (group(3, &[3], 2600), group(0, &[0], 2600), group(2, &[2], 2600));
        let ordered = in_order(&[&three, &zero, &two], &scanned, SuggestOrder::TitleNumber);
        assert_eq!(firsts(&ordered), [0, 2, 3]);
    }

    #[test]
    fn source_order_on_a_blu_ray_is_by_the_playlists_file_name() {
        let scanned = sourced_disc(
            &[(0, Some("00803.mpls"), None), (1, Some("00801.mpls"), None), (2, Some("00802.mpls"), None)],
            "1920x1080",
        );
        let groups = [group(0, &[0], 2600), group(1, &[1], 2600), group(2, &[2], 2600)];
        let refs: Vec<&Group> = groups.iter().collect();
        assert_eq!(firsts(&in_order(&refs, &scanned, SuggestOrder::Source)), [1, 2, 0]);
    }

    #[test]
    fn source_order_on_a_dvd_is_by_the_dvds_own_title_number() {
        let scanned = sourced_disc(&[(0, None, Some("03")), (1, None, Some("01")), (2, None, Some("02"))], "720x480");
        let groups = [group(0, &[0], 2600), group(1, &[1], 2600), group(2, &[2], 2600)];
        let refs: Vec<&Group> = groups.iter().collect();
        assert_eq!(firsts(&in_order(&refs, &scanned, SuggestOrder::Source)), [1, 2, 0]);
    }

    #[test]
    fn a_title_without_a_source_sorts_after_the_others_by_title_number() {
        let scanned = sourced_disc(
            &[(0, None, None), (1, Some("00802.mpls"), None), (2, None, None), (3, Some("00801.mpls"), None)],
            "1920x1080",
        );
        let groups = [group(0, &[0], 2600), group(1, &[1], 2600), group(2, &[2], 2600), group(3, &[3], 2600)];
        let refs: Vec<&Group> = groups.iter().collect();
        assert_eq!(firsts(&in_order(&refs, &scanned, SuggestOrder::Source)), [3, 1, 0, 2]);
    }

    #[test]
    fn every_format_has_one_order() {
        for format in [DiscFormat::Dvd, DiscFormat::BluRay, DiscFormat::Uhd] {
            assert_eq!(SUGGEST_ORDER.iter().filter(|(of, _)| *of == format).count(), 1);
            assert_eq!(suggest_order(format), SUGGEST_ORDER.iter().find(|(of, _)| *of == format).unwrap().1);
        }
    }

    #[test]
    fn the_format_is_a_dvd_a_uhd_by_its_main_titles_height_or_a_blu_ray() {
        let dvd = sourced_disc(&[(0, None, Some("01"))], "720x480");
        let blu_ray = sourced_disc(&[(0, Some("00801.mpls"), None)], "1920x1080");
        let uhd = sourced_disc(&[(0, Some("00801.mpls"), None)], "3840x2160");
        let formats = [disc_format(&dvd), disc_format(&blu_ray), disc_format(&uhd)];
        assert_eq!(formats, [DiscFormat::Dvd, DiscFormat::BluRay, DiscFormat::Uhd]);
    }

    /// A made-up disc whose title `n` has the given video height in lines (None: no video stream) and scan size in
    /// bytes (None: no size); every title lasts 2600 seconds. Returns it with one group per title, in title order.
    fn shaped(rows: &[(Option<u32>, Option<u64>)]) -> (Disc, Vec<Group>) {
        let sizes: Vec<String> =
            rows.iter().map(|(_, size)| size.map(|size| size.to_string()).unwrap_or_default()).collect();
        let attrs: Vec<Vec<(u32, &str)>> = rows
            .iter()
            .zip(&sizes)
            .map(|((_, size), text)| {
                let mut attrs = vec![(9, "0:43:20")];
                if size.is_some() {
                    attrs.push((11, text.as_str()));
                }
                attrs
            })
            .collect();
        let pictures: Vec<String> = rows
            .iter()
            .map(|(height, _)| height.map(|height| format!("{}x{height}", height / 9 * 16)).unwrap_or_default())
            .collect();
        let video: Vec<Vec<(u32, &str)>> = rows
            .iter()
            .zip(&pictures)
            .map(|((height, _), picture)| match height {
                Some(_) => vec![(1, "Video"), (5, "V_MPEG2"), (19, picture.as_str())],
                None => Vec::new(),
            })
            .collect();
        let streams: Vec<Vec<(u32, &[(u32, &str)])>> =
            video.iter().map(|row| if row.is_empty() { Vec::new() } else { vec![(0, row.as_slice())] }).collect();
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = (0u32..)
            .zip(attrs.iter().zip(&streams))
            .map(|(number, (attrs, streams))| (number, attrs.as_slice(), streams.as_slice()))
            .collect();
        let scanned = disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap();
        let groups = (0u32..).zip(rows).map(|(number, _)| group(number, &[i64::from(number)], 2600)).collect();
        (scanned, groups)
    }

    /// The rows of titles of 1080 lines that run at these rates in megabytes per second.
    fn at_rates(megabytes: &[u64]) -> Vec<(Option<u32>, Option<u64>)> {
        megabytes.iter().map(|rate| (Some(1080), Some(rate * 1_000_000 * 2600))).collect()
    }

    /// Rows of titles with these heights and no size.
    fn heights(lines: &[u32]) -> Vec<(Option<u32>, Option<u64>)> {
        lines.iter().map(|height| (Some(*height), None)).collect()
    }

    /// What `left_out_by_picture` gives for every group of `groups` under `rule`.
    fn left_out(scanned: &Disc, groups: &[Group], rule: LeaveOut) -> Vec<(u32, LeftOut)> {
        let refs: Vec<&Group> = groups.iter().collect();
        left_out_by_picture(&refs, scanned, rule)
    }

    #[test]
    fn height_leaves_out_a_title_lower_than_the_greatest() {
        let (scanned, groups) = shaped(&heights(&[1080, 2160, 2160, 2160]));
        assert_eq!(left_out(&scanned, &groups, LeaveOut::Height), [(0, LeftOut::Picture)]);
    }

    #[test]
    fn height_leaves_out_nothing_when_every_title_has_the_same_height() {
        let (scanned, groups) = shaped(&heights(&[1080; 4]));
        assert!(left_out(&scanned, &groups, LeaveOut::Height).is_empty());
    }

    #[test]
    fn height_keeps_the_one_greatest_and_leaves_out_the_others() {
        let (scanned, groups) = shaped(&heights(&[1080, 1080, 2160, 1080]));
        let marked = left_out(&scanned, &groups, LeaveOut::Height);
        assert_eq!(marked, [(0, LeftOut::Picture), (1, LeftOut::Picture), (3, LeftOut::Picture)]);
    }

    #[test]
    fn rate_leaves_out_a_title_below_half_the_median() {
        let (scanned, groups) = shaped(&at_rates(&[2, 10, 11, 12]));
        assert_eq!(left_out(&scanned, &groups, LeaveOut::Rate), [(0, LeftOut::Rate)]);
    }

    #[test]
    fn rate_leaves_a_title_at_or_above_half_the_median() {
        let (scanned, groups) = shaped(&at_rates(&[6, 10, 11, 12]));
        assert!(left_out(&scanned, &groups, LeaveOut::Rate).is_empty());
        // Exactly half of the median (5 of 10) is not below it.
        let (scanned, groups) = shaped(&at_rates(&[5, 10, 10, 10]));
        assert!(left_out(&scanned, &groups, LeaveOut::Rate).is_empty());
    }

    #[test]
    fn the_median_of_two_titles_is_their_mean() {
        let (scanned, groups) = shaped(&at_rates(&[2, 12]));
        assert_eq!(left_out(&scanned, &groups, LeaveOut::Rate), [(0, LeftOut::Rate)]);
        let (scanned, groups) = shaped(&at_rates(&[4, 12]));
        assert!(left_out(&scanned, &groups, LeaveOut::Rate).is_empty());
    }

    #[test]
    fn the_median_of_an_odd_count_is_the_middle_rate() {
        let (scanned, groups) = shaped(&at_rates(&[4, 10, 100]));
        assert_eq!(left_out(&scanned, &groups, LeaveOut::Rate), [(0, LeftOut::Rate)]);
    }

    #[test]
    fn a_title_without_a_size_or_a_height_is_never_left_out_by_the_form_that_needs_it() {
        let mut rows = at_rates(&[10, 10, 10]);
        rows.push((Some(1080), None));
        let (scanned, groups) = shaped(&rows);
        assert!(left_out(&scanned, &groups, LeaveOut::Rate).is_empty());
        let (scanned, groups) = shaped(&[(Some(2160), None), (Some(2160), None), (None, None)]);
        assert!(left_out(&scanned, &groups, LeaveOut::Height).is_empty());
    }

    #[test]
    fn a_group_without_a_length_is_never_left_out_by_rate() {
        let (scanned, mut groups) = shaped(&at_rates(&[10, 10, 10, 1]));
        groups[3].seconds = 0;
        assert!(left_out(&scanned, &groups, LeaveOut::Rate).is_empty());
    }

    #[test]
    fn height_or_rate_leaves_out_a_title_either_one_marks_and_names_both_as_the_picture() {
        // Title 0 is low by picture and by rate, title 1 only by rate, title 2 only by picture.
        let rows = [
            (Some(1080), Some(1_000_000 * 2600)),
            (Some(2160), Some(2_000_000 * 2600)),
            (Some(1080), Some(40_000_000 * 2600)),
            (Some(2160), Some(40_000_000 * 2600)),
            (Some(2160), Some(40_000_000 * 2600)),
        ];
        let (scanned, groups) = shaped(&rows);
        assert_eq!(
            left_out(&scanned, &groups, LeaveOut::HeightOrRate),
            [(0, LeftOut::Picture), (1, LeftOut::Rate), (2, LeftOut::Picture)]
        );
    }

    #[test]
    fn no_form_leaves_out_every_title() {
        // One title is greatest by picture but slow, the others fast but lower: together they would mark all.
        let rows = [
            (Some(2160), Some(1_000_000 * 2600)),
            (Some(1080), Some(40_000_000 * 2600)),
            (Some(1080), Some(40_000_000 * 2600)),
        ];
        let (scanned, groups) = shaped(&rows);
        for rule in [LeaveOut::Height, LeaveOut::Rate, LeaveOut::HeightOrRate] {
            assert!(left_out(&scanned, &groups, rule).len() < groups.len(), "{rule:?}");
        }
        assert!(left_out(&scanned, &groups, LeaveOut::HeightOrRate).is_empty());
        // One real episode with three features: the episode stays.
        let (scanned, groups) = shaped(&heights(&[1080, 2160, 1080, 1080]));
        assert!(!left_out(&scanned, &groups, LeaveOut::Height).iter().any(|(title, _)| *title == 1));
    }

    #[test]
    fn the_form_none_leaves_out_nothing() {
        let (scanned, groups) = shaped(&[(Some(1080), Some(1)), (Some(2160), Some(1_000_000 * 2600))]);
        assert!(left_out(&scanned, &groups, LeaveOut::None).is_empty());
    }

    #[test]
    fn a_group_is_read_by_its_first_title_and_the_results_follow_the_order_of_the_groups() {
        let (scanned, groups) = shaped(&heights(&[1080, 2160, 1080]));
        let refs = [&groups[2], &groups[1], &groups[0]];
        let marked = left_out_by_picture(&refs, &scanned, LeaveOut::Height);
        assert_eq!(marked, [(2, LeftOut::Picture), (0, LeftOut::Picture)]);
        let none: [&Group; 0] = [];
        assert!(left_out_by_picture(&none, &scanned, LeaveOut::HeightOrRate).is_empty());
    }

    #[test]
    fn every_format_has_one_form_of_the_picture_rule() {
        for format in [DiscFormat::Dvd, DiscFormat::BluRay, DiscFormat::Uhd] {
            assert_eq!(LEAVE_OUT.iter().filter(|(of, _)| *of == format).count(), 1);
            assert_eq!(leave_out(format), LEAVE_OUT.iter().find(|(of, _)| *of == format).unwrap().1);
        }
    }

    fn entry(episode: u32, fingerprint: &str, title: u32) -> AssignedEpisode {
        AssignedEpisode { episode, fingerprint: fingerprint.to_string(), title }
    }

    /// A session of show 7, season 1 with these (episode, fingerprint) entries, its discs in first-seen order.
    fn session_of(count: Option<u32>, closed: bool, entries: &[(u32, &str)]) -> SeasonSession {
        let mut session = SeasonSession::new(7, 1, count);
        for &(episode, fingerprint) in entries {
            assign(&mut session, fingerprint, &[(episode, episode)]);
        }
        session.closed = closed;
        session
    }

    #[test]
    fn release_takes_a_discs_entries_and_its_fingerprint_from_every_session() {
        let mut other_show = session_of(None, false, &[(1, "disc-one"), (2, "disc-two")]);
        other_show.show_id = 8;
        let sessions = [session_of(None, false, &[(1, "disc-one"), (2, "disc-two"), (3, "disc-one")]), other_show];
        let released = release(&sessions, "disc-one");
        assert_eq!(released.len(), 2);
        for session in &released {
            assert_eq!(session.discs, vec!["disc-two".to_string()]);
            assert_eq!(session.assigned, vec![entry(2, "disc-two", 2)]);
        }
        assert_eq!((released[0].show_id, released[1].show_id), (7, 8));
    }

    #[test]
    fn release_leaves_out_a_session_no_disc_is_left_in() {
        let sessions = [session_of(None, false, &[(1, "disc-one")]), session_of(None, false, &[(1, "disc-two")])];
        let released = release(&sessions, "disc-one");
        assert_eq!(released, vec![sessions[1].clone()]);
        assert_eq!(release(&released, "disc-two"), Vec::<SeasonSession>::new());
    }

    #[test]
    fn release_opens_a_session_that_was_full_and_leaves_one_closed_while_short_closed() {
        let full = session_of(Some(4), true, &[(1, "disc-one"), (2, "disc-one"), (3, "disc-two"), (4, "disc-two")]);
        assert!(full.closed);
        let opened = release(&[full], "disc-one");
        assert_eq!(opened.len(), 1);
        assert!(!opened[0].closed);
        assert_eq!(opened[0].assigned.len(), 2);
        let short = session_of(Some(4), true, &[(1, "disc-one"), (2, "disc-two")]);
        let kept = release(&[short], "disc-one");
        assert_eq!(kept.len(), 1);
        assert!(kept[0].closed);
    }

    #[test]
    fn release_of_a_disc_no_session_holds_changes_nothing() {
        let empty = SeasonSession::new(9, 2, Some(6));
        let sessions = [session_of(Some(2), true, &[(1, "disc-one"), (2, "disc-one")]), empty];
        assert_eq!(release(&sessions, "disc-three"), sessions.to_vec());
    }

    #[test]
    fn episode_numbers_read_one_number_with_or_without_leading_zeros() {
        assert_eq!(parse_episode_numbers("4"), vec![4]);
        assert_eq!(parse_episode_numbers("01"), vec![1]);
        assert_eq!(parse_episode_numbers(" 16 "), vec![16]);
        assert_eq!(parse_episode_numbers("0"), vec![0]);
    }

    #[test]
    fn episode_numbers_read_a_range_as_every_episode_in_it() {
        assert_eq!(parse_episode_numbers("12-13"), vec![12, 13]);
        assert_eq!(parse_episode_numbers("1-3"), vec![1, 2, 3]);
        assert_eq!(parse_episode_numbers("07 - 08"), vec![7, 8]);
        assert_eq!(parse_episode_numbers("5-5"), vec![5]);
        assert_eq!(parse_episode_numbers("1-100").len(), 100);
    }

    #[test]
    fn episode_numbers_are_empty_for_anything_else() {
        for text in ["", " ", "E4", "4a", "13-12", "12-", "-12", "12-13-14", "1-101", "4294967296", "1.5"] {
            assert_eq!(parse_episode_numbers(text), Vec::<u32>::new(), "{text:?}");
        }
    }

    #[test]
    fn chernobyl_disc_1_maps_three_episodes_and_drops_its_play_all_title() {
        assert_eq!(
            mapped(CHERNOBYL_1, CHERNOBYL_1_API),
            TvPlan {
                mapped: true,
                episodes: vec![
                    episode_title(1, Some(1), &[1], Some("1.23.45"), false),
                    episode_title(7, Some(1), &[3], Some("Open Wide O Earth"), false),
                    episode_title(8, Some(1), &[2], Some("Please Remain Calm"), false),
                ],
                confidence: 0.98,
                reviews: vec![],
                dropped_play_all: vec![6],
                evidence: vec![
                    "TheDiscDB maps title 1 to S01E01 \"1.23.45\"".to_string(),
                    "TheDiscDB maps title 7 to S01E03 \"Open Wide O Earth\"".to_string(),
                    "TheDiscDB maps title 8 to S01E02 \"Please Remain Calm\"".to_string(),
                    play_all_sentence(6),
                ],
            }
        );
        assert_eq!(MAPPED_TV_CONFIDENCE, 0.98);
    }

    #[test]
    fn chernobyl_disc_2_maps_episodes_4_and_5_and_drops_its_play_all_title() {
        assert_eq!(
            mapped(CHERNOBYL_2, CHERNOBYL_2_API),
            TvPlan {
                mapped: true,
                episodes: vec![
                    episode_title(6, Some(1), &[4], Some("The Happiness of All Mankind"), false),
                    episode_title(8, Some(1), &[5], Some("Vichnaya Pamyat"), false),
                ],
                confidence: MAPPED_TV_CONFIDENCE,
                reviews: vec![],
                dropped_play_all: vec![7],
                evidence: vec![
                    "TheDiscDB maps title 6 to S01E04 \"The Happiness of All Mankind\"".to_string(),
                    "TheDiscDB maps title 8 to S01E05 \"Vichnaya Pamyat\"".to_string(),
                    play_all_sentence(7),
                ],
            }
        );
    }

    #[test]
    fn firefly_disc_1_maps_its_episodes_by_dvd_title_number_and_the_long_pilot_stays_one_episode() {
        let scanned = pinned(FIREFLY_1);
        assert!(scanned.is_dvd);
        assert_eq!(scanned.title(0).unwrap().seconds, Some(5186), "Serenity runs 1:26:26, twice an episode");
        assert_eq!(
            mapped(FIREFLY_1, FIREFLY_1_API),
            TvPlan {
                mapped: true,
                episodes: vec![
                    episode_title(0, Some(1), &[1], Some("Serenity"), false),
                    episode_title(1, Some(1), &[2], Some("The Train Job"), false),
                    episode_title(2, Some(1), &[3], Some("Bushwhacked"), false),
                ],
                confidence: MAPPED_TV_CONFIDENCE,
                reviews: vec![],
                dropped_play_all: vec![],
                evidence: vec![
                    "TheDiscDB maps title 0 to S01E01 \"Serenity\"".to_string(),
                    "TheDiscDB maps title 1 to S01E02 \"The Train Job\"".to_string(),
                    "TheDiscDB maps title 2 to S01E03 \"Bushwhacked\"".to_string(),
                ],
            }
        );
    }

    #[test]
    fn firefly_disc_2_maps_title_5_to_episode_7() {
        // TheDiscDB writes attribute 24 in source_file on a DVD: "11" is scan title 5. Titles 0 and 2 share the segment
        // map 1-5,6-9,10-14,15 and last 0:43:51 and 0:43:49, so only attribute 24 tells them apart (Review Focus 1).
        let plan = mapped(FIREFLY_2, FIREFLY_2_API);
        assert_eq!(
            plan.episodes,
            vec![
                episode_title(0, Some(1), &[4], Some("Shindig"), false),
                episode_title(1, Some(1), &[5], Some("Safe"), false),
                episode_title(2, Some(1), &[6], Some("Our Mrs. Reynolds"), false),
                episode_title(5, Some(1), &[7], Some("Jaynestown"), false),
            ]
        );
        assert!(plan.mapped);
        assert_eq!(plan.confidence, MAPPED_TV_CONFIDENCE);
        assert!(plan.reviews.is_empty());
        assert_eq!(plan.dropped_play_all, Vec::<u32>::new());
        assert_eq!(plan.evidence.last().unwrap(), "TheDiscDB maps title 5 to S01E07 \"Jaynestown\"");
    }

    #[test]
    fn a_multi_episode_title_and_deleted_scenes_map_as_thediscdb_describes_them() {
        let scanned = show_disc();
        let record = parse_dischash(SHOW_RECORD, "show.json").unwrap().unwrap();
        let matches = match_titles(&record, &scanned);
        assert_eq!(
            matches,
            BTreeMap::from([(0, 0), (1, 1), (2, 2), (3, 3), (5, 4), (6, 5), (7, 6), (8, 7), (9, 8), (10, 9), (11, 10)])
        );
        let plan = by_discdb(&record, &matches, &planner_groups(&scanned), scanned.is_dvd).unwrap();
        assert_eq!(
            plan.episodes,
            vec![
                episode_title(0, Some(2), &[6], Some("Pilot Light"), false),
                episode_title(1, Some(2), &[5], Some("Second Wind"), false),
                episode_title(2, Some(2), &[4], Some("Third Rail"), false),
                episode_title(3, Some(2), &[2, 3], Some("Double Shift"), false),
                episode_title(5, Some(2), &[8], Some("Night Watch"), false),
                episode_title(6, Some(2), &[7], Some("Open House"), false),
            ]
        );
        assert_eq!(plan.confidence, MAPPED_TV_CONFIDENCE);
        assert!(plan.reviews.is_empty());
        assert_eq!(plan.dropped_play_all, Vec::<u32>::new());
        assert_eq!(plan.evidence[3], "TheDiscDB maps title 3 to S02E02-E03 \"Double Shift\"");
    }

    #[test]
    fn a_play_all_title_is_dropped_even_when_thediscdb_labels_it_an_episode() {
        let record = record(json!([
            {"index": 0, "item": {"title": "First", "type": "Episode", "season": "1", "episode": "1"}},
            {"index": 1, "item": {"title": "Second", "type": "Episode", "season": "1", "episode": "2"}},
            {"index": 2, "item": {"title": "Third", "type": "Episode", "season": "1", "episode": "3"}},
            {"index": 3, "item": {"title": "Play All", "type": "Episode", "season": "1", "episode": "1-3"}}
        ]));
        let matches = BTreeMap::from([(0, 0), (1, 1), (2, 2), (3, 3)]);
        let groups = vec![group(0, &[10], 1320), group(1, &[11], 1320), group(2, &[12], 1320), group(3, &[10, 11, 12], 3960)];
        let plan = by_discdb(&record, &matches, &groups, false).unwrap();
        assert_eq!(
            plan.episodes,
            vec![
                episode_title(0, Some(1), &[1], Some("First"), false),
                episode_title(1, Some(1), &[2], Some("Second"), false),
                episode_title(2, Some(1), &[3], Some("Third"), false),
            ]
        );
        assert_eq!(plan.dropped_play_all, vec![3]);
        assert_eq!(plan.evidence.last().unwrap(), &play_all_sentence(3));
    }

    #[test]
    fn every_play_all_title_is_dropped() {
        // An extras play-all (title 4, segments 10 and 11) comes first in group order; the episodes play-all (title 5,
        // segments 12 and 13), which TheDiscDB labels E03-E04, is found once the first is left out.
        let record = record(json!([
            {"index": 0, "item": {"title": "Third", "type": "Episode", "season": "1", "episode": "3"}},
            {"index": 1, "item": {"title": "Fourth", "type": "Episode", "season": "1", "episode": "4"}},
            {"index": 2, "item": {"title": "Play All", "type": "Episode", "season": "1", "episode": "3-4"}}
        ]));
        let groups = two_play_all_groups();
        let plan = by_discdb(&record, &BTreeMap::from([(0, 0), (1, 1), (2, 5)]), &groups, false).unwrap();
        assert_eq!(plan.episodes.iter().map(|e| e.title).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(plan.dropped_play_all, vec![4, 5]);
    }

    #[test]
    fn without_play_all_returns_the_groups_that_remain_and_the_dropped_titles() {
        // Titles 4 and 5 are play-all shaped, found one after the other.
        let groups = two_play_all_groups();
        assert_eq!(
            without_play_all(&groups, false),
            (vec![group(0, &[12], 1320), group(1, &[13], 1320), group(6, &[10], 300), group(7, &[11], 300)], vec![4, 5])
        );
        assert_eq!(without_play_all(&groups, true), (groups.clone(), vec![]), "a DVD never drops");
        let plain = vec![group(0, &[1], 1320), group(1, &[2], 1320)];
        assert_eq!(without_play_all(&plain, false), (plain.clone(), vec![]));
    }

    #[test]
    fn on_a_dvd_no_title_is_dropped_as_play_all() {
        let record = record(json!([
            {"index": 0, "source_file": "01", "item": {"title": "First", "type": "Episode", "season": "1", "episode": "1"}},
            {"index": 1, "source_file": "02", "item": {"title": "Second", "type": "Episode", "season": "1", "episode": "2"}},
            {"index": 2, "source_file": "03", "item": {"title": "Third", "type": "Episode", "season": "1", "episode": "3"}}
        ]));
        let matches = BTreeMap::from([(0, 0), (1, 1), (2, 2)]);
        // A DVD's segments restart at 1 in every title, so title 2's "1,2" only looks like titles 0 and 1 played in turn.
        let groups = vec![group(0, &[1], 1320), group(1, &[2], 1320), group(2, &[1, 2], 2640)];
        let dvd = by_discdb(&record, &matches, &groups, true).unwrap();
        assert_eq!(dvd.episodes.len(), 3);
        assert_eq!(dvd.dropped_play_all, Vec::<u32>::new());
        // On a Blu-ray the same groups make title 2 play-all shaped; it is dropped when its Episode item names only
        // episodes the other titles map (here E01-E02), and kept when it names one they do not (E03 above).
        let play_all = record_with_play_all("1-2");
        let blu_ray = by_discdb(&play_all, &matches, &groups, false).unwrap();
        assert_eq!(blu_ray.episodes.iter().map(|e| e.title).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(blu_ray.dropped_play_all, vec![2]);
        assert_eq!(by_discdb(&play_all, &matches, &groups, true).unwrap().episodes.len(), 3);
        let kept = by_discdb(&record, &matches, &groups, false).unwrap();
        assert_eq!(kept.episodes.iter().map(|e| e.title).collect::<Vec<_>>(), vec![0, 1, 2]);
        assert_eq!(kept.dropped_play_all, Vec::<u32>::new());
    }

    /// The record of `on_a_dvd_no_title_is_dropped_as_play_all` with title 2 labelled as these episodes of season 1.
    fn record_with_play_all(episodes: &str) -> DiscDbRecord {
        record(json!([
            {"index": 0, "source_file": "01", "item": {"title": "First", "type": "Episode", "season": "1", "episode": "1"}},
            {"index": 1, "source_file": "02", "item": {"title": "Second", "type": "Episode", "season": "1", "episode": "2"}},
            {"index": 2, "source_file": "03", "item": {"title": "Both", "type": "Episode", "season": "1", "episode": episodes}}
        ]))
    }

    #[test]
    fn a_multi_clip_episode_playlist_whose_clips_carry_no_item_is_kept() {
        // Title 0 (00800.mpls, clips 20 and 21) is TheDiscDB's S01E01-E02 and title 1 (00801.mpls, clip 22) its S01E03;
        // titles 2 and 3 are the clips 00020.m2ts and 00021.m2ts, which MakeMKV lists too and TheDiscDB describes with no
        // item. Title 0 is play-all shaped (its segments are groups 2 and 3 in turn), but no other Episode item maps E01
        // or E02, so it is the episode and is kept; the clips carry no item and are not episodes.
        let opening = record(json!([
            {"index": 0, "item": {"title": "Opening", "type": "Episode", "season": "1", "episode": "1-2"}},
            {"index": 1, "item": {"title": "Third", "type": "Episode", "season": "1", "episode": "3"}},
            {"index": 2, "item": null},
            {"index": 3, "item": null}
        ]));
        let matches = BTreeMap::from([(0, 0), (1, 1), (2, 2), (3, 3)]);
        let groups = vec![group(0, &[20, 21], 2640), group(1, &[22], 1320), group(2, &[20], 1300), group(3, &[21], 1340)];
        let plan = by_discdb(&opening, &matches, &groups, false).unwrap();
        assert_eq!(
            plan.episodes,
            vec![
                episode_title(0, Some(1), &[1, 2], Some("Opening"), false),
                episode_title(1, Some(1), &[3], Some("Third"), false),
            ]
        );
        assert_eq!(plan.dropped_play_all, Vec::<u32>::new());
        assert_eq!((plan.confidence, plan.reviews.clone()), (MAPPED_TV_CONFIDENCE, vec![]));
        assert_eq!(
            plan.evidence.last().unwrap(),
            "title 0 is play-all shaped but kept: its Episode item names an episode no other title maps"
        );
        // One episode split across two clips is kept the same way.
        let split = record(json!([
            {"index": 0, "item": {"title": "Long One", "type": "Episode", "season": "1", "episode": "1"}},
            {"index": 1, "item": {"title": "Third", "type": "Episode", "season": "1", "episode": "3"}},
            {"index": 2, "item": null},
            {"index": 3, "item": null}
        ]));
        let plan = by_discdb(&split, &matches, &groups, false).unwrap();
        assert_eq!(plan.episodes.iter().map(|e| e.title).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(plan.dropped_play_all, Vec::<u32>::new());
    }

    #[test]
    fn of_two_play_all_titles_the_one_whose_episodes_another_kept_title_maps_is_dropped() {
        // Title 0 (clips 20, 21) is E01-E02 and title 4 (clips 20, 21, 22) E01-E03 beside title 1 (clip 22, E03): title 0
        // is kept (no other title maps E01 or E02), and then title 4's episodes are all mapped, so it is dropped.
        let record = record(json!([
            {"index": 0, "item": {"title": "Opening", "type": "Episode", "season": "1", "episode": "1-2"}},
            {"index": 1, "item": {"title": "Third", "type": "Episode", "season": "1", "episode": "3"}},
            {"index": 2, "item": null},
            {"index": 3, "item": null},
            {"index": 4, "item": {"title": "Play All", "type": "Episode", "season": "1", "episode": "1-3"}}
        ]));
        let matches = BTreeMap::from([(0, 0), (1, 1), (2, 2), (3, 3), (4, 4)]);
        let groups = vec![
            group(0, &[20, 21], 2640),
            group(1, &[22], 1320),
            group(2, &[20], 1300),
            group(3, &[21], 1340),
            group(4, &[20, 21, 22], 3960),
        ];
        let plan = by_discdb(&record, &matches, &groups, false).unwrap();
        assert_eq!(plan.episodes.iter().map(|e| e.title).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(plan.dropped_play_all, vec![4]);
    }

    #[test]
    fn an_episode_item_without_a_season_leaves_the_season_unknown() {
        let record = record(json!([{"index": 0, "item": {"title": " Fifth ", "type": "Episode", "episode": "5"}}]));
        let plan = by_discdb(&record, &BTreeMap::from([(0, 4)]), &[], false).unwrap();
        assert_eq!(plan.episodes, vec![episode_title(4, None, &[5], Some("Fifth"), false)]);
        assert_eq!(plan.evidence, vec!["TheDiscDB maps title 4 to E05 (season unknown) \"Fifth\"".to_string()]);
        let not_a_number = record_with_season("one");
        let plan = by_discdb(&not_a_number, &BTreeMap::from([(0, 4)]), &[], false).unwrap();
        assert_eq!(plan.episodes[0].episode.season, None);
        let specials = record_with_season("00");
        let plan = by_discdb(&specials, &BTreeMap::from([(0, 4)]), &[], false).unwrap();
        assert_eq!(plan.episodes[0].episode.season, Some(0));
    }

    fn record_with_season(season: &str) -> DiscDbRecord {
        record(json!([{"index": 0, "item": {"title": "Fifth", "type": "Episode", "season": season, "episode": "5"}}]))
    }

    #[test]
    fn an_episode_item_without_an_episode_number_leaves_the_disc_unmapped() {
        // Title 0 is an episode TheDiscDB cannot number: filing Pilot at 0.98 in Direct mode would leave it off the job
        // (8.8 "Limits of D1"), so the disc is left to the unmapped plan (D1), as with an unmatched Episode item.
        let record = record(json!([
            {"index": 0, "item": {"title": "Making Of", "type": "Episode", "season": "1"}},
            {"index": 1, "item": {"title": "Pilot", "type": "Episode", "season": "1", "episode": "1"}}
        ]));
        assert_eq!(by_discdb(&record, &BTreeMap::from([(0, 0), (1, 1)]), &[], false), None);
        let numbered = record_with_season("1");
        assert!(by_discdb(&numbered, &BTreeMap::from([(0, 0)]), &[], false).is_some());
    }

    #[test]
    fn a_record_without_a_reconciled_episode_item_maps_nothing() {
        let unmatched = record(json!([
            {"index": 0, "item": {"title": "Pilot", "type": "Episode", "season": "1", "episode": "1"}},
            {"index": 1, "item": {"title": "The Film", "type": "MainMovie"}},
            {"index": 2, "item": {"title": "Gag Reel", "type": "Extra"}},
            {"index": 3}
        ]));
        // The episode item matches no scan title.
        assert_eq!(by_discdb(&unmatched, &BTreeMap::new(), &[], false), None);
        // No Episode item at all: a main movie, an extra and an undescribed title, all reconciled.
        let no_episode = record(json!([
            {"index": 1, "item": {"title": "The Film", "type": "MainMovie"}},
            {"index": 2, "item": {"title": "Gag Reel", "type": "Extra"}},
            {"index": 3}
        ]));
        assert_eq!(by_discdb(&no_episode, &BTreeMap::from([(1, 0), (2, 1), (3, 2)]), &[], false), None);
        // Only a play-all title is labelled an episode, and its item names no episode number: it is dropped, and nothing
        // is mapped.
        let only_play_all =
            record(json!([{"index": 0, "item": {"title": "Play All", "type": "Episode", "season": "1", "episode": ""}}]));
        let groups = vec![group(0, &[10, 11], 2640), group(1, &[10], 1320), group(2, &[11], 1320)];
        assert_eq!(by_discdb(&only_play_all, &BTreeMap::from([(0, 0)]), &groups, false), None);
        // Naming E01-E02, which no other title maps, the same play-all-shaped title is the episode and is kept.
        let numbered =
            record(json!([{"index": 0, "item": {"title": "Play All", "type": "Episode", "season": "1", "episode": "1-2"}}]));
        let kept = by_discdb(&numbered, &BTreeMap::from([(0, 0)]), &groups, false).unwrap();
        assert_eq!(kept.episodes, vec![episode_title(0, Some(1), &[1, 2], Some("Play All"), false)]);
        assert_eq!(kept.dropped_play_all, Vec::<u32>::new());
    }

    #[test]
    fn an_episode_item_that_matches_no_scan_title_leaves_the_disc_unmapped() {
        // TheDiscDB describes three episodes and the scan shows two of them. Mapping the two at 0.98 would file the disc in
        // Direct mode without the third (8.8 "Limits of D1"), so the disc is left to the unmapped plan (D1), as 8.3 rule 1
        // needs every MainMovie to reconcile (Open point 4).
        let record = record(json!([
            {"index": 0, "item": {"title": "First", "type": "Episode", "season": "1", "episode": "1"}},
            {"index": 1, "item": {"title": "Second", "type": "Episode", "season": "1", "episode": "2"}},
            {"index": 2, "item": {"title": "Third", "type": "Episode", "season": "1", "episode": "3"}}
        ]));
        assert_eq!(by_discdb(&record, &BTreeMap::from([(0, 0), (1, 1)]), &[], false), None);
        let every = by_discdb(&record, &BTreeMap::from([(0, 0), (1, 1), (2, 2)]), &[], false).unwrap();
        assert_eq!(every.episodes.iter().map(|e| e.title).collect::<Vec<_>>(), vec![0, 1, 2]);
    }

    fn tmdb_episode(episode_number: u32, runtime: Option<u32>) -> TmdbEpisode {
        TmdbEpisode { episode_number, name: None, runtime }
    }

    #[test]
    fn a_double_length_title_takes_two_episodes() {
        let groups = [group(1, &[1], 1320), group(2, &[2], 2640), group(3, &[3], 1300)];
        let refs: Vec<&Group> = groups.iter().collect();
        let episodes = [1, 2, 3, 4].map(|number| tmdb_episode(number, Some(22)));
        assert_eq!(suggest_by_runtime(&refs, &episodes, 1, None), vec![(1, vec![1]), (2, vec![2, 3]), (3, vec![4])]);
    }

    #[test]
    fn a_long_title_whose_own_episode_runtime_matches_takes_one_episode() {
        // A pilot running 1:26:26 (Firefly's Serenity) against an episode runtime of 86 minutes, then two 44-minute
        // episodes: the pilot is one episode, not the 130 minutes of episodes 1 and 2.
        let groups = [group(0, &[1], 5186), group(1, &[2], 2554), group(2, &[3], 2627)];
        let refs: Vec<&Group> = groups.iter().collect();
        let episodes = [tmdb_episode(1, Some(86)), tmdb_episode(2, Some(44)), tmdb_episode(3, Some(44))];
        assert_eq!(suggest_by_runtime(&refs, &episodes, 1, None), vec![(0, vec![1]), (1, vec![2]), (2, vec![3])]);
    }

    #[test]
    fn two_episodes_are_taken_only_within_15_percent_of_their_sum() {
        // Twenty-minute episodes: two together last 2400 s, and 15% of that is 360 s.
        let groups = [group(0, &[1], 2700), group(1, &[2], 2800)];
        let refs: Vec<&Group> = groups.iter().collect();
        let episodes = [1, 2, 3, 4].map(|number| tmdb_episode(number, Some(20)));
        assert_eq!(suggest_by_runtime(&refs, &episodes, 1, None), vec![(0, vec![1, 2]), (1, vec![3])]);
    }

    #[test]
    fn a_title_within_15_percent_of_one_episode_takes_one_even_when_two_also_fit() {
        // A 40-minute episode followed by a 2-minute one: 2450 s is within 15% of both 2400 s and 2520 s.
        let groups = [group(0, &[1], 2450)];
        let refs: Vec<&Group> = groups.iter().collect();
        let episodes = [tmdb_episode(1, Some(40)), tmdb_episode(2, Some(2))];
        assert_eq!(suggest_by_runtime(&refs, &episodes, 1, None), vec![(0, vec![1])]);
    }

    #[test]
    fn an_episode_without_a_runtime_takes_one_title() {
        let groups = [group(1, &[1], 2640), group(2, &[2], 1320), group(3, &[3], 2640), group(4, &[4], 2640)];
        let refs: Vec<&Group> = groups.iter().collect();
        // Episode 2 has no runtime, and TMDb lists no episode 6.
        let episodes = [
            tmdb_episode(1, Some(22)),
            tmdb_episode(2, None),
            tmdb_episode(3, Some(22)),
            tmdb_episode(4, Some(22)),
            tmdb_episode(5, Some(22)),
        ];
        assert_eq!(
            suggest_by_runtime(&refs, &episodes, 1, None),
            vec![(1, vec![1]), (2, vec![2]), (3, vec![3, 4]), (4, vec![5])]
        );
    }

    #[test]
    fn suggestions_follow_the_order_given() {
        let (two, zero, one) = (group(2, &[2], 1320), group(0, &[0], 1320), group(1, &[1], 1320));
        assert_eq!(
            suggest_by_runtime(&[&two, &zero, &one], &[], 5, None),
            vec![(2, vec![5]), (0, vec![6]), (1, vec![7])]
        );
    }

    /// A made-up Blu-ray whose titles 0, 1 and 2 play from 00803, 00801 and 00802.mpls.
    fn shuffled_blu_ray() -> Disc {
        sourced_disc(
            &[(0, Some("00803.mpls"), None), (1, Some("00801.mpls"), None), (2, Some("00802.mpls"), None)],
            "1920x1080",
        )
    }

    /// A season TMDb lists with `count` episodes of `minutes` each.
    fn season_of(count: u32, minutes: u32) -> TmdbSeason {
        let episodes = (1..=count).map(|number| tmdb_episode(number, Some(minutes))).collect();
        TmdbSeason { season_number: 1, episode_count: Some(count), episodes }
    }

    /// The (title, episodes) pairs of a plan's suggestions, in the plan's order.
    fn pairs(plan: &TvPlan) -> Vec<(u32, Vec<u32>)> {
        plan.episodes.iter().map(|item| (item.title, item.episode.episodes.clone())).collect()
    }

    /// `unmapped` in title order, which reads nothing of the disc.
    fn by_number(
        groups: &[Group],
        season: Option<u32>,
        start: u32,
        episodes: Option<&TmdbSeason>,
        session: Option<&SeasonSession>,
    ) -> TvPlan {
        unmapped(groups, &shuffled_blu_ray(), SuggestOrder::TitleNumber, season, Some(start), episodes, session, false)
    }

    #[test]
    fn unmapped_suggests_in_the_order_it_is_told() {
        let scanned = shuffled_blu_ray();
        let groups = vec![group(0, &[0], 2640), group(1, &[1], 2640), group(2, &[2], 2640)];
        let season = season_of(3, 44);
        let source = unmapped(&groups, &scanned, SuggestOrder::Source, Some(1), Some(1), Some(&season), None, false);
        assert_eq!(pairs(&source), vec![(1, vec![1]), (2, vec![2]), (0, vec![3])]);
        assert_eq!(
            source.evidence[1],
            "episode-length titles suggested from episode 1 in source order: 3, by TMDb's episode runtimes"
        );
        let by_number = SuggestOrder::TitleNumber;
        let numbered = unmapped(&groups, &scanned, by_number, Some(1), Some(1), Some(&season), None, false);
        assert_eq!(pairs(&numbered), vec![(0, vec![1]), (1, vec![2]), (2, vec![3])]);
        assert_eq!(
            numbered.evidence[1],
            "episode-length titles suggested from episode 1 in title order: 3, by TMDb's episode runtimes"
        );
    }

    #[test]
    fn a_two_episode_title_takes_two_in_either_order() {
        // Title 1 lasts 88 minutes, between two of 44; TMDb gives every episode 44 minutes.
        let scanned = shuffled_blu_ray();
        let groups = vec![group(0, &[0], 2640), group(1, &[1], 5280), group(2, &[2], 2640)];
        let season = season_of(4, 44);
        let by_number = SuggestOrder::TitleNumber;
        let numbered = unmapped(&groups, &scanned, by_number, Some(1), Some(1), Some(&season), None, false);
        assert_eq!(pairs(&numbered), vec![(0, vec![1]), (1, vec![2, 3]), (2, vec![4])]);
        let source = unmapped(&groups, &scanned, SuggestOrder::Source, Some(1), Some(1), Some(&season), None, false);
        assert_eq!(pairs(&source), vec![(1, vec![1, 2]), (2, vec![3]), (0, vec![4])]);
    }

    #[test]
    fn a_length_outside_15_percent_does_not_fit() {
        assert_eq!(fits(27 * 60 + 15, &[Some(22)]), Some(false));
        assert_eq!(fits(22 * 60 + 5, &[Some(22)]), Some(true));
        assert_eq!(fits(44 * 60 + 10, &[Some(22), Some(22)]), Some(true));
        assert_eq!(fits(44 * 60, &[Some(22), None]), None);
        assert_eq!(fits(44 * 60, &[]), None);
    }

    #[test]
    fn an_unmapped_disc_is_0_60_with_tv_unmapped_and_suggestions_by_runtime() {
        // A /tv/{id} answer with its season expanded, in TMDb's documented shape (no full TMDb record is recorded; phase
        // 2's client checks the shape live).
        let season_1: &[(u32, &str, Option<u32>)] =
            &[(1, "First", Some(22)), (2, "Second", Some(22)), (3, "Third", Some(22)), (4, "Fourth", Some(22))];
        let record = parse_tv(&tmdb_tv_json(1437, "Show", "2002-09-20", "en", &[(1, season_1)]), "tv.json").unwrap();
        // Title 3 lasts 5 minutes: not episode length.
        let groups = vec![group(0, &[1], 1320), group(1, &[2], 2640), group(2, &[3], 1300), group(3, &[4], 300)];
        assert_eq!(
            by_number(&groups, Some(1), 1, record.season(1), None),
            TvPlan {
                mapped: false,
                episodes: vec![
                    episode_title(0, Some(1), &[1], Some("First"), true),
                    episode_title(1, Some(1), &[2, 3], Some("Second / Third"), true),
                    episode_title(2, Some(1), &[4], Some("Fourth"), true),
                ],
                confidence: 0.60,
                reviews: vec![ReviewReason::TvUnmapped],
                dropped_play_all: vec![],
                evidence: vec![
                    "no TheDiscDB episode map: title confidence 0.60 with tv_unmapped (8.5)".to_string(),
                    "episode-length titles suggested from episode 1 in title order: 3, by TMDb's episode runtimes"
                        .to_string(),
                    "title 0 suggested as S01E01 \"First\"".to_string(),
                    "title 1 suggested as S01E02-E03 \"Second / Third\"".to_string(),
                    "title 2 suggested as S01E04 \"Fourth\"".to_string(),
                ],
            }
        );
        assert_eq!(UNMAPPED_TV_CONFIDENCE, 0.60);
        assert_eq!(ReviewReason::TvUnmapped.as_str(), "tv_unmapped");
    }

    #[test]
    fn without_tmdb_episodes_each_episode_length_title_takes_one_episode_in_title_order() {
        let groups = vec![group(2, &[3], 1300), group(0, &[1], 1320), group(1, &[2], 2640)];
        let plan = by_number(&groups, Some(2), 1, None, None);
        assert_eq!(
            plan.episodes,
            vec![
                episode_title(0, Some(2), &[1], None, true),
                episode_title(1, Some(2), &[2], None, true),
                episode_title(2, Some(2), &[3], None, true),
            ]
        );
        assert_eq!(
            plan.evidence[1],
            concat!(
                "episode-length titles suggested from episode 1 in title order: 3, ",
                "one episode each (no TMDb episodes for the season)"
            )
        );
        assert_eq!(plan.evidence[2], "title 0 suggested as S02E01");
        // A season TMDb lists without its episodes gives the same plan.
        let listed = TmdbSeason { season_number: 2, episode_count: Some(10), episodes: vec![] };
        assert_eq!(by_number(&groups, Some(2), 1, Some(&listed), None), plan);
    }

    #[test]
    fn an_unknown_season_stays_none_and_review_asks_for_it() {
        let groups = vec![group(0, &[1], 1320), group(1, &[2], 1320)];
        let plan = by_number(&groups, None, 1, None, None);
        assert_eq!(plan.episodes, vec![episode_title(0, None, &[1], None, true), episode_title(1, None, &[2], None, true)]);
        assert_eq!(plan.reviews, vec![ReviewReason::TvUnmapped]);
        assert_eq!(
            plan.evidence,
            vec![
                "no TheDiscDB episode map: title confidence 0.60 with tv_unmapped (8.5)".to_string(),
                concat!(
                    "episode-length titles suggested from episode 1 in title order: 2, ",
                    "one episode each (no TMDb episodes for the season)"
                )
                .to_string(),
                "season unknown: review asks for it (8.5)".to_string(),
                "title 0 suggested as E01 (season unknown)".to_string(),
                "title 1 suggested as E02 (season unknown)".to_string(),
            ]
        );
    }

    #[test]
    fn only_episode_length_groups_are_suggested() {
        // 10 and 130 minutes are outside 8.2's band of 15 to 120 minutes; 15 and 120 minutes are inside it.
        let groups =
            vec![group(0, &[1], 600), group(1, &[2], 1320), group(2, &[3], 7800), group(3, &[4], 900), group(4, &[5], 7200)];
        let plan = by_number(&groups, Some(1), 1, None, None);
        assert_eq!(
            plan.episodes.iter().map(|e| (e.title, e.episode.episodes.clone())).collect::<Vec<_>>(),
            vec![(1, vec![1]), (3, vec![2]), (4, vec![3])]
        );
    }

    #[test]
    fn a_tv_plan_round_trips_through_json_with_a_null_season() {
        let plan = by_number(&[group(0, &[1], 1320)], None, 1, None, None);
        let text = serde_json::to_string(&plan).unwrap();
        assert!(text.contains(r#""episode":{"season":null,"episodes":[1],"name":null},"suggested":true"#), "{text}");
        assert_eq!(serde_json::from_str::<TvPlan>(&text).unwrap(), plan);
    }

    #[test]
    fn a_new_session_is_open_with_nothing_assigned_and_starts_at_episode_1() {
        let session = SeasonSession::new(1437, 1, Some(14));
        assert_eq!(
            session,
            SeasonSession { show_id: 1437, season: 1, discs: vec![], assigned: vec![], episode_count: Some(14), closed: false }
        );
        assert_eq!(session.next_unassigned(), 1);
    }

    #[test]
    fn next_unassigned_is_the_lowest_episode_not_assigned() {
        let mut session = SeasonSession::new(1437, 1, Some(14));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1), (4, 2)]);
        assert_eq!(session.next_unassigned(), 3);
        assign(&mut session, FIREFLY_2_API, &[(3, 0)]);
        assert_eq!(session.next_unassigned(), 5);
    }

    #[test]
    fn a_session_file_is_named_by_show_id_and_two_digit_season() {
        assert_eq!(SeasonSession::new(1437, 1, None).file_name(), "1437-s01.json");
        assert_eq!(SeasonSession::new(2316, 12, None).file_name(), "2316-s12.json");
        assert_eq!(SeasonSession::new(87108, 0, None).file_name(), "87108-s00.json");
    }

    #[test]
    fn find_uses_the_show_id_and_the_parsed_season() {
        let mut sessions =
            vec![SeasonSession::new(2316, 2, Some(22)), SeasonSession::new(2316, 3, Some(23)), SeasonSession::new(1437, 1, Some(14))];
        assert_eq!(find(&sessions, 2316, Some(3)), Found::Session(&sessions[1]));
        assert_eq!(find(&sessions, 1437, Some(1)), Found::Session(&sessions[2]));
        // A closed session is still the session of a disc of that season.
        close(&mut sessions[1]);
        assert_eq!(find(&sessions, 2316, Some(3)), Found::Session(&sessions[1]));
    }

    #[test]
    fn find_with_a_parsed_season_and_no_session_for_it_finds_none() {
        let sessions = vec![SeasonSession::new(2316, 2, Some(22)), SeasonSession::new(1437, 1, Some(14))];
        assert_eq!(find(&sessions, 2316, Some(4)), Found::None);
        assert_eq!(find(&sessions, 87108, Some(1)), Found::None);
    }

    #[test]
    fn without_a_parsed_season_find_uses_the_shows_single_open_session() {
        let mut sessions =
            vec![SeasonSession::new(2316, 2, Some(22)), SeasonSession::new(2316, 3, Some(23)), SeasonSession::new(1437, 1, Some(14))];
        close(&mut sessions[0]);
        assert_eq!(find(&sessions, 2316, None), Found::SingleOpen(&sessions[1]));
        assert_eq!(find(&sessions, 1437, None), Found::SingleOpen(&sessions[2]));
    }

    #[test]
    fn without_a_parsed_season_several_open_sessions_are_ambiguous() {
        let sessions = vec![SeasonSession::new(2316, 2, Some(22)), SeasonSession::new(2316, 3, Some(23))];
        assert_eq!(find(&sessions, 2316, None), Found::Ambiguous);
    }

    #[test]
    fn without_a_parsed_season_and_no_open_session_find_finds_none() {
        let mut sessions = vec![SeasonSession::new(2316, 2, Some(22)), SeasonSession::new(1437, 1, Some(14))];
        close(&mut sessions[0]);
        assert_eq!(find(&sessions, 2316, None), Found::None);
        assert_eq!(find(&[], 1437, None), Found::None);
    }

    #[test]
    fn suggest_starts_at_the_next_unassigned_episode_and_skips_assigned_ones() {
        let mut session = SeasonSession::new(1437, 1, Some(14));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1), (3, 2), (5, 4)]);
        assert_eq!(suggest(Some(&session), 3), vec![4, 6, 7]);
        assert_eq!(suggest(Some(&session), 0), Vec::<u32>::new());
    }

    #[test]
    fn without_a_session_suggestions_start_at_episode_1() {
        assert_eq!(suggest(None, 3), vec![1, 2, 3]);
    }

    #[test]
    fn assign_records_the_disc_once_and_each_episode_with_its_title() {
        let mut session = SeasonSession::new(1437, 1, Some(14));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1)]);
        assign(&mut session, FIREFLY_1_API, &[(3, 2)]);
        // The owner assigns episode 2 again, to the second disc's title 5: the latest assignment wins.
        assign(&mut session, FIREFLY_2_API, &[(2, 5)]);
        assert_eq!(session.discs, vec![FIREFLY_1_API, FIREFLY_2_API]);
        let assigned = |episode: u32, fingerprint: &str, title: u32| AssignedEpisode {
            episode,
            fingerprint: fingerprint.to_string(),
            title,
        };
        assert_eq!(
            session.assigned,
            vec![assigned(1, FIREFLY_1_API, 0), assigned(2, FIREFLY_2_API, 5), assigned(3, FIREFLY_1_API, 2)]
        );
        assert_eq!(session.get(2), Some(&assigned(2, FIREFLY_2_API, 5)));
        assert_eq!(session.get(4), None);
        assert!(!session.closed);
    }

    #[test]
    fn assign_closes_the_session_when_every_episode_is_assigned() {
        let mut session = SeasonSession::new(1437, 1, Some(3));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1)]);
        assert!(!session.closed);
        assign(&mut session, FIREFLY_2_API, &[(3, 0)]);
        assert!(session.closed);
    }

    #[test]
    fn a_session_without_an_episode_count_never_closes_by_assignment() {
        let mut session = SeasonSession::new(1437, 1, None);
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1), (3, 2)]);
        assert!(!session.closed);
    }

    #[test]
    fn close_closes_the_session_and_it_stays_closed() {
        let mut session = SeasonSession::new(1437, 1, Some(14));
        close(&mut session);
        assert!(session.closed);
        assign(&mut session, FIREFLY_1_API, &[(1, 0)]);
        assert!(session.closed);
        assert_eq!(session.assigned.len(), 1);
    }

    #[test]
    fn a_season_session_round_trips_through_json() {
        let mut session = SeasonSession::new(1437, 1, Some(14));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1), (3, 2)]);
        let text = serde_json::to_string(&session).unwrap();
        assert_eq!(
            text,
            concat!(
                r#"{"show_id":1437,"season":1,"discs":["5A961BC67EB34171F24852D3A7688020"],"assigned":["#,
                r#"{"episode":1,"fingerprint":"5A961BC67EB34171F24852D3A7688020","title":0},"#,
                r#"{"episode":2,"fingerprint":"5A961BC67EB34171F24852D3A7688020","title":1},"#,
                r#"{"episode":3,"fingerprint":"5A961BC67EB34171F24852D3A7688020","title":2}],"episode_count":14,"#,
                r#""closed":false}"#
            )
        );
        assert_eq!(serde_json::from_str::<SeasonSession>(&text).unwrap(), session);
    }

    #[test]
    fn unmapped_suggestions_start_at_the_sessions_next_unassigned_episode() {
        let mut session = SeasonSession::new(1437, 1, Some(14));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1), (3, 2)]);
        let groups = vec![group(0, &[1], 2631), group(1, &[2], 2559)];
        let plan = by_number(&groups, Some(1), session.next_unassigned(), None, Some(&session));
        assert_eq!(plan.episodes, vec![episode_title(0, Some(1), &[4], None, true), episode_title(1, Some(1), &[5], None, true)]);
        assert_eq!(
            plan.evidence[1],
            concat!(
                "episode-length titles suggested from episode 4 in title order: 2, ",
                "one episode each (no TMDb episodes for the season)"
            )
        );
    }

    #[test]
    fn unmapped_suggestions_skip_the_episodes_the_session_already_assigned() {
        // Episodes 1 to 4 and 7 and 8 belong to other discs; four episode-length titles take 5, 6, 9 and 10, never 7 and 8
        // (8.5: the same rule as `suggest`).
        let mut session = SeasonSession::new(1437, 1, Some(14));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1), (3, 2), (4, 3), (7, 4), (8, 5)]);
        assert_eq!(suggest(Some(&session), 4), vec![5, 6, 9, 10]);
        let groups = vec![group(0, &[1], 1320), group(1, &[2], 1320), group(2, &[3], 1320), group(3, &[4], 1320)];
        let plan = by_number(&groups, Some(1), session.next_unassigned(), None, Some(&session));
        assert_eq!(
            plan.episodes.iter().map(|e| (e.title, e.episode.episodes.clone())).collect::<Vec<_>>(),
            vec![(0, vec![5]), (1, vec![6]), (2, vec![9]), (3, vec![10])]
        );
        // A double-length title takes two episodes only when both are free: episode 6 is free and 7 is not, so the
        // second title (two episodes long) takes 6 alone.
        let episodes = (1..=12).map(|number| tmdb_episode(number, Some(22))).collect::<Vec<TmdbEpisode>>();
        let doubled = [group(0, &[1], 1320), group(1, &[2], 2640), group(2, &[3], 2640)];
        let refs: Vec<&Group> = doubled.iter().collect();
        assert_eq!(
            suggest_by_runtime(&refs, &episodes, session.next_unassigned(), Some(&session)),
            vec![(0, vec![5]), (1, vec![6]), (2, vec![9, 10])]
        );
    }

    /// A length in seconds from minutes and seconds.
    fn mmss(minutes: u32, seconds: u32) -> u32 {
        minutes * 60 + seconds
    }

    /// TMDb's episodes 1, 2, ... with these running times in minutes.
    fn running(minutes: &[u32]) -> Vec<TmdbEpisode> {
        (1u32..).zip(minutes).map(|(number, minutes)| tmdb_episode(number, Some(*minutes))).collect()
    }

    /// A made-up Blu-ray whose title `n` has the video height `heights[n]` and no size, with one group per title
    /// lasting `lengths[n]` seconds. `shaped`'s titles name no playlist, so the scan reads as a DVD: it is set to a
    /// Blu-ray, whose picture rule is `HeightOrRate`.
    fn lengthed(lengths: &[u32], heights: &[u32]) -> (Disc, Vec<Group>) {
        let (mut scanned, mut groups) = shaped(&self::heights(heights));
        scanned.is_dvd = false;
        for (group, seconds) in groups.iter_mut().zip(lengths) {
            group.seconds = *seconds;
        }
        (scanned, groups)
    }

    /// `suggest_titles` over the groups of `lengths` (every title 1080 lines high unless `heights` says otherwise), as
    /// (title, episodes, why left out).
    fn suggest_titles_of(
        lengths: &[u32],
        heights: Option<&[u32]>,
        rule: LeaveOut,
        tmdb: &[TmdbEpisode],
        start: u32,
        session: Option<&SeasonSession>,
    ) -> Vec<(u32, Vec<u32>, Option<LeftOut>)> {
        let flat = vec![1080; lengths.len()];
        let (scanned, groups) = lengthed(lengths, heights.unwrap_or(&flat));
        let refs: Vec<&Group> = groups.iter().collect();
        let play_alls = play_all_by_length(&groups, scanned.is_dvd);
        suggest_titles(&refs, &scanned, rule, &play_alls, tmdb, Some(start), session)
            .into_iter()
            .map(|suggested| (suggested.title, suggested.episodes, suggested.left_out))
            .collect()
    }

    /// The read disc's shape: a feature of 35 minutes first, then three episodes.
    fn read_disc_lengths() -> [u32; 4] {
        [mmss(35, 0), mmss(42, 0), mmss(33, 20), mmss(31, 0)]
    }

    #[test]
    fn suggest_titles_leaves_out_the_feature_of_the_read_discs_shape_by_lengths() {
        let tmdb = running(&[42, 33, 31, 34, 37, 31]);
        assert_eq!(
            suggest_titles_of(&read_disc_lengths(), None, LeaveOut::None, &tmdb, 1, None),
            vec![(0, vec![], Some(LeftOut::Lengths)), (1, vec![1], None), (2, vec![2], None), (3, vec![3], None)]
        );
    }

    #[test]
    fn suggest_titles_leaves_out_the_feature_of_the_read_discs_shape_by_its_picture() {
        let tmdb = running(&[42, 33, 31, 34, 37, 31]);
        let heights = [1080, 2160, 2160, 2160];
        assert_eq!(
            suggest_titles_of(&read_disc_lengths(), Some(&heights), LeaveOut::Height, &tmdb, 1, None),
            vec![(0, vec![], Some(LeftOut::Picture)), (1, vec![1], None), (2, vec![2], None), (3, vec![3], None)]
        );
    }

    #[test]
    fn suggest_titles_keeps_the_designs_example_as_it_was() {
        let lengths =
            [mmss(44, 10), mmss(22, 5), mmss(21, 40), mmss(22, 12), mmss(21, 58), mmss(30, 2), mmss(27, 15)];
        let tmdb: Vec<TmdbEpisode> =
            (1..=22).map(|number| tmdb_episode(number, Some(if number == 18 { 30 } else { 22 }))).collect();
        let mut session = SeasonSession::new(900201, 3, Some(22));
        let taken: Vec<(u32, u32)> = (1..=11).map(|episode| (episode, episode)).collect();
        assign(&mut session, FIREFLY_2_API, &taken);
        let suggested = suggest_titles_of(&lengths, None, LeaveOut::HeightOrRate, &tmdb, 12, Some(&session));
        let expected: Vec<(u32, Vec<u32>, Option<LeftOut>)> = vec![
            (0, vec![12, 13], None),
            (1, vec![14], None),
            (2, vec![15], None),
            (3, vec![16], None),
            (4, vec![17], None),
            (5, vec![18], None),
            (6, vec![19], None),
        ];
        assert_eq!(suggested, expected);
    }

    #[test]
    fn suggest_titles_keeps_one_misfit_in_the_middle() {
        let lengths = [mmss(22, 0), mmss(30, 0), mmss(22, 0), mmss(22, 0)];
        let suggested = suggest_titles_of(&lengths, None, LeaveOut::None, &running(&[22, 22, 22, 22]), 1, None);
        assert_eq!(suggested, vec![(0, vec![1], None), (1, vec![2], None), (2, vec![3], None), (3, vec![4], None)]);
    }

    #[test]
    fn suggest_titles_of_two_equal_answers_keeps_the_earlier_title() {
        let lengths = [mmss(22, 0), mmss(22, 0), mmss(40, 0)];
        let suggested = suggest_titles_of(&lengths, None, LeaveOut::None, &running(&[22, 40, 22]), 1, None);
        assert_eq!(suggested, vec![(0, vec![1], None), (1, vec![], Some(LeftOut::Lengths)), (2, vec![2], None)]);
    }

    #[test]
    fn suggest_titles_without_tmdb_episodes_leaves_nothing_out_by_lengths() {
        let suggested = suggest_titles_of(&read_disc_lengths(), None, LeaveOut::HeightOrRate, &[], 1, None);
        assert_eq!(suggested, vec![(0, vec![1], None), (1, vec![2], None), (2, vec![3], None), (3, vec![4], None)]);
        // The picture rule still works without TMDb.
        let heights = [1080, 2160, 2160, 2160];
        let suggested = suggest_titles_of(&read_disc_lengths(), Some(&heights), LeaveOut::Height, &[], 1, None);
        assert_eq!(
            suggested,
            vec![(0, vec![], Some(LeftOut::Picture)), (1, vec![1], None), (2, vec![2], None), (3, vec![3], None)]
        );
        // A season TMDb lists with no running times leaves nothing out either.
        let unknown: Vec<TmdbEpisode> = (1..=6).map(|number| tmdb_episode(number, None)).collect();
        let suggested = suggest_titles_of(&read_disc_lengths(), None, LeaveOut::None, &unknown, 1, None);
        assert!(suggested.iter().all(|(_, numbers, why)| numbers.len() == 1 && why.is_none()), "{suggested:?}");
    }

    #[test]
    fn suggest_titles_start_after_the_sessions_episodes_and_skip_them() {
        let mut session = SeasonSession::new(900201, 1, Some(9));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1), (3, 2)]);
        let tmdb = running(&[30, 30, 30, 42, 33, 31, 34, 37, 31]);
        let suggested = suggest_titles_of(&read_disc_lengths(), None, LeaveOut::None, &tmdb, 1, Some(&session));
        assert_eq!(
            suggested,
            vec![(0, vec![], Some(LeftOut::Lengths)), (1, vec![4], None), (2, vec![5], None), (3, vec![6], None)]
        );
    }

    #[test]
    fn suggest_titles_never_leaves_every_title_out_by_lengths() {
        // Every title is an hour long against episodes of 22 minutes: none fits, and none is left out.
        let lengths = [mmss(60, 0), mmss(60, 0), mmss(60, 0)];
        let suggested = suggest_titles_of(&lengths, None, LeaveOut::None, &running(&[22, 22, 22]), 1, None);
        assert_eq!(suggested, vec![(0, vec![1], None), (1, vec![2], None), (2, vec![3], None)]);
        let one = suggest_titles_of(&[mmss(60, 0)], None, LeaveOut::None, &running(&[22]), 1, None);
        assert_eq!(one, vec![(0, vec![1], None)]);
    }

    /// A made-up DVD whose title `n` lasts `minutes[n]`, with one group per title.
    fn dvd_of(minutes: &[u32]) -> (Disc, Vec<Group>) {
        let (scanned, mut groups) = shaped(&heights(&vec![480; minutes.len()]));
        assert!(scanned.is_dvd);
        for (group, minutes) in groups.iter_mut().zip(minutes) {
            group.seconds = minutes * 60;
        }
        (scanned, groups)
    }

    /// `suggest_titles` over `dvd_of`'s disc, as (episodes, why left out) in title order.
    fn on_a_dvd(
        minutes: &[u32],
        tmdb: &[TmdbEpisode],
        start: Option<u32>,
        session: Option<&SeasonSession>,
    ) -> Vec<(Vec<u32>, Option<LeftOut>)> {
        let (scanned, groups) = dvd_of(minutes);
        let refs: Vec<&Group> = groups.iter().collect();
        let play_alls = play_all_by_length(&groups, scanned.is_dvd);
        suggest_titles(&refs, &scanned, leave_out(DiscFormat::Dvd), &play_alls, tmdb, start, session)
            .into_iter()
            .map(|suggested| (suggested.episodes, suggested.left_out))
            .collect()
    }

    /// A title suggested as these episodes.
    fn takes(episodes: &[u32]) -> (Vec<u32>, Option<LeftOut>) {
        (episodes.to_vec(), None)
    }

    /// A title suggested as not wanted because it is a play-all.
    fn a_play_all() -> (Vec<u32>, Option<LeftOut>) {
        (Vec::new(), Some(LeftOut::PlayAll))
    }

    #[test]
    fn a_dvds_play_all_is_suggested_as_not_wanted_and_the_numbers_go_on() {
        let expected = [a_play_all(), takes(&[1]), takes(&[2]), takes(&[3]), takes(&[4])];
        assert_eq!(on_a_dvd(&[88, 22, 22, 22, 22], &running(&[22; 8]), Some(1), None), expected);
        assert_eq!(on_a_dvd(&[88, 22, 22, 22, 22], &[], Some(1), None), expected);
        // The plan's sentence, the word in JSON and the choice behind it (none: it repeats other titles).
        let (scanned, groups) = dvd_of(&[44, 22, 22]);
        let plan = unmapped(&groups, &scanned, SuggestOrder::TitleNumber, Some(1), Some(1), None, None, false);
        let sentence = "title 0 suggested as not wanted: a play-all: as long as other titles in a row";
        assert!(plan.evidence.iter().any(|line| line == sentence), "{:?}", plan.evidence);
        assert_eq!(serde_json::to_value(LeftOut::PlayAll).unwrap(), json!("play_all"));
        assert_eq!(LeftOut::PlayAll.choice(), Governs::Fact("it repeats them"));
    }

    /// A title held for its number stands beside the episodes and has a suggestion too. It counts once, or a title of
    /// twice its length would be the play-all of all episodes.
    #[test]
    fn a_title_that_stands_and_is_suggested_too_counts_once() {
        let attrs = |number: &'static str, length: &'static str| [(8, "4"), (9, length), (24, number), (26, "1")];
        let (first, second) = (attrs("01", "0:22:00"), attrs("02", "0:44:00"));
        let streams: &[(u32, &[(u32, &str)])] = &[(0, DVD_VIDEO), (1, ENG_AC3)];
        let scanned = disc_of(&scan_text(DVD, &[(0, &first, streams), (1, &second, streams)]));
        let suggestions = [
            Suggested { title: 0, episodes: vec![11], left_out: None },
            Suggested { title: 1, episodes: vec![], left_out: Some(LeftOut::Lengths) },
        ];
        for standing in [&[][..], &[0]] {
            assert_eq!(suggested_as_extras(&scanned, &suggestions, standing), BTreeSet::from([1]), "{standing:?}");
        }
    }

    #[test]
    fn a_dvds_play_all_of_two_episodes_is_not_suggested_as_an_extra() {
        // Four episodes, a title that plays the first two in a row, and one of ten minutes, which is no episode.
        let rows = [("01", "0:22:00"), ("02", "0:22:00"), ("03", "0:23:00"), ("04", "0:23:00")];
        let rows = [rows.as_slice(), &[("05", "0:44:00"), ("06", "0:10:00")]].concat();
        let attrs: Vec<[(u32, &str); 4]> =
            rows.iter().map(|(number, length)| [(8, "4"), (9, *length), (24, *number), (26, "1")]).collect();
        let streams: &[(u32, &[(u32, &str)])] = &[(0, DVD_VIDEO), (1, ENG_AC3)];
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            (0..).zip(&attrs).map(|(number, attrs)| (number, attrs.as_slice(), streams)).collect();
        let scanned = disc_of(&scan_text(DVD, &titles));
        let groups = planner_groups(&scanned);
        let plan = unmapped(&groups, &scanned, SuggestOrder::TitleNumber, Some(1), Some(1), None, None, true);
        let sentence = "title 4 suggested as not wanted: a play-all: as long as other titles in a row";
        assert!(plan.evidence.iter().any(|line| line == sentence), "{:?}", plan.evidence);
    }

    #[test]
    fn the_play_alls_given_are_left_out_though_their_parts_are_not_among_the_titles() {
        let (scanned, groups) = dvd_of(&[88, 22, 22, 22, 22]);
        let alone = [&groups[0]];
        let rule = leave_out(DiscFormat::Dvd);
        let suggested = suggest_titles(&alone, &scanned, rule, &[0], &running(&[22; 8]), Some(1), None);
        assert_eq!(suggested, [Suggested { title: 0, episodes: vec![], left_out: Some(LeftOut::PlayAll) }]);
    }

    #[test]
    fn a_blu_rays_titles_are_no_play_all_by_length() {
        let suggested = suggest_titles_of(&[2640, 1320, 1320], None, LeaveOut::None, &[], 1, None);
        assert_eq!(suggested, vec![(0, vec![1], None), (1, vec![2], None), (2, vec![3], None)]);
    }

    #[test]
    fn a_title_one_episode_fits_is_no_play_all() {
        let kept = on_a_dvd(&[22, 22, 44], &running(&[22, 22, 44]), Some(1), None);
        assert_eq!(kept, [takes(&[1]), takes(&[2]), takes(&[3])]);
        let found = on_a_dvd(&[22, 22, 44], &running(&[22, 22, 22, 22]), Some(1), None);
        assert_eq!(found, [takes(&[1]), takes(&[2]), a_play_all()]);
        // A title kept so still counts as a part of a longer play-all.
        let longer = on_a_dvd(&[22, 22, 44, 44, 88], &running(&[22, 22, 44, 44]), Some(1), None);
        assert_eq!(longer, [takes(&[1]), takes(&[2]), takes(&[3]), takes(&[4]), a_play_all()]);
    }

    #[test]
    fn only_a_free_episode_with_a_running_time_keeps_a_play_all() {
        // Episode 3, the only one of 44 minutes, is another disc's.
        let mut session = SeasonSession::new(900201, 1, Some(5));
        assign(&mut session, FIREFLY_1_API, &[(3, 0)]);
        let taken = on_a_dvd(&[22, 22, 44], &running(&[22, 22, 44, 22, 22]), Some(1), Some(&session));
        assert_eq!(taken, [takes(&[1]), takes(&[2]), a_play_all()]);
        let unknown = vec![tmdb_episode(1, Some(22)), tmdb_episode(2, Some(22)), tmdb_episode(3, None)];
        assert_eq!(on_a_dvd(&[22, 22, 44], &unknown, Some(1), None), [takes(&[1]), takes(&[2]), a_play_all()]);
    }

    #[test]
    fn a_play_all_is_found_and_kept_alike_when_the_first_episode_is_not_known() {
        let found = on_a_dvd(&[22, 22, 44], &running(&[22, 22, 22, 22]), None, None);
        assert_eq!(found, [takes(&[]), takes(&[]), a_play_all()]);
        // Episode 9 fits the long title, wherever the disc starts.
        let tmdb = running(&[22, 22, 22, 22, 22, 22, 22, 22, 44]);
        assert_eq!(on_a_dvd(&[22, 22, 44], &tmdb, None, None), [takes(&[]), takes(&[]), takes(&[])]);
    }

    #[test]
    fn a_play_all_is_found_before_running_times_are_compared() {
        // Without the rule the long title fits the season's next two episodes and takes them.
        let found = on_a_dvd(&[22, 22, 44], &running(&[22; 12]), Some(1), None);
        assert_eq!(found, [takes(&[1]), takes(&[2]), a_play_all()]);
    }

    #[test]
    fn suggest_titles_with_nothing_left_out_equal_suggest_by_runtime() {
        let mut session = SeasonSession::new(900201, 1, Some(14));
        assign(&mut session, FIREFLY_1_API, &[(1, 0), (2, 1), (3, 2), (4, 3), (7, 4), (8, 5)]);
        let inputs: [(Vec<u32>, Vec<TmdbEpisode>, u32, Option<&SeasonSession>); 6] = [
            (vec![1320, 2640, 1300], running(&[22, 22, 22, 22]), 1, None),
            (vec![5186, 2554, 2627], running(&[86, 44, 44]), 1, None),
            (vec![2700, 2800], running(&[20, 20, 20, 20]), 1, None),
            (vec![1320, 1320, 1320], Vec::new(), 5, None),
            (
                vec![1320, 1320, 2640, 1320],
                vec![
                    tmdb_episode(1, Some(22)),
                    tmdb_episode(2, None),
                    tmdb_episode(3, Some(22)),
                    tmdb_episode(4, Some(22)),
                    tmdb_episode(5, Some(22)),
                ],
                1,
                None,
            ),
            (vec![1320, 2640, 2640], running(&[22; 12]), 5, Some(&session)),
        ];
        for (lengths, tmdb, start, session) in &inputs {
            let flat = vec![1080; lengths.len()];
            let (scanned, groups) = lengthed(lengths, &flat);
            let refs: Vec<&Group> = groups.iter().collect();
            let suggested = suggest_titles(&refs, &scanned, LeaveOut::HeightOrRate, &[], tmdb, Some(*start), *session);
            assert!(suggested.iter().all(|one| one.left_out.is_none()), "{suggested:?}");
            let pairs: Vec<(u32, Vec<u32>)> = suggested.into_iter().map(|one| (one.title, one.episodes)).collect();
            assert_eq!(pairs, suggest_by_runtime(&refs, tmdb, *start, *session), "{lengths:?}");
        }
    }

    #[test]
    fn suggest_titles_in_the_plan_give_the_feature_no_numbers_and_say_why() {
        let (scanned, groups) = lengthed(&read_disc_lengths(), &[1080; 4]);
        let episodes = running(&[42, 33, 31, 34, 37, 31]);
        let season = TmdbSeason { season_number: 1, episode_count: Some(6), episodes };
        let plan = unmapped(&groups, &scanned, SuggestOrder::TitleNumber, Some(1), Some(1), Some(&season), None, false);
        assert_eq!(
            plan.episodes,
            vec![
                EpisodeTitle { left_out: true, ..episode_title(0, Some(1), &[], None, true) },
                episode_title(1, Some(1), &[1], None, true),
                episode_title(2, Some(1), &[2], None, true),
                episode_title(3, Some(1), &[3], None, true),
            ]
        );
        assert_eq!(
            plan.evidence[1..],
            [
                "episode-length titles suggested from episode 1 in title order: 4, by TMDb's episode runtimes",
                "title 0 suggested as not wanted: the other titles fit TMDb's running times without it",
                "title 1 suggested as S01E01",
                "title 2 suggested as S01E02",
                "title 3 suggested as S01E03",
            ]
        );
        // Without TMDb, the picture rule of the disc's format still leaves out the lower picture.
        let (scanned, groups) = lengthed(&read_disc_lengths(), &[1080, 2160, 2160, 2160]);
        let plan = unmapped(&groups, &scanned, SuggestOrder::TitleNumber, Some(1), Some(1), None, None, false);
        assert_eq!(pairs(&plan), vec![(0, vec![]), (1, vec![1]), (2, vec![2]), (3, vec![3])]);
        assert_eq!(plan.evidence[2], "title 0 suggested as not wanted: smaller picture than the other titles");
        let text = serde_json::to_string(&plan).unwrap();
        assert_eq!(serde_json::from_str::<TvPlan>(&text).unwrap(), plan);
    }

    // ---- A later disc with no earlier one known (PU-15) ----

    #[test]
    fn the_first_episode_is_unknown_on_a_later_disc_alone() {
        assert_eq!(first_unknown(Some(2), None), Some(2));
        for first_or_none in [Some(1), None, Some(0)] {
            assert_eq!(first_unknown(first_or_none, None), None, "{first_or_none:?}");
        }
        let mut session = SeasonSession::new(900201, 1, Some(9));
        assert_eq!(first_unknown(Some(3), Some(&session)), Some(3));
        // Another disc's later episodes do not say where this one starts; a session that holds episode 1 does.
        assign(&mut session, FIREFLY_1_API, &[(4, 0), (5, 1), (6, 2)]);
        assert_eq!(first_unknown(Some(3), Some(&session)), Some(3));
        assert_eq!(first_unknown(Some(1), Some(&session)), None);
        let mut session = SeasonSession::new(900201, 1, Some(9));
        assign(&mut session, FIREFLY_1_API, &[(1, 0)]);
        assert_eq!(first_unknown(Some(3), Some(&session)), None);
    }

    #[test]
    fn with_no_start_no_title_gets_a_number_and_the_picture_rule_still_acts() {
        // A UHD of the read disc's shape. By TMDb's running times the title of 42 minutes is episode 1.
        let (scanned, groups) = lengthed(&read_disc_lengths(), &[1080, 2160, 2160, 2160]);
        let refs: Vec<&Group> = groups.iter().collect();
        let tmdb = running(&[42, 33, 31, 34, 37, 31]);
        let wanted = |title: u32| Suggested { title, episodes: vec![], left_out: None };
        let feature = Suggested { title: 0, episodes: vec![], left_out: Some(LeftOut::Picture) };
        assert_eq!(
            suggest_titles(&refs, &scanned, LeaveOut::Height, &[], &tmdb, None, None),
            vec![feature, wanted(1), wanted(2), wanted(3)]
        );
        // With no picture rule nothing is left out: the running-time rule needs an episode number.
        assert_eq!(
            suggest_titles(&refs, &scanned, LeaveOut::None, &[], &tmdb, None, None),
            vec![wanted(0), wanted(1), wanted(2), wanted(3)]
        );
        // The plan says no start and no suggested number.
        let season = TmdbSeason { season_number: 1, episode_count: Some(6), episodes: tmdb };
        let plan = unmapped(&groups, &scanned, SuggestOrder::TitleNumber, Some(1), None, Some(&season), None, false);
        let numberless =
            |title: u32| EpisodeTitle { left_out: title == 0, ..episode_title(title, Some(1), &[], None, true) };
        assert_eq!(plan.episodes, (0..4).map(numberless).collect::<Vec<EpisodeTitle>>());
        assert_eq!((plan.confidence, plan.reviews.as_slice()), (0.60, &[ReviewReason::TvUnmapped][..]));
        assert_eq!(
            plan.evidence,
            [
                "no TheDiscDB episode map: title confidence 0.60 with tv_unmapped (8.5)",
                "title 0 suggested as not wanted: smaller picture than the other titles",
                "title 1 gets its episode number in review",
                "title 2 gets its episode number in review",
                "title 3 gets its episode number in review",
            ]
        );
    }

    #[test]
    fn a_title_suggested_as_not_wanted_is_an_extra() {
        for why in [LeftOut::Picture, LeftOut::Rate, LeftOut::Lengths] {
            assert_eq!(why.choice(), Governs::Choice(&[Key::Extras]), "{why:?}");
        }
    }

    #[test]
    fn suggest_titles_reasons_have_their_words() {
        assert_eq!(left_out_words(LeftOut::Picture), "smaller picture than the other titles");
        assert_eq!(left_out_words(LeftOut::Rate), "far less data per minute than the other titles");
        assert_eq!(left_out_words(LeftOut::Lengths), "the other titles fit TMDb's running times without it");
    }
}
