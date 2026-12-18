//! `lazymkv-dev episode-order` (phase 4 pull request 3, Task 1): the order in which a disc's episodes fall under the
//! two orders of suggestion, counted over TheDiscDB's series records. Needs no evidence clone.

use std::fs;
use std::path::{Path, PathBuf};

use lazymkv_core::plan::tv::{leave_out, DiscFormat, LeaveOut};
use lazymkv_core::testsupport::scan_text;
use lazymkv_dev::cmd::episode_order::{
    chosen_form, disc_order, leave_out_rows, run, DiscOrder, FormCounts, LeaveOutRow, Skipped, Wholly,
};
use lazymkv_dev::evidence::Ctx;

fn series() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/thediscdb/series")
}

fn read(release: &str, name: &str) -> String {
    fs::read_to_string(series().join(release).join(name)).unwrap()
}

/// A fresh folder under cargo's scratch space for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("episode-order-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn call(args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|word| word.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&Ctx::for_test(Path::new(".")), &args, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

const AUDIO: &[(u32, &str)] = &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];

/// A made-up Blu-ray scan and its record. Each row is (scan title, playlist, segment, minutes, type, episode).
fn made_up(rows: &[(u32, &str, u32, u32, &str, Option<u32>)]) -> (String, String) {
    made_up_shaped(rows, &[], &[])
}

/// The same with a video height in lines for each row (rows after the last given one keep 1080) and a scan size in
/// bytes for each row (a row after the last given one has none).
fn made_up_shaped(
    rows: &[(u32, &str, u32, u32, &str, Option<u32>)],
    heights: &[u32],
    sizes: &[u64],
) -> (String, String) {
    let attrs: Vec<Vec<(u32, String)>> = rows
        .iter()
        .map(|(_, file, segment, minutes, _, _)| {
            vec![
                (8, "8".to_string()),
                (9, format!("0:{minutes:02}:00")),
                (16, file.to_string()),
                (26, segment.to_string()),
            ]
        })
        .zip(0..)
        .map(|(mut row, at)| {
            if let Some(size) = sizes.get(at) {
                row.push((11, size.to_string()));
            }
            row
        })
        .collect();
    let pictures: Vec<String> = (0..rows.len())
        .map(|at| {
            let height = heights.get(at).copied().unwrap_or(1080);
            format!("{}x{height}", height / 9 * 16)
        })
        .collect();
    let video: Vec<Vec<(u32, &str)>> = pictures
        .iter()
        .map(|picture| vec![(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (19, picture.as_str())])
        .collect();
    let borrowed: Vec<Vec<(u32, &str)>> =
        attrs.iter().map(|row| row.iter().map(|(id, text)| (*id, text.as_str())).collect()).collect();
    let streams: Vec<Vec<(u32, &[(u32, &str)])>> =
        video.iter().map(|picture| vec![(0, picture.as_slice()), (1, AUDIO)]).collect();
    let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = rows
        .iter()
        .zip(borrowed.iter().zip(&streams))
        .map(|(row, (attrs, streams))| (row.0, attrs.as_slice(), streams.as_slice()))
        .collect();
    let log = scan_text(&[(1, "Blu-ray disc")], &titles);
    let record: Vec<String> = rows
        .iter()
        .map(|(index, file, segment, minutes, kind, episode)| {
            let item = match episode {
                Some(number) => format!(
                    "\"Item\": {{\"Title\": \"Made Up {index}\", \"Type\": \"{kind}\", \
                     \"Season\": \"01\", \"Episode\": \"{number:02}\"}},"
                ),
                None => format!(r#""Item": {{"Title": "Made Up {index}", "Type": "{kind}"}},"#),
            };
            format!(
                "{{\"Index\": {index}, \"SourceFile\": \"{file}\", \"SegmentMap\": \"{segment}\", \
                 \"Duration\": \"0:{minutes:02}:00\", {item} \"Tracks\": []}}"
            )
        })
        .collect();
    (log, format!(r#"{{"Format": "Blu-ray", "Titles": [{}]}}"#, record.join(", ")))
}

/// The expected counts of one pinned disc, from its `-summary.txt` read by hand (see the task report's table).
/// Every suggested group of these discs is an episode and none is left out by a form of the picture rule, so a disc
/// is wholly right under each form exactly when its episodes rise in its format's order (DVD by title, the rest by
/// source).
fn order(format: DiscFormat, episodes: usize, by_title: bool, by_source: bool) -> DiscOrder {
    let right = if format == DiscFormat::Dvd { by_title } else { by_source };
    let wholly = Wholly { none: right, height: right, rate: right, height_or_rate: right };
    DiscOrder { format, episodes, by_title, by_source, other_titles: 0, format_differs: false, wholly }
}

#[test]
fn the_four_pinned_series_discs_are_counted_as_their_summaries_say() {
    let chernobyl = "Chernobyl (2019)/2020-4k-US";
    let firefly = "Firefly (2002)/2003-dvd-the-complete-series";
    let counted = |release: &str, disc: &str| {
        disc_order(&read(release, &format!("{disc}.txt")), &read(release, &format!("{disc}.json")), disc)
    };
    // Disc 1: episodes 1, 3, 2 sit on titles 1, 7, 8 and on playlists 00801, 00803, 00802.
    assert_eq!(counted(chernobyl, "disc01"), Ok(order(DiscFormat::Uhd, 3, false, true)));
    // Disc 2: episodes 4, 5 sit on titles 6, 8 and on playlists 00801, 00802.
    assert_eq!(counted(chernobyl, "disc02"), Ok(order(DiscFormat::Uhd, 2, true, true)));
    // Disc 1: episodes 1, 2, 3 on DVD titles 01, 02, 03.
    assert_eq!(counted(firefly, "disc01"), Ok(order(DiscFormat::Dvd, 3, true, true)));
    // Disc 2: episodes 4, 5, 6, 7 on DVD titles 01, 02, 03, 11 (numbers, not text).
    assert_eq!(counted(firefly, "disc02"), Ok(order(DiscFormat::Dvd, 4, true, true)));
}

#[test]
fn the_pinned_series_folder_reports_two_dvd_discs_and_two_uhd_discs() {
    let (code, out, err) = call(&[&series().to_string_lossy()]);
    assert_eq!((code, err.as_str()), (0, ""));
    let rows: Vec<Vec<&str>> = out.lines().map(|line| line.split_whitespace().collect()).collect();
    let row = |format: &str| {
        rows.iter().find(|words| words.first() == Some(&format)).unwrap_or_else(|| panic!("{out}"))
    };
    assert_eq!(row("dvd")[1], "2", "{out}");
    assert_eq!(row("uhd")[1], "2", "{out}");
    assert_eq!(row("blu-ray")[1], "0", "{out}");
    assert_eq!(row("all")[1], "4", "{out}");
    assert!(out.contains("skipped: 0 no scan log, 0 unreadable, 0 no title matched"), "{out}");
    assert!(out.contains("TheDiscDB names another format than the scan on 0 discs"), "{out}");
}

#[test]
fn a_disc_whose_episodes_fall_in_title_order_but_not_source_order_is_counted_so() {
    let (log, record) = made_up(&[
        (0, "00803.mpls", 1, 43, "Episode", Some(1)),
        (1, "00802.mpls", 2, 43, "Episode", Some(2)),
        (2, "00801.mpls", 3, 43, "Episode", Some(3)),
    ]);
    assert_eq!(
        disc_order(&log, &record, "made-up"),
        Ok(DiscOrder {
            format: DiscFormat::BluRay,
            episodes: 3,
            by_title: true,
            by_source: false,
            other_titles: 0,
            format_differs: false,
            wholly: Wholly::default(),
        })
    );
}

#[test]
fn an_episode_length_extra_is_counted_as_a_title_that_is_no_episode() {
    let (log, record) = made_up(&[
        (0, "00801.mpls", 1, 43, "Episode", Some(1)),
        (1, "00802.mpls", 2, 43, "Episode", Some(2)),
        (2, "00803.mpls", 3, 25, "Extra", None),
    ]);
    let counted = disc_order(&log, &record, "made-up").unwrap();
    assert_eq!((counted.episodes, counted.other_titles), (2, 1));
}

#[test]
fn a_record_without_its_scan_log_is_skipped_as_no_log() {
    let dir = scratch("no-log");
    let (_, record) = made_up(&[(0, "00801.mpls", 1, 43, "Episode", Some(1))]);
    fs::write(dir.join("disc01.json"), record).unwrap();
    let (code, out, err) = call(&[&dir.to_string_lossy()]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("skipped: 1 no scan log, 0 unreadable, 0 no title matched"), "{out}");
}

#[test]
fn a_record_none_of_whose_titles_match_is_skipped_as_no_match() {
    let (log, _) = made_up(&[(0, "00801.mpls", 1, 43, "Episode", Some(1))]);
    let (_, other) = made_up(&[(0, "00999.mpls", 9, 43, "Episode", Some(1))]);
    assert_eq!(disc_order(&log, &other, "made-up"), Err(Skipped::NoMatch));
    assert_eq!(disc_order(&log, "not json", "made-up"), Err(Skipped::Unreadable));
}

#[test]
fn a_folder_that_cannot_be_read_or_a_missing_argument_exits_2() {
    let dir = scratch("absent");
    let missing = dir.join("absent").to_string_lossy().into_owned();
    assert_eq!(call(&[&missing]).0, 2);
    assert_eq!(call(&[]).0, 2);
}

#[test]
fn episode_order_is_reached_through_its_row_of_the_command_table() {
    let at = lazymkv_dev::COMMANDS.iter().position(|(name, _, _)| *name == "sheet").unwrap();
    let next = lazymkv_dev::COMMANDS.get(at + 1).map(|(name, _, synopsis)| (*name, *synopsis));
    assert_eq!(next, Some(("episode-order", "<dir>")));
    let shown = series().to_string_lossy().into_owned();
    let argv: Vec<String> = ["episode-order", shown.as_str()].iter().map(|word| word.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(lazymkv_dev::dispatch(&Ctx::for_test(Path::new(".")), &argv, &mut out, &mut err), 0);
    assert_eq!(String::from_utf8(out).unwrap(), call(&[&series().to_string_lossy()]).1);
}

/// A disc with one title of lower picture first, then three episodes of the higher one (all 43 minutes).
fn feature_first(feature_kind: &str, feature_episode: Option<u32>, rest: [u32; 3]) -> (String, String) {
    made_up_shaped(
        &[
            (0, "00801.mpls", 1, 43, feature_kind, feature_episode),
            (1, "00802.mpls", 2, 43, "Episode", Some(rest[0])),
            (2, "00803.mpls", 3, 43, "Episode", Some(rest[1])),
            (3, "00804.mpls", 4, 43, "Episode", Some(rest[2])),
        ],
        &[1080, 2160, 2160, 2160],
        &[],
    )
}

#[test]
fn a_disc_with_a_lower_picture_feature_first_is_gained_under_height() {
    let (log, record) = feature_first("Extra", None, [1, 2, 3]);
    let counted = disc_order(&log, &record, "made-up").unwrap();
    assert_eq!((counted.episodes, counted.other_titles), (3, 1));
    // Without a rule the feature is suggested first and is no episode; Height leaves it out. No sizes: Rate marks none.
    let expected = Wholly { none: false, height: true, rate: false, height_or_rate: true };
    assert_eq!(counted.wholly, expected);
}

#[test]
fn a_disc_whose_lower_picture_title_is_an_episode_is_lost_under_height() {
    let (log, record) = feature_first("Episode", Some(1), [2, 3, 4]);
    let counted = disc_order(&log, &record, "made-up").unwrap();
    assert_eq!((counted.episodes, counted.other_titles), (4, 0));
    let expected = Wholly { none: true, height: false, rate: true, height_or_rate: false };
    assert_eq!(counted.wholly, expected);
}

#[test]
fn a_disc_with_a_low_rate_feature_first_is_gained_under_rate() {
    let (log, record) = made_up_shaped(
        &[
            (0, "00801.mpls", 1, 43, "Extra", None),
            (1, "00802.mpls", 2, 43, "Episode", Some(1)),
            (2, "00803.mpls", 3, 43, "Episode", Some(2)),
            (3, "00804.mpls", 4, 43, "Episode", Some(3)),
        ],
        &[],
        &[100_000_000, 5_000_000_000, 5_000_000_000, 5_000_000_000],
    );
    let counted = disc_order(&log, &record, "made-up").unwrap();
    let expected = Wholly { none: false, height: false, rate: true, height_or_rate: true };
    assert_eq!(counted.wholly, expected);
}

#[test]
fn episodes_out_of_order_stay_wrong_under_every_form() {
    let (log, record) = feature_first("Extra", None, [3, 2, 1]);
    let counted = disc_order(&log, &record, "made-up").unwrap();
    assert_eq!(counted.wholly, Wholly::default());
}

fn counted_disc(episodes: usize, wholly: Wholly) -> Result<DiscOrder, Skipped> {
    Ok(DiscOrder {
        format: DiscFormat::BluRay,
        episodes,
        by_title: true,
        by_source: true,
        other_titles: 0,
        format_differs: false,
        wholly,
    })
}

#[test]
fn the_rows_count_right_gained_and_lost_over_the_discs_with_episodes_only() {
    let gained = Wholly { none: false, height: true, rate: false, height_or_rate: true };
    let lost = Wholly { none: true, height: false, rate: true, height_or_rate: false };
    let same = Wholly { none: true, height: true, rate: true, height_or_rate: true };
    let rows = [
        counted_disc(3, gained),
        counted_disc(3, gained),
        counted_disc(4, lost),
        counted_disc(2, same),
        // No episode among the suggested groups: not counted, whatever the booleans say.
        counted_disc(0, same),
        Err(Skipped::NoMatch),
    ];
    let (per_format, all) = leave_out_rows(&rows);
    let blu_ray = per_format[&DiscFormat::BluRay];
    assert_eq!(blu_ray, all);
    assert_eq!(per_format[&DiscFormat::Dvd], LeaveOutRow::default());
    let counts = |right, gained, lost| FormCounts { right, gained, lost };
    assert_eq!(
        blu_ray,
        LeaveOutRow {
            discs: 4,
            none_right: 2,
            height: counts(3, 2, 1),
            rate: counts(2, 0, 0),
            height_or_rate: counts(3, 2, 1),
        }
    );
}

#[test]
fn the_report_prints_a_second_table_after_the_first_with_counts_only() {
    let (code, out, err) = call(&[&series().to_string_lossy()]);
    assert_eq!((code, err.as_str()), (0, ""));
    let lines: Vec<&str> = out.lines().collect();
    let blank = lines.iter().position(|line| line.is_empty()).unwrap_or_else(|| panic!("{out}"));
    let second: Vec<Vec<&str>> = lines[blank + 1..].iter().map(|line| line.split_whitespace().collect()).collect();
    assert!(second[0].iter().any(|word| word.starts_with("height")), "{out}");
    let names: Vec<&str> = second[1..].iter().map(|words| words[0]).collect();
    assert_eq!(names, ["dvd", "blu-ray", "uhd", "all"], "{out}");
    for words in &second[1..] {
        assert_eq!(words.len(), 12, "{out}");
        assert!(words[1..].iter().all(|word| word.parse::<usize>().is_ok()), "{out}");
    }
    // The two pinned UHD discs and the two pinned DVD discs each have episodes.
    assert_eq!(second[1][1], "2", "{out}");
    assert_eq!(second[3][1], "2", "{out}");
}

#[test]
fn the_form_with_the_most_wholly_right_discs_is_chosen_if_the_losses_are_a_tenth_of_the_gains_at_most() {
    let counts = |right, gained, lost| FormCounts { right, gained, lost };
    let row = |none_right, height, rate, height_or_rate| LeaveOutRow {
        discs: 100,
        none_right,
        height,
        rate,
        height_or_rate,
    };
    // The most right wins when its losses are within a tenth of its gains.
    assert_eq!(chosen_form(&row(50, counts(60, 20, 2), counts(55, 10, 5), counts(58, 12, 4))), LeaveOut::Height);
    // A form with more right discs but too many lost is passed over (3 * 10 > 20); the next best is taken.
    assert_eq!(chosen_form(&row(50, counts(60, 20, 3), counts(55, 10, 1), counts(58, 12, 4))), LeaveOut::Rate);
    // A tie takes the earlier form, None first.
    assert_eq!(chosen_form(&row(50, counts(50, 0, 0), counts(50, 0, 0), counts(50, 0, 0))), LeaveOut::None);
    assert_eq!(chosen_form(&row(50, counts(51, 20, 1), counts(51, 1, 0), counts(51, 1, 0))), LeaveOut::Height);
    assert_eq!(chosen_form(&row(50, counts(40, 0, 10), counts(40, 0, 10), counts(40, 0, 10))), LeaveOut::None);
}

/// The measurement of 2026-12-17 over TheDiscDB's series records (commit b54d1922) with the command's second table:
/// the counts written here, per format, set `LEAVE_OUT` by plan ruling LO-R3.
#[test]
fn the_table_of_forms_is_what_the_measured_counts_choose() {
    let counts = |right, gained, lost| FormCounts { right, gained, lost };
    let dvd = LeaveOutRow {
        discs: 601,
        none_right: 464,
        height: counts(464, 0, 0),
        rate: counts(464, 0, 0),
        height_or_rate: counts(464, 0, 0),
    };
    let blu_ray = LeaveOutRow {
        discs: 1839,
        none_right: 1111,
        height: counts(1212, 103, 2),
        rate: counts(1243, 134, 2),
        height_or_rate: counts(1263, 154, 2),
    };
    let uhd = LeaveOutRow {
        discs: 182,
        none_right: 124,
        height: counts(150, 26, 0),
        rate: counts(135, 11, 0),
        height_or_rate: counts(150, 26, 0),
    };
    assert_eq!(chosen_form(&dvd), LeaveOut::None);
    assert_eq!(chosen_form(&blu_ray), LeaveOut::HeightOrRate);
    assert_eq!(chosen_form(&uhd), LeaveOut::Height);
    for (format, row) in [(DiscFormat::Dvd, dvd), (DiscFormat::BluRay, blu_ray), (DiscFormat::Uhd, uhd)] {
        assert_eq!(leave_out(format), chosen_form(&row), "{format:?}");
    }
}
