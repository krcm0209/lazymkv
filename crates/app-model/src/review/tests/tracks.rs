//! Tests of the questions about the sound and the subtitles.

use lazymkv_core::review_doc::Evidence;
use lazymkv_core::review_facts::Became;

use super::*;

/// The field of the sound track `stream` of the first video, and of a subtitle track.
fn sound(stream: u32) -> String {
    format!("{} audio {stream}", key(1))
}

fn subtitles(stream: u32) -> String {
    format!("{} sub {stream}", key(1))
}

/// The sample `tracks` at the question about its subtitles.
fn at_subtitles() -> Sample {
    Sample::opened("tracks").at(&QuestionId::Subtitles(key(1)))
}

/// The sample `name` with a change.
fn with(name: &str, change: impl Fn(&mut ReviewDoc)) -> Sample {
    let mut doc = document(name);
    change(&mut doc);
    Sample::of(doc)
}

/// The sample `tracks` with only its first `number` sound tracks.
fn with_so_many(number: usize) -> Sample {
    with("tracks", |doc| doc.points[0].items.truncate(number))
}

fn heads(groups: &[Group]) -> Vec<&str> {
    groups.iter().map(|group| group.head.as_deref().unwrap_or("no head")).collect()
}

/// Every group of the question, open or folded, in the order of the document.
fn all_of(asked: Asked) -> Vec<Group> {
    let folded = asked.folded.into_iter().flat_map(|folded| folded.groups);
    asked.open.into_iter().chain(folded).collect()
}

/// The group of `field`, open or folded.
fn track(page: &Sample, field: &str) -> Group {
    let mut groups = all_of(page.asked()).into_iter();
    groups.find(|group| group.field == field).unwrap_or_else(|| panic!("no group {field}"))
}

#[test]
fn only_the_tracks_in_doubt_stand_open() {
    let page = Sample::opened("tracks");
    let asked = page.asked();
    assert_eq!(heads(&asked.open), ["Second track", "Third track"]);
    assert_eq!(asked.open.iter().map(|group| group.field.clone()).collect::<Vec<_>>(), [sound(2), sound(3)]);
    assert!(asked.open.iter().all(|group| group.about == ["English, for 2 speakers", "It is kept."]));

    let folded = asked.folded.expect("the others are folded");
    assert_eq!((folded.name.as_str(), folded.is_open), ("The other 4 sound tracks", false));
    assert_eq!(heads(&folded.groups), ["First track", "Fourth track", "Fifth track", "Sixth track"]);
    let about: Vec<Vec<&str>> =
        folded.groups.iter().map(|group| group.about.iter().map(String::as_str).collect()).collect();
    let expected = [
        ["English, for 8 speakers", "It plays first."],
        ["English, for 2 speakers", "It is kept as a commentary."],
        ["German, for 2 speakers", "It is left out. The disc marks it as a track for blind viewers."],
        ["English, for 2 speakers", "It is kept. It has only the music."],
    ];
    assert_eq!(about, expected);
    let words: Vec<Vec<&str>> = folded.groups.iter().map(chosen).collect();
    assert_eq!(words, [["default"], ["as_it_is"], ["drop"], ["as_it_is"]]);
    assert!(folded.groups.iter().all(|group| group.answers.len() >= 4 && chosen(group) == guesses(group)));

    // Folded open by a press.
    let folded = Sample { unfolded: true, ..page }.asked().folded.unwrap();
    assert_eq!((folded.is_open, folded.groups.len()), (true, 4));

    let name = |page: &Sample| page.asked().folded.map(|folded| folded.name);
    assert_eq!(name(&at_subtitles()).as_deref(), Some("The other 21 subtitle tracks"));
    let one = Sample::opened("everything").at(&QuestionId::Sound(key(1)));
    assert_eq!(name(&one).as_deref(), Some("The other sound track"));
    let one = with("kettles", |doc| {
        let mut items = doc.titles[0].items.iter_mut();
        items.find(|item| item.id == subtitles(10)).unwrap().in_doubt = false;
    });
    assert_eq!(name(&one).as_deref(), Some("The other subtitle track"));
}

#[test]
fn without_a_doubt_all_stand_open() {
    let unmarked = with("tracks", |doc| doc.titles[0].items.iter_mut().for_each(|item| item.in_doubt = false));
    let asked = unmarked.asked();
    let expected = ["First track", "Second track", "Third track", "Fourth track", "Fifth track", "Sixth track"];
    assert_eq!((heads(&asked.open), asked.folded), (expected.to_vec(), None));
    let asked = unmarked.at(&QuestionId::Subtitles(key(1))).asked();
    assert_eq!(heads(&asked.open)[8..12], ["Ninth track", "Tenth track", "Track 11", "Track 12"]);
    // With a doubt about each of them there is nothing to fold away either.
    let asked = Sample::opened("kettles").asked();
    assert_eq!((heads(&asked.open), asked.folded), (vec!["First track", "Second track"], None));
}

#[test]
fn keep_it_as_it_is_is_chosen_for_a_special_track() {
    let page = Sample::opened("tracks");
    let music = track(&page, &sound(6));
    assert_eq!((chosen(&music), guesses(&music)), (vec!["as_it_is"], vec!["as_it_is"]));
    let line = answer(&music, "as_it_is");
    let words = (line.head.as_str(), line.more.as_deref());
    assert_eq!(words, ("Keep it as it is.", Some("It has only the music, not the movie's own sound.")));
    // Neither a press nor Next has anything for the engine to change.
    let is_sent = |page: &Sample| page.flow.approval().unwrap().get("overrides").is_some();
    let pressed = page.clone().answered(&sound(6), "as_it_is");
    let mut passed = page.clone();
    passed.flow.accept(&sound(6)).unwrap();
    for page in [&page, &pressed, &passed] {
        assert!(!is_sent(page));
        assert_eq!(track(page, &sound(6)), music);
    }
    // As the movie's own sound it is something else, and what lazymkv decided is no longer said.
    let own = page.answered(&sound(6), "keep");
    assert!(is_sent(&own));
    assert_eq!(chosen(&track(&own, &sound(6))), ["keep"]);
    assert_eq!(track(&own, &sound(6)).about, ["English, for 2 speakers"]);
    // The others have no such line.
    assert!(!track(&own, &sound(1)).answers.iter().any(|answer| answer.word == "as_it_is"));
}

#[test]
fn choosing_what_plays_first_takes_it_from_the_other() {
    let page = Sample::opened("tracks");
    assert_eq!(chosen(&track(&page, &sound(1))), ["default"]);
    let page = page.answered(&sound(3), "default");
    let first = track(&page, &sound(1));
    assert_eq!((chosen(&first), chosen(&track(&page, &sound(3)))), (vec!["keep"], vec!["default"]));
    // It does not say any more that it plays first.
    assert_eq!(first.about, ["English, for 8 speakers"]);
    let page = page.answered(&sound(2), "default");
    let words: Vec<Vec<String>> = (1..=3)
        .map(|stream| chosen(&track(&page, &sound(stream))).into_iter().map(str::to_string).collect())
        .collect();
    assert_eq!(words, [["keep"], ["default"], ["keep"]]);
    // And back.
    let page = page.answered(&sound(1), "default");
    assert_eq!(track(&page, &sound(1)).about, ["English, for 8 speakers", "It plays first."]);
}

/// What lazymkv decided stands at a track for as long as it is what happens.
#[test]
fn what_becomes_of_a_track_is_not_said_after_another_answer() {
    let page = Sample::opened("tracks");
    let kept = ["English, for 2 speakers", "It is kept."];
    assert_eq!(track(&page, &sound(2)).about, kept);
    assert_eq!(track(&page.clone().answered(&sound(2), "keep"), &sound(2)).about, kept);
    let left = page.clone().answered(&sound(2), "drop");
    assert_eq!(track(&left, &sound(2)).about, kept[..1]);
    assert_eq!(track(&left, &sound(3)).about, kept);
    // The one that was left out by the rules stays out for the same reason.
    let german = track(&page.clone().answered(&sound(5), "drop"), &sound(5)).about;
    assert_eq!(german, track(&page, &sound(5)).about);
    assert_eq!(german.len(), 2);

    // The sheet is for another movie than the one that the tracks were judged for.
    let another = with("tracks", |doc| doc.built_for.as_mut().expect("what it is made for").another = true);
    assert!(all_of(another.asked()).iter().all(|group| group.about.len() == 1));
    // Which subtitles the player turns on hangs on the language of the sound that plays first.
    let turned_on = with("tracks", |doc| {
        let mut tracks = doc.titles[0].tracks.iter_mut();
        tracks.find(|track| track.stream == 7).unwrap().first = true;
    });
    let turned_on = turned_on.at(&QuestionId::Subtitles(key(1)));
    let about = "It is kept as the usual subtitles. The player turns it on by itself.";
    assert_eq!(track(&turned_on, &subtitles(7)).about, ["English, 1,207 lines", about]);
    let german_first = turned_on.answered(&sound(5), "default");
    assert_eq!(track(&german_first, &subtitles(7)).about, ["English, 1,207 lines"]);
}

#[test]
fn the_two_ways_to_leave_a_commentary() {
    let page = Sample::opened("tracks");
    let words = |field: &str, word: &str| {
        let line = answer(&track(&page, field), word).clone();
        (line.head, line.more.unwrap_or_default())
    };
    let expected = |head: &str, more: &str| (head.to_string(), more.to_string());
    // Commentaries are kept.
    let kept = expected("Keep it as a commentary.", "People talk about the movie.");
    assert_eq!(words(&sound(4), "commentary"), kept);
    assert_eq!(words(&sound(4), "drop"), expected("Leave it out.", ""));
    // This one would not be, so the two ways to leave it out say when each is meant.
    let out = expected("Leave it out.", "It is a commentary: people talk about the movie.");
    assert_eq!(words(&sound(5), "commentary"), out);
    assert_eq!(words(&sound(5), "drop"), expected("Leave it out.", "For any other reason."));

    // One is kept, the other is not.
    let says = |field: &str| page.clone().answered(field, "commentary").asked().your_answer;
    assert_eq!(says(&sound(2)), "Your answer: 5 tracks are kept, 1 is left out.");
    let commentary_goes = with("tracks", |doc| {
        doc.titles[0].items.iter_mut().for_each(|item| item.commentary_stays = false);
    });
    let says = commentary_goes.answered(&sound(2), "commentary").asked().your_answer;
    assert_eq!(says, "Your answer: 4 tracks are kept, 2 are left out.");
}

#[test]
fn three_lines_and_how_many() {
    let asked = Sample::opened("kettles").asked();
    let (movie, director) = (group(&asked, &subtitles(9)), group(&asked, &subtitles(10)));
    assert_eq!(movie.lines, ["Where are you going?", "Put the kettle on.", "She never came back."]);
    let of_the_director = ["Hi, I'm the director.", "We shot this scene in March.", "That was his own hat."];
    assert_eq!(director.lines, of_the_director);
    assert_eq!(movie.about, ["English, 1,224 lines", "It is kept as the usual subtitles."]);
    assert_eq!(director.about[0], "English, 1,410 lines");
    let same_moments = "These lines are from the same moments of the movie.";
    assert_eq!(asked.said.iter().filter(|said| *said == same_moments).count(), 1);

    // The lines as they are, in any writing.
    let page = at_subtitles();
    assert_eq!(track(&page, &subtitles(11)).lines[0], "どこへ行くの?");
    assert_eq!(track(&page, &subtitles(10)).lines.len(), 3);
    // Without lines there is nothing to say of them, and none to compare those of a single track with.
    assert_eq!(track(&page, &subtitles(12)).lines, Vec::<String>::new());
    let sound = Sample::opened("tracks").asked();
    assert!(all_of(sound.clone()).iter().all(|group| group.lines.is_empty()));
    assert!(!sound.said.iter().any(|said| said == same_moments));
    let one = with("kettles", |doc| doc.titles[0].items.last_mut().unwrap().evidence.clear());
    assert!(!one.asked().said.iter().any(|said| said == same_moments));
}

#[test]
fn subtitles_that_were_not_read_say_so() {
    let not_read = "lazymkv could not read these subtitles.";
    let page = at_subtitles();
    let unread = track(&page, &subtitles(9));
    assert_eq!(unread.about, ["English, 1,209 lines", "It is kept as the usual subtitles.", not_read]);
    assert_eq!(unread.lines, Vec::<String>::new());
    let says_so = |page: &Sample| {
        all_of(page.asked()).iter().filter(|group| group.about.iter().any(|about| about == not_read)).count()
    };
    assert_eq!(says_so(&page), 1);
    // Lines that are there were read.
    let some = with("kettles", |doc| {
        let evidence = Evidence { kind: "unread".to_string(), text: "the time cap was reached".to_string() };
        doc.titles[0].items.last_mut().unwrap().evidence.push(evidence);
    });
    assert_eq!(says_so(&some), 0);
}

#[test]
fn where_a_player_lists_the_track() {
    let play = |page: &Sample, field: &str| track(page, field).play.expect("the video can be played");
    let page = Sample::opened("tracks");
    let third = play(&page, &sound(3));
    assert_eq!((third.label.as_str(), third.video), ("Play the movie", key(1)));
    assert_eq!(third.place.as_deref(), Some("In your player this is sound track 3."));
    let of_subtitles = play(&at_subtitles(), &subtitles(8)).place;
    assert_eq!(of_subtitles.as_deref(), Some("In your player this is subtitle track 2."));
    // It is the file's number and not the question's.
    let moved = with("tracks", |doc| doc.titles[0].tracks[2].place = Some(5));
    assert_eq!(play(&moved, &sound(3)).place.as_deref(), Some("In your player this is sound track 5."));
    // Where the document does not know it, nothing is said, and the video plays all the same.
    let unknown = with("tracks", |doc| doc.titles[0].tracks[2].place = None);
    assert_eq!(play(&unknown, &sound(3)).place, None);
    assert!(play(&unknown, &sound(2)).place.is_some());
    // The video of the question.
    let second = Sample::opened("everything").at(&QuestionId::Sound(key(2))).asked();
    assert_eq!(second.open[0].play.as_ref().map(|play| play.label.as_str()), Some("Play video 2"));
    // Without a file there is no button to stand under.
    let no_file = with("tracks", |doc| doc.titles[0].staged_path = None);
    assert_eq!(track(&no_file, &sound(3)).play, None);
}

#[test]
fn every_track_has_a_name_of_its_own() {
    let names_of = |page: Sample| all_of(page.asked()).into_iter().map(|group| group.name).collect::<Vec<_>>();
    let (sounds, texts) = (names_of(Sample::opened("tracks")), names_of(at_subtitles()));
    assert_eq!((sounds.len(), texts.len()), (6, 24));
    let all: BTreeSet<&String> = sounds.iter().chain(&texts).collect();
    assert_eq!(all.len(), 30);
    assert_eq!(sounds[0], "Sound track 2, English");
    assert_eq!(texts[0], "Subtitle track 1, English");
    assert_eq!(texts[4], "Subtitle track 5, Japanese");

    // Without a language that has a name, the number alone.
    let unnamed = with("kettles", |doc| {
        doc.titles[0].tracks[1].language = None;
        doc.titles[0].tracks[2].language = Some("qqq".to_string());
    });
    assert_eq!(names_of(unnamed), ["Subtitle track 1", "Subtitle track 2"]);
    let unnamed = with("tracks", |doc| doc.titles[0].tracks[1].language = Some("und".to_string()));
    assert_eq!(names_of(unnamed)[0], "Sound track 2");
}

#[test]
fn your_answer_for_tracks() {
    let two = Sample::opened("kettles");
    assert_eq!(two.asked().your_answer, "Your answer: the first track is kept, the second is kept.");
    let two = two.answered(&subtitles(10), "drop");
    assert_eq!(two.asked().your_answer, "Your answer: the first track is kept, the second is left out.");
    let two = two.answered(&subtitles(9), "commentary");
    assert_eq!(two.asked().your_answer, "Your answer: the first track is left out, the second is left out.");

    let three = with_so_many(3).answered(&sound(3), "drop").asked().your_answer;
    assert_eq!(three, "Your answer: the first track is kept, the second is kept, the third is left out.");
    let four = with_so_many(4);
    assert_eq!(four.asked().your_answer, "Your answer: 4 tracks are kept.");
    let four = four.answered(&sound(2), "drop");
    assert_eq!(four.asked().your_answer, "Your answer: 3 tracks are kept, 1 is left out.");
    let four = four.answered(&sound(3), "drop").answered(&sound(4), "drop");
    assert_eq!(four.asked().your_answer, "Your answer: 1 track is kept, 3 are left out.");
    let four = four.answered(&sound(1), "drop");
    assert_eq!(four.asked().your_answer, "Your answer: 4 tracks are left out.");

    // One that was chosen to play first, and not one that would anyway.
    let first = |page: Sample| page.answered(&sound(3), "default").asked().your_answer;
    let expected = "Your answer: 5 tracks are kept, 1 is left out. The third plays first.";
    assert_eq!(first(Sample::opened("tracks")), expected);
    let all_kept = "Your answer: the first track is kept, the second is kept, the third is kept.";
    assert_eq!(first(with_so_many(3)), format!("{all_kept} The third plays first."));
    let mut passed = Sample::opened("tracks");
    passed.flow.accept(&sound(1)).unwrap();
    assert_eq!(passed.asked().your_answer, "Your answer: 5 tracks are kept, 1 is left out.");
    // The eleventh has a number for a name.
    let many = with("tracks", |doc| {
        let (video, point) = (&mut doc.titles[0], &mut doc.points[0]);
        for stream in 31..=35 {
            let mut item = video.items.iter().find(|item| item.id == sound(3)).unwrap().clone();
            (item.id, item.stream) = (sound(stream), Some(stream));
            point.items.push(item.id.clone());
            video.items.push(item);
        }
    });
    let says = many.answered(&sound(35), "default").asked().your_answer;
    assert_eq!(says, "Your answer: 10 tracks are kept, 1 is left out. Track 11 plays first.");
}

/// An older or a newer engine: a track that a question has and the video's list of tracks lacks keeps its row and its
/// answers.
#[test]
fn a_track_that_is_not_in_the_list_can_be_answered() {
    let page = with("tracks", |doc| doc.titles[0].tracks.clear());
    let second = track(&page, &sound(2));
    assert_eq!((second.head.as_deref(), second.name.as_str()), (Some("Second track"), "Sound track 2"));
    assert_eq!((second.about, chosen(&track(&page, &sound(2)))), (vec![], vec!["keep"]));
    assert_eq!(second.play.map(|play| play.place), Some(None));
    // Its lines stand there too.
    let page = with("kettles", |doc| doc.titles[0].tracks.clear());
    assert_eq!(track(&page, &subtitles(9)).lines.len(), 3);
    // Nobody can tell what becomes of a track, so nothing is said of any.
    let page = with("tracks", |doc| doc.titles[0].tracks[4].became = Became::Other);
    assert!(all_of(page.asked()).iter().all(|group| group.about.len() == 1));
}
