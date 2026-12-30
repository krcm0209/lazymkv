//! Tests of the words: that none is missing, that none names the inside of the program, and that the page the owner
//! read is what the code says.

use std::path::PathBuf;

use serde_json::json;

use super::page::{self, movie, picked, point, show, sound, video as title, MOVIE};
use super::*;
use crate::lang::language_name;
use crate::refusal::RefusalCode;
use crate::review::ReviewReason;
use crate::review_facts::DocTrack;
use crate::review_flow::{By, Does, Missing};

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

// ---- That there are words for everything ----

#[test]
fn every_reason_answer_problem_and_refusal_has_a_sentence() {
    for reason in ReviewReason::ALL {
        for about in [None, Some(page::key(1))] {
            let fact = Fact::Reason { reason, title: about };
            for doc in both_with(&json!([fact])) {
                let said = why(&doc, &fact).unwrap_or_else(|| panic!("{reason:?} is not said"));
                assert_sentence(&said, reason.as_str());
            }
        }
    }
    for code in RefusalCode::ALL {
        for doc in both_with(&json!([])) {
            let said = refusal(&doc, *code).unwrap_or_else(|| panic!("{code:?} is not said"));
            match code {
                // The design's own words for a wait, with no full stop (part 7).
                RefusalCode::Busy => assert_eq!(said, "One moment"),
                _ => assert_sentence(&said, &format!("{code:?}")),
            }
        }
    }
    let [doc, _] = both_with(&json!([]));
    assert_eq!(refusal(&doc, RefusalCode::Other), None, "the engine's own text is shown");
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
    // The page has each answer and each reason once at least, so the owner reads it.
    let shown = page::made();
    for does in page::every_does() {
        assert!(shown.does.contains(&does), "the page of words has no {does:?}");
    }
    for reason in ReviewReason::ALL {
        let said = why(&doc, &Fact::Reason { reason, title: None }).unwrap();
        assert!(shown.text.contains(&said), "the page of words has no {reason:?}: {said}");
    }
}

/// Over all sheets that the tests of the flow make with the engine's own rules: whatever is asked of a user has words.
#[test]
fn the_engine_s_own_sheets_are_put_into_plain_words() {
    for (name, doc) in crate::review_flow::tests::documents() {
        let flow = Flow::new(doc);
        for question in flow.questions() {
            assert_plain(&asks(&flow, &question), name);
            also(&flow, &question).iter().for_each(|said| assert_sentence(said, name));
            let reasons = question.facts.iter().filter_map(|fact| why(flow.doc(), fact));
            reasons.for_each(|said| assert_sentence(&said, name));
            for field in &question.fields {
                for each in &field.choices {
                    let said = choice(&flow, field, each);
                    assert_plain(&said.head, name);
                    said.more.iter().for_each(|more| assert_sentence(more, name));
                }
            }
        }
        flow.missing().iter().for_each(|lacks| assert_sentence(&missing(&flow, lacks), name));
        for track_of in flow.doc().titles.iter().flat_map(|title| &title.tracks) {
            let said = track(track_of);
            assert_plain(&said.name, name);
            assert_sentence(&said.became, name);
        }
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
        assert_eq!(why(&doc, &Fact::Other).as_deref(), Some(general));
    }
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
    let gone = Fact::FolderGone { name: raw.to_string() };
    let sentence = why(flow.doc(), &gone).unwrap();
    assert!(sentence.starts_with("The folder \"Seven Quiet Kettles\" is not in your library any more."), "{sentence}");
}

// ---- Which sentence is said ----

/// Where the exact fact stands on the sheet its reason says nothing more.
#[test]
fn a_reason_is_silent_beside_its_exact_fact() {
    let short = json!({"what": "short_movie", "held": {"seconds": 6360, "runtime_min": 179}});
    let reason = json!({"what": "reason", "reason": "film_too_short"});
    let [doc, _] = both_with(&json!([reason, short]));
    let said: Vec<Option<String>> = doc.points[0].facts.iter().map(|fact| why(&doc, fact)).collect();
    let both = "This disc holds 1 h 46 min of a movie that runs 2 h 59 min. It may be one of two discs.";
    assert_eq!(said, [None, Some(both.to_string())]);
    // What is said of another video's sound does not count for this one.
    let of = |title: u32| json!({"what": "no_own_sound", "title": page::key(title), "why": "only_special"});
    let reason = Fact::Reason { reason: ReviewReason::NoWantedAudio, title: Some(page::key(1)) };
    let [doc, _] = both_with(&json!([of(1)]));
    assert_eq!(why(&doc, &reason), None);
    let [doc, _] = both_with(&json!([of(2)]));
    assert_eq!(why(&doc, &reason).as_deref(), Some("The disc has no sound in a language you want."));
    // A file in the way is what the sign says already.
    let titles = || json!([title(1, 6360, "feature", json!([page::file(1, "2160p", None)]))]);
    let id = format!("{} collision", page::key(1));
    let doc = page::read(movie(json!([point("collision", Some(1), &[&id], json!(["path_collision"]))]), titles()));
    assert_eq!(why(&doc, &doc.points[0].facts[0]), None);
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
    assert_eq!(said(2), "It stays, and only this video is left out. The others go to your library.");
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
    assert_eq!(said(Some("2-3")), text("Episodes 2 to 3", None));
    assert_eq!(said(Some("s2e14")), text("Season 2, episode 14", None));
    assert_eq!(said(Some("s0e4")), text("Specials, episode 4", None));
    assert_eq!(said(Some("not_wanted")), text("An episode", Some("Type its number.")));
}

/// The design's sentence for a track that stays what it is names three kinds, so another kind has its own.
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
    let three = "It is a commentary, music only, or a voice for blind viewers, not the movie's own sound.";
    assert_eq!([said(json!("commentary")), said(json!("music_only"))], [three, three]);
    assert_eq!(said(json!("simpler_copy")), "It is a simpler copy of another sound track.");
    let second = "It is the sound of a small second picture, not the movie's own sound.";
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
        let doc = page::three_episodes(json!([fact]));
        why(&doc, &doc.points[0].facts[0]).unwrap()
    };
    assert_eq!(said(1, &[14], Some(3)), "TMDb has no episode 14 in this season.");
    // The sheet has the season's list, so only the one that is not on it is named.
    assert_eq!(said(1, &[3, 4], Some(3)), "TMDb has no episode 4 in this season.");
    assert_eq!(said(2, &[14], Some(3)), "TMDb has no episode 14 in season 2.");
    assert_eq!(said(2, &[3, 4], Some(3)), "TMDb does not have all of episodes 3 to 4 in season 2.");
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
    let one = Flow::new(page::read(show(json!([]), json!([title(1, 1320, "episode", json!([]))]))));
    assert_eq!(missing(&one, &of(&[1])), "Type an episode number, or leave this video out.");
}

/// The movie or show that is remembered with the deletion is the one that was picked.
#[test]
fn what_is_remembered_is_the_kind_that_was_picked() {
    let heads = |doc: ReviewDoc| {
        let flow = Flow::new(doc);
        let question = flow.questions().remove(0);
        let field = question.fields.iter().find(|field| field.id == crate::review_flow::COPIED_ID).unwrap().clone();
        field.choices.iter().map(|each| choice(&flow, &field, each).head).collect::<Vec<String>>()
    };
    assert_eq!(heads(picked("tv", 5))[1], "Delete this copy and remember the show.");
    assert_eq!(heads(picked("movie", 1))[1], "Delete this copy and remember the movie.");
}

// ---- The page for the owner ----

fn the_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/phase5/review-words.md")
}

/// After a change of a sentence: write the page again with `write_the_page`, and have the owner read it.
#[test]
fn the_page_of_words_is_current() {
    let written = std::fs::read_to_string(the_file()).unwrap_or_default().replace("\r\n", "\n");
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
