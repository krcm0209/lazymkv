//! Tests of the last page, and of the second question before something is deleted or replaced.

use lazymkv_core::review_doc::ItemKind;
use serde_json::{json, Value};

use super::*;
use crate::review::last::{self, step_of, Block, Last, Row, Sure};
use crate::samples::NOW;

const DAY: u64 = 86_400;
const KETTLES: &str = "Seven Quiet Kettles";
/// The movie's own folder, and its file as the sheets have it.
const FOLDER: &str = "Seven Quiet Kettles (1994) {tmdb-900001}";
const FILE: &str = "Seven Quiet Kettles (1994) {tmdb-900001} - 2160p";
const BY_ITSELF: &str = "lazymkv chooses the sound and the subtitles by itself, and asks if it is not sure.";
const THE_OTHERS: &str = "lazymkv does what you answered, and chooses the other sound and subtitles by itself.";
const WHICH_FIRST: &str = "lazymkv chooses which sound track plays first.";
const NOT_YET: &str = "Nothing is chosen yet.";
const DAMAGED: &str = "It may be damaged, and is used as it is.";

fn track(number: u32, kind: &str) -> String {
    format!("{} {kind}", key(number))
}

fn collision(number: u32) -> String {
    track(number, "collision")
}

/// The sample `name` with these answers, at its end.
fn ended(name: &str, answers: &[(&str, &str)]) -> Sample {
    let page = answers.iter().fold(Sample::opened(name), |page, (field, word)| page.answered(field, word));
    Sample { at: Step::LookItOver, ..page }
}

fn end_of(name: &str, answers: &[(&str, &str)]) -> Last {
    ended(name, answers).last()
}

fn line<'a>(block: &'a Block, name: &str) -> Option<&'a Row> {
    block.rows.iter().find(|row| row.name == name)
}

/// The lines of the row `name`; none where the block has no such row.
fn lines<'a>(block: &'a Block, name: &str) -> Vec<&'a str> {
    line(block, name).into_iter().flat_map(|row| row.text.iter().map(String::as_str)).collect()
}

/// Every text of the page.
fn texts(last: &Last) -> Vec<&str> {
    let blocks = last.blocks.iter().flat_map(|block| {
        [&block.title, &block.under].into_iter().chain(block.rows.iter().flat_map(|row| &row.text))
    });
    let missing = last.missing.iter().map(|missing| &missing.text);
    last.said.iter().chain(blocks).chain(&last.foot).chain(missing).map(String::as_str).collect()
}

fn at(id: QuestionId) -> Option<Step> {
    Some(Step::Question(id))
}

/// The answers of `everything` in a new folder, with both files and the damaged copy as it is.
fn all_answered() -> Vec<(String, String)> {
    let word = |field: String, word: &str| (field, word.to_string());
    vec![
        word(FOLDER_ID.to_string(), "new"),
        word(row(1), "feature"),
        word(row(2), "cut Extended Cut"),
        word(collision(1), "keep_both"),
        word(DAMAGE_ID.to_string(), "use"),
    ]
}

fn everything(more: &[(&str, &str)]) -> Last {
    let all = all_answered();
    let answers: Vec<(&str, &str)> = all.iter().map(|(field, word)| (field.as_str(), word.as_str())).collect();
    end_of("everything", &[&answers, more].concat())
}

// ---- What will happen ----

#[test]
fn a_block_for_each_kept_video() {
    let last = everything(&[]);
    assert_eq!(last.said, ["This goes to your library. Nothing is sent before you press the button."]);
    assert_eq!(last.foot, ["lazymkv remembers your answers for this disc."]);
    assert_eq!(last.missing, None);
    let row = |name, text: &[&str], change| {
        let text = text.iter().map(|line| line.to_string()).collect();
        Row { name, text, change, replaces: false, of: None }
    };
    let folder = format!("Movies, {FOLDER}");
    let sound = ["English, for 8 speakers. It plays first.", "English, for 2 speakers."];
    let subtitles = ["English, 1,224 lines.", "English, 1,410 lines."];
    let block = |number: u32, under: &str, version: &str, file: Row| Block {
        title: KETTLES.to_string(),
        under: under.to_string(),
        rows: [
            row("Folder", &[&folder], at(QuestionId::Folder)),
            row("Version", &[version], at(TITLES)),
            row("Sound", &sound, at(QuestionId::Sound(key(number)))),
            row("Subtitles", &subtitles, at(QuestionId::Subtitles(key(number)))),
            file,
        ]
        .into_iter()
        .map(|row| Row { of: (row.name != "Folder").then(|| format!("video {number}")), ..row })
        // The answer about the copy goes for all of it, and only the second video may be damaged.
        .chain((number == 2).then(|| row("Copy", &[DAMAGED], at(QuestionId::Damage))))
        .collect(),
    };
    let both = format!("Both files are kept: {FILE} 2.");
    let first = row("File", &[&both], at(QuestionId::Collision(key(1))));
    let second = row("File", &[&format!("{FILE} Extended Cut")], None);
    let expected = [
        block(1, "Video 1, 1994, 2 h 12 min", "The movie.", first),
        block(2, "Video 2, 1994, 2 h 26 min", "The Extended Cut.", second),
    ];
    assert_eq!(last.blocks, expected);
    // What a screen reader says for the buttons. The folder is the same for both videos.
    let reads = |block: &Block| block.rows.iter().map(Row::change_reads).collect::<Vec<String>>();
    let expected = [
        "Change the folder",
        "Change the version of video 2",
        "Change the sound of video 2",
        "Change the subtitles of video 2",
        "Change the file of video 2",
        "Change the copy",
    ];
    assert_eq!(reads(&last.blocks[1]), expected);

    // A video that is left out has no block, and the first one says so.
    let last = everything(&[(&self::row(2), "not_wanted")]);
    assert_eq!(last.blocks.len(), 1);
    assert_eq!(lines(&last.blocks[0], "Version"), ["The movie.", "A video of 2 h 26 min is left out."]);
    let expected = ["folder", "version", "sound", "subtitles", "file"].map(|name| format!("Change the {name}"));
    assert_eq!(reads(&last.blocks[0]), expected);
}

/// The movie stands first, as in "Your answer", and each video that goes elsewhere is told of once.
#[test]
fn every_video_is_told_of_once() {
    let versions = |answers: [&str; 3]| {
        let fields = [row(1), row(2), row(3)];
        let answers: Vec<(&str, &str)> = fields.iter().map(String::as_str).zip(answers).collect();
        let last = end_of("versions", &answers);
        let of = |block: &Block| (block.under.clone(), lines(block, "Version").join(" "));
        last.blocks.iter().map(of).collect::<Vec<(String, String)>>()
    };
    let said = |under: &str, version: &str| (under.to_string(), version.to_string());
    // The fourth video was never taken from the copy, so nobody left it out.
    let one = [said("Video 1, 1994, 2 h 12 min", "The movie. 2 videos are left out.")];
    assert_eq!(versions(["feature", "not_wanted", "not_wanted"]), one);
    let turned = [
        said("Video 3, 1994, 1 h 58 min", "The movie. A video of 2 h 12 min is left out."),
        said("Video 2, 1994, 2 h 26 min", "The Extended Cut."),
    ];
    assert_eq!(versions(["not_wanted", "cut Extended Cut", "feature"]), turned);

    // A name that begins with "The" already.
    let named = end_of("unjudged", &[(&row(1), "feature"), (&row(2), "cut The Quiet Cut")]);
    assert_eq!(lines(&named.blocks[1], "Version"), ["The Quiet Cut."]);

    // A length that nobody knows.
    let mut doc = document("unjudged");
    doc.titles.iter_mut().for_each(|title| title.seconds = None);
    doc.identity.candidates.clear();
    (doc.identity.year, doc.built_for.as_mut().unwrap().year) = (None, None);
    let last = Sample::of(doc).last();
    assert_eq!((last.blocks[0].title.as_str(), last.blocks[0].under.as_str()), (KETTLES, "Video 1"));
    assert_eq!(lines(&last.blocks[0], "Version"), ["The movie.", "A video is left out."]);

    // Extras, where the user keeps them. After a whole copy a video that nobody named is one too, or only repeats
    // another one, which lazymkv finds out later.
    let extras = |answers: &[(u32, &str)]| {
        let mut doc = document("whole-copy");
        doc.extras_kept = true;
        doc.titles.iter_mut().for_each(|title| title.items[0].answers.push("extra".to_string()));
        let page = answers.iter().fold(Sample::of(doc), |page, (number, word)| page.answered(&row(*number), word));
        lines(&page.last().blocks[0], "Version").into_iter().map(str::to_string).collect::<Vec<String>>()
    };
    let open = "A video without an answer is kept as an extra, unless it only repeats another video.";
    assert_eq!(extras(&[(1, "feature")]), ["The movie.", open]);
    let all = [(1, "feature"), (2, "not_wanted"), (3, "extra"), (4, "extra")];
    let said = ["The movie.", "A video of 2 h 26 min is left out.", "2 videos are extras."];
    assert_eq!(extras(&all), said);
    assert_eq!(extras(&[(1, "feature"), (2, "extra")])[1..], ["A video of 2 h 26 min is an extra.", open]);
}

/// lazymkv finds most extras by itself and asks nothing about them, and they go to the library all the same.
#[test]
fn every_extra_that_goes_to_the_library_is_counted() {
    let counted = |mut doc: ReviewDoc, count: u32| {
        let extra = |number: u32| json!({"key": key(number), "scan_title": number});
        doc.extras = serde_json::from_value((20..20 + count).map(extra).collect()).unwrap();
        Sample::of(doc)
    };
    let version = |page: &Sample| lines(&page.last().blocks[0], "Version").join(" ");
    // The document only counts them.
    assert_eq!(version(&counted(document("kettles"), 0)), "The movie.");
    assert_eq!(version(&counted(document("kettles"), 1)), "The movie. A video is an extra.");
    assert_eq!(version(&counted(document("kettles"), 3)), "The movie. 3 videos are extras.");
    // It lists one and asks nothing about it.
    let listed = |left_out: bool| {
        let mut doc = document("kettles");
        let mut extra = document("versions").titles[1].clone();
        extra.seconds = Some(300);
        extra.items[0].stands = "extra".to_string();
        (extra.left_out, extra.not_extracted) = (left_out.then(|| "it repeats title 1".to_string()), left_out);
        doc.titles.push(extra);
        doc
    };
    assert_eq!(version(&counted(listed(false), 0)), "The movie. A video of 5 min is an extra.");
    assert_eq!(version(&counted(listed(false), 1)), "The movie. 2 videos are extras.");
    // One that was never taken from the disc goes nowhere.
    assert_eq!(version(&counted(listed(true), 0)), "The movie.");
    // One that is asked about counts beside them.
    let mut asks = document("versions");
    asks.extras_kept = true;
    asks.titles.iter_mut().for_each(|title| title.items[0].answers.push("extra".to_string()));
    let answered = |page: Sample, answers: [(u32, &str); 3]| {
        answers.iter().fold(page, |page, (number, word)| page.answered(&row(*number), word))
    };
    let one = [(1, "feature"), (2, "not_wanted"), (3, "extra")];
    let said = version(&answered(counted(asks.clone(), 3), one));
    assert_eq!(said, "The movie. A video of 2 h 26 min is left out. 4 videos are extras.");
    let said = version(&answered(counted(asks.clone(), 0), one));
    assert_eq!(said, "The movie. A video of 2 h 26 min is left out. A video of 1 h 58 min is an extra.");
    // And so does one that stands as an extra and has no answer.
    (asks.titles[2].items[0].stands, asks.titles[2].items[0].proposed) = ("extra".to_string(), None);
    let stands = |count: u32| {
        let page = counted(asks.clone(), count).answered(&row(1), "feature").answered(&row(2), "not_wanted");
        assert_eq!(page.flow.given(&row(3)), None);
        version(&page)
    };
    assert_eq!(stands(3), "The movie. A video of 2 h 26 min is left out. 4 videos are extras.");
    assert_eq!(stands(0), said);

    // After a whole copy they are taken from it too.
    let whole = |count: u32| answered(counted(document("whole-copy"), count), [
        (1, "feature"),
        (2, "not_wanted"),
        (3, "not_wanted"),
    ]);
    let takes = |page: &Sample| page.last().foot[0].clone();
    assert!(takes(&whole(0)).starts_with("lazymkv takes this video from the copy now."), "{}", takes(&whole(0)));
    assert!(takes(&whole(1)).starts_with("lazymkv takes these videos from the copy now."), "{}", takes(&whole(1)));
    assert!(version(&whole(1)).ends_with("A video is an extra."), "{}", version(&whole(1)));
    // No video is the movie yet, so no block can tell of them.
    let open = counted(document("whole-copy"), 3).last();
    assert_eq!((open.blocks.len(), open.foot.len()), (0, 0));
    assert_eq!(open.said, ["3 videos are extras.", "Nothing is sent before you press the button."]);
}

#[test]
fn a_line_without_a_question_has_no_change() {
    let last = end_of("kettles", &[(&track(1, "sub 10"), "commentary")]);
    let [block] = last.blocks.as_slice() else { panic!("{last:?}") };
    assert_eq!((block.title.as_str(), block.under.as_str()), (KETTLES, "1994, 2 h 12 min"));
    let shown: Vec<(&str, Vec<&str>, bool)> =
        block.rows.iter().map(|row| (row.name, lines(block, row.name), row.change.is_some())).collect();
    let expected = [
        ("Folder", vec!["Movies, Seven Quiet Kettles (1994)"], false),
        ("Version", vec!["The movie."], false),
        ("Sound", vec!["English, for 8 speakers. It plays first."], false),
        ("Subtitles", vec!["English, 1,224 lines."], true),
        ("Left out", vec!["2 subtitle tracks."], false),
        ("File", vec!["Seven Quiet Kettles (1994) - 2160p"], false),
    ];
    assert_eq!(shown, expected);
}

#[test]
fn what_is_left_out_is_one_line() {
    let left = |name: &str, answers: &[(&str, &str)]| {
        let answers: Vec<(String, &str)> = answers.iter().map(|(kind, word)| (track(1, kind), *word)).collect();
        let answers: Vec<(&str, &str)> = answers.iter().map(|(field, word)| (field.as_str(), *word)).collect();
        let last = end_of(name, &answers);
        lines(&last.blocks[0], "Left out").into_iter().map(str::to_string).collect::<Vec<String>>()
    };
    assert_eq!(left("tracks", &[]), ["1 sound track."]);
    assert_eq!(left("tracks", &[("audio 6", "drop"), ("sub 7", "drop")]), ["2 sound tracks and 1 subtitle track."]);
    let more = [("sub 7", "drop"), ("sub 9", "drop")];
    assert_eq!(left("tracks", &more), ["1 sound track and 2 subtitle tracks."]);
    // Nothing is left out, and no line says that it is 0.
    let last = everything(&[]);
    assert!(last.blocks.iter().all(|block| line(block, "Left out").is_none()));
    assert_eq!(left("everything", &[("audio 2", "drop")]), ["1 sound track."]);
}

/// Where nothing of a kind is kept the line says so. Where the disc has nothing of it there is no line.
#[test]
fn a_kind_without_a_kept_track() {
    let none = [(track(1, "sub 3"), "drop"), (track(1, "sub 4"), "drop")];
    let none: Vec<(&str, &str)> = none.iter().map(|(field, word)| (field.as_str(), *word)).collect();
    let block = &everything(&none).blocks[0];
    let subtitles = line(block, "Subtitles").unwrap();
    assert_eq!(subtitles.text, ["No subtitles are kept."]);
    assert_eq!(subtitles.change, at(QuestionId::Subtitles(key(1))));
    assert_eq!(lines(block, "Left out"), ["2 subtitle tracks."]);

    let mut doc = document("nothing-asked");
    let has = |kind: ItemKind| kind != ItemKind::Subtitle;
    doc.titles[0].items.retain(|item| has(item.kind));
    doc.titles[0].tracks.retain(|track| track.kind == lazymkv_core::disc::StreamKind::Audio);
    let last = Sample::of(doc).last();
    assert!(line(&last.blocks[0], "Subtitles").is_none(), "{last:?}");

    let silent = everything(&[(&track(1, "audio 1"), "drop"), (&track(1, "audio 2"), "drop")]);
    assert_eq!(lines(&silent.blocks[0], "Sound"), ["No sound track is kept."]);
    let missing = silent.missing.unwrap();
    assert_eq!(missing.text, "Before that: For video 1, keep at least one sound track with the movie's own sound.");
    assert_eq!(missing.at, at(QuestionId::Sound(key(1))));
}

#[test]
fn no_path_that_is_not_known() {
    let names_no_file = |last: &Last| {
        assert!(!last.blocks.is_empty());
        let shown = texts(last);
        assert!(!shown.iter().any(|text| text.contains("2160p")), "{shown:?}");
        assert!(last.blocks.iter().all(|block| line(block, "File").is_none()), "{last:?}");
    };
    let file = |last: &Last| lines(&last.blocks[0], "File").join(" ");
    let folder = |last: &Last| lines(&last.blocks[0], "Folder").join(" ");

    // The document's own, as it stands.
    let stands = end_of("guessed", &[(IDENTITY_ID, "movie 900001")]);
    assert_eq!((file(&stands).as_str(), folder(&stands)), (FILE, format!("Movies, {FOLDER}")));
    // Another movie.
    let other = end_of("guessed", &[(IDENTITY_ID, "movie 900005")]);
    names_no_file(&other);
    assert_eq!((other.blocks[0].title.as_str(), other.blocks[0].under.as_str()), ("The Kettles", "2003, 2 h 12 min"));
    assert_eq!(folder(&other), "In your folder for movies.");
    names_no_file(&end_of("unknown", &[(IDENTITY_ID, "movie 900001")]));
    // Another folder: its name is known, and no more.
    let moved = end_of("folders", &[(FOLDER_ID, "1")]);
    names_no_file(&moved);
    assert_eq!(folder(&moved), "Seven Quiet Kettles (1995)");
    let new = end_of("folders", &[(FOLDER_ID, "new")]);
    assert_eq!((file(&new).as_str(), folder(&new)), (FILE, format!("Movies, {FOLDER}")));
    // It is looked for again, or not chosen yet.
    let again = end_of("folder-gone", &[(FOLDER_ID, "look_again")]);
    names_no_file(&again);
    assert_eq!(folder(&again), "lazymkv looks for the folder again.");
    let open = end_of("folders", &[]);
    names_no_file(&open);
    assert_eq!(folder(&open), NOT_YET);
    // Another version than the one that stands. The movie itself has its name.
    let (first, second, third) = (row(1), row(2), row(3));
    let answers = [(first.as_str(), "feature"), (second.as_str(), "cut Extended Cut"), (third.as_str(), "not_wanted")];
    let last = end_of("versions", &answers);
    assert_eq!((file(&last).as_str(), line(&last.blocks[1], "File")), (FILE, None));
    // Its videos have no names before they are taken from the copy.
    names_no_file(&end_of("whole-copy", &[(&first, "feature")]));

    // Where the folder can't be shown, lazymkv looks for it again.
    let mut doc = document("nothing-asked");
    let point = json!({"kind": "folder", "reasons": ["folder_found"], "title_key": null, "sentence": "",
        "answerable": false, "items": [], "facts": [{"what": "folders_not_listed"}]});
    doc.points.push(serde_json::from_value(point).unwrap());
    let unlisted = Sample::of(doc).last();
    names_no_file(&unlisted);
    assert_eq!(folder(&unlisted), "In your folder for movies.");
    assert_eq!(unlisted.said[0], "lazymkv looks for the folder in your library again.");
}

#[test]
fn a_replaced_file_is_marked() {
    let (field, id) = (collision(1), QuestionId::Collision(key(1)));
    let file = |answers: &[(&str, &str)]| {
        let last = end_of("file-there", answers);
        line(&last.blocks[0], "File").cloned().unwrap()
    };
    let row = |text: &[&str], replaces| {
        let text = text.iter().map(|line| line.to_string()).collect();
        Row { name: "File", text, change: at(id.clone()), replaces, of: None }
    };
    assert_eq!(file(&[(&field, "replace")]), row(&[FILE, "The file that is there is replaced."], true));
    assert_eq!(file(&[(&field, "keep_both")]), row(&[&format!("Both files are kept: {FILE} 2.")], false));
    assert_eq!(file(&[]), row(&[NOT_YET], false));
    // The engine does not always know the second name.
    let mut doc = document("file-there");
    let item = doc.titles[0].items.iter_mut().find(|item| item.kind == ItemKind::Collision).unwrap();
    item.second_path = None;
    let last = Sample::of(doc).answered(&field, "keep_both").last();
    assert_eq!(lines(&last.blocks[0], "File"), ["Both files are kept."]);
}

/// The video that gives way to the file that is there has no block, and its question can be found from here all the
/// same.
#[test]
fn an_old_file_that_stays_is_told_of() {
    let last = everything(&[(&collision(1), "keep_old")]);
    let [block] = last.blocks.as_slice() else { panic!("{last:?}") };
    assert_eq!(lines(block, "Version"), ["The Extended Cut.", "A video of 2 h 12 min is left out."]);
    let stays = Row {
        name: "File",
        text: vec!["Video 1: The old file stays.".to_string()],
        change: at(QuestionId::Collision(key(1))),
        replaces: false,
        of: Some("video 1".to_string()),
    };
    let files: Vec<&Row> = block.rows.iter().filter(|row| row.name == "File").collect();
    assert_eq!((files.len(), files[0].text.join(" ")), (2, format!("{FILE} Extended Cut")));
    assert_eq!(files[1], &stays);
    assert_eq!(files[1].change_reads(), "Change the file of video 1");
    // With another answer about it nothing says so.
    let both = everything(&[]);
    assert!(!texts(&both).iter().any(|text| text.contains("old file")), "{both:?}");
    // Nobody said yet what the other video is, so there is no block, and it stands above.
    let mut doc = document("everything");
    doc.titles[1].items[0].stands = "episode".to_string();
    let open = Sample::of(doc).answered(&collision(1), "keep_old").last();
    assert_eq!(open.blocks, []);
    assert_eq!(open.said, ["Video 1: The old file stays.", "Nothing is sent before you press the button."]);
}

#[test]
fn tracks_that_were_not_judged_are_not_listed() {
    let shown = |last: &Last, block: usize| {
        let rows = last.blocks[block].rows.iter().filter(|row| ["Sound", "Subtitles", "Left out"].contains(&row.name));
        rows.map(|row| (row.name, row.text.join(" "), row.change.is_some())).collect::<Vec<_>>()
    };
    let by_itself = |name: &'static str, change: bool| (name, BY_ITSELF.to_string(), change);
    let other = end_of("guessed", &[(IDENTITY_ID, "movie 900005")]);
    assert_eq!(shown(&other, 0), [by_itself("Sound", false)]);
    let last = end_of("unjudged", &[(&row(1), "feature"), (&row(2), "cut Extended Cut")]);
    // The whole movie goes in one folder, also a video that has no path of its own yet.
    let folder = format!("Movies, {FOLDER}");
    assert!(last.blocks.iter().all(|block| lines(block, "Folder") == [folder.as_str()]), "{last:?}");
    let judged = [
        ("Sound", "English, for 8 speakers. It plays first.".to_string(), false),
        ("Subtitles", "English, 1,224 lines.".to_string(), false),
    ];
    assert_eq!(shown(&last, 0)[..2], judged);
    assert_eq!(shown(&last, 1), [by_itself("Sound", false)]);
    assert!(!texts(&last).iter().any(|text| text.starts_with('0') || text.contains(" 0 ")), "{last:?}");

    // The user answered about a track, and it can change others: what they said is done all the same.
    let twins = |answers: &[(&str, &str)]| {
        let mut doc = document("tracks");
        let of = lazymkv_core::review_facts::Became::LeftOutSound {
            why: lazymkv_core::tracks::audio::AudioDrop::Duplicate { of: 2 },
            by_rules: true,
        };
        doc.titles[0].tracks.iter_mut().find(|track| track.stream == 3).unwrap().became = of;
        let fields: Vec<(String, &str)> = answers.iter().map(|(kind, word)| (track(1, kind), *word)).collect();
        fields.iter().fold(Sample::of(doc), |page, (field, word)| page.answered(field, word)).last()
    };
    let answered = |name: &'static str| (name, THE_OTHERS.to_string(), true);
    assert_eq!(shown(&twins(&[("audio 2", "drop")]), 0), [answered("Sound"), answered("Subtitles")]);
    assert_eq!(shown(&twins(&[]), 0).len(), 3);
    // Next on a track is no answer about it, and the engine is not told of "Keep it as it is.".
    let mut doc = document("tracks");
    doc.titles[0].tracks[1].became = lazymkv_core::review_facts::Became::Other;
    let mut page = Sample::of(doc);
    page.flow.accept(&track(1, "audio 1")).unwrap();
    let page = page.answered(&track(1, "audio 6"), "as_it_is");
    assert_eq!(shown(&page.clone().last(), 0), [by_itself("Sound", true), by_itself("Subtitles", true)]);
    // It is told of a word that says what stands, which then stays so (RP-E82).
    let page = page.answered(&track(1, "audio 3"), "keep");
    assert_eq!(shown(&page.last(), 0), [answered("Sound"), answered("Subtitles")]);
}

/// The engine asks no more about a copy that the user wants to use, so the page says what they said of it.
#[test]
fn a_damaged_copy_that_is_used_says_so() {
    let copy = |page: &Sample| {
        let blocks = page.last().blocks;
        blocks.iter().map(|block| line(block, "Copy").cloned()).collect::<Vec<Option<Row>>>()
    };
    let used = Row {
        name: "Copy",
        text: vec![DAMAGED.to_string()],
        change: at(QuestionId::Damage),
        replaces: false,
        of: None,
    };
    assert_eq!(copy(&ended("damaged", &[(DAMAGE_ID, "use")])), [Some(used.clone())]);
    // Nothing is said before the user chose it, nor of a copy that is fine.
    assert_eq!(copy(&ended("damaged", &[])), [None]);
    assert_eq!(copy(&ended("kettles", &[])), [None]);
    // An engine that does not say which video it is.
    let mut doc = document("everything");
    doc.points.last_mut().unwrap().title_key = None;
    let page = all_answered().iter().fold(Sample::of(doc), |page, (field, word)| page.answered(field, word));
    assert_eq!(copy(&page), [Some(used), None]);
}

#[test]
fn who_plays_first_is_said_or_left_to_lazymkv() {
    let sound = |name: &str, answers: &[(&str, &str)]| {
        let answers: Vec<(String, &str)> = answers.iter().map(|(kind, word)| (track(1, kind), *word)).collect();
        let answers: Vec<(&str, &str)> = answers.iter().map(|(field, word)| (field.as_str(), *word)).collect();
        let last = end_of(name, &answers);
        lines(&last.blocks[0], "Sound").into_iter().map(str::to_string).collect::<Vec<String>>()
    };
    let stands = [
        "English, for 8 speakers. It plays first.",
        "English, for 2 speakers.",
        "English, for 2 speakers.",
        "English, for 2 speakers. It is kept as a commentary.",
        "English, for 2 speakers. It is kept. It has only the music.",
    ];
    assert_eq!(sound("tracks", &[]), stands);
    let chosen = sound("tracks", &[("audio 1", "keep"), ("audio 2", "default")]);
    let first: Vec<&str> = chosen.iter().map(String::as_str).filter(|line| line.ends_with("It plays first.")).collect();
    assert_eq!((chosen.len(), first), (5, vec!["English, for 2 speakers. It plays first."]));
    let left = sound("tracks", &[("audio 1", "drop")]);
    assert_eq!((left.len(), left.last().map(String::as_str)), (5, Some(WHICH_FIRST)));
    assert!(!left.iter().any(|line| line.ends_with("It plays first.")), "{left:?}");
    // The only one that is left needs no choice.
    assert_eq!(sound("everything", &[("audio 1", "drop")]), ["English, for 2 speakers."]);

    // Subtitles that the player shows by itself.
    let mut doc = document("nothing-asked");
    let track = doc.titles[0].tracks.iter_mut().find(|track| track.stream == 3).unwrap();
    track.first = true;
    let last = Sample::of(doc).last();
    let said = "English, 1,224 lines. The player turns it on by itself.";
    assert_eq!(lines(&last.blocks[0], "Subtitles"), [said]);
}

// ---- What is missing ----

#[test]
fn the_button_waits_for_what_is_missing() {
    let (first, second, third, file) = (row(1), row(2), row(3), collision(1));
    let two_movies = [(first.as_str(), "feature"), (second.as_str(), "feature"), (third.as_str(), "not_wanted")];
    let silent = [(track(1, "audio 1"), "drop"), (track(1, "audio 2"), "drop")];
    let silent: Vec<(&str, &str)> = silent.iter().map(|(field, word)| (field.as_str(), *word)).collect();
    let settled = [(FOLDER_ID, "new"), (first.as_str(), "feature"), (second.as_str(), "cut Extended Cut")];
    let but_the_damage = [&settled[..], &[(file.as_str(), "keep_both")]].concat();
    let silent = [&settled[..], &silent].concat();
    let rows: [(&str, &[(&str, &str)], &str, Option<Step>); 10] = [
        ("unknown", &[], "Pick a movie or show from the list, or search for it.", at(QuestionId::Identity)),
        ("no-name", &[], "Search for the movie or show.", at(QuestionId::Identity)),
        ("folders", &[], "Pick a folder from the list, or make a new one.", at(QuestionId::Folder)),
        ("no-library-folder", &[], "There is no folder for movies yet.", None),
        ("whole-copy", &[], "Choose the video that is the movie.", at(TITLES)),
        (
            "versions",
            &two_movies,
            "Only one video can be the movie. Give each other version its own name.",
            at(TITLES),
        ),
        (
            "file-there",
            &[],
            "There is already a file with this name. Choose which one you want.",
            at(QuestionId::Collision(key(1))),
        ),
        (
            "everything",
            &silent,
            "There is already a file with the name of video 1. Choose which one you want.",
            at(QuestionId::Collision(key(1))),
        ),
        ("everything", &but_the_damage, "Say whether you want to use the copy.", at(QuestionId::Damage)),
        ("too-short", &[], "Say whether this is the whole movie.", at(TITLES)),
    ];
    for (name, answers, sentence, step) in rows {
        let missing = end_of(name, answers).missing.unwrap_or_else(|| panic!("{name}: nothing is missing"));
        assert_eq!(missing.folders, name == "no-library-folder", "{name}");
        // That there is no folder is nothing to do first, so it stands without the words before it.
        let before = if missing.folders { "" } else { "Before that: " };
        assert_eq!((missing.text, missing.at), (format!("{before}{sentence}"), step), "{name}");
    }
    // The rest, which stands behind something else or is a show's.
    let steps = [
        ("everything", Missing::OwnSound(key(2)), at(QuestionId::Sound(key(2)))),
        ("a-show", Missing::Season, at(QuestionId::Episodes)),
        ("a-show", Missing::Episodes(vec![key(1)]), at(QuestionId::Episodes)),
        ("no-library-folder", Missing::NoLibraryFolder(Kind::Movie), None),
        ("kettles", Missing::Identity, None),
    ];
    for (name, missing, step) in steps {
        assert_eq!(step_of(&Sample::opened(name).flow, &missing), step, "{missing:?}");
    }
    // Nothing is said twice, and what nobody chose yet is no fact.
    let nowhere = end_of("no-library-folder", &[]);
    assert_eq!(nowhere.said.len(), 1, "{nowhere:?}");
    assert!(line(&nowhere.blocks[0], "Folder").is_none());
    let unknown = end_of("unknown", &[]);
    assert_eq!(unknown.blocks[0].title, "The disc \"KETTLES\"");
    assert_eq!(unknown.blocks[0].under, "2 h 12 min");
    let movie = line(&unknown.blocks[0], "Movie").unwrap();
    assert_eq!((movie.text.join(" ").as_str(), movie.change.clone()), (NOT_YET, at(QuestionId::Identity)));
    let short = end_of("too-short", &[(WHOLE_ID, "another_movie")]);
    assert_eq!(lines(&short.blocks[0], "Movie"), [NOT_YET]);
    // Nobody can say where a movie goes that nobody knows.
    for last in [&unknown, &short] {
        assert!(line(&last.blocks[0], "Folder").is_none(), "{last:?}");
    }
    // No video is the movie: there is nothing to list, and nothing goes anywhere.
    let none = end_of("whole-copy", &[]);
    assert_eq!((none.blocks.len(), none.said), (0, vec!["Nothing is sent before you press the button.".to_string()]));
}

/// Whatever was answered, something that is missing leads to its question or to the folders, so nobody is stuck here.
#[test]
fn what_is_missing_always_leads_somewhere() {
    let mut seen = 0;
    for (name, _) in FILES {
        // The first, the second or the last answer of everything, as far as it fits.
        for pick in [None, Some(0), Some(1), Some(usize::MAX)] {
            let mut page = ended(name, &[]);
            for field in page.flow.questions().into_iter().flat_map(|question| question.fields) {
                let choice = pick.and_then(|pick: usize| field.choices.get(pick.min(field.choices.len().max(1) - 1)));
                let _ = choice.map(|choice| page.flow.answer(&field.id, &choice.word, By::User));
                let Some(missing) = page.last().missing else { continue };
                assert_ne!(missing.at.is_some(), missing.folders, "{name}: {missing:?}");
                seen += 1;
            }
        }
    }
    assert!(seen > 100, "{seen}");
}

/// The movie stands on its own line where the user can change it.
#[test]
fn the_movie_has_a_line_where_it_was_asked() {
    let movie = |page: &Sample| {
        let last = page.last();
        let row = line(&last.blocks[0], "Movie").cloned();
        row.map(|row| (row.text.join(" "), row.change.is_some()))
    };
    let said = |text: &str| Some((text.to_string(), true));
    assert_eq!(movie(&ended("unknown", &[(IDENTITY_ID, "movie 900001")])), said("Seven Quiet Kettles, 1994"));
    assert_eq!(movie(&ended("unknown", &[(IDENTITY_ID, "movie 900004")])), said("Kettles at Sea"));
    let by_address = ended("unknown", &[(IDENTITY_ID, "movie 900011")]);
    assert_eq!(movie(&by_address), said("The movie that you chose."));
    // Nobody pressed Next on the guess, and it is what the disc is taken for.
    let guessed = ended("guessed", &[]);
    assert_eq!(movie(&guessed), said("Seven Quiet Kettles, 1994"));
    assert_eq!(guessed.last().blocks[0].title, KETTLES);
    assert_eq!(movie(&ended("kettles", &[])), None);
}

#[test]
fn a_disc_without_a_question_opens_here() {
    let page = Sample::opened("nothing-asked");
    assert_eq!(page.at, Step::LookItOver);
    let last = page.last();
    let expected = [
        "lazymkv was not sure enough to do this by itself. Please look it over.",
        "This goes to your library. Nothing is sent before you press the button.",
    ];
    assert_eq!(last.said, expected);
    assert_eq!((last.missing, last.blocks.len()), (None, 1));
    assert!(last.blocks[0].rows.iter().all(|row| row.change.is_none()));
    // Nothing was answered, so nothing is remembered.
    assert_eq!(last.foot, Vec::<String>::new());
}

/// What the engine keeps for the next time is what the disc is, not what became of a file or of a damaged copy.
#[test]
fn only_answers_about_the_disc_are_remembered() {
    let foot = |name: &str, answers: &[(&str, &str)]| end_of(name, answers).foot;
    let remembers = ["lazymkv remembers your answers for this disc."];
    assert_eq!(foot("kettles", &[]), remembers);
    assert_eq!(foot("guessed", &[]), remembers);
    assert_eq!(foot("versions", &[]), remembers);
    let file = collision(1);
    for (name, field, word) in
        [("file-there", file.as_str(), "keep_both"), ("damaged", DAMAGE_ID, "use"), ("one-folder", FOLDER_ID, "1")]
    {
        assert_eq!(foot(name, &[(field, word)]), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn a_whole_copy_goes_on() {
    let sends = |page: &Sample| last::sends(&page.flow);
    let (first, second) = (row(1), row(2));
    let one = ended("whole-copy", &[(&first, "feature")]);
    assert_eq!(sends(&one), "Go on");
    let last = one.last();
    let said = "lazymkv takes this video from the copy now. It may ask about its sound or subtitles after that.";
    assert_eq!(last.foot, [said, "lazymkv remembers your answers for this disc."]);
    assert_eq!(lines(&last.blocks[0], "Version"), ["The movie.", "3 videos are left out."]);
    assert_eq!(lines(&last.blocks[0], "Folder"), ["In your folder for movies."]);
    assert_eq!(lines(&last.blocks[0], "Sound"), [BY_ITSELF]);
    let two = end_of("dvd-copy", &[(&first, "feature"), (&second, "cut Extended Cut")]);
    let said = "lazymkv takes these videos from the copy now. It may ask about their sound or subtitles after that.";
    assert_eq!((two.blocks.len(), two.foot[0].as_str()), (2, said));
    let usual = ended("kettles", &[]);
    assert_eq!(sends(&usual), "Put it in my library");
    assert!(!usual.last().foot.iter().any(|said| said.contains("from the copy")));
}

/// What is said of one of several videos stands at that one, or after its name where it is not kept.
#[test]
fn a_note_stands_at_its_video() {
    let gone = "The file that was in the way is gone.";
    let of = |answers: &[(&str, &str)]| {
        let mut doc = document("versions");
        let point = json!({"kind": "collision", "reasons": ["path_collision"], "title_key": key(2), "sentence": "",
            "answerable": false, "items": [], "facts": [{"what": "nothing_there", "title": key(2)}]});
        doc.points.push(serde_json::from_value(point).unwrap());
        let page = answers.iter().fold(Sample::of(doc), |page, (field, word)| page.answered(field, word));
        page.last()
    };
    let (first, second, third) = (row(1), row(2), row(3));
    let answers = [(first.as_str(), "feature"), (second.as_str(), "cut Extended Cut"), (third.as_str(), "not_wanted")];
    let last = of(&answers);
    assert_eq!(lines(&last.blocks[1], "Version"), ["The Extended Cut.", gone]);
    assert_eq!(last.said.len(), 1);
    let left = of(&[(&first, "feature"), (&second, "not_wanted"), (&third, "not_wanted")]);
    assert_eq!(left.said[0], format!("Video 2: {gone}"));
}

/// What became of the file that was in the way stands at the file, where the page has a line for it.
#[test]
fn a_note_about_the_file_stands_at_the_file() {
    let of = |name: &str| {
        let mut doc = document(name);
        let point = json!({"kind": "collision", "reasons": ["path_collision"], "title_key": key(1), "sentence": "",
            "answerable": false, "items": [], "facts": [{"what": "nothing_there", "title": key(1)}]});
        doc.points.push(serde_json::from_value(point).unwrap());
        Sample::of(doc)
    };
    let again = "The file that was in the way is gone. lazymkv tries again to put the movie there.";
    let gone = "The file that was in the way is gone.";
    let alone = of("nothing-asked").last();
    assert_eq!(lines(&alone.blocks[0], "File"), [FILE, again]);
    assert_eq!(alone.said, ["This goes to your library. Nothing is sent before you press the button."]);
    // One of several videos.
    let answers = [(1, "feature"), (2, "cut Extended Cut"), (3, "not_wanted")];
    let page = answers.iter().fold(of("versions"), |page, (number, word)| page.answered(&row(*number), word));
    let last = page.last();
    assert_eq!(lines(&last.blocks[0], "File"), [FILE, gone]);
    assert_eq!(lines(&last.blocks[0], "Version"), ["The movie.", "A video of 1 h 58 min is left out."]);
    assert!(last.blocks[1].rows.iter().all(|row| !row.text.contains(&gone.to_string())), "{last:?}");
    // For another movie no file is known.
    let other = of("guessed").answered(IDENTITY_ID, "movie 900005").last();
    assert!(line(&other.blocks[0], "File").is_none());
    assert_eq!(other.said[0], gone);
}

/// The answers can come to delete the copy while the page is at its end, by a new document.
#[test]
fn a_copy_that_is_deleted_goes_nowhere() {
    let last = end_of("damaged", &[(DAMAGE_ID, "delete")]);
    assert_eq!(last.said, ["This copy is deleted.", "Nothing is sent before you press the button."]);
    assert_eq!((last.blocks, last.foot, last.missing), (vec![], vec![], None));
    let page = ended("damaged", &[(DAMAGE_ID, "delete")]);
    assert_eq!(last::sends(&page.flow), "Delete this copy");
}

// ---- The second question ----

fn deleting(page: &Sample, found: Value) -> Sure {
    last::before_deleting(&page.view(), Some(&found), NOW)
}

fn size() -> Value {
    json!({"bytes": 61_200_000_000_u64, "files": 4})
}

/// `size` beside `files` that were moved aside, kept until then.
fn aside(files: u64, until: Option<u64>) -> Value {
    let mut found = size();
    found["kept_files"] = json!(files);
    found["kept_bytes"] = json!(7);
    until.into_iter().for_each(|until| found["aside_until_unix"] = json!(until));
    found
}

const FREES: &str = "This frees 61 GB.";
const COSTS: &str = "To have the movie, you need to put the disc in again and copy it once more.";
const COSTS_SHOW: &str = "To have the episodes, you need to put the disc in again and copy it once more.";
const STAYS: &str = "The movie in your library stays.";

#[test]
fn the_question_before_deleting() {
    let kettles = Sample::opened("kettles");
    let sure = deleting(&kettles, size());
    let expected = Sure {
        question: "Delete the copy of Seven Quiet Kettles?".to_string(),
        said: vec![FREES.to_string(), COSTS.to_string()],
        yes: "Delete",
        no: "Keep it",
        waits: false,
    };
    assert_eq!(sure, expected);
    // The size is on its way, or not known.
    let early = last::before_deleting(&kettles.view(), None, NOW);
    assert_eq!((early.said, early.waits), (vec![COSTS.to_string()], true));
    let silent = json!({"unknown": "the staging share did not answer"});
    for unknown in [silent, json!({"bytes": 0, "files": 0}), json!(null)] {
        let sure = deleting(&kettles, unknown);
        assert_eq!((sure.said, sure.waits), (vec![COSTS.to_string()], false));
    }

    // Files that were moved aside.
    let kept = |files: u64, until: Option<u64>| deleting(&kettles, aside(files, until)).said[2..].to_vec();
    let until = Some(NOW + 30 * DAY);
    let day = review_words::day(NOW + 30 * DAY);
    assert_eq!(kept(0, until), Vec::<String>::new());
    assert_eq!(kept(1, until), [format!("1 older file that lazymkv moved aside stays until {day}.")]);
    assert_eq!(kept(2, until), [format!("2 older files that lazymkv moved aside stay until {day}.")]);
    let tomorrow = review_words::day(NOW + DAY);
    assert_eq!(kept(2, Some(NOW + DAY)), [format!("2 older files that lazymkv moved aside stay until {tomorrow}.")]);
    // They are kept for 0 days, so they go with the copy. The answer can be some moments old.
    for today in [NOW - 60, NOW, NOW + 60] {
        assert_eq!(kept(1, Some(today)), ["1 older file that lazymkv moved aside is deleted too."]);
        assert_eq!(kept(2, Some(today)), ["2 older files that lazymkv moved aside are deleted too."]);
    }
    // An engine that names no day.
    assert_eq!(kept(1, None), ["1 older file that lazymkv moved aside stays for now."]);
    assert_eq!(kept(2, None), ["2 older files that lazymkv moved aside stay for now."]);
}

#[test]
fn deleting_says_what_stays_in_the_library() {
    let outcome = |page: &Sample| deleting(page, size()).said[1..].to_vec();
    // The file that is there is the movie's.
    let old_one = Sample::opened("file-there").answered(&collision(1), "keep_old");
    assert!(old_one.flow.deletes());
    assert_eq!(outcome(&old_one), [STAYS]);
    assert_eq!(outcome(&Sample::opened("file-there")), [STAYS]);
    // It is so too where the engine could not read the file.
    let mut doc = document("file-there");
    doc.titles[0].items.iter_mut().for_each(|item| item.file = None);
    assert_eq!(outcome(&Sample::of(doc)), [STAYS]);
    // Another copy of the disc went to the library.
    let kettles = Sample::opened("kettles");
    let filed = |page: &Sample, show: bool| {
        let disc = PressedDisc { in_library: true, show, ..page.disc.clone() };
        Sample { disc, ..page.clone() }
    };
    assert_eq!(outcome(&filed(&kettles, false)), [STAYS]);
    // One of two videos is there, and the other one is not.
    let rest = "To have what is not there yet, you need to put the disc in again and copy it once more.";
    let two = Sample::opened("everything").answered(DAMAGE_ID, "delete");
    assert_eq!(outcome(&two), [STAYS, rest]);
    assert_eq!(outcome(&two.clone().answered(&row(2), "not_wanted")), [STAYS]);
    assert_eq!(outcome(&filed(&two, false)), [STAYS]);
    // The movie is there, and extras would go to the library beside it.
    let mut doc = document("file-there");
    doc.extras = serde_json::from_value(json!([{"key": key(20), "scan_title": 20}])).unwrap();
    let extra = Sample::of(doc);
    assert_eq!(outcome(&extra), [STAYS, rest]);
    assert_eq!(outcome(&filed(&extra, false)), [STAYS]);
    // It is another movie, so the one in the library is not this one.
    let guessed = filed(&Sample::opened("guessed"), false);
    assert_eq!(outcome(&guessed.clone().answered(IDENTITY_ID, "movie 900001")), [STAYS]);
    assert_eq!(outcome(&guessed.answered(IDENTITY_ID, "movie 900005")), [COSTS]);
    // A show.
    let show = Sample::opened("a-show");
    assert_eq!(outcome(&show), [COSTS_SHOW]);
    assert_eq!(outcome(&filed(&show, true)), ["The episodes in your library stay."]);
}

/// The file in the way lies where lazymkv's guess would go, and says nothing of the disc before that is confirmed.
#[test]
fn a_file_in_the_way_counts_once_the_movie_is_known() {
    let there = document("file-there");
    let mut doc = document("guessed");
    let file = there.titles[0].items.iter().find(|item| item.kind == ItemKind::Collision).unwrap();
    doc.titles[0].items.push(file.clone());
    doc.points.extend(there.points.into_iter().filter(|point| point.items == [collision(1)]));
    let page = Sample::of(doc);
    let outcome = |page: &Sample| deleting(page, size()).said[1..].to_vec();
    let unknown = "To have it in your library, you need to put the disc in again and copy it once more.";
    assert_eq!(outcome(&page), [unknown]);
    assert_eq!(outcome(&page.clone().answered(IDENTITY_ID, "movie 900001")), [STAYS]);
    assert_eq!(outcome(&page.clone().answered(IDENTITY_ID, "movie 900005")), [COSTS]);
    // Another copy of this disc went to the library, whatever it is.
    let filed = PressedDisc { in_library: true, ..page.disc.clone() };
    assert_eq!(outcome(&Sample { disc: filed, ..page }), [STAYS]);
}

/// Nobody knows whether it is a movie or a show.
#[test]
fn deleting_an_unknown_disc() {
    for (name, question) in [
        ("unknown", "Delete the copy of the disc \"KETTLES\"?"),
        ("no-name", "Delete the copy of the disc in drive E?"),
        ("guessed", "Delete the copy of the disc \"KETTLES\"?"),
    ] {
        let sure = deleting(&Sample::opened(name), size());
        let costs = "To have it in your library, you need to put the disc in again and copy it once more.";
        assert_eq!((sure.question.as_str(), sure.said), (question, vec![FREES.to_string(), costs.to_string()]));
    }
    // Once it was picked.
    let page = Sample::opened("unknown").answered(IDENTITY_ID, "tv 900003");
    assert_eq!(deleting(&page, size()).said, [FREES, COSTS_SHOW]);
}

#[test]
fn deleting_remembers_what_the_disc_is() {
    let page = Sample::opened("copied-as-a-show");
    let of = |page: Sample| {
        let sure = deleting(&page.answered(COPIED_ID, "delete_and_remember"), size());
        (sure.question, sure.said[1..].to_vec())
    };
    // The job's own was the show.
    let movie = of(page.clone().answered(IDENTITY_ID, "movie 900001"));
    let remembers = "lazymkv remembers that this disc is the movie Seven Quiet Kettles.";
    let expected = [COSTS.to_string(), remembers.to_string()];
    assert_eq!(movie, ("Delete the copy of Seven Quiet Kettles?".to_string(), expected.to_vec()));
    // One that only a search found.
    let lighthouse = candidate(TmdbKind::Movie, 900_010, "Paper Lighthouse", Some(2001));
    let picked = Sample { picked: Some(lighthouse), ..page.clone() }.answered(IDENTITY_ID, "movie 900010");
    let (question, said) = of(picked);
    assert_eq!(question, "Delete the copy of Paper Lighthouse?");
    assert_eq!(said[1], "lazymkv remembers that this disc is the movie Paper Lighthouse.");
    // One that was named by its address has no name here.
    let (_, said) = of(page.answered(IDENTITY_ID, "movie 900011"));
    assert_eq!(said, [COSTS, "lazymkv remembers which movie this disc is."]);
}

#[test]
fn the_question_before_replacing() {
    let page = Sample::opened("file-there").answered(&collision(1), "replace");
    let replacing = |page: &Sample| {
        let page = page.clone().at(&QuestionId::Collision(key(1)));
        last::before_replacing(&page.view(), &page.question().fields[0])
    };
    let day = review_words::day(document("file-there").aside_until_unix.unwrap());
    let expected = Sure {
        question: "Replace the file that is there?".to_string(),
        said: vec![format!("The old file is moved aside and kept until {day}, then deleted.")],
        yes: "Replace it",
        no: "Go back",
        waits: false,
    };
    assert_eq!(day, "4 February");
    assert_eq!(replacing(&page), expected);
    // Replaced files are kept for 0 days.
    let mut doc = document("file-there");
    doc.aside_until_unix = None;
    let page = Sample::of(doc).answered(&collision(1), "replace");
    assert_eq!(replacing(&page).said, ["The old file is moved aside and deleted soon after."]);

    // The disc has files in the way for two videos, so the question says which one it is about.
    let mut doc = document("everything");
    let mut second = doc.titles[0].items.iter().find(|item| item.kind == ItemKind::Collision).unwrap().clone();
    (second.id, second.path) = (collision(2), doc.titles[1].final_path.clone());
    let mut point = doc.points.iter().find(|point| point.items == [collision(1)]).unwrap().clone();
    (point.title_key, point.items) = (Some(key(2)), vec![collision(2)]);
    doc.titles[1].items.push(second);
    doc.points.push(point);
    let page = Sample::of(doc).answered(FOLDER_ID, "new").at(&QuestionId::Collision(key(2)));
    let sure = last::before_replacing(&page.view(), &page.question().fields[0]);
    assert_eq!(sure.said[0], format!("The file is \"{FILE} Extended Cut\"."));
    assert_eq!(sure.said[1], expected.said[0]);
}
