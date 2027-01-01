//! Tests of the question which folder of the library the film goes in (the library folders plan, Task 4: LF-R6, LF-R8
//! and LF-R14).

use std::sync::LazyLock;

use super::*;
use crate::folders::{FolderAnswer, FolderHow, FoundFolder, WorkFolder, WORK_FOLDER_FORMAT};
use crate::lookup::tmdb::Work;
use crate::naming::{movie_path_in, tv_path_in};
use crate::settings::EditionStyle;

/// The film's folder as a person makes it, and the namer's own.
pub(crate) const BY_HAND: &str = "Synthetic Movie (2001)";
const NAMERS: &str = "Synthetic Movie (2001) {tmdb-900001}";
/// A second folder that looks like the film.
pub(crate) const A_YEAR_OFF: &str = "Synthetic Movie (2002)";
/// Sentence 1 for one folder and for two.
const ONE: &str = "Your library already has a folder that looks like this one.";
const TWO: &str = "Your library already has 2 folders that look like this one.";
/// What it says after a folder that is gone.
const BACK: &str =
    "If it has its name back by now, approve the job without answering this: lazymkv looks for it again.";

pub(crate) fn film(id: i64) -> TmdbIdentity {
    TmdbIdentity { kind: TmdbKind::Movie, id }
}

/// The fixture's job as Synthetic Movie, held for the folder alone.
pub(crate) fn held_for_the_folder(disc: &Disc) -> JobRecord {
    let mut held = record(disc);
    let identity = &mut held.plan.as_mut().unwrap().identity;
    identity.tmdb = Some(film(900001));
    (identity.title, identity.year) = (Some("Synthetic Movie".to_string()), Some(2001));
    decided(&mut held).reviews = vec![ReviewReason::FolderFound];
    held
}

/// The same job held for a subtitle track, with its folder settled.
fn held_for_a_track(disc: &Disc) -> JobRecord {
    let mut held = held_for_the_folder(disc);
    decided(&mut held).reviews = vec![ReviewReason::SubtitleAmbiguous];
    held
}

/// The same job once it is filed.
fn filed_job(disc: &Disc) -> JobRecord {
    let mut filed = held_for_the_folder(disc);
    (filed.state, filed.filed_unix) = (State::Filed, Some(1_800_001_000));
    decided(&mut filed).reviews = vec![];
    filed
}

/// A job's folder.json with its question open, and these folders in its list.
pub(crate) fn asked_with(found: &[&str]) -> WorkFolder {
    WorkFolder {
        format: WORK_FOLDER_FORMAT.to_string(),
        identity: film(900001),
        using: None,
        how: None,
        found: found.iter().map(|name| FoundFolder { name: name.to_string(), used_for: None }).collect(),
        gone: None,
        open: true,
        seasons: BTreeMap::new(),
    }
}

/// The same once it is answered: with the folder `using`, or with `new`.
pub(crate) fn answered(using: Option<&str>, found: &[&str]) -> WorkFolder {
    let how = using.map(|_| FolderHow::Answer);
    WorkFolder { using: using.map(str::to_string), how, open: false, ..asked_with(found) }
}

/// One that was picked and is gone, with its question open.
pub(crate) fn gone(name: &str, found: &[&str]) -> WorkFolder {
    WorkFolder { gone: Some(name.to_string()), ..asked_with(found) }
}

/// The film's final path in the library folder `folder`, or in the namer's own.
fn path_in(folder: Option<&str>) -> NamedPath {
    path_of(folder, None, &Settings::default())
}

/// `path_in` for the cut `edition`.
fn path_of(folder: Option<&str>, edition: Option<&str>, settings: &Settings) -> NamedPath {
    let (kind, title) = (TmdbKind::Movie, "Synthetic Movie".to_string());
    let work = Work { kind, tmdb_id: 900001, title, year: Some(2001), imdb_id: None, tvdb_id: None };
    movie_path_in(folder, "M:/Movies", &work, "2160p", edition, None, settings).0
}

/// What a sheet of `record` is built from, with nothing read and no folder.
pub(crate) fn inputs_of<'a>(record: &'a JobRecord, disc: &'a Disc) -> DocInputs<'a> {
    static NO_FILES: BTreeMap<String, String> = BTreeMap::new();
    static NO_LINES: BTreeMap<(String, u32), Vec<String>> = BTreeMap::new();
    static NONE_UNREAD: BTreeMap<(String, u32), String> = BTreeMap::new();
    static NO_PATHS: BTreeSet<String> = BTreeSet::new();
    static SETTINGS: LazyLock<Settings> = LazyLock::new(library_folders);
    DocInputs {
        record,
        disc,
        staged: &NO_FILES,
        lines: &NO_LINES,
        unread: &NONE_UNREAD,
        collisions: &NO_FILES,
        nothing_at: &NO_PATHS,
        all: false,
        rip: RipCheck::Kept,
        search: None,
        with: ReviewWith::default(),
        tmdb: None,
        tmdb_missing: None,
        folder: None,
        sessions: &[],
        session_order: &[],
        settings: &SETTINGS,
    }
}

/// The document of `record` with `folder`, built for `with`, with `--all` or without it.
fn built_with(
    record: &JobRecord,
    disc: &Disc,
    folder: Option<&WorkFolder>,
    with: ReviewWith,
    all: bool,
) -> Result<ReviewDoc, Refusal> {
    build(&DocInputs { folder, with, all, ..inputs_of(record, disc) })
}

/// The document of `job` for `with`'s film, with `film_of`'s record of it and `folder`, the look for it.
pub(crate) fn sheet_for_another(job: &JobRecord, disc: &Disc, folder: &WorkFolder, with: ReviewWith) -> ReviewDoc {
    let record_of_it = film_of(119);
    build(&DocInputs { with, tmdb: Some(&record_of_it), folder: Some(folder), ..inputs_of(job, disc) }).unwrap()
}

/// The document of `record` for its own film.
fn doc_of(record: &JobRecord, disc: &Disc, folder: Option<&WorkFolder>) -> ReviewDoc {
    built_with(record, disc, folder, ReviewWith::default(), false).unwrap()
}

/// The document of the job held for the folder.
pub(crate) fn held_doc(folder: &WorkFolder) -> ReviewDoc {
    let disc = film_disc();
    doc_of(&held_for_the_folder(&disc), &disc, Some(folder))
}

/// The document of the filed job.
pub(crate) fn filed_doc(folder: &WorkFolder) -> ReviewDoc {
    let disc = film_disc();
    doc_of(&filed_job(&disc), &disc, Some(folder))
}

fn folder_point(doc: &ReviewDoc) -> Option<&Point> {
    doc.points.iter().find(|point| point.kind == PointKind::Folder)
}

/// What the answer `word` for the folder gives on `doc`.
fn answer(doc: &ReviewDoc, word: &str) -> Result<Option<FolderAnswer>, String> {
    answers_of(doc, &words(&[(FOLDER_ID, word)])).map(|answers| answers.overrides.folder)
}

fn using(name: &str) -> Result<Option<FolderAnswer>, String> {
    Ok(Some(FolderAnswer::Use(name.to_string())))
}

/// The last words of the question's line.
fn enter(doc: &ReviewDoc) -> String {
    folder_question(doc).rsplit_once("     ").unwrap().1.to_string()
}

#[test]
fn a_job_held_for_the_folder_asks_which_one() {
    let doc = held_doc(&asked_with(&[BY_HAND]));
    let point = folder_point(&doc).unwrap();
    assert_eq!((point.title_key.as_deref(), point.answerable), (None, true));
    assert_eq!(point.reasons, [ReviewReason::FolderFound]);
    assert_eq!(point.items, [FOLDER_ID]);
    let text = render(&doc);
    let expected = "\
Held since 15 Jan. Identified by TMDb (0.90). One point needs your answer.

1. Folder: your library already has a folder that looks like this one.

   1  Synthetic Movie (2001)
   new  a new folder, Synthetic Movie (2001) {tmdb-900001}

   As it stands: not answered.

Files as: M:/Movies/F (2000)/F (2000) - 2160p.mkv
";
    assert_eq!(text, expected, "\n{text}");
}

#[test]
fn two_folders_are_counted_and_one_of_another_film_is_marked() {
    let mut two = asked_with(&[BY_HAND, A_YEAR_OFF]);
    two.found[1].used_for = Some("Another Synthetic Movie".to_string());
    let doc = held_doc(&two);
    assert_eq!(folder_point(&doc).unwrap().sentence, format!("Folder: {}", lower_first(TWO)));
    let rows = "
   1  Synthetic Movie (2001)
   2  Synthetic Movie (2002)  (used for Another Synthetic Movie)
   new  a new folder, Synthetic Movie (2001) {tmdb-900001}
";
    let text = render(&doc);
    assert!(text.contains(rows), "{text}");
}

/// The point stands between the film's and the titles', once for the job whatever its titles.
#[test]
fn the_folder_is_one_point_between_the_film_and_its_titles() {
    let disc = rival_disc();
    let mut two = rivals(&disc);
    let plan = two.plan.as_mut().unwrap();
    plan.identity.tmdb = Some(film(900001));
    plan.reviews = vec![ReviewReason::IdentityAmbiguous, ReviewReason::TitleAmbiguous];
    for title in &mut two.titles {
        title.decision.as_mut().unwrap().reviews = vec![ReviewReason::FolderFound, ReviewReason::SubtitleAmbiguous];
    }
    let doc = doc_of(&two, &disc, Some(&asked_with(&[BY_HAND])));
    let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
    assert_eq!(kinds[..3], [PointKind::Identity, PointKind::Folder, PointKind::Titles], "{kinds:?}");
    assert_eq!(kinds.iter().filter(|kind| **kind == PointKind::Folder).count(), 1);
}

#[test]
fn a_number_picks_a_folder_and_new_the_namers_own() {
    let doc = held_doc(&asked_with(&[BY_HAND, A_YEAR_OFF]));
    assert_eq!(answer(&doc, "1"), using(BY_HAND));
    assert_eq!(answer(&doc, "2"), using(A_YEAR_OFF));
    assert_eq!(answer(&doc, "new"), Ok(Some(FolderAnswer::New)));
    let not_there = |number: &str| {
        Err(format!("there is no folder {number} on this sheet: answer with a number from 1 to 2, or new"))
    };
    for number in ["4", "0", "99999999999999999999999"] {
        assert_eq!(answer(&doc, number), not_there(number));
    }
    for word in ["yes", "-1", "+1", "", "New folder"] {
        let refused = format!("\"{word}\" is not an answer for folder (a number from the list, or new)");
        assert_eq!(answer(&doc, word), Err(refused));
    }
    let given = answers_of(&doc, &words(&[(FOLDER_ID, "1"), (FOLDER_ID, "2")])).unwrap();
    assert_eq!(given.overrides, Overrides { folder: using(A_YEAR_OFF).unwrap(), ..Overrides::default() });
    assert_eq!(given.named, BTreeMap::from([(FOLDER_ID.to_string(), "2".to_string())]));
    // With one folder there is no range to name.
    let one = held_doc(&asked_with(&[BY_HAND]));
    assert_eq!(answer(&one, "2"), Err("there is no folder 2 on this sheet: answer with 1 or new".to_string()));
}

#[test]
fn a_filed_job_shows_its_list_closed_and_takes_an_answer() {
    let doc = filed_doc(&answered(Some(BY_HAND), &[BY_HAND, A_YEAR_OFF]));
    let point = folder_point(&doc).unwrap();
    assert!(point.answerable && point.reasons.is_empty(), "{point:?}");
    let text = render(&doc);
    assert!(text.starts_with("Filed on 15 Jan. Identified by TMDb (0.90). Nothing is open.\n"), "{text}");
    let block = "
2. Folder: nothing is open here, and the folder can still be changed.

   1  Synthetic Movie (2001)
   2  Synthetic Movie (2002)
   new  a new folder, Synthetic Movie (2001) {tmdb-900001}

   As it stands: the folder Synthetic Movie (2001).
";
    assert!(text.contains(block), "{text}");
    assert_eq!(answer(&doc, "2"), using(A_YEAR_OFF));
    let in_its_own = filed_doc(&answered(None, &[BY_HAND]));
    let text = render(&in_its_own);
    assert!(text.contains(&format!("\n   As it stands: the folder {NAMERS}.\n")), "it was made: {text}");
    // On a held job the answer `new` waits to be filed.
    let disc = film_disc();
    let settled = answered(None, &[BY_HAND]);
    let held = built_with(&held_for_a_track(&disc), &disc, Some(&settled), ReviewWith::default(), true).unwrap();
    let text = render(&held);
    assert!(text.contains(&format!("\n   As it stands: a new folder, {NAMERS}.\n")), "{text}");
}

#[test]
fn the_answer_that_stands_changes_nothing() {
    let doc = filed_doc(&answered(Some(BY_HAND), &[BY_HAND, A_YEAR_OFF]));
    assert_eq!(answer(&doc, "1"), Ok(None));
    assert_eq!(answer(&doc, "new"), Ok(Some(FolderAnswer::New)));
    let in_its_own = filed_doc(&answered(None, &[BY_HAND]));
    assert_eq!(answer(&in_its_own, "new"), Ok(None));
    assert_eq!(answer(&in_its_own, "1"), using(BY_HAND));
    // Nothing stands while the question is open, so `new` is an answer.
    assert_eq!(answer(&held_doc(&asked_with(&[BY_HAND])), "new"), Ok(Some(FolderAnswer::New)));
}

/// A held job may be approved with folder 2 and still wait to be filed: naming folder 1, the one its sheet shows as it
/// stands, is then what sets the earlier answer aside.
#[test]
fn a_held_job_can_be_given_the_folder_that_stands() {
    let disc = film_disc();
    let held = held_for_a_track(&disc);
    let doc = doc_of(&held, &disc, Some(&answered(Some(BY_HAND), &[BY_HAND, A_YEAR_OFF])));
    assert_eq!(answer(&doc, "1"), using(BY_HAND));
    let in_its_own = doc_of(&held, &disc, Some(&answered(None, &[BY_HAND])));
    assert_eq!(answer(&in_its_own, "new"), Ok(Some(FolderAnswer::New)));
}

/// LF-R14: the engine lists the folder that a job was filed in without a question.
#[test]
fn a_folder_used_without_a_question_can_be_left_for_a_new_one() {
    let doc = filed_doc(&answered(Some(BY_HAND), &[BY_HAND]));
    assert_eq!(folder_point(&doc).map(|point| point.answerable), Some(true));
    assert_eq!(answer(&doc, "new"), Ok(Some(FolderAnswer::New)));
}

/// A folder.json with no folder in it, the answer `new` of another disc, leaves nothing to choose on a filed job.
#[test]
fn a_filed_job_with_no_folder_to_choose_has_no_point() {
    let disc = film_disc();
    let docs = [doc_of(&filed_job(&disc), &disc, None), filed_doc(&answered(None, &[]))];
    for doc in docs {
        assert_eq!((folder_point(&doc), &doc.folder), (None, &None));
        assert_eq!(answer(&doc, "new"), Err("no item \"folder\" on this sheet".to_string()));
    }
}

/// A held job whose folder is settled shows it with `--all` only, and its list takes an answer all the same.
#[test]
fn a_settled_folder_of_a_held_job_is_shown_with_all() {
    let disc = film_disc();
    let settled = answered(Some(BY_HAND), &[BY_HAND, A_YEAR_OFF]);
    let held = held_for_a_track(&disc);
    let doc = doc_of(&held, &disc, Some(&settled));
    assert_eq!(folder_point(&doc), None);
    assert_eq!(answer(&doc, "2"), using(A_YEAR_OFF));
    let all = built_with(&held, &disc, Some(&settled), ReviewWith::default(), true).unwrap();
    assert!(folder_point(&all).unwrap().reasons.is_empty());
    assert_eq!(enter(&all), "[Enter = leave it as it is]");
}

/// A held job with no final path yet has no reason for the folder (LF-R6), and its folder.json is open all the same:
/// the Decide after the answers would hold it again, so its sheet asks at once.
#[test]
fn a_job_without_a_path_yet_is_asked_for_the_folder_too() {
    let disc = film_disc();
    let mut held = held_for_the_folder(&disc);
    let decision = decided(&mut held);
    (decision.reviews, decision.path) = (vec![ReviewReason::UnnamedCut], None);
    let doc = doc_of(&held, &disc, Some(&asked_with(&[BY_HAND])));
    assert_eq!(folder_point(&doc).unwrap().reasons, [ReviewReason::FolderFound]);
    assert_eq!(doc.reasons, [ReviewReason::UnnamedCut], "the job's own reasons are as they were");
    assert!(render(&doc).contains(" 2 points need your answer.\n"), "{}", render(&doc));
}

#[test]
fn a_picked_folder_that_is_gone_is_said_first() {
    let doc = held_doc(&gone(BY_HAND, &[]));
    let said = format!("Folder: the folder Synthetic Movie (2001) is not in your library any more. {BACK}");
    assert_eq!(folder_point(&doc).unwrap().sentence, said);
    let text = render(&doc);
    let block = "
1. Folder: the folder Synthetic Movie (2001) is not in your library any more.
   If it has its name back by now, approve the job without answering this: lazymkv looks for it again.

   new  a new folder, Synthetic Movie (2001) {tmdb-900001}

   As it stands: not answered.
";
    assert!(text.contains(block), "{text}");
    assert_eq!(answer(&doc, "new"), Ok(Some(FolderAnswer::New)));
    assert_eq!(answer(&doc, "1"), Err("there is no folder 1 on this sheet: answer with new".to_string()));
    let with_two = held_doc(&gone(BY_HAND, &["Synthetic Movie", A_YEAR_OFF]));
    assert_eq!(folder_point(&with_two).unwrap().sentence, format!("{said} {TWO}"));
    let with_one = held_doc(&gone(BY_HAND, &[A_YEAR_OFF]));
    assert_eq!(folder_point(&with_one).unwrap().sentence, format!("{said} {ONE}"));
}

/// The document names the folder that is gone while its question is open, so that what an approval does can be said.
#[test]
fn the_document_names_a_folder_that_is_gone() {
    let named = |doc: &ReviewDoc| doc.folder.as_ref().unwrap().gone.clone();
    for found in [vec![], vec![A_YEAR_OFF]] {
        let doc = held_doc(&gone(BY_HAND, &found));
        assert_eq!(named(&doc).as_deref(), Some(BY_HAND));
        let saved = serde_json::to_value(&doc).unwrap();
        assert_eq!(saved["folder"]["gone"], BY_HAND);
        assert_eq!(serde_json::from_value::<ReviewDoc>(saved).unwrap(), doc);
    }
    assert_eq!(named(&held_doc(&asked_with(&[BY_HAND]))), None);
    // Once the question is closed no folder is looked for again.
    let closed = WorkFolder { gone: Some(A_YEAR_OFF.to_string()), ..answered(Some(BY_HAND), &[BY_HAND]) };
    assert_eq!(named(&filed_doc(&closed)), None);
}

#[test]
fn a_folder_that_is_gone_is_never_offered() {
    let doc = held_doc(&gone(BY_HAND, &[BY_HAND, A_YEAR_OFF]));
    let listed: Vec<&str> = doc.folder.as_ref().unwrap().found.iter().map(|found| found.name.as_str()).collect();
    assert_eq!(listed, [A_YEAR_OFF]);
    assert_eq!(answer(&doc, "1"), using(A_YEAR_OFF));
    assert!(render(&doc).contains("\n   1  Synthetic Movie (2002)\n"));
}

/// A name with a full stop and a space in it, or with the sentence's own end, stays in one line.
#[test]
fn the_sheet_keeps_the_name_of_a_folder_that_is_gone_in_one_piece() {
    for name in ["Dr. Synthetic (2001)", "It is not in your library any more. Again"] {
        let text = render(&held_doc(&gone(name, &[A_YEAR_OFF])));
        let lines =
            format!("\n1. Folder: the folder {name} is not in your library any more.\n   {BACK}\n   {ONE}\n");
        assert!(text.contains(&lines), "{text}");
    }
}

/// Whether a terminal shows `text` as it is: no character of it moves the cursor or hides others.
fn is_plain(text: &str) -> bool {
    text.chars().all(|c| c == '\n' || !(c.is_control() || is_hiding_mark(c)))
}

/// A folder's name comes from a share, and a title from TMDb: neither moves the cursor nor hides text on the sheet.
/// The answer still names the folder as it is.
#[test]
fn control_and_hiding_characters_of_a_name_are_not_printed() {
    let disc = film_disc();
    let hiding = "Synthetic\u{202e} Movie (2001)";
    let mut asked = gone("Old\u{1b}[2J Name\u{200b}", &[hiding]);
    asked.found[0].used_for = Some("Another\u{7}\u{202e} Film".to_string());
    let doc = doc_of(&held_for_the_folder(&disc), &disc, Some(&asked));
    let text = render(&doc);
    assert!(is_plain(&text), "{text:?}");
    assert!(text.contains("the folder Old[2J Name is not in your library"), "{text}");
    assert!(text.contains("   1  Synthetic Movie (2001)  (used for Another Film)\n"), "{text}");
    assert_eq!(answer(&doc, "1"), using(hiding));

    // A folder that is used is in the final path too, with a file there or with nothing there any more. The document
    // and the answer keep the path as it is.
    let mut held = held_for_the_folder(&disc);
    let path = path_in(Some(hiding));
    let decision = decided(&mut held);
    (decision.reviews, decision.path) = (vec![ReviewReason::PathCollision], Some(path.clone()));
    let used = answered(Some(hiding), &[hiding]);
    let doc = built_with(&held, &disc, Some(&used), ReviewWith::default(), true).unwrap();
    let text = render(&doc);
    assert!(is_plain(&text), "{text:?}");
    let shown = shown_text(&path.path);
    for line in [
        format!("   the file at {shown}\n"),
        format!("   As it stands: {shown}: not answered.\n"),
        "   As it stands: the folder Synthetic Movie (2001).\n".to_string(),
        format!("\nFiles as: {shown}\n"),
    ] {
        assert!(text.contains(&line), "{line}{text}");
    }
    let item = items_of(&doc).find(|item| item.kind == ItemKind::Collision).unwrap();
    for line in [question(item), answer_line(item, "replace")] {
        assert!(line.starts_with(&format!("the file at {shown}:")), "{line:?}");
    }
    let given = answers_of(&doc, &words(&[(&item.id, "replace")])).unwrap().overrides;
    let exact = CollisionAnswer { path: path.path.clone(), action: Collision::Replace, file: None };
    assert_eq!((given.collision.as_slice(), doc.titles[0].final_path.as_ref()), (&[exact][..], Some(&path.path)));
    // The refusal of an answer for it too.
    let elsewhere = doc_of(&filed_job(&disc), &disc, None);
    assert!(is_plain(&check(&elsewhere, &given).unwrap_err()));
    let text = render(&nothing_at_the_path_of(&held, &disc));
    assert!(is_plain(&text) && text.contains(&format!("Nothing is at {shown} now.\n")), "{text:?}");
}

/// The same for a show, whose season folder's name comes from the share as well.
#[test]
fn hiding_characters_of_a_shows_folders_are_not_printed() {
    let disc = film_disc();
    let mut held = unlisted_tv(&disc, UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) });
    let identity = TmdbIdentity { kind: TmdbKind::Tv, id: 900201 };
    let plan = held.plan.as_mut().unwrap();
    (plan.identity.tmdb, plan.identity.title) = (Some(identity), Some("Show".to_string()));
    let (shows, first) = ("Made\u{202e} Up", "Season\u{200b} 1".to_string());
    let used = WorkFolder {
        identity,
        seasons: BTreeMap::from([(1, first.clone())]),
        ..answered(Some(shows), &[shows])
    };
    let work = review_tv::work_of(&inputs_of(&held, &disc), held.plan.as_ref().unwrap(), identity).unwrap();
    let place = Some((shows, Some(first.as_str())));
    let decisions = tv_path_in(place, "T:/Shows", &work, 1, &[4], None, None, &Settings::default()).0;
    // The file of a decision, and the one that the sheet names itself.
    for path in [Some(decisions), None] {
        decided(&mut held).path = path;
        let doc = doc_of(&held, &disc, Some(&used));
        let file = doc.titles[0].episode.as_ref().unwrap().file.clone().unwrap();
        assert!(file.starts_with(&format!("T:/Shows/{shows}/{first}/")), "{file:?}");
        let text = render(&doc);
        assert!(is_plain(&text) && text.contains("\nFiles as: T:/Shows/Made Up/Season 1/"), "{text:?}");
    }
}

/// LF-R6, LF-R11: a job held at filing keeps the path it had in the folder that is gone. The sheet does not say that
/// the file goes there, nor ask about a file there; Decide names the path once the folder is answered.
#[test]
fn a_path_in_the_folder_that_is_gone_is_not_shown() {
    let disc = film_disc();
    let mut held = held_for_the_folder(&disc);
    let plex = Settings { edition_style: EditionStyle::Plex, ..Settings::default() };
    let own = path_in(None);
    let sheet_of = |held: &mut JobRecord, path: &NamedPath, folder: &WorkFolder| {
        let decision = decided(held);
        decision.reviews = vec![ReviewReason::FolderFound, ReviewReason::PathCollision];
        decision.path = Some(path.clone());
        doc_of(held, &disc, Some(folder))
    };
    for path in [path_in(Some(BY_HAND)), path_of(Some(BY_HAND), Some("Longer"), &plex)] {
        let doc = sheet_of(&mut held, &path, &gone(BY_HAND, &[A_YEAR_OFF]));
        assert_eq!(doc.titles[0].final_path, None);
        assert!(items_of(&doc).all(|item| item.kind != ItemKind::Collision));
        let kinds: Vec<PointKind> = doc.points.iter().map(|point| point.kind).collect();
        assert_eq!(kinds, [PointKind::Folder]);
        let text = render(&doc);
        assert!(!text.contains("Files as:") && !text.contains(&path.path), "{text}");
        // Once the folder is answered, the path is the decision's again.
        let doc = sheet_of(&mut held, &path, &answered(Some(BY_HAND), &[BY_HAND]));
        assert_eq!(doc.titles[0].final_path.as_ref(), Some(&path.path));
    }
    // Decide's own path is in the namer's folder, also when that is the one that is gone, and so is right already.
    for folder in [gone(BY_HAND, &[A_YEAR_OFF]), gone(NAMERS, &[])] {
        let doc = sheet_of(&mut held, &own, &folder);
        assert_eq!(doc.titles[0].final_path.as_ref(), Some(&own.path));
        assert!(items_of(&doc).any(|item| item.kind == ItemKind::Collision));
        assert!(render(&doc).contains(&format!("\nFiles as: {}\n", own.path)));
    }
}

/// A document of a job without a folder has no such key, and reads and prints as before.
#[test]
fn a_document_without_the_folder_is_as_before() {
    let disc = film_disc();
    for record in [record(&disc), filed_record(&disc)] {
        let doc = sheet(&record, &disc, true);
        let saved = serde_json::to_value(&doc).unwrap();
        assert_eq!(saved.get("folder"), None);
        assert!(folder_point(&doc).is_none());
        let read: ReviewDoc = serde_json::from_value(saved).unwrap();
        assert_eq!((render(&read), &read), (render(&doc), &doc));
    }
    let doc = held_doc(&asked_with(&[BY_HAND]));
    let saved = serde_json::to_value(&doc).unwrap();
    assert_eq!(saved["folder"], serde_json::json!({"found": [{"name": BY_HAND}], "new": NAMERS}));
    assert_eq!(serde_json::from_value::<ReviewDoc>(saved).unwrap(), doc);
}

/// Decide looks whether the folder is there; the check reads no share and takes any name, with the list or without it.
#[test]
fn check_takes_a_folder_without_a_list() {
    let disc = film_disc();
    let held = held_for_the_folder(&disc);
    for folder in [None, Some(&asked_with(&[BY_HAND]))] {
        let doc = doc_of(&held, &disc, folder);
        for given in [FolderAnswer::New, FolderAnswer::Use("Another Name (2001)".to_string())] {
            assert_eq!(check(&doc, &Overrides { folder: Some(given), ..Overrides::default() }), Ok(()));
        }
    }
}

/// The word that a request names on a sheet built for another film, whose list the engine does not have.
#[test]
fn a_word_for_a_list_that_is_not_in_hand_is_checked_for_its_shape() {
    for word in ["1", "12", "new"] {
        assert_eq!(check_folder_word(word), Ok(()));
    }
    for word in ["0", "00", "yes", "", "-1", "1 2", "NEW"] {
        let refused = format!("\"{word}\" is not an answer for folder (a number from the list, or new)");
        assert_eq!(check_folder_word(word), Err(refused));
    }
}

/// The reason without a folder.json that says why: the point is open and has nothing to pick, and Decide asks again.
#[test]
fn a_reason_without_its_list_is_a_point_without_an_answer() {
    let disc = film_disc();
    let doc = doc_of(&held_for_the_folder(&disc), &disc, None);
    let point = folder_point(&doc).unwrap();
    assert!(!point.answerable && point.items.is_empty(), "{point:?}");
    let said = "Folder: lazymkv asked which folder of your library to use, but the list cannot be shown. Approve the \
                job, and it looks again.";
    assert_eq!(point.sentence, said);
    let text = render(&doc);
    assert!(text.contains("One point needs your answer.\n") && !text.contains("As it stands"), "{text}");
}

/// LF-R8: the sheet built for another film has that film's folders, or nothing about any folder. The question about the
/// job's own film is not said there.
#[test]
fn a_sheet_for_another_film_has_that_films_folders() {
    let disc = film_disc();
    let own = asked_with(&[BY_HAND]);
    let others = WorkFolder { identity: film(1), ..asked_with(&["F (2000)"]) };
    let with = || ReviewWith { identity: Some(film(1)), ..ReviewWith::default() };
    for job in [held_for_the_folder(&disc), filed_job(&disc)] {
        for folder in [None, Some(&own)] {
            let doc = built_with(&job, &disc, folder, with(), false).unwrap();
            assert_eq!((folder_point(&doc), &doc.folder), (None, &None), "{folder:?}");
        }
        let doc = sheet_for_another(&job, &disc, &others, with());
        // The question is open for that film, also on a job that is filed as its own.
        assert_eq!(folder_point(&doc).unwrap().reasons, [ReviewReason::FolderFound]);
        assert_eq!(doc.folder.as_ref().unwrap().new, "F (2000) {tmdb-1}");
        assert_eq!(answer(&doc, "1"), using("F (2000)"));
        assert_eq!(answer(&doc, "new"), Ok(Some(FolderAnswer::New)));
        assert_eq!(enter(&doc), "[Enter = 1]");
        assert!(render(&doc).contains("One point needs your answer.\n"), "{}", render(&doc));
    }
}

/// The final paths of a job are those of its own film, so a sheet for another film holds and prints none, also one that
/// says that the job cannot be filed again (the review page's answers, task 3).
#[test]
fn a_sheet_for_another_film_names_no_file_of_the_jobs_own() {
    let disc = film_disc();
    let with = || ReviewWith { identity: Some(film(1)), ..ReviewWith::default() };
    let settled = WorkFolder { identity: film(1), ..answered(Some("F (2000)"), &["F (2000)"]) };
    let open = WorkFolder { identity: film(1), ..asked_with(&["F (2000)"]) };
    let too_late = "made-up sentence";
    for job in [held_for_the_folder(&disc), filed_job(&disc)] {
        for folder in [&settled, &open] {
            let mut doc = sheet_for_another(&job, &disc, folder, with());
            assert_eq!(doc.titles[0].final_path, None);
            let text = render(&doc);
            assert!(!text.contains("Files as:"), "{text}");
            doc.cannot_refile = Some(too_late.to_string());
            let text = render(&doc);
            assert!(!text.contains("Files as:") && text.ends_with(&format!("\n{too_late}\n")), "{text}");
        }
    }
    let mut filed = sheet_for_another(&filed_job(&disc), &disc, &settled, with());
    filed.cannot_refile = Some(too_late.to_string());
    let text = render(&filed);
    assert!(text.contains("\n   As it stands: the folder F (2000).\n"), "{text}");
}

/// A look that settles the other film's folder by itself, by its ID or as remembered, asks nothing: a filed job's sheet
/// shows the point closed, and a held one's has none without `--all`. Naming that folder is an answer on either: the
/// job is not filed as that film, so nothing stands for it yet. The document says so, and that of the job's own film,
/// also when it is asked for by name, does not hold the key.
#[test]
fn the_settled_folder_of_another_film_asks_nothing() {
    let disc = film_disc();
    let with = || ReviewWith { identity: Some(film(1)), ..ReviewWith::default() };
    let named = "F (2000)";
    for how in [FolderHow::Id, FolderHow::Remembered] {
        let settled = WorkFolder { identity: film(1), how: Some(how), ..answered(Some(named), &[named, "F"]) };
        let sheet_of = |job: &JobRecord| sheet_for_another(job, &disc, &settled, with());
        let filed = sheet_of(&filed_job(&disc));
        let point = folder_point(&filed).unwrap();
        assert!(point.answerable && point.reasons.is_empty(), "{point:?}");
        let text = render(&filed);
        assert!(text.contains(" Nothing is open.\n"), "{text}");
        assert!(text.contains("\n   Found for this movie: the folder F (2000).\n"), "{text}");
        assert!(!text.contains("As it stands: the folder"), "{text}");
        assert_eq!(enter(&filed), "[Enter = take it]");
        assert_eq!(answer(&filed, "1"), using(named));
        assert_eq!(answer(&filed, "2"), using("F"));
        assert_eq!(answer(&filed, "new"), Ok(Some(FolderAnswer::New)));
        let held = sheet_of(&held_for_the_folder(&disc));
        assert_eq!(folder_point(&held), None);
        assert_eq!(answer(&held, "1"), using(named));
        assert_eq!(answer(&held, "2"), using("F"));
        for doc in [filed, held] {
            let saved = serde_json::to_value(&doc).unwrap();
            assert_eq!(saved["folder"].get("another"), Some(&serde_json::json!(true)));
            assert_eq!(serde_json::from_value::<ReviewDoc>(saved).unwrap(), doc);
        }
    }
    let own = answered(Some(BY_HAND), &[BY_HAND]);
    for identity in [None, Some(film(900001))] {
        let with = ReviewWith { identity, ..ReviewWith::default() };
        let filed = sheet_for_another(&filed_job(&disc), &disc, &own, with);
        assert_eq!(answer(&filed, "1"), Ok(None), "{identity:?}");
        assert_eq!(serde_json::to_value(&filed).unwrap()["folder"].get("another"), None, "{identity:?}");
    }
}

/// LF-R7: nothing is asked at a hold after the copy.
#[test]
fn a_job_held_after_its_copy_is_not_asked_for_the_folder() {
    let disc = copy_disc();
    let mut held = copy_hold(&disc);
    held.plan.as_mut().unwrap().identity.tmdb = Some(film(900001));
    let doc = built_with(&held, &disc, Some(&asked_with(&[BY_HAND])), ReviewWith::default(), true).unwrap();
    assert_eq!((folder_point(&doc), &doc.folder), (None, &None));
}

/// The only folder of a list is Enter's answer, but not while a folder that was picked is gone: that one can have its
/// name back, and the sheet says to approve without an answer then.
#[test]
fn enter_takes_no_folder_in_place_of_one_that_is_gone() {
    let by_enter = |folder: &WorkFolder| folder_by_enter(&held_doc(folder));
    assert_eq!(by_enter(&asked_with(&[A_YEAR_OFF])), Some(0));
    let missing = gone(BY_HAND, &[A_YEAR_OFF]);
    assert_eq!(by_enter(&missing), None);
    assert_eq!(answer(&held_doc(&missing), "1"), using(A_YEAR_OFF), "it is taken when it is typed");
}

/// Sentence 3, each form.
#[test]
fn the_folder_question_is_sentence_3() {
    let asked = "Which folder should it go in? Type a number from the list, or \"new\".";
    let question = |folder: &WorkFolder| folder_question(&held_doc(folder));
    assert_eq!(question(&asked_with(&[BY_HAND])), format!("{asked}     [Enter = 1]"));
    let open = format!("{asked}     [Enter = leave it open]");
    assert_eq!(question(&asked_with(&[BY_HAND, A_YEAR_OFF])), open);
    let mut marked = asked_with(&[A_YEAR_OFF]);
    marked.found[0].used_for = Some("Another Synthetic Movie".to_string());
    assert_eq!(question(&marked), open);
    assert_eq!(question(&gone(BY_HAND, &[A_YEAR_OFF])), open);
    assert_eq!(
        question(&gone(BY_HAND, &[])),
        "Type \"new\" for a new folder. If the old one has its name back, just press Enter.     [Enter = leave it open]"
    );
    let filed = filed_doc(&answered(Some(BY_HAND), &[BY_HAND]));
    assert_eq!(folder_question(&filed), format!("{asked}     [Enter = leave it as it is]"));
}

/// LF-R6: an approval alone never files a job with the question open, so no sentence of the sheet says that it does.
#[test]
fn no_sentence_says_that_approving_files_a_job_that_is_asked_for_the_folder() {
    let disc = film_disc();
    let mut short = only_short(&disc);
    short.plan.as_mut().unwrap().identity.tmdb = Some(film(900001));
    let mut unlisted = unlisted_tv(&disc, UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) });
    let show = TmdbIdentity { kind: TmdbKind::Tv, id: 900201 };
    unlisted.plan.as_mut().unwrap().identity.tmdb = Some(show);
    for (mut held, identity) in [(short, film(900001)), (unlisted, show)] {
        let asked = WorkFolder { identity, ..asked_with(&[BY_HAND]) };
        let before = titles_point(&doc_of(&held, &disc, None)).sentence.clone();
        assert!(before.to_lowercase().contains("approving files it as it stands."), "{before}");
        decided(&mut held).reviews.push(ReviewReason::FolderFound);
        let doc = doc_of(&held, &disc, Some(&asked));
        assert!(folder_point(&doc).is_some());
        let after = &titles_point(&doc).sentence;
        assert!(!after.to_lowercase().contains("approving"), "{after}");
    }
    // Nor that it tries to file again, where nothing is at a final path any more.
    let mut nothing = record(&disc);
    decided(&mut nothing).reviews = vec![ReviewReason::FolderFound, ReviewReason::PathCollision];
    let doc = nothing_at_the_path_of(&nothing, &disc);
    let collision = doc.points.iter().find(|point| point.kind == PointKind::Collision).unwrap();
    let said = format!("Nothing is at {FINAL} now. A folder the share could not open clears by itself within minutes.");
    assert_eq!(collision.sentence, said);
    let text = render(&doc);
    assert!(text.contains(&said.replace(" now. ", " now.\n   ")), "{text}");
}

/// The document of `record` with nothing at its final path.
pub(super) fn nothing_at_the_path_of(record: &JobRecord, disc: &Disc) -> ReviewDoc {
    let decision = record.titles[0].decision.as_ref().unwrap();
    let nothing_at = BTreeSet::from([decision.path.as_ref().unwrap().path.clone()]);
    build(&DocInputs { nothing_at: &nothing_at, ..inputs_of(record, disc) }).unwrap()
}
