//! `lazymkv-dev episode-order` (phase 4 pull request 3, Task 1): the order in which a disc's episodes fall under the
//! two orders of suggestion, counted over TheDiscDB's series records. Needs no evidence clone.

use std::fs;
use std::path::{Path, PathBuf};

use lazymkv_core::plan::tv::DiscFormat;
use lazymkv_core::testsupport::scan_text;
use lazymkv_dev::cmd::episode_order::{disc_order, run, DiscOrder, Skipped};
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

const VIDEO: &[(u32, &str)] = &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (19, "1920x1080")];
const AUDIO: &[(u32, &str)] = &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];

/// A made-up Blu-ray scan and its record. Each row is (scan title, playlist, segment, minutes, type, episode).
fn made_up(rows: &[(u32, &str, u32, u32, &str, Option<u32>)]) -> (String, String) {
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
        .collect();
    let borrowed: Vec<Vec<(u32, &str)>> =
        attrs.iter().map(|row| row.iter().map(|(id, text)| (*id, text.as_str())).collect()).collect();
    let streams: &[(u32, &[(u32, &str)])] = &[(0, VIDEO), (1, AUDIO)];
    let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
        rows.iter().zip(&borrowed).map(|(row, attrs)| (row.0, attrs.as_slice(), streams)).collect();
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
fn order(format: DiscFormat, episodes: usize, by_title: bool, by_source: bool) -> DiscOrder {
    DiscOrder { format, episodes, by_title, by_source, other_titles: 0, format_differs: false }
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
