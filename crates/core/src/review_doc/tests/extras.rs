//! Tests of the film's sheet of a job that keeps its extras (the what-to-keep design, part 9.5; plan 6, Task 7).

use super::*;
use crate::keep::{todays_answers, Keep, KeepOrLeave};
use crate::plan::guards::ShortFilm;

/// The settings of a job whose answers are today's rules, but for this one about extras.
fn answered(extras: KeepOrLeave) -> Settings {
    Settings { keep: Some(Keep { extras: Some(extras), ..todays_answers() }), ..library_folders() }
}

fn keeping() -> Settings {
    answered(KeepOrLeave::Keep)
}

/// The key of the scan title `number` of `disc_with`: 3 is t01-00803.
fn key_of(number: u32) -> String {
    format!("t{:02}-{:05}", number - SCAN_TITLE, 800 + number)
}

/// `film_disc`'s film, title 2, and after it one title for each of `lengths`, from title 3 on.
fn disc_with(lengths: &[&str]) -> Disc {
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
fn job(disc: &Disc) -> JobRecord {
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
fn sheet_with(record: &JobRecord, disc: &Disc, settings: &Settings) -> ReviewDoc {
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
        all: true,
        rip: RipCheck::Kept,
        search: None,
        with: ReviewWith::default(),
        tmdb: None,
        tmdb_missing: None,
        folder: None,
        sessions: &[],
        session_order: &[],
        settings,
    })
    .unwrap()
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
    assert_eq!(doc.extras, [3, 4, 5]);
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
        "title t00-00801 is:  f the film   c a named cut   x an extra   n not wanted     [Enter = f]"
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
    let refused = "the answers leave no title to file: at least one title must be the film or a named cut";
    assert_eq!(check(&doc, &alone), Err(refused.to_string()));

    // One extra is counted in the singular, and a filed job's sheet counts them too.
    let disc = disc_with(&["0:10:00"]);
    let mut filed = job(&disc);
    filed.state = State::Filed;
    let doc = sheet_with(&filed, &disc, &keeping());
    assert_eq!(doc.extras, [3]);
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
    assert_eq!(doc.extras, [3]);
    let text = render(&doc);
    let said = "\n\nt02-00804: left out: it could not be read.\n\
                Title 7 is no extra: no sound, or one clip repeated.\n\n\
                1 extra goes beside the movie. It needs no answer.\n";
    assert!(text.contains(said), "{text}");
    let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(4, TitleRole::Feature)]);
    assert_eq!(check(&doc, &given), Err(did_not_rip(4)));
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
    assert_eq!(doc.extras, [4]);
    let long = doc.titles.iter().find(|title| title.scan_title == 3).unwrap();
    assert_eq!((long.role.as_str(), long.items[0].stands.as_str(), long.items.len()), ("extra", "extra", 1));
    assert_eq!(doc.not_ripped, 0);
    let text = render(&doc);
    assert!(text.contains("Another title on this disc is long enough to be the film."), "{text}");
    assert!(!text.contains(review_tv::REMEMBER_THE_FILM), "{text}");
    assert!(text.contains("   title t01-00803   3:00:00   4 chapters   1.0 GB   an extra\n"), "{text}");
    let given = [("t00-00801 title", "not_wanted"), ("t01-00803 title", "feature")];
    let answers = answers_of(&doc, &words(&given)).unwrap().overrides;
    assert_eq!(answers.titles, [entry(SCAN_TITLE, TitleRole::Ignored), entry(3, TitleRole::Feature)]);
    assert_eq!(check(&doc, &answers), Ok(()));

    // One that was not copied has no file to be the film, so it has no line.
    held.titles[1].left_out = Some("there was no room for it".to_string());
    let doc = sheet_with(&held, &disc, &keeping());
    assert_eq!((doc.titles.len(), doc.extras.as_slice()), (1, &[4][..]));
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
    assert_eq!((doc.held, doc.extras.as_slice()), (HeldAs::AfterCopy, &[3][..]));
    assert_eq!(doc.titles.len(), 1);
    assert!(render(&doc).ends_with("\n\n1 extra goes beside the movie. It needs no answer.\n"), "{}", render(&doc));
    let given = roles(vec![entry(SCAN_TITLE, TitleRole::Feature), entry(3, TitleRole::Ignored)]);
    assert_eq!(check(&doc, &given), takes_no_answer(3));
    let named = roles(vec![entry(SCAN_TITLE, TitleRole::Feature)]);
    assert_eq!(naming_every_title(&doc, named.clone()), named);
    assert_eq!(check(&doc, &named), Ok(()));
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
        assert!(!written.contains("extra") && !written.contains("left_out"), "{written}");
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
