//! `lazymkv-dev episode-replay` (PU-15 of the design's section 16.1): the suggested episode numbers of a season's discs
//! put in one after another, held against TheDiscDB's records. Needs no evidence clone.

use std::fs;
use std::path::{Path, PathBuf};

use lazymkv_core::disc::disc;
use lazymkv_core::lookup::name::{disc_name, DiscName};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::lookup::LookupInputs;
use lazymkv_core::plan::movie::LibraryFacts;
use lazymkv_core::plan::tv::{assign, first_unknown, DiscFormat, SeasonSession};
use lazymkv_core::plan::{plan, PlanInputs, PlannedRole};
use lazymkv_core::recording::text_mode;
use lazymkv_core::remembered::Overrides;
use lazymkv_core::robot::parse;
use lazymkv_core::settings::Settings;
use lazymkv_dev::cmd::episode_order::{label_numbers, Skipped};
use lazymkv_dev::cmd::episode_replay::{replay, run, suggested_numbers, Inserted, Replayed, Right};
use lazymkv_dev::evidence::Ctx;

mod made_up_disc;
use made_up_disc::{made_up, untidy_blu_ray, Row};

/// A Blu-ray of 43-minute episodes of season 1 with these numbers, in title order.
fn blu_ray(label: &str, numbers: &[u32]) -> Inserted {
    let texts: Vec<String> = numbers.iter().map(u32::to_string).collect();
    made_up(false, label, &texts.iter().map(|text| (43, Some((1, text.as_str())))).collect::<Vec<Row<'_>>>())
}

fn replayed(discs: &[Inserted]) -> Vec<Replayed> {
    replay(discs).into_iter().map(|disc| disc.unwrap()).collect()
}

fn right(titles: usize, disc: bool, order: bool) -> Right {
    Right { titles, disc, order }
}

#[test]
fn a_later_disc_is_exact_with_the_earlier_disc_known_and_wrong_without_it() {
    let found = replayed(&[blu_ray("SHOW_S1_D1", &[1, 2, 3]), blu_ray("SHOW_S1_D2", &[4, 5, 6])]);
    let first = Replayed {
        format: DiscFormat::BluRay,
        later: false,
        show_known: false,
        number: Some(1),
        first_episode: 1,
        episodes: 3,
        others: 0,
        known: right(3, true, true),
        unknown: right(3, true, true),
        asked: right(3, true, true),
    };
    let second = Replayed {
        later: true,
        show_known: true,
        number: Some(2),
        first_episode: 4,
        unknown: right(0, false, false),
        ..first.clone()
    };
    assert_eq!(found, [first, second]);
}

#[test]
fn a_title_that_is_no_episode_takes_a_number_and_only_order_alone_stays_right() {
    // The extra lies first: it takes episode 1 and every episode is off by one. Marked as not wanted by the owner, the
    // order of the rest is right.
    let disc = made_up(false, "SHOW", &[(43, None), (43, Some((1, "1"))), (43, Some((1, "2")))]);
    let found = replayed(&[disc]);
    assert_eq!((found[0].episodes, found[0].others), (2, 1));
    assert_eq!(found[0].known, right(0, false, true));
    // The extra lies last: every episode is right, and the disc is not, since the extra takes episode 3.
    let disc = made_up(false, "SHOW", &[(43, Some((1, "1"))), (43, Some((1, "2"))), (43, None)]);
    assert_eq!(replayed(&[disc])[0].known, right(2, false, true));
}

#[test]
fn a_title_of_two_episodes_is_not_exact_without_tmdbs_running_times() {
    let disc = made_up(false, "SHOW", &[(43, Some((1, "1"))), (86, Some((1, "2-3"))), (43, Some((1, "4")))]);
    assert_eq!(replayed(&[disc])[0].known, right(1, false, false));
}

#[test]
fn episodes_out_of_order_are_wrong_even_when_the_first_episode_is_asked() {
    let found = replayed(&[blu_ray("SHOW", &[5, 4, 6])]);
    assert_eq!((found[0].first_episode, found[0].asked), (4, right(1, false, false)));
}

#[test]
fn a_disc_without_a_scan_log_still_holds_its_episodes_for_the_discs_after_it() {
    let mut second = blu_ray("SHOW_D2", &[4, 5]);
    second.log = None;
    let found = replay(&[blu_ray("SHOW_D1", &[1, 2, 3]), second, blu_ray("SHOW_D3", &[6, 7])]);
    assert_eq!(found[1], Err(Skipped::NoLog));
    let third = found[2].as_ref().unwrap();
    assert_eq!((third.later, third.known, third.unknown), (true, right(2, true, true), right(0, false, false)));
}

#[test]
fn a_set_that_holds_the_season_in_two_formats_is_replayed_once_per_format() {
    let dvd = made_up(true, "SHOW_D1", &[(43, Some((1, "1"))), (43, Some((1, "2")))]);
    let found = replayed(&[blu_ray("SHOW_D1", &[1, 2]), dvd]);
    assert_eq!((found[1].format, found[1].later, found[1].show_known), (DiscFormat::Dvd, false, false));
    assert_eq!(found[1].known, right(2, true, true));
}

#[test]
fn a_disc_that_crosses_two_seasons_is_read_as_the_season_of_most_of_its_episodes() {
    let first = blu_ray("SHOW_D1", &[1, 2]);
    let crossing = made_up(false, "SHOW_D2", &[(43, Some((1, "3"))), (43, Some((2, "1"))), (43, Some((2, "2")))]);
    let third = made_up(false, "SHOW_D3", &[(43, Some((2, "3"))), (43, Some((2, "4")))]);
    let found = replayed(&[first, crossing, third]);
    // Season 2 is new on the second disc, whose season 1 title takes episode 1 and moves the rest.
    let second = &found[1];
    assert_eq!((second.later, second.show_known, second.first_episode), (false, true, 1));
    assert_eq!(second.known, right(0, false, false));
    // Both seasons' episodes are held: the third disc goes on at season 2, episode 3.
    assert_eq!((found[2].later, found[2].known), (true, right(2, true, true)));
}

#[test]
fn the_first_episode_is_the_lowest_of_the_season_the_disc_is_read_as() {
    let crossing = made_up(false, "SHOW_D2", &[(43, Some((1, "3"))), (43, Some((2, "5"))), (43, Some((2, "6")))]);
    assert_eq!(replayed(&[crossing])[0].first_episode, 5);
}

#[test]
fn an_episode_too_short_to_be_ripped_is_not_held_for_the_discs_after_it() {
    // Episode 1 is shorter than 15 minutes: lazymkv does not rip it from a disc no database knows, so the owner cannot
    // answer it, and the season's next free episode stays 1.
    let first = made_up(false, "SHOW_D1", &[(14, Some((1, "1"))), (43, Some((1, "2"))), (43, Some((1, "3")))]);
    let found = replayed(&[first, blu_ray("SHOW_D2", &[4, 5])]);
    assert_eq!((found[1].later, found[1].known), (true, right(0, false, false)));
}

#[test]
fn a_blu_ray_is_replayed_by_its_playlists_without_its_play_all_and_its_smaller_extra() {
    let found = replayed(&[untidy_blu_ray("SHOW_D1"), blu_ray("SHOW_D2", &[4, 5])]);
    assert_eq!(found[0].known, right(3, true, true));
    assert_eq!((found[0].episodes, found[0].others), (3, 1));
    assert_eq!(found[1].known, right(2, true, true));
}

#[test]
fn a_disc_with_no_episode_among_its_suggested_titles_has_no_first_episode() {
    let found = replayed(&[made_up(false, "SHOW", &[(43, None), (10, Some((1, "1")))])]);
    assert_eq!((found[0].episodes, found[0].others, found[0].first_episode), (0, 1, 0));
}

#[test]
fn the_episode_texts_of_thediscdb_are_read_with_their_lists() {
    assert_eq!(label_numbers("4"), [4]);
    assert_eq!(label_numbers("12-13"), [12, 13]);
    assert_eq!(label_numbers("5 - 7"), [5, 6, 7]);
    assert_eq!(label_numbers("1 & 2"), [1, 2]);
    assert_eq!(label_numbers("22,24,23,25-28"), [22, 23, 24, 25, 26, 27, 28]);
    assert_eq!(label_numbers("8-11 + 2 OVA's"), [0u32; 0]);
    assert_eq!(label_numbers("3 &"), [0u32; 0]);
    assert_eq!(label_numbers(""), [0u32; 0]);
}

fn pinned() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/thediscdb/series")
}

/// The numbers the command counts are the planner's own: for the pinned discs and a Blu-ray with a play-all and an
/// extra, with nothing known and with a session, `plan::plan` for the same show and season suggests the same numbers
/// for the same titles. The command numbers every disc, and the planner suggests no number on a later disc with no
/// earlier one known (PU-15), so the planner is asked with the disc's number taken off its name; with the number, it
/// suggests the same titles and no number just where the first episode is not known.
#[test]
fn the_counted_suggestions_are_the_planners() {
    let settings = Settings::default();
    let library = LibraryFacts::default();
    let show = TmdbIdentity { kind: TmdbKind::Tv, id: 1 };
    let owner = Overrides { identity: Some(show), season: Some(1), ..Overrides::default() };
    let mut held = SeasonSession::new(1, 1, None);
    assign(&mut held, "earlier", &[(1, 0), (2, 0), (3, 0)]);
    let (mut compared, mut asked) = (0, 0);
    let read = |path: &'static str| (path, fs::read_to_string(pinned().join(path)).unwrap());
    for (path, log) in [
        read("Firefly (2002)/2003-dvd-the-complete-series/disc01.txt"),
        read("Firefly (2002)/2003-dvd-the-complete-series/disc02.txt"),
        read("Chernobyl (2019)/2020-4k-US/disc01.txt"),
        read("Chernobyl (2019)/2020-4k-US/disc02.txt"),
        ("the untidy Blu-ray", untidy_blu_ray("SHOW").log.unwrap()),
    ] {
        let scanned = disc(&parse(&text_mode(&log))).unwrap();
        let name = disc_name(None, scanned.volume_label.as_deref());
        let numberless = name.clone().map(|name| DiscName { disc: None, ..name });
        for sessions in [vec![], vec![held.clone()]] {
            let planned = |name: Option<&DiscName>| {
                let inputs = PlanInputs {
                    disc: &scanned,
                    fingerprint: None,
                    disc_id: None,
                    lookups: LookupInputs { name, ..LookupInputs::default() },
                    remembered: None,
                    overrides: Some(&owner),
                    earlier: None,
                    sessions: &sessions,
                    library: &library,
                    settings: &settings,
                };
                let mut planned: Vec<(u32, Vec<u32>)> = plan(&inputs)
                    .unwrap()
                    .titles
                    .iter()
                    .map(|title| match &title.role {
                        PlannedRole::Episode(episode) if title.suggested => (title.title, episode.episodes.clone()),
                        other => panic!("{path}: {other:?}"),
                    })
                    .collect();
                planned.sort();
                planned
            };
            let mut counted = suggested_numbers(&scanned, 1, None, sessions.first());
            counted.sort();
            assert!(!counted.is_empty(), "{path}");
            assert_eq!(counted, planned(numberless.as_ref()), "{path}");
            compared += 1;
            if first_unknown(name.as_ref().and_then(|name| name.disc), sessions.first()).is_some() {
                counted.iter_mut().for_each(|(_, numbers)| numbers.clear());
                asked += 1;
            }
            assert_eq!(counted, planned(name.as_ref()), "{path}");
        }
    }
    // Both later discs say their number in their name; with the session, neither is asked for its first episode.
    assert_eq!((compared, asked), (10, 2));
}

fn call(args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|word| word.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&Ctx::for_test(Path::new(".")), &args, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// A fresh folder under cargo's scratch space for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("episode-replay-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn save(release: &Path, stem: &str, disc: &Inserted) {
    fs::create_dir_all(release).unwrap();
    if let Some(log) = &disc.log {
        fs::write(release.join(format!("{stem}.txt")), log).unwrap();
    }
    if let Some(record) = &disc.record {
        fs::write(release.join(format!("{stem}.json")), record).unwrap();
    }
}

/// The words of the first line that starts with these words.
fn row<'a>(out: &'a str, start: &[&str]) -> Vec<&'a str> {
    let lines = out.lines().map(|line| line.split_whitespace().collect::<Vec<&str>>());
    lines.into_iter().find(|words| words.starts_with(start)).unwrap_or_else(|| panic!("no {start:?} in:\n{out}"))
}

#[test]
fn the_report_counts_each_release_by_itself_in_the_order_of_the_disc_numbers() {
    let dir = scratch("report");
    let one = dir.join("Made Up Show (2001)/first-release");
    // disc2 before disc10: numbers, not text.
    save(&one, "disc1", &blu_ray("MADE_UP_D1", &[1, 2]));
    save(&one, "disc2", &blu_ray("MADE_UP_D2", &[3, 4]));
    save(&one, "disc10", &blu_ray("MADE_UP_D3", &[5, 6]));
    // Another release of the show starts again at episode 1.
    save(&dir.join("Made Up Show (2001)/second-release"), "disc01", &blu_ray("MADE_UP", &[1, 2]));
    let (code, out, err) = call(&[&dir.to_string_lossy()]);
    assert_eq!((code, err.as_str()), (0, ""));
    // Format, disc; discs, titles; with the earlier discs known: titles, discs, order alone; with none known; asked.
    assert_eq!(row(&out, &["blu-ray", "first"])[2..], ["2", "4", "4", "2", "2", "4", "2", "2", "4", "2", "2"], "{out}");
    assert_eq!(row(&out, &["blu-ray", "later"])[2..], ["2", "4", "4", "2", "2", "0", "0", "0", "4", "2", "2"], "{out}");
    assert_eq!(row(&out, &["dvd", "first"])[2..4], ["0", "0"], "{out}");
    assert_eq!(row(&out, &["all", "later"])[2..], row(&out, &["blu-ray", "later"])[2..], "{out}");
    let skipped = "skipped: 0 no scan log, 0 unreadable, 0 no title matched, 0 with no episode suggested";
    assert!(out.contains(skipped), "{out}");
    assert!(!out.to_lowercase().contains("made"), "{out}");
}

#[test]
fn the_report_counts_what_the_discs_own_number_says_when_no_earlier_disc_is_known() {
    let dir = scratch("numbers");
    let release = dir.join("Made Up Show (2001)/set");
    // An extra after the episodes: right by order alone, not without a correction.
    let first = made_up(false, "MADE_UP_D1", &[(43, Some((1, "1"))), (43, Some((1, "2"))), (43, None)]);
    save(&release, "disc01", &first);
    save(&release, "disc02", &blu_ray("MADE_UP_D2", &[3, 4]));
    // The set counts its discs on through the seasons: disc 3 starts season 2.
    save(&release, "disc03", &made_up(false, "MADE_UP_D3", &[(43, Some((2, "1"))), (43, Some((2, "2")))]));
    save(&release, "disc04", &made_up(false, "MADE_UP", &[(43, Some((2, "3"))), (43, Some((2, "4")))]));
    let (_, out, _) = call(&[&dir.to_string_lossy()]);
    // Nothing known at all: discs, starting at episode 1, starting later; from episode 1 right, and right by order
    // alone; right when asked.
    assert_eq!(row(&out, &["alone", "blu-ray", "none"])[3..], ["1", "0", "1", "0", "0", "1"], "{out}");
    assert_eq!(row(&out, &["alone", "blu-ray", "1"])[3..], ["1", "1", "0", "0", "1", "0"], "{out}");
    assert_eq!(row(&out, &["alone", "blu-ray", "2+"])[3..], ["2", "1", "1", "1", "1", "2"], "{out}");
    // The set's opening disc, in turn: the one put in with nothing of the show known.
    assert_eq!(row(&out, &["opening", "blu-ray", "none"])[3..], ["0", "0", "0", "0", "0", "0"], "{out}");
    assert_eq!(row(&out, &["opening", "blu-ray", "1"])[3..], ["1", "1", "0", "0", "1", "0"], "{out}");
    // In turn, only the discs of a season none of whose discs is known, after an earlier disc of the show.
    assert_eq!(row(&out, &["in-turn", "blu-ray", "none"])[3..], ["0", "0", "0", "0", "0", "0"], "{out}");
    assert_eq!(row(&out, &["in-turn", "blu-ray", "2+"])[3..], ["1", "1", "0", "1", "1", "1"], "{out}");
}

#[test]
fn skipped_records_and_discs_without_a_suggested_episode_are_counted_apart() {
    let dir = scratch("skipped");
    let release = dir.join("Made Up Show (2001)/set");
    let mut no_log = blu_ray("MADE_UP", &[1]);
    no_log.log = None;
    save(&release, "disc01", &no_log);
    save(&release, "disc02", &Inserted { log: blu_ray("X", &[1]).log, record: Some("not json".to_string()) });
    save(&release, "disc03", &made_up(false, "MADE_UP", &[(43, None)]));
    let (code, out, _) = call(&[&dir.to_string_lossy()]);
    assert_eq!(code, 0);
    let skipped = "skipped: 1 no scan log, 1 unreadable, 0 no title matched, 1 with no episode suggested";
    assert!(out.contains(skipped), "{out}");
}

#[test]
fn a_folder_that_cannot_be_read_or_a_missing_argument_exits_2() {
    let missing = scratch("absent").join("absent").to_string_lossy().into_owned();
    let (code, _, err) = call(&[&missing]);
    assert_eq!(code, 2);
    assert!(err.starts_with("episode-replay: cannot read the folder"), "{err}");
    assert_eq!(call(&[]).0, 2);
}

#[test]
fn episode_replay_is_reached_through_its_row_of_the_command_table() {
    let row = lazymkv_dev::COMMANDS.iter().find(|(name, _, _)| *name == "episode-replay");
    assert_eq!(row.map(|(_, _, synopsis)| *synopsis), Some("<dir>"));
    let shown = pinned().to_string_lossy().into_owned();
    let argv = ["episode-replay".to_string(), shown.clone()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(lazymkv_dev::dispatch(&Ctx::for_test(Path::new(".")), &argv, &mut out, &mut err), 0);
    let out = String::from_utf8(out).unwrap();
    assert_eq!(out, call(&[&shown]).1);
    // The pinned series: Firefly's DVD discs 1 and 2 (episodes 1 to 3, 4 to 7), Chernobyl's UHD discs (1 to 3, 4, 5).
    assert_eq!(row_words(&out, "dvd", "later"), ["1", "4", "4", "1"], "{out}");
    assert_eq!(row_words(&out, "uhd", "later"), ["1", "2", "2", "1"], "{out}");
}

/// The discs, the titles, and the exact titles and discs with the earlier discs known of one row.
fn row_words(out: &str, format: &str, disc: &str) -> Vec<String> {
    row(out, &[format, disc])[2..6].iter().map(|word| word.to_string()).collect()
}
