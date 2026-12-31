//! Tests of the words: that none is missing, that none names the inside of the program, and that the page the owner
//! read is what the code says.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::page::{self, movie, picked, point, show, sound, video as title, MOVIE};
use super::samples::{self, sample, samples};
use super::*;
use crate::disc::StreamKind;
use crate::keep::{asked_about, passes, FileTracks, Key, Pass, TitleFacts};
use crate::lang::{language_name, wanted_languages};
use crate::lookup::Kind;
use crate::menu::AudioRole;
use crate::refusal::RefusalCode;
use crate::record::JobRecord;
use crate::remembered::{overrides_from_value, AudioOverride, AudioTrackOverride, Overrides, Stays};
use crate::review::ReviewReason;
use crate::review_doc::tests::{self as real, choices};
use crate::review_doc::{stands_as, FileThere, HeldAs, ItemKind, FOLDER_ID, IDENTITY_ID};
use crate::review_facts::{Became, DocTrack, Fact};
use crate::review_flow::{By, Does, Field, Missing, COPIED_ID, DAMAGE_ID};
use crate::tracks::audio::{AudioDrop, AudioFacts};
use crate::tracks::subtitle::SubtitleDrop;
use crate::tracks::{Counts, SoundKind, SubtitleRole};

/// What a sentence must not have: a title's key, a word that only the program uses, or a sign that nobody types.
fn inside_word(text: &str) -> Option<String> {
    // "Subtitle tracks" is no title.
    let lower = text.to_lowercase().replace("subtitle", "sub");
    let has_a_key = lower.as_bytes().windows(4).any(|four| {
        four[0] == b't' && four[1].is_ascii_digit() && four[2].is_ascii_digit() && four[3] == b'-'
    });
    let words = ["stream", "lazymkvctl", "--", "title t", "film", "\\", "  "];
    let found = words.iter().find(|word| lower.contains(*word)).map(|word| word.to_string());
    found.or_else(|| has_a_key.then(|| "a title's key".to_string()))
}

fn assert_plain(text: &str, whose: &str) {
    assert!(!text.trim().is_empty(), "{whose} has no words");
    assert_eq!(inside_word(text), None, "{whose}: {text}");
    assert!(!text.contains(['\u{2013}', '\u{2014}']), "{whose} has a dash: {text}");
    assert_eq!(text, text.trim(), "{whose}");
}

/// A whole sentence, unlike a head.
fn assert_sentence(text: &str, whose: &str) {
    assert_plain(text, whose);
    assert!(text.ends_with(['.', '?']), "{whose} does not end: {text}");
    let begins = text.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit()) || text.starts_with("lazymkv");
    assert!(begins, "{whose} begins small: {text}");
}

/// Both kinds of sheet, with `facts` on their only point.
fn both_with(facts: &serde_json::Value) -> [ReviewDoc; 2] {
    let titles = |kind: &str| json!([title(1, 6360, kind, json!([]))]);
    let points = json!([point("titles", None, &[], facts.clone())]);
    [page::read(movie(points.clone(), titles("feature"))), page::read(show(points, titles("episode")))]
}

/// What a sheet says at its first question, or on the last page when it has none.
fn said_at(doc: ReviewDoc) -> Vec<Said> {
    let flow = Flow::new(doc);
    match flow.questions().first() {
        Some(question) => says(&flow, question),
        None => notes(&flow),
    }
}

/// The same without the videos.
fn said_on(doc: ReviewDoc) -> Vec<String> {
    texts(said_at(doc))
}

fn texts(said: Vec<Said>) -> Vec<String> {
    said.into_iter().map(|said| said.text).collect()
}

/// A sentence that stands at the video `number`, or under the sign.
fn at(text: &str, number: Option<u32>) -> Said {
    Said { text: text.to_string(), title: number.map(page::key) }
}

/// The same as one text.
fn text_on(doc: ReviewDoc) -> String {
    said_on(doc).join(" ")
}

// ---- That there are words for everything ----

#[test]
fn every_reason_answer_problem_and_refusal_has_a_sentence() {
    for reason in ReviewReason::ALL {
        for about in [None, Some(page::key(1))] {
            let fact = Fact::Reason { reason, title: about };
            for doc in both_with(&json!([fact])) {
                let said = said_on(doc);
                assert!(!said.is_empty(), "{reason:?} is not said");
                said.iter().for_each(|said| assert_sentence(said, reason.as_str()));
            }
        }
    }
    for code in RefusalCode::ALL {
        for doc in both_with(&json!([])) {
            let said = refusal(&doc, *code, None).unwrap_or_else(|| panic!("{code:?} is not said"));
            match code {
                // The design's own words for a wait, with no full stop (part 7).
                RefusalCode::Busy => assert_eq!(said, "One moment"),
                _ => assert_sentence(&said, &format!("{code:?}")),
            }
        }
    }
    let [doc, _] = both_with(&json!([]));
    assert_eq!(refusal(&doc, RefusalCode::Other, None), None, "the engine's own text is shown");
    for (doc, place, _) in page::places() {
        let said = refusal(&doc, RefusalCode::NeedsAnAnswer, Some(&place)).unwrap();
        assert_sentence(&said, &place);
    }
    for cause in page::causes() {
        assert_sentence(&not_changeable(&cause), &format!("{cause:?}"));
    }
    for became in page::every_became() {
        let track_of = DocTrack { became: became.clone(), ..page::a_track() };
        assert_sentence(&track(&track_of).became, &format!("{became:?}"));
    }
    for lacks in page::every_missing() {
        for doc in both_with(&json!([])) {
            assert_sentence(&missing(&Flow::new(doc), &lacks), &format!("{lacks:?}"));
        }
    }
}

/// Over all sheets that the tests of the flow make with the engine's own rules: whatever is asked of a user has words.
#[test]
fn the_engine_s_own_sheets_are_put_into_plain_words() {
    for (name, doc) in crate::review_flow::tests::documents() {
        let flow = Flow::new(doc);
        for question in flow.questions() {
            assert_plain(&asks(&flow, &question), name);
            says(&flow, &question).iter().for_each(|said| assert_sentence(&said.text, name));
            for field in &question.fields {
                for each in &field.choices {
                    let said = choice(&flow, field, each);
                    assert_plain(&said.head, name);
                    said.more.iter().for_each(|more| assert_sentence(more, name));
                }
            }
        }
        notes(&flow).iter().for_each(|said| assert_sentence(&said.text, name));
        flow.missing().iter().for_each(|lacks| assert_sentence(&missing(&flow, lacks), name));
        for track_of in flow.doc().titles.iter().flat_map(|title| &title.tracks) {
            let said = track(track_of);
            assert_plain(&said.name, name);
            assert_sentence(&said.became, name);
        }
    }
}

/// The sheets that the flow's tests make with the engine's own rules, and those of the page.
fn every_sheet() -> Vec<(String, Flow)> {
    let made = crate::review_flow::tests::documents();
    let made = made.into_iter().map(|(name, doc)| (name.to_string(), Flow::new(doc)));
    made.chain(page::made().flows).collect()
}

/// A person reads the questions one after the other. The same sentence can stand at two videos, each for its own, and
/// at each question about tracks or a file, which is about one. A question that is not open need not be read, but where
/// none is open they are all alike.
#[test]
fn no_sheet_says_a_sentence_twice_and_no_open_question_is_silent() {
    for (name, flow) in every_sheet() {
        let (mut before, mut asked): (Vec<Said>, Vec<Said>) = (Vec::new(), Vec::new());
        let none_is_open = !flow.questions().iter().any(|question| question.open);
        for question in flow.questions() {
            let said = says(&flow, &question);
            for (place, each) in said.iter().enumerate() {
                assert!(!said[..place].contains(each), "{name}, {:?}: {said:?}", question.id);
            }
            let is_about_the_videos = matches!(question.id, QuestionId::Episodes | QuestionId::Titles);
            // The sign says what a question about a file is asked for. One about tracks can be there without a reason.
            let is_said_by_the_sign = matches!(question.id, QuestionId::Collision(_));
            let has_words = is_about_the_videos || (!question.facts.is_empty() && !is_said_by_the_sign);
            if question.open && has_words {
                assert!(!said.is_empty(), "{name}: nothing is said at {:?} of {:?}", question.id, question.facts);
            }
            let is_of_its_video =
                matches!(question.id, QuestionId::Sound(_) | QuestionId::Subtitles(_) | QuestionId::Collision(_));
            if !is_of_its_video {
                let again = said.iter().find(|each| before.contains(each));
                assert_eq!(again, None, "{name}, {:?}", question.id);
            }
            before.extend(said.iter().filter(|_| question.open || none_is_open).cloned());
            asked.extend(said.into_iter().filter(|_| question.open));
        }
        let last = notes(&flow);
        // Where none is open the last page comes first.
        assert_eq!(last.iter().find(|each| asked.contains(each)), None, "{name}, the last page");
    }
}

// ---- Where a sentence stands ----

/// What says "this video" stands at that one, and never under the sign.
#[test]
fn this_video_is_never_said_without_its_video() {
    for (name, flow) in every_sheet() {
        let said = flow.questions().iter().flat_map(|question| says(&flow, question)).collect::<Vec<Said>>();
        for each in said.into_iter().chain(notes(&flow)) {
            let is_there = |key: &String| flow.doc().titles.iter().any(|title| &title.key == key);
            assert!(each.title.as_ref().is_none_or(is_there), "{name}: {each:?}");
            let says_this = each.text.to_lowercase().contains("this video");
            assert!(!says_this || each.title.is_some(), "{name}: {each:?}");
        }
    }
}

/// Each of two videos has the sentences of its own facts, also where both are the same words.
#[test]
fn a_sentence_about_one_video_stands_at_that_video() {
    let off = |number: u32, seconds: u32| {
        let held = json!({"season": 1, "episodes": [number], "seconds": seconds, "listed_min": 47});
        json!({"what": "length_off", "title": page::key(number), "held": held})
    };
    let first = at("This video runs 12 min. Episode 1 should run 47 min.", Some(1));
    let second = at("This video runs 15 min. Episode 2 should run 47 min.", Some(2));
    let sheet = page::three_episodes(json!(["episode_length_off", off(1, 720), off(2, 900)]));
    assert_eq!(said_at(sheet), [first, second]);
    let unlisted = |number: u32| {
        let held = json!({"season": 7, "episodes": [number], "listed": null});
        json!({"what": "unlisted", "title": page::key(number), "held": held})
    };
    let none = "TMDb has no season 7 of this show.";
    let sheet = page::three_episodes(json!(["episode_unlisted", unlisted(1), unlisted(2)]));
    assert_eq!(said_at(sheet), [at(none, Some(1)), at(none, Some(2))]);
    // What is said of all of them stands under the sign, and so does what the disc list is.
    let held = json!({"season": 1, "episodes": [2], "name": "Steam", "fitting": [3]});
    let named = json!({"what": "misnumbered", "title": page::key(2), "held": held});
    let calls = at("The disc list calls this episode 2, but its name, \"Steam\", belongs to episode 3.", Some(2));
    let list = at("The disc list is thediscdb.com, a public list of what is on each disc.", None);
    let unsure = at("lazymkv is not sure which episodes these videos are.", None);
    assert_eq!(said_at(page::three_episodes(json!(["tv_unmapped", named]))), [unsure, calls, list]);
}

/// The only video of a disc is still the one that is meant. Its tracks are what their own question is about.
#[test]
fn a_disc_with_one_video_has_its_sentences_at_that_one() {
    let mut one = page::three_episodes(json!(["tv_unmapped"]));
    one.titles.truncate(1);
    one.points[0].items.truncate(1);
    assert_eq!(said_at(one), [at("lazymkv is not sure which episode this video is.", Some(1))]);
    let unread = "lazymkv is not sure which sound track is the movie's own.";
    assert_eq!(said_at(page::two_sounds(json!(["audio_reference_unclear"]))), [at(unread, None)]);
}

/// Several episodes with the same tracks have one set of answers, and a fact of the first one is said of all.
#[test]
fn what_is_said_of_a_group_stands_under_the_sign() {
    let said = said_at(page::a_group());
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said.iter().all(|each| each.title.is_none()), "{said:?}");
}

/// A damaged copy is one question about all of its videos. The errors of a whole copy are of no single one.
#[test]
fn a_damaged_copy_names_its_videos() {
    let titles = || json!([title(1, 6360, "feature", json!([])), title(2, 6900, "feature", json!([]))]);
    let points = json!([
        point("rip", Some(1), &[], json!(["copy_hash_errors", "read_errors"])),
        point("rip", Some(2), &[], json!(["copy_hash_errors", "read_errors"])),
    ]);
    let said = said_at(page::read(movie(points, titles())));
    let whole = "Parts of the copy are not right, so some picture or sound may be damaged.";
    let read = |number: u32| at(&format!("The drive could not read parts of video {number}."), Some(number));
    assert_eq!(said, [at(whole, None), read(1), read(2)]);
    let one = page::read(movie(
        json!([point("rip", Some(1), &[], json!(["verify_failed"]))]),
        json!([title(1, 6360, "feature", json!([]))]),
    ));
    let failed = "The copy of this video failed its check twice, so it may not be complete.";
    assert_eq!(said_at(one), [at(failed, Some(1))]);
}

/// `text` without what is a disc's own: its numbers, lengths, days and names. "The show" counts as "the movie", since
/// the page says that the one stands where the other does.
fn shape(text: &str) -> String {
    let mut shape = String::new();
    let mut is_name = false;
    for each in text.split("in its name: ").next().unwrap_or_default().chars() {
        match each {
            '"' => {
                is_name = !is_name;
                shape.push('"');
            }
            _ if is_name => {}
            digit if digit.is_ascii_digit() => {
                if !shape.ends_with('#') {
                    shape.push('#');
                }
            }
            other => shape.push(other),
        }
    }
    let alike = [
        ("# h # min", "# min"), ("less than # min", "# min"), ("# h", "# min"), ("the show", "the movie"),
        ("# to #", "#"), ("#, #", "#"), ("# and #", "#"),
    ];
    for (one, other) in alike {
        while shape.contains(one) {
            shape = shape.replace(one, other);
        }
    }
    shape
}

/// The sentences of `text`, each without what is a disc's own.
fn shapes(text: &str) -> Vec<String> {
    shape(text).split_inclusive(". ").map(|each| each.trim_end().to_string()).collect()
}

/// The owner approves the words by reading the page (RF-R19), so it has every sentence that can be said. The lists of
/// `page` have every value of each kind, and the engine's own sheets show what is made of them.
#[test]
fn every_sentence_is_on_the_page() {
    let shown = page::made();
    let mut lacking: Vec<String> = Vec::new();
    // A value of a fact counts as shown where a sheet of the page has one like it and says something of it.
    let is_said = |fact: &Fact| {
        shown.flows.iter().any(|(_, flow)| {
            let mut questions = flow.questions().into_iter().map(|question| (says(flow, &question), question.facts));
            let of_a_question = questions.any(|(said, facts)| {
                !said.is_empty() && facts.iter().any(|other| page::is_like(fact, other))
            });
            let of_a_point = || {
                let points = flow.doc().points.iter().filter(|point| !point.answerable);
                points.flat_map(|point| &point.facts).any(|other| page::is_like(fact, other))
            };
            of_a_question || (of_a_point() && !notes(flow).is_empty())
        })
    };
    lacking.extend(page::every_fact().iter().filter(|fact| !is_said(fact)).map(|fact| format!("{fact:?}")));
    let all: Vec<String> = shown.said.iter().flat_map(|(said, _)| shapes(said)).collect();
    let mut look_for = |whose: String, said: &str| {
        if !shapes(said).iter().all(|each| all.contains(each)) {
            lacking.push(format!("{said} ({whose})"));
        }
    };
    // Alone, on a sheet of each kind, a fact says its own words.
    for fact in page::every_fact() {
        both_with(&json!([fact])).into_iter().for_each(|doc| look_for(format!("{fact:?}"), &text_on(doc)));
    }
    for became in page::every_became() {
        let track_of = DocTrack { became: became.clone(), ..page::a_track() };
        look_for(format!("{became:?}"), &track(&track_of).became);
    }
    for lacks in page::every_missing() {
        for doc in both_with(&json!([])).into_iter().chain([page::three_episodes(json!([]))]) {
            look_for(format!("{lacks:?}"), &missing(&Flow::new(doc), &lacks));
        }
    }
    for code in RefusalCode::ALL {
        let of = |doc: &ReviewDoc| refusal(doc, *code, None).unwrap();
        both_with(&json!([])).iter().for_each(|doc| look_for(format!("{code:?}"), &of(doc)));
    }
    for (doc, place, _) in page::places() {
        look_for(place.clone(), &refusal(&doc, RefusalCode::NeedsAnAnswer, Some(&place)).unwrap());
    }
    page::causes().iter().for_each(|cause| look_for(format!("{cause:?}"), &not_changeable(cause)));
    for (name, doc) in crate::review_flow::tests::documents() {
        let flow = Flow::new(doc);
        for question in flow.questions() {
            look_for(name.to_string(), &asks(&flow, &question));
            says(&flow, &question).iter().for_each(|said| look_for(name.to_string(), &said.text));
            for field in &question.fields {
                // A movie or show of the list has its own name.
                for each in field.choices.iter().filter(|each| each.does != Does::ThisOne) {
                    let said = choice(&flow, field, each);
                    look_for(name.to_string(), &said.head);
                    said.more.iter().for_each(|more| look_for(name.to_string(), more));
                }
            }
        }
        notes(&flow).iter().for_each(|said| look_for(name.to_string(), &said.text));
        flow.missing().iter().for_each(|lacks| look_for(name.to_string(), &missing(&flow, lacks)));
    }
    let undone = page::every_does().into_iter().filter(|does| !shown.does.contains(does));
    lacking.extend(undone.map(|does| format!("{does:?}")));
    lacking.sort();
    lacking.dedup();
    assert!(lacking.is_empty(), "the page of words lacks:\n{}", lacking.join("\n"));
}

/// The forms of a sentence that only one kind of disc brings, so that no list has them.
#[test]
fn the_page_has_the_rare_forms_too() {
    let text = page::made().text.replace('\n', " ");
    let forms = [
        "Which episode is this?",
        "TMDb has no specials of this show.",
        "1 extra goes beside the movie. It needs no answer.",
        "2 more extras go beside the episodes. They need no answer.",
        "1 more extra goes beside the episodes. It needs no answer.",
        "Two videos would have the same file name.",
        "The chosen video runs 1 h 46 min, and the movie runs 2 h 59 min.",
        "Videos 3 and 4 are long enough.",
        "2 videos look like extras. lazymkv would leave them out.",
        "2 videos play several episodes in a row. lazymkv would leave them out.",
        "1 video looks like an extra. lazymkv would leave it out.",
        "1 video plays several episodes in a row. lazymkv would leave it out.",
        "Specials, episode 4",
        "The new one gets an 8 in its name",
        "This one.",
        "Use this folder.",
        "less than 1 min",
        "for 1 speaker",
        "1 line",
        "You keep one kind of subtitles for each language, and this is the other kind.",
    ];
    let lacking: Vec<&&str> = forms.iter().filter(|form| !text.contains(**form)).collect();
    assert!(lacking.is_empty(), "the page of words lacks: {lacking:#?}");
}

/// A row has the sentence that it is about. What else its question says stands in a row of its own.
#[test]
fn a_row_of_the_page_has_its_own_sentence_alone() {
    let text = page::made().text.replace('\n', " ");
    let once = [
        "The disc list is thediscdb.com, a public list of what is on each disc.",
        "Several look alike, or the best match is much longer or shorter than the movie.",
        "lazymkv does not know which episodes these videos are.",
        "The disc has other subtitle tracks like it.",
        "lazymkv can't tell what this subtitle track is for.",
        "lazymkv can't tell what one of these subtitle tracks is for.",
        "lazymkv can't tell what some of these subtitle tracks are for.",
        "lazymkv can't tell what each of these subtitle tracks is for.",
    ];
    for said in once {
        assert_eq!(text.matches(said).count(), 1, "{said}");
    }
    assert!(text.contains("| 1 extra goes beside the movie. It needs no answer. |"));
    assert!(text.contains("| The disc list is thediscdb.com, a public list of what is on each disc. |"));
}

/// While extras are kept, lazymkv keeps a video that looks like one, so it is not among those it would leave out.
#[test]
fn a_disc_that_keeps_extras_leaves_none_out() {
    for (name, flow) in page::made().flows {
        let points = flow.doc().points.iter().flat_map(|point| &point.facts);
        let leaves_extras = |fact: &Fact| matches!(fact, Fact::LeftOut { titles, .. } if !titles.is_empty());
        let offers = flow.questions().into_iter().flat_map(|question| question.fields);
        let offers = offers.flat_map(|field| field.choices).any(|each| each.does == Does::Extra);
        assert!(!(offers && points.into_iter().any(leaves_extras)), "{name}");
    }
}

#[test]
fn no_sentence_names_the_inside() {
    let page = page::made();
    assert_eq!(inside_word(&page.text), None);
    for (said, is_head) in &page.said {
        assert_plain(said, "the page");
        if !is_head {
            assert_sentence(said, "the page");
        }
    }
}

#[test]
fn a_fact_nobody_knows_has_the_general_sentence() {
    let general = "lazymkv was not sure enough to do this by itself. Please look it over.";
    for doc in both_with(&json!([{"what": "a word of a newer engine"}])) {
        assert_eq!(doc.points[0].facts, [Fact::Other]);
        assert_eq!(said_on(doc), [general]);
    }
    // A held job that asks nothing says the same on the last page, and a finished one does not.
    let mut doc = page::read(movie(json!([]), json!([])));
    assert_eq!(notes(&Flow::new(doc.clone())), [at(general, None)]);
    doc.held = HeldAs::Filed;
    assert_eq!(notes(&Flow::new(doc)), []);
    let asked = Flow::new(page::three_episodes(json!(["tv_unmapped"])));
    assert_eq!(notes(&asked), []);
}

#[test]
fn names_from_outside_are_cleaned() {
    // A line break, and a mark that turns the direction of the writing.
    let raw = "Seven Quiet\n \u{202e}Kettles";
    let mut doc = page::read(movie(json!([point("folder", None, &["folder"], json!([]))]), json!([])));
    let candidates = json!([{"kind": "movie", "id": 1, "title": raw, "year": 1994}]);
    doc.identity.candidates = serde_json::from_value(candidates).unwrap();
    let identity = json!([point("identity", None, &["identity"], json!([]))]);
    doc.points.extend(page::read(movie(identity, json!([]))).points);
    doc.folder = serde_json::from_value(json!({"found": [{"name": raw, "used_for": raw}], "new": raw})).unwrap();
    let flow = Flow::new(doc);
    let mut said = Vec::new();
    for question in flow.questions() {
        for field in &question.fields {
            said.extend(field.choices.iter().map(|each| choice(&flow, field, each)));
        }
    }
    let heads: Vec<&str> = said.iter().map(|text| text.head.as_str()).collect();
    assert_eq!(heads, [MOVIE, "Use \"Seven Quiet Kettles\".", "Make a new folder, \"Seven Quiet Kettles\"."]);
    assert_eq!(said[1].more.as_deref(), Some("lazymkv already uses this folder for \"Seven Quiet Kettles\"."));
    let on = |fact: serde_json::Value| text_on(page::three_episodes(json!([fact])));
    let sentence = on(json!({"what": "folder_gone", "name": raw}));
    assert!(sentence.starts_with("The folder \"Seven Quiet Kettles\" is not in your library any more."), "{sentence}");
    // The disc list's name of an episode.
    let held = json!({"season": 1, "episodes": [1], "name": raw, "fitting": [11]});
    let sentence = on(json!({"what": "misnumbered", "title": page::key(1), "held": held}));
    assert!(sentence.contains(" but its name, \"Seven Quiet Kettles\", belongs to episode 11."), "{sentence}");
    // TMDb's.
    let mut doc = page::three_episodes(json!([]));
    doc.show.as_mut().unwrap().listed[0].name = Some(raw.to_string());
    let more = |doc: ReviewDoc, does: Does| {
        let flow = Flow::new(doc);
        let fields: Vec<_> = flow.questions().into_iter().flat_map(|question| question.fields).collect();
        let with = |field: &&crate::review_flow::Field| field.choices.iter().any(|each| each.does == does);
        let field = fields.iter().find(with).unwrap();
        choice(&flow, field, field.choices.iter().find(|each| each.does == does).unwrap()).more.unwrap()
    };
    assert_eq!(more(doc, Does::Episode), "TMDb calls it \"Seven Quiet Kettles\".");
    // The second file's.
    let id = format!("{} collision", page::key(1));
    let mut doc = page::read(movie(
        json!([point("collision", Some(1), &[&id], json!(["path_collision"]))]),
        json!([title(1, 6360, "feature", json!([page::file(1, "2160p", None)]))]),
    ));
    let item = &mut doc.titles[0].items[0];
    (item.path, item.second_path) = (Some(format!("M:/{raw}.mkv")), Some(format!("M:/{raw} 2.mkv")));
    assert_eq!(more(doc, Does::Both), "The new one gets a 2 in its name: Seven Quiet Kettles 2.");
}

// ---- Which sentence is said ----

/// Where the exact fact stands at the same question its reason says nothing more.
#[test]
fn a_reason_is_silent_beside_its_exact_fact() {
    let short = json!({"what": "short_movie", "held": {"seconds": 6360, "runtime_min": 179}});
    let reason = json!({"what": "reason", "reason": "film_too_short"});
    let [doc, _] = both_with(&json!([reason, short]));
    let both = "This disc holds 1 h 46 min of a movie that runs 2 h 59 min. It may be one of two discs.";
    assert_eq!(said_on(doc), [both]);
    // What is said of another video's sound does not count for this one.
    let reason = json!({"what": "reason", "reason": "no_wanted_audio", "title": page::key(1)});
    let of = |title: u32| json!({"what": "no_own_sound", "title": page::key(title), "why": "none_kept"});
    let none_kept = "No sound track in a language you want is kept.";
    let [doc, _] = both_with(&json!([reason, of(1)]));
    assert_eq!(said_on(doc), [none_kept]);
    let [doc, _] = both_with(&json!([reason, of(2)]));
    assert_eq!(said_on(doc), ["The disc has no sound in a language you want.", none_kept]);
    // A file in the way is what the sign says already.
    let titles = || json!([title(1, 6360, "feature", json!([page::file(1, "2160p", None)]))]);
    let id = format!("{} collision", page::key(1));
    let doc = page::read(movie(json!([point("collision", Some(1), &[&id], json!(["path_collision"]))]), titles()));
    assert_eq!(said_on(doc), [""; 0]);
}

/// What the page of the movie or show has said is not said again at the videos, which then say what is left.
#[test]
fn what_an_earlier_question_said_is_not_said_again() {
    let not_copied = |kind: &str| json!({"what": "not_copied", "count": 1, "kind": kind});
    let short = json!({
        "what": "short_movie", "held": {"seconds": 6360, "runtime_min": 179}, "long_enough": ["title07"],
    });
    let both = |facts: serde_json::Value, tv: bool| {
        let id = format!("{} {}", page::key(1), if tv { "episode" } else { "title" });
        let mut doc = if tv { page::three_episodes(facts) } else { page::cards(&[6360], facts) };
        doc.points[0].items = vec![id];
        doc.not_ripped = 1;
        // Nothing stands for the video yet, so the question is open.
        doc.titles[0].items[0].stands = if tv { String::new() } else { "episode".to_string() };
        let flow = Flow::new(doc);
        let questions = flow.questions();
        assert_eq!(questions[0].id, QuestionId::Identity);
        [texts(says(&flow, &questions[0])), texts(says(&flow, &questions[1]))]
    };
    let too_short = "Video 1 runs 1 h 46 min, and the movie runs 2 h 59 min. Another video on this disc is long enough \
                     to be the movie, but lazymkv did not copy it.";
    let [first, second] = both(json!(["film_too_short", short, not_copied("tv")]), false);
    assert_eq!(first, [too_short, "lazymkv took this disc for a show."]);
    assert_eq!(second, ["The video that lazymkv chose is much shorter than the movie."]);
    let [first, second] = both(json!(["tv_unmapped", not_copied("tv")]), false);
    assert_eq!(first, ["lazymkv took this disc for a show and did not copy 1 video that could be the movie."]);
    assert_eq!(second, ["lazymkv took this disc for a show, so it does not know which video is the movie."]);
    let [first, second] = both(json!([not_copied("movie")]), true);
    assert_eq!(first, ["lazymkv took this disc for a movie and did not copy 1 video that could be an episode."]);
    assert_eq!(second, ["lazymkv is not sure which episode this video is."]);
}

/// The disc list is explained where it is named first, by a sentence or by one of the tracks that stand there.
#[test]
fn the_disc_list_is_explained_once() {
    const LIST: &str = "The disc list is thediscdb.com, a public list of what is on each disc.";
    let held = json!({"season": 1, "episodes": [1], "name": "Steam", "fitting": [11]});
    let fact = json!({"what": "misnumbered", "title": page::key(1), "held": held});
    let said = said_on(page::three_episodes(json!([fact])));
    let calls = "The disc list calls this episode 1, but its name, \"Steam\", belongs to episode 11.";
    assert_eq!(said, [calls, LIST]);
    let own = || sound(1, 1, "default", json!({"as": "kept_sound"}));
    let out = page::called_a_commentary();
    let mut doc = page::with_sound(vec![own(), sound(1, 2, "drop", out)], json!(["commentary_detected"]));
    let first = "One sound track sounds like people talking about the movie.";
    assert_eq!(said_on(doc.clone()), [first, LIST]);
    // The second video that names it does not explain it again.
    let mut again = doc.titles[0].clone();
    again.key = page::key(2);
    again.items.iter_mut().for_each(|item| item.id = item.id.replace(&page::key(1), &page::key(2)));
    let mut point = doc.points[0].clone();
    point.title_key = Some(page::key(2));
    point.items = again.items.iter().map(|item| item.id.clone()).collect();
    point.facts = vec![Fact::Reason { reason: ReviewReason::CommentaryDetected, title: Some(page::key(2)) }];
    doc.titles.push(again);
    doc.points.push(point);
    let flow = Flow::new(doc);
    let said: Vec<Vec<String>> = flow.questions().iter().map(|question| texts(says(&flow, question))).collect();
    assert_eq!(said, [vec![first.to_string(), LIST.to_string()], vec![first.to_string()]]);
    assert_eq!(said_on(page::with_sound(vec![own()], json!(["commentary_detected"]))), [first]);
}

/// A question that is not open need not be read, so what it says does not count as said beside one that is.
#[test]
fn only_an_open_question_counts_as_read() {
    const LIST: &str = "The disc list is thediscdb.com, a public list of what is on each disc.";
    let two = |number: u32| {
        let kept = sound(number, 1, "default", json!({"as": "kept_sound"}));
        let (items, tracks): (Vec<_>, Vec<_>) = [kept, sound(number, 2, "drop", page::called_a_commentary())]
            .into_iter()
            .unzip();
        let mut made = title(number, 6360, "feature", json!(items));
        made["tracks"] = json!(tracks);
        made
    };
    let ask = |number: u32, facts: serde_json::Value| {
        let ids = [1, 2].map(|place| format!("{} audio {place}", page::key(number)));
        point("audio", Some(number), &[&ids[0], &ids[1]], facts)
    };
    let sheet = |facts: [serde_json::Value; 2]| {
        let [first, second] = facts;
        page::read(movie(json!([ask(1, first), ask(2, second)]), json!([two(1), two(2)])))
    };
    let said = |doc: ReviewDoc| {
        let flow = Flow::new(doc);
        let questions = flow.questions();
        assert_eq!(questions.len(), 2);
        [0, 1].map(|at| texts(says(&flow, &questions[at])))
    };
    let detected = || json!(["commentary_detected"]);
    let sounds = "One sound track sounds like people talking about the movie.";
    assert_eq!(said(sheet([detected(), detected()])), [vec![sounds, LIST], vec![sounds]]);
    assert_eq!(said(sheet([json!([]), detected()])), [vec![LIST], vec![sounds, LIST]]);
    // None is open on the sheet of a finished job. Whoever changes something there reads them all alike.
    let mut filed = sheet([json!([]), json!([])]);
    filed.held = HeldAs::Filed;
    assert_eq!(said(filed), [vec![LIST], vec![]]);
}

// ---- Sentences that were not true ----

/// A movie that is picked for a disc planned as a show has no episodes.
#[test]
fn a_movie_s_sheet_does_not_speak_of_episodes() {
    let doc = crate::review_tv::tests::a_movie_picked_for_a_show(false);
    let flow = Flow::new(doc);
    let questions = flow.questions();
    let titles = questions.iter().find(|question| question.id == QuestionId::Titles).unwrap();
    let said = texts(says(&flow, titles));
    assert_eq!(said, ["lazymkv took this disc for a show, so it does not know which video is the movie."]);
}

/// Numbers that are proposed are not unknown, only not sure.
#[test]
fn proposed_numbers_are_not_sure() {
    let on = |mut doc: ReviewDoc, numbered: usize| {
        for title in doc.titles.iter_mut().skip(numbered) {
            title.episode.as_mut().unwrap().episodes.clear();
        }
        said_on(doc)
    };
    let sheet = || page::three_episodes(json!(["tv_unmapped"]));
    assert_eq!(on(sheet(), 3), ["lazymkv is not sure which episodes these videos are."]);
    assert_eq!(on(sheet(), 1), ["lazymkv is not sure which episodes these videos are."]);
    assert_eq!(on(sheet(), 0), ["lazymkv does not know which episodes these videos are."]);
}

/// A video that only repeats another one is lost when it is left open.
#[test]
fn a_video_left_open_is_an_extra_unless_it_repeats_another() {
    let said = said_on(page::cards(&[7140, 7200], json!([{"what": "left_open_is_extra"}])));
    assert_eq!(said, ["A video without an answer is kept as an extra, unless it only repeats another video."]);
}

/// Each reason of a track that is left out holds whatever the answers made of the other tracks.
#[test]
fn a_track_that_is_left_out_has_a_true_reason() {
    let out = |why: SubtitleDrop, role: Option<SubtitleRole>| {
        let became = Became::LeftOutSubtitles { why, by_rules: false, role };
        track(&DocTrack { became, ..page::a_track() }).became
    };
    let left_out = |why: &str| format!("It is left out. {why}");
    let said = [
        // The disc list calls some of these a commentary, and nobody compared their lines.
        (SubtitleDrop::OutsideDialogueGroup, "It seems to be a commentary, not what the people in the video say."),
        // The other track can be left out as well.
        (SubtitleDrop::ClosedCaptionsUnused, "The disc has another track for the deaf and hard of hearing."),
        (SubtitleDrop::ExtraForced, "The disc has another track for the parts where people speak another language."),
        // Without a look at their timing nobody compared them.
        (SubtitleDrop::ExtraDialogueTrack, "The disc has other subtitle tracks like it."),
        // Also an English track, when no subtitles are wanted.
        (SubtitleDrop::OtherLanguage, "You do not keep subtitles in this language."),
        (SubtitleDrop::Partial, "It has far fewer lines than another track."),
        (
            SubtitleDrop::DerivedForcedOnlyUnused,
            "It has only the lines for the parts where people speak another language, taken from another track.",
        ),
    ];
    for (why, sentence) in said {
        assert_eq!(out(why, None), left_out(sentence));
    }
    let kind = |role: SubtitleRole| out(SubtitleDrop::NotThatKind, Some(role));
    let deaf = "It is for the deaf and hard of hearing, and you keep the usual subtitles.";
    assert_eq!(kind(SubtitleRole::Sdh), left_out(deaf));
    let usual = "It has the usual subtitles, and you keep the ones for the deaf and hard of hearing.";
    assert_eq!(kind(SubtitleRole::Regular), left_out(usual));
}

/// That two tracks differ is said only where the lines were compared.
#[test]
fn subtitles_differ_only_where_they_were_compared() {
    let differ = "Two subtitle tracks do not say the same. lazymkv can't tell which one goes with the movie.";
    let unclear = "lazymkv can't tell what each of these subtitle tracks is for.";
    let on = |how: &[&str]| {
        let of = |(place, how): (u32, &&str)| page::subtitles(1, place, "regular", 1224, how);
        said_on(page::with_tracks("subtitles", (9..).zip(how).map(of).collect(), json!(["subtitle_ambiguous"])))
    };
    assert_eq!(on(&["alignment", "alignment"]), [differ]);
    assert_eq!(on(&["count", "count"]), [unclear]);
    assert_eq!(on(&["alignment", "count"]), [unclear]);
    let one = "lazymkv can't tell what this subtitle track is for.";
    assert_eq!([on(&["alignment"]), on(&["count"])], [[one], [one]]);
}

/// The question shows every track, and a doubt is often about one of them.
#[test]
fn a_doubt_about_subtitles_says_how_many_it_is_about() {
    let on = |count: u32, doubted: u32| text_on(page::subtitles_in_doubt(count, doubted));
    let only = "lazymkv can't tell what this subtitle track is for.";
    let one = "lazymkv can't tell what one of these subtitle tracks is for.";
    let some = "lazymkv can't tell what some of these subtitle tracks are for.";
    let all = "lazymkv can't tell what each of these subtitle tracks is for.";
    assert_eq!(on(1, 1), only);
    assert_eq!([on(2, 1), on(5, 1)], [one, one]);
    assert_eq!([on(3, 2), on(5, 4)], [some, some]);
    assert_eq!([on(2, 2), on(5, 5)], [all, all]);
    // A sheet that marks none is about all of them.
    assert_eq!([on(1, 0), on(3, 0)], [only, all]);
}

/// That the subtitles were not read is the reason why lazymkv can't tell what they are for, so it is said alone.
#[test]
fn subtitles_that_were_not_read_are_said_once() {
    let unread = |streams: &[u32]| {
        json!({"what": "not_measured", "title": page::key(1), "pass": {"pass": "subtitles", "streams": streams}})
    };
    let on = |how: &str, streams: &[u32]| {
        let two = [9, 10].map(|place| page::subtitles(1, place, "regular", 1224, how));
        said_on(page::with_tracks("subtitles", two.to_vec(), json!(["subtitle_ambiguous", unread(streams)])))
    };
    let counted = "lazymkv did not read these subtitles, so it only knows how many lines they have.";
    let nothing = "lazymkv did not read these subtitles, so it can't tell what they are for.";
    assert_eq!(on("count", &[9, 10]), [counted]);
    assert_eq!(on("count", &[40]), [nothing]);
    // That two do not match was found, so it is not the same thing.
    let differ = "Two subtitle tracks do not say the same. lazymkv can't tell which one goes with the movie.";
    assert_eq!(on("alignment", &[40]), [differ, nothing]);
}

/// The menu names no main track. It names others as something else.
#[test]
fn the_menu_is_said_to_say_only_what_it_says() {
    let on = |role: serde_json::Value| {
        text_on(page::two_sounds(json!([{"what": "menu_on_main", "title": page::key(1), "role": role}])))
    };
    let others = "The disc's menu calls some sound tracks a commentary or a track for blind viewers. So lazymkv is not \
                  sure which one is the movie's own.";
    assert_eq!([on(json!(null)), on(json!("programme"))], [others, others]);
    assert_eq!(on(json!("commentary")), "The disc's menu calls the main sound track a commentary.");
}

/// A track in the original language can be there and be a commentary, or have no language given.
#[test]
fn the_sound_that_is_missing_is_named_exactly() {
    let said = said_on(page::two_sounds(json!(["original_language_missing"])));
    assert_eq!(said, ["lazymkv found no sound in the movie's original language that is the movie's own."]);
    let on = |why: &str| {
        text_on(page::two_sounds(json!([{"what": "no_own_sound", "title": page::key(1), "why": why}])))
    };
    let one = "No sound track is marked with a language you want. One does not say its language. It is kept, since it \
               may be the right one.";
    assert_eq!(on("one_without_language"), one);
    let some = "No sound track is marked with a language you want. Some do not say their language. They are kept, \
                since one of them may be the right one.";
    assert_eq!(on("some_without_language"), some);
}

/// Who has said which video is the movie is asked about the others.
#[test]
fn what_is_missing_after_the_movie_is_chosen() {
    let mut flow = Flow::new(crate::review_tv::tests::a_movie_picked_for_a_show(false));
    let said = |flow: &Flow| -> Vec<String> { flow.missing().iter().map(|lacks| missing(flow, lacks)).collect() };
    assert_eq!(said(&flow), ["Choose the video that is the movie."]);
    let row = flow.questions().into_iter().flat_map(|question| question.fields);
    let row = row.map(|field| field.id).find(|id| id.ends_with(" title")).unwrap();
    flow.answer(&row, "feature", By::User).unwrap();
    assert_eq!(said(&flow), ["Say what each video is, or leave it out."]);
}

/// Nobody typed a name where two videos are the movie.
#[test]
fn two_movies_are_not_two_versions_with_one_name() {
    let said = |words: [&str; 2]| {
        let mut flow = Flow::new(page::cards(&[7140, 7200], json!(["title_ambiguous"])));
        for (number, word) in (1..).zip(words) {
            flow.answer(&format!("{} title", page::key(number)), word, By::User).unwrap();
        }
        flow.missing().iter().map(|lacks| missing(&flow, lacks)).collect::<Vec<String>>()
    };
    let one_movie = "Only one video can be the movie. Give each other version its own name.";
    assert_eq!(said(["feature", "feature"]), [one_movie]);
    let one_name = "Two videos have the same name. Give each version its own.";
    assert_eq!(said(["cut Extended Cut", "cut Extended Cut"]), [one_name]);
    assert_eq!(said(["feature", "cut Extended Cut"]), [""; 0]);
    // The name was typed, and it counts as the movie itself.
    let called = |name: &str| {
        format!("A version called \"{name}\" gets the same file name as the movie. Give it another name.")
    };
    assert_eq!(said(["feature", "cut Theatrical Cut"]), [called("Theatrical Cut")]);
    assert_eq!(said(["cut The  theatrical\u{202e} one", "feature"]), [called("The theatrical one")]);
    assert_eq!(said(["cut Theatrical Cut", "cut Theatrical Cut"]), [one_name]);
}

/// A point about the file that was in the way of the video 1.
fn a_file_that_is_gone() -> serde_json::Value {
    let gone = json!(["path_collision", {"what": "nothing_there", "title": page::key(1)}]);
    let mut collision = point("collision", Some(1), &[], gone);
    collision["answerable"] = json!(false);
    collision
}

const GONE: &str = "The file that was in the way is gone.";
const AGAIN: &str = "The file that was in the way is gone. lazymkv tries again to put the movie there.";

/// lazymkv puts nothing there while it does not know the folder.
#[test]
fn a_file_that_is_gone_is_tried_again_once_the_folder_is_known() {
    let sheet = |points: serde_json::Value| {
        page::read(movie(points, json!([title(1, 6360, "feature", json!([]))])))
    };
    let known = Flow::new(sheet(json!([a_file_that_is_gone()])));
    assert_eq!(notes(&known), [at(AGAIN, None)]);
    let folder = point("folder", None, &["folder"], json!(["folder_found", {"what": "folders_found", "count": 1}]));
    let mut asked = sheet(json!([folder, a_file_that_is_gone()]));
    asked.folder = serde_json::from_value(json!({"found": [{"name": MOVIE}], "new": "Kettles"})).unwrap();
    assert_eq!(notes(&Flow::new(asked)), [at(GONE, None)]);
}

/// Whoever shows the file of a video finds the note about it, with the same words as among the others.
#[test]
fn the_note_about_a_file_is_found_by_its_video() {
    let of = |flow: &Flow, number: u32| note_of_a_file(flow, &page::key(number));
    let alone = page::read(movie(json!([a_file_that_is_gone()]), json!([title(1, 6360, "feature", json!([]))])));
    let alone = Flow::new(alone);
    assert_eq!((of(&alone, 1).as_deref(), of(&alone, 2)), (Some(AGAIN), None));
    let mut two = a_movie_whose_way_is_free();
    assert_eq!((of(&two, 1).as_deref(), of(&two, 2)), (Some(AGAIN), None));
    two.answer(FOLDER_ID, "new", By::User).unwrap();
    assert_eq!(notes(&two), [at(&of(&two, 1).unwrap(), Some(1))]);
    // While the file is there it is a question, and other notes are not about a file.
    assert_eq!(of(&Flow::new(sample("file-there")), 1), None);
    let not_listed = page::unasked("folder", json!(["folder_found", {"what": "folders_not_listed"}]));
    let other = Flow::new(page::read(movie(json!([not_listed]), json!([]))));
    assert_eq!((notes(&other).len(), of(&other, 1)), (1, None));
}

/// The movie on a disc with two videos, whose folder can be changed; the file in its way is gone.
fn a_movie_whose_way_is_free() -> Flow {
    let mut doc = page::cards(&[7140, 7200], json!([]));
    let folder = point("folder", None, &["folder"], json!([]));
    doc.points.extend(page::read(movie(json!([folder, a_file_that_is_gone()]), json!([]))).points);
    let named = json!({"found": [{"name": MOVIE}, {"name": "Kettles"}], "using": MOVIE, "new": "Seven Kettles"});
    doc.folder = serde_json::from_value(named).unwrap();
    doc.identity.candidates =
        serde_json::from_value(json!([{"kind": "movie", "id": 7, "title": "Kettles at Sea", "year": 1999}])).unwrap();
    Flow::new(doc)
}

/// What the user answers can send the video to another place, and then it is not put there.
#[test]
fn a_file_that_is_gone_is_not_tried_again_after_an_answer() {
    let after = |field: &str, word: &str| {
        let mut flow = a_movie_whose_way_is_free();
        flow.answer(field, word, By::User).unwrap();
        notes(&flow)
    };
    assert_eq!(notes(&a_movie_whose_way_is_free()), [at(AGAIN, Some(1))]);
    let row = |number: u32| format!("{} title", page::key(number));
    for (field, word) in [
        (row(1), "not_wanted"),
        (row(1), "cut Extended Cut"),
        (row(1), "feature"),
        ("folder".to_string(), "2"),
        ("folder".to_string(), "new"),
        ("identity".to_string(), "movie 7"),
    ] {
        assert_eq!(after(&field, word), [at(GONE, Some(1))], "{field}: {word}");
    }
    // What is said of another video changes nothing, and Next on what stands is no answer of the user's.
    assert_eq!(after(&row(2), "cut Extended Cut"), [at(AGAIN, Some(1))]);
    let mut passed = a_movie_whose_way_is_free();
    passed.accept(&row(1)).unwrap();
    passed.accept("folder").unwrap();
    assert_eq!(notes(&passed), [at(AGAIN, Some(1))]);
}

/// The same of an episode, whose place comes from its number and its season.
#[test]
fn an_episode_s_file_that_is_gone_is_tried_again() {
    let mut show = page::three_episodes(json!([]));
    show.points.push(page::read(movie(json!([a_file_that_is_gone()]), json!([]))).points.remove(0));
    // A number that stands, as one has that was on its way to a file.
    show.titles.iter_mut().filter_map(|title| title.episode.as_mut()).for_each(|line| line.suggested = false);
    let again = "The file that was in the way is gone. lazymkv tries again to put the video there.";
    assert_eq!(notes(&Flow::new(show.clone())), [at(again, Some(1))]);
    for (field, word) in [(format!("{} episode", page::key(1)), "3"), ("season".to_string(), "2")] {
        let mut flow = Flow::new(show.clone());
        flow.answer(&field, word, By::User).unwrap();
        assert_eq!(notes(&flow), [at(GONE, Some(1))], "{field}: {word}");
    }
}

/// With no day the old file is not kept for one.
#[test]
fn the_old_file_is_kept_until_a_day_or_not_at_all() {
    let said = |until: Option<u64>| {
        let flow = Flow::new(page::file_there(0, None, until));
        let field = flow.questions().remove(0).fields.remove(0);
        choice(&flow, &field, field.choices.iter().find(|each| each.does == Does::TheNewOne).unwrap()).more.unwrap()
    };
    let until = "The old file is moved aside and kept until 5 January, then deleted.";
    assert_eq!(said(Some(page::DAY)), until);
    assert_eq!(said(None), "The old file is moved aside and deleted soon after.");
    let kept = not_changeable(&crate::review_facts::NotChangeable::Kept { until_unix: page::DAY });
    assert!(kept.starts_with("The copy of this disc was kept until 5 January, so"), "{kept}");
}

/// Two numbers are both named, and more are a run.
#[test]
fn episodes_are_counted_as_people_say_it() {
    let said: Vec<String> = [&[4][..], &[1, 2], &[1, 2, 3], &[1, 2, 3, 5], &[3, 1, 5, 6]].map(episodes).to_vec();
    let expected =
        ["episode 4", "episodes 1 and 2", "episodes 1 to 3", "episodes 1 to 3 and 5", "episodes 1, 3, 5 and 6"];
    assert_eq!(said, expected);
}

#[test]
fn a_video_has_its_number_on_the_sheet() {
    let titles = json!([title(1, 6360, "feature", json!([])), title(4, 60, "not_wanted", json!([]))]);
    let doc = page::read(movie(json!([]), titles));
    assert_eq!(video(&doc, &page::key(1)), "Video 1");
    assert_eq!(video(&doc, &page::key(4)), "Video 2");
    assert_eq!(video(&doc, "title07"), "Another video");
}

/// The number that the second file gets is read out of its name, wherever it stands there.
#[test]
fn both_files_says_the_number_in_the_name() {
    let said = |name: &str, second: Option<&str>| {
        let id = format!("{} collision", page::key(1));
        let points = json!([point("collision", Some(1), &[&id], json!(["path_collision"]))]);
        let titles = json!([title(1, 6360, "feature", json!([page::file(1, name, second)]))]);
        let flow = Flow::new(page::read(movie(points, titles)));
        let question = flow.questions().remove(0);
        choice(&flow, &question.fields[0], &question.fields[0].choices[0]).more.unwrap()
    };
    let gets = |what: &str| format!("The new one gets {what} in its name: Seven Quiet Kettles (1994)");
    assert_eq!(said("2160p", Some("2160p 2")), format!("{} - 2160p 2.", gets("a 2")));
    assert_eq!(said("2160p", Some("2160p 8")), format!("{} - 2160p 8.", gets("an 8")));
    assert_eq!(said("2160p 20 Years", Some("2160p 2 20 Years")), format!("{} - 2160p 2 20 Years.", gets("a 2")));
    assert_eq!(said("2160p", None), "The new one gets a number in its name.");
}

/// "The old one" deletes the copy only where nothing else of the disc is kept.
#[test]
fn the_old_one_says_what_becomes_of_the_copy() {
    let said = |titles: u32| {
        let id = format!("{} collision", page::key(1));
        let points = json!([point("collision", Some(1), &[&id], json!(["path_collision"]))]);
        let rows = (1..=titles).map(|number| {
            let file = page::file(number, "2160p", None);
            let items = match number {
                1 => json!([page::row(1, "feature"), file]),
                _ => json!([page::row(number, "cut Made Up")]),
            };
            title(number, 6360, "feature", items)
        });
        let flow = Flow::new(page::read(movie(points, json!(rows.collect::<Vec<_>>()))));
        let question = flow.questions().remove(0);
        let old = question.fields[0].choices.last().unwrap();
        assert_eq!(old.does, Does::TheOldOne);
        choice(&flow, &question.fields[0], old).more.unwrap()
    };
    assert_eq!(said(1), "It stays, and the copy of this disc is deleted.");
    assert_eq!(said(2), "It stays, and only this video is left out. The other videos you keep go to your library.");
}

/// A typed number shows TMDb's name for it, or that there is none.
#[test]
fn an_episode_is_named_as_tmdb_has_it() {
    let sheet = || page::three_episodes(json!(["tv_unmapped"]));
    let said = |word: Option<&str>| {
        let mut flow = Flow::new(sheet());
        let row = format!("{} episode", page::key(1));
        word.into_iter().for_each(|word| flow.answer(&row, word, By::User).unwrap());
        let fields: Vec<_> = flow.questions().into_iter().flat_map(|question| question.fields).collect();
        let field = fields.iter().find(|field| field.id == row).unwrap();
        let episode = field.choices.iter().find(|each| each.does == Does::Episode).unwrap();
        choice(&flow, field, episode)
    };
    let text = |head: &str, more: Option<&str>| ChoiceText { head: head.to_string(), more: more.map(str::to_string) };
    assert_eq!(said(None), text("Episode 1", Some("TMDb calls it \"The Copper Lid\".")));
    assert_eq!(said(Some("2")), text("Episode 2", Some("TMDb calls it \"The Long Way Home\".")));
    let none = "TMDb has no episode 14 in this season, so the file gets no episode name.";
    assert_eq!(said(Some("14")), text("Episode 14", Some(none)));
    assert_eq!(said(Some("2-3")), text("Episodes 2 and 3", None));
    assert_eq!(said(Some("s2e14")), text("Season 2, episode 14", None));
    assert_eq!(said(Some("s0e4")), text("Specials, episode 4", None));
    assert_eq!(said(Some("not_wanted")), text("An episode", Some("Type its number.")));
}

/// Two answers can leave a track out, and the second says when it is meant. One alone needs no reason.
#[test]
fn two_ways_to_leave_a_track_out_are_told_apart() {
    let (mut two, mut one) = (0, 0);
    for (when, flow) in every_sheet() {
        for field in flow.questions().iter().flat_map(|question| &question.fields) {
            let of = |does: Does| field.choices.iter().find(|each| each.does == does);
            let Some(leave_out) = of(Does::LeaveOut) else { continue };
            let said = choice(&flow, field, leave_out).more;
            if of(Does::LeaveOutAsCommentary).is_some() {
                assert_eq!(said.as_deref(), Some("For any other reason."), "{when}, {}", field.id);
                two += 1;
            } else {
                assert_eq!(said, None, "{when}, {}", field.id);
                one += usize::from(of(Does::KeepAsCommentary).is_some());
            }
        }
    }
    assert!(two > 0 && one > 0, "{two} tracks with both, {one} with one");
}

/// The track is one kind, so its sentence names that one.
#[test]
fn a_special_track_that_stays_is_called_what_it_is() {
    let said = |kind: serde_json::Value| {
        let track = json!({"as": "kept_sound", "kind": kind});
        let own = sound(1, 1, "default", json!({"as": "kept_sound"}));
        let flow = Flow::new(page::with_sound(vec![own, sound(1, 2, "keep", track)], json!([])));
        let field = flow.questions().remove(0).fields.remove(1);
        let stays = field.choices.iter().find(|each| each.does == Does::KeepAsItIs).unwrap();
        choice(&flow, &field, stays).more.unwrap()
    };
    assert_eq!(said(json!("commentary")), "It is a commentary, not the movie's own sound.");
    assert_eq!(said(json!("audio_description")), "It is a track for blind viewers, not the movie's own sound.");
    assert_eq!(said(json!("music_only")), "It has only the music, not the movie's own sound.");
    assert_eq!(said(json!("simpler_copy")), "It is a simpler copy of another sound track.");
    let second = "It belongs to a small second picture that can be shown inside the movie.";
    assert_eq!(said(json!("picture_in_picture")), second);
}

#[test]
fn a_track_has_its_language_and_its_size() {
    let name = |changes: serde_json::Value| track(&page::track_with(changes)).name;
    let sound = |language: serde_json::Value, channels: u32| {
        name(json!({"kind": "audio", "language": language, "channels": channels}))
    };
    assert_eq!(sound(json!("eng"), 8), "English, for 8 speakers");
    assert_eq!(sound(json!("fra"), 1), "French, for 1 speaker");
    assert_eq!(language_name("qqz"), None);
    assert_eq!(sound(json!("qqz"), 2), "A language lazymkv does not know, for 2 speakers");
    assert_eq!(name(json!({"kind": "audio"})), "No language given");
    let subtitles = |lines: serde_json::Value| name(json!({"kind": "subtitles", "language": "eng", "lines": lines}));
    assert_eq!(subtitles(json!(1224)), "English, 1,224 lines");
    assert_eq!(subtitles(json!(1)), "English, 1 line");
    // One that is left out was not counted.
    assert_eq!(subtitles(json!(null)), "English");
}

/// Each kind of number that TMDb lacks, as exactly as the sheet knows it.
#[test]
fn an_unlisted_episode_is_named_exactly() {
    let said = |season: u32, episodes: &[u32], listed: Option<u32>| {
        let held = json!({"season": season, "episodes": episodes, "listed": listed});
        let fact = json!({"what": "unlisted", "title": page::key(1), "held": held});
        text_on(page::three_episodes(json!([fact])))
    };
    assert_eq!(said(1, &[14], Some(3)), "TMDb has no episode 14 in this season.");
    // The sheet has the season's list, so only the one that is not on it is named.
    assert_eq!(said(1, &[3, 4], Some(3)), "TMDb has no episode 4 in this season.");
    assert_eq!(said(2, &[14], Some(3)), "TMDb has no episode 14 in season 2.");
    assert_eq!(said(2, &[13, 14], Some(13)), "TMDb lacks episode 13 or 14 in season 2, or both.");
    assert_eq!(said(2, &[12, 13, 14], Some(13)), "TMDb does not have all of episodes 12 to 14 in season 2.");
    assert_eq!(said(0, &[9], Some(3)), "TMDb has no episode 9 among the specials.");
    assert_eq!(said(2, &[14], None), "TMDb has no season 2 of this show.");
}

/// Missing sentences name a video only where the sheet has several.
#[test]
fn what_is_missing_names_the_video_among_several() {
    let doc = page::three_episodes(json!(["tv_unmapped"]));
    let flow = Flow::new(doc);
    let of = |numbers: &[u32]| Missing::Episodes(numbers.iter().map(|number| page::key(*number)).collect());
    assert_eq!(missing(&flow, &of(&[2])), "Type an episode number for video 2, or leave it out.");
    assert_eq!(missing(&flow, &of(&[1, 3])), "Type an episode number for videos 1 and 3, or leave them out.");
    let sound = missing(&flow, &Missing::OwnSound(page::key(2)));
    assert_eq!(sound, "For video 2, keep at least one sound track with the show's own sound.");
    let one = Flow::new(page::read(show(json!([]), json!([title(1, 1320, "episode", json!([]))]))));
    assert_eq!(missing(&one, &of(&[1])), "Type an episode number, or leave this video out.");
}

/// What may be bad and has no answer: a video is named among several, and the other questions have their answers below.
#[test]
fn what_has_to_be_chosen_is_said_at_its_place() {
    let choice = |field: String| Missing::Choice(field);
    let several = Flow::new(page::three_episodes(json!(["episode_unlisted"])));
    let row = |number: u32, kind: &str| choice(format!("{} {kind}", page::key(number)));
    assert_eq!(missing(&several, &row(2, "episode")), "Say what video 2 is.");
    let one = Flow::new(page::cards(&[7140], json!(["film_too_short"])));
    assert_eq!(missing(&one, &row(1, "title")), "Say what this video is.");
    for (field, expected) in [
        (WHOLE_ID, "Say whether this is the whole movie."),
        (DAMAGE_ID, "Say whether you want to use the copy."),
        // No question like that is on the sheet of this lazymkv.
        ("another", "Choose one of the answers."),
    ] {
        assert_eq!(missing(&several, &choice(field.to_string())), expected);
    }
}

/// An answer that lacks is refused with one code for every question, so the sentence goes by the place.
#[test]
fn an_answer_that_lacks_is_told_by_its_place() {
    let doc = page::cards(&[7140, 7200], json!([]));
    let said = |doc: &ReviewDoc, place: Option<&str>| refusal(doc, RefusalCode::NeedsAnAnswer, place).unwrap();
    let video = "Say what this video is.";
    let any = "Choose one of the answers.";
    let row = format!("{} title", page::key(2));
    for (place, expected) in [
        (Some("identity"), "Pick a movie or show from the list, or search for it."),
        (Some("folder"), "Pick a folder from the list, or make a new one."),
        (Some(row.as_str()), video),
        // The engine names the title itself where nothing says what it is.
        (Some(page::key(2).as_str()), video),
        (Some(DAMAGE_ID), "Say whether you want to use the copy."),
        (Some(WHOLE_ID), "Say whether this is the whole movie."),
        (Some("title 7 sub 3"), any),
        (None, any),
    ] {
        assert_eq!(said(&doc, place), expected, "{place:?}");
    }
    let mut file = doc;
    file.titles[1].items[0].kind = crate::review_doc::ItemKind::Collision;
    assert_eq!(said(&file, Some(&row)), "Choose which one you want.");
    // Any other code says the same at every place.
    assert_eq!(refusal(&file, RefusalCode::Twice, Some(&row)), refusal(&file, RefusalCode::Twice, None));
}

/// The movie or show that is remembered with the deletion is the one that was picked, or the one that is shown as
/// chosen.
#[test]
fn what_is_remembered_is_the_kind_that_was_picked() {
    let heads = |doc: ReviewDoc| {
        let flow = Flow::new(doc);
        let question = flow.questions().remove(0);
        let field = question.fields.iter().find(|field| field.id == COPIED_ID).unwrap().clone();
        field.choices.iter().map(|each| choice(&flow, &field, each).head).collect::<Vec<String>>()
    };
    assert_eq!(heads(picked("tv", 5))[1], "Delete this copy and remember the show.");
    assert_eq!(heads(picked("movie", 1))[1], "Delete this copy and remember the movie.");
    let mut listed = picked("movie", 1);
    let show = json!([{"kind": "tv", "id": 900_003, "title": "Marmalade Station", "year": 2008}]);
    (listed.identity.candidates, listed.identity.default) = (serde_json::from_value(show).unwrap(), Some(0));
    listed.points[0].reasons = vec![ReviewReason::IdentityAmbiguous];
    assert_eq!(heads(listed)[1], "Delete this copy and remember the show.");
}

/// A movie that a search found stands in the list like one that was there before.
#[test]
fn a_found_movie_has_the_same_words_as_one_of_the_list() {
    let mut doc = sample("unknown");
    doc.identity.candidates[2].last_filed = true;
    let flow = Flow::new(doc);
    let field = flow.questions().remove(0).fields.remove(0);
    let listed = &flow.doc().identity.candidates;
    assert_eq!(listed.len(), 4);
    for (candidate, each) in listed.iter().zip(&field.choices) {
        assert_eq!(found(candidate), choice(&flow, &field, each));
    }
    let said: Vec<Option<String>> = listed.iter().map(|each| found(each).more).collect();
    let wanted = [
        "1994, movie.",
        "2011, TV show.",
        "2008, TV show. You added a disc of this show last.",
        "Movie. Found by the disc's label.",
    ];
    assert_eq!(said, wanted.map(|text| Some(text.to_string())));
    assert_eq!(found(&listed[0]).head, MOVIE);
}

// ---- What a video gets ----

/// A flow over the sample `name` with these answers of the user's to tracks of its first video.
fn with_answers(doc: ReviewDoc, answers: &[(&str, &str)]) -> Flow {
    let mut flow = Flow::new(doc);
    for (track, word) in answers {
        let field = format!("{} {track}", page::key(1));
        flow.answer(&field, word, By::User).unwrap_or_else(|refused| panic!("{field}={word}: {refused:?}"));
    }
    flow
}

/// The kept tracks as (speakers or lines, plays first, what it is), after a look at the counts.
fn kept(flow: &Flow, title: &str) -> [Vec<(String, bool, Option<String>)>; 2] {
    let all = &title_of(flow.doc(), title).unwrap().tracks;
    let filed = filed(flow, title).expect("the tracks were judged");
    let count = |kind: StreamKind| all.iter().filter(|track| track.kind == kind).count();
    assert_eq!(filed.sound.len() + filed.left_out_sound, count(StreamKind::Audio));
    assert_eq!(filed.subtitles.len() + filed.left_out_subtitles, count(StreamKind::Subtitles));
    for tracks in [&filed.sound, &filed.subtitles] {
        assert!(tracks.iter().filter(|track| track.plays_first).count() <= 1, "{tracks:?}");
    }
    [filed.sound, filed.subtitles].map(|tracks| {
        let short = |track: FiledTrack| (track.name, track.plays_first, track.what);
        tracks.into_iter().map(short).collect()
    })
}

/// `tracks` with a number of speakers for each sound track that tells which one it is: track 2 has 2, and so on.
fn numbered() -> ReviewDoc {
    let mut doc = sample("tracks");
    let sound = doc.titles[0].tracks.iter_mut().filter(|track| track.kind == StreamKind::Audio);
    sound.for_each(|track| track.channels = Some(track.stream));
    doc
}

/// The sound of `numbered` with these answers: the number of each kept track, in order.
fn sound_with(answers: &[(&str, &str)]) -> Vec<u32> {
    let [sound, _] = kept(&with_answers(numbered(), answers), &page::key(1));
    let number = |name: &str| name.split(' ').filter_map(|word| word.parse().ok()).next().unwrap();
    sound.iter().map(|(name, ..)| number(name)).collect()
}

/// The kept track that plays first, with these answers.
fn first_with(answers: &[(&str, &str)]) -> Option<String> {
    let [sound, _] = kept(&with_answers(numbered(), answers), &page::key(1));
    sound.into_iter().find(|(_, first, _)| *first).map(|(name, ..)| name)
}

const COMMENTARY: &str = "It is kept as a commentary.";
const MUSIC: &str = "It is kept. It has only the music.";
const DEAF: &str = "It is kept as subtitles for the deaf and hard of hearing.";
const PARTS: &str = "It is kept only for the parts where people speak another language.";

#[test]
fn filed_lists_the_tracks_as_a_player_does() {
    let first = page::key(1);
    let flow = Flow::new(sample("tracks"));
    let [sound, subtitles] = kept(&flow, &first);
    let line = |name: &str, first: bool, what: Option<&str>| (name.to_string(), first, what.map(str::to_string));
    let wanted = [
        line("English, for 8 speakers", true, None),
        line("English, for 2 speakers", false, None),
        line("English, for 2 speakers", false, None),
        line("English, for 2 speakers", false, Some(COMMENTARY)),
        line("English, for 2 speakers", false, Some(MUSIC)),
    ];
    assert_eq!(sound, wanted);
    // The two usual ones of a language stand before the one for the deaf, though the disc has it between them.
    let wanted = [
        line("English, 1,207 lines", false, None),
        line("English, 1,209 lines", false, None),
        line("English, 1,208 lines", false, Some(DEAF)),
        line("Arabic, 1,210 lines", false, None),
        line("Japanese, 1,211 lines", false, None),
    ];
    assert_eq!((&subtitles[..5], subtitles.len()), (&wanted[..], 24));

    // The places are the document's.
    let mut turned = numbered();
    let places = [(1, 3), (2, 1), (3, 2)];
    for (stream, order) in places {
        turned.titles[0].tracks.iter_mut().find(|track| track.stream == stream).unwrap().order = Some(order);
    }
    let [sound, _] = kept(&Flow::new(turned), &first);
    let names: Vec<&str> = sound.iter().map(|(name, ..)| name.as_str()).collect();
    assert_eq!(names[..3], ["English, for 2 speakers", "English, for 3 speakers", "English, for 1 speaker"]);

    // The track that is left out has the same number as the commentary. Kept, it is the movie's own sound.
    let order = |stream: u32| numbered().titles[0].tracks[stream as usize - 1].order;
    assert_eq!((order(4), order(5)), (Some(4), Some(4)));
    assert_eq!(sound_with(&[("audio 5", "keep")]), [1, 2, 3, 5, 4, 6]);
    let [sound, _] = kept(&with_answers(numbered(), &[("audio 5", "keep")]), &first);
    assert_eq!(sound[3], line("German, for 5 speakers", false, None));
    assert_eq!(sound[4], line("English, for 4 speakers", false, Some(COMMENTARY)));
}

#[test]
fn filed_follows_the_answers() {
    let first = page::key(1);
    let what = |answers: &[(&str, &str)], at: usize| {
        let [sound, _] = kept(&with_answers(numbered(), answers), &page::key(1));
        sound[at].2.clone()
    };
    assert_eq!(sound_with(&[]), [1, 2, 3, 4, 6]);
    assert_eq!(sound_with(&[("audio 2", "drop")]), [1, 3, 4, 6]);
    assert_eq!(sound_with(&[("audio 2", "drop"), ("audio 5", "keep"), ("audio 6", "drop")]), [1, 3, 5, 4]);
    // A commentary that stays goes to the others of its language, in the disc's order.
    assert_eq!(sound_with(&[("audio 3", "commentary")]), [1, 2, 3, 4, 6]);
    assert_eq!(what(&[("audio 3", "commentary")], 2).as_deref(), Some(COMMENTARY));
    assert_eq!(what(&[], 2), None);
    // One in a language that the user does not keep stays out as a commentary too.
    assert_eq!(sound_with(&[("audio 5", "commentary")]), [1, 2, 3, 4, 6]);
    // A special track that is kept as the movie's own sound, and the one that is only kept as it is.
    assert_eq!(sound_with(&[("audio 6", "keep")]), [1, 2, 3, 6, 4]);
    assert_eq!(what(&[("audio 6", "keep")], 3), None);
    assert_eq!((sound_with(&[("audio 6", "as_it_is")]), what(&[("audio 6", "as_it_is")], 4).as_deref()), {
        (vec![1, 2, 3, 4, 6], Some(MUSIC))
    });
    // Another one plays first. It keeps its place in the list.
    assert_eq!(first_with(&[]).as_deref(), Some("English, for 1 speaker"));
    assert_eq!(first_with(&[("audio 2", "default")]).as_deref(), Some("English, for 2 speakers"));
    assert_eq!(sound_with(&[("audio 2", "default")]), [1, 2, 3, 4, 6]);
    let twice = [("audio 2", "default"), ("audio 5", "default")];
    assert_eq!(first_with(&twice).as_deref(), Some("German, for 5 speakers"));
    // The place that an answer gives is counted among all tracks (`tracks::audio::keep_orders`), so with the first one
    // left out the second one stays second.
    assert_eq!(sound_with(&[("audio 1", "drop"), ("audio 2", "default")]), [3, 2, 4, 6]);

    // What was only passed changes nothing, and an answer that is taken back is gone.
    let mut flow = Flow::new(sample("tracks"));
    let before = filed(&flow, &first);
    let ids: Vec<String> = flow.questions().into_iter().flat_map(|each| each.fields).map(|field| field.id).collect();
    ids.iter().for_each(|id| flow.accept(id).unwrap());
    assert_eq!(filed(&flow, &first), before);
    let mut flow = with_answers(sample("tracks"), &[("audio 2", "drop"), ("sub 7", "sdh")]);
    assert_ne!(filed(&flow, &first), before);
    ["audio 2", "sub 7"].iter().for_each(|track| flow.take_back(&format!("{first} {track}")));
    assert_eq!(filed(&flow, &first), before);

    // The subtitles, where a commentary does not stay.
    let subtitles = |answers: &[(&str, &str)]| {
        let [_, subtitles] = kept(&with_answers(sample("kettles"), answers), &page::key(1));
        subtitles.into_iter().map(|(name, _, what)| (name, what)).collect::<Vec<(String, Option<String>)>>()
    };
    let line = |lines: &str, what: Option<&str>| (format!("English, {lines} lines"), what.map(str::to_string));
    assert_eq!(subtitles(&[]), [line("1,224", None), line("1,410", None)]);
    assert_eq!(subtitles(&[("sub 9", "drop")]), [line("1,410", None)]);
    assert_eq!(subtitles(&[("sub 10", "commentary")]), [line("1,224", None)]);
    assert_eq!(subtitles(&[("sub 9", "sdh")]), [line("1,410", None), line("1,224", Some(DEAF))]);
    assert_eq!(subtitles(&[("sub 10", "forced")]), [line("1,410", Some(PARTS)), line("1,224", None)]);
    let mut stays = sample("kettles");
    stays.titles[0].items.iter_mut().for_each(|item| item.commentary_stays = true);
    let [_, subtitles] = kept(&with_answers(stays, &[("sub 9", "commentary")]), &first);
    let whats: Vec<Option<&str>> = subtitles.iter().map(|(_, _, what)| what.as_deref()).collect();
    assert_eq!(whats, [None, Some(COMMENTARY)]);
}

/// The kept tracks of each kind, sound first, as `kept` has them.
type Lists = [Vec<(String, bool, Option<String>)>; 2];

/// What the user says of one or two tracks: the number of each with the word, the same twice where there is only one.
type Answered = [(u32, String); 2];

/// What `filed` foresees and what the decision makes of it.
struct Compared {
    said: Answered,
    foreseen: Option<Lists>,
    made: Lists,
    /// Whether one of the answers is to the sound track that played first.
    to_the_first: bool,
    /// Whether a track without an answer came or went.
    moves: bool,
}

/// `filed` beside the decision, for a user with today's answers on what to keep but for `changes`, who said `earlier`
/// at the question before: each answer to a track of `film` alone, and each two together. The size of a track ends in
/// its number, so that the words tell which one it is: 8001 speakers has track 1 with 8. Before any answer the marks of
/// `filed` are the decision's.
fn compared(film: &choices::Movie, changes: &[(Key, &str)], earlier: &Overrides) -> Vec<Compared> {
    let keep = choices::group(changes);
    let sheet = |answers: &Overrides| {
        let mut doc = choices::sheet_of(&film.held(&keep, None, answers), &film.disc, Some(&keep));
        for track in &mut doc.titles[0].tracks {
            track.channels = track.channels.map(|count| count * 1000 + track.stream);
            track.lines = Some(track.stream as usize);
        }
        Flow::new(doc)
    };
    let before = sheet(earlier);
    let title = &before.doc().titles[0];
    let first = title.tracks.iter().find(|track| track.kind == StreamKind::Audio && track.first);
    let first = first.map(|track| track.stream);
    let was_kept = kept(&before, &title.key);
    let untouched = filed(&before, &title.key).unwrap();
    let marked = untouched.sound.iter().chain(&untouched.subtitles).filter(|track| track.plays_first);
    let marked: BTreeSet<u32> = marked.map(|track| track.stream).collect();
    let decided = title.tracks.iter().filter(|track| track.first).map(|track| track.stream);
    assert_eq!(marked, decided.collect(), "{:?}", title.tracks);
    let tracks = || title.items.iter().filter(|item| item.stream.is_some());
    let words: Vec<(&Item, &str)> =
        tracks().flat_map(|item| item.answers.iter().map(move |word| (item, word.as_str()))).collect();
    let mut all = Vec::new();
    for (at, one) in words.iter().enumerate() {
        for other in words[at..].iter().filter(|other| other.0.id != one.0.id || *other == one) {
            let mut flow = before.clone();
            [one, other].iter().for_each(|(item, word)| flow.answer(&item.id, word, By::User).unwrap());
            // Next takes the rest as it stands, and that says nothing new.
            let rest = tracks().filter(|item| ![&one.0.id, &other.0.id].contains(&&item.id));
            rest.filter(|_| !changes.is_empty()).for_each(|item| flow.accept(&item.id).unwrap());
            // A movie without sound of its own is refused.
            let Ok(payload) = flow.approval() else { continue };
            let answers = payload.get("overrides").map(|given| overrides_from_value(given).unwrap());
            let decided = sheet(&earlier.merged(&answers.unwrap_or_default()));
            let said = [one, other].map(|(item, word)| (item.stream.unwrap(), word.to_string()));
            let made = kept(&decided, &title.key);
            let is_in = |lists: &Lists, name: &str| lists.iter().flatten().any(|(each, ..)| each == name);
            let open = title.tracks.iter().filter(|each| said.iter().all(|(stream, _)| *stream != each.stream));
            all.push(Compared {
                foreseen: filed(&flow, &title.key).map(|_| kept(&flow, &title.key)),
                to_the_first: said.iter().any(|(stream, _)| Some(*stream) == first),
                moves: open.map(|each| track(each).name).any(|name| is_in(&was_kept, &name) != is_in(&made, &name)),
                said,
                made,
            });
        }
    }
    all
}

/// A disc with its user, for `filed_is_what_the_decision_makes_of_the_answers`.
struct SetUp {
    what: &'static str,
    film: choices::Movie,
    changes: Vec<(Key, &'static str)>,
    earlier: Overrides,
    /// Whether another track, which has no answer, hangs on these by what the sheet shows. There `filed` says nothing.
    hangs: fn(&Answered) -> bool,
}

/// The user's word for the track, "" where they say nothing of it.
fn word_for(said: &Answered, stream: u32) -> &str {
    said.iter().find(|(of, _)| *of == stream).map_or("", |(_, word)| word)
}

const STAYS: &[&str] = &["keep", "default"];
const GOES: &[&str] = &["drop", "commentary"];

fn set_ups() -> Vec<SetUp> {
    let of = |stream, flags| choices::flagged(stream, flags);
    let copy = of(real::ENG_AC3_2CH, choices::SIMPLER_COPY);
    let commentary = of(real::ENG_AC3_2CH, choices::COMMENTARY);
    let for_the_blind = of(real::ENG_AC3_2CH, choices::DESCRIPTION);
    let with_a_copy = of(real::ENG_TRUEHD_ATMOS, choices::COMMENTARY);
    let set_up = |what, film, changes: &[(Key, &'static str)], hangs| {
        let (changes, earlier) = (changes.to_vec(), Overrides::default());
        SetUp { what, film, changes, earlier, hangs }
    };
    let (full, plain) = (real::ENG_TRUEHD_ATMOS, real::ENG_AC3_2CH);

    let of_most_kinds = || {
        let sound = [full, &copy, &commentary, choices::FRA_AC3_6CH, &for_the_blind, plain];
        let subtitles = [real::ENG_PGS, real::FRA_PGS, real::ENG_PGS, real::ENG_PGS, real::FRA_PGS, real::ENG_PGS];
        let mut film = choices::Movie::of("en", &[sound, subtitles].concat());
        let (dialogue, other) = (choices::dialogue, choices::other_lines);
        let lines = [dialogue(), dialogue(), choices::for_the_deaf(), other(), other(), dialogue()];
        film.events = (7..).zip(lines).collect();
        film
    };
    let every_kind = [
        (Key::Commentaries, "keep"), (Key::SoundForBlind, "keep"), (Key::SimplerCopy, "keep"),
        (Key::SpecialSubtitles, "keep"), (Key::SoundLanguages, "every"), (Key::SubtitleLanguages, "every"),
    ];
    // Track 3 has the packets of track 2, which sounds like people talking over the movie.
    let twins = || {
        let mut film = choices::Movie::of("en", &[full, plain, plain, plain]).talks_over(1, 2);
        film.md5 = [(1, "a"), (2, "b"), (3, "b"), (4, "c")].map(|(stream, sum)| (stream, sum.to_string())).into();
        film
    };
    let twin_hangs = |said: &Answered| {
        GOES.contains(&word_for(said, 2)) && ["", "commentary"].contains(&word_for(said, 3))
    };
    let one_for_each = [(Key::SoundTracks, "first"), (Key::SoundLanguages, "eng,fra")];
    let copies = || choices::Movie::of("en", &[full, &copy, &with_a_copy, &copy]);
    let in_two_kinds = || {
        let mut film = choices::Movie::of("en", &[full, real::ENG_PGS, real::ENG_PGS, real::FRA_PGS]);
        film.events = (2..).zip([choices::dialogue(), choices::for_the_deaf(), choices::dialogue()]).collect();
        film
    };
    let named = |stream, role| choices::Movie::of("en", &[full, plain, plain]).calls(stream, role);
    // It counts as English, and none of its lines is one of the dialogue. The player turns track 3 on.
    let with_a_nameless_one = || {
        let nameless: Vec<(u32, &str)> = real::ENG_PGS.iter().filter(|(at, _)| *at != 3).copied().collect();
        let streams = [choices::FRA_AC3_6CH, &nameless, real::ENG_PGS, real::ENG_PGS];
        let mut film = choices::Movie::of("fr", &streams);
        film.events = (2..).zip([choices::other_lines(), choices::dialogue(), choices::for_the_deaf()]).collect();
        film
    };
    let mut corrected = set_up(
        "one track for each language, and an earlier answer left out the first one",
        choices::Movie::of("en", &[full, plain]),
        &one_for_each,
        |said| STAYS.contains(&word_for(said, 1)) && word_for(said, 2).is_empty(),
    );
    let action = AudioOverride::Drop;
    corrected.earlier.audio = vec![AudioTrackOverride { title: real::SCAN_TITLE, stream: 1, action }];
    vec![
        set_up("most kinds of tracks, only the movie's own are kept", of_most_kinds(), &[], |_| false),
        set_up("most kinds of tracks, all are kept", of_most_kinds(), &every_kind, |_| false),
        set_up("the same track twice", twins(), &[], twin_hangs),
        set_up("the same track twice, and commentaries are kept", twins(), &[(Key::Commentaries, "keep")], twin_hangs),
        set_up(
            "one track for each language, and one more in English",
            choices::Movie::of("en", &[full, plain, choices::FRA_AC3_6CH]),
            &one_for_each,
            |said| GOES.contains(&word_for(said, 1)) && word_for(said, 2).is_empty(),
        ),
        set_up(
            "one track for each language, and two more in English",
            choices::Movie::of("en", &[full, plain, plain, choices::FRA_AC3_6CH]),
            &one_for_each,
            |said| GOES.contains(&word_for(said, 1)),
        ),
        corrected,
        set_up(
            "simpler copies are kept, commentaries are not",
            copies(),
            &[(Key::SimplerCopy, "keep")],
            |said| STAYS.contains(&word_for(said, 3)),
        ),
        set_up(
            "simpler copies and commentaries are kept",
            copies(),
            &[(Key::SimplerCopy, "keep"), (Key::Commentaries, "keep")],
            |said| !["", "commentary"].contains(&word_for(said, 3)) && word_for(said, 4).is_empty(),
        ),
        set_up(
            "the menu calls the second track a commentary",
            named(2, AudioRole::Commentary),
            &[],
            |said| GOES.contains(&word_for(said, 1)) && word_for(said, 2).is_empty(),
        ),
        // Which track beside the main one it names is not on the sheet.
        set_up(
            "the menu calls the main track a commentary, and the second one too",
            named(1, AudioRole::Commentary).calls(2, AudioRole::Commentary),
            &[],
            |said| match word_for(said, 1) {
                "" => false,
                // One track plays first, so the same word for another one makes this one a "keep", which is new.
                "default" => said.iter().any(|(stream, word)| *stream != 1 && word == "default"),
                _ => true,
            },
        ),
        set_up(
            "the menu calls all sound in the user's language a commentary",
            choices::Movie::of("fr", &[choices::FRA_AC3_6CH, plain, plain])
                .calls(2, AudioRole::Commentary)
                .calls(3, AudioRole::Commentary),
            &[(Key::SoundLanguages, "eng")],
            // Track 2 stands as "default" and track 3 as "keep", and a track with its own word is held.
            |said| {
                STAYS.contains(&word_for(said, 1))
                    || matches!((word_for(said, 2), word_for(said, 3)), ("keep", "") | ("", "default"))
            },
        ),
        set_up(
            "the menu calls all sound a commentary, and none is kept in the movie's own language",
            choices::Movie::of("fr", &[choices::FRA_AC3_6CH, plain, plain])
                .calls(1, AudioRole::Commentary)
                .calls(2, AudioRole::Commentary)
                .calls(3, AudioRole::Commentary),
            &[(Key::SoundLanguages, "eng")],
            // An answer that moves the first English one counts too, while nobody said anything of the other one.
            |said| {
                STAYS.contains(&word_for(said, 1))
                    || (!["", "default"].contains(&word_for(said, 2)) && word_for(said, 3).is_empty())
            },
        ),
        set_up(
            "a commentary plays first for want of the movie's own sound",
            choices::Movie::of("en", &[&commentary, choices::GER_AC3_2CH, real::ENG_PGS]),
            &[(Key::Commentaries, "keep")],
            |_| false,
        ),
        set_up(
            "only ordinary subtitles are kept",
            in_two_kinds(),
            &[(Key::SubtitlesForDeaf, "ordinary"), (Key::SubtitleLanguages, "every")],
            |said| !["", "regular"].contains(&word_for(said, 2)) && word_for(said, 3).is_empty(),
        ),
        set_up(
            "only subtitles for the deaf are kept",
            in_two_kinds(),
            &[(Key::SubtitlesForDeaf, "for_deaf"), (Key::SubtitleLanguages, "every")],
            |said| !["", "sdh"].contains(&word_for(said, 3)) && word_for(said, 2).is_empty(),
        ),
        set_up(
            "French sound, and one of the subtitle tracks has no language",
            with_a_nameless_one(),
            &[],
            |_| false,
        ),
    ]
}

/// `filed` foresees what the decision makes of the answers, each one alone and each two together, or says nothing: only
/// where a track without an answer hangs on them, and everywhere else there is a list. Which track plays first may stay
/// open for the subtitles, and for sound after an answer about the one that did. For sound it stays open too where a
/// special track had the place and answers put others before it: two that are newly kept as the movie's own, or one
/// that is special as well. No set-up here has that. Nor can one have answers that keep none of the movie's own sound,
/// since those are refused and nothing is decided. `a_special_track_that_plays_first_is_marked` has both.
#[test]
fn filed_is_what_the_decision_makes_of_the_answers() {
    // Subtitles without a language keep the name of their question here. The next sheet calls them English.
    let name = |name: &str| name.replace("No language given", "English");
    let words = |tracks: &[(String, bool, Option<String>)]| -> Vec<(String, Option<String>)> {
        tracks.iter().map(|(each, _, what)| (name(each), what.clone())).collect()
    };
    let first = |tracks: &[(String, bool, Option<String>)]| tracks.iter().position(|track| track.1);
    for SetUp { what, film, changes, earlier, hangs } in set_ups() {
        let all = compared(&film, &changes, &earlier);
        let (without, with): (Vec<&Compared>, Vec<&Compared>) = all.iter().partition(|each| hangs(&each.said));
        assert!(!with.is_empty() && (without.is_empty() || without.iter().any(|each| each.moves)), "{what}");
        for each in without {
            assert_eq!(each.foreseen, None, "{what}: {:?} makes {:?}", each.said, each.made);
        }
        for Compared { said, foreseen, made, to_the_first, .. } in with {
            let foreseen = foreseen.as_ref().unwrap_or_else(|| panic!("{what}: nothing hangs on {said:?}"));
            for (is_sound, (foreseen, made)) in [true, false].into_iter().zip(foreseen.iter().zip(made)) {
                assert_eq!(words(foreseen), words(made), "{what}: {said:?}");
                match first(foreseen) {
                    None if *to_the_first || !is_sound => {}
                    foreseen => assert_eq!(foreseen, first(made), "{what}: {said:?}"),
                }
            }
        }
    }
}

/// "Keep it." holds (RP-E82): a track whose answer says what it stands as is still that, whatever the user answers
/// about another one. All other tracks have such an answer here. Not looked at are the words that say something new
/// where they stand already (`stands_as`).
#[test]
fn a_track_that_the_user_keeps_as_it_stands_stays_so() {
    for SetUp { what, film, changes, earlier, .. } in set_ups() {
        let keep = choices::group(&changes);
        let sheet = |answers: &Overrides| {
            Flow::new(choices::sheet_of(&film.held(&keep, None, answers), &film.disc, Some(&keep)))
        };
        let before = sheet(&earlier);
        let title = &before.doc().titles[0];
        let tracks = || title.items.iter().filter(|item| item.stream.is_some());
        let mut judged = 0;
        for item in tracks() {
            for word in item.answers.iter().filter(|word| !stands_as(item, word)) {
                let mut flow = before.clone();
                let others: Vec<&Item> =
                    tracks().filter(|other| other.id != item.id && stands_as(other, &other.stands)).collect();
                others.iter().for_each(|other| flow.answer(&other.id, &other.stands, By::User).unwrap());
                flow.answer(&item.id, word, By::User).unwrap();
                // A movie without sound of its own is refused.
                let Ok(payload) = flow.approval() else { continue };
                let answers = overrides_from_value(&payload["overrides"]).unwrap();
                let alone = Overrides { stays: Stays::default(), ..answers.clone() };
                let [with, without] = [&answers, &alone].map(|given| film.held(&keep, None, &earlier.merged(given)));
                let after = choices::sheet_of(&with, &film.disc, Some(&keep));
                let is_there = |held: &JobRecord| {
                    let doc = choices::sheet_of(held, &film.disc, Some(&keep));
                    let is_as_before = |other: &&Item| {
                        let mut now = doc.titles[0].items.iter();
                        now.any(|now| now.id == other.id && now.stands == other.stands)
                    };
                    others.iter().all(is_as_before)
                };
                // The words move nothing by themselves.
                if is_there(&without) {
                    assert_eq!(with.titles, without.titles, "{what}: {} {word}", item.id);
                }
                for other in others {
                    let now = after.titles[0].items.iter().find(|each| each.id == other.id);
                    // One track plays first, and that is the one that the user chose for it.
                    let is_second = other.stands == "default" && word == "default";
                    let expected = if is_second { "keep" } else { &other.stands };
                    // Once the first one is something else, another one plays first.
                    let is_next = item.stands == "default" && other.stands == "keep";
                    let as_said = |now: &str| if is_next && now == "default" { "keep" } else { now }.to_string();
                    let now = now.map(|now| (as_said(&now.stands), now.special));
                    let said = format!("{what}: {} {word}, and {} {}", item.id, other.id, other.stands);
                    assert_eq!(now, Some((expected.to_string(), other.special)), "{said}");
                    judged += 1;
                }
            }
        }
        assert!(judged > 0, "{what}");
    }
}

/// A simpler copy of a track goes where that one goes (`tracks::audio::add_special`).
#[test]
fn a_simpler_copy_goes_with_its_track() {
    let copy_of_the_first = || {
        let mut doc = numbered();
        doc.titles[0].tracks[1].became = Became::KeptSound { kind: Some(SoundKind::SimplerCopy) };
        doc
    };
    let with = |answers: &[(&str, &str)]| {
        let [sound, _] = kept(&with_answers(copy_of_the_first(), answers), &page::key(1));
        sound.into_iter().map(|(name, _, what)| (name, what)).collect::<Vec<(String, Option<String>)>>()
    };
    let line = |name: &str, what: Option<&str>| (format!("English, for {name}"), what.map(str::to_string));
    let copy = || line("2 speakers", Some("It is kept. It is a simpler copy of another sound track."));
    assert_eq!(with(&[])[..3], [line("1 speaker", None), copy(), line("3 speakers", None)]);
    assert_eq!(with(&[("audio 1", "drop")])[..2], [line("3 speakers", None), line("4 speakers", Some(COMMENTARY))]);
    let both = [line("1 speaker", Some(COMMENTARY)), line("2 speakers", Some(COMMENTARY))];
    assert_eq!(with(&[("audio 1", "commentary")])[1..3], both);
}

/// A special track plays first where none of the movie's own sound is kept, and only there.
#[test]
fn a_special_track_that_plays_first_is_marked() {
    let alone = || {
        let mut doc = numbered();
        let video = &mut doc.titles[0];
        for stream in [1, 2, 3] {
            let track = video.tracks.iter_mut().find(|track| track.stream == stream).unwrap();
            let why = AudioDrop::UnwantedLanguage;
            (track.became, track.first) = (Became::LeftOutSound { why, by_rules: true }, false);
            let id = format!("{} audio {stream}", video.key);
            video.items.iter_mut().find(|item| item.id == id).unwrap().stands = "drop".to_string();
        }
        video.tracks.iter_mut().find(|track| track.stream == 4).unwrap().first = true;
        doc
    };
    let first = |answers: &[(&str, &str)]| {
        let flow = with_answers(alone(), answers);
        let sound = filed(&flow, &page::key(1)).unwrap().sound;
        sound.into_iter().find(|track| track.plays_first).map(|track| track.stream)
    };
    assert_eq!(first(&[]), Some(4));
    // An answer that says the same again changes nothing.
    assert_eq!(first(&[("audio 4", "commentary"), ("audio 6", "as_it_is")]), Some(4));
    // Nor does one that moves no track: a commentary in German is left out as before.
    assert_eq!(first(&[("audio 5", "commentary")]), Some(4));
    // Another special track goes, and the one that has the place is still the first.
    assert_eq!(first(&[("audio 6", "drop")]), Some(4));
    // A track that is a commentary too now stands before it.
    assert_eq!(first(&[("audio 2", "commentary")]), None);
    // The movie's own sound goes before it. Of two such tracks only lazymkv can tell which one plays first.
    assert_eq!(first(&[("audio 2", "default")]), Some(2));
    assert_eq!(first(&[("audio 2", "keep")]), Some(2));
    assert_eq!(first(&[("audio 4", "keep")]), Some(4));
    assert_eq!(first(&[("audio 2", "keep"), ("audio 3", "keep")]), None);
    // Without an answer that gives the place to another one, one that goes leaves it open.
    assert_eq!(first(&[("audio 4", "drop")]), None);
}

/// Which track takes the first place of one that is left out is decided when the video is made again (RP-R13).
#[test]
fn no_track_is_said_to_play_first_when_nobody_knows() {
    for word in ["drop", "commentary"] {
        assert_eq!(first_with(&[("audio 1", word)]), None, "{word}");
        let other = [("audio 1", word), ("audio 3", "default")];
        assert_eq!(first_with(&other).as_deref(), Some("English, for 3 speakers"), "{word}");
    }
    assert_eq!(first_with(&[("audio 1", "keep")]).as_deref(), Some("English, for 1 speaker"));
    assert_eq!(first_with(&[("audio 2", "drop"), ("audio 5", "keep")]).as_deref(), Some("English, for 1 speaker"));

    // Which subtitles a player turns on by itself depends on the sound that plays first and on the others in their
    // language.
    let on = |answers: &[(&str, &str)]| {
        let mut doc = numbered();
        let tracks = &mut doc.titles[0].tracks;
        tracks.iter_mut().find(|track| track.stream == 7).unwrap().first = true;
        tracks.iter_mut().find(|track| track.stream == 3).unwrap().language = Some("fra".to_string());
        let [_, subtitles] = kept(&with_answers(doc, answers), &page::key(1));
        subtitles.into_iter().find(|(_, first, _)| *first).map(|(name, ..)| name)
    };
    for answers in [&[][..], &[("audio 2", "default")], &[("sub 10", "drop")]] {
        assert_eq!(on(answers).as_deref(), Some("English, 1,207 lines"), "{answers:?}");
    }
    let unknown = [
        ("audio 1", "drop"), ("audio 3", "default"), ("sub 7", "drop"), ("sub 7", "sdh"), ("sub 9", "forced"),
    ];
    for answer in unknown {
        assert_eq!(on(&[answer]), None, "{answer:?}");
    }

    // A track without a language is one of the English ones.
    let mut nameless = numbered();
    let tracks = &mut nameless.titles[0].tracks;
    tracks.iter_mut().find(|track| track.stream == 7).unwrap().first = true;
    tracks.iter_mut().find(|track| track.stream == 9).unwrap().language = None;
    let [_, subtitles] = kept(&with_answers(nameless, &[("sub 9", "drop")]), &page::key(1));
    assert!(subtitles.iter().all(|(_, first, _)| !first), "{subtitles:?}");
}

#[test]
fn filed_says_nothing_where_nothing_was_judged() {
    let (one, two) = (page::key(1), page::key(2));
    let mut flow = Flow::new(sample("unjudged"));
    flow.answer(&format!("{two} title"), "cut Extended Cut", By::User).unwrap();
    assert!(filed(&flow, &one).is_some());
    assert_eq!(filed(&flow, &two), None);
    assert_eq!(filed(&flow, "no such video"), None);
    for name in ["whole-copy", "dvd-copy"] {
        let mut flow = Flow::new(sample(name));
        flow.answer(&format!("{one} title"), "feature", By::User).unwrap();
        assert_eq!(filed(&flow, &one), None, "{name}");
    }
    // The tracks were judged for the job's own movie: its language and its length count.
    let mut flow = Flow::new(sample("guessed"));
    assert!(filed(&flow, &one).is_some());
    flow.answer(IDENTITY_ID, "movie 900001", By::User).unwrap();
    assert!(filed(&flow, &one).is_some(), "the job's own");
    flow.answer(IDENTITY_ID, "movie 900005", By::User).unwrap();
    assert_eq!(filed(&flow, &one), None);
    assert_eq!(filed(&Flow::new(sample("too-long")), &one), None);
    // A track that a newer lazymkv says something of that this one cannot read, until the user says what it is.
    let mut doc = numbered();
    doc.titles[0].tracks[2].became = Became::Other;
    assert_eq!(filed(&Flow::new(doc.clone()), &one), None);
    assert!(filed(&with_answers(doc, &[("audio 3", "drop")]), &one).is_some());
}

// ---- The samples of the desktop app ----

/// After a change of a sheet: write the files again with `write_the_samples`.
#[test]
fn every_sample_has_its_file() {
    let mut names = BTreeSet::new();
    for (name, doc) in samples() {
        let file = samples::file_of(name);
        let read = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{name}.json cannot be read: {error}"));
        let (read, made) = (read.replace("\r\n", "\n"), samples::written(&doc));
        let differs = read.lines().zip(made.lines()).find(|(one, other)| one != other);
        assert!(read == made, "{name}.json is not what the sheet says. First difference: {differs:?}");
        names.insert(file.file_name().unwrap().to_owned());
    }
    // And no file is left of a sample that is gone.
    let folder = samples::file_of("kettles");
    let there = std::fs::read_dir(folder.parent().unwrap()).unwrap().map(|entry| entry.unwrap().file_name());
    assert_eq!(there.collect::<BTreeSet<_>>(), names);
}

/// Writes them. Run it by name: `cargo test -p lazymkv-core review_words::tests::write_the_samples -- --ignored`.
#[test]
#[ignore = "it writes crates/app-model/src/review/samples/"]
fn write_the_samples() {
    std::fs::create_dir_all(samples::file_of("kettles").parent().unwrap()).unwrap();
    for (name, doc) in samples() {
        std::fs::write(samples::file_of(name), samples::written(&doc)).unwrap();
    }
}

/// The place of each key in `value`: "titles[].items[].stands".
fn key_places(value: &Value, at: &str, places: &mut BTreeSet<String>) {
    match value {
        Value::Object(all) => {
            for (key, value) in all {
                let at = format!("{at}.{key}");
                key_places(value, &at, places);
                places.insert(at);
            }
        }
        Value::Array(all) => all.iter().for_each(|value| key_places(value, &format!("{at}[]"), places)),
        _ => {}
    }
}

/// The keys that a document of an engine can have: those of `documents`, with what the engine puts in after them
/// (`review_build`), of two jobs with the answers on what to keep that leave out sound for its kind, and of one whose
/// tracks could not be compared.
fn keys_of_an_engine() -> BTreeSet<String> {
    let commentary = choices::flagged(real::ENG_AC3_2CH, choices::COMMENTARY);
    let sound = [real::ENG_TRUEHD_ATMOS, &commentary, &commentary, choices::FRA_AC3_6CH];
    let mut film = choices::Movie::of("en", &sound);
    film.md5 = [(2, "same".to_string()), (3, "same".to_string())].into();
    let jobs = [vec![], vec![(Key::Commentaries, "keep")]].map(|changes| {
        let keep = choices::group(&changes);
        choices::short_sheet_of(&film.first(&keep), &film.disc, Some(&keep))
    });
    let documents = crate::review_flow::tests::documents().into_iter().map(|(_, doc)| doc);
    let mut places = BTreeSet::new();
    for mut doc in documents.chain(jobs).chain([made_of_thirty_tracks()]) {
        doc.stamp = Some("a stamp".to_string());
        // These discs have no label.
        doc.disc_name = Some("A_DISC".to_string());
        doc.identity.candidates.iter_mut().for_each(|each| each.by_label = !each.last_filed);
        // Nor is a folder of theirs one that another movie has (`FoundFolder.used_for`, from the engine's look).
        let folders = doc.folder.iter_mut().flat_map(|folder| &mut folder.found);
        folders.for_each(|found| found.used_for = Some("Another".to_string()));
        for title in &mut doc.titles {
            title.tracks.iter_mut().for_each(|track| track.place = Some(1));
            for item in title.items.iter_mut().filter(|item| item.kind == ItemKind::Collision) {
                item.file = Some(FileThere { bytes: 1, modified_unix: 1 });
                item.second_path = item.path.clone();
                doc.aside_until_unix = Some(1);
            }
        }
        key_places(&serde_json::to_value(&doc).unwrap(), "", &mut places);
    }
    places
}

/// Answers what is missing, each with one click, until nothing is.
fn click_what_is_missing(name: &str, flow: &mut Flow) {
    for _ in 0..12 {
        let Some(lacks) = flow.missing().into_iter().next() else { return };
        // The first one is the movie, and each other row that nothing stands in needs an answer too.
        let only_the_first = |keys: Vec<&String>| -> Vec<(String, String)> {
            let words = std::iter::once("feature").chain(std::iter::repeat("not_wanted"));
            keys.into_iter().zip(words).map(|(key, word)| (format!("{key} title"), word.to_string())).collect()
        };
        let clicks = match &lacks {
            Missing::Identity => vec![(IDENTITY_ID.to_string(), "movie 900001".to_string())],
            Missing::Folder => vec![(FOLDER_ID.to_string(), "1".to_string())],
            Missing::Video => only_the_first(flow.doc().titles.iter().map(|title| &title.key).collect()),
            Missing::SameName(keys) => only_the_first(keys.iter().collect()),
            Missing::FileInTheWay(key) => vec![(format!("{key} collision"), "keep_both".to_string())],
            Missing::Episodes(keys) => {
                (1..).zip(keys).map(|(number, key)| (format!("{key} episode"), number.to_string())).collect()
            }
            Missing::Choice(id) => {
                let fields = flow.questions().into_iter().flat_map(|question| question.fields);
                let field = fields.into_iter().find(|field| field.id == *id).unwrap();
                vec![(id.clone(), field.proposed.unwrap_or_else(|| field.choices[0].word.clone()))]
            }
            other => panic!("{name}: no click answers {other:?}"),
        };
        for (field, word) in clicks {
            let answered = flow.answer(&field, &word, By::User);
            answered.unwrap_or_else(|refused| panic!("{name}: {field}={word}: {refused:?}"));
        }
    }
    panic!("{name}: there is always something missing: {:?}", flow.missing());
}

#[test]
fn a_sample_is_what_an_engine_could_send() {
    let known = keys_of_an_engine();
    let mut stamps = BTreeSet::new();
    for (name, doc) in samples() {
        let value: Value = serde_json::from_str(&samples::written(&doc)).unwrap();
        let read: ReviewDoc = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&read).unwrap(), value, "{name}");
        assert_eq!(read, doc, "{name}");
        let mut keys = BTreeSet::new();
        key_places(&value, "", &mut keys);
        let unknown: Vec<&String> = keys.difference(&known).collect();
        assert_eq!(unknown, Vec::<&String>::new(), "{name}: no engine writes these");
        assert!(stamps.insert(doc.stamp.clone().expect("a stamp")), "{name} has the stamp of another one");
        let stamp = doc.stamp.as_deref().unwrap();
        assert_eq!(crate::review_stamp::refused(&doc.job, Some(stamp), stamp), None, "{name}");

        // Only a disc that was ripped title by title says where a track is in its file (the engine's `give_places`).
        let paths = doc.titles.iter().filter_map(|title| title.staged_path.as_deref());
        let is_from_a_copy = paths.into_iter().any(|path| path.contains(r"\extract\") || path.contains(r"\backup\"));
        for track in doc.titles.iter().flat_map(|title| &title.tracks) {
            assert_eq!(track.place.is_none(), is_from_a_copy, "{name}: the place of track {}", track.stream);
        }

        let mut flow = Flow::new(doc.clone());
        // The sheet was made for the movie that the user picked, and the answers to a whole copy name it (RF-R16).
        if doc.built_for.as_ref().unwrap().another {
            flow.answer(IDENTITY_ID, "movie 900001", By::User).unwrap();
        }
        if doc.held == HeldAs::AfterCopy {
            flow.accept(IDENTITY_ID).unwrap();
        }
        assert_eq!(flow.wants(), None, "{name}");
        if name == "no-library-folder" {
            // No answer on the page gives this. The approval is not refused for it all the same, since it takes a
            // folder that was set after the sheet was made (the engine's `take_missing_folder`): the app asks
            // `missing` first.
            assert_eq!(flow.missing(), [Missing::NoLibraryFolder(Kind::Movie)]);
        } else {
            click_what_is_missing(name, &mut flow);
        }
        assert!(flow.approval().is_ok(), "{name}: {:?}", flow.approval());
    }
}

/// The sheet that the rules and `review_doc` make of a disc with thirty tracks: six of sound and 24 of subtitles, for a
/// user who keeps commentaries, tracks with only the music, and subtitles in every language. The passes say themselves
/// which tracks nobody could compare.
fn made_of_thirty_tracks() -> ReviewDoc {
    let subtitles = [
        "eng", "eng", "eng", "ara", "jpn", "fra", "deu", "spa", "ita", "por", "nld", "swe", "nor", "dan", "fin", "pol",
        "ces", "hun", "ell", "tur", "kor", "zho", "tha", "heb",
    ];
    let in_language = |code: &'static str| -> Vec<(u32, &'static str)> {
        real::ENG_PGS.iter().map(|(attribute, text)| (*attribute, if *attribute == 3 { code } else { *text })).collect()
    };
    let without_atmos: Vec<(u32, &str)> =
        real::ENG_TRUEHD_ATMOS.iter().map(|(at, text)| (*at, if *at == 7 { "Dolby TrueHD" } else { *text })).collect();
    let commentary = choices::flagged(real::ENG_AC3_2CH, choices::COMMENTARY);
    let for_the_blind = choices::flagged(choices::GER_AC3_2CH, choices::DESCRIPTION);
    let stereo = || real::ENG_AC3_2CH.to_vec();
    let sound = [without_atmos, stereo(), stereo(), commentary, for_the_blind, stereo()];
    let streams: Vec<Vec<(u32, &str)>> = sound.into_iter().chain(subtitles.map(in_language)).collect();
    let mut film = choices::Movie::of("en", &streams.iter().map(Vec::as_slice).collect::<Vec<_>>());

    // TheDiscDB describes the last sound track.
    let title = film.disc.title(real::SCAN_TITLE).unwrap();
    let listed = title.streams.iter().map(|stream| {
        let layout = stream.channels.map(|channels| if channels == 8 { "Surround 7.1" } else { "Stereo" });
        let description = if stream.number == 6 { "Isolated score" } else { "" };
        let kind = match stream.kind {
            StreamKind::Video => "Video",
            StreamKind::Audio => "Audio",
            StreamKind::Subtitles => "Subtitles",
        };
        json!({
            "index": stream.number, "type": kind, "name": stream.codec_long, "audio_type": layout,
            "language_code": stream.language, "description": description,
        })
    });
    let listed: Vec<Value> = listed.collect();
    film.discdb = Some(serde_json::from_value(json!({"index": 0, "tracks": listed})).unwrap());

    // The third subtitle track has half of its lines where the first one has some, so it may be of the same kind.
    let lines = |count: u32, first: f64| (0..count).map(move |line| first + 5.5 * f64::from(line));
    film.events = [
        (7, lines(1207, 10.0).collect()),
        (8, lines(1207, 10.0).chain([7000.0]).collect()),
        (9, lines(605, 10.0).chain(lines(604, 12.5)).collect()),
    ]
    .into();
    film.counts = (10..=30).map(|stream| (stream, Some(1200 + stream as usize))).collect();

    // By its size in the file only the third sound track can be the second one again.
    let kept = [(Key::Commentaries, "keep"), (Key::MusicOnly, "keep"), (Key::SubtitleLanguages, "every")];
    let keep = choices::group(&kept);
    let answers = keep.answers().unwrap();
    let file: FileTracks = (1..=6)
        .map(|stream| {
            let size = if stream == 3 { 2 } else { u64::from(stream) };
            (stream, ("AC-3".to_string(), Counts { frames: Some(size), bytes: Some(size) }))
        })
        .collect();
    let known = AudioFacts { discdb: film.discdb.as_ref(), ..AudioFacts::default() };
    let title = film.disc.title(real::SCAN_TITLE).unwrap();
    let facts = TitleFacts::read(title, &wanted_languages(Some("en")), &known, &BTreeSet::new(), &file, &answers);
    let due = |pass: Pass| passes(&answers, &facts).iter().any(|(each, due)| *each == pass && due.due);
    // The levels are not measured for this user, and the subtitles were.
    assert_eq!([Pass::Levels, Pass::Checksums, Pass::Subtitles].map(due), [false, true, true]);
    film.missing = vec![asked_about(Pass::Checksums, &answers, &facts, None)];
    choices::short_sheet_of(&film.first(&keep), &film.disc, Some(&keep))
}

/// What the sheet says of the tracks of its first video, and the points about them, with the key and the number that
/// the samples have. Left out is what the samples leave out, the words that only `lazymkvctl` prints, and what comes
/// from the files of the job: a track's place in the copy, some of its lines, and why it was not read.
fn said_of_the_tracks(doc: &ReviewDoc) -> Value {
    let title = &doc.titles[0];
    let mut points = doc.points.clone();
    points.iter_mut().for_each(|point| point.sentence.clear());
    let mut items = title.items.clone();
    items.retain(|item| matches!(item.kind, ItemKind::Audio | ItemKind::Subtitle));
    for item in &mut items {
        item.title = 1;
        item.describe.clear();
        item.evidence.clear();
    }
    let mut tracks = title.tracks.clone();
    tracks.iter_mut().for_each(|track| track.place = None);
    let all = json!({
        "reasons": doc.reasons, "points": points, "items": items, "tracks": tracks,
        "sound_not_listed": title.sound_not_listed,
    });
    serde_json::from_str(&all.to_string().replace(&title.key, &page::key(1))).unwrap()
}

/// Not only its keys: each word on the thirty tracks is what the rules make of such a disc.
#[test]
fn the_sample_of_thirty_tracks_is_what_the_rules_make_of_such_a_disc() {
    let [made, sample] = [made_of_thirty_tracks(), sample("tracks")].map(|doc| said_of_the_tracks(&doc));
    for part in ["reasons", "points", "sound_not_listed"] {
        assert_eq!(sample[part], made[part], "{part}");
    }
    for part in ["items", "tracks"] {
        let [made, sample] = [&made, &sample].map(|doc| doc[part].as_array().unwrap());
        assert_eq!(sample.len(), 30, "{part}");
        for (sample, made) in sample.iter().zip(made) {
            assert_eq!(sample, made, "{part}");
        }
        assert_eq!(sample.len(), made.len(), "{part}");
    }
}

/// What the app's tests take each sample for (the plan for the review page of a movie, task 2).
#[test]
fn each_sample_asks_what_it_is_for() {
    let key = page::key;
    let asked = |name: &str| -> Vec<(QuestionId, Vec<Option<String>>)> {
        let questions = Flow::new(sample(name)).questions().into_iter().filter(|question| question.open);
        let proposed = |fields: Vec<Field>| fields.into_iter().map(|field| field.proposed).collect();
        questions.map(|question| (question.id, proposed(question.fields))).collect()
    };
    let is = |word: &str| Some(word.to_string());
    let one = |name: &str, id: QuestionId, proposed: &[Option<&str>]| {
        let proposed: Vec<Option<String>> = proposed.iter().map(|word| word.and_then(is)).collect();
        assert_eq!(asked(name), [(id, proposed)], "{name}");
    };
    let (usual, out) = (Some("regular"), Some("not_wanted"));
    one("kettles", QuestionId::Subtitles(key(1)), &[usual, usual]);
    one("unknown", QuestionId::Identity, &[None]);
    one("no-name", QuestionId::Identity, &[None]);
    one("guessed", QuestionId::Identity, &[Some("movie 900001")]);
    one("one-folder", QuestionId::Folder, &[Some("1")]);
    one("folders", QuestionId::Folder, &[None]);
    one("folder-gone", QuestionId::Folder, &[None]);
    one("versions", QuestionId::Titles, &[Some("feature"), Some("cut"), Some("cut"), out]);
    one("whole-copy", QuestionId::Titles, &[Some("feature"), out, out, out, out]);
    one("file-there", QuestionId::Collision(key(1)), &[None]);
    one("damaged", QuestionId::Damage, &[None]);
    assert_eq!(asked("dvd-copy"), asked("whole-copy"));
    for name in ["nothing-asked", "no-library-folder"] {
        assert_eq!(asked(name), [], "{name}");
    }
    let ids = |name: &str| asked(name).into_iter().map(|(id, _)| id).collect::<Vec<QuestionId>>();
    assert_eq!(ids("tracks"), [QuestionId::Sound(key(1)), QuestionId::Subtitles(key(1))]);
    let every = [
        QuestionId::Folder,
        QuestionId::Titles,
        QuestionId::Sound(key(1)),
        QuestionId::Sound(key(2)),
        QuestionId::Subtitles(key(1)),
        QuestionId::Subtitles(key(2)),
        QuestionId::Collision(key(1)),
        QuestionId::Damage,
    ];
    assert_eq!(ids("everything"), every);
    let short = Flow::new(sample("too-short")).questions().remove(0);
    assert!(short.fields.iter().any(|field| field.id == WHOLE_ID && field.must_choose), "{short:?}");
    let beside = Flow::new(sample("too-short-beside")).questions().remove(0);
    assert_eq!(beside.fields.iter().map(|field| field.must_choose).collect::<Vec<bool>>(), [true, false]);
    let copied = Flow::new(sample("copied-as-a-show"));
    let mut picked = copied.clone();
    picked.answer(IDENTITY_ID, "movie 900001", By::User).unwrap();
    let field = picked.questions().remove(0).fields.into_iter().find(|field| field.id == COPIED_ID).unwrap();
    assert_eq!(choice(&picked, &field, &field.choices[1]).head, "Delete this copy and remember the movie.");
    let damage = Flow::new(sample("damaged")).questions().remove(0).fields.remove(0);
    assert_eq!((damage.id.as_str(), damage.must_choose, damage.choices.len()), (DAMAGE_ID, true, 2));

    // What can be played, and what is said of the tracks.
    let files = |name: &str| {
        let of = |title: DocTitle| title.staged_path.map(|path| path.rsplit('.').next().unwrap().to_string());
        sample(name).titles.into_iter().map(of).collect::<Vec<Option<String>>>()
    };
    let (mkv, m2ts) = (is("mkv"), is("m2ts"));
    assert_eq!(files("kettles"), [mkv.clone()]);
    assert_eq!(files("versions"), [mkv.clone(), mkv.clone(), mkv, None]);
    assert_eq!(files("whole-copy"), [m2ts.clone(), m2ts.clone(), m2ts.clone(), m2ts, None]);
    assert_eq!(files("dvd-copy"), [None, None, None, None, None]);
    let tracks = sample("tracks").titles.remove(0);
    let doubted = tracks.items.iter().filter(|item| item.in_doubt && item.kind == ItemKind::Audio).count();
    let stays = |stands: &str| tracks.items.iter().find(|item| item.stands == stands).unwrap().commentary_stays;
    assert_eq!((tracks.tracks.len(), doubted, stays("commentary"), stays("drop")), (30, 2, true, false));
}

// ---- The page for the owner ----

fn the_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/phase5/review-words.md")
}

/// After a change of a sentence: write the page again with `write_the_page`, and have the owner read it.
#[test]
fn the_page_of_words_is_current() {
    let read = std::fs::read_to_string(the_file());
    let written = read.unwrap_or_else(|error| panic!("docs/phase5/review-words.md cannot be read: {error}"));
    let written = written.replace("\r\n", "\n");
    let made = page::made().text;
    let differs = written.lines().zip(made.lines()).find(|(one, other)| one != other);
    assert!(written == made, "docs/phase5/review-words.md is not what the code says. First difference: {differs:?}");
}

/// Writes the page. Run it by name: `cargo test -p lazymkv-core review_words::tests::write_the_page -- --ignored`.
#[test]
#[ignore = "it writes docs/phase5/review-words.md"]
fn write_the_page() {
    std::fs::write(the_file(), page::made().text).unwrap();
}
