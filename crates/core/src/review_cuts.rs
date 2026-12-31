//! A held film's rival titles (phase 4 design, part 9; rulings T44-R1 to T44-R8): each unsettled title's difference
//! from TMDb's running time and, when exactly one title fits it, the proposal of that title as the film and of every
//! other unsettled title as a named cut, with their words on the sheet. No name is ever proposed (Y4-3). And the
//! words for a film the disc holds far too little of (spec 16.1, PU-1). Pure.

use crate::disc::Disc;
use crate::lookup::tmdb::{TmdbIdentity, TmdbKind, TmdbRecord};
use crate::lookup::{within, MOVIE_RUNTIME_TOLERANCE};
use crate::plan::guards::{short_film, ShortFilm, FILM_SHARE_FLOOR_PERCENT};
use crate::plan::kind::candidate_filter;
use crate::plan::{Plan, PlannedRole};
use crate::review_doc::{DocTitle, Item, ItemKind};
use crate::review_tv::{EXTRA, NOT_WANTED};
use crate::settings::Settings;

/// A title's difference from TMDb's running time (T44-R6): `minutes` is the title's length less TMDb's, rounded to the
/// nearest whole minute and signed; `tmdb_minutes` is TMDb's. Def: phase 4 pull request 4, Task 1. Use: the title
/// item's `tmdb_diff`, core's render of its row (`diff_words`), and which title of a disc that was copied whole is
/// likely the movie (`review_flow`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TmdbDiff {
    pub minutes: i64,
    pub tmdb_minutes: u32,
}

/// The word of a proposed film and of a proposed named cut (T44-R6).
pub(crate) const PROPOSED_FILM: &str = "feature";
pub(crate) const PROPOSED_CUT: &str = "cut";

/// TMDb's running time of the film the sheet is built for (T44-R3): `record`'s runtime when the record is `film`, a
/// film's identity; None for any other record, a record with no runtime, or no record.
pub(crate) fn film_runtime(record: Option<&TmdbRecord>, film: Option<TmdbIdentity>) -> Option<u32> {
    let film = film.filter(|film| film.kind == TmdbKind::Movie)?;
    record.filter(|record| record.identity == film).and_then(|record| record.runtime).filter(|minutes| *minutes > 0)
}

/// Whether a title of `seconds` is as long as TMDb's `runtime_min`. Use: `propose`, and which title of a disc that was
/// copied whole is likely the movie (`review_flow`).
pub(crate) fn fits(seconds: u32, runtime_min: u32) -> bool {
    within(f64::from(seconds), f64::from(runtime_min) * 60.0, MOVIE_RUNTIME_TOLERANCE)
}

/// How far a title of `seconds` is from TMDb's `runtime_min`. Use: `propose`, and the sheet of a disc that was copied
/// whole, which proposes nothing (RF-E28).
pub(crate) fn diff_of(seconds: u32, runtime_min: u32) -> TmdbDiff {
    let minutes = ((i64::from(seconds) - i64::from(runtime_min) * 60) as f64 / 60.0).round() as i64;
    TmdbDiff { minutes, tmdb_minutes: runtime_min }
}

/// The title item of `title` when it is a ripped title whose role is not settled (T44-R2): it stands as the film or as
/// an episode. So is an extra on the sheet that is as long as the film (`fits`), since the film may be among them
/// (KP6-R12); any other extra is settled. A title never extracted is no ripped title.
fn unsettled(title: &mut DocTitle, fits: bool) -> Option<&mut Item> {
    if title.not_extracted {
        return None;
    }
    let item = title.items.iter_mut().find(|item| item.kind == ItemKind::Title)?;
    let is_open = matches!(item.stands.as_str(), "feature" | "episode") || (fits && item.stands == EXTRA);
    is_open.then_some(item)
}

/// An extra on a film's sheet that is settled, however long it is: nothing is suggested for it. Use: `propose`.
pub(crate) struct SettledExtra {
    pub key: String,
    pub seconds: Option<u32>,
    /// The user called it an extra; else lazymkv made it one after a copy of the whole disc.
    pub by_the_user: bool,
}

/// Fills `proposed` and `tmdb_diff` on the title items of `titles` that have no settled role (T44-R2, R4, R5) and gives
/// the sentence the titles point adds; None, and nothing filled, with fewer than two such titles. A title with no
/// length has no difference, and then nothing is proposed. The caller gives the extras that are settled as `extras`
/// and not among `titles` (KP6-E18, KP6-E21): the sentence names those that fit when no title does. Def: phase 4 pull
/// request 4, Task 1.
pub(crate) fn propose<'a>(
    titles: impl IntoIterator<Item = &'a mut DocTitle>,
    runtime_min: u32,
    extras: &[SettledExtra],
) -> Option<String> {
    let fits = |seconds: u32| fits(seconds, runtime_min);
    let mut open: Vec<(String, Option<u32>, &mut Item)> = titles
        .into_iter()
        .filter_map(|title| {
            let (key, seconds) = (title.key.clone(), title.seconds);
            unsettled(title, seconds.is_some_and(fits)).map(|item| (key, seconds, item))
        })
        .collect();
    if open.len() < 2 {
        return None;
    }
    let no_length = open.iter().any(|(_, seconds, _)| seconds.is_none());
    let fitting: Vec<usize> = (0..open.len()).filter(|at| open[*at].1.is_some_and(fits)).collect();
    let chosen = match fitting.as_slice() {
        [one] if !no_length => Some(*one),
        _ => None,
    };
    for (at, (_, seconds, item)) in open.iter_mut().enumerate() {
        let Some(seconds) = seconds else { continue };
        item.tmdb_diff = Some(diff_of(*seconds, runtime_min));
        if let Some(chosen) = chosen {
            item.proposed = Some(if at == chosen { PROPOSED_FILM } else { PROPOSED_CUT }.to_string());
        }
    }
    let why = match (chosen, no_length, fitting.len()) {
        (Some(chosen), _, _) => format!(
            "Title {} fits it and is suggested as the movie; each other title is suggested as a named cut, and you \
             type its name.",
            open[chosen].0
        ),
        (None, true, _) => "A title has no length, so nothing is suggested.".to_string(),
        (None, false, 0) => {
            let fitting: Vec<&SettledExtra> = extras.iter().filter(|extra| extra.seconds.is_some_and(fits)).collect();
            extras_that_fit(&fitting).unwrap_or_else(|| "No title fits it, so nothing is suggested.".to_string())
        }
        (None, false, n) => format!("{n} titles fit it, so nothing is suggested."),
    };
    Some(format!("TMDb gives this movie {runtime_min} min. {why}"))
}

/// The sentence that names the settled extras `fitting` the running time; None for none. One that the user called an
/// extra is named before any other, since that word is the user's to take back.
fn extras_that_fit(fitting: &[&SettledExtra]) -> Option<String> {
    let by_the_user = fitting.iter().any(|extra| extra.by_the_user);
    let keys: Vec<&str> =
        fitting.iter().filter(|extra| extra.by_the_user == by_the_user).map(|extra| extra.key.as_str()).collect();
    match (keys.as_slice(), by_the_user) {
        ([], _) => None,
        ([key], true) => Some(format!("Title {key} fits it, but you called it an extra.")),
        ([key], false) => Some(format!("Title {key} fits it, but it is kept as an extra.")),
        (keys, true) => Some(format!("Titles {} fit it, but you called them extras.", all_of(keys))),
        (keys, false) => Some(format!("Titles {} fit it, but they are kept as extras.", all_of(keys))),
    }
}

/// `a and b`, or `a, b and c`.
fn all_of(keys: &[&str]) -> String {
    match keys {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => keys.concat(),
    }
}

/// A difference in words (the row of "New sentences"): `the length TMDb gives`, `9 min longer than TMDb's 119 min` or
/// `3 min shorter than TMDb's 119 min`. Def: phase 4 pull request 4, Task 1. Use: core's render of a title's row
/// (`review_doc`) and the tests.
pub fn diff_words(diff: &TmdbDiff) -> String {
    let tmdb = diff.tmdb_minutes;
    match diff.minutes {
        0 => "the length TMDb gives".to_string(),
        more if more > 0 => format!("{more} min longer than TMDb's {tmdb} min"),
        less => format!("{} min shorter than TMDb's {tmdb} min", less.unsigned_abs()),
    }
}

/// A proposal as the title's row says it: `the movie?` or `a named cut?`; None for an item with no proposal.
pub(crate) fn proposal_words(item: &Item) -> Option<&'static str> {
    match item.proposed.as_deref()? {
        PROPOSED_FILM => Some("the movie?"),
        PROPOSED_CUT => Some("a named cut?"),
        _ => None,
    }
}

/// A length as a message says it: `1 h 46 min`, `2 h` or `46 min`.
pub fn hours_and_minutes(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, rest) => format!("{rest} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, rest) => format!("{hours} h {rest} min"),
    }
}

/// What the sheet says of a film the disc holds far too little of (spec 16.1, PU-1); the disc's part is rounded to the
/// nearest minute.
pub fn short_film_line(short: &ShortFilm) -> String {
    let held = hours_and_minutes(short.seconds.saturating_add(30) / 60);
    let whole = hours_and_minutes(short.runtime_min);
    format!("This disc holds {held} of a movie that runs {whole}. It may be one of two discs.")
}

/// What the sheet says in place of `short_film_line` when the scan has a title long enough to be the film
/// (`long_enough`) that is not filed as it, so that the disc may hold the whole film; the length is rounded the same.
/// `short` has the length of the title that is filed (`as_filed`).
pub(crate) fn longer_title_line(short: &ShortFilm) -> String {
    let filed = hours_and_minutes(short.seconds.saturating_add(30) / 60);
    let whole = hours_and_minutes(short.runtime_min);
    format!(
        "The title filed as the movie runs {filed}, and the movie runs {whole}. Another title on this disc is long \
         enough to be the movie."
    )
}

/// `short` with the length of the longest title that `plan` files as the film. A decision's `short` can hold that of a
/// version that an answer leaves out (`Plan.versions_left_out`), which is not filed (KP3-E35); without one it is the
/// filed length already.
pub(crate) fn as_filed(plan: &Plan, short: ShortFilm) -> ShortFilm {
    if plan.versions_left_out.is_empty() {
        return short;
    }
    let filed = plan.wanted_titles().filter(|title| matches!(title.role, PlannedRole::Feature { .. }));
    ShortFilm { seconds: filed.filter_map(|title| title.seconds).max().unwrap_or(short.seconds), ..short }
}

/// The line on a held film's length, as the sheet and the `needs_review` message say it: `short_film_line`, or
/// `longer_title_line` when the scan has a title long enough to be the film. Def: phase 4b, Task 10. Use: `review_doc`,
/// the engine's messages.
pub fn held_short_line(plan: &Plan, disc: &Disc, settings: &Settings, short: ShortFilm) -> String {
    let long = long_enough(disc, settings, short.runtime_min);
    let held = held_short(plan, short, &long);
    match long.is_empty() {
        true => short_film_line(&held),
        false => longer_title_line(&held),
    }
}

/// The lengths that `held_short_line` says, where `long` are the titles long enough to be the film.
pub(crate) fn held_short(plan: &Plan, short: ShortFilm, long: &[u32]) -> ShortFilm {
    match long.is_empty() {
        true => short,
        false => as_filed(plan, short),
    }
}

/// Whether a title of `seconds` is long enough to be a film that runs `runtime_min`: alone it is no `short_film`.
fn reaches(seconds: u32, runtime_min: u32) -> bool {
    short_film(&[Some(seconds)], Some(runtime_min), FILM_SHARE_FLOOR_PERCENT).is_none()
}

/// The titles of the scan that are long enough to be a film that runs `runtime_min`, by number, of those that pass
/// 8.2's candidate filter: a menu loop is none, however long, nor is a title with no length. A decoy or duplicate
/// playlist is one like any other.
pub(crate) fn long_enough(disc: &Disc, settings: &Settings, runtime_min: u32) -> Vec<u32> {
    let long = |number: &u32| disc.titles[number].seconds.is_some_and(|seconds| reaches(seconds, runtime_min));
    candidate_filter(disc, settings).into_iter().filter(long).collect()
}

/// Whether remembering the film gets at one of `long`, the scan's titles `long_enough` for a film that runs
/// `runtime_min`: none of them was ripped, and the film rules, which plan the disc again under the film's identity,
/// choose a title of such a length (`RuntimeFacts::feature_seconds`). So it does on a disc that was planned as TV and
/// answered as a film; a film plan that left every such title out leaves them out again. A version that an answer
/// leaves out is among those lengths (KP2-R7), and the same answer leaves it out again.
pub(crate) fn remembering_helps(plan: &Plan, titles: &[DocTitle], long: &[u32], runtime_min: u32) -> bool {
    let ripped = titles.iter().any(|title| !title.not_extracted && long.contains(&title.scan_title));
    let left_out = |seconds: u32| plan.versions_left_out.iter().any(|(_, length)| *length == Some(seconds));
    let mut chosen = plan.evidence.runtime.feature_seconds.iter().filter(|seconds| !left_out(**seconds));
    !ripped && !long.is_empty() && chosen.any(|seconds| reaches(*seconds, runtime_min))
}

/// PU-1 for a film the owner names in review, before it is planned: `short_film` over the lengths of the ripped titles
/// that are wanted, whatever they stand as, against that film's running time (`film_runtime`'s). Beside such a title
/// the versions `left_out` by an answer (`Plan.versions_left_out`) count too, as they will in the job's next decision.
pub(crate) fn short_for_film(
    titles: &[DocTitle],
    left_out: &[(u32, Option<u32>)],
    runtime_min: Option<u32>,
) -> Option<ShortFilm> {
    let wanted = |title: &&DocTitle| ![NOT_WANTED, EXTRA].contains(&title.role.as_str());
    let ripped = titles.iter().filter(|title| !title.not_extracted).filter(wanted);
    let mut lengths: Vec<Option<u32>> = ripped.map(|title| title.seconds).collect();
    if !lengths.is_empty() {
        lengths.extend(left_out.iter().map(|(_, seconds)| *seconds));
    }
    short_film(&lengths, runtime_min, FILM_SHARE_FLOOR_PERCENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A title item standing as `stands`.
    fn title(key: &str, seconds: Option<u32>, stands: &str) -> DocTitle {
        DocTitle {
            key: key.to_string(),
            scan_title: 0,
            seconds,
            chapters: None,
            bytes: None,
            segments: None,
            staged_path: None,
            missing_from_copy: false,
            not_extracted: false,
            left_out: None,
            sound_not_listed: false,
            final_path: None,
            role: stands.to_string(),
            items: vec![Item {
                id: format!("{key} title"),
                kind: ItemKind::Title,
                title: 0,
                stream: None,
                path: None,
                describe: String::new(),
                stands: stands.to_string(),
                order_if_kept: None,
                answers: vec!["feature".to_string(), "cut".to_string(), "not_wanted".to_string()],
                evidence: Vec::new(),
                proposed: None,
                tmdb_diff: None,
                in_doubt: false,
                commentary_stays: false,
                special: false,
                out_by_rules: false,
                second_path: None,
                file: None,
            }],
            episode: None,
            tracks: Vec::new(),
        }
    }

    fn shown(titles: &[DocTitle]) -> Vec<(Option<&str>, Option<TmdbDiff>)> {
        titles.iter().map(|title| (title.items[0].proposed.as_deref(), title.items[0].tmdb_diff.clone())).collect()
    }

    fn diff(minutes: i64, tmdb_minutes: u32) -> Option<TmdbDiff> {
        Some(TmdbDiff { minutes, tmdb_minutes })
    }

    const ONE_FITS: &str = "TMDb gives this movie 119 min. Title t00-00801 fits it and is suggested as the movie; each \
                            other title is suggested as a named cut, and you type its name.";

    #[test]
    fn one_title_that_fits_is_the_film_and_each_other_a_cut() {
        let mut titles = [title("t00-00801", Some(7122), "feature"), title("t01-00805", Some(6000), "feature")];
        assert_eq!(propose(&mut titles, 119, &[]).as_deref(), Some(ONE_FITS));
        assert_eq!(shown(&titles), vec![(Some("feature"), diff(0, 119)), (Some("cut"), diff(-19, 119))]);
    }

    #[test]
    fn no_title_that_fits_proposes_nothing_and_keeps_the_differences() {
        let mut titles = [title("t00-00801", Some(7122), "feature"), title("t01-00805", Some(6000), "feature")];
        let said = "TMDb gives this movie 109 min. No title fits it, so nothing is suggested.";
        assert_eq!(propose(&mut titles, 109, &[]).as_deref(), Some(said));
        assert_eq!(shown(&titles), vec![(None, diff(10, 109)), (None, diff(-9, 109))]);
    }

    #[test]
    fn two_titles_that_fit_propose_nothing() {
        let mut titles = [title("t00-00801", Some(7122), "feature"), title("t01-00805", Some(7170), "feature")];
        let said = "TMDb gives this movie 119 min. 2 titles fit it, so nothing is suggested.";
        assert_eq!(propose(&mut titles, 119, &[]).as_deref(), Some(said));
        assert_eq!(shown(&titles), vec![(None, diff(0, 119)), (None, diff(1, 119))]);
    }

    /// Where no title fits, an extra that does is named, one by the user's own word before any other.
    #[test]
    fn a_settled_extra_that_fits_is_named_when_no_title_does() {
        let extra = |key: &str, seconds: u32, by_the_user: bool| SettledExtra {
            key: key.to_string(),
            seconds: Some(seconds),
            by_the_user,
        };
        let said = |extras: &[SettledExtra], runtime_min: u32| {
            let mut titles = [title("t00", Some(7122), "feature"), title("t01", Some(6000), "feature")];
            let said = propose(&mut titles, runtime_min, extras).unwrap();
            said.split_once(" min. ").unwrap().1.to_string()
        };
        let none = "No title fits it, so nothing is suggested.";
        assert_eq!(said(&[extra("t02", 600, true)], 109), none);
        let (by_the_user, other) = (|| extra("t02", 6540, true), || extra("t03", 6540, false));
        assert_eq!(said(&[by_the_user()], 109), "Title t02 fits it, but you called it an extra.");
        assert_eq!(said(&[other()], 109), "Title t03 fits it, but it is kept as an extra.");
        assert_eq!(said(&[other(), by_the_user()], 109), "Title t02 fits it, but you called it an extra.");
        let two = [by_the_user(), extra("t04", 6540, true)];
        assert_eq!(said(&two, 109), "Titles t02 and t04 fit it, but you called them extras.");
        let three = [other(), extra("t04", 6540, false), extra("t05", 6540, false)];
        assert_eq!(said(&three, 109), "Titles t03, t04 and t05 fit it, but they are kept as extras.");
        // With a title that fits nothing is said of an extra.
        assert!(said(&[extra("t02", 7122, true)], 119).starts_with("Title t00 fits it and is suggested"));
    }

    /// Review Focus 2: a title with no length proposes nothing and has no difference; nothing panics.
    #[test]
    fn a_title_with_no_length_proposes_nothing() {
        let mut titles = [title("t00-00801", Some(7122), "feature"), title("t01-00805", None, "feature")];
        let said = "TMDb gives this movie 119 min. A title has no length, so nothing is suggested.";
        assert_eq!(propose(&mut titles, 119, &[]).as_deref(), Some(said));
        assert_eq!(shown(&titles), vec![(None, diff(0, 119)), (None, None)]);
    }

    /// T44-R2: a named cut and a title not wanted are settled; one title left gives nothing.
    #[test]
    fn settled_titles_are_left_alone() {
        let mut titles = [
            title("t00-00801", Some(7122), "feature"),
            title("t01-00805", Some(6000), "cut Extended"),
            title("t02-00807", Some(6000), "not_wanted"),
        ];
        assert_eq!(propose(&mut titles, 119, &[]), None);
        assert_eq!(shown(&titles), vec![(None, None); 3]);
        // Beside them, two unsettled titles are proposed, and the settled ones still have nothing.
        let mut titles = [
            title("t00-00801", Some(7122), "episode"),
            title("t01-00805", Some(6000), "cut Extended"),
            title("t02-00807", Some(2700), "episode"),
        ];
        assert!(propose(&mut titles, 119, &[]).is_some());
        assert_eq!(shown(&titles), vec![(Some("feature"), diff(0, 119)), (None, None), (Some("cut"), diff(-74, 119))]);
    }

    /// T44-R2: a title never extracted is no ripped title, so it is not counted and gets nothing, as it stands.
    #[test]
    fn a_title_never_extracted_is_not_counted_or_proposed() {
        let mut never = title("t02-00807", Some(6000), "feature");
        never.not_extracted = true;
        let mut titles = [title("t00-00801", Some(7122), "feature"), never.clone()];
        assert_eq!(propose(&mut titles, 119, &[]), None);
        assert_eq!(shown(&titles), vec![(None, None); 2]);
        let mut titles = [title("t00-00801", Some(7122), "feature"), title("t01-00805", Some(6000), "feature"), never];
        assert_eq!(propose(&mut titles, 119, &[]).as_deref(), Some(ONE_FITS));
        assert_eq!(shown(&titles), vec![(Some("feature"), diff(0, 119)), (Some("cut"), diff(-19, 119)), (None, None)]);
    }

    /// T44-R4: fits is on the seconds, within 3%, not on the rounded minutes.
    #[test]
    fn fits_is_on_the_seconds() {
        // 119 min is 7140 s; 3% of it is 214.2 s, so 7354 s fits and 7355 s does not; both round to 4 min longer.
        let mut titles = [title("t00-00801", Some(7354), "feature"), title("t01-00805", Some(6000), "feature")];
        propose(&mut titles, 119, &[]);
        assert_eq!(shown(&titles)[0], (Some("feature"), diff(4, 119)));
        let mut titles = [title("t00-00801", Some(7355), "feature"), title("t01-00805", Some(6000), "feature")];
        propose(&mut titles, 119, &[]);
        assert_eq!(shown(&titles)[0], (None, diff(4, 119)));
    }

    #[test]
    fn the_film_identity_alone_gives_the_running_time() {
        let record = |kind, id, runtime| TmdbRecord {
            identity: TmdbIdentity { kind, id },
            title: "F".to_string(),
            original_title: "F".to_string(),
            year: Some(2000),
            original_language: Some("en".to_string()),
            runtime,
            imdb_id: None,
            tvdb_id: None,
            seasons: vec![],
        };
        let film = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 1 });
        assert_eq!(film_runtime(Some(&record(TmdbKind::Movie, 1, Some(119))), film), Some(119));
        assert_eq!(film_runtime(Some(&record(TmdbKind::Movie, 2, Some(119))), film), None);
        assert_eq!(film_runtime(Some(&record(TmdbKind::Tv, 1, Some(119))), film), None);
        assert_eq!(film_runtime(Some(&record(TmdbKind::Movie, 1, None)), film), None);
        // A running time of 0 minutes is no running time.
        assert_eq!(film_runtime(Some(&record(TmdbKind::Movie, 1, Some(0))), film), None);
        assert_eq!(film_runtime(Some(&record(TmdbKind::Movie, 1, Some(119))), None), None);
        assert_eq!(film_runtime(None, film), None);
    }

    #[test]
    fn a_difference_in_words() {
        let words = |minutes| diff_words(&TmdbDiff { minutes, tmdb_minutes: 119 });
        assert_eq!(words(0), "the length TMDb gives");
        assert_eq!(words(9), "9 min longer than TMDb's 119 min");
        assert_eq!(words(-3), "3 min shorter than TMDb's 119 min");
    }

    #[test]
    fn a_length_reads_in_hours_and_minutes() {
        assert_eq!(hours_and_minutes(106), "1 h 46 min");
        assert_eq!(hours_and_minutes(120), "2 h");
        assert_eq!(hours_and_minutes(46), "46 min");
    }

    #[test]
    fn the_short_films_line_is_the_specs() {
        let line = |seconds| short_film_line(&ShortFilm { seconds, runtime_min: 179 });
        let said = "This disc holds 1 h 46 min of a movie that runs 2 h 59 min. It may be one of two discs.";
        assert_eq!(line(6360), said);
        // To the nearest minute.
        assert_eq!((line(6330).as_str(), line(6389).as_str()), (said, said));
        assert!(line(6390).starts_with("This disc holds 1 h 47 min of "), "{}", line(6390));
    }

    /// The line the sheet and the `needs_review` message share: the longer title's when the scan has one long enough to
    /// be the film.
    #[test]
    fn the_held_films_line_names_a_longer_title_when_the_scan_has_one() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let scan = manifest.join("../../corpus/scenarios/movie-direct/scan.txt");
        let typed = crate::disc::disc(&crate::robot::parse(&std::fs::read_to_string(scan).unwrap())).unwrap();
        let settings = Settings::default();
        let plan = crate::plan::plan(&crate::plan::PlanInputs {
            disc: &typed, fingerprint: Some("AAA"), disc_id: None, lookups: Default::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &Default::default(), settings: &settings,
        })
        .unwrap();
        // The scan's one title runs 1 h 59 min: too short for a film of 2 h 59 min, long enough for one of 1 h 59 min.
        let line = |runtime_min| {
            held_short_line(&plan, &typed, &settings, ShortFilm { seconds: 3600, runtime_min })
        };
        assert_eq!(line(179), "This disc holds 1 h of a movie that runs 2 h 59 min. It may be one of two discs.");
        assert_eq!(
            line(119),
            "The title filed as the movie runs 1 h, and the movie runs 1 h 59 min. Another title on this disc is long \
             enough to be the movie."
        );
    }

    /// PU-1 for a film the owner names: only the ripped titles that are wanted count, whatever they stand as.
    #[test]
    fn the_ripped_wanted_titles_are_measured_against_a_named_film() {
        let half = Some(ShortFilm { seconds: 6360, runtime_min: 179 });
        let mut titles = vec![title("t00-00801", Some(6360), "feature"), title("t01-00805", Some(1500), "episode")];
        assert_eq!(short_for_film(&titles, &[], Some(179)), half);
        assert_eq!(short_for_film(&titles, &[], Some(119)), None);
        assert_eq!(short_for_film(&titles, &[], None), None);
        let mut never = title("t03-00809", Some(10_700), "feature");
        never.not_extracted = true;
        titles.extend([title("t02-00807", Some(10_700), "not_wanted"), never]);
        assert_eq!(short_for_film(&titles, &[], Some(179)), half);
        titles.push(title("t05-00813", Some(10_700), "extra"));
        assert_eq!(short_for_film(&titles, &[], Some(179)), half);
        titles.push(title("t04-00811", Some(10_700), "cut Extended"));
        assert_eq!(short_for_film(&titles, &[], Some(179)), None);
    }
}
