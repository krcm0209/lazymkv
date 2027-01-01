//! Tests of the conversation of a review, over the documents of made-up jobs (`documents`), each built as the engine
//! builds it.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use super::*;
use crate::disc::Disc;
use crate::folders::{FolderAnswer, WorkFolder};
use crate::keep::Key;
use crate::lookup::tmdb::{TmdbRecord, TmdbSearch};
use crate::lookup::Kind;
use crate::naming::NamedPath;
use crate::plan::tv::Episode;
use crate::plan::PlannedRole;
use crate::record::JobRecord;
use crate::remembered::{
    overrides_from_value, AudioOverride, Collision, Overrides, Stays, SubtitleOverride, TitleOverrideEntry,
};
use crate::review::ReviewReason;
use crate::review_doc::tests::choices::{self, Movie};
use crate::review_doc::tests::{self as movie, extras, folders, FINAL, FIRST_ID as FIRST_TITLE, KEY, RIVAL, SECOND_ID};
use crate::review_doc::{answers_of, build, check_after, DocInputs, FirstEpisode, IdentityCandidate};
use crate::review_facts::Fact;
use crate::review_tv::tests as show;
use crate::tracks::SubtitleRole;

const SUB_9: &str = "t00-00801 sub 9";
const SUB_33: &str = "t00-00801 sub 33";
const AUDIO_1: &str = "t00-00801 audio 1";
const AUDIO_8: &str = "t00-00801 audio 8";
const FILE: &str = "t00-00801 collision";

// ---- The documents ----

fn there(path: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(path.to_string(), "a file of 20 GB".to_string())])
}

/// The movie of `record`, whose path has a file at it already.
fn file_in_the_way() -> ReviewDoc {
    movie::nothing_at_the_path(&movie::film_disc(), &there(FINAL), &BTreeSet::new())
}

/// The movie held for a subtitle track.
fn subtitles_asked(all: bool) -> ReviewDoc {
    let disc = movie::film_disc();
    movie::sheet(&movie::record(&disc), &disc, all)
}

/// A movie with every question that a sheet can have at once: which movie, its folder, its titles, its sound, its
/// subtitles, a file in the way and a copy that may be damaged.
fn everything(all: bool) -> ReviewDoc {
    let disc = movie::film_disc();
    let mut held = folders::held_for_the_folder(&disc);
    held.plan.as_mut().unwrap().reviews = vec![ReviewReason::IdentityAmbiguous, ReviewReason::TitleAmbiguous];
    movie::decided(&mut held).reviews = vec![
        ReviewReason::FolderFound,
        ReviewReason::CommentaryDetected,
        ReviewReason::SubtitleAmbiguous,
        ReviewReason::PathCollision,
    ];
    held.titles[0].rip_reviews = vec![ReviewReason::VerifyFailed];
    let folder = folders::asked_with(&[folders::BY_HAND, folders::A_YEAR_OFF]);
    build(&DocInputs {
        collisions: &there(FINAL),
        folder: Some(&folder),
        search: Some(&movie::six_results()),
        all,
        ..folders::inputs_of(&held, &disc)
    })
    .unwrap()
}

/// The movie with a folder question and a file in the way.
fn folder_and_file(folder: &WorkFolder) -> ReviewDoc {
    let disc = movie::film_disc();
    let mut held = folders::held_for_the_folder(&disc);
    movie::decided(&mut held).reviews = vec![ReviewReason::FolderFound, ReviewReason::PathCollision];
    let collisions = there(FINAL);
    build(&DocInputs { collisions: &collisions, folder: Some(folder), ..folders::inputs_of(&held, &disc) }).unwrap()
}

/// The movie with a copy that was not read without errors.
fn damaged() -> ReviewDoc {
    let disc = movie::film_disc();
    let mut held = movie::record(&disc);
    movie::decided(&mut held).reviews = vec![];
    held.titles[0].rip_reviews = vec![ReviewReason::VerifyFailed, ReviewReason::ReadErrors];
    movie::sheet(&held, &disc, false)
}

/// Two titles of one movie, planned as two versions with a path of their own each; a file is at the first one's.
fn two_versions() -> ReviewDoc {
    versions(&[], &there(FINAL), [&[], &[]])
}

/// The two versions with nothing in the way, and what is wrong with the copy of each.
fn two_damaged(first: &[ReviewReason], second: &[ReviewReason]) -> ReviewDoc {
    versions(&[], &BTreeMap::new(), [first, second])
}

/// The two versions held for `reasons`, with files in the way at `collisions` and the damage of each copy.
fn versions(
    reasons: &[ReviewReason],
    collisions: &BTreeMap<String, String>,
    damage: [&[ReviewReason]; 2],
) -> ReviewDoc {
    let disc = movie::rival_disc();
    let mut held = movie::rivals(&disc);
    let plan = held.plan.as_mut().unwrap();
    plan.reviews = reasons.to_vec();
    plan.titles[1].role = PlannedRole::Feature { edition: Some("Made Up".to_string()), theatrical: false };
    let second = held.titles[1].decision.as_mut().unwrap();
    second.edition = Some("Made Up Cut".to_string());
    second.reviews = vec![];
    second.path = Some(NamedPath { root: "M:/Movies".to_string(), components: vec![], path: SECOND_PATH.to_string() });
    for (title, reasons) in held.titles.iter_mut().zip(damage) {
        title.rip_reviews = reasons.to_vec();
    }
    movie::built(&held, &disc, false, collisions, None)
}

const SECOND_PATH: &str = "M:/Movies/F (2000)/F (2000) - 2160p Made Up Cut.mkv";

/// Season 3's episode `number` of the made-up show, in the namer's own folders.
fn season_3(number: u32) -> String {
    format!("T:/Shows/Made Up (2005) {{tmdb-900401}}/Season 03/Made Up (2005) - S03E{number:02} - Made Up.mkv")
}

/// Three episodes of season 3 with the numbers 1 to 3, which stand or are only `suggested`; at the second one's path
/// is a file.
fn episodes_with_a_file(suggested: bool) -> (Disc, JobRecord) {
    let disc = show::subtitled(&[&[2], &[2], &[2]]);
    let mut record = show::tracked(&disc, &[]);
    let plan = record.plan.as_mut().unwrap();
    plan.reviews = vec![];
    plan.identity.review = None;
    plan.titles.iter_mut().for_each(|planned| planned.suggested = suggested);
    for (title, number) in record.titles.iter_mut().zip(1..) {
        let path = NamedPath { root: "T:/Shows".to_string(), components: vec![], path: season_3(number) };
        title.decision.as_mut().unwrap().path = Some(path);
    }
    record.titles[1].decision.as_mut().unwrap().reviews = vec![ReviewReason::PathCollision];
    (disc, record)
}

/// Their sheet for `with`.
fn episodes_sheet(suggested: bool, with: ReviewWith) -> ReviewDoc {
    let (disc, record) = episodes_with_a_file(suggested);
    let tmdb = show::show_record(with.season.unwrap_or(3));
    let collisions = there(&season_3(2));
    let inputs = folders::inputs_of(&record, &disc);
    build(&DocInputs { collisions: &collisions, tmdb: Some(&tmdb), with, ..inputs }).unwrap()
}

/// Three episodes that have their numbers, the last one as a special and the others in season 3.
fn two_seasons() -> ReviewDoc {
    let (disc, mut record) = show::three();
    let plan = record.plan.as_mut().unwrap();
    plan.reviews = vec![];
    plan.identity.review = None;
    plan.titles.iter_mut().for_each(|planned| planned.suggested = false);
    plan.titles[2].role = PlannedRole::Episode(Episode { season: Some(0), episodes: vec![5], name: None });
    show::sheet(&record, &disc, &show::Given { all: true, ..show::Given::default() })
}

/// Three episodes with the same two subtitle tracks, which one question is about.
fn a_group() -> ReviewDoc {
    group_of(&[&[2, 3], &[2, 3], &[2, 3]], show::Given::default())
}

fn group_of(subs: &[&[u32]], given: show::Given) -> ReviewDoc {
    let disc = show::subtitled(subs);
    show::sheet(&show::tracked(&disc, &[ReviewReason::SubtitleAmbiguous]), &disc, &given)
}

fn episode_unlisted() -> ReviewDoc {
    let disc = movie::film_disc();
    let unlisted = crate::decision::UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) };
    movie::built(&movie::unlisted_tv(&disc, unlisted), &disc, false, &BTreeMap::new(), None)
}

fn episode_of_another_length() -> ReviewDoc {
    let disc = movie::disc_of_length("0:12:00");
    movie::built(&movie::length_off_tv(&disc), &disc, false, &BTreeMap::new(), None)
}

/// The movie that is too short, with nothing else on the disc.
fn too_short(all: bool) -> ReviewDoc {
    let disc = movie::film_disc();
    movie::sheet(&movie::only_short(&disc), &disc, all)
}

/// The same with a title beside it, not wanted, that is long enough.
fn too_short_beside_another() -> ReviewDoc {
    let disc = movie::rival_disc_of(Some("2:59:00"));
    movie::built_for(&movie::short_beside_a_title_not_wanted(&disc), &disc, ReviewWith::default(), None)
}

/// The same, where the longer title was not copied.
fn too_short_and_not_copied() -> ReviewDoc {
    let disc = movie::rival_disc_of(Some("2:59:00"));
    let mut held = movie::short_beside_a_title_not_wanted(&disc);
    held.titles.truncate(1);
    held.plan.as_mut().unwrap().titles.truncate(1);
    movie::built_for(&held, &disc, ReviewWith::default(), None)
}

/// The movie that is too short, where the longer title was not copied and remembering the movie gets at it.
fn too_short_and_left_behind() -> ReviewDoc {
    let disc = movie::rival_disc_of(Some("2:59:00"));
    let mut held = movie::only_short(&disc);
    held.plan.as_mut().unwrap().evidence.runtime.feature_seconds = vec![7122, 10_740];
    movie::built_for(&held, &disc, ReviewWith::default(), None)
}

/// A disc that was copied whole, with three titles that could be the movie; `reasons` hold it.
fn whole_movie(reasons: &[ReviewReason]) -> ReviewDoc {
    let disc = movie::copy_disc();
    let mut held = movie::copy_hold(&disc);
    held.plan.as_mut().unwrap().reviews = reasons.to_vec();
    movie::copy_doc(&held, &disc)
}

/// The same with only `titles` of the three, in that order, and TMDb's length of the movie in minutes.
fn whole_movie_of(titles: &[u32], minutes: Option<u32>) -> ReviewDoc {
    let disc = movie::copy_disc();
    let mut held = movie::copy_hold(&disc);
    let plan = held.plan.as_mut().unwrap();
    let planned = |number: &u32| plan.titles.iter().find(|planned| planned.title == *number).unwrap().clone();
    plan.titles = titles.iter().map(planned).collect();
    held.titles.retain(|title| titles.contains(&title.scan_title));
    let tmdb = minutes.map(|minutes| movie::tmdb_of(TmdbKind::Movie, 1, Some(minutes)));
    build(&DocInputs { tmdb: tmdb.as_ref(), ..folders::inputs_of(&held, &disc) }).unwrap()
}

/// A disc of a show that was copied whole; `known`: the job has the show already, and is not sure of it.
fn whole_show(known: bool, given: show::Given) -> ReviewDoc {
    if known {
        return whole_show_of(&[ReviewReason::IdentityAmbiguous, ReviewReason::TvUnmapped], given);
    }
    let disc = show::copied_disc(&show::COPIED);
    show::copy_sheet(&show::copy_hold(&disc, &[show::LACKING]), &given, &disc)
}

/// The same disc of a job that has the show, which `reasons` hold.
fn whole_show_of(reasons: &[ReviewReason], given: show::Given) -> ReviewDoc {
    let disc = show::copied_disc(&show::COPIED);
    let mut held = show::copy_hold(&disc, &[show::LACKING]);
    let plan = held.plan.as_mut().unwrap();
    plan.identity.tmdb = Some(show::show_identity());
    plan.reviews = reasons.to_vec();
    show::copy_sheet(&held, &given, &disc)
}

/// A movie whose second sound track is kept as a commentary and the third for blind viewers.
fn special_sound() -> ReviewDoc {
    let commentary = choices::flagged(movie::ENG_AC3_2CH, choices::COMMENTARY);
    let description = choices::flagged(movie::ENG_AC3_2CH, choices::DESCRIPTION);
    let film = Movie::of("en", &[movie::ENG_TRUEHD_ATMOS, &commentary, &description]);
    let keep = choices::group(&[(Key::Commentaries, "keep"), (Key::SoundForBlind, "keep")]);
    choices::sheet_of(&film.first(&keep), &film.disc, Some(&keep))
}

/// A movie with two sound tracks of its own.
fn two_sounds() -> ReviewDoc {
    let film = Movie::of("en", &[movie::ENG_TRUEHD_ATMOS, movie::ENG_AC3_2CH, movie::ENG_PGS]);
    let keep = choices::group(&[]);
    choices::sheet_of(&film.first(&keep), &film.disc, Some(&keep))
}

/// A show's sheet of a disc that was planned as a movie: episodes of it were not copied.
fn copied_as_a_movie() -> ReviewDoc {
    copied_as_a_movie_for(None)
}

/// The same for this season.
fn copied_as_a_movie_for(season: Option<u32>) -> ReviewDoc {
    copied_as_a_movie_with(&[ReviewReason::IdentityAmbiguous], season)
}

/// The same, held for `reasons` of the movie's plan.
fn copied_as_a_movie_with(reasons: &[ReviewReason], season: Option<u32>) -> ReviewDoc {
    let disc = show::copied_disc(&show::COPIED);
    let mut held = movie::record(&disc_with_the_film(&disc));
    held.plan.as_mut().unwrap().reviews = reasons.to_vec();
    let with = ReviewWith { identity: Some(show::show_identity()), season, first: None };
    let tmdb = show::show_record(season.unwrap_or(1));
    let both = disc_with_the_film(&disc);
    build(&DocInputs { with, tmdb: Some(&tmdb), ..folders::inputs_of(&held, &both) }).unwrap()
}

/// A show's sheet of a disc that was planned as a movie, and all of which was copied: the video waits for its number,
/// and there is nothing else to say about it.
fn copied_as_a_movie_in_full() -> ReviewDoc {
    let disc = movie::film_disc();
    let mut held = movie::record(&disc);
    held.plan.as_mut().unwrap().reviews = vec![ReviewReason::IdentityAmbiguous];
    let with = ReviewWith { identity: Some(show::show_identity()), season: None, first: None };
    let tmdb = show::show_record(1);
    build(&DocInputs { with, tmdb: Some(&tmdb), ..folders::inputs_of(&held, &disc) }).unwrap()
}

/// The movie's disc, once another movie is picked for it that runs longer than anything on it.
fn a_longer_movie() -> ReviewDoc {
    let disc = movie::film_disc();
    let long = movie::tmdb_of(TmdbKind::Movie, 2, Some(179));
    movie::built_for(&movie::unknown(&disc), &disc, movie::named(2), Some(&long))
}

/// The show that `with_a_list` puts at the head of a sheet's list.
const LAST_FILED: i64 = 900402;

/// `doc` with a list that proposes the show of the last disc filed.
fn with_a_list(mut doc: ReviewDoc) -> ReviewDoc {
    let last = IdentityCandidate {
        kind: TmdbKind::Tv,
        id: LAST_FILED,
        title: "Marmalade Station".to_string(),
        year: None,
        last_filed: true,
        by_label: false,
    };
    (doc.identity.candidates, doc.identity.default) = (vec![last], Some(0));
    doc
}

/// The movie's disc with the episodes of `disc` beside it, as titles 20 and on.
fn disc_with_the_film(disc: &Disc) -> Disc {
    let mut both = movie::film_disc();
    for (number, title) in disc.titles.iter().take(3) {
        let mut title = title.clone();
        title.number = 20 + number;
        both.titles.insert(20 + number, title);
    }
    both
}

/// Every kind of document that the rules here know, each with a name for a failing test.
pub(crate) fn documents() -> Vec<(&'static str, ReviewDoc)> {
    let film = movie::film_disc();
    let rivals = movie::rival_disc();
    let copied = movie::copy_disc();
    let extras_disc = extras::disc_with(&["0:10:00", "0:12:00"]);
    let (example_disc, example, given) = show::example();
    let (three_disc, three) = show::three();
    let (extra_disc, with_extras) = show::three_and_two_extras();
    let (first_disc, first, first_given) = show::numberless("MADE_UP_S1_D3");
    let (pilot_disc, pilot, pilot_given) = show::counted_from_the_pilot();
    let names = &[folders::BY_HAND, folders::A_YEAR_OFF];
    let keeping = || show::keeping_extras(show::Given::default());
    vec![
        ("subtitles", subtitles_asked(false)),
        ("subtitles, all", subtitles_asked(true)),
        ("everything", everything(false)),
        ("everything, all", everything(true)),
        ("unknown movie", movie::identity_sheet(&film)),
        ("rivals", movie::rival_sheet(&rivals)),
        ("rivals, one fits", movie::rivals_with(119)),
        ("rivals, none fits", movie::rivals_with(109)),
        ("a cut and one not wanted", movie::cut_and_not_wanted(&rivals)),
        ("two versions, one file there", two_versions()),
        ("a file in the way", file_in_the_way()),
        ("one folder", folders::held_doc(&folders::asked_with(&names[..1]))),
        ("two folders", folders::held_doc(&folders::asked_with(names))),
        ("a folder that is gone", folders::held_doc(&folders::gone("Old", names))),
        ("a folder and a file", folder_and_file(&folders::asked_with(names))),
        ("a filed movie", movie::sheet(&movie::filed_record(&film), &film, false)),
        ("a filed movie in a folder", folders::filed_doc(&folders::answered(Some(names[0]), names))),
        ("a filed copy", movie::sheet(&movie::filed_copy(&copied, crate::plan::Mode::Copy), &copied, false)),
        ("after the extraction", movie::sheet(&movie::gate_copy(&copied), &copied, true)),
        ("a damaged copy", damaged()),
        ("two damaged copies", two_damaged(&[ReviewReason::VerifyFailed], &[ReviewReason::ReadErrors])),
        ("too short", too_short(false)),
        ("too short, all", too_short(true)),
        ("too short beside another", too_short_beside_another()),
        ("too short, another not copied", too_short_and_not_copied()),
        ("too short, another left behind", too_short_and_left_behind()),
        ("no library folder", movie::doc_without_a_folder(&movie::unfiled(&film, &[]), &film, true)),
        ("whole movie", whole_movie(&[ReviewReason::TitleAmbiguous])),
        ("whole movie, one fits", whole_movie_of(&[2, 5, 7], Some(119))),
        ("whole movie, not sure", whole_movie(&[ReviewReason::IdentityAmbiguous, ReviewReason::TitleAmbiguous])),
        (
            "whole movie, extras kept",
            extras::sheet_with(&extras::held_after_its_copy(&extras_disc), &extras_disc, &extras::keeping()),
        ),
        ("extras kept", extras::sheet_with(&extras::job(&extras_disc), &extras_disc, &extras::keeping())),
        ("special sound", special_sound()),
        ("two sound tracks", two_sounds()),
        ("a show of a movie's plan", copied_as_a_movie()),
        ("a show of a movie's plan that is not sure of the movie", {
            let of_the_movie = [ReviewReason::TitleAmbiguous, ReviewReason::MultipleFeatures];
            copied_as_a_movie_with(&of_the_movie, None)
        }),
        ("a show of a movie's plan, all of it copied", copied_as_a_movie_in_full()),
        ("a movie of a show's plan", show::a_movie_picked_for_a_show(false)),
        ("a movie of a show's plan, which was not copied", show::a_movie_picked_for_a_show(true)),
        ("a movie too long for the disc", a_longer_movie()),
        ("a show's movie sheet", movie::tv_sheet(&film)),
        ("the example", show::sheet(&example, &example_disc, &given)),
        ("three episodes", show::sheet(&three, &three_disc, &show::Given::default())),
        ("three episodes, extras kept", show::sheet(&with_extras, &extra_disc, &keeping())),
        ("after eleven", show::after_eleven().1),
        ("mapped episodes", show::mapped().1),
        ("episodes of two seasons", two_seasons()),
        ("the first is asked", show::sheet(&first, &first_disc, &first_given)),
        ("counted from the pilot", show::sheet(&pilot, &pilot_disc, &pilot_given)),
        ("a group", a_group()),
        ("a group, all", group_of(&[&[2, 3], &[2, 3]], show::Given { all: true, ..show::Given::default() })),
        ("an episode's file", episodes_sheet(false, ReviewWith::default())),
        ("a suggested episode's file", episodes_sheet(true, ReviewWith::default())),
        ("an unlisted episode", episode_unlisted()),
        ("an episode of another length", episode_of_another_length()),
        ("whole show", whole_show(false, show::Given::default())),
        ("whole show, known", whole_show(true, show::Given::default())),
        ("whole show, picked", whole_show(false, show::season_1())),
        ("whole show, extras kept", whole_show(true, show::keeping_extras(show::season_1()))),
    ]
}

// ---- Asking a flow ----

fn asked(flow: &Flow) -> Vec<QuestionId> {
    flow.questions().into_iter().map(|question| question.id).collect()
}

fn question(flow: &Flow, id: &QuestionId) -> Question {
    let found = flow.questions().into_iter().find(|question| question.id == *id);
    found.unwrap_or_else(|| panic!("no question {id:?} in {:?}", asked(flow)))
}

fn fields(flow: &Flow) -> Vec<Field> {
    flow.questions().into_iter().flat_map(|question| question.fields).collect()
}

fn field(flow: &Flow, id: &str) -> Field {
    fields(flow).into_iter().find(|field| field.id == id).unwrap_or_else(|| panic!("no field {id}"))
}

fn has(flow: &Flow, id: &str) -> bool {
    fields(flow).iter().any(|field| field.id == id)
}

fn does(field: &Field) -> Vec<Does> {
    field.choices.iter().map(|choice| choice.does).collect()
}

fn proposed(flow: &Flow, id: &str) -> Option<String> {
    field(flow, id).proposed
}

fn click(flow: &mut Flow, field: &str, word: &str) {
    flow.answer(field, word, By::User).unwrap_or_else(|refused| panic!("{field}={word}: {refused:?}"));
}

/// Next on every question that is asked, as far as there is a proposal, until nothing more is answered.
fn next(flow: &mut Flow) {
    for _ in 0..3 {
        for field in fields(flow) {
            // What has no proposal stays open.
            let _ = flow.accept(&field.id);
        }
    }
}

fn overrides(flow: &Flow) -> Overrides {
    overrides_in(&flow.approval().unwrap_or_else(|refused| panic!("{refused:?}")))
}

fn overrides_in(payload: &Value) -> Overrides {
    payload.get("overrides").map_or_else(Overrides::default, |given| overrides_from_value(given).unwrap())
}

fn named(flow: &Flow) -> BTreeMap<String, String> {
    named_in(&flow.approval().unwrap())
}

fn named_in(payload: &Value) -> BTreeMap<String, String> {
    payload.get("named").map_or_else(BTreeMap::new, |named| serde_json::from_value(named.clone()).unwrap())
}

/// The code of a refusal and the place it is about.
fn refused<T: std::fmt::Debug>(result: Result<T, Refusal>) -> (RefusalCode, Option<String>) {
    let refusal = result.unwrap_err();
    (refusal.code.expect("a code"), refusal.about)
}

fn at(place: &str) -> Option<String> {
    Some(place.to_string())
}

fn movie_id(id: i64) -> ReviewWith {
    movie::named(id)
}

fn role(title: u32, role: TitleRole) -> TitleOverrideEntry {
    TitleOverrideEntry { title, role }
}

fn episodes(season: u32, episodes: &[u32]) -> TitleRole {
    TitleRole::Episodes { season, episodes: episodes.to_vec() }
}

/// The answers to subtitle tracks, each as (title, stream, role), None for one that is left out.
fn subtitles_in(overrides: &Overrides) -> Vec<(u32, u32, Option<SubtitleRole>)> {
    let role = |action: &SubtitleOverride| match action {
        SubtitleOverride::Keep { role } => Some(*role),
        _ => None,
    };
    overrides.subtitles.iter().map(|entry| (entry.title, entry.stream, role(&entry.action))).collect()
}

// ---- Which questions there are ----

#[test]
fn the_questions_come_in_the_design_s_order() {
    let key = || KEY.to_string();
    let all = [
        QuestionId::Identity,
        QuestionId::Folder,
        QuestionId::Titles,
        QuestionId::Sound(key()),
        QuestionId::Subtitles(key()),
        QuestionId::Collision(key()),
        QuestionId::Damage,
    ];
    let mut flow = Flow::new(everything(false));
    assert_eq!(asked(&flow), all);
    assert!(flow.questions().iter().all(|question| question.open));
    // The answered ones stay in the list, with what they were answered.
    click(&mut flow, FOLDER_ID, "new");
    assert_eq!(asked(&flow), all);
    assert_eq!(field(&flow, FOLDER_ID).given, Some(Given { word: "new".to_string(), by: By::User }));
    // A show's episodes are one question of the season, the first episode and the rows (RF-R14).
    let (disc, record) = show::three();
    let flow = Flow::new(show::sheet(&record, &disc, &show::Given::default()));
    assert_eq!(asked(&flow), [QuestionId::Episodes]);
    let rows = (0..3).map(|number| format!("{} episode", show::key(&disc, number)));
    let wanted: Vec<String> = [SEASON_ID.to_string(), FIRST_ID.to_string()].into_iter().chain(rows).collect();
    let ids: Vec<String> = fields(&flow).into_iter().map(|field| field.id).collect();
    assert_eq!(ids, wanted);
    let starts: Vec<Option<String>> = wanted.iter().map(|id| proposed(&flow, id)).collect();
    assert_eq!(starts, ["3", "1", "1", "2", "3"].map(|word| Some(word.to_string())));
}

#[test]
fn only_open_ones_without_all() {
    let subtitles = QuestionId::Subtitles(KEY.to_string());
    assert_eq!(asked(&Flow::new(subtitles_asked(false))), [subtitles.clone()]);
    let flow = Flow::new(subtitles_asked(true));
    let sound = QuestionId::Sound(KEY.to_string());
    assert_eq!(asked(&flow), [QuestionId::Identity, QuestionId::Titles, sound, subtitles.clone()]);
    let open: Vec<bool> = flow.questions().iter().map(|question| question.open).collect();
    assert_eq!(open, [false, false, false, true]);
    // Nor does the job wait for a movie that is only among the questions since it was answered.
    let mut flow = Flow::new(subtitles_asked(false));
    click(&mut flow, IDENTITY_ID, "movie 1");
    let open: Vec<(QuestionId, bool)> = flow.questions().into_iter().map(|each| (each.id, each.open)).collect();
    assert_eq!(open, [(QuestionId::Identity, false), (subtitles, true)]);
    // A question gives each fact once, also where the same is said of each of three episodes.
    let flow = Flow::new(a_group());
    let group = flow.questions().pop().unwrap();
    assert_eq!(group.titles.len(), 3);
    let first = Some(group.titles[0].clone());
    assert_eq!(group.facts, [Fact::Reason { reason: ReviewReason::SubtitleAmbiguous, title: first }]);
}

#[test]
fn a_disc_without_a_question_has_none() {
    let disc = movie::film_disc();
    let mut held = movie::record(&disc);
    movie::decided(&mut held).reviews = vec![];
    let flow = Flow::new(movie::sheet(&held, &disc, false));
    assert_eq!((asked(&flow), flow.missing(), flow.wants()), (vec![], vec![], None));
    assert_eq!(flow.approval().unwrap(), json!({"job": "job-1", "action": "approve"}));
    // Nor has one that cannot be changed any more, and its approval says why.
    let filed = movie::filed_record(&disc);
    let gone = crate::review_doc::RipCheck::Gone { kept_until_unix: None };
    let silent = crate::review_doc::RipCheck::Unanswered("timed out");
    for (rip, code) in [(gone, RefusalCode::CopyGone), (silent, RefusalCode::FolderSilent)] {
        let flow = Flow::new(movie::doc_with_rip(&filed, &disc, rip));
        assert_eq!(asked(&flow), []);
        assert_eq!(refused(flow.approval()), (code, None));
    }
}

#[test]
fn a_damaged_whole_copy_is_a_fact_of_the_videos_and_no_question() {
    let disc = movie::copy_disc();
    let mut held = movie::copy_hold(&disc);
    held.titles[1].rip_reviews = vec![ReviewReason::CopyHashErrors];
    let flow = Flow::new(movie::copy_doc(&held, &disc));
    assert_eq!(asked(&flow), [QuestionId::Titles]);
    let facts = question(&flow, &QuestionId::Titles).facts;
    assert!(facts.contains(&Fact::Reason { reason: ReviewReason::CopyHashErrors, title: None }), "{facts:?}");
    // Once its titles are taken out it is a question, and one for all of them.
    let flow = Flow::new(damaged());
    assert_eq!(asked(&flow), [QuestionId::Damage]);
    let asks = question(&flow, &QuestionId::Damage);
    assert_eq!(asks.titles, [KEY]);
    let title = at(KEY);
    let reason = |reason| Fact::Reason { reason, title: title.clone() };
    assert_eq!(asks.facts, [reason(ReviewReason::VerifyFailed), reason(ReviewReason::ReadErrors)]);
}

// ---- What is proposed and what may be bad ----

#[test]
fn what_may_be_bad_is_marked() {
    let marked = |doc: ReviewDoc| -> Vec<(String, Option<String>)> {
        let fields = fields(&Flow::new(doc)).into_iter().filter(|field| field.must_choose);
        fields.map(|field| (field.id, field.proposed)).collect()
    };
    let word = |id: &str, word: &str| vec![(id.to_string(), Some(word.to_string()))];
    // The five cases of RF-R15. The number that stands is there for `lazymkvctl`'s Enter.
    assert_eq!(marked(episode_unlisted()), word("t02-00803 episode", "4"));
    assert_eq!(marked(episode_of_another_length()), word("t00-00801 episode", "1"));
    assert_eq!(marked(too_short(false)), word(WHOLE_ID, USE));
    assert_eq!(marked(too_short_beside_another()), word(FIRST_TITLE, "feature"));
    assert_eq!(marked(file_in_the_way()), [(FILE.to_string(), None)]);
    assert_eq!(marked(damaged()), [(DAMAGE_ID.to_string(), None)]);
    let known = |doc: &ReviewDoc, field: &Field| {
        let facts: Vec<&Fact> = doc.points.iter().flat_map(|point| &point.facts).collect();
        let key = field.id.split(' ').next().unwrap();
        let is_of = |fact: &&Fact| match fact {
            Fact::Unlisted { title, .. } | Fact::LengthOff { title, .. } => title == key,
            Fact::ShortMovie { .. } => field.id == WHOLE_ID || field.id.ends_with(" title"),
            _ => false,
        };
        field.id == DAMAGE_ID || field.id.ends_with(" collision") || facts.iter().any(is_of)
    };
    for (name, doc) in documents() {
        for field in fields(&Flow::new(doc.clone())) {
            assert!(!field.must_choose || known(&doc, &field), "{name}: {field:?}");
            for choice in &field.choices {
                let asks_twice = [Does::TheNewOne, Does::DeleteCopy, Does::DeleteAndRemember].contains(&choice.does);
                assert_eq!(choice.confirm, asks_twice, "{name}: {choice:?}");
            }
        }
    }
    // "The old one" can delete the copy too, and that is asked by itself (`Flow::deletes`).
    let file = field(&Flow::new(file_in_the_way()), FILE);
    assert_eq!(does(&file), [Does::Both, Does::TheNewOne, Does::TheOldOne]);
    let confirm: Vec<bool> = file.choices.iter().map(|choice| choice.confirm).collect();
    assert_eq!(confirm, [false, true, false]);
}

#[test]
fn each_word_of_the_sheet_says_what_it_does() {
    let said = |flow: &Flow, id: &str| -> Vec<(String, Does, bool)> {
        let choices = field(flow, id).choices.into_iter();
        choices.map(|choice| (choice.word, choice.does, choice.sends)).collect()
    };
    let word = |word: &str, does: Does| (word.to_string(), does, true);
    let flow = Flow::new(special_sound());
    let (own, commentary) = (choices::sound_id(1), choices::sound_id(2));
    let stays = [
        word(KEEP, Does::Keep),
        (AS_IT_IS.to_string(), Does::KeepAsItIs, false),
        word(DEFAULT, Does::PlayFirst),
        word("commentary", Does::KeepAsCommentary),
        word("drop", Does::LeaveOut),
    ];
    assert_eq!(said(&flow, &commentary), stays);
    assert_eq!(proposed(&flow, &commentary).as_deref(), Some(AS_IT_IS));
    // A track of the movie's own has no "as it is".
    assert!(!does(&field(&flow, &own)).contains(&Does::KeepAsItIs));
    // Without the answers on what to keep a commentary is left out.
    let flow = Flow::new(subtitles_asked(true));
    assert!(does(&field(&flow, AUDIO_8)).contains(&Does::LeaveOutAsCommentary));
    let subtitles = [
        word("regular", Does::KeepUsual),
        word("sdh", Does::KeepForDeaf),
        word("forced", Does::KeepParts),
        word("commentary", Does::LeaveOutAsCommentary),
        word("drop", Does::LeaveOut),
    ];
    assert_eq!(said(&flow, SUB_9), subtitles);
    assert_eq!(does(&field(&flow, FIRST_TITLE)), [Does::TheMovie, Does::Version, Does::LeaveOut]);
    // A movie is named by its ID and never by its row.
    let flow = Flow::new(movie::identity_sheet(&movie::film_disc()));
    let listed = said(&flow, IDENTITY_ID);
    assert_eq!(listed[..2], [word("movie 900001", Does::ThisOne), word("tv 900002", Does::ThisOne)]);
    assert_eq!(proposed(&flow, IDENTITY_ID), None);
}

#[test]
fn the_only_folder_is_proposed() {
    let names = [folders::BY_HAND, folders::A_YEAR_OFF];
    let start = |folder: &WorkFolder| proposed(&Flow::new(folders::held_doc(folder)), FOLDER_ID);
    assert_eq!(start(&folders::asked_with(&names[..1])).as_deref(), Some("1"));
    assert_eq!(start(&folders::asked_with(&names)), None);
    let several = field(&Flow::new(folders::held_doc(&folders::asked_with(&names))), FOLDER_ID).choices;
    assert_eq!(several.iter().map(|choice| choice.word.as_str()).collect::<Vec<_>>(), ["1", "2", "new"]);
    // Not when it is used for something else, or while one that was picked is gone.
    let mut used = folders::asked_with(&names[..1]);
    used.found[0].used_for = Some("Seven Quiet Kettles".to_string());
    assert_eq!(start(&used), None);
    assert_eq!(start(&folders::gone("Old", &names[..1])), None);
    // Only then lazymkv can look again, which is an answer and no word of the request.
    let flow = Flow::new(folders::held_doc(&folders::asked_with(&names[..1])));
    assert_eq!(does(&field(&flow, FOLDER_ID)), [Does::UseFolder, Does::NewFolder]);
    let mut flow = Flow::new(folders::held_doc(&folders::gone("Old", &names[..1])));
    assert_eq!(does(&field(&flow, FOLDER_ID)), [Does::UseFolder, Does::NewFolder, Does::LookAgain]);
    assert_eq!(flow.missing(), [Missing::Folder]);
    click(&mut flow, FOLDER_ID, LOOK_AGAIN);
    assert_eq!(flow.missing(), []);
    assert_eq!(flow.approval().unwrap(), json!({"job": "job-1", "action": "approve"}));
}

#[test]
fn next_counts_as_the_proposal_and_a_click_as_the_user_s_word() {
    let mut proposals = 0;
    for (name, doc) in documents() {
        for field in fields(&Flow::new(doc.clone())) {
            let Some(word) = field.proposed else { continue };
            if field.choices.iter().any(|choice| choice.word == word && !choice.sends) {
                continue;
            }
            let (mut next, mut clicked) = (Flow::new(doc.clone()), Flow::new(doc.clone()));
            if next.accept(&field.id).is_err() {
                // A version of the movie needs its name first.
                assert_eq!(word, "cut", "{name}: {}", field.id);
                continue;
            }
            // Numbers that no word can write stand as they are shown.
            if clicked.answer(&field.id, &word, By::User).is_err() {
                continue;
            }
            assert_eq!(next.given(&field.id), Some(&Given { word: word.clone(), by: By::Proposal }), "{name}");
            let (Ok(next), Ok(clicked)) = (next.approval(), clicked.approval()) else { continue };
            let id = &field.id;
            // Two words change something also where they are what stands, and only as the user's (KP3-E1); a movie
            // that is the job's own is sent only then, too.
            let says_more = doc.titles.iter().flat_map(|title| &title.items).any(|item| {
                item.id == *id && !crate::review_doc::stands_as(item, &word) && item.stands == word
            });
            if !says_more && field.id != IDENTITY_ID {
                // A click on what stands holds the track as it stands, and Next does not (RP-E82).
                let new = |payload: &Value| -> Overrides {
                    let given = payload.get("overrides").map(|given| overrides_from_value(given).unwrap());
                    Overrides { stays: Stays::default(), ..given.unwrap_or_default() }
                };
                assert_eq!(new(&next), new(&clicked), "{name}: {id}");
                assert!(next.pointer("/overrides/stays").is_none(), "{name}: {id}");
            }
            assert!(!named_in(&next).contains_key(id), "{name}: {id}");
            assert_eq!(named_in(&clicked).get(id), Some(&word), "{name}: {id}");
            proposals += 1;
        }
    }
    assert!(proposals > 60, "{proposals}");
}

/// Next gives what is proposed and nothing else: another word would be kept as an answer, and what stands be sent.
#[test]
fn only_the_proposal_counts_as_passed() {
    let doc = || subtitles_asked(true);
    let proposal = |id: &str| proposed(&Flow::new(doc()), id).unwrap();
    for (id, word) in [(SUB_9, "sdh"), (AUDIO_8, "drop"), (IDENTITY_ID, "movie 2"), (FIRST_TITLE, NOT_WANTED)] {
        let mut flow = Flow::new(doc());
        assert_eq!(refused(flow.answer(id, word, By::Proposal)), (RefusalCode::NotAChoice, at(id)), "{id}={word}");
        assert!(flow.given.is_empty(), "{id}");
        // The proposal itself is taken as `accept` takes it.
        let mut passed = Flow::new(doc());
        passed.accept(id).unwrap();
        flow.answer(id, &proposal(id), By::Proposal).unwrap();
        assert_eq!(flow.given, passed.given, "{id}");
    }
    // So is a track that stands first while another one plays first: it is first again without that answer.
    let mut flow = Flow::new(doc());
    click(&mut flow, AUDIO_8, DEFAULT);
    flow.answer(AUDIO_1, KEEP, By::Proposal).unwrap();
    flow.take_back(AUDIO_8);
    assert_eq!(field(&flow, AUDIO_1).given.unwrap().word, DEFAULT);
    // Where nothing is proposed there is nothing to pass.
    let mut flow = Flow::new(file_in_the_way());
    assert_eq!(refused(flow.answer(FILE, "replace", By::Proposal)), (RefusalCode::NotAChoice, at(FILE)));
}

#[test]
fn keep_it_as_it_is_sends_nothing() {
    let commentary = choices::sound_id(2);
    let nothing = Flow::new(special_sound()).approval().unwrap();
    for by in [By::User, By::Proposal] {
        let mut flow = Flow::new(special_sound());
        flow.answer(&commentary, AS_IT_IS, by).unwrap();
        assert_eq!(flow.approval().unwrap(), nothing);
    }
    // The word "keep" is another answer there: the track is then the movie's own sound.
    let mut flow = Flow::new(special_sound());
    click(&mut flow, &commentary, KEEP);
    assert!(matches!(overrides(&flow).audio.as_slice(), [only] if only.stream == 2));
    // A track that is no such one has nothing to stay.
    assert_eq!(refused(flow.answer(&choices::sound_id(1), AS_IT_IS, By::User)).0, RefusalCode::NotAChoice);
}

#[test]
fn only_one_track_plays_first() {
    let mut flow = Flow::new(subtitles_asked(true));
    assert_eq!(proposed(&flow, AUDIO_1).as_deref(), Some(DEFAULT));
    click(&mut flow, AUDIO_8, DEFAULT);
    // The one that stood there is kept behind it.
    assert_eq!(proposed(&flow, AUDIO_1).as_deref(), Some(KEEP));
    flow.accept(AUDIO_1).unwrap();
    assert_eq!(field(&flow, AUDIO_1).given, Some(Given { word: KEEP.to_string(), by: By::Proposal }));
    let first = |flow: &Flow| -> Vec<u32> {
        let plays = |action: &AudioOverride| matches!(action, AudioOverride::Keep { default: true, .. });
        overrides(flow).audio.iter().filter(|entry| plays(&entry.action)).map(|entry| entry.stream).collect()
    };
    assert_eq!(first(&flow), [8]);
    // Given back to the first one, the other stays kept.
    click(&mut flow, AUDIO_1, DEFAULT);
    assert_eq!(flow.given(AUDIO_8).unwrap().word, KEEP);
    assert_eq!(first(&flow), Vec::<u32>::new());
}

/// RF-E26: a program at a terminal gives each word as it was typed, so a second track that plays first does not take
/// that from the one before it, and the engine refuses the two.
#[test]
fn typed_words_change_no_other_answer() {
    let words = |words: &[(&str, &str)]| -> Vec<(String, String)> {
        words.iter().map(|(id, word)| (id.to_string(), word.to_string())).collect()
    };
    let (one, two) = (choices::sound_id(1), choices::sound_id(2));
    let both = words(&[(&one, DEFAULT), (&two, DEFAULT)]);
    let mut in_one = Flow::new(two_sounds());
    in_one.answer_typed(&both).unwrap();
    let mut one_by_one = Flow::new(two_sounds());
    both.iter().for_each(|(id, word)| one_by_one.keep_typed(id, word));
    let mut on_the_page = Flow::new(two_sounds());
    both.iter().for_each(|(id, word)| click(&mut on_the_page, id, word));
    let first = |flow: &Flow| flow.answers().unwrap().named.values().filter(|word| *word == DEFAULT).count();
    assert_eq!((first(&in_one), first(&one_by_one), first(&on_the_page)), (2, 2, 1));

    // One word that is no answer refuses them all, in the engine's words. So does one that only a `Flow` has.
    let rows = [
        (subtitles_asked(true), (SUB_9, "loud"), RefusalCode::NotAChoice),
        (subtitles_asked(true), ("t00-00801 sub 99", "sdh"), RefusalCode::NotOnSheet),
        (file_in_the_way(), (FILE, KEEP_OLD), RefusalCode::NotAChoice),
        (damaged(), (DAMAGE_ID, DELETE), RefusalCode::NotOnSheet),
    ];
    for (doc, wrong, code) in rows {
        let mut flow = Flow::new(doc);
        let given = words(&[(IDENTITY_ID, "movie 2"), wrong]);
        assert_eq!(refused(flow.answer_typed(&given)), (code, at(wrong.0)));
        assert!(flow.given.is_empty(), "{wrong:?}");
    }
    // A word that is kept without a look at it is refused with the answers.
    let mut flow = Flow::new(subtitles_asked(true));
    flow.keep_typed(SUB_9, "loud");
    assert_eq!(refused(flow.answers()), (RefusalCode::NotAChoice, at(SUB_9)));
    // One that has another form is kept in the one that the rules here know.
    let mut flow = Flow::new(a_group());
    flow.keep_typed("t00-00001 episode", " N ");
    assert_eq!(flow.given("t00-00001 episode"), Some(&Given { word: NOT_WANTED.to_string(), by: By::User }));
}

/// The list can propose another show than the job's own, which is then left as it is.
#[test]
fn the_jobs_own_show_can_be_passed_where_the_list_proposes_another() {
    let doc = with_a_list(whole_show(true, show::Given::default()));
    let own = identity_word(doc.identity.tmdb.unwrap());
    let mut flow = Flow::new(doc);
    assert_eq!(flow.proposed_identity(), Some(format!("tv {LAST_FILED}")));
    flow.answer(IDENTITY_ID, &own, By::Proposal).unwrap();
    assert_eq!(flow.given(IDENTITY_ID), Some(&Given { word: own.clone(), by: By::Proposal }));
    assert_eq!(flow.sent().first(), Some(&(IDENTITY_ID.to_string(), Given { word: own, by: By::Proposal })));
    // The movie that it is not cannot be passed.
    let mut flow = Flow::new(too_short(true));
    click(&mut flow, WHOLE_ID, ANOTHER_MOVIE);
    let own = identity_word(flow.doc.identity.tmdb.unwrap());
    assert_eq!(refused(flow.answer(IDENTITY_ID, &own, By::Proposal)).0, RefusalCode::NotAChoice);
}

/// What a program keeps as typed forgets the same as what is answered on the page: what was said of the other show,
/// and the numbers that were only proposed for it.
#[test]
fn typed_words_forget_what_was_said_of_another_show() {
    let another = ("tv 7", vec![(IDENTITY_ID.to_string(), "tv 7".to_string())]);
    let ways: [&dyn Fn(&mut Flow); 3] = [
        &|flow| click(flow, IDENTITY_ID, another.0),
        &|flow| flow.keep_typed(IDENTITY_ID, another.0),
        &|flow| flow.answer_typed(&another.1).unwrap(),
    ];
    let (disc, record) = show::three();
    for (at, say) in ways.iter().enumerate() {
        // The copy is not deleted for a show that nobody confirmed.
        let mut flow = Flow::new(copied_as_a_movie());
        click(&mut flow, IDENTITY_ID, &format!("tv {}", show::SHOW));
        click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
        say(&mut flow);
        assert_eq!((flow.given(COPIED_ID), flow.remembers(), flow.deletes()), (None, None, false), "way {at}");
        let mut flow = Flow::new(show::sheet(&record, &disc, &show::Given::default()));
        flow.accept(SEASON_ID).unwrap();
        flow.accept(FIRST_ID).unwrap();
        assert!(flow.given(SEASON_ID).is_some() && flow.given(FIRST_ID).is_some());
        say(&mut flow);
        assert_eq!((flow.given(SEASON_ID), flow.given(FIRST_ID)), (None, None), "way {at}");
    }
    // Another season takes back the first episode that was proposed in the old one.
    let mut flow = Flow::new(show::sheet(&record, &disc, &show::Given::default()));
    flow.accept(FIRST_ID).unwrap();
    flow.keep_typed(SEASON_ID, "4");
    assert_eq!(flow.given(FIRST_ID), None);
    // The answer about damage is kept with the video that it is about.
    let mut flow = Flow::new(damaged());
    flow.keep_typed(DAMAGE_ID, USE);
    assert_eq!(flow.given(DAMAGE_ID), Some(&Given { word: USE.to_string(), by: By::User }));
}

/// Two ways back to the first movie, show or season: the answer taken back, or the first one picked again. Both leave
/// the same answers, so what was only proposed for the other one is gone in both.
#[test]
fn two_ways_back_leave_the_same_answers() {
    let but = |flow: &Flow, field: &str| {
        let mut given = flow.given.clone();
        given.remove(field);
        given
    };
    let both_ways = |flow: &Flow, field: &str, first: &str| {
        let (mut taken_back, mut picked) = (flow.clone(), flow.clone());
        taken_back.take_back(field);
        click(&mut picked, field, first);
        (but(&taken_back, field), but(&picked, field))
    };
    let (disc, record) = show::three();
    let own = show::sheet(&record, &disc, &show::Given::default());
    let sheet = |with: ReviewWith| {
        let tmdb = TmdbRecord { identity: with.identity.unwrap(), ..show::show_record(with.season.unwrap_or(3)) };
        show::sheet(&record, &disc, &show::Given { with, tmdb: Some(tmdb), ..show::Given::default() })
    };
    // Another show, whose season and first episode are passed on its own sheet.
    let mut flow = Flow::new(own.clone());
    click(&mut flow, IDENTITY_ID, "tv 7");
    flow.renew(sheet(flow.wants().unwrap()));
    flow.accept(SEASON_ID).unwrap();
    flow.accept(FIRST_ID).unwrap();
    assert!(flow.given(SEASON_ID).is_some() && flow.given(FIRST_ID).is_some());
    let first = identity_word(show::show_identity());
    let (taken_back, picked) = both_ways(&flow, IDENTITY_ID, &first);
    assert_eq!((&taken_back, taken_back.len()), (&picked, 0));
    flow.take_back(IDENTITY_ID);
    let with = ReviewWith { identity: Some(show::show_identity()), ..ReviewWith::default() };
    assert_eq!(flow.wants(), Some(with), "the first show's own numbers");
    // Another season, whose first episode is passed. What the user typed stays (RF-E25).
    for typed in [false, true] {
        let mut flow = Flow::new(own.clone());
        click(&mut flow, SEASON_ID, "4");
        flow.renew(sheet(flow.wants().unwrap()));
        if typed { click(&mut flow, FIRST_ID, "1") } else { flow.accept(FIRST_ID).unwrap() }
        let (taken_back, picked) = both_ways(&flow, SEASON_ID, "3");
        assert_eq!((&taken_back, taken_back.contains_key(FIRST_ID)), (&picked, typed));
    }
    for (name, doc) in documents() {
        let mut firsts: Vec<(&str, String, Vec<String>)> = Vec::new();
        if let Some(own) = doc.identity.tmdb {
            let others = ["movie 900009", "tv 900009"].map(str::to_string);
            firsts.push((IDENTITY_ID, identity_word(own), others.to_vec()));
        }
        if let Some(own) = doc.show.as_ref().and_then(|show| show.season) {
            firsts.push((SEASON_ID, own.to_string(), vec![(own + 1).to_string()]));
        }
        for (field, first, others) in firsts {
            for other in others {
                let mut flow = Flow::new(doc.clone());
                click(&mut flow, field, &other);
                next(&mut flow);
                let (taken_back, picked) = both_ways(&flow, field, &first);
                assert_eq!(taken_back, picked, "{name}: {field}={other}, then {first}");
            }
        }
    }
}

/// The movie that was picked after "It is another movie" goes with that answer, and with it what was said of the titles
/// that were not copied.
#[test]
fn what_was_said_of_the_other_movie_goes_with_it() {
    let mut doc = too_short(false);
    doc.not_ripped = 1;
    let ways: [&dyn Fn(&mut Flow); 2] =
        [&|flow| click(flow, WHOLE_ID, USE), &|flow| flow.take_back(WHOLE_ID)];
    for (at, back) in ways.iter().enumerate() {
        let mut flow = Flow::new(doc.clone());
        click(&mut flow, WHOLE_ID, ANOTHER_MOVIE);
        click(&mut flow, IDENTITY_ID, "movie 2");
        click(&mut flow, COPIED_ID, GO_ON);
        back(&mut flow);
        assert_eq!((flow.given(IDENTITY_ID), flow.given(COPIED_ID)), (None, None), "way {at}");
    }
}

/// What the request says, each with who gave it: a group's answer for each title that is kept, and what stands beside
/// it. The words that only a `Flow` has are not among it.
#[test]
fn what_is_sent_can_be_listed() {
    let mut flow = Flow::new(a_group());
    let keys = flow.questions().pop().unwrap().titles;
    click(&mut flow, &format!("{} sub 3", keys[0]), "sdh");
    click(&mut flow, &format!("{} episode", keys[0]), NOT_WANTED);
    let given = |word: &str, by: By| Given { word: word.to_string(), by };
    let mut expected = vec![(format!("{} episode", keys[0]), given(NOT_WANTED, By::User))];
    for key in &keys[1..] {
        expected.push((format!("{key} sub 2"), given("regular", By::Proposal)));
        expected.push((format!("{key} sub 3"), given("sdh", By::User)));
    }
    assert_eq!(flow.sent(), expected);

    let mut flow = Flow::new(file_in_the_way());
    click(&mut flow, FILE, KEEP_OLD);
    assert!(flow.sent().iter().all(|(id, _)| id != FILE));
}

/// The sheet only suggests to leave this title out, so it can still be kept: a track that the user names in one command
/// is sent, or the answer would be lost without a word. Once the title is answered as left out, it is not.
#[test]
fn a_track_of_a_title_that_is_only_suggested_to_leave_out_is_sent() {
    let mut doc = a_group();
    let line = doc.titles[0].episode.as_mut().unwrap();
    (line.episodes, line.fits, line.file) = (Vec::new(), None, None);
    line.left_out = Some(crate::plan::tv::LeftOut::Picture);
    let (title, key) = (doc.titles[0].scan_title, doc.titles[0].key.clone());
    let mut flow = Flow::new(doc);
    assert_eq!(proposed(&flow, &format!("{key} episode")).as_deref(), Some(NOT_WANTED));
    flow.keep_typed(&format!("{key} sub 3"), "drop");
    let of_the_title = |flow: &Flow| {
        let subtitles = flow.answers().unwrap().overrides.subtitles;
        subtitles.into_iter().filter(|entry| entry.title == title).map(|entry| entry.action).collect::<Vec<_>>()
    };
    assert_eq!(of_the_title(&flow), [SubtitleOverride::Drop]);
    assert!(flow.sent().iter().any(|(id, given)| *id == format!("{key} sub 3") && given.word == "drop"));
    next(&mut flow);
    assert_eq!(of_the_title(&flow), []);
}

// ---- What an answer does to another question ----

#[test]
fn a_video_left_out_takes_its_questions_with_it() {
    let mut flow = Flow::new(two_versions());
    let collision = QuestionId::Collision(KEY.to_string());
    assert!(asked(&flow).contains(&collision));
    let track = |key: &str| asked(&flow).iter().any(|id| matches!(id, QuestionId::Subtitles(of) if of == key));
    assert!(!track(KEY) && !track(RIVAL), "neither is asked about without a reason");
    // Titles are asked about on this sheet only with `all`; the answer is taken all the same.
    click(&mut flow, FIRST_TITLE, NOT_WANTED);
    assert!(!asked(&flow).contains(&collision));
    assert_eq!(flow.missing(), []);

    let mut flow = Flow::new(everything(true));
    click(&mut flow, SUB_9, "sdh");
    click(&mut flow, FIRST_TITLE, NOT_WANTED);
    assert_eq!(asked(&flow), [QuestionId::Identity, QuestionId::Folder, QuestionId::Titles]);
    // Taken again, its answers are there.
    click(&mut flow, FIRST_TITLE, "feature");
    assert_eq!(field(&flow, SUB_9).given.unwrap().word, "sdh");

    // The answers of a title that is left out are not sent.
    let mut flow = Flow::new(a_group());
    let keys = flow.questions().pop().unwrap().titles;
    click(&mut flow, &format!("{} sub 3", keys[0]), "sdh");
    next(&mut flow);
    click(&mut flow, &format!("{} episode", keys[2]), "n");
    assert_eq!(flow.questions().pop().unwrap().titles, keys[..2]);
    let sdh = Some(SubtitleRole::Sdh);
    assert_eq!(subtitles_in(&overrides(&flow)), [(0, 3, sdh), (1, 3, sdh)]);
}

#[test]
fn a_group_keeps_its_answer_without_its_first_episode() {
    let six: Vec<&[u32]> = vec![&[2, 3]; 6];
    let mut flow = Flow::new(group_of(&six, show::Given::default()));
    let group = flow.questions().pop().unwrap();
    assert_eq!((group.titles.len(), group.fields.len()), (6, 2));
    let (id, track) = (group.id.clone(), group.fields[1].id.clone());
    click(&mut flow, &track, "sdh");
    next(&mut flow);
    click(&mut flow, &format!("{} episode", group.titles[0]), NOT_WANTED);
    let left = question(&flow, &id);
    assert_eq!(left.titles, group.titles[1..]);
    assert_eq!(left.fields[1].given, Some(Given { word: "sdh".to_string(), by: By::User }));
    let sdh = Some(SubtitleRole::Sdh);
    assert_eq!(subtitles_in(&overrides(&flow)), [1, 2, 3, 4, 5].map(|title| (title, 3, sdh)));
    let named = named(&flow);
    let of_the_user: Vec<&String> = named.keys().filter(|id| id.contains(" sub ")).collect();
    assert_eq!(of_the_user.len(), 5, "{named:?}");
}

#[test]
fn one_by_one_makes_a_question_of_each_and_keeps_the_answers() {
    let mut flow = Flow::new(a_group());
    let group = flow.questions().pop().unwrap();
    let track = |key: &str| format!("{key} sub 3");
    click(&mut flow, &track(&group.titles[0]), "sdh");
    let of = |flow: &Flow| overrides(flow).subtitles;
    let mut as_one = flow.clone();
    next(&mut as_one);
    flow.one_by_one(&group.id);
    let each: Vec<QuestionId> = group.titles.iter().map(|key| QuestionId::Subtitles(key.clone())).collect();
    assert_eq!(asked(&flow)[1..], each);
    for key in &group.titles {
        assert_eq!(field(&flow, &track(key)).given.unwrap().word, "sdh");
        assert_eq!(question(&flow, &QuestionId::Subtitles(key.clone())).titles, [key.as_str()]);
    }
    next(&mut flow);
    assert_eq!(of(&flow), of(&as_one));
    // From here each has its own, and one that has none does not get the first one's (`expand_groups`).
    click(&mut flow, &track(&group.titles[1]), "drop");
    flow.take_back(&track(&group.titles[2]));
    let sdh = Some(SubtitleRole::Sdh);
    assert_eq!(subtitles_in(&overrides(&flow)), [(0, 3, sdh), (1, 3, None)]);
}

/// A file in the way counts until its video goes to another place, and is asked about again when it comes back.
fn goes_and_comes_back(name: &str, doc: ReviewDoc, id: &str, gone: impl Fn(&mut Flow), back: impl Fn(&mut Flow)) {
    let key = id.split(' ').next().unwrap().to_string();
    let asks = |flow: &Flow| asked(flow).contains(&QuestionId::Collision(key.clone()));
    let is_missing = |flow: &Flow| flow.missing().contains(&Missing::FileInTheWay(key.clone()));
    let mut flow = Flow::new(doc);
    assert!(asks(&flow) && is_missing(&flow), "{name}");
    click(&mut flow, id, "replace");
    assert!(asks(&flow) && !is_missing(&flow), "{name}");
    gone(&mut flow);
    assert!(!asks(&flow) && !is_missing(&flow), "{name}");
    let answers = flow.answers().unwrap_or_else(|refused| panic!("{name}: {refused:?}"));
    assert_eq!(answers.overrides.collision, [], "{name}");
    assert!(!answers.named.contains_key(id), "{name}");
    back(&mut flow);
    assert!(asks(&flow) && is_missing(&flow), "{name}");
    assert_eq!(field(&flow, id).given, None, "{name}");
}

#[test]
fn a_file_in_the_way_is_no_question_once_its_video_goes_elsewhere() {
    let episode = |number: u32| format!("t{number:02}-{:05} episode", number + 1);
    let second_file = format!("{} collision", episode(1).trim_end_matches(" episode"));
    let answer = |field: &str, word: &str| {
        let (field, word) = (field.to_string(), word.to_string());
        move |flow: &mut Flow| click(flow, &field, &word)
    };
    let take_back = |field: &str| {
        let field = field.to_string();
        move |flow: &mut Flow| flow.take_back(&field)
    };
    let identity = || (answer(IDENTITY_ID, "movie 2"), answer(IDENTITY_ID, "movie 1"));
    goes_and_comes_back("another movie", file_in_the_way(), FILE, identity().0, identity().1);
    goes_and_comes_back("a show", file_in_the_way(), FILE, answer(IDENTITY_ID, "tv 1"), take_back(IDENTITY_ID));
    let folder = folder_and_file(&folders::asked_with(&[folders::BY_HAND]));
    goes_and_comes_back("another folder", folder, FILE, answer(FOLDER_ID, "1"), answer(FOLDER_ID, "new"));
    let version = (answer(FIRST_TITLE, "cut Extended Cut"), answer(FIRST_TITLE, "feature"));
    goes_and_comes_back("a version's name", two_versions(), FILE, version.0, version.1);
    let left_out = (answer(FIRST_TITLE, NOT_WANTED), take_back(FIRST_TITLE));
    goes_and_comes_back("left out", two_versions(), FILE, left_out.0, left_out.1);
    // Beside a season the other titles are answered too, so that nothing is left to refuse.
    let suggested = || {
        let mut flow = Flow::new(episodes_sheet(true, ReviewWith::default()));
        next(&mut flow);
        flow
    };
    assert!(asked(&suggested()).contains(&QuestionId::Collision("t01-00002".to_string())));
    let doc = || episodes_sheet(true, ReviewWith::default());
    let rows = |flow: &mut Flow| [0, 2].iter().for_each(|number| flow.accept(&episode(*number)).unwrap());
    let to_season = |flow: &mut Flow| {
        rows(flow);
        click(flow, SEASON_ID, "2");
        click(flow, &episode(1), "2");
    };
    goes_and_comes_back("another season", doc(), &second_file, to_season, answer(SEASON_ID, "3"));
    let to_number = |flow: &mut Flow| {
        rows(flow);
        click(flow, &episode(1), "12");
    };
    goes_and_comes_back("another number", doc(), &second_file, to_number, answer(&episode(1), "2"));
    let (gone, back) = (answer(&episode(1), "s2e2"), answer(&episode(1), "s3e2"));
    let stands = episodes_sheet(false, ReviewWith::default());
    goes_and_comes_back("a season of its own", stands, &second_file, gone, back);

    // A number that stands keeps its season, whatever season is named.
    let mut flow = Flow::new(episodes_sheet(false, ReviewWith::default()));
    click(&mut flow, SEASON_ID, "2");
    assert!(asked(&flow).contains(&QuestionId::Collision("t01-00002".to_string())));
}

#[test]
fn a_new_first_episode_moves_a_suggested_number_away_from_the_file() {
    let file = QuestionId::Collision("t01-00002".to_string());
    let mut flow = Flow::new(episodes_sheet(true, ReviewWith::default()));
    click(&mut flow, "t01-00002 collision", "replace");
    click(&mut flow, FIRST_ID, "7");
    let with = flow.wants().unwrap();
    assert_eq!(with.first, Some(7));
    let sheet = episodes_sheet(true, with);
    // The sheet still has the old number's path there, and its question.
    assert!(sheet.titles[1].items.iter().any(|item| item.kind == ItemKind::Collision));
    assert_eq!(sheet.titles[1].episode.as_ref().unwrap().episodes, [8]);
    flow.renew(sheet);
    assert!(!asked(&flow).contains(&file));
    assert!(!flow.missing().contains(&Missing::FileInTheWay("t01-00002".to_string())));
    next(&mut flow);
    assert_eq!(overrides(&flow).collision, []);
    // Without the answer the sheet is wanted as it was, and asks again.
    flow.take_back(FIRST_ID);
    let with = flow.wants().unwrap();
    assert_eq!(with.first, None);
    flow.renew(episodes_sheet(true, with));
    assert!(asked(&flow).contains(&file));
    assert_eq!(field(&flow, "t01-00002 collision").given, None);
}

#[test]
fn the_old_one_leaves_out_one_video_or_deletes_the_copy() {
    // Another version is kept: this one is left out, which is the user's word.
    let mut flow = Flow::new(two_versions());
    click(&mut flow, FILE, KEEP_OLD);
    assert!(!flow.deletes());
    assert_eq!(flow.missing(), []);
    let sent = overrides(&flow);
    let cut = TitleRole::Cut { edition: "Made Up Cut".to_string() };
    assert_eq!(sent.titles, [role(2, TitleRole::Ignored), role(5, cut)]);
    assert_eq!(sent.collision, []);
    assert_eq!(named(&flow), BTreeMap::from([(FIRST_TITLE.to_string(), NOT_WANTED.to_string())]));
    // The question stays, so that it can be answered again.
    assert_eq!(field(&flow, FILE).given.unwrap().word, KEEP_OLD);
    click(&mut flow, FILE, "keep_both");
    assert_eq!(overrides(&flow).collision[0].action, Collision::KeepBoth);

    // Of a show's titles the same.
    let mut flow = Flow::new(episodes_sheet(false, ReviewWith::default()));
    click(&mut flow, "t01-00002 collision", KEEP_OLD);
    let wanted = [role(0, episodes(3, &[1])), role(1, TitleRole::Ignored), role(2, episodes(3, &[3]))];
    assert_eq!((flow.deletes(), overrides(&flow).titles.as_slice()), (false, &wanted[..]));

    // Nothing else is kept: the copy is deleted, and nothing can be approved.
    let mut flow = Flow::new(file_in_the_way());
    click(&mut flow, FILE, KEEP_OLD);
    assert!(flow.deletes());
    assert_eq!(refused(flow.approval()).0, RefusalCode::NothingKept);
    assert_eq!(flow.discard(), json!({"job": "job-1"}));
    let mut flow = Flow::new(two_versions());
    click(&mut flow, FILE, KEEP_OLD);
    click(&mut flow, SECOND_ID, NOT_WANTED);
    assert!(flow.deletes());
}

/// The user's later word at the same video wins: a video that is kept after all does not give way to the old file, and
/// what becomes of the two is open again. Next says nothing new there, so it takes nothing back.
#[test]
fn a_video_that_is_kept_after_all_takes_the_old_one_back() {
    let two = || versions(&[ReviewReason::TitleAmbiguous], &there(FINAL), [&[], &[]]);
    let episodes = || episodes_sheet(true, ReviewWith::default());
    for (doc, key, row, word) in [
        (two(), KEY, FIRST_TITLE, "feature"),
        (everything(true), KEY, FIRST_TITLE, "feature"),
        (episodes(), "t01-00002", "t01-00002 episode", "2"),
    ] {
        let file = format!("{key} collision");
        let mut flow = Flow::new(doc);
        click(&mut flow, &file, KEEP_OLD);
        flow.accept(row).unwrap();
        assert!(flow.given(&file).is_some() && flow.is_left(key), "{key}: Next");
        click(&mut flow, row, word);
        assert_eq!((flow.given(&file), flow.is_left(key), flow.deletes()), (None, false, false), "{key}");
        assert!(flow.missing().contains(&Missing::FileInTheWay(key.to_string())), "{key}");
        // The last word is about the file again.
        click(&mut flow, &file, KEEP_OLD);
        assert!(flow.is_left(key), "{key}");
    }
    // An answer at another video says nothing of this one.
    let mut flow = Flow::new(two());
    click(&mut flow, FILE, KEEP_OLD);
    click(&mut flow, SECOND_ID, "cut Extended Cut");
    assert!(flow.is_left(KEY) && !flow.is_left(RIVAL));
}

#[test]
fn a_copy_is_deleted_and_the_show_remembered() {
    let mut flow = Flow::new(copied_as_a_movie());
    let asks = question(&flow, &QuestionId::Identity);
    assert!(asks.open);
    assert!(asks.facts.iter().any(|fact| matches!(fact, Fact::NotCopied { count: 3, .. })), "{:?}", asks.facts);
    let copied = field(&flow, COPIED_ID);
    assert_eq!(does(&copied), [Does::GoOn, Does::DeleteAndRemember]);
    assert_eq!((copied.proposed.as_deref(), copied.must_choose), (Some(GO_ON), false));
    click(&mut flow, IDENTITY_ID, &format!("tv {}", show::SHOW));
    assert_eq!(flow.remembers(), None);
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    assert!(flow.deletes());
    assert_eq!(flow.remembers(), Some(show::show_identity()));
    let wanted = json!({"job": "job-1", "remember": {"kind": "tv", "id": show::SHOW}});
    assert_eq!(flow.discard(), wanted);
    // It was said of this show: with another one it is asked again.
    click(&mut flow, IDENTITY_ID, "tv 7");
    assert_eq!((flow.given(COPIED_ID), flow.remembers(), flow.deletes()), (None, None, false));
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    click(&mut flow, IDENTITY_ID, "tv 7");
    assert_eq!(flow.remembers().map(|identity| identity.id), Some(7), "the same show again is no other one");
    flow.take_back(IDENTITY_ID);
    assert_eq!((flow.given(COPIED_ID), flow.deletes()), (None, false));
    // A movie has the same two answers where a longer title was not copied, and remembering the movie gets at it.
    let doc = too_short_and_left_behind();
    assert_eq!(doc.not_ripped, 1);
    let mut flow = Flow::new(doc);
    assert_eq!(asked(&flow)[0], QuestionId::Identity);
    let facts = question(&flow, &QuestionId::Identity).facts;
    assert!(facts.iter().any(|fact| matches!(fact, Fact::NotCopied { count: 1, .. })), "{facts:?}");
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    assert_eq!(flow.remembers(), Some(TmdbIdentity { kind: TmdbKind::Movie, id: 1 }));
    // Without an answer to which one it is, the one that is shown as chosen is remembered: the list's where the sheet
    // asks, else the job's own. It counts as passed, and another one that is picked later takes the deletion back.
    let closed = with_a_list(too_short_and_left_behind());
    let mut open = closed.clone();
    open.points.push(movie::identity_sheet(&movie::film_disc()).points.remove(0));
    for (doc, wanted) in [(open, format!("tv {LAST_FILED}")), (closed, "movie 1".to_string())] {
        let mut flow = Flow::new(doc);
        assert_eq!(proposed(&flow, IDENTITY_ID), Some(wanted.clone()));
        click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
        assert_eq!(flow.remembers().map(identity_word), Some(wanted.clone()));
        assert_eq!(flow.given(IDENTITY_ID), Some(&Given { word: wanted, by: By::Proposal }));
        assert!(flow.deletes());
        click(&mut flow, IDENTITY_ID, "movie 7");
        assert_eq!((flow.given(COPIED_ID), flow.deletes()), (None, false));
    }
    // A damaged copy is deleted without anything to remember.
    let mut flow = Flow::new(damaged());
    assert_eq!(does(&field(&flow, DAMAGE_ID)), [Does::UseAnyway, Does::DeleteCopy]);
    click(&mut flow, DAMAGE_ID, DELETE);
    assert_eq!((flow.deletes(), flow.remembers()), (true, None));
    click(&mut flow, DAMAGE_ID, USE);
    assert_eq!((flow.deletes(), flow.approval().unwrap()), (false, json!({"job": "job-1", "action": "approve"})));
}

/// The sheet of a movie that was picked for a show's disc, with a longer video that was not copied. `asks`: the job
/// also asks which movie or show it is, and its list proposes a show.
fn a_movie_not_copied(asks: bool) -> ReviewDoc {
    let found = documents().into_iter().find(|(name, _)| *name == "a movie of a show's plan, which was not copied");
    let doc = found.unwrap().1;
    if !asks {
        return doc;
    }
    let mut doc = with_a_list(doc);
    doc.points.push(movie::identity_sheet(&movie::film_disc()).points.remove(0));
    doc
}

/// "Delete this copy and remember the movie" or "… the show": the one that is remembered is the one that is shown as
/// chosen, whatever the answer to that question is.
#[test]
fn the_copy_is_remembered_as_what_the_words_name() {
    let holds = |flow: &Flow, wanted: TmdbIdentity, case: &str| {
        assert_eq!((flow.remembers(), flow.shown_identity()), (Some(wanted), Some(wanted)), "{case}");
        let copied = field(flow, COPIED_ID);
        let choice = copied.choices.iter().find(|choice| choice.does == Does::DeleteAndRemember).unwrap();
        let what = if wanted.kind == TmdbKind::Tv { "show" } else { "movie" };
        let said = crate::review_words::choice(flow, &copied, choice).head;
        assert_eq!(said, format!("Delete this copy and remember the {what}."), "{case}");
        let kind = if wanted.kind == TmdbKind::Tv { "tv" } else { "movie" };
        assert_eq!(flow.discard()["remember"], json!({"kind": kind, "id": wanted.id}), "{case}");
    };
    let listed = TmdbIdentity { kind: TmdbKind::Tv, id: LAST_FILED };
    let picked = TmdbIdentity { kind: TmdbKind::Tv, id: 7 };

    // The job's own, which nobody is asked about.
    let mut flow = Flow::new(a_movie_not_copied(false));
    let own = flow.shown_identity().unwrap();
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    holds(&flow, own, "the job's own");

    // The list's proposal: passed with the deletion, and also once that answer is taken back, since it is shown as
    // chosen still.
    let mut flow = Flow::new(a_movie_not_copied(true));
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    holds(&flow, listed, "the list's");
    flow.take_back(IDENTITY_ID);
    assert_eq!(flow.given(IDENTITY_ID), None);
    holds(&flow, listed, "the list's, without an answer");

    // An answer.
    for asks in [false, true] {
        let mut flow = Flow::new(a_movie_not_copied(asks));
        click(&mut flow, IDENTITY_ID, &identity_word(picked));
        click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
        holds(&flow, picked, "an answer");
    }
}

/// The deletion was said for the movie or show that its words named. It goes with that one, by whichever way another
/// one comes to be shown as chosen, and it stays while the same one is shown.
#[test]
fn delete_and_remember_goes_with_the_movie_it_named() {
    let own = |doc: &ReviewDoc| identity_word(doc.identity.tmdb.unwrap());
    let listed = format!("tv {LAST_FILED}");
    let deletes = |flow: &Flow| flow.given(COPIED_ID).map(|given| given.word.as_str()) == Some(DELETE_AND_REMEMBER);

    // Another one is answered; the same one again is no other one.
    let mut flow = Flow::new(a_movie_not_copied(true));
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    click(&mut flow, IDENTITY_ID, &listed);
    assert!(deletes(&flow), "the one that the list proposed");
    click(&mut flow, IDENTITY_ID, "tv 7");
    assert_eq!((flow.given(COPIED_ID), flow.deletes()), (None, false));

    // It is taken back: the list's proposal is shown again, and where the job does not ask, the job's own.
    let doc = a_movie_not_copied(true);
    let mut flow = Flow::new(doc.clone());
    click(&mut flow, IDENTITY_ID, &own(&doc));
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    flow.take_back(IDENTITY_ID);
    assert_eq!((flow.given(COPIED_ID), flow.deletes()), (None, false), "the list's is shown now");
    let doc = a_movie_not_copied(false);
    let mut flow = Flow::new(doc.clone());
    click(&mut flow, IDENTITY_ID, &own(&doc));
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    flow.take_back(IDENTITY_ID);
    assert!(deletes(&flow), "the job's own is still shown");

    // Another sheet: the same one changes nothing, and neither does one that says more of the same movie. One that asks
    // which movie or show it is, and proposes another, does.
    let mut flow = Flow::new(doc.clone());
    click(&mut flow, COPIED_ID, DELETE_AND_REMEMBER);
    assert_eq!(flow.renew(doc).dropped, Vec::<String>::new());
    assert!(deletes(&flow), "the same sheet");
    let renewed = flow.renew(a_movie_not_copied(true));
    assert!(renewed.dropped.iter().any(|field| field == COPIED_ID), "{:?}", renewed.dropped);
    assert_eq!((flow.given(COPIED_ID), flow.deletes()), (None, false), "the list's is shown now");
}

/// lazymkv would take the same short title again (`review_cuts::remembering_helps`), so the copy is not deleted for it
/// (RF-E27). That a longer one was not copied is said all the same, and the short one has to be chosen.
#[test]
fn a_longer_video_that_would_not_be_copied_again_is_only_said() {
    let doc = too_short_and_not_copied();
    assert_eq!(doc.not_ripped, 0);
    let mut flow = Flow::new(doc);
    assert_eq!(asked(&flow), [QuestionId::Titles]);
    let refusal = refused(flow.answer(COPIED_ID, DELETE_AND_REMEMBER, By::User));
    assert_eq!(refusal, (RefusalCode::NotOnSheet, at(COPIED_ID)));
    assert!(field(&flow, FIRST_TITLE).must_choose);
    let longer = |fact: &Fact| matches!(fact, Fact::ShortMovie { long_enough, .. } if !long_enough.is_empty());
    let facts = question(&flow, &QuestionId::Titles).facts;
    assert!(facts.iter().any(longer), "{facts:?}");
}

/// The question about damage is one for all the videos that are kept, and its answer counts for those that it was given
/// for.
#[test]
fn a_yes_to_damage_counts_for_the_videos_it_was_given_for() {
    let (failed, errors) = ([ReviewReason::VerifyFailed], [ReviewReason::ReadErrors]);
    let doc = || two_damaged(&failed, &errors);
    let said = |flow: &Flow| flow.given(DAMAGE_ID).map(|given| given.word.clone());
    let word = |word: &str| Some(word.to_string());
    let about = |flow: &Flow| question(flow, &QuestionId::Damage).titles;
    for answer in [USE, DELETE] {
        let mut flow = Flow::new(doc());
        click(&mut flow, SECOND_ID, NOT_WANTED);
        assert_eq!(about(&flow), [KEY]);
        click(&mut flow, DAMAGE_ID, answer);
        // The other video is taken again: nobody was asked about its damage.
        flow.take_back(SECOND_ID);
        assert_eq!((about(&flow), said(&flow)), (vec![KEY.to_string(), RIVAL.to_string()], None), "{answer}");
        assert!(!flow.deletes());
        // One that goes away does not take the answer back, nor when it comes again.
        click(&mut flow, DAMAGE_ID, answer);
        click(&mut flow, SECOND_ID, NOT_WANTED);
        assert_eq!((about(&flow), said(&flow)), (vec![KEY.to_string()], word(answer)));
        flow.take_back(SECOND_ID);
        assert_eq!((about(&flow).len(), said(&flow)), (2, word(answer)));
    }
    // The answer does not move from one video to the other either.
    let mut flow = Flow::new(doc());
    click(&mut flow, SECOND_ID, NOT_WANTED);
    click(&mut flow, DAMAGE_ID, USE);
    click(&mut flow, FIRST_TITLE, NOT_WANTED);
    flow.take_back(SECOND_ID);
    assert_eq!((about(&flow), said(&flow)), (vec![RIVAL.to_string()], None));

    // A video can come back by itself, when it no longer goes to the path of the old file.
    let mut flow = Flow::new(versions(&[], &there(FINAL), [&failed, &errors]));
    click(&mut flow, FILE, KEEP_OLD);
    assert_eq!(about(&flow), [RIVAL]);
    click(&mut flow, DAMAGE_ID, USE);
    click(&mut flow, FIRST_TITLE, "cut Extended Cut");
    assert_eq!((about(&flow).len(), said(&flow)), (2, None));

    // The same with another sheet: less damage takes nothing back, more or other damage does.
    let renewed = |given: &ReviewDoc, next: ReviewDoc| {
        let mut flow = Flow::new(given.clone());
        click(&mut flow, DAMAGE_ID, USE);
        let renewed = flow.renew(next);
        (said(&flow), renewed.dropped, renewed.new)
    };
    let kept = (word(USE), vec![], vec![]);
    let gone = (None, vec![DAMAGE_ID.to_string()], vec![QuestionId::Damage]);
    assert_eq!(renewed(&doc(), doc()), kept);
    assert_eq!(renewed(&doc(), two_damaged(&failed, &[])), kept);
    assert_eq!(renewed(&two_damaged(&failed, &[]), doc()), gone);
    assert_eq!(renewed(&doc(), two_damaged(&errors, &errors)), gone);
    // Without any damage there is no question left to answer.
    assert_eq!(renewed(&doc(), two_damaged(&[], &[])), (None, gone.1, vec![]));
    // A video that is left out when the sheet comes keeps its answer.
    let mut flow = Flow::new(damaged());
    click(&mut flow, DAMAGE_ID, USE);
    click(&mut flow, FIRST_TITLE, NOT_WANTED);
    assert_eq!(flow.renew(damaged()).dropped, Vec::<String>::new());
    flow.take_back(FIRST_TITLE);
    assert_eq!(said(&flow), word(USE));
}

#[test]
fn a_short_movie_can_be_another_one() {
    let mut flow = Flow::new(too_short(false));
    assert_eq!(asked(&flow), [QuestionId::Titles]);
    assert_eq!(does(&field(&flow, WHOLE_ID)), [Does::UseAsItIs, Does::AnotherMovie]);
    click(&mut flow, WHOLE_ID, ANOTHER_MOVIE);
    // The question which movie it is comes with it, and nothing goes on without its answer.
    assert_eq!(asked(&flow), [QuestionId::Identity, QuestionId::Titles]);
    assert!(question(&flow, &QuestionId::Identity).open);
    assert_eq!(proposed(&flow, IDENTITY_ID), None);
    assert_eq!(flow.missing(), [Missing::Identity]);
    assert_eq!(refused(flow.approval()), (RefusalCode::NeedsAnAnswer, at(IDENTITY_ID)));
    click(&mut flow, IDENTITY_ID, "movie 2");
    assert_eq!((flow.missing(), flow.wants()), (vec![], Some(movie_id(2))));
    // Used as it is after all, it is the job's own movie again.
    click(&mut flow, WHOLE_ID, USE);
    assert_eq!((flow.wants(), asked(&flow)), (None, vec![QuestionId::Titles]));
    assert_eq!(flow.approval().unwrap(), json!({"job": "job-1", "action": "approve"}));
    // On the sheet of the other movie the question is used up, and no answer was dropped.
    click(&mut flow, WHOLE_ID, ANOTHER_MOVIE);
    click(&mut flow, IDENTITY_ID, "movie 2");
    let disc = movie::film_disc();
    let renewed = flow.renew(movie::built_for(&movie::only_short(&disc), &disc, movie_id(2), None));
    assert_eq!(renewed.dropped, Vec::<String>::new());
    assert!(!has(&flow, WHOLE_ID));
    assert!(!question(&flow, &QuestionId::Identity).open, "which movie it is is said");
    assert_eq!(overrides(&flow).identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 2 }));
}

// ---- Another document ----

#[test]
fn another_movie_wants_a_new_document() {
    let film = movie::film_disc();
    let mut flow = Flow::new(subtitles_asked(true));
    // The job's own does not.
    click(&mut flow, IDENTITY_ID, "movie 1");
    assert_eq!(flow.wants(), None);
    click(&mut flow, IDENTITY_ID, "movie 2");
    assert_eq!(flow.wants(), Some(movie_id(2)));
    flow.renew(movie::built_for(&movie::record(&film), &film, movie_id(2), None));
    assert_eq!((flow.wants(), flow.asked()), (None, &movie_id(2)));
    // Back to the first one the old sheet is wanted.
    click(&mut flow, IDENTITY_ID, "movie 1");
    assert_eq!(flow.wants(), Some(movie_id(1)));
    flow.renew(subtitles_asked(true));
    assert_eq!(flow.wants(), None);
    click(&mut flow, IDENTITY_ID, "tv 7");
    assert_eq!(flow.wants().unwrap().identity, Some(TmdbIdentity { kind: TmdbKind::Tv, id: 7 }));
    // A show takes its season with it, also before its sheet is there.
    click(&mut flow, SEASON_ID, "4");
    assert_eq!(flow.wants().unwrap().season, Some(4));
    // The show of the last disc is proposed, so Next picks it.
    let (disc, record, given) = show::example();
    let mut flow = Flow::new(show::sheet(&record, &disc, &given));
    let listed = proposed(&flow, IDENTITY_ID).unwrap();
    flow.accept(IDENTITY_ID).unwrap();
    assert_eq!(listed, format!("tv {}", show::SHOW));
    assert_eq!(flow.identity(), Some(show::show_identity()));
}

#[test]
fn another_season_too() {
    let (disc, record) = show::three();
    let own = show::sheet(&record, &disc, &show::Given::default());
    let mut flow = Flow::new(own.clone());
    click(&mut flow, SEASON_ID, "3");
    assert_eq!(flow.wants(), None);
    click(&mut flow, SEASON_ID, "4");
    let with = flow.wants().unwrap();
    assert_eq!((with.identity, with.season, with.first), (Some(show::show_identity()), Some(4), None));
    let given = show::Given { with, tmdb: Some(show::show_record(4)), ..show::Given::default() };
    flow.renew(show::sheet(&record, &disc, &given));
    assert_eq!((flow.wants(), proposed(&flow, SEASON_ID).as_deref()), (None, Some("4")));
    // Taken back, the sheet of the job's own season is wanted.
    flow.take_back(SEASON_ID);
    assert_eq!(flow.wants().unwrap().season, None);
    flow.renew(own);
    assert_eq!(flow.wants(), None);
}

#[test]
fn a_first_episode_too() {
    let (disc, record) = show::three();
    let own = show::sheet(&record, &disc, &show::Given::default());
    let mut flow = Flow::new(own.clone());
    // The one that lazymkv counts from is no new one.
    flow.accept(FIRST_ID).unwrap();
    assert_eq!(flow.wants(), None);
    click(&mut flow, FIRST_ID, "5");
    let with = flow.wants().unwrap();
    assert_eq!((with.season, with.first), (None, Some(5)));
    flow.renew(show::sheet(&record, &disc, &show::Given { with, ..show::Given::default() }));
    assert_eq!((flow.wants(), proposed(&flow, FIRST_ID).as_deref()), (None, Some("5")));
    // Taken back, the job's own sheet is wanted, and once.
    flow.take_back(FIRST_ID);
    assert_eq!(flow.wants().map(|with| with.first), Some(None));
    flow.renew(own);
    assert_eq!(flow.wants(), None);
    // Where the first episode is not known, nothing is proposed, and it can stay open.
    let (disc, record, given) = show::numberless("MADE_UP_S1_D3");
    let doc = show::sheet(&record, &disc, &given);
    assert!(matches!(doc.show.as_ref().unwrap().first, Some(FirstEpisode::Ask(_))));
    let mut flow = Flow::new(doc);
    assert_eq!(proposed(&flow, FIRST_ID), None);
    flow.accept(FIRST_ID).unwrap();
    assert_eq!((flow.given(FIRST_ID), flow.wants()), (None, None));
}

/// The job's present sheet can come while another one is wanted, or one that was wanted before.
#[test]
fn a_sheet_of_something_else_is_asked_for_again() {
    let film = movie::film_disc();
    let other = |id: i64| movie::built_for(&movie::record(&film), &film, movie_id(id), None);
    let mut flow = Flow::new(subtitles_asked(true));
    click(&mut flow, IDENTITY_ID, "movie 2");
    for wrong in [subtitles_asked(true), other(3), subtitles_asked(true)] {
        flow.renew(wrong);
        assert_eq!(flow.wants(), Some(movie_id(2)));
    }
    flow.renew(other(2));
    assert_eq!((flow.wants(), flow.asked()), (None, &movie_id(2)));

    let (disc, record) = show::three();
    let sheet = |season: Option<u32>, first: Option<u32>| {
        let with = ReviewWith { identity: Some(show::show_identity()), season, first };
        let tmdb = Some(show::show_record(season.unwrap_or(3)));
        show::sheet(&record, &disc, &show::Given { with, tmdb, ..show::Given::default() })
    };
    let mut flow = Flow::new(sheet(None, None));
    click(&mut flow, SEASON_ID, "4");
    click(&mut flow, FIRST_ID, "9");
    let with = flow.wants().unwrap();
    for (season, first) in [(None, None), (Some(4), None), (None, Some(9)), (Some(5), Some(9))] {
        flow.renew(sheet(season, first));
        assert_eq!(flow.wants().as_ref(), Some(&with), "{season:?}, {first:?}");
    }
    flow.renew(sheet(Some(4), Some(9)));
    assert_eq!((flow.wants(), flow.asked()), (None, &with));
    // The same is asked for again when the job changed, and fits again.
    flow.renew(sheet(Some(4), Some(9)));
    assert_eq!((flow.wants(), flow.asked()), (None, &with));
    // A sheet that does not say what it was made for is taken as the one that was asked for.
    let mut silent = sheet(None, None);
    silent.built_for = None;
    click(&mut flow, SEASON_ID, "5");
    flow.renew(silent);
    assert_eq!(flow.asked().season, Some(5));
}

#[test]
fn answers_that_still_fit_stay_after_a_new_document() {
    // About the same tracks they stay; the file of the old movie is gone, with its answer (Review Focus 2).
    let film = movie::film_disc();
    let mut held = movie::record(&film);
    movie::decided(&mut held).reviews.push(ReviewReason::PathCollision);
    let own = movie::built(&held, &film, false, &there(FINAL), None);
    let other = |held: &JobRecord| movie::built_for(held, &film, movie_id(2), None);
    let mut flow = Flow::new(own.clone());
    click(&mut flow, SUB_9, "sdh");
    flow.accept(SUB_33).unwrap();
    click(&mut flow, FILE, "replace");
    click(&mut flow, IDENTITY_ID, "movie 2");
    let renewed = flow.renew(other(&held));
    assert_eq!(renewed, Renewed { kept: 3, new: vec![], dropped: vec![] });
    let sent = overrides(&flow);
    assert_eq!(subtitles_in(&sent), [(2, 9, Some(SubtitleRole::Sdh))]);
    assert_eq!((sent.collision.len(), sent.identity.map(|it| it.id)), (0, Some(2)));
    // Back to the first movie the file is asked about again, and nothing is said of it.
    click(&mut flow, IDENTITY_ID, "movie 1");
    let renewed = flow.renew(own.clone());
    assert_eq!((renewed.kept, renewed.new), (3, vec![QuestionId::Collision(KEY.to_string())]));
    assert_eq!(field(&flow, FILE).given, None);

    // Another track at that number: its answer goes, and the question is new.
    let mut flow = Flow::new(own.clone());
    click(&mut flow, SUB_9, "sdh");
    click(&mut flow, SUB_33, "drop");
    let mut changed = own.clone();
    let item = changed.titles[0].items.iter_mut().find(|item| item.id == SUB_9).unwrap();
    item.describe = "French, 3 lines".to_string();
    let renewed = flow.renew(changed);
    let subtitles = QuestionId::Subtitles(KEY.to_string());
    assert_eq!(renewed, Renewed { kept: 1, new: vec![subtitles.clone()], dropped: vec![SUB_9.to_string()] });
    // Another list of choices.
    let mut flow = Flow::new(own.clone());
    click(&mut flow, SUB_9, "sdh");
    let mut changed = own.clone();
    changed.titles[0].items.iter_mut().find(|item| item.id == SUB_9).unwrap().answers.push("special".to_string());
    assert_eq!(flow.renew(changed).dropped, [SUB_9]);
    // A question that is gone takes its answer with it, so that nothing is sent that nobody sees.
    let mut flow = Flow::new(own.clone());
    click(&mut flow, SUB_9, "sdh");
    let mut settled = held.clone();
    movie::decided(&mut settled).reviews = vec![ReviewReason::PathCollision];
    let renewed = flow.renew(movie::built(&settled, &film, false, &there(FINAL), None));
    assert_eq!((renewed.dropped, renewed.new), (vec![SUB_9.to_string()], vec![]));
    // So does the one about the titles, though the title's row is still on the sheet.
    let versions = |reasons: &[ReviewReason]| versions(reasons, &BTreeMap::new(), [&[], &[]]);
    let mut flow = Flow::new(versions(&[ReviewReason::TitleAmbiguous]));
    assert!(has(&flow, SECOND_ID));
    click(&mut flow, SECOND_ID, NOT_WANTED);
    let next = versions(&[]);
    assert!(!has(&Flow::new(next.clone()), SECOND_ID) && next.titles.len() == 2);
    assert_eq!(flow.renew(next.clone()).dropped, [SECOND_ID]);
    // One that was given though nothing asked for it stays, as `lazymkvctl` can give it.
    let mut flow = Flow::new(next.clone());
    click(&mut flow, SECOND_ID, NOT_WANTED);
    assert_eq!(flow.renew(next), Renewed { kept: 1, new: vec![], dropped: vec![] });

    // Another proposal: TMDb's length of the other movie fits the other title.
    let disc = movie::rival_disc();
    let rivals = movie::rivals(&disc);
    let mut flow = Flow::new(movie::rivals_with(119));
    flow.accept(FIRST_TITLE).unwrap();
    click(&mut flow, SECOND_ID, "cut Extended Cut");
    click(&mut flow, IDENTITY_ID, "movie 2");
    let tmdb = movie::tmdb_of(TmdbKind::Movie, 2, Some(100));
    let renewed = flow.renew(movie::built_for(&rivals, &disc, movie_id(2), Some(&tmdb)));
    assert_eq!(renewed.dropped, [FIRST_TITLE, SECOND_ID]);
    assert_eq!(renewed.new, [QuestionId::Titles]);
    assert_eq!(proposed(&flow, SECOND_ID).as_deref(), Some("feature"));
}

/// The answer about what was not copied is given for one movie or show: that one would be remembered for the disc.
#[test]
fn what_becomes_of_the_copy_is_answered_for_one_movie_or_show() {
    let of = |id: i64| Some(TmdbIdentity { kind: TmdbKind::Movie, id });
    for word in [GO_ON, DELETE_AND_REMEMBER] {
        let doc = too_short_and_left_behind();
        let mut flow = Flow::new(doc.clone());
        click(&mut flow, COPIED_ID, word);
        assert_eq!(flow.renew(doc.clone()).dropped, Vec::<String>::new(), "{word}");
        // The job has another movie now, of the same length.
        let mut other = doc;
        (other.identity.tmdb, other.built_for.as_mut().unwrap().identity) = (of(2), of(2));
        let renewed = flow.renew(other);
        // With the deletion goes the movie that was passed with it, as the one to remember.
        let gone = if word == GO_ON { vec![COPIED_ID] } else { vec![IDENTITY_ID, COPIED_ID] };
        let gone: Vec<String> = gone.into_iter().map(str::to_string).collect();
        assert_eq!((renewed.dropped, renewed.new), (gone, vec![QuestionId::Identity]), "{word}");
        assert_eq!((flow.identity(), flow.deletes()), (of(2), false), "{word}");
    }
}

/// The picked movie or show comes to a new sheet before the answers that are about it.
#[test]
fn what_becomes_of_the_copy_stays_with_a_picked_show() {
    let unknown = |season: Option<u32>| {
        let mut doc = copied_as_a_movie_for(season);
        doc.identity.tmdb = None;
        doc
    };
    let mut flow = Flow::new(unknown(None));
    click(&mut flow, IDENTITY_ID, &identity_word(show::show_identity()));
    click(&mut flow, COPIED_ID, GO_ON);
    click(&mut flow, SEASON_ID, "2");
    assert_eq!(flow.wants().unwrap().season, Some(2));
    let renewed = flow.renew(unknown(Some(2)));
    assert_eq!((renewed.kept, renewed.dropped), (3, vec![]));
    assert!(!renewed.new.contains(&QuestionId::Identity), "{:?}", renewed.new);
}

#[test]
fn a_folder_is_kept_by_its_name() {
    let names = [folders::BY_HAND, folders::A_YEAR_OFF];
    let folder_of = |found: &[&str], word: &str, later: &[&str]| {
        let mut flow = Flow::new(folders::held_doc(&folders::asked_with(found)));
        click(&mut flow, FOLDER_ID, word);
        let renewed = flow.renew(folders::held_doc(&folders::asked_with(later)));
        (flow.given(FOLDER_ID).map(|given| given.word.clone()), flow.folder(), renewed.dropped)
    };
    let use_it = Some(FolderAnswer::Use(names[1].to_string()));
    assert_eq!(folder_of(&names, "2", &names[1..]), (Some("1".to_string()), use_it, vec![]));
    let gone = vec![FOLDER_ID.to_string()];
    assert_eq!(folder_of(&names, "2", &names[..1]), (None, None, gone));
    assert_eq!(folder_of(&names, "new", &names[..1]).1, Some(FolderAnswer::New));
    // A folder of the first movie is none of the second one's.
    let disc = movie::film_disc();
    let mut flow = Flow::new(folders::held_doc(&folders::asked_with(&names)));
    click(&mut flow, FOLDER_ID, "2");
    click(&mut flow, IDENTITY_ID, "movie 1");
    let folder = WorkFolder { identity: folders::film(1), ..folders::asked_with(&names) };
    let job = folders::held_for_the_folder(&disc);
    let renewed = flow.renew(folders::sheet_for_another(&job, &disc, &folder, movie_id(1)));
    assert_eq!((renewed.dropped, flow.missing()), (vec![FOLDER_ID.to_string()], vec![Missing::Folder]));
}

#[test]
fn typed_numbers_stay_when_the_first_episode_changes() {
    let (disc, record) = show::three();
    let rows: Vec<String> = (0..3).map(|number| format!("{} episode", show::key(&disc, number))).collect();
    let mut flow = Flow::new(show::sheet(&record, &disc, &show::Given::default()));
    click(&mut flow, &rows[0], "12-13");
    flow.accept(&rows[1]).unwrap();
    click(&mut flow, &rows[2], "n");
    click(&mut flow, FIRST_ID, "5");
    let with = flow.wants().unwrap();
    let renewed = flow.renew(show::sheet(&record, &disc, &show::Given { with, ..show::Given::default() }));
    // The one that was only accepted has another proposal now.
    assert_eq!((renewed.kept, renewed.dropped), (3, vec![rows[1].clone()]));
    assert_eq!(renewed.new, [QuestionId::Episodes]);
    let words: Vec<Option<String>> = rows.iter().map(|id| field(&flow, id).given.map(|given| given.word)).collect();
    assert_eq!(words, [Some("12-13".to_string()), None, Some(NOT_WANTED.to_string())]);
    assert_eq!(proposed(&flow, &rows[1]).as_deref(), Some("6"));
}

/// What the new sheet says for the first time is shown before the page goes on, also at a question that has its answer.
/// The user's own answer stays.
#[test]
fn a_question_that_says_more_is_a_new_one() {
    // The movie that was picked runs far longer than anything on the disc.
    let mut flow = Flow::new(movie::identity_sheet(&movie::film_disc()));
    click(&mut flow, IDENTITY_ID, "movie 2");
    let renewed = flow.renew(a_longer_movie());
    assert_eq!(renewed, Renewed { kept: 1, new: vec![QuestionId::Identity], dropped: vec![] });
    assert_eq!(flow.renew(a_longer_movie()).new, []);
    // So does another one, of the same length: that is said of this one for the first time.
    click(&mut flow, IDENTITY_ID, "movie 3");
    let mut third = a_longer_movie();
    third.built_for.as_mut().unwrap().identity = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 3 });
    assert_eq!(flow.renew(third.clone()).new, [QuestionId::Identity]);
    assert_eq!(flow.renew(third).new, []);

    // A track that is in doubt only now. That it was passed says nothing about the doubt.
    let sound = QuestionId::Sound(KEY.to_string());
    let sure = subtitles_asked(true);
    let mut unsure = sure.clone();
    let mark = |doc: &mut ReviewDoc, id: &str| {
        doc.titles[0].items.iter_mut().find(|item| item.id == id).unwrap().in_doubt = true;
    };
    mark(&mut unsure, AUDIO_8);
    let word = |flow: &Flow| flow.given(AUDIO_8).map(|given| given.word.clone());
    let stands = proposed(&Flow::new(sure.clone()), AUDIO_8).unwrap();
    let mut flow = Flow::new(sure.clone());
    next(&mut flow);
    let kept = flow.given.len();
    let renewed = flow.renew(unsure.clone());
    assert_eq!(renewed, Renewed { kept: kept - 1, new: vec![sound.clone()], dropped: vec![AUDIO_8.to_string()] });
    assert_eq!((word(&flow), flow.renew(unsure.clone()).new), (None, vec![]), "once");
    let mut flow = Flow::new(sure.clone());
    next(&mut flow);
    click(&mut flow, AUDIO_8, &stands);
    let renewed = flow.renew(unsure.clone());
    assert_eq!((renewed.new, renewed.dropped, word(&flow)), (vec![sound.clone()], vec![], Some(stands)));
    // The doubt that was there already is no new one, nor is one that is gone.
    let mut flow = Flow::new(unsure.clone());
    next(&mut flow);
    assert_eq!(flow.renew(unsure.clone()), Renewed { kept, new: vec![], dropped: vec![] });
    assert_eq!(flow.renew(sure.clone()), Renewed { kept, new: vec![], dropped: vec![] });

    // A reason that nobody marked a track for is a new one all the same.
    let mut said = sure.clone();
    let of_sound = said.points.iter_mut().find(|point| point.kind == PointKind::Audio).unwrap();
    of_sound.facts.push(Fact::Reason { reason: ReviewReason::CommentaryDetected, title: at(KEY) });
    let mut flow = Flow::new(sure);
    next(&mut flow);
    assert_eq!(flow.renew(said.clone()), Renewed { kept, new: vec![sound], dropped: vec![] });
    assert_eq!(flow.renew(said).new, []);

    // What is in doubt in one episode of a group makes the question of the group a new one.
    let mut group = a_group();
    group.titles.iter_mut().flat_map(|title| &mut title.items).for_each(|item| item.in_doubt = false);
    let mut unsure = group.clone();
    let of_the_third = unsure.titles[2].items.iter_mut().find(|item| item.id.ends_with(" sub 3")).unwrap();
    of_the_third.in_doubt = true;
    let first = group.titles[0].key.clone();
    let third = unsure.titles[2].key.clone();
    let mut flow = Flow::new(group.clone());
    click(&mut flow, &format!("{first} sub 3"), "sdh");
    let renewed = flow.renew(unsure.clone());
    assert_eq!(renewed, Renewed { kept: 1, new: vec![QuestionId::Subtitles(first)], dropped: vec![] });
    // Where the group was only passed, the third episode is asked by itself, and the others keep what they have.
    let mut flow = Flow::new(group);
    next(&mut flow);
    let renewed = flow.renew(unsure);
    assert_eq!(renewed.dropped, [format!("{third} sub 3")]);
    assert_eq!(renewed.new, [QuestionId::Subtitles(third)]);
}

/// The job is decided again, and asks now which movie or show this is. That the first one went along unasked is no
/// answer to that.
#[test]
fn an_identity_that_was_only_passed_hides_no_new_question() {
    let of = |reasons: &[ReviewReason]| whole_show_of(reasons, show::Given::default());
    let settled = || of(&[ReviewReason::TvUnmapped]);
    let asked_now = || of(&[ReviewReason::IdentityAmbiguous, ReviewReason::TvUnmapped]);
    let own = identity_word(show::show_identity());
    let mut flow = Flow::new(settled());
    flow.accept(IDENTITY_ID).unwrap();
    assert!(!flow.missing().contains(&Missing::Identity));
    let renewed = flow.renew(asked_now());
    assert_eq!((renewed.dropped, flow.given(IDENTITY_ID)), (vec![IDENTITY_ID.to_string()], None));
    assert!(renewed.new.contains(&QuestionId::Identity), "{:?}", renewed.new);
    assert!(flow.missing().contains(&Missing::Identity) && flow.wants().is_none());
    // Passed again, now that it is asked, it stays.
    flow.accept(IDENTITY_ID).unwrap();
    let renewed = flow.renew(asked_now());
    assert_eq!((renewed.dropped, renewed.new), (vec![], vec![]));
    // The user's own word stays, and the question is shown with it.
    let mut flow = Flow::new(settled());
    click(&mut flow, IDENTITY_ID, &own);
    let renewed = flow.renew(asked_now());
    assert_eq!(renewed.dropped, Vec::<String>::new());
    assert!(renewed.new.contains(&QuestionId::Identity), "{:?}", renewed.new);

    // The list's show that was passed is what the new sheet is made for, so it is not taken back unasked.
    let mut own = with_a_list(subtitles_asked(true));
    own.identity.candidates[0].id = show::SHOW;
    let mut flow = Flow::new(own);
    flow.answer(IDENTITY_ID, &identity_word(show::show_identity()), By::Proposal).unwrap();
    assert_eq!(flow.wants().unwrap().identity, Some(show::show_identity()));
    let renewed = flow.renew(copied_as_a_movie());
    assert!(!renewed.dropped.contains(&IDENTITY_ID.to_string()), "{:?}", renewed.dropped);
    assert_eq!((flow.identity(), flow.wants()), (Some(show::show_identity()), None));
    assert!(renewed.new.contains(&QuestionId::Identity), "{:?}", renewed.new);
}

/// What the user typed stays for another show too, as the season does (RF-E25, RF-E29). The numbers are then about
/// other episodes, so the question is a new one, also when nothing in it is open.
#[test]
fn typed_numbers_stay_for_another_show_and_are_shown_again() {
    let (disc, record) = show::three();
    let rows: Vec<String> = (0..3).map(|number| format!("{} episode", show::key(&disc, number))).collect();
    let other = TmdbIdentity { kind: TmdbKind::Tv, id: 7 };
    let sheet = |with: ReviewWith| {
        let tmdb = TmdbRecord { identity: other, ..show::show_record(with.season.unwrap_or(3)) };
        show::sheet(&record, &disc, &show::Given { with, tmdb: Some(tmdb), ..show::Given::default() })
    };
    let words = |flow: &Flow| -> Vec<Option<String>> {
        rows.iter().map(|id| flow.given(id).map(|given| given.word.clone())).collect()
    };
    let typed = |rows: &[&str]| rows.iter().map(|word| Some(word.to_string())).collect::<Vec<_>>();
    let mut flow = Flow::new(show::sheet(&record, &disc, &show::Given::default()));
    for (row, word) in rows.iter().zip(["1", "12-13", NOT_WANTED]) {
        click(&mut flow, row, word);
    }
    click(&mut flow, SEASON_ID, "3");
    click(&mut flow, FIRST_ID, "1");
    click(&mut flow, IDENTITY_ID, "tv 7");
    let with = flow.wants().unwrap();
    let renewed = flow.renew(sheet(with.clone()));
    assert_eq!(words(&flow), typed(&["1", "12-13", NOT_WANTED]));
    assert_eq!(renewed, Renewed { kept: 6, new: vec![QuestionId::Episodes], dropped: vec![] });
    // The same show again asks nothing new.
    assert_eq!(flow.renew(sheet(with)), Renewed { kept: 6, new: vec![], dropped: vec![] });
    // What was only accepted was about the first show's numbers.
    let mut flow = Flow::new(show::sheet(&record, &disc, &show::Given::default()));
    click(&mut flow, &rows[0], "4");
    flow.accept(&rows[1]).unwrap();
    click(&mut flow, IDENTITY_ID, "tv 7");
    click(&mut flow, FIRST_ID, "8");
    let with = flow.wants().unwrap();
    let renewed = flow.renew(sheet(with));
    assert_eq!((renewed.dropped, renewed.new), (vec![rows[1].clone()], vec![QuestionId::Episodes]));
    assert_eq!(words(&flow), [Some("4".to_string()), None, None]);
}

/// A yes to a number does not count for what is said against that number only now; another number is no such yes.
#[test]
fn a_number_that_may_be_wrong_now_is_asked_again() {
    let doubtful = episode_of_another_length();
    let mut before = doubtful.clone();
    before.points.iter_mut().for_each(|point| point.facts.retain(|fact| !matches!(fact, Fact::LengthOff { .. })));
    let row = "t00-00801 episode";
    let renewed = |word: &str, doc: &ReviewDoc| {
        let mut flow = Flow::new(doc.clone());
        assert_eq!(proposed(&flow, row).as_deref(), Some("1"));
        click(&mut flow, row, word);
        flow.renew(doubtful.clone())
    };
    let asked_again = Renewed { kept: 0, new: vec![QuestionId::Episodes], dropped: vec![row.to_string()] };
    assert_eq!(renewed("1", &before), asked_again);
    assert_eq!(renewed("2", &before).dropped, Vec::<String>::new());
    assert_eq!(renewed("1", &doubtful).dropped, Vec::<String>::new());
}

#[test]
fn a_group_s_answers_stay_with_its_titles() {
    let disc = show::subtitled(&[&[2, 3], &[2, 3], &[2, 3]]);
    let record = show::tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
    let sheet = |record: &JobRecord| show::sheet(record, &disc, &show::Given::default());
    let track = |number: u32| format!("{} sub 3", show::key(&disc, number));
    let mut flow = Flow::new(sheet(&record));
    click(&mut flow, &track(0), "sdh");
    assert_eq!(flow.renew(sheet(&record)), Renewed { kept: 1, new: vec![], dropped: vec![] });
    // Other tracks in all of them: the answer that is gone was one, and is named once.
    let mut others = sheet(&record);
    let tracks = others.titles.iter_mut().flat_map(|title| &mut title.items);
    tracks.filter(|item| item.id.ends_with(" sub 3")).for_each(|item| item.describe = "French, 3 lines".to_string());
    let group = QuestionId::Subtitles(show::key(&disc, 0));
    assert_eq!(flow.clone().renew(others), Renewed { kept: 0, new: vec![group], dropped: vec![track(0)] });
    // The first title leaves the group: the others keep the answer, as a group of two.
    let mut two = record.clone();
    two.titles[0].decision.as_mut().unwrap().reviews = vec![];
    let renewed = flow.renew(sheet(&two));
    assert_eq!(renewed.dropped, [track(0)]);
    let group = flow.questions().pop().unwrap();
    assert_eq!((group.titles.len(), group.fields[1].id.clone()), (2, track(1)));
    assert_eq!(group.fields[1].given.as_ref().unwrap().word, "sdh");
    // And comes back without an answer: then each is asked by itself, and nothing is lost.
    flow.renew(sheet(&record));
    assert_eq!(asked(&flow).len(), 4);
    let words: Vec<Option<String>> =
        (0..3).map(|number| field(&flow, &track(number)).given.map(|given| given.word)).collect();
    assert_eq!(words, [None, Some("sdh".to_string()), Some("sdh".to_string())]);
}

#[test]
fn the_same_document_again_changes_nothing() {
    for (name, doc) in documents() {
        let mut flow = Flow::new(doc.clone());
        next(&mut flow);
        let (before, answers) = (flow.questions(), flow.given.clone());
        // Another movie or show than the sheet's asks for another sheet, which this is not.
        if flow.wants().is_some() {
            continue;
        }
        let renewed = flow.renew(doc);
        assert_eq!((renewed.new, renewed.dropped), (vec![], vec![]), "{name}");
        assert_eq!((flow.questions(), &flow.given), (before, &answers), "{name}");
        assert_eq!(renewed.kept, answers.len(), "{name}");
    }
}

// ---- After a copy of the whole disc ----

#[test]
fn after_a_whole_copy_the_movie_goes_with_the_answer() {
    let own_movie = TmdbIdentity { kind: TmdbKind::Movie, id: 1 };
    let film = || whole_movie(&[ReviewReason::IdentityAmbiguous, ReviewReason::TitleAmbiguous]);
    let of_a_show = || whole_show(true, show::season_1());
    for (doc, own, row, word) in [
        (film(), own_movie, FIRST_TITLE.to_string(), "feature"),
        (of_a_show(), show::show_identity(), show::episode_id(&of_a_show(), 0), "1"),
    ] {
        let id = identity_word(own);
        // Next on the movie or show that lazymkv takes: it is sent, and the user named nothing by it.
        let mut flow = Flow::new(doc.clone());
        assert_eq!(asked(&flow)[0], QuestionId::Identity);
        assert_eq!(proposed(&flow, IDENTITY_ID), Some(id.clone()));
        assert!(flow.missing().contains(&Missing::Identity));
        flow.accept(IDENTITY_ID).unwrap();
        click(&mut flow, &row, word);
        assert_eq!((flow.wants(), flow.missing()), (None, vec![]));
        assert_eq!(overrides(&flow).identity, Some(own));
        assert!(!named(&flow).contains_key(IDENTITY_ID));
        // A click on the same is the user's word.
        let mut flow = Flow::new(doc);
        click(&mut flow, IDENTITY_ID, &id);
        click(&mut flow, &row, word);
        assert_eq!(overrides(&flow).identity, Some(own));
        assert_eq!(named(&flow).get(IDENTITY_ID), Some(&id));
    }
    // A disc that is ripped has its movie already: Next sends nothing.
    let mut flow = Flow::new(subtitles_asked(true));
    flow.accept(IDENTITY_ID).unwrap();
    assert_eq!(overrides(&flow).identity, None);
}

/// The list starts with the show of the last disc filed, also on a sheet that does not ask which show this is. There
/// the job's own goes with the approval, and nobody is asked about another one.
#[test]
fn after_a_whole_copy_the_jobs_own_show_goes_along_where_none_is_asked_for() {
    let sheet = |reasons: &[ReviewReason]| {
        let search = TmdbSearch { results: vec![show::result(TmdbKind::Tv, LAST_FILED, "Made Up", "2001-01-01")] };
        let given = show::Given { search: Some(search), session_order: vec![LAST_FILED], ..show::Given::default() };
        let doc = whole_show_of(reasons, given);
        assert_eq!((doc.identity.default, doc.identity.candidates[0].id), (Some(0), LAST_FILED));
        doc
    };
    let own = identity_word(show::show_identity());
    let doc = sheet(&[ReviewReason::TvUnmapped]);
    let row = show::episode_id(&doc, 0);
    let mut flow = Flow::new(doc);
    assert!(!asked(&flow).contains(&QuestionId::Identity));
    assert!(!flow.missing().contains(&Missing::Identity));
    flow.accept(IDENTITY_ID).unwrap();
    assert_eq!(flow.given(IDENTITY_ID), Some(&Given { word: own, by: By::Proposal }));
    assert_eq!(flow.wants(), None);
    click(&mut flow, &row, "s3e1");
    assert_eq!(overrides(&flow).identity, Some(show::show_identity()));
    assert!(!named(&flow).contains_key(IDENTITY_ID));
    // Where it is asked, Next takes what the list proposes.
    let mut flow = Flow::new(sheet(&[ReviewReason::IdentityAmbiguous, ReviewReason::TvUnmapped]));
    flow.accept(IDENTITY_ID).unwrap();
    assert_eq!(flow.identity().map(|identity| identity.id), Some(LAST_FILED));

    // The same before a copy is made again: it is asked what becomes of this one, and not which movie it is.
    let doc = with_a_list(too_short_and_left_behind());
    assert_eq!(proposed(&Flow::new(doc), IDENTITY_ID).as_deref(), Some("movie 1"));
}

/// A sheet asked for with `all` has the question which movie or show this is, and the job does not wait for it. What
/// the program accepts by itself there is the job's own, and the page shows that one as chosen. Enter of `lazymkvctl`
/// on the list's still counts as passed.
#[test]
fn the_jobs_own_is_accepted_where_the_job_does_not_ask() {
    let given = || show::Given { all: true, ..show::Given::default() };
    let own_show = || identity_word(show::show_identity());
    for (doc, own) in [
        (whole_show_of(&[ReviewReason::TvUnmapped], given()), own_show()),
        (subtitles_asked(true), "movie 1".to_string()),
        (movie::sheet(&movie::filed_record(&movie::film_disc()), &movie::film_disc(), true), "movie 1".to_string()),
    ] {
        let doc = with_a_list(doc);
        assert!(!question(&Flow::new(doc.clone()), &QuestionId::Identity).open, "{own}");
        let mut flow = Flow::new(doc.clone());
        assert_eq!(proposed(&flow, IDENTITY_ID), Some(own.clone()));
        flow.accept(IDENTITY_ID).unwrap();
        assert_eq!((flow.given(IDENTITY_ID), flow.wants()), (Some(&Given { word: own, by: By::Proposal }), None));
        let mut flow = Flow::new(doc);
        flow.answer(IDENTITY_ID, &format!("tv {LAST_FILED}"), By::Proposal).unwrap();
        assert_eq!(flow.identity().map(|identity| identity.id), Some(LAST_FILED));
    }
}

/// A list that the sheet has and does not ask about proposes nothing, so the job's own is no choice against it.
#[test]
fn the_jobs_own_is_not_sent_for_a_list_that_is_not_asked_about() {
    let mut flow = Flow::new(with_a_list(subtitles_asked(false)));
    flow.accept(IDENTITY_ID).unwrap();
    assert_eq!(overrides(&flow).identity, None);
    // Where the list is asked about, that the first show is not it has to be said.
    let mut flow = Flow::new(with_a_list(subtitles_asked(true)));
    flow.answer(IDENTITY_ID, "movie 1", By::Proposal).unwrap();
    assert_eq!(overrides(&flow).identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 1 }));
}

#[test]
fn every_video_starts_left_out_but_the_likeliest() {
    let starts = |doc: &ReviewDoc| -> Vec<Option<String>> {
        let rows = fields(&Flow::new(doc.clone())).into_iter().filter(|field| field.id.contains(' '));
        rows.map(|field| field.proposed).collect()
    };
    let word = |word: &str| Some(word.to_string());
    // Only the first one is as long as TMDb says.
    let doc = whole_movie_of(&[2, 5, 7], Some(119));
    assert_eq!(starts(&doc), [word("feature"), word(NOT_WANTED), word(NOT_WANTED)]);
    let mut flow = Flow::new(doc);
    // Nothing is kept until it is said so, or passed.
    assert_eq!(flow.missing(), [Missing::Video]);
    next(&mut flow);
    assert_eq!(flow.missing(), []);
    let left_out = |title| role(title, TitleRole::Ignored);
    assert_eq!(overrides(&flow).titles, [role(2, TitleRole::Feature), left_out(5), left_out(7)]);
    // One that lazymkv proposes comes before the lengths, and the only one there is needs none.
    let mut doc = whole_movie_of(&[2, 5, 7], Some(119));
    doc.titles[1].items[0].proposed = word("feature");
    assert_eq!(starts(&doc), [word(NOT_WANTED), word("feature"), word(NOT_WANTED)]);
    assert_eq!(starts(&whole_movie_of(&[5], None)), [word("feature")]);
    // One that the copy does not hold has no choices, and is not the likeliest. It may be the movie, so none is.
    let mut doc = whole_movie_of(&[2, 5, 7], Some(119));
    doc.titles[0].missing_from_copy = true;
    assert_eq!(starts(&doc), [word(NOT_WANTED), word(NOT_WANTED), word(NOT_WANTED)]);
    let flow = Flow::new(doc);
    assert_eq!((field(&flow, FIRST_TITLE).choices, field(&flow, SECOND_ID).choices.len()), (vec![], 3));
    // While extras are kept lazymkv decides on the others, so that nothing is proposed for them, and Next passes.
    let disc = extras::disc_with(&["1:57:00"]);
    let mut held = extras::held_after_its_copy(&disc);
    held.plan.as_mut().unwrap().titles[1].role = PlannedRole::Feature { edition: None, theatrical: false };
    let doc = extras::sheet_with(&held, &disc, &extras::keeping());
    assert_eq!(starts(&doc), [None, None]);
    // The first title runs 118 min 42 s and the second 117 min, so only the first one fits.
    let tmdb = movie::tmdb_of(TmdbKind::Movie, 1, Some(121));
    let doc = extras::sheet_beside(&held, &disc, &extras::keeping(), Some(&tmdb));
    assert_eq!(starts(&doc), [word("feature"), None]);
    let mut flow = Flow::new(doc);
    let last = fields(&flow).pop().unwrap().id;
    flow.accept(&last).unwrap();
    assert_eq!(flow.given(&last), None);
}

/// The order of the titles on the sheet is that of their numbers and says nothing of which one is the movie (RF-E28).
#[test]
fn rivals_have_no_favourite_in_any_order() {
    let starts = |doc: &ReviewDoc| -> BTreeMap<String, Option<String>> {
        let rows = fields(&Flow::new(doc.clone())).into_iter().filter(|field| field.id.ends_with(" title"));
        rows.map(|field| (field.id, field.proposed)).collect()
    };
    let rows = |first: &str, second: &str| {
        let row = |id: &str, word: &str| (id.to_string(), Some(word.to_string()));
        BTreeMap::from([row(FIRST_TITLE, first), row(SECOND_ID, second)])
    };
    for order in [[2, 5], [5, 2]] {
        // TMDb is silent, or no title fits it.
        for minutes in [None, Some(200)] {
            let doc = whole_movie_of(&order, minutes);
            assert_eq!(starts(&doc), rows(NOT_WANTED, NOT_WANTED), "{order:?}, {minutes:?}");
            let mut flow = Flow::new(doc);
            next(&mut flow);
            assert_eq!(flow.missing(), [Missing::Video]);
            assert_eq!(refused(flow.approval()).0, RefusalCode::NothingKept);
        }
        assert_eq!(starts(&whole_movie_of(&order, Some(119))), rows("feature", NOT_WANTED), "{order:?}");
        assert_eq!(starts(&whole_movie_of(&order, Some(100))), rows(NOT_WANTED, "feature"), "{order:?}");
        // Two that fit are rivals again, and so are two of which one has no length.
        let mut both = whole_movie_of(&order, Some(119));
        both.titles.iter_mut().for_each(|title| title.seconds = Some(119 * 60));
        assert_eq!(starts(&both), rows(NOT_WANTED, NOT_WANTED), "{order:?}");
        let mut unmeasured = whole_movie_of(&order, Some(119));
        let second = unmeasured.titles.iter_mut().find(|title| title.scan_title == 5).unwrap();
        second.seconds = None;
        assert_eq!(starts(&unmeasured), rows(NOT_WANTED, NOT_WANTED), "{order:?}");
    }
}

#[test]
fn a_single_line_sends_only_what_it_was_given() {
    let mut flow = Flow::new(whole_movie(&[ReviewReason::IdentityAmbiguous, ReviewReason::TitleAmbiguous]));
    click(&mut flow, FIRST_TITLE, "feature");
    let wanted = Overrides { titles: vec![role(2, TitleRole::Feature)], ..Overrides::default() };
    assert_eq!(overrides(&flow), wanted);
    assert_eq!(named(&flow), BTreeMap::from([(FIRST_TITLE.to_string(), "feature".to_string())]));
    // An answer to one title of a group is that title's, in whatever order they are given.
    let answers = [("t00-00001 sub 3", "sdh"), ("t01-00002 sub 3", "drop")];
    let sent = |answers: &[(&str, &str)]| {
        let mut flow = Flow::new(a_group());
        (0..3).for_each(|n| click(&mut flow, &format!("t{n:02}-{:05} episode", n + 1), &(n + 1).to_string()));
        answers.iter().for_each(|(id, word)| click(&mut flow, id, word));
        subtitles_in(&overrides(&flow))
    };
    let sdh = Some(SubtitleRole::Sdh);
    assert_eq!(sent(&answers), [(0, 3, sdh), (1, 3, None), (2, 3, sdh)]);
    assert_eq!(sent(&[answers[1], answers[0]]), sent(&answers));
}

// ---- What is missing ----

#[test]
fn what_is_missing_is_named() {
    let film = movie::film_disc();
    let missing = |doc: ReviewDoc, answers: &[(&str, &str)]| {
        let mut flow = Flow::new(doc);
        answers.iter().for_each(|(field, word)| click(&mut flow, field, word));
        flow.missing()
    };
    assert_eq!(missing(movie::identity_sheet(&film), &[]), [Missing::Identity]);
    assert_eq!(missing(movie::identity_sheet(&film), &[(IDENTITY_ID, "movie 900001")]), []);
    let folders_doc = || folders::held_doc(&folders::asked_with(&[folders::BY_HAND]));
    assert_eq!(missing(folders_doc(), &[]), [Missing::Folder]);
    assert_eq!(missing(folders_doc(), &[(FOLDER_ID, "1")]), []);
    let nowhere = movie::doc_without_a_folder(&movie::unfiled(&film, &[]), &film, false);
    assert_eq!(missing(nowhere, &[]), [Missing::NoLibraryFolder(Kind::Movie)]);

    // A show without a season, whose numbers were typed.
    let mut unseasoned = whole_show(true, show::season_1());
    unseasoned.show.as_mut().unwrap().season = None;
    let rows: Vec<String> = [0, 1].map(|number| show::episode_id(&unseasoned, number)).to_vec();
    let own = identity_word(show::show_identity());
    let typed = [(IDENTITY_ID, own.as_str()), (rows[0].as_str(), "4")];
    assert!(missing(unseasoned.clone(), &typed).contains(&Missing::Season));
    let with_its_own = [typed[0], (rows[0].as_str(), "s1e4"), (rows[1].as_str(), "s1e5")];
    assert!(!missing(unseasoned, &with_its_own).contains(&Missing::Season));

    let (disc, record) = show::three();
    let keys: Vec<String> = (0..3).map(|number| show::key(&disc, number)).collect();
    let three = || show::sheet(&record, &disc, &show::Given::default());
    let ids: Vec<String> = keys.iter().map(|key| format!("{key} episode")).collect();
    assert_eq!(missing(three(), &[(&ids[0], "4")]), [Missing::Episodes(keys[1..].to_vec())]);
    let all_out: Vec<(&str, &str)> = ids.iter().map(|id| (id.as_str(), "n")).collect();
    assert_eq!(missing(three(), &all_out), [Missing::Video]);
    assert_eq!(missing(whole_movie(&[ReviewReason::TitleAmbiguous]), &[]), [Missing::Video]);
    let one_twice = [(ids[0].as_str(), "4-5"), (ids[1].as_str(), "5"), (ids[2].as_str(), "s2e5")];
    assert_eq!(missing(three(), &one_twice), [Missing::SameName(keys[..2].to_vec())]);

    // A season alone does not move numbers that stand in another one.
    let mapped = || show::mapped().1;
    assert_eq!(missing(mapped(), &[(SEASON_ID, "3")]), []);
    assert_eq!(missing(mapped(), &[(SEASON_ID, "5")]), [Missing::Episodes(keys.clone())]);
    assert_eq!(missing(mapped(), &[(SEASON_ID, "5"), (ids[0].as_str(), "1")]), []);
    // A title that is answered as it stands in that season is not in the request, so the others are not either.
    let special = vec![Missing::Episodes(vec![keys[2].clone()])];
    assert_eq!(missing(two_seasons(), &[(SEASON_ID, "3"), (ids[0].as_str(), "1")]), special);
    assert_eq!(missing(two_seasons(), &[(SEASON_ID, "3"), (ids[0].as_str(), "7")]), []);
    assert_eq!(missing(two_seasons(), &[(SEASON_ID, "3"), (ids[2].as_str(), "s0e5")]), []);

    // Two titles that stand as the movie have one path, and two versions of one name would.
    let both = || vec![KEY.to_string(), RIVAL.to_string()];
    let rivals = || movie::rival_sheet(&movie::rival_disc());
    assert_eq!(missing(rivals(), &[]), [Missing::SameName(both())]);
    assert_eq!(missing(rivals(), &[(SECOND_ID, "cut Extended Cut")]), []);
    let twice = [(FIRST_TITLE, "cut Extended Cut"), (SECOND_ID, "cut extended cut")];
    assert_eq!(missing(rivals(), &twice), [Missing::SameName(both())]);

    assert_eq!(missing(file_in_the_way(), &[]), [Missing::FileInTheWay(KEY.to_string())]);
    assert_eq!(missing(file_in_the_way(), &[(FILE, "keep_both")]), []);
    let (first, second) = (choices::sound_id(1), choices::sound_id(2));
    let silent = [(first.as_str(), "drop"), (second.as_str(), "drop")];
    assert_eq!(missing(two_sounds(), &silent), [Missing::OwnSound(choices::MOVIE.to_string())]);
    assert_eq!(missing(two_sounds(), &silent[..1]), []);
    // Where the answers about sound cannot be read, nothing is said of it that may not be so; the approval says why.
    let mut unread = two_sounds();
    let sound = unread.titles[0].items.iter_mut().filter(|item| item.kind == ItemKind::Audio);
    sound.for_each(|item| (item.stands, item.order_if_kept) = ("drop".to_string(), None));
    assert_eq!(missing(unread.clone(), &[]), [Missing::OwnSound(choices::MOVIE.to_string())]);
    assert_eq!(missing(unread.clone(), &[(first.as_str(), KEEP)]), []);
    let mut flow = Flow::new(unread);
    click(&mut flow, &first, KEEP);
    assert!(flow.approval().is_err());
    // Nothing is missing of a copy that is deleted.
    assert_eq!(missing(everything(true), &[(DAMAGE_ID, DELETE)]), []);
}

/// What may be bad has to be chosen (RF-R15), so a sheet with such a field lacks something until it has an answer. The
/// engine refuses none of them, and `lazymkvctl` says nothing of them.
#[test]
fn what_has_to_be_chosen_is_missing() {
    let choice = |field: &str| Missing::Choice(field.to_string());
    let (unlisted, long) = ("t02-00803 episode", "t00-00801 episode");
    for (doc, field, word) in [
        (damaged(), DAMAGE_ID, USE),
        (too_short(false), WHOLE_ID, USE),
        (too_short_beside_another(), FIRST_TITLE, "feature"),
        (episode_unlisted(), unlisted, "3"),
        (episode_of_another_length(), long, "1"),
    ] {
        let mut flow = Flow::new(doc);
        assert!(flow.missing().contains(&choice(field)), "{field}: {:?}", flow.missing());
        click(&mut flow, field, word);
        assert!(!flow.missing().contains(&choice(field)), "{field}: {:?}", flow.missing());
    }
    // In the order of the questions, and not beside what names the same video: a file in the way, two videos with one
    // name, and a disc without a movie. What the copy is deleted for is not asked.
    let mut doc = too_short_beside_another();
    let mut rip = damaged();
    doc.points.append(&mut rip.points);
    let mut flow = Flow::new(doc);
    assert_eq!(flow.missing(), [choice(FIRST_TITLE), choice(DAMAGE_ID)]);
    click(&mut flow, SECOND_ID, "feature");
    assert_eq!(flow.missing(), [Missing::SameName(vec![KEY.to_string(), RIVAL.to_string()]), choice(DAMAGE_ID)]);
    click(&mut flow, DAMAGE_ID, DELETE);
    assert_eq!(flow.missing(), []);
    let mut unsaid = too_short_beside_another();
    unsaid.titles[1].items[0].stands = "episode".to_string();
    assert_eq!(Flow::new(unsaid).missing(), [Missing::Video]);
    let (disc, record) = show::three();
    let mut three = show::sheet(&record, &disc, &show::Given::default());
    let first = show::key(&disc, 0);
    let held = crate::decision::UnlistedEpisode { season: 3, episodes: vec![1], listed: Some(0) };
    three.points[0].facts.push(Fact::Unlisted { title: first.clone(), held });
    let row = format!("{first} episode");
    let mut flow = Flow::new(three);
    assert!(matches!(&flow.missing()[..], [Missing::Episodes(titles)] if titles.contains(&first)));
    // The episodes are numbered by what was passed. The number that may be wrong is still to be chosen.
    next(&mut flow);
    assert_eq!(flow.missing(), [choice(&row)]);
    flow.take_back(&row);
    assert!(!flow.missing().contains(&choice(&row)), "{:?}", flow.missing());
    // A video that gives way to the file that is there has its answer.
    let (mut doc, mut file) = (too_short_beside_another(), file_in_the_way());
    doc.points.append(&mut file.points);
    doc.titles[0].items.extend(file.titles.remove(0).items.into_iter().filter(|item| item.id == FILE));
    let mut flow = Flow::new(doc);
    assert_eq!(flow.missing(), [choice(FIRST_TITLE), Missing::FileInTheWay(KEY.to_string())]);
    click(&mut flow, FILE, KEEP_OLD);
    assert!(!flow.missing().contains(&choice(FIRST_TITLE)), "{:?}", flow.missing());
    // A video that is not in the copy offers no answer, so none is asked for.
    let mut gone = episode_unlisted();
    let row = gone.titles.iter_mut().find(|title| title.key == "t02-00803").unwrap();
    row.missing_from_copy = true;
    assert_eq!(field(&Flow::new(gone.clone()), unlisted).choices, []);
    assert!(!Flow::new(gone).missing().contains(&choice(unlisted)));

    // Every one of them is a field of an open question that offers answers.
    for (name, doc) in documents() {
        let flow = Flow::new(doc);
        let asked: Vec<Question> = flow.questions().into_iter().filter(|question| question.open).collect();
        let has = |id: &str| asked.iter().flat_map(|asked| &asked.fields).any(|field| {
            field.id == id && field.must_choose && !field.choices.is_empty()
        });
        for lacks in flow.missing() {
            assert!(!matches!(&lacks, Missing::Choice(id) if !has(id)), "{name}: {lacks:?}");
        }
        // And each such field is named, but where the copy is deleted.
        let choices = asked.iter().flat_map(|asked| asked.fields.iter().map(move |field| (&asked.titles, field)));
        for (titles, field) in choices.filter(|(_, field)| field.must_choose && !field.choices.is_empty()) {
            let named = flow.missing().iter().any(|lacks| match lacks {
                Missing::Choice(id) => *id == field.id,
                Missing::Episodes(keys) | Missing::SameName(keys) => keys.iter().any(|key| field.id.starts_with(key)),
                Missing::FileInTheWay(key) => field.id == format!("{key} collision"),
                Missing::Video => titles.iter().any(|key| field.id == format!("{key} title")),
                _ => false,
            });
            assert!(named, "{name}: {} in {:?}", field.id, flow.missing());
        }
    }
}

/// Next or Enter takes what is proposed also where it may be bad, as `lazymkvctl` does. It is sent, but it does not
/// count as chosen (RF-R15): only the user's own word does, the same one too.
#[test]
fn what_was_only_passed_does_not_count_where_it_may_be_bad() {
    let all: BTreeMap<&str, ReviewDoc> = documents().into_iter().collect();
    for (name, id, word) in [
        ("too short beside another", FIRST_TITLE, "feature"),
        ("an unlisted episode", "t02-00803 episode", "4"),
    ] {
        let lacks = Missing::Choice(id.to_string());
        let mut flow = Flow::new(all[name].clone());
        assert!(field(&flow, id).must_choose, "{name}");
        flow.accept(id).unwrap();
        assert_eq!(flow.given(id), Some(&Given { word: word.to_string(), by: By::Proposal }), "{name}");
        assert!(flow.missing().contains(&lacks), "{name}: {:?}", flow.missing());
        flow.answer(id, word, By::User).unwrap();
        assert!(!flow.missing().contains(&lacks), "{name}: {:?}", flow.missing());
    }
}

// ---- A disc in the library ----

#[test]
fn one_in_the_library_has_to_be_changed() {
    let disc = movie::film_disc();
    let filed = || movie::sheet(&movie::filed_record(&disc), &disc, false);
    let mut flow = Flow::new(filed());
    assert!(flow.questions().iter().all(|question| !question.open) && !flow.questions().is_empty());
    assert_eq!((flow.changes(), refused(flow.approval())), (false, (RefusalCode::NothingChanged, None)));
    // What stands, clicked or passed, is no change.
    next(&mut flow);
    assert_eq!((flow.changes(), flow.missing()), (false, vec![]));
    let stands = proposed(&flow, SUB_9).unwrap();
    click(&mut flow, SUB_9, &stands);
    click(&mut flow, IDENTITY_ID, "movie 1");
    assert_eq!((flow.changes(), refused(flow.approval()).0), (false, RefusalCode::NothingChanged));
    click(&mut flow, SUB_9, "sdh");
    assert!(flow.changes());
    assert_eq!(flow.approval().unwrap()["action"], "refinalise");
    let mut flow = Flow::new(filed());
    click(&mut flow, IDENTITY_ID, "movie 2");
    assert!(flow.changes());
    // The folder it is in is none, another one is.
    let names = [folders::BY_HAND, folders::A_YEAR_OFF];
    let mut flow = Flow::new(folders::filed_doc(&folders::answered(Some(names[0]), &names)));
    assert_eq!(proposed(&flow, FOLDER_ID).as_deref(), Some("1"));
    click(&mut flow, FOLDER_ID, "1");
    assert!(!flow.changes());
    click(&mut flow, FOLDER_ID, "2");
    assert_eq!((flow.changes(), flow.moves_folder()), (true, true));
    // Of a show the season, and a number, but not the one that is shown.
    let mut mapped = show::mapped().1;
    mapped.held = HeldAs::Filed;
    let rows: Vec<String> = mapped.titles.iter().map(|title| format!("{} episode", title.key)).collect();
    // Also while its season is not known, so that no word could be sent for it.
    let mut unseasoned = mapped.clone();
    unseasoned.show.as_mut().unwrap().season = None;
    unseasoned.titles[0].episode.as_mut().unwrap().season = None;
    let mut flow = Flow::new(unseasoned);
    click(&mut flow, &rows[0], "1");
    assert!(!flow.changes());
    let mut flow = Flow::new(mapped);
    next(&mut flow);
    click(&mut flow, &rows[0], "s3e1");
    assert!(!flow.changes());
    click(&mut flow, &rows[0], "7");
    assert!(flow.changes());
}

// ---- The words, and the engine's own check ----

#[test]
fn a_word_that_is_no_answer_is_refused_and_changes_nothing() {
    let (disc, record) = show::three();
    let three = show::sheet(&record, &disc, &show::Given::default());
    let row = format!("{} episode", show::key(&disc, 0));
    let one_folder = || folders::held_doc(&folders::asked_with(&["A"]));
    let mut lacking = whole_movie(&[ReviewReason::TitleAmbiguous]);
    lacking.titles[0].missing_from_copy = true;
    let cases = [
        (subtitles_asked(true), IDENTITY_ID, "7", RefusalCode::NotAnIdentity, IDENTITY_ID),
        (subtitles_asked(true), "t09-00001 sub 1", "sdh", RefusalCode::NotOnSheet, "t09-00001 sub 1"),
        (subtitles_asked(true), SEASON_ID, "1", RefusalCode::NotOnSheet, SEASON_ID),
        (subtitles_asked(true), DAMAGE_ID, USE, RefusalCode::NotOnSheet, DAMAGE_ID),
        (subtitles_asked(true), FOLDER_ID, "1", RefusalCode::NotOnSheet, FOLDER_ID),
        (subtitles_asked(true), SUB_9, "keep", RefusalCode::NotAChoice, SUB_9),
        (subtitles_asked(true), FIRST_TITLE, "cut", RefusalCode::VersionNeedsName, FIRST_TITLE),
        (subtitles_asked(true), FIRST_TITLE, EXTRA, RefusalCode::NotAChoice, FIRST_TITLE),
        (one_folder(), FOLDER_ID, "2", RefusalCode::FolderNotInList, FOLDER_ID),
        (one_folder(), FOLDER_ID, LOOK_AGAIN, RefusalCode::FolderNotInList, FOLDER_ID),
        (damaged(), DAMAGE_ID, "yes", RefusalCode::NotAChoice, DAMAGE_ID),
        (three.clone(), SEASON_ID, "x", RefusalCode::NotASeason, SEASON_ID),
        (three.clone(), FIRST_ID, "0", RefusalCode::NotAFirst, FIRST_ID),
        (three, row.as_str(), "x", RefusalCode::NotAnEpisode, row.as_str()),
        (lacking, FIRST_TITLE, "feature", RefusalCode::NotCopied, KEY),
    ];
    for (doc, field, word, code, about) in cases {
        let mut flow = Flow::new(doc);
        assert_eq!(refused(flow.answer(field, word, By::User)), (code, at(about)), "{field}={word}");
        assert!(flow.given.is_empty(), "{field}={word}");
    }
    // Next where nothing is proposed: what is missing, in the same words.
    let accept = |doc: ReviewDoc, field: &str| refused(Flow::new(doc).accept(field));
    assert_eq!(accept(movie::rivals_with(119), SECOND_ID), (RefusalCode::VersionNeedsName, at(SECOND_ID)));
    let identity = accept(movie::identity_sheet(&movie::film_disc()), IDENTITY_ID);
    assert_eq!(identity, (RefusalCode::NeedsAnAnswer, at(IDENTITY_ID)));
    let (disc, record, given) = show::numberless("MADE_UP_S1_D3");
    let first = show::key(&disc, 0);
    let row = accept(show::sheet(&record, &disc, &given), &format!("{first} episode"));
    assert_eq!(row, (RefusalCode::NeedsAnEpisode, at(&first)));
}

/// The words that a program can give for `choice` of `field`: the ones that go on, with what follows them.
fn typed(field: &Field) -> Vec<String> {
    let mut words: Vec<String> = field
        .choices
        .iter()
        .map(|choice| match choice.does {
            Does::Version => "cut Extended Cut".to_string(),
            Does::Episode => "21".to_string(),
            _ => choice.word.clone(),
        })
        .collect();
    words.extend(match field.id.as_str() {
        SEASON_ID => vec!["3".to_string(), "5".to_string()],
        FIRST_ID => vec!["7".to_string()],
        IDENTITY_ID => ["movie 1", "movie 900009", "tv 900009", "tv 900401"].map(str::to_string).to_vec(),
        _ => vec![],
    });
    words
}

/// Whether `missing` says what the engine refuses with `code`. A folder that is not picked, a library folder that is
/// not set and a file in the way are no refusal: the engine takes the answers and holds the job again.
fn explains(missing: &Missing, code: RefusalCode) -> bool {
    let codes: &[RefusalCode] = match missing {
        Missing::Identity => &[RefusalCode::NeedsAnAnswer],
        Missing::Folder | Missing::NoLibraryFolder(_) | Missing::FileInTheWay(_) => &[],
        Missing::Season => &[RefusalCode::NeedsASeason, RefusalCode::NotAnEpisode],
        Missing::Episodes(_) => &[RefusalCode::NeedsAnEpisode, RefusalCode::OtherSeason],
        Missing::Video => &[RefusalCode::NothingKept, RefusalCode::NoMovieYet, RefusalCode::NeedsAnAnswer],
        Missing::SameName(_) => &[RefusalCode::SameName, RefusalCode::SameEpisode],
        Missing::OwnSound(_) => &[RefusalCode::NoSound],
        // The engine takes what stands for a yes.
        Missing::Choice(_) => &[],
    };
    codes.contains(&code)
}

/// What `approval` gives is the engine's to take: it passes its check, every word that the user named can be read
/// again, and every word that the user clicked is among them (`every_click_is_sent`). What it refuses, `missing`,
/// `deletes`, `wants` or `changes` says too, and for the same thing. Returns whether it was not refused.
fn passes(name: &str, flow: &Flow) -> bool {
    let doc = flow.doc();
    assert!(doc.cannot_refile.is_none(), "{name}");
    let payload = match flow.approval() {
        Ok(payload) => payload,
        Err(refusal) => {
            let code = refusal.code.unwrap_or_else(|| panic!("{name}: {refusal:?}"));
            // Nothing is refused without a reason that a program can ask for before it sends the request.
            let missing = flow.missing();
            let said = match code {
                RefusalCode::NothingChanged => doc.held == HeldAs::Filed && !flow.changes(),
                RefusalCode::NothingKept if flow.deletes() => true,
                // The sheet in hand is another work's, so it does not take what is said of this one.
                RefusalCode::OtherKind => flow.wants().is_some(),
                _ => missing.iter().any(|each| explains(each, code)),
            };
            assert!(said, "{name}: {refusal:?}, and missing is {missing:?}\n{:?}", flow.given);
            return false;
        }
    };
    let sent = overrides_in(&payload);
    let checked = check_after(doc, &Overrides::default(), &sent);
    assert_eq!(checked, Ok(()), "{name}: {payload}");
    let named = named_in(&payload);
    let read = answers_of(doc, &named.clone().into_iter().collect::<Vec<(String, String)>>());
    assert!(read.is_ok(), "{name}: {named:?} gives {read:?}");
    assert!(named.values().all(|word| !OWN.contains(&word.as_str())), "{name}: {named:?}");
    every_click_is_sent(name, flow, &sent, &named);
    true
}

/// The words that only a `Flow` has.
const OWN: [&str; 8] = [GO_ON, DELETE_AND_REMEMBER, LOOK_AGAIN, USE, ANOTHER_MOVIE, DELETE, KEEP_OLD, AS_IT_IS];

/// Each word that the user clicked is in the request as the user's, for a group in each of its titles. Not there are
/// only the flow's own words, the first episode, which the rows' numbers say, a folder of another movie, and the
/// answers about the sound, the subtitles and the file of a video that is left out.
fn every_click_is_sent(name: &str, flow: &Flow, sent: &Overrides, named: &BTreeMap<String, String>) {
    let doc = flow.doc();
    // By the request itself: the role in it, else what the title stands or starts as.
    let is_out = |title: &DocTitle| {
        let given = sent.titles.iter().find(|entry| entry.title == title.scan_title);
        let row = row_of(title).map(|row| (row.stands.clone(), flow.row(title, row).proposed));
        match (given, row) {
            (Some(entry), _) => matches!(entry.role, TitleRole::Ignored | TitleRole::Extra),
            (None, Some((stands, proposed))) => {
                let out = |word: &str| [NOT_WANTED, EXTRA].contains(&word);
                doc.held == HeldAs::AfterCopy || out(&stands) || proposed.is_some_and(|word| out(&word))
            }
            (None, None) => false,
        }
    };
    let clicked = flow.given.iter().filter(|(field, given)| given.by == By::User && *field != FIRST_ID);
    for (field, given) in clicked {
        if given.word == KEEP_OLD {
            let row = field.replace(" collision", if doc.show.is_some() { " episode" } else { " title" });
            assert_eq!(named.get(&row).map(String::as_str), Some(NOT_WANTED), "{name}: {field}");
        }
        if OWN.contains(&given.word.as_str()) {
            continue;
        }
        // A folder that was found for one movie says nothing about another one.
        if field == FOLDER_ID && flow.identity() != doc.built_for.as_ref().and_then(|built| built.identity) {
            continue;
        }
        let as_one = |point: &&Point| {
            point.group.len() > 1 && point.items.contains(field) && flow.is_asked_as_one(point)
        };
        let of_the_group = doc.points.iter().find(as_one).map(|point| {
            let places = point.group.iter().flat_map(|key| positions(doc, point, key));
            let theirs = places.filter(|(first, _)| first == field).map(|(_, id)| id);
            // One that has its own answer has not the group's.
            theirs.filter(|id| id == field || !flow.given.contains_key(id)).collect()
        });
        for id in of_the_group.unwrap_or_else(|| vec![field.clone()]) {
            let left = flow.item(&id).is_some_and(|(title, item)| match item.kind {
                ItemKind::Title | ItemKind::Episode => flow.keeps_the_old(&title.key),
                _ => is_out(title),
            });
            let word = &given.word;
            assert_eq!(named.get(&id) == Some(word), !left, "{name}: {id}={word} in {named:?}");
        }
    }
}

#[test]
fn every_request_passes_the_engine_s_own_check() {
    let (mut passed, mut refused) = (0, 0);
    let mut count = |ok: bool| if ok { passed += 1 } else { refused += 1 };
    for (name, doc) in documents() {
        count(passes(name, &Flow::new(doc.clone())));
        let mut through = Flow::new(doc.clone());
        next(&mut through);
        count(passes(name, &through));
        for field in fields(&Flow::new(doc.clone())) {
            for word in typed(&field) {
                // The answer alone, before Next on every other question, and after it.
                let said = format!("{name}: {}={word}", field.id);
                let mut alone = Flow::new(doc.clone());
                click(&mut alone, &field.id, &word);
                count(passes(&said, &alone));
                next(&mut alone);
                count(passes(&said, &alone));
                let mut last = through.clone();
                click(&mut last, &field.id, &word);
                count(passes(&said, &last));
            }
        }
    }
    assert!(passed > 500, "{passed} passed, {refused} were refused");
}

/// The same for what `take_back`, `one_by_one` and `renew` leave of the answers.
#[test]
fn every_state_passes_it_too() {
    let documents = documents();
    for (name, doc) in &documents {
        for field in fields(&Flow::new(doc.clone())) {
            for word in typed(&field) {
                let said = format!("{name}: {}={word}", field.id);
                let mut flow = Flow::new(doc.clone());
                click(&mut flow, &field.id, &word);
                next(&mut flow);
                let mut back = flow.clone();
                back.take_back(&field.id);
                passes(&format!("{said}, taken back"), &back);
                next(&mut back);
                passes(&format!("{said}, taken back and passed"), &back);
                let mut again = flow.clone();
                again.renew(doc.clone());
                passes(&format!("{said}, the same sheet"), &again);
                for group in flow.questions().iter().filter(|question| question.titles.len() > 1) {
                    let mut each = flow.clone();
                    each.one_by_one(&group.id);
                    passes(&format!("{said}, one by one"), &each);
                    // One of them gets another answer, or none.
                    for track in fields(&each) {
                        let Some(other) = typed(&track).pop() else { continue };
                        let (id, mut differs) = (&track.id, each.clone());
                        click(&mut differs, id, &other);
                        passes(&format!("{said}, one by one, {id}={other}"), &differs);
                        differs.take_back(id);
                        passes(&format!("{said}, one by one, {id} taken back"), &differs);
                    }
                }
            }
        }
    }
    // Every sheet after every other one: whatever became of the job, the answers that stay can be sent.
    let (mut passed, mut refused) = (0, 0);
    for (name, doc) in &documents {
        for round in 0..3 {
            let mut flow = Flow::new(doc.clone());
            for (at, field) in fields(&flow).iter().enumerate() {
                let words = typed(field);
                if let Some(word) = words.get((at + round) % words.len().max(1)) {
                    // An answer can take the question of a later one away.
                    let _ = flow.answer(&field.id, word, By::User);
                }
            }
            for (other, next_doc) in &documents {
                let mut renewed = flow.clone();
                renewed.renew(next_doc.clone());
                let said = format!("{name}, round {round}, then {other}");
                if passes(&said, &renewed) { passed += 1 } else { refused += 1 }
                next(&mut renewed);
                passes(&format!("{said}, passed"), &renewed);
            }
        }
    }
    assert!(passed > 1000, "{passed} passed, {refused} were refused");
}

/// Two answers of two fields together, on the documents with the most to answer.
#[test]
fn every_two_answers_pass_it_too() {
    let of_these = ["everything, all", "rivals, one fits", "two versions, one file there", "too short beside another"];
    let more = ["whole movie, not sure", "special sound", "a folder and a file", "a suggested episode's file"];
    for (name, doc) in documents() {
        if !of_these.contains(&name) && !more.contains(&name) {
            continue;
        }
        let answers: Vec<(String, String)> = fields(&Flow::new(doc.clone()))
            .iter()
            .flat_map(|field| typed(field).into_iter().map(|word| (field.id.clone(), word)))
            .collect();
        let mut through = Flow::new(doc);
        next(&mut through);
        for (at, (first, word)) in answers.iter().enumerate() {
            for (second, other) in answers[at + 1..].iter().filter(|(second, _)| second != first) {
                let mut flow = through.clone();
                click(&mut flow, first, word);
                // The first answer can take the second one's question away.
                if flow.answer(second, other, By::User).is_ok() {
                    passes(&format!("{name}: {first}={word}, {second}={other}"), &flow);
                }
            }
        }
    }
}

#[test]
fn the_stamp_goes_with_every_request() {
    let mut doc = file_in_the_way();
    doc.stamp = Some("5b0f8a3c".to_string());
    let mut flow = Flow::new(doc);
    click(&mut flow, FILE, "keep_both");
    let mut sent = flow.approval().unwrap();
    assert!(sent.as_object_mut().unwrap().remove("overrides").is_some());
    let named = json!({(FILE): "keep_both"});
    assert_eq!(sent, json!({"job": "job-1", "action": "approve", "stamp": "5b0f8a3c", "named": named}));
    assert_eq!(flow.discard(), json!({"job": "job-1", "stamp": "5b0f8a3c"}));
}
