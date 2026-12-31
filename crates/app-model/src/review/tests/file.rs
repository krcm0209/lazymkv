//! Tests of the questions about a file in the way and a damaged copy.

use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::FileThere;

use super::*;
use crate::samples::{at, SampleClock, NOW};
use crate::times::Clock;

/// The field of the file in the way of the first video.
fn in_the_way() -> String {
    format!("{} collision", key(1))
}

/// The sample `file-there` with a change of the file that is there.
fn with_file(change: impl Fn(&mut Option<FileThere>, &mut Option<String>)) -> Sample {
    let mut doc = document("file-there");
    let mut items = doc.titles[0].items.iter_mut();
    let item = items.find(|item| item.id == in_the_way()).expect("the file in the way");
    change(&mut item.file, &mut item.path);
    Sample::of(doc)
}

fn the_only(page: &Sample) -> Group {
    let asked = page.asked();
    assert_eq!((asked.open.len(), asked.folded), (1, None));
    asked.open.into_iter().next().unwrap()
}

#[test]
fn the_file_that_is_there_has_its_name_size_and_date() {
    let name = "Seven Quiet Kettles (1994) {tmdb-900001} - 2160p";
    let page = Sample::opened("file-there");
    let there = the_only(&page);
    assert_eq!((there.head.as_deref(), there.name.as_str()), (Some(name), name));
    assert_eq!(there.about, [format!("58 GB, from {}", SampleClock.date(1_781_870_400))]);
    let heads: Vec<&str> = there.answers.iter().map(|answer| answer.head.as_str()).collect();
    assert_eq!(heads, ["Both.", "The new one.", "The old one."]);

    let dated = with_file(|file, _| *file = Some(FileThere { bytes: 1_250_000_000_000, modified_unix: at(9, 0) }));
    assert_eq!(the_only(&dated).about, ["1.2 TB, from 12/29/2026"]);
    // What the document does not know is left out: the file, and its date, which is 0 then.
    let undated = with_file(|file, _| *file = Some(FileThere { bytes: 700_000_000, modified_unix: 0 }));
    assert_eq!(the_only(&undated).about, ["less than 1 GB"]);
    let unseen = with_file(|file, _| *file = None);
    assert_eq!((the_only(&unseen).about, the_only(&unseen).head.as_deref()), (vec![], Some(name)));
    // Without a name the sign says it.
    let nameless = with_file(|_, path| *path = None);
    let there = the_only(&nameless);
    assert_eq!((there.head, there.name.as_str()), (None, "There is already a file with this name"));
}

/// A clock that knows no date, as Windows' can be.
struct NoDate;

impl Clock for NoDate {
    fn time(&self, _unix: u64) -> String {
        String::new()
    }

    fn date(&self, _unix: u64) -> String {
        String::new()
    }

    fn day(&self, _unix: u64) -> String {
        String::new()
    }
}

#[test]
fn a_date_that_the_clock_cannot_form_is_left_out() {
    let page = with_file(|file, _| *file = Some(FileThere { bytes: 58_300_000_000, modified_unix: NOW }));
    let view = View { clock: &NoDate, ..page.view() };
    assert_eq!(question(&view, &page.question()).open[0].about, ["58 GB"]);
}

#[test]
fn your_answer_for_a_file_in_the_way() {
    let says = |word: &str| Sample::opened("file-there").answered(&in_the_way(), word).asked().your_answer;
    assert_eq!(says("keep_both"), "Your answer: both files are kept.");
    assert_eq!(says("replace"), "Your answer: the new file takes the place of the old one.");
    assert_eq!(says("keep_old"), "Your answer: the old file stays.");
}

#[test]
fn a_damaged_copy_has_two_answers_and_none_is_chosen() {
    let page = Sample::opened("damaged");
    let asked = page.asked();
    let expected = [
        "The copy of this video failed its check twice, so it may not be complete.",
        "The drive could not read parts of the disc.",
    ];
    assert_eq!(asked.said, expected);
    let copy = the_only(&page);
    assert_eq!((copy.field.as_str(), copy.head.as_deref()), (DAMAGE_ID, None));
    let heads: Vec<&str> = copy.answers.iter().map(|answer| answer.head.as_str()).collect();
    assert_eq!(heads, ["Use it anyway.", "Delete this copy."]);
    assert_eq!((chosen(&copy), guesses(&copy)), (vec![], vec![]));
    assert_eq!(copy.play.as_ref().map(|play| (play.label.as_str(), &play.place)), Some(("Play the movie", &None)));
    assert_eq!(asked.your_answer, "Your answer: nothing is chosen yet.");
    let says = |word: &str| page.clone().answered(DAMAGE_ID, word).asked().your_answer;
    assert_eq!(says("use"), "Your answer: the copy is used as it is.");
    assert_eq!(says("delete"), "Your answer: this copy is deleted.");
}

/// Whoever has to say whether a damaged copy will do wants to look at each of the videos.
#[test]
fn each_damaged_video_can_be_played() {
    let mut doc = document("everything");
    let one = Sample::of(doc.clone()).at(&QuestionId::Damage).asked();
    assert_eq!(one.open.len(), 1);
    assert_eq!(one.open[0].play.as_ref().map(|play| play.label.as_str()), Some("Play video 2"));

    let mut first = doc.points.last().unwrap().clone();
    first.title_key = Some(key(1));
    first.facts = vec![Fact::Reason { reason: ReviewReason::VerifyFailed, title: Some(key(1)) }];
    let last = doc.points.len() - 1;
    doc.points.insert(last, first);
    let asked = Sample::of(doc).at(&QuestionId::Damage).asked();
    assert_eq!(asked.said, Vec::<String>::new());
    let videos: Vec<_> = asked.open.iter().map(|group| (group.head.as_deref(), group.answers.len())).collect();
    assert_eq!(videos, [(Some("Video 1, 2 h 12 min"), 0), (Some("Video 2, 2 h 26 min"), 0), (None, 2)]);
    let labels: Vec<_> = asked.open.iter().map(|group| group.play.clone().map(|play| play.label)).collect();
    assert_eq!(labels, [Some("Play video 1".to_string()), Some("Play video 2".to_string()), None]);
    let failed = "The copy of video 1 failed its check twice, so it may not be complete.";
    assert_eq!(asked.open[0].about, [failed]);
    assert_eq!(asked.open[1].about, ["The drive could not read parts of video 2."]);
    let names: BTreeSet<&str> = asked.open.iter().map(|group| group.name.as_str()).collect();
    let fields: BTreeSet<&str> = asked.open.iter().map(|group| group.field.as_str()).collect();
    assert_eq!((names.len(), fields.len()), (3, 3));
}
