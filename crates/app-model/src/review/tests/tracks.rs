//! Tests of the questions about the sound and the subtitles.

use lazymkv_core::menu::AudioRole;
use lazymkv_core::review_doc::{DocTitle, Evidence};
use lazymkv_core::review_facts::Became;
use lazymkv_core::tracks::audio::AudioDrop;
use lazymkv_core::tracks::SoundKind;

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

/// lazymkv's decision for the sound track `stream` is another one, with the item as the engine writes it then.
fn is_kept_as(video: &mut DocTitle, stream: u32, kind: SoundKind) {
    decide(video, stream, Became::KeptSound { kind: Some(kind) });
    let item = video.items.iter_mut().find(|item| item.id == sound(stream)).unwrap();
    item.stands = if kind == SoundKind::Commentary { "commentary" } else { "keep" }.to_string();
    item.special = true;
}

fn is_left_out(video: &mut DocTitle, stream: u32, why: AudioDrop) {
    decide(video, stream, Became::LeftOutSound { why, by_rules: true });
    let item = video.items.iter_mut().find(|item| item.id == sound(stream)).unwrap();
    (item.stands, item.out_by_rules) = ("drop".to_string(), true);
}

fn decide(video: &mut DocTitle, stream: u32, became: Became) {
    video.tracks.iter_mut().find(|track| track.stream == stream).unwrap().became = became;
}

/// `page` with a user's answer to each of these sound tracks.
fn answered(page: &Sample, answers: &[(u32, &str)]) -> Sample {
    answers.iter().fold(page.clone(), |page, (stream, word)| page.answered(&sound(*stream), word))
}

/// What the page says of the sound track `stream` under its name.
fn became(page: &Sample, stream: u32) -> Vec<String> {
    track(page, &sound(stream)).about.split_off(1)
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

/// The sentence under a track's name goes once an answer says something else, and what stands below it stays where it
/// is, also under the mouse.
#[test]
fn a_sentence_that_goes_leaves_its_room() {
    let sentence = |group: &Group| group.about.get(1).cloned();
    let room = |page: &Sample, stream: u32| track(page, &sound(stream)).room;
    let page = Sample::opened("tracks");
    assert!(all_of(page.asked()).iter().all(|group| group.room.is_none()));
    assert_eq!(room(&answered(&page, &[(2, "drop")]), 2).as_deref(), Some("It is kept."));
    // The one that played first says nothing any more, though the answer is that of another track.
    assert_eq!(room(&answered(&page, &[(3, "default")]), 1).as_deref(), Some("It plays first."));
    // It is the sentence that was there just before the answer, and not the one of the beginning.
    let copy = answered(&with_a_copy(), &[(1, "drop")]);
    assert_eq!((became(&copy, 2), room(&copy, 2)), (vec![GOES_TOO.to_string()], None));
    assert_eq!(room(&answered(&copy, &[(2, "keep")]), 2).as_deref(), Some(GOES_TOO));
    // Nobody can tell what becomes of the others, so every sentence goes.
    let twice = with("tracks", |doc| is_left_out(&mut doc.titles[0], 3, AudioDrop::Duplicate { of: 2 }));
    let hangs = answered(&twice, &[(2, "drop")]);
    let [before, after] = [&twice, &hangs].map(|page| all_of(page.asked()));
    assert!(before.iter().all(|group| sentence(group).is_some()));
    for (before, after) in before.iter().zip(&after) {
        assert_eq!((sentence(after), &after.room), (None, &sentence(before)), "{}", after.name);
    }
    // Where there was none, there is no room for one either.
    let another = with("tracks", |doc| doc.built_for.as_mut().expect("what it is made for").another = true);
    assert!(all_of(answered(&another, &[(2, "drop")]).asked()).iter().all(|group| group.room.is_none()));
}

/// The same for each answer to each track of every sample, and for a second answer after it.
#[test]
fn no_answer_to_a_track_moves_its_own_answers() {
    let stands = |group: &Group| group.room.clone().or(group.about.get(1).cloned());
    let mut tried = 0;
    for (name, _) in FILES {
        let page = Sample::opened(name);
        for question in page.flow.questions() {
            if !matches!(question.id, QuestionId::Sound(_) | QuestionId::Subtitles(_)) {
                continue;
            }
            let page = page.clone().at(&question.id);
            for group in all_of(page.asked()) {
                let mut now = page.clone();
                for word in group.answers.iter().chain(group.answers.first()).map(|answer| answer.word.as_str()) {
                    now = now.answered(&group.field, word);
                    let after = all_of(now.asked());
                    let own = after.iter().find(|each| each.field == group.field).unwrap();
                    assert_eq!(stands(own), stands(&group), "{name}, {}: {word}", group.field);
                    // Nor does it take the room of another track's sentence away.
                    for (before, after) in all_of(page.asked()).iter().zip(&after) {
                        let at = format!("{name}, {}: {word}", after.field);
                        assert_eq!(stands(before).is_some(), stands(after).is_some(), "{at}");
                        assert!(after.room.is_none() || after.about.len() < before.about.len(), "{at}");
                    }
                    tried += 1;
                }
            }
        }
    }
    assert!(tried > 100, "{tried}");
}

/// A commentary plays first where it is the only sound that is kept, and no longer once the user keeps another track.
#[test]
fn a_commentary_that_played_first_gives_the_place_away() {
    let page = with("tracks", |doc| {
        let video = &mut doc.titles[0];
        video.tracks.retain(|track| ![3, 4, 5, 6].contains(&track.stream));
        is_kept_as(video, 1, SoundKind::Commentary);
        is_left_out(video, 2, AudioDrop::UnwantedLanguage);
        doc.points[0].items.truncate(2);
    });
    assert_eq!(became(&page, 1), ["It is kept as a commentary. It plays first."]);
    for word in ["default", "keep"] {
        let page = answered(&page, &[(2, word)]);
        assert_eq!(became(&page, 1), ["It is kept as a commentary."], "{word}");
    }
    // It has the place again as the movie's own sound, which its answer says.
    assert_eq!(became(&answered(&page, &[(1, "default")]), 1), Vec::<String>::new());
}

/// What a simpler copy says that went with the track that the user left out.
const GOES_TOO: &str = "It is left out too, since it is a simpler copy of a track that you left out. To keep it, \
    choose \"Keep it.\"";

/// The tracks 1 to 3, where the second is a simpler copy of the first.
fn with_a_copy() -> Sample {
    with("tracks", |doc| {
        is_kept_as(&mut doc.titles[0], 2, SoundKind::SimplerCopy);
        doc.points[0].items.truncate(3);
    })
}

#[test]
fn a_simpler_copy_goes_with_its_track() {
    let page = with_a_copy();
    assert_eq!(became(&page, 2), ["It is kept. It is a simpler copy of another sound track."]);
    let all_kept = "Your answer: the first track is kept, the second is kept, the third is kept.";
    assert_eq!(page.asked().your_answer, all_kept);

    let left = answered(&page, &[(1, "drop")]);
    assert_eq!(became(&left, 2), [GOES_TOO]);
    // The answer that the sentence names is there.
    assert_eq!(answer(&track(&left, &sound(2)), "keep").head, "Keep it.");
    let says = "Your answer: the first track is left out, the second is left out, the third is kept.";
    assert_eq!(left.asked().your_answer, says);
    // One that lazymkv left out itself says why, as before.
    let before = with("tracks", |doc| is_left_out(&mut doc.titles[0], 2, AudioDrop::Derived));
    assert_eq!(became(&before, 2), ["It is left out. It is a simpler copy of another sound track."]);
    // It goes also when the user says that it stays as it is. Kept as the movie's own sound it needs no other track.
    let as_it_is = answered(&left, &[(2, "as_it_is")]);
    assert_eq!((became(&as_it_is, 2), as_it_is.asked().your_answer), (became(&left, 2), says.to_string()));
    let own = answered(&left, &[(2, "keep")]).asked().your_answer;
    assert_eq!(own, "Your answer: the first track is left out, the second is kept, the third is kept.");
    // The same where the tracks are counted.
    let all = with("tracks", |doc| is_kept_as(&mut doc.titles[0], 2, SoundKind::SimplerCopy));
    assert_eq!(all.asked().your_answer, "Your answer: 5 tracks are kept, 1 is left out.");
    let says = answered(&all, &[(1, "drop")]).asked().your_answer;
    assert_eq!(says, "Your answer: 3 tracks are kept, 3 are left out.");
}

#[test]
fn a_simpler_copy_of_a_commentary_is_one() {
    let page = answered(&with_a_copy(), &[(1, "commentary")]);
    assert_eq!(became(&page, 2), ["It is kept as a commentary."]);
    let says = "Your answer: the first track is kept, the second is kept, the third is kept.";
    assert_eq!(page.asked().your_answer, says);
    // Where commentaries are not kept, both go.
    let mut doc = page.flow.doc().clone();
    doc.titles[0].items.iter_mut().for_each(|item| item.commentary_stays = false);
    let page = answered(&Sample::of(doc), &[(1, "commentary")]);
    assert_eq!(became(&page, 2), [GOES_TOO]);
    let says = "Your answer: the first track is left out, the second is left out, the third is kept.";
    assert_eq!(page.asked().your_answer, says);
}

/// Where an answer to one track can bring back another one, only what the user answered is sure.
#[test]
fn only_the_answered_tracks_are_named_where_another_one_hangs_on_them() {
    let twice = |asked_about: &[u32]| {
        with("tracks", |doc| {
            is_left_out(&mut doc.titles[0], 3, AudioDrop::Duplicate { of: 2 });
            doc.points[0].items.retain(|id| asked_about.iter().any(|stream| *id == sound(*stream)));
        })
    };
    let page = twice(&[1, 2, 3]);
    let says = |page: &Sample| page.asked().your_answer;
    assert_eq!(says(&page), "Your answer: the first track is kept, the second is kept, the third is left out.");
    assert_eq!(became(&page, 3), ["It is left out. Another sound track is exactly the same."]);

    let hangs = answered(&page, &[(2, "drop")]);
    assert!((1..=3).all(|stream| became(&hangs, stream).is_empty()));
    let chooses = "lazymkv chooses the others by itself.";
    assert_eq!(says(&hangs), format!("Your answer: the second track is left out. {chooses}"));
    // The one that plays first is named after them.
    let first = answered(&hangs, &[(1, "keep")]);
    assert_eq!(says(&first), format!("Your answer: the first track is kept, the second is left out. {chooses}"));
    let others = answered(&twice(&[1, 2, 3, 4]), &[(2, "drop"), (4, "default")]);
    let kept = "Your answer: the second track is left out, the fourth is kept. The fourth plays first.";
    assert_eq!(says(&others), format!("{kept} {chooses}"));
    // Every track of the question has an answer, so there are no others.
    let both = answered(&twice(&[2, 3]), &[(2, "drop"), (3, "commentary")]);
    assert_eq!(says(&both), "Your answer: the first track is left out, the second is kept.");
    // A question without an answer says what stands.
    let subtitles = QuestionId::Subtitles(key(1));
    let untouched = says(&page.at(&subtitles));
    assert!(untouched.contains(" are kept"), "{untouched}");
    assert_eq!(says(&hangs.at(&subtitles)), untouched);
}

/// An answer that says what stands holds its track, whatever the engine makes of the others (RP-E82).
#[test]
fn a_track_that_the_user_keeps_as_it_stands_is_named() {
    let chooses = "lazymkv chooses the others by itself.";
    let says = |page: &Sample| page.asked().your_answer;
    // The menu calls the first two commentaries, so what becomes of the second hangs on the answer to the first.
    let menu = with("tracks", |doc| {
        let role = Some(AudioRole::Commentary);
        doc.points[0].facts.push(Fact::MenuOnMain { title: key(1), role });
        doc.points[0].items.truncate(3);
    });
    let both = answered(&menu, &[(1, "keep"), (2, "keep")]);
    assert_eq!(says(&both), format!("Your answer: the first track is kept, the second is kept. {chooses}"));
    // Alone it changes nothing, so nothing hangs on it.
    let alone = answered(&menu, &[(2, "keep")]);
    assert_eq!(says(&alone), "Your answer: the first track is kept, the second is kept, the third is kept.");

    let hangs = with("tracks", |doc| is_left_out(&mut doc.titles[0], 3, AudioDrop::Duplicate { of: 2 }));
    let hangs = answered(&hangs, &[(2, "drop")]);
    let expected = |kept: &str| format!("Your answer: {kept} {chooses}");
    assert_eq!(says(&hangs), expected("the second track is left out."));
    for (stream, word, kept) in [
        (4, "commentary", "the second track is left out, the fourth is kept."),
        (1, "default", "the first track is kept, the second is left out. The first plays first."),
        // The engine is not told of "Keep it as it is." on a track that is special.
        (6, "as_it_is", "the second track is left out."),
    ] {
        assert_eq!(says(&answered(&hangs, &[(stream, word)])), expected(kept), "{stream} {word}");
    }
    // It is told that a track stays out which could come back by itself (`stands_as`), so nothing hangs any more.
    let out = answered(&hangs, &[(3, "drop")]);
    assert_eq!(says(&out), "Your answer: 3 tracks are kept, 3 are left out.");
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
    let same_moments = "These lines are from the same moments of the movie, where a track has lines there.";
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

/// A screen reader hears what stands above the track, and its language.
#[test]
fn every_track_has_a_name_of_its_own() {
    let names_of = |page: Sample| all_of(page.asked()).into_iter().map(|group| group.name).collect::<Vec<_>>();
    let (sounds, texts) = (names_of(Sample::opened("tracks")), names_of(at_subtitles()));
    let different = |names: &[String]| names.iter().collect::<BTreeSet<_>>().len();
    assert_eq!((sounds.len(), different(&sounds)), (6, 6));
    assert_eq!((texts.len(), different(&texts)), (24, 24));
    assert_eq!(sounds[0], "Second track, English");
    assert_eq!((texts[0].as_str(), texts[4].as_str()), ("First track, English", "Fifth track, Japanese"));
    assert!(texts.iter().any(|name| name.starts_with("Track 11, ")), "{texts:?}");

    // Without a language that has a name, the head alone.
    let unnamed = with("kettles", |doc| {
        doc.titles[0].tracks[1].language = None;
        doc.titles[0].tracks[2].language = Some("qqq".to_string());
    });
    assert_eq!(names_of(unnamed), ["First track", "Second track"]);
    let unnamed = with("tracks", |doc| doc.titles[0].tracks[1].language = Some("und".to_string()));
    assert_eq!(names_of(unnamed)[0], "Second track");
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
    let says = many.clone().answered(&sound(35), "default").asked().your_answer;
    assert_eq!(says, "Your answer: 10 tracks are kept, 1 is left out. Track 11 plays first.");
    // Alone it is counted, since it has no word for its place.
    let mut doc = many.flow.doc().clone();
    doc.titles[0].tracks[4].became = Became::Other;
    let alone = |word: &str| Sample::of(doc.clone()).answered(&sound(35), word).asked().your_answer;
    let chooses = "lazymkv chooses the others by itself.";
    assert_eq!(alone("drop"), format!("Your answer: 1 track is left out. {chooses}"));
    assert_eq!(alone("default"), format!("Your answer: 1 track is kept. Track 11 plays first. {chooses}"));
}

/// An older or a newer engine: a track that a question has and the video's list of tracks lacks keeps its row and its
/// answers.
#[test]
fn a_track_that_is_not_in_the_list_can_be_answered() {
    let page = with("tracks", |doc| doc.titles[0].tracks.clear());
    let second = track(&page, &sound(2));
    assert_eq!((second.head.as_deref(), second.name.as_str()), (Some("Second track"), "Second track"));
    assert_eq!((second.about, chosen(&track(&page, &sound(2)))), (vec![], vec!["keep"]));
    assert_eq!(second.play.map(|play| play.place), Some(None));
    // Its lines stand there too.
    let page = with("kettles", |doc| doc.titles[0].tracks.clear());
    assert_eq!(track(&page, &subtitles(9)).lines.len(), 3);
    // Nobody can tell what becomes of a track, so nothing is said of any.
    let page = with("tracks", |doc| doc.titles[0].tracks[4].became = Became::Other);
    assert!(all_of(page.asked()).iter().all(|group| group.about.len() == 1));
}
