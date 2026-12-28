//! `lazymkv-dev guards` (phase 4b): how many discs each guard against a wrong filing would hold, counted over
//! TheDiscDB's data. Every scan and record here is made up or pinned; needs no evidence clone and no network.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lazymkv_clients::RecordedTransport;
use lazymkv_core::plan::movie::TitleRule;
use lazymkv_core::testsupport::scan_text;
use lazymkv_dev::cmd::episode_order::Skipped;
use lazymkv_dev::cmd::guards::episodes::{
    length_ratio, name_verdict, tv_disc, Listed, NameVerdict, TvDisc, LENGTH_BANDS,
};
use lazymkv_dev::cmd::guards::films::{film_disc, halves, too_short, FilmDisc, FLOORS};
use lazymkv_dev::cmd::guards::{metadata, run};
use lazymkv_dev::evidence::Ctx;

const AUDIO: &[(u32, &str)] = &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];
const VIDEO: &[(u32, &str)] = &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (19, "1920x1080")];

/// One title of a made-up Blu-ray: its minutes, and TheDiscDB's item as (type, title, season, episode).
type Row<'a> = (u32, Option<(&'a str, &'a str, &'a str, &'a str)>);

/// A made-up scan log and its record: title `n` is playlist `0080n.mpls` with segment `n + 1`.
fn disc(rows: &[Row<'_>]) -> (String, String) {
    let texts: Vec<[String; 4]> = rows
        .iter()
        .enumerate()
        .map(|(at, (minutes, _))| {
            [
                (minutes / 25 + 1).to_string(),
                format!("{}:{:02}:00", minutes / 60, minutes % 60),
                format!("{:05}.mpls", 800 + at),
                (at + 1).to_string(),
            ]
        })
        .collect();
    let attrs: Vec<Vec<(u32, &str)>> = texts
        .iter()
        .map(|[chapters, long, file, map]| vec![(8, chapters.as_str()), (9, long), (16, file), (26, map)])
        .collect();
    let streams: &[(u32, &[(u32, &str)])] = &[(0, VIDEO), (1, AUDIO)];
    let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
        attrs.iter().zip(0..).map(|(attrs, at)| (at, attrs.as_slice(), streams)).collect();
    let log = scan_text(&[(1, "Blu-ray disc")], &titles);
    let record: Vec<String> = rows
        .iter()
        .zip(&texts)
        .enumerate()
        .map(|(at, ((_, item), [_, long, file, map]))| {
            let item = item.map_or(String::new(), |(kind, title, season, episode)| {
                let numbers = match episode {
                    "" => String::new(),
                    _ => format!(r#", "Season": "{season}", "Episode": "{episode}""#),
                };
                format!(r#", "Item": {{"Title": "{title}", "Type": "{kind}"{numbers}}}"#)
            });
            format!(
                r#"{{"Index": {at}, "SourceFile": "{file}", "SegmentMap": "{map}", "Duration": "{long}", "Tracks": []{item}}}"#
            )
        })
        .collect();
    let hash: Vec<String> = rows.iter().map(|(minutes, _)| minutes.to_string()).collect();
    let titles = record.join(", ");
    (log, format!(r#"{{"ContentHash": "{}", "Format": "Blu-ray", "Titles": [{titles}]}}"#, hash.join("-")))
}

fn film_metadata(title: &str) -> String {
    format!(
        r#"{{"Title": "{title}", "FullTitle": "{title}", "Type": "Movie", "Year": 2001, "ExternalIds": {{"Tmdb": "120", "Imdb": "tt0000120"}}}}"#
    )
}

fn film_answer(title: &str, minutes: u32) -> String {
    format!(
        r#"{{"id": 120, "title": "{title}", "original_title": "{title}", "release_date": "2001-12-18T00:00:00-08:00", "original_language": "en", "runtime": {minutes}}}"#
    )
}

const MAIN: Option<(&str, &str, &str, &str)> = Some(("MainMovie", "Made Up", "", ""));

/// The film disc of `rows` under a film named "Made Up" that TMDb says runs `minutes`.
fn film(rows: &[Row<'_>], minutes: u32) -> FilmDisc {
    let (log, record) = disc(rows);
    let media = metadata(&film_metadata("Made Up"), "metadata").unwrap();
    film_disc(&log, &record, &media, Some(&film_answer("Made Up", minutes)), "made-up").unwrap()
}

#[test]
fn half_a_film_that_the_database_names_files_today_and_is_too_short() {
    let half = film(&[(106, MAIN), (12, None)], 179);
    assert_eq!(half.rule, Some(TitleRule::Database));
    assert_eq!(half.planned_seconds, vec![Some(106 * 60)]);
    assert_eq!(half.runtime_min, Some(179));
    assert!(half.files_today, "the plan has nothing to ask");
    assert!(too_short(&half, 75));
}

#[test]
fn a_film_at_the_floor_is_not_too_short() {
    // 90 of 120 minutes is 75% exactly, and the rule holds what is under it.
    assert!(!too_short(&film(&[(90, MAIN)], 120), 75));
    assert!(too_short(&film(&[(89, MAIN)], 120), 75));
}

#[test]
fn one_planned_title_that_is_long_enough_clears_the_disc() {
    let cuts = film(
        &[(80, Some(("MainMovie", "Made Up Short Cut", "", ""))), (118, Some(("MainMovie", "Made Up Long Cut", "", "")))],
        120,
    );
    assert_eq!(cuts.planned_seconds.len(), 2);
    assert!(!too_short(&cuts, 75));
}

#[test]
fn a_film_without_a_running_time_is_never_too_short() {
    let (log, record) = disc(&[(106, MAIN)]);
    let media = metadata(&film_metadata("Made Up"), "metadata").unwrap();
    for answer in [None, Some(film_answer("Made Up", 0))] {
        let unknown = film_disc(&log, &record, &media, answer.as_deref(), "made-up").unwrap();
        assert_eq!(unknown.runtime_min, None);
        assert!(!too_short(&unknown, 75));
    }
}

#[test]
fn a_disc_that_structure_chose_from_is_held_today_already() {
    // No main movie: 8.3's rule 3 takes the longest title, and rule 4 holds it, being more than 10% off.
    let extras = film(&[(60, Some(("Extra", "The Making Of", "", "")))], 120);
    assert_eq!(extras.rule, Some(TitleRule::Structure));
    assert!(!extras.files_today);
    assert!(too_short(&extras, 75));
}

#[test]
fn the_films_own_title_with_other_punctuation_is_no_cuts_name() {
    let named = |film_title: &str, item: &str| {
        let (log, record) = disc(&[(120, Some(("MainMovie", item, "", "")))]);
        let media = metadata(&film_metadata(film_title), "metadata").unwrap();
        film_disc(&log, &record, &media, Some(&film_answer(film_title, 120)), "made-up").unwrap()
    };
    let same = named("Made-Up: The Film", "Made Up - The Film");
    assert_eq!((same.named_cuts, same.punctuation_cuts), (0, 0));
    let cut = named("Made Up", "Made Up (Extended Cut)");
    assert_eq!((cut.named_cuts, cut.punctuation_cuts), (1, 0));
    let plain = named("Made Up", "Made Up");
    assert_eq!((plain.named_cuts, plain.punctuation_cuts), (0, 0));
    // lazymkv compares the item's title with the media's Title alone, so one that is only its FullTitle in other
    // punctuation is still taken for a cut's name.
    let (log, record) = disc(&[(120, Some(("MainMovie", "MadeUp - The Film", "", "")))]);
    let both = film_metadata("Made Up").replace(r#""FullTitle": "Made Up""#, r#""FullTitle": "Made-Up: The Film""#);
    let media = metadata(&both, "metadata").unwrap();
    let full = film_disc(&log, &record, &media, Some(&film_answer("Made Up", 120)), "made-up").unwrap();
    assert_eq!((full.named_cuts, full.punctuation_cuts), (1, 1));
}

#[test]
fn two_discs_of_one_release_that_make_up_the_film_together_are_halves() {
    let first = film(&[(106, MAIN)], 179);
    let second = film(&[(122, MAIN)], 179);
    assert_eq!(halves(&[&first, &second]), [true, true]);
    // A third disc with extras only is not a half.
    let extras = film(&[(60, Some(("Extra", "The Making Of", "", "")))], 179);
    assert_eq!(halves(&[&first, &second, &extras]), [true, true, false]);
    // One disc alone is no half: nothing in the release shows the rest.
    assert_eq!(halves(&[&first]), [false]);
    // Two whole cuts on two discs are not halves.
    let (short, long) = (film(&[(110, MAIN)], 120), film(&[(140, MAIN)], 120));
    assert_eq!(halves(&[&short, &long]), [false, false]);
    // One disc listed twice is not two halves.
    assert_eq!(halves(&[&first, &first]), [false, false]);
    // Two short titles that do not make up the film are not halves either.
    let (one, two) = (film(&[(40, MAIN)], 179), film(&[(45, MAIN)], 179));
    assert_eq!(halves(&[&one, &two]), [false, false]);
}

/// A fresh folder under cargo's scratch space for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("guards-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Writes one disc as TheDiscDB's repository lays it out: `<work>/<release>/disc0<n>.json` and `.txt`.
fn put_disc(release: &Path, n: u32, rows: &[Row<'_>]) {
    let (log, record) = disc(rows);
    put(release.join(format!("disc{n:02}.json")), &record);
    put(release.join(format!("disc{n:02}.txt")), &log);
}

fn call_with(ctx: &Ctx, args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|word| word.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(ctx, &args, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

fn call(args: &[&str]) -> (i32, String, String) {
    call_with(&Ctx::for_test(Path::new(".")), args)
}

/// The line of a report that starts with `start`, its words after it.
fn counts<'a>(out: &'a str, start: &str) -> Vec<&'a str> {
    let line = out.lines().find(|line| line.trim_start().starts_with(start)).unwrap_or_else(|| panic!("{start}: {out}"));
    line.trim_start()[start.len()..].split_whitespace().collect()
}

#[test]
fn the_films_report_counts_the_held_discs_and_the_halves_among_them_at_each_floor() {
    let dir = scratch("films");
    let split = dir.join("Made Up (2001)");
    put(split.join("metadata.json"), &film_metadata("Made Up"));
    put(split.join("tmdb.json"), &film_answer("Made Up", 179));
    put_disc(&split.join("extended"), 1, &[(106, MAIN)]);
    put_disc(&split.join("extended"), 2, &[(122, MAIN)]);
    let whole = dir.join("Whole (2002)");
    put(whole.join("metadata.json"), &film_metadata("Whole"));
    put(whole.join("tmdb.json"), &film_answer("Whole", 100));
    put_disc(&whole.join("blu-ray"), 1, &[(100, Some(("MainMovie", "Whole", "", "")))]);
    // The wrong running time at TMDb: held, and no half.
    let odd = dir.join("Odd (2003)");
    put(odd.join("metadata.json"), &film_metadata("Odd"));
    put(odd.join("tmdb.json"), &film_answer("Odd", 200));
    put_disc(&odd.join("blu-ray"), 1, &[(100, Some(("MainMovie", "Odd", "", "")))]);

    let shown = dir.to_string_lossy();
    let (code, out, err) = call(&["films", &shown]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(counts(&out, "film discs read:"), ["4"], "{out}");
    assert_eq!(counts(&out, "of them listed (TheDiscDB names the main movie):"), ["4"], "{out}");
    assert_eq!(counts(&out, "known halves:"), ["2"], "{out}");
    // floor, held, of them listed, filed today without a question, known halves, no known half
    assert_eq!(counts(&out, "75%"), ["3", "3", "3", "2", "1"], "{out}");
    assert_eq!(counts(&out, "50%"), ["0", "0", "0", "0", "0"], "{out}");
    let shown_floors = out.lines().filter(|line| line.trim_start().split('%').next().is_some_and(|n| n.parse::<u32>().is_ok()));
    assert_eq!(shown_floors.count(), FLOORS.len(), "{out}");
    assert!(!out.contains("Odd"), "no name without --list: {out}");

    let (code, out, _) = call(&["films", &shown, "--list"]);
    assert_eq!(code, 0);
    let held = |name: &str| out.lines().find(|line| line.contains(name)).map(str::to_string).unwrap_or_else(|| panic!("{out}"));
    assert!(held("Odd (2003)/blu-ray/disc01").contains("100 of 200 min"), "{out}");
    assert!(held("extended/disc02").contains("a known half"), "{out}");
    assert!(held("Odd (2003)/blu-ray/disc01").contains("no known half"), "{out}");
    assert!(!out.contains("Whole (2002)"), "{out}");
}

#[test]
fn a_film_disc_without_its_log_or_its_films_metadata_is_skipped_and_counted() {
    let dir = scratch("films-skipped");
    let film = dir.join("Made Up (2001)");
    let (_, record) = disc(&[(106, MAIN)]);
    put(film.join("metadata.json"), &film_metadata("Made Up"));
    put(film.join("a/disc01.json"), &record);
    put_disc(&dir.join("Nameless (2002)/a"), 1, &[(106, MAIN)]);
    let (code, out, _) = call(&["films", &dir.to_string_lossy()]);
    assert_eq!(code, 0);
    assert_eq!(counts(&out, "film discs read:"), ["0"], "{out}");
    assert!(out.contains("skipped: 1 no scan log, 0 unreadable, 0 no title matched, 1 no metadata"), "{out}");
}

/// TMDb's episodes of one season as (number, name, minutes), in the form `guards fetch` keeps.
fn show_answer(season: u32, episodes: &[(u32, &str, u32)]) -> String {
    let episodes: Vec<String> = episodes
        .iter()
        .map(|(number, name, minutes)| format!(r#"{{"episode_number": {number}, "name": "{name}", "runtime": {minutes}}}"#))
        .collect();
    format!(
        r#"{{"id": 1437, "name": "Made Up", "kind": "tv", "seasons": [{{"season_number": {season}, "episodes": [{}]}}], "fetched_at": "2026-10-13"}}"#,
        episodes.join(", ")
    )
}

const SHOW: &str = r#"{"Title": "Made Up", "FullTitle": "Made Up", "Type": "Series", "Year": 2002, "ExternalIds": {"Tmdb": "1437"}}"#;

fn season(names: &[(u32, &str)]) -> Vec<Listed> {
    names.iter().map(|(number, name)| Listed { number: *number, name: Some(name.to_string()), minutes: Some(45) }).collect()
}

#[test]
fn a_name_is_the_listed_episodes_own_anothers_or_nobodys() {
    let listed = season(&[(1, "The Train Job"), (2, "Bushwhacked"), (3, "Our Mrs. Reynolds"), (11, "Serenity")]);
    assert_eq!(name_verdict(Some("The Train Job"), &[1], &listed), NameVerdict::Own);
    // Case, spaces and punctuation do not matter.
    assert_eq!(name_verdict(Some("OUR MRS REYNOLDS"), &[3], &listed), NameVerdict::Own);
    assert_eq!(name_verdict(Some("Serenity"), &[1], &listed), NameVerdict::Another(vec![11]));
    assert_eq!(name_verdict(Some("The Message"), &[2], &listed), NameVerdict::Nobody);
    assert_eq!(name_verdict(None, &[1], &listed), NameVerdict::Unknown);
    assert_eq!(name_verdict(Some("  "), &[1], &listed), NameVerdict::Unknown);
    // A number the season does not list is `episode_unlisted`'s, but the name can still be another's.
    assert_eq!(name_verdict(Some("Serenity"), &[14], &listed), NameVerdict::Another(vec![11]));
}

#[test]
fn a_name_that_two_other_episodes_share_names_neither() {
    let listed = season(&[(1, "Pilot"), (2, "Twins"), (3, "Twins")]);
    assert_eq!(name_verdict(Some("Twins"), &[1], &listed), NameVerdict::Nobody);
    assert_eq!(name_verdict(Some("Twins"), &[2], &listed), NameVerdict::Own);
}

#[test]
fn a_title_with_two_episodes_is_read_name_by_name() {
    let listed = season(&[(1, "One"), (2, "Two"), (3, "Three"), (4, "Four")]);
    assert_eq!(name_verdict(Some("One / Two"), &[1, 2], &listed), NameVerdict::Own);
    assert_eq!(name_verdict(Some("Three/Four"), &[1, 2], &listed), NameVerdict::Another(vec![3, 4]));
    // One name for the pair, and it is the first one's: the pair is not doubted.
    assert_eq!(name_verdict(Some("One"), &[1, 2], &listed), NameVerdict::Own);
    assert_eq!(name_verdict(Some("One / Four"), &[1, 2], &listed), NameVerdict::Nobody);
}

#[test]
fn a_length_is_measured_against_the_sum_of_its_episodes() {
    let listed = season(&[(1, "One"), (2, "Two")]);
    assert_eq!(length_ratio(Some(45 * 60), &[1], &listed), Some(1.0));
    assert_eq!(length_ratio(Some(90 * 60), &[1, 2], &listed), Some(1.0));
    assert_eq!(length_ratio(Some(90 * 60), &[1], &listed), Some(2.0));
    assert_eq!(length_ratio(None, &[1], &listed), None);
    assert_eq!(length_ratio(Some(90 * 60), &[1, 9], &listed), None);
    let unknown = [Listed { number: 1, name: None, minutes: None }];
    assert_eq!(length_ratio(Some(45 * 60), &[1], &unknown), None);
}

/// The TV disc of `rows` against season 1 holding `episodes`.
fn show(rows: &[Row<'_>], episodes: &[(u32, &str, u32)]) -> TvDisc {
    let (log, record) = disc(rows);
    let media = metadata(SHOW, "metadata").unwrap();
    tv_disc(&log, &record, &media, Some(&show_answer(1, episodes)), "made-up").unwrap()
}

#[test]
fn the_pinned_firefly_disc_would_be_filed_under_the_wrong_numbers_today() {
    let release =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/thediscdb/series/Firefly (2002)/2003-dvd-the-complete-series");
    let read = |name: &str| fs::read_to_string(release.join(name)).unwrap();
    let answer = show_answer(1, &[(1, "The Train Job", 45), (2, "Bushwhacked", 45), (3, "Our Mrs. Reynolds", 45), (11, "Serenity", 87)]);
    let media = metadata(SHOW, "metadata").unwrap();
    let disc = tv_disc(&read("disc01.txt"), &read("disc01.json"), &media, Some(&answer), "disc01").unwrap();
    assert!(disc.mapped && disc.files_today);
    let verdicts: Vec<&NameVerdict> = disc.episodes.iter().map(|episode| &episode.name).collect();
    assert_eq!(
        verdicts,
        [&NameVerdict::Another(vec![11]), &NameVerdict::Another(vec![1]), &NameVerdict::Another(vec![2])]
    );
    assert!(disc.held_by_name());
}

#[test]
fn a_right_disc_is_one_whose_every_name_is_the_listed_episodes_own() {
    let row = |minutes, name, number| (minutes, Some(("Episode", name, "1", number)));
    let listed = [(1, "One", 45), (2, "Two", 45), (3, "Three", 45)];
    let right = show(&[row(45, "One", "1"), row(80, "Two", "2")], &listed);
    assert!(right.names_right() && right.files_today && !right.held_by_name());
    // 80 minutes against 45 is 78% off: held by a length rule of 50%, not by one of 100%.
    assert!(right.held_by_length(50) && !right.held_by_length(100));
    let unsure = show(&[row(45, "One", "1"), row(45, "Else", "2")], &listed);
    assert!(!unsure.names_right() && !unsure.held_by_name());
    // Two names that changed places are two wrong numbers.
    let swapped = show(&[row(45, "Two", "1"), row(45, "One", "2")], &listed);
    assert!(swapped.held_by_name());
    // An episode TMDb does not list is held today already (`episode_unlisted`).
    let unlisted = show(&[row(45, "One", "1"), row(45, "Nine", "9")], &listed);
    assert!(!unlisted.files_today);
}

#[test]
fn a_disc_whose_every_title_runs_short_by_the_same_share_is_not_far_off_against_its_own_measure() {
    let row = |minutes, name, number| (minutes, Some(("Episode", name, "1", number)));
    // TMDb gives the broadcast hour; the disc's episodes run 42 minutes, and one runs 84.
    let listed = [(1, "One", 60), (2, "Two", 60), (3, "Three", 60)];
    let hour = show(&[row(42, "One", "1"), row(42, "Two", "2"), row(42, "Three", "3")], &listed);
    assert!(hour.held_by_length(25) && !hour.held_by_length_beside_the_others(25));
    let double = show(&[row(42, "One", "1"), row(42, "Two", "2"), row(84, "Three", "3")], &listed);
    assert!(double.held_by_length_beside_the_others(50));
}

#[test]
fn a_length_that_fits_another_episode_only_is_told_from_one_that_fits_none() {
    let row = |minutes, name, number| (minutes, Some(("Episode", name, "1", number)));
    let listed = [(1, "One", 45), (2, "Two", 45), (3, "Three", 90)];
    let fits_three = show(&[row(90, "One", "1"), row(45, "Two", "2")], &listed);
    assert!(fits_three.held_by_length_that_fits_another());
    let fits_none = show(&[row(130, "One", "1"), row(45, "Two", "2")], &listed);
    assert!(!fits_none.held_by_length_that_fits_another());
}

#[test]
fn the_episodes_report_counts_the_discs_each_rule_holds_and_the_right_ones_among_them() {
    let dir = scratch("episodes");
    let answers = scratch("episodes-answers");
    put(answers.join("1437.json"), &show_answer(1, &[(1, "One", 45), (2, "Two", 45), (3, "Three", 45), (4, "Four", 45)]));
    let work = dir.join("Made Up (2002)");
    put(work.join("metadata.json"), SHOW);
    let row = |minutes, name, number| (minutes, Some(("Episode", name, "1", number)));
    put_disc(&work.join("a"), 1, &[row(45, "One", "1"), row(45, "Two", "2")]);
    put_disc(&work.join("a"), 2, &[row(45, "Three", "3"), row(100, "Four", "4")]);
    put_disc(&work.join("b"), 1, &[row(45, "Two", "1"), row(45, "One", "2")]);
    put_disc(&work.join("b"), 2, &[row(45, "A Bonus", "1")]);
    // An extra numbered as an episode: its name is nobody's, and only its length tells.
    put_disc(&work.join("b"), 3, &[row(12, "Another Bonus", "1")]);
    let shown = (dir.to_string_lossy().into_owned(), answers.to_string_lossy().into_owned());
    let (code, out, err) = call(&["episodes", &shown.0, "--answers", &shown.1]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(counts(&out, "TV discs read:"), ["5"], "{out}");
    assert_eq!(counts(&out, "filed today without a question:"), ["5"], "{out}");
    assert_eq!(counts(&out, "right discs (every name is the listed episode's own):"), ["2"], "{out}");
    // rule, held, right ones among them, their share of the right discs, and the others that the name rule misses
    assert_eq!(counts(&out, "name of another episode"), ["1", "0", "0.0%", "0"], "{out}");
    assert_eq!(counts(&out, "length off by more than 50%"), ["2", "1", "50.0%", "1"], "{out}");
    for band in LENGTH_BANDS {
        assert!(out.contains(&format!("length off by more than {band}%")), "{band}: {out}");
    }
    assert!(!out.contains("Made Up"), "no name without --list: {out}");
    let (_, out, _) = call(&["episodes", &shown.0, "--answers", &shown.1, "--list"]);
    let line = out.lines().find(|line| line.contains("b/disc01")).unwrap_or_else(|| panic!("{out}"));
    assert!(line.contains("S01E01 is named as E02") && line.contains("S01E02 is named as E01"), "{out}");
    let missed = out.split("that no name holds").nth(1).unwrap_or_else(|| panic!("{out}"));
    assert!(missed.contains("b/disc03: S01E01 (12 min, 27% of TMDb's)") && !missed.contains("b/disc02"), "{out}");
}

#[test]
fn a_show_whose_answers_are_not_there_is_counted_as_such() {
    let dir = scratch("episodes-no-answer");
    let work = dir.join("Made Up (2002)");
    put(work.join("metadata.json"), SHOW);
    put_disc(&work.join("a"), 1, &[(45, Some(("Episode", "One", "1", "1")))]);
    let (code, out, _) = call(&["episodes", &dir.to_string_lossy(), "--answers", &dir.to_string_lossy()]);
    assert_eq!(code, 0);
    assert_eq!(counts(&out, "of them without TMDb's episodes:"), ["1"], "{out}");
    assert_eq!(counts(&out, "filed today without a question:"), ["0"], "{out}");
}

/// A context whose transport answers for show 1437 and its season 1, with a token.
fn fetching(token: Option<&str>) -> (Ctx, Arc<RecordedTransport>) {
    let transport = Arc::new(RecordedTransport::new());
    let mut ctx = Ctx::for_test(Path::new("."));
    ctx.http = Some(transport.clone());
    if let Some(token) = token {
        ctx.env.insert("TMDB_TOKEN".to_string(), token.to_string());
    }
    (ctx, transport)
}

const SEASON_URL: &str = "https://api.themoviedb.org/3/tv/1437/season/1";
const SEASON_BODY: &[u8] =
    br#"{"season_number": 1, "episodes": [{"episode_number": 1, "name": "One", "runtime": 45, "crew": [{"name": "Somebody"}]}]}"#;

fn one_show(name: &str) -> (String, PathBuf) {
    let dir = scratch(name);
    let work = dir.join("Made Up (2002)");
    put(work.join("metadata.json"), SHOW);
    put_disc(&work.join("a"), 1, &[(45, Some(("Episode", "One", "1", "1")))]);
    (dir.to_string_lossy().into_owned(), scratch(&format!("{name}-answers")))
}

fn record_url() -> String {
    lazymkv_clients::record_url(lazymkv_core::lookup::tmdb::TmdbIdentity { kind: lazymkv_core::lookup::tmdb::TmdbKind::Tv, id: 1437 })
}

#[test]
fn fetch_asks_the_seasons_the_discs_name_keeps_them_slim_and_asks_nothing_twice() {
    let (dir, answers) = one_show("fetch");
    let (ctx, transport) = fetching(Some("SECRET"));
    transport.answer(&record_url(), 200, br#"{"id": 1437, "name": "Made Up", "seasons": [{"season_number": 0}, {"season_number": 1}]}"#);
    transport.answer(SEASON_URL, 200, SEASON_BODY);
    let args = ["fetch", dir.as_str(), "--answers", &answers.to_string_lossy()];
    let (code, out, err) = call_with(&ctx, &args);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let kept = fs::read_to_string(answers.join("1437.json")).unwrap();
    assert!(kept.contains("\"One\"") && !kept.contains("Somebody"), "{kept}");
    assert!(kept.contains("\"fetched_at\": \"2026-10-13\""), "{kept}");
    // Season 0 is in the record and on no disc, so it is not asked.
    assert_eq!(transport.requests().len(), 2);
    assert!(!out.contains("SECRET") && !kept.contains("SECRET"));
    let (code, _, _) = call_with(&ctx, &args);
    assert_eq!((code, transport.requests().len()), (0, 2));
}

#[test]
fn fetch_stops_at_an_answer_it_cannot_use_and_keeps_no_half_answer() {
    let (dir, answers) = one_show("fetch-refused");
    let args = ["fetch", dir.as_str(), "--answers", &answers.to_string_lossy()];
    let (ctx, transport) = fetching(None);
    let (code, _, err) = call_with(&ctx, &args);
    assert_eq!(code, 3);
    assert!(err.contains("TMDB_TOKEN is not set"), "{err}");
    assert!(transport.requests().is_empty());
    let (ctx, transport) = fetching(Some("SECRET"));
    transport.answer(&record_url(), 200, br#"{"id": 1437, "name": "Made Up", "seasons": [{"season_number": 1}]}"#);
    transport.answer(SEASON_URL, 401, b"{}");
    let (code, _, err) = call_with(&ctx, &args);
    assert_eq!(code, 3);
    assert!(err.contains("TMDb refused the token") && !err.contains("SECRET"), "{err}");
    assert!(!answers.join("1437.json").exists());
}

#[test]
fn a_missing_verb_folder_or_answers_folder_is_a_usage_error() {
    assert_eq!(call(&[]).0, 2);
    assert_eq!(call(&["nothing"]).0, 2);
    assert_eq!(call(&["films"]).0, 2);
    assert_eq!(call(&["episodes", "."]).0, 2);
    assert_eq!(call(&["fetch", "."]).0, 2);
    let there = scratch("absent");
    let missing = there.join("absent").to_string_lossy().into_owned();
    assert_eq!(call(&["films", &missing]).0, 2);
    let (code, _, err) = call(&["episodes", &there.to_string_lossy(), "--answers", &missing]);
    assert_eq!((code, err), (2, format!("guards: cannot read the folder {missing}\n")));
}

#[test]
fn guards_is_reached_through_its_row_of_the_command_table() {
    let row = lazymkv_dev::COMMANDS.iter().find(|(name, _, _)| *name == "guards").map(|(_, _, synopsis)| *synopsis);
    assert_eq!(row, Some("films <dir> [--list] | episodes <dir> --answers DIR [--list] | fetch <dir> --answers DIR"));
}

#[test]
fn a_record_none_of_whose_titles_match_is_skipped() {
    let (log, _) = disc(&[(106, MAIN)]);
    let (_, other) = disc(&[(50, MAIN)]);
    let media = metadata(&film_metadata("Made Up"), "metadata").unwrap();
    assert!(matches!(film_disc(&log, &other, &media, None, "made-up"), Err(Skipped::NoMatch)));
    assert!(matches!(film_disc(&log, "not json", &media, None, "made-up"), Err(Skipped::Unreadable)));
}
