//! Tests of the page as one value: the list, the sign, and the questions about the movie, the folder and the versions.
//! Those about the tracks, a file in the way and a damaged copy are in files of their own, and so is the last page with
//! the second question.

mod file;
mod last;
mod tracks;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use lazymkv_core::lookup::tmdb::TmdbKind;
use lazymkv_core::lookup::Kind;
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review_doc::{IdentityCandidate, FOLDER_ID, IDENTITY_ID};
use lazymkv_core::review_facts::Fact;
use lazymkv_core::review_flow::{By, Missing, COPIED_ID, DAMAGE_ID, WHOLE_ID};
use lazymkv_core::review_words;

use super::movie::{address, found_nothing, SEARCH};
use super::samples::{all_pages, document, Sample, FILES};
use super::versions::version_word;
use super::*;

const TITLES: QuestionId = QuestionId::Titles;

/// The field of the video `number`: what it is.
fn row(number: u32) -> String {
    format!("{} title", key(number))
}

fn key(number: u32) -> String {
    format!("t{number:02}-{:05}", 800 + number)
}

/// The group of `field`.
fn group<'a>(asked: &'a Asked, field: &str) -> &'a Group {
    let mut groups = asked.open.iter();
    groups.find(|group| group.field == field).unwrap_or_else(|| panic!("no group {field} in {asked:?}"))
}

/// The words of the answers that are chosen in `group`.
fn chosen(group: &Group) -> Vec<&str> {
    group.answers.iter().filter(|answer| answer.chosen).map(|answer| answer.word.as_str()).collect()
}

/// The words of the answers that have lazymkv's mark.
fn guesses(group: &Group) -> Vec<&str> {
    group.answers.iter().filter(|answer| answer.guess).map(|answer| answer.word.as_str()).collect()
}

fn answer<'a>(group: &'a Group, word: &str) -> &'a AnswerLine {
    let mut answers = group.answers.iter();
    answers.find(|answer| answer.word == word).unwrap_or_else(|| panic!("no answer {word} in {group:?}"))
}

/// What "Your answer" says of the sample `name` at its first question.
fn says(name: &str) -> String {
    Sample::opened(name).asked().your_answer
}

fn candidate(kind: TmdbKind, id: i64, title: &str, year: Option<i32>) -> IdentityCandidate {
    IdentityCandidate { kind, id, title: title.to_string(), year, last_filed: false, by_label: false }
}

// ---- Around the question ----

#[test]
fn every_sample_is_in_the_list_of_samples() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/review/samples");
    let files = std::fs::read_dir(folder).expect("the samples");
    let there: BTreeSet<String> = files.map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
    let listed: BTreeSet<String> = FILES.iter().map(|(name, _)| format!("{name}.json")).collect();
    assert_eq!(there, listed);
}

#[test]
fn the_list_names_every_question_and_the_end() {
    // The first two are answered, the first by a click and the second with Next. In any other folder than the new one
    // no file would be in the way.
    let mut page = Sample::opened("everything").answered(FOLDER_ID, "new");
    [row(1), row(2)].iter().for_each(|row| page.flow.accept(row).unwrap());
    let ids: Vec<QuestionId> = page.flow.questions().into_iter().map(|question| question.id).collect();
    page.at = Step::Question(ids[2].clone());
    page.reached = ids[..3].to_vec();

    let list = page.list();
    let shown: Vec<(&str, &str)> = list.iter().map(|line| (line.name.as_str(), line.under)).collect();
    let expected = [
        ("Which folder?", "Answered"),
        ("Which version?", "Answered"),
        ("Sound, video 1", "Now"),
        ("Sound, video 2", "Next"),
        ("Subtitles, video 1", "Next"),
        ("Subtitles, video 2", "Next"),
        ("A file in the way, video 1", "Next"),
        ("A damaged copy", "Next"),
        ("Look it over", "Then lazymkv goes on"),
    ];
    assert_eq!(shown, expected);
    let steps: Vec<Step> = ids.iter().cloned().map(Step::Question).chain([Step::LookItOver]).collect();
    assert_eq!(list.iter().map(|line| line.step.clone()).collect::<Vec<_>>(), steps);
    let marks = |of: fn(&ListLine) -> bool| list.iter().map(of).collect::<Vec<bool>>();
    assert_eq!(marks(|line| line.now), [false, false, true, false, false, false, false, false, false]);
    assert_eq!(marks(|line| line.done), [true, true, false, false, false, false, false, false, false]);
    assert_eq!(marks(|line| line.can_go), [true, true, false, false, false, false, false, false, false]);

    // Back at the first one: what was reached and has no answer can be opened, what was not reached can't.
    page.at = Step::Question(ids[0].clone());
    let list = page.list();
    assert_eq!((list[0].under, list[0].can_go), ("Now", false));
    assert_eq!((list[2].under, list[2].done, list[2].can_go), ("Next", false, true));
    assert_eq!((list[3].under, list[3].can_go), ("Next", false));

    // One of the videos has no answer yet.
    page.flow.take_back(&row(2));
    assert_eq!((page.list()[1].under, page.list()[1].done), ("Next", false));

    // At the end, and the end once everything has an answer.
    let end = Sample { at: Step::LookItOver, ..Sample::opened("one-folder").answered(FOLDER_ID, "1") };
    let last = end.list().pop().unwrap();
    assert_eq!((last.name.as_str(), last.under, last.now, last.can_go), ("Look it over", "Now", true, false));
    let before = Sample::opened("one-folder").answered(FOLDER_ID, "1");
    assert!(before.list()[1].can_go);

    // Which movie it is has no answer yet also where there is nothing to pick from. A video that takes no answer keeps
    // no question open.
    let nothing_to_pick = Sample { at: Step::LookItOver, ..Sample::opened("no-name") };
    assert_eq!((nothing_to_pick.list()[0].under, nothing_to_pick.list()[0].done), ("Next", false));
    let mut videos = Sample { at: Step::LookItOver, ..Sample::opened("dvd-copy") };
    (1..=4).for_each(|video| videos.flow.accept(&row(video)).unwrap());
    assert_eq!((videos.list()[0].under, videos.list()[0].done), ("Answered", true));
}

// "Answered" stands only where the answers would be taken.

const NEXT: (&str, bool) = ("Next", false);
const ANSWERED: (&str, bool) = ("Answered", true);

/// What the list says of the first question once the page is at its end.
fn at_the_end(page: &Sample) -> (&'static str, bool) {
    let first = Sample { at: Step::LookItOver, ..page.clone() }.list().remove(0);
    (first.under, first.done)
}

#[test]
fn two_videos_as_the_movie_are_no_answer() {
    let page = Sample::opened("versions").answered(&row(1), "feature").answered(&row(2), "feature");
    let page = page.answered(&row(3), "not_wanted");
    assert_eq!(page.flow.missing(), [Missing::SameName(vec![key(1), key(2)])]);
    assert_eq!(at_the_end(&page), NEXT);
    assert_eq!(at_the_end(&page.answered(&row(2), "not_wanted")), ANSWERED);
}

#[test]
fn no_video_as_the_movie_is_no_answer() {
    let page = Sample::opened("whole-copy");
    let page = (1..5).fold(page, |page, number| page.answered(&row(number), "not_wanted"));
    assert_eq!(page.flow.missing(), [Missing::Video]);
    assert_eq!(at_the_end(&page), NEXT);
    assert_eq!(at_the_end(&page.answered(&row(2), "feature")), ANSWERED);
}

/// Where extras are kept and lazymkv has no favourite, nothing is proposed and each video can stay open. One of them
/// has to be the movie all the same.
#[test]
fn a_look_at_the_videos_is_no_answer() {
    let mut doc = document("whole-copy");
    doc.extras_kept = true;
    doc.titles.iter_mut().for_each(|title| title.seconds = None);
    let page = Sample::of(doc);
    assert_eq!(page.asked().your_answer, "Your answer: nothing is chosen yet.");
    assert_eq!(at_the_end(&page), NEXT);
    assert_eq!(at_the_end(&page.answered(&row(1), "feature")), ANSWERED);
}

/// "Another version" is pressed over an answer, and has no name or one that was not taken.
#[test]
fn a_version_that_is_not_taken_is_no_answer() {
    let page = Sample::opened("versions").answered(&row(1), "feature").answered(&row(2), "cut Extended Cut");
    let page = page.answered(&row(3), "not_wanted");
    assert_eq!(at_the_end(&page), ANSWERED);
    let typed = |number: u32, name: &str| {
        at_the_end(&Sample { typed: BTreeMap::from([(row(number), name.to_string())]), ..page.clone() })
    };
    assert_eq!([typed(3, ""), typed(3, "Long"), typed(2, ""), typed(2, "Long")], [NEXT; 4]);
    // The name that the answer has already is no other answer, and a video without answers takes no version.
    assert_eq!([typed(2, " Extended Cut "), typed(4, "Long")], [ANSWERED; 2]);
}

/// Where the user is led for something that is missing.
#[test]
fn what_is_missing_belongs_to_its_question() {
    let of = |name: &str, missing: Missing| {
        let questions = Sample::opened(name).flow.questions();
        question_of(&questions, &missing).map(|question| question.id.clone())
    };
    let keys = |numbers: &[u32]| numbers.iter().map(|number| key(*number)).collect::<Vec<String>>();
    assert_eq!(of("unknown", Missing::Identity), Some(QuestionId::Identity));
    let mut page = Sample::opened("everything").answered(FOLDER_ID, "new");
    page.flow.accept(&row(1)).unwrap();
    let mut questions = page.flow.questions();
    let rows = [
        (Missing::Folder, Some(QuestionId::Folder)),
        (Missing::Video, Some(TITLES)),
        (Missing::SameName(keys(&[1, 2])), Some(TITLES)),
        (Missing::FileInTheWay(key(1)), Some(QuestionId::Collision(key(1)))),
        (Missing::OwnSound(key(1)), Some(QuestionId::Sound(key(1)))),
        (Missing::OwnSound(key(2)), Some(QuestionId::Sound(key(2)))),
        (Missing::Choice(DAMAGE_ID.to_string()), Some(QuestionId::Damage)),
        (Missing::Choice(row(1)), Some(TITLES)),
        // What this disc does not ask, and what no question answers.
        (Missing::Identity, None),
        (Missing::FileInTheWay(key(9)), None),
        (Missing::Choice("t09-00809 title".to_string()), None),
        (Missing::NoLibraryFolder(Kind::Movie), None),
    ];
    for (missing, expected) in rows {
        assert_eq!(question_of(&questions, &missing).map(|question| question.id.clone()), expected, "{missing:?}");
    }
    // Videos that are asked about as one have the first one's key in the question's ID.
    questions.retain(|question| question.id != QuestionId::Sound(key(2)));
    let sound = questions.iter_mut().find(|question| question.id == QuestionId::Sound(key(1))).unwrap();
    sound.titles = keys(&[1, 2]);
    let theirs = question_of(&questions, &Missing::OwnSound(key(2))).unwrap();
    assert_eq!(theirs.id, QuestionId::Sound(key(1)));
    // A show has one question for all of these.
    let of_a_show = [Missing::Season, Missing::Episodes(keys(&[1])), Missing::Video, Missing::SameName(keys(&[1, 2]))];
    for missing in of_a_show {
        assert_eq!(of("a-show", missing.clone()), Some(QuestionId::Episodes), "{missing:?}");
    }
    assert_eq!(of("too-short", Missing::Choice(WHOLE_ID.to_string())), Some(TITLES));
}

/// A disc with one video names none, and the short movie has a line of its own.
#[test]
fn the_list_names_a_question_by_what_it_asks() {
    let names = |name: &str| Sample::opened(name).list().into_iter().map(|line| line.name).collect::<Vec<_>>();
    assert_eq!(names("kettles"), ["Subtitles", "Look it over"]);
    assert_eq!(names("tracks"), ["Sound", "Subtitles", "Look it over"]);
    assert_eq!(names("too-short"), ["The whole movie?", "Look it over"]);
    assert_eq!(names("file-there"), ["A file in the way", "Look it over"]);
    assert_eq!(names("copied-as-a-show"), ["Which movie?", "Which version?", "Look it over"]);
    // The short name of a show's own question is still to come; until then the question itself stands there.
    assert_eq!(names("a-show"), ["Which episodes are these?", "Look it over"]);
    assert_eq!(names("nothing-asked"), ["Look it over"]);
}

#[test]
fn the_sign_has_the_disc_until_the_movie_is_known() {
    let small = |page: &Sample| page.sign().small;
    let unknown = Sample::opened("unknown");
    let sign = unknown.sign();
    assert_eq!(sign.small, "The disc \"KETTLES\" · question 1 of 1");
    assert_eq!(sign.title, "Which movie or show is this?");
    assert_eq!((sign.line.as_str(), sign.lit), ("", true));
    assert_eq!(unknown.reads(), "Question 1 of 1. Which movie or show is this?");
    assert_eq!(small(&Sample::opened("no-name")), "The disc in drive E · question 1 of 1");
    // The other names that the status page has for a disc.
    let others = [("the disc that was in drive E", "The disc that was in drive E"), ("your disc", "Your disc")];
    for (called, expected) in others {
        let disc = PressedDisc { title: called.to_string(), ..PressedDisc::default() };
        assert_eq!(small(&Sample { disc, ..unknown.clone() }), format!("{expected} · question 1 of 1"));
    }

    // A guess is no answer. Next on it is one.
    let mut guessed = Sample::opened("guessed");
    assert_eq!(small(&guessed), "The disc \"KETTLES\" · question 1 of 1");
    guessed.flow.accept(IDENTITY_ID).unwrap();
    assert_eq!(small(&guessed), "Seven Quiet Kettles · question 1 of 1");
    // An answer names it, from the list or from the search; an address has no name yet.
    let picked = unknown.clone().answered(IDENTITY_ID, "movie 900004");
    assert_eq!(small(&picked), "Kettles at Sea · question 1 of 1");
    let found = Some(vec![candidate(TmdbKind::Movie, 900_010, "Paper\u{7} Lighthouse", Some(2001))]);
    let searched = Sample { found, ..unknown.clone() }.answered(IDENTITY_ID, "movie 900010");
    assert_eq!(small(&searched), "Paper Lighthouse · question 1 of 1");
    let by_address = unknown.answered(IDENTITY_ID, "movie 900011");
    assert_eq!(small(&by_address), "The disc \"KETTLES\" · question 1 of 1");
    // The document that is made for the answer has its name.
    let built = Sample::opened("too-long").answered(IDENTITY_ID, "movie 900001");
    assert_eq!(small(&built), "Seven Quiet Kettles · question 1 of 1");

    // The document knows it, and the page is at the end.
    assert_eq!(small(&Sample::opened("everything")), "Seven Quiet Kettles · question 1 of 8");
    let last = Sample { at: Step::LookItOver, ..Sample::opened("everything") };
    let sign = last.sign();
    assert_eq!((sign.small.as_str(), sign.title.as_str()), ("Seven Quiet Kettles", "Look it over"));
    assert_eq!(last.reads(), "Look it over");
}

/// Two videos can have the same questions about their tracks, so the sign says which one a question is about.
#[test]
fn the_sign_names_the_video_of_a_question() {
    let page = Sample::opened("everything").answered(FOLDER_ID, "new").answered(&row(1), "feature");
    let page = page.answered(&row(2), "cut Extended Cut");
    let questions = page.flow.questions();
    let all = questions.len();
    let mut seen = BTreeSet::new();
    for (at, question) in questions.iter().enumerate() {
        let page = page.clone().at(&question.id);
        let (small, title, reads) = (page.sign().small, page.sign().title, page.reads());
        let number = format!("uestion {} of {all}", at + 1);
        assert!(small.contains(&number) && reads.contains(&number), "{small}, {reads}");
        let without = [&small, &reads].map(|text| text.replace(&number, ""));
        assert!(seen.insert((without[0].clone(), title)), "{small}");
        assert!(seen.insert((without[1].clone(), String::new())), "{reads}");
    }
    assert_eq!((all, seen.len()), (8, 16));
    let second = page.clone().at(&QuestionId::Sound(key(2)));
    assert_eq!(second.sign().small, "Seven Quiet Kettles · video 2 · question 4 of 8");
    assert_eq!(second.reads(), format!("Question 4 of 8, video 2. {}", second.sign().title));
    let file = page.clone().at(&QuestionId::Collision(key(1)));
    assert_eq!(file.sign().small, "Seven Quiet Kettles · video 1 · question 7 of 8");
    // The question about the videos is about none of them, and the one about the copy has one answer for all of it.
    assert_eq!(page.clone().at(&TITLES).sign().small, "Seven Quiet Kettles · question 2 of 8");
    assert_eq!(page.at(&QuestionId::Damage).sign().small, "Seven Quiet Kettles · question 8 of 8");
    // A disc with one video names none.
    let tracks = Sample::opened("tracks");
    assert_eq!(tracks.sign().small, "Seven Quiet Kettles · question 1 of 2");
    assert!(tracks.reads().starts_with("Question 1 of 2. "), "{}", tracks.reads());
}

#[test]
fn a_guess_is_chosen_and_says_so() {
    let guessed = Sample::opened("guessed");
    let asked = guessed.asked();
    let movies = group(&asked, IDENTITY_ID);
    assert_eq!((chosen(movies), guesses(movies)), (vec!["movie 900001"], vec!["movie 900001"]));
    let other = guessed.answered(IDENTITY_ID, "movie 900005").asked();
    let movies = group(&other, IDENTITY_ID);
    assert_eq!((chosen(movies), guesses(movies)), (vec!["movie 900005"], vec!["movie 900001"]));

    let folder = Sample::opened("one-folder");
    let asked = folder.asked();
    let folders = group(&asked, FOLDER_ID);
    assert_eq!((chosen(folders), guesses(folders)), (vec!["1"], vec!["1"]));
    let other = folder.answered(FOLDER_ID, "new").asked();
    assert_eq!((chosen(group(&other, FOLDER_ID)), guesses(group(&other, FOLDER_ID))), (vec!["new"], vec!["1"]));

    // Nothing is proposed, so nothing is chosen.
    for name in ["unknown", "folders", "folder-gone"] {
        let asked = Sample::opened(name).asked();
        assert_eq!((chosen(&asked.open[0]), guesses(&asked.open[0])), (vec![], vec![]), "{name}");
        assert_eq!(asked.your_answer, "Your answer: nothing is chosen yet.", "{name}");
    }
}

#[test]
fn what_may_be_bad_is_not_chosen() {
    for (name, field) in [("too-short", WHOLE_ID), ("damaged", DAMAGE_ID), ("file-there", "t01-00801 collision")] {
        let mut page = Sample::opened(name);
        let asked = page.asked();
        assert_eq!(asked.open.len(), 1, "{name}: {asked:?}");
        let only = group(&asked, field);
        assert!(only.answers.len() >= 2, "{name}");
        assert_eq!((chosen(only), guesses(only)), (vec![], vec![]), "{name}");
        assert_eq!(asked.your_answer, "Your answer: nothing is chosen yet.", "{name}");
        // Next does not take it either. Were it passed all the same, it would still be no answer of the user.
        if page.flow.accept(field).is_ok() {
            assert_eq!(page.asked().your_answer, asked.your_answer, "{name}");
            assert!(!page.list()[0].done, "{name}");
        }
        let word = only.answers[0].word.clone();
        let asked = page.answered(field, &word).asked();
        assert_eq!(chosen(group(&asked, field)), [word], "{name}");
        assert_ne!(asked.your_answer, "Your answer: nothing is chosen yet.", "{name}");
    }

    // The movie is too short, and another video is long enough: only what may be wrong is open.
    let asked = Sample::opened("too-short-beside").asked();
    assert_eq!(chosen(group(&asked, &row(1))), Vec::<&str>::new());
    assert_eq!(chosen(group(&asked, &row(2))), ["not_wanted"]);
    assert_eq!(asked.your_answer, "Your answer: video 2 is left out.");
}

/// The short movie is one question with two answers, though its video has a row in the document too.
#[test]
fn a_short_movie_is_one_question() {
    let page = Sample::opened("too-short");
    let asked = page.asked();
    assert_eq!(page.sign().title, "Is this the whole movie?");
    assert_eq!(asked.said, ["This disc holds 1 h 46 min of a movie that runs 2 h 59 min. It may be one of two discs."]);
    let only = group(&asked, WHOLE_ID);
    assert_eq!(only.name, "Is this the whole movie?");
    let heads: Vec<&str> = only.answers.iter().map(|answer| answer.head.as_str()).collect();
    assert_eq!(heads, ["Yes, use it as it is.", "It is another movie."]);
    assert_eq!(only.play.as_ref().map(|play| play.label.as_str()), Some("Play the movie"));
    // What is wrong with the video that has no row of its own stands there too.
    let problems = vec![(row(1), "This video was not copied, so it can't be chosen.".to_string())];
    let asked = Sample { problems, ..page.clone() }.asked();
    assert!(group(&asked, WHOLE_ID).problem.is_some());
    // The video is left out: that is no longer what the question takes for granted, so it is shown.
    let asked = page.answered(&row(1), "not_wanted").asked();
    assert_eq!(chosen(group(&asked, &row(1))), ["not_wanted"]);
}

// ---- Which movie ----

#[test]
fn each_movie_says_what_it_is() {
    let mut doc = document("unknown");
    // Only a show can have this mark; no sample has it.
    doc.identity.candidates[2].last_filed = true;
    let page = Sample::of(doc);
    let asked = page.asked();
    let shown = |asked: &Asked| {
        let answers = group(asked, IDENTITY_ID).answers.clone();
        answers.into_iter().map(|each| (each.word, each.head, each.more.unwrap_or_default())).collect::<Vec<_>>()
    };
    let text = |word: &str, head: &str, more: &str| (word.to_string(), head.to_string(), more.to_string());
    let expected = [
        text("movie 900001", "Seven Quiet Kettles", "1994, movie."),
        text("tv 900002", "Seven Quiet Kettles", "2011, TV show."),
        text("tv 900003", "Marmalade Station", "2008, TV show. You added a disc of this show last."),
        text("movie 900004", "Kettles at Sea", "Movie. Found by the disc's label."),
    ];
    assert_eq!(shown(&asked), expected);
    let looks_up = |asked: &Asked| {
        let answers = group(asked, IDENTITY_ID).answers.clone();
        answers.into_iter().map(|each| (each.look_up.unwrap(), each.look_up_reads.unwrap())).collect::<Vec<_>>()
    };
    let addresses = looks_up(&asked);
    assert_eq!(addresses[0].0, "https://www.themoviedb.org/movie/900001");
    assert_eq!(addresses[0].1, "Look it up: Seven Quiet Kettles, 1994, in your browser");
    assert_eq!(addresses[1].0, "https://www.themoviedb.org/tv/900002");
    assert_eq!(addresses[3].1, "Look it up: Kettles at Sea, in your browser");
    // Only such letters are in an address that the app opens (`platform::links`).
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-._~:/+%".contains(letter);
    assert!(addresses.iter().all(|(address, _)| address.chars().all(is_plain)));
    assert_eq!(group(&asked, IDENTITY_ID).name, "Which movie or show is this?");
    assert_eq!(asked.said, ["lazymkv could not find out which movie or show this is."]);
    let foot = "lazymkv takes names from TMDb. If it is not there, answer later. Anyone can add it on themoviedb.org.";
    assert_eq!(asked.foot, [foot]);

    // What a search found takes the list's place, in the same words.
    let found = vec![
        candidate(TmdbKind::Movie, 900_010, "Paper Lighthouse", Some(2001)),
        candidate(TmdbKind::Tv, 900_011, "Paper Lighthouse", None),
    ];
    let searched = Sample { found: Some(found), ..page.clone() };
    let expected = [
        text("movie 900010", "Paper Lighthouse", "2001, movie."),
        text("tv 900011", "Paper Lighthouse", "TV show."),
    ];
    assert_eq!(shown(&searched.asked()), expected);
    assert_eq!(looks_up(&searched.asked())[1].0, "https://www.themoviedb.org/tv/900011");
    let picked = searched.clone().answered(IDENTITY_ID, "tv 900011").asked();
    assert_eq!(chosen(group(&picked, IDENTITY_ID)), ["tv 900011"]);
}

/// Whatever Next would take, or the user picked, stands in the list, also when a search brought other movies.
#[test]
fn the_chosen_movie_always_stands_in_the_list() {
    let words = |asked: &Asked| {
        let answers = group(asked, IDENTITY_ID).answers.iter();
        answers.map(|each| (each.word.clone(), each.head.clone(), each.chosen, each.guess)).collect::<Vec<_>>()
    };
    let line = |word: &str, head: &str, chosen, guess| (word.to_string(), head.to_string(), chosen, guess);
    let found = Some(vec![candidate(TmdbKind::Movie, 900_010, "Paper Lighthouse", Some(2001))]);
    let guessed = Sample { found, ..Sample::opened("guessed") };
    let the_guess = |chosen| line("movie 900001", "Seven Quiet Kettles", chosen, true);
    let the_found = |chosen| line("movie 900010", "Paper Lighthouse", chosen, false);
    assert_eq!(words(&guessed.asked()), [the_guess(true), the_found(false)]);
    // The guess stays where it was, so no line moves under the pointer.
    let picked = guessed.clone().answered(IDENTITY_ID, "movie 900010");
    assert_eq!(words(&picked.asked()), [the_guess(false), the_found(true)]);
    // One that was picked from the document's list before the search.
    let before = guessed.answered(IDENTITY_ID, "movie 900005");
    let expected = [the_guess(false), line("movie 900005", "The Kettles", true, false), the_found(false)];
    assert_eq!(words(&before.asked()), expected);

    // An address has no name, but it can be looked up and is the chosen one.
    let asked = Sample::opened("unknown").answered(IDENTITY_ID, "tv 900012").asked();
    let first = &group(&asked, IDENTITY_ID).answers[0];
    assert_eq!((first.head.as_str(), first.more.as_deref(), first.chosen), ("This one.", None, true));
    assert_eq!(first.look_up.as_deref(), Some("https://www.themoviedb.org/tv/900012"));
    assert_eq!(first.look_up_reads.as_deref(), Some("Look it up"));
    assert_eq!(group(&asked, IDENTITY_ID).answers.len(), 5);
}

/// The next search takes the list's place, and the movie that was picked from the one before keeps its name.
#[test]
fn a_movie_from_a_search_keeps_its_name() {
    let lighthouse = candidate(TmdbKind::Movie, 900_010, "Paper Lighthouse", Some(2001));
    let first = Sample { found: Some(vec![lighthouse.clone()]), ..Sample::opened("unknown") };
    let picked = Sample { picked: Some(lighthouse), ..first }.answered(IDENTITY_ID, "movie 900010");
    let second = vec![candidate(TmdbKind::Movie, 900_020, "The Copper Lid", Some(1988))];
    for (found, others) in [(Some(second), 1), (Some(Vec::new()), 4), (None, 4)] {
        let page = Sample { found, ..picked.clone() };
        let asked = page.asked();
        let answers = &group(&asked, IDENTITY_ID).answers;
        assert_eq!(answers.len(), 1 + others);
        let line = (answers[0].word.as_str(), answers[0].head.as_str(), answers[0].more.as_deref(), answers[0].chosen);
        assert_eq!(line, ("movie 900010", "Paper Lighthouse", Some("2001, movie."), true));
        let reads = answers[0].look_up_reads.as_deref();
        assert_eq!(reads, Some("Look it up: Paper Lighthouse, 2001, in your browser"));
        assert_eq!(asked.your_answer, "Your answer: this is the movie Paper Lighthouse from 2001.");
        assert_eq!(page.sign().small, "Paper Lighthouse · question 1 of 1");
        // Once another one is picked, nothing is left of it.
        let other = page.answered(IDENTITY_ID, "movie 900004");
        let asked = other.asked();
        assert!(group(&asked, IDENTITY_ID).answers.iter().all(|answer| answer.word != "movie 900010"));
        assert_eq!(asked.your_answer, "Your answer: this is the movie Kettles at Sea.");
    }
}

#[test]
fn a_search_says_what_came_of_it() {
    let page = Sample::opened("unknown");
    let heading = "Not in the list? Search by name";
    let empty = Search { heading, text: String::new(), said: None, waits: false };
    assert_eq!(page.asked().search, Some(empty));
    let typed = BTreeMap::from([(SEARCH.to_string(), "Kettels".to_string())]);
    let said = found_nothing(" Kettels ");
    assert_eq!(said, "TMDb found nothing for \"Kettels\".");
    let problems = vec![(SEARCH.to_string(), said.clone())];
    let searched = Sample { typed, problems, found: Some(Vec::new()), ..page };
    let asked = searched.asked();
    assert_eq!(asked.search, Some(Search { heading, text: "Kettels".to_string(), said: Some(said), waits: false }));
    // An empty answer takes no list away, and the text of the search is no answer.
    assert_eq!(group(&asked, IDENTITY_ID).answers.len(), 4);
    assert_eq!(asked.your_answer, "Your answer: nothing is chosen yet.");
    assert!(Sample { waits: true, ..searched }.asked().search.unwrap().waits);
    // No other question has a search.
    assert_eq!(Sample::opened("folders").asked().search, None);
    assert_eq!(Sample::opened("versions").asked().search, None);
}

/// Where there is nothing to pick from the page speaks of no list.
#[test]
fn without_a_list_there_is_only_the_search() {
    let of_the_list = "Pick a movie or show from the list, or search for it.";
    let problems = vec![(IDENTITY_ID.to_string(), of_the_list.to_string())];
    // The heading, what stands at the search, and what stands at the list, None without a list.
    let shown = |page: &Sample| {
        let Asked { open, search, .. } = page.asked();
        let search = search.unwrap();
        let list = open.into_iter().find(|group| group.field == IDENTITY_ID);
        assert!(list.iter().all(|group| !group.answers.is_empty()), "a list without anything in it");
        (search.heading, search.said, list.map(|group| group.problem))
    };
    let page = Sample { problems, ..Sample::opened("no-name") };
    // What would stand at the list stands at the search.
    let without = ("Search by name", Some("Search for the movie or show.".to_string()), None);
    assert_eq!(shown(&page), without);
    // Nothing was found: there is still no list.
    assert_eq!(shown(&Sample { found: Some(Vec::new()), ..page.clone() }), without);
    let with = ("Not in the list? Search by name", None, Some(Some(of_the_list.to_string())));
    let found = Some(vec![candidate(TmdbKind::Movie, 900_010, "Paper Lighthouse", Some(2001))]);
    assert_eq!(shown(&Sample { found, ..page.clone() }), with);
    // One that was named by its address stands in the list.
    assert_eq!(shown(&page.clone().answered(IDENTITY_ID, "movie 900011")), with);
    // Any other sentence stays.
    let problems = vec![(IDENTITY_ID.to_string(), "lazymkv is busy at the moment.".to_string())];
    let busy = Sample { problems, ..page }.asked().search.unwrap().said;
    assert_eq!(busy.as_deref(), Some("lazymkv is busy at the moment."));
}

/// The question about the movie comes back by an answer to another one, and says so.
#[test]
fn another_movie_says_why_it_is_asked() {
    let why = "You said that it is another movie. Search for it by name.";
    let page = Sample::opened("too-short").answered(WHOLE_ID, "another_movie").at(&QuestionId::Identity);
    assert_eq!(page.asked().said, [why]);
    // It stays while a movie is picked, so that no line moves under the pointer.
    assert_eq!(page.clone().answered(IDENTITY_ID, "movie 900005").asked().said, [why]);
    // Where lazymkv asks by itself it has its own reason.
    for name in ["unknown", "guessed", "no-name", "too-long", "copied-as-a-show"] {
        assert!(!Sample::opened(name).asked().said.iter().any(|said| said == why), "{name}");
    }
}

#[test]
fn an_address_is_an_answer() {
    let taken = [
        ("https://www.themoviedb.org/movie/900001-seven-quiet-kettles?language=de", "movie 900001"),
        ("www.themoviedb.org/movie/900001-seven-quiet-kettles?language=de", "movie 900001"),
        ("themoviedb.org/movie/900001", "movie 900001"),
        ("  HTTPS://WWW.TheMovieDB.org/tv/900003-marmalade-station/  ", "tv 900003"),
        ("http://themoviedb.org/tv/900003/season/1#cast", "tv 900003"),
    ];
    for (address_typed, word) in taken {
        assert_eq!(address(address_typed), Some(Ok(word.to_string())), "{address_typed}");
        let page = Sample::opened("unknown").answered(IDENTITY_ID, word);
        assert_eq!(page.flow.given(IDENTITY_ID).unwrap().word, word);
    }
    let refused = [
        "https://themoviedb.org.example/movie/1",
        "https://www.themoviedb.org/person/1",
        "https://www.themoviedb.org/movie/0",
        "https://www.themoviedb.org/movie/900001kettles",
        "https://www.themoviedb.org/movie/99999999999999999999",
        "https://www.themoviedb.org/movie/+1",
        "https://www.themoviedb.org/movie",
        "https://www.themoviedb.org",
        "https://somebody@www.themoviedb.org/movie/1",
        "https://example.org/themoviedb.org/movie/1",
        "https://",
        "www.example.org",
    ];
    for typed in refused {
        let sentence = "This is not the address of a movie or a show on themoviedb.org.";
        assert_eq!(address(typed), Some(Err(sentence)), "{typed}");
    }
    // Names of movies.
    let names = ["", "Seven Quiet Kettles", "900001", "Kettles: www. and other letters", "movie/1", "https", "Ünïcode"];
    for name in names {
        assert_eq!(address(name), None, "{name}");
    }
}

/// The disc was copied as a show and is a movie: the same question asks what becomes of the copy.
#[test]
fn a_disc_copied_as_the_other_kind_asks_what_becomes_of_the_copy() {
    let page = Sample::opened("copied-as-a-show").answered(IDENTITY_ID, "movie 900001");
    let asked = page.asked();
    let fields: Vec<&str> = asked.open.iter().map(|group| group.field.as_str()).collect();
    assert_eq!(fields, [IDENTITY_ID, COPIED_ID]);
    let copy = group(&asked, COPIED_ID);
    assert_eq!(copy.name, "What was copied");
    assert_eq!((chosen(copy), guesses(copy)), (vec!["go_on"], vec!["go_on"]));
    let sentence = "Delete this copy and remember the movie.";
    assert_eq!(answer(copy, "delete_and_remember").head, sentence);
    assert!(asked.said.iter().any(|said| said.contains("did not copy 1 video")), "{:?}", asked.said);
}

// ---- Which folder ----

#[test]
fn a_folder_is_named_and_remembered() {
    let asked = Sample::opened("folder-gone").asked();
    let folders = group(&asked, FOLDER_ID);
    let heads: Vec<&str> = folders.answers.iter().map(|answer| answer.head.as_str()).collect();
    let new = "Make a new folder, \"Seven Quiet Kettles (1994) {tmdb-900001}\".";
    let expected = ["Use \"Seven Quiet Kettles (1995)\".", "Use \"Seven Quiet Kettles\".", new, "Look again."];
    assert_eq!(heads, expected);
    assert!(folders.answers.iter().all(|answer| answer.look_up.is_none()));
    assert_eq!(folders.name, "Which folder should it go in?");
    assert_eq!(asked.foot, ["lazymkv remembers this for the movie."]);
    assert!(asked.said[0].contains("\"Kettles\" is not in your library any more"), "{:?}", asked.said);
    let problems = vec![(FOLDER_ID.to_string(), "Pick a folder.".to_string())];
    let asked = Sample { problems, ..Sample::opened("folders") }.asked();
    assert_eq!(group(&asked, FOLDER_ID).problem.as_deref(), Some("Pick a folder."));
}

// ---- Which version ----

#[test]
fn each_video_has_its_length_and_how_well_it_fits() {
    let asked = Sample::opened("versions").asked();
    let shown: Vec<(&str, Vec<&str>)> = asked.open[..3]
        .iter()
        .map(|group| (group.head.as_deref().unwrap(), group.about.iter().take(2).map(String::as_str).collect()))
        .collect();
    let expected = [
        ("Video 1, 2 h 12 min", vec!["12 chapters.", "It fits the movie's length."]),
        ("Video 2, 2 h 26 min", vec!["12 chapters.", "It is 14 min longer than the movie."]),
        ("Video 3, 1 h 58 min", vec!["12 chapters.", "It is 14 min shorter than the movie."]),
    ];
    assert_eq!(shown, expected);
    assert_eq!(asked.open[0].name, "Video 1, 2 h 12 min");

    // What fits is what `core` takes as that long, three in a hundred, and not only the same minute.
    let about = |seconds: Option<u32>, chapters: Option<u32>| {
        let mut doc = document("versions");
        (doc.titles[0].seconds, doc.titles[0].chapters) = (seconds, chapters);
        let minutes = seconds.map_or(0, |seconds| (i64::from(seconds) - 7920) / 60);
        doc.titles[0].items[0].tmdb_diff.as_mut().unwrap().minutes = minutes;
        let first = Sample::of(doc).asked().open[0].clone();
        (first.head.unwrap(), first.about)
    };
    assert_eq!(about(Some(8100), Some(1)).1, ["1 chapter.", "It fits the movie's length."]);
    let far = about(Some(8220), None);
    assert_eq!(far, ("Video 1, 2 h 17 min".to_string(), vec!["It is 5 min longer than the movie.".to_string()]));
    let short = about(Some(1500), None);
    assert_eq!(short.1, ["It is 1 h 47 min shorter than the movie."]);
    // Nothing is said of what is not known.
    assert_eq!(about(None, None), ("Video 1".to_string(), Vec::new()));
}

/// Only a disc that was read with a changed setting has so short a video. `core` has the words.
#[test]
fn a_video_of_a_few_seconds_has_a_length() {
    let head = |seconds: u32| {
        let mut doc = document("versions");
        doc.titles[0].seconds = Some(seconds);
        Sample::of(doc).asked().open[0].head.clone().unwrap()
    };
    assert_eq!(head(20), "Video 1, less than 1 min");
    assert_eq!(head(40), "Video 1, 1 min");
}

/// A sentence about one video stands at that video, and every other one under the sign.
#[test]
fn a_sentence_stands_at_its_video() {
    let mut doc = document("versions");
    let key = key(2);
    doc.points[0].facts.push(Fact::NothingThere { title: key.clone() });
    let page = Sample::of(doc);
    let said = review_words::says(&page.flow, &page.question());
    let (at_a_video, above): (Vec<_>, Vec<_>) = said.into_iter().partition(|said| said.title.is_some());
    assert_eq!(at_a_video.len(), 1);
    let asked = page.asked();
    assert_eq!(asked.said, above.into_iter().map(|said| said.text).collect::<Vec<_>>());
    for said in at_a_video {
        let number = said.title.as_deref().and_then(|title| (1..5).find(|number| self::key(*number) == title));
        assert!(group(&asked, &row(number.unwrap())).about.contains(&said.text), "{said:?}");
    }
    assert!(!asked.said.is_empty());
}

#[test]
fn a_version_has_a_name_field_and_the_usual_names() {
    let texts = |asked: &Asked| asked.open.iter().map(|group| group.text.is_some()).collect::<Vec<bool>>();
    let page = Sample::opened("versions");
    let asked = page.asked();
    // lazymkv proposes a version for the second and the third, and knows no name.
    assert_eq!(texts(&asked), [false, true, true, false]);
    let second = group(&asked, &row(2));
    assert_eq!((chosen(second), guesses(second)), (vec!["cut"], vec!["cut"]));
    let usual: &[&str] = &["Extended Cut", "Director's Cut", "Theatrical Cut"];
    let field = second.text.clone().unwrap();
    // Another video is the movie as it came out first, so a version is none.
    let beside_the_movie = &usual[..2];
    assert_eq!((field.label, field.text.as_str(), field.usual), ("Name of this version", "", beside_the_movie));
    let names = |page: &Sample, number: u32| group(&page.asked(), &row(number)).text.as_ref().unwrap().usual;
    let no_movie = page.clone().answered(&row(1), "not_wanted");
    assert_eq!(names(&no_movie, 2), usual);
    let turned = no_movie.answered(&row(3), "feature");
    assert_eq!(names(&turned, 2), beside_the_movie);

    // The answer has the name behind the word.
    let word = version_word(&page.question(), &row(2), " Extended Cut ").unwrap();
    assert_eq!(word, "cut Extended Cut");
    let named = page.clone().answered(&row(2), &word).asked();
    let second = group(&named, &row(2));
    assert_eq!((chosen(second), second.text.as_ref().unwrap().text.as_str()), (vec!["cut"], "Extended Cut"));
    // One that stands with its name.
    let stands = Sample::opened("everything").at(&TITLES).asked();
    let second = group(&stands, &row(2));
    assert_eq!((chosen(second), second.text.as_ref().unwrap().text.as_str()), (vec!["cut"], "Extended Cut"));

    // "Another version" is pressed, and nothing or something is typed: it is the chosen one, before a proposal and
    // before an earlier answer.
    for typed in ["", "Long"] {
        for page in [page.clone(), page.clone().answered(&row(1), "not_wanted")] {
            let typed_there = BTreeMap::from([(row(1), typed.to_string())]);
            let asked = Sample { typed: typed_there, ..page }.asked();
            let first = group(&asked, &row(1));
            assert_eq!((chosen(first), guesses(first)), (vec!["cut"], vec!["feature"]));
            assert_eq!(first.text.as_ref().unwrap().text, typed);
        }
    }
    // Without a name it is refused, and not taken for the movie.
    let word = version_word(&page.question(), &row(1), "").unwrap();
    let refused = page.clone().flow.answer(&row(1), &word, By::User).unwrap_err();
    assert_eq!(refused.code, Some(RefusalCode::VersionNeedsName));
    // No other field takes the name of a version.
    assert_eq!(version_word(&page.question(), &row(4), "Long"), None);
    assert_eq!(version_word(&page.question(), "folder", "Long"), None);
    let folder = Sample::opened("one-folder");
    let typed = BTreeMap::from([(FOLDER_ID.to_string(), String::new())]);
    assert_eq!(Sample { typed, ..folder.clone() }.asked(), folder.asked());
}

#[test]
fn a_whole_copy_starts_with_the_favourite_alone() {
    for name in ["whole-copy", "dvd-copy"] {
        let asked = Sample::opened(name).asked();
        let chosen: Vec<Vec<&str>> = asked.open.iter().map(chosen).collect();
        assert_eq!(chosen[0], ["feature"], "{name}");
        assert!(chosen[1..4].iter().all(|words| *words == ["not_wanted"]), "{name}: {chosen:?}");
        let left_out = "video 2 is left out, video 3 is left out, video 4 is left out.";
        assert_eq!(asked.your_answer, format!("Your answer: video 1 is the movie, {left_out}"), "{name}");
        // A copy with errors is no question before the videos are chosen.
        assert!(asked.said.iter().any(|said| said.starts_with("Parts of the copy are not right")), "{name}");
        assert_eq!(Sample::opened(name).flow.questions().len(), 1, "{name}");
    }
    let why = "These videos can be played once lazymkv has taken them from the copy.";
    let plays = |name: &str| {
        let asked = Sample::opened(name).asked();
        let plays: Vec<bool> = asked.open.iter().map(|group| group.play.is_some()).collect();
        (plays, asked.said.iter().any(|said| said == why))
    };
    assert_eq!(plays("whole-copy"), (vec![true, true, true, true, false], false));
    assert_eq!(plays("dvd-copy"), (vec![false; 5], true));
    // The disc has only one video.
    let mut doc = document("dvd-copy");
    doc.titles.truncate(1);
    let only = "This video can be played once lazymkv has taken it from the copy.";
    let said = Sample::of(doc).asked().said;
    assert!(said.iter().any(|said| said == only) && !said.iter().any(|said| said == why), "{said:?}");
    // Where one video can be played, the others have their own reasons.
    assert_eq!(plays("versions"), (vec![true, true, true, false], false));
}

#[test]
fn a_video_without_choices_says_why() {
    let asked = Sample::opened("whole-copy").asked();
    let last = group(&asked, &row(5));
    assert!(last.answers.is_empty() && last.play.is_none() && last.text.is_none());
    assert_eq!(last.about.last().unwrap(), "This video is not in the copy.");
    let asked = Sample::opened("versions").asked();
    let last = group(&asked, &row(4));
    assert!(last.answers.is_empty() && last.play.is_none());
    assert_eq!(last.about.last().unwrap(), "lazymkv did not take this video from the copy.");
    // One with answers does not say so.
    let has_it = |group: &Group| group.about.iter().any(|about| about.to_lowercase().contains("this video"));
    assert!(!asked.open[..3].iter().any(has_it));
}

#[test]
fn a_video_is_played_from_the_copy() {
    let played = BTreeSet::from([row(1)]);
    let page = Sample { played, ..Sample::opened("versions") };
    let asked = page.asked();
    let play = |number: u32| group(&asked, &row(number)).play.clone().unwrap();
    assert_eq!((play(1).label.as_str(), play(1).video), ("Play video 1", key(1)));
    // The path stands there from the first press on.
    let path = r"\\homeserver\media\lazymkv-staging\job-1\extract\t01-00801\title_t01.mkv";
    assert_eq!((play(1).path.as_deref(), play(2).path), (Some(path), None));
    assert!(!play(1).copied);
    let copied = Sample { copied: Some((row(1), path.to_string())), ..page.clone() }.asked();
    assert!(group(&copied, &row(1)).play.as_ref().unwrap().copied);
    // A path that is not opened has no button.
    let mut doc = document("versions");
    doc.titles[0].staged_path = Some(r"D:\copy\title.exe".to_string());
    assert_eq!(Sample::of(doc).asked().open[0].play, None);
    // While a copy of the whole disc waits, the engine finds the path in the disc's own list of files, also for a video
    // that the copy lacks. After that it is the .mkv in the video's own folder, which one that was not taken out lacks.
    for (name, number) in [("whole-copy", 5), ("versions", 4)] {
        let mut doc = document(name);
        doc.titles[number - 1].staged_path = doc.titles[0].staged_path.clone();
        let asked = Sample::of(doc).asked();
        let plays: Vec<bool> = asked.open.iter().map(|group| group.play.is_some()).collect();
        assert_eq!(plays, (1..=number).map(|each| each != number).collect::<Vec<bool>>(), "{name}");
    }
}

// ---- Your answer ----

#[test]
fn your_answer_says_it_in_one_sentence() {
    let movie = |word: &str| Sample::opened("unknown").answered(IDENTITY_ID, word).asked().your_answer;
    assert_eq!(movie("movie 900001"), "Your answer: this is the movie Seven Quiet Kettles from 1994.");
    assert_eq!(movie("movie 900004"), "Your answer: this is the movie Kettles at Sea.");
    assert_eq!(movie("movie 900011"), "Your answer: this is the movie with this address.");
    assert_eq!(movie("tv 900003"), "Your answer: this is the show Marmalade Station from 2008.");
    assert_eq!(movie("tv 900011"), "Your answer: this is the show with this address.");
    let found = Some(vec![candidate(TmdbKind::Tv, 900_013, "Paper Lighthouse", None)]);
    let searched = Sample { found, ..Sample::opened("unknown") }.answered(IDENTITY_ID, "tv 900013").asked();
    assert_eq!(searched.your_answer, "Your answer: this is the show Paper Lighthouse.");
    assert_eq!(says("guessed"), "Your answer: this is the movie Seven Quiet Kettles from 1994.");

    let copied = Sample::opened("copied-as-a-show").answered(IDENTITY_ID, "movie 900001");
    let this_movie = "Your answer: this is the movie Seven Quiet Kettles from 1994.";
    assert_eq!(copied.asked().your_answer, format!("{this_movie} Go on with what was copied."));
    let deleted = copied.answered(COPIED_ID, "delete_and_remember").asked().your_answer;
    assert_eq!(deleted, format!("{this_movie} This copy is deleted."));

    let folder = |word: &str| Sample::opened("folder-gone").answered(FOLDER_ID, word).asked().your_answer;
    assert_eq!(folder("1"), "Your answer: it goes in \"Seven Quiet Kettles (1995)\".");
    assert_eq!(folder("2"), "Your answer: it goes in \"Seven Quiet Kettles\".");
    assert_eq!(folder("new"), "Your answer: it goes in a new folder.");
    assert_eq!(folder("look_again"), "Your answer: lazymkv looks for the folder again.");
    assert_eq!(says("one-folder"), "Your answer: it goes in \"Seven Quiet Kettles (1994)\".");

    let versions = Sample::opened("versions");
    let named = versions.clone().answered(&row(2), "cut Extended Cut").answered(&row(3), "not_wanted");
    let expected = "Your answer: video 1 is the movie, video 2 is the Extended Cut, video 3 is left out.";
    assert_eq!(named.asked().your_answer, expected);
    // What is kept comes first.
    let with_the = named.clone().answered(&row(2), "cut The Final Cut").asked();
    assert!(with_the.your_answer.contains("video 2 is the Final Cut"), "{}", with_the.your_answer);
    assert_eq!(group(&with_the, &row(2)).text.as_ref().unwrap().text, "The Final Cut");
    let turned = named.answered(&row(1), "not_wanted").answered(&row(3), "feature").asked().your_answer;
    assert_eq!(turned, "Your answer: video 3 is the movie, video 2 is the Extended Cut, video 1 is left out.");
    // Without a name yet, as proposed and as pressed.
    let expected = "Your answer: video 1 is the movie, video 2 is another version, video 3 is another version.";
    assert_eq!(versions.asked().your_answer, expected);
    let typed = BTreeMap::from([(row(2), "Long".to_string()), (row(3), " ".to_string())]);
    let expected = "Your answer: video 1 is the movie, video 2 is the Long, video 3 is another version.";
    assert_eq!(Sample { typed, ..versions }.asked().your_answer, expected);

    // Up to three are named, more are counted.
    let many = |videos: u32, word: &str| {
        let mut doc = document("whole-copy");
        doc.extras_kept = true;
        doc.titles.iter_mut().for_each(|title| {
            title.missing_from_copy = false;
            title.items[0].answers.push("extra".to_string());
        });
        let page = Sample::of(doc).answered(&row(1), "feature");
        (2..2 + videos).fold(page, |page, number| page.answered(&row(number), word)).asked().your_answer
    };
    assert_eq!(many(1, "extra"), "Your answer: video 1 is the movie, video 2 is an extra.");
    let three = "Your answer: video 1 is the movie, video 2 is left out, video 3 is left out, video 4 is left out.";
    assert_eq!(many(3, "not_wanted"), three);
    assert_eq!(many(4, "not_wanted"), "Your answer: video 1 is the movie, 4 videos are left out.");
    assert_eq!(many(4, "extra"), "Your answer: video 1 is the movie, 4 videos are extras.");

    let short = |word: &str| Sample::opened("too-short").answered(WHOLE_ID, word).asked().your_answer;
    assert_eq!(short("use"), "Your answer: this is the whole movie.");
    assert_eq!(short("another_movie"), "Your answer: it is another movie.");
}

// ---- What nobody could foresee ----

/// A newer engine, or a document that does not fit together: the page says what `core` says and never ends the app.
#[test]
fn a_strange_document_is_still_a_page() {
    let with = |name: &str, change: &dyn Fn(&mut ReviewDoc)| {
        let mut doc = document(name);
        change(&mut doc);
        Sample::of(doc)
    };
    // No video, and a video without its row and without a length.
    let bare = with("versions", &|doc| {
        doc.titles.truncate(1);
        doc.titles[0].seconds = None;
        doc.titles[0].items.clear();
    });
    assert_eq!(bare.asked().open, []);
    assert_eq!(bare.asked().your_answer, "Your answer: nothing is chosen yet.");
    // An answer of a newer engine, which `core` can only take for an episode's number: a movie has none, so it is left
    // out, also where it stands or is all there is.
    let words = |page: &Sample| {
        let asked = page.asked();
        group(&asked, &row(1)).answers.iter().map(|answer| answer.word.clone()).collect::<Vec<String>>()
    };
    let known = words(&Sample::opened("versions"));
    let unknown_word = with("versions", &|doc| doc.titles[0].items[0].answers.push("hologram".to_string()));
    assert_eq!((words(&unknown_word), known.len()), (known, 3));
    let alone = with("versions", &|doc| {
        doc.titles[0].items[0].answers = vec!["hologram".to_string()];
        (doc.titles[0].items[0].stands, doc.titles[0].items[0].proposed) = ("hologram".to_string(), None);
    });
    assert_eq!(words(&alone), Vec::<String>::new());
    assert!(!alone.asked().your_answer.contains("video 1"));
    // The same at a track and at a file, where `core` takes it for further subtitles and for "Both.".
    for (name, kind) in [("tracks", "audio 2"), ("kettles", "sub 9"), ("file-there", "collision")] {
        let field = format!("{} {kind}", key(1));
        let answers = |page: &Sample| {
            let asked = page.asked();
            let words = group(&asked, &field).answers.iter().map(|answer| answer.word.clone());
            words.collect::<Vec<String>>()
        };
        let newer = with(name, &|doc| {
            let item = doc.titles[0].items.iter_mut().find(|item| item.id == field).unwrap();
            item.answers.insert(1, "hologram".to_string());
        });
        assert_eq!(answers(&newer), answers(&Sample::opened(name)), "{name}");
    }
    // A video that has no answers and no reason says nothing of it.
    let silent = with("versions", &|doc| doc.titles[0].items[0].answers.clear());
    assert_eq!(group(&silent.asked(), &row(1)).answers, []);
    // An unknown reason.
    let strange = with("unknown", &|doc| doc.points[0].facts = vec![Fact::Other]);
    assert!(!strange.asked().open.is_empty());
    // A movie without a name, and a list without a movie.
    let nameless = with("unknown", &|doc| doc.identity.candidates[0].title = " \u{7}".to_string());
    let picked = nameless.answered(IDENTITY_ID, "movie 900001");
    assert_eq!(picked.sign().small, "The disc \"KETTLES\" · question 1 of 1");
    assert_eq!(picked.asked().your_answer, "Your answer: this is the movie with this address.");
    assert_eq!(Sample::opened("no-name").asked().open, []);
    // The page is at a question that is gone.
    let gone = Sample::opened("one-folder").at(&QuestionId::Damage);
    assert_eq!((gone.sign().small.as_str(), gone.list().len()), ("Seven Quiet Kettles", 2));
    assert!(!gone.list().iter().any(|line| line.now));
    // A question of nothing, and one with a field that no video has.
    let page = Sample::opened("versions");
    let mut empty = page.question();
    empty.fields.truncate(1);
    empty.fields[0].id = "t09-00809 title".to_string();
    assert_eq!(question(&page.view(), &empty).open.len(), 1);
    empty.fields.clear();
    assert_eq!(question(&page.view(), &empty).open, []);
    // Every kind of question, by the way that has no file of its own.
    for (name, page) in all_pages() {
        for each in page.flow.questions() {
            assert_eq!(plain(&page.view(), &each).open.len(), each.fields.len(), "{name}");
        }
    }
}

// ---- The words ----

/// The texts of `words/review.rs`, by the names of their constants.
fn words_of_the_page() -> BTreeMap<&'static str, String> {
    let source = include_str!("../words/review.rs");
    let read = |constant: &'static str| {
        let (name, rest) = constant.split_once(": &str").expect("a constant's type");
        let mut text = String::new();
        let mut letters = rest.split_once('"').expect("a constant's text").1.chars();
        while let Some(letter) = letters.next().filter(|letter| *letter != '"') {
            text.push(if letter == '\\' { letters.next().expect("a letter after \\") } else { letter });
        }
        (name, text)
    };
    source.split("pub const ").skip(1).map(read).collect()
}

/// The owner reads the page and says yes to every sentence, so none may be missing on it, and none may stand there
/// that the app does not say.
#[test]
fn the_list_of_words_is_the_programs() {
    // A checkout on Windows can have either line end.
    let page = include_str!("../../../../docs/phase5/app-review-words.md").replace("\r\n", "\n");
    let cells = page.lines().filter_map(|line| line.strip_prefix("| ")?.split(" |").next());
    let on_page: BTreeSet<&str> = cells.filter(|cell| *cell != "Text").collect();
    let words = words_of_the_page();
    assert_eq!(words["FOUND_NOTHING"], text::FOUND_NOTHING);
    let missing: Vec<_> = words.iter().filter(|(_, text)| !on_page.contains(text.as_str())).collect();
    assert!(missing.is_empty(), "not on the page: {missing:?}");
    let texts: BTreeSet<&str> = words.values().map(String::as_str).collect();
    let gone: Vec<_> = on_page.difference(&texts).collect();
    assert!(gone.is_empty(), "not in words/review.rs: {gone:?}");
}

/// Every text that somebody can see or hear on a page. The words for the `Flow`, the keys, the addresses and the path
/// of a file, which has the job's folder in it, are not among them.
fn shown_on(page: &Sample) -> Vec<String> {
    let sign = page.sign();
    let mut shown = vec![sign.small, sign.title, sign.line, page.reads()];
    shown.extend(page.list().into_iter().flat_map(|line| [line.name, line.under.to_string()]));
    if page.at == Step::LookItOver {
        shown.extend(shown_at_the_end(page));
        return shown;
    }
    let Asked { said, open, folded, search, foot, your_answer } = page.asked();
    shown.extend(said.into_iter().chain(foot).chain([your_answer]));
    let of_the_search = |search: Search| [Some(search.heading.to_string()), Some(search.text), search.said];
    shown.extend(search.into_iter().flat_map(of_the_search).flatten());
    let folded = folded.into_iter().flat_map(|folded| {
        shown.push(folded.name);
        folded.groups
    });
    let groups: Vec<Group> = open.into_iter().chain(folded).collect();
    for Group { head, name, about, lines, play, answers, text, problem, field: _, room: _ } in groups {
        shown.extend(head.into_iter().chain([name]).chain(about).chain(lines).chain(problem));
        shown.extend(play.into_iter().flat_map(|play| [Some(play.label), play.place]).flatten());
        shown.extend(text.into_iter().flat_map(|text| [text.label.to_string(), text.text]));
        for AnswerLine { head, more, look_up_reads, .. } in answers {
            shown.extend([Some(head), more, look_up_reads].into_iter().flatten());
        }
    }
    shown
}

/// The same of the last page, and of both second questions.
fn shown_at_the_end(page: &Sample) -> Vec<String> {
    let Last { said, blocks, foot, missing } = page.last();
    let mut shown: Vec<String> = said.into_iter().chain(foot).chain(missing.map(|missing| missing.text)).collect();
    shown.push(super::last::sends(&page.flow).to_string());
    for Block { title, under, rows } in blocks {
        shown.extend([title, under]);
        shown.extend(rows.into_iter().flat_map(|row| [row.change_reads()].into_iter().chain(row.text)));
    }
    let found = serde_json::json!({"bytes": 61_200_000_000_u64, "files": 4, "kept_files": 2, "aside_until_unix": 0});
    let view = page.view();
    let questions = page.flow.questions();
    let files = questions.iter().filter(|question| matches!(question.id, QuestionId::Collision(_)));
    let replaced = files.flat_map(|question| &question.fields).map(|file| super::last::before_replacing(&view, file));
    let deleted = [None, Some(&found)].map(|found| super::last::before_deleting(&view, found, 0));
    for Sure { question, said, yes, no, waits: _ } in deleted.into_iter().chain(replaced) {
        shown.extend([question, yes.to_string(), no.to_string()].into_iter().chain(said));
    }
    shown
}

#[test]
fn no_word_of_the_program_is_shown() {
    let inside = |text: &str| {
        // A folder's name can have TMDb's number in braces. Any other brace is a place that nothing filled.
        // And "subtitle tracks" is no title.
        let lower = text.to_lowercase().replace("{tmdb-900001}", "tmdb").replace("subtitle", "sub");
        let is_key = |five: &[u8]| {
            five[0] == b't' && five[1].is_ascii_digit() && five[2].is_ascii_digit() && five[3] == b'-'
                && five[4].is_ascii_digit()
        };
        let words = ["stream", "film", "job", "lazymkvctl", "audio 1", "sub 3", "title t", "{", "}", "  "];
        lower.as_bytes().windows(5).any(is_key) || words.iter().any(|word| lower.contains(word))
    };
    assert!(inside("t01-00801 title") && inside("this Film") && inside("{title}") && !inside("Video 1, 2 h 12 min"));
    let mut texts = 0;
    for (name, page) in all_pages() {
        // As it opens, and once everything that can be answered has its last answer.
        let mut clicked = page.clone();
        for field in page.flow.questions().into_iter().flat_map(|question| question.fields) {
            let word = field.choices.last().map(|choice| choice.word.clone());
            // Some are gone by an answer before them, and "cut" lacks its name.
            let _ = word.map(|word| clicked.flow.answer(&field.id, &word, By::User));
        }
        let is_there = |page: &Sample| match &page.at {
            Step::Question(id) => page.flow.questions().iter().any(|question| question.id == *id),
            Step::LookItOver => true,
        };
        for page in [page, clicked].iter().filter(|page| is_there(page)) {
            for text in shown_on(page) {
                assert!(!inside(&text), "{name}: {text}");
                texts += 1;
            }
        }
    }
    assert!(texts > 1_500, "{texts}");
}
