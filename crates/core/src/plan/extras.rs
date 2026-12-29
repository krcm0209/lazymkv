//! Which titles of a disc are extras: making-of films, trailers, deleted scenes (the what-to-keep design, part 9.5).
//! Every title that is neither filed nor passed over is one, but for a menu loop and a title that only repeats what is
//! filed or another extra (KP6-R1): some discs list hundreds of titles made of the film's own parts, as long as the
//! film, to mislead copying programs. A Blu-ray's titles are compared by the parts they play, a DVD's by their length,
//! its play-alls too (PU-16), since there every title counts its segments from 1. Def: what-to-keep plan 6, T2. Use:
//! `plan::plan_with` (T3).

use std::collections::{BTreeMap, BTreeSet};

use crate::disc::{Disc, StreamKind, Title, DURATION_MATCH_S};
use crate::lookup::discdb::{match_titles, DiscDbItem, DiscDbRecord, ItemType};
use crate::plan::kind::{groups, play_all_by_length, Group};
use crate::plan::movie::{is_a_stretch_of, parse_label, shorter, Shorter};
use crate::plan::tv::without_play_all;

/// From this length on `shorter` judges a title, 45 minutes: its quarter was measured on such titles only (KP6-R1). A
/// shorter title is a repeat only when a filed title, or another version of the film, plays all its parts. Def:
/// what-to-keep plan 6, T2.
pub const REPEAT_LONG_S: u32 = 2700;
/// A DVD's title within this share of the length of all numbered episodes together plays them all (KP6-R1), as a whole
/// percentage so that the test is exact in integers.
const ALL_EPISODES_PERCENT: u64 = 5;

/// The folder an extra goes into, one that Jellyfin and Plex both know (the what-to-keep design, part 9.5). Def:
/// what-to-keep plan 6, T2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtraKind {
    Featurette,
    DeletedScene,
    Trailer,
    Other,
}

impl ExtraKind {
    /// The kind by TheDiscDB's type: a featurette, a deleted scene and a trailer are their own; every other type is
    /// `Other`, and so is a title that TheDiscDB does not describe.
    pub fn of(item: Option<ItemType>) -> ExtraKind {
        match item {
            Some(ItemType::Featurette) => ExtraKind::Featurette,
            Some(ItemType::DeletedScene) => ExtraKind::DeletedScene,
            Some(ItemType::Trailer) => ExtraKind::Trailer,
            Some(ItemType::MainMovie | ItemType::Episode | ItemType::Extra | ItemType::Other | ItemType::Unknown)
            | None => ExtraKind::Other,
        }
    }

    /// The folder's name.
    pub fn folder(self) -> &'static str {
        match self {
            ExtraKind::Featurette => "Featurettes",
            ExtraKind::DeletedScene => "Deleted Scenes",
            ExtraKind::Trailer => "Trailers",
            ExtraKind::Other => "Other",
        }
    }
}

/// One extra: its scan title, its kind, and TheDiscDB's name for it when it has one. Def: what-to-keep plan 6, T2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extra {
    pub title: u32,
    pub kind: ExtraKind,
    pub name: Option<String>,
}

/// What is settled before the extras are looked for. Def: what-to-keep plan 6, T2.
#[derive(Clone, Copy, Debug)]
pub struct Settled<'a> {
    /// The titles that are filed: the film's versions, or a show's episodes.
    pub titles: &'a [u32],
    /// The episodes of `titles`. One whose number is only not known yet (PU-15) is among them.
    pub numbered: &'a [u32],
    /// Titles that are neither filed nor extras: those the user called not wanted, the versions of the film that the
    /// answers leave out (`MoviePlan.left_out`, KP6-R3), and a show's suggestions that are left out
    /// (`tv::EpisodeTitle.left_out`).
    pub passed: &'a BTreeSet<u32>,
}

/// What `select` found. Def: what-to-keep plan 6, T2.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selected {
    /// In title order.
    pub extras: Vec<Extra>,
    /// A sentence for each reason that keeps titles out, with their numbers.
    pub evidence: Vec<String>,
    /// The titles without sound or with one clip repeated, in title order.
    pub loops: Vec<u32>,
}

/// The extras of `disc`: the titles of at least `minlength_s` that are not `settled`, are no version or variant of the
/// film (KP6-R3) and do not only repeat what is filed or another extra (KP6-R1). Titles with one segment map are one
/// extra. The what-to-keep design, part 9.5. Def: what-to-keep plan 6, T2.
///
/// On a Blu-ray two more kinds of title only repeat: a piece of a version of the film that is not filed (KP6-E5), and
/// one that plays all of a filed title and more, such as an episode with a logo before it (KP6-E6). The first is not
/// asked on a show's disc, one with `numbered` episodes: what looks like a version there is a play-all with a logo, and
/// a gag reel in it is an extra.
///
/// A title that `record` describes is never held against another one, but for a play-all on a Blu-ray. A play-all is no
/// extra, its parts are; one that `record` describes stays when none of its parts is described, settled or a version
/// of the film. Its parts then lie in a longer extra: a named documentary in eight parts is one file with a name and
/// not eight without, while a "Play All" of filed episodes goes (KP6-E4). On a DVD a play-all is told by its length
/// (`kind::play_all_by_length`, KP6-E16), and a described title is believed there, also when it is as long as its
/// parts or as all episodes together (KP6-E7).
pub fn select(disc: &Disc, record: Option<&DiscDbRecord>, settled: &Settled<'_>, minlength_s: u32) -> Selected {
    let items = record.map(|record| items_by_title(record, disc)).unwrap_or_default();
    let Sifted { extras, evidence, loops } = sift(disc, &items, settled, minlength_s);
    let mut extras: Vec<Extra> = extras.iter().map(|group| extra_of(group, &items)).collect();
    extras.sort_by_key(|extra| extra.title);
    Selected { extras, evidence, loops }
}

/// Of a show's titles suggested without a number (`open`), those that are extras (KP6-R12): `select` without a record,
/// with the `numbered` episodes as all that is settled and no shortest length. The others only repeat, such as a DVD's
/// title with all episodes in a row. The show's own rules ask it through `tv::suggested_as_extras`. Def: what-to-keep
/// plan 6, T2.
pub fn suggested(disc: &Disc, numbered: &[u32], open: &[u32]) -> BTreeSet<u32> {
    let settled = Settled { titles: numbered, numbered, passed: &BTreeSet::new() };
    let extras = sift(disc, &BTreeMap::new(), &settled, 0).extras;
    // By the group and not by its first title: the show's plan may have passed over that one for its chapters.
    open.iter().copied().filter(|title| extras.iter().any(|group| group.titles.contains(title))).collect()
}

/// What `record` says of each title of `disc` that is an extra, for a plan that was made before the record was there
/// (KP6-E22): the kind and the name that `select` would give it, by the title's own item or that of a title that plays
/// the same parts. A title that plays the parts of one of the `filed` titles has none, since `select` finds no extra
/// there. Def: what-to-keep plan 6. Use: `plan::refresh_identity`.
pub(super) fn described(disc: &Disc, record: &DiscDbRecord, filed: &[u32]) -> BTreeMap<u32, Extra> {
    let items = items_by_title(record, disc);
    let every: Vec<u32> = disc.titles.keys().copied().collect();
    let mut described = BTreeMap::new();
    for group in groups(disc, &every) {
        let is_known = group.titles.iter().any(|title| items.contains_key(title));
        if is_known && !group.titles.iter().any(|title| filed.contains(title)) {
            described.extend(group.titles.iter().map(|title| (*title, extra_of(&group, &items))));
        }
    }
    described
}

/// TheDiscDB's item of each scan title it describes.
fn items_by_title<'a>(record: &'a DiscDbRecord, disc: &Disc) -> BTreeMap<u32, &'a DiscDbItem> {
    match_titles(record, disc)
        .into_iter()
        .filter_map(|(index, title)| {
            let item = record.titles.iter().find(|db| db.index == index)?.item.as_ref()?;
            Some((title, item))
        })
        .collect()
}

/// The extra that a group is: its first described title, else its first.
fn extra_of(group: &Group, items: &BTreeMap<u32, &DiscDbItem>) -> Extra {
    let described = group.titles.iter().find_map(|&title| Some((title, *items.get(&title)?)));
    match described {
        Some((title, item)) => {
            let name = item.title.trim();
            let name = (!name.is_empty()).then(|| name.to_string());
            Extra { title, kind: ExtraKind::of(Some(item.item_type)), name }
        }
        None => Extra { title: group.titles[0], kind: ExtraKind::of(None), name: None },
    }
}

/// What `sift` leaves: the groups that are extras, in group order, and `Selected`'s other two.
struct Sifted {
    extras: Vec<Group>,
    evidence: Vec<String>,
    loops: Vec<u32>,
}

/// The rules of `select`, one after another, on whole groups.
fn sift(disc: &Disc, items: &BTreeMap<u32, &DiscDbItem>, settled: &Settled<'_>, minlength_s: u32) -> Sifted {
    // What is filed is always taken, so that the others can be held against it, also a film without sound. Nothing that
    // is settled is called a loop.
    let mut taken = Vec::new();
    let mut loops = Vec::new();
    for title in disc.titles.values() {
        if settled.titles.contains(&title.number) {
            taken.push(title.number);
        } else if title.seconds.is_some_and(|seconds| seconds >= minlength_s) {
            if !is_loop(title) {
                taken.push(title.number);
            } else if !settled.passed.contains(&title.number) {
                loops.push(title.number);
            }
        }
    }
    let all = groups(disc, &taken);

    // A version or a variant of the film by its name.
    let is_version = |group: &Group| {
        group.titles.iter().any(|title| {
            items.get(title).is_some_and(|item| item.item_type == ItemType::MainMovie) || has_film_label(disc, *title)
        })
    };
    // A group that needs no sentence.
    let is_known = |group: &Group| {
        group.titles.iter().any(|title| settled.titles.contains(title) || settled.passed.contains(title))
            || is_version(group)
    };
    let is_described = |group: &Group| group.titles.iter().any(|title| items.contains_key(title));
    // A Blu-ray's play-alls by their parts, a DVD's by their length: one of the two is always empty.
    let (_, in_a_row) = without_play_all(&all, disc.is_dvd);
    let by_length = play_all_by_length(&all, disc.is_dvd);
    let counts = |part: &Group| is_described(part) || is_known(part);
    let (play_alls, left): (Vec<Group>, Vec<Group>) =
        all.iter().filter(|group| !is_known(group)).cloned().partition(|group| {
            let first = &group.titles[0];
            let described = is_described(group);
            (by_length.contains(first) && !described)
                || (in_a_row.contains(first) && (!described || has_a_part(group, &all, &counts)))
        });

    // The filed groups come from all groups: a film that plays two other titles in a row counts as a play-all.
    let filed: Vec<&Group> =
        all.iter().filter(|group| group.titles.iter().any(|title| settled.titles.contains(title))).collect();
    // The versions beside them: by name, or by their parts, also where the answers leave them out (`Settled.passed`). A
    // play-all of the film and an extra is none.
    let versions: Vec<&Group> = all
        .iter()
        .filter(|group| {
            is_version(group)
                || (group.seconds >= REPEAT_LONG_S
                    && !is_described(group)
                    && !in_a_row.contains(&group.titles[0])
                    && filed.iter().any(|whole| repeats(group, whole)))
        })
        .collect();
    let seconds_of = |title: &u32| disc.titles.get(title).and_then(|title| title.seconds);
    let filed_seconds: Vec<u32> = settled.titles.iter().filter_map(seconds_of).collect();
    let all_episodes: Option<u32> = match settled.numbered {
        [] | [_] => None,
        numbered => numbered.iter().map(seconds_of).sum(),
    };
    let is_a_piece = |group: &Group| {
        let of_a_show = !settled.numbered.is_empty();
        !of_a_show && group.seconds < REPEAT_LONG_S && versions.iter().any(|whole| lies_in(group, whole))
    };
    let (mut parts, mut pieces, mut and_more) = (Vec::new(), Vec::new(), Vec::new());
    let (mut as_long, mut all_episodes_long) = (Vec::new(), Vec::new());
    let mut rest = Vec::new();
    for group in left {
        let reason = if is_described(&group) {
            &mut rest
        } else if disc.is_dvd {
            if filed_seconds.iter().any(|&filed| filed.abs_diff(group.seconds) <= DURATION_MATCH_S) {
                &mut as_long
            } else if all_episodes.is_some_and(|sum| plays_all(group.seconds, sum)) {
                &mut all_episodes_long
            } else {
                &mut rest
            }
        } else if filed.iter().any(|whole| repeats(&group, whole)) {
            &mut parts
        } else if is_a_piece(&group) {
            &mut pieces
        } else if filed.iter().any(|title| lies_in(title, &group)) {
            &mut and_more
        } else {
            &mut rest
        };
        reason.push(group);
    }

    // A part of a part lies in the longest one too, so each is held against all that are left at this point.
    let (inside, extras): (Vec<Group>, Vec<Group>) = rest.iter().cloned().partition(|group| {
        !disc.is_dvd
            && !is_described(group)
            && rest.iter().any(|other| other.seconds > group.seconds && lies_in(group, other))
    });

    let evidence = [
        no_extras(&parts, "it is a part of what is filed", "they are parts of what is filed"),
        no_extras(
            &pieces,
            "it is a part of another version of the movie",
            "they are parts of another version of the movie",
        ),
        no_extras(&and_more, "it plays all of what is filed and more", "they play all of what is filed and more"),
        no_extras(&as_long, "it is as long as what is filed", "they are as long as what is filed"),
        no_extras(&all_episodes_long, "it plays all episodes", "they play all episodes"),
        no_extras(&inside, "it is in an extra", "they are in an extra"),
        no_extras(&play_alls, "it is a play-all", "they are play-alls"),
    ];
    Sifted { extras, evidence: evidence.into_iter().flatten().collect(), loops }
}

/// A title without a sound stream, or with one clip repeated. The chapter test of `kind::is_menu_loop` would also hit a
/// reel of short scenes, so it is left out here (the what-to-keep design, part 9.5).
fn is_loop(title: &Title) -> bool {
    title.streams_of(StreamKind::Audio).is_empty()
        || (title.segments.len() >= 2 && title.segments.iter().all(|&segment| segment == title.segments[0]))
}

/// Whether the disc's own label calls the title the film, read only where Java was in use, as `movie::by_labels` does.
fn has_film_label(disc: &Disc, number: u32) -> bool {
    let comment = disc.titles.get(&number).and_then(|title| title.comment.as_deref());
    disc.java_in_use && comment.is_some_and(|comment| parse_label(number, comment).is_some())
}

/// Whether a Blu-ray's `group` only repeats `filed` (KP6-R1): from `REPEAT_LONG_S` on by `shorter`, below it when all
/// its parts are in `filed`.
fn repeats(group: &Group, filed: &Group) -> bool {
    if group.seconds >= REPEAT_LONG_S {
        shorter(group, filed, false) != Shorter::Other
    } else {
        lies_in(group, filed)
    }
}

/// Whether one of the other groups that passes `test` is a part of `whole`: its segments are one stretch of it. A group
/// whose segment map MakeMKV cut off is no part, as for `kind::play_all`. For a Blu-ray only.
fn has_a_part(whole: &Group, all: &[Group], test: &dyn Fn(&Group) -> bool) -> bool {
    all.iter().any(|group| !group.truncated && is_a_stretch_of(group, whole) && test(group))
}

/// Whether `whole` plays every segment of `group`. Never for a group without segments, or one whose segment map
/// MakeMKV cut off: nobody knows what else it plays.
fn lies_in(group: &Group, whole: &Group) -> bool {
    !group.truncated
        && !group.segments.is_empty()
        && group.segments.iter().all(|segment| whole.segments.contains(segment))
}

/// Whether a DVD's title of this length plays all episodes, which last `sum` seconds together.
fn plays_all(seconds: u32, sum: u32) -> bool {
    u64::from(seconds.abs_diff(sum)) * 100 <= u64::from(sum) * ALL_EPISODES_PERCENT
}

/// The sentence of the titles that are a loop (`Selected.loops`), for the note of a plan with extras; None without one.
/// Def: what-to-keep plan 6, T3. Use: `plan::loops_note`.
pub(super) fn loops_words(loops: &[u32]) -> Option<String> {
    const WHY: &str = "no sound, or one clip repeated";
    no_extra_titles(loops.iter().copied().collect(), WHY, WHY)
}

/// `no_extra_titles` of every title of `groups`.
fn no_extras(groups: &[Group], one: &str, several: &str) -> Option<String> {
    no_extra_titles(groups.iter().flat_map(|group| group.titles.iter().copied()).collect(), one, several)
}

/// "title 4 is no extra: it is ..." or "titles 4, 7 and 9 are no extras: they are ..."; None without a title.
fn no_extra_titles(titles: BTreeSet<u32>, one: &str, several: &str) -> Option<String> {
    let titles: Vec<String> = titles.iter().map(u32::to_string).collect();
    match titles.as_slice() {
        [] => None,
        [only] => Some(format!("title {only} is no extra: {one}")),
        [others @ .., last] => Some(format!("titles {} and {last} are no extras: {several}", others.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;
    use crate::plan::fixtures::{disc_of, BLURAY, DVD, DVD_VIDEO, ENG_AC3, VIDEO};
    use crate::testsupport::{scan_text, scan_text_with_messages};

    /// `Settings::default().minlength_s`.
    const MINLENGTH_S: u32 = 120;
    /// The film's length on the made-up discs.
    const FILM_S: u32 = 6000;

    /// A made-up title.
    #[derive(Clone)]
    struct Made {
        seconds: Option<u32>,
        segments: String,
        chapters: &'static str,
        comment: Option<&'static str>,
        sound: bool,
    }

    /// A title of this length with this segment map, four chapters, sound and no label.
    fn title(seconds: u32, segments: &str) -> Made {
        Made { seconds: Some(seconds), segments: segments.to_string(), chapters: "4", comment: None, sound: true }
    }

    fn clock(seconds: u32) -> String {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    }

    /// The scan of a made-up disc whose title `n`, counted from 0, has playlist `0000n.mpls`, or on a DVD the title
    /// number `n` + 1. A disc with labels has Java in use.
    fn made(kind: &[(u32, &str)], rows: &[Made]) -> Disc {
        let dvd = kind == DVD;
        let sources: Vec<String> =
            (0..rows.len()).map(|n| if dvd { format!("{:02}", n + 1) } else { format!("{n:05}.mpls") }).collect();
        let lengths: Vec<Option<String>> = rows.iter().map(|row| row.seconds.map(clock)).collect();
        let attrs: Vec<Vec<(u32, &str)>> = rows
            .iter()
            .zip(sources.iter().zip(&lengths))
            .map(|(row, (source, length))| {
                let mut list = vec![
                    (8, row.chapters),
                    (if dvd { 24 } else { 16 }, source.as_str()),
                    (26, row.segments.as_str()),
                ];
                list.extend(length.as_deref().map(|length| (9, length)));
                list.extend(row.comment.map(|comment| (49, comment)));
                list
            })
            .collect();
        let streams: Vec<Vec<(u32, &[(u32, &str)])>> = rows
            .iter()
            .map(|row| {
                let mut list = vec![(0, if dvd { DVD_VIDEO } else { VIDEO })];
                list.extend(row.sound.then_some((1, ENG_AC3)));
                list
            })
            .collect();
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = (0u32..)
            .zip(attrs.iter().zip(&streams))
            .map(|(number, (attrs, streams))| (number, attrs.as_slice(), streams.as_slice()))
            .collect();
        disc_of(&match rows.iter().any(|row| row.comment.is_some()) {
            true => scan_text_with_messages("1.18.2", true, kind, &titles),
            false => scan_text(kind, &titles),
        })
    }

    /// A TheDiscDB record that describes these titles of `disc`: the title, its item's type and its item's name.
    fn record(disc: &Disc, items: &[(u32, &str, &str)]) -> DiscDbRecord {
        let titles: Vec<Value> = items
            .iter()
            .map(|(number, item_type, name)| {
                let title = &disc.titles[number];
                // TheDiscDB names a DVD's title by its number there.
                let source = title.source_file.as_ref().or(title.dvd_title.as_ref());
                json!({"index": number, "source_file": source, "segment_map": title.segment_map,
                    "duration": clock(title.seconds.unwrap()), "item": {"title": name, "type": item_type}})
            })
            .collect();
        let record: DiscDbRecord = serde_json::from_value(json!({ "titles": titles })).unwrap();
        assert_eq!(match_titles(&record, disc).len(), items.len(), "every item matches its title");
        record
    }

    /// `select` on a film's disc: title 0 is the film.
    fn beside_the_film(disc: &Disc, record: Option<&DiscDbRecord>) -> Selected {
        select(disc, record, &Settled { titles: &[0], numbered: &[], passed: &BTreeSet::new() }, MINLENGTH_S)
    }

    fn numbers(selected: &Selected) -> Vec<u32> {
        selected.extras.iter().map(|extra| extra.title).collect()
    }

    fn other(title: u32) -> Extra {
        Extra { title, kind: ExtraKind::Other, name: None }
    }

    /// The first `count` orders of the parts 1 to 5 but for `1,2,3,4,5` itself.
    fn orders(count: usize) -> Vec<String> {
        (12346..=54321u32)
            .map(|digits| digits.to_string())
            .filter(|digits| "12345".chars().all(|part| digits.contains(part)))
            .map(|digits| digits.chars().map(String::from).collect::<Vec<_>>().join(","))
            .take(count)
            .collect()
    }

    #[test]
    fn every_other_title_of_a_film_s_disc_is_an_extra() {
        let disc = made(BLURAY, &[title(FILM_S, "1"), title(720, "2"), title(180, "3"), title(3000, "4")]);
        assert_eq!(
            beside_the_film(&disc, None),
            Selected { extras: vec![other(1), other(2), other(3)], evidence: vec![], loops: vec![] }
        );
    }

    #[test]
    fn a_title_made_of_the_film_s_own_parts_is_no_extra() {
        let mut rows = vec![title(FILM_S, "1,2,3,4,5")];
        rows.extend(orders(40).iter().map(|segments| title(FILM_S, segments)));
        rows.push(title(FILM_S, "1,9,3"));
        assert_eq!(rows.len(), 42);
        let all: Vec<String> = (1..41).map(|number| number.to_string()).collect();
        let sentence = format!("titles {} and 41 are no extras: they are parts of what is filed", all.join(", "));
        assert_eq!(
            beside_the_film(&made(BLURAY, &rows), None),
            Selected { extras: vec![], evidence: vec![sentence], loops: vec![] }
        );

        // One part in five is less than a quarter.
        let disc = made(BLURAY, &[title(FILM_S, "1,2,3,4,5"), title(FILM_S, "1,6,7,8,9")]);
        assert_eq!(beside_the_film(&disc, None).extras, vec![other(1)]);
    }

    #[test]
    fn a_short_title_is_a_repeat_only_when_all_its_parts_are_the_film_s() {
        let rows = [title(FILM_S, "1,2,3,4,5"), title(600, "3,4"), title(600, "4"), title(600, "3,9")];
        let found = beside_the_film(&made(BLURAY, &rows), None);
        assert_eq!(found.extras, vec![other(3)]);
        assert_eq!(found.evidence, vec!["titles 1 and 2 are no extras: they are parts of what is filed"]);
    }

    #[test]
    fn from_45_minutes_on_a_quarter_of_the_parts_makes_a_repeat() {
        let rows = [title(FILM_S, "1,2,3,4,5"), title(REPEAT_LONG_S - 1, "1,9"), title(REPEAT_LONG_S, "2,8")];
        let found = beside_the_film(&made(BLURAY, &rows), None);
        assert_eq!(found.extras, vec![other(1)]);
        assert_eq!(found.evidence, vec!["title 2 is no extra: it is a part of what is filed"]);
    }

    #[test]
    fn a_piece_of_a_version_that_is_not_filed_is_no_extra() {
        let rows = [title(FILM_S, "1,2,3,4,5"), title(5400, "1,2,3,8"), title(600, "8"), title(600, "9")];
        let disc = made(BLURAY, &rows);
        let version = "title 1 is no extra: it is a part of what is filed";
        let piece = "title 2 is no extra: it is a part of another version of the movie";
        let found = beside_the_film(&disc, None);
        assert_eq!((numbers(&found), found.evidence), (vec![3], vec![version.to_string(), piece.to_string()]));
        // The answers leave the version out, so it is passed over.
        let settled = Settled { titles: &[0], numbered: &[], passed: &BTreeSet::from([1]) };
        let found = select(&disc, None, &settled, MINLENGTH_S);
        assert_eq!((numbers(&found), found.evidence), (vec![3], vec![piece.to_string()]));
        // A piece that TheDiscDB describes is an extra.
        let record = record(&disc, &[(2, "DeletedScene", "The Long Walk")]);
        assert_eq!(numbers(&beside_the_film(&disc, Some(&record))), vec![2, 3]);
    }

    #[test]
    fn a_piece_of_a_named_version_is_no_extra() {
        // Title 1 is a main movie and title 3 has a label; no one title plays both parts of title 5.
        let rows = [
            title(FILM_S, "1,2,3"),
            title(FILM_S + 600, "1,2,3,9"),
            title(600, "9"),
            Made { comment: Some("FPL_MainFeature_EXT"), ..title(FILM_S, "1,7,3") },
            title(600, "7"),
            title(600, "7,10"),
        ];
        let disc = made(BLURAY, &rows);
        let record = record(&disc, &[(0, "MainMovie", "The Film"), (1, "MainMovie", "The Film (Extended)")]);
        let found = beside_the_film(&disc, Some(&record));
        assert_eq!(found.extras, vec![other(5)]);
        let sentence = "titles 2 and 4 are no extras: they are parts of another version of the movie";
        assert_eq!(found.evidence, vec![sentence]);
    }

    #[test]
    fn the_film_and_an_extra_in_a_row_are_no_version_of_it() {
        let disc = made(BLURAY, &[title(FILM_S, "1"), title(600, "8"), title(FILM_S + 600, "1,8")]);
        assert_eq!(beside_the_film(&disc, None).extras, vec![other(1)]);
        let settled = Settled { titles: &[0], numbered: &[], passed: &BTreeSet::from([2]) };
        assert_eq!(select(&disc, None, &settled, MINLENGTH_S).extras, vec![other(1)]);
    }

    #[test]
    fn a_show_s_disc_has_no_versions_whose_pieces_are_left_out() {
        // Title 2 plays a logo, both episodes and the gag reel; one part in four is an episode's.
        let rows = [title(1300, "1"), title(1310, "2"), title(2920, "90,1,2,5"), title(300, "5")];
        let disc = made(BLURAY, &rows);
        let settled = Settled { titles: &[0, 1], numbered: &[0, 1], passed: &BTreeSet::new() };
        let found = select(&disc, None, &settled, MINLENGTH_S);
        assert_eq!(found.extras, vec![other(3)]);
        assert_eq!(found.evidence, vec!["title 2 is no extra: it is a part of what is filed"]);
        assert_eq!(suggested(&disc, &[0, 1], &[2, 3]), BTreeSet::from([3]));
    }

    #[test]
    fn what_plays_all_of_a_filed_title_and_more_is_no_extra() {
        let mut rows = ["1", "2", "3", "4"].map(|part| title(1300, part)).to_vec();
        rows.extend([title(5230, "90,1,2,3,4"), title(1330, "91,1"), title(300, "5")]);
        let disc = made(BLURAY, &rows);
        let episodes = [0, 1, 2, 3];
        let settled = Settled { titles: &episodes, numbered: &episodes, passed: &BTreeSet::new() };
        let found = select(&disc, None, &settled, MINLENGTH_S);
        assert_eq!(found.extras, vec![other(6)]);
        assert_eq!(found.evidence, vec!["titles 4 and 5 are no extras: they play all of what is filed and more"]);
        assert_eq!(suggested(&disc, &episodes, &[4, 5, 6]), BTreeSet::from([6]));

        let settled = Settled { titles: &[0], numbered: &[0], ..settled };
        let disc = made(BLURAY, &[title(1300, "1"), title(1330, "90,1")]);
        let found = select(&disc, None, &settled, MINLENGTH_S);
        assert_eq!(found.extras, vec![]);
        assert_eq!(found.evidence, vec!["title 1 is no extra: it plays all of what is filed and more"]);
        assert_eq!(suggested(&disc, &[0], &[1]), BTreeSet::new());

        // Nobody knows what else an episode with a cut-off map plays.
        let disc = made(BLURAY, &[title(1300, "1,..."), title(1330, "90,1")]);
        assert_eq!(select(&disc, None, &settled, MINLENGTH_S).extras, vec![other(1)]);
        assert_eq!(suggested(&disc, &[0], &[1]), BTreeSet::from([1]));
    }

    #[test]
    fn a_title_whose_parts_are_not_all_known_is_no_repeat() {
        // Titles 1 and 3 have a map that MakeMKV cut off, title 4 has none.
        let rows = [
            title(FILM_S, "1,2,3,4,5"),
            title(600, "3,4,..."),
            title(900, "21,22,23"),
            title(300, "21,22,..."),
            title(400, ""),
        ];
        let found = beside_the_film(&made(BLURAY, &rows), None);
        assert_eq!((numbers(&found), found.evidence), (vec![1, 2, 3, 4], vec![]));
    }

    #[test]
    fn a_film_that_plays_other_titles_in_a_row_is_still_what_is_filed() {
        let disc = made(BLURAY, &[title(FILM_S, "1,2"), title(3000, "1"), title(600, "2")]);
        let found = beside_the_film(&disc, None);
        assert_eq!(found.extras, vec![]);
        assert_eq!(found.evidence, vec!["titles 1 and 2 are no extras: they are parts of what is filed"]);
    }

    #[test]
    fn a_described_title_is_an_extra_also_when_it_shares_a_part() {
        let disc = made(BLURAY, &[title(FILM_S, "1,2,3,4,5"), title(600, "3,4")]);
        let record = record(&disc, &[(1, "DeletedScene", " The Long Walk ")]);
        assert_eq!(
            beside_the_film(&disc, Some(&record)).extras,
            vec![Extra { title: 1, kind: ExtraKind::DeletedScene, name: Some("The Long Walk".to_string()) }]
        );
    }

    #[test]
    fn thediscdb_s_types_give_the_folders() {
        let types = ["Featurette", "DeletedScene", "Trailer", "Extra", "Interview", "Episode"];
        let mut rows = vec![title(FILM_S, "1")];
        rows.extend((2..8).map(|part| title(300, &part.to_string())));
        let disc = made(BLURAY, &rows);
        let items: Vec<(u32, &str, &str)> = (1u32..).zip(types).map(|(number, name)| (number, name, " ")).collect();
        let record = record(&disc, &items);
        assert_eq!(record.titles[4].item.as_ref().unwrap().item_type, ItemType::Unknown);
        let found = beside_the_film(&disc, Some(&record));
        let folders: Vec<&str> = found.extras.iter().map(|extra| extra.kind.folder()).collect();
        assert_eq!(folders, ["Featurettes", "Deleted Scenes", "Trailers", "Other", "Other", "Other"]);
        assert!(found.extras.iter().all(|extra| extra.name.is_none()), "a name of spaces is none");
        assert_eq!(ExtraKind::of(None), ExtraKind::Other);
        let kinds: Vec<ExtraKind> = found.extras[..4].iter().map(|extra| extra.kind).collect();
        assert_eq!(json!(kinds), json!(["featurette", "deleted_scene", "trailer", "other"]));
    }

    #[test]
    fn a_reel_with_many_chapters_is_an_extra_and_a_loop_is_not() {
        let rows = [
            title(FILM_S, "1"),
            Made { chapters: "12", ..title(300, "2") },
            Made { sound: false, ..title(300, "3") },
            title(300, "7,7,7"),
        ];
        assert_eq!(
            beside_the_film(&made(BLURAY, &rows), None),
            Selected { extras: vec![other(1)], evidence: vec![], loops: vec![2, 3] }
        );
    }

    #[test]
    fn what_is_settled_is_never_named_as_a_loop() {
        // A silent film, a second playlist of its parts, and a silent title that the user called not wanted.
        let rows = [
            Made { sound: false, ..title(FILM_S, "1,2,3,4,5") },
            title(FILM_S, "2,1,3,4,5"),
            Made { sound: false, ..title(300, "6") },
        ];
        let settled = Settled { titles: &[0], numbered: &[], passed: &BTreeSet::from([2]) };
        let found = select(&made(BLURAY, &rows), None, &settled, MINLENGTH_S);
        let evidence = vec!["title 1 is no extra: it is a part of what is filed".to_string()];
        assert_eq!(found, Selected { extras: vec![], evidence, loops: vec![] });
    }

    #[test]
    fn a_play_all_and_a_part_of_a_longer_extra_are_none() {
        let disc = made(BLURAY, &[title(FILM_S, "1"), title(300, "11"), title(400, "12"), title(700, "11,12")]);
        let found = beside_the_film(&disc, None);
        assert_eq!(found.extras, vec![other(1), other(2)]);
        assert_eq!(found.evidence, vec!["title 3 is no extra: it is a play-all"]);

        let disc = made(BLURAY, &[title(FILM_S, "1"), title(900, "21,22,23"), title(300, "22")]);
        let found = beside_the_film(&disc, None);
        assert_eq!(found.extras, vec![other(1)]);
        assert_eq!(found.evidence, vec!["title 2 is no extra: it is in an extra"]);
    }

    #[test]
    fn a_described_play_all_stays_when_its_parts_have_no_name() {
        let disc = made(BLURAY, &[title(FILM_S, "1"), title(300, "11"), title(400, "12"), title(700, "11,12")]);
        let named = |title: u32, name: &str| Extra { title, kind: ExtraKind::Featurette, name: Some(name.to_string()) };

        let whole_alone = record(&disc, &[(3, "Featurette", "The Documentary")]);
        let found = beside_the_film(&disc, Some(&whole_alone));
        assert_eq!(found.extras, vec![named(3, "The Documentary")]);
        assert_eq!(found.evidence, vec!["titles 1 and 2 are no extras: they are in an extra"]);

        let with_a_part = record(&disc, &[(1, "Featurette", "Part One"), (3, "Featurette", "The Documentary")]);
        let found = beside_the_film(&disc, Some(&with_a_part));
        assert_eq!(found.extras, vec![named(1, "Part One"), other(2)]);
        assert_eq!(found.evidence, vec!["title 3 is no extra: it is a play-all"]);
    }

    #[test]
    fn a_play_all_of_what_is_filed_is_no_extra_even_with_a_name() {
        let disc = made(BLURAY, &[title(1300, "1"), title(1310, "2"), title(2610, "1,2"), title(300, "3")]);
        let record = record(&disc, &[(2, "Extra", "Play All")]);
        let nobody = BTreeSet::new();
        // Both parts are filed; one is filed and the other passed over; one is passed over and the other is an extra.
        let filed = Settled { titles: &[0, 1], numbered: &[0, 1], passed: &nobody };
        let one_passed = Settled { titles: &[0], numbered: &[0], passed: &BTreeSet::from([1]) };
        let only_passed = Settled { titles: &[3], numbered: &[3], passed: &BTreeSet::from([1]) };
        let found = [filed, one_passed, only_passed].map(|settled| {
            let found = select(&disc, Some(&record), &settled, MINLENGTH_S);
            (numbers(&found), found.evidence)
        });
        let sentence = vec!["title 2 is no extra: it is a play-all".to_string()];
        assert_eq!(found, [(vec![3], sentence.clone()), (vec![3], sentence.clone()), (vec![0], sentence)]);
    }

    #[test]
    fn a_described_title_with_a_cut_off_map_is_no_part_of_a_play_all() {
        // Nobody knows what else title 4 plays, so the described play-all stays.
        let mut rows = vec![title(FILM_S, "1"), title(300, "11"), title(400, "12"), title(700, "11,12")];
        rows.push(title(350, "11,..."));
        let disc = made(BLURAY, &rows);
        let record = record(&disc, &[(3, "Featurette", "The Documentary"), (4, "Featurette", "Part One")]);
        assert_eq!(numbers(&beside_the_film(&disc, Some(&record))), vec![3, 4]);
    }

    #[test]
    fn a_described_play_all_of_a_labelled_variant_is_no_extra() {
        // Only its label says that title 1 is a variant of the film.
        let mut rows = [title(FILM_S, "1"), title(300, "11"), title(400, "12"), title(700, "11,12")];
        rows[1].comment = Some("FPL_MainFeature_Narrative");
        let disc = made(BLURAY, &rows);
        let record = record(&disc, &[(3, "Extra", "Play All")]);
        let found = beside_the_film(&disc, Some(&record));
        assert_eq!(found.extras, vec![other(2)]);
        assert_eq!(found.evidence, vec!["title 3 is no extra: it is a play-all"]);
    }

    #[test]
    fn a_title_without_a_length_is_neither_an_extra_nor_a_loop() {
        let rows = [
            title(FILM_S, "1"),
            Made { seconds: None, ..title(0, "2") },
            Made { seconds: None, sound: false, ..title(0, "3") },
        ];
        let settled = Settled { titles: &[0], numbered: &[], passed: &BTreeSet::new() };
        let nothing = Selected { extras: vec![], evidence: vec![], loops: vec![] };
        assert_eq!(select(&made(BLURAY, &rows), None, &settled, 0), nothing);
    }

    #[test]
    fn the_same_title_twice_is_one_extra() {
        let disc = made(BLURAY, &[title(FILM_S, "1"), title(300, "2"), title(300, "2"), title(300, "3")]);
        assert_eq!(beside_the_film(&disc, None).extras, vec![other(1), other(3)]);
        let record = record(&disc, &[(2, "Trailer", "Teaser")]);
        let teaser = Extra { title: 2, kind: ExtraKind::Trailer, name: Some("Teaser".to_string()) };
        assert_eq!(beside_the_film(&disc, Some(&record)).extras, vec![teaser, other(3)]);
    }

    /// A DVD with three episodes, titles 0 to 2, and four other titles. Every title counts its segments from 1.
    fn episodes_on_a_dvd() -> Disc {
        made(DVD, &[1300, 1310, 1320, 3950, 2620, 1311, 700].map(|seconds| title(seconds, "1,2")))
    }

    #[test]
    fn a_dvd_goes_by_length() {
        let disc = episodes_on_a_dvd();
        let passed = BTreeSet::new();
        let settled = Settled { titles: &[0, 1, 2], numbered: &[0, 1, 2], passed: &passed };
        let evidence = vec![
            "title 5 is no extra: it is as long as what is filed".to_string(),
            "title 3 is no extra: it plays all episodes".to_string(),
        ];
        assert_eq!(
            select(&disc, None, &settled, MINLENGTH_S),
            Selected { extras: vec![other(4), other(6)], evidence, loops: vec![] }
        );
        let found = select(&disc, None, &Settled { numbered: &[0, 1], ..settled }, MINLENGTH_S);
        assert_eq!(numbers(&found), vec![3, 6]);
    }

    #[test]
    fn a_dvd_s_limits_are_two_seconds_and_five_in_a_hundred() {
        let lengths = [1000, 1000, 1002, 1003, 1899, 1900, 2100, 2101];
        let disc = made(DVD, &lengths.map(|seconds| title(seconds, "1")));
        let settled = Settled { titles: &[0, 1], numbered: &[0, 1], passed: &BTreeSet::new() };
        let found = select(&disc, None, &settled, MINLENGTH_S);
        assert_eq!(numbers(&found), vec![3, 4, 7]);
        // One episode alone is no sum.
        let found = select(&disc, None, &Settled { titles: &[0], numbered: &[0], ..settled }, MINLENGTH_S);
        assert_eq!(numbers(&found), vec![3, 4, 5, 6, 7]);
    }

    #[test]
    fn a_dvd_s_play_all_of_two_making_of_films_is_no_extra() {
        let disc = made(DVD, &[FILM_S, 1200, 1250, 2450].map(|seconds| title(seconds, "1,2")));
        let found = beside_the_film(&disc, None);
        assert_eq!(found.extras, vec![other(1), other(2)]);
        assert_eq!(found.evidence, vec!["title 3 is no extra: it is a play-all"]);

        // A described one is believed, also when a part of it is described too.
        let named = |title: u32, name: &str| Extra { title, kind: ExtraKind::Featurette, name: Some(name.to_string()) };
        let whole = (3, "Featurette", "The Documentary");
        let found = beside_the_film(&disc, Some(&record(&disc, &[whole])));
        assert_eq!(found.extras, vec![other(1), other(2), named(3, "The Documentary")]);
        assert_eq!(found.evidence, Vec::<String>::new());
        let found = beside_the_film(&disc, Some(&record(&disc, &[(1, "Featurette", "Part One"), whole])));
        assert_eq!(found.extras, vec![named(1, "Part One"), other(2), named(3, "The Documentary")]);
    }

    #[test]
    fn a_dvd_s_play_all_of_two_of_four_episodes_is_no_extra() {
        let disc = made(DVD, &[1300, 1310, 1320, 1330, 2610, 700].map(|seconds| title(seconds, "1,2")));
        let episodes = [0, 1, 2, 3];
        let settled = Settled { titles: &episodes, numbered: &episodes, passed: &BTreeSet::new() };
        let evidence = vec!["title 4 is no extra: it is a play-all".to_string()];
        let found = select(&disc, None, &settled, MINLENGTH_S);
        assert_eq!(found, Selected { extras: vec![other(5)], evidence, loops: vec![] });
        assert_eq!(suggested(&disc, &episodes, &[4, 5]), BTreeSet::from([5]));
    }

    #[test]
    fn an_episode_without_a_length_leaves_no_sum_of_all() {
        // Title 3 is a little longer than the two others together, or it would be their play-all by length.
        let rows = [title(1000, "1"), Made { seconds: None, ..title(0, "1") }, title(1000, "1"), title(2050, "1")];
        let settled = Settled { titles: &[0, 1, 2], numbered: &[0, 1, 2], passed: &BTreeSet::new() };
        assert_eq!(select(&made(DVD, &rows), None, &settled, MINLENGTH_S).extras, vec![other(3)]);
    }

    #[test]
    fn a_show_s_play_all_is_not_suggested_as_an_extra() {
        assert_eq!(suggested(&episodes_on_a_dvd(), &[0, 1, 2], &[3, 6]), BTreeSet::from([6]));
    }

    #[test]
    fn a_suggested_title_may_be_the_second_of_its_group() {
        // The candidate filter passes over title 1 for its chapters, so the show's plan names title 2.
        let rows = [title(1300, "1"), Made { chapters: "12", ..title(300, "2") }, title(300, "2"), title(60, "3")];
        assert_eq!(suggested(&made(BLURAY, &rows), &[0], &[2, 3]), BTreeSet::from([2, 3]));
    }

    #[test]
    fn a_version_or_variant_of_the_film_is_no_extra() {
        let rows = [
            title(FILM_S, "1,2,3"),
            title(FILM_S + 600, "4,5,6"),
            Made { comment: Some("FPL_MainFeature_SPA"), ..title(FILM_S, "7,8,9") },
            title(600, "10"),
        ];
        let disc = made(BLURAY, &rows);
        assert!(disc.java_in_use);
        let record = record(&disc, &[(0, "MainMovie", "The Film"), (1, "MainMovie", "The Film (Extended)")]);
        let only_the_last = Selected { extras: vec![other(3)], evidence: vec![], loops: vec![] };
        assert_eq!(beside_the_film(&disc, Some(&record)), only_the_last);
        // Without Java MakeMKV's comments are no labels.
        let disc = Disc { java_in_use: false, ..disc };
        assert_eq!(numbers(&beside_the_film(&disc, Some(&record))), vec![2, 3]);
    }

    #[test]
    fn what_the_user_ignored_and_what_is_under_two_minutes_is_no_extra() {
        let disc = made(BLURAY, &[title(FILM_S, "1"), title(600, "2"), title(119, "3"), title(120, "4")]);
        let settled = Settled { titles: &[0], numbered: &[], passed: &BTreeSet::from([1]) };
        let expected = Selected { extras: vec![other(3)], evidence: vec![], loops: vec![] };
        assert_eq!(select(&disc, None, &settled, 120), expected);
    }
}
