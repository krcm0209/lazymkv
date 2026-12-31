//! Tests of the film's sheet of a job that keeps its extras (the what-to-keep design, part 9.5; plan 6, Task 7).

use super::*;
use crate::keep::{todays_answers, Keep, KeepOrLeave};
use crate::plan::guards::ShortFilm;

/// The settings of a job whose answers are today's rules, but for this one about extras.
fn answered(extras: KeepOrLeave) -> Settings {
    Settings { keep: Some(Keep { extras: Some(extras), ..todays_answers() }), ..library_folders() }
}

pub(crate) fn keeping() -> Settings {
    answered(KeepOrLeave::Keep)
}

/// The key of the scan title `number` of `disc_with`: 3 is t01-00803.
fn key_of(number: u32) -> String {
    format!("t{:02}-{:05}", number - SCAN_TITLE, 800 + number)
}

/// `film_disc`'s film, title 2, and after it one title for each of `lengths`, from title 3 on.
pub(crate) fn disc_with(lengths: &[&str]) -> Disc {
    let film: &[(u32, &[(u32, &str)])] = &[
        (0, UHD_VIDEO),
        (1, ENG_TRUEHD_ATMOS),
        (8, ENG_AC3_2CH),
        (9, ENG_PGS),
        (10, ENG_PGS),
        (11, FRA_PGS),
        (33, ENG_PGS),
    ];
    let other: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_AC3_2CH)];
    let names: Vec<(String, String)> =
        (0..lengths.len()).map(|at| (format!("{:05}.mpls", 803 + at), format!("{}", 10 + at))).collect();
    let extras: Vec<Vec<(u32, &str)>> = lengths
        .iter()
        .zip(&names)
        .map(|(length, (playlist, segment))| {
            vec![(8, "4"), (9, *length), (11, "1000000000"), (16, playlist.as_str()), (26, segment.as_str())]
        })
        .collect();
    let attrs: &[(u32, &str)] =
        &[(8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00801.mpls"), (26, "1,2,3")];
    let mut titles = vec![(SCAN_TITLE, attrs, film)];
    titles.extend(extras.iter().enumerate().map(|(at, attrs)| (SCAN_TITLE + 1 + at as u32, attrs.as_slice(), other)));
    disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap()
}

/// `record`'s job of `disc_with`'s disc, nothing in doubt, with every title but the film planned and ripped as an
/// extra.
pub(crate) fn job(disc: &Disc) -> JobRecord {
    let mut held = record(disc);
    decided(&mut held).reviews = vec![];
    for number in disc.titles.keys().copied().filter(|number| *number != SCAN_TITLE) {
        let scanned = disc.title(number).unwrap();
        held.plan.as_mut().unwrap().titles.push(PlannedTitle {
            key: key_of(number),
            title: number,
            role: PlannedRole::Extra { kind: ExtraKind::Other, name: None },
            seconds: scanned.seconds,
            size: scanned.size,
            source_file: scanned.source_file.clone(),
            suggested: false,
            remembered: false,
        });
        let ripped = TitleRecord { key: key_of(number), scan_title: number, decision: None, ..held.titles[0].clone() };
        held.titles.push(ripped);
    }
    held
}

/// The whole sheet of `record` for a job with these settings, each title staged.
pub(crate) fn sheet_with(record: &JobRecord, disc: &Disc, settings: &Settings) -> ReviewDoc {
    sheet_beside(record, disc, settings, None)
}

/// `sheet_with` with TMDb's record of the film in hand, as a real job has it.
pub(crate) fn sheet_beside(
    record: &JobRecord,
    disc: &Disc,
    settings: &Settings,
    tmdb: Option<&TmdbRecord>,
) -> ReviewDoc {
    the_sheet(record, disc, settings, tmdb, true)
}

/// The sheet as it comes without `--all`: a held job's has only the points that are open.
fn open_points(record: &JobRecord, disc: &Disc, settings: &Settings) -> ReviewDoc {
    the_sheet(record, disc, settings, None, false)
}

fn the_sheet(
    record: &JobRecord,
    disc: &Disc,
    settings: &Settings,
    tmdb: Option<&TmdbRecord>,
    all: bool,
) -> ReviewDoc {
    let staged: BTreeMap<String, String> = record
        .titles
        .iter()
        .map(|title| (title.key.clone(), format!("S:/staging/job-1/rip/{}/title.mkv", title.key)))
        .collect();
    let none = BTreeMap::new();
    build(&DocInputs {
        record,
        disc,
        staged: &staged,
        lines: &BTreeMap::new(),
        unread: &BTreeMap::new(),
        collisions: &none,
        nothing_at: &BTreeSet::new(),
        all,
        rip: RipCheck::Kept,
        search: None,
        with: ReviewWith::default(),
        tmdb,
        tmdb_missing: None,
        folder: None,
        sessions: &[],
        session_order: &[],
        settings,
    })
    .unwrap()
}

/// The scan titles of the extras that the sheet only counts.
fn counted(doc: &ReviewDoc) -> Vec<u32> {
    doc.extras.iter().map(|extra| extra.scan_title).collect()
}

/// The refusal of any answer for the scan title `number`, an extra without a line.
fn takes_no_answer(number: u32) -> Result<(), String> {
    Err(format!("title {number} is an extra and takes no answer here"))
}

#[test]
fn a_film_s_sheet_counts_its_extras_and_asks_nothing_about_them() {
    let disc = disc_with(&["0:10:00", "0:02:30", "0:31:00"]);
    let mut held = job(&disc);
    // What the drive said of an extra is no reason of the job.
    held.titles[1].rip_reviews = vec![ReviewReason::ReadErrors];
    let doc = sheet_with(&held, &disc, &keeping());
    assert!(doc.extras_kept);
    assert_eq!(counted(&doc), [3, 4, 5]);
    let shown: Vec<u32> = doc.titles.iter().map(|title| title.scan_title).collect();
    assert_eq!(shown, [SCAN_TITLE]);
    assert_eq!(doc.reasons, []);
    let of_an_extra = |text: &String| (3..6).any(|number| text.starts_with(&key_of(number)));
    assert!(doc.points.iter().all(|point| !point.title_key.iter().any(of_an_extra)), "{:?}", doc.points);
    assert!(doc.points.iter().all(|point| !point.items.iter().any(of_an_extra)), "{:?}", doc.points);
    let text = render(&doc);
    let said = format!("\n\n3 extras go beside the movie. They need no answer.\nFiles as: {FINAL}\n");
    assert!(text.ends_with(&said), "{text}");

    // The film's title offers the word, and nothing else of the sheet speaks of an extra.
    let film = item(&doc, "t00-00801 title");
    assert_eq!(film.answers, ["feature", "cut", "extra", "not_wanted"]);
    assert_eq!(
        question(film),
        "title t00-00801 is:  f the movie   c a named cut   x an extra   n not wanted     [Enter = f]"
    );
    assert_eq!(letter_word(film, "x"), Some("extra"));

    // An answer for an extra is refused, whatever it says, and approving the sheet as it stands is not.
    for role in [TitleRole::Feature, TitleRole::Ignored, TitleRole::Extra] {
        let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(3, role)]);
        assert_eq!(check(&doc, &given), takes_no_answer(3));
    }
    assert_eq!(check(&doc, &Overrides::default()), Ok(()));
    // Naming the film names the film alone: the plan made again keeps the extras (`plan::made_again`).
    let named = answers_of(&doc, &words(&[("t00-00801 title", "cut Extended Cut")])).unwrap().overrides;
    assert_eq!(named.titles, [entry(SCAN_TITLE, cut("Extended Cut"))]);
    assert_eq!(check(&doc, &naming_every_title(&doc, named)), Ok(()));
    // An extra is no film, so the film as an extra leaves nothing to file.
    let alone = answers_of(&doc, &words(&[("t00-00801 title", "extra")])).unwrap().overrides;
    assert_eq!(alone.titles, [entry(SCAN_TITLE, TitleRole::Extra)]);
    let refused = "the answers leave no title to file: at least one title must be the movie or a named cut";
    assert_eq!(check(&doc, &alone), Err(refused.to_string()));

    // One extra is counted in the singular, and a filed job's sheet counts them too.
    let disc = disc_with(&["0:10:00"]);
    let mut filed = job(&disc);
    filed.state = State::Filed;
    let doc = sheet_with(&filed, &disc, &keeping());
    assert_eq!(counted(&doc), [3]);
    let text = render(&doc);
    assert!(text.contains("\n\n1 extra goes beside the movie. It needs no answer.\nFiles as: "), "{text}");
}

/// An extra that was not copied is not beside the film: it is not counted, and its note says why. A note that starts
/// with a title's key keeps its first letter.
#[test]
fn an_extra_that_was_not_copied_is_not_counted_on_a_film_s_sheet() {
    let disc = disc_with(&["0:10:00", "0:02:30"]);
    let mut held = job(&disc);
    held.titles[2].left_out = Some("it could not be read".to_string());
    let left_out = |detail: &str| Noted { note: Note::ExtraLeftOut, stream: None, detail: detail.to_string() };
    held.notes = vec![left_out("t02-00804: left out: it could not be read")];
    held.plan.as_mut().unwrap().notes = vec![left_out("title 7 is no extra: no sound, or one clip repeated")];
    let doc = sheet_with(&held, &disc, &keeping());
    assert_eq!(counted(&doc), [3]);
    let text = render(&doc);
    let said = "\n\nt02-00804: left out: it could not be read.\n\
                Title 7 is no extra: no sound, or one clip repeated.\n\n\
                1 extra goes beside the movie. It needs no answer.\n";
    assert!(text.contains(said), "{text}");
    let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(4, TitleRole::Feature)]);
    assert_eq!(check(&doc, &given), Err(did_not_rip(4).message));
}

/// PU-1: the sheet of a film that is too short says that another title is long enough to be it. When that title was
/// copied as an extra, it has its line, so that the user can call it the film, and nothing advises to discard the job.
#[test]
fn a_film_that_is_too_short_lists_an_extra_that_is_long_enough_to_be_it() {
    let disc = disc_with(&["3:00:00", "0:10:00"]);
    let mut held = job(&disc);
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 1 };
    let decision = decided(&mut held);
    decision.reviews = vec![ReviewReason::FilmTooShort];
    decision.short = Some(ShortFilm { seconds: 7122, runtime_min: 180 });
    held.plan.as_mut().unwrap().evidence.runtime.feature_seconds = vec![7122, 10800];
    let doc = sheet_with(&held, &disc, &keeping());
    assert_eq!(doc.identity.tmdb, Some(film));
    assert_eq!(counted(&doc), [4]);
    let long = doc.titles.iter().find(|title| title.scan_title == 3).unwrap();
    assert_eq!((long.role.as_str(), long.items[0].stands.as_str(), long.items.len()), ("extra", "extra", 1));
    assert_eq!(doc.not_ripped, 0);
    let text = render(&doc);
    assert!(text.contains("Another title on this disc is long enough to be the movie."), "{text}");
    assert!(!text.contains(review_tv::REMEMBER_THE_FILM), "{text}");
    assert!(text.contains("   title t01-00803   3:00:00   4 chapters   1.0 GB   an extra\n"), "{text}");
    let given = [("t00-00801 title", "not_wanted"), ("t01-00803 title", "feature")];
    let answers = answers_of(&doc, &words(&given)).unwrap().overrides;
    assert_eq!(answers.titles, [entry(SCAN_TITLE, TitleRole::Ignored), entry(3, TitleRole::Feature)]);
    assert_eq!(check(&doc, &answers), Ok(()));

    // One that was not copied has no file to be the film, so it has no line.
    held.titles[1].left_out = Some("there was no room for it".to_string());
    let doc = sheet_with(&held, &disc, &keeping());
    assert_eq!((doc.titles.len(), counted(&doc)), (1, vec![4]));

    // With TMDb's record, as a real job has it, the long title fits and is suggested as the film. Enter on it sends
    // that. The film of now is suggested as a named cut, and Enter on it asks for the cut's name.
    held.titles[1].left_out = None;
    let doc = sheet_beside(&held, &disc, &keeping(), Some(&film_of(180)));
    assert_eq!(counted(&doc), [4]);
    assert_eq!(proposals(&doc), [(Some("cut"), tmdb_diff(-61, 180)), (Some("feature"), tmdb_diff(0, 180))]);
    let text = render(&doc);
    let rows: Vec<&str> = text.lines().filter(|line| line.starts_with("   title t0")).collect();
    let of_the_film = "   title t00-00801   1:58:42   24 chapters   40.0 GB   a named cut?    61 min shorter than \
                       TMDb's 180 min";
    let of_the_extra = "   title t01-00803   3:00:00   4 chapters   1.0 GB   the movie?      the length TMDb gives";
    assert_eq!(rows, [of_the_film, of_the_extra], "{text}");
    let fits = "Title t01-00803 fits it and is suggested as the movie; each other title is suggested as a named cut, \
                and you type its name.";
    assert!(text.replace("\n   ", " ").contains(fits), "{text}");
    let given = words(&[("t00-00801 title", "cut Part One"), ("t01-00803 title", "feature")]);
    let answers = answers_given(&doc, &given, &BTreeSet::from(["t01-00803 title".to_string()])).unwrap().overrides;
    assert_eq!(answers.titles, [entry(SCAN_TITLE, cut("Part One")), entry(3, TitleRole::Feature)]);
    assert_eq!(check(&doc, &answers), Ok(()));
}

/// KP6-E18: a title that the user called an extra themselves keeps its line, at the gate and once the job is filed, so
/// that they can take the word back. The extras that lazymkv found are only counted, and they alone are in the count.
#[test]
fn a_title_the_user_called_an_extra_keeps_its_line_on_a_film_s_sheet() {
    let disc = disc_with(&["1:57:00", "0:10:00"]);
    let mut held = job(&disc);
    held.plan.as_mut().unwrap().titles[1].remembered = true;
    for (state, state_name) in [(held.state.clone(), "held"), (State::Filed, "filed")] {
        held.state = state;
        // Both long titles fit TMDb's running time. The user has said what each is, so nothing is suggested.
        let doc = sheet_beside(&held, &disc, &keeping(), Some(&film_of(118)));
        let shown: Vec<(u32, &str)> =
            doc.titles.iter().map(|title| (title.scan_title, title.items[0].stands.as_str())).collect();
        assert_eq!((shown, counted(&doc)), (vec![(SCAN_TITLE, "feature"), (3, "extra")], vec![4]), "{state_name}");
        assert_eq!(proposals(&doc), [(None, None), (None, None)], "{state_name}");
        assert_eq!(item(&doc, "t01-00803 title").answers, ["feature", "cut", "extra", "not_wanted"]);
        assert!(!item(&doc, "t01-00803 title").in_doubt);
        assert_eq!(doc.reasons, []);
        let text = render(&doc);
        assert!(text.contains("   title t01-00803   1:57:00   4 chapters   1.0 GB   an extra\n"), "{text}");
        assert!(text.contains("\n\n1 more extra goes beside the movie. It needs no answer.\nFiles as: "), "{text}");

        // The film and the extra change places.
        let given = words(&[("t00-00801 title", "extra"), ("t01-00803 title", "feature")]);
        let swapped = answers_of(&doc, &given).unwrap().overrides;
        assert_eq!(swapped.titles, [entry(SCAN_TITLE, TitleRole::Extra), entry(3, TitleRole::Feature)]);
        assert_eq!(check(&doc, &naming_every_title(&doc, swapped)), Ok(()), "{state_name}");
        // The extra alone is not wanted any more.
        let dropped = answers_of(&doc, &words(&[("t01-00803 title", "not_wanted")])).unwrap().overrides;
        assert_eq!(dropped.titles, [entry(SCAN_TITLE, TitleRole::Feature), entry(3, TitleRole::Ignored)]);
        assert_eq!(check(&doc, &dropped), Ok(()), "{state_name}");
        // The one that lazymkv found takes no answer.
        let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(4, TitleRole::Ignored)]);
        assert_eq!(check(&doc, &given), takes_no_answer(4), "{state_name}");
    }

    // One that was not copied has no file to be the film, so it has no line, whoever called it an extra.
    held.titles[1].left_out = Some("there was no room for it".to_string());
    let doc = sheet_with(&held, &disc, &keeping());
    assert_eq!((doc.titles.len(), counted(&doc)), (1, vec![4]));
}

/// `--answer` for an extra that is only counted is refused in the words of the same answer sent as JSON. Any other item
/// that the sheet lacks is refused as before.
#[test]
fn a_word_for_a_counted_extra_is_refused_as_its_role_is() {
    let disc = disc_with(&["0:10:00"]);
    let doc = sheet_with(&job(&disc), &disc, &keeping());
    assert_eq!(counted(&doc), [3]);
    for id in ["t01-00803 title", "t01-00803 episode", "t01-00803 audio 1"] {
        let refused = answers_of(&doc, &words(&[(id, "not_wanted")])).map(|answers| answers.overrides);
        assert_eq!(refused, takes_no_answer(3).map(|()| Overrides::default()), "{id}");
    }
    for id in ["t02-00804 title", "t01-008039 title", "t00-00801 audio 99"] {
        let refused = answers_of(&doc, &words(&[(id, "not_wanted")])).map(|answers| answers.overrides);
        assert_eq!(refused, Err(format!("no item \"{id}\" on this sheet")));
    }
}

/// A film held after its copy: the extras that the copy holds are counted, and no title is asked about but the film's.
/// The answers name only what the user named (KP6-E3): the plan made again settles the others.
#[test]
fn a_film_held_after_its_copy_counts_its_extras() {
    let disc = disc_with(&["0:10:00", "0:02:30"]);
    let mut held = job(&disc);
    held.state = State::NeedsReview { held: Held::AfterCopy };
    held.plan.as_mut().unwrap().mode = Mode::Copy;
    for (at, title) in held.titles.iter_mut().enumerate() {
        (title.rip_index, title.decision) = (None, None);
        title.copy_index = (at != 2).then_some(at as u32);
    }
    let doc = sheet_with(&held, &disc, &keeping());
    assert_eq!((doc.held, counted(&doc)), (HeldAs::AfterCopy, vec![3]));
    assert_eq!(doc.titles.len(), 1);
    assert!(render(&doc).ends_with("\n\n1 extra goes beside the movie. It needs no answer.\n"), "{}", render(&doc));
    let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(3, TitleRole::Ignored)]);
    assert_eq!(check(&doc, &given), takes_no_answer(3));
    let named = roles(vec![entry(SCAN_TITLE, TitleRole::Feature)]);
    assert_eq!(naming_every_title(&doc, named.clone()), named);
    assert_eq!(check(&doc, &named), Ok(()));
}

/// Without `--all` a held sheet may have no row for a title that is an extra by the user's own word. It is counted
/// then, and with its row on the sheet only the others are, so that none is missing and none is there twice.
#[test]
fn the_count_holds_every_extra_that_has_no_row_on_the_sheet() {
    let disc = disc_with(&["0:50:00", "0:10:00", "0:09:00"]);
    let mut held = job(&disc);
    held.plan.as_mut().unwrap().titles[1].remembered = true;
    held.titles[3].left_out = Some("it could not be read".to_string());
    decided(&mut held).reviews = vec![ReviewReason::SubtitleAmbiguous];
    let doc = open_points(&held, &disc, &keeping());
    assert_eq!(counted(&doc), [4]);
    let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
    assert_eq!(kinds, [PointKind::Subtitles]);
    let text = render(&doc);
    assert!(text.contains("\n\n2 extras go beside the movie. They need no answer.\nFiles as: "), "{text}");
    let text = render(&sheet_with(&held, &disc, &keeping()));
    assert!(text.contains("   title t01-00803   0:50:00   4 chapters   1.0 GB   an extra\n"), "{text}");
    assert!(text.contains("\n\n1 more extra goes beside the movie. It needs no answer.\nFiles as: "), "{text}");

    // Two more, and none.
    held.titles[3].left_out = None;
    let text = render(&sheet_with(&held, &disc, &keeping()));
    assert!(text.contains("\n\n2 more extras go beside the movie. They need no answer.\nFiles as: "), "{text}");
    for at in [2, 3] {
        held.plan.as_mut().unwrap().titles[at].remembered = true;
    }
    let text = render(&sheet_with(&held, &disc, &keeping()));
    assert!(!text.contains("beside the movie"), "{text}");
    assert!(render(&open_points(&held, &disc, &keeping())).contains("\n3 extras go beside the movie. "));
}

/// `disc`'s job copied whole and held after its copy, with every title in the copy.
pub(crate) fn held_after_its_copy(disc: &Disc) -> JobRecord {
    let mut held = job(disc);
    held.state = State::NeedsReview { held: Held::AfterCopy };
    held.plan.as_mut().unwrap().mode = Mode::Copy;
    for (at, title) in held.titles.iter_mut().enumerate() {
        (title.rip_index, title.decision, title.copy_index) = (None, None, Some(at as u32));
    }
    held
}

/// While extras are kept a title left open after a copy becomes one, and the sheet that asks says so. Without extras
/// the sheet is as it was.
#[test]
fn a_copy_s_sheet_says_what_becomes_of_a_title_left_open() {
    let disc = disc_with(&["1:57:00"]);
    let mut held = held_after_its_copy(&disc);
    held.plan.as_mut().unwrap().titles[1].role = PlannedRole::Feature { edition: None, theatrical: false };
    let sentence_of = |settings: &Settings| {
        let doc = sheet_with(&held, &disc, settings);
        assert_eq!(doc.titles.len(), 2);
        doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap().sentence.clone()
    };
    let today = "Titles: the disc was copied whole. Say which title is the movie. Nothing is extracted until you do. \
                 Each title names a file of the copy to play.";
    let more = "A title you leave open is kept as an extra, unless it only repeats another title.";
    assert_eq!(sentence_of(&keeping()), format!("{today} {more}"));
    for settings in [library_folders(), answered(KeepOrLeave::LeaveOut)] {
        assert_eq!(sentence_of(&settings), today);
    }
}

/// KP6-E21: after a copy of the whole disc a title that was left open is an extra, also a version of the movie. Each
/// one that is long enough to be a movie has its row on every later sheet, with the word it has now, so that it can be
/// dropped or named a version. Nothing is asked about it and nothing suggested, and the answers need not name it.
#[test]
fn a_long_extra_of_a_copied_disc_can_be_dropped_or_named_a_version() {
    let disc = disc_with(&["1:57:00", "0:45:00", "0:44:59"]);
    let mut held = job(&disc);
    assert_eq!(counted(&sheet_with(&held, &disc, &keeping())), [3, 4, 5]);
    held.plan.as_mut().unwrap().mode = Mode::Copy;
    for (state, state_name) in [(held.state.clone(), "held"), (State::Filed, "filed")] {
        held.state = state;
        let doc = sheet_beside(&held, &disc, &keeping(), Some(&film_of(118)));
        let shown: Vec<(u32, &str)> =
            doc.titles.iter().map(|title| (title.scan_title, title.items[0].stands.as_str())).collect();
        assert_eq!(shown, [(SCAN_TITLE, "feature"), (3, "extra"), (4, "extra")], "{state_name}");
        assert_eq!(counted(&doc), [5], "{state_name}");
        assert_eq!(proposals(&doc), [(None, None), (None, None), (None, None)], "{state_name}");
        assert!(doc.titles[1..].iter().all(|title| !title.items[0].in_doubt));
        let text = render(&doc);
        assert!(text.contains("   title t01-00803   1:57:00   4 chapters   1.0 GB   an extra\n"), "{text}");
        assert!(text.contains("\n1 more extra goes beside the movie. It needs no answer.\n"), "{text}");
        assert_eq!(check(&doc, &Overrides::default()), Ok(()), "{state_name}");

        // It takes each word, and what it stands as is no answer.
        for (word, role) in [("not_wanted", TitleRole::Ignored), ("cut Extended Cut", cut("Extended Cut"))] {
            let given = answers_of(&doc, &words(&[("t01-00803 title", word)])).unwrap().overrides;
            let film = entry(SCAN_TITLE, TitleRole::Feature);
            assert_eq!(given.titles, [film, entry(3, role), entry(4, TitleRole::Extra)], "{state_name}");
            assert_eq!(check(&doc, &given), Ok(()), "{state_name}");
        }
        let stands = answers_of(&doc, &words(&[("t01-00803 title", "extra")])).unwrap().overrides;
        assert_eq!(stands, Overrides::default());
        // Answers that name only the film, or the film and one extra, do not have to name the others.
        for named in [
            vec![entry(SCAN_TITLE, cut("Extended Cut"))],
            vec![entry(SCAN_TITLE, TitleRole::Feature), entry(4, TitleRole::Ignored)],
        ] {
            assert_eq!(check(&doc, &naming_every_title(&doc, roles(named))), Ok(()), "{state_name}");
        }
        let given = roles(vec![entry(3, TitleRole::Feature)]);
        let unsaid = "the answers do not say what title 2 (t00-00801) is: once one title has a role, every title \
                      needs one";
        assert_eq!(check(&doc, &given), Err(unsaid.to_string()));
    }

    // The job's own shortest feature decides, and an extra that was left out has no file to be a version.
    let longer = Settings { feature_min_minutes: 60, ..keeping() };
    assert_eq!(counted(&sheet_with(&held, &disc, &longer)), [4, 5]);
    held.titles[1].left_out = Some("there was no room for it".to_string());
    assert_eq!(counted(&sheet_with(&held, &disc, &longer)), [4, 5]);
    assert_eq!(sheet_with(&held, &disc, &longer).titles.len(), 1);

    // The sheet of the hold itself counts what the plan calls an extra, as before: nothing stands there yet.
    let held = held_after_its_copy(&disc);
    assert_eq!(counted(&sheet_with(&held, &disc, &keeping())), [3, 4, 5]);
}

/// The titles point does not say that no title fits TMDb's running time while an extra does.
#[test]
fn an_extra_that_fits_the_running_time_is_named_when_no_other_title_does() {
    let disc = disc_with(&["1:30:00", "2:10:00", "0:10:00"]);
    let mut held = job(&disc);
    let plan = held.plan.as_mut().unwrap();
    plan.titles[1].role = PlannedRole::Feature { edition: None, theatrical: false };
    plan.titles[2].remembered = true;
    plan.reviews = vec![ReviewReason::TitleAmbiguous];
    let said = |held: &JobRecord| {
        let doc = sheet_beside(held, &disc, &keeping(), Some(&film_of(130)));
        assert_eq!(doc.titles[2].items[0].proposed, None);
        let point = doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap();
        point.sentence.split_once("TMDb gives this movie 130 min. ").unwrap().1.to_string()
    };
    assert_eq!(said(&held), "Title t02-00804 fits it, but you called it an extra.");
    // After a copy lazymkv made it one.
    let plan = held.plan.as_mut().unwrap();
    (plan.mode, plan.titles[2].remembered) = (Mode::Copy, false);
    assert_eq!(said(&held), "Title t02-00804 fits it, but it is kept as an extra.");
}

/// Without extras no document holds a key about them, no title offers the word, and it is refused as any other word.
#[test]
fn without_extras_every_sheet_is_as_before() {
    let disc = disc_with(&["0:10:00"]);
    let mut held = job(&disc);
    held.plan.as_mut().unwrap().titles.truncate(1);
    held.titles.truncate(1);
    for settings in [library_folders(), answered(KeepOrLeave::LeaveOut)] {
        let doc = sheet_with(&held, &disc, &settings);
        assert!(!doc.extras_kept && doc.extras.is_empty());
        let written = serde_json::to_string(&doc).unwrap();
        assert!(!written.contains("extra") && !written.contains("\"left_out\""), "{written}");
        assert_eq!(item(&doc, "t00-00801 title").answers, ["feature", "cut", "not_wanted"]);
        let refused = "\"extra\" is not an answer for t00-00801 title (feature, cut, not_wanted)";
        assert_eq!(answers_of(&doc, &words(&[("t00-00801 title", "extra")])), Err(refused.to_string()));
        assert!(!render(&doc).contains("extra"));
    }
    // Two titles: the role is refused as the word is.
    let disc = rival_disc();
    let doc = rival_sheet(&disc);
    let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(SECOND, TitleRole::Extra)]);
    let refused = "\"extra\" is not an answer for t01-00805 title (feature, cut, not_wanted)";
    assert_eq!(check(&doc, &given), Err(refused.to_string()));
}
